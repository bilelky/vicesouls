//! LOCAL (`DARNER_MOD_MODELS=1`, off by default): our own models drawn over the title's picture, step B of
//! docs/custom/MOD_MENU_MODEL_SWAP.md. For now a lit cube at each mark the game adapter hands over
//! (`darner_modmenu::scene`): a guard's head and pelvis, with the camera drawn on screen. Recorded at present time
//! on the back buffer after the two planes are composed, so over the interface too (no depth test yet: step B2).
//!
//! Off: nothing is made and nothing is recorded. On: one root signature and one pipeline, made at the first present
//! with a scene; one draw of 36 vertices per mark, the cube's corners made in the vertex shader (no buffers).

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use crate::host::Host;

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=24, b0)"
cbuffer Mark : register(b0) {
    row_major float4x4 clip;   // rows: a point relative to the camera to clip space
    float4 centre;   // xyz relative to the camera, w half size
    float4 colour;
};
struct V { float4 at : SV_Position; float3 normal : NORMAL; };
[RootSignature(RS)]
V vs(uint id : SV_VertexID) {
    // 6 faces of 2 triangles; corners of a face from its axis and sign.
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
    v.normal = n;
    return v;
}
[RootSignature(RS)]
float4 ps(V v) : SV_Target {
    float light = 0.45 + 0.55 * saturate(dot(normalize(v.normal), normalize(float3(0.4, -0.3, 0.85))));
    return float4(colour.rgb * light, 1);
}
"#;

pub(crate) struct Models {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    format: DXGI_FORMAT,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Models {}
// SAFETY: as above.
unsafe impl Sync for Models {}

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointer is ours.
    unsafe {
        D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("models"), None, None, entry, target, 0, 0, &mut code, None)?;
    }
    code.ok_or_else(windows::core::Error::empty)
}

impl Models {
    pub(crate) fn new(host: &Host, format: DXGI_FORMAT) -> windows::core::Result<Self> {
        let (vs, ps) = (compile(s!("vs"), s!("vs_5_1"))?, compile(s!("ps"), s!("ps_5_1"))?);
        // SAFETY: the blobs' own bytes, alive through the calls.
        unsafe {
            let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize());
            let device = &host.device;
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes(&vs))?;
            let code = |b: &ID3DBlob| D3D12_SHADER_BYTECODE { pShaderBytecode: b.GetBufferPointer(), BytecodeLength: b.GetBufferSize() };
            let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: code(&vs),
                PS: code(&ps),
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
            let pso = device.CreateGraphicsPipelineState(&desc)?;
            Ok(Models { root, pso, format })
        }
    }

    pub(crate) fn format(&self) -> DXGI_FORMAT {
        self.format
    }

    /// The scene's marks drawn on `back` (in the render-target state, `width` x `height`); the number drawn.
    pub(crate) fn record(
        &self,
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        scene: &darner_modmenu::scene::Scene,
    ) -> usize {
        let clip = darner_modmenu::scene::clip_matrix(scene, width as f32 / height.max(1) as f32);
        let mut drawn = 0;
        // SAFETY: an open list, a live back buffer in the render-target state, constants copied by the call.
        unsafe {
            let rtv = host.rtv(Some(back), None);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&self.pso);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }]);
            for (i, mark) in scene.marks.iter().enumerate() {
                let centre = [mark[0] - scene.camera[0], mark[1] - scene.camera[1], mark[2] - scene.camera[2], mark[3]];
                // Head marks orange, pelvis marks cyan (two per guard, in that order).
                let colour = if i % 2 == 0 { [1.0, 0.45, 0.1, 1.0] } else { [0.1, 0.8, 1.0, 1.0] };
                let mut constants = [0f32; 24];
                for (r, row) in clip.iter().enumerate() {
                    constants[r * 4..r * 4 + 4].copy_from_slice(row);
                }
                constants[16..20].copy_from_slice(&centre);
                constants[20..24].copy_from_slice(&colour);
                list.SetGraphicsRoot32BitConstants(0, 24, constants.as_ptr().cast(), 0);
                list.DrawInstanced(36, 1, 0, 0);
                drawn += 1;
            }
        }
        drawn
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cube_shaders_compile() {
        super::compile(windows::core::s!("vs"), windows::core::s!("vs_5_1")).expect("vertex shader");
        super::compile(windows::core::s!("ps"), windows::core::s!("ps_5_1")).expect("pixel shader");
    }
}
