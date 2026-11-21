//! Supported editions and their fixed contracts (docs/01, docs/03).
//!
//! Everything in [`GameProfile`] is a compatibility contract with an already
//! released port: title identity, SD paths and the PAK build ID the program
//! checks at boot. None of it may change to make packaging easier.

pub mod bundle;
#[cfg(feature = "embedded")]
pub mod embedded;
pub mod locate;

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Game {
    HeartGold,
    SoulSilver,
    Platinum,
}

impl Game {
    pub const ALL: [Game; 3] = [Game::HeartGold, Game::SoulSilver, Game::Platinum];

    pub fn profile(self) -> &'static GameProfile {
        match self {
            Game::HeartGold => &HEARTGOLD,
            Game::SoulSilver => &SOULSILVER,
            Game::Platinum => &PLATINUM,
        }
    }

    /// Stable lowercase key used on the CLI, in manifests and file names.
    pub fn key(self) -> &'static str {
        self.profile().key
    }

    pub fn from_key(key: &str) -> Option<Game> {
        let key = key.to_ascii_lowercase();
        Game::ALL.into_iter().find(|g| {
            g.key() == key
                || matches!((g, key.as_str()), (Game::HeartGold, "hg") | (Game::SoulSilver, "ss") | (Game::Platinum, "pt"))
        })
    }
}

impl fmt::Display for Game {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.profile().display)
    }
}

/// Which port ships the edition. Decides NitroFS naming policy and paths.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Port {
    Kohjoh,
    Sinjoh,
}

impl Port {
    pub fn display(self) -> &'static str {
        match self {
            Port::Kohjoh => "Kohjoh",
            Port::Sinjoh => "Sinjoh",
        }
    }

    /// GitHub repository that publishes this port's stable releases.
    pub fn repo(self) -> &'static str {
        match self {
            Port::Kohjoh => "estyseesghosts/kohjoh",
            Port::Sinjoh => "estyseesghosts/sinjoh",
        }
    }

    /// Asset preparation tooling published with the port. johjoh builds game
    /// data itself, so this is only fetched on explicit request.
    pub fn tools_asset(self) -> &'static str {
        match self {
            Port::Kohjoh => "kohjoh-asset-tools.zip",
            Port::Sinjoh => "sinjoh-asset-tools.zip",
        }
    }
}

/// How FAT entries become PAK records (docs/03). The two Python oracles
/// differ and the shipped programs were built against each one's output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NitroFsPolicy {
    /// Kohjoh: every FAT entry. Unnamed ARM9 overlays become
    /// `overlay/overlay_NNNN.bin`, other unnamed entries
    /// `unnamed/file_NNNN.bin`.
    AllFatEntries,
    /// Sinjoh: only files named by the FNT; overlays are not packed.
    FntNamedOnly,
}

/// Header checks run before hashing, so a wrong file gets a useful message.
#[derive(Clone, Copy, Debug)]
pub struct HeaderExpectation {
    pub game_code: &'static str,
    /// Header +0x14: log2(cartridge size) - 17.
    pub device_size: u8,
    /// Exact file length a clean dump has.
    pub file_size: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct RomIdentity {
    pub sha1_hex: &'static str,
    pub label: &'static str,
    pub revision: u8,
}

#[derive(Debug)]
pub struct GameProfile {
    pub game: Game,
    pub key: &'static str,
    pub display: &'static str,
    pub port: Port,
    pub roms: &'static [RomIdentity],
    /// Strict pre-hash header checks. `None` where the oracle only checks
    /// the hash (Sinjoh); the hash allowlist remains authoritative.
    pub header: Option<HeaderExpectation>,
    pub nitrofs: NitroFsPolicy,
    pub pak_build_id: &'static str,
    /// Edition name used for `<edition>.pak` / `<edition>.manifest.json`.
    pub pak_stem: &'static str,
    /// SD directory (relative to SD root) holding the PAK.
    pub sd_data_dir: &'static str,
    /// `.3dsx` file name in `sdmc:/3ds/`; also the forwarder target.
    pub app_3dsx_name: &'static str,
    pub cia_name: &'static str,
    pub unique_id: u32,
    pub product_code: &'static str,
    /// Programmer-art SMDH strings, exactly as the ports' recipes pass them.
    pub generic_short_title: &'static str,
    pub generic_long_title: &'static str,
    pub generic_publisher: &'static str,
    /// Publisher shown for original-art SMDH of the verified US ROMs (docs/04).
    pub original_publisher: &'static str,
}

impl GameProfile {
    pub fn forwarder_target(&self) -> String {
        format!("/3ds/{}", self.app_3dsx_name)
    }

    /// GitHub repository that publishes this edition's port.
    pub fn release_repo(&self) -> &'static str {
        self.port.repo()
    }

    /// Exact asset name of the `.3dsx` in the port's release.
    pub fn release_app_asset(&self) -> &'static str {
        self.app_3dsx_name
    }

    /// Asset preparation tooling archive published with the port.
    pub fn release_tools_asset(&self) -> &'static str {
        self.port.tools_asset()
    }

    /// 64-bit application title ID makerom derives from category
    /// Application + UniqueId (0x00040000_00UUUUU00). Checked against the
    /// built CIA by the inspector, never assumed blindly.
    pub fn title_id(&self) -> u64 {
        0x0004_0000_0000_0000 | ((self.unique_id as u64) << 8)
    }

    pub fn identify(&self, sha1_hex: &str) -> Option<&'static RomIdentity> {
        self.roms.iter().find(|r| r.sha1_hex.eq_ignore_ascii_case(sha1_hex))
    }
}

const HGSS_SIZE: u64 = 1 << 27;

pub static HEARTGOLD: GameProfile = GameProfile {
    game: Game::HeartGold,
    key: "heartgold",
    display: "Pokémon HeartGold",
    port: Port::Kohjoh,
    roms: &[RomIdentity {
        sha1_hex: "4fcded0e2713dc03929845de631d0932ea2b5a37",
        label: "Pokémon HeartGold (USA)",
        revision: 0,
    }],
    header: Some(HeaderExpectation { game_code: "IPKE", device_size: 0x0A, file_size: HGSS_SIZE }),
    nitrofs: NitroFsPolicy::AllFatEntries,
    pak_build_id: "heartgold-nitrofs-1",
    pak_stem: "heartgold",
    sd_data_dir: "3ds/kohjoh/data",
    app_3dsx_name: "kohjoh-gold.3dsx",
    cia_name: "kohjoh-gold.cia",
    unique_id: 0xD7101,
    product_code: "CTR-H-KJGH",
    generic_short_title: "kohjoh gold",
    generic_long_title: "kohjoh gold",
    generic_publisher: "kohjoh",
    original_publisher: "Nintendo",
};

pub static SOULSILVER: GameProfile = GameProfile {
    game: Game::SoulSilver,
    key: "soulsilver",
    display: "Pokémon SoulSilver",
    port: Port::Kohjoh,
    roms: &[RomIdentity {
        sha1_hex: "f8dc38ea20c17541a43b58c5e6d18c1732c7e582",
        label: "Pokémon SoulSilver (USA)",
        revision: 0,
    }],
    header: Some(HeaderExpectation { game_code: "IPGE", device_size: 0x0A, file_size: HGSS_SIZE }),
    nitrofs: NitroFsPolicy::AllFatEntries,
    pak_build_id: "soulsilver-nitrofs-1",
    pak_stem: "soulsilver",
    sd_data_dir: "3ds/kohjoh/data",
    app_3dsx_name: "kohjoh-silver.3dsx",
    cia_name: "kohjoh-silver.cia",
    unique_id: 0xD7102,
    product_code: "CTR-H-KJSH",
    generic_short_title: "kohjoh silver",
    generic_long_title: "kohjoh silver",
    generic_publisher: "kohjoh",
    original_publisher: "Nintendo",
};

pub static PLATINUM: GameProfile = GameProfile {
    game: Game::Platinum,
    key: "platinum",
    display: "Pokémon Platinum",
    port: Port::Sinjoh,
    roms: &[
        RomIdentity {
            sha1_hex: "0862ec35b24de5c7e2dcb88c9eea0873110d755c",
            label: "Pokémon Platinum (USA) Rev 1",
            revision: 1,
        },
        RomIdentity {
            sha1_hex: "ce81046eda7d232513069519cb2085349896dec7",
            label: "Pokémon Platinum (USA) Rev 0",
            revision: 0,
        },
    ],
    header: None,
    nitrofs: NitroFsPolicy::FntNamedOnly,
    pak_build_id: "platinum-nitrofs-1",
    pak_stem: "platinum",
    sd_data_dir: "3ds/sinjoh/data",
    app_3dsx_name: "sinjoh-platinum.3dsx",
    cia_name: "sinjoh-platinum.cia",
    unique_id: 0xD7103,
    product_code: "CTR-H-SNJH",
    generic_short_title: "Sinjoh Platinum",
    generic_long_title: "Sinjoh Platinum",
    generic_publisher: "sinjoh",
    original_publisher: "Nintendo",
};

/// Find the profile + identity for a ROM digest.
pub fn identify_sha1(sha1_hex: &str) -> Option<(&'static GameProfile, &'static RomIdentity)> {
    Game::ALL
        .iter()
        .map(|g| g.profile())
        .find_map(|p| p.identify(sha1_hex).map(|r| (p, r)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_are_distinct() {
        let mut ids: Vec<u32> = Game::ALL.iter().map(|g| g.profile().unique_id).collect();
        ids.dedup();
        assert_eq!(ids.len(), 3);
        assert_eq!(HEARTGOLD.title_id(), 0x0004_0000_0D71_0100);
    }

    #[test]
    fn lookup() {
        assert_eq!(identify_sha1("CE81046EDA7D232513069519CB2085349896DEC7").unwrap().0.game, Game::Platinum);
        assert_eq!(Game::from_key("SS"), Some(Game::SoulSilver));
        assert!(identify_sha1("00").is_none());
    }
}
