//! Exchange one registered vehicle and its owned leaf parts. Cargo-bearing and
//! unrecognized attachment layouts are excluded. All other inventory rows keep
//! their item IDs, parent GUIDs and combined-index order.
use super::*;
use crate::weapons::Group;

const MAIN: usize = 0;
const VEHICLES: usize = 1;
const QUANTITY: &str = "$0xe3fead7a";
const FLAG: &str = "$0x63b44f39";

pub(super) struct Replacement {
    pub row: usize,
    pub link: u32,
    pub serial: u32,
    pub model: u32,
    pub name: &'static str,
    pub parent: usize,
    pub kind: u32,
    pub garage: u32,
    pub children: Vec<usize>,
    pub reason: Option<&'static str>,
}

pub(super) fn owned_name(model: u32, tag: u32) -> Option<&'static str> {
    if model == 0xcb84df29 && tag == 0xd5f56270 {
        return Some("Vapid Ganado ’70");
    }
    presets()
        .iter()
        .find(|p| p.model == model && p.columns[TAG].as_u64() == Some(tag as u64))
        .map(|p| p.name.as_str())
}

fn verified_leaf(model: u32, item: u32, slot: u32, flag: bool) -> bool {
    // Direct, game-written vehicle component and storage rows observed on
    // Ganado, Tulip and Caracara in the original decoded manual/autosaves.
    static LEAVES: OnceLock<BTreeSet<(u32, u32, u32, bool)>> = OnceLock::new();
    LEAVES
        .get_or_init(|| {
            serde_json::from_str(include_str!("attached.json"))
                .expect("valid attached item triples")
        })
        .contains(&(model, item, slot, flag))
}

pub(super) struct ReplacementData<'a> {
    group: Group<'a>,
    primary: Obj<'a>,
    quantities: Vec<u64>,
    flags: Vec<bool>,
    guid_counts: HashMap<u64, usize>,
    registry_counts: HashMap<u64, usize>,
}
impl<'a> ReplacementData<'a> {
    pub fn read(
        raw: Raw<'a>,
        object: &Obj<'a>,
        guid_counts: HashMap<u64, usize>,
        registry_counts: HashMap<u64, usize>,
    ) -> Result<Self> {
        let group = Group::read(raw)?;
        if group
            .parent_indices
            .iter()
            .flatten()
            .any(|&p| (p as usize) >= group.parents.len())
        {
            return Err("Invalid vehicle inventory parent.".into());
        }
        let primary: Obj = decode(key(object, PRIMARY)?)?;
        let expected: BTreeSet<_> = [ID, PARENT, TAG, KIND, QUANTITY, FLAG]
            .into_iter()
            .collect();
        if primary.keys().map(String::as_str).collect::<BTreeSet<_>>() != expected {
            return Err("Unsupported vehicle attachment columns.".into());
        }
        let quantities = ints(&primary, QUANTITY)?;
        let flags: Vec<bool> = decode(key(&primary, FLAG)?)?;
        if quantities.len() != group.ids[MAIN].len() || flags.len() != quantities.len() {
            return Err("Vehicle attachment column lengths disagree.".into());
        }
        Ok(Self {
            group,
            primary,
            quantities,
            flags,
            guid_counts,
            registry_counts,
        })
    }

    pub fn removable_children(
        &self,
        guid: u64,
        model: u32,
    ) -> std::result::Result<Vec<usize>, &'static str> {
        let own_parent_slots = self
            .group
            .parents
            .iter()
            .filter(|&&id| id as u64 == guid)
            .count();
        if self.guid_counts.get(&guid) != Some(&1)
            || self.registry_counts.get(&guid).copied().unwrap_or(0) != own_parent_slots
        {
            return Err("This vehicle shares an inventory or parent identifier.");
        }
        let children = self
            .group
            .children(guid as i64)
            .map_err(|_| "Ambiguous attached vehicle inventory.")?;
        let mut rows = Vec::new();
        for (table, row) in children {
            if table != MAIN {
                return Err("This vehicle has an unsupported attached inventory.");
            }
            let child = self.group.guids[MAIN][row] as u64;
            if self.registry_counts.contains_key(&child) {
                return Err("This vehicle has stored cargo or nested attachment records. Empty its storage in-game before replacing it.");
            }
            if self.guid_counts.get(&child) != Some(&1)
                || self.quantities[row] != 1
                || !verified_leaf(
                    model,
                    self.group.ids[MAIN][row] as u32,
                    self.group.slots[MAIN][row] as u32,
                    self.flags[row],
                )
            {
                return Err("This vehicle has an unverified attached item. Its current inventory is preserved.");
            }
            rows.push(row);
        }
        Ok(rows)
    }

    fn cleanup(&self, donor: &Replacement, edits: &mut Vec<(Raw<'a>, String)>) -> Result<()> {
        let removed: BTreeSet<_> = donor.children.iter().copied().collect();
        let remap: Vec<_> = (0..self.quantities.len())
            .scan(0usize, |next, i| {
                if removed.contains(&i) {
                    return Some(None);
                }
                let index = *next;
                *next += 1;
                Some(Some(index))
            })
            .collect();
        let guid = self.group.guids[VEHICLES][donor.row];
        let parent_slot = self.group.parents.iter().position(|&p| p == guid);
        if removed.is_empty() && parent_slot.is_none() {
            return Ok(());
        }
        let g: Obj = decode(self.group.raw)?;
        for (ti, name) in TABLES.iter().enumerate() {
            let t: Obj = decode(key(&g, name)?)?;
            if ti == MAIN && !removed.is_empty() {
                for (k, raw) in &self.primary {
                    let arr = list(raw)?.ok_or("Empty attached item column")?;
                    let rows: Vec<Raw> = decode(arr)?;
                    if rows.len() != remap.len() {
                        return Err("Uneven attached inventory columns.".into());
                    }
                    let mapped = rows
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| !removed.contains(i))
                        .map(|(_, value)| {
                            if k == PARENT {
                                remap_parent(value, parent_slot)
                            } else {
                                Ok(value.get().into())
                            }
                        })
                        .collect::<Result<Vec<String>>>()?;
                    edits.push((arr, format!("[{}]", mapped.join(","))));
                }
            } else if let Some(parent) = parent_slot {
                if let Some(arr) = list(key(&t, PARENT)?)? {
                    let rows: Vec<Raw> = decode(arr)?;
                    for value in rows {
                        let ix: usize = decode(value)?;
                        if ix >= parent {
                            edits.push((value, remap_parent(value, Some(parent))?));
                        }
                    }
                }
            }
        }
        if let Some(parent) = parent_slot {
            let arr = list(key(&g, REGISTER)?)?.ok_or("Missing inventory parent registry")?;
            let mut vals: Vec<Raw> = decode(arr)?;
            vals.remove(parent);
            edits.push((
                arr,
                format!(
                    "[{}]",
                    vals.iter().map(|v| v.get()).collect::<Vec<_>>().join(",")
                ),
            ));
        }
        if !removed.is_empty() {
            let arr = list(key(&g, INDEX)?)?.ok_or("Missing inventory index")?;
            let mut index = Vec::new();
            for &packed in &self.group.index {
                if packed & 15 == 1 {
                    if let Some(row) = remap[(packed >> 4) as usize] {
                        index.push(((row as i64) << 4) | 1)
                    }
                } else {
                    index.push(packed)
                }
            }
            edits.push((
                arr,
                serde_json::to_string(&index).map_err(|e| e.to_string())?,
            ));
        }
        Ok(())
    }
}

fn remap_parent(value: Raw, removed: Option<usize>) -> Result<String> {
    let ix: usize = decode(value)?;
    if Some(ix) == removed {
        return Err("A surviving inventory item still refers to the outgoing vehicle.".into());
    }
    Ok(if removed.is_some_and(|p| ix > p) {
        (ix - 1).to_string()
    } else {
        value.get().into()
    })
}

fn replace_tokens(bytes: &[u8], replacements: Vec<(Raw, String)>) -> Result<Vec<u8>> {
    let mut spans = Vec::with_capacity(replacements.len());
    for (raw, value) in replacements {
        let original = raw.get().as_bytes();
        let start = (original.as_ptr() as usize)
            .checked_sub(bytes.as_ptr() as usize)
            .ok_or("Vehicle field is outside its source block")?;
        let end = start
            .checked_add(original.len())
            .ok_or("Vehicle field range overflow")?;
        if bytes.get(start..end) != Some(original) {
            return Err("Vehicle field range does not match the source block.".into());
        }
        if original != value.as_bytes() {
            spans.push((start, end, value))
        }
    }
    spans.sort_by_key(|r| r.0);
    let mut result = Vec::with_capacity(bytes.len());
    let mut cursor = 0;
    for (start, end, value) in spans {
        if start < cursor {
            return Err("Overlapping vehicle changes.".into());
        }
        result.extend_from_slice(&bytes[cursor..start]);
        result.extend_from_slice(value.as_bytes());
        cursor = end;
    }
    result.extend_from_slice(&bytes[cursor..]);
    Ok(result)
}

// Generic purchase positions slotid_vehicle_0, slotid_vehicle_1, and
// slotid_vehicle_2 are model-independent. Dedicated reward slots still use
// the incoming model’s verified purchase slot under the same parent.
const NUMBERED_VEHICLE_SLOTS: [u32; 3] = [0x2255fa35, 0x1142580e, 0xa772847c];

fn replacement_kind(original: u32, incoming: u32) -> u32 {
    if NUMBERED_VEHICLE_SLOTS.contains(&original) && NUMBERED_VEHICLE_SLOTS.contains(&incoming) {
        original
    } else {
        incoming
    }
}

// The preset describes a different vehicle instance (often a different
// protagonist). Its serial, parking, owner, and equipped flags must not
// detach this registration from the game's personal/parked/last-driven
// records. Replace only the model, its model-specific preset, and a
// dedicated purchase slot when the incoming model requires one.
fn model_row_edits<'a>(
    table: &Obj<'a>,
    row: usize,
    original_kind: u32,
    kind: u32,
    columns: &BTreeMap<String, Value>,
) -> Result<Vec<(Raw<'a>, String)>> {
    let mut edits = Vec::new();
    for column_key in [TAG, ORIGINAL_PRESET, KIND] {
        if column_key == KIND && kind == original_kind {
            continue;
        }
        let arr = list(key(table, column_key)?)?.ok_or("Empty vehicle inventory column")?;
        let column: Vec<Raw> = decode(arr)?;
        let field = column.get(row).ok_or("Missing registered vehicle row")?;
        let value = columns
            .get(column_key)
            .ok_or("Missing vehicle model field in preset")?;
        edits.push((*field, value.to_string()));
    }
    Ok(edits)
}

impl Cars<'_> {
    fn accepts(&self, donor: &Replacement, incoming: &Preset) -> bool {
        if donor.reason.is_some()
            || donor.model == incoming.model
            || incoming.street != (donor.garage == 0)
            || (!incoming.street && !(self.has_garage && donor.garage == SUPPORTED_GARAGE))
            || self.entries.values().any(|&m| m == incoming.model)
            || self
                .model_items
                .contains(&(incoming.columns[TAG].as_u64().unwrap() as u32))
        {
            return false;
        }
        let Some((parent, kind)) = self.purchase_slot(incoming) else {
            return false;
        };
        let kind = replacement_kind(donor.kind, kind);
        parent == donor.parent
            && (kind == donor.kind || !self.occupied_slots.contains(&(parent, kind)))
    }

    pub(super) fn replacement_fields(&self) -> Vec<Field> {
        let mut fields = Vec::new();
        let mut map = BTreeMap::new();
        for donor in &self.replacements {
            let key = format!("replace-{:08x}", donor.link);
            let current = format!("model-{:08x}", donor.model);
            let location = if donor.garage == 0 {
                "Outside · My Vehicles"
            } else {
                "Owned garage"
            };
            let mut options = vec![Choice::new(&current, donor.name)];
            let mut destinations = BTreeMap::new();
            for p in presets().iter().filter(|p| self.accepts(donor, p)) {
                let value = format!("model-{:08x}", p.model);
                let (parent, kind) = self.purchase_slot(p).expect("verified replacement slot");
                destinations.insert(
                    value.clone(),
                    format!("{parent}-{:08x}", replacement_kind(donor.kind, kind)),
                );
                options.push(Choice::new(value, &p.name));
            }
            if options.len() > 1 {
                let detail = format!("{location}. The incoming preset replaces this registration and the old vehicle’s parts.");
                fields.push(Field::choice(
                    &key,
                    format!("Replace {}", donor.name),
                    detail,
                    &current,
                    options,
                ));
                map.insert(key, destinations);
            } else {
                fields.push(Field::info(
                    &key,
                    format!("Replace {}", donor.name),
                    donor.reason.unwrap_or(
                        "There are no compatible incoming models for this vehicle’s purchase slot.",
                    ),
                    current,
                ));
            }
        }
        fields.push(Field::info(
            "replacement-purchase-slots",
            "Replacement purchase slots",
            "Destination slots for the compatible swaps.",
            serde_json::to_string(&map).expect("serializable purchase slots"),
        ));
        fields
    }

    pub(super) fn replace_vehicle(
        &self,
        save: &Jsav,
        field: &str,
        target: &str,
    ) -> Result<Vec<u8>> {
        let donor = self
            .replacements
            .iter()
            .find(|r| field == format!("replace-{:08x}", r.link))
            .ok_or("Select an owned, linked replacement vehicle.")?;
        let p = presets()
            .iter()
            .find(|p| target == format!("model-{:08x}", p.model) && self.accepts(donor, p))
            .ok_or("The selected replacement, outgoing car or purchase slot is unavailable.")?;
        let inv = save.block(INV)?;
        let veh = save.block(VEH)?;
        let mut schema = p
            .columns
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        schema.extend([ID, PARENT, LINK, GARAGE]);
        if schema != self.table.keys().map(String::as_str).collect() {
            return Err("Incoming vehicle columns do not match this save.".into());
        }
        let incoming_kind = self.purchase_slot(p).ok_or("Missing purchase slot")?.1;
        let kind = replacement_kind(donor.kind, incoming_kind);
        let mut edits = model_row_edits(&self.table, donor.row, donor.kind, kind, &p.columns)?;
        self.replacement_data
            .as_ref()
            .ok_or("Unsupported vehicle attachment layout.")?
            .cleanup(donor, &mut edits)?;
        let new_inv = replace_tokens(inv, edits)?;
        let records: Vec<Obj> = decode(self.records)?;
        let rec = records
            .iter()
            .find(|r| key(r, SAVE_ID).and_then(decode::<u32>).ok() == Some(donor.link))
            .ok_or("Outgoing vehicle record is missing.")?;
        if rec.len() != 4 {
            return Err("The outgoing vehicle body has unknown properties.".into());
        }
        let payload: Obj = decode(key(rec, DATA)?)?;
        if payload.len() != 2 || decode::<&str>(key(&payload, "$content")?)? != "char_array" {
            return Err("Unrecognized outgoing vehicle payload.".into());
        }
        let body = preset_body(p)?;
        let new_veh = replace_tokens(
            veh,
            vec![
                (key(rec, CRC)?, p.crc.to_string()),
                (
                    key(&payload, "$data")?,
                    serde_json::to_string(&body).map_err(|e| e.to_string())?,
                ),
            ],
        )?;
        let verified = Cars::open(&new_inv, &new_veh)?;
        let current = verified
            .replacements
            .iter()
            .find(|v| v.link == donor.link)
            .ok_or("Replacement vehicle disappeared.")?;
        let mut expected_bodies = self.entries.clone();
        expected_bodies.insert(donor.link, p.model);
        let mut expected_locations = self.locations.clone();
        let place = expected_locations
            .remove(&donor.model)
            .ok_or("Missing pre-swap placement.")?;
        expected_locations.insert(p.model, place);
        if verified.entries != expected_bodies
            || verified.locations != expected_locations
            || current.model != p.model
            || current.serial != donor.serial
            || current.kind != kind
            || current.garage != donor.garage
            || current.row != donor.row
            || verified.locations.contains_key(&donor.model)
            || verified.row != self.row
            || verified.entries.len() != self.entries.len()
            || verified.replacement_data.is_none()
            || current.reason.is_some()
            || !current.children.is_empty()
        {
            return Err(
                "Replacement failed ownership, placement, or inventory-index verification.".into(),
            );
        }
        save.rebuild(&[(INV, &new_inv), (VEH, &new_veh)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incoming_model_keeps_the_live_serial_owner_and_world_placement() {
        let original = br#"{"$0xbe8e255c":[3589628528],"$0xcba9e511":[0],"$0x12ae4287":[576059957],"$0x851442d9":[1132238284],"$0xfb1eff6a":[120274932],"$0x63b44f39":[true],"$0x28ce0fff":[2064],"$0xc63eb2eb":[0]}"#;
        let table: Obj = serde_json::from_slice(original).unwrap();
        let mut columns: BTreeMap<String, Value> = serde_json::from_value(serde_json::json!({
            TAG: 938356787,
            ORIGINAL_PRESET: -12345,
            KIND: 289560590,
            SERIAL: -1179591217,
            "$0xfb1eff6a": -799506017,
            "$0x63b44f39": false,
            "$0x28ce0fff": 2160,
            "$0xc63eb2eb": 1,
        }))
        .unwrap();
        let outgoing = NUMBERED_VEHICLE_SLOTS[0];
        let incoming = NUMBERED_VEHICLE_SLOTS[1];
        let edits = model_row_edits(
            &table,
            0,
            outgoing,
            replacement_kind(outgoing, incoming),
            &columns,
        )
        .unwrap();
        let edited = replace_tokens(original, edits).unwrap();
        let expected = String::from_utf8(original.to_vec())
            .unwrap()
            .replace("3589628528", "938356787")
            .replace(r#""$0xcba9e511":[0]"#, r#""$0xcba9e511":[-12345]"#);
        assert_eq!(edited, expected.as_bytes());
        // A separately allocated reward still needs its designated purchase slot.
        let dedicated = 0x15fb6b1f;
        columns.insert(KIND.to_string(), Value::from(dedicated));
        let edits = model_row_edits(&table, 0, outgoing, dedicated, &columns).unwrap();
        let edited = replace_tokens(original, edits).unwrap();
        assert_eq!(
            edited,
            expected
                .replace("576059957", &dedicated.to_string())
                .as_bytes()
        );
    }

    #[test]
    fn replacement_uses_the_original_numbered_purchase_position() {
        for original in NUMBERED_VEHICLE_SLOTS {
            for incoming in NUMBERED_VEHICLE_SLOTS {
                assert_eq!(replacement_kind(original, incoming), original);
            }
        }
        assert_eq!(replacement_kind(0x59fa4022, 0x15fb6b1f), 0x15fb6b1f);
    }

    #[test]
    fn records_only_known_model_specific_leaf_rows() {
        assert!(verified_leaf(0xcb84df29, 0x53511513, 0x23c538be, false));
        assert!(verified_leaf(0xcb84df29, 0xb4afce1f, 0x73dbb457, true));
        assert!(!verified_leaf(0x56d42971, 0xb4afce1f, 0x73dbb457, true));
        assert!(!verified_leaf(0xcb84df29, 0x53511513, 0x23c538be, true));
    }

    #[test]
    fn registry_compaction_preserves_parent_identity_and_rejects_live_children() {
        let values: Vec<Raw> = serde_json::from_slice(b"[0, 2, 3]").unwrap();
        assert_eq!(remap_parent(values[0], Some(2)).unwrap(), "0");
        assert!(remap_parent(values[1], Some(2)).is_err());
        assert_eq!(remap_parent(values[2], Some(2)).unwrap(), "2");
        assert_eq!(remap_parent(values[2], None).unwrap(), "3");
    }

    #[test]
    fn surgical_replacement_rejects_overlaps_and_preserves_unrelated_numeric_spelling() {
        let raw = br#"[1e3,{"x":4},5.000]"#;
        let v: Vec<Raw> = serde_json::from_slice(raw).unwrap();
        let child: Obj = decode(v[1]).unwrap();
        assert_eq!(
            replace_tokens(raw, vec![(child["x"], "6".into())]).unwrap(),
            br#"[1e3,{"x":6},5.000]"#
        );
        assert!(replace_tokens(raw, vec![(child["x"], "6".into()), (v[1], "{}".into())]).is_err());
    }
}
