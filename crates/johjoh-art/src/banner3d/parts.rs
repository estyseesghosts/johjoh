//! An NSBMD model (+ NSBCA joint animation) as rigidly bound parts: every
//! vertex belongs to one matrix-stack entry (an "instance"), stored in that
//! entry's local space, plus every instance's model-space matrix for each
//! animation frame. Port of the hardware-tested reference build
//! (pokeplatinum-3ds `tools/banner3d/giratina_parts.py`), plus NitroSystem's
//! skinning command (the reference model has none): a blended stack entry
//! becomes its own instance.

use std::collections::HashMap;

use super::linalg::{self, M4};
use super::nitro::{self, Model, Op};
use crate::ArtError;

#[derive(Clone, Debug)]
pub struct Vertex {
    pub inst: usize,
    pub local: [f64; 3],
    pub uv: (f64, f64),
    pub normal: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct Tri {
    pub mat: usize,
    pub v: [Vertex; 3],
}

struct Run<'a> {
    inst_mats: Vec<M4>,
    inv_cache: HashMap<usize, M4>,
    model: &'a Model,
}

impl Run<'_> {
    fn new_instance(&mut self, m: &M4) -> usize {
        self.inst_mats.push(*m);
        self.inst_mats.len() - 1
    }
    fn inv(&mut self, i: usize) -> Result<M4, ArtError> {
        if let Some(m) = self.inv_cache.get(&i) {
            return Ok(*m);
        }
        let m = linalg::inverse(&self.inst_mats[i]).ok_or_else(|| ArtError::Decode("a joint matrix is singular".into()))?;
        self.inv_cache.insert(i, m);
        Ok(m)
    }
}

fn stack_get(stack: &[(Option<usize>, M4)], i: usize) -> Result<(Option<usize>, M4), ArtError> {
    stack.get(i).copied().ok_or_else(|| ArtError::Decode("matrix stack index out of range".into()))
}

/// Simulate the render commands: (instance matrices, triangles).
pub fn run(model: &Model, objmats: &[M4], want_geometry: bool, keep: &dyn Fn(&nitro::Material) -> bool) -> Result<(Vec<M4>, Vec<Tri>), ArtError> {
    let id = linalg::eye4();
    let mut stack: Vec<(Option<usize>, M4)> = vec![(None, id); 32];
    let (mut cur_inst, mut cur): (Option<usize>, M4) = (None, id);
    let mut r = Run { inst_mats: Vec::new(), inv_cache: HashMap::new(), model };
    let mut tris = Vec::new();
    let mut mat = 0usize;
    let objmat = |i: u8| objmats.get(i as usize).copied().ok_or_else(|| ArtError::Decode("object index out of range".into()));

    for op in &model.ops {
        match *op {
            Op::Load(a) => (cur_inst, cur) = stack_get(&stack, a as usize)?,
            Op::Store(a) => {
                let same = cur_inst.is_some_and(|i| linalg::close_m(&r.inst_mats[i], &cur, 1e-8, 1e-5));
                if !same {
                    cur_inst = Some(r.new_instance(&cur));
                }
                *stack.get_mut(a as usize).ok_or_else(|| ArtError::Decode("matrix stack index out of range".into()))? = (cur_inst, cur);
            }
            Op::Skin(ref terms) => {
                let mut acc = [[0.0; 4]; 4];
                for &(slot, ib, w) in terms {
                    let (_, m) = stack_get(&stack, slot as usize)?;
                    let inv = r.model.inv_binds.get(ib as usize).ok_or_else(|| ArtError::Decode("inverse bind out of range".into()))?;
                    let p = linalg::mul(&m, inv);
                    for i in 0..4 {
                        for j in 0..4 {
                            acc[i][j] += w * p[i][j];
                        }
                    }
                }
                cur = acc;
                cur_inst = None;
            }
            Op::MulObj(a) => {
                cur = linalg::mul(&cur, &objmat(a)?);
                cur_inst = None;
            }
            Op::ScaleUp => {
                cur = linalg::mul(&cur, &linalg::scale4(model.up));
                cur_inst = None;
            }
            Op::ScaleDown => {
                cur = linalg::mul(&cur, &linalg::scale4(model.down));
                cur_inst = None;
            }
            Op::Mat(a) => mat = a as usize,
            Op::Draw(a) => {
                let m = model.materials.get(mat).ok_or_else(|| ArtError::Decode("material index out of range".into()))?;
                let dim = (m.width.max(1) as f64, m.height.max(1) as f64);
                let want_geometry = want_geometry && keep(m);
                if cur_inst.is_none() {
                    cur_inst = Some(r.new_instance(&cur));
                }
                let (mut g_inst, mut g_cur) = (cur_inst.unwrap(), cur);
                let mut vtx = [0.0f64; 3];
                let mut uv = (0.0, 0.0);
                let mut nrm = [0.0, 0.0, 1.0];
                let mut prim: Vec<Vertex> = Vec::new();
                let mut ptype = 0u32;
                let flush = |prim: &[Vertex], ptype: u32, tris: &mut Vec<Tri>| {
                    let n = prim.len();
                    let p = |i: usize| prim[i].clone();
                    let mut out: Vec<[Vertex; 3]> = Vec::new();
                    match ptype {
                        0 => {
                            let mut i = 0;
                            while i + 2 < n {
                                out.push([p(i), p(i + 1), p(i + 2)]);
                                i += 3;
                            }
                        }
                        1 => {
                            let mut i = 0;
                            while i + 3 < n {
                                out.push([p(i), p(i + 1), p(i + 2)]);
                                out.push([p(i), p(i + 2), p(i + 3)]);
                                i += 4;
                            }
                        }
                        2 => {
                            for i in 0..n.saturating_sub(2) {
                                out.push(if i % 2 == 0 { [p(i), p(i + 1), p(i + 2)] } else { [p(i), p(i + 2), p(i + 1)] });
                            }
                        }
                        _ => {
                            let mut i = 0;
                            while i + 3 < n {
                                out.push([p(i), p(i + 1), p(i + 3)]);
                                out.push([p(i), p(i + 3), p(i + 2)]);
                                i += 2;
                            }
                        }
                    }
                    for v in out {
                        tris.push(Tri { mat, v });
                    }
                };
                let piece = model.pieces.get(a as usize).ok_or_else(|| ArtError::Decode("piece index out of range".into()))?;
                for (c, p) in nitro::gpu_cmds(&piece.cmds) {
                    let p0 = p.first().copied().unwrap_or(0);
                    if c == 0x14 {
                        let (gi, gc) = stack_get(&stack, (p0 & 31) as usize)?;
                        g_cur = gc;
                        g_inst = match gi {
                            Some(i) => i,
                            None => r.new_instance(&g_cur),
                        };
                        continue;
                    }
                    if !want_geometry {
                        continue;
                    }
                    match c {
                        0x1b => {
                            g_cur = linalg::mul(&g_cur, &linalg::diag4([nitro::fx32(p[0]), nitro::fx32(p[1]), nitro::fx32(p[2]), 1.0]));
                        }
                        0x40 => {
                            flush(&prim, ptype, &mut tris);
                            prim.clear();
                            ptype = p0 & 3;
                        }
                        0x41 => {
                            flush(&prim, ptype, &mut tris);
                            prim.clear();
                        }
                        0x22 => {
                            let s = nitro::fix(p0 & 0xFFFF, 1, 11, 4);
                            let t = nitro::fix(p0 >> 16, 1, 11, 4);
                            uv = (s / dim.0, t / dim.1);
                        }
                        0x21 => {
                            for (k, n) in nrm.iter_mut().enumerate() {
                                *n = nitro::fix(nitro::bits(p0, 10 * k as u32, 10 * k as u32 + 10), 1, 0, 9);
                            }
                        }
                        0x23..=0x28 => {
                            match c {
                                0x23 => vtx = [nitro::fx16(p0 & 0xFFFF), nitro::fx16(p0 >> 16), nitro::fx16(p[1] & 0xFFFF)],
                                0x24 => {
                                    for (k, v) in vtx.iter_mut().enumerate() {
                                        *v = nitro::fix(nitro::bits(p0, 10 * k as u32, 10 * k as u32 + 10), 1, 3, 6);
                                    }
                                }
                                0x25 => vtx = [nitro::fx16(p0 & 0xFFFF), nitro::fx16(p0 >> 16), vtx[2]],
                                0x26 => vtx = [nitro::fx16(p0 & 0xFFFF), vtx[1], nitro::fx16(p0 >> 16)],
                                0x27 => vtx = [vtx[0], nitro::fx16(p0 & 0xFFFF), nitro::fx16(p0 >> 16)],
                                _ => {
                                    for (k, v) in vtx.iter_mut().enumerate() {
                                        *v += nitro::fix(nitro::bits(p0, 10 * k as u32, 10 * k as u32 + 10), 1, 0, 9) / 8.0;
                                    }
                                }
                            }
                            let inv = r.inv(g_inst)?;
                            let world = linalg::point(&g_cur, &vtx);
                            let local = linalg::point(&inv, &world);
                            let n_w = linalg::apply(&linalg::upper3(&g_cur), &nrm);
                            let n_l = linalg::normalize(linalg::apply(&linalg::upper3(&inv), &n_w));
                            prim.push(Vertex { inst: g_inst, local, uv, normal: n_l });
                        }
                        _ => {}
                    }
                }
                flush(&prim, ptype, &mut tris);
            }
        }
    }
    Ok((r.inst_mats, tris))
}

pub struct Parts {
    pub model: Model,
    pub inst_rest: Vec<M4>,
    pub tris: Vec<Tri>,
    /// Instance matrices for every animation frame.
    pub frames: Vec<Vec<M4>>,
    /// Decoded textures by name, in first-use order.
    pub images: Vec<(String, (u32, u32, Vec<u8>))>,
}

/// `keep` picks the materials whose geometry is wanted (the rest of the
/// model, e.g. a sky dome or the sea, is left out).
pub fn build(nsbmd: &[u8], nsbca: Option<&[u8]>, keep: &dyn Fn(&nitro::Material) -> bool) -> Result<Parts, ArtError> {
    let f = nitro::read_nsbmd(nsbmd)?;
    let model = f.models[0].clone();
    let anim = match nsbca {
        Some(d) => nitro::read_nsbca(d)?.into_iter().next(),
        None => None,
    };
    let (inst_rest, tris) = run(&model, &nitro::object_matrices(&model, None, 0), true, keep)?;
    let mut frames = Vec::new();
    if let Some(anim) = &anim {
        for fr in 0..anim.frames {
            let (mats, _) = run(&model, &nitro::object_matrices(&model, Some(anim), fr), false, keep)?;
            if mats.len() != inst_rest.len() {
                return Err(ArtError::Decode("the animation changes the model's matrix layout".into()));
            }
            frames.push(mats);
        }
    }
    let mut images: Vec<(String, (u32, u32, Vec<u8>))> = Vec::new();
    for m in model.materials.iter().filter(|m| keep(m)) {
        if let Some(tn) = &m.texture {
            if images.iter().any(|(n, _)| n == tn) {
                continue;
            }
            let t = f.textures.get(tn).ok_or_else(|| ArtError::Decode(format!("texture {tn} is missing")))?;
            let pal = m.palette.as_ref().and_then(|p| f.palettes.get(p)).copied().unwrap_or(0);
            images.push((tn.clone(), nitro::decode_texture(t, &f.pal_data, pal)?));
        }
    }
    Ok(Parts { model, inst_rest, tris, frames, images })
}
