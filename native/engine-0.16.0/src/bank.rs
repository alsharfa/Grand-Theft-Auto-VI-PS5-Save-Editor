//! Verify cash balances against inventory containers, the current money ledger and checking statements.
//! Signatures, group tags and stat IDs identify rows. Their positions and dollar amounts may change.
use crate::{content::{Field, Section}, jsav::Jsav};
use serde::de::{Error as _, MapAccess, Visitor};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::collections::BTreeMap;
use std::fmt;

const INVENTORY: u32 = 0xd3f59a5e;
const STATISTICS: u32 = 0x0635cbd9;
const STATEMENTS: u32 = 0x6296c122;
const KNOWN_ACTORS: [u32; 2] = [0xc0000002, 0xc0000003];
const WRAPPER: &str = "$0x7a47cb05";
const CASH: i64 = 0x7c407083; // joaat("currency_cash")
const BANK_GROUP: i64 = -1073741822;
const BANK_SLOT: i64 = 0x006854cf;
const POCKET_GROUP: i64 = -1073741821;
const POCKET_SLOT: i64 = 0xf8248dc6;
const CONTAINER_SLOT: i64 = 0x58dd14da;
const CHECKING_BOX: i64 = 0x26457c8e;
const POCKET_BOX: i64 = 0xed7f9a66;
const STASH_BOX: i64 = 0xf03af3b9;
const PROPERTY_STORAGE: i64 = 0xbad2e902;
const PROPERTY_SLOT: i64 = 0x7802a00f;
const WALLET_CAPACITY: u64 = 20_000; // joaat("slotid_currency_cash_20000") == POCKET_SLOT
const LEDGER_GROUP: i64 = 2;
const BANK_STAT: u32 = 0xf910bc27;
const POCKET_STAT: u32 = 0x6cd9e9f2;
const STASH_STAT: u32 = 0xb2b08393;
const TOTAL_STAT: u32 = 0xfac57990;
const CASH_SCOPE: u32 = 0x25350e5c;
/// Conservative editor ceiling for changed amounts and their total; the on-disk columns use int64.
pub const MAX_BANK: u64 = i32::MAX as u64;

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Balances {
    pub bank: u64,
    pub pocket: u64,
    pub total: u64,
}

// Borrow raw JSON token slices so changing an integer does not alter any other
// spacing, precision, escapes or unknown fields. Reject duplicate object keys on selected paths.
pub(crate) struct Fields<'a>(BTreeMap<String, &'a RawValue>);
impl<'de> Deserialize<'de> for Fields<'de> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = Fields<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object with unique keys")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                mut map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                let mut fields = BTreeMap::new();
                while let Some((key, value)) = map.next_entry::<String, &'de RawValue>()? {
                    if fields.insert(key, value).is_some() {
                        return Err(M::Error::custom("duplicate field in a cash-record object"));
                    }
                }
                Ok(Fields(fields))
            }
        }
        d.deserialize_map(Object)
    }
}

pub(crate) fn decode<'a, T: Deserialize<'a>>(raw: &'a RawValue) -> Result<T> {
    serde_json::from_str(raw.get()).map_err(|e| format!("Unsupported cash-record layout: {e}"))
}

pub(crate) fn root(bytes: &[u8]) -> Result<&RawValue> {
    serde_json::from_slice(bytes).map_err(|e| format!("Invalid JSON save block: {e}"))
}

impl<'a> Fields<'a> {
    pub(crate) fn get(&self, key: &str) -> Result<&'a RawValue> {
        self.0
            .get(key)
            .copied()
            .ok_or_else(|| format!("Required cash field {key} is absent"))
    }
}

pub(crate) fn at<'a>(mut node: &'a RawValue, keys: &[&str]) -> Result<&'a RawValue> {
    for key in keys {
        node = decode::<Fields>(node)?.get(key)?;
    }
    Ok(node)
}

pub(crate) fn column<'a, T: Deserialize<'a>>(
    table: &Fields<'a>,
    key: &str,
    kind: &str,
) -> Result<Vec<T>> {
    let fields: Fields = decode(table.get(key)?)?;
    if decode::<&str>(fields.get("$content")?)? != kind {
        return Err(format!("Unsupported numeric column type for {key}"));
    }
    decode(fields.get("$data")?)
}

fn amount(token: &RawValue) -> Result<u64> {
    let value: i64 = decode(token)?;
    u64::try_from(value).map_err(|_| "Negative stored currency is unsupported".to_string())
}

pub(crate) fn only<T>(mut matches: impl Iterator<Item = T>, description: &str) -> Result<T> {
    let value = matches
        .next()
        .ok_or_else(|| format!("Missing {description}"))?;
    if matches.next().is_some() {
        return Err(format!("Multiple candidate records for {description}"));
    }
    Ok(value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Account {
    Checking,
    Pocket,
    Stash,
}

impl Account {
    fn key(self) -> &'static str {
        match self { Self::Checking => "checking", Self::Pocket => "pocket", Self::Stash => "stash" }
    }
    fn label(self) -> &'static str {
        match self { Self::Checking => "BuckMe checking", Self::Pocket => "Pocket cash", Self::Stash => "Stash cash" }
    }
}

/// A cash slot is shared by multiple types of container. Follow the parent GUID
/// and inventory row registry before associating a balance with a statistic.
fn inventory_money<'a>(groups: &[Fields<'a>], account: Account) -> Result<Option<&'a RawValue>> {
    let (owner_tag, box_id, slot) = match account {
        Account::Checking => (BANK_GROUP, CHECKING_BOX, BANK_SLOT),
        Account::Pocket => (POCKET_GROUP, POCKET_BOX, POCKET_SLOT),
        Account::Stash => (BANK_GROUP, STASH_BOX, POCKET_SLOT),
    };
    let mut selected = None;
    for group in groups {
        if decode::<i64>(group.get("$0x3e226822")?)? == owner_tag && selected.replace(group).is_some() {
            return Err("Duplicate cash inventory owner.".into());
        }
    }
    let group = selected.ok_or("Cash inventory owner is absent.")?;
    let table = decode::<Fields>(group.get("$0xfc8f2620")?)?;
    let items = column::<i64>(&table, "$0xbe8e255c", "int_array")?;
    let slots = column::<i64>(&table, "$0x12ae4287", "int_array")?;
    let values = column::<&RawValue>(&table, "$0xe3fead7a", "int64_array")?;
    let ids = column::<i64>(&table, "$0xb4bfeab1", "int64_array")?;
    let parents = column::<usize>(&table, "$0xc5730137", "int_array")?;
    let registry = column::<i64>(group, "$0xd558e4da", "int64_array")?;
    let index = column::<usize>(group, "$0xabb1e011", "int_array")?;
    if [items.len(), slots.len(), ids.len(), parents.len()].iter().any(|&n| n != values.len())
        || parents.iter().any(|&p| p >= registry.len())
    {
        return Err("Cash inventory columns or parent references are inconsistent.".into());
    }
    let mut candidates = (0..items.len()).filter(|&i| items[i] == box_id);
    let Some(container) = candidates.next() else {
        // The checking-specific slot cannot legitimately belong to a different box.
        if account == Account::Checking && (0..items.len()).any(|i| items[i] == CASH && slots[i] == slot) {
            return Err("Checking currency has an unrecognized parent.".into());
        }
        return Ok(None);
    };
    if candidates.next().is_some() || slots[container] != CONTAINER_SLOT || amount(values[container])? != 1 {
        return Err("Cash container is duplicated or has an unsupported layout.".into());
    }
    let mut linked = (0..registry.len()).filter(|&i| registry[i] == ids[container]);
    let Some(parent) = linked.next() else { return Ok(None) };
    if linked.next().is_some() { return Err("Duplicate cash container parent.".into()); }
    let mut children = (0..items.len()).filter(|&i| parents[i] == parent && items[i] == CASH);
    let Some(cash) = children.next() else { return Ok(None) };
    if children.next().is_some() || slots[cash] != slot {
        return Err("The cash child is duplicated or uses a different slot.".into());
    }
    let mut linked_rows = vec![container, cash];
    if account == Account::Stash {
        let property = only((0..items.len()).filter(|&i| ids[i] == registry[parents[container]]), "stash property storage parent")?;
        if items[property] != PROPERTY_STORAGE || slots[property] != PROPERTY_SLOT {
            return Err("The stash container belongs to an unrecognized storage location.".into());
        }
        linked_rows.push(property);
    }
    for row in linked_rows {
        if ids.iter().filter(|&&id| id == ids[row]).count() != 1
            || index.iter().filter(|&&tag| tag == ((row << 4) | 1)).count() != 1 {
            return Err("A cash inventory row is duplicated or unregistered.".into());
        }
    }
    Ok(Some(values[cash]))
}

fn inventory_groups(inventory: &[u8]) -> Result<Vec<Fields<'_>>> {
    decode(at(root(inventory)?, &[WRAPPER, "$0xd3f59a5e", "$0x789bdd41"])?)
}

struct Ledger<'a> {
    checking: &'a RawValue,
    pocket: &'a RawValue,
    stash: &'a RawValue,
    total: &'a RawValue,
    sum: u64,
}

fn ledger(stats: &[u8]) -> Result<Ledger<'_>> {
    let registry: Fields = decode(at(root(stats)?, &[WRAPPER, "$0x0635cbd9"])?)?;
    let table: Fields = decode(registry.get("$0x97232209")?)?;
    let stat_ids = column::<i64>(&table, "$0x92f37a48", "int_array")?;
    let qualifiers = column::<i64>(&table, "$0x4d20ff5b", "int_array")?;
    let owners = column::<i64>(&table, "$0x46be9d78", "int_array")?;
    let values = column::<&RawValue>(&table, "$0x450ce2f0", "int64_array")?;
    if [stat_ids.len(), qualifiers.len(), owners.len()]
        .iter()
        .any(|&n| n != values.len())
    {
        return Err("Money statistics column lengths differ".into());
    }
    // Newer saves can order the dictionaries differently. Some earlier layouts
    // omit dictionaries and rely on the fixed indexes used by the original editor.
    let name_index = |key: &str, hash: u32, original: i64| -> Result<i64> {
        if !registry.0.contains_key(key) {
            return Ok(original);
        }
        let names: Vec<u32> = column(&registry, key, "int_array")?;
        let index = only((0..names.len()).filter(|&i| names[i] == hash), "money statistic identifier")?;
        i64::try_from(index).map_err(|_| "Invalid currency dictionary size.".to_owned())
    };
    let ledger = name_index("$0xe93457ea", CASH_SCOPE, LEDGER_GROUP)?;
    let no_item = name_index("$0x592f1d24", 0, 0)?;
    let stat = |hash, original_index| {
        let id = name_index("$0x50983a95", hash, original_index)?;
        only(
            (0..values.len())
                .filter(|&i| stat_ids[i] == id && qualifiers[i] == no_item && owners[i] == ledger)
                .map(|i| values[i]),
            &format!("money statistic {id} in group {ledger}"),
        )
    };
    let checking = stat(BANK_STAT, 262)?;
    let pocket = stat(POCKET_STAT, 265)?;
    let stash = stat(STASH_STAT, 266)?;
    let total = stat(TOTAL_STAT, 274)?;
    let sum = amount(total)?;
    let stash_amount = amount(stash)?;
    if amount(checking)?.checked_add(amount(pocket)?).and_then(|v| v.checked_add(stash_amount)) != Some(sum) {
        return Err("The current money statistics do not add up to the recorded total.".into());
    }
    Ok(Ledger { checking, pocket, stash, total, sum })
}

struct Checking<'a> {
    closing: &'a RawValue,
    delta: &'a RawValue,
    opening: i64,
}

fn checking_statement(block: &[u8], bank: u64) -> Result<Checking<'_>> {
    let raw = at(
        root(block)?,
        &["$0x24d043f2", "$0x6296c122", "$0x45a134ec", "$0x1e1e8a08"],
    )?;
    let entries: Vec<Fields> = decode(raw)?;
    let last = entries.last().ok_or("The checking statement is empty")?;
    // Both protagonists can transact on the shared account. The last entry is
    // current only when its ID is strictly greater than all prior entries.
    let mut previous_id = None;
    for entry in &entries {
        let id: u64 = decode(entry.get("$0x9d8e7980")?)?;
        let actor: u32 = decode(entry.get("$0x6d0bd92f")?)?;
        if !KNOWN_ACTORS.contains(&actor) || previous_id.is_some_and(|previous| id <= previous) {
            return Err(
                "Unrecognized actor, repeated ID or out-of-order checking transactions".into(),
            );
        }
        previous_id = Some(id);
    }
    let closing = last.get("$0x818f6f6d")?;
    let delta = last.get("$0xa662d8be")?;
    let opening = decode::<i64>(closing)?
        .checked_sub(decode::<i64>(delta)?)
        .filter(|v| *v >= 0)
        .ok_or("Invalid previous balance for the latest checking transaction")?;
    if amount(closing)? != bank {
        return Err("The latest checking statement disagrees with the bank inventory".into());
    }
    if entries.len() > 1 {
        let preceding = &entries[entries.len() - 2];
        if decode::<i64>(preceding.get("$0x818f6f6d")?)? != opening {
            return Err(
                "The latest checking transaction does not follow the previous closing balance"
                    .into(),
            );
        }
    }
    Ok(Checking {
        closing,
        delta,
        opening,
    })
}

fn is_empty_checking_statement(bytes: &[u8]) -> Result<bool> {
    let book: Vec<Fields> = decode(at(root(bytes)?, &["$0x24d043f2", "$0x6296c122", "$0x45a134ec", "$0x1e1e8a08"])?)?;
    let [entry] = book.as_slice() else { return Ok(false) };
    if entry.0.len() != 9 { return Ok(false) }
    for key in ["$0x9d8e7980", "$0x6d0bd92f", "$0xcfcdc72c", "$0x706a1287", "$0xa662d8be", "$0x818f6f6d"] {
        if decode::<i64>(entry.get(key)?)? != 0 { return Ok(false) }
    }
    for key in ["$0xf0e40798", "$0x37f7ebed", "$0xd876c338"] {
        let token: Fields = decode(entry.get(key)?)?;
        if token.0.len() != 1 || decode::<&str>(token.get("$data")?)? != "0x00000000" { return Ok(false) }
    }
    Ok(true)
}

struct AccountRecord<'a> {
    saved: u64,
    inventory: Option<&'a RawValue>,
    statistic: &'a RawValue,
    statement: Option<Checking<'a>>,
}

fn account_record<'a>(groups: &[Fields<'a>], ledger: &Ledger<'a>, statement_block: Result<&'a [u8]>, account: Account) -> Result<AccountRecord<'a>> {
    let statistic = match account {
        Account::Checking => ledger.checking,
        Account::Pocket => ledger.pocket,
        Account::Stash => ledger.stash,
    };
    let saved = amount(statistic)?;
    let inventory = inventory_money(groups, account)?;
    let statement = if account == Account::Checking {
        let bytes = statement_block?;
        if inventory.is_none() && saved == 0 && is_empty_checking_statement(bytes)? {
            None
        } else {
            Some(checking_statement(bytes, saved)?)
        }
    } else {
        None
    };
    match inventory {
        Some(token) if amount(token)? == saved => (),
        Some(_) => return Err("The currency in the inventory disagrees with its current statistic.".into()),
        None if account == Account::Checking && saved == 0 => (),
        None => return Err("No verified cash row for this account in this save.".into()),
    }
    Ok(AccountRecord { saved, inventory, statistic, statement })
}

fn minimum(account: Account, current: u64, allocated_checking: bool) -> i64 {
    // Empty containers in the newly supported layouts have no currency child.
    // Preserve previously supported pocket writes in fully allocated checking saves.
    i64::from(current > 0 && (account == Account::Stash || (account == Account::Pocket && !allocated_checking)))
}

fn maximum(account: Account, sum: u64, current: u64) -> Result<u64> {
    let total_limit = MAX_BANK.checked_sub(sum - current).ok_or("Combined balance exceeds the editor limit.")?;
    Ok(match account {
        Account::Checking => total_limit,
        Account::Pocket | Account::Stash => total_limit.min(WALLET_CAPACITY),
    })
}

#[derive(Default)]
pub(crate) struct CashSummary {
    pub bank: Option<u64>,
    pub pocket: Option<u64>,
    pub stash: Option<u64>,
    pub total: Option<u64>,
}

pub(crate) fn account_fields(save: &Jsav<'_>) -> Result<(CashSummary, Section)> {
    let groups = inventory_groups(save.block(INVENTORY)?)?;
    let ledger = ledger(save.block(STATISTICS)?)?;
    let allocated_checking = account_record(&groups, &ledger, save.block(STATEMENTS), Account::Checking).is_ok_and(|x| x.inventory.is_some());
    let mut summary = CashSummary::default();
    let mut fields = Vec::new();
    let mut notes = Vec::new();
    for account in [Account::Checking, Account::Pocket, Account::Stash] {
        match account_record(&groups, &ledger, save.block(STATEMENTS), account) {
            Ok(record) => {
                match account {
                    Account::Checking => summary.bank = Some(record.saved),
                    Account::Pocket => summary.pocket = Some(record.saved),
                    Account::Stash => summary.stash = Some(record.saved),
                }
                let detail = match account {
                    Account::Checking => "Updates checking currency, its money statistics and the latest checking statement.",
                    Account::Pocket => "Updates the pocket wallet, its current statistic and the combined cash total.",
                    Account::Stash => "Updates cash in the stash container, its current statistic and the combined cash total.",
                };
                let min = minimum(account, record.saved, allocated_checking);
                match (record.inventory, maximum(account, ledger.sum, record.saved)) {
                    (None, _) => fields.push(Field::info(account.key(), account.label(), "The checking statistic and statement both record zero. There is no checking currency row to edit.", record.saved.to_string())),
                    (Some(_), Ok(limit)) if record.saved <= limit => fields.push(Field::number(account.key(), account.label(), detail, record.saved as i64, min, limit as i64)),
                    _ => fields.push(Field::info(account.key(), account.label(), "Balance exceeds the supported editing range.", record.saved.to_string())),
                }
            },
            Err(why) => notes.push(format!("{}: {why}", account.label())),
        }
    }
    // A corrupt inventory can still have an internally consistent set of old
    // statistics. Only present their total if each nonzero balance has support.
    if [(summary.bank, ledger.checking), (summary.pocket, ledger.pocket), (summary.stash, ledger.stash)]
        .iter().all(|(saved, token)| saved.is_some() || token.get() == "0") && !fields.is_empty()
    {
        summary.total = Some(ledger.sum);
    }
    Ok((summary, Section { fields, note: (!notes.is_empty()).then(|| notes.join(" ")) }))
}

/// Legacy full-balance API. Per-account availability is reported by the workspace.
pub fn inspect(input: &[u8]) -> Result<Balances> {
    let parsed = Jsav::parse(input)?;
    let groups = inventory_groups(parsed.block(INVENTORY)?)?;
    let ledger = ledger(parsed.block(STATISTICS)?)?;
    let bank = account_record(&groups, &ledger, parsed.block(STATEMENTS), Account::Checking)?.saved;
    let pocket = account_record(&groups, &ledger, parsed.block(STATEMENTS), Account::Pocket)?.saved;
    Ok(Balances { bank, pocket, total: ledger.sum })
}

pub(crate) fn replace_tokens<T: Copy + ToString>(
    block: &[u8],
    tokens: &[(&RawValue, T)],
) -> Result<Vec<u8>> {
    let mut changes = Vec::new();
    for &(token, new_value) in tokens {
        let bytes = token.get().as_bytes();
        let start = (bytes.as_ptr() as usize)
            .checked_sub(block.as_ptr() as usize)
            .ok_or("Cash token is outside its source block")?;
        let end = start
            .checked_add(bytes.len())
            .ok_or("Invalid cash token length")?;
        if block.get(start..end) != Some(bytes) {
            return Err("Cash token could not be verified in its source block".into());
        }
        changes.push((start, end, new_value.to_string()));
    }
    changes.sort_by_key(|item| item.0);
    let mut after = Vec::with_capacity(block.len() + 40);
    let mut cursor = 0;
    for (start, end, value) in changes {
        if start < cursor {
            return Err("Overlapping currency fields".into());
        }
        after.extend_from_slice(&block[cursor..start]);
        after.extend_from_slice(value.as_bytes());
        cursor = end;
    }
    after.extend_from_slice(&block[cursor..]);
    Ok(after)
}

pub fn edit(input: &[u8], target: u64) -> Result<Vec<u8>> {
    set_balance(input, Account::Checking, target)
}

pub fn set_balance(input: &[u8], account: Account, target: u64) -> Result<Vec<u8>> {
    let save = Jsav::parse(input)?;
    let inventory = save.block(INVENTORY)?;
    let stats = save.block(STATISTICS)?;
    let groups = inventory_groups(inventory)?;
    let current = ledger(stats)?;
    let record = account_record(&groups, &current, save.block(STATEMENTS), account)?;
    let inventory_token = record.inventory.ok_or("No allocated currency row for this account.")?;
    let limit = maximum(account, current.sum, record.saved)?;
    if target == record.saved { return Ok(input.to_vec()); }
    let allocated_checking = account_record(&groups, &current, save.block(STATEMENTS), Account::Checking).is_ok_and(|x| x.inventory.is_some());
    let min = minimum(account, record.saved, allocated_checking) as u64;
    if target > limit || target < min || record.saved > limit {
        return Err(format!("{} exceeds its supported editing range ({min} to {limit}).", account.label()));
    }
    let total = current.sum - record.saved + target;
    let new_inventory = replace_tokens(inventory, &[(inventory_token, target)])?;
    let new_stats = replace_tokens(stats, &[(record.statistic, target), (current.total, total)])?;
    let mut changes = vec![(INVENTORY, new_inventory.as_slice()), (STATISTICS, new_stats.as_slice())];
    let new_statements;
    if let Some(checking) = record.statement {
        let closing = target as i64;
        new_statements = replace_tokens(save.block(STATEMENTS)?, &[
            (checking.closing, closing),
            (checking.delta, closing - checking.opening),
        ])?;
        changes.push((STATEMENTS, new_statements.as_slice()));
    }
    let output = save.rebuild(&changes)?;
    let reopened = Jsav::parse(&output)?;
    let closed = ledger(reopened.block(STATISTICS)?)?;
    let groups = inventory_groups(reopened.block(INVENTORY)?)?;
    if closed.sum != total || account_record(&groups, &closed, reopened.block(STATEMENTS), account)?.saved != target {
        return Err("Currency edit failed its read-back check.".into());
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn column_data(kind: &str, values: Value) -> Value {
        json!({"$content":kind,"$data":values})
    }
    // Model the original two account containers. Distinct GUIDs and registry tags
    // matter even when their dollar amounts happen to match.
    fn group(tag: i64, cash_slots: &[i64], quantities: &[i64]) -> Value {
        let mut items = vec![];
        let mut slots = vec![];
        let mut qty = vec![];
        let mut parents = vec![];
        let mut registry = vec![999usize];
        for (&slot,&q) in cash_slots.iter().zip(quantities) {
            let guid = items.len()+100;
            registry.push(guid);
            parents.extend([0,registry.len()-1]);
            items.extend([if slot == BANK_SLOT { CHECKING_BOX } else { POCKET_BOX }, CASH]);
            slots.extend([CONTAINER_SLOT,slot]);
            qty.extend([1,q]);
        }
        let n=items.len();
        json!({"$0x3e226822":tag,"$0xd558e4da":column_data("int64_array",json!(registry)),
            "$0xabb1e011":column_data("int_array",json!((0..n).map(|i|i*16+1).collect::<Vec<_>>())),
            "$0xfc8f2620":{
            "$0xc5730137":column_data("int_array",json!(parents)),
            "$0xb4bfeab1":column_data("int64_array",json!((100..100+n).collect::<Vec<_>>())),
            "$0xbe8e255c":column_data("int_array",json!(items)),
            "$0x12ae4287":column_data("int_array",json!(slots)),
            "$0xe3fead7a":column_data("int64_array",json!(qty))}})
    }

    struct TestBalances<'a> {
        balances: Balances,
        inventory_bank: &'a RawValue, inventory_pocket: &'a RawValue,
        stat_bank: &'a RawValue, stat_pocket: &'a RawValue, stat_total: &'a RawValue,
    }

    fn locate<'a>(inv: &'a [u8], stats: &'a [u8]) -> Result<TestBalances<'a>> {
        let groups = inventory_groups(inv)?;
        let l = ledger(stats)?;
        let inventory_bank = inventory_money(&groups, Account::Checking)?.ok_or("Missing checking")?;
        let inventory_pocket = inventory_money(&groups, Account::Pocket)?.ok_or("Missing pocket")?;
        let bank = amount(l.checking)?;
        let pocket = amount(l.pocket)?;
        if amount(inventory_bank)?!=bank || amount(inventory_pocket)?!=pocket { return Err("Mismatch".into()); }
        Ok(TestBalances {balances:Balances {bank,pocket,total:l.sum},inventory_bank,inventory_pocket,
            stat_bank:l.checking,stat_pocket:l.pocket,stat_total:l.total})
    }
    fn fixtures() -> (Vec<u8>, Vec<u8>) {
        // Rows and groups are deliberately reordered, and the other owner's cash is 48 too.
        let a = json!({"$0x7a47cb05":{"$0xd3f59a5e":{"$0x789bdd41":[
            group(POCKET_GROUP,&[POCKET_SLOT],&[7868]),
            group(BANK_GROUP,&[POCKET_SLOT,BANK_SLOT],&[48,48])
        ],"unrelated":"48"}}});
        let b = json!({"$0x7a47cb05":{"$0x0635cbd9":{"$0x97232209":{
            "$0x92f37a48":column_data("int_array",json!([274,265,262,266,262])),
            "$0x4d20ff5b":column_data("int_array",json!([0,0,0,0,0])),
            "$0x46be9d78":column_data("int_array",json!([2,2,1,2,2])),
            "$0x450ce2f0":column_data("int64_array",json!([7950,7868,48,34,48]))
        }}}});
        (
            serde_json::to_vec_pretty(&a).unwrap(),
            serde_json::to_vec_pretty(&b).unwrap(),
        )
    }

    #[test]
    fn selects_inventory_and_stats_by_owner_and_ids() {
        let (inv, stats) = fixtures();
        let found = locate(&inv, &stats).unwrap();
        assert_eq!(
            found.balances,
            Balances {
                bank: 48,
                pocket: 7868,
                total: 7950
            }
        );
        let ia = replace_tokens(&inv, &[(found.inventory_bank, 500)]).unwrap();
        let sa =
            replace_tokens(&stats, &[(found.stat_bank, 500), (found.stat_total, 8402)]).unwrap();
        let after = locate(&ia, &sa).unwrap();
        assert_eq!(
            after.balances,
            Balances {
                bank: 500,
                pocket: 7868,
                total: 8402
            }
        );
        assert_eq!(
            replace_tokens(&ia, &[(after.inventory_bank, 48)]).unwrap(),
            inv
        );
        assert_eq!(
            replace_tokens(&sa, &[(after.stat_bank, 48), (after.stat_total, 7950)]).unwrap(),
            stats
        );
    }
    #[test]
    fn pocket_edit_resolves_reordered_names_and_preserves_checking_and_other_cash() {
        let (inv, stats) = fixtures();
        let mut doc: Value = serde_json::from_slice(&stats).unwrap();
        let block = &mut doc[WRAPPER]["$0x0635cbd9"];
        block["$0x50983a95"] = column_data("int_array", json!([STASH_STAT, POCKET_STAT, TOTAL_STAT, BANK_STAT]));
        block["$0xe93457ea"] = column_data("int_array", json!([CASH_SCOPE, 5]));
        block["$0x592f1d24"] = column_data("int_array", json!([77,0]));
        let rows = &mut block["$0x97232209"];
        rows["$0x92f37a48"]["$data"] = json!([2,1,3,0,3]);
        rows["$0x46be9d78"]["$data"] = json!([0,0,1,0,0]);
        rows["$0x4d20ff5b"]["$data"] = json!([1,1,1,1,1]);
        let stats = serde_json::to_vec(&doc).unwrap();
        let f = locate(&inv, &stats).unwrap();
        let inventory = replace_tokens(&inv, &[(f.inventory_pocket, 12_000)]).unwrap();
        let stat = replace_tokens(&stats, &[(f.stat_pocket, 12_000), (f.stat_total, 12_082)]).unwrap();
        let new = locate(&inventory, &stat).unwrap();
        assert_eq!(new.balances, Balances { bank: 48, pocket: 12_000, total: 12_082 });
        assert_eq!(replace_tokens(&inventory, &[(new.inventory_pocket, 7868)]).unwrap(), inv);
        assert_eq!(replace_tokens(&stat, &[(new.stat_pocket, 7868), (new.stat_total, 7950)]).unwrap(), stats);
    }

    fn statements(ids: &[i64], actors: &[u32], changes: &[i64], closings: &[i64]) -> Vec<u8> {
        let rows: Vec<_> = (0..ids.len())
            .map(|i| {
                json!({
                    "$0x9d8e7980":ids[i], "$0x6d0bd92f":actors[i],
                    "$0xa662d8be":changes[i], "$0x818f6f6d":closings[i]
                })
            })
            .collect();
        serde_json::to_vec_pretty(&json!({"$0x24d043f2":{"$0x6296c122":{"$0x45a134ec":{
            "$0x1e1e8a08":rows, "$0xf4a14422":[{"$0xa662d8be":-100,"$0x818f6f6d":48}]
        }}}}))
        .unwrap()
    }
    #[test]
    fn edits_latest_checking_entry_across_actors_and_restores_exact_bytes() {
        let original = statements(
            &[12, 18, 20],
            &[KNOWN_ACTORS[0], KNOWN_ACTORS[0], KNOWN_ACTORS[1]],
            &[48, 100, -100],
            &[48, 148, 48],
        );
        let latest = checking_statement(&original, 48).unwrap();
        assert_eq!(latest.opening, 148);
        let after = replace_tokens(
            &original,
            &[(latest.closing, 500), (latest.delta, 500 - latest.opening)],
        )
        .unwrap();
        let expected = statements(
            &[12, 18, 20],
            &[KNOWN_ACTORS[0], KNOWN_ACTORS[0], KNOWN_ACTORS[1]],
            &[48, 100, 352],
            &[48, 148, 500],
        );
        assert_eq!(after, expected);
        let reopened = checking_statement(&after, 500).unwrap();
        let restored = replace_tokens(
            &after,
            &[
                (reopened.closing, 48),
                (reopened.delta, 48 - reopened.opening),
            ],
        )
        .unwrap();
        assert_eq!(restored, original);
    }
    #[test]
    fn rejects_ambiguous_or_inconsistent_latest_statement() {
        let actors = [KNOWN_ACTORS[1], KNOWN_ACTORS[0]];
        for (ids, who, changes, balances) in [
            ([20, 20], actors, [100, -52], [100, 48]),
            ([20, 18], actors, [100, -52], [100, 48]),
            ([18, 20], [actors[0], 1], [100, -52], [100, 48]),
            ([18, 20], actors, [100, -50], [100, 48]),
            ([18, 20], actors, [100, -51], [100, 49]),
        ] {
            assert!(checking_statement(&statements(&ids, &who, &changes, &balances), 48).is_err());
        }
    }
    #[test]
    fn rejects_wrong_pocket_or_inconsistent_total() {
        let (inv, stats) = fixtures();
        let raw = String::from_utf8(stats).unwrap();
        assert!(locate(&inv, raw.replace("7868", "7867").as_bytes()).is_err());
        assert!(locate(&inv, raw.replace("7950", "7952").as_bytes()).is_err());
    }
    #[test]
    fn rejects_ambiguous_currency_slot() {
        let (inv, stats) = fixtures();
        let mut a: Value = serde_json::from_slice(&inv).unwrap();
        let g = &mut a[WRAPPER]["$0xd3f59a5e"]["$0x789bdd41"][1];
        *g = group(BANK_GROUP, &[BANK_SLOT, BANK_SLOT], &[48, 48]);
        assert!(locate(&serde_json::to_vec(&a).unwrap(), &stats).is_err());
    }
    #[test]
    fn rejects_ledger_duplicate_missing_or_invalid_columns() {
        let (inv, stats) = fixtures();
        for mode in 0..3 {
            let mut b: Value = serde_json::from_slice(&stats).unwrap();
            let t = &mut b[WRAPPER]["$0x0635cbd9"]["$0x97232209"];
            match mode {
                0 => t["$0x46be9d78"]["$data"][2] = json!(2),
                1 => {
                    t["$0x450ce2f0"]["$data"].as_array_mut().unwrap().pop();
                }
                _ => t["$0x450ce2f0"]["$content"] = json!("float_array"),
            }
            assert!(locate(&inv, &serde_json::to_vec(&b).unwrap()).is_err());
        }
    }
    fn early_stash_group(property_id: i64) -> Value {
        // The other $2,480 is deliberately in a wallet with the same slot and
        // amount, but only the property-storage child represents stash cash.
        json!({"$0x3e226822":BANK_GROUP,
            "$0xd558e4da":column_data("int64_array",json!([999,100,101,103])),
            "$0xabb1e011":column_data("int_array",json!([1,17,33,49,65])),
            "$0xfc8f2620":{
                "$0xb4bfeab1":column_data("int64_array",json!([100,101,102,103,104])),
                "$0xc5730137":column_data("int_array",json!([0,1,2,0,3])),
                "$0xbe8e255c":column_data("int_array",json!([property_id,STASH_BOX,CASH,POCKET_BOX,CASH])),
                "$0x12ae4287":column_data("int_array",json!([PROPERTY_SLOT,CONTAINER_SLOT,POCKET_SLOT,CONTAINER_SLOT,POCKET_SLOT])),
                "$0xe3fead7a":column_data("int64_array",json!([1,1,2480,1,2480]))
            }})
    }

    fn inactive_statement() -> Vec<u8> {
        serde_json::to_vec(&json!({"$0x24d043f2":{"$0x6296c122":{"$0x45a134ec":{"$0x1e1e8a08":[{
            "$0x9d8e7980":0, "$0x6d0bd92f":0, "$0xf0e40798":{"$data":"0x00000000"},
            "$0x37f7ebed":{"$data":"0x00000000"}, "$0xd876c338":{"$data":"0x00000000"},
            "$0xcfcdc72c":0, "$0x706a1287":0, "$0xa662d8be":0, "$0x818f6f6d":0
        }]}}}})).unwrap()
    }

    #[test]
    fn early_pocket_and_property_stash_independent_of_unallocated_checking() {
        let inv = serde_json::to_vec(&json!({WRAPPER:{"$0xd3f59a5e":{"$0x789bdd41":[
            early_stash_group(PROPERTY_STORAGE),group(POCKET_GROUP,&[POCKET_SLOT],&[407])
        ]}}})).unwrap();
        let (_, stats) = fixtures();
        let mut stats: Value = serde_json::from_slice(&stats).unwrap();
        stats[WRAPPER]["$0x0635cbd9"]["$0x97232209"]["$0x450ce2f0"]["$data"] = json!([2887,407,0,2480,0]);
        let stats = serde_json::to_vec(&stats).unwrap();
        let l = ledger(&stats).unwrap();
        let groups = inventory_groups(&inv).unwrap();
        let statement = inactive_statement();
        let checking = account_record(&groups, &l, Ok(&statement), Account::Checking).unwrap();
        assert_eq!(checking.saved, 0);
        assert!(checking.inventory.is_none() && checking.statement.is_none());
        let pocket = account_record(&groups, &l, Err("no statement".into()), Account::Pocket).unwrap();
        let stash = account_record(&groups, &l, Err("no statement".into()), Account::Stash).unwrap();
        assert_eq!((pocket.saved, stash.saved, l.sum), (407,2480,2887));
        let after = replace_tokens(&inv, &[(stash.inventory.unwrap(), 7500)]).unwrap();
        let new_stats = replace_tokens(&stats,&[(l.stash,7500),(l.total,7907)]).unwrap();
        let new_groups = inventory_groups(&after).unwrap();
        let new_ledger = ledger(&new_stats).unwrap();
        assert_eq!(account_record(&new_groups,&new_ledger,Ok(&statement),Account::Stash).unwrap().saved,7500);
        assert_eq!(String::from_utf8(after).unwrap().matches("2480").count(), 1);
        assert_eq!(minimum(Account::Pocket,407,false),1);
        assert_eq!(minimum(Account::Pocket,407,true),0);
        assert_eq!(maximum(Account::Stash,2887,2480).unwrap(),20_000);
    }

    #[test]
    fn stash_requires_property_container_and_zero_checking_requires_exact_sentinel() {
        let bytes = serde_json::to_vec(&json!({WRAPPER:{"$0xd3f59a5e":{"$0x789bdd41":[early_stash_group(99)]}}})).unwrap();
        assert!(inventory_money(&inventory_groups(&bytes).unwrap(),Account::Stash).is_err());
        let valid = inactive_statement();
        assert!(is_empty_checking_statement(&valid).unwrap());
        let altered = String::from_utf8(valid).unwrap().replacen("0x00000000","0x00000001",1);
        assert!(!is_empty_checking_statement(altered.as_bytes()).unwrap());
    }
    #[test]
    fn rejects_duplicate_json_object_keys() {
        let (inv, stats) = fixtures();
        let raw = String::from_utf8(inv).unwrap().replacen(
            "\"$0x789bdd41\":",
            "\"$0x789bdd41\": [],\"$0x789bdd41\":",
            1,
        );
        assert!(locate(raw.as_bytes(), &stats).is_err());
    }
}
