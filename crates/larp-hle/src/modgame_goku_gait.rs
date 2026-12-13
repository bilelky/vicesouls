//! LOCAL (GOKU, 12/12/2026, the player: "locomotion permanente avec MODEL SOURCE = BT3 ORIGINAL"): how a body of the first
//! game's stands, jumps, falls and lands while nothing else has him. The title's character stays what holds him up and moves
//! him; only what is drawn is said here. What that game has for one on foot: one standing pose, his guard (it has no other, no
//! walk and no run: there one glides, and gliding along a street is what the player does not want), a jump, a fall, a
//! landing. Walking, running and everything the title alone does (a door, a car, a ladder, a telephone, an aim) stay the
//! title's, put on his own bones by the drawing (`skinned::own_rows`).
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

/// Since when the title's character does something of its own with its body, as the drawing last saw it (0: it stands).
static BUSY: AtomicU64 = AtomicU64::new(0);

/// The title's own pose at this picture, before anything is set on it.
pub(super) fn seen(skeleton: &[[f32; 3]], now: u64) {
    if rests(skeleton) {
        BUSY.store(0, Ordering::Relaxed);
    } else {
        let _ = BUSY.compare_exchange(0, now.max(1), Ordering::Relaxed, Ordering::Relaxed);
    }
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
