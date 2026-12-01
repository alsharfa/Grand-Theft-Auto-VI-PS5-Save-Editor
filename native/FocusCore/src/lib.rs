//! Lossless updates to a decoded JSAV's phone Cardio and Focus levels.
pub mod ffi;
mod jsav;
use jsav::Jsav;
use serde::{
    de::{MapAccess, Visitor},
    Deserialize,
};
use serde_json::value::RawValue;
use std::{fmt, ops::Range};

const PHYSIQUE: u32 = 0x46f14889;
const STATS: u32 = 0x0635cbd9;
const FOCUS: u32 = 0xe391e9e5;
const CURRENT: u32 = 0x29bf0dee;
const UPS: u32 = 0x6a2101ee;
const DOWNS: u32 = 0xbc5bfe69;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Workout {
    Focus,
    Cardio,
}
impl Workout {
    fn keys(self) -> (u32, &'static str, &'static str) {
        match self {
            Self::Focus => (FOCUS, "$0xd3de8c6b", "$0x168792d9"),
            Self::Cardio => (0x151fa137, "$0x381bd0ae", "$0xbbacaf36"),
        }
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Character {
    Jason,
    Lucia,
}
impl Character {
    fn keys(self) -> (&'static str, u32) {
        match self {
            Self::Jason => ("$0x6e3c5198", 0x25350e5c),
            Self::Lucia => ("$0x149f1b42", 0xb3634b85),
        }
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct FocusState {
    pub physique_tier: i32,
    pub current_level: i32,
    pub level_ups: i32,
    pub level_downs: i32,
    pub progress: i32,
}

impl FocusState {
    pub fn phone_level(self) -> u8 {
        (self.physique_tier + 1) as u8
    }
    pub fn consistent(self) -> bool {
        self.physique_tier == self.current_level
            && self.level_ups - self.level_downs == self.current_level
    }
}

// Keep raw token slices, including the exact spelling of every unrelated integer.
// Unrelated duplicates are legal in some game blocks. Ambiguous selected keys fail closed.
struct Members<'a>(Vec<(String, &'a RawValue)>);
impl<'de> Deserialize<'de> for Members<'de> {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = Members<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                mut map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                let mut items = Vec::new();
                while let Some(pair) = map.next_entry::<String, &'de RawValue>()? {
                    items.push(pair);
                }
                Ok(Members(items))
            }
        }
        deserializer.deserialize_map(Object)
    }
}

fn decode<'a, T: Deserialize<'a>>(token: &'a RawValue) -> Result<T> {
    serde_json::from_str(token.get()).map_err(|e| format!("Invalid workout record: {e}"))
}
fn one<T>(mut values: impl Iterator<Item = T>, description: &str) -> Result<T> {
    let first = values
        .next()
        .ok_or_else(|| format!("Missing {description}."))?;
    if values.next().is_some() {
        return Err(format!("Ambiguous {description}."));
    }
    Ok(first)
}
impl<'a> Members<'a> {
    fn get(&self, key: &str) -> Result<&'a RawValue> {
        one(
            self.0.iter().filter_map(|(k, v)| (k == key).then_some(*v)),
            key,
        )
    }
    fn column<T: Deserialize<'a>>(&self, key: &str) -> Result<Vec<T>> {
        let col: Members = decode(self.get(key)?)?;
        if decode::<&str>(col.get("$content")?)? != "int_array" {
            return Err(format!("Unexpected column type for {key}."));
        }
        decode(col.get("$data")?)
    }
}
fn object_at<'a>(data: &'a [u8], path: &[&str]) -> Result<Members<'a>> {
    let mut token = serde_json::from_slice::<&RawValue>(data).map_err(|e| e.to_string())?;
    for k in path {
        token = decode::<Members>(token)?.get(k)?;
    }
    decode(token)
}
fn name_index(names: &[i64], sought: u32) -> Result<usize> {
    let label = format!("dictionary entry 0x{sought:08x}");
    one(
        names.iter().enumerate().filter_map(|(i, h)| {
            (*h == i64::from(sought) || *h == i64::from(sought as i32)).then_some(i)
        }),
        &label,
    )
}

struct Tokens<'a> {
    tier: &'a RawValue,
    current: &'a RawValue,
    ups: &'a RawValue,
    downs: &'a RawValue,
    progress: &'a RawValue,
}
impl<'a> Tokens<'a> {
    fn locate(
        physique: &'a [u8],
        stats: &'a [u8],
        who: Character,
        workout: Workout,
    ) -> Result<Self> {
        let (qualifier_hash, tier_key, progress_key) = workout.keys();
        let (person, owner) = who.keys();
        let physique = object_at(
            physique,
            &["$0x24d043f2", "$0x46f14889", "$0x45a134ec", person],
        )?;
        let stats = object_at(stats, &["$0x7a47cb05", "$0x0635cbd9"])?;
        let bases = stats.column::<i64>("$0x50983a95")?;
        let qualifiers = stats.column::<i64>("$0x592f1d24")?;
        let owners = stats.column::<i64>("$0xe93457ea")?;
        let qualifier = name_index(&qualifiers, qualifier_hash)?;
        let owner_idx = name_index(&owners, owner)?;
        let table: Members = decode(stats.get("$0x085ee24c")?)?;
        let bid = table.column::<usize>("$0x92f37a48")?;
        let qid = table.column::<usize>("$0x4d20ff5b")?;
        let oid = table.column::<usize>("$0x46be9d78")?;
        let values = table.column::<&RawValue>("$0x450ce2f0")?;
        if [
            (bid.len(), bases.len(), &bid),
            (qid.len(), qualifiers.len(), &qid),
            (oid.len(), owners.len(), &oid),
        ]
        .iter()
        .any(|(len, limit, indices)| *len != values.len() || indices.iter().any(|i| *i >= *limit))
        {
            return Err("Invalid lengths or indices in the scoped statistics table.".into());
        }
        let stat = |key| -> Result<&'a RawValue> {
            let idx = name_index(&bases, key)?;
            one(
                (0..values.len()).filter_map(|i| {
                    (bid[i] == idx && qid[i] == qualifier && oid[i] == owner_idx)
                        .then_some(values[i])
                }),
                &format!("scoped {workout:?} row 0x{key:08x}"),
            )
        };
        Ok(Self {
            tier: physique.get(tier_key)?,
            progress: physique.get(progress_key)?,
            current: stat(CURRENT)?,
            ups: stat(UPS)?,
            downs: stat(DOWNS)?,
        })
    }
    fn state(&self) -> Result<FocusState> {
        let state = FocusState {
            physique_tier: decode(self.tier)?,
            current_level: decode(self.current)?,
            level_ups: decode(self.ups)?,
            level_downs: decode(self.downs)?,
            progress: decode(self.progress)?,
        };
        if !(0..=3).contains(&state.physique_tier)
            || !(0..=3).contains(&state.current_level)
            || state.level_ups < 0
            || state.level_downs < 0
            || state.progress < 0
        {
            return Err(
                "A workout tier or progression counter lies outside its supported range.".into(),
            );
        }
        Ok(state)
    }
}

fn parse(bytes: &[u8]) -> Result<Jsav<'_>> {
    if bytes.len() > 64 * 1024 * 1024 {
        return Err("Decoded story slot exceeds 64 MiB.".into());
    }
    Jsav::parse(bytes)
}
pub fn inspect(bytes: &[u8], who: Character) -> Result<FocusState> {
    inspect_workout(bytes, who, Workout::Focus)
}
pub fn inspect_workout(bytes: &[u8], who: Character, workout: Workout) -> Result<FocusState> {
    let g = parse(bytes)?;
    Tokens::locate(g.block(PHYSIQUE)?, g.block(STATS)?, who, workout)?.state()
}

fn replace(source: &[u8], changes: &[(&RawValue, i32)]) -> Result<Vec<u8>> {
    let mut spans = Vec::<(Range<usize>, String)>::new();
    for &(token, number) in changes {
        if decode::<i32>(token)? == number {
            continue;
        }
        let original = token.get().as_bytes();
        let at = (original.as_ptr() as usize)
            .checked_sub(source.as_ptr() as usize)
            .ok_or("Invalid workout token location.")?;
        let end = at
            .checked_add(original.len())
            .ok_or("Workout token overflows its block.")?;
        if source.get(at..end) != Some(original) {
            return Err("Workout token does not belong to the expected block.".into());
        }
        spans.push((at..end, number.to_string()));
    }
    spans.sort_by_key(|(range, _)| range.start);
    let mut out = Vec::with_capacity(source.len());
    let mut last = 0;
    for (range, value) in spans {
        out.extend_from_slice(
            source
                .get(last..range.start)
                .ok_or("Overlapping Workout tokens.")?,
        );
        out.extend_from_slice(value.as_bytes());
        last = range.end;
    }
    out.extend_from_slice(&source[last..]);
    Ok(out)
}
pub fn apply(bytes: &[u8], who: Character, phone_level: u8) -> Result<Vec<u8>> {
    apply_workout(bytes, who, Workout::Focus, phone_level)
}
pub fn apply_workout(
    bytes: &[u8],
    who: Character,
    workout: Workout,
    phone_level: u8,
) -> Result<Vec<u8>> {
    if !(1..=4).contains(&phone_level) {
        return Err("Choose a workout level from 1 to 4.".into());
    }
    let original = parse(bytes)?;
    let p = original.block(PHYSIQUE)?;
    let s = original.block(STATS)?;
    let tokens = Tokens::locate(p, s, who, workout)?;
    let old = tokens.state()?;
    let tier = i32::from(phone_level) - 1;
    let expected_ups = old
        .level_downs
        .checked_add(tier)
        .ok_or("Workout level-ups exceed the supported counter range.")?;
    if old.physique_tier == tier && old.consistent() {
        return Ok(bytes.to_vec());
    }
    // A previous edit could place the tier at the desired value while leaving an old level's points and counters.
    // A stats-only discrepancy is repairable without discarding legitimately earned points at this tier.
    let clear_progress = old.physique_tier != tier || old.level_ups != expected_ups;
    let points = if clear_progress { 0 } else { old.progress };
    let changed_p = replace(p, &[(tokens.tier, tier), (tokens.progress, points)])?;
    let changed_s = replace(s, &[(tokens.current, tier), (tokens.ups, expected_ups)])?;
    let result = original.rebuild(&[(PHYSIQUE, &changed_p), (STATS, &changed_s)])?;
    let expected = FocusState {
        physique_tier: tier,
        current_level: tier,
        level_ups: expected_ups,
        level_downs: old.level_downs,
        progress: points,
    };
    if inspect_workout(&result, who, workout)? != expected {
        return Err("Reopening the edited slot failed the workout progression check.".into());
    }
    Ok(result)
}

#[cfg(test)]
mod focus_tests {
    use super::*;
    use serde_json::json;

    // Build a small independent JSAV containing two character owners, unrelated stats and an untouched script section.
    fn sample(
        phys: impl FnOnce(&mut serde_json::Value),
        stats: impl FnOnce(&mut serde_json::Value),
    ) -> Vec<u8> {
        let typed = |v| json!({"$content":"int_array","$data":v});
        let mut physique = json!({"$0x24d043f2":{"$0x46f14889":{"$0x45a134ec":{
            "$0x6e3c5198":{"$0xd3de8c6b":1,"$0x168792d9":98,"$0x381bd0ae":2},
            "$0x149f1b42":{"$0xd3de8c6b":2,"$0x168792d9":11}
        }}}});
        let mut statistics = json!({"$0x7a47cb05":{"$0x0635cbd9":{
            "$0x50983a95":typed(json!([UPS, DOWNS, CURRENT])),
            "$0x592f1d24":typed(json!([777,FOCUS])),
            "$0xe93457ea":typed(json!([Character::Lucia.keys().1,Character::Jason.keys().1])),
            "$0x085ee24c":{
                "$0x92f37a48":typed(json!([2,1,0,2,0,1,0])),
                "$0x4d20ff5b":typed(json!([1,1,1,1,1,1,0])),
                "$0x46be9d78":typed(json!([0,0,0,1,1,1,1])),
                "$0x450ce2f0":typed(json!([2,0,2,1,2,1,89]))
            }
        }}});
        phys(&mut physique["$0x24d043f2"]["$0x46f14889"]["$0x45a134ec"]);
        stats(&mut statistics["$0x7a47cb05"]["$0x0635cbd9"]);
        let stats = statistics.to_string();
        let ph = physique.to_string();
        let unknown = r#"{"$0x24d043f2":{"$0x1234abcd":{"opaque":0.2500000,"u64":18446744073709551615,"repeat":1,"repeat":2}}}"#;
        let mut bytes = vec![0u8; 80];
        bytes[0..4].copy_from_slice(b"JSAV");
        bytes[4..8].copy_from_slice(&3u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
        bytes[12..16].copy_from_slice(&2u32.to_le_bytes());
        for (i, (id, sep, body)) in [
            (
                STATS,
                b"{\"CodeSaveBlocks\":[\r\n".as_slice(),
                stats.as_str(),
            ),
            (
                PHYSIQUE,
                b"],\r\n\"ScriptSaveBlocks\":[\r\n".as_slice(),
                ph.as_str(),
            ),
            (0x1234abcd, b",\r\n".as_slice(), unknown),
        ]
        .into_iter()
        .enumerate()
        {
            bytes.extend_from_slice(sep);
            let at = 16 + i * 20;
            let offset = bytes.len() as u32;
            for (j, n) in [id, 1, 0, offset, body.len() as u32]
                .into_iter()
                .enumerate()
            {
                bytes[at + 4 * j..at + 4 * j + 4].copy_from_slice(&n.to_le_bytes());
            }
            bytes.extend_from_slice(body.as_bytes());
        }
        bytes.extend_from_slice(b"]\r\n}");
        let size = (bytes.len() + 16) & !15;
        bytes.resize(size, 0);
        bytes
    }
    #[test]
    fn cardio_repairs_history_without_touching_focus_or_the_other_character() {
        let src = sample(
            |p| {
                p["$0x6e3c5198"]["$0xbbacaf36"] = json!(54);
                p["$0x149f1b42"]["$0x381bd0ae"] = json!(1);
                p["$0x149f1b42"]["$0xbbacaf36"] = json!(27);
            },
            |s| {
                s["$0x592f1d24"]["$data"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(0x151fa137_u32));
                let t = &mut s["$0x085ee24c"];
                // CURRENT, UPS, DOWNS for Jason, followed by Lucia.
                for (key, appended) in [
                    ("$0x92f37a48", [2, 0, 1, 2, 0, 1]),
                    ("$0x4d20ff5b", [2, 2, 2, 2, 2, 2]),
                    ("$0x46be9d78", [1, 1, 1, 0, 0, 0]),
                    ("$0x450ce2f0", [2, 2, 1, 1, 1, 0]),
                ] {
                    t[key]["$data"]
                        .as_array_mut()
                        .unwrap()
                        .extend(appended.map(|n| json!(n)));
                }
            },
        );
        let state = |bytes: &[u8], who, skill| inspect_workout(bytes, who, skill).unwrap();
        for level in 1..=4 {
            let edited = apply_workout(&src, Character::Jason, Workout::Cardio, level).unwrap();
            let cardio = state(&edited, Character::Jason, Workout::Cardio);
            assert!(cardio.consistent());
            assert_eq!(
                (cardio.phone_level(), cardio.level_downs, cardio.progress),
                (level, 1, 0)
            );
            assert_eq!(
                apply_workout(&edited, Character::Jason, Workout::Cardio, level).unwrap(),
                edited
            );
            for (who, skill) in [
                (Character::Jason, Workout::Focus),
                (Character::Lucia, Workout::Cardio),
                (Character::Lucia, Workout::Focus),
            ] {
                assert_eq!(state(&src, who, skill), state(&edited, who, skill));
            }
        }
        assert_eq!(
            apply_workout(&src, Character::Lucia, Workout::Cardio, 2).unwrap(),
            src
        );
    }
    #[test]
    fn upgrades_preserving_history_other_owner_and_unknown_data() {
        let src = sample(|_| {}, |_| {});
        let before = inspect(&src, Character::Jason).unwrap();
        assert!(before.consistent());
        let out = apply(&src, Character::Jason, 4).unwrap();
        assert_eq!(
            inspect(&out, Character::Jason).unwrap(),
            FocusState {
                physique_tier: 3,
                current_level: 3,
                level_ups: 4,
                level_downs: 1,
                progress: 0
            }
        );
        assert_eq!(
            inspect(&src, Character::Lucia).unwrap(),
            inspect(&out, Character::Lucia).unwrap()
        );
        assert_eq!(
            parse(&src).unwrap().block(0x1234abcd).unwrap(),
            parse(&out).unwrap().block(0x1234abcd).unwrap()
        );
        assert_eq!(apply(&out, Character::Jason, 4).unwrap(), out);
        assert_eq!(apply(&src, Character::Jason, 2).unwrap(), src);
    }
    #[test]
    fn repairs_a_previous_native_edit_even_if_it_already_reports_four() {
        let src = sample(
            |p| p["$0x6e3c5198"]["$0xd3de8c6b"] = json!(3),
            |s| s["$0x085ee24c"]["$0x450ce2f0"]["$data"][3] = json!(3),
        );
        let prior = inspect(&src, Character::Jason).unwrap();
        assert_eq!(prior.phone_level(), 4);
        assert!(!prior.consistent());
        let out = apply(&src, Character::Jason, 4).unwrap();
        let s = inspect(&out, Character::Jason).unwrap();
        assert_eq!((s.progress, s.level_ups, s.level_downs), (0, 4, 1));
        assert!(s.consistent());
    }
    #[test]
    fn preserves_points_at_a_legitimately_earned_tier_with_stale_mirror() {
        let src = sample(
            |_| {},
            |s| s["$0x085ee24c"]["$0x450ce2f0"]["$data"][3] = json!(0),
        );
        let out = apply(&src, Character::Jason, 2).unwrap();
        assert_eq!(
            parse(&src).unwrap().block(PHYSIQUE).unwrap(),
            parse(&out).unwrap().block(PHYSIQUE).unwrap()
        );
        let s = inspect(&out, Character::Jason).unwrap();
        assert!(s.consistent());
        assert_eq!(s.progress, 98);
    }
    #[test]
    fn diagnoses_ambiguous_or_corrupt_data_without_writing() {
        for (case, make) in [
            ("absent dictionary key", 0),
            ("duplicate matching dictionary key", 1),
            ("wrong array kind", 2),
            ("mismatched column length", 3),
            ("out of range dictionary index", 4),
            ("wrong owner", 5),
            ("duplicate scoped row", 6),
            ("missing counter", 7),
            ("negative history", 8),
            ("unrepresentable sum", 9),
        ] {
            let src = sample(
                |_| {},
                |s| {
                    let tab = "$0x085ee24c";
                    let data = "$data";
                    match make {
                        0 => s["$0x592f1d24"][data][1] = json!(0),
                        1 => s["$0x592f1d24"][data][0] = json!(FOCUS),
                        2 => s[tab]["$0x450ce2f0"]["$content"] = json!("float_array"),
                        3 => {
                            s[tab]["$0x450ce2f0"][data].as_array_mut().unwrap().pop();
                        }
                        4 => s[tab]["$0x46be9d78"][data][0] = json!(9999),
                        5 => s["$0xe93457ea"][data][1] = json!(101),
                        6 => s[tab]["$0x4d20ff5b"][data][6] = json!(1),
                        7 => s[tab]["$0x92f37a48"][data][5] = json!(0),
                        8 => s[tab]["$0x450ce2f0"][data][5] = json!(-1),
                        _ => s[tab]["$0x450ce2f0"][data][5] = json!(i32::MAX),
                    }
                },
            );
            assert!(apply(&src, Character::Jason, 4).is_err(), "{case}");
        }
        let missing = sample(
            |p| {
                p["$0x6e3c5198"]
                    .as_object_mut()
                    .unwrap()
                    .remove("$0x168792d9");
            },
            |_| {},
        );
        assert!(apply(&missing, Character::Jason, 4).is_err());
        let a = sample(|_| {}, |_| {});
        assert!(apply(&a, Character::Jason, 0).is_err());
        assert!(apply(&a, Character::Jason, 5).is_err());
    }
    #[test]
    fn rejects_a_duplicate_selected_object_member() {
        let src = sample(|_| {}, |_| {});
        let save = parse(&src).unwrap();
        let raw = std::str::from_utf8(save.block(PHYSIQUE).unwrap()).unwrap();
        let broken = raw.replace("\"$0xd3de8c6b\":1", "\"$0xd3de8c6b\":1,\"$0xd3de8c6b\":0");
        let data = save.rebuild(&[(PHYSIQUE, broken.as_bytes())]).unwrap();
        assert!(inspect(&data, Character::Jason).is_err());
    }
}
