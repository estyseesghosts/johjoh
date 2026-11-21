//! The 0x200-byte NDS cartridge header.

use crate::crc::crc16;
use crate::{u16le, u32le, RomError};

pub const HEADER_SIZE: usize = 0x200;

#[derive(Clone, Debug)]
pub struct NdsHeader {
    pub raw: Box<[u8; HEADER_SIZE]>,
}

#[derive(Clone, Copy, Debug)]
pub struct Table {
    pub offset: u32,
    pub size: u32,
}

impl NdsHeader {
    pub fn parse(bytes: &[u8]) -> Result<NdsHeader, RomError> {
        if bytes.len() < HEADER_SIZE {
            return Err(RomError::malformed(format!(
                "the file is {} bytes, too short for a DS cartridge header ({HEADER_SIZE} bytes); it is truncated or not a ROM",
                bytes.len()
            )));
        }
        let mut raw = Box::new([0u8; HEADER_SIZE]);
        raw.copy_from_slice(&bytes[..HEADER_SIZE]);
        Ok(NdsHeader { raw })
    }

    pub fn title(&self) -> String {
        ascii_field(&self.raw[0x00..0x0C])
    }

    /// Four-character game code (+0x0C), if printable ASCII.
    pub fn game_code(&self) -> Option<String> {
        let c = &self.raw[0x0C..0x10];
        c.iter().all(|b| b.is_ascii_alphanumeric()).then(|| String::from_utf8_lossy(c).into_owned())
    }

    pub fn maker_code(&self) -> String {
        ascii_field(&self.raw[0x10..0x12])
    }

    pub fn unit_code(&self) -> u8 {
        self.raw[0x12]
    }

    pub fn device_size(&self) -> u8 {
        self.raw[0x14]
    }

    pub fn rom_version(&self) -> u8 {
        self.raw[0x1E]
    }

    pub fn fnt(&self) -> Table {
        self.table(0x40)
    }

    pub fn fat(&self) -> Table {
        self.table(0x48)
    }

    pub fn arm9_overlays(&self) -> Table {
        self.table(0x50)
    }

    pub fn banner_offset(&self) -> u32 {
        u32le(&self.raw[..], 0x68)
    }

    pub fn stored_header_crc(&self) -> u16 {
        u16le(&self.raw[..], 0x15E)
    }

    pub fn computed_header_crc(&self) -> u16 {
        crc16(&self.raw[..0x15E])
    }

    fn table(&self, at: usize) -> Table {
        Table { offset: u32le(&self.raw[..], at), size: u32le(&self.raw[..], at + 4) }
    }
}

fn ascii_field(b: &[u8]) -> String {
    b.iter()
        .take_while(|&&c| c != 0)
        .map(|&c| if c.is_ascii_graphic() || c == b' ' { c as char } else { '?' })
        .collect()
}
