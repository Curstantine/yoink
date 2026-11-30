use std::path::PathBuf;

use iced::window;
use uuid::Uuid;

use config::{SettingsTab, ViewTab};
use model::{
    AfterAllAction, ConflictPolicy, DownloadFilter, GrabbedPackage, LogLevel, OverwriteMode,
    ProxyMode,
};
use yoink_plugin_sdk::SettingValue;

#[derive(Debug, Clone)]
pub enum Message {
    // Navigation & Window
    SelectTab(ViewTab),
    TabHovered(Option<ViewTab>),
    SelectSettingsTab(SettingsTab),
    WindowOpened(window::Id),
    WindowClosed(window::Id),
    WindowResized(iced::Size),
    WindowMaximizedChanged(bool),
    WindowFocusedChanged(bool),
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    TitlebarPressed,
    WindowShowSystemMenu,
    WindowDragResize(window::Direction),
    ModifiersChanged(iced::keyboard::Modifiers),
    TrayAction(crate::tray::TrayAction),
    OpenContextMenu(crate::context_menu::ContextMenuTarget),
    ContextMenu(crate::context_menu::ContextMenuAction),

    // Background polling
    EngineTick,

    // LinkGrabber
    GrabberQuickUrlChanged(String),
    GrabberQuickAdd,
    GrabberPasteClipboard,
    GrabberLinksAnalyzed {
        packages: Vec<GrabbedPackage>,
        start_immediately: bool,
    },
    GrabberTogglePackageExpanded(Uuid),
    GrabberToggleLinkSelected(Uuid, Uuid),
    GrabberPackageNameChanged(Uuid, String),
    GrabberPackagePasswordChanged(Uuid, String),
    GrabberPickPackageDir(Uuid),
    GrabberPackageDirPicked(Uuid, Option<PathBuf>),
    GrabberRemoveLink(Uuid, Uuid),
    GrabberRemovePackage(Uuid),
    GrabberClearAll,
    GrabberDownloadAll,
    GrabberImportFile,
    GrabberImportFilePicked(Option<PathBuf>),
    GrabberExportFile,
    GrabberExportFilePicked(Option<PathBuf>),

    // Downloads
    DownloadsSearchChanged(String),
    DownloadsFilterChanged(DownloadFilter),
    StartAll,
    PauseAll,
    StopAll,
    ClearCompleted,
    StartItem(Uuid),
    ForceStartItem(Uuid),
    PauseItem(Uuid),
    ResetItem(Uuid),
    RemoveItem(Uuid, bool),
    StartPackage(Uuid),
    PausePackage(Uuid),
    TogglePackageExpanded(Uuid),
    RemovePackage(Uuid, bool),
    ExtractItem(Uuid),
    OpenItemFile(PathBuf),
    RevealItemInFolder(PathBuf),

    // Plugins
    TogglePlugin(String, bool),
    PluginSettingChanged {
        plugin_id: String,
        key: String,
        value: SettingValue,
    },
    PluginTestUrlChanged(String),
    PluginTestProbe,
    PluginTestProbeFinished(String),

    // Logs & History
    LogFilterChanged(Option<LogLevel>),
    ClearLogs,
    ClearHistory,
    HistoryLoaded(Vec<model::HistoryEntry>),

    // Settings
    PickDefaultDownloadDir,
    DefaultDownloadDirPicked(Option<PathBuf>),
    ToggleCreatePackageSubfolder(bool),
    SetMaxConcurrentDownloads(u32),
    SetMaxChunksPerDownload(u32),
    SetMaxDownloadsPerHost(u32),
    ToggleSpeedLimit(bool),
    SetSpeedLimitKbps(String),
    SetMaxRetries(u32),
    SetConflictPolicy(ConflictPolicy),
    ToggleClipboardMonitor(bool),
    ToggleAutoStartDownloads(bool),
    SetAfterAllAction(AfterAllAction),
    SetPostDownloadCommand(String),
    SetProxyMode(ProxyMode),
    SetProxyHost(String),
    SetProxyPort(String),
    SetProxyUsername(String),
    SetProxyPassword(String),
    ToggleExtractEnabled(bool),
    ToggleExtractSubfolder(bool),
    ToggleExtractDeleteArchives(bool),
    SetExtractOverwriteMode(OverwriteMode),
    NewPasswordInputChanged(String),
    AddExtractPassword,
    RemoveExtractPassword(usize),
    SelectTheme(String),
    ReloadThemes,
    OpenConfigFolder,
    SelectFont(String),
    FontsLoaded(Vec<String>),
    SetUiFontSize(u16),
    ToggleCustomTitlebar(bool),
    ToggleMinimizeToTray(bool),

    // Updates
    CheckForUpdates,
    UpdateCheckFinished(Result<Option<updater::UpdateInfo>, String>),
    StartUpdateDownload(updater::UpdateInfo),
    UpdateDownloadProgress(i16),
    UpdateDownloadFinished(Result<updater::UpdateInfo, String>),
    ApplyUpdateAndRestart,
    UpdateApplied,
    OpenUrl(String),
}
