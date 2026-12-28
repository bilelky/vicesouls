//! What the effects light round them (28/12/2026, the player: "améliorer visuellement les VFX de Naruto, Naruto adulte et
//! Sasuke"): a Rasengan, a Chidori or a fire was a picture laid on the game's, and neither the ground nor the fighters knew
//! of it. Their squares are gathered into a few lamps (`larp_modmenu::vfx::lights`), and the picture is lit by them where a
//! surface stands: the game's, read from its depth, or one of our bodies, read from ours.
//!
//! The picture is multiplied (a wall gives back its own colour), so it goes with the game's exposure, day and night. No
//! shadow is thrown by these lamps. `VICESOULS_LIGHT=0`: none.

use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

use crate::host::Host;
use larp_modmenu::vfx::{LIGHTS, Light};

pub const FLOATS: usize = 16 + 4 + 4 + LIGHTS * 8;
pub const BYTES: usize = (FLOATS * 4).next_multiple_of(256);

const SOURCE: &str = r#"
#define RS "CBV(b0), DescriptorTable(SRV(t0, numDescriptors = 2))"
struct Lamp { float4 at; float4 colour; };      // about the camera, how wide it is; how much light, in square metres
cbuffer Frame : register(b0) {
    row_major float4x4 clip;
    float4 jitter;                  // xy: the jitter, zw: the picture's size
    float4 many;                    // x: how many lamps, y: how strong
    Lamp lamps[8];
};
Texture2D<float> title_depth : register(t0);
Texture2D<float> our_depth : register(t1);
[RootSignature(RS)]
float4 vs(uint id : SV_VertexID) : SV_Position { return float4(id == 1 ? 3 : -1, id == 2 ? 3 : -1, 0, 1); }
float there(int2 px) { return max(title_depth.Load(int3(px, 0)), our_depth.Load(int3(px, 0))); }
// Where the nearest surface is there, about the camera (depths reversed; 0: the sky).
float3 surface(float2 px) {
    px = clamp(px, 0.5, jitter.zw - 0.5);
    float2 at = (px / jitter.zw * 2 - 1) * float2(1, -1) - jitter.xy;
    float3 right = clip[0].xyz, up = clip[1].xyz, ahead = clip[3].xyz;
    float deep = clip[2].w / max(there(px) - dot(clip[2].xyz, ahead), 1e-9);
    return (ahead + right / dot(right, right) * at.x + up / dot(up, up) * at.y) * deep;
}
float3 nearer(float3 s, float3 a, float3 b) { a -= s; b = s - b; return dot(a, a) < dot(b, b) ? a : b; }
[RootSignature(RS)]
float4 ps(float4 v : SV_Position) : SV_Target {
    if (there(v.xy) <= 0) discard;
    float3 p = surface(v.xy);
    float3 all = 0, n = 0;
    for (uint i = 0; i < (uint)many.x; i++) {
        Lamp l = lamps[i];
        float3 to = l.at.xyz - p;
        float d2 = dot(to, to), wide = l.at.w;
        // As far as it goes: where it would be one part in sixty, it has faded out.
        float power = max(l.colour.r, max(l.colour.g, l.colour.b)) * many.y;
        float reach2 = power * 60 + wide * wide;
        if (d2 >= reach2) continue;
        if (dot(n, n) == 0) {
            float3 x = nearer(p, surface(v.xy + float2(1, 0)), surface(v.xy - float2(1, 0)));
            float3 y = nearer(p, surface(v.xy + float2(0, 1)), surface(v.xy - float2(0, 1)));
            n = normalize(cross(x, y) + 1e-9);
            if (dot(n, p) > 0) n = -n;
        }
        // Wide as it is, it lights a little past the edge.
        float past = 0.15 + 0.35 * saturate(wide / sqrt(d2 + 1e-4));
        float faces = saturate((dot(n, to) / sqrt(d2 + 1e-4) + past) / (1 + past));
        float ends = 1 - d2 / reach2;
        all += l.colour.rgb * many.y * faces * ends * ends / (d2 + wide * wide + 0.15);
    }
    // Never a white hole beside it.
    all = all / (1 + max(all.r, max(all.g, all.b)) / 2.5);
    if (max(all.r, max(all.g, all.b)) < 0.004) discard;
    return float4(all, 0);
}
"#;

/// Whether they light anything.
pub fn wanted() -> bool {
    static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("VICESOULS_LIGHT").as_deref() != Ok("0"))
}

/// How strong they are (chosen on the films, 28/12).
const STRONG: f32 = 1.1;

pub fn constants(clip: &[[f32; 4]; 4], jitter: [f32; 2], size: [f32; 2], camera: [f32; 3], lights: &[Light]) -> Vec<f32> {
    let mut c = Vec::with_capacity(FLOATS);
    c.extend_from_slice(clip.as_flattened());
    c.extend_from_slice(&[jitter[0], jitter[1], size[0], size[1], 0.0, STRONG, 0.0, 0.0]);
    let sound = lights.iter().filter(|l| l.iter().all(|f| f.is_finite())).take(LIGHTS);
    for l in sound {
        c.extend_from_slice(&[l[0] - camera[0], l[1] - camera[1], l[2] - camera[2], l[3], l[4], l[5], l[6], 0.0]);
        c[20] += 1.0;
    }
    c
}

pub struct Lamps {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    psos: Vec<(DXGI_FORMAT, ID3D12PipelineState)>,
}

type Shaders = Result<(Vec<u8>, Vec<u8>), String>;
static SHADERS: std::sync::OnceLock<Shaders> = std::sync::OnceLock::new();

/// The shaders compiled, once (off the drawing's thread when [`crate::gojo::warm`] asks first).
pub fn compiled() -> &'static Shaders {
    use crate::shade::compile;
    SHADERS.get_or_init(|| Ok((compile(SOURCE, s!("vs"), s!("vs_5_1"))?, compile(SOURCE, s!("ps"), s!("ps_5_1"))?)))
}

impl Lamps {
    pub fn new(host: &Host) -> Result<Lamps, String> {
        let (vs, _) = compiled().as_ref().map_err(Clone::clone)?;
        // SAFETY: the compiled shader's own bytes, which carry the root signature.
        let root = unsafe { host.device.CreateRootSignature(0, vs).map_err(|e| e.to_string())? };
        Ok(Lamps { device: host.device.clone(), root, psos: Vec::new() })
    }

    pub fn pipeline(&mut self, format: DXGI_FORMAT) -> Result<ID3D12PipelineState, String> {
        if let Some((_, p)) = self.psos.iter().find(|p| p.0 == format) {
            return Ok(p.clone());
        }
        let (vs, ps) = compiled().as_ref().map_err(Clone::clone)?;
        // The picture, and as much of it again as it is lit.
        let made = crate::shade::whole_picture(&self.device, &self.root, vs, ps, format, D3D12_BLEND_DEST_COLOR, D3D12_BLEND_ONE)?;
        self.psos.push((format, made.clone()));
        Ok(made)
    }

    /// Records the lighting of the picture bound as `rtv`: `constants` ([`constants`]) and `views` (the game's depth, then
    /// ours, in the heap already bound). The viewport and scissor are the picture's.
    pub fn record(&mut self, list: &ID3D12GraphicsCommandList, rtv: D3D12_CPU_DESCRIPTOR_HANDLE, format: DXGI_FORMAT, constants: u64, views: D3D12_GPU_DESCRIPTOR_HANDLE) -> Result<(), String> {
        let pso = self.pipeline(format)?;
        // SAFETY: an open list; what is bound lives as long as the plugin.
        unsafe {
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&pso);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.SetGraphicsRootConstantBufferView(0, constants);
            list.SetGraphicsRootDescriptorTable(1, views);
            list.DrawInstanced(3, 1, 0, 0);
        }
        Ok(())
    }
}
