//! Inventory-backed weapon records in PPSA01547 JSAV v3 story saves.
mod es9;
pub mod loadout;
pub mod supplies;
pub mod wardrobe;
mod wardrobe_grants;
mod view;
pub use view::{inspect_inventories, InventoryView};

use crate::content::{Choice, Field};
use crate::jsav::Jsav;
use serde::de::{self, Deserialize, MapAccess, Visitor};
use serde_json::value::RawValue;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

type Result<T> = std::result::Result<T, String>;
const INVENTORY: u32 = 0xd3f59a5e;
const TABLES: [&str; 5] = [
    "$0xfc8f2620",
    "$0x6ebbccb1",
    "$0xc500ddf4",
    "$0x9098d12e",
    "$0x1085013f",
];
const MAIN: usize = 0;
const WEAPONS: usize = 2;
const GUID: &str = "$0xb4bfeab1";
const PARENT: &str = "$0xc5730137";
const ITEM: &str = "$0xbe8e255c";
const SLOT: &str = "$0x12ae4287";
const QUANTITY: &str = "$0xe3fead7a";
const ITEMS: &str = "$0xabb1e011";
const PARENTS: &str = "$0xd558e4da";
const KNOWN: &str = "$0x62edb0ef";
const OWNERS: [i64; 2] = [-1073741822, -1073741821];
const AMMO_SLOT: i64 = 0xb0117842;
const KNIFE: i64 = 0x6b992eee;
const KNIFE_KIT: i64 = 0xc3885855;
const COLLECTION: i64 = 0x7a2bba25;
const COLLECTION_SLOT: i64 = 0x5ff915fb;
const HOLSTERED: i64 = 0x7a78c04d;
const AMMO: [(i64, &str); 11] = [
    (0x743d4f54, "Pistol ammo"),
    (0x6c7d23b8, "SMG ammo"),
    (0x2144350e, "Frag grenade count"),
    (0x7bcb8955, "Tactical rifle ammo"),
    (0x90083d3b, "Shotgun ammo"),
    (0x0fbfda6f, "Small game rifle ammo"),
    (0x0d05319f, "Assault rifle ammo"),
    (0x64356159, "Revolver ammo"),
    (0x4c98087b, "Sniper rifle ammo"),
    (0x5633f9d5, "Molotov count"),
    (0x785b097b, "Speargun ammo"),
];
const SPECS: [(i64, &str); 10] = [
    (0x5595784f, "Unarmed"),
    (0x362c337e, "Girardi ES9"),
    (0x6b992eee, "Knife"),
    (0xccca787d, "Fishing rod"),
    (0x5694b416, "Wortham W-22"),
    (0x517ab3f0, "Molotov"),
    (0xe685e32f, "Hawk & Little Mediator"),
    (0xf6a49c8c, "Shrewsbury Hobo"),
    (0xa120af7b, "High-tech binoculars"),
    (0xeba4bbde, "Flashlight"),
];

struct Object<'a>(BTreeMap<String, &'a RawValue>);
impl<'a> Deserialize<'a> for Object<'a> {
    fn deserialize<D: de::Deserializer<'a>>(decoder: D) -> std::result::Result<Self, D::Error> {
        struct Members;
        impl<'a> Visitor<'a> for Members {
            type Value = Object<'a>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a save object with unique keys")
            }
            fn visit_map<M: MapAccess<'a>>(
                self,
                mut map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                let mut members = BTreeMap::new();
                while let Some((key, value)) = map.next_entry::<String, &'a RawValue>()? {
                    if members.insert(key, value).is_some() {
                        return Err(de::Error::custom("duplicate inventory field"));
                    }
                }
                Ok(Object(members))
            }
        }
        decoder.deserialize_map(Members)
    }
}
fn decode<'a, T: Deserialize<'a>>(v: &'a RawValue) -> Result<T> {
    serde_json::from_str(v.get()).map_err(|e| format!("Unsupported weapon inventory: {e}"))
}
fn number(v: &RawValue) -> Result<i64> {
    decode(v)
}
fn child<'a>(v: &'a RawValue, key: &str) -> Result<&'a RawValue> {
    decode::<Object>(v)?
        .0
        .get(key)
        .copied()
        .ok_or_else(|| format!("Missing inventory field {key}"))
}
fn cells(v: &RawValue) -> Result<Vec<&RawValue>> {
    decode(v)
}
fn typed_array<'a>(table: &'a RawValue, key: &str, kind: &str) -> Result<Option<&'a RawValue>> {
    let column = decode::<Object>(child(table, key)?)?;
    if column
        .0
        .get("$content")
        .and_then(|x| decode::<&str>(x).ok())
        != Some(kind)
    {
        return Err(format!("Unsupported column type for {key}"));
    }
    Ok(column.0.get("$data").copied())
}
fn integers(table: &RawValue, key: &str, kind: &str) -> Result<Vec<i64>> {
    typed_array(table, key, kind)?
        .map(decode)
        .transpose()
        .map(Option::unwrap_or_default)
}
fn unique(values: &[i64], wanted: i64) -> Result<Option<usize>> {
    let mut hits = values.iter().enumerate().filter(|(_, v)| **v == wanted);
    let first = hits.next().map(|(i, _)| i);
    if hits.next().is_some() {
        return Err("Ambiguous inventory record.".into());
    }
    Ok(first)
}
fn groups(block: &[u8]) -> Result<Vec<&RawValue>> {
    let root: &RawValue = serde_json::from_slice(block).map_err(|e| e.to_string())?;
    let group_array = child(
        child(child(root, "$0x7a47cb05")?, "$0xd3f59a5e")?,
        "$0x789bdd41",
    )?;
    cells(group_array)
}
fn owner_group<'a>(all: &[&'a RawValue], owner: i64) -> Result<Option<&'a RawValue>> {
    let mut found = None;
    for &g in all {
        if number(child(g, "$0x3e226822")?)? == owner && found.replace(g).is_some() {
            return Err("Duplicate player inventory identifier.".into());
        }
    }
    Ok(found)
}
fn ammo_rows(g: &RawValue) -> Result<Vec<(i64, &'static str, &RawValue, i64)>> {
    let t = child(g, TABLES[MAIN])?;
    let ids = integers(t, ITEM, "int_array")?;
    let slots = integers(t, SLOT, "int_array")?;
    let qty = typed_array(t, QUANTITY, "int64_array")?
        .map(cells)
        .transpose()?
        .unwrap_or_default();
    if ids.len() != slots.len() || ids.len() != qty.len() {
        return Err("Ammunition columns have different lengths.".into());
    }
    let positions = integers(g, ITEMS, "int_array")?;
    let mut out = Vec::new();
    for (id, label) in AMMO {
        let mut matches = (0..ids.len()).filter(|&r| ids[r] == id && slots[r] == AMMO_SLOT);
        let Some(row) = matches.next() else { continue };
        if matches.next().is_some()
            || positions
                .iter()
                .filter(|&&p| p == ((row as i64) << 4 | 1))
                .count()
                != 1
        {
            return Err(format!(
                "Missing or duplicated ammunition index for {label}."
            ));
        }
        let n = number(qty[row])?;
        if n < 0 {
            return Err(format!("Unsupported negative quantity for {label}."));
        }
        out.push((id, label, qty[row], n));
    }
    Ok(out)
}

#[derive(Clone)]
struct Edit {
    start: usize,
    end: usize,
    text: String,
}
fn token_span(block: &[u8], token: &RawValue) -> Result<(usize, usize)> {
    let b = token.get().as_bytes();
    let offset = (b.as_ptr() as usize)
        .checked_sub(block.as_ptr() as usize)
        .ok_or("Outside inventory")?;
    let end = offset
        .checked_add(b.len())
        .ok_or("Invalid inventory token")?;
    if block.get(offset..end) != Some(b) {
        return Err("Invalid inventory token".into());
    }
    Ok((offset, end))
}
fn apply_edits(block: &[u8], mut edits: Vec<Edit>) -> Result<Vec<u8>> {
    edits.sort_by_key(|e| e.start);
    let mut result = Vec::with_capacity(block.len() + 900);
    let mut cursor = 0;
    for e in edits {
        if e.start < cursor {
            return Err("Overlapping inventory changes".into());
        }
        result.extend_from_slice(&block[cursor..e.start]);
        result.extend_from_slice(e.text.as_bytes());
        cursor = e.end;
    }
    result.extend_from_slice(&block[cursor..]);
    Ok(result)
}
fn append(block: &[u8], array: &RawValue, values: &[String], edits: &mut Vec<Edit>) -> Result<()> {
    let old = cells(array)?;
    let (_, end) = token_span(block, array)?;
    if block.get(end - 1) != Some(&b']') {
        return Err("Malformed inventory array".into());
    }
    let prefix = if old.is_empty() { "" } else { "," };
    edits.push(Edit {
        start: end - 1,
        end: end - 1,
        text: format!("{prefix}{}", values.join(",")),
    });
    Ok(())
}
fn required_array<'a>(v: &'a RawValue, key: &str, kind: &str) -> Result<&'a RawValue> {
    typed_array(v, key, kind)?.ok_or_else(|| format!("Missing populated inventory column {key}"))
}

pub(crate) struct Group<'a> {
    pub(crate) raw: &'a RawValue,
    pub(crate) ids: [Vec<i64>; 5],
    pub(crate) guids: [Vec<i64>; 5],
    pub(crate) parent_indices: [Vec<i64>; 5],
    pub(crate) slots: [Vec<i64>; 5],
    pub(crate) parents: Vec<i64>,
    pub(crate) index: Vec<i64>,
}
impl<'a> Group<'a> {
    pub(crate) fn read(raw: &'a RawValue) -> Result<Self> {
        let get = |key, kind| -> Result<[Vec<i64>; 5]> {
            let mut cols = Vec::new();
            for tab in TABLES {
                cols.push(integers(child(raw, tab)?, key, kind)?);
            }
            cols.try_into().map_err(|_| "Missing item table".into())
        };
        let g = Self {
            raw,
            ids: get(ITEM, "int_array")?,
            guids: get(GUID, "int64_array")?,
            slots: get(SLOT, "int_array")?,
            parent_indices: get(PARENT, "int_array")?,
            parents: integers(raw, PARENTS, "int64_array")?,
            index: integers(raw, ITEMS, "int_array")?,
        };
        let mut expected = BTreeSet::new();
        let mut all_ids = BTreeSet::new();
        for tab in 0..5 {
            let n = g.ids[tab].len();
            if [
                g.guids[tab].len(),
                g.slots[tab].len(),
                g.parent_indices[tab].len(),
            ]
            .iter()
            .any(|&k| k != n)
            {
                return Err("Uneven weapon inventory tables".into());
            }
            for i in 0..n {
                if !all_ids.insert(g.guids[tab][i]) {
                    return Err("Duplicate item GUID".into());
                }
                expected.insert((i as i64) << 4 | tab as i64 + 1);
            }
        }
        if g.index.len() != expected.len()
            || g.index.iter().copied().collect::<BTreeSet<_>>() != expected
        {
            return Err("Incomplete weapon inventory index".into());
        }
        if g.parents.iter().collect::<BTreeSet<_>>().len() != g.parents.len() {
            return Err("Duplicate parent GUID".into());
        }
        Ok(g)
    }
    fn root(&self) -> Result<i64> {
        let r = unique(&self.ids[MAIN], COLLECTION)?.ok_or("Missing weapon collection")?;
        if self.slots[MAIN][r] != COLLECTION_SLOT {
            return Err("Unsupported weapon collection slot".into());
        }
        Ok(self.guids[MAIN][r])
    }
    pub(crate) fn children(&self, guid: i64) -> Result<Vec<(usize, usize)>> {
        let Some(p) = unique(&self.parents, guid)? else {
            return Ok(vec![]);
        };
        Ok(self
            .parent_indices
            .iter()
            .enumerate()
            .flat_map(|(tab, idx)| {
                idx.iter()
                    .enumerate()
                    .filter(move |(_, x)| **x == p as i64)
                    .map(move |(row, _)| (tab, row))
            })
            .collect())
    }
    fn learned(&self) -> Result<Vec<i64>> {
        let mut list = Vec::new();
        for item in cells(child(self.raw, KNOWN)?)? {
            let text = decode::<&str>(child(item, "$data")?)?;
            list.push(
                i64::from_str_radix(text.strip_prefix("0x").ok_or("Invalid weapon list")?, 16)
                    .map_err(|_| "Invalid weapon list")?,
            );
        }
        if list.windows(2).any(|v| v[0] >= v[1]) {
            return Err("Unrecognized weapon list ordering".into());
        }
        Ok(list)
    }
}

struct KnifeTemplate {
    weapon: usize,
    kit: usize,
}
fn knife_template(g: &Group, owner: i64) -> Result<KnifeTemplate> {
    let w = unique(&g.ids[WEAPONS], KNIFE)?.ok_or("No source knife")?;
    let current = g.parent_indices[WEAPONS][w];
    if g.slots[WEAPONS][w] != HOLSTERED
        || usize::try_from(current).ok().and_then(|i| g.parents.get(i)) != Some(&g.root()?)
        || !g.learned()?.contains(&KNIFE)
    {
        return Err("The source knife is not the supported stored variant.".into());
    }
    let t = child(g.raw, TABLES[WEAPONS])?;
    let checks = [
        ("$0x4b22373a", 0),
        ("$0xc0251e62", 0xffffffff),
        ("$0x73d707b5", 0),
        ("$0xce559722", 0),
        ("$0x37cd3fc1", owner as u32 as i64),
        (QUANTITY, 1),
    ];
    for (k, expected) in checks {
        let col = child(child(t, k)?, "$data")?;
        if cells(col)?.get(w).map(|tok| number(tok)).transpose()? != Some(expected) {
            return Err("Unsupported knife configuration.".into());
        }
    }
    let kids = g.children(g.guids[WEAPONS][w])?;
    let [(MAIN, kit)] = kids.as_slice() else {
        return Err("Unsupported knife components.".into());
    };
    if g.ids[MAIN][*kit] != KNIFE_KIT
        || g.slots[MAIN][*kit] != 0x71213e59
        || !g.children(g.guids[MAIN][*kit])?.is_empty()
    {
        return Err("Unsupported knife component tree.".into());
    }
    Ok(KnifeTemplate {
        weapon: w,
        kit: *kit,
    })
}
fn can_receive(g: &Group) -> Result<()> {
    let root = g.root()?;
    if unique(&g.parents, root)?.is_none()
        || unique(&g.ids[WEAPONS], KNIFE)?.is_some()
        || g.learned()?.contains(&KNIFE)
        || g.index.len() + 2 > 4095
    {
        return Err("Destination already has the knife or lacks room for its records.".into());
    }
    Ok(())
}
fn append_row(
    block: &[u8],
    source: &RawValue,
    target: &RawValue,
    row: usize,
    overrides: &[(&str, i64)],
    edits: &mut Vec<Edit>,
) -> Result<()> {
    let a = decode::<Object>(source)?.0;
    let b = decode::<Object>(target)?.0;
    if a.keys().ne(b.keys()) {
        return Err("Source and destination tables differ".into());
    }
    let n = integers(source, GUID, "int64_array")?.len();
    let m = integers(target, GUID, "int64_array")?.len();
    for (key, src) in a {
        let tgt = b[&key];
        let (src, tgt) = if src.get().starts_with('[') && tgt.get().starts_with('[') {
            (src, tgt)
        } else {
            if child(src, "$content")?.get() != child(tgt, "$content")?.get() {
                return Err("Mismatched item column types".into());
            }
            (child(src, "$data")?, child(tgt, "$data")?)
        };
        let from = cells(src)?;
        if from.len() != n || cells(tgt)?.len() != m {
            return Err("Uneven item columns".into());
        }
        let new = overrides
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, n)| n.to_string())
            .unwrap_or_else(|| from[row].get().to_owned());
        append(block, tgt, &[new], edits)?;
    }
    Ok(())
}
fn guid_mentions(save: &[u8], guid: i64) -> usize {
    let needle = guid.to_string();
    save.windows(needle.len())
        .filter(|w| *w == needle.as_bytes())
        .count()
}

fn fresh_guid(save: &[u8], all: &[&RawValue], example: i64, n: i64) -> Result<i64> {
    let prefix = example >> 32;
    let mut largest = example;
    for &group in all {
        for table in TABLES {
            for value in integers(child(group, table)?, GUID, "int64_array")? {
                if value >> 32 == prefix {
                    largest = largest.max(value)
                }
            }
        }
        for value in integers(group, PARENTS, "int64_array")? {
            if value >> 32 == prefix {
                largest = largest.max(value)
            }
        }
    }
    let last = largest
        .checked_add(n)
        .ok_or("No item identifiers available")?;
    if last >> 32 != prefix || ((largest + 1)..=last).any(|v| guid_mentions(save, v) != 0) {
        return Err("No unused inventory identifiers available.".into());
    }
    Ok(largest + 1)
}

// Compare the character-specific container with the existing tactical-rifle stack
// in the same inventory. Both player inventories have this stable reference.
fn ammo_anchor(g: &Group, owner_index: usize) -> Result<i64> {
    let anchor = unique(&g.ids[MAIN], 0x7bcb8955)?.ok_or("Missing ammunition storage reference")?;
    let container = unique(&g.ids[4], 0x4f31c2d3)?.ok_or("Missing ammunition container")?;
    let parent = g.parent_indices[MAIN][anchor];
    let expected_slot = [0xdea71bfa, 0xd07c7f8d][owner_index];
    if g.slots[MAIN][anchor] != AMMO_SLOT
        || g.slots[4][container] != expected_slot
        || usize::try_from(parent).ok().and_then(|p| g.parents.get(p))
            != Some(&g.guids[4][container])
    {
        return Err("Unrecognized ammunition storage.".into());
    }
    Ok(parent)
}

fn ammo_template(src: &Group, src_parent: i64, item: i64) -> Result<usize> {
    let row = unique(&src.ids[MAIN], item)?.ok_or("Missing source ammunition stack")?;
    if src.slots[MAIN][row] != AMMO_SLOT
        || src.parent_indices[MAIN][row] != src_parent
        || src.parents.contains(&src.guids[MAIN][row])
    {
        return Err("Unsupported ammunition attachments.".into());
    }
    let t = decode::<Object>(child(src.raw, TABLES[MAIN])?)?.0;
    let known: [&str; 6] = [GUID, PARENT, ITEM, SLOT, QUANTITY, "$0x63b44f39"];
    if t.len() != known.len()
        || known.iter().any(|k| !t.contains_key(*k))
        || cells(t["$0x63b44f39"])?.get(row).map(|f| f.get()) != Some("false")
    {
        return Err("Unsupported ammunition stack schema.".into());
    }
    Ok(row)
}

fn add_ammo(
    save: &[u8],
    block: &[u8],
    all: &[&RawValue],
    dest: usize,
    item: i64,
    count: i64,
) -> Result<Vec<u8>> {
    let get = |i| {
        owner_group(all, OWNERS[i])?
            .ok_or_else(|| "Missing character inventory.".to_owned())
            .and_then(Group::read)
    };
    let src = get(1 - dest)?;
    let dst = get(dest)?;
    if unique(&dst.ids[MAIN], item)?.is_some() || dst.index.len() >= 4095 || count < 1 {
        return Err("Ammunition stack is already present or cannot be added.".into());
    }
    let row = ammo_template(&src, ammo_anchor(&src, 1 - dest)?, item)?;
    let target = ammo_anchor(&dst, dest)?;
    let original_guid = src.guids[MAIN][row];
    if guid_mentions(save, original_guid) != 1 {
        return Err("The source ammunition has additional references.".into());
    }
    let new_guid = fresh_guid(save, all, original_guid, 1)?;
    let mut edits = Vec::new();
    append_row(
        block,
        child(src.raw, TABLES[MAIN])?,
        child(dst.raw, TABLES[MAIN])?,
        row,
        &[(PARENT, target), (GUID, new_guid), (QUANTITY, count)],
        &mut edits,
    )?;
    append(
        block,
        required_array(dst.raw, ITEMS, "int_array")?,
        &[((dst.ids[MAIN].len() << 4) | 1).to_string()],
        &mut edits,
    )?;
    let out = apply_edits(block, edits)?;
    let after = groups(&out)?;
    let new = Group::read(owner_group(&after, OWNERS[dest])?.ok_or("Missing target inventory")?)?;
    let new_row = ammo_template(&new, ammo_anchor(&new, dest)?, item)?;
    if new.guids[MAIN][new_row] != new_guid
        || owner_group(&after, OWNERS[1 - dest])?.map(RawValue::get) != Some(src.raw.get())
    {
        return Err("Ammunition grant failed its read-back.".into());
    }
    Ok(out)
}

fn copy_knife(
    save_bytes: &[u8],
    block: &[u8],
    all: &[&RawValue],
    dst_idx: usize,
) -> Result<Vec<u8>> {
    let src_idx = 1 - dst_idx;
    let get = |i| {
        owner_group(all, OWNERS[i])?
            .ok_or_else(|| "Missing player inventory.".to_string())
            .and_then(Group::read)
    };
    let src = get(src_idx)?;
    let dst = get(dst_idx)?;
    let donor = knife_template(&src, OWNERS[src_idx])?;
    can_receive(&dst)?;
    let weapon_id = fresh_guid(save_bytes, all, src.guids[WEAPONS][donor.weapon], 2)?;
    let kit_id = weapon_id + 1;
    let dst_parent = unique(&dst.parents, dst.root()?)?.ok_or("Missing collection parent")? as i64;
    let mut edits = Vec::new();
    append_row(
        block,
        child(src.raw, TABLES[WEAPONS])?,
        child(dst.raw, TABLES[WEAPONS])?,
        donor.weapon,
        &[
            (GUID, weapon_id),
            (PARENT, dst_parent),
            ("$0x37cd3fc1", OWNERS[dst_idx] as u32 as i64),
        ],
        &mut edits,
    )?;
    append_row(
        block,
        child(src.raw, TABLES[MAIN])?,
        child(dst.raw, TABLES[MAIN])?,
        donor.kit,
        &[(GUID, kit_id), (PARENT, dst.parents.len() as i64)],
        &mut edits,
    )?;
    append(
        block,
        required_array(dst.raw, PARENTS, "int64_array")?,
        &[weapon_id.to_string()],
        &mut edits,
    )?;
    append(
        block,
        required_array(dst.raw, ITEMS, "int_array")?,
        &[
            ((dst.ids[WEAPONS].len() << 4) | 3).to_string(),
            ((dst.ids[MAIN].len() << 4) | 1).to_string(),
        ],
        &mut edits,
    )?;
    let known = child(dst.raw, KNOWN)?;
    let sorted = dst.learned()?;
    let pos = sorted.partition_point(|&h| h < KNIFE);
    let value = format!("{{\"$data\":\"0x{KNIFE:08x}\"}}");
    if pos == sorted.len() {
        append(block, known, &[value], &mut edits)?
    } else {
        let off = token_span(block, cells(known)?[pos])?.0;
        edits.push(Edit {
            start: off,
            end: off,
            text: format!("{value},"),
        });
    }
    let rebuilt = apply_edits(block, edits)?;
    let new_groups = groups(&rebuilt)?;
    let new_target =
        Group::read(owner_group(&new_groups, OWNERS[dst_idx])?.ok_or("Missing copied weapon")?)?;
    let actual = knife_template(&new_target, OWNERS[dst_idx])?;
    if new_target.guids[WEAPONS][actual.weapon] != weapon_id
        || new_target.guids[MAIN][actual.kit] != kit_id
        || owner_group(&new_groups, OWNERS[src_idx])?.map(RawValue::get) != Some(src.raw.get())
    {
        return Err("Knife copy failed its inventory read-back.".into());
    }
    Ok(rebuilt)
}

pub fn inspect(bytes: &[u8]) -> Result<Vec<Field>> {
    inspect_parsed(&Jsav::parse(bytes)?)
}

pub(crate) fn inspect_parsed(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let all = groups(save.block(INVENTORY)?)?;
    let mut out = Vec::new();
    for (i, &owner) in OWNERS.iter().enumerate() {
        let Some(g) = owner_group(&all, owner)? else {
            continue;
        };
        let name = format!("Inventory {}", i + 1);
        for (item, label, _, n) in ammo_rows(g)? {
            out.push(Field::number(
                format!("ammo-{i}-{item:08x}"),
                format!("{name} · {label}"),
                "Existing ammunition stack. The game may cap quantities when loading.",
                n,
                0,
                9999.max(n),
            ));
        }
        let t = child(g, TABLES[WEAPONS])?;
        let specs = integers(t, ITEM, "int_array")?;
        let index = integers(g, ITEMS, "int_array")?;
        let mut stored = Vec::new();
        for (r, h) in specs.iter().enumerate() {
            if index
                .iter()
                .filter(|&&v| v == ((r as i64) << 4 | 3))
                .count()
                != 1
            {
                return Err("Incomplete weapon index.".into());
            }
            let Some((_, label)) = SPECS.iter().find(|(spec, _)| spec == h) else {
                continue;
            };
            if *h != 0x5595784f {
                stored.push(*label)
            }
        }
        if !stored.is_empty() {
            out.push(Field::info(
                format!("gear-{i}"),
                format!("{name} weapons and tools"),
                "Named equipment with an indexed inventory record.",
                stored.join(", "),
            ))
        }
        if let (Ok(dst), Some(other)) = (Group::read(g), owner_group(&all, OWNERS[1 - i])?) {
            let own = unique(&dst.ids[WEAPONS], KNIFE)?;
            let donor = Group::read(other);
            if let Ok(ref src) = donor {
                if let Some(field) = es9::inspect(save.as_bytes(), &all, &dst, i, src) {
                    out.push(field);
                }
                if let (Ok(_), Ok(source_anchor)) = (ammo_anchor(&dst, i), ammo_anchor(src, 1 - i))
                {
                    if dst.index.len() < 4095 {
                        for (id, label) in AMMO {
                            if unique(&dst.ids[MAIN], id)? == None
                                && ammo_template(src, source_anchor, id).is_ok()
                            {
                                out.push(Field::number(format!("ammo-{i}-{id:08x}"),format!("{name} · {label}"),
                                    "No stack yet. Enter a quantity to copy this ammunition type from the other inventory.",0,0,9999));
                            }
                        }
                    }
                }
            }
            if own.is_none()
                && can_receive(&dst).is_ok()
                && donor
                    .and_then(|s| knife_template(&s, OWNERS[1 - i]))
                    .is_ok()
            {
                out.push(Field::choice(format!("knife-{i}"),format!("Add Knife to {name}"),"Copy the existing knife and its component from the other inventory into this weapon collection.","absent",vec![Choice::new("absent","Leave absent"),Choice::new("owned","Add Knife")]));
            } else if own.is_some() && knife_template(&dst, owner).is_ok() {
                out.push(Field::info(
                    format!("knife-{i}"),
                    format!("Knife in {name}"),
                    "Weapon and component records present.",
                    "owned",
                ));
            }
        }
    }
    Ok(out)
}

pub fn edit(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let save = Jsav::parse(bytes)?;
    let block = save.block(INVENTORY)?;
    let all = groups(block)?;
    let fields = inspect(bytes)?;
    let field = fields
        .iter()
        .find(|v| v.key == key)
        .ok_or("Requested weapon edit is unavailable in this inventory.")?;
    field.validate(value)?;
    if field.value == value {
        return Ok(bytes.to_vec());
    }
    let mut modified = None;
    for (i, &owner) in OWNERS.iter().enumerate() {
        if key == format!("es9-jason-part-{i}") && value == "owned" {
            modified = Some(es9::copy(bytes, block, &all, i)?);
            break;
        }
        if key == format!("knife-{i}") && value == "owned" {
            modified = Some(copy_knife(bytes, block, &all, i)?);
            break;
        }
        if let Some(group) = owner_group(&all, owner)? {
            for (item, _, token, _) in ammo_rows(group)? {
                if key == format!("ammo-{i}-{item:08x}") {
                    let (start, end) = token_span(block, token)?;
                    modified = Some(apply_edits(
                        block,
                        vec![Edit {
                            start,
                            end,
                            text: value.to_string(),
                        }],
                    )?);
                    break;
                }
            }
        }
        if modified.is_some() {
            break;
        }
        if let Some((id, _)) = AMMO
            .iter()
            .find(|(id, _)| key == format!("ammo-{i}-{id:08x}"))
        {
            modified = Some(add_ammo(
                bytes,
                block,
                &all,
                i,
                *id,
                value.parse().map_err(|_| "Invalid ammunition quantity")?,
            )?);
            break;
        }
    }
    let out = save.rebuild(&[(INVENTORY, &modified.ok_or("No matching weapon edit")?)])?;
    if !inspect(&out)?
        .iter()
        .any(|f| f.key == key && f.value == value)
    {
        return Err("Weapon edit failed read-back.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn column(kind: &str, values: Value) -> Value {
        json!({"$content":kind,"$data":values})
    }

    fn ammo_fixture(ids: &[i64], slots: &[i64], qty: &[i64], indices: &[i64]) -> Box<RawValue> {
        serde_json::value::to_raw_value(&json!({
            "$0xfc8f2620":{
                "$0xbe8e255c":column("int_array",json!(ids)),
                "$0x12ae4287":column("int_array",json!(slots)),
                "$0xe3fead7a":column("int64_array",json!(qty))},
            "$0xabb1e011":column("int_array",json!(indices)),
            "other":100}))
        .unwrap()
    }

    #[test]
    fn ammo_edits_only_an_indexed_matching_stack() {
        let e = ammo_fixture(
            &[AMMO[0].0, AMMO[0].0],
            &[AMMO_SLOT, 3],
            &[100, 100],
            &[1, 17],
        );
        let rows = ammo_rows(&e).unwrap();
        assert_eq!(rows.len(), 1);
        let bytes = e.get().as_bytes();
        let (start, end) = token_span(bytes, rows[0].2).unwrap();
        let changed = apply_edits(
            bytes,
            vec![Edit {
                start,
                end,
                text: "3456".into(),
            }],
        )
        .unwrap();
        let expected = ammo_fixture(
            &[AMMO[0].0, AMMO[0].0],
            &[AMMO_SLOT, 3],
            &[3456, 100],
            &[1, 17],
        );
        assert_eq!(changed, expected.get().as_bytes());
    }
    #[test]
    fn ammo_refuses_duplicate_stacks_or_index_entries() {
        let item = AMMO[0].0;
        for (slots, index) in [
            (vec![AMMO_SLOT, AMMO_SLOT], vec![1, 17]),
            (vec![AMMO_SLOT, 3], vec![1, 1]),
            (vec![AMMO_SLOT, 3], vec![17]),
        ] {
            let e = ammo_fixture(&[item, item], &slots, &[10, 8], &index);
            assert!(ammo_rows(&e).is_err());
        }
    }
    #[test]
    fn append_leaves_prior_row_contents_byte_exact() {
        let bytes = br#"{"a":[0, 1,2],"b":    [3],"c":[]}"#;
        let obj: &RawValue = serde_json::from_slice(bytes).unwrap();
        let mut changes = vec![];
        append(
            bytes,
            child(obj, "a").unwrap(),
            &["14".into(), "33".into()],
            &mut changes,
        )
        .unwrap();
        append(bytes, child(obj, "c").unwrap(), &["9".into()], &mut changes).unwrap();
        assert_eq!(
            apply_edits(bytes, changes).unwrap(),
            br#"{"a":[0, 1,2,14,33],"b":    [3],"c":[9]}"#
        );
    }
    #[test]
    fn refuses_duplicate_object_keys_and_ambiguous_indices() {
        let d: &RawValue = serde_json::from_str(r#"{"a":1,"a":2}"#).unwrap();
        assert!(child(d, "a").is_err());
        assert!(unique(&[1, 2, 1], 1).is_err());
    }
}
