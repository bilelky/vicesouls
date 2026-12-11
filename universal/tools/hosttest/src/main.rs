//! Offline check of the plugin: `cargo run -p hosttest -- target\release\vicesouls.dll`. A fake VISE host (ABI 1.1)
//! loads it, runs its init, then calls its tick 130 times over 1.3 s; natives answer fixed values (a ped handle, a
//! position, a camera). Prints what the plugin logged through the host and fails if init or a tick went wrong.

use core::ffi::c_void;
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy)]
struct StrView { data: *const u8, len: usize }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Handle { id: u32, generation: u32 }
type TickFn = unsafe extern "C" fn(*mut c_void, f64);
#[repr(C)]
struct NativeCtx { size: u32, arg_count: u32, return_count: u32, flags: u32, args: [u64; 32], returns: [u64; 4] }
#[repr(C)]
struct HostApi {
    size: u32, abi_major: u16, abi_minor: u16, ctx: *mut c_void,
    log: unsafe extern "C" fn(*mut c_void, i32, StrView),
    register_tick: unsafe extern "C" fn(*mut c_void, TickFn, *mut c_void, *mut Handle) -> i32,
    unregister_tick: unsafe extern "C" fn(*mut c_void, Handle) -> i32,
    query_capability: unsafe extern "C" fn(*mut c_void, StrView, *mut i32) -> i32,
    register_ui: unsafe extern "C" fn(*mut c_void, StrView, unsafe extern "C" fn(*mut c_void), *mut c_void, *mut Handle) -> i32,
    unregister_ui: unsafe extern "C" fn(*mut c_void, Handle) -> i32,
    invoke_native: unsafe extern "C" fn(*mut c_void, u64, *mut NativeCtx) -> i32,
    invoke_interface: unsafe extern "C" fn(*mut c_void, u32, u32, *mut NativeCtx) -> i32,
    resolve_native_name: unsafe extern "C" fn(*mut c_void, StrView, *mut u64) -> i32,
}
#[repr(C)]
struct PluginInfo { size: u32, abi_major: u16, abi_minor: u16, name: StrView, version: StrView, author: StrView }

static TICK: Mutex<Option<(usize, usize)>> = Mutex::new(None);
static CALLS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn text(v: StrView) -> String {
    // SAFETY: the plugin passes a view valid for the call.
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(v.data, v.len) }).into_owned()
}
unsafe extern "C" fn log(_: *mut c_void, level: i32, m: StrView) { println!("[plugin {level}] {}", text(m)); }
unsafe extern "C" fn register_tick(_: *mut c_void, f: TickFn, user: *mut c_void, out: *mut Handle) -> i32 {
    *TICK.lock().unwrap() = Some((f as usize, user as usize));
    // SAFETY: the plugin's out pointer.
    unsafe { *out = Handle { id: 1, generation: 1 } };
    0
}
unsafe extern "C" fn unregister_tick(_: *mut c_void, _: Handle) -> i32 { 0 }
unsafe extern "C" fn query_capability(_: *mut c_void, _: StrView, out: *mut i32) -> i32 { unsafe { *out = 0 }; 0 }
unsafe extern "C" fn register_ui(_: *mut c_void, _: StrView, _: unsafe extern "C" fn(*mut c_void), _: *mut c_void, _: *mut Handle) -> i32 { 3 }
unsafe extern "C" fn unregister_ui(_: *mut c_void, _: Handle) -> i32 { 0 }
unsafe extern "C" fn invoke_native(_: *mut c_void, hash: u64, c: *mut NativeCtx) -> i32 {
    // SAFETY: the plugin's call context.
    let c = unsafe { &mut *c };
    assert_eq!(c.size as usize, std::mem::size_of::<NativeCtx>(), "call context size");
    CALLS.lock().unwrap().push(hash);
    let v = |x: f32, y: f32, z: f32| [u64::from(x.to_bits()) | u64::from(y.to_bits()) << 32, u64::from(z.to_bits()), 0, 0];
    c.returns = match hash {
        0x6471_F11F_F69D_8A77 => [0x1234, 0x5678, 0, 0],
        0x6C66_0BB2_5792_A0F9 => v(100.0, 200.0, 30.0),
        0xBF17_94B1_E83F_8039 => v(100.0, 200.0, 31.5),
        0x13D4_BE90_ACAD_1FDA => v(98.0, 196.0, 32.0),
        0x7A22_D935_9FD9_7A42 => v(-5.0, 0.0, 30.0),
        _ => [u64::from(70.0f32.to_bits()), 0, 0, 0],
    };
    c.return_count = 2;
    0
}
unsafe extern "C" fn invoke_interface(_: *mut c_void, _: u32, _: u32, _: *mut NativeCtx) -> i32 { 3 }
unsafe extern "C" fn resolve_native_name(_: *mut c_void, _: StrView, _: *mut u64) -> i32 { 6 }

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: hosttest <vicesouls.dll>");
    let w: Vec<u16> = path.encode_utf16().chain([0]).collect();
    // SAFETY: our own plugin, loaded to be checked.
    let m = unsafe { LoadLibraryW(w.as_ptr()) };
    assert!(!m.is_null(), "LoadLibrary failed");
    // SAFETY: a NUL-terminated export name.
    let init = unsafe { GetProcAddress(m, c"vise_plugin_init".as_ptr().cast()) };
    let shutdown = unsafe { GetProcAddress(m, c"vise_plugin_shutdown".as_ptr().cast()) };
    assert!(!init.is_null(), "vise_plugin_init is not exported");
    assert!(!shutdown.is_null(), "vise_plugin_shutdown is not exported");
    let host = HostApi {
        size: std::mem::size_of::<HostApi>() as u32, abi_major: 1, abi_minor: 1, ctx: 0x1 as *mut c_void,
        log, register_tick, unregister_tick, query_capability, register_ui, unregister_ui, invoke_native, invoke_interface, resolve_native_name,
    };
    let mut info = PluginInfo { size: 0, abi_major: 0, abi_minor: 0, name: StrView { data: [0u8].as_ptr(), len: 0 }, version: StrView { data: [0u8].as_ptr(), len: 0 }, author: StrView { data: [0u8].as_ptr(), len: 0 } };
    // SAFETY: the plugin's entry point as VISE calls it.
    let init: unsafe extern "C" fn(*const HostApi, *mut PluginInfo) -> i32 = unsafe { std::mem::transmute(init) };
    let status = unsafe { init(&host, &mut info) };
    println!("init: status {status}, name {}, version {}, info size {}", text(info.name), text(info.version), info.size);
    assert_eq!(status, 0);
    let (f, user) = TICK.lock().unwrap().expect("no tick registered");
    // SAFETY: the plugin's tick as registered.
    let f: TickFn = unsafe { std::mem::transmute(f) };
    for _ in 0..130 {
        unsafe { f(user as *mut c_void, 0.01) };
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let calls = CALLS.lock().unwrap().len();
    println!("natives called: {calls}");
    assert!(calls >= 7, "the probe called too few natives");
    let shutdown: unsafe extern "C" fn(*const HostApi) = unsafe { std::mem::transmute(shutdown) };
    unsafe { shutdown(&host) };
    println!("OK");
}
