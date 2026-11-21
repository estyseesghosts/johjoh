//! GitHub Releases metadata: selection is by exact asset name, never by
//! "looks close enough".

use johjoh_profiles::Game;
use serde::Deserialize;

use crate::ReleaseError;

#[derive(Clone, Debug, Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Clone, Debug, Deserialize)]
struct ApiAsset {
    name: String,
    #[serde(default)]
    size: u64,
    /// GitHub's own digest, for example `sha256:...`; older releases omit it.
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    browser_download_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub size: u64,
    /// `sha256:<hex>` when GitHub publishes a digest for the asset.
    pub digest: Option<String>,
    pub download_url: String,
}

impl ReleaseAsset {
    pub fn expected_sha256(&self) -> Option<&str> {
        self.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"))
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedRelease {
    pub game: Game,
    pub repo: String,
    pub tag: String,
    pub name: String,
    pub html_url: Option<String>,
    pub app: ReleaseAsset,
    pub tools: Option<ReleaseAsset>,
    /// The release's `SHA256SUMS`, when it publishes one.
    pub checksums: Option<ReleaseAsset>,
}

impl ResolvedRelease {
    /// `v0.0.5` and `0.0.5` both display as `0.0.5`.
    pub fn version(&self) -> &str {
        self.tag.strip_prefix('v').unwrap_or(&self.tag)
    }

    pub fn asset(&self, name: &str) -> Option<&ReleaseAsset> {
        if self.app.name == name {
            return Some(&self.app);
        }
        self.tools.as_ref().filter(|a| a.name == name)
    }
}

pub fn parse_release(game: Game, repo: &str, body: &[u8]) -> Result<ResolvedRelease, ReleaseError> {
    let api: ApiRelease = serde_json::from_slice(body).map_err(|e| ReleaseError::Parse(format!("{repo}'s release JSON: {e}")))?;
    if api.draft || api.prerelease {
        return Err(ReleaseError::NotStable { repo: repo.to_string(), tag: api.tag_name });
    }
    let profile = game.profile();
    let expected = profile.release_app_asset();
    let app = exact_asset(&api.assets, expected).ok_or_else(|| ReleaseError::MissingAsset {
        repo: repo.to_string(),
        tag: api.tag_name.clone(),
        expected: expected.to_string(),
        available: available(&api.assets, expected),
    })?;
    let tools = exact_asset(&api.assets, profile.release_tools_asset());
    let checksums = exact_asset(&api.assets, "SHA256SUMS");
    Ok(ResolvedRelease {
        game,
        repo: repo.to_string(),
        tag: api.tag_name,
        name: api.name.unwrap_or_default(),
        html_url: api.html_url,
        app,
        tools,
        checksums,
    })
}

fn exact_asset(assets: &[ApiAsset], name: &str) -> Option<ReleaseAsset> {
    assets.iter().find(|a| a.name == name).map(|a| ReleaseAsset {
        name: a.name.clone(),
        size: a.size,
        digest: a.digest.clone(),
        download_url: a.browser_download_url.clone(),
    })
}

/// List the assets the user could have meant, and say why the debug build and
/// upstream CIAs are not candidates.
fn available(assets: &[ApiAsset], expected: &str) -> String {
    let mut names: Vec<&str> = assets.iter().map(|a| a.name.as_str()).collect();
    names.sort_unstable();
    let mut text = if names.is_empty() { "none".to_string() } else { names.join(", ") };
    if let Some(stem) = expected.strip_suffix(".3dsx") {
        let dbg = format!("{stem}-dbg.3dsx");
        if assets.iter().any(|a| a.name == dbg) {
            text.push_str(&format!(" (a debug build {dbg} exists; johjoh never chooses it)"));
        }
    }
    if assets.iter().any(|a| a.name.ends_with(".cia")) {
        text.push_str(" (upstream .cia files are ignored; johjoh builds its own forwarder)");
    }
    text
}

/// Human-readable UTC for GitHub's `x-ratelimit-reset` (Unix seconds).
pub fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (hour, minute) = (rem / 3_600, (rem % 3_600) / 60);
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r#"{
        "tag_name": "v0.0.5",
        "name": "kohjoh v0.0.5",
        "draft": false,
        "prerelease": false,
        "html_url": "https://github.com/estyseesghosts/kohjoh/releases/tag/v0.0.5",
        "assets": [
            {"name": "kohjoh-gold-dbg.3dsx", "size": 10, "digest": "sha256:aa", "browser_download_url": "https://x/dbg"},
            {"name": "kohjoh-gold.cia", "size": 11, "digest": "sha256:bb", "browser_download_url": "https://x/cia"},
            {"name": "kohjoh-gold.3dsx", "size": 12, "digest": "sha256:cc", "browser_download_url": "https://x/app"},
            {"name": "kohjoh-asset-tools.zip", "size": 13, "digest": null, "browser_download_url": "https://x/tools"},
            {"name": "SHA256SUMS", "size": 14, "digest": "sha256:dd", "browser_download_url": "https://x/sums"}
        ]
    }"#;

    #[test]
    fn selects_the_exact_asset_not_debug_or_cia() {
        let r = parse_release(Game::HeartGold, "estyseesghosts/kohjoh", RELEASE.as_bytes()).unwrap();
        assert_eq!(r.tag, "v0.0.5");
        assert_eq!(r.version(), "0.0.5");
        assert_eq!(r.app.name, "kohjoh-gold.3dsx");
        assert_eq!(r.app.download_url, "https://x/app");
        assert_eq!(r.tools.as_ref().unwrap().name, "kohjoh-asset-tools.zip");
        assert_eq!(r.checksums.as_ref().unwrap().name, "SHA256SUMS");
    }

    #[test]
    fn missing_asset_is_explicit() {
        let body = RELEASE.replace("kohjoh-gold.3dsx", "renamed.3dsx");
        let e = parse_release(Game::HeartGold, "estyseesghosts/kohjoh", body.as_bytes()).unwrap_err();
        let text = e.to_string();
        assert!(text.contains("does not publish kohjoh-gold.3dsx"), "{text}");
        assert!(text.contains("debug build"), "{text}");
        assert!(text.contains("upstream .cia"), "{text}");
    }

    #[test]
    fn prereleases_are_rejected_even_if_asked_for() {
        let body = RELEASE.replace("\"prerelease\": false", "\"prerelease\": true");
        assert!(matches!(
            parse_release(Game::HeartGold, "estyseesghosts/kohjoh", body.as_bytes()),
            Err(ReleaseError::NotStable { .. })
        ));
    }

    #[test]
    fn utc_format() {
        assert_eq!(format_unix_utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(format_unix_utc(1_700_000_000), "2023-11-14 22:13 UTC");
    }
}
