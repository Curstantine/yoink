use config::ViewTab;
use iced::mouse::Interaction;
use iced::widget::{column, container, mouse_area, row, Space, Widget};
use iced::window::Direction;
use iced::{Alignment, Element, Length, Padding};

use crate::message::Message;
use component::{button, icons, styles, text};
use theme::ThemeConfig;

pub const TITLEBAR_HEIGHT: f32 = 32.0;
const RESIZE_EDGE_PX: f32 = 5.0;
const RESIZE_CORNER_PX: f32 = 8.0;

pub struct TitlebarView;

fn view_tab_icon_svg(tab: ViewTab) -> &'static str {
    match tab {
        ViewTab::Downloads => icons::DOWNLOAD_SVG,
        ViewTab::LinkGrabber => icons::QUEUE_SVG,
        ViewTab::Settings => icons::SETTINGS_SVG,
    }
}

impl TitlebarView {
    #[allow(clippy::too_many_arguments)]
    pub fn view<'a>(
        theme_cfg: &'a ThemeConfig,
        font: impl Into<font::Font>,
        active_tab: ViewTab,
        hovered_tab: Option<ViewTab>,
        grabber_count: usize,
        active_downloads: usize,
        custom_titlebar: bool,
        is_maximized: bool,
        is_focused: bool,
    ) -> Element<'a, Message> {
        let font = font.into();

        let mut nav_row = row![].spacing(4).align_y(Alignment::Center);

        for tab in ViewTab::NAV_TABS {
            let is_selected = active_tab == tab;
            let is_hovered = hovered_tab == Some(tab);
            let color = if is_selected {
                theme_cfg.primary
            } else if is_hovered {
                theme_cfg.text
            } else {
                theme_cfg.text_muted
            };

            let label = match tab {
                ViewTab::Downloads if active_downloads > 0 => {
                    format!("Downloads ({active_downloads})")
                }
                ViewTab::LinkGrabber if grabber_count > 0 => {
                    format!("Queue ({grabber_count})")
                }
                _ => tab.label().to_string(),
            };

            let tab_inner = row![
                icons::icon(view_tab_icon_svg(tab), 12.0, color),
                text(font, label)
                    .size(font.px(11.0))
                    .line_height(1.0)
                    .color(color),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let tab_container =
                container(tab_inner)
                    .padding([5, 10])
                    .style(styles::header_tab_container(
                        theme_cfg,
                        is_selected,
                        is_hovered,
                        false,
                    ));

            let btn = mouse_area(tab_container)
                .on_press(Message::SelectTab(tab))
                .on_enter(Message::TabHovered(Some(tab)))
                .on_exit(Message::TabHovered(None))
                .boxed();

            nav_row = nav_row.push(btn);
        }

        let settings_btn = button(icons::icon(
            icons::SETTINGS_SVG,
            14.0,
            if active_tab == ViewTab::Settings {
                theme_cfg.primary
            } else {
                theme_cfg.text_muted
            },
        ))
        .padding([4, 8])
        .style(styles::icon_control_button(theme_cfg))
        .on_press(Message::SelectTab(ViewTab::Settings));

        if custom_titlebar {
            let drag_space = mouse_area(
                Space::new()
                    .width(Length::Fill)
                    .height(Length::Fixed(TITLEBAR_HEIGHT)),
            )
            .on_press(Message::TitlebarPressed)
            .on_right_press(Message::WindowShowSystemMenu);
            nav_row = nav_row.push(drag_space.boxed());
            nav_row = nav_row.push(settings_btn.boxed());
            nav_row = nav_row.push(window_controls_row(theme_cfg, is_maximized, is_focused));

            let pad = Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 12.0,
            };
            container(nav_row.padding(pad).height(TITLEBAR_HEIGHT))
                .style(styles::top_bar_container(theme_cfg))
                .width(Length::Fill)
                .height(Length::Fixed(TITLEBAR_HEIGHT))
                .boxed()
        } else {
            nav_row = nav_row.push(Space::new().width(Length::Fill).boxed());
            nav_row = nav_row.push(settings_btn.boxed());

            container(nav_row.padding([4, 12]).height(TITLEBAR_HEIGHT))
                .style(styles::top_bar_container(theme_cfg))
                .width(Length::Fill)
                .height(Length::Fixed(TITLEBAR_HEIGHT))
                .boxed()
        }
    }
}

pub fn window_controls_row<'a>(
    theme_cfg: &'a ThemeConfig,
    is_maximized: bool,
    is_focused: bool,
) -> Element<'a, Message> {
    let min_btn = window_control_btn(
        icons::WINDOW_MINIMIZE_SVG,
        #[cfg(windows)]
        "\u{E921}",
        theme_cfg,
        false,
        is_focused,
        None,
        Message::WindowMinimize,
    );

    #[cfg(target_os = "windows")]
    let max_override = crate::window_decorations::snap_layouts::maximize_button_status();
    #[cfg(not(target_os = "windows"))]
    let max_override = None;

    let max_btn = window_control_btn(
        if is_maximized {
            icons::WINDOW_RESTORE_SVG
        } else {
            icons::WINDOW_MAXIMIZE_SVG
        },
        #[cfg(windows)]
        if is_maximized { "\u{E923}" } else { "\u{E922}" },
        theme_cfg,
        false,
        is_focused,
        max_override,
        Message::WindowToggleMaximize,
    );

    let close_btn = window_control_btn(
        icons::WINDOW_CLOSE_SVG,
        #[cfg(windows)]
        "\u{E8BB}",
        theme_cfg,
        true,
        is_focused,
        None,
        Message::WindowClose,
    );

    row![min_btn, max_btn, close_btn]
        .align_y(Alignment::Center)
        .height(Length::Fill)
        .boxed()
}

fn window_control_btn<'a>(
    svg_str: &'static str,
    #[cfg(windows)] win_glyph: &'static str,
    theme_cfg: &'a ThemeConfig,
    is_close: bool,
    is_focused: bool,
    override_status: Option<iced::widget::button::Status>,
    on_press: Message,
) -> Element<'a, Message> {
    const ICON_SIZE: f32 = 14.0;
    const BTN_WIDTH: f32 = if cfg!(windows) { 46.0 } else { 42.0 };

    let icon_color = if is_focused {
        theme_cfg.text
    } else {
        theme_cfg.text_muted
    };

    #[cfg(windows)]
    let content: Element<'a, Message> = font::windows_caption_font()
        .map(|font| {
            iced::widget::text(win_glyph)
                .font(font)
                .size(10)
                .line_height(1.0)
                .boxed()
        })
        .unwrap_or_else(|| icons::icon(svg_str, ICON_SIZE, icon_color).boxed());

    #[cfg(not(windows))]
    let content: Element<'a, Message> = icons::icon(svg_str, ICON_SIZE, icon_color).boxed();

    button(
        container(content)
            .width(Length::Fixed(BTN_WIDTH))
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .height(Length::Fill)
    .padding(0)
    .style(styles::window_control_button(
        theme_cfg,
        is_close,
        is_focused,
        override_status,
    ))
    .on_press(on_press)
    .boxed()
}

fn resize_zone<'a>(
    width: Length,
    height: Length,
    direction: Direction,
    interaction: Interaction,
) -> Element<'a, Message> {
    mouse_area(Space::new().width(width).height(height))
        .on_press(Message::WindowDragResize(direction))
        .interaction(interaction)
        .boxed()
}

pub fn resize_handles_overlay<'a>() -> Element<'a, Message> {
    let top_row = row![
        resize_zone(
            Length::Fixed(RESIZE_CORNER_PX),
            Length::Fixed(RESIZE_EDGE_PX),
            Direction::NorthWest,
            Interaction::ResizingDiagonallyDown,
        ),
        resize_zone(
            Length::Fill,
            Length::Fixed(RESIZE_EDGE_PX),
            Direction::North,
            Interaction::ResizingVertically,
        ),
        resize_zone(
            Length::Fixed(RESIZE_CORNER_PX),
            Length::Fixed(RESIZE_EDGE_PX),
            Direction::NorthEast,
            Interaction::ResizingDiagonallyUp,
        ),
    ];

    let mid_row = row![
        resize_zone(
            Length::Fixed(RESIZE_EDGE_PX),
            Length::Fill,
            Direction::West,
            Interaction::ResizingHorizontally,
        ),
        Space::new().width(Length::Fill).height(Length::Fill),
        resize_zone(
            Length::Fixed(RESIZE_EDGE_PX),
            Length::Fill,
            Direction::East,
            Interaction::ResizingHorizontally,
        ),
    ];

    let bottom_row = row![
        resize_zone(
            Length::Fixed(RESIZE_CORNER_PX),
            Length::Fixed(RESIZE_EDGE_PX),
            Direction::SouthWest,
            Interaction::ResizingDiagonallyUp,
        ),
        resize_zone(
            Length::Fill,
            Length::Fixed(RESIZE_EDGE_PX),
            Direction::South,
            Interaction::ResizingVertically,
        ),
        resize_zone(
            Length::Fixed(RESIZE_CORNER_PX),
            Length::Fixed(RESIZE_EDGE_PX),
            Direction::SouthEast,
            Interaction::ResizingDiagonallyDown,
        ),
    ];

    column![top_row, mid_row, bottom_row]
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}
