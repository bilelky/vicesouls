//! What the shared model code (`larp-gpu/src/skinned.rs`, included as is) asked the emulator's host: its device,
//! upload buffers and render-target and depth views. Here, the device of the list the upscaler is given.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub struct Host {
    pub device: ID3D12Device,
    rtv: ID3D12DescriptorHeap,
    dsv: ID3D12DescriptorHeap,
    rtv_step: usize,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Host {}
unsafe impl Sync for Host {}

impl Host {
    pub fn new(device: &ID3D12Device) -> windows::core::Result<Host> {
        // SAFETY: plain creations.
        unsafe {
            let rtv = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 4, ..Default::default() })?;
            let dsv = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV, NumDescriptors: 1, ..Default::default() })?;
            let rtv_step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize;
            Ok(Host { device: device.clone(), rtv, dsv, rtv_step })
        }
    }

    /// A buffer of `size` bytes in an upload heap, mapped for good.
    pub fn upload_buffer(&self, _pool: crate::hostmem::Pool, size: u64) -> Option<(ID3D12Resource, *mut u8)> {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size.max(1),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation and mapping of our buffer.
        unsafe {
            self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut made).ok()?;
            let made = made?;
            let mut p = std::ptr::null_mut();
            made.Map(0, None, Some(&mut p)).ok()?;
            Some((made, p.cast()))
        }
    }

    /// Render-target view `index` (0 to 3) of `resource`, written now (read when the list records it).
    pub fn rtv(&self, index: usize, resource: Option<&ID3D12Resource>, desc: Option<&D3D12_RENDER_TARGET_VIEW_DESC>) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        // SAFETY: our heap, an index inside it.
        unsafe {
            let mut h = self.rtv.GetCPUDescriptorHandleForHeapStart();
            h.ptr += index.min(3) * self.rtv_step;
            self.device.CreateRenderTargetView(resource, desc.map(|d| d as *const _), h);
            h
        }
    }

    pub fn dsv(&self, resource: &ID3D12Resource, desc: Option<&D3D12_DEPTH_STENCIL_VIEW_DESC>) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        // SAFETY: our heap.
        unsafe {
            let h = self.dsv.GetCPUDescriptorHandleForHeapStart();
            self.device.CreateDepthStencilView(resource, desc.map(|d| d as *const _), h);
            h
        }
    }
}

/// A legacy transition of every subresource (as larp-gpu `host::transition`).
pub(crate) fn transition(resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: a borrowed pointer; the barrier never releases it.
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}
