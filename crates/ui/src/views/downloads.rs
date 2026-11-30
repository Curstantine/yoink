use iced::widget::{
    Space, Widget, column, container, mouse_area, progress_bar, row, scrollable, text_input,
};
use iced::{Alignment, Color, Element, Length, Padding};

use cadence_component::{button, chip, empty_state, icons, styles, text};
use cadence_font::Font;
use cadence_theme::ThemeConfig;

use model::{
    DownloadFilter, DownloadItem, DownloadPackage, DownloadStatus, format_bytes, format_eta,
    format_speed,
};

use crate::context_menu::ContextMenuTarget;
use crate::message::Message;

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<Font>,
    packages: &'a [DownloadPackage],
    search: &'a str,
    filter: DownloadFilter,
) -> Element<'a, Message> {
    let font = font.into();

    let toolbar = row![
        button(
            row![
                icons::icon(icons::PLAY_SVG, 13.0, theme_cfg.text),
                text(font, "Start")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::ghost_button(theme_cfg, false))
        .on_press(Message::StartAll),
        button(
            row![
                icons::icon(icons::PAUSE_SVG, 13.0, theme_cfg.text),
                text(font, "Pause")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::ghost_button(theme_cfg, false))
        .on_press(Message::PauseAll),
        button(
            row![
                icons::icon(icons::STOP_SVG, 13.0, theme_cfg.text),
                text(font, "Stop").size(font.px(11.5)).color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::ghost_button(theme_cfg, false))
        .on_press(Message::StopAll),
        button(
            row![
                icons::icon(icons::CHECK_DOUBLE_SVG, 13.0, theme_cfg.text),
                text(font, "Clear Done")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::ghost_button(theme_cfg, false))
        .on_press(Message::ClearCompleted),
        Space::new().width(Length::Fill),
        text_input("Filter downloads...", search)
            .on_input(Message::DownloadsSearchChanged)
            .padding([4, 8])
            .size(font.px(12.0))
            .width(Length::Fixed(210.0))
            .style(styles::search_input_style(theme_cfg)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut filter_row = row![].spacing(4).align_y(Alignment::Center);
    for f in DownloadFilter::ALL {
        filter_row = filter_row.push(chip(
            theme_cfg,
            font,
            f.label(),
            filter == f,
            Message::DownloadsFilterChanged(f),
        ));
    }

    let query = search.trim().to_ascii_lowercase();
    let mut list_col = column![].spacing(8);
    let mut visible_count = 0usize;

    for pkg in packages {
        let matching_items: Vec<&DownloadItem> = pkg
            .items
            .iter()
            .filter(|i| {
                filter.matches(&i.status)
                    && (query.is_empty()
                        || i.filename.to_ascii_lowercase().contains(&query)
                        || i.host.to_ascii_lowercase().contains(&query)
                        || pkg.name.to_ascii_lowercase().contains(&query))
            })
            .collect();

        if matching_items.is_empty() {
            continue;
        }
        visible_count += matching_items.len();

        let chevron = if pkg.expanded {
            icons::CHEVRON_DOWN_SVG
        } else {
            icons::CHEVRON_RIGHT_SVG
        };
        let pkg_prog = pkg.progress();
        let pkg_size_str = match pkg.total_bytes() {
            Some(tot) if tot > 0 => {
                format!(
                    "{} / {}",
                    format_bytes(pkg.downloaded_bytes()),
                    format_bytes(tot)
                )
            }
            _ => format_bytes(pkg.downloaded_bytes()),
        };

        let pkg_primary_action = if pkg.items.iter().any(|i| i.status.can_pause()) {
            button(icons::icon(icons::PAUSE_SVG, 13.0, theme_cfg.text))
                .padding(5)
                .style(styles::icon_control_button(theme_cfg))
                .on_press(Message::PausePackage(pkg.id))
                .boxed()
        } else if pkg.items.iter().any(|i| i.status.can_start()) {
            button(icons::icon(icons::PLAY_SVG, 13.0, theme_cfg.text))
                .padding(5)
                .style(styles::icon_control_button(theme_cfg))
                .on_press(Message::StartPackage(pkg.id))
                .boxed()
        } else {
            button(icons::icon(icons::FOLDER_SVG, 13.0, theme_cfg.text))
                .padding(5)
                .style(styles::icon_control_button(theme_cfg))
                .on_press(Message::RevealItemInFolder(pkg.save_dir.clone()))
                .boxed()
        };

        let pkg_header = mouse_area(
            container(
                row![
                    button(icons::icon(chevron, 14.0, theme_cfg.text_muted))
                        .padding(5)
                        .style(styles::icon_control_button(theme_cfg))
                        .on_press(Message::TogglePackageExpanded(pkg.id)),
                    column![
                        row![
                            text(font, pkg.name.clone())
                                .size(font.px(12.5))
                                .color(theme_cfg.text),
                            Space::new().width(8),
                            text(font, pkg.status_label())
                                .size(font.px(11.0))
                                .color(theme_cfg.accent),
                        ]
                        .align_y(Alignment::Center),
                        text(
                            font,
                            format!(
                                "{} file(s)  •  {}  •  {}",
                                pkg.items.len(),
                                pkg_size_str,
                                pkg.save_dir.to_string_lossy()
                            )
                        )
                        .size(font.px(10.5))
                        .color(theme_cfg.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::FillPortion(4)),
                    column![
                        progress_bar(0.0..=1.0, pkg_prog)
                            .girth(5.0)
                            .style(styles::progress_bar_style(theme_cfg)),
                        row![
                            text(font, format!("{:.0}%", pkg_prog * 100.0))
                                .size(font.px(10.5))
                                .color(theme_cfg.text_muted),
                            Space::new().width(Length::Fill),
                            text(font, format_speed(pkg.combined_speed_bps()))
                                .size(font.px(10.5))
                                .color(theme_cfg.text),
                        ]
                    ]
                    .spacing(3)
                    .width(Length::Fixed(170.0)),
                    Space::new().width(Length::Fixed(64.0)),
                    row![
                        pkg_primary_action,
                        button(icons::icon(icons::TRASH_SVG, 13.0, theme_cfg.danger))
                            .padding(5)
                            .style(styles::icon_control_button(theme_cfg))
                            .on_press(Message::RemovePackage(pkg.id, false)),
                    ]
                    .spacing(2),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(styles::card_container(theme_cfg)),
        )
        .on_right_press(Message::OpenContextMenu(
            ContextMenuTarget::DownloadPackage {
                id: pkg.id,
                name: pkg.name.clone(),
                save_dir: pkg.save_dir.clone(),
            },
        ))
        .boxed();

        let mut pkg_block = column![pkg_header].spacing(3);
        if pkg.expanded {
            for item in matching_items {
                pkg_block = pkg_block.push(render_item_row(theme_cfg, font, item));
            }
        }
        list_col = list_col.push(pkg_block);
    }

    let main_list: Element<'a, Message> = if visible_count == 0 {
        container(empty_state(
            theme_cfg,
            font,
            "No downloads yet",
            "Open Queue to paste URLs, or enable Clipboard Monitor to grab links automatically.",
        ))
        .padding([0, 12])
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
    } else {
        scrollable(
            container(list_col)
                .padding(Padding {
                    top: 0.0,
                    right: 12.0,
                    bottom: 16.0,
                    left: 12.0,
                })
                .width(Length::Fill),
        )
        .style(styles::scrollable_style(theme_cfg))
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
    };

    let page = column![
        container(toolbar).padding([0, 12]).width(Length::Fill),
        container(filter_row).padding([0, 12]).width(Length::Fill),
        main_list,
    ]
    .spacing(8)
    .padding(Padding {
        top: 8.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    page.boxed()
}

fn status_color(theme_cfg: &ThemeConfig, status: &DownloadStatus) -> Color {
    match status {
        DownloadStatus::Downloading | DownloadStatus::Resolving => theme_cfg.primary,
        DownloadStatus::Completed | DownloadStatus::Extracted => theme_cfg.success,
        DownloadStatus::Extracting => theme_cfg.accent,
        DownloadStatus::Paused | DownloadStatus::Queued => theme_cfg.warning,
        DownloadStatus::Failed(_) | DownloadStatus::Cancelled => theme_cfg.danger,
    }
}

fn render_item_row<'a>(
    theme_cfg: &'a ThemeConfig,
    font: Font,
    item: &'a DownloadItem,
) -> Element<'a, Message> {
    let st_color = status_color(theme_cfg, &item.status);
    let prog = item.progress();
    let size_text = match item.total_bytes {
        Some(t) if t > 0 => format!(
            "{} / {}",
            format_bytes(item.downloaded_bytes),
            format_bytes(t)
        ),
        _ => format_bytes(item.downloaded_bytes),
    };
    let eta_text = item
        .eta_secs()
        .map(format_eta)
        .unwrap_or_else(|| "—".to_string());

    let primary_action = if item.status.can_pause() {
        button(icons::icon(icons::PAUSE_SVG, 13.0, theme_cfg.text))
            .padding(4)
            .style(styles::icon_control_button(theme_cfg))
            .on_press(Message::PauseItem(item.id))
            .boxed()
    } else if item.status.can_start() {
        button(icons::icon(icons::PLAY_SVG, 13.0, theme_cfg.text))
            .padding(4)
            .style(styles::icon_control_button(theme_cfg))
            .on_press(Message::StartItem(item.id))
            .boxed()
    } else {
        button(icons::icon(icons::FOLDER_SVG, 13.0, theme_cfg.text))
            .padding(4)
            .style(styles::icon_control_button(theme_cfg))
            .on_press(Message::RevealItemInFolder(item.dest_path()))
            .boxed()
    };

    let row_content = container(
        row![
            column![
                text(font, item.filename.clone())
                    .size(font.px(12.0))
                    .color(theme_cfg.text),
                text(
                    font,
                    match &item.status {
                        DownloadStatus::Failed(err) => format!("{}  •  {err}", item.host),
                        _ => format!("{}  •  {} chunk(s)", item.host, item.chunks.len().max(1)),
                    }
                )
                .size(font.px(10.5))
                .color(if matches!(item.status, DownloadStatus::Failed(_)) {
                    theme_cfg.danger
                } else {
                    theme_cfg.text_muted
                }),
            ]
            .spacing(2)
            .width(Length::FillPortion(4)),
            text(font, size_text)
                .size(font.px(11.0))
                .color(theme_cfg.text_muted)
                .width(Length::Fixed(130.0)),
            column![
                progress_bar(0.0..=1.0, prog)
                    .girth(5.0)
                    .style(styles::progress_bar_style_with_color(theme_cfg, st_color)),
                row![
                    text(font, format!("{:.1}%", prog * 100.0))
                        .size(font.px(10.0))
                        .color(theme_cfg.text_muted),
                    Space::new().width(Length::Fill),
                    text(font, format_speed(item.speed_bps))
                        .size(font.px(10.0))
                        .color(theme_cfg.text),
                ],
            ]
            .spacing(2)
            .width(Length::Fixed(170.0)),
            text(font, eta_text)
                .size(font.px(11.0))
                .color(theme_cfg.text_muted)
                .width(Length::Fixed(64.0)),
            row![
                primary_action,
                button(icons::icon(icons::TRASH_SVG, 13.0, theme_cfg.danger))
                    .padding(4)
                    .style(styles::icon_control_button(theme_cfg))
                    .on_press(Message::RemoveItem(item.id, false)),
            ]
            .spacing(2),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([6, 10])
    .width(Length::Fill)
    .style(styles::table_row_container(theme_cfg, false));

    let is_completed = matches!(
        item.status,
        DownloadStatus::Completed | DownloadStatus::Extracted
    );
    let is_archive = extractor::detect_archive(std::path::Path::new(&item.filename)).is_some();

    mouse_area(row_content)
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::DownloadItem {
            id: item.id,
            filename: item.filename.clone(),
            dest_path: item.dest_path(),
            can_start: item.status.can_start(),
            can_pause: item.status.can_pause(),
            is_completed,
            is_archive,
            original_url: item.original_url.clone(),
        }))
        .boxed()
}
