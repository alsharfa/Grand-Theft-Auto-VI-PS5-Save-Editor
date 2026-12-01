//! Lossless handling of the indexed JSAV v3 layout found in GTA VI PS5 saves.
//! The first directory word is the inner JSON block name (a 32-bit identifier).
//! Both bank-related blocks can change size, so all following offsets are rebuilt.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

const HEADER: usize = 16;
const ENTRY: usize = 20;
const CODE_PREFIX: &[u8] = b"{\"CodeSaveBlocks\":[\r\n";
const SCRIPT_PREFIX: &[u8] = b"],\r\n\"ScriptSaveBlocks\":[\r\n";
const SEPARATOR: &[u8] = b",\r\n";
const END: &[u8] = b"]\r\n}";
// The supplied PPSA38500 decoded autosave ends with this exact suffix even
// though the end of the file is not aligned. Keep the suffix on export.
const UNALIGNED_TERMINATOR: &[u8] = &[0; 5];

struct Block {
    id: u32,
    range: Range<usize>,
}

/// Validated directory and original bytes. No block is reserialized.
pub struct Jsav<'a> {
    input: &'a [u8],
    blocks: Vec<Block>,
    json_end: usize,
}

fn word(bytes: &[u8], at: usize) -> Result<u32, String> {
    let b = bytes.get(at..at + 4).ok_or("Truncated JSAV directory")?;
    Ok(u32::from_le_bytes(b.try_into().unwrap()))
}

fn align16(n: usize) -> Result<usize, String> {
    n.checked_add(15)
        .map(|v| v & !15)
        .ok_or_else(|| "JSAV alignment overflow".to_owned())
}

fn consume(input: &[u8], at: &mut usize, pattern: &[u8]) -> Result<(), String> {
    if !input
        .get(*at..)
        .is_some_and(|tail| tail.starts_with(pattern))
    {
        return Err("Unexpected JSAV JSON framing".into());
    }
    *at += pattern.len();
    Ok(())
}

impl<'a> Jsav<'a> {
    pub fn parse(input: &'a [u8]) -> Result<Self, String> {
        if input.get(..4) != Some(b"JSAV") || word(input, 4)? != 3 {
            return Err("Expected a JSAV version 3 story save".into());
        }
        let code = word(input, 8)? as usize;
        let script = word(input, 12)? as usize;
        let count = code
            .checked_add(script)
            .ok_or("JSAV block count overflow")?;
        let directory_end = count
            .checked_mul(ENTRY)
            .and_then(|n| HEADER.checked_add(n))
            .ok_or("JSAV directory length overflow")?;
        let mut at = align16(directory_end)?;
        let gap = input
            .get(directory_end..at)
            .ok_or("Truncated JSAV block directory")?;
        if gap.iter().any(|&byte| byte != 0) {
            return Err("Unrecognized JSAV directory padding".into());
        }
        consume(input, &mut at, CODE_PREFIX)?;
        let mut blocks = Vec::with_capacity(count);
        let mut ids = HashSet::new();
        for (n, root, count_in_group) in [(0, "7a47cb05", code), (1, "24d043f2", script)] {
            if n == 1 {
                consume(input, &mut at, SCRIPT_PREFIX)?;
            }
            for i in 0..count_in_group {
                if i != 0 {
                    consume(input, &mut at, SEPARATOR)?;
                }
                let base = HEADER + blocks.len() * ENTRY;
                let id = word(input, base)?;
                if word(input, base + 4)? != 1 || word(input, base + 8)? != 0 {
                    return Err(format!(
                        "Unsupported directory flags for JSAV block {id:08x}"
                    ));
                }
                if !ids.insert(id) {
                    return Err(format!("Duplicate JSAV block identifier {id:08x}"));
                }
                let start = word(input, base + 12)? as usize;
                let length = word(input, base + 16)? as usize;
                let end = start
                    .checked_add(length)
                    .ok_or("JSAV block length overflow")?;
                let bytes = input
                    .get(start..end)
                    .ok_or("JSAV block exceeds save size")?;
                if start != at {
                    return Err(format!("Index offset does not locate JSAV block {id:08x}"));
                }
                let marker = format!("{{\"$0x{root}\":{{\"$0x{id:08x}\":");
                if !bytes.starts_with(marker.as_bytes()) || !bytes.ends_with(b"}}") {
                    return Err(format!("JSAV directory and JSON block {id:08x} disagree"));
                }
                // Validate the JSON without transforming number spellings, key order, or bytes.
                serde_json::from_slice::<serde_json::Value>(bytes)
                    .map_err(|e| format!("Invalid JSON inside JSAV block {id:08x}: {e}"))?;
                blocks.push(Block {
                    id,
                    range: start..end,
                });
                at = end;
            }
        }
        consume(input, &mut at, END)?;
        let padded = align16(at.checked_add(1).ok_or("JSAV size overflow")?)?;
        let tail = &input[at..];
        let aligned = padded == input.len() && tail.iter().all(|&byte| byte == 0);
        if !aligned && tail != UNALIGNED_TERMINATOR {
            return Err("Unrecognized JSAV terminator or trailing data".into());
        }
        Ok(Self {
            input,
            blocks,
            json_end: at,
        })
    }

    pub fn block(&self, id: u32) -> Result<&'a [u8], String> {
        self.blocks
            .iter()
            .find(|b| b.id == id)
            .map(|b| &self.input[b.range.clone()])
            .ok_or_else(|| format!("Required JSAV block {id:08x} is missing"))
    }

    /// Splice new block JSON and adjust the directory while copying every unrelated byte.
    pub fn rebuild(&self, replacements: &[(u32, &[u8])]) -> Result<Vec<u8>, String> {
        let mut changed = HashMap::new();
        for &(id, bytes) in replacements {
            self.block(id)?;
            if changed.insert(id, bytes).is_some() {
                return Err(format!("Multiple replacements for JSAV block {id:08x}"));
            }
        }
        let mut out = Vec::with_capacity(self.input.len());
        let mut last = 0;
        for (i, block) in self.blocks.iter().enumerate() {
            out.extend_from_slice(&self.input[last..block.range.start]);
            let bytes = changed
                .get(&block.id)
                .copied()
                .unwrap_or_else(|| &self.input[block.range.clone()]);
            let start =
                u32::try_from(out.len()).map_err(|_| "JSAV output offset exceeds 32 bits")?;
            let length = u32::try_from(bytes.len()).map_err(|_| "JSAV block exceeds 32 bits")?;
            start
                .checked_add(length)
                .ok_or("JSAV output exceeds 32 bits")?;
            let pos = HEADER + i * ENTRY + 12;
            out[pos..pos + 4].copy_from_slice(&start.to_le_bytes());
            out[pos + 4..pos + 8].copy_from_slice(&length.to_le_bytes());
            out.extend_from_slice(bytes);
            last = block.range.end;
        }
        out.extend_from_slice(&self.input[last..self.json_end]);
        if self.input.len() % 16 == 0 {
            let padded = align16(out.len().checked_add(1).ok_or("JSAV output too large")?)?;
            out.resize(padded, 0);
        } else {
            out.extend_from_slice(&self.input[self.json_end..]);
        }
        Self::validate_rebuilt(&out)?;
        Ok(out)
    }

    /// Retain the fixed footer across multiple edits even when an intermediate
    /// serialization happens to have a length divisible by 16.
    #[cfg(test)]
    pub(crate) fn keep_fixed_terminator(bytes: &mut Vec<u8>) -> Result<(), String> {
        let end = Jsav::parse(bytes)?.json_end;
        bytes.truncate(end);
        bytes.extend_from_slice(UNALIGNED_TERMINATOR);
        Ok(())
    }

    fn validate_rebuilt(bytes: &[u8]) -> Result<(), String> {
        Jsav::parse(bytes).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A miniature two-family layout, assembled independently of the serializer.
    fn sample() -> Vec<u8> {
        let mut v = vec![0u8; 80]; // 16 + 3 * 20, rounded up to 16 bytes
        v[..4].copy_from_slice(b"JSAV");
        for (at, value) in [(4, 3u32), (8, 2), (12, 1)] {
            v[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (i, (id, family, prefix)) in [
            (0x11u32, "7a47cb05", CODE_PREFIX),
            (0x22, "7a47cb05", SEPARATOR),
            (0x33, "24d043f2", SCRIPT_PREFIX),
        ]
        .iter()
        .enumerate()
        {
            v.extend_from_slice(prefix);
            let payload = format!("{{\"$0x{family}\":{{\"$0x{id:08x}\":{{\"v\":[1.0,2E-07]}}}}}}");
            let entry = HEADER + i * ENTRY;
            let words = [*id, 1, 0, v.len() as u32, payload.len() as u32];
            for (j, value) in words.iter().enumerate() {
                v[entry + j * 4..entry + j * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            v.extend_from_slice(payload.as_bytes());
        }
        v.extend_from_slice(END);
        v.push(0);
        while v.len() % 16 != 0 {
            v.push(0);
        }
        v
    }

    #[test]
    fn multiple_edits_move_following_offsets_while_preserving_other_blocks() {
        let original = sample();
        let s = Jsav::parse(&original).unwrap();
        assert_eq!(s.rebuild(&[]).unwrap(), original);
        let a = String::from_utf8(s.block(0x11).unwrap().to_vec())
            .unwrap()
            .replace("1.0", "122222233333");
        let b = String::from_utf8(s.block(0x22).unwrap().to_vec())
            .unwrap()
            .replace("2E-07", "0");
        let output = s
            .rebuild(&[(0x11, a.as_bytes()), (0x22, b.as_bytes())])
            .unwrap();
        let again = Jsav::parse(&output).unwrap();
        assert_eq!(again.block(0x11).unwrap(), a.as_bytes());
        assert_eq!(again.block(0x22).unwrap(), b.as_bytes());
        assert_eq!(again.block(0x33).unwrap(), s.block(0x33).unwrap());
        let restored = again
            .rebuild(&[
                (0x11, s.block(0x11).unwrap()),
                (0x22, s.block(0x22).unwrap()),
            ])
            .unwrap();
        assert_eq!(original, restored);
    }

    #[test]
    fn preserves_unaligned_five_byte_terminator_on_rebuild() {
        let mut original = sample();
        while original.last() == Some(&0) {
            original.pop();
        }
        original.extend_from_slice(UNALIGNED_TERMINATOR);
        assert_ne!(original.len() % 16, 0);
        let save = Jsav::parse(&original).unwrap();
        assert_eq!(original, save.rebuild(&[]).unwrap());
        let edited = String::from_utf8(save.block(0x11).unwrap().to_vec())
            .unwrap()
            .replace("1.0", "2301.0");
        let output = save.rebuild(&[(0x11, edited.as_bytes())]).unwrap();
        assert_eq!(&output[output.len() - 9..], b"]\r\n}\0\0\0\0\0");
        let checked = Jsav::parse(&output).unwrap();
        assert_eq!(checked.block(0x11).unwrap(), edited.as_bytes());
        for excess in [b"\0garbage".as_slice(), &[0; 30], &[1, 0, 0, 0, 0]] {
            let mut invalid = original[..save.json_end].to_vec();
            invalid.extend_from_slice(excess);
            assert!(Jsav::parse(&invalid).is_err());
        }
    }

    #[test]
    fn restores_the_fixed_footer_after_an_edit_crosses_an_alignment_boundary() {
        let sample = sample();
        let original = Jsav::parse(&sample).unwrap();
        let block = std::str::from_utf8(original.block(0x11).unwrap()).unwrap();
        // Make an aligned, valid fixture with exactly five trailing NULs.
        let mut aligned = None;
        for width in 1..=16 {
            let changed = block.replace("1.0", &"1".repeat(width));
            let candidate = original.rebuild(&[(0x11, changed.as_bytes())]).unwrap();
            if candidate.len() - Jsav::parse(&candidate).unwrap().json_end == 5 {
                aligned = Some(candidate);
                break;
            }
        }
        let aligned = aligned.unwrap();
        let parsed = Jsav::parse(&aligned).unwrap();
        let one_more = std::str::from_utf8(parsed.block(0x22).unwrap())
            .unwrap()
            .replace("1.0", "11.0");
        let mut output = parsed.rebuild(&[(0x22, one_more.as_bytes())]).unwrap();
        assert_eq!(output.len() % 16, 0);
        let end = Jsav::parse(&output).unwrap().json_end;
        assert_eq!(output.len() - end, 4);
        let payload = output[..end].to_owned();
        Jsav::keep_fixed_terminator(&mut output).unwrap();
        assert_eq!(&output[..end], payload);
        assert_eq!(&output[end..], UNALIGNED_TERMINATOR);
        assert_eq!(
            Jsav::parse(&output).unwrap().block(0x22).unwrap(),
            one_more.as_bytes()
        );
    }

    #[test]
    fn refuses_incompatible_containers_and_invalid_replacements() {
        let v = sample();
        let s = Jsav::parse(&v).unwrap();
        assert!(s.rebuild(&[(0xff, b"{}")]).is_err());
        assert!(s.rebuild(&[(0x11, s.block(0x22).unwrap())]).is_err());
        assert!(s.rebuild(&[(0x11, b"{}"), (0x11, b"{}")]).is_err());
        for i in [0, 4, 16, 20, 24, 28, 32, 76, v.len() - 1] {
            let mut invalid = v.clone();
            invalid[i] ^= 1;
            assert!(Jsav::parse(&invalid).is_err(), "accepted damage at {i}");
        }
        let garbled = String::from_utf8(s.block(0x11).unwrap().to_vec())
            .unwrap()
            .replace("1.0", "Q");
        assert!(s.rebuild(&[(0x11, garbled.as_bytes())]).is_err());
    }
}
