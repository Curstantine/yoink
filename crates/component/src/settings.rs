use std::borrow::Cow;

use iced::{
    Alignment, Border, Color, Element, Length,
    widget::{Space, Widget, column, container, row},
};
use theme::ThemeConfig;

use crate::{border_vert, text};

pub fn settings_header<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    title: &'static str,
    description: Option<&'static str>,
) -> Element<'a, M> {
    let font = font.into();
    let mut header = column![text(font, title).size(font.px(20.0)).color(theme_cfg.text)];
    if let Some(x) = description {
        header = header.push(
            text(font, x)
                .size(font.px(12.0))
                .color(theme_cfg.text_muted)
                .boxed(),
        );
    }
    header.spacing(4).boxed()
}

pub fn settings_card<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    title: impl Into<Cow<'a, str>>,
    content: Element<'a, M>,
) -> Element<'a, M> {
    let font = font.into();
    column![
        text(font, title)
            .size(font.px(11.0))
            .color(theme_cfg.primary),
        Space::new().height(4),
        border_vert(1.0, theme_cfg.border),
        Space::new().height(12),
        content
    ]
    .boxed()
}

pub fn metric_box<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    label: &'static str,
    value: String,
) -> Element<'a, M> {
    let font = font.into();
    container(
        column![
            text(font, value).size(font.px(16.0)).color(theme_cfg.text),
            text(font, label)
                .size(font.px(11.0))
                .color(theme_cfg.text_muted),
        ]
        .spacing(2)
        .padding([8, 12]),
    )
    .style(move |_theme| container::Style {
        background: Some(iced::Background::Color(theme_cfg.surface)),
        border: Border {
            radius: theme_cfg.border_radius.sm,
            color: theme_cfg.border,
            width: 1.0,
        },
        ..Default::default()
    })
    .width(Length::FillPortion(1))
    .boxed()
}

fn settings_row_with_color<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: font::Font,
    title: impl Into<Cow<'a, str>>,
    title_color: Color,
    subtitle: impl Into<Cow<'a, str>>,
    control: impl Widget<M, iced::Theme, iced::Renderer> + 'a,
) -> Element<'a, M> {
    row![
        column![
            text(font, title).size(font.px(12.0)).color(title_color),
            text(font, subtitle)
                .size(font.px(11.0))
                .color(theme_cfg.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        control.boxed(),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .boxed()
}

pub fn settings_row<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    title: impl Into<Cow<'a, str>>,
    subtitle: impl Into<Cow<'a, str>>,
    control: impl Widget<M, iced::Theme, iced::Renderer> + 'a,
) -> Element<'a, M> {
    settings_row_with_color(
        theme_cfg,
        font.into(),
        title,
        theme_cfg.text,
        subtitle,
        control,
    )
}

pub fn settings_danger_row<'a, M: 'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    title: impl Into<Cow<'a, str>>,
    subtitle: impl Into<Cow<'a, str>>,
    control: impl Widget<M, iced::Theme, iced::Renderer> + 'a,
) -> Element<'a, M> {
    settings_row_with_color(
        theme_cfg,
        font.into(),
        title,
        theme_cfg.danger,
        subtitle,
        control,
    )
}
