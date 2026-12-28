//! Step U3: GOJO SATORU drawn in the game's scene from the plugin: the patched-emulator mod's in-scene renderer
//! (`larp-gpu/src/inscene.rs`) carried over to the upscaler's call (`crate::ngx`). Same shader (taken from it at build
//! time, `build.rs`), same model code (`larp-gpu/src/skinned.rs`, included as is), same constants and draws; what
//! changes is what the emulator knew and the plugin does not:
//! - the textures' layouts: the picture and the motion vectors are taken from GENERIC_READ to RENDER_TARGET and back
//!   (what Vodka keeps them in before the upscaler, `crate::render`); the game's depth is not written but read
//!   (its layout is not known): the model has a depth of its own (cleared at each upscaling) for its own parts, and
//!   the pixel shader drops what the game's depth hides;
//! - the scene each upscaling shows is chosen where it is drawn (`larp_modmenu::scene::peek` by the jitter), as the
//!   emulator did before 05/12 (`LARP_MOD_MODELS_AT_DRAW=1`);
//! - the camera's planes: the game's near clip (`scene.near`) and a far plane of 10 km.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Interface, PCSTR, s};

use crate::host::{Host, transition};
use crate::skinned::{FIRE_BYTES, GLOW_STRIDE, MODEL_STRIDE, Posed, Shared, VERTEX_BYTES, Vmdl, actor_rows, fire_of, frames, shaded, views, with_frame};

const SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/inscene.hlsl"));

/// As inscene.rs.
const MOST_GUARDS: usize = 8;
const MOST_ORBS: usize = 448;
/// The draws of one recording at most: the characters, the glows, the rigid models (24) and the bodies of ours.
const MOST_EXTRAS: usize = MOST_PROPS + larp_modmenu::scene::PUPPETS;
/// The rigid models: SUKUNA's, and what the two who fight throw.
const MOST_PROPS: usize = 24;
const GLOW_TILE: u8 = 254;
const SLOTS: usize = 8;
const MOST_MODELS: usize = MOST_GUARDS + MOST_EXTRAS;
/// One picture's constants: the characters and the rigid models, whole, then the glows; those who throw a shadow, once more
/// (`crate::shade`).
const SLOT_BYTES: usize = MOST_MODELS * MODEL_STRIDE + MOST_ORBS * GLOW_STRIDE + (crate::shade::MOST + MOST_PROPS) * MODEL_STRIDE + crate::shade::BYTES + crate::lamps::BYTES;
const FAR: f32 = 10_000.0;

/// What one upscaling gives the model.
pub struct Frame<'a> {
    pub picture: &'a ID3D12Resource,
    pub depth: &'a ID3D12Resource,
    pub motion: &'a ID3D12Resource,
    pub size: [u32; 2],
    pub jitter: [f32; 2],
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>, String> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointers are ours.
    let r = unsafe { D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("vicesouls-gojo"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors)) };
    let text = |b: &ID3DBlob| unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize())).into_owned() };
    if let Err(e) = r {
        return Err(format!("{e}: {}", errors.as_ref().map(text).unwrap_or_default().trim_end()));
    }
    let code = code.ok_or("no code")?;
    // SAFETY: the blob's own bytes.
    Ok(unsafe { std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize()).to_vec() })
}

fn compile_both() -> Result<(Vec<u8>, Vec<u8>), String> {
    let vs = compile(s!("vs"), s!("vs_5_1")).map_err(|e| format!("vertex shader: {e}"))?;
    let ps = compile(s!("ps"), s!("ps_5_1")).map_err(|e| format!("pixel shader: {e}"))?;
    Ok((vs, ps))
}

type Parsed = (Vmdl, Vec<([[f32; 3]; 3], [f32; 3])>);

fn parse(path: &std::ffi::OsStr) -> Result<Parsed, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.to_string_lossy()))?;
    let mut model = Vmdl::parse(&bytes)?;
    model.add_smaller();
    let bind = frames(&model.joints, &model.segments).ok_or("the model's bind joints make no frames")?;
    Ok((model, bind))
}

fn upload(host: &Host, data: &[u8]) -> Result<ID3D12Resource, String> {
    let (res, ptr) = host.upload_buffer(crate::hostmem::Pool::Upload, data.len() as u64).ok_or("upload buffer not made")?;
    // SAFETY: a mapped upload buffer of this size.
    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len()) };
    Ok(res)
}

struct Look {
    model: Vmdl,
    bind: Vec<([[f32; 3]; 3], [f32; 3])>,
    vertices: ID3D12Resource,
    indices: ID3D12Resource,
    atlas: ID3D12Resource,
    /// Its vertices' flames (KURAMA's coat, 18/12; zeros for the others), the second vertex buffer.
    fire: ID3D12Resource,
}

impl Look {
    fn upload(host: &Host, (model, bind): Parsed) -> Result<Look, String> {
        let vertices = upload(host, &model.vertices)?;
        let index_bytes: Vec<u8> = model.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let indices = upload(host, &index_bytes)?;
        let atlas = upload(host, model.atlas.as_ref().map_or(&[255u8; 4][..], |a| &a.texels))?;
        let fire = upload(host, &fire_of(&model))?;
        Ok(Look { model, bind, vertices, indices, atlas, fire })
    }
}

/// inscene.rs's unit sphere for the glows.
fn sphere(rings: u32, sides: u32) -> (Vec<u8>, Vec<u32>) {
    let mut v = Vec::with_capacity(((rings + 1) * (sides + 1)) as usize * VERTEX_BYTES);
    for r in 0..=rings {
        let a = std::f32::consts::PI * r as f32 / rings as f32;
        for s in 0..=sides {
            let b = std::f32::consts::TAU * s as f32 / sides as f32;
            let n = [a.sin() * b.cos(), a.sin() * b.sin(), a.cos()];
            for x in n.iter().chain(n.iter()) {
                v.extend_from_slice(&x.to_le_bytes());
            }
            v.extend_from_slice(&[255, 255, 255, 255, 0, 0, 255, 0]);
            v.extend_from_slice(&[0u8; 8]);
            v.extend_from_slice(&[GLOW_TILE, 0, 0, 0]);
        }
    }
    let mut i = Vec::with_capacity((rings * sides * 6) as usize);
    for r in 0..rings {
        for s in 0..sides {
            let (a, b) = (r * (sides + 1) + s, (r + 1) * (sides + 1) + s);
            i.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    (v, i)
}

/// inscene.rs's settings.
fn light_scale() -> f32 {
    static LIGHT: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *LIGHT.get_or_init(|| std::env::var("LARP_MOD_MODEL_LIGHT").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0f32).clamp(0.05, 20.0))
        * (1.0 / (0.18 * 0.85))
}

fn glow_scale() -> f32 {
    static GLOW: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *GLOW.get_or_init(|| std::env::var("LARP_GOJO_GLOW").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0f32).clamp(0.05, 50.0))
}

fn halo(look: f32) -> f32 {
    use larp_modmenu::scene::*;
    if look == ORB_STOP || look == ORB_VOID || look == ORB_FLASH || look == ORB_STREAKS || look == ORB_LINES || look == ORB_BOLTS {
        1.0
    } else if look == ORB_ARC {
        1.6
    } else if look == ORB_SPRITE {
        1.5
    } else if look == ORB_BARRIER {
        1.15
    } else if look == ORB_RED {
        3.2
    } else if look == ORB_PURPLE {
        2.6
    } else if look == ORB_RING || look == ORB_SCORCH {
        1.3
    } else {
        2.1
    }
}

fn orb_rows(o: &[f32; larp_modmenu::scene::ORB_FLOATS], camera: [f32; 3], glow: f32) -> [f32; 20] {
    let (r, flat) = (o[3], if o[10] > 0.0 { o[10] } else { 1.0 });
    let reach = r * halo(o[8]);
    let axis = {
        let mut a = [o[12], o[13], o[14]];
        let mut l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if l <= 1e-4 && o[8] == larp_modmenu::scene::ORB_SPRITE {
            // A sprite with no axis faces the camera.
            a = [camera[0] - o[0], camera[1] - o[1], camera[2] - o[2]];
            l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        }
        if l > 1e-4 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 1.0] }
    };
    let other = if axis[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let u = {
        let c = cross(other, axis);
        let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        [c[0] / l, c[1] / l, c[2] / l]
    };
    let v = cross(axis, u);
    // A sprite's turn in its plane (its sixteenth float; 0 for every other look).
    let (u, v) = if o[8] == larp_modmenu::scene::ORB_SPRITE && o[15] != 0.0 {
        let (s, c) = o[15].sin_cos();
        ([u[0] * c + v[0] * s, u[1] * c + v[1] * s, u[2] * c + v[2] * s], [v[0] * c - u[0] * s, v[1] * c - u[1] * s, v[2] * c - u[2] * s])
    } else {
        (u, v)
    };
    let centre = [o[0] - camera[0], o[1] - camera[1], o[2] - camera[2]];
    let mut out = [0f32; 20];
    for k in 0..3 {
        out[k * 4..k * 4 + 4].copy_from_slice(&[u[k] * reach, v[k] * reach, axis[k] * reach * flat, centre[k]]);
    }
    out[12..16].copy_from_slice(&[o[4], o[5], o[6], if o[8] == larp_modmenu::scene::ORB_STOP { o[7] } else { o[7] * glow }]);
    out[16..20].copy_from_slice(&[o[8], o[9], r, o[11]]);
    out
}

/// Shaders and the launch look, prepared off the render thread (as inscene.rs's `warm`).
static SHADERS: std::sync::OnceLock<Result<(Vec<u8>, Vec<u8>), String>> = std::sync::OnceLock::new();
static FIRST_LOOK: Mutex<Option<(usize, Result<Parsed, String>)>> = Mutex::new(None);
static WARMING: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);
static GOJO: Mutex<Option<Gojo>> = Mutex::new(None);
/// [`make_ahead`] is at it.
static MAKING: AtomicBool = AtomicBool::new(false);
/// When an upscaler's call last reached [`draw`] with the model wanted and nothing failed (ms since [`START`]).
static LAST_DRAW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// Whether the model is drawn in the scene lately (an upscaler, DLSS or FSR, called within half a second): else it is
/// drawn over the finished picture at present (`present.rs`, the patched emulator's own fallback), without the game's
/// depth.
pub fn drew_lately() -> bool {
    let last = LAST_DRAW.load(Ordering::Relaxed);
    last != 0 && now_ms().saturating_sub(last) < 500
}

/// Whether the model is to be drawn: the mod menu's models on and a model named (as inscene.rs).
pub fn wanted() -> bool {
    larp_modmenu::scene::enabled() && larp_modmenu::characters::first_model().is_some() && !FAILED.load(Ordering::Relaxed)
}

pub fn warm() {
    if WARMING.load(Ordering::Relaxed) || !wanted() || WARMING.swap(true, Ordering::Relaxed) {
        return;
    }
    let work = || {
        let started = Instant::now();
        let look = larp_modmenu::features::gojo_look();
        let path = if look == 0 { larp_modmenu::characters::first_model() } else { larp_modmenu::features::gojo_look_path(look) };
        if let Some(path) = path {
            *FIRST_LOOK.lock().unwrap_or_else(|e| e.into_inner()) = Some((look, parse(&path)));
        }
        let code = compile_both();
        if let Err(e) = &code {
            crate::log::line(&format!("gojo: shaders not compiled: {e}"));
        }
        let _ = SHADERS.set(code);
        if crate::shade::wanted() {
            let _ = crate::shade::compiled();
        }
        if crate::lamps::wanted() {
            let _ = crate::lamps::compiled();
        }
        crate::cards::prepare(true);
        crate::morphs::prepare(true);
        crate::log::line(&format!("gojo: prepared off the render thread in {} ms (look {look})", started.elapsed().as_millis()));
    };
    if std::thread::Builder::new().name("vicesouls-gojo-warm".into()).spawn(work).is_err() {
        let _ = SHADERS.set(compile_both());
    }
}

struct Gojo {
    host: Host,
    root: ID3D12RootSignature,
    vs: Vec<u8>,
    ps: Vec<u8>,
    pipelines: Vec<([DXGI_FORMAT; 2], ID3D12PipelineState, ID3D12PipelineState)>,
    model: Vmdl,
    bind: Vec<([[f32; 3]; 3], [f32; 3])>,
    vertices: ID3D12Resource,
    indices: ID3D12Resource,
    /// The look's flames, the second vertex buffer.
    fire: ID3D12Resource,
    orb: (ID3D12Resource, ID3D12Resource, u32, u32),
    /// Its flames: none (zeros).
    orb_fire: ID3D12Resource,
    /// The sprite sheet (`larp_modmenu::sprites`), bound in the atlas's place while the glows are drawn.
    sprites: Option<ID3D12Resource>,
    /// SUKUNA's rigid models (`larp_modmenu::props`), loaded when first asked for.
    props: std::collections::HashMap<u32, Option<Look>>,
    /// The puppets of the recording before (their joints, for the motion written).
    prev_puppets: Vec<(u32, [[f32; 3]; larp_modmenu::scene::JOINTS.len()])>,
    prev_puppets_turned: Vec<Option<larp_modmenu::scene::Turned>>,
    atlas: ID3D12Resource,
    constants: (ID3D12Resource, *mut u8),
    copy: Option<(ID3D12Resource, (u32, u32), u32)>,
    /// The model's own depth (D32, reversed, cleared to 0 at each upscaling), kept in DEPTH_WRITE.
    depth: Option<(ID3D12Resource, [u32; 2])>,
    /// The game depth's views, one per upscaling in flight and more.
    srv: ID3D12DescriptorHeap,
    srv_step: u32,
    /// What tells our bodies to the game's depth.
    deep: Option<crate::deep::Deep>,
    /// The shadows they throw (`Err`: said once, never drawn).
    shade: Option<Result<crate::shade::Shade, ()>>,
    lamps: Option<Result<crate::lamps::Lamps, ()>>,
    turn: usize,
    previous: Option<([f32; 3], [[f32; 4]; 4], Vec<[[f32; 3]; larp_modmenu::scene::JOINTS.len()]>, Vec<Option<larp_modmenu::scene::Turned>>)>,
    previous_orbs: Vec<[f32; larp_modmenu::scene::ORB_FLOATS]>,
    look: usize,
    others: Vec<(usize, Option<Look>)>,
    reading: Option<(usize, std::thread::JoinHandle<Result<Parsed, String>>)>,
    /// The layered effects' squares (`larp-gpu/src/cards.rs`), made at the first scene that has some.
    cards: Option<crate::cards::Cards>,
    /// The models with a motion of their own (`larp-gpu/src/morphs.rs`), and those of the recording before.
    morphs: Option<crate::morphs::Morphs>,
    previous_morphs: Vec<larp_modmenu::morphs::Morph>,
}
// SAFETY: D3D12 objects are free-threaded; the mapped constants are only written under [`GOJO`]'s lock.
unsafe impl Send for Gojo {}

impl Gojo {
    fn new(device: &ID3D12Device) -> Result<Gojo, String> {
        let host = Host::new(device).map_err(|e| e.to_string())?;
        let mut look = larp_modmenu::features::gojo_look();
        let first = larp_modmenu::characters::first_model().ok_or("no model of ours installed")?;
        let mut others = Vec::new();
        let ready = FIRST_LOOK.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|(at, _)| *at == look);
        let path = if look == 0 { Some(first.clone()) } else { larp_modmenu::features::gojo_look_path(look) };
        let chosen = match ready {
            Some((_, parsed)) => Some(parsed.and_then(|p| Look::upload(&host, p))),
            None => path.map(|p| parse(&p).and_then(|p| Look::upload(&host, p))),
        };
        let loaded = match chosen {
            Some(Ok(l)) => l,
            Some(Err(e)) if look != 0 => {
                crate::log::line(&format!("gojo: look {look} not loaded ({e}); the first one instead"));
                others.push((look, None));
                look = 0;
                Look::upload(&host, parse(&first)?)?
            }
            Some(Err(e)) => return Err(e),
            None => {
                look = 0;
                Look::upload(&host, parse(&first)?)?
            }
        };
        let Look { model, bind, vertices, indices, atlas, fire } = loaded;
        let (vs, ps) = SHADERS.get().ok_or("shaders not compiled yet")?.clone()?;
        let (ov, oi) = sphere(16, 24);
        let oib: Vec<u8> = oi.iter().flat_map(|i| i.to_le_bytes()).collect();
        let orb = (upload(&host, &ov)?, upload(&host, &oib)?, ov.len() as u32, oi.len() as u32);
        let orb_fire = upload(&host, &vec![0u8; (ov.len() / VERTEX_BYTES).max(1) * FIRE_BYTES])?;
        let constants = host.upload_buffer(crate::hostmem::Pool::Upload, (SLOTS * SLOT_BYTES) as u64).ok_or("constant buffer not made")?;
        // SAFETY: the vertex shader's bytes; plain creations.
        let (root, srv, srv_step) = unsafe {
            let root: ID3D12RootSignature = device.CreateRootSignature(0, &vs).map_err(|e| e.to_string())?;
            let srv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    // The game's depth, ours, then the shadows' two and the lamps' two.
                    NumDescriptors: 6 * SLOTS as u32,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| e.to_string())?;
            (root, srv, device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV))
        };
        let sprites = larp_modmenu::sprites::sheet().and_then(|s| upload(&host, &s.bytes).ok());
        Ok(Gojo {
            host,
            root,
            vs,
            ps,
            pipelines: Vec::new(),
            model,
            bind,
            vertices,
            indices,
            fire,
            orb,
            orb_fire,
            sprites,
            props: Default::default(),
            prev_puppets: Vec::new(),
            prev_puppets_turned: Vec::new(),
            atlas,
            constants,
            copy: None,
            depth: None,
            srv,
            srv_step,
            deep: None,
            shade: None,
            lamps: None,
            turn: 0,
            previous: None,
            previous_orbs: Vec::new(),
            look,
            others,
            reading: None,
            cards: None,
            morphs: None,
            previous_morphs: Vec::new(),
        })
    }

    /// The pipelines for these formats, the effects' too, before a picture needs them ([`make_ahead`]). What fails here is
    /// tried again, and told, where it is drawn.
    fn ahead(&mut self, formats: [DXGI_FORMAT; 2]) {
        let _ = self.pipeline(formats);
        if let Some(s) = self.shade() {
            let _ = s.pipeline(formats[0]);
        }
        if let Some(Ok(l)) = &mut self.lamps {
            let _ = l.pipeline(formats[0]);
        }
        let three = [formats[0], formats[1], DXGI_FORMAT_D32_FLOAT];
        crate::cards::prepare(true);
        self.cards = crate::cards::Cards::new(&self.host).ok().flatten();
        if let Some(c) = &mut self.cards {
            let _ = c.ahead(&self.host, three);
        }
        crate::morphs::prepare(true);
        self.morphs = crate::morphs::Morphs::new(&self.host).ok().flatten();
        if let Some(m) = &mut self.morphs {
            let _ = m.ahead(&self.host, three);
        }
    }

    /// VISAGE GOJO: the look the menu asks for (inscene.rs's `follow_look`).
    fn follow_look(&mut self) {
        if self.reading.as_ref().is_some_and(|(_, t)| t.is_finished())
            && let Some((at, thread)) = self.reading.take()
        {
            let loaded = thread.join().unwrap_or_else(|_| Err("the reading thread panicked".into())).and_then(|p| Look::upload(&self.host, p));
            if let Err(e) = &loaded {
                crate::log::line(&format!("gojo: look {at} not loaded ({e}); the current one kept"));
            }
            self.others.push((at, loaded.ok()));
        }
        let want = larp_modmenu::features::gojo_look();
        if want == self.look {
            // The other forms read while nothing is asked for, one after the other.
            static PICTURES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
            if self.reading.is_none()
                && PICTURES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 90 == 0
                && let Some(next) = larp_modmenu::features::looks_ahead().into_iter().find(|l| *l != self.look && !self.others.iter().any(|o| o.0 == *l))
                && let Some(path) = larp_modmenu::features::gojo_look_path(next)
                && let Ok(t) = std::thread::Builder::new().name("vicesouls-gojo-look".into()).spawn(move || parse(&path))
            {
                self.reading = Some((next, t));
            }
            return;
        }
        let Some(at) = self.others.iter().position(|(i, _)| *i == want) else {
            if self.reading.is_none() {
                let path = if want == 0 { larp_modmenu::characters::first_model() } else { larp_modmenu::features::gojo_look_path(want) };
                if let Some(path) = path {
                    match std::thread::Builder::new().name("vicesouls-gojo-look".into()).spawn(move || parse(&path)) {
                        Ok(t) => self.reading = Some((want, t)),
                        Err(_) => self.others.push((want, None)),
                    }
                }
            }
            return;
        };
        let Some(next) = self.others[at].1.take() else { return };
        let before = Look {
            model: std::mem::replace(&mut self.model, next.model),
            bind: std::mem::replace(&mut self.bind, next.bind),
            vertices: std::mem::replace(&mut self.vertices, next.vertices),
            indices: std::mem::replace(&mut self.indices, next.indices),
            atlas: std::mem::replace(&mut self.atlas, next.atlas),
            fire: std::mem::replace(&mut self.fire, next.fire),
        };
        self.others[at] = (self.look, Some(before));
        crate::log::line(&format!("gojo: look {} -> {want}", self.look));
        self.look = want;
    }

    fn shade(&mut self) -> Option<&mut crate::shade::Shade> {
        self.shade.as_mut().and_then(|s| s.as_mut().ok())
    }

    /// The model's and the glows' pipelines for these picture and motion formats (inscene.rs's, with our depth).
    fn pipeline(&mut self, formats: [DXGI_FORMAT; 2]) -> Result<(ID3D12PipelineState, ID3D12PipelineState), String> {
        if let Some((_, p, g)) = self.pipelines.iter().find(|(f, _, _)| *f == formats) {
            return Ok((p.clone(), g.clone()));
        }
        let element = |name: PCSTR, format: DXGI_FORMAT, offset: u32| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: name,
            SemanticIndex: 0,
            Format: format,
            InputSlot: 0,
            AlignedByteOffset: offset,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        };
        let layout = [
            element(s!("POSITION"), DXGI_FORMAT_R32G32B32_FLOAT, 0),
            element(s!("NORMAL"), DXGI_FORMAT_R32G32B32_FLOAT, 12),
            element(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, 24),
            element(s!("BLENDINDICES"), DXGI_FORMAT_R8G8_UINT, 28),
            element(s!("BLENDWEIGHT"), DXGI_FORMAT_R8G8_UNORM, 30),
            element(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, 32),
            element(s!("TILE"), DXGI_FORMAT_R8G8B8A8_UINT, 40),
            // The second buffer: the flames (`FIRE_BYTES` a vertex; inscene.rs's).
            D3D12_INPUT_ELEMENT_DESC { InputSlot: 1, SemanticIndex: 1, ..element(s!("TEXCOORD"), DXGI_FORMAT_R16G16_FLOAT, 0) },
            D3D12_INPUT_ELEMENT_DESC { InputSlot: 1, ..element(s!("FIRE"), DXGI_FORMAT_R8G8B8A8_UINT, 4) },
        ];
        let make = |glowing: bool, thrown: bool| -> Result<ID3D12PipelineState, String> {
            // SAFETY: the shaders' bytes and the layout, alive through the call.
            unsafe {
                let code = |b: &Vec<u8>| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
                let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&self.root),
                    VS: code(&self.vs),
                    PS: code(&self.ps),
                    SampleMask: u32::MAX,
                    RasterizerState: D3D12_RASTERIZER_DESC {
                        FillMode: D3D12_FILL_MODE_SOLID,
                        CullMode: D3D12_CULL_MODE_NONE,
                        DepthClipEnable: true.into(),
                        ..Default::default()
                    },
                    DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                        DepthEnable: true.into(),
                        DepthWriteMask: if glowing { D3D12_DEPTH_WRITE_MASK_ZERO } else { D3D12_DEPTH_WRITE_MASK_ALL },
                        DepthFunc: D3D12_COMPARISON_FUNC_GREATER_EQUAL,
                        ..Default::default()
                    },
                    InputLayout: D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: layout.as_ptr(), NumElements: layout.len() as u32 },
                    PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                    NumRenderTargets: 2,
                    DSVFormat: DXGI_FORMAT_D32_FLOAT,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    ..Default::default()
                };
                desc.RTVFormats[0] = formats[0];
                desc.RTVFormats[1] = formats[1];
                desc.BlendState.RenderTarget[0].RenderTargetWriteMask =
                    (D3D12_COLOR_WRITE_ENABLE_RED.0 | D3D12_COLOR_WRITE_ENABLE_GREEN.0 | D3D12_COLOR_WRITE_ENABLE_BLUE.0) as u8;
                desc.BlendState.RenderTarget[1].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
                desc.BlendState.IndependentBlendEnable = true.into();
                if glowing {
                    let first = desc.BlendState.RenderTarget[0];
                    let blend = |src: D3D12_BLEND, dest: D3D12_BLEND| D3D12_RENDER_TARGET_BLEND_DESC {
                        BlendEnable: true.into(),
                        SrcBlend: src,
                        DestBlend: dest,
                        BlendOp: D3D12_BLEND_OP_ADD,
                        SrcBlendAlpha: D3D12_BLEND_ZERO,
                        DestBlendAlpha: D3D12_BLEND_ONE,
                        BlendOpAlpha: D3D12_BLEND_OP_ADD,
                        ..first
                    };
                    desc.BlendState.RenderTarget[0] = blend(D3D12_BLEND_ONE, D3D12_BLEND_INV_SRC_ALPHA);
                    let mask = desc.BlendState.RenderTarget[1].RenderTargetWriteMask;
                    desc.BlendState.RenderTarget[1] =
                        D3D12_RENDER_TARGET_BLEND_DESC { RenderTargetWriteMask: mask, ..blend(D3D12_BLEND_SRC_ALPHA, D3D12_BLEND_INV_SRC_ALPHA) };
                }
                if thrown {
                    // As the sun sees it: where it is alone, nearest first, nothing of it cut by the ends of its square's depth.
                    desc.PS = Default::default();
                    desc.NumRenderTargets = 0;
                    desc.RTVFormats[..2].fill(DXGI_FORMAT_UNKNOWN);
                    desc.RasterizerState.DepthClipEnable = false.into();
                    desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS;
                }
                self.host.device.CreateGraphicsPipelineState(&desc).map_err(|e| e.to_string())
            }
        };
        if self.shade.is_none() && crate::shade::wanted() {
            let made = make(false, true).and_then(|bodies| crate::shade::Shade::new(&self.host, bodies));
            self.shade = Some(made.map_err(|e| crate::log::line(&format!("gojo: no shadows: {e}"))));
        }
        if self.lamps.is_none() && crate::lamps::wanted() {
            self.lamps = Some(crate::lamps::Lamps::new(&self.host).map_err(|e| crate::log::line(&format!("gojo: the effects light nothing: {e}"))));
        }
        let (pso, glow) = (make(false, false)?, make(true, false)?);
        self.pipelines.push((formats, pso.clone(), glow.clone()));
        Ok((pso, glow))
    }

    fn copy_buffer(&mut self, size: (u32, u32)) -> Option<(ID3D12Resource, u32)> {
        if let Some((b, s, pitch)) = &self.copy
            && *s == size
        {
            return Some((b.clone(), *pitch));
        }
        let pitch = (size.0 * 8).next_multiple_of(256);
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: u64::from(pitch) * u64::from(size.1),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: a buffer of ours, kept in COPY_DEST between upscalings.
        unsafe { self.host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made).ok()? };
        let made = made?;
        self.copy = Some((made.clone(), size, pitch));
        Some((made, pitch))
    }

    fn own_depth(&mut self, size: [u32; 2]) -> Result<ID3D12Resource, String> {
        if let Some((d, s)) = &self.depth
            && *s == size
        {
            return Ok(d.clone());
        }
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(size[0]),
            Height: size[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            // (Read back too, to tell the game's: `crate::deep`.)
            Format: DXGI_FORMAT_R32_TYPELESS,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
            ..Default::default()
        };
        let clear = D3D12_CLEAR_VALUE {
            Format: DXGI_FORMAT_D32_FLOAT,
            Anonymous: D3D12_CLEAR_VALUE_0 { DepthStencil: D3D12_DEPTH_STENCIL_VALUE { Depth: 0.0, Stencil: 0 } },
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: a texture of ours, kept in DEPTH_WRITE.
        unsafe {
            self.host
                .device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_DEPTH_WRITE, Some(&clear), &mut made)
                .map_err(|e| e.to_string())?;
        }
        let made = made.ok_or("no depth made")?;
        self.depth = Some((made.clone(), size));
        Ok(made)
    }

    fn record(&mut self, list: &ID3D12GraphicsCommandList, frame: &Frame, scene: &larp_modmenu::scene::Scene) -> Result<usize, String> {
        // SUKUNA's props asked for the first time: their files read and uploaded here (once each; none: not drawn).
        for id in scene.props.iter().map(|p| &p.0).chain(scene.puppets.iter().map(|p| &p.0)) {
            if !self.props.contains_key(id) {
                let loaded = larp_modmenu::props::path(*id).and_then(|p| parse(p.as_os_str()).and_then(|x| Look::upload(&self.host, x)).map_err(|err| crate::log::line(&format!("gojo: prop {id} not loaded: {err}"))).ok());
                self.props.insert(*id, loaded);
            }
        }
        let [width, height] = frame.size;
        if width == 0 || height == 0 {
            return Err("an empty render size".into());
        }
        // SAFETY: live resources the upscaler is given.
        let (pd, md, dd) = unsafe { (frame.picture.GetDesc(), frame.motion.GetDesc(), frame.depth.GetDesc()) };
        let formats = [crate::render::target_view(pd.Format), crate::render::target_view(md.Format)];
        if formats.contains(&DXGI_FORMAT_UNKNOWN) {
            return Err(format!("picture format {} or motion format {} not drawn into", pd.Format.0, md.Format.0));
        }
        let depth_srv = crate::render::depth_view(dd.Format).ok_or_else(|| format!("the depth's format {} is not read", dd.Format.0))?;
        let list7 = list.cast::<ID3D12GraphicsCommandList7>().map_err(|e| e.to_string())?;
        let (pso, glow_pso) = self.pipeline(formats)?;
        let own_depth = self.own_depth([width, height])?;

        let aspect = width as f32 / height as f32;
        let clip = larp_modmenu::scene::clip_matrix_range(scene, aspect, scene.near, FAR);
        let (prev_camera, prev_clip, prev_skeletons, prev_turned) = match &self.previous {
            Some((c, m, s, t)) => (*c, *m, s.clone(), t.clone()),
            None => (scene.camera, clip, scene.skeletons.clone(), scene.turned.clone()),
        };
        let jitter = [2.0 * frame.jitter[0] / width as f32, -2.0 * frame.jitter[1] / height as f32];
        let atlas = self.model.atlas.as_ref();
        let look = [light_scale(), atlas.map_or(1.0, |a| a.size()), atlas.map_or(1.0, |a| a.across()), shaded(&self.model)];
        // The picture's copy, for the scene's brightness (8-byte colour only; GENERIC_READ holds the copy's read).
        let copy = if formats[0] == DXGI_FORMAT_R16G16B16A16_FLOAT { self.copy_buffer((width, height)) } else { None };
        let copied = copy.as_ref().map_or([0.0; 4], |(_, pitch)| [*pitch as f32, width as f32, height as f32, 1.0]);
        self.turn = (self.turn + 1) % SLOTS;
        let shared = Shared { clip, prev_clip, jitter: [jitter[0], jitter[1], width as f32, height as f32], copied };
        // Where the next draw's constants go.
        let mut free = self.turn * SLOT_BYTES;
        let mut drawn = 0;
        let mut bodies = 0;
        // SAFETY: an open list before the upscaler's commands; the picture and motion vectors moved to RENDER_TARGET and
        // back; our buffers and depth in the states named; constants written in a slot no list in the air reads.
        unsafe {
            if let Some((buffer, pitch)) = &copy {
                let src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(frame.picture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(buffer),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: 0,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: formats[0], Width: width, Height: height, Depth: 1, RowPitch: *pitch },
                        },
                    },
                };
                let area = D3D12_BOX { left: 0, top: 0, front: 0, right: width, bottom: height, back: 1 };
                list.CopyTextureRegion(&dst, 0, 0, 0, &src, Some(&area));
                list.ResourceBarrier(&[transition(buffer, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE)]);
            }
            let to = [crate::render::picture_barrier(frame.picture, true), crate::render::picture_barrier(frame.motion, true)];
            list7.Barrier(&[D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: 2, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: to.as_ptr() } }]);

            let rtvs = [
                self.host.rtv(0, Some(frame.picture), Some(&D3D12_RENDER_TARGET_VIEW_DESC { Format: formats[0], ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() })),
                self.host.rtv(1, Some(frame.motion), Some(&D3D12_RENDER_TARGET_VIEW_DESC { Format: formats[1], ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D, ..Default::default() })),
            ];
            let depth_as = |format: DXGI_FORMAT, flags: D3D12_DSV_FLAGS| D3D12_DEPTH_STENCIL_VIEW_DESC { Format: format, ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D, Flags: flags, ..Default::default() };
            let dsv = self.host.dsv(&own_depth, Some(&depth_as(DXGI_FORMAT_D32_FLOAT, D3D12_DSV_FLAG_NONE)));
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0.0, 0, None);
            let mut cpu = self.srv.GetCPUDescriptorHandleForHeapStart();
            cpu.ptr += self.turn * self.srv_step as usize;
            let mut gpu = self.srv.GetGPUDescriptorHandleForHeapStart();
            gpu.ptr += (self.turn * self.srv_step as usize) as u64;
            self.host.device.CreateShaderResourceView(
                frame.depth,
                Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: depth_srv,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
                }),
                cpu,
            );
            let l = list;
            l.SetDescriptorHeaps(&[Some(self.srv.clone())]);
            l.OMSetRenderTargets(2, Some(rtvs.as_ptr()), false, Some(&dsv));
            l.RSSetViewports(&[D3D12_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() }]);
            l.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }]);
            // What time stopped is seen through, first of all: the title's picture alone is seen so, and what is ours is drawn
            // over it with its own colours (one only, whatever its place in the list and the number of the others).
            let still = scene.orbs.iter().find(|o| o[8] == larp_modmenu::scene::ORB_STOP && o.iter().all(|f| f.is_finite()) && o[3] > 0.0);
            if let Some(o) = still {
                l.SetGraphicsRootSignature(&self.root);
                l.SetPipelineState(&glow_pso);
                l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                l.IASetVertexBuffers(0, Some(&views(&self.orb.0, &self.orb_fire, self.orb.2 as usize)));
                l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: self.orb.1.GetGPUVirtualAddress(), SizeInBytes: self.orb.3 * 4, Format: DXGI_FORMAT_R32_UINT }));
                l.SetGraphicsRootShaderResourceView(1, self.atlas.GetGPUVirtualAddress());
                l.SetGraphicsRootShaderResourceView(2, copy.as_ref().map_or(self.atlas.GetGPUVirtualAddress(), |(b, _)| b.GetGPUVirtualAddress()));
                l.SetGraphicsRootDescriptorTable(3, gpu);
                let c = shared.glow(look, &orb_rows(o, scene.camera, 1.0), &orb_rows(o, prev_camera, 1.0));
                let at = free;
                free += GLOW_STRIDE;
                std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                l.SetGraphicsRootConstantBufferView(0, self.constants.0.GetGPUVirtualAddress() + at as u64);
                l.DrawIndexedInstanced(self.orb.3, 1, 0, 0, 0);
                drawn += 1;
            }
            // Whom it holds takes the world's colours (`of_its_time`), where the picture could be read.
            let chilled = |at: [f32; 3]| {
                let (far, [.., all]) = (still.map_or(f32::MAX, |o| (0..3).map(|i| (at[i] - o[i]).powi(2)).sum::<f32>().sqrt()), shared.copied);
                // Its share of the world's colours, and whether they are turned round where it is.
                let its = still.filter(|o| far < o[5]).map_or(0.0, |o| 0.5 * o[7].clamp(0.0, 1.0) + if far < o[6] { 126.0 } else { 0.0 });
                Shared { clip: shared.clip, prev_clip: shared.prev_clip, jitter: shared.jitter, copied: [shared.copied[0], shared.copied[1], shared.copied[2], all * (1.0 + its)] }
            };
            // Before all that is bound below: they bind their own.
            if !scene.morphs.is_empty() {
                let shown = crate::cards::Frame {
                    clip,
                    camera: scene.camera,
                    jitter,
                    size: [width, height],
                    light: light_scale(),
                    copy: copy.as_ref().map(|(b, pitch)| (b, *pitch)),
                    depth: Some(gpu),
                    formats: [formats[0], formats[1], DXGI_FORMAT_D32_FLOAT],
                };
                let before = crate::morphs::Before { camera: prev_camera, clip: prev_clip, morphs: &self.previous_morphs };
                let done = match &mut self.morphs {
                    Some(m) => m.record(&self.host, l, &shown, &before, &scene.morphs),
                    none => crate::morphs::Morphs::new(&self.host).map(|m| {
                        *none = m;
                        0
                    }),
                };
                if let Err(e) = done {
                    static TOLD: AtomicBool = AtomicBool::new(false);
                    if !TOLD.swap(true, Ordering::Relaxed) {
                        crate::log::line(&format!("gojo: the moving models are not drawn: {e}"));
                    }
                }
            }
            // The characters: the title's skeletons with the look chosen, then the puppets (Mahoraga), each with its own
            // model (its buffers bound in the look's place).
            let mut actors = Vec::new();
            // Not while the look chosen is still being read (the player, 11/12: GOJO shown on the black screen and in
            // the pause menu with SKIN SUKUNA on).
            let ready = larp_modmenu::features::gojo_look() == self.look;
            for (k, s) in scene.skeletons.iter().take(if ready { MOST_GUARDS } else { 0 }).enumerate() {
                let turned = scene.turned.get(k).and_then(|t| t.as_ref());
                let before = prev_skeletons.get(k).map_or((s, turned), |b| (b, prev_turned.get(k).and_then(|t| t.as_ref())));
                actors.push((None, (s, turned), before, k == 0 && scene.held & 1 != 0));
            }
            for (k, (id, s)) in scene.puppets.iter().enumerate().take(larp_modmenu::scene::PUPPETS) {
                if let Some(Some(own)) = self.props.get(id) {
                    let turned = scene.puppets_turned.get(k).and_then(|t| t.as_ref());
                    let before = self.prev_puppets.get(k).filter(|p| p.0 == *id).map_or((s, turned), |p| (&p.1, self.prev_puppets_turned.get(k).and_then(|t| t.as_ref())));
                    actors.push((Some(own), (s, turned), before, scene.held.checked_shr(k as u32 + 1).is_some_and(|b| b & 1 != 0)));
                }
            }
            // Each as it stands, now and at the picture before.
            let actors: Vec<_> = (actors.into_iter().enumerate())
                .filter_map(|(who, (own, skeleton, before, held))| {
                    let (model, bind) = own.map_or((&self.model, &self.bind), |o: &Look| (&o.model, &o.bind));
                    let rows = actor_rows(
                        model,
                        bind,
                        Posed { joints: skeleton.0, turned: skeleton.1, camera: scene.camera },
                        Posed { joints: before.0, turned: before.1, camera: prev_camera },
                    )?;
                    Some((who, own, skeleton, held, rows))
                })
                .collect();
            // The shadows they throw on the game's world, before any of them is drawn.
            let sun = scene.sun;
            if let Some(Ok(shade)) = &mut self.shade
                && sun[..3] != [0.0; 3]
                && !actors.is_empty()
            {
                let way = [sun[0], sun[1], sun[2]];
                let sights: Vec<_> = (actors.iter())
                    .filter_map(|a| Some((crate::shade::Sight::of(&a.1.map_or(&self.model, |o| &o.model).vertices, &a.4.rows, way)?, a)))
                    .take(crate::shade::MOST)
                    .collect();
                // The sun behind a cloud or a wall, or under the ground: only what they keep from the ground beside them.
                if sun[3] > 0.0 {
                    let map = self.host.dsv(&shade.map, Some(&depth_as(DXGI_FORMAT_D32_FLOAT, D3D12_DSV_FLAG_NONE)));
                    l.ResourceBarrier(&[transition(&shade.map, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE)]);
                    l.ClearDepthStencilView(map, D3D12_CLEAR_FLAG_DEPTH, 1.0, 0, None);
                    l.OMSetRenderTargets(0, None, false, Some(&map));
                    l.SetGraphicsRootSignature(&self.root);
                    l.SetPipelineState(&shade.bodies);
                    l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    l.SetGraphicsRootShaderResourceView(1, self.atlas.GetGPUVirtualAddress());
                    l.SetGraphicsRootShaderResourceView(2, self.atlas.GetGPUVirtualAddress());
                    l.SetGraphicsRootDescriptorTable(3, gpu);
                    let mut left = MOST_PROPS;
                    for (k, (sight, (_, own, skeleton, _, rows))) in sights.iter().enumerate() {
                        let [x, y] = crate::shade::square(k);
                        let side = crate::shade::SIDE;
                        l.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: x as f32, TopLeftY: y as f32, Width: side as f32, Height: side as f32, MaxDepth: 1.0, ..Default::default() }]);
                        l.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: x as i32, top: y as i32, right: (x + side) as i32, bottom: (y + side) as i32 }]);
                        let its = Shared { clip: sight.clip, prev_clip: sight.clip, jitter: [0.0, 0.0, side as f32, side as f32], copied: [0.0; 4] };
                        let (model, bind, vertices, indices, fire) = match own {
                            Some(o) => (&o.model, &o.bind, &o.vertices, &o.indices, &o.fire),
                            None => (&self.model, &self.bind, &self.vertices, &self.indices, &self.fire),
                        };
                        let mut put = |c: &[f32]| {
                            let at = free;
                            free += MODEL_STRIDE;
                            std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                            l.SetGraphicsRootConstantBufferView(0, self.constants.0.GetGPUVirtualAddress() + at as u64);
                        };
                        l.IASetVertexBuffers(0, Some(&views(vertices, fire, model.vertices.len())));
                        l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: indices.GetGPUVirtualAddress(), SizeInBytes: (model.indices.len() * 4) as u32, Format: DXGI_FORMAT_R32_UINT }));
                        put(&its.character([0.0; 4], model, bind, rows));
                        for (first, count) in model.parts(skeleton.1.map(|t| t.face).unwrap_or_default()) {
                            l.DrawIndexedInstanced(count, 1, first, 0, 0);
                        }
                        // What he holds.
                        for (id, m) in &scene.props {
                            let off = [0, 1, 2].map(|i| m[i][3] - scene.camera[i] - sight.centre[i]);
                            let Some(Some(prop)) = self.props.get(id) else { continue };
                            if left == 0 || off.iter().map(|c| c * c).sum::<f32>().sqrt() > sight.radius {
                                continue;
                            }
                            left -= 1;
                            l.IASetVertexBuffers(0, Some(&views(&prop.vertices, &prop.fire, prop.model.vertices.len())));
                            l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: prop.indices.GetGPUVirtualAddress(), SizeInBytes: (prop.model.indices.len() * 4) as u32, Format: DXGI_FORMAT_R32_UINT }));
                            put(&its.prop([0.0; 4], m, scene.camera, scene.camera));
                            l.DrawIndexedInstanced(prop.model.indices.len() as u32, 1, 0, 0, 0);
                        }
                    }
                    l.ResourceBarrier(&[transition(&shade.map, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE)]);
                    l.RSSetViewports(&[D3D12_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() }]);
                    l.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }]);
                }
                let bodies: Vec<(crate::shade::Sight, &[[f32; 3]])> = sights.iter().map(|(s, a)| (*s, &a.2.0[..])).collect();
                let c = crate::shade::constants(&clip, jitter, [width as f32, height as f32], scene.camera, sun, &bodies);
                let at = free;
                free += crate::shade::BYTES;
                std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                // The game's depth and the map, side by side.
                let step = (2 * SLOTS + 2 * self.turn) * self.srv_step as usize;
                let (mut cpu, mut seen) = (self.srv.GetCPUDescriptorHandleForHeapStart(), self.srv.GetGPUDescriptorHandleForHeapStart());
                cpu.ptr += step;
                seen.ptr += step as u64;
                for (resource, format) in [(frame.depth, depth_srv), (&shade.map, DXGI_FORMAT_R32_FLOAT)] {
                    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                        Format: format,
                        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
                    };
                    self.host.device.CreateShaderResourceView(resource, Some(&view), cpu);
                    cpu.ptr += self.srv_step as usize;
                }
                let told = shade.record(l, rtvs[0], formats[0], self.constants.0.GetGPUVirtualAddress() + at as u64, seen);
                static TOLD: AtomicBool = AtomicBool::new(false);
                if !TOLD.swap(true, Ordering::Relaxed) {
                    crate::log::line(&match told {
                        Ok(()) => format!("gojo: they throw a shadow ({} of them, the sun {way:.2?}, {:.2} of it)", bodies.len(), sun[3]),
                        Err(e) => format!("gojo: no shadows: {e}"),
                    });
                }
                let dsv = self.host.dsv(&own_depth, Some(&depth_as(DXGI_FORMAT_D32_FLOAT, D3D12_DSV_FLAG_NONE)));
                l.OMSetRenderTargets(2, Some(rtvs.as_ptr()), false, Some(&dsv));
            }
            l.SetGraphicsRootSignature(&self.root);
            l.SetPipelineState(&pso);
            l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            l.IASetVertexBuffers(0, Some(&views(&self.vertices, &self.fire, self.model.vertices.len())));
            l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW {
                BufferLocation: self.indices.GetGPUVirtualAddress(),
                SizeInBytes: (self.model.indices.len() * 4) as u32,
                Format: DXGI_FORMAT_R32_UINT,
            }));
            l.SetGraphicsRootShaderResourceView(1, self.atlas.GetGPUVirtualAddress());
            l.SetGraphicsRootShaderResourceView(2, copy.as_ref().map_or(self.atlas.GetGPUVirtualAddress(), |(b, _)| b.GetGPUVirtualAddress()));
            l.SetGraphicsRootDescriptorTable(3, gpu);
            for (who, own, skeleton, held, rows) in actors {
                let (model, bind) = own.map_or((&self.model, &self.bind), |o: &Look| (&o.model, &o.bind));
                let look_of = match own {
                    Some(o) => {
                        l.IASetVertexBuffers(0, Some(&views(&o.vertices, &o.fire, o.model.vertices.len())));
                        l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: o.indices.GetGPUVirtualAddress(), SizeInBytes: (o.model.indices.len() * 4) as u32, Format: DXGI_FORMAT_R32_UINT }));
                        l.SetGraphicsRootShaderResourceView(1, o.atlas.GetGPUVirtualAddress());
                        let a = o.model.atlas.as_ref();
                        [look[0], a.map_or(1.0, |a| a.size()), a.map_or(1.0, |a| a.across()), shaded(&o.model)]
                    }
                    None => look,
                };
                if let Some(source) = rows.source {
                    larp_modmenu::nodes::tell(if own.is_some() { 1 } else { who }, source);
                }
                let mut c = if held { chilled(skeleton.0[0]).character(look_of, model, bind, &rows) } else { shared.character(look_of, model, bind, &rows) };
                with_frame(&mut c, scene.frame);
                // The lowest of him, about the camera: what lies near it and just under the ground still shows (`build.rs`).
                let low = skeleton.0.iter().map(|j| j[2]).filter(|z| z.is_finite()).fold(f32::INFINITY, f32::min) - scene.camera[2];
                if let Some(x) = c.get_mut(crate::skinned::HEAD + 31).filter(|_| low.is_finite() && crate::deep::wanted()) {
                    *x = if low == 0.0 { 1.0e-6 } else { low };
                }
                bodies += 1;
                let at = free;
                free += MODEL_STRIDE;
                std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                l.SetGraphicsRootConstantBufferView(0, self.constants.0.GetGPUVirtualAddress() + at as u64);
                // A cel shaded model twice: itself and its outline.
                let copies = if model.own.is_some() { 2 } else { 1 };
                for (first, count) in model.parts(skeleton.1.map(|t| t.face).unwrap_or_default()) {
                    l.DrawIndexedInstanced(count, copies, first, 0, 0);
                }
                drawn += 1;
            }
            // SUKUNA's rigid models (11/12): each drawn by the model's pipeline with its own buffers, every vertex on segment 0,
            // whose rows are the prop's matrix about the camera.
            for (id, m) in scene.props.iter().take(MOST_PROPS) {
                let Some(Some(prop)) = self.props.get(id) else { continue };
                let atlas = prop.model.atlas.as_ref();
                let look = [light_scale(), atlas.map_or(1.0, |a| a.size()), atlas.map_or(1.0, |a| a.across()), if atlas.is_some() { 1.0 } else { 0.0 }];
                l.IASetVertexBuffers(0, Some(&views(&prop.vertices, &prop.fire, prop.model.vertices.len())));
                l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: prop.indices.GetGPUVirtualAddress(), SizeInBytes: (prop.model.indices.len() * 4) as u32, Format: DXGI_FORMAT_R32_UINT }));
                l.SetGraphicsRootShaderResourceView(1, prop.atlas.GetGPUVirtualAddress());
                let c = shared.prop(look, m, scene.camera, prev_camera);
                let at = free;
                free += MODEL_STRIDE;
                std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                l.SetGraphicsRootConstantBufferView(0, self.constants.0.GetGPUVirtualAddress() + at as u64);
                l.DrawIndexedInstanced(prop.model.indices.len() as u32, 1, 0, 0, 0);
                drawn += 1;
            }
            if !scene.orbs.is_empty() {
                let glow = glow_scale();
                l.SetPipelineState(&glow_pso);
                l.IASetVertexBuffers(0, Some(&views(&self.orb.0, &self.orb_fire, self.orb.2 as usize)));
                l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: self.orb.1.GetGPUVirtualAddress(), SizeInBytes: self.orb.3 * 4, Format: DXGI_FORMAT_R32_UINT }));
                if let Some(sprites) = &self.sprites {
                    l.SetGraphicsRootShaderResourceView(1, sprites.GetGPUVirtualAddress());
                }
                for (k, o) in scene.orbs.iter().take(MOST_ORBS - 1).enumerate() {
                    if o[8] == larp_modmenu::scene::ORB_STOP || !o.iter().all(|f| f.is_finite()) || o[3] <= 0.0 || (o[8] == larp_modmenu::scene::ORB_SPRITE && self.sprites.is_none()) {
                        continue;
                    }
                    let before = self.previous_orbs.get(k).filter(|_| self.previous.is_some()).unwrap_or(o);
                    let c = shared.glow(look, &orb_rows(o, scene.camera, glow), &orb_rows(before, prev_camera, glow));
                    let at = free;
                    free += GLOW_STRIDE;
                    std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                    l.SetGraphicsRootConstantBufferView(0, self.constants.0.GetGPUVirtualAddress() + at as u64);
                    l.DrawIndexedInstanced(self.orb.3, 1, 0, 0, 0);
                    drawn += 1;
                }
            }
            // What the effects light: the world and the bodies, before the effects themselves are laid over them.
            if let Some(Ok(lamps)) = &mut self.lamps
                && !scene.lights.is_empty()
            {
                let c = crate::lamps::constants(&clip, jitter, [width as f32, height as f32], scene.camera, &scene.lights);
                let at = free;
                free += crate::lamps::BYTES;
                std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                let step = (4 * SLOTS + 2 * self.turn) * self.srv_step as usize;
                let (mut cpu, mut seen) = (self.srv.GetCPUDescriptorHandleForHeapStart(), self.srv.GetGPUDescriptorHandleForHeapStart());
                cpu.ptr += step;
                seen.ptr += step as u64;
                for (resource, format) in [(frame.depth, depth_srv), (&own_depth, DXGI_FORMAT_R32_FLOAT)] {
                    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                        Format: format,
                        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
                    };
                    self.host.device.CreateShaderResourceView(resource, Some(&view), cpu);
                    cpu.ptr += self.srv_step as usize;
                }
                l.ResourceBarrier(&[transition(&own_depth, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE)]);
                let told = lamps.record(l, rtvs[0], formats[0], self.constants.0.GetGPUVirtualAddress() + at as u64, seen);
                l.ResourceBarrier(&[transition(&own_depth, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE)]);
                static TOLD: AtomicBool = AtomicBool::new(false);
                if !TOLD.swap(true, Ordering::Relaxed) {
                    crate::log::line(&match told {
                        Ok(()) => format!("gojo: the effects light what is round them ({} lamps)", scene.lights.len()),
                        Err(e) => format!("gojo: the effects light nothing: {e}"),
                    });
                }
                let dsv = self.host.dsv(&own_depth, Some(&depth_as(DXGI_FORMAT_D32_FLOAT, D3D12_DSV_FLAG_NONE)));
                l.OMSetRenderTargets(2, Some(rtvs.as_ptr()), false, Some(&dsv));
            }
            if !scene.cards.is_empty() {
                if self.cards.is_none() {
                    self.cards = crate::cards::Cards::new(&self.host).unwrap_or_else(|e| {
                        static TOLD: AtomicBool = AtomicBool::new(false);
                        if !TOLD.swap(true, Ordering::Relaxed) {
                            crate::log::line(&format!("gojo: the layered effects are not drawn: {e}"));
                        }
                        None
                    });
                }
                if let Some(cards) = &mut self.cards {
                    let frame = crate::cards::Frame {
                        clip,
                        camera: scene.camera,
                        jitter,
                        size: [width, height],
                        light: light_scale(),
                        copy: copy.as_ref().map(|(b, pitch)| (b, *pitch)),
                        depth: Some(gpu),
                        formats: [formats[0], formats[1], DXGI_FORMAT_D32_FLOAT],
                    };
                    match cards.record(&self.host, l, &frame, &scene.cards) {
                        Ok(n) => drawn += n,
                        Err(e) => {
                            static TOLD: AtomicBool = AtomicBool::new(false);
                            if !TOLD.swap(true, Ordering::Relaxed) {
                                crate::log::line(&format!("gojo: the layered effects are not drawn: {e}"));
                            }
                        }
                    }
                }
            }
            // Our bodies in the game's depth, for what makes pictures out of it after us (`crate::deep`).
            if bodies > 0 && crate::deep::wanted() && dd.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL) {
                let told = crate::deep::target(dd.Format).ok_or_else(|| format!("format {}", dd.Format.0)).and_then(|format| {
                    let stencil = matches!(format, DXGI_FORMAT_D32_FLOAT_S8X24_UINT | DXGI_FORMAT_D24_UNORM_S8_UINT);
                    let its = self.host.dsv(frame.depth, Some(&depth_as(format, if stencil { D3D12_DSV_FLAG_READ_ONLY_STENCIL } else { D3D12_DSV_FLAG_NONE })));
                    let step = (SLOTS + self.turn) * self.srv_step as usize;
                    let (mut cpu, mut ours) = (self.srv.GetCPUDescriptorHandleForHeapStart(), self.srv.GetGPUDescriptorHandleForHeapStart());
                    cpu.ptr += step;
                    ours.ptr += step as u64;
                    self.host.device.CreateShaderResourceView(
                        &own_depth,
                        Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                            Format: DXGI_FORMAT_R32_FLOAT,
                            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
                        }),
                        cpu,
                    );
                    if self.deep.is_none() {
                        self.deep = Some(crate::deep::Deep::new(&self.host.device)?);
                    }
                    let deep = self.deep.as_mut().ok_or("not made")?;
                    list.SetDescriptorHeaps(&[Some(self.srv.clone())]);
                    list.ResourceBarrier(&[transition(&own_depth, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE)]);
                    let done = deep.record(&list7, frame.depth, its, format, ours);
                    list.ResourceBarrier(&[transition(&own_depth, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE)]);
                    done
                });
                static TOLD: AtomicBool = AtomicBool::new(false);
                if !TOLD.swap(true, Ordering::Relaxed) {
                    crate::log::line(&match told {
                        Ok(()) => format!("gojo: the bodies are in the game's depth too (format {}, {}x{})", dd.Format.0, dd.Width, dd.Height),
                        Err(e) => format!("gojo: the game's depth is not written: {e}"),
                    });
                }
            }
            let back = [crate::render::picture_barrier(frame.picture, false), crate::render::picture_barrier(frame.motion, false)];
            list7.Barrier(&[D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: 2, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: back.as_ptr() } }]);
            if let Some((buffer, _)) = &copy {
                list.ResourceBarrier(&[transition(buffer, D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
            }
        }
        self.previous = Some((scene.camera, clip, scene.skeletons.clone(), scene.turned.clone()));
        (self.prev_puppets, self.prev_puppets_turned) = (scene.puppets.clone(), scene.puppets_turned.clone());
        self.previous_orbs.clone_from(&scene.orbs);
        self.previous_morphs.clone_from(&scene.morphs);
        Ok(drawn)
    }
}

/// Draws the model and the glows of the scene the upscaling shows; Ok(number drawn), or why nothing was.
/// The shaders compiled now, as `warm` does off the thread (tests).
#[cfg(test)]
pub fn compile_now() {
    let _ = SHADERS.set(compile_both());
}

/// The bind skeleton of the model at `path`, `ahead` metres in front of a camera at the origin looking along +y (tests).
#[cfg(test)]
pub fn test_skeleton(path: &std::ffi::OsStr, ahead: f32) -> [[f32; 3]; larp_modmenu::scene::JOINTS.len()] {
    let joints = parse(path).expect("model parsed").0.joints;
    let mut skeleton = [[f32::NAN; 3]; larp_modmenu::scene::JOINTS.len()];
    let (lo, hi) = joints.iter().fold((f32::MAX, f32::MIN), |(a, b), j| (a.min(j[2]), b.max(j[2])));
    for (i, j) in joints.iter().enumerate().take(skeleton.len()) {
        skeleton[i] = [j[0], j[1] + ahead, j[2] - (lo + hi) / 2.0];
    }
    let _ = larp_modmenu::scene::complete(&mut skeleton);
    skeleton
}

/// Everything the first picture with a character needs, made on a thread of its own from the first picture upscaled on: the
/// card's driver took up to 6 s at the pipelines, once for each change of our shaders, and the game stood still (13/12). True
/// once it is there.
fn make_ahead(list: &ID3D12GraphicsCommandList, frame: &Frame) -> Result<bool, String> {
    if GOJO.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Ok(true);
    }
    warm();
    if SHADERS.get().is_none() || MAKING.swap(true, Ordering::Relaxed) {
        return Ok(false);
    }
    // SAFETY: live resources the upscaler is given; a live list; the out value is ours.
    let (pd, md) = unsafe { (frame.picture.GetDesc(), frame.motion.GetDesc()) };
    let formats = [crate::render::target_view(pd.Format), crate::render::target_view(md.Format)];
    let mut device: Option<ID3D12Device> = None;
    let got = unsafe { list.GetDevice(&mut device) };
    let Some(device) = device.filter(|_| got.is_ok()) else {
        MAKING.store(false, Ordering::Relaxed);
        return Err("no device".into());
    };
    let work = move || {
        let started = Instant::now();
        match Gojo::new(&device) {
            Ok(mut g) => {
                if !formats.contains(&DXGI_FORMAT_UNKNOWN) {
                    g.ahead(formats);
                }
                crate::log::line(&format!("gojo: model loaded ({} vertices, atlas {}), all made in {} ms off the render thread", g.model.vertices.len() / VERTEX_BYTES, g.model.atlas.is_some(), started.elapsed().as_millis()));
                *GOJO.lock().unwrap_or_else(|e| e.into_inner()) = Some(g);
            }
            Err(e) => {
                FAILED.store(true, Ordering::Relaxed);
                crate::log::line(&format!("gojo: the model not loaded: {e}"));
            }
        }
    };
    // (The tests look at the very picture they give.)
    if cfg!(test) {
        work();
    } else if std::thread::Builder::new().name("vicesouls-gojo-make".into()).spawn(work).is_err() {
        MAKING.store(false, Ordering::Relaxed);
    }
    Ok(cfg!(test) && !FAILED.load(Ordering::Relaxed))
}

pub fn draw(list: &ID3D12GraphicsCommandList, frame: &Frame) -> Result<usize, String> {
    if !wanted() {
        return Ok(0);
    }
    let _timed = larp_modmenu::perf::time(larp_modmenu::perf::Part::Scene);
    if !make_ahead(list, frame)? {
        // Not drawn over the picture meanwhile: that way would make its own, on this thread.
        LAST_DRAW.store(now_ms(), Ordering::Relaxed);
        return Ok(0);
    }
    let Some(scene) = larp_modmenu::scene::peek(frame.jitter) else {
        LAST_DRAW.store(now_ms(), Ordering::Relaxed);
        return Ok(0);
    };
    if scene.skeletons.is_empty() && scene.orbs.is_empty() && scene.cards.is_empty() && scene.morphs.is_empty() && scene.props.is_empty() && scene.puppets.is_empty() {
        LAST_DRAW.store(now_ms(), Ordering::Relaxed);
        return Ok(0);
    }
    let mut guard = GOJO.lock().unwrap_or_else(|e| e.into_inner());
    let Some(g) = guard.as_mut() else { return Ok(0) };
    let started = Instant::now();
    g.follow_look();
    let read = started.elapsed();
    let drawn = g.record(list, frame, &scene)?;
    if started.elapsed().as_millis() >= 60 {
        crate::log::line(&format!("gojo: a picture's drawing took {} ms, {} of them its look's", started.elapsed().as_millis(), read.as_millis()));
    }
    LAST_DRAW.store(now_ms(), Ordering::Relaxed);
    Ok(drawn)
}

#[cfg(test)]
#[path = "film.rs"]
mod film;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_shader_compiles_with_the_depth_read() {
        assert!(SOURCE.contains("title_depth.Load"));
        compile_both().expect("compiles");
    }

    /// GOJO SATORU's real model drawn on its own bind skeleton 4 m ahead into a 128 x 128 picture (blue, GENERIC_READ)
    /// whose depth is farthest on the left half and nearest on the right: the model's left half shows and writes its
    /// motion vectors, its right half is hidden.
    #[test]
    fn gojo_is_drawn_into_the_picture_and_its_motion_vectors_and_hidden_by_nearer_depth() {
        // VICESOULS_TEST_MODEL=<gojo.vmdl> (the package's characters\gojo\models\gojo.vmdl); skipped without it.
        let Some(model_path) = std::env::var_os("VICESOULS_TEST_MODEL") else {
            eprintln!("VICESOULS_TEST_MODEL not set: skipped");
            return;
        };
        if !std::path::Path::new(&model_path).is_file() {
            eprintln!("no model at {}: skipped", model_path.to_string_lossy());
            return;
        }
        // SAFETY (edition 2024): the test sets the variable before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MODEL", &model_path) };
        let _ = SHADERS.set(compile_both());
        let gpu = crate::testgpu::Gpu::new();
        let Some(gpu) = gpu else {
            eprintln!("enhanced barriers not supported: skipped");
            return;
        };
        let n = 128u32;
        let picture = gpu.texture(n, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let motion = gpu.texture(n, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let depth = gpu.texture(n, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
        gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 1.0, 1.0]);
        gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0, 0.0, 0.0, 0.0]);
        gpu.clear_depth(&depth, &[(0, 0, 64, 128, 0.0), (64, 0, 128, 128, 1.0)]);
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, D3D12_BARRIER_LAYOUT_GENERIC_READ);

        let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
        let joints = gojo.model.joints.clone();
        eprintln!("model joints: {}", joints.len());
        let mut skeleton = [[f32::NAN; 3]; larp_modmenu::scene::JOINTS.len()];
        let (lo, hi) = joints.iter().fold((f32::MAX, f32::MIN), |(a, b), j| (a.min(j[2]), b.max(j[2])));
        for (i, j) in joints.iter().enumerate().take(skeleton.len()) {
            skeleton[i] = [j[0], j[1] + 4.0, j[2] - (lo + hi) / 2.0];
        }
        let _ = larp_modmenu::scene::complete(&mut skeleton);
        let scene = larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, skeletons: vec![skeleton], ..Default::default() };
        let frame = Frame { picture: &picture, depth: &depth, motion: &motion, size: [n, n], jitter: [0.0, 0.0] };
        let drawn = gojo.record(&gpu.list, &frame, &scene).expect("recorded");
        assert_eq!(drawn, 1);
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        gpu.to_layout(&motion, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        let colour = gpu.read_rgba16f(&picture);
        // VICESOULS_DUMP=<file>: the picture's pixels (RGBA f32, rows of 128) written for a look.
        if let Ok(out) = std::env::var("VICESOULS_DUMP") {
            let bytes: Vec<u8> = colour.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
            std::fs::write(out, bytes).unwrap();
        }
        let moved = gpu.read_rg16f_alpha_free(&motion);
        let is_blue = |p: [f32; 4]| p[0] == 0.0 && p[1] == 0.0 && p[2] == 1.0;
        let drawn_left = (0..n as usize).flat_map(|y| (0..64).map(move |x| (x, y))).filter(|&(x, y)| !is_blue(colour[y * n as usize + x])).count();
        let drawn_right = (0..n as usize).flat_map(|y| (64..n as usize).map(move |x| (x, y))).filter(|&(x, y)| !is_blue(colour[y * n as usize + x])).count();
        eprintln!("model pixels: {drawn_left} where the depth is far, {drawn_right} where it is near; motion pixels written {}", moved);
        assert!(drawn_left > 150, "the model shows: {drawn_left}");
        assert_eq!(drawn_right, 0, "hidden behind nearer depth");
        assert!(gpu.device_ok(), "device removed");
    }
    /// The body is in the game's depth after its drawing, where it is the nearer, and nowhere else; and it is so from each of
    /// the read layouts the emulator may have left that depth in (`crate::deep`).
    #[test]
    fn the_body_is_told_to_the_games_depth() {
        let Some(model_path) = crate::testgpu::models_on() else { return eprintln!("no model: skipped") };
        // SAFETY (edition 2024): the test sets the variable before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MODEL", &model_path) };
        let _ = SHADERS.set(compile_both());
        let Some(gpu) = crate::testgpu::Gpu::new() else { return eprintln!("enhanced barriers not supported: skipped") };
        let n = 256u32;
        let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
        let scene = larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, skeletons: vec![test_skeleton(&model_path, 4.0)], ..Default::default() };
        for left_in in [D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_GENERIC_READ, D3D12_BARRIER_LAYOUT_SHADER_RESOURCE] {
            let picture = gpu.texture(n, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
            let motion = gpu.texture(n, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
            let depth = gpu.texture(n, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
            gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 1.0, 1.0]);
            gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0; 4]);
            // Far on the left (100 m), before him on the right (1 m).
            let (far, near) = (0.15 / 100.0, 0.15);
            gpu.clear_depth(&depth, &[(0, 0, 128, 256, far), (128, 0, 256, 256, near)]);
            for (r, from, to) in [(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ), (&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ), (&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, left_in)] {
                gpu.to_layout(r, from, to);
            }
            let frame = Frame { picture: &picture, depth: &depth, motion: &motion, size: [n, n], jitter: [0.0, 0.0] };
            assert_eq!(gojo.record(&gpu.list, &frame, &scene).expect("recorded"), 1);
            gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
            gpu.to_layout(&depth, left_in, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
            let colour = gpu.read_rgba16f(&picture);
            let deep = gpu.read_r32f(&depth);
            let (mut his, mut missing, mut wrong) = (0, 0, 0);
            for (i, (c, d)) in colour.iter().zip(&deep).enumerate() {
                let right = i % n as usize >= 128;
                let his_own = c[..3] != [0.0, 0.0, 1.0];
                // He stands 4 m ahead, some half a metre thick: 0.15 / 4.6 to 0.15 / 3.4.
                let as_him = (0.0326..0.0442).contains(d);
                his += u32::from(his_own);
                missing += u32::from(his_own && !as_him);
                wrong += u32::from(!his_own && *d != if right { near } else { far });
            }
            eprintln!("left in {}: {his} pixels of his, {missing} not in the depth, {wrong} touched beside him", left_in.0);
            assert!(his > 600, "he is drawn: {his}");
            assert_eq!((missing, wrong), (0, 0));
            assert!(gpu.device_ok(), "device removed");
        }
    }

    /// The ground no longer cuts what goes a little under it; a wall and the ground much over it still hide him.
    #[test]
    fn the_ground_does_not_cut_what_lies_just_under_it() {
        let Some(model_path) = crate::testgpu::models_on() else { return eprintln!("no model: skipped") };
        // SAFETY (edition 2024): the test sets the variable before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MODEL", &model_path) };
        let _ = SHADERS.set(compile_both());
        let Some(gpu) = crate::testgpu::Gpu::new() else { return eprintln!("enhanced barriers not supported: skipped") };
        let n = 256usize;
        let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
        let mut skeleton = test_skeleton(&model_path, 4.0);
        let feet = skeleton.iter().map(|j| j[2]).filter(|z| z.is_finite()).fold(f32::MAX, f32::min);
        // The eye 1.6 m over his feet, level.
        for j in &mut skeleton {
            j[2] -= feet + 1.6;
        }
        let scene = larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, skeletons: vec![skeleton], ..Default::default() };
        let half = 30f32.to_radians().tan();
        // The number of his pixels with, for each row, a surface so far ahead.
        let mut shown = |ahead: &dyn Fn(f32) -> f32| {
            let picture = gpu.texture(n as u32, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
            let motion = gpu.texture(n as u32, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
            let depth = gpu.texture(n as u32, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
            gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 1.0, 1.0]);
            gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0; 4]);
            let rows: Vec<_> = (0..n as i32).map(|y| {
                // How far down the row looks, for a metre ahead.
                let down = ((y as f32 + 0.5) / n as f32 * 2.0 - 1.0) * half;
                (0, y, n as i32, y + 1, (0.15 / ahead(down)).clamp(0.0, 1.0))
            }).collect();
            gpu.clear_depth(&depth, &rows);
            for (r, from) in [(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET), (&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET), (&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE)] {
                gpu.to_layout(r, from, D3D12_BARRIER_LAYOUT_GENERIC_READ);
            }
            let frame = Frame { picture: &picture, depth: &depth, motion: &motion, size: [n as u32, n as u32], jitter: [0.0, 0.0] };
            gojo.record(&gpu.list, &frame, &scene).expect("recorded");
            gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
            gpu.read_rgba16f(&picture).iter().filter(|c| c[..3] != [0.0, 0.0, 1.0]).count()
        };
        // A flat ground `over` metres above his lowest joint.
        let ground = |over: f32| move |down: f32| if down > 0.0 { (1.6 - over) / down } else { 1.0e6 };
        let whole = shown(&|_| 1.0e6);
        let [level, under, deep] = [-0.2, 0.15, 0.40].map(|over| shown(&ground(over)));
        let wall = shown(&|_| 3.0);
        eprintln!("whole {whole}; ground 20 cm under him {level}, 15 cm over his feet {under}, 40 cm over {deep}; a wall before him {wall}");
        assert_eq!(level, whole);
        assert!(under + whole / 200 >= whole, "cut by the ground: {under} of {whole}");
        assert!(deep < whole * 97 / 100, "the ground hides nothing any more: {deep} of {whole}");
        assert_eq!(wall, 0, "seen through a wall");
        assert!(gpu.device_ok(), "device removed");
    }

    /// His shadow darkens the ground beside him and nothing else; without a sun, no shadow. A lamp lights the ground near it
    /// and not the far one; without lamps, the picture is as it was.
    #[test]
    fn the_ground_takes_his_shadow_and_the_light_of_the_effects() {
        let Some(model_path) = crate::testgpu::models_on() else { return eprintln!("no model: skipped") };
        // SAFETY (edition 2024): the test sets the variable before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MODEL", &model_path) };
        let _ = SHADERS.set(compile_both());
        let Some(gpu) = crate::testgpu::Gpu::new() else { return eprintln!("enhanced barriers not supported: skipped") };
        let n = 256usize;
        let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
        let mut skeleton = test_skeleton(&model_path, 4.0);
        let feet = skeleton.iter().map(|j| j[2]).filter(|z| z.is_finite()).fold(f32::MAX, f32::min);
        for j in &mut skeleton {
            j[2] -= feet + 1.6;
        }
        let half = 30f32.to_radians().tan();
        let mut picture_of = |sun: [f32; 4], lights: Vec<larp_modmenu::vfx::Light>| {
            let scene = larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, skeletons: vec![skeleton.clone()], sun, lights, ..Default::default() };
            let picture = gpu.texture(n as u32, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
            let motion = gpu.texture(n as u32, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
            let depth = gpu.texture(n as u32, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
            gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.25, 0.25, 0.25, 1.0]);
            gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0; 4]);
            // The ground he stands on, and the sky.
            let rows: Vec<_> = (0..n as i32).map(|y| {
                let down = ((y as f32 + 0.5) / n as f32 * 2.0 - 1.0) * half;
                (0, y, n as i32, y + 1, if down > 0.0 { (0.15 * down / 1.6).clamp(0.0, 1.0) } else { 0.0 })
            }).collect();
            gpu.clear_depth(&depth, &rows);
            for (r, from) in [(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET), (&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET), (&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE)] {
                gpu.to_layout(r, from, D3D12_BARRIER_LAYOUT_GENERIC_READ);
            }
            let frame = Frame { picture: &picture, depth: &depth, motion: &motion, size: [n as u32, n as u32], jitter: [0.0, 0.0] };
            gojo.record(&gpu.list, &frame, &scene).expect("recorded");
            gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
            gpu.read_rgba16f(&picture)
        };
        let ground = [0.25f32; 3];
        let plain = picture_of([0.0; 4], Vec::new());
        // The picture where the ground shows, and the sky.
        let bare: Vec<usize> = (0..n * n).filter(|&i| plain[i][..3] == ground).collect();
        assert!(bare.len() > n * n / 2, "he fills the view: {}", bare.len());
        // The sun low on the side, half behind the eye: his shadow lies on the ground beside him.
        let s = 1.0 / 2.5f32.sqrt();
        let shaded = picture_of([s, -0.5 * s, 1.118 * s, 1.0], Vec::new());
        let dark: Vec<usize> = bare.iter().copied().filter(|&i| shaded[i][1] < 0.24).collect();
        let sky = bare.iter().filter(|&&i| i / n < n / 2 - 1 && shaded[i][..3] != ground).count();
        let brighter = bare.iter().filter(|&&i| shaded[i][1] > 0.2505).count();
        let deepest = dark.iter().map(|&i| shaded[i][1]).fold(1.0, f32::min);
        eprintln!("shadow: {} of {} pixels, the darkest {deepest}; sky touched {sky}", dark.len(), bare.len());
        assert!(dark.len() > 60, "no shadow on the ground");
        assert!(dark.len() < bare.len() / 4, "the whole ground is dark");
        assert!(deepest > 0.02, "a black hole: {deepest}");
        assert_eq!((sky, brighter), (0, 0), "the sky or a brighter ground");
        // An orange lamp half a metre over the ground, two metres to his side.
        let lit = picture_of([0.0; 4], vec![[2.0, 4.0, -1.1, 0.3, 1.0, 0.4, 0.1, 0.0]]);
        let bright: Vec<usize> = bare.iter().copied().filter(|&i| lit[i][0] > 0.27).collect();
        let darker = bare.iter().filter(|&&i| lit[i][..3].iter().zip(ground).any(|(a, b)| *a < b - 0.001)).count();
        let most = bright.iter().map(|&i| lit[i][0]).fold(0.0, f32::max);
        let left = bright.iter().filter(|&&i| i % n < n / 2).count();
        eprintln!("light: {} pixels, the brightest {most}, on the other side {left}", bright.len());
        assert!(bright.len() > 60, "the lamp lights nothing");
        assert!(left * 4 < bright.len(), "lit on the wrong side: {left} of {}", bright.len());
        assert!(bright.iter().all(|&i| lit[i][0] >= lit[i][2]), "not the lamp's colour");
        assert!(most < 1.5 && darker == 0, "a white hole {most}, or darker {darker}");
        assert_eq!(bare.iter().filter(|&&i| i / n < n / 2 - 1 && lit[i][..3] != ground).count(), 0, "the sky is lit");
        assert!(gpu.device_ok(), "device removed");
    }

    /// How much a character twinkles: drawn eight times, a fraction of a pixel aside each time as the upscaler's jitter does,
    /// and how much each pixel of his changes (the mean, over those he fills every time, of their deviation over their mean).
    /// `VICESOULS_TWINKLE=<models, ; between>` prints each; `VICESOULS_TWINKLE_MOST` is what none may pass.
    #[test]
    fn a_character_does_not_twinkle() {
        let Ok(models) = std::env::var("VICESOULS_TWINKLE") else {
            eprintln!("VICESOULS_TWINKLE not set: skipped");
            return;
        };
        let most: f32 = std::env::var("VICESOULS_TWINKLE_MOST").ok().and_then(|m| m.parse().ok()).unwrap_or(1.0);
        let _ = SHADERS.set(compile_both());
        for model in models.split(';') {
            // SAFETY (edition 2024): no other thread of this test reads the variables.
            unsafe { std::env::set_var("LARP_MOD_MODEL", model) };
            let Some(gpu) = crate::testgpu::Gpu::new() else { return eprintln!("enhanced barriers not supported: skipped") };
            let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
            let parsed = parse(std::path::Path::new(model).as_os_str()).expect("model read");
            let l = Look::upload(&gojo.host, parsed).expect("uploaded");
            (gojo.model, gojo.bind, gojo.vertices, gojo.indices, gojo.atlas) = (l.model, l.bind, l.vertices, l.indices, l.atlas);
            let joints = gojo.model.joints.clone();
            let (lo, hi) = joints.iter().fold((f32::MAX, f32::MIN), |(a, b), j| (a.min(j[2]), b.max(j[2])));
            let n = 512u32;
            let mut seen: Vec<Vec<f32>> = Vec::new();
            for k in 0..8u32 {
                let picture = gpu.texture(n, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
                let motion = gpu.texture(n, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
                let depth = gpu.texture(n, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
                gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 1.0, 1.0]);
                gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0; 4]);
                gpu.clear_depth(&depth, &[(0, 0, n as i32, n as i32, 0.0)]);
                gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
                gpu.to_layout(&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
                gpu.to_layout(&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, D3D12_BARRIER_LAYOUT_GENERIC_READ);
                // 3.5 m ahead and facing the camera, as behind him in play; a pixel is 2 x 3.5 x tan(25) / 512 m wide there.
                let pixel = 2.0 * 3.5 * 25f32.to_radians().tan() / n as f32;
                let (dx, dz) = ((k as f32 * 0.618).fract() * pixel, (k as f32 * 0.755).fract() * pixel);
                let mut skeleton = [[f32::NAN; 3]; larp_modmenu::scene::JOINTS.len()];
                for (to, j) in skeleton.iter_mut().zip(&joints) {
                    *to = [-j[0] + dx, 3.5 - j[1], j[2] - (lo + hi) / 2.0 + dz];
                }
                let _ = larp_modmenu::scene::complete(&mut skeleton);
                let scene = larp_modmenu::scene::Scene { fov: 50.0, near: 0.15, skeletons: vec![skeleton], ..Default::default() };
                let frame = Frame { picture: &picture, depth: &depth, motion: &motion, size: [n, n], jitter: [0.0, 0.0] };
                assert_eq!(gojo.record(&gpu.list, &frame, &scene).expect("recorded"), 1);
                gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
                let colour = gpu.read_rgba16f(&picture);
                if let Ok(out) = std::env::var("VICESOULS_TWINKLE_OUT") {
                    let name = std::path::Path::new(model).file_stem().unwrap().to_string_lossy().into_owned();
                    let bytes: Vec<u8> = colour.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
                    std::fs::write(std::path::Path::new(&out).join(format!("{name}.{k}.rgba32f")), bytes).unwrap();
                }
                // The ground is pure blue, which he never is.
                seen.push(colour.iter().map(|p| if p[..3] != [0.0, 0.0, 1.0] { 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2] } else { -1.0 }).collect());
            }
            let (mut sum, mut many, mut strong) = (0f64, 0u32, 0u32);
            let light = seen[0].iter().filter(|v| **v >= 0.0).sum::<f32>() / seen[0].iter().filter(|v| **v >= 0.0).count().max(1) as f32;
            for i in 0..(n * n) as usize {
                let v: Vec<f32> = seen.iter().map(|s| s[i]).collect();
                if v.iter().any(|x| *x < 0.0) {
                    continue;
                }
                let mean = v.iter().sum::<f32>() / 8.0;
                let off = (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / 8.0).sqrt() / light;
                sum += f64::from(off);
                many += 1;
                strong += u32::from(off > 0.25);
            }
            let twinkle = (sum / f64::from(many.max(1))) as f32;
            eprintln!("{model}: {many} pixels, twinkle {:.2} %, pixels that change by a quarter of his light {:.2} %", twinkle * 100.0, 100.0 * strong as f32 / many.max(1) as f32);
            assert!(many > 5_000, "he is drawn: {many}");
            assert!(gpu.device_ok(), "device removed");
            assert!(twinkle < most, "{model} twinkles: {twinkle}");
        }
    }

    /// SUKUNA's effects (11/12): a sprite of the sheet (`LARP_MOD_SPRITES`, skipped without it), 2 m wide, 4 m ahead and
    /// facing the camera, drawn into a black picture: its light is added in the middle, the corners stay black, the
    /// device stays (the shader reads the sheet where its table says).
    #[test]
    fn a_sprite_of_the_sheet_is_drawn_facing_the_camera() {
        let Some(model_path) = std::env::var_os("VICESOULS_TEST_MODEL") else {
            eprintln!("VICESOULS_TEST_MODEL not set: skipped");
            return;
        };
        // SAFETY (edition 2024): the test sets the variable before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MODEL", &model_path) };
        let name = std::env::var("VICESOULS_TEST_SPRITE").unwrap_or_else(|_| "fuga_8".into());
        let Some(orb) = larp_modmenu::sprites::orb(&name, [0.0, 4.0, 0.0], 1.0, [1.0, 1.0, 1.0], 4.0, [0.0; 3], 0.0, false) else {
            eprintln!("no sprite sheet (LARP_MOD_SPRITES) or no sprite {name}: skipped");
            return;
        };
        let _ = SHADERS.set(compile_both());
        let Some(gpu) = crate::testgpu::Gpu::new() else {
            eprintln!("enhanced barriers not supported: skipped");
            return;
        };
        let n = 128u32;
        let picture = gpu.texture(n, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let motion = gpu.texture(n, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let depth = gpu.texture(n, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
        gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 0.0, 1.0]);
        gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0, 0.0, 0.0, 0.0]);
        gpu.clear_depth(&depth, &[(0, 0, 128, 128, 0.0)]);
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
        assert!(gojo.sprites.is_some(), "the sheet is uploaded");
        let scene = larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, orbs: vec![orb], ..Default::default() };
        let frame = Frame { picture: &picture, depth: &depth, motion: &motion, size: [n, n], jitter: [0.0, 0.0] };
        gojo.record(&gpu.list, &frame, &scene).expect("recorded");
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        let colour = gpu.read_rgba16f(&picture);
        if let Ok(out) = std::env::var("VICESOULS_DUMP_SPRITE") {
            let bytes: Vec<u8> = colour.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
            std::fs::write(out, bytes).unwrap();
        }
        let lit = colour.iter().filter(|p| p[0] + p[1] + p[2] > 0.01).count();
        let corner = colour[0];
        eprintln!("sprite pixels lit: {lit}");
        assert!(lit > 100, "the sprite shows: {lit}");
        assert!(corner[0] + corner[1] + corner[2] == 0.0, "nothing outside the square");
        assert!(gpu.device_ok(), "device removed");
    }
    /// A puppet (Mahoraga, `LARP_MOD_PROPS`, skipped without it) drawn on its own joints 6 m ahead, with its own model
    /// beside the look's: it shows, the device stays.
    #[test]
    fn a_puppet_is_drawn_with_its_own_model() {
        let Some(model_path) = std::env::var_os("VICESOULS_TEST_MODEL") else {
            eprintln!("VICESOULS_TEST_MODEL not set: skipped");
            return;
        };
        // SAFETY (edition 2024): the test sets the variable before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MODEL", &model_path) };
        let which = larp_modmenu::props::MAHORAGA;
        let Some(path) = larp_modmenu::props::path(which) else {
            eprintln!("no puppet model (LARP_MOD_PROPS): skipped");
            return;
        };
        let _ = SHADERS.set(compile_both());
        let Some(gpu) = crate::testgpu::Gpu::new() else {
            eprintln!("enhanced barriers not supported: skipped");
            return;
        };
        let n = 128u32;
        let picture = gpu.texture(n, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let motion = gpu.texture(n, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let depth = gpu.texture(n, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
        gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 1.0, 1.0]);
        gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0, 0.0, 0.0, 0.0]);
        gpu.clear_depth(&depth, &[(0, 0, 128, 128, 0.0)]);
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
        let (model, _) = parse(path.as_os_str()).expect("puppet model read");
        let mut joints = [[0f32; 3]; larp_modmenu::scene::JOINTS.len()];
        for (j, m) in joints.iter_mut().zip(&model.joints) {
            // Turned to face the camera (the model's front is +y), 6 m ahead.
            *j = [-m[0], 6.0 - m[1], m[2]];
        }
        let scene = larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, puppets: vec![(which, joints)], ..Default::default() };
        let frame = Frame { picture: &picture, depth: &depth, motion: &motion, size: [n, n], jitter: [0.0, 0.0] };
        gojo.record(&gpu.list, &frame, &scene).expect("recorded");
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        let colour = gpu.read_rgba16f(&picture);
        if let Ok(out) = std::env::var("VICESOULS_DUMP_PUPPET") {
            let bytes: Vec<u8> = colour.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
            std::fs::write(out, bytes).unwrap();
        }
        let drawn = colour.iter().filter(|p| !(p[0] == 0.0 && p[1] == 0.0 && p[2] == 1.0)).count();
        eprintln!("puppet pixels: {drawn}");
        assert!(drawn > 300, "the puppet shows: {drawn}");
        assert!(gpu.device_ok(), "device removed");
    }

    /// SUKUNA's props (11/12): the Malevolent Shrine (`LARP_MOD_PROPS`, skipped without it) standing 25 m ahead, drawn
    /// into a blue picture: it shows, the device stays.
    #[test]
    fn a_prop_is_drawn_with_its_matrix() {
        let Some(model_path) = std::env::var_os("VICESOULS_TEST_MODEL") else {
            eprintln!("VICESOULS_TEST_MODEL not set: skipped");
            return;
        };
        // SAFETY (edition 2024): the test sets the variable before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MODEL", &model_path) };
        let which: u32 = std::env::var("VICESOULS_TEST_PROP").ok().and_then(|v| v.parse().ok()).unwrap_or(larp_modmenu::props::SHRINE);
        if larp_modmenu::props::path(which).is_none() {
            eprintln!("no prop {which} (LARP_MOD_PROPS): skipped");
            return;
        }
        let _ = SHADERS.set(compile_both());
        let Some(gpu) = crate::testgpu::Gpu::new() else {
            eprintln!("enhanced barriers not supported: skipped");
            return;
        };
        let n = 128u32;
        let picture = gpu.texture(n, DXGI_FORMAT_R16G16B16A16_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let motion = gpu.texture(n, DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        let depth = gpu.texture(n, DXGI_FORMAT_R32_TYPELESS, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE);
        gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 1.0, 1.0]);
        gpu.clear_colour(&motion, DXGI_FORMAT_R16G16_FLOAT, [0.0, 0.0, 0.0, 0.0]);
        gpu.clear_depth(&depth, &[(0, 0, 128, 128, 0.0)]);
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&motion, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        gpu.to_layout(&depth, D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE, D3D12_BARRIER_LAYOUT_GENERIC_READ);
        let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
        // Its front turned to the camera (heading 180: the model's +y to world -y), its base 3 m under the eye.
        let prop = larp_modmenu::props::placed(which, [0.0, 25.0, -3.0], 180.0, 1.0);
        let scene = larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, props: vec![prop], ..Default::default() };
        let frame = Frame { picture: &picture, depth: &depth, motion: &motion, size: [n, n], jitter: [0.0, 0.0] };
        gojo.record(&gpu.list, &frame, &scene).expect("recorded");
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_GENERIC_READ, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        let colour = gpu.read_rgba16f(&picture);
        if let Ok(out) = std::env::var("VICESOULS_DUMP_PROP") {
            let bytes: Vec<u8> = colour.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
            std::fs::write(out, bytes).unwrap();
        }
        let drawn = colour.iter().filter(|p| !(p[0] == 0.0 && p[1] == 0.0 && p[2] == 1.0)).count();
        eprintln!("prop pixels: {drawn}");
        assert!(drawn > 300, "the prop shows: {drawn}");
        assert!(gpu.device_ok(), "device removed");
    }
    /// With no upscaler's call (AMD without FSR's hook, the game's own upscaler), GOJO goes over the finished picture as
    /// the patched emulator draws him there (`menu::draw_models`, `present.rs`): his real model on the scene written by
    /// the scripts, into a 128 x 128 picture in the render-target state, through this plugin's host shim.
    #[test]
    fn gojo_is_drawn_over_the_picture_when_no_upscaler_drew_him() {
        let Some(_) = crate::testgpu::models_on() else {
            eprintln!("VICESOULS_TEST_MODEL not set: skipped");
            return;
        };
        let Some(gpu) = crate::testgpu::Gpu::new() else {
            eprintln!("enhanced barriers not supported: skipped");
            return;
        };
        let _one = crate::testgpu::UPSCALER_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        // The FSR test's draw, if it ran just before, ages out.
        let started = Instant::now();
        while drew_lately() && started.elapsed().as_millis() < 2000 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!drew_lately(), "no upscaler's call drew lately");
        let host = crate::host::Host::new(&gpu.device).expect("host");
        let model = crate::skinned::Skinned::new(&host, DXGI_FORMAT_R16G16B16A16_FLOAT).expect("model loaded");
        drop(model);
        let n = 128u32;
        // Typed, as a swap chain's buffers are (the drawer's render-target view names no format).
        let picture = gpu.texture(n, DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_BARRIER_LAYOUT_RENDER_TARGET);
        gpu.clear_colour(&picture, DXGI_FORMAT_R16G16B16A16_FLOAT, [0.0, 0.0, 1.0, 1.0]);
        // The bind skeleton 4 m ahead, as the scripts write the player's (the model's own joints).
        let _ = SHADERS.set(compile_both());
        let mut gojo = Gojo::new(&gpu.device).expect("model loaded");
        let joints = std::mem::take(&mut gojo.model.joints);
        let mut skeleton = [[f32::NAN; 3]; larp_modmenu::scene::JOINTS.len()];
        let (lo, hi) = joints.iter().fold((f32::MAX, f32::MIN), |(a, b), j| (a.min(j[2]), b.max(j[2])));
        for (i, j) in joints.iter().enumerate().take(skeleton.len()) {
            skeleton[i] = [j[0], j[1] + 4.0, j[2] - (lo + hi) / 2.0];
        }
        let _ = larp_modmenu::scene::complete(&mut skeleton);
        larp_modmenu::scene::set(larp_modmenu::scene::Scene { fov: 60.0, near: 0.15, skeletons: vec![skeleton], ..Default::default() });
        crate::menu::draw_models(&host, &gpu.list, &picture, (n, n), DXGI_FORMAT_R16G16B16A16_FLOAT, 1);
        gpu.to_layout(&picture, D3D12_BARRIER_LAYOUT_RENDER_TARGET, D3D12_BARRIER_LAYOUT_COPY_SOURCE);
        let colour = gpu.read_rgba16f(&picture);
        let drawn = colour.iter().filter(|p| !(p[0] == 0.0 && p[1] == 0.0 && p[2] == 1.0)).count();
        eprintln!("model pixels over the picture: {drawn}");
        assert!(drawn > 300, "the model is drawn over the picture: {drawn}");
        assert!(gpu.device_ok(), "device removed");
    }
}
