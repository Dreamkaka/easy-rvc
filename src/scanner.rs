use std::collections::HashMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceModel {
    pub display_name: String,
    pub pth_path: PathBuf,
    pub index_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundClip {
    pub display_name: String,
    pub group: String,
    pub path: PathBuf,
}

fn is_training_checkpoint(file_name_lower: &str) -> bool {
    file_name_lower.starts_with("g_")
        || file_name_lower.starts_with("d_")
        || file_name_lower.starts_with("f0g")
        || file_name_lower.starts_with("f0d")
}

fn list_index_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("index"))
                    .unwrap_or(false)
        })
        .collect()
}

fn pick_best_index(indexes: &[PathBuf], stem_lower: &str, require_name_match: bool) -> Option<PathBuf> {
    let mut scored: Vec<(u8, &PathBuf)> = indexes
        .iter()
        .filter_map(|p| {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_lowercase();
            let idx_stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            let exact = idx_stem == stem_lower;
            let has_stem = name.contains(stem_lower);
            let has_added = name.starts_with("added_");

            if require_name_match && !exact && !has_stem {
                return None;
            }
            let rank = match (exact, has_added, has_stem) {
                (true, _, _) => 0,
                (false, true, true) => 1,
                (false, false, true) => 2,
                (false, true, false) => 3,
                (false, false, false) => 4,
            };
            Some((rank, p))
        })
        .collect();

    scored.sort_by_key(|(rank, _)| *rank);
    scored.into_iter().next().map(|(_, p)| p.clone())
}

/// Recursively scans `root` (including multi-level subdirectories) for RVC `.pth` models.
/// - Single model per folder: automatically pairs any sibling `.index` (preferring `added_*.index`).
/// - Multiple `.pth` files in the same folder: strictly matches by model name to prevent cross-pairing.
/// - Also supports legacy `weights/` + `indices/` split layout if present.
pub fn scan_models(root: &Path) -> Vec<VoiceModel> {
    if !root.exists() {
        return Vec::new();
    }

    let mut pth_files: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(true)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_pth = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("pth"))
            .unwrap_or(false);
        if !is_pth {
            continue;
        }
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if is_training_checkpoint(&file_name.to_lowercase()) {
            continue;
        }
        pth_files.push(path.to_path_buf());
    }

    // Count how many .pth models live in each directory to avoid cross-pairing in flat folders
    let mut dir_counts: HashMap<PathBuf, usize> = HashMap::new();
    for p in &pth_files {
        if let Some(parent) = p.parent() {
            *dir_counts.entry(parent.to_path_buf()).or_insert(0) += 1;
        }
    }

    // Optional legacy `indices/` directory support
    let legacy_indices_dir = root.join("indices");
    let legacy_indexes = if legacy_indices_dir.is_dir() {
        list_index_files(&legacy_indices_dir)
    } else {
        Vec::new()
    };

    let mut models = Vec::with_capacity(pth_files.len());
    for path in pth_files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("model");
        let stem_lower = stem.to_lowercase();

        let rel = path.strip_prefix(root).unwrap_or(&path);
        let parent_rel = rel.parent().and_then(|p| p.to_str()).unwrap_or("");
        let display_name = if parent_rel.is_empty() || parent_rel.eq_ignore_ascii_case("weights") {
            stem.to_string()
        } else {
            format!("{} / {}", parent_rel.replace('\\', " / "), stem)
        };

        let index_path = path.parent().and_then(|dir| {
            let sibling_indexes = list_index_files(dir);
            let multi_in_dir = dir_counts.get(dir).copied().unwrap_or(1) > 1;
            pick_best_index(&sibling_indexes, &stem_lower, multi_in_dir)
                .or_else(|| pick_best_index(&legacy_indexes, &stem_lower, true))
        });

        models.push(VoiceModel {
            display_name,
            pth_path: path,
            index_path,
        });
    }

    models.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    models
}

/// Recursively scans `root` for Soundpad audio files (WAV/MP3/FLAC/OGG/M4A).
pub fn scan_sounds(root: &Path) -> Vec<SoundClip> {
    if !root.exists() {
        return Vec::new();
    }

    let exts = ["wav", "mp3", "flac", "ogg", "m4a"];
    let mut clips = Vec::new();

    for entry in WalkDir::new(root)
        .follow_links(true)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ok_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
            .unwrap_or(false);
        if !ok_ext {
            continue;
        }

        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("audio")
            .to_string();

        let rel = path.strip_prefix(root).unwrap_or(path);
        let group = rel
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("")
            .replace('\\', " / ");

        clips.push(SoundClip {
            display_name: stem,
            group,
            path: path.to_path_buf(),
        });
    }

    clips.sort_by(|a, b| {
        a.group
            .to_lowercase()
            .cmp(&b.group.to_lowercase())
            .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
    clips
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scans_nested_models_skips_checkpoints_and_pairs_index() {
        let base = std::env::temp_dir().join(format!("easy_rvc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let nested = base.join("anime").join("hutao");
        fs::create_dir_all(&nested).unwrap();

        fs::write(nested.join("hutao_v2.pth"), b"dummy").unwrap();
        fs::write(nested.join("added_IVF256_hutao.index"), b"idx").unwrap();
        fs::write(nested.join("G_23333.pth"), b"ckpt").unwrap();
        fs::write(nested.join("D_23333.pth"), b"ckpt").unwrap();

        let models = scan_models(&base);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].display_name, "anime / hutao / hutao_v2");
        assert!(models[0].index_path.is_some());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn flat_folder_does_not_cross_pair_unrelated_index() {
        let base = std::env::temp_dir().join(format!("easy_rvc_flat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        fs::write(base.join("dingzhen.pth"), b"a").unwrap();
        fs::write(base.join("manbo.pth"), b"b").unwrap();
        fs::write(base.join("manbo.index"), b"idx_b").unwrap();

        let models = scan_models(&base);
        assert_eq!(models.len(), 2);
        let dz = models.iter().find(|m| m.display_name == "dingzhen").unwrap();
        let mb = models.iter().find(|m| m.display_name == "manbo").unwrap();
        assert!(dz.index_path.is_none());
        assert!(mb.index_path.is_some());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn scans_nested_soundpad_clips() {
        let base = std::env::temp_dir().join(format!("easy_rvc_sfx_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let sub = base.join("meme");
        fs::create_dir_all(&sub).unwrap();

        fs::write(sub.join("bruh.mp3"), b"mp3").unwrap();
        fs::write(sub.join("notes.txt"), b"ignore").unwrap();

        let clips = scan_sounds(&base);
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].display_name, "bruh");
        assert_eq!(clips[0].group, "meme");

        let _ = fs::remove_dir_all(&base);
    }
}
