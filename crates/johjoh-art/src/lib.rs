//! Artwork derived from the user's ROM, plus the project's own images.
//!
//! Nothing here embeds or ships Nintendo assets; decoders take ROM bytes.

// These lints were introduced or expanded in Rust 1.98 after the ROM-derived
// renderers were measured against reference captures. The existing loops,
// tuples and pixel chunking are part of that verified behavior.
#![allow(
    clippy::chunks_exact_to_as_chunks,
    clippy::manual_is_multiple_of,
    clippy::manual_range_patterns,
    clippy::needless_range_loop,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::unnecessary_lazy_evaluations,
    clippy::unnecessary_unwrap
)]

pub mod banner3d;
pub mod bg;
pub mod cgfx;
pub mod compose;
pub mod draw;
pub mod g3d;
pub mod image;
pub mod nds_banner;
pub mod nitro;
pub mod recipe;
pub mod scene;

pub use image::Rgba8Image;

#[derive(Debug, thiserror::Error)]
pub enum ArtError {
    #[error("{0}")]
    Rom(#[from] johjoh_rom::RomError),
    #[error("the ROM's icon/title banner is invalid: {0}")]
    Banner(String),
    #[error("image error: {0}")]
    Image(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    TitleScene(String),
    #[error("a title-archive resource could not be decoded: {0}")]
    Decode(String),
}
