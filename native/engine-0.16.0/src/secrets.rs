//! The statistics registry stores hashes of base names and uses their indexes in
//! each typed value table. Resolve the default item and the story owner by name.
//! Layouts predating the owner dictionary store the story at scope zero.
use crate::content::{Choice, Field};
use crate::jsav::Jsav;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::ops::Range;

#[path = "cheat_progress.rs"]
mod cheats;
#[path = "magazine_progress.rs"]
mod magazines;
#[path = "collectible_tracker.rs"]
mod tracker;
#[path = "skills.rs"]
pub(crate) mod skills;
#[path = "trophy_missions.rs"]
mod trophy_missions;
#[path = "trophy_mirrors.rs"]
mod mirrors;
#[path = "trophy_meditations.rs"]
mod meditations;
#[path = "trophy_progress.rs"]
mod trophies;
#[path = "trophy_challenges.rs"]
mod trophy_challenges;

const STATISTICS: u32 = 0x0635cbd9;
type Result<T> = std::result::Result<T, String>;

struct Counter {
    key: &'static str,
    label: &'static str,
    hash: u32,
}

const COUNTERS: [Counter; 2] = [
    Counter {
        key: "secrets-completed",
        label: "Secrets completed",
        hash: 0xf7ad66c4, // joaat("secretscompleted")
    },
    Counter {
        key: "discoverables-found",
        label: "Discoverables found",
        hash: 0x03b84cfa, // joaat("discoverablesfound")
    },
];

#[derive(Deserialize)]
struct Column<'a> {
    #[serde(rename = "$content")]
    kind: &'a str,
    #[serde(borrow, rename = "$data")]
    data: &'a RawValue,
}

impl<'a> Column<'a> {
    fn values<T: Deserialize<'a>>(&self) -> Result<Vec<T>> {
        if self.kind != "int_array" {
            return Err("Unexpected discovery statistics column type.".into());
        }
        serde_json::from_str(self.data.get()).map_err(|e| format!("Invalid statistics column: {e}"))
    }
}

#[derive(Deserialize)]
struct SavedTable<'a> {
    #[serde(borrow, rename = "$0x92f37a48")]
    base: Column<'a>,
    #[serde(borrow, rename = "$0x4d20ff5b")]
    item: Column<'a>,
    #[serde(borrow, rename = "$0x46be9d78")]
    scope: Column<'a>,
    #[serde(borrow, rename = "$0x450ce2f0")]
    values: &'a RawValue,
}

struct Rows<'a> {
    base: Vec<usize>,
    item: Vec<usize>,
    scope: Vec<usize>,
    values: Vec<&'a RawValue>,
}

impl<'a> SavedTable<'a> {
    fn rows(&self, kind: &str) -> Result<Rows<'a>> {
        let values = if kind == "bool" {
            serde_json::from_str(self.values.get()).map_err(|_| "Invalid boolean statistics.")?
        } else {
            let col: Column = serde_json::from_str(self.values.get())
                .map_err(|_| "Invalid numeric statistics.")?;
            if col.kind != kind {
                return Err("Unexpected statistics value type.".into());
            }
            serde_json::from_str(col.data.get()).map_err(|_| "Invalid statistics values.")?
        };
        let rows = Rows {
            base: self.base.values()?,
            item: self.item.values()?,
            scope: self.scope.values()?,
            values,
        };
        if [rows.base.len(), rows.item.len(), rows.scope.len()]
            .iter()
            .any(|n| *n != rows.values.len())
        {
            return Err("Discovery statistics columns have different lengths.".into());
        }
        Ok(rows)
    }
}

impl<'a> Rows<'a> {
    fn scoped(&self, base: usize, item: usize, scope: usize) -> Result<Option<&'a RawValue>> {
        let mut matches = (0..self.base.len())
            .filter(|&i| self.base[i] == base && self.item[i] == item && self.scope[i] == scope);
        let first = matches.next();
        if matches.next().is_some() {
            return Err("Duplicate discovery statistic row.".into());
        }
        Ok(first.map(|i| self.values[i]))
    }
}

#[derive(Deserialize)]
struct Statistics<'a> {
    #[serde(borrow, rename = "$0x50983a95")]
    base_dictionary: Column<'a>,
    #[serde(borrow, rename = "$0x592f1d24")]
    item_dictionary: Column<'a>,
    #[serde(default, borrow, rename = "$0xe93457ea")]
    scopes: Option<Column<'a>>,
    #[serde(borrow, rename = "$0x40ee3695")]
    integers: SavedTable<'a>,
    #[serde(borrow, default, rename = "$0x085ee24c")]
    totals: Option<SavedTable<'a>>,
    #[serde(borrow, default, rename = "$0x77096582")]
    booleans: Option<SavedTable<'a>>,
    #[serde(borrow, default, rename = "$0x456ae73c")]
    bytes: Option<SavedTable<'a>>,
}

#[derive(Deserialize)]
struct Section<'a> {
    #[serde(borrow, rename = "$0x0635cbd9")]
    stats: Statistics<'a>,
}

#[derive(Deserialize)]
struct CodeBlock<'a> {
    #[serde(borrow, rename = "$0x7a47cb05")]
    section: Section<'a>,
}

struct Entry {
    field: Field,
    range: Range<usize>,
}

const FOUND: u32 = 0x66593d26; // joaat("found")
const BOTTLE_COUNT: u32 = 0x61f97681; // joaat("nummessagesinabottlefound")
const BOTTLE_ITEMS: [u32; 6] = [
    0x04845f87, 0xa506a081, 0xb6c94406, 0x61e99a44, 0x74533f17,
    0x8370dd52, // messageinabottle01 … 06
];
const ALL_BOTTLES: &str = "all-message-bottles";

struct Located {
    counters: Vec<Entry>,
    bottles: Vec<Entry>,
    total: Option<Range<usize>>,
}

fn index(names: &[u32], hash: u32) -> Result<Option<usize>> {
    let mut found = names.iter().enumerate().filter(|(_, v)| **v == hash);
    let result = found.next().map(|(i, _)| i);
    if found.next().is_some() {
        return Err("Ambiguous name in the discovery statistics dictionary.".into());
    }
    Ok(result)
}

fn raw_range(block: &[u8], token: &RawValue) -> Result<Range<usize>> {
    let raw = token.get();
    let at = (raw.as_ptr() as usize)
        .checked_sub(block.as_ptr() as usize)
        .ok_or("Discovery record outside block.")?;
    let end = at
        .checked_add(raw.len())
        .ok_or("Invalid discovery record length.")?;
    if block.get(at..end) != Some(raw.as_bytes()) {
        return Err("Invalid discovery record location.".into());
    }
    Ok(at..end)
}

// Older layouts use scope zero and omit the scope dictionary. With a named
// dictionary, zero is an ordinary row index and can belong to a character.
fn named_story_scope(column: Option<&Column>) -> Result<Option<usize>> {
    match column {
        Some(column) => index(&column.values::<u32>()?, 0x5b5eeffe)?
            .map(Some)
            .ok_or_else(|| "Missing story owner in the statistics dictionary.".into()),
        None => Ok(None),
    }
}

fn locate(block: &[u8]) -> Result<Located> {
    let parsed: CodeBlock = serde_json::from_slice(block)
        .map_err(|e| format!("Unsupported discovery statistics layout: {e}"))?;
    let stats = parsed.section.stats;
    let names = stats.base_dictionary.values::<u32>()?;
    let items = stats.item_dictionary.values::<u32>()?;
    let empty = index(&items, 0)?.ok_or("Missing default statistics item.")?;
    let named_scope = named_story_scope(stats.scopes.as_ref())?;
    let scope = named_scope.unwrap_or(0);
    let numeric = stats.integers.rows("int_array")?;
    let mut found = Located {
        counters: Vec::new(),
        bottles: Vec::new(),
        total: None,
    };
    for counter in COUNTERS.iter() {
        let Some(base) = index(&names, counter.hash)? else {
            continue;
        };
        let Some(token) = numeric.scoped(base, empty, scope)? else {
            continue;
        };
        let count: i32 =
            serde_json::from_str(token.get()).map_err(|_| "Invalid discovery statistic.")?;
        if count < 0 {
            return Err("Negative discovery counters are unsupported.".into());
        }
        found.counters.push(Entry{field:Field::number(counter.key,counter.label,
            "Recorded total only. Individual secret discoveries and rewards use separate records.",
            i64::from(count),0,i64::from(i32::MAX)),range:raw_range(block,token)?});
    }
    // These are aggregate story counters. Resolve both dictionaries and the
    // storage type for each row before enabling the individual field.
    let totals = stats.totals.as_ref().map(|t| t.rows("int_array")).transpose()?;
    for (key, label, base_hash, item_hash, uses_total) in [
        ("trophy-stunts", "Stunt completions (includes repeats)", 0x278c5cfb, 0x0a1a8fe7, false),
        ("trophy-stunt-jumps", "Stunt jump completions", 0x278c5cfb, 0x3cd8dd9f, false),
        ("trophy-base-jumps", "Base jump completions", 0x278c5cfb, 0x28d2173e, false),
        ("trophy-knife-flights", "Knife flight completions", 0x278c5cfb, 0xb3591c66, false),
        ("trophy-under-bridges", "Under-bridge flight completions", 0x278c5cfb, 0x25370910, false),
        ("trophy-challenges", "Challenges completed", 0xa1a4b648, 0, true),
        ("trophy-collectibles", "Collectibles collected", 0x845acae3, 0x9e20c73c, false),
        ("trophy-cards", "Collectible cards collected", 0x845acae3, 0x17f10552, false),
        ("trophy-card-sets", "Completed collectible sets", 0x845acae3, 0xebabe709, false),
        ("trophy-vaults", "Vaults robbed", 0xa3fcc411, 0, false),
    ] {
        let (Some(base), Some(item)) = (index(&names, base_hash)?, index(&items,item_hash)?) else {continue};
        let rows = if uses_total {let Some(rows) = totals.as_ref() else {continue}; rows} else {&numeric};
        let Some(scope) = named_scope else {continue};
        let Some(token) = rows.scoped(base,item,scope)? else {continue};
        let Some(n) = token.get().parse::<i32>().ok().filter(|n| *n>=0) else {continue};
        let field = if key == "trophy-challenges" {
            Field::info(key, label, "Recorded story total. Use One Last Thing in the trophy tracker to complete individual challenges and update their linked records.", n.to_string())
        } else {
            Field::number(key, label,
                "Changes this recorded aggregate only. Individual activities, checklist progress and PlayStation awards are tracked separately.",
                i64::from(n), 0, i64::from(i32::MAX))
        };
        found.counters.push(Entry {field, range: raw_range(block, token)?});
    }
    let (Some(found_base), Some(count_base), Some(flags), Some(counts)) = (
        index(&names, FOUND)?,
        index(&names, BOTTLE_COUNT)?,
        stats.booleans,
        stats.bytes,
    ) else {
        return Ok(found);
    };
    let flags = flags.rows("bool")?;
    let counts = counts.rows("char_array")?;
    let Some(stored_count) = counts.scoped(count_base, empty, scope)? else {
        return Ok(found);
    };
    let mut bottles = Vec::new();
    for (i, hash) in BOTTLE_ITEMS.iter().enumerate() {
        let Some(item) = index(&items, *hash)? else {
            return Ok(found);
        };
        let Some(flag) = flags.scoped(found_base, item, scope)? else {
            return Ok(found);
        };
        let state: bool =
            serde_json::from_str(flag.get()).map_err(|_| "Invalid message-in-a-bottle flag.")?;
        let n = i + 1;
        bottles.push(Entry {
            field: Field::choice(
                format!("message-bottle-{n}"),
                format!("Message in a Bottle {n}"),
                "Updates this bottle’s Found flag and the six-bottle collection count.",
                state.to_string(),
                vec![
                    Choice::new("false", "Undiscovered"),
                    Choice::new("true", "Found"),
                ],
            ),
            range: raw_range(block, flag)?,
        });
    }
    let total: usize =
        serde_json::from_str(stored_count.get()).map_err(|_| "Invalid bottle count.")?;
    if total != bottles.iter().filter(|b| b.field.value == "true").count() {
        return Err("The bottle collection count disagrees with its six discovery flags.".into());
    }
    found.total = Some(raw_range(block, stored_count)?);
    found.bottles = bottles;
    Ok(found)
}

fn all_bottles(bottles: &[Entry]) -> Field {
    let count = bottles.iter().filter(|e| e.field.value == "true").count();
    let mut options = vec![
        Choice::new("all", "All six found"),
        Choice::new("none", "None found"),
    ];
    let value = match count {
        0 => "none",
        6 => "all",
        _ => {
            options.push(Choice::new("mixed", "Individually marked"));
            "mixed"
        }
    };
    Field::choice(
        ALL_BOTTLES,
        "All Messages in a Bottle",
        format!(
            "{count} of 6 marked found. Updates all six flags and their saved collection count."
        ),
        value,
        options,
    )
}

/// Read aggregate progression counters. Each counter is scoped to the whole
/// save. Per-character counts and unrelated records remain separate.
pub fn inspect_progress(bytes: &[u8]) -> Result<Vec<Field>> {
    inspect_progress_parsed(&Jsav::parse(bytes)?)
}

pub(crate) fn inspect_progress_parsed(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let parsed: CodeBlock = serde_json::from_slice(save.block(STATISTICS)?)
        .map_err(|e| format!("Unsupported progress statistics layout: {e}"))?;
    let stats = parsed.section.stats;
    let bases = stats.base_dictionary.values::<u32>()?;
    let items = stats.item_dictionary.values::<u32>()?;
    let mut fields = Vec::new();
    let scope = named_story_scope(stats.scopes.as_ref())?.unwrap_or(0);
    let mut add = |rows: &Rows, base_hash, item_hash, key: &str, label: &str| -> Result<()> {
        let (Some(base), Some(item)) = (index(&bases, base_hash)?, index(&items, item_hash)?) else {
            return Ok(());
        };
        if let Some(token) = rows.scoped(base, item, scope)? {
            let value: u32 = serde_json::from_str(token.get())
                .map_err(|_| format!("Invalid saved count for {label}."))?;
            fields.push(Field::info(key, label, "Recorded across the story save.", value.to_string()));
        }
        Ok(())
    };
    if let Some(totals) = stats.totals {
        add(&totals.rows("int_array")?, 0x2c89e9c5, 0xb95219d4,
            "story-missions", "Story missions completed")?;
    }
    let integers = stats.integers.rows("int_array")?;
    for (hash, key, label) in [
        (0xa1f0627e, "puzzles", "Puzzles completed"),
        (0x75e82aea, "meditations", "Meditations"),
        (0xf7ad66c4, "secrets-completed", "Secrets completed"),
        (0x03b84cfa, "discoverables-found", "Discoverables found"),
    ] {
        add(&integers, hash, 0, key, label)?;
    }
    if let Some(counts) = stats.bytes {
        add(&counts.rows("char_array")?, BOTTLE_COUNT, 0, "message-bottles", "Messages in a Bottle found")?;
    }
    Ok(fields)
}

pub fn inspect_trophies(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let mut fields = Vec::new();
    for (section, result) in [
        ("statistics", save.block(STATISTICS).and_then(trophies::fields)),
        ("meditations", meditations::fields(save)),
        ("challenges", trophy_challenges::fields(save)),
        ("missions", trophy_missions::fields(save)),
    ] {
        match result {
            Ok(mut more) => fields.append(&mut more),
            Err(reason) => fields.push(Field::info(format!("layout-{section}"), section, reason, "Unavailable")),
        }
    }
    Ok(fields)
}

pub fn edit_trophies(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let save = Jsav::parse(bytes)?;
    if key.starts_with("challenge-") { return trophy_challenges::edit(&save, key, value); }
    if key.starts_with("meditation-") || key.starts_with("meditate-") || key == "positive-mental-attitude" {
        return meditations::edit(&save, key, value);
    }
    Err("This trophy has no writable story record at that key.".into())
}

pub fn inspect(bytes: &[u8]) -> Result<Vec<Field>> {
    inspect_parsed(&Jsav::parse(bytes)?)
}

pub(crate) fn inspect_parsed(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let found = locate(save.block(STATISTICS)?)?;
    let mut fields = Vec::new();
    if !found.bottles.is_empty() {
        fields.push(all_bottles(&found.bottles))
    }
    fields.extend(
        found
            .bottles
            .into_iter()
            .chain(found.counters)
            .map(|e| e.field),
    );
    if let Ok(block) = save.block(cheats::BLOCK) {
        fields.extend(cheats::fields(block).unwrap_or_else(|e|vec![Field::info("cheat-layout","Story cheat records",e,"Unavailable")]));
    }
    if let Ok(block) = save.block(tracker::BLOCK) {
        let mut entries=tracker::fields(block).unwrap_or_else(|e|vec![Field::info("tracked-layout","Collectible tracking records",e,"Unavailable")]);
        magazines::enable_fields(&mut entries,save.block(STATISTICS)?,block);
        fields.extend(entries);
    }
    Ok(fields)
}

fn changed_block(block: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let found = locate(block)?;
    let mut changes = Vec::<(Range<usize>, String)>::new();
    if let Some(entry) = found.counters.iter().find(|e| e.field.key == key) {
        entry.field.validate(value)?;
        changes.push((entry.range.clone(), value.to_owned()));
    } else {
        let total = found.total.ok_or("These bottle records are absent.")?;
        let field = if key == ALL_BOTTLES {
            all_bottles(&found.bottles)
        } else {
            found
                .bottles
                .iter()
                .find(|e| e.field.key == key)
                .ok_or("Unknown secret or collectible field.")?
                .field
                .clone()
        };
        field.validate(value)?;
        if field.value == value {
            return Ok(block.to_vec());
        }
        let mut count = 0;
        for bottle in &found.bottles {
            let old = bottle.field.value == "true";
            let new = if key == ALL_BOTTLES {
                value == "all"
            } else if key == bottle.field.key {
                value == "true"
            } else {
                old
            };
            if old != new {
                changes.push((bottle.range.clone(), new.to_string()))
            }
            count += usize::from(new);
        }
        changes.push((total, count.to_string()));
    }
    changes.sort_by_key(|(r, _)| r.start);
    let mut cursor = 0;
    let mut updated = Vec::with_capacity(block.len() + 16);
    for (range, new) in changes {
        if range.start < cursor {
            return Err("Overlapping discovery records.".into());
        }
        updated.extend_from_slice(&block[cursor..range.start]);
        updated.extend_from_slice(new.as_bytes());
        cursor = range.end;
    }
    updated.extend_from_slice(&block[cursor..]);
    Ok(updated)
}

pub fn edit(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let save = Jsav::parse(bytes)?;
    if key.starts_with("tracked-") {return magazines::edit(&save,bytes,key,value);}
    if key.starts_with("cheat-") { return cheats::edit(&save, bytes, key, value); }
    let block = save.block(STATISTICS)?;
    let updated = changed_block(block, key, value)?;
    if updated == block {
        return Ok(bytes.to_vec());
    }
    let output = save.rebuild(&[(STATISTICS, &updated)])?;
    if !inspect(&output)?
        .iter()
        .any(|field| field.key == key && field.value == value)
    {
        return Err("Discovery edit failed its read-back check.".into());
    }
    Ok(output)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn column(data: Value) -> Value {
        json!({"$content":"int_array","$data":data})
    }

    fn fixture() -> Value {
        json!({"$0x7a47cb05":{"$0x0635cbd9":{
            "$0x50983a95":column(json!([0,COUNTERS[1].hash,COUNTERS[0].hash])),
            "$0x592f1d24":column(json!([0,123])),
            "$0x40ee3695":{
                "$0x92f37a48":column(json!([2,2,1,2])),
                "$0x4d20ff5b":column(json!([1,0,0,0])),
                "$0x46be9d78":column(json!([0,1,0,0])),
                "$0x450ce2f0":column(json!([271,272,17,3]))
            }
        }}})
    }

    #[test]
    fn resolves_named_fields_independently_of_row_order_and_excludes_other_scopes() {
        let data = serde_json::to_vec(&fixture()).unwrap();
        let fields = locate(&data).unwrap().counters;
        assert_eq!(fields[0].field.key, "secrets-completed");
        assert_eq!(&data[fields[0].range.clone()], b"3");
        assert_eq!(fields[1].field.key, "discoverables-found");
        assert_eq!(&data[fields[1].range.clone()], b"17");
    }

    #[test]
    fn refuses_duplicate_names_duplicate_rows_and_mismatched_columns() {
        for test in 0..3 {
            let mut root = fixture();
            let stats = &mut root["$0x7a47cb05"]["$0x0635cbd9"];
            match test {
                0 => {
                    stats["$0x50983a95"]["$data"][0] = json!(COUNTERS[0].hash);
                }
                1 => {
                    stats["$0x40ee3695"]["$0x46be9d78"]["$data"][1] = json!(0);
                }
                _ => {
                    stats["$0x40ee3695"]["$0x4d20ff5b"]["$data"] = json!([0]);
                }
            }
            assert!(locate(&serde_json::to_vec(&root).unwrap()).is_err());
        }
    }

    fn bottle_fixture() -> Value {
        let mut empty = fixture();
        let stats = &mut empty["$0x7a47cb05"]["$0x0635cbd9"];
        stats["$0x50983a95"]["$data"] =
            json!([0, COUNTERS[1].hash, COUNTERS[0].hash, BOTTLE_COUNT, FOUND]);
        let items: Vec<u32> = std::iter::once(0)
            .chain(BOTTLE_ITEMS.iter().rev().copied())
            .collect();
        stats["$0x592f1d24"]["$data"] = json!(items);
        stats["$0x77096582"] = json!({
            "$0x92f37a48":column(json!([4,4,4,4,4,4,4])),
            "$0x4d20ff5b":column(json!([1,2,3,4,5,6,6])),
            "$0x46be9d78":column(json!([0,0,0,0,0,0,1])),
            "$0x450ce2f0":json!([false,false,false,false,false,false,true])
        });
        stats["$0x456ae73c"] = json!({
            "$0x92f37a48":column(json!([3])),
            "$0x4d20ff5b":column(json!([0])),
            "$0x46be9d78":column(json!([0])),
            "$0x450ce2f0":{"$content":"char_array","$data":[0]}
        });
        empty
    }

    #[test]
    fn bottle_flag_and_count_round_trip_together_across_reordered_dictionary() {
        let bytes = serde_json::to_vec_pretty(&bottle_fixture()).unwrap();
        let one = changed_block(&bytes, "message-bottle-1", "true").unwrap();
        let parsed: Value = serde_json::from_slice(&one).unwrap();
        let block = &parsed["$0x7a47cb05"]["$0x0635cbd9"];
        assert_eq!(block["$0x456ae73c"]["$0x450ce2f0"]["$data"][0], 1);
        assert_eq!(
            block["$0x77096582"]["$0x450ce2f0"],
            json!([false, false, false, false, false, true, true])
        );
        assert_eq!(
            changed_block(&one, "message-bottle-1", "false").unwrap(),
            bytes
        );
        let all = changed_block(&one, ALL_BOTTLES, "all").unwrap();
        let groups = locate(&all).unwrap();
        assert_eq!(all_bottles(&groups.bottles).value, "all");
        assert_eq!(changed_block(&all, ALL_BOTTLES, "none").unwrap(), bytes);
    }

    #[test]
    fn edited_counters_and_bottles_follow_the_named_story_owner_and_default_item() {
        let mut root = bottle_fixture();
        let stats = &mut root["$0x7a47cb05"]["$0x0635cbd9"];
        stats["$0xe93457ea"] = column(json!([0xb3634b85u32, 0x5b5eeffeu32]));
        stats["$0x592f1d24"]["$data"].as_array_mut().unwrap().swap(0, 1);
        for table in ["$0x456ae73c", "$0x40ee3695", "$0x77096582"] {
            for (column, max) in [("$0x46be9d78", 1), ("$0x4d20ff5b", 1)] {
                for index in stats[table][column]["$data"].as_array_mut().unwrap() {
                    if let Some(n @ 0..=1) = index.as_u64() {
                        *index = json!(max - n);
                    }
                }
            }
        }
        let source = serde_json::to_vec(&root).unwrap();
        let counters = changed_block(&source, "secrets-completed", "11").unwrap();
        let out = changed_block(&counters, "message-bottle-1", "true").unwrap();
        let actual: Value = serde_json::from_slice(&out).unwrap();
        let stats = &mut root["$0x7a47cb05"]["$0x0635cbd9"];
        stats["$0x40ee3695"]["$0x450ce2f0"]["$data"][3] = json!(11);
        stats["$0x77096582"]["$0x450ce2f0"][5] = json!(true);
        stats["$0x456ae73c"]["$0x450ce2f0"]["$data"][0] = json!(1);
        assert_eq!(actual, root);
    }

    #[test]
    fn inconsistent_bottle_totals_are_rejected_and_unrelated_state_is_preserved() {
        let mut root = bottle_fixture();
        let total =
            &mut root["$0x7a47cb05"]["$0x0635cbd9"]["$0x456ae73c"]["$0x450ce2f0"]["$data"][0];
        *total = json!(5);
        assert!(locate(&serde_json::to_vec(&root).unwrap()).is_err());
    }
}
