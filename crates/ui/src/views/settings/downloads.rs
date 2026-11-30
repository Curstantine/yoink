use iced::widget::{
    Space, Widget, button as iced_button, column, container, pick_list, row, slider, text_input,
    toggler,
};
use iced::{Alignment, Element, Length};

use cadence_component::{self as component, button, icons, styles, text};
use cadence_font::Font;
use cadence_theme::ThemeConfig;

use model::{ConflictPolicy, OverwriteMode};

use crate::message::Message;

use super::*;

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: Font,
    ctx: &SettingsContext<'a>,
) -> Element<'a, Message> {
    let header = component::settings_header(
        theme_cfg,
        font,
        "Downloads & extraction",
        Some("Configure destination folders, segmented connections, retries, and auto-extract"),
    );

    let path_str = ctx.cfg.default_download_dir.to_string_lossy().into_owned();
    let is_empty_path = path_str.trim().is_empty();
    let display_path = if is_empty_path {
        "Select download folder...".to_string()
    } else {
        path_str
    };
    let download_dir_control = button(
        row![
            container(
                text(font, display_path)
                    .size(font.px(12.0))
                    .color(if is_empty_path {
                        theme_cfg.text_muted
                    } else {
                        theme_cfg.text
                    })
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true),
            icons::icon(icons::FOLDER_SVG, 12.0, theme_cfg.text_muted),
        ]
        .spacing(SPACE_SM)
        .align_y(Alignment::Center),
    )
    .padding(INPUT_PADDING)
    .width(Length::Fixed(SETTING_DROPDOWN_WIDTH))
    .style(readonly_input_button_style(theme_cfg))
    .on_press(Message::PickDefaultDownloadDir);

    let conflict_selector = pick_list(
        Some(ctx.cfg.conflict_policy),
        &ConflictPolicy::ALL[..],
        |p: &ConflictPolicy| p.label().to_string(),
    )
    .on_select(Message::SetConflictPolicy)
    .font(font.family)
    .padding(INPUT_PADDING)
    .text_size(font.px(12.0))
    .handle(pick_list::Handle::Arrow {
        size: Some(11.0.into()),
    })
    .width(Length::Fixed(SETTING_DROPDOWN_WIDTH))
    .style(styles::pick_list_style(theme_cfg))
    .menu_style(styles::menu_style(theme_cfg));

    let paths_card = component::settings_card(
        theme_cfg,
        font,
        "Paths & naming",
        column![
            component::settings_row(
                theme_cfg,
                font,
                "Default download location",
                "Directory where downloaded files and packages are saved",
                download_dir_control,
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Create package subfolder",
                "Save files inside a subfolder named after the package",
                toggler(ctx.cfg.create_package_subfolder)
                    .on_toggle(Message::ToggleCreatePackageSubfolder)
                    .size(TOGGLER_SIZE)
                    .style(styles::toggler_style(theme_cfg)),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "File conflict policy",
                "What to do when the destination file already exists",
                conflict_selector,
            ),
        ]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    let concurrency_card = component::settings_card(
        theme_cfg,
        font,
        "Concurrency & retries",
        column![
            component::settings_row(
                theme_cfg,
                font,
                "Max concurrent downloads",
                "Maximum number of files downloading simultaneously",
                row![
                    text(font, format!("{}", ctx.cfg.max_concurrent_downloads))
                        .size(font.px(12.0))
                        .color(theme_cfg.primary)
                        .width(Length::Fixed(32.0)),
                    slider(
                        1..=12,
                        ctx.cfg.max_concurrent_downloads,
                        Message::SetMaxConcurrentDownloads
                    )
                    .width(Length::Fixed(SETTING_SLIDER_WIDTH))
                    .style(styles::settings_slider_style(theme_cfg)),
                ]
                .align_y(Alignment::Center),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Max chunks per download",
                "Segmented HTTP Range connections per file",
                row![
                    text(font, format!("{}", ctx.cfg.max_chunks_per_download))
                        .size(font.px(12.0))
                        .color(theme_cfg.primary)
                        .width(Length::Fixed(32.0)),
                    slider(
                        1..=16,
                        ctx.cfg.max_chunks_per_download,
                        Message::SetMaxChunksPerDownload
                    )
                    .width(Length::Fixed(SETTING_SLIDER_WIDTH))
                    .style(styles::settings_slider_style(theme_cfg)),
                ]
                .align_y(Alignment::Center),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Max downloads per host",
                "Prevents rate-limiting from a single domain",
                row![
                    text(font, format!("{}", ctx.cfg.max_downloads_per_host))
                        .size(font.px(12.0))
                        .color(theme_cfg.primary)
                        .width(Length::Fixed(32.0)),
                    slider(
                        1..=8,
                        ctx.cfg.max_downloads_per_host,
                        Message::SetMaxDownloadsPerHost
                    )
                    .width(Length::Fixed(SETTING_SLIDER_WIDTH))
                    .style(styles::settings_slider_style(theme_cfg)),
                ]
                .align_y(Alignment::Center),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Auto-retries on error",
                "Automatic exponential-backoff retry attempts",
                row![
                    text(font, format!("{}", ctx.cfg.max_retries))
                        .size(font.px(12.0))
                        .color(theme_cfg.primary)
                        .width(Length::Fixed(32.0)),
                    slider(0..=10, ctx.cfg.max_retries, Message::SetMaxRetries)
                        .width(Length::Fixed(SETTING_SLIDER_WIDTH))
                        .style(styles::settings_slider_style(theme_cfg)),
                ]
                .align_y(Alignment::Center),
            ),
        ]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    let overwrite_selector = pick_list(
        Some(ctx.cfg.extract.overwrite_mode),
        &OverwriteMode::ALL[..],
        |m: &OverwriteMode| m.label().to_string(),
    )
    .on_select(Message::SetExtractOverwriteMode)
    .font(font.family)
    .padding(INPUT_PADDING)
    .text_size(font.px(12.0))
    .handle(pick_list::Handle::Arrow {
        size: Some(11.0.into()),
    })
    .width(Length::Fixed(SETTING_DROPDOWN_WIDTH))
    .style(styles::pick_list_style(theme_cfg))
    .menu_style(styles::menu_style(theme_cfg));

    let mut pw_list_col = column![].spacing(CHIP_ROW_SPACING);
    for (idx, pw) in ctx.cfg.extract.password_list.iter().enumerate() {
        let pw_row = container(
            row![
                text(font, pw.clone())
                    .size(font.px(12.0))
                    .color(theme_cfg.text)
                    .width(Length::Fill),
                button(icons::icon(icons::TRASH_SVG, 12.0, theme_cfg.danger))
                    .padding(BUTTON_PADDING_SM)
                    .style(styles::ghost_button(theme_cfg, false))
                    .on_press(Message::RemoveExtractPassword(idx)),
            ]
            .align_y(Alignment::Center),
        )
        .padding(ROW_ITEM_PADDING)
        .width(Length::Fill)
        .style(styles::card_container(theme_cfg));
        pw_list_col = pw_list_col.push(pw_row.boxed());
    }

    let extract_card = component::settings_card(
        theme_cfg,
        font,
        "Auto-extract",
        column![
            component::settings_row(
                theme_cfg,
                font,
                "Enable auto-extract",
                "Automatically extract downloaded archives (.zip, .tar, .tar.gz, .7z, .rar)",
                toggler(ctx.cfg.extract.enabled)
                    .on_toggle(Message::ToggleExtractEnabled)
                    .size(TOGGLER_SIZE)
                    .style(styles::toggler_style(theme_cfg)),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Create subfolder per archive",
                "Extract contents into a folder matching the archive name",
                toggler(ctx.cfg.extract.create_subfolder)
                    .on_toggle(Message::ToggleExtractSubfolder)
                    .size(TOGGLER_SIZE)
                    .style(styles::toggler_style(theme_cfg)),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Delete archive after extraction",
                "Remove archive files and split volumes once extracted",
                toggler(ctx.cfg.extract.delete_archives_after_extract)
                    .on_toggle(Message::ToggleExtractDeleteArchives)
                    .size(TOGGLER_SIZE)
                    .style(styles::toggler_style(theme_cfg)),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Overwrite mode",
                "How to handle existing files during extraction",
                overwrite_selector,
            ),
            column![
                text(font, "Saved archive passwords")
                    .size(font.px(12.0))
                    .color(theme_cfg.text_muted),
                row![
                    text_input("Add password to auto-try...", ctx.new_password_input)
                        .on_input(Message::NewPasswordInputChanged)
                        .on_submit(Message::AddExtractPassword)
                        .padding(INPUT_PADDING)
                        .size(font.px(12.0))
                        .width(Length::Fill)
                        .style(styles::search_input_style(theme_cfg)),
                    button(
                        row![
                            icons::icon(icons::PLUS_SVG, 13.0, theme_cfg.primary),
                            Space::new().width(SPACE_MD),
                            text(font, "Add password")
                                .size(font.px(12.0))
                                .color(theme_cfg.text),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding(BUTTON_PADDING_MD)
                    .style(styles::ghost_button(theme_cfg, false))
                    .on_press(Message::AddExtractPassword),
                ]
                .spacing(SPACE_MD)
                .align_y(Alignment::Center),
                pw_list_col,
            ]
            .spacing(CARD_SPACING),
        ]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    column![header, paths_card, concurrency_card, extract_card]
        .spacing(PAGE_SPACING)
        .boxed()
}

fn readonly_input_button_style(
    cfg: &ThemeConfig,
) -> impl Fn(&iced::Theme, iced_button::Status) -> iced_button::Style + '_ {
    move |_theme, status| {
        let border_color = match status {
            iced_button::Status::Pressed => cfg.primary,
            iced_button::Status::Hovered => cfg.accent,
            _ => cfg.border,
        };

        iced_button::Style {
            background: Some(iced::Background::Color(cfg.surface)),
            text_color: cfg.text,
            border: iced::Border {
                color: border_color,
                width: 1.0,
                radius: cfg.border_radius.sm,
            },
            ..iced_button::Style::default()
        }
    }
}
