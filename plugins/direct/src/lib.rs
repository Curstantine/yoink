use async_trait::async_trait;
use model::{sanitize_filename, LinkStatus, StreamCipher};
use reqwest::header::{HeaderMap, ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE};
use url::Url;
use yoink_plugin_sdk::{
    LinkCheckResult, PluginContext, PluginError, PluginMeta, ResolvedFile, ResolvedResult,
    SettingKind, SettingOption, SitePlugin,
};

pub struct DirectPlugin;

impl Default for DirectPlugin {
    fn default() -> Self {
        Self
    }
}

pub fn parse_content_disposition_filename(header_val: &str) -> Option<String> {
    for part in header_val.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed
            .strip_prefix("filename*=")
            .or_else(|| trimmed.strip_prefix("FILENAME*="))
        {
            let encoded = rest
                .split("''")
                .nth(1)
                .unwrap_or(rest)
                .trim_matches('"');
            let decoded = percent_decode(encoded);
            if !decoded.is_empty() {
                return Some(sanitize_filename(&decoded));
            }
        }
    }
    for part in header_val.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed
            .strip_prefix("filename=")
            .or_else(|| trimmed.strip_prefix("FILENAME="))
        {
            let clean = rest.trim().trim_matches('"');
            if !clean.is_empty() {
                return Some(sanitize_filename(clean));
            }
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let mut bytes = Vec::with_capacity(input.len());
    let raw = input.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let Ok(hex_str) = std::str::from_utf8(&raw[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        bytes.push(raw[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn filename_from_url(url_str: &str) -> String {
    if let Ok(parsed) = Url::parse(url_str) {
        if let Some(segments) = parsed.path_segments() {
            if let Some(last) = segments.filter(|s| !s.is_empty()).next_back() {
                let decoded = percent_decode(last);
                return sanitize_filename(&decoded);
            }
        }
        if let Some(host) = parsed.host_str() {
            return sanitize_filename(&format!("{host}.bin"));
        }
    }
    "download.bin".to_string()
}

fn parse_total_from_content_range(headers: &HeaderMap) -> Option<u64> {
    let val = headers.get(CONTENT_RANGE)?.to_str().ok()?;
    let slash_pos = val.rfind('/')?;
    let total_str = val[slash_pos + 1..].trim();
    if total_str == "*" {
        None
    } else {
        total_str.parse::<u64>().ok()
    }
}

fn build_custom_headers(ctx: &PluginContext) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    if let Some(ua) = ctx.settings.get_str("user_agent") {
        headers.push(("User-Agent".to_string(), ua.to_string()));
    }
    if let Some(referer) = ctx.settings.get_str("referer") {
        headers.push(("Referer".to_string(), referer.to_string()));
    }
    headers
}

#[async_trait]
impl SitePlugin for DirectPlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "direct".to_string(),
            name: "Direct HTTP/HTTPS".to_string(),
            version: "0.1.0".to_string(),
            description: "Universal fallback downloader for any direct HTTP or HTTPS URL with Range resume detection.".to_string(),
            domains: vec!["*".to_string()],
            default_max_connections: 8,
            supports_folders: false,
            supports_resume: true,
        }
    }

    fn priority(&self) -> i32 {
        0
    }

    fn settings_schema(&self) -> Vec<SettingOption> {
        vec![
            SettingOption {
                key: "user_agent".to_string(),
                label: "Custom User-Agent".to_string(),
                description: Some("Override the User-Agent header sent for direct HTTP downloads.".to_string()),
                kind: SettingKind::Text {
                    default: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Yoink/0.1".to_string(),
                    placeholder: Some("Mozilla/5.0 ...".to_string()),
                    secret: false,
                },
            },
            SettingOption {
                key: "referer".to_string(),
                label: "Default Referer (Optional)".to_string(),
                description: Some("Optional Referer header sent with direct requests.".to_string()),
                kind: SettingKind::Text {
                    default: String::new(),
                    placeholder: Some("https://example.com/".to_string()),
                    secret: false,
                },
            },
        ]
    }

    fn can_handle(&self, url: &str) -> bool {
        Url::parse(url)
            .map(|u| matches!(u.scheme(), "http" | "https"))
            .unwrap_or(false)
    }

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError> {
        let headers = build_custom_headers(ctx);
        let mut req = ctx.client.head(url);
        for (k, v) in &headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let resp = req.send().await?;
        let status_code = resp.status();
        if status_code.is_success() {
            let filename = resp
                .headers()
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_disposition_filename)
                .unwrap_or_else(|| filename_from_url(resp.url().as_str()));
            let size = resp.content_length();
            return Ok(LinkCheckResult {
                status: LinkStatus::Online,
                filename: Some(filename),
                size,
                message: None,
            });
        }

        // Some servers reject HEAD (405/403/501); try a 1-byte Range GET.
        if matches!(status_code.as_u16(), 403 | 405 | 501) {
            let mut get_req = ctx.client.get(url).header("Range", "bytes=0-0");
            for (k, v) in &headers {
                get_req = get_req.header(k.as_str(), v.as_str());
            }
            let get_resp = get_req.send().await?;
            if get_resp.status().is_success() || get_resp.status().as_u16() == 206 {
                let filename = get_resp
                    .headers()
                    .get(CONTENT_DISPOSITION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_content_disposition_filename)
                    .unwrap_or_else(|| filename_from_url(get_resp.url().as_str()));
                let size = parse_total_from_content_range(get_resp.headers())
                    .or_else(|| get_resp.content_length());
                return Ok(LinkCheckResult {
                    status: LinkStatus::Online,
                    filename: Some(filename),
                    size,
                    message: None,
                });
            }
        }

        Ok(LinkCheckResult {
            status: LinkStatus::Offline,
            filename: Some(filename_from_url(url)),
            size: None,
            message: Some(format!("HTTP {status_code}")),
        })
    }

    async fn resolve(
        &self,
        url: &str,
        _password: Option<&str>,
        ctx: &PluginContext,
    ) -> Result<ResolvedResult, PluginError> {
        let headers = build_custom_headers(ctx);
        let mut req = ctx.client.head(url);
        for (k, v) in &headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let resp = req.send().await?;

        let (final_url, resp_headers, size, supports_resume) = if resp.status().is_success() {
            let final_url = resp.url().to_string();
            let resp_headers = resp.headers().clone();
            let size = resp_headers
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            let accept_ranges = resp_headers
                .get(ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.eq_ignore_ascii_case("bytes"))
                .unwrap_or(false);
            (final_url, resp_headers, size, accept_ranges)
        } else {
            let mut get_req = ctx.client.get(url).header("Range", "bytes=0-0");
            for (k, v) in &headers {
                get_req = get_req.header(k.as_str(), v.as_str());
            }
            let get_resp = get_req.send().await?;
            if !get_resp.status().is_success() && get_resp.status().as_u16() != 206 {
                return Err(PluginError::NotFound(format!(
                    "HTTP {}",
                    get_resp.status()
                )));
            }
            let final_url = get_resp.url().to_string();
            let is_partial = get_resp.status().as_u16() == 206;
            let resp_headers = get_resp.headers().clone();
            let size = parse_total_from_content_range(&resp_headers).or_else(|| {
                if !is_partial {
                    resp_headers
                        .get(CONTENT_LENGTH)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.parse::<u64>().ok())
                } else {
                    None
                }
            });
            let accept_ranges = is_partial
                || resp_headers
                    .get(ACCEPT_RANGES)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.eq_ignore_ascii_case("bytes"))
                    .unwrap_or(false);
            (final_url, resp_headers, size, accept_ranges)
        };

        let filename = resp_headers
            .get(CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_disposition_filename)
            .unwrap_or_else(|| filename_from_url(&final_url));

        Ok(ResolvedResult {
            package_name: None,
            files: vec![ResolvedFile {
                original_url: url.to_string(),
                download_url: final_url,
                filename,
                relative_dir: None,
                size,
                headers,
                cipher: StreamCipher::None,
                checksum: None,
                mirror_urls: Vec::new(),
                supports_resume,
            }],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_content_disposition_and_url_filename() {
        assert_eq!(
            parse_content_disposition_filename(r#"attachment; filename="my file.zip""#),
            Some("my file.zip".into())
        );
        assert_eq!(
            parse_content_disposition_filename("attachment; filename*=UTF-8''hello%20world.tar.gz"),
            Some("hello world.tar.gz".into())
        );
        assert_eq!(
            filename_from_url("https://example.com/files/archive%20v1.7z?dl=1"),
            "archive v1.7z"
        );
    }
}
