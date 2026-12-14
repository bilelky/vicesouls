//! LOCAL (GOKU, 12/12/2026): the models that play a recorded motion of their own (`larp_modmenu::morphs`, DRAGON FIST's
//! golden dragon), drawn whole in the title's scene: the vertex shader reads the points and two bones each, now and at
//! the upscaling before (the motion written), the pixel shader its picture less its shading ramp, as the source shades
//! it: what faces the eye keeps its colour, what turns away goes to orange gold. Lit by itself, opaque, its depth written;
//! a fade leaves points out. Nothing is made until the first scene that has one. Can be shared as is with the plugin
//! (`vicesouls`), as `cards.rs`: there the title's depth is read too, not only tested.

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_SHADER_MACRO, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use crate::host::Host;
use larp_modmenu::morphs::{GROUPS, MORPHS, Model, Morph, VERTEX_BYTES, placed};

/// The recordings whose numbers are kept (lists in the air), as the callers' constants.
const SLOTS: usize = 8;
/// The most drawn at once, and the bones each has at most (the reader's).
const MOST: usize = 4;
const MOST_BONES: usize = 256;
const CONSTANTS: usize = 44;
const ROWS_AT: usize = (CONSTANTS * 4).next_multiple_of(256);
/// A bone: its rows now, then its rows before.
const BONE_BYTES: usize = 96;
const DRAW_BYTES: usize = ROWS_AT + MOST_BONES * BONE_BYTES;

const SOURCE: &str = r#"
#ifdef READS_DEPTH
#define RS "CBV(b0), SRV(t0), SRV(t1), SRV(t2), SRV(t3), DescriptorTable(SRV(t4))"
Texture2D<float> title_depth : register(t4);
#else
#define RS "CBV(b0), SRV(t0), SRV(t1), SRV(t2), SRV(t3)"
#endif
cbuffer Draw : register(b0) {
    row_major float4x4 clip;       // relative to the camera -> clip
    row_major float4x4 prev_clip;  // relative to the previous camera -> clip, the previous upscaling
    float4 jitter;                 // xy: the title's jitter as a clip offset; zw: render size
    float4 look;                   // x: light scale, y: strength, z: the fade's grain of this picture
    float4 copied;                 // x: row pitch of the colour's copy, yz: its size, w: has a copy
};
ByteAddressBuffer vertices : register(t0);
ByteAddressBuffer bones : register(t1);
ByteAddressBuffer scene : register(t2);
ByteAddressBuffer sheet : register(t3);
struct V {
    float4 at : SV_Position; float2 uv : TEXCOORD0; float3 now : TEXCOORD1; float3 before : TEXCOORD2; float facing : TEXCOORD3;
    nointerpolation uint2 look_of : PICTURE; nointerpolation float lum : LUMINANCE;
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
float3 moved(uint at, float4 p) {
    return float3(dot(asfloat(bones.Load4(at)), p), dot(asfloat(bones.Load4(at + 16)), p), dot(asfloat(bones.Load4(at + 32)), p));
}
int half_of(uint v, uint k) { return (int)(v << (16 - k * 16)) >> 16; }
[RootSignature(RS)]
V vs(uint id : SV_VertexID) {
    uint4 a = vertices.Load4(id * 32), b = vertices.Load4(id * 32 + 16);
    float4 p = float4(asfloat(a.xyz), 1);
    float4 n = float4(half_of(a.w, 0), half_of(a.w, 1), half_of(b.x, 0), 0) / 32767.0;
    uint one = ((b.x >> 16) & 255) * 96, other = (b.x >> 24) * 96;
    float w = (b.y & 0xFFFF) / 65535.0;
    float4 now = mul(clip, float4(moved(one, p) * w + moved(other, p) * (1 - w), 1));
    float4 before = mul(prev_clip, float4(moved(one + 48, p) * w + moved(other + 48, p) * (1 - w), 1));
    V v;
    v.at = now + float4(jitter.xy * now.w, 0, 0);
    v.now = now.xyw;
    v.before = before.xyw;
    v.uv = asfloat(b.zw);
    v.look_of = uint2((b.y >> 16) & 255, b.y >> 24);
    // The source's light comes from where the camera looks from.
    v.facing = 0.5 - 0.5 * dot(normalize(moved(one, n) * w + moved(other, n) * (1 - w)), normalize(clip[3].xyz));
    v.lum = scene_luminance();
    return v;
}
float3 colour_at(uint at) {
    uint px = sheet.Load(at);
    return float3(px & 255, (px >> 8) & 255, (px >> 16) & 255) / 255.0;
}
// Bilinear, wrapping, in one level of a picture.
float3 level_at(uint base, int2 size, float2 uv) {
    float2 f = frac(uv) * size - 0.5;
    float2 lo = floor(f), t = f - lo;
    int2 a = ((int2)lo + size) % size, b = (a + 1) % size;
    float3 top = lerp(colour_at(base + (a.y * size.x + a.x) * 4), colour_at(base + (a.y * size.x + b.x) * 4), t.x);
    float3 bottom = lerp(colour_at(base + (b.y * size.x + a.x) * 4), colour_at(base + (b.y * size.x + b.x) * 4), t.x);
    return lerp(top, bottom, t.y);
}
float3 picture(uint which, float2 uv, float2 dx, float2 dy) {
    uint3 is = sheet.Load3(8 + which * 12);
    int2 size = int2(is.y & 0xFFFF, is.y >> 16);
    float texels = max(length(dx * size), length(dy * size));
    // Half a level sharper: the upscaling resolves more than the picture it is given.
    float level = clamp(log2(max(texels, 1e-4)) - 0.5, 0, is.z - 1);
    uint low = (uint)level, base = is.x;
    [loop] for (uint k = 0; k < low; k++) {
        base += size.x * size.y * 4;
        size = max(size >> 1, 1);
    }
    float3 c = level_at(base, size, uv);
    [branch] if (low + 1 < is.z && frac(level) > 0) c = lerp(c, level_at(base + size.x * size.y * 4, max(size >> 1, 1), uv), frac(level));
    return c;
}
float3 ramp(uint which, float facing) {
    uint base = sheet.Load(8 + sheet.Load(0) * 12 + which * 4);
    float f = saturate(facing) * 255;
    uint k = min((uint)f, 254);
    return lerp(colour_at(base + k * 4), colour_at(base + k * 4 + 4), f - k);
}
struct O { float4 colour : SV_Target0; float4 motion : SV_Target1; };
[RootSignature(RS)]
O ps(V v) {
    float2 dx = ddx(v.uv), dy = ddy(v.uv);
#ifdef READS_DEPTH
    if (v.at.z < title_depth.Load(int3(v.at.xy, 0))) discard;
#endif
    if (look.y < 1 && look.y <= frac(52.9829189 * frac(dot(floor(v.at.xy), float2(0.06711056, 0.00583715))) + look.z)) discard;
    // Both are the screen's colours: to light.
    float3 c = pow(saturate(picture(v.look_of.x, v.uv, dx, dy) - ramp(v.look_of.y, v.facing)), 2.2);
    O o;
    o.colour = float4(c * max(v.lum, 0.02) * look.x, 1);
    float2 now = v.now.xy / v.now.z, before = v.before.z > 0.05 ? v.before.xy / v.before.z : now;
    o.motion = float4((before - now) * float2(0.5, -0.5) * jitter.zw, 0, 1);
    return o;
}
"#;

/// How bright it is against a white surface in full light: as bright as he is in the sun (more, its gold goes white).
pub(crate) const GAIN: f32 = 0.65;

pub(crate) fn compile(entry: PCSTR, target: PCSTR, reads_depth: bool) -> Result<Vec<u8>, String> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    let macros = [D3D_SHADER_MACRO { Name: s!("READS_DEPTH"), Definition: s!("1") }, D3D_SHADER_MACRO::default()];
    // SAFETY: the source, names and macros live through the call; the out pointers are ours; the blobs' own bytes.
    unsafe {
        let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec();
        let made = D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("morphs"), if reads_depth { Some(macros.as_ptr()) } else { None }, None, entry, target, 0, 0, &mut code, Some(&mut errors));
        if let Err(e) = made {
            return Err(format!("{e}: {}", errors.as_ref().map(|b| String::from_utf8_lossy(&bytes(b)).into_owned()).unwrap_or_default()));
        }
        code.as_ref().map(bytes).ok_or_else(|| "no code".into())
    }
}

/// The shaders (vertex, pixel), compiled off the render thread by [`prepare`].
static CODE: std::sync::OnceLock<Result<(Vec<u8>, Vec<u8>), String>> = std::sync::OnceLock::new();

/// Reads the player's files and, if there is one, compiles the shaders: a fraction of a second, off the render thread.
pub(crate) fn prepare(reads_depth: bool) {
    if larp_modmenu::morphs::prepare() {
        CODE.get_or_init(|| Ok((compile(s!("vs"), s!("vs_5_1"), reads_depth)?, compile(s!("ps"), s!("ps_5_1"), reads_depth)?)));
    }
}

/// What was drawn at the upscaling before: its camera, its matrix, its models.
pub(crate) struct Before<'a> {
    pub(crate) camera: [f32; 3],
    pub(crate) clip: [[f32; 4]; 4],
    pub(crate) morphs: &'a [Morph],
}

/// A model on the card: its points, indices and sheet in one buffer, and the buffer it is copied from at the first
/// recording (kept: the list that copies it may still be in the air).
struct Loaded {
    model: &'static Model,
    buffer: ID3D12Resource,
    from: ID3D12Resource,
    bytes: u64,
    /// Where the indices and the sheet begin.
    at: [u64; 2],
    copied: bool,
}

pub(crate) struct Morphs {
    root: ID3D12RootSignature,
    pipelines: Vec<([DXGI_FORMAT; 3], ID3D12PipelineState)>,
    /// The constants and bones of [`SLOTS`] recordings.
    numbers: (ID3D12Resource, *mut u8),
    models: [Option<Loaded>; MORPHS.len()],
    turn: usize,
}

// SAFETY: D3D12 objects are free-threaded; the mapped numbers are only written under the caller's lock.
unsafe impl Send for Morphs {}

pub(crate) fn buffer_of(bytes: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    }
}

impl Loaded {
    fn new(host: &Host, model: &'static Model) -> Result<Loaded, String> {
        let at = [model.vertices.len() as u64, (model.vertices.len() + model.indices.len() * 4) as u64];
        let bytes = at[1] + model.sheet.len() as u64;
        let (from, to) = host.upload_buffer(crate::hostmem::Pool::Upload, bytes).ok_or("upload buffer not made")?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: a mapped upload buffer of the three parts' size; then a plain creation.
        unsafe {
            std::ptr::copy_nonoverlapping(model.vertices.as_ptr(), to, model.vertices.len());
            std::ptr::copy_nonoverlapping(model.indices.as_ptr().cast::<u8>(), to.add(at[0] as usize), model.indices.len() * 4);
            std::ptr::copy_nonoverlapping(model.sheet.as_ptr(), to.add(at[1] as usize), model.sheet.len());
            host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer_of(bytes), D3D12_RESOURCE_STATE_COPY_DEST, None, &mut buffer).map_err(|e| e.to_string())?;
        }
        Ok(Loaded { model, buffer: buffer.ok_or("no buffer")?, from, bytes, at, copied: false })
    }
}

impl Morphs {
    /// Made once the shaders are there (`Ok(None)` until then: the files not read yet, or none).
    pub(crate) fn new(host: &Host) -> Result<Option<Morphs>, String> {
        let Some(code) = CODE.get() else { return Ok(None) };
        let (vs, _) = code.as_ref().map_err(Clone::clone)?;
        Ok(Some(Morphs {
            // SAFETY: the shader's bytes, alive through the call.
            root: unsafe { host.device.CreateRootSignature(0, vs) }.map_err(|e| e.to_string())?,
            pipelines: Vec::new(),
            numbers: host.upload_buffer(crate::hostmem::Pool::Upload, (SLOTS * MOST * DRAW_BYTES) as u64).ok_or("buffer not made")?,
            models: [const { None }; MORPHS.len()],
            turn: 0,
        }))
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
                    DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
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
            // The colour's alpha is left as the title wrote it.
            desc.BlendState.RenderTarget[0].RenderTargetWriteMask = (D3D12_COLOR_WRITE_ENABLE_RED.0 | D3D12_COLOR_WRITE_ENABLE_GREEN.0 | D3D12_COLOR_WRITE_ENABLE_BLUE.0) as u8;
            desc.BlendState.RenderTarget[1].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            host.device.CreateGraphicsPipelineState(&desc).map_err(|e| e.to_string())?
        };
        self.pipelines.push((formats, made.clone()));
        Ok(made)
    }

    /// Records the models: the list has its render targets, its viewport and (for the plugin) its descriptor heap set;
    /// its root signature, pipeline and index buffer are ours after.
    pub(crate) fn record(&mut self, host: &Host, l: &ID3D12GraphicsCommandList, frame: &crate::cards::Frame, before: &Before, morphs: &[Morph]) -> Result<usize, String> {
        self.turn = (self.turn + 1) % SLOTS;
        let mut bound = false;
        let mut drawn = 0;
        for (k, m) in morphs.iter().take(MOST).enumerate() {
            let finite = m.rows.iter().flatten().all(|f| f.is_finite());
            let Some(model) = larp_modmenu::morphs::model(m.which).filter(|_| finite && m.strength > 0.0) else { continue };
            let Some(pose) = model.pose(m.step, m.time_s).filter(|p| p.groups != 0 && p.bones.len() <= MOST_BONES) else { continue };
            let pipeline = self.pipeline(host, frame.formats)?;
            let loaded = match &mut self.models[m.which as usize] {
                Some(l) => l,
                none => none.insert(Loaded::new(host, model)?),
            };
            // Where it was: the model of the same rank, unless it was not there.
            let was = before.morphs.get(k).filter(|b| b.which == m.which);
            let (was_pose, was_rows) = was.map_or_else(|| (pose.clone(), &m.rows), |b| (model.before((b.step, b.time_s), (m.step, m.time_s), &pose), &b.rows));
            let mut c = [0f32; CONSTANTS];
            c[0..16].copy_from_slice(frame.clip.as_flattened());
            c[16..32].copy_from_slice(before.clip.as_flattened());
            c[32..36].copy_from_slice(&[frame.jitter[0], frame.jitter[1], frame.size[0] as f32, frame.size[1] as f32]);
            c[36..40].copy_from_slice(&[frame.light * GAIN, m.strength, (self.turn as f32 * 0.618_034).fract(), 0.0]);
            c[40..44].copy_from_slice(&frame.copy.map_or([0.0; 4], |(_, pitch)| [pitch as f32, frame.size[0] as f32, frame.size[1] as f32, 1.0]));
            let mut rows = Vec::with_capacity(pose.bones.len() * BONE_BYTES / 4);
            for (now, was) in pose.bones.iter().zip(&was_pose.bones) {
                rows.extend_from_slice(placed(&m.rows, now, frame.camera).as_flattened());
                rows.extend_from_slice(placed(was_rows, was, before.camera).as_flattened());
            }
            let at = (self.turn * MOST + drawn) * DRAW_BYTES;
            // SAFETY: an open list; our buffers in the states named; the numbers written in a slot no list in the air
            // reads, the bones no more than it has room for.
            unsafe {
                let to = self.numbers.1.add(at);
                std::ptr::copy_nonoverlapping(c.as_ptr().cast::<u8>(), to, CONSTANTS * 4);
                std::ptr::copy_nonoverlapping(rows.as_ptr().cast::<u8>(), to.add(ROWS_AT), rows.len() * 4);
                if !loaded.copied {
                    loaded.copied = true;
                    l.CopyBufferRegion(&loaded.buffer, 0, &loaded.from, 0, loaded.bytes);
                    l.ResourceBarrier(&[crate::host::transition(&loaded.buffer, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE | D3D12_RESOURCE_STATE_INDEX_BUFFER)]);
                }
                if !bound {
                    bound = true;
                    l.SetGraphicsRootSignature(&self.root);
                    l.SetPipelineState(&pipeline);
                    l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    if let Some(depth) = frame.depth {
                        l.SetGraphicsRootDescriptorTable(5, depth);
                    }
                }
                let numbers = self.numbers.0.GetGPUVirtualAddress() + at as u64;
                let there = loaded.buffer.GetGPUVirtualAddress();
                l.SetGraphicsRootConstantBufferView(0, numbers);
                l.SetGraphicsRootShaderResourceView(1, there);
                l.SetGraphicsRootShaderResourceView(2, numbers + ROWS_AT as u64);
                // Without a copy, the model stands in (the shader reads no scene then).
                l.SetGraphicsRootShaderResourceView(3, frame.copy.map_or(there, |(b, _)| b.GetGPUVirtualAddress()));
                l.SetGraphicsRootShaderResourceView(4, there + loaded.at[1]);
                l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW {
                    BufferLocation: there + loaded.at[0],
                    SizeInBytes: (loaded.at[1] - loaded.at[0]) as u32,
                    Format: DXGI_FORMAT_R32_UINT,
                }));
                for (first, count) in (0..GROUPS).filter(|g| pose.groups >> g & 1 == 1).map(|g| loaded.model.groups[g]) {
                    if count > 0 {
                        l.DrawIndexedInstanced(count, 1, first, 0, 0);
                    }
                }
            }
            drawn += 1;
        }
        Ok(drawn)
    }
}

const _: () = assert!(VERTEX_BYTES == 32, "the vertex shader's stride");

