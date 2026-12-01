//! Read-only comparison of indexed items, linked by their per-inventory parent GUIDs.
use super::*;
#[path = "es9_catalog.rs"]
mod catalog;
use serde::Serialize;

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct InventoryView {
    /// Indexed rows by item ID. A record count is independent of any stack quantity.
    pub indexed_items: BTreeMap<String, usize>,
    /// Confirmed garment IDs from this owner's wardrobe, or None when unrecognized.
    pub wardrobe_kits: Option<BTreeSet<String>>,
    pub gear: Vec<Gear>,
    pub ammo: Vec<AmmoStack>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Gear {
    pub id: String,
    pub label: String,
    pub alias: Option<&'static str>,
    pub parts: Vec<Part>,
    pub preset: Option<&'static str>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Part {
    pub id: String,
    pub slot: String,
    pub depth: usize,
    pub catalog_attachment: bool,
    pub catalog_slot: Option<&'static str>,
    /// Includes each ancestor's item and slot, independent of table ordering or instance GUIDs.
    pub path: String,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct AmmoStack {
    pub id: String,
    pub label: &'static str,
    pub alias: Option<&'static str>,
    pub quantity: String,
}

// Literal identifiers in the supplied common.rpf whose lowercase Jenkins hashes
// match independently indexed items in the decoded story save.
fn common_name(id: i64) -> Option<&'static str> {
    match id {
        0x362c337e => Some("WEAPONSPEC_PISTOL_MILITARY_DEFAULT"),
        0x743d4f54 => Some("AMMO_PISTOL"),
        0x7bcb8955 => Some("AMMO_MARKSMAN"),
        0x90083d3b => Some("AMMO_SHOTGUN"),
        0x0fbfda6f => Some("AMMO_SPORTING"),
        0x0d05319f => Some("AMMO_RIFLE"),
        0x64356159 => Some("AMMO_REVOLVER"),
        0x4c98087b => Some("AMMO_SNIPER"),
        0x785b097b => Some("AMMO_LAUNCHED_SPEAR"),
        _ => None,
    }
}

type ChildMap = BTreeMap<i64, Vec<(usize, usize)>>;

fn component_rows(group: &Group, children: &ChildMap, root: i64, weapon_id: i64) -> Result<Vec<Part>> {
    let mut result = Vec::new();
    let mut visited = BTreeSet::from([root]);
    let mut pending = vec![(root, String::new(), 0usize)];
    while let Some((parent, prefix, depth)) = pending.pop() {
        let Some(items) = children.get(&parent) else { continue };
        if depth >= 64 {
            return Err("Component tree exceeds the supported depth.".into());
        }
        for &(table, row) in items {
            let guid = group.guids[table][row];
            if !visited.insert(guid) {
                return Err("Component tree contains a repeated record.".into());
            }
            let id = format!("{:08x}", group.ids[table][row] as u32);
            let slot = format!("{:08x}", group.slots[table][row] as u32);
            let path = format!("{prefix}/{id}@{slot}");
            pending.push((guid, path.clone(), depth + 1));
            let family = if weapon_id == 0x362c337e {
                catalog::family_for(group.ids[table][row] as u32)
            } else {
                None
            };
            result.push(Part {
                id, slot, depth: depth + 1, path,
                catalog_attachment: family.is_some(),
                catalog_slot: family.and_then(catalog::family_label),
            });
        }
    }
    result.sort_by(|a,b| a.path.cmp(&b.path));
    Ok(result)
}

fn part_set_preset(parts: &[Part]) -> Option<&'static str> {
    const MOUNT: &str = "/c4eef685@8fc3c407";
    const PREFIX: &str = "/c4eef685@8fc3c407/";
    if parts.iter().filter(|p| p.path == MOUNT).count() != 1 {
        return None;
    }
    let mut ids = Vec::new();
    for part in parts.iter().filter(|p| p.path.starts_with(PREFIX)) {
        if part.depth != 2 {
            return None;
        }
        ids.push(u32::from_str_radix(&part.id, 16).ok()?);
    }
    super::es9::preset_from_parts(&ids)
}

fn read_owner(raw: &RawValue, owner: usize) -> Result<InventoryView> {
    let g = Group::read(raw)?;
    let mut children = ChildMap::new();
    for (table, indices) in g.parent_indices.iter().enumerate() {
        for (row, &index) in indices.iter().enumerate() {
            let parent = usize::try_from(index).ok().and_then(|i| g.parents.get(i))
                .ok_or("An inventory parent index is out of range.")?;
            children.entry(*parent).or_default().push((table, row));
        }
    }
    let mut gear = Vec::new();
    for (row, &item) in g.ids[WEAPONS].iter().enumerate() {
        if item == 0x5595784f { continue; } // Unarmed is a placeholder, not carried equipment.
        let id = format!("{:08x}", item as u32);
        let label = SPECS.iter().find(|(spec,_)| *spec == item).map(|(_,name)| name.to_string())
            .or_else(|| super::loadout::weapon_name(item).map(str::to_owned))
            .unwrap_or_else(|| format!("Item 0x{id}"));
        let parts = component_rows(&g, &children, g.guids[WEAPONS][row], item)?;
        let preset = if item == 0x362c337e { part_set_preset(&parts) } else { None };
        gear.push(Gear { id, label, alias: common_name(item), parts, preset });
    }
    let ammo = ammo_rows(raw)?.into_iter().map(|(item,label,_,quantity)| AmmoStack {
        id: format!("{item:08x}"), label, alias: common_name(item), quantity: quantity.to_string()
    }).collect();
    let mut indexed_items = BTreeMap::new();
    for &id in g.ids.iter().flatten() {
        *indexed_items.entry(format!("{:08x}", id as u32)).or_insert(0) += 1;
    }
    // The wardrobe is optional; a malformed garment table must not hide weapons or ammo.
    let wardrobe_kits = super::wardrobe_grants::owned_kits(&g, owner).ok().flatten();
    Ok(InventoryView { gear, ammo, indexed_items, wardrobe_kits, note: None })
}

pub fn inspect_inventories(save: &Jsav) -> [InventoryView; 2] {
    let all = save.block(INVENTORY).and_then(groups);
    std::array::from_fn(|index| {
        let id = OWNERS[index];
        let result = all.as_ref().map_err(Clone::clone).and_then(|groups| owner_group(groups, id))
            .and_then(|raw| raw.ok_or_else(|| "This inventory is missing from the slot.".to_owned()))
            .and_then(|raw| read_owner(raw, index));
        result.unwrap_or_else(|note| InventoryView { gear: vec![], ammo: vec![], indexed_items: BTreeMap::new(), wardrobe_kits: None, note: Some(note) })
    })
}
