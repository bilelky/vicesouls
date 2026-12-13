//! LOCAL (GOKU, 12/12/2026): GTA San Andreas's particle effects (`.fxs`, the FX system's text form) read and played
//! in the scene, the DBALL Z mod's (the player, 12/12: "je veux un mega cran au dessus niveau qualité", its effects
//! are what make the auras and the blasts live in its video). A system is a few emitters (prims), each with its
//! texture(s) and its "infos": keyed curves of the emission rate, the particles' life, speed, direction, spread,
//! size, colour, spin, the forces on them. Each particle is drawn as one of the sprite sheet's sprites
//! (`dz_<texture>`, tools/append-sprites.py), in a fixed slot so that the drawing's motion vectors follow it from
//! one frame to the next.
//!
//! Files: `LARP_GOKU_FX`, else `characters\goku\fx` beside the models (from `LARP_MOD_MODEL`). Read when first asked
//! for, kept.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::scene::ORB_FLOATS;

/// The particles alive at most (the drawing takes `MOST_ORBS` glows in all; GOJO's and SUKUNA's are not on with
/// GOKU's).
pub const SLOTS: usize = 200;
/// Particles one emitter starts in one pass at most (a rate of 300 a second at a slow pass would start dozens).
const BURST: usize = 10;
/// The shortest life a particle is given (the mod's stamps live 0.02 s: SA plays them every frame; a pass here is
/// about 33 ms, so they would die before being seen).
const SHORTEST: f32 = 0.07;

/// A curve: (time, value) keys, linear between them, held past both ends.
#[derive(Clone, Debug, Default)]
pub struct Curve(Vec<(f32, f32)>);

impl Curve {
    pub fn at(&self, t: f32) -> f32 {
        let k = &self.0;
        match k.len() {
            0 => 0.0,
            1 => k[0].1,
            _ => {
                if t <= k[0].0 {
                    return k[0].1;
                }
                for w in k.windows(2) {
                    let ((t0, v0), (t1, v1)) = (w[0], w[1]);
                    if t <= t1 {
                        if t1 - t0 <= 1e-6 {
                            return v1;
                        }
                        return v0 + (v1 - v0) * (t - t0) / (t1 - t0);
                    }
                }
                k[k.len() - 1].1
            }
        }
    }
}

/// One info of a prim: its curves by name, and what their time is (0: the system's seconds, 1: the particle's life
/// from 0 to 1, 2: the particle's own seconds).
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub mode: u8,
    pub curves: HashMap<String, Curve>,
}

impl Info {
    fn get(&self, name: &str) -> Option<&Curve> {
        self.curves.get(name)
    }
}

/// One emitter.
#[derive(Clone, Debug, Default)]
pub struct Prim {
    pub name: String,
    /// Its place in the system (the matrix's last row).
    pub offset: [f32; 3],
    /// Its sprites' names in the sheet (the mod's textures, `dz_` first, the sheet's own after).
    pub textures: Vec<String>,
    /// Its light added (destination blend ONE), else blended over the scene.
    pub additive: bool,
    pub infos: HashMap<String, Info>,
}

impl Prim {
    fn info(&self, kind: &str) -> Option<&Info> {
        self.infos.get(kind)
    }
}

/// One `.fxs`.
#[derive(Clone, Debug, Default)]
pub struct System {
    pub name: String,
    /// Seconds it emits (played once), or of a loop.
    pub length: f32,
    /// PLAYMODE 2: it loops by itself.
    pub looped: bool,
    pub prims: Vec<Prim>,
}

/// A `.fxs` read: the lines `KEY: value`, the curves as `NAME:` then `FX_INTERP_DATA:`, `LOOPED`, `NUM_KEYS` and that
/// many `FX_KEYFLOAT_DATA:` `TIME` `VAL`.
pub fn parse(text: &str) -> Result<System, String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    fn value(l: &str) -> &str {
        l.split_once(':').map(|(_, v)| v.trim()).unwrap_or("")
    }
    let number = |l: &str| value(l).split_whitespace().next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let mut sys = System::default();
    let mut prim: Option<Prim> = None;
    let mut info: Option<(String, Info)> = None;
    let mut lengths = 0;
    let mut i = 0;
    let flush_info = |prim: &mut Option<Prim>, info: &mut Option<(String, Info)>| {
        if let (Some(p), Some((kind, inf))) = (prim.as_mut(), info.take()) {
            p.infos.insert(kind, inf);
        }
    };
    while i < lines.len() {
        let l = lines[i];
        if l == "FX_PRIM_EMITTER_DATA:" {
            flush_info(&mut prim, &mut info);
            if let Some(p) = prim.take() {
                sys.prims.push(p);
            }
            prim = Some(Prim::default());
        } else if let Some(kind) = l.strip_prefix("FX_INFO_").and_then(|k| k.strip_suffix("_DATA:")) {
            flush_info(&mut prim, &mut info);
            info = Some((kind.to_string(), Info::default()));
        } else if l.starts_with("TIMEMODEPRT:") {
            if let Some((_, inf)) = info.as_mut() {
                inf.mode = number(l) as u8;
            }
        } else if l.ends_with(':') && lines.get(i + 1) == Some(&"FX_INTERP_DATA:") {
            // A curve.
            let name = l.trim_end_matches(':').to_string();
            let count = lines.get(i + 3).map(|l| number(l) as usize).unwrap_or(0).min(64);
            let mut keys = Vec::with_capacity(count);
            let mut at = i + 4;
            for _ in 0..count {
                // FX_KEYFLOAT_DATA:, TIME:, VAL:
                let (Some(t), Some(v)) = (lines.get(at + 1), lines.get(at + 2)) else { break };
                keys.push((number(t), number(v)));
                at += 3;
            }
            // Out-of-order keys (the mod's files have some) sorted by their time.
            keys.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, inf)) = info.as_mut() {
                inf.curves.insert(name, Curve(keys));
            }
            i = at;
            continue;
        } else if l.starts_with("NAME:") {
            match prim.as_mut() {
                Some(p) => p.name = value(l).to_string(),
                None => sys.name = value(l).to_string(),
            }
        } else if l.starts_with("LENGTH:") && prim.is_none() {
            // The first LENGTH is the system's (a second one, 0, follows the loop interval).
            if lengths == 0 {
                sys.length = number(l);
            }
            lengths += 1;
        } else if l.starts_with("PLAYMODE:") && prim.is_none() {
            sys.looped = number(l) as u32 == 2;
        } else if l.starts_with("MATRIX:") {
            if let Some(p) = prim.as_mut() {
                let m: Vec<f32> = value(l).split_whitespace().filter_map(|v| v.parse().ok()).collect();
                if m.len() >= 12 {
                    p.offset = [m[9], m[10], m[11]];
                }
            }
        } else if l.starts_with("TEXTURE") && l.contains(':') && !l.starts_with("TEXTURES") {
            let t = value(l);
            if let Some(p) = prim.as_mut()
                && !t.is_empty()
                && !t.eq_ignore_ascii_case("NULL")
            {
                p.textures.push(t.to_ascii_lowercase());
            }
        } else if l.starts_with("DSTBLENDID:") {
            if let Some(p) = prim.as_mut() {
                p.additive = number(l) as u32 == 1;
            }
        }
        i += 1;
    }
    flush_info(&mut prim, &mut info);
    if let Some(p) = prim.take() {
        sys.prims.push(p);
    }
    if sys.prims.is_empty() {
        return Err("no emitter".into());
    }
    if sys.length <= 0.0 {
        sys.length = 0.05;
    }
    Ok(sys)
}

/// The folder of the `.fxs`.
fn folder() -> Option<std::path::PathBuf> {
    crate::characters::folder("goku", "fx", "LARP_GOKU_FX")
}

/// A system by name (the file's name, any case), read once.
pub fn system(name: &str) -> Option<Arc<System>> {
    static READ: OnceLock<Mutex<HashMap<String, Option<Arc<System>>>>> = OnceLock::new();
    let key = name.to_ascii_lowercase();
    let mut read = READ.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = read.get(&key) {
        return s.clone();
    }
    let found = folder().and_then(|dir| {
        let entries = std::fs::read_dir(&dir).ok()?;
        let path = entries.flatten().map(|e| e.path()).find(|p| {
            p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&key)) && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fxs"))
        })?;
        let bytes = std::fs::read(&path).ok()?;
        match parse(&String::from_utf8_lossy(&bytes)) {
            Ok(s) => {
                tracing::info!(name = %key, prims = s.prims.len(), length = s.length, looped = s.looped, "mod menu: GOKU, effect read");
                Some(Arc::new(s))
            }
            Err(err) => {
                tracing::warn!(name = %key, %err, "mod menu: GOKU, effect not read");
                None
            }
        }
    });
    if found.is_none() {
        tracing::warn!(name = %key, "mod menu: GOKU, effect not found");
    }
    read.insert(key, found.clone());
    found
}

/// Where a system plays and how: its place, its axes (right, ahead, up: the mod's systems are made with +Y ahead and
/// +Z up), a scale on its sizes, speeds and places, a colour over the file's (its brightness kept), a strength.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub at: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub scale: f32,
    pub tint: Option<[f32; 3]>,
    pub strength: f32,
    /// On the particles' speeds and forces (the mod's flames are launched at 100 m/s for 0.05 s: SA shows them a
    /// frame or two; here a few are held back to stay on the body).
    pub speed: f32,
    /// Its light added even where the file blends over the scene (an aura: the body seen through it).
    pub glow: bool,
    /// Its particles carried along when a held system moves (an aura on a body that flies: the player, 12/12, saw it
    /// left behind as a trail).
    pub carried: bool,
}

impl Place {
    /// At `at`, facing `ahead` (level or not), the world's up kept when it can be.
    pub fn facing(at: [f32; 3], ahead: [f32; 3]) -> Place {
        let n = |v: [f32; 3]| {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if l > 1e-5 { [v[0] / l, v[1] / l, v[2] / l] } else { [0.0, 1.0, 0.0] }
        };
        let f = n(ahead);
        let up0 = if f[2].abs() > 0.95 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
        // right = f x up0, up = right x f
        let r = n([f[1] * up0[2] - f[2] * up0[1], f[2] * up0[0] - f[0] * up0[2], f[0] * up0[1] - f[1] * up0[0]]);
        let u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
        Place { at, axes: [r, f, u], scale: 1.0, tint: None, strength: 1.0, speed: 1.0, glow: false, carried: false }
    }

    pub fn at(at: [f32; 3]) -> Place {
        Place { at, axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], scale: 1.0, tint: None, strength: 1.0, speed: 1.0, glow: false, carried: false }
    }

    pub fn scaled(mut self, k: f32) -> Place {
        self.scale = k;
        self
    }

    pub fn tinted(mut self, c: [f32; 3]) -> Place {
        self.tint = Some(c);
        self
    }

    pub fn strong(mut self, k: f32) -> Place {
        self.strength = k;
        self
    }

    pub fn carried(mut self) -> Place {
        self.carried = true;
        self
    }

    pub fn glowing(mut self) -> Place {
        self.glow = true;
        self
    }

    pub fn slowed(mut self, k: f32) -> Place {
        self.speed = k;
        self
    }

    fn local(&self, v: [f32; 3]) -> [f32; 3] {
        let a = &self.axes;
        [a[0][0] * v[0] + a[1][0] * v[1] + a[2][0] * v[2], a[0][1] * v[0] + a[1][1] * v[1] + a[2][1] * v[2], a[0][2] * v[0] + a[1][2] * v[1] + a[2][2] * v[2]]
    }
}

struct Instance {
    /// 0: played once; else held by its key (it plays while asked for every pass, looping).
    key: u64,
    sys: Arc<System>,
    place: Place,
    began: u64,
    /// The last pass it was asked for (a held one).
    asked: u64,
    /// Particles owed to each emitter (the fraction carried over).
    owed: Vec<f32>,
    last: u64,
}

#[derive(Clone)]
struct Particle {
    sys: Arc<System>,
    /// The held system's key that made it (0 for one played once).
    key: u64,
    prim: usize,
    place: Place,
    at: [f32; 3],
    vel: [f32; 3],
    born: u64,
    life: f32,
    roll: f32,
    spin: f32,
    texture: usize,
    /// Its own draws (0..1) for the curves' biases.
    luck: [f32; 3],
    /// The system's seconds when it started (curves in mode 0).
    sys_t: f32,
}

struct Engine {
    instances: Vec<Instance>,
    slots: Vec<Option<Particle>>,
    seed: u32,
    last: u64,
    /// What the last pass drew (for the tests and tools/preview-fx.py).
    drawn: Vec<Drawn>,
}

/// One particle as drawn: its sprite's name, centre, half size, colour, strength, turn, axis, and whether it is blended
/// over the scene.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub sprite: String,
    pub at: [f32; 3],
    pub half: f32,
    pub colour: [f32; 3],
    pub strength: f32,
    pub roll: f32,
    pub axis: [f32; 3],
    pub solid: bool,
}

static ENGINE: Mutex<Engine> = Mutex::new(Engine { instances: Vec::new(), slots: Vec::new(), seed: 0x9E37_79B9, last: 0, drawn: Vec::new() });

/// The particles the last pass drew.
pub fn drawn() -> Vec<Drawn> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner()).drawn.clone()
}

impl Engine {
    fn random(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// Plays `name` once at `place`. Nothing when the file is not there.
pub fn play(name: &str, place: Place, now: u64) {
    let Some(sys) = system(name) else { return };
    let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let owed = vec![0.0; sys.prims.len()];
    e.instances.push(Instance { key: 0, sys, place, began: now, asked: now, owed, last: now });
}

/// Keeps `name` playing at `place` under `key` (a looping aura, a beam's flame): asked for every pass, it moves with
/// the place given; not asked for 150 ms, it stops starting particles (those alive finish their lives).
pub fn hold(key: u64, name: &str, place: Place, now: u64) {
    let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let found = e.instances.iter_mut().find(|i| i.key == key && i.sys.name.eq_ignore_ascii_case(name)).map(|i| {
        let moved = [place.at[0] - i.place.at[0], place.at[1] - i.place.at[1], place.at[2] - i.place.at[2]];
        i.place = place;
        i.asked = now;
        moved
    });
    if let Some(moved) = found {
        if place.carried && moved.iter().any(|m| *m != 0.0) && key != 0 {
            for q in e.slots.iter_mut().flatten().filter(|q| q.key == key) {
                for k in 0..3 {
                    q.at[k] += moved[k];
                }
            }
        }
        return;
    }
    drop(e);
    let Some(sys) = system(name) else { return };
    let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let owed = vec![0.0; sys.prims.len()];
    e.instances.push(Instance { key, sys, place, began: now, asked: now, owed, last: now });
}

/// Stops every system held under `key` (its particles live on).
pub fn release(key: u64) {
    let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    e.instances.retain(|i| i.key != key);
}

/// Everything gone at once (the skin off).
pub fn clear() {
    let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    e.instances.clear();
    e.slots.clear();
}

/// Whether anything is playing or alive.
pub fn busy() -> bool {
    let e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    !e.instances.is_empty() || e.slots.iter().any(Option::is_some)
}

fn add(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

fn curve(p: &Prim, kind: &str, name: &str, t_sys: f32, t_life: f32, age: f32) -> Option<f32> {
    let info = p.info(kind)?;
    let c = info.get(name)?;
    Some(c.at(match info.mode {
        1 => t_life,
        2 => age,
        _ => t_sys,
    }))
}

/// One pass: the systems emit, the particles move, age and die. Their sprites into `out`, one per slot (an empty slot
/// is a glow of no size, kept so the slots after it keep their places).
pub fn step(now: u64, out: &mut Vec<[f32; ORB_FLOATS]>) {
    let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let dt = if e.last == 0 { 0.0 } else { (now.saturating_sub(e.last).min(100)) as f32 / 1000.0 };
    e.last = now;
    // Emission.
    let mut born: Vec<Particle> = Vec::new();
    let mut instances = std::mem::take(&mut e.instances);
    instances.retain_mut(|inst| {
        let age = now.saturating_sub(inst.began) as f32 / 1000.0;
        let held = inst.key != 0;
        if held && now.saturating_sub(inst.asked) > 150 {
            return false;
        }
        let length = inst.sys.length.max(0.01);
        // A held system loops (the mod's scripts start their short ones again every frame); a looping one too.
        let t_sys = if held || inst.sys.looped { age % length } else { age };
        if !held && !inst.sys.looped && age > length {
            return false;
        }
        let step_dt = now.saturating_sub(inst.last).min(100) as f32 / 1000.0;
        // The first pass of a system emits as if a pass had gone by (a one-shot of 0.05 s gets its particles).
        let step_dt = if inst.last == inst.began { step_dt.max(0.034) } else { step_dt };
        inst.last = now;
        for (k, p) in inst.sys.prims.iter().enumerate() {
            let rate = curve(p, "EMRATE", "RATE", t_sys, 0.0, 0.0).unwrap_or(0.0).max(0.0);
            inst.owed[k] += rate * step_dt;
            let mut n = inst.owed[k].floor() as usize;
            inst.owed[k] -= n as f32;
            // A one-shot's first pass: at least one of each emitter that emits at all.
            if n == 0 && rate > 0.0 && !held && !inst.sys.looped && step_dt > 0.0 && inst.owed[k] > 0.0 && age < 0.05 {
                n = 1;
                inst.owed[k] = 0.0;
            }
            for _ in 0..n.min(BURST) {
                born.push(Particle {
                    sys: inst.sys.clone(),
                    key: inst.key,
                    prim: k,
                    place: inst.place,
                    at: [0.0; 3],
                    vel: [0.0; 3],
                    born: now,
                    life: 0.0,
                    roll: 0.0,
                    spin: 0.0,
                    texture: 0,
                    luck: [0.0; 3],
                    sys_t: t_sys,
                });
            }
        }
        true
    });
    e.instances = instances;
    // The new ones placed and launched.
    for mut q in born {
        let p = &q.sys.prims[q.prim];
        let t = q.sys_t;
        let s = q.place.scale;
        let life = curve(p, "EMLIFE", "LIFE", t, 0.0, 0.0).unwrap_or(1.0) + e.random() * curve(p, "EMLIFE", "BIAS", t, 0.0, 0.0).unwrap_or(0.0);
        q.life = life.max(SHORTEST);
        let speed = curve(p, "EMSPEED", "SPEED", t, 0.0, 0.0).unwrap_or(0.0) + e.random() * curve(p, "EMSPEED", "BIAS", t, 0.0, 0.0).unwrap_or(0.0);
        let mut dir = [
            curve(p, "EMDIR", "DIRX", t, 0.0, 0.0).unwrap_or(0.0),
            curve(p, "EMDIR", "DIRY", t, 0.0, 0.0).unwrap_or(0.0),
            curve(p, "EMDIR", "DIRZ", t, 0.0, 0.0).unwrap_or(1.0),
        ];
        let l = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        dir = if l > 1e-5 { [dir[0] / l, dir[1] / l, dir[2] / l] } else { [0.0, 0.0, 1.0] };
        // Spread: an angle off the direction between MIN and MAX degrees, round it at random.
        let (amin, amax) = (curve(p, "EMANGLE", "MIN", t, 0.0, 0.0).unwrap_or(0.0), curve(p, "EMANGLE", "MAX", t, 0.0, 0.0).unwrap_or(0.0));
        let off = (amin + (amax - amin) * e.random()).to_radians();
        let round = e.random() * std::f32::consts::TAU;
        let other = if dir[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let u = {
            let c = cross(dir, other);
            let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt().max(1e-5);
            [c[0] / l, c[1] / l, c[2] / l]
        };
        let v = cross(dir, u);
        let side = add([u[0] * round.cos(), u[1] * round.cos(), u[2] * round.cos()], v, round.sin());
        let way = add([dir[0] * off.cos(), dir[1] * off.cos(), dir[2] * off.cos()], side, off.sin());
        // Where in the emitter: a ball of RADIUS, a box of the SIZE ranges, the prim's offset and EMPOS.
        let radius = curve(p, "EMSIZE", "RADIUS", t, 0.0, 0.0).unwrap_or(0.0);
        let mut local = p.offset;
        for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
            let lo = curve(p, "EMSIZE", &format!("SIZEMIN{axis}"), t, 0.0, 0.0).unwrap_or(0.0);
            let hi = curve(p, "EMSIZE", &format!("SIZEMAX{axis}"), t, 0.0, 0.0).unwrap_or(0.0);
            local[k] += lo + (hi - lo) * e.random();
            local[k] += curve(p, "EMPOS", axis, t, 0.0, 0.0).unwrap_or(0.0);
        }
        if radius > 0.0 {
            let r = radius * e.random().cbrt();
            local = add(local, way, r);
        }
        q.at = add(q.place.at, q.place.local(local), s);
        let speed = speed * s * q.place.speed;
        q.vel = q.place.local([way[0] * speed, way[1] * speed, way[2] * speed]);
        let (rmin, rmax) = (curve(p, "EMROTATION", "ANGLEMIN", t, 0.0, 0.0).unwrap_or(0.0), curve(p, "EMROTATION", "ANGLEMAX", t, 0.0, 0.0).unwrap_or(0.0));
        q.roll = (rmin + (rmax - rmin) * e.random()).to_radians();
        let cw = e.random() < 0.5;
        let (lo, hi) = if cw { ("MINCW", "MAXCW") } else { ("MINCCW", "MAXCCW") };
        let lo = curve(p, "ROTSPEED", lo, t, 0.0, 0.0).unwrap_or(0.0);
        let hi = curve(p, "ROTSPEED", hi, t, 0.0, 0.0).unwrap_or(0.0);
        q.spin = (lo + (hi - lo) * e.random()).to_radians() * if cw { 1.0 } else { -1.0 };
        q.texture = if p.textures.len() > 1 && p.info("ANIMTEX").is_none() { (e.random() * p.textures.len() as f32) as usize % p.textures.len() } else { 0 };
        q.luck = [e.random(), e.random(), e.random()];
        // Into a free slot; the oldest one if none.
        if e.slots.len() < SLOTS {
            if let Some(free) = e.slots.iter().position(Option::is_none) {
                e.slots[free] = Some(q);
            } else {
                e.slots.push(Some(q));
            }
        } else if let Some(free) = e.slots.iter().position(Option::is_none) {
            e.slots[free] = Some(q);
        } else if let Some(old) = e.slots.iter().enumerate().min_by_key(|(_, s)| s.as_ref().map_or(0, |s| s.born)).map(|(k, _)| k) {
            e.slots[old] = Some(q);
        }
    }
    // Moved, aged, drawn.
    let mut drawn = Vec::new();
    for slot in e.slots.iter_mut() {
        let Some(q) = slot.as_mut() else {
            out.push([0.0; ORB_FLOATS]);
            continue;
        };
        let age = now.saturating_sub(q.born) as f32 / 1000.0;
        if age >= q.life {
            *slot = None;
            out.push([0.0; ORB_FLOATS]);
            continue;
        }
        let p = &q.sys.prims[q.prim];
        let k = age / q.life;
        let t = q.sys_t + age;
        let s = q.place.scale;
        let force = [
            curve(p, "FORCE", "FORCEX", t, k, age).unwrap_or(0.0),
            curve(p, "FORCE", "FORCEY", t, k, age).unwrap_or(0.0),
            curve(p, "FORCE", "FORCEZ", t, k, age).unwrap_or(0.0),
        ];
        let force = q.place.local(force);
        q.vel = add(q.vel, force, dt * s * q.place.speed);
        if let Some(f) = curve(p, "FRICTION", "FRICTION", t, k, age) {
            let keep = (1.0 - f * dt).clamp(0.0, 1.0);
            q.vel = [q.vel[0] * keep, q.vel[1] * keep, q.vel[2] * keep];
        }
        q.at = add(q.at, q.vel, dt);
        q.roll += q.spin * dt;
        let sx = curve(p, "SIZE", "SIZEX", t, k, age).unwrap_or(1.0) + q.luck[0] * curve(p, "SIZE", "SIZEXBIAS", t, k, age).unwrap_or(0.0);
        let sy = curve(p, "SIZE", "SIZEY", t, k, age).unwrap_or(1.0) + q.luck[1] * curve(p, "SIZE", "SIZEYBIAS", t, k, age).unwrap_or(0.0);
        let (kind, bright) = if p.info("COLOURBRIGHT").is_some() { ("COLOURBRIGHT", true) } else { ("COLOUR", false) };
        let c = |n: &str, d: f32| curve(p, kind, n, t, k, age).unwrap_or(d) / 255.0;
        let mut colour = [c("RED", 255.0), c("GREEN", 255.0), c("BLUE", 255.0)];
        let mut alpha = c("ALPHA", 255.0);
        if bright {
            alpha *= 1.0 + curve(p, kind, "BIAS", t, k, age).unwrap_or(0.0) / 64.0;
        }
        if let Some(tint) = q.place.tint {
            let lum = colour[0].max(colour[1]).max(colour[2]).max(0.25);
            colour = [tint[0] * lum, tint[1] * lum, tint[2] * lum];
        }
        // A colour of nothing on an added sprite is nothing (the mod's red channel at 0 on a blue fire is meant).
        let texture = match p.info("ANIMTEX") {
            Some(_) if p.textures.len() > 1 => {
                let f = curve(p, "ANIMTEX", "ANIM", t, k, age).unwrap_or(k * p.textures.len() as f32);
                (f.max(0.0) as usize).min(p.textures.len() - 1)
            }
            _ => q.texture.min(p.textures.len().saturating_sub(1)),
        };
        let Some(name) = p.textures.get(texture) else {
            out.push([0.0; ORB_FLOATS]);
            continue;
        };
        let half = 0.5 * sx.max(sy).max(0.01) * s;
        let flat = p.info("FLAT").is_some();
        let axis = if flat { q.place.axes[2] } else { [0.0; 3] };
        let strength = alpha * q.place.strength;
        let solid = !p.additive && !q.place.glow;
        drawn.push(Drawn { sprite: format!("dz_{name}"), at: q.at, half, colour, strength, roll: q.roll, axis, solid });
        let sprite = crate::sprites::orb(&format!("dz_{name}"), q.at, half, colour, strength, axis, q.roll, solid)
            .or_else(|| crate::sprites::orb(name, q.at, half, colour, strength, axis, q.roll, solid));
        out.push(sprite.unwrap_or([0.0; ORB_FLOATS]));
    }
    e.drawn = drawn;
    // The slots at the end that are free taken off (the list's length follows the alive ones).
    while e.slots.last().is_some_and(Option::is_none) {
        e.slots.pop();
        out.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "FX_SYSTEM_DATA:\n109\n\nNAME: test\nLENGTH: 0.500\nLOOPINTERVALMIN: 0.000\nLENGTH: 0.000\nPLAYMODE: 2\nNUM_PRIMS: 1\nFX_PRIM_EMITTER_DATA:\n\nFX_PRIM_BASE_DATA:\nNAME: glow\nMATRIX: 1.000 0.000 0.000 0.000 1.000 0.000 0.000 0.000 1.000 0.000 0.000 0.500 \nTEXTURE: goku_s\nTEXTURE2: NULL\nALPHAON: 1\nSRCBLENDID: 4\nDSTBLENDID: 5\n\nNUM_INFOS: 2\nFX_INFO_EMRATE_DATA:\nRATE:\nFX_INTERP_DATA:\nLOOPED: 0\nNUM_KEYS: 2\nFX_KEYFLOAT_DATA:\nTIME: 0.000\nVAL: 10.000\nFX_KEYFLOAT_DATA:\nTIME: 1.000\nVAL: 30.000\n\nFX_INFO_SIZE_DATA:\nTIMEMODEPRT: 1\nSIZEX:\nFX_INTERP_DATA:\nLOOPED: 0\nNUM_KEYS: 1\nFX_KEYFLOAT_DATA:\nTIME: 0.000\nVAL: 3.500\n";

    #[test]
    fn a_system_reads_with_its_emitter_textures_and_curves() {
        let s = parse(SAMPLE).expect("reads");
        assert_eq!(s.name, "test");
        assert!(s.looped);
        assert!((s.length - 0.5).abs() < 1e-6);
        assert_eq!(s.prims.len(), 1);
        let p = &s.prims[0];
        assert_eq!(p.textures, vec!["goku_s".to_string()]);
        assert!(!p.additive, "DSTBLENDID 5 blends over the scene");
        assert_eq!(p.offset, [0.0, 0.0, 0.5]);
        let rate = p.infos["EMRATE"].curves["RATE"].clone();
        assert!((rate.at(0.5) - 20.0).abs() < 1e-4, "linear between keys");
        assert!((rate.at(9.0) - 30.0).abs() < 1e-4, "held past the last");
        assert_eq!(p.infos["SIZE"].mode, 1);
    }

    #[test]
    fn a_place_facing_a_way_keeps_its_axes_square() {
        let p = Place::facing([0.0; 3], [1.0, 1.0, 0.0]);
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let [r, f, u] = p.axes;
        assert!(dot(r, f).abs() < 1e-5 && dot(r, u).abs() < 1e-5 && dot(f, u).abs() < 1e-5);
        assert!((u[2] - 1.0).abs() < 1e-5, "up stays up for a level way");
        let ahead = p.local([0.0, 1.0, 0.0]);
        assert!((ahead[0] - ahead[1]).abs() < 1e-5 && ahead[0] > 0.0);
    }

    /// Writes what `LARP_FX_PREVIEW` (`name[,name..]`, the seconds, the file, an `@` between them) draws after playing held that long at the origin
    /// facing +y, for tools/preview-fx.py (outside the repository: nothing to run else).
    #[test]
    fn a_preview_is_written_when_asked() {
        let Some(ask) = std::env::var("LARP_FX_PREVIEW").ok() else { return };
        let mut parts = ask.split('@');
        let (names, secs, out) = (parts.next().unwrap(), parts.next().unwrap().parse::<f32>().unwrap(), parts.next().unwrap());
        let speed = std::env::var("LARP_FX_SPEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0f32);
        let scale = std::env::var("LARP_FX_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0f32);
        clear();
        let mut now = 1000u64;
        let mut sink = Vec::new();
        while (now - 1000) as f32 / 1000.0 < secs {
            for (k, n) in names.split(',').enumerate() {
                hold(k as u64 + 1, n, Place::facing([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]).scaled(scale).slowed(speed), now);
            }
            sink.clear();
            step(now, &mut sink);
            now += 33;
        }
        let mut text = String::new();
        for d in drawn() {
            text += &format!("{} {} {} {} {} {} {} {} {} {} {} {} {} {}\n", d.sprite, d.at[0], d.at[1], d.at[2], d.half, d.colour[0], d.colour[1], d.colour[2], d.strength, d.roll, d.axis[0], d.axis[1], d.axis[2], d.solid as u8);
        }
        std::fs::write(out, text).unwrap();
    }

    /// The mod's own files, when `LARP_GOKU_FX` names their folder (outside the repository): every one reads, with an
    /// emitter that has a texture.
    #[test]
    fn the_mods_effects_read_when_named() {
        let Some(dir) = std::env::var_os("LARP_GOKU_FX") else { return };
        let mut n = 0;
        for e in std::fs::read_dir(dir).expect("folder").flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("fxs")) {
                let s = parse(&String::from_utf8_lossy(&std::fs::read(&p).unwrap())).unwrap_or_else(|err| panic!("{}: {err}", p.display()));
                assert!(s.prims.iter().any(|p| !p.textures.is_empty()), "{}", p.display());
                n += 1;
            }
        }
        assert!(n > 100, "{n} effects");
    }
}
