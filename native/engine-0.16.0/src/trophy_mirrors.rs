//! Some unfinished challenges cache the value of a story statistic. Only move
//! a cached score when its source and its previous value both match.
use super::{raw_range, Result};
use serde_json::value::RawValue;
use std::collections::HashMap;
use std::ops::Range;

const STORY: u32 = 0x5b5eeffe;
type Object<'a> = HashMap<&'a str, &'a RawValue>;
type Edits = Vec<(Range<usize>, String)>;

fn object(raw: &RawValue) -> Result<Object<'_>> {
    serde_json::from_str(raw.get()).map_err(|_| "Invalid challenge record.".into())
}

fn sequence(raw: &RawValue) -> Result<Vec<&RawValue>> {
    serde_json::from_str(raw.get()).map_err(|_| "Invalid challenge list.".into())
}

fn hash(raw: &RawValue) -> Result<u32> {
    if let Ok(val) = raw.get().parse::<u32>() {
        return Ok(val);
    }
    let val = object(raw)?;
    let text: &str = serde_json::from_str(
        val.get("$data")
            .ok_or("Missing challenge identifier.")?
            .get(),
    )
    .map_err(|e| e.to_string())?;
    u32::from_str_radix(
        text.strip_prefix("0x")
            .ok_or("Invalid challenge identifier.")?,
        16,
    )
    .map_err(|e| e.to_string())
}

fn scores(
    block: &[u8],
    param: &RawValue,
    changes: &[(u32, u32, u32, u32)],
    edits: &mut Edits,
) -> Result<()> {
    let obj = object(param)?;
    if let Some(children) = obj.get("$0xa0f018c6") {
        for child in sequence(children)? {
            scores(block, child, changes, edits)?;
        }
    }
    let (Some(src), Some(token)) = (obj.get("$0x371c022c"), obj.get("$0x7f35e4f5")) else {
        return Ok(());
    };
    if !src.get().starts_with('{') {
        return Ok(());
    }
    let keys = object(src)?;
    let Some(base) = keys.get("$0xf489d8ba") else {
        return Ok(());
    };
    let base = hash(base)?;
    if !changes.iter().any(|&(b, _, _, _)| b == base) {
        return Ok(());
    }
    let item = hash(
        keys.get("$0xf50c1b43")
            .ok_or("Missing challenge source item.")?,
    )?;
    let owner = hash(
        keys.get("$0x24d122e8")
            .ok_or("Missing challenge source owner.")?,
    )?;
    if owner == STORY {
        if let Some(&(_, _, old, new)) =
            changes.iter().find(|&&(b, i, _, _)| b == base && i == item)
        {
            if token.get().parse::<u32>() == Ok(old) && old != new {
                edits.push((raw_range(block, token)?, new.to_string()));
            }
        }
    }
    Ok(())
}

/// Each change contains the base hash, item hash, previous value and next value.
/// Skip a challenge being completed in the same operation (its parameters are replaced).
pub(super) fn mirror_updates(
    block: &[u8],
    changes: &[(u32, u32, u32, u32)],
    skip: Option<u32>,
) -> Result<Edits> {
    let root: &RawValue = serde_json::from_slice(block).map_err(|e| e.to_string())?;
    let code = object(root)?;
    let outer = object(code.get("$0x7a47cb05").ok_or("Missing code block.")?)?;
    let inner = object(outer.get("$0x3000010d").ok_or("Missing challenges.")?)?;
    let mut edits = Vec::new();
    for set in sequence(inner.get("$0x0d01aa6b").ok_or("Missing challenge sets.")?)? {
        let s = object(set)?;
        let set_id = hash(s.get("$0xe3232852").ok_or("Missing challenge set ID.")?)?;
        if set_id == 0x348d4be2 {
            continue; // Profile-wide awards have a separate lifecycle from this slot.
        }
        for item in sequence(s.get("$0x272d68ad").ok_or("Missing challenges list.")?)? {
            let c = object(item)?;
            match c.get("$0x5b6d61b8").map(|r| r.get()) {
                Some("true") => continue,
                Some("false") => {}
                _ => return Err("Unknown challenge completion flag.".into()),
            }
            if let Some(id) = skip {
                if hash(c.get("$0xb96168ee").ok_or("Missing challenge ID.")?)? == id {
                    continue;
                }
            }
            scores(
                block,
                c.get("$0xb7440b46")
                    .ok_or("Missing challenge parameters.")?,
                changes,
                &mut edits,
            )?;
        }
    }
    Ok(edits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn score(owner: u32, value: u32) -> Value {
        json!({
            "$0x7f35e4f5": value,
            "$0x371c022c": {
                "$0xf489d8ba": {"$data": "0xa1a4b648"},
                "$0xf50c1b43": {"$data": "0x00000000"},
                "$0x24d122e8": owner
            }
        })
    }

    #[test]
    fn only_unfinished_matching_scores_follow_an_edit() {
        let list = vec![
            json!({"$0xb96168ee":1,"$0x5b6d61b8":false,"$0xb7440b46":{"$0xa0f018c6":[score(STORY,5),score(STORY,3),score(7,5)]}}),
            json!({"$0xb96168ee":2,"$0x5b6d61b8":false,"$0xb7440b46":score(STORY,5)}),
            json!({"$0xb96168ee":3,"$0x5b6d61b8":true,"$0xb7440b46":score(STORY,5)}),
        ];
        let mut expected = json!({"$0x7a47cb05":{"$0x3000010d":{"$0x0d01aa6b":[{"$0xe3232852":42,"$0x272d68ad":list},{"$0xe3232852":0x348d4be2u32,"$0x272d68ad":[{"$0xb96168ee":4,"$0x5b6d61b8":false,"$0xb7440b46":score(STORY,5)}]}]}}});
        let raw = serde_json::to_vec(&expected).unwrap();
        let changes = mirror_updates(&raw, &[(0xa1a4b648, 0, 5, 6)], Some(2)).unwrap();
        assert_eq!(changes.len(), 1);
        let result = super::super::magazines::splice(&raw, changes).unwrap();
        expected["$0x7a47cb05"]["$0x3000010d"]["$0x0d01aa6b"][0]["$0x272d68ad"][0]["$0xb7440b46"]
            ["$0xa0f018c6"][0]["$0x7f35e4f5"] = json!(6);
        assert_eq!(serde_json::from_slice::<Value>(&result).unwrap(), expected);
    }
}
