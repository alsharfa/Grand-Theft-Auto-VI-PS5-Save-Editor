//! Adapter for the named, checksum-pinned v0.16.5 Level::edit call. The editor
//! allocator owns the returned string or byte vector, exactly as before.
use focus_repair::{apply_workout, Character, Workout};
use std::{panic::{catch_unwind, AssertUnwindSafe}, ptr, slice};

const ORIGINAL_LEVEL_EDIT: usize = 0x5dbef0;
const ALLOC: usize = 0x32ec80;
const JASON_CARDIO: usize = 0xc63168;
const LUCIA_CARDIO: usize = 0xc631c8;
const JASON_FOCUS: usize = 0xc63188;
const LUCIA_FOCUS: usize = 0xc631e8;
const MAX_JSAV: usize = 64 * 1024 * 1024;

#[repr(C)]
pub struct NativeResult {
    tag: usize,
    capacity: usize,
    data: *mut u8,
    length: usize,
}
type Original = unsafe extern "win64" fn(*mut NativeResult,usize,*const u8,usize,*const u8,usize,u8);
type Allocate = unsafe extern "win64" fn(usize,usize)->*mut u8;

#[cfg(windows)]
#[link(name="kernel32")]
extern "system" { fn GetModuleHandleW(name:*const u16)->*mut std::ffi::c_void; }
#[cfg(windows)]
fn image_base()->usize { unsafe {GetModuleHandleW(ptr::null()) as usize} }
#[cfg(not(windows))]
fn image_base()->usize { 0x140000000 } // Fixed mapping in the targeted Linux QA adapter.

unsafe fn finish(result:*mut NativeResult, base:usize, tag:usize, bytes:&[u8]) {
    let allocate:Allocate=std::mem::transmute(base+ALLOC);
    let p=allocate(bytes.len().max(1), 1);
    if p.is_null() { std::process::abort(); }
    ptr::copy_nonoverlapping(bytes.as_ptr(),p,bytes.len());
    result.write(NativeResult{tag,capacity:bytes.len().max(1),data:p,length:bytes.len()});
}

/// # Safety
/// Callable only from the supported PE's verified Level::edit dispatch point.
#[no_mangle]
pub unsafe extern "win64" fn gta6_focus_level_edit(result:*mut NativeResult,spec:usize,input:*const u8,len:usize,
        target:*const u8,target_len:usize,experimental:u8) {
    let base=image_base();
    if base==0 || result.is_null() {std::process::abort();}
    let (who,workout)=match spec.checked_sub(base) {
        Some(JASON_FOCUS)=>(Character::Jason, Workout::Focus),
        Some(JASON_CARDIO)=>(Character::Jason, Workout::Cardio),
        Some(LUCIA_FOCUS)=>(Character::Lucia, Workout::Focus),
        Some(LUCIA_CARDIO)=>(Character::Lucia, Workout::Cardio),
        _=>{
            let original:Original=std::mem::transmute(base+ORIGINAL_LEVEL_EDIT);
            original(result,spec,input,len,target,target_len,experimental);
            return;
        }
    };
    if input.is_null() || target.is_null() || target_len!=1 || len>MAX_JSAV || experimental!=0 {
        finish(result,base,1,b"Choose a workout level from 1 to 4 on a supported decoded story slot.");
        return;
    }
    let requested=*target;
    if !(b'1'..=b'4').contains(&requested) {
        finish(result,base,1,b"Choose a workout level from 1 to 4."); return;
    }
    match catch_unwind(AssertUnwindSafe(||apply_workout(slice::from_raw_parts(input,len),who,workout,requested-b'0'))) {
        Ok(Ok(bytes))=>finish(result,base,0,&bytes),
        Ok(Err(message))=>finish(result,base,1,message.as_bytes()),
        Err(_)=>finish(result,base,1,b"Workout records could not be validated in this story slot."),
    }
}

#[repr(C)]
pub struct NativeString {
    capacity:usize,
    text:*const u8,
    length:usize,
}
impl NativeString {
    unsafe fn is(&self, expected:&[u8])->bool {
        self.length==expected.len() && !self.text.is_null() &&
            slice::from_raw_parts(self.text,self.length)==expected
    }
}
#[repr(C)]
pub struct Change {
    scope: NativeString,
    category: NativeString,
    key: NativeString,
    value: NativeString,
    experimental:u64,
}

/// # Safety
/// Scoped to the version-pinned equality comparison in archive::edit_bytes,
/// after Change::validate_for. The reviewed call site supplies its own Change
/// reference in the fourth Windows x64 argument register. This preserves the
/// value equality fast path for every ordinary edit. Explicit Focus and Cardio requests
/// proceed so the record-level writer can check the rest of its progression.
#[no_mangle]
pub unsafe extern "win64" fn gta6_focus_compare_request(current:*const u8,wanted:*const u8,len:usize,request:*const Change)->i32 {
    let change=&*request;
    if change.category.is(b"skills") &&
        (change.key.is(b"jason-focus-level") || change.key.is(b"lucia-focus-level") ||
         change.key.is(b"jason-cardio-level") || change.key.is(b"lucia-cardio-level")) { return 1; }
    if len==0 { return 0; }
    if slice::from_raw_parts(current,len)==slice::from_raw_parts(wanted,len) {0} else {1}
}
