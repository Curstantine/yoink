use iced::widget::{
    column, container, mouse_area, pick_list, row, scrollable, text_input, Space, Widget,
};
use iced::{Alignment, Color, Element, Length, Padding};
use uuid::Uuid;

use crate::message::Message;
use component::{
    badge, border_vert, button, chip, empty_state, icons, styles, text, ChunkProgressBar,
    ContextMenuTarget, ProgressBar,
};
use model::{
    format_bytes, format_eta, format_speed, ChecksumAlgorithm, ChecksumStatus, DownloadFilter,
    DownloadItem, DownloadPackage, DownloadStatus, ExtractStatus, Priority,
};
use theme::ThemeConfig;

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    packages: &'a [DownloadPackage],
    search: &'a str,
    filter: DownloadFilter,
    selected_id: Option<Uuid>,
    inspector_open: bool,
    inspector_checksum_algo: ChecksumAlgorithm,
    inspector_checksum_input: &'a str,
) -> Element<'a, Message> {
    let font = font.into();

    let toolbar = row![
        button(
            row![
                icons::icon(icons::PLAY_SVG, 13.0, theme_cfg.success),
                text(font, "Start All")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::StartAll),
        button(
            row![
                icons::icon(icons::PAUSE_SVG, 13.0, theme_cfg.warning_color()),
                text(font, "Pause All")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::PauseAll),
        button(
            row![
                icons::icon(icons::STOP_SVG, 13.0, theme_cfg.danger),
                text(font, "Stop All")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::StopAll),
        button(
            row![
                icons::icon(icons::CHECK_SVG, 13.0, theme_cfg.text_muted),
                text(font, "Clear Done")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::ClearCompleted),
        Space::new().width(8),
        text_input("Filter downloads...", search)
            .on_input(Message::DownloadsSearchChanged)
            .padding([4, 8])
            .size(font.px(12.0))
            .width(Length::Fixed(210.0))
            .style(styles::search_input_style(theme_cfg)),
        Space::new().width(Length::Fill),
        button(
            text(
                font,
                if inspector_open {
                    "Hide Inspector"
                } else {
                    "Show Inspector"
                }
            )
            .size(font.px(11.0))
            .color(theme_cfg.text),
        )
        .padding([4, 8])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::ToggleInspector),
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

        let pkg_header = mouse_area(
            container(
                row![
                    button(icons::icon(chevron, 14.0, theme_cfg.text_muted))
                        .padding([2, 4])
                        .style(styles::ghost_button(theme_cfg, false))
                        .on_press(Message::TogglePackageExpanded(pkg.id)),
                    icons::icon(icons::FOLDER_SVG, 14.0, theme_cfg.primary),
                    column![
                        row![
                            text(font, pkg.name.clone())
                                .size(font.px(12.5))
                                .color(theme_cfg.text),
                            Space::new().width(8),
                            badge(theme_cfg, font, pkg.status_label(), theme_cfg.accent),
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
                        ProgressBar::new(
                            pkg_prog,
                            theme_cfg.progress_track_color(),
                            theme_cfg.progress_fill_color(),
                        )
                        .height(5.0),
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
                    .width(Length::Fixed(180.0)),
                    row![
                        button(icons::icon(icons::PLAY_SVG, 13.0, theme_cfg.success))
                            .padding([4, 6])
                            .style(styles::ghost_button(theme_cfg, false))
                            .on_press(Message::StartPackage(pkg.id)),
                        button(icons::icon(
                            icons::PAUSE_SVG,
                            13.0,
                            theme_cfg.warning_color()
                        ))
                        .padding([4, 6])
                        .style(styles::ghost_button(theme_cfg, false))
                        .on_press(Message::PausePackage(pkg.id)),
                        button(icons::icon(icons::TRASH_SVG, 13.0, theme_cfg.danger))
                            .padding([4, 6])
                            .style(styles::ghost_button(theme_cfg, false))
                            .on_press(Message::RemovePackage(pkg.id, false)),
                    ]
                    .spacing(2),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(styles::package_row_container(theme_cfg, false)),
        )
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::DownloadPackage {
            id: pkg.id,
            name: pkg.name.clone(),
            save_dir: pkg.save_dir.clone(),
        }))
        .boxed();

        let mut pkg_block = column![pkg_header].spacing(3);
        if pkg.expanded {
            for item in matching_items {
                pkg_block = pkg_block.push(render_item_row(
                    theme_cfg,
                    font,
                    item,
                    selected_id == Some(item.id),
                ));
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

    let mut page = column![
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

    if inspector_open {
        let selected_item = selected_id.and_then(|id| {
            packages
                .iter()
                .flat_map(|p| p.items.iter())
                .find(|i| i.id == id)
        });
        page = page.push(border_vert(1.0, theme_cfg.border));
        page = page.push(render_inspector(
            theme_cfg,
            font,
            selected_item,
            inspector_checksum_algo,
            inspector_checksum_input,
        ));
    }

    page.boxed()
}

fn status_color(theme_cfg: &ThemeConfig, status: &DownloadStatus) -> Color {
    match status {
        DownloadStatus::Downloading | DownloadStatus::Resolving => theme_cfg.primary,
        DownloadStatus::Completed | DownloadStatus::Extracted => theme_cfg.success,
        DownloadStatus::Extracting => theme_cfg.accent,
        DownloadStatus::Paused | DownloadStatus::Queued => theme_cfg.warning_color(),
        DownloadStatus::Failed(_) | DownloadStatus::Cancelled => theme_cfg.danger,
    }
}

fn render_item_row<'a>(
    theme_cfg: &'a ThemeConfig,
    font: font::Font,
    item: &'a DownloadItem,
    is_selected: bool,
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
        button(icons::icon(
            icons::PAUSE_SVG,
            13.0,
            theme_cfg.warning_color(),
        ))
        .padding([4, 6])
        .style(styles::ghost_button(theme_cfg, false))
        .on_press(Message::PauseItem(item.id))
    } else if item.status.can_start() {
        button(icons::icon(icons::PLAY_SVG, 13.0, theme_cfg.success))
            .padding([4, 6])
            .style(styles::ghost_button(theme_cfg, false))
            .on_press(Message::StartItem(item.id))
    } else {
        button(icons::icon(icons::FOLDER_SVG, 13.0, theme_cfg.text))
            .padding([4, 6])
            .style(styles::ghost_button(theme_cfg, false))
            .on_press(Message::RevealItemInFolder(item.dest_path()))
    };

    let row_content = container(
        row![
            Space::new().width(18),
            badge(theme_cfg, font, item.status.label(), st_color),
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
                ProgressBar::new(prog, theme_cfg.progress_track_color(), st_color,).height(5.0),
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
                    .padding([4, 6])
                    .style(styles::ghost_button(theme_cfg, false))
                    .on_press(Message::RemoveItem(item.id, false)),
            ]
            .spacing(2),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([6, 10])
    .width(Length::Fill)
    .style(styles::table_row_container(theme_cfg, is_selected));

    let is_completed = matches!(
        item.status,
        DownloadStatus::Completed | DownloadStatus::Extracted
    );
    let is_archive =
        extractor::detect_archive(std::path::Path::new(&item.filename)).is_some();

    mouse_area(row_content)
        .on_press(Message::SelectDownloadItem(item.id))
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

fn render_inspector<'a>(
    theme_cfg: &'a ThemeConfig,
    font: font::Font,
    selected: Option<&'a DownloadItem>,
    checksum_algo: ChecksumAlgorithm,
    checksum_input: &'a str,
) -> Element<'a, Message> {
    let Some(item) = selected else {
        return container(
            text(
                font,
                "Select a download item to inspect chunks, verify checksums, or extract.",
            )
            .size(font.px(11.5))
            .color(theme_cfg.text_muted),
        )
        .padding([12, 16])
        .width(Length::Fill)
        .height(Length::Fixed(150.0))
        .center_y(Length::Fixed(150.0))
        .boxed();
    };

    let chunk_bar: Element<'a, Message> = if item.chunks.is_empty() {
        text(font, "Chunk map will appear once download starts.")
            .size(font.px(11.0))
            .color(theme_cfg.text_muted)
            .boxed()
    } else {
        ChunkProgressBar::new(
            item.chunks.clone(),
            theme_cfg.progress_track_color(),
            theme_cfg.primary,
            theme_cfg.success,
        )
        .into()
    };

    let cksum_badge = match &item.checksum_status {
        ChecksumStatus::NotChecked => String::new(),
        ChecksumStatus::Verifying => "Verifying...".to_string(),
        ChecksumStatus::Matched => "Checksum Matched".to_string(),
        ChecksumStatus::Mismatch { actual_hex } => format!("Mismatch ({actual_hex})"),
        ChecksumStatus::Error(e) => format!("Error: {e}"),
    };

    let extract_info = match &item.extract_status {
        ExtractStatus::None => "None".to_string(),
        ExtractStatus::Pending => "Pending".to_string(),
        ExtractStatus::Extracting {
            progress,
            current_file,
        } => {
            format!("{:.0}% ({current_file})", progress * 100.0)
        }
        ExtractStatus::Completed {
            extracted_files, ..
        } => {
            format!("Extracted {extracted_files} file(s)")
        }
        ExtractStatus::Failed(e) => format!("Failed: {e}"),
    };

    container(
        column![
            row![
                text(font, format!("Inspector: {}", item.filename))
                    .size(font.px(12.5))
                    .color(theme_cfg.text),
                Space::new().width(10),
                badge(theme_cfg, font, item.plugin_id.clone(), theme_cfg.accent),
                Space::new().width(Length::Fill),
                pick_list(
                    Some(item.priority),
                    Priority::ALL.as_slice(),
                    ToString::to_string,
                )
                .on_select({
                    let id = item.id;
                    move |p| Message::SetItemPriority(id, p)
                })
                .text_size(font.px(11.0))
                .style(styles::pick_list_style(theme_cfg))
                .menu_style(styles::menu_style(theme_cfg)),
                button(
                    text(font, "Force Start")
                        .size(font.px(11.0))
                        .color(theme_cfg.text),
                )
                .padding([4, 8])
                .style(styles::secondary_button(theme_cfg))
                .on_press(Message::ForceStartItem(item.id)),
                button(
                    text(font, "Reset")
                        .size(font.px(11.0))
                        .color(theme_cfg.text),
                )
                .padding([4, 8])
                .style(styles::secondary_button(theme_cfg))
                .on_press(Message::ResetItem(item.id)),
                button(
                    text(font, "Extract Now")
                        .size(font.px(11.0))
                        .color(theme_cfg.text),
                )
                .padding([4, 8])
                .style(styles::secondary_button(theme_cfg))
                .on_press(Message::ExtractItem(item.id)),
                button(
                    text(font, "Open File")
                        .size(font.px(11.0))
                        .color(theme_cfg.text),
                )
                .padding([4, 8])
                .style(styles::secondary_button(theme_cfg))
                .on_press(Message::OpenItemFile(item.dest_path())),
                button(
                    text(font, "Delete File")
                        .size(font.px(11.0))
                        .color(theme_cfg.danger),
                )
                .padding([4, 8])
                .style(styles::danger_button(theme_cfg))
                .on_press(Message::RemoveItem(item.id, true)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            row![
                text(font, format!("URL: {}", item.original_url))
                    .size(font.px(11.0))
                    .color(theme_cfg.text_muted)
                    .width(Length::FillPortion(2)),
                text(font, format!("Extract: {extract_info}"))
                    .size(font.px(11.0))
                    .color(theme_cfg.text_muted)
                    .width(Length::FillPortion(1)),
            ]
            .spacing(12),
            column![
                text(font, format!("Segments ({} chunks)", item.chunks.len()))
                    .size(font.px(11.0))
                    .color(theme_cfg.text_muted),
                chunk_bar,
            ]
            .spacing(4),
            row![
                pick_list(
                    Some(checksum_algo),
                    ChecksumAlgorithm::ALL.as_slice(),
                    ToString::to_string,
                )
                .on_select(Message::InspectorChecksumAlgoChanged)
                .text_size(font.px(11.0))
                .style(styles::pick_list_style(theme_cfg))
                .menu_style(styles::menu_style(theme_cfg)),
                text_input("Paste expected checksum hex...", checksum_input)
                    .on_input(Message::InspectorChecksumInputChanged)
                    .padding([4, 8])
                    .size(font.px(11.5))
                    .width(Length::Fixed(340.0))
                    .style(styles::search_input_style(theme_cfg)),
                button(
                    text(font, "Verify")
                        .size(font.px(11.0))
                        .color(theme_cfg.text),
                )
                .padding([4, 8])
                .style(styles::secondary_button(theme_cfg))
                .on_press(Message::InspectorVerifyChecksum),
                text(font, cksum_badge)
                    .size(font.px(11.0))
                    .color(theme_cfg.primary),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding([10, 14])
    .width(Length::Fill)
    .style(styles::card_container(theme_cfg))
    .boxed()
}
