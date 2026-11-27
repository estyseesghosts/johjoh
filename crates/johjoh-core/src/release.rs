//! The runtime `.3dsx` is *always* the current stable release, fetched fresh.
//!
//! There is no bundled build, no local override and no offline path on the
//! install flow (docs/20). The per-user cache exists only for the standalone
//! `johjoh release fetch` diagnostic; `fetch_app` below passes `refresh: true,
//! offline: false` so every install contacts GitHub and downloads the asset,
//! verifying size, 3DSX magic and digest before the cached copy is replaced.

use std::collections::BTreeMap;

use johjoh_profiles::Game;
use johjoh_release::{Client, DigestSource, Options};

use crate::build::{check_cancel, ev, OutputKind, Plan};
use crate::{Cancel, Error, ErrorKind, Event, Events, Stage};

/// Provenance of a freshly downloaded `.3dsx`, recorded in `johjoh-build.json`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppOrigin {
    pub repo: String,
    pub tag: String,
    pub url: String,
    pub digest_source: DigestSource,
}

impl AppOrigin {
    pub fn record(&self) -> &'static str {
        "latest-release"
    }
}

/// One resolved `.3dsx`, verified and ready to stage.
#[derive(Clone, Debug)]
pub struct App {
    pub game: Game,
    pub path: std::path::PathBuf,
    pub sha256: String,
    pub size: u64,
    pub version: String,
    pub origin: AppOrigin,
}

/// Resolve the `.3dsx` for every game the plan stages an app for.
pub fn resolve_apps(
    plan: &Plan,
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
            format!("downloading the latest runtime for {}", game.profile().app_3dsx_name),
        );
        out.insert(*game, resolve_app(*game, events, cancel)?);
    }
    Ok(out)
}

fn resolve_app(game: Game, events: &mut dyn Events, cancel: &Cancel) -> Result<App, Error> {
    let client = Client::new()?;
    let opts = Options { refresh: true, offline: false };
    let mut last_pct = u64::MAX;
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
    let fetched = client.fetch_app(game, &opts, &mut progress).map_err(|e| {
        // A cancelled download is a cancellation, not a network error.
        if cancel.is_cancelled() {
            Error::new(ErrorKind::Cancelled, e.to_string())
        } else {
            e.into()
        }
    })?;
    let version = fetched.version().to_string();
    Ok(App {
        game,
        path: fetched.path,
        sha256: fetched.sha256,
        size: fetched.size,
        version,
        origin: AppOrigin {
            repo: fetched.repo,
            tag: fetched.tag,
            url: fetched.url,
            digest_source: fetched.digest_source,
        },
    })
}

/// Diagnostic: report what the release subsystem thinks is current, without
/// installing. Kept out of the appliance workflow on purpose.
pub fn describe(app: &App) -> String {
    format!(
        "{} {} from {} {} ({})",
        app.game.profile().app_3dsx_name,
        app.version,
        app.origin.repo,
        app.origin.tag,
        app.origin.digest_source.label()
    )
}
