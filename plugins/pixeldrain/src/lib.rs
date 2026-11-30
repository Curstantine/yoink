use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use serde_json::Value;

use model::{ChecksumAlgorithm, ChecksumSpec, LinkStatus, StreamCipher, sanitize_filename};
use yoink_plugin_sdk::{
    LinkCheckResult, PluginContext, PluginError, PluginMeta, ResolvedFile, ResolvedResult,
    SettingKind, SettingOption, SitePlugin,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PixeldrainTarget {
    File(String),
    List(String),
}

pub struct PixeldrainPlugin;

impl Default for PixeldrainPlugin {
    fn default() -> Self {
        Self
    }
}

pub fn parse_pixeldrain_url(url: &str) -> Option<PixeldrainTarget> {
    let re = Regex::new(
        r"(?i)^https?://(?:www\.)?pixeldrain\.com/(?:(u|d|l)|api/file)/([A-Za-z0-9_-]+)",
    )
    .ok()?;
    let caps = re.captures(url)?;
    let kind = caps.get(1).map(|m| m.as_str().to_ascii_lowercase());
    let id = caps[2].to_string();
    match kind.as_deref() {
        Some("l") => Some(PixeldrainTarget::List(id)),
        _ => Some(PixeldrainTarget::File(id)),
    }
}

fn auth_headers(ctx: &PluginContext) -> Vec<(String, String)> {
    if let Some(key) = ctx.settings.get_str("api_key") {
        let encoded = STANDARD.encode(format!(":{key}"));
        vec![("Authorization".to_string(), format!("Basic {encoded}"))]
    } else {
        Vec::new()
    }
}

#[async_trait]
impl SitePlugin for PixeldrainPlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "pixeldrain".to_string(),
            name: "Pixeldrain".to_string(),
            version: "0.1.0".to_string(),
            description: "Downloads files and albums from Pixeldrain with SHA-256 verification and optional API key auth.".to_string(),
            domains: vec!["pixeldrain.com".to_string()],
            default_max_connections: 4,
            supports_folders: true,
            supports_resume: true,
        }
    }

    fn settings_schema(&self) -> Vec<SettingOption> {
        vec![SettingOption {
            key: "api_key".to_string(),
            label: "Pixeldrain API Key (Optional)".to_string(),
            description: Some(
                "Optional Patreon/pro API key for bypassing speed or quota limits.".to_string(),
            ),
            kind: SettingKind::Text {
                default: String::new(),
                placeholder: Some("Pixeldrain API key".to_string()),
                secret: true,
            },
        }]
    }

    fn can_handle(&self, url: &str) -> bool {
        parse_pixeldrain_url(url).is_some()
    }

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError> {
        let target =
            parse_pixeldrain_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            PixeldrainTarget::File(id) => {
                let resp = ctx
                    .client
                    .get(format!("https://pixeldrain.com/api/file/{id}/info"))
                    .send()
                    .await?;
                if resp.status().as_u16() == 404 {
                    return Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: Some("File not found on Pixeldrain".into()),
                    });
                }
                let val: Value = resp.json().await?;
                if val.get("success").and_then(Value::as_bool) == Some(false) {
                    return Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: val.get("message").and_then(Value::as_str).map(String::from),
                    });
                }
                Ok(LinkCheckResult {
                    status: LinkStatus::Online,
                    filename: val
                        .get("name")
                        .and_then(Value::as_str)
                        .map(sanitize_filename),
                    size: val.get("size").and_then(Value::as_u64),
                    message: None,
                })
            }
            PixeldrainTarget::List(id) => {
                let resp = ctx
                    .client
                    .get(format!("https://pixeldrain.com/api/list/{id}"))
                    .send()
                    .await?;
                if resp.status().as_u16() == 404 {
                    return Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: Some("List not found on Pixeldrain".into()),
                    });
                }
                let val: Value = resp.json().await?;
                let title = val
                    .get("title")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| format!("Pixeldrain List {id}"));
                let total: u64 = val
                    .get("files")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|f| f.get("size").and_then(Value::as_u64))
                            .sum()
                    })
                    .unwrap_or(0);
                Ok(LinkCheckResult {
                    status: LinkStatus::Online,
                    filename: Some(title),
                    size: (total > 0).then_some(total),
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
            parse_pixeldrain_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        let headers = auth_headers(ctx);

        match target {
            PixeldrainTarget::File(id) => {
                let resp = ctx
                    .client
                    .get(format!("https://pixeldrain.com/api/file/{id}/info"))
                    .send()
                    .await?;
                if resp.status().as_u16() == 404 {
                    return Err(PluginError::NotFound(format!("Pixeldrain file {id}")));
                }
                let val: Value = resp.json().await?;
                let filename = val
                    .get("name")
                    .and_then(Value::as_str)
                    .map(sanitize_filename)
                    .unwrap_or_else(|| format!("{id}.bin"));
                let size = val.get("size").and_then(Value::as_u64);
                let checksum = val
                    .get("hash_sha256")
                    .and_then(Value::as_str)
                    .filter(|s| s.len() == 64)
                    .map(|hex| ChecksumSpec {
                        algorithm: ChecksumAlgorithm::Sha256,
                        expected_hex: hex.to_string(),
                    });

                Ok(ResolvedResult {
                    package_name: None,
                    files: vec![ResolvedFile {
                        original_url: url.to_string(),
                        download_url: format!("https://pixeldrain.com/api/file/{id}?download"),
                        filename,
                        relative_dir: None,
                        size,
                        headers,
                        cipher: StreamCipher::None,
                        checksum,
                        mirror_urls: Vec::new(),
                        supports_resume: true,
                    }],
                })
            }
            PixeldrainTarget::List(id) => {
                let resp = ctx
                    .client
                    .get(format!("https://pixeldrain.com/api/list/{id}"))
                    .send()
                    .await?;
                if resp.status().as_u16() == 404 {
                    return Err(PluginError::NotFound(format!("Pixeldrain list {id}")));
                }
                let val: Value = resp.json().await?;
                let package_name = val
                    .get("title")
                    .and_then(Value::as_str)
                    .map(sanitize_filename);
                let mut files = Vec::new();
                if let Some(arr) = val.get("files").and_then(Value::as_array) {
                    for item in arr {
                        let Some(fid) = item.get("id").and_then(Value::as_str) else {
                            continue;
                        };
                        let filename = item
                            .get("name")
                            .and_then(Value::as_str)
                            .map(sanitize_filename)
                            .unwrap_or_else(|| format!("{fid}.bin"));
                        let size = item.get("size").and_then(Value::as_u64);
                        let checksum = item
                            .get("hash_sha256")
                            .and_then(Value::as_str)
                            .filter(|s| s.len() == 64)
                            .map(|hex| ChecksumSpec {
                                algorithm: ChecksumAlgorithm::Sha256,
                                expected_hex: hex.to_string(),
                            });
                        files.push(ResolvedFile {
                            original_url: format!("https://pixeldrain.com/u/{fid}"),
                            download_url: format!("https://pixeldrain.com/api/file/{fid}?download"),
                            filename,
                            relative_dir: None,
                            size,
                            headers: headers.clone(),
                            cipher: StreamCipher::None,
                            checksum,
                            mirror_urls: Vec::new(),
                            supports_resume: true,
                        });
                    }
                }
                if files.is_empty() {
                    return Err(PluginError::NotFound("Pixeldrain list is empty".into()));
                }
                Ok(ResolvedResult {
                    package_name,
                    files,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_pixeldrain_urls() {
        assert_eq!(
            parse_pixeldrain_url("https://pixeldrain.com/u/abc123"),
            Some(PixeldrainTarget::File("abc123".into()))
        );
        assert_eq!(
            parse_pixeldrain_url("https://pixeldrain.com/l/listXYZ"),
            Some(PixeldrainTarget::List("listXYZ".into()))
        );
        assert_eq!(
            parse_pixeldrain_url("https://pixeldrain.com/api/file/f99"),
            Some(PixeldrainTarget::File("f99".into()))
        );
        assert_eq!(parse_pixeldrain_url("https://example.com/u/abc123"), None);
    }
}
