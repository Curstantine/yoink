use iced::overlay::menu;
use iced::widget::{button, container, pick_list, rule, scrollable, slider, text_input, toggler};
use iced::{Background, Border, Color, Shadow, Theme};

use theme::ThemeConfig;

pub fn blend_color(c1: Color, c2: Color, factor: f32) -> Color {
    let factor = factor.clamp(0.0, 1.0);
    Color {
        r: c1.r * (1.0 - factor) + c2.r * factor,
        g: c1.g * (1.0 - factor) + c2.g * factor,
        b: c1.b * (1.0 - factor) + c2.b * factor,
        a: c1.a,
    }
}

pub fn main_background(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| container::Style {
        background: Some(Background::Color(cfg.background)),
        text_color: Some(cfg.text),
        border: Border::default(),
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn sidebar_container(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| container::Style {
        background: Some(Background::Color(cfg.surface)),
        text_color: Some(cfg.text),
        ..Default::default()
    }
}

pub fn titlebar_container(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| container::Style {
        background: Some(Background::Color(cfg.surface)),
        text_color: Some(cfg.text),
        ..Default::default()
    }
}

pub fn top_bar_container(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| container::Style {
        background: Some(Background::Color(cfg.surface)),
        text_color: Some(cfg.text),
        ..Default::default()
    }
}

pub fn header_tab_container(
    cfg: &ThemeConfig,
    is_active: bool,
    is_hovered: bool,
    is_dragging: bool,
) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| {
        let (bg, text) = if is_dragging {
            (
                blend_color(cfg.surface_hover, cfg.primary, 0.15),
                cfg.primary,
            )
        } else if is_active {
            (cfg.surface_hover, cfg.primary)
        } else if is_hovered {
            (cfg.surface_hover, cfg.text)
        } else {
            (Color::TRANSPARENT, cfg.text_muted)
        };

        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(text),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: cfg.border_radius.sm,
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn icon_control_button(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, status| {
        let (bg, text) = match status {
            button::Status::Active => (Color::TRANSPARENT, cfg.text),
            button::Status::Hovered => (cfg.surface_hover, cfg.primary),
            button::Status::Pressed => (cfg.surface_hover, cfg.text_muted),
            button::Status::Disabled => (Color::TRANSPARENT, cfg.text_muted),
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            border: Border {
                radius: cfg.border_radius.xl,
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn status_bar_container(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| container::Style {
        background: Some(Background::Color(cfg.surface)),
        text_color: Some(cfg.text_muted),
        ..Default::default()
    }
}

pub fn card_container(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| container::Style {
        background: Some(Background::Color(cfg.surface)),
        text_color: Some(cfg.text),
        border: Border {
            color: cfg.border,
            width: 1.0,
            radius: cfg.border_radius.md,
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn modal_container(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| container::Style {
        background: Some(Background::Color(cfg.surface)),
        text_color: Some(cfg.text),
        border: Border {
            color: cfg.border,
            width: 1.0,
            radius: cfg.border_radius.lg,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            offset: iced::Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        snap: true,
    }
}

pub fn table_row_container(
    cfg: &ThemeConfig,
    is_selected: bool,
) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| {
        let bg = if is_selected {
            cfg.surface_hover
        } else {
            Color::TRANSPARENT
        };
        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(cfg.text),
            border: Border::default(),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn package_row_container(
    cfg: &ThemeConfig,
    is_selected: bool,
) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| {
        let bg = if is_selected {
            cfg.surface_hover
        } else {
            cfg.surface
        };
        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(cfg.text),
            border: Border {
                color: cfg.border,
                width: 1.0,
                radius: cfg.border_radius.sm,
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn border_rule(color: Color) -> impl Fn(&Theme) -> rule::Style {
    move |_theme| rule::Style {
        color,
        radius: 0.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}

pub fn ghost_button(
    cfg: &ThemeConfig,
    is_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, status| {
        let (bg, text) = match status {
            button::Status::Active => {
                if is_active {
                    (cfg.surface_hover, cfg.primary)
                } else {
                    (Color::TRANSPARENT, cfg.text)
                }
            }
            button::Status::Hovered => (cfg.surface_hover, cfg.primary),
            button::Status::Pressed => (cfg.surface_hover, cfg.text),
            button::Status::Disabled => (Color::TRANSPARENT, cfg.text_muted),
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            border: Border {
                radius: cfg.border_radius.md,
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn primary_button(cfg: &ThemeConfig) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, status| {
        let bg = match status {
            button::Status::Active => cfg.primary,
            button::Status::Hovered => blend_color(cfg.primary, Color::WHITE, 0.15),
            button::Status::Pressed => blend_color(cfg.primary, Color::BLACK, 0.15),
            button::Status::Disabled => cfg.surface_hover,
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: cfg.background,
            border: Border {
                radius: cfg.border_radius.md,
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn secondary_button(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, status| {
        let (bg, text) = match status {
            button::Status::Active => (cfg.surface, cfg.text),
            button::Status::Hovered => (cfg.surface_hover, cfg.primary),
            button::Status::Pressed => (cfg.surface_hover, cfg.text),
            button::Status::Disabled => (cfg.surface, cfg.text_muted),
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            border: Border {
                radius: cfg.border_radius.sm,
                color: cfg.border,
                width: 1.0,
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn danger_button(cfg: &ThemeConfig) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, status| {
        let danger = cfg.danger;
        let with_alpha = |a: f32| Color {
            r: danger.r,
            g: danger.g,
            b: danger.b,
            a,
        };
        let (bg, text, border_color) = match status {
            button::Status::Active => (with_alpha(0.1), danger, with_alpha(0.4)),
            button::Status::Hovered => (
                with_alpha(0.2),
                blend_color(danger, Color::WHITE, 0.15),
                with_alpha(0.7),
            ),
            button::Status::Pressed => (
                with_alpha(0.3),
                blend_color(danger, Color::WHITE, 0.08),
                with_alpha(1.0),
            ),
            button::Status::Disabled => (Color::TRANSPARENT, cfg.text_muted, cfg.border),
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            border: Border {
                radius: cfg.border_radius.sm,
                color: border_color,
                width: 1.0,
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn settings_nav_button(
    cfg: &ThemeConfig,
    is_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, status| {
        let (bg, text) = match status {
            button::Status::Active => {
                if is_active {
                    (cfg.surface_hover, cfg.primary)
                } else {
                    (Color::TRANSPARENT, cfg.text)
                }
            }
            button::Status::Hovered => (cfg.surface_hover, cfg.primary),
            button::Status::Pressed => (cfg.surface_hover, cfg.primary),
            button::Status::Disabled => (Color::TRANSPARENT, cfg.text_muted),
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            ..button::Style::default()
        }
    }
}

pub fn window_control_button(
    cfg: &ThemeConfig,
    is_close: bool,
    is_focused: bool,
    override_status: Option<button::Status>,
) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, live_status| {
        let status = override_status.unwrap_or(live_status);
        let default_fg = if is_focused { cfg.text } else { cfg.text_muted };
        let (bg, text_color) = match status {
            button::Status::Hovered => {
                if is_close {
                    (Color::from_rgb8(196, 43, 28), Color::WHITE)
                } else {
                    (cfg.surface_hover, cfg.primary)
                }
            }
            button::Status::Pressed => {
                if is_close {
                    (Color::from_rgb8(168, 35, 22), Color::WHITE)
                } else {
                    (
                        blend_color(cfg.surface_hover, cfg.primary, 0.15),
                        cfg.primary,
                    )
                }
            }
            _ => (Color::TRANSPARENT, default_fg),
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border::default(),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn search_input_style(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + '_ {
    move |_theme, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => cfg.primary,
            text_input::Status::Hovered => cfg.accent,
            _ => cfg.border,
        };

        text_input::Style {
            background: Background::Color(cfg.surface),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: cfg.border_radius.sm,
            },
            placeholder: cfg.text_muted,
            value: cfg.text,
            selection: cfg.accent,
        }
    }
}

pub fn readonly_input_button_style(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, status| {
        let border_color = match status {
            button::Status::Pressed => cfg.primary,
            button::Status::Hovered => cfg.accent,
            _ => cfg.border,
        };

        button::Style {
            background: Some(Background::Color(cfg.surface)),
            text_color: cfg.text,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: cfg.border_radius.sm,
            },
            ..button::Style::default()
        }
    }
}

pub fn pick_list_style(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style + '_ {
    move |_theme, status| {
        let border_color = match status {
            pick_list::Status::Opened { .. } => cfg.primary,
            pick_list::Status::Hovered => cfg.accent,
            _ => cfg.border,
        };
        let handle_color = match status {
            pick_list::Status::Opened { .. } => cfg.primary,
            pick_list::Status::Hovered => cfg.text,
            _ => cfg.text_muted,
        };

        pick_list::Style {
            text_color: cfg.text,
            placeholder_color: cfg.text_muted,
            handle_color,
            background: Background::Color(cfg.surface),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: cfg.border_radius.sm,
            },
        }
    }
}

pub fn menu_style(cfg: &ThemeConfig) -> impl Fn(&Theme) -> menu::Style + '_ {
    move |_theme| menu::Style {
        text_color: cfg.text,
        background: Background::Color(cfg.surface),
        border: Border {
            color: cfg.border,
            width: 1.0,
            radius: cfg.border_radius.sm,
        },
        selected_text_color: cfg.primary,
        selected_background: Background::Color(cfg.surface_hover),
        shadow: Shadow::default(),
    }
}

pub fn settings_slider_style(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, slider::Status) -> slider::Style + '_ {
    move |_theme, status| {
        let handle_radius = match status {
            slider::Status::Hovered | slider::Status::Dragged => 6.0,
            _ => 5.0,
        };
        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(cfg.progress_fill_color()),
                    Background::Color(cfg.progress_track_color()),
                ),
                width: 4.0,
                border: Border {
                    radius: cfg.border_radius.xs,
                    ..Border::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle {
                    radius: handle_radius,
                },
                background: Background::Color(cfg.progress_fill_color()),
                border_width: 1.0,
                border_color: cfg.border,
            },
        }
    }
}

pub fn scrollable_style(
    cfg: &ThemeConfig,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style + '_ {
    move |_theme, status| {
        let (vertical_hovered, horizontal_hovered) = match status {
            scrollable::Status::Hovered {
                is_horizontal_scrollbar_hovered,
                is_vertical_scrollbar_hovered,
                ..
            } => (
                is_vertical_scrollbar_hovered,
                is_horizontal_scrollbar_hovered,
            ),
            scrollable::Status::Dragged {
                is_horizontal_scrollbar_dragged,
                is_vertical_scrollbar_dragged,
                ..
            } => (
                is_vertical_scrollbar_dragged,
                is_horizontal_scrollbar_dragged,
            ),
            scrollable::Status::Active { .. } => (false, false),
        };

        let make_rail = |is_hovered: bool| {
            let scroller_color = if is_hovered {
                cfg.text_muted
            } else {
                blend_color(cfg.border, cfg.text_muted, 0.35)
            };

            scrollable::Rail {
                background: Some(Background::Color(blend_color(
                    cfg.background,
                    cfg.border,
                    0.25,
                ))),
                border: Border::default(),
                scroller: scrollable::Scroller {
                    background: Background::Color(scroller_color),
                    border: Border::default(),
                },
            }
        };

        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: make_rail(vertical_hovered),
            horizontal_rail: make_rail(horizontal_hovered),
            gap: None,
            auto_scroll: scrollable::AutoScroll {
                background: Background::Color(cfg.surface),
                border: Border {
                    color: cfg.border,
                    width: 1.0,
                    radius: cfg.border_radius.lg,
                },
                shadow: Shadow::default(),
                icon: cfg.text_muted,
            },
        }
    }
}

pub fn toggler_style(cfg: &ThemeConfig) -> impl Fn(&Theme, toggler::Status) -> toggler::Style + '_ {
    move |_theme, status| {
        let is_toggled = match status {
            toggler::Status::Active { is_toggled }
            | toggler::Status::Hovered { is_toggled }
            | toggler::Status::Disabled { is_toggled } => is_toggled,
        };
        let is_hovered = matches!(status, toggler::Status::Hovered { .. });

        let background = if is_toggled {
            if is_hovered {
                blend_color(cfg.primary, cfg.surface, 0.15)
            } else {
                cfg.primary
            }
        } else if is_hovered {
            blend_color(cfg.progress_track_color(), cfg.text_muted, 0.25)
        } else {
            cfg.progress_track_color()
        };

        let foreground = if is_toggled {
            let primary = cfg.primary;
            let is_primary_bright =
                (0.299 * primary.r + 0.587 * primary.g + 0.114 * primary.b) > 0.5;
            if is_primary_bright {
                cfg.surface
            } else {
                Color::WHITE
            }
        } else if is_hovered {
            cfg.text
        } else {
            cfg.text_muted
        };

        toggler::Style {
            background: background.into(),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: foreground.into(),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: None,
            border_radius: None,
            padding_ratio: 0.05,
        }
    }
}

pub fn context_menu_container(cfg: &ThemeConfig) -> impl Fn(&Theme) -> container::Style + '_ {
    move |_theme| container::Style {
        background: Some(Background::Color(cfg.surface)),
        text_color: Some(cfg.text),
        border: Border {
            color: cfg.border,
            width: 1.0,
            radius: cfg.border_radius.md,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        snap: true,
    }
}

pub fn context_menu_item(
    cfg: &ThemeConfig,
    is_danger: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + '_ {
    move |_theme, status| {
        let hover_bg = cfg.surface_hover;
        let normal_fg = if is_danger {
            Color::from_rgb(0.95, 0.3, 0.3)
        } else {
            cfg.text
        };
        let hover_fg = if is_danger {
            Color::from_rgb(1.0, 0.4, 0.4)
        } else {
            cfg.primary
        };

        match status {
            button::Status::Active => button::Style {
                background: Some(Background::Color(Color::TRANSPARENT)),
                text_color: normal_fg,
                border: Border::default(),
                shadow: Shadow::default(),
                snap: true,
            },
            button::Status::Hovered => button::Style {
                background: Some(Background::Color(hover_bg)),
                text_color: hover_fg,
                border: Border {
                    radius: cfg.border_radius.sm,
                    ..Default::default()
                },
                shadow: Shadow::default(),
                snap: true,
            },
            button::Status::Pressed => button::Style {
                background: Some(Background::Color(blend_color(hover_bg, cfg.primary, 0.15))),
                text_color: hover_fg,
                border: Border {
                    radius: cfg.border_radius.sm,
                    ..Default::default()
                },
                shadow: Shadow::default(),
                snap: true,
            },
            button::Status::Disabled => button::Style {
                background: Some(Background::Color(Color::TRANSPARENT)),
                text_color: cfg.text_muted,
                border: Border::default(),
                shadow: Shadow::default(),
                snap: true,
            },
        }
    }
}
