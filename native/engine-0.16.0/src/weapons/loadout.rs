//! Stock weapon trees and selectable attached components from decoded PS5 inventory records.
use super::*;
use std::sync::OnceLock;

const FLAG: &str = "$0x63b44f39";
const OWNER: &str = "$0x37cd3fc1";
const CORE_COLUMNS: [(&str, &str); 6] = [
    (GUID, "int64_array"),
    (PARENT, "int_array"),
    (ITEM, "int_array"),
    (SLOT, "int_array"),
    (QUANTITY, "int64_array"),
    (FLAG, "bool"),
];
const EXTRA_COLUMNS: [(&str, &str); 8] = [
    (OWNER, "int_array"),
    ("$0x4b22373a", "int_array"),
    ("$0xc0251e62", "int_array"),
    ("$0x73d707b5", "char_array"),
    ("$0xce559722", "int_array"),
    ("$0xc84eb3e9", "bool"),
    ("$0x0882cd47", "bool"),
    ("$0x590ad213", "bool"),
];

// IDs are stored without any save-specific GUID or owner. A node's parent is the
// local ordinal in the template; zero denotes the weapon root.
#[derive(serde::Deserialize, Debug, PartialEq, Eq)]
struct Node(i64, i64, usize, bool);
#[derive(serde::Deserialize)]
struct Fit(i64, i64, i64, i64, Vec<i64>);
#[derive(serde::Deserialize)]
struct Catalog {
    matched_names: BTreeMap<i64, String>,
    weapons: BTreeMap<i64, String>,
    trees: BTreeMap<i64, Vec<Node>>,
    parts: BTreeMap<i64, String>,
    sockets: BTreeMap<i64, String>,
    fits: Vec<Fit>,
}
fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("loadout_data.json")).expect("validated loadout catalog")
    })
}
pub(super) fn weapon_name(id: i64) -> Option<&'static str> {
    catalog().weapons.get(&id).map(String::as_str)
}
struct Column<'a> {
    array: &'a RawValue,
    cells: Vec<&'a RawValue>,
}
type Table<'a> = BTreeMap<&'static str, Column<'a>>;

fn read_table<'a>(group: &Group<'a>, table: usize) -> Result<Table<'a>> {
    let source = child(group.raw, TABLES[table])?;
    let obj = decode::<Object>(source)?.0;
    let mut schema = CORE_COLUMNS.to_vec();
    if table == WEAPONS {
        schema.extend(EXTRA_COLUMNS);
    }
    if obj.len() != schema.len() {
        return Err("Unrecognized weapon inventory columns.".into());
    }
    let mut result = BTreeMap::new();
    for (key, kind) in schema {
        let raw = child(source, key)?;
        let array = if kind == "bool" {
            raw
        } else {
            required_array(source, key, kind)?
        };
        let values = cells(array)?;
        if values.len() != group.ids[table].len()
            || (kind == "bool" && values.iter().any(|v| !matches!(v.get(), "true" | "false")))
        {
            return Err("Uneven or unrecognized weapon inventory column.".into());
        }
        result.insert(
            key,
            Column {
                array,
                cells: values,
            },
        );
    }
    Ok(result)
}
struct Owner<'a> {
    group: Group<'a>,
    main: Table<'a>,
    weapons: Table<'a>,
    children: BTreeMap<i64, Vec<(usize, usize)>>,
    learned: Vec<i64>,
    root: i64,
    collection_parent: usize,
}
impl<'a> Owner<'a> {
    fn read(raw: &'a RawValue) -> Result<Self> {
        let group = Group::read(raw)?;
        let root = group.root()?;
        let collection_parent =
            unique(&group.parents, root)?.ok_or("Missing indexed collection parent.")?;
        let mut children: BTreeMap<i64, Vec<(usize, usize)>> = BTreeMap::new();
        for (t, indices) in group.parent_indices.iter().enumerate() {
            for (r, p) in indices.iter().enumerate() {
                let parent = usize::try_from(*p)
                    .ok()
                    .and_then(|i| group.parents.get(i))
                    .ok_or("Invalid inventory parent index.")?;
                children.entry(*parent).or_default().push((t, r));
            }
        }
        let main = read_table(&group, MAIN)?;
        let weapons = read_table(&group, WEAPONS)?;
        let learned = group.learned()?;
        Ok(Self {
            group,
            main,
            weapons,
            children,
            learned,
            root,
            collection_parent,
        })
    }
    fn linked(&self, guid: i64) -> &[(usize, usize)] {
        self.children
            .get(&guid)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    fn eligible(&self, spec: i64, tree: &[Node]) -> bool {
        self.group.ids[WEAPONS].len() <= (i32::MAX >> 4) as usize
            && self.group.ids[MAIN].len().saturating_add(tree.len()) <= (i32::MAX >> 4) as usize
            && self.group.parents.len().saturating_add(tree.len()) <= i32::MAX as usize
            && !self.group.ids.iter().flatten().any(|&id| id == spec)
    }
    fn held(&self, owner: i64, spec: i64) -> Option<usize> {
        let row = unique(&self.group.ids[WEAPONS], spec).ok()??;
        (self.group.parent_indices[WEAPONS][row] == self.collection_parent as i64
            && self.group.slots[WEAPONS][row] == HOLSTERED
            && self.weapons[QUANTITY].cells[row].get() == "1"
            && number(self.weapons[OWNER].cells[row]).ok()? == owner as u32 as i64
            && self.learned.binary_search(&spec).is_ok())
        .then_some(row)
    }
}
struct Selection<'a> {
    field: Field,
    flags: Vec<(i64, &'a RawValue)>,
    kit: usize,
    spec: i64,
    kit_id: i64,
    socket: i64,
    allowed: &'static [i64],
}
fn selections<'a>(o: &Owner<'a>, i: usize) -> Vec<Selection<'a>> {
    let cat = catalog();
    let group = &o.group;
    let mut out = Vec::new();
    for Fit(spec, kit_id, kit_slot, socket, allowed) in &cat.fits {
        let Some(w) = o.held(OWNERS[i], *spec) else {
            continue;
        };
        let mut kits = o.linked(group.guids[WEAPONS][w]).iter().filter(|&&(t, r)| {
            t == MAIN && group.ids[t][r] == *kit_id && group.slots[t][r] == *kit_slot
        });
        let Some(&(_, k)) = kits.next() else {
            continue;
        };
        if kits.next().is_some()
            || o.main[QUANTITY].cells[k].get() != "1"
            || o.main[FLAG].cells[k].get() != "true"
        {
            continue;
        }
        let mut options = Vec::new();
        let mut flags = Vec::new();
        let mut selected = Vec::new();
        let mut seen = BTreeSet::new();
        let matching = o
            .linked(group.guids[MAIN][k])
            .iter()
            .copied()
            .filter(|&(t, r)| group.slots[t][r] == *socket);
        let mut valid = true;
        for (t, r) in matching {
            let p = group.ids[t][r];
            if t != MAIN
                || !seen.insert(p)
                || !allowed.contains(&p)
                || !o.linked(group.guids[t][r]).is_empty()
                || o.main[QUANTITY].cells[r].get() != "1"
            {
                valid = false;
                break;
            }
            let flag = o.main[FLAG].cells[r];
            if flag.get() == "true" {
                selected.push(p);
            }
            flags.push((p, flag));
            let title = component_title(p);
            options.push(Choice::new(format!("{p:08x}"), title));
        }
        if !valid || options.is_empty() || selected.len() != 1 {
            continue;
        }
        let socket_label = cat
            .sockets
            .get(socket)
            .map(|name| socket_name(name).to_string())
            .unwrap_or_else(|| format!("Socket 0x{socket:08X}"));
        let name = &cat.weapons[spec];
        let field = Field::choice(
            format!("part-{i}-{spec:08x}-{kit_id:08x}-{socket:08x}"),
            format!("Inventory {} · {name} · {socket_label}", i + 1),
            format!("Select an owned component in socket 0x{socket:08X} on the stored {name}."),
            format!("{:08x}", selected[0]),
            options,
        );
        out.push(Selection {
            field,
            flags,
            kit: k,
            spec: *spec,
            kit_id: *kit_id,
            socket: *socket,
            allowed,
        });
    }
    out
}

fn component_key(s: &Selection, i: usize, part: i64) -> String {
    format!(
        "component-{i}-{:08x}-{:08x}-{:08x}-{part:08x}",
        s.spec, s.kit_id, s.socket
    )
}

fn socket_name(word: &str) -> &str {
    match word {
        "pgrip" | "Pgrip" => "pistol grip",
        "mag" => "magazine",
        "hguard" => "handguard",
        "dcover" | "Dcover" => "dust cover",
        "rcvr" => "receiver",
        other => other,
    }
}

fn component_title(id: i64) -> String {
    let cat = catalog();
    if let Some(token) = cat.matched_names.get(&id) {
        let words: Vec<_> = token.split('_').collect();
        if let [_, _, _, socket, variant, index] = words.as_slice() {
            let title = format!("{} {} {}", variant, socket_name(socket), index);
            return format!(
                "{}{} (hash match)",
                title[..1].to_ascii_uppercase(),
                &title[1..]
            );
        }
    }
    cat.parts
        .get(&id)
        .cloned()
        .unwrap_or_else(|| format!("Component 0x{id:08X}"))
}

fn component_controls(socket: &Selection, owner: usize) -> Vec<Field> {
    socket.allowed.iter().map(|&id| {
        let part=component_title(id);
        let label=format!("{} · {part}",socket.field.label);
        let key=component_key(socket,owner,id);
        let evidence=catalog().matched_names.get(&id).map(|name| format!(" Candidate internal name from the matching model, socket and 32-bit hash: {name}.")).unwrap_or_default();
        if socket.flags.iter().any(|(item,_)|*item==id) {
            Field::info(key,label,format!("Stored component on this weapon.{evidence}"),"owned")
        } else {
            Field::choice(key,label,format!("Add {part} to this weapon. This part occupies the same model, kit and socket in a supplied PS5 save. The existing selection is retained.{evidence}"),
                "absent",vec![Choice::new("absent","Leave absent"),Choice::new("owned","Add component")])
        }
    }).collect()
}

fn add_component(
    save: &[u8],
    block: &[u8],
    all: &[&RawValue],
    owner: &Owner,
    socket: &Selection,
    id: i64,
) -> Result<Vec<u8>> {
    let row = owner.group.ids[MAIN].len();
    if row > (i32::MAX as usize >> 4) {
        return Err("Component index exceeds the signed save encoding.".into());
    }
    let parent = owner.group.guids[MAIN][socket.kit];
    let pos =
        unique(&owner.group.parents, parent)?.ok_or("The socket kit has no registered parent.")?;
    let guid = fresh_guid(save, all, parent, 1)?;
    let mut cols = BTreeMap::new();
    for (k, v) in [
        (GUID, guid),
        (PARENT, pos as i64),
        (ITEM, id),
        (SLOT, socket.socket),
        (QUANTITY, 1),
    ] {
        cols.insert(k, vec![v.to_string()]);
    }
    cols.insert(FLAG, vec!["false".to_owned()]);
    let mut edits = Vec::new();
    put_row(block, &owner.main, &cols, &mut edits)?;
    append(
        block,
        required_array(owner.group.raw, ITEMS, "int_array")?,
        &[((row << 4) | 1).to_string()],
        &mut edits,
    )?;
    apply_edits(block, edits)
}

// A live donor is a complete, holstered weapon with a neutral root. All linked
// rows are ordinary kit/part rows. Translate parent links into local ordinals
// before writing; every GUID and the owner field are allocated for the recipient.
fn copy_tree(source: &Owner, owner: i64, spec: i64) -> Option<Vec<Node>> {
    let w = source.held(owner, spec)?;
    let neutral = [
        (FLAG, "false"),
        ("$0x4b22373a", "0"),
        ("$0xc0251e62", "4294967295"),
        ("$0x73d707b5", "0"),
        ("$0xce559722", "0"),
        ("$0xc84eb3e9", "true"),
        ("$0x0882cd47", "true"),
        ("$0x590ad213", "false"),
    ];
    if neutral
        .iter()
        .any(|(k, v)| source.weapons[*k].cells[w].get() != *v)
    {
        return None;
    }
    let g = &source.group;
    let mut tree = Vec::new();
    let mut unique_rows = BTreeSet::new();
    let mut placements = BTreeSet::new();
    for &(t, kit) in source.linked(g.guids[WEAPONS][w]) {
        if t != MAIN || source.main[QUANTITY].cells[kit].get() != "1" || !unique_rows.insert(kit) {
            return None;
        }
        let item = g.ids[MAIN][kit];
        let slot = g.slots[MAIN][kit];
        if !(1..=u32::MAX as i64).contains(&item)
            || !(1..=u32::MAX as i64).contains(&slot)
            || !placements.insert((0, slot, item))
        {
            return None;
        }
        tree.push(Node(
            item,
            slot,
            0,
            source.main[FLAG].cells[kit].get() == "true",
        ));
        let parent = tree.len();
        for &(table, r) in source.linked(g.guids[MAIN][kit]) {
            let item = g.ids[table][r];
            let slot = g.slots[table][r];
            if table != MAIN
                || source.main[QUANTITY].cells[r].get() != "1"
                || !source.linked(g.guids[table][r]).is_empty()
                || !(1..=u32::MAX as i64).contains(&item)
                || !(1..=u32::MAX as i64).contains(&slot)
                || !unique_rows.insert(r)
                || !placements.insert((parent, slot, item))
            {
                return None;
            }
            tree.push(Node(
                item,
                slot,
                parent,
                source.main[FLAG].cells[r].get() == "true",
            ));
        }
    }
    (!tree.is_empty()).then_some(tree)
}

fn copy_controls(dest: &Owner, source: &Owner, i: usize) -> Vec<Field> {
    let mut out = Vec::new();
    let ids: BTreeSet<_> = source.group.ids[WEAPONS].iter().copied().collect();
    for id in ids {
        let Some(tree) = copy_tree(source, OWNERS[1 - i], id) else {
            continue;
        };
        let name = weapon_name(id)
            .or_else(|| SPECS.iter().find(|v| v.0 == id).map(|v| v.1))
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Weapon 0x{id:08X}"));
        let key = format!("copyweapon-{i}-{id:08x}");
        let label = format!("Inventory {} · copy {name} from Inventory {}", i + 1, 2 - i);
        if dest.eligible(id, &tree) {
            out.push(Field::choice(key,label,format!("Copies this stored weapon with all {} kit and component rows and their saved selections.",tree.len()),
                "absent",vec![Choice::new("absent","Leave absent"),Choice::new("owned","Copy weapon and parts")]));
        } else if copy_tree(dest, OWNERS[i], id).as_ref() == Some(&tree) {
            out.push(Field::info(
                key,
                label,
                "The model and stored parts match the other inventory.",
                "owned",
            ));
        }
    }
    out
}

pub fn inspect(bytes: &[u8]) -> Result<Vec<Field>> {
    inspect_parsed(&Jsav::parse(bytes)?)
}

pub(crate) fn inspect_parsed(save: &Jsav<'_>) -> Result<Vec<Field>> {
    let all = groups(save.block(INVENTORY)?)?;
    let mut out = Vec::new();
    for (i, &id) in OWNERS.iter().enumerate() {
        let Some(raw) = owner_group(&all, id)? else {
            continue;
        };
        let owner = Owner::read(raw)?;
        for socket in selections(&owner, i) {
            out.extend(component_controls(&socket, i));
            if socket.flags.len() > 1 {
                out.push(socket.field);
            }
        }
        if let Some(donor) = owner_group(&all, OWNERS[1 - i])? {
            if let Ok(source) = Owner::read(donor) {
                out.extend(copy_controls(&owner, &source, i));
            }
        }
        for (&spec, tree) in &catalog().trees {
            let name = &catalog().weapons[&spec];
            let key = format!("weapon-{i}-{spec:08x}");
            if owner.eligible(spec, tree) {
                out.push(Field::choice(
                    key,
                    format!("Inventory {} · add {name}", i + 1),
                    format!(
                        "Adds the stored stock model with {} linked kit and component records. {}",
                        tree.len(),
                        if owner.learned.binary_search(&spec).is_ok() {
                            "This model is already learned; its existing unlock is retained."
                        } else {
                            ""
                        }
                    ),
                    "absent",
                    vec![
                        Choice::new("absent", "Leave absent"),
                        Choice::new("owned", format!("Add {name}")),
                    ],
                ));
            } else if owner.held(id, spec).is_some() {
                out.push(Field::info(
                    key,
                    format!("Inventory {} · {name}", i + 1),
                    "Stored weapon record.",
                    "owned",
                ));
            }
        }
    }
    Ok(out)
}

fn put_row(
    block: &[u8],
    table: &Table,
    cols: &BTreeMap<&str, Vec<String>>,
    edits: &mut Vec<Edit>,
) -> Result<()> {
    if !table.keys().eq(cols.keys()) {
        return Err("Incomplete stock weapon columns.".into());
    }
    let n = cols[GUID].len();
    if n == 0 || cols.values().any(|v| v.len() != n) {
        return Err("Incomplete stock weapon rows.".into());
    }
    for (key, vs) in cols {
        append(block, table[key].array, vs, edits)?;
    }
    Ok(())
}
fn add_weapon(
    save: &[u8],
    block: &[u8],
    all: &[&RawValue],
    o: &Owner,
    i: usize,
    spec: i64,
    tree: &[Node],
) -> Result<Vec<u8>> {
    if !o.eligible(spec, tree) || tree.is_empty() {
        return Err("Weapon is already present, or this inventory cannot receive its tree.".into());
    }
    let guid = fresh_guid(save, all, o.root, 1 + tree.len() as i64)?;
    let mut edits = Vec::new();
    let mut weapon = BTreeMap::new();
    for (key, value) in [
        (GUID, guid),
        (PARENT, o.collection_parent as i64),
        (ITEM, spec),
        (SLOT, HOLSTERED),
        (QUANTITY, 1),
        (OWNER, OWNERS[i] as u32 as i64),
        ("$0x4b22373a", 0),
        ("$0xc0251e62", 0xffffffff),
        ("$0x73d707b5", 0),
        ("$0xce559722", 0),
    ] {
        weapon.insert(key, vec![value.to_string()]);
    }
    for (key, value) in [
        (FLAG, false),
        ("$0xc84eb3e9", true),
        ("$0x0882cd47", true),
        ("$0x590ad213", false),
    ] {
        weapon.insert(key, vec![value.to_string()]);
    }
    put_row(block, &o.weapons, &weapon, &mut edits)?;
    let mut parent_slots = BTreeMap::new();
    let mut parents = Vec::new();
    let mut main: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let wi = o.group.ids[WEAPONS].len();
    let mi = o.group.ids[MAIN].len();
    let mut index = vec![((wi << 4) | 3).to_string()];
    for (r, Node(item, socket, parent, active)) in tree.iter().enumerate() {
        if *parent > r {
            return Err("Invalid template nesting.".into());
        }
        let p = *parent_slots.entry(*parent).or_insert_with(|| {
            let slot = o.group.parents.len() + parents.len();
            parents.push((guid + *parent as i64).to_string());
            slot
        });
        for (key, val) in [
            (GUID, guid + 1 + r as i64),
            (PARENT, p as i64),
            (ITEM, *item),
            (SLOT, *socket),
            (QUANTITY, 1),
        ] {
            main.entry(key).or_default().push(val.to_string());
        }
        main.entry(FLAG).or_default().push(active.to_string());
        index.push((((mi + r) << 4) | 1).to_string());
    }
    put_row(block, &o.main, &main, &mut edits)?;
    append(
        block,
        required_array(o.group.raw, PARENTS, "int64_array")?,
        &parents,
        &mut edits,
    )?;
    append(
        block,
        required_array(o.group.raw, ITEMS, "int_array")?,
        &index,
        &mut edits,
    )?;
    if o.learned.binary_search(&spec).is_err() {
        let learned = child(o.group.raw, KNOWN)?;
        let pos = o.learned.partition_point(|&h| h < spec);
        let value = format!("{{\"$data\":\"0x{spec:08x}\"}}");
        if pos == o.learned.len() {
            append(block, learned, &[value], &mut edits)?;
        } else {
            let (start, _) = token_span(block, cells(learned)?[pos])?;
            edits.push(Edit {
                start,
                end: start,
                text: format!("{value},"),
            });
        }
    }
    let changed = apply_edits(block, edits)?;
    let after = groups(&changed)?;
    let dest = Owner::read(owner_group(&after, OWNERS[i])?.ok_or("Missing edited inventory.")?)?;
    if dest.held(OWNERS[i], spec) != Some(wi)
        || dest.group.guids[WEAPONS][wi] != guid
        || dest.group.ids[MAIN].len() != mi + tree.len()
        || dest.group.index.len() != o.group.index.len() + index.len()
        || dest.group.parents.len() != o.group.parents.len() + parents.len()
    {
        return Err("Added weapon failed inventory read-back.".into());
    }
    for (r, Node(item, socket, parent, active)) in tree.iter().enumerate() {
        let row = mi + r;
        if dest.group.ids[MAIN][row] != *item
            || dest.group.slots[MAIN][row] != *socket
            || dest.group.guids[MAIN][row] != guid + 1 + r as i64
            || dest.group.parents[dest.group.parent_indices[MAIN][row] as usize]
                != guid + *parent as i64
            || dest.main[FLAG].cells[row].get() != active.to_string()
            || dest.main[QUANTITY].cells[row].get() != "1"
        {
            return Err("Added weapon failed component read-back.".into());
        }
    }
    if owner_group(&after, OWNERS[1 - i])?.map(RawValue::get)
        != owner_group(all, OWNERS[1 - i])?.map(RawValue::get)
    {
        return Err("Other weapon inventory changed unexpectedly.".into());
    }
    Ok(changed)
}

pub fn edit(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let save = Jsav::parse(bytes)?;
    let block = save.block(INVENTORY)?;
    let all = groups(block)?;
    let mut sections = key.split('-');
    let kind = sections.next().ok_or("Missing loadout edit.")?;
    let i = match sections.next() {
        Some("0") => 0,
        Some("1") => 1,
        _ => return Err("Invalid loadout owner.".into()),
    };
    let owner = Owner::read(owner_group(&all, OWNERS[i])?.ok_or("Missing character inventory.")?)?;
    let changed = match kind {
        "weapon" => {
            let hex = sections.next().ok_or("Missing weapon model.")?;
            let spec = i64::from_str_radix(hex, 16).map_err(|_| "Invalid weapon model.")?;
            let tree = catalog()
                .trees
                .get(&spec)
                .ok_or("Unknown stock weapon model.")?;
            if key != format!("weapon-{i}-{spec:08x}") {
                return Err("Invalid stock weapon key.".into());
            }
            if value == "absent" && owner.eligible(spec, tree) {
                return Ok(bytes.to_vec());
            }
            if value != "owned" {
                return Err("Invalid weapon action.".into());
            }
            if owner.held(OWNERS[i], spec).is_some() {
                return Ok(bytes.to_vec());
            }
            add_weapon(bytes, block, &all, &owner, i, spec, tree)?
        }
        "copyweapon" => {
            let id = sections
                .next()
                .and_then(|s| i64::from_str_radix(s, 16).ok())
                .ok_or("Missing source model.")?;
            if key != format!("copyweapon-{i}-{id:08x}") || value != "owned" {
                return Err("Invalid weapon-copy selection.".into());
            }
            let donor =
                Owner::read(owner_group(&all, OWNERS[1 - i])?.ok_or("Missing source inventory.")?)?;
            let tree = copy_tree(&donor, OWNERS[1 - i], id)
                .ok_or("A complete transferable weapon was not found in the other inventory.")?;
            if copy_tree(&owner, OWNERS[i], id).as_ref() == Some(&tree) {
                return Ok(bytes.to_vec());
            }
            add_weapon(bytes, block, &all, &owner, i, id, &tree)?
        }
        "component" => {
            if value != "owned" {
                return Err("Invalid component grant.".into());
            }
            let last = key
                .rsplit('-')
                .next()
                .and_then(|s| i64::from_str_radix(s, 16).ok())
                .ok_or("Missing component ID.")?;
            let entry = selections(&owner, i)
                .into_iter()
                .find(|socket| {
                    socket.allowed.contains(&last) && component_key(socket, i, last) == key
                })
                .ok_or("This weapon and socket cannot receive that component.")?;
            if entry.flags.iter().any(|(id, _)| *id == last) {
                return Ok(bytes.to_vec());
            }
            add_component(bytes, block, &all, &owner, &entry, last)?
        }
        "part" => {
            let entry = selections(&owner, i)
                .into_iter()
                .find(|s| s.field.key == key)
                .ok_or("This socket has no supported selection.")?;
            entry.field.validate(value)?;
            if entry.field.value == value {
                return Ok(bytes.to_vec());
            }
            let mut edits = Vec::new();
            for (id, token) in entry.flags {
                let selected = format!("{id:08x}") == value;
                if selected != (token.get() == "true") {
                    let (start, end) = token_span(block, token)?;
                    edits.push(Edit {
                        start,
                        end,
                        text: selected.to_string(),
                    });
                }
            }
            if edits.len() != 2 {
                return Err("Ambiguous previous component selection.".into());
            }
            apply_edits(block, edits)?
        }
        _ => return Err("Unknown loadout action.".into()),
    };
    let exported = save.rebuild(&[(INVENTORY, &changed)])?;
    if !inspect(&exported)?
        .iter()
        .any(|f| f.key == key && f.value == value)
    {
        return Err("Loadout edit failed read-back.".into());
    }
    Ok(exported)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inferred_attachment_names_match_saved_socket_ids() {
        let data = catalog();
        assert!(!data.matched_names.is_empty());
        for (&id, name) in &data.matched_names {
            let mut h = 0u32;
            for byte in name.bytes() {
                h = h.wrapping_add(byte as u32);
                h = h.wrapping_add(h << 10);
                h ^= h >> 6;
            }
            h = h.wrapping_add(h << 3);
            h ^= h >> 11;
            assert_eq!(h.wrapping_add(h << 15) as i64, id);
            assert!(data.fits.iter().any(|fit| fit.4.contains(&id)));
        }
    }
    #[test]
    fn bundled_templates_have_complete_connected_trees_and_unique_placements() {
        let c = catalog();
        assert_eq!(c.trees.len(), 25);
        assert_eq!(c.fits.len(), 110);
        for (&id, tree) in &c.trees {
            assert!(c.weapons.contains_key(&id));
            let mut pairs = BTreeSet::new();
            for (r, Node(item, slot, parent, _)) in tree.iter().enumerate() {
                assert!(*parent <= r && *item > 0 && *slot > 0);
                assert!(pairs.insert((*parent, *slot, *item)));
                if *parent != 0 {
                    assert_eq!(tree[*parent - 1].2, 0);
                }
            }
        }
        let mut scopes = BTreeSet::new();
        for Fit(w, k, ks, s, choices) in &c.fits {
            assert!(c.weapons.contains_key(w));
            assert!(scopes.insert((w, k, ks, s)));
            assert!(choices.len() > 1 && choices.windows(2).all(|v| v[0] < v[1]));
        }
    }
}
