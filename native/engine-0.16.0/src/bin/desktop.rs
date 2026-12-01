#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod windows_app {
    use gta_bank::{archive, content::Change};
    use serde::Serialize;
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use tauri::State;

    #[derive(Clone)]
    enum Source {
        Single(PathBuf),
        Paired { packed: PathBuf, decoded: PathBuf, packed_hash: String },
        Loose { selection: archive::LooseSource, reference: Option<PathBuf> },
    }

    impl Source {
        fn first_path(&self) -> &Path {
            match self {
                Self::Single(path) => path,
                Self::Paired { packed, .. } => packed,
                Self::Loose { selection, .. } => selection.first_path().expect("opened selection"),
            }
        }

        fn output_name(&self) -> String {
            if matches!(self, Self::Loose { .. }) {
                return "GTA_VI_Edited_Saves.zip".into();
            }
            let input = self.first_path();
            let stem = input.file_stem().unwrap_or_default().to_string_lossy();
            match input.extension() {
                Some(ext) => format!("{stem}_edited.{}", ext.to_string_lossy()),
                None => format!("{stem}_edited"),
            }
        }

        fn export(&self, output: &Path, edits: &[Change], fingerprint: &str) -> Result<archive::Report, String> {
            match self {
                Self::Single(path) => archive::export_changes(path, output, edits, Some(fingerprint)),
                Self::Paired { packed, decoded, packed_hash } => archive::export_paired_changes(
                    packed, decoded, output, edits, Some(fingerprint), Some(packed_hash)),
                Self::Loose { selection, reference } => selection.export_changes(reference.as_deref(), output, edits, Some(fingerprint)),
            }
        }

        fn export_slot(&self, output: &Path, slot: &str, fingerprint: &str) -> Result<archive::Report, String> {
            match self {
                Self::Single(path) => archive::export_slot(path, output, slot, Some(fingerprint)),
                Self::Paired { packed, decoded, packed_hash } => archive::export_paired_slot(
                    packed, decoded, output, slot, Some(fingerprint), Some(packed_hash)),
                Self::Loose { selection, reference } => selection.export_slot(reference.as_deref(), output, slot, Some(fingerprint)),
            }
        }
    }

    #[derive(Clone)]
    enum NeedsReference {
        Archive(PathBuf),
        Loose(archive::LooseSource),
    }

    impl NeedsReference {
        fn first_path(&self) -> &Path {
            match self {
                Self::Archive(path) => path,
                Self::Loose(selection) => selection.first_path().expect("opened selection"),
            }
        }

        fn names(&self) -> Vec<String> {
            match self {
                Self::Archive(path) => vec![display_name(path)],
                Self::Loose(archive::LooseSource::Files(files)) => filenames(files),
                Self::Loose(archive::LooseSource::Folder(path)) => vec![display_name(path)],
            }
        }

        fn pair(&self, decoded: PathBuf) -> Result<(Source, Opened), String> {
            match self {
                Self::Archive(packed) => {
                    let report = archive::inspect_paired(packed, &decoded)?;
                    let packed_hash = report.packed_fingerprint.clone().ok_or("The packed archive could not be verified.")?;
                    let opened = Opened {
                        name: display_name(packed), files: Vec::new(),
                        reference: Some(display_name(&decoded)), can_save_files: false, report,
                    };
                    Ok((Source::Paired { packed: packed.clone(), decoded, packed_hash }, opened))
                }
                Self::Loose(files) => open_loose(files.clone(), Some(decoded)),
            }
        }
    }

    #[derive(Default)]
    pub struct Session {
        current: Mutex<Option<Source>>,
        pending: Mutex<Option<NeedsReference>>,
    }

    impl Session {
        fn current_source(&self) -> Result<Source, String> {
            self.current.lock().map_err(|_| "Please reopen the editor.")?.clone()
                .ok_or_else(|| "Open a save first.".to_string())
        }

        fn commit(&self, source: Source) -> Result<(), String> {
            *self.pending.lock().map_err(|_| "Please reopen the editor.")? = None;
            *self.current.lock().map_err(|_| "Please reopen the editor.")? = Some(source);
            Ok(())
        }
    }

    #[derive(Serialize)]
    #[serde(untagged)]
    enum OpenResult {
        Ready(Opened),
        Packed { packed_name: String, reason: Option<String> },
        Profiles { profiles: Vec<gta_bank::profiles::ProfileSummary> },
    }

    #[derive(Serialize)]
    struct Opened {
        name: String,
        files: Vec<String>,
        reference: Option<String>,
        can_save_files: bool,
        report: archive::Report,
    }

    #[derive(Serialize)]
    struct Exported {
        path: String,
        report: archive::Report,
    }

    fn display_name(path: &Path) -> String {
        path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    fn filenames(files: &[PathBuf]) -> Vec<String> {
        files.iter().map(|p| display_name(p)).collect()
    }

    fn is_zip_name(path: &Path) -> bool {
        path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    }

    fn file_magic(path: &Path) -> Result<[u8; 4], String> {
        let mut magic = [0; 4];
        let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", display_name(path)))?;
        file.read_exact(&mut magic).map_err(|_| format!("{} is too short to be a save.", display_name(path)))?;
        Ok(magic)
    }

    fn open_loose(selection: archive::LooseSource, reference: Option<PathBuf>) -> Result<(Source, Opened), String> {
        let report = selection.inspect(reference.as_deref())?;
        let names = filenames(&selection.paths()?);
        let name = if names.len() == 1 { names[0].clone() } else { format!("{} selected files", names.len()) };
        let opened = Opened { name, files: names, reference: reference.as_deref().map(display_name), can_save_files: false, report };
        Ok((Source::Loose { selection, reference }, opened))
    }

    fn saved_reference() -> Option<PathBuf> {
        let dir = std::env::var_os("GTA_VI_EDITOR_HOME").map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| std::env::current_exe().ok()?.parent().map(Path::to_owned))?;
        let path = dir.join("My_Save_Reference").join("decoded-story.zip");
        path.is_file().then_some(path)
    }

    enum Selection {
        Ready(Source, Opened),
        Profiles(Vec<gta_bank::profiles::ProfileSummary>),
        Pending(NeedsReference, Option<String>),
    }

    fn select_files(mut files: Vec<PathBuf>, folder: Option<PathBuf>) -> Result<Selection, String> {
        if files.is_empty() { return Err("Select a story save, a profile file, or a save ZIP.".into()); }
        if files.len() > 5 { return Err("Select the manual save, autosave, Player and settings, with one optional decoded ZIP.".into()); }
        if gta_bank::fileset::profile_only(&files)? {
            let profiles = files.iter()
                .map(|path| gta_bank::profiles::inspect(path))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(Selection::Profiles(profiles));
        }
        let pending = if folder.is_none() && files.len() == 1 && &file_magic(&files[0])? != b"ASAV" {
            let path = files.pop().unwrap();
            match archive::inspect(&path) {
                Ok(report) if report.slots.is_empty() && !report.profiles.is_empty() => {
                    return Ok(Selection::Profiles(report.profiles));
                }
                Ok(report) => {
                    let opened = Opened { name: display_name(&path), files: Vec::new(), reference: None, can_save_files: report.zipped, report };
                    return Ok(Selection::Ready(Source::Single(path), opened));
                }
                Err(error) if error.starts_with(archive::PACKED_PREFIX) => NeedsReference::Archive(path),
                Err(error) => return Err(error),
            }
        } else {
            let (references, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|p| is_zip_name(p));
            if references.len() > 1 || files.is_empty() {
                return Err("Open one save ZIP, or select loose files and a single matching decoded ZIP.".into());
            }
            let reference = references.into_iter().next();
            let selection = match folder {
                Some(dir) => archive::LooseSource::Folder(dir),
                None => archive::LooseSource::Files(files),
            };
            match open_loose(selection.clone(), reference.clone()) {
                Ok((source, opened)) => return Ok(Selection::Ready(source, opened)),
                Err(error) if reference.is_some() => {
                    // A retry may use another reference while the previous workspace stays open.
                    if selection.inspect(None).is_err_and(|e| e.starts_with(archive::PACKED_PREFIX)) {
                        return Ok(Selection::Pending(NeedsReference::Loose(selection), Some(error)));
                    }
                    return Err(error);
                }
                Err(error) if error.starts_with(archive::PACKED_PREFIX) => NeedsReference::Loose(selection),
                Err(error) => return Err(error),
            }
        };
        if let Some(path) = saved_reference() {
            match pending.pair(path) {
                Ok((source, opened)) => return Ok(Selection::Ready(source, opened)),
                Err(error) => return Ok(Selection::Pending(pending, Some(format!("Saved reference: {error}")))),
            }
        }
        Ok(Selection::Pending(pending, None))
    }

    #[tauri::command]
    async fn open_save(window: tauri::Window, state: State<'_, Session>, folder: Option<bool>) -> Result<Option<OpenResult>, String> {
        let selection = tauri::async_runtime::spawn_blocking(move || {
            let picker = rfd::FileDialog::new().set_parent(&window);
            if folder.unwrap_or(false) {
                let Some(dir) = picker.set_title("Open GTA VI save folder").pick_folder() else {
                    return Ok(None);
                };
                let files = gta_bank::fileset::loose_paths_in_folder(&dir)?;
                return select_files(files, Some(dir)).map(Some);
            }
            let files = picker.set_title("Open GTA VI saves • Ctrl-click to select multiple files")
                .add_filter("All save files", &["*"])
                .add_filter("ZIP archives", &["zip"])
                .pick_files();
            files.map(|paths| select_files(paths, None)).transpose()
        }).await.map_err(|error| format!("Open failed: {error}"))??;
        match selection {
            None => Ok(None),
            Some(Selection::Profiles(profiles)) => Ok(Some(OpenResult::Profiles { profiles })),
            Some(Selection::Ready(source, opened)) => {
                state.commit(source)?;
                Ok(Some(OpenResult::Ready(opened)))
            }
            Some(Selection::Pending(pending, reason)) => {
                let packed_name = pending.names().join(", ");
                *state.pending.lock().map_err(|_| "Please reopen the editor.")? = Some(pending);
                Ok(Some(OpenResult::Packed { packed_name, reason }))
            }
        }
    }

    #[tauri::command]
    async fn pair_reference(window: tauri::Window, state: State<'_, Session>) -> Result<Option<Opened>, String> {
        let request = state.pending.lock().map_err(|_| "Please reopen the editor.")?
            .clone().ok_or("Open the packed saves first.")?;
        let selected = tauri::async_runtime::spawn_blocking(move || {
            let mut dialog = rfd::FileDialog::new().set_title("Select the matching original decoded save ZIP")
                .set_parent(&window).add_filter("Decoded save ZIP", &["zip"]);
            if let Some(folder) = request.first_path().parent() { dialog = dialog.set_directory(folder); }
            dialog.pick_file().map(|path| request.pair(path)).transpose()
        }).await.map_err(|e| format!("Could not match these saves: {e}"))??;
        let Some((source, opened)) = selected else { return Ok(None); };
        state.commit(source)?;
        Ok(Some(opened))
    }

    #[tauri::command]
    async fn export_save(window: tauri::Window, state: State<'_, Session>, changes: Vec<Change>, fingerprint: String) -> Result<Option<Exported>, String> {
        let input = state.current_source()?;
        let published = tauri::async_runtime::spawn_blocking(move || {
            let filename = input.output_name();
            let mut dialog = rfd::FileDialog::new().set_parent(&window)
                .set_title("Save a new edited copy").set_file_name(&filename);
            if let Some(folder) = input.first_path().parent() { dialog = dialog.set_directory(folder); }
            if is_zip_name(Path::new(&filename)) { dialog = dialog.add_filter("ZIP archive", &["zip"]); }
            let Some(output) = dialog.save_file() else { return Ok::<_, String>(None); };
            let report = input.export(&output, &changes, &fingerprint)?;
            Ok(Some(Exported { path: output.to_string_lossy().into_owned(), report }))
        }).await.map_err(|e| format!("Export failed: {e}"))??;
        if let Some(ref out) = published { state.commit(Source::Single(PathBuf::from(&out.path)))?; }
        Ok(published)
    }

    #[tauri::command]
    async fn save_slot_zip(window: tauri::Window, state: State<'_, Session>, slot: String, fingerprint: String) -> Result<Option<Exported>, String> {
        let input = state.current_source()?;
        let filename = match slot.as_str() {
            "manual" => "GTA_VI_Manual_SARC0000.zip",
            "autosave" => "GTA_VI_Autosave_sce_sdmemory.zip",
            _ => return Err("Choose a story slot to export.".into()),
        };
        tauri::async_runtime::spawn_blocking(move || {
            let mut dialog = rfd::FileDialog::new().set_parent(&window)
                .set_title("Save a single-slot ZIP for your save manager")
                .set_file_name(filename).add_filter("ZIP archive", &["zip"]);
            if let Some(folder) = input.first_path().parent() { dialog = dialog.set_directory(folder); }
            let Some(output) = dialog.save_file() else { return Ok(None); };
            let report = input.export_slot(&output, &slot, &fingerprint)?;
            Ok(Some(Exported { path: output.to_string_lossy().into_owned(), report }))
        }).await.map_err(|e| format!("Could not export the slot: {e}"))?
    }

    #[tauri::command]
    async fn save_loose_directory(window: tauri::Window, state: State<'_, Session>, fingerprint: String) -> Result<Option<String>, String> {
        let source = state.current_source()?;
        let Source::Single(workspace) = source else {
            return Err("Save an edited workspace ZIP first.".into());
        };
        tauri::async_runtime::spawn_blocking(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_parent(&window).set_title("Choose where to create the new save folder");
            if let Some(parent) = workspace.parent() { dialog = dialog.set_directory(parent); }
            let Some(parent) = dialog.pick_folder() else { return Ok(None); };
            let folder = gta_bank::fileset::export_loose_directory(&workspace, &parent, Some(&fingerprint))?;
            Ok(Some(folder.to_string_lossy().into_owned()))
        }).await.map_err(|e| format!("Could not save loose files: {e}"))?
    }

    pub fn run() {
        tauri::Builder::default().manage(Session::default())
            .invoke_handler(tauri::generate_handler![open_save, pair_reference, export_save, save_slot_zip, save_loose_directory])
            .run(tauri::generate_context!()).expect("Unable to start GTA VI Save Editor");
    }
}

#[cfg(windows)]
fn main() {
    windows_app::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The desktop build targets Windows. Use gta-bank-cli on this system.");
}
