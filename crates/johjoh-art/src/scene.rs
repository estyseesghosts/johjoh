//! Static title-scene composition contract (docs/05..07).
//!
//! [`RomTitleComposer`] renders the original title frame from the user's ROM
//! (2D layers + the legendary's 3D model) by a frozen per-game recipe, and
//! fails explicitly when it cannot. It never falls back to generic art or an
//! approximation. An explicit user-supplied image
//! ([`UserImageComposer`]) exists only as the documented advanced override.

use std::path::Path;

use johjoh_profiles::Game;
use johjoh_rom::{narc::Narc, nitrofs, VerifiedRom};

use crate::{ArtError, Rgba8Image};

pub const BANNER_W: u32 = 256;
pub const BANNER_H: u32 = 128;
pub const SCREEN_W: u32 = 256;
pub const SCREEN_H: u32 = 192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArtOrigin {
    /// Composed from the verified ROM by a frozen recipe.
    RomComposed,
    /// `--title-image`: explicitly supplied by the user; never satisfies the
    /// automatic-composition acceptance gate.
    UserOverride,
}

#[derive(Clone, Debug)]
pub struct LayerAudit {
    pub source_narc_member: u32,
    pub kind: &'static str,
    pub bounds: (i32, i32, u32, u32),
}

#[derive(Clone, Debug)]
pub struct ComposedScene {
    /// Native DS top screen, when the source provides one.
    pub upper_screen: Option<Rgba8Image>,
    /// Exactly 256x128, what bannertool receives.
    pub banner: Rgba8Image,
    pub origin: ArtOrigin,
    pub selected_frame: Option<u32>,
    pub recipe_version: Option<u32>,
    pub layers: Vec<LayerAudit>,
}

pub trait TitleComposer {
    fn render_static(&self, rom: &VerifiedRom) -> Result<ComposedScene, ArtError>;
}

/// NitroFS path of each edition's title-demo archive.
pub fn title_narc_path(game: Game) -> &'static str {
    match game {
        Game::HeartGold | Game::SoulSilver => "a/0/4/6",
        Game::Platinum => "demo/title/titledemo.narc",
    }
}

#[derive(Clone, Debug)]
pub struct MemberInfo {
    pub index: usize,
    pub size: usize,
    /// Four-character Nitro magic if the member starts with one.
    pub magic: Option<String>,
    /// LZ10/LZ11 compressed (first byte 0x10/0x11 with a plausible size).
    pub compressed: Option<u8>,
}

/// Stage A: inventory of the title archive (types and sizes only; never pixels).
pub fn inventory(rom: &VerifiedRom) -> Result<Vec<MemberInfo>, ArtError> {
    let mut f = rom.open()?;
    // Use the named-file view regardless of packing policy.
    let fs = nitrofs::parse(
        &mut f,
        &rom.header,
        rom.length,
        johjoh_profiles::NitroFsPolicy::FntNamedOnly,
    )?;
    let data = nitrofs::read_file(&mut f, &fs, title_narc_path(rom.game), rom.length)?;
    let narc = Narc::parse(&data)?;
    let mut out = Vec::with_capacity(narc.len());
    for i in 0..narc.len() {
        let m = narc.member(i)?;
        let magic = (m.len() >= 4 && m[..4].iter().all(|b| b.is_ascii_alphanumeric()))
            .then(|| String::from_utf8_lossy(&m[..4]).into_owned());
        let compressed =
            (magic.is_none() && m.len() >= 4 && matches!(m[0], 0x10 | 0x11)).then_some(m[0]);
        out.push(MemberInfo {
            index: i,
            size: m.len(),
            magic,
            compressed,
        });
    }
    Ok(out)
}

/// Read the edition's title archive from the verified ROM.
pub fn title_narc(rom: &VerifiedRom) -> Result<Vec<u8>, ArtError> {
    let mut f = rom.open()?;
    let fs = nitrofs::parse(
        &mut f,
        &rom.header,
        rom.length,
        johjoh_profiles::NitroFsPolicy::FntNamedOnly,
    )?;
    Ok(nitrofs::read_file(
        &mut f,
        &fs,
        title_narc_path(rom.game),
        rom.length,
    )?)
}

/// The legendary each edition's title scene shows.
pub fn legendary(game: Game) -> &'static str {
    match game {
        Game::HeartGold => "Ho-Oh",
        Game::SoulSilver => "Lugia",
        Game::Platinum => "Giratina",
    }
}

/// Render the full title scene (both screens, every layer, the banner) by
/// the edition's frozen recipe.
pub fn render_full(rom: &VerifiedRom) -> Result<crate::compose::Rendered, ArtError> {
    let recipe = crate::recipe::load(rom.game)?;
    let narc = title_narc(rom)?;
    crate::compose::render(&narc, &recipe).map_err(|e| {
        ArtError::TitleScene(format!(
            "the original {} title scene ({}) could not be rendered from this ROM: {e}. No substitute art is used",
            rom.game,
            legendary(rom.game)
        ))
    })
}

/// The ROM-derived composer (recipes in `crates/johjoh-art/recipes`).
pub struct RomTitleComposer;

impl TitleComposer for RomTitleComposer {
    fn render_static(&self, rom: &VerifiedRom) -> Result<ComposedScene, ArtError> {
        let recipe = crate::recipe::load(rom.game)?;
        let r = render_full(rom)?;
        if !r.check.passes() {
            return Err(ArtError::TitleScene(format!(
                "the {} banner crop failed its check ({:.0}% of the logo, {:.0}% of {} visible)",
                rom.game,
                r.check.logo_kept * 100.0,
                r.check.legendary_visible * 100.0,
                legendary(rom.game)
            )));
        }
        Ok(ComposedScene {
            upper_screen: Some(r.top),
            banner: r.banner,
            origin: ArtOrigin::RomComposed,
            selected_frame: Some(recipe.frame),
            recipe_version: Some(recipe.recipe_version),
            layers: r.audit,
        })
    }
}

/// `--title-image`: a 256x128 banner, or a 256x192 top screen cropped to its
/// middle 128 rows (rows 32..160). Anything else is rejected, never scaled.
pub struct UserImageComposer {
    pub image: Rgba8Image,
}

impl UserImageComposer {
    pub fn load(path: &Path) -> Result<Self, ArtError> {
        Ok(UserImageComposer {
            image: Rgba8Image::load_png(path)?,
        })
    }
}

impl TitleComposer for UserImageComposer {
    fn render_static(&self, _rom: &VerifiedRom) -> Result<ComposedScene, ArtError> {
        let img = &self.image;
        let (upper, banner) = match (img.width, img.height) {
            (BANNER_W, BANNER_H) => (None, img.clone()),
            (SCREEN_W, SCREEN_H) => {
                let mut b = Rgba8Image::new(BANNER_W, BANNER_H);
                let row = SCREEN_W as usize * 4;
                b.pixels.copy_from_slice(&img.pixels[32 * row..160 * row]);
                (Some(img.clone()), b)
            }
            (w, h) => return Err(ArtError::Image(format!(
                "--title-image must be 256x128 (a banner) or 256x192 (a top screen), not {w}x{h}"
            ))),
        };
        Ok(ComposedScene {
            upper_screen: upper,
            banner,
            origin: ArtOrigin::UserOverride,
            selected_frame: None,
            recipe_version: None,
            layers: Vec::new(),
        })
    }
}
