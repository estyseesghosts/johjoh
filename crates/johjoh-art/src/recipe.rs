//! Frozen title-scene recipes (`recipes/*.title_scene.recipe.json`).
//!
//! A recipe holds only numbers and title-archive member indices: which
//! members feed which BG, the hardware register values the game sets, the
//! camera and lights, the timeline frame to freeze, and how the banner is
//! cut. Every value is traced to the decompilation in docs/13's per-game
//! SceneEvidence notes. No pixels live here.

use serde::Deserialize;

use johjoh_profiles::Game;

use crate::ArtError;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub recipe_version: u32,
    /// Draw count since the title loop started (anim frame = (frame-1) mod n).
    pub frame: u32,
    /// The upper screen (logo engine).
    pub top: EngineRecipe,
    /// The lower screen (3D engine).
    pub bottom: EngineRecipe,
    pub layer3d_priority: u8,
    pub models: Vec<ModelRecipe>,
    /// Model translation in world units.
    pub model_trans: [f64; 3],
    pub hover: Option<Hover>,
    pub camera: Camera,
    /// fx16 light vectors and BGR555 colours for lights 0..3.
    pub lights: [[i32; 4]; 4],
    pub banner: BannerRecipe,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaletteLoad {
    pub member: u32,
    /// First destination colour index.
    pub dst: usize,
    /// First source colour index.
    pub src: usize,
    pub count: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtPalette {
    pub slot: usize,
    pub member: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BgRecipe {
    pub bg: usize,
    pub chars: u32,
    pub screen: u32,
    pub color256: bool,
    pub priority: u8,
    pub ext_slot: usize,
    /// BG size in pixels (256 or 512).
    pub size: [u32; 2],
    pub hofs: i32,
    pub vofs: i32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlendRecipe {
    pub mode: u8,
    pub target1: u8,
    pub target2: u8,
    pub eva: u8,
    pub evb: u8,
    pub evy: u8,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glow {
    /// Palette rows (bit n = row n) the fade touches.
    pub rows_mask: u16,
    pub duration: i32,
    /// Target colour, 5-bit RGB.
    pub target: [i32; 3],
    /// IN steps, OUT steps and PAUSE frames of the glow state machine.
    pub in_max: i32,
    pub pause: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineRecipe {
    pub palettes: Vec<PaletteLoad>,
    /// Colour forced into palette entry 0 (BG_SetMaskColor), BGR555.
    pub backdrop: u16,
    pub ext_palettes: Vec<ExtPalette>,
    pub bgs: Vec<BgRecipe>,
    pub blend: BlendRecipe,
    pub glow: Option<Glow>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRecipe {
    pub bmd: u32,
    pub bca: Option<u32>,
    pub bta: Option<u32>,
    pub btp: Option<u32>,
    pub bma: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hover {
    pub step_deg: i32,
    pub factor: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub eye: [f64; 3],
    pub target: [f64; 3],
    /// Half field-of-view as a 16-bit angle index.
    pub fov_idx: u32,
    pub aspect: f64,
    pub near: f64,
    pub far: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BannerRecipe {
    /// First upper-screen row of the banner.
    pub top_y: i32,
    /// Upper-screen BGs behind the legendary (composed with the engine's blend).
    pub back_bgs: Vec<usize>,
    /// Upper-screen BGs in front of it, drawn in this order.
    pub front_bgs: Vec<usize>,
    /// 3D-layer rectangle (x, y, w, h) and where it lands in the banner.
    pub src3d: [i32; 4],
    pub dst3d: [i32; 2],
}

pub fn recipe_json(game: Game) -> &'static str {
    match game {
        Game::HeartGold => include_str!("../recipes/heartgold.title_scene.recipe.json"),
        Game::SoulSilver => include_str!("../recipes/soulsilver.title_scene.recipe.json"),
        Game::Platinum => include_str!("../recipes/platinum.title_scene.recipe.json"),
    }
}

pub fn load(game: Game) -> Result<Recipe, ArtError> {
    parse(recipe_json(game))
}

pub fn parse(json: &str) -> Result<Recipe, ArtError> {
    let r: Recipe = serde_json::from_str(json)
        .map_err(|e| ArtError::TitleScene(format!("title-scene recipe: {e}")))?;
    if r.frame == 0 {
        return Err(ArtError::TitleScene(
            "title-scene recipe: frame must be at least 1".into(),
        ));
    }
    for e in [&r.top, &r.bottom] {
        for b in &e.bgs {
            if b.bg > 3 || !matches!(b.size, [256 | 512, 256 | 512]) {
                return Err(ArtError::TitleScene(
                    "title-scene recipe: bad BG number or size".into(),
                ));
            }
        }
    }
    let [x, y, w, h] = r.banner.src3d;
    if x < 0 || y < 0 || w <= 0 || h <= 0 || x + w > 256 || y + h > 192 {
        return Err(ArtError::TitleScene(
            "title-scene recipe: 3D crop is outside the screen".into(),
        ));
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_recipes_parse() {
        for g in [Game::HeartGold, Game::SoulSilver, Game::Platinum] {
            let r = load(g).unwrap();
            assert_eq!(r.recipe_version, 1);
            assert!(!r.models.is_empty());
        }
        assert!(parse("{}").is_err());
    }
}
