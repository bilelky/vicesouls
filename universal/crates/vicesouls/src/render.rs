//! Step U2: drawing in the game's own scene from inside the emulator, through the upscaler's call (NGX's
//! EvaluateFeature, `crate::ngx`): there the game's picture is at render size, before upscaling, bloom and
//! interface, with its depth beside it. A box is drawn into the picture, hidden where the game's depth is nearer.
//!
//! What the emulator leaves to us (larp-family: Vodka): the picture and its depth in the GENERIC_READ layout of
//! enhanced barriers (logged by Vodka's own in-scene renderer, `colour_layout=1`, sessions of 10/12/2026), and it sets
//! its whole state again after the upscaler (`mark_replay_needed`). The picture goes to RENDER_TARGET and back; the
//! depth is read as a shader resource, which the layout NGX reads it in allows: no barrier on it.

use crate::scene::Scene;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Interface, PCSTR, s};

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=28, b0), DescriptorTable(SRV(t0))"
cbuffer Box : register(b0) {
    row_major float4x4 clip;   // a point relative to the camera (world axes, metres) to clip space, depth reversed
    float4 centre;             // xyz relative to the camera, w half size
    float4 colour;             // rgb as the picture holds it (pre-exposed linear)
    float4 jitter;             // xy: the game's jitter as a clip offset
};
Texture2D<float> scene_depth : register(t0);
struct V { float4 at : SV_Position; float3 normal : NORMAL; };
[RootSignature(RS)]
V vs(uint id : SV_VertexID) {
    uint face = id / 6, corner = id % 6;
    static const uint2 quad[6] = { uint2(0,0), uint2(1,0), uint2(1,1), uint2(0,0), uint2(1,1), uint2(0,1) };
    uint axis = face % 3;
    float side = face < 3 ? 1.0 : -1.0;
    float2 uv = float2(quad[corner]) * 2.0 - 1.0;
    float3 p = 0, n = 0;
    if (axis == 0) { p = float3(side, uv.x, uv.y); n = float3(side, 0, 0); }
    else if (axis == 1) { p = float3(uv.y, side, uv.x); n = float3(0, side, 0); }
    else { p = float3(uv.x, uv.y, side); n = float3(0, 0, side); }
    V v;
    v.at = mul(clip, float4(centre.xyz + p * centre.w, 1));
    v.at.xy += jitter.xy * v.at.w;
    v.normal = n;
    return v;
}
[RootSignature(RS)]
float4 ps(V v) : SV_Target {
    // Reversed depth: nearer is larger. The game's surface nearer than ours hides it.
    float there = scene_depth.Load(int3(v.at.xy, 0));
    if (v.at.z < there) discard;
    float light = 0.45 + 0.55 * saturate(dot(normalize(v.normal), normalize(float3(0.4, -0.3, 0.85))));
    return float4(colour.rgb * light, 1);
}
"#;

/// Descriptors of the depth's view, one per frame in flight and more (a view is not rewritten while a list in the
/// air may read it).
const SLOTS: u32 = 8;

pub struct Overlay {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    vs: ID3DBlob,
    ps: ID3DBlob,
    psos: Vec<(DXGI_FORMAT, ID3D12PipelineState)>,
    rtv: ID3D12DescriptorHeap,
    srv: ID3D12DescriptorHeap,
    srv_step: u32,
    turn: u32,
}

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointers are ours.
    let r = unsafe { D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("vicesouls"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors)) };
    if let (Err(e), Some(errors)) = (&r, &errors) {
        // SAFETY: the compiler's message, its own bytes.
        let text = unsafe { std::slice::from_raw_parts(errors.GetBufferPointer().cast::<u8>(), errors.GetBufferSize()) };
        crate::log::line(&format!("shader: {e}: {}", String::from_utf8_lossy(text).trim_end()));
    }
    r?;
    code.ok_or_else(windows::core::Error::empty)
}

/// The typed format a render target of a texture of `format` is viewed with; UNKNOWN when it is none we draw into.
pub fn target_view(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R16G16B16A16_TYPELESS | DXGI_FORMAT_R16G16B16A16_FLOAT => DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R11G11B10_FLOAT => DXGI_FORMAT_R11G11B10_FLOAT,
        DXGI_FORMAT_R32G32B32A32_TYPELESS | DXGI_FORMAT_R32G32B32A32_FLOAT => DXGI_FORMAT_R32G32B32A32_FLOAT,
        DXGI_FORMAT_R10G10B10A2_TYPELESS | DXGI_FORMAT_R10G10B10A2_UNORM => DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R8G8B8A8_TYPELESS | DXGI_FORMAT_R8G8B8A8_UNORM => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_TYPELESS | DXGI_FORMAT_B8G8R8A8_UNORM => DXGI_FORMAT_B8G8R8A8_UNORM,
        // Motion vectors.
        DXGI_FORMAT_R16G16_TYPELESS | DXGI_FORMAT_R16G16_FLOAT => DXGI_FORMAT_R16G16_FLOAT,
        DXGI_FORMAT_R32G32_TYPELESS | DXGI_FORMAT_R32G32_FLOAT => DXGI_FORMAT_R32G32_FLOAT,
        _ => DXGI_FORMAT_UNKNOWN,
    }
}

/// The format the depth plane of a texture of `format` is read with as a shader resource.
pub fn depth_view(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_R32_FLOAT => Some(DXGI_FORMAT_R32_FLOAT),
        DXGI_FORMAT_R32G8X24_TYPELESS => Some(DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS),
        DXGI_FORMAT_R24G8_TYPELESS => Some(DXGI_FORMAT_R24_UNORM_X8_TYPELESS),
        DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_R16_UNORM => Some(DXGI_FORMAT_R16_UNORM),
        _ => None,
    }
}

const LAYOUT_PICTURE: D3D12_BARRIER_LAYOUT = D3D12_BARRIER_LAYOUT_GENERIC_READ;

pub fn picture_barrier(resource: &ID3D12Resource, to_target: bool) -> D3D12_TEXTURE_BARRIER {
    let (sync, access, layout) = (
        [D3D12_BARRIER_SYNC_ALL, D3D12_BARRIER_SYNC_RENDER_TARGET],
        [D3D12_BARRIER_ACCESS_COMMON, D3D12_BARRIER_ACCESS_RENDER_TARGET],
        [LAYOUT_PICTURE, D3D12_BARRIER_LAYOUT_RENDER_TARGET],
    );
    let (a, b) = if to_target { (0, 1) } else { (1, 0) };
    D3D12_TEXTURE_BARRIER {
        SyncBefore: sync[a],
        SyncAfter: sync[b],
        AccessBefore: access[a],
        AccessAfter: access[b],
        LayoutBefore: layout[a],
        LayoutAfter: layout[b],
        // SAFETY: a borrowed pointer; the barrier never releases it.
        pResource: unsafe { std::mem::transmute_copy(resource) },
        Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE { IndexOrFirstMipLevel: 0, ..Default::default() },
        Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE,
    }
}

/// The depth plane of a depth texture taken from the layout the upscaler is handed it in to the one it is written in, and
/// back (`crate::deep`).
pub fn depth_barrier(resource: &ID3D12Resource, to_write: bool) -> D3D12_TEXTURE_BARRIER {
    let (sync, access, layout) = (
        [D3D12_BARRIER_SYNC_ALL, D3D12_BARRIER_SYNC_DEPTH_STENCIL],
        [D3D12_BARRIER_ACCESS_COMMON, D3D12_BARRIER_ACCESS_DEPTH_STENCIL_WRITE],
        [LAYOUT_PICTURE, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE],
    );
    let (a, b) = if to_write { (0, 1) } else { (1, 0) };
    D3D12_TEXTURE_BARRIER { SyncBefore: sync[a], SyncAfter: sync[b], AccessBefore: access[a], AccessAfter: access[b], LayoutBefore: layout[a], LayoutAfter: layout[b], ..picture_barrier(resource, to_write) }
}

/// What one draw needs from the upscaler's call.
pub struct Frame<'a> {
    pub picture: &'a ID3D12Resource,
    pub depth: &'a ID3D12Resource,
    /// The render size (the part of the picture drawn), pixels.
    pub size: [u32; 2],
    /// The game's jitter, render pixels, as NGX is given it.
    pub jitter: [f32; 2],
    /// What the picture's values are multiplied by (NGX's pre-exposure), 1 when not given.
    pub exposure: f32,
}

impl Overlay {
    pub fn new(device: &ID3D12Device) -> windows::core::Result<Self> {
        let (vs, ps) = (compile(s!("vs"), s!("vs_5_1"))?, compile(s!("ps"), s!("ps_5_1"))?);
        // SAFETY: the blob's own bytes; heaps of ours.
        unsafe {
            let bytes = std::slice::from_raw_parts(vs.GetBufferPointer().cast::<u8>(), vs.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let rtv = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() })?;
            let srv = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: SLOTS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            let srv_step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            Ok(Overlay { device: device.clone(), root, vs, ps, psos: Vec::new(), rtv, srv, srv_step, turn: 0 })
        }
    }

    fn pso(&mut self, format: DXGI_FORMAT) -> windows::core::Result<ID3D12PipelineState> {
        if let Some((_, p)) = self.psos.iter().find(|(f, _)| *f == format) {
            return Ok(p.clone());
        }
        // SAFETY: the blobs live in self through the call.
        let pso: ID3D12PipelineState = unsafe {
            let code = |b: &ID3DBlob| D3D12_SHADER_BYTECODE { pShaderBytecode: b.GetBufferPointer(), BytecodeLength: b.GetBufferSize() };
            let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&self.vs),
                PS: code(&self.ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: false.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            desc.RTVFormats[0] = format;
            desc.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            self.device.CreateGraphicsPipelineState(&desc)?
        };
        self.psos.push((format, pso.clone()));
        Ok(pso)
    }

    /// Records the scene's boxes into `frame.picture` on `list` (open, before the upscaler's own commands). Nothing
    /// is recorded when an error is returned.
    pub fn draw(&mut self, list: &ID3D12GraphicsCommandList, frame: &Frame, scene: &Scene) -> Result<usize, String> {
        if scene.boxes.is_empty() {
            return Ok(0);
        }
        // SAFETY: live resources the upscaler is given.
        let (pd, dd) = unsafe { (frame.picture.GetDesc(), frame.depth.GetDesc()) };
        let target = target_view(pd.Format);
        if target == DXGI_FORMAT_UNKNOWN {
            return Err(format!("the picture's format {} is not drawn into", pd.Format.0));
        }
        let depth = depth_view(dd.Format).ok_or_else(|| format!("the depth's format {} is not read", dd.Format.0))?;
        let list7 = list.cast::<ID3D12GraphicsCommandList7>().map_err(|e| format!("no ID3D12GraphicsCommandList7: {e}"))?;
        let pso = self.pso(target).map_err(|e| format!("pipeline: {e}"))?;
        let [w, h] = frame.size;
        let clip = crate::scene::clip_matrix(scene, w as f32 / h.max(1) as f32);
        let jitter = [2.0 * frame.jitter[0] / w as f32, -2.0 * frame.jitter[1] / h as f32];
        self.turn = (self.turn + 1) % SLOTS;
        // SAFETY: an open list; our heaps; the picture moved to RENDER_TARGET and back around the draws.
        unsafe {
            let rtv = self.rtv.GetCPUDescriptorHandleForHeapStart();
            self.device.CreateRenderTargetView(
                frame.picture,
                Some(&D3D12_RENDER_TARGET_VIEW_DESC { Format: target, ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() }),
                rtv,
            );
            let mut cpu = self.srv.GetCPUDescriptorHandleForHeapStart();
            cpu.ptr += (self.turn * self.srv_step) as usize;
            let mut gpu = self.srv.GetGPUDescriptorHandleForHeapStart();
            gpu.ptr += u64::from(self.turn * self.srv_step);
            self.device.CreateShaderResourceView(
                frame.depth,
                Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: depth,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
                }),
                cpu,
            );
            let to = [picture_barrier(frame.picture, true)];
            list7.Barrier(&[D3D12_BARRIER_GROUP {
                Type: D3D12_BARRIER_TYPE_TEXTURE,
                NumBarriers: 1,
                Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: to.as_ptr() },
            }]);
            list.SetDescriptorHeaps(&[Some(self.srv.clone())]);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&pso);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }]);
            list.SetGraphicsRootDescriptorTable(1, gpu);
            for b in &scene.boxes {
                let mut k = [0f32; 28];
                for (r, row) in clip.iter().enumerate() {
                    k[r * 4..r * 4 + 4].copy_from_slice(row);
                }
                k[16..20].copy_from_slice(&[b.centre[0] - scene.camera[0], b.centre[1] - scene.camera[1], b.centre[2] - scene.camera[2], b.half]);
                k[20..24].copy_from_slice(&[b.colour[0] * frame.exposure, b.colour[1] * frame.exposure, b.colour[2] * frame.exposure, 1.0]);
                k[24..26].copy_from_slice(&jitter);
                list.SetGraphicsRoot32BitConstants(0, 28, k.as_ptr().cast(), 0);
                list.DrawInstanced(36, 1, 0, 0);
            }
            let back = [picture_barrier(frame.picture, false)];
            list7.Barrier(&[D3D12_BARRIER_GROUP {
                Type: D3D12_BARRIER_TYPE_TEXTURE,
                NumBarriers: 1,
                Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: back.as_ptr() },
            }]);
        }
        Ok(scene.boxes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Box3, Scene};
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1};

    fn half(bits: u16) -> f32 {
        let (sign, exp, man) = ((bits >> 15) as u32, ((bits >> 10) & 0x1F) as i32, (bits & 0x3FF) as f32);
        let v = if exp == 0 { man / 1024.0 * 2f32.powi(-14) } else { (1.0 + man / 1024.0) * 2f32.powi(exp - 15) };
        if sign == 1 { -v } else { v }
    }

    fn barrier(list: &ID3D12GraphicsCommandList7, r: &ID3D12Resource, from: D3D12_BARRIER_LAYOUT, to: D3D12_BARRIER_LAYOUT) {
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
            list.Barrier(&[D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: b.as_ptr() } }])
        };
    }

    /// On the card with the most memory: a 64 x 64 picture (blue) in GENERIC_READ, its depth nearest on the left half
    /// and farthest on the right; a box 3 m ahead drawn into it shows on the right half only.
    #[test]
    fn a_box_is_drawn_into_the_picture_and_hidden_where_the_depth_is_nearer() {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
            let mut best: Option<(u64, IDXGIAdapter1)> = None;
            let mut i = 0;
            while let Ok(a) = factory.EnumAdapters1(i) {
                let mem = a.GetDesc1().unwrap().DedicatedVideoMemory as u64;
                if best.as_ref().is_none_or(|(m, _)| mem > *m) {
                    best = Some((mem, a));
                }
                i += 1;
            }
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&best.unwrap().1, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
            let device = device.unwrap();
            let mut o12 = D3D12_FEATURE_DATA_D3D12_OPTIONS12::default();
            device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS12, &mut o12 as *mut _ as *mut _, std::mem::size_of_val(&o12) as u32).unwrap();
            if !o12.EnhancedBarriersSupported.as_bool() {
                eprintln!("enhanced barriers not supported here: skipped");
                return;
            }
            let d10: ID3D12Device10 = device.cast().unwrap();
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let tex = |format, flags| D3D12_RESOURCE_DESC1 {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 64,
                Height: 64,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: flags,
                ..Default::default()
            };
            let mut picture: Option<ID3D12Resource> = None;
            d10.CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, &tex(DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET),
                D3D12_BARRIER_LAYOUT_RENDER_TARGET, None, None, None, &mut picture).unwrap();
            let picture = picture.unwrap();
            let mut depth: Option<ID3D12Resource> = None;
            d10.CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, &tex(DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL),
                D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, None, None, None, &mut depth).unwrap();
            let depth = depth.unwrap();
            let read = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
            let buf_desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: 512 * 64,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut buffer: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(&read, D3D12_HEAP_FLAG_NONE, &buf_desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut buffer).unwrap();
            let buffer = buffer.unwrap();
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
            let list7: ID3D12GraphicsCommandList7 = list.cast().unwrap();
            let rtvh: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() }).unwrap();
            let dsvh: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV, NumDescriptors: 1, ..Default::default() }).unwrap();
            let rtv = rtvh.GetCPUDescriptorHandleForHeapStart();
            device.CreateRenderTargetView(&picture, Some(&D3D12_RENDER_TARGET_VIEW_DESC { Format: DXGI_FORMAT_R16G16B16A16_FLOAT, ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() }), rtv);
            let dsv = dsvh.GetCPUDescriptorHandleForHeapStart();
            device.CreateDepthStencilView(&depth, Some(&D3D12_DEPTH_STENCIL_VIEW_DESC { Format: DXGI_FORMAT_D32_FLOAT, ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D, ..Default::default() }), dsv);
            list.ClearRenderTargetView(rtv, &[0.0, 0.0, 1.0, 1.0], None);
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 1.0, 0, Some(&[RECT { left: 0, top: 0, right: 32, bottom: 64 }]));
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0.0, 0, Some(&[RECT { left: 32, top: 0, right: 64, bottom: 64 }]));
            barrier(&list7, &picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
            barrier(&list7, &depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, D3D12_BARRIER_LAYOUT_GENERIC_READ);

            let mut overlay = Overlay::new(&device).unwrap();
            let scene = Scene {
                fov: 60.0,
                near: 0.15,
                far: 10000.0,
                boxes: vec![Box3 { centre: [0.0, 3.0, 0.0], half: 0.5, colour: [1.0, 0.5, 0.0] }],
                ..Default::default()
            };
            let frame = Frame { picture: &picture, depth: &depth, size: [64, 64], jitter: [0.0, 0.0], exposure: 1.0 };
            assert_eq!(overlay.draw(&list, &frame, &scene), Ok(1));

            barrier(&list7, &picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
            let src = D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::transmute_copy(&picture), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } };
            let dst = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R16G16B16A16_FLOAT, Width: 64, Height: 64, Depth: 1, RowPitch: 512 } } },
            };
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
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
            assert!(device.GetDeviceRemovedReason().is_ok(), "device removed");

            let mut p = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut p)).unwrap();
            let bytes = std::slice::from_raw_parts(p as *const u16, 256 * 64);
            let px = |x: usize, y: usize| [0, 1, 2].map(|c| half(bytes[y * 256 + x * 4 + c]));
            let (left, right, corner) = (px(28, 32), px(36, 32), px(2, 2));
            buffer.Unmap(0, None);
            eprintln!("left {left:?} right {right:?} corner {corner:?}");
            assert_eq!(corner, [0.0, 0.0, 1.0], "outside the box: the picture as it was");
            assert_eq!(left, [0.0, 0.0, 1.0], "behind the nearer depth: hidden");
            assert!(right[0] > 0.3 && right[1] > 0.1 && right[2] < 0.05, "in front: the box's colour, lit");
        }
    }
}
