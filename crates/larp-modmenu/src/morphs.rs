//! LOCAL (GOKU, 12/12/2026): models that play a recorded motion of their own in the scene (DRAGON FIST's golden dragon):
//! `.vmor` files made by tools/providers/bt3_dragon.py from the player's own game (the format is in
//! tools/vsanim/vmor.py). A file holds the model at rest (each point follows two bones), its pictures and shading ramps,
//! and each step of the scene as bones' places 60 times a second, in the scene's axes (right, ahead, up; metres; the
//! origin and the size of `characters\goku` scenes): at a step's time the dragon lies right about the two fighters.
//!
//! The scene lists what to draw ([`crate::scene::Scene::morphs`]); `larp-gpu/src/morphs.rs` draws it. Found in
//! `LARP_MOD_MORPHS`, else `characters\goku\props` beside the models; read once, on a thread of its own.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The models by index: their files' names (without `.vmor`).
pub const MORPHS: [&str; 2] = ["dragon_ssj3", "dragon_ssj4"];
pub const DRAGON_SSJ3: u32 = 0;
pub const DRAGON_SSJ4: u32 = 1;

/// A model in the scene at a moment of its motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Morph {
    /// An index of [`MORPHS`].
    pub which: u32,
    /// The scene's step it plays, counted from 1 (the SSJ3 dragon has 3, 4 and 5, the SSJ4 one 5).
    pub step: u32,
    /// Seconds since that step began, at the source's speed (60 of its frames a second).
    pub time_s: f32,
    /// Scene (right, ahead, up) to world: x, y, z each as a row of three and its translation.
    pub rows: [[f32; 4]; 3],
    /// 1: whole; less: some of its points left out (a fade); 0: not drawn.
    pub strength: f32,
}

/// The most groups in a file (the dragon's has two whole dragons: one for a shot, the other for the next).
pub const GROUPS: usize = 4;
pub const VERTEX_BYTES: usize = 32;
const HEAD: usize = 36;
const BONE_BYTES: usize = 16;
const KEY_BYTES: usize = 20;
/// What a file may hold at most (a hostile or broken one must not ask for more).
const MOST: [usize; 6] = [256, 1 << 18, 1 << 20, 16, 1 << 14, 64 << 20];

struct Step {
    number: u32,
    first: usize,
    frames: usize,
}

#[derive(Clone, Copy)]
struct Key {
    turn: [f32; 4],
    at: [f32; 3],
}

/// A file read and checked.
pub struct Model {
    /// As the card reads them ([`VERTEX_BYTES`] each).
    pub vertices: Vec<u8>,
    pub indices: Vec<u32>,
    /// Each group's first index and count.
    pub groups: [(u32, u32); GROUPS],
    /// The pictures and ramps behind their table.
    pub sheet: Vec<u8>,
    rate: f32,
    /// Each bone's place at rest and its group.
    bones: Vec<([f32; 3], usize)>,
    steps: Vec<Step>,
    flags: Vec<u32>,
    keys: Vec<Key>,
}

/// The bones at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    /// Bit g: group g is there.
    pub groups: u32,
    /// Each bone's rows: a point at rest to the scene.
    pub bones: Vec<[[f32; 4]; 3]>,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (now, rest) = self.0.split_at_checked(n).ok_or("short file")?;
        self.0 = rest;
        Ok(now)
    }
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn f32_at(b: &[u8], at: usize) -> Option<f32> {
    u32_at(b, at).map(f32::from_bits)
}

/// Whether a sheet's table holds its pictures: the shader reads where it says.
fn sheet_holds(b: &[u8], pictures: u32, ramps: u32) -> Option<bool> {
    let (n, m) = (u32_at(b, 0)? as usize, u32_at(b, 4)? as usize);
    if n > 256 || m > 256 || pictures as usize >= n || ramps as usize >= m {
        return Some(false);
    }
    for k in 0..n {
        let (at, size, levels) = (u32_at(b, 8 + k * 12)? as usize, u32_at(b, 12 + k * 12)?, u32_at(b, 16 + k * 12)?);
        let (w, h) = ((size & 0xFFFF) as usize, (size >> 16) as usize);
        if !w.is_power_of_two() || !h.is_power_of_two() || w > 4096 || h > 4096 || levels == 0 || levels > w.max(h).ilog2() + 1 || at % 4 != 0 {
            return Some(false);
        }
        let points: usize = (0..levels).map(|l| (w >> l).max(1) * (h >> l).max(1)).sum();
        if at.checked_add(points * 4)? > b.len() {
            return Some(false);
        }
    }
    for k in 0..m {
        let at = u32_at(b, 8 + n * 12 + k * 4)? as usize;
        if at % 4 != 0 || at.checked_add(1024)? > b.len() {
            return Some(false);
        }
    }
    Some(true)
}

impl Model {
    pub fn parse(bytes: &[u8]) -> Result<Model, String> {
        let mut r = Reader(bytes);
        let head = r.take(HEAD)?;
        let n = |k: usize| u32_at(head, 4 + k * 4).unwrap_or(0) as usize;
        if &head[..4] != b"VMOR" || n(0) != 1 {
            return Err("not a .vmor of version 1".into());
        }
        let counts: [usize; 6] = std::array::from_fn(|k| n(k + 1));
        if counts.iter().zip(&MOST).any(|(c, most)| *c == 0 || c > most) || counts[2] % 3 != 0 {
            return Err(format!("counts {counts:?}"));
        }
        let [bone_count, vertex_count, index_count, step_count, frame_count, sheet_bytes] = counts;
        let rate = f32_at(head, 32).unwrap_or(0.0);
        if !(1.0..=1000.0).contains(&rate) {
            return Err(format!("{rate} frames a second"));
        }
        let floats = |b: &[u8], at: usize| -> Result<[f32; 3], String> {
            let v: [f32; 3] = std::array::from_fn(|i| f32_at(b, at + i * 4).unwrap_or(f32::NAN));
            if v.iter().all(|f| f.is_finite() && f.abs() < 1e5) { Ok(v) } else { Err("a place that is not one".into()) }
        };
        let mut bones = Vec::with_capacity(bone_count);
        for b in r.take(bone_count * BONE_BYTES)?.chunks_exact(BONE_BYTES) {
            let group = u32_at(b, 12).unwrap_or(0) as usize;
            if group >= GROUPS {
                return Err("a bone of no group".into());
            }
            bones.push((floats(b, 0)?, group));
        }
        let vertices = r.take(vertex_count * VERTEX_BYTES)?.to_vec();
        let (mut picture, mut ramp) = (0, 0);
        for v in vertices.chunks_exact(VERTEX_BYTES) {
            floats(v, 0)?;
            if v[18] as usize >= bone_count || v[19] as usize >= bone_count {
                return Err("a point of no bone".into());
            }
            if ![24, 28].iter().all(|at| f32_at(v, *at).is_some_and(|f| f.is_finite() && f.abs() < 1e4)) {
                return Err("a point of no picture".into());
            }
            (picture, ramp) = (picture.max(u32::from(v[22])), ramp.max(u32::from(v[23])));
        }
        let indices: Vec<u32> = r.take(index_count * 4)?.chunks_exact(4).map(|b| u32_at(b, 0).unwrap_or(0)).collect();
        if indices.iter().any(|i| *i as usize >= vertex_count) {
            return Err("an index past the points".into());
        }
        let table = r.take(GROUPS * 8)?;
        let groups = std::array::from_fn(|g| (u32_at(table, g * 8).unwrap_or(0), u32_at(table, g * 8 + 4).unwrap_or(0)));
        if groups.iter().any(|(at, n)| u64::from(*at) + u64::from(*n) > index_count as u64) {
            return Err("a group past the indices".into());
        }
        let mut steps: Vec<Step> = Vec::with_capacity(step_count);
        for s in r.take(step_count * 24)?.chunks_exact(24) {
            let name: String = s[..16].iter().take_while(|c| **c != 0).map(|c| char::from(*c)).collect();
            let number = name.strip_prefix("step").and_then(|n| n.parse().ok()).ok_or_else(|| format!("step {name:?}"))?;
            let (first, frames) = (u32_at(s, 16).unwrap_or(0) as usize, u32_at(s, 20).unwrap_or(0) as usize);
            if frames == 0 || first.checked_add(frames).is_none_or(|end| end > frame_count) {
                return Err(format!("{name} past the frames"));
            }
            steps.push(Step { number, first, frames });
        }
        let stride = 4 + bone_count * KEY_BYTES;
        let (mut flags, mut keys) = (Vec::with_capacity(frame_count), Vec::with_capacity(frame_count.min(MOST[4]) * bone_count));
        for f in r.take(frame_count * stride)?.chunks_exact(stride) {
            flags.push(u32_at(f, 0).unwrap_or(0));
            for b in f[4..].chunks_exact(KEY_BYTES) {
                let turn: [f32; 4] = std::array::from_fn(|i| f32::from(i16::from_le_bytes([b[i * 2], b[i * 2 + 1]])) / 32767.0);
                let length = turn.iter().map(|v| v * v).sum::<f32>().sqrt();
                if length < 0.5 {
                    return Err("a turn that is not one".into());
                }
                keys.push(Key { turn: turn.map(|v| v / length), at: floats(b, 8)? });
            }
        }
        let sheet = r.take(sheet_bytes)?.to_vec();
        if sheet_holds(&sheet, picture, ramp) != Some(true) {
            return Err("a picture past the file".into());
        }
        Ok(Model { vertices, indices, groups, sheet, rate, bones, steps, flags, keys })
    }

    pub fn bones(&self) -> usize {
        self.bones.len()
    }

    /// The steps it has a motion for, each with its length in ms (its last frame: past it the dragon holds still).
    pub fn steps(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.steps.iter().map(|s| (s.number, ((s.frames - 1) as f32 * 1000.0 / self.rate).round() as u32))
    }

    /// The frame before a moment of a step, and how far it is to the next.
    fn frame(&self, step: u32, time_s: f32) -> Option<(&Step, usize, f32)> {
        let s = self.steps.iter().find(|s| s.number == step)?;
        let f = (time_s * self.rate).clamp(0.0, (s.frames - 1) as f32);
        let a = if f.is_finite() { f.floor() } else { return None };
        Some((s, a as usize, f - a))
    }

    /// The bones at a moment of a step (held at its ends); none for a step the file has not.
    pub fn pose(&self, step: u32, time_s: f32) -> Option<Pose> {
        let (s, a, t) = self.frame(step, time_s)?;
        let b = (a + 1).min(s.frames - 1);
        let (now, next) = (&self.keys[(s.first + a) * self.bones.len()..], &self.keys[(s.first + b) * self.bones.len()..]);
        let flags = self.flags[s.first + b];
        let bones = self
            .bones
            .iter()
            .enumerate()
            .map(|(i, (rest, group))| {
                // What comes from elsewhere waits for its frame: it does not cross the scene in between.
                let t = if flags >> (8 + group) & 1 == 1 { 0.0 } else { t };
                let (p, q) = (&now[i], &next[i]);
                let same = if p.turn.iter().zip(&q.turn).map(|(x, y)| x * y).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
                let turn: [f32; 4] = std::array::from_fn(|k| p.turn[k] * (1.0 - t) + q.turn[k] * same * t);
                let at: [f32; 3] = std::array::from_fn(|k| p.at[k] + (q.at[k] - p.at[k]) * t);
                rows(turn, at, rest)
            })
            .collect();
        Some(Pose { groups: self.flags[s.first + a] & ((1 << GROUPS) - 1), bones })
    }

    /// Where the bones drawn at `now` were at `before` (each a step and its seconds), for the motion written: the
    /// groups that came from elsewhere in between count as still.
    pub fn before(&self, before: (u32, f32), now: (u32, f32), drawn: &Pose) -> Pose {
        let Some(mut was) = self.pose(before.0, before.1) else { return drawn.clone() };
        let mut jumped = 0u32;
        match (self.frame(before.0, before.1), self.frame(now.0, now.1)) {
            (Some((s, a, _)), Some((_, b, _))) if before.0 == now.0 && a <= b && b - a < 30 => {
                jumped = self.flags[s.first + a + 1..s.first + b + 1].iter().fold(0, |j, f| j | f >> 8);
            }
            _ if before.0 == now.0 => jumped = u32::MAX,
            // The next step goes on where the last one stopped, or not.
            _ => {
                for ((w, d), (_, g)) in was.bones.iter().zip(&drawn.bones).zip(&self.bones) {
                    if (0..3).any(|i| (w[i][3] - d[i][3]).abs() > 5.0) {
                        jumped |= 1 << g;
                    }
                }
            }
        }
        for ((w, d), (_, g)) in was.bones.iter_mut().zip(&drawn.bones).zip(&self.bones) {
            if jumped >> g & 1 == 1 {
                *w = *d;
            }
        }
        was
    }
}

/// A bone's rows from its turn (x y z w, of any length), its place and its place at rest.
fn rows(q: [f32; 4], at: [f32; 3], rest: &[f32; 3]) -> [[f32; 4]; 3] {
    let [x, y, z, w] = q;
    let s = 2.0 / (x * x + y * y + z * z + w * w).max(1e-9);
    let r = [
        [1.0 - s * (y * y + z * z), s * (x * y - z * w), s * (x * z + y * w)],
        [s * (x * y + z * w), 1.0 - s * (x * x + z * z), s * (y * z - x * w)],
        [s * (x * z - y * w), s * (y * z + x * w), 1.0 - s * (x * x + y * y)],
    ];
    std::array::from_fn(|i| [r[i][0], r[i][1], r[i][2], at[i] - r[i][0] * rest[0] - r[i][1] * rest[1] - r[i][2] * rest[2]])
}

/// A scene's rows after a bone's: a point at rest to the world, about the camera.
pub fn placed(scene: &[[f32; 4]; 3], bone: &[[f32; 4]; 3], camera: [f32; 3]) -> [[f32; 4]; 3] {
    std::array::from_fn(|i| {
        let s = &scene[i];
        std::array::from_fn(|k| {
            let v = s[0] * bone[0][k] + s[1] * bone[1][k] + s[2] * bone[2][k];
            if k == 3 { v + (s[3] - camera[i]) } else { v }
        })
    })
}

/// The rows of a scene played at `origin` (world) with `ahead` along the unit `(x, y)`.
pub fn upright(origin: [f32; 3], (x, y): (f32, f32)) -> [[f32; 4]; 3] {
    [[y, x, 0.0, origin[0]], [-x, y, 0.0, origin[1]], [0.0, 0.0, 1.0, origin[2]]]
}

fn path(name: &str) -> Option<PathBuf> {
    Some(crate::characters::folder("goku", "props", "LARP_MOD_MORPHS")?.join(format!("{name}.vmor")))
}

static MODELS: [OnceLock<Result<Model, String>>; MORPHS.len()] = [const { OnceLock::new() }; MORPHS.len()];

fn read(which: usize) -> &'static Result<Model, String> {
    MODELS[which].get_or_init(|| {
        let path = path(MORPHS[which]).ok_or("no folder of models")?;
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Model::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    })
}

/// Reads the files, off the render thread; whether one is there.
pub fn prepare() -> bool {
    (0..MORPHS.len()).fold(false, |any, k| read(k).is_ok() || any)
}

/// A model, once read: asked for the first time it is read by a thread of its own (none until then; a file that is not
/// there or broken: told once, never drawn).
pub fn model(which: u32) -> Option<&'static Model> {
    static ASKED: AtomicBool = AtomicBool::new(false);
    static TOLD: [AtomicBool; MORPHS.len()] = [const { AtomicBool::new(false) }; MORPHS.len()];
    let k = which as usize;
    match MODELS.get(k)?.get() {
        Some(Ok(m)) => Some(m),
        Some(Err(err)) => {
            if !TOLD[k].swap(true, Ordering::Relaxed) {
                tracing::warn!(model = MORPHS[k], %err, "mod menu: a moving model is not drawn");
            }
            None
        }
        None => {
            if !ASKED.swap(true, Ordering::Relaxed) && std::thread::Builder::new().name("larp-morphs".into()).spawn(prepare).is_err() {
                prepare();
            }
            None
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Two bones (each a group), a square each, steps 3 (four frames) and 4 (two): the first bone goes 1 m ahead a frame
    /// and turns a quarter in the first; the second is elsewhere at frame 2.
    pub(crate) fn toy() -> Vec<u8> {
        let mut b = b"VMOR".to_vec();
        let words = |b: &mut Vec<u8>, v: &[u32]| v.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes()));
        let floats = |b: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes()));
        let sheet = {
            let mut s = Vec::new();
            words(&mut s, &[1, 1, 24, 2 | 2 << 16, 2, 24 + 20]);
            s.extend_from_slice(&[200; 20]);
            s.extend_from_slice(&[0; 1024]);
            s
        };
        words(&mut b, &[1, 2, 8, 12, 2, 6, sheet.len() as u32]);
        floats(&mut b, &[60.0]);
        for g in 0..2u32 {
            floats(&mut b, &[g as f32, 0.0, 0.0]);
            words(&mut b, &[g]);
        }
        for g in 0..2u8 {
            for (x, z) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                floats(&mut b, &[f32::from(g) + x, 0.0, z]);
                b.extend_from_slice(&[0, 0, 255, 127, 0, 0, g, g, 255, 255, 0, 0]);
                floats(&mut b, &[x, z]);
            }
        }
        words(&mut b, &[0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7]);
        words(&mut b, &[0, 6, 6, 6, 0, 0, 0, 0]);
        for (name, first, frames) in [("step3", 0, 4), ("step4", 4, 2)] {
            let mut n = name.as_bytes().to_vec();
            n.resize(16, 0);
            b.extend_from_slice(&n);
            words(&mut b, &[first, frames]);
        }
        for f in 0..6u32 {
            words(&mut b, &[if f == 2 { 3 | 2 << 8 } else { 1 | u32::from(f > 2) << 1 }]);
            let half = if f == 0 { [0i16, 0, 0, 32767] } else { [0, 0, 23170, 23170] };
            half.iter().for_each(|v| b.extend_from_slice(&v.to_le_bytes()));
            floats(&mut b, &[0.0, f as f32, 0.0]);
            [0i16, 0, 0, 32767].iter().for_each(|v| b.extend_from_slice(&v.to_le_bytes()));
            floats(&mut b, &[if f < 2 { 0.0 } else { 100.0 }, 0.0, 0.0]);
        }
        b.extend_from_slice(&sheet);
        b
    }

    fn apply(m: &[[f32; 4]; 3], p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3])
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    #[test]
    fn a_file_is_read_whole() {
        let m = Model::parse(&toy()).unwrap();
        assert_eq!((m.bones(), m.indices.len(), m.groups[1]), (2, 12, (6, 6)));
        assert_eq!(m.steps().collect::<Vec<_>>(), [(3, 50), (4, 17)]);
        assert!(m.pose(5, 0.0).is_none() && m.pose(3, f32::NAN).is_none(), "a step it has not, a time that is not one");
    }

    #[test]
    fn between_two_frames_the_bones_glide_and_what_jumps_waits() {
        let m = Model::parse(&toy()).unwrap();
        // Half way through the first frame: half a metre ahead, an eighth of a turn about up.
        let p = m.pose(3, 0.5 / 60.0).unwrap();
        let k = std::f32::consts::FRAC_1_SQRT_2;
        assert!(near(apply(&p.bones[0], [1.0, 0.0, 0.0]), [k, 0.5 + k, 0.0]), "{:?}", p.bones[0]);
        assert_eq!(p.groups, 1);
        // The second bone (at rest 1 m to the right) stays where it was until the frame it is elsewhere at.
        let p = m.pose(3, 1.9 / 60.0).unwrap();
        assert!(near(apply(&p.bones[1], [1.0, 0.0, 0.0]), [0.0; 3]));
        assert!(near(apply(&p.bones[0], [0.0; 3]), [0.0, 1.9, 0.0]), "the other glides on");
        let p = m.pose(3, 2.0 / 60.0).unwrap();
        assert!(near(apply(&p.bones[1], [1.0, 0.0, 0.0]), [100.0, 0.0, 0.0]) && p.groups == 3);
        // Held at both ends.
        assert_eq!(m.pose(3, 9.0), m.pose(3, 3.0 / 60.0));
        assert_eq!(m.pose(3, -1.0), m.pose(3, 0.0));
    }

    #[test]
    fn what_jumped_writes_no_motion() {
        let m = Model::parse(&toy()).unwrap();
        let now = m.pose(3, 2.5 / 60.0).unwrap();
        let was = m.before((3, 1.5 / 60.0), (3, 2.5 / 60.0), &now);
        assert!((now.bones[0][1][3] - was.bones[0][1][3] - 1.0).abs() < 1e-3, "a metre in a frame");
        assert_eq!(was.bones[1], now.bones[1], "elsewhere: still");
        // Into the next step: the first goes on (a metre), and so does the second (100 m, the same place).
        let now = m.pose(4, 0.0).unwrap();
        let was = m.before((3, 3.0 / 60.0), (4, 0.0), &now);
        assert!((now.bones[0][1][3] - was.bones[0][1][3] - 1.0).abs() < 1e-3);
        // Back in time (the scene played again), or a step it has not: still.
        let now = m.pose(3, 0.0).unwrap();
        assert_eq!(m.before((3, 0.05), (3, 0.0), &now).bones, now.bones);
        assert_eq!(m.before((1, 0.0), (3, 0.0), &now), now);
    }

    #[test]
    fn a_broken_file_is_an_error_not_a_panic() {
        let whole = toy();
        for n in 0..whole.len() {
            assert!(Model::parse(&whole[..n]).is_err(), "cut at {n}");
        }
        // Each byte changed, three ways: an error or a model that can be posed, never a panic.
        for at in 0..whole.len() - 1024 {
            for flip in [0xFF, 0x80, 0x01] {
                let mut b = whole.clone();
                b[at] ^= flip;
                if let Ok(m) = Model::parse(&b) {
                    for (step, ms) in m.steps().collect::<Vec<_>>() {
                        let now = m.pose(step, ms as f32 / 2000.0).unwrap();
                        let _ = m.before((step, 0.0), (step, ms as f32 / 2000.0), &now);
                    }
                }
            }
        }
        // Counts that would ask for the whole memory.
        for k in 1..7 {
            let mut b = whole.clone();
            b[4 + k * 4..8 + k * 4].copy_from_slice(&u32::MAX.to_le_bytes());
            assert!(Model::parse(&b).is_err());
        }
    }

    #[test]
    fn a_scene_is_placed_in_the_world_about_the_camera() {
        // Ahead along +x: what is to his right is at -y.
        let rows = upright([10.0, 20.0, 30.0], (1.0, 0.0));
        assert!(near(apply(&rows, [2.0, 3.0, 4.0]), [13.0, 18.0, 34.0]));
        let bone = [[1.0, 0.0, 0.0, 2.0], [0.0, 1.0, 0.0, 3.0], [0.0, 0.0, 1.0, 4.0]];
        assert!(near(apply(&placed(&rows, &bone, [13.0, 18.0, 34.0]), [0.0; 3]), [0.0; 3]));
    }

    /// The player's own files, when they are there (`LARP_MOD_MORPHS`): read, and every step posed.
    #[test]
    #[ignore = "reads the player's own files: needs LARP_MOD_MORPHS"]
    fn the_players_files_are_read() {
        for name in MORPHS {
            let m = Model::parse(&std::fs::read(path(name).unwrap()).unwrap()).unwrap();
            for (step, ms) in m.steps() {
                println!("{name} step{step}: {ms} ms");
                for t in (0..=ms).step_by(7) {
                    let p = m.pose(step, t as f32 / 1000.0).unwrap();
                    assert!(p.bones.iter().flatten().flatten().all(|v| v.is_finite()));
                }
            }
        }
    }
}
