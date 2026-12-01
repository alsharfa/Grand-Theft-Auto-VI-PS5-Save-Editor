//! Match catalog identifiers only within the known unique and repeatable
//! collectible tables. Each displayed value comes from the opened story slot.
use super::{Field, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

pub const BLOCK: u32 = 0xe4fcc5fa;

#[derive(Deserialize)]
struct Column {
    #[serde(rename = "$content")]
    kind: String,
    #[serde(rename = "$data")]
    data: Vec<i64>,
}

#[derive(Deserialize)]
struct Table {
    #[serde(rename = "$0x2c99b768")]
    keys: Column,
    #[serde(rename = "$0xa7cc5745")]
    time: Column,
    #[serde(rename = "$0xcab27d5f")]
    flags: Column,
    #[serde(rename = "$0x69e24cfe", default)]
    counts: Option<Column>,
}

#[derive(Deserialize)]
struct Tracking {
    #[serde(rename = "$0xbc515b02")]
    unique: Table,
    #[serde(rename = "$0xa474d047")]
    repeatable: Table,
}

pub fn fields(bytes: &[u8]) -> Result<Vec<Field>> {
    static NAMES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        serde_json::from_str(include_str!("tracked_collectibles.json"))
            .expect("valid collectible catalog")
    });
    let mut doc: HashMap<String, HashMap<String, Tracking>> = serde_json::from_slice(bytes)
        .map_err(|e| format!("Unsupported collectible tracker: {e}"))?;
    let tracks = doc
        .get_mut("$0x7a47cb05")
        .and_then(|r| r.remove("$0xe4fcc5fa"))
        .ok_or("Collectible tracking block is missing.")?;
    let mut data = BTreeMap::new();
    let mut duplicates = HashSet::new();
    for (table, repeatable) in [(tracks.unique, false), (tracks.repeatable, true)] {
        let n = table.keys.data.len();
        if table.keys.kind != "int_array"
            || table.flags.kind != "char_array"
            || table.time.kind != "int64_array"
            || table.flags.data.len() != n
            || table.time.data.len() != n
            || table.counts.is_some() != repeatable
            || table
                .counts
                .as_ref()
                .is_some_and(|c| c.data.len() != n || c.kind != "int_array")
        {
            return Err("Inconsistent collectible tracking columns.".into());
        }
        for (i, key) in table.keys.data.into_iter().enumerate() {
            if !(i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&key) {
                return Err("Invalid collectible key.".into());
            }
            let id = format!("{:08x}", key as u32);
            let Some(name) = names.get(&id) else { continue };
            let status = match table.flags.data[i] {
                0 => "Unmarked".into(),
                5 => "Recorded".into(),
                f => format!("Saved flags {f}"),
            };
            let time = table.time.data[i];
            let desc = if let Some(counts) = table.counts.as_ref() {
                format!(
                    "Repeatable collectible. Saved count {} · timestamp {time} · flags {}.",
                    counts.data[i], table.flags.data[i]
                )
            } else {
                format!(
                    "Unique collectible. Saved timestamp {time} · flags {}.",
                    table.flags.data[i]
                )
            };
            let entry = Field::info(format!("tracked-{id}"), name, desc, status);
            if data.insert(id.clone(), entry).is_some() {
                duplicates.insert(id);
            }
        }
    }
    for id in duplicates {
        data.remove(&id);
    }
    Ok(data.into_values().collect())
}
