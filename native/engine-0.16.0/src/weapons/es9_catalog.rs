//! Attachment families for the Girardi ES9 in the supplied PS5 build.
//! Extracted from packs_concat.rpf / 0x3626C6F0: the ES9 spec's 37-item
//! list at +0x35D4, joined on item ID to the 41 attachment rows at +0x4560.

pub(super) fn family_for(item: u32) -> Option<u32> {
    let family = match item {
        0xfdd8b912 | 0xa9e4615a | 0x6c02da1f | 0x245634f2 | 0x7fb10cc7 => 0x0ee68bd5,
        0x8e5fdf83 | 0x5987eb56 => 0x178c6b56,
        0xc4eef685 | 0x599a84fe | 0xf823d5f4 | 0x026f10c5 => 0x1f185279,
        0x505e4b62 | 0xeec89f67 => 0x31cd13b0,
        0x3c7fcab1 | 0x94a6bc7f | 0x5f5bc59f => 0x476b7339,
        0x01f12461 | 0x1032c0e4 => 0x83643996,
        0xa95914e4 | 0xb7f4b227 | 0xaa86174a | 0x9377e92e | 0x42b2465f | 0x50c0e27c => 0x853e480b,
        0x97083091 => 0xb05d5208,
        0x78dcc30c | 0x8db9ecc6 | 0xa4226c5f | 0x92dbc9d2 => 0xcf09765a,
        0xee48726a | 0xbc8a0eee => 0xcfbc19dc,
        0x67d95084 | 0x798cf3eb => 0xd75fc4d7,
        0x2ae4a682 | 0x03b35814 => 0xe14b40cb,
        0x629f205a | 0xd9e83dc4 => 0xf9391ce5,
        _ => return None,
    };
    Some(family)
}

// Each label maps to the exact lowercase JOAAT of WEAPONMODSLOT_<NAME>.
pub(super) fn family_label(hash: u32) -> Option<&'static str> {
    match hash {
        0x1f185279 => Some("Kit"),
        0x0ee68bd5 => Some("Decoration"),
        0x31cd13b0 => Some("Barrel"),
        0xd75fc4d7 => Some("Slide"),
        0xe14b40cb => Some("Frame"),
        0x476b7339 => Some("Magazine"),
        0xb05d5208 => Some("Magwell"),
        0x853e480b => Some("Muzzle"),
        0xf9391ce5 => Some("Sight"),
        0xcf09765a => Some("Optic"),
        0x178c6b56 => Some("Trigger"),
        0x83643996 => Some("Accessory"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name_hash(name: &str) -> u32 {
        let mut h = 0u32;
        for byte in name.bytes().map(|b| b.to_ascii_lowercase()) {
            h = h.wrapping_add(u32::from(byte));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }

    #[test]
    fn decoration_item_and_named_families_match_archive_hashes() {
        let hash = name_hash("WEAPONMODSLOT_DECORATION");
        assert_eq!(family_for(0xfdd8b912), Some(hash));
        assert_eq!(family_label(hash), Some("Decoration"));
        for label in ["Kit", "Barrel", "Slide", "Frame", "Magazine", "Magwell",
                      "Muzzle", "Sight", "Optic", "Trigger", "Accessory"] {
            assert_eq!(family_label(name_hash(&format!("WEAPONMODSLOT_{label}"))), Some(label));
        }
        assert_eq!(family_for(0), None);
    }
}
