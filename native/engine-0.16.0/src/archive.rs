//! Read a decrypted save or its ZIP export. Every output is a verified new copy.
use crate::{
    bank,
    content::{self, Change, Section},
    jsav::Jsav,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use zip::{ZipArchive, ZipWriter};

mod loose;
mod region;
mod export_directory;
pub use export_directory::export_loose_directory;
pub use loose::{LooseSource, inspect_loose, export_loose_changes, export_loose_slot};

type Checked<T> = Result<T, Box<dyn Error>>;
type Hash = [u8; 32];

const MAX_INPUT: u64 = 256 << 20;
const MAX_MEMBER: u64 = 128 << 20;
const MAX_EXPANDED: u64 = 512 << 20;
const MANUAL: &str = "sdimg_SAVEDATASARC0000/SARC0000";
const AUTO: &str = "sdimg_sce_sdmemory/memory.dat";
pub const PACKED_PREFIX: &str = "Packed story save:";

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Slot {
    pub id: String,
    pub can_export_slot: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot_export_issue: Option<String>,
    pub bank: Option<u64>,
    pub pocket: Option<u64>,
    pub stash: Option<u64>,
    pub total: Option<u64>,
    pub sections: BTreeMap<String, Section>,
    pub inventories: [crate::weapons::InventoryView; 2],
}

#[derive(Debug, Serialize, Clone)]
pub struct Report {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<crate::profiles::ProfileSummary>,
    pub zipped: bool,
    pub slots: Vec<Slot>,
    pub changed: Vec<String>,
    pub fingerprint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packed_fingerprint: Option<String>,
}

#[derive(Debug)]
struct Save {
    fixed_terminator: bool,
    slot: Slot,
    entry: String,
    bytes: Vec<u8>,
}

impl Save {
    fn open(id: &str, entry: String, bytes: Vec<u8>) -> Checked<Self> {
        let parsed = Jsav::parse(&bytes).map_err(|e| format!("{id} save: {e}"))?;
        let inventories = crate::weapons::inspect_inventories(&parsed);
        let (cash, mut accounts) = bank::account_fields(&parsed).unwrap_or_else(|why| {
            (bank::CashSummary::default(), Section::from_result(Err(why)))
        });
        match crate::savings::inspect_parsed(&parsed) {
            Ok(fields) => accounts.fields.extend(fields),
            Err(why) => {
                let warning = format!("Family Savings: {why}");
                accounts.note = Some(match accounts.note {
                    Some(existing) => format!("{existing} {warning}"),
                    None => warning,
                });
            }
        }
        let mut sections: BTreeMap<String, Section> = [
            ("skills", crate::secrets::skills::inspect_parsed(&parsed)),
            ("cars", crate::vehicles::inspect_parsed(&parsed)),
            ("loadout", crate::weapons::loadout::inspect_parsed(&parsed)),
            ("weapons", crate::weapons::inspect_parsed(&parsed)),
            ("wardrobe", crate::weapons::wardrobe::inspect_parsed(&parsed)),
            ("supplies", crate::weapons::supplies::inspect_parsed(&parsed)),
            ("secrets", crate::secrets::inspect_parsed(&parsed)),
            ("progress", crate::secrets::inspect_progress_parsed(&parsed)),
            ("trophies", crate::secrets::inspect_trophies(&parsed)),
        ]
        .into_iter()
        .map(|(name, fields)| (name.to_string(), Section::from_result(fields)))
        .collect();
        sections.insert("bank".into(), accounts);
        Ok(Self {
            fixed_terminator: bytes.len() % 16 != 0,
            slot: Slot {
                id: id.to_string(),
                can_export_slot: false,
                slot_export_issue: None,
                bank: cash.bank,
                pocket: cash.pocket,
                stash: cash.stash,
                total: cash.total,
                sections,
                inventories,
            },
            entry,
            bytes,
        })
    }
}

struct Package {
    profiles: Vec<crate::profiles::ProfileSummary>,
    title_id: Option<String>,
    zipped: bool,
    saves: Vec<Save>,
    members: BTreeMap<String, Hash>,
}

fn read_limited(reader: impl Read, limit: u64) -> Checked<Vec<u8>> {
    let mut data = Vec::new();
    reader.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err("This file exceeds the editor's supported size.".into());
    }
    Ok(data)
}

fn fingerprint(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn safe_name(name: &str) -> bool {
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    !trimmed.is_empty()
        && !trimmed.contains(['\\', '\0', ':'])
        && trimmed
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

fn identify(name: &str) -> Option<(&'static str, &str, &'static str)> {
    for (pattern, id, dir) in [
        (MANUAL, "manual", "SAVEDATASARC0000"),
        (AUTO, "autosave", "sce_sdmemory"),
    ] {
        if let Some(prefix) = name.strip_suffix(pattern) {
            if prefix.is_empty() || prefix.ends_with('/') {
                return Some((id, prefix, dir));
            }
        }
    }
    None
}

// The ZIP library indexes entries by name. Check the raw directory count so
// duplicate entries cannot be silently dropped while making an edited copy.
fn check_eocd(bytes: &[u8], count: usize) -> Checked<()> {
    let field = |p: usize| u16::from_le_bytes([bytes[p], bytes[p + 1]]);
    let start = bytes.len().saturating_sub(22 + u16::MAX as usize);
    if bytes.len() >= 22 {
        for p in (start..=bytes.len() - 22).rev() {
            if bytes[p..].starts_with(b"PK\x05\x06")
                && p + 22 + usize::from(field(p + 20)) == bytes.len()
            {
                if field(p + 4) == 0
                    && field(p + 6) == 0
                    && field(p + 8) == field(p + 10)
                    && usize::from(field(p + 10)) == count
                    && count > 0
                    && count <= 4096
                {
                    return Ok(());
                }
                break;
            }
        }
    }
    Err("The ZIP has duplicate entries, multiple volumes, or an unsupported directory.".into())
}

struct StoryMember {
    id: &'static str,
    entry: String,
    bytes: Vec<u8>,
}

struct ZipIndex {
    fixed_terminator_folders: BTreeSet<String>,
    ownership: BTreeMap<String, serde_json::Value>,
    profiles: Vec<crate::profiles::ProfileSummary>,
    title_id: Option<String>,
    stories: Vec<StoryMember>,
    members: BTreeMap<String, Hash>,
}

fn read_manifest(name: &str, bytes: &[u8], folder: &str, title: &mut Option<String>) -> Checked<serde_json::Value> {
    let manifest: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("Invalid {name}: {e}"))?;
    let dir = folder.rsplit('/').next().and_then(|name| name.strip_prefix("sdimg_"));
    if dir.is_some_and(|d| matches!(d, "SAVEDATASARC0000" | "sce_sdmemory")) &&
        (manifest["platform"] != "PS5" || manifest["title_id"].as_str().is_none() || manifest["save_directory"].as_str() != dir) {
        return Err(format!("The manifest for {folder} does not match the supported PS5 title and slot.").into());
    }
    if let Some(id) = manifest["title_id"].as_str() {
        if manifest["platform"] != "PS5" { return Err(format!("Unsupported platform in {name}.").into()); }
        region::record_title(title, id)?;
    }
    Ok(manifest)
}

// A profile-only download may wrap either the two raw files or their full
// sdimg directories. Normalize only those known payload names to a common root.
fn profile_location(name: &str) -> Option<(&str, &'static str)> {
    let (parent, file) = name.rsplit_once('/').unwrap_or(("", name));
    let canonical = crate::fileset::canonical_loose_name(file)?;
    let expected = match canonical {
        "Player" => "sdimg_SAVEDATAPlayer",
        "SettingsProfileSettings" => "sdimg_SAVEDATASettingsProfileSettings",
        _ => return None,
    };
    let (outer, folder) = parent.rsplit_once('/').unwrap_or(("", parent));
    if folder.eq_ignore_ascii_case(expected) {
        Some((outer, canonical))
    } else if folder.to_ascii_lowercase().starts_with("sdimg_") {
        None
    } else {
        Some((parent, canonical))
    }
}

// A ZIP made from Export files has its payloads in one directory. Keep their
// exact names for writing the edited copy, including numbered download names.
fn flat_story_location(name: &str) -> Option<(&'static str, &str)> {
    let (parent, file) = name.rsplit_once('/').unwrap_or(("", name));
    if parent.split('/').any(|part| part.to_ascii_lowercase().starts_with("sdimg_")) {
        return None;
    }
    let id = match crate::fileset::canonical_loose_name(file)? {
        "SARC0000" => "manual",
        "memory.dat" => "autosave",
        _ => return None,
    };
    Some((id, &name[..name.len() - file.len()]))
}

fn workspace_profile(name: &str, root: &str, loose_names: bool) -> Option<&'static str> {
    let (outer, file) = profile_location(name)?;
    if outer == root.trim_end_matches('/')
        && (loose_names || name == format!("{root}sdimg_SAVEDATA{file}/{file}")) {
        Some(file)
    } else {
        None
    }
}

fn index_zip(bytes: &[u8]) -> Checked<ZipIndex> {
    index_selected_zip(bytes, false)
}

fn index_selected_zip(bytes: &[u8], allow_profiles_only: bool) -> Checked<ZipIndex> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    check_eocd(bytes, archive.len())?;
    let mut members = BTreeMap::new();
    let mut saves = Vec::new();
    let mut profiles = BTreeMap::new();
    let story = archive.file_names().find_map(|name| identify(name).map(|(_, prefix, _)| prefix.to_owned()));
    let structured = story.is_some();
    let story = story.or_else(|| archive.file_names()
        .find_map(|name| flat_story_location(name).map(|(_, prefix)| prefix.to_string())));
    let profiles_only = story.is_none();
    let root = if let Some(root) = story {
        root
    } else if allow_profiles_only {
        let roots: BTreeSet<_> = archive.file_names().filter_map(|name| profile_location(name).map(|(outer, _)| outer)).collect();
        if roots.len() > 1 {
            return Err("The ZIP contains profiles from multiple save sets. Open one set at a time.".into());
        }
        let outer = roots.first().ok_or("The ZIP does not contain a recognized story save or profile file.")?;
        if outer.is_empty() { String::new() } else { format!("{outer}/") }
    } else {
        return Err("The ZIP does not contain a supported decrypted manual save or autosave.".into());
    };
    let loose_names = profiles_only || archive.file_names().any(|name|
        flat_story_location(name).is_some_and(|(_, prefix)| prefix == root));
    let folders: BTreeSet<String> = [MANUAL, AUTO, "sdimg_SAVEDATAPlayer/Player",
            "sdimg_SAVEDATASettingsProfileSettings/SettingsProfileSettings"]
        .iter().filter_map(|entry| {
            let path = format!("{root}{entry}");
            archive.index_for_name(&path)?;
            Some(path.rsplit_once('/').unwrap().0.to_owned())
        }).collect();
    let mut size = 0u64;
    let mut title_id = None;
    let mut ownership = BTreeMap::new();
    let mut fixed_terminator_folders = BTreeSet::new();
    for i in 0..archive.len() {
        let file = archive.by_index(i)?;
        let name = file.name().to_string();
        if !safe_name(&name) || file.is_symlink() || file.name_raw() != name.as_bytes() {
            return Err("The ZIP contains an unsupported path or link.".into());
        }
        let length = file.size();
        if length > MAX_MEMBER || length > MAX_EXPANDED - size {
            return Err("The ZIP exceeds the editor's supported size.".into());
        }
        size += length;
        // Read to EOF to verify each member's decompression and CRC.
        let data = read_limited(file, length)?;
        if data.len() as u64 != length {
            return Err(format!("Invalid ZIP member length for {name}.").into());
        }
        members.insert(name.clone(), Sha256::digest(&data).into());
        let story = identify(&name).map(|(id, prefix, _)| (id, prefix))
            .or_else(|| flat_story_location(&name).filter(|(_, prefix)| !structured || *prefix == root));
        if let Some((id, current_prefix)) = story {
            if root != current_prefix
                || saves.iter().any(|save: &StoryMember| save.id == id)
            {
                return Err("The ZIP contains multiple save sets. Open one set at a time.".into());
            }
            saves.push(StoryMember { id, entry: name, bytes: data });
        } else if let Some(file_name) = workspace_profile(&name, &root, loose_names) {
            match crate::profiles::inspect_bytes(file_name, &data) {
                Ok(summary) => {
                    if profiles.insert(file_name, summary).is_some() {
                        return Err(format!("The ZIP contains two copies of the {file_name} profile. Choose one copy.").into());
                    }
                }
                Err(why) if profiles_only => return Err(format!("{file_name}: {why}").into()),
                Err(_) => {} // Keep unrecognized companions verbatim in a story workspace.
            }
        } else if let Some(folder) = name.strip_suffix("/chives.dat").filter(|f| folders.contains(*f)) {
            let payload = match folder.rsplit('/').next() {
                Some("sdimg_sce_sdmemory") => Some("memory.dat"),
                Some("sdimg_SAVEDATASARC0000") => Some("SARC0000"),
                _ => None,
            };
            if payload.and_then(|p| original_decoded_length(&data, p)).is_some_and(|n| n % 16 != 0) {
                fixed_terminator_folders.insert(folder.to_owned());
            }
        } else if name.strip_suffix("/sce_sys/param.sfo").is_some_and(|f| folders.contains(f)) {
            if let Some(id) = region::sfo_title(&data)? { region::record_title(&mut title_id, id)?; }
        } else if let Some(folder) = name.strip_suffix("/chives.json").filter(|f| folders.contains(*f)) {
            let mut manifest = read_manifest(&name, &data, folder, &mut title_id)?;
            if let Some(records) = manifest.get_mut("ownership") {
                ownership.insert(folder.to_owned(), records.take());
            }
        }
    }
    saves.sort_by_key(|s| s.id != "manual");
    let profiles = profiles.into_values().collect();
    Ok(ZipIndex { fixed_terminator_folders, ownership, profiles, title_id, stories: saves, members })
}

const SLOT_COMPANIONS: [&str; 4] = [
    "chives.json", "chives.dat", "sce_sys/keystone", "sce_sys/param.sfo",
];

fn slot_export_issue(
    folder: &str,
    members: &BTreeMap<String, Hash>,
    ownership: Option<&serde_json::Value>,
) -> Option<String> {
    let missing = |path: &str| format!("The original slot folder is missing {path}.");
    for name in SLOT_COMPANIONS {
        if !members.contains_key(&format!("{folder}/{name}")) { return Some(missing(name)); }
    }
    let invalid = || Some("The slot manifest contains an unreadable ownership list.".into());
    let Some(ownership) = ownership else { return None; };
    let Some(entries) = ownership.as_array() else { return invalid(); };
    for entry in entries {
        let Some(path) = entry.get("path").and_then(|v| v.as_str()) else { return invalid(); };
        if !safe_name(path) { return invalid(); }
        let name = format!("{folder}/{}", path.trim_end_matches('/'));
        // Some exports list a directory without a trailing slash or separate ZIP entry.
        let prefix = format!("{name}/");
        if (!path.ends_with('/') && members.contains_key(&name))
            || members.range(prefix.clone()..).next().is_some_and(|(next, _)| next.starts_with(&prefix)) {
            continue;
        }
        return Some(missing(path));
    }
    None
}

fn parse_zip(bytes: &[u8]) -> Checked<Package> {
    package_from_index(index_zip(bytes)?)
}

fn package_from_index(index: ZipIndex) -> Checked<Package> {
    let ZipIndex { fixed_terminator_folders, ownership, profiles, title_id, stories, members } = index;
    if stories.iter().any(|story| story.bytes.starts_with(b"ASAV")) {
        if !stories.iter().all(|story| story.bytes.starts_with(b"ASAV")) {
            return Err("This ZIP mixes packed and decoded story slots. Open one consistent export.".into());
        }
        if stories.iter().any(|s| identify(&s.entry).is_none()) {
            return Err("These loose story files are packed. Extract the ZIP, choose Open folder, then select its original decoded ZIP.".into());
        }
        return Err(format!("{PACKED_PREFIX} Select the original decoded ZIP from the same save export.").into());
    }
    let saves = stories.into_iter()
        .map(|story| {
            let folder = identify(&story.entry).and_then(|_| story.entry.rsplit_once('/').map(|(folder, _)| folder));
            let issue = match folder {
                Some(folder) => slot_export_issue(folder, &members, ownership.get(folder)),
                None => Some("Loose story files need their original slot folder and metadata for a one-slot ZIP.".into()),
            };
            let original_fixed = folder.is_some_and(|folder| fixed_terminator_folders.contains(folder));
            if title_id.as_deref().is_some_and(|id| !matches!(id,"PPSA01547" | "PPSA38500")) {
                region::verify_new_title(&Jsav::parse(&story.bytes)?)?;
            }
            let mut save = Save::open(story.id, story.entry, story.bytes)?;
            save.fixed_terminator |= original_fixed;
            save.slot.can_export_slot = issue.is_none();
            save.slot.slot_export_issue = issue;
            Ok(save)
        })
        .collect::<Checked<Vec<_>>>()?;
    Ok(Package {
        profiles,
        title_id,
        zipped: true,
        saves,
        members,
    })
}

fn raw_slot(name: &Path) -> &'static str {
    match name.file_name().and_then(|s| s.to_str()).and_then(crate::fileset::canonical_loose_name) {
        Some("memory.dat") => "autosave",
        Some("SARC0000") => "manual",
        _ => "raw",
    }
}

impl Package {
    fn parse(bytes: &[u8], name: &Path) -> Checked<Self> {
        if bytes.starts_with(b"JSAV") {
            let save = Save::open(raw_slot(name), String::new(), bytes.to_vec())?;
            return Ok(Self {
                profiles: Vec::new(),
                title_id: None,
                zipped: false,
                saves: vec![save],
                members: BTreeMap::new(),
            });
        }
        if bytes.starts_with(b"PK\x03\x04") {
            return parse_zip(bytes);
        }
        if bytes.starts_with(b"ASAV") {
            return Err("This standalone story file is packed. Open its full ZIP and select the matching decoded export.".into());
        }
        Err("Open a decrypted GTA VI ZIP, SARC0000, or memory.dat file.".into())
    }
    fn report(&self, hash: String, changed: Vec<String>) -> Report {
        Report {
            title_id: self.title_id.clone(),
            profiles: self.profiles.clone(),
            zipped: self.zipped,
            slots: self.saves.iter().map(|s| s.slot.clone()).collect(),
            changed,
            fingerprint: hash,
            packed_fingerprint: None,
        }
    }
}

pub fn inspect(input: &Path) -> Result<Report, String> {
    let inspect_file = || -> Checked<Report> {
        let bytes = read_limited(File::open(input)?, MAX_INPUT)?;
        let package = if bytes.starts_with(b"PK\x03\x04") {
            package_from_index(index_selected_zip(&bytes, true)?)?
        } else {
            Package::parse(&bytes, input)?
        };
        Ok(package.report(fingerprint(&bytes), Vec::new()))
    };
    inspect_file().map_err(|e| e.to_string())
}

// The supported ASAV v1 header counts the 0x170-byte header in its expanded size.
// The physical span can be shorter than the containing member (a padded autosave).
fn expanded_story_size(packed: &[u8]) -> Checked<usize> {
    const HEADER: usize = 0x170;
    if packed.len() < HEADER
        || &packed[..4] != b"ASAV"
        || &packed[4..16] != [1, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0]
    {
        return Err("Unsupported packed GTA VI story header.".into());
    }
    let word = |at: usize| u32::from_le_bytes(packed[at..at + 4].try_into().unwrap()) as usize;
    let stored_span = u64::from_le_bytes(packed[0x168..HEADER].try_into().unwrap());
    let packed_end = word(0x18);
    if word(0x14) != HEADER
        || packed_end <= HEADER
        || packed_end as u64 > stored_span
        || stored_span > packed.len() as u64
        || word(0x1c) <= HEADER
    {
        return Err("Invalid packed GTA VI story lengths.".into());
    }
    Ok(word(0x1c) - HEADER)
}

// The expanded size in the original packed story distinguishes aligned saves
// from fixed five-byte footers when an edit temporarily lands on a 16-byte boundary.
fn original_decoded_length(sidecar: &[u8], filename: &str) -> Option<usize> {
    let mut data = sidecar.strip_prefix(b"SLAYER1\0\x01\0\0\0")?;
    data = data.strip_prefix(&(filename.len() as u32).to_le_bytes())?;
    data = data.strip_prefix(filename.as_bytes())?;
    let size = u64::from_le_bytes(data.get(..8)?.try_into().ok()?);
    let packed = data.get(8..)?;
    if size != packed.len() as u64 { return None; }
    expanded_story_size(packed).ok()
}

// A single-record SLAYER1 sidecar names the original file and stores all of its
// bytes, including the zero-padded tail of an autosave. Hash the complete frame,
// so a prefix, an unrelated archive member, or a truncated match cannot pass.
fn original_sidecar_hash(name: &str, packed: &[u8]) -> Hash {
    let mut hash = Sha256::new();
    hash.update(b"SLAYER1\0");
    hash.update(1u32.to_le_bytes());
    hash.update((name.len() as u32).to_le_bytes());
    hash.update(name.as_bytes());
    hash.update((packed.len() as u64).to_le_bytes());
    hash.update(packed);
    hash.finalize().into()
}

fn match_original(packed: &[u8], reference: &Save, members: &BTreeMap<String, Hash>) -> Checked<()> {
    let id = &reference.slot.id;
    let expected_size = expanded_story_size(packed).map_err(|e| format!("{id} slot: {e}"))?;
    if identify(&reference.entry).is_none() {
        return Err(format!("The decoded {id} reference needs its original slot folder and chives.dat companion.").into());
    }
    let (folder, name) = reference.entry.rsplit_once('/').ok_or("Missing decoded slot folder.")?;
    let original = members.get(&format!("{folder}/chives.dat")).ok_or_else(|| {
        format!("The decoded {id} slot is missing its original chives.dat companion.")
    })?;
    if *original != original_sidecar_hash(name, packed) {
        return Err(format!("The decoded {id} slot contains a different packed original. Select the decoded ZIP for this save.").into());
    }
    if reference.bytes.len() != expected_size {
        return Err(format!("The {id} slot's decoded length does not match its packed header. Select the original, unedited decoded ZIP.").into());
    }
    Ok(())
}

struct PairedArchives {
    packed_bytes: Vec<u8>,
    decoded_bytes: Vec<u8>,
    packed_members: BTreeMap<String, Hash>,
    decoded: Package,
    packed_prefix: String,
    decoded_prefix: String,
    folders: Vec<String>,
    packed_fingerprint: String,
    decoded_fingerprint: String,
}

fn checked_fingerprint(bytes: &[u8], expected: Option<&str>, source: &str) -> Checked<String> {
    let actual = fingerprint(bytes);
    if expected.is_some_and(|previous| previous != actual) {
        return Err(format!("The {source} input has changed since it was opened. Open the pair again.").into());
    }
    Ok(actual)
}

impl PairedArchives {
    fn open(
        packed_zip: &Path,
        decoded_zip: &Path,
        expected_decoded: Option<&str>,
        expected_packed: Option<&str>,
    ) -> Checked<Self> {
        let packed_bytes = read_limited(File::open(packed_zip)?, MAX_INPUT)?;
        let packed_fingerprint = checked_fingerprint(&packed_bytes, expected_packed, "packed")?;
        let packed = index_zip(&packed_bytes)?;
        if packed.stories.iter().any(|s| identify(&s.entry).is_none()) {
            return Err("Extract the packed ZIP, choose Open folder, then select its original decoded ZIP.".into());
        }
        let decoded_bytes = read_limited(File::open(decoded_zip)?, MAX_INPUT)?;
        let decoded_fingerprint = checked_fingerprint(&decoded_bytes, expected_decoded, "decoded")?;
        let mut decoded = parse_zip(&decoded_bytes).map_err(|error| {
            format!("Choose the original decoded ZIP with its JSAV story files and chives.dat companions. {error}")
        })?;
        if let (Some(a), Some(b)) = (&packed.title_id, &decoded.title_id) {
            if a != b { return Err("The packed and decoded exports have different PS5 title IDs.".into()); }
        }
        let mut folders = Vec::new();
        for original in &packed.stories {
            let reference = decoded.saves.iter().find(|s| s.slot.id == original.id)
                .ok_or_else(|| format!("The decoded reference is missing the selected {} slot.", original.id))?;
            match_original(&original.bytes, reference, &decoded.members)?;
            let (_, _, directory) = identify(&reference.entry).unwrap();
            folders.push(format!("sdimg_{directory}/"));
        }
        // A reference can hold more slots than the user's current export.
        // Report and publish only those selected in the current packed file.
        decoded.saves.retain(|s| packed.stories.iter().any(|p| p.id == s.slot.id));
        decoded.profiles = packed.profiles;
        // index_zip requires a nonempty set of slots sharing one outer prefix.
        let packed_prefix = identify(&packed.stories[0].entry).unwrap().1.to_owned();
        let decoded_prefix = identify(&decoded.saves[0].entry).unwrap().1.to_owned();
        Ok(Self {
            packed_bytes,
            decoded_bytes,
            packed_members: packed.members,
            decoded,
            packed_prefix,
            decoded_prefix,
            folders,
            packed_fingerprint,
            decoded_fingerprint,
        })
    }

    fn story_relative<'a>(&self, name: &'a str, prefix: &str) -> Option<&'a str> {
        let relative = name.strip_prefix(prefix)?;
        self.folders.iter().any(|dir| relative.starts_with(dir)).then_some(relative)
    }

    /// Keep unrelated files from the user's current export. Each matched story
    /// folder is taken as a unit from the decoded ZIP so its sidecars and save
    /// always travel together, even when the two archives use different roots.
    fn merged_bytes(&self, output: &Path) -> Checked<Vec<u8>> {
        let mut stage = new_stage(output)?;
        let mut expected_members = BTreeMap::new();
        let mut current = ZipArchive::new(Cursor::new(&self.packed_bytes))?;
        let mut reference = ZipArchive::new(Cursor::new(&self.decoded_bytes))?;
        {
            let mut writer = ZipWriter::new(stage.as_file_mut());
            writer.set_raw_comment(current.comment().to_vec().into_boxed_slice());
            for index in 0..current.len() {
                let file = current.by_index(index)?;
                if self.story_relative(file.name(), &self.packed_prefix).is_none() {
                    expected_members.insert(file.name().to_string(), self.packed_members[file.name()]);
                    writer.raw_copy_file(file)?;
                }
            }
            for index in 0..reference.len() {
                let file = reference.by_index(index)?;
                if let Some(relative) = self.story_relative(file.name(), &self.decoded_prefix) {
                    let destination = format!("{}{relative}", self.packed_prefix);
                    expected_members.insert(destination.clone(), self.decoded.members[file.name()]);
                    writer.raw_copy_file_rename(file, destination)?;
                }
            }
            writer.finish()?;
        }
        let bytes = read_stage(&mut stage)?;
        if index_zip(&bytes)?.members != expected_members {
            return Err("The combined ZIP failed its member verification. No copy was published.".into());
        }
        Ok(bytes)
    }
}

/// Match every packed story slot to its embedded original in the decoded ZIP.
/// Reports include both source fingerprints for checking later exports.
pub fn inspect_paired(packed_zip: &Path, decoded_zip: &Path) -> Result<Report, String> {
    let pair = PairedArchives::open(packed_zip, decoded_zip, None, None).map_err(|e| e.to_string())?;
    let mut report = pair.decoded.report(pair.decoded_fingerprint, Vec::new());
    report.packed_fingerprint = Some(pair.packed_fingerprint);
    Ok(report)
}

fn choose<'a>(saves: &'a [Save], scope: &str) -> Checked<Vec<&'a Save>> {
    let wanted: &[&str] = match scope {
        "manual" => &["manual"],
        "autosave" => &["autosave"],
        "both" => &["manual", "autosave"],
        "raw" => &["raw"],
        _ => return Err("Select one of the slots available for this input.".into()),
    };
    wanted
        .iter()
        .map(|id| {
            saves
                .iter()
                .find(|s| s.slot.id == *id)
                .ok_or_else(|| format!("The input does not contain the {id} slot.").into())
        })
        .collect()
}

fn write_zip(bytes: &[u8], target: &mut File, changed: &BTreeMap<String, Vec<u8>>) -> Checked<()> {
    let mut input = ZipArchive::new(Cursor::new(bytes))?;
    let mut writer = ZipWriter::new(target);
    writer.set_raw_comment(input.comment().to_vec().into_boxed_slice());
    for i in 0..input.len() {
        let file = input.by_index(i)?;
        if let Some(updated) = changed.get(file.name()) {
            writer.start_file(file.name(), file.options())?;
            writer.write_all(updated)?;
        } else {
            writer.raw_copy_file(file)?;
        }
    }
    writer.finish()?;
    Ok(())
}

fn check_destination(output: &Path) -> Checked<()> {
    if output.try_exists()? {
        return Err("Choose a new filename. The selected destination already exists.".into());
    }
    Ok(())
}

fn read_for_export(input: &Path, output: &Path, expected: Option<&str>) -> Checked<Vec<u8>> {
    check_destination(output)?;
    let bytes = read_limited(File::open(input)?, MAX_INPUT)?;
    if expected.is_some_and(|hash| hash != fingerprint(&bytes)) {
        return Err("The input has changed since it was opened. Open it again to review its current values.".into());
    }
    Ok(bytes)
}

fn new_stage(output: &Path) -> Checked<tempfile::NamedTempFile> {
    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(tempfile::NamedTempFile::new_in(dir)?)
}

fn read_stage(stage: &mut tempfile::NamedTempFile) -> Checked<Vec<u8>> {
    stage.as_file_mut().flush()?;
    stage.as_file().sync_all()?;
    read_limited(File::open(stage.path())?, MAX_INPUT)
}

fn publish_stage(stage: tempfile::NamedTempFile, output: &Path) -> Checked<()> {
    stage
        .persist_noclobber(output)
        .map_err(|e| format!("Could not create the new copy: {}", e.error))?;
    Ok(())
}

fn make_copy(
    input: &Path,
    output: &Path,
    changes: &[Change],
    expected: Option<&str>,
) -> Checked<Report> {
    let bytes = read_for_export(input, output, expected)?;
    edit_bytes(&bytes, input, output, changes)
}

fn edit_bytes(bytes: &[u8], input: &Path, output: &Path, changes: &[Change]) -> Checked<Report> {
    let mut source = Package::parse(bytes, input)?;
    let mut replacements = BTreeMap::new();
    let mut changed = Vec::new();
    if changes.is_empty() || changes.len() > 2048 {
        return Err("Select between 1 and 2,048 changes for one export.".into());
    }
    let mut plans = BTreeMap::<String, Vec<&Change>>::new();
    let mut seen = BTreeSet::new();
    let mut incoming_vehicles = BTreeSet::new();
    for change in changes {
        for save in choose(&source.saves, &change.scope)? {
            if !seen.insert((&save.slot.id, &change.category, &change.key)) {
                return Err("A field is listed twice for the same save slot.".into());
            }
            let field = save
                .slot
                .sections
                .get(&change.category)
                .and_then(|s| s.fields.iter().find(|f| f.key == change.key))
                .ok_or_else(|| {
                    format!(
                        "The requested {} field is unavailable in the {} slot.",
                        change.category, save.slot.id
                    )
                })?;
            if field.value != change.value {
                field.validate(&change.value)?;
                // An add is normally idempotent. After a replacement introduces
                // the same model, that behavior would silently consume the add.
                if change.category == "cars" {
                    let model = match change.key.strip_prefix("model-") {
                        Some(model) => Some(model),
                        None if change.key.starts_with("replace-") => change.value.strip_prefix("model-"),
                        None => None,
                    };
                    if model.is_some_and(|id| !incoming_vehicles.insert((&save.slot.id, id))) {
                        return Err(format!("Two vehicle changes request the same incoming model in the {} slot.", save.slot.id).into());
                    }
                }
                plans.entry(save.slot.id.clone()).or_default().push(change);
            }
        }
    }
    for save in &source.saves {
        let Some(plan) = plans.get(&save.slot.id) else {
            continue;
        };
        let mut updated = save.bytes.clone();
        for change in plan {
            updated = content::apply(&updated, change)
                .map_err(|e| format!("{} / {}: {e}", save.slot.id, change.category))?;
        }
        if updated != save.bytes {
            if save.fixed_terminator && updated.len() % 16 == 0 {
                Jsav::keep_fixed_terminator(&mut updated)?;
            }
            changed.push(save.slot.id.clone());
            replacements.insert(save.entry.clone(), updated);
        }
    }
    let mut stage = new_stage(output)?;
    if replacements.is_empty() {
        stage.write_all(bytes)?;
    } else if source.zipped {
        write_zip(bytes, stage.as_file_mut(), &replacements)?;
    } else {
        stage.write_all(&replacements[""])?;
    }
    let saved = read_stage(&mut stage)?;
    let actual = Package::parse(&saved, output)?;
    for (entry, new_bytes) in &replacements {
        if source.zipped {
            source
                .members
                .insert(entry.clone(), Sha256::digest(new_bytes).into());
        }
    }
    if actual.members != source.members || actual.saves.len() != source.saves.len() {
        return Err(
            "Verification found a missing or changed ZIP member. No copy was published.".into(),
        );
    }
    for (old, new) in source.saves.iter().zip(&actual.saves) {
        let expected = replacements.get(&old.entry).unwrap_or(&old.bytes);
        // One control can update another (e.g. all bottles and an individual bottle).
        // Verify even requested values that originally matched and needed no write.
        for change in changes.iter().filter(|c| c.scope == old.slot.id || c.scope == "both") {
            let field = new.slot.sections.get(&change.category)
                .and_then(|s| s.fields.iter().find(|f| f.key == change.key));
            if !field.is_some_and(|f| f.value == change.value) {
                return Err(format!(
                    "{} / {} did not retain the requested value on read-back. Check for overlapping changes. No copy was published.",
                    old.slot.id, change.key
                ).into());
            }
        }
        if (source.zipped && old.slot.id != new.slot.id) || &new.bytes != expected {
            return Err("The saved copy failed verification. No copy was published.".into());
        }
    }
    let report = actual.report(fingerprint(&saved), changed);
    publish_stage(stage, output)?;
    Ok(report)
}

/// Package the currently stored bytes of one story slot, keeping the canonical
/// sdimg directory at the ZIP root. These are still decrypted save files.
pub fn export_slot(
    input: &Path,
    output: &Path,
    id: &str,
    expected: Option<&str>,
) -> Result<Report, String> {
    package_slot(input, output, id, expected).map_err(|error| error.to_string())
}

fn package_slot(input: &Path, output: &Path, id: &str, expected: Option<&str>) -> Checked<Report> {
    let bytes = read_for_export(input, output, expected)?;
    package_slot_bytes(&bytes, output, id)
}

fn package_slot_bytes(bytes: &[u8], output: &Path, id: &str) -> Checked<Report> {
    if !matches!(id, "manual" | "autosave") {
        return Err("Select one manual or autosave slot per package.".into());
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(
            "A one-slot ZIP needs the full decrypted save ZIP with its original slot metadata."
                .into(),
        );
    }
    let source = parse_zip(bytes)?;
    let save = source
        .saves
        .iter()
        .find(|s| s.slot.id == id)
        .ok_or_else(|| format!("The source ZIP does not contain the {id} slot."))?;
    if let Some(issue) = &save.slot.slot_export_issue {
        return Err(format!("{issue} Open the complete decrypted {id} export.").into());
    }
    let (_, outer, dir) = identify(&save.entry).ok_or("Unrecognized slot directory")?;
    let folder = format!("sdimg_{dir}/");
    let expected_members: BTreeMap<String, Hash> = source
        .members
        .iter()
        .filter_map(|(name, hash)| {
            let relative = name.strip_prefix(outer)?;
            relative
                .starts_with(&folder)
                .then(|| (relative.to_owned(), *hash))
        })
        .collect();
    let mut stage = new_stage(output)?;
    let mut archive = ZipArchive::new(Cursor::new(&bytes))?;
    {
        let mut writer = ZipWriter::new(stage.as_file_mut());
        for i in 0..archive.len() {
            let file = archive.by_index(i)?;
            let Some(relative) = file.name().strip_prefix(outer) else {
                continue;
            };
            if expected_members.contains_key(relative) {
                let name = relative.to_owned();
                writer.raw_copy_file_rename(file, name)?;
            }
        }
        writer.finish()?;
    }
    let saved = read_stage(&mut stage)?;
    let reopened = parse_zip(&saved)?;
    if reopened.members != expected_members
        || reopened.saves.len() != 1
        || reopened.saves[0].slot != save.slot
        || reopened.saves[0].bytes != save.bytes
        || reopened.saves[0].entry != save.entry[outer.len()..]
    {
        return Err("The one-slot ZIP failed content verification. No file was published.".into());
    }
    let report = reopened.report(fingerprint(&saved), Vec::new());
    publish_stage(stage, output)?;
    Ok(report)
}

fn publish_workspace(bytes: &[u8], output: &Path, changes: &[Change]) -> Checked<Report> {
    if !changes.is_empty() {
        return edit_bytes(bytes, Path::new("workspace.zip"), output, changes);
    }
    let mut stage = new_stage(output)?;
    stage.write_all(bytes)?;
    let saved = read_stage(&mut stage)?;
    if saved != bytes {
        return Err("The unedited workspace did not match on read-back.".into());
    }
    let report = parse_zip(&saved)?.report(fingerprint(&saved), Vec::new());
    publish_stage(stage, output)?;
    Ok(report)
}

/// Export edits from a pair into one decoded workspace. The current export
/// supplies player/profile data and other unrelated files.
pub fn export_paired_changes(
    packed_zip: &Path,
    decoded_zip: &Path,
    output: &Path,
    changes: &[Change],
    expected_decoded: Option<&str>,
    expected_packed: Option<&str>,
) -> Result<Report, String> {
    let export = || -> Checked<Report> {
        check_destination(output)?;
        let pair = PairedArchives::open(packed_zip, decoded_zip, expected_decoded, expected_packed)?;
        let bytes = pair.merged_bytes(output)?;
        publish_workspace(&bytes, output, changes)
    };
    export().map_err(|e| e.to_string())
}

/// A paired single-slot export includes only the chosen decoded story folder.
pub fn export_paired_slot(
    packed_zip: &Path,
    decoded_zip: &Path,
    output: &Path,
    id: &str,
    expected_decoded: Option<&str>,
    expected_packed: Option<&str>,
) -> Result<Report, String> {
    let export = || -> Checked<Report> {
        check_destination(output)?;
        let pair = PairedArchives::open(packed_zip, decoded_zip, expected_decoded, expected_packed)?;
        if !pair.decoded.saves.iter().any(|save| save.slot.id == id) {
            return Err("This slot is absent from the selected packed export.".into());
        }
        package_slot_bytes(&pair.decoded_bytes, output, id)
    };
    export().map_err(|e| e.to_string())
}

pub fn export_checked(
    input: &Path,
    output: &Path,
    scope: &str,
    new_bank: u64,
    expected_fingerprint: Option<&str>,
) -> Result<Report, String> {
    export_changes(
        input,
        output,
        &[Change {
            scope: scope.into(),
            category: "bank".into(),
            key: "checking".into(),
            value: new_bank.to_string(),
        }],
        expected_fingerprint,
    )
}

pub fn export_changes(
    input: &Path,
    output: &Path,
    changes: &[Change],
    expected: Option<&str>,
) -> Result<Report, String> {
    make_copy(input, output, changes, expected).map_err(|e| e.to_string())
}

pub fn export(input: &Path, output: &Path, scope: &str, new_bank: u64) -> Result<Report, String> {
    export_checked(input, output, scope, new_bank, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_zip_normalizes_one_save_root_and_ignores_unrelated_roles() {
        for (name, outer, role) in [
            ("Player", "", "Player"),
            ("backup/Player (2)", "backup", "Player"),
            ("backup/sdimg_SAVEDATASettingsProfileSettings/SettingsProfileSettings", "backup", "SettingsProfileSettings"),
        ] {
            assert_eq!(profile_location(name), Some((outer, role)));
        }
        assert_eq!(profile_location("sdimg_sce_sdmemory/Player"), None);
        assert_eq!(profile_location("sdimg_SAVEDATAPlayer/other"), None);

        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("profiles.zip");
        let mut player = vec![0u8; 0x172];
        player[..4].copy_from_slice(b"ASAV");
        for (at, value) in [(4,1u32),(8,3),(12,1),(20,0x170),(0x1c,0x172),(0x168,0x172)] {
            player[at..at+4].copy_from_slice(&value.to_le_bytes());
        }
        player[0x128..0x12e].copy_from_slice(b"Player");
        let write = |entries: &[&str]| {
            let mut writer = ZipWriter::new(File::create(&file).unwrap());
            for entry in entries {
                writer.start_file(*entry, zip::write::SimpleFileOptions::default()).unwrap();
                writer.write_all(&player).unwrap();
            }
            writer.finish().unwrap();
        };
        write(&["bundle/sdimg_SAVEDATAPlayer/Player"]);
        let report = inspect(&file).unwrap();
        assert!(report.slots.is_empty());
        assert_eq!(report.profiles[0].name, "Player");
        assert!(parse_zip(&std::fs::read(&file).unwrap()).is_err());
        write(&["Player","Player (2)"]);
        assert!(inspect(&file).unwrap_err().contains("two copies"));
        write(&["one/Player","two/Player"]);
        assert!(inspect(&file).unwrap_err().contains("multiple save sets"));
    }

    #[test]
    fn flat_story_zips_reopen_exported_payloads_and_reject_ambiguous_roots() {
        let mut jsav = b"JSAV\x03\0\0\0\0\0\0\0\0\0\0\0".to_vec();
        jsav.extend_from_slice(b"{\"CodeSaveBlocks\":[\r\n],\r\n\"ScriptSaveBlocks\":[\r\n]\r\n}");
        jsav.resize((jsav.len() + 16) & !15, 0);
        let make_zip = |names: &[&str]| {
            let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
            for name in names {
                writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                writer.write_all(&jsav).unwrap();
            }
            writer.finish().unwrap().into_inner()
        };
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("story.zip");
        for names in [
            vec!["memory.dat", "SARC0000"],
            vec!["my saves/memory (4).dat", "my saves/SARC0000_edited"],
            vec!["my saves/memory.dat", "my saves/sdimg_SAVEDATASARC0000/SARC0000"],
        ] {
            std::fs::write(&path, make_zip(&names)).unwrap();
            let report = inspect(&path).unwrap();
            assert_eq!(report.slots.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["manual", "autosave"]);
            assert!(report.slots.iter().all(|s| !s.can_export_slot));
            let dir = export_loose_directory(&path, temp.path(), Some(&report.fingerprint)).unwrap();
            for role in ["SARC0000", "memory.dat"] {
                assert_eq!(std::fs::read(dir.join(role)).unwrap(), jsav);
            }
            let output = temp.path().join("slot.zip");
            assert!(export_slot(&path, &output, "autosave", None).unwrap_err().contains("original slot folder"));
            assert!(!output.exists());
        }
        for names in [
            ["one/memory.dat", "two/SARC0000"],
            ["set/memory.dat", "set/memory (4).dat"],
            ["set/memory.dat", "set/sdimg_sce_sdmemory/memory.dat"],
        ] {
            std::fs::write(&path, make_zip(&names)).unwrap();
            assert!(inspect(&path).unwrap_err().contains("multiple save sets"));
        }
    }

    #[test]
    fn single_slot_packaging_requires_manifest_files_and_accepts_implicit_directories() {
        let folder = "sdimg_SAVEDATASARC0000";
        let ownership = serde_json::json!([
            {"path":"sce_sys"},{"path":"sce_sys/icon0.png"},{"path":"SARC0000"}
        ]);
        let mut entries: BTreeMap<_, _> = SLOT_COMPANIONS.into_iter().chain(["SARC0000"])
            .map(|entry| (format!("{folder}/{entry}"),[0u8;32])).collect();
        assert_eq!(slot_export_issue(folder,&entries,None),None);
        assert!(slot_export_issue(folder,&entries,Some(&ownership)).unwrap().contains("icon0.png"));
        entries.insert(format!("{folder}/sce_sys/icon0.png"), [1;32]);
        assert_eq!(slot_export_issue(folder,&entries,Some(&ownership)),None);
        assert!(slot_export_issue(folder,&entries,Some(&serde_json::json!([{"path":"../file"}]))).is_some());
    }

    #[test]
    fn entries_are_matched_as_complete_path_components() {
        assert_eq!(identify(&format!("backup/{AUTO}")).unwrap().1, "backup/");
        assert!(identify(&format!("unrelated{MANUAL}")).is_none());
        for unsafe_name in ["/file", "../file", "C:/file", "a//b", "a\\b", "a/./b"] {
            assert!(!safe_name(unsafe_name));
        }
        assert!(safe_name("save/sce_sys/"));
    }
    #[test]
    fn raw_slot_survives_default_edited_names_and_handles_generic_names() {
        for (name, id) in [
            ("memory.dat", "autosave"),
            ("memory_bank_edited_bank_edited.DAT", "autosave"),
            ("SARC0000_bank_edited", "manual"),
            ("renamed.dat", "raw"),
            ("new-save", "raw"),
        ] {
            assert_eq!(raw_slot(Path::new(name)), id);
        }
    }
    #[test]
    fn slot_package_rejects_stale_snapshots_and_standalone_files() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("source");
        let output = dir.path().join("single.zip");
        std::fs::write(&input, b"JSAV").unwrap();
        assert!(
            export_slot(&input, &output, "manual", Some("previous fingerprint"))
                .unwrap_err()
                .contains("changed since")
        );
        assert!(export_slot(&input, &output, "manual", None)
            .unwrap_err()
            .contains("full decrypted save ZIP"));
        assert!(!output.exists());
    }

    #[test]
    fn packed_pair_uses_the_decoded_snapshot_and_checks_the_entire_sidecar() {
        fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
            let mut writer = ZipWriter::new(File::create(path).unwrap());
            for (name, bytes) in entries {
                writer
                    .start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(bytes).unwrap();
            }
            writer.finish().unwrap();
        }
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("packed.zip");
        let reference = directory.path().join("decoded.zip");
        let mut jsav = b"JSAV\x03\0\0\0\0\0\0\0\0\0\0\0".to_vec();
        jsav.extend_from_slice(b"{\"CodeSaveBlocks\":[\r\n],\r\n\"ScriptSaveBlocks\":[\r\n]\r\n}");
        jsav.resize((jsav.len() + 16) & !15, 0);
        let mut packed = vec![0u8; 0x200];
        packed[..4].copy_from_slice(b"ASAV");
        for (offset, value) in [
            (4, 1u32), (8, 1), (12, 3), (0x14, 0x170), (0x18, 0x180),
            (0x1c, jsav.len() as u32 + 0x170), (0x168, 0x190),
        ] {
            packed[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let companion_name = "sdimg_sce_sdmemory/chives.dat";
        let mut wrapped = b"SLAYER1\0\x01\0\0\0\x0a\0\0\0memory.dat".to_vec();
        wrapped.extend_from_slice(&(packed.len() as u64).to_le_bytes());
        wrapped.extend_from_slice(&packed);
        write_zip(&original, &[(AUTO, &packed)]);
        write_zip(&reference, &[(AUTO, &jsav), (companion_name, &wrapped)]);
        assert!(inspect(&original).unwrap_err().starts_with(PACKED_PREFIX));
        let matched = inspect_paired(&original, &reference).unwrap();
        let direct = inspect(&reference).unwrap();
        let unchanged = directory.path().join("unchanged.zip");
        let saved = export_paired_changes(&original, &reference, &unchanged, &[],
            Some(&matched.fingerprint), matched.packed_fingerprint.as_deref()).unwrap();
        assert!(saved.changed.is_empty());
        assert_eq!(saved.slots, matched.slots);
        assert_eq!(inspect(&unchanged).unwrap().fingerprint, saved.fingerprint);
        assert_eq!(index_zip(&std::fs::read(unchanged).unwrap()).unwrap().members,
            index_zip(&std::fs::read(&reference).unwrap()).unwrap().members);
        assert_eq!(matched.slots, direct.slots);
        assert_eq!(matched.fingerprint, direct.fingerprint);
        assert_ne!(matched.fingerprint, fingerprint(&std::fs::read(&original).unwrap()));

        // A full paired export keeps the current profile and translates decoded
        // story members into its root, even when the archive roots differ.
        let current_auto = format!("current/{AUTO}");
        let prior_auto = format!("prior/{AUTO}");
        let current_sidecar = format!("current/{companion_name}");
        let prior_sidecar = format!("prior/{companion_name}");
        write_zip(&original, &[
            (&current_auto, &packed),
            ("current/profile", b"current player"),
            ("current/sdimg_sce_sdmemory/packed-only", b"old representation"),
        ]);
        write_zip(&reference, &[
            (&prior_auto, &jsav),
            (&prior_sidecar, &wrapped),
            (&format!("prior/{MANUAL}"), &jsav),
            ("prior/sdimg_SAVEDATASARC0000/manual-only", b"unselected"),
            ("prior/profile", b"previous player"),
        ]);
        let output = directory.path().join("edited.zip");
        let subset = inspect_paired(&original, &reference).unwrap();
        assert_eq!(subset.slots.len(), 1);
        assert_eq!(subset.slots[0].id, "autosave");
        assert!(export_paired_slot(&original, &reference, &output, "manual", None, None)
            .unwrap_err().contains("absent from the selected packed export"));
        assert!(!output.exists());
        let merged = PairedArchives::open(&original, &reference, None, None)
            .unwrap()
            .merged_bytes(&output)
            .unwrap();
        let index = index_zip(&merged).unwrap();
        assert_eq!(index.members.len(), 3);
        assert_eq!(index.members["current/profile"], <[u8; 32]>::from(Sha256::digest(b"current player")));
        assert_eq!(index.members[&current_auto], <[u8; 32]>::from(Sha256::digest(&jsav)));
        assert_eq!(index.members[&current_sidecar], <[u8; 32]>::from(Sha256::digest(&wrapped)));
        let old_packed = matched.packed_fingerprint.as_deref();
        assert!(export_paired_changes(&original, &reference, &output, &[], None, old_packed)
            .unwrap_err().contains("packed input has changed"));
        assert!(export_paired_slot(&original, &reference, &output, "autosave", Some(&matched.fingerprint), None)
            .unwrap_err().contains("decoded input has changed"));
        assert!(!output.exists());
        write_zip(&reference, &[(AUTO, &jsav), (companion_name, &wrapped)]);

        *packed.last_mut().unwrap() ^= 1;
        write_zip(&original, &[(AUTO, &packed)]);
        assert!(inspect_paired(&original, &reference).unwrap_err().contains("different packed original"));

        *packed.last_mut().unwrap() ^= 1;
        write_zip(&original, &[(MANUAL, &packed)]);
        assert!(inspect_paired(&original, &reference).unwrap_err().contains("missing the selected manual"));

        write_zip(&original, &[(AUTO, &packed)]);
        write_zip(&reference, &[(AUTO, &jsav)]);
        assert!(inspect_paired(&original, &reference).unwrap_err().contains("missing its original"));

        packed[0x1c] ^= 1;
        let trailer = wrapped.len() - packed.len();
        wrapped[trailer..].copy_from_slice(&packed);
        write_zip(&original, &[(AUTO, &packed)]);
        write_zip(&reference, &[(AUTO, &jsav), (companion_name, &wrapped)]);
        assert!(inspect_paired(&original, &reference).unwrap_err().contains("decoded length"));
    }

    #[test]
    fn destination_is_never_overwritten() {
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("existing");
        std::fs::write(&output, b"keep me").unwrap();
        assert!(export(&output, &output, "manual", 100).is_err());
        assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    }
    #[test]
    fn stale_source_is_rejected_before_editing() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("input");
        let output = dir.path().join("output");
        std::fs::write(&input, b"unexpected newer input").unwrap();
        let error =
            export_checked(&input, &output, "both", 100, Some("previous hash")).unwrap_err();
        assert!(error.contains("changed since"));
        assert!(!output.exists());
    }
}
