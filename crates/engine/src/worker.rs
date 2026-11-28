use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use config::AppConfig;
use db::DownloadDatabase;
use futures_util::StreamExt;
use model::{
    part_file_path, sanitize_filename, ChecksumStatus, ChunkState, ConflictPolicy, DownloadItem,
    DownloadStatus, ExtractStatus, HistoryEntry, LogLevel, StreamCipher,
};
use plugin::PluginManager;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::info;
use uuid::Uuid;

use crate::checksum::verify_file_checksum;
use crate::crypto::AesCtrDecryptor;
use crate::speed_limiter::SpeedLimiter;
use crate::EngineEvent;

const MIN_CHUNK_SPLIT_BYTES: u64 = 1_048_576; // 1 MiB

#[derive(Debug)]
pub enum WorkerOutcome {
    Completed(DownloadItem),
    Paused(DownloadItem),
    Cancelled(DownloadItem),
    Expanded {
        original_item_id: Uuid,
        package_id: Uuid,
        package_name: Option<String>,
        items: Vec<DownloadItem>,
    },
    Failed {
        item: DownloadItem,
        retryable: bool,
        error: String,
    },
}

fn resolve_dest_conflict(dest: &Path, policy: ConflictPolicy) -> Option<PathBuf> {
    if !dest.exists() {
        return Some(dest.to_path_buf());
    }
    match policy {
        ConflictPolicy::Overwrite => Some(dest.to_path_buf()),
        ConflictPolicy::Skip => None,
        ConflictPolicy::AutoRename => {
            let parent = dest.parent().unwrap_or_else(|| Path::new("."));
            let stem = dest
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".to_string());
            let ext = dest
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            for n in 1..10_000 {
                let candidate = parent.join(format!("{stem} ({n}){ext}"));
                if !candidate.exists() {
                    return Some(candidate);
                }
            }
            Some(dest.to_path_buf())
        }
    }
}

pub fn build_chunks(total_bytes: u64, max_chunks: u32, supports_resume: bool) -> Vec<ChunkState> {
    let count = if !supports_resume || total_bytes < MIN_CHUNK_SPLIT_BYTES || max_chunks <= 1 {
        1
    } else {
        max_chunks.clamp(1, 16) as u64
    };
    if count <= 1 || total_bytes == 0 {
        return vec![ChunkState {
            index: 0,
            start: 0,
            end: total_bytes.saturating_sub(1),
            downloaded: 0,
            completed: false,
        }];
    }
    let chunk_size = total_bytes / count;
    let mut chunks = Vec::with_capacity(count as usize);
    for i in 0..count {
        let start = i * chunk_size;
        let end = if i == count - 1 {
            total_bytes - 1
        } else {
            (i + 1) * chunk_size - 1
        };
        chunks.push(ChunkState {
            index: i as u32,
            start,
            end,
            downloaded: 0,
            completed: false,
        });
    }
    chunks
}

#[allow(clippy::too_many_arguments)]
pub async fn run_download_item(
    mut item: DownloadItem,
    package_password: Option<String>,
    cfg: AppConfig,
    plugins: PluginManager,
    db: DownloadDatabase,
    limiter: SpeedLimiter,
    cancel: CancellationToken,
    paused_flag: Arc<AtomicBool>,
    event_tx: crossbeam_channel::Sender<EngineEvent>,
) -> WorkerOutcome {
    let emit_log = |level: LogLevel, msg: String| {
        let _ = event_tx.send(EngineEvent::Log {
            level,
            source: item.host.clone(),
            message: msg,
        });
    };

    // 1. Resolve URL (or expand folder / multi-file link) if needed
    let was_resolved_from_plugin = item.resolved_url.is_none();
    if item.resolved_url.is_none() {
        item.status = DownloadStatus::Resolving;
        let _ = event_tx.send(EngineEvent::ItemUpdated(item.clone()));

        if plugins.is_folder_url(&item.original_url) {
            match plugins.crawl_url(&item.original_url).await {
                Ok((meta, crawl)) if !crawl.links.is_empty() => {
                    let expanded_items: Vec<DownloadItem> = crawl
                        .links
                        .into_iter()
                        .map(|cl| {
                            let host = if cl.url == item.original_url {
                                item.host.clone()
                            } else {
                                plugin::host_from_url(&cl.url)
                            };
                            let target_dir = match cl.relative_dir {
                                Some(ref rel) if !rel.as_os_str().is_empty() => {
                                    item.save_dir.join(rel)
                                }
                                _ => item.save_dir.clone(),
                            };
                            let mut child = DownloadItem::new(
                                item.package_id,
                                cl.url,
                                host,
                                meta.id.clone(),
                                sanitize_filename(&cl.filename),
                                target_dir,
                            );
                            child.total_bytes = cl.size;
                            child.checksum = cl.checksum;
                            child.priority = item.priority;
                            child.extract_after_download = item.extract_after_download;
                            child.archive_password = item.archive_password.clone();
                            child
                        })
                        .collect();
                    return WorkerOutcome::Expanded {
                        original_item_id: item.id,
                        package_id: item.package_id,
                        package_name: crawl.package_name,
                        items: expanded_items,
                    };
                }
                Ok(_) => {}
                Err(e) => {
                    let err = e.to_string();
                    item.status = DownloadStatus::Failed(err.clone());
                    let _ = db.upsert_download(&item).await;
                    return WorkerOutcome::Failed {
                        item,
                        retryable: true,
                        error: err,
                    };
                }
            }
        }

        match plugins
            .resolve_url(&item.original_url, item.archive_password.as_deref())
            .await
        {
            Ok((meta, res)) => {
                let mut files = res.files.into_iter();
                let Some(first) = files.next() else {
                    let err = "Plugin returned no downloadable files".to_string();
                    item.status = DownloadStatus::Failed(err.clone());
                    let _ = db.upsert_download(&item).await;
                    return WorkerOutcome::Failed {
                        item,
                        retryable: false,
                        error: err,
                    };
                };

                if files.len() > 0 {
                    let all_files = std::iter::once(first).chain(files);
                    let expanded_items: Vec<DownloadItem> = all_files
                        .map(|rf| {
                            let host = plugin::host_from_url(&rf.original_url);
                            let target_dir = match rf.relative_dir {
                                Some(ref rel) if !rel.as_os_str().is_empty() => {
                                    item.save_dir.join(rel)
                                }
                                _ => item.save_dir.clone(),
                            };
                            let mut child = DownloadItem::new(
                                item.package_id,
                                rf.original_url,
                                host,
                                meta.id.clone(),
                                sanitize_filename(&rf.filename),
                                target_dir,
                            );
                            child.resolved_url = Some(rf.download_url);
                            child.total_bytes = rf.size;
                            child.headers = rf.headers;
                            child.cipher = rf.cipher;
                            child.checksum = rf.checksum;
                            child.mirror_urls = rf.mirror_urls;
                            child.supports_resume = rf.supports_resume;
                            child.priority = item.priority;
                            child.extract_after_download = item.extract_after_download;
                            child.archive_password = item.archive_password.clone();
                            child
                        })
                        .collect();
                    return WorkerOutcome::Expanded {
                        original_item_id: item.id,
                        package_id: item.package_id,
                        package_name: res.package_name,
                        items: expanded_items,
                    };
                }

                item.resolved_url = Some(first.download_url);
                if !first.filename.is_empty() {
                    item.filename = sanitize_filename(&first.filename);
                }
                if let Some(ref rel) = first.relative_dir {
                    if !rel.as_os_str().is_empty() {
                        item.save_dir = item.save_dir.join(rel);
                    }
                }
                if first.size.is_some() {
                    item.total_bytes = first.size;
                }
                item.headers = first.headers;
                item.cipher = first.cipher;
                if item.checksum.is_none() {
                    item.checksum = first.checksum;
                }
                item.mirror_urls = first.mirror_urls;
                item.supports_resume = first.supports_resume;
            }
            Err(e) => {
                let err = e.to_string();
                item.status = DownloadStatus::Failed(err.clone());
                let _ = db.upsert_download(&item).await;
                return WorkerOutcome::Failed {
                    item,
                    retryable: true,
                    error: err,
                };
            }
        }
    }

    if cancel.is_cancelled() {
        item.status = if paused_flag.load(Ordering::Relaxed) {
            DownloadStatus::Paused
        } else {
            DownloadStatus::Cancelled
        };
        let _ = db.upsert_download(&item).await;
        return if paused_flag.load(Ordering::Relaxed) {
            WorkerOutcome::Paused(item)
        } else {
            WorkerOutcome::Cancelled(item)
        };
    }

    let Some(download_url) = item.resolved_url.clone() else {
        let err = "Missing resolved download URL".to_string();
        item.status = DownloadStatus::Failed(err.clone());
        return WorkerOutcome::Failed {
            item,
            retryable: false,
            error: err,
        };
    };

    if let Err(e) = fs::create_dir_all(&item.save_dir) {
        let err = format!("Cannot create directory {:?}: {e}", item.save_dir);
        item.status = DownloadStatus::Failed(err.clone());
        let _ = db.upsert_download(&item).await;
        return WorkerOutcome::Failed {
            item,
            retryable: false,
            error: err,
        };
    }

    let dest_path = item.dest_path();
    let part_path = part_file_path(&dest_path);

    // Prepare .yoinkpart file
    if !part_path.exists() {
        item.chunks.clear();
        item.downloaded_bytes = 0;
        if let Err(e) = File::create(&part_path) {
            let err = format!("Cannot create part file {:?}: {e}", part_path);
            item.status = DownloadStatus::Failed(err.clone());
            let _ = db.upsert_download(&item).await;
            return WorkerOutcome::Failed {
                item,
                retryable: false,
                error: err,
            };
        }
    }

    // Build chunks if empty
    if item.chunks.is_empty() {
        if let Some(total) = item.total_bytes {
            let plugin_max = plugins.max_connections_for_plugin(&item.plugin_id);
            let max_chunks = cfg.max_chunks_per_download.min(plugin_max).max(1);
            item.chunks = build_chunks(total, max_chunks, item.supports_resume);
            if let Ok(f) = OpenOptions::new().write(true).open(&part_path) {
                let _ = f.set_len(total);
            }
        } else {
            item.chunks = vec![ChunkState {
                index: 0,
                start: 0,
                end: u64::MAX,
                downloaded: 0,
                completed: false,
            }];
        }
    }

    item.status = DownloadStatus::Downloading;
    let _ = db.upsert_download(&item).await;
    let _ = event_tx.send(EngineEvent::ItemUpdated(item.clone()));

    let client = plugins.http_client();
    let shared_chunks = Arc::new(Mutex::new(item.chunks.clone()));
    let total_downloaded = Arc::new(AtomicU64::new(
        item.chunks.iter().map(|c| c.downloaded).sum(),
    ));
    let item_id = item.id;

    let (err_tx, mut err_rx) = mpsc::channel::<(bool, String)>(16);
    let mut handles = Vec::new();
    let is_zero_byte_file = item.total_bytes == Some(0);
    let can_refresh_resolved_url = !was_resolved_from_plugin
        || item.resolved_url.as_deref() != Some(item.original_url.as_str());

    if is_zero_byte_file {
        if let Some(c) = item.chunks.first_mut() {
            c.completed = true;
        }
    } else {
        for chunk_idx in 0..item.chunks.len() {
            let chunk = item.chunks[chunk_idx].clone();
            if chunk.completed {
                continue;
            }

            let client = client.clone();
            let url = download_url.clone();
            let headers = item.headers.clone();
            let cipher = item.cipher.clone();
            let part_path = part_path.clone();
            let limiter = limiter.clone();
            let cancel = cancel.clone();
            let shared_chunks = shared_chunks.clone();
            let total_downloaded = total_downloaded.clone();
            let err_tx = err_tx.clone();
            let unknown_len = item.total_bytes.is_none();

            handles.push(tokio::spawn(async move {
                let mut pos = chunk.start + chunk.downloaded;
                if !unknown_len && pos > chunk.end {
                    let mut guard = shared_chunks.lock().unwrap();
                    guard[chunk_idx].completed = true;
                    return;
                }

                let mut req = client.get(&url);
                for (k, v) in &headers {
                    req = req.header(k.as_str(), v.as_str());
                }
                if !unknown_len && (pos > 0 || chunk.end != u64::MAX) {
                    req = req.header("Range", format!("bytes={pos}-{}", chunk.end));
                }

                let resp = match req.send().await {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = err_tx.send((true, e.to_string())).await;
                        return;
                    }
                };

                let status = resp.status();
                if status.as_u16() == 509 {
                    let _ = err_tx
                        .send((
                            true,
                            "HTTP 509 Bandwidth Limit Exceeded (Mega transfer quota)".to_string(),
                        ))
                        .await;
                    return;
                }
                if status.as_u16() == 403
                    || status.as_u16() == 410
                    || (status.as_u16() == 404 && can_refresh_resolved_url)
                {
                    let _ = err_tx
                        .send((true, format!("HTTP {status} (expired link)")))
                        .await;
                    return;
                }
                if !status.is_success() && status.as_u16() != 206 {
                    let _ = err_tx
                        .send((
                            status.is_server_error() || status.as_u16() == 429,
                            format!("HTTP {status}"),
                        ))
                        .await;
                    return;
                }

                // If server ignored Range and returned 200 for a resumed/non-zero chunk, reset to 0 for chunk 0 or abort extra chunks.
                if status.as_u16() == 200 && pos > 0 {
                    if chunk.index > 0 {
                        return;
                    }
                    let prev = chunk.downloaded;
                    pos = 0;
                    total_downloaded.fetch_sub(prev, Ordering::Relaxed);
                    let mut guard = shared_chunks.lock().unwrap();
                    guard[chunk_idx].downloaded = 0;
                }

                let mut file = match OpenOptions::new().write(true).open(&part_path) {
                    Ok(f) => f,
                    Err(e) => {
                        let _ = err_tx.send((false, e.to_string())).await;
                        return;
                    }
                };
                if let Err(e) = file.seek(SeekFrom::Start(pos)) {
                    let _ = err_tx.send((false, e.to_string())).await;
                    return;
                }

                let decryptor = match cipher {
                    StreamCipher::Aes128Ctr { key, nonce } => {
                        Some(AesCtrDecryptor::new(key, nonce))
                    }
                    StreamCipher::None => None,
                };

                let mut stream = resp.bytes_stream();
                loop {
                    tokio::select! {
                        _ = cancel.cancelled() => {
                            let _ = file.flush();
                            return;
                        }
                        next = stream.next() => {
                            match next {
                                Some(Ok(bytes)) => {
                                    let len = bytes.len();
                                    limiter.acquire(len).await;

                                    let mut buf = bytes.to_vec();
                                    if let Some(ref dec) = decryptor {
                                        dec.decrypt_at(pos, &mut buf);
                                    }

                                    if let Err(e) = file.write_all(&buf) {
                                        let _ = err_tx.send((false, e.to_string())).await;
                                        return;
                                    }
                                    pos += len as u64;
                                    total_downloaded.fetch_add(len as u64, Ordering::Relaxed);
                                    let mut guard = shared_chunks.lock().unwrap();
                                    guard[chunk_idx].downloaded += len as u64;
                                }
                                Some(Err(e)) => {
                                    let _ = file.flush();
                                    let _ = err_tx.send((true, e.to_string())).await;
                                    return;
                                }
                                None => {
                                    let _ = file.flush();
                                    let mut guard = shared_chunks.lock().unwrap();
                                    guard[chunk_idx].completed = true;
                                    return;
                                }
                            }
                        }
                    }
                }
            }));
        }
    }
    drop(err_tx);

    // Monitor progress & DB persistence while chunk tasks run
    let mut last_bytes = total_downloaded.load(Ordering::Relaxed);
    let mut last_tick = Instant::now();
    let mut last_db_flush = Instant::now();
    let mut first_error: Option<(bool, String)> = None;

    if !handles.is_empty() {
        loop {
            tokio::select! {
                Some(err) = err_rx.recv() => {
                    if first_error.is_none() {
                        first_error = Some(err);
                        cancel.cancel();
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(120)) => {
                    let now = Instant::now();
                    let cur = total_downloaded.load(Ordering::Relaxed);
                    let dt = now.duration_since(last_tick).as_secs_f64().max(0.05);
                    let speed = ((cur.saturating_sub(last_bytes)) as f64 / dt) as u64;
                    last_bytes = cur;
                    last_tick = now;

                    let chunks_snapshot = shared_chunks.lock().unwrap().clone();
                    item.downloaded_bytes = cur;
                    item.speed_bps = speed;
                    item.chunks = chunks_snapshot;
                    let _ = event_tx.send(EngineEvent::ItemProgress {
                        id: item_id,
                        downloaded_bytes: cur,
                        total_bytes: item.total_bytes,
                        speed_bps: speed,
                        chunks: item.chunks.clone(),
                    });

                    if now.duration_since(last_db_flush) >= Duration::from_millis(500) {
                        let _ = db.update_download_progress(item_id, cur, &item.chunks).await;
                        last_db_flush = now;
                    }

                    if handles.iter().all(|h| h.is_finished()) {
                        break;
                    }
                }
            }
        }
    }

    for h in handles {
        let _ = h.await;
    }

    item.chunks = shared_chunks.lock().unwrap().clone();
    item.downloaded_bytes = total_downloaded.load(Ordering::Relaxed);
    item.speed_bps = 0;

    if let Some((retryable, err)) = first_error {
        if err.contains("expired link") {
            item.resolved_url = None;
        }
        item.status = DownloadStatus::Failed(err.clone());
        let _ = db.upsert_download(&item).await;
        emit_log(LogLevel::Error, format!("{}: {err}", item.filename));
        return WorkerOutcome::Failed {
            item,
            retryable,
            error: err,
        };
    }

    if cancel.is_cancelled() {
        let is_pause = paused_flag.load(Ordering::Relaxed);
        item.status = if is_pause {
            DownloadStatus::Paused
        } else {
            DownloadStatus::Cancelled
        };
        let _ = db.upsert_download(&item).await;
        return if is_pause {
            WorkerOutcome::Paused(item)
        } else {
            WorkerOutcome::Cancelled(item)
        };
    }

    // Verify checksum if provided
    if let Some(ref spec) = item.checksum {
        item.checksum_status = ChecksumStatus::Verifying;
        let _ = event_tx.send(EngineEvent::ItemUpdated(item.clone()));
        let status = verify_file_checksum(&part_path, spec);
        item.checksum_status = status.clone();
        if let ChecksumStatus::Mismatch { actual_hex } = status {
            let err = format!(
                "Checksum mismatch (expected {}, got {actual_hex})",
                spec.expected_hex
            );
            item.status = DownloadStatus::Failed(err.clone());
            let _ = db.upsert_download(&item).await;
            emit_log(LogLevel::Error, format!("{}: {err}", item.filename));
            return WorkerOutcome::Failed {
                item,
                retryable: false,
                error: err,
            };
        }
    }

    // Rename .yoinkpart -> final destination
    let Some(final_path) = resolve_dest_conflict(&dest_path, cfg.conflict_policy) else {
        let _ = fs::remove_file(&part_path);
        item.status = DownloadStatus::Completed;
        item.completed_at = Some(chrono::Utc::now().timestamp());
        let _ = db.upsert_download(&item).await;
        return WorkerOutcome::Completed(item);
    };

    if final_path != dest_path {
        if let Some(name) = final_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
        {
            item.filename = name;
        }
    }
    if final_path.exists() && cfg.conflict_policy == ConflictPolicy::Overwrite {
        let _ = fs::remove_file(&final_path);
    }
    if let Err(e) = fs::rename(&part_path, &final_path) {
        let err = format!("Failed to finalize {:?}: {e}", final_path);
        item.status = DownloadStatus::Failed(err.clone());
        let _ = db.upsert_download(&item).await;
        return WorkerOutcome::Failed {
            item,
            retryable: false,
            error: err,
        };
    }

    if item.total_bytes.is_none() {
        item.total_bytes = Some(item.downloaded_bytes);
    }
    item.status = DownloadStatus::Completed;
    item.completed_at = Some(chrono::Utc::now().timestamp());
    let _ = db.upsert_download(&item).await;
    let _ = db
        .add_history(&HistoryEntry {
            id: 0,
            filename: item.filename.clone(),
            url: item.original_url.clone(),
            host: item.host.clone(),
            save_path: final_path.to_string_lossy().into_owned(),
            total_bytes: item.total_bytes.unwrap_or(item.downloaded_bytes),
            completed_at: item.completed_at.unwrap_or_default(),
        })
        .await;
    emit_log(LogLevel::Info, format!("Completed {}", item.filename));

    // Auto-extract if enabled and file is primary archive volume
    if item.extract_after_download
        && cfg.extract.enabled
        && extractor::detect_archive(&final_path).is_some()
    {
        item.status = DownloadStatus::Extracting;
        item.extract_status = ExtractStatus::Pending;
        let _ = event_tx.send(EngineEvent::ItemUpdated(item.clone()));

        let item_pw = item.archive_password.clone();
        let pkg_pw = package_password.clone();
        let ext_cfg = cfg.extract.clone();
        let fp = final_path.clone();
        let ev_tx = event_tx.clone();

        let extract_res = tokio::task::spawn_blocking(move || {
            extractor::extract_archive(
                &fp,
                item_pw.as_deref(),
                pkg_pw.as_deref(),
                &ext_cfg,
                |progress, file| {
                    let _ = ev_tx.send(EngineEvent::ExtractProgress {
                        id: item_id,
                        progress,
                        current_file: file.to_string(),
                    });
                },
            )
        })
        .await;

        match extract_res {
            Ok(Ok(outcome)) => {
                item.status = DownloadStatus::Extracted;
                item.extract_status = ExtractStatus::Completed {
                    extracted_files: outcome.extracted_files,
                    output_dir: outcome.output_dir,
                };
                emit_log(
                    LogLevel::Info,
                    format!(
                        "Extracted {} ({} files)",
                        item.filename, outcome.extracted_files
                    ),
                );
            }
            Ok(Err(e)) => {
                item.extract_status = ExtractStatus::Failed(e.to_string());
                emit_log(
                    LogLevel::Warn,
                    format!("Auto-extract failed for {}: {e}", item.filename),
                );
            }
            Err(e) => {
                item.extract_status = ExtractStatus::Failed(e.to_string());
            }
        }
        let _ = db.upsert_download(&item).await;
    }

    // Optional post-download shell hook
    if let Some(ref cmd_template) = cfg.post_download_command {
        let trimmed = cmd_template.trim();
        if !trimmed.is_empty() {
            let cmd_str = trimmed
                .replace("{file}", &final_path.to_string_lossy())
                .replace("{dir}", &item.save_dir.to_string_lossy())
                .replace("{name}", &item.filename);
            info!("Running post-download command: {cmd_str}");
            let _ = tokio::task::spawn_blocking(move || {
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", &cmd_str])
                        .spawn();
                }
                #[cfg(not(windows))]
                {
                    let _ = std::process::Command::new("sh")
                        .args(["-c", &cmd_str])
                        .spawn();
                }
            })
            .await;
        }
    }

    let _ = event_tx.send(EngineEvent::ItemUpdated(item.clone()));
    WorkerOutcome::Completed(item)
}
