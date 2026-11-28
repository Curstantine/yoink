use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use aes::cipher::{
    block_padding::NoPadding, BlockCipherDecrypt, BlockModeDecrypt, KeyInit, KeyIvInit,
};
use aes::Aes128;
use async_trait::async_trait;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use base64::{alphabet, Engine};
use model::{sanitize_filename, LinkStatus, StreamCipher};
use regex::Regex;
use serde_json::{json, Value};
use yoink_plugin_sdk::{
    CrawlResult, CrawledLink, LinkCheckResult, PluginContext, PluginError, PluginMeta,
    ResolvedFile, ResolvedResult, SettingOption, SitePlugin,
};

const MEGA_API_URL: &str = "https://g.api.mega.co.nz/cs";
const FOLDER_CACHE_TTL: Duration = Duration::from_secs(600);

static REQ_SEQ: AtomicU64 = AtomicU64::new(1);

const MEGA_B64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::URL_SAFE,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MegaFolderFilter {
    File(String),
    Folder(String),
    Node(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MegaTarget {
    File {
        id: String,
        key: String,
    },
    Folder {
        id: String,
        key: String,
        filter: Option<MegaFolderFilter>,
    },
}

#[derive(Debug, Clone)]
pub struct MegaNode {
    pub id: String,
    pub name: String,
    pub parent: String,
    pub node_type: i64,
    pub size: Option<u64>,
    pub file_key: Option<([u8; 16], [u8; 8])>,
}

#[derive(Debug, Clone)]
pub struct ParsedMegaFolder {
    pub root_id: Option<String>,
    pub nodes: HashMap<String, MegaNode>,
}

#[derive(Debug, Clone)]
pub struct SelectedMegaFile {
    pub node_id: String,
    pub name: String,
    pub relative_dir: Option<PathBuf>,
    pub size: Option<u64>,
    pub aes_key: [u8; 16],
    pub nonce: [u8; 8],
}

#[derive(Clone)]
struct CachedFolder {
    fetched_at: Instant,
    folder: ParsedMegaFolder,
}

pub struct MegaPlugin {
    folder_cache: Mutex<HashMap<(String, String), CachedFolder>>,
}

impl Default for MegaPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl MegaPlugin {
    pub fn new() -> Self {
        Self {
            folder_cache: Mutex::new(HashMap::new()),
        }
    }

    async fn get_or_fetch_folder(
        &self,
        id: &str,
        key: &str,
        ctx: &PluginContext,
    ) -> Result<ParsedMegaFolder, PluginError> {
        let master_vec = mega_b64_decode(key)?;
        if master_vec.len() < 16 {
            return Err(PluginError::Crypto("Mega folder key too short".into()));
        }
        let mut master_key = [0u8; 16];
        master_key.copy_from_slice(&master_vec[..16]);

        let cache_key = (id.to_string(), key.to_string());
        if let Ok(guard) = self.folder_cache.lock() {
            if let Some(entry) = guard.get(&cache_key) {
                if entry.fetched_at.elapsed() < FOLDER_CACHE_TTL {
                    return Ok(entry.folder.clone());
                }
            }
        }

        let folder_resp = mega_rpc(
            ctx,
            &[("n", id)],
            json!([{ "a": "f", "c": 1, "r": 1, "ca": 1 }]),
        )
        .await?;
        let nodes = folder_resp
            .get("f")
            .and_then(Value::as_array)
            .ok_or_else(|| PluginError::Other("Mega folder missing node list 'f'".into()))?;

        let parsed = parse_folder_nodes(nodes, &master_key)?;
        if let Ok(mut guard) = self.folder_cache.lock() {
            guard.insert(
                cache_key,
                CachedFolder {
                    fetched_at: Instant::now(),
                    folder: parsed.clone(),
                },
            );
        }
        Ok(parsed)
    }
}

pub fn parse_mega_url(url: &str) -> Option<MegaTarget> {
    let url = url.trim();

    // Modern: https://mega.nz/file/<id>#<key>
    let re_file = Regex::new(
        r"(?i)^https?://(?:www\.)?mega(?:\.co)?\.nz/file/([A-Za-z0-9_-]+)#([A-Za-z0-9_-]+)",
    )
    .ok()?;
    if let Some(caps) = re_file.captures(url) {
        return Some(MegaTarget::File {
            id: caps[1].to_string(),
            key: caps[2].to_string(),
        });
    }

    // Modern folder with optional /file/<sub_id> or /folder/<sub_id>:
    let re_folder = Regex::new(
        r"(?i)^https?://(?:www\.)?mega(?:\.co)?\.nz/folder/([A-Za-z0-9_-]+)#([A-Za-z0-9_-]+)(?:/(file|folder)/([A-Za-z0-9_-]+))?",
    )
    .ok()?;
    if let Some(caps) = re_folder.captures(url) {
        let filter = match (
            caps.get(3).map(|m| m.as_str().to_ascii_lowercase()),
            caps.get(4).map(|m| m.as_str().to_string()),
        ) {
            (Some(kind), Some(sub_id)) if kind == "file" => Some(MegaFolderFilter::File(sub_id)),
            (Some(kind), Some(sub_id)) if kind == "folder" => {
                Some(MegaFolderFilter::Folder(sub_id))
            }
            _ => None,
        };
        return Some(MegaTarget::Folder {
            id: caps[1].to_string(),
            key: caps[2].to_string(),
            filter,
        });
    }

    // Legacy file: https://mega.nz/#!<id>!<key>
    let re_legacy_file = Regex::new(
        r"(?i)^https?://(?:www\.)?mega(?:\.co)?\.nz/#!([A-Za-z0-9_-]+)!([A-Za-z0-9_-]+)",
    )
    .ok()?;
    if let Some(caps) = re_legacy_file.captures(url) {
        return Some(MegaTarget::File {
            id: caps[1].to_string(),
            key: caps[2].to_string(),
        });
    }

    // Legacy folder: https://mega.nz/#F!<id>!<key>[?<sub_id>]
    let re_legacy_folder = Regex::new(
        r"(?i)^https?://(?:www\.)?mega(?:\.co)?\.nz/#F!([A-Za-z0-9_-]+)!([A-Za-z0-9_-]+)(?:\?([A-Za-z0-9_-]+))?",
    )
    .ok()?;
    if let Some(caps) = re_legacy_folder.captures(url) {
        return Some(MegaTarget::Folder {
            id: caps[1].to_string(),
            key: caps[2].to_string(),
            filter: caps
                .get(3)
                .map(|m| MegaFolderFilter::Node(m.as_str().to_string())),
        });
    }

    None
}

pub fn mega_b64_decode(input: &str) -> Result<Vec<u8>, PluginError> {
    let cleaned = input.trim().trim_end_matches('=');
    MEGA_B64
        .decode(cleaned)
        .map_err(|e| PluginError::Crypto(format!("Invalid Mega base64: {e}")))
}

/// Unfolds a 32-byte Mega file key into `(aes_key_16, nonce_8)`.
pub fn unfold_file_key(raw: &[u8]) -> Result<([u8; 16], [u8; 8]), PluginError> {
    if raw.len() < 32 {
        return Err(PluginError::Crypto(format!(
            "Expected 32-byte Mega file key, got {} bytes",
            raw.len()
        )));
    }
    let mut aes_key = [0u8; 16];
    for i in 0..16 {
        aes_key[i] = raw[i] ^ raw[i + 16];
    }
    let mut nonce = [0u8; 8];
    nonce.copy_from_slice(&raw[16..24]);
    Ok((aes_key, nonce))
}

fn decrypt_ecb_blocks(key: &[u8; 16], data: &mut [u8]) -> Result<(), PluginError> {
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return Err(PluginError::Crypto(
            "Mega node key length is not a multiple of 16".to_string(),
        ));
    }
    let cipher = Aes128::new(key.into());
    for chunk in data.as_chunks_mut::<16>().0 {
        cipher.decrypt_block(chunk.into());
    }
    Ok(())
}

pub fn decrypt_attributes(at_b64: &str, aes_key: &[u8; 16]) -> Result<String, PluginError> {
    let mut encrypted = mega_b64_decode(at_b64)?;
    if encrypted.is_empty() || encrypted.len() % 16 != 0 {
        return Err(PluginError::Crypto(
            "Invalid Mega attribute ciphertext length".to_string(),
        ));
    }
    let iv = [0u8; 16];
    let decryptor = cbc::Decryptor::<Aes128>::new(aes_key.into(), &iv.into());
    let plain = decryptor
        .decrypt_padded::<NoPadding>(&mut encrypted)
        .map_err(|e| PluginError::Crypto(format!("Attribute CBC decrypt failed: {e}")))?;

    let trimmed = match plain.iter().position(|&b| b == 0) {
        Some(idx) => &plain[..idx],
        None => plain,
    };
    let text = std::str::from_utf8(trimmed)
        .map_err(|e| PluginError::Crypto(format!("Attribute UTF-8 error: {e}")))?;
    let json_str = text
        .strip_prefix("MEGA")
        .ok_or_else(|| PluginError::Crypto("Mega attribute missing MEGA prefix".to_string()))?;
    let val: Value = serde_json::from_str(json_str)?;
    let name = val
        .get("n")
        .and_then(Value::as_str)
        .ok_or_else(|| PluginError::Crypto("Mega attribute missing 'n' filename".to_string()))?;
    Ok(sanitize_filename(name))
}

pub fn parse_folder_nodes(
    nodes: &[Value],
    master_key: &[u8; 16],
) -> Result<ParsedMegaFolder, PluginError> {
    let mut all_handles = HashSet::new();
    for node in nodes {
        if let Some(h) = node.get("h").and_then(Value::as_str) {
            all_handles.insert(h.to_string());
        }
    }

    let mut parsed_nodes: HashMap<String, MegaNode> = HashMap::new();
    let mut root_id: Option<String> = None;
    let mut first_folder_id: Option<String> = None;

    for node in nodes {
        let Some(h) = node.get("h").and_then(Value::as_str) else {
            continue;
        };
        let parent = node
            .get("p")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let node_type = node.get("t").and_then(Value::as_i64).unwrap_or(-1);
        let size = node.get("s").and_then(Value::as_u64);
        let k_field = node.get("k").and_then(Value::as_str).unwrap_or("");
        let a_field = node.get("a").and_then(Value::as_str);

        type KeyCandidate = (String, Option<([u8; 16], [u8; 8])>);
        let mut chosen: Option<KeyCandidate> = None;
        let mut fallback: Option<KeyCandidate> = None;

        for part in k_field.split('/') {
            let Some(encrypted_key_b64) = part.split(':').nth(1) else {
                continue;
            };
            let Ok(mut raw_node_key) = mega_b64_decode(encrypted_key_b64) else {
                continue;
            };
            if raw_node_key.len() != 16 && raw_node_key.len() != 32 {
                continue;
            }
            if decrypt_ecb_blocks(master_key, &mut raw_node_key).is_err() {
                continue;
            }

            let (attr_key, file_key) = if node_type == 0 && raw_node_key.len() >= 32 {
                let Ok((aes_key, nonce)) = unfold_file_key(&raw_node_key) else {
                    continue;
                };
                (aes_key, Some((aes_key, nonce)))
            } else {
                let mut k = [0u8; 16];
                k.copy_from_slice(&raw_node_key[..16]);
                (k, None)
            };

            if let Some(at) = a_field {
                if let Ok(name) = decrypt_attributes(at, &attr_key) {
                    chosen = Some((name, file_key));
                    break;
                }
            }
            if fallback.is_none() {
                fallback = Some((h.to_string(), file_key));
            }
        }

        let Some((name, file_key)) = chosen.or(fallback) else {
            continue;
        };

        if node_type == 1 {
            if first_folder_id.is_none() {
                first_folder_id = Some(h.to_string());
            }
            if root_id.is_none() && (parent.is_empty() || !all_handles.contains(&parent)) {
                root_id = Some(h.to_string());
            }
        }

        parsed_nodes.insert(
            h.to_string(),
            MegaNode {
                id: h.to_string(),
                name,
                parent,
                node_type,
                size,
                file_key,
            },
        );
    }

    Ok(ParsedMegaFolder {
        root_id: root_id.or(first_folder_id),
        nodes: parsed_nodes,
    })
}

pub fn select_folder_files(
    folder: &ParsedMegaFolder,
    filter: Option<&MegaFolderFilter>,
) -> Result<(Option<String>, Vec<SelectedMegaFile>), PluginError> {
    let resolved_filter = match filter {
        Some(MegaFolderFilter::Node(nid)) => match folder.nodes.get(nid) {
            Some(node) if node.node_type == 0 => Some(MegaFolderFilter::File(nid.clone())),
            Some(node) if node.node_type == 1 => Some(MegaFolderFilter::Folder(nid.clone())),
            _ => {
                return Err(PluginError::NotFound(format!(
                    "Mega node '{nid}' not found in folder"
                )))
            }
        },
        Some(MegaFolderFilter::File(fid)) => Some(MegaFolderFilter::File(fid.clone())),
        Some(MegaFolderFilter::Folder(fid)) => Some(MegaFolderFilter::Folder(fid.clone())),
        None => None,
    };

    if let Some(MegaFolderFilter::File(fid)) = resolved_filter {
        let node = folder.nodes.get(&fid).ok_or_else(|| {
            PluginError::NotFound(format!("Mega file '{fid}' not found in folder"))
        })?;
        if node.node_type != 0 {
            return Err(PluginError::NotFound(format!(
                "Mega node '{fid}' is not a file"
            )));
        }
        let (aes_key, nonce) = node.file_key.ok_or_else(|| {
            PluginError::Crypto(format!("Missing decryption key for Mega file '{fid}'"))
        })?;
        return Ok((
            None,
            vec![SelectedMegaFile {
                node_id: node.id.clone(),
                name: node.name.clone(),
                relative_dir: None,
                size: node.size,
                aes_key,
                nonce,
            }],
        ));
    }

    let base_folder_id: Option<String> = match resolved_filter {
        Some(MegaFolderFilter::Folder(fid)) => {
            let node = folder.nodes.get(&fid).ok_or_else(|| {
                PluginError::NotFound(format!("Mega subfolder '{fid}' not found in folder"))
            })?;
            if node.node_type != 1 {
                return Err(PluginError::NotFound(format!(
                    "Mega node '{fid}' is not a folder"
                )));
            }
            Some(fid)
        }
        _ => folder.root_id.clone(),
    };

    let package_name = base_folder_id
        .as_ref()
        .and_then(|id| folder.nodes.get(id))
        .map(|n| n.name.clone());

    let mut files = Vec::new();
    for node in folder.nodes.values() {
        if node.node_type != 0 {
            continue;
        }
        let Some((aes_key, nonce)) = node.file_key else {
            continue;
        };

        let relative_dir = if let Some(ref base_id) = base_folder_id {
            if node.parent == *base_id {
                None
            } else {
                let mut chain = Vec::new();
                let mut cur_parent = node.parent.as_str();
                let mut matched = false;
                let mut visited = HashSet::new();

                for _ in 0..64 {
                    if cur_parent.is_empty() || !visited.insert(cur_parent) {
                        break;
                    }
                    if cur_parent == base_id {
                        matched = true;
                        break;
                    }
                    let Some(pnode) = folder.nodes.get(cur_parent) else {
                        break;
                    };
                    chain.push(sanitize_filename(&pnode.name));
                    cur_parent = pnode.parent.as_str();
                }

                if !matched {
                    continue;
                }
                if chain.is_empty() {
                    None
                } else {
                    chain.reverse();
                    let mut pb = PathBuf::new();
                    for seg in chain {
                        pb.push(seg);
                    }
                    Some(pb)
                }
            }
        } else {
            None
        };

        files.push(SelectedMegaFile {
            node_id: node.id.clone(),
            name: node.name.clone(),
            relative_dir,
            size: node.size,
            aes_key,
            nonce,
        });
    }

    if files.is_empty() {
        return Err(PluginError::NotFound(
            "No downloadable files found in Mega folder".into(),
        ));
    }

    files.sort_by(|a, b| {
        a.relative_dir
            .cmp(&b.relative_dir)
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.node_id.cmp(&b.node_id))
    });

    Ok((package_name, files))
}

fn map_mega_api_error(code: i64) -> PluginError {
    match code {
        -2 => PluginError::InvalidUrl("Invalid Mega arguments".into()),
        -3 => PluginError::RateLimited("Mega temporary error, retry later".into()),
        -9 => PluginError::NotFound("Mega file or folder not found".into()),
        -11 => PluginError::NotFound("Mega access denied".into()),
        -14 => PluginError::Crypto("Invalid Mega decryption key".into()),
        -16 => PluginError::NotFound("Mega user/file blocked or removed".into()),
        -17 => PluginError::RateLimited("Mega transfer quota exceeded".into()),
        -18 => PluginError::RateLimited("Mega resource temporarily unavailable".into()),
        other => PluginError::Other(format!("Mega API error code {other}")),
    }
}

async fn mega_rpc(
    ctx: &PluginContext,
    query: &[(&str, &str)],
    payload: Value,
) -> Result<Value, PluginError> {
    for attempt in 0..3u64 {
        let seq = REQ_SEQ.fetch_add(1, Ordering::Relaxed).to_string();
        let mut params: Vec<(&str, &str)> = Vec::with_capacity(query.len() + 1);
        params.push(("id", seq.as_str()));
        params.extend_from_slice(query);

        let resp = ctx
            .client
            .post(MEGA_API_URL)
            .query(&params)
            .json(&payload)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            if matches!(status.as_u16(), 429 | 509) {
                return Err(PluginError::RateLimited(format!("Mega API HTTP {status}")));
            }
            return Err(PluginError::Other(format!("Mega API HTTP {status}")));
        }

        let val: Value = resp.json().await?;
        if let Some(code) = val.as_i64() {
            if code == -3 && attempt < 2 {
                tokio::time::sleep(Duration::from_secs(attempt + 1)).await;
                continue;
            }
            return Err(map_mega_api_error(code));
        }
        if let Some(arr) = val.as_array() {
            if let Some(first) = arr.first() {
                if let Some(code) = first.as_i64() {
                    if code == -3 && attempt < 2 {
                        tokio::time::sleep(Duration::from_secs(attempt + 1)).await;
                        continue;
                    }
                    return Err(map_mega_api_error(code));
                }
                return Ok(first.clone());
            }
        }
        return Err(PluginError::Other(
            "Unexpected Mega API response shape".to_string(),
        ));
    }

    Err(PluginError::RateLimited(
        "Mega temporary error, retry later".into(),
    ))
}

#[async_trait]
impl SitePlugin for MegaPlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: "mega".to_string(),
            name: "Mega.nz".to_string(),
            version: "0.1.0".to_string(),
            description: "Downloads files and folders from Mega.nz with on-the-fly AES-128-CTR decryption and full resume support.".to_string(),
            domains: vec!["mega.nz".to_string(), "mega.co.nz".to_string()],
            default_max_connections: 4,
            supports_folders: true,
            supports_resume: true,
        }
    }

    fn settings_schema(&self) -> Vec<SettingOption> {
        Vec::new()
    }

    fn can_handle(&self, url: &str) -> bool {
        parse_mega_url(url).is_some()
    }

    fn is_folder_url(&self, url: &str) -> bool {
        matches!(
            parse_mega_url(url),
            Some(MegaTarget::Folder {
                filter: None | Some(MegaFolderFilter::Folder(_)) | Some(MegaFolderFilter::Node(_)),
                ..
            })
        )
    }

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError> {
        let target = parse_mega_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            MegaTarget::File { id, key } => {
                let raw_key = mega_b64_decode(&key)?;
                let (aes_key, _) = unfold_file_key(&raw_key)?;
                match mega_rpc(ctx, &[], json!([{ "a": "g", "p": id }])).await {
                    Ok(info) => {
                        let size = info.get("s").and_then(Value::as_u64);
                        let filename = info
                            .get("at")
                            .and_then(Value::as_str)
                            .and_then(|at| decrypt_attributes(at, &aes_key).ok());
                        Ok(LinkCheckResult {
                            status: LinkStatus::Online,
                            filename,
                            size,
                            message: None,
                        })
                    }
                    Err(PluginError::NotFound(msg)) => Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: Some(msg),
                    }),
                    Err(e) => Err(e),
                }
            }
            MegaTarget::Folder { id, key, filter } => {
                let folder = match self.get_or_fetch_folder(&id, &key, ctx).await {
                    Ok(f) => f,
                    Err(PluginError::NotFound(msg)) => {
                        return Ok(LinkCheckResult {
                            status: LinkStatus::Offline,
                            filename: None,
                            size: None,
                            message: Some(msg),
                        });
                    }
                    Err(e) => return Err(e),
                };

                match select_folder_files(&folder, filter.as_ref()) {
                    Ok((pkg_name, files)) => {
                        if matches!(filter, Some(MegaFolderFilter::File(_)))
                            || (files.len() == 1 && pkg_name.is_none())
                        {
                            let f = &files[0];
                            Ok(LinkCheckResult {
                                status: LinkStatus::Online,
                                filename: Some(f.name.clone()),
                                size: f.size,
                                message: None,
                            })
                        } else {
                            let total_size: u64 = files.iter().filter_map(|f| f.size).sum();
                            let label = pkg_name.unwrap_or_else(|| "Mega Folder".to_string());
                            Ok(LinkCheckResult {
                                status: LinkStatus::Online,
                                filename: Some(format!("{label} ({} files)", files.len())),
                                size: (total_size > 0).then_some(total_size),
                                message: None,
                            })
                        }
                    }
                    Err(PluginError::NotFound(msg)) => Ok(LinkCheckResult {
                        status: LinkStatus::Offline,
                        filename: None,
                        size: None,
                        message: Some(msg),
                    }),
                    Err(e) => Err(e),
                }
            }
        }
    }

    async fn crawl(&self, url: &str, ctx: &PluginContext) -> Result<CrawlResult, PluginError> {
        let target = parse_mega_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            MegaTarget::File { .. } => {
                let res = self.check_link(url, ctx).await?;
                Ok(CrawlResult {
                    package_name: None,
                    links: vec![CrawledLink {
                        url: url.to_string(),
                        filename: res.filename.unwrap_or_else(|| "mega_file.bin".to_string()),
                        relative_dir: None,
                        size: res.size,
                        status: res.status,
                        message: res.message,
                        checksum: None,
                    }],
                })
            }
            MegaTarget::Folder { id, key, filter } => {
                let folder = self.get_or_fetch_folder(&id, &key, ctx).await?;
                let (package_name, files) = select_folder_files(&folder, filter.as_ref())?;
                let links = files
                    .into_iter()
                    .map(|f| CrawledLink {
                        url: format!("https://mega.nz/folder/{id}#{key}/file/{}", f.node_id),
                        filename: f.name,
                        relative_dir: f.relative_dir,
                        size: f.size,
                        status: LinkStatus::Online,
                        message: None,
                        checksum: None,
                    })
                    .collect();
                Ok(CrawlResult {
                    package_name,
                    links,
                })
            }
        }
    }

    async fn resolve(
        &self,
        url: &str,
        _password: Option<&str>,
        ctx: &PluginContext,
    ) -> Result<ResolvedResult, PluginError> {
        let target = parse_mega_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            MegaTarget::File { id, key } => {
                let raw_key = mega_b64_decode(&key)?;
                let (aes_key, nonce) = unfold_file_key(&raw_key)?;
                let info =
                    mega_rpc(ctx, &[], json!([{ "a": "g", "g": 1, "ssl": 2, "p": id }])).await?;

                let download_url = info
                    .get("g")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        PluginError::Other("Mega response missing download URL 'g'".into())
                    })?
                    .to_string();
                let size = info.get("s").and_then(Value::as_u64);
                let filename = info
                    .get("at")
                    .and_then(Value::as_str)
                    .map(|at| decrypt_attributes(at, &aes_key))
                    .transpose()?
                    .unwrap_or_else(|| format!("{id}.bin"));

                Ok(ResolvedResult {
                    package_name: None,
                    files: vec![ResolvedFile {
                        original_url: url.to_string(),
                        download_url,
                        filename,
                        relative_dir: None,
                        size,
                        headers: Vec::new(),
                        cipher: StreamCipher::Aes128Ctr {
                            key: aes_key,
                            nonce,
                        },
                        checksum: None,
                        mirror_urls: Vec::new(),
                        supports_resume: true,
                    }],
                })
            }
            MegaTarget::Folder { id, key, filter } => {
                let folder = self.get_or_fetch_folder(&id, &key, ctx).await?;
                let (package_name, selected) = select_folder_files(&folder, filter.as_ref())?;

                let mut files = Vec::with_capacity(selected.len());
                for f in selected {
                    let dl_resp = mega_rpc(
                        ctx,
                        &[("n", &id)],
                        json!([{ "a": "g", "g": 1, "ssl": 2, "n": f.node_id }]),
                    )
                    .await?;
                    let Some(download_url) = dl_resp.get("g").and_then(Value::as_str) else {
                        continue;
                    };

                    files.push(ResolvedFile {
                        original_url: format!(
                            "https://mega.nz/folder/{id}#{key}/file/{}",
                            f.node_id
                        ),
                        download_url: download_url.to_string(),
                        filename: f.name,
                        relative_dir: f.relative_dir,
                        size: f.size,
                        headers: Vec::new(),
                        cipher: StreamCipher::Aes128Ctr {
                            key: f.aes_key,
                            nonce: f.nonce,
                        },
                        checksum: None,
                        mirror_urls: Vec::new(),
                        supports_resume: true,
                    });
                }

                if files.is_empty() {
                    return Err(PluginError::NotFound(
                        "No downloadable files found in Mega folder".into(),
                    ));
                }

                Ok(ResolvedResult {
                    package_name,
                    files,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::{BlockCipherEncrypt, BlockModeEncrypt, StreamCipher as AesStreamCipher};
    use ctr::Ctr64BE;

    fn encrypt_attr(name: &str, key: &[u8; 16]) -> String {
        let payload = format!(r#"MEGA{{"n":"{name}"}}"#);
        let padded_len = payload.len().div_ceil(16) * 16;
        let mut buf = vec![0u8; padded_len.max(16)];
        buf[..payload.len()].copy_from_slice(payload.as_bytes());
        let iv = [0u8; 16];
        let enc = cbc::Encryptor::<Aes128>::new(key.into(), &iv.into());
        let ct = enc
            .encrypt_padded::<NoPadding>(&mut buf, padded_len)
            .unwrap();
        MEGA_B64.encode(ct)
    }

    fn encrypt_node_key(plain: &[u8], master_key: &[u8; 16]) -> String {
        let mut buf = plain.to_vec();
        let cipher = Aes128::new(master_key.into());
        for chunk in buf.as_chunks_mut::<16>().0 {
            cipher.encrypt_block(chunk.into());
        }
        format!("owner:{}", MEGA_B64.encode(buf))
    }

    #[test]
    fn test_parse_mega_urls() {
        assert_eq!(
            parse_mega_url("https://mega.nz/file/abc123#keyXYZ"),
            Some(MegaTarget::File {
                id: "abc123".into(),
                key: "keyXYZ".into()
            })
        );
        assert_eq!(
            parse_mega_url("https://mega.nz/folder/fld1#fkey"),
            Some(MegaTarget::Folder {
                id: "fld1".into(),
                key: "fkey".into(),
                filter: None,
            })
        );
        assert_eq!(
            parse_mega_url("https://mega.nz/folder/fld1#fkey/file/sub9"),
            Some(MegaTarget::Folder {
                id: "fld1".into(),
                key: "fkey".into(),
                filter: Some(MegaFolderFilter::File("sub9".into())),
            })
        );
        assert_eq!(
            parse_mega_url(
                "https://mega.nz/folder/4WpGmJbJ#pcWqWjcybkCJbx2UXd0Xxw/folder/lLRXSRZR"
            ),
            Some(MegaTarget::Folder {
                id: "4WpGmJbJ".into(),
                key: "pcWqWjcybkCJbx2UXd0Xxw".into(),
                filter: Some(MegaFolderFilter::Folder("lLRXSRZR".into())),
            })
        );
        assert_eq!(
            parse_mega_url("https://mega.nz/#!legId!legKey"),
            Some(MegaTarget::File {
                id: "legId".into(),
                key: "legKey".into()
            })
        );
        assert_eq!(
            parse_mega_url("https://mega.co.nz/#F!fId!fKey"),
            Some(MegaTarget::Folder {
                id: "fId".into(),
                key: "fKey".into(),
                filter: None,
            })
        );
        assert_eq!(
            parse_mega_url("https://mega.nz/#F!fId!fKey?sub1"),
            Some(MegaTarget::Folder {
                id: "fId".into(),
                key: "fKey".into(),
                filter: Some(MegaFolderFilter::Node("sub1".into())),
            })
        );
        assert_eq!(parse_mega_url("https://example.com/file/123"), None);
    }

    #[test]
    fn test_mega_b64_decode_trailing_bits() {
        // 'B' in base64url is 0b000001; when it's a 16-byte + 1-char or non-zero trailing bit
        // example from Mega keys where trailing bits are non-zero:
        let decoded = mega_b64_decode("pcWqWjcybkCJbx2UXd0Xxw").unwrap();
        assert_eq!(decoded.len(), 16);
        let trailing = mega_b64_decode("AQI").unwrap();
        assert_eq!(trailing, vec![1, 2]);
    }

    #[test]
    fn test_unfold_and_decrypt_attributes() {
        let mut raw = [0u8; 32];
        for (i, b) in raw.iter_mut().enumerate() {
            *b = i as u8;
        }
        let (aes_key, nonce) = unfold_file_key(&raw).unwrap();
        assert_eq!(aes_key, [16u8; 16]);
        assert_eq!(nonce, [16, 17, 18, 19, 20, 21, 22, 23]);

        let at_b64 = encrypt_attr("hello.zip", &aes_key);
        let decoded_name = decrypt_attributes(&at_b64, &aes_key).unwrap();
        assert_eq!(decoded_name, "hello.zip");
    }

    #[test]
    fn test_parse_folder_nodes_and_select_filters() {
        let master_key = [0x42u8; 16];
        let root_folder_key = [0x10u8; 16];
        let sub_folder_key = [0x20u8; 16];
        let nested_folder_key = [0x30u8; 16];
        let file1_raw = [0x55u8; 32];
        let (file1_aes, _) = unfold_file_key(&file1_raw).unwrap();
        let file2_raw = [0x66u8; 32];
        let (file2_aes, _) = unfold_file_key(&file2_raw).unwrap();
        let file3_raw = [0x77u8; 32];
        let (file3_aes, _) = unfold_file_key(&file3_raw).unwrap();

        let nodes = vec![
            // Root folder has external parent "EXTERNAL_PARENT"
            json!({
                "h": "ROOT",
                "p": "EXTERNAL_PARENT",
                "t": 1,
                "a": encrypt_attr("RootShare", &root_folder_key),
                "k": format!("bad:AAAA/{}", encrypt_node_key(&root_folder_key, &master_key)),
            }),
            json!({
                "h": "SUB",
                "p": "ROOT",
                "t": 1,
                "a": encrypt_attr("TargetSub", &sub_folder_key),
                "k": encrypt_node_key(&sub_folder_key, &master_key),
            }),
            json!({
                "h": "NESTED",
                "p": "SUB",
                "t": 1,
                "a": encrypt_attr("Inner", &nested_folder_key),
                "k": encrypt_node_key(&nested_folder_key, &master_key),
            }),
            json!({
                "h": "F_ROOT",
                "p": "ROOT",
                "t": 0,
                "s": 100,
                "a": encrypt_attr("root.txt", &file1_aes),
                "k": encrypt_node_key(&file1_raw, &master_key),
            }),
            json!({
                "h": "F_SUB",
                "p": "SUB",
                "t": 0,
                "s": 200,
                "a": encrypt_attr("sub.bin", &file2_aes),
                "k": encrypt_node_key(&file2_raw, &master_key),
            }),
            json!({
                "h": "F_NESTED",
                "p": "NESTED",
                "t": 0,
                "s": 300,
                "a": encrypt_attr("deep.bin", &file3_aes),
                "k": encrypt_node_key(&file3_raw, &master_key),
            }),
        ];

        let parsed = parse_folder_nodes(&nodes, &master_key).unwrap();
        assert_eq!(parsed.root_id.as_deref(), Some("ROOT"));

        // 1. Whole share
        let (pkg_all, all_files) = select_folder_files(&parsed, None).unwrap();
        assert_eq!(pkg_all.as_deref(), Some("RootShare"));
        assert_eq!(all_files.len(), 3);

        // 2. Subfolder filter
        let (pkg_sub, sub_files) =
            select_folder_files(&parsed, Some(&MegaFolderFilter::Folder("SUB".into()))).unwrap();
        assert_eq!(pkg_sub.as_deref(), Some("TargetSub"));
        assert_eq!(sub_files.len(), 2);
        assert_eq!(sub_files[0].name, "sub.bin");
        assert_eq!(sub_files[0].relative_dir, None);
        assert_eq!(sub_files[1].name, "deep.bin");
        assert_eq!(sub_files[1].relative_dir, Some(PathBuf::from("Inner")));

        // 3. Single file filter
        let (pkg_file, one_file) =
            select_folder_files(&parsed, Some(&MegaFolderFilter::File("F_SUB".into()))).unwrap();
        assert_eq!(pkg_file, None);
        assert_eq!(one_file.len(), 1);
        assert_eq!(one_file[0].name, "sub.bin");
        assert_eq!(one_file[0].relative_dir, None);

        // 4. Missing subfolder
        let missing = select_folder_files(&parsed, Some(&MegaFolderFilter::Folder("NOPE".into())));
        assert!(matches!(missing, Err(PluginError::NotFound(_))));
    }

    #[tokio::test]
    #[ignore]
    async fn test_live_mega_subfolder_crawl_and_download() {
        let plugin = MegaPlugin::new();
        let ctx = PluginContext {
            client: reqwest::Client::new(),
            settings: Default::default(),
        };
        let url = "https://mega.nz/folder/4WpGmJbJ#pcWqWjcybkCJbx2UXd0Xxw/folder/lLRXSRZR";

        assert!(plugin.is_folder_url(url));
        let crawl = plugin.crawl(url, &ctx).await.expect("crawl failed");
        println!("Folder package: {:?}", crawl.package_name);
        for l in &crawl.links {
            println!("  - {} ({:?} bytes) -> {}", l.filename, l.size, l.url);
        }
        assert_eq!(crawl.links.len(), 15);
        assert!(crawl.links.iter().all(|l| l.size.unwrap_or(0) > 0));

        // Pick smallest file and resolve + download + decrypt it
        let smallest = crawl
            .links
            .iter()
            .min_by_key(|l| l.size.unwrap_or(u64::MAX))
            .unwrap();
        let resolved = plugin
            .resolve(&smallest.url, None, &ctx)
            .await
            .expect("resolve failed");
        assert_eq!(resolved.files.len(), 1);
        let rf = &resolved.files[0];
        assert!(rf.download_url.starts_with("https://"));

        let bytes = ctx
            .client
            .get(&rf.download_url)
            .send()
            .await
            .expect("download failed")
            .bytes()
            .await
            .expect("read bytes failed");
        let mut plain = bytes.to_vec();
        if let StreamCipher::Aes128Ctr { key, nonce } = rf.cipher {
            let mut iv = [0u8; 16];
            iv[..8].copy_from_slice(&nonce);
            let mut cipher = Ctr64BE::<Aes128>::new(&key.into(), &iv.into());
            cipher.apply_keystream(&mut plain);
        } else {
            panic!("Expected Aes128Ctr cipher");
        }
        assert_eq!(Some(plain.len() as u64), rf.size);
        println!(
            "Downloaded and decrypted '{}' ({} bytes) OK",
            rf.filename,
            plain.len()
        );
    }
}
