//! LOCAL (GOKU, 12/12/2026, the player's session of 20:10: "les PNJ retombent pendant les techniques puis sont
//! téléportés"): the body a sequence of two holds, from its first frame to its last blow. One owner at a time: while it is
//! [`Held`] the sequence alone moves it, nothing hurts it, what it is dealt is added up and paid once, as it is let go.
//! Every way out goes by [`Held::let_go`].
//!
//! What was wrong: the body was thrown at its place at each pass (500 a second) as if each pass moved it. The title moves
//! bodies once a frame (33 ms): four times too fast, it went past, came back, and was put back by its coordinates as soon
//! as it was 2.5 m off. Here it is steered once a frame of the title, along a path that never jumps.
use super::*;

pub(super) type Handle = (u64, u64);
type P = [f32; 3];

/// The fastest a held body is taken, metres a second. The sequences' own are under 42; where the game's camera cuts from a
/// place to another the body is put there ([`Held::wants`], `cut`): taken across, it was late for what follows the cut.
const FASTEST: f32 = 60.0;
/// How much of what it is off its path is made up at each frame of the title: stable up to two frames late.
const MAKES_UP: f32 = 0.4;
const GRAVITY: f32 = 9.81;
/// Off its path by more than this for that many frames: its physics do not answer, it is taken by its coordinates.
const OFF: f32 = 1.5;
const OFF_FRAMES: u32 = 8;
/// Refused a fall that many times, it is taken by its coordinates too; asked again this often (ms).
const REFUSALS: u32 = 3;
const ASKS_MS: u64 = 250;
/// Nobody said where it goes for this long: the sequence has forgotten it.
pub(super) const FORGOTTEN_MS: u64 = 700;
/// What the title adds to the height asked for a character, before it is measured.
const ADDED: f32 = 1.027;
/// Its middle over the ground at the least, lying.
const LIES: f32 = 0.3;

/// How its body is moved.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// Limp, at the speed that has it on its path at the next frame.
    Limp,
    /// Frozen, without its collision, put on its path at each frame.
    Set,
}

/// What is done to it at a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Speed(P),
    Place(P),
}

pub(super) struct Held {
    pub(super) h: Handle,
    way: Way,
    /// Where it is taken at this frame; where the sequence has it; when that was last said.
    at: P,
    want: P,
    said: u64,
    /// The sequence cut to another place: there at once, at the next frame.
    cut: bool,
    /// The title's frame it was last steered at, and when.
    frame: u32,
    last: u64,
    off: u32,
    refused: u32,
    asks: u64,
    /// By how much the title raises it when it is put somewhere, and the height last asked.
    added: f32,
    asked: Option<f32>,
    /// What it was dealt since it is held, paid as it is let go.
    pub(super) owed: f32,
    speed: P,
    seen: Seen,
}

/// For the log of the player's session: how well it was held.
#[derive(Default)]
struct Seen {
    since: u64,
    frames: u32,
    off: f32,
    most: f32,
    set: u32,
    walls: u32,
    cuts: u32,
}

/// The place after `at` on the way to `want`, `dt` later.
fn toward(at: P, want: P, dt: f32) -> P {
    let way = sub3(want, at);
    let far = len3(way);
    let most = FASTEST * dt;
    if far <= most { want } else { add3(at, way, most / far) }
}

impl Held {
    fn new(h: Handle, p: P, now: u64) -> Held {
        Held { h, way: Way::Limp, at: p, want: p, said: now, cut: false, frame: 0, last: now, off: 0, refused: 0, asks: 0, added: ADDED, asked: None, owed: 0.0, speed: [0.0; 3], seen: Seen { since: now, ..Default::default() } }
    }

    /// One frame of the title, `dt` long: it is at `p`, `clear` says how far it may go from a place toward another.
    fn steer(&mut self, p: P, dt: f32, clear: impl Fn(P, P) -> P) -> Do {
        let off = len3(sub3(self.at, p));
        self.seen.frames += 1;
        self.seen.off += off;
        self.seen.most = self.seen.most.max(off);
        self.off = if off > OFF { self.off + 1 } else { 0 };
        if self.way == Way::Limp && self.off >= OFF_FRAMES {
            // From where it really is: nothing jumps.
            (self.way, self.at, self.off) = (Way::Set, p, 0);
        }
        let to = toward(self.at, self.want, dt);
        let free = clear(self.at, to);
        if len3(sub3(free, to)) > 0.05 {
            self.seen.walls += 1;
        }
        self.speed = sub3(free, self.at).map(|c| c / dt);
        let late = sub3(self.at, p);
        self.at = free;
        match self.way {
            Way::Limp => {
                let v = add3(self.speed, late, MAKES_UP / dt);
                let fast = len3(v);
                let v = if fast > FASTEST { v.map(|c| c * FASTEST / fast) } else { v };
                Do::Speed([v[0], v[1], v[2] + GRAVITY * dt])
            }
            Way::Set => {
                self.seen.set += 1;
                Do::Place(free)
            }
        }
    }
}

/// The title's frame, by its own count; by the clock when it does not say.
fn frame(now: u64) -> u32 {
    native(N_FRAME_COUNT, &[]).map(|r| r[0] as u32).filter(|n| *n != 0).unwrap_or((now / 33) as u32)
}

/// What stops someone, the characters' bodies left out (their bounds, their limbs): its own are all round it, and the
/// one he goes behind is in his way.
pub(super) const SOLID: u64 = (u32::MAX & !(4 | 8)) as u64;

/// How far `h` may go from `from` toward `to`: the ground and the walls stop it, nobody does.
fn clear(h: Handle, from: P, to: P) -> P {
    let mut to = to;
    if let Some(g) = ground::ground(h, [to[0], to[1], to[2].max(from[2]) + 0.5]) {
        to[2] = to[2].max(g + LIES);
    }
    let way = norm3(sub3(to, from));
    if !way.iter().all(|c| c.is_finite()) {
        return to;
    }
    match gojo_probe_of(SOLID, h, from, add3(to, way, 0.3)) {
        // Its back against it.
        Some((hit, _)) => {
            let room = (len3(sub3(hit, from)) - 0.35).max(0.0);
            if room < len3(sub3(to, from)) { add3(from, way, room) } else { to }
        }
        None => to,
    }
}

impl Held {
    /// The sequence takes `h`, who is at `p`, hit from `by`: turned to it, limp, nothing hurts him any more.
    pub(super) fn take(h: Handle, p: P, by: P, now: u64) -> Held {
        let mut held = Held::new(h, p, now);
        lock::frozen((h.0, h.1), false);
        native(N_INVINCIBLE, &[h.0, h.1, 1]);
        native(N_CAN_RAGDOLL, &[h.0, h.1, 1]);
        held.faces(by);
        held.falls(now);
        tracing::info!(fell = held.refused == 0, at = ?p, "mod menu: GOKU, a sequence takes him");
        held
    }

    fn faces(&self, to: P) {
        let way = sub3(to, self.at);
        if way[0].hypot(way[1]) > 0.1 {
            native(N_SET_HEADING, &[self.h.0, self.h.1, heading_of([way[0], way[1], 0.0]).to_bits() as u64]);
        }
    }

    /// Let fall, again when the title has him on his feet.
    fn falls(&mut self, now: u64) {
        if now < self.asks {
            return;
        }
        self.asks = now + ASKS_MS;
        self.refused = if fight::fall(self.h, 4_000, 20_000) { 0 } else { self.refused + 1 };
    }

    /// The sequence has him at `to` now.
    pub(super) fn wants(&mut self, to: P, cut: bool, now: u64) {
        if to.iter().all(|c| c.is_finite()) {
            (self.want, self.said) = (to, now);
            self.cut |= cut;
        }
    }

    pub(super) fn forgotten(&self, now: u64) -> bool {
        now.saturating_sub(self.said) > FORGOTTEN_MS
    }

    /// Each pass: once a frame of the title, taken where the sequence has him. `by`: where GOKU is.
    pub(super) fn step(&mut self, by: P, now: u64) {
        let (n, ms) = (frame(now), now.saturating_sub(self.last));
        if (n == self.frame || ms < 4) && ms < 100 {
            return;
        }
        let Some(p) = position_of(self.h.0, self.h.1) else { return };
        let first = self.frame == 0;
        (self.frame, self.last) = (n, now);
        let dt = if first { 0.033 } else { (ms as f32 / 1000.0).clamp(0.008, 0.07) };
        if let Some(asked) = self.asked.take()
            && (0.0..1.6).contains(&(p[2] - asked))
        {
            self.added = p[2] - asked;
        }
        let (h, was) = (self.h, self.way);
        if self.way == Way::Limp && !fight::yes(N_IS_RAGDOLL, h) {
            self.falls(now);
            if self.refused >= REFUSALS {
                (self.way, self.at) = (Way::Set, p);
            }
        }
        if std::mem::take(&mut self.cut) {
            self.seen.cuts += 1;
            (self.at, self.off, self.speed) = (clear(h, self.at, self.want), 0, [0.0; 3]);
            let to = self.at;
            native(N_SET_COORDS, &[h.0, h.1, pack(to[0], to[1]), (to[2] - self.added).to_bits() as u64, 0, 0, 0, 0, 0]);
            return;
        }
        let act = self.steer(p, dt, |a, b| clear(h, a, b));
        if self.way != was {
            lock::frozen((h.0, h.1), true);
            lock::through((h.0, h.1), true);
            tracing::warn!(refused = self.refused, at = ?p, want = ?self.want, "mod menu: GOKU, the one he holds does not fall or does not follow: taken by his coordinates");
        }
        match act {
            Do::Speed(v) => {
                native(N_ACTIVATE_PHYSICS, &[h.0, h.1]);
                native(N_SET_VELOCITY, &[h.0, h.1, pack(v[0], v[1]), v[2].to_bits() as u64]);
            }
            Do::Place(to) => {
                let z = to[2] - self.added;
                native(N_SET_COORDS, &[h.0, h.1, pack(to[0], to[1]), z.to_bits() as u64, 0, 0, 0, 0, 0]);
                self.asked = Some(z);
                self.faces(by);
            }
        }
    }

    /// Given back to the title, whole: his weight, his collision, what may hurt him; at the speed the path had him at.
    pub(super) fn let_go(self, why: &'static str, now: u64) -> (Handle, f32, P) {
        let h = self.h;
        if self.way == Way::Set {
            lock::frozen((h.0, h.1), false);
            lock::through((h.0, h.1), false);
        }
        native(N_INVINCIBLE, &[h.0, h.1, 0]);
        let s = &self.seen;
        tracing::info!(
            why,
            ms = now.saturating_sub(s.since),
            frames = s.frames,
            off_mean_m = s.off / s.frames.max(1) as f32,
            off_most_m = s.most,
            by_coordinates = s.set,
            walls = s.walls,
            cuts = s.cuts,
            refused = self.refused,
            owed = self.owed,
            "mod menu: GOKU, a sequence lets him go"
        );
        (h, self.owed, self.speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A title that moves a body once every 33 ms by its speed and its weight, and `late` frames after it was asked;
    /// passes every 2 ms. The sequence goes up, flies far, then its camera cuts ten metres away. What is the furthest it
    /// is off the path, and the furthest it goes in a frame.
    fn held(late: usize, path: impl Fn(f32) -> P, clear: impl Fn(P, P) -> P + Copy, falls: bool) -> (f32, f32, Held, P) {
        let mut h = Held::new((1, 2), path(0.0), 0);
        let mut p = path(0.0);
        let mut speeds = std::collections::VecDeque::from(vec![[0.0f32; 3]; late]);
        let (mut off, mut step) = (0.0f32, 0.0f32);
        for n in 1..150u32 {
            let t = n as f32 * 0.033;
            // Sixteen passes in a frame: only one of them steers.
            h.want = path(t);
            let was = p;
            match h.steer(p, 0.033, clear) {
                Do::Speed(v) => {
                    speeds.push_back(v);
                    let mut v = speeds.pop_front().unwrap();
                    if falls {
                        v = [0.0, 0.0, -9.0];
                    }
                    v[2] -= GRAVITY * 0.033;
                    p = add3(p, v, 0.033);
                }
                Do::Place(to) => p = to,
            }
            off = off.max(len3(sub3(p, h.at)));
            step = step.max(len3(sub3(p, was)));
        }
        (off, step, h, p)
    }

    fn sequence(t: f32) -> P {
        let up = 8.0 * (t * 1.5).min(1.0);
        // The camera cuts at three seconds: ten metres in no time.
        let cut = if t > 3.0 { 10.0 } else { 0.0 };
        [3.0 * (t * 4.0).sin() + cut, 40.0 * (t - 1.0).clamp(0.0, 1.0), up]
    }

    /// With a title up to two frames late; then what the player saw.
    #[test]
    fn held_he_is_on_his_path_and_never_jumps() {
        for late in 0..3 {
            let (off, step, h, p) = held(late, sequence, |_, b| b, false);
            assert!(h.way == Way::Limp && off < [0.1, 2.1, 4.6][late], "{late}: {off}");
            assert!(step < FASTEST * 0.033 * 1.3, "{late}: {step} m in a frame");
            assert!(len3(sub3(p, sequence(149.0 * 0.033))) < 0.8, "{late}: {p:?}");
        }
        // As it was: the speed of the whole way in one pass of sixteen, kept for the whole frame, and the metre the title
        // adds when he is put somewhere: thrown back and forth by a metre and more on a path that stands still.
        let (mut p, mut thrown) = (sequence(0.0), 0);
        for n in 1..150u32 {
            let (way, was) = (sub3(sequence(n as f32 * 0.033), p), p);
            p = if len3(way) > 2.5 { add3(p, add3(way, [0.0, 0.0, 1.0], ADDED), 1.0) } else { add3(p, way.map(|c| (c / 0.008).clamp(-60.0, 60.0)), 0.033) };
            thrown += u32::from(len3(sub3(p, was)) > 1.0 && len3(sub3(sequence(n as f32 * 0.033), sequence((n - 1) as f32 * 0.033))) < 0.5);
        }
        assert!(thrown > 20, "{thrown}");
    }

    /// One who does not answer is taken by his coordinates from where he is, still without a jump.
    #[test]
    fn one_who_does_not_follow_is_taken_by_his_coordinates() {
        let (_, step, h, p) = held(0, |t| [0.0, 20.0 * t.min(2.0), 3.0], |_, b| b, true);
        assert!(h.way == Way::Set && step < FASTEST * 0.033 + 0.01, "{step}");
        assert!(len3(sub3(p, [0.0, 40.0, 3.0])) < 0.01, "{p:?}");
    }

    /// A wall on the path: he stays against it, then goes on once the path comes back.
    #[test]
    fn a_wall_stops_him_and_nothing_takes_him_through_it() {
        let wall = |_: P, b: P| [b[0], b[1].min(5.0), b[2]];
        let (_, _, h, p) = held(0, |t| [0.0, if t < 3.0 { 20.0 * t } else { 2.0 }, 1.0], wall, false);
        assert!(h.seen.walls > 10 && h.way == Way::Limp, "{} {:?}", h.seen.walls, h.way);
        assert!(len3(sub3(p, [0.0, 2.0, 1.0])) < 0.1, "{p:?}");
    }
}
