//! Tests only: a D3D12 device on the card with the most memory, textures in enhanced-barrier layouts, a list to
//! record into, and read-backs (every call waits for the card).

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1};
use windows::core::Interface;

pub struct Gpu {
    pub device: ID3D12Device,
    pub list: ID3D12GraphicsCommandList,
    list7: ID3D12GraphicsCommandList7,
    queue: ID3D12CommandQueue,
    alloc: ID3D12CommandAllocator,
    rtv: ID3D12DescriptorHeap,
    dsv: ID3D12DescriptorHeap,
}

/// The models on for this test binary (`LARP_MOD_MODELS=1`, read once by `larp_modmenu::scene::enabled`; and
/// `LARP_MOD_MODEL` from `VICESOULS_TEST_MODEL` when it is a file), set before any test reads them: every test that
/// reads them calls this first. The model's path, or None.
pub fn models_on() -> Option<std::ffi::OsString> {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let model = std::env::var_os("VICESOULS_TEST_MODEL").filter(|p| std::path::Path::new(p).is_file());
    ONCE.call_once(|| {
        // SAFETY (edition 2024): set once, under the Once, before the tests that read them go on.
        unsafe {
            std::env::set_var("LARP_MOD_MODELS", "1");
            if let Some(m) = &model {
                std::env::set_var("LARP_MOD_MODEL", m);
            }
        }
    });
    assert!(larp_modmenu::scene::enabled(), "a test read LARP_MOD_MODELS before models_on");
    model
}

/// Held by the tests that draw the model through an upscaler's call or over the picture: one marks the model drawn in
/// the scene lately ([`crate::gojo::drew_lately`]), which the other must not see.
pub static UPSCALER_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn half(bits: u16) -> f32 {
    let (sign, exp, man) = ((bits >> 15) as u32, ((bits >> 10) & 0x1F) as i32, (bits & 0x3FF) as f32);
    let v = if exp == 0 { man / 1024.0 * 2f32.powi(-14) } else { (1.0 + man / 1024.0) * 2f32.powi(exp - 15) };
    if sign == 1 { -v } else { v }
}

impl Gpu {
    /// None when the card has no enhanced barriers.
    pub fn new() -> Option<Gpu> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let mut best: Option<(u64, IDXGIAdapter1)> = None;
            let mut i = 0;
            while let Ok(a) = factory.EnumAdapters1(i) {
                let mem = a.GetDesc1().ok()?.DedicatedVideoMemory as u64;
                if best.as_ref().is_none_or(|(m, _)| mem > *m) {
                    best = Some((mem, a));
                }
                i += 1;
            }
            // VICESOULS_DEBUG_LAYER=1: D3D12's debug layer on (Windows' Graphics Tools), its messages printed by
            // `messages`.
            if std::env::var_os("VICESOULS_DEBUG_LAYER").is_some() {
                let mut debug: Option<ID3D12Debug> = None;
                if D3D12GetDebugInterface(&mut debug).is_ok()
                    && let Some(d) = debug
                {
                    d.EnableDebugLayer();
                } else {
                    eprintln!("debug layer not available");
                }
            }
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&best?.1, D3D_FEATURE_LEVEL_12_0, &mut device).ok()?;
            let device = device?;
            let mut o12 = D3D12_FEATURE_DATA_D3D12_OPTIONS12::default();
            device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS12, &mut o12 as *mut _ as *mut _, std::mem::size_of_val(&o12) as u32).ok()?;
            if !o12.EnhancedBarriersSupported.as_bool() {
                return None;
            }
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).ok()?;
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).ok()?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).ok()?;
            let list7 = list.cast().ok()?;
            let rtv = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() }).ok()?;
            let dsv = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV, NumDescriptors: 1, ..Default::default() }).ok()?;
            Some(Gpu { device, list, list7, queue, alloc, rtv, dsv })
        }
    }

    pub fn texture(&self, n: u32, format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS, layout: D3D12_BARRIER_LAYOUT) -> ID3D12Resource {
        unsafe {
            let d10: ID3D12Device10 = self.device.cast().unwrap();
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC1 {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(n),
                Height: n,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: flags,
                ..Default::default()
            };
            let mut r: Option<ID3D12Resource> = None;
            d10.CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, &desc, layout, None, None, None, &mut r).unwrap();
            r.unwrap()
        }
    }

    pub fn clear_colour(&self, r: &ID3D12Resource, format: DXGI_FORMAT, c: [f32; 4]) {
        unsafe {
            let h = self.rtv.GetCPUDescriptorHandleForHeapStart();
            self.device.CreateRenderTargetView(r, Some(&D3D12_RENDER_TARGET_VIEW_DESC { Format: format, ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() }), h);
            self.list.ClearRenderTargetView(h, &c, None);
        }
    }

    /// Each row of a colour texture cleared to its own colour (`film.rs`).
    pub fn clear_rows(&self, r: &ID3D12Resource, format: DXGI_FORMAT, rows: &[[f32; 4]]) {
        unsafe {
            let h = self.rtv.GetCPUDescriptorHandleForHeapStart();
            self.device.CreateRenderTargetView(r, Some(&D3D12_RENDER_TARGET_VIEW_DESC { Format: format, ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() }), h);
            let right = r.GetDesc().Width as i32;
            for (y, c) in rows.iter().enumerate() {
                self.list.ClearRenderTargetView(h, c, Some(&[RECT { left: 0, top: y as i32, right, bottom: y as i32 + 1 }]));
            }
        }
    }

    /// Rectangles (left, top, right, bottom, depth) of a D32 depth texture cleared.
    pub fn clear_depth(&self, r: &ID3D12Resource, rects: &[(i32, i32, i32, i32, f32)]) {
        unsafe {
            let h = self.dsv.GetCPUDescriptorHandleForHeapStart();
            self.device.CreateDepthStencilView(r, Some(&D3D12_DEPTH_STENCIL_VIEW_DESC { Format: DXGI_FORMAT_D32_FLOAT, ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D, ..Default::default() }), h);
            for &(left, top, right, bottom, d) in rects {
                self.list.ClearDepthStencilView(h, D3D12_CLEAR_FLAG_DEPTH, d, 0, Some(&[RECT { left, top, right, bottom }]));
            }
        }
    }

    pub fn to_layout(&self, r: &ID3D12Resource, from: D3D12_BARRIER_LAYOUT, to: D3D12_BARRIER_LAYOUT) {
        let b = [D3D12_TEXTURE_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_ALL,
            SyncAfter: D3D12_BARRIER_SYNC_ALL,
            AccessBefore: D3D12_BARRIER_ACCESS_COMMON,
            AccessAfter: D3D12_BARRIER_ACCESS_COMMON,
            LayoutBefore: from,
            LayoutAfter: to,
            pResource: unsafe { std::mem::transmute_copy(r) },
            Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE { IndexOrFirstMipLevel: 0xFFFF_FFFF, ..Default::default() },
            Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE,
        }];
        unsafe {
            self.list7.Barrier(&[D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: b.as_ptr() } }]);
        }
    }

    /// Runs what is recorded, waits, and opens the list again.
    fn run(&self) {
        unsafe {
            self.list.Close().unwrap();
            self.queue.ExecuteCommandLists(&[Some(self.list.cast().unwrap())]);
            let fence: ID3D12Fence = self.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            self.queue.Signal(&fence, 1).unwrap();
            let started = std::time::Instant::now();
            while fence.GetCompletedValue() < 1 && started.elapsed().as_secs() < 120 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            // What it has not drawn yet would be read as black: a busy card (a game beside) is said, not taken for a wrong picture.
            assert!(fence.GetCompletedValue() >= 1, "the card has not done it in 120 seconds");
            self.alloc.Reset().unwrap();
            self.list.Reset(&self.alloc, None).unwrap();
        }
    }

    /// A texture's pixels (in COPY_SOURCE), `bytes` a pixel, as rows of u16.
    fn read(&self, r: &ID3D12Resource, bytes: u32, format: DXGI_FORMAT) -> (Vec<u16>, usize) {
        unsafe {
            let d = r.GetDesc();
            let (w, h) = (d.Width as u32, d.Height);
            let pitch = (w * bytes).next_multiple_of(256);
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: u64::from(pitch * h),
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut buffer: Option<ID3D12Resource> = None;
            self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut buffer).unwrap();
            let buffer = buffer.unwrap();
            let src = D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::transmute_copy(r), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } };
            let dst = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: w, Height: h, Depth: 1, RowPitch: pitch } } },
            };
            self.list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            self.run();
            let mut p = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut p)).unwrap();
            let all = std::slice::from_raw_parts(p as *const u16, (pitch * h / 2) as usize).to_vec();
            buffer.Unmap(0, None);
            (all, (pitch / 2) as usize)
        }
    }

    pub fn read_rgba16f(&self, r: &ID3D12Resource) -> Vec<[f32; 4]> {
        let w = unsafe { r.GetDesc() }.Width as usize;
        let (raw, row) = self.read(r, 8, DXGI_FORMAT_R16G16B16A16_FLOAT);
        let h = raw.len() / row;
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| [0, 1, 2, 3].map(|c| half(raw[y * row + x * 4 + c]))).collect()
    }

    /// A depth texture's values (in COPY_SOURCE).
    pub fn read_r32f(&self, r: &ID3D12Resource) -> Vec<f32> {
        let (all, step) = self.read(r, 4, DXGI_FORMAT_R32_TYPELESS);
        // SAFETY: a live resource.
        let (w, h) = unsafe { let d = r.GetDesc(); (d.Width as usize, d.Height as usize) };
        (0..h).flat_map(|y| (0..w).map(move |x| (y, x))).map(|(y, x)| f32::from_bits(u32::from(all[y * step + x * 2]) | u32::from(all[y * step + x * 2 + 1]) << 16)).collect()
    }

    /// How many pixels of an R16G16 texture are not zero.
    pub fn read_rg16f_alpha_free(&self, r: &ID3D12Resource) -> usize {
        let w = unsafe { r.GetDesc() }.Width as usize;
        let (raw, row) = self.read(r, 4, DXGI_FORMAT_R16G16_FLOAT);
        let h = raw.len() / row;
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| raw[y * row + x * 2] != 0 || raw[y * row + x * 2 + 1] != 0).count()
    }

    /// The debug layer's messages so far (none without VICESOULS_DEBUG_LAYER).
    #[allow(dead_code)]
    pub fn messages(&self) -> Vec<String> {
        let Ok(queue) = self.device.cast::<ID3D12InfoQueue>() else { return Vec::new() };
        let mut out = Vec::new();
        unsafe {
            for i in 0..queue.GetNumStoredMessages() {
                let mut len = 0usize;
                let _ = queue.GetMessage(i, None, &mut len);
                let mut buf = vec![0u64; len.div_ceil(8)];
                let m = buf.as_mut_ptr() as *mut D3D12_MESSAGE;
                if queue.GetMessage(i, Some(m), &mut len).is_ok() {
                    out.push(std::ffi::CStr::from_ptr((*m).pDescription as *const std::ffi::c_char).to_string_lossy().into_owned());
                }
            }
        }
        out
    }

    /// The ticks of the card's clock in a second.
    pub fn frequency(&self) -> u64 {
        unsafe { self.queue.GetTimestampFrequency() }.unwrap()
    }

    pub fn device_ok(&self) -> bool {
        unsafe { self.device.GetDeviceRemovedReason() }.is_ok()
    }
}
