//! CGFX (BCRES) writer for HOME Menu 3D banners.
//!
//! [`write_scene`] turns a [`crate::banner3d::scene::Scene`] into a CGFX file
//! the way skyfloogle/pycgfx (MIT, see `bundled/licenses`) converts a glTF
//! scene, plus the fixes the HOME Menu needs that were found on hardware
//! (daaaaavia/CBC-for-YANBF, MIT, and pokeplatinum-3ds's banner): unlit
//! materials, translucent BLEND materials, screen-facing billboard cards,
//! per-curve looping and a rebuilt bone lookup tree. The layout is kept
//! identical to that tested toolchain's, byte for byte, so the result can be
//! checked against a banner known to work on a real HOME Menu.

pub mod ser;

use std::rc::Rc;

use ser::{Arena, Id, F};

use crate::banner3d::scene::{AlphaMode, Attr, AttrData, Path, Scene};
use crate::ArtError;

/// The HOME Menu refuses (or crashes on) a banner CGFX larger than this.
pub const CGFX_LIMIT: usize = 0x80000;

// ------------------------------------------------------------- patricia tree

struct PNode {
    refbit: i64,
    left: usize,
    right: usize,
    idx: i64,
    name: Vec<u8>,
}

struct PatTree {
    nodes: Vec<PNode>,
    len: usize,
}

fn get_bit(name: &[u8], bit: i64) -> bool {
    (name[(bit / 8) as usize] >> (bit & 7)) & 1 != 0
}

impl PatTree {
    fn new(maxlen: usize) -> PatTree {
        PatTree { nodes: vec![PNode { refbit: maxlen as i64 * 8 - 1, left: 0, right: 0, idx: 0, name: vec![0; maxlen] }], len: maxlen }
    }
    fn pad(&self, name: &[u8]) -> Vec<u8> {
        let mut v = name.to_vec();
        v.resize(self.len.max(name.len()), 0);
        v
    }
    fn get_with_parent(&self, name: &[u8], minbit: i64) -> (usize, usize) {
        let mut current = 0;
        let mut left = self.nodes[0].left;
        while self.nodes[current].refbit > self.nodes[left].refbit && self.nodes[left].refbit > minbit {
            current = left;
            let c = &self.nodes[current];
            left = if get_bit(name, c.refbit) { c.right } else { c.left };
        }
        (left, current)
    }
    fn add(&mut self, name: &[u8], index: i64) {
        let name = self.pad(name);
        let (left, _) = self.get_with_parent(&name, -1);
        let mut bit = self.len as i64 * 8 - 1;
        while get_bit(&self.nodes[left].name, bit) == get_bit(&name, bit) {
            bit -= 1;
        }
        let (left, current) = self.get_with_parent(&name, bit);
        let new = self.nodes.len();
        let set = get_bit(&name, bit);
        self.nodes.push(PNode { refbit: bit, left: if set { left } else { new }, right: if set { new } else { left }, idx: index, name: name.clone() });
        if get_bit(&name, self.nodes[current].refbit) {
            self.nodes[current].right = new;
        } else {
            self.nodes[current].left = new;
        }
    }
}

/// DICT node fields (refbit, left, right) for the root followed by each name.
fn patricia(names: &[String]) -> Vec<(i32, i16, i16)> {
    let maxlen = names.iter().map(|n| n.len()).max().unwrap_or(0);
    let mut tree = PatTree::new(maxlen);
    let mut order: Vec<(usize, &String)> = names.iter().enumerate().collect();
    order.sort_by_key(|(_, n)| std::cmp::Reverse(n.len()));
    for (i, n) in order {
        tree.add(n.as_bytes(), i as i64);
    }
    tree.nodes[0].idx = -1;
    let mut out = Vec::with_capacity(names.len() + 1);
    let lookup = |name: &[u8]| {
        let padded = tree.pad(name);
        tree.get_with_parent(&padded, -1).0
    };
    for (k, name) in std::iter::once(&String::new()).chain(names).enumerate() {
        let p = &tree.nodes[lookup(name.as_bytes())];
        let refbit = if k == 0 { -1 } else { p.refbit as i32 };
        out.push((refbit, (tree.nodes[p.left].idx + 1) as i16, (tree.nodes[p.right].idx + 1) as i16));
    }
    out
}

// ------------------------------------------------------------- helpers

fn dict(a: &mut Arena, entries: &[(String, Id)]) -> Option<Id> {
    if entries.is_empty() {
        return None;
    }
    let names: Vec<String> = entries.iter().map(|(n, _)| n.clone()).collect();
    let pt = patricia(&names);
    let n = entries.len();
    let mut f = vec![F::Sig(b"DICT"), F::I32((12 + 16 * (n + 1)) as i32), F::I32(n as i32)];
    let (rb, l, r) = pt[0];
    f.extend([F::I32(rb), F::I16(l), F::I16(r), F::Null, F::Null]);
    for (k, (name, id)) in entries.iter().enumerate() {
        let (rb, l, r) = pt[k + 1];
        f.extend([F::I32(rb), F::I16(l), F::I16(r), F::Str(name.clone()), F::Child(*id)]);
    }
    Some(a.add(f))
}

fn dict_info(a: &mut Arena, entries: &[(String, Id)]) -> [F; 2] {
    match dict(a, entries) {
        Some(d) => [F::I32(entries.len() as i32), F::Child(d)],
        None => [F::I32(0), F::Null],
    }
}

fn list(a: &mut Arena, items: Vec<F>) -> [F; 2] {
    if items.is_empty() {
        return [F::I32(0), F::Null];
    }
    let n = items.len();
    [F::I32(n as i32), F::Child(a.add(items))]
}

const EMPTY: [F; 2] = [F::I32(0), F::Null];

fn identity34() -> Vec<F> {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0].into_iter().map(F::F32).collect()
}

fn f3(v: [f64; 3]) -> [F; 3] {
    [F::F32(v[0] as f32), F::F32(v[1] as f32), F::F32(v[2] as f32)]
}

/// CPython's hash() of a tuple of small non-negative integers, low 32 bits.
fn py_tuple_hash32(items: &[u64]) -> u32 {
    const P1: u64 = 11400714785074694791;
    const P2: u64 = 14029467366897019727;
    const P5: u64 = 2870177450012600261;
    const MODULUS: u64 = (1 << 61) - 1;
    let mut acc = P5;
    for &x in items {
        let lane = x % MODULUS;
        acc = acc.wrapping_add(lane.wrapping_mul(P2));
        acc = acc.rotate_left(31);
        acc = acc.wrapping_mul(P1);
    }
    acc = acc.wrapping_add(items.len() as u64 ^ (P5 ^ 3527539));
    if acc == u64::MAX {
        return 1546275796;
    }
    acc as u32
}

fn quat_to_euler(x: f64, y: f64, z: f64, w: f64) -> [f64; 3] {
    let t0 = 2.0 * (w * x + y * z);
    let t1 = 1.0 - 2.0 * (x * x + y * y);
    let ex = libm::atan2(t0, t1);
    let t2 = (2.0 * (w * y - z * x)).clamp(-1.0, 1.0);
    let ey = libm::asin(t2);
    let t3 = 2.0 * (w * z + x * y);
    let t4 = 1.0 - 2.0 * (y * y + z * z);
    [ex, ey, libm::atan2(t3, t4)]
}

fn lut_commands(lut: &[f64]) -> Vec<u8> {
    let vals: Vec<u32> = lut.iter().map(|&i| ((i * 4096.0) as i64).min(0xFFF) as u32).collect();
    let mut diffs: Vec<u32> = lut.windows(2).map(|p| (((p[1] - p[0]).abs() * 2048.0) as i64).min(0x7FF) as u32).collect();
    diffs.push(0);
    let fixed: Vec<[u8; 4]> = vals.iter().zip(&diffs).map(|(v, d)| ((d << 12) | v).to_le_bytes()).collect();
    let cmd = [0xc8u8, 0x01, 0xff, 0x07];
    let mut out = Vec::with_capacity(1040);
    out.extend(fixed[0]);
    out.extend(cmd);
    fixed[1..128].iter().for_each(|f| out.extend(f));
    out.extend([0; 4]);
    out.extend(fixed[128]);
    out.extend(cmd);
    fixed[129..].iter().for_each(|f| out.extend(f));
    out.extend([0; 4]);
    out
}

const SWIZZLE: [usize; 64] = [
    0x00, 0x01, 0x04, 0x05, 0x10, 0x11, 0x14, 0x15, 0x02, 0x03, 0x06, 0x07, 0x12, 0x13, 0x16, 0x17, 0x08, 0x09, 0x0C, 0x0D, 0x18,
    0x19, 0x1C, 0x1D, 0x0A, 0x0B, 0x0E, 0x0F, 0x1A, 0x1B, 0x1E, 0x1F, 0x20, 0x21, 0x24, 0x25, 0x30, 0x31, 0x34, 0x35, 0x22, 0x23,
    0x26, 0x27, 0x32, 0x33, 0x36, 0x37, 0x28, 0x29, 0x2C, 0x2D, 0x38, 0x39, 0x3C, 0x3D, 0x2A, 0x2B, 0x2E, 0x2F, 0x3A, 0x3B, 0x3E,
    0x3F,
];

/// RGBA8 rows (top first) to the PICA's tiled RGBA4, bottom row first.
pub fn rgba4_tiles(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut out = Vec::with_capacity(w * h * 2);
    for ty in 0..h / 8 {
        for tx in 0..w / 8 {
            let mut tile = [0u8; 128];
            for y in 0..8 {
                for x in 0..8 {
                    let sy = h - 1 - (ty * 8 + y);
                    let i = (sy * w + tx * 8 + x) * 4;
                    let (r, g, b, a) = (rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]);
                    let o = SWIZZLE[y * 8 + x] * 2;
                    tile[o] = (a >> 4) | (b & 0xF0);
                    tile[o + 1] = (g >> 4) | (r & 0xF0);
                }
            }
            out.extend(tile);
        }
    }
    out
}

// ------------------------------------------------------------- bones

#[derive(Clone)]
struct Bone {
    name: String,
    flags: u32,
    joint_id: i32,
    parent_id: i32,
    parent: Option<usize>,
    child: Option<usize>,
    prev: Option<usize>,
    next: Option<usize>,
    scale: [f64; 3],
    rot: [f64; 3],
    pos: [f64; 3],
    inverse_base: Option<[f32; 12]>,
    billboard: i32,
    /// glTF node (None for the scene root).
    node: Option<usize>,
}

fn new_bone(name: String) -> Bone {
    Bone {
        name,
        flags: 0,
        joint_id: 0,
        parent_id: -1,
        parent: None,
        child: None,
        prev: None,
        next: None,
        scale: [1.0; 3],
        rot: [0.0; 3],
        pos: [0.0; 3],
        inverse_base: None,
        billboard: 0,
        node: None,
    }
}

fn make_bones(s: &Scene, node_ids: &[usize], bones: &mut Vec<Bone>) -> Vec<usize> {
    let mut made: Vec<usize> = Vec::new();
    for &nid in node_ids {
        let node = &s.nodes[nid];
        let mut b = new_bone(if node.name.is_empty() { format!("Node {nid}") } else { node.name.clone() });
        b.joint_id = nid as i32;
        b.node = Some(nid);
        b.flags = 64 | 128 | 256;
        if let Some(t) = node.translation {
            b.pos = t;
        }
        if let Some(sc) = node.scale {
            b.scale = sc;
        }
        if let Some([x, y, z, w]) = node.rotation {
            b.rot = quat_to_euler(x, y, z, w);
        }
        if b.pos == [0.0; 3] {
            b.flags |= 2;
        }
        if b.scale == [1.0; 3] {
            b.flags |= 8;
        }
        if b.scale[0] == b.scale[1] && b.scale[1] == b.scale[2] {
            b.flags |= 16;
        }
        if b.rot == [0.0; 3] {
            b.flags |= 4;
        }
        if b.flags & 14 == 14 {
            b.flags |= 1;
        }
        let idx = bones.len();
        if let Some(&last) = made.last() {
            b.prev = Some(last);
            bones[last].next = Some(idx);
        }
        bones.push(b);
        made.push(idx);
        if !node.children.is_empty() {
            let kids = make_bones(s, &node.children, bones);
            if let Some(&first) = kids.first() {
                bones[idx].child = Some(first);
                for k in kids {
                    bones[k].parent = Some(idx);
                }
            }
        }
    }
    made
}

// ------------------------------------------------------------- materials

struct Mat {
    name: String,
    mode: AlphaMode,
    tex: Option<(usize, bool)>, // (cgfx texture index, clamp)
    color: [f64; 3],
}

fn tex_info(a: &mut Arena, txob: Id, txob_name: &str, clamp: bool) -> (Id, Vec<u64>) {
    let param: u32 = 1 | 2 | if clamp { 0 } else { (2 << 12) | (2 << 8) };
    let cmds: [u32; 14] = [0, 0x1008E, 0xFF000000, 0x809F0081, 0, param, 0, 0, 0, 0, 0, 0, 0, 0];
    let reftex = a.add(vec![
        F::I32(0x20000004),
        F::Sig(b"TXOB"),
        F::I32(0x5000000),
        F::Str(String::new()),
        F::I32(0),
        F::Null,
        F::Str(txob_name.into()),
        F::Ref(Some(txob)),
    ]);
    let ti = a.add(Vec::new());
    let sampler = a.add(vec![F::U32(0x80000000), F::Ref(Some(ti)), F::I32(0), F::F32(0.0), F::F32(0.0), F::F32(0.0), F::F32(0.0)]);
    let mut f = vec![F::U32(0x80000000), F::I32(0), F::Child(reftex), F::Child(sampler)];
    f.extend(cmds.iter().map(|&c| F::U32(c)));
    f.push(F::I32(0x38));
    a.get_mut(ti).fields = f;
    let mut hash = vec![0x80000000u64, 0];
    hash.extend(cmds.iter().map(|&c| c as u64));
    hash.push(0x38);
    (ti, hash)
}

fn color_byte(c: f64) -> u8 {
    (c * 255.0) as i64 as u8
}

fn mtob(a: &mut Arena, m: &Mat, tex: Option<(Id, &str)>) -> Id {
    let blend = m.mode == AlphaMode::Blend;
    let mut f = vec![
        F::I32(0x8000000),
        F::Sig(b"MTOB"),
        F::I32(0x6000000),
        F::Str(m.name.clone()),
        F::I32(0),
        F::Null,
        F::I32(0), // flags: unlit
        F::I32(0),
        F::I32(blend as i32),
    ];
    // material colour: emission, ambient, diffuse, specular 0/1, constant 0..5
    let c0 = 1.0 - 0.9 * 1.0;
    let colors: [[f64; 4]; 11] = [
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
        [m.color[0], m.color[1], m.color[2], 1.0],
        [1.0, 1.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [c0, c0, c0, 1.0],
        [0.0; 4],
        [0.0; 4],
        [0.0; 4],
        [0.0; 4],
        [0.0; 4],
    ];
    for c in &colors {
        f.extend(c.iter().map(|&x| F::F32(x as f32)));
    }
    for c in &colors {
        f.extend(c.iter().map(|&x| F::U8(color_byte(x))));
    }
    f.push(F::I32(0));
    // rasterization
    f.extend([F::I32(0), F::I32(2), F::F32(0.0), F::U32(2), F::U32(0x00010040)]);
    // depth
    f.extend([F::I32(if blend { 1 } else { 3 }), F::U32(0x41), F::U32(0x10107), F::U32(0x3000000), F::U32(0x80126)]);
    // blend
    let (sc, dc) = if blend { (6u32, 7u32) } else { (1, 0) };
    f.extend([F::I32(1), F::F32(0.0), F::F32(0.0), F::F32(0.0), F::F32(1.0)]);
    f.extend([F::U32(0xE40100), F::U32(0x803F0100), F::U32((sc << 16) | (dc << 20) | (sc << 24) | (dc << 28)), F::U32(0)]);
    f.extend([F::U32(0xFF000000), F::U32(0)]);
    // stencil
    f.extend([F::U32(0), F::U32(0xD0105), F::U32(0), F::U32(0xF0106)]);
    f.push(F::I32(tex.is_some() as i32));
    for _ in 0..3 {
        f.extend([F::I32(0), F::I32(0), F::I32(0), F::I32(0)]);
        f.extend([1.0f32, 1.0, 0.0, 0.0, 0.0].map(F::F32));
        f.extend([F::Bool(false), F::Pad(3)]);
        f.extend(identity34());
    }
    let mut sampler_hash = Vec::new();
    match tex {
        Some((txob, name)) => {
            let (ti, h) = tex_info(a, txob, name, m.tex.unwrap().1);
            sampler_hash = h;
            f.push(F::Child(ti));
        }
        None => f.push(F::Null),
    }
    f.extend([F::Null, F::Null, F::Null]);
    let shader = a.add(vec![
        F::U32(0x80000001),
        F::Sig(b"SHDR"),
        F::I32(0x5000000),
        F::Str(String::new()),
        F::I32(0),
        F::Null,
        F::Str("DefaultShader".into()),
        F::Pad(4),
    ]);
    f.push(F::Child(shader));
    // fragment shader
    let rlt = a.add(vec![F::I32(0x40000000), F::Str("LutSet".into()), F::Str(m.name.clone()), F::Pad(4)]);
    let llt = a.add(vec![F::I32(0), F::I32(0), F::Child(rlt)]);
    let flt = a.add(vec![F::Null, F::Null, F::Null, F::Child(llt), F::Null, F::Null]);
    let mut fs = vec![F::F32(0.0), F::F32(0.0), F::F32(0.0), F::F32(0.0)];
    fs.extend([F::I32(2), F::I32(0), F::I32(0), F::I32(0), F::I32(0), F::I32(0)]);
    fs.push(F::Child(flt));
    for i in 0..6u32 {
        let header = 0x804F0000 | ((if i < 4 { 0xC0 } else { 0xD0 }) + i * 8);
        let (constant, src, combine) = if i == 0 { (8, 0x0E3, 1) } else { (0, 0x00F, 0) };
        fs.extend([
            F::I32(constant),
            F::I16(src),
            F::I16(src),
            F::U32(header),
            F::I32(0),
            F::I16(combine),
            F::I16(combine),
            F::Pad(4),
            F::I16(0),
            F::I16(0),
        ]);
    }
    let alpha = if m.mode == AlphaMode::Mask { 1 | (7 << 4) | (127 << 8) } else { 7 << 4 | 128 << 8 };
    fs.extend([F::U32(alpha), F::U32(0xF0104)]);
    fs.extend([F::U32(0xFF000000), F::U32(0xF00FD), F::U32(0), F::U32(0x200E0), F::U32(0x400), F::U32(0x201C3)]);
    let fsid = a.add(fs);
    f.push(F::Child(fsid));
    f.extend([F::I32(0), F::I32(0), F::I32(0), F::I32(0), F::I32(0)]);
    let hashes = [0, 0, 0, py_tuple_hash32(&sampler_hash), 0, 0, 0, 0, 0, py_tuple_hash32(&[0, 0]), 0, 0, 0];
    f.extend(hashes.map(F::U32));
    f.push(F::Pad(4));
    a.add(f)
}

#[allow(clippy::too_many_arguments)]
fn member(
    a: &mut Arena,
    object_type: u32,
    path: Option<String>,
    mem: Option<String>,
    boi: Option<String>,
    value_offset: i32,
    value_size: i32,
    unknown: i32,
    field_type: i32,
    value_index: i32,
    tail: (Option<String>, i32),
) -> Id {
    let s = |v: Option<String>| v.map_or(F::Null, F::Str);
    let mut f = vec![
        F::U32(object_type),
        s(path),
        s(mem),
        s(boi),
        F::I32(value_offset),
        F::I32(value_size),
        F::I32(unknown),
        F::I32(field_type),
        F::I32(value_index),
        F::Pad(4),
    ];
    if field_type <= 5 {
        f.extend([F::Str(tail.0.unwrap_or_default()), F::I32(tail.1)]);
    } else {
        f.push(F::I32(tail.1));
    }
    a.add(f)
}

fn group(a: &mut Arena, flags: i32, name: &str, member_type: i32, members: &[(String, Id)], blend: &[i32], timing: i32) -> Id {
    let mut f = vec![F::U32(0x80000000), F::I32(flags), F::Str(name.into()), F::I32(member_type)];
    f.extend(dict_info(a, members));
    f.extend(list(a, blend.iter().map(|&b| F::I32(b)).collect()));
    f.push(F::I32(timing));
    a.add(f)
}

fn material_members(a: &mut Arena, m: &str, textured: bool, out: &mut Vec<(String, Id)>) {
    let colors = ["Emission", "Ambient", "Diffuse", "Specular0", "Specular1", "Constant0", "Constant1", "Constant2", "Constant3", "Constant4", "Constant5"];
    for (i, c) in colors.iter().enumerate() {
        let path = format!("Materials[\"{m}\"].MaterialColor.{c}");
        let id = member(a, 0x08000000, Some(path.clone()), Some(m.into()), Some("MaterialColor".into()), 16 * i as i32, 16, 0, 1, i as i32, (Some(m.into()), 0));
        out.push((path, id));
    }
    if textured {
        let i = 0;
        let key = format!("Materials[\"{m}\"].TextureMappers[{i}].Texture");
        let id = member(a, 0x20000000, Some(key.clone()), Some(m.into()), Some(format!("TextureMappers[{i}]")), 8, 4, 1, 3, 0, (Some(m.into()), i));
        out.push((key, id));
        for (what, off, size, unk, vi) in [("Scale", 16, 8, 2, 0), ("Rotate", 24, 4, 3, 1), ("Translate", 28, 8, 2, 2)] {
            let key = format!("Materials[\"{m}\"].TextureCoordinators[{i}].{what}");
            let path = format!("Materials[\"{m}\"].FragmentOperation.TextureCoordinators[{i}].{what}");
            let id = member(a, 0x80000000, Some(path), Some(m.into()), Some(format!("TextureCoordinators[{i}]")), off, size, unk, 5, vi, (Some(m.into()), i));
            out.push((key, id));
        }
    }
    let path = format!("Materials[\"{m}\"].FragmentOperation.BlendOperation.BlendColor");
    let id = member(a, 0x04000000, Some(path.clone()), Some(m.into()), Some("FragmentOperation.BlendOperation".into()), 4, 16, 0, 4, 0, (Some(m.into()), 0));
    out.push((path, id));
}

// ------------------------------------------------------------- animation

struct Seg {
    start: f64,
    end: f64,
    keys: Vec<(f64, f64)>,
}

fn curve(a: &mut Arena, seg: &Seg) -> Id {
    let mut sf = vec![F::F32(seg.start as f32), F::F32(seg.end as f32), F::I32((1 << 2) | (6 << 5)), F::I32(seg.keys.len() as i32)];
    sf.push(F::F32((1.0 / (seg.end - seg.start)) as f32));
    for &(fr, v) in &seg.keys {
        sf.extend([F::F32(fr as f32), F::F32(v as f32)]);
    }
    let sid = a.add(sf);
    a.add(vec![F::F32(seg.start as f32), F::F32(seg.end as f32), F::I8(1), F::I8(1), F::Pad(2), F::I32(0), F::I32(1), F::Child(sid)])
}

/// Write the scene as a CGFX file.
pub fn write_scene(s: &Scene) -> Result<Vec<u8>, ArtError> {
    let bad = |m: &str| ArtError::TitleScene(format!("the 3D banner scene is invalid: {m}"));
    let mut a = Arena::default();

    // ---- skeleton
    let mut root = new_bone("Scene root".into());
    while s.nodes.iter().any(|n| n.name == root.name) {
        root.name.push('_');
    }
    root.joint_id = s.nodes.len() as i32;
    root.flags = 1 | 64;
    let mut bones = vec![root];
    let initial = make_bones(s, &[0], &mut bones);
    // bones whose meshes are translucent go last (stable)
    let blend_frac = |b: &Bone| -> f64 {
        let Some(mesh) = b.node.and_then(|n| s.nodes[n].mesh) else { return 0.0 };
        let prims = &s.meshes[mesh].primitives;
        prims.iter().filter(|p| s.materials[p.material].mode == AlphaMode::Blend).count() as f64 / prims.len() as f64
    };
    let mut order: Vec<usize> = (1..bones.len()).collect();
    order.sort_by(|&x, &y| blend_frac(&bones[x]).partial_cmp(&blend_frac(&bones[y])).unwrap());
    let order: Vec<usize> = std::iter::once(0).chain(order).collect();
    let mut remap = vec![0usize; bones.len()];
    for (new, &old) in order.iter().enumerate() {
        remap[old] = new;
    }
    let fix = |o: Option<usize>| o.map(|i| remap[i]);
    let mut bones: Vec<Bone> = order
        .iter()
        .map(|&old| {
            let mut b = bones[old].clone();
            b.parent = fix(b.parent);
            b.child = fix(b.child);
            b.prev = fix(b.prev);
            b.next = fix(b.next);
            b
        })
        .collect();
    let initial: Vec<usize> = initial.iter().map(|&i| remap[i]).collect();
    let mut node_to_bone = std::collections::HashMap::new();
    for (i, b) in bones.iter_mut().enumerate() {
        node_to_bone.insert(b.node, i);
        b.joint_id = i as i32;
    }
    for &b in &initial {
        bones[b].parent = Some(0);
    }
    bones[0].child = initial.first().copied();
    for i in 0..bones.len() {
        if let Some(p) = bones[i].parent {
            bones[i].parent_id = bones[p].joint_id;
        }
    }
    for b in bones.iter_mut() {
        if s.billboards.contains(&b.name) {
            b.billboard = 3;
        }
    }
    let bone_of = |n: usize| node_to_bone[&Some(n)];

    // ---- meshes, materials, shapes, textures
    let mut mats: Vec<Mat> = Vec::new();
    let mut tex_of: Vec<(usize, usize)> = Vec::new(); // (scene image, cgfx texture idx)
    let mut textures: Vec<(String, u32, u32, Vec<u8>)> = Vec::new();
    struct MeshOut {
        name: String,
        shape: usize,
        material: usize,
        bone: usize,
    }
    struct ShapeOut {
        name: String,
        related: Vec<i32>,
        skinned: bool,
        indices: Vec<u8>,
        streams: Vec<(i32, i32, i32, Vec<u8>)>,
    }
    let mut meshes_out: Vec<MeshOut> = Vec::new();
    let mut shapes_out: Vec<ShapeOut> = Vec::new();
    let mut last_created = String::new();
    let mesh_bones: Vec<usize> = (0..bones.len()).filter(|&i| bones[i].node.is_some_and(|n| s.nodes[n].mesh.is_some())).collect();
    for &bi in &mesh_bones {
        let nid = bones[bi].node.unwrap();
        let node = &s.nodes[nid];
        let mesh = &s.meshes[node.mesh.unwrap()];
        let skin = node.skin.map(|k| &s.skins[k]);
        if let Some(skin) = skin {
            for (i, &j) in skin.joints.iter().enumerate() {
                let sb = &mut bones[bone_of(j)];
                sb.flags |= 512;
                let m = &skin.ibm[i];
                sb.inverse_base = Some([m[0], m[4], m[8], m[12], m[1], m[5], m[9], m[13], m[2], m[6], m[10], m[14]]);
            }
        }
        for p in &mesh.primitives {
            let sm = &s.materials[p.material];
            if mats.iter().any(|m| m.name == sm.name) {
                continue;
            }
            let tex = match sm.texture {
                Some(t) => {
                    let st = &s.textures[t];
                    let img = &s.images[st.image];
                    let idx = match tex_of.iter().find(|(i, _)| *i == st.image) {
                        Some(&(_, k)) => k,
                        None => {
                            if textures.iter().any(|t| t.0 == img.name) {
                                return Err(bad("two textures share a name"));
                            }
                            if img.width > 256 || img.height > 256 || img.width % 8 != 0 || img.height % 8 != 0 {
                                return Err(bad("a texture is not a multiple of 8 within 256x256"));
                            }
                            textures.push((img.name.clone(), img.width, img.height, rgba4_tiles(img.width, img.height, &img.rgba)));
                            tex_of.push((st.image, textures.len() - 1));
                            textures.len() - 1
                        }
                    };
                    Some((idx, st.clamp))
                }
                None => None,
            };
            mats.push(Mat { name: sm.name.clone(), mode: sm.mode, tex, color: sm.color });
            last_created = sm.name.clone();
        }
        for p in &mesh.primitives {
            let name = format!("{}_{}", if mesh.name.is_empty() { &bones[bi].name } else { &mesh.name }, last_created);
            let material = mats.iter().position(|m| m.name == s.materials[p.material].name).unwrap();
            let mut related = vec![bi as i32];
            if let Some(skin) = skin {
                related.extend(skin.joints.iter().map(|&j| bone_of(j) as i32));
            }
            let mut streams = Vec::new();
            for (attr, _, data) in &p.attrs {
                let (usage, comps) = match attr {
                    Attr::Position => (0, 3),
                    Attr::Normal => (1, 3),
                    Attr::TexCoord0 => (4, 2),
                    Attr::Joints0 => (7, 4),
                    Attr::Weights0 => (8, 4),
                };
                let (fmt, bytes) = match data {
                    AttrData::F32(v) => (5126, v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()),
                    AttrData::U8(v) => (5121, v.iter().map(|&x| if *attr == Attr::Joints0 { x.wrapping_add(1) } else { x }).collect()),
                };
                streams.push((usage, fmt, comps, bytes));
            }
            meshes_out.push(MeshOut { name: name.clone(), shape: shapes_out.len(), material, bone: bi });
            shapes_out.push(ShapeOut {
                name,
                related,
                skinned: skin.is_some(),
                indices: p.indices.iter().flat_map(|i| i.to_le_bytes()).collect(),
                streams,
            });
        }
    }
    // fix 1: each mesh names its node's bone (the first mesh whose name
    // prefixes it, in node order) -- as the tested banner, a pointer to the bone
    let mesh_node: Vec<(String, String)> =
        s.nodes.iter().filter_map(|n| n.mesh.map(|m| (s.meshes[m].name.clone(), n.name.clone()))).collect();
    let mesh_node_bone: Vec<usize> = meshes_out
        .iter()
        .map(|m| {
            let (_, node_name) = mesh_node.iter().find(|(mn, _)| m.name.starts_with(&format!("{mn}_"))).ok_or_else(|| bad("a mesh has no node"))?;
            bones.iter().position(|b| &b.name == node_name).ok_or_else(|| bad("a mesh node has no bone"))
        })
        .collect::<Result<_, _>>()?;

    // ---- objects
    let cmdl = a.add(Vec::new());
    let bone_ids: Vec<Id> = (0..bones.len()).map(|_| a.add(Vec::new())).collect();
    for (i, b) in bones.iter().enumerate() {
        let mut f = vec![
            F::Str(b.name.clone()),
            F::U32(b.flags),
            F::I32(b.joint_id),
            F::I32(b.parent_id),
            F::Ref(b.parent.map(|p| bone_ids[p])),
            F::Ref(b.child.map(|p| bone_ids[p])),
            F::Ref(b.prev.map(|p| bone_ids[p])),
            F::Ref(b.next.map(|p| bone_ids[p])),
        ];
        f.extend(f3(b.scale));
        f.extend(f3(b.rot));
        f.extend(f3(b.pos));
        f.extend(identity34());
        f.extend(identity34());
        match b.inverse_base {
            Some(m) => f.extend(m.map(F::F32)),
            None => f.extend(identity34()),
        }
        f.extend([F::I32(b.billboard), F::Pad(8)]);
        a.get_mut(bone_ids[i]).fields = f;
    }

    // animation groups
    let mut groups = Vec::new();
    {
        let mut members = Vec::new();
        let id = member(&mut a, 0x10000000, Some("IsVisible".into()), None, None, 212, 1, 0, 6, 1, (None, 0));
        members.push(("IsVisible".to_string(), id));
        for i in 0..meshes_out.len() {
            let p = format!("Meshes[{i}].IsVisible");
            let id = member(&mut a, 0x01000000, Some(p.clone()), Some(i.to_string()), None, 36, 1, 0, 7, 0, (None, i as i32));
            members.push((p, id));
        }
        groups.push(("VisibilityAnimation".to_string(), group(&mut a, 0, "VisibilityAnimation", 3, &members, &[0], 0)));
    }
    {
        let mut members = Vec::new();
        for b in &bones {
            let id = member(&mut a, 0x40000000, Some(b.name.clone()), Some(b.name.clone()), None, 0, 0, 0, 0, 0, (Some(b.name.clone()), 0));
            members.push((b.name.clone(), id));
        }
        groups.push(("SkeletalAnimation".to_string(), group(&mut a, 1, "SkeletalAnimation", 1, &members, &[8], 1)));
    }
    {
        let mut members = Vec::new();
        for m in &mats {
            material_members(&mut a, &m.name, m.tex.is_some(), &mut members);
        }
        groups.push(("MaterialAnimation".to_string(), group(&mut a, 0, "MaterialAnimation", 2, &members, &[3, 7, 5, 2], 1)));
    }

    // textures
    let mut tex_ids = Vec::new();
    for (name, w, h, data) in &textures {
        let pbi = a.add(vec![
            F::I32(*h as i32),
            F::I32(*w as i32),
            F::Bytes(Rc::new(data.clone())),
            F::I32(0),
            F::I32(0),
            F::I32(0),
            F::I32(0),
        ]);
        tex_ids.push(a.add(vec![
            F::I32(0x20000011),
            F::Sig(b"TXOB"),
            F::I32(0x5000000),
            F::Str(name.clone()),
            F::I32(0),
            F::Null,
            F::I32(*h as i32),
            F::I32(*w as i32),
            F::I32(0),
            F::I32(0),
            F::I32(1),
            F::Pad(4),
            F::I32(0),
            F::I32(4),
            F::Child(pbi),
        ]));
    }

    // materials
    let mut mat_entries = Vec::new();
    for m in &mats {
        let tex = m.tex.map(|(k, _)| (tex_ids[k], textures[k].0.as_str()));
        mat_entries.push((m.name.clone(), mtob(&mut a, m, tex)));
    }

    // meshes and shapes
    let mut mesh_items = Vec::new();
    for (k, m) in meshes_out.iter().enumerate() {
        let mut f = vec![F::I32(0x1000000), F::Sig(b"SOBJ"), F::I32(0), F::Str(m.name.clone()), F::I32(0), F::Null];
        f.extend([F::I32(m.shape as i32), F::I32(m.material as i32), F::Ref(Some(cmdl)), F::Bool(true), F::U8(0), F::U16(65535), F::Pad(72)]);
        f.push(F::Child(bone_ids[mesh_node_bone[k]]));
        let _ = m.bone;
        mesh_items.push(F::Child(a.add(f)));
    }
    let mut shape_items = Vec::new();
    for sh in &shapes_out {
        let obb = a.add(
            [F::U32(0x80000000)]
                .into_iter()
                .chain([0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0].map(F::F32))
                .collect(),
        );
        let is = a.add(vec![
            F::I32(5123),
            F::I8(0),
            F::Bool(true),
            F::Pad(2),
            F::Bytes(Rc::new(sh.indices.clone())),
            F::I32(0),
            F::I32(0),
            F::I32(0),
            F::I32(0),
            F::I32(0),
            F::I32(0),
            F::I32(0),
        ]);
        let mut pf = Vec::new();
        pf.extend(list(&mut a, vec![F::Child(is)]));
        pf.extend(list(&mut a, vec![F::I32(0)]));
        pf.extend([F::I32(0), F::I32(0)]);
        let prim = a.add(pf);
        let mut psf = Vec::new();
        psf.extend(list(&mut a, sh.related.iter().map(|&r| F::I32(r)).collect()));
        psf.push(F::I32(if sh.skinned { 2 } else { 0 }));
        psf.extend(list(&mut a, vec![F::Child(prim)]));
        let pset = a.add(psf);
        let mut vs_items = Vec::new();
        for (usage, fmt, comps, data) in &sh.streams {
            vs_items.push(F::Child(a.add(vec![
                F::I32(0x40000001),
                F::I32(*usage),
                F::I32(0),
                F::I32(0),
                F::I32(0),
                F::Bytes(Rc::new(data.clone())),
                F::I32(0),
                F::I32(0),
                F::I32(*fmt),
                F::I32(*comps),
                F::F32(1.0),
                F::I32(0),
            ])));
        }
        let mut f = vec![F::I32(0x10000001), F::Sig(b"SOBJ"), F::I32(0), F::Str(sh.name.clone()), F::I32(0), F::Null, F::I32(0), F::Child(obb)];
        f.extend([F::F32(0.0), F::F32(0.0), F::F32(0.0)]);
        f.extend(list(&mut a, vec![F::Child(pset)]));
        f.push(F::I32(0));
        f.extend(list(&mut a, vs_items));
        f.push(F::I32(0));
        shape_items.push(F::Child(a.add(f)));
    }

    // skeleton
    let bone_entries: Vec<(String, Id)> = bones.iter().enumerate().map(|(i, b)| (b.name.clone(), bone_ids[i])).collect();
    let mut skf = vec![F::I32(0x2000000), F::Sig(b"SOBJ"), F::I32(0), F::Str(String::new()), F::I32(0), F::Null];
    skf.extend(dict_info(&mut a, &bone_entries));
    skf.extend([F::Ref(Some(bone_ids[0])), F::I32(0), F::I32(0)]);
    let skeleton = a.add(skf);

    // the model
    let mut f = vec![F::I32(0x40000092), F::Sig(b"CMDL"), F::I32(0x7000000), F::Str("COMMON".into()), F::I32(0), F::Null];
    f.extend([F::I32(1), F::I32(0), F::I32(0), F::Pad(4)]);
    f.extend(dict_info(&mut a, &groups));
    f.extend([1.0f32, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0].map(F::F32));
    f.extend(identity34());
    f.extend(identity34());
    f.extend(list(&mut a, mesh_items));
    f.extend(dict_info(&mut a, &mat_entries));
    f.extend(list(&mut a, shape_items));
    f.extend(EMPTY);
    f.extend([F::I32(1), F::I32(0), F::I32(0), F::Child(skeleton)]);
    a.get_mut(cmdl).fields = f;

    // LUTs
    let shin = 4.0 * 200.0 / (1.0 + 1.0 * 100.0);
    let lut: Vec<f64> = (0..256).map(|i| libm::pow(i as f64 / 256.0, shin)).collect();
    let lut_data = Rc::new(lut_commands(&lut));
    let mut lut_entries = Vec::new();
    for m in &mats {
        lut_entries.push((m.name.clone(), a.add(vec![F::U32(0x80000000), F::Str(String::new()), F::I32(1), F::Bytes(lut_data.clone())])));
    }
    let mut lf = vec![F::U32(0x04000000), F::Sig(b"LUTS"), F::I32(0x04000000), F::Str("LutSet".into()), F::I32(0), F::Null];
    lf.extend(dict_info(&mut a, &lut_entries));
    let luts = a.add(lf);

    // scene environment and light
    let light = a.add(vec![F::I32(0), F::Str("TheLight".into()), F::I32(0)]);
    let mut lsf = vec![F::I32(0)];
    lsf.extend(list(&mut a, vec![F::Child(light)]));
    let light_set = a.add(lsf);
    let mut cf = vec![F::I32(0x800000), F::Sig(b"CENV"), F::I32(0x6000000), F::Str("Scene".into()), F::I32(0), F::Null];
    cf.extend(EMPTY);
    cf.extend(list(&mut a, vec![F::Child(light_set)]));
    cf.extend(EMPTY);
    let cenv = a.add(cf);
    let mut lf = vec![F::I32(0x400000A2), F::Sig(b"CFLT"), F::I32(0x6000000), F::Str("TheLight".into()), F::I32(0), F::Null];
    lf.extend([F::I32(1), F::I32(0), F::I32(0), F::Pad(4), F::I32(0), F::Null]);
    lf.extend([1.0f32, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0].map(F::F32));
    lf.extend(identity34());
    lf.extend(identity34());
    lf.extend([F::I32(1), F::I32(0)]);
    lf.extend([1.0f32; 16].map(F::F32));
    lf.extend([255u8; 16].map(F::U8));
    lf.extend([F::F32(0.0), F::F32(0.0), F::F32(-1.0), F::I32(0), F::I32(0), F::Pad(8), F::I32(0x3F000), F::I32(0x80000), F::Pad(4)]);
    let cflt = a.add(lf);

    // skeletal animation
    let mut canm = None;
    if !s.channels.is_empty() {
        let frame_size = 60.0 * s.channels.iter().flat_map(|c| c.input.iter()).map(|&t| t as f64).fold(f64::NEG_INFINITY, f64::max);
        let mut chans: Vec<&crate::banner3d::scene::Channel> = s.channels.iter().collect();
        chans.sort_by_key(|c| c.node);
        let mut entries = Vec::new();
        let mut i = 0;
        while i < chans.len() {
            let node = chans[i].node;
            let bone_name = bones[bone_of(node)].name.clone();
            // scale xyz, rot xyz, pos xyz
            let mut fields: [Option<Seg>; 9] = Default::default();
            while i < chans.len() && chans[i].node == node {
                let c = chans[i];
                i += 1;
                let inputs: Vec<f64> = c.input.iter().map(|&t| t as f64).collect();
                let lo = inputs.iter().copied().fold(f64::INFINITY, f64::min) * 60.0;
                let hi = inputs.iter().copied().fold(f64::NEG_INFINITY, f64::max) * 60.0;
                let comps = if c.path == Path::Rotation { 4 } else { 3 };
                if c.output.len() != inputs.len() * comps || hi <= lo {
                    return Err(bad("an animation curve is malformed"));
                }
                let mut segs: [Seg; 3] = std::array::from_fn(|_| Seg { start: lo, end: hi, keys: Vec::new() });
                for (k, &t) in inputs.iter().enumerate() {
                    let o: Vec<f64> = c.output[k * comps..(k + 1) * comps].iter().map(|&x| x as f64).collect();
                    let v = if c.path == Path::Rotation {
                        let mut e = quat_to_euler(o[0], o[1], o[2], o[3]);
                        if k > 0 {
                            for (axis, ev) in e.iter_mut().enumerate() {
                                let prev = segs[axis].keys.last().unwrap().1;
                                while *ev < prev - std::f64::consts::PI {
                                    *ev += 2.0 * std::f64::consts::PI;
                                }
                                while *ev > prev + std::f64::consts::PI {
                                    *ev -= 2.0 * std::f64::consts::PI;
                                }
                            }
                        }
                        e
                    } else {
                        [o[0], o[1], o[2]]
                    };
                    for axis in 0..3 {
                        segs[axis].keys.push((t * 60.0, v[axis]));
                    }
                }
                let base = match c.path {
                    Path::Scale => 0,
                    Path::Rotation => 3,
                    Path::Translation => 6,
                };
                for (axis, seg) in segs.into_iter().enumerate() {
                    fields[base + axis] = Some(seg);
                }
            }
            if s.counter_spin.as_deref() == Some(bone_name.as_str()) {
                fields = Default::default();
                // one turn per HOME Menu spin, looping on its own inside a
                // longer animation (the tested banner's spin is its whole length)
                let spin = 60.0 * s.channels.iter().filter(|c| c.node == node).flat_map(|c| c.input.iter()).map(|&t| t as f64).fold(0.0, f64::max);
                fields[4] = Some(Seg { start: 0.0, end: spin, keys: vec![(0.0, 0.0), (spin, 2.0 * std::f64::consts::PI)] });
            }
            const IGNORE: [i32; 9] = [0x10000, 0x20000, 0x40000, 0x80000, 0x100000, 0x200000, 0x800000, 0x1000000, 0x2000000];
            let flags = fields.iter().zip(IGNORE).filter(|(f, _)| f.is_none()).fold(0, |acc, (_, b)| acc | b);
            let mut bf = vec![F::I32(flags), F::Str(bone_name.clone()), F::Str(String::new()), F::Str(String::new()), F::I32(5)];
            for (k, seg) in fields.iter().enumerate() {
                bf.push(match seg {
                    Some(seg) => F::Child(curve(&mut a, seg)),
                    None => F::Null,
                });
                if k == 5 {
                    bf.push(F::Pad(4));
                }
            }
            entries.push((bone_name, a.add(bf)));
        }
        let mut f = vec![
            F::Sig(b"CANM"),
            F::I32(0x05000000),
            F::Str("COMMON".into()),
            F::Str("SkeletalAnimation".into()),
            F::I32(1),
            F::F32(frame_size as f32),
        ];
        f.extend(dict_info(&mut a, &entries));
        f.extend(EMPTY);
        canm = Some(a.add(f));
    }

    // ---- the file
    let root = a.add(Vec::new());
    let mut f = vec![F::Sig(b"CGFX"), F::U16(0xFEFF), F::I16(0x14), F::I32(0x5000000), F::I32(0), F::I32(1), F::Sig(b"DATA"), F::I32(0)];
    f.extend(dict_info(&mut a, &[("COMMON".into(), cmdl)]));
    let tex_entries: Vec<(String, Id)> = textures.iter().zip(&tex_ids).map(|(t, &id)| (t.0.clone(), id)).collect();
    f.extend(dict_info(&mut a, &tex_entries));
    f.extend(dict_info(&mut a, &[("LutSet".into(), luts)]));
    f.extend(EMPTY); // materials
    f.extend(EMPTY); // shaders
    f.extend(EMPTY); // cameras
    f.extend(dict_info(&mut a, &[("TheLight".into(), cflt)]));
    f.extend(EMPTY); // fogs
    f.extend(dict_info(&mut a, &[("Scene".into(), cenv)]));
    match canm {
        Some(c) => f.extend(dict_info(&mut a, &[("COMMON".into(), c)])),
        None => f.extend(EMPTY),
    }
    for _ in 0..5 {
        f.extend(EMPTY);
    }
    a.get_mut(root).fields = f;
    let out = a.finish(root, |a, file_size, section_size, has_imag| {
        let f = &mut a.get_mut(root).fields;
        f[4] = F::I32(file_size as i32);
        f[5] = F::I32(if has_imag { 2 } else { 1 });
        f[7] = F::I32(section_size as i32);
    });
    if out.len() > CGFX_LIMIT {
        return Err(ArtError::TitleScene(format!("the 3D banner is {} bytes, over the HOME Menu's {} byte limit", out.len(), CGFX_LIMIT)));
    }
    Ok(out)
}
