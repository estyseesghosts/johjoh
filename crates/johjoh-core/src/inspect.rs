//! `johjoh inspect`: read-only identification and metadata (docs/04 step 10).

use johjoh_art::nds_banner::{normalize_title, NdsBanner, DS_LANGUAGES};
use johjoh_art::Rgba8Image;
use johjoh_profiles::Game;
use johjoh_rom::{nitrofs, VerifiedRom};

use crate::{Cancel, Error, Event, Events, Stage};

#[derive(Clone, Debug, serde::Serialize)]
pub struct LocalizedTitle {
    pub language: &'static str,
    pub title: String,
    pub publisher_line: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Inspection {
    pub game: Game,
    pub rom: &'static str,
    pub revision: u8,
    pub sha1: String,
    pub size: u64,
    pub header_title: String,
    pub game_code: Option<String>,
    pub maker_code: String,
    pub banner_version: Option<u16>,
    pub titles: Vec<LocalizedTitle>,
    pub banner_error: Option<String>,
    pub pak_files: usize,
    pub pak_overlays: usize,
    pub pak_bytes: u64,
    pub pak_build_id: &'static str,
    pub title_archive_members: Option<usize>,
    pub publisher: &'static str,
    /// The authentic 32x32 ROM banner icon, kept in process memory only.
    /// Never serialized: `johjoh inspect --json` must not leak 4096 bytes of
    /// ROM-derived pixels.
    #[serde(skip_serializing)]
    pub icon: Option<Rgba8Image>,
}

pub fn verify(path: &std::path::Path, events: &mut dyn Events, cancel: &Cancel) -> Result<VerifiedRom, Error> {
    let mut last = 0u64;
    let mut progress = |done: u64, total: u64| {
        if done - last >= total / 50 || done == total {
            last = done;
            events.emit(Event { game: None, stage: Stage::VerifyRom, done, total: Some(total), note: String::new() });
        }
        !cancel.is_cancelled()
    };
    Ok(johjoh_rom::inspect(path, &mut progress)?)
}

pub fn describe(rom: &VerifiedRom) -> Result<Inspection, Error> {
    let mut f = rom.open()?;
    let fs_ = nitrofs::parse(&mut f, &rom.header, rom.length, rom.profile.nitrofs)?;
    let s = fs_.summary();
    let (banner_version, titles, banner_error, icon) = match NdsBanner::read_from_rom(rom) {
        Ok(b) => {
            let icon = Some(b.icon_rgba());
            let titles = b
                .titles
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    t.as_ref().map(|t| {
                        let n = normalize_title(t);
                        LocalizedTitle { language: DS_LANGUAGES[i], title: n.title, publisher_line: n.publisher_line }
                    })
                })
                .collect();
            (Some(b.version), titles, None, icon)
        }
        Err(e) => (None, Vec::new(), Some(e.to_string()), None),
    };
    let members = johjoh_art::scene::inventory(rom).ok().map(|m| m.len());
    Ok(Inspection {
        game: rom.game,
        rom: rom.identity.label,
        revision: rom.identity.revision,
        sha1: rom.sha1_hex(),
        size: rom.length,
        header_title: rom.header.title(),
        game_code: rom.header.game_code(),
        maker_code: rom.header.maker_code(),
        banner_version,
        titles,
        banner_error,
        pak_files: s.files,
        pak_overlays: s.overlays,
        pak_bytes: s.bytes,
        pak_build_id: rom.profile.pak_build_id,
        title_archive_members: members,
        publisher: rom.profile.original_publisher,
        icon,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inspection(icon: Option<Rgba8Image>) -> Inspection {
        Inspection {
            game: Game::HeartGold,
            rom: "test",
            revision: 0,
            sha1: "00".into(),
            size: 0,
            header_title: "test".into(),
            game_code: None,
            maker_code: "00".to_string(),
            banner_version: Some(1),
            titles: Vec::new(),
            banner_error: None,
            pak_files: 0,
            pak_overlays: 0,
            pak_bytes: 0,
            pak_build_id: "test",
            title_archive_members: None,
            publisher: "test",
            icon,
        }
    }

    #[test]
    fn icon_is_never_serialized() {
        let mut image = Rgba8Image::new(32, 32);
        image.put(0, 0, [1, 2, 3, 4]);
        let json = serde_json::to_string(&inspection(Some(image))).unwrap();
        assert!(!json.contains("icon"), "{json}");
        assert!(!json.contains("\"pixels\""), "{json}");
        assert!(serde_json::to_string(&inspection(None)).is_ok());
    }
}
