//! A DS 2D graphics engine in BG mode 0 (four text BGs), enough for the
//! title screens: 4bpp / 8bpp tiles, tile flips, palette rows, standard and
//! extended palettes, scrolling, priorities, the 3D layer on BG0, and the
//! BLDCNT alpha / brightness effects.

use crate::g3d::Frame3d;
use crate::Rgba8Image;

pub const W: usize = 256;
pub const H: usize = 192;

#[derive(Clone, Debug)]
pub struct TextBg {
    pub priority: u8,
    pub color256: bool,
    /// Extended palette slot for 8bpp tiles (when extended palettes are on).
    pub ext_slot: usize,
    pub chars: Vec<u8>,
    /// Map entries as in the BG map buffer.
    pub map: Vec<u16>,
    /// 256 or 512.
    pub map_w: u32,
    pub map_h: u32,
    pub hofs: i32,
    pub vofs: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Blend {
    /// 0 none, 1 alpha, 2 brighten, 3 darken.
    pub mode: u8,
    /// Bits 0-3 BG0-3, 4 OBJ, 5 backdrop.
    pub target1: u8,
    pub target2: u8,
    pub eva: u8,
    pub evb: u8,
    pub evy: u8,
}

pub struct Engine {
    pub bgs: [Option<TextBg>; 4],
    /// The 3D layer replaces BG0 when present (BG0 priority).
    pub layer3d: Option<(Frame3d, u8)>,
    pub palette: Vec<u16>,
    pub ext_palettes: Option<Vec<Vec<u16>>>,
    pub blend: Blend,
}

/// One opaque layer sample: 6-bit colour, layer id (0-3 BG, 5 backdrop),
/// and the 3D alpha when it comes from the 3D layer.
#[derive(Clone, Copy)]
struct Px {
    c: [u8; 3],
    layer: u8,
    a3d: Option<u8>,
}

fn c6(c: u16) -> [u8; 3] {
    let e = |v: u16| {
        let v = (v & 31) as u8;
        if v > 0 {
            v * 2 + 1
        } else {
            0
        }
    };
    [e(c), e(c >> 5), e(c >> 10)]
}

impl TextBg {
    /// Palette colour index at screen pixel (x, y), 0 = transparent; and
    /// the palette row (4bpp) or extended palette number (8bpp).
    fn sample(&self, x: usize, y: usize) -> (usize, usize) {
        let mx = (x as i32 + self.hofs).rem_euclid(self.map_w as i32) as usize;
        let my = (y as i32 + self.vofs).rem_euclid(self.map_h as i32) as usize;
        let (tx, ty) = (mx / 8, my / 8);
        let block = (ty / 32) * (self.map_w as usize / 256) + tx / 32;
        let e = self
            .map
            .get(block * 1024 + (ty % 32) * 32 + tx % 32)
            .copied()
            .unwrap_or(0);
        let tile = (e & 0x3FF) as usize;
        let mut px = mx % 8;
        let mut py = my % 8;
        if e & 0x400 != 0 {
            px = 7 - px;
        }
        if e & 0x800 != 0 {
            py = 7 - py;
        }
        let pal = (e >> 12) as usize;
        if self.color256 {
            (
                self.chars
                    .get(tile * 64 + py * 8 + px)
                    .copied()
                    .unwrap_or(0) as usize,
                pal,
            )
        } else {
            let b = self
                .chars
                .get(tile * 32 + py * 4 + px / 2)
                .copied()
                .unwrap_or(0);
            (if px & 1 == 0 { b & 15 } else { b >> 4 } as usize, pal)
        }
    }
}

impl Engine {
    fn bg_color(&self, bg: &TextBg, idx: usize, pal: usize) -> u16 {
        let get = |p: &Vec<u16>, i: usize| p.get(i).copied().unwrap_or(0);
        if bg.color256 {
            match &self.ext_palettes {
                Some(ext) => ext
                    .get(bg.ext_slot)
                    .map(|p| get(p, pal * 256 + idx))
                    .unwrap_or(0),
                None => get(&self.palette, idx),
            }
        } else {
            get(&self.palette, pal * 16 + idx)
        }
    }

    /// One BG on its own (transparent elsewhere), for the layer audit.
    pub fn render_layer(&self, i: usize) -> Rgba8Image {
        let mut img = Rgba8Image::new(W as u32, H as u32);
        if i == 0 {
            if let Some((f, _)) = &self.layer3d {
                return f.to_rgba();
            }
        }
        if let Some(bg) = &self.bgs[i] {
            for y in 0..H {
                for x in 0..W {
                    let (idx, pal) = bg.sample(x, y);
                    if idx != 0 {
                        let c = c6(self.bg_color(bg, idx, pal));
                        img.put(x as u32, y as u32, [e8(c[0]), e8(c[1]), e8(c[2]), 255]);
                    }
                }
            }
        }
        img
    }

    pub fn compose(&self) -> Rgba8Image {
        let mut img = Rgba8Image::new(W as u32, H as u32);
        let mut order: Vec<(u8, usize)> = Vec::new();
        for i in 0..4 {
            if i == 0 {
                if let Some((_, prio)) = &self.layer3d {
                    order.push((*prio, 0));
                    continue;
                }
            }
            if let Some(bg) = &self.bgs[i] {
                order.push((bg.priority, i));
            }
        }
        order.sort();
        let backdrop = Px {
            c: c6(self.palette.first().copied().unwrap_or(0)),
            layer: 5,
            a3d: None,
        };
        for y in 0..H {
            for x in 0..W {
                let mut top: [Px; 2] = [backdrop, backdrop];
                let mut n = 0;
                for &(_, i) in &order {
                    if n == 2 {
                        break;
                    }
                    let px = if i == 0 && self.layer3d.is_some() {
                        let (f, _) = self.layer3d.as_ref().unwrap();
                        let a = f.alpha[y * W + x];
                        (a > 0).then(|| Px {
                            c: f.color[y * W + x],
                            layer: 0,
                            a3d: Some(a),
                        })
                    } else {
                        let bg = self.bgs[i].as_ref().unwrap();
                        let (idx, pal) = bg.sample(x, y);
                        (idx != 0).then(|| Px {
                            c: c6(self.bg_color(bg, idx, pal)),
                            layer: i as u8,
                            a3d: None,
                        })
                    };
                    if let Some(p) = px {
                        top[n] = p;
                        n += 1;
                    }
                }
                let (a, b) = (top[0], top[1]);
                let b_is_t2 = self.blend.target2 & (1 << b.layer) != 0;
                let a_is_t1 = self.blend.target1 & (1 << a.layer) != 0;
                let out: [u8; 3] = match a.a3d {
                    Some(al) if al < 31 && b_is_t2 => {
                        let al = al as u32;
                        std::array::from_fn(|k| {
                            ((a.c[k] as u32 * (al + 1) + b.c[k] as u32 * (31 - al)) / 32) as u8
                        })
                    }
                    _ if self.blend.mode == 1 && a_is_t1 && b_is_t2 => {
                        let (ea, eb) =
                            (self.blend.eva.min(16) as u32, self.blend.evb.min(16) as u32);
                        std::array::from_fn(|k| {
                            ((a.c[k] as u32 * ea + b.c[k] as u32 * eb) / 16).min(63) as u8
                        })
                    }
                    _ if self.blend.mode == 2 && a_is_t1 => {
                        let y = self.blend.evy.min(16) as u32;
                        std::array::from_fn(|k| {
                            (a.c[k] as u32 + (63 - a.c[k] as u32) * y / 16) as u8
                        })
                    }
                    _ if self.blend.mode == 3 && a_is_t1 => {
                        let y = self.blend.evy.min(16) as u32;
                        std::array::from_fn(|k| (a.c[k] as u32 - a.c[k] as u32 * y / 16) as u8)
                    }
                    _ => a.c,
                };
                img.put(
                    x as u32,
                    y as u32,
                    [e8(out[0]), e8(out[1]), e8(out[2]), 255],
                );
            }
        }
        img
    }
}

/// 6-bit to 8-bit by bit replication.
pub fn e8(v: u8) -> u8 {
    (v << 2) | (v >> 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bg(prio: u8, tile_px: u8, pal_row: u16) -> TextBg {
        let mut chars = vec![0u8; 64];
        for b in chars[32..64].iter_mut() {
            *b = tile_px | (tile_px << 4);
        }
        let mut map = vec![1u16 | (pal_row << 12); 1024];
        map[0] = 0; // tile 0 is transparent
        TextBg {
            priority: prio,
            color256: false,
            ext_slot: 0,
            chars,
            map,
            map_w: 256,
            map_h: 256,
            hofs: 0,
            vofs: 0,
        }
    }

    #[test]
    fn priority_transparency_scroll_and_alpha() {
        let mut pal = vec![0u16; 256];
        pal[0] = 0x7C00; // backdrop blue
        pal[16 + 1] = 0x001F; // row 1 red
        pal[32 + 1] = 0x03E0; // row 2 green
        let mut e = Engine {
            bgs: [None, Some(bg(1, 1, 1)), Some(bg(0, 1, 2)), None],
            layer3d: None,
            palette: pal,
            ext_palettes: None,
            blend: Blend::default(),
        };
        let img = e.compose();
        assert_eq!(img.get(0, 0), [0, 0, 255, 255], "tile 0 shows the backdrop");
        assert_eq!(
            img.get(20, 20),
            [0, 255, 0, 255],
            "priority 0 BG2 wins over BG1"
        );
        e.bgs[2].as_mut().unwrap().hofs = -8;
        // Scrolled by -8, BG2's transparent tile 0 now covers x 8..16.
        assert_eq!(e.compose().get(9, 0), [255, 0, 0, 255]);
        e.blend = Blend {
            mode: 1,
            target1: 4,
            target2: 2,
            eva: 8,
            evb: 8,
            evy: 0,
        };
        let c = e.compose().get(20, 20);
        assert_eq!((c[0], c[1]), (e8(31), e8(31)));
        assert_eq!(e.render_layer(1).get(20, 20), [255, 0, 0, 255]);
    }
}
