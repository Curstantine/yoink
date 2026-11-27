use std::collections::HashMap;

use aes::cipher::{block_padding::NoPadding, BlockDecrypt, BlockDecryptMut, KeyInit, KeyIvInit};
use aes::Aes128;
use async_trait::async_trait;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use model::{sanitize_filename, LinkStatus, StreamCipher};
use regex::Regex;
use serde_json::{json, Value};
use yoink_plugin_sdk::{
    LinkCheckResult, PluginContext, PluginError, PluginMeta, ResolvedFile, ResolvedResult,
    SettingOption, SitePlugin,
};

const MEGA_API_URL: &str = "https://g.api.mega.co.nz/cs";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MegaTarget {
    File {
        id: String,
        key: String,
    },
    Folder {
        id: String,
        key: String,
        sub_file_id: Option<String>,
    },
}

pub struct MegaPlugin;

impl Default for MegaPlugin {
    fn default() -> Self {
        Self
    }
}

pub fn parse_mega_url(url: &str) -> Option<MegaTarget> {
    // Modern: https://mega.nz/file/<id>#<key>
    let re_file =
        Regex::new(r"(?i)^https?://(?:www\.)?mega(?:\.co)?\.nz/file/([A-Za-z0-9_-]+)#([A-Za-z0-9_-]+)")
            .ok()?;
    if let Some(caps) = re_file.captures(url) {
        return Some(MegaTarget::File {
            id: caps[1].to_string(),
            key: caps[2].to_string(),
        });
    }

    // Modern folder with optional /file/<sub_id>:
    // https://mega.nz/folder/<id>#<key> or https://mega.nz/folder/<id>#<key>/file/<sub_id>
    let re_folder = Regex::new(
        r"(?i)^https?://(?:www\.)?mega(?:\.co)?\.nz/folder/([A-Za-z0-9_-]+)#([A-Za-z0-9_-]+)(?:/file/([A-Za-z0-9_-]+))?",
    )
    .ok()?;
    if let Some(caps) = re_folder.captures(url) {
        return Some(MegaTarget::Folder {
            id: caps[1].to_string(),
            key: caps[2].to_string(),
            sub_file_id: caps.get(3).map(|m| m.as_str().to_string()),
        });
    }

    // Legacy file: https://mega.nz/#!<id>!<key>
    let re_legacy_file =
        Regex::new(r"(?i)^https?://(?:www\.)?mega(?:\.co)?\.nz/#!([A-Za-z0-9_-]+)!([A-Za-z0-9_-]+)")
            .ok()?;
    if let Some(caps) = re_legacy_file.captures(url) {
        return Some(MegaTarget::File {
            id: caps[1].to_string(),
            key: caps[2].to_string(),
        });
    }

    // Legacy folder: https://mega.nz/#F!<id>!<key>
    let re_legacy_folder =
        Regex::new(r"(?i)^https?://(?:www\.)?mega(?:\.co)?\.nz/#F!([A-Za-z0-9_-]+)!([A-Za-z0-9_-]+)")
            .ok()?;
    if let Some(caps) = re_legacy_folder.captures(url) {
        return Some(MegaTarget::Folder {
            id: caps[1].to_string(),
            key: caps[2].to_string(),
            sub_file_id: None,
        });
    }

    None
}

pub fn mega_b64_decode(input: &str) -> Result<Vec<u8>, PluginError> {
    let cleaned = input.trim().trim_end_matches('=');
    URL_SAFE_NO_PAD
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
    if data.len() % 16 != 0 {
        return Err(PluginError::Crypto(
            "Mega node key length is not a multiple of 16".to_string(),
        ));
    }
    let cipher = Aes128::new(key.into());
    for chunk in data.chunks_exact_mut(16) {
        let block = aes::cipher::generic_array::GenericArray::from_mut_slice(chunk);
        cipher.decrypt_block(block);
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
        .decrypt_padded_mut::<NoPadding>(&mut encrypted)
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

fn map_mega_api_error(code: i64) -> PluginError {
    match code {
        -2 => PluginError::InvalidUrl("Invalid Mega arguments".into()),
        -3 => PluginError::RateLimited("Mega temporary error, retry later".into()),
        -9 => PluginError::NotFound("Mega file or folder not found".into()),
        -11 => PluginError::NotFound("Mega access denied".into()),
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
    let resp = ctx
        .client
        .post(MEGA_API_URL)
        .query(query)
        .json(&payload)
        .send()
        .await?;
    let val: Value = resp.json().await?;
    if let Some(code) = val.as_i64() {
        return Err(map_mega_api_error(code));
    }
    if let Some(arr) = val.as_array() {
        if let Some(first) = arr.first() {
            if let Some(code) = first.as_i64() {
                return Err(map_mega_api_error(code));
            }
            return Ok(first.clone());
        }
    }
    Err(PluginError::Other(
        "Unexpected Mega API response shape".to_string(),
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

    async fn check_link(
        &self,
        url: &str,
        ctx: &PluginContext,
    ) -> Result<LinkCheckResult, PluginError> {
        let target =
            parse_mega_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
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
            MegaTarget::Folder { id, .. } => {
                match mega_rpc(ctx, &[("n", &id)], json!([{ "a": "f", "c": 1, "r": 1 }])).await {
                    Ok(res) => {
                        let count = res
                            .get("f")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter(|n| n.get("t").and_then(Value::as_i64) == Some(0))
                                    .count()
                            })
                            .unwrap_or(0);
                        Ok(LinkCheckResult {
                            status: LinkStatus::Online,
                            filename: Some(format!("Mega Folder ({count} files)")),
                            size: None,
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
        }
    }

    async fn resolve(
        &self,
        url: &str,
        _password: Option<&str>,
        ctx: &PluginContext,
    ) -> Result<ResolvedResult, PluginError> {
        let target =
            parse_mega_url(url).ok_or_else(|| PluginError::InvalidUrl(url.to_string()))?;
        match target {
            MegaTarget::File { id, key } => {
                let raw_key = mega_b64_decode(&key)?;
                let (aes_key, nonce) = unfold_file_key(&raw_key)?;
                let info = mega_rpc(ctx, &[], json!([{ "a": "g", "g": 1, "p": id }])).await?;

                let download_url = info
                    .get("g")
                    .and_then(Value::as_str)
                    .ok_or_else(|| PluginError::Other("Mega response missing download URL 'g'".into()))?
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
            MegaTarget::Folder {
                id,
                key,
                sub_file_id,
            } => {
                let master_vec = mega_b64_decode(&key)?;
                if master_vec.len() < 16 {
                    return Err(PluginError::Crypto("Mega folder key too short".into()));
                }
                let mut master_key = [0u8; 16];
                master_key.copy_from_slice(&master_vec[..16]);

                let folder_resp =
                    mega_rpc(ctx, &[("n", &id)], json!([{ "a": "f", "c": 1, "r": 1 }])).await?;
                let nodes = folder_resp
                    .get("f")
                    .and_then(Value::as_array)
                    .ok_or_else(|| PluginError::Other("Mega folder missing node list 'f'".into()))?;

                struct NodeInfo {
                    name: String,
                    _parent: String,
                    node_type: i64,
                    size: Option<u64>,
                    file_key: Option<([u8; 16], [u8; 8])>,
                }

                let mut parsed_nodes: HashMap<String, NodeInfo> = HashMap::new();
                let mut root_name: Option<String> = None;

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

                    // Format: <owner>:<b64_key>[/...]
                    let encrypted_key_b64 = k_field
                        .split('/')
                        .next()
                        .and_then(|part| part.split(':').nth(1))
                        .unwrap_or("");
                    let Ok(mut raw_node_key) = mega_b64_decode(encrypted_key_b64) else {
                        continue;
                    };
                    if decrypt_ecb_blocks(&master_key, &mut raw_node_key).is_err() {
                        continue;
                    }

                    let (attr_key, file_key) = if node_type == 0 && raw_node_key.len() >= 32 {
                        let (aes_key, nonce) = unfold_file_key(&raw_node_key)?;
                        (aes_key, Some((aes_key, nonce)))
                    } else if raw_node_key.len() >= 16 {
                        let mut k = [0u8; 16];
                        k.copy_from_slice(&raw_node_key[..16]);
                        (k, None)
                    } else {
                        continue;
                    };

                    let name = node
                        .get("a")
                        .and_then(Value::as_str)
                        .and_then(|at| decrypt_attributes(at, &attr_key).ok())
                        .unwrap_or_else(|| h.to_string());

                    if node_type == 1 && root_name.is_none() && parent.is_empty() {
                        root_name = Some(name.clone());
                    }

                    parsed_nodes.insert(
                        h.to_string(),
                        NodeInfo {
                            name,
                            _parent: parent,
                            node_type,
                            size,
                            file_key,
                        },
                    );
                }

                let mut files = Vec::new();
                for (node_id, info) in &parsed_nodes {
                    if info.node_type != 0 {
                        continue;
                    }
                    if let Some(ref only_id) = sub_file_id {
                        if node_id != only_id {
                            continue;
                        }
                    }
                    let Some((aes_key, nonce)) = info.file_key else {
                        continue;
                    };

                    let dl_resp =
                        mega_rpc(ctx, &[("n", &id)], json!([{ "a": "g", "g": 1, "n": node_id }]))
                            .await?;
                    let Some(download_url) = dl_resp.get("g").and_then(Value::as_str) else {
                        continue;
                    };

                    files.push(ResolvedFile {
                        original_url: format!("https://mega.nz/folder/{id}#{key}/file/{node_id}"),
                        download_url: download_url.to_string(),
                        filename: info.name.clone(),
                        size: info.size,
                        headers: Vec::new(),
                        cipher: StreamCipher::Aes128Ctr {
                            key: aes_key,
                            nonce,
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
                    package_name: root_name,
                    files,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::BlockEncryptMut;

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
            parse_mega_url("https://mega.nz/folder/fld1#fkey/file/sub9"),
            Some(MegaTarget::Folder {
                id: "fld1".into(),
                key: "fkey".into(),
                sub_file_id: Some("sub9".into())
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
                sub_file_id: None
            })
        );
        assert_eq!(parse_mega_url("https://example.com/file/123"), None);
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

        // Encrypt a test MEGA{"n":"hello.zip"} attribute block with AES-128-CBC zero IV
        let mut buf = [0u8; 32];
        let payload = br#"MEGA{"n":"hello.zip"}"#;
        buf[..payload.len()].copy_from_slice(payload);
        let iv = [0u8; 16];
        let enc = cbc::Encryptor::<Aes128>::new(&aes_key.into(), &iv.into());
        let ct = enc.encrypt_padded_mut::<NoPadding>(&mut buf, 32).unwrap();
        let at_b64 = URL_SAFE_NO_PAD.encode(ct);

        let decoded_name = decrypt_attributes(&at_b64, &aes_key).unwrap();
        assert_eq!(decoded_name, "hello.zip");
    }
}
