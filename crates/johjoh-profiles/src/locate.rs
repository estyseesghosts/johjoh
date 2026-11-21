//! Finding the bundled resources without relying on the working directory.
//!
//! Order: `JOHJOH_RESOURCES`, a `resources/` folder next to the program, the
//! bundle compiled into the program (release builds), then the cargo dev
//! checkout's `bundled/`.

use std::path::PathBuf;

use crate::bundle::{Bundle, BundleError, MANIFEST_RELATIVE};

/// Environment override for developers and tests.
pub const RESOURCES_ENV: &str = "JOHJOH_RESOURCES";

/// Environment override for johjoh's per-user cache (releases, unpacked
/// bundle). Mainly for tests and portable installs.
pub const CACHE_ENV: &str = "JOHJOH_CACHE";

/// johjoh's per-user cache root (`%LOCALAPPDATA%\johjoh` or
/// `$XDG_CACHE_HOME/johjoh`, falling back to `~/.cache/johjoh`).
pub fn cache_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(CACHE_ENV) {
        let p = PathBuf::from(dir);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    }?;
    Some(base.join("johjoh"))
}

/// On-disk resource roots before the embedded bundle, in priority order.
fn installed_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = std::env::var_os(RESOURCES_ENV) {
        out.push(PathBuf::from(dir));
    }
    if let Some(dir) = exe_dir() {
        // Portable / installed layout: <app>/resources/manifests/bundle.toml
        out.push(dir.join("resources"));
        // macOS seam: <App>.app/Contents/MacOS/<exe> -> Contents/Resources.
        // Not built or tested; kept so the lookup has an obvious home.
        if cfg!(target_os = "macos") {
            out.push(dir.join("../Resources"));
        }
    }
    out
}

/// Cargo dev layouts: <ws>/target/<profile>/<exe>,
/// <ws>/target/<triple>/<profile>/<exe>, and test binaries in
/// <ws>/target/<profile>/deps/<exe>.
fn dev_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = exe_dir() {
        for up in [2usize, 3] {
            if let Some(ws) = dir.ancestors().nth(up) {
                out.push(ws.join("bundled"));
            }
        }
    }
    out
}

fn exe_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    exe.parent().map(|p| p.to_path_buf())
}

/// Every on-disk candidate, for diagnostics.
pub fn candidates() -> Vec<PathBuf> {
    let mut c = installed_candidates();
    c.extend(dev_candidates());
    c
}

/// The first on-disk candidate containing a bundle manifest.
pub fn find_resources() -> Option<PathBuf> {
    candidates().into_iter().find(|c| c.join(MANIFEST_RELATIVE).is_file())
}

fn has_manifest(p: &std::path::Path) -> bool {
    p.join(MANIFEST_RELATIVE).is_file()
}

/// Open the bundle johjoh should use. `Ok(None)` means none was found.
pub fn open_bundle() -> Result<Option<Bundle>, BundleError> {
    if let Some(root) = installed_candidates().into_iter().find(|c| has_manifest(c)) {
        return Bundle::load(&root).map(Some);
    }
    #[cfg(feature = "embedded")]
    {
        return crate::embedded::bundle().map(Some);
    }
    #[allow(unreachable_code)]
    match dev_candidates().into_iter().find(|c| has_manifest(c)) {
        Some(root) => Bundle::load(&root).map(Some),
        None => Ok(None),
    }
}
