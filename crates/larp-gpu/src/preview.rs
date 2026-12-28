//! LOCAL (tests only, ignored by default): GOJO SATORU's TAKE-DOWN strikes made into videos and pictures off the game
//! (05/12, the player: "teste les animations en amont, donne-moi un rendu en vidéo"). The player's model is bent on a
//! skeleton read from the game's journal (a standing GOJO), posed by `larp_modmenu::moves` (what the game draws),
//! skinned on the CPU the way `inscene`'s shader does it (the same frames, bone rows and stretch from `skinned`),
//! drawn by a small rasteriser (depth, atlas, lights) and handed to ffmpeg.
//!
//! V4 (05/12 night, the player: "pense comme un directeur d'animation", "le rendu complet du TAKE-DOWN", "vérifie le
//! véritable contact visuel du talon avec la surface du modèle adverse"): the whole TAKE-DOWN is played as the game
//! plays it (`modgame`, case 11): GOJO blinks beside the target, the hand on its head, the blue throws it up (30 m/s
//! for 300 ms, then flying: frozen 24 m up at the blink into the air), GOJO strikes beside it, the target is thrown
//! the strike's way (`Takedown::throw`) for 120 ms then falls straight down as the game holds it, GOJO blinks to the
//! ground 8 m before where it falls, it smashes into the ground. The target is a limp body in the air (the game's is
//! a ragdoll held by its frozen position: ours is a stand-in, posed) that reacts to each strike its own way.
//!
//! For each strike, into `LARP_PREVIEW_OUT`:
//! - `<name>.mp4` (30 frames a second), `<name>-ralenti.mp4` (a quarter speed), `<name>-60fps.mp4`: four views (side,
//!   behind, before, three-quarters), no effects, the animation's time stamped (the technical view), and their CSVs
//!   (every frame's joints and turns, the gap from the strike to its mark, the signed gap from the striking foot or
//!   fist's skin to the target's skin near the strike, the fastest joint);
//! - `<name>-cinema.mp4`, `-cinema-60fps.mp4`, `-cinema-ralenti.mp4`: GOJO big in a three-quarter view, a camera on
//!   keys following him, three lights (key, fill, a blue rim), a plain dark background;
//! - `<name>-analyse.mp4` (a quarter speed): side and behind, the three frames before in blue (onion skin), the paths
//!   of the striking foot or fist (orange) and of the pelvis (green), the key poses' moments marked;
//! - `<name>-sequence.mp4`, `-sequence-60fps.mp4`, `-sequence-ralenti.mp4`: the whole TAKE-DOWN from the first blink
//!   to GOJO standing on the ground, a crane camera, the game's own effects drawn plainly (orbs, rings, flashes);
//! - `<name>-joueur.mp4`, `-joueur-ralenti.mp4`: what the player's own camera sees in the air (behind his character,
//!   a little over its head, held still: the game's camera follows the character, not our drawing), with the effects;
//! - `poses-<name>-<angle>.png`: the key poses (`moves::key_poses`) side by side, from four angles (three-quarters,
//!   side, front, the player's camera behind him);
//! - `contact-<name>.txt`: the skins' gaps around the strike, every 5 ms.
//!
//! ```text
//! LARP_PREVIEW_OUT=<folder> LARP_MOD_MODEL=<gojo.vmdl> LARP_PREVIEW_TARGET=<michael.vmdl>
//! LARP_PREVIEW_SKELETON=<gojo-debout.txt> [LARP_PREVIEW_ONLY=spin|flip|punch]
//! [LARP_PREVIEW_KINDS=tech,cinema,analyse,sequence,joueur,poses,contact,joints] [LARP_PREVIEW_STYLE=v42|v4|a|b|c|file]
//! cargo test --profile fast -p larp-gpu --lib preview -- --ignored --nocapture
//! ```

use larp_modmenu::anim::{Ease, Key, Mix, key, sample};
use larp_modmenu::moves::{self, DOWN, LAUNCH, NEAR, Pose, STRIKE, Takedown, UP};
use larp_modmenu::scene::{FINGER_JOINTS, FINGERS, Grip, HAND_OPEN, HAND_RELAXED, JOINTS, Kick};

use crate::skinned::{VERTEX_BYTES, Vmdl, bone_rows, frames, rotation_rows, stretch};

type V3 = [f32; 3];
type Skeleton = [[f32; 3]; JOINTS.len()];

const W: usize = 1280;
const H: usize = 720;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3, k: f32) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-9);
    [a[0] / l, a[1] / l, a[2] / l]
}
fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}
/// Two values mixed (0: `a`), for anything a track holds.
fn lerp<T: Mix>(a: T, b: T, k: f32) -> T {
    T::mix4([&a, &b, &a, &a], [1.0 - k, k, 0.0, 0.0])
}
/// 0 before `from`, 1 after `to`, eased between.
fn ramp(age: f32, from: u64, to: u64) -> f32 {
    let k = ((age - from as f32) / (to.saturating_sub(from).max(1)) as f32).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// `skeleton` turned about `pivot` around `axis` by `degrees` (right-handed).
fn rotate(skeleton: &mut Skeleton, pivot: V3, axis: V3, degrees: f32) {
    let k = norm(axis);
    let (s, c) = degrees.to_radians().sin_cos();
    for j in skeleton.iter_mut() {
        if !j.iter().all(|v| v.is_finite()) {
            continue;
        }
        let v = sub(*j, pivot);
        let r = add(add(add([0.0; 3], v, c), cross(k, v), s), k, dot(k, v) * (1.0 - c));
        *j = add(pivot, r, 1.0);
    }
}

/// `skeleton` tipped over about `pivot`: its up going towards `toward` (horizontal) by `degrees`.
fn tip(skeleton: &mut Skeleton, pivot: V3, toward: V3, degrees: f32) {
    if degrees.abs() > 0.01 {
        rotate(skeleton, pivot, cross([0.0, 0.0, 1.0], toward), degrees);
    }
}

/// A model ready to be bent: its file, its bind frames.
struct Model {
    vmdl: Vmdl,
    bind: Vec<([V3; 3], V3)>,
}

impl Model {
    fn load(path: &str) -> Model {
        let vmdl = Vmdl::parse(&std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap_or_else(|e| panic!("{path}: {e}"));
        let bind = frames(&vmdl.joints, &vmdl.segments).expect("the model's bind joints make frames");
        Model { vmdl, bind }
    }

    /// Each vertex's position and normal on `skeleton` (world), as `inscene`'s vertex shader makes them.
    fn skin(&self, skeleton: &Skeleton) -> Option<Vec<(V3, V3)>> {
        self.skin_fingers(skeleton, true)
    }

    /// [`Model::skin`], the fingers rebuilt with the model's lengths (`skinned::model_fingers`, as the game draws
    /// them) or not.
    fn skin_fingers(&self, skeleton: &Skeleton, own_fingers: bool) -> Option<Vec<(V3, V3)>> {
        let skeleton = &crate::skinned::model_fingers_if(own_fingers, &self.vmdl.joints, skeleton)[..];
        let now = frames(skeleton, &self.vmdl.segments)?;
        let rows = bone_rows(&self.bind, &now);
        let fit = stretch(&self.vmdl.joints, skeleton, &self.vmdl.segments, true);
        Some(self.skin_rows(&rows, &fit))
    }

    /// Each vertex under these rows and fits (`skinned::actor_rows`), as the shader has it.
    fn skin_rows(&self, rows: &[[f32; 12]], fit: &[f32]) -> Vec<(V3, V3)> {
        let axes: Vec<(V3, f32, f32, f32)> = self
            .bind
            .iter()
            .zip(fit)
            .zip(&self.vmdl.segments)
            .map(|(((frame, origin), &k), s)| {
                let x = frame[0];
                let d = sub(self.vmdl.joints[s[1] as usize], self.vmdl.joints[s[0] as usize]);
                (x, dot(x, *origin), k, if k != 1.0 { dot(d, d).sqrt() } else { 0.0 })
            })
            .collect();
        let place = |s: usize, p: V3, w: f32| -> V3 {
            let r = &rows[s];
            [r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3] * w, r[4] * p[0] + r[5] * p[1] + r[6] * p[2] + r[7] * w, r[8] * p[0] + r[9] * p[1] + r[10] * p[2] + r[11] * w]
        };
        let bend = |s: usize, p: V3| -> V3 {
            let (x, at, k, len) = axes[s];
            if len <= 0.0 {
                return p;
            }
            let u = dot(x, p) - at;
            let du = if u <= 0.0 { 0.0 } else { u.min(len) * (k - 1.0) };
            add(p, x, du)
        };
        self.vmdl
                .vertices
                .chunks(VERTEX_BYTES)
                .map(|v| {
                    let f = |o: usize| f32::from_le_bytes(v[o..o + 4].try_into().unwrap());
                    let (p, n) = ([f(0), f(4), f(8)], [f(12), f(16), f(20)]);
                    let (s0, s1) = (v[28] as usize, v[29] as usize);
                    let (w0, w1) = (f32::from(v[30]) / 255.0, f32::from(v[31]) / 255.0);
                    let mut by = vec![(s0, w0), (s1, w1)];
                    // Two more, in the colour's place (the faces of the Storm games' and of JOJO's bodies).
                    if v[43] & 1 == 1 {
                        by.extend([(v[24] as usize, f32::from(v[26]) / 255.0), (v[25] as usize, f32::from(v[27]) / 255.0)]);
                    }
                    let sum = |of: &dyn Fn(usize) -> V3| by.iter().fold([0.0; 3], |a, (s, w)| add(a, of(*s), *w));
                    (sum(&|s| place(s, bend(s, p), 1.0)), sum(&|s| place(s, n, 0.0)))
                })
                .collect()
    }

    /// LOCAL (VICE SOULS step 0B, 12/12/2026): each vertex's position and normal for `pose` (local rotations on the
    /// model's own skeleton, its `SKEL` block) by the rotation path (`skinned::rotation_rows`): no stretch, no rebuilt
    /// fingers, the twist of every bone as the clip gives it. `None` without a `SKEL` block.
    fn skin_pose(&self, pose: &larp_modmenu::skel::Pose) -> Option<Vec<(V3, V3)>> {
        let rows = rotation_rows(&self.vmdl, pose, [0.0; 3])?;
        let place = |s: usize, p: V3, w: f32| -> V3 {
            let r = &rows[s];
            [r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3] * w, r[4] * p[0] + r[5] * p[1] + r[6] * p[2] + r[7] * w, r[8] * p[0] + r[9] * p[1] + r[10] * p[2] + r[11] * w]
        };
        Some(
            self.vmdl
                .vertices
                .chunks(VERTEX_BYTES)
                .map(|v| {
                    let f = |o: usize| f32::from_le_bytes(v[o..o + 4].try_into().unwrap());
                    let (p, n) = ([f(0), f(4), f(8)], [f(12), f(16), f(20)]);
                    let (s0, s1) = (v[28] as usize, v[29] as usize);
                    let (w0, w1) = (f32::from(v[30]) / 255.0, f32::from(v[31]) / 255.0);
                    let at = [place(s0, p, 1.0), place(s1, p, 1.0)];
                    let nn = [place(s0, n, 0.0), place(s1, n, 0.0)];
                    (std::array::from_fn(|c| at[0][c] * w0 + at[1][c] * w1), std::array::from_fn(|c| nn[0][c] * w0 + nn[1][c] * w1))
                })
                .collect(),
        )
    }

    /// The vertices of the part that strikes (bound mostly to a segment starting at one of these joints): the right
    /// foot for the kicks, the right hand and its fingers for the punch.
    fn striking_vertices(&self, kind: Takedown) -> Vec<usize> {
        let starts: Vec<usize> = match kind {
            Takedown::Spin | Takedown::Flip => vec![12],
            Takedown::Punch => [6, 20, 21].into_iter().chain(FINGERS..FINGERS + FINGER_JOINTS).collect(),
        };
        self.vmdl
            .vertices
            .chunks(VERTEX_BYTES)
            .enumerate()
            .filter(|(_, v)| {
                let seg = if v[30] >= v[31] { v[28] } else { v[29] } as usize;
                starts.contains(&(self.vmdl.segments[seg][0] as usize))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The colour at texture coordinates `uv` of atlas tile `tile` (bilinear, wrapping in the tile), else the vertex's.
    fn texel(&self, uv: [f32; 2], tile: u8, fallback: [f32; 4]) -> [f32; 4] {
        let Some(a) = self.vmdl.atlas.as_ref().filter(|_| tile != 255) else { return fallback };
        let (size, high) = (a.tile as usize, a.high as usize);
        let width = size * a.columns as usize;
        let origin = ((tile as usize % a.columns as usize) * size, (tile as usize / a.columns as usize) * high);
        let fx = uv[0].rem_euclid(1.0) * size as f32 - 0.5;
        let fy = uv[1].rem_euclid(1.0) * high as f32 - 0.5;
        let (lx, ly) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - lx, fy - ly);
        let ax = (lx as i64).rem_euclid(size as i64) as usize;
        let ay = (ly as i64).rem_euclid(high as i64) as usize;
        let (bx, by) = ((ax + 1) % size, (ay + 1) % high);
        let get = |x: usize, y: usize| {
            let o = ((origin.1 + y) * width + origin.0 + x) * 4;
            let t = &a.texels[o..o + 4];
            [t[0], t[1], t[2], t[3]].map(|c| f32::from(c) / 255.0)
        };
        let lerp = |p: [f32; 4], q: [f32; 4], t: f32| std::array::from_fn(|c| p[c] + (q[c] - p[c]) * t);
        lerp(lerp(get(ax, ay), get(bx, ay), tx), lerp(get(ax, by), get(bx, by), tx), ty)
    }
}

/// The closest point to `p` on the triangle `a b c` (Ericson, Real-Time Collision Detection, 5.1.5).
fn closest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return add(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let k = 1.0 / (va + vb + vc);
    add(add(a, ab, vb * k), ac, vc * k)
}

/// Whether `p` is inside the skin: a ray out of it crosses the skin an odd number of times, along two directions
/// (a skin not quite closed, a sleeve's opening, can fool one).
fn inside(p: V3, skin: &[(V3, V3)], indices: &[u32]) -> bool {
    [[0.31, 0.13, 0.94], [-0.27, 0.91, -0.31]].iter().all(|dir| {
        let dir = norm(*dir);
        let mut hits = 0;
        for tri in indices.chunks(3) {
            let (a, b, c) = (skin[tri[0] as usize].0, skin[tri[1] as usize].0, skin[tri[2] as usize].0);
            // Möller-Trumbore.
            let (e1, e2) = (sub(b, a), sub(c, a));
            let h = cross(dir, e2);
            let det = dot(e1, h);
            if det.abs() < 1e-9 || !det.is_finite() {
                continue;
            }
            let f = 1.0 / det;
            let s = sub(p, a);
            let u = f * dot(s, h);
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = cross(s, e1);
            let v = f * dot(dir, q);
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            if f * dot(e2, q) > 1e-6 {
                hits += 1;
            }
        }
        hits % 2 == 1
    })
}

/// The signed gap from the points `pts` to the skin `skin` (its triangles `indices`): each point's distance to the
/// skin, negative when it is inside ([`inside`], asked of the points within 0.3 m); then the deepest inside if any
/// point is, else the least outside (a part half in the target has points on its skin: their distance, nought, said
/// nothing). None when no triangle is within 0.6 m.
fn surface_gap(pts: &[V3], skin: &[(V3, V3)], indices: &[u32]) -> Option<(f32, V3)> {
    // The fingers' joints the standing skeleton leaves out bend their vertices nowhere (not a number): left out.
    let finite = |p: &V3| p.iter().all(|v| v.is_finite());
    let pts: Vec<V3> = pts.iter().copied().filter(finite).collect();
    if pts.is_empty() {
        return None;
    }
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in &pts {
        for c in 0..3 {
            lo[c] = lo[c].min(p[c] - 0.6);
            hi[c] = hi[c].max(p[c] + 0.6);
        }
    }
    // Each point's closest point on the skin (distance, the point).
    let mut each: Vec<Option<(f32, V3)>> = vec![None; pts.len()];
    for tri in indices.chunks(3) {
        let (a, b, c) = (skin[tri[0] as usize].0, skin[tri[1] as usize].0, skin[tri[2] as usize].0);
        if !(finite(&a) && finite(&b) && finite(&c)) {
            continue;
        }
        if (0..3).any(|k| a[k].max(b[k]).max(c[k]) < lo[k] || a[k].min(b[k]).min(c[k]) > hi[k]) {
            continue;
        }
        for (p, slot) in pts.iter().zip(each.iter_mut()) {
            let q = closest_on_triangle(*p, a, b, c);
            let d = length(sub(*p, q));
            if slot.is_none_or(|(g, _)| d < g) {
                *slot = Some((d, q));
            }
        }
    }
    let signed: Vec<(f32, V3)> = pts.iter().zip(&each).filter_map(|(p, e)| e.map(|(d, q)| (if d < 0.3 && inside(*p, skin, indices) { -d } else { d }, q))).collect();
    let deepest = signed.iter().filter(|(s, _)| *s < 0.0).min_by(|x, y| x.0.total_cmp(&y.0));
    deepest.or_else(|| signed.iter().min_by(|x, y| x.0.total_cmp(&y.0))).copied()
}

/// A camera: its eye, its axes (right, up, forward), its focal length (from the vertical field of view) and the size
/// of the panel it draws.
#[derive(Clone)]
struct Camera {
    eye: V3,
    axes: [V3; 3],
    focal: f32,
    w: usize,
    h: usize,
}

impl Camera {
    fn looking(eye: V3, at: V3, fov_degrees: f32, w: usize, h: usize) -> Camera {
        let f = norm(sub(at, eye));
        let r = norm(cross(f, [0.0, 0.0, 1.0]));
        let u = cross(r, f);
        Camera { eye, axes: [r, u, f], focal: 1.0 / (fov_degrees.to_radians() / 2.0).tan(), w, h }
    }

    /// A point on the panel (pixels) and its depth, or None behind the near plane.
    fn project(&self, p: V3) -> Option<(f32, f32, f32)> {
        let d = sub(p, self.eye);
        let (x, y, z) = (dot(d, self.axes[0]), dot(d, self.axes[1]), dot(d, self.axes[2]));
        let k = self.focal * self.h as f32 / 2.0;
        (z > 0.05).then(|| (self.w as f32 / 2.0 + x / z * k, self.h as f32 / 2.0 - y / z * k, z))
    }

    /// The ray through a pixel (world direction).
    fn ray(&self, x: f32, y: f32) -> V3 {
        let k = self.focal * self.h as f32 / 2.0;
        let (sx, sy) = ((x - self.w as f32 / 2.0) / k, -(y - self.h as f32 / 2.0) / k);
        norm(add(add(self.axes[2], self.axes[0], sx), self.axes[1], sy))
    }
}

/// A camera move on keys: the point looked at, the eye from it, the field of view.
struct Rig {
    at: Vec<Key<V3>>,
    eye: Vec<Key<V3>>,
    fov: Vec<Key<f32>>,
}

impl Rig {
    fn camera(&self, age: f32, w: usize, h: usize) -> Camera {
        let at = sample(&self.at, age, true);
        Camera::looking(add(at, sample(&self.eye, age, true), 1.0), at, sample(&self.fov, age, true), w, h)
    }
}

/// How a panel is lit and what is behind: the technical views' plain light over a sky and a checked ground; the
/// cinema's studio (key, fill, a blue rim, a dark plain background, filmic tones); outdoors (the sun, a sky, the
/// ground with the bodies' shadows, filmic tones).
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Studio,
    Outdoor,
    /// The launcher's portraits: the body's own colour, unlit, and its normal as the camera has it (right, up, to it).
    Colour,
    Normal,
}

const SUN: V3 = [0.35, -0.45, 0.82];

/// The light on a point of a body (`albedo` linear).
fn shade(look: Look, cam: &Camera, n: V3, p: V3, albedo: V3) -> V3 {
    if look == Look::Colour {
        return albedo;
    }
    if look == Look::Normal {
        return [dot(n, cam.axes[0]), dot(n, cam.axes[1]), -dot(n, cam.axes[2])];
    }
    if look == Look::Plain {
        let sun = dot(n, norm([0.3, -0.25, 0.92])).clamp(0.0, 1.0);
        let sky = 0.5 + 0.5 * n[2];
        let light = 0.25 + 0.2 * sky + 0.6 * sun;
        return albedo.map(|a| a * light * 1.6);
    }
    let [r, u, f] = cam.axes;
    let v = norm(sub(cam.eye, p));
    let studio = look == Look::Studio;
    // The key high on the camera's left before the body, the fill low on its right, the rim behind on the right.
    let key = if studio { norm(add(add(scale(r, -0.55), u, 0.75), f, -0.45)) } else { norm(SUN) };
    let fill = norm(add(add(scale(r, 0.8), u, -0.1), f, -0.5));
    let rim = norm(add(add(scale(r, 0.45), u, 0.4), f, 0.8));
    let kd = ((dot(n, key) + 0.25) / 1.25).max(0.0).powf(1.3);
    let fd = dot(n, fill).max(0.0);
    let fresnel = (1.0 - dot(n, v).clamp(0.0, 1.0)).powf(2.2);
    let rd = (dot(n, rim) + 0.3).max(0.0) * fresnel;
    let amb = 0.10 + 0.10 * (0.5 + 0.5 * n[2]);
    let (key_k, rim_k) = if studio { (1.4, 0.8) } else { (1.3, 0.45) };
    let (key_c, fill_c, amb_c, rim_c) = ([1.0, 0.95, 0.88], [0.6, 0.75, 1.0], [0.8, 0.9, 1.1], [0.45, 0.68, 1.25]);
    std::array::from_fn(|c| albedo[c] * (amb * amb_c[c] + key_k * kd * key_c[c] + 0.28 * fd * fill_c[c]) + rd * rim_k * rim_c[c])
}

fn scale(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// Filmic tones (ACES fitted), then sRGB.
fn tone(c: f32, look: Look) -> u8 {
    let x = if look == Look::Plain {
        c.clamp(0.0, 1.0)
    } else {
        let x = (c * 1.1).max(0.0);
        (x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
    };
    (x.powf(1.0 / 2.2) * 255.0 + 0.5) as u8
}

/// One panel's picture: colours (linear) and depths.
struct Panel {
    w: usize,
    h: usize,
    look: Look,
    colour: Vec<V3>,
    depth: Vec<f32>,
}

impl Panel {
    /// What is behind the bodies; `shadows`: the bodies' pelvises (a soft shadow under each, outdoors).
    fn new(cam: &Camera, look: Look, shadows: &[V3]) -> Panel {
        let (w, h) = (cam.w, cam.h);
        let mut colour = vec![[0.0; 3]; w * h];
        for y in 0..h {
            for x in 0..w {
                let ray = cam.ray(x as f32 + 0.5, y as f32 + 0.5);
                colour[y * w + x] = match look {
                    Look::Colour | Look::Normal => [0.0; 3],
                    Look::Plain => {
                        if ray[2] < -1e-3 {
                            let t = -cam.eye[2] / ray[2];
                            let g = add(cam.eye, ray, t);
                            let check = ((g[0].floor() + g[1].floor()) as i64).rem_euclid(2) == 0;
                            let fade = (-t / 60.0).exp();
                            let base = if check { 0.32 } else { 0.22 };
                            let v = base * fade + 0.18 * (1.0 - fade);
                            [v, v * 1.02, v * 0.95]
                        } else {
                            let k = ray[2].clamp(0.0, 1.0);
                            [0.35 - 0.2 * k, 0.45 - 0.15 * k, 0.6]
                        }
                    }
                    Look::Studio => {
                        // A dark backdrop, lighter low and behind the body, darker to the edges.
                        let (sx, sy) = ((x as f32 / w as f32 - 0.5) * 2.0, (y as f32 / h as f32 - 0.5) * 2.0);
                        let low = (sy * 0.5 + 0.5).clamp(0.0, 1.0);
                        let glow = (-(sx * sx * 0.9 + (sy + 0.1) * (sy + 0.1) * 1.6)).exp();
                        std::array::from_fn(|c| [0.012, 0.014, 0.022][c] * (1.0 - low) + [0.05, 0.055, 0.068][c] * low + [0.07, 0.08, 0.105][c] * glow)
                    }
                    Look::Outdoor => {
                        let horizon = [0.55, 0.62, 0.72];
                        if ray[2] < -1e-3 && cam.eye[2] > 0.0 {
                            let t = -cam.eye[2] / ray[2];
                            let g = add(cam.eye, ray, t);
                            let check = ((g[0].floor() + g[1].floor()) as i64).rem_euclid(2) == 0;
                            let albedo = if check { 0.17 } else { 0.14 };
                            let mut lit = albedo * (0.35 + 1.25 * norm(SUN)[2]);
                            for s in shadows {
                                let d = ((g[0] - s[0]).powi(2) + (g[1] - s[1]).powi(2)).sqrt();
                                lit *= 1.0 - 0.6 * (-(d / 0.55).powi(2)).exp() / (1.0 + 0.12 * s[2].max(0.0));
                            }
                            let fog = 1.0 - (-t / 90.0).exp();
                            std::array::from_fn(|c| lit * [1.0, 0.98, 0.92][c] * (1.0 - fog) + horizon[c] * fog)
                        } else {
                            let k = ray[2].clamp(0.0, 1.0).powf(0.6);
                            std::array::from_fn(|c| horizon[c] * (1.0 - k) + [0.16, 0.28, 0.55][c] * k)
                        }
                    }
                };
            }
        }
        Panel { w, h, look, colour, depth: vec![f32::INFINITY; w * h] }
    }

    /// `model` bent as `skinned` drawn from `cam`, each pixel handed to `put` (its index and colour).
    fn raster(&self, cam: &Camera, model: &Model, skinned: &[(V3, V3)], tint: V3, depth: &mut [f32], mut put: impl FnMut(usize, V3)) {
        let (w, h) = (self.w, self.h);
        let v = &model.vmdl.vertices;
        let projected: Vec<Option<(f32, f32, f32)>> = skinned.iter().map(|(p, _)| cam.project(*p)).collect();
        let drawn = model.vmdl.parts(Default::default()).into_iter().map(|(a, n)| a as usize..(a + n) as usize);
        for tri in drawn.flat_map(|r| model.vmdl.indices[r].chunks(3)) {
            let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let (Some(a), Some(b), Some(c)) = (projected[ids[0]], projected[ids[1]], projected[ids[2]]) else { continue };
            let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            if area.abs() < 1e-6 {
                continue;
            }
            let (x0, x1) = (a.0.min(b.0).min(c.0).floor().max(0.0) as usize, (a.0.max(b.0).max(c.0).ceil().max(0.0) as usize).min(w - 1));
            let (y0, y1) = (a.1.min(b.1).min(c.1).floor().max(0.0) as usize, (a.1.max(b.1).max(c.1).ceil().max(0.0) as usize).min(h - 1));
            if x0 > x1 || y0 > y1 || a.0.max(b.0).max(c.0) < 0.0 || a.1.max(b.1).max(c.1) < 0.0 {
                continue;
            }
            let vert = |i: usize| &v[i * VERTEX_BYTES..(i + 1) * VERTEX_BYTES];
            let uv = |i: usize| {
                let s = vert(i);
                [f32::from_le_bytes(s[32..36].try_into().unwrap()), f32::from_le_bytes(s[36..40].try_into().unwrap())]
            };
            let col = |i: usize| {
                let s = vert(i);
                [s[24], s[25], s[26], s[27]].map(|c| f32::from(c) / 255.0)
            };
            let tile = vert(ids[0])[40];
            let (uva, uvb, uvc) = (uv(ids[0]), uv(ids[1]), uv(ids[2]));
            let (na, nb, nc) = (skinned[ids[0]].1, skinned[ids[1]].1, skinned[ids[2]].1);
            let (qa, qb, qc) = (skinned[ids[0]].0, skinned[ids[1]].0, skinned[ids[2]].0);
            let fallback = col(ids[0]);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let wa = ((b.0 - px) * (c.1 - py) - (b.1 - py) * (c.0 - px)) / area;
                    let wb = ((c.0 - px) * (a.1 - py) - (c.1 - py) * (a.0 - px)) / area;
                    let wc = 1.0 - wa - wb;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let (pa, pb, pc) = (wa / a.2, wb / b.2, wc / c.2);
                    let z = 1.0 / (pa + pb + pc);
                    let at = y * w + x;
                    if z >= depth[at] {
                        continue;
                    }
                    let (pa, pb, pc) = (pa * z, pb * z, pc * z);
                    let t = [uva[0] * pa + uvb[0] * pb + uvc[0] * pc, uva[1] * pa + uvb[1] * pb + uvc[1] * pc];
                    let base = model.texel(t, tile, fallback);
                    if base[3] < 0.5 {
                        continue;
                    }
                    let mut n = norm(std::array::from_fn(|k| na[k] * pa + nb[k] * pb + nc[k] * pc));
                    let p = std::array::from_fn(|k| qa[k] * pa + qb[k] * pb + qc[k] * pc);
                    // A face seen from behind (a sleeve's inside) lit as its front.
                    if dot(n, sub(cam.eye, p)) < 0.0 && self.look != Look::Plain {
                        n = scale(n, -1.0);
                    }
                    depth[at] = z;
                    let albedo = std::array::from_fn(|k| base[k].clamp(0.0, 1.0).powf(2.2) * tint[k]);
                    put(at, shade(self.look, cam, n, p, albedo));
                }
            }
        }
    }

    fn draw(&mut self, cam: &Camera, model: &Model, skinned: &[(V3, V3)], tint: V3) {
        let mut depth = std::mem::take(&mut self.depth);
        let mut colour = std::mem::take(&mut self.colour);
        self.raster(cam, model, skinned, tint, &mut depth, |at, c| colour[at] = c);
        self.depth = depth;
        self.colour = colour;
    }

    /// A ghost of `model` (onion skin): drawn alone, then laid over what is behind it, `alpha` of it, tinted.
    fn ghost(&mut self, cam: &Camera, model: &Model, skinned: &[(V3, V3)], tint: V3, alpha: f32) {
        let mut depth = vec![f32::INFINITY; self.w * self.h];
        let mut colour: Vec<Option<V3>> = vec![None; self.w * self.h];
        self.raster(cam, model, skinned, tint, &mut depth, |at, c| colour[at] = Some(c));
        for (i, c) in colour.iter().enumerate() {
            if let Some(c) = c {
                if depth[i] < self.depth[i] {
                    let p = self.colour[i];
                    self.colour[i] = std::array::from_fn(|k| p[k] * (1.0 - alpha) + c[k] * alpha);
                }
            }
        }
    }

    /// Light added around `at` (a glow `radius` metres wide), hidden behind what stands well before it.
    fn glow(&mut self, cam: &Camera, g: &Glow) {
        let Some((x, y, z)) = cam.project(g.at) else { return };
        let k = cam.focal * cam.h as f32 / 2.0;
        let r = (g.radius * k / z).max(1.0);
        let reach = (r * 2.2) as i32 + 1;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (px, py) = (x as i32 + dx, y as i32 + dy);
                if px < 0 || py < 0 || px as usize >= self.w || py as usize >= self.h {
                    continue;
                }
                let at = py as usize * self.w + px as usize;
                if self.depth[at] < z - g.radius {
                    continue;
                }
                let d2 = (dx * dx + dy * dy) as f32 / (r * r);
                let a = g.strength * ((-d2 * 2.5).exp() * 0.8 + (-d2 * 12.0).exp() * 0.6);
                self.colour[at] = add(self.colour[at], g.colour, a);
            }
        }
    }

    /// A ring of light (round `normal`), as glows along it.
    fn ring(&mut self, cam: &Camera, ring: &Ring) {
        let n = norm(ring.normal);
        let a = norm(cross(n, if n[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
        let b = cross(n, a);
        let steps = 96;
        for i in 0..steps {
            let t = i as f32 / steps as f32 * std::f32::consts::TAU;
            let p = add(add(ring.at, a, ring.radius * t.cos()), b, ring.radius * t.sin());
            self.glow(cam, &Glow { at: p, radius: (ring.radius * 0.06).clamp(0.03, 0.25), colour: ring.colour, strength: ring.strength * 0.35 });
        }
    }

    /// A small square at `p`, drawn over everything.
    fn mark(&mut self, cam: &Camera, p: V3, colour: V3, half: i32) {
        let Some((x, y, _)) = cam.project(p) else { return };
        for dy in -half..=half {
            for dx in -half..=half {
                let (px, py) = (x as i32 + dx, y as i32 + dy);
                if px >= 0 && py >= 0 && (px as usize) < self.w && (py as usize) < self.h {
                    self.colour[py as usize * self.w + px as usize] = colour;
                }
            }
        }
    }

    /// A line through `points`, drawn over everything, a dot every fourth point.
    fn path(&mut self, cam: &Camera, points: &[V3], colour: V3) {
        for pair in points.windows(2) {
            let (Some(a), Some(b)) = (cam.project(pair[0]), cam.project(pair[1])) else { continue };
            let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) as usize).clamp(1, 400);
            for s in 0..=steps {
                let k = s as f32 / steps as f32;
                let (x, y) = ((a.0 + (b.0 - a.0) * k) as i32, (a.1 + (b.1 - a.1) * k) as i32);
                if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
                    self.colour[y as usize * self.w + x as usize] = colour;
                }
            }
        }
        for p in points.iter().step_by(4) {
            self.mark(cam, *p, colour, 1);
        }
    }

    /// Into `frame` (RGB, `stride` pixels wide) at (`x`, `y`).
    fn blit(&self, frame: &mut [u8], stride: usize, x: usize, y: usize) {
        for row in 0..self.h {
            for col in 0..self.w {
                let c = self.colour[row * self.w + col];
                let o = ((y + row) * stride + x + col) * 3;
                for i in 0..3 {
                    frame[o + i] = tone(c[i], self.look);
                }
            }
        }
    }
}

/// The standing skeleton (one joint a line, "x y z", pelvis at the origin facing +y, feet on z = 0).
fn read_skeleton(path: &str) -> Skeleton {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut s = [[f32::NAN; 3]; JOINTS.len()];
    for (i, line) in text.lines().take(JOINTS.len()).enumerate() {
        let v: Vec<f32> = line.split_whitespace().map(|w| w.parse().unwrap_or(f32::NAN)).collect();
        if v.len() == 3 {
            s[i] = [v[0], v[1], v[2]];
        }
    }
    // The title's fingers start at the palm's base: moved down a bone as the game adapter does.
    larp_modmenu::scene::fingers_from_title(&mut s, [[None; 4]; 2]);
    larp_modmenu::scene::complete(&mut s);
    s
}

/// `base` with its pelvis at `pelvis`, turned so that it faces `heading` the way the game measures it (its
/// shoulders' and hips' lines together, `skeleton_heading`), as the game turns our drawing.
fn placed(base: &Skeleton, pelvis: V3, heading: f32) -> Skeleton {
    let mut s = *base;
    let o = s[0];
    for j in s.iter_mut() {
        *j = add(sub(*j, o), pelvis, 1.0);
    }
    let measured = moves::facing_frame(&s).map_or(0.0, |(_, [f, _, _])| (-f[0]).atan2(f[1]).to_degrees());
    moves::turn(&mut s, heading - measured);
    s
}

#[derive(Clone, Copy)]
struct Glow {
    at: V3,
    radius: f32,
    colour: V3,
    strength: f32,
}

#[derive(Clone, Copy)]
struct Ring {
    at: V3,
    radius: f32,
    normal: V3,
    colour: V3,
    strength: f32,
}

/// What is drawn at one moment of the TAKE-DOWN: GOJO (none before the take-down on the views of the strike), the
/// target, the strike's pose, where the strike lands and its mark, the game's effects.
struct Shot {
    gojo: Option<Skeleton>,
    /// GOJO beside the target in the air (UP to DOWN): the strike's frames.
    air: bool,
    target: Skeleton,
    pose: Pose,
    hit: V3,
    mark: V3,
    glows: Vec<Glow>,
    rings: Vec<Ring>,
}

const BLUE: V3 = [0.25, 0.5, 1.0];
const PALE: V3 = [0.75, 0.9, 1.0];

/// The TAKE-DOWN's place: the target standing at the origin facing -y (the player's GOJO comes from -y, the view
/// along +y), the ground at z = 0.
struct World {
    base: Skeleton,
    /// The pelvis's height standing.
    stand: f32,
}

impl World {
    fn new(base: Skeleton) -> World {
        // From the lowest joint (the toes) on the ground.
        let feet = base.iter().take(24).filter(|j| j[2].is_finite()).map(|j| j[2]).fold(f32::INFINITY, f32::min);
        let stand = base[0][2] - feet;
        World { base, stand }
    }

    /// How far the blue has thrown the target up at `age`: 30 m/s for 300 ms, then flying (`modgame`: thrown again
    /// each pass for 300 ms, then left to fall).
    fn rise(age: f32) -> f32 {
        let t = ((age - LAUNCH as f32) / 1000.0).max(0.0);
        if t < 0.3 { 30.0 * t } else { 9.0 + 30.0 * (t - 0.3) - 4.9 * (t - 0.3).powi(2) }
    }

    /// The target's pelvis frozen in the air (from the blink up to the strike).
    fn frozen(&self) -> V3 {
        [0.0, 0.0, self.stand + World::rise(UP as f32)]
    }

    /// GOJO's pelvis beside it in the air (`Takedown::air_place`: back along the view, to its left, up).
    fn gojo_air(&self, kind: Takedown) -> V3 {
        let (back, aside, high) = kind.air_place();
        add(self.frozen(), [-aside, -back, high], 1.0)
    }

    /// GOJO's heading in the air: turned to face the target (`modgame` stage 3, V4.1; heading rising to the left).
    fn gojo_heading(kind: Takedown) -> f32 {
        let (back, aside, _) = kind.air_place();
        -aside.atan2(back).to_degrees()
    }

    /// The target's pelvis after the strike, as the game moves it: thrown the strike's way (gravity on) for 120 ms,
    /// then falling straight down never faster than what lands it 1 m over the ground in a pass (48 m/s at most);
    /// with the moment it smashes into the ground (1.6 m over it).
    fn fall(&self, kind: Takedown, age: f32) -> (V3, Option<f32>) {
        let mut p = self.frozen();
        let v0 = kind.throw();
        // The view is +y, the player's right +x.
        let mut v = [v0[1], v0[0], v0[2]];
        let mut t = STRIKE as f32;
        let dt = 2.0;
        while t < age {
            if t - (STRIKE as f32) < 120.0 {
                v[2] -= 9.8 * dt / 1000.0;
            } else {
                v = [0.0, 0.0, -((p[2] - 1.0) * 30.0).clamp(0.0, 48.0)];
            }
            p = add(p, v, dt / 1000.0);
            t += dt;
            if p[2] < 1.6 || t > (DOWN + 1_500) as f32 {
                return (p, Some(t));
            }
        }
        (p, None)
    }

    /// The target's pelvis at `age` and when it smashed into the ground, if it has.
    fn target_pelvis(&self, kind: Takedown, age: f32) -> (V3, Option<f32>) {
        if age < LAUNCH as f32 {
            ([0.0, 0.0, self.stand], None)
        } else if age < UP as f32 {
            ([0.0, 0.0, self.stand + World::rise(age)], None)
        } else if age < STRIKE as f32 {
            (self.frozen(), None)
        } else {
            self.fall(kind, age)
        }
    }

    /// The target's body: standing (held) before the blue, thrown up limp, hanging limp in the air, then struck:
    /// each strike its own reaction (ours, a stand-in for the game's ragdoll), lying where it smashed.
    fn target_body(&self, kind: Takedown, age: f32) -> Skeleton {
        let (pelvis, burst) = self.target_pelvis(kind, age);
        let lying = burst.map_or(0.0, |b| ((age - b) / 70.0).clamp(0.0, 1.0));
        let at = if lying > 0.0 { [pelvis[0], pelvis[1], lerp(pelvis[2], 0.22, lying)] } else { pelvis };
        let mut s = placed(&self.base, at, 180.0);
        if age < LAUNCH as f32 {
            return s;
        }
        let launched = ramp(age, LAUNCH, LAUNCH + 120);
        let hanging = ramp(age, LAUNCH + 450, UP);
        let air = lerp_pose(&lerp_pose(&Pose { facing: true, ..Pose::NONE }, &thrown_up(), launched), &limp(age), hanging);
        let r = if age < STRIKE as f32 {
            0.0
        } else {
            use Ease::*;
            sample(&[key(STRIKE, 0.0, Linear), key(STRIKE + 30, 1.15, Out(2.5)), key(STRIKE + 130, 0.92, InOut(2.0)), key(STRIKE + 260, 1.0, InOut(2.0))], age, false)
        };
        let pose = lerp_pose(&air, &reaction(kind), r);
        moves::apply(&mut s, &pose);
        // The whole body thrown over the strike's way (the target faces -y: its forward -y, its right -x).
        // The tumble stops where it hits the ground, and the body is laid flat there (90 degrees over, on its side,
        // face down or on its back): it went on turning and stood on its head after the burst (passe 3).
        let end = burst.map_or(age, |b| age.min(b));
        let dt = ((end - STRIKE as f32) / 1000.0).max(0.0);
        let grow = |a: f32, tau: f32, more: f32| if age < STRIKE as f32 { 0.0 } else { a * (1.0 - (-dt / tau).exp()) + more * dt };
        let flat = |deg: f32| deg + (90.0 - deg) * lying;
        let o = s[0];
        match kind {
            Takedown::Spin => {
                // Swept to the player's left by V4.1's instep; a track throwing it right (V7.1's instep sweeps that
                // way, baked::Track::throw) turns it the other way about the vertical (the tumble mirrored).
                let way = if kind.throw()[1] > 0.0 { -1.0 } else { 1.0 };
                tip(&mut s, o, [-1.0, 0.0, 0.0], flat(grow(55.0, 0.18, 40.0)));
                rotate(&mut s, o, [0.0, 0.0, 1.0], way * grow(-40.0, 0.25, -20.0));
            }
            Takedown::Flip => tip(&mut s, o, [0.0, -1.0, 0.0], flat(grow(40.0, 0.2, 30.0))),
            Takedown::Punch => tip(&mut s, o, [0.0, 1.0, 0.0], flat(grow(70.0, 0.22, 60.0))),
        }
        s
    }

    /// GOJO: where the player stood before the first blink, beside the target (the hand on its head, then thrown up
    /// with the blue), beside it in the air for the strike, on the ground 8 m before where it falls.
    fn gojo_body(&self, kind: Takedown, age: f32) -> (Skeleton, Pose, bool) {
        let a = age.max(0.0) as u64;
        let pose = moves::strike(kind, a);
        if a < NEAR {
            return (placed(&self.base, [0.0, -4.5, self.stand], 0.0), Pose::NONE, false);
        }
        if a < UP {
            // As `modgame` has it (stages 1 and 2), the target's head 0.75 m ahead.
            let mut s = placed(&self.base, [0.0, -0.75, self.stand], 0.0);
            let o = s[0];
            let shoulder = sub(s[4], o);
            let body = |w: V3| [w[1], w[0], w[2]];
            let head = [0.0, 0.75, 0.66];
            let to = norm(sub(head, body(shoulder)));
            let rest = Grip { at: add(head, [0.0, 0.0, 0.1], 1.0), fingers: norm(add(to, [0.0, 0.0, -1.0], 0.3)), palm: [0.0, 0.0, -1.0], hand: Some(HAND_OPEN) };
            let thrown = Grip { at: add(body(shoulder), norm([1.0, 0.0, 1.2]), 0.6), fingers: [0.0, 0.0, 1.0], palm: [1.0, 0.0, 0.0], hand: Some(HAND_OPEN) };
            let hand = if a < LAUNCH { (rest, ramp(age, NEAR, NEAR + 300)) } else { (thrown, 1.0 - ramp(age, LAUNCH + 250, LAUNCH + 650)) };
            moves::apply(&mut s, &Pose { hands: [Some(hand), None], ..Pose::NONE });
            return (s, Pose::NONE, false);
        }
        if a < DOWN {
            let mut s = placed(&self.base, self.gojo_air(kind), World::gojo_heading(kind) + pose.spin);
            moves::apply(&mut s, &pose);
            return (s, pose, true);
        }
        let (at, _) = self.fall(kind, DOWN as f32);
        let mut s = placed(&self.base, [at[0], at[1] - 8.0, self.stand], pose.spin);
        moves::apply(&mut s, &pose);
        (s, pose, false)
    }

    /// Everything at `age`; the game's effects drawn plainly if `effects`.
    fn shot(&self, kind: Takedown, age: f32, effects: bool) -> Shot {
        let (gojo, pose, air) = self.gojo_body(kind, age);
        let target = self.target_body(kind, age);
        let (hit, mark) = if air { (moves::striker_on(&gojo, kind), moves::mark_on(&target, kind, gojo[0], [1.0, 0.0, 0.0])) } else { ([0.0; 3], [0.0; 3]) };
        let mut shot = Shot { gojo: Some(gojo), air, target, pose, hit, mark, glows: Vec::new(), rings: Vec::new() };
        if effects {
            self.effects(kind, age, &mut shot);
        }
        shot
    }

    /// The game's effects (`modgame`, case 11), drawn plainly: a flash at each blink, the blue swelling in the palm on
    /// the target's head and bursting, the glow on the striking foot or fist, the ring where the strike lands, the
    /// ring on the ground where the target smashes.
    fn effects(&self, kind: Takedown, age: f32, shot: &mut Shot) {
        let a = age.max(0.0) as u64;
        let gojo = shot.gojo.as_ref().map_or([0.0; 3], |s| s[0]);
        for blink in [NEAR, UP, DOWN] {
            if (blink..blink + 180).contains(&a) {
                let e = (age - blink as f32) / 180.0;
                shot.glows.push(Glow { at: gojo, radius: 0.3 + 0.7 * (1.0 - e), colour: PALE, strength: 1.3 * (1.0 - e) });
            }
        }
        let head = [0.0, 0.0, self.stand + 0.66];
        if (NEAR..LAUNCH).contains(&a) {
            let k = ramp(age, NEAR + 300, LAUNCH);
            shot.glows.push(Glow { at: add(head, [0.0, 0.0, 0.22], 1.0), radius: 0.05 + 0.25 * k, colour: BLUE, strength: 1.2 + 0.6 * k });
        }
        if (LAUNCH..UP).contains(&a) {
            let e = ramp(age, LAUNCH, LAUNCH + 420);
            shot.glows.push(Glow { at: head, radius: 0.3 + 2.0 * e, colour: BLUE, strength: 1.6 * (1.0 - e) });
            shot.rings.push(Ring { at: [0.0, 0.0, 0.05], radius: 0.4 + 4.5 * e, normal: [0.0, 0.0, 1.0], colour: [0.3, 0.6, 1.0], strength: 1.2 * (1.0 - e) });
            let (t, _) = self.target_pelvis(kind, age);
            shot.glows.push(Glow { at: t, radius: 0.35, colour: BLUE, strength: 0.9 * (1.0 - ramp(age, LAUNCH + 300, UP)) });
        }
        if (UP..STRIKE).contains(&a) {
            let k = ramp(age, UP + 100, STRIKE);
            shot.glows.push(Glow { at: shot.hit, radius: 0.06 + 0.12 * k, colour: PALE, strength: 1.1 });
        }
        let (_, burst) = self.fall(kind, age);
        let chest = add(self.frozen(), [0.0, 0.0, 0.25], 1.0);
        if (STRIKE..STRIKE + 500).contains(&a) && burst.is_none() {
            let e = ramp(age, STRIKE, STRIKE + 450);
            let to = norm(sub(chest, add(self.gojo_air(kind), [0.0, 0.0, 0.6], 1.0)));
            shot.rings.push(Ring { at: chest, radius: 0.2 + 2.6 * e, normal: to, colour: [0.8, 0.92, 1.0], strength: 1.7 * (1.0 - e) });
            shot.glows.push(Glow { at: chest, radius: 0.15 + 0.5 * (1.0 - e), colour: PALE, strength: 1.5 * (1.0 - e) });
        }
        if let Some(b) = burst {
            let (p, _) = self.fall(kind, b);
            let e = ((age - b) / 500.0).clamp(0.0, 1.0);
            if e < 1.0 {
                shot.rings.push(Ring { at: [p[0], p[1], 0.1], radius: 0.5 + 10.0 * e, normal: [0.0, 0.0, 1.0], colour: [0.3, 0.6, 1.0], strength: 1.4 * (1.0 - e) });
                shot.glows.push(Glow { at: [p[0], p[1], 0.3], radius: 0.4 + 1.8 * (1.0 - e), colour: BLUE, strength: 1.6 * (1.0 - e) });
            }
        }
    }
}

/// Two poses mixed (0: `a`); the spin is left to the caller.
fn lerp_pose(a: &Pose, b: &Pose, k: f32) -> Pose {
    let both = |x: Option<(Kick, f32)>, y: Option<(Kick, f32)>| match (x, y) {
        (Some(x), Some(y)) => Some((lerp(x.0, y.0, k), lerp(x.1, y.1, k))),
        (Some(x), None) => Some((x.0, x.1 * (1.0 - k))),
        (None, Some(y)) => Some((y.0, y.1 * k)),
        (None, None) => None,
    };
    let hands = |x: Option<(Grip, f32)>, y: Option<(Grip, f32)>| match (x, y) {
        (Some(x), Some(y)) => Some((lerp(x.0, y.0, k), lerp(x.1, y.1, k))),
        (Some(x), None) => Some((x.0, x.1 * (1.0 - k))),
        (None, Some(y)) => Some((y.0, y.1 * k)),
        (None, None) => None,
    };
    Pose {
        legs: [both(a.legs[0], b.legs[0]), both(a.legs[1], b.legs[1])],
        hands: [hands(a.hands[0], b.hands[0]), hands(a.hands[1], b.hands[1])],
        lean: lerp(a.lean, b.lean, k),
        spin: a.spin,
        flip: lerp(a.flip, b.flip, k),
        shift: lerp(a.shift, b.shift, k),
        roll: lerp(a.roll, b.roll, k),
        twist: lerp(a.twist, b.twist, k),
        bend: lerp(a.bend, b.bend, k),
        head: lerp(a.head, b.head, k),
        shoulders: [lerp(a.shoulders[0], b.shoulders[0], k), lerp(a.shoulders[1], b.shoulders[1], k)],
        elbows: [a.elbows[0].or(b.elbows[0]), a.elbows[1].or(b.elbows[1])],
        baked: a.baked.or(b.baked),
        shapes: [a.shapes[0].or(b.shapes[0]), a.shapes[1].or(b.shapes[1])],
        aim: a.aim.or(b.aim),
        pivot: lerp(a.pivot, b.pivot, k),
        facing: true,
    }
}

fn kick(at: V3, toes: V3, knee: V3) -> Option<(Kick, f32)> {
    Some((Kick { at, toes: norm(toes), knee: norm(knee) }, 1.0))
}

fn hand(at: V3, fingers: V3, palm: V3) -> Option<(Grip, f32)> {
    Some((Grip { at, fingers: norm(fingers), palm: norm(palm), hand: Some(HAND_RELAXED) }, 1.0))
}

/// The target thrown up by the blue: its limbs lagging under it, the head dropped.
fn thrown_up() -> Pose {
    Pose {
        legs: [kick([0.02, 0.10, -0.94], [0.1, 0.0, -1.0], [1.0, 0.0, 0.05]), kick([-0.02, -0.10, -0.93], [0.1, 0.0, -1.0], [1.0, 0.0, 0.05])],
        hands: [hand([0.0, 0.32, -0.18], [0.0, 0.3, -1.0], [0.0, -1.0, 0.0]), hand([0.02, -0.32, -0.16], [0.0, -0.3, -1.0], [0.0, 1.0, 0.0])],
        bend: 6.0,
        head: [0.0, 32.0, 0.0],
        facing: true,
        ..Pose::NONE
    }
}

/// The target hanging limp in the air (held by its frozen position): slumped, the head lolling, the arms hanging a
/// little forward, the legs dangling, swaying slowly.
fn limp(age: f32) -> Pose {
    let sway = (age / 1000.0 * 2.1).sin();
    Pose {
        legs: [kick([0.10, 0.12, -0.88], [0.3, 0.05, -1.0], [1.0, 0.1, 0.2]), kick([0.0, -0.11, -0.84], [0.25, -0.1, -1.0], [1.0, -0.1, 0.3])],
        hands: [hand([0.12, 0.30, -0.12], [0.15, 0.25, -1.0], [0.0, -1.0, 0.0]), hand([0.16, -0.28, -0.05], [0.25, -0.2, -1.0], [0.0, 1.0, 0.0])],
        bend: 10.0 + 2.0 * sway,
        lean: 3.0 * sway,
        head: [6.0, 26.0 + 3.0 * sway, 9.0],
        facing: true,
        ..Pose::NONE
    }
}

/// How each strike throws the target's body (its frame: forward towards GOJO, its right, up): the spinning kick
/// folds it sideways round the instep (the chest pushed to its right, the arms and legs left behind on its left), the
/// heel crunches it (the back rounded, the arms flung up, the legs thrown up behind), the punch snaps the head back
/// (the back arched, the arms and legs flung forward).
fn reaction(kind: Takedown) -> Pose {
    match kind {
        Takedown::Spin => Pose {
            legs: [kick([0.05, -0.20, -0.84], [0.2, -0.3, -1.0], [1.0, -0.2, 0.2]), kick([-0.05, -0.36, -0.74], [0.1, -0.4, -1.0], [1.0, -0.3, 0.3])],
            hands: [hand([0.12, -0.10, 0.20], [0.3, -1.0, 0.2], [0.0, 0.0, -1.0]), hand([0.08, -0.62, 0.32], [0.1, -1.0, 0.3], [0.0, 0.0, -1.0])],
            lean: -38.0,
            twist: 25.0,
            bend: 12.0,
            head: [-30.0, -15.0, -25.0],
            facing: true,
            ..Pose::NONE
        },
        Takedown::Flip => Pose {
            legs: [kick([-0.30, 0.12, -0.55], [-0.2, 0.0, -1.0], [1.0, 0.0, -0.6]), kick([-0.22, -0.12, -0.62], [-0.2, 0.0, -1.0], [1.0, 0.0, -0.5])],
            hands: [hand([0.18, 0.26, 0.72], [0.2, 0.2, 1.0], [0.0, -1.0, 0.0]), hand([0.14, -0.28, 0.70], [0.2, -0.2, 1.0], [0.0, 1.0, 0.0])],
            bend: 55.0,
            head: [0.0, 40.0, 0.0],
            facing: true,
            ..Pose::NONE
        },
        Takedown::Punch => Pose {
            legs: [kick([0.34, 0.11, -0.76], [0.5, 0.0, -1.0], [1.0, 0.0, 0.3]), kick([0.24, -0.11, -0.80], [0.5, 0.0, -1.0], [1.0, 0.0, 0.3])],
            hands: [hand([0.46, 0.26, 0.16], [1.0, 0.3, 0.2], [0.0, 0.0, -1.0]), hand([0.42, -0.30, 0.10], [1.0, -0.3, 0.1], [0.0, 0.0, -1.0])],
            bend: -28.0,
            head: [0.0, -45.0, 10.0],
            facing: true,
            ..Pose::NONE
        },
    }
}

/// The technical views of a strike: side, behind, before (off to the side of the target), three-quarters.
fn views(world: &World, kind: Takedown, w: usize, h: usize) -> Vec<Camera> {
    // Narrower than high (the analysis' panels): further away, so that it is the width that holds both.
    let narrow = (h as f32 / w as f32 * 16.0 / 9.0).max(1.0);
    let (back, aside, up) = kind.air_place();
    let g = world.gojo_air(kind);
    // From GOJO's head (0.8 m over his pelvis) to the target's feet (1 m under its pelvis), with a margin.
    let mid = add(g, [aside * 0.45, back * 0.45, -up * 0.5 + 0.02], 1.0);
    let far = (up + 2.1) / 2.0 / 23f32.to_radians().tan() * 1.12 * narrow.powf(0.8);
    let from = |d: V3| add(mid, norm(d), far);
    vec![
        Camera::looking(from([1.0, 0.0, 0.08]), mid, 46.0, w, h),
        Camera::looking(from([-0.25, -1.0, 0.25]), mid, 46.0, w, h),
        Camera::looking(from([0.6, 1.0, 0.1]), mid, 46.0, w, h),
        Camera::looking(from([0.8, -0.6, 0.15]), mid, 46.0, w, h),
    ]
}

/// The cinema's camera for a strike: three-quarters, low, on GOJO's right and towards the target, pushing in for the
/// strike and drawing back after, the point looked at following the action down.
fn cinema_rig(world: &World, kind: Takedown) -> Rig {
    use Ease::*;
    let g = world.gojo_air(kind);
    let (back, aside, high) = kind.air_place();
    // Along the line from GOJO to the target (`v[1]` the share of the way back, x following it aside).
    let rel = |v: V3| add(g, [v[0] + aside * v[1] / back, v[1], v[2]], 1.0);
    let (wide, close, after) = match kind {
        Takedown::Spin => ([3.4, 0.5, -0.45], [2.75, 0.85, -0.7], [3.6, 1.3, -0.3]),
        Takedown::Flip => ([4.3, 0.4, -0.1], [3.7, 0.8, -0.35], [4.2, 1.0, -0.2]),
        Takedown::Punch => ([3.1, 0.9, -0.35], [2.55, 1.15, -0.5], [3.3, 1.5, -0.2]),
    };
    // The flip goes up over the target before the heel comes down: the camera rises with it (the top of the axe was
    // out of the frame, passe 3).
    let lift = if kind == Takedown::Flip { 0.35 } else { -0.1 };
    // V5's punch rises with its dash (its root's motion) and stays up: the head was cut at the top of the frame.
    let up = if moves::v5(kind) { 0.15 } else { 0.0 };
    Rig {
        at: vec![
            key(UP - 100, rel([0.0, back * 0.3, -0.15]), Linear),
            key(moves::game_time(2_250), rel([0.0, back * 0.38, -0.18]), InOut(1.6)),
            key(moves::game_time(2_420), rel([0.0, back * 0.45, lift + up]), InOut(1.6)),
            key(STRIKE, rel([0.0, back * 0.5, -high * 0.45 + up]), InOut(1.6)),
            // After the hit the target is gone down at 30 m/s: the camera stays on GOJO (it followed the fall and lost
            // him off the top of the frame, passe 3).
            key(STRIKE + 220, rel([0.0, back * 0.3, -0.3 + up]), InOut(1.6)),
            key(DOWN, rel([0.0, back * 0.25, -0.25 + up]), InOut(1.6)),
        ],
        eye: vec![key(UP - 100, wide, Linear), key(moves::game_time(2_250), lerp(wide, close, 0.6), InOut(1.6)), key(STRIKE, close, InOut(1.6)), key(DOWN, after, InOut(1.6))],
        fov: vec![key(UP - 100, 40.0, Linear), key(STRIKE, 37.0, InOut(1.6)), key(DOWN, 39.0, InOut(1.6))],
    }
}

/// The whole TAKE-DOWN's camera: wide on the ground, in on the hand on the head, craning up with the target, beside
/// GOJO in the air for the strike, down with the fall, wide on GOJO standing and the ground's blast.
fn sequence_rig(world: &World, kind: Takedown) -> Rig {
    use Ease::*;
    let g = world.gojo_air(kind);
    let top = world.frozen();
    let (back, aside, high) = kind.air_place();
    let g_at = |v: V3| add(g, [aside * v[1] / back, v[1], v[2]], 1.0);
    let (land, burst) = world.fall(kind, (DOWN + 1_500) as f32);
    let burst = burst.unwrap_or((DOWN + 400) as f32) as u64;
    let s = world.stand;
    let ground = [land[0], land[1] - 4.0, 1.0];
    let (beside, close) = match kind {
        Takedown::Spin => ([3.4, 0.5, -0.45], [2.8, 0.85, -0.7]),
        Takedown::Flip => ([4.3, 0.4, -0.1], [3.7, 0.8, -0.35]),
        Takedown::Punch => ([3.1, 0.9, -0.35], [2.6, 1.15, -0.5]),
    };
    Rig {
        at: vec![
            key(0, [0.0, -2.2, s + 0.1], Linear),
            key(NEAR + 250, [0.0, -0.4, s + 0.25], InOut(1.6)),
            key(LAUNCH, [0.0, -0.3, s + 0.4], InOut(1.6)),
            key(LAUNCH + 300, [0.0, 0.0, s + 8.0], InOut(1.4)),
            key(UP - 120, add(top, [0.0, -back * 0.5, -0.5], 1.0), InOut(1.6)),
            key(UP + 120, g_at([0.0, back * 0.35, -0.2]), InOut(1.6)),
            key(moves::game_time(2_420), g_at([0.0, back * 0.45, if kind == Takedown::Flip { 0.35 } else { -0.1 }]), InOut(1.6)),
            key(STRIKE, g_at([0.0, back * 0.5, -high * 0.45]), InOut(1.6)),
            // On GOJO's follow-through while the target leaves the frame downwards (craning after it lost both at
            // 30 m/s, passe 3), then a cut with his blink to the ground, wide on where it falls.
            key(STRIKE + 200, g_at([0.0, back * 0.3, -0.3]), InOut(1.6)),
            key(DOWN - 1, g_at([0.0, back * 0.25, -0.25]), InOut(1.6)).corner(),
            key(DOWN, [land[0], land[1] - 4.0, 3.0], Step).corner(),
            key(DOWN + 200, [land[0], land[1] - 4.0, 2.2], InOut(1.6)),
            key(burst + 300, ground, InOut(1.6)),
            key(burst + 900, ground, InOut(1.6)),
        ],
        eye: vec![
            key(0, [4.8, -4.3, 0.5], Linear),
            key(NEAR + 250, [3.2, -3.0, 0.1], InOut(1.6)),
            key(LAUNCH, [3.4, -3.3, -0.2], InOut(1.6)),
            key(LAUNCH + 300, [5.5, -6.0, -6.0], InOut(1.4)),
            key(UP - 120, [6.0, -6.5, -2.5], InOut(1.6)),
            key(UP + 120, beside, InOut(1.6)),
            key(STRIKE, close, InOut(1.6)),
            key(STRIKE + 200, lerp(close, beside, 0.5), InOut(1.6)),
            key(DOWN - 1, beside, InOut(1.6)).corner(),
            key(DOWN, [8.0, -8.5, 2.0], Step).corner(),
            key(DOWN + 200, [7.6, -8.0, 1.6], InOut(1.6)),
            key(burst + 300, [7.0, -7.5, 1.6], InOut(1.6)),
            key(burst + 900, [7.6, -8.2, 1.9], InOut(1.6)),
        ],
        fov: vec![key(0, 45.0, Linear), key(LAUNCH, 42.0, InOut(1.6)), key(UP + 120, 40.0, InOut(1.6)), key(STRIKE, 37.0, InOut(1.6)), key(DOWN - 1, 39.0, InOut(1.6)).corner(), key(DOWN, 46.0, Step).corner()],
    }
}

/// The player's own camera in the air (V4.1: "avec la caméra que j'ai, ils sont en bas"): the game's camera on foot
/// stays behind the player's character along the view, a little over its head, looking ahead a little down; it
/// follows the character, not our drawing, so it holds still through the strike.
fn player_camera(world: &World, kind: Takedown, w: usize, h: usize) -> Camera {
    let g = world.gojo_air(kind);
    Camera::looking(add(g, [0.0, -3.4, 0.6], 1.0), add(g, [0.0, 4.0, 0.1], 1.0), 50.0, w, h)
}

/// When the sequence ends: GOJO standing on the ground, the blast's ring gone.
fn sequence_end(world: &World, kind: Takedown) -> f32 {
    world.fall(kind, (DOWN + 1_500) as f32).1.unwrap_or((DOWN + 400) as f32) + 900.0
}

/// One frame: the panels drawn side by side (each its camera, at its place), in parallel.
#[allow(clippy::too_many_arguments)]
fn frame_of(cams: &[(Camera, usize, usize)], size: (usize, usize), look: Look, gojo: &Model, target: Option<&Model>, now: &Shot, ghosts: &[(Shot, f32)], trails: Option<(&[V3], &[V3], &[V3])>) -> Vec<u8> {
    let gojo_skin = now.gojo.as_ref().and_then(|s| gojo.skin(s));
    let target_skin = target.and_then(|t| t.skin(&now.target));
    let ghost_skins: Vec<(Vec<(V3, V3)>, f32)> = ghosts.iter().filter_map(|(m, a)| m.gojo.as_ref().and_then(|s| gojo.skin(s)).map(|k| (k, *a))).collect();
    let shadows: Vec<V3> = now.gojo.iter().map(|s| s[0]).chain([now.target[0]]).collect();
    let panels: Vec<(Panel, usize, usize)> = std::thread::scope(|scope| {
        let jobs: Vec<_> = cams
            .iter()
            .map(|(cam, x, y)| {
                let (gojo_skin, target_skin, ghost_skins, shadows) = (&gojo_skin, &target_skin, &ghost_skins, &shadows);
                scope.spawn(move || {
                    let mut panel = Panel::new(cam, look, shadows);
                    if let (Some(t), Some(sk)) = (target, target_skin) {
                        panel.draw(cam, t, sk, [0.85, 0.85, 0.9]);
                    }
                    for (sk, alpha) in ghost_skins {
                        panel.ghost(cam, gojo, sk, [0.55, 0.75, 1.4], *alpha);
                    }
                    if let Some(sk) = gojo_skin {
                        panel.draw(cam, gojo, sk, [1.0, 1.0, 1.0]);
                    }
                    for r in &now.rings {
                        panel.ring(cam, r);
                    }
                    for g in &now.glows {
                        panel.glow(cam, g);
                    }
                    if let Some((strike, pelvis, keys)) = trails {
                        panel.path(cam, pelvis, [0.2, 1.2, 0.3]);
                        panel.path(cam, strike, [1.5, 0.6, 0.1]);
                        for k in keys {
                            panel.mark(cam, *k, [1.6, 1.6, 0.2], 3);
                        }
                    }
                    (panel, *x, *y)
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    let mut frame = vec![0u8; size.0 * size.1 * 3];
    for (panel, x, y) in &panels {
        panel.blit(&mut frame, size.0, *x, *y);
    }
    frame
}

/// The folder ffmpeg runs in, so that `drawtext` finds its font by a plain name (a path with a drive's colon breaks
/// the filter).
const FONTS: &str = r"C:\Windows\Fonts";

/// ffmpeg reading raw frames at `fps` into `path`, stamping each frame with the animation's time (`from` ms, `step`
/// ms a frame) if `stamp`.
fn encoder(path: &str, fps: u32, stamp: Option<(f32, f32)>) -> std::process::Child {
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.current_dir(FONTS).args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{W}x{H}"), "-r", &fps.to_string(), "-i", "-"]);
    if let Some((from, step)) = stamp {
        cmd.args(["-vf", &format!("drawtext=fontfile=arial.ttf:text='%{{eif\\:{from:.2}+n*{step:.4}\\:d}} ms':x=12:y=h-34:fontsize=22:fontcolor=white@0.85:box=1:boxcolor=black@0.4:boxborderw=5")]);
    }
    cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "17", path]).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg")
}

/// A picture `w` by `h` into `path` (PNG), with `labels` (x, y, text: no quote, colon or backslash) written on it.
fn write_png(path: &str, w: usize, h: usize, rgb: &[u8], labels: &[(usize, usize, String)]) {
    let filter: Vec<String> = labels.iter().map(|(x, y, t)| format!("drawtext=fontfile=arial.ttf:text='{t}':x={x}:y={y}:fontsize=24:fontcolor=white:box=1:boxcolor=black@0.5:boxborderw=6")).collect();
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.current_dir(FONTS).args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-i", "-"]);
    if !filter.is_empty() {
        cmd.args(["-vf", &filter.join(",")]);
    }
    let mut child = cmd.args(["-frames:v", "1", path]).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), rgb).unwrap();
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success(), "ffmpeg failed for {path}");
}

/// The first and last moments of a strike's views: a little before the blink up, a little after the blink down.
const FROM: f32 = (UP - 100) as f32;
const TO: f32 = (DOWN + 250) as f32;

fn csv_line(n: u32, age: f32, m: &Shot, last: Option<&Skeleton>, surface: Option<f32>) -> String {
    let Some(s) = m.gojo.as_ref().filter(|_| m.air) else { return format!("{n},{age:.1}{}\n", ",".repeat(21)) };
    let ang = |a: usize, j: usize, b: usize| moves::angle_at(s, a, j, b);
    let gap = sub(m.hit, m.mark);
    let fastest = last.map_or(0.0, |l| (0..24).filter(|&i| s[i][0].is_finite() && l[i][0].is_finite()).map(|i| length(sub(s[i], l[i]))).fold(0.0f32, f32::max));
    let p = &m.pose;
    let o = s[0];
    format!(
        "{n},{age:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{}\n",
        ang(4, 5, 6),
        ang(7, 8, 9),
        ang(10, 11, 12),
        ang(14, 15, 16),
        p.spin,
        p.twist,
        p.bend,
        p.lean,
        p.flip,
        p.head[0],
        p.head[1],
        length(gap),
        m.hit[0] - o[0],
        m.hit[1] - o[1],
        m.hit[2] - o[2],
        o[0],
        o[1],
        o[2],
        s[3][2] - o[2],
        fastest,
        surface.map_or(String::new(), |g| format!("{g:.3}")),
    )
}

const CSV_HEADER: &str = "frame,age_ms,elbow_r,elbow_l,knee_r,knee_l,spin,twist,bend,lean,flip,head_yaw,head_pitch,gap_m,hit_x,hit_y,hit_z,pelvis_x,pelvis_y,pelvis_z,head_over_pelvis,fastest_joint_m,surface_gap_m\n";

/// What a video shows and how: from when to when, how many ms of the animation a frame, at how many frames a
/// second, its light, onion skin and paths, the game's effects, the red mark on the strike, the time stamped.
struct Take {
    from: f32,
    to: f32,
    step: f32,
    fps: u32,
    look: Look,
    analyse: bool,
    effects: bool,
    marks: bool,
    stamp: bool,
}

/// The skins' signed gap from the striking part to the target at `shot` (None without a target or out of reach).
fn contact(gojo: &Model, target: &Model, striking: &[usize], shot: &Shot) -> Option<f32> {
    let g = gojo.skin(shot.gojo.as_ref()?)?;
    let t = target.skin(&shot.target)?;
    let pts: Vec<V3> = striking.iter().map(|&i| g[i].0).collect();
    surface_gap(&pts, &t, &target.vmdl.indices).map(|(d, _)| d)
}

/// A video of `kind` (`take`), through the cameras `cams` gives for each moment, into `path`; its CSV into `csv`.
#[allow(clippy::too_many_arguments)]
fn video(world: &World, kind: Takedown, gojo: &Model, target: Option<&Model>, cams: &dyn Fn(f32) -> Vec<(Camera, usize, usize)>, take: &Take, path: &str, csv: Option<&str>) {
    let mut ffmpeg = encoder(path, take.fps, take.stamp.then_some((take.from, take.step)));
    let mut stdin = ffmpeg.stdin.take().unwrap();
    let mut lines = String::from(CSV_HEADER);
    let mut last: Option<Skeleton> = None;
    let striking = gojo.striking_vertices(kind);
    let mut age = take.from;
    let mut n = 0u32;
    // The paths (every 8 ms from the blink up) and the key poses' places, for the analysis.
    let (mut strike_path, mut pelvis_path, mut keys) = (Vec::new(), Vec::new(), Vec::new());
    let mut traced = UP as f32;
    while age <= take.to {
        let now = world.shot(kind, age, take.effects);
        let ghosts: Vec<(Shot, f32)> = if take.analyse { [(1.0, 0.32), (2.0, 0.22), (3.0, 0.14)].iter().map(|&(k, a)| (world.shot(kind, age - k * 33.3, false), a)).collect() } else { Vec::new() };
        if take.analyse {
            while traced <= age.min((DOWN - 1) as f32) {
                let m = world.shot(kind, traced, false);
                if m.air {
                    strike_path.push(m.hit);
                    pelvis_path.push(m.gojo.unwrap()[0]);
                    if moves::key_poses(kind).iter().any(|(_, t)| (*t as f32 - traced).abs() < 4.0) {
                        keys.push(m.hit);
                    }
                }
                traced += 8.0;
            }
        }
        let cameras = cams(age);
        let trails = take.analyse.then_some((strike_path.as_slice(), pelvis_path.as_slice(), keys.as_slice()));
        let mut frame = frame_of(&cameras, (W, H), take.look, gojo, target, &now, &ghosts, trails);
        // The strike's point in red while it lands (100 ms either side), on the technical views.
        if take.marks && now.air && (age - STRIKE as f32).abs() <= 100.0 {
            for (cam, x, y) in &cameras {
                if let Some((px, py, _)) = cam.project(now.hit) {
                    for dy in -3i32..=3 {
                        for dx in -3i32..=3 {
                            let (qx, qy) = (px as i32 + dx, py as i32 + dy);
                            if qx >= 0 && qy >= 0 && (qx as usize) < cam.w && (qy as usize) < cam.h {
                                let o = ((y + qy as usize) * W + x + qx as usize) * 3;
                                frame[o..o + 3].copy_from_slice(&[255, 40, 40]);
                            }
                        }
                    }
                }
            }
        }
        std::io::Write::write_all(&mut stdin, &frame).unwrap();
        if csv.is_some() {
            let surface = target.filter(|_| now.air && (age - STRIKE as f32).abs() <= 100.0).and_then(|t| contact(gojo, t, &striking, &now));
            lines.push_str(&csv_line(n, age, &now, last.as_ref(), surface));
        }
        last = now.gojo.filter(|_| now.air);
        age += take.step;
        n += 1;
    }
    drop(stdin);
    assert!(ffmpeg.wait().unwrap().success(), "ffmpeg failed for {path}");
    if let Some(csv) = csv {
        std::fs::write(csv, lines).unwrap();
    }
}

/// The key poses of `kind` side by side (five a row), GOJO alone and big in each, from four angles: three-quarters
/// before him, his right side, his front (from the target), the player's camera (behind him, a little above).
fn pose_sheets(world: &World, kind: Takedown, gojo: &Model, out: &str) {
    let poses = moves::key_poses(kind);
    let (cw, ch, cols) = (512usize, 640usize, 5usize);
    let rows = poses.len().div_ceil(cols);
    let (sw, sh) = (cw * cols, ch * rows);
    for (angle, dir) in [("trois-quarts", [0.8, 0.6, 0.18]), ("profil", [1.0, 0.0, 0.06]), ("face", [0.12, 1.0, 0.1]), ("camera-joueur", [-0.2, -1.0, 0.35])] {
        let cells: Vec<(Panel, usize, usize)> = std::thread::scope(|scope| {
            let jobs: Vec<_> = poses
                .iter()
                .enumerate()
                .map(|(i, (_, age))| {
                    scope.spawn(move || {
                        let shot = world.shot(kind, *age as f32, false);
                        let s = shot.gojo.unwrap();
                        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
                        for j in s.iter().take(24).filter(|j| j[0].is_finite()) {
                            for c in 0..3 {
                                lo[c] = lo[c].min(j[c]);
                                hi[c] = hi[c].max(j[c]);
                            }
                        }
                        let centre = std::array::from_fn(|c| (lo[c] + hi[c]) / 2.0);
                        let cam = Camera::looking(add(centre, norm(dir), 3.7), centre, 38.0, cw, ch);
                        let mut panel = Panel::new(&cam, Look::Studio, &[]);
                        if let Some(sk) = gojo.skin(&s) {
                            panel.draw(&cam, gojo, &sk, [1.0, 1.0, 1.0]);
                        }
                        (panel, (i % cols) * cw, (i / cols) * ch)
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        let mut sheet = vec![0u8; sw * sh * 3];
        for (panel, x, y) in &cells {
            panel.blit(&mut sheet, sw, *x, *y);
        }
        // A thin line between the cells.
        for y in 0..sh {
            for x in 0..sw {
                if x % cw == 0 || y % ch == 0 {
                    let o = (y * sw + x) * 3;
                    sheet[o..o + 3].copy_from_slice(&[70, 80, 100]);
                }
            }
        }
        let labels: Vec<(usize, usize, String)> = poses.iter().enumerate().map(|(i, (name, age))| ((i % cols) * cw + 12, (i / cols) * ch + 12, format!("{} - {} - {} ms", i + 1, name, age))).collect();
        write_png(&format!("{out}/poses-{}-{angle}.png", kind.name()), sw, sh, &sheet, &labels);
    }
}

/// The skins' gaps around the strike (every 5 ms from 120 before to 120 after: V7.1, the player wanted the frames
/// before and after the hit, V7's foot was in the target 60 ms early): the striking part's, and the rest of GOJO's
/// body's (every sixth vertex), signed (negative: inside the target); then when the skins first meet and how deep
/// either goes before the strike.
fn contact_report(world: &World, kind: Takedown, gojo: &Model, target: &Model, out: &str) {
    let striking = gojo.striking_vertices(kind);
    let rest: Vec<usize> = (0..gojo.vmdl.vertices.len() / VERTEX_BYTES).filter(|i| i % 6 == 0 && !striking.contains(i)).collect();
    let mut text = format!(
        "{} : écart signé entre peaux (m, négatif = dans la cible), partie qui frappe ({} sommets) et reste du corps de GOJO ({} sommets sur six)\nage_ms  frappe  corps   instep-marque  point le plus enfoncé (cible, depuis son bassin : x y z)\n",
        kind.name(),
        striking.len(),
        rest.len()
    );
    let mut best = (f32::INFINITY, 0.0f32);
    let (mut first, mut deepest_before) = (None::<f32>, (0.0f32, 0.0f32));
    for k in -24i32..=24 {
        let age = STRIKE as f32 + k as f32 * 5.0;
        let shot = world.shot(kind, age, false);
        let (Some(g), Some(t)) = (shot.gojo.as_ref().and_then(|s| gojo.skin(s)), target.skin(&shot.target)) else { continue };
        let pick = |ids: &[usize]| -> Vec<V3> { ids.iter().map(|&i| g[i].0).collect() };
        let hit_at = surface_gap(&pick(&striking), &t, &target.vmdl.indices);
        let hit = hit_at.map(|(d, _)| d);
        let body = surface_gap(&pick(&rest), &t, &target.vmdl.indices).map(|(d, _)| d);
        if let Some(d) = hit {
            if d.abs() < best.0.abs() {
                best = (d, age);
            }
        }
        let low = hit.into_iter().chain(body).fold(f32::INFINITY, f32::min);
        if low < 0.0 && first.is_none() {
            first = Some(age);
        }
        if age < STRIKE as f32 - 2.0 && low < deepest_before.0 {
            deepest_before = (low, age);
        }
        let f = |v: Option<f32>| v.map_or("  -   ".to_string(), |d| format!("{d:+.3}"));
        let deep = hit_at.filter(|(d, _)| *d < 0.0).map_or(String::new(), |(_, q)| {
            let o = sub(q, shot.target[0]);
            format!("  {:+.2} {:+.2} {:+.2}", o[0], o[1], o[2])
        });
        let gap = if shot.air { format!("{:.3}", length(sub(shot.hit, shot.mark))) } else { "  -  ".into() };
        text.push_str(&format!("{age:6.0}  {}  {}   {gap}{deep}\n", f(hit), f(body)));
    }
    text.push_str(&format!("au plus près : {:+.3} m à {:.0} ms (frappe à {STRIKE} ms)\n", best.0, best.1));
    match first {
        Some(a) => text.push_str(&format!("premier contact des peaux : {a:.0} ms ({:+.0} ms de la frappe)\n", a - STRIKE as f32)),
        None => text.push_str("premier contact des peaux : aucun dans la fenêtre\n"),
    }
    text.push_str(&format!("le plus enfoncé avant la frappe : {:+.3} m à {:.0} ms\n", deepest_before.0, deepest_before.1));
    println!("{text}");
    std::fs::write(format!("{out}/contact-{}.txt", kind.name()), text).unwrap();
}

/// V7.1 (05/12): GOJO's drawn skeleton (the engine's: the game's lengths, every correction on) at 60 frames a second
/// from FROM to TO, for `scripts/anim-qa.py` (speeds, angular speeds, accelerations of the four versions on the same
/// footing): game ms, then the 64 joints' x y z (m, the preview's world), empty out of the air.
fn joints_dump(world: &World, kind: Takedown, path: &str) {
    let mut text = String::from("age_ms");
    for (name, _) in JOINTS.iter() {
        text.push_str(&format!(",{name}.x,{name}.y,{name}.z"));
    }
    text.push('\n');
    let mut age = FROM;
    while age <= TO {
        let shot = world.shot(kind, age, false);
        text.push_str(&format!("{age:.2}"));
        match shot.gojo.as_ref().filter(|_| shot.air) {
            Some(s) => s.iter().for_each(|j| text.push_str(&format!(",{:.5},{:.5},{:.5}", j[0], j[1], j[2]))),
            None => text.push_str(&",".repeat(3 * JOINTS.len())),
        }
        text.push('\n');
        age += 1000.0 / 60.0;
    }
    std::fs::write(path, text).unwrap();
}

#[test]
#[ignore = "makes the TAKE-DOWN videos: needs LARP_PREVIEW_OUT, LARP_MOD_MODEL, LARP_PREVIEW_SKELETON and ffmpeg"]
fn takedown_videos() {
    let out = std::env::var("LARP_PREVIEW_OUT").expect("LARP_PREVIEW_OUT");
    let gojo = Model::load(&std::env::var("LARP_MOD_MODEL").expect("LARP_MOD_MODEL"));
    let target = std::env::var("LARP_PREVIEW_TARGET").ok().map(|p| Model::load(&p));
    let world = World::new(read_skeleton(&std::env::var("LARP_PREVIEW_SKELETON").expect("LARP_PREVIEW_SKELETON")));
    let only = std::env::var("LARP_PREVIEW_ONLY").ok().and_then(|s| Takedown::parse(&s));
    let kinds = std::env::var("LARP_PREVIEW_KINDS").unwrap_or_else(|_| "tech,cinema,analyse,sequence,joueur,poses,contact".into());
    // V5 (05/12): LARP_PREVIEW_STYLE=a|b|c draws the strikes made in Blender (moves::Style) in place of V4's.
    let style = std::env::var("LARP_PREVIEW_STYLE").ok().and_then(|s| moves::Style::parse(&s)).unwrap_or(moves::Style::V42);
    for kind in Takedown::ALL {
        moves::set_style(kind, style);
    }
    std::fs::create_dir_all(&out).unwrap();
    let t = target.as_ref();
    let take = |from: f32, to: f32, step: f32, fps: u32, look: Look| Take { from, to, step, fps, look, analyse: false, effects: false, marks: false, stamp: true };
    for kind in Takedown::ALL.into_iter().filter(|k| only.is_none_or(|o| o == *k)) {
        let name = kind.name();
        let (pw, ph) = (W / 2, H / 2);
        let tech = |_: f32| -> Vec<(Camera, usize, usize)> { views(&world, kind, pw, ph).into_iter().zip([(0, 0), (pw, 0), (0, ph), (pw, ph)]).map(|(c, (x, y))| (c, x, y)).collect() };
        if kinds.contains("tech") {
            for (suffix, step, fps) in [("", 1000.0 / 30.0, 30), ("-ralenti", 1000.0 / 120.0, 30), ("-60fps", 1000.0 / 60.0, 60)] {
                let tk = Take { marks: true, ..take(FROM, TO, step, fps, Look::Plain) };
                video(&world, kind, &gojo, t, &tech, &tk, &format!("{out}/{name}{suffix}.mp4"), Some(&format!("{out}/{name}{suffix}.csv")));
            }
        }
        if kinds.contains("cinema") {
            let rig = cinema_rig(&world, kind);
            let cine = |age: f32| vec![(rig.camera(age, W, H), 0, 0)];
            for (suffix, step, fps) in [("", 1000.0 / 30.0, 30), ("-60fps", 1000.0 / 60.0, 60), ("-ralenti", 1000.0 / 120.0, 30)] {
                // Up to the blink down (GOJO gone from the air after it).
                let tk = Take { stamp: false, ..take(FROM, (DOWN - 5) as f32, step, fps, Look::Studio) };
                video(&world, kind, &gojo, t, &cine, &tk, &format!("{out}/{name}-cinema{suffix}.mp4"), None);
            }
        }
        if kinds.contains("analyse") {
            let two = |_: f32| -> Vec<(Camera, usize, usize)> { views(&world, kind, W / 2, H).into_iter().take(2).zip([(0, 0), (W / 2, 0)]).map(|(c, (x, y))| (c, x, y)).collect() };
            let tk = Take { analyse: true, ..take(FROM, TO, 1000.0 / 120.0, 30, Look::Plain) };
            video(&world, kind, &gojo, t, &two, &tk, &format!("{out}/{name}-analyse.mp4"), None);
        }
        if kinds.contains("sequence") {
            let rig = sequence_rig(&world, kind);
            let cam = |age: f32| vec![(rig.camera(age, W, H), 0, 0)];
            let (from, to) = (0.0, sequence_end(&world, kind));
            for (suffix, step, fps) in [("", 1000.0 / 30.0, 30), ("-60fps", 1000.0 / 60.0, 60), ("-ralenti", 1000.0 / 120.0, 30)] {
                let tk = Take { effects: true, ..take(from, to, step, fps, Look::Outdoor) };
                video(&world, kind, &gojo, t, &cam, &tk, &format!("{out}/{name}-sequence{suffix}.mp4"), None);
            }
        }
        if kinds.contains("joueur") {
            let cam = player_camera(&world, kind, W, H);
            let seen = |_: f32| vec![(cam.clone(), 0, 0)];
            // V7.1 (05/12): also without the effects ("-brut"), the player: "fournis toujours une version sans effets
            // pour que je puisse juger la véritable qualité de l'animation".
            for (fx, tag) in [(true, ""), (false, "-brut")] {
                for (suffix, step, fps) in [("", 1000.0 / 30.0, 30), ("-ralenti", 1000.0 / 120.0, 30)] {
                    let tk = Take { effects: fx, ..take(FROM, (DOWN - 5) as f32, step, fps, Look::Outdoor) };
                    video(&world, kind, &gojo, t, &seen, &tk, &format!("{out}/{name}-joueur{tag}{suffix}.mp4"), None);
                }
            }
        }
        if kinds.contains("poses") {
            pose_sheets(&world, kind, &gojo, &out);
        }
        if let (true, Some(target)) = (kinds.contains("contact"), t) {
            contact_report(&world, kind, &gojo, target, &out);
        }
        if kinds.contains("joints") {
            joints_dump(&world, kind, &format!("{out}/{name}-joints.csv"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closest_point_on_a_triangle() {
        let (a, b, c) = ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        // Over the face, past a corner, past an edge.
        assert!(length(sub(closest_on_triangle([0.2, 0.2, 1.0], a, b, c), [0.2, 0.2, 0.0])) < 1e-6);
        assert_eq!(closest_on_triangle([2.0, -1.0, 0.0], a, b, c), b);
        let q = closest_on_triangle([0.5, -1.0, 0.3], a, b, c);
        assert!(length(sub(q, [0.5, 0.0, 0.0])) < 1e-6, "{q:?}");
    }

    #[test]
    fn the_gap_is_negative_inside() {
        // A closed tetrahedron: a point inside is at a negative gap from it, one outside at a positive gap.
        let v = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let skin: Vec<(V3, V3)> = v.iter().map(|p| (*p, [0.0, 0.0, 1.0])).collect();
        let faces = [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3];
        let (inner, _) = surface_gap(&[[0.1, 0.1, 0.12]], &skin, &faces).unwrap();
        let (outer, _) = surface_gap(&[[0.2, 0.2, -0.1]], &skin, &faces).unwrap();
        assert!((inner + 0.1).abs() < 1e-5 && (outer - 0.1).abs() < 1e-5, "{inner} {outer}");
    }

    #[test]
    fn the_target_falls_as_the_game_throws_it() {
        let world = World::new(darner_skeleton());
        // Frozen about 24 m up at the blink into the air (the game's journal: mostly 16 to 28 m).
        let top = world.frozen()[2] - world.stand;
        assert!((20.0..28.0).contains(&top), "{top}");
        // Thrown the punch's way (back along the view), then straight down, smashing within a second.
        let (p, burst) = world.fall(Takedown::Punch, (DOWN + 1_500) as f32);
        let burst = burst.expect("it lands");
        assert!(p[1] > 0.5 && p[0].abs() < 1e-3 && burst < (STRIKE + 1_000) as f32, "{p:?} {burst}");
        let (p, _) = world.fall(Takedown::Spin, burst);
        assert!(p[0] < -0.4, "the spinning kick sweeps it to the player's left: {p:?}");
    }

    /// A standing skeleton (the tests' one in `moves`, pelvis 1 m up).
    fn darner_skeleton() -> Skeleton {
        let mut s = [[f32::NAN; 3]; JOINTS.len()];
        s[0] = [0.0, 0.0, 1.0];
        s[13] = [0.14, 0.08, 0.0];
        s
    }
}

/// LOCAL (06/12, the player: "trouve des solutions pour avoir les doigts et bras bien pliables et contrôlables, par
/// exemple dans le domain expansion quand gojo croise l'index et le majeur"): every hand sign of
/// `larp_modmenu::scene` on each model, close up, as the game draws it (the skeleton's fingers moved down a bone,
/// the sign shaped on both hands, the fingers rebuilt with the model's lengths), into `hand-signs-<model>.png` in
/// `LARP_PREVIEW_OUT`: a row a sign; the right hand from its back, from before the body (its palm faces the thigh) and from its thumb's side, then from its back
/// as drawn before 06/12 (the skeleton's finger lengths); the left hand from its back.
///
/// ```text
/// LARP_PREVIEW_OUT=<folder> LARP_PREVIEW_SKELETON=<gojo-debout.txt> LARP_PREVIEW_MODELS=<a.vmdl>;<b.vmdl>
/// cargo test --profile fast -p larp-gpu --lib preview::hand_signs -- --ignored --nocapture
/// ```
#[test]
#[ignore = "draws the hand signs: needs LARP_PREVIEW_OUT, LARP_PREVIEW_SKELETON, LARP_PREVIEW_MODELS and ffmpeg"]
fn hand_signs() {
    use larp_modmenu::scene::{HAND_CLASP, HAND_CLAW, HAND_CROSS, HAND_FIST, HAND_GUN, HAND_OPEN, HAND_POINT, HAND_RELAXED, hand_frame, shape};
    let out = std::env::var("LARP_PREVIEW_OUT").expect("LARP_PREVIEW_OUT");
    let base = read_skeleton(&std::env::var("LARP_PREVIEW_SKELETON").expect("LARP_PREVIEW_SKELETON"));
    std::fs::create_dir_all(&out).unwrap();
    let signs = [
        ("repos", HAND_RELAXED),
        ("ouverte", HAND_OPEN),
        ("poing", HAND_FIST),
        ("index ROUGE", HAND_POINT),
        ("croises DOMAINE", HAND_CROSS),
        ("pistolet", HAND_GUN),
        ("griffe", HAND_CLAW),
        ("mains jointes VIOLET", HAND_CLASP),
    ];
    let (cw, ch, cols) = (360usize, 360usize, 5usize);
    for path in std::env::var("LARP_PREVIEW_MODELS").expect("LARP_PREVIEW_MODELS").split(';').filter(|p| !p.trim().is_empty()) {
        let model = Model::load(path.trim());
        let stem = std::path::Path::new(path.trim()).file_stem().unwrap().to_string_lossy().into_owned();
        let cells: Vec<(Panel, usize, usize)> = std::thread::scope(|scope| {
            let jobs: Vec<_> = signs
                .iter()
                .enumerate()
                .flat_map(|(row, (_, sign))| (0..cols).map(move |col| (row, col, sign)))
                .map(|(row, col, sign)| {
                    let model = &model;
                    scope.spawn(move || {
                        let mut s = base;
                        shape(&mut s, true, sign, 1.0);
                        shape(&mut s, false, sign, 1.0);
                        let right = col != 4;
                        let (o, [_, y, z]) = hand_frame(&s, right).expect("a hand frame");
                        // The hand's middle: its joint and its fingers' joints together.
                        let joints: Vec<V3> = (0..5).flat_map(|f| (0..3).map(move |k| larp_modmenu::scene::finger_joint(right, f, k))).map(|j| s[j]).chain([o]).collect();
                        let centre: V3 = std::array::from_fn(|c| joints.iter().map(|j| j[c]).sum::<f32>() / joints.len() as f32);
                        // z is the back of the right hand, the palm of the left.
                        let back = if right { z } else { scale(z, -1.0) };
                        // The palm faces the thigh: seen from before the body instead.
                        let front = moves::facing_frame(&s).map_or([0.0, 1.0, 0.0], |(_, [f, _, _])| f);
                        let dir = match col {
                            1 => add(front, [0.0, 0.0, 0.2], 1.0),
                            2 => y,
                            _ => back,
                        };
                        let cam = Camera::looking(add(centre, norm(dir), 0.42), centre, 34.0, cw, ch);
                        let mut panel = Panel::new(&cam, Look::Studio, &[]);
                        if let Some(sk) = model.skin_fingers(&s, col != 3) {
                            panel.draw(&cam, model, &sk, [1.0, 1.0, 1.0]);
                        }
                        (panel, col * cw, row * ch)
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        let (sw, sh) = (cw * cols, ch * signs.len());
        let mut sheet = vec![0u8; sw * sh * 3];
        for (panel, x, y) in &cells {
            panel.blit(&mut sheet, sw, *x, *y);
        }
        for y in 0..sh {
            for x in 0..sw {
                if x % cw == 0 || y % ch == 0 {
                    let o = (y * sw + x) * 3;
                    sheet[o..o + 3].copy_from_slice(&[70, 80, 100]);
                }
            }
        }
        let heads = ["droite dos", "droite devant", "droite cote pouce", "droite dos AVANT", "gauche dos"];
        let mut labels: Vec<(usize, usize, String)> = signs.iter().enumerate().map(|(i, (name, _))| (8, i * ch + 8, name.to_string())).collect();
        labels.extend(heads.iter().enumerate().map(|(c, h)| (c * cw + 8, ch - 36, h.to_string())));
        write_png(&format!("{out}/hand-signs-{stem}.png"), sw, sh, &sheet, &labels);
    }
}


// ---------------------------------------------------------------------------------------------------------------------
// LOCAL (VICE SOULS, 12/12/2026): a converted clip (.vanm, version 1 or 2) played on a real model, off the game.
//
// cargo test --release -p larp-gpu --lib preview::clip_videos -- --ignored --nocapture
//   LARP_PREVIEW_OUT=<folder>  LARP_MOD_MODEL=<model.vmdl, with its SKEL block for the rotation path>
//   LARP_PREVIEW_CLIP=<clip.vanm>  [LARP_PREVIEW_LABEL=<name>]  [LARP_PREVIEW_PATHS=rotations,positions]
//   [LARP_PREVIEW_SOURCE=<folder of the Blender renders of the source skeleton: <stem>_<view>.mp4>]
//   [LARP_PREVIEW_SLOW=4]
//
// Writes, per path: <label>-<path>.mp4 (front, right side and three-quarter views in a studio, the hit volumes as red
// rings while a window is open, the frame counter, the time and the events' timeline), -squelette.mp4 (the same on a
// plain background, the skeleton drawn over the model), -ralenti.mp4 (slowed), -<view>.mp4 (one view, 640x720, to
// stand beside the Blender render of the source: -<view>-source-vs-modele.mp4 when LARP_PREVIEW_SOURCE is given),
// <label>_sheet.png (eight moments, three-quarter view) and <label>-chemins.csv (the gap between the two render paths
// on every vertex, per frame) when the model has a SKEL block and the clip its rotations.

type BonePose = larp_modmenu::skel::Pose;

/// The clip's pose on the model's own skeleton: the clip's local rotations and translations found by bone name
/// (another model's skeleton of the same names plays with this model's bone lengths), the model's rest for a bone
/// the clip has not.
fn pose_on(model: &larp_modmenu::skel::Skeleton, clip: &larp_modmenu::skel::Skeleton, pose: &BonePose) -> BonePose {
    let mut out = model.rest();
    for (i, b) in model.bones.iter().enumerate() {
        if let Some(j) = clip.index(&b.name) {
            if let Some(q) = pose.rotations.get(j) {
                out.rotations[i] = *q;
            }
            if let Some(t) = pose.translations.get(j).copied().flatten() {
                out.translations[i] = Some(t);
            }
        }
    }
    out
}

/// What one frame of a clip preview shows.
struct ClipFrame {
    skin: Vec<(V3, V3)>,
    /// The bones' world positions (parent, child) for the overlay.
    bones: Vec<(V3, V3)>,
    joints: Vec<V3>,
    /// Open hit volumes: centre, radius.
    hits: Vec<(V3, f32)>,
    pelvis: V3,
}

/// ffmpeg reading raw `w` x `h` frames at `fps` into `path`, each stamped with its frame number (`from_frame` +
/// n * `step_frames`, of `total`) and its time (`from_ms`, `step_ms`).
fn clip_encoder(path: &str, w: usize, h: usize, fps: u32, from_frame: f32, step_frames: f32, total: usize, from_ms: f32, step_ms: f32) -> std::process::Child {
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.current_dir(FONTS).args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-"]);
    let frame = format!("drawtext=fontfile=arial.ttf:text='image %{{eif\\:floor({from_frame:.3}+n*{step_frames:.5})\\:d}} / {total}':x=12:y=12:fontsize=22:fontcolor=white@0.9:box=1:boxcolor=black@0.45:boxborderw=5");
    let time = format!("drawtext=fontfile=arial.ttf:text='%{{eif\\:{from_ms:.2}+n*{step_ms:.4}\\:d}} ms':x=12:y=44:fontsize=22:fontcolor=white@0.9:box=1:boxcolor=black@0.45:boxborderw=5");
    cmd.args(["-vf", &format!("{frame},{time}")]);
    cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "17", path]).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg")
}

/// The events' timeline along the bottom of `frame`: the clip from left to right, hit windows in red, other events
/// as yellow ticks, the moment `at` (0..1) as a white marker.
fn timeline(frame: &mut [u8], w: usize, h: usize, windows: &[(f32, f32)], ticks: &[f32], at: f32) {
    let (x0, x1, y0, y1) = (40usize, w - 40, h - 26, h - 14);
    let put = |frame: &mut [u8], x: usize, y: usize, c: [u8; 3]| {
        if x < w && y < h {
            frame[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&c);
        }
    };
    for y in y0..y1 {
        for x in x0..x1 {
            put(frame, x, y, [60, 60, 60]);
        }
    }
    let px = |k: f32| x0 + ((x1 - x0) as f32 * k.clamp(0.0, 1.0)) as usize;
    for &(a, b) in windows {
        for x in px(a)..=px(b) {
            for y in y0 + 2..y1 - 2 {
                put(frame, x, y, [230, 50, 50]);
            }
        }
    }
    for &t in ticks {
        for y in y0 - 3..y1 + 3 {
            put(frame, px(t), y, [250, 220, 60]);
        }
    }
    for y in y0 - 5..y1 + 5 {
        for dx in 0..3 {
            put(frame, px(at) + dx, y, [255, 255, 255]);
        }
    }
}

/// The three cameras of a clip preview on a body whose ground is `ground` (z) and pelvis about `centre`: its front
/// (the body faces +y), its right side (+x), three-quarters before its right.
fn clip_views(centre: V3, w: usize, h: usize) -> [(Camera, &'static str); 3] {
    let at = [centre[0], centre[1], centre[2]];
    let d = 2.9;
    [
        (Camera::looking([at[0], at[1] + d, at[2] + 0.1], at, 42.0, w, h), "front"),
        (Camera::looking([at[0] + d, at[1], at[2] + 0.1], at, 42.0, w, h), "side"),
        (Camera::looking([at[0] + d * 0.72, at[1] + d * 0.72, at[2] + 0.55], at, 42.0, w, h), "quarter"),
    ]
}

/// One panel of a clip preview.
fn clip_panel(cam: &Camera, look: Look, model: &Model, f: &ClipFrame, overlay: bool) -> Panel {
    let mut panel = Panel::new(cam, look, &[f.pelvis]);
    panel.draw(cam, model, &f.skin, [1.0, 1.0, 1.0]);
    for &(at, r) in &f.hits {
        let n = norm(sub(cam.eye, at));
        panel.ring(cam, &Ring { at, radius: r, normal: n, colour: [1.6, 0.25, 0.2], strength: 1.2 });
        panel.mark(cam, at, [1.8, 0.3, 0.2], 3);
    }
    if overlay {
        for (a, b) in &f.bones {
            panel.path(cam, &[*a, *b], [0.2, 1.4, 0.3]);
        }
        for j in &f.joints {
            panel.mark(cam, *j, [1.6, 1.6, 0.2], 2);
        }
    }
    panel
}

#[test]
#[ignore = "plays a clip on a model into videos: needs LARP_PREVIEW_OUT, LARP_MOD_MODEL, LARP_PREVIEW_CLIP and ffmpeg"]
fn clip_videos() {
    use larp_modmenu::clips::Clip;
    let out = std::env::var("LARP_PREVIEW_OUT").expect("LARP_PREVIEW_OUT");
    let model = Model::load(&std::env::var("LARP_MOD_MODEL").expect("LARP_MOD_MODEL"));
    let clip_path = std::env::var("LARP_PREVIEW_CLIP").expect("LARP_PREVIEW_CLIP");
    let clip = Clip::parse(&std::fs::read(&clip_path).expect("the clip")).unwrap_or_else(|e| panic!("{clip_path}: {e}"));
    let label = std::env::var("LARP_PREVIEW_LABEL").unwrap_or_else(|_| std::path::Path::new(&clip_path).file_stem().unwrap().to_string_lossy().replace(".vs64", ""));
    let paths = std::env::var("LARP_PREVIEW_PATHS").unwrap_or_else(|_| "rotations,positions".into());
    let slow: f32 = std::env::var("LARP_PREVIEW_SLOW").ok().and_then(|s| s.parse().ok()).unwrap_or(4.0);
    std::fs::create_dir_all(&out).unwrap();
    let skel = model.vmdl.skel.as_ref().or(model.vmdl.turning.as_ref().map(|t| &t.skel));
    let clip_skel = clip.rotations.as_ref().map(|r| &r.skeleton);
    let total = clip.frames.len();
    let length = clip.length() as f32;
    let (pw, ph) = (640usize, 720usize);
    // The body's centre: the bind pelvis; the camera stays, the clip's travel shows.
    let centre = [model.vmdl.joints[0][0], model.vmdl.joints[0][1], model.vmdl.joints[0][2] + 0.05];
    // Hit windows (ms) with their nodes and radii, the other events' moments.
    let mut windows: Vec<(f32, f32, Vec<String>, f32)> = Vec::new();
    let mut ticks: Vec<f32> = Vec::new();
    if let Some(r) = &clip.rotations {
        let ms = |f: u32| f as f32 / clip.rate * 1000.0;
        for e in &r.events {
            match e.kind.as_str() {
                "hit_on" => {
                    let nodes = e.payload.get("nodes").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|n| n.as_str().map(str::to_owned)).collect()).unwrap_or_default();
                    let radius = e.payload.get("radii").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64))).unwrap_or(0.1) as f32;
                    windows.push((ms(e.frame), length, nodes, radius));
                }
                "hit_off" => {
                    if let Some(w) = windows.iter_mut().rev().find(|w| w.1 >= length) {
                        w.1 = ms(e.frame);
                    }
                }
                _ => ticks.push(ms(e.frame) / length.max(1.0)),
            }
        }
    }
    let bar: Vec<(f32, f32)> = windows.iter().map(|w| (w.0 / length.max(1.0), w.1 / length.max(1.0))).collect();
    // What a path shows at `ms`.
    let frame_at = |path: &str, ms: f32| -> Option<ClipFrame> {
        let (skin, joints, bones): (Vec<(V3, V3)>, Vec<V3>, Vec<(V3, V3)>) = if path == "rotations" {
            let (sk, csk) = (skel?, clip_skel?);
            let pose = pose_on(sk, csk, &clip.pose_at(ms)?);
            let skin = model.skin_pose(&pose)?;
            let world = sk.fk(&pose);
            let joints: Vec<V3> = world.iter().map(|w| w.1).collect();
            let bones = sk.bones.iter().enumerate().filter_map(|(i, b)| b.parent.map(|p| (world[p].1, world[i].1))).collect();
            (skin, joints, bones)
        } else {
            let s = clip.at(ms);
            let skin = model.skin(&s)?;
            let joints: Vec<V3> = s.to_vec();
            let bones = match skel {
                Some(sk) => sk.bones.iter().filter_map(|b| {
                    let parent = &sk.bones[b.parent?].name;
                    let (ji, jp) = (JOINTS.iter().position(|(n, _)| *n == b.name)?, JOINTS.iter().position(|(n, _)| *n == parent)?);
                    Some((s[jp], s[ji]))
                }).collect(),
                None => Vec::new(),
            };
            (skin, joints, bones)
        };
        let joint_of = |name: &str| -> Option<V3> {
            if path == "rotations" { skel?.index(name).map(|i| joints[i]) } else { JOINTS.iter().position(|(n, _)| *n == name).map(|i| joints[i]) }
        };
        let hits = windows.iter().filter(|w| ms >= w.0 && ms <= w.1).flat_map(|w| w.2.iter().filter_map(|n| joint_of(n)).map(move |p| (p, w.3))).collect();
        let pelvis = joints.first().copied().unwrap_or([0.0; 3]);
        Some(ClipFrame { skin, bones, joints, hits, pelvis })
    };
    // The cameras follow the body's travel over the ground (the root's x and y), so that a dash stays in frame; the
    // travel itself is in the frame's timeline label and the CSV.
    let views = clip_views(centre, pw, ph);
    let followed = |cams: &[(Camera, usize, usize)], ms: f32| -> Vec<(Camera, usize, usize)> {
        let t = clip.travel(ms);
        cams.iter().map(|(c, x, y)| (Camera { eye: [c.eye[0] + t[0], c.eye[1] + t[1], c.eye[2]], ..c.clone() }, *x, *y)).collect()
    };
    let render = |path: &str, cams: &[(Camera, usize, usize)], (w, h): (usize, usize), look: Look, overlay: bool, ms: f32| -> Option<Vec<u8>> {
        let f = frame_at(path, ms)?;
        let cams = &followed(cams, ms);
        let panels: Vec<(Panel, usize, usize)> = std::thread::scope(|scope| {
            let model = &model;
            let jobs: Vec<_> = cams.iter().map(|(cam, x, y)| { let f = &f; scope.spawn(move || (clip_panel(cam, look, model, f, overlay), *x, *y)) }).collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        let mut frame = vec![0u8; w * h * 3];
        for (panel, x, y) in &panels {
            panel.blit(&mut frame, w, *x, *y);
        }
        timeline(&mut frame, w, h, &bar, &ticks, ms / length.max(1.0));
        Some(frame)
    };
    let three: Vec<(Camera, usize, usize)> = views.iter().enumerate().map(|(i, (c, _))| (c.clone(), i * pw, 0)).collect();
    let fps = clip.rate.round().max(1.0) as u32;
    let step_ms = 1000.0 / clip.rate;
    for path in paths.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if frame_at(path, 0.0).is_none() {
            eprintln!("{path}: not available on this model/clip (a SKEL block and a version 2 clip are needed for the rotations)");
            continue;
        }
        let mut videos: Vec<(String, Vec<(Camera, usize, usize)>, (usize, usize), Look, bool, f32)> = vec![
            (format!("{out}/{label}-{path}.mp4"), three.clone(), (pw * 3, ph), Look::Studio, false, 1.0),
            (format!("{out}/{label}-{path}-squelette.mp4"), three.clone(), (pw * 3, ph), Look::Plain, true, 1.0),
            (format!("{out}/{label}-{path}-ralenti.mp4"), three.clone(), (pw * 3, ph), Look::Studio, false, slow),
        ];
        for (cam, name) in &views {
            videos.push((format!("{out}/{label}-{path}-{name}.mp4"), vec![(cam.clone(), 0, 0)], (pw, ph), Look::Studio, false, 1.0));
        }
        for (file, cams, size, look, overlay, slow_by) in &videos {
            let step = step_ms / slow_by;
            let mut enc = clip_encoder(file, size.0, size.1, fps, 0.0, 1.0 / slow_by, total, 0.0, step);
            let mut stdin = enc.stdin.take().unwrap();
            let mut ms = 0.0;
            while ms <= length + 1e-3 {
                let frame = render(path, cams, *size, *look, *overlay, ms).unwrap();
                std::io::Write::write_all(&mut stdin, &frame).unwrap();
                ms += step;
            }
            drop(stdin);
            assert!(enc.wait().unwrap().success(), "ffmpeg failed for {file}");
            eprintln!("{file}");
        }
        // Eight moments, three-quarter view, side by side.
        let (sw, sh) = (320usize, 360usize);
        let mut sheet = vec![0u8; sw * 8 * sh * 3];
        let mut labels = Vec::new();
        for i in 0..8 {
            let ms = length * i as f32 / 7.0;
            let f = frame_at(path, ms).unwrap();
            let t = clip.travel(ms);
            let cam = Camera::looking(add(views[2].0.eye, [t[0], t[1], 0.0], 1.0), add(centre, [t[0], t[1], 0.0], 1.0), 42.0, sw, sh);
            clip_panel(&cam, Look::Studio, &model, &f, false).blit(&mut sheet, sw * 8, i * sw, 0);
            labels.push((i * sw + 8, 8, format!("image {}", (ms / step_ms).round() as usize)));
        }
        write_png(&format!("{out}/{label}-{path}_sheet.png"), sw * 8, sh, &sheet, &labels);
        // Beside the Blender render of the source skeleton, view by view.
        if let Ok(src) = std::env::var("LARP_PREVIEW_SOURCE") {
            let stem = std::path::Path::new(&clip_path).file_stem().unwrap().to_string_lossy().replace(".vs64", "").replace(".source", "");
            for (_, name) in &views {
                let a = format!("{src}/{stem}_{name}.mp4");
                if std::path::Path::new(&a).exists() {
                    let b = format!("{out}/{label}-{path}-{name}.mp4");
                    let o = format!("{out}/{label}-{path}-{name}-source-vs-modele.mp4");
                    let ok = std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-i", &a, "-i", &b, "-filter_complex", &format!("[0:v]scale={pw}:{ph}[a];[a][1:v]hstack=inputs=2"), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "17", &o]).status().map(|s| s.success()).unwrap_or(false);
                    eprintln!("{o}: {}", if ok { "ok" } else { "ffmpeg failed" });
                }
            }
        }
    }
    // Both paths on every vertex, frame by frame.
    if frame_at("rotations", 0.0).is_some() && frame_at("positions", 0.0).is_some() {
        let mut csv = String::from("frame,ms,max_gap_m,mean_gap_m,worst_vertex,max_gap_without_fingers_m,worst_segment_joint,worst_segment_deg,segments_over_30deg\n");
        let (sk, csk) = (skel.unwrap(), clip_skel.unwrap());
        let mut ms = 0.0;
        let mut n = 0;
        let finger_segment: Vec<bool> = model.vmdl.segments.iter().map(|s| (s[0] as usize) >= FINGERS).collect();
        let segment_of: Vec<usize> = model.vmdl.vertices.chunks(VERTEX_BYTES).map(|v| if v[30] >= v[31] { v[28] as usize } else { v[29] as usize }).collect();
        while ms <= length + 1e-3 {
            let (a, b) = (frame_at("rotations", ms).unwrap(), frame_at("positions", ms).unwrap());
            let (mut worst, mut worst_i, mut sum, mut worst_body) = (0.0f32, 0usize, 0.0f32, 0.0f32);
            for (i, (p, q)) in a.skin.iter().zip(&b.skin).enumerate() {
                let d = length_of(sub(p.0, q.0));
                sum += d;
                if d > worst {
                    worst = d;
                    worst_i = i;
                }
                if !finger_segment[segment_of[i]] && d > worst_body {
                    worst_body = d;
                }
            }
            // The two paths' matrices per segment: their relative rotation's angle (about the shared bone axis, as
            // both put the joints at the same places: the twist the position path guessed otherwise).
            let pose = pose_on(sk, csk, &clip.pose_at(ms).unwrap());
            let rot_rows = rotation_rows(&model.vmdl, &pose, [0.0; 3]).unwrap();
            let joints_now = clip.at(ms);
            let own = crate::skinned::model_fingers_if(true, &model.vmdl.joints, &joints_now);
            let pos_rows = bone_rows(&model.bind, &frames(&own, &model.vmdl.segments).unwrap());
            let (mut worst_seg, mut worst_deg, mut over) = (0usize, 0.0f32, 0usize);
            for (i, (r, q)) in rot_rows.iter().zip(&pos_rows).enumerate() {
                // trace(R_rot * R_pos^T) = 1 + 2 cos(angle)
                let mut tr = 0.0;
                for k in 0..3 {
                    for c in 0..3 {
                        tr += r[k * 4 + c] * q[k * 4 + c];
                    }
                }
                let deg = ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees();
                if deg > 30.0 {
                    over += 1;
                }
                if deg > worst_deg {
                    worst_deg = deg;
                    worst_seg = i;
                }
            }
            let joint = JOINTS[model.vmdl.segments[worst_seg][0] as usize].0;
            csv.push_str(&format!("{n},{ms:.2},{worst:.4},{:.4},{worst_i},{worst_body:.4},{joint},{worst_deg:.1},{over}\n", sum / a.skin.len().max(1) as f32));
            ms += step_ms;
            n += 1;
        }
        std::fs::write(format!("{out}/{label}-chemins.csv"), csv).unwrap();
    }
}

fn length_of(a: V3) -> f32 {
    dot(a, a).sqrt()
}

// LOCAL (VICE SOULS, 12/12/2026): a whole technique as the game plays it, off the game: the same state machine
// (`larp_modmenu::kame`), the same clip player and fades (`clips::play_phase`, `drawn`, `place`, `turned`), the same
// rows (`skinned::actor_rows`) over a stand-in for the title's own standing pose.
//   LARP_PREVIEW_OUT, LARP_MOD_MODEL, LARP_GOKU_ANIMS (the clips' folder), LARP_PREVIEW_GUARD (the standing clip)
//   LARP_PREVIEW_TECH=kame|kame-up|kame-tap|kame-cancel|kick (comma separated)
//   LARP_PREVIEW_FORM=<index>: a form's own KAMEHAMEHAs (`larp_modmenu::forms`; also the techs superkame, instant) and,
//   as `seq:<name>:<clip>+<clip>+...`, its moves one after the other as the runtime plays them (a ball where one fires)
//   LARP_PREVIEW_SLOW=0: no slowed video
// Writes <model>_<tech>.mp4, -ralenti.mp4, _sheet.png and -continuite.csv (the fastest joint of every frame).
#[test]
#[ignore = "plays whole techniques into videos: needs LARP_PREVIEW_OUT, LARP_MOD_MODEL, LARP_GOKU_ANIMS, LARP_PREVIEW_GUARD and ffmpeg"]
fn technique_videos() {
    use crate::skinned::{Posed, actor_rows};
    use larp_modmenu::clips::{self, Clip};
    use larp_modmenu::kame::{Act, CLIPS, Input, Kame, Phase, Timing};
    let env = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("{n}"));
    let (out, path) = (env("LARP_PREVIEW_OUT"), env("LARP_MOD_MODEL"));
    let model = Model::load(&path);
    let name = std::path::Path::new(&path).file_stem().unwrap().to_string_lossy().into_owned();
    let guard = Clip::parse(&std::fs::read(env("LARP_PREVIEW_GUARD")).unwrap()).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let (pw, ph) = (640usize, 720usize);
    const STEP: u64 = 4; // ms: 240 moments a second, every fourth shown at 60
    const BEFORE: u64 = 600;
    struct Moment {
        joints: Skeleton,
        turned: Option<larp_modmenu::scene::Turned>,
        what: &'static str,
        ball: Option<(V3, f32)>,
        beam: Option<(V3, V3, f32)>,
    }
    for tech in env("LARP_PREVIEW_TECH").split(',').map(str::trim) {
        let form = std::env::var("LARP_PREVIEW_FORM").ok().map(|i| larp_modmenu::forms::form(i.parse().unwrap()).expect("the form's files"));
        let own = form.as_ref().and_then(|f| match tech { "superkame" => f.superkame.clone(), "instant" => f.instant.clone(), _ => f.kame.clone() });
        let five: [String; 5] = own.as_ref().map_or(CLIPS.map(str::to_owned), |b| b.clips.clone());
        let (tech, sequence) = match tech.strip_prefix("seq:").and_then(|t| t.split_once(':')) {
            Some((name, clips)) => (name, Some(clips.split('+').map(|c| format!("gk_{}_{c}", form.as_ref().unwrap().style)).collect::<Vec<_>>())),
            None => (tech, None),
        };
        // Where each clip of the sequence begins, in milliseconds.
        let mut starts: Vec<(u64, std::sync::Arc<Clip>)> = Vec::new();
        for c in sequence.iter().flatten() {
            let at = starts.last().map_or(0, |(t, c)| t + c.length());
            starts.push((at, clips::clip(c).unwrap_or_else(|| panic!("{c}"))));
        }
        let up = if tech == "kame-up" { 30f32.to_radians() } else { 0.0 };
        let (held, cancel) = match tech {
            "kame-tap" => (0, u64::MAX),
            "kame-cancel" => (9_000, 900),
            "kame-long" => (6_000, u64::MAX),
            _ => (2_000, u64::MAX),
        };
        let t0 = 10_000u64 * (1 + tech.len() as u64) * 10;
        let mut kame: Option<Kame> = None;
        let (mut moments, mut now, mut lean, mut beam_on, mut over_at) = (Vec::new(), t0, 0.0f32, false, None::<u64>);
        let play = |phase: Phase, began: u64, fade: u64, now: u64| {
            let i = match phase { Phase::Stance => 0, Phase::Charge => 1, Phase::Thrust => 2, Phase::Beam => 3, _ => 4 };
            // As `modgame_goku::kame_play`.
            assert!(clips::play_phase(&five[i], began, now, clips::Phase { speed: 1.0, looped: matches!(phase, Phase::Charge | Phase::Beam), fade, out: 240, planted: true }), "{}", five[i]);
        };
        loop {
            let age = now - t0;
            let mut what = "garde";
            let mut shot = None;
            if !starts.is_empty() {
                let into = age.saturating_sub(BEFORE);
                if age >= BEFORE && let Some(i) = starts.iter().position(|s| s.0 / STEP == into / STEP) {
                    assert!(clips::play_phase(&sequence.as_ref().unwrap()[i], now, now, clips::Phase { speed: 1.0, looped: false, fade: 80, out: 200, planted: true }));
                }
                let end = starts.last().map(|(t, c)| t + c.length()).unwrap();
                if age >= BEFORE && over_at.is_none() && into >= end {
                    clips::stop(now);
                    over_at = Some(now);
                }
                if age >= BEFORE && into < end {
                    what = "coups de la forme";
                    shot = starts.iter().find_map(|(t, c)| c.mark("fire").map(|f| t + f).filter(|f| into >= *f && into < f + 130)).map(|f| (into - f) as f32 / 130.0);
                }
            } else if tech == "kick" {
                if age == BEFORE {
                    assert!(clips::play_phase("gk_bt_kick", now, now, clips::Phase { speed: 1.0, looped: false, fade: 100, out: 200, planted: true }));
                    over_at = Some(now + clips::clip("gk_bt_kick").unwrap().length());
                }
                if age >= BEFORE && over_at.is_some_and(|o| now < o) {
                    what = "coup de pied";
                }
                if over_at == Some(now / STEP * STEP) || over_at.is_some_and(|o| now >= o && now < o + STEP) {
                    clips::stop(now);
                }
            } else if age >= BEFORE && over_at.is_none() && age % 16 == 0 {
                // The game's passes: one every 16 ms.
                if kame.is_none() {
                    let l = five.clone().map(|c| clips::clip(&c).unwrap_or_else(|| panic!("{c}")).length());
                    // As `modgame_goku::kame_begin`: BASE keeps its validated times.
                    let timing = match own.as_ref().filter(|_| form.as_ref().is_some_and(|f| f.style != "base")) {
                        Some(b) => Timing::of(l[0], l[2], l[4], clips::clip(&five[2]).unwrap().mark("fire").unwrap_or(200), b.held, b.charge_ms, b.beam_ms),
                        None => Timing::new(l[0], l[2], l[4], false),
                    };
                    let (k, first) = Kame::new(timing, now);
                    if let Act::Play { phase, began, fade } = first { play(phase, began, fade, now) }
                    kame = Some(k);
                }
                let k = kame.as_mut().unwrap();
                let into = age - BEFORE;
                for act in k.step(now, Input { held: into < held, cancel: into >= cancel && into < cancel + 16, broken: false }) {
                    match act {
                        Act::Play { phase, began, fade } => play(phase, began, fade, now),
                        Act::Fire { .. } => beam_on = true,
                        Act::BeamEnds { .. } => beam_on = false,
                        Act::Over { .. } => { clips::stop(now); over_at = Some(now); }
                    }
                }
                let pitch = if matches!(k.phase(), Phase::Thrust | Phase::Beam) { up } else { 0.0 };
                lean += (pitch - lean) * (0.016f32 * 12.0).min(1.0);
                clips::set_lean(lean);
            }
            if let (Some(k), None) = (&kame, over_at) {
                what = match k.phase() { Phase::Stance => "prise de position", Phase::Charge => "charge maintenue", Phase::Thrust => "projection", Phase::Beam => "rayon", _ => "retour" };
            } else if over_at.is_some_and(|o| now >= o) {
                what = "retour a la garde";
            }
            // As `modgame::push_scene`, the title's character standing at (0, 0, 0) facing +y.
            let mut joints = guard.at((age as f32) % guard.length() as f32);
            let (mut turned, mut ball, mut beam) = (None, None, None);
            if let Some(d) = clips::drawn(now) {
                if d.planted {
                    for k in 0..3 { joints[0][k] *= 1.0 - d.weight; }
                }
                if let Some((world, share)) = &d.world {
                    turned = Some(clips::turned(world, [0.0, 1.0], [joints[0][0], joints[0][1], joints[0][2] + d.pose[0][2]], d.weight * share));
                }
                let palms = clips::palm(&d.pose, true).zip(clips::palm(&d.pose, false)).map(|((a, _), (b, _))| add(a, sub(b, a), 0.5)).map(|m| [m[0] - d.pose[0][0], m[1] - d.pose[0][1], m[2]]);
                if let Some(k) = shot
                    && let Some((r, l)) = clips::palm(&d.pose, true).zip(clips::palm(&d.pose, false))
                {
                    // Each from the hand furthest ahead.
                    let h = if r.0[1] >= l.0[1] { r.0 } else { l.0 };
                    ball = Some((add([h[0] - d.pose[0][0], h[1] - d.pose[0][1], h[2]], [0.0, 1.0, 0.0], 2.0 * k), 0.12));
                }
                if let (Some(k), Some(m), None) = (&kame, palms, over_at) {
                    let way = [0.0, up.cos(), up.sin()];
                    if beam_on {
                        beam = Some((add(m, way, 0.12), way, 0.12));
                    } else if matches!(k.phase(), Phase::Charge | Phase::Thrust) {
                        ball = Some((m, 0.05 + 0.12 * k.power(now)));
                    }
                }
                clips::place(&mut joints, &d.pose, [0.0, 1.0], d.weight);
            }
            moments.push(Moment { joints, turned, what, ball, beam });
            now += STEP;
            if over_at.is_some_and(|o| now > o + 900) {
                break;
            }
        }
        let skin = |m: &Moment| {
            let p = Posed { joints: &m.joints, turned: m.turned.as_ref(), camera: [0.0; 3] };
            actor_rows(&model.vmdl, &model.bind, p, p).map(|r| model.skin_rows(&r.rows, &r.fit)).expect("drawn")
        };
        let views = clip_views([0.0, 0.0, -0.1], pw, ph);
        let panel = |cam: &Camera, m: &Moment, skin: &[(V3, V3)]| {
            let mut p = Panel::new(cam, Look::Studio, &[m.joints[0]]);
            p.draw(cam, &model, skin, [1.0; 3]);
            if let Some((at, r)) = m.ball {
                p.glow(cam, &Glow { at, radius: r * 1.6, colour: [0.35, 0.8, 1.6], strength: 1.3 });
            }
            if let Some((from, way, r)) = m.beam {
                for i in 0..90 {
                    p.glow(cam, &Glow { at: add(from, way, i as f32 * 0.05), radius: r, colour: [0.3, 0.75, 1.5], strength: 0.5 });
                }
            }
            p
        };
        let picture = |m: &Moment| -> Vec<u8> {
            let s = skin(m);
            let mut frame = vec![0u8; pw * 3 * ph * 3];
            let done: Vec<Panel> = std::thread::scope(|sc| {
                let jobs: Vec<_> = views.iter().map(|(c, _)| { let (s, panel) = (&s, &panel); sc.spawn(move || panel(c, m, s)) }).collect();
                jobs.into_iter().map(|j| j.join().unwrap()).collect()
            });
            for (i, p) in done.iter().enumerate() {
                p.blit(&mut frame, pw * 3, i * pw, 0);
            }
            frame
        };
        // The phases' spans, for the words on the picture.
        let mut spans: Vec<(&str, usize, usize)> = Vec::new();
        for (i, m) in moments.iter().enumerate() {
            match spans.last_mut() {
                Some(s) if s.0 == m.what => s.2 = i,
                _ => spans.push((m.what, i, i)),
            }
        }
        for (suffix, each, label) in [("", 4usize, ""), ("-ralenti", 1, " (4x ralenti)")] {
            if each == 1 && std::env::var("LARP_PREVIEW_SLOW").is_ok_and(|v| v == "0") {
                continue;
            }
            let words: Vec<String> = spans.iter().map(|s| format!("drawtext=fontfile=arial.ttf:text='{}{label}':x=20:y=20:fontsize=32:fontcolor=white:box=1:boxcolor=black@0.5:boxborderw=8:enable='between(n,{},{})'", s.0, s.1.div_ceil(each), s.2 / each)).collect();
            let file = format!("{out}/{name}_{tech}{suffix}.mp4");
            let mut cmd = std::process::Command::new("ffmpeg");
            cmd.current_dir(FONTS).args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{}x{ph}", pw * 3), "-r", "60", "-i", "-", "-vf", &words.join(","), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "19", &file]);
            let mut enc = cmd.stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
            let mut stdin = enc.stdin.take().unwrap();
            for m in moments.iter().step_by(each) {
                std::io::Write::write_all(&mut stdin, &picture(m)).unwrap();
            }
            drop(stdin);
            assert!(enc.wait().unwrap().success());
            eprintln!("{file}");
        }
        // A picture by phase.
        let (sw, sh) = (400usize, 450usize);
        let mut sheet = vec![0u8; sw * spans.len() * sh * 3];
        let mut labels = Vec::new();
        for (i, s) in spans.iter().enumerate() {
            let m = &moments[if s.0 == "projection" { s.2 } else { (s.1 + s.2 * 2) / 3 }];
            let cam = Camera::looking(views[2].0.eye, [0.0, 0.0, -0.1], 42.0, sw, sh);
            panel(&cam, m, &skin(m)).blit(&mut sheet, sw * spans.len(), i * sw, 0);
            labels.push((i * sw + 8, 8, s.0.to_owned()));
        }
        write_png(&format!("{out}/{name}_{tech}_sheet.png"), sw * spans.len(), sh, &sheet, &labels);
        // Continuity: how far the fastest joint goes in 1/60 s, and how sharply a joint's speed changes (a snap).
        let mut csv = String::from("ms,phase,fastest_joint,cm_in_a_60th,speed_change_cm\n");
        let mut worst: std::collections::BTreeMap<&str, (f32, f32, u64)> = Default::default();
        for i in (8..moments.len()).step_by(4) {
            let (a, b, c) = (&moments[i - 8].joints, &moments[i - 4].joints, &moments[i].joints);
            let (mut most, mut at, mut jerk) = (0.0f32, 0, 0.0f32);
            for j in 0..FINGERS {
                let (u, v) = (sub(b[j], a[j]), sub(c[j], b[j]));
                if length_of(v) > most { (most, at) = (length_of(v), j); }
                jerk = jerk.max(length_of(sub(v, u)));
            }
            csv.push_str(&format!("{},{},{},{:.2},{:.2}\n", i as u64 * STEP, moments[i].what, JOINTS[at].0, most * 100.0, jerk * 100.0));
            let w = worst.entry(moments[i].what).or_default();
            if most > w.0 { *w = (most, w.1, i as u64 * STEP); }
            w.1 = w.1.max(jerk);
        }
        std::fs::write(format!("{out}/{name}_{tech}-continuite.csv"), csv).unwrap();
        for (w, (m, j, ms)) in worst {
            eprintln!("  {tech} {w}: fastest joint {:.1} cm in 1/60 s (at {ms} ms), sharpest change {:.1} cm", m * 100.0, j * 100.0);
        }
    }
}

// LOCAL (VICE SOULS, 12/12/2026): the source's bodies on poses made for other bones, as they were drawn (their segments
// on the pose's joints, stretched to its lengths) and as they are (their own bones, its turns), one above the other.
//   LARP_PREVIEW_OUT, LARP_PREVIEW_MODELS (a.vmdl;b.vmdl), LARP_GOKU_ANIMS,
//   LARP_PREVIEW_POSES=<clip>@<ms>,... ; LARP_PREVIEW_SKELETON=<a pose of the title's, optional>
#[test]
#[ignore = "draws the bodies on the title's poses: needs LARP_PREVIEW_OUT, LARP_PREVIEW_MODELS, LARP_GOKU_ANIMS, LARP_PREVIEW_POSES and ffmpeg"]
fn other_bones() {
    use crate::skinned::{Posed, actor_rows};
    let env = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("{n}"));
    let out = env("LARP_PREVIEW_OUT");
    std::fs::create_dir_all(&out).unwrap();
    let mut poses: Vec<(String, Skeleton)> = Vec::new();
    if let Ok(path) = std::env::var("LARP_PREVIEW_SKELETON") {
        let s = read_skeleton(&path);
        let o = s[0];
        poses.push(("pose GTA".into(), std::array::from_fn(|j| sub(s[j], o))));
    }
    for p in env("LARP_PREVIEW_POSES").split(',') {
        let (name, ms) = p.split_once('@').unwrap_or((p, "0"));
        let clip = larp_modmenu::clips::Clip::parse(&std::fs::read(format!("{}/{name}.vanm", env("LARP_GOKU_ANIMS"))).unwrap()).unwrap();
        let s = clip.at(ms.parse().unwrap());
        poses.push((p.trim_start_matches("gk_dz_goku_").to_owned(), std::array::from_fn(|j| [s[j][0] - s[0][0], s[j][1] - s[0][1], s[j][2]])));
    }
    let (w, h) = (330usize, 480usize);
    for path in env("LARP_PREVIEW_MODELS").split(';') {
        let name = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().into_owned();
        let (mut was, now) = (Model::load(path), Model::load(path));
        was.vmdl.own = None;
        let mut sheet = vec![0u8; w * poses.len() * h * 2 * 3];
        let mut labels = Vec::new();
        for (i, (what, s)) in poses.iter().enumerate() {
            for (row, model) in [&was, &now].into_iter().enumerate() {
                let p = Posed { joints: s, turned: None, camera: [0.0; 3] };
                let r = actor_rows(&model.vmdl, &model.bind, p, p).expect("drawn");
                let skin = model.skin_rows(&r.rows, &r.fit);
                let cam = Camera::looking([1.5, 2.2, 0.2], [0.0, 0.0, -0.08], 46.0, w, h);
                let mut panel = Panel::new(&cam, Look::Studio, &[s[0]]);
                // The body and its first face.
                panel.draw(&cam, model, &skin, [1.0; 3]);
                panel.blit(&mut sheet, w * poses.len(), i * w, row * h);
                labels.push((i * w + 6, row * h + 6, format!("{} {what}", if row == 0 { "avant" } else { "apres" })));
            }
        }
        write_png(&format!("{out}/{name}_autres-os.png"), w * poses.len(), h * 2, &sheet, &labels);
    }
}

// LOCAL (28/12/2026): the launcher's characters, cut out. Each body on a moment of one of its own clips, as the game
// draws it (`skinned::actor_rows`), from a camera framed on it; its colour, normals and depth are written raw, and
// tools/launcher-art.py inks them into the picture.
//   LARP_PORTRAITS=<file>, a line each: out|model.vmdl|clip.vanm|ms|yaw|pitch|field of view|height|share of the body
// or, framed by the head: ...|height|covers|head under the top|on the head alone (0, 1)|width by height
// yaw: degrees from its front, to its left; share: 1 the whole body, 0.5 its upper half. Writes <out>.raw (two u32: width and height;
// then f32 rows of seven: the linear colour, the normal, the depth, infinite where nothing is).
#[test]
#[ignore = "the launcher's portraits: needs LARP_PORTRAITS"]
fn launcher_portraits() {
    use crate::skinned::{Posed, actor_rows};
    use larp_modmenu::clips::{self, Clip, Turns};
    let jobs = std::fs::read_to_string(std::env::var("LARP_PORTRAITS").expect("LARP_PORTRAITS")).unwrap();
    let lines: Vec<&str> = jobs.lines().filter(|l| !l.trim().is_empty()).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let one = |line: &str| {
        let f: Vec<&str> = line.split('|').collect();
        let n = |i: usize| f[i].trim().parse::<f32>().unwrap_or_else(|_| panic!("{line}"));
        let (out, path, clip_path, ms) = (f[0], std::path::Path::new(f[1]), std::path::Path::new(f[2]), n(3));
        let model = Model::load(f[1]);
        let clip = Clip::parse(&std::fs::read(clip_path).unwrap_or_else(|e| panic!("{}: {e}", f[2]))).unwrap();
        let name = clip_path.file_stem().unwrap().to_string_lossy().into_owned();
        let nodes = std::fs::read(path.with_extension("vtrn")).ok().and_then(|b| larp_modmenu::nodes::Nodes::parse(&b).ok());
        let s = clip.at(ms);
        let joints: Skeleton = std::array::from_fn(|j| [s[j][0] - s[0][0], s[j][1] - s[0][1], s[j][2]]);
        let skin = if let Some(own) = &model.vmdl.own {
            let its = nodes.as_ref().and_then(|n| n.pose(&name, ms)).map(|p| (own.nodes.fk(&p).iter().map(|b| b.0).collect::<Vec<_>>(), 1.0));
            if its.is_none() {
                eprintln!("{out}: {name} has no turns for this body's own nodes");
            }
            let t = larp_modmenu::skel::Skeleton::vs64(&model.vmdl.joints).unwrap();
            let world = t.fk(&t.rest());
            let turned = its.map(|its| {
                let bent = nodes.as_ref().unwrap().bent(&name, ms);
                clips::turned(&Turns { rotations: std::array::from_fn(|j| world[j].0), moved: Vec::new(), nodes: Some(its), bent, face: Default::default() }, [0.0, 1.0], joints[0], 1.0)
            });
            let p = Posed { joints: &joints, turned: turned.as_ref(), camera: [0.0; 3] };
            let r = actor_rows(&model.vmdl, &model.bind, p, p).expect("drawn");
            model.skin_rows(&r.rows, &r.fit)
        } else {
            let skel = model.vmdl.skel.as_ref().or(model.vmdl.turning.as_ref().map(|t| &t.skel));
            let by_turns = skel.zip(clip.rotations.as_ref()).and_then(|(sk, r)| model.skin_pose(&pose_on(sk, &r.skeleton, &clip.pose_at(ms)?)));
            by_turns.or_else(|| model.skin(&s)).expect("drawn")
        };
        // Only what is drawn frames the picture.
        let mut used = vec![false; skin.len()];
        for (a, c) in model.vmdl.parts(Default::default()) {
            model.vmdl.indices[a as usize..(a + c) as usize].iter().for_each(|i| used[*i as usize] = true);
        }
        let points: Vec<V3> = skin.iter().zip(&used).filter(|(p, u)| **u && p.0.iter().all(|v| v.is_finite())).map(|(p, _)| p.0).collect();
        let (yaw, pitch) = (n(4).to_radians(), n(5).to_radians());
        let way = [yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()];
        let mut at = scale(points.iter().fold([0.0; 3], |a, p| add(a, *p, 1.0)), 1.0 / points.len() as f32);
        let tall = points.iter().map(|p| p[2]).fold(f32::MIN, f32::max) - points.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
        let h = n(7) as usize;
        // Framed by his own size (from the ankles to the middle of the head, standing): what the picture covers, how far
        // under its top the head is, whether it is centred on the head alone, how wide. Hair, capes and wings count for nothing.
        let by_head = f.get(9).map(|_| {
            let bind = &model.vmdl.joints;
            let size = (bind[3][2] - bind[12][2]).abs();
            let bound = |i: usize| -> V3 { std::array::from_fn(|k| f32::from_le_bytes(model.vmdl.vertices[i * VERTEX_BYTES + k * 4..][..4].try_into().unwrap())) };
            let near: Vec<V3> = (0..skin.len()).filter(|i| used[*i] && { let d = sub(bound(*i), bind[3]); dot(d, d).sqrt() < 0.09 * size }).map(|i| skin[i].0).collect();
            assert!(!near.is_empty(), "{out}: no head");
            (scale(near.iter().fold([0.0; 3], |a, p| add(a, *p, 1.0)), 1.0 / near.len() as f32), size)
        });
        let share = if by_head.is_some() { 1.0 } else { n(8) };
        let eye_from = tall.max(0.5) * 0.62 / (n(6).to_radians() / 2.0).tan();
        let mut cam = Camera::looking(add(at, way, eye_from), at, n(6), h, h);
        for _ in 0..6 {
            cam = Camera { eye: add(at, way, eye_from), focal: cam.focal, w: cam.w, ..Camera::looking(add(at, way, eye_from), at, n(6), cam.w, h) };
            let on: Vec<(f32, f32, f32)> = points.iter().filter_map(|p| cam.project(*p)).collect();
            let (x0, x1) = (on.iter().map(|p| p.0).fold(f32::MAX, f32::min), on.iter().map(|p| p.0).fold(f32::MIN, f32::max));
            let (y0, y1) = (on.iter().map(|p| p.1).fold(f32::MAX, f32::min), on.iter().map(|p| p.1).fold(f32::MIN, f32::max));
            let y1 = y0 + (y1 - y0) * share;
            let k = 0.97 * h as f32 / (y1 - y0);
            let metres = eye_from / (cam.focal * h as f32 / 2.0);
            at = add(add(at, cam.axes[0], ((x0 + x1) / 2.0 - cam.w as f32 / 2.0) * metres), cam.axes[1], (h as f32 / 2.0 - (y0 + y1) / 2.0) * metres);
            cam.focal *= k;
            cam.w = (((x1 - x0) * k / 0.97) as usize).clamp(16, h * 3);
        }
        let cam = match by_head {
            Some((head, size)) => {
                let (covers, over, alone, wide) = (n(8) * size, n(9) * size, n(10), n(11));
                let from = covers * 0.5 / (n(6).to_radians() / 2.0).tan();
                let side = Camera::looking(add(head, way, from), head, n(6), h, h).axes[0];
                // The middle: his head's, or half way to his hips'.
                let mid = if alone > 0.5 { 0.0 } else { dot(sub(joints[0], head), side) * 0.5 };
                let up = Camera::looking(add(head, way, from), head, n(6), h, h).axes[1];
                let at = add(add(head, side, mid), up, over - covers / 2.0);
                Camera::looking(add(at, way, from), at, n(6), (h as f32 * wide) as usize, h)
            }
            None => Camera { eye: add(at, way, eye_from), ..cam },
        };
        let mut panels = [Look::Colour, Look::Normal].map(|look| {
            let mut p = Panel::new(&cam, look, &[]);
            p.draw(&cam, &model, &skin, [1.0; 3]);
            p
        });
        let mut b = Vec::with_capacity(8 + cam.w * h * 28);
        b.extend((cam.w as u32).to_le_bytes());
        b.extend((h as u32).to_le_bytes());
        let normal = std::mem::take(&mut panels[1].colour);
        for (i, c) in panels[0].colour.iter().enumerate() {
            c.iter().chain(&normal[i]).chain([&panels[0].depth[i]]).for_each(|v| b.extend(v.to_le_bytes()));
        }
        std::fs::write(format!("{out}.raw"), b).unwrap();
    };
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| while let Some(l) = lines.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { one(l) });
        }
    });
}
