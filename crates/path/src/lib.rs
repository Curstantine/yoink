pub use cadence_path::{
    atomic_write, elapsed_since_app_start, init_app_start_time, open_directory, open_file,
};

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use directories::UserDirs;

use cadence_path::{AppIdentity, AppPaths};

const APP_ID: &str = "yoink";

struct YoinkPaths {
    base: AppPaths,
    database_file: PathBuf,
    user_themes_dir: PathBuf,
    user_plugins_dir: PathBuf,
    default_downloads_dir: PathBuf,
}

impl YoinkPaths {
    fn initialize() -> Self {
        let identity = AppIdentity::new("moe", "curstantine", APP_ID);
        let base = AppPaths::new(&identity);

        let database_file = base.data_dir.join("yoink.db");
        let user_themes_dir = base.ensure_subdir(&base.config_dir, "themes");
        let user_plugins_dir = base.ensure_subdir(&base.data_dir, "plugins");

        let default_downloads_dir = UserDirs::new()
            .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| base.data_dir.join("downloads"));
        let _ = std::fs::create_dir_all(&default_downloads_dir);

        Self {
            base,
            database_file,
            user_themes_dir,
            user_plugins_dir,
            default_downloads_dir,
        }
    }
}

static YOINK_PATHS: OnceLock<YoinkPaths> = OnceLock::new();

fn yoink_paths() -> &'static YoinkPaths {
    YOINK_PATHS.get_or_init(YoinkPaths::initialize)
}

/// Application name identifier used for storage directories and platform registration.
/// In debug mode (`cfg(debug_assertions)`), uses `"yoink.debug"` to keep dev sessions
/// isolated from production config, state, and database.
pub fn app_name() -> &'static str {
    &yoink_paths().base.app_name
}

pub fn config_file() -> &'static Path {
    &yoink_paths().base.config_file
}

pub fn config_dir() -> &'static Path {
    &yoink_paths().base.config_dir
}

pub fn state_file() -> &'static Path {
    &yoink_paths().base.state_file
}

pub fn database_file() -> &'static Path {
    &yoink_paths().database_file
}

pub fn user_themes_dir() -> &'static Path {
    &yoink_paths().user_themes_dir
}

pub fn user_plugins_dir() -> &'static Path {
    &yoink_paths().user_plugins_dir
}

pub fn default_downloads_dir() -> &'static Path {
    &yoink_paths().default_downloads_dir
}

pub fn bundled_themes_dir() -> Option<PathBuf> {
    cadence_path::bundled_resource_dir(APP_ID, "themes")
}

/// Reveals a download target in the native file manager, falling back to
/// `.part` files or the nearest existing parent directory when the final
/// file is not yet present on disk.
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

    cadence_path::reveal_in_file_manager(&target)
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
    fn test_bundled_paths_discovery() {
        assert!(bundled_themes_dir().is_some());
    }
}
