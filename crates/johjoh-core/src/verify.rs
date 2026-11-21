//! `johjoh verify <dir>`: re-check a package against its johjoh-build.json,
//! read-only.

use std::fs::File;
use std::path::Path;

use johjoh_profiles::bundle::sha256_file;
use johjoh_profiles::Game;

use crate::build::BUILD_JSON;
use crate::{Error, ErrorKind};

#[derive(Clone, Debug, serde::Serialize)]
pub struct Check {
    pub path: String,
    pub ok: bool,
    pub detail: String,
}

pub fn verify_package(root: &Path) -> Result<Vec<Check>, Error> {
    let record = root.join(BUILD_JSON);
    let text = std::fs::read_to_string(&record)
        .map_err(|e| Error::new(ErrorKind::Verification, format!("cannot read {}: {e}", record.display())))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| Error::new(ErrorKind::Verification, format!("{BUILD_JSON} is invalid: {e}")))?;
    if v.get("johjoh_build").is_none() {
        return Err(Error::new(ErrorKind::Verification, format!("{BUILD_JSON} was not written by johjoh")));
    }
    let mut checks = Vec::new();
    let games = v.get("games").and_then(|g| g.as_object()).cloned().unwrap_or_default();
    for (key, g) in games {
        let game = Game::from_key(&key);
        let outs = g.get("outputs").and_then(|o| o.as_object()).cloned().unwrap_or_default();
        for (rel, info) in outs {
            if rel.split('/').any(|c| c.is_empty() || c == "." || c == "..") || rel.contains('\\') || rel.contains(':') {
                checks.push(Check { path: rel, ok: false, detail: "unsafe path in the record".into() });
                continue;
            }
            let path = rel.split('/').fold(root.to_path_buf(), |p, c| p.join(c));
            let expected = info.get("sha256").and_then(|s| s.as_str()).unwrap_or("");
            let check = match sha256_file(&path) {
                Err(e) => Check { path: rel.clone(), ok: false, detail: format!("missing: {e}") },
                Ok(h) if !h.eq_ignore_ascii_case(expected) => Check { path: rel.clone(), ok: false, detail: "changed since it was built".into() },
                Ok(_) => deep_check(&rel, &path, game),
            };
            checks.push(check);
        }
    }
    Ok(checks)
}

fn deep_check(rel: &str, path: &Path, game: Option<Game>) -> Check {
    let ok = |d: &str| Check { path: rel.into(), ok: true, detail: d.into() };
    let bad = |d: String| Check { path: rel.into(), ok: false, detail: d };
    if rel.ends_with(".pak") {
        let r = File::open(path).map_err(|e| e.to_string()).and_then(|mut f| {
            let len = f.metadata().map_err(|e| e.to_string())?.len();
            johjoh_pak::read_verify(&mut f, len).map_err(|e| e.to_string())
        });
        return match (r, game) {
            (Ok((h, _)), Some(g)) if h.build_id == g.profile().pak_build_id => ok("pack structure and build ID ok"),
            (Ok((h, _)), _) => bad(format!("unexpected build ID {}", h.build_id)),
            (Err(e), _) => bad(e),
        };
    }
    if rel.ends_with(".cia") {
        return match (johjoh_ctr::inspect::inspect(path), game) {
            (Ok(r), Some(g)) if r.title_id == g.profile().title_id() && r.product_code == g.profile().product_code && !r.has_romfs => {
                ok("forwarder identity ok")
            }
            (Ok(r), _) => bad(format!("unexpected identity {:016X} {}", r.title_id, r.product_code)),
            (Err(e), _) => bad(e.to_string()),
        };
    }
    ok("hash ok")
}
