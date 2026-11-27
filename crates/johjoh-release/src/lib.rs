//! Resolving and fetching the newest stable Kohjoh/Sinjoh release.
//!
//! Selection is explicit: the edition maps to one exact asset name, and a
//! debug build or an upstream `.cia` is never substituted. Downloads stream
//! to a temporary file, are checked against the size and SHA-256 the release
//! publishes, then replace the cached copy atomically. The cache is keyed by
//! repository, tag and asset, so repeat builds and offline builds reuse the
//! same verified bytes.
//!
//! Nothing here touches a ROM, game data or a generated package. Only the
//! ports' openly distributed `.3dsx` (and, on request, their asset tooling)
//! is downloaded.

pub mod github;
pub mod http;
mod download;

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use johjoh_profiles::{locate, Game};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use github::{ReleaseAsset, ResolvedRelease};
pub use http::{Http, UreqHttp};

pub const USER_AGENT: &str = concat!("johjoh/", env!("CARGO_PKG_VERSION"));
pub const API_BASE: &str = "https://api.github.com";
/// Point the client at a mock server (tests, mirrors).
pub const API_BASE_ENV: &str = "JOHJOH_GITHUB_API";

const MAX_REDIRECTS: usize = 8;
const MAX_JSON: u64 = 2 << 20;
const MAX_SUMS: u64 = 512 << 10;

#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    #[error("cannot reach GitHub: {0}")]
    Network(String),
    #[error("GitHub has no published stable release for {repo}")]
    NoRelease { repo: String },
    #[error("GitHub's rate limit was reached for {repo}; try again after {reset}")]
    RateLimited { repo: String, reset: String },
    #[error("GitHub returned HTTP {status} for {url}")]
    Http { status: u16, url: String },
    #[error("invalid release data: {0}")]
    Parse(String),
    #[error("{repo} {tag} is a draft or prerelease, not a stable release")]
    NotStable { repo: String, tag: String },
    #[error(
        "{repo} {tag} does not publish {expected}; available assets: {available}. johjoh never substitutes a debug build or an upstream .cia"
    )]
    MissingAsset { repo: String, tag: String, expected: String, available: String },
    #[error("the release's SHA256SUMS does not list {asset}")]
    SumsMissing { asset: String },
    #[error("the download of {asset} was incomplete: expected {expected} bytes, got {actual}")]
    Incomplete { asset: String, expected: u64, actual: u64 },
    #[error("{asset} has SHA-256 {actual}, but {origin} says {expected}")]
    DigestMismatch { asset: String, expected: String, actual: String, origin: &'static str },
    #[error("{asset} is not a 3DSX program")]
    Not3dsx { asset: String },
    #[error("{asset} is not a zip archive")]
    NotZip { asset: String },
    #[error("{asset} is not in the offline cache; reconnect to download it")]
    OfflineMiss { asset: String },
    #[error("the cached copy of {asset} is damaged; reconnect to download it again")]
    CacheDamaged { asset: String },
    #[error("no per-user cache folder is available; set JOHJOH_CACHE")]
    NoCache,
    #[error("cancelled")]
    Cancelled,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Where a verified digest came from, kept with the output for troubleshooting.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DigestSource {
    /// GitHub's Releases API `digest` field.
    GitHubApi,
    /// The release's own `SHA256SUMS` asset.
    Sha256Sums,
    /// No upstream digest was published; the bytes were hashed locally.
    Computed,
}

impl DigestSource {
    pub fn label(self) -> &'static str {
        match self {
            DigestSource::GitHubApi => "GitHub's published digest",
            DigestSource::Sha256Sums => "the release's SHA256SUMS",
            DigestSource::Computed => "the bytes johjoh downloaded (no upstream digest)",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Options {
    /// Ignore a valid cached copy and download again.
    pub refresh: bool,
    /// Never make a network request; use only the cache.
    pub offline: bool,
}

/// One verified release asset on disk.
#[derive(Clone, Debug, Serialize)]
pub struct FetchedAsset {
    pub game: Game,
    pub repo: String,
    pub tag: String,
    pub asset: String,
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
    pub url: String,
    pub digest_source: DigestSource,
    /// True when a verified cache entry was reused.
    pub cached: bool,
}

impl FetchedAsset {
    pub fn version(&self) -> &str {
        self.tag.strip_prefix('v').unwrap_or(&self.tag)
    }
}

pub struct Client {
    http: Arc<dyn Http>,
    cache: PathBuf,
    api: String,
}

impl Client {
    pub fn new() -> Result<Client, ReleaseError> {
        let cache = locate::cache_root().ok_or(ReleaseError::NoCache)?;
        let api = std::env::var(API_BASE_ENV)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| API_BASE.to_string());
        Ok(Client { http: Arc::new(UreqHttp::new()), cache, api })
    }

    /// Test/embedding constructor.
    pub fn with_parts(http: Arc<dyn Http>, cache: PathBuf, api: String) -> Client {
        Client { http, cache, api }
    }

    pub fn cache_root(&self) -> &Path {
        &self.cache
    }

    pub fn api_base(&self) -> &str {
        &self.api
    }

    /// Resolve the newest stable release and its exact edition asset.
    /// Offline mode answers from the last successful fetch instead.
    pub fn resolve_latest(&self, game: Game, offline: bool) -> Result<ResolvedRelease, ReleaseError> {
        let repo = game.profile().release_repo();
        if offline {
            let index = self.read_index(repo)?;
            let asset = game.profile().release_app_asset();
            return index
                .and_then(|i| i.to_resolved(game))
                .ok_or_else(|| ReleaseError::OfflineMiss { asset: asset.to_string() });
        }
        let url = format!("{}/repos/{repo}/releases/latest", self.api.trim_end_matches('/'));
        let (status, headers, mut body) = self.get_follow(&url)?;
        match status {
            200 => {
                let bytes = read_limited(&mut body, MAX_JSON, "release metadata")?;
                github::parse_release(game, repo, &bytes)
            }
            404 => Err(ReleaseError::NoRelease { repo: repo.to_string() }),
            403 | 429 => Err(self.rate_limited(repo, &headers)),
            other => Err(ReleaseError::Http { status: other, url }),
        }
    }

    /// Download (or reuse) the edition's `.3dsx`.
    pub fn fetch_app(
        &self,
        game: Game,
        opts: &Options,
        progress: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<FetchedAsset, ReleaseError> {
        let release = self.resolve_latest(game, opts.offline)?;
        self.fetch_asset(&release, &release.app, AssetKind::ThreeDsx, opts, progress)
    }

    /// Download (or reuse) the port's asset-preparation tooling archive.
    /// johjoh's own packer does not need it; this exists for users who want
    /// the upstream scripts too.
    pub fn fetch_tools(
        &self,
        game: Game,
        opts: &Options,
        progress: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<FetchedAsset, ReleaseError> {
        let release = self.resolve_latest(game, opts.offline)?;
        let expected = game.profile().release_tools_asset();
        let asset = release
            .tools
            .as_ref()
            .ok_or_else(|| ReleaseError::MissingAsset {
                repo: release.repo.clone(),
                tag: release.tag.clone(),
                expected: expected.to_string(),
                available: "no asset tooling archive in this release".into(),
            })?;
        self.fetch_asset(&release, asset, AssetKind::Zip, opts, progress)
    }

    fn fetch_asset(
        &self,
        release: &ResolvedRelease,
        asset: &ReleaseAsset,
        kind: AssetKind,
        opts: &Options,
        progress: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<FetchedAsset, ReleaseError> {
        let repo_dir = self.repo_dir(&release.repo)?;
        let tag_dir = repo_dir.join(tag_dir_name(&release.tag));
        let dest = tag_dir.join(safe_asset_name(&asset.name)?);
        let index = self.read_index(&release.repo)?;
        let cached_entry = index
            .as_ref()
            .filter(|i| i.tag == release.tag)
            .and_then(|i| i.entry(release.game, &asset.name))
            .cloned();

        if opts.offline {
            let entry = cached_entry.ok_or_else(|| ReleaseError::OfflineMiss { asset: asset.name.clone() })?;
            let outcome = self
                .verify_cached(asset, &dest, &entry.sha256, kind)?
                .ok_or_else(|| ReleaseError::CacheDamaged { asset: asset.name.clone() })?;
            return Ok(FetchedAsset {
                game: release.game,
                repo: release.repo.clone(),
                tag: release.tag.clone(),
                asset: asset.name.clone(),
                path: dest,
                sha256: outcome.sha256,
                size: outcome.size,
                url: entry.url.clone(),
                digest_source: entry.digest_source,
                cached: true,
            });
        }

        // GitHub's own digest is authoritative when present.
        let mut known = asset.expected_sha256().map(|h| (h.to_string(), DigestSource::GitHubApi));
        if known.is_none() {
            if let Some(entry) = &cached_entry {
                known = Some((entry.sha256.clone(), entry.digest_source));
            }
        }

        if !opts.refresh {
            if let Some((expected, source)) = &known {
                if let Some(outcome) = self.verify_cached(asset, &dest, expected, kind)? {
                    return Ok(FetchedAsset {
                        game: release.game,
                        repo: release.repo.clone(),
                        tag: release.tag.clone(),
                        asset: asset.name.clone(),
                        path: dest,
                        sha256: outcome.sha256,
                        size: outcome.size,
                        url: asset.download_url.clone(),
                        digest_source: *source,
                        cached: true,
                    });
                }
            }
        }

        let (expected, digest_source) = match known {
            Some((hash, source)) => (Some(hash), source),
            None => match self.checksum_for(release, &asset.name)? {
                Some(hash) => (Some(hash), DigestSource::Sha256Sums),
                None => (None, DigestSource::Computed),
            },
        };
        let outcome = self.download_asset(asset, expected.as_deref(), &dest, kind, digest_source.label(), progress)?;
        self.write_index(release, asset, &outcome.sha256, outcome.size, digest_source)?;
        Ok(FetchedAsset {
            game: release.game,
            repo: release.repo.clone(),
            tag: release.tag.clone(),
            asset: asset.name.clone(),
            path: dest,
            sha256: outcome.sha256,
            size: outcome.size,
            url: asset.download_url.clone(),
            digest_source,
            cached: false,
        })
    }

    /// `Some` when a cached file matches the expected digest, size and format.
    fn verify_cached(
        &self,
        asset: &ReleaseAsset,
        path: &Path,
        expected: &str,
        kind: AssetKind,
    ) -> Result<Option<Downloaded>, ReleaseError> {
        if !path.is_file() {
            return Ok(None);
        }
        let meta = fs::metadata(path)?;
        if asset.size > 0 && meta.len() != asset.size {
            return Ok(None);
        }
        let actual = johjoh_profiles::bundle::sha256_file(path)?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Ok(None);
        }
        if !kind.matches(path)? {
            return Ok(None);
        }
        Ok(Some(Downloaded { sha256: actual, size: meta.len() }))
    }

    fn checksum_for(&self, release: &ResolvedRelease, asset: &str) -> Result<Option<String>, ReleaseError> {
        let Some(sums) = &release.checksums else { return Ok(None) };
        let (status, _headers, mut body) = self.get_follow(&sums.download_url)?;
        if status != 200 {
            return Err(ReleaseError::Http { status, url: sums.download_url.clone() });
        }
        let bytes = read_limited(&mut body, MAX_SUMS, "SHA256SUMS")?;
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let (Some(hash), Some(name)) = (parts.next(), parts.next()) else { continue };
            let name = name.strip_prefix('*').unwrap_or(name);
            if name == asset {
                if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(ReleaseError::Parse(format!("SHA256SUMS has an invalid digest for {asset}")));
                }
                return Ok(Some(hash.to_ascii_lowercase()));
            }
        }
        Err(ReleaseError::SumsMissing { asset: asset.to_string() })
    }

    fn rate_limited(&self, repo: &str, headers: &BTreeMap<String, String>) -> ReleaseError {
        let reset = headers
            .get("x-ratelimit-reset")
            .and_then(|v| v.parse::<u64>().ok())
            .map(github::format_unix_utc)
            .unwrap_or_else(|| "a little while".into());
        ReleaseError::RateLimited { repo: repo.to_string(), reset }
    }

    #[allow(clippy::type_complexity)]
    pub(crate) fn get_follow(&self, url: &str) -> Result<(u16, BTreeMap<String, String>, Box<dyn Read + Send>), ReleaseError> {
        let mut current = url.to_string();
        for _ in 0..=MAX_REDIRECTS {
            let response = self.http.get(&current)?;
            if matches!(response.status, 301 | 302 | 303 | 307 | 308) {
                let location = response
                    .header("location")
                    .ok_or_else(|| ReleaseError::Http { status: response.status, url: current.clone() })?;
                current = http::resolve_location(&current, location);
                continue;
            }
            return Ok((response.status, response.headers, response.body));
        }
        Err(ReleaseError::Network(format!("{url}: too many redirects")))
    }

    fn repo_dir(&self, repo: &str) -> Result<PathBuf, ReleaseError> {
        let (owner, name) = repo
            .split_once('/')
            .ok_or_else(|| ReleaseError::Parse(format!("repository {repo:?}")))?;
        if safe_component(owner).is_none() || safe_component(name).is_none() {
            return Err(ReleaseError::Parse(format!("repository {repo:?}")));
        }
        Ok(self.cache.join("releases").join(owner).join(name))
    }

    fn read_index(&self, repo: &str) -> Result<Option<CacheIndex>, ReleaseError> {
        let path = self.repo_dir(repo)?.join("latest.json");
        match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(index) => Ok(Some(index)),
                // A damaged index only costs a re-download; never fail a build
                // because of a cache bookkeeping file.
                Err(_) => Ok(None),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn write_index(
        &self,
        release: &ResolvedRelease,
        asset: &ReleaseAsset,
        sha256: &str,
        size: u64,
        digest_source: DigestSource,
    ) -> Result<(), ReleaseError> {
        let dir = self.repo_dir(&release.repo)?;
        fs::create_dir_all(&dir)?;
        let mut index = self.read_index(&release.repo)?.filter(|i| i.tag == release.tag).unwrap_or_default();
        index.tag = release.tag.clone();
        index.name = release.name.clone();
        index.html_url = release.html_url.clone();
        let entry = IndexAsset {
            asset: asset.name.clone(),
            sha256: sha256.to_string(),
            size,
            url: asset.download_url.clone(),
            digest_source,
        };
        if release.app.name == asset.name {
            index.apps.insert(release.game.key().to_string(), entry);
        } else if release.tools.as_ref().is_some_and(|a| a.name == asset.name) {
            index.tools = Some(entry);
        }
        let path = dir.join("latest.json");
        let tmp = dir.join(format!(".latest-{}-{}.json", std::process::id(), next_counter()));
        fs::write(&tmp, serde_json::to_vec_pretty(&index).unwrap_or_default())?;
        match fs::rename(&tmp, &path) {
            Ok(()) => Ok(()),
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(e.into())
            }
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct CacheIndex {
    #[serde(default)]
    tag: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    html_url: Option<String>,
    /// Per-game `.3dsx` entries keyed by `Game::key()`. One repository
    /// serves two editions (Kohjoh: gold/silver), so the cache must never
    /// mix them.
    #[serde(default)]
    apps: BTreeMap<String, IndexAsset>,
    #[serde(default)]
    tools: Option<IndexAsset>,
}

impl CacheIndex {
    fn entry(&self, game: Game, asset: &str) -> Option<&IndexAsset> {
        self.apps.get(game.key()).filter(|a| a.asset == asset)
    }

    fn to_resolved(&self, game: Game) -> Option<ResolvedRelease> {
        let app = self.apps.get(game.key())?;
        Some(ResolvedRelease {
            game,
            repo: game.profile().release_repo().to_string(),
            tag: self.tag.clone(),
            name: self.name.clone(),
            html_url: self.html_url.clone(),
            app: app.to_asset(),
            tools: self.tools.as_ref().map(IndexAsset::to_asset),
            checksums: None,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct IndexAsset {
    asset: String,
    sha256: String,
    size: u64,
    url: String,
    digest_source: DigestSource,
}

impl IndexAsset {
    fn to_asset(&self) -> ReleaseAsset {
        ReleaseAsset {
            name: self.asset.clone(),
            size: self.size,
            digest: Some(format!("sha256:{}", self.sha256)),
            download_url: self.url.clone(),
        }
    }
}

pub(crate) struct Downloaded {
    pub sha256: String,
    pub size: u64,
}

/// True when `path` starts with the 3DSX magic number. Used to reject a
/// user-supplied local override that is not a 3DSX program.
pub fn is_3dsx(path: &Path) -> Result<bool, ReleaseError> {
    let mut f = fs::File::open(path)?;
    let mut magic = [0u8; 4];
    let n = f.read(&mut magic)?;
    Ok(n == 4 && &magic == b"3DSX")
}

#[derive(Clone, Copy)]
pub(crate) enum AssetKind {
    ThreeDsx,
    Zip,
}

impl AssetKind {
    fn matches(self, path: &Path) -> Result<bool, ReleaseError> {
        let mut f = fs::File::open(path)?;
        let mut magic = [0u8; 4];
        let n = f.read(&mut magic)?;
        Ok(match self {
            AssetKind::ThreeDsx => n == 4 && &magic == b"3DSX",
            AssetKind::Zip => n == 4 && (&magic == b"PK\x03\x04" || &magic == b"PK\x05\x06"),
        })
    }

    fn error(self, asset: &str) -> ReleaseError {
        match self {
            AssetKind::ThreeDsx => ReleaseError::Not3dsx { asset: asset.to_string() },
            AssetKind::Zip => ReleaseError::NotZip { asset: asset.to_string() },
        }
    }
}

fn read_limited(body: &mut dyn Read, limit: u64, what: &str) -> Result<Vec<u8>, ReleaseError> {
    let mut bytes = Vec::new();
    body.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(ReleaseError::Parse(format!("{what} response is larger than {limit} bytes")));
    }
    Ok(bytes)
}

fn safe_component(s: &str) -> Option<&str> {
    if s.is_empty() || s == "." || s == ".." || s.contains(['/', '\\', ':']) || s.chars().any(char::is_control) {
        None
    } else {
        Some(s)
    }
}

fn safe_asset_name(name: &str) -> Result<String, ReleaseError> {
    safe_component(name)
        .map(str::to_string)
        .ok_or_else(|| ReleaseError::Parse(format!("unsafe asset name {name:?}")))
}

/// Tags may contain slashes; the directory name is sanitised and suffixed
/// with a short hash so two tags can never share a folder.
fn tag_dir_name(tag: &str) -> String {
    let mut name: String = tag
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
        .collect();
    if name.is_empty() || name == "." || name == ".." {
        name = "tag".into();
    }
    let digest = hex::encode(Sha256::digest(tag.as_bytes()));
    format!("{name}-{}", &digest[..8])
}

fn next_counter() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod fresh_fetch_tests {
    use super::*;
    use crate::http::HttpResponse;
    use std::io::Cursor;
    use std::sync::Mutex;

    struct Mock {
        app_bytes: Vec<u8>,
        digest: String,
        urls: Mutex<Vec<String>>,
    }

    impl Http for Mock {
        fn get(&self, url: &str) -> Result<HttpResponse, ReleaseError> {
            self.urls.lock().unwrap().push(url.to_string());
            let mut headers = BTreeMap::new();
            if url.ends_with("/releases/latest") {
                let body = serde_json::json!({
                    "tag_name": "v0.0.5",
                    "draft": false,
                    "prerelease": false,
                    "assets": [{
                        "name": "kohjoh-gold.3dsx",
                        "size": self.app_bytes.len(),
                        "digest": format!("sha256:{}", self.digest),
                        "browser_download_url": "https://objects.test/kohjoh-gold.3dsx"
                    }]
                }).to_string();
                return Ok(HttpResponse { status: 200, headers, body: Box::new(Cursor::new(body.into_bytes())) });
            }
            if url == "https://objects.test/kohjoh-gold.3dsx" {
                headers.insert("content-length".into(), self.app_bytes.len().to_string());
                return Ok(HttpResponse { status: 200, headers, body: Box::new(Cursor::new(self.app_bytes.clone())) });
            }
            Ok(HttpResponse { status: 404, headers, body: Box::new(Cursor::new(Vec::new())) })
        }
    }

    fn temp_cache() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("johjoh-fresh-test-{}-{}", std::process::id(), next_counter()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn build_path_refetches_even_with_a_verified_cache_entry() {
        let app_bytes = {
            let mut b = b"3DSX".to_vec();
            b.extend_from_slice(b"fresh runtime bytes");
            b
        };
        let digest = hex::encode(Sha256::digest(&app_bytes));
        let cache = temp_cache();
        // A complete, verified cache entry for this exact tag and asset.
        let repo_dir = cache.join("releases").join("estyseesghosts").join("kohjoh");
        let tag_dir = repo_dir.join(tag_dir_name("v0.0.5"));
        fs::create_dir_all(&tag_dir).unwrap();
        fs::write(tag_dir.join("kohjoh-gold.3dsx"), &app_bytes).unwrap();
        fs::write(
            repo_dir.join("latest.json"),
            serde_json::json!({
                "tag": "v0.0.5",
                "apps": { "heartgold": {
                    "asset": "kohjoh-gold.3dsx",
                    "sha256": digest,
                    "size": app_bytes.len(),
                    "url": "https://objects.test/kohjoh-gold.3dsx",
                    "digest_source": "github-api"
                }}
            }).to_string(),
        )
        .unwrap();

        let mock = Arc::new(Mock { app_bytes: app_bytes.clone(), digest, urls: Mutex::new(Vec::new()) });
        let client = Client::with_parts(mock.clone(), cache, "https://api.test".into());
        // These are exactly the options the installer uses.
        let fetched = client
            .fetch_app(Game::HeartGold, &Options { refresh: true, offline: false }, &mut |_, _| true)
            .unwrap();

        assert!(!fetched.cached, "the installer must not reuse the cache");
        assert_eq!(fetched.sha256, hex::encode(Sha256::digest(&app_bytes)));
        let urls = mock.urls.lock().unwrap();
        assert!(urls.iter().any(|u| u.ends_with("/releases/latest")), "{urls:?}");
        assert!(urls.iter().any(|u| u == "https://objects.test/kohjoh-gold.3dsx"), "{urls:?}");
        let _ = fs::remove_dir_all(client.cache_root());
    }

    #[test]
    fn cancelled_download_keeps_the_previous_cached_file() {
        let app_bytes = b"3DSXprevious".to_vec();
        let digest = hex::encode(Sha256::digest(&app_bytes));
        let cache = temp_cache();
        let repo_dir = cache.join("releases").join("estyseesghosts").join("kohjoh");
        let tag_dir = repo_dir.join(tag_dir_name("v0.0.5"));
        fs::create_dir_all(&tag_dir).unwrap();
        let asset = tag_dir.join("kohjoh-gold.3dsx");
        fs::write(&asset, &app_bytes).unwrap();
        let mock = Arc::new(Mock { app_bytes: app_bytes.clone(), digest, urls: Mutex::new(Vec::new()) });
        let client = Client::with_parts(mock, cache, "https://api.test".into());
        let e = client
            .fetch_app(Game::HeartGold, &Options { refresh: true, offline: false }, &mut |_, _| false)
            .unwrap_err();
        assert!(matches!(e, ReleaseError::Cancelled), "{e:?}");
        assert_eq!(fs::read(&asset).unwrap(), app_bytes, "a cancelled fetch must not replace the cache");
        let _ = fs::remove_dir_all(client.cache_root());
    }
}
