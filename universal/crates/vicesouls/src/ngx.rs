//! The upscaler hook (step U2): NGX's `NVSDK_NGX_D3D12_EvaluateFeature`, in the NVIDIA driver's `_nvngx.dll`, is
//! detoured once the emulator has loaded it. Every DLSS evaluation of the emulator (direct NGX or Streamline's, both
//! end there) passes our way first: its parameter map names the game's picture ("Color") and depth ("Depth") at render
//! size, and the list the upscaling is recorded on; our boxes are recorded on that list just before.
//!
//! Nothing here is the emulator's: only NGX's public ABI (nvsdk_ngx.h, nvsdk_ngx_defs.h), which every larp-family
//! emulator calls the same way. Without NVIDIA's core loaded nothing is hooked and the game runs as it would.

use crate::log::line;
use std::ffi::{CStr, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12GraphicsCommandList, ID3D12Resource};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{Interface, PCSTR, w};

type Evaluate = unsafe extern "C" fn(*mut c_void, *const c_void, *mut Params, *const c_void) -> u32;
type Allocate = unsafe extern "C" fn(*mut *mut Params) -> u32;
type Destroy = unsafe extern "C" fn(*mut Params) -> u32;

/// `NVSDK_NGX_Parameter`: a C++ object, its virtual function table first.
#[repr(C)]
pub struct Params {
    vtable: *const usize,
}

/// Where the `Set`/`Get` overloads of `NVSDK_NGX_Parameter` are in its table (declared: Set u64, f32, f64, u32, i32,
/// D3D11, D3D12, void*, the same eight Get, Reset). MSVC puts the overloads of one name in reverse order; which one
/// the core has is tried on a fresh map ([`probe_layout`]), as Vodka's dlss.rs does.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    set_u32: usize,
    set_f32: usize,
    get_ptr: usize,
    get_d3d12: usize,
    get_u32: usize,
    get_f32: usize,
    pub name: &'static str,
}

pub const LAYOUTS: [Layout; 2] = [
    Layout { set_u32: 4, set_f32: 6, get_ptr: 8, get_d3d12: 9, get_u32: 12, get_f32: 14, name: "reverse" },
    Layout { set_u32: 3, set_f32: 1, get_ptr: 15, get_d3d12: 14, get_u32: 11, get_f32: 9, name: "declared" },
];

/// `NVSDK_NGX_SUCCEED`.
fn succeeded(r: u32) -> bool {
    r & 0xFFF0_0000 != 0xBAD0_0000
}

#[derive(Clone, Copy)]
pub struct Map {
    pub params: *mut Params,
    pub layout: Layout,
}

impl Map {
    fn slot(&self, index: usize) -> usize {
        // SAFETY: a live map; its table has 17 entries, every index here is below that.
        unsafe { (*self.params).vtable.add(index).read() }
    }

    /// A Get overload's value. Read through 8 bytes whatever T is: an overload of another width found where this one
    /// was expected (while the layout is probed) writes into our buffer, never past it.
    fn get<T: Copy>(&self, index: usize, name: &CStr) -> Option<T> {
        const { assert!(std::mem::size_of::<T>() <= 8) };
        let mut out = 0u64;
        // SAFETY: the table's Get overload at `index`, a terminated name, an out buffer of 8 bytes of ours.
        let f: unsafe extern "C" fn(*mut Params, *const u8, *mut u64) -> u32 = unsafe { std::mem::transmute(self.slot(index)) };
        let ok = succeeded(unsafe { f(self.params, name.as_ptr().cast(), &mut out) });
        // SAFETY: T is at most 8 bytes; its bytes are the first ones of the buffer (little-endian).
        ok.then(|| unsafe { std::mem::transmute_copy::<u64, T>(&out) })
    }

    fn set<T>(&self, index: usize, name: &CStr, value: T) {
        // SAFETY: as `get`.
        let f: unsafe extern "C" fn(*mut Params, *const u8, T) = unsafe { std::mem::transmute(self.slot(index)) };
        unsafe { f(self.params, name.as_ptr().cast(), value) };
    }

    pub fn u32(&self, name: &CStr) -> Option<u32> {
        self.get::<u32>(self.layout.get_u32, name)
    }

    pub fn f32(&self, name: &CStr) -> Option<f32> {
        self.get::<f32>(self.layout.get_f32, name)
    }

    /// A resource set with the D3D12 overload (or, failing that, as a plain pointer).
    pub fn resource(&self, name: &CStr) -> Option<*mut c_void> {
        self.get::<usize>(self.layout.get_d3d12, name)
            .or_else(|| self.get::<usize>(self.layout.get_ptr, name))
            .filter(|&p| p != 0)
            .map(|p| p as *mut c_void)
    }
}

/// The layout whose u32 and f32 overloads read back what they wrote, on a fresh map of the core's.
pub fn probe_layout(allocate: Allocate, destroy: Destroy) -> Option<Layout> {
    for layout in LAYOUTS {
        let mut params = std::ptr::null_mut();
        // SAFETY: the core's export; it writes the map's pointer.
        if !succeeded(unsafe { allocate(&mut params) }) || params.is_null() {
            return None;
        }
        let map = Map { params, layout };
        map.set::<u32>(layout.set_u32, c"vicesouls.probe.u32", 0x1234_5678);
        map.set::<f32>(layout.set_f32, c"vicesouls.probe.f32", 2.5);
        let whole = map.u32(c"vicesouls.probe.u32") == Some(0x1234_5678) && map.f32(c"vicesouls.probe.f32") == Some(2.5);
        // SAFETY: a map from `allocate`.
        unsafe { destroy(params) };
        if whole {
            return Some(layout);
        }
    }
    None
}

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ALLOCATE: AtomicUsize = AtomicUsize::new(0);
static DESTROY: AtomicUsize = AtomicUsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);
static TRIES: AtomicU32 = AtomicU32::new(0);
static LAYOUT: Mutex<Option<Option<Layout>>> = Mutex::new(None);
static OVERLAY: Mutex<Option<crate::render::Overlay>> = Mutex::new(None);
static OVERLAY_FAILED: AtomicBool = AtomicBool::new(false);
/// Evaluations seen, with a picture and depth, drawn into.
pub static SEEN: AtomicU64 = AtomicU64::new(0);
pub static WITH_PICTURE: AtomicU64 = AtomicU64::new(0);
pub static DRAWN: AtomicU64 = AtomicU64::new(0);
static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

/// Called from the tick: hooks NGX once its core is in the process. Cheap when done or not yet possible.
pub fn poll() {
    if INSTALLED.load(Ordering::Relaxed) || TRIES.load(Ordering::Relaxed) >= 20 {
        return;
    }
    // SAFETY: a module lookup by name; no reference taken.
    let Ok(module) = (unsafe { GetModuleHandleW(w!("_nvngx.dll")) }) else { return };
    let export = |name: &CStr| {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(module, PCSTR(name.as_ptr().cast())) }.map(|f| f as usize)
    };
    let (Some(evaluate), Some(allocate), Some(destroy)) = (
        export(c"NVSDK_NGX_D3D12_EvaluateFeature"),
        export(c"NVSDK_NGX_D3D12_AllocateParameters"),
        export(c"NVSDK_NGX_D3D12_DestroyParameters"),
    ) else {
        TRIES.store(20, Ordering::Relaxed);
        line("ngx: _nvngx.dll is loaded but lacks the D3D12 exports; not hooked");
        return;
    };
    ALLOCATE.store(allocate, Ordering::SeqCst);
    DESTROY.store(destroy, Ordering::SeqCst);
    let tries = TRIES.fetch_add(1, Ordering::Relaxed) + 1;
    // SAFETY: NGX's export, of the signature `Evaluate`; the detour has it too.
    match unsafe { crate::hook::install(evaluate, detour as Evaluate as usize, &ORIGINAL) } {
        Ok(at) => {
            INSTALLED.store(true, Ordering::SeqCst);
            line(&format!("ngx: NVSDK_NGX_D3D12_EvaluateFeature hooked at {at:#x} (try {tries})"));
        }
        Err(e) => line(&format!("ngx: hooking EvaluateFeature failed (try {tries}): {e}")),
    }
}

/// The once-a-second line of the probe.
pub fn status() -> String {
    let error = LAST_ERROR.lock().map(|e| e.clone()).unwrap_or_default();
    format!(
        "ngx: hooked {}, evaluations {}, with picture and depth {}, drawn {}{}",
        INSTALLED.load(Ordering::Relaxed),
        SEEN.load(Ordering::Relaxed),
        WITH_PICTURE.load(Ordering::Relaxed),
        DRAWN.load(Ordering::Relaxed),
        if error.is_empty() { String::new() } else { format!("; last error: {error}") }
    )
}

fn note_error(e: String) {
    if let Ok(mut last) = LAST_ERROR.lock() {
        if *last != e {
            line(&format!("ngx: {e}"));
            *last = e;
        }
    }
}

unsafe extern "C" fn detour(list: *mut c_void, handle: *const c_void, params: *mut Params, progress: *const c_void) -> u32 {
    SEEN.fetch_add(1, Ordering::Relaxed);
    if !list.is_null() && !params.is_null() {
        // A panic here never reaches the game: the evaluation goes on as if we were not there.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| before(list, params)));
    }
    // SAFETY: the trampoline `hook::install` stored before the patch: NGX's own function.
    let original: Evaluate = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::SeqCst)) };
    unsafe { original(list, handle, params, progress) }
}

fn before(list: *mut c_void, params: *mut Params) {
    let layout = {
        let mut l = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
        *l.get_or_insert_with(|| {
            // SAFETY: NGX's exports, of these signatures, stored before the hook went live.
            let (allocate, destroy): (Allocate, Destroy) =
                unsafe { (std::mem::transmute(ALLOCATE.load(Ordering::SeqCst)), std::mem::transmute(DESTROY.load(Ordering::SeqCst))) };
            let found = probe_layout(allocate, destroy);
            line(&format!("ngx: parameter maps' layout: {}", found.map_or("not found", |l| l.name)));
            found
        })
    };
    let Some(layout) = layout else { return };
    let map = Map { params, layout };
    // DLSS (and DLSS-RR) name the picture and the depth; frame generation's maps do not.
    let (Some(picture), Some(depth)) = (map.resource(c"Color"), map.resource(c"Depth")) else { return };
    WITH_PICTURE.fetch_add(1, Ordering::Relaxed);
    let motion = map.resource(c"MotionVectors");
    // SAFETY: NGX's caller's live list and resources, borrowed for the call.
    let (list, picture, depth) = unsafe {
        (
            ID3D12GraphicsCommandList::from_raw_borrowed(&list),
            ID3D12Resource::from_raw_borrowed(&picture),
            ID3D12Resource::from_raw_borrowed(&depth),
        )
    };
    let (Some(list), Some(picture), Some(depth)) = (list, picture, depth) else { return };
    // SAFETY: a live resource.
    let pd = unsafe { picture.GetDesc() };
    let size = match (map.u32(c"DLSS.Render.Subrect.Dimensions.Width"), map.u32(c"DLSS.Render.Subrect.Dimensions.Height")) {
        (Some(w), Some(h)) if w > 0 && h > 0 => [w, h],
        _ => [pd.Width as u32, pd.Height],
    };
    let jitter = [map.f32(c"Jitter.Offset.X").unwrap_or(0.0), map.f32(c"Jitter.Offset.Y").unwrap_or(0.0)];
    // GOJO SATORU (U3) when the mod menu's model is on.
    if crate::gojo::wanted() {
        // SAFETY: as above.
        let Some(motion) = motion else {
            note_error("the upscaler was given no motion vectors".into());
            return;
        };
        // SAFETY: as above.
        let Some(motion) = (unsafe { ID3D12Resource::from_raw_borrowed(&motion) }) else { return };
        let frame = crate::gojo::Frame { picture, depth, motion, size, jitter };
        match crate::gojo::draw(list, &frame) {
            Ok(n) if n > 0 => {
                DRAWN.fetch_add(1, Ordering::Relaxed);
            }
            Ok(_) => {}
            Err(e) => note_error(e),
        }
        return;
    }
    // U2's box: only when asked (VICESOULS_TEST_CUBE=1).
    if std::env::var("VICESOULS_TEST_CUBE").as_deref() != Ok("1") {
        return;
    }
    let Some(scene) = crate::scene::latest() else { return };
    if OVERLAY_FAILED.load(Ordering::Relaxed) {
        return;
    }
    let frame = crate::render::Frame {
        picture,
        depth,
        size,
        jitter,
        exposure: map.f32(c"DLSS.Pre.Exposure").filter(|e| *e > 0.0).unwrap_or(1.0),
    };
    let mut overlay = OVERLAY.lock().unwrap_or_else(|e| e.into_inner());
    if overlay.is_none() {
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: a live list; the out value is ours.
        let made = unsafe { list.GetDevice(&mut device) }
            .and_then(|()| device.ok_or_else(windows::core::Error::empty))
            .and_then(|d| crate::render::Overlay::new(&d));
        match made {
            Ok(o) => {
                line(&format!("ngx: renderer made; picture {}x{} format {}, render size {size:?}", pd.Width, pd.Height, pd.Format.0));
                *overlay = Some(o);
            }
            Err(e) => {
                OVERLAY_FAILED.store(true, Ordering::Relaxed);
                note_error(format!("the renderer could not be made: {e}"));
                return;
            }
        }
    }
    if let Some(o) = overlay.as_mut() {
        match o.draw(list, &frame, &scene) {
            Ok(n) if n > 0 => {
                DRAWN.fetch_add(1, Ordering::Relaxed);
            }
            Ok(_) => {}
            Err(e) => note_error(e),
        }
    }
}

#[cfg(test)]
#[allow(clippy::fn_to_numeric_cast, function_casts_as_integer)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A parameter map as NGX's core makes one: a table of 17 functions, then the values.
    #[repr(C)]
    struct Fake {
        vtable: *const usize,
        values: HashMap<String, u64>,
    }

    fn key(name: *const u8) -> String {
        unsafe { CStr::from_ptr(name.cast()) }.to_string_lossy().into_owned()
    }
    unsafe extern "C" fn set_u32(this: *mut Fake, name: *const u8, v: u32) {
        unsafe { (*this).values.insert(key(name), u64::from(v)) };
    }
    unsafe extern "C" fn set_f32(this: *mut Fake, name: *const u8, v: f32) {
        unsafe { (*this).values.insert(key(name), u64::from(v.to_bits())) };
    }
    unsafe extern "C" fn set_ptr(this: *mut Fake, name: *const u8, v: usize) {
        unsafe { (*this).values.insert(key(name), v as u64) };
    }
    unsafe extern "C" fn get_u32(this: *mut Fake, name: *const u8, out: *mut u32) -> u32 {
        match unsafe { (*this).values.get(&key(name)) } {
            Some(v) => {
                unsafe { *out = *v as u32 };
                1
            }
            None => 0xBAD0_0000,
        }
    }
    unsafe extern "C" fn get_ptr(this: *mut Fake, name: *const u8, out: *mut usize) -> u32 {
        match unsafe { (*this).values.get(&key(name)) } {
            Some(v) => {
                unsafe { *out = *v as usize };
                1
            }
            None => 0xBAD0_0000,
        }
    }

    /// The table of a core whose overloads are in `order` (the declared order of nvsdk_ngx_params.h, or reversed).
    fn table(reverse: bool) -> Vec<usize> {
        // Declared: u64, f32, f64, u32, i32, D3D11, D3D12, void*.
        let set: [usize; 8] = [set_ptr as usize, set_f32 as usize, set_ptr as usize, set_u32 as usize, set_u32 as usize, set_ptr as usize, set_ptr as usize, set_ptr as usize];
        let get: [usize; 8] = [get_ptr as usize, get_u32 as usize, get_ptr as usize, get_u32 as usize, get_u32 as usize, get_ptr as usize, get_ptr as usize, get_ptr as usize];
        let (mut set, mut get) = (set.to_vec(), get.to_vec());
        if reverse {
            set.reverse();
            get.reverse();
        }
        let mut t = set;
        t.extend(get);
        t.push(get_ptr as usize);
        t
    }

    static TABLE_REVERSE: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
    static TABLE_DECLARED: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
    static REVERSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

    unsafe extern "C" fn allocate(out: *mut *mut Params) -> u32 {
        let t = if REVERSE.load(Ordering::SeqCst) { TABLE_REVERSE.get_or_init(|| table(true)) } else { TABLE_DECLARED.get_or_init(|| table(false)) };
        let fake = Box::new(Fake { vtable: t.as_ptr(), values: HashMap::new() });
        unsafe { *out = Box::into_raw(fake).cast() };
        1
    }
    unsafe extern "C" fn destroy(p: *mut Params) -> u32 {
        drop(unsafe { Box::from_raw(p.cast::<Fake>()) });
        1
    }

    #[test]
    fn the_layout_is_found_and_the_picture_and_floats_are_read_through_it() {
        for (reverse, name) in [(true, "reverse"), (false, "declared")] {
            REVERSE.store(reverse, Ordering::SeqCst);
            let layout = probe_layout(allocate, destroy).expect("a layout");
            assert_eq!(layout.name, name);
            let mut p = std::ptr::null_mut();
            unsafe { allocate(&mut p) };
            let map = Map { params: p, layout };
            // What the emulator sets before evaluating: the picture (D3D12 overload) and the jitter.
            let d3d12 = if reverse { 1 } else { 6 };
            map.set::<usize>(d3d12, c"Color", 0xC010_0000);
            map.set::<f32>(layout.set_f32, c"Jitter.Offset.X", -0.25);
            map.set::<u32>(layout.set_u32, c"DLSS.Render.Subrect.Dimensions.Width", 1484);
            assert_eq!(map.resource(c"Color"), Some(0xC010_0000 as *mut c_void));
            assert_eq!(map.resource(c"MotionVectors"), None);
            assert_eq!(map.f32(c"Jitter.Offset.X"), Some(-0.25));
            assert_eq!(map.u32(c"DLSS.Render.Subrect.Dimensions.Width"), Some(1484));
            unsafe { destroy(p) };
        }
    }
}
