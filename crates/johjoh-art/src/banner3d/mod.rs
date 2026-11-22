//! Animated 3D HOME Menu banners made from the user's ROM: the title-screen
//! legendary's own model, textures and idle animation, converted to CGFX
//! (docs/14, docs/19).

pub mod linalg;
pub mod nitro;
pub mod parts;
pub mod preview;
pub mod scene;

use scene::{AlphaMode, Card, Placement};

use johjoh_profiles::Game;

use crate::ArtError;

/// The hardware-tested Platinum layout (pokeplatinum-3ds, tested on a New
/// 3DS XL on 2026-10-23).
pub fn platinum_reference_placement() -> Placement {
    Placement {
        node_prefix: "Giratina",
        material_prefix: "gira",
        fps: 30.0,
        key_step: 4,
        max_joints: 7,
        width: 21.0,
        pos: [0.0, 2.6, 0.0],
        pitch_deg: 10.0,
        yaw_deg: -18.0,
        hover: 6.0,
        counter_spin: true,
        spin_seconds: 10.0,
        uv_offsets: vec![("gira01".into(), -0.4)],
        prune_joints: false,
        shade_bands: 0,
        fit_animated: false,
    }
}

/// Where each edition's legendary lives in its title archive, which of the
/// model's materials are the legendary itself, and how it is placed.
pub struct GameBanner {
    pub bmd: usize,
    pub bca: usize,
    /// Material-name prefixes kept (empty: every material).
    pub keep: &'static [&'static str],
    pub placement: Placement,
    /// The title screen's BG to use as the soft glow behind it (None:
    /// johjoh's own glow).
    pub backdrop_bg: Option<&'static str>,
    /// Put the game's logo card in front (false: the card stays, fully
    /// transparent, so the scene keeps the hardware-tested structure).
    pub show_logo: bool,
}

pub fn game_banner(game: Game) -> GameBanner {
    match game {
        Game::Platinum => GameBanner { bmd: 1, bca: 2, keep: &[], placement: platinum_reference_placement(), backdrop_bg: None, show_logo: false },
        Game::HeartGold => GameBanner {
            bmd: 25,
            bca: 26,
            keep: &["h_"],
            placement: Placement {
                node_prefix: "HoOh",
                // keys every 0.4 s keep it inside the largest banner proven on
                // hardware (431 KB)
                key_step: 12,
                material_prefix: "hooh",
                uv_offsets: Vec::new(),
                prune_joints: true,
                fit_animated: true,
                shade_bands: 0,
                hover: 0.0,
                ..platinum_reference_placement()
            },
            backdrop_bg: Some("upper-bg3"),
            show_logo: true,
        },
        Game::SoulSilver => GameBanner {
            bmd: 20,
            bca: 21,
            keep: &["lugia8:"],
            placement: Placement {
                node_prefix: "Lugia",
                material_prefix: "lugia",
                uv_offsets: Vec::new(),
                prune_joints: true,
                fit_animated: true,
                // 2 bands keep it under ~2000 vertices (each band edge splits them)
                shade_bands: 2,
                key_step: 6,
                hover: 0.0,
                ..platinum_reference_placement()
            },
            backdrop_bg: Some("upper-bg3"),
            show_logo: true,
        },
    }
}

/// Screen pixels per banner unit at depth `z` (the HOME Menu camera; its
/// field of view is the camera's own value, not exactly pi/6).
#[allow(clippy::approx_constant)]
pub fn px_per_unit(z: f64) -> f64 {
    120.0 / ((0.523599f64 / 2.0).tan() * (44.786 - z))
}

/// The opaque/visible bounding box of a picture, cropped out.
fn crop_visible(img: &crate::Rgba8Image) -> Option<crate::Rgba8Image> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..img.height {
        for x in 0..img.width {
            if img.get(x, y)[3] != 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 {
        return None;
    }
    let mut out = crate::Rgba8Image::new(x1 - x0 + 1, y1 - y0 + 1);
    for y in 0..out.height {
        for x in 0..out.width {
            out.put(x, y, img.get(x0 + x, y0 + y));
        }
    }
    Some(out)
}

/// Area-average downscale with premultiplied alpha.
fn downscale(img: &crate::Rgba8Image, w: u32, h: u32) -> crate::Rgba8Image {
    if (w, h) == (img.width, img.height) {
        return img.clone();
    }
    let (sx, sy) = (img.width as f64 / w as f64, img.height as f64 / h as f64);
    let mut out = crate::Rgba8Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (x0, x1, y0, y1) = (x as f64 * sx, (x + 1) as f64 * sx, y as f64 * sy, (y + 1) as f64 * sy);
            let mut acc = [0.0f64; 4];
            let mut area = 0.0;
            let mut yy = y0.floor() as u32;
            while (yy as f64) < y1 && yy < img.height {
                let wy = (y1.min(yy as f64 + 1.0) - y0.max(yy as f64)).max(0.0);
                let mut xx = x0.floor() as u32;
                while (xx as f64) < x1 && xx < img.width {
                    let wx = (x1.min(xx as f64 + 1.0) - x0.max(xx as f64)).max(0.0);
                    let p = img.get(xx, yy);
                    let a = p[3] as f64 / 255.0;
                    let wgt = wx * wy;
                    for k in 0..3 {
                        acc[k] += p[k] as f64 * a * wgt;
                    }
                    acc[3] += a * wgt;
                    area += wgt;
                    xx += 1;
                }
                yy += 1;
            }
            if acc[3] > 0.0 {
                let a = acc[3] / area;
                out.put(x, y, [(acc[0] / acc[3]).round() as u8, (acc[1] / acc[3]).round() as u8, (acc[2] / acc[3]).round() as u8, (a * 255.0).round() as u8]);
            }
        }
    }
    out
}

/// The tested banner's card shapes (pokeplatinum-3ds `scene.py`): every
/// banner keeps them exactly, so its cards differ from the tested ones only in
/// their pixels. The backdrop keeps the tested name too.
const BACK_NAME: &str = "portal";
const BACK_PX: (u32, u32) = (128, 64);
const BACK_WIDTH: f64 = 65.0;
const BACK_CENTER: [f64; 3] = [0.0, 0.44, -30.0];
const LOGO_PX: (u32, u32) = (224, 76);
const LOGO_WIDTH: f64 = 14.9;
const LOGO_CENTER: [f64; 3] = [0.0, -2.46, 15.0];

/// A picture scaled to fit inside `w` x `h` (never enlarged), centred on a
/// transparent `w` x `h` canvas.
fn fit(img: &crate::Rgba8Image, w: u32, h: u32) -> crate::Rgba8Image {
    let k = (w as f64 / img.width as f64).min(h as f64 / img.height as f64).min(1.0);
    let (sw, sh) = (((img.width as f64 * k).round() as u32).clamp(1, w), ((img.height as f64 * k).round() as u32).clamp(1, h));
    let small = downscale(img, sw, sh);
    let mut out = crate::Rgba8Image::new(w, h);
    let (ox, oy) = ((w - sw) / 2, (h - sh) / 2);
    for y in 0..sh {
        for x in 0..sw {
            out.put(ox + x, oy + y, small.get(x, y));
        }
    }
    out
}

/// A backdrop BG as a soft glow: its middle band at the tested backdrop's
/// size, its edges faded out.
fn glow(img: &crate::Rgba8Image) -> crate::Rgba8Image {
    let band = img.height.min(img.width * BACK_PX.1 / BACK_PX.0);
    let mut mid = crate::Rgba8Image::new(img.width, band);
    let y0 = (img.height - band) / 2;
    for y in 0..band {
        for x in 0..img.width {
            mid.put(x, y, img.get(x, y0 + y));
        }
    }
    let mut out = downscale(&mid, BACK_PX.0, BACK_PX.1);
    fade_edges(&mut out);
    out
}

/// johjoh's own glow, for a title screen with no backdrop to use.
fn plain_glow() -> crate::Rgba8Image {
    let mut out = crate::Rgba8Image::new(BACK_PX.0, BACK_PX.1);
    for y in 0..BACK_PX.1 {
        for x in 0..BACK_PX.0 {
            out.put(x, y, [150, 60, 120, 200]);
        }
    }
    fade_edges(&mut out);
    out
}

fn fade_edges(out: &mut crate::Rgba8Image) {
    let (w, h) = (out.width, out.height);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((x as f64 + 0.5) / w as f64 * 2.0 - 1.0, (y as f64 + 0.5) / h as f64 * 2.0 - 1.0);
            let r = (u * u + v * v).sqrt();
            let fade = ((1.0 - r) / 0.45).clamp(0.0, 1.0);
            let mut p = out.get(x, y);
            p[3] = (p[3] as f64 * fade * fade * (3.0 - 2.0 * fade)) as u8;
            out.put(x, y, p);
        }
    }
}

/// The flat HOME Menu banner for editions without a 3D one: the game's own
/// title-screen logo (its layer is already cut out of the background),
/// cropped and centred on a transparent 256x128 picture.
pub fn logo_banner(rom: &johjoh_rom::VerifiedRom) -> Result<crate::Rgba8Image, ArtError> {
    let r = crate::scene::render_full(rom)?;
    let layer = r
        .layers
        .iter()
        .find(|(n, _)| n == "upper-bg2")
        .map(|(_, i)| i)
        .ok_or_else(|| ArtError::TitleScene("the title screen's logo layer is missing".into()))?;
    let logo = crop_visible(layer).ok_or_else(|| ArtError::TitleScene("the title screen's logo layer is empty".into()))?;
    Ok(fit(&logo, 256, 128))
}

pub struct Banner3d {
    pub scene: scene::Scene,
    pub cgfx: Vec<u8>,
}

/// The animated 3D banner from the user's ROM: the title screen's legendary
/// (model, textures, idle animation), its logo in front and, for HG/SS, the
/// title screen's glow behind. Fails explicitly; never substitutes art.
pub fn build(rom: &johjoh_rom::VerifiedRom) -> Result<Banner3d, ArtError> {
    let s = build_scene(rom)?;
    let cgfx = crate::cgfx::write_scene(&s)?;
    Ok(Banner3d { scene: s, cgfx })
}

/// The banner's scene, before it is written as CGFX.
pub fn build_scene(rom: &johjoh_rom::VerifiedRom) -> Result<scene::Scene, ArtError> {
    build_scene_with(rom, &game_banner(rom.game))
}

pub fn build_scene_with(rom: &johjoh_rom::VerifiedRom, g: &GameBanner) -> Result<scene::Scene, ArtError> {
    let narc_bytes = crate::scene::title_narc(rom)?;
    let narc = johjoh_rom::narc::Narc::parse(&narc_bytes)?;
    let keep = |m: &nitro::Material| g.keep.is_empty() || g.keep.iter().any(|k| m.name.starts_with(k));
    let parts = parts::build(narc.member(g.bmd)?, Some(narc.member(g.bca)?), &keep)?;
    let r = crate::scene::render_full(rom)?;
    let layer = |name: &str| {
        r.layers.iter().find(|(n, _)| n == name).map(|(_, i)| i).ok_or_else(|| ArtError::TitleScene(format!("the title screen's {name} layer is missing")))
    };
    let logo = crop_visible(layer("upper-bg2")?).ok_or_else(|| ArtError::TitleScene("the title screen's logo layer is empty".into()))?;
    // in the tested logo's place: one texel per screen pixel, over the lower bar
    let logo = if g.show_logo { fit(&logo, LOGO_PX.0, LOGO_PX.1) } else { crate::Rgba8Image::new(LOGO_PX.0, LOGO_PX.1) };
    let front = [card("logo", &logo, LOGO_WIDTH, LOGO_CENTER, AlphaMode::Blend)];
    let glow = match g.backdrop_bg {
        Some(bg) => glow(layer(bg)?),
        None => plain_glow(),
    };
    let back = [card(BACK_NAME, &glow, BACK_WIDTH, BACK_CENTER, AlphaMode::Blend)];
    scene::build(&parts, &g.placement, &back, &front)
}

/// A card for the scene from an RGBA picture.
pub fn card(name: &str, img: &crate::Rgba8Image, width: f64, center: [f64; 3], mode: AlphaMode) -> Card {
    Card { name: name.into(), width_px: img.width, height_px: img.height, rgba: img.pixels.clone(), width, center, mode }
}

/// The reference banner, made exactly as the tested toolchain makes it: for
/// checking this writer against the CGFX that was tried on hardware.
pub fn reference_platinum_cgfx(nsbmd: &[u8], nsbca: &[u8], portal: &crate::Rgba8Image, logo: &crate::Rgba8Image) -> Result<Vec<u8>, ArtError> {
    let parts = parts::build(nsbmd, Some(nsbca), &|_| true)?;
    let back = [card(BACK_NAME, portal, BACK_WIDTH, BACK_CENTER, AlphaMode::Blend)];
    let front = [card("logo", logo, LOGO_WIDTH, LOGO_CENTER, AlphaMode::Blend)];
    let s = scene::build(&parts, &platinum_reference_placement(), &back, &front)?;
    crate::cgfx::write_scene(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Byte-for-byte check against the banner tested on hardware. Needs local
    /// files (never committed): JOHJOH_PLATINUM_ROM, and JOHJOH_BANNER3D_ART
    /// (pokeplatinum-3ds's tools/banner3d/art).
    #[test]
    fn platinum_matches_tested_banner() {
        let (Ok(rom), Ok(art)) = (std::env::var("JOHJOH_PLATINUM_ROM"), std::env::var("JOHJOH_BANNER3D_ART")) else {
            eprintln!("skipped: JOHJOH_PLATINUM_ROM / JOHJOH_BANNER3D_ART not set");
            return;
        };
        let data = std::fs::read(rom).unwrap();
        let narc_bytes = test_support::titledemo(&data);
        let narc = johjoh_rom::narc::Narc::parse(&narc_bytes).unwrap();
        let art = std::path::Path::new(&art);
        let portal = crate::Rgba8Image::load_png(&art.join("portal.png")).unwrap();
        let logo = crate::Rgba8Image::load_png(&art.join("logo.png")).unwrap();
        let cgfx = reference_platinum_cgfx(narc.member(1).unwrap(), narc.member(2).unwrap(), &portal, &logo).unwrap();
        if let Ok(out) = std::env::var("JOHJOH_BANNER3D_OUT") {
            std::fs::write(out, &cgfx).unwrap();
        }
        assert_eq!(test_support::sha1_hex(&cgfx), "61f6c04af266d2d1207f9f8de7957613bc6ebd1d");
    }

    mod test_support {
        /// demo/title/titledemo.narc from a Platinum ROM, by its FNT name.
        pub fn titledemo(rom: &[u8]) -> Vec<u8> {
            let mut c = std::io::Cursor::new(rom);
            let header = johjoh_rom::header::NdsHeader::parse(&rom[..0x200]).unwrap();
            let fs = johjoh_rom::nitrofs::parse(&mut c, &header, rom.len() as u64, johjoh_profiles::NitroFsPolicy::FntNamedOnly).unwrap();
            johjoh_rom::nitrofs::read_file(&mut c, &fs, "demo/title/titledemo.narc", rom.len() as u64).unwrap()
        }

        pub fn sha1_hex(data: &[u8]) -> String {
            // small SHA-1 for the test only
            let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
            let mut msg = data.to_vec();
            let bitlen = (data.len() as u64) * 8;
            msg.push(0x80);
            while msg.len() % 64 != 56 {
                msg.push(0);
            }
            msg.extend(bitlen.to_be_bytes());
            for chunk in msg.chunks(64) {
                let mut w = [0u32; 80];
                for i in 0..16 {
                    w[i] = u32::from_be_bytes(chunk[4 * i..4 * i + 4].try_into().unwrap());
                }
                for i in 16..80 {
                    w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
                }
                let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
                for (i, wi) in w.iter().enumerate() {
                    let (f, k) = match i {
                        0..=19 => ((b & c) | (!b & d), 0x5A827999),
                        20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                        40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                        _ => (b ^ c ^ d, 0xCA62C1D6),
                    };
                    let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
                    e = d;
                    d = c;
                    c = b.rotate_left(30);
                    b = a;
                    a = t;
                }
                for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
                    *x = x.wrapping_add(y);
                }
            }
            h.iter().map(|x| format!("{x:08x}")).collect()
        }
    }
}
