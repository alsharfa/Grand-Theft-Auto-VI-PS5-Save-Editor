//! Magazine discovery updates its unique-collectible mark and two cached
//! completion figures. Preserve all JSON tokens outside those four values.
use super::{
    index, raw_range, tracker, Choice, Column, Field, Jsav, Result, SavedTable, STATISTICS,
};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::collections::HashMap;
use std::ops::Range;

pub const MAGAZINES: [u32; 8] = [
    0x1740a366, 0x05063356, 0x4b05caad, 0x9bc2e95d, 0xb99ae042, 0x082aef7e, 0x34c31cda, 0xdbbb16b1,
];
const MAGAZINE_LINE: u32 = 0xa224761e;
const LINES: [(u32, u8); 35] = [
    (0xae6e9c22, 50),
    (0x9cf7e52d, 6),
    (0x336165a1, 3),
    (0xff8e60ab, 2),
    (0x394a10cc, 2),
    (0x03db1ca3, 2),
    (0x9fd5c77f, 2),
    (0x986f9d9b, 2),
    (0x830d57d1, 2),
    (0xf2100f6e, 2),
    (0x7aee1fa5, 2),
    (0x45d2d4c4, 2),
    (0x064b814a, 1),
    (0x09055145, 1),
    (0x3854e2d1, 1),
    (0x3c1ff692, 1),
    (MAGAZINE_LINE, 1),
    (0xe07dddc2, 1),
    (0x66d7b9dd, 1),
    (0x69ed6abb, 1),
    (0x8b41af94, 1),
    (0xd70bb3fc, 1),
    (0x785b43aa, 1),
    (0x3568f5fe, 1),
    (0xe92206e3, 1),
    (0xda956bab, 1),
    (0xef2d00a2, 1),
    (0x57682bab, 1),
    (0xed95c41d, 1),
    (0x0a1a8fe7, 1),
    (0xa1a4b648, 1),
    (0xa49f352b, 1),
    (0x7fdaf325, 1),
    (0x7f85cc27, 1),
    (0xe759c3f0, 1),
];

#[derive(Deserialize)]
struct Stats<'a> {
    #[serde(borrow, rename = "$0x50983a95")]
    bases: Column<'a>,
    #[serde(borrow, rename = "$0x592f1d24")]
    items: Column<'a>,
    #[serde(borrow, rename = "$0xe93457ea")]
    scopes: Column<'a>,
    #[serde(borrow, rename = "$0x0d49085d")]
    percentages: SavedTable<'a>,
}

struct Percentages {
    item: Range<usize>,
    summary: Range<usize>,
    next_item: f32,
    next_sum: f32,
}

fn percent(n: u32) -> f32 {
    (n.min(30) as f32 / 30.0) * 100.0
}

fn calculate(
    block: &[u8],
    line: u32,
    update: impl FnOnce(f32) -> Result<f32>,
) -> Result<Percentages> {
    if !LINES.iter().any(|&(id, _)| id == line) {
        return Err("Unknown completion checklist item.".into());
    }
    let mut root: HashMap<String, HashMap<String, Stats>> =
        serde_json::from_slice(block).map_err(|e| e.to_string())?;
    let s = root
        .get_mut("$0x7a47cb05")
        .and_then(|r| r.remove("$0x0635cbd9"))
        .ok_or("Missing progress table.")?;
    let bases = s.bases.values::<u32>()?;
    let items = s.items.values::<u32>()?;
    let scope = index(&s.scopes.values::<u32>()?, 0x5b5eeffe)?
        .ok_or("Missing story owner for the completion checklist.")?;
    let b = index(&bases, 0xd3526971)?.ok_or("Missing checklist statistic.")?;
    let rows = s.percentages.rows("float_array")?;
    let get = |id| -> Result<(&RawValue, f32)> {
        let i = index(&items, id)?.ok_or("Missing checklist item.")?;
        let token = rows
            .scoped(b, i, scope)?
            .ok_or("Missing checklist percentage.")?;
        let v = token
            .get()
            .parse::<f32>()
            .map_err(|_| "Invalid completion percentage.")?;
        if !(0.0..=100.0).contains(&v) {
            return Err("Unsupported completion percentage.".into());
        }
        Ok((token, v))
    };
    let (item, current) = get(line)?;
    let (summary, old) = get(0)?;
    let next = update(current)?;
    if !(0.0..=100.0).contains(&next) {
        return Err("Unsupported completion percentage.".into());
    }
    let (mut prior, mut future) = (0.0f32, 0.0f32);
    for (id, w) in LINES {
        let (_, v) = get(id)?;
        let weight = f32::from(w) / 100.0;
        prior += weight * v;
        future += weight * if id == line { next } else { v };
    }
    if (prior - old).abs() > 0.00001 {
        return Err("Cached story completion disagrees with the 35 checklist lines.".into());
    }
    Ok(Percentages {
        item: raw_range(block, item)?,
        summary: raw_range(block, summary)?,
        next_item: next,
        next_sum: future,
    })
}

fn progress(block: &[u8]) -> Result<Percentages> {
    calculate(block, MAGAZINE_LINE, |current| {
        let count = (current * 30.0 / 100.0).round() as u32;
        if (percent(count) - current).abs() > 0.00001 {
            return Err("Magazine completion doesn't match a whole count.".into());
        }
        Ok(percent(count + 1))
    })
}

/// Recompute one item and the weighted story total against the original checklist.
pub(super) fn checklist_updates(
    block: &[u8],
    item: u32,
    expected: f32,
    next: f32,
) -> Result<Vec<(Range<usize>, String)>> {
    let change = calculate(block, item, |current| {
        if (expected - current).abs() > 0.00001 || !expected.is_finite() {
            return Err("The saved checklist disagrees with its item records.".into());
        }
        Ok(next)
    })?;
    Ok(vec![
        (change.item, change.next_item.to_string()),
        (change.summary, change.next_sum.to_string()),
    ])
}

#[derive(Deserialize)]
struct Unique<'a> {
    #[serde(borrow, rename = "$0x2c99b768")]
    ids: Column<'a>,
    #[serde(borrow, rename = "$0xa7cc5745")]
    times: Column<'a>,
    #[serde(borrow, rename = "$0xcab27d5f")]
    flags: Column<'a>,
}
#[derive(Deserialize)]
struct Track<'a> {
    #[serde(borrow, rename = "$0xbc515b02")]
    unique: Unique<'a>,
}

struct Marker {
    read: bool,
    time: Range<usize>,
    flag: Range<usize>,
}
fn markers(block: &[u8]) -> Result<HashMap<u32, Marker>> {
    let mut root: HashMap<String, HashMap<String, Track>> =
        serde_json::from_slice(block).map_err(|e| e.to_string())?;
    let u = root
        .get_mut("$0x7a47cb05")
        .and_then(|r| r.remove("$0xe4fcc5fa"))
        .ok_or("Missing unique collectible tracker.")?
        .unique;
    let ids = u.ids.values::<i64>()?;
    let times: Vec<&RawValue> =
        serde_json::from_str(u.times.data.get()).map_err(|_| "Invalid collectible times.")?;
    let flags: Vec<&RawValue> =
        serde_json::from_str(u.flags.data.get()).map_err(|_| "Invalid collectible flags.")?;
    if u.times.kind != "int64_array"
        || u.flags.kind != "char_array"
        || times.len() != ids.len()
        || flags.len() != ids.len()
    {
        return Err("Unsupported unique collectible layout.".into());
    }
    let mut found = HashMap::new();
    for (i, id) in ids.into_iter().enumerate() {
        if !(i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&id) {
            return Err("Invalid unique collectible identifier.".into());
        }
        let id = id as u32;
        if !MAGAZINES.contains(&id) {
            continue;
        }
        let read = match (times[i].get(), flags[i].get()) {
            ("0", "0") => false,
            ("1", "5") => true,
            _ => continue,
        };
        if found
            .insert(
                id,
                Marker {
                    read,
                    time: raw_range(block, times[i])?,
                    flag: raw_range(block, flags[i])?,
                },
            )
            .is_some()
        {
            return Err("Repeated magazine identifier.".into());
        }
    }
    Ok(found)
}

fn id_for(key: &str) -> Option<u32> {
    let k = key.strip_prefix("tracked-")?;
    let id = u32::from_str_radix(k, 16).ok()?;
    (k == format!("{id:08x}") && MAGAZINES.contains(&id)).then_some(id)
}

fn field(id: u32, name: &str, read: bool) -> Field {
    let mut choices = vec![Choice::new("recorded", "Mark as found")];
    if !read {
        choices.insert(0, Choice::new("unmarked", "Unmarked"));
    }
    Field::choice(format!("tracked-{id:08x}"),name,
        "Updates this magazine’s discovery marker, the books and magazines checklist, and the overall story completion percentage.",
        if read{"recorded"}else{"unmarked"},choices)
}

// Keep all ordinary collectible statuses available when special-purpose writes
// cannot validate the additional completion fields in a different game version.
pub fn enable_fields(fields: &mut [Field], stat_block: &[u8], tracking: &[u8]) {
    if progress(stat_block).is_err() {
        return;
    }
    let Ok(markers) = markers(tracking) else {
        return;
    };
    for f in fields {
        let Some(id) = id_for(&f.key) else { continue };
        if let Some(m) = markers.get(&id) {
            *f = field(id, &f.label, m.read)
        }
    }
}

pub(super) fn splice(block: &[u8], mut edits: Vec<(Range<usize>, String)>) -> Result<Vec<u8>> {
    edits.sort_by_key(|(r, _)| r.start);
    let mut result = Vec::with_capacity(block.len() + 24);
    let mut at = 0;
    for (r, v) in edits {
        if r.start < at {
            return Err("Overlapping progress fields.".into());
        }
        result.extend_from_slice(&block[at..r.start]);
        result.extend_from_slice(v.as_bytes());
        at = r.end;
    }
    result.extend_from_slice(&block[at..]);
    Ok(result)
}

pub fn edit(save: &Jsav, original: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let id = id_for(key).ok_or("This collectible has a read-only tracking record.")?;
    let stat = save.block(STATISTICS)?;
    let tracking = save.block(tracker::BLOCK)?;
    // Reject ambiguity across both collectible tables, including duplicated rows.
    if !tracker::fields(tracking)?.iter().any(|f| f.key == key) {
        return Err("No unique tracked item for this identifier.".into());
    }
    let p = progress(stat)?;
    let mut all = markers(tracking)?;
    let mark = all.remove(&id).ok_or("Unrecognized magazine record.")?;
    let f = field(id, "Magazine", mark.read);
    f.validate(value)?;
    if f.value == value {
        return Ok(original.to_vec());
    }
    let tracking_out = splice(
        tracking,
        vec![(mark.time, "1".into()), (mark.flag, "5".into())],
    )?;
    let stat_out = splice(
        stat,
        vec![
            (p.item, p.next_item.to_string()),
            (p.summary, p.next_sum.to_string()),
        ],
    )?;
    if !markers(&tracking_out)?.get(&id).is_some_and(|m| m.read) {
        return Err("Magazine verification failed.".into());
    }
    progress(&stat_out)?;
    save.rebuild(&[(tracker::BLOCK, &tracking_out), (STATISTICS, &stat_out)])
}
