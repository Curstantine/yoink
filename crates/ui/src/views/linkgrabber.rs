use iced::widget::{
    checkbox, column, container, row, scrollable, text_input, toggler, Space, Widget,
};
use iced::{Alignment, Element, Length};

use crate::message::Message;
use component::{badge, button, empty_state, icons, styles, text};
use model::{format_bytes, GrabbedPackage, LinkStatus};
use theme::ThemeConfig;

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    packages: &'a [GrabbedPackage],
    quick_url: &'a str,
    clipboard_monitor: bool,
) -> Element<'a, Message> {
    let font = font.into();

    let top_bar = row![
        text_input("Paste URLs here to analyze & stage...", quick_url)
            .on_input(Message::GrabberQuickUrlChanged)
            .on_submit(Message::GrabberQuickAdd)
            .padding([6, 10])
            .size(font.px(12.0))
            .width(Length::Fill)
            .style(styles::search_input_style(theme_cfg)),
        button(
            text(font, "Analyze Links")
                .size(font.px(11.5))
                .color(theme_cfg.background),
        )
        .padding([6, 12])
        .style(styles::primary_button(theme_cfg))
        .on_press(Message::GrabberQuickAdd),
        button(
            text(font, "Import .txt")
                .size(font.px(11.5))
                .color(theme_cfg.text),
        )
        .padding([6, 10])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::GrabberImportFile),
        button(
            text(font, "Export .txt")
                .size(font.px(11.5))
                .color(theme_cfg.text),
        )
        .padding([6, 10])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::GrabberExportFile),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let action_bar = row![
        toggler(clipboard_monitor)
            .on_toggle(Message::ToggleClipboardMonitor)
            .size(16)
            .style(styles::toggler_style(theme_cfg)),
        text(font, "Clipboard Monitor")
            .size(font.px(12.0))
            .color(theme_cfg.text),
        Space::new().width(Length::Fill),
        button(
            text(font, "Remove Offline")
                .size(font.px(11.0))
                .color(theme_cfg.text),
        )
        .padding([5, 10])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::GrabberRemoveOffline),
        button(
            text(font, "Clear All")
                .size(font.px(11.0))
                .color(theme_cfg.danger),
        )
        .padding([5, 10])
        .style(styles::danger_button(theme_cfg))
        .on_press(Message::GrabberClearAll),
        button(
            text(font, "Start Selected")
                .size(font.px(11.5))
                .color(theme_cfg.text),
        )
        .padding([5, 12])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::GrabberStartSelected),
        button(
            text(font, "Start All Downloads")
                .size(font.px(11.5))
                .color(theme_cfg.background),
        )
        .padding([5, 14])
        .style(styles::primary_button(theme_cfg))
        .on_press(Message::GrabberStartAll),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let list: Element<'a, Message> = if packages.is_empty() {
        empty_state(
            theme_cfg,
            font,
            "LinkGrabber is empty",
            "Paste links above, click '+ Add Links', or copy URLs while Clipboard Monitor is enabled.",
        )
    } else {
        let mut col = column![].spacing(10);
        for pkg in packages {
            let chevron = if pkg.expanded {
                icons::CHEVRON_DOWN_SVG
            } else {
                icons::CHEVRON_RIGHT_SVG
            };
            let pkg_id = pkg.id;
            let pkg_header = container(
                column![
                    row![
                        button(icons::icon(chevron, 14.0, theme_cfg.text_muted))
                            .padding([2, 4])
                            .style(styles::ghost_button(theme_cfg, false))
                            .on_press(Message::GrabberTogglePackageExpanded(pkg_id)),
                        text_input("Package name", &pkg.name)
                            .on_input(move |s| Message::GrabberPackageNameChanged(pkg_id, s))
                            .padding([4, 8])
                            .size(font.px(12.0))
                            .width(Length::Fixed(220.0))
                            .style(styles::search_input_style(theme_cfg)),
                        button(
                            row![
                                icons::icon(icons::FOLDER_SVG, 12.0, theme_cfg.text),
                                text(font, pkg.save_dir.to_string_lossy().into_owned())
                                    .size(font.px(11.0))
                                    .color(theme_cfg.text_muted),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .padding([4, 8])
                        .style(styles::secondary_button(theme_cfg))
                        .on_press(Message::GrabberPickPackageDir(pkg_id)),
                        text_input(
                            "Archive password",
                            pkg.archive_password.as_deref().unwrap_or(""),
                        )
                        .on_input(move |s| Message::GrabberPackagePasswordChanged(pkg_id, s))
                        .padding([4, 8])
                        .size(font.px(11.0))
                        .width(Length::Fixed(140.0))
                        .style(styles::search_input_style(theme_cfg)),
                        toggler(pkg.auto_extract)
                            .on_toggle(move |v| Message::GrabberPackageAutoExtractToggled(pkg_id, v))
                            .size(14)
                            .style(styles::toggler_style(theme_cfg)),
                        text(font, "Auto-Extract")
                            .size(font.px(11.0))
                            .color(theme_cfg.text_muted),
                        Space::new().width(Length::Fill),
                        text(font, format_bytes(pkg.total_selected_bytes()))
                            .size(font.px(11.5))
                            .color(theme_cfg.text),
                        button(icons::icon(icons::TRASH_SVG, 13.0, theme_cfg.danger))
                            .padding([4, 6])
                            .style(styles::ghost_button(theme_cfg, false))
                            .on_press(Message::GrabberRemovePackage(pkg_id)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(styles::package_row_container(theme_cfg, false));

            let mut pkg_col = column![pkg_header.boxed()].spacing(3);
            if pkg.expanded {
                for link in &pkg.links {
                    let link_id = link.id;
                    let (st_label, st_color) = match &link.status {
                        LinkStatus::Online => ("Online", theme_cfg.success),
                        LinkStatus::Offline => ("Offline", theme_cfg.danger),
                        LinkStatus::Checking => ("Checking", theme_cfg.accent),
                        LinkStatus::Error(_) => ("Error", theme_cfg.danger),
                        LinkStatus::Unknown => ("Unknown", theme_cfg.text_muted),
                    };
                    pkg_col = pkg_col.push(
                        container(
                            row![
                                Space::new().width(16),
                                checkbox(link.selected)
                                    .on_toggle(move |_| Message::GrabberToggleLinkSelected(pkg_id, link_id))
                                    .size(15),
                                badge(theme_cfg, font, st_label, st_color),
                                column![
                                    text(
                                        font,
                                        match &link.relative_dir {
                                            Some(rel) if !rel.as_os_str().is_empty() => {
                                                format!("{}/{}", rel.display(), link.filename)
                                            }
                                            _ => link.filename.clone(),
                                        }
                                    )
                                    .size(font.px(12.0))
                                    .color(theme_cfg.text),
                                    match &link.status {
                                        LinkStatus::Error(err) => text(font, err.clone())
                                            .size(font.px(10.5))
                                            .color(theme_cfg.danger),
                                        _ => text(font, link.url.clone())
                                            .size(font.px(10.5))
                                            .color(theme_cfg.text_muted),
                                    },
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                badge(theme_cfg, font, link.plugin_id.clone(), theme_cfg.accent),
                                text(
                                    font,
                                    link.size.map(format_bytes).unwrap_or_else(|| "Unknown".into())
                                )
                                .size(font.px(11.0))
                                .color(theme_cfg.text_muted)
                                .width(Length::Fixed(84.0)),
                                button(icons::icon(icons::TRASH_SVG, 12.0, theme_cfg.danger))
                                    .padding([3, 6])
                                    .style(styles::ghost_button(theme_cfg, false))
                                    .on_press(Message::GrabberRemoveLink(pkg_id, link_id)),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([5, 10])
                        .width(Length::Fill)
                        .style(styles::table_row_container(theme_cfg, false))
                        .boxed(),
                    );
                }
            }
            col = col.push(pkg_col);
        }
        scrollable(col)
            .style(styles::scrollable_style(theme_cfg))
            .height(Length::Fill)
            .boxed()
    };

    column![top_bar, action_bar, list]
        .spacing(12)
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}
