//! LOCAL: keyframed animation curves for GOJO SATORU's moves (05/12 night, the player: "un véritable système
//! d'animation réutilisable et professionnel", no more one smoothstep between every two poses).
//!
//! - [`Key`]s hold a value at a time (ms) and the [`Ease`] that brings the value there from the key before: slow in,
//!   slow out, explosive (`In`), snapping to a stop (`Out`), overshooting (`Back`) or a cut (`Step`).
//! - [`sample`] reads a track at a time. With `spline`, the value runs on a Catmull-Rom curve through the keys (its
//!   tangents from the neighbouring keys and their times): hands and feet go on arcs, not straight lines; a
//!   [`Key::corner`] key has no tangent (a sharp turn, such as a strike reversing).
//! - [`follow`] is a damped spring after a track: what lags behind and overshoots (overlapping action), worked out
//!   from the strike's start each time, so the pose stays a pure function of the time (the game and the preview
//!   videos read the same pose at the same time).
//! - [`Mix`]: what can be keyed (numbers, points, a foot's [`Kick`], a hand's [`Grip`], a hand sign [`HandPose`]).

use crate::scene::{Grip, HandPose, Kick};

/// How a value comes to a key from the key before (over the segment's time, `u` from 0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    /// At a constant speed.
    Linear,
    /// Slow out of the key before and slow into this one (power: 2 a smooth ramp, higher held longer at both ends).
    InOut(f32),
    /// Slow at first, fastest arriving: an explosive action (power: how sharp).
    In(f32),
    /// Fastest at first, coming to rest: a snap to a stop, a recoil (power: how sharp).
    Out(f32),
    /// Fast out, past this key and back to it (how far past: 1.0 about 10 %).
    Back(f32),
    /// The value before kept, this one taken at the key's time: a cut (a teleport).
    Step,
}

/// `u` (0 to 1) eased.
pub fn ease(e: Ease, u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    match e {
        Ease::Linear => u,
        Ease::In(p) => u.powf(p.max(0.1)),
        Ease::Out(p) => 1.0 - (1.0 - u).powf(p.max(0.1)),
        Ease::InOut(p) => {
            let p = p.max(0.1);
            if u < 0.5 { 0.5 * (2.0 * u).powf(p) } else { 1.0 - 0.5 * (2.0 * (1.0 - u)).powf(p) }
        }
        Ease::Back(s) => {
            let t = u - 1.0;
            1.0 + t * t * ((s + 1.0) * t + s)
        }
        Ease::Step => {
            if u >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
    }
}

/// A value at a time (ms), reached with `ease` from the key before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key<T> {
    pub t: u64,
    pub v: T,
    pub ease: Ease,
    /// No tangent through this key (the curve stops and turns there).
    pub corner: bool,
}

/// A key on a smooth curve.
pub const fn key<T>(t: u64, v: T, ease: Ease) -> Key<T> {
    Key { t, v, ease, corner: false }
}

impl<T: Copy> Key<T> {
    /// The same key, the curve stopping there (no tangent).
    pub const fn corner(self) -> Key<T> {
        Key { t: self.t, v: self.v, ease: self.ease, corner: true }
    }
}

/// What a track can hold: an affine mix of up to four values (the weights sum to 1; some may be negative).
pub trait Mix: Copy {
    fn mix4(v: [&Self; 4], w: [f32; 4]) -> Self;
    /// How far apart two values are (0: the same), to find where a track holds still.
    fn gap(a: &Self, b: &Self) -> f32;
}

impl Mix for f32 {
    fn mix4(v: [&f32; 4], w: [f32; 4]) -> f32 {
        v[0] * w[0] + v[1] * w[1] + v[2] * w[2] + v[3] * w[3]
    }
    fn gap(a: &f32, b: &f32) -> f32 {
        (a - b).abs()
    }
}

impl Mix for [f32; 3] {
    fn mix4(v: [&[f32; 3]; 4], w: [f32; 4]) -> [f32; 3] {
        std::array::from_fn(|c| v[0][c] * w[0] + v[1][c] * w[1] + v[2][c] * w[2] + v[3][c] * w[3])
    }
    fn gap(a: &[f32; 3], b: &[f32; 3]) -> f32 {
        (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
    }
}

impl Mix for Kick {
    fn mix4(v: [&Kick; 4], w: [f32; 4]) -> Kick {
        let m = |f: fn(&Kick) -> [f32; 3]| <[f32; 3]>::mix4([&f(v[0]), &f(v[1]), &f(v[2]), &f(v[3])], w);
        Kick { at: m(|k| k.at), toes: m(|k| k.toes), knee: m(|k| k.knee) }
    }
    fn gap(a: &Kick, b: &Kick) -> f32 {
        <[f32; 3]>::gap(&a.at, &b.at) + <[f32; 3]>::gap(&a.toes, &b.toes) + <[f32; 3]>::gap(&a.knee, &b.knee)
    }
}

impl Mix for HandPose {
    fn mix4(v: [&HandPose; 4], w: [f32; 4]) -> HandPose {
        HandPose {
            bend: std::array::from_fn(|f| std::array::from_fn(|j| v[0].bend[f][j] * w[0] + v[1].bend[f][j] * w[1] + v[2].bend[f][j] * w[2] + v[3].bend[f][j] * w[3])),
            spread: f32::mix4([&v[0].spread, &v[1].spread, &v[2].spread, &v[3].spread], w),
            thumb: <[f32; 3]>::mix4([&v[0].thumb, &v[1].thumb, &v[2].thumb, &v[3].thumb], w),
            side: std::array::from_fn(|f| v[0].side[f] * w[0] + v[1].side[f] * w[1] + v[2].side[f] * w[2] + v[3].side[f] * w[3]),
        }
    }
    fn gap(a: &HandPose, b: &HandPose) -> f32 {
        let bend: f32 = (0..5).map(|f| <[f32; 3]>::gap(&a.bend[f], &b.bend[f])).sum();
        let side: f32 = (0..5).map(|f| (a.side[f] - b.side[f]).abs()).sum();
        bend + (a.spread - b.spread).abs() + <[f32; 3]>::gap(&a.thumb, &b.thumb) + side
    }
}

impl Mix for Grip {
    fn gap(a: &Grip, b: &Grip) -> f32 {
        let hands = match (a.hand, b.hand) {
            (Some(x), Some(y)) => HandPose::gap(&x, &y),
            (None, None) => 0.0,
            _ => 1.0,
        };
        <[f32; 3]>::gap(&a.at, &b.at) + <[f32; 3]>::gap(&a.fingers, &b.fingers) + <[f32; 3]>::gap(&a.palm, &b.palm) + hands
    }

    fn mix4(v: [&Grip; 4], w: [f32; 4]) -> Grip {
        let m = |f: fn(&Grip) -> [f32; 3]| <[f32; 3]>::mix4([&f(v[0]), &f(v[1]), &f(v[2]), &f(v[3])], w);
        let unit = |a: [f32; 3], or: [f32; 3]| {
            let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
            if n > 1e-4 { [a[0] / n, a[1] / n, a[2] / n] } else { or }
        };
        // The fingers' sign mixed when all four have one; else the nearer of the segment's two keys'.
        let hand = match (v[0].hand, v[1].hand, v[2].hand, v[3].hand) {
            (Some(a), Some(b), Some(c), Some(d)) => Some(HandPose::mix4([&a, &b, &c, &d], w)),
            _ => {
                if w[1] >= w[2] {
                    v[1].hand
                } else {
                    v[2].hand
                }
            }
        };
        Grip { at: m(|g| g.at), fingers: unit(m(|g| g.fingers), v[2].fingers), palm: unit(m(|g| g.palm), v[2].palm), hand }
    }
}

/// `keys` (times rising) read at `age` (ms): the first key's value before it, the last's after it; between two keys,
/// the second key's ease, on a straight line or (`spline`) on a Catmull-Rom curve through all the keys.
pub fn sample<T: Mix>(keys: &[Key<T>], age: f32, spline: bool) -> T {
    let n = keys.len();
    assert!(n > 0, "a track without keys");
    if n == 1 || age <= keys[0].t as f32 {
        return keys[0].v;
    }
    if age >= keys[n - 1].t as f32 {
        return keys[n - 1].v;
    }
    let i = keys.windows(2).position(|w| age < w[1].t as f32).unwrap_or(n - 2);
    let (a, b) = (&keys[i], &keys[i + 1]);
    let d = (b.t.saturating_sub(a.t)).max(1) as f32;
    let u = ease(b.ease, (age - a.t as f32) / d);
    if !spline || b.ease == Ease::Step {
        return T::mix4([&a.v, &b.v, &a.v, &b.v], [1.0 - u, u, 0.0, 0.0]);
    }
    let before = if i > 0 { &keys[i - 1] } else { a };
    let after = if i + 2 < n { &keys[i + 2] } else { b };
    // Tangents (per segment) from the neighbours, scaled by the segment's time over the neighbours' span; none
    // where the track holds still on either side (a held pose does not drift, and is left and reached gently).
    const STILL: f32 = 1e-4;
    let held = T::gap(&a.v, &b.v) < STILL;
    if held {
        return a.v;
    }
    let ka = if a.corner || T::gap(&before.v, &a.v) < STILL { 0.0 } else { d / (b.t.saturating_sub(before.t)).max(1) as f32 };
    let kb = if b.corner || T::gap(&b.v, &after.v) < STILL { 0.0 } else { d / (after.t.saturating_sub(a.t)).max(1) as f32 };
    let (u2, u3) = (u * u, u * u * u);
    let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
    let h10 = u3 - 2.0 * u2 + u;
    let h01 = -2.0 * u3 + 3.0 * u2;
    let h11 = u3 - u2;
    // h00 a + h01 b + h10 ka (b - before) + h11 kb (after - a)
    T::mix4([&a.v, &b.v, &before.v, &after.v], [h00 - h11 * kb, h01 + h10 * ka, -h10 * ka, h11 * kb])
}

/// A damped spring (`hz`, damping `zeta`: under 1 it overshoots) after `target`, at rest on it at `from` (ms), worked
/// out to `age` by steps of 4 ms: a part of the body that lags behind another and swings past it.
pub fn follow(from: u64, age: f32, hz: f32, zeta: f32, target: impl Fn(f32) -> f32) -> f32 {
    let mut t = from as f32;
    let mut x = target(t);
    let mut v = 0.0f32;
    let w = std::f32::consts::TAU * hz;
    while t < age {
        let h = (age - t).min(4.0);
        t += h;
        let g = target(t);
        let a = w * w * (g - x) - 2.0 * zeta * w * v;
        v += a * h / 1000.0;
        x += v * h / 1000.0;
    }
    x
}

/// `x` kept within `±limit` softly (the same near zero, never past the limit).
pub fn soft_clamp(x: f32, limit: f32) -> f32 {
    if limit <= 0.0 { 0.0 } else { limit * (x / limit).tanh() }
}

/// An angle (degrees) brought within -180 to 180.
pub fn wrap(degrees: f32) -> f32 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_start_at_zero_and_end_at_one() {
        for e in [Ease::Linear, Ease::In(2.0), Ease::Out(3.0), Ease::InOut(2.0), Ease::Back(1.2)] {
            assert!(ease(e, 0.0).abs() < 1e-5 && (ease(e, 1.0) - 1.0).abs() < 1e-5, "{e:?}");
        }
        assert!(ease(Ease::In(2.0), 0.5) < 0.3 && ease(Ease::Out(2.0), 0.5) > 0.7);
        assert!((0..100).any(|i| ease(Ease::Back(1.2), i as f32 / 100.0) > 1.05), "back goes past");
        assert_eq!(ease(Ease::Step, 0.99), 0.0);
    }

    #[test]
    fn a_track_holds_its_ends_and_passes_through_its_keys() {
        let keys = [key(100, 0.0f32, Ease::Linear), key(200, 10.0, Ease::InOut(2.0)), key(400, -5.0, Ease::Out(2.0)), key(500, -5.0, Ease::Linear)];
        for spline in [false, true] {
            assert_eq!(sample(&keys, 0.0, spline), 0.0);
            assert_eq!(sample(&keys, 900.0, spline), -5.0);
            for k in &keys {
                assert!((sample(&keys, k.t as f32, spline) - k.v).abs() < 1e-4, "at {}", k.t);
            }
        }
        // The spline is continuous across a key.
        let (l, r) = (sample(&keys, 199.9, true), sample(&keys, 200.1, true));
        assert!((l - r).abs() < 0.05, "{l} {r}");
    }

    #[test]
    fn a_spline_arcs_where_a_line_goes_straight() {
        // Three sides of a square: on the middle one a line stays on the side, the spline bulges out of it; with
        // corners at both its ends the spline goes straight too.
        let keys = [
            key(0, [0.0f32, 0.0, 0.0], Ease::Linear),
            key(100, [1.0, 0.0, 0.0], Ease::Linear),
            key(200, [1.0, 1.0, 0.0], Ease::Linear),
            key(300, [0.0, 1.0, 0.0], Ease::Linear),
        ];
        let line = sample(&keys, 150.0, false);
        let arc = sample(&keys, 150.0, true);
        assert!((line[0] - 1.0).abs() < 1e-4 && arc[0] > 1.05, "line {line:?} arc {arc:?}");
        let cornered = [keys[0], keys[1].corner(), keys[2].corner(), keys[3]];
        assert!((sample(&cornered, 150.0, true)[0] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_spring_lags_then_overshoots() {
        let step = |t: f32| if t < 100.0 { 0.0 } else { 1.0 };
        assert!(follow(0, 120.0, 5.0, 0.5, step) < 0.5, "lags");
        let peak = (100..400).step_by(10).map(|t| follow(0, t as f32, 5.0, 0.5, step)).fold(0.0f32, f32::max);
        assert!(peak > 1.05, "overshoots: {peak}");
        assert!((follow(0, 2000.0, 5.0, 0.5, step) - 1.0).abs() < 0.01, "settles");
    }

    #[test]
    fn angles_wrap_and_clamp_softly() {
        assert!((wrap(450.0) - 90.0).abs() < 1e-4 && (wrap(-190.0) - 170.0).abs() < 1e-4);
        assert!(soft_clamp(1000.0, 30.0) <= 30.0 && (soft_clamp(1.0, 30.0) - 1.0).abs() < 0.01);
    }
}
