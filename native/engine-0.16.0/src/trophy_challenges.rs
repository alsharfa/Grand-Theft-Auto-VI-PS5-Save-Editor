//! Menu challenge completions are stored separately from account-wide awards.
//! A completion updates one menu record, its category count, the story count,
//! the two completion percentages and the active scores that mirror those counts.
use super::{
    cheats, index, magazines, mirrors, raw_range, Choice, CodeBlock, Field, Jsav, Result,
    STATISTICS,
};
use serde_json::{value::RawValue, Value};
use std::collections::{BTreeMap, HashSet};

const COMPLETED: u32 = 0xa1a4b648;
const STORY: u32 = 0x5b5eeffe;

// The first challenge of each category is named on the game's challenge screen.
struct Category {
    id: u32,
    name: &'static str,
    first_id: u32,
    first_name: &'static str,
}
const CATEGORIES: &[Category] = &[
    Category {
        id: 0xf5d004cf,
        name: "Combat",
        first_id: 0x624b005d,
        first_name: "Speed Kills",
    },
    Category {
        id: 0x073d2400,
        name: "Criminal",
        first_id: 0x9cc2329b,
        first_name: "Mugging",
    },
    Category {
        id: 0x8d42de3f,
        name: "Exploration",
        first_id: 0x8244cf1e,
        first_name: "WAiNK Locations",
    },
    Category {
        id: 0xb246908b,
        name: "Fitness",
        first_id: 0xd5dae49d,
        first_name: "Gym Member",
    },
    Category {
        id: 0x10ee1f26,
        name: "Shopping",
        first_id: 0xc58c59c7,
        first_name: "Vehicle Modder",
    },
    Category {
        id: 0xc7cd04f0,
        name: "Sports",
        first_id: 0xa3649639,
        first_name: "Basketball Rookie",
    },
    Category {
        id: 0xafab26e8,
        name: "Survival",
        first_id: 0x2621d002,
        first_name: "Alligator Kills",
    },
    Category {
        id: 0xfa3d2fd7,
        name: "Vehicle",
        first_id: 0x450d7231,
        first_name: "Vehicle Discovery",
    },
];

struct Record<'a> {
    category: &'static Category,
    position: usize,
    id: u32,
    done: bool,
    done_token: &'a RawValue,
    param: &'a RawValue,
}

fn id(text: &str) -> Result<u32> {
    text.strip_prefix("0x")
        .filter(|s| s.len() == 8)
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .ok_or_else(|| "Invalid saved challenge identifier.".into())
}

fn menu(block: &[u8]) -> Result<Vec<Record<'_>>> {
    let sets = cheats::sets(block)?;
    let mut menu = Vec::with_capacity(80);
    let mut ids = HashSet::new();
    for category in CATEGORIES {
        let mut matching = sets
            .iter()
            .filter(|s| id(s.id.id).ok() == Some(category.id));
        let set = matching.next().ok_or("Missing menu challenge category.")?;
        if set.kind != 2748525082 || matching.next().is_some() {
            return Err("Ambiguous menu challenge category.".into());
        }
        let rows: Vec<cheats::Challenge> = serde_json::from_str(set.records.get())
            .map_err(|e| format!("Invalid menu challenge records: {e}"))?;
        if rows.len() != 10 {
            return Err("Expected ten distinct challenges in each menu category.".into());
        }
        for (i, r) in rows.into_iter().enumerate() {
            let record_id = id(r.id.id)?;
            if !ids.insert(record_id)
                || r.kind != 1423554252
                || (i == 0 && category.first_id != record_id)
            {
                return Err("Unrecognized menu challenge structure or order.".into());
            }
            let done = r
                .done
                .get()
                .parse::<bool>()
                .map_err(|_| "Invalid menu challenge completion flag.")?;
            let param: Value = serde_json::from_str(r.params.get())
                .map_err(|_| "Invalid challenge parameters.")?;
            let kind = param.get("$type");
            let empty = kind.and_then(Value::as_str) == Some("0x209f39e2")
                && param.as_object().is_some_and(|p| p.len() == 1);
            let live = matches!(
                kind.and_then(Value::as_u64),
                Some(3423802967 | 4011723164 | 1632762658 | 1716046905)
            );
            if !empty && (done || !live) {
                return Err("Unrecognized menu challenge parameters.".into());
            }
            menu.push(Record {
                category,
                position: i + 1,
                id: record_id,
                done,
                done_token: r.done,
                param: r.params,
            });
        }
    }
    Ok(menu)
}

#[derive(Clone, Copy)]
struct Count<'a> {
    token: &'a RawValue,
    value: u32,
}

fn counters<'a>(block: &'a [u8], menu: &[Record<'_>]) -> Result<BTreeMap<u32, Count<'a>>> {
    let root: CodeBlock = serde_json::from_slice(block)
        .map_err(|e| format!("Unsupported challenge statistics: {e}"))?;
    let stats = root.section.stats;
    let bases = stats.base_dictionary.values::<u32>()?;
    let items = stats.item_dictionary.values::<u32>()?;
    let scopes = stats
        .scopes
        .ok_or("Missing challenge statistics owners.")?
        .values::<u32>()?;
    let scope = index(&scopes, STORY)?.ok_or("Missing story statistics owner.")?;
    let base = index(&bases, COMPLETED)?.ok_or("Missing challenge count.")?;
    let table = stats
        .totals
        .ok_or("Missing challenge totals.")?
        .rows("int_array")?;
    let mut counts = BTreeMap::new();
    for category in std::iter::once(0).chain(CATEGORIES.iter().map(|c| c.id)) {
        let item = index(&items, category)?.ok_or("Missing challenge category statistic.")?;
        let token = table
            .scoped(base, item, scope)?
            .ok_or("Missing saved challenge count.")?;
        let value = token
            .get()
            .parse::<u32>()
            .map_err(|_| "Invalid saved challenge count.")?;
        let done = menu
            .iter()
            .filter(|r| r.done && (category == 0 || category == r.category.id))
            .count();
        if value as usize != done {
            return Err(
                "The challenge counter disagrees with the individual menu completion records."
                    .into(),
            );
        }
        counts.insert(category, Count { token, value });
    }
    Ok(counts)
}

fn percent(n: u32) -> f32 {
    (n.min(70) as f32 / 70.0) * 100.0
}

pub(super) fn fields(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let challenges = save.block(cheats::BLOCK)?;
    let records = menu(challenges)?;
    let n = records.iter().filter(|r| r.done).count() as u32;
    let mut fields = vec![Field::info(
        "one-last-thing",
        "Menu challenges completed",
        "Counted from 80 individual challenge completion records across eight menu categories.",
        n.to_string(),
    )];
    let ready = save.block(STATISTICS).and_then(|stats| {
        counters(stats, &records)?;
        magazines::checklist_updates(stats, COMPLETED, percent(n), percent(n))?;
        mirrors::mirror_updates(challenges, &[], None)?;
        Ok(())
    });
    for row in records {
        let label = if row.id == row.category.first_id {
            format!(
                "{} {} · {}",
                row.category.name, row.position, row.category.first_name
            )
        } else {
            format!("{} {}", row.category.name, row.position)
        };
        let key = format!("challenge-{:08x}", row.id);
        let field = if row.done {
            Field::info(
                key,
                label,
                "Completed menu challenge in this story slot.",
                "true",
            )
        } else if let Err(why) = &ready {
            Field::info(
                key,
                label,
                format!("Unfinished menu challenge. {why}"),
                "false",
            )
        } else {
            Field::choice(key,label,"Completes this menu challenge and updates category and story totals, the completion checklist and linked scores.",
                "false",vec![Choice::new("false","Unfinished"),Choice::new("true","Mark complete")])
        };
        fields.push(field);
    }
    Ok(fields)
}

pub(super) fn edit(save: &Jsav<'_>, key: &str, value: &str) -> Result<Vec<u8>> {
    let challenges = save.block(cheats::BLOCK)?;
    let stats = save.block(STATISTICS)?;
    let records = menu(challenges)?;
    let row = records
        .iter()
        .find(|r| key == format!("challenge-{:08x}", r.id))
        .ok_or("Unknown menu challenge.")?;
    if value != "true" {
        return Err("Only an unfinished menu challenge can be marked complete.".into());
    }
    if row.done {
        return save.rebuild(&[]);
    }
    let counts = counters(stats, &records)?;
    let total = counts[&0];
    let category = counts[&row.category.id];
    let mut changes = magazines::checklist_updates(
        stats,
        COMPLETED,
        percent(total.value),
        percent(total.value + 1),
    )?;
    for count in [total, category] {
        changes.push((
            raw_range(stats, count.token)?,
            (count.value + 1).to_string(),
        ));
    }
    let mut updates = mirrors::mirror_updates(
        challenges,
        &[
            (COMPLETED, 0, total.value, total.value + 1),
            (
                COMPLETED,
                row.category.id,
                category.value,
                category.value + 1,
            ),
        ],
        Some(row.id),
    )?;
    updates.push((raw_range(challenges, row.done_token)?, "true".into()));
    updates.push((raw_range(challenges, row.param)?, cheats::EMPTY.into()));
    let stat_out = magazines::splice(stats, changes)?;
    let menu_out = magazines::splice(challenges, updates)?;
    let after = menu(&menu_out)?;
    let totals = counters(&stat_out, &after)?;
    if !after.iter().any(|r| r.id == row.id && r.done) || totals[&0].value != total.value + 1 {
        return Err("Menu challenge completion failed verification.".into());
    }
    save.rebuild(&[(STATISTICS, &stat_out), (cheats::BLOCK, &menu_out)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn record(id: u32, done: bool) -> Value {
        json!({
            "$type":1423554252, "$0xb96168ee":{"$data":format!("0x{id:08x}")},
            "$0x5b6d61b8":done, "$0xb7440b46":{"$type":"0x209f39e2"}
        })
    }

    #[test]
    fn menu_requires_unique_records_and_ignores_non_menu_awards() {
        let mut sets = Vec::new();
        for (group, category) in CATEGORIES.iter().enumerate() {
            let mut rows = vec![record(category.first_id, true)];
            rows.extend((1..10).map(|n| record((group * 10 + n) as u32, false)));
            sets.push(json!({
                "$type":2748525082u32,
                "$0xe3232852":{"$data":format!("0x{:08x}",category.id)},
                "$0x272d68ad":rows
            }));
        }
        sets.push(json!({
            "$type":2748525082u32, "$0xe3232852":{"$data":"0x348d4be2"},
            "$0x272d68ad":[record(0x12345678,true)]
        }));
        let mut data = json!({"$0x7a47cb05":{"$0x3000010d":{"$0x0d01aa6b":sets}}});
        let raw = serde_json::to_vec(&data).unwrap();
        let rows = menu(&raw).unwrap();
        assert_eq!(rows.len(), 80);
        assert_eq!(rows.iter().filter(|r| r.done).count(), 8);
        assert!(!rows.iter().any(|r| r.id == 0x12345678));
        data["$0x7a47cb05"]["$0x3000010d"]["$0x0d01aa6b"][1]["$0x272d68ad"][3] =
            record(CATEGORIES[0].first_id, false);
        assert!(menu(&serde_json::to_vec(&data).unwrap()).is_err());
    }
}
