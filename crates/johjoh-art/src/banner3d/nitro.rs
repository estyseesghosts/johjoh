//! NSBMD models and NSBCA joint animations read for the 3D banner, in f64 and
//! with the sampling of the hardware-tested reference build (pokeplatinum-3ds
//! `tools/banner3d/nitro.py`, format knowledge from apicula). Every read is
//! bounds-checked; malformed data is an error.

use std::collections::BTreeMap;

use super::linalg::{self, M3, M4};
use crate::ArtError;

fn err(m: impl Into<String>) -> ArtError {
    ArtError::Decode(m.into())
}

pub fn bits(x: u32, lo: u32, hi: u32) -> u32 {
    ((x as u64 >> lo) & ((1u64 << (hi - lo)) - 1)) as u32
}

pub fn fix(x: u32, sign: u32, ib: u32, fb: u32) -> f64 {
    let n = sign + ib + fb;
    let mut v = bits(x, 0, n) as i64;
    if sign != 0 && v & (1 << (ib + fb)) != 0 {
        v -= 1 << n;
    }
    v as f64 / (1u64 << fb) as f64
}

pub fn fx32(x: u32) -> f64 {
    fix(x, 1, 19, 12)
}

pub fn fx16(x: u32) -> f64 {
    fix(x, 1, 3, 12)
}

#[derive(Clone, Copy)]
pub struct Buf<'a>(pub &'a [u8]);

impl<'a> Buf<'a> {
    pub fn u8(&self, o: usize) -> Result<u32, ArtError> {
        self.0.get(o).map(|&b| b as u32).ok_or_else(|| err("NSBMD read past the end"))
    }
    pub fn u16(&self, o: usize) -> Result<u32, ArtError> {
        let b = self.0.get(o..o + 2).ok_or_else(|| err("NSBMD read past the end"))?;
        Ok(u16::from_le_bytes([b[0], b[1]]) as u32)
    }
    pub fn u32(&self, o: usize) -> Result<u32, ArtError> {
        let b = self.0.get(o..o + 4).ok_or_else(|| err("NSBMD read past the end"))?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn slice(&self, a: usize, b: usize) -> Result<&'a [u8], ArtError> {
        self.0.get(a..b).ok_or_else(|| err("NSBMD read past the end"))
    }
}

/// (data offset, name) for each entry of a Nitro info block at `o`.
fn info_block(b: Buf, o: usize, datum_size: u32) -> Result<Vec<(usize, String)>, ArtError> {
    let count = b.u8(o + 1)? as usize;
    let data_hdr = o + 12 + 4 * count;
    if b.u16(data_hdr)? != datum_size {
        return Err(err("unexpected Nitro dictionary entry size"));
    }
    let data0 = data_hdr + 4;
    let names0 = data0 + count * datum_size as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let raw = b.slice(names0 + 16 * i, names0 + 16 * i + 16)?;
        let end = raw.iter().rposition(|&c| c != 0).map_or(0, |p| p + 1);
        let name: String = raw[..end].iter().map(|&c| c as char).collect();
        out.push((data0 + i * datum_size as usize, name));
    }
    Ok(out)
}

fn sections<'a>(data: &'a [u8], stamp: &[u8; 4]) -> Result<(Buf<'a>, Vec<usize>), ArtError> {
    if data.len() < 16 || &data[..4] != stamp {
        return Err(err(format!("not a {} file", String::from_utf8_lossy(stamp))));
    }
    let b = Buf(data);
    let n = b.u16(14)? as usize;
    let mut offs = Vec::with_capacity(n);
    for i in 0..n {
        offs.push(b.u32(16 + 4 * i)? as usize);
    }
    Ok((b, offs))
}

pub fn pivot_mat(select: u32, neg: u32, a: f64, b: f64) -> M3 {
    if select >= 9 {
        return linalg::cols3([-a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    let o = if neg & 1 != 0 { -1.0 } else { 1.0 };
    let c = if neg & 2 != 0 { -b } else { b };
    let d = if neg & 4 != 0 { -a } else { a };
    let z = 0.0;
    linalg::cols3(match select {
        0 => [o, z, z, z, a, b, z, c, d],
        1 => [z, o, z, a, z, b, c, z, d],
        2 => [z, z, o, a, b, z, c, d, z],
        3 => [z, a, b, o, z, z, z, c, d],
        4 => [a, z, b, z, o, z, c, z, d],
        5 => [a, b, z, z, z, o, c, d, z],
        6 => [z, a, b, z, c, d, o, z, z],
        7 => [a, z, b, c, z, d, z, o, z],
        _ => [a, b, z, c, d, z, z, z, o],
    })
}

pub fn basis_mat(inp4: [u32; 5]) -> M3 {
    let [in0, in1, in2, in3, in4] = inp4;
    let inp = [in4, in0, in1, in2, in3];
    let mut out = [0u32; 6];
    for (i, &x) in inp.iter().enumerate() {
        out[i] = bits(x, 3, 16);
        out[5] = (out[5] << 3) | bits(x, 0, 3);
    }
    let f = |x: u32| fix(x, 1, 0, 12);
    let a = [f(out[1]), f(out[2]), f(out[3])];
    let bb = [f(out[4]), f(out[0]), f(out[5])];
    let c = linalg::cross(&a, &bb);
    [[a[0], bb[0], c[0]], [a[1], bb[1], c[1]], [a[2], bb[2], c[2]]]
}

#[derive(Clone, Debug)]
pub enum Op {
    /// (stack slot, inverse-bind index, weight)
    Skin(Vec<(u8, u8, f64)>),
    Store(u8),
    Load(u8),
    Mat(u8),
    Draw(u8),
    MulObj(u8),
    ScaleUp,
    ScaleDown,
}

#[derive(Clone, Debug)]
pub struct Object {
    pub name: String,
    pub t: Option<[f64; 3]>,
    pub r: Option<M3>,
    pub s: Option<[f64; 3]>,
    pub matrix: M4,
}

#[derive(Clone, Debug)]
pub struct Material {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub texture: Option<String>,
    pub palette: Option<String>,
    /// The material's light response (0..1 RGB): diffuse, ambient, emission.
    pub diffuse: [f64; 3],
    pub ambient: [f64; 3],
    pub emission: [f64; 3],
}

fn light_rgb(c: u32) -> [f64; 3] {
    [(c & 31) as f64 / 31.0, ((c >> 5) & 31) as f64 / 31.0, ((c >> 10) & 31) as f64 / 31.0]
}

#[derive(Clone, Debug)]
pub struct Piece {
    pub name: String,
    pub cmds: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub name: String,
    pub objects: Vec<Object>,
    pub materials: Vec<Material>,
    pub pieces: Vec<Piece>,
    pub inv_binds: Vec<M4>,
    pub ops: Vec<Op>,
    pub up: f64,
    pub down: f64,
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub params: u32,
    pub fmt: u32,
    pub w: u32,
    pub h: u32,
    pub d1: Vec<u8>,
    pub d2: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Nsbmd {
    pub models: Vec<Model>,
    pub textures: BTreeMap<String, Texture>,
    pub palettes: BTreeMap<String, usize>,
    pub pal_data: Vec<u8>,
}

fn rc_len(op: u32) -> Option<usize> {
    Some(match op {
        0x00 | 0x01 | 0x0b | 0x2b | 0x40 | 0x80 => 0,
        0x02 | 0x0c | 0x0d | 0x47 => 2,
        0x03 | 0x04 | 0x05 | 0x07 | 0x08 | 0x24 | 0x44 => 1,
        0x06 => 3,
        0x26 | 0x46 => 4,
        0x66 => 5,
        _ => return None,
    })
}

fn parse_render_cmds(b: Buf, mut o: usize) -> Result<Vec<Op>, ArtError> {
    let mut ops = Vec::new();
    loop {
        let op = b.u8(o)?;
        o += 1;
        if op == 0x09 {
            let cnt = b.u8(o + 1)? as usize;
            let p = b.slice(o, o + 2 + 3 * cnt)?;
            o += 2 + 3 * cnt;
            let terms = (0..cnt).map(|i| (p[2 + 3 * i], p[3 + 3 * i], p[4 + 3 * i] as f64 / 256.0)).collect();
            ops.push(Op::Skin(terms));
            ops.push(Op::Store(p[0]));
            continue;
        }
        let n = rc_len(op).ok_or_else(|| err(format!("unknown NSBMD render command {op:#04x}")))?;
        let p = b.slice(o, o + n)?;
        o += n;
        match op {
            0x01 => return Ok(ops),
            0x03 => ops.push(Op::Load(p[0])),
            0x04 | 0x24 | 0x44 => ops.push(Op::Mat(p[0])),
            0x05 => ops.push(Op::Draw(p[0])),
            0x06 | 0x26 | 0x46 | 0x66 => {
                let store = match op {
                    0x26 | 0x66 => Some(p[3]),
                    _ => None,
                };
                let load = match op {
                    0x46 => Some(p[3]),
                    0x66 => Some(p[4]),
                    _ => None,
                };
                if let Some(l) = load {
                    ops.push(Op::Load(l));
                }
                ops.push(Op::MulObj(p[0]));
                if let Some(s) = store {
                    ops.push(Op::Store(s));
                }
            }
            0x0b => ops.push(Op::ScaleUp),
            0x2b => ops.push(Op::ScaleDown),
            _ => {}
        }
    }
}

fn read_object(b: Buf, mut o: usize, name: String) -> Result<Object, ArtError> {
    let flags = b.u16(o)?;
    let m0 = b.u16(o + 2)?;
    o += 4;
    let mut t = None;
    let mut r = None;
    let mut s = None;
    if bits(flags, 0, 1) == 0 {
        t = Some([fx32(b.u32(o)?), fx32(b.u32(o + 4)?), fx32(b.u32(o + 8)?)]);
        o += 12;
    }
    if bits(flags, 3, 4) != 0 {
        let (a, bb) = (fx16(b.u16(o)?), fx16(b.u16(o + 2)?));
        o += 4;
        r = Some(pivot_mat(bits(flags, 4, 8), bits(flags, 8, 12), a, bb));
    } else if bits(flags, 1, 2) == 0 {
        let mut v = [0.0; 9];
        v[0] = fx16(m0);
        for i in 0..8 {
            v[i + 1] = fx16(b.u16(o + 2 * i)?);
        }
        o += 16;
        r = Some(linalg::cols3(v));
    }
    if bits(flags, 2, 3) == 0 {
        s = Some([fx32(b.u32(o)?), fx32(b.u32(o + 4)?), fx32(b.u32(o + 8)?)]);
    }
    Ok(Object { name, t, r, s, matrix: linalg::trs(t, r.as_ref(), s) })
}

fn read_model(b: Buf, o: usize, name: String) -> Result<Model, ArtError> {
    let sbc = b.u32(o + 4)? as usize;
    let mats = b.u32(o + 8)? as usize;
    let pieces = b.u32(o + 12)? as usize;
    let invb = b.u32(o + 16)? as usize;
    let num_obj = b.u8(o + 23)? as usize;
    let up = fx32(b.u32(o + 28)?);
    let down = fx32(b.u32(o + 32)?);
    let objs_o = o + 64;
    let mut objects = Vec::new();
    for (dp, n) in info_block(b, objs_o, 4)? {
        objects.push(read_object(b, objs_o + b.u32(dp)? as usize, n)?);
    }
    let mo = o + mats;
    let tex_pair = b.u16(mo)? as usize;
    let pal_pair = b.u16(mo + 2)? as usize;
    let mut materials = Vec::new();
    for (dp, n) in info_block(b, mo + 4, 4)? {
        let q = mo + b.u32(dp)? as usize;
        let (dif_amb, spe_emi) = (b.u32(q + 4)?, b.u32(q + 8)?);
        materials.push(Material {
            name: n,
            width: b.u16(q + 32)?,
            height: b.u16(q + 34)?,
            texture: None,
            palette: None,
            diffuse: light_rgb(dif_amb),
            ambient: light_rgb(dif_amb >> 16),
            emission: light_rgb(spe_emi >> 16),
        });
    }
    for (dp, n) in info_block(b, mo + tex_pair, 4)? {
        let (off, num) = (b.u16(dp)? as usize, b.u8(dp + 2)? as usize);
        for i in 0..num {
            let mi = b.u8(mo + off + i)? as usize;
            materials.get_mut(mi).ok_or_else(|| err("texture bound to a missing material"))?.texture = Some(n.clone());
        }
    }
    for (dp, n) in info_block(b, mo + pal_pair, 4)? {
        let (off, num) = (b.u16(dp)? as usize, b.u8(dp + 2)? as usize);
        for i in 0..num {
            let mi = b.u8(mo + off + i)? as usize;
            materials.get_mut(mi).ok_or_else(|| err("palette bound to a missing material"))?.palette = Some(n.clone());
        }
    }
    let po = o + pieces;
    let mut plist = Vec::new();
    for (dp, n) in info_block(b, po, 4)? {
        let q = po + b.u32(dp)? as usize;
        let (co, cl) = (b.u32(q + 8)? as usize, b.u32(q + 12)? as usize);
        plist.push(Piece { name: n, cmds: b.slice(q + co, q + co + cl)?.to_vec() });
    }
    let mut inv_binds = Vec::new();
    let mut io = o + invb;
    for _ in 0..num_obj {
        if io + 84 > b.0.len() {
            break;
        }
        let mut m = linalg::eye4();
        for c in 0..4 {
            for r in 0..3 {
                m[r][c] = fx32(b.u32(io + 4 * (3 * c + r))?);
            }
        }
        inv_binds.push(m);
        io += 84;
    }
    Ok(Model { name, objects, materials, pieces: plist, inv_binds, ops: parse_render_cmds(b, o + sbc)?, up, down })
}

fn read_tex0(b: Buf, o: usize, out: &mut Nsbmd) -> Result<(), ArtError> {
    let tex_off = b.u16(o + 14)? as usize;
    let tex_block = b.u32(o + 20)? as usize;
    let c1 = b.u32(o + 36)? as usize;
    let c2 = b.u32(o + 40)? as usize;
    let pal_len = (b.u16(o + 48)? as usize) << 3;
    let pal_dict = b.u32(o + 52)? as usize;
    let pal_block = b.u32(o + 56)? as usize;
    out.pal_data = b.slice(o + pal_block, o + pal_block + pal_len)?.to_vec();
    const BPP: [usize; 8] = [0, 8, 2, 4, 8, 2, 8, 16];
    for (dp, n) in info_block(b, o + tex_off, 8)? {
        let params = b.u32(dp)?;
        let fmt = bits(params, 26, 29);
        let w = 8u32 << bits(params, 20, 23);
        let h = 8u32 << bits(params, 23, 26);
        let off = (bits(params, 0, 16) as usize) << 3;
        let ln = (w * h) as usize * BPP[fmt as usize] / 8;
        let (d1, d2) = if fmt == 5 {
            (b.slice(o + c1 + off, o + c1 + off + ln)?.to_vec(), b.slice(o + c2 + off / 2, o + c2 + off / 2 + ln / 2)?.to_vec())
        } else {
            (b.slice(o + tex_block + off, o + tex_block + off + ln)?.to_vec(), Vec::new())
        };
        out.textures.insert(n, Texture { params, fmt, w, h, d1, d2 });
    }
    for (dp, n) in info_block(b, o + pal_dict, 4)? {
        out.palettes.insert(n, (b.u16(dp)? as usize) << 3);
    }
    Ok(())
}

pub fn read_nsbmd(data: &[u8]) -> Result<Nsbmd, ArtError> {
    let (b, offs) = sections(data, b"BMD0")?;
    let mut out = Nsbmd::default();
    for so in offs {
        match b.slice(so, so + 4)? {
            b"MDL0" => {
                for (dp, n) in info_block(b, so + 8, 4)? {
                    out.models.push(read_model(b, so + b.u32(dp)? as usize, n)?);
                }
            }
            b"TEX0" => read_tex0(b, so, &mut out)?,
            _ => {}
        }
    }
    if out.models.is_empty() {
        return Err(err("the NSBMD has no model"));
    }
    Ok(out)
}

fn rgb555(c: u32, a: u8) -> [u8; 4] {
    let e = |x: u32| ((x << 3) | (x >> 2)) as u8;
    [e(bits(c, 0, 5)), e(bits(c, 5, 10)), e(bits(c, 10, 15)), a]
}

/// A texture as RGBA8 rows, top row first.
pub fn decode_texture(t: &Texture, pal_data: &[u8], pal_off: usize) -> Result<(u32, u32, Vec<u8>), ArtError> {
    let (w, h, fmt, d) = (t.w, t.h, t.fmt, &t.d1);
    let c0t = bits(t.params, 29, 30) != 0;
    let pal = |i: usize| -> u32 {
        let o = pal_off + 2 * i;
        if o + 2 <= pal_data.len() {
            u16::from_le_bytes([pal_data[o], pal_data[o + 1]]) as u32
        } else {
            0
        }
    };
    let mut px: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
    match fmt {
        2..=4 => {
            let bpp = match fmt {
                2 => 2,
                3 => 4,
                _ => 8,
            };
            for &byte in d {
                let mut k = 0;
                while k < 8 {
                    let u = bits(byte as u32, k, k + bpp) as usize;
                    px.extend(rgb555(pal(u), if u == 0 && c0t { 0 } else { 255 }));
                    k += bpp;
                }
            }
        }
        1 => {
            for &x in d {
                let a = bits(x as u32, 5, 8);
                let a5 = (a << 2) | (a >> 1);
                px.extend(rgb555(pal(bits(x as u32, 0, 5) as usize), ((a5 << 3) | (a5 >> 2)) as u8));
            }
        }
        6 => {
            for &x in d {
                let a5 = bits(x as u32, 3, 8);
                px.extend(rgb555(pal(bits(x as u32, 0, 3) as usize), ((a5 << 3) | (a5 >> 2)) as u8));
            }
        }
        7 => {
            for i in 0..(w * h) as usize {
                let c = u16::from_le_bytes([d[2 * i], d[2 * i + 1]]) as u32;
                px.extend(rgb555(c, if c & 0x8000 != 0 { 255 } else { 0 }));
            }
        }
        5 => {
            let d2 = &t.d2;
            let nbx = (w / 4) as usize;
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let bi = nbx * (y / 4) + x / 4;
                    let block = u32::from_le_bytes(d.get(4 * bi..4 * bi + 4).ok_or_else(|| err("4x4 texture too short"))?.try_into().unwrap());
                    let extra = u16::from_le_bytes(d2.get(2 * bi..2 * bi + 2).ok_or_else(|| err("4x4 texture too short"))?.try_into().unwrap()) as u32;
                    let sh = 2 * (4 * (y % 4) + x % 4) as u32;
                    let texel = bits(block, sh, sh + 2);
                    let mode = bits(extra, 14, 16);
                    let pa = (bits(extra, 0, 14) << 1) as usize;
                    let col = |n: usize| rgb555(pal(pa + n), 255);
                    let mix = |p: [u8; 4], q: [u8; 4], wp: f64, wq: f64, dd: f64| -> [u8; 4] {
                        let mut o = [0u8; 4];
                        for i in 0..4 {
                            o[i] = ((wp * p[i] as f64 + wq * q[i] as f64) / dd) as u8;
                        }
                        o
                    };
                    let v = if texel == 3 && (mode == 0 || mode == 1) {
                        [0, 0, 0, 0]
                    } else if mode == 1 && texel == 2 {
                        mix(col(0), col(1), 1.0, 1.0, 2.0)
                    } else if mode == 3 && texel == 2 {
                        mix(col(1), col(0), 3.0, 5.0, 8.0)
                    } else if mode == 3 && texel == 3 {
                        mix(col(0), col(1), 3.0, 5.0, 8.0)
                    } else {
                        col(texel as usize)
                    };
                    px.extend(v);
                }
            }
        }
        _ => return Err(err(format!("texture format {fmt} is not supported"))),
    }
    if px.len() != (w * h * 4) as usize {
        return Err(err("texture data has the wrong size"));
    }
    Ok((w, h, px))
}

// ---------------------------------------------------------------- GPU commands

fn gpu_n(op: u8) -> Option<usize> {
    Some(match op {
        0x00 | 0x11 | 0x15 | 0x41 => 0,
        0x10 | 0x12 | 0x13 | 0x14 | 0x20 | 0x21 | 0x22 | 0x24 | 0x25 | 0x26 | 0x27 | 0x28 | 0x29 | 0x2a | 0x2b | 0x30
        | 0x31 | 0x32 | 0x33 | 0x40 | 0x50 | 0x60 | 0x72 => 1,
        0x16 | 0x18 => 16,
        0x17 | 0x19 => 12,
        0x1a => 9,
        0x1b | 0x1c | 0x70 => 3,
        0x23 | 0x71 => 2,
        0x34 => 32,
        _ => return None,
    })
}

/// The packed geometry command list, as (command, params); stops at the end or
/// at an unknown command.
pub fn gpu_cmds(cmds: &[u8]) -> Vec<(u8, Vec<u32>)> {
    let mut out = Vec::new();
    let mut i = 0;
    'outer: while i + 4 <= cmds.len() {
        let ops = [cmds[i], cmds[i + 1], cmds[i + 2], cmds[i + 3]];
        i += 4;
        for op in ops {
            let Some(n) = gpu_n(op) else { break 'outer };
            let mut params = Vec::with_capacity(n);
            for k in 0..n {
                let o = i + 4 * k;
                // struct.unpack_from fails on a short buffer; treat as the end
                let Some(b) = cmds.get(o..o + 4) else { break 'outer };
                params.push(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            }
            i += 4 * n;
            out.push((op, params));
        }
    }
    out
}

// ---------------------------------------------------------------- animation

#[derive(Clone, Debug)]
pub struct CurveInfo {
    pub start: u32,
    pub end: u32,
    pub width: u32,
    pub rate: u32,
}

#[derive(Clone, Debug)]
pub enum Curve<T> {
    Const(T),
    Samples(CurveInfo, Vec<T>),
}

#[derive(Clone, Debug)]
pub struct JointCurves {
    pub flags: u32,
    pub t: [Option<Curve<f64>>; 3],
    pub r: Option<Curve<M3>>,
    pub s: [Option<Curve<f64>>; 3],
}

#[derive(Clone, Debug)]
pub struct JointAnim {
    pub name: String,
    pub frames: u32,
    pub curves: Vec<JointCurves>,
}

pub fn read_nsbca(data: &[u8]) -> Result<Vec<JointAnim>, ArtError> {
    let (b, offs) = sections(data, b"BCA0")?;
    let mut anims = Vec::new();
    for so in offs {
        if b.slice(so, so + 4)? != b"JNT0" {
            continue;
        }
        for (dp, n) in info_block(b, so + 8, 4)? {
            anims.push(read_anim(b, so + b.u32(dp)? as usize, n)?);
        }
    }
    Ok(anims)
}

fn read_anim(b: Buf, base: usize, name: String) -> Result<JointAnim, ArtError> {
    if b.slice(base, base + 4)? != b"J\0AC" {
        return Err(err("not a joint animation"));
    }
    let nframes = b.u16(base + 4)?;
    let nobj = b.u16(base + 6)? as usize;
    let pivot = base + b.u32(base + 12)? as usize;
    let basis = base + b.u32(base + 16)? as usize;
    let fetch = |x: u32| -> Result<M3, ArtError> {
        let idx = bits(x, 0, 15) as usize;
        if bits(x, 15, 16) != 0 {
            let sn = b.u16(pivot + 6 * idx)?;
            let a = b.u16(pivot + 6 * idx + 2)?;
            let bb = b.u16(pivot + 6 * idx + 4)?;
            Ok(pivot_mat(bits(sn, 0, 4), bits(sn, 4, 8), fx16(a), fx16(bb)))
        } else {
            let mut v = [0u32; 5];
            for (k, x) in v.iter_mut().enumerate() {
                *x = b.u16(basis + 10 * idx + 2 * k)?;
            }
            Ok(basis_mat(v))
        }
    };
    let info = |x: u32| CurveInfo { start: bits(x, 0, 16), end: bits(x, 16, 28), width: bits(x, 28, 30), rate: bits(x, 30, 32) };
    let count = |inf: &CurveInfo| (inf.end.saturating_sub(inf.start) >> inf.rate) as usize;
    let mut curves = Vec::with_capacity(nobj);
    for k in 0..nobj {
        let mut o = base + b.u16(base + 20 + 2 * k)? as usize;
        let flags = b.u16(o)?;
        o += 4;
        let mut c = JointCurves { flags, t: [None, None, None], r: None, s: [None, None, None] };
        if bits(flags, 0, 1) != 0 {
            curves.push(c);
            continue;
        }
        if bits(flags, 1, 3) == 0 {
            for i in 0..3 {
                if bits(flags, 3 + i, 4 + i) != 0 {
                    c.t[i as usize] = Some(Curve::Const(fx32(b.u32(o)?)));
                    o += 4;
                } else {
                    let inf = info(b.u32(o)?);
                    let off = base + b.u32(o + 4)? as usize;
                    o += 8;
                    let n = count(&inf);
                    let mut vals = Vec::with_capacity(n);
                    for j in 0..n {
                        vals.push(if inf.width == 0 { fx32(b.u32(off + 4 * j)?) } else { fx16(b.u16(off + 2 * j)?) });
                    }
                    c.t[i as usize] = Some(Curve::Samples(inf, vals));
                }
            }
        }
        if bits(flags, 6, 8) == 0 {
            if bits(flags, 8, 9) != 0 {
                c.r = Some(Curve::Const(fetch(b.u16(o)?)?));
                o += 4;
            } else {
                let inf = info(b.u32(o)?);
                let off = base + b.u32(o + 4)? as usize;
                o += 8;
                let n = count(&inf);
                let mut vals = Vec::with_capacity(n);
                for j in 0..n {
                    vals.push(fetch(b.u16(off + 2 * j)?)?);
                }
                c.r = Some(Curve::Samples(inf, vals));
            }
        }
        if bits(flags, 9, 11) == 0 {
            for i in 0..3 {
                if bits(flags, 11 + i, 12 + i) != 0 {
                    c.s[i as usize] = Some(Curve::Const(fx32(b.u32(o)?)));
                    o += 8;
                } else {
                    let inf = info(b.u32(o)?);
                    let off = base + b.u32(o + 4)? as usize;
                    o += 8;
                    let n = count(&inf);
                    let mut vals = Vec::with_capacity(n);
                    for j in 0..n {
                        vals.push(if inf.width == 0 { fx32(b.u32(off + 8 * j)?) } else { fx16(b.u16(off + 4 * j)?) });
                    }
                    c.s[i as usize] = Some(Curve::Samples(inf, vals));
                }
            }
        }
        curves.push(c);
    }
    Ok(JointAnim { name, frames: nframes, curves })
}

trait Lerp: Clone {
    fn lerp(&self, b: &Self, g: f64) -> Self;
}

impl Lerp for f64 {
    fn lerp(&self, b: &f64, g: f64) -> f64 {
        self * (1.0 - g) + b * g
    }
}

impl Lerp for M3 {
    fn lerp(&self, b: &M3, g: f64) -> M3 {
        let mut o = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                o[i][j] = self[i][j].lerp(&b[i][j], g);
            }
        }
        o
    }
}

fn sample<T: Lerp>(curve: &Option<Curve<T>>, default: T, frame: u32) -> T {
    match curve {
        None => default,
        Some(Curve::Const(v)) => v.clone(),
        Some(Curve::Samples(inf, vals)) => {
            if vals.is_empty() {
                return default;
            }
            if frame <= inf.start {
                return vals[0].clone();
            }
            let pos = (frame - inf.start) as f64 / (1u64 << inf.rate) as f64;
            let lo = pos.floor() as usize;
            if lo >= vals.len() - 1 {
                return vals[vals.len() - 1].clone();
            }
            let g = pos - lo as f64;
            vals[lo].lerp(&vals[lo + 1], g)
        }
    }
}

/// Each object's matrix: the rest pose, or `anim` at `frame`.
pub fn object_matrices(model: &Model, anim: Option<&JointAnim>, frame: u32) -> Vec<M4> {
    let mut mats = Vec::with_capacity(model.objects.len());
    for (i, ob) in model.objects.iter().enumerate() {
        let Some(c) = anim.and_then(|a| a.curves.get(i)) else {
            mats.push(ob.matrix);
            continue;
        };
        let f = c.flags;
        if f & 1 != 0 {
            mats.push(linalg::eye4());
            continue;
        }
        let t = if f & 2 != 0 {
            [0.0; 3]
        } else if f & 4 != 0 {
            ob.t.unwrap_or([0.0; 3])
        } else {
            [sample(&c.t[0], 0.0, frame), sample(&c.t[1], 0.0, frame), sample(&c.t[2], 0.0, frame)]
        };
        let r = if f & 0x40 != 0 {
            linalg::eye3()
        } else if f & 0x80 != 0 {
            ob.r.unwrap_or_else(linalg::eye3)
        } else {
            sample(&c.r, linalg::eye3(), frame)
        };
        let s = if f & 0x200 != 0 {
            [1.0; 3]
        } else if f & 0x400 != 0 {
            ob.s.unwrap_or([1.0; 3])
        } else {
            [sample(&c.s[0], 1.0, frame), sample(&c.s[1], 1.0, frame), sample(&c.s[2], 1.0, frame)]
        };
        mats.push(linalg::trs(Some(t), Some(&r), Some(s)));
    }
    mats
}
