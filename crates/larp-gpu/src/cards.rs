//! LOCAL (GOKU, 12/12/2026): the layered effects' textured squares (`larp_modmenu::vfx`, `Scene::cards`) drawn in the
//! title's scene, all of them in one draw: their numbers are written in a buffer of ours, the vertex shader reads the
//! square it stands on, the pixel shader the picture of the player's sheet (copied once to the card's own memory).
//! Light added, painted over or taken away by one blend (premultiplied), the title's depth tested, nothing written to
//! the motion vectors. Shared as is with the plugin (`vicesouls`), which has the title's depth to read instead of its
//! depth buffer: there the squares also fade where they meet the ground.
//!
//! Nothing is made until the first scene that has some.

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_SHADER_MACRO, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use crate::host::Host;
use larp_modmenu::vfx::{MOST_QUADS, QUAD_FLOATS, Quad};

/// The recordings whose squares are kept (lists in the air), as the callers' constants.
const SLOTS: usize = 8;
const SLOT_BYTES: usize = (CONSTANTS * 4).next_multiple_of(256) + MOST_QUADS * QUAD_FLOATS * 4;
const CONSTANTS: usize = 48;

const SOURCE: &str = r#"
#ifdef READS_DEPTH
#define RS "CBV(b0), SRV(t0), SRV(t1), SRV(t2), DescriptorTable(SRV(t3))"
Texture2D<float> title_depth : register(t3);
#else
#define RS "CBV(b0), SRV(t0), SRV(t1), SRV(t2)"
#endif
cbuffer Draw : register(b0) {
    row_major float4x4 clip;       // relative to the camera -> clip
    row_major float4x4 unused;
    float4 jitter;                 // xy: the title's jitter as a clip offset; zw: render size
    float4 look;                   // x: light scale; yz: depth = y + z / metres
    float4 copied;                 // x: row pitch of the colour's copy, yz: its size, w: has a copy
    float4 camera;                 // xyz
};
ByteAddressBuffer quads : register(t0);
ByteAddressBuffer scene : register(t1);
ByteAddressBuffer sheet : register(t2);
struct V {
    float4 at : SV_Position; float3 across : TEXCOORD2; float2 uv : TEXCOORD0; float far : TEXCOORD1; float alpha : ALPHA;
    nointerpolation float3 colour : COLOR; nointerpolation float2 range : RANGE;
    nointerpolation uint sprite : SPRITE; nointerpolation uint blend : BLEND; nointerpolation float fade : FADE; nointerpolation float lum : LUMINANCE; nointerpolation float body : BODY;
    nointerpolation float4 hot : HOT;   // x: it is light, y: how round it is (metres), z: how far its middle is, w: how much of the view it takes
};
// The log-average luminance of 8 x 8 points of the title's colour (pre-exposed, linear).
float scene_luminance() {
    if (copied.w == 0) return 0.25;
    float sum = 0;
    [loop] for (uint y = 0; y < 8; y++) {
        [loop] for (uint x = 0; x < 8; x++) {
            uint px = (x * 2 + 1) * (uint)copied.y / 16, py = (y * 2 + 1) * (uint)copied.z / 16;
            uint2 raw = scene.Load2(py * (uint)copied.x + px * 8);
            float3 c = float3(f16tof32(raw.x), f16tof32(raw.x >> 16), f16tof32(raw.y));
            sum += log(max(dot(c, float3(0.2126, 0.7152, 0.0722)), 1e-4));
        }
    }
    return exp(sum / 64);
}
[RootSignature(RS)]
V vs(uint id : SV_VertexID) {
    static const uint corners[6] = { 0, 1, 2, 2, 1, 3 };
    uint k = corners[id % 6], base = (id / 6) * 112;
    float3 p = asfloat(quads.Load3(base + k * 12)) - camera.xyz;
    float4 uv = asfloat(quads.Load4(base + 48));
    V v;
    v.across = 0;
    float4 at = mul(clip, float4(p, 1));
    v.at = at + float4(jitter.xy * at.w, 0, 0);
    v.uv = float2((k & 1) ? uv.z : uv.x, (k >> 1) ? uv.w : uv.y);
    v.range = float2(min(uv.x, uv.z), max(uv.x, uv.z));
    v.colour = asfloat(quads.Load3(base + 64));
    v.alpha = asfloat(quads.Load(base + 76 + k * 4));
    v.sprite = (uint)asfloat(quads.Load(base + 92));
    float told = asfloat(quads.Load(base + 96));
    uint how = (uint)told;
    v.blend = how & 3;
    v.body = (how & 8) ? 1 : 0;
    v.fade = 0.25;
    v.far = at.w;
    v.hot = float4((how & 16) ? 1 : 0, 0, at.w, 0);
    if (how & 4) {
        // The whole square at the depth of its middle: a sprite is not cut by the ground it faces.
        float3 m = asfloat(quads.Load3(base + 100)) - camera.xyz;
        // A burst of ten metres has a body, which its flat picture has not: brought nearer by some of its size, and
        // fading into the ground over as much, or the ground before it cuts it along a line.
        float half_size = length(asfloat(quads.Load3(base + 36)) - asfloat(quads.Load3(base))) * 0.35;
        float whole = half_size / 0.35;
        float away = length(m);
        float nearer = min(max(half_size - 0.8, 0) * 0.6, length(m) * 0.5);
        m *= 1 - nearer / max(length(m), 0.01);
        float4 c = mul(clip, float4(m, 1));
        v.fade = 0.7 + nearer * 0.9;
        if (c.w > 0.1) {
            v.at.z = saturate(c.z / c.w) * v.at.w;
            v.far = c.w;
        }
        // As wide as its corner is far from its middle (it may be one quarter of a picture), and never as far as the eye.
        float3 middle = asfloat(quads.Load3(base + 100));
        float round_ = max(length(asfloat(quads.Load3(base)) - middle), length(asfloat(quads.Load3(base + 36)) - middle)) * 0.7071;
        v.across = (p + camera.xyz - middle) / max(round_, 0.01);
        v.hot.y = min(round_ * 0.8, away * 0.75);
        v.hot.z = c.w;
        v.hot.w = whole * 0.35 / max(away, 0.1);
    }
    else if ((how & 16) && frac(told) > 0) {
        // A facet of a picture that faces the eye.
        float3 middle = asfloat(quads.Load3(base + 100));
        float round_ = frac(told) * 1024;
        float4 c = mul(clip, float4(middle - camera.xyz, 1));
        if (c.w > 0.1) {
            v.across = (p + camera.xyz - middle) / round_;
            v.hot.y = min(round_ * 0.8, c.w * 0.75);
            v.hot.z = c.w;
            v.hot.w = round_ / max(c.w, 0.1) * 0.7;
        }
    }
    v.lum = scene_luminance();
    return v;
}
float4 at_point(uint base, uint w, uint h, float2 uv, bool turns) {
    float2 f = uv * float2(w, h) - 0.5;
    float2 lo = floor(f), t = f - lo;
    float4 sum = 0;
    [unroll] for (uint k = 0; k < 4; k++) {
        int2 at = (int2)lo + int2(k & 1, k >> 1);
        at.x = turns ? (int)(((uint)(at.x + (int)w * 64)) % w) : clamp(at.x, 0, (int)w - 1);
        at.y = clamp(at.y, 0, (int)h - 1);
        uint px = sheet.Load(base + ((uint)at.y * w + (uint)at.x) * 4);
        float4 c = float4(px & 255, (px >> 8) & 255, (px >> 16) & 255, px >> 24) / 255.0;
        sum += float4(c.rgb * c.a, c.a) * ((k & 1) ? t.x : 1 - t.x) * ((k >> 1) ? t.y : 1 - t.y);
    }
    return sum;
}
float4 picture(V v, float2 dx, float2 dy) {
    if (v.sprite >= sheet.Load(8)) {
        // No picture of its own: a thin ray of light.
        float across = 1 - abs(v.uv.y * 2 - 1);
        return float4(1, 1, 1, across * across);
    }
    uint base = sheet.Load(12 + v.sprite * 8), wh = sheet.Load(16 + v.sprite * 8);
    uint w = wh & 0xFFFF, h = wh >> 16;
    bool turns = v.range.y > 1.0001;
    // A picture smaller on the screen than in its sheet: as many points as it takes (its thin lines would flicker).
    uint nx = (uint)clamp(ceil(length(dx * float2(w, h))), 1, 4), ny = (uint)clamp(ceil(length(dy * float2(w, h))), 1, 4);
    float4 sum = 0;
    [loop] for (uint j = 0; j < ny; j++) {
        [loop] for (uint i = 0; i < nx; i++) {
            sum += at_point(base, w, h, v.uv + dx * ((i + 0.5) / nx - 0.5) + dy * ((j + 0.5) / ny - 0.5), turns);
        }
    }
    sum /= nx * ny;
    return float4(sum.rgb / max(sum.a, 1e-4), sum.a);
}
struct O { float4 colour : SV_Target0; float4 motion : SV_Target1; };
[RootSignature(RS)]
O ps(V v) {
    float2 dx = ddx(v.uv), dy = ddy(v.uv);
    float soft = 1;
#ifdef READS_DEPTH
    float there = title_depth.Load(int3(v.at.xy, 0));
    float behind = there - look.y;
    bool ball = v.hot.x > 0 && v.hot.y > 0.05;
    if (ball) {
        // Light has no face: a ball of it, as deep as it is wide. The ground that goes through it takes what is behind the
        // ground, little by little, where a flat picture was cut along a line.
        float half_deep = v.hot.y * sqrt(max(1 - dot(v.across, v.across), 0.09));
        float metres = abs(behind) > 1e-7 ? look.z / behind : 1e6;
        if (metres <= 0) metres = 1e6;
        soft = smoothstep(0, 1, saturate((metres - (v.hot.z - half_deep)) / (2 * half_deep)));
    } else
    if (v.at.z < there) discard;
    if (!ball)
    if (abs(behind) > 1e-7) {
        float metres = look.z / behind;
        if (metres > 0) soft = saturate((metres - v.far) / v.fade);
    }
#endif
    // What touches the camera goes away before it fills the picture.
    soft *= saturate((v.far - 0.35) / 0.9);
    float4 c = picture(v, dx, dy);
    float a = c.a * v.alpha * soft;
    // The pictures and their colours are the screen's: to light.
    float3 rgb = pow(saturate(c.rgb) * max(v.colour, 0), 2.2);
    float scale = max(v.lum, 0.02) * look.x;
    if (v.hot.x > 0) {
        // Its heart is brighter than the screen's white, for the title's own bloom to take; not what fills the view, which
        // is a veil on everything: that one lets more of the fight through.
        float top = max(rgb.r, max(rgb.g, rgb.b)), low = min(rgb.r, min(rgb.g, rgb.b));
        float small = 1 - smoothstep(0.35, 0.9, v.hot.w);
        float shines = v.blend == 1 ? 1 : (v.blend == 0 ? saturate((top - low) / max(top, 1e-3) * 1.4 - 0.4) * 0.6 : 0);
        float gain = 1 + 2.2 * small * shines * smoothstep(0.45, 1.0, top * saturate(a));
        if (v.blend == 0 && rgb.r >= rgb.g && rgb.g > rgb.b) {
            // An orange or a gold pushed too far has its red and its green both at the screen's top: it was a flat yellow.
            float mid = rgb.g, pure = saturate(1 - 2.5 * low / max(top, 1e-3)) * (1 - smoothstep(0.7, 0.95, mid / max(top, 1e-3)));
            gain = lerp(gain, min(gain, 0.6 / max(mid, 1e-3)), pure);
        }
        rgb *= gain;
        if (v.blend != 2) a *= lerp(1, 0.55, smoothstep(0.9, 2.2, v.hot.w));
    }
    O o;
    if (v.blend == 0) {
        a = saturate(a);
        o.colour = float4(rgb * a * scale, a);
    } else if (v.blend == 1) {
        // Added: its falloff too as the screen shows it, and its light less where there is already a lot.
        a = pow(max(a, 0), 1.35);
        // A layer of a great ball hides what is behind it as much as it shines: light alone is lost on a bright sky.
        float hides = v.body > 0 ? saturate(a * max(rgb.r, max(rgb.g, rgb.b))) * 0.5 : saturate(a) * 0.25;
        o.colour = float4(rgb * a * scale * 1.35, hides);
    } else {
        a = saturate(a) * dot(rgb, float3(0.2126, 0.7152, 0.0722));
        o.colour = float4(0, 0, 0, saturate(a));
    }
    o.motion = 0;
    return o;
}
"#;

fn compile(entry: PCSTR, target: PCSTR, reads_depth: bool) -> Result<Vec<u8>, String> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    let macros = [D3D_SHADER_MACRO { Name: s!("READS_DEPTH"), Definition: s!("1") }, D3D_SHADER_MACRO::default()];
    // SAFETY: the source, names and macros live through the call; the out pointers are ours; the blobs' own bytes.
    unsafe {
        let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec();
        let made = D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("cards"), if reads_depth { Some(macros.as_ptr()) } else { None }, None, entry, target, 0, 0, &mut code, Some(&mut errors));
        if let Err(e) = made {
            return Err(format!("{e}: {}", errors.as_ref().map(|b| String::from_utf8_lossy(&bytes(b)).into_owned()).unwrap_or_default()));
        }
        code.as_ref().map(bytes).ok_or_else(|| "no code".into())
    }
}

/// The shaders (vertex, pixel) of the two ways, compiled off the render thread by [`prepare`].
static CODE: std::sync::OnceLock<Result<(Vec<u8>, Vec<u8>), String>> = std::sync::OnceLock::new();

/// Compiles the shaders and reads the player's effects, if not done: a fraction of a second, off the render thread.
pub(crate) fn prepare(reads_depth: bool) {
    if larp_modmenu::vfx::load().is_none() {
        return;
    }
    CODE.get_or_init(|| Ok((compile(s!("vs"), s!("vs_5_1"), reads_depth)?, compile(s!("ps"), s!("ps_5_1"), reads_depth)?)));
}

/// What one drawing needs from its caller.
pub(crate) struct Frame<'a> {
    /// Relative to the camera -> clip (reversed depth).
    pub(crate) clip: [[f32; 4]; 4],
    pub(crate) camera: [f32; 3],
    pub(crate) jitter: [f32; 2],
    pub(crate) size: [u32; 2],
    /// How bright a white surface is against the scene.
    pub(crate) light: f32,
    /// The colour's copy (its buffer, its row pitch), for the scene's brightness.
    pub(crate) copy: Option<(&'a ID3D12Resource, u32)>,
    /// The title's depth as a texture of a bound heap, for the plugin.
    pub(crate) depth: Option<D3D12_GPU_DESCRIPTOR_HANDLE>,
    /// The colour's, the motion vectors' and the depth buffer's formats.
    pub(crate) formats: [DXGI_FORMAT; 3],
}

pub(crate) struct Cards {
    root: ID3D12RootSignature,
    pipelines: Vec<([DXGI_FORMAT; 3], ID3D12PipelineState)>,
    /// The constants and squares of [`SLOTS`] recordings.
    numbers: (ID3D12Resource, *mut u8),
    /// The sheet in the card's memory, and the buffer it is copied from at the first recording (kept: the list that
    /// copies it may still be in the air).
    sheet: ID3D12Resource,
    from: ID3D12Resource,
    bytes: u64,
    copied: bool,
    turn: usize,
}

// SAFETY: D3D12 objects are free-threaded; the mapped numbers are only written under the caller's lock.
unsafe impl Send for Cards {}

impl Cards {
    /// Made once the shaders and the player's effects are there; `Ok(None)` until then (asked for here).
    pub(crate) fn new(host: &Host) -> Result<Option<Cards>, String> {
        let Some(code) = CODE.get() else { return Ok(None) };
        let (vs, _) = code.as_ref().map_err(Clone::clone)?;
        let Some(library) = larp_modmenu::vfx::library() else { return Err("no effects of the player's".into()) };
        let bytes = &library.sheet.bytes;
        let (from, at) = host.upload_buffer(crate::hostmem::Pool::Upload, bytes.len() as u64).ok_or("upload buffer not made")?;
        // SAFETY: a mapped upload buffer of this size; then plain creations, the shader's bytes alive through the call.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: bytes.len() as u64,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut sheet: Option<ID3D12Resource> = None;
            host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut sheet).map_err(|e| e.to_string())?;
            Ok(Some(Cards {
                root: host.device.CreateRootSignature(0, vs).map_err(|e| e.to_string())?,
                pipelines: Vec::new(),
                numbers: host.upload_buffer(crate::hostmem::Pool::Upload, (SLOTS * SLOT_BYTES) as u64).ok_or("buffer not made")?,
                sheet: sheet.ok_or("no buffer")?,
                from,
                bytes: bytes.len() as u64,
                copied: false,
                turn: 0,
            }))
        }
    }

    /// Its pipeline made now, off the render thread (the plugin's; the card's driver may take seconds at it, once).
    #[allow(dead_code)]
    pub(crate) fn ahead(&mut self, host: &Host, formats: [DXGI_FORMAT; 3]) -> Result<(), String> {
        self.pipeline(host, formats).map(drop)
    }

    fn pipeline(&mut self, host: &Host, formats: [DXGI_FORMAT; 3]) -> Result<ID3D12PipelineState, String> {
        if let Some((_, p)) = self.pipelines.iter().find(|(f, _)| *f == formats) {
            return Ok(p.clone());
        }
        let (vs, ps) = CODE.get().ok_or("no shaders")?.as_ref().map_err(Clone::clone)?;
        let code = |b: &Vec<u8>| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
        // SAFETY: the shaders' bytes and our root signature, alive through the call.
        let made: ID3D12PipelineState = unsafe {
            let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(vs),
                PS: code(ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), ..Default::default() },
                DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                    DepthEnable: true.into(),
                    DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ZERO,
                    DepthFunc: D3D12_COMPARISON_FUNC_GREATER_EQUAL,
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 2,
                DSVFormat: formats[2],
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            desc.RTVFormats[0] = formats[0];
            desc.RTVFormats[1] = formats[1];
            desc.BlendState.IndependentBlendEnable = true.into();
            // The colour's alpha and the motion vectors are left as they are.
            desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ZERO,
                DestBlendAlpha: D3D12_BLEND_ONE,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                RenderTargetWriteMask: (D3D12_COLOR_WRITE_ENABLE_RED.0 | D3D12_COLOR_WRITE_ENABLE_GREEN.0 | D3D12_COLOR_WRITE_ENABLE_BLUE.0) as u8,
                ..Default::default()
            };
            host.device.CreateGraphicsPipelineState(&desc).map_err(|e| e.to_string())?
        };
        self.pipelines.push((formats, made.clone()));
        Ok(made)
    }

    /// Records the squares: the list has its render targets, its viewport and (for the plugin) its descriptor heap set;
    /// its root signature, pipeline and vertex buffers are ours after.
    pub(crate) fn record(&mut self, host: &Host, l: &ID3D12GraphicsCommandList, frame: &Frame, quads: &[Quad]) -> Result<usize, String> {
        let count = quads.len().min(MOST_QUADS);
        if count == 0 {
            return Ok(0);
        }
        let pipeline = self.pipeline(host, frame.formats)?;
        self.turn = (self.turn + 1) % SLOTS;
        let at = self.turn * SLOT_BYTES;
        let first = SLOT_BYTES - MOST_QUADS * QUAD_FLOATS * 4;
        let (width, height) = (frame.size[0] as f32, frame.size[1] as f32);
        // depth = a + b / metres, from what the matrix does of a point ahead.
        let m = &frame.clip;
        let b = m[2][3];
        let a = {
            let w = m[3];
            let (z, n) = (w[0] * m[2][0] + w[1] * m[2][1] + w[2] * m[2][2], w[0] * w[0] + w[1] * w[1] + w[2] * w[2]);
            z / n.max(1e-9)
        };
        let mut c = [0f32; CONSTANTS];
        c[0..16].copy_from_slice(frame.clip.as_flattened());
        c[32..36].copy_from_slice(&[frame.jitter[0], frame.jitter[1], width, height]);
        c[36..40].copy_from_slice(&[frame.light, a, b, 0.0]);
        c[40..44].copy_from_slice(&frame.copy.map_or([0.0; 4], |(_, pitch)| [pitch as f32, width, height, 1.0]));
        c[44..47].copy_from_slice(&frame.camera);
        // SAFETY: an open list; our buffers in the states named; the numbers written in a slot no list in the air reads.
        unsafe {
            let to = self.numbers.1.add(at);
            std::ptr::copy_nonoverlapping(c.as_ptr().cast::<u8>(), to, CONSTANTS * 4);
            for (k, q) in quads.iter().take(count).enumerate() {
                let f = q.floats();
                std::ptr::copy_nonoverlapping(f.as_ptr().cast::<u8>(), to.add(first + k * QUAD_FLOATS * 4), QUAD_FLOATS * 4);
            }
            if !self.copied {
                self.copied = true;
                l.CopyBufferRegion(&self.sheet, 0, &self.from, 0, self.bytes);
                l.ResourceBarrier(&[crate::host::transition(&self.sheet, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE)]);
            }
            let numbers = self.numbers.0.GetGPUVirtualAddress() + at as u64;
            l.SetGraphicsRootSignature(&self.root);
            l.SetPipelineState(&pipeline);
            l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            l.SetGraphicsRootConstantBufferView(0, numbers);
            l.SetGraphicsRootShaderResourceView(1, numbers + first as u64);
            l.SetGraphicsRootShaderResourceView(2, frame.copy.map_or(self.sheet.GetGPUVirtualAddress(), |(b, _)| b.GetGPUVirtualAddress()));
            l.SetGraphicsRootShaderResourceView(3, self.sheet.GetGPUVirtualAddress());
            if let Some(depth) = frame.depth {
                l.SetGraphicsRootDescriptorTable(4, depth);
            }
            l.DrawInstanced(count as u32 * 6, 1, 0, 0);
        }
        Ok(1)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cards_shaders_compile_both_ways() {
        for reads in [false, true] {
            for (entry, target) in [(windows::core::s!("vs"), windows::core::s!("vs_5_1")), (windows::core::s!("ps"), windows::core::s!("ps_5_1"))] {
                let code = super::compile(entry, target, reads).expect("the cards' shader");
                assert!(code.len() > 64);
            }
        }
    }
}
