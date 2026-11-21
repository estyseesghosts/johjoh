//! NSBMD models: the MDL0 model (nodes, structure byte code, materials,
//! shapes, envelope matrices) plus its TEX0 textures, with the texture and
//! palette bindings NitroSystem applies when the model is loaded.

use super::tex::Tex0;
use super::{bytes, err, find, g3d_sections, i16_at, i32_at, u16_at, u32_at, u8_at, Dict};
use crate::ArtError;

/// A node's own transform (fx32 / fx16 values as stored; 4096 = 1.0).
#[derive(Clone, Debug, Default)]
pub struct NodeSrt {
    pub trans: Option<[i32; 3]>,
    pub rot: Option<[i32; 9]>,
    /// Scale and inverse scale.
    pub scale: Option<([i32; 3], [i32; 3])>,
}

#[derive(Clone, Debug)]
pub struct Material {
    pub name: [u8; 16],
    pub color0: u32,
    pub color1: u32,
    pub poly_attr: u32,
    pub poly_attr_mask: u32,
    pub tex_image: u32,
    pub tex_pltt: u32,
    pub flag: u16,
    pub orig_w: u16,
    pub orig_h: u16,
    pub mag_w: i32,
    pub mag_h: i32,
    pub scale_s: i32,
    pub scale_t: i32,
    pub sin_r: i32,
    pub cos_r: i32,
    pub trans_s: i32,
    pub trans_t: i32,
    /// Palette byte offset of the bound palette.
    pub pltt_bytes: usize,
}

pub const MATFLAG_TEXMTX_USE: u16 = 0x0001;
pub const MATFLAG_TEXMTX_SCALEONE: u16 = 0x0002;
pub const MATFLAG_TEXMTX_ROTZERO: u16 = 0x0004;
pub const MATFLAG_TEXMTX_TRANSZERO: u16 = 0x0008;
pub const MATFLAG_WIREFRAME: u16 = 0x0020;

#[derive(Clone, Debug)]
pub struct EvpMtx {
    pub inv_m: [i32; 12],
    pub inv_n: [i32; 9],
}

#[derive(Clone, Debug)]
pub struct Model {
    pub scaling_rule: u8,
    pub tex_mtx_mode: u8,
    pub pos_scale: i32,
    pub inv_pos_scale: i32,
    pub node_names: Vec<[u8; 16]>,
    pub nodes: Vec<NodeSrt>,
    pub sbc: Vec<u8>,
    pub materials: Vec<Material>,
    /// Display lists as 32-bit words.
    pub shapes: Vec<Vec<u32>>,
    pub evp: Vec<EvpMtx>,
    /// The bytes after the SBC start, for CALLDL (offsets from the command).
    pub raw: Vec<u8>,
    pub sbc_offset: usize,
    pub tex: Option<Tex0>,
}

fn words(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

impl Model {
    /// The first model of an NSBMD file.
    pub fn parse(data: &[u8]) -> Result<Model, ArtError> {
        let secs = g3d_sections(data, b"BMD0")?;
        let mdl0 = find(&secs, b"MDL0")?.data;
        let tex = match secs.iter().find(|s| &s.kind == b"TEX0") {
            Some(s) => Some(Tex0::parse(s.data)?),
            None => None,
        };
        let set = Dict::parse(mdl0, 8)?;
        if set.is_empty() {
            return Err(err("the model file holds no model"));
        }
        let m0 = set.offset(0)?;
        let msize = u32_at(mdl0, m0)? as usize;
        let m = bytes(mdl0, m0, msize)?;
        let ofs_sbc = u32_at(m, 4)? as usize;
        let ofs_mat = u32_at(m, 8)? as usize;
        let ofs_shp = u32_at(m, 12)? as usize;
        let ofs_evp = u32_at(m, 16)? as usize;
        let scaling_rule = u8_at(m, 0x15)?;
        let tex_mtx_mode = u8_at(m, 0x16)?;
        let num_node = u8_at(m, 0x17)? as usize;
        let pos_scale = i32_at(m, 0x1C)?;
        let inv_pos_scale = i32_at(m, 0x20)?;

        // Nodes.
        let ni = 0x40;
        let nd = Dict::parse(m, ni)?;
        let mut nodes = Vec::with_capacity(nd.len());
        for i in 0..nd.len() {
            let o = ni + nd.offset(i)?;
            let flag = u16_at(m, o)?;
            let rot00 = i16_at(m, o + 2)? as i32;
            let mut p = o + 4;
            let mut n = NodeSrt::default();
            if flag & 1 == 0 {
                n.trans = Some([i32_at(m, p)?, i32_at(m, p + 4)?, i32_at(m, p + 8)?]);
                p += 12;
            }
            if flag & 2 == 0 {
                if flag & 8 != 0 {
                    let pivot = ((flag >> 4) & 15) as usize;
                    if pivot > 8 {
                        return Err(err("a node has an invalid compressed rotation"));
                    }
                    let a = i16_at(m, p)? as i32;
                    let b = i16_at(m, p + 2)? as i32;
                    p += 4;
                    n.rot = Some(pivot_rot(
                        pivot,
                        flag & 0x100 != 0,
                        a,
                        b,
                        flag & 0x200 != 0,
                        flag & 0x400 != 0,
                    ));
                } else {
                    let mut r = [rot00, 0, 0, 0, 0, 0, 0, 0, 0];
                    for (k, v) in r.iter_mut().enumerate().skip(1) {
                        *v = i16_at(m, p + (k - 1) * 2)? as i32;
                    }
                    p += 16;
                    n.rot = Some(r);
                }
            }
            if flag & 4 == 0 {
                let v = |k: usize| i32_at(m, p + k * 4);
                n.scale = Some(([v(0)?, v(1)?, v(2)?], [v(3)?, v(4)?, v(5)?]));
            }
            nodes.push(n);
        }
        if nodes.len() < num_node {
            return Err(err("the model has fewer nodes than it declares"));
        }

        // Materials and texture / palette bindings.
        let mut materials = Vec::new();
        if ofs_mat != 0 {
            let mb = ofs_mat;
            let ofs_tex = u16_at(m, mb)? as usize;
            let ofs_pl = u16_at(m, mb + 2)? as usize;
            let md = Dict::parse(m, mb + 4)?;
            for i in 0..md.len() {
                let o = mb + md.offset(i)?;
                let flag = u16_at(m, o + 0x1E)?;
                let mut mat = Material {
                    name: md.names[i],
                    color0: u32_at(m, o + 4)?,
                    color1: u32_at(m, o + 8)?,
                    poly_attr: u32_at(m, o + 0x0C)?,
                    poly_attr_mask: u32_at(m, o + 0x10)?,
                    tex_image: u32_at(m, o + 0x14)?,
                    tex_pltt: u16_at(m, o + 0x1C)? as u32,
                    flag,
                    orig_w: u16_at(m, o + 0x20)?,
                    orig_h: u16_at(m, o + 0x22)?,
                    mag_w: i32_at(m, o + 0x24)?,
                    mag_h: i32_at(m, o + 0x28)?,
                    scale_s: 4096,
                    scale_t: 4096,
                    sin_r: 0,
                    cos_r: 4096,
                    trans_s: 0,
                    trans_t: 0,
                    pltt_bytes: 0,
                };
                let mut p = o + 0x2C;
                if flag & MATFLAG_TEXMTX_USE != 0 {
                    if flag & MATFLAG_TEXMTX_SCALEONE == 0 {
                        mat.scale_s = i32_at(m, p)?;
                        mat.scale_t = i32_at(m, p + 4)?;
                        p += 8;
                    }
                    if flag & MATFLAG_TEXMTX_ROTZERO == 0 {
                        mat.sin_r = i16_at(m, p)? as i32;
                        mat.cos_r = i16_at(m, p + 2)? as i32;
                        p += 4;
                    }
                    if flag & MATFLAG_TEXMTX_TRANSZERO == 0 {
                        mat.trans_s = i32_at(m, p)?;
                        mat.trans_t = i32_at(m, p + 4)?;
                    }
                }
                materials.push(mat);
            }
            if let Some(tex) = &tex {
                if ofs_tex != 0 {
                    let td = Dict::parse(m, mb + ofs_tex)?;
                    for i in 0..td.len() {
                        let e = tex.texture_by_name(&td.names[i]).ok_or_else(|| {
                            err(format!(
                                "texture {} is missing",
                                super::name_str(&td.names[i])
                            ))
                        })?;
                        for mi in bind_list(m, mb, td.entries[i])? {
                            let mat = materials
                                .get_mut(mi)
                                .ok_or_else(|| err("a texture binds a missing material"))?;
                            mat.tex_image = (mat.tex_image & 0xC00F_0000) | e.param;
                        }
                    }
                }
                if ofs_pl != 0 {
                    let pd = Dict::parse(m, mb + ofs_pl)?;
                    for i in 0..pd.len() {
                        let e = tex.palette_by_name(&pd.names[i]).ok_or_else(|| {
                            err(format!(
                                "palette {} is missing",
                                super::name_str(&pd.names[i])
                            ))
                        })?;
                        for mi in bind_list(m, mb, pd.entries[i])? {
                            let mat = materials
                                .get_mut(mi)
                                .ok_or_else(|| err("a palette binds a missing material"))?;
                            mat.pltt_bytes = e.offset;
                        }
                    }
                }
            }
        }

        // Shapes.
        let mut shapes = Vec::new();
        if ofs_shp != 0 {
            let sd = Dict::parse(m, ofs_shp)?;
            for i in 0..sd.len() {
                let o = ofs_shp + sd.offset(i)?;
                let dl = o + u32_at(m, o + 8)? as usize;
                let size = u32_at(m, o + 12)? as usize;
                shapes.push(words(bytes(m, dl, size)?));
            }
        }

        // Envelope (inverse bind) matrices, one per node.
        let mut evp = Vec::new();
        if ofs_evp != 0 && ofs_evp < m.len() {
            for i in 0..nodes.len() {
                let o = ofs_evp + i * 84;
                if o + 84 > m.len() {
                    break;
                }
                let mut inv_m = [0; 12];
                let mut inv_n = [0; 9];
                for (k, v) in inv_m.iter_mut().enumerate() {
                    *v = i32_at(m, o + k * 4)?;
                }
                for (k, v) in inv_n.iter_mut().enumerate() {
                    *v = i32_at(m, o + 48 + k * 4)?;
                }
                evp.push(EvpMtx { inv_m, inv_n });
            }
        }

        Ok(Model {
            scaling_rule,
            tex_mtx_mode,
            pos_scale,
            inv_pos_scale,
            node_names: nd.names.clone(),
            nodes,
            sbc: bytes(m, ofs_sbc, ofs_mat.max(ofs_sbc) - ofs_sbc)?.to_vec(),
            materials,
            shapes,
            evp,
            raw: m.to_vec(),
            sbc_offset: ofs_sbc,
            tex,
        })
    }

    pub fn material_index(&self, n: &[u8; 16]) -> Option<usize> {
        self.materials.iter().position(|m| &m.name == n)
    }
}

fn bind_list(m: &[u8], mat_block: usize, entry: &[u8]) -> Result<Vec<usize>, ArtError> {
    let list = mat_block + u16_at(entry, 0)? as usize;
    let n = u8_at(entry, 2)? as usize;
    Ok(bytes(m, list, n)?.iter().map(|&b| b as usize).collect())
}

/// Elements outside each pivot's row and column (NitroSystem gPivotMtxIndices).
pub const PIVOT_INDICES: [[usize; 4]; 9] = [
    [4, 5, 7, 8],
    [3, 5, 6, 8],
    [3, 4, 6, 7],
    [1, 2, 7, 8],
    [0, 2, 6, 8],
    [0, 1, 6, 7],
    [1, 2, 4, 5],
    [0, 2, 3, 5],
    [0, 1, 3, 4],
];

/// Compressed rotation: +-1 at the pivot, A, B, +-B, +-A at the four others.
pub fn pivot_rot(pivot: usize, minus: bool, a: i32, b: i32, rev_c: bool, rev_d: bool) -> [i32; 9] {
    let mut r = [0; 9];
    r[pivot] = if minus { -4096 } else { 4096 };
    let ix = PIVOT_INDICES[pivot];
    r[ix[0]] = a;
    r[ix[1]] = b;
    r[ix[2]] = if rev_c { -b } else { b };
    r[ix[3]] = if rev_d { -a } else { a };
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pivot_forms() {
        // Pivot 0 is a rotation about X: [1 0 0; 0 c s; 0 -s c].
        let r = pivot_rot(0, false, 3000, 2000, true, false);
        assert_eq!(r, [4096, 0, 0, 0, 3000, 2000, 0, -2000, 3000]);
        let r = pivot_rot(4, true, 1, 2, false, true);
        assert_eq!(r, [1, 0, 2, 0, -4096, 0, 2, 0, -1]);
    }

    #[test]
    fn rejects_non_models() {
        assert!(Model::parse(b"RLCN").is_err());
        assert!(Model::parse(&[]).is_err());
    }
}
