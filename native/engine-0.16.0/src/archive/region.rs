//! Retain the title recorded by PS5 export metadata. For new regional releases,
//! verify GTA VI's story structures independently of that identifier.
use super::Checked;
use crate::jsav::Jsav;
use serde_json::Value;

pub(super) fn valid_ps5_title(id: &str) -> bool {
    id.strip_prefix("PPSA")
        .is_some_and(|n| n.len() == 5 && n.bytes().all(|c| c.is_ascii_digit()))
}

pub(super) fn record_title(title: &mut Option<String>, id: &str) -> Checked<()> {
    if !valid_ps5_title(id) {
        return Err("Invalid PS5 title ID in export metadata.".into());
    }
    if title.as_deref().is_some_and(|known| known != id) {
        return Err("This export contains conflicting PS5 title IDs.".into());
    }
    *title = Some(id.to_owned());
    Ok(())
}

pub(super) fn sfo_title(bytes: &[u8]) -> Checked<Option<&str>> {
    fn word(bytes: &[u8], offset: usize) -> Checked<usize> {
        Ok(u32::from_le_bytes(
            bytes
                .get(offset..offset + 4)
                .ok_or("Incomplete SFO header")?
                .try_into()?,
        ) as usize)
    }
    if !bytes.starts_with(b"\0PSF") {
        return Err("Unrecognized PS5 param.sfo format.".into());
    }
    let keys = word(bytes, 8)?;
    let values = word(bytes, 12)?;
    let count = word(bytes, 16)?;
    if count > 4096 || keys < 20 + 16 * count || keys > values || values > bytes.len() {
        return Err("Invalid param.sfo directory.".into());
    }
    let mut found = None;
    for index in 0..count {
        let e = 20 + 16 * index;
        let key_off = keys + u16::from_le_bytes(bytes[e..e + 2].try_into()?) as usize;
        let text = bytes.get(key_off..values).ok_or("Invalid SFO key")?;
        let end = text
            .iter()
            .position(|&b| b == 0)
            .ok_or("Unterminated SFO key")?;
        if &text[..end] != b"TITLE_ID" {
            continue;
        }
        if found.is_some() || bytes[e + 2..e + 4] != [4, 2] {
            return Err("Invalid SFO title field.".into());
        }
        let offset = values
            .checked_add(word(bytes, e + 12)?)
            .ok_or("Invalid SFO title offset")?;
        let length = word(bytes, e + 4)?;
        let end = offset.checked_add(length).ok_or("Invalid SFO title size")?;
        let data = bytes
            .get(offset..end)
            .and_then(|v| v.strip_suffix(&[0]))
            .ok_or("Invalid SFO title value")?;
        let id = std::str::from_utf8(data)?;
        if !valid_ps5_title(id) {
            return Err("Invalid PS5 title ID in param.sfo.".into());
        }
        found = Some(id);
    }
    Ok(found)
}

pub(super) fn verify_new_title(save: &Jsav) -> Checked<()> {
    fn table(save: &Jsav, block: u32, member: &str) -> Option<Vec<Value>> {
        let mut root: Value = serde_json::from_slice(save.block(block).ok()?).ok()?;
        let block_name = format!("$0x{block:08x}");
        let group = root
            .get_mut("$0x7a47cb05")?
            .get_mut(&block_name)?
            .get_mut(member)?
            .as_array_mut()?;
        Some(std::mem::take(group))
    }
    let owners = table(save, 0xd3f59a5e, "$0x789bdd41");
    let player = owners.as_ref().is_some_and(|all| {
        all.iter().any(|o| {
            matches!(o["$0x3e226822"].as_i64(), Some(-1073741822 | -1073741821))
                && o.get("$0xfc8f2620").is_some()
                && o.get("$0xabb1e011").is_some()
        })
    });
    let found = [
        (0xdbf71c51, "$0x1b02caf4"),
        (0x7e56d644, "$0x74b31be3"),
        (0x3000010d, "$0x0d01aa6b"),
        (0x9653b39d, "$0x32fe6867"),
    ]
    .iter()
    .filter(|&&(id, name)| table(save, id, name).is_some())
    .count();
    if !player || found < 2 {
        return Err("This regional export does not contain a recognized GTA VI story inventory and companion story tables.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_ids_are_checked_for_type_and_agreement() {
        let mut found = None;
        assert!(record_title(&mut found, "PPSA99001").is_ok());
        assert!(record_title(&mut found, "PPSA99001").is_ok());
        assert!(record_title(&mut found, "PPSA99002").is_err());
        for id in ["CUSA99001", "PPSA1", "PPSA12345X", "PPSA12A45"] {
            assert!(!valid_ps5_title(id));
        }
    }
}
