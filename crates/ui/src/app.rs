use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

use clipboard::ClipboardWatcher;
use component::{border_vert, styles, ContextMenuAction, ContextMenuState};
use config::{AppConfig, AppState, SettingsTab, ViewTab};
use crossbeam_channel::Receiver;
use engine::{DownloadEngine, EngineCommand, EngineEvent};
use iced::futures::SinkExt;
use iced::widget::{column, container, stack, Space, Widget};
use iced::{Element, Subscription, Task, Theme};
use model::{
    AfterAllAction, ChecksumAlgorithm, DownloadItem, DownloadPackage, GrabbedLink,
    GrabbedPackage, HistoryEntry, LinkStatus, LogEntry, LogLevel,
};
use plugin::{extract_urls_from_text, host_from_url, merge_plugin_setting, PluginManager, PluginSnapshot};
use theme::ThemeManager;
use tracing::info;
use uuid::Uuid;

use crate::message::Message;
use crate::tray::TrayController;
use crate::views::{
    downloads, linkgrabber, settings, status_bar,
    titlebar::{resize_handles_overlay, TitlebarView, TITLEBAR_HEIGHT},
};

pub struct App {
    config: AppConfig,
    state: AppState,
    theme_manager: ThemeManager,
    engine: DownloadEngine,
    clipboard_watcher: ClipboardWatcher,
    clipboard_rx: Receiver<Vec<String>>,

    packages: Vec<DownloadPackage>,
    grabbed_packages: Vec<GrabbedPackage>,
    plugin_snapshots: Vec<PluginSnapshot>,
    logs: Vec<LogEntry>,
    history: Vec<HistoryEntry>,
    speed_history: VecDeque<u64>,

    // UI State
    main_window_id: Option<iced::window::Id>,
    window_size: iced::Size,
    is_maximized: bool,
    is_window_focused: bool,
    hovered_tab: Option<ViewTab>,
    last_titlebar_press: Option<std::time::Instant>,
    tray: Option<TrayController>,
    font_families: Vec<String>,

    // Downloads view state
    downloads_search: String,
    selected_download_id: Option<Uuid>,
    inspector_checksum_algo: ChecksumAlgorithm,
    inspector_checksum_input: String,

    // LinkGrabber view state
    grabber_quick_url: String,
    grabber_selection_anchor: Option<(Uuid, Uuid)>,
    modifiers: iced::keyboard::Modifiers,
    active_link_checks: usize,

    // Plugins view state
    plugin_test_url: String,
    plugin_test_result: Option<String>,

    // Logs view state
    log_filter: Option<LogLevel>,

    // Settings view state
    new_password_input: String,
    context_menu: Option<ContextMenuState>,
    update_status: updater::UpdateStatus,
}

impl App {
    pub fn new_with(config: AppConfig, state: AppState) -> (Self, Task<Message>) {
        info!("Initializing Yoink Download Manager");

        let mut theme_manager = ThemeManager::new();
        theme_manager.set_theme(&config.theme_name);

        let engine = DownloadEngine::start(config.clone(), path::database_file());
        let plugin_snapshots = engine.plugins().snapshots();

        let (cb_tx, cb_rx) = crossbeam_channel::unbounded();
        let clipboard_watcher = ClipboardWatcher::start(config.clipboard_monitor_enabled, cb_tx);

        let tray = if config.minimize_to_tray {
            TrayController::new()
        } else {
            None
        };

        let (win_id, open_task) = iced::window::open(crate::build_window_settings(
            &config,
            state.window_width,
            state.window_height,
        ));

        let app = Self {
            window_size: iced::Size::new(state.window_width, state.window_height),
            config,
            state,
            theme_manager,
            engine,
            clipboard_watcher,
            clipboard_rx: cb_rx,
            packages: Vec::new(),
            grabbed_packages: Vec::new(),
            plugin_snapshots,
            logs: vec![LogEntry {
                timestamp: chrono::Utc::now().timestamp(),
                level: LogLevel::Info,
                source: "core".to_string(),
                message: "Yoink started".to_string(),
            }],
            history: Vec::new(),
            speed_history: VecDeque::from(vec![0; 24]),
            main_window_id: Some(win_id),
            is_maximized: false,
            is_window_focused: true,
            hovered_tab: None,
            last_titlebar_press: None,
            tray,
            font_families: Vec::new(),
            downloads_search: String::new(),
            selected_download_id: None,
            inspector_checksum_algo: ChecksumAlgorithm::Sha256,
            inspector_checksum_input: String::new(),
            grabber_quick_url: String::new(),
            grabber_selection_anchor: None,
            modifiers: iced::keyboard::Modifiers::empty(),
            active_link_checks: 0,
            plugin_test_url: String::new(),
            plugin_test_result: None,
            log_filter: None,
            new_password_input: String::new(),
            context_menu: None,
            update_status: updater::UpdateStatus::Checking,
        };

        let history_task = load_history_task();
        let fonts_task = Task::perform(
            async { tokio::task::spawn_blocking(font::list_font_families).await.unwrap_or_default() },
            Message::FontsLoaded,
        );
        let update_task = Task::perform(updater::check_for_updates(), Message::UpdateCheckFinished);

        (
            app,
            Task::batch([
                open_task.map(Message::WindowOpened),
                history_task,
                fonts_task,
                update_task,
            ]),
        )
    }

    pub fn title(&self, _window: iced::window::Id) -> String {
        #[cfg(debug_assertions)]
        return "Yoink [DEBUG]".to_string();
        #[cfg(not(debug_assertions))]
        return "Yoink".to_string();
    }

    pub fn theme(&self, _window: iced::window::Id) -> Theme {
        self.theme_manager.theme()
    }

    fn cursor_position(&self) -> iced::Point {
        let x = f32::from_bits(LAST_CURSOR_X.load(std::sync::atomic::Ordering::Relaxed));
        let y = f32::from_bits(LAST_CURSOR_Y.load(std::sync::atomic::Ordering::Relaxed));
        iced::Point::new(x, y)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let any_active = self
            .packages
            .iter()
            .flat_map(|p| p.items.iter())
            .any(|i| i.status.is_active());
        let interval = if any_active {
            Duration::from_millis(120)
        } else {
            Duration::from_millis(350)
        };
        let subs = vec![
            iced::time::every(interval).map(|_| Message::EngineTick),
            iced::event::listen_with(handle_window_event),
        ];
        Subscription::batch(subs)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::EngineTick => {
                for ev in self.engine.drain_events() {
                    match ev {
                        EngineEvent::Snapshot(pkgs) => {
                            self.packages = pkgs;
                        }
                        EngineEvent::ItemUpdated(updated) => {
                            if let Some(slot) = self
                                .packages
                                .iter_mut()
                                .flat_map(|p| p.items.iter_mut())
                                .find(|i| i.id == updated.id)
                            {
                                *slot = updated;
                            }
                        }
                        EngineEvent::ItemProgress {
                            id,
                            downloaded_bytes,
                            total_bytes,
                            speed_bps,
                            chunks,
                        } => {
                            if let Some(item) = self
                                .packages
                                .iter_mut()
                                .flat_map(|p| p.items.iter_mut())
                                .find(|i| i.id == id)
                            {
                                item.downloaded_bytes = downloaded_bytes;
                                if total_bytes.is_some() {
                                    item.total_bytes = total_bytes;
                                }
                                item.speed_bps = speed_bps;
                                item.chunks = chunks;
                            }
                        }
                        EngineEvent::ExtractProgress {
                            id,
                            progress,
                            current_file,
                        } => {
                            if let Some(item) = self
                                .packages
                                .iter_mut()
                                .flat_map(|p| p.items.iter_mut())
                                .find(|i| i.id == id)
                            {
                                item.extract_status = model::ExtractStatus::Extracting {
                                    progress,
                                    current_file,
                                };
                            }
                        }
                        EngineEvent::Log {
                            level,
                            source,
                            message,
                        } => {
                            self.push_log(level, source, message);
                        }
                        EngineEvent::AllDownloadsFinished => {
                            self.push_log(
                                LogLevel::Info,
                                "scheduler".into(),
                                "All queued downloads finished".into(),
                            );
                            let reload = load_history_task();
                            match self.config.after_all_action {
                                AfterAllAction::DoNothing => return reload,
                                AfterAllAction::QuitApp => {
                                    self.engine.send(EngineCommand::Shutdown);
                                    return iced::exit();
                                }
                                AfterAllAction::ShutdownOs => {
                                    trigger_os_power_action(false);
                                    return reload;
                                }
                                AfterAllAction::SleepOs => {
                                    trigger_os_power_action(true);
                                    return reload;
                                }
                            }
                        }
                    }
                }

                // Sample total speed for sparkline
                let total_speed: u64 = self
                    .packages
                    .iter()
                    .flat_map(|p| p.items.iter())
                    .filter(|i| matches!(i.status, model::DownloadStatus::Downloading))
                    .map(|i| i.speed_bps)
                    .sum();
                if self.speed_history.len() >= 24 {
                    self.speed_history.pop_front();
                }
                self.speed_history.push_back(total_speed);

                // Poll clipboard watcher
                let mut tasks = Vec::new();
                while let Ok(urls) = self.clipboard_rx.try_recv() {
                    if self.config.auto_start_downloads {
                        tasks.push(self.analyze_and_stage_task(
                            urls,
                            String::new(),
                            self.config.default_download_dir.clone(),
                            self.config.extract.enabled,
                            None,
                            true,
                        ));
                    } else {
                        tasks.push(self.analyze_and_stage_task(
                            urls,
                            String::new(),
                            self.config.default_download_dir.clone(),
                            self.config.extract.enabled,
                            None,
                            false,
                        ));
                    }
                }

                // Poll system tray actions
                for action in TrayController::poll_actions() {
                    tasks.push(self.update(Message::TrayAction(action)));
                }

                Task::batch(tasks)
            }

            // Navigation & Window
            Message::SelectTab(tab) => {
                self.context_menu = None;
                self.state.active_tab = tab;
                self.state.save();
                if tab == ViewTab::Settings && self.state.settings_tab == SettingsTab::Logs {
                    return load_history_task();
                }
                Task::none()
            }
            Message::TabHovered(tab) => {
                self.hovered_tab = tab;
                Task::none()
            }
            Message::SelectSettingsTab(tab) => {
                self.context_menu = None;
                self.state.settings_tab = tab;
                self.state.save();
                if tab == SettingsTab::Logs {
                    return load_history_task();
                }
                Task::none()
            }
            Message::OpenContextMenu(target) => {
                self.context_menu = Some(ContextMenuState {
                    position: self.cursor_position(),
                    target,
                });
                Task::none()
            }
            Message::ContextMenu(action) => self.handle_context_menu_action(action),
            Message::WindowOpened(id) => {
                self.main_window_id = Some(id);
                self.is_window_focused = true;
                let mut tasks = Vec::new();
                #[cfg(target_os = "windows")]
                tasks.push(crate::window_decorations::sync_titlebar_theme(
                    Some(id),
                    &self.theme_manager.current_config,
                ));
                #[cfg(target_os = "windows")]
                tasks.push(crate::window_decorations::snap_layouts::install_hook(
                    id,
                    self.config.custom_titlebar,
                    TITLEBAR_HEIGHT,
                ));
                tasks.push(iced::window::is_maximized(id).map(Message::WindowMaximizedChanged));
                Task::batch(tasks)
            }
            Message::WindowClosed(id) => {
                if self.main_window_id == Some(id) {
                    self.main_window_id = None;
                }
                if !self.config.minimize_to_tray {
                    self.engine.send(EngineCommand::Shutdown);
                    return iced::exit();
                }
                Task::none()
            }
            Message::WindowResized(size) => {
                self.window_size = size;
                self.state.window_width = size.width;
                self.state.window_height = size.height;
                self.state.save();
                iced::window::oldest()
                    .and_then(iced::window::is_maximized)
                    .map(Message::WindowMaximizedChanged)
            }
            Message::WindowMaximizedChanged(max) => {
                self.is_maximized = max;
                Task::none()
            }
            Message::WindowFocusedChanged(focused) => {
                self.is_window_focused = focused;
                Task::none()
            }
            Message::WindowMinimize => {
                iced::window::oldest().and_then(|id| iced::window::minimize(id, true))
            }
            Message::WindowToggleMaximize => iced::window::oldest().and_then(|id| {
                Task::batch([
                    iced::window::toggle_maximize(id),
                    iced::window::is_maximized(id).map(Message::WindowMaximizedChanged),
                ])
            }),
            Message::WindowClose => {
                if self.config.minimize_to_tray {
                    if self.tray.is_none() {
                        self.tray = TrayController::new();
                    }
                    if let Some(id) = self.main_window_id.take() {
                        return iced::window::close(id);
                    }
                    Task::none()
                } else {
                    self.engine.send(EngineCommand::Shutdown);
                    iced::exit()
                }
            }
            Message::TitlebarPressed => {
                let now = std::time::Instant::now();
                let is_double = self
                    .last_titlebar_press
                    .is_some_and(|prev| now.duration_since(prev).as_millis() < 350);
                if is_double {
                    self.last_titlebar_press = None;
                    iced::window::oldest().and_then(iced::window::toggle_maximize)
                } else {
                    self.last_titlebar_press = Some(now);
                    iced::window::oldest().and_then(iced::window::drag)
                }
            }
            Message::WindowShowSystemMenu => {
                iced::window::oldest().and_then(iced::window::show_system_menu)
            }
            Message::WindowDragResize(dir) => {
                if self.is_maximized {
                    Task::none()
                } else {
                    iced::window::oldest().and_then(move |id| iced::window::drag_resize(id, dir))
                }
            }
            Message::ModifiersChanged(mods) => {
                self.modifiers = mods;
                Task::none()
            }
            Message::TrayAction(action) => match action {
                crate::tray::TrayAction::ShowWindow => {
                    if let Some(id) = self.main_window_id {
                        Task::batch([
                            iced::window::minimize(id, false),
                            iced::window::gain_focus(id),
                        ])
                    } else {
                        let (id, t) = iced::window::open(crate::build_window_settings(
                            &self.config,
                            self.state.window_width,
                            self.state.window_height,
                        ));
                        self.main_window_id = Some(id);
                        t.map(Message::WindowOpened)
                    }
                }
                crate::tray::TrayAction::StartAll => {
                    self.engine.send(EngineCommand::StartAll);
                    Task::none()
                }
                crate::tray::TrayAction::PauseAll => {
                    self.engine.send(EngineCommand::PauseAll);
                    Task::none()
                }
                crate::tray::TrayAction::Quit => {
                    self.engine.send(EngineCommand::Shutdown);
                    iced::exit()
                }
            },

            // LinkGrabber
            Message::GrabberQuickUrlChanged(s) => {
                self.grabber_quick_url = s;
                Task::none()
            }
            Message::GrabberQuickAdd => {
                let urls = extract_urls_from_text(&self.grabber_quick_url);
                if urls.is_empty() {
                    return Task::none();
                }
                self.grabber_quick_url.clear();
                self.analyze_and_stage_task(
                    urls,
                    String::new(),
                    self.config.default_download_dir.clone(),
                    self.config.extract.enabled,
                    None,
                    false,
                )
            }
            Message::GrabberPasteClipboard => {
                if self.state.active_tab == ViewTab::LinkGrabber {
                    if let Some(text) = ClipboardWatcher::get_text() {
                        let urls = extract_urls_from_text(&text);
                        if !urls.is_empty() {
                            return self.analyze_and_stage_task(
                                urls,
                                String::new(),
                                self.config.default_download_dir.clone(),
                                self.config.extract.enabled,
                                None,
                                false,
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::GrabberLinksAnalyzed {
                packages,
                start_immediately,
            } => {
                self.active_link_checks = self.active_link_checks.saturating_sub(1);
                if start_immediately {
                    for pkg in packages {
                        self.enqueue_grabbed_package(pkg, false);
                    }
                } else {
                    self.grabbed_packages.extend(packages);
                }
                Task::none()
            }
            Message::GrabberTogglePackageExpanded(pid) => {
                if let Some(p) = self.grabbed_packages.iter_mut().find(|p| p.id == pid) {
                    p.expanded = !p.expanded;
                }
                Task::none()
            }
            Message::GrabberToggleLinkSelected(pid, lid) => {
                if self.modifiers.shift() {
                    if let Some((anchor_pkg, anchor_link)) = self.grabber_selection_anchor {
                        let mut flat = Vec::new();
                        for p in &self.grabbed_packages {
                            for l in &p.links {
                                flat.push((p.id, l.id));
                            }
                        }
                        if let (Some(a), Some(b)) = (
                            flat.iter()
                                .position(|&(p, l)| p == anchor_pkg && l == anchor_link),
                            flat.iter().position(|&(p, l)| p == pid && l == lid),
                        ) {
                            let anchor_selected = self
                                .grabbed_packages
                                .iter()
                                .find(|p| p.id == anchor_pkg)
                                .and_then(|p| p.links.iter().find(|l| l.id == anchor_link))
                                .map(|l| l.selected)
                                .unwrap_or(true);
                            let (start, end) = if a <= b { (a, b) } else { (b, a) };
                            let target_ids: std::collections::HashSet<(Uuid, Uuid)> =
                                flat[start..=end].iter().copied().collect();
                            for p in &mut self.grabbed_packages {
                                for l in &mut p.links {
                                    if target_ids.contains(&(p.id, l.id)) {
                                        l.selected = anchor_selected;
                                    }
                                }
                            }
                            return Task::none();
                        }
                    }
                }
                if let Some(p) = self.grabbed_packages.iter_mut().find(|p| p.id == pid) {
                    if let Some(l) = p.links.iter_mut().find(|l| l.id == lid) {
                        l.selected = !l.selected;
                    }
                }
                self.grabber_selection_anchor = Some((pid, lid));
                Task::none()
            }
            Message::GrabberPackageNameChanged(pid, name) => {
                if let Some(p) = self.grabbed_packages.iter_mut().find(|p| p.id == pid) {
                    p.name = name;
                }
                Task::none()
            }
            Message::GrabberPackagePasswordChanged(pid, pw) => {
                if let Some(p) = self.grabbed_packages.iter_mut().find(|p| p.id == pid) {
                    p.archive_password = (!pw.trim().is_empty()).then_some(pw);
                }
                Task::none()
            }
            Message::GrabberPickPackageDir(pid) => Task::perform(
                async move {
                    let dir = rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf());
                    (pid, dir)
                },
                |(id, d)| Message::GrabberPackageDirPicked(id, d),
            ),
            Message::GrabberPackageDirPicked(pid, dir) => {
                if let Some(d) = dir {
                    if let Some(p) = self.grabbed_packages.iter_mut().find(|p| p.id == pid) {
                        p.save_dir = d;
                    }
                }
                Task::none()
            }
            Message::GrabberRemoveLink(pid, lid) => {
                if let Some(p) = self.grabbed_packages.iter_mut().find(|p| p.id == pid) {
                    p.links.retain(|l| l.id != lid);
                }
                self.grabbed_packages.retain(|p| !p.links.is_empty());
                Task::none()
            }
            Message::GrabberRemovePackage(pid) => {
                self.grabbed_packages.retain(|p| p.id != pid);
                Task::none()
            }
            Message::GrabberImportFile => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .add_filter("Text files", &["txt", "links"])
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::GrabberImportFilePicked,
            ),
            Message::GrabberImportFilePicked(path_opt) => {
                if let Some(p) = path_opt {
                    if let Ok(text) = std::fs::read_to_string(&p) {
                        let urls = extract_urls_from_text(&text);
                        if !urls.is_empty() {
                            return self.analyze_and_stage_task(
                                urls,
                                p.file_stem()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_default(),
                                self.config.default_download_dir.clone(),
                                self.config.extract.enabled,
                                None,
                                false,
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::GrabberExportFile => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_file_name("yoink_links.txt")
                        .save_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::GrabberExportFilePicked,
            ),
            Message::GrabberExportFilePicked(path_opt) => {
                if let Some(p) = path_opt {
                    let lines: Vec<String> = self
                        .grabbed_packages
                        .iter()
                        .flat_map(|pkg| pkg.links.iter().map(|l| l.url.clone()))
                        .collect();
                    let _ = std::fs::write(p, lines.join("\n"));
                }
                Task::none()
            }

            // Downloads
            Message::DownloadsSearchChanged(s) => {
                self.downloads_search = s;
                Task::none()
            }
            Message::DownloadsFilterChanged(f) => {
                self.state.download_filter = f;
                self.state.save();
                Task::none()
            }
            Message::ToggleInspector => {
                self.state.inspector_open = !self.state.inspector_open;
                self.state.save();
                Task::none()
            }
            Message::SelectDownloadItem(id) => {
                self.selected_download_id = Some(id);
                Task::none()
            }
            Message::StartAll => {
                self.engine.send(EngineCommand::StartAll);
                Task::none()
            }
            Message::PauseAll => {
                self.engine.send(EngineCommand::PauseAll);
                Task::none()
            }
            Message::StopAll => {
                self.engine.send(EngineCommand::StopAll);
                Task::none()
            }
            Message::ClearCompleted => {
                self.engine.send(EngineCommand::ClearCompleted);
                Task::none()
            }
            Message::StartItem(id) => {
                self.engine.send(EngineCommand::StartItem(id));
                Task::none()
            }
            Message::ForceStartItem(id) => {
                self.engine.send(EngineCommand::ForceStartItem(id));
                Task::none()
            }
            Message::PauseItem(id) => {
                self.engine.send(EngineCommand::PauseItem(id));
                Task::none()
            }
            Message::ResetItem(id) => {
                self.engine.send(EngineCommand::ResetItem(id));
                Task::none()
            }
            Message::SetItemPriority(id, p) => {
                self.engine
                    .send(EngineCommand::SetItemPriority { id, priority: p });
                Task::none()
            }
            Message::RemoveItem(id, delete_files) => {
                if self.selected_download_id == Some(id) {
                    self.selected_download_id = None;
                }
                self.engine
                    .send(EngineCommand::RemoveItem { id, delete_files });
                Task::none()
            }
            Message::StartPackage(id) => {
                self.engine.send(EngineCommand::StartPackage(id));
                Task::none()
            }
            Message::PausePackage(id) => {
                self.engine.send(EngineCommand::PausePackage(id));
                Task::none()
            }
            Message::TogglePackageExpanded(id) => {
                self.engine.send(EngineCommand::TogglePackageExpanded(id));
                Task::none()
            }
            Message::RemovePackage(id, delete_files) => {
                self.engine
                    .send(EngineCommand::RemovePackage { id, delete_files });
                Task::none()
            }
            Message::ExtractItem(id) => {
                self.engine.send(EngineCommand::ExtractItem(id));
                Task::none()
            }
            Message::OpenItemFile(p) => {
                let _ = path::open_file(&p);
                Task::none()
            }
            Message::RevealItemInFolder(p) => {
                let _ = path::reveal_in_file_manager(&p);
                Task::none()
            }
            Message::InspectorChecksumAlgoChanged(algo) => {
                self.inspector_checksum_algo = algo;
                Task::none()
            }
            Message::InspectorChecksumInputChanged(s) => {
                self.inspector_checksum_input = s;
                Task::none()
            }
            Message::InspectorVerifyChecksum => {
                if let Some(id) = self.selected_download_id {
                    self.engine.send(EngineCommand::VerifyChecksum {
                        id,
                        algorithm: self.inspector_checksum_algo,
                        expected_hex: self.inspector_checksum_input.clone(),
                    });
                }
                Task::none()
            }

            // Plugins
            Message::TogglePlugin(id, enabled) => {
                self.config.plugins.entry(id).or_default().enabled = enabled;
                self.config.save();
                self.engine
                    .send(EngineCommand::UpdateConfig(Box::new(self.config.clone())));
                self.engine.plugins().update_configs(&self.config.plugins);
                self.plugin_snapshots = self.engine.plugins().snapshots();
                Task::none()
            }
            Message::PluginSettingChanged {
                plugin_id,
                key,
                value,
            } => {
                merge_plugin_setting(&mut self.config.plugins, &plugin_id, &key, value);
                self.config.save();
                self.engine
                    .send(EngineCommand::UpdateConfig(Box::new(self.config.clone())));
                Task::none()
            }
            Message::PluginTestUrlChanged(s) => {
                self.plugin_test_url = s;
                Task::none()
            }
            Message::PluginTestProbe => {
                let url = self.plugin_test_url.trim().to_string();
                if url.is_empty() {
                    return Task::none();
                }
                let plugins = self.engine.plugins().clone();
                Task::perform(
                    async move {
                        match plugins.check_link(&url).await {
                            Ok((meta, res)) => format!(
                                "Matched [{}]: {:?} — {} ({})",
                                meta.name,
                                res.status,
                                res.filename.unwrap_or_else(|| "unknown".into()),
                                res.size
                                    .map(model::format_bytes)
                                    .unwrap_or_else(|| "size unknown".into())
                            ),
                            Err(e) => format!("Error: {e}"),
                        }
                    },
                    Message::PluginTestProbeFinished,
                )
            }
            Message::PluginTestProbeFinished(res) => {
                self.plugin_test_result = Some(res);
                Task::none()
            }

            // Logs & History
            Message::LogFilterChanged(lvl) => {
                self.log_filter = lvl;
                Task::none()
            }
            Message::ClearLogs => {
                self.logs.clear();
                Task::none()
            }
            Message::ClearHistory => Task::perform(
                async {
                    if let Ok(db) = db::DownloadDatabase::new(path::database_file()).await {
                        let _ = db.clear_history().await;
                    }
                    Vec::new()
                },
                Message::HistoryLoaded,
            ),
            Message::HistoryLoaded(h) => {
                self.history = h;
                Task::none()
            }

            // Settings
            Message::PickDefaultDownloadDir => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::DefaultDownloadDirPicked,
            ),
            Message::DefaultDownloadDirPicked(dir) => {
                if let Some(d) = dir {
                    self.config.default_download_dir = d;
                    self.save_and_sync_config();
                }
                Task::none()
            }
            Message::SetDefaultDownloadDirText(path_str) => {
                self.config.default_download_dir = PathBuf::from(path_str);
                self.save_and_sync_config();
                Task::none()
            }
            Message::ToggleCreatePackageSubfolder(v) => {
                self.config.create_package_subfolder = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetMaxConcurrentDownloads(v) => {
                self.config.max_concurrent_downloads = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetMaxChunksPerDownload(v) => {
                self.config.max_chunks_per_download = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetMaxDownloadsPerHost(v) => {
                self.config.max_downloads_per_host = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::ToggleSpeedLimit(v) => {
                self.config.speed_limit_enabled = v;
                self.save_and_sync_config();
                self.engine.send(EngineCommand::SetSpeedLimit(
                    self.config.effective_speed_limit_bps(),
                ));
                Task::none()
            }
            Message::SetSpeedLimitKbps(s) => {
                if let Ok(val) = s.trim().parse::<u64>() {
                    self.config.speed_limit_kbps = val;
                    self.save_and_sync_config();
                    self.engine.send(EngineCommand::SetSpeedLimit(
                        self.config.effective_speed_limit_bps(),
                    ));
                }
                Task::none()
            }
            Message::SetMaxRetries(v) => {
                self.config.max_retries = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetConflictPolicy(p) => {
                self.config.conflict_policy = p;
                self.save_and_sync_config();
                Task::none()
            }
            Message::ToggleClipboardMonitor(v) => {
                self.config.clipboard_monitor_enabled = v;
                self.clipboard_watcher.set_enabled(v);
                self.save_and_sync_config();
                Task::none()
            }
            Message::ToggleAutoStartDownloads(v) => {
                self.config.auto_start_downloads = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetAfterAllAction(a) => {
                self.config.after_all_action = a;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetPostDownloadCommand(s) => {
                self.config.post_download_command = (!s.trim().is_empty()).then_some(s);
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetProxyMode(m) => {
                self.config.proxy.mode = m;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetProxyHost(h) => {
                self.config.proxy.host = h;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetProxyPort(s) => {
                if let Ok(p) = s.trim().parse::<u16>() {
                    self.config.proxy.port = p;
                    self.save_and_sync_config();
                }
                Task::none()
            }
            Message::SetProxyUsername(u) => {
                self.config.proxy.username = (!u.trim().is_empty()).then_some(u);
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetProxyPassword(p) => {
                self.config.proxy.password = (!p.trim().is_empty()).then_some(p);
                self.save_and_sync_config();
                Task::none()
            }
            Message::ToggleExtractEnabled(v) => {
                self.config.extract.enabled = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::ToggleExtractSubfolder(v) => {
                self.config.extract.create_subfolder = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::ToggleExtractDeleteArchives(v) => {
                self.config.extract.delete_archives_after_extract = v;
                self.save_and_sync_config();
                Task::none()
            }
            Message::SetExtractOverwriteMode(m) => {
                self.config.extract.overwrite_mode = m;
                self.save_and_sync_config();
                Task::none()
            }
            Message::NewPasswordInputChanged(s) => {
                self.new_password_input = s;
                Task::none()
            }
            Message::AddExtractPassword => {
                let pw = self.new_password_input.trim().to_string();
                if !pw.is_empty() && !self.config.extract.password_list.contains(&pw) {
                    self.config.extract.password_list.push(pw);
                    self.new_password_input.clear();
                    self.save_and_sync_config();
                }
                Task::none()
            }
            Message::RemoveExtractPassword(idx) => {
                if idx < self.config.extract.password_list.len() {
                    self.config.extract.password_list.remove(idx);
                    self.save_and_sync_config();
                }
                Task::none()
            }
            Message::SelectTheme(name) => {
                if self.theme_manager.set_theme(&name) {
                    self.config.theme_name = name;
                    self.config.save();
                    #[cfg(target_os = "windows")]
                    return crate::window_decorations::sync_titlebar_theme(
                        self.main_window_id,
                        &self.theme_manager.current_config,
                    );
                }
                Task::none()
            }
            Message::ReloadThemes => {
                self.theme_manager.load_all_themes();
                Task::none()
            }
            Message::OpenConfigFolder => {
                let _ = path::open_directory(path::config_dir());
                Task::none()
            }
            Message::SelectFont(choice) => {
                let fam = if choice == "System Default" {
                    None
                } else {
                    Some(choice)
                };
                self.config.fonts.set_ui(fam);
                self.config.save();
                Task::none()
            }
            Message::FontsLoaded(f) => {
                self.font_families = f;
                Task::none()
            }
            Message::SetUiFontSize(sz) => {
                self.config.fonts.set_ui_size(sz);
                self.config.save();
                Task::none()
            }
            Message::ToggleCustomTitlebar(enabled) => {
                self.config.custom_titlebar = enabled;
                self.config.save();
                #[cfg(target_os = "windows")]
                crate::window_decorations::snap_layouts::sync_state(enabled, TITLEBAR_HEIGHT);
                iced::window::oldest().and_then(iced::window::toggle_decorations)
            }
            Message::ToggleMinimizeToTray(enabled) => {
                self.config.minimize_to_tray = enabled;
                self.tray = if enabled { TrayController::new() } else { None };
                self.config.save();
                Task::none()
            }

            // Updates
            Message::CheckForUpdates => {
                self.update_status = updater::UpdateStatus::Checking;
                Task::perform(updater::check_for_updates(), Message::UpdateCheckFinished)
            }
            Message::UpdateCheckFinished(result) => {
                self.update_status = match result {
                    Ok(Some(info)) => updater::UpdateStatus::Available(info),
                    Ok(None) => updater::UpdateStatus::UpToDate,
                    Err(err) => updater::UpdateStatus::Failed(err),
                };
                Task::none()
            }
            Message::StartUpdateDownload(info) => {
                self.update_status = updater::UpdateStatus::Downloading {
                    info: info.clone(),
                    percent: 0,
                };
                Task::stream(iced::stream::channel(100, async move |mut sender| {
                    let mut cb_sender = sender.clone();
                    let info_clone = info.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        updater::download_update(move |pct| {
                            let _ = cb_sender.try_send(Message::UpdateDownloadProgress(pct));
                        })
                    })
                    .await;

                    match res {
                        Ok(Ok(())) => {
                            let _ = sender
                                .send(Message::UpdateDownloadFinished(Ok(info_clone)))
                                .await;
                        }
                        Ok(Err(err)) => {
                            let _ = sender.send(Message::UpdateDownloadFinished(Err(err))).await;
                        }
                        Err(join_err) => {
                            let _ = sender
                                .send(Message::UpdateDownloadFinished(Err(join_err.to_string())))
                                .await;
                        }
                    }
                }))
            }
            Message::UpdateDownloadProgress(percent) => {
                if let updater::UpdateStatus::Downloading { ref info, .. } = self.update_status {
                    self.update_status = updater::UpdateStatus::Downloading {
                        info: info.clone(),
                        percent,
                    };
                }
                Task::none()
            }
            Message::UpdateDownloadFinished(result) => {
                self.update_status = match result {
                    Ok(info) => updater::UpdateStatus::ReadyToRestart { info },
                    Err(err) => updater::UpdateStatus::Failed(err),
                };
                Task::none()
            }
            Message::ApplyUpdateAndRestart => {
                self.state.save();
                self.config.save();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(updater::apply_update_and_restart)
                            .await
                            .map_err(|e| e.to_string())
                            .and_then(|r| r)
                    },
                    |res| match res {
                        Ok(()) => Message::UpdateApplied,
                        Err(err) => Message::UpdateDownloadFinished(Err(err)),
                    },
                )
            }
            Message::UpdateApplied => Task::none(),
            Message::OpenUrl(url) => {
                updater::open_in_browser(&url);
                Task::none()
            }
        }
    }

    pub fn view(&self, window: iced::window::Id) -> Element<'_, Message> {
        if self.main_window_id != Some(window) {
            return container(Space::new()).boxed();
        }

        let theme_cfg = &self.theme_manager.current_config;
        let ui_font = self.config.fonts.ui_font();

        let grabber_count: usize = self.grabbed_packages.iter().map(|p| p.links.len()).sum();
        let active_downloads: usize = self
            .packages
            .iter()
            .flat_map(|p| p.items.iter())
            .filter(|i| i.status.is_active())
            .count();

        let top_bar = TitlebarView::view(
            theme_cfg,
            ui_font,
            self.state.active_tab,
            self.hovered_tab,
            grabber_count,
            active_downloads,
            self.config.custom_titlebar,
            self.is_maximized,
            self.is_window_focused,
        );

        let content: Element<'_, Message> = match self.state.active_tab {
            ViewTab::Downloads => downloads::view(
                theme_cfg,
                ui_font,
                &self.packages,
                &self.downloads_search,
                self.state.download_filter,
                self.selected_download_id,
                self.state.inspector_open,
                self.inspector_checksum_algo,
                &self.inspector_checksum_input,
            ),
            ViewTab::LinkGrabber => linkgrabber::view(
                theme_cfg,
                ui_font,
                &self.grabbed_packages,
                &self.grabber_quick_url,
            ),
            ViewTab::Settings => settings::view(
                theme_cfg,
                ui_font,
                settings::SettingsContext {
                    active_tab: self.state.settings_tab,
                    cfg: &self.config,
                    theme_names: self.theme_manager.theme_names(),
                    font_families: &self.font_families,
                    new_password_input: &self.new_password_input,
                    logs: &self.logs,
                    log_filter: self.log_filter,
                    history: &self.history,
                    plugin_snapshots: &self.plugin_snapshots,
                    plugin_test_url: &self.plugin_test_url,
                    plugin_test_result: self.plugin_test_result.as_deref(),
                    update_status: &self.update_status,
                },
            ),
        };

        let speed_slice: Vec<u64> = self.speed_history.iter().copied().collect();
        let bottom_bar = status_bar::view(
            theme_cfg,
            ui_font,
            &self.packages,
            &speed_slice,
            self.config.speed_limit_enabled,
            self.config.speed_limit_kbps,
            self.config.clipboard_monitor_enabled,
            self.active_link_checks > 0,
        );

        let base = container(
            column![
                top_bar,
                border_vert(1.0, theme_cfg.border),
                container(content)
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill),
                border_vert(1.0, theme_cfg.border),
                bottom_bar,
            ]
            .width(iced::Length::Fill)
            .height(iced::Length::Fill),
        )
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .style(styles::main_background(theme_cfg))
        .boxed();

        let base: Element<'_, Message> =
            if cfg!(target_os = "windows") && self.config.custom_titlebar && !self.is_maximized {
                iced::widget::container(base)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 1.0,
                        left: 0.0,
                    })
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill)
                    .boxed()
            } else {
                base
            };

        let mut layers = vec![base];
        if let Some(ref menu) = self.context_menu {
            layers.push(component::render_context_menu(
                menu,
                theme_cfg,
                ui_font,
                self.window_size,
                Message::ContextMenu,
            ));
        }
        if self.config.custom_titlebar && !self.is_maximized {
            layers.push(resize_handles_overlay());
        }
        stack(layers).boxed()
    }

    fn handle_context_menu_action(&mut self, action: ContextMenuAction) -> Task<Message> {
        self.context_menu = None;
        match action {
            ContextMenuAction::Close => Task::none(),
            ContextMenuAction::StartItem(id) => self.update(Message::StartItem(id)),
            ContextMenuAction::ForceStartItem(id) => self.update(Message::ForceStartItem(id)),
            ContextMenuAction::PauseItem(id) => self.update(Message::PauseItem(id)),
            ContextMenuAction::ResetItem(id) => self.update(Message::ResetItem(id)),
            ContextMenuAction::ExtractItem(id) => self.update(Message::ExtractItem(id)),
            ContextMenuAction::OpenFile(p) => self.update(Message::OpenItemFile(p)),
            ContextMenuAction::RevealInFolder(p) => self.update(Message::RevealItemInFolder(p)),
            ContextMenuAction::CopyUrl(url) => {
                ClipboardWatcher::set_text(&url);
                Task::none()
            }
            ContextMenuAction::RemoveItem(id, delete_files) => {
                self.update(Message::RemoveItem(id, delete_files))
            }
            ContextMenuAction::StartPackage(id) => self.update(Message::StartPackage(id)),
            ContextMenuAction::PausePackage(id) => self.update(Message::PausePackage(id)),
            ContextMenuAction::RemovePackage(id, delete_files) => {
                self.update(Message::RemovePackage(id, delete_files))
            }
            ContextMenuAction::QueueStartPackage(pkg_id) => {
                if let Some(pos) = self.grabbed_packages.iter().position(|p| p.id == pkg_id) {
                    let mut gp = self.grabbed_packages.remove(pos);
                    let has_selected = gp.links.iter().any(|l| l.selected);
                    if has_selected {
                        let remaining: Vec<GrabbedLink> =
                            gp.links.iter().filter(|l| !l.selected).cloned().collect();
                        gp.links.retain(|l| l.selected);
                        self.enqueue_grabbed_package(gp, false);
                        if !remaining.is_empty() {
                            let mut kept = GrabbedPackage::new(
                                String::new(),
                                self.config.default_download_dir.clone(),
                                self.config.extract.enabled,
                            );
                            kept.id = pkg_id;
                            kept.links = remaining;
                            self.grabbed_packages.insert(pos, kept);
                        }
                    } else {
                        self.enqueue_grabbed_package(gp, false);
                    }
                    self.state.active_tab = ViewTab::Downloads;
                    self.state.save();
                }
                Task::none()
            }
            ContextMenuAction::QueueSelectAll(pkg_id) => {
                if let Some(p) = self.grabbed_packages.iter_mut().find(|p| p.id == pkg_id) {
                    for l in &mut p.links {
                        l.selected = true;
                    }
                }
                Task::none()
            }
            ContextMenuAction::QueueDeselectAll(pkg_id) => {
                if let Some(p) = self.grabbed_packages.iter_mut().find(|p| p.id == pkg_id) {
                    for l in &mut p.links {
                        l.selected = false;
                    }
                }
                Task::none()
            }
            ContextMenuAction::QueueRemoveLink(pkg_id, link_id) => {
                self.update(Message::GrabberRemoveLink(pkg_id, link_id))
            }
            ContextMenuAction::QueueRemovePackage(pkg_id) => {
                self.update(Message::GrabberRemovePackage(pkg_id))
            }
        }
    }

    fn save_and_sync_config(&self) {
        self.config.save();
        self.engine
            .send(EngineCommand::UpdateConfig(Box::new(self.config.clone())));
    }

    fn push_log(&mut self, level: LogLevel, source: String, message: String) {
        self.logs.push(LogEntry {
            timestamp: chrono::Utc::now().timestamp(),
            level,
            source,
            message,
        });
        if self.logs.len() > 1000 {
            self.logs.drain(0..200);
        }
    }

    fn analyze_and_stage_task(
        &mut self,
        urls: Vec<String>,
        package_name: String,
        save_dir: PathBuf,
        auto_extract: bool,
        password: Option<String>,
        start_immediately: bool,
    ) -> Task<Message> {
        self.active_link_checks += 1;
        let plugins: PluginManager = self.engine.plugins().clone();
        Task::perform(
            async move {
                let mut packages = Vec::new();
                let mut loose_links = Vec::new();

                for url in urls {
                    let host = host_from_url(&url);
                    match plugins.crawl_url(&url).await {
                        Ok((meta, crawl)) => {
                            let mapped: Vec<GrabbedLink> = crawl
                                .links
                                .into_iter()
                                .map(|cl| {
                                    let link_host = host_from_url(&cl.url);
                                    GrabbedLink {
                                        id: Uuid::new_v4(),
                                        url: cl.url,
                                        host: link_host,
                                        plugin_id: meta.id.clone(),
                                        filename: cl.filename,
                                        relative_dir: cl.relative_dir,
                                        size: cl.size,
                                        status: cl.status,
                                        selected: true,
                                        checksum: cl.checksum,
                                    }
                                })
                                .collect();

                            if crawl.package_name.is_some() || mapped.len() > 1 {
                                let pkg_title = if !package_name.is_empty() {
                                    package_name.clone()
                                } else {
                                    crawl.package_name.unwrap_or_else(|| host.clone())
                                };
                                let mut pkg = GrabbedPackage::new(
                                    pkg_title,
                                    save_dir.clone(),
                                    auto_extract,
                                );
                                pkg.archive_password = password.clone();
                                pkg.links = mapped;
                                packages.push(pkg);
                            } else {
                                loose_links.extend(mapped);
                            }
                        }
                        Err(e) => {
                            let pid = plugins
                                .match_plugin(&url)
                                .map(|p| p.meta().id)
                                .unwrap_or_else(|| "direct".into());
                            loose_links.push(GrabbedLink {
                                id: Uuid::new_v4(),
                                url,
                                host,
                                plugin_id: pid,
                                filename: "Unknown".into(),
                                relative_dir: None,
                                size: None,
                                status: LinkStatus::Error(e.to_string()),
                                selected: true,
                                checksum: None,
                            });
                        }
                    }
                }

                if !loose_links.is_empty() {
                    let final_name = if package_name.is_empty() {
                        loose_links
                            .first()
                            .map(|l| l.host.clone())
                            .unwrap_or_else(|| "Grabbed Links".to_string())
                    } else {
                        package_name
                    };
                    let mut pkg = GrabbedPackage::new(final_name, save_dir, auto_extract);
                    pkg.archive_password = password;
                    pkg.links = loose_links;
                    packages.push(pkg);
                }

                (packages, start_immediately)
            },
            |(packages, start_immediately)| Message::GrabberLinksAnalyzed {
                packages,
                start_immediately,
            },
        )
    }

    fn enqueue_grabbed_package(&self, gp: GrabbedPackage, paused: bool) {
        let dest_dir = if self.config.create_package_subfolder {
            gp.save_dir.join(model::sanitize_filename(&gp.name))
        } else {
            gp.save_dir
        };
        let mut pkg = DownloadPackage::new(gp.name, dest_dir.clone());
        pkg.auto_extract = self.config.extract.enabled;
        pkg.archive_password = gp.archive_password;

        for link in gp.links {
            let item_dir = match &link.relative_dir {
                Some(rel) if !rel.as_os_str().is_empty() => dest_dir.join(rel),
                _ => dest_dir.clone(),
            };
            let mut item = DownloadItem::new(
                pkg.id,
                link.url,
                link.host,
                link.plugin_id,
                link.filename,
                item_dir,
            );
            item.total_bytes = link.size;
            item.checksum = link.checksum;
            item.extract_after_download = self.config.extract.enabled;
            pkg.items.push(item);
        }
        self.engine.send(EngineCommand::AddPackage {
            package: pkg,
            start_immediately: !paused,
        });
    }
}

fn load_history_task() -> Task<Message> {
    Task::perform(
        async {
            if let Ok(db) = db::DownloadDatabase::new(path::database_file()).await {
                db.get_history(100).await.unwrap_or_default()
            } else {
                Vec::new()
            }
        },
        Message::HistoryLoaded,
    )
}

static LAST_CURSOR_X: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(100.0f32.to_bits());
static LAST_CURSOR_Y: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(100.0f32.to_bits());

fn handle_window_event(
    event: iced::Event,
    status: iced::event::Status,
    id: iced::window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            LAST_CURSOR_X.store(position.x.to_bits(), std::sync::atomic::Ordering::Relaxed);
            LAST_CURSOR_Y.store(position.y.to_bits(), std::sync::atomic::Ordering::Relaxed);
            None
        }
        iced::Event::Window(iced::window::Event::Resized(size)) => {
            Some(Message::WindowResized(size))
        }
        iced::Event::Window(iced::window::Event::Focused) => {
            Some(Message::WindowFocusedChanged(true))
        }
        iced::Event::Window(iced::window::Event::Unfocused) => {
            Some(Message::WindowFocusedChanged(false))
        }
        iced::Event::Window(iced::window::Event::CloseRequested) => Some(Message::WindowClose),
        iced::Event::Window(iced::window::Event::Closed) => Some(Message::WindowClosed(id)),
        iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(mods)) => {
            Some(Message::ModifiersChanged(mods))
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::ContextMenu(ContextMenuAction::Close)),
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Character(ref c),
            modifiers,
            ..
        }) if status == iced::event::Status::Ignored
            && modifiers.command()
            && c.eq_ignore_ascii_case("v") =>
        {
            Some(Message::GrabberPasteClipboard)
        }
        _ => None,
    }
}

fn trigger_os_power_action(sleep: bool) {
    #[cfg(target_os = "windows")]
    {
        if sleep {
            let _ = std::process::Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .spawn();
        } else {
            let _ = std::process::Command::new("shutdown")
                .args(["/s", "/t", "5"])
                .spawn();
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = sleep;
        let _ = std::process::Command::new("systemctl")
            .arg(if sleep { "suspend" } else { "poweroff" })
            .spawn();
    }
}
