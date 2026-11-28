use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use config::AppConfig;
use db::DownloadDatabase;
use model::{
    ChecksumAlgorithm, ChecksumSpec, ChunkState, DownloadItem, DownloadPackage, DownloadStatus,
    ExtractStatus, LogLevel, Priority,
};
use plugin::PluginManager;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{error, info};
use uuid::Uuid;

use crate::checksum::verify_file_checksum;
use crate::speed_limiter::SpeedLimiter;
use crate::worker::{run_download_item, WorkerOutcome};

pub mod checksum;
pub mod crypto;
pub mod speed_limiter;
pub mod worker;

#[derive(Debug, Clone)]
pub enum EngineCommand {
    AddPackage {
        package: DownloadPackage,
        start_immediately: bool,
    },
    StartAll,
    PauseAll,
    StopAll,
    StartItem(Uuid),
    ForceStartItem(Uuid),
    PauseItem(Uuid),
    RetryItem(Uuid),
    ResetItem(Uuid),
    SetItemPriority {
        id: Uuid,
        priority: Priority,
    },
    StartPackage(Uuid),
    PausePackage(Uuid),
    TogglePackageExpanded(Uuid),
    RemoveItem {
        id: Uuid,
        delete_files: bool,
    },
    RemovePackage {
        id: Uuid,
        delete_files: bool,
    },
    ClearCompleted,
    ExtractItem(Uuid),
    VerifyChecksum {
        id: Uuid,
        algorithm: ChecksumAlgorithm,
        expected_hex: String,
    },
    UpdateConfig(Box<AppConfig>),
    SetSpeedLimit(u64),
    Shutdown,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum EngineEvent {
    Snapshot(Vec<DownloadPackage>),
    ItemUpdated(DownloadItem),
    ItemProgress {
        id: Uuid,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        speed_bps: u64,
        chunks: Vec<ChunkState>,
    },
    ExtractProgress {
        id: Uuid,
        progress: f32,
        current_file: String,
    },
    Log {
        level: LogLevel,
        source: String,
        message: String,
    },
    AllDownloadsFinished,
}

pub struct DownloadEngine {
    _runtime: Runtime,
    cmd_tx: mpsc::UnboundedSender<EngineCommand>,
    event_rx: crossbeam_channel::Receiver<EngineEvent>,
    plugins: PluginManager,
}

impl DownloadEngine {
    pub fn start(cfg: AppConfig, db_path: &std::path::Path) -> Self {
        let runtime = Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .thread_name("yoink-engine")
            .build()
            .expect("Failed to create Tokio runtime");

        let plugins = PluginManager::new(&cfg.proxy, &cfg.plugins);
        let db_path_owned = db_path.to_path_buf();

        let db = runtime.block_on(async move {
            DownloadDatabase::new(&db_path_owned)
                .await
                .unwrap_or_else(|e| {
                    error!("Failed to open db, using in-memory: {e}");
                    tokio::runtime::Handle::current()
                        .block_on(DownloadDatabase::in_memory())
                        .expect("in-memory db")
                })
        });

        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = crossbeam_channel::unbounded();

        let plugins_clone = plugins.clone();
        runtime.spawn(async move {
            engine_loop(cfg, db, plugins_clone, cmd_rx, event_tx).await;
        });

        Self {
            _runtime: runtime,
            cmd_tx,
            event_rx,
            plugins,
        }
    }

    pub fn send(&self, cmd: EngineCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn drain_events(&self) -> Vec<EngineEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn plugins(&self) -> &PluginManager {
        &self.plugins
    }
}

struct ActiveWorker {
    cancel: CancellationToken,
    paused: Arc<AtomicBool>,
    host: String,
}

async fn engine_loop(
    mut cfg: AppConfig,
    db: DownloadDatabase,
    plugins: PluginManager,
    mut cmd_rx: mpsc::UnboundedReceiver<EngineCommand>,
    event_tx: crossbeam_channel::Sender<EngineEvent>,
) {
    let mut packages = db.load_packages().await.unwrap_or_default();
    let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));

    let limiter = SpeedLimiter::new(cfg.effective_speed_limit_bps());
    let mut active: HashMap<Uuid, ActiveWorker> = HashMap::new();
    let (done_tx, mut done_rx) = mpsc::unbounded_channel::<(Uuid, WorkerOutcome)>();
    let mut had_active = false;

    loop {
        // Schedule queued items up to concurrency limits
        schedule_ready(
            &mut packages,
            &cfg,
            &db,
            &plugins,
            &limiter,
            &mut active,
            &done_tx,
            &event_tx,
            false,
            None,
        )
        .await;

        if had_active && active.is_empty() {
            let any_queued = packages
                .iter()
                .flat_map(|p| p.items.iter())
                .any(|i| matches!(i.status, DownloadStatus::Queued));
            if !any_queued {
                let _ = event_tx.send(EngineEvent::AllDownloadsFinished);
            }
        }
        had_active = !active.is_empty();

        tokio::select! {
            Some((id, outcome)) = done_rx.recv() => {
                active.remove(&id);
                let mut retry_delay = None;
                match outcome {
                    WorkerOutcome::Completed(updated)
                    | WorkerOutcome::Paused(updated)
                    | WorkerOutcome::Cancelled(updated) => {
                        replace_item(&mut packages, updated);
                    }
                    WorkerOutcome::Expanded {
                        original_item_id,
                        package_id,
                        package_name,
                        items,
                    } => {
                        let _ = db.delete_download(original_item_id).await;
                        if let Some(pkg) = packages.iter_mut().find(|p| p.id == package_id) {
                            pkg.items.retain(|i| i.id != original_item_id);
                            if pkg.items.is_empty() {
                                if let Some(name) = package_name {
                                    pkg.name = name;
                                    let _ = db.upsert_package(pkg).await;
                                }
                            }
                            for new_item in items {
                                let _ = db.upsert_download(&new_item).await;
                                pkg.items.push(new_item);
                            }
                        }
                    }
                    WorkerOutcome::Failed { mut item, retryable, error } => {
                        if retryable && item.retries < cfg.max_retries {
                            item.retries += 1;
                            item.status = DownloadStatus::Queued;
                            let delay = cfg.retry_delay_secs * u64::from(item.retries);
                            retry_delay = Some((item.id, delay));
                            let _ = event_tx.send(EngineEvent::Log {
                                level: LogLevel::Warn,
                                source: item.host.clone(),
                                message: format!("Retrying {} in {delay}s ({}/{}): {error}", item.filename, item.retries, cfg.max_retries),
                            });
                        }
                        let _ = db.upsert_download(&item).await;
                        replace_item(&mut packages, item);
                    }
                }
                let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                if let Some((_retry_id, secs)) = retry_delay {
                    tokio::time::sleep(Duration::from_secs(secs.min(10))).await;
                }
            }
            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    EngineCommand::Shutdown => {
                        for (_, w) in active.drain() {
                            w.paused.store(true, Ordering::Relaxed);
                            w.cancel.cancel();
                        }
                        info!("DownloadEngine shutting down");
                        break;
                    }
                    EngineCommand::AddPackage { mut package, start_immediately } => {
                        if !start_immediately {
                            for item in &mut package.items {
                                if matches!(item.status, DownloadStatus::Queued) {
                                    item.status = DownloadStatus::Paused;
                                }
                            }
                        }
                        let _ = db.upsert_package(&package).await;
                        for item in &package.items {
                            let _ = db.upsert_download(item).await;
                        }
                        packages.push(package);
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::StartAll => {
                        for pkg in &mut packages {
                            for item in &mut pkg.items {
                                if item.status.can_start() {
                                    item.status = DownloadStatus::Queued;
                                    let _ = db.upsert_download(item).await;
                                }
                            }
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::PauseAll => {
                        for pkg in &mut packages {
                            for item in &mut pkg.items {
                                if matches!(item.status, DownloadStatus::Queued) {
                                    item.status = DownloadStatus::Paused;
                                    let _ = db.upsert_download(item).await;
                                }
                            }
                        }
                        for w in active.values() {
                            w.paused.store(true, Ordering::Relaxed);
                            w.cancel.cancel();
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::StopAll => {
                        for pkg in &mut packages {
                            for item in &mut pkg.items {
                                if matches!(item.status, DownloadStatus::Queued) {
                                    item.status = DownloadStatus::Cancelled;
                                    let _ = db.upsert_download(item).await;
                                }
                            }
                        }
                        for w in active.values() {
                            w.paused.store(false, Ordering::Relaxed);
                            w.cancel.cancel();
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::StartItem(id) | EngineCommand::RetryItem(id) => {
                        if let Some(item) = find_item_mut(&mut packages, id) {
                            if item.status.can_start() {
                                item.status = DownloadStatus::Queued;
                                let _ = db.upsert_download(item).await;
                            }
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::ForceStartItem(id) => {
                        if let Some(item) = find_item_mut(&mut packages, id) {
                            if item.status.can_start() {
                                item.status = DownloadStatus::Queued;
                            }
                        }
                        schedule_ready(
                            &mut packages,
                            &cfg,
                            &db,
                            &plugins,
                            &limiter,
                            &mut active,
                            &done_tx,
                            &event_tx,
                            true,
                            Some(id),
                        )
                        .await;
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::PauseItem(id) => {
                        if let Some(w) = active.get(&id) {
                            w.paused.store(true, Ordering::Relaxed);
                            w.cancel.cancel();
                        } else if let Some(item) = find_item_mut(&mut packages, id) {
                            if item.status.can_pause() {
                                item.status = DownloadStatus::Paused;
                                let _ = db.upsert_download(item).await;
                            }
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::ResetItem(id) => {
                        if let Some(w) = active.get(&id) {
                            w.paused.store(false, Ordering::Relaxed);
                            w.cancel.cancel();
                        }
                        if let Some(item) = find_item_mut(&mut packages, id) {
                            let _ = fs::remove_file(item.part_path());
                            item.downloaded_bytes = 0;
                            item.speed_bps = 0;
                            item.chunks.clear();
                            item.retries = 0;
                            item.status = DownloadStatus::Queued;
                            let _ = db.upsert_download(item).await;
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::SetItemPriority { id, priority } => {
                        if let Some(item) = find_item_mut(&mut packages, id) {
                            item.priority = priority;
                            let _ = db.upsert_download(item).await;
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::StartPackage(pkg_id) => {
                        if let Some(pkg) = packages.iter_mut().find(|p| p.id == pkg_id) {
                            for item in &mut pkg.items {
                                if item.status.can_start() {
                                    item.status = DownloadStatus::Queued;
                                    let _ = db.upsert_download(item).await;
                                }
                            }
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::PausePackage(pkg_id) => {
                        if let Some(pkg) = packages.iter_mut().find(|p| p.id == pkg_id) {
                            for item in &mut pkg.items {
                                if let Some(w) = active.get(&item.id) {
                                    w.paused.store(true, Ordering::Relaxed);
                                    w.cancel.cancel();
                                } else if item.status.can_pause() {
                                    item.status = DownloadStatus::Paused;
                                    let _ = db.upsert_download(item).await;
                                }
                            }
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::TogglePackageExpanded(pkg_id) => {
                        if let Some(pkg) = packages.iter_mut().find(|p| p.id == pkg_id) {
                            pkg.expanded = !pkg.expanded;
                            let _ = db.upsert_package(pkg).await;
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::RemoveItem { id, delete_files } => {
                        if let Some(w) = active.get(&id) {
                            w.paused.store(false, Ordering::Relaxed);
                            w.cancel.cancel();
                        }
                        for pkg in &mut packages {
                            if let Some(pos) = pkg.items.iter().position(|i| i.id == id) {
                                let removed = pkg.items.remove(pos);
                                if delete_files {
                                    let _ = fs::remove_file(removed.part_path());
                                    let _ = fs::remove_file(removed.dest_path());
                                }
                                let _ = db.delete_download(id).await;
                                break;
                            }
                        }
                        packages.retain(|p| !p.items.is_empty());
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::RemovePackage { id, delete_files } => {
                        if let Some(pos) = packages.iter().position(|p| p.id == id) {
                            let pkg = packages.remove(pos);
                            for item in pkg.items {
                                if let Some(w) = active.get(&item.id) {
                                    w.paused.store(false, Ordering::Relaxed);
                                    w.cancel.cancel();
                                }
                                if delete_files {
                                    let _ = fs::remove_file(item.part_path());
                                    let _ = fs::remove_file(item.dest_path());
                                }
                            }
                            let _ = db.delete_package(id).await;
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::ClearCompleted => {
                        let mut removed_ids = HashSet::new();
                        for pkg in &mut packages {
                            pkg.items.retain(|i| {
                                if i.status.is_finished() {
                                    removed_ids.insert(i.id);
                                    false
                                } else {
                                    true
                                }
                            });
                        }
                        for id in removed_ids {
                            let _ = db.delete_download(id).await;
                        }
                        let empty_pkgs: Vec<Uuid> = packages
                            .iter()
                            .filter(|p| p.items.is_empty())
                            .map(|p| p.id)
                            .collect();
                        for pid in empty_pkgs {
                            let _ = db.delete_package(pid).await;
                        }
                        packages.retain(|p| !p.items.is_empty());
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::ExtractItem(id) => {
                        let pkg_pw = packages
                            .iter()
                            .find(|p| p.items.iter().any(|i| i.id == id))
                            .and_then(|p| p.archive_password.clone());
                        if let Some(item) = find_item_mut(&mut packages, id) {
                            let dest = item.dest_path();
                            let item_pw = item.archive_password.clone();
                            let ext_cfg = cfg.extract.clone();
                            let ev_tx = event_tx.clone();
                            item.status = DownloadStatus::Extracting;
                            item.extract_status = ExtractStatus::Pending;
                            let _ = event_tx.send(EngineEvent::ItemUpdated(item.clone()));

                            let res = tokio::task::spawn_blocking(move || {
                                extractor::extract_archive(
                                    &dest,
                                    item_pw.as_deref(),
                                    pkg_pw.as_deref(),
                                    &ext_cfg,
                                    |progress, file| {
                                        let _ = ev_tx.send(EngineEvent::ExtractProgress {
                                            id,
                                            progress,
                                            current_file: file.to_string(),
                                        });
                                    },
                                )
                            })
                            .await;

                            if let Some(item) = find_item_mut(&mut packages, id) {
                                match res {
                                    Ok(Ok(outcome)) => {
                                        item.status = DownloadStatus::Extracted;
                                        item.extract_status = ExtractStatus::Completed {
                                            extracted_files: outcome.extracted_files,
                                            output_dir: outcome.output_dir,
                                        };
                                    }
                                    Ok(Err(e)) => {
                                        item.status = DownloadStatus::Completed;
                                        item.extract_status = ExtractStatus::Failed(e.to_string());
                                    }
                                    Err(e) => {
                                        item.status = DownloadStatus::Completed;
                                        item.extract_status = ExtractStatus::Failed(e.to_string());
                                    }
                                }
                                let _ = db.upsert_download(item).await;
                            }
                            let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                        }
                    }
                    EngineCommand::VerifyChecksum { id, algorithm, expected_hex } => {
                        if let Some(item) = find_item_mut(&mut packages, id) {
                            let spec = ChecksumSpec {
                                algorithm,
                                expected_hex,
                            };
                            let path = if item.dest_path().exists() {
                                item.dest_path()
                            } else {
                                item.part_path()
                            };
                            item.checksum = Some(spec.clone());
                            item.checksum_status = verify_file_checksum(&path, &spec);
                            let _ = db.upsert_download(item).await;
                        }
                        let _ = event_tx.send(EngineEvent::Snapshot(packages.clone()));
                    }
                    EngineCommand::UpdateConfig(new_cfg) => {
                        plugins.update_proxy(&new_cfg.proxy);
                        plugins.update_configs(&new_cfg.plugins);
                        limiter.set_limit_bps(new_cfg.effective_speed_limit_bps());
                        cfg = *new_cfg;
                    }
                    EngineCommand::SetSpeedLimit(bps) => {
                        limiter.set_limit_bps(bps);
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn schedule_ready(
    packages: &mut [DownloadPackage],
    cfg: &AppConfig,
    db: &DownloadDatabase,
    plugins: &PluginManager,
    limiter: &SpeedLimiter,
    active: &mut HashMap<Uuid, ActiveWorker>,
    done_tx: &mpsc::UnboundedSender<(Uuid, WorkerOutcome)>,
    event_tx: &crossbeam_channel::Sender<EngineEvent>,
    force: bool,
    only_id: Option<Uuid>,
) {
    let mut candidates: Vec<(Priority, i64, Uuid, Option<String>)> = Vec::new();
    for pkg in packages.iter() {
        for item in &pkg.items {
            if let Some(target) = only_id {
                if item.id != target {
                    continue;
                }
            }
            if matches!(item.status, DownloadStatus::Queued) && !active.contains_key(&item.id) {
                candidates.push((
                    item.priority,
                    item.created_at,
                    item.id,
                    pkg.archive_password.clone(),
                ));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    for (_, _, id, pkg_pw) in candidates {
        if !force && active.len() >= cfg.max_concurrent_downloads.max(1) as usize {
            break;
        }
        let Some(item) = find_item_mut(packages, id) else {
            continue;
        };
        let host_active = active.values().filter(|w| w.host == item.host).count();
        if !force && host_active >= cfg.max_downloads_per_host.max(1) as usize {
            continue;
        }

        item.status = DownloadStatus::Downloading;
        let item_clone = item.clone();
        let cancel = CancellationToken::new();
        let paused = Arc::new(AtomicBool::new(false));
        active.insert(
            id,
            ActiveWorker {
                cancel: cancel.clone(),
                paused: paused.clone(),
                host: item_clone.host.clone(),
            },
        );

        let cfg_c = cfg.clone();
        let plugins_c = plugins.clone();
        let db_c = db.clone();
        let limiter_c = limiter.clone();
        let event_tx_c = event_tx.clone();
        let done_tx_c = done_tx.clone();

        tokio::spawn(async move {
            let outcome = run_download_item(
                item_clone,
                pkg_pw,
                cfg_c,
                plugins_c,
                db_c,
                limiter_c,
                cancel,
                paused,
                event_tx_c,
            )
            .await;
            let _ = done_tx_c.send((id, outcome));
        });
    }
}

fn find_item_mut(packages: &mut [DownloadPackage], id: Uuid) -> Option<&mut DownloadItem> {
    packages
        .iter_mut()
        .flat_map(|p| p.items.iter_mut())
        .find(|i| i.id == id)
}

fn replace_item(packages: &mut [DownloadPackage], updated: DownloadItem) {
    if let Some(slot) = find_item_mut(packages, updated.id) {
        *slot = updated;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_test_http_server(payload: Arc<Vec<u8>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let data = payload.clone();
                tokio::spawn(async move {
                    let mut req_buf = [0u8; 2048];
                    let Ok(n) = sock.read(&mut req_buf).await else {
                        return;
                    };
                    let req = String::from_utf8_lossy(&req_buf[..n]);
                    let is_head = req.starts_with("HEAD ");
                    let range_line = req
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                        .map(|l| l.to_string());

                    if let Some(rl) = range_line {
                        let spec = rl.split(':').nth(1).unwrap_or("").trim();
                        let range = spec.strip_prefix("bytes=").unwrap_or("0-0");
                        let mut parts = range.split('-');
                        let start: usize = parts.next().unwrap_or("0").parse().unwrap_or(0);
                        let end: usize = parts
                            .next()
                            .and_then(|s| if s.is_empty() { None } else { s.parse().ok() })
                            .unwrap_or(data.len().saturating_sub(1))
                            .min(data.len().saturating_sub(1));
                        let slice = &data[start..=end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                            slice.len(),
                            start,
                            end,
                            data.len()
                        );
                        let _ = sock.write_all(header.as_bytes()).await;
                        if !is_head {
                            let _ = sock.write_all(slice).await;
                        }
                    } else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                            data.len()
                        );
                        let _ = sock.write_all(header.as_bytes()).await;
                        if !is_head {
                            let _ = sock.write_all(&data).await;
                        }
                    }
                });
            }
        });
        format!("http://{addr}/payload.bin")
    }

    #[tokio::test]
    async fn test_segmented_download_and_pause_resume() {
        let mut raw = vec![0u8; 1_500_000];
        for (i, b) in raw.iter_mut().enumerate() {
            *b = (i % 251) as u8;
        }
        let payload = Arc::new(raw);
        let url = spawn_test_http_server(payload.clone()).await;

        let tmp = std::env::temp_dir().join(format!("yoink_eng_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let db = DownloadDatabase::in_memory().await.unwrap();
        let plugins = PluginManager::default();
        let cfg = AppConfig::default();
        let limiter = SpeedLimiter::new(0);
        let (ev_tx, _ev_rx) = crossbeam_channel::unbounded();

        let pkg = DownloadPackage::new("Test".into(), tmp.clone());
        let mut item = DownloadItem::new(
            pkg.id,
            url,
            "127.0.0.1".into(),
            "direct".into(),
            "payload.bin".into(),
            tmp.clone(),
        );
        item.total_bytes = Some(payload.len() as u64);

        let cancel = CancellationToken::new();
        let paused = Arc::new(AtomicBool::new(false));
        let outcome = run_download_item(
            item,
            None,
            cfg,
            plugins,
            db,
            limiter,
            cancel,
            paused,
            ev_tx,
        )
        .await;

        match outcome {
            WorkerOutcome::Completed(done_item) => {
                assert_eq!(done_item.chunks.len(), 4);
                let disk = fs::read(tmp.join("payload.bin")).unwrap();
                assert_eq!(disk, *payload);
            }
            other => panic!("Expected Completed, got {other:?}"),
        }

        let _ = fs::remove_dir_all(&tmp);
    }
}
