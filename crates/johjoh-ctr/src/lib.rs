//! 3DS packaging for forwarder CIAs (docs/08). Forwarders only: the CIA
//! carries the Luma `hb:ldr` launcher plus HOME Menu metadata, never game data.

// Rust 1.98 added this lint after the SMDH writer was validated against
// bannertool; keep the original chunking for byte-exact behavior.
#![allow(clippy::chunks_exact_to_as_chunks)]

pub mod cia;
pub mod inspect;
pub mod smdh;
pub mod tools;

#[derive(Debug, thiserror::Error)]
pub enum CtrError {
    #[error("{0}")]
    Bundle(#[from] johjoh_profiles::bundle::BundleError),
    #[error("{0}")]
    Art(#[from] johjoh_art::ArtError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{tool} failed ({status}): {detail}")]
    Tool { tool: &'static str, status: String, detail: String },
    #[error("{tool} did not finish within {secs} s and was stopped")]
    Timeout { tool: &'static str, secs: u64 },
    #[error("cancelled")]
    Cancelled,
    #[error("SMDH: {0}")]
    Smdh(String),
    #[error("the built CIA failed inspection: {0}")]
    Inspect(String),
}
