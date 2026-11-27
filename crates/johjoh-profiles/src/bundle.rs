//! The bundle manifest: every executable, forwarder and artwork johjoh ships,
//! with its SHA-256 and provenance (docs/08, docs/11).
//!
//! Nothing is used unless its bytes match the recorded hash. Hashes are of
//! real staged inputs (tools/stage-bundle.ps1), never invented.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::Game;

pub const MANIFEST_RELATIVE: &str = "manifests/bundle.toml";

#[derive(Debug, thiserror::Error)]
pub enum BundleError {
    #[error("cannot read the bundle manifest {path}: {source}")]
    Read { path: PathBuf, source: std::io::Error },
    #[error("the bundle manifest is invalid: {0}")]
    Parse(String),
    #[error("bundle manifest version {0} is not supported (expected 1)")]
    Version(u32),
    #[error("the bundle has no {what} for {platform}")]
    MissingTool { what: &'static str, platform: String },
    #[error("the bundle has no {what} for {game}")]
    MissingGame { what: &'static str, game: &'static str },
    #[error("bundled file {file} is missing ({source})")]
    MissingFile { file: String, source: std::io::Error },
    #[error("bundled file {file} has SHA-256 {actual}, but the manifest records {expected}; the installation is damaged or was modified")]
    HashMismatch { file: String, expected: String, actual: String },
    #[error("bundled path {0:?} is not a safe relative path")]
    UnsafePath(String),
}

#[derive(Clone, Debug, Deserialize)]
pub struct FileRef {
    pub file: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ToolRef {
    pub file: String,
    pub sha256: String,
    pub version: String,
    pub source: String,
    pub commit: String,
    pub license: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PlatformTools {
    pub makerom: ToolRef,
    pub bannertool: ToolRef,
    /// Runtime libraries the prebuilt tools load (placed next to them).
    #[serde(default)]
    pub support: Vec<FileRef>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GameBundle {
    /// Version/commit of the bundled *forwarder template*, not of the
    /// downloadable runtime (which is always fetched fresh from GitHub).
    pub forwarder_version: String,
    pub forwarder_source_commit: String,
    pub forwarder_elf: FileRef,
    pub forwarder_rsf: FileRef,
    /// CIA version (major, minor, micro) of the packaged forwarder release.
    pub cia_version: [u8; 3],
}

#[derive(Clone, Debug, Deserialize)]
pub struct BannerAudio {
    pub silence_wav: FileRef,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BundleManifest {
    pub manifest_version: u32,
    pub packager_release: String,
    /// Per-platform tools. Each platform's tool stager writes its own
    /// fragment, `native/<platform>/tools.toml`, which is merged in here, so
    /// staging Windows and Linux tools never rewrites the other's hashes.
    #[serde(default)]
    pub tools: BTreeMap<String, PlatformTools>,
    pub games: BTreeMap<String, GameBundle>,
    pub banner: BannerAudio,
}

/// A loaded manifest anchored at the bundle root directory.
#[derive(Clone, Debug)]
pub struct Bundle {
    pub root: PathBuf,
    pub manifest: BundleManifest,
}

/// Where a platform's tool fragment lives inside the bundle.
pub fn tools_fragment_relative(platform: &str) -> String {
    format!("native/{platform}/tools.toml")
}

/// The platform key used under `[tools.*]`.
pub fn host_platform() -> String {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "macos") {
        // Seam only: no macOS tools are bundled or tested.
        "macos"
    } else {
        "unknown"
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

impl Bundle {
    /// Load `manifests/bundle.toml` and the host platform's tool fragment
    /// from a bundle directory.
    pub fn load(root: &Path) -> Result<Bundle, BundleError> {
        let path = root.join(MANIFEST_RELATIVE);
        let text = std::fs::read_to_string(&path).map_err(|source| BundleError::Read { path, source })?;
        let platform = host_platform();
        let fragment_path = root.join(tools_fragment_relative(&platform));
        let fragment = match std::fs::read_to_string(&fragment_path) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(source) => return Err(BundleError::Read { path: fragment_path, source }),
        };
        Self::from_texts(root, &text, fragment.as_deref().map(|f| (platform.as_str(), f)))
    }

    /// Build a bundle from manifest text held elsewhere (for example compiled
    /// into the binary), anchored at `root` where the files live. Hashes are
    /// then checked against this text, not against anything on disk.
    pub fn from_texts(root: &Path, manifest: &str, tools: Option<(&str, &str)>) -> Result<Bundle, BundleError> {
        let mut manifest: BundleManifest = toml::from_str(manifest).map_err(|e| BundleError::Parse(e.to_string()))?;
        if manifest.manifest_version != 1 {
            return Err(BundleError::Version(manifest.manifest_version));
        }
        if let Some((platform, text)) = tools {
            let t: PlatformTools =
                toml::from_str(text).map_err(|e| BundleError::Parse(format!("{}: {e}", tools_fragment_relative(platform))))?;
            manifest.tools.insert(platform.to_string(), t);
        }
        Ok(Bundle { root: root.to_path_buf(), manifest })
    }

    pub fn tools(&self) -> Result<&PlatformTools, BundleError> {
        let platform = host_platform();
        self.manifest
            .tools
            .get(&platform)
            .ok_or(BundleError::MissingTool { what: "makerom/bannertool", platform })
    }

    pub fn game(&self, game: Game) -> Result<&GameBundle, BundleError> {
        self.manifest
            .games
            .get(game.key())
            .ok_or(BundleError::MissingGame { what: "forwarder/3DSX release", game: game.key() })
    }

    /// Resolve a manifest path under the root and verify its SHA-256.
    pub fn verified(&self, file: &str, sha256: &str) -> Result<PathBuf, BundleError> {
        let path = self.resolve(file)?;
        let actual = sha256_file(&path).map_err(|source| BundleError::MissingFile { file: file.into(), source })?;
        if !actual.eq_ignore_ascii_case(sha256) {
            return Err(BundleError::HashMismatch { file: file.into(), expected: sha256.into(), actual });
        }
        Ok(path)
    }

    pub fn verified_ref(&self, r: &FileRef) -> Result<PathBuf, BundleError> {
        self.verified(&r.file, &r.sha256)
    }

    pub fn resolve(&self, file: &str) -> Result<PathBuf, BundleError> {
        let ok = !file.is_empty()
            && !file.starts_with('/')
            && !file.contains('\\')
            && !file.contains(':')
            && file.split('/').all(|p| !p.is_empty() && p != "." && p != "..");
        if !ok {
            return Err(BundleError::UnsafePath(file.into()));
        }
        Ok(self.root.join(file))
    }
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}
