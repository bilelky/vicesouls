//! LOCAL: GOJO SATORU's TAKE-DOWN strikes as poses of the body, shared by the game (`darner-hle` modgame, TAKE-DOWN)
//! and the preview made off the game (`darner-gpu` preview: the player's model bent on a skeleton, frame by frame, into
//! a video), so that what the video shows is what the game draws.
//!
//! Remade the night of 05/12 (the player: "on dirait des animations réalisées par un débutant, avec un mannequin
//! articulé"; "je veux une transformation radicale"). Each strike is keyframed on [`crate::anim`] curves (eases per key,
//! Catmull-Rom arcs for the hands and feet, springs for what lags behind) and moves the whole body: the hips turn, the
//! chest twists against them ([`Pose::twist`]), the spine curls or arches ([`Pose::bend`]), the head looks
//! ([`Pose::head`]), a shoulder drives ([`Pose::shoulders`]), the elbows bend where they are told
//! ([`Pose::elbows`]), the flip turns about the body's centre of mass ([`Pose::pivot`]).
//!
//! Three strikes in the air, one each time in turn, all with Gojo's air: he appears at ease (the left hand in its
//! pocket), loads in a few frames, strikes in two or three, holds the hit an instant, and is at ease again before the
//! blink down:
//! - [`Takedown::Spin`], an aerial spinning kick: the hips wound back, the chambered knee, a turn and a quarter that
//!   bursts into a roundhouse at chest height, the arms flung out straight (the player: "les bras tendus"), the body
//!   laid along the kick, the follow-through and the side-on stance after;
//! - [`Takedown::Flip`], a front flip: the arch and the arms up, the tuck (back rounded, knees to the chest, hands on the
//!   shins, chin in), the opening that slows the turn, the leg raised high and the heel brought down onto the
//!   shoulder, the spine crunching with it;
//! - [`Takedown::Punch`], a one-handed straight right, the left hand staying in its pocket: the hips, then the chest,
//!   then the shoulder, then the fist, one after the other, a corkscrew into the face, and the snap back.
//!
//! A [`Pose`] is set in the frame of the body as drawn ([`crate::scene::body_frame`]: metres from the pelvis along its
//! forward, its right and up), turned ([`Pose::spin`], by the caller, about the pelvis's vertical), and put on by
//! [`apply`]. Only our drawing moves: the title's character stays where TAKE-DOWN placed it.

use crate::anim::{Ease, Key, key, sample, wrap};
use crate::baked::Clip;
use crate::scene::{self, FINGER_JOINTS, FINGERS, Grip, HAND_FIST, HAND_OPEN, HAND_RELAXED, HandPose, JOINTS, Kick};

/// TAKE-DOWN's moments (ms from its start): the blink beside the target, the blue thrown, the blink into the air
/// beside it, the strike, the blink back to the ground; the end of the strike's pose.
pub const NEAR: u64 = 150;
pub const LAUNCH: u64 = 1_050;
pub const UP: u64 = 1_900;
/// The strike lands, the blink down, the end of the pose, in the game's time (V4.1, 05/12: 60, 110 and 120 ms later
/// than V4's 2 500, 2 880 and 3 000, the strikes drawn a little slower: [`drawn`]).
pub const STRIKE: u64 = 2_560;
pub const DOWN: u64 = STRIKE + 430;
pub const END: u64 = STRIKE + 560;

/// The same moments in the choreography's own time, the time its keys are written in (V4's, unchanged): the strike,
/// the blink down, the end. [`drawn`] takes the game's time to it.
pub const C_STRIKE: u64 = 2_500;
pub const C_DOWN: u64 = C_STRIKE + 380;
pub const C_END: u64 = C_STRIKE + 500;

/// The game's time (ms from the start of TAKE-DOWN) to the choreography's (V4.1, the player 05/12: "ralentis un tout
/// petit peu les coups, c'est un peu trop rapide, mais n'enlève pas la rapidité de Gojo, juste que ce soit mieux
/// compréhensible"): the same up to 2 100 ms (at ease, the anticipation), then a smooth curve (its speed never jumps)
/// that draws the loading and the strike about 1.2 times slower (0.82 of a choreography ms a game ms at the hit,
/// 0.85 at the slowest of the approach), the follow-through and the recovery 1.1 times slower, the same again after
/// the end. Every TAKE-DOWN strike is drawn through it, so all three slow alike.
pub fn drawn(age: u64) -> f32 {
    drawn_at(age as f32)
}

/// [`drawn`] for a time in fractions of a ms.
pub fn drawn_at(a: f32) -> f32 {
    // (game, choreography, choreography ms per game ms) at each knot; cubic Hermite between.
    const KNOTS: [(f32, f32, f32); 4] = [
        (2_100.0, 2_100.0, 1.0),
        (STRIKE as f32, C_STRIKE as f32, 0.82),
        (DOWN as f32, C_DOWN as f32, 0.9),
        (END as f32, C_END as f32, 1.0),
    ];
    if a <= KNOTS[0].0 {
        return a;
    }
    for w in KNOTS.windows(2) {
        let ((x0, y0, m0), (x1, y1, m1)) = (w[0], w[1]);
        if a <= x1 {
            let h = x1 - x0;
            let s = (a - x0) / h;
            let (s2, s3) = (s * s, s * s * s);
            return (2.0 * s3 - 3.0 * s2 + 1.0) * y0 + (s3 - 2.0 * s2 + s) * h * m0 + (-2.0 * s3 + 3.0 * s2) * y1 + (s3 - s2) * h * m1;
        }
    }
    a - (END - C_END) as f32
}

/// The game's time at which the choreography is at `c` (ms; the inverse of [`drawn`], rounded to the ms).
pub fn game_time(c: u64) -> u64 {
    let (mut lo, mut hi) = (c as f32, c as f32 + (END - C_END) as f32 + 1.0);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if drawn_at(mid) < c as f32 { lo = mid } else { hi = mid }
    }
    (0.5 * (lo + hi)).round() as u64
}

/// How far to the view's left the player is put from the target for the strike (metres; V4.1).
pub const AIR_ASIDE: f32 = 0.4;

/// How far the drawn body has closed in on the target at `t` (0 to 1, [`Takedown::closing`]): through the spinning
/// kick's turn, the flip's spring and tuck, the punch's step in; smooth at both ends (its speed never jumps).
pub fn closed(kind: Takedown, t: f32) -> f32 {
    let (a, b) = match kind {
        Takedown::Spin => (2_200.0, 2_470.0),
        Takedown::Flip => (2_100.0, 2_400.0),
        Takedown::Punch => (2_320.0, 2_490.0),
    };
    let x = ((t - a) / (b - a)).clamp(0.0, 1.0);
    x * x * x * (x * (6.0 * x - 15.0) + 10.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takedown {
    Spin,
    Flip,
    Punch,
}

impl Takedown {
    pub const ALL: [Takedown; 3] = [Takedown::Spin, Takedown::Flip, Takedown::Punch];

    /// Its name in the journal and in the preview's file names.
    pub fn name(self) -> &'static str {
        match self {
            Takedown::Spin => "coup-de-pied-retourne",
            Takedown::Flip => "salto-avant",
            Takedown::Punch => "coup-de-poing",
        }
    }

    /// From a name or a number (0 to 2), for `DARNER_MOD_GOJO_TAKEDOWN`.
    pub fn parse(s: &str) -> Option<Takedown> {
        match s.trim() {
            "0" | "spin" | "coup-de-pied-retourne" => Some(Takedown::Spin),
            "1" | "flip" | "salto" | "salto-avant" => Some(Takedown::Flip),
            "2" | "punch" | "poing" | "coup-de-poing" => Some(Takedown::Punch),
            _ => None,
        }
    }

    /// Where the drawn body strikes from, once it has closed in: how far back from the target and how far above it
    /// (metres, the body facing it): V4's geometry, validated in video (until V4.1 the player itself was put there).
    /// The flip higher (its heel comes down onto the shoulder), the punch a straight arm's length away.
    pub fn reach_place(self) -> (f32, f32) {
        match self {
            Takedown::Spin => (1.15, 0.55),
            Takedown::Flip => (0.95, 1.0),
            Takedown::Punch => (1.36, 0.3),
        }
    }

    /// How far the drawn body closes in on the target as it loads the strike (metres forward and up, the body facing
    /// it): the player is put that much further back and lower ([`Takedown::air_place`]), so that before the strike
    /// the target is ahead of it and higher on the screen, beside it, not hidden under its legs (V4.1, the player
    /// 05/12: "mets-les un peu plus devant moi, avec la caméra que j'ai ils sont en bas"); [`closed`] says how far it
    /// has come.
    pub fn closing(self) -> (f32, f32) {
        match self {
            Takedown::Spin => (0.40, 0.40),
            Takedown::Flip => (0.35, 0.50),
            Takedown::Punch => (0.45, 0.25),
        }
    }

    /// From where the player is put to the target, the body facing it: how far and how far above it (metres).
    pub fn stand_place(self) -> (f32, f32) {
        let ((back, high), (fore, up)) = (self.reach_place(), self.closing());
        (back + fore, high - up)
    }

    /// Where the player is put for the strike, from the target: how far back along the view, how far to the view's
    /// left (the target on its right, beside it from the camera behind) and how far up (metres); the player turned
    /// to face the target.
    pub fn air_place(self) -> (f32, f32, f32) {
        let (far, high) = self.stand_place();
        let aside = AIR_ASIDE.min(0.5 * far);
        ((far * far - aside * aside).sqrt(), aside, high)
    }

    /// The target's velocity when the strike lands (m/s, in the frame of the view: forward, to the player's right,
    /// up), for the 120 ms before the game holds it falling straight down (V4, 05/12: each strike throws it its own
    /// way, the way the blow goes: the spinning kick's instep sweeps it to the player's left, the heel drives it
    /// straight down, the fist sends it back along the view; until then all three threw it 4 m/s along the view).
    /// A track that declares its own throw (V7.1, [`crate::baked::Track::throw`]: the instep's real direction at
    /// the hit) has that one when it is drawn.
    pub fn throw(self) -> [f32; 3] {
        if let Some(v) = clip(self, style(self)).and_then(|c| c.track().throw) {
            return v;
        }
        match self {
            Takedown::Spin => [2.0, -7.0, -28.0],
            Takedown::Flip => [1.5, 0.0, -34.0],
            Takedown::Punch => [8.0, 0.0, -22.0],
        }
    }
}

/// A pose of our drawing, in the frame of the body as drawn. Every field at zero (or none) changes nothing, so the
/// other techniques' poses (legs, hands and lean only) are put on as before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// Each leg's foot (right first) with its weight (0 to 1: blended from the leg as the title has it).
    pub legs: [Option<(Kick, f32)>; 2],
    /// Each hand (right first) with its weight.
    pub hands: [Option<(Grip, f32)>; 2],
    /// The upper body leant to the left (degrees, see [`scene::lean`]).
    pub lean: f32,
    /// The turn past facing the target (degrees, heading rising: to the left); turned by the caller.
    pub spin: f32,
    /// The forward flip (degrees about the body's right, the head going forward), about [`Pose::pivot`].
    pub flip: f32,
    /// A move of the whole drawing (body frame, metres), after the flip and the roll.
    pub shift: [f32; 3],
    /// The whole drawing rolled to the left about the body's forward (degrees: its top going to its left), about
    /// [`Pose::pivot`], after the flip (V4, 05/12: the spinning kick's body laid along the kick, a long line from the
    /// raised hand to the foot; [`Pose::lean`] tilts the upper body alone).
    pub roll: f32,
    /// The chest turned against the hips about the vertical (degrees, positive to the left like the spin).
    pub twist: f32,
    /// The spine curled forward (degrees; negative: arched back), half at the pelvis and half at the chest.
    pub bend: f32,
    /// The head against the chest: turned (to the left), nodded (down), tilted (to its left), in degrees.
    pub head: [f32; 3],
    /// Each shoulder moved with its arm (body frame, metres, at most 7 cm), right first.
    pub shoulders: [[f32; 3]; 2],
    /// Where each elbow goes (body frame direction), right first; none: down and outward.
    pub elbows: [Option<[f32; 3]>; 2],
    /// The point the flip turns about (body frame, metres from the pelvis): the centre of mass, forward of the belly
    /// when tucked.
    pub pivot: [f32; 3],
    /// The pose is set in the frame of the way the skeleton faces (its shoulders and hips together: what the game
    /// turns to the heading it wants, `skeleton_heading`), not in that of its thighs alone ([`scene::body_frame`]),
    /// which a stance turns a few degrees (5.7 on the player's character standing: a strike 10 cm aside of its mark
    /// at a metre). False for the other techniques' poses: put on as before.
    pub facing: bool,
    /// A track made in Blender put on first (V5, [`crate::baked`]): which, at what choreography time (ms), with what
    /// weight; the rest of the pose goes on top as corrections.
    pub baked: Option<(Clip, f32, f32)>,
    /// Each hand's shape alone (right first) with its weight, after the rest (a fist on a baked arm).
    pub shapes: [Option<(HandPose, f32)>; 2],
    /// A baked strike brought onto its mark (V5, the dynamic contact correction): which strike, where it must land
    /// (body frame from the pelvis at rest), at what time of the track, how much. The whole body is moved by what the
    /// track put on this skeleton misses there (its proportions are not the model's the track was made on), so the
    /// strike keeps its drawn line (a straight arm stays straight).
    pub aim: Option<(Takedown, [f32; 3], f32, f32)>,
}

impl Pose {
    /// Nothing changed.
    pub const NONE: Pose = Pose {
        legs: [None, None],
        hands: [None, None],
        lean: 0.0,
        spin: 0.0,
        flip: 0.0,
        shift: [0.0; 3],
        roll: 0.0,
        twist: 0.0,
        bend: 0.0,
        head: [0.0; 3],
        shoulders: [[0.0; 3]; 2],
        elbows: [None, None],
        pivot: [0.0; 3],
        facing: false,
        baked: None,
        shapes: [None, None],
        aim: None,
    };

    /// The pose blended by `w` (0: nothing changed) from the body as the title has it; the spin is the caller's.
    fn weighted(mut self, w: f32) -> Pose {
        let w = w.clamp(0.0, 1.0);
        for leg in self.legs.iter_mut().flatten() {
            leg.1 *= w;
        }
        for hand in self.hands.iter_mut().flatten() {
            hand.1 *= w;
        }
        self.lean *= w;
        self.flip = wrap(self.flip) * w;
        self.shift = self.shift.map(|v| v * w);
        self.roll *= w;
        self.twist *= w;
        self.bend *= w;
        self.head = self.head.map(|v| v * w);
        self.shoulders = self.shoulders.map(|s| s.map(|v| v * w));
        if let Some(b) = self.baked.as_mut() {
            b.2 *= w;
        }
        for shape in self.shapes.iter_mut().flatten() {
            shape.1 *= w;
        }
        if let Some(a) = self.aim.as_mut() {
            a.3 *= w;
        }
        self
    }
}

/// 0 before `from`, 1 after `to`, eased between.
pub fn ramp(age: u64, from: u64, to: u64) -> f32 {
    let k = ((age as f32 - from as f32) / (to.saturating_sub(from).max(1)) as f32).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

// The body's proportions (the player's character standing, read in the game: `modmenu\preview\gojo-debout.txt`),
// metres in the body's frame from the pelvis.
/// The right shoulder (the upper arm's joint).
const SHOULDER: [f32; 3] = [0.0, 0.19, 0.40];
/// The right hip (the thigh's joint).
const HIP: [f32; 3] = [0.0, 0.095, -0.095];
/// The chest's joint (`SKEL_Spine3`): where the upper half of the spine's curl turns.
const CHEST: [f32; 3] = [0.0, 0.0, 0.19];
/// A leg from the hip to the ankle, an arm from the shoulder to the wrist.
const LEG: f32 = 0.89;
const ARM: f32 = 0.57;
/// The head's centre above the pelvis.
const HEAD: f32 = 0.6;

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let n = dot(a, a).sqrt().max(1e-6);
    scale(a, 1.0 / n)
}

fn mirror(a: [f32; 3], side: f32) -> [f32; 3] {
    [a[0], a[1] * side, a[2]]
}

/// `local` (forward, right, up) turned forward about the right by `degrees` (the head going forward).
fn flipped(local: [f32; 3], degrees: f32) -> [f32; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [local[0] * c + local[2] * s, local[1], -local[0] * s + local[2] * c]
}

/// `local` turned to the left about the vertical by `degrees` (as the body turns).
fn turned(local: [f32; 3], degrees: f32) -> [f32; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [local[0] * c + local[1] * s, -local[0] * s + local[1] * c, local[2]]
}

/// `local` rolled to the left about the forward by `degrees` (its top going to the left), however far.
fn rolled(local: [f32; 3], degrees: f32) -> [f32; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [local[0], local[1] * c - local[2] * s, local[1] * s + local[2] * c]
}

/// A point of the body before the pose's flip, roll and move, put where they take it (body frame).
fn placed_by(pose: &Pose, local: [f32; 3]) -> [f32; 3] {
    add(add(rolled(flipped(sub(local, pose.pivot), pose.flip), pose.roll), pose.pivot), pose.shift)
}

/// Where a point must be before the pose's flip, roll and move for them to take it to `at` (body frame): to aim a
/// foot or a hand at a mark.
fn unplaced(pose: &Pose, at: [f32; 3]) -> [f32; 3] {
    add(flipped(rolled(sub(sub(at, pose.shift), pose.pivot), -pose.roll), -pose.flip), pose.pivot)
}

/// `local` tilted to the left about the forward by `degrees` (as [`scene::lean`] tilts the upper body).
fn tilted(local: [f32; 3], degrees: f32) -> [f32; 3] {
    let (s, c) = degrees.clamp(-80.0, 80.0).to_radians().sin_cos();
    [local[0], local[1] * c - local[2] * s, local[1] * s + local[2] * c]
}

/// A point fixed in the world before the turn (forward: towards the target) as seen by the body turned by `spin`.
fn to_body(v: [f32; 3], spin: f32) -> [f32; 3] {
    let (s, c) = spin.to_radians().sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

/// A point (or a direction) given on the chest standing straight, where the pose's twist, curl and lean put it: the
/// same turns as [`apply`] gives the upper body, so that a hand can be set relative to the chest.
fn on_chest(pose: &Pose, local: [f32; 3], point: bool) -> [f32; 3] {
    let half = pose.bend / 2.0;
    let mut p = turned(local, pose.twist);
    p = flipped(p, half);
    if point {
        let pivot = flipped(turned(CHEST, pose.twist), half);
        p = add(flipped(sub(p, pivot), half), pivot);
    } else {
        p = flipped(p, half);
    }
    tilted(p, pose.lean)
}

/// The shoulder of `side` (1 right, -1 left) with the pose's move, on the chest standing straight.
fn shoulder(pose: &Pose, side: f32) -> [f32; 3] {
    add(mirror(SHOULDER, side), pose.shoulders[if side > 0.0 { 0 } else { 1 }])
}

/// A hand set on the chest: the wrist at `at`, the fingers along `fingers`, the palm towards `palm` (chest standing
/// straight, `side` mirrored: given for the right hand).
fn on_chest_hand(pose: &Pose, side: f32, at: [f32; 3], fingers: [f32; 3], palm: [f32; 3], hand: HandPose) -> Grip {
    Grip {
        at: on_chest(pose, mirror(at, side), true),
        fingers: on_chest(pose, mirror(fingers, side), false),
        palm: on_chest(pose, mirror(palm, side), false),
        hand: Some(hand),
    }
}

/// An arm held out straight from its shoulder along `dir` (chest standing straight, mirrored by `side`): the hand
/// aimed just past the arm's reach, which [`scene::reach`] stops at (aimed far, at 1.3 m, the arm snapped out in a
/// frame: the hand reached its full stretch in the first quarter of the move).
fn arm_straight(pose: &Pose, side: f32, dir: [f32; 3], palm: [f32; 3], hand: HandPose) -> Grip {
    let d = unit(mirror(dir, side));
    let at = add(shoulder(pose, side), scale(d, ARM * 1.04));
    Grip { at: on_chest(pose, at, true), fingers: on_chest(pose, d, false), palm: on_chest(pose, mirror(palm, side), false), hand: Some(hand) }
}

/// V4.2: an arm held out from its shoulder along `dir`, the wrist `reach` of the arm's length away (0.85-0.9: the elbow
/// bent 50 to 60 degrees, toward the pose's elbow pole), the fingers along `fingers` (chest standing straight, mirrored
/// by `side`): extended, never locked (V4.1's [`arm_straight`] read as a stiff V).
fn arm_bent(pose: &Pose, side: f32, dir: [f32; 3], reach: f32, fingers: [f32; 3], palm: [f32; 3], hand: HandPose) -> Grip {
    let at = add(shoulder(pose, side), scale(unit(mirror(dir, side)), ARM * reach));
    Grip { at: on_chest(pose, at, true), fingers: on_chest(pose, unit(mirror(fingers, side)), false), palm: on_chest(pose, mirror(palm, side), false), hand: Some(hand) }
}

/// The left hand in its trouser pocket (Gojo's), or the right (`side` 1): the wrist at the hip, the fingers in.
fn pocket(side: f32) -> Grip {
    Grip { at: [0.05, 0.172 * side, -0.07], fingers: unit([0.2, -0.05 * side, -1.0]), palm: [0.0, -side, 0.0], hand: Some(HAND_RELAXED) }
}

/// A hand hanging at ease, the elbow a little bent (`forward`: how far before the hip, metres).
fn hang(side: f32, forward: f32) -> Grip {
    Grip { at: [0.06 + forward, 0.24 * side, -0.14 + forward * 0.4], fingers: unit([0.1 + forward, 0.05 * side, -1.0]), palm: [0.0, -side, 0.0], hand: Some(HAND_RELAXED) }
}

/// A foot on the way from `a` to `b` round the hip of `side` (1 right), `k` of the way: along the arc, its distance
/// from the hip mixed (a leg swung straight stays straight; through the chord it folded half way).
fn arc_leg(a: Kick, b: Kick, side: f32, k: f32) -> Kick {
    let hip = mirror(HIP, side);
    let (da, db) = (sub(a.at, hip), sub(b.at, hip));
    let (la, lb) = (dot(da, da).sqrt(), dot(db, db).sqrt());
    let (ua, ub) = (unit(da), unit(db));
    let angle = dot(ua, ub).clamp(-1.0, 1.0).acos();
    let dir = if angle < 1e-3 { ua } else { add(scale(ua, ((1.0 - k) * angle).sin() / angle.sin()), scale(ub, (k * angle).sin() / angle.sin())) };
    let mix = |p: [f32; 3], q: [f32; 3]| unit(add(scale(p, 1.0 - k), scale(q, k)));
    Kick { at: add(hip, scale(dir, la + (lb - la) * k)), toes: mix(a.toes, b.toes), knee: mix(a.knee, b.knee) }
}

/// The elbow's pole for a hand in its pocket: back and outward.

fn elbow_pocket(side: f32) -> [f32; 3] {
    [-0.7, 0.7 * side, -0.2]
}

/// Two poles mixed (0: `a`).
fn pole_mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    add(scale(a, 1.0 - k), scale(b, k))
}

/// The elbow's pole when nothing asks otherwise: down and outward, as [`scene::reach`] has it.
fn elbow_down(side: f32) -> [f32; 3] {
    [0.0, 0.5 * side, -1.0]
}

/// A hand sign between two (0: `a`).
fn hand_mix(a: HandPose, b: HandPose, k: f32) -> HandPose {
    a.mix(&b, k)
}

/// Where the target's body is, as seen by the body turned by `spin`: `toward` metres from its axis towards the
/// player, `side` to the player's right, `up` above its pelvis (it faces the player, its pelvis `air_place` away), at
/// `age` (thrown after the strike the strike's way, [`Takedown::throw`], as the game throws it; the eyes follow it
/// down 3 m at most).
fn on_target(kind: Takedown, spin: f32, age: f32, toward: f32, side: f32, up: f32) -> [f32; 3] {
    // Further and higher until the body has closed in (V4.1).
    let ((back, high), (fore, rise)) = (kind.reach_place(), kind.closing());
    let left = 1.0 - closed(kind, age);
    let (back, high) = (back + fore * left, high - rise * left);
    let fall = ((age - C_STRIKE as f32) / 1000.0).clamp(0.0, 0.12);
    let v = kind.throw();
    let drop = (-v[2] * ((age - C_STRIKE as f32) / 1000.0).max(0.0)).min(3.0);
    to_body([back + v[0] * fall - toward, side + v[1] * fall, -high - drop + up], spin)
}

/// The head turned and nodded towards `target` (body frame), as far as a neck goes: past 70 degrees aside it eases
/// back towards the front (a target behind is let go of, then found again on the other side).
fn look(pose: &Pose, target: [f32; 3]) -> [f32; 2] {
    let side = wrap((-target[1]).atan2(target[0]).to_degrees() - pose.twist);
    let a = side.abs();
    let yaw = if a <= 70.0 { side } else { side.signum() * 70.0 * (180.0 - a) / 110.0 };
    let flat = (target[0] * target[0] + target[1] * target[1]).sqrt();
    let pitch = (-(target[2] - HEAD)).atan2(flat.max(0.05)).to_degrees() - 0.8 * pose.bend;
    [yaw, pitch.clamp(-35.0, 55.0)]
}

/// Gojo floating at ease (V4): a slow breath of the whole drawing (1 Hz, 1.2 cm, the same every time), let go as he
/// moves from `until`.
fn bob(t: f32, until: u64) -> f32 {
    0.012 * (t / 1000.0 * std::f32::consts::TAU).sin() * (1.0 - ramp(t as u64, until, until + 90))
}

/// A leg floating at ease (V4: controlled levitation, never a body hanging straight): the legs together, the right
/// knee a little forward, the toes soft.
fn idle_leg(side: f32) -> Kick {
    if side > 0.0 {
        Kick { at: [0.06, 0.07, -0.93], toes: [0.35, 0.05, -1.0], knee: [1.0, 0.05, 0.15] }
    } else {
        Kick { at: [-0.03, -0.06, -0.94], toes: [0.3, -0.05, -1.0], knee: [1.0, -0.05, 0.08] }
    }
}

/// Settled after the strike, ready for the blink down: the right foot drawn before the left, both knees soft.
fn settle_leg(side: f32) -> Kick {
    if side > 0.0 {
        Kick { at: [0.10, 0.02, -0.84], toes: [0.4, -0.05, -1.0], knee: [1.0, 0.0, 0.25] }
    } else {
        Kick { at: [-0.04, -0.09, -0.86], toes: [0.3, -0.05, -1.0], knee: [1.0, -0.05, 0.2] }
    }
}

/// The spinning kick's turn (degrees): at ease, wound back to the right, then a turn and a quarter bursting into the
/// strike, the hit felt (35 ms slower, never frozen), the turn carried on past it, settled side-on to the target
/// (looking at it over his shoulder); facing it again at the blink down.
pub fn spin_turn(age: u64) -> f32 {
    spin_turn_at(drawn(age))
}

/// On a smooth curve (its speed never jumps): out of the coil from rest, fastest while he is drawn in (2 000 degrees a
/// second), slower as the leg and the arms open (1 100 on the hit, as a skater opening), slower still the 35 ms after
/// the hit (the hit felt), carried on, settled.
fn spin_keys() -> [Key<f32>; 12] {
    use Ease::*;
    [
        key(UP, 0.0, Linear),
        key(2_010, -2.0, InOut(2.0)),
        key(2_190, -40.0, InOut(2.0)),
        key(2_225, -44.0, Linear).corner(),
        key(2_330, 100.0, Linear),
        key(2_420, 330.0, Linear),
        key(C_STRIKE, 450.0, Linear),
        key(C_STRIKE + 35, 461.0, Linear),
        key(C_STRIKE + 150, 490.0, Linear),
        key(C_STRIKE + 290, 474.0, InOut(2.0)),
        key(C_DOWN - 40, 470.0, InOut(2.0)).corner(),
        key(C_DOWN + 1, 360.0, Step),
    ]
}

fn spin_turn_at(t: f32) -> f32 {
    sample(&spin_keys(), t, true)
}

/// The flip's turn (degrees, forward): at ease, the lean back of the spring, the throw into the tuck, the fast
/// tucked turn, the opening that slows it as the leg goes up, the axe's instant at the top, the heel brought down
/// past the whole turn, the hit felt, given back after.
pub fn flip_turn(age: u64) -> f32 {
    sample(&flip_keys(), drawn(age), false)
}

fn flip_keys() -> [Key<f32>; 13] {
    use Ease::*;
    [
        key(UP, 0.0, Linear),
        key(2_000, 0.0, Linear),
        key(2_090, -14.0, InOut(2.0)),
        key(2_130, -11.0, Linear),
        key(2_200, 60.0, In(2.0)),
        key(2_320, 270.0, Linear),
        key(2_400, 335.0, Out(1.6)),
        key(2_420, 343.0, Out(1.4)),
        key(C_STRIKE, 378.0, In(1.5)),
        key(C_STRIKE + 35, 379.0, Out(3.0)),
        key(C_STRIKE + 190, 370.0, InOut(2.0)),
        key(C_DOWN - 40, 360.0, InOut(2.0)),
        key(C_DOWN + 1, 360.0, Linear),
    ]
}

/// The punch's hips (degrees): bladed at ease, wound back, driven round into the punch, the hit felt, recoiling,
/// side-on at ease, facing the target at the blink down.
fn punch_hips(t: f32) -> f32 {
    use Ease::*;
    sample(
        &[
            key(UP, -15.0, Linear),
            key(2_050, -15.0, Linear),
            key(2_250, -30.0, InOut(2.0)),
            key(2_390, -42.0, InOut(2.0)),
            key(2_475, 18.0, InOut(1.4)),
            key(C_STRIKE, 24.0, Out(2.0)),
            key(C_STRIKE + 35, 25.0, Out(3.0)),
            key(C_STRIKE + 140, 12.0, Out(2.0)),
            key(C_DOWN - 40, -10.0, InOut(2.0)),
            key(C_DOWN + 1, 0.0, Step),
        ],
        t,
        false,
    )
}

/// TAKE-DOWN's pose of the body for `kind` at `age` (ms, the game's time), from the blink into the air ([`UP`]) to
/// [`END`]; [`Pose::NONE`] outside. The whole pose from the blink (the teleport hides the cut), let go around the blink
/// down. Drawn at the choreography's time [`drawn`] (V4.1: a little slower than the game's).
pub fn strike(kind: Takedown, age: u64) -> Pose {
    if !(UP..END).contains(&age) {
        return Pose::NONE;
    }
    let t = drawn(age);
    let mut pose = match kind {
        _ if clip(kind, style(kind)).is_some() => baked_pose(kind, clip(kind, style(kind)).unwrap_or(Clip::PunchB), t),
        Takedown::Spin => spin_pose(t),
        Takedown::Flip => flip_pose(t),
        Takedown::Punch => punch_pose(t),
    };
    // Closing in on the target from where the player was put (V4.1, [`Takedown::closing`]): the whole drawing. A
    // baked track has its own (its root's motion, made with the target where the game puts it).
    if pose.baked.is_none() {
        let ((fore, up), k) = (kind.closing(), closed(kind, t));
        pose.shift = add(pose.shift, to_body([fore * k, 0.0, up * k], pose.spin));
    }
    pose.facing = true;
    pose.weighted(1.0 - ramp(age, DOWN - 30, DOWN + 70))
}

/// How TAKE-DOWN's strikes are drawn (V5, 05/12/2026): V4's procedural poses (the default until the player chooses), or
/// one of the three versions made in Blender ([`crate::baked`], `scripts/blender/chor_v5.py`): A élégante et
/// minimaliste, B dynamique, C surnaturelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// V4.2 (05/12 nuit, the game's default since): V4.1's procedural strikes with what V7.1 taught (the player kept
    /// V4.1 over V7.1 but asked for V7.1's arms): no arm thrown out straight (V4.1's spinning kick held both arms locked
    /// in a V, 164 degrees apart, from 120 ms before the hit to 45 after; its flip a V overhead, a T at the top of the
    /// axe, both arms locked behind on the heel), the elbows bent and placed, the joints of a real body (Mixamo's
    /// spinning kick at the hit: 130 degrees apart, the elbows bent). [`Style::V4`] is V4.1 as it was.
    V42,
    V4,
    A,
    B,
    C,
    /// V6 (05/12): the track of a file ([`Clip::FileSpin`]...), played as it is (no aim, no hand shape): the preview's
    /// check that a retargeted animation keeps its quality. Never set by the game.
    File,
}

impl Style {
    /// The first is the default ([`style`]).
    pub const ALL: [Style; 6] = [Style::V42, Style::V4, Style::A, Style::B, Style::C, Style::File];

    pub fn parse(s: &str) -> Option<Style> {
        match s.trim().to_ascii_lowercase().as_str() {
            "v42" | "v4.2" | "" => Some(Style::V42),
            "v4" | "v41" | "v4.1" => Some(Style::V4),
            "a" | "v5a" => Some(Style::A),
            "b" | "v5b" | "v5" => Some(Style::B),
            "c" | "v5c" => Some(Style::C),
            "file" | "v6" => Some(Style::File),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Style::V42 => "v42",
            Style::V4 => "v4",
            Style::A => "a",
            Style::B => "b",
            Style::C => "c",
            Style::File => "file",
        }
    }
}

/// Each strike's style, an index of [`Style::ALL`]; [`UNSET`]: the default ([`default_style`]).
static STYLES: [std::sync::atomic::AtomicU8; 3] = [const { std::sync::atomic::AtomicU8::new(UNSET) }; 3];
const UNSET: u8 = u8::MAX;

/// LOCAL (V4.2, 05/12) `DARNER_MOD_TAKEDOWN_STYLE=v4.1` (or `v4`): TAKE-DOWN's strikes drawn as V4.1 (the player's way
/// back, `scripts\play-darner.ps1 -TakedownV41`); unset or `v4.2`: V4.2, the default. Read once.
fn default_style() -> Style {
    static DEFAULT: std::sync::OnceLock<Style> = std::sync::OnceLock::new();
    *DEFAULT.get_or_init(|| {
        std::env::var("DARNER_MOD_TAKEDOWN_STYLE")
            .ok()
            .and_then(|s| Style::parse(&s))
            .filter(|s| matches!(s, Style::V42 | Style::V4))
            .unwrap_or(Style::V42)
    })
}

fn kind_index(kind: Takedown) -> usize {
    Takedown::ALL.iter().position(|k| *k == kind).unwrap_or(0)
}

/// Draws `kind` in `style` from now on (for every caller: the game and the preview).
pub fn set_style(kind: Takedown, style: Style) {
    let v = Style::ALL.iter().position(|s| *s == style).unwrap_or(0) as u8;
    STYLES[kind_index(kind)].store(v, std::sync::atomic::Ordering::Relaxed);
}

/// How `kind` is drawn.
pub fn style(kind: Takedown) -> Style {
    match STYLES[kind_index(kind)].load(std::sync::atomic::Ordering::Relaxed) {
        UNSET => default_style(),
        v => Style::ALL[(v as usize).min(Style::ALL.len() - 1)],
    }
}

/// Whether `kind` is drawn by a track made in Blender.
pub fn v5(kind: Takedown) -> bool {
    clip(kind, style(kind)).is_some()
}

/// Whether `kind` is drawn as V4.2 ([`Style::V42`]) rather than V4.1.
fn v42(kind: Takedown) -> bool {
    style(kind) == Style::V42
}

/// The track of `kind` in `style` (none for V4).
pub fn clip(kind: Takedown, style: Style) -> Option<Clip> {
    use Clip::*;
    Some(match (kind, style) {
        (_, Style::V4 | Style::V42) => return None,
        (Takedown::Spin, Style::A) => SpinA,
        (Takedown::Spin, Style::B) => SpinB,
        (Takedown::Spin, Style::C) => SpinC,
        (Takedown::Flip, Style::A) => FlipA,
        (Takedown::Flip, Style::B) => FlipB,
        (Takedown::Flip, Style::C) => FlipC,
        (Takedown::Punch, Style::A) => PunchA,
        (Takedown::Punch, Style::B) => PunchB,
        (Takedown::Punch, Style::C) => PunchC,
        (Takedown::Spin, Style::File) => FileSpin,
        (Takedown::Flip, Style::File) => FileFlip,
        (Takedown::Punch, Style::File) => FilePunch,
    })
}

/// Where a V5 strike must land (body frame from the pelvis at rest), on the target where the game puts it
/// ([`Takedown::stand_place`]), from the game's standing skeleton (as [`mark_on`] has it): the chest's front (half way
/// from the chest to the neck, 13 cm toward the player), the near shoulder by the neck (9 cm over: 4 by `mark_on`, 5
/// more for the limp target: the first V5 renders had every heel 5 cm in), the face (the head
/// and 9 cm toward the player, 3 cm short of the skin and 5 cm over: V5's first renders had the fist 5 cm into the face
/// with the forearm touching, and the target hangs limp, its head dropped). `scripts/blender/chor_v5.py` aims there
/// too.
pub fn v5_mark(kind: Takedown) -> [f32; 3] {
    let (far, high) = kind.stand_place();
    match kind {
        Takedown::Spin => [far - 0.1185, 0.0, 0.3585 - high],
        Takedown::Flip => [far - 0.0044, 0.1206, 0.535 - high],
        Takedown::Punch => [far - 0.153, 0.0, 0.662 - high],
    }
}

/// A strike of V5: the body from its Blender track (the root's motion and every bone), the hands' shapes on top (the
/// punch's right hand a fist while it strikes; the arms flung out of B's spin and flip a little open), the whole body
/// brought onto the strike's mark as it loads (the game's skeleton is not the model's the track was made on).
fn baked_pose(kind: Takedown, clip: Clip, t: f32) -> Pose {
    use Ease::*;
    if clip.file_var().is_some() {
        // Played as it is: the fidelity check of a retargeted animation (its own fingers, no move to a mark).
        return Pose { baked: Some((clip, t, 1.0)), facing: true, ..Pose::NONE };
    }
    let right = match kind {
        Takedown::Punch => {
            let fist = sample(&[key(UP, 0.0f32, Linear), key(2_100, 0.0, Linear), key(2_250, 1.0, InOut(2.0)), key(C_STRIKE + 120, 1.0, Linear), key(2_760, 0.0, InOut(2.0))], t, false);
            hand_mix(HAND_RELAXED, HAND_FIST, fist)
        }
        _ if matches!(clip, Clip::SpinB | Clip::FlipB) => hand_mix(HAND_OPEN, HAND_RELAXED, 0.5),
        _ => HAND_RELAXED,
    };
    let left = if matches!(clip, Clip::SpinB | Clip::FlipB) { hand_mix(HAND_OPEN, HAND_RELAXED, 0.5) } else { HAND_RELAXED };
    let aim = sample(&[key(UP, 0.0f32, Linear), key(2_250, 0.0, Linear), key(2_440, 1.0, InOut(2.0))], t, false);
    Pose {
        baked: Some((clip, t, 1.0)),
        aim: Some((kind, v5_mark(kind), C_STRIKE as f32, aim)),
        shapes: [Some((right, 1.0)), Some((left, 1.0))],
        facing: true,
        ..Pose::NONE
    }
}

/// The key poses of a strike (V4, the player: "une bibliothèque de poses artistiques", each one beautiful frozen):
/// their names and their moments in the game's time ([`game_time`] of the choreography's), for the preview's pose
/// sheets and the checks.
pub fn key_poses(kind: Takedown) -> Vec<(&'static str, u64)> {
    key_poses_drawn(kind).into_iter().map(|(name, c)| (name, game_time(c))).collect()
}

/// The key poses in the choreography's own time (a V5 track's own, from Blender).
pub fn key_poses_drawn(kind: Takedown) -> Vec<(&'static str, u64)> {
    if let Some(c) = clip(kind, style(kind)) {
        return c.track().keys.iter().map(|(n, ms)| (n.as_str(), *ms)).collect();
    }
    let v4: &'static [(&'static str, u64)] = match kind {
        Takedown::Spin => &[
            ("pose initiale", 1_960),
            ("anticipation", 2_100),
            ("armement", 2_210),
            ("accélération", 2_340),
            ("intermédiaire", 2_430),
            ("pré-impact", 2_475),
            ("impact", C_STRIKE),
            ("accompagnement", 2_620),
            ("récupération", 2_730),
            ("pose finale", 2_840),
        ],
        Takedown::Flip => &[
            ("pose initiale", 1_960),
            ("anticipation", 2_090),
            ("armement", 2_200),
            ("accélération", 2_290),
            ("intermédiaire", 2_380),
            ("pré-impact", 2_425),
            ("impact", C_STRIKE),
            ("accompagnement", 2_600),
            ("récupération", 2_730),
            ("pose finale", 2_840),
        ],
        Takedown::Punch => &[
            ("pose initiale", 1_960),
            ("anticipation", 2_250),
            ("armement", 2_390),
            ("accélération", 2_450),
            ("intermédiaire", 2_475),
            ("pré-impact", 2_490),
            ("impact", C_STRIKE),
            ("accompagnement", 2_590),
            ("récupération", 2_720),
            ("pose finale", 2_840),
        ],
    };
    v4.to_vec()
}

/// Hands lag their arms' turns by this much (overlapping action).
const HAND_LAG: f32 = 22.0;

/// How far before the target's axis each strike is aimed (metres), its skin measured against the target's skin in the
/// preview (V4: aimed at points, the v3 strikes went 3 to 6 cm into the body): the spinning kick's instep, the
/// punch's knuckles; the flip's heel how far over the shoulder.
const SPIN_REACH: f32 = 0.17;
const FLIP_LIFT: f32 = 0.09;
const PUNCH_REACH: f32 = 0.18;
/// V4.2: how much further out the flip's heel and the punch's fist are aimed than V4.1's, which the preview's skins
/// (contact report, 05/12) found 4 cm into the target at the hit; the whole body moved with the aim (the leg and the
/// arm still straight on the hit: moved alone, the mark bent them). The fist's 2.7 cm: its arm straight at its reach,
/// the lunge alone moves it (4.2 cm left it 2.2 short).
const V42_HEEL: f32 = 0.045;
const V42_FIST: f32 = 0.027;

/// The spinning kick (V4): from floating at ease (both hands in the pockets), he sinks and coils, the hips wound to
/// the right, the chest further, the knees drawn up, the arms wrapped to the right; the shoulders lead the burst, the
/// hips follow, the kicking knee chambered out to the side, the body laid along the kick as the leg unfolds (rolled
/// 40 degrees: one long line from the raised left hand through the body to the instep, the right arm down along the
/// leg, the left knee folded under: no propeller, no running); the turn carried on past the hit, the leg folding back,
/// the body righted, settled side-on with the hands back in the pockets, looking at the target over the shoulder.
fn spin_pose(t: f32) -> Pose {
    use Ease::*;
    let kind = Takedown::Spin;
    let spin = spin_turn_at(t);
    let mut pose = Pose { spin, ..Pose::NONE };
    let roll_keys = [
        key(UP, 0.0, Linear),
        key(2_330, 0.0, Linear),
        key(2_440, 24.0, InOut(1.8)),
        key(C_STRIKE, 40.0, Out(1.6)),
        key(C_STRIKE + 35, 41.0, Linear),
        key(C_STRIKE + 170, 14.0, InOut(2.0)),
        key(C_DOWN - 40, 3.0, InOut(2.0)),
    ];
    let path = [
        key(UP, [0.0, 0.0, 0.0], Linear),
        key(2_010, [0.0, 0.0, 0.0], Linear),
        key(2_190, [-0.03, 0.0, -0.07], InOut(2.0)),
        key(2_350, [0.02, 0.0, 0.06], InOut(1.8)),
        key(C_STRIKE, [-0.04, -0.02, 0.02], InOut(1.5)),
        key(C_STRIKE + 35, [-0.03, -0.02, 0.01], Linear),
        key(C_STRIKE + 200, [0.06, -0.04, -0.03], Out(2.0)),
        key(C_DOWN - 40, [0.05, -0.03, 0.0], InOut(2.0)),
    ];
    // The path is set along the view (forward, right, up), the body turned by the spin.
    let shift_at = |at: f32| {
        let v = sample(&path, at, true);
        add(to_body([v[0], v[1], 0.0], spin_turn_at(at)), [0.0, 0.0, v[2] + bob(at, 2_010)])
    };
    pose.roll = sample(&roll_keys, t, true);
    pose.shift = shift_at(t);
    pose.twist = sample(
        &[
            key(UP, 0.0, Linear),
            key(2_010, 0.0, Linear),
            key(2_190, -24.0, InOut(2.0)),
            key(2_225, -26.0, Out(2.0)),
            key(2_340, 22.0, InOut(1.8)),
            key(2_430, 16.0, InOut(2.0)),
            key(C_STRIKE, -4.0, In(1.6)),
            key(C_STRIKE + 35, -5.0, Linear),
            key(C_STRIKE + 130, 16.0, Out(2.0)),
            key(C_STRIKE + 280, -24.0, InOut(2.0)),
            key(C_DOWN - 40, -28.0, InOut(2.0)),
        ],
        t,
        true,
    );
    pose.lean = sample(
        &[
            key(UP, 3.0, Linear),
            key(2_010, 3.0, Linear),
            key(2_190, -6.0, InOut(2.0)),
            key(2_380, 0.0, InOut(2.0)),
            key(C_STRIKE, 16.0, Out(2.0)),
            key(C_STRIKE + 35, 16.0, Linear),
            key(C_STRIKE + 170, 4.0, InOut(2.0)),
            key(C_DOWN - 40, 5.0, InOut(2.0)),
        ],
        t,
        true,
    );
    pose.bend = sample(
        &[
            key(UP, -3.0, Linear),
            key(2_010, -3.0, Linear),
            key(2_190, 20.0, InOut(2.0)),
            key(2_340, 10.0, InOut(2.0)),
            key(C_STRIKE, -6.0, InOut(1.6)),
            key(C_STRIKE + 35, -6.0, Linear),
            key(C_STRIKE + 160, 12.0, InOut(2.0)),
            key(C_DOWN - 40, -2.0, InOut(2.0)),
        ],
        t,
        true,
    );
    // The instep on the target's chest: where it must be before the roll and the move of the strike's moment.
    let at_strike = Pose { roll: sample(&roll_keys, C_STRIKE as f32, true), shift: shift_at(C_STRIKE as f32), ..Pose::NONE };
    let toes_hit = unit([0.15, 0.95, 0.25]);
    let instep = unplaced(&at_strike, on_target(kind, 450.0, C_STRIKE as f32, SPIN_REACH, 0.0, 0.30));
    let hit = sub(instep, scale(toes_hit, 0.07));
    let impact = Kick { at: hit, toes: toes_hit, knee: [0.2, -0.1, 1.0] };
    let pressed = Kick { at: add(hit, [0.04, 0.0, 0.0]), ..impact };
    let right = sample(
        &[
            key(UP, idle_leg(1.0), Linear),
            key(2_010, idle_leg(1.0), Linear),
            key(2_190, Kick { at: [0.14, 0.02, -0.36], toes: [0.3, 0.0, -1.0], knee: [1.0, -0.4, 0.55] }, InOut(2.0)),
            key(2_225, Kick { at: [0.15, 0.0, -0.34], toes: [0.3, 0.0, -1.0], knee: [1.0, -0.4, 0.6] }, Linear),
            key(2_340, Kick { at: [0.16, 0.18, -0.32], toes: [0.2, 0.3, -1.0], knee: [1.0, 0.4, 0.8] }, InOut(1.8)),
            key(2_440, Kick { at: [0.10, 0.66, -0.06], toes: [0.2, 0.8, -0.4], knee: [0.3, 0.3, 1.0] }, InOut(1.6)),
            key(C_STRIKE, impact, In(1.4)),
            key(C_STRIKE + 35, pressed, Out(2.5)),
            key(C_STRIKE + 130, Kick { at: [0.18, 0.12, -0.52], toes: [0.4, 0.1, -1.0], knee: [1.0, 0.2, 0.5] }, InOut(1.8)),
            key(C_STRIKE + 260, Kick { at: [0.12, 0.04, -0.78], toes: [0.4, 0.0, -1.0], knee: [1.0, 0.05, 0.3] }, InOut(2.0)),
            key(C_DOWN - 40, settle_leg(1.0), InOut(2.0)),
        ],
        t,
        true,
    );
    // The left leg drawn up with the right in the coil, folded under through the turn, its foot tucked by the kicking
    // knee on the hit (the figure four), reaching down after.
    let left = sample(
        &[
            key(UP, idle_leg(-1.0), Linear),
            key(2_010, idle_leg(-1.0), Linear),
            key(2_190, Kick { at: [-0.10, -0.10, -0.86], toes: [0.2, -0.05, -1.0], knee: [1.0, -0.05, 0.1] }, InOut(2.0)),
            key(2_225, Kick { at: [-0.12, -0.10, -0.86], toes: [0.2, -0.05, -1.0], knee: [1.0, -0.05, 0.1] }, Linear),
            key(2_340, Kick { at: [0.04, -0.04, -0.56], toes: [0.3, 0.1, -1.0], knee: [1.0, -0.25, 0.35] }, InOut(1.8)),
            key(C_STRIKE, Kick { at: [0.10, 0.04, -0.50], toes: [0.35, 0.25, -1.0], knee: [1.0, -0.35, 0.45] }, InOut(1.6)),
            key(C_STRIKE + 35, Kick { at: [0.11, 0.04, -0.51], toes: [0.35, 0.25, -1.0], knee: [1.0, -0.35, 0.45] }, Linear),
            key(C_STRIKE + 150, Kick { at: [0.0, -0.10, -0.70], toes: [0.3, -0.1, -1.0], knee: [1.0, -0.1, 0.35] }, InOut(2.0)),
            key(C_DOWN - 40, settle_leg(-1.0), InOut(2.0)),
        ],
        t,
        true,
    );
    pose.legs = [Some((right, 1.0)), Some((left, 1.0))];
    // The arms: in the pockets, out and wrapped to the right in the coil (the right drawn back by the hip, the left
    // across to the right shoulder), drawn in tight for the turn, thrown out straight into the line (the left up past
    // the head, the right down along the kicking leg), the left swinging down before him after, back in the pockets.
    let h = t - HAND_LAG;
    let blade = hand_mix(HAND_OPEN, HAND_RELAXED, 0.25);
    let fist_soft = hand_mix(HAND_FIST, HAND_RELAXED, 0.4);
    let wind_r = on_chest_hand(&pose, 1.0, [-0.10, 0.30, 0.0], [-0.3, 0.2, -1.0], [0.0, -1.0, 0.0], fist_soft);
    let wind_l = on_chest_hand(&pose, -1.0, [0.26, -0.10, 0.30], [0.2, -1.0, 0.3], [0.0, 0.0, -1.0], fist_soft);
    let tight_r = on_chest_hand(&pose, 1.0, [0.27, -0.06, 0.20], [0.0, -1.0, 0.15], [0.0, 0.0, -1.0], fist_soft);
    let tight_l = on_chest_hand(&pose, -1.0, [0.22, 0.17, 0.36], [0.3, 0.0, 1.0], [0.0, -1.0, 0.0], fist_soft);
    // V4.2: the line kept (the left hand high, the right low by the leg) with the arms of a body (Mixamo's spinning
    // kick at the hit, V7.1): the left raised forward of the head, elbow bent out, the right low and out, elbow back.
    let new = v42(kind);
    let line_r = if new {
        arm_bent(&pose, 1.0, [0.18, 0.60, -0.78], 0.86, [0.35, 0.55, -0.75], [0.0, -1.0, 0.0], blade)
    } else {
        arm_straight(&pose, 1.0, [0.20, 0.42, -1.0], [0.0, -1.0, 0.0], blade)
    };
    let line_l = if new {
        arm_bent(&pose, -1.0, [0.32, 0.42, 0.85], 0.88, [0.45, 0.15, 1.0], [1.0, 0.0, 0.0], blade)
    } else {
        arm_straight(&pose, -1.0, [0.10, 0.30, 1.0], [1.0, 0.0, 0.0], blade)
    };
    let after_l = on_chest_hand(&pose, -1.0, [0.22, -0.02, 0.02], [0.4, -0.6, -0.5], [0.0, 0.0, -1.0], hand_mix(HAND_OPEN, HAND_RELAXED, 0.5));
    let right_hand = sample(
        &[
            key(UP, pocket(1.0), Linear),
            key(2_010, pocket(1.0), Linear),
            key(2_150, wind_r, Out(2.0)),
            key(2_225, wind_r, Linear),
            key(2_330, tight_r, InOut(1.8)),
            key(2_440, line_r, Out(1.6)),
            key(C_STRIKE + 45, line_r, Linear),
            key(C_STRIKE + 170, hang(1.0, 0.05), InOut(2.0)),
            key(C_DOWN - 40, pocket(1.0), InOut(2.0)),
        ],
        h,
        true,
    );
    let left_hand = sample(
        &[
            key(UP, pocket(-1.0), Linear),
            key(2_010, pocket(-1.0), Linear),
            key(2_150, wind_l, Out(2.0)),
            key(2_225, wind_l, Linear),
            key(2_330, tight_l, InOut(1.8)),
            key(2_440, line_l, Out(1.6)),
            key(C_STRIKE + 30, line_l, Linear),
            key(C_STRIKE + 130, after_l, Out(1.8)),
            key(C_STRIKE + 200, after_l, Linear),
            key(C_DOWN - 40, pocket(-1.0), InOut(2.0)),
        ],
        h,
        true,
    );
    pose.hands = [Some((right_hand, 1.0)), Some((left_hand, 1.0))];
    let ha = h as u64;
    let out = ramp(ha, 2_010, 2_150);
    let tight = ramp(ha, 2_225, 2_330);
    let back = ramp(ha, C_STRIKE + 170, C_DOWN - 40);
    // V4.2: the bent arms' elbows on the line: the low right's out and back, the raised left's out and down.
    let lined = if new { ramp(ha, 2_330, 2_440) } else { 0.0 };
    let pole = |side: f32, wound: [f32; 3], line: [f32; 3]| {
        pole_mix(pole_mix(pole_mix(pole_mix(elbow_pocket(side), wound, out), elbow_down(side), tight), line, lined), elbow_pocket(side), back)
    };
    pose.elbows = [Some(pole(1.0, [-0.8, 0.6, -0.3], [-0.5, 0.85, 0.1])), Some(pole(-1.0, [0.2, -0.8, -0.3], [0.1, -0.85, -0.5]))];
    // The eyes on the target all through (spotting it through the turn), the head kept nearer level than the body,
    // tilted at ease before and after, the chin down.
    let [yaw, pitch] = look(&pose, on_target(kind, spin, t, 0.0, 0.0, 0.45));
    let tilt = sample(&[key(UP, 8.0, Linear), key(2_010, 8.0, Linear), key(2_190, 2.0, InOut(2.0)), key(C_STRIKE + 160, 0.0, Linear), key(C_DOWN - 40, 10.0, InOut(2.0))], t, true);
    let chin = sample(&[key(UP, -5.0, Linear), key(2_010, -5.0, Linear), key(2_190, 4.0, InOut(2.0)), key(C_STRIKE, 2.0, InOut(2.0)), key(C_DOWN - 40, -6.0, InOut(2.0))], t, true);
    pose.head = [yaw, pitch + chin, tilt - 0.5 * (pose.lean + pose.roll)];
    pose
}

/// The front flip into a heel drop (V4): from floating at ease, the spring (a dip, the arms swung up overhead, the back
/// arched, the eyes up), the throw into a tight tuck (knees to the chest, hands on the shins, chin in) turning fast on
/// an arc up and forward, the opening (the right leg leading up overhead, the left knee kept folded: no gymnast's
/// split; the arms up with it), the axe's instant at the top, the heel brought down onto the shoulder with the arms
/// slammed down behind and the body crunching over the knee, through, recoiling, righted, looking down at the fall.
fn flip_pose(t: f32) -> Pose {
    use Ease::*;
    let kind = Takedown::Flip;
    let mut pose = Pose { flip: sample(&flip_keys(), t, false), ..Pose::NONE };
    let pivot_keys = [
        key(UP, [0.02, 0.0, 0.05], Linear),
        key(2_090, [0.0, 0.0, 0.08], InOut(2.0)),
        key(2_200, [0.15, 0.0, 0.0], InOut(2.0)),
        key(2_320, [0.15, 0.0, 0.01], Linear),
        key(2_410, [0.05, 0.0, 0.07], InOut(2.0)),
        key(C_STRIKE, [0.03, 0.0, 0.05], InOut(2.0)),
        key(C_DOWN - 40, [0.02, 0.0, 0.05], InOut(2.0)),
    ];
    pose.pivot = sample(&pivot_keys, t, false);
    // The body's path: a dip, up as he springs, an arc over, down onto the target with the heel, on down after it.
    // V4.2: the whole body V42_HEEL higher on the hit with the heel's mark (the leg kept straight, the heel out of the
    // shoulder).
    let up = if v42(kind) { V42_HEEL } else { 0.0 };
    let path = [
        key(UP, [0.0, 0.0, 0.0], Linear),
        key(2_000, [0.0, 0.0, 0.0], Linear),
        key(2_090, [-0.03, 0.0, -0.05], InOut(2.0)),
        key(2_200, [0.04, 0.0, 0.20], InOut(1.8)),
        key(2_330, [0.10, 0.0, 0.30], InOut(2.0)),
        key(2_420, [0.12, 0.0, 0.25], InOut(2.0)),
        key(C_STRIKE, [0.13, 0.0, 0.02 + up], In(1.5)),
        key(C_STRIKE + 35, [0.13, 0.0, -0.02 + up], Out(3.0)),
        key(C_STRIKE + 200, [0.12, 0.0, -0.10 + up * 0.5], InOut(2.0)),
        key(C_DOWN - 40, [0.06, 0.0, -0.04], InOut(2.0)),
    ];
    let shift_at = |at: f32| add(sample(&path, at, true), [0.0, 0.0, bob(at, 2_000)]);
    pose.shift = shift_at(t);
    pose.bend = sample(
        &[
            key(UP, 2.0, Linear),
            key(2_000, 2.0, Linear),
            key(2_090, -22.0, InOut(2.0)),
            key(2_200, 60.0, InOut(1.8)),
            key(2_260, 72.0, Out(2.0)),
            key(2_330, 68.0, Linear),
            key(2_390, 8.0, Out(2.0)),
            key(2_420, -6.0, InOut(2.0)),
            key(C_STRIKE, 32.0, In(2.0)),
            key(C_STRIKE + 35, 34.0, Linear),
            key(C_STRIKE + 200, 22.0, InOut(2.0)),
            key(C_DOWN - 40, 8.0, InOut(2.0)),
        ],
        t,
        false,
    );
    pose.head = sample(
        &[
            key(UP, [0.0, 10.0, 6.0], Linear),
            key(2_000, [0.0, 10.0, 6.0], Linear),
            key(2_090, [0.0, -25.0, 0.0], InOut(2.0)),
            key(2_200, [0.0, 40.0, 0.0], InOut(2.0)),
            key(2_330, [0.0, 42.0, 0.0], Linear),
            key(2_420, [0.0, 10.0, 0.0], Out(2.0)),
            key(C_STRIKE, [0.0, 30.0, 0.0], In(2.0)),
            key(C_STRIKE + 200, [0.0, 35.0, 8.0], InOut(2.0)),
            key(C_DOWN - 40, [0.0, 30.0, 10.0], InOut(2.0)),
        ],
        t,
        true,
    );
    // The heel on the target's shoulder by the neck (on the right leg's side): the ankle a little over it, where it
    // must be before the flip and the move of the strike's moment.
    let at_strike = Pose { flip: wrap(sample(&flip_keys(), C_STRIKE as f32, false)), pivot: sample(&pivot_keys, C_STRIKE as f32, false), shift: shift_at(C_STRIKE as f32), ..Pose::NONE };
    // V4.2: the heel 4.5 cm higher (the preview's skins: V4.1's heel 4.2 cm into the shoulder at the hit, touching
    // 10 ms before it).
    let lift = if v42(kind) { FLIP_LIFT + V42_HEEL } else { FLIP_LIFT };
    let mark = add(on_target(kind, 0.0, C_STRIKE as f32, 0.02, 0.12, 0.47), [0.0, 0.0, lift]);
    let heel = unplaced(&at_strike, mark);
    let tuck = |side: f32, k: f32| Kick { at: [0.22 + 0.02 * k, 0.11 * side, -0.20 + 0.02 * k], toes: [0.4, 0.0, -1.0], knee: [1.0, 0.0, 0.9] };
    let struck = Kick { at: heel, toes: [0.55, 0.0, 0.8], knee: [0.0, 0.0, 1.0] };
    // The axe's top: the leg straight up and forward (40 degrees), then brought down round the hip to the heel's mark
    // (along the arc, faster and faster: through the chord the knee folded half way down).
    let top = Kick { at: add(HIP, scale(unit([0.208, 0.0, 0.978]), 0.88)), toes: [0.9, 0.0, 0.1], knee: [-1.0, 0.0, 0.2] };
    let pressed = Kick { at: add(heel, [-0.02, 0.0, -0.08]), ..struck };
    let right = sample(
        &[
            key(UP, idle_leg(1.0), Linear),
            key(2_000, idle_leg(1.0), Linear),
            key(2_090, Kick { at: [0.04, 0.09, -0.86], toes: [0.3, 0.0, -1.0], knee: [1.0, 0.0, 0.2] }, InOut(2.0)),
            key(2_200, tuck(1.0, 0.0), InOut(1.6)),
            key(2_330, tuck(1.0, 1.0), Linear),
            key(2_380, Kick { at: [0.45, 0.10, 0.45], toes: [0.9, 0.0, 0.3], knee: [-1.0, 0.0, 0.4] }, InOut(1.6)),
            key(2_420, top, InOut(1.5)),
            key(2_447, arc_leg(top, struck, 1.0, 0.196), Linear),
            key(2_474, arc_leg(top, struck, 1.0, 0.555), Linear),
            key(C_STRIKE, struck, Linear),
            key(C_STRIKE + 35, pressed, Out(3.0)),
            key(C_STRIKE + 120, Kick { at: [0.30, 0.10, -0.55], toes: [0.5, 0.0, -0.9], knee: [1.0, 0.0, 0.5] }, InOut(2.0)),
            key(C_STRIKE + 260, Kick { at: [0.10, 0.09, -0.78], toes: [0.4, 0.0, -1.0], knee: [1.0, 0.0, 0.35] }, InOut(2.0)),
            key(C_DOWN - 40, Kick { at: [0.08, 0.08, -0.82], toes: [0.4, 0.0, -1.0], knee: [1.0, 0.0, 0.3] }, InOut(2.0)),
        ],
        t,
        true,
    );
    // The left knee stays folded while the right leg opens (an asymmetric, gathered silhouette), driven up to the
    // chest on the hit, let down after.
    let left = sample(
        &[
            key(UP, idle_leg(-1.0), Linear),
            key(2_000, idle_leg(-1.0), Linear),
            key(2_090, Kick { at: [-0.02, -0.09, -0.86], toes: [0.3, 0.0, -1.0], knee: [1.0, 0.0, 0.2] }, InOut(2.0)),
            key(2_200, tuck(-1.0, 0.0), InOut(1.6)),
            key(2_330, tuck(-1.0, 1.0), Linear),
            key(2_400, Kick { at: [0.20, -0.11, -0.30], toes: [0.3, 0.0, -1.0], knee: [1.0, 0.0, 0.8] }, InOut(1.6)),
            key(2_430, Kick { at: [0.12, -0.11, -0.40], toes: [0.3, 0.0, -1.0], knee: [1.0, 0.0, 0.6] }, InOut(1.6)),
            key(C_STRIKE, Kick { at: [0.22, -0.12, -0.28], toes: [0.3, 0.0, -1.0], knee: [1.0, -0.1, 0.8] }, InOut(1.6)),
            key(C_STRIKE + 35, Kick { at: [0.22, -0.12, -0.29], toes: [0.3, 0.0, -1.0], knee: [1.0, -0.1, 0.8] }, Linear),
            key(C_STRIKE + 160, Kick { at: [0.02, -0.10, -0.70], toes: [0.3, 0.0, -1.0], knee: [1.0, 0.0, 0.3] }, InOut(2.0)),
            key(C_DOWN - 40, Kick { at: [-0.04, -0.09, -0.84], toes: [0.3, -0.05, -1.0], knee: [1.0, -0.05, 0.2] }, InOut(2.0)),
        ],
        t,
        true,
    );
    pose.legs = [Some((right, 1.0)), Some((left, 1.0))];
    // The arms: out of the pockets and swung up overhead for the spring, thrown down onto the shins for the tuck, up
    // overhead again as he opens (forward on the way: no hand through the face), slammed down behind with the heel,
    // floating down after, back in the pockets.
    let h = t - HAND_LAG;
    let blade = hand_mix(HAND_OPEN, HAND_RELAXED, 0.25);
    // V4.2: the same path for the hands, never locked straight: a swing and a reach overhead with soft elbows; at the
    // axe's top, the arms up and forward framing the head, elbows out (V4.1: straight out to the sides, a T); on the
    // heel, pulled down and back hard, elbows bent behind (V4.1: both locked behind).
    let new = v42(kind);
    let reach_out = |side: f32, dir: [f32; 3], reach: f32, fingers: [f32; 3], palm: [f32; 3]| {
        if new { arm_bent(&pose, side, dir, reach, fingers, palm, blade) } else { arm_straight(&pose, side, dir, palm, blade) }
    };
    let overhead = |side: f32| reach_out(side, [0.35, 0.25, 1.0], 0.9, [0.4, 0.2, 1.0], [0.0, -1.0, 0.0]);
    let swing = |side: f32| reach_out(side, [1.0, 0.15, -0.1], 0.9, [1.0, 0.1, 0.1], [0.0, -1.0, 0.0]);
    let ahead = |side: f32| reach_out(side, [1.0, 0.25, 0.35], 0.9, [1.0, 0.15, 0.5], [0.0, -1.0, 0.0]);
    let shin = |side: f32, k: f32| Grip { at: [0.30 + 0.02 * k, 0.16 * side, 0.02 + 0.01 * k], fingers: unit([0.0, -0.2 * side, -1.0]), palm: [0.0, -side, 0.0], hand: Some(hand_mix(HAND_FIST, HAND_RELAXED, 0.3)) };
    let (top_r, top_l, slam_r, slam_l) = if new {
        (
            arm_bent(&pose, 1.0, [0.40, 0.55, 0.75], 0.86, [0.5, 0.2, 1.0], [0.0, -0.6, -0.4], blade),
            arm_bent(&pose, -1.0, [0.45, 0.50, 0.80], 0.86, [0.5, 0.15, 1.0], [0.0, -0.6, -0.4], blade),
            arm_bent(&pose, 1.0, [-0.55, 0.45, -0.70], 0.85, [-0.2, 0.3, -1.0], [0.0, 0.0, -1.0], blade),
            arm_bent(&pose, -1.0, [-0.30, 0.50, -0.80], 0.85, [-0.1, 0.3, -1.0], [0.0, 0.0, -1.0], blade),
        )
    } else {
        (
            arm_straight(&pose, 1.0, [-0.2, 1.0, 0.45], [0.0, 0.0, -1.0], blade),
            arm_straight(&pose, -1.0, [-0.1, 1.0, 0.55], [0.0, 0.0, -1.0], blade),
            arm_straight(&pose, 1.0, [-0.80, 0.30, -0.55], [0.0, 0.0, -1.0], blade),
            arm_straight(&pose, -1.0, [-0.35, 0.45, -0.85], [0.0, 0.0, -1.0], blade),
        )
    };
    let arm = |side: f32, top: Grip, slam: Grip| {
        sample(
            &[
                key(UP, pocket(side), Linear),
                key(2_000, pocket(side), Linear),
                key(2_045, swing(side), In(1.4)),
                key(2_090, overhead(side), Out(1.6)),
                key(2_150, swing(side), InOut(1.6)),
                key(2_200, shin(side, 0.0), InOut(1.8)),
                key(2_330, shin(side, 1.0), Linear),
                key(2_370, ahead(side), InOut(1.6)),
                key(2_415, top, InOut(1.6)),
                key(C_STRIKE - 22, slam, In(1.8)),
                key(C_STRIKE + 30, slam, Linear),
                key(C_STRIKE + 220, hang(side, 0.04), InOut(2.0)),
                key(C_DOWN - 40, pocket(side), InOut(2.0)),
            ],
            h,
            true,
        )
    };
    pose.hands = [Some((arm(1.0, top_r, slam_r), 1.0)), Some((arm(-1.0, top_l, slam_l), 1.0))];
    // The elbows out to the sides on the shins, down otherwise, back when the hands are in the pockets.
    let ha = h as u64;
    let wide = ramp(ha, 2_150, 2_200) * (1.0 - ramp(ha, 2_330, 2_380));
    let pocketed = (1.0 - ramp(ha, 2_000, 2_045) + ramp(ha, C_STRIKE + 220, C_DOWN - 40)).min(1.0);
    // V4.2: the bent arms' elbows out and down while they are raised, out and back on the heel.
    let (raised, slammed) = if new {
        (ramp(ha, 2_330, 2_415) * (1.0 - ramp(ha, 2_440, C_STRIKE - 22)), ramp(ha, 2_440, C_STRIKE - 22) * (1.0 - ramp(ha, C_STRIKE + 30, C_STRIKE + 220)))
    } else {
        (0.0, 0.0)
    };
    let elbow = |side: f32| {
        let bent = pole_mix(pole_mix(elbow_down(side), [0.1, 0.9 * side, -0.4], raised), [-0.7, 0.7 * side, 0.0], slammed);
        pole_mix(pole_mix(bent, [0.0, side, -0.2], wide), elbow_pocket(side), pocketed)
    };
    pose.elbows = [Some(elbow(1.0)), Some(elbow(-1.0))];
    pose
}

/// The straight punch (V4): from floating at ease, bladed, both hands in the pockets, a short load (the hips and the
/// chest wound back, the right fist drawn to the ribs, the left hand out before him, open, measuring the target, the
/// legs gathered), then everything at once: the hips, the chest, the shoulder, the fist corkscrewing into the face as
/// the left hand is pulled back to the hip (the pull drives the punch), the legs trailing together behind (one line
/// from the fist to the toes: no running in the air), the head behind the shoulder; through, snapped back, at ease,
/// the hands back in the pockets.
fn punch_pose(t: f32) -> Pose {
    use Ease::*;
    let kind = Takedown::Punch;
    let spin = punch_hips(t);
    let mut pose = Pose { spin, ..Pose::NONE };
    let twist_keys = [
        key(UP, 0.0, Linear),
        key(2_050, 0.0, Linear),
        key(2_250, -8.0, InOut(2.0)),
        key(2_390, -32.0, InOut(2.0)),
        key(C_STRIKE, 34.0, In(2.0)),
        key(C_STRIKE + 35, 35.0, Out(3.0)),
        key(C_STRIKE + 140, 8.0, Out(2.0)),
        key(C_DOWN - 40, 0.0, InOut(2.0)),
    ];
    let bend_keys = [
        key(UP, -3.0, Linear),
        key(2_050, -3.0, Linear),
        key(2_250, 2.0, InOut(2.0)),
        key(2_390, 3.0, InOut(2.0)),
        key(C_STRIKE, 22.0, In(1.6)),
        key(C_STRIKE + 35, 22.0, Linear),
        key(C_STRIKE + 140, 6.0, Out(2.0)),
        key(C_DOWN - 40, -2.0, InOut(2.0)),
    ];
    let roll_keys = [key(UP, 0.0, Linear), key(2_250, 0.0, Linear), key(2_390, -5.0, InOut(2.0)), key(C_STRIKE, 12.0, InOut(1.6)), key(C_STRIKE + 35, 12.0, Linear), key(C_STRIKE + 160, 2.0, InOut(2.0)), key(C_DOWN - 40, 0.0, InOut(2.0))];
    pose.twist = sample(&twist_keys, t, false);
    pose.bend = sample(&bend_keys, t, false);
    pose.roll = sample(&roll_keys, t, true);
    // V4.2: the lunge V42_FIST shorter on the hit with the fist's aim (the arm kept straight, the knuckles out of the
    // face).
    let short = if v42(kind) { V42_FIST } else { 0.0 };
    let lunge_keys = [
        key(UP, 0.0f32, Linear),
        key(2_050, 0.0, Linear),
        key(2_250, -0.04, InOut(2.0)),
        key(2_390, -0.10, InOut(2.0)),
        key(C_STRIKE, 0.26 - short, In(1.5)),
        key(C_STRIKE + 35, 0.27 - short, Out(3.0)),
        key(C_STRIKE + 160, 0.22 - short * 0.5, Out(2.0)),
        key(C_DOWN - 40, 0.12, InOut(2.0)),
    ];
    let drop_keys = [key(UP, 0.0f32, Linear), key(2_050, 0.0, Linear), key(2_390, -0.03, InOut(2.0)), key(C_STRIKE, 0.0, InOut(2.0)), key(C_DOWN - 40, 0.0, InOut(2.0))];
    let shift_at = |at: f32| add(to_body([sample(&lunge_keys, at, false), 0.0, 0.0], punch_hips(at)), [0.0, 0.0, sample(&drop_keys, at, false) + bob(at, 2_050)]);
    pose.shift = shift_at(t);
    let shoulder_keys = [key(UP, [0.0; 3], Linear), key(2_390, [-0.01, 0.0, 0.0], Linear), key(C_STRIKE, [0.05, 0.0, -0.01], In(2.0)), key(C_STRIKE + 35, [0.05, 0.0, -0.01], Linear), key(C_STRIKE + 150, [0.0; 3], Out(2.0))];
    pose.shoulders[0] = sample(&shoulder_keys, t, true);
    // The fist: aimed where the face will be from where the strike's moment leaves the shoulder (its twist, curl,
    // roll and move), the knuckles first, palm down.
    let s = C_STRIKE as f32;
    let at_strike = Pose { roll: sample(&roll_keys, s, true), shift: shift_at(s), ..Pose::NONE };
    // V4.2: the fist stopped shorter (the preview's skins: V4.1's knuckles 4 cm into the face at the hit).
    let reach = if v42(kind) { PUNCH_REACH + V42_FIST } else { PUNCH_REACH };
    let face = on_target(kind, punch_hips(s), s, reach, 0.0, 0.62);
    let chest = Pose { twist: sample(&twist_keys, s, false), bend: sample(&bend_keys, s, false), ..Pose::NONE };
    let shoulder_at = placed_by(&at_strike, on_chest(&chest, add(SHOULDER, sample(&shoulder_keys, s, true)), true));
    let along = unit(sub(face, shoulder_at));
    let wrist = unplaced(&at_strike, sub(face, scale(along, 0.09)));
    let along_pre = rolled(along, -at_strike.roll);
    // A vertical fist turned a little palm down (thumb up and in): the knuckles read in profile, no clawed wrist.
    let palm_in = {
        let p = [0.0, -1.0, -0.35];
        unit(sub(p, scale(along_pre, dot(p, along_pre))))
    };
    let fist = Grip { at: wrist, fingers: along_pre, palm: palm_in, hand: Some(HAND_FIST) };
    let pressed = Grip { at: add(wrist, scale(along_pre, 0.025)), ..fist };
    let chamber = on_chest_hand(&pose, 1.0, [-0.06, 0.22, 0.16], [1.0, 0.0, 0.1], [0.0, -0.3, 1.0], HAND_FIST);
    let cocked = on_chest_hand(&pose, 1.0, [-0.17, 0.22, 0.18], [1.0, -0.1, 0.15], [0.0, -0.3, 1.0], HAND_FIST);
    let guard = on_chest_hand(&pose, 1.0, [0.20, 0.18, 0.30], [0.3, 0.0, 1.0], [0.0, -1.0, 0.0], hand_mix(HAND_FIST, HAND_RELAXED, 0.3));
    // The arm left out after the hit, a little bent, the fist loosening (no snap back to a guard).
    let shoulder_pre = on_chest(&chest, add(SHOULDER, sample(&shoulder_keys, s, true)), true);
    let follow = Grip { at: add(add(shoulder_pre, scale(sub(wrist, shoulder_pre), 0.85)), [0.0, 0.0, -0.05]), fingers: along_pre, palm: palm_in, hand: Some(hand_mix(HAND_FIST, HAND_RELAXED, 0.5)) };

    // V4.2: the arm brought back sooner (V7.1's lesson: a limb left out after the hit reads as a held pose; V4.1's arm
    // was still out 160 ms after it).
    let back: (u64, u64) = if v42(kind) { (75, 150) } else { (110, 200) };
    let right_hand = sample(
        &[
            key(UP, pocket(1.0), Linear),
            key(2_050, pocket(1.0), Linear),
            key(2_160, hang(1.0, 0.03), InOut(2.0)),
            key(2_300, chamber, InOut(2.0)),
            key(2_390, cocked, InOut(1.6)),
            key(C_STRIKE, fist, In(2.2)),
            key(C_STRIKE + 35, pressed, Out(3.0)),
            key(C_STRIKE + back.0, follow, Out(2.0)),
            key(C_STRIKE + back.1, guard, InOut(2.0)),
            key(C_STRIKE + 280, hang(1.0, 0.04), InOut(2.0)),
            key(C_DOWN - 40, pocket(1.0), InOut(2.0)),
        ],
        t,
        true,
    );
    // The left hand out of its pocket, reaching before him open (measuring), further as the right draws back (a bow
    // drawn), pulled back to the hip as a fist on the punch, at ease, back in its pocket.
    // V4.2: the measuring arm out, not locked (V4.1's reached 0.62 m from the shoulder: straight, stiff).
    let (measure_to, drawn_to) = if v42(kind) { ([0.40, 0.13, 0.20], [0.47, 0.10, 0.22]) } else { ([0.46, 0.12, 0.14], [0.56, 0.08, 0.16]) };
    let measure = on_chest_hand(&pose, -1.0, measure_to, [1.0, 0.0, -0.05], [0.0, 0.2, -1.0], hand_mix(HAND_OPEN, HAND_RELAXED, 0.2));
    let drawn = on_chest_hand(&pose, -1.0, drawn_to, [1.0, -0.05, 0.0], [0.0, 0.2, -1.0], hand_mix(HAND_OPEN, HAND_RELAXED, 0.15));


    let pulled = on_chest_hand(&pose, -1.0, [-0.16, 0.21, 0.08], [1.0, 0.0, 0.1], [0.0, -0.3, 1.0], HAND_FIST);
    let left_hand = sample(
        &[
            key(UP, pocket(-1.0), Linear),
            key(2_080, pocket(-1.0), Linear),
            key(2_300, measure, InOut(2.0)),
            key(2_400, drawn, InOut(1.8)),
            key(C_STRIKE, pulled, In(1.8)),
            key(C_STRIKE + 35, pulled, Linear),
            key(C_STRIKE + 200, hang(-1.0, 0.04), InOut(2.0)),
            key(C_DOWN - 40, pocket(-1.0), InOut(2.0)),
        ],
        t,
        true,
    );
    pose.hands = [Some((right_hand, 1.0)), Some((left_hand, 1.0))];
    let ta = t as u64;
    let thrown = ramp(ta, 2_420, C_STRIKE);
    let out_r = ramp(ta, 2_050, 2_160);
    let back_r = ramp(ta, C_STRIKE + 260, C_DOWN - 40);
    let pole_r = pole_mix(pole_mix(pole_mix(elbow_pocket(1.0), [-1.0, 0.35, -0.5], out_r), [0.0, 0.6, -1.0], thrown), elbow_pocket(1.0), back_r);
    let out_l = ramp(ta, 2_080, 2_300);
    let pulled_l = ramp(ta, 2_420, C_STRIKE) * (1.0 - ramp(ta, C_STRIKE + 35, C_STRIKE + 200));
    let back_l = ramp(ta, C_STRIKE + 200, C_DOWN - 40);
    let pole_l = pole_mix(pole_mix(pole_mix(elbow_pocket(-1.0), [0.0, -0.6, -1.0], out_l), [-1.0, -0.3, -0.2], pulled_l), elbow_pocket(-1.0), back_l);

    pose.elbows = [Some(pole_r), Some(pole_l)];
    // The legs together: gathered with the load, trailing behind as one under the punch (the right nearly straight,
    // the left a little more bent), swinging back under him, at ease.
    let right = sample(
        &[
            key(UP, idle_leg(1.0), Linear),
            key(2_050, idle_leg(1.0), Linear),
            key(2_390, Kick { at: [0.10, 0.08, -0.74], toes: [0.4, 0.0, -1.0], knee: [1.0, 0.0, 0.4] }, InOut(2.0)),
            key(2_475, Kick { at: [-0.36, 0.07, -0.86], toes: [-0.35, 0.0, -1.0], knee: [1.0, 0.0, 0.0] }, InOut(1.6)),
            key(C_STRIKE + 35, Kick { at: [-0.42, 0.07, -0.86], toes: [-0.4, 0.0, -1.0], knee: [1.0, 0.0, -0.1] }, InOut(2.0)),
            key(C_STRIKE + 160, Kick { at: [-0.06, 0.08, -0.86], toes: [0.1, 0.0, -1.0], knee: [1.0, 0.0, 0.2] }, InOut(2.0)),
            key(C_DOWN - 40, settle_leg(1.0), InOut(2.0)),
        ],
        t,
        true,
    );
    let left = sample(
        &[
            key(UP, idle_leg(-1.0), Linear),
            key(2_050, idle_leg(-1.0), Linear),
            key(2_390, Kick { at: [0.08, -0.08, -0.56], toes: [0.3, 0.0, -1.0], knee: [1.0, 0.0, 0.35] }, InOut(2.0)),
            key(2_475, Kick { at: [0.06, -0.08, -0.52], toes: [0.2, 0.0, -1.0], knee: [1.0, 0.0, 0.4] }, InOut(1.6)),
            key(C_STRIKE + 35, Kick { at: [0.04, -0.08, -0.52], toes: [0.2, 0.0, -1.0], knee: [1.0, 0.0, 0.4] }, InOut(2.0)),
            key(C_STRIKE + 160, Kick { at: [0.04, -0.08, -0.80], toes: [0.3, 0.0, -1.0], knee: [1.0, 0.0, 0.3] }, InOut(2.0)),
            key(C_DOWN - 40, settle_leg(-1.0), InOut(2.0)),
        ],
        t,
        true,
    );
    pose.legs = [Some((right, 1.0)), Some((left, 1.0))];
    // The eyes on the target's face, then following it; the chin tucked behind the shoulder for the punch, the head
    // tilted at ease before and after.
    let [yaw, pitch] = look(&pose, on_target(kind, spin, t, 0.0, 0.0, 0.62));
    let tilt = sample(&[key(UP, 8.0, Linear), key(2_050, 9.0, InOut(2.0)), key(2_300, 2.0, InOut(2.0)), key(C_STRIKE, 0.0, InOut(2.0)), key(C_STRIKE + 200, 4.0, InOut(2.0)), key(C_DOWN - 40, 10.0, InOut(2.0))], t, true);
    let chin = sample(&[key(UP, -6.0, Linear), key(2_050, -7.0, InOut(2.0)), key(2_300, 3.0, InOut(2.0)), key(C_STRIKE, 6.0, InOut(2.0)), key(C_DOWN - 40, -4.0, InOut(2.0))], t, true);
    pose.head = [yaw, (pitch + chin).min(22.0), tilt - 0.6 * pose.roll];
    pose
}


/// Where the strike lands on the body (the instep of the spinning kick, the heel of the flip, the knuckles of the
/// punch), in the body's frame after the flip and the move: for the glow that follows it.
pub fn striker(kind: Takedown, pose: &Pose) -> Option<[f32; 3]> {
    if let Some((clip, t, w)) = pose.baked {
        return (w > 0.0).then(|| striker_on(&clip.track().sample(t), kind));
    }
    let at = match kind {
        Takedown::Spin | Takedown::Flip => {
            let (kick, _) = pose.legs[0]?;
            let d = sub(kick.at, HIP);
            let reach = dot(d, d).sqrt().min(LEG * 0.999).max(1e-4);
            let foot = add(HIP, scale(unit(d), reach));
            if kind == Takedown::Spin { add(foot, scale(unit(kick.toes), 0.08)) } else { add(foot, [0.0, 0.0, -0.04]) }
        }
        Takedown::Punch => {
            let (grip, _) = pose.hands[0]?;
            let d = sub(grip.at, on_chest(pose, shoulder(pose, 1.0), true));
            let reach = dot(d, d).sqrt().min(ARM * 0.999).max(1e-4);
            add(add(on_chest(pose, shoulder(pose, 1.0), true), scale(unit(d), reach)), scale(unit(grip.fingers), 0.09))
        }
    };
    Some(placed_by(pose, at))
}

/// Where the strike lands on a posed `skeleton` (world): the instep (the ankle and a little towards the toes), the
/// heel (behind and under the ankle), the knuckles (the wrist and on along the hand).
pub fn striker_on(skeleton: &[[f32; 3]; JOINTS.len()], kind: Takedown) -> [f32; 3] {
    match kind {
        Takedown::Spin => add(skeleton[12], scale(unit(sub(skeleton[13], skeleton[12])), 0.07)),
        Takedown::Flip => add(add(skeleton[12], scale(unit(sub(skeleton[13], skeleton[12])), -0.04)), [0.0, 0.0, -0.04]),
        Takedown::Punch => {
            let along = if skeleton[20][0].is_finite() { unit(sub(skeleton[20], skeleton[6])) } else { unit(sub(skeleton[6], skeleton[5])) };
            add(skeleton[6], scale(along, 0.09))
        }
    }
}

/// Where each strike is aimed on the target's posed `skeleton` (world), the player at `from`: the chest's front, the
/// shoulder by the neck on the player's right, the face.
pub fn mark_on(skeleton: &[[f32; 3]; JOINTS.len()], kind: Takedown, from: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    let o = skeleton[0];
    let toward = unit([from[0] - o[0], from[1] - o[1], 0.0]);
    match kind {
        Takedown::Spin => add(scale(add(skeleton[1], skeleton[2]), 0.5), scale(toward, 0.13)),
        Takedown::Flip => {
            let near = if dot(sub(skeleton[4], skeleton[7]), right) > 0.0 { skeleton[4] } else { skeleton[7] };
            add(add(scale(near, 0.6), scale(skeleton[2], 0.4)), [0.0, 0.0, 0.04])
        }
        Takedown::Punch => add(skeleton[3], scale(toward, 0.09)),
    }
}

/// `skeleton` turned about its pelvis's vertical by `degrees` (heading rising: to the left seen from above).
pub fn turn(skeleton: &mut [[f32; 3]; JOINTS.len()], degrees: f32) {
    let pivot = skeleton[0];
    let (s, c) = degrees.to_radians().sin_cos();
    for j in skeleton.iter_mut() {
        let (x, y) = (j[0] - pivot[0], j[1] - pivot[1]);
        j[0] = pivot[0] + x * c - y * s;
        j[1] = pivot[1] + x * s + y * c;
    }
}

/// The joints the upper body carries (all but the pelvis and the legs).
fn is_upper(i: usize) -> bool {
    i != 0 && !(10..=17).contains(&i)
}

/// One arm's joints: the upper arm, forearm, hand, the hand's virtual joints and its fingers.
fn arm_joints(right: bool) -> impl Iterator<Item = usize> {
    let (chain, fingers) = if right { ([4, 5, 6, 20, 21], FINGERS) } else { ([7, 8, 9, 22, 23], FINGERS + FINGER_JOINTS) };
    chain.into_iter().chain(fingers..fingers + FINGER_JOINTS)
}

/// The frame the strikes are set in (see [`Pose::facing`]): the pelvis, the way the skeleton faces from its
/// shoulders' and hips' lines together (forward, right, up).
pub fn facing_frame(skeleton: &[[f32; 3]; JOINTS.len()]) -> Option<([f32; 3], [[f32; 3]; 3])> {
    let o = skeleton[0];
    let (a, b) = (sub(skeleton[4], skeleton[7]), sub(skeleton[10], skeleton[14]));
    let r = [a[0] + b[0], a[1] + b[1]];
    let n = (r[0] * r[0] + r[1] * r[1]).sqrt();
    if !o.iter().all(|v| v.is_finite()) || !(n > 0.05) {
        return scene::body_frame(skeleton);
    }
    let right = [r[0] / n, r[1] / n, 0.0];
    Some((o, [[-right[1], right[0], 0.0], right, [0.0, 0.0, 1.0]]))
}

/// The frame `pose` is set in on `skeleton`.
fn frame_for(skeleton: &[[f32; 3]; JOINTS.len()], pose: &Pose) -> Option<([f32; 3], [[f32; 3]; 3])> {
    if pose.facing { facing_frame(skeleton) } else { scene::body_frame(skeleton) }
}

/// A point (or a direction) of the world in `frame`.
fn to_frame(frame: &([f32; 3], [[f32; 3]; 3]), world: [f32; 3], point: bool) -> [f32; 3] {
    let (o, [f, r, u]) = frame;
    let d = if point { sub(world, *o) } else { world };
    [dot(d, *f), dot(d, *r), dot(d, *u)]
}

/// The upper body's twist and curl, its lean, the head's turn and the shoulders' moves.
fn upper(skeleton: &mut [[f32; 3]; JOINTS.len()], pose: &Pose, frame: Option<([f32; 3], [[f32; 3]; 3])>) {
    if pose.twist.abs() > 0.01 || pose.bend.abs() > 0.01 || (pose.facing && pose.lean.abs() > 0.01) {
        if let Some(frame) = frame {
            let half = pose.bend / 2.0;
            let lean = if pose.facing { pose.lean } else { 0.0 };
            let chest = flipped(turned(to_frame(&frame, skeleton[1], true), pose.twist), half);
            for (i, j) in skeleton.iter_mut().enumerate() {
                if !is_upper(i) || !j.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let mut p = flipped(turned(to_frame(&frame, *j, true), pose.twist), half);
                if i != 1 {
                    p = add(flipped(sub(p, chest), half), chest);
                }
                *j = scene::from_body(&frame, tilted(p, lean), true);
            }
        }
    }
    if !pose.facing {
        scene::lean(skeleton, pose.lean);
    }
    if pose.head.iter().any(|v| v.abs() > 0.01) {
        // In the chest's frame (its forward from the shoulders' line), about the neck.
        let neck = skeleton[2];
        let across = sub(skeleton[4], skeleton[7]);
        let n = (across[0] * across[0] + across[1] * across[1]).sqrt();
        if neck.iter().all(|v| v.is_finite()) && n > 0.05 {
            let r = [across[0] / n, across[1] / n, 0.0];
            let f = [-r[1], r[0], 0.0];
            let u = [0.0, 0.0, 1.0];
            for i in [3, 18, 19] {
                let j = skeleton[i];
                if !j.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let d = sub(j, neck);
                let mut l = [dot(d, f), dot(d, r), dot(d, u)];
                l = tilted(l, pose.head[2]);
                l = flipped(l, pose.head[1]);
                l = turned(l, pose.head[0]);
                skeleton[i] = std::array::from_fn(|c| neck[c] + f[c] * l[0] + r[c] * l[1] + u[c] * l[2]);
            }
        }
    }
    if pose.shoulders.iter().any(|s| s.iter().any(|v| v.abs() > 1e-4)) {
        if let Some(frame) = frame {
            for (k, off) in pose.shoulders.iter().enumerate() {
                let len = dot(*off, *off).sqrt();
                let off = if len > 0.07 { scale(*off, 0.07 / len) } else { *off };
                let world = scene::from_body(&frame, off, false);
                for i in arm_joints(k == 0) {
                    if skeleton[i].iter().all(|v| v.is_finite()) {
                        skeleton[i] = add(skeleton[i], world);
                    }
                }
            }
        }
    }
}

/// `pose` put on `skeleton` (already turned to its heading): the upper body twisted, curled and leant, the head
/// turned, the shoulders moved, the legs and the hands placed in the pose's frame (the elbows towards their poles),
/// then the whole drawing flipped about the pose's pivot and moved.
pub fn apply(skeleton: &mut [[f32; 3]; JOINTS.len()], pose: &Pose) {
    // Taken before anything moves (the twist turns the shoulders' line the facing frame is made from).
    let frame = frame_for(skeleton, pose);
    // A baked track first, in the frame the skeleton faces (V5).
    if let (Some((clip, t, w)), Some(f)) = (pose.baked, frame) {
        let before = *skeleton;
        crate::baked::put_on(skeleton, &f, &clip.track().sample(t), w);
        if let Some((kind, mark, at, k)) = pose.aim.filter(|a| a.3 > 0.0) {
            let mut hit = before;
            crate::baked::put_on(&mut hit, &f, &clip.track().sample(at), 1.0);
            let miss = sub(mark, to_frame(&f, striker_on(&hit, kind), true));
            let fix = scene::from_body(&f, scale(miss, k * w), false);
            for j in skeleton.iter_mut().filter(|j| j.iter().all(|v| v.is_finite())) {
                *j = add(*j, fix);
            }
        }
    }
    upper(skeleton, pose, frame);
    // `scene::kick` takes a foot in the thighs' frame: one set in the facing frame is carried over.
    let thighs = scene::body_frame(skeleton);
    for (k, leg) in pose.legs.iter().enumerate() {
        if let Some((kick, weight)) = leg {
            let kick = match (pose.facing, frame, thighs) {
                (true, Some(from), Some(to)) => Kick {
                    at: to_frame(&to, scene::from_body(&from, kick.at, true), true),
                    toes: to_frame(&to, scene::from_body(&from, kick.toes, false), false),
                    knee: to_frame(&to, scene::from_body(&from, kick.knee, false), false),
                },
                _ => *kick,
            };
            scene::kick(skeleton, k == 0, &kick, *weight);
        }
    }
    if let Some(frame) = frame {
        for (k, hand) in pose.hands.iter().enumerate() {
            if let Some((g, weight)) = hand {
                let grip = Grip { at: scene::from_body(&frame, g.at, true), fingers: scene::from_body(&frame, g.fingers, false), palm: scene::from_body(&frame, g.palm, false), hand: g.hand };
                let pole = pose.elbows[k].map(|p| scene::from_body(&frame, p, false));
                scene::reach_pole(skeleton, k == 0, &grip, *weight, pole);
            }
        }
    }
    for (k, shape) in pose.shapes.iter().enumerate() {
        if let Some((hand, weight)) = shape {
            scene::shape(skeleton, k == 0, hand, *weight);
        }
    }
    if pose.flip.abs() < 0.01 && pose.roll.abs() < 0.01 && pose.shift == [0.0; 3] {
        return;
    }
    let Some(frame) = frame else { return };
    for j in skeleton.iter_mut() {
        if !j.iter().all(|v| v.is_finite()) {
            continue;
        }
        let local = to_frame(&frame, *j, true);
        *j = scene::from_body(&frame, placed_by(pose, local), true);
    }
}

/// The spinning kick's leg out to the side at hip height (right `side` 1), `drop` metres lower, its instep leading
/// the sweep; its chamber, the knee drawn up and out (04/12's kicks, still used by the other techniques).
pub fn kick_out(side: f32, drop: f32) -> Kick {
    Kick { at: [0.08, 0.97 * side, -0.05 - drop], toes: [0.55, 0.8 * side, -0.15], knee: [0.0, 0.25 * side, 1.0] }
}

pub fn kick_chamber(side: f32) -> Kick {
    Kick { at: [0.28, 0.4 * side, -0.25], toes: [0.5, 0.35 * side, -0.8], knee: [0.55, 0.6 * side, 0.6] }
}

/// The angle at a joint between the two bones meeting there (degrees; 180 straight), for the checks.
pub fn angle_at(skeleton: &[[f32; 3]; JOINTS.len()], a: usize, joint: usize, b: usize) -> f32 {
    let (p, q, r) = (skeleton[a], skeleton[joint], skeleton[b]);
    let u = sub(p, q);
    let v = sub(r, q);
    let d = dot(u, v) / (dot(u, u).sqrt() * dot(v, v).sqrt()).max(1e-9);
    d.clamp(-1.0, 1.0).acos().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The player's character standing (`modmenu\preview\gojo-debout.txt`, read in the game: pelvis put 1 m up),
    /// facing +y, its right on +x; the fingers left out.
    pub(crate) fn standing() -> [[f32; 3]; JOINTS.len()] {
        let mut s = [[f32::NAN; 3]; JOINTS.len()];
        let at: [[f32; 3]; 24] = [
            [0.0, 0.0, 0.0],
            [-0.002, -0.037, 0.194],
            [-0.006, 0.014, 0.523],
            [-0.001, 0.033, 0.612],
            [0.185, -0.021, 0.407],
            [0.26, -0.034, 0.11],
            [0.268, 0.064, -0.137],
            [-0.197, -0.002, 0.393],
            [-0.264, -0.011, 0.093],
            [-0.25, 0.082, -0.156],
            [0.094, 0.036, -0.094],
            [0.085, 0.019, -0.552],
            [0.083, -0.062, -0.98],
            [0.136, 0.078, -1.041],
            [-0.096, 0.017, -0.096],
            [-0.144, -0.024, -0.55],
            [-0.169, -0.114, -0.976],
            [-0.275, -0.009, -1.039],
            [0.061, 0.115, 0.619],
            [-0.083, 0.095, 0.613],
            [0.3, 0.1, -0.228],
            [0.217, 0.152, -0.121],
            [-0.277, 0.119, -0.248],
            [-0.189, 0.164, -0.141],
        ];
        for (i, p) in at.iter().enumerate() {
            s[i] = [p[0], p[1], p[2] + 1.0];
        }
        s
    }

    /// The player's character posed at `age` of the choreography (its own time, V4's: the game's is [`game_time`] of
    /// it): turned by the pose's spin, then posed.
    fn posed(kind: Takedown, age: u64) -> [[f32; 3]; JOINTS.len()] {
        let pose = strike(kind, game_time(age));
        let mut s = standing();
        turn(&mut s, pose.spin);
        apply(&mut s, &pose);
        s
    }

    /// The target standing where TAKE-DOWN puts it before the player (facing it), falling after the strike as the
    /// preview has it.
    fn target(kind: Takedown, age: u64) -> [[f32; 3]; JOINTS.len()] {
        // From where the player is put, facing it (the drawing closes in, `closed`).
        let (back, high) = kind.stand_place();
        let fall = age.saturating_sub(C_STRIKE) as f32 / 1000.0;
        let mut s = standing();
        turn(&mut s, 180.0);
        for j in s.iter_mut() {
            *j = add(*j, [0.0, back + 4.0 * fall, -high - (30.0 * fall).min(2.0)]);
        }
        s
    }

    fn elbow(s: &[[f32; 3]; JOINTS.len()], right: bool) -> f32 {
        if right { angle_at(s, 4, 5, 6) } else { angle_at(s, 7, 8, 9) }
    }

    fn knee(s: &[[f32; 3]; JOINTS.len()], right: bool) -> f32 {
        if right { angle_at(s, 10, 11, 12) } else { angle_at(s, 14, 15, 16) }
    }

    #[test]
    fn the_spinning_kicks_arms_are_out_and_never_locked() {
        // V4.1 (05/12): the arms out straight through the strike, a stiff V the player asked to lose (V4.2, after
        // V7.1: "surtout les bras parce c'est en V"). V4.2, the default: out along the line but bent at the elbow
        // (about 120 degrees), neither locked (V4.1's 168+) nor folded in.
        for age in [C_STRIKE - 25, C_STRIKE, C_STRIKE + 50] {
            let s = posed(Takedown::Spin, age);
            for right in [true, false] {
                let e = elbow(&s, right);
                assert!((105.0..160.0).contains(&e), "age {age}: elbow at {e:.0} degrees");
            }
        }
        // Drawn in for the turn.
        let s = posed(Takedown::Spin, 2_300);
        assert!(elbow(&s, true) < 110.0, "tight: {:.0}", elbow(&s, true));
    }

    #[test]
    fn the_punch_strikes_with_a_straight_arm_forward() {
        let s = posed(Takedown::Punch, C_STRIKE);
        assert!(elbow(&s, true) > 165.0, "right elbow {:.0}", elbow(&s, true));
        // The fist at the target (straight ahead, +y): ahead and hardly aside.
        let fist = [s[6][0] - s[0][0], s[6][1] - s[0][1]];
        assert!(fist[1] > 0.5 && fist[0].abs() < 0.2, "the fist at {fist:?}");
        // Drawn back before the throw (05/12 night, second pass: chambered at UP + 430, drawn further back to UP + 520,
        // no frozen hold).
        let s = posed(Takedown::Punch, UP + 480);
        assert!(elbow(&s, true) < 100.0, "chambered: {:.0}", elbow(&s, true));
    }

    #[test]
    fn the_flip_turns_once_and_strikes_with_a_straight_leg_forward_and_down() {
        assert!(flip_turn(UP).abs() < 0.01);
        // V4: 18 degrees past the turn at the heel's strike (12 in v3, 25 before), the spine crunching with it.
        assert!((flip_turn(STRIKE) - 378.0).abs() < 0.5);
        assert!((flip_turn(STRIKE + 600) - 360.0).abs() < 0.01);
        let s = posed(Takedown::Flip, C_STRIKE);
        assert!(knee(&s, true) > 165.0, "knee {:.0}", knee(&s, true));
        let foot = sub(s[12], s[0]);
        assert!(foot[1] > 0.4 && foot[2] < -0.2, "the foot at {foot:?}");
        // Half way through the turn: upside down (the head under the pelvis).
        let s = posed(Takedown::Flip, 2_265);
        assert!(s[3][2] < s[0][2], "head {:.2}, pelvis {:.2}", s[3][2], s[0][2]);
        // Tucked: the knees to the chest, the back rounded.
        let s = posed(Takedown::Flip, 2_300);
        assert!(knee(&s, true) < 70.0 && knee(&s, false) < 70.0, "tucked knees {:.0} {:.0}", knee(&s, true), knee(&s, false));
    }

    #[test]
    fn nothing_moves_outside_the_strike() {
        for kind in Takedown::ALL {
            assert_eq!(strike(kind, UP - 1), Pose::NONE);
            assert_eq!(strike(kind, END), Pose::NONE);
        }
        assert_eq!(Takedown::parse("salto"), Some(Takedown::Flip));
        assert_eq!(Takedown::parse("2"), Some(Takedown::Punch));
    }

    #[test]
    fn each_strike_ends_ready_to_land_then_lets_go() {
        // 05/12 night (v3): no body hanging straight like a mannequin before the blink down, the right hand back in its
        // pocket; then the pose let go over C_DOWN - 30..C_DOWN + 70 (the game writes it to C_END since v3: it no longer
        // freezes on the last pose for 300 ms).
        for kind in Takedown::ALL {
            let s = posed(kind, C_DOWN - 40);
            assert!(knee(&s, true) < 160.0 && knee(&s, false) < 160.0, "{kind:?}: knees {:.0} {:.0}", knee(&s, true), knee(&s, false));
            // The hands lag their keys by HAND_LAG in the kicks.
            let p = strike(kind, game_time(C_DOWN - 15));
            let right = p.hands[0].expect("the right hand is posed").0;
            assert!(sub(right.at, pocket(1.0).at).iter().all(|d| d.abs() < 1e-3), "{kind:?}: the right hand at {:?}", right.at);
            let w = |age| strike(kind, age).legs[0].map_or(0.0, |(_, w)| w);
            assert!((w(DOWN - 30) - 1.0).abs() < 1e-6 && w(DOWN + 20) < 1.0 && w(DOWN + 20) > 0.0 && w(DOWN + 70) < 1e-6, "{kind:?}");
        }
    }

    #[test]
    fn the_punch_never_holds_still_before_it_goes() {
        // 05/12 night (v3): the chamber was a frozen pose for 160 ms; the fist now keeps drawing back until it goes.
        let fist = |age| posed(Takedown::Punch, age)[6];
        for age in (2_330..2_420).step_by(15) {
            let (a, b) = (fist(age), fist(age + 15));
            assert!(sub(a, b).iter().map(|d| d * d).sum::<f32>().sqrt() > 0.002, "the fist stands still at {age}");
        }
    }

    #[test]
    fn the_key_poses_are_in_order_around_the_impact() {
        // V4: ten key poses per strike, in order, inside the strike, the seventh the impact.
        for kind in Takedown::ALL {
            let poses = key_poses(kind);
            assert_eq!(poses.len(), 10, "{kind:?}");
            assert!(poses.windows(2).all(|w| w[0].1 < w[1].1), "{kind:?}: {poses:?}");
            assert!(poses[0].1 > UP && poses[9].1 < DOWN, "{kind:?}");
            assert_eq!(poses[6], ("impact", STRIKE), "{kind:?}");
        }
    }

    #[test]
    fn no_body_freezes_after_the_hit() {
        // The player (V4): a very short hit stop at most, never a body frozen after it. Every 25 ms from the end of
        // the hit stop (C_STRIKE + 35) some joint keeps moving at least 1 cm.
        for kind in Takedown::ALL {
            let mut age = C_STRIKE + 35;
            while age < C_STRIKE + 260 {
                let (a, b) = (posed(kind, age), posed(kind, age + 25));
                let most = (0..24).filter(|&i| a[i][0].is_finite()).map(|i| dot(sub(a[i], b[i]), sub(a[i], b[i])).sqrt()).fold(0.0f32, f32::max);
                assert!(most > 0.01, "{kind:?}: frozen over {age}..{} (at most {most:.3} m)", age + 25);
                age += 25;
            }
        }
    }

    #[test]
    fn the_spin_strikes_on_a_tilted_line() {
        // V4: the whole drawing rolled at the impact (a diagonal from the raised hand to the striking foot), not a
        // flat propeller.
        assert!(strike(Takedown::Spin, STRIKE).roll > 30.0, "roll {:.0}", strike(Takedown::Spin, STRIKE).roll);
    }

    #[test]
    fn the_punch_pulls_the_other_hand_back_and_keeps_its_legs() {
        // V4: the left fist pulled back to the hip as the right goes (hikite), behind its shoulder.
        let s = posed(Takedown::Punch, C_STRIKE);
        assert!(s[9][1] < s[7][1] + 0.02, "the left wrist {:.2} ahead of its shoulder {:.2}", s[9][1], s[7][1]);
        // No running in the air (the player, V4): the left knee up front and the right leg trailing, set once and held
        // through the punch (the knee's angle within 20 degrees, the right ankle behind the left all the while).
        let held: Vec<f32> = [2_420u64, 2_460, C_STRIKE, C_STRIKE + 40].iter().map(|&age| knee(&posed(Takedown::Punch, age), false)).collect();
        let (lo, hi) = held.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &k| (lo.min(k), hi.max(k)));
        assert!(hi - lo < 20.0, "the left knee {held:?}");
        for age in (2_420..C_STRIKE + 60).step_by(10) {
            let s = posed(Takedown::Punch, age);
            assert!(s[12][1] < s[16][1], "at {age}: the right ankle {:.2} before the left {:.2}", s[12][1], s[16][1]);
        }
    }

    #[test]
    fn the_spin_is_the_same_as_before() {
        // 04/12's takedown_spin: a turn and a quarter at the strike, facing the target again after.
        assert!((spin_turn(STRIKE) - 450.0).abs() < 1.0 && (spin_turn(STRIKE + 600) - 360.0).abs() < 1.0);
    }

    #[test]
    fn each_strike_lands_on_its_mark() {
        for kind in Takedown::ALL {
            let s = posed(kind, C_STRIKE);
            let t = target(kind, C_STRIKE);
            let hit = striker_on(&s, kind);
            let mark = mark_on(&t, kind, s[0], [1.0, 0.0, 0.0]);
            let gap = sub(hit, mark);
            let d = dot(gap, gap).sqrt();
            assert!(d < 0.12, "{kind:?}: {d:.3} m off its mark ({gap:?})");
        }
    }

    #[test]
    fn every_v5_strike_lands_on_its_mark_with_the_bones_kept() {
        // Each track put on the game's standing skeleton (the pose alone: the style is global and the tests run
        // together).
        let rest = standing();
        let len = |s: &[[f32; 3]; JOINTS.len()], a: usize, b: usize| dot(sub(s[a], s[b]), sub(s[a], s[b])).sqrt();
        for kind in Takedown::ALL {
            for style in [Style::A, Style::B, Style::C] {
                let c = clip(kind, style).unwrap();
                for at in (UP..C_DOWN).step_by(20) {
                    let mut s = standing();
                    apply(&mut s, &baked_pose(kind, c, at as f32));
                    for (a, b) in [(0, 1), (4, 5), (5, 6), (10, 11), (11, 12), (14, 15), (15, 16)] {
                        assert!((len(&s, a, b) - len(&rest, a, b)).abs() < 1e-3, "{c:?} {at}: bone {a}-{b}");
                    }
                    if at == C_STRIKE {
                        let t = target(kind, C_STRIKE);
                        let gap = sub(striker_on(&s, kind), mark_on(&t, kind, s[0], [1.0, 0.0, 0.0]));
                        // The punch 3 cm short of a standing target's mark and 5 cm over it, the heel 5 cm over it
                        // (their aims are for the target hanging limp), the spinning kick on it.
                        let want = match kind {
                            Takedown::Punch => [0.0, -0.03, 0.05],
                            Takedown::Flip => [0.0, 0.0, 0.05],
                            Takedown::Spin => [0.0; 3],
                        };
                        let off = sub(gap, want);
                        assert!(dot(off, off).sqrt() < 0.02, "{c:?}: {gap:?}");
                    }
                }
                let p = baked_pose(kind, c, C_STRIKE as f32);
                assert!(p.baked.is_some() && striker(kind, &p).is_some());
            }
        }
    }

    #[test]
    fn the_style_switch_parses_and_maps_to_tracks() {
        assert_eq!(Style::parse("v5"), Some(Style::B));
        assert_eq!(Style::parse("C"), Some(Style::C));
        assert_eq!(clip(Takedown::Flip, Style::A), Some(Clip::FlipA));
        assert_eq!(clip(Takedown::Spin, Style::V4), None);
        // V4.2: the default (the first of ALL, an empty name), procedural like V4.1, which "v4.1" still names.
        assert_eq!((Style::ALL[0], Style::parse(""), Style::parse("v4.1"), Style::parse("V4.2")), (Style::V42, Some(Style::V42), Some(Style::V4), Some(Style::V42)));
        assert_eq!(clip(Takedown::Flip, Style::V42), None);
        // V6: a file's track, named by its variable, never one of the tracks in the binary.
        assert_eq!(Style::parse("v6"), Some(Style::File));
        assert_eq!(clip(Takedown::Punch, Style::File).and_then(Clip::file_var), Some("DARNER_TRACK_PUNCH"));
        assert!(Clip::ALL.iter().all(|c| c.file_var().is_none()));
    }

    #[test]
    fn the_bones_keep_their_lengths() {
        const BONES: [(usize, usize); 13] = [(0, 1), (1, 2), (2, 3), (4, 5), (5, 6), (7, 8), (8, 9), (10, 11), (11, 12), (12, 13), (14, 15), (15, 16), (16, 17)];
        let rest = standing();
        let len = |s: &[[f32; 3]; JOINTS.len()], (a, b): (usize, usize)| dot(sub(s[a], s[b]), sub(s[a], s[b])).sqrt();
        for kind in Takedown::ALL {
            // While the pose is whole: blended out after the blink down, the joints are mixed in straight lines.
            for age in (UP..C_DOWN - 30).step_by(10) {
                let s = posed(kind, age);
                for bone in BONES {
                    let (was, now) = (len(&rest, bone), len(&s, bone));
                    assert!((was - now).abs() < 0.003, "{kind:?} at {age}: bone {bone:?} {was:.3} -> {now:.3}");
                }
            }
        }
    }

    #[test]
    fn nothing_jumps_between_frames() {
        // At 120 frames a second, from the blink up to the blink down: no joint moves 0.4 m in a frame (a pop), the
        // fastest (the kicks' feet) about 0.25.
        for kind in Takedown::ALL {
            let mut last = posed(kind, UP + 1);
            let mut age = UP as f32 + 1.0;
            while age < (C_DOWN - 40) as f32 {
                age += 1000.0 / 120.0;
                let s = posed(kind, age as u64);
                for (i, (a, b)) in s.iter().zip(&last).enumerate().take(24) {
                    if !a[0].is_finite() || !b[0].is_finite() {
                        continue;
                    }
                    let d = dot(sub(*a, *b), sub(*a, *b)).sqrt();
                    assert!(d < 0.4, "{kind:?} at {age:.0}: joint {i} moved {d:.2} m in a frame");
                }
                last = s;
            }
        }
    }

    #[test]
    fn the_strikes_are_drawn_a_little_slower_and_smoothly() {
        // V4.1 (the player, 05/12: "un tout petit peu" slower, never losing Gojo's speed): the game's moments land on
        // the choreography's, the same before 2 100 ms, between 1.15 and 1.25 times slower on the way to the hit, never
        // a jump in speed, and back to the game's pace after the end.
        assert_eq!(drawn(1_900), 1_900.0);
        assert!((drawn(STRIKE) - C_STRIKE as f32).abs() < 1e-3 && (drawn(DOWN) - C_DOWN as f32).abs() < 1e-3 && (drawn(END) - C_END as f32).abs() < 1e-3);
        let span = (game_time(2_480) - game_time(2_200)) as f32 / 280.0;
        assert!((1.15..1.25).contains(&span), "{span}");
        let mut last = 1.0f32;
        for a in 2_000..3_300 {
            let v = drawn_at(a as f32 + 0.5) - drawn_at(a as f32 - 0.5);
            assert!(v > 0.75 && v <= 1.0 + 1e-3 && (v - last).abs() < 0.01, "at {a}: {v} after {last}");
            last = v;
        }
        for c in [2_100u64, 2_300, C_STRIKE, 2_700, C_END] {
            assert!((drawn(game_time(c)) - c as f32).abs() <= 1.0, "{c}");
        }
    }

    #[test]
    fn the_target_is_further_and_higher_before_the_body_closes_in() {
        // V4.1 (the player, 05/12: the targets "en bas" with his camera): the player put further back, lower and
        // aside, the drawing closing in on the target before the hit so that the hit is V4's; still at the blink up.
        for kind in Takedown::ALL {
            let ((back, high), (stand, low)) = (kind.reach_place(), kind.stand_place());
            assert!(stand > back + 0.3 && low < high - 0.2, "{kind:?}");
            let (along, aside, up) = kind.air_place();
            assert!((along.hypot(aside) - stand).abs() < 1e-4 && aside > 0.3 && up == low, "{kind:?}");
            assert!(closed(kind, UP as f32) == 0.0 && closed(kind, C_STRIKE as f32 - 5.0) == 1.0, "{kind:?}");
            let shift = |c: u64| strike(kind, game_time(c)).shift;
            let (before, at) = (shift(UP + 50), shift(C_STRIKE));
            let moved = sub(at, before);
            assert!(dot(moved, moved).sqrt() > 0.3, "{kind:?}: the drawing moved {moved:?}");
        }
    }

    /// The numbers of every strike, every 25 ms (`cargo test -p darner-modmenu --lib report -- --ignored
    /// --nocapture`): for tuning.
    #[test]
    #[ignore = "prints the strikes' numbers"]
    fn report() {
        for kind in Takedown::ALL {
            println!("== {kind:?}");
            println!("  age   spin  twist  bend  lean  flip | elbR elbL kneR kneL | gap   gapxyz              | head-pelvis | fastest");
            let mut last = posed(kind, UP);
            for age in (UP..C_END).step_by(25) {
                let pose = strike(kind, game_time(age));
                let s = posed(kind, age);
                let t = target(kind, age);
                let hit = striker_on(&s, kind);
                let gap = sub(hit, mark_on(&t, kind, s[0], [1.0, 0.0, 0.0]));
                let fastest = (0..24).filter(|&i| s[i][0].is_finite()).map(|i| dot(sub(s[i], last[i]), sub(s[i], last[i])).sqrt()).fold(0.0f32, f32::max);
                println!(
                    "  {age} {:6.1} {:5.1} {:5.1} {:5.1} {:5.1} | {:4.0} {:4.0} {:4.0} {:4.0} | {:.3} [{:5.2} {:5.2} {:5.2}] | {:5.2} | {:.3}",
                    pose.spin,
                    pose.twist,
                    pose.bend,
                    pose.lean,
                    pose.flip,
                    elbow(&s, true),
                    elbow(&s, false),
                    knee(&s, true),
                    knee(&s, false),
                    dot(gap, gap).sqrt(),
                    gap[0],
                    gap[1],
                    gap[2],
                    s[3][2] - s[0][2],
                    fastest
                );
                last = s;
            }
        }
    }

    #[test]
    fn the_other_techniques_poses_are_put_on_as_before() {
        // Legs, hands and lean only (what the other techniques give): the same as 05/12's apply (lean, kick, reach).
        let pose = Pose {
            legs: [Some((kick_out(1.0, 0.25), 0.8)), Some((kick_chamber(-1.0), 1.0))],
            hands: [Some((Grip { at: [0.3, 0.3, 0.5], fingers: [1.0, 0.0, 0.0], palm: [0.0, 0.0, -1.0], hand: Some(HAND_OPEN) }, 1.0)), None],
            lean: 20.0,
            ..Pose::NONE
        };
        let mut new = standing();
        apply(&mut new, &pose);
        let mut old = standing();
        scene::lean(&mut old, pose.lean);
        scene::kick(&mut old, true, &kick_out(1.0, 0.25), 0.8);
        scene::kick(&mut old, false, &kick_chamber(-1.0), 1.0);
        let frame = scene::body_frame(&old).unwrap();
        let g = pose.hands[0].unwrap().0;
        let grip = Grip { at: scene::from_body(&frame, g.at, true), fingers: scene::from_body(&frame, g.fingers, false), palm: scene::from_body(&frame, g.palm, false), hand: g.hand };
        scene::reach(&mut old, true, &grip, 1.0);
        for (a, b) in new.iter().zip(&old) {
            if a[0].is_finite() {
                assert!(dot(sub(*a, *b), sub(*a, *b)).sqrt() < 1e-5, "{a:?} {b:?}");
            }
        }
    }
}
