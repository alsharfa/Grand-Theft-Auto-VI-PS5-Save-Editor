//! Add complete registered vehicle records for a supported story inventory.
//! Only offer a placement when the inventory contains the matching parent record.
use crate::{
    content::{Choice, Field},
    jsav::Jsav,
};
use serde::Deserialize;
use serde_json::{value::RawValue, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

mod replace;
use replace::{Replacement, ReplacementData};

type Result<T> = std::result::Result<T, String>;
type Raw<'a> = &'a RawValue;
type Obj<'a> = BTreeMap<String, Raw<'a>>;
const INV: u32 = 0xd3f59a5e;
const VEH: u32 = 0x7e56d644;
const GROUPS: &[&str] = &["$0x7a47cb05", "$0xd3f59a5e", "$0x789bdd41"];
const RECORDS: &[&str] = &["$0x7a47cb05", "$0x7e56d644", "$0x74b31be3"];
const PRIMARY: &str = "$0xfc8f2620";
const CARS: &str = "$0x6ebbccb1";
const TABLES: [&str; 5] = [PRIMARY, CARS, "$0xc500ddf4", "$0x9098d12e", "$0x1085013f"];
const INDEX: &str = "$0xabb1e011";
const REGISTER: &str = "$0xd558e4da";
const ID: &str = "$0xb4bfeab1";
const PARENT: &str = "$0xc5730137";
const TAG: &str = "$0xbe8e255c";
const KIND: &str = "$0x12ae4287";
const LINK: &str = "$0xd65b1f97";
const SERIAL: &str = "$0x851442d9";
const ORIGINAL_PRESET: &str = "$0xcba9e511";
const GARAGE: &str = "$0xb4ca9f4d";
const SAVE_ID: &str = "$0x1b60404d";
const DATA: &str = "$0x08ccb621";
const CRC: &str = "$0x5405a4f4";
const VERSION: &str = "$0x68c27e33";
const OWNER: i64 = -1073741822;
const SUPPORTED_GARAGE: u32 = 0x85e736e9;
const GARAGE_LOCATION: &str = "garage-85e736e9";
// Inventory indices are nonnegative signed 32-bit values. Their high bits
// identify a row within one table and their low four bits identify the table.
const MAX_VEHICLE_ROWS: usize = ((i32::MAX as usize - 2) >> 4) + 1;

fn registration_room(rows: usize, total_indices: usize) -> usize {
    MAX_VEHICLE_ROWS
        .saturating_sub(rows)
        .min((i32::MAX as usize).saturating_sub(total_indices))
}

#[derive(Deserialize)]
struct Preset {
    name: String,
    model: u32,
    street: bool,
    source_item: u32,
    source_slot: u32,
    body: String,
    crc: u32,
    columns: BTreeMap<String, Value>,
}
fn presets() -> &'static [Preset] {
    static CACHE: OnceLock<Vec<Preset>> = OnceLock::new();
    CACHE.get_or_init(|| {
        serde_json::from_str(include_str!("vehicle_presets.json"))
            .expect("validated vehicle catalog")
    })
}
fn decode<'a, T: Deserialize<'a>>(r: Raw<'a>) -> Result<T> {
    serde_json::from_str(r.get()).map_err(|e| format!("Unexpected vehicle data: {e}"))
}
fn key<'a>(o: &Obj<'a>, k: &str) -> Result<Raw<'a>> {
    o.get(k)
        .copied()
        .ok_or_else(|| format!("Missing vehicle field {k}"))
}
fn path<'a>(bytes: &'a [u8], keys: &[&str]) -> Result<Raw<'a>> {
    let mut r: Raw = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    for k in keys {
        r = key(&decode(r)?, k)?;
    }
    Ok(r)
}
fn list<'a>(r: Raw<'a>) -> Result<Option<Raw<'a>>> {
    if r.get().starts_with('[') {
        return Ok(Some(r));
    }
    let fields: Obj = decode(r)?;
    if !fields.contains_key("$content") {
        return Err("Invalid vehicle column".into());
    }
    Ok(fields.get("$data").copied())
}
fn ints(o: &Obj, k: &str) -> Result<Vec<u64>> {
    let Some(r) = list(key(o, k)?)? else {
        return Ok(vec![]);
    };
    decode::<Vec<serde_json::Number>>(r)?
        .iter()
        .map(|v| {
            v.as_i64()
                .map(|n| n as u64)
                .or_else(|| v.as_u64())
                .ok_or_else(|| "Unexpected noninteger vehicle identifier".into())
        })
        .collect()
}
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}
fn model(body: &[u8], crc: u32) -> Result<u32> {
    let word = |i: usize| u32::from_le_bytes(body[i..i + 4].try_into().unwrap());
    if body.len() < 50
        || body.len() > 65536
        || word(0) as usize != body.len()
        || word(4) != 0
        || word(8) != 10
        || word(12) != 1
        || crc32(body) != crc
    {
        return Err("Vehicle body failed its size, format or CRC check.".into());
    }
    Ok(word(20))
}
struct Cars<'a> {
    table: Obj<'a>,
    index: Raw<'a>,
    records: Raw<'a>,
    entries: HashMap<u32, u32>,
    locations: HashMap<u32, String>,
    item_ids: HashSet<u64>,
    linked_ids: HashSet<u32>,
    serial_counts: HashMap<u32, usize>,
    model_items: HashSet<u32>,
    sources: HashMap<(u32, u32), Vec<usize>>,
    parent_guids: Vec<u64>,
    occupied_slots: HashSet<(usize, u32)>,
    placeholders: HashSet<u32>,
    garage_available: bool,
    has_garage: bool,
    replacements: Vec<Replacement>,
    replacement_data: Option<ReplacementData<'a>>,
    row: usize,
    room: usize,
}
impl<'a> Cars<'a> {
    fn open(inv: &'a [u8], veh: &'a [u8]) -> Result<Self> {
        let groups: Vec<Raw> = decode(path(inv, GROUPS)?)?;
        let mut owner = None;
        let mut item_ids = HashSet::new();
        let mut linked_ids = HashSet::new();
        let mut serial_counts = HashMap::new();
        let mut link_counts = HashMap::<u32, usize>::new();
        let mut guid_counts = HashMap::<u64, usize>::new();
        let mut registry_counts = HashMap::<u64, usize>::new();
        for r in groups {
            let g: Obj = decode(r)?;
            if decode::<i64>(key(&g, "$0x3e226822")?)? == OWNER && owner.replace(r).is_some() {
                return Err("Multiple primary vehicle inventories".into());
            }
            if g.contains_key(REGISTER) {
                for id in ints(&g, REGISTER)? {
                    *registry_counts.entry(id).or_default() += 1;
                    item_ids.insert(id);
                }
            }
            for name in TABLES {
                if let Some(t) = g.get(name) {
                    let o: Obj = decode(t)?;
                    if name == CARS && o.contains_key(SERIAL) {
                        for serial in ints(&o, SERIAL)? {
                            *serial_counts.entry(serial as u32).or_default() += 1;
                        }
                    }
                    if name == CARS && o.contains_key(LINK) {
                        for link in ints(&o, LINK)? {
                            *link_counts.entry(link as u32).or_default() += 1;
                            linked_ids.insert(link as u32);
                        }
                    }
                    if o.contains_key(ID) {
                        for id in ints(&o, ID)? {
                            *guid_counts.entry(id).or_default() += 1;
                            item_ids.insert(id);
                        }
                    }
                }
            }
        }
        let owner_raw = owner.ok_or("Missing primary vehicle inventory")?;
        let g: Obj = decode(owner_raw)?;
        let table: Obj = decode(key(&g, CARS)?)?;
        let ids = ints(&table, ID)?;
        let row = ids.len();
        if table.len() != 19 || row > MAX_VEHICLE_ROWS {
            return Err("Unsupported vehicle inventory layout".into());
        }
        for raw in table.values() {
            if list(raw)?
                .map(decode::<Vec<Raw>>)
                .transpose()?
                .unwrap_or_default()
                .len()
                != row
            {
                return Err("Vehicle inventory column lengths disagree".into());
            }
        }
        // Every active vehicle row must occur once in the inventory's combined index.
        let index_column: Obj = decode(key(&g, INDEX)?)?;
        if decode::<&str>(key(&index_column, "$content")?)? != "int_array" {
            return Err("Unsupported vehicle index type".into());
        }
        let index = key(&index_column, "$data")?;
        let indices: Vec<u32> = decode(index)?;
        if indices.iter().any(|n| *n > i32::MAX as u32) {
            return Err("Invalid signed vehicle index".into());
        }
        let mut indexed: Vec<_> = indices
            .iter()
            .filter(|n| **n & 15 == 2)
            .map(|n| (n >> 4) as usize)
            .collect();
        indexed.sort_unstable();
        if indexed != (0..row).collect::<Vec<_>>() {
            return Err("Vehicle inventory index does not match its rows".into());
        }
        let records = path(veh, RECORDS)?;
        let mut entries = HashMap::new();
        let mut replaceable_bodies = HashSet::new();
        for r in decode::<Vec<Obj>>(records)? {
            let disk: Vec<i16> = decode(list(key(&r, DATA)?)?.ok_or("Empty saved vehicle")?)?;
            if !disk.iter().all(|n| (-128..=255).contains(n)) {
                return Err("Invalid vehicle payload byte".into());
            }
            if decode::<u32>(key(&r, VERSION)?)? != 1 {
                return Err("Unsupported vehicle record version".into());
            }
            let bytes: Vec<_> = disk.into_iter().map(|v| v as u8).collect();
            let m = model(&bytes, decode(key(&r, CRC)?)?)?;
            let id = decode::<u32>(key(&r, SAVE_ID)?)?;
            if r.len() == 4 {
                if let Ok(payload) = decode::<Obj>(key(&r, DATA)?) {
                    if payload.len() == 2
                        && key(&payload, "$content").and_then(decode::<&str>) == Ok("char_array")
                        && payload.contains_key("$data")
                    {
                        replaceable_bodies.insert(id);
                    }
                }
            }
            if id == 0 || entries.insert(id, m).is_some() {
                return Err("Duplicate or missing saved vehicle ID".into());
            }
        }
        let primary: Obj = decode(key(&g, PRIMARY)?)?;
        let reg = ints(&g, REGISTER)?;
        let pids = ints(&primary, ID)?;
        let ptags = ints(&primary, TAG)?;
        let pkinds = ints(&primary, KIND)?;
        let parents = ints(&primary, PARENT)?;
        if [ptags.len(), pkinds.len(), parents.len()]
            .iter()
            .any(|n| *n != pids.len())
        {
            return Err("Property inventory column lengths disagree".into());
        }
        let positions: HashMap<_, _> = pids
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        if positions.len() != pids.len() {
            return Err("Property inventory has duplicate identifiers".into());
        }
        let mut sources: HashMap<_, Vec<_>> = HashMap::new();
        for (pos, id) in reg.iter().enumerate() {
            if let Some(&i) = positions.get(id) {
                sources
                    .entry((ptags[i] as u32, pkinds[i] as u32))
                    .or_default()
                    .push(pos);
            }
        }
        let has_garage = (0..pids.len()).any(|i| {
            pkinds[i] as u32 == 0xe99f1e83
                && ptags[i] as u32 == SUPPORTED_GARAGE
                && reg
                    .get(parents[i] as usize)
                    .and_then(|k| positions.get(k))
                    .map(|j| ptags[*j] as u32)
                    == Some(0xbad2e902)
        });
        let linked = ints(&table, LINK)?;
        let serials = ints(&table, SERIAL)?;
        let garages = ints(&table, GARAGE)?;
        let tags = ints(&table, TAG)?;
        let vehicle_parents = ints(&table, PARENT)?;
        let vehicle_slots = ints(&table, KIND)?;
        let mut occupied_slots = HashSet::new();
        let mut placeholders = HashSet::new();
        let mut occupied = false;
        let mut locations = HashMap::new();
        let mut model_items = HashSet::new();
        let mut seen_links = HashSet::new();
        let replacement_data =
            ReplacementData::read(owner_raw, &g, guid_counts, registry_counts).ok();
        let mut replacements = Vec::new();
        let mut slot_counts = HashMap::new();
        for (&parent, &kind) in vehicle_parents.iter().zip(&vehicle_slots) {
            *slot_counts.entry((parent, kind)).or_insert(0) += 1;
        }
        for i in 0..row {
            let parent = usize::try_from(vehicle_parents[i])
                .map_err(|_| "Invalid vehicle storage parent")?;
            if parent >= reg.len() {
                return Err("Vehicle storage parent is missing".into());
            }
            occupied_slots.insert((parent, vehicle_slots[i] as u32));
            model_items.insert(tags[i] as u32);
            let link = linked[i] as u32;
            if link == 0 {
                placeholders.insert(tags[i] as u32);
                continue;
            }
            if !seen_links.insert(link) {
                return Err("Vehicle inventory has duplicate save links".into());
            }
            let garage = garages[i] as u32;
            occupied |= garage == SUPPORTED_GARAGE;
            let m = entries
                .get(&link)
                .ok_or("Vehicle inventory references a missing saved vehicle")?;
            let loc = if garage == 0 {
                "outside".into()
            } else {
                format!("garage-{garage:08x}")
            };
            if let Some(name) = replace::owned_name(*m, tags[i] as u32) {
                let count = entries.values().filter(|model| *model == m).count();
                let mut donor = Replacement {
                    row: i,
                    link,
                    serial: serials[i] as u32,
                    model: *m,
                    name,
                    parent,
                    kind: vehicle_slots[i] as u32,
                    garage,
                    children: Vec::new(),
                    reason: None,
                };
                donor.reason = (|| {
                    if matches!(donor.serial, 0 | u32::MAX) || serial_counts.get(&donor.serial) != Some(&1) {
                        return Err("This vehicle has a missing or shared tracking serial.");
                    }
                    if !replaceable_bodies.contains(&link) {
                        return Err("This vehicle body contains unsupported properties.");
                    }
                    if count != 1 || link_counts[&link] != 1
                        || slot_counts[&(vehicle_parents[i],vehicle_slots[i])] != 1 {
                        return Err("This vehicle shares a registration, inventory ID, or purchase slot.");
                    }
                    let data = replacement_data.as_ref().ok_or("This inventory uses an unsupported vehicle attachment layout.")?;
                    donor.children = data.removable_children(ids[i], *m)?;
                    if !presets().iter().any(|p| sources.get(&(p.source_item, p.source_slot)).is_some_and(|c| c.as_slice() == [parent])) {
                        return Err("This vehicle is in a dedicated storage slot without a matching purchase preset.");
                    }
                    if garage != 0 && !(garage == SUPPORTED_GARAGE && has_garage) {
                        return Err("This garage has no verified replacement layout.");
                    }
                    Ok(())
                })().err();
                replacements.push(donor);
            }
            if locations.insert(*m, loc).is_some() {
                return Err(
                    "Multiple registered instances of the same model in this inventory".into(),
                );
            }
        }
        Ok(Self {
            table,
            index,
            records,
            entries,
            locations,
            item_ids,
            linked_ids,
            serial_counts,
            model_items,
            sources,
            garage_available: has_garage && !occupied,
            has_garage,
            replacements,
            replacement_data,
            row,
            room: registration_room(row, indices.len()),
            occupied_slots,
            placeholders,
            parent_guids: reg,
        })
    }
    fn purchase_slot(&self, p: &Preset) -> Option<(usize, u32)> {
        let parents = self.sources.get(&(p.source_item, p.source_slot))?;
        let [parent] = parents.as_slice() else {
            return None;
        };
        let slot = u32::try_from(p.columns.get(KIND)?.as_u64()?).ok()?;
        Some((*parent, slot))
    }

    fn available(&self, p: &Preset) -> bool {
        // A car can retain its tracking serial after its original model was
        // replaced. A separate add must never reuse that serial for another car.
        let Some(serial) = p.columns.get(SERIAL).and_then(Value::as_i64) else {
            return false;
        };
        self.room > 0
            && !self.serial_counts.contains_key(&(serial as u32))
            && self
                .purchase_slot(p)
                .is_some_and(|slot| !self.occupied_slots.contains(&slot))
            && (p.street || self.garage_available)
            && !self.entries.values().any(|m| *m == p.model)
            && !self
                .model_items
                .contains(&(p.columns[TAG].as_u64().unwrap() as u32))
    }

    fn fields(&self) -> Vec<Field> {
        let mut used = HashSet::new();
        let mut batch = Vec::new();
        let mut slots = BTreeMap::new();
        for p in presets().iter().filter(|p| p.street && self.available(p)) {
            let (parent, slot) = self
                .purchase_slot(p)
                .expect("available purchases have a checked storage slot");
            let model = format!("model-{:08x}", p.model);
            slots.insert(model.clone(), format!("{parent}-{slot:08x}"));
            if used.insert((parent, slot)) && batch.len() < self.room {
                batch.push(model);
            }
        }
        for p in presets().iter().filter(|p| !p.street && self.available(p)) {
            if let Some((parent, slot)) = self.purchase_slot(p) {
                slots
                    .entry(format!("model-{:08x}", p.model))
                    .or_insert_with(|| format!("{parent}-{slot:08x}"));
            }
        }
        let mut fields = vec![
            Field::info(
                "available-registrations",
                "Compatible outside registrations",
                "Distinct free purchase slots with a complete outside vehicle preset.",
                batch.len().to_string(),
            ),
            Field::info(
                "available-street-models",
                "Compatible batch placements",
                "One outside vehicle selection per free purchase slot.",
                batch.join(","),
            ),
            Field::info(
                "street-purchase-slots",
                "Vehicle purchase slot assignments",
                "Available models and their destination purchase slots.",
                serde_json::to_string(&slots).expect("string map"),
            ),
        ];
        let mut seen = BTreeSet::new();
        for p in presets() {
            if !seen.insert(p.model) {
                continue;
            }
            let id = format!("model-{:08x}", p.model);
            if let Some(l) = self.locations.get(&p.model) {
                fields.push(Field::info(
                    id,
                    &p.name,
                    "Registered vehicle in this inventory.",
                    l,
                ));
                continue;
            }
            if self
                .placeholders
                .contains(&(p.columns[TAG].as_u64().unwrap() as u32))
            {
                fields.push(Field::info(id,&p.name,"An existing inventory row reserves this model and purchase slot. Its vehicle body is unlinked.","Unlinked inventory row"));
                continue;
            }
            let mut opts = vec![Choice::new("absent", "Choose placement…")];
            for candidate in presets()
                .iter()
                .filter(|v| v.model == p.model && self.available(v))
            {
                opts.push(if candidate.street {
                    Choice::new("outside", "Add outside · My Vehicles")
                } else {
                    Choice::new(GARAGE_LOCATION, "Add to owned garage")
                });
            }
            if opts.len() > 1 {
                fields.push(Field::choice(
                    id,
                    &p.name,
                    "Add this complete vehicle to the selected slot.",
                    "absent",
                    opts,
                ))
            }
        }
        // Vehicle IDs that have no supported placement preset are still identifiable.
        for (m, name) in [
            (0xcb84df29, "Vapid Ganado ’70"),
            (0x6882fa73, "Maibatsu Enduro"),
        ] {
            if let Some(loc) = self.locations.get(&m) {
                fields.push(Field::info(
                    format!("model-{m:08x}"),
                    name,
                    "Registered vehicle in this inventory.",
                    loc,
                ))
            } else if self.entries.values().any(|v| *v == m) {
                fields.push(Field::info(
                    format!("record-{m:08x}"),
                    name,
                    "Saved vehicle record. Its garage assignment is unconfirmed.",
                    "Recorded",
                ))
            }
        }
        fields.extend(self.replacement_fields());
        fields
    }
}
#[derive(Deserialize)]
struct DiscoveryModel {
    id: String,
    key: String,
    name: String,
    page: String,
}

// Compendium entries use the game's display-name hash, which can differ from
// the garage model ID. Only exact, confirmed dictionary mappings are included.
fn discovery_fields(save: &Jsav) -> Result<Vec<Field>> {
    let data = path(
        save.block(0xdbf71c51)?,
        &["$0x7a47cb05", "$0xdbf71c51", "$0x1b02caf4"],
    )?;
    let lists: Vec<Obj> = decode(data)?;
    let mut vehicle_lists = lists
        .iter()
        .filter(|row| row.get("$0x53786a88").is_some_and(|r| r.get() == "3"));
    let vehicles = vehicle_lists.next().ok_or("Missing vehicle compendium")?;
    if vehicle_lists.next().is_some() {
        return Err("Multiple vehicle compendiums".into());
    }
    let names = ints(vehicles, "$0x872289a1")?;
    let flags = ints(vehicles, "$0x4b621302")?;
    if names.len() != flags.len() || names.iter().any(|id| *id > u32::MAX as u64) {
        return Err("Invalid vehicle compendium columns".into());
    }
    let saved: BTreeMap<_, _> = names.iter().copied().zip(flags).collect();
    if saved.len() != names.len() {
        return Err("Repeated vehicle compendium ID".into());
    }
    static MODELS: OnceLock<Vec<DiscoveryModel>> = OnceLock::new();
    let models = MODELS.get_or_init(|| {
        serde_json::from_str(include_str!("vehicle_discovery.json"))
            .expect("vehicle discovery dictionary")
    });
    models
        .iter()
        .map(|model| {
            let hash = u64::from_str_radix(&model.key, 16).map_err(|e| e.to_string())?;
            let status = match saved.get(&hash) {
                Some(flag) => format!("Recorded · flag {flag}"),
                None => "No discovery record".to_string(),
            };
            Ok(Field::info(
                format!("discovery-{}", model.id),
                format!("{} · compendium", model.name),
                format!(
                    "{} page. Saved discovery key 0x{}. Garage ownership is recorded separately.",
                    model.page, model.key
                ),
                status,
            ))
        })
        .collect()
}

pub fn inspect(bytes: &[u8]) -> Result<Vec<Field>> {
    inspect_parsed(&Jsav::parse(bytes)?)
}

pub(crate) fn inspect_parsed(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let placements = Cars::open(save.block(INV)?, save.block(VEH)?).map(|cars| cars.fields());
    let discoveries = discovery_fields(save);
    match (placements, discoveries) {
        (Ok(mut fields), Ok(other)) => {
            fields.extend(other);
            Ok(fields)
        }
        (Ok(fields), Err(_)) | (Err(_), Ok(fields)) => Ok(fields),
        (Err(error), Err(_)) => Err(error),
    }
}
// Insert only at a validated array's closing bracket. Existing numeric tokens,
// escaped strings, object order and compact record formatting stay byte-exact.
fn append<'a>(block: &[u8], args: Vec<(Raw<'a>, String)>) -> Result<Vec<u8>> {
    let mut insert = BTreeMap::new();
    for (raw, value) in args {
        let slice = raw.get().as_bytes();
        let start = (slice.as_ptr() as usize)
            .checked_sub(block.as_ptr() as usize)
            .ok_or("Vehicle span outside block")?;
        if slice.first() != Some(&b'[')
            || slice.last() != Some(&b']')
            || block.get(start..start + slice.len()) != Some(slice)
        {
            return Err("Invalid vehicle array span".into());
        }
        let prefix = if slice[1..slice.len() - 1]
            .iter()
            .all(u8::is_ascii_whitespace)
        {
            ""
        } else {
            ","
        };
        if insert
            .insert(start + slice.len() - 1, format!("{prefix}{value}"))
            .is_some()
        {
            return Err("Vehicle array overlap".into());
        }
    }
    let mut out = Vec::new();
    let mut pos = 0;
    for (i, text) in insert {
        out.extend_from_slice(&block[pos..i]);
        out.extend_from_slice(text.as_bytes());
        pos = i;
    }
    out.extend_from_slice(&block[pos..]);
    Ok(out)
}
fn preset_body(p: &Preset) -> Result<Vec<u8>> {
    let encoded = p.body.as_bytes();
    let mut body = Vec::with_capacity(encoded.len() / 2);
    for pair in encoded.chunks_exact(2) {
        body.push(
            u8::from_str_radix(
                std::str::from_utf8(pair).map_err(|_| "Vehicle catalog encoding")?,
                16,
            )
            .map_err(|_| "Vehicle catalog byte")?,
        )
    }
    if model(&body, p.crc)? != p.model {
        return Err("Vehicle preset failed its CRC or identity check".into());
    }
    Ok(body)
}
pub fn edit(bytes: &[u8], key_name: &str, value: &str) -> Result<Vec<u8>> {
    let save = Jsav::parse(bytes)?;
    let inv = save.block(INV)?;
    let veh = save.block(VEH)?;
    let state = Cars::open(inv, veh)?;
    if key_name.starts_with("replace-") {
        return state.replace_vehicle(&save, key_name, value);
    }
    let p = presets()
        .iter()
        .find(|p| {
            key_name == format!("model-{:08x}", p.model)
                && value == if p.street { "outside" } else { GARAGE_LOCATION }
        })
        .ok_or("Choose a supported car and placement")?;
    if state.locations.get(&p.model).is_some_and(|s| s == value) {
        return Ok(bytes.to_vec());
    }
    if !state.available(p) {
        return Err("This placement needs an absent model, its matching purchase parent, and a free purchase slot. Indoor placements also need a free owned garage.".into());
    }
    let body = preset_body(p)?;
    let mut vehicle = p.model.max(1);
    while state.entries.contains_key(&vehicle) || state.linked_ids.contains(&vehicle) {
        vehicle = vehicle
            .checked_add(1)
            .ok_or("No unused vehicle identifier")?;
    }
    let (parent, _) = state.purchase_slot(p).ok_or("Missing purchase parent")?;
    // Match the destination parent's GUID namespace. Some saves contain item
    // identifiers from multiple namespaces, including negative signed IDs.
    let prefix = state.parent_guids[parent] >> 32;
    let item = state
        .item_ids
        .iter()
        .copied()
        .filter(|n| *n >> 32 == prefix)
        .max()
        .and_then(|id| id.checked_add(1))
        .filter(|id| id >> 32 == prefix)
        .ok_or("No unused vehicle inventory identifier in this storage namespace")?
        as i64;
    let mut row = p.columns.clone();
    row.insert(ID.into(), Value::from(item));
    row.insert(PARENT.into(), Value::from(parent));
    row.insert(LINK.into(), Value::from(vehicle as i32));
    row.insert(
        GARAGE.into(),
        Value::from(if p.street { 0 } else { SUPPORTED_GARAGE as i32 }),
    );
    if state.table.keys().ne(row.keys()) {
        return Err("The car template and inventory columns differ".into());
    }
    let mut additions = vec![(state.index, ((state.row << 4) | 2).to_string())];
    for (k, v) in row {
        let column =
            list(state.table[&k])?.ok_or("Cannot append to an uninitialized vehicle inventory")?;
        additions.push((column, v.to_string()));
    }
    let new_inv = append(inv, additions)?;
    let stored = format!(
        r#"{{"{SAVE_ID}":{vehicle},"{VERSION}":1,"{CRC}":{},"{DATA}":{{"$content":"char_array","$data":{}}}}}"#,
        p.crc,
        serde_json::to_string(&body).map_err(|e| e.to_string())?
    );
    let new_veh = append(veh, vec![(state.records, stored)])?;
    let verified = Cars::open(&new_inv, &new_veh)?;
    if verified.row != state.row + 1
        || verified.entries.len() != state.entries.len() + 1
        || verified.locations.get(&p.model).map(String::as_str) != Some(value)
    {
        return Err("Added vehicle failed its ownership and location check".into());
    }
    save.rebuild(&[(INV, &new_inv), (VEH, &new_veh)])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registration_limit_uses_table_row_bits_and_the_encoded_integer_width() {
        assert!(registration_room(4, 4594) > 0);
        assert_eq!(registration_room(MAX_VEHICLE_ROWS - 1, 4594), 1);
        assert_eq!(registration_room(MAX_VEHICLE_ROWS, 4594), 0);
        assert_eq!(registration_room(4, i32::MAX as usize), 0);
        assert!((((MAX_VEHICLE_ROWS - 1) << 4) | 2) <= i32::MAX as usize);
        assert!(((MAX_VEHICLE_ROWS << 4) | 2) > i32::MAX as usize);
    }
    #[test]
    fn presets_contain_one_intact_body_per_placement() {
        let mut combinations = HashSet::new();
        let mut models = HashSet::new();
        for p in presets() {
            assert!(combinations.insert((p.model, p.street)));
            models.insert(p.model);
            let data: Vec<u8> = p
                .body
                .as_bytes()
                .chunks_exact(2)
                .map(|hex| u8::from_str_radix(std::str::from_utf8(hex).unwrap(), 16).unwrap())
                .collect();
            assert_eq!(p.body.len(), data.len() * 2);
            assert_eq!(model(&data, p.crc).unwrap(), p.model);
            assert_eq!(p.columns.len(), 15);
            assert!([ID, PARENT, LINK, GARAGE]
                .iter()
                .all(|k| !p.columns.contains_key(*k)));
        }
        assert_eq!((models.len(), combinations.len()), (24, 27));
    }
    #[test]
    fn array_append_preserves_existing_tokens_and_checks_spans() {
        let src = br#"{"old":[2.00,1e3],"empty":[]}"#;
        let o: Obj = serde_json::from_slice(src).unwrap();
        let new = append(src, vec![(o["empty"], "8".into()), (o["old"], "7".into())]).unwrap();
        assert_eq!(&new, br#"{"old":[2.00,1e3,7],"empty":[8]}"#);
        assert!(append(
            src,
            vec![(o["empty"], "1".into()), (o["empty"], "2".into())]
        )
        .is_err());
    }
}
