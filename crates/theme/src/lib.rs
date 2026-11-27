use std::{collections::HashMap, fs, path::Path};

use iced::Theme;
use tracing::{info, warn};

pub use crate::config::{ThemeConfig, DEFAULT_THEME_NAME};

mod colors;
mod config;
mod radius;

#[derive(Debug, Clone)]
pub struct ThemeManager {
    themes: HashMap<String, ThemeConfig>,
    pub active_theme_name: String,
    pub current_config: ThemeConfig,
    cached_theme_names: Vec<String>,
    cached_theme: Theme,
}

impl Default for ThemeManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ThemeManager {
    pub fn new() -> Self {
        let default_config = ThemeConfig::default();
        let mut manager = Self {
            themes: HashMap::new(),
            active_theme_name: DEFAULT_THEME_NAME.to_string(),
            current_config: default_config.clone(),
            cached_theme_names: Vec::new(),
            cached_theme: default_config.to_iced_theme(),
        };

        manager.load_all_themes();
        manager
    }

    pub fn load_all_themes(&mut self) {
        self.themes
            .insert(DEFAULT_THEME_NAME.to_string(), ThemeConfig::default());

        if let Some(bundled) = path::bundled_themes_dir() {
            self.load_from_folder(&bundled);
        }
        self.load_from_folder(path::user_themes_dir());

        if let Some(active) = self.themes.get(&self.active_theme_name) {
            self.current_config = active.clone();
        }
        self.cached_theme = self.current_config.to_iced_theme();

        let mut names: Vec<String> = self.themes.keys().cloned().collect();
        names.sort();
        self.cached_theme_names = names;
    }

    fn load_from_folder(&mut self, folder: &Path) {
        if !folder.is_dir() {
            return;
        }

        for entry in walkdir::WalkDir::new(folder)
            .max_depth(1)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("toml") {
                if let Ok(content) = fs::read_to_string(path) {
                    match toml::from_str::<ThemeConfig>(&content) {
                        Ok(theme) => {
                            info!("Loaded theme '{}' from {:?}", theme.name, path);
                            self.themes.insert(theme.name.clone(), theme);
                        }
                        Err(e) => {
                            warn!("Failed to parse theme file {:?}: {}", path, e);
                        }
                    }
                }
            }
        }
    }

    pub fn set_theme(&mut self, name: &str) -> bool {
        if let Some(theme) = self.themes.get(name) {
            self.active_theme_name = name.to_string();
            self.current_config = theme.clone();
            self.cached_theme = self.current_config.to_iced_theme();
            info!("Switched theme to '{}'", name);
            true
        } else {
            false
        }
    }

    pub fn theme(&self) -> Theme {
        self.cached_theme.clone()
    }

    pub fn theme_names(&self) -> &[String] {
        &self.cached_theme_names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_theme_manager() {
        let mut manager = ThemeManager::new();
        let names = manager.theme_names();

        assert!(names.contains(&DEFAULT_THEME_NAME.to_string()));
        assert_eq!(manager.active_theme_name, DEFAULT_THEME_NAME);
        assert!(manager.set_theme(DEFAULT_THEME_NAME));
        assert!(!manager.set_theme("NonExistentTheme"));
    }
}
