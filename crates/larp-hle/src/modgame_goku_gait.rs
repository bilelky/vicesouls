//! LOCAL (GOKU, 12/12/2026, the player: "locomotion permanente avec MODEL SOURCE = BT3 ORIGINAL"): how a body of the first
//! game's stands, jumps, falls and lands while nothing else has him. The title's character stays what holds him up and moves
//! him; only what is drawn is said here. What that game has for one on foot: one standing pose, his guard (it has no other, no
//! walk and no run: there one glides, and gliding along a street is what the player does not want), a jump, a fall, a
//! landing. Walking and everything the title alone does (a door, a car, a ladder, a telephone, an aim) stay the
//! title's, put on his own bones by the drawing (`skinned::own_rows`).
//!
//! 16/12/2026, the player: a character who has a run of his own (`gk_<style>_run`) is drawn with it when the title runs him
//! on the ground, its steps as fast as he really goes ([`Run`]). One without stays the title's, as before.
use super::*;
use larp_modmenu::clips;

/// Still this long before his guard comes back after a step, and how it fades in (ms).
pub(super) const STANDS_MS: u64 = 160;
pub(super) const STANDS_FADE: u64 = 240;
/// The title's character does something else with its body this long before his guard gives way to it.
const BUSY_MS: u64 = 350;
/// In the air: this high over where he stands, and this fast down when nobody told a jump (a step, a kerb, a stair: no).
const OFF: f32 = 0.30;
const DROPS: f32 = -2.4;
/// Hanging from something: in the air without going up or down this long.
const HANGS_MS: u64 = 300;

/// What is drawn of him in the air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Air {
    Springs,
    Rises,
    Falls,
    Lands,
}

impl Air {
    pub(super) fn clip(self) -> &'static str {
        match self {
            Air::Springs => "jump_start",
            Air::Rises => "jump_loop",
            Air::Falls => "fall_loop",
            Air::Lands => "jump_land",
        }
    }
}

/// What a pass sees of him, the title holding him up.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seen {
    /// How fast he goes up (metres a second), his feet's height over the ground when it is known, the title's jump.
    pub rise: f32,
    pub over: Option<f32>,
    pub jumps: bool,
    /// The player asks him to move or does something with him.
    pub wants: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Gait {
    air: Option<(Air, u64)>,
    /// Since when he goes neither up nor down; left to the title until he touches the ground.
    hangs: Option<u64>,
    left: bool,
}

/// What to do with what is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Do {
    Nothing,
    Play(Air),
    /// The title's own pose again.
    Leave,
}

impl Gait {
    pub(super) const fn new() -> Gait {
        Gait { air: None, hangs: None, left: false }
    }

    pub(super) fn airborne(&self) -> bool {
        self.air.is_some()
    }

    /// He hangs or climbs: the title's until he touches the ground.
    pub(super) fn left(&self) -> bool {
        self.left
    }

    /// Something else has him: nothing to leave.
    pub(super) fn forget(&mut self) {
        *self = Gait::new();
    }

    /// Whether the ground under him is worth looking for at this pass.
    pub(super) fn looks(&self, rise: f32, jumps: bool) -> bool {
        self.air.is_some() || self.left || jumps || rise < DROPS
    }

    pub(super) fn step(&mut self, s: Seen, now: u64) -> Do {
        let off = s.over.is_none_or(|o| o > OFF);
        if self.left {
            self.left = off;
            return Do::Nothing;
        }
        let Some((air, since)) = self.air else {
            let next = if s.jumps { if s.rise > 1.0 { Air::Rises } else { Air::Springs } } else if s.rise < DROPS && off { Air::Falls } else { return Do::Nothing };
            (self.air, self.hangs) = (Some((next, now)), None);
            return Do::Play(next);
        };
        let age = now.saturating_sub(since);
        if air == Air::Lands {
            if age >= 200 || s.wants && age >= 90 {
                self.air = None;
                return Do::Leave;
            }
            return Do::Nothing;
        }
        // Up a wall, on a ladder, in water: neither up nor down for a while, and not on the ground.
        if off && s.rise.abs() < 0.35 && air != Air::Springs {
            if now.saturating_sub(*self.hangs.get_or_insert(now)) >= HANGS_MS {
                (self.air, self.left) = (None, true);
                return Do::Leave;
            }
        } else {
            self.hangs = None;
        }
        let next = match air {
            Air::Springs if s.rise > 1.0 => Air::Rises,
            // A jump that never left the ground (a step over something).
            Air::Springs if age > 600 && !s.jumps => {
                self.air = None;
                return Do::Leave;
            }
            Air::Rises | Air::Springs if s.rise < -0.6 && off => Air::Falls,
            Air::Rises | Air::Falls if !off && s.rise < 1.0 && age > 80 => Air::Lands,
            _ => return Do::Nothing,
        };
        self.air = Some((next, now));
        Do::Play(next)
    }
}

/// He goes this fast at least (metres a second) for this long before his own run is drawn: no walk, no step aside.
const RUNS: f32 = 2.6;
const RUNS_MS: u64 = 90;
/// It is left when he goes slower than this, or the title no longer says he runs, for this long; at once when he stands.
const SLOWS: f32 = 1.8;
const SLOWS_MS: u64 = 150;
const STOPS: f32 = 0.5;
/// How his steps may be slowed or hurried to the ground he covers.
const PACE: std::ops::RangeInclusive<f32> = 0.6..=1.7;

/// What a pass sees of one who may run.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct OnFoot {
    /// The title says he runs or sprints; nothing else has his body.
    pub told: bool,
    pub free: bool,
    /// How fast he really goes (metres a second).
    pub speed: f32,
}

/// What to do with what is drawn; with how fast he goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Runs {
    No,
    Begins(f32),
    Goes(f32),
    Ends,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Run {
    on: bool,
    /// Since when he does the other thing than what is drawn.
    other: Option<u64>,
    /// How fast he goes, evened out: the title moves him by jerks.
    speed: f32,
}

impl Run {
    pub(super) const fn new() -> Run {
        Run { on: false, other: None, speed: 0.0 }
    }

    /// Something else has him; whether his run was drawn.
    pub(super) fn forget(&mut self) -> bool {
        std::mem::replace(self, Run::new()).on
    }

    pub(super) fn step(&mut self, s: OnFoot, dt_ms: u64, now: u64) -> Runs {
        if !s.free || !s.speed.is_finite() {
            return if self.forget() { Runs::Ends } else { Runs::No };
        }
        let runs = s.told && s.speed >= if self.on { SLOWS } else { RUNS };
        if runs == self.on {
            self.other = None;
        }
        let long = runs != self.on && now.saturating_sub(*self.other.get_or_insert(now)) >= if self.on { SLOWS_MS } else { RUNS_MS };
        if !self.on {
            if !long {
                return Runs::No;
            }
            *self = Run { on: true, other: None, speed: s.speed };
            return Runs::Begins(self.speed);
        }
        if long || s.speed < STOPS {
            self.forget();
            return Runs::Ends;
        }
        self.speed += (s.speed - self.speed) * (dt_ms as f32 / 150.0).min(1.0);
        Runs::Goes(self.speed)
    }
}

/// How fast his run is played for his feet to stay on the ground they are on: `speed` is his, `own` the clip's.
fn pace(speed: f32, own: Option<f32>) -> f32 {
    own.map_or(1.0, |o| speed / o).clamp(*PACE.start(), *PACE.end())
}

/// The run of his form's style, if he has one, and how fast it goes as it was made. Looked for once a style.
pub(super) fn own_run(style: &str) -> Option<(String, Option<f32>)> {
    type Of = Option<(String, Option<f32>)>;
    static LAST: std::sync::Mutex<Option<(String, Of)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_ref().is_none_or(|l| l.0 != style) {
        let name = format!("gk_{style}_run");
        let found = clips::there(&name).then(|| clips::clip(&name)).flatten().map(|c| (name, c.stride()));
        tracing::info!(style, run = ?found, "mod menu: GOKU, a run of his own");
        *last = Some((style.to_owned(), found));
    }
    last.as_ref()?.1.clone()
}

/// Whether what plays is a run, or nothing does: no movement of something else's is taken away for it.
pub(super) fn may_run() -> bool {
    clips::HIS.name().is_none_or(|n| n.ends_with("_run"))
}

/// His run at `speed`, begun if it does not play yet.
pub(super) fn runs((name, own): &(String, Option<f32>), speed: f32, now: u64) -> bool {
    let on = clips::plays(name) || clips::play_phase(name, now, now, clips::Phase { speed: 1.0, looped: true, fade: 160, out: 200, planted: true });
    clips::pace(now, pace(speed, *own));
    on
}

/// Since when the title's character does something of its own with its body, as the drawing last saw it (0: it stands).
static BUSY: AtomicU64 = AtomicU64::new(0);
/// The same of one who runs: since when its pose is no run's.
static HELD: AtomicU64 = AtomicU64::new(0);

/// The title's own pose at this picture, before anything is set on it.
pub(super) fn seen(skeleton: &[[f32; 3]], now: u64) {
    for (since, so) in [(&BUSY, rests(skeleton)), (&HELD, strides(skeleton))] {
        if so {
            since.store(0, Ordering::Relaxed);
        } else {
            let _ = since.compare_exchange(0, now.max(1), Ordering::Relaxed, Ordering::Relaxed);
        }
    }
}

/// Whether the title's character, when it runs, does only that (his own run may be drawn in its place).
pub(super) fn only_runs(now: u64) -> bool {
    let since = HELD.load(Ordering::Relaxed);
    since == 0 || now.saturating_sub(since) < RUNS_MS
}

/// Upright or leant ahead, its hands no higher than its neck, a leg under it: what a run may look like. A telephone, a
/// ladder, a swim, a roll, a crouch are none of it.
fn strides(s: &[[f32; 3]]) -> bool {
    let (Some(&o), Some(&neck), true) = (s.first(), s.get(2), s.len() > 16) else { return true };
    let up = sub3(neck, o);
    let l = len3(up);
    if !l.is_finite() || l < 0.1 {
        return true;
    }
    up[2] / l > 0.75 && [s[6], s[9]].iter().all(|h| h[2] < neck[2] + 0.05) && o[2] - s[12][2].min(s[16][2]) > 0.55
}

/// Whether the title's character only stands there (his guard may be drawn in its place).
pub(super) fn stands(now: u64) -> bool {
    let since = BUSY.load(Ordering::Relaxed);
    since == 0 || now.saturating_sub(since) < BUSY_MS
}

/// Upright on both legs, its hands down at its sides: the pose of one who waits. A telephone, a door, a wheel, a wall, a
/// ladder, a weapon aimed, a crouch are none of it.
fn rests(s: &[[f32; 3]]) -> bool {
    let (Some(&o), Some(&chest), Some(&neck)) = (s.first(), s.get(1), s.get(2)) else { return true };
    let up = sub3(neck, o);
    let l = len3(up);
    if !l.is_finite() || l < 0.1 {
        return true;
    }
    let hand = |h: [f32; 3]| h[2] < chest[2] + 0.05 && (h[0] - o[0]).hypot(h[1] - o[1]) < 0.6;
    let foot = |f: [f32; 3]| o[2] - f[2] > 0.62;
    up[2] / l > 0.9 && hand(s[6]) && hand(s[9]) && foot(s[12]) && foot(s[16])
}

/// His clip for `air` in his form's style.
pub(super) fn play(air: Air, style: &str, now: u64) -> bool {
    let looped = matches!(air, Air::Rises | Air::Falls);
    let fade = match air {
        Air::Springs => 60,
        Air::Rises => 90,
        Air::Falls => 260,
        Air::Lands => 50,
    };
    clips::play_phase(&format!("gk_{style}_{}", air.clip()), now, now, clips::Phase { speed: 1.0, looped, fade, out: 200, planted: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(path: &[(u64, Seen)]) -> Vec<(u64, Do)> {
        let mut g = Gait::new();
        path.iter().map(|(t, s)| (*t, g.step(*s, *t))).filter(|x| x.1 != Do::Nothing).collect()
    }

    /// A body thrown up at `up` metres a second from the ground, `told` a jump for its first moments, seen every 15 ms.
    fn leap(up: f32, told: bool, wants: bool) -> Vec<(u64, Seen)> {
        (0..120u64)
            .map(|i| {
                let t = i as f32 * 0.015;
                let (z, v) = (up * t - 4.9 * t * t, up - 9.8 * t);
                let (z, v) = if z < 0.0 && t > 0.0 { (0.0, 0.0) } else { (z, v) };
                (1_000 + i * 15, Seen { rise: v, over: Some(z), jumps: told && v > -1.0 && i < 40, wants })
            })
            .collect()
    }

    #[test]
    fn a_jump_rises_falls_lands_and_gives_him_back() {
        let did = run(&leap(4.5, true, false));
        let what: Vec<Do> = did.iter().map(|d| d.1).collect();
        assert_eq!(what, [Do::Play(Air::Rises), Do::Play(Air::Falls), Do::Play(Air::Lands), Do::Leave]);
        // Landed as his feet come near the ground, given back a fifth of a second after; sooner when he runs on.
        let (land, back) = (did[2].0, did[3].0);
        assert!((1_850..1_950).contains(&land) && (190..230).contains(&(back - land)), "{did:?}");
        let on = run(&leap(4.5, true, true));
        assert!(on[3].0 - on[2].0 < 120, "{on:?}");
    }

    #[test]
    fn stairs_kerbs_and_slopes_are_no_fall_and_a_drop_is_one() {
        // Down a stair: 1.5 m/s, his feet on it.
        let stairs: Vec<_> = (0..60u64).map(|i| (i * 15, Seen { rise: -1.5, over: Some(0.1), ..Default::default() })).collect();
        assert!(run(&stairs).is_empty());
        // A slope run down at 3 m/s with the ground under his feet.
        let slope: Vec<_> = (0..60u64).map(|i| (i * 15, Seen { rise: -3.0, over: Some(0.15), ..Default::default() })).collect();
        assert!(run(&slope).is_empty());
        let drop: Vec<_> = (0..60u64).map(|i| (i * 15, Seen { rise: -9.8 * i as f32 * 0.015, over: Some((3.0 - 4.9 * (i as f32 * 0.015).powi(2)).max(0.0)), ..Default::default() })).collect();
        assert_eq!(run(&drop).iter().take(2).map(|d| d.1).collect::<Vec<_>>(), [Do::Play(Air::Falls), Do::Play(Air::Lands)]);
    }

    #[test]
    fn one_who_hangs_or_climbs_is_left_to_the_title_until_he_is_down() {
        let mut path = leap(4.5, true, true);
        path.truncate(30);
        path.extend((30..200u64).map(|i| (1_000 + i * 15, Seen { rise: 0.05, over: Some(1.2), wants: true, ..Default::default() })));
        let did = run(&path);
        assert_eq!(did.last().unwrap().1, Do::Leave);
        assert!(did.len() <= 3 && did.last().unwrap().0 < 1_000 + 30 * 15 + 400, "{did:?}");
    }

    /// The passes of one who goes as fast as `speed` says at each, every 15 ms: what he did, and when.
    fn on_foot(passes: u64, at: impl Fn(u64) -> OnFoot) -> Vec<(u64, Runs)> {
        let mut r = Run::new();
        (0..passes).map(|i| (i * 15, r.step(at(i * 15), 15, 1_000 + i * 15))).filter(|x| !matches!(x.1, Runs::No | Runs::Goes(_))).collect()
    }

    #[test]
    fn he_runs_his_own_run_from_when_he_really_runs_to_when_he_stops() {
        let did = on_foot(200, |t| {
            let speed = match t {
                0..600 => 1.5,
                600..1_800 => 5.0,
                _ => 0.0,
            };
            OnFoot { told: speed > 2.0, free: true, speed }
        });
        assert!(matches!(did[..], [(600..=720, Runs::Begins(5.0)), (1_800..=1_830, Runs::Ends)]), "{did:?}");
    }

    #[test]
    fn a_walk_a_push_and_one_pass_untold_change_nothing() {
        // Fast without the title running him (a car's blow, a slide); told to run and held by a wall.
        assert!(on_foot(100, |_| OnFoot { told: false, free: true, speed: 6.0 }).is_empty());
        assert!(on_foot(100, |_| OnFoot { told: true, free: true, speed: 0.4 }).is_empty());
        assert!(on_foot(100, |_| OnFoot { told: true, free: false, speed: 6.0 }).is_empty());
        // Sixty milliseconds untold, or slowed in a turn, in the middle of his run.
        let did = on_foot(200, |t| OnFoot { told: !(900..960).contains(&t), free: true, speed: if (1_500..1_590).contains(&t) { 1.2 } else { 5.0 } });
        assert_eq!(did.len(), 1, "{did:?}");
    }

    #[test]
    fn what_takes_him_ends_his_run_at_once() {
        let did = on_foot(100, |t| OnFoot { told: true, free: t < 600, speed: 5.0 });
        assert!(matches!(did[..], [(_, Runs::Begins(_)), (600, Runs::Ends)]), "{did:?}");
        let mut r = Run::new();
        assert!(!r.forget());
        (0..20).for_each(|i| _ = r.step(OnFoot { told: true, free: true, speed: 5.0 }, 15, i * 15));
        assert!(r.forget() && !r.forget());
    }

    #[test]
    fn his_steps_are_as_fast_as_the_ground_within_reason() {
        assert_eq!((pace(5.0, Some(5.0)), pace(6.0, Some(5.0)), pace(5.0, None)), (1.0, 1.2, 1.0));
        assert_eq!((pace(1.8, Some(9.0)), pace(9.0, Some(2.0))), (0.6, 1.7));
        // Jerks of the title's are not in his steps.
        let mut r = Run::new();
        let mut went = Vec::new();
        for i in 0..200u64 {
            if let Runs::Goes(v) = r.step(OnFoot { told: true, free: true, speed: if i % 2 == 0 { 4.0 } else { 6.0 } }, 15, i * 15) {
                went.push(v);
            }
        }
        assert!(went[60..].iter().all(|v| (4.7..5.3).contains(v)), "{:?}", &went[60..64]);
    }

    #[test]
    fn only_one_who_runs_and_nothing_more_is_given_his_run() {
        let mut s = vec![[0.0f32; 3]; 64];
        for (j, p) in [(1, [0.0, 0.05, 0.33]), (2, [0.0, 0.12, 0.5]), (6, [0.25, 0.3, 0.25]), (9, [-0.25, -0.25, 0.05]), (12, [0.12, 0.35, -0.8]), (16, [-0.12, -0.6, -0.4])] {
            s[j] = p;
        }
        assert!(strides(&s) && !rests(&s));
        let with = |j: usize, p: [f32; 3]| {
            let mut t = s.clone();
            t[j] = p;
            strides(&t)
        };
        assert!(!with(6, [0.1, 0.15, 0.62]), "a telephone at his ear");
        assert!(!with(2, [0.0, 0.45, 0.2]), "swims, rolls");
        assert!(!with(12, [0.12, 0.35, -0.45]), "crouched");
    }

    #[test]
    fn only_one_who_waits_stands_in_his_guard() {
        let mut s = vec![[0.0f32; 3]; 64];
        for (j, p) in [(1, [0.0, 0.0, 0.33]), (2, [0.0, 0.02, 0.5]), (6, [0.3, 0.0, -0.05]), (9, [-0.3, 0.0, -0.05]), (12, [0.12, 0.0, -0.9]), (16, [-0.12, 0.0, -0.9])] {
            s[j] = p;
        }
        assert!(rests(&s));
        let with = |j: usize, p: [f32; 3]| {
            let mut t = s.clone();
            t[j] = p;
            rests(&t)
        };
        assert!(!with(6, [0.1, 0.15, 0.6]), "a telephone at his ear");
        assert!(!with(9, [-0.2, 0.75, 0.2]), "a door pulled");
        assert!(!with(16, [-0.12, 0.4, -0.4]), "a seat, a step up");
        assert!(!with(2, [0.0, 0.4, 0.35]), "bent over");
    }
}
