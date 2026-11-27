use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use model::{
    AfterAllAction, ConflictPolicy, DownloadFilter, DownloadSortField, ExtractConfig, ProxyConfig,
    SortDirection,
};
use serde::{Deserialize, Serialize};
use tracing::{error, info};
use yoink_plugin_sdk::PluginConfigEntry;

pub const WINDOW_MIN_WIDTH: f32 = 960.0;
pub const WINDOW_MIN_HEIGHT: f32 = 620.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ViewTab {
    #[default]
    Downloads,
    LinkGrabber,
    Plugins,
    Settings,
}

impl ViewTab {
    pub const NAV_TABS: [ViewTab; 3] = [
        ViewTab::Downloads,
        ViewTab::LinkGrabber,
        ViewTab::Plugins,
    ];

    pub const ALL: [ViewTab; 4] = [
        ViewTab::Downloads,
        ViewTab::LinkGrabber,
        ViewTab::Plugins,
        ViewTab::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Downloads => "Downloads",
            Self::LinkGrabber => "LinkGrabber",
            Self::Plugins => "Plugins",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Downloads,
    Connection,
    Logs,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 4] = [
        SettingsTab::General,
        SettingsTab::Downloads,
        SettingsTab::Connection,
        SettingsTab::Logs,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Downloads => "Downloads",
            Self::Connection => "Connection & Proxy",
            Self::Logs => "Logs & History",
        }
    }
}

fn default_download_dir() -> PathBuf {
    path::default_downloads_dir().to_path_buf()
}

fn default_true() -> bool {
    true
}

fn default_max_concurrent() -> u32 {
    3
}

fn default_max_chunks() -> u32 {
    4
}

fn default_max_per_host() -> u32 {
    2
}

fn default_max_retries() -> u32 {
    3
}

fn default_retry_delay() -> u64 {
    5
}

fn default_theme_name() -> String {
    theme::DEFAULT_THEME_NAME.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_download_dir")]
    pub default_download_dir: PathBuf,
    #[serde(default = "default_true")]
    pub create_package_subfolder: bool,
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent_downloads: u32,
    #[serde(default = "default_max_chunks")]
    pub max_chunks_per_download: u32,
    #[serde(default = "default_max_per_host")]
    pub max_downloads_per_host: u32,
    #[serde(default)]
    pub speed_limit_enabled: bool,
    #[serde(default)]
    pub speed_limit_kbps: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_retry_delay")]
    pub retry_delay_secs: u64,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    #[serde(default)]
    pub clipboard_monitor_enabled: bool,
    #[serde(default)]
    pub auto_start_downloads: bool,
    #[serde(default)]
    pub after_all_action: AfterAllAction,
    #[serde(default)]
    pub proxy: ProxyConfig,
    #[serde(default)]
    pub extract: ExtractConfig,
    #[serde(default)]
    pub post_download_command: Option<String>,
    #[serde(default = "default_theme_name")]
    pub theme_name: String,
    #[serde(default = "default_true")]
    pub custom_titlebar: bool,
    #[serde(default)]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub fonts: font::FontConfig,
    #[serde(default)]
    pub plugins: BTreeMap<String, PluginConfigEntry>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_download_dir: default_download_dir(),
            create_package_subfolder: true,
            max_concurrent_downloads: 3,
            max_chunks_per_download: 4,
            max_downloads_per_host: 2,
            speed_limit_enabled: false,
            speed_limit_kbps: 2048,
            max_retries: 3,
            retry_delay_secs: 5,
            conflict_policy: ConflictPolicy::AutoRename,
            clipboard_monitor_enabled: false,
            auto_start_downloads: false,
            after_all_action: AfterAllAction::DoNothing,
            proxy: ProxyConfig::default(),
            extract: ExtractConfig::default(),
            post_download_command: None,
            theme_name: default_theme_name(),
            custom_titlebar: true,
            minimize_to_tray: false,
            fonts: font::FontConfig::default(),
            plugins: BTreeMap::new(),
        }
    }
}

impl AppConfig {
    pub fn effective_speed_limit_bps(&self) -> u64 {
        if self.speed_limit_enabled && self.speed_limit_kbps > 0 {
            self.speed_limit_kbps * 1024
        } else {
            0
        }
    }

    pub fn load() -> Self {
        Self::load_from_path(path::config_file())
    }

    pub fn load_from_path(p: &Path) -> Self {
        if p.exists() {
            if let Ok(content) = std::fs::read_to_string(p) {
                match toml::from_str::<Self>(&content) {
                    Ok(cfg) => return cfg,
                    Err(e) => error!("Failed to parse config.toml: {e}"),
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        self.save_to_path(path::config_file());
    }

    pub fn save_to_path(&self, p: &Path) {
        match toml::to_string_pretty(self) {
            Ok(content) => {
                if let Err(e) = path::atomic_write(p, &content) {
                    error!("Failed to save config to {:?}: {e}", p);
                } else {
                    info!("Saved config to {:?}", p);
                }
            }
            Err(e) => error!("Failed to serialize config: {e}"),
        }
    }
}

fn default_window_width() -> f32 {
    1180.0
}

fn default_window_height() -> f32 {
    740.0
}

fn default_inspector_height() -> f32 {
    210.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppState {
    #[serde(default)]
    pub active_tab: ViewTab,
    #[serde(default)]
    pub settings_tab: SettingsTab,
    #[serde(default = "default_window_width")]
    pub window_width: f32,
    #[serde(default = "default_window_height")]
    pub window_height: f32,
    #[serde(default)]
    pub inspector_open: bool,
    #[serde(default = "default_inspector_height")]
    pub inspector_height: f32,
    #[serde(default)]
    pub download_filter: DownloadFilter,
    #[serde(default)]
    pub sort_field: DownloadSortField,
    #[serde(default)]
    pub sort_dir: SortDirection,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            active_tab: ViewTab::Downloads,
            settings_tab: SettingsTab::General,
            window_width: default_window_width(),
            window_height: default_window_height(),
            inspector_open: true,
            inspector_height: default_inspector_height(),
            download_filter: DownloadFilter::All,
            sort_field: DownloadSortField::Added,
            sort_dir: SortDirection::Ascending,
        }
    }
}

impl AppState {
    pub fn load() -> Self {
        Self::load_from_path(path::state_file())
    }

    pub fn load_from_path(p: &Path) -> Self {
        if p.exists() {
            if let Ok(content) = std::fs::read_to_string(p) {
                match toml::from_str::<Self>(&content) {
                    Ok(mut st) => {
                        st.window_width = st.window_width.max(WINDOW_MIN_WIDTH);
                        st.window_height = st.window_height.max(WINDOW_MIN_HEIGHT);
                        return st;
                    }
                    Err(e) => error!("Failed to parse state.toml: {e}"),
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        self.save_to_path(path::state_file());
    }

    pub fn save_to_path(&self, p: &Path) {
        if let Ok(content) = toml::to_string_pretty(self) {
            let _ = path::atomic_write(p, &content);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_roundtrip() {
        let mut cfg = AppConfig::default();
        cfg.max_concurrent_downloads = 5;
        cfg.speed_limit_enabled = true;
        cfg.speed_limit_kbps = 4096;
        cfg.theme_name = "Nord".to_string();

        let tmp = std::env::temp_dir().join(format!("yoink_cfg_test_{}.toml", std::process::id()));
        cfg.save_to_path(&tmp);
        let loaded = AppConfig::load_from_path(&tmp);
        assert_eq!(cfg, loaded);
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn test_state_roundtrip() {
        let mut st = AppState::default();
        st.active_tab = ViewTab::LinkGrabber;
        st.window_width = 1400.0;
        let tmp = std::env::temp_dir().join(format!("yoink_st_test_{}.toml", std::process::id()));
        st.save_to_path(&tmp);
        let loaded = AppState::load_from_path(&tmp);
        assert_eq!(st, loaded);
        let _ = std::fs::remove_file(tmp);
    }
}
