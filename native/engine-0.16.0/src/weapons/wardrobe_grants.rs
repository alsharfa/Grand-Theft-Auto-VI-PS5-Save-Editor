//! Add unequipped native garments and compatible variants backed by wardrobe archive records.
use super::*;
const GARMENTS: usize = 3;
const WARDROBE: i64 = 0x350bcc77;
const BODY_SLOT: i64 = 0x20f5cbcb;
const WEAR: &str = "$0x9dac6294";
const FLAG: &str = "$0x63b44f39";
const TEMPLATES: &[(i64, i64, i64, i64)] = include!("garment_templates.rs");

const VARIANTS: &[(i64, i64, i64, i64, i64)] = include!("garment_variants.rs");

pub(super) struct Grant {
    pub field: Field,
    body_row: usize,
    kit: i64,
    slot: i64,
    status: i64,
}

fn wardrobe_parent(g: &Group, i: usize) -> Result<Option<usize>> {
    let Some(wardrobe) = unique(&g.ids[MAIN], WARDROBE)? else {
        return Ok(None);
    };
    let Some(character) = unique(&g.ids[4], 0x4f31c2d3)? else {
        return Ok(None);
    };
    let Some(character_parent) = unique(&g.parents, g.guids[4][character])? else {
        return Ok(None);
    };
    if g.parent_indices[MAIN][wardrobe] != character_parent as i64
        || g.slots[MAIN][wardrobe] != 0x3dabbfa7
        || g.slots[4][character] != [0xdea71bfa, 0xd07c7f8d][i]
    {
        return Ok(None);
    }
    unique(&g.parents, g.guids[MAIN][wardrobe])
}

/// Exact, positive wardrobe rows belonging to this inventory's own character.
/// Other indexed item tables can contain the same ID for unrelated reasons.
pub(super) fn owned_kits(g: &Group, i: usize) -> Result<Option<BTreeSet<String>>> {
    let Some(parent) = wardrobe_parent(g, i)? else { return Ok(None) };
    let table = child(g.raw, TABLES[GARMENTS])?;
    let quantities = integers(table, QUANTITY, "int64_array")?;
    let rows = &g.ids[GARMENTS];
    if quantities.len() != rows.len() {
        return Err("Uneven wardrobe quantities.".into());
    }
    let mut owned = BTreeSet::new();
    for (row, &id) in rows.iter().enumerate() {
        if g.parent_indices[GARMENTS][row] == parent as i64 && quantities[row] == 1 {
            if (i32::MIN as i64..=u32::MAX as i64).contains(&id) {
                owned.insert(format!("{:08x}", id as u32));
            }
        }
    }
    Ok(Some(owned))
}

pub(super) fn controls(g: &Group, i: usize) -> Result<Vec<Grant>> {
    let Some(parent) = wardrobe_parent(g, i)? else { return Ok(vec![]) };
    let rows = &g.ids[GARMENTS];
    if rows.is_empty() || rows.len() >= (i32::MAX as usize >> 4) {
        return Ok(vec![]);
    }
    let tab = child(g.raw, TABLES[GARMENTS])?;
    let obj = decode::<Object>(tab)?.0;
    let schema = [GUID, PARENT, ITEM, SLOT, QUANTITY, FLAG, WEAR];
    if obj.len() != schema.len() || schema.iter().any(|k| !obj.contains_key(*k)) {
        return Ok(vec![]);
    }
    let flags = cells(obj[FLAG])?;
    let counts = integers(tab, QUANTITY, "int64_array")?;
    let wear = integers(tab, WEAR, "int_array")?;
    if [flags.len(), counts.len(), wear.len()]
        .iter()
        .any(|&n| n != rows.len())
    {
        return Err("Uneven wardrobe columns.".into());
    }
    let bodies: Vec<_> = (0..rows.len())
        .filter(|&r| {
            g.slots[GARMENTS][r] == BODY_SLOT && g.parent_indices[GARMENTS][r] == parent as i64
        })
        .collect();
    let [body_row] = bodies.as_slice() else {
        return Ok(vec![]);
    };
    let body_row = *body_row;
    if flags[body_row].get() != "false" || counts[body_row] != 1 {
        return Ok(vec![]);
    }
    let body = rows[body_row];
    let present: BTreeSet<_> = g.ids.iter().flatten().map(|&id| id as u32).collect();
    let mut grants = vec![];
    let native = TEMPLATES.iter().map(|&(b, k, s, w)| (b, k, s, w, None));
    let variants = VARIANTS.iter().map(|&(b, k, s, w, anchor)| (b, k, s, w, Some(anchor)));
    for (base, kit, slot, status, anchor) in native.chain(variants) {
        if base != body {
            continue;
        }
        let Some(label) = super::wardrobe::kit_names().get(&kit) else {
            continue;
        };
        let key = format!("garment-{i}-{kit:08x}");
        let label = format!("Inventory {} · {label}", i + 1);
        let field = if present.contains(&(kit as u32)) {
            let Ok(Some(row)) = unique(rows, kit) else {
                continue;
            };
            if g.parent_indices[GARMENTS][row] != parent as i64
                || g.slots[GARMENTS][row] != slot
                || counts[row] != 1
            {
                continue;
            }
            Field::info(
                key,
                label,
                "Archive kit found in its matching wardrobe slot.",
                "owned",
            )
        } else {
            let detail = match anchor {
                Some(id) => format!("Add this unequipped archive variant. It shares the style, category and wear-state list of native garment 0x{id:08X}. Its declared wear state is 0x{status:08X}."),
                None => "Add the unequipped garment using a recorded PS5 row for this wardrobe body.".into(),
            };
            Field::choice(
                key,
                label,
                detail,
                "absent",
                vec![
                    Choice::new("absent", "Leave absent"),
                    Choice::new("owned", "Add garment"),
                ],
            )
        };
        grants.push(Grant {
            field,
            body_row,
            kit,
            slot,
            status,
        });
    }
    grants.sort_by(|a, b| a.field.label.cmp(&b.field.label));
    Ok(grants)
}

pub(super) fn grant(
    bytes: &[u8],
    block: &[u8],
    all: &[&RawValue],
    g: &Group,
    entry: &Grant,
) -> Result<Vec<Edit>> {
    let mut edits = vec![];
    let guid = fresh_guid(bytes, all, g.guids[GARMENTS][entry.body_row], 1)?;
    // The body row anchors the live parent and GUID namespace. The selected kit,
    // slot and wear state come from the native template or its archive-verified variant.
    let tab = child(g.raw, TABLES[GARMENTS])?;
    append_row(
        block,
        tab,
        tab,
        entry.body_row,
        &[
            (GUID, guid),
            (ITEM, entry.kit),
            (SLOT, entry.slot),
            (QUANTITY, 1),
            (WEAR, entry.status),
        ],
        &mut edits,
    )?;
    append(
        block,
        required_array(g.raw, ITEMS, "int_array")?,
        &[((g.ids[GARMENTS].len() << 4) | (GARMENTS + 1)).to_string()],
        &mut edits,
    )?;
    Ok(edits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_archive_variant_has_a_unique_key_and_matching_native_anchor() {
        let mut keys: BTreeSet<_> = TEMPLATES.iter().map(|&(body, kit, _, _)| (body, kit)).collect();
        assert!(!VARIANTS.is_empty());
        for &(body, kit, slot, status, anchor) in VARIANTS {
            assert!(keys.insert((body, kit)));
            assert!(TEMPLATES.iter().any(|&(b, k, s, _)| (b, k, s) == (body, anchor, slot)));
            assert!(TEMPLATES.iter().any(|&(b, _, s, w)| (b, s, w) == (body, slot, status)));
            assert!(super::super::wardrobe::kit_names().contains_key(&kit));
        }
    }
}
