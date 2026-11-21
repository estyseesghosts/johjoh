//! The bundle compiled into the binary (`embedded` feature).
//!
//! Tools have to exist as files to run, so the embedded files are written
//! once to a per-user cache folder keyed by the bundle's content. The trust
//! root stays inside the binary: `bundle()` parses the manifest compiled in
//! here, so editing the cached copy of `bundle.toml` changes nothing, and any
//! cached file whose bytes differ from the embedded hash is rewritten.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::bundle::{sha256_file, Bundle, BundleError};

pub struct EmbeddedFile {
    pub path: &'static str,
    pub sha256: &'static str,
    pub bytes: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/embedded_bundle.rs"));

/// The per-user cache folder for this exact bundle.
pub fn cache_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    }?;
    Some(base.join("johjoh").join(format!("bundle-{BUNDLE_ID}")))
}

/// Write (or repair) the cached copy and return the bundle, verified against
/// the embedded manifest.
pub fn bundle() -> Result<Bundle, BundleError> {
    let dir = cache_dir().ok_or_else(|| BundleError::Read {
        path: PathBuf::from("<cache>"),
        source: io::Error::new(io::ErrorKind::NotFound, "no LOCALAPPDATA / HOME to unpack bundled tools into"),
    })?;
    materialize(&dir).map_err(|source| BundleError::Read { path: dir.clone(), source })?;
    Bundle::from_texts(&dir, MANIFEST, Some((PLATFORM, TOOLS)))
}

fn materialize(dir: &Path) -> io::Result<()> {
    for f in FILES {
        let target = f.path.split('/').fold(dir.to_path_buf(), |p, c| p.join(c));
        if matches!(sha256_file(&target), Ok(h) if h == f.sha256) {
            continue;
        }
        let parent = target.parent().expect("bundle paths have a parent");
        fs::create_dir_all(parent)?;
        // Write beside the target, then rename: a crash or a second johjoh
        // process never leaves a half-written tool in place.
        let tmp = parent.join(format!(".{}.{}.tmp", target.file_name().unwrap().to_string_lossy(), std::process::id()));
        {
            let mut out = fs::File::create(&tmp)?;
            out.write_all(f.bytes)?;
            out.sync_all()?;
        }
        #[cfg(unix)]
        if f.path.starts_with("native/") {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
        }
        if let Err(e) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            // Another process may have won the race (or Windows refuses to
            // replace a running tool); that is fine if the bytes are right.
            if !matches!(sha256_file(&target), Ok(h) if h == f.sha256) {
                return Err(e);
            }
        }
    }
    Ok(())
}
