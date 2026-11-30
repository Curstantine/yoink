use iced::widget::{Space, Widget, container, mouse_area, row};
use iced::{Alignment, Element, Length, Padding};

use cadence_component::{button, icons, styles, text};
use cadence_font::Font;
use cadence_theme::ThemeConfig;
use cadence_window::{WindowControlMessages, window_controls_row};

use config::ViewTab;

use crate::message::Message;

pub const TITLEBAR_HEIGHT: f32 = 32.0;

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
        font: impl Into<Font>,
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
            nav_row = nav_row.push(window_controls_row(
                theme_cfg,
                is_maximized,
                is_focused,
                WindowControlMessages {
                    on_minimize: Message::WindowMinimize,
                    on_toggle_maximize: Message::WindowToggleMaximize,
                    on_close: Message::WindowClose,
                },
            ));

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
