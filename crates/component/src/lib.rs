use std::borrow::Cow;

use iced::{
    widget::{column, container, row, rule, Space, Widget},
    Alignment, Background, Border, Color, Element, Length,
};
use theme::ThemeConfig;

pub mod button;
pub mod context_menu;
pub mod icons;
pub mod progress;
pub mod settings;
pub mod sparkline;
pub mod spinner;
pub mod styles;

pub use crate::{
    button::{button, Button},
    context_menu::{render_context_menu, ContextMenuAction, ContextMenuState, ContextMenuTarget},
    progress::{ChunkProgressBar, ProgressBar},
    settings::{metric_box, settings_card, settings_danger_row, settings_header, settings_row},
    sparkline::SpeedSparkline,
    spinner::Spinner,
};
pub use font::Font;

pub fn text<'a>(font: impl Into<Font>, content: impl Into<Cow<'a, str>>) -> iced::widget::Text<'a> {
    let ui_font = font.into();
    iced::widget::text(content.into())
        .font(ui_font.family)
        .size(f32::from(ui_font.size))
}

pub fn border_vert<'a, M: 'a>(width: f32, color: Color) -> Element<'a, M> {
    rule::horizontal(width)
        .style(styles::border_rule(color))
        .boxed()
}

pub fn border_hori<'a, M: 'a>(width: f32, color: Color) -> Element<'a, M> {
    rule::vertical(width)
        .style(styles::border_rule(color))
        .boxed()
}

pub fn chip<'a, M: Clone + 'static>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<Font>,
    label: impl Into<String>,
    is_active: bool,
    on_press: M,
) -> Element<'a, M> {
    let font = font.into();
    button(
        text(font, label.into())
            .size(font.px(11.0))
            .color(if is_active {
                theme_cfg.primary
            } else {
                theme_cfg.text_muted
            }),
    )
    .padding([3, 6])
    .style(styles::ghost_button(theme_cfg, is_active))
    .on_press(on_press)
    .boxed()
}

pub fn chip_with_icon<'a, M: Clone + 'static>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<Font>,
    icon_svg: &'static str,
    label: impl Into<String>,
    is_active: bool,
    on_press: M,
) -> Element<'a, M> {
    let font = font.into();
    let color = if is_active {
        theme_cfg.primary
    } else {
        theme_cfg.text_muted
    };

    button(
        row![
            icons::icon(icon_svg, 13.0, color),
            Space::new().width(4),
            text(font, label.into()).size(font.px(11.0)).color(color),
        ]
        .align_y(Alignment::Center),
    )
    .padding([3, 6])
    .style(styles::ghost_button(theme_cfg, is_active))
    .on_press(on_press)
    .boxed()
}

pub fn square_icon_button<'a, M: Clone + 'static>(
    theme_cfg: &'a ThemeConfig,
    svg: &'static str,
    icon_size: f32,
    btn_size: f32,
    color: Color,
    on_press: M,
) -> Element<'a, M> {
    button(
        container(icons::icon(svg, icon_size, color).boxed())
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

pub fn badge<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<Font>,
    label: impl Into<Cow<'a, str>>,
    color: Color,
) -> Element<'a, M> {
    let font = font.into();
    let bg = Color {
        a: 0.14,
        ..color
    };
    container(text(font, label).size(font.px(10.0)).color(color))
        .padding([2, 6])
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: theme_cfg.border_radius.xs,
                color: Color { a: 0.3, ..color },
                width: 1.0,
            },
            ..Default::default()
        })
        .boxed()
}

pub fn empty_state<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<Font>,
    title: &'a str,
    subtitle: &'a str,
) -> Element<'a, M> {
    let font = font.into();
    container(
        column![
            text(font, title).size(font.px(16.0)).color(theme_cfg.text),
            text(font, subtitle)
                .size(font.px(13.0))
                .color(theme_cfg.text_muted),
        ]
        .spacing(8)
        .align_x(Alignment::Center),
    )
    .padding(48)
    .width(Length::Fill)
    .align_x(Alignment::Center)
    .boxed()
}
