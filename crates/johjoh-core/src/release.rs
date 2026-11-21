//! Choosing the `.3dsx` johjoh stages for the SD card.
//!
//! The default stays the copy johjoh ships with: no network, no surprise.
//! `ReleasePolicy::Latest` opts into the newest stable Kohjoh/Sinjoh release,
//! downloaded once, verified against the digest the release publishes, and
//! reused from the per-user cache. A local file always wins over both.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use johjoh_profiles::bundle::{sha256_file, Bundle};
use johjoh_profiles::Game;
use johjoh_release::{Client, DigestSource, Options};

use crate::build::{check_cancel, ev, OutputKind, Plan};
use crate::{BuildRequest, Cancel, Error, ErrorKind, Event, Events, Stage};

/// Where johjoh gets each game's `.3dsx`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum ReleasePolicy {
    /// The copy johjoh ships with (default; no network).
    #[default]
    Bundled,
    /// The newest stable Kohjoh/Sinjoh release, verified and cached.
    Latest {
        /// Ignore a valid cached copy and download again.
        refresh: bool,
        /// Never make a network request; use only the cache.
        offline: bool,
    },
}

/// Provenance of one staged `.3dsx`, recorded in `johjoh-build.json`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AppOrigin {
    Bundled,
    Local,
    Latest { repo: String, tag: String, url: String, digest_source: DigestSource },
}

impl AppOrigin {
    pub fn record(&self) -> &'static str {
        match self {
            AppOrigin::Bundled => "bundled",
            AppOrigin::Local => "local",
            AppOrigin::Latest { .. } => "latest-release",
        }
    }
}

/// One resolved `.3dsx`, verified and ready to stage.
#[derive(Clone, Debug)]
pub struct App {
    pub game: Game,
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
    pub version: String,
    pub origin: AppOrigin,
    pub cached: bool,
}

/// Resolve the `.3dsx` for every game the plan stages an app for.
pub fn resolve_apps(
    req: &BuildRequest,
    plan: &Plan,
    bundle: &Bundle,
    events: &mut dyn Events,
    cancel: &Cancel,
) -> Result<BTreeMap<Game, App>, Error> {
    let mut games: Vec<Game> = plan
        .outputs
        .iter()
        .filter(|o| o.kind == OutputKind::App)
        .filter_map(|o| o.game)
        .collect();
    games.sort();
    games.dedup();
    let mut out = BTreeMap::new();
    for (i, game) in games.iter().enumerate() {
        check_cancel(cancel)?;
        ev(
            events,
            Some(*game),
            Stage::FetchRelease,
            i as u64,
            Some(games.len() as u64),
            format!("{} · {}", game, game.profile().app_3dsx_name),
        );
        out.insert(*game, resolve_app(req, *game, bundle, events, cancel)?);
    }
    Ok(out)
}

fn resolve_app(
    req: &BuildRequest,
    game: Game,
    bundle: &Bundle,
    events: &mut dyn Events,
    cancel: &Cancel,
) -> Result<App, Error> {
    if let Some(path) = req.app_3dsx_overrides.get(&game) {
        return local_app(game, path);
    }
    match req.port_release {
        ReleasePolicy::Bundled => {
            let g = bundle.game(game)?;
            let path = bundle.verified_ref(&g.app_3dsx)?;
            let size = fs::metadata(&path)?.len();
            Ok(App {
                game,
                path,
                sha256: g.app_3dsx.sha256.clone(),
                size,
                version: g.port_version.clone(),
                origin: AppOrigin::Bundled,
                cached: false,
            })
        }
        ReleasePolicy::Latest { refresh, offline } => {
            let client = Client::new()?;
            let opts = Options { refresh, offline };
            let mut last_pct = 0u64;
            let mut progress = |done: u64, total: Option<u64>| {
                if let Some(t) = total.filter(|t| *t > 0) {
                    let pct = (done * 100 / t).min(100);
                    if pct != last_pct {
                        last_pct = pct;
                        events.emit(Event {
                            game: Some(game),
                            stage: Stage::FetchRelease,
                            done,
                            total: Some(t),
                            note: String::new(),
                        });
                    }
                }
                !cancel.is_cancelled()
            };
            let fetched = client.fetch_app(game, &opts, &mut progress)?;
            let version = fetched.version().to_string();
            Ok(App {
                game,
                path: fetched.path,
                sha256: fetched.sha256,
                size: fetched.size,
                version,
                origin: AppOrigin::Latest {
                    repo: fetched.repo,
                    tag: fetched.tag,
                    url: fetched.url,
                    digest_source: fetched.digest_source,
                },
                cached: fetched.cached,
            })
        }
    }
}

fn local_app(game: Game, path: &Path) -> Result<App, Error> {
    if !path.is_file() {
        return Err(Error::new(
            ErrorKind::InvalidArguments,
            format!("the .3dsx for {game} was not found: {}", path.display()),
        ));
    }
    if !johjoh_release::is_3dsx(path)? {
        return Err(Error::new(
            ErrorKind::InvalidArguments,
            format!("{} is not a 3DSX program", path.display()),
        ));
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "local".into());
    Ok(App {
        game,
        path: path.to_path_buf(),
        sha256: sha256_file(path)?,
        size: fs::metadata(path)?.len(),
        version: format!("local ({name})"),
        origin: AppOrigin::Local,
        cached: false,
    })
}
