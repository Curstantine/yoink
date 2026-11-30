use std::path::{Path, PathBuf};
use std::sync::Arc;

use thiserror::Error;
use tracing::info;
use turso::{Connection, Database, Error as TursoError};
use uuid::Uuid;

use model::{
    ChecksumSpec, ChecksumStatus, ChunkState, DownloadItem, DownloadPackage, DownloadStatus,
    ExtractStatus, HistoryEntry, Priority, StreamCipher,
};

#[derive(Error, Debug)]
pub enum DbError {
    #[error("Turso error: {0}")]
    Turso(#[from] TursoError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub struct DownloadDatabase {
    _db: Arc<Database>,
    conn: Connection,
}

impl DownloadDatabase {
    const SCHEMA_VERSION: i32 = 1;

    pub async fn new<P: AsRef<Path>>(db_path: P) -> Result<Self, DbError> {
        let path_str = db_path.as_ref().to_string_lossy();
        let db = turso::Builder::new_local(&path_str).build().await?;
        let conn = db.connect()?;
        let out = Self {
            _db: Arc::new(db),
            conn,
        };
        out.init_schema().await?;
        Ok(out)
    }

    pub async fn in_memory() -> Result<Self, DbError> {
        let db = turso::Builder::new_local(":memory:").build().await?;
        let conn = db.connect()?;
        let out = Self {
            _db: Arc::new(db),
            conn,
        };
        out.init_schema().await?;
        Ok(out)
    }

    async fn init_schema(&self) -> Result<(), DbError> {
        let current_version: i32 = {
            let mut rows = self.conn.query("PRAGMA user_version;", ()).await?;
            if let Some(row) = rows.next().await? {
                row.get::<i32>(0).unwrap_or(0)
            } else {
                0
            }
        };

        if current_version >= Self::SCHEMA_VERSION {
            return Ok(());
        }

        self.conn
            .execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS packages (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    save_dir TEXT NOT NULL,
                    priority INTEGER NOT NULL DEFAULT 1,
                    expanded INTEGER NOT NULL DEFAULT 1,
                    auto_extract INTEGER NOT NULL DEFAULT 1,
                    archive_password TEXT,
                    created_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS downloads (
                    id TEXT PRIMARY KEY,
                    package_id TEXT NOT NULL,
                    original_url TEXT NOT NULL,
                    resolved_url TEXT,
                    mirror_urls_json TEXT NOT NULL DEFAULT '[]',
                    host TEXT NOT NULL,
                    plugin_id TEXT NOT NULL,
                    filename TEXT NOT NULL,
                    save_dir TEXT NOT NULL,
                    total_bytes INTEGER,
                    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                    status_json TEXT NOT NULL,
                    priority INTEGER NOT NULL DEFAULT 1,
                    supports_resume INTEGER NOT NULL DEFAULT 1,
                    headers_json TEXT NOT NULL DEFAULT '[]',
                    cipher_json TEXT NOT NULL DEFAULT '"None"',
                    chunks_json TEXT NOT NULL DEFAULT '[]',
                    checksum_json TEXT,
                    checksum_status_json TEXT NOT NULL DEFAULT '"NotChecked"',
                    extract_after_download INTEGER NOT NULL DEFAULT 0,
                    archive_password TEXT,
                    extract_status_json TEXT NOT NULL DEFAULT '"None"',
                    retries INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    completed_at INTEGER
                );
                CREATE INDEX IF NOT EXISTS idx_downloads_package ON downloads(package_id);

                CREATE TABLE IF NOT EXISTS history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    filename TEXT NOT NULL,
                    url TEXT NOT NULL,
                    host TEXT NOT NULL,
                    save_path TEXT NOT NULL,
                    total_bytes INTEGER NOT NULL DEFAULT 0,
                    completed_at INTEGER NOT NULL
                );
                "#,
            )
            .await?;

        let _ = self
            .conn
            .execute(
                &format!("PRAGMA user_version = {};", Self::SCHEMA_VERSION),
                (),
            )
            .await;

        info!("Download database schema initialized");
        Ok(())
    }

    pub async fn upsert_package(&self, pkg: &DownloadPackage) -> Result<(), DbError> {
        self.conn
            .execute(
                "INSERT INTO packages (id, name, save_dir, priority, expanded, auto_extract, archive_password, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   save_dir = excluded.save_dir,
                   priority = excluded.priority,
                   expanded = excluded.expanded,
                   auto_extract = excluded.auto_extract,
                   archive_password = excluded.archive_password",
                (
                    pkg.id.to_string(),
                    pkg.name.clone(),
                    pkg.save_dir.to_string_lossy().into_owned(),
                    pkg.priority as i64,
                    i64::from(pkg.expanded),
                    i64::from(pkg.auto_extract),
                    pkg.archive_password.clone(),
                    pkg.created_at,
                ),
            )
            .await?;
        Ok(())
    }

    pub async fn delete_package(&self, package_id: Uuid) -> Result<(), DbError> {
        let id_str = package_id.to_string();
        self.conn
            .execute(
                "DELETE FROM downloads WHERE package_id = ?1",
                (id_str.clone(),),
            )
            .await?;
        self.conn
            .execute("DELETE FROM packages WHERE id = ?1", (id_str,))
            .await?;
        Ok(())
    }

    pub async fn upsert_download(&self, item: &DownloadItem) -> Result<(), DbError> {
        let status_json = serde_json::to_string(&item.status)?;
        let mirror_json = serde_json::to_string(&item.mirror_urls)?;
        let headers_json = serde_json::to_string(&item.headers)?;
        let cipher_json = serde_json::to_string(&item.cipher)?;
        let chunks_json = serde_json::to_string(&item.chunks)?;
        let checksum_json = item
            .checksum
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let checksum_status_json = serde_json::to_string(&item.checksum_status)?;
        let extract_status_json = serde_json::to_string(&item.extract_status)?;

        let opt_text = |opt: Option<String>| -> turso::Value {
            match opt {
                Some(s) => turso::Value::Text(s),
                None => turso::Value::Null,
            }
        };
        let opt_int = |opt: Option<i64>| -> turso::Value {
            match opt {
                Some(v) => turso::Value::Integer(v),
                None => turso::Value::Null,
            }
        };

        let params: Vec<turso::Value> = vec![
            turso::Value::Text(item.id.to_string()),
            turso::Value::Text(item.package_id.to_string()),
            turso::Value::Text(item.original_url.clone()),
            opt_text(item.resolved_url.clone()),
            turso::Value::Text(mirror_json),
            turso::Value::Text(item.host.clone()),
            turso::Value::Text(item.plugin_id.clone()),
            turso::Value::Text(item.filename.clone()),
            turso::Value::Text(item.save_dir.to_string_lossy().into_owned()),
            opt_int(item.total_bytes.map(|v| v as i64)),
            turso::Value::Integer(item.downloaded_bytes as i64),
            turso::Value::Text(status_json),
            turso::Value::Integer(item.priority as i64),
            turso::Value::Integer(i64::from(item.supports_resume)),
            turso::Value::Text(headers_json),
            turso::Value::Text(cipher_json),
            turso::Value::Text(chunks_json),
            opt_text(checksum_json),
            turso::Value::Text(checksum_status_json),
            turso::Value::Integer(i64::from(item.extract_after_download)),
            opt_text(item.archive_password.clone()),
            turso::Value::Text(extract_status_json),
            turso::Value::Integer(i64::from(item.retries)),
            turso::Value::Integer(item.created_at),
            opt_int(item.completed_at),
        ];

        self.conn
            .execute(
                "INSERT INTO downloads (
                    id, package_id, original_url, resolved_url, mirror_urls_json, host, plugin_id,
                    filename, save_dir, total_bytes, downloaded_bytes, status_json, priority,
                    supports_resume, headers_json, cipher_json, chunks_json, checksum_json,
                    checksum_status_json, extract_after_download, archive_password,
                    extract_status_json, retries, created_at, completed_at
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17, ?18,
                    ?19, ?20, ?21,
                    ?22, ?23, ?24, ?25
                )
                ON CONFLICT(id) DO UPDATE SET
                    resolved_url = excluded.resolved_url,
                    mirror_urls_json = excluded.mirror_urls_json,
                    filename = excluded.filename,
                    save_dir = excluded.save_dir,
                    total_bytes = excluded.total_bytes,
                    downloaded_bytes = excluded.downloaded_bytes,
                    status_json = excluded.status_json,
                    priority = excluded.priority,
                    supports_resume = excluded.supports_resume,
                    headers_json = excluded.headers_json,
                    cipher_json = excluded.cipher_json,
                    chunks_json = excluded.chunks_json,
                    checksum_json = excluded.checksum_json,
                    checksum_status_json = excluded.checksum_status_json,
                    extract_after_download = excluded.extract_after_download,
                    archive_password = excluded.archive_password,
                    extract_status_json = excluded.extract_status_json,
                    retries = excluded.retries,
                    completed_at = excluded.completed_at",
                params,
            )
            .await?;
        Ok(())
    }

    pub async fn update_download_progress(
        &self,
        id: Uuid,
        downloaded_bytes: u64,
        chunks: &[ChunkState],
    ) -> Result<(), DbError> {
        let chunks_json = serde_json::to_string(chunks)?;
        self.conn
            .execute(
                "UPDATE downloads SET downloaded_bytes = ?1, chunks_json = ?2 WHERE id = ?3",
                (downloaded_bytes as i64, chunks_json, id.to_string()),
            )
            .await?;
        Ok(())
    }

    pub async fn delete_download(&self, id: Uuid) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM downloads WHERE id = ?1", (id.to_string(),))
            .await?;
        Ok(())
    }

    pub async fn load_packages(&self) -> Result<Vec<DownloadPackage>, DbError> {
        let mut pkg_rows = self
            .conn
            .query(
                "SELECT id, name, save_dir, priority, expanded, auto_extract, archive_password, created_at
                 FROM packages ORDER BY created_at ASC",
                (),
            )
            .await?;

        let mut packages = Vec::new();
        while let Some(row) = pkg_rows.next().await? {
            let id_str: String = row.get(0)?;
            let Ok(id) = Uuid::parse_str(&id_str) else {
                continue;
            };
            let priority = match row.get::<i64>(3).unwrap_or(1) {
                0 => Priority::Low,
                2 => Priority::High,
                3 => Priority::Highest,
                _ => Priority::Normal,
            };
            packages.push(DownloadPackage {
                id,
                name: row.get(1)?,
                save_dir: PathBuf::from(row.get::<String>(2)?),
                priority,
                expanded: row.get::<i64>(4).unwrap_or(1) != 0,
                auto_extract: row.get::<i64>(5).unwrap_or(1) != 0,
                archive_password: row.get(6).ok(),
                created_at: row.get(7)?,
                items: Vec::new(),
            });
        }

        let mut dl_rows = self
            .conn
            .query(
                "SELECT id, package_id, original_url, resolved_url, mirror_urls_json, host, plugin_id,
                        filename, save_dir, total_bytes, downloaded_bytes, status_json, priority,
                        supports_resume, headers_json, cipher_json, chunks_json, checksum_json,
                        checksum_status_json, extract_after_download, archive_password,
                        extract_status_json, retries, created_at, completed_at
                 FROM downloads ORDER BY created_at ASC",
                (),
            )
            .await?;

        while let Some(row) = dl_rows.next().await? {
            let Ok(id) = Uuid::parse_str(&row.get::<String>(0)?) else {
                continue;
            };
            let Ok(package_id) = Uuid::parse_str(&row.get::<String>(1)?) else {
                continue;
            };
            let status_json: String = row.get(11)?;
            let mut status: DownloadStatus =
                serde_json::from_str(&status_json).unwrap_or(DownloadStatus::Queued);
            // Active downloads interrupted by app exit resume in Paused state.
            if matches!(
                status,
                DownloadStatus::Downloading
                    | DownloadStatus::Resolving
                    | DownloadStatus::Extracting
            ) {
                status = DownloadStatus::Paused;
            }

            let priority = match row.get::<i64>(12).unwrap_or(1) {
                0 => Priority::Low,
                2 => Priority::High,
                3 => Priority::Highest,
                _ => Priority::Normal,
            };
            let mirror_urls: Vec<String> =
                serde_json::from_str(&row.get::<String>(4).unwrap_or_default()).unwrap_or_default();
            let headers: Vec<(String, String)> =
                serde_json::from_str(&row.get::<String>(14).unwrap_or_default())
                    .unwrap_or_default();
            let cipher: StreamCipher =
                serde_json::from_str(&row.get::<String>(15).unwrap_or_default())
                    .unwrap_or(StreamCipher::None);
            let chunks: Vec<ChunkState> =
                serde_json::from_str(&row.get::<String>(16).unwrap_or_default())
                    .unwrap_or_default();
            let checksum: Option<ChecksumSpec> = row
                .get::<Option<String>>(17)
                .ok()
                .flatten()
                .and_then(|s| serde_json::from_str(&s).ok());
            let checksum_status: ChecksumStatus =
                serde_json::from_str(&row.get::<String>(18).unwrap_or_default())
                    .unwrap_or(ChecksumStatus::NotChecked);
            let extract_status: ExtractStatus =
                serde_json::from_str(&row.get::<String>(21).unwrap_or_default())
                    .unwrap_or(ExtractStatus::None);

            let item = DownloadItem {
                id,
                package_id,
                original_url: row.get(2)?,
                resolved_url: row.get(3).ok(),
                mirror_urls,
                host: row.get(5)?,
                plugin_id: row.get(6)?,
                filename: row.get(7)?,
                save_dir: PathBuf::from(row.get::<String>(8)?),
                total_bytes: row.get::<Option<i64>>(9).ok().flatten().map(|v| v as u64),
                downloaded_bytes: row.get::<i64>(10).unwrap_or(0) as u64,
                speed_bps: 0,
                status,
                priority,
                supports_resume: row.get::<i64>(13).unwrap_or(1) != 0,
                headers,
                cipher,
                chunks,
                checksum,
                checksum_status,
                extract_after_download: row.get::<i64>(19).unwrap_or(0) != 0,
                archive_password: row.get(20).ok(),
                extract_status,
                retries: row.get::<i64>(22).unwrap_or(0) as u32,
                created_at: row.get(23)?,
                completed_at: row.get(24).ok(),
            };

            if let Some(pkg) = packages.iter_mut().find(|p| p.id == package_id) {
                pkg.items.push(item);
            }
        }

        Ok(packages)
    }

    pub async fn add_history(&self, entry: &HistoryEntry) -> Result<(), DbError> {
        self.conn
            .execute(
                "INSERT INTO history (filename, url, host, save_path, total_bytes, completed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                (
                    entry.filename.clone(),
                    entry.url.clone(),
                    entry.host.clone(),
                    entry.save_path.clone(),
                    entry.total_bytes as i64,
                    entry.completed_at,
                ),
            )
            .await?;
        Ok(())
    }

    pub async fn get_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, DbError> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, filename, url, host, save_path, total_bytes, completed_at
                 FROM history ORDER BY completed_at DESC LIMIT ?1",
                (limit as i64,),
            )
            .await?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().await? {
            out.push(HistoryEntry {
                id: row.get(0)?,
                filename: row.get(1)?,
                url: row.get(2)?,
                host: row.get(3)?,
                save_path: row.get(4)?,
                total_bytes: row.get::<i64>(5).unwrap_or(0) as u64,
                completed_at: row.get(6)?,
            });
        }
        Ok(out)
    }

    pub async fn clear_history(&self) -> Result<(), DbError> {
        self.conn.execute("DELETE FROM history", ()).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_db_package_and_download_roundtrip() {
        let db = DownloadDatabase::in_memory().await.unwrap();
        let mut pkg = DownloadPackage::new("TestPkg".into(), PathBuf::from("/tmp"));
        let mut item = DownloadItem::new(
            pkg.id,
            "https://example.com/a.zip".into(),
            "example.com".into(),
            "direct".into(),
            "a.zip".into(),
            PathBuf::from("/tmp"),
        );
        item.total_bytes = Some(2048);
        item.status = DownloadStatus::Downloading;
        pkg.items.push(item.clone());

        db.upsert_package(&pkg).await.unwrap();
        db.upsert_download(&item).await.unwrap();
        db.update_download_progress(
            item.id,
            1024,
            &[ChunkState {
                index: 0,
                start: 0,
                end: 2047,
                downloaded: 1024,
                completed: false,
            }],
        )
        .await
        .unwrap();

        let loaded = db.load_packages().await.unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].items.len(), 1);
        assert_eq!(loaded[0].items[0].downloaded_bytes, 1024);
        // Interrupted active downloads become Paused on reload.
        assert_eq!(loaded[0].items[0].status, DownloadStatus::Paused);
    }
}
