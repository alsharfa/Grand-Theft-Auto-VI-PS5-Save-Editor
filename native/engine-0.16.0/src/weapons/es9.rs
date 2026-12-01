//! Transfer the single decoration that distinguishes the two catalogued ES9 component sets.
use super::*;

const ES9: i64 = 0x362c337e;
const CORE_KIT: i64 = 0xc4eef685;
const SECOND_KIT: i64 = 0x599a84fe;
const KIT_SLOT: i64 = 0x8fc3c407;
const EXTRA: u32 = 0xfdd8b912;
const EXTRA_SLOT: u32 = 0x39a25e94;
const FLAG: &str = "$0x63b44f39";
// IDs from the military pistol's Standard preset. Socket pairs were observed
// under its active kit in each owner's manual save and autosave.
const STANDARD: [(u32, u32); 7] = [
    (0x2ae4a682, 0xadd6759e),
    (0x3c7fcab1, 0x155872eb),
    (0x505e4b62, 0x741525ab),
    (0x629f205a, 0xfcd39fe0),
    (0x67d95084, 0x747eb7eb),
    (0x8e5fdf83, 0xd819b52f),
    (0xee48726a, 0xe5120b4e),
];

// Multiset equality. A missing part, duplicate or unrelated item never matches.
pub(super) fn preset_from_parts(ids: &[u32]) -> Option<&'static str> {
    if !STANDARD.iter().all(|(id, _)| ids.contains(id)) {
        return None;
    }
    match ids.len() {
        7 => Some("Standard"),
        8 if ids.contains(&EXTRA) => Some("Jason 01"),
        _ => None,
    }
}

struct Layout {
    parent_index: i64,
    extra_row: Option<usize>,
}

fn layout(group: &Group, owner: i64) -> Result<Layout> {
    let weapon = unique(&group.ids[WEAPONS], ES9)?.ok_or("Missing ES9")?;
    let parent_index = |guid| {
        unique(&group.parents, guid)?.map(|i| i as i64).ok_or_else(|| "Missing ES9 parent.".to_owned())
    };
    if group.slots[WEAPONS][weapon] != HOLSTERED
        || group.parent_indices[WEAPONS][weapon] != parent_index(group.root()?)?
        || !group.learned()?.contains(&ES9)
        || group.parent_indices.iter().flatten().any(|&i| {
            usize::try_from(i).map_or(true, |n| n >= group.parents.len())
        })
    {
        return Err("Unsupported ES9 storage.".into());
    }
    let weapon_table = child(group.raw, TABLES[WEAPONS])?;
    for (key, kind, expected) in [
        ("$0x37cd3fc1", "int_array", owner as u32 as i64),
        ("$0xce559722", "int_array", owner as u32 as i64),
        (QUANTITY, "int64_array", 1),
    ] {
        if integers(weapon_table, key, kind)?.get(weapon) != Some(&expected) {
            return Err("Unsupported ES9 ownership or quantity.".into());
        }
    }

    let main = child(group.raw, TABLES[MAIN])?;
    let columns = decode::<Object>(main)?.0;
    let keys = [GUID, PARENT, ITEM, SLOT, QUANTITY, FLAG];
    if columns.len() != keys.len() || keys.iter().any(|key| !columns.contains_key(*key)) {
        return Err("Unsupported ES9 component columns.".into());
    }
    let qty = integers(main, QUANTITY, "int64_array")?;
    let flags = decode::<Vec<bool>>(columns[FLAG])?;
    if qty.len() != group.ids[MAIN].len() || flags.len() != qty.len() {
        return Err("Uneven ES9 component columns.".into());
    }
    let primary = unique(&group.ids[MAIN], CORE_KIT)?.ok_or("Missing ES9 kit.")?;
    let secondary = unique(&group.ids[MAIN], SECOND_KIT)?.ok_or("Missing second ES9 kit.")?;
    let kits = group.children(group.guids[WEAPONS][weapon])?;
    if kits.len() != 2 || !kits.contains(&(MAIN,primary)) || !kits.contains(&(MAIN,secondary))
        || group.slots[MAIN][primary] != KIT_SLOT || group.slots[MAIN][secondary] != KIT_SLOT
        || qty[primary] != 1 || qty[secondary] != 1 || !flags[primary] || flags[secondary]
        || !group.children(group.guids[MAIN][secondary])?.is_empty()
    {
        return Err("Unsupported ES9 kits.".into());
    }
    let kit_guid = group.guids[MAIN][primary];
    let mut parts = Vec::new();
    let mut extra_row = None;
    for (table, row) in group.children(kit_guid)? {
        if table != MAIN || qty[row] != 1 || !flags[row] || group.parents.contains(&group.guids[MAIN][row]) {
            return Err("Unsupported ES9 component row.".into());
        }
        let item = u32::try_from(group.ids[MAIN][row]).map_err(|_| "Invalid ES9 item ID.")?;
        let socket = u32::try_from(group.slots[MAIN][row]).map_err(|_| "Invalid ES9 socket.")?;
        if (item, socket) == (EXTRA, EXTRA_SLOT) {
            extra_row = Some(row);
        } else if !STANDARD.contains(&(item,socket)) {
            return Err("Unrecognized ES9 component and socket.".into());
        }
        parts.push(item);
    }
    if preset_from_parts(&parts).is_none() || unique(&group.ids[MAIN], i64::from(EXTRA))? != extra_row {
        return Err("ES9 parts do not match a supported preset.".into());
    }
    Ok(Layout { parent_index: parent_index(kit_guid)?, extra_row })
}

fn transfer(save: &[u8], all: &[&RawValue], dst: &Group, dest: usize, src: &Group) -> Result<(usize,i64,i64)> {
    let target = layout(dst, OWNERS[dest])?;
    let donor = layout(src, OWNERS[1-dest])?;
    if target.extra_row.is_some() || dst.index.len() >= 4095 {
        return Err("The ES9 already has this component or the inventory is full.".into());
    }
    let row = donor.extra_row.ok_or("Missing source component on the Jason 01 ES9.")?;
    let original = src.guids[MAIN][row];
    if guid_mentions(save, original) != 1 {
        return Err("The ES9 source component has additional references.".into());
    }
    Ok((row, target.parent_index, fresh_guid(save, all, original, 1)?))
}

pub(super) fn inspect(save: &[u8], all: &[&RawValue], dst: &Group, dest: usize, src: &Group) -> Option<Field> {
    let key = format!("es9-jason-part-{dest}");
    let inventory = format!("Inventory {}", dest+1);
    let detail = "Jason 01 decoration 0xFDD8B912, stored in socket 0x39A25E94.";
    if layout(dst, OWNERS[dest]).ok()?.extra_row.is_some() {
        return Some(Field::info(key,format!("Jason 01 ES9 decoration in {inventory}"),detail,"owned"));
    }
    transfer(save, all, dst, dest, src).ok()?;
    Some(Field::choice(key, format!("Copy Jason 01 ES9 decoration to {inventory}"),
        "Copy decoration 0xFDD8B912 from the other stored ES9 into this Standard ES9.", "absent",
        vec![Choice::new("absent","Leave Standard"), Choice::new("owned","Copy Jason 01 decoration")]))
}

pub(super) fn copy(save: &[u8], block: &[u8], all: &[&RawValue], dest: usize) -> Result<Vec<u8>> {
    let get = |i: usize| Group::read(owner_group(all, OWNERS[i])?.ok_or("Missing inventory.")?);
    let src = get(1-dest)?;
    let dst = get(dest)?;
    let (row, target_parent, guid) = transfer(save, all, &dst, dest, &src)?;
    let mut edits = Vec::new();
    append_row(block, child(src.raw, TABLES[MAIN])?, child(dst.raw, TABLES[MAIN])?, row,
        &[(PARENT,target_parent),(GUID,guid)], &mut edits)?;
    let new_row = dst.ids[MAIN].len();
    let index_entry = ((new_row << 4) | 1) as i64;
    append(block, required_array(dst.raw, ITEMS, "int_array")?, &[index_entry.to_string()], &mut edits)?;
    let out = apply_edits(block, edits)?;
    let after = groups(&out)?;
    let changed = Group::read(owner_group(&after, OWNERS[dest])?.ok_or("Missing edited inventory.")?)?;
    let checked = layout(&changed, OWNERS[dest])?;
    if checked.extra_row != Some(new_row) || checked.parent_index != target_parent
        || changed.guids[MAIN][new_row] != guid || changed.index.last()!=Some(&index_entry)
        || changed.index[..changed.index.len()-1] != dst.index || changed.parents != dst.parents
        || owner_group(&after, OWNERS[1-dest])?.map(RawValue::get) != Some(src.raw.get())
    {
        return Err("ES9 transfer failed its read-back.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_sets_match_only_complete_presets() {
        let mut stock: Vec<_> = STANDARD.iter().rev().map(|&(id,_)|id).collect();
        assert_eq!(preset_from_parts(&stock), Some("Standard"));
        stock.push(EXTRA);
        assert_eq!(preset_from_parts(&stock), Some("Jason 01"));
        stock[2] = stock[0];
        assert_eq!(preset_from_parts(&stock), None);
        stock.truncate(3);
        assert_eq!(preset_from_parts(&stock), None);
    }
}
