use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DownloadStatus {
    #[default]
    Queued,
    Resolving,
    Downloading,
    Paused,
    Completed,
    Extracting,
    Extracted,
    Failed(String),
    Cancelled,
}

impl DownloadStatus {
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Resolving | Self::Downloading | Self::Extracting)
    }

    pub fn is_finished(&self) -> bool {
        matches!(self, Self::Completed | Self::Extracted)
    }

    pub fn can_start(&self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Paused | Self::Failed(_) | Self::Cancelled
        )
    }

    pub fn can_pause(&self) -> bool {
        matches!(self, Self::Queued | Self::Resolving | Self::Downloading)
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Queued => "Queued",
            Self::Resolving => "Resolving",
            Self::Downloading => "Downloading",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Extracting => "Extracting",
            Self::Extracted => "Extracted",
            Self::Failed(_) => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LinkStatus {
    #[default]
    Unknown,
    Checking,
    Online,
    Offline,
    Error(String),
}

impl LinkStatus {
    pub fn label(&self) -> &str {
        match self {
            Self::Unknown => "Unknown",
            Self::Checking => "Checking...",
            Self::Online => "Online",
            Self::Offline => "Offline",
            Self::Error(_) => "Error",
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub enum Priority {
    Low = 0,
    #[default]
    Normal = 1,
    High = 2,
    Highest = 3,
}

impl Priority {
    pub const ALL: [Priority; 4] = [
        Priority::Low,
        Priority::Normal,
        Priority::High,
        Priority::Highest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Normal => "Normal",
            Self::High => "High",
            Self::Highest => "Highest",
        }
    }
}

impl std::fmt::Display for Priority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChecksumAlgorithm {
    Md5,
    Sha1,
    Sha256,
    Crc32,
}

impl ChecksumAlgorithm {
    pub const ALL: [ChecksumAlgorithm; 4] = [
        ChecksumAlgorithm::Sha256,
        ChecksumAlgorithm::Md5,
        ChecksumAlgorithm::Sha1,
        ChecksumAlgorithm::Crc32,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA-1",
            Self::Sha256 => "SHA-256",
            Self::Crc32 => "CRC32",
        }
    }
}

impl std::fmt::Display for ChecksumAlgorithm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecksumSpec {
    pub algorithm: ChecksumAlgorithm,
    pub expected_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChecksumStatus {
    #[default]
    NotChecked,
    Verifying,
    Matched,
    Mismatch {
        actual_hex: String,
    },
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StreamCipher {
    #[default]
    None,
    Aes128Ctr {
        key: [u8; 16],
        nonce: [u8; 8],
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkState {
    pub index: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub completed: bool,
}

impl ChunkState {
    pub fn total_len(&self) -> u64 {
        if self.end >= self.start {
            self.end - self.start + 1
        } else {
            0
        }
    }

    pub fn progress(&self) -> f32 {
        let total = self.total_len();
        if total == 0 {
            if self.completed {
                1.0
            } else {
                0.0
            }
        } else {
            (self.downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum ExtractStatus {
    #[default]
    None,
    Pending,
    Extracting {
        progress: f32,
        current_file: String,
    },
    Completed {
        extracted_files: usize,
        output_dir: PathBuf,
    },
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: Uuid,
    pub package_id: Uuid,
    pub original_url: String,
    pub resolved_url: Option<String>,
    pub mirror_urls: Vec<String>,
    pub host: String,
    pub plugin_id: String,
    pub filename: String,
    pub save_dir: PathBuf,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bps: u64,
    pub status: DownloadStatus,
    pub priority: Priority,
    pub supports_resume: bool,
    pub headers: Vec<(String, String)>,
    pub cipher: StreamCipher,
    pub chunks: Vec<ChunkState>,
    pub checksum: Option<ChecksumSpec>,
    pub checksum_status: ChecksumStatus,
    pub extract_after_download: bool,
    pub archive_password: Option<String>,
    pub extract_status: ExtractStatus,
    pub retries: u32,
    pub created_at: i64,
    pub completed_at: Option<i64>,
}

impl DownloadItem {
    pub fn new(
        package_id: Uuid,
        original_url: String,
        host: String,
        plugin_id: String,
        filename: String,
        save_dir: PathBuf,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            package_id,
            original_url,
            resolved_url: None,
            mirror_urls: Vec::new(),
            host,
            plugin_id,
            filename,
            save_dir,
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bps: 0,
            status: DownloadStatus::Queued,
            priority: Priority::Normal,
            supports_resume: true,
            headers: Vec::new(),
            cipher: StreamCipher::None,
            chunks: Vec::new(),
            checksum: None,
            checksum_status: ChecksumStatus::NotChecked,
            extract_after_download: false,
            archive_password: None,
            extract_status: ExtractStatus::None,
            retries: 0,
            created_at: chrono::Utc::now().timestamp(),
            completed_at: None,
        }
    }

    pub fn progress(&self) -> f32 {
        match self.total_bytes {
            Some(total) if total > 0 => {
                (self.downloaded_bytes as f64 / total as f64).clamp(0.0, 1.0) as f32
            }
            _ => {
                if self.status.is_finished() {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    pub fn eta_secs(&self) -> Option<u64> {
        if !matches!(self.status, DownloadStatus::Downloading) || self.speed_bps == 0 {
            return None;
        }
        let total = self.total_bytes?;
        let remaining = total.saturating_sub(self.downloaded_bytes);
        Some(remaining / self.speed_bps)
    }

    pub fn dest_path(&self) -> PathBuf {
        self.save_dir.join(&self.filename)
    }

    pub fn part_path(&self) -> PathBuf {
        part_file_path(&self.dest_path())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DownloadPackage {
    pub id: Uuid,
    pub name: String,
    pub save_dir: PathBuf,
    pub priority: Priority,
    pub expanded: bool,
    pub auto_extract: bool,
    pub archive_password: Option<String>,
    pub created_at: i64,
    pub items: Vec<DownloadItem>,
}

impl DownloadPackage {
    pub fn new(name: String, save_dir: PathBuf) -> Self {
        Self {
            id: Uuid::new_v4(),
            name,
            save_dir,
            priority: Priority::Normal,
            expanded: true,
            auto_extract: true,
            archive_password: None,
            created_at: chrono::Utc::now().timestamp(),
            items: Vec::new(),
        }
    }

    pub fn total_bytes(&self) -> Option<u64> {
        if self.items.is_empty() {
            return Some(0);
        }
        let mut known = false;
        let mut sum = 0u64;
        for item in &self.items {
            if let Some(sz) = item.total_bytes {
                known = true;
                sum = sum.saturating_add(sz);
            }
        }
        known.then_some(sum)
    }

    pub fn downloaded_bytes(&self) -> u64 {
        self.items.iter().map(|i| i.downloaded_bytes).sum()
    }

    pub fn combined_speed_bps(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| matches!(i.status, DownloadStatus::Downloading))
            .map(|i| i.speed_bps)
            .sum()
    }

    pub fn progress(&self) -> f32 {
        if self.items.is_empty() {
            return 0.0;
        }
        if let Some(total) = self.total_bytes() {
            if total > 0 {
                return (self.downloaded_bytes() as f64 / total as f64).clamp(0.0, 1.0) as f32;
            }
        }
        let sum: f32 = self.items.iter().map(|i| i.progress()).sum();
        (sum / self.items.len() as f32).clamp(0.0, 1.0)
    }

    pub fn eta_secs(&self) -> Option<u64> {
        let speed = self.combined_speed_bps();
        if speed == 0 {
            return None;
        }
        let total = self.total_bytes()?;
        let remaining = total.saturating_sub(self.downloaded_bytes());
        Some(remaining / speed)
    }

    pub fn active_count(&self) -> usize {
        self.items.iter().filter(|i| i.status.is_active()).count()
    }

    pub fn completed_count(&self) -> usize {
        self.items.iter().filter(|i| i.status.is_finished()).count()
    }

    pub fn status_label(&self) -> String {
        let total = self.items.len();
        if total == 0 {
            return "Empty".to_string();
        }
        let active = self.active_count();
        let completed = self.completed_count();
        let failed = self
            .items
            .iter()
            .filter(|i| matches!(i.status, DownloadStatus::Failed(_)))
            .count();

        if active > 0 {
            format!("Downloading ({completed}/{total})")
        } else if completed == total {
            "Completed".to_string()
        } else if failed > 0 && failed == total {
            "Failed".to_string()
        } else if self
            .items
            .iter()
            .any(|i| matches!(i.status, DownloadStatus::Paused))
        {
            format!("Paused ({completed}/{total})")
        } else {
            format!("Queued ({completed}/{total})")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrabbedLink {
    pub id: Uuid,
    pub url: String,
    pub host: String,
    pub plugin_id: String,
    pub filename: String,
    #[serde(default)]
    pub relative_dir: Option<PathBuf>,
    pub size: Option<u64>,
    pub status: LinkStatus,
    pub selected: bool,
    pub checksum: Option<ChecksumSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrabbedPackage {
    pub id: Uuid,
    pub name: String,
    pub save_dir: PathBuf,
    pub auto_extract: bool,
    pub archive_password: Option<String>,
    pub expanded: bool,
    pub links: Vec<GrabbedLink>,
}

impl GrabbedPackage {
    pub fn new(name: String, save_dir: PathBuf, auto_extract: bool) -> Self {
        Self {
            id: Uuid::new_v4(),
            name,
            save_dir,
            auto_extract,
            archive_password: None,
            expanded: true,
            links: Vec::new(),
        }
    }

    pub fn total_selected_bytes(&self) -> u64 {
        self.links
            .iter()
            .filter(|l| l.selected)
            .filter_map(|l| l.size)
            .sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ProxyMode {
    #[default]
    None,
    Http,
    Socks5,
}

impl ProxyMode {
    pub const ALL: [ProxyMode; 3] = [ProxyMode::None, ProxyMode::Http, ProxyMode::Socks5];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No Proxy (Direct)",
            Self::Http => "HTTP / HTTPS Proxy",
            Self::Socks5 => "SOCKS5 Proxy",
        }
    }
}

impl std::fmt::Display for ProxyMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ConflictPolicy {
    #[default]
    AutoRename,
    Overwrite,
    Skip,
}

impl ConflictPolicy {
    pub const ALL: [ConflictPolicy; 3] = [
        ConflictPolicy::AutoRename,
        ConflictPolicy::Overwrite,
        ConflictPolicy::Skip,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AutoRename => "Auto-rename (file (1).ext)",
            Self::Overwrite => "Overwrite existing file",
            Self::Skip => "Skip if file exists",
        }
    }
}

impl std::fmt::Display for ConflictPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OverwriteMode {
    #[default]
    Overwrite,
    SkipExisting,
    Rename,
}

impl OverwriteMode {
    pub const ALL: [OverwriteMode; 3] = [
        OverwriteMode::Overwrite,
        OverwriteMode::SkipExisting,
        OverwriteMode::Rename,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Overwrite => "Overwrite existing files",
            Self::SkipExisting => "Skip existing files",
            Self::Rename => "Auto-rename extracted files",
        }
    }
}

impl std::fmt::Display for OverwriteMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AfterAllAction {
    #[default]
    DoNothing,
    QuitApp,
    ShutdownOs,
    SleepOs,
}

impl AfterAllAction {
    pub const ALL: [AfterAllAction; 4] = [
        AfterAllAction::DoNothing,
        AfterAllAction::QuitApp,
        AfterAllAction::ShutdownOs,
        AfterAllAction::SleepOs,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::DoNothing => "Do nothing",
            Self::QuitApp => "Quit Yoink",
            Self::ShutdownOs => "Shut down computer",
            Self::SleepOs => "Sleep computer",
        }
    }
}

impl std::fmt::Display for AfterAllAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractConfig {
    pub enabled: bool,
    pub create_subfolder: bool,
    pub delete_archives_after_extract: bool,
    pub overwrite_mode: OverwriteMode,
    pub password_list: Vec<String>,
    pub custom_extract_dir: Option<PathBuf>,
}

impl Default for ExtractConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            create_subfolder: true,
            delete_archives_after_extract: false,
            overwrite_mode: OverwriteMode::Overwrite,
            password_list: Vec::new(),
            custom_extract_dir: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DownloadFilter {
    #[default]
    All,
    Active,
    Queued,
    Paused,
    Completed,
    Failed,
}

impl DownloadFilter {
    pub const ALL: [DownloadFilter; 6] = [
        DownloadFilter::All,
        DownloadFilter::Active,
        DownloadFilter::Queued,
        DownloadFilter::Paused,
        DownloadFilter::Completed,
        DownloadFilter::Failed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Active => "Active",
            Self::Queued => "Queued",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
        }
    }

    pub fn matches(self, status: &DownloadStatus) -> bool {
        match self {
            Self::All => true,
            Self::Active => status.is_active(),
            Self::Queued => matches!(status, DownloadStatus::Queued),
            Self::Paused => matches!(status, DownloadStatus::Paused),
            Self::Completed => status.is_finished(),
            Self::Failed => matches!(
                status,
                DownloadStatus::Failed(_) | DownloadStatus::Cancelled
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

impl SortDirection {
    pub fn toggled(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DownloadSortField {
    #[default]
    Added,
    Name,
    Size,
    Progress,
    Speed,
    Host,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: i64,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub filename: String,
    pub url: String,
    pub host: String,
    pub save_path: String,
    pub total_bytes: u64,
    pub completed_at: i64,
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if val >= 100.0 {
        format!("{val:.0} {}", UNITS[idx])
    } else if val >= 10.0 {
        format!("{val:.1} {}", UNITS[idx])
    } else {
        format!("{val:.2} {}", UNITS[idx])
    }
}

pub fn format_speed(bps: u64) -> String {
    if bps == 0 {
        "0 B/s".to_string()
    } else {
        format!("{}/s", format_bytes(bps))
    }
}

pub fn format_eta(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m {:02}s", secs / 60, secs % 60)
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        format!("{h}h {m:02}m {s:02}s")
    }
}

pub fn sanitize_filename(name: &str) -> String {
    let trimmed = name.trim();
    let cleaned: String = trimmed
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim_matches(|c| c == '.' || c == ' ');
    if cleaned.is_empty() {
        "download.bin".to_string()
    } else {
        cleaned.to_string()
    }
}

pub fn part_file_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".yoinkpart");
    PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_helpers() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.50 KB");
        assert_eq!(format_bytes(10 * 1024 * 1024), "10.0 MB");
        assert_eq!(format_speed(2048), "2.00 KB/s");
        assert_eq!(format_eta(45), "45s");
        assert_eq!(format_eta(125), "2m 05s");
        assert_eq!(format_eta(3661), "1h 01m 01s");
    }

    #[test]
    fn test_sanitize_filename_and_part_path() {
        assert_eq!(sanitize_filename("  hello:world?.zip "), "hello_world_.zip");
        assert_eq!(sanitize_filename("..."), "download.bin");
        assert_eq!(
            part_file_path(Path::new("/tmp/test.zip")),
            PathBuf::from("/tmp/test.zip.yoinkpart")
        );
    }

    #[test]
    fn test_package_aggregates() {
        let mut pkg = DownloadPackage::new("Test".into(), PathBuf::from("/tmp"));
        let mut a = DownloadItem::new(
            pkg.id,
            "https://example.com/a".into(),
            "example.com".into(),
            "direct".into(),
            "a.bin".into(),
            PathBuf::from("/tmp"),
        );
        a.total_bytes = Some(1000);
        a.downloaded_bytes = 500;
        a.speed_bps = 100;
        a.status = DownloadStatus::Downloading;

        let mut b = DownloadItem::new(
            pkg.id,
            "https://example.com/b".into(),
            "example.com".into(),
            "direct".into(),
            "b.bin".into(),
            PathBuf::from("/tmp"),
        );
        b.total_bytes = Some(1000);
        b.downloaded_bytes = 1000;
        b.status = DownloadStatus::Completed;

        pkg.items = vec![a, b];
        assert_eq!(pkg.total_bytes(), Some(2000));
        assert_eq!(pkg.downloaded_bytes(), 1500);
        assert_eq!(pkg.combined_speed_bps(), 100);
        assert!((pkg.progress() - 0.75).abs() < 0.001);
        assert_eq!(pkg.eta_secs(), Some(5));
        assert_eq!(pkg.completed_count(), 1);
        assert_eq!(pkg.active_count(), 1);
    }
}
