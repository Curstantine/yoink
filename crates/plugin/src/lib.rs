use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use model::{sanitize_filename, LinkStatus, ProxyConfig, ProxyMode, StreamCipher};
use regex::Regex;
use reqwest::Proxy;
use serde::Deserialize;
use tracing::{info, warn};
use url::Url;
use yoink_plugin_sdk::{
    CrawlResult, LinkCheckResult, PluginConfigEntry, PluginContext, PluginError, PluginMeta,
    ResolvedFile, ResolvedResult, SettingOption, SettingValue, SettingsMap, SitePlugin,
};

#[derive(Debug, Clone)]
pub struct PluginSnapshot {
    pub meta: PluginMeta,
    pub settings_schema: Vec<SettingOption>,
    pub enabled: bool,
    pub is_custom: bool,
}

#[derive(Debug, Deserialize)]
struct TomlPluginRule {
    id: String,
    name: String,
    #[serde(default = "default_version")]
    version: String,
    #[serde(default)]
    description: String,
    domains: Vec<String>,
    url_pattern: String,
    #[serde(default = "default_conns")]
    default_max_connections: u32,
    #[serde(default)]
    headers: Vec<(String, String)>,
}

fn default_version() -> String {
    "0.1.0".to_string()
}

fn default_conns() -> u32 {
    4
}

struct CustomTomlPlugin {
    meta: PluginMeta,
    pattern: Regex,
    headers: Vec<(String, String)>,
}

#[async_trait]
impl SitePlugin for CustomTomlPlugin {
    fn meta(&self) -> PluginMeta {
        self.meta.clone()
    }

    fn priority(&self) -> i32 {
        50
    }

    fn can_handle(&self, url: &str) -> bool {
        self.pattern.is_match(url)
    }

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError> {
        let mut req = ctx.client.head(url);
        for (k, v) in &self.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let resp = req.send().await?;
        let filename = Url::parse(url)
            .ok()
            .and_then(|u| {
                u.path_segments()
                    .and_then(|s| s.filter(|p| !p.is_empty()).next_back())
                    .map(sanitize_filename)
            });
        Ok(LinkCheckResult {
            status: if resp.status().is_success() {
                LinkStatus::Online
            } else {
                LinkStatus::Offline
            },
            filename,
            size: resp.content_length(),
            message: (!resp.status().is_success()).then(|| format!("HTTP {}", resp.status())),
        })
    }

    async fn resolve(
        &self,
        url: &str,
        _password: Option<&str>,
        ctx: &PluginContext,
    ) -> Result<ResolvedResult, PluginError> {
        let mut req = ctx.client.head(url);
        for (k, v) in &self.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let resp = req.send().await?;
        let final_url = resp.url().to_string();
        let size = resp.content_length();
        let filename = Url::parse(&final_url)
            .ok()
            .and_then(|u| {
                u.path_segments()
                    .and_then(|s| s.filter(|p| !p.is_empty()).next_back())
                    .map(sanitize_filename)
            })
            .unwrap_or_else(|| "download.bin".to_string());
        Ok(ResolvedResult {
            package_name: None,
            files: vec![ResolvedFile {
                original_url: url.to_string(),
                download_url: final_url,
                filename,
                relative_dir: None,
                size,
                headers: self.headers.clone(),
                cipher: StreamCipher::None,
                checksum: None,
                mirror_urls: Vec::new(),
                supports_resume: true,
            }],
        })
    }
}

struct RegisteredPlugin {
    plugin: Arc<dyn SitePlugin>,
    is_custom: bool,
}

#[derive(Clone)]
pub struct PluginManager {
    plugins: Arc<RwLock<Vec<RegisteredPlugin>>>,
    configs: Arc<RwLock<BTreeMap<String, PluginConfigEntry>>>,
    client: Arc<RwLock<reqwest::Client>>,
}

impl Default for PluginManager {
    fn default() -> Self {
        Self::new(&ProxyConfig::default(), &BTreeMap::new())
    }
}

impl PluginManager {
    pub fn new(
        proxy: &ProxyConfig,
        configs: &BTreeMap<String, PluginConfigEntry>,
    ) -> Self {
        let mut list: Vec<RegisteredPlugin> = vec![
            RegisteredPlugin {
                plugin: Arc::new(yoink_plugin_mega::MegaPlugin::default()),
                is_custom: false,
            },
            RegisteredPlugin {
                plugin: Arc::new(yoink_plugin_gofile::GofilePlugin::default()),
                is_custom: false,
            },
            RegisteredPlugin {
                plugin: Arc::new(yoink_plugin_pixeldrain::PixeldrainPlugin),
                is_custom: false,
            },
            RegisteredPlugin {
                plugin: Arc::new(yoink_plugin_mediafire::MediafirePlugin),
                is_custom: false,
            },
            RegisteredPlugin {
                plugin: Arc::new(yoink_plugin_github::GithubPlugin),
                is_custom: false,
            },
            RegisteredPlugin {
                plugin: Arc::new(yoink_plugin_direct::DirectPlugin),
                is_custom: false,
            },
        ];

        Self::load_custom_rules_from_dir(path::user_plugins_dir(), &mut list);
        list.sort_by(|a, b| b.plugin.priority().cmp(&a.plugin.priority()));

        Self {
            plugins: Arc::new(RwLock::new(list)),
            configs: Arc::new(RwLock::new(configs.clone())),
            client: Arc::new(RwLock::new(build_http_client(proxy))),
        }
    }

    fn load_custom_rules_from_dir(dir: &Path, out: &mut Vec<RegisteredPlugin>) {
        if !dir.is_dir() {
            return;
        }
        for entry in walkdir::WalkDir::new(dir)
            .max_depth(2)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(p) else {
                continue;
            };
            match toml::from_str::<TomlPluginRule>(&text) {
                Ok(rule) => match Regex::new(&rule.url_pattern) {
                    Ok(pattern) => {
                        info!("Loaded custom site rule '{}' from {:?}", rule.id, p);
                        out.push(RegisteredPlugin {
                            plugin: Arc::new(CustomTomlPlugin {
                                meta: PluginMeta {
                                    id: rule.id,
                                    name: rule.name,
                                    version: rule.version,
                                    description: rule.description,
                                    domains: rule.domains,
                                    default_max_connections: rule.default_max_connections,
                                    supports_folders: false,
                                    supports_resume: true,
                                },
                                pattern,
                                headers: rule.headers,
                            }),
                            is_custom: true,
                        });
                    }
                    Err(e) => warn!("Invalid url_pattern in {:?}: {e}", p),
                },
                Err(e) => warn!("Failed to parse custom plugin {:?}: {e}", p),
            }
        }
    }

    pub fn update_proxy(&self, proxy: &ProxyConfig) {
        if let Ok(mut guard) = self.client.write() {
            *guard = build_http_client(proxy);
        }
    }

    pub fn update_configs(&self, configs: &BTreeMap<String, PluginConfigEntry>) {
        if let Ok(mut guard) = self.configs.write() {
            *guard = configs.clone();
        }
    }

    pub fn http_client(&self) -> reqwest::Client {
        self.client.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn snapshots(&self) -> Vec<PluginSnapshot> {
        let plugins = self.plugins.read().expect("plugins lock");
        let configs = self.configs.read().expect("configs lock");
        plugins
            .iter()
            .map(|entry| {
                let meta = entry.plugin.meta();
                let enabled = configs.get(&meta.id).map(|c| c.enabled).unwrap_or(true);
                PluginSnapshot {
                    settings_schema: entry.plugin.settings_schema(),
                    meta,
                    enabled,
                    is_custom: entry.is_custom,
                }
            })
            .collect()
    }

    pub fn match_plugin(&self, url: &str) -> Option<Arc<dyn SitePlugin>> {
        let plugins = self.plugins.read().expect("plugins lock");
        let configs = self.configs.read().expect("configs lock");
        for entry in plugins.iter() {
            let id = entry.plugin.meta().id;
            let enabled = configs.get(&id).map(|c| c.enabled).unwrap_or(true);
            if enabled && entry.plugin.can_handle(url) {
                return Some(entry.plugin.clone());
            }
        }
        None
    }

    pub fn context_for(&self, plugin: &dyn SitePlugin) -> PluginContext {
        let meta = plugin.meta();
        let schema = plugin.settings_schema();
        let configs = self.configs.read().expect("configs lock");
        let saved = configs.get(&meta.id).map(|c| &c.settings);
        let mut map = BTreeMap::new();
        for opt in &schema {
            map.insert(opt.key.clone(), opt.kind.default_value());
        }
        if let Some(saved_map) = saved {
            for (k, v) in saved_map {
                map.insert(k.clone(), v.clone());
            }
        }
        PluginContext {
            client: self.http_client(),
            settings: SettingsMap::from_map(map),
        }
    }

    pub fn max_connections_for_plugin(&self, plugin_id: &str) -> u32 {
        let plugins = self.plugins.read().expect("plugins lock");
        plugins
            .iter()
            .find(|p| p.plugin.meta().id == plugin_id)
            .map(|p| p.plugin.meta().default_max_connections)
            .unwrap_or(4)
    }

    pub async fn check_link(
        &self,
        url: &str,
    ) -> Result<(PluginMeta, LinkCheckResult), PluginError> {
        let plugin = self
            .match_plugin(url)
            .ok_or_else(|| PluginError::InvalidUrl(format!("No enabled plugin handles {url}")))?;
        let ctx = self.context_for(plugin.as_ref());
        let res = plugin.check_link(url, &ctx).await?;
        Ok((plugin.meta(), res))
    }

    pub fn is_folder_url(&self, url: &str) -> bool {
        self.match_plugin(url)
            .is_some_and(|p| p.is_folder_url(url))
    }

    pub async fn crawl_url(
        &self,
        url: &str,
    ) -> Result<(PluginMeta, CrawlResult), PluginError> {
        let plugin = self
            .match_plugin(url)
            .ok_or_else(|| PluginError::InvalidUrl(format!("No enabled plugin handles {url}")))?;
        let ctx = self.context_for(plugin.as_ref());
        let res = plugin.crawl(url, &ctx).await?;
        Ok((plugin.meta(), res))
    }

    pub async fn resolve_url(
        &self,
        url: &str,
        password: Option<&str>,
    ) -> Result<(PluginMeta, ResolvedResult), PluginError> {
        let plugin = self
            .match_plugin(url)
            .ok_or_else(|| PluginError::InvalidUrl(format!("No enabled plugin handles {url}")))?;
        let ctx = self.context_for(plugin.as_ref());
        let res = plugin.resolve(url, password, &ctx).await?;
        Ok((plugin.meta(), res))
    }
}

pub fn build_http_client(proxy: &ProxyConfig) -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Yoink/0.1")
        .connect_timeout(Duration::from_secs(20))
        .pool_max_idle_per_host(8);

    if proxy.mode != ProxyMode::None && !proxy.host.trim().is_empty() && proxy.port > 0 {
        let scheme = match proxy.mode {
            ProxyMode::Http => "http",
            ProxyMode::Socks5 => "socks5h",
            ProxyMode::None => "http",
        };
        let proxy_url = format!("{scheme}://{}:{}", proxy.host.trim(), proxy.port);
        if let Ok(mut p) = Proxy::all(&proxy_url) {
            if let (Some(u), Some(pw)) = (&proxy.username, &proxy.password) {
                if !u.is_empty() {
                    p = p.basic_auth(u, pw);
                }
            }
            builder = builder.proxy(p);
        }
    }

    builder.build().unwrap_or_default()
}

pub fn extract_urls_from_text(text: &str) -> Vec<String> {
    let Ok(re) = Regex::new(r#"https?://[^\s<>"'`]+"#) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for m in re.find_iter(text) {
        let cleaned = m.as_str().trim_end_matches(|c: char| {
            matches!(c, ')' | ']' | '}' | ',' | '.' | ';' | '\'' | '"' | '!')
        });
        if Url::parse(cleaned).is_ok() && seen.insert(cleaned.to_string()) {
            out.push(cleaned.to_string());
        }
    }
    out
}

pub fn host_from_url(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".to_string())
}

pub fn merge_plugin_setting(
    configs: &mut BTreeMap<String, PluginConfigEntry>,
    plugin_id: &str,
    key: &str,
    value: SettingValue,
) {
    configs
        .entry(plugin_id.to_string())
        .or_default()
        .settings
        .insert(key.to_string(), value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_urls_and_routing_priority() {
        let text = "Check https://mega.nz/file/abc#xyz, and https://gofile.io/d/12345. Also https://mega.nz/file/abc#xyz!";
        let urls = extract_urls_from_text(text);
        assert_eq!(
            urls,
            vec![
                "https://mega.nz/file/abc#xyz",
                "https://gofile.io/d/12345"
            ]
        );

        let mgr = PluginManager::default();
        assert_eq!(
            mgr.match_plugin("https://mega.nz/file/abc#xyz")
                .unwrap()
                .meta()
                .id,
            "mega"
        );
        assert_eq!(
            mgr.match_plugin("https://gofile.io/d/12345")
                .unwrap()
                .meta()
                .id,
            "gofile"
        );
        assert_eq!(
            mgr.match_plugin("https://pixeldrain.com/u/123")
                .unwrap()
                .meta()
                .id,
            "pixeldrain"
        );
        assert_eq!(
            mgr.match_plugin("https://example.com/archive.zip")
                .unwrap()
                .meta()
                .id,
            "direct"
        );
    }
}
