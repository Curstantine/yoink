use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use flate2::read::GzDecoder;
use model::{ExtractConfig, OverwriteMode};
use thiserror::Error;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    Tar,
    TarGz,
    Gz,
    SevenZ,
    Rar,
}

#[derive(Debug, Clone)]
pub struct ExtractOutcome {
    pub output_dir: PathBuf,
    pub extracted_files: usize,
}

#[derive(Debug, Error)]
pub enum ExtractError {
    #[error("Not a supported archive: {0}")]
    Unsupported(String),
    #[error("Unsafe archive entry path rejected: {0}")]
    UnsafePath(String),
    #[error("Archive password required or incorrect")]
    WrongPassword,
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("7z error: {0}")]
    SevenZ(String),
    #[error("External extractor failed: {0}")]
    External(String),
}

/// Detects whether `path` is the primary volume of a supported archive.
/// Secondary split volumes (`.part2.rar`, `.7z.002`, `.r00`, `.z01`) return `None`
/// so extraction only runs once when the primary volume is present.
pub fn detect_archive(path: &Path) -> Option<ArchiveKind> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();

    // Ignore secondary multi-part volumes
    if name.ends_with(".r00")
        || name.ends_with(".r01")
        || name.ends_with(".z01")
        || name.ends_with(".z02")
    {
        return None;
    }
    if let Some(idx) = name.rfind(".part") {
        let rest = &name[idx + 5..];
        if let Some(num_str) = rest.strip_suffix(".rar") {
            if let Ok(n) = num_str.parse::<u32>() {
                return (n == 1).then_some(ArchiveKind::Rar);
            }
        }
    }
    if let Some(idx) = name.rfind(".7z.") {
        let ext = &name[idx + 4..];
        if ext.len() == 3 && ext.chars().all(|c| c.is_ascii_digit()) {
            return (ext == "001").then_some(ArchiveKind::SevenZ);
        }
    }

    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some(ArchiveKind::TarGz)
    } else if name.ends_with(".zip") {
        Some(ArchiveKind::Zip)
    } else if name.ends_with(".tar") {
        Some(ArchiveKind::Tar)
    } else if name.ends_with(".gz") {
        Some(ArchiveKind::Gz)
    } else if name.ends_with(".7z") {
        Some(ArchiveKind::SevenZ)
    } else if name.ends_with(".rar") {
        Some(ArchiveKind::Rar)
    } else {
        None
    }
}

pub fn validate_safe_rel_path(rel: &Path) -> Result<PathBuf, ExtractError> {
    let mut clean = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ExtractError::UnsafePath(rel.display().to_string()));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(ExtractError::UnsafePath(rel.display().to_string()));
    }
    Ok(clean)
}

fn resolve_extract_target(dest: &Path, mode: OverwriteMode) -> Option<PathBuf> {
    if !dest.exists() {
        return Some(dest.to_path_buf());
    }
    match mode {
        OverwriteMode::Overwrite => Some(dest.to_path_buf()),
        OverwriteMode::SkipExisting => None,
        OverwriteMode::Rename => {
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

fn archive_stem(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "extracted".to_string());
    let lower = name.to_ascii_lowercase();
    for suffix in [
        ".tar.gz",
        ".tgz",
        ".part1.rar",
        ".7z.001",
        ".zip",
        ".tar",
        ".7z",
        ".rar",
        ".gz",
    ] {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "extracted".to_string())
}

pub fn extract_archive<F>(
    archive_path: &Path,
    item_password: Option<&str>,
    package_password: Option<&str>,
    config: &ExtractConfig,
    mut on_progress: F,
) -> Result<ExtractOutcome, ExtractError>
where
    F: FnMut(f32, &str),
{
    let kind = detect_archive(archive_path)
        .ok_or_else(|| ExtractError::Unsupported(archive_path.display().to_string()))?;

    let base_dir = config.custom_extract_dir.clone().unwrap_or_else(|| {
        archive_path
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf()
    });
    let output_dir = if config.create_subfolder {
        base_dir.join(archive_stem(archive_path))
    } else {
        base_dir
    };
    fs::create_dir_all(&output_dir)?;

    let mut passwords: Vec<String> = Vec::new();
    for p in [item_password, package_password].into_iter().flatten() {
        let trimmed = p.trim();
        if !trimmed.is_empty() && !passwords.contains(&trimmed.to_string()) {
            passwords.push(trimmed.to_string());
        }
    }
    for p in &config.password_list {
        let trimmed = p.trim();
        if !trimmed.is_empty() && !passwords.contains(&trimmed.to_string()) {
            passwords.push(trimmed.to_string());
        }
    }
    passwords.push(String::new());

    let extracted_files = match kind {
        ArchiveKind::Zip => extract_zip(
            archive_path,
            &output_dir,
            config.overwrite_mode,
            &passwords,
            &mut on_progress,
        )?,
        ArchiveKind::Tar => extract_tar(
            File::open(archive_path)?,
            &output_dir,
            config.overwrite_mode,
            &mut on_progress,
        )?,
        ArchiveKind::TarGz => {
            let gz = GzDecoder::new(File::open(archive_path)?);
            extract_tar(gz, &output_dir, config.overwrite_mode, &mut on_progress)?
        }
        ArchiveKind::Gz => extract_single_gz(
            archive_path,
            &output_dir,
            config.overwrite_mode,
            &mut on_progress,
        )?,
        ArchiveKind::SevenZ => extract_7z(archive_path, &output_dir, &passwords, &mut on_progress)?,
        ArchiveKind::Rar => extract_with_external_cli(archive_path, &output_dir, &passwords)?,
    };

    if config.delete_archives_after_extract {
        delete_archive_and_volumes(archive_path);
    }

    info!(
        "Extracted {} file(s) from {:?} into {:?}",
        extracted_files, archive_path, output_dir
    );

    Ok(ExtractOutcome {
        output_dir,
        extracted_files,
    })
}

fn extract_zip<F: FnMut(f32, &str)>(
    archive_path: &Path,
    output_dir: &Path,
    overwrite_mode: OverwriteMode,
    passwords: &[String],
    on_progress: &mut F,
) -> Result<usize, ExtractError> {
    let file = File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let total = archive.len().max(1);
    let mut count = 0usize;

    for i in 0..archive.len() {
        let needs_decrypt = match archive.by_index(i) {
            Ok(mut entry) => {
                let name = entry.name()?.into_owned();
                let rel = validate_safe_rel_path(Path::new(&name))?;
                let dest = output_dir.join(&rel);
                if entry.is_dir() {
                    fs::create_dir_all(&dest)?;
                } else if let Some(target) = resolve_extract_target(&dest, overwrite_mode) {
                    if let Some(p) = target.parent() {
                        fs::create_dir_all(p)?;
                    }
                    let mut out = File::create(&target)?;
                    io::copy(&mut entry, &mut out)?;
                    count += 1;
                }
                on_progress((i + 1) as f32 / total as f32, &name);
                false
            }
            Err(zip::result::ZipError::UnsupportedArchive(_)) => true,
            Err(e) => return Err(ExtractError::Zip(e)),
        };

        if needs_decrypt {
            let mut decrypted_ok = false;
            for pw in passwords {
                if pw.is_empty() {
                    continue;
                }
                let file2 = File::open(archive_path)?;
                let mut arch2 = zip::ZipArchive::new(file2)?;
                let res = arch2.by_index_decrypt(i, pw.as_bytes());
                if let Ok(mut f) = res {
                    let raw_name = f.name()?.into_owned();
                    let is_dir = f.is_dir();
                    let rel = validate_safe_rel_path(Path::new(&raw_name))?;
                    let dest = output_dir.join(&rel);
                    if is_dir {
                        fs::create_dir_all(&dest)?;
                    } else if let Some(target) = resolve_extract_target(&dest, overwrite_mode) {
                        if let Some(p) = target.parent() {
                            fs::create_dir_all(p)?;
                        }
                        let mut out = File::create(&target)?;
                        io::copy(&mut f, &mut out)?;
                        count += 1;
                    }
                    on_progress((i + 1) as f32 / total as f32, &raw_name);
                    decrypted_ok = true;
                    break;
                }
            }
            if !decrypted_ok {
                return extract_with_external_cli(archive_path, output_dir, passwords);
            }
        }
    }

    Ok(count)
}

fn extract_tar<R: io::Read, F: FnMut(f32, &str)>(
    reader: R,
    output_dir: &Path,
    overwrite_mode: OverwriteMode,
    on_progress: &mut F,
) -> Result<usize, ExtractError> {
    let mut archive = tar::Archive::new(reader);
    let mut count = 0usize;
    for entry_res in archive.entries()? {
        let mut entry = entry_res?;
        let raw_path = entry.path()?.into_owned();
        let rel = validate_safe_rel_path(&raw_path)?;
        let dest = output_dir.join(&rel);
        let name = rel.to_string_lossy().into_owned();
        if entry.header().entry_type().is_dir() {
            fs::create_dir_all(&dest)?;
        } else if entry.header().entry_type().is_file() {
            if let Some(target) = resolve_extract_target(&dest, overwrite_mode) {
                if let Some(p) = target.parent() {
                    fs::create_dir_all(p)?;
                }
                let mut out = File::create(&target)?;
                io::copy(&mut entry, &mut out)?;
                count += 1;
            }
        }
        on_progress(0.5, &name);
    }
    on_progress(1.0, "Done");
    Ok(count)
}

fn extract_single_gz<F: FnMut(f32, &str)>(
    archive_path: &Path,
    output_dir: &Path,
    overwrite_mode: OverwriteMode,
    on_progress: &mut F,
) -> Result<usize, ExtractError> {
    let out_name = archive_stem(archive_path);
    let dest = output_dir.join(&out_name);
    let Some(target) = resolve_extract_target(&dest, overwrite_mode) else {
        return Ok(0);
    };
    let mut decoder = GzDecoder::new(File::open(archive_path)?);
    let mut out = File::create(&target)?;
    io::copy(&mut decoder, &mut out)?;
    on_progress(1.0, &out_name);
    Ok(1)
}

fn extract_7z<F: FnMut(f32, &str)>(
    archive_path: &Path,
    output_dir: &Path,
    passwords: &[String],
    on_progress: &mut F,
) -> Result<usize, ExtractError> {
    on_progress(0.1, "Extracting 7z archive...");
    let mut last_err = None;
    for pw in passwords {
        let res = if pw.is_empty() {
            sevenz_rust::decompress_file(archive_path, output_dir)
        } else {
            sevenz_rust::decompress_file_with_password(
                archive_path,
                output_dir,
                sevenz_rust::Password::from(pw.as_str()),
            )
        };
        match res {
            Ok(()) => {
                let count = count_files_in_dir(output_dir);
                on_progress(1.0, "Done");
                return Ok(count);
            }
            Err(e) => last_err = Some(e.to_string()),
        }
    }
    // Fallback to external 7z if available (e.g., for multi-part .7z.001)
    if let Ok(c) = extract_with_external_cli(archive_path, output_dir, passwords) {
        return Ok(c);
    }
    Err(ExtractError::SevenZ(
        last_err.unwrap_or_else(|| "7z extraction failed".into()),
    ))
}

fn extract_with_external_cli(
    archive_path: &Path,
    output_dir: &Path,
    passwords: &[String],
) -> Result<usize, ExtractError> {
    let tools = ["7z", "7za", "unrar"];
    for pw in passwords {
        for tool in &tools {
            let mut cmd = Command::new(tool);
            if *tool == "unrar" {
                cmd.arg("x").arg("-y");
                if !pw.is_empty() {
                    cmd.arg(format!("-p{pw}"));
                } else {
                    cmd.arg("-p-");
                }
                cmd.arg(archive_path).arg(output_dir);
            } else {
                cmd.arg("x").arg("-y");
                if !pw.is_empty() {
                    cmd.arg(format!("-p{pw}"));
                } else {
                    cmd.arg("-p");
                }
                cmd.arg(format!("-o{}", output_dir.display()))
                    .arg(archive_path);
            }

            if let Ok(output) = cmd.output() {
                if output.status.success() {
                    return Ok(count_files_in_dir(output_dir));
                }
            }
        }
    }

    Err(ExtractError::External(
        "No compatible external extractor (7z / unrar) succeeded or archive password is wrong"
            .to_string(),
    ))
}

fn count_files_in_dir(dir: &Path) -> usize {
    let mut count = 0;
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                count += count_files_in_dir(&p);
            } else {
                count += 1;
            }
        }
    }
    count
}

fn delete_archive_and_volumes(archive_path: &Path) {
    let _ = fs::remove_file(archive_path);
    let Some(parent) = archive_path.parent() else {
        return;
    };
    let stem = archive_stem(archive_path);
    let mut removed = HashSet::new();
    removed.insert(archive_path.to_path_buf());
    if let Ok(rd) = fs::read_dir(parent) {
        for entry in rd.flatten() {
            let p = entry.path();
            if removed.contains(&p) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let stem_lower = stem.to_ascii_lowercase();
            if name.starts_with(&stem_lower)
                && (name.contains(".part")
                    || name.ends_with(".r00")
                    || name.ends_with(".r01")
                    || name.ends_with(".z01")
                    || name.contains(".7z."))
            {
                if let Err(e) = fs::remove_file(&p) {
                    warn!("Failed to delete volume {:?}: {e}", p);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn test_detect_archive_and_split_volumes() {
        assert_eq!(
            detect_archive(Path::new("game.part1.rar")),
            Some(ArchiveKind::Rar)
        );
        assert_eq!(detect_archive(Path::new("game.part2.rar")), None);
        assert_eq!(
            detect_archive(Path::new("data.7z.001")),
            Some(ArchiveKind::SevenZ)
        );
        assert_eq!(detect_archive(Path::new("data.7z.002")), None);
        assert_eq!(
            detect_archive(Path::new("pkg.tar.gz")),
            Some(ArchiveKind::TarGz)
        );
    }

    #[test]
    fn test_zip_slip_rejected() {
        assert!(validate_safe_rel_path(Path::new("../evil.txt")).is_err());
        assert!(validate_safe_rel_path(Path::new("/etc/passwd")).is_err());
        assert_eq!(
            validate_safe_rel_path(Path::new("sub/ok.txt")).unwrap(),
            PathBuf::from("sub/ok.txt")
        );
    }

    #[test]
    fn test_extract_zip_real() {
        let tmp = std::env::temp_dir().join(format!("yoink_ext_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let zip_path = tmp.join("sample.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("hello/world.txt", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"yoink extracted!").unwrap();
            zw.finish().unwrap();
        }

        let cfg = ExtractConfig::default();
        let outcome = extract_archive(&zip_path, None, None, &cfg, |_, _| {}).unwrap();
        assert_eq!(outcome.extracted_files, 1);
        let content = fs::read_to_string(outcome.output_dir.join("hello/world.txt")).unwrap();
        assert_eq!(content, "yoink extracted!");

        let _ = fs::remove_dir_all(&tmp);
    }
}
