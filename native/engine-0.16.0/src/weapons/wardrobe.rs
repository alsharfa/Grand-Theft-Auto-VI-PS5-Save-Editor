//! Owned archive-matched garments and native PlayerSavedOutfits preferences.
use super::*;
use std::sync::OnceLock;

const GARMENTS: usize = 3;
const WARDROBE: i64 = 0x350bcc77;
const FLAGS: &str = "$0x63b44f39";
const SLOTS: &[(i64, &str)] = include!("wardrobe_slots.rs");
const APPEARANCE: u32 = 0x9653b39d;
const PREFERRED: &str = "$0x8272bc03";
const ACTIVE: &str = "$0x6a7e136d";

pub(super) fn kit_names() -> &'static BTreeMap<i64, &'static str> {
    static NAMES: OnceLock<BTreeMap<i64, &str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        include_str!("garments.tsv")
            .lines()
            .filter_map(|line| {
                let (hex, name) = line.split_once('\t')?;
                Some((i64::from_str_radix(hex, 16).ok()?, name))
            })
            .collect()
    })
}

struct GarmentSlot<'a> {
    field: Field,
    entries: Vec<(String, &'a RawValue)>,
}

fn garments<'a>(group: &Group<'a>, i: usize) -> Result<Vec<GarmentSlot<'a>>> {
    let Some(wardrobe) = unique(&group.ids[MAIN], WARDROBE)? else {
        return Ok(vec![]);
    };
    if group.slots[MAIN][wardrobe] != 0x3dabbfa7 {
        return Ok(vec![]);
    }
    let Some(parent) = unique(&group.parents, group.guids[MAIN][wardrobe])? else {
        return Ok(vec![]);
    };
    let t = child(group.raw, TABLES[GARMENTS])?;
    if group.ids[GARMENTS].is_empty() {
        return Ok(vec![]);
    }
    let flags = cells(child(t, FLAGS)?)?;
    let qty = integers(t, QUANTITY, "int64_array")?;
    let wear = integers(t, "$0x9dac6294", "int_array")?;
    let n = group.ids[GARMENTS].len();
    if [flags.len(), qty.len(), wear.len()].iter().any(|&k| k != n) {
        return Err("Uneven garment columns.".into());
    }
    let names = kit_names();
    let mut out = vec![];
    for &(slot, name) in SLOTS {
        let rows: Vec<_> = (0..n)
            .filter(|&r| {
                group.slots[GARMENTS][r] == slot
                    && group.parent_indices[GARMENTS][r] == parent as i64
            })
            .collect();
        let mut entries = vec![];
        let mut options = vec![];
        let mut current = None;
        let mut seen = BTreeSet::new();
        let valid = rows.iter().all(|&r| {
            let id = group.ids[GARMENTS][r];
            let Some(label) = names.get(&id) else {
                return false;
            };
            if !seen.insert(id) || qty[r] != 1 {
                return false;
            }
            let value = format!("{id:08x}");
            match flags[r].get() {
                "true" if current.is_none() => current = Some(value.clone()),
                "false" => (),
                _ => return false,
            };
            options.push(Choice::new(value.clone(), *label));
            entries.push((value, flags[r]));
            true
        });
        if !valid || entries.is_empty() {
            continue;
        }
        options.sort_by(|a, b| a.label.cmp(&b.label));
        options.insert(0, Choice::new("none", "No garment flagged"));
        let value = current.unwrap_or_else(|| "none".into());
        let field=Field::choice(format!("wear-{i}-{slot:08x}"),format!("Inventory {} · {name}",i+1),
            "Set the equipped flag for an owned garment in this wardrobe slot. Saved outfit preferences are separate.",value,options);
        out.push(GarmentSlot { field, entries });
    }
    Ok(out)
}

struct Outfit<'a> {
    field: Field,
    token: &'a RawValue,
}

fn hex_value(v: &RawValue) -> Result<u32> {
    let s = decode::<&str>(v)?;
    if s.len() != 10 || !s.starts_with("0x") {
        return Err("Unexpected outfit hash.".into());
    }
    u32::from_str_radix(&s[2..], 16).map_err(|_| "Invalid outfit hash.".into())
}

fn outfits(block: &[u8]) -> Result<Vec<Outfit<'_>>> {
    let root = serde_json::from_slice::<&RawValue>(block).map_err(|e| e.to_string())?;
    let players = cells(child(
        child(child(root, "$0x7a47cb05")?, "$0x9653b39d")?,
        "$0x32fe6867",
    )?)?;
    let mut found = BTreeSet::new();
    let mut out = vec![];
    for p in players {
        let actor = hex_value(child(p, "$key")?)?;
        // Each alternate was recorded as this actor's actual active slot in an input save.
        let (name, alternate) = match actor {
            0x072b3ff4 => ("Jason", 0x1116fccb),
            0xd058819f => ("Lucia", 0xebb951c3),
            _ => continue,
        };
        if !found.insert(actor) {
            return Err("Duplicate appearance owner.".into());
        }
        let token = child(child(p, PREFERRED)?, "$data")?;
        let preferred = hex_value(token)?;
        let active = hex_value(child(child(p, ACTIVE)?, "$data")?)?;
        let mut counts = BTreeMap::new();
        for record in cells(child(p, "$0x05d6ce7c")?)? {
            let id = hex_value(child(record, "$key")?)?;
            let count = cells(child(record, "$0xfb5bb20d")?)?.len();
            if counts.insert(id, count).is_some() {
                return Err("Ambiguous saved outfit slot.".into());
            }
        }
        let options: Vec<_> = BTreeSet::from([0x9d26590d, alternate, active, preferred])
            .into_iter()
            .filter_map(|id| {
                let count = *counts.get(&id)?;
                if count == 0 {
                    return None;
                }
                let active = if id == active { " · active" } else { "" };
                Some(Choice::new(
                    format!("{id:08x}"),
                    format!("Slot {id:08X} · {count} kit references{active}"),
                ))
            })
            .collect();
        let value = format!("{preferred:08x}");
        if options.len() < 2 || !options.iter().any(|o| o.value == value) {
            continue;
        }
        let field=Field::choice(format!("outfit-preferred-{actor:08x}"),format!("{name} · preferred saved outfit"),
            "Choose a populated slot recorded as active or preferred for this actor. This changes the saved preference.",value,options);
        out.push(Outfit { field, token });
    }
    Ok(out)
}

fn inspect_garments(block: &[u8]) -> Result<Vec<Field>> {
    let all = groups(block)?;
    let mut fields = vec![];
    for (i, &owner) in OWNERS.iter().enumerate() {
        if let Some(raw) = owner_group(&all, owner)? {
            let group = Group::read(raw)?;
            fields.extend(garments(&group, i)?.into_iter().map(|s| s.field));
            fields.extend(
                wardrobe_grants::controls(&group, i)?
                    .into_iter()
                    .map(|s| s.field),
            );
        }
    }
    Ok(fields)
}

pub fn inspect(bytes: &[u8]) -> Result<Vec<Field>> {
    inspect_parsed(&Jsav::parse(bytes)?)
}

pub(crate) fn inspect_parsed(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let gar = save.block(INVENTORY).and_then(inspect_garments);
    let pref = save
        .block(APPEARANCE)
        .and_then(outfits)
        .map(|v| v.into_iter().map(|o| o.field).collect::<Vec<_>>());
    match (gar, pref) {
        (Ok(mut a), Ok(b)) => {
            a.extend(b);
            Ok(a)
        }
        (Ok(a), Err(_)) | (Err(_), Ok(a)) if !a.is_empty() => Ok(a),
        (Err(e), _) | (_, Err(e)) => Err(e),
    }
}

pub fn edit(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let save = Jsav::parse(bytes)?;
    let id = if key.starts_with("outfit-preferred-") {
        APPEARANCE
    } else {
        INVENTORY
    };
    let block = save.block(id)?;
    let mut edits = vec![];
    if id == APPEARANCE {
        let entry = outfits(block)?
            .into_iter()
            .find(|s| s.field.key == key)
            .ok_or("Unknown outfit preference")?;
        entry.field.validate(value)?;
        if entry.field.value == value {
            return Ok(bytes.to_vec());
        }
        let (start, end) = token_span(block, entry.token)?;
        edits.push(Edit {
            start,
            end,
            text: format!("\"0x{value}\""),
        });
    } else {
        let all = groups(block)?;
        for (i, &owner) in OWNERS.iter().enumerate() {
            let Some(raw) = owner_group(&all, owner)? else {
                continue;
            };
            let group = Group::read(raw)?;
            if key.starts_with("garment-") {
                let Some(entry) = wardrobe_grants::controls(&group, i)?
                    .into_iter()
                    .find(|e| e.field.key == key)
                else {
                    continue;
                };
                entry.field.validate(value)?;
                if entry.field.value == value {
                    return Ok(bytes.to_vec());
                }
                edits = wardrobe_grants::grant(bytes, block, &all, &group, &entry)?;
                break;
            }
            let Some(entry) = garments(&group, i)?
                .into_iter()
                .find(|s| s.field.key == key)
            else {
                continue;
            };
            entry.field.validate(value)?;
            if entry.field.value == value {
                return Ok(bytes.to_vec());
            }
            for (kit, tok) in entry.entries {
                let flag = if value == kit { "true" } else { "false" };
                if tok.get() != flag {
                    let (start, end) = token_span(block, tok)?;
                    edits.push(Edit {
                        start,
                        end,
                        text: flag.into(),
                    });
                }
            }
            break;
        }
    }
    if edits.is_empty() {
        return Err("No matching wardrobe edit.".into());
    }
    let changed = save.rebuild(&[(id, &apply_edits(block, edits)?)])?;
    if !inspect(&changed)?
        .iter()
        .any(|f| f.key == key && f.value == value)
    {
        return Err("Wardrobe edit did not reopen.".into());
    }
    Ok(changed)
}
