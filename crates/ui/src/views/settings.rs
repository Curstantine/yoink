use iced::widget::{container, row, scrollable, Widget};
use iced::{Element, Length, Padding};

use crate::message::Message;
use component::styles;
use config::{AppConfig, SettingsTab};
use model::{HistoryEntry, LogEntry, LogLevel};
use plugin::PluginSnapshot;
use theme::ThemeConfig;

mod connection;
mod downloads;
mod general;
mod logs;
mod plugins;
mod sidebar;
mod updates;

pub const PAGE_SPACING: f32 = 18.0;
pub const PAGE_PADDING: Padding = Padding {
    top: 18.0,
    right: 24.0,
    bottom: 38.0,
    left: 24.0,
};

pub const SIDEBAR_WIDTH: f32 = 220.0;
pub const SIDEBAR_PADDING: [f32; 2] = [8.0, 12.0];
pub const SIDEBAR_HEADER_SPACING: f32 = 2.0;
pub const SIDEBAR_ITEM_SPACING: f32 = 1.0;

pub const CARD_SPACING: f32 = 4.0;
pub const SECTION_SPACING: f32 = 12.0;
pub const FORM_FIELD_SPACING: f32 = 4.0;
pub const CHIP_ROW_SPACING: f32 = 4.0;

pub const BUTTON_PADDING_SM: [f32; 2] = [4.0, 8.0];
pub const BUTTON_PADDING_MD: [f32; 2] = [6.0, 12.0];
pub const INPUT_PADDING: [f32; 2] = [5.0, 8.0];
pub const ROW_ITEM_PADDING: [f32; 2] = [5.0, 8.0];
pub const EMPTY_STATE_PADDING: f32 = 20.0;
pub const PREVIEW_BOX_PADDING: f32 = 12.0;

pub const SPACE_SM: f32 = 4.0;
pub const SPACE_MD: f32 = 6.0;
pub const SPACE_LG: f32 = 10.0;

pub const TOGGLER_SIZE: f32 = 14.0;
pub const SETTING_DROPDOWN_WIDTH: f32 = 250.0;
pub const SETTING_SLIDER_WIDTH: f32 = 160.0;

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
    font: impl Into<font::Font>,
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
