//! Our bodies told to the game's depth.
//!
//! What runs after us reads that depth: DLSS and FSR to follow what moves, and frame generation to make the pictures it
//! puts between the game's own. With our bodies in the colour and the motion vectors only, the depth said that the street
//! stood where a character does: in the pictures made between two, the street could win and a limb went missing (the log
//! of 28/12/2026: 57,494 evaluations, 28,060 of them frame generation's). The emulator copies the game's depth for frame
//! generation right after the upscaler's call, so writing it here reaches both.
//!
//! The layout is the one the picture and the motion vectors are handed over in (GENERIC_READ, `crate::render`): the
//! emulator makes the game's shader-resource layout that one for every texture. A test draws from the other two read
//! layouts too. `VICESOULS_DEPTH=0` leaves the game's depth alone and lets the ground cut again, all as before.

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

const SOURCE: &str = r#"
#define RS "DescriptorTable(SRV(t0))"
Texture2D<float> ours : register(t0);
[RootSignature(RS)]
float4 vs(uint id : SV_VertexID) : SV_Position { return float4(id == 1 ? 3 : -1, id == 2 ? 3 : -1, 0, 1); }
// Reversed depth, cleared to 0: nothing of ours there.
[RootSignature(RS)]
float ps(float4 at : SV_Position) : SV_Depth {
    float d = ours.Load(int3(at.xy, 0));
    if (d <= 0) discard;
    return d;
}
"#;

/// Whether the game's depth is written.
pub fn wanted() -> bool {
    static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("VICESOULS_DEPTH").as_deref() != Ok("0"))
}

/// The format a depth texture of `format` is written with.
pub fn target(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_D32_FLOAT => Some(DXGI_FORMAT_D32_FLOAT),
        DXGI_FORMAT_R32G8X24_TYPELESS | DXGI_FORMAT_D32_FLOAT_S8X24_UINT => Some(DXGI_FORMAT_D32_FLOAT_S8X24_UINT),
        DXGI_FORMAT_R24G8_TYPELESS | DXGI_FORMAT_D24_UNORM_S8_UINT => Some(DXGI_FORMAT_D24_UNORM_S8_UINT),
        DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_D16_UNORM => Some(DXGI_FORMAT_D16_UNORM),
        _ => None,
    }
}

pub struct Deep {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    vs: Vec<u8>,
    ps: Vec<u8>,
    psos: Vec<(DXGI_FORMAT, ID3D12PipelineState)>,
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>, String> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointers are ours, read by their own sizes.
    unsafe {
        let r = D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("vicesouls-deep"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors));
        let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec();
        if let Err(e) = r {
            return Err(format!("{e}: {}", errors.as_ref().map(|b| String::from_utf8_lossy(&bytes(b)).trim_end().to_owned()).unwrap_or_default()));
        }
        code.as_ref().map(bytes).ok_or_else(|| "no code".into())
    }
}

impl Deep {
    pub fn new(device: &ID3D12Device) -> Result<Deep, String> {
        let (vs, ps) = (compile(s!("vs"), s!("vs_5_1"))?, compile(s!("ps"), s!("ps_5_1"))?);
        // SAFETY: the compiled shader's own bytes, which carry the root signature.
        let root = unsafe { device.CreateRootSignature(0, &vs) }.map_err(|e| e.to_string())?;
        Ok(Deep { device: device.clone(), root, vs, ps, psos: Vec::new() })
    }

    fn pipeline(&mut self, format: DXGI_FORMAT) -> Result<ID3D12PipelineState, String> {
        if let Some((_, p)) = self.psos.iter().find(|p| p.0 == format) {
            return Ok(p.clone());
        }
        let code = |b: &Vec<u8>| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
        // SAFETY: the shaders' bytes, alive through the call; the root signature is borrowed.
        let made: ID3D12PipelineState = unsafe {
            self.device.CreateGraphicsPipelineState(&D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&self.vs),
                PS: code(&self.ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, ..Default::default() },
                // Only where ours is the nearer.
                DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                    DepthEnable: true.into(),
                    DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
                    DepthFunc: D3D12_COMPARISON_FUNC_GREATER,
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                DSVFormat: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            })
        }
        .map_err(|e| e.to_string())?;
        self.psos.push((format, made.clone()));
        Ok(made)
    }

    /// Records the pass: `ours` (the view of our depth, in the heap already bound) into `depth`, whose view is `dsv` of
    /// `format`. The viewport and scissor are those of the bodies.
    pub fn record(&mut self, list: &ID3D12GraphicsCommandList7, depth: &ID3D12Resource, dsv: D3D12_CPU_DESCRIPTOR_HANDLE, format: DXGI_FORMAT, ours: D3D12_GPU_DESCRIPTOR_HANDLE) -> Result<(), String> {
        let pso = self.pipeline(format)?;
        // SAFETY: an open list; the depth moved to where it is written and back, its own plane only.
        unsafe {
            let barrier = |write: bool| {
                let b = [crate::render::depth_barrier(depth, write)];
                list.Barrier(&[D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: b.as_ptr() } }]);
            };
            barrier(true);
            list.OMSetRenderTargets(0, None, false, Some(&dsv));
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&pso);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.SetGraphicsRootDescriptorTable(0, ours);
            list.DrawInstanced(3, 1, 0, 0);
            barrier(false);
        }
        Ok(())
    }
}
