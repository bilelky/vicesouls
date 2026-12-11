//! LOCAL: GOJO's moves animated in Blender and baked (V5 study, 05/12/2026: the player, "Blender pour créer la
//! chorégraphie artistique et Rust pour l'adapter dynamiquement au jeu").
//!
//! A [`Track`] is the 64 joints of [`crate::scene::JOINTS`] frame by frame, as Blender's armature has them
//! (`scripts/blender/bake.py`, from the real model imported by `scripts/vmdl-to-gltf.py`), in the frame of the body
//! (metres, x forward, y right, z up) from where the pelvis stood at rest: the root's motion is in it. [`put_on`]
//! sets a skeleton of the game to a frame of it: each bone takes the track's direction and keeps the skeleton's own
//! length (retargeting by directions, the character's proportions kept), the pelvis moved by the track's root motion.
//! What [`crate::moves::apply`] does after (hand shapes, the closing in on the target, a strike's fix to its mark)
//! stays on top: the procedural corrections.
//!
//! Text file: a first line `TRACK <frames a second> <time of the first frame, choreography ms> <frames>`, then a line a
//! frame of 192 numbers (the 64 joints' x y z, millimetres), then the key poses, a line each: `KEY <ms> <name>`
//! (`scripts/blender/takedown_v5.py`); optionally (V7.1) a line `THROW <forward> <right> <up>`: the target's throw
//! at the hit (m/s, the view's frame, as [`crate::moves::Takedown::throw`]), the way the track's blow goes.

use crate::scene::JOINTS;

type J = [[f32; 3]; JOINTS.len()];
type Frame = ([f32; 3], [[f32; 3]; 3]);

/// Each joint's parent (-1 for the pelvis), as `scripts/vmdl-to-gltf.py` builds Blender's armature: a segment's end
/// joint under its start joint, the arms under the chest, the legs under the pelvis, the virtual joints and the fingers'
/// first bones under the head or their hand. Always a lower index than the child.
pub const fn parent(j: usize) -> i32 {
    match j {
        0 => -1,
        1 | 10 | 14 => 0,
        2 | 4 | 7 => 1,
        3 => 2,
        5 => 4,
        6 => 5,
        8 => 7,
        9 => 8,
        11 => 10,
        12 => 11,
        13 => 12,
        15 => 14,
        16 => 15,
        17 => 16,
        18 | 19 => 3,
        20 | 21 => 6,
        22 | 23 => 9,
        _ => {
            let k = (j - 24) % 4;
            if k == 0 {
                if j < 44 { 6 } else { 9 }
            } else {
                j as i32 - 1
            }
        }
    }
}

/// A baked animation.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub fps: f32,
    /// The choreography's time of the first frame (ms).
    pub start: f32,
    pub frames: Vec<J>,
    /// The key poses: their names and choreography times (ms).
    pub keys: Vec<(String, u64)>,
    /// V7.1 (05/12): the target's throw at the hit the track asks for (m/s, the view's frame: forward, the player's
    /// right, up), from the striking foot's real direction (`scripts/blender/v71_spin.py`); none: the strike's own.
    pub throw: Option<[f32; 3]>,
}

impl Track {
    pub fn parse(text: &str) -> Result<Track, String> {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let head: Vec<&str> = lines.next().ok_or("empty track")?.split_whitespace().collect();
        if head.len() != 4 || head[0] != "TRACK" {
            return Err("no TRACK line".into());
        }
        let num = |s: &str| s.parse::<f32>().map_err(|e| format!("{s}: {e}"));
        let (fps, start, count) = (num(head[1])?, num(head[2])?, head[3].parse::<usize>().map_err(|e| e.to_string())?);
        let mut frames = Vec::with_capacity(count);
        let mut keys = Vec::new();
        let mut throw = None;
        for line in lines {
            if let Some(rest) = line.strip_prefix("THROW ") {
                let v: Vec<f32> = rest.split_whitespace().map(num).collect::<Result<_, _>>()?;
                if v.len() != 3 || !v.iter().all(|x| x.is_finite()) {
                    return Err(format!("a THROW line of {} numbers", v.len()));
                }
                throw = Some([v[0], v[1], v[2]]);
                continue;
            }
            if let Some(rest) = line.strip_prefix("KEY ") {
                let (ms, name) = rest.split_once(' ').ok_or("a KEY line without a name")?;
                keys.push((name.trim().to_string(), ms.trim().parse::<u64>().map_err(|e| e.to_string())?));
                continue;
            }
            let v: Vec<f32> = line.split_whitespace().map(num).collect::<Result<_, _>>()?;
            if v.len() != 3 * JOINTS.len() {
                return Err(format!("a frame of {} numbers", v.len()));
            }
            frames.push(std::array::from_fn(|j| [v[3 * j] / 1000.0, v[3 * j + 1] / 1000.0, v[3 * j + 2] / 1000.0]));
        }
        if frames.len() != count || count == 0 || !(fps > 0.0) {
            return Err(format!("{} frames for {count}", frames.len()));
        }
        Ok(Track { fps, start, frames, keys, throw })
    }

    /// The choreography's time of the last frame (ms).
    pub fn end(&self) -> f32 {
        self.start + (self.frames.len() - 1) as f32 * 1000.0 / self.fps
    }

    /// The joints at `t` (choreography ms), straight between the two frames around it, held at both ends; across a
    /// cut (a teleport: the 18 main joints jumping 25 cm on average from one frame to the next, 30 m/s, where a fast
    /// kick's foot alone goes that far) the nearer frame alone, never a body half way between two places.
    pub fn sample(&self, t: f32) -> J {
        let x = ((t - self.start) * self.fps / 1000.0).clamp(0.0, (self.frames.len() - 1) as f32);
        let i = (x.floor() as usize).min(self.frames.len() - 1);
        let mut k = x - i as f32;
        let (a, b) = (&self.frames[i], &self.frames[(i + 1).min(self.frames.len() - 1)]);
        if a.iter().zip(b.iter()).take(18).map(|(p, q)| len(sub(*p, *q))).sum::<f32>() > 0.25 * 18.0 {
            k = if k >= 0.5 { 1.0 } else { 0.0 };
        }
        std::array::from_fn(|j| std::array::from_fn(|c| a[j][c] + (b[j][c] - a[j][c]) * k))
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn len(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// A point or direction of the body's frame in the world.
fn world(frame: &Frame, v: [f32; 3], point: bool) -> [f32; 3] {
    let (o, [f, r, u]) = frame;
    let base = if point { *o } else { [0.0; 3] };
    std::array::from_fn(|c| base[c] + f[c] * v[0] + r[c] * v[1] + u[c] * v[2])
}

/// `skeleton` set to the track's joints `local` (body frame from the pelvis at rest, [`Track::sample`]) in `frame`
/// (the skeleton's own facing frame, its origin its pelvis), each bone at the skeleton's own length, mixed in by
/// `weight` (straight lines between). Joints the skeleton does not have (not finite) are left alone.
pub fn put_on(skeleton: &mut J, frame: &Frame, local: &J, weight: f32) {
    let w = weight.clamp(0.0, 1.0);
    if w <= 0.0 {
        return;
    }
    let lengths: Vec<f32> = (0..JOINTS.len()).map(|j| if j == 0 { 0.0 } else { len(sub(skeleton[j], skeleton[parent(j) as usize])) }).collect();
    let mut placed = *skeleton;
    placed[0] = world(frame, local[0], true);
    for j in 1..JOINTS.len() {
        let p = parent(j) as usize;
        let d = sub(local[j], local[p]);
        let l = len(d);
        if !skeleton[j].iter().all(|v| v.is_finite()) || !(l > 1e-6) || !lengths[j].is_finite() {
            placed[j] = skeleton[j];
            continue;
        }
        let dir = world(frame, [d[0] / l, d[1] / l, d[2] / l], false);
        placed[j] = std::array::from_fn(|c| placed[p][c] + dir[c] * lengths[j]);
    }
    for (s, n) in skeleton.iter_mut().zip(placed) {
        if s.iter().all(|v| v.is_finite()) {
            *s = std::array::from_fn(|c| s[c] + (n[c] - s[c]) * w);
        }
    }
}

/// The tracks made in Blender (`scripts/blender/chor_v5.py`): each strike in its three versions, A (élégante,
/// minimaliste), B (dynamique), C (surnaturelle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    SpinA,
    SpinB,
    SpinC,
    FlipA,
    FlipB,
    FlipC,
    PunchA,
    PunchB,
    PunchC,
    /// V6 (05/12): a track read at run time from the file `DARNER_TRACK_SPIN` / `_FLIP` / `_PUNCH` names (a real
    /// animation retargeted on GOJO by `scripts/blender/retarget_v6.py`), for the preview's fidelity checks.
    FileSpin,
    FileFlip,
    FilePunch,
}

impl Clip {
    pub const ALL: [Clip; 9] = [Clip::SpinA, Clip::SpinB, Clip::SpinC, Clip::FlipA, Clip::FlipB, Clip::FlipC, Clip::PunchA, Clip::PunchB, Clip::PunchC];

    fn text(self) -> &'static str {
        match self {
            Clip::SpinA => include_str!("../anim/spin_a.track"),
            Clip::SpinB => include_str!("../anim/spin_b.track"),
            Clip::SpinC => include_str!("../anim/spin_c.track"),
            Clip::FlipA => include_str!("../anim/flip_a.track"),
            Clip::FlipB => include_str!("../anim/flip_b.track"),
            Clip::FlipC => include_str!("../anim/flip_c.track"),
            Clip::PunchA => include_str!("../anim/punch_a.track"),
            Clip::PunchB => include_str!("../anim/punch_b.track"),
            Clip::PunchC => include_str!("../anim/punch_c.track"),
            Clip::FileSpin | Clip::FileFlip | Clip::FilePunch => "",
        }
    }

    /// The variable naming a [`Clip::FileSpin`]-like clip's file.
    pub fn file_var(self) -> Option<&'static str> {
        match self {
            Clip::FileSpin => Some("DARNER_TRACK_SPIN"),
            Clip::FileFlip => Some("DARNER_TRACK_FLIP"),
            Clip::FilePunch => Some("DARNER_TRACK_PUNCH"),
            _ => None,
        }
    }

    /// The track, read once.
    pub fn track(self) -> &'static Track {
        static TRACKS: [std::sync::OnceLock<Track>; 9] = [const { std::sync::OnceLock::new() }; 9];
        static FILES: [std::sync::OnceLock<Track>; 3] = [const { std::sync::OnceLock::new() }; 3];
        if let Some(var) = self.file_var() {
            let i = [Clip::FileSpin, Clip::FileFlip, Clip::FilePunch].iter().position(|c| *c == self).unwrap_or(0);
            return FILES[i].get_or_init(|| {
                let path = std::env::var(var).unwrap_or_else(|_| panic!("{self:?}: {var} names no file"));
                let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{self:?}: {path}: {e}"));
                Track::parse(&text).unwrap_or_else(|e| panic!("{self:?}: {path}: {e}"))
            });
        }
        let i = Clip::ALL.iter().position(|c| *c == self).unwrap_or(0);
        TRACKS[i].get_or_init(|| Track::parse(self.text()).unwrap_or_else(|e| panic!("{self:?}: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parents_come_first_and_follow_the_segments() {
        for j in 1..JOINTS.len() {
            assert!((0..j as i32).contains(&parent(j)), "{j}");
        }
        assert_eq!((parent(13), parent(24), parent(25), parent(44), parent(63)), (12, 6, 24, 9, 62));
    }

    #[test]
    fn a_track_is_read_and_put_on_at_the_skeletons_lengths() {
        // Two frames: the rest, then the right forearm (5 -> 6) pointing forward; a skeleton with longer bones keeps
        // them.
        let mut rest: J = [[0.0; 3]; JOINTS.len()];
        for j in 1..JOINTS.len() {
            rest[j] = [0.0, 0.1 * (j % 3) as f32, -0.1 - 0.01 * j as f32];
        }
        let mut moved = rest;
        moved[6] = [rest[5][0] + len(sub(rest[6], rest[5])), rest[5][1], rest[5][2]];
        let line = |f: &J| f.iter().flat_map(|p| p.iter().map(|v| format!("{:.3}", v * 1000.0))).collect::<Vec<_>>().join(" ");
        let text = format!("TRACK 100 2000 2\n{}\n{}\nKEY 2005 pose clé\n", line(&rest), line(&moved));
        let track = Track::parse(&text).unwrap();
        assert_eq!((track.end(), track.frames.len()), (2_010.0, 2));
        assert_eq!(track.keys, vec![("pose clé".to_string(), 2_005)]);
        assert_eq!(track.throw, None);
        // V7.1: a THROW line is the target's throw, not a frame; a bad one is refused.
        let thrown = Track::parse(&format!("{text}THROW -1.16 7.19 -28\n")).unwrap();
        assert_eq!((thrown.throw, thrown.frames.len()), (Some([-1.16, 7.19, -28.0]), 2));
        assert!(Track::parse(&format!("{text}THROW 1 2\n")).is_err());
        let mut skeleton: J = rest.map(|p| p.map(|v| v * 1.5));
        let frame = ([1.0, 2.0, 3.0], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        let before = len(sub(skeleton[6], skeleton[5]));
        put_on(&mut skeleton, &frame, &track.sample(2_010.0), 1.0);
        let fore = sub(skeleton[6], skeleton[5]);
        assert!((len(fore) - before).abs() < 1e-4 && fore[0] > 0.99 * before, "{fore:?}");
        assert!(len(sub(skeleton[0], [1.0, 2.0, 3.0])) < 1e-6);
        // Half way: half the forearm's turn.
        let half = track.sample(2_005.0);
        assert!((half[6][0] - (rest[6][0] + moved[6][0]) / 2.0).abs() < 1e-4);
    }
}

#[cfg(test)]
mod clips {
    use super::*;

    #[test]
    fn every_clip_reads_with_its_key_poses() {
        for clip in Clip::ALL {
            let t = clip.track();
            assert!(t.frames.len() > 100 && t.start == 1_900.0 && t.end() >= 3_000.0, "{clip:?}");
            assert!(t.keys.len() >= 7 && t.keys.iter().any(|(n, ms)| n == "impact" && *ms == 2_500), "{clip:?}: {:?}", t.keys);
        }
    }

    #[test]
    fn a_teleport_is_a_cut_not_a_slide() {
        // The C versions teleport: half way between the two frames of a cut, one of them whole.
        for clip in [Clip::SpinC, Clip::FlipC, Clip::PunchC] {
            let t = clip.track();
            let jump = |i: usize| (0..18).map(|j| len(sub(t.frames[i][j], t.frames[i + 1][j]))).sum::<f32>() / 18.0;
            let cuts: Vec<usize> = (0..t.frames.len() - 1).filter(|&i| jump(i) > 0.25).collect();
            assert!(cuts.len() >= 2, "{clip:?}: {cuts:?}");
            for i in cuts {
                let mid = t.sample(t.start + (i as f32 + 0.4) * 1000.0 / t.fps);
                assert_eq!(mid[0], t.frames[i][0], "{clip:?} at frame {i}");
                // A key pose arrived at by this cut is drawn whole on the pose sheet: not in the cut's first half.
                for (name, ms) in &t.keys {
                    let at = (*ms as f32 - t.start) * t.fps / 1000.0;
                    assert!(!(at > i as f32 && at < i as f32 + 0.5), "{clip:?}: key {name} at {ms} ms shows the pose before the cut");
                }
            }
        }
    }
}
