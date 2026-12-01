//! Read story-level statistics from their named dictionaries and typed tables.
//! The card checklist stores a rounded percentage of fifteen sets. A fractional
//! set, a missing owner/row, and an absent table each mean unknown progress.
use super::{index, Column, Field, Result, SavedTable};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Block<'a> {
    #[serde(borrow, rename = "$0x7a47cb05")]
    code: Section<'a>,
}
#[derive(Deserialize)]
struct Section<'a> {
    #[serde(borrow, rename = "$0x0635cbd9")]
    data: HashMap<&'a str, &'a RawValue>,
}

#[derive(Clone, Copy)]
enum Representation {
    Count,
    Percentage,
    CardSets,
}

struct Reading {
    key: &'static str,
    label: &'static str,
    detail: &'static str,
    base: u32,
    item: u32,
    representation: Representation,
}
use Representation::{CardSets, Count, Percentage};

const STORY: u32 = 0x5b5eeffe;
const CHECKLIST: u32 = 0xd3526971;

const TABLES: &[(&str, &str, &[Reading])] = &[
    ("$0x085ee24c", "int_array", &[
        Reading {
            key: "whip-it-good",
            label: "Vehicles discovered",
            detail: "Compendium vehicle discoveries recorded across the story slot, including counted variants.",
            base: 0x7afe7032, item: 0x74b31be3, representation: Count,
        },
    ]),
    ("$0x40ee3695", "int_array", &[
        Reading {
            key: "earn-cash-not-kudos",
            label: "Different races won",
            detail: "Each distinct race won counts once in this story statistic.",
            base: 0xd70bb3fc, item: 0, representation: Count,
        },
        Reading {
            key: "the-shootist",
            label: "Shooting range gold medals",
            detail: "Gold medals recorded across the shooting range challenges.",
            base: 0x3568f5fe, item: 0, representation: Count,
        },
    ]),
    ("$0xa17a2c2b", "short_array", &[
        Reading {
            key: "cunning-stunts",
            label: "Distinct stunts completed",
            detail: "The story slot counts each completed stunt once in this statistic. It also stores a separate count that includes repeat completions.",
            base: 0x44c9b543, item: 0x0a1a8fe7, representation: Count,
        },
    ]),
    ("$0x97232209", "int64_array", &[
        Reading {
            key: "dime-on-the-dollar",
            label: "Marked-bill proceeds",
            detail: "Lifetime dollars earned through contacts for marked bills, across both characters.",
            base: 0xd5188146, item: 0xf2100f6e, representation: Count,
        },
    ]),
    ("$0x0d49085d", "float_array", &[
        Reading {
            key: "a-long-road",
            label: "Story completion",
            detail: "Overall percentage recorded by the story completion checklist.",
            base: CHECKLIST, item: 0, representation: Percentage,
        },
        Reading {
            key: "you-wainker",
            label: "WAiNK location checklist",
            detail: "Saved percentage for the checklist of 100 WAiNK locations.",
            base: CHECKLIST, item: 0x3854e2d1, representation: Percentage,
        },
        Reading {
            key: "dont-touch-my-deck",
            label: "Collectible card sets",
            detail: "Whole sets derived from the collectible card set checklist, which covers fifteen sets.",
            base: CHECKLIST, item: 0x09055145, representation: CardSets,
        },
    ]),
];

fn display(raw: &str, representation: Representation) -> Option<String> {
    if let Count = representation {
        return raw.parse::<u64>().ok().map(|n| n.to_string());
    }
    let percent: f32 = raw.parse().ok()?;
    if !(0.0..=100.0).contains(&percent) {
        return None;
    }
    if let CardSets = representation {
        let count = (percent * 15.0 / 100.0).round();
        let expected = (count / 15.0) * 100.0;
        return ((expected - percent).abs() <= 0.00001).then(|| (count as u32).to_string());
    }
    Some(percent.to_string())
}

// Arcade completion belongs to the arcade-game owner. A session on a cabinet
// can set its started flag without ever setting its completed flag.
fn finished_arcade(
    stats: &HashMap<&str, &RawValue>,
    bases: &[u32],
    items: &[u32],
    scopes: &[u32],
) -> Result<Option<Field>> {
    let (Some(base), Some(count), Some(arcade), Some(item)) = (
        index(bases, 0x362e5b2f)?,
        index(bases, 0x57e18f3a)?,
        index(scopes, 0xe92206e3)?,
        index(items, 0)?,
    ) else {
        return Ok(None);
    };
    let (Some(flags), Some(counts)) = (stats.get("$0x77096582"), stats.get("$0x456ae73c")) else {
        return Ok(None);
    };
    let flags: SavedTable =
        serde_json::from_str(flags.get()).map_err(|_| "Invalid arcade completion table.")?;
    let counts: SavedTable =
        serde_json::from_str(counts.get()).map_err(|_| "Invalid arcade count table.")?;
    let (Some(done), Some(total)) = (
        flags.rows("bool")?.scoped(base, item, arcade)?,
        counts.rows("char_array")?.scoped(count, item, arcade)?,
    ) else {
        return Ok(None);
    };
    let (Ok(done), Ok(total)) = (done.get().parse::<bool>(), total.get().parse::<u8>()) else {
        return Ok(None);
    };
    if done != (total > 0) {
        return Ok(None);
    }
    Ok(Some(Field::info(
        "stick-fiddler",
        "Arcade games finished",
        "The arcade completion flag agrees with the recorded games-finished count.",
        total.to_string(),
    )))
}

pub(super) fn fields(block: &[u8]) -> Result<Vec<Field>> {
    let block: Block = serde_json::from_slice(block)
        .map_err(|e| format!("Unsupported story trophy statistics: {e}"))?;
    let stats = block.code.data;
    let dictionary = |name: &str| -> Result<Vec<u32>> {
        let raw = stats
            .get(name)
            .ok_or_else(|| format!("Missing statistics dictionary {name}."))?;
        let col: Column = serde_json::from_str(raw.get())
            .map_err(|e| format!("Invalid statistics dictionary {name}: {e}"))?;
        col.values::<u32>()
    };
    let bases = dictionary("$0x50983a95")?;
    let items = dictionary("$0x592f1d24")?;
    let scopes = dictionary("$0xe93457ea")?;
    let scope = index(&scopes, STORY)?.ok_or("The story statistics owner is absent.")?;
    let mut fields = Vec::new();
    for &(name, tag, readings) in TABLES {
        let Some(raw) = stats.get(name) else {
            continue;
        };
        let rows = serde_json::from_str::<SavedTable>(raw.get())
            .map_err(|e| format!("Invalid story statistics table {name}: {e}"))
            .and_then(|table| table.rows(tag));
        for reading in readings {
            let result = (|| -> Result<Option<String>> {
                let (Some(base), Some(item)) =
                    (index(&bases, reading.base)?, index(&items, reading.item)?)
                else {
                    return Ok(None);
                };
                let rows = rows.as_ref().map_err(Clone::clone)?;
                let Some(token) = rows.scoped(base, item, scope)? else {
                    return Ok(None);
                };
                display(token.get(), reading.representation)
                    .map(Some)
                    .ok_or_else(|| "The saved statistic has an unsupported value.".into())
            })();
            match result {
                Ok(Some(value)) => fields.push(Field::info(
                    reading.key,
                    reading.label,
                    reading.detail,
                    value,
                )),
                Ok(None) => {}
                Err(reason) => fields.push(Field::info(
                    format!("layout-{}", reading.key),
                    reading.label,
                    reason,
                    "Unavailable",
                )),
            }
        }
    }
    match finished_arcade(&stats, &bases, &items, &scopes) {
        Ok(Some(arcade)) => fields.push(arcade),
        Ok(None) => {}
        Err(reason) => fields.push(Field::info(
            "layout-stick-fiddler",
            "Arcade games finished",
            reason,
            "Unavailable",
        )),
    }
    Ok(fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    fn ints(values: Value) -> Value {
        json!({"$content":"int_array","$data":values})
    }

    #[test]
    fn named_owner_zero_and_missing_rows_are_distinct() {
        let mut raw = json!({"$0x7a47cb05":{"$0x0635cbd9":{
            "$0x50983a95":ints(json!([0x3568f5feu32,0xd70bb3fcu32])),
            "$0x592f1d24":ints(json!([0])),
            "$0xe93457ea":ints(json!([7,STORY])),
            "$0x40ee3695":{
                "$0x92f37a48":ints(json!([0,0,1])),
                "$0x4d20ff5b":ints(json!([0,0,0])),
                "$0x46be9d78":ints(json!([0,1,0])),
                "$0x450ce2f0":ints(json!([10,0,8]))
            }
        }}});
        let out = fields(&serde_json::to_vec(&raw).unwrap()).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!((&*out[0].key, &*out[0].value), ("the-shootist", "0"));
        let stats = &mut raw["$0x7a47cb05"]["$0x0635cbd9"];
        stats["$0x50983a95"]["$data"]
            .as_array_mut()
            .unwrap()
            .push(json!(CHECKLIST));
        stats["$0x0d49085d"] = json!({"unrecognized":true});
        let out = fields(&serde_json::to_vec(&raw).unwrap()).unwrap();
        assert!(out
            .iter()
            .any(|f| f.key == "the-shootist" && f.value == "0"));
        assert!(out
            .iter()
            .any(|f| f.key == "layout-a-long-road" && f.value == "Unavailable"));
    }

    #[test]
    fn card_checklist_requires_a_whole_set() {
        assert_eq!(display("6.666667", CardSets).as_deref(), Some("1"));
        assert_eq!(display("20.0", CardSets).as_deref(), Some("3"));
        assert_eq!(display("3.333333", CardSets), None);
        assert_eq!(display("-1", Percentage), None);
    }
}
