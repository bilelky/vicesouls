//! The fight's gauges and its techniques' panel on the picture the window shows: `larp_modmenu::hud::shapes` (rounded
//! boxes, button signs, letters) as blended quads, one instance each, in one draw. The letters are rasterised by Windows
//! from one of its own fonts as they are first needed and kept ([`Letters`]). Nothing is made until something is shown.

use std::collections::HashMap;

use larp_modmenu::hud::{Shape, Side};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{PCSTR, s, w};

use crate::host::Host;

const SOURCE: &str = r#"
cbuffer C : register(b0) { float2 size; uint wide; uint linear_out; };
struct Piece { float4 at; float4 how; float4 ink; };
StructuredBuffer<Piece> pieces : register(t0);
ByteAddressBuffer letters : register(t1);
struct V { float4 p : SV_Position; float2 px : PX; nointerpolation uint i : I; };
V vs(uint v : SV_VertexID, uint i : SV_InstanceID) {
    Piece q = pieces[i];
    // A pixel more all round for the soft edge, none for a letter.
    float more = q.how.x == 3.0 ? 0.0 : 1.0;
    float2 c = float2(v & 1, v >> 1);
    float2 px = q.at.xy - more + c * (q.at.zw + 2.0 * more);
    V o;
    o.px = px;
    o.p = float4(px.x / size.x * 2.0 - 1.0, 1.0 - px.y / size.y * 2.0, 0.0, 1.0);
    o.i = i;
    return o;
}
float segment(float2 p, float2 a, float2 b) {
    float2 ab = b - a;
    return length(p - a - ab * saturate(dot(p - a, ab) / dot(ab, ab)));
}
float4 ps(V v) : SV_Target {
    Piece q = pieces[v.i];
    float cover;
    if (q.how.x < 0.5) {
        // A rounded box, whole or its rim.
        float2 h = q.at.zw * 0.5;
        float2 d = abs(v.px - q.at.xy - h) - h + q.how.y;
        float far = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - q.how.y;
        if (q.how.z > 0.0) far = abs(far + q.how.z * 0.5) - q.how.z * 0.5;
        cover = saturate(0.5 - far);
    } else if (q.how.x < 2.5) {
        float2 a = q.at.xy, b = q.at.xy + q.at.zw;
        float far;
        if (q.how.x < 1.5) far = min(segment(v.px, a, b), segment(v.px, float2(b.x, a.y), float2(a.x, b.y)));
        else {
            float2 top = float2((a.x + b.x) * 0.5, a.y), r = b, l = float2(a.x, b.y);
            far = min(segment(v.px, top, r), min(segment(v.px, r, l), segment(v.px, l, top)));
        }
        cover = saturate(0.5 + q.how.z * 0.5 - far);
    } else if (q.how.x < 3.5) {
        uint2 t = uint2(floor(v.px - q.at.xy)) + uint2(q.how.yz);
        uint n = t.y * wide + t.x;
        cover = ((letters.Load(n & ~3u) >> (8 * (n & 3))) & 255) / 255.0;
    } else if (q.how.x < 4.5) {
        // A leaning box: how far inside its four sides, and the corner taken off at the bottom right.
        float2 p = v.px - q.at.xy;
        float w = q.at.z, h = q.at.w, lean = q.how.y, across = h / sqrt(h * h + lean * lean);
        float in_x = min(p.x - lean * (1.0 - p.y / h), w - lean * p.y / h - p.x) * across;
        float in_all = min(in_x, min(p.y, h - p.y));
        if (q.how.z > 0.0) in_all = min(in_all, ((w - lean - p.x) + (h - p.y) - q.how.z) * 0.7071);
        if (q.how.w > 0.0) in_all = q.how.w * 0.5 - abs(in_all - q.how.w * 0.5);
        cover = saturate(0.5 + in_all);
    } else if (q.how.x < 5.5) {
        // Dots on a slanted grid, larger to one side.
        float2 p = v.px - q.at.xy;
        float2 g = float2(p.x + p.y, p.x - p.y) * 0.7071 / q.how.y;
        float r = lerp(q.how.z, q.how.w, saturate(p.x / q.at.z)) * 0.72;
        cover = r > 0.02 ? saturate(0.5 + (r - length(frac(g) - 0.5)) * q.how.y) : 0.0;
        cover *= all(p >= 0.0) && all(p <= q.at.zw);
    } else if (q.how.x < 6.5) {
        // A triangle: its point to the right, or to the left.
        float2 p = v.px - q.at.xy;
        if (q.how.y < 0.5) p.x = q.at.z - p.x;
        float half_h = q.at.w * 0.5;
        float side = (half_h * (1.0 - p.x / q.at.z) - abs(p.y - half_h)) * q.at.z / sqrt(q.at.z * q.at.z + half_h * half_h);
        cover = saturate(0.5 + min(side, p.x));
    } else {
        float2 a = q.at.xy + q.at.zw * float2(0.0, 0.55), b = q.at.xy + q.at.zw * float2(0.36, 1.0), c = q.at.xy + q.at.zw * float2(1.0, 0.0);
        cover = saturate(0.5 + q.how.z * 0.5 - min(segment(v.px, a, b), segment(v.px, b, c)));
    }
    float3 c = linear_out ? pow(q.ink.rgb, 2.2) : q.ink.rgb;
    return float4(c, q.ink.a * cover);
}
"#;

fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>, String> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    // SAFETY: the source and names live through the call; the out pointers are ours.
    let r = unsafe { D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("vicesouls-hud"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors)) };
    // SAFETY: a blob's own bytes.
    let bytes = |b: &ID3DBlob| unsafe { std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec() };
    match (r, code) {
        (Ok(()), Some(c)) => Ok(bytes(&c)),
        (e, _) => Err(format!("{e:?}: {}", errors.map(|b| String::from_utf8_lossy(&bytes(&b)).into_owned()).unwrap_or_default())),
    }
}

/// A piece as the shader reads it: where; what it is (0 box, 1 cross, 2 triangle, 3 letter, 4 leaning box, 5 dots, 6 arrow, 7 tick) with its radius and thickness
/// or its place among the letters; its colour.
#[repr(C)]
#[derive(Clone, Copy)]
struct Piece {
    at: [f32; 4],
    how: [f32; 4],
    ink: [f32; 4],
}

/// The most pieces of one picture, and for how many pictures in flight.
const MOST: usize = 2_048;
pub const TURNS: usize = 8;
/// The letters' room: a picture of one byte a pixel.
const WIDE: usize = 1_024;
const HIGH: usize = 4_096;

#[derive(Clone, Copy)]
struct Letter {
    /// Its place in the room and its size; where it goes from the pen and up from the line; how far the pen goes.
    at: [u32; 2],
    size: [u32; 2],
    off: [i32; 2],
    step: f32,
}

/// The letters drawn so far, by their size in pixels.
struct Letters {
    room: ID3D12Resource,
    bytes: *mut u8,
    /// The next free place and how high its row is.
    next: [usize; 3],
    known: HashMap<(char, u32), Option<Letter>>,
    /// The mod's own letters, at a quarter of a pixel (`larp_modmenu::letters`).
    cut: HashMap<(char, u32, u8), Letter>,
    /// No place was left: all are drawn anew from the next picture on.
    full: bool,
    /// How high a capital is, by size.
    capitals: HashMap<u32, f32>,
}

impl Letters {
    fn new(host: &Host) -> Result<Letters, String> {
        let (room, bytes) = host.upload_buffer(crate::hostmem::Pool::Upload, (WIDE * HIGH) as u64).ok_or("no room for the letters")?;
        // SAFETY: the buffer just made, mapped.
        unsafe { std::ptr::write_bytes(bytes, 0, WIDE * HIGH) };
        Ok(Letters { room, bytes, next: [0, 0, 0], known: HashMap::new(), cut: HashMap::new(), full: false, capitals: HashMap::new() })
    }

    /// The letters of `text` at `size` not drawn yet, drawn by Windows; a letter it does not have, or past the room, is none.
    fn learn(&mut self, text: &str, size: u32) {
        let missing: Vec<char> = text.chars().chain(['H']).filter(|c| !self.known.contains_key(&(*c, size))).collect();
        if missing.is_empty() {
            return;
        }
        // SAFETY: a device context and a font of our own, let go of at the end; the glyph's bytes into room of the size asked.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let font = CreateFontW(-(size as i32), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, u32::from(VARIABLE_PITCH.0), w!("Bahnschrift Condensed"));
            let old = SelectObject(dc, font.into());
            let same = MAT2 { eM11: FIXED { fract: 0, value: 1 }, eM22: FIXED { fract: 0, value: 1 }, ..Default::default() };
            for c in missing {
                if self.known.contains_key(&(c, size)) {
                    continue;
                }
                let mut m = GLYPHMETRICS::default();
                let need = GetGlyphOutlineW(dc, c as u32, GGO_GRAY8_BITMAP, &mut m, 0, None, &same);
                if need == u32::MAX {
                    self.known.insert((c, size), None);
                    continue;
                }
                let mut grey = vec![0u8; need as usize];
                if need > 0 {
                    GetGlyphOutlineW(dc, c as u32, GGO_GRAY8_BITMAP, &mut m, need, Some(grey.as_mut_ptr().cast()), &same);
                }
                let (w, h) = if need > 0 { (m.gmBlackBoxX as usize, m.gmBlackBoxY as usize) } else { (0, 0) };
                // 65 levels.
                let pitch = w.next_multiple_of(4);
                let Some([x, y]) = self.keep(w, h, |i, j| (u32::from(grey[j * pitch + i]) * 255 / 64).min(255) as u8) else { continue };
                if c == 'H' {
                    self.capitals.insert(size, h as f32);
                }
                self.known.insert((c, size), Some(Letter { at: [x as u32, y as u32], size: [w as u32, h as u32], off: [m.gmptGlyphOrigin.x, m.gmptGlyphOrigin.y], step: f32::from(m.gmCellIncX) }));
            }
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteDC(dc);
        }
    }

    /// A letter's picture put where there is room; none: there is no more.
    fn keep(&mut self, w: usize, h: usize, of: impl Fn(usize, usize) -> u8) -> Option<[usize; 2]> {
        let [mut x, mut y, mut row] = self.next;
        if x + w + 1 > WIDE {
            (x, y, row) = (0, y + row + 1, 0);
        }
        if y + h > HIGH || w > WIDE {
            self.full = true;
            return None;
        }
        for j in 0..h {
            for i in 0..w {
                // SAFETY: within the room; its place is nobody's yet: no picture in flight reads it.
                unsafe { *self.bytes.add((y + j) * WIDE + x + i) = of(i, j) };
            }
        }
        self.next = [x + w + 1, y, row.max(h)];
        Some([x, y])
    }

    /// Before a picture: the room is emptied once it was full (many sizes seen), else letters would be missing for good.
    fn fresh(&mut self) {
        if std::mem::take(&mut self.full) {
            self.known.clear();
            self.cut.clear();
            self.next = [0; 3];
        }
    }

    /// `text` in the mod's own letters, `tall` high; those it does not have in Windows' font, as high.
    fn put_cut(&mut self, (x, y): (f32, f32), tall: u32, side: Side, text: &str, ink: [f32; 4], out: &mut Vec<Piece>) {
        use larp_modmenu::letters;
        let other = (tall as f32 / 0.7).round() as u32;
        let lacking: String = text.chars().filter(|c| !letters::has(*c)).collect();
        if !lacking.is_empty() {
            self.learn(&lacking, other);
        }
        let step = |known: &HashMap<(char, u32), Option<Letter>>, c: char| if letters::has(c) { letters::step(c, tall as f32) } else { known.get(&(c, other)).copied().flatten().map_or(0.0, |l| l.step) };
        let long = text.chars().map(|c| step(&self.known, c)).sum::<f32>() + (letters::LEAN - 0.05) * tall as f32;
        let mut pen = x - match side {
            Side::Left => 0.0,
            Side::Centre => long / 2.0,
            Side::Right => long,
        };
        let top = (y - tall as f32 / 2.0).round();
        for c in text.chars() {
            if !letters::has(c) {
                self.put((pen, y), other, Side::Left, c.encode_utf8(&mut [0; 4]), ink, out);
            } else if c != ' ' {
                let quarter = ((pen - pen.floor()) * 4.0) as u8;
                let key = (c, tall, quarter);
                if !self.cut.contains_key(&key)
                    && let Some(d) = letters::drawn(c, tall, f32::from(quarter) / 4.0)
                    && let Some([x, y]) = self.keep(d.size[0], d.size[1], |i, j| d.grey[j * d.size[0] + i])
                {
                    self.cut.insert(key, Letter { at: [x as u32, y as u32], size: d.size.map(|v| v as u32), off: d.off, step: 0.0 });
                }
                if let Some(l) = self.cut.get(&key) {
                    out.push(Piece { at: [pen.floor() + l.off[0] as f32, top + l.off[1] as f32, l.size[0] as f32, l.size[1] as f32], how: [3.0, l.at[0] as f32, l.at[1] as f32, 0.0], ink });
                }
            }
            pen += step(&self.known, c);
        }
    }

    fn put(&mut self, (x, y): (f32, f32), size: u32, side: Side, text: &str, ink: [f32; 4], out: &mut Vec<Piece>) {
        self.learn(text, size);
        let of = |c: char| self.known.get(&(c, size)).copied().flatten();
        let long: f32 = text.chars().filter_map(of).map(|l| l.step).sum();
        let mut pen = x - match side {
            Side::Left => 0.0,
            Side::Centre => long / 2.0,
            Side::Right => long,
        };
        let line = (y + self.capitals.get(&size).copied().unwrap_or(size as f32 * 0.7) / 2.0).round();
        for l in text.chars().filter_map(of) {
            if l.size[0] > 0 {
                out.push(Piece {
                    at: [pen.round() + l.off[0] as f32, line - l.off[1] as f32, l.size[0] as f32, l.size[1] as f32],
                    how: [3.0, l.at[0] as f32, l.at[1] as f32, 0.0],
                    ink,
                });
            }
            pen += l.step;
        }
    }
}

pub struct Hud {
    root: ID3D12RootSignature,
    code: (Vec<u8>, Vec<u8>),
    pipelines: Vec<(DXGI_FORMAT, ID3D12PipelineState)>,
    letters: Letters,
    pieces: Vec<(ID3D12Resource, *mut u8)>,
    list: Vec<Piece>,
}
// SAFETY: free-threaded D3D12 objects and mapped buffers, used by one thread at a time (the presenter's lock).
unsafe impl Send for Hud {}

impl Hud {
    pub fn new(host: &Host) -> Result<Hud, String> {
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 4 } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 0, RegisterSpace: 0 } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 1, RegisterSpace: 0 } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
        ];
        let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: params.len() as u32, pParameters: params.as_ptr(), ..Default::default() };
        let mut blob: Option<ID3DBlob> = None;
        // SAFETY: the descriptions live through the calls; the blob's own bytes.
        let root = unsafe {
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).map_err(|e| e.to_string())?;
            let b = blob.ok_or("no root signature")?;
            host.device.CreateRootSignature(0, std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize())).map_err(|e| e.to_string())?
        };
        let code = (compile(s!("vs"), s!("vs_5_1"))?, compile(s!("ps"), s!("ps_5_1"))?);
        let one = || host.upload_buffer(crate::hostmem::Pool::Upload, (MOST * size_of::<Piece>()) as u64).ok_or("no room for the pieces");
        Ok(Hud { root, code, pipelines: Vec::new(), letters: Letters::new(host)?, pieces: (0..TURNS).map(|_| one()).collect::<Result<_, _>>()?, list: Vec::with_capacity(MOST) })
    }

    fn pipeline(&mut self, host: &Host, format: DXGI_FORMAT) -> Result<ID3D12PipelineState, String> {
        if let Some(p) = self.pipelines.iter().find(|p| p.0 == format) {
            return Ok(p.1.clone());
        }
        let shader = |c: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: c.as_ptr().cast(), BytecodeLength: c.len() };
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            // SAFETY: borrowed for the call, never released by the description.
            pRootSignature: unsafe { std::mem::transmute_copy(&self.root) },
            VS: shader(&self.code.0),
            PS: shader(&self.code.1),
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
            SrcBlend: D3D12_BLEND_SRC_ALPHA,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ZERO,
            DestBlendAlpha: D3D12_BLEND_ONE,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        // SAFETY: everything the description points at lives through the call.
        let made: ID3D12PipelineState = unsafe { host.device.CreateGraphicsPipelineState(&desc) }.map_err(|e| e.to_string())?;
        self.pipelines.push((format, made.clone()));
        Ok(made)
    }

    /// `shapes` onto `back` (a render target of `format`), back to front; `turn`: which picture in flight this is.
    pub fn draw(&mut self, host: &Host, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, size: (u32, u32), format: DXGI_FORMAT, shapes: &[Shape], turn: usize) -> Result<usize, String> {
        let mut all = std::mem::take(&mut self.list);
        all.clear();
        self.letters.fresh();
        let ink = |i: [u8; 4]| i.map(|c| f32::from(c) / 255.0);
        for s in shapes {
            match s {
                Shape::Box { at, radius, rim, ink: i } => all.push(Piece { at: *at, how: [0.0, *radius, *rim, 0.0], ink: ink(*i) }),
                Shape::Cross { at, thick, ink: i } => all.push(Piece { at: *at, how: [1.0, 0.0, *thick, 0.0], ink: ink(*i) }),
                Shape::Triangle { at, thick, ink: i } => all.push(Piece { at: *at, how: [2.0, 0.0, *thick, 0.0], ink: ink(*i) }),
                Shape::Slab { at, lean, corner, rim, ink: i } => all.push(Piece { at: *at, how: [4.0, *lean, *corner, *rim], ink: ink(*i) }),
                Shape::Dots { at, step, sizes, ink: i } => all.push(Piece { at: *at, how: [5.0, *step, sizes[0], sizes[1]], ink: ink(*i) }),
                Shape::Arrow { at, right, ink: i } => all.push(Piece { at: *at, how: [6.0, f32::from(u8::from(*right)), 0.0, 0.0], ink: ink(*i) }),
                Shape::Tick { at, thick, ink: i } => all.push(Piece { at: *at, how: [7.0, 0.0, *thick, 0.0], ink: ink(*i) }),
                Shape::Text { x, y, size, side, text, cut: true, ink: i } => self.letters.put_cut((*x, *y), *size, *side, text, ink(*i), &mut all),
                Shape::Text { x, y, size, side, text, ink: i, .. } => self.letters.put((*x, *y), *size, *side, text, ink(*i), &mut all),
            }
        }
        all.truncate(MOST);
        let count = all.len();
        let (buffer, bytes) = &self.pieces[turn % TURNS];
        // SAFETY: room for MOST of them; the picture that read this turn's before is done (the presenter's fence).
        unsafe { std::ptr::copy_nonoverlapping(all.as_ptr().cast::<u8>(), *bytes, count * size_of::<Piece>()) };
        let buffer = buffer.clone();
        self.list = all;
        if count == 0 {
            return Ok(0);
        }
        let pipeline = self.pipeline(host, format)?;
        // SAFETY: an open list, live objects; `back` is in the render-target state (the caller's).
        unsafe {
            let view = host.rtv(3, Some(back), Some(&D3D12_RENDER_TARGET_VIEW_DESC { Format: format, ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() }));
            list.OMSetRenderTargets(1, Some(&view), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size.0 as f32, Height: size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 }]);
            list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: size.0 as i32, bottom: size.1 as i32 }]);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&pipeline);
            let linear = format == DXGI_FORMAT_R16G16B16A16_FLOAT;
            // The pictures of the test are blended as an eight or ten bits' window is.
            #[cfg(test)]
            let linear = linear && std::env::var_os("VICESOULS_HUD_LINEAR").is_some();
            let constants = [(size.0 as f32).to_bits(), (size.1 as f32).to_bits(), WIDE as u32, u32::from(linear)];
            list.SetGraphicsRoot32BitConstants(0, 4, constants.as_ptr().cast(), 0);
            list.SetGraphicsRootShaderResourceView(1, buffer.GetGPUVirtualAddress());
            list.SetGraphicsRootShaderResourceView(2, self.letters.room.GetGPUVirtualAddress());
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            list.DrawInstanced(4, count as u32, 0, 0);
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel and the gauges drawn on the machine's card over a plain picture; `VICESOULS_HUD_OUT` keeps it (a PPM file:
    /// width and height from `VICESOULS_HUD_SIZE`, 1920x1080 without).
    #[test]
    fn the_panel_is_drawn_whole() {
        let Some(gpu) = crate::testgpu::Gpu::new() else { return };
        let size = std::env::var("VICESOULS_HUD_SIZE").ok().and_then(|s| s.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap()))).unwrap_or((1920u32, 1080u32));
        let n = size.0.max(size.1);
        let format = DXGI_FORMAT_R16G16B16A16_FLOAT;
        let back = gpu.texture(n, format, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let host = Host::new(&gpu.device).unwrap();
        let mut hud = Hud::new(&host).expect("made");
        gpu.clear_colour(&back, format, [0.16, 0.2, 0.22, 1.0]);
        // `VICESOULS_HUD_FORM=<its name>=<its moveset's file>`: the panel of that form.
        let of = std::env::var("VICESOULS_HUD_FORM").ok().and_then(|v| v.split_once('=').map(|(n, f)| (n.to_owned(), std::fs::read_to_string(f).expect("a moveset"))));
        let signs = std::env::var("VICESOULS_HUD_SIGNS").ok();
        // `VICESOULS_HUD_CLOSED`: before its button is held; `VICESOULS_HUD_SKIN`: GOJO's or SUKUNA's own.
        let open = if std::env::var_os("VICESOULS_HUD_CLOSED").is_some() { 0.0 } else { 1.0 };
        if let Some(i) = std::env::var("VICESOULS_HUD_AT").ok().and_then(|v| v.parse().ok()) {
            larp_modmenu::features::set_goku_skin(true);
            larp_modmenu::features::set_goku_form(i);
        }
        // `VICESOULS_HUD_MENU=<folder>:<line>,<line>...[:<a notice>]`: the menu of L3 + R3, those lines gone into.
        let menu = std::env::var("VICESOULS_HUD_MENU").ok();
        let shapes = if let Some(m) = &menu {
            let mut parts = m.splitn(3, ':');
            let folder = parts.next().unwrap();
            let lines: Vec<usize> = parts.next().unwrap_or("0").split(',').map(|n| n.parse().unwrap()).collect();
            larp_modmenu::sample_menu(size.0, size.1, &lines, folder, signs.as_deref(), parts.next())
        } else { match std::env::var("VICESOULS_HUD_SKIN").as_deref() {
            Ok("gojo") => larp_modmenu::hud::sample_skin(size.0, size.1, signs.as_deref(), larp_modmenu::controls::Skin::Gojo, open),
            Ok("sukuna") => larp_modmenu::hud::sample_skin(size.0, size.1, signs.as_deref(), larp_modmenu::controls::Skin::Sukuna, open),
            _ => larp_modmenu::hud::sample_of(size.0, size.1, signs.as_deref(), std::env::var_os("VICESOULS_HUD_FREE").is_some(), of.as_ref().map(|(n, m)| (n.as_str(), m.as_str())), open),
        } };
        let mut shapes = shapes;
        // `VICESOULS_HUD_RIVAL=<its name>`: the gauges of the one he fights too.
        if let Ok(name) = std::env::var("VICESOULS_HUD_RIVAL") {
            shapes.extend(larp_modmenu::hud::sample_rival(size.0, size.1, &name));
        }
        let count = hud.draw(&host, &gpu.list, &back, size, format, &shapes, 0).expect("drawn");
        assert!(count > shapes.len(), "letters are pieces of their own: {count}");
        gpu.to_layout(&back, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        let all = gpu.read_rgba16f(&back);
        assert!(gpu.device_ok(), "{:?}", gpu.messages());
        let row = all.len() / n as usize;
        let at = |x: u32, y: u32| all[y as usize * row + x as usize];
        let changed = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y))).filter(|(x, y)| (at(*x, *y)[0] - 0.16).abs() + (at(*x, *y)[2] - 0.22).abs() > 0.01).count();
        let share = changed as f32 / (size.0 * size.1) as f32;
        assert!(if open == 0.0 { share > 0.0005 } else { (0.05..0.4).contains(&share) }, "{share} of the picture");
        if let Some(out) = std::env::var_os("VICESOULS_HUD_OUT") {
            let mut bytes = format!("P6\n{} {}\n255\n", size.0, size.1).into_bytes();
            for y in 0..size.1 {
                for x in 0..size.0 {
                    let p = at(x, y);
                    let end = if std::env::var_os("VICESOULS_HUD_LINEAR").is_some() { 1.0 / 2.2 } else { 1.0 };
                    bytes.extend([0, 1, 2].map(|c| (p[c].max(0.0).powf(end) * 255.0).min(255.0) as u8));
                }
            }
            std::fs::write(out, bytes).unwrap();
        }
    }
}
