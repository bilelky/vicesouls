//! Step U3: the mod menu (and GOJO's crosshair) on the picture the window shows, as the patched emulator draws it at
//! its present (`larp-gpu/src/host/modmenu.rs`, included as is). The plugin has no present of its own: it detours
//! DXGI's `IDXGISwapChain::Present` (the function every swap chain of the process calls, found on a swap chain of our
//! own made once on a hidden window) and, while something is to be shown, records on the swap chain's queue the copy of
//! the menu's box onto the back buffer, from PRESENT to COPY_DEST and back. The queue: a D3D12 swap chain does not give
//! it (`GetDevice` answers E_NOINTERFACE, seen in the test below), so `ID3D12CommandQueue::ExecuteCommandLists` is
//! detoured too and the last direct queue each thread sent work to is kept: the thread that presents sent its frame to
//! the queue it presents on just before. Nothing is recorded while the menu is closed and the crosshair not wanted.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HRESULT, Interface, w};

use crate::host::{Host, transition};

type PresentFn = unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT;

type ExecuteFn = unsafe extern "system" fn(*mut c_void, u32, *const *mut c_void);

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_EXECUTE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The last direct queue this thread sent work to.
    static LAST_QUEUE: std::cell::RefCell<Option<ID3D12CommandQueue>> = const { std::cell::RefCell::new(None) };
}

unsafe extern "system" fn execute(this: *mut c_void, count: u32, lists: *const *mut c_void) {
    // SAFETY: the queue the call is made on, borrowed for the call.
    if let Some(queue) = unsafe { ID3D12CommandQueue::from_raw_borrowed(&this) } {
        // SAFETY: a live queue.
        if unsafe { queue.GetDesc() }.Type == D3D12_COMMAND_LIST_TYPE_DIRECT {
            let _ = LAST_QUEUE.try_with(|q| {
                if let Ok(mut q) = q.try_borrow_mut()
                    && q.as_ref() != Some(queue)
                {
                    *q = Some(queue.clone());
                }
            });
        }
    }
    // SAFETY: the trampoline to D3D12's own ExecuteCommandLists, stored before the detour was written.
    let original: ExecuteFn = unsafe { std::mem::transmute(ORIGINAL_EXECUTE.load(Ordering::Acquire)) };
    unsafe { original(this, count, lists) }
}
static TRIES: AtomicU32 = AtomicU32::new(0);
static HOOKED: AtomicBool = AtomicBool::new(false);
static PRESENTS: AtomicU32 = AtomicU32::new(0);
static DRAWN: AtomicU32 = AtomicU32::new(0);
/// Presents GOJO was drawn over (no upscaler's call drew him in the scene).
static OVER: AtomicU32 = AtomicU32::new(0);
static ERROR: Mutex<Option<String>> = Mutex::new(None);

pub fn status() -> String {
    format!(
        "presents={} drawn={} late={} missed={} presenters={} gojo_over_picture={}{}",
        PRESENTS.load(Ordering::Relaxed),
        DRAWN.load(Ordering::Relaxed),
        LATE.load(Ordering::Relaxed),
        MISSED.load(Ordering::Relaxed),
        MADE.load(Ordering::Relaxed),
        OVER.load(Ordering::Relaxed),
        ERROR.lock().map(|e| e.as_ref().map(|e| format!(" error={e}")).unwrap_or_default()).unwrap_or_default()
    )
}

fn note_error(e: String) {
    if let Ok(mut last) = ERROR.lock()
        && last.as_deref() != Some(&e)
    {
        crate::log::line(&format!("present: {e}"));
        *last = Some(e);
    }
}

unsafe extern "system" fn quiet(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the default handling of our own hidden window's messages.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

/// DXGI's Present and D3D12's ExecuteCommandLists, read off a swap chain and a queue of our own (a hidden window, a
/// device on the first card).
fn find_present() -> Result<(usize, usize), String> {
    // SAFETY: plain creations, all released before returning.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = WNDCLASSW { lpfnWndProc: Some(quiet), hInstance: instance.into(), lpszClassName: w!("vicesouls-present"), ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("vicesouls-present"), w!(""), WS_OVERLAPPED, 0, 0, 64, 64, None, None, Some(instance.into()), None)
            .map_err(|e| format!("window: {e}"))?;
        let found = (|| -> Result<(usize, usize), String> {
            let factory: IDXGIFactory2 = CreateDXGIFactory1().map_err(|e| format!("factory: {e}"))?;
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device).map_err(|e| format!("device: {e}"))?;
            let device = device.ok_or("no device")?;
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .map_err(|e| format!("queue: {e}"))?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 64,
                Height: 64,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            let chain = factory.CreateSwapChainForHwnd(&queue, hwnd, &desc, None, None).map_err(|e| format!("swap chain: {e}"))?;
            let vtable = *(chain.as_raw() as *const *const usize);
            // ID3D12CommandQueue: IUnknown 3, ID3D12Object 4, ID3D12DeviceChild 1, then UpdateTileMappings,
            // CopyTileMappings, ExecuteCommandLists.
            let queue_vtable = *(queue.as_raw() as *const *const usize);
            Ok((*vtable.add(8), *queue_vtable.add(10)))
        })();
        let _ = DestroyWindow(hwnd);
        found
    }
}

/// Called from the tick until hooked (a few tries).
pub fn poll() {
    if HOOKED.load(Ordering::Relaxed) || !larp_modmenu::enabled() || TRIES.fetch_add(1, Ordering::Relaxed) >= 5 {
        return;
    }
    // SAFETY: D3D12's ExecuteCommandLists and DXGI's Present, of the signatures `ExecuteFn` and `PresentFn`; the
    // detours have them too. ExecuteCommandLists first: Present's detour needs the queues it keeps.
    let hooked = find_present().and_then(|(present, exec)| unsafe {
        let exec = match ORIGINAL_EXECUTE.load(Ordering::Acquire) {
            0 => crate::hook::install(exec, execute as ExecuteFn as usize, &ORIGINAL_EXECUTE)?,
            _ => exec,
        };
        Ok((crate::hook::install(present, detour as PresentFn as usize, &ORIGINAL)?, exec))
    });
    match hooked {
        Ok((at, exec)) => {
            HOOKED.store(true, Ordering::Relaxed);
            crate::log::line(&format!("present: DXGI Present at {at:#x} and ExecuteCommandLists at {exec:#x} detoured"));
        }
        Err(e) => note_error(format!("not detoured: {e}")),
    }
}

struct Presenter {
    host: Host,
    queue: ID3D12CommandQueue,
    allocators: Vec<(ID3D12CommandAllocator, u64)>,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    count: u64,
    turn: usize,
    /// The fight's gauges and panel: made when first shown; None after a failure (the plain gauges stay).
    hud: Option<Result<crate::hud::Hud, ()>>,
}
// SAFETY: free-threaded D3D12 objects, used under [`PRESENTER`]'s lock.
unsafe impl Send for Presenter {}

/// Pictures the card was late for, and those that went without our drawing for it. With the title's frames made twice as
/// many by frame generation, two pictures come within a millisecond: three lists of ours were not enough, and one picture
/// in two went without the panel (the player's session of 12/12, 20:10: "le panneau L2 clignote en continu").
static LATE: AtomicU32 = AtomicU32::new(0);
static MISSED: AtomicU32 = AtomicU32::new(0);
const WAITS_MS: u32 = 8;

/// How many were made: one for each queue pictures are presented on.
static MADE: AtomicU32 = AtomicU32::new(0);
/// One for each of the last queues presented on: frame generation may have its own, and the two take turns.
static PRESENTERS: Mutex<Vec<Presenter>> = Mutex::new(Vec::new());
const QUEUES: usize = 4;

impl Presenter {
    /// Before it goes: the card past all it was given.
    fn finish(self) {
        // SAFETY: our own fence and an event of the call's.
        unsafe {
            if self.fence.GetCompletedValue() < self.count
                && let Ok(event) = CreateEventW(None, false, false, None)
            {
                if self.fence.SetEventOnCompletion(self.count, event).is_ok() {
                    WaitForSingleObject(event, 1_000);
                }
                let _ = CloseHandle(event);
            }
        }
    }

    fn new(queue: ID3D12CommandQueue) -> Result<Presenter, String> {
        // SAFETY: plain creations on the queue's own device.
        unsafe {
            let mut device: Option<ID3D12Device> = None;
            queue.GetDevice(&mut device).map_err(|e| e.to_string())?;
            let device = device.ok_or("no device")?;
            let allocators = (0..crate::hud::TURNS)
                .map(|_| device.CreateCommandAllocator::<ID3D12CommandAllocator>(D3D12_COMMAND_LIST_TYPE_DIRECT).map(|a| (a, 0)))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocators[0].0, None).map_err(|e| e.to_string())?;
            list.Close().map_err(|e| e.to_string())?;
            let fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(|e| e.to_string())?;
            Ok(Presenter { host: Host::new(&device).map_err(|e| e.to_string())?, queue, allocators, list, fence, count: 0, turn: 0, hud: None })
        }
    }

    /// `over`: GOJO over the picture first (no upscaler drew him in the scene), then the menu when shown.
    fn draw(&mut self, chain: &IDXGISwapChain3, over: bool, hud: bool) -> Result<(), String> {
        let (allocator, used) = &mut self.allocators[self.turn];
        // SAFETY: our own fence; the allocator is reset only once the card is past its last list.
        unsafe {
            if self.fence.GetCompletedValue() < *used {
                // The card is eight pictures behind. A picture without the panel is seen as a flicker: a short wait first.
                LATE.fetch_add(1, Ordering::Relaxed);
                let event = CreateEventW(None, false, false, None).map_err(|e| e.to_string())?;
                let waited = self.fence.SetEventOnCompletion(*used, event).map(|()| WaitForSingleObject(event, WAITS_MS));
                let _ = CloseHandle(event);
                if waited.map_err(|e| e.to_string())? != WAIT_OBJECT_0 {
                    MISSED.fetch_add(1, Ordering::Relaxed);
                    return Ok(());
                }
            }
            allocator.Reset().map_err(|e| e.to_string())?;
            self.list.Reset(&*allocator, None).map_err(|e| e.to_string())?;
            let back: ID3D12Resource = chain.GetBuffer(chain.GetCurrentBackBufferIndex()).map_err(|e| e.to_string())?;
            let desc = back.GetDesc();
            let size = (desc.Width as u32, desc.Height);
            let mut state = D3D12_RESOURCE_STATE_PRESENT;
            let mut to = |list: &ID3D12GraphicsCommandList, next: D3D12_RESOURCE_STATES| {
                if state != next {
                    list.ResourceBarrier(&[transition(&back, state, next)]);
                }
                state = next;
            };
            if over {
                to(&self.list, D3D12_RESOURCE_STATE_RENDER_TARGET);
                crate::menu::draw_models(&self.host, &self.list, &back, size, desc.Format, u64::from(PRESENTS.load(Ordering::Relaxed)));
                OVER.fetch_add(1, Ordering::Relaxed);
            }
            if hud {
                let made = self.hud.get_or_insert_with(|| {
                    crate::hud::Hud::new(&self.host).inspect(|_| larp_modmenu::hud::drawn_by_shapes()).map_err(|e| note_error(format!("the panel not made, plain gauges instead: {e}")))
                });
                if let Ok(h) = made {
                    to(&self.list, D3D12_RESOURCE_STATE_RENDER_TARGET);
                    let shapes = larp_modmenu::hud::shapes(size.0, size.1);
                    h.draw(&self.host, &self.list, &back, size, desc.Format, &shapes, self.turn)?;
                }
            }
            if crate::menu::shown() {
                to(&self.list, D3D12_RESOURCE_STATE_COPY_DEST);
                crate::menu::draw(&self.host, &self.list, &back, size, desc.Format);
            }
            to(&self.list, D3D12_RESOURCE_STATE_PRESENT);
            self.list.Close().map_err(|e| e.to_string())?;
            self.queue.ExecuteCommandLists(&[Some(self.list.cast().map_err(|e| e.to_string())?)]);
            self.count += 1;
            self.queue.Signal(&self.fence, self.count).map_err(|e| e.to_string())?;
            *used = self.count;
        }
        self.turn = (self.turn + 1) % self.allocators.len();
        Ok(())
    }
}

/// GOJO over the picture: the models on, and no upscaler drew him in the scene lately (AMD without FSR's call, or the
/// game's own upscaler): the patched emulator's own fallback (`menu::draw_models`), without the game's depth.
fn over_wanted() -> bool {
    crate::menu::models_wanted() && !crate::gojo::drew_lately()
}

fn before(this: *mut c_void) {
    crate::menu::frame();
    let (over, hud) = (over_wanted(), larp_modmenu::hud::wanted());
    if !over && !hud && !crate::menu::shown() {
        return;
    }
    // SAFETY: the swap chain Present was called on, borrowed for the call.
    let Some(chain) = (unsafe { IDXGISwapChain::from_raw_borrowed(&this) }) else { return };
    let Ok(chain) = chain.cast::<IDXGISwapChain3>() else { return };
    let mut presenters = PRESENTERS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(queue) = LAST_QUEUE.try_with(|q| q.try_borrow().ok().and_then(|q| q.clone())).ok().flatten() else {
        return note_error("this thread sent no work to a direct queue before presenting; menu not drawn".into());
    };
    let known = presenters.iter().position(|p| p.queue == queue).or_else(|| match Presenter::new(queue) {
        Ok(p) => {
            MADE.fetch_add(1, Ordering::Relaxed);
            if presenters.len() >= QUEUES {
                presenters.remove(0).finish();
            }
            presenters.push(p);
            Some(presenters.len() - 1)
        }
        Err(e) => {
            note_error(format!("presenter not made: {e}"));
            None
        }
    });
    if let Some(p) = known.map(|i| &mut presenters[i]) {
        match p.draw(&chain, over, hud) {
            Ok(()) => {
                DRAWN.fetch_add(1, Ordering::Relaxed);
            }
            Err(e) => note_error(e),
        }
    }
}

/// A frame this long (milliseconds) is told with the card's memory (13/12/2026: one session stood still for 4.6 s at
/// GOKU's first Kamehameha, none of our own timed parts above half a millisecond).
const LONG_MS: f32 = 400.0;

fn say_long(this: *mut c_void, ms: f32) {
    let memory = || -> windows::core::Result<[u64; 4]> {
        // SAFETY: DXGI's own swap chain, alive for the length of its Present.
        unsafe {
            let chain = IDXGISwapChain::from_raw_borrowed(&this).ok_or_else(windows::core::Error::empty)?;
            let device: ID3D12Device = chain.GetDevice()?;
            let factory: IDXGIFactory4 = CreateDXGIFactory1()?;
            let adapter: IDXGIAdapter3 = factory.EnumAdapterByLuid(device.GetAdapterLuid())?;
            let (mut own, mut shared) = (DXGI_QUERY_VIDEO_MEMORY_INFO::default(), DXGI_QUERY_VIDEO_MEMORY_INFO::default());
            adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut own)?;
            adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &mut shared)?;
            Ok([own.CurrentUsage, own.Budget, shared.CurrentUsage, shared.Budget].map(|b| b >> 20))
        }
    };
    let said = memory().map_or_else(|e| e.to_string(), |[a, b, c, d]| format!("card {a} of {b} MiB, shared {c} of {d} MiB"));
    crate::log::line(&format!("a long frame: {ms:.0} ms; {said}"));
}

unsafe extern "system" fn detour(this: *mut c_void, sync: u32, flags: u32) -> HRESULT {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
    // DXGI_PRESENT_TEST shows nothing.
    if flags & DXGI_PRESENT_TEST.0 == 0 {
        if let Some(ms) = larp_modmenu::perf::frame()
            && ms > LONG_MS
        {
            let _ = std::panic::catch_unwind(|| say_long(this, ms));
        }
        let _timed = larp_modmenu::perf::time(larp_modmenu::perf::Part::Present);
        let _ = std::panic::catch_unwind(|| before(this));
    }
    // SAFETY: the trampoline to DXGI's own Present, stored before the detour was written.
    let original: PresentFn = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    unsafe { original(this, sync, flags) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_frame_without_a_chain_is_still_told() {
        say_long(std::ptr::null_mut(), 500.0);
    }

    /// A swap chain of the test's own (hidden window, first card), with the mod menu open: DXGI's Present is found and
    /// detoured, a Present goes through the detour, and the menu's box is copied onto the back buffer (read back: the
    /// box's pixels are not the cleared black) with the card's device intact.
    #[test]
    fn the_menu_is_drawn_onto_the_back_buffer_through_the_detoured_present() {
        // SAFETY (edition 2024): set before anything reads it in this test binary (no other test reads it).
        unsafe { std::env::set_var("LARP_MOD_MENU", "1") };
        crate::testgpu::models_on();
        assert!(larp_modmenu::enabled());
        if !larp_modmenu::is_open() {
            larp_modmenu::key_event(0x73);
        }
        assert!(larp_modmenu::is_open() && crate::menu::shown());
        poll();
        assert!(HOOKED.load(Ordering::Relaxed), "{}", status());
        unsafe {
            let instance = GetModuleHandleW(None).unwrap();
            let class = WNDCLASSW { lpfnWndProc: Some(quiet), hInstance: instance.into(), lpszClassName: w!("vicesouls-present-test"), ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("vicesouls-present-test"), w!(""), WS_OVERLAPPED, 0, 0, 640, 360, None, None, Some(instance.into()), None).unwrap();
            let factory: IDXGIFactory2 = CreateDXGIFactory1().unwrap();
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
            let device = device.unwrap();
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 1280,
                Height: 720,
                Format: DXGI_FORMAT_R10G10B10A2_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            let chain: IDXGISwapChain3 = factory.CreateSwapChainForHwnd(&queue, hwnd, &desc, None, None).unwrap().cast().unwrap();
            // A frame's work on the queue before its present, as a game sends it.
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let frame: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
            frame.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(frame.cast().unwrap())]);
            let before_presents = PRESENTS.load(Ordering::Relaxed);
            let _ = chain.Present(0, DXGI_PRESENT(0));
            assert!(PRESENTS.load(Ordering::Relaxed) > before_presents, "the detour runs");
            let drawn = DRAWN.load(Ordering::Relaxed);
            assert!(drawn >= 1, "{}", status());

            // The box on the current back buffer: drawn by the detour's code, then copied out before any present.
            super::before(chain.as_raw());
            assert!(DRAWN.load(Ordering::Relaxed) > drawn, "{}", status());
            let back: ID3D12Resource = chain.GetBuffer(chain.GetCurrentBackBufferIndex()).unwrap();
            let pitch = (1280 * 4u32).next_multiple_of(256);
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
            let bd = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: u64::from(pitch * 720),
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut buffer: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &bd, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut buffer).unwrap();
            let buffer = buffer.unwrap();
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
            list.ResourceBarrier(&[transition(&back, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            let src = D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::transmute_copy(&back), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } };
            let dst = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: desc.Format, Width: 1280, Height: 720, Depth: 1, RowPitch: pitch } },
                },
            };
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            list.ResourceBarrier(&[transition(&back, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_PRESENT)]);
            list.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            queue.Signal(&fence, 1).unwrap();
            let started = std::time::Instant::now();
            while fence.GetCompletedValue() < 1 && started.elapsed().as_secs() < 120 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            // What it has not drawn yet would be read as black: a busy card (a game beside) is said, not taken for a wrong picture.
            assert!(fence.GetCompletedValue() >= 1, "the card has not done it in 120 seconds");
            let mut p = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut p)).unwrap();
            let words = std::slice::from_raw_parts(p as *const u32, (pitch * 720 / 4) as usize);
            let lit = (0..720usize).map(|y| (0..1280usize).filter(|&x| words[y * pitch as usize / 4 + x] & 0x3FFF_FFFF != 0).count()).sum::<usize>();
            buffer.Unmap(0, None);
            eprintln!("menu pixels on the back buffer: {lit}; {}", status());
            assert!(lit > 10_000, "the box is on the back buffer: {lit}");
            assert!(device.GetDeviceRemovedReason().is_ok());
            let _ = DestroyWindow(hwnd);
        }
    }
}
