//! Plain inventory leaves with a known PS5 parent, slot, ID, and quantity.
use super::*;

const TOOLS: i64 = 0xc4de1c03;
const POCKET: i64 = 0xdfb35a06;
const PANTRY: i64 = 0xd140c7b7;
const CARRIED: i64 = 0x5e21b84f;
const COUPON: i64 = 0x8966f3aa;
const FLAG: &str = "$0x63b44f39";
#[derive(Clone, Copy)]
enum Evidence {
    Local,
    HashOnly(i64),
    ExactSlot,
    ArchiveFamily,
    SampledFamily,
}

impl Evidence {
    fn description(self) -> &'static str {
        match self {
            Self::Local => "Observed in this storage type in a supplied PS5 save.",
            Self::HashOnly(_) => "An original PS5 inventory contains this standalone item with this exact slot and parent type. Display name unresolved.",
            Self::ExactSlot => "The PS5 item dictionary records this item in the tool slot.",
            Self::ArchiveFamily => "Item ID matches the supplied data.rpf and a published PS5 inventory sample. Placement follows its named storage family.",
            Self::SampledFamily => "The published PS5 inventory dictionary records this item. Placement follows its named storage family.",
        }
    }

    fn limit(self) -> i64 {
        match self {
            Self::HashOnly(max) => max,
            _ => 99,
        }
    }
}
const SPECS: &[(i64, i64, &str, Evidence)] = include!("supplies_data.rs");

fn container(group: &Group, owner: usize, slot: i64) -> Option<i64> {
    let (table, id, want_slot) = match slot {
        COUPON if owner != 1 => return None,
        TOOLS | POCKET | CARRIED | COUPON => (4, 0x4f31c2d3, [0xdea71bfa, 0xd07c7f8d][owner]),
        PANTRY => (MAIN, 0x7b3e590a, 0x28e5e6dc),
        _ => return None,
    };
    let row = unique(&group.ids[table], id).ok()??;
    if group.slots[table][row] != want_slot {
        return None;
    }
    unique(&group.parents, group.guids[table][row])
        .ok()??
        .try_into()
        .ok()
}

struct Stack<'a> {
    field: Field,
    row: Option<usize>,
    donor: Option<usize>,
    token: Option<&'a RawValue>,
    item: i64,
    slot: i64,
    parent: i64,
}

fn controls<'a>(group: &Group<'a>, owner: usize) -> Result<Vec<Stack<'a>>> {
    let table = child(group.raw, TABLES[MAIN])?;
    let members = decode::<Object>(table)?.0;
    if members.len() != 6
        || [FLAG, ITEM, QUANTITY, GUID, PARENT, SLOT]
            .iter()
            .any(|k| !members.contains_key(*k))
    {
        return Err("Unrecognized stack columns.".into());
    }
    let quantities = cells(required_array(table, QUANTITY, "int64_array")?)?;
    let flags = cells(members[FLAG])?;
    let n = group.ids[MAIN].len();
    if quantities.len() != n || flags.len() != n {
        return Err("Stack columns differ in length.".into());
    }
    let parent_ids: BTreeSet<_> = group.parents.iter().copied().collect();
    let mut out = vec![];
    let valid_leaf = |r: usize| {
        flags[r].get() == "false"
            && !parent_ids.contains(&group.guids[MAIN][r])
            && number(quantities[r]).is_ok_and(|q| (1..=i32::MAX as i64).contains(&q))
    };
    for slot in [PANTRY, POCKET, TOOLS, CARRIED, COUPON] {
        let Some(parent) = container(group, owner, slot) else {
            continue;
        };
        let mut by_item: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
        for row in 0..n {
            if group.slots[MAIN][row] == slot && group.parent_indices[MAIN][row] == parent {
                by_item.entry(group.ids[MAIN][row]).or_default().push(row);
            }
        }
        let valid = |r: usize| {
            valid_leaf(r) && (slot != TOOLS || number(quantities[r]).ok() == Some(1))
        };
        // All six destination columns are accounted for. A validated leaf under
        // this very same container can seed an empty sibling slot. GUID, item,
        // quantity, slot and parent are set explicitly; only false is copied.
        let donor = (0..n).find(|&row| {
            group.parent_indices[MAIN][row] == parent && valid_leaf(row)
                && SPECS.iter().any(|&(s, id, _, _)| {
                    s == group.slots[MAIN][row] && id == group.ids[MAIN][row]
                })
        });
        let storage = match slot {
            PANTRY => "safehouse",
            POCKET => "pocket",
            TOOLS => "tools",
            CARRIED => "carried commodity",
            _ => "coupon",
        };
        for &(_, item, name, evidence) in SPECS.iter().filter(|(s, _, _, _)| *s == slot) {
            let row = match by_item.get(&item).map(Vec::as_slice) {
                Some([r]) if valid(*r) => Some(*r),
                None if donor.is_some() && n < (i32::MAX as usize >> 4) => None,
                _ => continue,
            };
            let label = format!("Inventory {} · {name} ({storage})", owner + 1);
            let qty = row.map(|r| number(quantities[r])).transpose()?.unwrap_or(0);
            let field = if slot == TOOLS {
                let key = format!("tool-{owner}-{item:08x}");
                if row.is_some() {
                    Field::info(
                        key,
                        label,
                        "Indexed tool in this character's equipment.",
                        "owned",
                    )
                } else {
                    Field::choice(
                        key,
                        label,
                        format!("Add the tool to this character’s equipment. {}", evidence.description()),
                        "absent",
                        vec![
                            Choice::new("absent", "Leave absent"),
                            Choice::new("owned", "Add tool"),
                        ],
                    )
                }
            } else if row.is_some() && evidence.limit() == 1 && qty == 1 {
                Field::info(
                    format!("stack-{owner}-{slot:08x}-{item:08x}"),
                    label,
                    format!("One item recorded in its native storage slot. {}", evidence.description()),
                    "1",
                )
            } else {
                let detail = if row.is_some() {
                    "Quantity in this saved stack. The game may enforce a lower limit."
                } else {
                    "This stack is absent. Enter a positive quantity to create it in the matching storage slot."
                };
                Field::number(
                    format!("stack-{owner}-{slot:08x}-{item:08x}"),
                    label,
                    format!("{detail} {}", evidence.description()),
                    qty,
                    if row.is_some() { 1 } else { 0 },
                    qty.max(evidence.limit()),
                )
            };
            out.push(Stack {
                field,
                row,
                donor,
                token: row.map(|r| quantities[r]),
                item,
                slot,
                parent,
            });
        }
    }
    Ok(out)
}

pub fn inspect(bytes: &[u8]) -> Result<Vec<Field>> {
    inspect_parsed(&Jsav::parse(bytes)?)
}

pub(crate) fn inspect_parsed(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let all = groups(save.block(INVENTORY)?)?;
    let mut fields = Vec::new();
    for (i, &owner) in OWNERS.iter().enumerate() {
        if let Some(raw) = owner_group(&all, owner)? {
            fields.extend(
                controls(&Group::read(raw)?, i)?
                    .into_iter()
                    .map(|s| s.field),
            );
        }
    }
    Ok(fields)
}

pub fn edit(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let save = Jsav::parse(bytes)?;
    let block = save.block(INVENTORY)?;
    let all = groups(block)?;
    for (i, &owner) in OWNERS.iter().enumerate() {
        let Some(raw) = owner_group(&all, owner)? else {
            continue;
        };
        let group = Group::read(raw)?;
        let Some(entry) = controls(&group, i)?
            .into_iter()
            .find(|s| s.field.key == key)
        else {
            continue;
        };
        if entry.field.value == value { return Ok(bytes.to_vec()); }
        entry.field.validate(value)?;
        let count = if value == "owned" {
            1
        } else {
            value.parse().map_err(|_| "Invalid stack quantity")?
        };
        let mut edits = vec![];
        if let Some(t) = entry.token {
            let (start, end) = token_span(block, t)?;
            edits.push(Edit {
                start,
                end,
                text: count.to_string(),
            });
        } else {
            let r = entry.donor.ok_or("Missing compatible storage template")?;
            let t = child(raw, TABLES[MAIN])?;
            let parent_guid = *group.parents.get(entry.parent as usize).ok_or("Missing supply parent")?;
            let guid = fresh_guid(bytes, &all, parent_guid, 1)?;
            append_row(
                block,
                t,
                t,
                r,
                &[(GUID, guid), (ITEM, entry.item), (QUANTITY, count), (SLOT, entry.slot), (PARENT, entry.parent)],
                &mut edits,
            )?;
            append(
                block,
                required_array(raw, ITEMS, "int_array")?,
                &[((group.ids[MAIN].len() << 4) | 1).to_string()],
                &mut edits,
            )?;
        }
        let changed = apply_edits(block, edits)?;
        let after = groups(&changed)?;
        let updated =
            Group::read(owner_group(&after, owner)?.ok_or("Missing destination inventory")?)?;
        let control = controls(&updated, i)?
            .into_iter()
            .find(|s| s.field.key == key)
            .ok_or("Stack did not reopen")?;
        if control.field.value != value
            || control.row.is_none()
            || updated.index.len() != group.index.len() + usize::from(entry.row.is_none())
        {
            return Err("Stack edit failed its structural read-back.".into());
        }
        return save.rebuild(&[(INVENTORY, &changed)]);
    }
    Err("This supply edit is unavailable in the selected save.".into())
}
