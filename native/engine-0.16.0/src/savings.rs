//! First-tier BuckMe Family Savings. Follow the account → box → cash links
//! through the parent-GUID registry, then reconcile the recorded money statistic
//! and the closing balance of the latest savings transaction.
use crate::bank::{at, column, decode, only, replace_tokens, root, Fields};
use crate::{content::Field, jsav::Jsav};
use serde_json::value::RawValue;

type Result<T> = std::result::Result<T, String>;
const INVENTORY: u32 = 0xd3f59a5e;
const STATISTICS: u32 = 0x0635cbd9;
const STATEMENTS: u32 = 0x6296c122;
const KEY: &str = "family-savings";
const STARTER_CAP: i64 = 5_000;
const GROUP: i64 = -1073741822;
const ACCOUNT: i64 = 0x3cc125de; // joaat("bank_savings")
const FIRST_BOX: i64 = 0xcfefdcf1;
const CONTAINER_SLOT: i64 = 0x58dd14da; // joaat("slotid_currency_cash_container")
const CASH: i64 = 0x7c407083; // joaat("currency_cash")
const FIRST_SLOT: i64 = 0x937a1270; // joaat("slotid_currency_cash_5000")
const STAT_NAME: i64 = 0x76ec53b8;

fn cash_token(bytes: &[u8]) -> Result<&RawValue> {
    let groups: Vec<Fields> = decode(at(
        root(bytes)?,
        &["$0x7a47cb05", "$0xd3f59a5e", "$0x789bdd41"],
    )?)?;
    let mut savings_group = None;
    for group in &groups {
        if decode::<i64>(group.get("$0x3e226822")?)? == GROUP
            && savings_group.replace(group).is_some()
        {
            return Err("Multiple candidate Family Savings inventories.".into());
        }
    }
    let group = savings_group.ok_or("Missing Family Savings inventory")?;
    let main: Fields = decode(group.get("$0xfc8f2620")?)?;
    let ids = column::<i64>(&main, "$0xb4bfeab1", "int64_array")?;
    let parents = column::<usize>(&main, "$0xc5730137", "int_array")?;
    let items = column::<i64>(&main, "$0xbe8e255c", "int_array")?;
    let slots = column::<i64>(&main, "$0x12ae4287", "int_array")?;
    let quantities = column::<&RawValue>(&main, "$0xe3fead7a", "int64_array")?;
    let registry = column::<i64>(group, "$0xd558e4da", "int64_array")?;
    let index = column::<usize>(group, "$0xabb1e011", "int_array")?;
    if [parents.len(), items.len(), slots.len(), quantities.len()]
        .iter()
        .any(|&n| n != ids.len())
        || parents.iter().any(|&p| p >= registry.len())
    {
        return Err("The Family Savings inventory links are inconsistent.".into());
    }
    let find_child = |parent: usize, child_kind: Option<i64>, slot: Option<i64>, label: &str| {
        only(
            (0..ids.len()).filter(|&i| {
                i != parent
                    && registry[parents[i]] == ids[parent]
                    && child_kind.is_none_or(|kind| items[i] == kind)
                    && slot.is_none_or(|s| slots[i] == s)
            }),
            label,
        )
    };
    let account = only(
        (0..items.len()).filter(|&i| items[i] == ACCOUNT),
        "Family Savings account",
    )?;
    let box_row = find_child(
        account,
        None,
        Some(CONTAINER_SLOT),
        "single Family Savings box",
    )?;
    if items[box_row] != FIRST_BOX {
        return Err("The supported $5,000 Family Savings box is unavailable.".into());
    }
    let cash = find_child(box_row, Some(CASH), None, "Family Savings cash stack")?;
    if slots[cash] != FIRST_SLOT {
        return Err("Family Savings cash slot does not match the $5,000 box.".into());
    }
    for row in [account, box_row, cash] {
        if ids.iter().filter(|&&id| id == ids[row]).count() != 1
            || index
                .iter()
                .filter(|&&encoded| encoded == ((row << 4) | 1))
                .count()
                != 1
        {
            return Err("The savings inventory contains a duplicate or unregistered item.".into());
        }
    }
    Ok(quantities[cash])
}

struct Statement<'a> {
    closing: &'a RawValue,
    delta: &'a RawValue,
    opening: i64,
    scope: i64,
}
fn statement(bytes: &[u8], balance: i64) -> Result<Statement<'_>> {
    let raw = at(
        root(bytes)?,
        &["$0x24d043f2", "$0x6296c122", "$0x45a134ec", "$0xf4a14422"],
    )?;
    let book: Vec<Fields> = decode(raw)?;
    let mut prior_id = None;
    let mut previous_balance = None;
    let mut latest = None;
    for tx in &book {
        let id: u64 = decode(tx.get("$0x9d8e7980")?)?;
        let owner: u32 = decode(tx.get("$0x6d0bd92f")?)?;
        if !(0xc0000002..=0xc0000003).contains(&owner) || prior_id.is_some_and(|p| p >= id) {
            return Err(
                "The savings statement has an unsupported actor or transaction order.".into(),
            );
        }
        let closing = tx.get("$0x818f6f6d")?;
        let delta = tx.get("$0xa662d8be")?;
        let end: i64 = decode(closing)?;
        let opening = end
            .checked_sub(decode::<i64>(delta)?)
            .filter(|&n| n >= 0)
            .ok_or("Invalid Family Savings opening balance")?;
        if end < 0 || previous_balance.is_some_and(|p| p != opening) {
            return Err("The savings transaction history does not reconcile.".into());
        }
        latest = Some(Statement {
            closing,
            delta,
            opening,
            scope: i64::from(owner - 0xc0000001),
        });
        prior_id = Some(id);
        previous_balance = Some(end);
    }
    if previous_balance != Some(balance) {
        return Err("Family Savings inventory and last statement balance disagree.".into());
    }
    latest.ok_or_else(|| "The savings statement is empty.".into())
}

fn stat_token(bytes: &[u8], scope: i64, balance: i64) -> Result<&RawValue> {
    let stats: Fields = decode(at(root(bytes)?, &["$0x7a47cb05", "$0x0635cbd9"])?)?;
    let names = column::<i64>(&stats, "$0x50983a95", "int_array")?;
    let id = only(
        (0..names.len()).filter(|&i| names[i] == STAT_NAME),
        "Family Savings statistic name",
    )?;
    let values: Fields = decode(stats.get("$0x97232209")?)?;
    let stat = column::<i64>(&values, "$0x92f37a48", "int_array")?;
    let qualifiers = column::<i64>(&values, "$0x4d20ff5b", "int_array")?;
    let owners = column::<i64>(&values, "$0x46be9d78", "int_array")?;
    let amounts = column::<&RawValue>(&values, "$0x450ce2f0", "int64_array")?;
    if [stat.len(), qualifiers.len(), owners.len()]
        .iter()
        .any(|&len| len != amounts.len())
    {
        return Err("Family Savings statistic columns have different lengths.".into());
    }
    let row = only(
        (0..stat.len())
            .filter(|&i| stat[i] == id as i64 && qualifiers[i] == 0 && owners[i] == scope),
        "current Family Savings statistic",
    )?;
    if decode::<i64>(amounts[row])? != balance {
        return Err("Family Savings statistic and account balance disagree.".into());
    }
    Ok(amounts[row])
}

struct Account<'a> {
    cash: &'a RawValue,
    stat: &'a RawValue,
    statement: Statement<'a>,
    balance: i64,
}
impl<'a> Account<'a> {
    fn read(save: &Jsav<'a>) -> Result<Self> {
        let cash = cash_token(save.block(INVENTORY)?)?;
        let balance: i64 = decode(cash)?;
        if !(0..=STARTER_CAP).contains(&balance) {
            return Err("The savings stack exceeds the verified box capacity.".into());
        }
        let statement = statement(save.block(STATEMENTS)?, balance)?;
        let stat = stat_token(save.block(STATISTICS)?, statement.scope, balance)?;
        Ok(Self {
            cash,
            stat,
            statement,
            balance,
        })
    }
    fn field(&self) -> Field {
        Field::number(
            KEY,
            "Family Savings",
            "Money in the first $5,000 BuckMe savings box. Used by Save for the Future.",
            self.balance,
            0,
            STARTER_CAP,
        )
    }
}
pub fn inspect(bytes: &[u8]) -> Result<Vec<Field>> {
    inspect_parsed(&Jsav::parse(bytes)?)
}

pub(crate) fn inspect_parsed(save: &Jsav<'_>) -> Result<Vec<Field>> {
    Ok(vec![Account::read(save)?.field()])
}

pub fn edit(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    if key != KEY {
        return Err("Unknown savings field.".into());
    }
    let save = Jsav::parse(bytes)?;
    let account = Account::read(&save)?;
    account.field().validate(value)?;
    let target: i64 = value
        .parse()
        .map_err(|_| "Enter a whole-dollar savings amount.")?;
    if target == account.balance {
        return Ok(bytes.to_vec());
    }
    let inventory = replace_tokens(save.block(INVENTORY)?, &[(account.cash, target)])?;
    let statistics = replace_tokens(save.block(STATISTICS)?, &[(account.stat, target)])?;
    let s = account.statement;
    let statement = replace_tokens(
        save.block(STATEMENTS)?,
        &[(s.closing, target), (s.delta, target - s.opening)],
    )?;
    let candidate = save.rebuild(&[
        (INVENTORY, &inventory),
        (STATISTICS, &statistics),
        (STATEMENTS, &statement),
    ])?;
    if Account::read(&Jsav::parse(&candidate)?)?.balance != target {
        return Err("Family Savings verification failed.".into());
    }
    Ok(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn book() -> Vec<u8> {
        let tx = |id, owner, end, delta| json!({"$0x9d8e7980":id,"$0x6d0bd92f":owner,"$0x818f6f6d":end,"$0xa662d8be":delta});
        serde_json::to_vec(
            &json!({"$0x24d043f2":{"$0x6296c122":{"$0x45a134ec":{"$0xf4a14422":[
            tx(21,0xc0000002u32,550,100),tx(23,0xc0000003u32,800,250)]}}}}),
        )
        .unwrap()
    }
    #[test]
    fn keeps_other_transactions_and_reconciles_final_opening() {
        let bytes = book();
        let s = statement(&bytes, 800).unwrap();
        assert_eq!((s.opening, s.scope), (550, 2));
        let updated = replace_tokens(&bytes, &[(s.closing, 4_999), (s.delta, 4_449)]).unwrap();
        let s = statement(&updated, 4_999).unwrap();
        assert_eq!(s.opening, 550);
        assert_eq!(
            replace_tokens(&updated, &[(s.closing, 800), (s.delta, 250)]).unwrap(),
            bytes
        );
    }
    #[test]
    fn rejects_ambiguous_or_stale_savings_statement() {
        let s = String::from_utf8(book()).unwrap();
        assert!(statement(s.as_bytes(), 999).is_err());
        assert!(statement(s.replace("250", "251").as_bytes(), 800).is_err());
        assert!(statement(s.replace("23,", "21,").as_bytes(), 800).is_err());
    }
}
