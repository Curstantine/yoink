use std::sync::Mutex;

use async_trait::async_trait;
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};

use model::{ChecksumAlgorithm, ChecksumSpec, LinkStatus, sanitize_filename};
use yoink_plugin_sdk::{
    LinkCheckResult, PluginContext, PluginError, PluginMeta, ResolvedFile, ResolvedResult,
    SettingKind, SettingOption, SitePlugin,
};

const GOFILE_WT: &str = "4fd6sg89d7s6";

pub struct GofilePlugin {
    cached_guest_token: Mutex<Option<String>>,
}

impl Default for GofilePlugin {
    fn default() -> Self {
        Self {
            cached_guest_token: Mutex::new(None),
        }
    }
}

pub fn parse_gofile_id(url: &str) -> Option<String> {
    let re = Regex::new(r"(?i)^https?://(?:www\.)?gofile\.io/d/([A-Za-z0-9_-]+)").ok()?;
    re.captures(url).map(|c| c[1].to_string())
}

pub fn hash_gofile_password(password: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(password.as_bytes());
    hex::encode(hasher.finalize())
}

impl GofilePlugin {
    async fn get_token(&self, ctx: &PluginContext) -> Result<String, PluginError> {
        if let Some(user_token) = ctx.settings.get_str("api_token") {
            return Ok(user_token.to_string());
        }
        if let Some(tok) = self.cached_guest_token.lock().ok().and_then(|g| g.clone()) {
            return Ok(tok);
        }

        let resp = ctx
            .client
            .post("https://api.gofile.io/accounts")
            .send()
            .await?;
        let val: Value = resp.json().await?;
        let token = val
            .pointer("/data/token")
            .and_then(Value::as_str)
            .ok_or_else(|| PluginError::Other("Gofile failed to issue guest account token".into()))?
            .to_string();

        if let Ok(mut guard) = self.cached_guest_token.lock() {
            *guard = Some(token.clone());
        }
        Ok(token)
    }

    async fn fetch_content(
        &self,
        id: &str,
        password: Option<&str>,
        token: &str,
        ctx: &PluginContext,
    ) -> Result<Value, PluginError> {
        let mut req = ctx
            .client
            .get(format!("https://api.gofile.io/contents/{id}"))
            .query(&[("wt", GOFILE_WT)])
            .bearer_auth(token);

        if let Some(pw) = password.filter(|p| !p.trim().is_empty()) {
            req = req.query(&[("password", hash_gofile_password(pw.trim()))]);
        }

        let resp = req.send().await?;
        let val: Value = resp.json().await?;
        let status = val.get("status").and_then(Value::as_str).unwrap_or("");
        if status != "ok" {
            return match status {
                "error-notFound" => Err(PluginError::NotFound(format!(
                    "Gofile content '{id}' not found"
                ))),
                "error-passwordRequired" | "error-passwordWrong" => {
                    Err(PluginError::PasswordRequired)
                }
                other => Err(PluginError::Other(format!("Gofile API error: {other}"))),
            };
        }
        Ok(val)
    }
}

pub fn collect_gofile_files(
    data: &Value,
    original_url: &str,
    token: &str,
    out: &mut Vec<ResolvedFile>,
) {
    let Some(children) = data.get("children").and_then(Value::as_object) else {
        return;
    };
    for (_child_id, child) in children {
        let kind = child.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "folder" {
            collect_gofile_files(child, original_url, token, out);
        } else if kind == "file" {
            let Some(link) = child.get("link").and_then(Value::as_str) else {
                continue;
            };
            let name = child
                .get("name")
                .and_then(Value::as_str)
                .map(sanitize_filename)
                .unwrap_or_else(|| "gofile_download.bin".to_string());
            let size = child.get("size").and_then(Value::as_u64);
            let checksum = child
                .get("md5")
                .and_then(Value::as_str)
                .filter(|s| s.len() == 32)
                .map(|hex| ChecksumSpec {
                    algorithm: ChecksumAlgorithm::Md5,
                    expected_hex: hex.to_string(),
                });

            out.push(ResolvedFile {
                original_url: original_url.to_string(),
                download_url: link.to_string(),
                filename: name,
                relative_dir: None,
                size,
                headers: vec![
                    ("Cookie".to_string(), format!("accountToken={token}")),
                    ("Referer".to_string(), "https://gofile.io/".to_string()),
                ],
                cipher: model::StreamCipher::None,
                checksum,
                mirror_urls: Vec::new(),
                supports_resume: true,
            });
        }
    }
}

#[async_trait]
impl SitePlugin for GofilePlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "gofile".to_string(),
            name: "Gofile".to_string(),
            version: "0.1.0".to_string(),
            description: "Downloads files and folders from Gofile.io with automatic guest token handling and MD5 verification.".to_string(),
            domains: vec!["gofile.io".to_string()],
            default_max_connections: 4,
            supports_folders: true,
            supports_resume: true,
        }
    }

    fn settings_schema(&self) -> Vec<SettingOption> {
        vec![SettingOption {
            key: "api_token".to_string(),
            label: "Account API Token (Optional)".to_string(),
            description: Some(
                "Leave empty to automatically use a temporary guest token.".to_string(),
            ),
            kind: SettingKind::Text {
                default: String::new(),
                placeholder: Some("Gofile account token".to_string()),
                secret: true,
            },
        }]
    }

    fn can_handle(&self, url: &str) -> bool {
        parse_gofile_id(url).is_some()
    }

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError> {
        let id = parse_gofile_id(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        let token = self.get_token(ctx).await?;
        match self.fetch_content(&id, None, &token, ctx).await {
            Ok(val) => {
                let data = val.get("data").unwrap_or(&Value::Null);
                let name = data
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string());
                let mut files = Vec::new();
                collect_gofile_files(data, url, &token, &mut files);
                let total_size: u64 = files.iter().filter_map(|f| f.size).sum();
                Ok(LinkCheckResult {
                    status: LinkStatus::Online,
                    filename: name.or_else(|| Some(format!("Gofile ({} files)", files.len()))),
                    size: (total_size > 0).then_some(total_size),
                    message: None,
                })
            }
            Err(PluginError::NotFound(msg)) => Ok(LinkCheckResult {
                status: LinkStatus::Offline,
                filename: None,
                size: None,
                message: Some(msg),
            }),
            Err(PluginError::PasswordRequired) => Ok(LinkCheckResult {
                status: LinkStatus::Online,
                filename: Some(format!("Gofile {id} (Password Protected)")),
                size: None,
                message: Some("Password required".to_string()),
            }),
            Err(e) => Err(e),
        }
    }

    async fn resolve(
        &self,
        url: &str,
        password: Option<&str>,
        ctx: &PluginContext,
    ) -> Result<ResolvedResult, PluginError> {
        let id = parse_gofile_id(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        let token = self.get_token(ctx).await?;
        let val = self.fetch_content(&id, password, &token, ctx).await?;
        let data = val
            .get("data")
            .ok_or_else(|| PluginError::Other("Gofile response missing 'data'".into()))?;
        let package_name = data
            .get("name")
            .and_then(Value::as_str)
            .map(sanitize_filename);

        let mut files = Vec::new();
        collect_gofile_files(data, url, &token, &mut files);
        if files.is_empty() {
            return Err(PluginError::NotFound(
                "No downloadable files found in Gofile folder".into(),
            ));
        }

        Ok(ResolvedResult {
            package_name,
            files,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_gofile_and_password_hash() {
        assert_eq!(
            parse_gofile_id("https://gofile.io/d/AbC123"),
            Some("AbC123".into())
        );
        assert_eq!(parse_gofile_id("https://example.com/d/AbC123"), None);
        assert_eq!(
            hash_gofile_password("secret"),
            "2bb80d537b1da3e38bd30361aa855686bde0eacd7162fef6a25fe97bf527a25b"
        );
    }

    #[test]
    fn test_collect_gofile_files() {
        let data: Value = serde_json::json!({
            "name": "MyFolder",
            "children": {
                "f1": {
                    "type": "file",
                    "name": "archive.zip",
                    "size": 4096,
                    "md5": "d41d8cd98f00b204e9800998ecf8427e",
                    "link": "https://store1.gofile.io/download/archive.zip"
                }
            }
        });
        let mut out = Vec::new();
        collect_gofile_files(&data, "https://gofile.io/d/xyz", "tok123", &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].filename, "archive.zip");
        assert_eq!(out[0].size, Some(4096));
        assert!(out[0].checksum.is_some());
    }
}
