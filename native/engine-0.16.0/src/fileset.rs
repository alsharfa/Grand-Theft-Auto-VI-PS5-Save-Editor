//! Discover the supported loose story/profile payloads in a user-selected folder.
pub use crate::archive::export_loose_directory;
use std::fs;
use std::path::{Path, PathBuf};

const SAVE_FILES: [(&str, &str); 4] = [
    ("sdimg_SAVEDATASARC0000", "SARC0000"),
    ("sdimg_sce_sdmemory", "memory.dat"),
    ("sdimg_SAVEDATAPlayer", "Player"),
    ("sdimg_SAVEDATASettingsProfileSettings", "SettingsProfileSettings"),
];

// Downloads are often saved as "memory(4).dat" or "memory (4).dat".
fn original_stem(mut stem: &str) -> &str {
    loop {
        if let Some(base) = stem.strip_suffix("_bank_edited").or_else(|| stem.strip_suffix("_edited")) {
            stem = base;
        } else if let Some((base, number)) = stem.strip_suffix(')').and_then(|s| s.rsplit_once('(')) {
            if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
                break;
            }
            stem = base.trim_end();
        } else {
            break;
        }
    }
    stem
}

pub(crate) fn canonical_loose_name(name: &str) -> Option<&'static str> {
    if name.ends_with('.') { return None; }
    let name = name.to_ascii_lowercase();
    let (stem, extension) = name.rsplit_once('.').unwrap_or((&name, ""));
    let stem = original_stem(stem);
    SAVE_FILES.iter().map(|(_, name)| *name).find(|canonical| {
        let (base, ext) = canonical.rsplit_once('.').unwrap_or((canonical, ""));
        base.eq_ignore_ascii_case(stem) && ext.eq_ignore_ascii_case(extension)
    })
}

/// Profile inspection has its own read-only screen. A selection containing a
/// story or archive is handled by the regular workspace-opening path instead.
pub fn profile_only(paths: &[PathBuf]) -> Result<bool, String> {
    let mut players = 0;
    let mut settings = 0;
    for path in paths {
        match path.file_name().and_then(|n| n.to_str()).and_then(canonical_loose_name) {
            Some("Player") => players += 1,
            Some("SettingsProfileSettings") => settings += 1,
            _ => return Ok(false),
        }
    }
    if players > 1 || settings > 1 {
        return Err("Select one copy of each profile file.".into());
    }
    Ok(players + settings != 0)
}

fn read_folder(folder: &Path) -> Result<fs::ReadDir, String> {
    fs::read_dir(folder).map_err(|e| format!("Could not read {}: {e}", folder.display()))
}

/// Look only at the selected folder and the four known save subfolders. This
/// skips metadata and leaves unrelated folders, including other backups, alone.
pub fn loose_paths_in_folder(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for entry in read_folder(folder)? {
        let entry = entry.map_err(|e| format!("Could not read an entry in {}: {e}", folder.display()))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let ty = entry.file_type().map_err(|e| format!("Could not inspect {name}: {e}"))?;
        if ty.is_file() && canonical_loose_name(name).is_some() {
            paths.push(entry.path());
        } else if ty.is_dir() {
            if let Some((_, expected)) = SAVE_FILES.iter().find(|(dir, _)| dir.eq_ignore_ascii_case(name)) {
                for child in read_folder(&entry.path())? {
                    let child = child.map_err(|e| format!("Could not read an entry under {name}: {e}"))?;
                    if child.file_name().to_str().and_then(canonical_loose_name) == Some(*expected)
                        && child.file_type().map_err(|e| format!("Could not inspect a save under {name}: {e}"))?.is_file()
                    {
                        paths.push(child.path());
                    }
                }
            }
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err("No supported files found. Choose a folder containing memory.dat, SARC0000, Player, SettingsProfileSettings, or their sdimg directories.".into());
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_numbered_downloads_and_ignores_backups() {
        assert_eq!(canonical_loose_name("memory(4).dat"), Some("memory.dat"));
        assert_eq!(canonical_loose_name("Memory (4).DAT"), Some("memory.dat"));
        assert_eq!(canonical_loose_name("Player (2)"), Some("Player"));
        assert_eq!(canonical_loose_name("Memory (4)_edited(2).DAT"), Some("memory.dat"));
        assert_eq!(canonical_loose_name("SARC0000_BANK_EDITED"), Some("SARC0000"));
        assert_eq!(canonical_loose_name("SARC0000(2)"), Some("SARC0000"));
        for name in ["memory.dat.bak", "memory(latest).dat", "SARC0001", "chives.dat", ""] {
            assert_eq!(canonical_loose_name(name), None);
        }
    }

    #[test]
    fn opens_single_or_paired_profiles_without_intercepting_story_selections() {
        let is_profile = |names: &[&str]| {
            profile_only(&names.iter().map(PathBuf::from).collect::<Vec<_>>())
        };
        assert_eq!(is_profile(&["Player"]), Ok(true));
        assert_eq!(is_profile(&["SettingsProfileSettings"]), Ok(true));
        assert_eq!(is_profile(&["player (3)", "SettingsProfileSettings"]), Ok(true));
        assert_eq!(is_profile(&["Player", "memory(4).dat", "SettingsProfileSettings"]), Ok(false));
        assert_eq!(is_profile(&["reference.zip", "Player"]), Ok(false));
        assert_eq!(is_profile(&[]), Ok(false));
        assert!(is_profile(&["Player", "Player (3)"]).is_err());
        assert!(is_profile(&["SettingsProfileSettings", "settingsprofilesettings"]).is_err());
    }

    #[test]
    fn finds_mixed_flat_and_extracted_files_without_scanning_unrelated_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::create_dir_all(dir.join("sdimg_SAVEDATASARC0000/sce_sys")).unwrap();
        fs::create_dir(dir.join("earlier")).unwrap();
        let selected = [
            dir.join("memory(4).dat"),
            dir.join("sdimg_SAVEDATASARC0000/SARC0000"),
        ];
        for path in selected.iter().cloned().chain([
            dir.join("sdimg_SAVEDATASARC0000/sce_sys/memory.dat"),
            dir.join("earlier/Player"),
            dir.join("sdimg_SAVEDATASARC0000/chives.dat"),
        ]) {
            fs::write(path, []).unwrap();
        }
        assert_eq!(loose_paths_in_folder(dir).unwrap(), selected);
    }
}

/// Include companion files only when the user chose a folder and the payload
/// is inside its recognized sdimg directory. Flat folders can hold other work.
pub(crate) fn companions_for(payload: &Path, role: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let Some(folder) = payload.parent() else { return Ok(Vec::new()); };
    let (canonical_dir, _) = role.rsplit_once('/').ok_or("Unsupported save role")?;
    if !folder.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(canonical_dir)) {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    let mut pending = vec![(folder.to_owned(), canonical_dir.to_owned())];
    let mut count = 0;
    while let Some((parent, prefix)) = pending.pop() {
        let mut empty = true;
        for entry in read_folder(&parent)? {
            empty = false;
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path == payload { continue; }
            count += 1;
            if count > 4096 { return Err("The selected save directory contains too many entries.".into()); }
            let name = entry.file_name().into_string().map_err(|_| "A save filename is not valid Unicode.")?;
            let member = format!("{prefix}/{name}");
            let ty = entry.file_type().map_err(|e| e.to_string())?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?.file_attributes() & 0x400 != 0 {
                    return Err("Save folders containing links or reparse points are unsupported.".into());
                }
            }
            if ty.is_dir() {
                pending.push((path, member));
            } else if ty.is_file() {
                found.push((member, path));
            } else {
                return Err("Save folders containing links or special files are unsupported.".into());
            }
        }
        if empty {
            found.push((format!("{prefix}/"), parent));
        }
    }
    Ok(found)
}
