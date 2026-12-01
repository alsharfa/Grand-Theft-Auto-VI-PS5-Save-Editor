//! Read verified, non-identifying fields from the two ASAV profile companions.
use serde::Serialize;
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::path::Path;

const HEADER: usize = 0x170;
const MAX_INPUT: u64 = 128 << 20;

#[derive(Serialize, Debug, Clone)]
pub struct ProfileField {
    pub group: String,
    pub label: String,
    pub value: String,
}

#[derive(Serialize, Debug, Clone)]
pub struct ProfileSummary {
    pub name: String,
    pub bytes: usize,
    pub kind: String,
    pub details: Vec<ProfileField>,
}

impl ProfileSummary {
    fn add(&mut self, group: &str, label: &str, value: impl ToString) {
        self.details.push(ProfileField {
            group: group.into(),
            label: label.into(),
            value: value.to_string(),
        });
    }
}

fn profile_name(filename: &str) -> Result<&'static str, String> {
    match crate::fileset::canonical_loose_name(filename) {
        Some(name @ ("Player" | "SettingsProfileSettings")) => Ok(name),
        _ => Err("Choose Player or SettingsProfileSettings to inspect a profile.".into()),
    }
}

/// The filename, embedded tag and ASAV directory describe the same profile.
/// The declared logical size can be smaller than the physical file.
fn payload<'a>(name: &str, bytes: &'a [u8]) -> Result<&'a [u8], String> {
    let expected_kind = if name == "Player" { 3 } else { 2 };
    let Some(header) = bytes.get(..HEADER) else {
        return Err(format!("{name} is shorter than its ASAV header."));
    };
    let word = |at| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
    let tag = header[0x128..0x148].splitn(2, |&b| b == 0).next();
    if &header[..4] != b"ASAV"
        || word(4) != 1
        || word(8) != expected_kind
        || word(12) != 1
        || word(20) != HEADER as u32
        || tag != Some(name.as_bytes())
    {
        return Err(format!(
            "The {name} filename and profile header disagree, or this format is unsupported."
        ));
    }
    let logical = word(0x1c) as u64;
    let stored = u64::from_le_bytes(header[0x168..0x170].try_into().unwrap());
    if logical < HEADER as u64 || logical > stored || stored > bytes.len() as u64 {
        return Err(format!(
            "{name} is truncated or has inconsistent saved lengths."
        ));
    }
    Ok(&bytes[HEADER..logical as usize])
}

// Paths are constrained to their actual section. Some keys (such as sensitivity)
// occur separately in first-person and third-person groups. Raw enumerated values
// stay numeric until the mapping of that game's enum is known.
const SETTINGS: &[(&str, &str, &str)] = &[
    ("Audio", "Sound effects level", "/$0xb80c6ae8/$0xee190b4e"),
    ("Audio", "Interface sound level", "/$0xb80c6ae8/$0x36f410b7"),
    ("Audio", "Dialogue level", "/$0xb80c6ae8/$0xc63c7f4b"),
    ("Audio", "Music level", "/$0xb80c6ae8/$0x3300c23e"),
    (
        "Audio",
        "Audio description level",
        "/$0xb80c6ae8/$0x4d0a80ab",
    ),
    ("Audio", "Mono audio", "/$0xb80c6ae8/$0x4363a460"),
    (
        "Camera",
        "First-person field of view (saved setting)",
        "/$0x25584db6/$0xe76cda01/$0x6a510681",
    ),
    (
        "Camera",
        "First-person head bob",
        "/$0x25584db6/$0xe76cda01/$0xc44990e6",
    ),
    (
        "Camera",
        "Third-person camera bob",
        "/$0x25584db6/$0x8f12d59c/$0x490691e6",
    ),
    (
        "Controls",
        "First-person horizontal look sensitivity",
        "/$0x23683a0d/$0xe76cda01/$0xdd86be4c",
    ),
    (
        "Controls",
        "First-person vertical look sensitivity",
        "/$0x23683a0d/$0xe76cda01/$0x0db758b2",
    ),
    (
        "Controls",
        "Third-person horizontal aim sensitivity",
        "/$0x23683a0d/$0x8f12d59c/$0x47b6d29d",
    ),
    (
        "Controls",
        "Third-person vertical aim sensitivity",
        "/$0x23683a0d/$0x8f12d59c/$0xa9666ef8",
    ),
    (
        "Controls",
        "Controller vibration",
        "/$0x23683a0d/$0x65b0928e/$0x3301e662",
    ),
    (
        "Display",
        "Subtitle scaling (saved setting)",
        "/$0x17d82a47/$0x907ca2e1",
    ),
    (
        "Display",
        "Subtitle speaker names",
        "/$0x17d82a47/$0x944fa9d9/$0xf8175bd0",
    ),
    ("Display", "Map blip size", "/$0x17d82a47/$0xf6c5b953"),
    ("Display", "Radar blip size", "/$0x17d82a47/$0x92d08faf"),
    ("General", "Autosave", "/$0x6b34fe60/$0x6293d9ce"),
    ("General", "Screen narration", "/$0x6b34fe60/$0xf2d39db9"),
    ("General", "Narration volume", "/$0x6b34fe60/$0x0d17e393"),
    (
        "General",
        "Narration speed (saved setting)",
        "/$0x6b34fe60/$0xb83743f0",
    ),
];

pub fn inspect_bytes(filename: &str, bytes: &[u8]) -> Result<ProfileSummary, String> {
    let name = profile_name(filename)?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err("Profile is too large to inspect.".into());
    }
    let body = payload(name, bytes)?;
    let mut summary = ProfileSummary {
        name: name.into(),
        bytes: bytes.len(),
        kind: if name == "Player" {
            "player"
        } else {
            "settings"
        }
        .into(),
        details: Vec::new(),
    };
    if name == "Player" {
        summary.add("File", "Format", "ASAV v1 · binary Player profile");
        summary.add("File", "Header size (bytes)", HEADER);
        summary.add("File", "Declared payload size (bytes)", body.len());
        let last = body.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
        summary.add(
            "File",
            "Trailing zero bytes inside payload",
            body.len() - last,
        );
        return Ok(summary);
    }
    let json: Value =
        serde_json::from_slice(body).map_err(|e| format!("Invalid settings JSON: {e}"))?;
    let settings = json
        .get("$0x8c1c3948")
        .filter(|s| s.is_object())
        .ok_or_else(|| "Unrecognized settings profile structure.".to_string())?;
    for &(group, label, pointer) in SETTINGS {
        match settings.pointer(pointer) {
            Some(Value::Number(num)) => summary.add(group, label, num),
            Some(Value::Bool(on)) => summary.add(group, label, if *on { "On" } else { "Off" }),
            _ => {}
        }
    }
    if summary.details.is_empty() {
        summary.add(
            "File",
            "Format",
            "ASAV v1 · settings JSON (no recognized preference values)",
        );
    }
    Ok(summary)
}

pub fn inspect(path: &Path) -> Result<ProfileSummary, String> {
    let filename = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("Missing profile filename.")?;
    profile_name(filename)?;
    let file = File::open(path).map_err(|e| format!("Could not open {filename}: {e}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_INPUT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not read {filename}: {e}"))?;
    inspect_bytes(filename, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap(name: &str, body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; HEADER];
        let size = (HEADER + body.len()) as u32;
        bytes[..4].copy_from_slice(b"ASAV");
        for (at, word) in [
            (4, 1u32),
            (8, if name == "Player" { 3 } else { 2 }),
            (12, 1),
            (20, HEADER as u32),
            (0x1c, size),
            (0x168, size),
        ] {
            bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        bytes[0x128..0x128 + name.len()].copy_from_slice(name.as_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    fn field_selection_is_scoped_and_does_not_expose_unknown_values() {
        let bytes = wrap("SettingsProfileSettings", br#"{"$0x8c1c3948":{"$0x6b34fe60":{"$0x6293d9ce":true,"secret":"private"},"$0x23683a0d":{"$0xe76cda01":{"$0xdd86be4c":7},"$0x8f12d59c":{"$0xdd86be4c":21}}}}"#);
        let summary = inspect_bytes("SettingsProfileSettings(4)", &bytes).unwrap();
        assert_eq!(summary.details.len(), 2);
        assert_eq!(summary.details[0].value, "7");
        assert_eq!(summary.details[1].value, "On");
    }
    #[test]
    fn respects_declared_size_and_rejects_conflicting_or_damaged_envelopes() {
        let mut bytes = wrap("Player", &[1, 0, 0, 0]);
        bytes.extend_from_slice(&[8, 8]); // outside the declared span
        let profile = inspect_bytes("Player", &bytes).unwrap();
        assert_eq!(profile.details.last().unwrap().value, "3");
        assert!(inspect_bytes("SettingsProfileSettings", &bytes).is_err());
        bytes[0x1c..0x20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(inspect_bytes("Player", &bytes).is_err());
        assert!(inspect_bytes("Player", &[0; 10]).is_err());
        assert!(inspect_bytes(
            "SettingsProfileSettings",
            &wrap("SettingsProfileSettings", b"{}")
        )
        .is_err());
    }
}
