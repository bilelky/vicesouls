//! VISE's public C ABI 1.1 (`sdk/include/vise.h` of letilav0/VISE, MIT), the part vicesouls uses: the host table,
//! the plugin info, the native call context. Layouts as the header's; checked by the size asserts below.

use core::ffi::c_void;

pub const ABI_MAJOR: u16 = 1;
pub const ABI_MINOR: u16 = 1;
pub const NATIVE_MAX_ARGS: usize = 32;
pub const NATIVE_MAX_RETURNS: usize = 4;

pub type Status = i32;
pub const OK: Status = 0;
pub const ERR_ABI_MISMATCH: Status = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StrView {
    pub data: *const u8,
    pub len: usize,
}

impl StrView {
    pub const fn of(s: &'static str) -> Self {
        Self { data: s.as_ptr(), len: s.len() }
    }
    pub fn borrowed(s: &str) -> Self {
        Self { data: s.as_ptr(), len: s.len() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Handle {
    pub id: u32,
    pub generation: u32,
}

pub const LOG_INFO: i32 = 2;

pub type TickFn = unsafe extern "C" fn(user: *mut c_void, dt_seconds: f64);
pub type UiFn = unsafe extern "C" fn(user: *mut c_void);

#[repr(C)]
pub struct NativeCtx {
    pub size: u32,
    pub arg_count: u32,
    pub return_count: u32,
    pub flags: u32,
    pub args: [u64; NATIVE_MAX_ARGS],
    pub returns: [u64; NATIVE_MAX_RETURNS],
}

#[repr(C)]
pub struct HostApi {
    pub size: u32,
    pub abi_major: u16,
    pub abi_minor: u16,
    pub ctx: *mut c_void,
    pub log: unsafe extern "C" fn(ctx: *mut c_void, level: i32, message: StrView),
    pub register_tick: unsafe extern "C" fn(ctx: *mut c_void, f: TickFn, user: *mut c_void, out: *mut Handle) -> Status,
    pub unregister_tick: unsafe extern "C" fn(ctx: *mut c_void, h: Handle) -> Status,
    pub query_capability: unsafe extern "C" fn(ctx: *mut c_void, name: StrView, out_present: *mut i32) -> Status,
    pub register_ui: unsafe extern "C" fn(ctx: *mut c_void, tab: StrView, f: UiFn, user: *mut c_void, out: *mut Handle) -> Status,
    pub unregister_ui: unsafe extern "C" fn(ctx: *mut c_void, h: Handle) -> Status,
    pub invoke_native: unsafe extern "C" fn(ctx: *mut c_void, hash: u64, call: *mut NativeCtx) -> Status,
    pub invoke_interface: unsafe extern "C" fn(ctx: *mut c_void, type_id: u32, slot: u32, call: *mut NativeCtx) -> Status,
    pub resolve_native_name: unsafe extern "C" fn(ctx: *mut c_void, name: StrView, out_hash: *mut u64) -> Status,
}

#[repr(C)]
pub struct PluginInfo {
    pub size: u32,
    pub abi_major: u16,
    pub abi_minor: u16,
    pub name: StrView,
    pub version: StrView,
    pub author: StrView,
}

const _: () = assert!(core::mem::size_of::<NativeCtx>() == 16 + 8 * (NATIVE_MAX_ARGS + NATIVE_MAX_RETURNS));
const _: () = assert!(core::mem::size_of::<HostApi>() == 8 + 8 + 9 * 8);
const _: () = assert!(core::mem::size_of::<PluginInfo>() == 8 + 3 * 16);

/// Whether `host` can serve a plugin built against ABI 1.1 (the header's `vise_host_compatible`).
pub fn compatible(host: &HostApi) -> bool {
    host.size as usize >= core::mem::size_of::<HostApi>() && host.abi_major == ABI_MAJOR && host.abi_minor >= ABI_MINOR
}
