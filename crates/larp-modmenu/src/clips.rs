//! LOCAL (SUKUNA, 11/12/2026): baked animation clips. A `.vanm` (tools/bake-sa-ifp.py, from the San Andreas mod's
//! `.ifp` the player allowed) holds the positions of our 64 joints ([`crate::scene::JOINTS`]) at a fixed rate, in the
//! model's frame (x right, y front, z up, metres, about the ped's centre). One clip plays at a time on the player's
//! drawing: the game adapter asks [`playing`] each pass and sets the skeleton it draws from it
//! ([`place`]), blended in and out over [`BLEND`] milliseconds. The files are read once, when first asked for, from
//! `characters\sukuna\anims` beside the models (or `LARP_MOD_ANIMS`). Nothing is read while no clip was ever asked.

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
}

impl Clip {
    pub fn parse(b: &[u8]) -> Result<Clip, String> {
        let u = |at: usize| b.get(at..at + 4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).ok_or("short file");
        if b.get(..4) != Some(b"VANM") || u(4)? != 1 {
            return Err("not a VANM version 1".into());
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
        Ok(Clip { rate: rate as f32, frames })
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
/// (`characters\gojo\models\gojo.vmdl`).
fn folder() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("LARP_MOD_ANIMS").filter(|v| !v.is_empty()) {
        return Some(v.into());
    }
    let gojo = PathBuf::from(std::env::var_os("LARP_MOD_MODEL")?);
    Some(gojo.parent()?.parent()?.parent()?.join("sukuna").join("anims"))
}

static LOADED: Mutex<Option<HashMap<String, Option<Arc<Clip>>>>> = Mutex::new(None);

/// The clip `name` (a file `<name>.vanm`, lower case), read once; `None` when it is not there or not sound.
pub fn clip(name: &str) -> Option<Arc<Clip>> {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    let map = loaded.get_or_insert_with(HashMap::new);
    if let Some(c) = map.get(name) {
        return c.clone();
    }
    let read = folder().map(|f| f.join(format!("{name}.vanm"))).and_then(|p| match std::fs::read(&p) {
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
    map.insert(name.to_owned(), read.clone());
    read
}

/// What plays: the clip, when it began (the adapter's clock, milliseconds), its speed, when it is let go (`u64::MAX`:
/// at its end), and whether its last pose is held until [`stop`].
struct Playing {
    clip: Arc<Clip>,
    began: u64,
    speed: f32,
    hold: bool,
    stopped: Option<u64>,
    /// Begun over another clip: whole at once.
    warm: bool,
}

static PLAYING: Mutex<Option<Playing>> = Mutex::new(None);

/// Starts `name` at `now` (replacing what plays); whether the clip is there. `hold`: its last pose stays until
/// [`stop`].
pub fn play(name: &str, now: u64, speed: f32, hold: bool) -> bool {
    let Some(clip) = clip(name) else { return false };
    let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    // Started while another still plays: no blend in from the title's pose (the player, 11/12: in the domain the body
    // let go of its sign and turned each time the stance was played again).
    let warm = playing.as_ref().is_some_and(|p| p.stopped.is_none() && (p.hold || (now.saturating_sub(p.began) as f32 * p.speed) < p.clip.length() as f32));
    *playing = Some(Playing { clip, began: now, speed: speed.clamp(0.05, 8.0), hold, stopped: None, warm });
    true
}

/// Lets go of what plays (it blends out from `now`).
pub fn stop(now: u64) {
    if let Some(p) = PLAYING.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        p.stopped.get_or_insert(now);
    }
}

/// How far into the playing clip `now` is, as a fraction of its length (the San Andreas scripts time their hits by
/// it); `None` when nothing plays.
pub fn progress(now: u64) -> Option<f32> {
    let playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    let p = playing.as_ref()?;
    Some((now.saturating_sub(p.began) as f32 * p.speed / p.clip.length().max(1) as f32).min(1.0))
}

/// The pose to draw at `now` and its weight over the title's (0 to 1), in the model's frame; `None` when nothing
/// plays (a finished clip is dropped here).
pub fn playing(now: u64) -> Option<(Skeleton, f32)> {
    let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    let p = playing.as_ref()?;
    let age = now.saturating_sub(p.began);
    let into = age as f32 * p.speed;
    let end = p.clip.length() as f32;
    // Let go at the end unless held.
    let out_from = p.stopped.or((!p.hold && into >= end).then(|| p.began + (end / p.speed) as u64));
    let weight_in = if p.warm { 1.0 } else { (age as f32 / BLEND as f32).min(1.0) };
    let weight_out = out_from.map_or(1.0, |from| 1.0 - (now.saturating_sub(from) as f32 / BLEND as f32).min(1.0));
    if weight_out <= 0.0 {
        *playing = None;
        return None;
    }
    Some((p.clip.at(into), weight_in.min(weight_out)))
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
}
