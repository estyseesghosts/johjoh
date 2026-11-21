//! With the `embedded` feature, compile the staged bundle into the binary so a
//! release is one self-contained executable (docs/08).
//!
//! Only the target platform's tools are embedded. Every file is checked
//! against the manifest hash here, at build time, so a stale or tampered
//! `bundled/` fails the build instead of shipping.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=JOHJOH_BUNDLE_DIR");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("embedded_bundle.rs");
    if std::env::var_os("CARGO_FEATURE_EMBEDDED").is_none() {
        return;
    }
    let root = match std::env::var_os("JOHJOH_BUNDLE_DIR") {
        Some(d) => PathBuf::from(d),
        None => Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../bundled"),
    };
    let root = root.canonicalize().unwrap_or_else(|e| fail(&format!("bundle directory {}: {e}", root.display())));
    let os = match std::env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "windows" => "windows",
        "linux" => "linux",
        "macos" => "macos",
        other => fail(&format!("no bundle platform for target OS {other}")),
    };
    let platform = format!("{os}-{}", std::env::var("CARGO_CFG_TARGET_ARCH").unwrap());

    let manifest_rel = "manifests/bundle.toml".to_string();
    let fragment_rel = format!("native/{platform}/tools.toml");
    let manifest_text = read_text(&root, &manifest_rel);
    let fragment_text = read_text(&root, &fragment_rel);

    // Every { file, sha256 } pair in the manifest and the platform fragment.
    let mut refs: Vec<(String, String)> = Vec::new();
    for text in [&manifest_text, &fragment_text] {
        let v: toml::Value = toml::from_str(text).unwrap_or_else(|e| fail(&format!("invalid bundle TOML: {e}")));
        collect(&v, &mut refs);
    }
    refs.sort();
    refs.dedup();

    let mut entries: Vec<(String, String, PathBuf)> = Vec::new();
    for (rel, expected) in refs {
        let path = safe_join(&root, &rel);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| fail(&format!("{rel}: {e}; run the stage script first")));
        let actual = hex::encode(Sha256::digest(&bytes));
        if !actual.eq_ignore_ascii_case(&expected) {
            fail(&format!("{rel} has SHA-256 {actual} but the manifest records {expected}; re-run the stage script"));
        }
        entries.push((rel, actual, path));
    }
    // Licence texts ride along (not hash-listed; informational).
    if let Ok(dir) = std::fs::read_dir(root.join("licenses")) {
        let mut names: Vec<_> = dir.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        for n in names {
            let rel = format!("licenses/{n}");
            let path = safe_join(&root, &rel);
            let bytes = std::fs::read(&path).unwrap();
            entries.push((rel, hex::encode(Sha256::digest(&bytes)), path));
        }
    }
    for (rel, text) in [(&manifest_rel, &manifest_text), (&fragment_rel, &fragment_text)] {
        entries.push((rel.clone(), hex::encode(Sha256::digest(text.as_bytes())), safe_join(&root, rel)));
    }

    // The extraction directory is keyed by everything embedded, so two
    // different johjoh builds never share (or fight over) one cache folder.
    let mut id = Sha256::new();
    for (rel, sha, _) in &entries {
        id.update(rel.as_bytes());
        id.update([0]);
        id.update(sha.as_bytes());
        id.update([0]);
    }
    let id = hex::encode(id.finalize());

    let mut src = String::new();
    writeln!(src, "pub const PLATFORM: &str = {platform:?};").unwrap();
    writeln!(src, "pub const BUNDLE_ID: &str = {:?};", &id[..16]).unwrap();
    writeln!(src, "pub const MANIFEST: &str = include_str!({:?});", path_str(&safe_join(&root, &manifest_rel))).unwrap();
    writeln!(src, "pub const TOOLS: &str = include_str!({:?});", path_str(&safe_join(&root, &fragment_rel))).unwrap();
    writeln!(src, "pub static FILES: &[EmbeddedFile] = &[").unwrap();
    for (rel, sha, path) in &entries {
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(
            src,
            "    EmbeddedFile {{ path: {rel:?}, sha256: {sha:?}, bytes: include_bytes!({:?}) }},",
            path_str(path)
        )
        .unwrap();
    }
    writeln!(src, "];").unwrap();
    std::fs::write(&out, src).unwrap();
}

fn collect(v: &toml::Value, out: &mut Vec<(String, String)>) {
    match v {
        toml::Value::Table(t) => {
            if let (Some(toml::Value::String(f)), Some(toml::Value::String(h))) = (t.get("file"), t.get("sha256")) {
                out.push((f.clone(), h.clone()));
            }
            for (_, child) in t {
                collect(child, out);
            }
        }
        toml::Value::Array(a) => a.iter().for_each(|c| collect(c, out)),
        _ => {}
    }
}

fn read_text(root: &Path, rel: &str) -> String {
    let p = safe_join(root, rel);
    println!("cargo:rerun-if-changed={}", p.display());
    std::fs::read_to_string(&p).unwrap_or_else(|e| fail(&format!("{}: {e}; run the stage script first", p.display())))
}

fn safe_join(root: &Path, rel: &str) -> PathBuf {
    let ok = !rel.is_empty()
        && !rel.starts_with('/')
        && !rel.contains('\\')
        && !rel.contains(':')
        && rel.split('/').all(|p| !p.is_empty() && p != "." && p != "..");
    if !ok {
        fail(&format!("unsafe bundle path {rel:?}"));
    }
    rel.split('/').fold(root.to_path_buf(), |p, c| p.join(c))
}

/// `include_bytes!` wants a plain path; strip Windows' verbatim prefix.
fn path_str(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or(s)
}

fn fail(msg: &str) -> ! {
    eprintln!("johjoh embedded bundle: {msg}");
    panic!("johjoh embedded bundle: {msg}");
}
