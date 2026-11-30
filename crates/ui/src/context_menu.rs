use std::path::PathBuf;

use iced::{Element, Point, Size};
use uuid::Uuid;

use cadence_component::{MenuEntry, icons};
use cadence_font::Font;
use cadence_theme::ThemeConfig;

use crate::message::Message;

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

pub fn render_context_menu<'a>(
    menu: &'a ContextMenuState,
    theme_cfg: &'a ThemeConfig,
    font: impl Into<Font>,
    window_size: Size,
) -> Element<'a, Message> {
    let entries = build_context_menu_entries(&menu.target);
    cadence_component::render_context_menu(
        menu.position,
        entries,
        theme_cfg,
        font,
        window_size,
        Message::ContextMenu(ContextMenuAction::Close),
    )
}

fn build_context_menu_entries<'a>(target: &'a ContextMenuTarget) -> Vec<MenuEntry<'a, Message>> {
    let mut entries = Vec::new();

    match target {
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
            entries.push(MenuEntry::header(filename.as_str()));
            entries.push(MenuEntry::separator());

            if *can_pause {
                entries.push(MenuEntry::item(
                    icons::PAUSE_SVG,
                    "Pause",
                    Message::ContextMenu(ContextMenuAction::PauseItem(*id)),
                ));
            } else if *can_start {
                entries.push(MenuEntry::item(
                    icons::PLAY_SVG,
                    "Start",
                    Message::ContextMenu(ContextMenuAction::StartItem(*id)),
                ));
            }

            if !*is_completed {
                entries.push(MenuEntry::item(
                    icons::PLAY_SVG,
                    "Force start",
                    Message::ContextMenu(ContextMenuAction::ForceStartItem(*id)),
                ));
            }

            entries.push(MenuEntry::item(
                icons::REFRESH_SVG,
                "Reset download",
                Message::ContextMenu(ContextMenuAction::ResetItem(*id)),
            ));

            if *is_completed {
                entries.push(MenuEntry::separator());
                entries.push(MenuEntry::item(
                    icons::OPEN_SVG,
                    "Open file",
                    Message::ContextMenu(ContextMenuAction::OpenFile(dest_path.clone())),
                ));
                if *is_archive {
                    entries.push(MenuEntry::item(
                        icons::ARCHIVE_SVG,
                        "Extract archive",
                        Message::ContextMenu(ContextMenuAction::ExtractItem(*id)),
                    ));
                }
            }

            entries.push(MenuEntry::item(
                icons::FOLDER_SVG,
                "Reveal in folder",
                Message::ContextMenu(ContextMenuAction::RevealInFolder(dest_path.clone())),
            ));

            if !original_url.is_empty() {
                entries.push(MenuEntry::item(
                    icons::CLIPBOARD_SVG,
                    "Copy URL",
                    Message::ContextMenu(ContextMenuAction::CopyUrl(original_url.clone())),
                ));
            }

            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::item(
                icons::TRASH_SVG,
                "Remove from list",
                Message::ContextMenu(ContextMenuAction::RemoveItem(*id, false)),
            ));
            entries.push(MenuEntry::danger_item(
                icons::TRASH_SVG,
                "Delete file from disk",
                Message::ContextMenu(ContextMenuAction::RemoveItem(*id, true)),
            ));
        }

        ContextMenuTarget::DownloadPackage { id, name, save_dir } => {
            entries.push(MenuEntry::header(name.as_str()));
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::item(
                icons::PLAY_SVG,
                "Start all",
                Message::ContextMenu(ContextMenuAction::StartPackage(*id)),
            ));
            entries.push(MenuEntry::item(
                icons::PAUSE_SVG,
                "Pause all",
                Message::ContextMenu(ContextMenuAction::PausePackage(*id)),
            ));
            entries.push(MenuEntry::item(
                icons::FOLDER_SVG,
                "Open folder",
                Message::ContextMenu(ContextMenuAction::RevealInFolder(save_dir.clone())),
            ));
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::item(
                icons::TRASH_SVG,
                "Remove package",
                Message::ContextMenu(ContextMenuAction::RemovePackage(*id, false)),
            ));
            entries.push(MenuEntry::danger_item(
                icons::TRASH_SVG,
                "Delete package files",
                Message::ContextMenu(ContextMenuAction::RemovePackage(*id, true)),
            ));
        }

        ContextMenuTarget::QueueLink {
            pkg_id,
            link_id,
            filename,
            url,
        } => {
            entries.push(MenuEntry::header(filename.as_str()));
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::item(
                icons::CLIPBOARD_SVG,
                "Copy URL",
                Message::ContextMenu(ContextMenuAction::CopyUrl(url.clone())),
            ));
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::danger_item(
                icons::TRASH_SVG,
                "Remove from queue",
                Message::ContextMenu(ContextMenuAction::QueueRemoveLink(*pkg_id, *link_id)),
            ));
        }

        ContextMenuTarget::QueuePackage {
            pkg_id,
            name,
            save_dir,
            link_count,
            selected_count,
        } => {
            entries.push(MenuEntry::header(name.as_str()));
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::item(
                icons::DOWNLOAD_SVG,
                if *selected_count > 0 {
                    format!("Start downloads ({selected_count})")
                } else {
                    "Start downloads".to_string()
                },
                Message::ContextMenu(ContextMenuAction::QueueStartPackage(*pkg_id)),
            ));
            if *selected_count < *link_count {
                entries.push(MenuEntry::item(
                    icons::CHECK_SVG,
                    "Select all",
                    Message::ContextMenu(ContextMenuAction::QueueSelectAll(*pkg_id)),
                ));
            }
            if *selected_count > 0 {
                entries.push(MenuEntry::item(
                    icons::CHECK_SVG,
                    "Deselect all",
                    Message::ContextMenu(ContextMenuAction::QueueDeselectAll(*pkg_id)),
                ));
            }
            entries.push(MenuEntry::item(
                icons::FOLDER_SVG,
                "Open folder",
                Message::ContextMenu(ContextMenuAction::RevealInFolder(save_dir.clone())),
            ));
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::danger_item(
                icons::TRASH_SVG,
                "Remove package",
                Message::ContextMenu(ContextMenuAction::QueueRemovePackage(*pkg_id)),
            ));
        }
    }

    entries
}
