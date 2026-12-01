//! Export canonical story and profile payloads from a decoded workspace.
use super::*;
use std::path::PathBuf;

pub fn export_loose_directory(
    workspace: &Path,
    parent: &Path,
    expected: Option<&str>,
) -> Result<PathBuf, String> {
    let extract = || -> Checked<PathBuf> {
        let bytes = read_limited(File::open(workspace)?, MAX_INPUT)?;
        checked_fingerprint(&bytes, expected, "workspace")?;
        let source = parse_zip(&bytes)?;
        let first = source.saves.first().ok_or("No decoded story slots in this workspace.")?;
        let prefix = match identify(&first.entry) {
            Some((_, root, _)) => root,
            None => flat_story_location(&first.entry).ok_or("Unrecognized story filename.")?.1,
        };
        let loose_names = source.saves.iter().any(|save| identify(&save.entry).is_none());
        let mut archive = ZipArchive::new(Cursor::new(&bytes))?;
        let directory = tempfile::Builder::new().prefix("GTA_VI_Decoded_").tempdir_in(parent)?;
        for (member, digest) in &source.members {
            let filename = if let Some(save) = source.saves.iter().find(|save| &save.entry == member) {
                if save.slot.id == "manual" { "SARC0000" } else { "memory.dat" }
            } else if let Some(name) = workspace_profile(member, prefix, loose_names) {
                name
            } else {
                continue;
            };
            let mut entry = archive.by_name(member)?;
            let path = directory.path().join(filename);
            let mut file = File::create_new(&path)?;
            std::io::copy(&mut entry, &mut file)?;
            file.sync_all()?;
            drop(file);
            let actual: Hash = Sha256::digest(read_limited(File::open(&path)?, MAX_MEMBER)?).into();
            if &actual != digest {
                return Err(format!("The exported {filename} failed its read-back check.").into());
            }
        }
        Ok(directory.keep())
    };
    extract().map_err(|error| error.to_string())
}
