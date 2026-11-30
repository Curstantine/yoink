mod connection;
mod downloads;
mod general;
mod logs;
mod plugins;
mod sidebar;
mod updates;

pub use cadence_component::settings::tokens::*;

use iced::widget::{Widget, container, row, scrollable};
use iced::{Element, Length};

use cadence_component::styles;
use cadence_font::Font;
use cadence_theme::ThemeConfig;

use config::{AppConfig, SettingsTab};
use model::{HistoryEntry, LogEntry, LogLevel};
use plugin::PluginSnapshot;

use crate::message::Message;

pub struct SettingsContext<'a> {
    pub active_tab: SettingsTab,
    pub cfg: &'a AppConfig,
    pub theme_names: &'a [String],
    pub font_families: &'a [String],
    pub new_password_input: &'a str,
    pub logs: &'a [LogEntry],
    pub log_filter: Option<LogLevel>,
    pub history: &'a [HistoryEntry],
    pub plugin_snapshots: &'a [PluginSnapshot],
    pub plugin_test_url: &'a str,
    pub plugin_test_result: Option<&'a str>,
    pub update_status: &'a updater::UpdateStatus,
}

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<Font>,
    ctx: SettingsContext<'a>,
) -> Element<'a, Message> {
    let font = font.into();
    let sidebar_el = sidebar::view(theme_cfg, font, ctx.active_tab, ctx.update_status);

    let content = match ctx.active_tab {
        SettingsTab::General => general::view(theme_cfg, font, &ctx),
        SettingsTab::Downloads => downloads::view(theme_cfg, font, &ctx),
        SettingsTab::Connection => connection::view(theme_cfg, font, &ctx),
        SettingsTab::Plugins => plugins::view(theme_cfg, font, &ctx),
        SettingsTab::Logs => logs::view(theme_cfg, font, &ctx),
    };

    let main_panel = scrollable(container(content).padding(PAGE_PADDING).width(Length::Fill))
        .id(iced::widget::Id::new("settings_scroll"))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(styles::scrollable_style(theme_cfg));

    row![sidebar_el, main_panel]
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}
