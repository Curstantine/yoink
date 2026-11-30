use iced::widget::{Widget, column, pick_list, row, text_input, toggler};
use iced::{Element, Length};

use cadence_component::{self as component, styles};
use cadence_font::Font;
use cadence_theme::ThemeConfig;

use model::ProxyMode;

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
        "Connection & proxy",
        Some("Configure global bandwidth throttling and HTTP or SOCKS5 proxy settings"),
    );

    let speed_card = component::settings_card(
        theme_cfg,
        font,
        "Speed limiter",
        column![
            component::settings_row(
                theme_cfg,
                font,
                "Enable global speed limit",
                "Throttle total download bandwidth across all active workers",
                toggler(ctx.cfg.speed_limit_enabled)
                    .on_toggle(Message::ToggleSpeedLimit)
                    .size(TOGGLER_SIZE)
                    .style(styles::toggler_style(theme_cfg)),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Speed limit (KB/s)",
                "Maximum aggregate download speed in kilobytes per second",
                text_input("2048", ctx.cfg.speed_limit_kbps.to_string())
                    .on_input(Message::SetSpeedLimitKbps)
                    .padding(INPUT_PADDING)
                    .size(font.px(12.0))
                    .width(Length::Fixed(140.0))
                    .style(styles::search_input_style(theme_cfg)),
            ),
        ]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    let proxy_selector = pick_list(
        Some(ctx.cfg.proxy.mode),
        &ProxyMode::ALL[..],
        |m: &ProxyMode| m.label().to_string(),
    )
    .on_select(Message::SetProxyMode)
    .font(font.family)
    .padding(INPUT_PADDING)
    .text_size(font.px(12.0))
    .handle(pick_list::Handle::Arrow {
        size: Some(11.0.into()),
    })
    .width(Length::Fixed(SETTING_DROPDOWN_WIDTH))
    .style(styles::pick_list_style(theme_cfg))
    .menu_style(styles::menu_style(theme_cfg));

    let proxy_card = component::settings_card(
        theme_cfg,
        font,
        "Proxy",
        column![
            component::settings_row(
                theme_cfg,
                font,
                "Proxy mode",
                "Route plugin API calls and downloads through a proxy",
                proxy_selector,
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Proxy host & port",
                "Hostname/IP and port number",
                row![
                    text_input("127.0.0.1", &ctx.cfg.proxy.host)
                        .on_input(Message::SetProxyHost)
                        .padding(INPUT_PADDING)
                        .size(font.px(12.0))
                        .width(Length::Fixed(170.0))
                        .style(styles::search_input_style(theme_cfg)),
                    text_input("1080", ctx.cfg.proxy.port.to_string())
                        .on_input(Message::SetProxyPort)
                        .padding(INPUT_PADDING)
                        .size(font.px(12.0))
                        .width(Length::Fixed(80.0))
                        .style(styles::search_input_style(theme_cfg)),
                ]
                .spacing(SPACE_MD),
            ),
            component::settings_row(
                theme_cfg,
                font,
                "Proxy credentials (optional)",
                "Username and password for authenticated proxies",
                row![
                    text_input("Username", ctx.cfg.proxy.username.as_deref().unwrap_or(""))
                        .on_input(Message::SetProxyUsername)
                        .padding(INPUT_PADDING)
                        .size(font.px(12.0))
                        .width(Length::Fixed(122.0))
                        .style(styles::search_input_style(theme_cfg)),
                    text_input("Password", ctx.cfg.proxy.password.as_deref().unwrap_or(""))
                        .secure(true)
                        .on_input(Message::SetProxyPassword)
                        .padding(INPUT_PADDING)
                        .size(font.px(12.0))
                        .width(Length::Fixed(122.0))
                        .style(styles::search_input_style(theme_cfg)),
                ]
                .spacing(SPACE_MD),
            ),
        ]
        .spacing(SECTION_SPACING)
        .boxed(),
    );

    column![header, speed_card, proxy_card]
        .spacing(PAGE_SPACING)
        .boxed()
}
