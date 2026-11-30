use iced::widget::{Space, Widget, column, container, row};
use iced::{Alignment, Element, Length};

use cadence_component::{border_hori, button, icons, styles, text};
use cadence_font::Font;
use cadence_theme::ThemeConfig;

use config::SettingsTab;

use crate::message::Message;

use super::*;

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: Font,
    active_tab: SettingsTab,
    update_status: &'a updater::UpdateStatus,
) -> Element<'a, Message> {
    let sidebar_title = column![
        text(font, "Preferences")
            .size(font.px(11.0))
            .color(theme_cfg.primary),
        text(font, "System configuration")
            .size(font.px(11.0))
            .color(theme_cfg.text_muted),
    ]
    .spacing(SIDEBAR_HEADER_SPACING)
    .padding(SIDEBAR_PADDING);

    let nav_item =
        |tab: SettingsTab, icon_svg: &'static str, title: &'static str, subtitle: &'static str| {
            let is_active = active_tab == tab;
            let color = if is_active {
                theme_cfg.primary
            } else {
                theme_cfg.text
            };

            button(
                row![
                    icons::icon(icon_svg, 16.0, color),
                    Space::new().width(SPACE_LG),
                    column![
                        text(font, title).size(font.px(13.0)).color(color),
                        text(font, subtitle)
                            .size(font.px(10.0))
                            .color(theme_cfg.text_muted),
                    ]
                    .spacing(SIDEBAR_ITEM_SPACING),
                ]
                .align_y(Alignment::Center),
            )
            .padding(SIDEBAR_PADDING)
            .width(Length::Fill)
            .style(styles::settings_nav_button(theme_cfg, is_active))
            .on_press(Message::SelectSettingsTab(tab))
        };

    let update_section = updates::view_update_section(theme_cfg, font, update_status);

    let nav_col = column![
        sidebar_title,
        nav_item(
            SettingsTab::General,
            icons::SETTINGS_SVG,
            "General",
            "Theme, fonts, automation & tray",
        ),
        nav_item(
            SettingsTab::Downloads,
            icons::DOWNLOAD_SVG,
            "Downloads",
            "Folders, chunks & extract",
        ),
        nav_item(
            SettingsTab::Connection,
            icons::SHIELD_SVG,
            "Connection",
            "Speed limit & proxy",
        ),
        nav_item(
            SettingsTab::Plugins,
            icons::PLUG_SVG,
            "Plugins",
            "Site hosters & custom rules",
        ),
        nav_item(
            SettingsTab::Logs,
            icons::LIST_VIEW_SVG,
            "Logs & History",
            "Activity logs & completed",
        ),
        Space::new().height(Length::Fill),
        update_section,
    ]
    .width(SIDEBAR_WIDTH)
    .height(Length::Fill);

    container(row![nav_col, border_hori(1.0, theme_cfg.border)])
        .width(Length::Fixed(SIDEBAR_WIDTH + 1.0))
        .height(Length::Fill)
        .style(styles::sidebar_container(theme_cfg))
        .boxed()
}
