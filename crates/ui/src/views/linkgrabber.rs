use std::path::Path;

use iced::widget::{column, container, mouse_area, row, scrollable, text_input, Space, Widget};
use iced::{Alignment, Background, Border, Element, Length, Padding};

use crate::message::Message;
use component::{badge, button, empty_state, icons, styles, text, ContextMenuTarget};
use model::{format_bytes, GrabbedPackage, LinkStatus};
use theme::ThemeConfig;

fn square_icon_button<'a>(
    theme_cfg: &'a ThemeConfig,
    svg: &'static str,
    icon_size: f32,
    btn_size: f32,
    color: iced::Color,
    on_press: Message,
) -> Element<'a, Message> {
    button(
        container(icons::icon(svg, icon_size, color))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .padding(0)
    .width(Length::Fixed(btn_size))
    .height(Length::Fixed(btn_size))
    .style(styles::ghost_button(theme_cfg, false))
    .on_press(on_press)
    .boxed()
}

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    packages: &'a [GrabbedPackage],
    quick_url: &'a str,
) -> Element<'a, Message> {
    let font = font.into();

    let top_bar = row![
        text_input("Paste URLs here to analyze & stage...", quick_url)
            .on_input(Message::GrabberQuickUrlChanged)
            .on_submit(Message::GrabberQuickAdd)
            .padding([4, 8])
            .size(font.px(12.0))
            .width(Length::Fill)
            .style(styles::search_input_style(theme_cfg)),
        button(
            text(font, "Analyze Links")
                .size(font.px(11.5))
                .color(theme_cfg.background),
        )
        .padding([4, 8])
        .style(styles::primary_button(theme_cfg))
        .on_press(Message::GrabberQuickAdd),
        button(
            text(font, "Import .txt")
                .size(font.px(11.5))
                .color(theme_cfg.text),
        )
        .padding([4, 8])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::GrabberImportFile),
        button(
            text(font, "Export .txt")
                .size(font.px(11.5))
                .color(theme_cfg.text),
        )
        .padding([4, 8])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::GrabberExportFile),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let action_bar = row![
        Space::new().width(Length::Fill),
        button(
            row![
                icons::icon(icons::TRASH_SVG, 13.0, theme_cfg.text),
                text(font, "Clear All")
                    .size(font.px(11.5))
                    .color(theme_cfg.text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::secondary_button(theme_cfg))
        .on_press(Message::GrabberClearAll),
        button(
            row![
                icons::icon(icons::DOWNLOAD_SVG, 13.0, theme_cfg.background),
                text(font, "Download All")
                    .size(font.px(11.5))
                    .color(theme_cfg.background),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(styles::primary_button(theme_cfg))
        .on_press(Message::GrabberDownloadAll),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let list: Element<'a, Message> = if packages.is_empty() {
        container(empty_state(
            theme_cfg,
            font,
            "Queue is empty",
            "Paste links above or import a .txt file to analyze and stage downloads.",
        ))
        .padding([0, 12])
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
    } else {
        let mut col = column![].spacing(10);
        for pkg in packages {
            let chevron = if pkg.expanded {
                icons::CHEVRON_DOWN_SVG
            } else {
                icons::CHEVRON_RIGHT_SVG
            };
            let pkg_id = pkg.id;
            let has_archive = pkg
                .links
                .iter()
                .any(|l| extractor::detect_archive(Path::new(&l.filename)).is_some());

            let mut second_row = row![
                Space::new().width(24),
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
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if has_archive {
                second_row = second_row.push(
                    text_input(
                        "Archive password",
                        pkg.archive_password.as_deref().unwrap_or(""),
                    )
                    .on_input(move |s| Message::GrabberPackagePasswordChanged(pkg_id, s))
                    .padding([4, 8])
                    .size(font.px(11.0))
                    .width(Length::Fixed(180.0))
                    .style(styles::search_input_style(theme_cfg))
                    .boxed(),
                );
            }

            let selected_count = pkg.links.iter().filter(|l| l.selected).count();
            let pkg_header = mouse_area(
                container(
                    column![
                        row![
                            square_icon_button(
                                theme_cfg,
                                chevron,
                                14.0,
                                24.0,
                                theme_cfg.text_muted,
                                Message::GrabberTogglePackageExpanded(pkg_id),
                            ),
                            text_input("Package name", &pkg.name)
                                .on_input(move |s| Message::GrabberPackageNameChanged(pkg_id, s))
                                .padding([4, 8])
                                .size(font.px(12.0))
                                .width(Length::Fill)
                                .style(styles::search_input_style(theme_cfg)),
                            Space::new().width(8),
                            text(font, format_bytes(pkg.total_selected_bytes()))
                                .size(font.px(11.5))
                                .color(theme_cfg.text),
                            square_icon_button(
                                theme_cfg,
                                icons::TRASH_SVG,
                                13.0,
                                24.0,
                                theme_cfg.danger,
                                Message::GrabberRemovePackage(pkg_id),
                            ),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        second_row,
                    ]
                    .spacing(6),
                )
                .padding([8, 10])
                .width(Length::Fill)
                .style(styles::package_row_container(theme_cfg, false)),
            )
            .on_right_press(Message::OpenContextMenu(ContextMenuTarget::QueuePackage {
                pkg_id,
                name: pkg.name.clone(),
                save_dir: pkg.save_dir.clone(),
                link_count: pkg.links.len(),
                selected_count,
            }))
            .boxed();

            let mut pkg_col = column![pkg_header].spacing(3);
            if pkg.expanded {
                for link in &pkg.links {
                    let link_id = link.id;
                    let st_color = match &link.status {
                        LinkStatus::Online => theme_cfg.success,
                        LinkStatus::Offline => theme_cfg.danger,
                        LinkStatus::Checking => theme_cfg.accent,
                        LinkStatus::Error(_) => theme_cfg.danger,
                        LinkStatus::Unknown => theme_cfg.text_muted,
                    };
                    let status_dot = container(Space::new())
                        .width(Length::Fixed(8.0))
                        .height(Length::Fixed(8.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(st_color)),
                            border: Border {
                                radius: 4.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });

                    let display_name = match &link.relative_dir {
                        Some(rel) if !rel.as_os_str().is_empty() => {
                            format!("{}/{}", rel.display(), link.filename)
                        }
                        _ => link.filename.clone(),
                    };
                    let (label_text, label_color) = match &link.status {
                        LinkStatus::Error(err) => {
                            (format!("{display_name} — {err}"), theme_cfg.danger)
                        }
                        _ => (display_name, theme_cfg.text),
                    };

                    let row_container = container(
                        row![
                            status_dot,
                            text(font, label_text)
                                .size(font.px(12.0))
                                .color(label_color)
                                .width(Length::Fill),
                            badge(theme_cfg, font, link.plugin_id.clone(), theme_cfg.accent),
                            text(
                                font,
                                link.size
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "Unknown".into())
                            )
                            .size(font.px(11.0))
                            .color(theme_cfg.text_muted)
                            .width(Length::Fixed(84.0)),
                            square_icon_button(
                                theme_cfg,
                                icons::TRASH_SVG,
                                12.0,
                                22.0,
                                theme_cfg.danger,
                                Message::GrabberRemoveLink(pkg_id, link_id),
                            ),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([4, 10])
                    .width(Length::Fill)
                    .style(styles::table_row_container(theme_cfg, link.selected));

                    pkg_col = pkg_col.push(
                        mouse_area(row_container)
                            .on_press(Message::GrabberToggleLinkSelected(pkg_id, link_id))
                            .on_right_press(Message::OpenContextMenu(
                                ContextMenuTarget::QueueLink {
                                    pkg_id,
                                    link_id,
                                    filename: link.filename.clone(),
                                    url: link.url.clone(),
                                },
                            ))
                            .boxed(),
                    );
                }
            }
            col = col.push(pkg_col);
        }

        scrollable(
            container(col)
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

    column![
        container(top_bar).padding([0, 12]).width(Length::Fill),
        container(action_bar).padding([0, 12]).width(Length::Fill),
        list,
    ]
    .spacing(8)
    .padding(Padding {
        top: 8.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}
