//! Tests only: an effect filmed off the game, drawn by the plugin's own renderer on the machine's card: the player's
//! model playing his clips on a bare ground, the layered effects (`larp_modmenu::vfx`) about him, a plain tone curve.
//!
//! `VICESOULS_FILM` is a small text, one order a line: `<seconds> <word> <numbers or names>`
//!   `0 clip gk_base_guard loop`, `1 aura 8 1` (style, level), `2 peak 1`, `1 play ssj_charge body` (or `hands`,
//!   `ahead <m>`), `2 event fire|touch|land|stop`, `4 finish`, `0 camera <yaw> <pitch> <metres> <height>`,
//!   `0 goes <m/s>` (he runs forward), `0 look 1` (a model of the menu), `0 night`, `6 end`,
//!   `0 still 1` (the camera stays where it is). A clip with a path (a step) carries him along it.
//! `VICESOULS_FILM_OUT=<file.mp4>` (its pictures through ffmpeg), `VICESOULS_TEST_MODEL`, `LARP_GOKU_ANIMS`, `LARP_MOD_VFX`.

use super::*;
use larp_modmenu::vfx::{Arcs, Aura, Body, Event, Places, Play, Quad, View};
use larp_modmenu::{clips, vfx};

const N: u32 = 960;
const SIZE: [u32; 2] = [960, 540];

/// Where a film is shot: the card, the plugin's renderer, the picture and what ffmpeg is told.
struct Studio {
    gpu: crate::testgpu::Gpu,
    gojo: Gojo,
    place: Place,
    picture: ID3D12Resource,
    motion: ID3D12Resource,
    depth: ID3D12Resource,
    warm: ID3D12Resource,
    ffmpeg: std::process::Child,
    pipe: Option<std::process::ChildStdin>,
}

/// Where they fight: a road with its squares, houses on both sides, cars, and a sky, seen from where the scene's camera is and as
/// it is held (leaning too), with how deep each of it is for what we draw over.
struct Place {
    root: ID3D12RootSignature,
    state: ID3D12PipelineState,
    views: [ID3D12DescriptorHeap; 2],
}

const PLACE: &str = r#"
cbuffer Seen : register(b0) { float4 eye; float4 right; float4 up; float4 ahead; }
#define RS "RootConstants(num32BitConstants=16, b0)"
struct V { float4 at : SV_Position; float2 p : P; };
[RootSignature(RS)] V vs(uint i : SV_VertexID) {
    V v; v.p = float2(i == 1 ? 3 : -1, i == 2 ? 3 : -1); v.at = float4(v.p, 0.5, 1); return v;
}
float box(float3 o, float3 d, float3 c, float3 s, out float3 n) {
    float3 a = (c - s - o) / d, b = (c + s - o) / d, lo = min(a, b), hi = max(a, b);
    float t = max(max(lo.x, lo.y), lo.z), e = min(min(hi.x, hi.y), hi.z);
    n = -sign(d) * float3(t == lo.x, t == lo.y, t == lo.z);
    return t > 0 && t < e ? t : 1e9;
}
struct O { float4 colour : SV_Target0; float depth : SV_Depth; };
[RootSignature(RS)] O ps(V v) {
    float3 d = ahead.xyz + right.xyz * v.p.x + up.xyz * v.p.y, o = eye.xyz;
    d += (abs(d) < 1e-6) * 1e-6;
    bool night = eye.w > 0.5;
    float3 sky = night ? float3(0.004, 0.006, 0.012) : lerp(float3(0.42, 0.50, 0.58), float3(0.16, 0.33, 0.66), saturate(normalize(d).z * 1.6));
    float near_ = 1e9; float3 c = sky, n = float3(0, 0, 1);
    if (d.z < -1e-4 && o.z > 0) {
        near_ = -o.z / d.z;
        float2 g = o.xy + d.xy * near_;
        float2 w = fwidth(g) + 1e-4, line2 = smoothstep(0.03 + w, 0.03 - w * 0.2, abs(frac(g * 0.5 + 0.5) - 0.5) * 2);
        c = (abs(g.x) < 10.6 ? float3(0.13, 0.13, 0.14) : float3(0.30, 0.27, 0.22)) * (1 - 0.35 * max(line2.x, line2.y) * saturate(1 - near_ / 60));
        if (abs(g.x) < 0.12 && frac(g.y / 6) < 0.5) c = float3(0.7, 0.55, 0.1);
    }
    [loop] for (int k = 0; k < 18; k++) {
        float3 at, size, colour, m; float h = frac(k * 0.618);
        if (k < 12) { float side = k % 2 ? 1 : -1; size = float3(5, 6, 5 + 9 * h); at = float3(side * 17, (k / 2 - 2.5) * 17, size.z); colour = lerp(float3(0.55, 0.36, 0.28), float3(0.35, 0.5, 0.55), h); }
        else { float side = k % 2 ? 1 : -1; size = float3(0.95, 2.2, 0.72); at = float3(side * 9.2, (k - 12) * 9 - 21 + side, 0.72); colour = k % 3 == 0 ? float3(0.6, 0.05, 0.04) : k % 3 == 1 ? float3(0.05, 0.16, 0.5) : float3(0.6, 0.6, 0.6); }
        float t = box(o, d, at, size, m);
        if (t < near_) {
            near_ = t; n = m; c = colour;
            float3 q = o + d * t;
            if (k < 12 && abs(m.z) < 0.5) { float2 f = frac(float2(abs(m.x) > 0.5 ? q.y : q.x, q.z) * float2(0.5, 0.4)); if (all(f > 0.25) && all(f < 0.75)) c = night && frac(sin(dot(floor(q * 0.5), float3(3, 7, 11))) * 99) > 0.7 ? float3(1.2, 0.9, 0.4) : float3(0.06, 0.09, 0.12); }
        }
    }
    if (near_ < 1e8) {
        float light = 0.35 + 0.65 * saturate(dot(n, normalize(float3(0.5, -0.4, 0.8))));
        c *= night ? 0.06 : light;
        c = lerp(c, sky, saturate(near_ * length(d) / 260));
    }
    O r; r.colour = float4(c, 1); r.depth = near_ < 1e8 ? saturate(0.15 / near_) : 0; return r;
}
"#;

impl Place {
    fn new(gpu: &crate::testgpu::Gpu) -> Place {
        use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
        use windows::core::s;
        // SAFETY: a shader of ours compiled, and what draws it, on the test's own device.
        unsafe {
            let compile = |entry, target| {
                let (mut code, mut said) = (None, None);
                let done = D3DCompile(PLACE.as_ptr().cast(), PLACE.len(), s!("place"), None, None, entry, target, 0, 0, &mut code, Some(&mut said));
                let said = said.map(|b: windows::Win32::Graphics::Direct3D::ID3DBlob| String::from_utf8_lossy(std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize())).into_owned());
                assert!(done.is_ok(), "{said:?}");
                code.unwrap()
            };
            let (vs, ps) = (compile(s!("vs"), s!("vs_5_1")), compile(s!("ps"), s!("ps_5_1")));
            let bytes = |b: &windows::Win32::Graphics::Direct3D::ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize());
            let root: ID3D12RootSignature = gpu.device.CreateRootSignature(0, bytes(&vs)).unwrap();
            let code = |b: &windows::Win32::Graphics::Direct3D::ID3DBlob| D3D12_SHADER_BYTECODE { pShaderBytecode: b.GetBufferPointer(), BytecodeLength: b.GetBufferSize() };
            let mut d = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: code(&vs),
                PS: code(&ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, ..Default::default() },
                DepthStencilState: D3D12_DEPTH_STENCIL_DESC { DepthEnable: true.into(), DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL, DepthFunc: D3D12_COMPARISON_FUNC_ALWAYS, ..Default::default() },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                DSVFormat: DXGI_FORMAT_D32_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            d.RTVFormats[0] = DXGI_FORMAT_R16G16B16A16_FLOAT;
            d.BlendState.RenderTarget[0].RenderTargetWriteMask = 15;
            let state = gpu.device.CreateGraphicsPipelineState(&d).unwrap();
            let heap = |kind| gpu.device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: 1, ..Default::default() }).unwrap();
            Place { root, state, views: [heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV), heap(D3D12_DESCRIPTOR_HEAP_TYPE_DSV)] }
        }
    }

    fn draws(&self, gpu: &crate::testgpu::Gpu, picture: &ID3D12Resource, depth: &ID3D12Resource, scene: &larp_modmenu::scene::Scene, night: bool) {
        let [w, h] = SIZE;
        let [right, up, ahead] = larp_modmenu::scene::axes(scene.rotation);
        let half = (scene.fov.to_radians() * 0.5).tan();
        let row = |v: [f32; 3], k: f32, last: f32| [v[0] * k, v[1] * k, v[2] * k, last];
        let seen = [row(scene.camera, 1.0, f32::from(u8::from(night))), row(right, half * w as f32 / h as f32, 0.0), row(up, half, 0.0), row(ahead, 1.0, 0.0)];
        // SAFETY: an open list, the test's own textures in the states a drawing needs.
        unsafe {
            let (rtv, dsv) = (self.views[0].GetCPUDescriptorHandleForHeapStart(), self.views[1].GetCPUDescriptorHandleForHeapStart());
            gpu.device.CreateRenderTargetView(picture, Some(&D3D12_RENDER_TARGET_VIEW_DESC { Format: DXGI_FORMAT_R16G16B16A16_FLOAT, ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() }), rtv);
            gpu.device.CreateDepthStencilView(depth, Some(&D3D12_DEPTH_STENCIL_VIEW_DESC { Format: DXGI_FORMAT_D32_FLOAT, ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D, ..Default::default() }), dsv);
            let l = &gpu.list;
            l.SetGraphicsRootSignature(&self.root);
            l.SetPipelineState(&self.state);
            l.SetGraphicsRoot32BitConstants(0, 16, seen.as_ptr().cast(), 0);
            l.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            l.RSSetViewports(&[D3D12_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]);
            l.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }]);
            l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            l.DrawInstanced(3, 1, 0, 0);
        }
    }
}

impl Studio {
    fn new(out: &str) -> Studio {
        let gpu = crate::testgpu::Gpu::new().expect("a card with enhanced barriers");
        let gojo = Gojo::new(&gpu.device).expect("the model");
        let place = Place::new(&gpu);
        let [w, h] = SIZE;
        let picture = gpu.texture(N, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let motion = gpu.texture(N, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let depth = gpu.texture(N, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
        let warm = gpu.texture(4096, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let mut ffmpeg = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-r", "30", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "17", out])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg");
        let pipe = ffmpeg.stdin.take().unwrap();
        Studio { gpu, gojo, place, picture, motion, depth, warm, ffmpeg, pipe: Some(pipe) }
    }

    /// One picture of `scene` in its [`Place`] (the ground at the height 0).
    fn shoot(&mut self, scene: &larp_modmenu::scene::Scene, night: bool) {
        let [w, h] = SIZE;
        let shine = if night { 9.0 } else { 1.0 };
        self.gpu.clear_colour(&self.motion, DXGI_FORMAT_R16G16_FLOAT, [0.0; 4]);
        self.place.draws(&self.gpu, &self.picture, &self.depth, scene, night);
        for (r, from) in [(&self.picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET), (&self.motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET), (&self.depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE)] {
            self.gpu.to_layout(r, from, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        }
        self.gojo.record(&self.gpu.list, &Frame { picture: &self.picture, depth: &self.depth, motion: &self.motion, size: SIZE, jitter: [0.0, 0.0] }, scene).expect("recorded");
        self.gpu.to_layout(&self.picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        let colour = self.gpu.read_rgba16f(&self.picture);
        self.gpu.to_layout(&self.picture, D3D12_BARRIER_LAYOUT_COPY_SOURCE, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        self.gpu.to_layout(&self.motion, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        self.gpu.to_layout(&self.depth, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h as usize {
            for p in &colour[y * N as usize..y * N as usize + w as usize] {
                for c in &p[..3] {
                    let c = c * shine * 1.1;
                    let c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
                    rgb.push((c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
                }
            }
        }
        std::io::Write::write_all(self.pipe.as_mut().expect("open"), &rgb).unwrap();
    }

    /// What `scene` costs: microseconds to record it, and on the card (between two of its own clocks), the middle of several.
    fn costs(&mut self, scene: &larp_modmenu::scene::Scene) -> (f32, f32) {
        // SAFETY: a heap of two clocks and a buffer for them, read once the card is done with the list.
        unsafe {
            let mut heap: Option<ID3D12QueryHeap> = None;
            self.gpu.device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut heap).unwrap();
            let heap = heap.unwrap();
            let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 16, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() };
            let mut read: Option<ID3D12Resource> = None;
            self.gpu.device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut read).unwrap();
            let read = read.unwrap();
            let (mut cpu, mut card) = (Vec::new(), Vec::new());
            for _ in 0..24 {
                self.gpu.clear_colour(&self.picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.2, 0.2, 0.2, 1.0]);
                // A ground under them: the shadows and the lamps fall on it.
                let ground: Vec<_> = (0..N as i32).map(|y| (0, y, N as i32, y + 1, (0.05 * (y as f32 / SIZE[1] as f32 * 2.0 - 1.0)).clamp(0.0, 1.0))).collect();
                self.gpu.clear_depth(&self.depth, &ground);
                for (r, from) in [(&self.picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET), (&self.motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET), (&self.depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE)] {
                    self.gpu.to_layout(r, from, D3D12_BARRIER_LAYOUT_GENERIC_READ);
                }
                // The card is kept at work before: at rest its clocks are a fraction of those of a game.
                for _ in 0..400 {
                    self.gpu.clear_colour(&self.warm, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0; 4]);
                }
                self.gpu.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                let began = std::time::Instant::now();
                self.gojo.record(&self.gpu.list, &Frame { picture: &self.picture, depth: &self.depth, motion: &self.motion, size: SIZE, jitter: [0.0, 0.0] }, scene).expect("recorded");
                cpu.push(began.elapsed().as_secs_f32() * 1e6);
                self.gpu.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                self.gpu.list.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &read, 0);
                self.gpu.to_layout(&self.picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
                let _ = self.gpu.read_rgba16f(&self.picture);
                self.gpu.to_layout(&self.picture, D3D12_BARRIER_LAYOUT_COPY_SOURCE, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
                self.gpu.to_layout(&self.motion, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
                self.gpu.to_layout(&self.depth, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
                let mut p = std::ptr::null_mut();
                read.Map(0, None, Some(&mut p)).unwrap();
                let t = std::ptr::read(p as *const [u64; 2]);
                read.Unmap(0, None);
                card.push((t[1] - t[0]) as f32 * 1e6 / self.gpu.frequency() as f32);
            }
            let middle = |v: &mut Vec<f32>| {
                v.sort_by(f32::total_cmp);
                v[v.len() / 2]
            };
            (middle(&mut cpu), middle(&mut card))
        }
    }

    fn ends(mut self) {
        self.pipe.take();
        assert!(self.ffmpeg.wait().unwrap().success());
        assert!(self.gpu.device_ok(), "device removed");
        for m in self.gpu.messages().iter().take(8) {
            eprintln!("{m}");
        }
    }
}

/// The picture a fight is at, for the log of a film.
static PICTURE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The seconds of the film, as the log of the game has those of the session.
struct FilmTime;

impl tracing_subscriber::fmt::time::FormatTime for FilmTime {
    fn format_time(&self, w: &mut tracing_subscriber::fmt::format::Writer<'_>) -> std::fmt::Result {
        write!(w, "{:>9.3}", PICTURE.load(std::sync::atomic::Ordering::Relaxed) as f32 / 60.0)
    }
}

/// What the plugin would write in the game's log, written to `path` (`VICESOULS_DUEL_LOG`): a fight is measured without the game.
fn log_to(path: Option<String>) {
    let Some(file) = path.and_then(|p| std::fs::File::create(p).ok()) else { return };
    let _ = tracing_subscriber::fmt().with_writer(std::sync::Mutex::new(file)).with_ansi(false).with_target(false).with_timer(FilmTime).with_max_level(tracing::Level::INFO).try_init();
}

/// A fight filmed as the plugin runs it in the game (`modgame::arena`): its pass sixty times a second, the two drawn by the
/// plugin's renderer with their effects, the camera to their side. `VICESOULS_FILM_OUT`, `VICESOULS_TEST_MODEL` (in a folder
/// `characters/<one>/models`, GOKU's beside it), `VICESOULS_TEST_DUEL` (the DLL), `LARP_GOKU_ANIMS`, `LARP_MOD_VFX`,
/// `VICESOULS_DUEL` (`<form> <its form> <seconds> <from second> [his level] [its pilot] [its level] [side 0|1] [up to which
/// form it transforms] [which life]`; -1 for his level: he does what `VICESOULS_DUEL_ASKS` and `VICESOULS_DUEL_ROWS` say).
#[test]
#[ignore = "films a fight: needs VICESOULS_DUEL, VICESOULS_TEST_DUEL, VICESOULS_FILM_OUT, VICESOULS_TEST_MODEL, LARP_GOKU_ANIMS, LARP_MOD_VFX and ffmpeg"]
fn duel() {
    use crate::modgame::arena;
    let env = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("{n}"));
    // SAFETY (edition 2024): alone in its process, before anything reads it.
    unsafe { std::env::set_var("LARP_MOD_MENU", "1") };
    log_to(std::env::var("VICESOULS_DUEL_LOG").ok());
    crate::testgpu::models_on().expect("VICESOULS_TEST_MODEL");
    let says: Vec<f32> = env("VICESOULS_DUEL").split_whitespace().map(|w| w.parse().expect("a number")).collect();
    let of = |i: usize, or: f32| says.get(i).copied().unwrap_or(or);
    super::compile_now();
    crate::cards::prepare(true);
    crate::morphs::prepare(true);
    vfx::library().expect("LARP_MOD_VFX");
    crate::combat::start_at(std::path::Path::new(&env("VICESOULS_TEST_DUEL")));
    if std::env::var_os("VICESOULS_DUEL_BT3").is_some() {
        larp_modmenu::features::draws_bt3(true);
    }
    let (form, its, seconds, from) = (of(0, 0.0) as usize, of(1, 0.0) as i32, of(2, 20.0), of(3, 0.0));
    use larp_modmenu::battle;
    arena::enter(form, &[(battle::FORM, its), (battle::PILOT, of(5, 3.0) as i32 - 3), (battle::LEVEL, of(6, 2.0) as i32 - 1), (battle::UP_TO, of(8, 0.0) as i32), (battle::KI, i32::from(std::env::var("VICESOULS_DUEL_ASKS").is_ok_and(|a| a.contains(":i")))), (battle::LIFE, of(9, 2.0) as i32 - 2)], Some(of(4, 0.6)).filter(|l| *l >= 0.0), |_, _| 0.0);
    // A wall across the plain, so far along y.
    if let Some(y) = std::env::var("VICESOULS_DUEL_WALL").ok().and_then(|v| v.parse().ok()) {
        *arena::WALL.lock().unwrap() = y;
    }
    // His look is the one chosen when it is made.
    let mut studio = Studio::new(&env("VICESOULS_FILM_OUT"));
    // The clips are read by another thread: given the time before the first picture.
    let mut now = 10_000u64;
    let (mut eye, mut look) = (None::<[f32; 3]>, None::<[f32; 3]>);
    let mut said = String::new();
    // The techniques he asks, unplayed: `<second>:<slot> ...`.
    // With an `i` before the slot: the other's.
    let asks: Vec<(u32, u32, bool)> = std::env::var("VICESOULS_DUEL_ASKS").unwrap_or_default().split_whitespace().filter_map(|w| w.split_once(':')).map(|(t, s)| ((t.parse::<f32>().expect("a second") * 60.0) as u32, s.trim_start_matches('i').parse().expect("a slot"), s.starts_with('i'))).collect();
    // What he holds: `<from>-<to>:<buttons> ...`, the runtime's bits.
    let holds = std::env::var("VICESOULS_DUEL_HOLDS").unwrap_or_default();
    let holds: Vec<(f32, f32, u32)> = holds.split_whitespace().map(|w| {
        let (when, what) = w.split_once(':').expect("from-to:buttons");
        let (a, b) = when.split_once('-').expect("from-to");
        (a.parse().expect("from"), b.parse().expect("to"), what.parse().expect("buttons"))
    }).collect();
    // How often he presses, when two beams meet (a second).
    let presses: u32 = std::env::var("VICESOULS_DUEL_PRESSES").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    // Rows of blows with the end he asks of each: `<second>:<blows>:<stick x>,<stick y> ...`, the stick and the ki button
    // after that many (`...:<stick x>,<stick y>:strike`: the strike button, over and over, the side branches of a chain);
    // `<second>:fly` takes off.
    let rows = std::env::var("VICESOULS_DUEL_ROWS").unwrap_or_default();
    let rows: Vec<(u32, u32, f32, f32, bool)> = rows.split_whitespace().map(|w| {
        let (t, what) = w.split_once(':').expect("second:what");
        let at = (t.parse::<f32>().expect("a second") * 60.0) as u32;
        // `go`: INSTANT TRANSMISSION on its own command.
        let Some((blows, stick)) = what.split_once(':') else { return (at, 0, if what == "go" { 1.0 } else { 0.0 }, 0.0, false) };
        let (stick, strike) = stick.split_once(':').map_or((stick, false), |(s, b)| (s, b == "strike"));
        let (x, y) = stick.split_once(',').expect("x,y");
        (at, blows.parse().expect("blows"), x.parse().expect("x"), y.parse().expect("y"), strike)
    }).collect();
    // His steps aside: `<second>:<stick x>,<stick y> ...` (L2 + X with the stick that way).
    let dodges = std::env::var("VICESOULS_DUEL_DODGES").unwrap_or_default();
    let dodges: Vec<(u32, f32, f32)> = dodges.split_whitespace().map(|w| {
        let (t, stick) = w.split_once(':').expect("second:x,y");
        let (x, y) = stick.split_once(',').expect("x,y");
        ((t.parse::<f32>().expect("a second") * 60.0) as u32, x.parse().expect("x"), y.parse().expect("y"))
    }).collect();
    let (mut row, mut struck, mut last) = (None, 0, String::new());
    for n in 0..((from + seconds) * 60.0) as u32 {
        use larp_modmenu::{controls, features, remote};
        PICTURE.store(n, std::sync::atomic::Ordering::Relaxed);
        let mut flight = None;
        if let Some(&r) = rows.iter().find(|r| r.0 == n) {
            (row, struck) = (Some(r).filter(|r| r.1 > 0), 0);
            flight = (r.1 == 0).then_some(if r.2 > 0.0 { features::FunAction::GokuTeleport } else { features::FunAction::GokuFlight });
        }
        if let Some((at, blows, x, y, strike)) = row {
            let does = arena::clips_now()[0].clone().unwrap_or_default();
            if does != last && does.contains("_rush_") {
                struck += 1;
            }
            let ended = !strike && (struck > blows || struck == blows && does != last && !does.contains("_rush_")) || n > at + 240;
            last = does;
            if ended {
                features::noclip_sticks_in(0.0, 0.0, 0.0);
                row = None;
            } else if struck < blows && (n - at).is_multiple_of(12) {
                controls::press(remote::STRIKE);
            } else if struck == blows && n.is_multiple_of(6) {
                features::noclip_sticks_in(x, y, 0.0);
                controls::press(if strike { remote::STRIKE } else { remote::KI });
            }
        }
        if let Some(d) = dodges.iter().find(|d| (d.0..d.0 + 8).contains(&n)) {
            features::noclip_sticks_in(d.1, d.2, 0.0);
            if n == d.0 + 2 {
                controls::press(remote::DODGE);
            }
        } else if dodges.iter().any(|d| d.0 + 8 == n) {
            features::noclip_sticks_in(0.0, 0.0, 0.0);
        }
        for a in asks.iter().filter(|a| a.0 == n) {
            *if a.2 { &arena::ITS_ASK } else { &arena::ASKED }.lock().unwrap() = Some(a.1);
        }
        let t = n as f32 / 60.0;
        features::film_holds(holds.iter().filter(|h| (h.0..h.1).contains(&t)).fold(0, |a, h| a | h.2));
        if presses > 0 && n % (60 / presses) == 0 {
            arena::pushes(1);
        }
        now += if n % 3 == 2 { 16 } else { 17 };
        arena::pass_asking(now, flight);
        if n == 0 {
            std::thread::sleep(std::time::Duration::from_millis(1_500));
        }
        let line = arena::clips_now().map(|c| c.unwrap_or_default()).join("  |  ");
        let t = n as f32 / 60.0 - from;
        if t >= 0.0 && line != said {
            eprintln!("{t:6.2}  {line}  {}", larp_modmenu::hud::rival_seen().map_or(String::new(), |r| format!("{:.0}", r.life)));
            said = line;
        }
        let (a, b) = arena::places();
        let b = b.expect("the other");
        let d = [b[0] - a[0], b[1] - a[1]];
        let far = d[0].hypot(d[1]).max(0.01);
        // From the side of the line between them, far enough for both; never round at once.
        let mut side = [d[1] / far, -d[0] / far];
        if let Some(e) = eye
            && (e[0] - a[0]) * side[0] + (e[1] - a[1]) * side[1] < 0.0
        {
            side = side.map(|v| -v);
        }
        // `VICESOULS_DUEL_NEAR=<metres>`: close on him, to see what he holds and lets out.
        let near: Option<f32> = std::env::var("VICESOULS_DUEL_NEAR").ok().and_then(|v| v.parse().ok());
        let mid = if near.is_some() { [a[0], a[1], a[2] + 0.1] } else { [0, 1, 2].map(|i| (a[i] + b[i]) * 0.5) };
        let back = near.unwrap_or_else(|| (3.4 + 0.75 * far.max((a[2] - b[2]).abs() * 1.6)).min(22.0));
        let want = [mid[0] + side[0] * back + d[0] / far * 0.25 * back, mid[1] + side[1] * back + d[1] / far * 0.25 * back, (mid[2] + 0.5 + 0.06 * back).max(0.5)];
        let ease = |from: Option<[f32; 3]>, to: [f32; 3], k: f32| from.map_or(to, |f| [0, 1, 2].map(|i| f[i] + (to[i] - f[i]) * k));
        eye = Some(ease(eye, want, 0.07));
        look = Some(ease(look, mid, 0.16));
        if n % 2 == 0 && t >= 0.0 {
            let (e, l) = (eye.unwrap(), look.unwrap());
            let v = [0, 1, 2].map(|i| l[i] - e[i]);
            let rotation = [v[2].atan2(v[0].hypot(v[1])), 0.0, (-v[0]).atan2(v[1])];
            // A scene seen as its source shows it, unless the menu has it off.
            let (e, rotation, wide) = arena::scene_view().unwrap_or((e, rotation, 50.0));
            let mut scene = arena::picture(e, rotation, wide);
            // The title's frame, as the game counts them (60 a second here): what steps KURAMA's flames.
            scene.frame = n;
            // `VICESOULS_DUEL_BODIES`: what so many more bodies cost, at the first picture, then nothing is filmed.
            if let Ok(many) = std::env::var("VICESOULS_DUEL_BODIES") {
                for k in many.split_whitespace().map(|k| k.parse::<usize>().expect("how many")) {
                    let mut more = scene.clone();
                    // As many lamps as an attack has at its brightest.
                    let at = scene.puppets[0].1[0];
                    more.lights = (0..larp_modmenu::vfx::LIGHTS).map(|i| [at[0] + i as f32 * 0.5 - 2.0, at[1], at[2], 0.4, 2.0, 1.0, 0.4, 0.0]).collect();
                    let (one, how) = (scene.puppets[0], scene.puppets_turned.first().cloned().flatten());
                    for i in 0..k {
                        let mut b = one;
                        b.1.iter_mut().for_each(|p| p[0] += (i % 8) as f32 * 0.7 - 2.5);
                        b.1.iter_mut().for_each(|p| p[1] += (i / 8) as f32 * 0.9);
                        more.puppets.push(b);
                        more.puppets_turned.resize(more.puppets.len() - 1, None);
                        more.puppets_turned.push(how.clone());
                    }
                    let (cpu, card) = studio.costs(&more);
                    eprintln!("bodies {k:2}: recorded in {cpu:.0} us, drawn in {card:.0} us");
                }
                break;
            }
            studio.shoot(&scene, false);
        }
    }
    studio.ends();
    arena::leave(now);
    crate::combat::stop();
}

#[test]
#[ignore = "films an effect: needs VICESOULS_FILM, VICESOULS_FILM_OUT, VICESOULS_TEST_MODEL, LARP_GOKU_ANIMS, LARP_MOD_VFX and ffmpeg"]
fn film() {
    let env = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("{n}"));
    crate::testgpu::models_on().expect("VICESOULS_TEST_MODEL");
    // A model with nodes of its own plays its own turns (`larp_modmenu::nodes`).
    larp_modmenu::nodes::film(std::path::Path::new(&env("VICESOULS_TEST_MODEL")));
    let out = env("VICESOULS_FILM_OUT");
    let mut orders: Vec<(f32, Vec<String>)> = env("VICESOULS_FILM")
        .lines()
        .flat_map(|l| l.split(';'))
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut w = l.split_whitespace().map(str::to_owned);
            (w.next().unwrap().parse().unwrap(), w.collect())
        })
        .collect();
    orders.sort_by(|a, b| a.0.total_cmp(&b.0));
    super::compile_now();
    crate::cards::prepare(true);
    let library = vfx::library().expect("LARP_MOD_VFX");
    let mut studio = Studio::new(&out);
    let (mut yaw, mut pitch, mut far, mut high) = (150f32, -5f32, 4.5f32, 1.1f32);
    let (mut speed, mut x, mut night) = (0f32, 0f32, false);
    // To his right; the path he follows, since when, from where; where the camera stays.
    let (mut side, mut still) = (0f32, None::<f32>);
    let mut path: Option<(f32, f32, f32, Vec<[f32; 3]>)> = None;
    // The pose the title would have under what plays: a clip made for other bones, since when.
    let mut title: Option<(std::sync::Arc<clips::Clip>, f32)> = None;
    let mut aura: Option<Aura> = None;
    let (mut level, mut lit, mut peak) = (0f32, false, false);
    let (mut arcs, mut dash) = (false, false);
    // A moving model (which, its step, since when); whether he is out of sight.
    let (mut morph, mut gone) = (None::<(u32, u32, f32)>, false);
    let mut lightning = Arcs::new(&library.aura, 3).expect("its pictures");
    let mut plays: Vec<(Play, String, f32)> = Vec::new();
    let (mut fired, mut head) = (None::<f32>, 0f32);
    let (mut next, mut t, mut end) = (0, 0f32, orders.last().map_or(4.0, |o| o.0));
    let (mut most, mut took) = (0, std::time::Duration::ZERO);
    while t < end {
        let now = 10_000 + (t * 1000.0) as u64;
        while next < orders.len() && orders[next].0 <= t {
            let o = &orders[next].1;
            next += 1;
            let number = |i: usize| o.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            match o[0].as_str() {
                "clip" => {
                    let looped = o.get(2).is_some_and(|v| v == "loop");
                    assert!(clips::play_phase(&o[1], now, now, clips::Phase { speed: 1.0, looped, fade: 120, out: 200, planted: true }), "{}", o[1]);
                    let points = clips::clip(&o[1]).and_then(|c| {
                        let e = c.rotations.as_ref()?.events.iter().find(|e| e.kind == "path")?.payload.get("points")?.as_array()?.clone();
                        Some(e.iter().map(|p| [0, 1, 2].map(|i| p[i].as_float().unwrap_or_else(|| p[i].as_integer().unwrap() as f64) as f32)).collect())
                    });
                    path = points.map(|p| (t, side, x, p));
                }
                "title" => title = Some((clips::clip(&o[1]).unwrap_or_else(|| panic!("{}", o[1])), t)),
                "let" => clips::stop_in(now, number(1) as u64),
                "camera" => (yaw, pitch, far, high) = (number(1), number(2), number(3), number(4)),
                "goes" => speed = number(1),
                "still" => still = (number(1) > 0.0).then_some(x),
                "night" => night = true,
                "morph" => {
                    crate::morphs::prepare(true);
                    morph = (number(2) > 0.0).then_some((number(1) as u32, number(2) as u32, t));
                }
                "gone" => gone = number(1) > 0.0,
                "aura" => {
                    lit = number(2) > 0.0;
                    if lit {
                        level = number(2);
                    }
                    match &mut aura {
                        Some(a) => a.set_style(number(1) as usize),
                        None => aura = Aura::new(&library.aura, number(1) as usize, 7),
                    }
                }
                "arcs" => arcs = number(1) > 0.0,
                "dash" => dash = number(1) > 0.0,
                "moment" => {
                    let e = match o[2].as_str() {
                        "start" => Event::Start,
                        "fire" => Event::Fire,
                        "land" => Event::Land,
                        _ => Event::Stop,
                    };
                    plays.push((Play::moment(&library.effect(&o[1]).unwrap_or_else(|| panic!("{}", o[1])), e, 11, 0.5), "ahead".into(), number(3)));
                }
                "peak" => peak = number(1) > 0.0,
                "play" => plays.push((Play::new(&library.effect(&o[1]).unwrap_or_else(|| panic!("{}", o[1])), 11), o.get(2).cloned().unwrap_or_else(|| "body".into()), number(3))),
                "event" => {
                    let e = match o[1].as_str() {
                        "fire" => Event::Fire,
                        "touch" => Event::Touch,
                        "land" => Event::Land,
                        _ => Event::Stop,
                    };
                    if e == Event::Fire {
                        (fired, head) = (Some(t), 0.0);
                    }
                    for p in &mut plays {
                        p.0.signal(e);
                    }
                }
                "finish" => plays.iter_mut().for_each(|p| p.0.finish()),
                "end" => end = t,
                other => panic!("{other}"),
            }
        }
        // He plays his clip standing on z = 0.
        let d = clips::drawn(now);
        let under = title.as_ref().map(|(c, since)| c.at(((t - since) * 1000.0) % c.length().max(1) as f32));
        let shown = d.is_some();
        let d = d.unwrap_or_else(|| clips::Drawn { pose: under.expect("a clip"), weight: 0.0, world: None, planted: true });
        let mut joints = [[f32::NAN; 3]; larp_modmenu::scene::JOINTS.len()];
        joints.copy_from_slice(&d.pose);
        x += speed / 60.0 * 2.0;
        if let Some((since, right, ahead, points)) = &path {
            let f = (t - since) * 60.0;
            let i = points.partition_point(|p| p[0] <= f).clamp(1, points.len() - 1);
            let (a, b) = (points[i - 1], points[i]);
            let k = ((f - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
            (side, x) = (right + a[1] + (b[1] - a[1]) * k, ahead + a[2] + (b[2] - a[2]) * k);
            if f >= points[points.len() - 1][0] {
                path = None;
            }
        }
        let root = [side, x, 1.0];
        let turned = d.world.as_ref().map(|(world, share)| clips::turned(world, [0.0, 1.0], [root[0], root[1], root[2] + d.pose[0][2]], d.weight * share));
        for j in &mut joints {
            *j = [j[0] - d.pose[0][0] + side, j[1] - d.pose[0][1] + x, j[2] + 1.0];
        }
        let mut turned = turned;
        if let Some(u) = &under {
            // As `modgame::push_scene`: the clip over the title's pose, by its weight.
            let pose: larp_modmenu::clips::Skeleton = std::array::from_fn(|j| [u[j][0] - u[0][0] + side, u[j][1] - u[0][1] + x, u[j][2] + 1.0]);
            joints = pose;
            if shown {
                for k in 0..3 {
                    joints[0][k] += (root[k] - joints[0][k]) * d.weight;
                }
                let at = [joints[0][0], joints[0][1], joints[0][2] + d.pose[0][2]];
                turned = d.world.as_ref().map(|(world, share)| clips::turned(world, [0.0, 1.0], at, d.weight * share));
                if let Some(t) = &mut turned
                    && d.weight < 0.999
                {
                    t.over = Some(Box::new(pose));
                }
                clips::place(&mut joints, &d.pose, [0.0, 1.0], d.weight);
            }
        }
        let _ = larp_modmenu::scene::complete(&mut joints);
        let (a, e) = (yaw.to_radians(), pitch.to_radians());
        let ahead = [-a.sin() * e.cos(), a.cos() * e.cos(), e.sin()];
        let mut scene = larp_modmenu::scene::Scene {
            camera: [-ahead[0] * far, still.unwrap_or(x) - ahead[1] * far, high - ahead[2] * far],
            rotation: [e, 0.0, a],
            fov: 50.0,
            near: 0.15,
            skeletons: vec![joints],
            turned: vec![turned],
            // The place's own (`PLACE`).
            sun: [0.488, -0.390, 0.781, f32::from(u8::from(!night))],
            ..Default::default()
        };
        let view: View = scene.view();
        let mut quads: Vec<Quad> = Vec::new();
        let begun = Instant::now();
        let body = Body::of(&joints).expect("a body");
        if let Some(a) = &mut aura {
            for _ in 0..2 {
                a.step(1.0 / 60.0, &body, lit, level, peak);
                a.dash(1.0 / 60.0, dash);
            }
            a.draw(&view, 1.0, 1.0, &mut quads);
            vfx::dim(&mut quads, larp_modmenu::prefs::aura());
        }
        lightning.step(1.0 / 30.0, &body, arcs, peak);
        lightning.draw(&view, 1.0, &mut quads);
        let hands = clips::palm(&joints, true).zip(clips::palm(&joints, false)).map_or(joints[1], |((a, _), (b, _))| [0, 1, 2].map(|i| (a[i] + b[i]) * 0.5));
        if let Some(at) = fired {
            head = ((t - at) * 70.0).min(30.0);
        }
        for (p, whence, k) in &mut plays {
            let at = match whence.as_str() {
                "hands" => hands,
                "ahead" => [0.0, x + *k, 1.3],
                // A ball thrown: in his hands until it is fired, then 40 m a second.
                "thrown" => [hands[0], hands[1] + head * 0.6, hands[2]],
                _ => joints[0],
            };
            let mut places = Places::one(at, [0.0, 1.0, 0.0], 1.0);
            let tip = [hands[0], hands[1] + head, hands[2]];
            if whence == "hands" {
                (places.at[4], places.at[5]) = (tip, tip);
            }
            for _ in 0..2 {
                p.step(1.0 / 60.0, &places);
            }
            let before = quads.len();
            p.draw(&view, &mut quads);
            if whence == "body" {
                vfx::dim(&mut quads[before..], larp_modmenu::prefs::aura().powf(vfx::GATHERED));
            }
        }
        plays.retain(|p| !p.0.done());
        vfx::temper(&mut quads, scene.camera);
        vfx::sort(&mut quads, scene.camera);
        took = took.max(begun.elapsed());
        most = most.max(quads.len());
        scene.cards = quads;

        if let Some((which, step, since)) = morph {
            scene.morphs = vec![larp_modmenu::morphs::Morph { which, step, time_s: t - since, rows: larp_modmenu::morphs::upright([0.0, 0.0, 0.95], (0.0, 1.0)), strength: 1.0 }];
        }
        if gone {
            scene.skeletons.clear();
            scene.turned.clear();
        }
        studio.shoot(&scene, night);
        t += 1.0 / 30.0;
    }
    studio.ends();
    eprintln!("{out}: {most} squares at most, {:.2} ms at worst", took.as_secs_f32() * 1000.0);
}
