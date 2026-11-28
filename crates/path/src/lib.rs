use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use directories::{ProjectDirs, UserDirs};

/// Application name identifier used for storage directories and platform registration.
/// In debug mode (`cfg(debug_assertions)`), uses `"yoink.debug"` to keep dev sessions
/// isolated from production config, state, and database.
pub fn app_name() -> &'static str {
    if cfg!(debug_assertions) {
        "yoink.debug"
    } else {
        "yoink"
    }
}

struct AppPaths {
    config_file: PathBuf,
    state_file: PathBuf,
    database_file: PathBuf,
    user_themes_dir: PathBuf,
    user_plugins_dir: PathBuf,
    default_downloads_dir: PathBuf,
}

impl AppPaths {
    fn initialize() -> Self {
        let proj = ProjectDirs::from("moe", "curstantine", app_name());

        let (config_dir, data_dir, state_dir) = if let Some(ref p) = proj {
            let cfg = p.config_dir().to_path_buf();
            let data = p.data_dir().to_path_buf();
            let state = p
                .state_dir()
                .map(|s| s.to_path_buf())
                .unwrap_or_else(|| p.data_dir().to_path_buf());
            (cfg, data, state)
        } else {
            (
                PathBuf::from("."),
                PathBuf::from("."),
                PathBuf::from("."),
            )
        };

        let config_file = config_dir.join("config.toml");
        let state_file = state_dir.join("state.toml");
        let database_file = data_dir.join("yoink.db");
        let user_themes_dir = config_dir.join("themes");
        let user_plugins_dir = data_dir.join("plugins");

        let default_downloads_dir = UserDirs::new()
            .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| data_dir.join("downloads"));

        let _ = std::fs::create_dir_all(&config_dir);
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::create_dir_all(&state_dir);
        let _ = std::fs::create_dir_all(&user_themes_dir);
        let _ = std::fs::create_dir_all(&user_plugins_dir);
        let _ = std::fs::create_dir_all(&default_downloads_dir);

        Self {
            config_file,
            state_file,
            database_file,
            user_themes_dir,
            user_plugins_dir,
            default_downloads_dir,
        }
    }
}

static APP_PATHS: OnceLock<AppPaths> = OnceLock::new();

fn app_paths() -> &'static AppPaths {
    APP_PATHS.get_or_init(AppPaths::initialize)
}

pub fn config_file() -> &'static Path {
    &app_paths().config_file
}

pub fn config_dir() -> &'static Path {
    app_paths()
        .config_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
}

pub fn state_file() -> &'static Path {
    &app_paths().state_file
}

pub fn database_file() -> &'static Path {
    &app_paths().database_file
}

pub fn user_themes_dir() -> &'static Path {
    &app_paths().user_themes_dir
}

pub fn user_plugins_dir() -> &'static Path {
    &app_paths().user_plugins_dir
}

pub fn default_downloads_dir() -> &'static Path {
    &app_paths().default_downloads_dir
}

pub fn bundled_themes_dir() -> Option<PathBuf> {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            #[cfg(windows)]
            {
                let candidate = exe_dir.join("./themes");
                if candidate.is_dir() {
                    return Some(candidate);
                }
            }

            #[cfg(target_os = "macos")]
            {
                let candidate = exe_dir.join("../Resources/themes");
                if candidate.is_dir() {
                    return Some(candidate);
                }
            }

            #[cfg(not(any(windows, target_os = "macos")))]
            {
                let candidate = exe_dir.join("../share/yoink/themes");
                if candidate.is_dir() {
                    return Some(candidate);
                }
            }
        }
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Ok(xdg_dirs) = std::env::var("XDG_DATA_DIRS") {
            for dir in xdg_dirs.split(':') {
                let path = Path::new(dir).join("yoink").join("themes");
                if path.is_dir() {
                    return Some(path);
                }
            }
        }
    }

    #[cfg(debug_assertions)]
    {
        for rel in &[
            Path::new("themes"),
            Path::new("../themes"),
            Path::new("../../themes"),
        ] {
            if rel.is_dir() {
                return Some(rel.to_path_buf());
            }
        }
    }

    None
}

/// Atomically writes content to the target path by writing to a temporary file
/// in the same directory and renaming it over the destination.
pub fn atomic_write(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let ext = path.extension().map_or("tmp".to_string(), |x| {
        format!("{}.{}.tmp", x.to_string_lossy(), std::process::id())
    });
    let tmp_path = path.with_extension(ext);
    std::fs::write(&tmp_path, content)?;
    std::fs::rename(&tmp_path, path)?;

    Ok(())
}

static APP_START_TIME: OnceLock<std::time::Instant> = OnceLock::new();

pub fn init_app_start_time() -> std::time::Instant {
    *APP_START_TIME.get_or_init(std::time::Instant::now)
}

pub fn elapsed_since_app_start() -> std::time::Duration {
    APP_START_TIME
        .get()
        .map(|t| t.elapsed())
        .unwrap_or_default()
}

#[cfg(any(target_os = "windows", test))]
fn windows_explorer_select_arg(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    format!("/select,\"{stripped}\"")
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn path_to_file_url(path: &Path) -> String {
    use std::fmt::Write;
    let mut out = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(*byte as char);
            }
            b => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

pub fn reveal_in_file_manager(path: &Path) -> std::io::Result<()> {
    if path.as_os_str().is_empty() {
        return Ok(());
    }

    if path.is_dir() {
        return open_directory(path);
    }

    let part_path = {
        let mut s = path.as_os_str().to_os_string();
        s.push(".part");
        PathBuf::from(s)
    };

    let target: PathBuf = if path.exists() {
        path.to_path_buf()
    } else if part_path.exists() {
        part_path
    } else {
        let mut cur = path.parent();
        while let Some(dir) = cur {
            if dir.is_dir() {
                return open_directory(dir);
            }
            cur = dir.parent();
        }
        return Ok(());
    };

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let arg = windows_explorer_select_arg(&target);
        std::process::Command::new("explorer")
            .raw_arg(arg)
            .spawn()?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(&target)
            .spawn()?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::thread::spawn(move || {
            let abs_path = std::fs::canonicalize(&target).unwrap_or(target);
            let file_url = path_to_file_url(&abs_path);
            let status = std::process::Command::new("dbus-send")
                .args([
                    "--session",
                    "--dest=org.freedesktop.FileManager1",
                    "--type=method_call",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                    &format!("array:string:{file_url}"),
                    "string:",
                ])
                .status();
            if matches!(status, Ok(s) if s.success()) {
                return;
            }

            let dir = abs_path.parent().unwrap_or(&abs_path);
            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
        });
        Ok(())
    }
}

pub fn open_directory(dir: &Path) -> std::io::Result<()> {
    if dir.as_os_str().is_empty() {
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let raw = dir.to_string_lossy().replace('/', "\\");
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string();
        std::process::Command::new("explorer")
            .arg(stripped)
            .spawn()?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(dir).spawn()?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let owned = dir.to_path_buf();
        std::thread::spawn(move || {
            let abs_path = std::fs::canonicalize(&owned).unwrap_or(owned);
            let _ = std::process::Command::new("xdg-open")
                .arg(&abs_path)
                .spawn();
        });
        Ok(())
    }
}

pub fn open_file(path: &Path) -> std::io::Result<()> {
    if path.as_os_str().is_empty() {
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let raw = path.to_string_lossy().replace('/', "\\");
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
        std::process::Command::new("cmd")
            .raw_arg(format!("/c start \"\" \"{stripped}\""))
            .spawn()?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let owned = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = std::process::Command::new("xdg-open").arg(&owned).spawn();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_name_and_debug_isolation() {
        if cfg!(debug_assertions) {
            assert_eq!(app_name(), "yoink.debug");
        } else {
            assert_eq!(app_name(), "yoink");
        }

        let path_str = config_file().to_string_lossy();
        assert!(
            path_str.contains(app_name()),
            "config file {path_str} should contain {}",
            app_name()
        );
    }

    #[test]
    fn test_windows_explorer_select_arg() {
        assert_eq!(
            windows_explorer_select_arg(Path::new(r"\\?\C:/Downloads/archive.zip")),
            r#"/select,"C:\Downloads\archive.zip""#
        );
    }

    #[test]
    fn test_path_to_file_url_encodes_spaces() {
        assert_eq!(
            path_to_file_url(Path::new("/home/user/My Downloads/file 01.zip")),
            "file:///home/user/My%20Downloads/file%2001.zip"
        );
    }
}
