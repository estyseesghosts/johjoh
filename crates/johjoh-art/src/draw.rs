//! Drawing one NitroSystem model: the structure byte code (SBC) interpreter,
//! material evaluation with its animations, joint transforms (basic and Maya
//! scale compensation), envelopes (NODEMIX) and texture matrices (Maya),
//! following NitroSystem's g3d_sbc.c / g3d_cgtool_*.c.

use std::collections::HashMap;

use crate::g3d::{fx, m33, m43, mul, translate, Gx, IDENTITY, M4};
use crate::nitro::anim::{JntAnm, MatAnm, MatAnmResult, Part};
use crate::nitro::model::{Model, MATFLAG_TEXMTX_USE, MATFLAG_WIREFRAME};
use crate::ArtError;

const MAT_COLOR_MASKS: [u32; 8] = [
    0,
    0x7FFF,
    0x7FFF_0000,
    0x7FFF_7FFF,
    0x8000,
    0xFFFF,
    0x7FFF_8000,
    0x7FFF_FFFF,
];

/// NNS_G3dGlbInit defaults the materials fall back to.
pub const GLB_COLOR0: u32 = 0x4210_C210;
pub const GLB_COLOR1: u32 = 0x4210_C210;
pub const GLB_POLY_ATTR: u32 = 0x001F_008F;

/// One drawn model with its animations at their frames.
pub struct Instance<'a> {
    pub model: &'a Model,
    pub joint: Option<(&'a JntAnm, u32)>,
    pub materials: Vec<(&'a MatAnm, u32)>,
    pub trans: [f64; 3],
    pub scale: [f64; 3],
    /// Index of the model's TEX0 in the slice given to the rasteriser.
    pub tex_src: usize,
}

fn err(m: impl Into<String>) -> ArtError {
    ArtError::Decode(m.into())
}

/// Draw `inst` with the camera matrix `view` and the four lights (world
/// direction, BGR555 colour), as NNS_G3dGlbFlushP + NNS_G3dDraw do.
pub fn draw(
    gx: &mut Gx,
    inst: &Instance,
    view: &M4,
    lights: &[([f64; 3], u32); 4],
) -> Result<(), ArtError> {
    let m = inst.model;
    if m.scaling_rule > 1 {
        return Err(err(format!(
            "model scaling rule {} is not supported",
            m.scaling_rule
        )));
    }
    gx.set_mode(2);
    gx.pos = *view;
    let mut v = *view;
    v[3] = [0.0, 0.0, 0.0, 1.0];
    gx.vec = v;
    for (i, (d, c)) in lights.iter().enumerate() {
        gx.set_light(i, *d, *c);
    }
    gx.command(0x30, &[GLB_COLOR0])?;
    gx.command(0x31, &[GLB_COLOR1])?;
    gx.command(0x29, &[GLB_POLY_ATTR])?;
    gx.mult(&translate(inst.trans), true);
    let s = inst.scale;
    gx.command(
        0x1B,
        &[
            (s[0] * 4096.0) as i32 as u32,
            (s[1] * 4096.0) as i32 as u32,
            (s[2] * 4096.0) as i32 as u32,
        ],
    )?;
    gx.tex_src = inst.tex_src;

    let sbc = &m.sbc;
    let at = |i: usize| {
        sbc.get(i)
            .copied()
            .ok_or_else(|| err("the model's structure byte code is truncated"))
    };
    let mut pc = 0;
    let mut visible = true;
    let mut hidden = false;
    let mut cur_mat: Option<usize> = None;
    let mut scale_one: HashMap<usize, bool> = HashMap::new();
    let mut inv_scale: HashMap<usize, [i32; 3]> = HashMap::new();
    loop {
        let op = at(pc)?;
        let opt = op & 0xE0;
        match op & 0x1F {
            0x00 => pc += 1,
            0x01 => break,
            0x02 => {
                visible = at(pc + 2)? & 1 != 0;
                pc += 3;
            }
            0x03 => {
                if visible {
                    gx.restore(at(pc + 1)? as usize)?;
                }
                pc += 2;
            }
            0x04 => {
                let mid = at(pc + 1)? as usize;
                if visible || cur_mat != Some(mid) {
                    hidden = !material(gx, inst, mid)?;
                    cur_mat = Some(mid);
                }
                pc += 2;
            }
            0x05 => {
                if visible && !hidden {
                    let shp = m
                        .shapes
                        .get(at(pc + 1)? as usize)
                        .ok_or_else(|| err("a shape is missing"))?;
                    gx.run_dl(shp)?;
                }
                pc += 2;
            }
            0x06 => {
                let node = at(pc + 1)? as usize;
                let parent = at(pc + 2)? as usize;
                let flags = at(pc + 3)?;
                let mut len = 4;
                if opt == 0x40 || opt == 0x60 {
                    gx.restore(at(if opt == 0x40 { pc + 4 } else { pc + 5 })? as usize)?;
                    len += 1;
                }
                joint(
                    gx,
                    inst,
                    node,
                    parent,
                    flags,
                    &mut scale_one,
                    &mut inv_scale,
                )?;
                if opt == 0x20 || opt == 0x60 {
                    gx.store(at(pc + 4)? as usize)?;
                    len += 1;
                }
                pc += len;
            }
            0x07 | 0x08 => {
                let mut len = 2;
                if opt == 0x40 || opt == 0x60 {
                    gx.restore(at(if opt == 0x40 { pc + 2 } else { pc + 3 })? as usize)?;
                    len += 1;
                }
                billboard(gx, op & 0x1F == 0x08);
                if opt == 0x20 || opt == 0x60 {
                    gx.store(at(pc + 2)? as usize)?;
                    len += 1;
                }
                pc += len;
            }
            0x09 => {
                let dst = at(pc + 1)? as usize;
                let n = at(pc + 2)? as usize;
                let mut pos = [[0.0; 4]; 4];
                let mut dir = [[0.0; 4]; 4];
                for k in 0..n {
                    let src = at(pc + 3 + k * 3)? as usize;
                    let node = at(pc + 4 + k * 3)? as usize;
                    let ratio = at(pc + 5 + k * 3)? as f64 / 256.0;
                    let e = m
                        .evp
                        .get(node)
                        .ok_or_else(|| err("an envelope matrix is missing"))?;
                    let (sp, sv) = gx.stack_entry(src)?;
                    let p = mul(&m43(&e.inv_m), &sp);
                    let d = mul(&m33(&e.inv_n), &sv);
                    for r in 0..4 {
                        for c in 0..4 {
                            pos[r][c] += ratio * p[r][c];
                            dir[r][c] += ratio * d[r][c];
                        }
                    }
                }
                for r in 0..4 {
                    pos[r][3] = if r == 3 { 1.0 } else { 0.0 };
                    dir[r][3] = if r == 3 { 1.0 } else { 0.0 };
                }
                dir[3] = [0.0, 0.0, 0.0, 1.0];
                gx.set_stack(dst, pos, dir)?;
                pc += 3 + 3 * n;
            }
            0x0A => {
                let rd = |o: usize| -> Result<usize, ArtError> {
                    Ok(u32::from_le_bytes([at(o)?, at(o + 1)?, at(o + 2)?, at(o + 3)?]) as usize)
                };
                let start = m.sbc_offset + pc + rd(pc + 1)?;
                let size = rd(pc + 5)?;
                let b = m
                    .raw
                    .get(start..start + size)
                    .ok_or_else(|| err("a CALLDL display list is out of range"))?;
                let w: Vec<u32> = b
                    .chunks_exact(4)
                    .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
                    .collect();
                gx.run_dl(&w)?;
                pc += 9;
            }
            0x0B => {
                let s = if opt == 0 {
                    m.pos_scale
                } else {
                    m.inv_pos_scale
                } as u32;
                gx.command(0x1B, &[s, s, s])?;
                pc += 1;
            }
            c => {
                return Err(err(format!(
                    "structure byte code command {c:#04x} is not supported"
                )))
            }
        }
    }
    Ok(())
}

fn billboard(gx: &mut Gx, y_only: bool) {
    let p = gx.pos;
    let len = |r: usize| (p[r][0] * p[r][0] + p[r][1] * p[r][1] + p[r][2] * p[r][2]).sqrt();
    let mut b = IDENTITY;
    b[3] = p[3];
    if y_only {
        b[1] = p[1];
        b[0] = [len(0), 0.0, 0.0, 0.0];
        b[2] = [0.0, 0.0, len(2), 0.0];
    } else {
        b[0][0] = len(0);
        b[1][1] = len(1);
        b[2][2] = len(2);
    }
    gx.pos = b;
    gx.vec = IDENTITY;
}

#[allow(clippy::too_many_arguments)]
fn joint(
    gx: &mut Gx,
    inst: &Instance,
    node: usize,
    parent: usize,
    flags: u8,
    scale_one: &mut HashMap<usize, bool>,
    inv_scale: &mut HashMap<usize, [i32; 3]>,
) -> Result<(), ArtError> {
    let m = inst.model;
    let own = m.nodes.get(node).ok_or_else(|| err("a node is missing"))?;
    let anim = match inst.joint {
        Some((a, f)) => a.sample(node, f)?,
        None => None,
    };
    let (trans, rot, scale) = match anim {
        Some(r) => (
            match r.trans {
                Part::Identity => None,
                Part::Model => own.trans,
                Part::Value(v) => Some(v),
            },
            match r.rot {
                Part::Identity => None,
                Part::Model => own.rot,
                Part::Value(v) => Some(v),
            },
            match r.scale {
                Part::Identity => None,
                Part::Model => own.scale,
                Part::Value(v) => Some(v),
            },
        ),
        None => (own.trans, own.rot, own.scale),
    };
    let maya = m.scaling_rule == 1;
    if maya && flags & 2 != 0 {
        match scale {
            None => {
                scale_one.insert(node, true);
            }
            Some((_, inv)) => {
                scale_one.insert(node, false);
                inv_scale.insert(node, inv);
            }
        }
    }
    let mut do_trans = trans.is_some();
    let t = trans
        .map(|t| [fx(t[0]), fx(t[1]), fx(t[2])])
        .unwrap_or([0.0; 3]);
    if maya && flags & 1 != 0 && !scale_one.get(&parent).copied().unwrap_or(true) {
        if do_trans {
            gx.mult(&translate(t), false);
            do_trans = false;
        }
        let inv = inv_scale[&parent];
        gx.command(0x1B, &[inv[0] as u32, inv[1] as u32, inv[2] as u32])?;
    }
    if let Some(r) = rot {
        let mut mm = m33(&r);
        if do_trans {
            mm[3] = [t[0], t[1], t[2], 1.0];
        }
        gx.mult(&mm, true);
    } else if do_trans {
        gx.mult(&translate(t), false);
    }
    if let Some((s, _)) = scale {
        gx.command(0x1B, &[s[0] as u32, s[1] as u32, s[2] as u32])?;
    }
    Ok(())
}

/// Evaluate and send material `mid`; false when it is hidden (alpha 0).
fn material(gx: &mut Gx, inst: &Instance, mid: usize) -> Result<bool, ArtError> {
    let model = inst.model;
    let mat = model
        .materials
        .get(mid)
        .ok_or_else(|| err("a material is missing"))?;
    let mask0 = MAT_COLOR_MASKS[((mat.flag >> 6) & 7) as usize];
    let mask1 = MAT_COLOR_MASKS[((mat.flag >> 9) & 7) as usize];
    let mut c0 = (GLB_COLOR0 & !mask0) | (mat.color0 & mask0);
    let mut c1 = (GLB_COLOR1 & !mask1) | (mat.color1 & mask1);
    let mut attr = (GLB_POLY_ATTR & !mat.poly_attr_mask) | (mat.poly_attr & mat.poly_attr_mask);
    let mut tex_image = mat.tex_image;
    let mut pltt = mat.pltt_bytes as u32;
    let mut srt = [
        mat.scale_s,
        mat.scale_t,
        mat.sin_r,
        mat.cos_r,
        mat.trans_s,
        mat.trans_t,
    ];
    let mut texmtx = mat.flag & MATFLAG_TEXMTX_USE != 0;

    let mut res = MatAnmResult::default();
    for (a, f) in &inst.materials {
        a.sample(&mat.name, *f, &mut res)?;
    }
    if let Some(s) = res.srt {
        srt = s;
        texmtx = true;
        tex_image = (tex_image & !0xC000_0000) | (1 << 30);
    }
    if let Some((tex, pal)) = res.pattern {
        let t = model
            .tex
            .as_ref()
            .ok_or_else(|| err("a texture pattern animation needs textures"))?;
        let e = t
            .texture_by_name(&tex)
            .ok_or_else(|| err("a texture pattern names a missing texture"))?;
        tex_image = (tex_image & 0xC00F_0000) | e.param;
        if let Some(p) = pal {
            pltt = t
                .palette_by_name(&p)
                .ok_or_else(|| err("a texture pattern names a missing palette"))?
                .offset as u32;
        }
    }
    if let Some(c) = res.colors {
        c0 = c[0] as u32 | ((c[1] as u32) << 16) | (c0 & 0x8000);
        c1 = c[2] as u32 | ((c[3] as u32) << 16) | (c1 & 0x8000);
        attr = (attr & !0x001F_0000) | ((c[4] as u32 & 31) << 16);
    }
    if attr & 0x001F_0000 == 0 {
        return Ok(false);
    }
    if mat.flag & MATFLAG_WIREFRAME != 0 {
        attr &= !0x001F_0000;
    }
    gx.command(0x30, &[c0])?;
    gx.command(0x31, &[c1])?;
    gx.command(0x29, &[attr])?;
    gx.command(0x2A, &[tex_image])?;
    gx.command(0x2B, &[pltt])?;
    if texmtx {
        if model.tex_mtx_mode != 0 {
            return Err(err(format!(
                "texture matrix mode {} is not supported (only Maya)",
                model.tex_mtx_mode
            )));
        }
        let (w, h) = (mat.orig_w.max(1) as i64, mat.orig_h.max(1) as i64);
        let [ss, st, sin, cos, ts, tt] = srt.map(|v| v as i64);
        let ssin = (ss * sin) >> 12;
        let scos = (ss * cos) >> 12;
        let tsin = (st * sin) >> 12;
        let tcos = (st * cos) >> 12;
        let mut m = IDENTITY;
        m[0][0] = scos as f64;
        m[1][1] = tcos as f64;
        m[0][1] = -tsin as f64 * h as f64 / w as f64;
        m[1][0] = ssin as f64 * w as f64 / h as f64;
        m[3][0] = (((ss - (ssin + scos)) * w) << 3) as f64 - (((ss * ts) >> 8) * w) as f64;
        m[3][1] = (((tsin - tcos - st + 0x2000) * h) << 3) as f64 + (((st * tt) >> 8) * h) as f64;
        let (mw, mh) = (mat.mag_w as f64 / 4096.0, mat.mag_h as f64 / 4096.0);
        m[0][0] *= mw;
        m[0][1] *= mw;
        m[3][0] *= mw;
        m[1][0] *= mh;
        m[1][1] *= mh;
        m[3][1] *= mh;
        for r in [0, 1, 3] {
            for c in 0..2 {
                m[r][c] /= 4096.0;
            }
        }
        gx.tex = m;
    }
    Ok(true)
}
