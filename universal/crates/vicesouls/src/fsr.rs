//! GOJO SATORU drawn into the scene when AMD's FSR upscales the picture, as `ngx.rs` does for DLSS.
//!
//! The emulator answers the game's FidelityFX upscaler with DLSS or with AMD's FSR. For FSR it loads AMD's
//! `amd_fidelityfx_loader_dx12.dll` (from `LARP_FSR_PATH`) and calls its `ffxDispatch` with the game's own
//! upscale description (`ffxDispatchDescUpscale`, FidelityFX's public API), the console's names replaced by the host's:
//! the host command list and the host textures. `ffxDispatch` is detoured here: on an upscale description the model is
//! drawn into the colour (with its motion vectors, under the game's depth) on that list, then AMD's own call runs.
//!
//! The textures are the same the DLSS path names, in the same layouts (both answer the same game barriers; the colour,
//! depth and motion vectors are read, which leaves the host textures in GENERIC_READ), so [`crate::gojo::draw`] serves
//! both. The jitter is the description's, the same values the emulator passes to DLSS.

use std::ffi::{CStr, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use windows::Win32::Graphics::Direct3D12::{ID3D12GraphicsCommandList, ID3D12Resource};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{Interface, PCSTR, w};

use crate::log::line;

type Dispatch = unsafe extern "C" fn(*mut *mut c_void, *const Header) -> u32;

/// `ffxApiHeader`.
#[repr(C)]
pub struct Header {
    pub kind: u64,
    pub next: *mut Header,
}

/// `FFX_API_DISPATCH_DESC_TYPE_UPSCALE`.
const DISPATCH_UPSCALE: u64 = 0x0001_0001;

/// `FfxApiResource`: the resource first, then its description (8 x u32) and state.
#[repr(C)]
#[derive(Clone, Copy)]
struct Resource {
    resource: *mut c_void,
    description: [u32; 8],
    state: u32,
}

/// `ffxDispatchDescUpscale`, up to the sizes this needs.
#[repr(C)]
struct DispatchUpscale {
    header: Header,
    command_list: *mut c_void,
    /// Colour, depth, motion vectors, exposure, reactive, transparency and composition, output.
    resources: [Resource; 7],
    jitter: [f32; 2],
    vectors_scale: [f32; 2],
    render: [u32; 2],
    upscale: [u32; 2],
}

const _: () = {
    assert!(std::mem::size_of::<Resource>() == 0x30);
    assert!(std::mem::offset_of!(DispatchUpscale, resources) == 0x18);
    assert!(std::mem::offset_of!(DispatchUpscale, jitter) == 0x168);
    assert!(std::mem::offset_of!(DispatchUpscale, render) == 0x178);
};

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);
static TRIES: AtomicU32 = AtomicU32::new(0);
/// Dispatches seen, of them upscales, drawn into.
static SEEN: AtomicU64 = AtomicU64::new(0);
static UPSCALES: AtomicU64 = AtomicU64::new(0);
static DRAWN: AtomicU64 = AtomicU64::new(0);
static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

/// Called from the tick: hooks `ffxDispatch` once the emulator loaded AMD's FidelityFX loader (only when it upscales
/// with FSR). Cheap when done or not there.
pub fn poll() {
    if INSTALLED.load(Ordering::Relaxed) || TRIES.load(Ordering::Relaxed) >= 20 {
        return;
    }
    // SAFETY: a plain lookup of a module already loaded.
    let Ok(module) = (unsafe { GetModuleHandleW(w!("amd_fidelityfx_loader_dx12.dll")) }) else { return };
    let export = |name: &CStr| {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(module, PCSTR(name.as_ptr().cast())) }.map(|f| f as usize)
    };
    let tries = TRIES.fetch_add(1, Ordering::Relaxed) + 1;
    let Some(dispatch) = export(c"ffxDispatch") else {
        line(&format!("fsr: the FidelityFX loader has no ffxDispatch (try {tries})"));
        return;
    };
    // SAFETY: the loader's exported function, of this signature (`ffx_api.h`); the detour has the same.
    match unsafe { install(dispatch) } {
        Ok(at) => line(&format!("fsr: ffxDispatch hooked at {at:#x} (try {tries})")),
        Err(e) => line(&format!("fsr: ffxDispatch not hooked (try {tries}): {e}")),
    }
}

/// # Safety
/// `target`: a function of the `Dispatch` signature.
unsafe fn install(target: usize) -> Result<usize, String> {
    // SAFETY: as the caller says.
    let at = unsafe { crate::hook::install(target, detour as Dispatch as usize, &ORIGINAL) }?;
    INSTALLED.store(true, Ordering::SeqCst);
    Ok(at)
}

pub fn status() -> String {
    let error = LAST_ERROR.lock().map(|e| e.clone()).unwrap_or_default();
    format!(
        "fsr: hooked {}, dispatches {}, upscales {}, drawn {}{}",
        INSTALLED.load(Ordering::Relaxed),
        SEEN.load(Ordering::Relaxed),
        UPSCALES.load(Ordering::Relaxed),
        DRAWN.load(Ordering::Relaxed),
        if error.is_empty() { String::new() } else { format!(", last error: {error}") }
    )
}

fn note_error(e: String) {
    let mut last = LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner());
    if *last != e {
        line(&format!("fsr: {e}"));
        *last = e;
    }
}

unsafe extern "C" fn detour(context: *mut *mut c_void, desc: *const Header) -> u32 {
    SEEN.fetch_add(1, Ordering::Relaxed);
    if !desc.is_null() {
        // A panic here never reaches the game: the dispatch goes on as if we were not there.
        let _ = std::panic::catch_unwind(|| before(desc));
    }
    // SAFETY: the trampoline `hook::install` stored before the patch: AMD's own function.
    let original: Dispatch = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::SeqCst)) };
    unsafe { original(context, desc) }
}

/// What one upscale description gives the drawing, read from it (None for another description, or one without a list,
/// colour, depth or motion vectors).
struct Upscale {
    list: *mut c_void,
    picture: *mut c_void,
    depth: *mut c_void,
    motion: *mut c_void,
    size: [u32; 2],
    jitter: [f32; 2],
}

/// # Safety
/// `desc`: a live FidelityFX description header.
unsafe fn read(desc: *const Header) -> Option<Upscale> {
    // SAFETY: as the caller says; the kind is read before the rest.
    if unsafe { (*desc).kind } != DISPATCH_UPSCALE {
        return None;
    }
    // SAFETY: an upscale description, of this layout (`ffx_upscale.h`).
    let d = unsafe { &*desc.cast::<DispatchUpscale>() };
    let [picture, depth, motion] = [0, 1, 2].map(|i| d.resources[i].resource);
    if d.command_list.is_null() || picture.is_null() || depth.is_null() || motion.is_null() {
        return None;
    }
    Some(Upscale { list: d.command_list, picture, depth, motion, size: d.render, jitter: d.jitter })
}

fn before(desc: *const Header) {
    // SAFETY: the emulator's live description, borrowed for the call.
    let Some(u) = (unsafe { read(desc) }) else { return };
    UPSCALES.fetch_add(1, Ordering::Relaxed);
    if !crate::gojo::wanted() {
        return;
    }
    // SAFETY: the emulator's live host list and textures, borrowed for the call.
    let (list, picture, depth, motion) = unsafe {
        (
            ID3D12GraphicsCommandList::from_raw_borrowed(&u.list),
            ID3D12Resource::from_raw_borrowed(&u.picture),
            ID3D12Resource::from_raw_borrowed(&u.depth),
            ID3D12Resource::from_raw_borrowed(&u.motion),
        )
    };
    let (Some(list), Some(picture), Some(depth), Some(motion)) = (list, picture, depth, motion) else { return };
    let size = if u.size[0] > 0 && u.size[1] > 0 {
        u.size
    } else {
        // SAFETY: a live resource.
        let d = unsafe { picture.GetDesc() };
        [d.Width as u32, d.Height]
    };
    let frame = crate::gojo::Frame { picture, depth, motion, size, jitter: u.jitter };
    match crate::gojo::draw(list, &frame) {
        Ok(n) if n > 0 => {
            DRAWN.fetch_add(1, Ordering::Relaxed);
        }
        Ok(_) => {}
        Err(e) => note_error(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upscale(list: usize, resources: [usize; 3]) -> DispatchUpscale {
        let none = Resource { resource: std::ptr::null_mut(), description: [0; 8], state: 0 };
        let mut r = [none; 7];
        for (i, p) in resources.into_iter().enumerate() {
            r[i].resource = p as *mut c_void;
            r[i].state = 1 << 2;
        }
        DispatchUpscale {
            header: Header { kind: DISPATCH_UPSCALE, next: std::ptr::null_mut() },
            command_list: list as *mut c_void,
            resources: r,
            jitter: [0.25, -0.5],
            vectors_scale: [1.0, 1.0],
            render: [1280, 720],
            upscale: [2560, 1440],
        }
    }

    /// The fields the drawing takes, read where FidelityFX puts them; another description, or one missing an input,
    /// gives nothing.
    #[test]
    fn an_upscale_description_gives_its_list_inputs_size_and_jitter() {
        let d = upscale(0x10, [0x20, 0x30, 0x40]);
        // SAFETY: a description of ours.
        let u = unsafe { read(&d.header) }.expect("an upscale");
        assert_eq!((u.list as usize, u.picture as usize, u.depth as usize, u.motion as usize), (0x10, 0x20, 0x30, 0x40));
        assert_eq!((u.size, u.jitter), ([1280, 720], [0.25, -0.5]));
        let no_motion = upscale(0x10, [0x20, 0x30, 0]);
        assert!(unsafe { read(&no_motion.header) }.is_none());
        let mut other = upscale(0x10, [0x20, 0x30, 0x40]);
        other.header.kind = 0x0002_0003; // frame generation's dispatch
        assert!(unsafe { read(&other.header) }.is_none());
    }

    /// An upscale description as the emulator hands it to AMD's loader, with a picture, depth and motion vectors of the
    /// card in the layouts they have there (GENERIC_READ): GOJO SATORU is drawn into the picture and its motion vectors
    /// on the description's list, as the DLSS path does.
    #[test]
    fn gojo_is_drawn_into_the_picture_an_fsr_upscale_names() {
        let Some(model) = crate::testgpu::models_on() else {
            eprintln!("VICESOULS_TEST_MODEL not set: skipped");
            return;
        };
        let Some(gpu) = crate::testgpu::Gpu::new() else {
            eprintln!("enhanced barriers not supported: skipped");
            return;
        };
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        let _one = crate::testgpu::UPSCALER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        crate::gojo::compile_now();
        let n = 128u32;
        let picture = gpu.texture(n, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let motion = gpu.texture(n, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let depth = gpu.texture(n, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
        gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 1.0, 1.0]);
        gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0, 0.0, 0.0, 0.0]);
        gpu.clear_depth(&depth, &[(0, 0, 128, 128, 0.0)]);
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        let skeleton = crate::gojo::test_skeleton(&model, 4.0);
        larp_modmenu::scene::set(larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, skeletons: vec![skeleton], ..Default::default() });
        let mut d = upscale(gpu.list.as_raw() as usize, [picture.as_raw() as usize, depth.as_raw() as usize, motion.as_raw() as usize]);
        d.render = [n, n];
        d.jitter = [0.0, 0.0];
        let drawn = DRAWN.load(Ordering::SeqCst);
        before(&d.header);
        assert_eq!(DRAWN.load(Ordering::SeqCst), drawn + 1, "{}", status());
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        gpu.to_layout(&motion, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        let colour = gpu.read_rgba16f(&picture);
        let pixels = colour.iter().filter(|p| !(p[0] == 0.0 && p[1] == 0.0 && p[2] == 1.0)).count();
        let moved = gpu.read_rg16f_alpha_free(&motion);
        eprintln!("model pixels through the FSR description: {pixels}, motion pixels {moved}");
        assert!(pixels > 300, "the model is in the picture: {pixels}");
        assert!(crate::gojo::drew_lately(), "then not drawn again over the picture");
        assert!(gpu.device_ok(), "device removed");
    }

    static FAKE_CALLS: AtomicU32 = AtomicU32::new(0);

    #[inline(never)]
    unsafe extern "C" fn fake_dispatch(context: *mut *mut c_void, desc: *const Header) -> u32 {
        FAKE_CALLS.fetch_add(1, Ordering::SeqCst);
        // Something the detour must pass back unchanged, from both arguments.
        std::hint::black_box(context as u32 ^ unsafe { (*desc).kind as u32 } ^ 0x5A5A)
    }

    /// A function of `ffxDispatch`'s signature, detoured: an upscale description goes through the detour (counted) and
    /// reaches the original with its arguments, whose answer comes back.
    #[test]
    fn the_detoured_dispatch_reaches_the_original_with_its_answer() {
        let target = fake_dispatch as Dispatch as usize;
        // SAFETY: a function of this signature.
        unsafe { install(target) }.expect("hooked");
        let d = upscale(0, [0, 0, 0]);
        let f: Dispatch = fake_dispatch;
        let seen = SEEN.load(Ordering::SeqCst);
        // SAFETY: our description; the context is never read through.
        let answer = unsafe { std::hint::black_box(f)(0x77 as *mut *mut c_void, &d.header) };
        assert_eq!(answer, 0x77 ^ (DISPATCH_UPSCALE as u32) ^ 0x5A5A);
        assert_eq!(FAKE_CALLS.load(Ordering::SeqCst), 1);
        assert!(SEEN.load(Ordering::SeqCst) > seen, "{}", status());
    }
}
