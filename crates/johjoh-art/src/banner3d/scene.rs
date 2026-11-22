//! The banner as a small glTF-like scene, laid out like the hardware-tested
//! reference (pokeplatinum-3ds `tools/banner3d/scene.py`): optional backdrop
//! card at the back, the title-screen legendary from the user's ROM in the
//! middle playing its idle, and the logo in front.
//!
//! Values are kept at the precision the reference's glTF round trip gives
//! them: node transforms as f64 (JSON), vertex/animation data as f32.
//!
//! Coordinates are in the HOME Menu banner camera's space: camera at
//! (0, 1, 44.786) looking down -Z, 30 degree vertical field of view.

use super::linalg::{self, M4};
use super::parts::Parts;
use crate::ArtError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AlphaMode {
    Opaque,
    Mask,
    Blend,
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub translation: Option<[f64; 3]>,
    pub rotation: Option<[f64; 4]>,
    pub scale: Option<[f64; 3]>,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
    pub children: Vec<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Attr {
    Position,
    Normal,
    TexCoord0,
    Joints0,
    Weights0,
}

#[derive(Clone, Debug)]
pub enum AttrData {
    F32(Vec<f32>),
    U8(Vec<u8>),
}

#[derive(Clone, Debug)]
pub struct Primitive {
    /// In glTF attribute order (POSITION, NORMAL, TEXCOORD_0, JOINTS_0, WEIGHTS_0).
    pub attrs: Vec<(Attr, usize, AttrData)>,
    pub indices: Vec<u16>,
    pub material: usize,
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub name: String,
    pub primitives: Vec<Primitive>,
}

#[derive(Clone, Debug)]
pub struct Material {
    pub name: String,
    pub mode: AlphaMode,
    pub texture: Option<usize>,
    /// Material (diffuse) colour multiplied with the texture, 0..1 RGB.
    pub color: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct Image {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub image: usize,
    pub clamp: bool,
}

#[derive(Clone, Debug)]
pub struct Skin {
    pub joints: Vec<usize>,
    /// Column-major 4x4 per joint.
    pub ibm: Vec<[f32; 16]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Path {
    Translation,
    Rotation,
    Scale,
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub node: usize,
    pub path: Path,
    /// Seconds.
    pub input: Vec<f32>,
    /// 3 (translation/scale) or 4 (rotation) components per key.
    pub output: Vec<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    pub textures: Vec<Texture>,
    pub skins: Vec<Skin>,
    pub channels: Vec<Channel>,
    /// Bones that face the screen (cards).
    pub billboards: Vec<String>,
    /// Node whose rotation curve is replaced by a counter-spin (the
    /// reference's "autorotate"), if any.
    pub counter_spin: Option<String>,
}

/// A flat picture placed in the scene.
#[derive(Clone, Debug)]
pub struct Card {
    pub name: String,
    pub width_px: u32,
    pub height_px: u32,
    pub rgba: Vec<u8>,
    /// Width in banner units.
    pub width: f64,
    pub center: [f64; 3],
    pub mode: AlphaMode,
}

/// Placement of the legendary (one recipe per game).
#[derive(Clone, Debug)]
pub struct Placement {
    /// Prefix for the legendary's node names ("Giratina" -> "GiratinaRoot").
    pub node_prefix: &'static str,
    /// Prefix for its material names ("gira" -> "gira_<material>").
    pub material_prefix: &'static str,
    pub fps: f64,
    pub key_step: usize,
    pub max_joints: usize,
    pub width: f64,
    pub pos: [f64; 3],
    pub pitch_deg: f64,
    pub yaw_deg: f64,
    pub hover: f64,
    /// Turn against the HOME Menu's own spin, so the model holds still.
    pub counter_spin: bool,
    pub spin_seconds: f64,
    /// Fixed texture-coordinate offsets: (texture name, v offset).
    pub uv_offsets: Vec<(String, f64)>,
    /// Only joints that the kept geometry uses become bones.
    pub prune_joints: bool,
    /// Bake the DS material's lighting (a light from above) into this many
    /// shade bands per material, as material colours (0: unlit, as tested).
    pub shade_bands: usize,
    /// Size and centre the model by its animated poses rather than its rest
    /// pose (a model whose animation also scales it).
    pub fit_animated: bool,
}

/// The DS lighting response of a material for a facing `ndl` (0..1).
fn lit(m: &super::nitro::Material, ndl: f64) -> [f64; 3] {
    let k = 0.45 + 0.75 * ndl;
    std::array::from_fn(|i| (m.emission[i] + m.ambient[i] + m.diffuse[i] * k).clamp(0.0, 1.0))
}

fn pow2(n: u32) -> u32 {
    let mut p = 8;
    while p < n {
        p <<= 1;
    }
    p
}

struct Builder {
    s: Scene,
    accessors: usize,
}

impl Builder {
    fn node(&mut self, parent: usize, n: Node) -> usize {
        self.s.nodes.push(n);
        let i = self.s.nodes.len() - 1;
        self.s.nodes[parent].children.push(i);
        i
    }
    fn acc(&mut self) -> usize {
        self.accessors += 1;
        self.accessors - 1
    }
    fn texture(&mut self, w: u32, h: u32, rgba: Vec<u8>, name: &str, clamp: bool) -> usize {
        self.s.images.push(Image { name: name.into(), width: w, height: h, rgba });
        self.s.textures.push(Texture { image: self.s.images.len() - 1, clamp });
        self.s.textures.len() - 1
    }
    fn material(&mut self, name: &str, tex: Option<usize>, mode: AlphaMode) -> usize {
        self.s.materials.push(Material { name: name.into(), mode, texture: tex, color: [1.0; 3] });
        self.s.materials.len() - 1
    }
    fn card(&mut self, c: &Card) -> Result<usize, ArtError> {
        let (w, h) = (c.width_px, c.height_px);
        if w == 0 || h == 0 || w > 256 || h > 256 || c.rgba.len() != (w * h * 4) as usize {
            return Err(ArtError::TitleScene(format!("the banner's {} picture is {w}x{h}, not within 256x256", c.name)));
        }
        let (tw, th) = (pow2(w), pow2(h));
        let mut canvas = vec![0u8; (tw * th * 4) as usize];
        for y in 0..h as usize {
            let (src, dst) = (y * w as usize * 4, y * tw as usize * 4);
            canvas[dst..dst + w as usize * 4].copy_from_slice(&c.rgba[src..src + w as usize * 4]);
        }
        let tex = self.texture(tw, th, canvas, &c.name, true);
        let mat = self.material(&c.name, Some(tex), c.mode);
        let height = c.width * h as f64 / w as f64;
        let [cx, cy, cz] = c.center;
        let (x0, x1, y0, y1) = (cx - c.width / 2.0, cx + c.width / 2.0, cy - height / 2.0, cy + height / 2.0);
        let (u1, v1) = (w as f64 / tw as f64, h as f64 / th as f64);
        let f = |v: &[f64]| v.iter().map(|&x| x as f32).collect::<Vec<f32>>();
        let attrs = vec![
            (Attr::Position, self.acc(), AttrData::F32(f(&[x0, y0, cz, x1, y0, cz, x1, y1, cz, x0, y1, cz]))),
            (Attr::Normal, self.acc(), AttrData::F32(f(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]))),
            (Attr::TexCoord0, self.acc(), AttrData::F32(f(&[0.0, v1, u1, v1, u1, 0.0, 0.0, 0.0]))),
        ];
        self.acc();
        self.s.meshes.push(Mesh { name: c.name.clone(), primitives: vec![Primitive { attrs, indices: vec![0, 1, 2, 0, 2, 3], material: mat }] });
        let mesh = self.s.meshes.len() - 1;
        Ok(self.node(0, Node { name: c.name.clone(), mesh: Some(mesh), ..Default::default() }))
    }
}

/// Python's round(x, nd) as an equality key (ties to even on the exact
/// binary value; -0.0 and 0.0 are the same key).
fn round_key(x: f64, nd: usize) -> u64 {
    let s = format!("{x:.nd$}");
    let v: f64 = s.parse().unwrap_or(x);
    (v + 0.0).to_bits()
}

fn f32s(v: impl IntoIterator<Item = f64>) -> Vec<f32> {
    v.into_iter().map(|x| x as f32).collect()
}

/// Build the scene: `back` cards (behind), the legendary, then `front` cards.
pub fn build(parts: &Parts, p: &Placement, back: &[Card], front: &[Card]) -> Result<Scene, ArtError> {
    let mut b = Builder { s: Scene::default(), accessors: 0 };
    b.s.nodes.push(Node { name: "COMMON".into(), ..Default::default() });
    let face = b.node(0, Node { name: "autorotate".into(), ..Default::default() });
    for c in back {
        b.card(c)?;
        b.s.billboards.push(c.name.clone());
    }

    let model = &parts.model;
    let mats = &model.materials;
    let inst = &parts.inst_rest;
    let world = |v: &super::parts::Vertex| linalg::point(&inst[v.inst], &v.local);
    let tris: Vec<&super::parts::Tri> = parts.tris.iter().collect();
    if tris.is_empty() {
        return Err(ArtError::TitleScene("the legendary's model has no triangles".into()));
    }
    let pts: Vec<[f64; 3]> = if p.fit_animated && !parts.frames.is_empty() {
        let mut v = Vec::new();
        for fr in parts.frames.iter().step_by(p.key_step.max(1)) {
            v.extend(tris.iter().flat_map(|t| t.v.iter().map(|x| linalg::point(&fr[x.inst], &x.local))));
        }
        v
    } else {
        tris.iter().flat_map(|t| t.v.iter().map(world)).collect()
    };
    let lo = |k: usize| pts.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min);
    let hi = |k: usize| pts.iter().map(|q| q[k]).fold(f64::NEG_INFINITY, f64::max);
    let scale = p.width / (hi(0) - lo(0));
    let (pitch, yaw) = (p.pitch_deg.to_radians(), p.yaw_deg.to_radians());
    let q_turn = linalg::quat_mul(&[libm::sin(pitch / 2.0), 0.0, 0.0, libm::cos(pitch / 2.0)], &[0.0, libm::sin(yaw / 2.0), 0.0, libm::cos(yaw / 2.0)]);
    let rt = linalg::quat_matrix(&q_turn);
    let rp: Vec<[f64; 3]> = pts.iter().map(|q| linalg::apply(&rt, q)).collect();
    let mut c = [0.0; 3];
    for (k, ck) in c.iter_mut().enumerate() {
        let mn = rp.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min);
        let mx = rp.iter().map(|q| q[k]).fold(f64::NEG_INFINITY, f64::max);
        *ck = (mn + mx) / 2.0;
    }
    let mid = linalg::apply(&linalg::transpose(&rt), &c);
    let gira = b.node(
        face,
        Node { name: format!("{}Root", p.node_prefix), translation: Some(p.pos), rotation: Some(q_turn), scale: Some([scale; 3]), ..Default::default() },
    );
    let center = b.node(gira, Node { name: format!("{}Center", p.node_prefix), translation: Some([-mid[0], -mid[1], -mid[2]]), ..Default::default() });
    let hover = b.node(center, Node { name: format!("{}Hover", p.node_prefix), ..Default::default() });

    // shade bands: (model material, colour) per triangle
    let mut vmats: Vec<(usize, [f64; 3])> = Vec::new();
    let mut tri_vm: Vec<usize> = Vec::with_capacity(tris.len());
    if p.shade_bands == 0 {
        vmats.extend((0..mats.len()).map(|i| (i, [1.0; 3])));
        tri_vm.extend(tris.iter().map(|t| t.mat));
    } else {
        // a light from straight above, in model space
        let l = linalg::apply(&linalg::transpose(&rt), &[0.0, 1.0, 0.0]);
        let nb = p.shade_bands.max(2);
        let key = |c: &[f64; 3]| c.map(|x| (x * 255.0).round() as i64);
        for t in &tris {
            let mut n = [0.0; 3];
            for v in &t.v {
                let vn = linalg::normalize(linalg::apply(&linalg::upper3(&inst[v.inst]), &v.normal));
                for k in 0..3 {
                    n[k] += vn[k];
                }
            }
            // wrapped, so the sides stay lit while the HOME Menu turns it
            let ndl = ((linalg::dot(&linalg::normalize(n), &l) + 0.6) / 1.6).max(0.0);
            let band = (ndl * (nb - 1) as f64).round() / (nb - 1) as f64;
            let c = lit(&mats[t.mat], band);
            let vm = match vmats.iter().position(|(m, cc)| *m == t.mat && key(cc) == key(&c)) {
                Some(i) => i,
                None => {
                    vmats.push((t.mat, c));
                    vmats.len() - 1
                }
            };
            tri_vm.push(vm);
        }
        // in model material order, brightest band first
        let mut order: Vec<usize> = (0..vmats.len()).collect();
        order.sort_by(|&a, &b| vmats[a].0.cmp(&vmats[b].0).then(vmats[b].1.iter().sum::<f64>().total_cmp(&vmats[a].1.iter().sum::<f64>())));
        let mut remap = vec![0; vmats.len()];
        for (new, &old) in order.iter().enumerate() {
            remap[old] = new;
        }
        vmats = order.iter().map(|&o| vmats[o]).collect();
        tri_vm.iter_mut().for_each(|v| *v = remap[*v]);
    }

    // textures and materials
    let mut gtex: Vec<(String, usize, bool)> = Vec::new();
    let used_mat = |i: usize| !p.prune_joints || tris.iter().any(|t| t.mat == i);
    for (mi, m) in mats.iter().enumerate() {
        if !used_mat(mi) {
            continue;
        }
        if let Some(tn) = &m.texture {
            if gtex.iter().any(|(n, _, _)| n == tn) {
                continue;
            }
            let (_, (w, h, rgba)) = parts.images.iter().find(|(n, _)| n == tn).ok_or_else(|| ArtError::Decode(format!("texture {tn} is missing")))?;
            let opaque = rgba.chunks_exact(4).all(|px| px[3] == 255);
            let t = b.texture(*w, *h, rgba.clone(), tn, false);
            gtex.push((tn.clone(), t, opaque));
        }
    }
    let mut gmat = Vec::with_capacity(vmats.len());
    for (vi, &(mi, color)) in vmats.iter().enumerate() {
        let m = &mats[mi];
        let band = vmats[..vi].iter().filter(|(o, _)| *o == mi).count();
        let name = if band == 0 { format!("{}_{}", p.material_prefix, m.name) } else { format!("{}_{}_{band}", p.material_prefix, m.name) };
        if !used_mat(mi) {
            gmat.push(usize::MAX);
            continue;
        }
        let g = match &m.texture {
            Some(tn) => {
                let &(_, t, opaque) = gtex.iter().find(|(n, _, _)| n == tn).unwrap();
                b.material(&name, Some(t), if opaque { AlphaMode::Opaque } else { AlphaMode::Mask })
            }
            None => b.material(&name, None, AlphaMode::Opaque),
        };
        b.s.materials[g].color = color;
        gmat.push(g);
    }

    // joints: one node per instance, posed in model space
    let mut jnodes = vec![usize::MAX; inst.len()];
    for (i, m) in inst.iter().enumerate() {
        if p.prune_joints && !tris.iter().any(|t| t.v.iter().any(|v| v.inst == i)) {
            continue;
        }
        let (t, q, s) = linalg::decompose(m);
        jnodes[i] = b.node(hover, Node { name: format!("gj{i}"), translation: Some(t), rotation: Some(q), scale: Some(s), ..Default::default() });
    }
    // parts using at most max_joints joints each; every vertex follows one joint
    let joint_set = |t: &super::parts::Tri| {
        let mut js: Vec<usize> = t.v.iter().map(|v| v.inst).collect();
        js.sort_unstable();
        js.dedup();
        js
    };
    let mut sorted: Vec<usize> = (0..tris.len()).collect();
    sorted.sort_by(|&a, &b| joint_set(tris[a]).cmp(&joint_set(tris[b])));
    // (joint set, [(material, triangles)] in first-use order)
    let mut groups: Vec<(Vec<usize>, Vec<(usize, Vec<&super::parts::Tri>)>)> = Vec::new();
    for ti in sorted {
        let (t, vm) = (tris[ti], tri_vm[ti]);
        let js = joint_set(t);
        let mut placed = false;
        for g in groups.iter_mut() {
            let mut u = g.0.clone();
            u.extend(&js);
            u.sort_unstable();
            u.dedup();
            if u.len() <= p.max_joints {
                g.0 = u;
                match g.1.iter_mut().find(|(m, _)| *m == vm) {
                    Some((_, ts)) => ts.push(t),
                    None => g.1.push((vm, vec![t])),
                }
                placed = true;
                break;
            }
        }
        if !placed {
            groups.push((js, vec![(vm, vec![t])]));
        }
    }
    let uv_offset = |m: usize| -> f64 {
        mats[vmats[m].0].texture.as_ref().and_then(|tn| p.uv_offsets.iter().find(|(n, _)| n == tn)).map_or(0.0, |(_, v)| *v)
    };
    for (gi, (joints, bymat)) in groups.iter().enumerate() {
        let jidx = |j: usize| joints.iter().position(|&x| x == j).unwrap();
        let mut prims = Vec::new();
        for (mat, ts) in bymat {
            let (mut pp, mut nn, mut uvs, mut jj, mut wt, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let mut seen: std::collections::HashMap<(usize, [u64; 3], [u64; 2], [u64; 3]), u16> = std::collections::HashMap::new();
            let off = uv_offset(*mat);
            for t in ts {
                for v in &t.v {
                    let w = world(v);
                    let n = linalg::normalize(linalg::apply(&linalg::upper3(&inst[v.inst]), &v.normal));
                    let uv = (v.uv.0, if off != 0.0 { v.uv.1 + off } else { v.uv.1 + 0.0 });
                    let key = (
                        v.inst,
                        [round_key(w[0], 4), round_key(w[1], 4), round_key(w[2], 4)],
                        [round_key(uv.0, 5), round_key(uv.1, 5)],
                        [round_key(n[0], 3), round_key(n[1], 3), round_key(n[2], 3)],
                    );
                    let next = seen.len();
                    let i = *seen.entry(key).or_insert_with(|| {
                        pp.extend(f32s(w));
                        nn.extend(f32s(n));
                        uvs.extend(f32s([uv.0, uv.1]));
                        jj.extend([jidx(v.inst) as u8, 0, 0, 0]);
                        wt.extend([1.0f32, 0.0, 0.0, 0.0]);
                        next as u16
                    });
                    if seen.len() > u16::MAX as usize {
                        return Err(ArtError::TitleScene("a banner part has too many vertices".into()));
                    }
                    idx.push(i);
                }
            }
            prims.push(Primitive {
                attrs: vec![
                    (Attr::Position, b.acc(), AttrData::F32(pp)),
                    (Attr::Normal, b.acc(), AttrData::F32(nn)),
                    (Attr::TexCoord0, b.acc(), AttrData::F32(uvs)),
                    (Attr::Joints0, b.acc(), AttrData::U8(jj)),
                    (Attr::Weights0, b.acc(), AttrData::F32(wt)),
                ],
                indices: idx,
                material: gmat[*mat],
            });
        }
        let mut ibm = Vec::with_capacity(joints.len());
        for &j in joints {
            let inv = linalg::inverse(&inst[j]).ok_or_else(|| ArtError::Decode("a joint matrix is singular".into()))?;
            let mut a = [0f32; 16];
            for col in 0..4 {
                for row in 0..4 {
                    a[col * 4 + row] = inv[row][col] as f32;
                }
            }
            ibm.push(a);
        }
        b.s.skins.push(Skin { joints: joints.iter().map(|&j| jnodes[j]).collect(), ibm });
        b.s.meshes.push(Mesh { name: format!("gpart{gi}"), primitives: prims });
        let (mesh, skin) = (b.s.meshes.len() - 1, b.s.skins.len() - 1);
        b.node(hover, Node { name: format!("gpart{gi}"), mesh: Some(mesh), skin: Some(skin), ..Default::default() });
    }

    for c in front {
        b.card(c)?;
        b.s.billboards.push(c.name.clone());
    }

    // animation
    let frames = &parts.frames;
    if !frames.is_empty() {
        let mut keys: Vec<usize> = (0..frames.len()).step_by(p.key_step).collect();
        if *keys.last().unwrap() != frames.len() - 1 {
            keys.push(frames.len() - 1);
        }
        let t_in = f32s(keys.iter().map(|&k| k as f64 / p.fps));
        for (i, &jn) in jnodes.iter().enumerate() {
            if jn == usize::MAX {
                continue;
            }
            let trs: Vec<_> = keys.iter().map(|&k| linalg::decompose(&frames[k][i])).collect();
            let flat = |x: &([f64; 3], [f64; 4], [f64; 3])| -> Vec<f64> { x.0.iter().chain(&x.1).chain(&x.2).copied().collect() };
            let first = &trs[0];
            // a part the animation holds still away from its rest pose (e.g.
            // a model whose animation also scales it) keeps that pose
            let rest = linalg::decompose(&inst[i]);
            if p.fit_animated && !linalg::close(&flat(first), &flat(&rest), 1e-4, 1e-5) {
                let node = &mut b.s.nodes[jn];
                node.translation = Some(first.0);
                node.rotation = Some(first.1);
                node.scale = Some(first.2);
            }
            if trs.iter().all(|x| linalg::close(&flat(x), &flat(first), 1e-4, 1e-5)) {
                continue;
            }
            if trs.iter().any(|x| !linalg::close(&x.0, &first.0, 1e-3, 1e-5)) {
                b.s.channels.push(Channel { node: jn, path: Path::Translation, input: t_in.clone(), output: f32s(trs.iter().flat_map(|x| x.0)) });
            }
            if trs.iter().any(|x| !linalg::close(&x.1, &first.1, 1e-5, 1e-5)) {
                b.s.channels.push(Channel { node: jn, path: Path::Rotation, input: t_in.clone(), output: f32s(trs.iter().flat_map(|x| x.1)) });
            }
            if trs.iter().any(|x| !linalg::close(&x.2, &first.2, 1e-4, 1e-5)) {
                b.s.channels.push(Channel { node: jn, path: Path::Scale, input: t_in.clone(), output: f32s(trs.iter().flat_map(|x| x.2)) });
            }
        }
        let lp = (frames.len() - 1) as f64 / p.fps;
        let n = 24usize;
        if p.hover != 0.0 {
            let th = f32s((0..=n).map(|i| lp * i as f64 / n as f64));
            let out = f32s((0..=n).flat_map(|i| [0.0, p.hover * libm::sin(2.0 * std::f64::consts::PI * i as f64 / n as f64), 0.0]));
            b.s.channels.push(Channel { node: hover, path: Path::Translation, input: th, output: out });
        }
    }
    if p.counter_spin {
        b.s.channels.push(Channel {
            node: face,
            path: Path::Rotation,
            input: vec![0.0, p.spin_seconds as f32],
            output: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        });
        b.s.counter_spin = Some("autorotate".into());
    }
    Ok(b.s)
}

/// Every instance's model-space matrix at rest (for previews).
pub fn rest(parts: &Parts) -> &[M4] {
    &parts.inst_rest
}
