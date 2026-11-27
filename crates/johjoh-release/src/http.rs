//! A tiny blocking HTTP surface so the release logic is testable without a
//! network and never depends on a shell or external download tool.

use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;

use crate::ReleaseError;

pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Box<dyn Read + Send>,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(&name.to_ascii_lowercase()).map(String::as_str)
    }
}

/// The HTTP operations the release client needs. Tests substitute a mock.
pub trait Http: Send + Sync {
    fn get(&self, url: &str) -> Result<HttpResponse, ReleaseError>;
}

/// ureq with redirects turned off: the client follows them itself so every
/// hop is visible, bounded and testable.
pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout_connect(Duration::from_secs(20))
            .timeout_read(Duration::from_secs(60))
            .timeout_write(Duration::from_secs(60))
            .build();
        UreqHttp { agent }
    }
}

impl Default for UreqHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl Http for UreqHttp {
    fn get(&self, url: &str) -> Result<HttpResponse, ReleaseError> {
        let request = self
            .agent
            .get(url)
            .set("User-Agent", crate::USER_AGENT)
            .set("Accept", "application/vnd.github+json");
        match request.call() {
            Ok(response) => Ok(to_response(response)),
            // ureq turns 4xx/5xx into errors; the caller wants to classify
            // them (rate limits, missing releases) rather than see a string.
            Err(ureq::Error::Status(_, response)) => Ok(to_response(response)),
            Err(error) => Err(ReleaseError::Network(format!("{url}: {error}"))),
        }
    }
}

fn to_response(response: ureq::Response) -> HttpResponse {
    let status = response.status();
    let mut headers = BTreeMap::new();
    for name in response.headers_names() {
        if let Some(value) = response.header(&name) {
            headers.insert(name.to_ascii_lowercase(), value.to_string());
        }
    }
    HttpResponse { status, headers, body: response.into_reader() }
}

/// Resolve a `Location` header against the URL it came from. GitHub sends
/// absolute URLs for release assets, but relative forms are legal.
pub fn resolve_location(base: &str, location: &str) -> String {
    let location = location.trim();
    if location.starts_with("https://") || location.starts_with("http://") {
        return location.to_string();
    }
    let (scheme, rest) = match base.split_once("://") {
        Some(parts) => parts,
        None => return location.to_string(),
    };
    if let Some(rest) = location.strip_prefix("//") {
        return format!("{scheme}://{rest}");
    }
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if location.starts_with('/') {
        return format!("{scheme}://{authority}{location}");
    }
    let base_path = &rest[authority_end..];
    let dir = match base_path.rfind('/') {
        Some(i) => &base_path[..=i],
        None => "/",
    };
    format!("{scheme}://{authority}{dir}{location}")
}

#[cfg(test)]
mod tests {
    use super::resolve_location;

    #[test]
    fn redirects_resolve_absolute_and_relative() {
        let base = "https://github.com/a/b/releases/download/v1/x.3dsx";
        assert_eq!(
            resolve_location(base, "https://objects.githubusercontent.com/x"),
            "https://objects.githubusercontent.com/x"
        );
        assert_eq!(resolve_location(base, "/other/y"), "https://github.com/other/y");
        assert_eq!(resolve_location(base, "y"), "https://github.com/a/b/releases/download/v1/y");
        assert_eq!(resolve_location(base, "//cdn.test/z"), "https://cdn.test/z");
    }
}
