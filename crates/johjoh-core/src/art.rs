//! HOME Menu metadata for a forwarder: SMDH bytes + 256x128 banner image.

use johjoh_art::nds_banner::{normalize_title, NdsBanner};
use johjoh_art::scene::{ArtOrigin, RomTitleComposer, TitleComposer, UserImageComposer};
use johjoh_art::Rgba8Image;
use johjoh_ctr::smdh::{bannertool_small_from_large, fit, Smdh, SmdhTitle, LONG_UNITS, SHORT_UNITS};
use johjoh_profiles::bundle::Bundle;
use johjoh_profiles::{Game, GameProfile};
use johjoh_rom::VerifiedRom;

use crate::{Error, ErrorKind};

/// Background behind transparent NDS icon pixels (RGB565 has no alpha).
/// White matches how the 3DS presents DS-title icons on HOME Menu.
pub const ICON_BACKGROUND: [u8; 3] = [255, 255, 255];

pub struct ForwarderArt {
    pub smdh: Vec<u8>,
    pub banner: Rgba8Image,
    /// The animated 3D banner (CGFX) made from the ROM, for Original art
    /// without a --title-image; it replaces `banner` in the CIA.
    pub banner_cgfx: Option<Vec<u8>>,
    pub origin: &'static str,
    pub short_title: String,
    pub long_title: String,
    pub publisher: String,
}

/// Programmer art: the ports' own icon/banner and labels. No ROM involved.
pub fn programmer(bundle: &Bundle, game: Game) -> Result<ForwarderArt, Error> {
    let p = game.profile();
    let g = bundle.game(game)?;
    let large = Rgba8Image::load_png(&bundle.verified_ref(&g.generic_icon)?)?;
    let banner = Rgba8Image::load_png(&bundle.verified_ref(&g.generic_banner)?)?;
    if (large.width, large.height) != (48, 48) || (banner.width, banner.height) != (256, 128) {
        return Err(Error::new(ErrorKind::MissingBundle, format!("the bundled programmer art for {game} has the wrong size")));
    }
    let small = bannertool_small_from_large(&large);
    let smdh = Smdh::uniform(p.generic_short_title, p.generic_long_title, p.generic_publisher, &small, &large)?;
    Ok(ForwarderArt {
        smdh: smdh.to_bytes(),
        banner,
        banner_cgfx: None,
        origin: "programmer",
        short_title: p.generic_short_title.into(),
        long_title: p.generic_long_title.into(),
        publisher: p.generic_publisher.into(),
    })
}

/// SMDH slot -> DS banner language index (docs/04 step 8). DS has JP, EN,
/// FR, DE, IT, ES (+ZH v2, +KO v3); everything else falls back to English.
fn ds_language_for_slot(slot: usize) -> usize {
    match slot {
        0..=5 => slot,
        6 => 6,
        7 => 7,
        _ => 1,
    }
}

pub struct OriginalIdentity {
    pub titles: [SmdhTitle; 16],
    pub large: Rgba8Image,
    pub small: Rgba8Image,
}

/// Icon and localized titles from the ROM banner.
pub fn original_identity(rom: &VerifiedRom) -> Result<OriginalIdentity, Error> {
    let banner = NdsBanner::read_from_rom(rom)?;
    let icon = banner.icon_rgba();
    // Nearest-neighbour from the 32x32 source for both sizes (no blur), then
    // flattened: RGB565 cannot hold the transparency.
    let large = icon.resize_nearest(48, 48).flatten_over(ICON_BACKGROUND);
    let small = icon.resize_nearest(24, 24).flatten_over(ICON_BACKGROUND);
    let publisher = rom.profile.original_publisher;
    let english = banner.titles[1].clone().unwrap_or_default();
    let titles = std::array::from_fn(|slot| {
        let raw = banner.titles.get(ds_language_for_slot(slot)).cloned().flatten().filter(|t| !t.trim().is_empty());
        let t = normalize_title(raw.as_deref().unwrap_or(&english)).title;
        SmdhTitle { short: fit(&t, SHORT_UNITS), long: fit(&t, LONG_UNITS), publisher: publisher.into() }
    });
    Ok(OriginalIdentity { titles, large, small })
}

/// Original art: needs the composed ROM title scene (or an explicit override).
pub fn original(rom: &VerifiedRom, title_image: Option<&std::path::Path>) -> Result<ForwarderArt, Error> {
    let id = original_identity(rom)?;
    let mut scene = match title_image {
        Some(path) => UserImageComposer::load(path)?.render_static(rom)?,
        None => RomTitleComposer.render_static(rom)?,
    };
    // Platinum: the animated Giratina. HeartGold/SoulSilver: their own title
    // logo, flat (their 3D banners crash the HOME Menu, docs/19).
    let banner_cgfx = match (title_image, rom.game) {
        (Some(_), _) => None,
        (None, Game::Platinum) => Some(johjoh_art::banner3d::build(rom)?.cgfx),
        (None, _) => {
            scene.banner = johjoh_art::banner3d::logo_banner(rom)?;
            None
        }
    };
    let smdh = Smdh::new(id.titles.clone(), &id.small, &id.large)?;
    Ok(ForwarderArt {
        smdh: smdh.to_bytes(),
        banner: scene.banner,
        banner_cgfx,
        origin: match scene.origin {
            ArtOrigin::RomComposed => "rom",
            ArtOrigin::UserOverride => "user_override",
        },
        short_title: id.titles[1].short.clone(),
        long_title: id.titles[1].long.clone(),
        publisher: id.titles[1].publisher.clone(),
    })
}

pub fn profile_for(game: Game) -> &'static GameProfile {
    game.profile()
}
