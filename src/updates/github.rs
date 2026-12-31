//! Only query these repositories. Release HTML supplies metadata, never
//! arbitrary request URLs. A download always uses its original SHA-256.
use std::io::Read;
use std::time::Duration;

use reqwest::{blocking::Client, redirect::Policy, Url};
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const DESKTOP: &str = "lings03/DS5-Desktop";
pub const FIXED: &str = "lings03/DS5-Dongle";
pub const ORIGINAL: &str = "awalol/DS5Dongle";

const JSON: &str = "application/vnd.github+json";
const HTML: &str = "text/html";
const BINARY: &str = "application/octet-stream";

#[derive(Deserialize)]
pub struct Release {
    #[serde(skip)]
    repo: String,
    pub tag_name: String,
    pub name: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    digest: String,
    state: String,
    // Only the API provides an ID and an exact byte count. The assets
    // fragment displays a rounded human-readable size.
    id: Option<u64>,
    size: Option<u64>,
}

fn segment(value: &str) -> bool {
    !matches!(value, "" | "." | "..") && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn tag<'a>(url: &'a Url, repo: &str) -> Option<&'a str> {
    url.as_str().strip_prefix(&format!("https://github.com/{repo}/releases/tag/")).filter(|s| segment(s))
}

fn asset_host(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.host_str(), Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com"))
        && url.path().starts_with("/github-production-release-asset")
}

fn request(repo: &str, url: String, accept: &'static str, limit: u64) -> Result<(Url, Vec<u8>), String> {
    let latest = url == format!("https://github.com/{repo}/releases/latest");
    let repo = repo.to_owned();
    let redirect = Policy::custom(move |attempt| {
        let allowed =
            (latest && tag(attempt.url(), &repo).is_some()) || (accept == BINARY && asset_host(attempt.url()));
        if allowed && attempt.previous().len() < 4 {
            attempt.follow()
        } else {
            attempt.stop()
        }
    });
    let response = Client::builder()
        .user_agent(concat!("DS5-Desktop/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(if accept == BINARY { 60 } else { 15 }))
        .https_only(true)
        .redirect(redirect)
        .build()
        .and_then(|client| client.get(url).header("Accept", accept).header("Accept-Language", "en").send())
        .map_err(|_| "network")?;
    if response.status().as_u16() == 404 {
        return Err("release".into());
    }
    if response.status() != reqwest::StatusCode::OK {
        return Err("network".into());
    }
    // Proxies sometimes return an HTML error page with status 200.
    if accept == BINARY
        && response
            .headers()
            .get("Content-Type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|mime| mime.starts_with(HTML))
    {
        return Err("network".into());
    }
    let final_url = response.url().clone();
    let mut bytes = Vec::new();
    response.take(limit + 1).read_to_end(&mut bytes).map_err(|_| "network")?;
    if accept == BINARY && (bytes.starts_with(b"<!DOCTYPE html") || bytes.starts_with(b"<html")) {
        return Err("network".into());
    }
    if bytes.len() as u64 > limit {
        return Err("integrity".into());
    }
    Ok((final_url, bytes))
}

pub fn latest(repo: &str) -> Result<Release, String> {
    if !matches!(repo, DESKTOP | FIXED | ORIGINAL) {
        return Err("release".into());
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let api = request(repo, url, JSON, 1024 * 1024).map(|(_, body)| body);
    api_or_web(repo, api, web_release)
}

fn api_or_web(
    repo: &str,
    api: Result<Vec<u8>, String>,
    fallback: impl FnOnce(&str) -> Result<Release, String>,
) -> Result<Release, String> {
    api.and_then(|body| {
        let release: Release = serde_json::from_slice(&body).map_err(|_| "release")?;
        release.checked(repo, true)
    })
    .or_else(|_| fallback(repo))
}

// Keep this parser limited to GitHub's release title, include-fragment and
// individual asset rows. Ignore the markdown description and source archives.
fn attrs<'a>(html: &'a str, tag: &'static str, key: &'static str) -> impl Iterator<Item = &'a str> {
    html.split('<').filter_map(move |part| {
        let mut words = part.split_once('>')?.0.split_ascii_whitespace();
        if words.next()? != tag {
            return None;
        }
        words.find_map(|word| word.strip_prefix(key)?.strip_prefix("=\"")?.strip_suffix('"'))
    })
}

fn web_release(repo: &str) -> Result<Release, String> {
    let (url, page) = request(repo, format!("https://github.com/{repo}/releases/latest"), HTML, 3 * 1024 * 1024)?;
    let tag = tag(&url, repo).ok_or("release")?;
    let page = std::str::from_utf8(&page).map_err(|_| "release")?;
    let title = page
        .split_once("<title>Release ")
        .and_then(|(_, s)| s.split_once("</title>"))
        .and_then(|(s, _)| s.strip_suffix(&format!(" · {repo} · GitHub")))
        .ok_or("release")?;
    let expanded = format!("https://github.com/{repo}/releases/expanded_assets/{tag}");
    if !attrs(page, "include-fragment", "src").any(|src| src == expanded) {
        return Err("release".into());
    }
    let (_, html) = request(repo, expanded, HTML, 1024 * 1024)?;
    let html = std::str::from_utf8(&html).map_err(|_| "release")?;
    let release = Release {
        repo: String::new(),
        tag_name: tag.into(),
        name: Some(title.into()),
        draft: false,
        prerelease: false,
        assets: web_assets(repo, tag, html)?,
    };
    release.checked(repo, false)
}

fn web_assets(repo: &str, tag: &str, html: &str) -> Result<Vec<Asset>, String> {
    let prefix = format!("/{repo}/releases/download/{tag}/");
    let mut assets = Vec::new();
    for chunk in html.split("</li>") {
        let Some((_, row)) = chunk.rsplit_once("<li") else { continue };
        let mut links = attrs(row, "a", "href").filter_map(|url| url.strip_prefix(&prefix));
        let Some(name) = links.next() else { continue };
        // GitHub shows the hash twice, in a span and the copy button.
        // Never associate one row's hash with a neighbouring asset.
        let mut hashes =
            row.split("sha256:").skip(1).map(|s| s.split(['<', '"', ' ', '\n', '\r']).next().unwrap_or(""));
        let hash = hashes.next().ok_or("integrity")?;
        if links.next().is_some() || hashes.any(|h| h != hash) {
            return Err("integrity".into());
        }
        assets.push(Asset {
            name: name.into(),
            digest: format!("sha256:{hash}"),
            state: "uploaded".into(),
            id: None,
            size: None,
        });
    }
    Ok(assets)
}

impl Release {
    fn checked(mut self, repo: &str, api: bool) -> Result<Self, String> {
        if self.draft
            || self.prerelease
            || !segment(&self.tag_name)
            || self.assets.is_empty()
            || (repo != ORIGINAL && !self.name.as_deref().is_some_and(segment))
        {
            return Err("release".into());
        }
        for (i, asset) in self.assets.iter().enumerate() {
            if asset.state != "uploaded"
                || !segment(&asset.name)
                || self.assets[..i].iter().any(|a| a.name == asset.name)
                || (api && (asset.id.unwrap_or(0) == 0 || asset.size.unwrap_or(0) == 0))
            {
                return Err("release".into());
            }
            let hash = asset.digest.strip_prefix("sha256:").ok_or("integrity")?;
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("integrity".into());
            }
        }
        self.repo = repo.into();
        Ok(self)
    }

    fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.asset(name).is_some()
    }

    pub fn download(&self, repo: &str, name: &str, limit: u64) -> Result<Vec<u8>, String> {
        if repo != self.repo {
            return Err("release".into());
        }
        let asset = self.asset(name).ok_or("release")?;
        if asset.size.is_some_and(|size| size > limit) {
            return Err("integrity".into());
        }
        let limit = asset.size.unwrap_or(limit);
        let web = || {
            request(
                repo,
                format!("https://github.com/{repo}/releases/download/{}/{name}", self.tag_name),
                BINARY,
                limit,
            )
        };
        let (_, bytes) = match asset.id {
            Some(id) => {
                let api = format!("https://api.github.com/repos/{repo}/releases/assets/{id}");
                match request(repo, api, BINARY, limit) {
                    Err(err) if err != "integrity" => web(),
                    result => result,
                }
            }
            None => web(),
        }?;
        // A failed checksum is final. Never refetch the digest of a rolling
        // release halfway through an install, even when retrying via the web.
        if !asset.matches(&bytes) {
            return Err("integrity".into());
        }
        Ok(bytes)
    }
}

impl Asset {
    fn matches(&self, bytes: &[u8]) -> bool {
        !bytes.is_empty()
            && self.size.is_none_or(|size| bytes.len() as u64 == size)
            && self.digest.eq_ignore_ascii_case(&format!("sha256:{:x}", Sha256::digest(bytes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn page(row: &str) -> Result<Release, String> {
        Release {
            repo: String::new(),
            tag_name: "latest".into(),
            name: Some("1.0.2".into()),
            draft: false,
            prerelease: false,
            assets: web_assets(DESKTOP, "latest", row)?,
        }
        .checked(DESKTOP, false)
    }

    #[test]
    fn web_digest_is_bound_to_a_single_asset() {
        let link = r#"<a href="/lings03/DS5-Desktop/releases/download/latest/desktop.exe" rel="nofollow">app</a>"#;
        let hash = format!(r#"<span class="Truncate-text">sha256:{SHA}</span><clipboard-copy value="sha256:{SHA}">"#);
        let row = format!("<li class=\"Box-row\">{link}{hash}</li>");
        let release = page(&row).unwrap();
        let asset = release.asset("desktop.exe").unwrap();
        assert!(asset.matches(b"abc"));
        assert!(!asset.matches(b"abd"));
        assert!(!asset.matches(b"ab"));
        assert!(page(&format!("<li>{link}</li><li>{hash}</li>")).is_err());
        assert!(page(&row.replacen(SHA, "bad", 1)).is_err());
        assert!(page(&row.replace("desktop.exe", "../file.exe")).is_err());
        assert!(page(&row.replace("DS5-Desktop", "other")).is_err());
        assert!(page(&row.replace("latest", "other-tag")).is_err());
        assert!(page(&row.repeat(2)).is_err());
    }

    #[test]
    fn api_outage_rate_limit_and_html_responses_fall_back_to_the_same_repo() {
        let row = format!(
            r#"<li><a href="/lings03/DS5-Desktop/releases/download/latest/desktop.exe">app</a><span>sha256:{SHA}</span></li>"#
        );
        for response in
            [Err("network".into()), Err("release".into()), Ok(b"<html>rate limit</html>".to_vec()), Ok(b"{}".to_vec())]
        {
            let release = api_or_web(DESKTOP, response, |repo| {
                assert_eq!(repo, DESKTOP);
                page(&row)
            })
            .unwrap();
            assert!(release.has("desktop.exe"));
        }
    }

    #[test]
    fn api_requires_exact_size_and_digest() {
        let mut release: Release = serde_json::from_value(serde_json::json!({
            "tag_name": "latest", "name": "1.0.2", "draft": false, "prerelease": false,
            "assets": [{"id": 1, "name": "file", "size": 3, "state": "uploaded", "digest": format!("sha256:{SHA}")}]
        }))
        .unwrap();
        release = release.checked(DESKTOP, true).unwrap();
        assert!(release.assets[0].matches(b"abc"));
        release.assets[0].size = Some(4);
        assert!(!release.assets[0].matches(b"abc"));
        release.assets[0].digest.clear();
        assert!(release.checked(DESKTOP, true).is_err());
    }

    #[test]
    fn only_redirect_to_expected_release_tag_or_asset_server() {
        let url = |s| Url::parse(s).unwrap();
        assert_eq!(tag(&url("https://github.com/awalol/DS5Dongle/releases/tag/v0.8.0"), ORIGINAL), Some("v0.8.0"));
        assert!(tag(&url("https://github.com/awalol/DS5Dongle/releases/tag/latest"), FIXED).is_none());
        assert!(tag(&url("https://github.com/awalol/DS5Dongle/releases/tag/v1%2Fother"), ORIGINAL).is_none());
        assert!(!asset_host(&url(
            "https://release-assets.githubusercontent.com.example.com/github-production-release-asset/1"
        )));
        assert!(!asset_host(&url("http://release-assets.githubusercontent.com/github-production-release-asset/1")));
    }

    #[test]
    #[ignore = "reads public GitHub release pages and a small attachment"]
    fn live_web_releases() {
        for repo in [DESKTOP, FIXED, ORIGINAL] {
            let release = web_release(repo).unwrap_or_else(|err| panic!("{repo}: {err}"));
            assert!(!release.assets.is_empty());
            if repo == FIXED {
                release.download(repo, "config_tool.py", 1024 * 1024).unwrap();
            }
        }
    }
}
