use iced::widget::{column, container, pick_list, row, slider, text_input, toggler, Space, Widget};
use iced::{Alignment, Border, Element, Length};

use crate::message::Message;
use component::{self, button, icons, styles, text};
use model::AfterAllAction;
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
        "General preferences",
        Some("Configure appearance, typography, automation, and system tray behavior"),
    );

    let theme_buttons = {
        let mut row_wrap = row![].spacing(CHIP_ROW_SPACING);
        for name in ctx.theme_names {
            let is_active = name == &ctx.cfg.theme_name;
            let icon_svg = if is_active {
                icons::CHECK_SVG
            } else {
                icons::DISC_SVG
            };
            let btn = component::chip_with_icon(
                theme_cfg,
                font,
                icon_svg,
                name.clone(),
                is_active,
                Message::SelectTheme(name.clone()),
            );
            row_wrap = row_wrap.push(btn);
        }
        row_wrap.wrap()
    };

    let titlebar_toggle = component::settings_row(
        theme_cfg,
        font,
        "Custom titlebar",
        "Merge navigation bar and window controls into a single custom titlebar",
        toggler(ctx.cfg.custom_titlebar)
            .on_toggle(Message::ToggleCustomTitlebar)
            .size(TOGGLER_SIZE)
            .style(styles::toggler_style(theme_cfg)),
    );

    let reload_themes_btn = button(
        row![
            icons::icon(icons::REFRESH_SVG, 13.0, theme_cfg.text),
            Space::new().width(SPACE_MD),
            text(font, "Reload themes from disk")
                .size(font.px(12.0))
                .color(theme_cfg.text),
        ]
        .align_y(Alignment::Center),
    )
    .padding(BUTTON_PADDING_MD)
    .style(styles::ghost_button(theme_cfg, false))
    .on_press(Message::ReloadThemes);

    let open_config_folder_btn = button(
        row![
            icons::icon(icons::OPEN_SVG, 13.0, theme_cfg.text),
            Space::new().width(SPACE_MD),
            text(font, "Open config folder")
                .size(font.px(12.0))
                .color(theme_cfg.text),
        ]
        .align_y(Alignment::Center),
    )
    .padding(BUTTON_PADDING_MD)
    .style(styles::ghost_button(theme_cfg, false))
    .on_press(Message::OpenConfigFolder);

    let theme_card = component::settings_card(
        theme_cfg,
        font,
        "Theme & interface",
        column![
            column![
                text(font, "Color palette")
                    .size(font.px(12.0))
                    .color(theme_cfg.text_muted),
                theme_buttons,
            ]
            .spacing(CARD_SPACING),
            titlebar_toggle,
            row![reload_themes_btn, open_config_folder_btn]
                .spacing(SPACE_MD)
                .wrap(),
        ]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    let active_font_family = ctx
        .cfg
        .fonts
        .ui
        .clone()
        .unwrap_or_else(|| "System Default".to_string());

    let mut font_options = Vec::with_capacity(1 + ctx.font_families.len());
    font_options.push("System Default".to_string());
    font_options.extend(ctx.font_families.iter().cloned());
    if !font_options.iter().any(|f| f == &active_font_family) {
        font_options.push(active_font_family.clone());
    }

    let font_selector = pick_list(Some(active_font_family), font_options, |option: &String| {
        option.clone()
    })
    .on_select(Message::SelectFont)
    .placeholder("Select a system font...")
    .font(font.family)
    .padding(INPUT_PADDING)
    .text_size(font.px(12.0))
    .handle(pick_list::Handle::Arrow {
        size: Some(11.0.into()),
    })
    .width(Length::Fill)
    .style(styles::pick_list_style(theme_cfg))
    .menu_style(styles::menu_style(theme_cfg));

    let ui_font_size_row = component::settings_row(
        theme_cfg,
        font,
        "UI font size",
        "Base text size used across the user interface",
        row![
            text(font, format!("{} px", ctx.cfg.fonts.ui_size))
                .size(font.px(12.0))
                .color(theme_cfg.primary)
                .width(Length::Fixed(55.0)),
            Space::new().width(SPACE_SM),
            slider(
                f32::from(font::MIN_UI_FONT_SIZE)..=f32::from(font::MAX_UI_FONT_SIZE),
                ctx.cfg.fonts.ui_size as f32,
                |val| Message::SetUiFontSize(val.round() as u16),
            )
            .style(styles::settings_slider_style(theme_cfg))
            .width(Length::Fixed(SETTING_SLIDER_WIDTH)),
        ]
        .align_y(Alignment::Center),
    );

    let active_iced_font = font.family;
    let sample_text_box = container(
        column![
            text(font, "Multilingual glyph rendering preview")
                .size(font.px(11.0))
                .color(theme_cfg.primary),
            Space::new().height(SPACE_SM),
            text(
                font,
                "English: The quick brown fox jumps over the lazy dog."
            )
            .size(font.px(12.0))
            .color(theme_cfg.text)
            .font(active_iced_font),
            text(
                font,
                "日本語: あのイーハトーヴォのすきとおった風、夏でも底に冷たさをもつ青いそら"
            )
            .size(font.px(12.0))
            .color(theme_cfg.text)
            .font(active_iced_font),
            text(font, "中文: 落霞与孤鹜齐飞，秋水共长天一色")
                .size(font.px(12.0))
                .color(theme_cfg.text)
                .font(active_iced_font),
            text(
                font,
                "한국어: 별 하나에 추억과 별 하나에 사랑과 쓸쓸함과 동경"
            )
            .size(font.px(12.0))
            .color(theme_cfg.text)
            .font(active_iced_font),
        ]
        .spacing(FORM_FIELD_SPACING),
    )
    .padding(PREVIEW_BOX_PADDING)
    .width(Length::Fill)
    .style(move |_theme| container::Style {
        background: Some(iced::Background::Color(theme_cfg.surface)),
        border: Border {
            radius: theme_cfg.border_radius.sm,
            color: theme_cfg.border,
            width: 1.0,
        },
        ..Default::default()
    });

    let font_card = component::settings_card(
        theme_cfg,
        font,
        "Typography & font configuration",
        column![
            component::settings_row(
                theme_cfg,
                font,
                "UI font",
                "Font family used in the user interface",
                container(font_selector).width(Length::Fixed(SETTING_DROPDOWN_WIDTH)),
            ),
            ui_font_size_row,
            sample_text_box,
        ]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    let after_all_selector = pick_list(
        Some(ctx.cfg.after_all_action),
        &AfterAllAction::ALL[..],
        |a: &AfterAllAction| a.label().to_string(),
    )
    .on_select(Message::SetAfterAllAction)
    .font(font.family)
    .padding(INPUT_PADDING)
    .text_size(font.px(12.0))
    .handle(pick_list::Handle::Arrow {
        size: Some(11.0.into()),
    })
    .width(Length::Fixed(SETTING_DROPDOWN_WIDTH))
    .style(styles::pick_list_style(theme_cfg))
    .menu_style(styles::menu_style(theme_cfg));

    let automation_card = component::settings_card(
        theme_cfg,
        font,
        "Automation",
        column![
            component::settings_row(
                theme_cfg,
                font,
                "Clipboard monitor",
                "Automatically detect supported URLs copied to the clipboard",
                toggler(ctx.cfg.clipboard_monitor_enabled)
                    .on_toggle(Message::ToggleClipboardMonitor)
                    .size(TOGGLER_SIZE)
                    .style(styles::toggler_style(theme_cfg)),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Auto-start grabbed links",
                "Start downloading immediately instead of staging in LinkGrabber",
                toggler(ctx.cfg.auto_start_downloads)
                    .on_toggle(Message::ToggleAutoStartDownloads)
                    .size(TOGGLER_SIZE)
                    .style(styles::toggler_style(theme_cfg)),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "After all downloads finish",
                "Action performed when the active download queue completes",
                after_all_selector,
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Post-download command",
                "Optional shell command ({file}, {dir}, {name} placeholders)",
                text_input(
                    "e.g. notify-send \"Done\" \"{name}\"",
                    ctx.cfg.post_download_command.as_deref().unwrap_or(""),
                )
                .on_input(Message::SetPostDownloadCommand)
                .padding(INPUT_PADDING)
                .size(font.px(12.0))
                .width(Length::Fixed(SETTING_DROPDOWN_WIDTH))
                .style(styles::search_input_style(theme_cfg)),
            ),
        ]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    let tray_card = component::settings_card(
        theme_cfg,
        font,
        "Window & tray",
        column![component::settings_row(
            theme_cfg,
            font,
            "Minimize to tray on close",
            "Keep Yoink running in the system tray when closed",
            toggler(ctx.cfg.minimize_to_tray)
                .on_toggle(Message::ToggleMinimizeToTray)
                .size(TOGGLER_SIZE)
                .style(styles::toggler_style(theme_cfg)),
        )]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    column![header, theme_card, font_card, automation_card, tray_card]
        .spacing(PAGE_SPACING)
        .boxed()
}
