//! Open a selected set of local files without creating a temporary ZIP on disk.
use super::*;
use std::path::PathBuf;
use zip::write::SimpleFileOptions;

const PLAYER: &str = "sdimg_SAVEDATAPlayer/Player";
const SETTINGS: &str = "sdimg_SAVEDATASettingsProfileSettings/SettingsProfileSettings";

struct LooseInputs {
    files: BTreeMap<String, Vec<u8>>,
    fingerprint: String,
}

#[derive(Clone)]
pub enum LooseSource {
    Files(Vec<PathBuf>),
    Folder(PathBuf),
}

impl LooseSource {
    pub fn paths(&self) -> Result<Vec<PathBuf>, String> {
        match self {
            Self::Files(files) => Ok(files.clone()),
            Self::Folder(folder) => crate::fileset::loose_paths_in_folder(folder),
        }
    }

    pub fn first_path(&self) -> Option<&Path> {
        match self {
            Self::Files(files) => files.first().map(PathBuf::as_path),
            Self::Folder(folder) => Some(folder),
        }
    }
}

fn loose_role(path: &Path) -> Option<&'static str> {
    match crate::fileset::canonical_loose_name(path.file_name()?.to_str()?)? {
        "SARC0000" => Some(MANUAL),
        "memory.dat" => Some(AUTO),
        "Player" => Some(PLAYER),
        "SettingsProfileSettings" => Some(SETTINGS),
        _ => None,
    }
}

fn check_envelope(role: &str, bytes: &[u8]) -> Checked<()> {
    let (kind, mode, tag) = match role {
        MANUAL => (1u32, 3u32, "SARC0000"),
        AUTO => (1, 3, "SARC0015"),
        PLAYER => (3, 1, "Player"),
        SETTINGS => (2, 1, "SettingsProfileSettings"),
        _ => return Err("Unrecognized loose file.".into()),
    };
    if kind == 1 && bytes.starts_with(b"JSAV") {
        Jsav::parse(bytes)?;
        return Ok(());
    }
    let embedded_name = bytes.get(0x128..0x148)
        .and_then(|b| b.iter().position(|&c| c == 0).map(|end| &b[..end]));
    if bytes.get(..8) != Some(b"ASAV\x01\0\0\0")
        || bytes.get(8..12) != Some(kind.to_le_bytes().as_slice())
        || bytes.get(12..16) != Some(mode.to_le_bytes().as_slice())
        || bytes.get(20..24) != Some(0x170u32.to_le_bytes().as_slice())
        || embedded_name != Some(tag.as_bytes())
        || bytes.len() < 0x170
    {
        return Err(format!("The filename and save header disagree for {tag}, or this format is unsupported.").into());
    }
    if kind == 1 {
        expanded_story_size(bytes)?;
    } else {
        let logical = u32::from_le_bytes(bytes[0x1c..0x20].try_into().unwrap()) as u64;
        let stored = u64::from_le_bytes(bytes[0x168..0x170].try_into().unwrap());
        if logical < 0x170 || logical > stored || stored > bytes.len() as u64 {
            return Err(format!("The {tag} file is truncated or has inconsistent saved lengths.").into());
        }
    }
    Ok(())
}

impl LooseInputs {
    fn read(source: &LooseSource, reference: Option<&[u8]>) -> Checked<Self> {
        let paths = source.paths()?;
        if paths.is_empty() || paths.len() > 4 {
            return Err("Choose up to four loose files from one save set.".into());
        }
        let mut files = BTreeMap::new();
        let mut expanded: u64 = 0;
        for path in &paths {
            let role = loose_role(path).ok_or_else(|| format!(
                "Unrecognized file {}. Choose SARC0000, memory.dat, Player or SettingsProfileSettings.",
                path.file_name().unwrap_or_default().to_string_lossy()
            ))?;
            if files.contains_key(role) {
                return Err(format!("Two selected files identify the same save entry ({role}). Choose one copy.").into());
            }
            let bytes = read_limited(File::open(path)?, MAX_MEMBER.min(MAX_EXPANDED - expanded))?;
            check_envelope(role, &bytes)?;
            expanded += bytes.len() as u64;
            files.insert(role.to_owned(), bytes);
            if matches!(source, LooseSource::Folder(_)) {
                for (name, sidecar) in crate::fileset::companions_for(path, role)? {
                    if !safe_name(&name) || files.contains_key(&name) || files.len() >= 4096 {
                        return Err("The save folder has an unsupported or duplicate entry.".into());
                    }
                    let data = if name.ends_with('/') {
                        Vec::new()
                    } else {
                        read_limited(File::open(sidecar)?, MAX_MEMBER.min(MAX_EXPANDED - expanded))?
                    };
                    expanded += data.len() as u64;
                    files.insert(name, data);
                }
            }
        }
        if !files.contains_key(MANUAL) && !files.contains_key(AUTO) {
            return Err("Select SARC0000 or memory.dat to edit a story. Player and SettingsProfileSettings can be included with it.".into());
        }
        let mut hash = Sha256::new();
        hash.update(b"GTA VI loose files v1\0");
        for (role, bytes) in &files {
            hash.update(role.as_bytes());
            hash.update([0]);
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(Sha256::digest(bytes));
        }
        if let Some(reference) = reference {
            hash.update(b"reference\0");
            hash.update(Sha256::digest(reference));
        }
        Ok(Self { files, fingerprint: format!("{:x}", hash.finalize()) })
    }
}

/// Each entry in the new workspace either came directly from the selection or
/// from a selected story slot's verified matching folder in the reference ZIP.
fn workspace(source: &LooseSource, reference: Option<&Path>, expected: Option<&str>) -> Checked<(Vec<u8>, String)> {
    let reference_bytes = reference.map(|p| -> Checked<Vec<u8>> {
        read_limited(File::open(p)?, MAX_INPUT)
    }).transpose()?;
    let selection = LooseInputs::read(source, reference_bytes.as_deref())?;
    if expected.is_some_and(|previous| previous != selection.fingerprint) {
        return Err("A selected loose file or its decoded reference has changed. Open the saves again.".into());
    }
    let reference = reference_bytes.as_deref().map(parse_zip).transpose()?;
    let mut filenames = BTreeMap::<String, Hash>::new();
    let mut source_folders = BTreeMap::new();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (entry, bytes) in &selection.files {
        if let Some((id, _, _)) = identify(entry) {
            let candidate = reference.as_ref().and_then(|r| r.saves.iter().find(|s| s.slot.id == id));
            if bytes.starts_with(b"ASAV") {
                let reference = reference.as_ref().ok_or_else(|| {
                    format!("{PACKED_PREFIX} Choose the original decoded ZIP for the selected packed story files.")
                })?;
                let decoded = candidate.ok_or_else(|| format!("The decoded reference does not include the selected {id} slot."))?;
                match_original(bytes, decoded, &reference.members)?;
                let folder = entry.rsplit_once('/').unwrap().0;
                let mut title = reference.title_id.clone();
                let manifest = format!("{folder}/chives.json");
                if let Some(bytes) = selection.files.get(&manifest) {
                    read_manifest(&manifest, bytes, folder, &mut title)?;
                }
                if let Some(sfo) = selection.files.get(&format!("{folder}/sce_sys/param.sfo")) {
                    if let Some(id) = region::sfo_title(sfo)? { region::record_title(&mut title, id)?; }
                }
            }
            // A raw decoded selection can carry over genuine metadata only if
            // its complete decoded bytes match the reference, irrespective of its name.
            if let Some(decoded) = candidate {
                let own_folder = entry.rsplit_once('/').unwrap().0;
                let has_companions = selection.files.contains_key(&format!("{own_folder}/chives.json"))
                    || selection.files.contains_key(&format!("{own_folder}/sce_sys/param.sfo"));
                if identify(&decoded.entry).is_some() && (bytes.starts_with(b"ASAV") || (bytes == &decoded.bytes && !has_companions)) {
                    let source = decoded.entry.rsplit_once('/').unwrap().0;
                    let target = entry.rsplit_once('/').unwrap().0;
                    source_folders.insert(format!("{source}/"), format!("{target}/"));
                }
            }
        }
    }
    for (entry, bytes) in &selection.files {
        if source_folders.values().any(|target| entry.starts_with(target.as_str())) {
            continue;
        }
        filenames.insert(entry.to_owned(), Sha256::digest(bytes).into());
        if entry.ends_with('/') {
            writer.add_directory(entry.as_str(), SimpleFileOptions::default())?;
        } else {
            writer.start_file(entry.as_str(), SimpleFileOptions::default())?;
            writer.write_all(bytes)?;
        }
    }
    if let (Some(bytes), Some(index)) = (reference_bytes.as_deref(), &reference) {
        let mut archive = ZipArchive::new(Cursor::new(bytes))?;
        for i in 0..archive.len() {
            let file = archive.by_index(i)?;
            let source = file.name();
            if let Some((target, suffix)) = source_folders.iter().find_map(|(from, to)| {
                source.strip_prefix(from).map(|suffix| (to, suffix))
            }) {
                let entry = format!("{target}{suffix}");
                filenames.insert(entry.clone(), index.members[source]);
                writer.raw_copy_file_rename(file, entry)?;
            }
        }
    }
    let bytes = writer.finish()?.into_inner();
    if bytes.len() as u64 > MAX_INPUT {
        return Err("The combined workspace exceeds the editor's supported size.".into());
    }
    if index_zip(&bytes)?.members != filenames {
        return Err("The assembled workspace failed a member check.".into());
    }
    Ok((bytes, selection.fingerprint))
}

impl LooseSource {
    pub fn inspect(&self, reference: Option<&Path>) -> Result<Report, String> {
        let open = || -> Checked<Report> {
            let (bytes, hash) = workspace(self, reference, None)?;
            Ok(parse_zip(&bytes)?.report(hash, Vec::new()))
        };
        open().map_err(|e| e.to_string())
    }

    pub fn export_changes(
        &self, reference: Option<&Path>, output: &Path,
        changes: &[Change], expected: Option<&str>,
    ) -> Result<Report, String> {
        let export = || -> Checked<Report> {
            check_destination(output)?;
            let (bytes, _) = workspace(self, reference, expected)?;
            publish_workspace(&bytes, output, changes)
        };
        export().map_err(|e| e.to_string())
    }

    pub fn export_slot(
        &self, reference: Option<&Path>, output: &Path,
        id: &str, expected: Option<&str>,
    ) -> Result<Report, String> {
        let export = || -> Checked<Report> {
            check_destination(output)?;
            let (bytes, _) = workspace(self, reference, expected)?;
            package_slot_bytes(&bytes, output, id)
        };
        export().map_err(|e| e.to_string())
    }
}

pub fn inspect_loose(paths: &[PathBuf], reference: Option<&Path>) -> Result<Report, String> {
    LooseSource::Files(paths.to_vec()).inspect(reference)
}

pub fn export_loose_changes(
    paths: &[PathBuf], reference: Option<&Path>, output: &Path,
    changes: &[Change], expected: Option<&str>,
) -> Result<Report, String> {
    LooseSource::Files(paths.to_vec()).export_changes(reference, output, changes, expected)
}

pub fn export_loose_slot(
    paths: &[PathBuf], reference: Option<&Path>, output: &Path,
    id: &str, expected: Option<&str>,
) -> Result<Report, String> {
    LooseSource::Files(paths.to_vec()).export_slot(reference, output, id, expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded() -> Vec<u8> {
        let mut bytes = b"JSAV\x03\0\0\0\0\0\0\0\0\0\0\0".to_vec();
        bytes.extend_from_slice(b"{\"CodeSaveBlocks\":[\r\n],\r\n\"ScriptSaveBlocks\":[\r\n]\r\n}");
        bytes.resize((bytes.len() + 16) & !15, 0);
        bytes
    }

    fn envelope(kind: u32, name: &str) -> Vec<u8> {
        let mut bytes = vec![0; 0x200];
        bytes[..4].copy_from_slice(b"ASAV");
        let mode = if kind == 1 {3} else {1};
        for (at, value) in [
            (4, 1u32), (8, kind), (12, mode), (20, 0x170),
            (0x18, 0x188), (0x1c, decoded().len() as u32 + 0x170), (0x168, 0x200),
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[0x128..0x128 + name.len()].copy_from_slice(name.as_bytes());
        bytes
    }

    #[test]
    fn matches_download_names_and_refuses_conflicting_headers() {
        assert_eq!(raw_slot(Path::new("memory(4).dat")), "autosave");
        assert_eq!(loose_role(Path::new("SARC0000 (3)")), Some(MANUAL));
        assert!(check_envelope(MANUAL, &envelope(1, "SARC0015")).is_err());
        assert!(check_envelope(PLAYER, &envelope(2, "SettingsProfileSettings")).is_err());
        assert!(check_envelope(AUTO, &decoded()).is_ok());
        assert!(check_envelope(PLAYER, &envelope(3, "Player")).is_ok());
        assert!(check_envelope(SETTINGS, b"ASAV").is_err());
        let profile = envelope(3, "Player");
        assert!(check_envelope(PLAYER, &profile[..profile.len()-1]).is_err());
    }

    #[test]
    fn decoded_loose_workspace_preserves_selected_payloads_and_guards_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let player = dir.path().join("Player");
        let auto = dir.path().join("memory (4).dat");
        let copy = dir.path().join("memory.dat");
        std::fs::write(&auto, decoded()).unwrap();
        std::fs::write(&copy, decoded()).unwrap();
        std::fs::write(&player, envelope(3, "Player")).unwrap();
        assert!(inspect_loose(&[player.clone()], None).unwrap_err().contains("Select SARC0000"));
        assert!(inspect_loose(&[auto.clone(), copy], None).unwrap_err().contains("same save entry"));
        let paths = [player.clone(), auto.clone()];
        let opened = inspect_loose(&paths, None).unwrap();
        assert_eq!(opened.slots.len(), 1);
        assert_eq!(opened.slots[0].id, "autosave");
        assert!(!opened.slots[0].can_export_slot);
        let reversed = inspect_loose(&[auto, player.clone()], None).unwrap();
        assert_eq!(opened.fingerprint, reversed.fingerprint);
        let output = dir.path().join("workspace.zip");
        export_loose_changes(&paths, None, &output, &[], Some(&opened.fingerprint)).unwrap();
        let bytes = std::fs::read(output).unwrap();
        let index = index_zip(&bytes).unwrap();
        assert_eq!(index.members.len(), 2);
        assert_eq!(index.members[PLAYER], Hash::from(Sha256::digest(envelope(3,"Player"))));
        assert_eq!(index.members[AUTO], Hash::from(Sha256::digest(decoded())));
        let slot = dir.path().join("slot.zip");
        assert!(export_loose_slot(&paths, None, &slot, "autosave", Some(&opened.fingerprint))
            .unwrap_err().contains("missing"));
        assert!(!slot.exists());
        let mut newer = envelope(3, "Player");
        newer[0x190] = 0xab;
        std::fs::write(player, newer).unwrap();
        assert!(export_loose_changes(&paths, None, &slot, &[], Some(&opened.fingerprint))
            .unwrap_err().contains("has changed"));
        assert!(!slot.exists());
    }

    #[test]
    fn packed_subset_matches_only_selected_story_and_retains_companions() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("memory(4).dat");
        let reference = dir.path().join("original.zip");
        let input = envelope(1, "SARC0015");
        std::fs::write(&file, &input).unwrap();
        let paths = [file.clone()];
        assert!(inspect_loose(&paths, None).unwrap_err().starts_with(PACKED_PREFIX));
        let mut wrapped = b"SLAYER1\0\x01\0\0\0\x0a\0\0\0memory.dat".to_vec();
        wrapped.extend_from_slice(&(input.len() as u64).to_le_bytes());
        wrapped.extend_from_slice(&input);
        let jsav = decoded();
        let manifest = br#"{"platform":"PS5","title_id":"PPSA01547","save_directory":"sce_sdmemory"}"#;
        let entries: Vec<(&str, &[u8])> = vec![
            (MANUAL, &jsav), (AUTO, &jsav), (PLAYER, b"different player"),
            ("sdimg_sce_sdmemory/chives.dat", &wrapped),
            ("sdimg_sce_sdmemory/chives.json", manifest),
            ("sdimg_sce_sdmemory/sce_sys/param.sfo", b"\0PSF\x01\x01\0\0\x14\0\0\0\x14\0\0\0\0\0\0\0"),
            ("sdimg_sce_sdmemory/sce_sys/keystone", b"key"),
        ];
        let mut writer = ZipWriter::new(File::create(&reference).unwrap());
        for (name, bytes) in entries {
            writer.start_file(format!("nested/{name}"), SimpleFileOptions::default()).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
        let report = inspect_loose(&paths, Some(&reference)).unwrap();
        assert_eq!(report.slots.len(), 1);
        assert_eq!(report.slots[0].id, "autosave");
        assert!(report.slots[0].can_export_slot);
        let output = dir.path().join("output.zip");
        let reopened = export_loose_slot(&paths, Some(&reference), &output, "autosave", Some(&report.fingerprint)).unwrap();
        assert_eq!(report.slots, reopened.slots);
        let originals = index_zip(&std::fs::read(output).unwrap()).unwrap();
        assert_eq!(originals.members.len(), 5);
        assert!(originals.members.contains_key(AUTO));
        assert!(!originals.members.contains_key(MANUAL));
        assert!(!originals.members.contains_key(PLAYER));
        let mut different = input;
        *different.last_mut().unwrap() ^= 5;
        std::fs::write(file, different).unwrap();
        assert!(inspect_loose(&paths, Some(&reference)).unwrap_err().contains("different packed original"));
    }
    #[test]
    fn folder_preserves_import_metadata_and_detects_later_companion_changes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("source");
        let story = root.join("sdimg_sce_sdmemory");
        let sys = story.join("sce_sys");
        let profile = root.join("sdimg_SAVEDATAPlayer");
        std::fs::create_dir_all(&sys).unwrap();
        std::fs::create_dir(story.join("empty")).unwrap();
        std::fs::create_dir(&profile).unwrap();
        std::fs::write(story.join("memory.dat"), decoded()).unwrap();
        std::fs::write(story.join("chives.json"), br#"{"platform":"PS5","title_id":"PPSA01547","save_directory":"sce_sdmemory","ownership":[{"path":"empty/"}]}"#).unwrap();
        std::fs::write(story.join("chives.dat"), b"original sidecar").unwrap();
        std::fs::write(sys.join("keystone"), b"keystone").unwrap();
        std::fs::write(sys.join("param.sfo"), b"\0PSF\x01\x01\0\0\x14\0\0\0\x14\0\0\0\0\0\0\0").unwrap();
        std::fs::write(profile.join("Player"), envelope(3, "Player")).unwrap();
        std::fs::write(profile.join("extra"), b"original profile companion").unwrap();
        std::fs::write(root.join("other.txt"), b"unrelated").unwrap();
        let folder = LooseSource::Folder(root);
        let opened = folder.inspect(None).unwrap();
        assert_eq!(opened.title_id.as_deref(), Some("PPSA01547"));
        assert!(opened.slots[0].can_export_slot);
        let output = temp.path().join("workspace.zip");
        folder.export_changes(None, &output, &[], Some(&opened.fingerprint)).unwrap();
        let contents = index_zip(&std::fs::read(&output).unwrap()).unwrap().members;
        assert_eq!(contents.len(), 8);
        assert!(contents.contains_key("sdimg_sce_sdmemory/empty/"));
        assert_eq!(contents["sdimg_SAVEDATAPlayer/extra"], Hash::from(Sha256::digest(b"original profile companion")));
        assert!(!contents.contains_key("other.txt"));
        let slot = temp.path().join("slot.zip");
        folder.export_slot(None, &slot, "autosave", Some(&opened.fingerprint)).unwrap();
        let only = index_zip(&std::fs::read(slot).unwrap()).unwrap().members;
        assert_eq!(only.len(), 6);
        assert!(only.iter().all(|(n,h)| contents[n]==*h));

        std::fs::write(sys.join("keystone"), b"new version").unwrap();
        let stale = temp.path().join("stale.zip");
        assert!(folder.export_changes(None, &stale, &[], Some(&opened.fingerprint)).unwrap_err().contains("has changed"));
        assert!(!stale.exists());
    }

    #[test]
    fn unrelated_metadata_is_preserved_without_changing_title_detection() {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in [
            ("other/chives.json", b"miscellaneous text".as_slice()),
            ("previous/sdimg_sce_sdmemory/sce_sys/param.sfo", b"unrelated metadata"),
            ("current/sdimg_sce_sdmemory/chives.json", br#"{"platform":"PS5","title_id":"PPSA01547","save_directory":"sce_sdmemory"}"#),
            ("current/sdimg_sce_sdmemory/memory.dat", &decoded()),
        ] {
            writer.start_file(name, SimpleFileOptions::default()).unwrap();
            writer.write_all(data).unwrap();
        }
        let bytes = writer.finish().unwrap().into_inner();
        let package = parse_zip(&bytes).unwrap();
        assert_eq!(package.title_id.as_deref(), Some("PPSA01547"));
        assert_eq!(package.members.len(), 4);
    }
}
