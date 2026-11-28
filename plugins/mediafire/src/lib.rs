use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use model::{sanitize_filename, LinkStatus, StreamCipher};
use regex::Regex;
use serde_json::Value;
use yoink_plugin_sdk::{
    LinkCheckResult, PluginContext, PluginError, PluginMeta, ResolvedFile, ResolvedResult,
    SitePlugin,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediafireTarget {
    File(String),
    Folder(String),
}

pub struct MediafirePlugin;

impl Default for MediafirePlugin {
    fn default() -> Self {
        Self
    }
}

pub fn parse_mediafire_url(url: &str) -> Option<MediafireTarget> {
    let re_folder =
        Regex::new(r"(?i)^https?://(?:www\.)?mediafire\.com/folder/([A-Za-z0-9]+)").ok()?;
    if let Some(c) = re_folder.captures(url) {
        return Some(MediafireTarget::Folder(c[1].to_string()));
    }

    let re_file = Regex::new(
        r"(?i)^https?://(?:www\.)?mediafire\.com/(?:file/|file_premium/|view/|\?)([A-Za-z0-9]+)",
    )
    .ok()?;
    re_file
        .captures(url)
        .map(|c| MediafireTarget::File(c[1].to_string()))
}

pub fn extract_mediafire_direct_url(html: &str) -> Option<String> {
    if let Ok(re_scrambled) = Regex::new(r#"data-scrambled-url="([^"]+)""#) {
        if let Some(caps) = re_scrambled.captures(html) {
            if let Ok(bytes) = STANDARD.decode(&caps[1]) {
                if let Ok(decoded) = String::from_utf8(bytes) {
                    if decoded.starts_with("http") {
                        return Some(decoded);
                    }
                }
            }
        }
    }

    if let Ok(re_href) =
        Regex::new(r#"(?s)id="downloadButton"[^>]*href="(https?://[^"]+)""#)
    {
        if let Some(caps) = re_href.captures(html) {
            return Some(caps[1].to_string());
        }
    }

    if let Ok(re_alt) =
        Regex::new(r#"href="(https?://download[0-9]*\.mediafire\.com/[^"]+)""#)
    {
        if let Some(caps) = re_alt.captures(html) {
            return Some(caps[1].to_string());
        }
    }

    None
}

fn extract_title_filename(html: &str) -> Option<String> {
    let re = Regex::new(r#"(?s)<div class="dl-btn-label"[^>]*title="([^"]+)""#).ok()?;
    re.captures(html)
        .map(|c| sanitize_filename(&c[1]))
}

#[async_trait]
impl SitePlugin for MediafirePlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "mediafire".to_string(),
            name: "MediaFire".to_string(),
            version: "0.1.0".to_string(),
            description: "Extracts direct links and folder contents from MediaFire.".to_string(),
            domains: vec!["mediafire.com".to_string()],
            default_max_connections: 4,
            supports_folders: true,
            supports_resume: true,
        }
    }

    fn can_handle(&self, url: &str) -> bool {
        parse_mediafire_url(url).is_some()
    }

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError> {
        let target =
            parse_mediafire_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            MediafireTarget::File(key) => {
                let resp = ctx
                    .client
                    .get("https://www.mediafire.com/api/1.5/file/get_info.php")
                    .query(&[("quick_key", key.as_str()), ("response_format", "json")])
                    .send()
                    .await?;
                let val: Value = resp.json().await?;
                let result = val
                    .pointer("/response/result")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if result != "Success" {
                    return Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: val
                            .pointer("/response/message")
                            .and_then(Value::as_str)
                            .map(String::from),
                    });
                }
                let info = val.pointer("/response/file_info").unwrap_or(&Value::Null);
                let filename = info
                    .get("filename")
                    .and_then(Value::as_str)
                    .map(sanitize_filename);
                let size = info
                    .get("size")
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
                Ok(LinkCheckResult {
                    status: LinkStatus::Online,
                    filename,
                    size,
                    message: None,
                })
            }
            MediafireTarget::Folder(key) => {
                let resp = ctx
                    .client
                    .get("https://www.mediafire.com/api/1.5/folder/get_info.php")
                    .query(&[("folder_key", key.as_str()), ("response_format", "json")])
                    .send()
                    .await?;
                let val: Value = resp.json().await?;
                let result = val
                    .pointer("/response/result")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if result != "Success" {
                    return Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: None,
                    });
                }
                let name = val
                    .pointer("/response/folder_info/name")
                    .and_then(Value::as_str)
                    .map(String::from);
                Ok(LinkCheckResult {
                    status: LinkStatus::Online,
                    filename: name,
                    size: None,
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
            parse_mediafire_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            MediafireTarget::File(key) => {
                let page_url = format!("https://www.mediafire.com/file/{key}/");
                let html = ctx.client.get(&page_url).send().await?.text().await?;
                let direct_url = extract_mediafire_direct_url(&html).ok_or_else(|| {
                    PluginError::NotFound("Could not find MediaFire direct download link".into())
                })?;

                let filename = extract_title_filename(&html).unwrap_or_else(|| {
                    direct_url
                        .split('/')
                        .next_back()
                        .and_then(|s| s.split('?').next())
                        .map(sanitize_filename)
                        .unwrap_or_else(|| format!("{key}.bin"))
                });

                let size = ctx
                    .client
                    .head(&direct_url)
                    .send()
                    .await
                    .ok()
                    .and_then(|r| r.content_length());

                Ok(ResolvedResult {
                    package_name: None,
                    files: vec![ResolvedFile {
                        original_url: url.to_string(),
                        download_url: direct_url,
                        filename,
                        relative_dir: None,
                        size,
                        headers: Vec::new(),
                        cipher: StreamCipher::None,
                        checksum: None,
                        mirror_urls: Vec::new(),
                        supports_resume: true,
                    }],
                })
            }
            MediafireTarget::Folder(key) => {
                let resp = ctx
                    .client
                    .get("https://www.mediafire.com/api/1.5/folder/get_content.php")
                    .query(&[
                        ("folder_key", key.as_str()),
                        ("content_type", "files"),
                        ("response_format", "json"),
                    ])
                    .send()
                    .await?;
                let val: Value = resp.json().await?;
                let arr = val
                    .pointer("/response/folder_content/files")
                    .and_then(Value::as_array)
                    .ok_or_else(|| PluginError::NotFound("MediaFire folder is empty".into()))?;

                let mut files = Vec::new();
                for item in arr {
                    let Some(qk) = item.get("quickkey").and_then(Value::as_str) else {
                        continue;
                    };
                    let page_url = format!("https://www.mediafire.com/file/{qk}/");
                    if let Ok(html) = ctx.client.get(&page_url).send().await?.text().await {
                        if let Some(direct_url) = extract_mediafire_direct_url(&html) {
                            let filename = item
                                .get("filename")
                                .and_then(Value::as_str)
                                .map(sanitize_filename)
                                .unwrap_or_else(|| format!("{qk}.bin"));
                            let size = item
                                .get("size")
                                .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
                            files.push(ResolvedFile {
                                original_url: page_url,
                                download_url: direct_url,
                                filename,
                                relative_dir: None,
                                size,
                                headers: Vec::new(),
                                cipher: StreamCipher::None,
                                checksum: None,
                                mirror_urls: Vec::new(),
                                supports_resume: true,
                            });
                        }
                    }
                }
                if files.is_empty() {
                    return Err(PluginError::NotFound(
                        "No downloadable files in MediaFire folder".into(),
                    ));
                }
                Ok(ResolvedResult {
                    package_name: Some(format!("MediaFire {key}")),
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
    fn test_parse_mediafire_and_extract_html() {
        assert_eq!(
            parse_mediafire_url("https://www.mediafire.com/file/abc123def/test.zip/file"),
            Some(MediafireTarget::File("abc123def".into()))
        );
        assert_eq!(
            parse_mediafire_url("https://mediafire.com/folder/fld99/Stuff"),
            Some(MediafireTarget::Folder("fld99".into()))
        );

        let html = r#"<a id="downloadButton" href="https://download123.mediafire.com/xyz/test.zip">Download</a>"#;
        assert_eq!(
            extract_mediafire_direct_url(html).as_deref(),
            Some("https://download123.mediafire.com/xyz/test.zip")
        );

        let encoded = STANDARD.encode("https://download99.mediafire.com/a/b.7z");
        let html_scrambled = format!(r#"<a data-scrambled-url="{encoded}">Download</a>"#);
        assert_eq!(
            extract_mediafire_direct_url(&html_scrambled).as_deref(),
            Some("https://download99.mediafire.com/a/b.7z")
        );
    }
}
