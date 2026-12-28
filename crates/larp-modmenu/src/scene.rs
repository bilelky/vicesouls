//! LOCAL (`LARP_MOD_MODELS=1`, off by default): what our own models are drawn from, step B of
//! docs/custom/MOD_MENU_MODEL_SWAP.md. The game adapter (title's thread, each pass) writes the camera drawn on screen
//! and the marks to draw (a guard's head for now); the renderer reads them at present time and draws a cube at each
//! mark over the title's scene. A scene older than [`FRESH`] is not drawn (the title paused or the adapter stopped).

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a scene stays drawable after it was written.
pub const FRESH: Duration = Duration::from_millis(250);

/// The most bodies of ours in a picture besides the characters' own: the one he fights, two Stands, those the two call (14/12).
pub const PUPPETS: usize = 3 + 2 * crate::clips::CALLED_EACH;

/// The floats of one of [`Scene::orbs`].
pub const ORB_FLOATS: usize = 16;
/// The looks of an orb, after the anime (the player's pictures and the Hollow Purple clip, 04/12): BLUE a white-hot
/// heart in a cyan ball with a torn, flaming edge; RED a small fierce ball, a black band and a bright rim, rays and
/// sparks thrown out; PURPLE a big violet ball with a blinding heart, spiral arms and lightning; RING a thin band of
/// light where a technique bursts.
pub const ORB_BLUE: f32 = 0.0;
pub const ORB_RED: f32 = 1.0;
pub const ORB_PURPLE: f32 = 2.0;
pub const ORB_RING: f32 = 3.0;
/// The GTA V Gojo mod's Domain (its video, 04/12): VOID, a sphere round the camera through which the world beyond is
/// a starry black with white ink clouds and an eclipse (a black disc in a bright ring) along its axis; FLASH, a sphere
/// round the camera washing the view with its colour (the Domain's white flash, its red and blue streaks).
pub const ORB_VOID: f32 = 4.0;
pub const ORB_FLASH: f32 = 5.0;
/// The Domain's tunnel: STREAKS, a sphere round the camera through which the world is black, crossed by red, blue
/// and white streaks running out from its axis (the view's direction).
pub const ORB_STREAKS: f32 = 6.0;
/// A burnt patch on the ground where a technique burst (the player, 04/12): a ragged dark disc across its axis, a few
/// embers in it; it darkens the scene under it.
pub const ORB_SCORCH: f32 = 7.0;
/// TELEPORTATION's blink (the player's picture, 04/12): black brush strokes on the character (04/12 evening), hanging
/// over an upright shell round its body from above its head (its axis up, flattened past 1: taller than wide; colour r
/// how far they came down, g a seed), at the shell's own depth.
pub const ORB_LINES: f32 = 8.0;
/// INFINI GOJO's barrier (the player, 04/12): a clear shell round the player seen by its rim; a blow sends a ring over
/// it from its axis (the orb's 12th float: how fresh the blow is, 1 just struck, 0 none).
pub const ORB_BARRIER: f32 = 9.0;
/// BLACK FLASH (05/12 night, the player's picture: "ajoute des éclairs noirs et rouges pour faire un effet de black
/// flash dans le coup"): jagged lightning thrown out from the blow, black at its core in a red glow, a red flash at the
/// heart, seen face on; colour r and g the glow's red, b how far the bolts have come out (0 to 1), its seconds the
/// bolts' flicker (they change shape 12 times a second).
pub const ORB_BOLTS: f32 = 10.0;
/// One free bolt of lightning (06/12, the player: "des éclairs libres, rouges et noirs, pas un cercle"): a jagged line
/// in space through the centre along the axis, the radius its half length, with a branch; colour r its red, g over 0.5
/// a red-hot core (else black in a red glow), b how much of it is drawn (0 to 1); its own value (the 12th float) a seed;
/// its seconds its flicker (a new shape 12 times a second).
pub const ORB_ARC: f32 = 11.0;
/// A textured sprite (SUKUNA, 11/12): a picture of the sprite sheet ([`crate::sprites`]) on a flat square. Its own
/// value is the sprite's index, its seconds 1 when it is blended over the scene (0: its light added), its axis the
/// square's normal (zero: facing the camera) and its sixteenth float a turn in its plane (radians).
pub const ORB_SPRITE: f32 = 12.0;
/// Added to the seconds of a sprite that faces the camera: drawn as the light it is ([`crate::vfx::Quad::hot`]).
pub const ORB_HOT: f32 = 2.0;
/// Time stopped (15/12/2026): the world seen through it, drawn before our characters, who keep their colours. Its centre is
/// whom it leaves; its colour is the bubble's radius, the radius of what it has reached (metres, 0: none) and the radius
/// within which the colours are turned round; its strength how far they are drained; its own value how much the picture swells from its
/// middle. A sphere of [`STOP_REACH`] about its centre, whatever its radius says: no eye is out of it.
pub const ORB_STOP: f32 = 13.0;
pub const STOP_REACH: f32 = 2_000.0;

/// A hand of our model put somewhere by a technique (GOJO SATORU's gestures, 04/12): where the hand bone goes, where
/// its fingers point and which way its palm faces (world, unit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub at: [f32; 3],
    pub fingers: [f32; 3],
    pub palm: [f32; 3],
    /// How the fingers are held (none: as the title has them, carried along with the hand).
    pub hand: Option<HandPose>,
}

/// How a hand's fingers are held (GOJO SATORU's hand signs, 04/12): each finger's bend at its three joints (radians,
/// towards the palm), thumb first (its first entry unused: its direction is `thumb`, then its two bends); how far the
/// four fingers fan out (0 together, 1 open); the thumb's first bone's direction in the hand's frame (x along the hand,
/// y to the thumb's side, z into the palm); each finger's own turn in the palm's plane, radians to the thumb's side,
/// added to its fan (the thumb's unused: the index and middle crossed, 06/12).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandPose {
    pub bend: [[f32; 3]; 5],
    pub spread: f32,
    pub thumb: [f32; 3],
    pub side: [f32; 5],
}

impl HandPose {
    /// Between `self` (k = 0) and `other` (k = 1).
    pub fn mix(&self, other: &HandPose, k: f32) -> HandPose {
        let k = k.clamp(0.0, 1.0);
        let l = |a: f32, b: f32| a + (b - a) * k;
        HandPose {
            bend: std::array::from_fn(|f| std::array::from_fn(|j| l(self.bend[f][j], other.bend[f][j]))),
            spread: l(self.spread, other.spread),
            thumb: std::array::from_fn(|j| l(self.thumb[j], other.thumb[j])),
            side: std::array::from_fn(|f| l(self.side[f], other.side[f])),
        }
    }
}

impl Grip {
    /// Between `self` (k = 0) and `other` (k = 1): the hand's place and its directions in a straight line (the
    /// directions made unit again), the fingers' signs mixed (one sign alone: taken at half way).
    pub fn mix(&self, other: &Grip, k: f32) -> Grip {
        let k = k.clamp(0.0, 1.0);
        let l = |a: [f32; 3], b: [f32; 3]| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
        let unit = |a: [f32; 3], or: [f32; 3]| {
            let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
            if n > 1e-4 { [a[0] / n, a[1] / n, a[2] / n] } else { or }
        };
        Grip {
            at: l(self.at, other.at),
            fingers: unit(l(self.fingers, other.fingers), other.fingers),
            palm: unit(l(self.palm, other.palm), other.palm),
            hand: match (self.hand, other.hand) {
                (Some(a), Some(b)) => Some(a.mix(&b, k)),
                (a, b) => if k < 0.5 { a } else { b },
            },
        }
    }
}

/// What [`track`] blends between: a hand's [`Grip`], a foot's [`Kick`].
pub trait Blend: Copy {
    /// Between `self` (k = 0) and `other` (k = 1).
    fn blend(&self, other: &Self, k: f32) -> Self;
}

impl Blend for Grip {
    fn blend(&self, other: &Self, k: f32) -> Self {
        self.mix(other, k)
    }
}

/// A foot of our model put somewhere (GOJO SATORU's kicks, 04/12 evening), in the frame of the body as drawn (see
/// [`body_frame`]: metres from the pelvis joint along its forward, its right and up): where the foot joint goes, which
/// way its toes point and which way its knee goes off the line from the hip to the foot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kick {
    pub at: [f32; 3],
    pub toes: [f32; 3],
    pub knee: [f32; 3],
}

impl Blend for Kick {
    fn blend(&self, other: &Self, k: f32) -> Self {
        let k = k.clamp(0.0, 1.0);
        let l = |a: [f32; 3], b: [f32; 3]| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
        Kick { at: l(self.at, other.at), toes: l(self.toes, other.toes), knee: l(self.knee, other.knee) }
    }
}

/// The frame of the body as drawn: its pelvis joint, then its forward, its right (flat, from the thighs, else the
/// shoulders) and up.
pub fn body_frame(skeleton: &[[f32; 3]; JOINTS.len()]) -> Option<([f32; 3], [[f32; 3]; 3])> {
    let o = skeleton[0];
    if !o.iter().all(|v| v.is_finite()) {
        return None;
    }
    let right = [(10, 14), (4, 7)].iter().find_map(|&(r, l)| {
        let (a, b) = (skeleton[r], skeleton[l]);
        let d = [a[0] - b[0], a[1] - b[1]];
        let n = (d[0] * d[0] + d[1] * d[1]).sqrt();
        (n.is_finite() && n > 0.05).then(|| [d[0] / n, d[1] / n, 0.0])
    })?;
    Some((o, [[-right[1], right[0], 0.0], right, [0.0, 0.0, 1.0]]))
}

/// A point given in the body's frame (`local`: forward, right, up), in the world.
pub fn from_body(frame: &([f32; 3], [[f32; 3]; 3]), local: [f32; 3], point: bool) -> [f32; 3] {
    let (o, [f, r, u]) = frame;
    let base = if point { *o } else { [0.0; 3] };
    std::array::from_fn(|c| base[c] + f[c] * local[0] + r[c] * local[1] + u[c] * local[2])
}

/// Moves one leg of `skeleton` (right: `true`) so that its foot is at `kick` (as near as the leg reaches; given in
/// the body's frame), the knee off the line from the hip towards `kick.knee`, the toes along `kick.toes`; `weight` (0
/// to 1) blends from the leg as the title has it. The leg's lengths are kept.
pub fn kick(skeleton: &mut [[f32; 3]; JOINTS.len()], right: bool, kick: &Kick, weight: f32) {
    let w = weight.clamp(0.0, 1.0);
    if w <= 0.0 || !kick.at.iter().chain(&kick.toes).chain(&kick.knee).all(|v| v.is_finite()) {
        return;
    }
    let Some(frame) = body_frame(skeleton) else { return };
    let (thigh, calf, foot, toe) = if right { (10, 11, 12, 13) } else { (14, 15, 16, 17) };
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let add = |a: [f32; 3], d: [f32; 3], k: f32| [a[0] + d[0] * k, a[1] + d[1] * k, a[2] + d[2] * k];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let norm = |a: [f32; 3]| {
        let l = dot(a, a).sqrt();
        (l > 1e-5 && l.is_finite()).then(|| [a[0] / l, a[1] / l, a[2] / l])
    };
    let hip = skeleton[thigh];
    let len = |a: usize, b: usize| dot(sub(skeleton[a], skeleton[b]), sub(skeleton[a], skeleton[b])).sqrt();
    let (l1, l2) = (len(calf, thigh), len(foot, calf));
    let l3 = Some(len(toe, foot)).filter(|l| l.is_finite() && *l > 0.03 && *l < 0.4).unwrap_or(0.14);
    if !(l1 > 0.1 && l2 > 0.1) {
        return;
    }
    let at = from_body(&frame, kick.at, true);
    let Some(aim) = norm(sub(at, hip)) else { return };
    let d = dot(sub(at, hip), sub(at, hip)).sqrt().clamp(0.05, (l1 + l2) * 0.999);
    let target = add(hip, aim, d);
    let pole = from_body(&frame, kick.knee, false);
    let across = |p: [f32; 3]| {
        let k = dot(p, aim);
        norm(sub(p, [aim[0] * k, aim[1] * k, aim[2] * k]))
    };
    // A knee's direction along the leg (no side to bend to): the body's forward, else up (05/12 night: before, the
    // leg was left as it was).
    let Some(bend) = across(pole).or_else(|| across(frame.1[0])).or_else(|| across(frame.1[2])) else { return };
    let a = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let h = (l1 * l1 - a * a).max(0.0).sqrt();
    let knee = add(add(hip, aim, a), bend, h);
    let toes = norm(from_body(&frame, kick.toes, false)).unwrap_or(frame.1[0]);
    for (i, at) in [(calf, knee), (foot, target), (toe, add(target, toes, l3))] {
        let was = skeleton[i];
        skeleton[i] = if was[0].is_finite() { [0, 1, 2].map(|c| was[c] + (at[c] - was[c]) * w) } else { at };
    }
}

/// `skeleton`'s upper body (all but the pelvis and the legs, joints 10 to 17) tilted about its pelvis round the body's
/// forward by `degrees` (positive: the head goes to its left, away from a right leg kicking out to the side): a
/// spinning kick's lean (the player's video, 04/12 night: the body stayed upright, only the leg moved).
pub fn lean(skeleton: &mut [[f32; 3]; JOINTS.len()], degrees: f32) {
    if !degrees.is_finite() || degrees.abs() < 0.1 {
        return;
    }
    let Some((o, [f, r, u])) = body_frame(skeleton) else { return };
    let (s, c) = degrees.clamp(-80.0, 80.0).to_radians().sin_cos();
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    for (i, j) in skeleton.iter_mut().enumerate() {
        if i == 0 || (10..=17).contains(&i) || !j.iter().all(|v| v.is_finite()) {
            continue;
        }
        let d = [j[0] - o[0], j[1] - o[1], j[2] - o[2]];
        let (x, y, z) = (dot(d, f), dot(d, r), dot(d, u));
        let (y, z) = (y * c - z * s, y * s + z * c);
        *j = std::array::from_fn(|k| o[k] + f[k] * x + r[k] * y + u[k] * z);
    }
}

/// Where a hand (or a foot) is at `age` (ms) along `keys` (start times, rising): each key blended in over the
/// `blend` ms before its start.
pub fn track<T: Blend>(age: u64, keys: &[(u64, T)], blend: u64) -> Option<T> {
    let (_, first) = keys.first()?;
    Some(keys[1..].iter().fold(*first, |g, (start, k)| {
        let from = start.saturating_sub(blend);
        let t = ((age as f32 - from as f32) / (start - from).max(1) as f32).clamp(0.0, 1.0);
        g.blend(k, t * t * (3.0 - 2.0 * t))
    }))
}

const CURLED: [f32; 3] = [1.5, 1.6, 1.0];
/// Fingers straight and fanned, the thumb out.
pub const HAND_OPEN: HandPose = HandPose { bend: [[0.0, 0.1, 0.05], [0.05; 3], [0.05; 3], [0.05; 3], [0.05; 3]], spread: 1.0, thumb: [0.6, 0.8, 0.05], side: [0.0; 5] };
/// At rest: a little bent.
pub const HAND_RELAXED: HandPose = HandPose {
    bend: [[0.0, 0.2, 0.15], [0.35, 0.45, 0.3], [0.4, 0.5, 0.3], [0.45, 0.55, 0.35], [0.5, 0.6, 0.35]],
    spread: 0.3,
    thumb: [0.85, 0.45, 0.25],
    side: [0.0; 5],
};
/// A fist, the thumb across the fingers.
pub const HAND_FIST: HandPose = HandPose { bend: [[0.0, 0.6, 0.5], CURLED, CURLED, CURLED, CURLED], spread: 0.0, thumb: [0.7, 0.25, 0.65], side: [0.0; 5] };
/// The index straight (RED's charge: the finger up before the face), the others curled, the thumb over them.
pub const HAND_POINT: HandPose = HandPose { bend: [[0.0, 0.7, 0.4], [0.0; 3], CURLED, CURLED, CURLED], spread: 0.0, thumb: [0.7, 0.2, 0.65], side: [0.0; 5] };
/// The Domain's sign (06/12, the player: "quand gojo croise l'index et le majeur"; the 1205 video): the index and the
/// middle straight and crossed, the middle over the back of the index, the ring and little fingers curled under the
/// thumb.
pub const HAND_CROSS: HandPose = HandPose {
    bend: [[0.0, 0.7, 0.4], [0.06, 0.04, 0.0], [-0.14, 0.04, 0.0], CURLED, CURLED],
    spread: 0.0,
    thumb: [0.7, 0.2, 0.65],
    side: [0.0, -0.16, 0.34, 0.0, 0.0],
};
/// A finger gun (RED's shot): the index straight, the thumb up, the others curled.
pub const HAND_GUN: HandPose = HandPose { bend: [[0.0; 3], [0.0; 3], CURLED, CURLED, CURLED], spread: 0.0, thumb: [0.25, 0.97, 0.0], side: [0.0; 5] };
/// A claw (BLUE's pull, PURPLE's release): every finger half bent and fanned.
pub const HAND_CLAW: HandPose = HandPose {
    bend: [[0.0, 0.4, 0.4], [0.45, 0.95, 0.6], [0.5, 1.0, 0.6], [0.55, 1.0, 0.6], [0.6, 1.0, 0.6]],
    spread: 1.2,
    thumb: [0.55, 0.7, 0.45],
    side: [0.0; 5],
};
/// Hands clasped, fingers locked (PURPLE's sign): bent at the knuckles, a little at the other joints.
pub const HAND_CLASP: HandPose = HandPose {
    bend: [[0.0, 0.3, 0.2], [0.9, 0.8, 0.4], [0.95, 0.8, 0.4], [1.0, 0.8, 0.4], [1.05, 0.8, 0.4]],
    spread: 0.8,
    thumb: [0.5, 0.85, 0.1],
    side: [0.0; 5],
};

/// A hand's frame from `skeleton`: its joint, then x along the hand, y to the thumb's side, z = x cross y (the back of
/// the right hand, the palm of the left), from the hand's virtual joints.
pub fn hand_frame(skeleton: &[[f32; 3]; JOINTS.len()], right: bool) -> Option<([f32; 3], [[f32; 3]; 3])> {
    let (hand, along, flat) = if right { (6, 20, 21) } else { (9, 22, 23) };
    let o = skeleton[hand];
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let unit = |a: [f32; 3]| {
        let l = dot(a, a).sqrt();
        (l > 1e-5 && l.is_finite()).then(|| [a[0] / l, a[1] / l, a[2] / l])
    };
    let x = unit(sub(skeleton[along], o))?;
    let f = sub(skeleton[flat], o);
    let k = dot(f, x);
    let y = unit([f[0] - k * x[0], f[1] - k * x[1], f[2] - k * x[2]])?;
    Some((o, [x, y, [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]]]))
}

/// Sets the fingers of one hand of `skeleton` (right: `true`) to `pose`, blended by `weight` from how they are. Each
/// finger keeps its base joint and its bones' lengths; its tip is [`VIRTUAL_METRES`] on along its last bone.
pub fn shape(skeleton: &mut [[f32; 3]; JOINTS.len()], right: bool, pose: &HandPose, weight: f32) {
    let w = weight.clamp(0.0, 1.0);
    let Some((_, [x, y, z])) = hand_frame(skeleton, right) else { return };
    if w <= 0.0 {
        return;
    }
    let palm = if right { [-z[0], -z[1], -z[2]] } else { z };
    let mix = |a: [f32; 3], b: [f32; 3], ca: f32, cb: f32| [a[0] * ca + b[0] * cb, a[1] * ca + b[1] * cb, a[2] * ca + b[2] * cb];
    let add = |a: [f32; 3], d: [f32; 3], k: f32| [a[0] + d[0] * k, a[1] + d[1] * k, a[2] + d[2] * k];
    let dist = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let unit = |a: [f32; 3]| {
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if l > 1e-5 { [a[0] / l, a[1] / l, a[2] / l] } else { a }
    };
    const FAN: [f32; 5] = [0.0, 0.10, 0.0, -0.10, -0.20];
    for f in 0..5 {
        let j: [usize; 4] = std::array::from_fn(|k| finger_joint(right, f, k));
        let base = skeleton[j[0]];
        if !base[0].is_finite() {
            continue;
        }
        let rest = |k: usize| dist(REST_FINGERS[f][k], REST_FINGERS[f][k - 1]);
        let length = |k: usize| {
            let l = dist(skeleton[j[k]], skeleton[j[k - 1]]);
            if l.is_finite() && l > 0.01 && l < 0.12 { l } else { rest(k) }
        };
        let (l1, l2) = (length(1), length(2));
        let b = pose.bend[f];
        let (d1, d2, d3) = if f == 0 {
            let t = pose.thumb;
            let d1 = unit([x[0] * t[0] + y[0] * t[1] + palm[0] * t[2], x[1] * t[0] + y[1] * t[1] + palm[1] * t[2], x[2] * t[0] + y[2] * t[1] + palm[2] * t[2]]);
            let k = palm[0] * d1[0] + palm[1] * d1[1] + palm[2] * d1[2];
            let towards = unit([palm[0] - k * d1[0], palm[1] - k * d1[1], palm[2] - k * d1[2]]);
            let turn = |a: f32| mix(d1, towards, a.cos(), a.sin());
            (d1, turn(b[1]), turn(b[1] + b[2]))
        } else {
            let a = FAN[f] * pose.spread + pose.side[f];
            let straight = mix(x, y, a.cos(), a.sin());
            let turn = |a: f32| mix(straight, palm, a.cos(), a.sin());
            (turn(b[0]), turn(b[0] + b[1]), turn(b[0] + b[1] + b[2]))
        };
        let p1 = add(base, d1, l1);
        let p2 = add(p1, d2, l2);
        let tip = add(p2, d3, VIRTUAL_METRES);
        for (i, at) in [(j[1], p1), (j[2], p2), (j[3], tip)] {
            let was = skeleton[i];
            skeleton[i] = if was[0].is_finite() { [0, 1, 2].map(|c| was[c] + (at[c] - was[c]) * w) } else { at };
        }
    }
}

/// Moves one arm of `skeleton` (right: `true`) so that its hand is at `grip` (as near as the arm reaches), the elbow
/// bent down and outward, the hand's virtual joints turned to `grip`'s fingers and palm; `weight` (0 to 1) blends from
/// the arm as the title has it. Only our drawing moves: the title's character is hidden under it.
///
/// A hand's local axes (session 2026-12-04_00-37-06_gojo-sonde, the same as a GTA V ped's): x along the fingers, its
/// palm on -z for the right hand and +z for the left, so y is (-palm) x fingers for the right and palm x fingers for
/// the left.
pub fn reach(skeleton: &mut [[f32; 3]; JOINTS.len()], right: bool, grip: &Grip, weight: f32) {
    reach_pole(skeleton, right, grip, weight, None);
}

/// [`reach`] with the elbow sent towards `pole` (world direction; none: down and outward as [`reach`] does). When
/// the pole lies along the arm (no side to bend to), the elbow goes down and outward, then backward (05/12 night:
/// before, the arm was left as it was).
pub fn reach_pole(skeleton: &mut [[f32; 3]; JOINTS.len()], right: bool, grip: &Grip, weight: f32, pole: Option<[f32; 3]>) {
    let w = weight.clamp(0.0, 1.0);
    if w <= 0.0 || !grip.at.iter().chain(&grip.fingers).chain(&grip.palm).all(|v| v.is_finite()) {
        return;
    }
    let (upper, fore, hand, along, flat) = if right { (4, 5, 6, 20, 21) } else { (7, 8, 9, 22, 23) };
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let add = |a: [f32; 3], d: [f32; 3], k: f32| [a[0] + d[0] * k, a[1] + d[1] * k, a[2] + d[2] * k];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let norm = |a: [f32; 3]| {
        let l = dot(a, a).sqrt();
        (l > 1e-5).then(|| [a[0] / l, a[1] / l, a[2] / l])
    };
    let s = skeleton[upper];
    let (l1, l2) = (dot(sub(skeleton[fore], s), sub(skeleton[fore], s)).sqrt(), dot(sub(skeleton[hand], skeleton[fore]), sub(skeleton[hand], skeleton[fore])).sqrt());
    if !(l1 > 0.05 && l2 > 0.05) {
        return;
    }
    let Some(aim) = norm(sub(grip.at, s)) else { return };
    let d = dot(sub(grip.at, s), sub(grip.at, s)).sqrt().clamp(0.05, (l1 + l2) * 0.999);
    let target = add(s, aim, d);
    // The elbow: on the circle of the two lengths, towards down and outward (the side's right, from the shoulders).
    let outward = norm(sub(skeleton[4], skeleton[7])).map_or([0.0; 3], |r| if right { r } else { [-r[0], -r[1], -r[2]] });
    let usual = add([0.0, 0.0, -1.0], outward, 0.5);
    let across = |p: [f32; 3]| norm(sub(p, [aim[0] * dot(p, aim), aim[1] * dot(p, aim), aim[2] * dot(p, aim)]));
    let backward = norm(sub(skeleton[4], skeleton[7])).map_or([0.0; 3], |r| cross(r, [0.0, 0.0, 1.0]));
    let bend = match pole {
        Some(p) => across(p).or_else(|| across(usual)),
        None => across(usual),
    };
    let Some(bend) = bend.or_else(|| across(backward)) else { return };
    let a = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let h = (l1 * l1 - a * a).max(0.0).sqrt();
    let elbow = add(add(s, aim, a), bend, h);
    let (Some(fingers), Some(palm)) = (norm(grip.fingers), norm(grip.palm)) else { return };
    let y = norm(if right { cross([-palm[0], -palm[1], -palm[2]], fingers) } else { cross(palm, fingers) }).unwrap_or(palm);
    let v = VIRTUAL_METRES;
    let before = hand_frame(skeleton, right);
    let posed = [(fore, elbow), (hand, target), (along, add(target, fingers, v)), (flat, add(target, y, v))];
    for (i, at) in posed {
        let was = skeleton[i];
        skeleton[i] = if was[0].is_finite() { [0, 1, 2].map(|k| was[k] + (at[k] - was[k]) * w) } else { at };
    }
    // The fingers go with the hand, as they were in it.
    if let (Some((o0, r0)), Some((o1, r1))) = (before, hand_frame(skeleton, right)) {
        for f in 0..5 {
            for k in 0..4 {
                let i = finger_joint(right, f, k);
                let p = sub(skeleton[i], o0);
                if !p[0].is_finite() {
                    continue;
                }
                let local = [dot(p, r0[0]), dot(p, r0[1]), dot(p, r0[2])];
                skeleton[i] = std::array::from_fn(|c| o1[c] + r1[0][c] * local[0] + r1[1][c] * local[1] + r1[2][c] * local[2]);
            }
        }
    }
    if let Some(pose) = &grip.hand {
        shape(skeleton, right, pose, w);
    }
}

/// How far an arm placed by [`reach_soft`] goes at most, of its length (05/12 night, the lesson of TAKE-DOWN V7.1
/// and V4.2: an arm held out at full length reads locked, a stick; at this the elbow keeps about 150 degrees and the
/// arm still reads held out).
pub const ARM_HELD_OUT: f32 = 0.965;

/// [`reach_pole`] for GOJO SATORU's gestures (05/12 night, the player: "commence par les bras quand on lance un rouge
/// bleu violet"):
/// - the hand never farther than `straight` of the arm's length from the shoulder (pulled in along the same line):
///   the gestures put it 0.60 to 0.62 m out, the model's arm reaches 0.57, every one was locked straight;
/// - blended in the hand's own space: the hand goes from where the title has it to `grip` along the way (eased), the
///   elbow from its own side to `pole`'s, the arm solved at each step with its own lengths. [`reach_pole`]'s weight
///   mixes each joint's position in a straight line, so an arm on its way in was shorter than it is and its elbow cut
///   across;
/// - the fingers' sign blended by `weight` as before.
pub fn reach_soft(skeleton: &mut [[f32; 3]; JOINTS.len()], right: bool, grip: &Grip, weight: f32, pole: Option<[f32; 3]>, straight: f32) {
    let w = weight.clamp(0.0, 1.0);
    if w <= 0.0 || !grip.at.iter().chain(&grip.fingers).chain(&grip.palm).all(|v| v.is_finite()) {
        return;
    }
    let (upper, fore, hand) = if right { (4, 5, 6) } else { (7, 8, 9) };
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let len = |a: [f32; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let unit = |a: [f32; 3]| {
        let l = len(a);
        (l > 1e-5 && l.is_finite()).then(|| [a[0] / l, a[1] / l, a[2] / l])
    };
    let (s, e, h) = (skeleton[upper], skeleton[fore], skeleton[hand]);
    if ![s, e, h].iter().flatten().all(|v| v.is_finite()) {
        reach_pole(skeleton, right, grip, w, pole);
        return;
    }
    let reach_max = (len(sub(e, s)) + len(sub(h, e))) * straight.clamp(0.5, 0.999);
    let out = sub(grip.at, s);
    let at = if len(out) > reach_max { std::array::from_fn(|c| s[c] + out[c] * reach_max / len(out)) } else { grip.at };
    let target = Grip { at, hand: None, ..*grip };
    // The pole the arm ends with: the one asked, else reach_pole's own (down and outward).
    let outward = unit(sub(skeleton[4], skeleton[7])).map_or([0.0; 3], |r| if right { r } else { [-r[0], -r[1], -r[2]] });
    let usual = [outward[0] * 0.5, outward[1] * 0.5, -1.0 + outward[2] * 0.5];
    let end_pole = pole.and_then(unit).or_else(|| unit(usual));
    let k = w * w * (3.0 - 2.0 * w);
    let mid = match hand_frame(skeleton, right) {
        Some((o, [x, _, z])) if k < 1.0 => {
            let palm = if right { [-z[0], -z[1], -z[2]] } else { z };
            Grip { at: o, fingers: x, palm, hand: None }.mix(&target, k)
        }
        _ => target,
    };
    let mid_pole = match (unit(sub(e, s)), end_pole) {
        (Some(own), Some(p)) => unit(std::array::from_fn(|c| own[c] + (p[c] - own[c]) * k)).or(Some(p)),
        (_, p) => p,
    };
    reach_pole(skeleton, right, &mid, 1.0, mid_pole);
    if let Some(pose) = &grip.hand {
        shape(skeleton, right, pose, w);
    }
}

/// LOCAL (VICE SOULS, 12/12/2026): a character posed by rotations: the world rotation of each joint's bone (the `vs64`
/// frames of [`crate::skel::Skeleton::vs64`]) and where the pelvis is; the drawing finds the other joints from the
/// model's own bones. What the positions cannot tell (a forearm's or a foot's twist) comes with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Turned {
    pub rotations: [[f32; 4]; JOINTS.len()],
    /// The joints not at their model's own place in their parent's frame, and where they are there.
    pub moved: Vec<(u8, [f32; 3])>,
    pub root: [f32; 3],
    /// How much of the clip is drawn over the title's pose (0 to 1), as the skeleton's positions have it.
    pub weight: f32,
    /// The turns of the body's own nodes (world), for a model that has its own ([`crate::nodes`]), and their share.
    pub nodes: Option<(Vec<[f32; 4]>, f32)>,
    /// Those of them out of their place or stretched.
    pub bent: Vec<crate::nodes::Bent>,
    /// The face it has, for a model that has several.
    pub face: crate::nodes::Face,
    /// The title's own pose it comes over or leaves, whole, while it does not cover it: the skeleton has both mixed, joint
    /// by joint, which is no pose of any body.
    pub over: Option<Box<[[f32; 3]; JOINTS.len()]>>,
}

/// Whether the clips' rotations are drawn: `LARP_MOD_ROTATIONS` (1 unless it says 0), then as the menu set it.
static ROTATIONS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

pub fn rotations_on() -> bool {
    use std::sync::atomic::Ordering;
    match ROTATIONS.load(Ordering::Relaxed) {
        2 => {
            let on = std::env::var("LARP_MOD_ROTATIONS").map_or(true, |v| v.trim() != "0");
            ROTATIONS.store(u8::from(on), Ordering::Relaxed);
            on
        }
        v => v == 1,
    }
}

pub fn set_rotations(on: bool) {
    ROTATIONS.store(u8::from(on), std::sync::atomic::Ordering::Relaxed);
}

/// The camera drawn on screen and the marks to draw, in the title's world (metres, z up).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// GET_FINAL_RENDERED_CAM_COORD.
    pub camera: [f32; 3],
    /// GET_FINAL_RENDERED_CAM_ROT (order 2): pitch, roll, yaw in **radians** in this title (yaw 0 facing +y, growing
    /// to the left; session 2026-12-02_21-56-02_cubes-gardes: pitch -0.13, yaw -0.94 while the FOV is 49.6 degrees).
    pub rotation: [f32; 3],
    /// GET_FINAL_RENDERED_CAM_FOV: the vertical field of view in degrees.
    pub fov: f32,
    /// GET_FINAL_RENDERED_CAM_NEAR_CLIP, metres.
    pub near: f32,
    /// Each mark: its centre and its half size (metres).
    pub marks: Vec<[f32; 4]>,
    /// Each guard's joints, in the order of [`JOINTS`] (world positions; a joint not found is NaN).
    pub skeletons: Vec<[[f32; 3]; JOINTS.len()]>,
    /// LOCAL (VICE SOULS, 12/12): for each of `skeletons`, the rotations of the clip drawn on it when it carries some
    /// (a version 2 file) and [`rotations_on`]; `None`, or the list short: the joints' positions alone, as before.
    pub turned: Vec<Option<Turned>>,
    /// GOJO SATORU's techniques (04/12): glowing shapes drawn in the title's scene, before its bloom, each
    /// [`ORB_FLOATS`] floats: centre (world), radius (metres), colour (linear RGB), strength, then its look ([`ORB_BLUE`],
    /// [`ORB_RED`], [`ORB_PURPLE`], [`ORB_RING`]), seconds since its technique began (what moves its pattern), how
    /// flat it is along its axis (1: round), 0, and that axis (world, unit; zero: up), 0.
    pub orbs: Vec<[f32; ORB_FLOATS]>,
    /// The layered effects (12/12, [`crate::vfx`]): their textured squares, far to near.
    pub cards: Vec<crate::vfx::Quad>,
    /// SUKUNA's rigid models (11/12): each an index of [`crate::props::PROPS`] and its matrix (world).
    pub props: Vec<crate::props::Placed>,
    /// Characters of ours with no character of the title under them, [`PUPPETS`] at most (Mahoraga): an index of
    /// [`crate::props::PROPS`] (a skinned model) and its joints (world).
    pub puppets: Vec<(u32, [[f32; 3]; JOINTS.len()])>,
    /// For each of `puppets`, as [`Scene::turned`] (the list short: none).
    pub puppets_turned: Vec<Option<Turned>>,
    /// Those whom a stopped time holds, who take the world's colours (15/12): the first of `skeletons` (bit 0), then
    /// each of `puppets` (bit 1 and on).
    pub held: u32,
    /// Models playing a recorded motion of their own (12/12, DRAGON FIST's dragon).
    pub morphs: Vec<crate::morphs::Morph>,
    /// GET_FRAME_COUNT when the scene was read (04/12: which of the title's frames it is; 0 unknown).
    pub frame: u32,
    /// The way to the title's sun (unit) and how much of it reaches them, 0 to 1 (28/12, for the shadows they throw); all
    /// zeros: not known, no shadow.
    pub sun: [f32; 4],
    /// What the effects light round them ([`crate::vfx::lights`]).
    pub lights: Vec<crate::vfx::Light>,
}

/// The joints our models are bound to (scripts/prepare-model.py writes the first 18 into each .vmdl,
/// scripts/import-gta5-ped.py all of them): bone ids, the joaat of GTA V's names, which this title uses (session
/// 2026-12-02_21-37-38_os-gardes). Then six (04/12, GOJO SATORU: the head turning and the wrists bending) are points
/// [`VIRTUAL_METRES`] along a local axis of the head or a hand (see [`virtual_joint`]). Then (04/12, the fingers) each
/// hand's fingers, thumb to little finger, three joints each and a tip (see [`is_tip`]): [`FINGERS`] on.
pub const JOINTS: [(&str, u32); 64] = [
    ("SKEL_Pelvis", 0x8133_DE19),
    ("SKEL_Spine3", 0x2B3F_A955),
    ("SKEL_Neck_1", 0x912C_4DB2),
    ("SKEL_Head", 0x34C5_3E77),
    ("SKEL_R_UpperArm", 0x0295_D8F8),
    ("SKEL_R_Forearm", 0xB409_B89D),
    ("SKEL_R_Hand", 0xB35A_BA83),
    ("SKEL_L_UpperArm", 0),
    ("SKEL_L_Forearm", 0),
    ("SKEL_L_Hand", 0xA49B_BD43),
    ("SKEL_R_Thigh", 0x364E_7F26),
    ("SKEL_R_Calf", 0xD1BD_2D01),
    ("SKEL_R_Foot", 0xAFCE_3373),
    ("SKEL_R_Toe0", 0xC5AE_0503),
    ("SKEL_L_Thigh", 0),
    ("SKEL_L_Calf", 0),
    ("SKEL_L_Foot", 0),
    ("SKEL_L_Toe0", 0),
    ("SKEL_Head+Y", 0),
    ("SKEL_Head+Z", 0),
    ("SKEL_R_Hand+X", 0),
    ("SKEL_R_Hand+Y", 0),
    ("SKEL_L_Hand+X", 0),
    ("SKEL_L_Hand+Y", 0),
    ("SKEL_R_Finger00", 0),
    ("SKEL_R_Finger01", 0),
    ("SKEL_R_Finger02", 0),
    ("SKEL_R_Finger0_Tip", 0),
    ("SKEL_R_Finger10", 0),
    ("SKEL_R_Finger11", 0),
    ("SKEL_R_Finger12", 0),
    ("SKEL_R_Finger1_Tip", 0),
    ("SKEL_R_Finger20", 0),
    ("SKEL_R_Finger21", 0),
    ("SKEL_R_Finger22", 0),
    ("SKEL_R_Finger2_Tip", 0),
    ("SKEL_R_Finger30", 0),
    ("SKEL_R_Finger31", 0),
    ("SKEL_R_Finger32", 0),
    ("SKEL_R_Finger3_Tip", 0),
    ("SKEL_R_Finger40", 0),
    ("SKEL_R_Finger41", 0),
    ("SKEL_R_Finger42", 0),
    ("SKEL_R_Finger4_Tip", 0),
    ("SKEL_L_Finger00", 0),
    ("SKEL_L_Finger01", 0),
    ("SKEL_L_Finger02", 0),
    ("SKEL_L_Finger0_Tip", 0),
    ("SKEL_L_Finger10", 0),
    ("SKEL_L_Finger11", 0),
    ("SKEL_L_Finger12", 0),
    ("SKEL_L_Finger1_Tip", 0),
    ("SKEL_L_Finger20", 0),
    ("SKEL_L_Finger21", 0),
    ("SKEL_L_Finger22", 0),
    ("SKEL_L_Finger2_Tip", 0),
    ("SKEL_L_Finger30", 0),
    ("SKEL_L_Finger31", 0),
    ("SKEL_L_Finger32", 0),
    ("SKEL_L_Finger3_Tip", 0),
    ("SKEL_L_Finger40", 0),
    ("SKEL_L_Finger41", 0),
    ("SKEL_L_Finger42", 0),
    ("SKEL_L_Finger4_Tip", 0),
];

/// The first finger joint of [`JOINTS`] (right thumb's base); the left hand's start [`FINGER_JOINTS`] later.
pub const FINGERS: usize = 24;
/// Finger joints of one hand in [`JOINTS`]: five fingers of three joints and a tip.
pub const FINGER_JOINTS: usize = 20;

/// Whether joint `name` of [`JOINTS`] is a fingertip: no bone of the title's, made by [`complete`] (and by
/// scripts/import-gta5-ped.py) [`VIRTUAL_METRES`] on from the last joint along the finger's last two joints.
pub fn is_tip(name: &str) -> bool {
    name.ends_with("_Tip")
}

/// Index in [`JOINTS`] of joint `k` (0 to 3, 3 the tip) of finger `f` (0 thumb to 4 little finger) of a hand.
pub const fn finger_joint(right: bool, f: usize, k: usize) -> usize {
    FINGERS + if right { 0 } else { FINGER_JOINTS } + f * 4 + k
}

/// A GTA V ped's right-hand finger joints in its hand's frame (x along the hand, y to the thumb's side, z the back of
/// the hand: the palm faces -z), metres, thumb to little finger, three joints each (the Gojo ped's bind pose, the
/// same frame as the title's hand, session 2026-12-04_00-37-06_gojo-sonde). The left hand: z the other way. Used when
/// the title's skeleton has no fingers.
pub const REST_FINGERS: [[[f32; 3]; 3]; 5] = [
    [[0.026, 0.023, -0.001], [0.072, 0.050, -0.016], [0.106, 0.058, -0.026]],
    [[0.107, 0.029, 0.021], [0.154, 0.030, 0.015], [0.173, 0.031, 0.001]],
    [[0.106, 0.005, 0.023], [0.155, 0.003, 0.006], [0.180, 0.004, -0.016]],
    [[0.100, -0.018, 0.013], [0.143, -0.023, 0.002], [0.165, -0.023, -0.019]],
    [[0.094, -0.034, -0.002], [0.131, -0.043, -0.006], [0.147, -0.040, -0.021]],
];

/// How far along its bone's local axis a virtual joint of [`JOINTS`] is, metres.
pub const VIRTUAL_METRES: f32 = 0.1;

/// A virtual joint's bone and local axis (0 x, 1 y, 2 z): `"SKEL_Head+Y"` is the point 10 cm along the head bone's
/// local y. Read in the title with GET_PED_BONE_COORDS (an offset in the bone's frame), in a GTA V ped's skeleton from
/// its bind rotations. Session 2026-12-04_00-37-06_gojo-sonde: the title's head and hand bones have the same local axes
/// as a GTA V ped's (head: x up the neck, y forward, z to its left; hands: x along the forearm, y forward, z outward on
/// the right hand and inward on the left), so the same points on both skeletons give the bone's own turn.
pub fn virtual_joint(name: &str) -> Option<(&str, usize)> {
    let (bone, axis) = name.split_once('+')?;
    Some((bone, ["X", "Y", "Z"].iter().position(|a| *a == axis)?))
}

/// A bone's id: the joaat of its name (lower case), as this title's skeletons key them.
pub const fn joaat(name: &str) -> u32 {
    let b = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < b.len() {
        h = h.wrapping_add(b[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The id of joint `i` of [`JOINTS`].
pub const fn joint_id(i: usize) -> u32 {
    joaat(JOINTS[i].0)
}

/// Other names tried for each joint of [`JOINTS`], in order, when its own is not in the title's skeleton (session
/// 2026-12-02_22-20-09_michael-garde: head, pelvis and hands are found, the 18 together are not).
pub const OTHER_NAMES: [&[&str]; JOINTS.len()] = [
    &["SKEL_Pelvis1", "SKEL_PelvisRoot"],
    &["SKEL_Spine2", "SKEL_Spine_3", "spine_03", "SKEL_Spine1"],
    &["SKEL_Neck1", "SKEL_Neck_2", "SKEL_Neck", "neck_01"],
    &["IK_Head"],
    &["SKEL_R_Upper_Arm", "upperarm_r", "SKEL_R_Arm"],
    &["SKEL_R_LowerArm", "lowerarm_r", "MH_R_Elbow"],
    &["IK_R_Hand", "PH_R_Hand"],
    &["SKEL_L_Upper_Arm", "upperarm_l", "SKEL_L_Arm"],
    &["SKEL_L_LowerArm", "lowerarm_l", "MH_L_Elbow"],
    &["IK_L_Hand", "PH_L_Hand"],
    &["SKEL_R_UpperLeg", "thigh_r"],
    &["SKEL_R_LowerLeg", "SKEL_R_Knee", "calf_r", "MH_R_Knee"],
    &["IK_R_Foot", "PH_R_Foot", "foot_r"],
    &["SKEL_R_Toe", "SKEL_R_Toe1", "ball_r"],
    &["SKEL_L_UpperLeg", "thigh_l"],
    &["SKEL_L_LowerLeg", "SKEL_L_Knee", "calf_l", "MH_L_Knee"],
    &["IK_L_Foot", "PH_L_Foot", "foot_l"],
    &["SKEL_L_Toe", "SKEL_L_Toe1", "ball_l"],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
];

/// More names looked for once per guard, only to report which the title's skeleton has (04/12: finger knuckles and
/// face points, candidates for orienting the hands and the head).
pub const PROBED: &[&str] = &[
    "SKEL_ROOT", "SKEL_Spine_Root", "SKEL_Spine0", "SKEL_R_Clavicle", "SKEL_L_Clavicle", "RB_R_ArmRoll",
    "RB_R_ForeArmRoll", "RB_R_ThighRoll", "RB_Neck_1", "SKEL_R_Finger00", "SKEL_R_Finger12", "FACIAL_facialRoot",
    "IK_Root", "SKEL_Pelvis_Root", "SKEL_R_Finger01", "SKEL_R_Finger10", "SKEL_R_Finger20", "SKEL_R_Finger30",
    "SKEL_R_Finger40", "SKEL_L_Finger00", "SKEL_L_Finger01", "SKEL_L_Finger10", "SKEL_L_Finger20", "SKEL_L_Finger40",
    "FB_L_Eye", "FB_R_Eye", "FB_Jaw", "FB_Brow_Centre", "FB_UpperLipRoot", "FB_L_Eye_000", "FB_R_Eye_000",
    "FB_Jaw_000", "FB_Brow_Centre_000", "FB_UpperLipRoot_000", "FB_L_Brow_Out_000", "FB_R_Brow_Out_000", "IK_Head",
    "FB_L_Lid_Upper_000", "FB_R_Lid_Upper_000", "FB_LowerLipRoot_000", "FB_Tongue_000", "PH_R_Hand", "IK_R_Hand",
];

/// The fourth bone of the index to the little finger, right hand then left, looked for in the title's skeleton by
/// [`fingers_from_title`]'s caller (names after GTA V's, not seen yet: none had, the joint is made up).
pub const DISTAL_NAMES: [&str; 8] = [
    "SKEL_R_Finger13", "SKEL_R_Finger23", "SKEL_R_Finger33", "SKEL_R_Finger43",
    "SKEL_L_Finger13", "SKEL_L_Finger23", "SKEL_L_Finger33", "SKEL_L_Finger43",
];

/// The title's fingers in [`JOINTS`]' sense (06/12, the player: "trouve un moyen pour rendre les doigts bien"). The
/// title's index to little finger have a bone more than GTA V's: its `SKEL_R_Finger10` is the palm's base, 1 to 3 cm
/// from the wrist, `Finger11` the knuckle (8 to 9.5 cm), `Finger12` the second joint (bones 333 to 335 for the index,
/// then five not named after GTA V's; the guard's skeleton of 06/12 03:42). GTA V's, ours, our models' and our hand
/// signs' `Finger10` is the knuckle: read as they were, our models' fingers began inside the palm and the signs bent
/// the palm. When a hand's four fingers start within 5 cm of its joint and run more than 5.5 cm to the next, each is
/// moved down a bone: the knuckle, the second joint, then the third (`distal`, [`DISTAL_NAMES`]' bones, when had; else
/// on along the second bone, 0.55 of its length); its tip is left to [`complete`]. The thumb is the same in both. Which
/// hands were moved (right, left).
pub fn fingers_from_title(skeleton: &mut [[f32; 3]; JOINTS.len()], distal: [[Option<[f32; 3]>; 4]; 2]) -> [bool; 2] {
    let dist = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let found = |a: [f32; 3]| a.iter().all(|v| v.is_finite());
    let mut moved = [false; 2];
    for (h, right) in [(0usize, true), (1, false)] {
        let hand = skeleton[if right { 6 } else { 9 }];
        if !found(hand) {
            continue;
        }
        let palm_base = (1..5).all(|f| {
            let (a, b, c) = (skeleton[finger_joint(right, f, 0)], skeleton[finger_joint(right, f, 1)], skeleton[finger_joint(right, f, 2)]);
            found(a) && found(b) && found(c) && dist(a, hand) < 0.05 && dist(b, a) > 0.055
        });
        if !palm_base {
            continue;
        }
        for f in 1..5 {
            let (b, c) = (skeleton[finger_joint(right, f, 1)], skeleton[finger_joint(right, f, 2)]);
            let third = distal[h][f - 1].filter(|d| found(*d)).unwrap_or_else(|| [0, 1, 2].map(|k| c[k] + (c[k] - b[k]) * 0.55));
            skeleton[finger_joint(right, f, 0)] = b;
            skeleton[finger_joint(right, f, 1)] = c;
            skeleton[finger_joint(right, f, 2)] = third;
            skeleton[finger_joint(right, f, 3)] = [f32::NAN; 3];
        }
        moved[h] = true;
    }
    moved
}

/// Joints of [`JOINTS`] that must be found in the title's skeleton: pelvis, head and both hands (all four seen in
/// session 2026-12-02_21-37-38_os-gardes). The others are made up from the found ones when missing (see [`complete`]).
pub const NEEDED: [usize; 4] = [0, 3, 6, 9];

/// Fills the joints of `skeleton` that are NaN from the found ones; false when one of [`NEEDED`] is missing or no
/// side-to-side direction can be had; else the joints made up, as a bit mask.
pub fn complete(skeleton: &mut [[f32; 3]; JOINTS.len()]) -> Option<u64> {
    let found = |j: &[f32; 3]| j[0].is_finite();
    if NEEDED.iter().any(|&i| !found(&skeleton[i])) {
        return None;
    }
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let add = |a: [f32; 3], d: [f32; 3], s: f32| [a[0] + d[0] * s, a[1] + d[1] * s, a[2] + d[2] * s];
    // The guard's right, flat: from the thighs, else the feet, else the hands (right minus left).
    let right = [(10, 14), (12, 16), (6, 9)].iter().find_map(|&(r, l)| {
        if !(found(&skeleton[r]) && found(&skeleton[l])) {
            return None;
        }
        let d = sub(skeleton[r], skeleton[l]);
        let n = (d[0] * d[0] + d[1] * d[1]).sqrt();
        (n > 0.05).then(|| [d[0] / n, d[1] / n, 0.0])
    })?;
    // Facing: yaw 0 looks along +y with +x to its right, so forward is right turned a quarter to the left.
    let forward = [-right[1], right[0], 0.0];
    let mut made = 0u64;
    let mut fill = |s: &mut [[f32; 3]; JOINTS.len()], i: usize, at: [f32; 3]| {
        if !s[i][0].is_finite() {
            s[i] = at;
            made |= 1 << i;
        }
    };
    let (pelvis, head) = (skeleton[0], skeleton[3]);
    fill(skeleton, 2, lerp(pelvis, head, 0.88));
    fill(skeleton, 1, lerp(pelvis, head, 0.62));
    let (spine, neck) = (skeleton[1], skeleton[2]);
    let shoulders = lerp(spine, neck, 0.6);
    for (side, upper, fore, hand, thigh, calf, foot, toe) in [(1.0, 4, 5, 6, 10, 11, 12, 13), (-1.0, 7, 8, 9, 14, 15, 16, 17)] {
        // A foot not found stands under its hip, a bit under a metre below the pelvis (legs then stay still).
        fill(skeleton, foot, add(add(pelvis, right, 0.12 * side), [0.0, 0.0, 1.0], -0.90));
        fill(skeleton, upper, add(shoulders, right, 0.18 * side));
        fill(skeleton, fore, lerp(skeleton[upper], skeleton[hand], 0.5));
        fill(skeleton, thigh, add(add(pelvis, right, 0.10 * side), [0.0, 0.0, 1.0], -0.05));
        fill(skeleton, calf, lerp(skeleton[thigh], skeleton[foot], 0.5));
        fill(skeleton, toe, add(add(skeleton[foot], forward, 0.12), [0.0, 0.0, 1.0], -0.06));
    }
    // Virtual joints not had: the head looking ahead, the hands straight along their forearms, palms facing back
    // (the hand is then as stiff as before 04/12).
    let v = VIRTUAL_METRES;
    fill(skeleton, 18, add(head, forward, v));
    fill(skeleton, 19, add(head, right, -v));
    for (hand, fore, along, flat) in [(6, 5, 20, 21), (9, 8, 22, 23)] {
        let d = sub(skeleton[hand], skeleton[fore]);
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-3);
        fill(skeleton, along, add(skeleton[hand], d, v / n));
        fill(skeleton, flat, add(skeleton[hand], forward, v));
    }
    // Fingers not had: a GTA V ped's at rest in the hand's frame; each tip on along its finger's last bone.
    for right in [true, false] {
        let Some((o, [x, y, z])) = hand_frame(skeleton, right) else { continue };
        let flip = if right { 1.0 } else { -1.0 };
        for f in 0..5 {
            for k in 0..3 {
                let r = REST_FINGERS[f][k];
                fill(skeleton, finger_joint(right, f, k), [0, 1, 2].map(|c| o[c] + x[c] * r[0] + y[c] * r[1] + z[c] * r[2] * flip));
            }
            let (a, b) = (skeleton[finger_joint(right, f, 1)], skeleton[finger_joint(right, f, 2)]);
            let d = sub(b, a);
            let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-4);
            fill(skeleton, finger_joint(right, f, 3), add(b, d, v / n));
        }
    }
    Some(made)
}

/// The last scenes written, newest last, each with when it was written and its pass number.
static SCENES: Mutex<Scenes> = Mutex::new(Scenes { kept: std::collections::VecDeque::new(), passes: 0, at_last_draw: 0, drawn: 0, tags: Tags::new(), stats: Stats::new() });

struct Scenes {
    kept: std::collections::VecDeque<Kept>,
    /// The title's frames written since the start (a scene whose frame is unknown counts for one).
    passes: u64,
    /// `passes` when [`current`] last answered.
    at_last_draw: u64,
    /// The pass [`peek`] last answered with (its number in `passes`).
    drawn: u64,
    tags: Tags,
    stats: Stats,
}

/// One of the title's frames: its last scene, and the camera its first one read.
///
/// The scripts' passes of a frame do not all see the same thing (the player's session of 13/12, his character 1.5 times
/// larger for one picture, several times a second, in fast flight at 32 m/s): most run once the title has moved its
/// characters and before it moves its camera, some after both. The first camera of a frame is always the frame before's;
/// the last one was sometimes the frame's own, a step ahead of the joints it was drawn with.
struct Kept {
    at: Instant,
    scene: Scene,
    first: Eye,
    /// The camera, the body, moved between two passes of this frame.
    eye_moved: bool,
    body_moved: bool,
}

/// A scene's camera alone.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Eye {
    frame: u32,
    camera: [f32; 3],
    rotation: [f32; 3],
    fov: f32,
    near: f32,
}

impl Eye {
    fn of(s: &Scene) -> Eye {
        Eye { frame: s.frame, camera: s.camera, rotation: s.rotation, fov: s.fov, near: s.near }
    }
}

/// What [`peek`] answered, summed and logged every 5 s while the models are drawn (05/12: GOJO still shook under Darner
/// with the cuts handled; these say whether the jitter tells the pictures' frames there, and how far back they are).
struct Stats {
    since: Option<Instant>,
    pictures: u32,
    /// The jitter told a frame; that frame was among the kept scenes; the frame after the newest was guessed.
    told: u32,
    found: u32,
    guessed: u32,
    /// Neither: [`pick`] (the delay after the newest).
    fallback: u32,
    /// Frames between the newest scene and the one drawn, summed, and the most.
    behind: i64,
    behind_most: i32,
    /// Pictures whose jitter was (0, 0).
    no_jitter: u32,
    /// Distinct scenes written; frames whose camera, whose body, moved between two of their passes.
    scenes: u32,
    eye_moved: u32,
    body_moved: u32,
    /// Pictures drawn with the camera of the scene [`camera_lead`] frames after their joints' scene; with that camera
    /// guessed, its pass not written yet.
    camera_next: u32,
    camera_guessed: u32,
}

impl Stats {
    const fn new() -> Stats {
        Stats { since: None, pictures: 0, told: 0, found: 0, guessed: 0, fallback: 0, behind: 0, behind_most: 0, no_jitter: 0, scenes: 0, eye_moved: 0, body_moved: 0, camera_next: 0, camera_guessed: 0 }
    }
}

/// How many of the title's frames are kept: [`delay`] at most for [`pick`], and those of the last few pictures for
/// [`Tags`]. Frames and not scenes since 13/12: with an aura, sparks and a camera that moves, a frame has up to thirty
/// scenes (3 000 to 4 000 for 150 pictures in the player's session) and a single one pushed out those still to be drawn.
/// 32 since 05/12: the scenes are taken where the pictures are drawn, a frame or two after they were recorded.
const KEPT: usize = 32;

/// Which of the title's frames a picture shows, told by its camera jitter (04/12). The upscaling's jitter goes round a
/// fixed cycle (18 values at 1280x720 to 1080p: FidelityFX's 8 x scale squared) driven by the title's frame count:
/// in the gojo-up trace (2026-12-04_02-19-44) (cycle index - GET_FRAME_COUNT) mod 18 was the same for 96 % of the
/// pictures, and in the other 4 % the scene drawn was a frame behind the picture: a hitch about once a second, the
/// trembling the player saw. Each jitter seen is counted with the newest scene's frame count modulo the cycle (the
/// number of jitters seen); once each is known, the scene drawn is the newest of the frame the jitter says.
///
/// Each jitter keeps its last [`Tags::HISTORY`] votes only (05/12, session 2026-12-05_01-27-00_jeu): the jitter's
/// cycle and the frame count can slip against each other (a teleport's loading: frames counted without pictures, or
/// pictures without the scripts' frames), and with every vote since the start kept, minutes of old votes held the old
/// residue against the new one; the scene drawn was then frames off the picture: the model, the orbs and the scorch
/// marks shook as the camera moved and slid off a car's seat as it sped up. A cut ([`is_cut`]) also starts them again.
struct Tags {
    /// Each jitter (thousandths of a render pixel) and its last votes (frame count modulo the cycle), oldest first.
    keys: Vec<((i32, i32), Vec<u32>)>,
    /// Votes since the cycle's length last changed.
    votes: u64,
}

impl Tags {
    /// The votes each jitter keeps: a slip is taken after three cycles of the new residue (a second or so).
    const HISTORY: usize = 5;

    const fn new() -> Tags {
        Tags { keys: Vec::new(), votes: 0 }
    }

    /// The frame count modulo the cycle (and the cycle) the picture of jitter `key` shows, learning from `newest` (the
    /// newest scene's frame count); None while unsure.
    fn learn(&mut self, key: (i32, i32), newest: u32) -> Option<(u32, u32)> {
        if self.keys.len() > 128 {
            // No cycle (a jitter that never comes back): left to `pick`.
            return None;
        }
        if !self.keys.iter().any(|k| k.0 == key) {
            // A new value: the cycle is longer than thought, the votes taken modulo the old length are void.
            self.keys.push((key, Vec::new()));
            for k in &mut self.keys {
                k.1.clear();
            }
            self.votes = 0;
        }
        let cycle = self.keys.len() as u32;
        let residue = newest % cycle;
        let votes = &mut self.keys.iter_mut().find(|k| k.0 == key)?.1;
        if votes.len() == Self::HISTORY {
            votes.remove(0);
        }
        votes.push(residue);
        self.votes += 1;
        if cycle < 4 || self.votes < 4 * cycle as u64 {
            return None;
        }
        let total = votes.len() as u32;
        let count = |r: u32| votes.iter().filter(|&&v| v == r).count() as u32;
        let best = votes.iter().copied().max_by_key(|&r| (count(r), r))?;
        let n = count(best);
        (n >= 3 && n * 10 >= total * 6).then_some((best, cycle))
    }
}

/// `LARP_MOD_MODELS_DELAY` (passes, 0 to 3, default 1): how many script passes older than the newest the scene
/// drawn is. The scripts' pass runs ahead of the picture presented (the title builds a frame's commands after its
/// update, while the next update runs): drawn with the newest pass, our model led the guard when the camera moved
/// (session 2026-12-02_22-27-32_michael-garde2, second screenshot).
pub fn delay() -> usize {
    static DELAY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *DELAY.get_or_init(|| std::env::var("LARP_MOD_MODELS_DELAY").ok().and_then(|v| v.parse().ok()).unwrap_or(1).min(KEPT - 1))
}

/// `LARP_MOD_MODELS_FRAME_BACK` (0 to 3, default 1): how many of the title's frames before the one [`Tags`] tell the
/// scene drawn is. The tags learn the jitter against the newest scene when the picture is recorded, which says nothing
/// of a steady offset: with 0 (05/12, session 2026-12-05_02-31-15_jeu: told for nearly every picture, the newest scene
/// drawn, and 5 to 15 % of the pictures a frame guessed ahead of it) GOJO drove about a metre ahead of his car (a frame
/// at 20 frames a second) and shook with the guesses, as the newest pass had led the guard on 02/12 ([`delay`]).
pub fn frame_back() -> u32 {
    static BACK: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BACK.get_or_init(|| std::env::var("LARP_MOD_MODELS_FRAME_BACK").ok().and_then(|v| v.parse().ok()).unwrap_or(1).min(3))
}

/// `LARP_MOD_MODELS_CAMERA_LEAD` (0 to 2, default 1): the camera our models are drawn with is the one read at the
/// scripts' pass this many frames after the pass that read their joints. The scripts' pass runs once the title has
/// moved its characters but before it moves its camera: GET_FINAL_RENDERED_CAM_* there give the camera of the frame
/// before, while the bones are this frame's. A scene thus held the joints of frame n and the camera of frame n - 1
/// (05/12, sessions 2026-12-05_02-31-15_jeu and 03-15-02_jeu: with FRAME_BACK 0 the joints a frame ahead of the
/// picture, with 1 the camera a frame behind it; GOJO drove about a metre ahead of his car either way, still at rest
/// and shaking as the frame time varied while walking). 0: each scene's own camera, as before.
pub fn camera_lead() -> u32 {
    static LEAD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *LEAD.get_or_init(|| std::env::var("LARP_MOD_MODELS_CAMERA_LEAD").ok().and_then(|v| v.parse().ok()).unwrap_or(1).min(2))
}

/// The residue `back` frames before `residue` in a cycle of `cycle`.
fn frames_before(residue: u32, cycle: u32, back: u32) -> u32 {
    (residue + cycle - back % cycle) % cycle
}

/// `LARP_MOD_MODELS_JITTER_TAG=0` turns [`Tags`] off (the scene drawn by [`pick`] alone, as before 04/12).
fn tagged() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_MOD_MODELS_JITTER_TAG").map_or(true, |v| v != "0"))
}

/// Whether our models are drawn (`LARP_MOD_MODELS=1`), read once.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_MOD_MODELS").is_ok_and(|v| v == "1"))
}

/// The game adapter's scene of this pass. The scripts' passes run several times a frame (session
/// 2026-12-03_20-09-50_michael-scene: three or more between most presents) and read the same frame then: a scene equal
/// to the newest only makes it fresh again, another of the same frame takes its place ([`Kept`]), so that those kept,
/// [`delay`] and the count of passes are the title's frames.
pub fn set(scene: Scene) {
    SCENES.lock().unwrap_or_else(|e| e.into_inner()).put(scene);
}

impl Scenes {
    fn put(&mut self, scene: Scene) {
        let newest = self.kept.back_mut();
        if let Some(k) = newest {
            if k.scene == scene {
                k.at = Instant::now();
                return;
            }
            if is_cut(&k.scene, &scene) {
                tracing::info!(from = ?k.scene.camera, to = ?scene.camera, frame_from = k.scene.frame, frame_to = scene.frame, "mod menu: a cut (a teleport, a jump of the camera or of the frame count): the frame each picture shows is learnt again");
                self.tags = Tags::new();
            }
        }
        if traced() {
            let pelvis = scene.skeletons.first().map_or([f32::NAN; 3], |k| k[0]);
            tracing::info!(target: "darner::modtrace", seq = self.passes + 1, frame = scene.frame, us = since_start_us(), camera = ?scene.camera, yaw = scene.rotation[2], pitch = scene.rotation[0], ?pelvis, "set");
        }
        self.stats.scenes += 1;
        if let Some(k) = self.kept.back_mut().filter(|k| scene.frame != 0 && k.scene.frame == scene.frame) {
            // Another pass of the same frame: its scene is the newest, its camera stays the first.
            let off = |a: &[f32; 3], b: &[f32; 3]| (0..3).any(|i| (a[i] - b[i]).abs() > 0.01);
            if !k.eye_moved && off(&k.first.camera, &scene.camera) {
                k.eye_moved = true;
                self.stats.eye_moved += 1;
            }
            if !k.body_moved && k.scene.skeletons.first().zip(scene.skeletons.first()).is_some_and(|(a, b)| off(&a[0], &b[0])) {
                k.body_moved = true;
                self.stats.body_moved += 1;
            }
            (k.at, k.scene) = (Instant::now(), scene);
            return;
        }
        if self.kept.len() == KEPT {
            self.kept.pop_front();
        }
        self.kept.push_back(Kept { at: Instant::now(), first: Eye::of(&scene), scene, eye_moved: false, body_moved: false });
        self.passes += 1;
    }
}

/// The camera moving more than this between two of the scripts' frames is a cut (a teleport, a scripted camera): the
/// fastest vehicles move a few metres between frames at 20 frames a second.
const CUT_METRES: f32 = 50.0;

/// The frame count moving on by more than this between two scenes written is a cut too (a loading).
const CUT_FRAMES: u32 = 60;

/// Whether `after` follows `before` across a cut ([`CUT_METRES`], [`CUT_FRAMES`], or the frame count going back).
fn is_cut(before: &Scene, after: &Scene) -> bool {
    let moved = (0..3).map(|i| (after.camera[i] - before.camera[i]).powi(2)).sum::<f32>().sqrt();
    let frames = before.frame != 0 && after.frame != 0 && after.frame.wrapping_sub(before.frame) > CUT_FRAMES;
    moved > CUT_METRES || frames
}

/// `LARP_MOD_MODELS_TRACE=1` (diagnostic, off by default): each distinct scene written and each scene drawn in the
/// title's scene are logged (target `darner::modtrace`) with their pass number and time, to see which pass each
/// picture draws.
pub fn traced() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_MOD_MODELS_TRACE").is_ok_and(|v| v == "1"))
}

/// Microseconds since the first call (the trace's clock).
pub fn since_start_us() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// The scene to draw: the one [`delay`] passes older than the newest (or the oldest kept), if the newest is fresh
/// and the one drawn has something to draw. Also how many passes were written since the last answer.
pub fn current() -> Option<(Scene, u64)> {
    let mut s = SCENES.lock().unwrap_or_else(|e| e.into_inner());
    if s.kept.back()?.at.elapsed() >= FRESH {
        return None;
    }
    let back = delay().min(s.kept.len() - 1);
    let scene = s.kept[s.kept.len() - 1 - back].scene.clone();
    let since = s.passes - s.at_last_draw;
    s.at_last_draw = s.passes;
    (!(scene.marks.is_empty() && scene.skeletons.is_empty()) && scene.fov > 1.0 && scene.fov < 170.0).then_some((scene, since))
}

/// The scene [`current`] would draw, without counting it as drawn (the drawing in the title's scene, before its
/// upscaling, reads it this way; the count of passes between presents stays the present's).
///
/// Each call is one picture: the pass drawn moves on by one from the last answer whenever it can (between [`delay`]
/// passes before the newest and the newest). The scripts' next pass sometimes runs only after the picture is drawn
/// (session 2026-12-04_01-17-20_gojo-trace: 22 pictures in 511 while walking): taken as "the newest minus the delay",
/// the same pass was drawn twice, the model stopping for a picture then jumping two, a shake while moving.
/// `jitter`: the upscaling's camera jitter for this picture (render pixels). [`identify`] then [`resolve`] at once.
pub fn peek(jitter: [f32; 2]) -> Option<Scene> {
    resolve(identify(jitter))
}

/// What a picture shows: found where the title records it ([`identify`]), drawn later ([`resolve`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// The title's frame (GET_FRAME_COUNT) whose joints the picture shows, when the jitter told it.
    pub frame: Option<u32>,
    /// The upscaling's camera jitter (render pixels).
    pub jitter: [f32; 2],
}

/// The jitter key of a picture (thousandths of a render pixel).
fn jitter_key(jitter: [f32; 2]) -> (i32, i32) {
    ((jitter[0] * 1000.0).round() as i32, (jitter[1] * 1000.0).round() as i32)
}

/// Which of the title's frames a picture shows, from its jitter, as the title records it: the [`Tags`] learn each
/// jitter against the newest scene there; the picture shows the joints of [`frame_back`] frames before that one. Only
/// the frame's number is kept: its scene, and the next frame's for the camera ([`camera_lead`]), are taken where the
/// picture is drawn ([`resolve`]), later (05/12, session 2026-12-05_12-41-25_jeu: chosen here, a picture in five on
/// some stretches had its frame or the next one not written yet; drawn with the camera of the frame before, GOJO
/// jumped onto the bonnet for a frame and back).
pub fn identify(jitter: [f32; 2]) -> Shown {
    let mut s = SCENES.lock().unwrap_or_else(|e| e.into_inner());
    let newest = s.kept.back().filter(|k| k.at.elapsed() < FRESH).map_or(0, |k| k.scene.frame);
    // (0, 0) is one of the cycle's values (18 at 1280x720 to 1080p, session 2026-12-04_02-26-42_gojo-up2: left out,
    // the cycle was taken for 17 long and never told anything); with no jitter at all, every key is (0, 0) and the
    // cycle of 1 tells nothing either.
    let told = (newest != 0 && tagged()).then(|| s.tags.learn(jitter_key(jitter), newest)).flatten();
    s.stats.told += u32::from(told.is_some());
    let frame = told.map(|(residue, cycle)| frame_of(frames_before(residue, cycle, frame_back()), cycle, newest));
    Shown { frame, jitter }
}

/// The latest frame at most one after `newest` whose residue in a cycle of `cycle` is `residue`.
fn frame_of(residue: u32, cycle: u32, newest: u32) -> u32 {
    let next = newest.wrapping_add(1);
    next.wrapping_sub((next % cycle + cycle - residue % cycle) % cycle)
}

/// The scene a picture draws, where it is drawn: the joints of the frame it shows (the newest pass of it), with the
/// camera read [`camera_lead`] frames after ([`camera_for`]). The frame not written yet (the one after the newest):
/// guessed from the last step ([`ahead_of`]). No frame told: [`pick`] (the delay after the newest).
pub fn resolve(shown: Shown) -> Option<Scene> {
    SCENES.lock().unwrap_or_else(|e| e.into_inner()).drawn_for(shown)
}

impl Scenes {
    fn drawn_for(&mut self, shown: Shown) -> Option<Scene> {
        let s = self;
        let age = s.kept.back()?.at.elapsed();
        if age >= FRESH {
            return None;
        }
        let newest_frame = s.kept.back()?.scene.frame;
        let len = s.kept.len();
        let found = shown.frame.and_then(|f| s.kept.iter().rposition(|k| k.scene.frame == f));
        let guessed = match shown.frame {
            Some(f) if found.is_none() && f == newest_frame.wrapping_add(1) => {
                let before = s.kept.iter().rev().find(|k| k.scene.frame == newest_frame.wrapping_sub(1));
                before.and_then(|b| ahead_of(&b.scene, &s.kept[len - 1].scene))
            }
            _ => None,
        };
        let back = match (found, &guessed) {
            (Some(i), _) => len - 1 - i,
            (None, Some(_)) => 0,
            // The picture's own frame is not kept (a quarter of them in the player's session of 11/12: what stands still
            // shook whenever the view moved): the kept scene of the nearest frame, not one picked by the delay.
            (None, None) => match shown.frame.filter(|f| *f != 0) {
                Some(f) => {
                    let near = s.kept.iter().enumerate().filter(|k| k.1.scene.frame != 0).min_by_key(|k| (i64::from(k.1.scene.frame) - i64::from(f)).abs());
                    near.map_or_else(|| pick(s.passes, len.min(delay() + 1), delay(), s.drawn), |k| len - 1 - k.0)
                }
                None => pick(s.passes, len.min(delay() + 1), delay(), s.drawn),
            },
        };
        s.drawn = s.passes - back as u64;
        let was_guessed = guessed.is_some();
        let mut scene = match guessed {
            Some(g) => g,
            None => s.kept[len - 1 - back].scene.clone(),
        };
        let lead = camera_lead();
        let camera = if lead == 0 || scene.frame == 0 { None } else { camera_for(s.kept.iter().rev().map(|k| &k.first), scene.frame.wrapping_add(lead)) };
        let (camera_next, camera_guessed) = match camera {
            Some((c, guessed)) => {
                (scene.camera, scene.rotation, scene.fov, scene.near) = (c.camera, c.rotation, c.fov, c.near);
                (!guessed, guessed)
            }
            None => (false, false),
        };
        {
            let (keys, votes) = (s.tags.keys.len(), s.tags.votes);
            let drawn_frame = scene.frame;
            let st = &mut s.stats;
            let since = *st.since.get_or_insert_with(Instant::now);
            st.pictures += 1;
            st.found += u32::from(found.is_some());
            st.guessed += u32::from(was_guessed);
            st.fallback += u32::from(!was_guessed && found.is_none());
            st.no_jitter += u32::from(jitter_key(shown.jitter) == (0, 0));
            // Frames the scene drawn is behind the newest where it is drawn (-1: guessed ahead of it).
            let behind = if drawn_frame == 0 || newest_frame == 0 { 0 } else { newest_frame.wrapping_sub(drawn_frame) as i32 };
            st.behind += i64::from(behind);
            st.behind_most = st.behind_most.max(behind);
            st.camera_next += u32::from(camera_next);
            st.camera_guessed += u32::from(camera_guessed);
            if since.elapsed() >= Duration::from_secs(5) {
                tracing::info!(
                    pictures = st.pictures,
                    told = st.told,
                    found = st.found,
                    guessed = st.guessed,
                    fallback = st.fallback,
                    no_jitter = st.no_jitter,
                    cycle = keys,
                    votes,
                    scenes = st.scenes,
                    eye_moved = st.eye_moved,
                    body_moved = st.body_moved,
                    behind_mean = st.behind as f32 / st.pictures.max(1) as f32,
                    frame_back = frame_back(),
                    behind_most = st.behind_most,
                    camera_next = st.camera_next,
                    camera_guessed = st.camera_guessed,
                    camera_lead = lead,
                    "mod menu: our models' frames, last 5 s (told: the jitter said which frame; found: kept where drawn; guessed: one ahead; fallback: the delay; camera_next: the camera read at the next frame's pass; camera_guessed: that pass not written yet; eye_moved, body_moved: frames whose passes saw two of them)"
                );
                *st = Stats::new();
            }
        }
        if traced() {
            tracing::info!(target: "darner::modtrace", seq = s.passes - back as u64, newest = s.passes, newest_age_us = age.as_micros() as u64, us = since_start_us(), frame = scene.frame, newest_frame, jx = shown.jitter[0], jy = shown.jitter[1], told = shown.frame.is_some(), found = found.is_some(), guessed = was_guessed, camera_next, camera_guessed, "draw");
        }
        (!(scene.skeletons.is_empty() && scene.orbs.is_empty() && scene.cards.is_empty() && scene.morphs.is_empty()) && scene.fov > 1.0 && scene.fov < 170.0).then_some(scene)
    }
}

/// The camera read at frame `wanted`'s pass, from `kept` (newest first, each frame's first): that pass's own (false), or the
/// next one's had the count skipped it (the first read after the joints is theirs, whatever its number); else, when `wanted`
/// is one or two frames after the newest, the newest's moved on by the step from the frame before it (true); None
/// without either (or across a cut: more than 3 m or 0.5 rad a frame).
fn camera_for<'a>(kept: impl Iterator<Item = &'a Eye> + Clone, wanted: u32) -> Option<(Eye, bool)> {
    if let Some(k) = kept.clone().filter(|k| k.frame != 0 && k.frame.wrapping_sub(wanted) <= 2).last() {
        return Some((*k, false));
    }
    let mut it = kept;
    let last = it.next()?;
    let ahead = wanted.wrapping_sub(last.frame);
    if last.frame == 0 || !(1..=2).contains(&ahead) {
        return None;
    }
    let before = it.find(|k| k.frame == last.frame.wrapping_sub(1))?;
    let wrap = |a: f32| (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let moved: f32 = (0..3).map(|i| (last.camera[i] - before.camera[i]).powi(2)).sum::<f32>().sqrt();
    let turned = (0..3).map(|i| wrap(last.rotation[i] - before.rotation[i]).abs()).fold(0.0f32, f32::max);
    if !(moved < 3.0 && turned < 0.5) {
        return None;
    }
    let n = ahead as f32;
    let mut c = *last;
    for i in 0..3 {
        c.camera[i] += n * (last.camera[i] - before.camera[i]);
        c.rotation[i] += n * wrap(last.rotation[i] - before.rotation[i]);
    }
    c.frame = wanted;
    Some((c, true))
}

/// The frame after `last`, guessed from the step `before` → `last` (camera, its angles, each joint and each orb's
/// centre moved on by the same step); None unless they are consecutive frames with the same characters and orbs and a
/// small step (no cut: camera under 3 m, angles under 0.5 rad).
fn ahead_of(before: &Scene, last: &Scene) -> Option<Scene> {
    if before.frame == 0 || last.frame != before.frame.wrapping_add(1) || before.skeletons.len() != last.skeletons.len() || before.orbs.len() != last.orbs.len() {
        return None;
    }
    let step = |a: f32, b: f32| b - a;
    let wrap = |a: f32| (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let moved: f32 = (0..3).map(|i| step(before.camera[i], last.camera[i]).powi(2)).sum::<f32>().sqrt();
    let turned = (0..3).map(|i| wrap(step(before.rotation[i], last.rotation[i])).abs()).fold(0.0f32, f32::max);
    if !(moved < 3.0 && turned < 0.5) {
        return None;
    }
    let mut next = last.clone();
    next.frame = last.frame.wrapping_add(1);
    for i in 0..3 {
        next.camera[i] += step(before.camera[i], last.camera[i]);
        next.rotation[i] += wrap(step(before.rotation[i], last.rotation[i]));
    }
    for (n, b) in next.skeletons.iter_mut().zip(&before.skeletons) {
        for (j, bj) in n.iter_mut().zip(b) {
            for i in 0..3 {
                let d = j[i] - bj[i];
                // A joint lost or found between the two (NaN) stays as last seen.
                if d.is_finite() && d.abs() < 3.0 {
                    j[i] += d;
                }
            }
        }
    }
    for (n, b) in next.turned.iter_mut().zip(&before.turned) {
        let (Some(n), Some(b)) = (n, b) else { continue };
        for i in 0..3 {
            let d = n.root[i] - b.root[i];
            if d.is_finite() && d.abs() < 3.0 {
                n.root[i] += d;
            }
        }
        for (q, was) in n.rotations.iter_mut().zip(&b.rotations) {
            // The same step again; a bone turned far in a frame (another clip begun) stays as last seen.
            if crate::skel::angle(*was, *q) < 40.0 {
                *q = crate::skel::normalize(crate::skel::mul(crate::skel::mul(*q, crate::skel::conj(*was)), *q));
            }
        }
        if let (Some((q, _)), Some((was, _))) = (&mut n.nodes, &b.nodes) {
            crate::nodes::ahead(q, was);
        }
        if let (Some(o), Some(was)) = (&mut n.over, &b.over) {
            for (v, w) in o.iter_mut().flatten().zip(was.iter().flatten()) {
                let d = *v - w;
                if d.is_finite() && d.abs() < 3.0 {
                    *v += d;
                }
            }
        }
    }
    for (n, b) in next.morphs.iter_mut().zip(&before.morphs) {
        let d = n.time_s - b.time_s;
        if n.which == b.which && n.step == b.step && d > 0.0 && d < 0.1 {
            n.time_s += d;
            for (x, y) in n.rows.iter_mut().zip(&b.rows) {
                x[3] += (x[3] - y[3]).clamp(-1.0, 1.0);
            }
        }
    }
    // The effects' squares are others at each frame: those about him go on with his step.
    if let Some((now, was)) = last.skeletons.first().zip(before.skeletons.first()).map(|(a, b)| (a[0], b[0])) {
        let d = [0, 1, 2].map(|i| now[i] - was[i]);
        if d.iter().all(|v| v.is_finite() && v.abs() < 3.0) {
            for q in &mut next.cards {
                let near = |p: &[f32; 3]| (0..3).map(|i| (p[i] - now[i]).powi(2)).sum::<f32>() < 9.0;
                for p in q.at.iter_mut().chain(&mut q.anchor).filter(|p| near(p)) {
                    for i in 0..3 {
                        p[i] += d[i];
                    }
                }
            }
        }
    }
    for (n, b) in next.orbs.iter_mut().zip(&before.orbs) {
        for i in 0..3 {
            let d = n[i] - b[i];
            if d.is_finite() && d.abs() < 3.0 {
                n[i] += d;
            }
        }
    }
    Some(next)
}

/// How many passes before the newest (number `newest`, `kept` kept) to draw: the one after the last drawn (`drawn`)
/// when it lies between `delay` passes before the newest and the newest; the last drawn again when the scripts have
/// not run since; else `delay` before the newest.
fn pick(newest: u64, kept: usize, delay: usize, drawn: u64) -> usize {
    let most = delay.min(kept.saturating_sub(1));
    let next = drawn + 1;
    if next <= newest && newest - next <= most as u64 {
        (newest - next) as usize
    } else if drawn >= 1 && drawn <= newest && newest - drawn <= most as u64 {
        // Drawing the same pass again is a pause; going back one (what `most` gave here: 1.7 % of the pictures in
        // the gojo-anime trace, 04/12) is a jerk back and forth.
        (newest - drawn) as usize
    } else {
        most
    }
}

impl Scene {
    /// What the effects' squares turn to.
    pub fn view(&self) -> crate::vfx::View {
        let [right, up, _] = axes(self.rotation);
        crate::vfx::View { eye: self.camera, right, up }
    }
}

/// A camera's right, up and forward for the title's angles (pitch, roll, yaw in radians, order 2: yaw first, then pitch, then
/// roll about the way it looks, its head leaning to its right when it grows). The roll is part of it: left out, our characters
/// stayed upright on the screen while the world leaned, so that they leaned with the camera (the player, 15/12/2026).
pub fn axes(rotation: [f32; 3]) -> [[f32; 3]; 3] {
    let ([pitch, roll, yaw], cross) = (rotation, |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]);
    let forward = [-yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()];
    let level = [yaw.cos(), yaw.sin(), 0.0];
    let above = cross(level, forward);
    let (s, c) = roll.sin_cos();
    [[0, 1, 2].map(|i| level[i] * c - above[i] * s), [0, 1, 2].map(|i| above[i] * c + level[i] * s), forward]
}

/// The matrix taking a point relative to the camera (world axes, metres) to clip space, rows first, for a picture of
/// `aspect` (width / height). View axes: [`axes`]; the projection
/// keeps the near plane at depth 1 and puts far points towards 0 (reversed depth: no far plane).
pub fn clip_matrix(scene: &Scene, aspect: f32) -> [[f32; 4]; 4] {
    let [right, up, forward] = axes(scene.rotation);
    let sy = 1.0 / (scene.fov.to_radians() * 0.5).tan();
    let sx = sy / aspect.max(0.1);
    let near = scene.near.clamp(0.01, 10.0);
    [
        [right[0] * sx, right[1] * sx, right[2] * sx, 0.0],
        [up[0] * sy, up[1] * sy, up[2] * sy, 0.0],
        [0.0, 0.0, 0.0, near],
        [forward[0], forward[1], forward[2], 0.0],
    ]
}

/// [`clip_matrix`] with the title's own depth: reversed, 1 at `near` and 0 at `far` (metres along the view), as its
/// upscaling describes it (near 0.15, far 10000 in session 2026-12-02_22-27-32_michael-garde2), so that our depth
/// tests against the title's depth buffer.
pub fn clip_matrix_range(scene: &Scene, aspect: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
    let mut m = clip_matrix(scene, aspect);
    let (near, far) = (near.clamp(0.01, 10.0), far.max(near + 1.0));
    let a = -near / (far - near);
    let b = near * far / (far - near);
    let forward = m[3];
    m[2] = [forward[0] * a, forward[1] * a, forward[2] * a, b];
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_that_leans_leaves_the_world_where_it_is() {
        // A scene's own camera, its head over by so much, as the title is given it and as we draw with it: the same three ways.
        for roll in [-2.9f32, -1.31, -0.4, 0.0, 0.7, 1.57, 3.0] {
            for (pitch, yaw) in [(0.0f32, 0.0f32), (0.5, 1.2), (-1.1, -2.6)] {
                let [right, up, ahead] = axes([pitch, roll, yaw]);
                let eye = crate::shots::Eye { at: [0.0; 3], ahead, up, fov: 40.0 };
                let back = axes(eye.rotation());
                let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1.0e-4);
                assert!(near(back[0], right) && near(back[1], up) && near(back[2], ahead), "{pitch} {roll} {yaw}: {back:?}");
                let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                assert!(dot(right, up).abs() < 1.0e-5 && dot(right, ahead).abs() < 1.0e-5 && (dot(up, up) - 1.0).abs() < 1.0e-5);
            }
        }
        // Its head to its right by a quarter turn: what stands up in the world lies across the picture, to the left.
        let [right, up, _] = axes([0.0, std::f32::consts::FRAC_PI_2, 0.0]);
        assert!(right[2] < -0.999 && up[2].abs() < 1.0e-5, "{right:?} {up:?}");
    }

    #[test]
    fn the_frame_a_picture_shows_is_told_by_its_jitter() {
        // A cycle of 18 jitters; the picture of frame f has jitter (f + 10) mod 18; the newest scene is that frame,
        // one picture in twenty-five a frame ahead.
        let mut tags = Tags::new();
        let jitter = |f: u32| (((f + 10) % 18) as i32 * 37 - 300, ((f + 10) % 18) as i32 * -23 + 150);
        let mut told = 0;
        for f in 1000..1400u32 {
            let newest = if f % 25 == 0 { f + 1 } else { f };
            if let Some((residue, cycle)) = tags.learn(jitter(f), newest) {
                assert_eq!(cycle, 18);
                assert_eq!(residue, f % 18, "frame {f}");
                told += 1;
            }
        }
        assert!(told > 300, "{told}");
        // A jitter never seen again (no cycle): never told.
        let mut random = Tags::new();
        assert!((0..300).all(|i| random.learn((i * 7, -i), 5000 + i as u32).is_none()));
    }

    #[test]
    fn a_slip_of_the_jitter_against_the_frame_count_is_learnt_again_quickly() {
        // Ten minutes at 20 frames a second with jitter (f + 10) mod 24 (DLSS balanced, 1484x835 to 1440p), then a
        // teleport's loading slips the frame count by 7: the residue told follows within a few cycles.
        let mut tags = Tags::new();
        let jitter = |c: u32| ((c % 24) as i32 * 41 - 500, (c % 24) as i32 * -17 + 200);
        for f in 1000..13_000u32 {
            tags.learn(jitter(f + 10), f);
        }
        let mut wrong_after = 0;
        for f in 13_007..13_400u32 {
            // The picture of frame f now has the jitter frame f - 7 had.
            if let Some((residue, cycle)) = tags.learn(jitter(f + 3), f) {
                assert_eq!(cycle, 24);
                if residue != f % 24 {
                    wrong_after = f - 13_007;
                }
            }
        }
        assert!(wrong_after <= 4 * 24, "still told the old residue {wrong_after} frames after the slip");
    }

    #[test]
    fn the_scene_drawn_is_frames_before_the_one_told() {
        assert_eq!(frames_before(5, 18, 1), 4);
        assert_eq!(frames_before(0, 18, 1), 17, "across the cycle's start");
        assert_eq!(frames_before(7, 24, 0), 7);
        assert_eq!(frames_before(1, 4, 6), 3, "more than a cycle back wraps");
        assert_eq!(frame_back(), 1, "one frame back by default (LARP_MOD_MODELS_FRAME_BACK unset)");
    }

    #[test]
    fn the_camera_drawn_is_the_one_read_at_the_next_frame() {
        let at = |frame: u32, x: f32| Eye { camera: [x, 0.0, 2.0], rotation: [0.0, 0.0, 0.1 * x], fov: 40.0 + x, near: 0.1, frame };
        // Newest first: frames 12, 11, 10.
        let kept = [at(12, 3.0), at(11, 2.0), at(10, 1.0)];
        let (c, guessed) = camera_for(kept.iter(), 12).expect("frame 12 is kept");
        assert_eq!((c.camera[0], c.fov, guessed), (3.0, 43.0, false));
        // The next frame not written yet: the newest moved on by its last step, once or twice.
        let (c, guessed) = camera_for(kept.iter(), 13).expect("one after the newest");
        assert!(guessed && (c.camera[0] - 4.0).abs() < 1e-5 && (c.rotation[2] - 0.4).abs() < 1e-5);
        let (c, _) = camera_for(kept.iter(), 14).expect("two after the newest");
        assert!((c.camera[0] - 5.0).abs() < 1e-5);
        assert!(camera_for(kept.iter(), 15).is_none(), "too far ahead");
        // A cut between the last two frames: no guess.
        let cut = [at(12, 90.0), at(11, 2.0)];
        assert!(camera_for(cut.iter(), 13).is_none());
        assert_eq!(camera_lead(), 1, "the next frame's camera by default (LARP_MOD_MODELS_CAMERA_LEAD unset)");
    }

    /// The player's session of 13/12, at 123 s: fast flight at 32 m/s, the camera behind. Each frame the title moves the
    /// body, runs the scripts, moves the camera; every fourth frame some scripts run after the camera too, and the aura
    /// makes every pass another scene (forty of them every seventh frame). Whatever the picture, the body is as far from
    /// the camera as the title has it.
    #[test]
    fn in_fast_flight_the_body_keeps_its_distance_to_the_camera() {
        let mut s = Scenes { kept: std::collections::VecDeque::new(), passes: 0, at_last_draw: 0, drawn: 0, tags: Tags::new(), stats: Stats::new() };
        const STEP: f32 = 1.07;
        let mut n = 0.0f32;
        let mut pass = |s: &mut Scenes, frame: u32, body: f32, eye: f32| {
            n += 1.0;
            let mut joints = [[f32::NAN; 3]; JOINTS.len()];
            joints[0] = [0.0, body, 13.0];
            s.put(Scene { camera: [0.0, eye, 14.0], fov: 50.0, near: 0.05, frame, skeletons: vec![joints], marks: vec![[n, 0.0, 0.0, 0.1]], ..Scene::default() });
        };
        let (body, eye) = (|f: u32| (f - 1000) as f32 * STEP, |f: u32| (f - 1000) as f32 * STEP - 3.4);
        let mut drawn = 0;
        for f in 1001..1400u32 {
            for _ in 0..if f % 7 == 0 { 40 } else { 5 } {
                pass(&mut s, f, body(f), eye(f - 1));
            }
            if f % 4 == 0 {
                pass(&mut s, f, body(f), eye(f));
            }
            // A picture shows a frame or two back, sometimes one the count skipped; now and then the one still to come.
            for (shows, most) in [(f - 1, 0.01), (f - 2, 0.01), (f, 0.01), (f + 1, 0.01)] {
                if f < 1005 || f % 11 == 0 {
                    continue;
                }
                let got = s.drawn_for(Shown { frame: Some(shows), jitter: [0.1, 0.1] }).expect("drawn");
                let off = got.skeletons[0][0][1] - got.camera[1];
                assert!((off - 3.4).abs() < most, "frame {f}, shown {shows}: {off} m from the camera");
                drawn += 1;
            }
        }
        assert!(drawn > 1_000 && s.kept.len() == KEPT);
        // The count skipped a number: the first camera read after the joints is still theirs.
        pass(&mut s, 1400, body(1400), eye(1399));
        pass(&mut s, 1402, body(1401), eye(1400));
        let got = s.drawn_for(Shown { frame: Some(1400), jitter: [0.1, 0.1] }).expect("drawn");
        assert!((got.skeletons[0][0][1] - got.camera[1] - 3.4).abs() < 0.01);
    }

    #[test]
    fn the_frame_told_is_the_latest_with_its_residue() {
        // Cycle of 18, newest frame 100 (100 % 18 = 10).
        assert_eq!(frame_of(9, 18, 100), 99, "the frame before the newest");
        assert_eq!(frame_of(10, 18, 100), 100);
        assert_eq!(frame_of(11, 18, 100), 101, "the frame after the newest, not written yet");
        assert_eq!(frame_of(12, 18, 100), 84, "further: a cycle back");
        assert_eq!(frame_of(0, 18, 17), 18, "across the cycle's start");
    }

    #[test]
    fn a_teleport_or_a_loading_is_a_cut() {
        let at = |x: f32, frame: u32| Scene { camera: [x, 3029.7, 4.9], fov: 50.0, frame, ..Scene::default() };
        // A car at speed: a few metres a frame, no cut.
        assert!(!is_cut(&at(-7614.4, 500), &at(-7611.0, 501)));
        // Teleported (session 2026-12-05_01-27-00_jeu: to x -7614 from the city).
        assert!(is_cut(&at(-395.8, 500), &at(-7614.4, 501)));
        // The frame count jumping (a loading) or going back.
        assert!(is_cut(&at(0.0, 500), &at(0.0, 900)));
        assert!(is_cut(&at(0.0, 500), &at(0.0, 499)));
        // Unknown frame counts: the camera alone.
        assert!(!is_cut(&at(0.0, 0), &at(1.0, 900)));
    }

    #[test]
    fn a_frame_not_written_yet_is_guessed_from_the_last_step() {
        let mut joints = [[f32::NAN; 3]; JOINTS.len()];
        joints[0] = [10.0, 20.0, 1.0];
        let before = Scene { camera: [0.0, 0.0, 2.0], rotation: [0.0, 0.0, 3.1], fov: 50.0, frame: 41, skeletons: vec![joints], ..Scene::default() };
        let mut moved = joints;
        moved[0] = [10.2, 20.0, 1.0];
        let last = Scene { camera: [0.2, 0.0, 2.0], rotation: [0.0, 0.0, -3.1], frame: 42, skeletons: vec![moved], ..before.clone() };
        let next = ahead_of(&before, &last).expect("consecutive frames");
        assert_eq!(next.frame, 43);
        assert!((next.camera[0] - 0.4).abs() < 1e-5);
        assert!((next.skeletons[0][0][0] - 10.4).abs() < 1e-5);
        // A NaN joint stays NaN; the yaw goes on across +-pi (3.1 then -3.1: a step of +0.083).
        assert!(next.skeletons[0][1][0].is_nan());
        assert!((next.rotation[2] - (-3.1 + (std::f32::consts::TAU - 6.2))).abs() < 1e-4);
        // Not consecutive, or a cut: no guess.
        // A model with its own motion goes on with it; one that starts another step waits.
        let morph = |step, time_s, x| crate::morphs::Morph { which: 0, step, time_s, rows: crate::morphs::upright([x, 0.0, 0.0], (0.0, 1.0)), strength: 1.0 };
        let with = |s: &Scene, m| Scene { morphs: vec![m], ..s.clone() };
        let next = ahead_of(&with(&before, morph(4, 1.0, 2.0)), &with(&last, morph(4, 1.02, 2.5))).expect("consecutive frames");
        assert!((next.morphs[0].time_s - 1.04).abs() < 1e-5 && (next.morphs[0].rows[0][3] - 3.0).abs() < 1e-5);
        assert_eq!(ahead_of(&with(&before, morph(3, 1.5, 2.0)), &with(&last, morph(4, 0.0, 2.0))).expect("consecutive frames").morphs[0].time_s, 0.0);
        assert!(ahead_of(&Scene { frame: 40, ..before.clone() }, &last).is_none());
        assert!(ahead_of(&before, &Scene { camera: [9.0, 0.0, 2.0], ..last.clone() }).is_none());
    }

    #[test]
    fn the_pass_drawn_moves_on_by_one_when_the_scripts_are_late() {
        // Usual: the newest is two after the last drawn, the one before it is drawn.
        assert_eq!(pick(12, 4, 1, 10), 1);
        // The scripts' next pass not run yet: the newest (the one after the last drawn), not the last drawn again.
        assert_eq!(pick(11, 4, 1, 10), 0);
        // The scripts not run since the last picture, which drew the newest: the newest again, never one back.
        assert_eq!(pick(10, 4, 1, 10), 0);
        // Fallen behind by more: the delay before the newest.
        assert_eq!(pick(15, 4, 1, 10), 1);
        // Nothing drawn yet, or a delay of 0.
        assert_eq!(pick(5, 4, 1, 0), 1);
        assert_eq!(pick(11, 4, 0, 10), 0);
        // One scene kept.
        assert_eq!(pick(1, 1, 1, 0), 0);
    }

    fn apply(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 4] {
        let v = [p[0], p[1], p[2], 1.0];
        let row = |r: &[f32; 4]| r.iter().zip(v).map(|(a, b)| a * b).sum::<f32>();
        [row(&m[0]), row(&m[1]), row(&m[2]), row(&m[3])]
    }

    #[test]
    fn a_point_ahead_lands_in_the_middle_and_one_to_the_right_lands_right() {
        // Yaw 0 looks along +y; +x is then to the right.
        let scene = Scene { fov: 60.0, near: 0.15, ..Default::default() };
        let m = clip_matrix(&scene, 16.0 / 9.0);
        let ahead = apply(&m, [0.0, 10.0, 0.0]);
        assert!(ahead[3] > 9.9 && ahead[0].abs() < 1e-4 && ahead[1].abs() < 1e-4);
        assert!((0.0..=1.0).contains(&(ahead[2] / ahead[3])));
        let right = apply(&m, [1.0, 10.0, 0.0]);
        assert!(right[0] > 0.0);
        let above = apply(&m, [0.0, 10.0, 1.0]);
        assert!(above[1] > 0.0);
        // Yaw a quarter turn (growing to the left) looks along -x.
        let turned = Scene { rotation: [0.0, 0.0, std::f32::consts::FRAC_PI_2], ..scene };
        let m = clip_matrix(&turned, 16.0 / 9.0);
        assert!(apply(&m, [-10.0, 0.0, 0.0])[3] > 9.9);
    }

    #[test]
    fn the_titles_depth_range_puts_near_at_one_and_far_at_zero() {
        let scene = Scene { fov: 50.0, ..Default::default() };
        let m = clip_matrix_range(&scene, 16.0 / 9.0, 0.15, 10000.0);
        let depth = |d: f32| {
            let c = apply(&m, [0.0, d, 0.0]);
            c[2] / c[3]
        };
        assert!((depth(0.15) - 1.0).abs() < 1e-4);
        assert!(depth(10000.0).abs() < 1e-4);
        assert!(depth(5.0) > depth(6.0), "nearer is greater (reversed)");
        // Same picture position as without the range.
        let plain = clip_matrix(&scene, 16.0 / 9.0);
        let (a, b) = (apply(&m, [1.0, 5.0, 0.5]), apply(&plain, [1.0, 5.0, 0.5]));
        assert!((a[0] / a[3] - b[0] / b[3]).abs() < 1e-6 && (a[1] / a[3] - b[1] / b[3]).abs() < 1e-6);
    }

    #[test]
    fn joint_ids_are_the_joaat_of_their_names() {
        for (i, (name, id)) in JOINTS.iter().enumerate() {
            if *id != 0 {
                assert_eq!(joint_id(i), *id, "{name}");
            }
        }
        assert_eq!(joaat("SKEL_Head"), 0x34C5_3E77);
        assert_eq!(virtual_joint("SKEL_Head+Y"), Some(("SKEL_Head", 1)));
        assert_eq!(virtual_joint("SKEL_L_Hand+X"), Some(("SKEL_L_Hand", 0)));
        assert_eq!(virtual_joint("SKEL_Head"), None);
        assert_eq!(JOINTS.iter().filter(|(n, _)| virtual_joint(n).is_some()).count(), 6);
    }

    #[test]
    fn missing_joints_are_made_up_from_pelvis_head_and_hands() {
        let nan = [f32::NAN; 3];
        let mut s = [nan; JOINTS.len()];
        // A guard facing +y (right is +x), pelvis at 1 m.
        s[0] = [0.0, 0.0, 1.0];
        s[3] = [0.0, 0.0, 1.65];
        s[6] = [0.3, 0.0, 0.8];
        s[9] = [-0.3, 0.0, 0.8];
        let made = complete(&mut s).expect("pelvis, head and hands are enough");
        assert!(s.iter().all(|j| j.iter().all(|v| v.is_finite())));
        assert_eq!(made & ((1 << 0) | (1 << 3) | (1 << 6) | (1 << 9)), 0);
        assert!(s[4][0] > 0.1 && s[7][0] < -0.1, "right shoulder on +x");
        assert!(s[12][2] < 0.2 && s[12][0] > 0.0, "right foot under the right hip");
        assert!(s[13][1] > s[12][1], "toes ahead of the foot (+y)");
        // The virtual joints: the head looks ahead, its +z to its left; each hand goes on along its forearm.
        assert!(s[18][1] > s[3][1] + 0.05 && s[19][0] < s[3][0] - 0.05);
        let along = |hand: usize, fore: usize, at: usize| (0..3).map(|k| (s[hand][k] - s[fore][k]) * (s[at][k] - s[hand][k])).sum::<f32>();
        assert!(along(6, 5, 20) > 0.0 && along(9, 8, 22) > 0.0);
        // Without a hand, nothing.
        let mut t = s;
        t[9] = nan;
        assert!(complete(&mut t).is_none());
    }

    #[test]
    fn a_gesture_never_locks_the_arm_and_keeps_its_lengths_on_the_way() {
        let nan = [f32::NAN; 3];
        let mut s = [nan; JOINTS.len()];
        s[0] = [0.0, 0.0, 1.0];
        s[3] = [0.0, 0.0, 1.65];
        s[6] = [0.3, 0.0, 0.8];
        s[9] = [-0.3, 0.0, 0.8];
        complete(&mut s).unwrap();
        let len = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let angle = |s: &[[f32; 3]; JOINTS.len()]| {
            let (u, v) = ([0, 1, 2].map(|c| s[4][c] - s[5][c]), [0, 1, 2].map(|c| s[6][c] - s[5][c]));
            let d = (u[0] * v[0] + u[1] * v[1] + u[2] * v[2]) / (len(s[4], s[5]) * len(s[6], s[5]));
            d.clamp(-1.0, 1.0).acos().to_degrees()
        };
        let (l1, l2) = (len(s[4], s[5]), len(s[5], s[6]));
        // BLEU's hand as the game puts it: 0.62 m out for an arm of 0.57, past its reach (this one is longer).
        let grip = Grip { at: [s[4][0], s[4][1] + (l1 + l2) * 0.62 / 0.57, s[4][2]], fingers: [0.0, 0.3, 0.95], palm: [0.0, 1.0, 0.0], hand: Some(HAND_OPEN) };
        let before = s;
        // Weight 0: nothing moves; weight 0 + a hair: the arm as it was.
        let mut t = before;
        reach_soft(&mut t, true, &grip, 0.0, None, ARM_HELD_OUT);
        assert_eq!(t, before);
        let mut t = before;
        reach_soft(&mut t, true, &grip, 1e-4, None, ARM_HELD_OUT);
        // This arm hangs dead straight: reach_pole keeps a hair of bend (0.1 %), its elbow comes 1.6 cm off the line.
        assert!(len(t[5], before[5]) < 0.02 && len(t[6], before[6]) < 1e-3, "it starts from the arm as it is: {} {}", len(t[5], before[5]), len(t[6], before[6]));
        for w in [0.25f32, 0.5, 0.75, 1.0] {
            let mut t = before;
            reach_soft(&mut t, true, &grip, w, None, ARM_HELD_OUT);
            assert!((len(t[4], t[5]) - l1).abs() < 1e-4 && (len(t[5], t[6]) - l2).abs() < 1e-4, "the arm keeps its lengths at {w}");
            if w == 1.0 {
                let a = angle(&t);
                assert!((140.0..158.0).contains(&a), "held out, not locked: {a}");
                assert!(t[5][2] < t[4][2], "the elbow below the shoulder");
                assert!(len(t[4], t[6]) <= (l1 + l2) * ARM_HELD_OUT + 1e-4);
            }
        }
        // Within reach, the hand goes where it is put.
        let near = Grip { at: [s[4][0] + 0.05, s[4][1] + 0.3, s[4][2] + 0.1], ..grip };
        let mut t = before;
        reach_soft(&mut t, true, &near, 1.0, Some([1.0, 0.0, -0.3]), ARM_HELD_OUT);
        assert!(len(t[6], near.at) < 1e-4);
        assert!(t[5][0] > t[4][0], "the elbow out towards its pole");
        assert_eq!(t[9], before[9], "the other arm stays");
    }

    #[test]
    fn an_arm_reaches_its_grip_with_its_own_lengths_and_turns_its_hand() {
        let nan = [f32::NAN; 3];
        let mut s = [nan; JOINTS.len()];
        s[0] = [0.0, 0.0, 1.0];
        s[3] = [0.0, 0.0, 1.65];
        s[6] = [0.3, 0.0, 0.8];
        s[9] = [-0.3, 0.0, 0.8];
        complete(&mut s).unwrap();
        let len = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let (l1, l2) = (len(s[4], s[5]), len(s[5], s[6]));
        // The right hand 0.4 m ahead of the shoulder (+y), fingers up, palm forward.
        let at = [s[4][0], s[4][1] + 0.4, s[4][2]];
        let grip = Grip { at, fingers: [0.0, 0.0, 1.0], palm: [0.0, 1.0, 0.0], hand: None };
        let before = s;
        reach(&mut s, true, &grip, 1.0);
        assert!(len(s[6], at) < 1e-4, "the hand is there");
        assert!((len(s[4], s[5]) - l1).abs() < 1e-4 && (len(s[5], s[6]) - l2).abs() < 1e-4, "same lengths");
        assert!(s[5][2] < s[4][2], "the elbow hangs below the shoulder");
        assert!(s[20][2] > s[6][2] + 0.09, "fingers up");
        // Right hand: y = (-palm) x fingers = (0,-1,0) x (0,0,1) = (-1,0,0): towards its left.
        assert!(s[21][0] < s[6][0] - 0.09);
        assert_eq!(s[9], before[9], "the other arm stays");
        // Out of reach: the arm straight towards it. Weight 0: nothing moves.
        let mut far = before;
        reach(&mut far, false, &Grip { at: [-3.0, 0.0, 1.4], fingers: [-1.0, 0.0, 0.0], palm: [0.0, 0.0, -1.0], hand: None }, 1.0);
        assert!((len(far[7], far[9]) - (len(before[7], before[8]) + len(before[8], before[9]))).abs() < 1e-3);
        let mut none = before;
        reach(&mut none, true, &grip, 0.0);
        assert_eq!(none, before);
    }

    #[test]
    fn a_hand_moves_from_key_to_key() {
        let a = Grip { at: [0.0; 3], fingers: [0.0, 0.0, 1.0], palm: [0.0, 1.0, 0.0], hand: Some(HAND_OPEN) };
        let b = Grip { at: [1.0, 0.0, 0.0], fingers: [0.0, 1.0, 0.0], palm: [0.0, 0.0, -1.0], hand: Some(HAND_FIST) };
        let keys = [(0, a), (1000, b)];
        assert_eq!(track(100, &keys, 200), Some(a), "before the blend");
        assert_eq!(track(1000, &keys, 200), Some(b), "at the key");
        let half = track(900, &keys, 200).unwrap();
        assert!((half.at[0] - 0.5).abs() < 1e-5);
        let f = half.fingers;
        assert!(((f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt() - 1.0).abs() < 1e-5, "directions stay unit");
        assert!((half.hand.unwrap().spread - 0.5).abs() < 1e-5, "the signs mixed");
        assert_eq!(track::<Grip>(0, &[], 200), None);
    }

    #[test]
    fn a_leg_kicks_where_asked_in_the_body_frame_with_its_own_lengths() {
        let nan = [f32::NAN; 3];
        let mut s = [nan; JOINTS.len()];
        // Facing +y (its right +x), as a GTA V ped at heading 0.
        s[0] = [0.0, 0.0, 1.0];
        s[3] = [0.0, 0.0, 1.65];
        s[6] = [0.3, 0.0, 0.8];
        s[9] = [-0.3, 0.0, 0.8];
        complete(&mut s).unwrap();
        let len = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let (l1, l2) = (len(s[10], s[11]), len(s[11], s[12]));
        let frame = body_frame(&s).unwrap();
        assert!((frame.1[0][1] - 1.0).abs() < 1e-5, "forward is +y");
        let before = s;
        // A roundhouse's contact: the right foot 0.6 m ahead at the pelvis's height, the knee out to the side and up.
        let k = Kick { at: [0.6, 0.15, 0.0], toes: [1.0, 0.0, 0.0], knee: [0.0, 1.0, 0.6] };
        kick(&mut s, true, &k, 1.0);
        assert!(len(s[12], [0.15, 0.6, 1.0]) < 1e-3, "the foot is there: {:?}", s[12]);
        assert!((len(s[10], s[11]) - l1).abs() < 1e-4 && (len(s[11], s[12]) - l2).abs() < 1e-4, "same lengths");
        assert!(s[11][0] > s[10][0] + 0.05, "the knee goes out to its right");
        assert!(s[13][1] > s[12][1] + 0.1, "the toes point ahead");
        assert_eq!(s[16], before[16], "the other leg stays");
        // Out of reach: the leg straight towards it; weight 0: nothing moves.
        let mut far = before;
        kick(&mut far, false, &Kick { at: [3.0, 0.0, 0.5], toes: [1.0, 0.0, 0.0], knee: [0.0, 0.0, 1.0] }, 1.0);
        assert!((len(far[14], far[16]) - (len(before[14], before[15]) + len(before[15], before[16]))).abs() < 1e-3);
        let mut none = before;
        kick(&mut none, true, &k, 0.0);
        assert_eq!(none, before);
        // Half way along a track of kicks.
        let up = Kick { at: [0.3, 0.1, 0.8], toes: [0.0, 0.0, 1.0], knee: [1.0, 0.0, 0.0] };
        let half = track(450, &[(0, k), (500, up)], 100).unwrap();
        assert!((half.at[2] - 0.4).abs() < 1e-4);
        // Leaning away from the right leg: the head to the left (-x), as far from the pelvis; the legs stay.
        let mut leaning = before;
        lean(&mut leaning, 40.0);
        assert!(leaning[3][0] < before[3][0] - 0.3, "the head goes left: {:?}", leaning[3]);
        assert!((len(leaning[3], leaning[0]) - len(before[3], before[0])).abs() < 1e-4);
        assert_eq!((leaning[10], leaning[16], leaning[0]), (before[10], before[16], before[0]));
    }

    #[test]
    fn fingers_are_made_go_with_the_hand_and_take_a_sign() {
        let nan = [f32::NAN; 3];
        let mut s = [nan; JOINTS.len()];
        s[0] = [0.0, 0.0, 1.0];
        s[3] = [0.0, 0.0, 1.65];
        s[6] = [0.3, 0.0, 0.8];
        s[9] = [-0.3, 0.0, 0.8];
        complete(&mut s).unwrap();
        assert!(s.iter().all(|j| j[0].is_finite()), "every joint made, fingers and tips too");
        let len = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let tip = finger_joint(true, 1, 3);
        assert!((len(s[tip], s[tip - 1]) - VIRTUAL_METRES).abs() < 1e-4, "the tip 10 cm on");
        // The index knuckle sits 10 to 11 cm from the hand joint, on both hands.
        assert!((len(s[finger_joint(true, 1, 0)], s[6]) - 0.113).abs() < 0.01 && (len(s[finger_joint(false, 1, 0)], s[9]) - 0.113).abs() < 0.01);
        // The right hand moved ahead, fingers forward, palm down, no sign: its fingers come along unbent.
        let at = [s[4][0], s[4][1] + 0.45, s[4][2]];
        let mut moved = s;
        reach(&mut moved, true, &Grip { at, fingers: [0.0, 1.0, 0.0], palm: [0.0, 0.0, -1.0], hand: None }, 1.0);
        let knuckle = moved[finger_joint(true, 2, 0)];
        assert!(knuckle[1] > moved[6][1] + 0.08, "the middle knuckle ahead of the hand");
        for f in 0..5 {
            for k in 1..3 {
                let (a, b) = (finger_joint(true, f, k - 1), finger_joint(true, f, k));
                assert!((len(moved[a], moved[b]) - len(s[a], s[b])).abs() < 1e-4, "bones keep their lengths");
            }
        }
        // A finger gun: the index on straight ahead, the thumb up, the middle finger curled back under.
        let mut gun = s;
        reach(&mut gun, true, &Grip { at, fingers: [0.0, 1.0, 0.0], palm: [-1.0, 0.0, 0.0], hand: Some(HAND_GUN) }, 1.0);
        let (index, middle, thumb) = (gun[finger_joint(true, 1, 3)], gun[finger_joint(true, 2, 3)], gun[finger_joint(true, 0, 3)]);
        assert!(index[1] > gun[6][1] + 0.2, "the index points ahead");
        assert!(middle[1] < index[1] - 0.15, "the middle finger curled");
        assert!(thumb[2] > gun[6][2] + 0.08, "the thumb up");
        // Half the weight: halfway.
        let mut half = s;
        reach(&mut half, true, &Grip { at, fingers: [0.0, 1.0, 0.0], palm: [-1.0, 0.0, 0.0], hand: Some(HAND_GUN) }, 0.5);
        assert!(half[finger_joint(true, 1, 3)][1] < index[1]);
    }

    #[test]
    fn the_domains_sign_crosses_the_index_and_the_middle() {
        let nan = [f32::NAN; 3];
        let mut s = [nan; JOINTS.len()];
        s[0] = [0.0, 0.0, 1.0];
        s[3] = [0.0, 0.0, 1.65];
        s[6] = [0.3, 0.0, 0.8];
        s[9] = [-0.3, 0.0, 0.8];
        complete(&mut s).unwrap();
        // The right hand ahead, fingers forward, the palm to the left: the thumb's side is up, the back of the hand +x.
        let at = [s[4][0], s[4][1] + 0.45, s[4][2]];
        let mut cross = s;
        reach(&mut cross, true, &Grip { at, fingers: [0.0, 1.0, 0.0], palm: [-1.0, 0.0, 0.0], hand: Some(HAND_CROSS) }, 1.0);
        let j = |f: usize, k: usize| cross[finger_joint(true, f, k)];
        assert!(j(1, 0)[2] > j(2, 0)[2] + 0.01, "the index's knuckle over the middle's");
        assert!(j(1, 2)[2] < j(2, 2)[2], "crossed by their third joints: the middle now over the index");
        assert!(j(2, 3)[0] > j(1, 3)[0], "the middle over the back of the index");
        assert!(j(1, 3)[1] > cross[6][1] + 0.2 && j(2, 3)[1] > cross[6][1] + 0.2, "both straight ahead");
        assert!(j(3, 3)[1] < j(1, 3)[1] - 0.15 && j(4, 3)[1] < j(1, 3)[1] - 0.15, "the ring and little fingers curled");
        // Mixed with another sign, halfway: the turn halfway too.
        assert!((HAND_POINT.mix(&HAND_CROSS, 0.5).side[2] - HAND_CROSS.side[2] / 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_titles_fingers_are_moved_down_a_bone_when_they_start_at_the_palms_base() {
        let nan = [f32::NAN; 3];
        let mut s = [nan; JOINTS.len()];
        s[0] = [0.0, 0.0, 1.0];
        s[3] = [0.0, 0.0, 1.65];
        s[6] = [0.3, 0.0, 0.8];
        s[9] = [-0.3, 0.0, 0.8];
        // The right hand as the title has it (06/12 03:42, along +x): the palm's base 1.5 cm on, the knuckle at 9, the
        // second joint at 13; the left hand as GTA V has it (its knuckle 10.7 cm on).
        for f in 1..5 {
            let y = 0.03 - 0.015 * f as f32;
            s[finger_joint(true, f, 0)] = [0.315, y, 0.8];
            s[finger_joint(true, f, 1)] = [0.39, y, 0.8];
            s[finger_joint(true, f, 2)] = [0.43, y, 0.8];
            s[finger_joint(false, f, 0)] = [-0.407, y, 0.8];
            s[finger_joint(false, f, 1)] = [-0.454, y, 0.8];
            s[finger_joint(false, f, 2)] = [-0.473, y, 0.8];
        }
        s[finger_joint(true, 0, 0)] = [0.313, 0.033, 0.78];
        let mut distal = [[None; 4]; 2];
        distal[0][1] = Some([0.455, 0.0, 0.8]);
        let thumb = s[finger_joint(true, 0, 0)];
        assert_eq!(fingers_from_title(&mut s, distal), [true, false]);
        let close = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5);
        assert!(close(s[finger_joint(true, 1, 0)], [0.39, 0.015, 0.8]) && close(s[finger_joint(true, 1, 1)], [0.43, 0.015, 0.8]));
        assert!(close(s[finger_joint(true, 1, 2)], [0.452, 0.015, 0.8]), "no fourth bone: on along, 0.55 of the second");
        assert!(close(s[finger_joint(true, 2, 2)], [0.455, 0.0, 0.8]), "the fourth bone when had");
        assert!(s[finger_joint(true, 1, 3)][0].is_nan(), "the tip left to complete");
        assert!(close(s[finger_joint(false, 1, 0)], [-0.407, 0.015, 0.8]), "GTA V's hand kept");
        assert!(close(s[finger_joint(true, 0, 0)], thumb), "the thumb kept");
        complete(&mut s).unwrap();
        assert!(s[finger_joint(true, 1, 3)][0] > 0.452, "the tip made on along the finger");
    }

    #[test]
    fn stale_or_empty_scenes_are_not_drawn() {
        // With the default delay of one pass, the scene drawn is the one before the newest.
        set(Scene { fov: 50.0, ..Default::default() });
        set(Scene { fov: 50.0, ..Default::default() });
        assert!(current().is_none());
        set(Scene { fov: 50.0, marks: vec![[0.0, 1.0, 0.0, 0.1]], ..Default::default() });
        assert!(current().is_none(), "the newest has marks, the one drawn (one pass older) has none");
        set(Scene { fov: 50.0, marks: vec![[0.0, 2.0, 0.0, 0.1]], ..Default::default() });
        let (scene, since) = current().expect("one pass older has marks");
        assert_eq!(scene.marks[0][1], 1.0);
        assert_eq!(since, 1, "one pass written since the last answer");
        // The same frame read again by another pass is no new scene.
        set(Scene { fov: 50.0, marks: vec![[0.0, 2.0, 0.0, 0.1]], ..Default::default() });
        let (scene, since) = current().expect("still drawable");
        assert_eq!((scene.marks[0][1], since), (1.0, 0));
    }
}
