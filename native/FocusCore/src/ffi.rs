//! Windows x64 and Linux C interface. All buffers are owned by the caller.
use super::{apply, inspect, Character};
use std::{panic::catch_unwind, ptr, slice};

fn who(owner: u32) -> Option<Character> {
    match owner {
        0 => Some(Character::Jason),
        1 => Some(Character::Lucia),
        _ => None,
    }
}
fn valid_input(ptr: *const u8, len: usize) -> bool {
    !ptr.is_null() && (16..=64 * 1024 * 1024).contains(&len)
}

/// Returns the resulting byte count. A null destination is a size query.
/// Returns -1 for unsupported input/owner/level, -2 for too little output space and -3 for an internal panic.
///
/// # Safety
/// The caller supplies readable input of exactly `len` bytes for this call. A non-null
/// destination must refer to a writable region at least `out_cap` bytes long.
#[no_mangle]
pub unsafe extern "C" fn focus_compute(
    input: *const u8,
    len: usize,
    owner: u32,
    display_level: u32,
    out: *mut u8,
    out_cap: usize,
) -> isize {
    if !valid_input(input, len) || !(1..=4).contains(&display_level) {
        return -1;
    }
    let Some(character) = who(owner) else {
        return -1;
    };
    catch_unwind(|| {
        let bytes = unsafe { slice::from_raw_parts(input, len) };
        let Ok(result) = apply(bytes, character, display_level as u8) else {
            return -1;
        };
        if !out.is_null() {
            if out_cap < result.len() {
                return -2;
            }
            unsafe {
                ptr::copy_nonoverlapping(result.as_ptr(), out, result.len());
            }
        }
        result.len() as isize
    })
    .unwrap_or(-3)
}

/// Returns 0 for consistent Focus progression, 1 when repairable, -1 for unknown inputs or -3 on internal panic.
///
/// # Safety
/// The caller supplies readable input of exactly `len` bytes for this call.
#[no_mangle]
pub unsafe extern "C" fn focus_status(input: *const u8, len: usize, owner: u32) -> i32 {
    if !valid_input(input, len) {
        return -1;
    }
    let Some(character) = who(owner) else {
        return -1;
    };
    catch_unwind(|| {
        let bytes = unsafe { slice::from_raw_parts(input, len) };
        inspect(bytes, character)
            .map(|s| i32::from(!s.consistent()))
            .unwrap_or(-1)
    })
    .unwrap_or(-3)
}
