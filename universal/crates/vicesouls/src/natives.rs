//! Natives through VISE (`invoke_native` on the script thread), and the few Windows calls the probe needs.

use crate::vise;

pub mod hash {
    pub const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
    pub const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
    pub const GET_PED_BONE_COORDS: u64 = 0xBF17_94B1_E83F_8039;
    pub const GET_FINAL_RENDERED_CAM_COORD: u64 = 0x13D4_BE90_ACAD_1FDA;
    pub const GET_FINAL_RENDERED_CAM_ROT: u64 = 0x7A22_D935_9FD9_7A42;
    pub const GET_FINAL_RENDERED_CAM_FOV: u64 = 0xE1AF_7095_FB50_8868;
    pub const GET_GAME_TIMER: u64 = 0x582C_0998_B098_1713;
    pub const GET_FINAL_RENDERED_CAM_NEAR_CLIP: u64 = 0x5C1A_A3DF_0CD6_0C71;
    pub const GET_FINAL_RENDERED_CAM_FAR_CLIP: u64 = 0x8F2A_F590_9D14_2522;
}

/// Calls the native `hash` with `args` (8-byte slots: handles and vectors take two) on the script thread; its return
/// slots, or the VISE status that refused it.
pub fn call(hash: u64, args: &[u64]) -> Result<[u64; 4], i32> {
    let host = crate::host().ok_or(-1)?;
    if args.len() > vise::NATIVE_MAX_ARGS {
        return Err(-2);
    }
    let mut c = vise::NativeCtx {
        size: core::mem::size_of::<vise::NativeCtx>() as u32,
        arg_count: args.len() as u32,
        return_count: 0,
        flags: 0,
        args: [0; vise::NATIVE_MAX_ARGS],
        returns: [0; vise::NATIVE_MAX_RETURNS],
    };
    c.args[..args.len()].copy_from_slice(args);
    // SAFETY: the host's function and context, a call context of ours of the size it declares.
    let status = unsafe { (host.invoke_native)(host.ctx, hash, &mut c) };
    if status == vise::OK { Ok(c.returns) } else { Err(status) }
}

/// Two floats in one slot, as the game's script stack holds a vector's x and y.
pub fn pack(a: f32, b: f32) -> u64 {
    u64::from(a.to_bits()) | u64::from(b.to_bits()) << 32
}

/// A vector from its two return slots.
pub fn vector(r: [u64; 4]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut core::ffi::c_void;
    fn GetModuleHandleExW(flags: u32, name: *const u16, out: *mut *mut core::ffi::c_void) -> i32;
    fn GetModuleFileNameW(module: *mut core::ffi::c_void, buf: *mut u16, len: u32) -> u32;
    fn GetCurrentThreadId() -> u32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn file_of(module: *mut core::ffi::c_void) -> Option<std::path::PathBuf> {
    let mut buf = vec![0u16; 1024];
    // SAFETY: a module handle (or null: the exe) and a buffer of ours of the length given.
    let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n]).into())
}

/// The full path of a DLL loaded in the process, None when it is not loaded.
pub fn loaded(name: &str) -> Option<std::path::PathBuf> {
    let w = wide(name);
    // SAFETY: a NUL-terminated name of ours; the handle is not kept.
    let m = unsafe { GetModuleHandleW(w.as_ptr()) };
    if m.is_null() { None } else { file_of(m) }
}

/// The process's exe.
pub fn exe_path() -> Option<std::path::PathBuf> {
    file_of(core::ptr::null_mut())
}

/// This plugin's own file.
pub fn own_module_path() -> Option<std::path::PathBuf> {
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;
    let mut m = core::ptr::null_mut();
    // SAFETY: the address of a function of this module, read as a module address (the flags), no reference taken.
    let ok = unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, own_module_path as *const () as *const u16, &mut m) };
    if ok == 0 { None } else { file_of(m) }
}

pub fn thread_id() -> u32 {
    // SAFETY: no arguments.
    unsafe { GetCurrentThreadId() }
}
