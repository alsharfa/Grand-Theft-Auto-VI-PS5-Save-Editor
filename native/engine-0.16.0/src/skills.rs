//! Character capacities appear twice in the player attributes and once each
//! in the named points and rank statistics. Resolve all copies before writing.
use super::{index, Column, Result, Rows, SavedTable, STATISTICS};
use crate::bank::{at, only, replace_tokens, root};
use crate::{content::Field, jsav::Jsav};
use serde::Deserialize;
use serde_json::value::RawValue;

const CHARACTER: u32 = 0x22a87829;
const POINTS: u32 = 0x87f41b44;
const RANK: u32 = 0xe118b47e;
const MAX: i64 = 100;

struct Character {
    name: &'static str,
    hash_text: &'static str,
    owner: u32,
}

const JASON: Character = Character {
    name: "Jason",
    hash_text: "0x257e5bac",
    owner: 0x25350e5c,
};
const LUCIA: Character = Character {
    name: "Lucia",
    hash_text: "0x2fe5af54",
    owner: 0xb3634b85,
};

struct Skill {
    label: &'static str,
    qualifier: u32,
    attribute: usize,
}
const CARDIO: Skill = Skill {
    label: "Cardio (stamina capacity)",
    qualifier: 0xbce54899,
    attribute: 1,
};
const FOCUS: Skill = Skill {
    label: "Focus capacity",
    qualifier: 0x3fcf821a,
    attribute: 3,
};

const CONTROLS: [(&str, &Character, &Skill); 4] = [
    ("jason-cardio", &JASON, &CARDIO),
    ("jason-focus", &JASON, &FOCUS),
    ("lucia-cardio", &LUCIA, &CARDIO),
    ("lucia-focus", &LUCIA, &FOCUS),
];

#[derive(Deserialize)]
struct Name<'a> {
    #[serde(rename = "$data")]
    text: &'a str,
}
#[derive(Deserialize)]
struct Player<'a> {
    #[serde(borrow, rename = "$0xacec22be")]
    name: Name<'a>,
    #[serde(default, borrow, rename = "$0x749dbb9e")]
    attributes: Option<&'a RawValue>,
}
#[derive(Deserialize)]
struct StatBlock<'a> {
    #[serde(borrow, rename = "$0x50983a95")]
    bases: Column<'a>,
    #[serde(borrow, rename = "$0x592f1d24")]
    qualifiers: Column<'a>,
    #[serde(borrow, rename = "$0xe93457ea")]
    owners: Column<'a>,
    #[serde(borrow, rename = "$0x085ee24c")]
    capacities: SavedTable<'a>,
}

struct Skills<'a> {
    players: Vec<Player<'a>>,
    bases: Vec<u32>,
    qualifiers: Vec<u32>,
    owners: Vec<u32>,
    rows: Rows<'a>,
}

struct Capacity<'a> {
    value: i64,
    attributes: [&'a RawValue; 2],
    stats: [&'a RawValue; 2],
}
impl<'a> Skills<'a> {
    fn read(character: &'a [u8], statistics: &'a [u8]) -> Result<Self> {
        let players = at(
            root(character)?,
            &["$0x7a47cb05", "$0x22a87829", "$0xdad204f6"],
        )
        .map_err(|_| "Missing character attribute records.")?;
        let players = serde_json::from_str(players.get())
            .map_err(|_| "Unrecognized character attribute records.")?;
        let stats = at(root(statistics)?, &["$0x7a47cb05", "$0x0635cbd9"])
            .map_err(|_| "Missing character statistics.")?;
        let stats: StatBlock = serde_json::from_str(stats.get())
            .map_err(|_| "Missing character statistics dictionaries or capacity table.")?;
        let dict = |col: Column<'a>| {
            col.values::<u32>()
                .map_err(|_| "Invalid capacity statistics dictionary.")
        };
        Ok(Self {
            players,
            bases: dict(stats.bases)?,
            qualifiers: dict(stats.qualifiers)?,
            owners: dict(stats.owners)?,
            rows: stats
                .capacities
                .rows("int_array")
                .map_err(|_| "Invalid capacity statistics columns.")?,
        })
    }

    fn locate(&self, character: &Character, skill: &Skill) -> Result<Capacity<'a>> {
        let player = only(
            self.players
                .iter()
                .filter(|p| p.name.text.eq_ignore_ascii_case(character.hash_text)),
            &format!("{} character record", character.name),
        )?;
        let raw = player.attributes.ok_or("Missing character attributes.")?;
        let column: Column =
            serde_json::from_str(raw.get()).map_err(|_| "Invalid character attributes.")?;
        let values: Vec<&RawValue> = column
            .values()
            .map_err(|_| "Invalid character attribute array.")?;
        let attribute = |slot| {
            values
                .get(slot)
                .copied()
                .ok_or("Missing capacity attribute.")
        };
        let attributes = [
            attribute(skill.attribute)?,
            attribute(skill.attribute + 30)?,
        ];
        let named = |dict: &[u32], hash| -> Result<usize> {
            index(dict, hash)
                .map_err(|_| "Duplicate name in the capacity statistics dictionary.")?
                .ok_or_else(|| "A capacity statistic name is missing.".into())
        };
        let qualifier = named(&self.qualifiers, skill.qualifier)?;
        let owner = named(&self.owners, character.owner)?;
        let stat = |hash| -> Result<&'a RawValue> {
            self.rows
                .scoped(named(&self.bases, hash)?, qualifier, owner)
                .map_err(|_| "Duplicate capacity statistic for this character.")?
                .ok_or_else(|| "Missing capacity statistic for this character.".into())
        };
        let stats = [stat(POINTS)?, stat(RANK)?];
        let value: i64 =
            serde_json::from_str(attributes[0].get()).map_err(|_| "Invalid capacity value.")?;
        if !(0..=MAX).contains(&value) {
            return Err("The stored capacity is outside the supported range of 0 to 100.".into());
        }
        if attributes
            .iter()
            .chain(&stats)
            .any(|r| serde_json::from_str(r.get()).ok() != Some(value))
        {
            return Err(
                "The character attributes and named points or rank records disagree.".into(),
            );
        }
        Ok(Capacity {
            value,
            attributes,
            stats,
        })
    }
}

pub(crate) fn inspect_parsed(save: &Jsav) -> Result<Vec<Field>> {
    let state = Skills::read(save.block(CHARACTER)?, save.block(STATISTICS)?)?;
    Ok(CONTROLS.iter().map(|&(key, character, skill)| {
        let label = format!("{} · {}", character.name, skill.label);
        match state.locate(character, skill) {
            Ok(cap) => Field::number(key, label, "Saved capacity points. The current meter charge and skill tier are tracked separately.", cap.value, 0, MAX),
            Err(why) => Field::info(key, label, why, "Unavailable"),
        }
    }).collect())
}

pub(crate) fn edit(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    let &(_, character, skill) = CONTROLS
        .iter()
        .find(|c| c.0 == key)
        .ok_or("Unknown character capacity.")?;
    let target = value
        .parse::<i64>()
        .ok()
        .filter(|&n| (0..=MAX).contains(&n) && n.to_string() == value)
        .ok_or("Enter a whole number from 0 to 100.")?;
    let save = Jsav::parse(bytes)?;
    let char_block = save.block(CHARACTER)?;
    let stat_block = save.block(STATISTICS)?;
    let cap = Skills::read(char_block, stat_block)?.locate(character, skill)?;
    if target == cap.value {
        return Ok(bytes.to_vec());
    }
    let changed_char = replace_tokens(char_block, &cap.attributes.map(|token| (token, target)))?;
    let changed_stat = replace_tokens(stat_block, &cap.stats.map(|token| (token, target)))?;
    if Skills::read(&changed_char, &changed_stat)?
        .locate(character, skill)?
        .value
        != target
    {
        return Err("The capacity failed its read-back check.".into());
    }
    save.rebuild(&[(CHARACTER, &changed_char), (STATISTICS, &changed_stat)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn column(values: Value) -> Value {
        json!({"$content":"int_array","$data":values})
    }

    fn player(who: &Character, cardio: i64, focus: i64) -> Value {
        let mut values = [0; 37];
        for i in [1, 31] {
            values[i] = cardio;
        }
        for i in [3, 33] {
            values[i] = focus;
        }
        json!({"$0xacec22be":{"$data":who.hash_text},"$0x749dbb9e":column(json!(&values[..]))})
    }

    fn blocks() -> (Value, Value) {
        let characters = json!({"$0x7a47cb05":{"$0x22a87829":{
            "$0xdad204f6":[player(&LUCIA, 65, 50), player(&JASON, 60, 55)]
        }}});
        let stats = json!({"$0x7a47cb05":{"$0x0635cbd9":{
            "$0x50983a95":column(json!([RANK,POINTS])),
            "$0x592f1d24":column(json!([FOCUS.qualifier,CARDIO.qualifier])),
            "$0xe93457ea":column(json!([LUCIA.owner,JASON.owner])),
            "$0x085ee24c":{
                "$0x92f37a48":column(json!([1,0,1,0,1,0,1,0])),
                "$0x4d20ff5b":column(json!([0,0,0,0,1,1,1,1])),
                "$0x46be9d78":column(json!([0,0,1,1,0,0,1,1])),
                "$0x450ce2f0":column(json!([50,50,55,55,65,65,60,60]))
            }
        }}});
        (characters, stats)
    }

    #[test]
    fn resolves_four_copies_by_character_and_named_statistics() {
        let (mut characters, stats) = blocks();
        let array = characters
            .pointer_mut("/$0x7a47cb05/$0x22a87829/$0xdad204f6")
            .unwrap();
        array.as_array_mut().unwrap().reverse();
        let chars = serde_json::to_vec(&characters).unwrap();
        let nums = serde_json::to_vec(&stats).unwrap();
        let skills = Skills::read(&chars, &nums).unwrap();
        assert_eq!(skills.locate(&JASON, &CARDIO).unwrap().value, 60);
        assert_eq!(skills.locate(&LUCIA, &CARDIO).unwrap().value, 65);
        assert_eq!(skills.locate(&JASON, &FOCUS).unwrap().value, 55);
        assert_eq!(skills.locate(&LUCIA, &FOCUS).unwrap().value, 50);
    }

    #[test]
    fn rejects_disagreement_missing_copies_duplicate_owners_and_rows() {
        let (characters, stats) = blocks();
        let chars = serde_json::to_vec(&characters).unwrap();
        for path in [
            "$0x450ce2f0/$data/6",
            "$0x450ce2f0/$data/7",
            "$0x92f37a48/$data/6",
        ] {
            let mut bad = stats.clone();
            *bad.pointer_mut(&format!("/$0x7a47cb05/$0x0635cbd9/$0x085ee24c/{path}"))
                .unwrap() = json!(0);
            let nums = serde_json::to_vec(&bad).unwrap();
            let skills = Skills::read(&chars, &nums).unwrap();
            assert!(skills.locate(&JASON, &CARDIO).is_err());
            assert!(skills.locate(&JASON, &FOCUS).is_ok());
            assert!(skills.locate(&LUCIA, &CARDIO).is_ok());
        }
        let nums = serde_json::to_vec(&stats).unwrap();
        for (path, replacement) in [
            ("/1/$0x749dbb9e/$data/31", json!(59)),
            ("/1/$0x749dbb9e/$data/31", json!("60")),
            ("/1/$0x749dbb9e/$content", json!("float_array")),
            ("/0/$0xacec22be/$data", json!(JASON.hash_text)),
        ] {
            let mut bad = characters.clone();
            *bad.pointer_mut(&format!("/$0x7a47cb05/$0x22a87829/$0xdad204f6{path}"))
                .unwrap() = replacement;
            let bad = serde_json::to_vec(&bad).unwrap();
            assert!(Skills::read(&bad, &nums)
                .unwrap()
                .locate(&JASON, &CARDIO)
                .is_err());
        }
    }
}
