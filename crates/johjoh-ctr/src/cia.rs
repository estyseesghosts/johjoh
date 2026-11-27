//! Forwarder CIA assembly with the bundled tools, mirroring the ports'
//! recipes (kohjoh tools/forwarder/Makefile, sinjoh tools/forwarder/build.ps1):
//!
//! ```text
//! bannertool makebanner -i banner.png -a silence.wav -o banner.bnr
//!     (or -ci banner.cgfx: an animated 3D banner, docs/19)
//! makerom -f cia -o out.cia -target t -exefslogo -rsf forwarder.rsf
//!         -elf forwarder.elf -banner banner.bnr -icon icon.smdh
//!         -major M -minor N -micro P
//! ```
//!
//! The SMDH is written natively (smdh.rs) instead of `bannertool makesmdh`;
//! its icon and titles come from the verified ROM banner.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use johjoh_art::Rgba8Image;

use crate::tools::{run, Tools, DEFAULT_TIMEOUT};
use crate::CtrError;

pub struct ForwarderInputs<'a> {
    pub elf: &'a Path,
    pub rsf: &'a Path,
    pub silence_wav: &'a Path,
    /// Exactly 256x128.
    pub banner: &'a Rgba8Image,
    /// An animated 3D banner (CGFX); when present it is the banner and
    /// `banner` is not used.
    pub banner_cgfx: Option<&'a [u8]>,
    pub smdh: &'a [u8],
    pub version: [u8; 3],
}

pub struct BuiltCia {
    pub path: PathBuf,
    pub banner_bnr: Vec<u8>,
}

fn os(s: &str) -> OsString {
    OsString::from(s)
}

/// Build a forwarder CIA inside `work` (a private, empty directory). Inputs
/// are copied in under fixed ASCII names and the tools get relative paths,
/// so user paths with spaces or non-ASCII never reach them.
pub fn build(tools: &Tools, inputs: &ForwarderInputs, work: &Path, cancel: &AtomicBool) -> Result<BuiltCia, CtrError> {
    if (inputs.banner.width, inputs.banner.height) != (256, 128) {
        return Err(CtrError::Inspect(format!(
            "the banner image is {}x{}, not 256x128",
            inputs.banner.width, inputs.banner.height
        )));
    }
    std::fs::copy(inputs.elf, work.join("forwarder.elf"))?;
    std::fs::copy(inputs.rsf, work.join("forwarder.rsf"))?;
    std::fs::copy(inputs.silence_wav, work.join("silence.wav"))?;
    std::fs::write(work.join("icon.smdh"), inputs.smdh)?;
    let image: [&str; 2] = match inputs.banner_cgfx {
        Some(cgfx) => {
            std::fs::write(work.join("banner.cgfx"), cgfx)?;
            ["-ci", "banner.cgfx"]
        }
        None => {
            inputs.banner.save_png(&work.join("banner.png"))?;
            ["-i", "banner.png"]
        }
    };

    let args: Vec<OsString> = ["makebanner", image[0], image[1], "-a", "silence.wav", "-o", "banner.bnr"].map(os).to_vec();
    run(&tools.bannertool, &args, work, DEFAULT_TIMEOUT, cancel)?;
    let banner_bnr = std::fs::read(work.join("banner.bnr")).map_err(|e| CtrError::Tool {
        tool: "bannertool",
        status: "no output".into(),
        detail: e.to_string(),
    })?;

    let [major, minor, micro] = inputs.version.map(|v| v.to_string());
    let mut args: Vec<OsString> = [
        "-f", "cia", "-o", "out.cia", "-target", "t", "-exefslogo", "-rsf", "forwarder.rsf", "-elf", "forwarder.elf",
        "-banner", "banner.bnr", "-icon", "icon.smdh",
    ]
    .map(os)
    .to_vec();
    for (flag, v) in [("-major", major), ("-minor", minor), ("-micro", micro)] {
        args.push(os(flag));
        args.push(OsString::from(v));
    }
    run(&tools.makerom, &args, work, DEFAULT_TIMEOUT, cancel)?;
    let path = work.join("out.cia");
    if !path.is_file() {
        return Err(CtrError::Tool { tool: "makerom", status: "exit 0".into(), detail: "no CIA was written".into() });
    }
    Ok(BuiltCia { path, banner_bnr })
}
