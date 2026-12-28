//! The shadows our characters throw on the game's world (28/12/2026, the player: "ajoute l'ombre au sol comme VIronMan").
//!
//! The game's own character is hidden, and its shadow goes with it. VIronMan leaves that one's shadow in (it takes the
//! character out of some of the game's passes, in its memory), in the pose the game has him in. Ours is thrown by the body we
//! draw, in the pose we draw it, whoever it is (his rival, a clone, a Stand, the fox), and nothing of the game's is written:
//! each body is drawn once more as the sun sees it, in a square of a depth of ours, then the game's picture is darkened where
//! its surface (read from its depth) stands behind one of them. Sharp at the feet, softer away from what throws it. Under
//! that, day and night, the little light that the body itself keeps from the ground close to it.
//!
//! Where the sun is comes with the scene (`larp_modmenu::scene::Scene::sun`). `VICESOULS_SHADOW=0`: none.

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use crate::host::Host;
use crate::skinned::VERTEX_BYTES;

/// The bodies that throw one, and the side of each one's square: four across.
pub const MOST: usize = 16;
pub const SIDE: u32 = 512;
const ACROSS: u32 = 4;
/// What keeps the light from the ground near him: the joint (`larp_modmenu::scene::JOINTS`), and how wide it is there on a
/// man (metres).
const ROUND: [(usize, f32); 12] =
    [(0, 0.17), (1, 0.19), (3, 0.13), (5, 0.06), (8, 0.06), (10, 0.08), (11, 0.075), (12, 0.075), (13, 0.06), (15, 0.08), (16, 0.075), (17, 0.075)];
/// Four floats each: the picture's and the sun's, then each body's.
const HEAD: usize = 7;
const EACH: usize = 4 + ROUND.len();
pub const FLOATS: usize = (HEAD + MOST * EACH) * 4;
pub const BYTES: usize = (FLOATS * 4).next_multiple_of(256);

const SOURCE: &str = r#"
#define RS "CBV(b0), DescriptorTable(SRV(t0, numDescriptors = 2)), StaticSampler(s0, filter = FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT, comparisonFunc = COMPARISON_LESS_EQUAL, addressU = TEXTURE_ADDRESS_CLAMP, addressV = TEXTURE_ADDRESS_CLAMP)"
struct Body {
    float4 across, along, deep;     // a place about the camera -> its square, 0 to 1, and how far from the sun (0.5: its middle)
    float4 square;                  // xy: its corner in the whole, z: its side there, w: how wide it is (metres)
    float4 round_[12];              // what is near the ground: where, about the camera, and how wide
};
cbuffer Frame : register(b0) {
    row_major float4x4 clip;
    float4 jitter;                  // xy: the jitter, zw: the picture's size
    float4 sun;                     // the way to it, and how much of it reaches them
    float4 many;                    // x: how many bodies
    Body bodies[16];
};
Texture2D<float> title_depth : register(t0);
Texture2D<float> seen_from_the_sun : register(t1);
SamplerComparisonState hides : register(s0);
[RootSignature(RS)]
float4 vs(uint id : SV_VertexID) : SV_Position { return float4(id == 1 ? 3 : -1, id == 2 ? 3 : -1, 0, 1); }
// Where the game's surface is there, about the camera (its depth reversed; 0: the sky).
float3 surface(float2 px) {
    px = clamp(px, 0.5, jitter.zw - 0.5);
    float2 at = (px / jitter.zw * 2 - 1) * float2(1, -1) - jitter.xy;
    float3 right = clip[0].xyz, up = clip[1].xyz, ahead = clip[3].xyz;
    float deep = clip[2].w / max(title_depth.Load(int3(px, 0)) - dot(clip[2].xyz, ahead), 1e-9);
    return (ahead + right / dot(right, right) * at.x + up / dot(up, up) * at.y) * deep;
}
float3 nearer(float3 s, float3 a, float3 b) { a -= s; b = s - b; return dot(a, a) < dot(b, b) ? a : b; }
float2 spot(float i, float n) { float s, c; sincos(i * 2.39996, s, c); return float2(s, c) * sqrt((i + 0.5) / n); }
// How much of the sun this body keeps from `p`.
float thrown(Body b, float3 p) {
    float3 at = float3(dot(b.across, float4(p, 1)), dot(b.along, float4(p, 1)), dot(b.deep, float4(p, 1)));
    float wide = b.square.w;
    float far_ = (at.z - 0.5) * wide;
    if (wide <= 0 || far_ < -0.5 * wide || far_ > 120 || any(abs(at.xy - 0.5) > 0.5)) return 0;
    // 2.5 cm: what touches the ground does not shade it through itself.
    float z = at.z - 0.025 / wide;
    float edge = 1.5 / 512, most = 0.5 - edge;
    // How far before it what hides the sun is: that much wider is the shadow's edge.
    float before = 0, n = 0, look = edge + clamp(far_ * 0.02, 0.02, 0.6) / wide;
    [unroll] for (int i = 0; i < 12; i++) {
        float2 q = clamp(at.xy + spot(i, 12) * look, 0.5 - most, 0.5 + most);
        float d = seen_from_the_sun.Load(int3((b.square.xy + q * b.square.z) * 2048, 0));
        if (d < min(z, 1)) { before += d; n++; }
    }
    if (n < 0.5) return 0;
    float soft = edge + clamp((z - before / n) * wide * 0.022, 0.004, 0.6) / wide;
    float lit = 0;
    [unroll] for (int k = 0; k < 20; k++) {
        float2 q = clamp(at.xy + spot(k, 20) * soft, 0.5 - most, 0.5 + most);
        lit += seen_from_the_sun.SampleCmpLevelZero(hides, b.square.xy + q * b.square.z, min(z, 0.9999));
    }
    return (1 - lit / 20) * saturate((120 - far_) / 60);
}
[RootSignature(RS)]
float4 ps(float4 v : SV_Position) : SV_Target {
    if (title_depth.Load(int3(v.xy, 0)) <= 0) discard;
    float3 p = surface(v.xy);
    float dark = 0, open = 1;
    float3 n = 0;
    for (uint i = 0; i < (uint)many.x; i++) {
        Body b = bodies[i];
        if (sun.w > 0.004) dark = max(dark, thrown(b, p));
        float3 away = p - b.round_[0].xyz;
        float reach = b.round_[0].w * 14;
        if (dot(away, away) < reach * reach) {
            if (dot(n, n) == 0) {
                float3 x = nearer(p, surface(v.xy + float2(2, 0)), surface(v.xy - float2(2, 0)));
                float3 y = nearer(p, surface(v.xy + float2(0, 2)), surface(v.xy - float2(0, 2)));
                n = normalize(cross(x, y) + 1e-9);
                if (dot(n, p) > 0) n = -n;
            }
            [unroll] for (int k = 0; k < 12; k++) {
                float3 to = b.round_[k].xyz - p;
                float r = b.round_[k].w, d2 = max(dot(to, to), r * r);
                open *= 1 - 0.75 * saturate(dot(n, to) / sqrt(d2)) * min(r * r / d2, 1);
            }
        }
    }
    if (dark > 0) {
        // What looks away from the sun has none to lose.
        float3 x = nearer(p, surface(v.xy + float2(1, 0)), surface(v.xy - float2(1, 0)));
        float3 y = nearer(p, surface(v.xy + float2(0, 1)), surface(v.xy - float2(0, 1)));
        float3 m = normalize(cross(x, y) + 1e-9);
        if (dot(m, p) > 0) m = -m;
        dark *= smoothstep(0.0, 0.2, dot(m, sun.xyz));
    }
    float3 left = lerp(1, float3(0.30, 0.34, 0.42), dark * sun.w) * lerp(0.35, 1, open);
    left = lerp(left, 1, saturate(length(p) / 300 - 0.4));
    if (left.x > 0.998) discard;
    return float4(left, 1);
}
"#;

/// Whether they are drawn.
pub fn wanted() -> bool {
    static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("VICESOULS_SHADOW").as_deref() != Ok("0"))
}

type V3 = [f32; 3];
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt().max(1.0e-6);
    a.map(|c| c / n)
}

/// How the sun sees one body: the ball about it (about the camera), and the matrix that takes a place about the camera to its
/// square (rows first, as the model's shader has them).
#[derive(Clone, Copy)]
pub struct Sight {
    pub centre: V3,
    pub radius: f32,
    pub clip: [[f32; 4]; 4],
}

impl Sight {
    /// `vertices` ([`VERTEX_BYTES`] each) posed by `rows` (about the camera): his wings, his tails and his cape are far past
    /// his joints, so his own skin is asked, one point in so many. `None`: a body that is nowhere.
    pub fn of(vertices: &[u8], rows: &[[f32; 12]], sun: V3) -> Option<Sight> {
        const POINTS: usize = 384;
        let many = vertices.len() / VERTEX_BYTES;
        let posed: Vec<V3> = (vertices.chunks_exact(VERTEX_BYTES).step_by((many / POINTS).max(1)))
            .filter_map(|v| {
                let f = |i: usize| f32::from_le_bytes(v[i..i + 4].try_into().unwrap());
                let p = [f(0), f(4), f(8), 1.0];
                // On the first of its segments: near enough for a frame round him.
                let m = rows.get(v[28] as usize)?;
                let at = [0, 1, 2].map(|r| (0..4).map(|c| m[r * 4 + c] * p[c]).sum::<f32>());
                at.iter().all(|c| c.is_finite()).then_some(at)
            })
            .collect();
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &posed {
            for i in 0..3 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        let centre = [0, 1, 2].map(|i| (low[i] + high[i]) / 2.0);
        let far = posed.iter().map(|p| [0, 1, 2].map(|i| p[i] - centre[i])).map(|d| dot(d, d)).fold(0.0, f32::max).sqrt();
        // By steps of a tenth: its edge does not swim as he breathes.
        let radius = 1.1f32.powf(((far * 1.05 + 0.05).max(0.05).ln() / 1.1f32.ln()).ceil());
        if !centre.iter().all(|c| c.is_finite()) || !(0.3..=200.0).contains(&radius) {
            return None;
        }
        let across = unit(cross(if sun[2].abs() > 0.99 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] }, sun));
        let along = cross(sun, across);
        let row = |v: V3, k: f32, o: f32| [v[0] * k / radius, v[1] * k / radius, v[2] * k / radius, o - dot(v, centre) * k / radius];
        Some(Sight { centre, radius, clip: [row(across, 1.0, 0.0), row(along, 1.0, 0.0), row(sun, -0.5, 0.5), [0.0, 0.0, 0.0, 1.0]] })
    }
}

/// The square of the `k`th body, in pixels.
pub fn square(k: usize) -> [u32; 2] {
    [k as u32 % ACROSS * SIDE, k as u32 / ACROSS * SIDE]
}

/// The darkening's constants: `bodies` with their joints (the world's).
pub fn constants(clip: &[[f32; 4]; 4], jitter: [f32; 2], size: [f32; 2], camera: V3, sun: [f32; 4], bodies: &[(Sight, &[V3])]) -> Vec<f32> {
    let mut c = Vec::with_capacity(FLOATS);
    c.extend_from_slice(clip.as_flattened());
    c.extend_from_slice(&[jitter[0], jitter[1], size[0], size[1]]);
    c.extend_from_slice(&sun);
    c.extend_from_slice(&[bodies.len().min(MOST) as f32, 0.0, 0.0, 0.0]);
    for (k, (s, joints)) in bodies.iter().enumerate().take(MOST) {
        // Clip space (-1 to 1, up) to its square (0 to 1, down).
        let half = |r: [f32; 4], k: f32| [r[0] * k, r[1] * k, r[2] * k, r[3] * k + 0.5];
        c.extend_from_slice(&half(s.clip[0], 0.5));
        c.extend_from_slice(&half(s.clip[1], -0.5));
        c.extend_from_slice(&s.clip[2]);
        let whole = (ACROSS * SIDE) as f32;
        let at = square(k);
        c.extend_from_slice(&[at[0] as f32 / whole, at[1] as f32 / whole, SIDE as f32 / whole, 2.0 * s.radius]);
        // How much larger than a man he is, by his leg.
        let leg = |a: usize, b: usize| joints.get(a).zip(joints.get(b)).map_or(f32::NAN, |(a, b)| dot([0, 1, 2].map(|i| a[i] - b[i]), [0, 1, 2].map(|i| a[i] - b[i])).sqrt());
        let scale = Some((leg(10, 11) + leg(11, 12)) / 0.85).filter(|s| (0.3..40.0).contains(s)).unwrap_or(1.0);
        for (j, wide) in ROUND {
            let at = joints.get(j).filter(|j| j.iter().all(|c| c.is_finite()));
            c.extend_from_slice(&at.map_or([s.centre[0], s.centre[1], s.centre[2], 1.0e-4], |j| [j[0] - camera[0], j[1] - camera[1], j[2] - camera[2], wide * scale]));
        }
    }
    c
}

pub struct Shade {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    vs: Vec<u8>,
    ps: Vec<u8>,
    psos: Vec<(DXGI_FORMAT, ID3D12PipelineState)>,
    /// The bodies as the sun sees them (D32, cleared to 1), kept in PIXEL_SHADER_RESOURCE between two pictures.
    pub map: ID3D12Resource,
    /// The body's pipeline without its pixels.
    pub bodies: ID3D12PipelineState,
}

pub fn compile(source: &str, entry: PCSTR, target: PCSTR) -> Result<Vec<u8>, String> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointers are ours, read by their own sizes.
    unsafe {
        let r = D3DCompile(source.as_ptr().cast(), source.len(), s!("vicesouls-shade"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors));
        let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec();
        if let Err(e) = r {
            return Err(format!("{e}: {}", errors.as_ref().map(|b| String::from_utf8_lossy(&bytes(b)).trim_end().to_owned()).unwrap_or_default()));
        }
        code.as_ref().map(bytes).ok_or_else(|| "no code".into())
    }
}

static SHADERS: std::sync::OnceLock<Result<(Vec<u8>, Vec<u8>), String>> = std::sync::OnceLock::new();

/// The shaders compiled, once (off the drawing's thread when [`crate::gojo::warm`] asks first).
pub fn compiled() -> &'static Result<(Vec<u8>, Vec<u8>), String> {
    SHADERS.get_or_init(|| Ok((compile(SOURCE, s!("vs"), s!("vs_5_1"))?, compile(SOURCE, s!("ps"), s!("ps_5_1"))?)))
}

/// A pipeline that draws on the whole picture (one of `format`), blended by `from` and `to`.
pub fn whole_picture(device: &ID3D12Device, root: &ID3D12RootSignature, vs: &[u8], ps: &[u8], format: DXGI_FORMAT, from: D3D12_BLEND, to: D3D12_BLEND) -> Result<ID3D12PipelineState, String> {
    let code = |b: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
    // SAFETY: the shaders' bytes, alive through the call; the root signature is borrowed.
    unsafe {
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(root),
            VS: code(vs),
            PS: code(ps),
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, ..Default::default() },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        desc.RTVFormats[0] = format;
        desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: from,
            DestBlend: to,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ZERO,
            DestBlendAlpha: D3D12_BLEND_ONE,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            RenderTargetWriteMask: (D3D12_COLOR_WRITE_ENABLE_RED.0 | D3D12_COLOR_WRITE_ENABLE_GREEN.0 | D3D12_COLOR_WRITE_ENABLE_BLUE.0) as u8,
            ..Default::default()
        };
        device.CreateGraphicsPipelineState(&desc).map_err(|e| e.to_string())
    }
}

impl Shade {
    /// `bodies`: the pipeline that draws a body into [`Shade::map`].
    pub fn new(host: &Host, bodies: ID3D12PipelineState) -> Result<Shade, String> {
        let (vs, ps) = compiled().clone()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(ACROSS * SIDE),
            Height: ACROSS * SIDE,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R32_TYPELESS,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
            ..Default::default()
        };
        let clear = D3D12_CLEAR_VALUE { Format: DXGI_FORMAT_D32_FLOAT, Anonymous: D3D12_CLEAR_VALUE_0 { DepthStencil: D3D12_DEPTH_STENCIL_VALUE { Depth: 1.0, Stencil: 0 } } };
        let mut map: Option<ID3D12Resource> = None;
        // SAFETY: a texture of ours; the compiled shader's own bytes, which carry the root signature.
        let root = unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, Some(&clear), &mut map)
                .map_err(|e| e.to_string())?;
            host.device.CreateRootSignature(0, &vs).map_err(|e| e.to_string())?
        };
        Ok(Shade { device: host.device.clone(), root, vs, ps, psos: Vec::new(), map: map.ok_or("no map made")?, bodies })
    }

    /// The darkening's pipeline for a picture of this format.
    pub fn pipeline(&mut self, format: DXGI_FORMAT) -> Result<ID3D12PipelineState, String> {
        if let Some((_, p)) = self.psos.iter().find(|p| p.0 == format) {
            return Ok(p.clone());
        }
        // The picture times what is left of its light.
        let made = whole_picture(&self.device, &self.root, &self.vs, &self.ps, format, D3D12_BLEND_ZERO, D3D12_BLEND_SRC_COLOR)?;
        self.psos.push((format, made.clone()));
        Ok(made)
    }

    /// Records the darkening of the picture bound as `rtv`: `constants` ([`constants`]) and `views` (the game's depth, then
    /// [`Shade::map`], in the heap already bound). The viewport and scissor are the picture's.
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
