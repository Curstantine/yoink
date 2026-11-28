use std::path::PathBuf;

use chrono::{DateTime, Local};
use iced::widget::{column, container, row, Space, Widget};
use iced::{Alignment, Border, Element, Length};

use crate::message::Message;
use component::{self, badge, button, chip, icons, styles, text};
use model::{format_bytes, LogEntry, LogLevel};
use theme::ThemeConfig;

use super::*;

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: font::Font,
    ctx: &SettingsContext<'a>,
) -> Element<'a, Message> {
    let header = component::settings_header(
        theme_cfg,
        font,
        "Activity logs & history",
        Some("Inspect download events, retries, extractions, and completed file history"),
    );

    let filter_bar = row![
        chip(
            theme_cfg,
            font,
            "All",
            ctx.log_filter.is_none(),
            Message::LogFilterChanged(None),
        ),
        chip(
            theme_cfg,
            font,
            "Info",
            ctx.log_filter == Some(LogLevel::Info),
            Message::LogFilterChanged(Some(LogLevel::Info)),
        ),
        chip(
            theme_cfg,
            font,
            "Warn",
            ctx.log_filter == Some(LogLevel::Warn),
            Message::LogFilterChanged(Some(LogLevel::Warn)),
        ),
        chip(
            theme_cfg,
            font,
            "Error",
            ctx.log_filter == Some(LogLevel::Error),
            Message::LogFilterChanged(Some(LogLevel::Error)),
        ),
        Space::new().width(Length::Fill),
        button(
            row![
                icons::icon(icons::TRASH_SVG, 12.0, theme_cfg.text_muted),
                Space::new().width(SPACE_MD),
                text(font, "Clear logs")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .align_y(Alignment::Center),
        )
        .padding(BUTTON_PADDING_SM)
        .style(styles::ghost_button(theme_cfg, false))
        .on_press(Message::ClearLogs),
    ]
    .spacing(CHIP_ROW_SPACING)
    .align_y(Alignment::Center);

    let filtered_logs: Vec<&LogEntry> = ctx
        .logs
        .iter()
        .rev()
        .filter(|l| ctx.log_filter.map(|f| l.level == f).unwrap_or(true))
        .take(150)
        .collect();

    let logs_content: Element<'a, Message> = if filtered_logs.is_empty() {
        container(
            text(font, "No log entries match the selected filter.")
                .size(font.px(12.0))
                .color(theme_cfg.text_muted),
        )
        .padding(EMPTY_STATE_PADDING)
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .style(move |_theme| container::Style {
            background: Some(iced::Background::Color(theme_cfg.surface)),
            border: Border {
                radius: theme_cfg.border_radius.sm,
                color: theme_cfg.border,
                width: 1.0,
            },
            ..Default::default()
        })
        .boxed()
    } else {
        let mut col = column![].spacing(CHIP_ROW_SPACING);
        for entry in filtered_logs {
            let (lvl_label, lvl_color) = match entry.level {
                LogLevel::Info => ("INFO", theme_cfg.success),
                LogLevel::Warn => ("WARN", theme_cfg.warning_color()),
                LogLevel::Error => ("ERROR", theme_cfg.danger),
            };
            let ts = DateTime::from_timestamp(entry.timestamp, 0)
                .map(|dt| dt.with_timezone(&Local).format("%H:%M:%S").to_string())
                .unwrap_or_default();
            col = col.push(
                container(
                    row![
                        text(font, ts)
                            .size(font.px(11.0))
                            .color(theme_cfg.text_muted),
                        badge(theme_cfg, font, lvl_label, lvl_color),
                        text(font, format!("[{}]", entry.source))
                            .size(font.px(11.0))
                            .color(theme_cfg.accent),
                        text(font, entry.message.clone())
                            .size(font.px(11.5))
                            .color(theme_cfg.text),
                    ]
                    .spacing(SPACE_MD)
                    .align_y(Alignment::Center),
                )
                .padding(ROW_ITEM_PADDING)
                .width(Length::Fill)
                .style(styles::table_row_container(theme_cfg, false))
                .boxed(),
            );
        }
        col.boxed()
    };

    let logs_card = component::settings_card(
        theme_cfg,
        font,
        "Activity logs",
        column![filter_bar, logs_content]
            .spacing(SECTION_SPACING)
            .boxed(),
    );

    let history_toolbar = row![
        text(font, format!("{} recorded download(s)", ctx.history.len()))
            .size(font.px(11.5))
            .color(theme_cfg.text_muted),
        Space::new().width(Length::Fill),
        button(
            row![
                icons::icon(icons::TRASH_SVG, 12.0, theme_cfg.danger),
                Space::new().width(SPACE_MD),
                text(font, "Clear history")
                    .size(font.px(11.5))
                    .color(theme_cfg.danger),
            ]
            .align_y(Alignment::Center),
        )
        .padding(BUTTON_PADDING_SM)
        .style(styles::ghost_button(theme_cfg, false))
        .on_press(Message::ClearHistory),
    ]
    .align_y(Alignment::Center);

    let history_content: Element<'a, Message> = if ctx.history.is_empty() {
        container(
            text(font, "No completed downloads recorded yet.")
                .size(font.px(12.0))
                .color(theme_cfg.text_muted),
        )
        .padding(EMPTY_STATE_PADDING)
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .style(move |_theme| container::Style {
            background: Some(iced::Background::Color(theme_cfg.surface)),
            border: Border {
                radius: theme_cfg.border_radius.sm,
                color: theme_cfg.border,
                width: 1.0,
            },
            ..Default::default()
        })
        .boxed()
    } else {
        let mut col = column![].spacing(CHIP_ROW_SPACING);
        for item in ctx.history.iter().take(100) {
            let p = PathBuf::from(&item.save_path);
            col = col.push(
                container(
                    row![
                        column![
                            text(font, item.filename.clone())
                                .size(font.px(12.0))
                                .color(theme_cfg.text),
                            text(
                                font,
                                format!("{}  •  {}", item.host, format_bytes(item.total_bytes))
                            )
                            .size(font.px(10.5))
                            .color(theme_cfg.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(icons::icon(icons::FOLDER_SVG, 13.0, theme_cfg.text))
                            .padding(BUTTON_PADDING_SM)
                            .style(styles::ghost_button(theme_cfg, false))
                            .on_press(Message::RevealItemInFolder(p)),
                    ]
                    .spacing(SPACE_MD)
                    .align_y(Alignment::Center),
                )
                .padding(ROW_ITEM_PADDING)
                .width(Length::Fill)
                .style(move |_theme| container::Style {
                    background: Some(iced::Background::Color(theme_cfg.surface)),
                    border: Border {
                        radius: theme_cfg.border_radius.sm,
                        color: theme_cfg.border,
                        width: 1.0,
                    },
                    ..Default::default()
                })
                .boxed(),
            );
        }
        col.boxed()
    };

    let history_card = component::settings_card(
        theme_cfg,
        font,
        "Completed history",
        column![history_toolbar, history_content]
            .spacing(SECTION_SPACING)
            .boxed(),
    );

    column![header, logs_card, history_card]
        .spacing(PAGE_SPACING)
        .boxed()
}
