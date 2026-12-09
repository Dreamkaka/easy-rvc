//! Safe drag-and-drop and file-dialog importer for RVC voice models (`.pth`, `.index`, `.zip`, folders).
//! Preserves original model filenames verbatim (never translates model names).

use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;
use zip::ZipArchive;

#[derive(Debug, Default, Clone)]
pub struct ImportSummary {
    pub imported_pth: Vec<PathBuf>,
    pub imported_index: usize,
    pub skipped: usize,
}

impl ImportSummary {
    pub fn total_imported(&self) -> usize {
        self.imported_pth.len() + self.imported_index
    }
}

fn is_training_checkpoint(name_lower: &str) -> bool {
    name_lower.starts_with("g_")
        || name_lower.starts_with("d_")
        || name_lower.starts_with("f0g")
        || name_lower.starts_with("f0d")
}

fn is_model_ext(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("pth") {
        Some("pth")
    } else if ext.eq_ignore_ascii_case("index") {
        Some("index")
    } else {
        None
    }
}

fn sanitize_single_filename(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    let clean: String = trimmed
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

fn unique_destination_path(dst_dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dst_dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let ext = path.extension().and_then(|e| e.to_str());
    for n in 2..1000 {
        let name = match ext {
            Some(e) if !e.is_empty() => format!("{stem}_{n}.{e}"),
            _ => format!("{stem}_{n}"),
        };
        let next = dst_dir.join(name);
        if !next.exists() {
            return next;
        }
    }
    candidate
}

fn unique_directory_path(parent: &Path, folder_name: &str) -> PathBuf {
    let candidate = parent.join(folder_name);
    if !candidate.exists() {
        return candidate;
    }
    for n in 2..1000 {
        let next = parent.join(format!("{folder_name}_{n}"));
        if !next.exists() {
            return next;
        }
    }
    candidate
}

fn atomic_write_file<F>(dst: &Path, write_fn: F) -> io::Result<()>
where
    F: FnOnce(&mut File) -> io::Result<()>,
{
    let parent = dst.parent().unwrap_or(Path::new("."));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(
        ".easyrvc-import-{}-{stamp}.tmp",
        std::process::id()
    ));
    let mut file = File::create(&tmp)?;
    if let Err(err) = write_fn(&mut file).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    drop(file);
    if let Err(err) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

fn copy_model_file(src: &Path, dst_dir: &Path, summary: &mut ImportSummary) -> io::Result<()> {
    let Some(ext) = is_model_ext(src) else {
        summary.skipped += 1;
        return Ok(());
    };
    let Some(raw_name) = src.file_name().and_then(|n| n.to_str()) else {
        summary.skipped += 1;
        return Ok(());
    };
    if ext == "pth" && is_training_checkpoint(&raw_name.to_lowercase()) {
        summary.skipped += 1;
        return Ok(());
    }
    let Some(clean_name) = sanitize_single_filename(raw_name) else {
        summary.skipped += 1;
        return Ok(());
    };
    fs::create_dir_all(dst_dir)?;
    let direct_dst = dst_dir.join(&clean_name);
    // Avoid duplicating a file dropped from inside its own target folder.
    let same_file = fs::canonicalize(src)
        .ok()
        .zip(fs::canonicalize(&direct_dst).ok())
        .is_some_and(|(a, b)| a == b);
    let dst = if same_file {
        direct_dst
    } else {
        let unique = unique_destination_path(dst_dir, &clean_name);
        let mut reader = File::open(src)?;
        atomic_write_file(&unique, |out| {
            io::copy(&mut reader, out)?;
            Ok(())
        })?;
        unique
    };
    if ext == "pth" {
        summary.imported_pth.push(dst);
    } else {
        summary.imported_index += 1;
    }
    Ok(())
}

fn extract_zip_into_models_dir(
    zip_path: &Path,
    models_dir: &Path,
    summary: &mut ImportSummary,
) -> Result<(), String> {
    let file = File::open(zip_path)
        .map_err(|e| format!("Failed to open {}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Invalid ZIP archive {}: {e}", zip_path.display()))?;

    // Check how many valid model files exist inside this zip so we keep `.pth` + `.index`
    // cleanly grouped in `<models_dir>/<zip_stem>/` when multiple files are bundled together.
    let mut valid_indices: Vec<(usize, String, &'static str)> = Vec::new();
    for i in 0..archive.len() {
        let entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => {
                summary.skipped += 1;
                continue;
            }
        };
        if entry.is_dir() {
            continue;
        }
        let enclosed = match entry.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => {
                // Reject path traversal (`..` or absolute paths)
                summary.skipped += 1;
                continue;
            }
        };
        let is_macosx = enclosed.components().any(|c| match c {
            Component::Normal(os) => os.to_string_lossy().eq_ignore_ascii_case("__MACOSX"),
            _ => false,
        });
        if is_macosx {
            continue;
        }
        let Some(ext) = is_model_ext(&enclosed) else {
            continue;
        };
        let Some(raw_name) = enclosed.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if raw_name.starts_with("._") {
            continue;
        }
        if ext == "pth" && is_training_checkpoint(&raw_name.to_lowercase()) {
            summary.skipped += 1;
            continue;
        }
        let Some(clean_name) = sanitize_single_filename(raw_name) else {
            summary.skipped += 1;
            continue;
        };
        valid_indices.push((i, clean_name, ext));
    }

    if valid_indices.is_empty() {
        summary.skipped += 1;
        return Ok(());
    }

    let zip_stem = zip_path
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(sanitize_single_filename);
    let target_dir = if valid_indices.len() > 1 {
        match zip_stem {
            Some(folder) => unique_directory_path(models_dir, &folder),
            None => models_dir.to_path_buf(),
        }
    } else {
        models_dir.to_path_buf()
    };
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed to create target folder: {e}"))?;

    for (entry_idx, file_name, ext) in valid_indices {
        let mut entry = archive
            .by_index(entry_idx)
            .map_err(|e| format!("Failed to read zip entry: {e}"))?;
        let dst = unique_destination_path(&target_dir, &file_name);
        atomic_write_file(&dst, |out| {
            io::copy(&mut entry, out)?;
            Ok(())
        })
        .map_err(|e| format!("Failed to extract {}: {e}", dst.display()))?;
        if ext == "pth" {
            summary.imported_pth.push(dst);
        } else {
            summary.imported_index += 1;
        }
    }
    Ok(())
}

/// Imports dropped or selected `.pth`, `.index`, `.zip` archives, or folders into `models_dir`.
/// Original model filenames are always preserved untouched.
pub fn import_paths_into_models_dir(
    paths: &[PathBuf],
    models_dir: &Path,
) -> Result<ImportSummary, String> {
    fs::create_dir_all(models_dir)
        .map_err(|e| format!("Failed to prepare models directory: {e}"))?;
    let mut summary = ImportSummary::default();

    for path in paths {
        if path.is_dir() {
            let folder_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(sanitize_single_filename);
            let dst_sub = match folder_name {
                Some(name) => models_dir.join(name),
                None => models_dir.to_path_buf(),
            };
            for entry in WalkDir::new(path).max_depth(4).into_iter().flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                if p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
                {
                    extract_zip_into_models_dir(p, &dst_sub, &mut summary)?;
                } else if is_model_ext(p).is_some() {
                    copy_model_file(p, &dst_sub, &mut summary)
                        .map_err(|e| format!("Failed to copy {}: {e}", p.display()))?;
                }
            }
        } else if path.is_file() {
            let is_zip = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
            if is_zip {
                extract_zip_into_models_dir(path, models_dir, &mut summary)?;
            } else if is_model_ext(path).is_some() {
                copy_model_file(path, models_dir, &mut summary)
                    .map_err(|e| format!("Failed to copy {}: {e}", path.display()))?;
            } else {
                summary.skipped += 1;
            }
        } else {
            summary.skipped += 1;
        }
    }

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn imports_zip_with_pth_and_index_and_ignores_macosx_and_training_ckpts() {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("easy-rvc-import-test-{suffix}"));
        let models_dir = tmp.join("models");
        let zip_path = tmp.join("七七_v2.zip");
        fs::create_dir_all(&tmp).unwrap();

        {
            let file = File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            writer.start_file("七七.pth", opts).unwrap();
            writer.write_all(b"fake-pth").unwrap();
            writer.start_file("added_IVF256_七七.index", opts).unwrap();
            writer.write_all(b"fake-index").unwrap();
            writer.start_file("G_2333.pth", opts).unwrap();
            writer.write_all(b"training-ckpt").unwrap();
            writer.start_file("__MACOSX/._七七.pth", opts).unwrap();
            writer.write_all(b"macos-junk").unwrap();
            writer.finish().unwrap();
        }

        let summary = import_paths_into_models_dir(&[zip_path], &models_dir).unwrap();
        assert_eq!(summary.imported_pth.len(), 1);
        assert_eq!(summary.imported_index, 1);
        assert_eq!(
            summary.imported_pth[0].file_name().unwrap().to_str().unwrap(),
            "七七.pth"
        );
        assert!(models_dir.join("七七_v2").join("七七.pth").is_file());
        assert!(models_dir.join("七七_v2").join("added_IVF256_七七.index").is_file());
        assert!(!models_dir.join("七七_v2").join("G_2333.pth").exists());

        // Re-importing a same-named model must NEVER overwrite the existing file.
        let src_dup = tmp.join("七七.pth");
        fs::write(&src_dup, b"new-weights").unwrap();
        fs::write(models_dir.join("七七.pth"), b"old-weights").unwrap();
        let dup_summary = import_paths_into_models_dir(&[src_dup], &models_dir).unwrap();
        assert_eq!(dup_summary.imported_pth.len(), 1);
        assert_eq!(fs::read(models_dir.join("七七.pth")).unwrap(), b"old-weights");
        assert_eq!(fs::read(&dup_summary.imported_pth[0]).unwrap(), b"new-weights");
        assert_ne!(dup_summary.imported_pth[0], models_dir.join("七七.pth"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
