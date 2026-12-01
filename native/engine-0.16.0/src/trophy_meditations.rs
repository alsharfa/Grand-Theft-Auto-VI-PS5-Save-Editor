//! Meditation visit records. Three solo visits were directly observed for Lucia and one joint
//! visit for both characters. The remaining records contribute to the combined readout.
use super::{
    index, magazines, mirrors, raw_range, Choice, Column, Field, Jsav, Result, SavedTable,
    STATISTICS,
};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::collections::HashMap;
use std::ops::Range;

const FLAG: u32 = 0xa74bee3d;
const UNIQUE: u32 = 0xe07dddc2;
const TOTAL: u32 = 0x75e82aea;
const STORY: u32 = 0x5b5eeffe;
const LUCIA: u32 = 0xb3634b85;
const JASON: u32 = 0x25350e5c;
const PARTNER: u32 = 0xa305bf01;
const CHALLENGES: u32 = 0x3000010d;
const SPOTS: [u32; 18] = [
    0x2eeb9ddd, 0x4e7cb866, 0x555feac5, 0x64a7f37a, 0x67c08f86, 0x7c6a1448, 0x8335543e, 0x8c9bb4ab,
    0x9132e266, 0xa0cfdd13, 0xa3088621, 0xaaacf0cd, 0xb448a8a1, 0xba2d8fce, 0xc37fa272, 0xc7a54f5a,
    0xe7db6b29, 0xea10142f,
];
const KNOWN_VISITS: [(u32, u32); 4] = [
    (0x2eeb9ddd, LUCIA),
    (0xc7a54f5a, LUCIA),
    (0xea10142f, LUCIA),
    (0x8335543e, PARTNER),
];
type Edits = Vec<(Range<usize>, String)>;

#[derive(Deserialize)]
struct Tables<'a> {
    #[serde(borrow, rename = "$0x50983a95")]
    bases: Column<'a>,
    #[serde(borrow, rename = "$0x592f1d24")]
    items: Column<'a>,
    #[serde(borrow, rename = "$0xe93457ea")]
    owners: Column<'a>,
    #[serde(borrow, rename = "$0x77096582")]
    flags: SavedTable<'a>,
    #[serde(borrow, rename = "$0x456ae73c")]
    unique: SavedTable<'a>,
    #[serde(borrow, rename = "$0x40ee3695")]
    totals: SavedTable<'a>,
}
struct Visits<'a> {
    flags: HashMap<u32, (&'a RawValue, bool)>,
    unique: (&'a RawValue, u32),
    totals: HashMap<u32, (&'a RawValue, u32)>,
}
fn integer(token: &RawValue) -> Result<u32> {
    token
        .get()
        .parse()
        .map_err(|_| "Invalid saved meditation count.".into())
}
fn inspect_stats(block: &[u8]) -> Result<Visits<'_>> {
    let root: HashMap<&str, HashMap<&str, Tables>> =
        serde_json::from_slice(block).map_err(|e| e.to_string())?;
    let t = root
        .get("$0x7a47cb05")
        .and_then(|v| v.get("$0x0635cbd9"))
        .ok_or("Missing meditation statistics.")?;
    let bases = t.bases.values::<u32>()?;
    let items = t.items.values::<u32>()?;
    let owners = t.owners.values::<u32>()?;
    let lookup = |dictionary: &[u32], h| {
        index(dictionary, h)?.ok_or_else(|| "Missing meditation dictionary entry.".to_string())
    };
    let story = lookup(&owners, STORY)?;
    let flag_index = lookup(&bases, FLAG)?;
    let flag_rows = t.flags.rows("bool")?;
    let mut flags = HashMap::new();
    for id in SPOTS {
        let token = flag_rows
            .scoped(flag_index, lookup(&items, id)?, story)?
            .ok_or("Missing meditation visit.")?;
        let done =
            serde_json::from_str::<bool>(token.get()).map_err(|_| "Invalid meditation flag.")?;
        flags.insert(id, (token, done));
    }
    let empty = lookup(&items, 0)?;
    let unique = t
        .unique
        .rows("char_array")?
        .scoped(lookup(&bases, UNIQUE)?, empty, story)?
        .ok_or("Missing distinct visit count.")?;
    let rows = t.totals.rows("int_array")?;
    let total_index = lookup(&bases, TOTAL)?;
    let mut totals = HashMap::new();
    for owner in [STORY, LUCIA, JASON, PARTNER] {
        let who = lookup(&owners, owner)?;
        let token = rows
            .scoped(total_index, empty, who)?
            .ok_or("Missing meditation attendance counter.")?;
        totals.insert(owner, (token, integer(token)?));
    }
    let count = integer(unique)?;
    Ok(Visits {
        flags,
        unique: (unique, count),
        totals,
    })
}
fn recorded_flags(visits: &Visits<'_>) -> u32 {
    visits.flags.values().filter(|(_, done)| *done).count() as u32
}

fn validate_counts(visits: &Visits<'_>) -> Result<()> {
    let total = visits.totals[&STORY].1;
    let individual: u64 = [LUCIA, JASON, PARTNER]
        .iter()
        .map(|owner| u64::from(visits.totals[owner].1))
        .sum();
    if visits.unique.1 != recorded_flags(visits)
        || u64::from(total) != individual
        || total < visits.unique.1
    {
        return Err("The saved meditation counters disagree with the visit records.".into());
    }
    Ok(())
}

fn mirrored_edits(block: &[u8], visits: &Visits<'_>) -> Result<Edits> {
    let total = visits.totals[&STORY].1;
    let unique = visits.unique.1;
    let next_total = total.checked_add(1).ok_or("Meditation tracker overflow.")?;
    mirrors::mirror_updates(
        block,
        &[
            (TOTAL, 0, total, next_total),
            (UNIQUE, 0, unique, unique + 1),
        ],
        None,
    )
}
fn pct(n: u32) -> f32 {
    n.min(15) as f32 / 15.0 * 100.0
}
pub(super) fn fields(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let block = save.block(STATISTICS)?;
    let v = inspect_stats(block)?;
    let n = recorded_flags(&v);
    let mut result = vec![Field::info(
        "positive-mental-attitude",
        "Distinct meditation visits",
        "Recorded visits in this story slot. The separate 100% checklist counts up to 15.",
        format!("{n} / 18"),
    )];
    let ready = validate_counts(&v).and_then(|_| {
        magazines::checklist_updates(block, UNIQUE, pct(n), pct(n))?;
        mirrored_edits(save.block(CHALLENGES)?, &v)?;
        Ok(())
    });
    // Put identified character records first, then all other visit flags in stable order.
    let known = KNOWN_VISITS.iter().map(|&(id, owner)| (id, Some(owner)));
    let other = SPOTS
        .iter()
        .filter(|id| !KNOWN_VISITS.iter().any(|(k, _)| k == *id))
        .map(|&id| (id, None));
    for (id, owner) in known.chain(other) {
        let key = format!("meditation-{id:08x}");
        let who = match owner {
            Some(LUCIA) => "Lucia visit",
            Some(PARTNER) => "Partner visit",
            _ => "Visit record",
        };
        let label = format!("{who} · {id:08X}");
        let done = v.flags[&id].1;
        if owner.is_some() && !done && ready.is_ok() {
            result.push(Field::choice(key,label,
                "Mark this visit to update the character count, story totals, completion checklist and linked challenge scores. The map location is unconfirmed.",
                "false", vec![Choice::new("false","Unvisited"), Choice::new("true","Mark visited")]));
        } else {
            let detail = if owner.is_none() {
                "The game records this visit. Its character and map location are unconfirmed."
                    .to_string()
            } else if !done {
                format!("Editing is unavailable. {}", ready.as_ref().unwrap_err())
            } else {
                "The save records this visit as complete.".to_string()
            };
            result.push(Field::info(
                key,
                label,
                detail,
                if done { "true" } else { "false" },
            ));
        }
    }
    Ok(result)
}
pub(super) fn edit(save: &Jsav<'_>, key: &str, value: &str) -> Result<Vec<u8>> {
    let (id, owner) = KNOWN_VISITS
        .iter()
        .copied()
        .find(|(id, _)| key == format!("meditation-{id:08x}"))
        .ok_or("Unknown editable meditation visit.")?;
    if value != "true" {
        return Err("Choose an unvisited record to mark visited.".into());
    }
    let block = save.block(STATISTICS)?;
    let challenge = save.block(CHALLENGES)?;
    let v = inspect_stats(block)?;
    if v.flags[&id].1 {
        return save.rebuild(&[]);
    }
    validate_counts(&v)?;
    let n = v.unique.1;
    let mut edits = magazines::checklist_updates(block, UNIQUE, pct(n), pct(n + 1))?;
    edits.push((raw_range(block, v.flags[&id].0)?, "true".into()));
    edits.push((raw_range(block, v.unique.0)?, (n + 1).to_string()));
    for who in [STORY, owner] {
        let (tok, old) = v.totals[&who];
        edits.push((
            raw_range(block, tok)?,
            old.checked_add(1)
                .ok_or("Meditation count overflow.")?
                .to_string(),
        ));
    }
    let stats = magazines::splice(block, edits)?;
    let tracker = magazines::splice(challenge, mirrored_edits(challenge, &v)?)?;
    save.rebuild(&[(STATISTICS, &stats), (CHALLENGES, &tracker)])
}
