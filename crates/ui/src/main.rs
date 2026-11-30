#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use app::App;
use config::{AppConfig, AppState};
use iced::{
    Size,
    window::{self, Position},
};
use tracing::info;

mod app;
mod message;
mod tray;
mod views;
#[cfg(target_os = "windows")]
mod window_decorations;

fn main() -> iced::Result {
    updater::init();

    path::init_app_start_time();

    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let state = AppState::load();
    let config = AppConfig::load();
    let app_config = config.clone();
    let app_state = state.clone();

    let mut builder = iced::daemon(
        move || App::new_with(app_config.clone(), app_state.clone()),
        App::update,
        App::view,
    )
    .title(App::title)
    .theme(App::theme)
    .subscription(App::subscription);

    if let Some(ref font_name) = config.fonts.ui {
        info!("Setting default font from saved config to: {font_name}");
        builder = builder.default_font(font::font_from_family_name(Some(font_name)));
    }

    builder.run()
}

pub fn build_window_settings(config: &AppConfig, width: f32, height: f32) -> window::Settings {
    let app_icon =
        iced::window::icon::from_file_data(include_bytes!("../../../assets/yoink.png"), None).ok();

    let mut window_settings = window::Settings {
        icon: app_icon,
        size: Size::new(width, height),
        min_size: Some(Size::new(
            config::WINDOW_MIN_WIDTH,
            config::WINDOW_MIN_HEIGHT,
        )),
        position: Position::Centered,
        decorations: !config.custom_titlebar,
        exit_on_close_request: false,
        ..Default::default()
    };

    #[cfg(target_os = "windows")]
    {
        use iced::window::settings::platform::CornerPreference;
        window_settings.platform_specific.undecorated_shadow = true;
        window_settings.platform_specific.corner_preference = CornerPreference::Round;
    }

    #[cfg(target_os = "linux")]
    {
        window_settings.platform_specific.application_id = path::app_name().to_string();
    }

    window_settings
}
