use std::path::PathBuf;

use iced::widget::{column, container, mouse_area, row, Space, Widget};
use iced::{Alignment, Color, Element, Length, Point, Size};
use uuid::Uuid;

use crate::{button, icons, styles, text};
use theme::ThemeConfig;

const CONTEXT_MENU_WIDTH: f32 = 220.0;
const ITEM_HEIGHT: f32 = 24.0;

#[derive(Clone, Debug)]
pub struct ContextMenuState {
    pub position: Point,
    pub target: ContextMenuTarget,
}

#[derive(Clone, Debug)]
pub enum ContextMenuTarget {
    DownloadItem {
        id: Uuid,
        filename: String,
        dest_path: PathBuf,
        can_start: bool,
        can_pause: bool,
        is_completed: bool,
        is_archive: bool,
        original_url: String,
    },
    DownloadPackage {
        id: Uuid,
        name: String,
        save_dir: PathBuf,
    },
    QueueLink {
        pkg_id: Uuid,
        link_id: Uuid,
        filename: String,
        url: String,
    },
    QueuePackage {
        pkg_id: Uuid,
        name: String,
        save_dir: PathBuf,
        link_count: usize,
        selected_count: usize,
    },
}

#[derive(Clone, Debug)]
pub enum ContextMenuAction {
    Close,
    // Download item actions
    StartItem(Uuid),
    ForceStartItem(Uuid),
    PauseItem(Uuid),
    ResetItem(Uuid),
    ExtractItem(Uuid),
    OpenFile(PathBuf),
    RevealInFolder(PathBuf),
    CopyUrl(String),
    RemoveItem(Uuid, bool),
    // Download package actions
    StartPackage(Uuid),
    PausePackage(Uuid),
    RemovePackage(Uuid, bool),
    // Queue actions
    QueueStartPackage(Uuid),
    QueueSelectAll(Uuid),
    QueueDeselectAll(Uuid),
    QueueRemoveLink(Uuid, Uuid),
    QueueRemovePackage(Uuid),
}

fn truncate_str(s: &str, max_len: usize) -> String {
    if s.chars().count() > max_len {
        let truncated: String = s.chars().take(max_len).collect();
        format!("{truncated}…")
    } else {
        s.to_string()
    }
}

fn menu_header<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: font::Font,
    label: &str,
) -> Element<'a, M> {
    container(
        text(font, truncate_str(label, 26))
            .size(font.px(11.0))
            .wrapping(iced::widget::text::Wrapping::None)
            .color(theme_cfg.text_muted),
    )
    .padding([3, 8])
    .width(Length::Fill)
    .boxed()
}

fn menu_separator<'a, M: 'a>(theme_cfg: &'a ThemeConfig) -> Element<'a, M> {
    container(crate::border_vert(1.0, theme_cfg.border))
        .padding([2, 0])
        .boxed()
}

fn menu_item<'a, M: Clone + 'static>(
    theme_cfg: &'a ThemeConfig,
    font: font::Font,
    icon_svg: &'static str,
    label: impl Into<String>,
    on_press: M,
    is_danger: bool,
) -> Element<'a, M> {
    let icon_color = if is_danger {
        Color::from_rgb(0.95, 0.35, 0.35)
    } else {
        theme_cfg.text_muted
    };

    let content = row![
        icons::icon(icon_svg, 12.0, icon_color),
        Space::new().width(6),
        text(font, label.into())
            .size(font.px(12.0))
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill);

    button(content)
        .padding([3, 8])
        .height(Length::Fixed(ITEM_HEIGHT))
        .width(Length::Fill)
        .style(styles::context_menu_item(theme_cfg, is_danger))
        .on_press(on_press)
        .boxed()
}

pub fn render_context_menu<'a, M: Clone + 'static>(
    menu: &'a ContextMenuState,
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    window_size: Size,
    on_action: impl Fn(ContextMenuAction) -> M + Copy + 'a,
) -> Element<'a, M> {
    let font = font.into();

    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(on_action(ContextMenuAction::Close))
    .on_right_press(on_action(ContextMenuAction::Close));

    let mut main_items = column![]
        .spacing(1)
        .width(Length::Fixed(CONTEXT_MENU_WIDTH));

    match &menu.target {
        ContextMenuTarget::DownloadItem {
            id,
            filename,
            dest_path,
            can_start,
            can_pause,
            is_completed,
            is_archive,
            original_url,
        } => {
            main_items = main_items.push(menu_header(theme_cfg, font, filename));
            main_items = main_items.push(menu_separator(theme_cfg));

            if *can_pause {
                main_items = main_items.push(menu_item(
                    theme_cfg,
                    font,
                    icons::PAUSE_SVG,
                    "Pause",
                    on_action(ContextMenuAction::PauseItem(*id)),
                    false,
                ));
            } else if *can_start {
                main_items = main_items.push(menu_item(
                    theme_cfg,
                    font,
                    icons::PLAY_SVG,
                    "Start",
                    on_action(ContextMenuAction::StartItem(*id)),
                    false,
                ));
            }

            if !*is_completed {
                main_items = main_items.push(menu_item(
                    theme_cfg,
                    font,
                    icons::PLAY_SVG,
                    "Force start",
                    on_action(ContextMenuAction::ForceStartItem(*id)),
                    false,
                ));
            }

            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::REFRESH_SVG,
                "Reset download",
                on_action(ContextMenuAction::ResetItem(*id)),
                false,
            ));

            if *is_completed {
                main_items = main_items.push(menu_separator(theme_cfg));
                main_items = main_items.push(menu_item(
                    theme_cfg,
                    font,
                    icons::OPEN_SVG,
                    "Open file",
                    on_action(ContextMenuAction::OpenFile(dest_path.clone())),
                    false,
                ));
                if *is_archive {
                    main_items = main_items.push(menu_item(
                        theme_cfg,
                        font,
                        icons::ARCHIVE_SVG,
                        "Extract archive",
                        on_action(ContextMenuAction::ExtractItem(*id)),
                        false,
                    ));
                }
            }

            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::FOLDER_SVG,
                "Reveal in folder",
                on_action(ContextMenuAction::RevealInFolder(dest_path.clone())),
                false,
            ));

            if !original_url.is_empty() {
                main_items = main_items.push(menu_item(
                    theme_cfg,
                    font,
                    icons::CLIPBOARD_SVG,
                    "Copy URL",
                    on_action(ContextMenuAction::CopyUrl(original_url.clone())),
                    false,
                ));
            }

            main_items = main_items.push(menu_separator(theme_cfg));
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::TRASH_SVG,
                "Remove from list",
                on_action(ContextMenuAction::RemoveItem(*id, false)),
                false,
            ));
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::TRASH_SVG,
                "Delete file from disk",
                on_action(ContextMenuAction::RemoveItem(*id, true)),
                true,
            ));
        }
        ContextMenuTarget::DownloadPackage { id, name, save_dir } => {
            main_items = main_items.push(menu_header(theme_cfg, font, name));
            main_items = main_items.push(menu_separator(theme_cfg));

            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::PLAY_SVG,
                "Start all",
                on_action(ContextMenuAction::StartPackage(*id)),
                false,
            ));
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::PAUSE_SVG,
                "Pause all",
                on_action(ContextMenuAction::PausePackage(*id)),
                false,
            ));
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::FOLDER_SVG,
                "Open folder",
                on_action(ContextMenuAction::RevealInFolder(save_dir.clone())),
                false,
            ));
            main_items = main_items.push(menu_separator(theme_cfg));
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::TRASH_SVG,
                "Remove package",
                on_action(ContextMenuAction::RemovePackage(*id, false)),
                false,
            ));
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::TRASH_SVG,
                "Delete package files",
                on_action(ContextMenuAction::RemovePackage(*id, true)),
                true,
            ));
        }
        ContextMenuTarget::QueueLink {
            pkg_id,
            link_id,
            filename,
            url,
        } => {
            main_items = main_items.push(menu_header(theme_cfg, font, filename));
            main_items = main_items.push(menu_separator(theme_cfg));

            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::CLIPBOARD_SVG,
                "Copy URL",
                on_action(ContextMenuAction::CopyUrl(url.clone())),
                false,
            ));
            main_items = main_items.push(menu_separator(theme_cfg));
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::TRASH_SVG,
                "Remove from queue",
                on_action(ContextMenuAction::QueueRemoveLink(*pkg_id, *link_id)),
                true,
            ));
        }
        ContextMenuTarget::QueuePackage {
            pkg_id,
            name,
            save_dir,
            link_count,
            selected_count,
        } => {
            main_items = main_items.push(menu_header(theme_cfg, font, name));
            main_items = main_items.push(menu_separator(theme_cfg));

            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::DOWNLOAD_SVG,
                if *selected_count > 0 {
                    format!("Start downloads ({selected_count})")
                } else {
                    "Start downloads".to_string()
                },
                on_action(ContextMenuAction::QueueStartPackage(*pkg_id)),
                false,
            ));
            if *selected_count < *link_count {
                main_items = main_items.push(menu_item(
                    theme_cfg,
                    font,
                    icons::CHECK_SVG,
                    "Select all",
                    on_action(ContextMenuAction::QueueSelectAll(*pkg_id)),
                    false,
                ));
            }
            if *selected_count > 0 {
                main_items = main_items.push(menu_item(
                    theme_cfg,
                    font,
                    icons::CHECK_SVG,
                    "Deselect all",
                    on_action(ContextMenuAction::QueueDeselectAll(*pkg_id)),
                    false,
                ));
            }
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::FOLDER_SVG,
                "Open folder",
                on_action(ContextMenuAction::RevealInFolder(save_dir.clone())),
                false,
            ));
            main_items = main_items.push(menu_separator(theme_cfg));
            main_items = main_items.push(menu_item(
                theme_cfg,
                font,
                icons::TRASH_SVG,
                "Remove package",
                on_action(ContextMenuAction::QueueRemovePackage(*pkg_id)),
                true,
            ));
        }
    }

    let main_box = container(main_items)
        .padding([4, 4])
        .style(styles::context_menu_container(theme_cfg));

    let px = menu.position.x;
    let py = menu.position.y;
    let clamped_x = px
        .min((window_size.width - CONTEXT_MENU_WIDTH - 16.0).max(8.0))
        .max(8.0);
    let estimated_height = 240.0;
    let clamped_y = py
        .min((window_size.height - estimated_height).max(8.0))
        .max(8.0);

    let positioned_menu = column![
        Space::new().height(clamped_y),
        row![Space::new().width(clamped_x), main_box],
    ];

    iced::widget::stack([backdrop.boxed(), positioned_menu.boxed()]).boxed()
}
