//! Story-only reward progress in the challenge-set block. Hashes are from both
//! supplied slots. Names for individually identified trackers are cross-checked
//! against NotHGM's PS5 save research (see the release credits).
use super::{raw_range, Choice, Field, Jsav, Result};
use serde::Deserialize;
use serde_json::{value::RawValue, Value};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::OnceLock;

pub const BLOCK: u32 = 0x3000010d;
const SET_ID: &str = "0xd6d53427";
pub(super) const EMPTY: &str = r#"{"$type":"0x209f39e2"}"#;
const HELP: &str = "Experimental offline reward progress. Completing a tracker clears its saved challenge parameters. The in-game cheat menu and trophy eligibility have not been verified on PS5.";

// Each pair shares a challenge category. Its two records cannot yet be
// assigned individually to the five- and ten-challenge rewards.
const PAIRS: [(&str, &str, [&str; 2]); 7] = [
    (
        "combat",
        "Speeder 700 GT and Bravado Banshee",
        ["d40c07aa", "c2737d73"],
    ),
    (
        "criminal",
        "Maibatsu Sanchez and Western Zombie Bobber",
        ["d67c8051", "9896d0e2"],
    ),
    (
        "exploration",
        "Nagasaki Sea Sparrow and Carbon RS",
        ["73049a44", "6ca2e622"],
    ),
    (
        "fitness",
        "Tuff BMX and ’65 Vapid Dominator",
        ["69d73f42", "95e3faca"],
    ),
    (
        "shopping",
        "Maibatsu Boomazoom and Truffade Thrax",
        ["fb6c7959", "e9902a97"],
    ),
    (
        "survival",
        "Airboat 09 and Hauners Rhino Tank",
        ["f01756a3", "fbd6b7fe"],
    ),
    (
        "vehicle",
        "Lapwing Mallard and Progen Emerus",
        ["81b4c218", "71d02e27"],
    ),
];

fn names() -> &'static BTreeMap<String, Option<String>> {
    static NAMES: OnceLock<BTreeMap<String, Option<String>>> = OnceLock::new();
    NAMES.get_or_init(|| {
        serde_json::from_str(include_str!("cheat_ids.json")).expect("valid cheat catalog")
    })
}

#[derive(Deserialize)]
pub(super) struct Id<'a> {
    #[serde(rename = "$data")]
    pub(super) id: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Challenge<'a> {
    #[serde(rename = "$type")]
    pub(super) kind: u32,
    #[serde(rename = "$0xb96168ee", borrow)]
    pub(super) id: Id<'a>,
    #[serde(rename = "$0x5b6d61b8", borrow)]
    pub(super) done: &'a RawValue,
    #[serde(rename = "$0xb7440b46", borrow)]
    pub(super) params: &'a RawValue,
}

#[derive(Deserialize)]
pub(super) struct Set<'a> {
    #[serde(rename = "$type")]
    pub(super) kind: u32,
    #[serde(rename = "$0xe3232852", borrow)]
    pub(super) id: Id<'a>,
    #[serde(rename = "$0x272d68ad", borrow)]
    pub(super) records: &'a RawValue,
}

#[derive(Deserialize)]
struct Challenges<'a> {
    #[serde(rename = "$0x0d01aa6b", borrow)]
    sets: Vec<Set<'a>>,
}

pub(super) fn sets(block: &[u8]) -> Result<Vec<Set<'_>>> {
    let mut root: HashMap<&str, HashMap<&str, Challenges>> = serde_json::from_slice(block)
        .map_err(|e| format!("Unsupported challenge-set block: {e}"))?;
    Ok(root
        .get_mut("$0x7a47cb05")
        .and_then(|r| r.remove("$0x3000010d"))
        .ok_or("Missing story challenge sets.")?
        .sets)
}

fn locate(block: &[u8]) -> Result<HashMap<&str, Challenge<'_>>> {
    let sets = sets(block)?;
    let mut matches = sets.iter().filter(|s| s.id.id == SET_ID);
    let set = matches
        .next()
        .ok_or("This slot has no story cheat reward trackers.")?;
    if matches.next().is_some() || set.kind != 2748525082 {
        return Err("Unrecognized story cheat set.".into());
    }
    let records: Vec<Challenge> = serde_json::from_str(set.records.get())
        .map_err(|e| format!("Unsupported cheat records: {e}"))?;
    let mut rows = HashMap::new();
    for r in records {
        let id =
            r.id.id
                .strip_prefix("0x")
                .ok_or("Invalid cheat identifier.")?;
        let p: Value =
            serde_json::from_str(r.params.get()).map_err(|_| "Invalid cheat parameter.")?;
        if r.kind != 1423554252
            || !names().contains_key(id)
            || !p.is_object()
            || !matches!(r.done.get(), "false" | "true")
        {
            return Err("Unrecognized cheat record structure.".into());
        }
        // The completed form in the specimens always carries the empty typed parameter.
        let empty = p.as_object().is_some_and(|o| {
            o.len() == 1 && o.get("$type").and_then(Value::as_str) == Some("0x209f39e2")
        });
        let live_type = p.get("$type").and_then(Value::as_u64);
        if (!empty && !matches!(live_type, Some(3423802967 | 4011723164 | 1632762658)))
            || (r.done.get() == "true" && !empty)
        {
            return Err("Unsupported saved cheat progress parameters.".into());
        }
        if rows.insert(id, r).is_some() {
            return Err("Duplicate story cheat tracker.".into());
        }
    }
    if rows.len() != names().len() {
        return Err("The cheat tracker set is incomplete.".into());
    }
    Ok(rows)
}

fn choice(key: String, name: String, current: &str, detail: String) -> Field {
    let mut opts = vec![Choice::new("complete", "Complete")];
    if current != "complete" {
        opts.insert(0, Choice::new(current, "Keep current progress"));
    }
    Field::choice(key, name, detail, current, opts)
}

pub fn fields(block: &[u8]) -> Result<Vec<Field>> {
    let rows = locate(block)?;
    let count = rows.values().filter(|r| r.done.get() == "true").count();
    let mut result = vec![choice(
        "cheat-all".into(),
        "All 62 cheat reward trackers".into(),
        if count == rows.len() {
            "complete"
        } else {
            "partial"
        },
        format!("{count} of {} complete in this slot. {HELP}", rows.len()),
    )];
    for (id, label) in names() {
        if let Some(label) = label {
            result.push(choice(
                format!("cheat-{id}"),
                label.clone(),
                if rows[id.as_str()].done.get() == "true" {
                    "complete"
                } else {
                    "incomplete"
                },
                HELP.to_owned(),
            ));
        }
    }
    for (category, label, ids) in PAIRS {
        let count = ids
            .iter()
            .filter(|id| rows[**id].done.get() == "true")
            .count();
        result.push(choice(format!("cheat-pair-{category}"),format!("Both reward trackers · {label}"),
            if count==2 {"complete"} else {"partial"},
            format!("{count} of 2 complete. This action completes BOTH {category} reward trackers. The two records share a category and their individual assignment is unresolved. {HELP}")));
    }
    Ok(result)
}

pub fn edit(save: &Jsav<'_>, original: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let block = save.block(BLOCK)?;
    let rows = locate(block)?;
    let active = fields(block)?
        .into_iter()
        .find(|f| f.key == key)
        .ok_or("Unknown named cheat tracker.")?;
    active.validate(value)?;
    if active.value == value {
        return Ok(original.to_vec());
    }
    if value != "complete" {
        return Err("Only completing existing reward trackers is supported.".into());
    }
    let target = key
        .strip_prefix("cheat-")
        .ok_or("Invalid cheat tracker key.")?;
    let pair = target
        .strip_prefix("pair-")
        .and_then(|category| PAIRS.iter().find(|(name, _, _)| *name == category));
    let selected = |id: &str| {
        target == "all" || id == target || pair.is_some_and(|(_, _, ids)| ids.contains(&id))
    };
    let mut cuts = Vec::<(Range<usize>, &str)>::new();
    for (id, r) in &rows {
        if selected(id) && r.done.get() == "false" {
            cuts.push((raw_range(block, r.done)?, "true"));
            if r.params.get() != EMPTY {
                cuts.push((raw_range(block, r.params)?, EMPTY));
            }
        }
    }
    cuts.sort_by_key(|(range, _)| range.start);
    let mut result = Vec::with_capacity(block.len());
    let mut cursor = 0;
    for (range, replacement) in cuts {
        if range.start < cursor {
            return Err("Overlapping cheat tracker edits.".into());
        }
        result.extend_from_slice(&block[cursor..range.start]);
        result.extend_from_slice(replacement.as_bytes());
        cursor = range.end;
    }
    result.extend_from_slice(&block[cursor..]);
    let after = locate(&result)?;
    for (id, row) in rows {
        let expected = row.done.get() == "true" || selected(id);
        if (after[id].done.get() == "true") != expected {
            return Err("Story cheat verification failed.".into());
        }
    }
    save.rebuild(&[(BLOCK, &result)])
}
