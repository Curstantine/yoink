use std::sync::Arc;

use tracing::{error, info};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    StartAll,
    PauseAll,
    Quit,
}

const MENU_ID_SHOW: &str = "yoink.tray.show";
const MENU_ID_START_ALL: &str = "yoink.tray.start_all";
const MENU_ID_PAUSE_ALL: &str = "yoink.tray.pause_all";
const MENU_ID_QUIT: &str = "yoink.tray.quit";

pub struct TrayController {
    _tray_icon: TrayIcon,
}

impl TrayController {
    pub fn new() -> Option<Self> {
        let icon = load_tray_icon()?;

        let menu = Menu::new();
        let show_item = MenuItem::with_id(MENU_ID_SHOW, "Show Yoink", true, None);
        let start_item = MenuItem::with_id(MENU_ID_START_ALL, "Start All Downloads", true, None);
        let pause_item = MenuItem::with_id(MENU_ID_PAUSE_ALL, "Pause All Downloads", true, None);
        let quit_item = MenuItem::with_id(MENU_ID_QUIT, "Quit", true, None);

        if let Err(e) = menu.append_items(&[
            &show_item,
            &PredefinedMenuItem::separator(),
            &start_item,
            &pause_item,
            &PredefinedMenuItem::separator(),
            &quit_item,
        ]) {
            error!("Failed to build tray menu: {e}");
            return None;
        }

        match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Yoink")
            .with_icon(icon)
            .build()
        {
            Ok(tray_icon) => {
                info!("System tray icon initialized");
                Some(Self {
                    _tray_icon: tray_icon,
                })
            }
            Err(e) => {
                error!("Failed to create system tray icon: {e}");
                None
            }
        }
    }

    pub fn poll_actions() -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    actions.push(TrayAction::ShowWindow);
                }
                _ => {}
            }
        }

        while let Ok(event) = MenuEvent::receiver().try_recv() {
            match event.id.0.as_str() {
                MENU_ID_SHOW => actions.push(TrayAction::ShowWindow),
                MENU_ID_START_ALL => actions.push(TrayAction::StartAll),
                MENU_ID_PAUSE_ALL => actions.push(TrayAction::PauseAll),
                MENU_ID_QUIT => actions.push(TrayAction::Quit),
                _ => {}
            }
        }

        actions
    }
}

fn load_tray_icon() -> Option<tray_icon::Icon> {
    let bytes: Arc<[u8]> = Arc::from(include_bytes!("../../../assets/yoink.png").as_slice());
    let img = image::load_from_memory(&bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    tray_icon::Icon::from_rgba(img.into_raw(), width, height).ok()
}
