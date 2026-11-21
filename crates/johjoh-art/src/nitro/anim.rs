//! Animations sampled at whole frames, the way the title screens advance
//! them (one FX32_ONE per frame, so NitroSystem never interpolates):
//! NSBCA joint, NSBTA texture SRT, NSBTP texture pattern, NSBMA material
//! colour. Sampling mirrors NitroSystem's g3d_anm_*.c bit for bit.

use super::{bytes, err, find, g3d_sections, i16_at, i32_at, u16_at, u32_at, u8_at, Dict};
use crate::ArtError;

const STEP_MASK: u32 = 0xC000_0000;
const STEP_2: u32 = 0x4000_0000;
const LAST_MASK: u32 = 0x1FFF_0000;

fn first_anim<'a>(
    data: &'a [u8],
    magic: &[u8; 4],
    sec: &[u8; 4],
) -> Result<(&'a [u8], Dict<'a>, usize), ArtError> {
    let s = find(&g3d_sections(data, magic)?, sec)?.data;
    let d = Dict::parse(s, 8)?;
    if d.is_empty() {
        return Err(err("the animation file holds no animation"));
    }
    let o = d.offset(0)?;
    Ok((s, d, o))
}

// ---- joint animation (NSBCA) ---------------------------------------------

#[derive(Clone, Debug)]
pub struct JntAnm {
    pub num_frame: u32,
    data: Vec<u8>,
    tags: Vec<usize>,
    ofs_rot3: usize,
    ofs_rot5: usize,
}

/// One node's animated transform (None = take the model's own / identity
/// as described by the enum).
#[derive(Clone, Debug, PartialEq)]
pub enum Part<T> {
    Identity,
    Model,
    Value(T),
}

#[derive(Clone, Debug)]
pub struct JntResult {
    pub trans: Part<[i32; 3]>,
    pub rot: Part<[i32; 9]>,
    /// Scale and inverse scale.
    pub scale: Part<([i32; 3], [i32; 3])>,
}

impl JntAnm {
    pub fn parse(file: &[u8]) -> Result<JntAnm, ArtError> {
        let (s, _, o) = first_anim(file, b"BCA0", b"JNT0")?;
        let a = &s[o..];
        if u8_at(a, 0)? != b'J' {
            return Err(err("the joint animation has an unexpected header"));
        }
        let num_frame = u16_at(a, 4)? as u32;
        let num_node = u16_at(a, 6)? as usize;
        let ofs_rot3 = u32_at(a, 12)? as usize;
        let ofs_rot5 = u32_at(a, 16)? as usize;
        let tags = (0..num_node)
            .map(|i| Ok(u16_at(a, 20 + i * 2)? as usize))
            .collect::<Result<_, ArtError>>()?;
        Ok(JntAnm {
            num_frame,
            data: a.to_vec(),
            tags,
            ofs_rot3,
            ofs_rot5,
        })
    }

    pub fn num_nodes(&self) -> usize {
        self.tags.len()
    }

    /// The transform of node `node` at whole frame `frame` (clamped).
    pub fn sample(&self, node: usize, frame: u32) -> Result<Option<JntResult>, ArtError> {
        if node >= self.tags.len() {
            return Ok(None);
        }
        let d = &self.data;
        // NitroSystem maps the node to its data through the tag's top byte.
        let idx = (u32_at(d, self.tags[node])? >> 24) as usize;
        let t0 = *self
            .tags
            .get(idx)
            .ok_or_else(|| err("a joint animation tag is out of range"))?;
        let frame = frame.min(self.num_frame.saturating_sub(1));
        let tag = u32_at(d, t0)?;
        if tag & 1 != 0 {
            return Ok(Some(JntResult {
                trans: Part::Identity,
                rot: Part::Identity,
                scale: Part::Identity,
            }));
        }
        let mut p = t0 + 4;
        let trans = if tag & 2 != 0 {
            Part::Identity
        } else if tag & 4 != 0 {
            Part::Model
        } else {
            let mut v = [0; 3];
            for (k, val) in v.iter_mut().enumerate() {
                if tag & (8 << k) != 0 {
                    *val = i32_at(d, p)?;
                    p += 4;
                } else {
                    *val = self.trans(u32_at(d, p)?, u32_at(d, p + 4)? as usize, frame)?;
                    p += 8;
                }
            }
            Part::Value(v)
        };
        let rot = if tag & 0x40 != 0 {
            Part::Identity
        } else if tag & 0x80 != 0 {
            Part::Model
        } else if tag & 0x100 != 0 {
            let r = self.rot_by_idx(u32_at(d, p)?)?;
            p += 4;
            Part::Value(r)
        } else {
            let r = self.rot(u32_at(d, p)?, u32_at(d, p + 4)? as usize, frame)?;
            p += 8;
            Part::Value(r)
        };
        let scale = if tag & 0x200 != 0 {
            Part::Identity
        } else if tag & 0x400 != 0 {
            Part::Model
        } else {
            let mut s = [0; 3];
            let mut inv = [0; 3];
            for k in 0..3 {
                let q = p + k * 8;
                if tag & (0x800 << k) != 0 {
                    s[k] = i32_at(d, q)?;
                    inv[k] = i32_at(d, q + 4)?;
                } else {
                    let (a, b) = self.scale(u32_at(d, q)?, u32_at(d, q + 4)? as usize, frame)?;
                    s[k] = a;
                    inv[k] = b;
                }
            }
            Part::Value((s, inv))
        };
        Ok(Some(JntResult { trans, rot, scale }))
    }

    fn val(&self, values: usize, fx16: bool, i: usize) -> Result<i32, ArtError> {
        if fx16 {
            Ok(i16_at(&self.data, values + i * 2)? as i32)
        } else {
            i32_at(&self.data, values + i * 4)
        }
    }

    /// getTransData_.
    fn trans(&self, info: u32, values: usize, frame: u32) -> Result<i32, ArtError> {
        let fx16 = info & 0x2000_0000 != 0;
        let mut idx = frame as usize;
        if info & STEP_MASK != 0 {
            let last = ((info & LAST_MASK) >> 16) as usize;
            if info & STEP_2 != 0 {
                if idx & 1 != 0 {
                    if idx > last {
                        return self.val(values, fx16, (last >> 1) + 1);
                    }
                    let i0 = idx >> 1;
                    return self.half(values, fx16, i0);
                }
                return self.val(values, fx16, idx >> 1);
            }
            let step = idx & 3;
            if step != 0 {
                if idx > last {
                    return self.val(values, fx16, (last >> 2) + step);
                }
                if idx & 1 != 0 {
                    let (i0, i1) = if idx & 2 != 0 {
                        ((idx >> 2) + 1, idx >> 2)
                    } else {
                        (idx >> 2, (idx >> 2) + 1)
                    };
                    let a = self.val(values, fx16, i0)? as i64;
                    let b = self.val(values, fx16, i1)? as i64;
                    return Ok(((a * 3 + b) >> 2) as i32);
                }
                return self.half(values, fx16, idx >> 2);
            }
            idx >>= 2;
        }
        self.val(values, fx16, idx)
    }

    fn half(&self, values: usize, fx16: bool, i0: usize) -> Result<i32, ArtError> {
        let a = self.val(values, fx16, i0)?;
        let b = self.val(values, fx16, i0 + 1)?;
        Ok(if fx16 {
            (a + b) >> 1
        } else {
            (a >> 1) + (b >> 1)
        })
    }

    /// getScaleData_: values are (scale, inverse) pairs.
    fn scale(&self, info: u32, values: usize, frame: u32) -> Result<(i32, i32), ArtError> {
        let fx16 = info & 0x2000_0000 != 0;
        let pair = |i: usize| -> Result<(i64, i64), ArtError> {
            Ok((
                self.val(values, fx16, i * 2)? as i64,
                self.val(values, fx16, i * 2 + 1)? as i64,
            ))
        };
        let mut idx = frame as usize;
        let half = |i0: usize| -> Result<(i32, i32), ArtError> {
            let (a, ai) = pair(i0)?;
            let (b, bi) = pair(i0 + 1)?;
            Ok((((a + b) >> 1) as i32, ((ai + bi) >> 1) as i32))
        };
        if info & STEP_MASK != 0 {
            let last = ((info & LAST_MASK) >> 16) as usize;
            if info & STEP_2 != 0 {
                if idx & 1 != 0 {
                    if idx > last {
                        let (a, b) = pair((last >> 1) + 1)?;
                        return Ok((a as i32, b as i32));
                    }
                    return half(idx >> 1);
                }
                idx >>= 1;
            } else {
                let step = idx & 3;
                if step != 0 {
                    if idx > last {
                        let (a, b) = pair((last >> 2) + step)?;
                        return Ok((a as i32, b as i32));
                    }
                    if idx & 1 != 0 {
                        let (i0, i1) = if idx & 2 != 0 {
                            ((idx >> 2) + 1, idx >> 2)
                        } else {
                            (idx >> 2, (idx >> 2) + 1)
                        };
                        let (a, ai) = pair(i0)?;
                        let (b, bi) = pair(i1)?;
                        return Ok((((a * 3 + b) >> 2) as i32, ((ai * 3 + bi) >> 2) as i32));
                    }
                    return half(idx >> 2);
                }
                idx >>= 2;
            }
        }
        let (a, b) = pair(idx)?;
        Ok((a as i32, b as i32))
    }

    /// getRotDataByIdx_: returns the matrix and whether its third row has to
    /// come from the cross product of the first two.
    fn rot_raw(&self, info: u32) -> Result<([i32; 9], bool), ArtError> {
        let d = &self.data;
        let mut r = [0i32; 9];
        if info & 0x8000 != 0 {
            let i = (info & 0x7FFF) as usize * 3;
            let p = self.ofs_rot3 + i * 2;
            let mode = i16_at(d, p)? as i32;
            let a = i16_at(d, p + 2)? as i32;
            let b = i16_at(d, p + 4)? as i32;
            let pivot = (mode & 0xF) as usize;
            if pivot > 8 {
                return Err(err("a compressed rotation has an invalid pivot"));
            }
            r[pivot] = if mode & 0x10 != 0 { -4096 } else { 4096 };
            let ix = super::model::PIVOT_INDICES[pivot];
            r[ix[0]] = a;
            r[ix[1]] = b;
            r[ix[2]] = if mode & 0x20 != 0 { -b } else { b };
            r[ix[3]] = if mode & 0x40 != 0 { -a } else { a };
            Ok((r, false))
        } else {
            let p = self.ofs_rot5 + (info & 0x7FFF) as usize * 10;
            let x: Vec<i32> = (0..5)
                .map(|k| i16_at(d, p + k * 2).map(|v| v as i32))
                .collect::<Result<_, _>>()?;
            for k in 0..5 {
                r[k] = x[k] >> 3;
            }
            let mut c: i32 = x[4] & 7;
            c = (x[0] & 7) | (c << 3);
            c = (x[1] & 7) | (c << 3);
            c = (x[2] & 7) | (c << 3);
            c = (x[3] & 7) | (c << 3);
            r[5] = ((c as i16 as i32) << 19) >> 19;
            Ok((r, true))
        }
    }

    fn rot_by_idx(&self, info: u32) -> Result<[i32; 9], ArtError> {
        let (mut r, two) = self.rot_raw(info)?;
        if two {
            cross_row2(&mut r);
        }
        Ok(r)
    }

    /// getRotData_.
    fn rot(&self, info: u32, values: usize, frame: u32) -> Result<[i32; 9], ArtError> {
        let index =
            |i: usize| -> Result<u32, ArtError> { Ok(u16_at(&self.data, values + i * 2)? as u32) };
        let mut idx = frame as usize;
        let average = |i0: usize, w0: i64| -> Result<[i32; 9], ArtError> {
            let (mut a, t0) = self.rot_raw(index(i0)?)?;
            let (b, t1) = self.rot_raw(index(i0 + 1)?)?;
            let _ = t1;
            for k in 0..9 {
                a[k] = (a[k] as i64 * w0 + b[k] as i64) as i32;
            }
            normalize(&mut a, 0);
            normalize(&mut a, 3);
            if t0 || t1 {
                cross_row2(&mut a);
            } else {
                normalize(&mut a, 6);
            }
            Ok(a)
        };
        if info & STEP_MASK != 0 {
            let last = ((info & LAST_MASK) >> 16) as usize;
            if info & STEP_2 != 0 {
                if idx & 1 != 0 {
                    if idx > last {
                        idx = (last >> 1) + 1;
                    } else {
                        return average(idx >> 1, 1);
                    }
                } else {
                    idx >>= 1;
                }
            } else {
                let step = idx & 3;
                if step != 0 {
                    if idx > last {
                        idx = step + (last >> 2);
                    } else if idx & 1 != 0 {
                        // 3/4 of the nearer key.
                        let (near, far) = if idx & 2 != 0 {
                            ((idx >> 2) + 1, idx >> 2)
                        } else {
                            (idx >> 2, (idx >> 2) + 1)
                        };
                        let (mut a, t0) = self.rot_raw(index(near)?)?;
                        let (b, t1) = self.rot_raw(index(far)?)?;
                        for k in 0..9 {
                            a[k] = (3 * a[k] as i64 + b[k] as i64) as i32;
                        }
                        normalize(&mut a, 0);
                        normalize(&mut a, 3);
                        if t0 || t1 {
                            cross_row2(&mut a);
                        } else {
                            normalize(&mut a, 6);
                        }
                        return Ok(a);
                    } else {
                        return average(idx >> 2, 1);
                    }
                } else {
                    idx >>= 2;
                }
            }
        }
        let (mut r, two) = self.rot_raw(index(idx)?)?;
        if two {
            cross_row2(&mut r);
        } else {
            normalize(&mut r, 6);
        }
        Ok(r)
    }
}

fn cross_row2(r: &mut [i32; 9]) {
    let (m0, m1, m2, m3, m4, m5) = (
        r[0] as i64,
        r[1] as i64,
        r[2] as i64,
        r[3] as i64,
        r[4] as i64,
        r[5] as i64,
    );
    r[6] = ((m1 * m5 - m2 * m4) >> 12) as i32;
    r[7] = ((m2 * m3 - m0 * m5) >> 12) as i32;
    r[8] = ((m0 * m4 - m1 * m3) >> 12) as i32;
}

/// VEC_Normalize on one fx32 row (computed in f64, rounded toward zero).
fn normalize(r: &mut [i32; 9], at: usize) {
    let v = [r[at] as f64, r[at + 1] as f64, r[at + 2] as f64];
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 0.0 {
        for k in 0..3 {
            r[at + k] = (v[k] * 4096.0 / len) as i32;
        }
    }
}

// ---- material animations -------------------------------------------------

/// Changes a material animation makes, applied over the material's values.
#[derive(Clone, Debug, Default)]
pub struct MatAnmResult {
    /// (scaleS, scaleT, sin, cos, transS, transT), from NSBTA.
    pub srt: Option<[i32; 6]>,
    /// Texture and palette names, from NSBTP.
    pub pattern: Option<([u8; 16], Option<[u8; 16]>)>,
    /// (diffuse, ambient, specular, emission, alpha), from NSBMA.
    pub colors: Option<[u16; 5]>,
}

#[derive(Clone, Debug)]
pub enum MatAnmKind {
    TexSrt,
    TexPat,
    MatColor,
}

#[derive(Clone, Debug)]
pub struct MatAnm {
    pub kind: MatAnmKind,
    pub num_frame: u32,
    pub materials: Vec<[u8; 16]>,
    data: Vec<u8>,
    entries: Vec<usize>,
    tex_names: usize,
    pltt_names: usize,
}

impl MatAnm {
    pub fn parse(file: &[u8]) -> Result<MatAnm, ArtError> {
        let magic: [u8; 4] = bytes(file, 0, 4)?.try_into().unwrap();
        let (kind, sec) = match &magic {
            b"BTA0" => (MatAnmKind::TexSrt, b"SRT0"),
            b"BTP0" => (MatAnmKind::TexPat, b"PAT0"),
            b"BMA0" => (MatAnmKind::MatColor, b"MAT0"),
            m => {
                return Err(err(format!(
                    "{:?} is not a material animation",
                    String::from_utf8_lossy(m)
                )))
            }
        };
        let (s, _, o) = first_anim(file, &magic, sec)?;
        let a = &s[o..];
        let num_frame = u16_at(a, 4)? as u32;
        let (dict_at, tex_names, pltt_names) = match kind {
            MatAnmKind::TexPat => (0x0C, u16_at(a, 8)? as usize, u16_at(a, 10)? as usize),
            _ => (8, 0, 0),
        };
        let d = Dict::parse(a, dict_at)?;
        let base = a.as_ptr() as usize;
        let entries = d
            .entries
            .iter()
            .map(|e| e.as_ptr() as usize - base)
            .collect();
        Ok(MatAnm {
            kind,
            num_frame,
            materials: d.names.clone(),
            data: a.to_vec(),
            entries,
            tex_names,
            pltt_names,
        })
    }

    fn name(&self, at: usize, i: usize) -> Result<[u8; 16], ArtError> {
        Ok(bytes(&self.data, at + i * 16, 16)?.try_into().unwrap())
    }

    pub fn sample(
        &self,
        mat: &[u8; 16],
        frame: u32,
        out: &mut MatAnmResult,
    ) -> Result<bool, ArtError> {
        let Some(i) = self.materials.iter().position(|n| n == mat) else {
            return Ok(false);
        };
        let e = self.entries[i];
        let d = &self.data;
        match self.kind {
            MatAnmKind::TexSrt => {
                let t = |k: usize| -> Result<(u32, u32), ArtError> {
                    Ok((u32_at(d, e + k * 8)?, u32_at(d, e + k * 8 + 4)?))
                };
                let v = |k: usize| -> Result<i32, ArtError> {
                    let (info, data) = t(k)?;
                    self.srt_vector(info, data, frame)
                };
                let (ri, rd) = t(2)?;
                let sc = self.srt_sincos(ri, rd, frame)?;
                out.srt = Some([
                    v(0)?,
                    v(1)?,
                    sc as u16 as i16 as i32,
                    (sc >> 16) as u16 as i16 as i32,
                    v(3)?,
                    v(4)?,
                ]);
            }
            MatAnmKind::TexPat => {
                let num_fv = u16_at(d, e)? as usize;
                let ofs = u16_at(d, e + 6)? as usize;
                let mut k = 0;
                while k + 1 < num_fv && u16_at(d, ofs + (k + 1) * 4)? as u32 <= frame {
                    k += 1;
                }
                let tex = u8_at(d, ofs + k * 4 + 2)? as usize;
                let pl = u8_at(d, ofs + k * 4 + 3)?;
                let pal = if pl == 0xFF {
                    None
                } else {
                    Some(self.name(self.pltt_names, pl as usize)?)
                };
                out.pattern = Some((self.name(self.tex_names, tex)?, pal));
            }
            MatAnmKind::MatColor => {
                let c = |k: usize| -> Result<u16, ArtError> {
                    self.color(u32_at(d, e + k * 4)?, frame, k == 4)
                };
                out.colors = Some([c(0)?, c(1)?, c(2)?, c(3)?, c(4)?]);
            }
        }
        Ok(true)
    }

    /// GetTexSRTAnmVectorVal_.
    fn srt_vector(&self, info: u32, data: u32, frame: u32) -> Result<i32, ArtError> {
        if info & 0x2000_0000 != 0 {
            return Ok(data as i32);
        }
        let fx16 = info & 0x1000_0000 != 0;
        let p = data as usize;
        let get = |i: usize| -> Result<i32, ArtError> {
            if fx16 {
                Ok(i16_at(&self.data, p + i * 2)? as i32)
            } else {
                i32_at(&self.data, p + i * 4)
            }
        };
        let mut f = frame as usize;
        if info & STEP_MASK != 0 {
            let last = (info & 0xFFFF) as usize;
            if info & STEP_2 != 0 {
                if f & 1 != 0 {
                    if f > last {
                        return get((last >> 1) + 1);
                    }
                    let i = f >> 1;
                    return Ok(((get(i)? as i64 + get(i + 1)? as i64) >> 1) as i32);
                }
                f >>= 1;
            } else {
                let step = f & 3;
                if step != 0 {
                    if f > last {
                        return get((last >> 2) + step);
                    }
                    if f & 1 != 0 {
                        let (a, b) = if f & 2 != 0 {
                            ((f >> 2) + 1, f >> 2)
                        } else {
                            (f >> 2, (f >> 2) + 1)
                        };
                        return Ok(((get(a)? as i64 * 3 + get(b)? as i64) >> 2) as i32);
                    }
                    let i = f >> 2;
                    return Ok(((get(i)? as i64 + get(i + 1)? as i64) >> 1) as i32);
                }
                f >>= 2;
            }
        }
        get(f)
    }

    /// GetTexSRTAnmSinCosVal_: sine low, cosine high.
    fn srt_sincos(&self, info: u32, data: u32, frame: u32) -> Result<u32, ArtError> {
        if info & 0x2000_0000 != 0 {
            return Ok(data);
        }
        let p = data as usize;
        let s = |i: usize| -> Result<i32, ArtError> { Ok(i16_at(&self.data, p + i * 2)? as i32) };
        let pack = |sin: i32, cos: i32| (sin as u16 as u32) | ((cos as u32) << 16);
        let mut f = frame as usize;
        if info & STEP_MASK != 0 {
            let last = (info & 0xFFFF) as usize;
            if info & STEP_2 != 0 {
                if f & 1 != 0 {
                    if f > last {
                        f = (last >> 1) + 1;
                    } else {
                        let i = f >> 1;
                        return Ok(pack(
                            (s(i * 2)? + s(i * 2 + 2)?) >> 1,
                            (s(i * 2 + 1)? + s(i * 2 + 3)?) >> 1,
                        ));
                    }
                } else {
                    f >>= 1;
                }
            } else if f & 3 != 0 {
                if f > last {
                    f = (f & 3) + (last >> 2);
                } else if f & 1 != 0 {
                    let (a, b) = if f & 2 != 0 {
                        ((f >> 2) + 1, f >> 2)
                    } else {
                        (f >> 2, (f >> 2) + 1)
                    };
                    return Ok(pack(
                        (s(a * 2)? * 3 + s(b * 2)?) >> 2,
                        (s(a * 2 + 1)? * 3 + s(b * 2 + 1)?) >> 2,
                    ));
                } else {
                    let i = f >> 2;
                    return Ok(pack(
                        (s(i * 2)? + s(i * 2 + 2)?) >> 1,
                        (s(i * 2 + 1)? + s(i * 2 + 3)?) >> 1,
                    ));
                }
            } else {
                f >>= 2;
            }
        }
        u32_at(&self.data, p + f * 4)
    }

    /// GetMatColAnmValue_ / GetMatColAnmuAlphaValue_.
    fn color(&self, info: u32, frame: u32, alpha: bool) -> Result<u16, ArtError> {
        if info & 0x2000_0000 != 0 {
            return Ok(info as u16);
        }
        let p = (info & 0xFFFF) as usize;
        let get = |i: usize| -> Result<u32, ArtError> {
            if alpha {
                Ok(u8_at(&self.data, p + i)? as u32)
            } else {
                Ok(u16_at(&self.data, p + i * 2)? as u32)
            }
        };
        let avg = |a: u32, b: u32, wa: u32| -> u32 {
            let div = wa + 1;
            if alpha {
                (a * wa + b) / div
            } else {
                let g = (((a & 0x03E0) * wa + (b & 0x03E0)) / div) & 0x03E0;
                let rb = (((a & 0x7C1F) * wa + (b & 0x7C1F)) / div) & 0x7C1F;
                g | rb
            }
        };
        let f = frame as usize;
        if info & STEP_MASK == 0 {
            return Ok(get(f)? as u16);
        }
        let last = ((info & LAST_MASK) >> 16) as usize;
        let v = if info & STEP_2 != 0 {
            if f & 1 != 0 {
                if f > last {
                    get((last >> 1) + 1)?
                } else {
                    avg(get(f >> 1)?, get((f >> 1) + 1)?, 1)
                }
            } else {
                get(f >> 1)?
            }
        } else if f & 3 != 0 {
            if f > last {
                get((last >> 2) + (f & 3))?
            } else if f & 1 != 0 {
                let (a, b) = if f & 2 != 0 {
                    ((f >> 2) + 1, f >> 2)
                } else {
                    (f >> 2, (f >> 2) + 1)
                };
                avg(get(a)?, get(b)?, 3)
            } else {
                avg(get(f >> 2)?, get((f >> 2) + 1)?, 1)
            }
        } else {
            get(f >> 2)?
        };
        Ok(v as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nitro::testutil::{dict, file, section};

    fn bca(tag: u32, track: &[u8]) -> Vec<u8> {
        // anim: header, numFrame 4, numNode 1, flag, rot3, rot5, ofsTag[1] (pad), tag data...
        let mut a = vec![b'J', 0, b'C', b'A'];
        a.extend_from_slice(&4u16.to_le_bytes());
        a.extend_from_slice(&1u16.to_le_bytes());
        a.extend_from_slice(&0u32.to_le_bytes());
        a.extend_from_slice(&0u32.to_le_bytes());
        a.extend_from_slice(&0u32.to_le_bytes());
        a.extend_from_slice(&24u16.to_le_bytes());
        a.extend_from_slice(&0u16.to_le_bytes());
        a.extend_from_slice(&tag.to_le_bytes());
        a.extend_from_slice(track);
        let d = dict(&["anim"], 4, &[0u32.to_le_bytes().to_vec()]);
        let off = 8 + d.len();
        let d = dict(&["anim"], 4, &[(off as u32).to_le_bytes().to_vec()]);
        let mut body = d;
        body.extend_from_slice(&a);
        file(b"BCA0", &[section(b"JNT0", &body)], true)
    }

    #[test]
    fn joint_translation_steps() {
        // Trans X keyed (fx32, step 2, values at 40), Y/Z constant; rot/scale identity.
        let tag = 0x10 | 0x20 | 0x40 | 0x200;
        let mut track = Vec::new();
        track.extend_from_slice(&(STEP_2 | (8 << 16)).to_le_bytes());
        track.extend_from_slice(&44u32.to_le_bytes()); // values offset from anim start
        track.extend_from_slice(&7i32.to_le_bytes());
        track.extend_from_slice(&9i32.to_le_bytes());
        for v in [0i32, 100, 200] {
            track.extend_from_slice(&v.to_le_bytes());
        }
        let a = JntAnm::parse(&bca(tag, &track)).unwrap();
        let r = a.sample(0, 1).unwrap().unwrap();
        assert_eq!(r.trans, Part::Value([50, 7, 9]));
        assert_eq!(r.rot, Part::Identity);
        assert_eq!(
            a.sample(0, 2).unwrap().unwrap().trans,
            Part::Value([100, 7, 9])
        );
        assert!(a.sample(3, 0).unwrap().is_none());
    }

    #[test]
    fn cross_product_row() {
        let mut r = [4096, 0, 0, 0, 4096, 0, 0, 0, 0];
        cross_row2(&mut r);
        assert_eq!(&r[6..], &[0, 0, 4096]);
    }
}
