use std::collections::BTreeMap;
use std::path::PathBuf;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use model::{ChecksumSpec, LinkStatus, StreamCipher};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginMeta {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub domains: Vec<String>,
    pub default_max_connections: u32,
    pub supports_folders: bool,
    pub supports_resume: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectChoice {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SettingKind {
    Toggle {
        #[serde(default)]
        default: bool,
    },
    Text {
        #[serde(default)]
        default: String,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        secret: bool,
    },
    Number {
        #[serde(default)]
        default: f64,
        #[serde(default)]
        min: f64,
        #[serde(default = "default_number_max")]
        max: f64,
        #[serde(default = "default_number_step")]
        step: f64,
        #[serde(default)]
        unit: Option<String>,
    },
    Select {
        #[serde(default)]
        default: String,
        #[serde(default)]
        options: Vec<SelectChoice>,
    },
}

fn default_number_max() -> f64 {
    100.0
}

fn default_number_step() -> f64 {
    1.0
}

impl SettingKind {
    pub fn default_value(&self) -> SettingValue {
        match self {
            Self::Toggle { default } => SettingValue::Bool(*default),
            Self::Text { default, .. } => SettingValue::String(default.clone()),
            Self::Number { default, .. } => {
                if default.fract() == 0.0 {
                    SettingValue::Integer(*default as i64)
                } else {
                    SettingValue::Float(*default)
                }
            }
            Self::Select { default, .. } => SettingValue::String(default.clone()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingOption {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(flatten)]
    pub kind: SettingKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingValue {
    Bool(bool),
    Integer(i64),
    Float(f64),
    String(String),
}

impl SettingValue {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Integer(v) => Some(*v),
            Self::Float(v) => Some(*v as i64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(v) => Some(*v),
            Self::Integer(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(v) => Some(v.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SettingsMap(pub BTreeMap<String, SettingValue>);

impl SettingsMap {
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub fn from_map(map: BTreeMap<String, SettingValue>) -> Self {
        Self(map)
    }

    pub fn insert(&mut self, key: impl Into<String>, value: SettingValue) {
        self.0.insert(key.into(), value);
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.0.get(key).and_then(SettingValue::as_bool)
    }

    pub fn get_u32(&self, key: &str) -> Option<u32> {
        self.0
            .get(key)
            .and_then(SettingValue::as_i64)
            .and_then(|v| u32::try_from(v).ok())
    }

    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.0.get(key).and_then(SettingValue::as_f64)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.0
            .get(key)
            .and_then(SettingValue::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginConfigEntry {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub settings: BTreeMap<String, SettingValue>,
}

fn default_true() -> bool {
    true
}

impl Default for PluginConfigEntry {
    fn default() -> Self {
        Self {
            enabled: true,
            settings: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedFile {
    pub original_url: String,
    pub download_url: String,
    pub filename: String,
    pub relative_dir: Option<PathBuf>,
    pub size: Option<u64>,
    pub headers: Vec<(String, String)>,
    pub cipher: StreamCipher,
    pub checksum: Option<ChecksumSpec>,
    pub mirror_urls: Vec<String>,
    pub supports_resume: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedResult {
    pub package_name: Option<String>,
    pub files: Vec<ResolvedFile>,
}

#[derive(Debug, Clone)]
pub struct CrawledLink {
    pub url: String,
    pub filename: String,
    pub relative_dir: Option<PathBuf>,
    pub size: Option<u64>,
    pub status: LinkStatus,
    pub message: Option<String>,
    pub checksum: Option<ChecksumSpec>,
}

#[derive(Debug, Clone)]
pub struct CrawlResult {
    pub package_name: Option<String>,
    pub links: Vec<CrawledLink>,
}

#[derive(Debug, Clone)]
pub struct LinkCheckResult {
    pub status: LinkStatus,
    pub filename: Option<String>,
    pub size: Option<u64>,
    pub message: Option<String>,
}

#[derive(Clone)]
pub struct PluginContext {
    pub client: reqwest::Client,
    pub settings: SettingsMap,
}

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("File or folder not found / offline: {0}")]
    NotFound(String),
    #[error("Decryption / key error: {0}")]
    Crypto(String),
    #[error("Password required or incorrect")]
    PasswordRequired,
    #[error("Rate limited: {0}")]
    RateLimited(String),
    #[error("{0}")]
    Other(String),
}

#[async_trait]
pub trait SitePlugin: Send + Sync {
    fn meta(&self) -> PluginMeta;

    fn settings_schema(&self) -> Vec<SettingOption> {
        Vec::new()
    }

    /// Higher priority wins when multiple plugins can handle the same URL.
    /// Specialized hosters use `100`; the `direct` fallback uses `0`.
    fn priority(&self) -> i32 {
        100
    }

    fn can_handle(&self, url: &str) -> bool;

    fn is_folder_url(&self, _url: &str) -> bool {
        false
    }

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError>;

    async fn crawl(&self, url: &str, ctx: &PluginContext) -> Result<CrawlResult, PluginError> {
        let res = self.check_link(url, ctx).await?;
        let fallback_name = url
            .split('/')
            .next_back()
            .and_then(|s| s.split('?').next())
            .filter(|s| !s.is_empty())
            .map(model::sanitize_filename)
            .unwrap_or_else(|| "download.bin".to_string());
        Ok(CrawlResult {
            package_name: None,
            links: vec![CrawledLink {
                url: url.to_string(),
                filename: res.filename.unwrap_or(fallback_name),
                relative_dir: None,
                size: res.size,
                status: res.status,
                message: res.message,
                checksum: None,
            }],
        })
    }

    async fn resolve(
        &self,
        url: &str,
        password: Option<&str>,
        ctx: &PluginContext,
    ) -> Result<ResolvedResult, PluginError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_map_and_defaults() {
        let opt = SettingOption {
            key: "api_key".into(),
            label: "API Key".into(),
            description: None,
            kind: SettingKind::Text {
                default: String::new(),
                placeholder: Some("Enter key".into()),
                secret: true,
            },
        };
        assert_eq!(
            opt.kind.default_value(),
            SettingValue::String(String::new())
        );

        let mut map = SettingsMap::new();
        map.insert("token", SettingValue::String("  abc  ".into()));
        map.insert("empty", SettingValue::String("   ".into()));
        map.insert("conns", SettingValue::Integer(4));
        assert_eq!(map.get_str("token"), Some("abc"));
        assert_eq!(map.get_str("empty"), None);
        assert_eq!(map.get_u32("conns"), Some(4));
    }
}
