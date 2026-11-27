//! The single code path both front ends use (docs/02, docs/20). No GUI or
//! terminal code here: results and progress are plain data.
//!
//! Johjoh installs one complete, verified package for one to three ROMs. The
//! only product decisions left are the ROMs and the destination.

pub mod art;
pub mod build;
pub mod inspect;
pub mod kohjoh_config;
pub mod release;
pub mod verify;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub use johjoh_profiles::{Game, GameProfile};
pub use kohjoh_config::FieldScaleChoice;
pub use release::App;

/// Inputs to one install operation (docs/20).
#[derive(Clone, Debug)]
pub struct BuildRequest {
    /// One to three verified `.nds` ROMs; every one is installed.
    pub roms: Vec<PathBuf>,
    /// The chosen SD-card root or folder. Always the SD-root tree.
    pub destination: PathBuf,
    /// Replace differing Johjoh-owned files (never saves or unrelated files).
    pub overwrite_generated: bool,
    /// Developer-only CLI diagnostic. Never exposed by the GUI.
    pub title_image: Option<PathBuf>,
    /// Show the plan and write nothing.
    pub dry_run: bool,
    /// The one user choice, captured when Install is pressed. Managed in
    /// `3ds/kohjoh/config.txt` only when a Kohjoh game is installed.
    pub field_scale: FieldScaleChoice,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    VerifyRom,
    ParseNitroFs,
    WritePak,
    VerifyPak,
    ReadBanner,
    ComposeTitle,
    WriteSmdh,
    AssembleCia,
    InspectCia,
    StageApp,
    FetchRelease,
    Commit,
    Done,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Event {
    pub game: Option<Game>,
    pub stage: Stage,
    pub done: u64,
    pub total: Option<u64>,
    pub note: String,
}

pub trait Events: Send {
    fn emit(&mut self, e: Event);
}

impl<F: FnMut(Event) + Send> Events for F {
    fn emit(&mut self, e: Event) {
        self(e)
    }
}

/// Shared cancellation flag; cheap to clone into worker threads.
#[derive(Clone, Debug, Default)]
pub struct Cancel(pub Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed)
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    pub fn flag(&self) -> &AtomicBool {
        &self.0
    }
}

/// Stable error classes; the CLI maps them to exit codes (docs/09).
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
    InvalidArguments,
    UnsupportedRom,
    MalformedRom,
    MissingBundle,
    Art,
    ExternalTool,
    DestinationConflict,
    Verification,
    Cancelled,
    Io,
    /// A port release could not be resolved, downloaded or verified.
    Release,
}

impl ErrorKind {
    pub fn exit_code(self) -> i32 {
        match self {
            ErrorKind::InvalidArguments => 2,
            ErrorKind::UnsupportedRom => 3,
            ErrorKind::MalformedRom => 4,
            ErrorKind::MissingBundle => 5,
            ErrorKind::Art => 6,
            ErrorKind::ExternalTool => 7,
            ErrorKind::DestinationConflict => 8,
            ErrorKind::Verification => 9,
            ErrorKind::Cancelled => 10,
            ErrorKind::Io => 11,
            ErrorKind::Release => 12,
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Error { kind, message: message.into() }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::new(ErrorKind::Io, e.to_string())
    }
}

impl From<johjoh_rom::RomError> for Error {
    fn from(e: johjoh_rom::RomError) -> Self {
        use johjoh_rom::RomError as R;
        let kind = match &e {
            R::Unsupported(_) => ErrorKind::UnsupportedRom,
            R::Malformed(_) => ErrorKind::MalformedRom,
            R::Cancelled => ErrorKind::Cancelled,
            R::Io { .. } | R::Read(_) => ErrorKind::Io,
        };
        Error::new(kind, e.to_string())
    }
}

impl From<johjoh_pak::PakError> for Error {
    fn from(e: johjoh_pak::PakError) -> Self {
        let kind = match &e {
            johjoh_pak::PakError::Cancelled => ErrorKind::Cancelled,
            johjoh_pak::PakError::Io(_) => ErrorKind::Io,
            johjoh_pak::PakError::Invalid(_) => ErrorKind::Verification,
        };
        Error::new(kind, e.to_string())
    }
}

impl From<johjoh_art::ArtError> for Error {
    fn from(e: johjoh_art::ArtError) -> Self {
        match e {
            johjoh_art::ArtError::Rom(r) => r.into(),
            other => Error::new(ErrorKind::Art, other.to_string()),
        }
    }
}

impl From<johjoh_ctr::CtrError> for Error {
    fn from(e: johjoh_ctr::CtrError) -> Self {
        use johjoh_ctr::CtrError as C;
        let kind = match &e {
            C::Bundle(_) => ErrorKind::MissingBundle,
            C::Art(_) => ErrorKind::Art,
            C::Io(_) => ErrorKind::Io,
            C::Tool { .. } | C::Timeout { .. } => ErrorKind::ExternalTool,
            C::Cancelled => ErrorKind::Cancelled,
            C::Smdh(_) => ErrorKind::Art,
            C::Inspect(_) => ErrorKind::Verification,
        };
        Error::new(kind, e.to_string())
    }
}

impl From<johjoh_profiles::bundle::BundleError> for Error {
    fn from(e: johjoh_profiles::bundle::BundleError) -> Self {
        Error::new(ErrorKind::MissingBundle, e.to_string())
    }
}

impl From<johjoh_release::ReleaseError> for Error {
    fn from(e: johjoh_release::ReleaseError) -> Self {
        let kind = match &e {
            johjoh_release::ReleaseError::Cancelled => ErrorKind::Cancelled,
            johjoh_release::ReleaseError::Io(_) => ErrorKind::Io,
            _ => ErrorKind::Release,
        };
        Error::new(kind, e.to_string())
    }
}

/// Load the bundle from the standard locations.
pub fn load_bundle() -> Result<johjoh_profiles::bundle::Bundle, Error> {
    johjoh_profiles::locate::open_bundle()?.ok_or_else(|| {
        Error::new(
            ErrorKind::MissingBundle,
            "johjoh's bundled resources (makerom, bannertool, forwarders) were not found next to the program; reinstall johjoh, or set JOHJOH_RESOURCES for a development checkout",
        )
    })
}
