//! LOCAL (SUKUNA, 11/12/2026): baked animation clips. A `.vanm` (tools/bake-sa-ifp.py, from the San Andreas mod's
//! `.ifp` the player allowed) holds the positions of our 64 joints ([`crate::scene::JOINTS`]) at a fixed rate, in the
//! model's frame (x right, y front, z up, metres, about the ped's centre). One clip plays at a time on the player's
//! drawing: the game adapter asks [`playing`] each pass and sets the skeleton it draws from it
//! ([`place`]), blended in and out over [`BLEND`] milliseconds. The files are read once, when first asked for, from
//! `characters\sukuna\anims` beside the models (or `LARP_MOD_ANIMS`). Nothing is read while no clip was ever asked.
//!
//! LOCAL (VICE SOULS step 0B, 12/12/2026): a version 2 file (docs/custom/VICESOULS_SPEC_0A.md, written by
//! tools/vsanim) carries its skeleton and local rotations (and the translations of a few bones) instead of positions;
//! it is read into the same positions by forward kinematics over its own rest pose ([`crate::skel`]), so everything
//! that plays a clip plays it unchanged, and its rotations, events and provenance stay at hand for the rotation path
//! to come. A v1 file is read as before: no conversion, no estimated rotations.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::scene::JOINTS;

pub type Skeleton = [[f32; 3]; JOINTS.len()];

/// Milliseconds a clip takes to come over the title's pose, and to leave it.
pub const BLEND: u64 = 120;

/// A baked clip: its frames a second and its frames.
pub struct Clip {
    pub rate: f32,
    pub frames: Vec<Skeleton>,
    /// What a version 2 file carries beyond its positions; `None` for a version 1 file.
    pub rotations: Option<Box<Rotations>>,
}

/// A version 2 clip's own data (step 0B): its skeleton, one local pose a frame, its events and where it came from.
pub struct Rotations {
    pub skeleton: crate::skel::Skeleton,
    pub poses: Vec<crate::skel::Pose>,
    pub events: Vec<Event>,
    /// The `[provenance]` table of the file, as text (`source`, `origin`, `converter`, `licence`...).
    pub provenance: String,
    /// What the clip asks of its root's travel: `keep` (the pose carries it: a dash that moves the body), `none`
    /// (the file has none), `extract` (the travel is for the one who moves the body, the drawn pose stays in place:
    /// what [`place`] does). Per technique, from the file; the title's ped is never moved by the clip itself.
    pub root_motion: String,
    /// Each joint of the drawing's bone in `skeleton`.
    pub order: [usize; JOINTS.len()],
}

/// An event of a clip: at `frame`, of `kind` (`hit_on`, `hit_off`, `sound`, `custom`...), with its payload table.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub frame: u32,
    pub kind: String,
    pub payload: toml::Table,
}

impl Clip {
    pub fn parse(b: &[u8]) -> Result<Clip, String> {
        let u = |at: usize| b.get(at..at + 4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).ok_or("short file");
        if b.get(..4) != Some(b"VANM") {
            return Err("not a VANM file".into());
        }
        match u(4)? {
            1 => {}
            2 => return Self::parse_v2(b),
            v => return Err(format!("VANM version {v}: only 1 and 2 are read")),
        }
        let (rate, count, joints) = (u(8)?, u(12)? as usize, u(16)? as usize);
        if joints != JOINTS.len() || !(1..=240).contains(&rate) || count == 0 || count > 100_000 {
            return Err(format!("unexpected clip: {joints} joints, {rate} frames a second, {count} frames"));
        }
        let data = b.get(20..20 + count * joints * 12).ok_or("short clip")?;
        let mut frames = Vec::with_capacity(count);
        for f in data.chunks_exact(joints * 12) {
            let mut s = [[0.0f32; 3]; JOINTS.len()];
            for (j, c) in f.chunks_exact(12).enumerate() {
                for k in 0..3 {
                    s[j][k] = f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap());
                }
                if !s[j].iter().all(|v| v.is_finite() && v.abs() < 100.0) {
                    return Err("a joint out of range".into());
                }
            }
            frames.push(s);
        }
        Ok(Clip { rate: rate as f32, frames, rotations: None })
    }

    /// A version 2 file: `VANM`, 2, the length of its TOML header, the header, then a frame's local rotations
    /// (f32 x, y, z, w per bone) frame after frame, then the translations (f32 x 3 per translated bone a frame).
    /// Its skeleton must name every joint of the drawing (a clip of another skeleton is retargeted by the tools
    /// first); its positions are derived over its own rest pose.
    fn parse_v2(b: &[u8]) -> Result<Clip, String> {
        use crate::skel::{Pose, Skeleton as Bones};
        let u = |at: usize| b.get(at..at + 4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).ok_or("short file");
        let len = u(8)? as usize;
        if len == 0 || len > 1 << 20 {
            return Err(format!("a header of {len} bytes"));
        }
        let text = std::str::from_utf8(b.get(12..12 + len).ok_or("short header")?).map_err(|e| format!("header not UTF-8: {e}"))?;
        let table = text.parse::<toml::Table>().map_err(|e| format!("header: {e}"))?;
        let skeleton = Bones::from_toml(&table)?;
        let number = |k: &str| table.get(k).and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64))).ok_or(format!("no {k}"));
        let (rate, count) = (number("rate")?, number("frames")? as usize);
        if !(1.0..=240.0).contains(&rate) || count == 0 || count > 100_000 {
            return Err(format!("unexpected clip: {rate} frames a second, {count} frames"));
        }
        if !skeleton.covers_joints() {
            return Err(format!("a clip of skeleton {}: it does not name every joint of the drawing (retarget it first)", skeleton.name));
        }
        let n = skeleton.len();
        let translated: Vec<usize> = match table.get("tracks").and_then(|t| t.get("translation")) {
            None => Vec::new(),
            Some(v) if v.as_str() == Some("all") => (0..n).collect(),
            Some(v) if v.as_str() == Some("none") => Vec::new(),
            Some(v) => v
                .as_array()
                .ok_or("tracks.translation: not a list")?
                .iter()
                .map(|name| name.as_str().and_then(|s| skeleton.index(s)).ok_or(format!("tracks.translation: {name} is not a bone")))
                .collect::<Result<_, _>>()?,
        };
        let f = |at: usize| b.get(at..at + 4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).ok_or("short tracks");
        let mut at = 12 + len;
        let rot_bytes = count * n * 16;
        let tr_bytes = count * translated.len() * 12;
        if b.len() < at + rot_bytes + tr_bytes {
            return Err(format!("short tracks: {} bytes for {count} frames of {n} bones", b.len() - at));
        }
        let mut poses = Vec::with_capacity(count);
        for _ in 0..count {
            let mut rotations = Vec::with_capacity(n);
            for _ in 0..n {
                let q = [f(at)?, f(at + 4)?, f(at + 8)?, f(at + 12)?];
                let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
                if !(0.99..=1.01).contains(&l) {
                    return Err("a rotation that is not unit".into());
                }
                rotations.push(q);
                at += 16;
            }
            poses.push(Pose { rotations, translations: vec![None; n] });
        }
        for pose in &mut poses {
            for &i in &translated {
                let t = [f(at)?, f(at + 4)?, f(at + 8)?];
                if !t.iter().all(|v| v.is_finite() && v.abs() < 100.0) {
                    return Err("a translation out of range".into());
                }
                pose.translations[i] = Some(t);
                at += 12;
            }
        }
        let mut frames = Vec::with_capacity(count);
        for pose in &poses {
            let s = skeleton.joints(pose).ok_or("joints")?;
            if !s.iter().all(|j| j.iter().all(|v| v.is_finite() && v.abs() < 100.0)) {
                return Err("a joint out of range".into());
            }
            frames.push(s);
        }
        let events = table
            .get("events")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|e| {
                        let e = e.as_table()?;
                        Some(Event {
                            frame: e.get("frame")?.as_integer()? as u32,
                            kind: e.get("kind")?.as_str()?.to_owned(),
                            payload: e.get("payload").and_then(|p| p.as_table()).cloned().unwrap_or_default(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let provenance = table.get("provenance").and_then(|p| p.as_table()).map(|p| toml::to_string(p).unwrap_or_default()).unwrap_or_default();
        let root_motion = match table.get("root_motion").and_then(|v| v.as_str()).unwrap_or("keep") {
            m @ ("none" | "keep" | "extract") => m.to_owned(),
            other => return Err(format!("root_motion {other:?}: none, keep or extract")),
        };
        let mut order = [0usize; JOINTS.len()];
        for (j, (name, _)) in JOINTS.iter().enumerate() {
            order[j] = skeleton.index(name).ok_or("joints")?;
        }
        Ok(Clip { rate: rate as f32, frames, rotations: Some(Box::new(Rotations { skeleton, poses, events, provenance, root_motion, order })) })
    }

    /// The events between two times of the clip (milliseconds, `prev` excluded, `now` included): what a technique
    /// fires as the clip plays (a hit window opening, a sound).
    pub fn events_between(&self, prev_ms: f32, now_ms: f32) -> Vec<&Event> {
        let Some(r) = &self.rotations else { return Vec::new() };
        let frame = |ms: f32| ms / 1000.0 * self.rate;
        let (a, b) = (frame(prev_ms), frame(now_ms));
        r.events.iter().filter(|e| (e.frame as f32) > a && (e.frame as f32) <= b).collect()
    }

    /// The travel of the root (the pelvis) over the ground from the first frame to `ms` into the clip (metres, x and
    /// y of the model's frame): what a technique that moves the body hands to whoever moves it. [`place`] leaves it
    /// out of the drawing.
    pub fn travel(&self, ms: f32) -> [f32; 2] {
        let p = self.at(ms);
        let o = self.frames[0];
        [p[0][0] - o[0][0], p[0][1] - o[0][1]]
    }

    /// What the file asks of the root's travel (`keep`, `none`, `extract`; `keep` for a version 1 file).
    pub fn root_motion(&self) -> &str {
        self.rotations.as_ref().map_or("keep", |r| r.root_motion.as_str())
    }

    /// How fast a clip that walks or runs on the spot goes over the ground (metres a second): what its toes do under its
    /// pelvis while they are down. `None`: no foot of it stays down and goes back.
    pub fn stride(&self) -> Option<f32> {
        const TOES: [usize; 2] = [13, 17];
        /// Down: no higher than this over the lowest it ever is.
        const DOWN: f32 = 0.045;
        let mut back = Vec::new();
        for toe in TOES {
            let low = self.frames.iter().map(|f| f[toe][2]).fold(f32::INFINITY, f32::min);
            for w in self.frames.windows(2).filter(|w| w.iter().all(|f| f[toe][2] <= low + DOWN)) {
                let ahead = |f: &Skeleton| f[toe][1] - f[0][1];
                back.push((ahead(&w[0]) - ahead(&w[1])) * self.rate);
            }
        }
        back.sort_by(f32::total_cmp);
        back.get(back.len() / 2).copied().filter(|v| back.len() >= 4 && *v > 0.3)
    }

    /// The moment (ms) of the clip's first event of this kind.
    pub fn mark(&self, kind: &str) -> Option<u64> {
        self.rotations.as_ref()?.events.iter().find(|e| e.kind == kind).map(|e| (e.frame as f32 / self.rate * 1000.0) as u64)
    }

    /// The hit windows of the clip, (opening ms, closing ms, id) in clip time; a window never closed ends with the
    /// clip.
    pub fn hit_windows(&self) -> Vec<(f32, f32, i64)> {
        let Some(r) = &self.rotations else { return Vec::new() };
        let ms = |f: u32| f as f32 / self.rate * 1000.0;
        let mut out = Vec::new();
        for e in &r.events {
            let id = e.payload.get("id").and_then(|v| v.as_integer()).unwrap_or(0);
            match e.kind.as_str() {
                "hit_on" => out.push((ms(e.frame), self.length() as f32, id)),
                "hit_off" => {
                    if let Some(w) = out.iter_mut().rev().find(|w| w.2 == id && w.1 >= self.length() as f32) {
                        w.1 = ms(e.frame);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The pose (local rotations, translations) `ms` into a version 2 clip, rotations interpolated on the shortest
    /// arc, translations linearly; `None` for a version 1 file (positions only). Held at its last frame past the end.
    pub fn pose_at(&self, ms: f32) -> Option<crate::skel::Pose> {
        use crate::skel::slerp;
        let r = self.rotations.as_ref()?;
        let x = (ms.max(0.0) / 1000.0 * self.rate).min((r.poses.len() - 1) as f32);
        let (a, f) = (x.floor() as usize, x.fract());
        let b = (a + 1).min(r.poses.len() - 1);
        let (pa, pb) = (&r.poses[a], &r.poses[b]);
        Some(crate::skel::Pose {
            rotations: pa.rotations.iter().zip(&pb.rotations).map(|(p, q)| slerp(*p, *q, f)).collect(),
            translations: pa
                .translations
                .iter()
                .zip(&pb.translations)
                .map(|(p, q)| match (p, q) {
                    (Some(p), Some(q)) => Some([p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f, p[2] + (q[2] - p[2]) * f]),
                    (p, _) => *p,
                })
                .collect(),
        })
    }

    /// The clip's length in milliseconds.
    pub fn length(&self) -> u64 {
        ((self.frames.len() - 1) as f32 / self.rate * 1000.0) as u64
    }

    /// The pose `ms` into the clip (held at its last frame past the end).
    pub fn at(&self, ms: f32) -> Skeleton {
        let x = (ms.max(0.0) / 1000.0 * self.rate).min((self.frames.len() - 1) as f32);
        let (a, f) = (x.floor() as usize, x.fract());
        let b = (a + 1).min(self.frames.len() - 1);
        let mut s = self.frames[a];
        for j in 0..JOINTS.len() {
            for k in 0..3 {
                s[j][k] += (self.frames[b][j][k] - s[j][k]) * f;
            }
        }
        s
    }
}

/// Where the clips are: `LARP_MOD_ANIMS`, else `characters\sukuna\anims` found from GOJO's model
/// (`characters\gojo\models\gojo.vmdl`); a BT3 fighter's (named `gk_<style>_...`, GOKU's other ones `gk_...`) in his own
/// folder (`crate::fighters`).
fn folder(name: &str) -> Option<PathBuf> {
    let fighter = name.starts_with("gk_");
    if fighter { crate::fighters::of_clip(name).part("anims") } else { crate::characters::folder("sukuna", "anims", "LARP_MOD_ANIMS") }
}

/// The names that are another file's clip (`aliases.toml` beside a fighter's clips: forms that move alike share one file).
pub(crate) fn alias(name: &str) -> Option<&'static str> {
    use crate::fighters::{FIGHTERS, of_clip};
    static NAMES: [std::sync::OnceLock<HashMap<String, String>>; FIGHTERS.len()] = [const { std::sync::OnceLock::new() }; FIGHTERS.len()];
    if !name.starts_with("gk_") {
        return None;
    }
    let who = of_clip(name);
    let read = || toml::from_str(&std::fs::read_to_string(who.part("anims")?.join("aliases.toml")).ok()?).ok();
    let at = FIGHTERS.iter().position(|f| f == who)?;
    NAMES[at].get_or_init(|| read().unwrap_or_default()).get(name).map(String::as_str)
}

/// The clips of a fighter's style (`gk_<style>_`), read ahead on a thread of their own (a form taken: none of its moves
/// waits for the disk).
pub fn preload(prefix: String) {
    let Some(folder) = folder(&prefix) else { return };
    let _ = std::thread::Builder::new().name("vicesouls clips".into()).spawn(move || {
        let began = std::time::Instant::now();
        let names = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".vanm")?.to_owned()));
        let n = names.filter(|n| n.starts_with(&prefix)).filter(|n| clip(n).is_some()).count();
        tracing::info!(prefix, clips = n, ms = began.elapsed().as_millis() as u64, "mod menu: clips read ahead");
    });
}

/// Whether there is a file for the clip `name`, its own or the one it shares: asked of what a character may well not have.
pub fn there(name: &str) -> bool {
    let file = alias(name).unwrap_or(name);
    folder(file).is_some_and(|f| f.join(format!("{file}.vanm")).is_file())
}

static LOADED: Mutex<Option<HashMap<String, Option<Arc<Clip>>>>> = Mutex::new(None);

/// The clip `name` (a file `<name>.vanm`, lower case), read once; `None` when it is not there or not sound.
pub fn clip(name: &str) -> Option<Arc<Clip>> {
    if let Some(c) = LOADED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).get(name) {
        return c.clone();
    }
    if let Some(shared) = alias(name).filter(|a| *a != name).and_then(clip) {
        LOADED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(name.to_owned(), Some(shared.clone()));
        return Some(shared);
    }
    // Read with nothing held: those already there stay at hand meanwhile.
    let read = folder(name).map(|f| f.join(format!("{name}.vanm"))).and_then(|p| match std::fs::read(&p) {
        Ok(b) => match Clip::parse(&b) {
            Ok(c) => Some(Arc::new(c)),
            Err(err) => {
                tracing::warn!(clip = name, %err, "mod menu: animation clip not sound");
                None
            }
        },
        Err(err) => {
            tracing::warn!(clip = name, path = %p.display(), %err, "mod menu: animation clip not read");
            None
        }
    });
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry(name.to_owned()).or_insert(read).clone()
}

/// What plays: the clip, when it began (the adapter's clock, milliseconds), its speed, when it is let go (`u64::MAX`:
/// at its end), and whether its last pose is held until [`stop`].
struct Playing {
    name: String,
    clip: Arc<Clip>,
    began: u64,
    speed: f32,
    hold: bool,
    stopped: Option<u64>,
    /// Begun over another clip: whole at once.
    warm: bool,
    /// Its body stood up (see [`play_upright`]).
    upright: bool,
    /// The part of the clip played (milliseconds into it): from, to (its end when `None`).
    from: f32,
    to: Option<f32>,
    /// A change made to each pose drawn, given how far into the part it is (0 to 1).
    edit: Option<fn(&mut Skeleton, f32)>,
    /// Played again and again until let go (a phase held: its last frame is its first).
    looped: bool,
    /// Milliseconds it takes to come in (over the title's pose, or over `over`) and to leave.
    blend_in: u64,
    blend_out: u64,
    /// What was drawn when it began (see [`play_phase`]): the pose, its rotations, its weight.
    over: Option<Box<(Skeleton, Option<crate::skel::Pose>, f32)>>,
    /// How the body's own nodes were turned then, if it has its own.
    over_nodes: Option<crate::skel::Pose>,
    over_bent: Vec<crate::nodes::Bent>,
    /// The trunk and arms turned up (radians) to the aim; version 2 clips only.
    lean: f32,
    /// The whole body turned up (radians) about its pelvis, to the way it flies.
    tilt: f32,
    /// Drawn from where the title's character stands rather than from its swaying pelvis.
    planted: bool,
    /// Milliseconds into the clip, when another clock than this one's says it ([`seek`]).
    at: Option<f32>,
    /// Since when it goes at another speed, where it was then (ms into the clip) and that speed ([`pace`]).
    paced: Option<(u64, f32, f32)>,
}

impl Playing {
    fn new(name: &str, clip: Arc<Clip>, began: u64, speed: f32, hold: bool) -> Playing {
        Playing {
            name: name.to_owned(),
            clip,
            began,
            speed: speed.clamp(0.05, 8.0),
            hold,
            stopped: None,
            warm: false,
            upright: false,
            from: 0.0,
            to: None,
            edit: None,
            looped: false,
            blend_in: BLEND,
            blend_out: BLEND,
            over: None,
            over_nodes: None,
            over_bent: Vec::new(),
            lean: 0.0,
            tilt: 0.0,
            planted: false,
            at: None,
            paced: None,
        }
    }

    /// Where it is at `now`: milliseconds into its clip, its loops not taken off.
    fn reached(&self, now: u64) -> f32 {
        self.at.unwrap_or_else(|| match self.paced {
            Some((since, ms, speed)) => ms + now.saturating_sub(since) as f32 * speed,
            None => self.from + now.saturating_sub(self.began) as f32 * self.speed,
        })
    }
}

/// One body's clips: what plays on it, and the nodes of the model it is drawn with, if it has its own
/// ([`crate::nodes`]). The player's is [`HIS`], what the functions of this module speak of.
pub struct Player {
    playing: Mutex<Option<Playing>>,
    /// A voice of its body's runs until then.
    speaks: std::sync::atomic::AtomicU64,
    nodes: fn() -> Option<Arc<crate::nodes::Nodes>>,
    /// Another model than the one `nodes` speaks of.
    wears: Mutex<Option<std::path::PathBuf>>,
}

pub static HIS: Player = Player::new(crate::features::goku_nodes);
/// The one he fights ([`crate::battle`]).
pub static RIVAL: Player = Player::new(crate::battle::nodes);
/// Their Stands ([`crate::stands`]): the player's, the other's.
pub static STANDS: [Player; 2] = [Player::new(crate::stands::his), Player::new(crate::stands::its)];
/// The bodies they call, so many of the player's, so many of the other's, drawn with their caller's model or one of their own
/// ([`crate::bodies`]). Nobody has more of them than that: what is not shown does not fight
/// ([`crate::remote::Body::shows`]).
/// Measured on the player's card (14/12): one more body is 0.08 ms of it and 0.01 ms to record.
pub const CALLED_EACH: usize = 8;
pub static CALLED: [[Player; CALLED_EACH]; 2] = [[const { Player::new(crate::features::goku_nodes) }; CALLED_EACH], [const { Player::new(crate::battle::nodes) }; CALLED_EACH]];
/// The doubles beside a movement of each (`crate::doubles`): the player's, the other's.
pub static DOUBLES: [[Player; crate::doubles::MOST]; 2] = [[const { Player::new(crate::features::goku_nodes) }; crate::doubles::MOST], [const { Player::new(crate::battle::nodes) }; crate::doubles::MOST]];
/// The double each sends off with his technique, he staying (NARUTO's Rasengan, 18/12 evening): the player's, the other's.
pub static SENT: [Player; 2] = [Player::new(crate::features::goku_nodes), Player::new(crate::battle::nodes)];

impl Player {
    pub const fn new(nodes: fn() -> Option<Arc<crate::nodes::Nodes>>) -> Player {
        Player { playing: Mutex::new(None), speaks: std::sync::atomic::AtomicU64::new(0), nodes, wears: Mutex::new(None) }
    }

    /// It is drawn with the model at `path` from now on (`None`: its own, as ever).
    pub fn wears(&self, path: Option<std::path::PathBuf>) {
        *self.wears.lock().unwrap_or_else(|e| e.into_inner()) = path;
    }

    fn nodes_now(&self) -> Option<Arc<crate::nodes::Nodes>> {
        match &*self.wears.lock().unwrap_or_else(|e| e.into_inner()) {
            Some(path) => crate::nodes::of(path),
            None => (self.nodes)(),
        }
    }

    /// It speaks until then (the clock of what it plays): a voice begins.
    pub fn speaks(&self, until: u64) {
        self.speaks.store(until, std::sync::atomic::Ordering::Relaxed);
    }

    /// See [`play_phase`].
    pub fn play_phase(&self, name: &str, began: u64, now: u64, how: Phase) -> bool {
        let Some(clip) = clip(name) else { return false };
        self.play_phase_clip(name, clip, began, now, how);
        true
    }

    fn play_phase_clip(&self, name: &str, clip: Arc<Clip>, began: u64, now: u64, how: Phase) {
        let nodes = self.nodes_now();
        let mut playing = self.playing.lock().unwrap_or_else(|e| e.into_inner());
        let was = playing.as_ref().and_then(|p| sample(p, now, nodes.as_deref()).map(|s| (s, (p.lean, p.tilt))));
        let (lean, tilt) = was.as_ref().map_or((0.0, 0.0), |w| w.1);
        let (over, over_nodes, over_bent) = was.map_or((None, None, Vec::new()), |(s, _)| (Some(Box::new((s.pose, s.local, s.weight))), s.nodes, s.bent));
        *playing = Some(Playing {
            looped: how.looped,
            blend_in: how.fade,
            blend_out: how.out,
            over,
            over_nodes,
            over_bent,
            lean,
            tilt,
            planted: how.planted,
            ..Playing::new(name, clip, began, how.speed, true)
        });
    }

    /// See [`seek`].
    pub fn seek(&self, ms: f32) {
        if let Some(p) = self.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            p.at = ms.is_finite().then_some(ms.max(0.0));
        }
    }

    /// See [`pace`].
    pub fn pace(&self, now: u64, speed: f32) {
        if let Some(p) = self.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
            && speed.is_finite()
        {
            p.paced = Some((now, p.reached(now), speed.clamp(0.05, 8.0)));
        }
    }

    /// See [`drawn`].
    pub fn drawn(&self, now: u64) -> Option<Drawn> {
        let nodes = self.nodes_now();
        let mut playing = self.playing.lock().unwrap_or_else(|e| e.into_inner());
        let p = playing.as_ref()?;
        let planted = p.planted;
        let Some(mut s) = sample(p, now, nodes.as_deref()) else {
            *playing = None;
            return None;
        };
        if let Some((w, _)) = &mut s.world
            && now < self.speaks.load(std::sync::atomic::Ordering::Relaxed)
        {
            w.face = w.face.speaking(now);
        }
        Some(Drawn { pose: s.pose, weight: s.weight, world: s.world, planted })
    }

    /// See [`stop_in`].
    pub fn stop_in(&self, now: u64, out: u64) {
        if let Some(p) = self.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
            && p.stopped.is_none()
        {
            (p.stopped, p.blend_out) = (Some(now), out);
        }
    }

    /// The whole body turned up or down, to the way it flies (radians).
    pub fn set_tilt(&self, pitch: f32) {
        if let Some(p) = self.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            p.tilt = if pitch.is_finite() { pitch.clamp(-TILT_MOST, TILT_MOST) } else { 0.0 };
        }
    }

    /// The trunk and the arms turned up or down to the aim (see [`set_lean`]).
    pub fn set_lean(&self, pitch: f32) {
        if let Some(p) = self.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            p.lean = if pitch.is_finite() { pitch.clamp(-LEAN_MOST, LEAN_MOST) } else { 0.0 };
        }
    }

    /// Where in its clip it is (ms).
    pub fn at(&self, now: u64) -> Option<f32> {
        self.playing.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|p| p.reached(now) - if p.at.is_some() { 0.0 } else { p.from })
    }

    /// What plays and is not being let go: its name, where it is in it (ms), whether it is at its end.
    pub fn moment(&self, now: u64) -> Option<(String, f32, bool)> {
        let playing = self.playing.lock().unwrap_or_else(|e| e.into_inner());
        let p = playing.as_ref().filter(|p| p.stopped.is_none())?;
        let end = p.to.unwrap_or(p.clip.length() as f32);
        let into = p.reached(now);
        let round = p.looped && end > p.from;
        Some((p.name.clone(), if round { p.from + (into - p.from) % (end - p.from) } else { into.min(end) }, !round && into >= end))
    }

    /// Nothing plays any more, at once.
    pub fn clear(&self) {
        *self.playing.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// The name of what plays and is not being let go.
    pub fn name(&self) -> Option<String> {
        self.playing.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|p| p.stopped.is_none()).map(|p| p.name.clone())
    }
}

/// Starts `name` at `now` (replacing what plays); whether the clip is there. `hold`: its last pose stays until
/// [`stop`].
pub fn play(name: &str, now: u64, speed: f32, hold: bool) -> bool {
    let Some(clip) = clip(name) else { return false };
    let mut playing = HIS.playing.lock().unwrap_or_else(|e| e.into_inner());
    // Started while another still plays: no blend in from the title's pose (the player, 11/12: in the domain the body
    // let go of its sign and turned each time the stance was played again).
    let warm = playing.as_ref().is_some_and(|p| p.stopped.is_none() && (p.hold || (now.saturating_sub(p.began) as f32 * p.speed) < p.clip.length() as f32));
    *playing = Some(Playing { warm, ..Playing::new(name, clip, now, speed, hold) });
    true
}

/// How [`play_phase`] plays a clip.
#[derive(Clone, Copy, Debug)]
pub struct Phase {
    pub speed: f32,
    /// Again and again until the next phase or [`stop`].
    pub looped: bool,
    /// Milliseconds over which it replaces what is drawn (0: at once, for clips made to follow one another).
    pub fade: u64,
    /// Milliseconds it takes to leave the drawing once let go.
    pub out: u64,
    /// See [`Drawn::planted`].
    pub planted: bool,
}

/// One phase of a technique: `name` from `began` (the moment the phase before it ended, which may be a little before
/// `now`: no time is lost between two clips made to follow one another), over what is drawn at `now`, pose to pose
/// (bone by bone when both carry rotations), never through the title's pose. Its last pose is held until the next
/// phase or [`stop`].
pub fn play_phase(name: &str, began: u64, now: u64, how: Phase) -> bool {
    HIS.play_phase(name, began, now, how)
}

/// Where what plays is, milliseconds into its clip: from now on it is told, not counted (a fight's clock stands still
/// while a blow stops the body, or while he runs at someone with his fist drawn back). Its fade goes on by itself.
pub fn seek(ms: f32) {
    HIS.seek(ms);
}

/// What plays goes on from where it is at another speed (1: as it was made): steps that follow the ground. Its fade goes on
/// by itself.
pub fn pace(now: u64, speed: f32) {
    HIS.pace(now, speed);
}

/// Whether a clip plays that is not being let go.
pub fn showing() -> bool {
    HIS.playing.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|p| p.stopped.is_none())
}

/// The trunk and the arms of what plays turned up (or down) by `pitch` radians, to the aim (a version 2 clip).
pub fn set_lean(pitch: f32) {
    HIS.set_lean(pitch);
}

/// The whole body of what plays turned up by `pitch` radians about its pelvis, to the way it goes in the air.
pub fn set_tilt(pitch: f32) {
    HIS.set_tilt(pitch);
}

const TILT_MOST: f32 = 1.4;

/// The most a technique turns the trunk and arms to its aim, and the trunk's share of it.
pub const LEAN_MOST: f32 = 0.9;
const LEAN_TRUNK: f32 = 0.45;

/// The palm of a hand in `pose`: the middle of its palm, and the way it faces (unit); `None` when the hand is not
/// whole. From the wrist and the knuckles drawn, so that a technique's energy sits where the hands are.
pub fn palm(pose: &Skeleton, right: bool) -> Option<([f32; 3], [f32; 3])> {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let wrist = pose[if right { 6 } else { 9 }];
    let knuckle = |f: usize| pose[crate::scene::finger_joint(right, f, 0)];
    let (index, middle, little) = (knuckle(1), knuckle(2), knuckle(4));
    let (x, a) = (sub(middle, wrist), sub(index, little));
    let n = [x[1] * a[2] - x[2] * a[1], x[2] * a[0] - x[0] * a[2], x[0] * a[1] - x[1] * a[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if !(l > 1e-6 && l.is_finite()) {
        return None;
    }
    let s = if right { -1.0 } else { 1.0 } / l;
    Some((std::array::from_fn(|k| wrist[k] + 0.7 * x[k]), [n[0] * s, n[1] * s, n[2] * s]))
}

/// As [`play`], the body stood up: the whole pose turned about the pelvis until the trunk (pelvis to neck) leans
/// [`LEAN_KEPT`] at most. For the San Andreas DBALL Z clips made for the air (GOKU, 12/12: its KAMEHAMEHA, its ki
/// blast lie the body down; on the ground the player saw him bent double, then upside down).
pub fn play_upright(name: &str, now: u64, speed: f32, hold: bool) -> bool {
    if !play(name, now, speed, hold) {
        return false;
    }
    if let Some(p) = HIS.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        p.upright = true;
    }
    true
}

/// As [`play`], only `from_ms` to `to_ms` of the clip (its last pose held when `hold`): the San Andreas mods' long
/// clips hold a technique's stages one after the other (GOKU's KAMEHAMEHA: the stance and cupped hands, then the thrust
/// of the HA, then the way back).
pub fn play_span(name: &str, now: u64, speed: f32, from_ms: f32, to_ms: f32, hold: bool) -> bool {
    if !play(name, now, speed, hold) {
        return false;
    }
    if let Some(p) = HIS.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let len = p.clip.length() as f32;
        p.from = from_ms.clamp(0.0, len);
        p.to = Some(to_ms.clamp(p.from, len));
    }
    true
}

/// As [`play`], `edit` changing each pose drawn (given how far into the clip it is, 0 to 1).
pub fn play_edited(name: &str, now: u64, speed: f32, hold: bool, edit: fn(&mut Skeleton, f32)) -> bool {
    if !play(name, now, speed, hold) {
        return false;
    }
    if let Some(p) = HIS.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        p.edit = Some(edit);
    }
    true
}

/// `edit` set on the clip playing (see [`play_edited`]); after [`play_span`] for a part of a clip edited.
pub fn set_edit(edit: fn(&mut Skeleton, f32)) {
    if let Some(p) = HIS.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        p.edit = Some(edit);
    }
}

/// Where joint `j` of the pose drawn at `now` is, in the model's frame about the title's pelvis (x right, y ahead,
/// z up; the clip's travel over the ground left out, as [`place`] does), and the clip's weight; `None` when nothing
/// plays. A technique puts its light where the hands are drawn.
pub fn joint(now: u64, j: usize) -> Option<([f32; 3], f32)> {
    let (pose, weight) = playing(now)?;
    let v = *pose.get(j)?;
    Some(([v[0] - pose[0][0], v[1] - pose[0][1], v[2]], weight))
}

/// The legs set still under the pelvis, straight and a little apart, the feet flat ahead (the player, 12/12: on a ki
/// blast "pourquoi il lève une jambe ? les deux jambes fixes"). Each leg keeps its bones' lengths.
pub fn still_legs(pose: &mut Skeleton) {
    let len = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    // A clip that crouches is stood up first, the whole body lifted (the feet would go into the ground).
    let dip = pose[0][2].min(0.0);
    if dip < 0.0 {
        for j in pose.iter_mut() {
            j[2] -= dip;
        }
    }
    let pelvis = pose[0];
    for (thigh, calf, foot, toe, side) in [(10usize, 11usize, 12usize, 13usize, 1.0f32), (14, 15, 16, 17, -1.0)] {
        let (a, b, c) = (len(pose[thigh], pose[calf]), len(pose[calf], pose[foot]), len(pose[foot], pose[toe]));
        let hip = [pelvis[0] + side * 0.1, pelvis[1], pelvis[2] - 0.05];
        pose[thigh] = hip;
        pose[calf] = [hip[0] + side * 0.03, hip[1] + 0.03, hip[2] - a];
        pose[foot] = [hip[0] + side * 0.05, hip[1] - 0.01, hip[2] - a - b];
        pose[toe] = [pose[foot][0] + side * 0.02, pose[foot][1] + c, pose[foot][2] - 0.04];
    }
}

/// An arm at rest: hanging at the side, the elbow a little bent.
pub fn arm_at_rest(pose: &mut Skeleton, right: bool) {
    let (s, e, h) = if right { (4, 5, 6) } else { (7, 8, 9) };
    let len = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let reach_len = (len(pose[s], pose[e]) + len(pose[e], pose[h])) * 0.95;
    let side = if right { 1.0 } else { -1.0 };
    let sh = pose[s];
    reach(pose, right, [sh[0] + side * 0.08, sh[1] + 0.06, sh[2] - reach_len]);
}

/// The joints that go with a hand (its frame's marks, its fingers), right then left.
const HAND_JOINTS: [[usize; 23]; 2] = {
    let mut out = [[0usize; 23]; 2];
    let mut side = 0;
    while side < 2 {
        out[side][0] = if side == 0 { 6 } else { 9 };
        out[side][1] = if side == 0 { 20 } else { 22 };
        out[side][2] = if side == 0 { 21 } else { 23 };
        let mut k = 0;
        while k < 20 {
            out[side][3 + k] = if side == 0 { 24 } else { 44 } + k;
            k += 1;
        }
        side += 1;
    }
    out
};

/// The arm (`right`, else left) bent to put its hand at `target` (two bones, the elbow out and down), the hand and
/// its fingers carried and turned with the forearm. Positions only, as the drawing takes them.
pub fn reach(pose: &mut Skeleton, right: bool, target: [f32; 3]) {
    let (s, e, h) = if right { (4, 5, 6) } else { (7, 8, 9) };
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let len = |a: [f32; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let (sp, ep, hp) = (pose[s], pose[e], pose[h]);
    let (a, b) = (len(sub(ep, sp)), len(sub(hp, ep)));
    if a < 1e-3 || b < 1e-3 {
        return;
    }
    let to = sub(target, sp);
    let d = len(to).clamp(1e-3, a + b - 1e-3);
    let dir = [to[0] / len(to).max(1e-6), to[1] / len(to).max(1e-6), to[2] / len(to).max(1e-6)];
    let target = [sp[0] + dir[0] * d, sp[1] + dir[1] * d, sp[2] + dir[2] * d];
    let x = (a * a - b * b + d * d) / (2.0 * d);
    let hh = (a * a - x * x).max(0.0).sqrt();
    // The elbow's way: out to its side and down, square to the shoulder-to-hand line.
    let pole = [if right { 1.0 } else { -1.0 }, -0.2, -0.6];
    let along = pole[0] * dir[0] + pole[1] * dir[1] + pole[2] * dir[2];
    let mut perp = [pole[0] - dir[0] * along, pole[1] - dir[1] * along, pole[2] - dir[2] * along];
    let pl = len(perp);
    if pl < 1e-4 {
        perp = [0.0, 0.0, -1.0];
    } else {
        perp = [perp[0] / pl, perp[1] / pl, perp[2] / pl];
    }
    let elbow = [sp[0] + dir[0] * x + perp[0] * hh, sp[1] + dir[1] * x + perp[1] * hh, sp[2] + dir[2] * x + perp[2] * hh];
    // The hand's joints turned as the forearm turned (Rodrigues), then carried to the target.
    let (f0, f1) = (sub(hp, ep), sub(target, elbow));
    let (n0, n1) = (len(f0), len(f1));
    let (u0, u1) = ([f0[0] / n0, f0[1] / n0, f0[2] / n0], [f1[0] / n1.max(1e-6), f1[1] / n1.max(1e-6), f1[2] / n1.max(1e-6)]);
    let k = [u0[1] * u1[2] - u0[2] * u1[1], u0[2] * u1[0] - u0[0] * u1[2], u0[0] * u1[1] - u0[1] * u1[0]];
    let (sn, cs) = (len(k), (u0[0] * u1[0] + u0[1] * u1[1] + u0[2] * u1[2]).clamp(-1.0, 1.0));
    let k = if sn > 1e-6 { [k[0] / sn, k[1] / sn, k[2] / sn] } else { [0.0, 0.0, 1.0] };
    for &j in &HAND_JOINTS[if right { 0 } else { 1 }] {
        let q = sub(pose[j], hp);
        let kxq = [k[1] * q[2] - k[2] * q[1], k[2] * q[0] - k[0] * q[2], k[0] * q[1] - k[1] * q[0]];
        let kq = k[0] * q[0] + k[1] * q[1] + k[2] * q[2];
        for i in 0..3 {
            pose[j][i] = target[i] + q[i] * cs + kxq[i] * sn + k[i] * kq * (1.0 - cs);
        }
    }
    pose[e] = elbow;
}

/// The lean an upright clip keeps (radians, 12 degrees).
pub const LEAN_KEPT: f32 = 0.21;

/// `pose` turned about its pelvis so that its trunk leans `LEAN_KEPT` at most from the vertical (z up).
pub fn stand(pose: &mut Skeleton) {
    let o = pose[0];
    let v = [pose[2][0] - o[0], pose[2][1] - o[1], pose[2][2] - o[2]];
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-4 || !l.is_finite() {
        return;
    }
    let d = [v[0] / l, v[1] / l, v[2] / l];
    let lean = d[2].clamp(-1.0, 1.0).acos();
    if lean <= LEAN_KEPT {
        return;
    }
    // About the axis d x z, by the lean less what is kept (Rodrigues).
    let axis = [d[1], -d[0], 0.0];
    let al = (axis[0] * axis[0] + axis[1] * axis[1]).sqrt();
    let k = if al < 1e-5 { [1.0, 0.0, 0.0] } else { [axis[0] / al, axis[1] / al, 0.0] };
    let a = lean - LEAN_KEPT;
    let (s, c) = a.sin_cos();
    for j in pose.iter_mut() {
        let p = [j[0] - o[0], j[1] - o[1], j[2] - o[2]];
        let kxp = [k[1] * p[2] - k[2] * p[1], k[2] * p[0] - k[0] * p[2], k[0] * p[1] - k[1] * p[0]];
        let kp = k[0] * p[0] + k[1] * p[1] + k[2] * p[2];
        for i in 0..3 {
            j[i] = o[i] + p[i] * c + kxp[i] * s + k[i] * kp * (1.0 - c);
        }
    }
}

/// Lets go of what plays (it blends out from `now`).
pub fn stop(now: u64) {
    if let Some(p) = HIS.playing.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        p.stopped.get_or_insert(now);
    }
}

/// [`stop`], over `out` milliseconds.
pub fn stop_in(now: u64, out: u64) {
    HIS.stop_in(now, out);
}

/// Whether the clip `name` plays and is not being let go.
pub fn plays(name: &str) -> bool {
    let Some(c) = clip(name) else { return false };
    HIS.playing.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|p| p.stopped.is_none() && Arc::ptr_eq(&p.clip, &c))
}

/// How far into the playing clip `now` is, as a fraction of its length (the San Andreas scripts time their hits by
/// it); `None` when nothing plays.
pub fn progress(now: u64) -> Option<f32> {
    let playing = HIS.playing.lock().unwrap_or_else(|e| e.into_inner());
    let p = playing.as_ref()?;
    let end = p.to.unwrap_or(p.clip.length() as f32);
    Some((now.saturating_sub(p.began) as f32 * p.speed / (end - p.from).max(1.0)).min(1.0))
}

/// The pose to draw at `now` and its weight over the title's (0 to 1), in the model's frame; `None` when nothing
/// plays (a finished clip is dropped here).
pub fn playing(now: u64) -> Option<(Skeleton, f32)> {
    drawn(now).map(|d| (d.pose, d.weight))
}

/// The rotations of a pose ([`JOINTS`]' order, the model's frame), and the bones whose place in their parent the clip
/// moves (the trunk and shoulders of a body retargeted from another): each a joint and its place there.
#[derive(Clone, Debug)]
pub struct Turns {
    pub rotations: [crate::skel::Quat; JOINTS.len()],
    pub moved: Vec<(u8, [f32; 3])>,
    /// The body's own nodes in the model's frame, for a model that has its own ([`crate::nodes`]), and their share.
    pub nodes: Option<(Vec<crate::skel::Quat>, f32)>,
    /// Those of them out of their place or stretched.
    pub bent: Vec<crate::nodes::Bent>,
    pub face: crate::nodes::Face,
}

/// What [`drawn`] gives: the pose, its weight over the title's (0 to 1), and its bones' rotations when the clip
/// carries them.
pub struct Drawn {
    pub pose: Skeleton,
    pub weight: f32,
    /// The rotations, and their share of `weight` (under 1 while a clip of positions alone gives way to them).
    pub world: World,
    /// Whether to set it where the title's character stands (its centre) rather than on its pelvis, which sways with
    /// the title's own animation under it.
    pub planted: bool,
}

/// The pose to draw at `now`, with its rotations if it has some; `None` when nothing plays (a finished clip is
/// dropped here).
pub fn drawn(now: u64) -> Option<Drawn> {
    HIS.drawn(now)
}

/// The rotations drawn and their share (see [`Drawn`]).
pub type World = Option<(Turns, f32)>;

/// What [`sample`] gives: the pose, its local rotations, those of the body's own nodes, its world rotations (see
/// [`Drawn`]) and its weight.
struct Sample {
    pose: Skeleton,
    local: Option<crate::skel::Pose>,
    nodes: Option<crate::skel::Pose>,
    bent: Vec<crate::nodes::Bent>,
    world: World,
    weight: f32,
}

/// `p` at `now`, on a body with these nodes of its own (or none); `None` once it has left.
fn sample(p: &Playing, now: u64, nodes: Option<&crate::nodes::Nodes>) -> Option<Sample> {
    let age = now.saturating_sub(p.began);
    let end = p.to.unwrap_or(p.clip.length() as f32);
    let mut into = p.reached(now);
    if p.looped && end > p.from {
        into = p.from + (into - p.from) % (end - p.from);
    }
    // Let go at the end unless held.
    let out_from = p.stopped.or((!p.hold && p.at.is_none() && into >= end).then(|| p.began + ((end - p.from) / p.speed) as u64));
    let come = if p.warm || p.blend_in == 0 { 1.0 } else { (age as f32 / p.blend_in as f32).min(1.0) };
    let weight_out = out_from.map_or(1.0, |from| 1.0 - (now.saturating_sub(from) as f32 / p.blend_out.max(1) as f32).min(1.0));
    if weight_out <= 0.0 {
        return None;
    }
    let ms = into.min(end);
    // The rotations, unless the clip is changed by its positions.
    let turned = p.clip.rotations.as_deref().filter(|_| !p.upright && p.edit.is_none());
    let mut local = turned.and_then(|_| p.clip.pose_at(ms));
    let mut pose = if local.is_some() { [[0.0; 3]; JOINTS.len()] } else { p.clip.at(ms) };
    if p.upright {
        stand(&mut pose);
    }
    if let Some(edit) = p.edit {
        edit(&mut pose, ((into - p.from) / (end - p.from).max(1.0)).clamp(0.0, 1.0));
    }
    let mut weight_in = come;
    let mut share = 1.0;
    // Over what was drawn: eased, bone by bone when both carry rotations.
    let fading = p.over.as_deref().filter(|_| come < 1.0);
    let k = come * come * (3.0 - 2.0 * come);
    if let Some((_, was_local, was_weight)) = fading {
        weight_in = was_weight + (1.0 - was_weight) * k;
        match (&mut local, was_local) {
            (Some(l), Some(w)) if w.rotations.len() == l.rotations.len() => *l = crate::skel::blend(w, l, k, None),
            (Some(_), _) => share = k,
            _ => {}
        }
    } else if p.over.is_some() {
        weight_in = 1.0;
    }
    let mut world = None;
    let mut own: Option<(crate::skel::Pose, f32)> = None;
    let mut bent = Vec::new();
    if let (Some(r), Some(l)) = (turned, local.as_mut()) {
        // A pose already leant (`over` holds it as it was drawn) is leant by what is missing of it only.
        let lean = if share >= 1.0 && fading.is_some() { p.lean * k } else { p.lean };
        if lean != 0.0 {
            lean_pose(&r.skeleton, l, lean);
        }
        let tilt = if share >= 1.0 && fading.is_some() { p.tilt * k } else { p.tilt };
        if tilt != 0.0
            && let Some(pelvis) = r.skeleton.by_role("hips")
        {
            r.skeleton.turn(l, pelvis, crate::skel::about([1.0, 0.0, 0.0], tilt));
        }
        let at = r.skeleton.fk(l);
        for (j, v) in pose.iter_mut().enumerate() {
            *v = at[r.order[j]].1;
        }
        let moved = (0..JOINTS.len()).filter(|&j| r.skeleton.bones[r.order[j]].parent.is_some()).filter_map(|j| l.translations[r.order[j]].map(|t| (j as u8, t))).collect();
        // The body's own nodes, from its own movement; a clip it has none for is drawn by the joints, the one before
        // it giving way to it.
        let was = p.over_nodes.as_ref().filter(|w| fading.is_some() && nodes.is_some_and(|n| n.skeleton.len() == w.rotations.len()));
        own = match (nodes.and_then(|n| n.pose(&p.name, ms)), was) {
            (Some(now), Some(was)) => Some((crate::skel::blend(was, &now, k, None), 1.0)),
            (Some(now), None) => Some((now, if fading.is_some() { k } else { 1.0 })),
            (None, Some(was)) => Some((was.clone(), 1.0 - k)),
            (None, None) => None,
        };
        let mut turns = None;
        if let (Some((l, by)), Some(n)) = (own.as_mut(), nodes) {
            bent = n.bent(&p.name, ms);
            if was.is_some() {
                // What the clip before had bent goes back to its place, or to where this one has it.
                bent = crate::nodes::bent_between(&n.skeleton, &p.over_bent, &bent, k);
                l.translations.iter_mut().for_each(|t| *t = None);
                for x in &bent {
                    l.translations[usize::from(x.node)] = Some(x.place);
                }
            }
            if lean != 0.0 {
                lean_pose(&n.skeleton, l, lean);
            }
            if tilt != 0.0 {
                n.skeleton.turn(l, 0, crate::skel::about([1.0, 0.0, 0.0], tilt));
            }
            let at = n.skeleton.fk(l);
            n.place(&at, &mut pose, *by);
            turns = Some((at.iter().map(|a| a.0).collect(), *by));
        }
        world = Some((Turns { rotations: r.order.map(|i| at[i].0), moved, nodes: turns, bent: bent.clone(), face: crate::nodes::face(Some(&p.name), now) }, share));
    }
    if let Some((was, was_local, _)) = fading {
        if share < 1.0 || was_local.is_none() || local.is_none() {
            for (v, w) in pose.iter_mut().zip(was) {
                *v = std::array::from_fn(|i| w[i] + (v[i] - w[i]) * k);
            }
        }
    }
    Some(Sample { pose, local, nodes: own.map(|o| o.0), bent, world, weight: weight_in.min(weight_out) })
}

/// The trunk then the arms of `pose` turned by `pitch` about the body's right: the trunk its share, the arms the rest.
fn lean_pose(skeleton: &crate::skel::Skeleton, pose: &mut crate::skel::Pose, pitch: f32) {
    let right = [1.0, 0.0, 0.0];
    if let Some(chest) = skeleton.by_role("chest") {
        skeleton.turn(pose, chest, crate::skel::about(right, pitch * LEAN_TRUNK));
    }
    for role in ["upperarm_R", "upperarm_L"] {
        if let Some(arm) = skeleton.by_role(role) {
            skeleton.turn(pose, arm, crate::skel::about(right, pitch * (1.0 - LEAN_TRUNK)));
        }
    }
}

/// `world` (a clip's rotations, the model's frame) as the drawing takes them: facing `front` as [`place`] does, the
/// pelvis at `root`, with `weight`.
pub fn turned(world: &Turns, front: [f32; 2], root: [f32; 3], weight: f32) -> crate::scene::Turned {
    let heading = crate::skel::about([0.0, 0.0, 1.0], (-front[0]).atan2(front[1]));
    let turn = |q: &crate::skel::Quat| crate::skel::normalize(crate::skel::mul(heading, *q));
    let nodes = world.nodes.as_ref().map(|(q, share)| (q.iter().map(turn).collect(), *share));
    crate::scene::Turned { rotations: world.rotations.each_ref().map(turn), moved: world.moved.clone(), root, weight, nodes, bent: world.bent.clone(), face: world.face, over: None }
}

/// `pose` (the model's frame) set on `skeleton` (the title's joints, world) with `weight`: about the title's pelvis,
/// facing `front` (a level unit vector, world).
pub fn place(skeleton: &mut Skeleton, pose: &Skeleton, front: [f32; 2], weight: f32) {
    let o = skeleton[0];
    if !o.iter().all(|v| v.is_finite()) {
        return;
    }
    let right = [front[1], -front[0]];
    // The animation's own travel over the ground is left out: the drawing stays on the title's body, which the
    // technique moves when it must (the player, 11/12: in the attacks where he moves, the drawn body went 6 m ahead of
    // the title's and of the camera, then came back).
    let travel = [pose[0][0], pose[0][1]];
    for j in 0..JOINTS.len() {
        let p = [pose[j][0] - travel[0], pose[j][1] - travel[1], pose[j][2]];
        let world = [o[0] + right[0] * p[0] + front[0] * p[1], o[1] + right[1] * p[0] + front[1] * p[1], o[2] + p[2]];
        for k in 0..3 {
            let from = if skeleton[j][k].is_finite() { skeleton[j][k] } else { world[k] };
            skeleton[j][k] = from + (world[k] - from) * weight;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arm_reaches_its_target_and_keeps_its_lengths() {
        let mut pose: Skeleton = [[0.0; 3]; JOINTS.len()];
        pose[4] = [0.2, 0.0, 0.5];
        pose[5] = [0.25, 0.0, 0.2];
        pose[6] = [0.3, 0.0, -0.05];
        pose[24] = [0.3, 0.0, -0.12];
        let (a, b) = (0.3041381, 0.2549510);
        let target = [0.05, 0.15, 0.75];
        reach(&mut pose, true, target);
        let d = |p: [f32; 3], q: [f32; 3]| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        assert!(d(pose[6], target) < 1e-3, "{:?}", pose[6]);
        assert!((d(pose[5], pose[4]) - a).abs() < 1e-3 && (d(pose[6], pose[5]) - b).abs() < 1e-3);
        assert!((d(pose[24], pose[6]) - 0.07).abs() < 1e-3, "the finger kept on the hand");
        assert!(pose[5][0] > 0.05, "the elbow out to the right");
    }

    #[test]
    fn still_legs_stand_under_the_pelvis_and_keep_their_lengths() {
        let mut pose: Skeleton = [[0.0; 3]; JOINTS.len()];
        pose[0] = [0.0, 0.0, -0.2];
        // A knee raised (the ki blast's air clip).
        pose[10] = [0.1, 0.0, -0.25];
        pose[11] = [0.12, 0.4, -0.3];
        pose[12] = [0.12, 0.45, -0.7];
        pose[13] = [0.12, 0.6, -0.72];
        pose[14] = [-0.1, 0.0, -0.25];
        pose[15] = [-0.1, 0.0, -0.65];
        pose[16] = [-0.1, 0.0, -1.05];
        pose[17] = [-0.1, 0.15, -1.07];
        let d = |p: [f32; 3], q: [f32; 3]| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        let before = [d(pose[10], pose[11]), d(pose[11], pose[12]), d(pose[12], pose[13])];
        still_legs(&mut pose);
        assert!(pose[0][2].abs() < 1e-6, "the crouch stood up");
        assert!((d(pose[10], pose[11]) - before[0]).abs() < 0.03 && (d(pose[11], pose[12]) - before[1]).abs() < 0.03);
        assert!(pose[11][2] < pose[10][2] && pose[12][2] < pose[11][2], "the knee under the hip, the foot under the knee");
        assert!((pose[12][2] - pose[16][2]).abs() < 0.05, "both feet on the same ground");
    }

    /// How far under the ground each clip of a folder (`LARP_TEST_ANIMS`) goes: its lowest joint, by picture (the ped's middle
    /// is a metre up). For a look: what is under the ground is hidden by it.
    #[test]
    #[ignore]
    fn how_far_under_the_ground_clips_go() {
        let folder = std::env::var("LARP_TEST_ANIMS").expect("LARP_TEST_ANIMS");
        let mut all: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "vanm")).collect();
        all.sort();
        for p in all {
            let c = Clip::parse(&std::fs::read(&p).unwrap()).unwrap();
            let low = |s: &Skeleton| s.iter().map(|j| j[2] + 1.0).fold(f32::MAX, f32::min);
            let heights: Vec<f32> = c.frames.iter().map(low).collect();
            let pelvis = c.frames.iter().map(|s| s[0][2] + 1.0).fold(f32::MAX, f32::min);
            let back = c.frames.iter().map(|s| s[1][2] + 1.0).fold(f32::MAX, f32::min);
            let under = heights.iter().filter(|h| **h < 0.0).count();
            println!("{:40} lowest {:6.3}  pelvis {:6.3}  back {:6.3}  under {:3} of {}", p.file_stem().unwrap().to_string_lossy(), heights.iter().copied().fold(f32::MAX, f32::min), pelvis, back, under, heights.len());
        }
    }

    #[test]
    fn a_lying_pose_is_stood_up_and_its_limbs_kept() {
        let mut pose: Skeleton = [[0.0; 3]; JOINTS.len()];
        // Lying ahead along +y: the neck 0.5 m ahead, a hand 0.3 m right of it.
        pose[2] = [0.0, 0.5, 0.0];
        pose[6] = [0.3, 0.5, 0.0];
        stand(&mut pose);
        let lean = (pose[2][2] / 0.5).clamp(-1.0, 1.0).acos();
        assert!((lean - LEAN_KEPT).abs() < 1e-3, "{lean}");
        assert!(pose[2][1] > 0.0, "still leaning ahead a little");
        let hand = [pose[6][0] - pose[2][0], pose[6][1] - pose[2][1], pose[6][2] - pose[2][2]];
        assert!((hand[0] - 0.3).abs() < 1e-4 && hand[1].abs() < 1e-4 && hand[2].abs() < 1e-4, "{hand:?}");
        // An upright one is left.
        let mut up: Skeleton = [[0.0; 3]; JOINTS.len()];
        up[2] = [0.0, 0.05, 0.5];
        let before = up;
        stand(&mut up);
        assert_eq!(up, before);
    }

    fn bytes(frames: &[Skeleton], rate: u32) -> Vec<u8> {
        let mut b = b"VANM".to_vec();
        for v in [1, rate, frames.len() as u32, JOINTS.len() as u32] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for f in frames {
            for j in f {
                for v in j {
                    b.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        b
    }

    /// A version 2 file over a `vs64` whose 64 joints all sit at the rest positions of `rest` (metres), each bone's
    /// rest frame the identity (translations in the parent's frame are then world offsets), `frames` local poses.
    fn bytes_v2(rest: &Skeleton, poses: &[(Vec<[f32; 4]>, Option<[f32; 3]>)], rate: f32, events: &str) -> Vec<u8> {
        use std::fmt::Write;
        let parent = |i: usize| -> i64 {
            let n = JOINTS[i].0;
            if i == 0 { return -1; }
            let p = match n {
                "SKEL_Spine3" => "SKEL_Pelvis", "SKEL_Neck_1" => "SKEL_Spine3", "SKEL_Head" | "SKEL_Head+Y" | "SKEL_Head+Z" => "SKEL_Neck_1",
                n if n.ends_with("UpperArm") => "SKEL_Spine3", n if n.ends_with("Thigh") => "SKEL_Pelvis",
                "SKEL_R_Forearm" => "SKEL_R_UpperArm", "SKEL_L_Forearm" => "SKEL_L_UpperArm",
                _ => "SKEL_Pelvis",
            };
            JOINTS.iter().position(|(x, _)| *x == p).unwrap() as i64
        };
        let mut h = String::new();
        writeln!(h, "skeleton = \"vs64\"\nrate = {rate}\nframes = {}", poses.len()).unwrap();
        writeln!(h, "bones = [{}]", JOINTS.iter().map(|(n, _)| format!("\"{n}\"")).collect::<Vec<_>>().join(", ")).unwrap();
        writeln!(h, "parents = [{}]", (0..JOINTS.len()).map(|i| parent(i).to_string()).collect::<Vec<_>>().join(", ")).unwrap();
        writeln!(h, "tracks = {{ rotation = \"all\", translation = [\"SKEL_Pelvis\"] }}").unwrap();
        writeln!(h, "{events}").unwrap();
        writeln!(h, "[provenance]\nsource = \"test\"\n[rest]").unwrap();
        let tr: Vec<String> = (0..JOINTS.len()).map(|i| {
            let p = parent(i);
            let o = if p < 0 { rest[i] } else { let q = rest[p as usize]; [rest[i][0] - q[0], rest[i][1] - q[1], rest[i][2] - q[2]] };
            format!("[{}, {}, {}]", o[0], o[1], o[2])
        }).collect();
        writeln!(h, "translation = [{}]", tr.join(", ")).unwrap();
        writeln!(h, "rotation = [{}]", vec!["[0.0, 0.0, 0.0, 1.0]"; JOINTS.len()].join(", ")).unwrap();
        let mut b = b"VANM".to_vec();
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&(h.len() as u32).to_le_bytes());
        b.extend_from_slice(h.as_bytes());
        for (rot, _) in poses {
            for q in rot {
                for v in q {
                    b.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        for (_, t) in poses {
            for v in t.unwrap_or(rest[0]) {
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
        b
    }

    #[test]
    fn a_version_2_clip_gives_the_same_positions_as_its_rest_then_moves_by_rotation() {
        let mut rest: Skeleton = [[0.0; 3]; JOINTS.len()];
        rest[0] = [0.0, 0.0, 1.0];
        rest[1] = [0.0, 0.0, 1.4];
        rest[4] = [0.2, 0.0, 1.4];
        rest[5] = [0.5, 0.0, 1.4];
        for j in 6..JOINTS.len() {
            rest[j] = [0.01 * j as f32, 0.0, 1.0];
        }
        let id = vec![[0.0, 0.0, 0.0, 1.0]; JOINTS.len()];
        // Frame 2: the right upper arm turned 90 degrees about z (ahead), the pelvis moved 1 m ahead.
        let mut turned = id.clone();
        turned[4] = [0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2];
        let events = "[[events]]\nframe = 1\nkind = \"hit_on\"\npayload = { id = 1, bone = \"SKEL_R_Hand\" }\n[[events]]\nframe = 2\nkind = \"hit_off\"\npayload = { id = 1 }\n";
        let b = bytes_v2(&rest, &[(id.clone(), None), (id.clone(), None), (turned, Some([0.0, 1.0, 1.0]))], 10.0, events);
        let clip = Clip::parse(&b).unwrap();
        assert_eq!((clip.rate, clip.frames.len(), clip.length()), (10.0, 3, 200));
        for j in 0..JOINTS.len() {
            assert!((0..3).all(|k| (clip.frames[0][j][k] - rest[j][k]).abs() < 1e-5), "joint {j}: {:?} vs {:?}", clip.frames[0][j], rest[j]);
        }
        // The forearm's start (0.3 m along the upper arm) now lies ahead of the shoulder, 1 m further ahead.
        let f = clip.frames[2];
        assert!((f[4][0] - 0.2).abs() < 1e-5 && (f[4][1] - 1.0).abs() < 1e-5, "{:?}", f[4]);
        assert!((f[5][0] - 0.2).abs() < 1e-5 && (f[5][1] - 1.3).abs() < 1e-5 && (f[5][2] - 1.4).abs() < 1e-5, "{:?}", f[5]);
        let r = clip.rotations.as_ref().unwrap();
        assert_eq!((r.skeleton.name.as_str(), r.poses.len(), r.events.len()), ("vs64", 3, 2));
        assert!(r.provenance.contains("source = \"test\""));
        assert_eq!(clip.events_between(0.0, 100.0).iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["hit_on"]);
        assert_eq!(clip.events_between(100.0, 250.0).len(), 1);
        assert!(clip.events_between(0.0, 50.0).is_empty());
        // Short tracks, a bad header, a skeleton that is not the drawing's: refused.
        assert!(Clip::parse(&b[..b.len() - 4]).err().unwrap().contains("short tracks"));
        assert!(Clip::parse(&b"VANM\x02\x00\x00\x00\x05\x00\x00\x00x = [".to_vec()).err().unwrap().contains("header"));
        let other = String::from_utf8(b[12..12 + u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize].to_vec()).unwrap().replacen("\"SKEL_Pelvis\", \"SKEL_Spine3\"", "\"root\", \"SKEL_Spine3\"", 1);
        let mut o = b"VANM".to_vec();
        o.extend_from_slice(&2u32.to_le_bytes());
        o.extend_from_slice(&(other.len() as u32).to_le_bytes());
        o.extend_from_slice(other.as_bytes());
        o.extend_from_slice(&b[12 + other.len()..]);
        assert!(Clip::parse(&o).err().unwrap().contains("every joint"), "{:?}", Clip::parse(&o).err());
    }

    /// A kick-like clip: 52 frames at 60 a second, the hit window open on frame 7 and closed on frame 11, a custom
    /// event on frame 9, the pelvis travelling 0.6 m ahead.
    fn kick_like() -> Clip {
        let mut rest: Skeleton = [[0.0; 3]; JOINTS.len()];
        for j in 1..JOINTS.len() {
            rest[j] = [0.01 * j as f32, 0.0, 0.5];
        }
        let id = vec![[0.0, 0.0, 0.0, 1.0]; JOINTS.len()];
        let poses: Vec<_> = (0..52).map(|f| (id.clone(), Some([0.0, 0.6 * f as f32 / 51.0, 0.0]))).collect();
        let events = "root_motion = \"extract\"\n[[events]]\nframe = 7\nkind = \"hit_on\"\npayload = { id = 1, nodes = [\"SKEL_R_Calf\", \"SKEL_R_Foot\"], shape = \"sphere\", radii = [0.56, 0.56, 0.56] }\n[[events]]\nframe = 9\nkind = \"custom\"\npayload = { attr = \"0x8\" }\n[[events]]\nframe = 11\nkind = \"hit_off\"\npayload = { id = 1 }\n";
        Clip::parse(&bytes_v2(&rest, &poses, 60.0, events)).unwrap()
    }

    #[test]
    fn events_fire_once_whatever_the_logic_rate_and_the_hit_window_keeps_its_length() {
        let clip = kick_like();
        assert_eq!(clip.length(), 850, "51 steps of 1/60 s");
        let windows = clip.hit_windows();
        assert_eq!(windows.len(), 1);
        let (open, close, _) = windows[0];
        assert!((open - 116.667).abs() < 0.01 && (close - 183.333).abs() < 0.01, "frames 7 and 11: {open} {close}");
        // Fixed logic rates and a variable one (frame times between 4 and 50 ms): every event exactly once, in
        // order, and the hit window seen open for the ticks between 7/60 s and 11/60 s only.
        let mut variable = Vec::new();
        let mut x: u32 = 12345;
        for _ in 0..400 {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            variable.push(4.0 + (x >> 16) as f32 / 65535.0 * 46.0);
        }
        let rates: Vec<Vec<f32>> = vec![vec![1000.0 / 30.0; 40], vec![1000.0 / 60.0; 70], vec![1000.0 / 120.0; 130], variable];
        for steps in rates {
            let (mut prev, mut seen, mut open_ticks) = (0.0f32, Vec::new(), 0);
            let mut hit_open = false;
            for dt in steps {
                let now = (prev + dt).min(900.0);
                for e in clip.events_between(prev, now) {
                    match e.kind.as_str() {
                        "hit_on" => hit_open = true,
                        "hit_off" => hit_open = false,
                        _ => {}
                    }
                    seen.push((e.frame, e.kind.clone()));
                }
                if hit_open {
                    open_ticks += 1;
                    assert!(now > 116.6 && prev < 183.4, "open at {prev}..{now}");
                }
                prev = now;
                if now >= 900.0 {
                    break;
                }
            }
            assert_eq!(seen, [(7, "hit_on".to_owned()), (9, "custom".to_owned()), (11, "hit_off".to_owned())]);
            assert!(open_ticks >= 1, "a tick saw the window");
        }
        // Playing at exact frame boundaries (a 60 Hz logic in step with the clip): still once each.
        let (mut prev, mut n) = (-1.0f32, 0);
        for f in 0..=52 {
            let now = f as f32 / 60.0 * 1000.0;
            n += clip.events_between(prev, now).len();
            prev = now;
        }
        assert_eq!(n, 3);
    }

    #[test]
    fn the_pose_between_two_frames_lands_its_joints_where_the_positions_do() {
        let mut rest: Skeleton = [[0.0; 3]; JOINTS.len()];
        for j in 1..JOINTS.len() {
            rest[j] = [0.01 * j as f32, 0.0, 0.5];
        }
        rest[4] = [0.2, 0.0, 0.5];
        rest[5] = [0.5, 0.0, 0.5];
        let id = vec![[0.0, 0.0, 0.0, 1.0]; JOINTS.len()];
        let mut turned = id.clone();
        let (s, c) = (4f32.to_radians() / 2.0).sin_cos();
        turned[4] = [0.0, 0.0, s, c];
        let clip = Clip::parse(&bytes_v2(&rest, &[(id.clone(), None), (turned.clone(), Some([0.0, 0.1, 0.0]))], 10.0, "")).unwrap();
        let r = clip.rotations.as_ref().unwrap();
        let pose = clip.pose_at(50.0).unwrap();
        let joints = r.skeleton.joints(&pose).unwrap();
        let positions = clip.at(50.0);
        for j in 0..JOINTS.len() {
            assert!((0..3).all(|k| (joints[j][k] - positions[j][k]).abs() < 5e-4), "joint {j}: {:?} vs {:?}", joints[j], positions[j]);
        }
        assert!((pose.translations[0].unwrap()[1] - 0.05).abs() < 1e-6);
        assert!(clip.pose_at(5000.0).unwrap().rotations[4] == turned[4], "held at the last frame");
    }

    #[test]
    fn the_root_travel_is_read_and_left_out_of_the_drawing() {
        let clip = kick_like();
        assert_eq!(clip.root_motion(), "extract");
        let t = clip.travel(850.0);
        assert!((t[1] - 0.6).abs() < 1e-5 && t[0].abs() < 1e-6, "{t:?}");
        let mut world: Skeleton = [[0.0; 3]; JOINTS.len()];
        for j in 0..JOINTS.len() {
            world[j] = [10.0, 20.0, 5.0];
        }
        let pose = clip.at(850.0);
        place(&mut world, &pose, [0.0, 1.0], 1.0);
        assert!((world[0][0] - 10.0).abs() < 1e-5 && (world[0][1] - 20.0).abs() < 1e-5, "the pelvis stayed on the title's: {:?}", world[0]);
        // A version 1 file has no setting: keep.
        let mut b = b"VANM".to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&60f32.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        for _ in 0..JOINTS.len() * 3 {
            b.extend_from_slice(&0f32.to_le_bytes());
        }
        if let Ok(v1) = Clip::parse(&b) {
            assert_eq!(v1.root_motion(), "keep");
        }
    }

    /// `LARP_TEST_VANM=<file.vanm>` set (a version 2 file of the player's, outside the repository): it is read, and
    /// when `<file minus .vanm>.positions.vanm` (the same clip as version 1 positions, from the same tools) lies
    /// beside it, every joint of every common frame must agree within 5 mm. Nothing when the variable is not set.
    #[test]
    fn the_players_version_2_clip_reads_and_matches_its_positions_file() {
        let Some(path) = std::env::var_os("LARP_TEST_VANM") else { return };
        let path = std::path::PathBuf::from(path);
        let clip = Clip::parse(&std::fs::read(&path).expect("the file")).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let r = clip.rotations.as_ref().expect("a version 2 file");
        eprintln!("{}: {} frames at {} Hz, skeleton {} of {} bones, {} events", path.display(), clip.frames.len(), clip.rate, r.skeleton.name, r.skeleton.len(), r.events.len());
        let sibling = path.with_file_name(format!("{}.positions.vanm", path.file_stem().unwrap().to_string_lossy()));
        let Ok(b) = std::fs::read(&sibling) else { return };
        let v1 = Clip::parse(&b).unwrap();
        let step = (clip.rate / v1.rate).round() as usize;
        assert!(step >= 1);
        let mut worst = 0.0f32;
        for (i, f) in v1.frames.iter().enumerate() {
            let Some(g) = clip.frames.get(i * step) else { break };
            for j in 0..JOINTS.len() {
                let d = (0..3).map(|k| (f[j][k] - g[j][k]).powi(2)).sum::<f32>().sqrt();
                worst = worst.max(d);
            }
        }
        eprintln!("worst joint gap against {}: {:.2} mm", sibling.display(), worst * 1000.0);
        assert!(worst < 0.005, "{worst}");
    }

    #[test]
    fn a_clip_is_read_sampled_between_its_frames_and_held_at_its_end() {
        let (mut a, mut b) = ([[0.0; 3]; JOINTS.len()], [[0.0; 3]; JOINTS.len()]);
        a[3] = [0.0, 0.0, 0.6];
        b[3] = [0.0, 1.0, 0.6];
        let clip = Clip::parse(&bytes(&[a, b], 10)).unwrap();
        assert_eq!(clip.length(), 100);
        assert!((clip.at(50.0)[3][1] - 0.5).abs() < 1e-5);
        assert_eq!(clip.at(900.0)[3], b[3]);
        assert!(Clip::parse(&bytes(&[a], 10)[..40]).is_err());
        assert!(Clip::parse(b"VANX").is_err());
        assert!(Clip::parse(b"VANM\x03\x00\x00\x00").err().unwrap().contains("version 3"));
    }

    #[test]
    fn a_pose_is_placed_about_the_pelvis_facing_the_given_way() {
        let mut skeleton = [[10.0, 20.0, 1.0]; JOINTS.len()];
        let mut pose = [[0.0; 3]; JOINTS.len()];
        pose[6] = [0.5, 1.0, 0.25]; // right hand: half a metre to the right, one ahead
        // Facing world -x: right is then world +y.
        place(&mut skeleton, &pose, [-1.0, 0.0], 1.0);
        assert!((skeleton[6][0] - 9.0).abs() < 1e-5 && (skeleton[6][1] - 20.5).abs() < 1e-5 && (skeleton[6][2] - 1.25).abs() < 1e-5);
        // Half weight: half way from where the title had it.
        let mut half = [[10.0, 20.0, 1.0]; JOINTS.len()];
        place(&mut half, &pose, [-1.0, 0.0], 0.5);
        assert!((half[6][0] - 9.5).abs() < 1e-5);
    }

    /// A clip of rotations: the whole `vs64` body, its right forearm turned from `from` to `to` radians over 10 frames.
    fn turning_clip(from: f32, to: f32) -> Arc<Clip> {
        let mut bind: Skeleton = std::array::from_fn(|i| [0.01 * i as f32, 0.02 * (i % 7) as f32, 0.03 * (i % 5) as f32]);
        bind[2] = [0.0, 0.0, 0.6];
        let skeleton = crate::skel::Skeleton::vs64(&bind).expect("a body");
        let arm = skeleton.index("SKEL_R_Forearm").unwrap();
        let poses: Vec<_> = (0..=10)
            .map(|k| {
                let mut p = skeleton.rest();
                skeleton.turn(&mut p, arm, crate::skel::about([1.0, 0.0, 0.0], from + (to - from) * k as f32 / 10.0));
                p
            })
            .collect();
        let frames = poses.iter().map(|p| skeleton.joints(p).unwrap()).collect();
        let order = std::array::from_fn(|j| j);
        Arc::new(Clip { rate: 60.0, frames, rotations: Some(Box::new(Rotations { skeleton, poses, events: Vec::new(), provenance: String::new(), root_motion: "keep".into(), order })) })
    }

    /// The only test that plays (the player is one for the process).
    #[test]
    fn phases_follow_one_another_loop_and_fade_without_a_jump() {
        let how = |looped, fade| Phase { speed: 1.0, looped, fade, out: 200, planted: true };
        let apart = |a: &Drawn, b: &Drawn| {
            let (a, b) = (&a.world.as_ref().unwrap().0.rotations, &b.world.as_ref().unwrap().0.rotations);
            a.iter().zip(b).map(|(p, q)| crate::skel::angle(*p, *q)).fold(0.0f32, f32::max)
        };
        // 0 to 1 radian over 166.7 ms, then held at 1 and back in a loop made to close, from the instant the first ended.
        HIS.play_phase_clip("", turning_clip(0.0, 1.0), 1_000, 1_000, how(false, 100));
        assert!(drawn(1_000).unwrap().weight < 0.01, "from the title's pose");
        assert_eq!(drawn(1_120).unwrap().weight, 1.0);
        let last = drawn(1_166).unwrap();
        HIS.play_phase_clip("", turning_clip(1.0, 1.0), 1_166, 1_180, how(true, 0));
        let next = drawn(1_180).unwrap();
        assert!(apart(&last, &next) < 1.0 && next.weight == 1.0, "{}", apart(&last, &next));
        assert!(apart(&next, &drawn(9_000).unwrap()) < 0.1, "held by its loop");
        // Cut into a far pose: no step over 12 degrees between two passes of 16 ms, the title's pose never shown.
        HIS.play_phase_clip("", turning_clip(-0.5, -0.5), 9_000, 9_000, how(false, 180));
        let mut before = next;
        for now in (9_000..9_300).step_by(16) {
            let d = drawn(now).unwrap();
            assert!(apart(&before, &d) < 12.0, "{} degrees at {now}", apart(&before, &d));
            assert_eq!((d.weight, d.planted), (1.0, true));
            before = d;
        }
        // Leant to the aim: the trunk and the arms, not the legs.
        let level = drawn(9_300).unwrap();
        set_lean(0.4);
        let up = drawn(9_300).unwrap();
        let of = |d: &Drawn, j: usize| d.world.as_ref().unwrap().0.rotations[j];
        assert!((crate::skel::angle(of(&level, 1), of(&up, 1)) - (0.4 * LEAN_TRUNK).to_degrees()).abs() < 0.2);
        assert!((crate::skel::angle(of(&level, 4), of(&up, 4)) - 0.4f32.to_degrees()).abs() < 0.2);
        assert!(crate::skel::angle(of(&level, 10), of(&up, 10)) < 0.1);
        // A phase over a leant one starts as leant.
        HIS.play_phase_clip("", turning_clip(-0.5, -0.5), 9_300, 9_300, how(false, 100));
        assert!(apart(&up, &drawn(9_300).unwrap()) < 0.5, "{}", apart(&up, &drawn(9_300).unwrap()));
        // Let go: gone over its own time.
        stop(9_400);
        assert!((drawn(9_500).unwrap().weight - 0.5).abs() < 0.01);
        assert!(drawn(9_601).is_none() && playing(9_601).is_none());
    }

    /// Two feet, each down for half of the turn and going back under the pelvis at `speed`, then lifted and brought ahead.
    fn running_clip(speed: f32) -> Clip {
        let (rate, half) = (60.0, 12usize);
        let reach = speed * half as f32 / rate;
        let frames = (0..=2 * half)
            .map(|i| {
                let mut s: Skeleton = [[0.0, 0.0, 0.0]; JOINTS.len()];
                for (toe, shift) in [(13usize, 0), (17, half)] {
                    let k = (i + shift) % (2 * half);
                    s[toe] = if k <= half {
                        [0.1, reach * (0.5 - k as f32 / half as f32), -0.95]
                    } else {
                        let t = (k - half) as f32 / half as f32;
                        [0.1, reach * (t - 0.5), -0.95 + 0.3 * (t * std::f32::consts::PI).sin()]
                    };
                }
                s
            })
            .collect();
        Clip { rate, frames, rotations: None }
    }

    #[test]
    fn a_run_on_the_spot_says_how_fast_it_goes_and_a_stance_does_not() {
        for speed in [2.0f32, 5.0, 8.0] {
            let found = running_clip(speed).stride().unwrap();
            assert!((found - speed).abs() < 0.1 * speed, "{speed}: {found}");
        }
        let still = Clip { rate: 60.0, frames: vec![running_clip(5.0).frames[0]; 60], rotations: None };
        assert_eq!(still.stride(), None);
    }

    /// On a player of its own: the one of the process plays in another test.
    #[test]
    fn a_clip_taken_to_another_speed_goes_on_from_where_it_is() {
        static ONE: Player = Player::new(|| None);
        ONE.play_phase_clip("", turning_clip(0.0, 1.0), 1_000, 1_000, Phase { speed: 1.0, looped: true, fade: 100, out: 100, planted: true });
        let at = |now| ONE.at(now).unwrap();
        assert_eq!(at(1_050), 50.0);
        ONE.pace(1_050, 2.0);
        assert_eq!((at(1_050), at(1_070)), (50.0, 90.0));
        ONE.pace(1_070, 0.5);
        assert_eq!((at(1_070), at(1_110)), (90.0, 110.0));
        ONE.pace(1_110, f32::NAN);
        assert_eq!(at(1_130), 120.0, "no speed at all changes nothing");
        // Its fade is by the clock, not by its steps; round its loop (166 ms).
        assert!(ONE.drawn(1_100).unwrap().weight > 0.99);
        assert!((ONE.moment(1_250).unwrap().1 - 14.0).abs() < 0.1, "{:?}", ONE.moment(1_250));
    }

    /// `LARP_TEST_RUN`: a clip that runs, of the player's own files.
    #[test]
    fn the_players_run_says_how_fast_it_goes() {
        let Some(path) = std::env::var_os("LARP_TEST_RUN") else { return };
        let clip = Clip::parse(&std::fs::read(&path).unwrap()).unwrap();
        eprintln!("{}: {:?} m/s over {} ms", path.to_string_lossy(), clip.stride(), clip.length());
        assert!(clip.stride().is_some_and(|v| (1.0..20.0).contains(&v)));
    }

    #[test]
    fn a_palm_faces_away_from_the_back_of_the_hand() {
        let mut pose: Skeleton = [[0.0; 3]; JOINTS.len()];
        // The right hand out to the right, palm down: the index ahead, the little finger behind.
        for (f, y) in [(1, 0.03), (2, 0.0), (4, -0.04)] {
            pose[crate::scene::finger_joint(true, f, 0)] = [0.1, y, 0.0];
            pose[crate::scene::finger_joint(false, f, 0)] = [-0.1, y, 0.0];
        }
        for right in [true, false] {
            let (_, n) = palm(&pose, right).unwrap();
            assert!(n[2] < -0.99, "{n:?}");
        }
    }
}
