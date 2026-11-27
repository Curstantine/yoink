use iced::{theme::palette::Seed, Color, Theme};
use serde::{Deserialize, Serialize};

use crate::{
    colors::{hex_color, opt_hex_color},
    radius::BorderRadiusConfig,
};

pub const DEFAULT_THEME_NAME: &str = "Dark";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub name: String,
    #[serde(with = "hex_color")]
    pub background: Color,
    #[serde(with = "hex_color")]
    pub surface: Color,
    #[serde(with = "hex_color")]
    pub surface_hover: Color,
    #[serde(with = "hex_color")]
    pub border: Color,
    #[serde(with = "hex_color")]
    pub primary: Color,
    #[serde(with = "hex_color")]
    pub accent: Color,
    #[serde(with = "hex_color")]
    pub text: Color,
    #[serde(with = "hex_color")]
    pub text_muted: Color,
    #[serde(with = "hex_color")]
    pub success: Color,
    #[serde(default, with = "opt_hex_color")]
    pub warning: Option<Color>,
    #[serde(with = "hex_color")]
    pub danger: Color,
    #[serde(default, with = "opt_hex_color")]
    pub progress_fill: Option<Color>,
    #[serde(default, with = "opt_hex_color")]
    pub progress_track: Option<Color>,
    #[serde(default, alias = "radius")]
    pub border_radius: BorderRadiusConfig,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        let theme_str = include_str!("../../../themes/dark.toml");
        toml::from_str(theme_str).unwrap()
    }
}

impl ThemeConfig {
    pub fn warning_color(&self) -> Color {
        self.warning.unwrap_or(self.accent)
    }

    pub fn progress_fill_color(&self) -> Color {
        self.progress_fill.unwrap_or(self.primary)
    }

    pub fn progress_track_color(&self) -> Color {
        self.progress_track.unwrap_or(self.surface_hover)
    }

    fn to_seed(&self) -> Seed {
        Seed {
            background: self.background,
            text: self.text,
            primary: self.primary,
            success: self.success,
            warning: self.warning_color(),
            danger: self.danger,
        }
    }

    pub(crate) fn to_iced_theme(&self) -> Theme {
        Theme::custom(self.name.clone(), self.to_seed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_theme_toml_roundtrip() {
        let original = ThemeConfig::default();
        let toml_str = toml::to_string(&original).expect("Serialization failed");
        let deserialized: ThemeConfig = toml::from_str(&toml_str).expect("Deserialization failed");

        assert_eq!(original.name, deserialized.name);
        assert_eq!(original.background, deserialized.background);
        assert_eq!(original.primary, deserialized.primary);
        assert_eq!(original.border_radius, deserialized.border_radius);
    }
}
