//! The deterministic title-scene composer: a recipe plus the title archive
//! in, both DS screens, the 3D layer, every BG layer on its own, and the
//! 256x128 banner out. No GPU, no randomness, no fallback art.

use johjoh_rom::narc::Narc;

use crate::bg::{Blend, Engine, TextBg};
use crate::draw::{draw, Instance};
use crate::g3d::{light_vector_fx16, look_at, perspective, rasterize, Frame3d, Gx};
use crate::nitro::anim::{JntAnm, MatAnm};
use crate::nitro::g2d::{parse_ncgr, parse_nclr, parse_nscr};
use crate::nitro::model::Model;
use crate::nitro::tex::Tex0;
use crate::recipe::{BgRecipe, EngineRecipe, Recipe};
use crate::scene::LayerAudit;
use crate::{ArtError, Rgba8Image};

pub struct Rendered {
    pub top: Rgba8Image,
    pub bottom: Rgba8Image,
    pub layer3d: Rgba8Image,
    /// (name, image) for each BG present on either screen.
    pub layers: Vec<(String, Rgba8Image)>,
    pub banner: Rgba8Image,
    pub audit: Vec<LayerAudit>,
    pub check: BannerCheck,
}

/// The banner's separate acceptance check: how much of the logo survives the
/// crop, and how much of the legendary stays visible (inside the crop and not
/// under the logo).
#[derive(Clone, Copy, Debug)]
pub struct BannerCheck {
    pub logo_kept: f64,
    pub legendary_visible: f64,
    pub legendary_pixels: u32,
}

impl BannerCheck {
    pub const MIN_LOGO: f64 = 0.97;
    /// Share of the legendary's rendered pixels that must stay visible.
    pub const MIN_LEGENDARY: f64 = 0.30;

    pub fn passes(&self) -> bool {
        self.logo_kept >= Self::MIN_LOGO && self.legendary_visible >= Self::MIN_LEGENDARY
    }
}

fn member<'a>(narc: &Narc<'a>, i: u32) -> Result<&'a [u8], ArtError> {
    narc.member(i as usize)
        .map_err(|_| ArtError::TitleScene(format!("the title archive has no member {i}")))
}

/// The HGSS glow state machine (TitleScreenAnim_RunTopScreenGlow): the fade
/// step after `frames` updates.
pub fn glow_step(frames: u32, in_max: i32, pause: i32) -> i32 {
    let (mut state, mut step, mut timer) = (0, 0, 0);
    for _ in 0..frames {
        match state {
            0 => {
                state = 1;
                step = 0;
            }
            1 => {
                step += 1;
                if step > in_max {
                    state = 2;
                }
            }
            2 => {
                step -= 1;
                if step == 0 {
                    state = 3;
                    timer = 0;
                }
            }
            _ => {
                timer += 1;
                if timer > pause {
                    state = 0;
                }
            }
        }
    }
    step
}

/// PaletteData_FadePalettesTowardsColorStep on the rows in `mask`.
pub fn fade_rows(pal: &mut [u16], mask: u16, duration: i32, step: i32, target: [i32; 3]) {
    for row in 0..16 {
        if mask & (1 << row) == 0 {
            continue;
        }
        for c in pal.iter_mut().skip(row * 16).take(16) {
            let ch = |s: u32, t: i32| {
                let v = ((*c >> s) & 31) as i32;
                (v + (t - v) * step / duration) as u16
            };
            *c = ch(0, target[0]) | (ch(5, target[1]) << 5) | (ch(10, target[2]) << 10);
        }
    }
}

/// The Platinum hover: Giratina's y after `frames` updates.
pub fn hover_y(frames: u32, step_deg: i32, factor: f64) -> f64 {
    let (mut angle, mut y) = (0i32, 0i32);
    for _ in 0..frames {
        angle = (angle + step_deg) % 360;
        // The game passes an index where degrees are expected; reproduce it.
        let deg = ((angle * 0xFFFF / 360) as u16 % 360) as f64;
        let idx = (deg * 65536.0 / 360.0) as i64 & 0xFFFF;
        let sin = (f64::sin(idx as f64 * std::f64::consts::TAU / 65536.0) * 4096.0).round() as i32;
        y -= (sin as f64 * factor) as i32;
    }
    y as f64 / 4096.0
}

fn build_bg(
    narc: &Narc,
    r: &BgRecipe,
    audit: &mut Vec<LayerAudit>,
    screen: &'static str,
) -> Result<TextBg, ArtError> {
    let chars = parse_ncgr(member(narc, r.chars)?)?;
    if chars.bpp8 != r.color256 {
        return Err(ArtError::TitleScene(format!(
            "member {} has the wrong colour depth for BG{}",
            r.chars, r.bg
        )));
    }
    let scr = parse_nscr(member(narc, r.screen)?)?;
    let n = (r.size[0] / 8 * r.size[1] / 8) as usize;
    let mut map = scr.entries.clone();
    map.resize(n, 0);
    audit.push(LayerAudit {
        source_narc_member: r.chars,
        kind: screen,
        bounds: (r.hofs, r.vofs, r.size[0], r.size[1]),
    });
    audit.push(LayerAudit {
        source_narc_member: r.screen,
        kind: screen,
        bounds: (r.hofs, r.vofs, scr.width, scr.height),
    });
    Ok(TextBg {
        priority: r.priority,
        color256: r.color256,
        ext_slot: r.ext_slot,
        chars: chars.data,
        map,
        map_w: r.size[0],
        map_h: r.size[1],
        hofs: r.hofs,
        vofs: r.vofs,
    })
}

fn build_engine(
    narc: &Narc,
    e: &EngineRecipe,
    frame: u32,
    audit: &mut Vec<LayerAudit>,
    screen: &'static str,
) -> Result<Engine, ArtError> {
    let mut palette = vec![0u16; 256];
    for p in &e.palettes {
        let src = parse_nclr(member(narc, p.member)?)?.colors;
        for k in 0..p.count {
            let c = *src.get(p.src + k).ok_or_else(|| {
                ArtError::TitleScene(format!("palette member {} is too short", p.member))
            })?;
            if let Some(d) = palette.get_mut(p.dst + k) {
                *d = c;
            }
        }
        audit.push(LayerAudit {
            source_narc_member: p.member,
            kind: screen,
            bounds: (p.dst as i32, 0, p.count as u32, 1),
        });
    }
    palette[0] = e.backdrop;
    if let Some(g) = &e.glow {
        let step = glow_step(frame, g.in_max, g.pause);
        fade_rows(&mut palette, g.rows_mask, g.duration, step, g.target);
    }
    let ext_palettes = if e.ext_palettes.is_empty() {
        None
    } else {
        let mut ext = vec![vec![0u16; 16 * 256]; 4];
        for x in &e.ext_palettes {
            let src = parse_nclr(member(narc, x.member)?)?.colors;
            let slot = ext
                .get_mut(x.slot)
                .ok_or_else(|| ArtError::TitleScene("bad extended palette slot".into()))?;
            for (d, s) in slot.iter_mut().zip(src) {
                *d = s;
            }
            audit.push(LayerAudit {
                source_narc_member: x.member,
                kind: screen,
                bounds: (x.slot as i32, 0, 256, 1),
            });
        }
        Some(ext)
    };
    let mut bgs: [Option<TextBg>; 4] = Default::default();
    for b in &e.bgs {
        bgs[b.bg] = Some(build_bg(narc, b, audit, screen)?);
    }
    let bl = e.blend;
    Ok(Engine {
        bgs,
        layer3d: None,
        palette,
        ext_palettes,
        blend: Blend {
            mode: bl.mode,
            target1: bl.target1,
            target2: bl.target2,
            eva: bl.eva,
            evb: bl.evb,
            evy: bl.evy,
        },
    })
}

/// The rendered 3D layer and the legendary's own mask: polygons whose
/// material enables a light are the Pokémon; unlit ones (sky, clouds,
/// sparkles) are scenery.
fn render_3d(
    narc: &Narc,
    r: &Recipe,
    audit: &mut Vec<LayerAudit>,
) -> Result<(Frame3d, Vec<bool>), ArtError> {
    struct Loaded {
        model: Model,
        jnt: Option<JntAnm>,
        mats: Vec<MatAnm>,
    }
    let mut loaded = Vec::new();
    for m in &r.models {
        let model = Model::parse(member(narc, m.bmd)?)?;
        audit.push(LayerAudit {
            source_narc_member: m.bmd,
            kind: "3d model",
            bounds: (0, 0, 256, 192),
        });
        let jnt = match m.bca {
            Some(i) => {
                audit.push(LayerAudit {
                    source_narc_member: i,
                    kind: "3d joint animation",
                    bounds: (0, 0, 256, 192),
                });
                Some(JntAnm::parse(member(narc, i)?)?)
            }
            None => None,
        };
        let mut mats = Vec::new();
        for i in [m.bta, m.btp, m.bma].into_iter().flatten() {
            audit.push(LayerAudit {
                source_narc_member: i,
                kind: "3d material animation",
                bounds: (0, 0, 256, 192),
            });
            mats.push(MatAnm::parse(member(narc, i)?)?);
        }
        loaded.push(Loaded { model, jnt, mats });
    }

    let c = &r.camera;
    let ang = c.fov_idx as f64 * std::f64::consts::TAU / 65536.0;
    let q = |v: f64| (v * 4096.0).round() / 4096.0;
    let mut gx = Gx::new();
    gx.proj = perspective(q(ang.sin()), q(ang.cos()), c.aspect, c.near, c.far);
    let view = look_at(c.eye, [0.0, 1.0, 0.0], c.target);
    let lights: [([f64; 3], u32); 4] = std::array::from_fn(|i| {
        (
            light_vector_fx16(r.lights[i][0], r.lights[i][1], r.lights[i][2]),
            r.lights[i][3] as u32,
        )
    });
    let mut trans = r.model_trans;
    if let Some(h) = &r.hover {
        trans[1] += hover_y(r.frame, h.step_deg, h.factor);
    }
    // Frame shown at draw k: the objects advanced k-1 times, wrapping.
    let k = r.frame - 1;
    let mut texs: Vec<&Tex0> = Vec::new();
    for l in &loaded {
        let tex_src = match &l.model.tex {
            Some(t) => {
                texs.push(t);
                texs.len() - 1
            }
            None => usize::MAX,
        };
        let inst = Instance {
            model: &l.model,
            joint: l.jnt.as_ref().map(|j| (j, k % j.num_frame.max(1))),
            materials: l.mats.iter().map(|m| (m, k % m.num_frame.max(1))).collect(),
            trans,
            scale: [1.0; 3],
            tex_src,
        };
        draw(&mut gx, &inst, &view, &lights)?;
    }
    let frame = rasterize(&gx.polys, &texs)?;
    let lit: Vec<_> = gx
        .polys
        .iter()
        .filter(|p| p.attr & 15 != 0)
        .cloned()
        .collect();
    let subject = rasterize(&lit, &texs)?;
    Ok((frame, subject.alpha.iter().map(|&a| a > 0).collect()))
}

/// Copy `src` over `dst` at (dx, dy) where `src` is opaque (alpha > 0),
/// blending by its alpha.
fn over(
    dst: &mut Rgba8Image,
    src: &Rgba8Image,
    sx: i32,
    sy: i32,
    w: i32,
    h: i32,
    dx: i32,
    dy: i32,
) {
    for y in 0..h {
        for x in 0..w {
            let (tx, ty) = (dx + x, dy + y);
            if tx < 0 || ty < 0 || tx >= dst.width as i32 || ty >= dst.height as i32 {
                continue;
            }
            let s = src.get((sx + x) as u32, (sy + y) as u32);
            if s[3] == 0 {
                continue;
            }
            let d = dst.get(tx as u32, ty as u32);
            let a = s[3] as u32;
            let mix = |k: usize| ((s[k] as u32 * a + d[k] as u32 * (255 - a) + 127) / 255) as u8;
            dst.put(tx as u32, ty as u32, [mix(0), mix(1), mix(2), 255]);
        }
    }
}

pub fn render(narc_bytes: &[u8], r: &Recipe) -> Result<Rendered, ArtError> {
    let narc = Narc::parse(narc_bytes)?;
    let mut audit = Vec::new();
    let top = build_engine(&narc, &r.top, r.frame, &mut audit, "upper screen")?;
    let mut bottom = build_engine(&narc, &r.bottom, r.frame, &mut audit, "lower screen")?;
    let (frame3d, subject) = render_3d(&narc, r, &mut audit)?;
    if !subject.iter().any(|&m| m) {
        return Err(ArtError::TitleScene(
            "the legendary did not render (no lit polygons on screen)".into(),
        ));
    }
    let layer3d = frame3d.to_rgba();
    bottom.layer3d = Some((frame3d, r.layer3d_priority));

    let mut layers = Vec::new();
    let mut mask = Rgba8Image::new(256, 192);
    for (k, &m) in subject.iter().enumerate() {
        if m {
            mask.pixels[k * 4..k * 4 + 4].copy_from_slice(&layer3d.pixels[k * 4..k * 4 + 4]);
        }
    }
    layers.push(("3d-legendary".to_string(), mask));
    for (name, e) in [("upper", &top), ("lower", &bottom)] {
        for i in 0..4 {
            if e.bgs[i].is_some() {
                layers.push((format!("{name}-bg{i}"), e.render_layer(i)));
            }
        }
    }

    // Banner: the upper screen's back layers (with their blend), the
    // legendary from the lower screen's 3D layer, then the logo layers.
    let b = &r.banner;
    let mut back = Engine {
        bgs: Default::default(),
        layer3d: None,
        palette: top.palette.clone(),
        ext_palettes: top.ext_palettes.clone(),
        blend: top.blend,
    };
    for &i in &b.back_bgs {
        back.bgs[i] = top.bgs[i].clone();
    }
    let back_img = back.compose();
    let mut banner = Rgba8Image::new(crate::scene::BANNER_W, crate::scene::BANNER_H);
    over(&mut banner, &back_img, 0, 0, 256, 192, 0, -b.top_y);
    let [sx, sy, sw, sh] = b.src3d;
    over(
        &mut banner,
        &layer3d,
        sx,
        sy,
        sw,
        sh,
        b.dst3d[0],
        b.dst3d[1],
    );
    for &i in &b.front_bgs {
        over(
            &mut banner,
            &top.render_layer(i),
            0,
            0,
            256,
            192,
            0,
            -b.top_y,
        );
    }
    let check = banner_check(r, &top, &subject);
    for px in banner.pixels.chunks_exact_mut(4) {
        px[3] = 255;
    }

    Ok(Rendered {
        top: top.compose(),
        bottom: bottom.compose(),
        layer3d,
        layers,
        banner,
        audit,
        check,
    })
}

fn banner_check(r: &Recipe, top: &Engine, subject: &[bool]) -> BannerCheck {
    let b = &r.banner;
    let mut logo = vec![false; 256 * 192];
    for &i in &b.front_bgs {
        let l = top.render_layer(i);
        for (k, px) in l.pixels.chunks_exact(4).enumerate() {
            logo[k] |= px[3] != 0;
        }
    }
    let total = logo.iter().filter(|&&v| v).count().max(1);
    let in_banner = |y: i32| (0..128).contains(&y);
    let kept = (0..192 * 256)
        .filter(|&k| logo[k] && in_banner(k as i32 / 256 - b.top_y))
        .count();
    let [sx, sy, sw, sh] = b.src3d;
    let mut vis = 0u32;
    for y in sy..sy + sh {
        for x in sx..sx + sw {
            if !subject[(y * 256 + x) as usize] {
                continue;
            }
            let (bx, by) = (x - sx + b.dst3d[0], y - sy + b.dst3d[1]);
            if !(0..256).contains(&bx) || !in_banner(by) {
                continue;
            }
            let ly = by + b.top_y;
            if (0..192).contains(&ly) && logo[(ly * 256 + bx) as usize] {
                continue;
            }
            vis += 1;
        }
    }
    let whole = subject.iter().filter(|&&v| v).count().max(1) as f64;
    BannerCheck {
        logo_kept: kept as f64 / total as f64,
        legendary_visible: vis as f64 / whole,
        legendary_pixels: vis,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glow_cycle_and_fade() {
        assert_eq!(glow_step(1, 60, 20), 0);
        assert_eq!(glow_step(62, 60, 20), 61);
        assert_eq!(glow_step(123, 60, 20), 0);
        // SETUP + 61 IN + 61 OUT + 21 PAUSE: one full period of 144.
        assert_eq!(glow_step(144 + 62, 60, 20), 61);
        let mut pal = vec![0x7FFFu16; 256];
        fade_rows(&mut pal, 0x0100, 160, 80, [12, 12, 12]);
        assert_eq!(pal[0], 0x7FFF);
        assert_eq!(pal[128] & 31, 22); // 31 + (12-31)*80/160, truncated toward zero
    }

    #[test]
    fn hover_is_small_and_deterministic() {
        let a = hover_y(100, 2, 0.3);
        assert_eq!(a, hover_y(100, 2, 0.3));
        assert!(a.abs() < 100.0);
    }
}
