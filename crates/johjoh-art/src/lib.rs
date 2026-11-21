//! Artwork derived from the user's ROM, plus the project's own images.
//!
//! Nothing here embeds or ships Nintendo assets; decoders take ROM bytes.

pub mod image;
pub mod nds_banner;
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
}
