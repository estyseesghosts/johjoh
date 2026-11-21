//! TEX0 texture blocks (inside NSBMD/NSBTX) and the seven Nitro texture
//! formats. Texels decode to 5-bit colour and 5-bit alpha, the precision
//! the DS rasteriser works with.

use super::{bytes, err, u16_at, u32_at, Dict};
use crate::ArtError;

#[derive(Clone, Debug)]
pub struct TexEntry {
    pub name: [u8; 16],
    /// TEXIMAGE_PARAM bits: address (offset/8) 0-15, size 20-25, format
    /// 26-28, colour-0 transparency 29.
    pub param: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug)]
pub struct PlttEntry {
    pub name: [u8; 16],
    /// Byte offset into the palette data.
    pub offset: usize,
}

#[derive(Clone, Debug)]
pub struct Tex0 {
    pub textures: Vec<TexEntry>,
    pub palettes: Vec<PlttEntry>,
    tex_data: Vec<u8>,
    c4x4_data: Vec<u8>,
    c4x4_index: Vec<u8>,
    pltt_data: Vec<u8>,
}

/// One texel: 5-bit RGB and 5-bit alpha (0 = not drawn).
pub type Texel = [u8; 4];

#[derive(Clone, Debug)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<Texel>,
}

impl Tex0 {
    pub fn parse(s: &[u8]) -> Result<Tex0, ArtError> {
        if &s[..4] != b"TEX0" {
            return Err(err("expected a TEX0 block"));
        }
        let tex_size = (u16_at(s, 0x0C)? as usize) << 3;
        let tex_dict = u16_at(s, 0x0E)? as usize;
        let tex_off = u32_at(s, 0x14)? as usize;
        let c_size = (u16_at(s, 0x1C)? as usize) << 3;
        let c_off = u32_at(s, 0x24)? as usize;
        let c_idx = u32_at(s, 0x28)? as usize;
        let p_size = (u32_at(s, 0x30)? as usize & 0xFFFF) << 3;
        let p_dict = u16_at(s, 0x34)? as usize;
        let p_off = u32_at(s, 0x38)? as usize;

        let td = Dict::parse(s, tex_dict)?;
        let mut textures = Vec::new();
        for i in 0..td.len() {
            let e = td.entries[i];
            let param = u32_at(e, 0)?;
            let extra = u32_at(e, 4)?;
            textures.push(TexEntry {
                name: td.names[i],
                param,
                width: extra & 0x7FF,
                height: (extra & 0x3F_F800) >> 11,
            });
        }
        let mut palettes = Vec::new();
        if p_dict != 0 {
            let pd = Dict::parse(s, p_dict)?;
            for i in 0..pd.len() {
                palettes.push(PlttEntry {
                    name: pd.names[i],
                    offset: (u16_at(pd.entries[i], 0)? as usize) << 3,
                });
            }
        }
        let opt = |off: usize, len: usize| -> Result<Vec<u8>, ArtError> {
            if len == 0 {
                Ok(Vec::new())
            } else {
                Ok(bytes(s, off, len)?.to_vec())
            }
        };
        Ok(Tex0 {
            textures,
            palettes,
            tex_data: opt(tex_off, tex_size)?,
            c4x4_data: opt(c_off, c_size)?,
            c4x4_index: opt(c_idx, c_size / 2)?,
            pltt_data: opt(p_off, p_size)?,
        })
    }

    pub fn texture_by_name(&self, n: &[u8; 16]) -> Option<&TexEntry> {
        self.textures.iter().find(|t| &t.name == n)
    }

    pub fn palette_by_name(&self, n: &[u8; 16]) -> Option<&PlttEntry> {
        self.palettes.iter().find(|p| &p.name == n)
    }

    fn color(&self, base: usize, idx: usize) -> Result<[u8; 3], ArtError> {
        let c = u16_at(&self.pltt_data, base + idx * 2)?;
        Ok([
            (c & 31) as u8,
            ((c >> 5) & 31) as u8,
            ((c >> 10) & 31) as u8,
        ])
    }

    /// Decode a texture from its TEXIMAGE_PARAM and palette byte offset.
    pub fn decode(&self, param: u32, pltt: usize) -> Result<Texture, ArtError> {
        let fmt = (param >> 26) & 7;
        let w = 8u32 << ((param >> 20) & 7);
        let h = 8u32 << ((param >> 23) & 7);
        let addr = ((param & 0xFFFF) as usize) << 3;
        let color0_clear = param & (1 << 29) != 0;
        let n = (w * h) as usize;
        let mut texels = vec![[0u8; 4]; n];
        let pal = |i: usize, t: &mut Texel, a: u8| -> Result<(), ArtError> {
            let [r, g, b] = self.color(pltt, i)?;
            *t = [r, g, b, a];
            Ok(())
        };
        match fmt {
            0 => return Err(err("the material has no texture")),
            1 | 6 => {
                let d = bytes(&self.tex_data, addr, n)?;
                for (i, t) in texels.iter_mut().enumerate() {
                    let v = d[i] as usize;
                    let (idx, a) = if fmt == 1 {
                        (v & 31, ((v >> 5) * 4 + (v >> 5) / 2) as u8)
                    } else {
                        (v & 7, (v >> 3) as u8)
                    };
                    pal(idx, t, a)?;
                }
            }
            2 | 3 | 4 => {
                let bits = [0, 0, 2, 4, 8][fmt as usize];
                let d = bytes(&self.tex_data, addr, n * bits / 8)?;
                let mask = (1usize << bits) - 1;
                for (i, t) in texels.iter_mut().enumerate() {
                    let bit = i * bits;
                    let idx = (d[bit / 8] as usize >> (bit % 8)) & mask;
                    pal(idx, t, if idx == 0 && color0_clear { 0 } else { 31 })?;
                }
            }
            5 => {
                let blocks_w = (w / 4) as usize;
                let nb = n / 16;
                let d = bytes(&self.c4x4_data, addr, nb * 4)?;
                let ix = bytes(&self.c4x4_index, addr / 2, nb * 2)?;
                for b in 0..nb {
                    let word = u32::from_le_bytes(d[b * 4..b * 4 + 4].try_into().unwrap());
                    let info = u16::from_le_bytes([ix[b * 2], ix[b * 2 + 1]]) as usize;
                    let base = pltt + (info & 0x3FFF) * 4;
                    let mode = info >> 14;
                    let c0 = self.color(base, 0)?;
                    let c1 = self.color(base, 1)?;
                    let mix = |a: [u8; 3], b: [u8; 3], wa: u32, wb: u32, div: u32| -> [u8; 3] {
                        let m = |x: u8, y: u8| ((x as u32 * wa + y as u32 * wb) / div) as u8;
                        [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
                    };
                    let mut cs = [
                        [c0[0], c0[1], c0[2], 31],
                        [c1[0], c1[1], c1[2], 31],
                        [0; 4],
                        [0; 4],
                    ];
                    match mode {
                        0 => {
                            let c2 = self.color(base, 2)?;
                            cs[2] = [c2[0], c2[1], c2[2], 31];
                        }
                        1 => {
                            let m = mix(c0, c1, 1, 1, 2);
                            cs[2] = [m[0], m[1], m[2], 31];
                        }
                        2 => {
                            let c2 = self.color(base, 2)?;
                            let c3 = self.color(base, 3)?;
                            cs[2] = [c2[0], c2[1], c2[2], 31];
                            cs[3] = [c3[0], c3[1], c3[2], 31];
                        }
                        _ => {
                            let m = mix(c0, c1, 5, 3, 8);
                            let k = mix(c0, c1, 3, 5, 8);
                            cs[2] = [m[0], m[1], m[2], 31];
                            cs[3] = [k[0], k[1], k[2], 31];
                        }
                    }
                    let (bx, by) = ((b % blocks_w) * 4, (b / blocks_w) * 4);
                    for y in 0..4 {
                        for x in 0..4 {
                            let sel = (word >> ((y * 4 + x) * 2)) & 3;
                            texels[(by + y) * w as usize + bx + x] = cs[sel as usize];
                        }
                    }
                }
            }
            _ => {
                let d = bytes(&self.tex_data, addr, n * 2)?;
                for (i, t) in texels.iter_mut().enumerate() {
                    let c = u16::from_le_bytes([d[i * 2], d[i * 2 + 1]]);
                    *t = [
                        (c & 31) as u8,
                        ((c >> 5) & 31) as u8,
                        ((c >> 10) & 31) as u8,
                        if c & 0x8000 != 0 { 31 } else { 0 },
                    ];
                }
            }
        }
        Ok(Texture {
            width: w,
            height: h,
            texels,
        })
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use crate::nitro::testutil::dict;

    /// A TEX0 block with one texture and one palette.
    pub fn tex0(
        tex_name: &str,
        param_no_addr: u32,
        w: u32,
        h: u32,
        texels: &[u8],
        pltt_name: &str,
        colors: &[u16],
    ) -> Vec<u8> {
        let mut extra = w | (h << 11);
        extra |= 0;
        let td = dict(
            &[tex_name],
            8,
            &[[param_no_addr.to_le_bytes(), extra.to_le_bytes()].concat()],
        );
        let pd = dict(&[pltt_name], 4, &[0u32.to_le_bytes().to_vec()]);
        let tex_dict = 0x3C;
        let p_dict = tex_dict + td.len();
        let tex_off = p_dict + pd.len();
        let mut texels = texels.to_vec();
        texels.resize(texels.len().div_ceil(8) * 8, 0);
        let p_off = tex_off + texels.len();
        let mut pal: Vec<u8> = colors.iter().flat_map(|c| c.to_le_bytes()).collect();
        pal.resize(pal.len().div_ceil(8) * 8, 0);
        let mut s = vec![0u8; 0x3C];
        s[0..4].copy_from_slice(b"TEX0");
        s[0x0C..0x0E].copy_from_slice(&((texels.len() >> 3) as u16).to_le_bytes());
        s[0x0E..0x10].copy_from_slice(&(tex_dict as u16).to_le_bytes());
        s[0x14..0x18].copy_from_slice(&(tex_off as u32).to_le_bytes());
        s[0x30..0x34].copy_from_slice(&((pal.len() >> 3) as u32).to_le_bytes());
        s[0x34..0x36].copy_from_slice(&(p_dict as u16).to_le_bytes());
        s[0x38..0x3C].copy_from_slice(&(p_off as u32).to_le_bytes());
        s.extend_from_slice(&td);
        s.extend_from_slice(&pd);
        s.extend_from_slice(&texels);
        s.extend_from_slice(&pal);
        let len = s.len() as u32;
        s[4..8].copy_from_slice(&len.to_le_bytes());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_palette_formats() {
        // 8x8 4-colour texture, colour 0 transparent; texel 1 = index 1, texel 2 = index 3.
        let mut t = vec![0u8; 16];
        t[0] = 0b0011_0100;
        let param = (2 << 26) | (1 << 29);
        let s = fixtures::tex0("t", param, 8, 8, &t, "p", &[0, 0x001F, 0x03E0, 0x7C00]);
        let x = Tex0::parse(&s).unwrap();
        let e = &x.textures[0];
        assert_eq!((e.width, e.height), (8, 8));
        let tex = x.decode(e.param, x.palettes[0].offset).unwrap();
        assert_eq!(tex.texels[0], [0, 0, 0, 0]);
        assert_eq!(tex.texels[1], [31, 0, 0, 31]);
        assert_eq!(tex.texels[2], [0, 0, 31, 31]);
        // A3I5: alpha 7 -> 31, index 2.
        let s = fixtures::tex0("t", 1 << 26, 8, 8, &[0xE2; 64], "p", &[0, 0, 0x03E0]);
        let x = Tex0::parse(&s).unwrap();
        assert_eq!(
            x.decode(x.textures[0].param, 0).unwrap().texels[5],
            [0, 31, 0, 31]
        );
        // Out-of-range texels are an error, not a panic.
        assert!(x.decode((1 << 26) | (7 << 20) | (7 << 23), 0).is_err());
    }
}
