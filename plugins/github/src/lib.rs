use async_trait::async_trait;
use model::{sanitize_filename, LinkStatus, StreamCipher};
use regex::Regex;
use serde_json::Value;
use yoink_plugin_sdk::{
    LinkCheckResult, PluginContext, PluginError, PluginMeta, ResolvedFile, ResolvedResult,
    SettingKind, SettingOption, SitePlugin,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GithubTarget {
    LatestRelease {
        owner: String,
        repo: String,
    },
    TagRelease {
        owner: String,
        repo: String,
        tag: String,
    },
    DirectAsset(String),
    RawBlob(String),
}

pub struct GithubPlugin;

impl Default for GithubPlugin {
    fn default() -> Self {
        Self
    }
}

pub fn parse_github_url(url: &str) -> Option<GithubTarget> {
    if let Ok(re) =
        Regex::new(r"(?i)^https?://github\.com/([^/]+)/([^/]+)/releases/download/([^/]+)/(.+)$")
    {
        if re.is_match(url) {
            return Some(GithubTarget::DirectAsset(url.to_string()));
        }
    }

    if let Ok(re) = Regex::new(r"(?i)^https?://github\.com/([^/]+)/([^/]+)/releases/tag/([^/?#]+)")
    {
        if let Some(c) = re.captures(url) {
            return Some(GithubTarget::TagRelease {
                owner: c[1].to_string(),
                repo: c[2].to_string(),
                tag: c[3].to_string(),
            });
        }
    }

    if let Ok(re) =
        Regex::new(r"(?i)^https?://github\.com/([^/]+)/([^/]+)/releases(?:/latest)?/?(?:[?#].*)?$")
    {
        if let Some(c) = re.captures(url) {
            return Some(GithubTarget::LatestRelease {
                owner: c[1].to_string(),
                repo: c[2].to_string(),
            });
        }
    }

    if let Ok(re) = Regex::new(r"(?i)^https?://github\.com/([^/]+)/([^/]+)/blob/([^/]+)/(.+)$") {
        if let Some(c) = re.captures(url) {
            let raw = format!(
                "https://raw.githubusercontent.com/{}/{}/{}/{}",
                &c[1], &c[2], &c[3], &c[4]
            );
            return Some(GithubTarget::RawBlob(raw));
        }
    }

    if url
        .to_ascii_lowercase()
        .starts_with("https://raw.githubusercontent.com/")
    {
        return Some(GithubTarget::RawBlob(url.to_string()));
    }

    None
}

fn github_headers(ctx: &PluginContext) -> Vec<(String, String)> {
    let mut headers = vec![
        ("User-Agent".to_string(), "Yoink-Downloader/0.1".to_string()),
        (
            "Accept".to_string(),
            "application/vnd.github+json".to_string(),
        ),
    ];
    if let Some(pat) = ctx.settings.get_str("token") {
        headers.push(("Authorization".to_string(), format!("Bearer {pat}")));
    }
    headers
}

pub fn parse_release_assets(val: &Value, ctx: &PluginContext) -> Vec<ResolvedFile> {
    let headers = github_headers(ctx);
    let mut files = Vec::new();
    if let Some(assets) = val.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let Some(dl_url) = asset.get("browser_download_url").and_then(Value::as_str) else {
                continue;
            };
            let name = asset
                .get("name")
                .and_then(Value::as_str)
                .map(sanitize_filename)
                .unwrap_or_else(|| "asset.bin".to_string());
            let size = asset.get("size").and_then(Value::as_u64);
            files.push(ResolvedFile {
                original_url: dl_url.to_string(),
                download_url: dl_url.to_string(),
                filename: name,
                relative_dir: None,
                size,
                headers: headers.clone(),
                cipher: StreamCipher::None,
                checksum: None,
                mirror_urls: Vec::new(),
                supports_resume: true,
            });
        }
    }
    files
}

#[async_trait]
impl SitePlugin for GithubPlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "github".to_string(),
            name: "GitHub Releases".to_string(),
            version: "0.1.0".to_string(),
            description: "Expands GitHub Releases into packages of all release assets, and converts blob links to raw downloads.".to_string(),
            domains: vec!["github.com".to_string(), "raw.githubusercontent.com".to_string()],
            default_max_connections: 4,
            supports_folders: true,
            supports_resume: true,
        }
    }

    fn settings_schema(&self) -> Vec<SettingOption> {
        vec![SettingOption {
            key: "token".to_string(),
            label: "Personal Access Token (Optional)".to_string(),
            description: Some(
                "Increases GitHub API rate limits and allows private repo access.".to_string(),
            ),
            kind: SettingKind::Text {
                default: String::new(),
                placeholder: Some("ghp_...".to_string()),
                secret: true,
            },
        }]
    }

    fn can_handle(&self, url: &str) -> bool {
        parse_github_url(url).is_some()
    }

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError> {
        let target =
            parse_github_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            GithubTarget::LatestRelease { owner, repo } => {
                let api = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
                let mut req = ctx
                    .client
                    .get(api)
                    .header("User-Agent", "Yoink-Downloader/0.1");
                if let Some(pat) = ctx.settings.get_str("token") {
                    req = req.bearer_auth(pat);
                }
                let resp = req.send().await?;
                if !resp.status().is_success() {
                    return Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: Some(format!("HTTP {}", resp.status())),
                    });
                }
                let val: Value = resp.json().await?;
                let files = parse_release_assets(&val, ctx);
                let total: u64 = files.iter().filter_map(|f| f.size).sum();
                let tag = val
                    .get("tag_name")
                    .and_then(Value::as_str)
                    .unwrap_or("latest");
                Ok(LinkCheckResult {
                    status: LinkStatus::Online,
                    filename: Some(format!("{repo} {tag} ({} assets)", files.len())),
                    size: (total > 0).then_some(total),
                    message: None,
                })
            }
            GithubTarget::TagRelease { owner, repo, tag } => {
                let api =
                    format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}");
                let mut req = ctx
                    .client
                    .get(api)
                    .header("User-Agent", "Yoink-Downloader/0.1");
                if let Some(pat) = ctx.settings.get_str("token") {
                    req = req.bearer_auth(pat);
                }
                let resp = req.send().await?;
                if !resp.status().is_success() {
                    return Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: Some(format!("HTTP {}", resp.status())),
                    });
                }
                let val: Value = resp.json().await?;
                let files = parse_release_assets(&val, ctx);
                let total: u64 = files.iter().filter_map(|f| f.size).sum();
                Ok(LinkCheckResult {
                    status: LinkStatus::Online,
                    filename: Some(format!("{repo} {tag} ({} assets)", files.len())),
                    size: (total > 0).then_some(total),
                    message: None,
                })
            }
            GithubTarget::DirectAsset(u) | GithubTarget::RawBlob(u) => {
                let resp = ctx.client.head(&u).send().await?;
                let ok = resp.status().is_success();
                let name = u.split('/').next_back().map(sanitize_filename);
                let size = resp.content_length();
                Ok(LinkCheckResult {
                    status: if ok {
                        LinkStatus::Online
                    } else {
                        LinkStatus::Offline
                    },
                    filename: name,
                    size,
                    message: None,
                })
            }
        }
    }

    async fn resolve(
        &self,
        url: &str,
        _password: Option<&str>,
        ctx: &PluginContext,
    ) -> Result<ResolvedResult, PluginError> {
        let target =
            parse_github_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            GithubTarget::LatestRelease { owner, repo } => {
                let api = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
                let mut req = ctx
                    .client
                    .get(api)
                    .header("User-Agent", "Yoink-Downloader/0.1");
                if let Some(pat) = ctx.settings.get_str("token") {
                    req = req.bearer_auth(pat);
                }
                let val: Value = req.send().await?.json().await?;
                let files = parse_release_assets(&val, ctx);
                if files.is_empty() {
                    return Err(PluginError::NotFound("Release has no assets".into()));
                }
                let tag = val
                    .get("tag_name")
                    .and_then(Value::as_str)
                    .unwrap_or("latest");
                Ok(ResolvedResult {
                    package_name: Some(format!("{repo}-{tag}")),
                    files,
                })
            }
            GithubTarget::TagRelease { owner, repo, tag } => {
                let api =
                    format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}");
                let mut req = ctx
                    .client
                    .get(api)
                    .header("User-Agent", "Yoink-Downloader/0.1");
                if let Some(pat) = ctx.settings.get_str("token") {
                    req = req.bearer_auth(pat);
                }
                let val: Value = req.send().await?.json().await?;
                let files = parse_release_assets(&val, ctx);
                if files.is_empty() {
                    return Err(PluginError::NotFound("Release has no assets".into()));
                }
                Ok(ResolvedResult {
                    package_name: Some(format!("{repo}-{tag}")),
                    files,
                })
            }
            GithubTarget::DirectAsset(u) | GithubTarget::RawBlob(u) => {
                let resp = ctx.client.head(&u).send().await?;
                let size = resp.content_length();
                let filename = u
                    .split('/')
                    .next_back()
                    .and_then(|s| s.split('?').next())
                    .map(sanitize_filename)
                    .unwrap_or_else(|| "download.bin".to_string());
                Ok(ResolvedResult {
                    package_name: None,
                    files: vec![ResolvedFile {
                        original_url: url.to_string(),
                        download_url: u,
                        filename,
                        relative_dir: None,
                        size,
                        headers: github_headers(ctx),
                        cipher: StreamCipher::None,
                        checksum: None,
                        mirror_urls: Vec::new(),
                        supports_resume: true,
                    }],
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_github_urls() {
        assert_eq!(
            parse_github_url("https://github.com/rust-lang/rust/releases/latest"),
            Some(GithubTarget::LatestRelease {
                owner: "rust-lang".into(),
                repo: "rust".into()
            })
        );
        assert_eq!(
            parse_github_url("https://github.com/iced-rs/iced/releases/tag/0.13.1"),
            Some(GithubTarget::TagRelease {
                owner: "iced-rs".into(),
                repo: "iced".into(),
                tag: "0.13.1".into()
            })
        );
        assert_eq!(
            parse_github_url("https://github.com/user/repo/blob/main/README.md"),
            Some(GithubTarget::RawBlob(
                "https://raw.githubusercontent.com/user/repo/main/README.md".into()
            ))
        );
    }
}
