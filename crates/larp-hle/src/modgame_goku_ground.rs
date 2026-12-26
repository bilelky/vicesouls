//! LOCAL (GOKU, 12/12/2026, the player's test: "Goku monte pendant les combos"): where he is put. The title adds about a
//! metre to the height it is asked for a character (it takes the ground's, and answers the body's middle): asked for
//! "where he is", it put him a metre higher, at each blow's run, at each technique's end, at each pass in the air. Here
//! every height is the body's own, and one on foot is found again from the ground, never from where he was put before:
//! nothing can add up. SUKUNA's and GOJO's own placing is left as it is.
use super::*;

/// What the title adds to a character's height asked (seen: 1.027 m, frozen or not, in the player's session of 12/12).
const ADDED: f32 = 1.027;
/// A body's middle over the ground it stands on, before it is measured.
const STAND: f32 = 1.0;
/// The fastest a body held in a fight comes down, metres a second.
const FALLS: f32 = 9.0;
/// The deepest drop he runs down (off a car, a low wall); past it he stops at the edge.
const DROP: f32 = 2.5;

struct Put {
    /// Where he was last asked to be (his middle), the height really given to the title, and what it adds.
    wanted: [f32; 3],
    asked: f32,
    added: f32,
    /// His middle over the ground when he stands by himself.
    stand: f32,
}

static PUT: std::sync::Mutex<Put> = std::sync::Mutex::new(Put { wanted: [0.0; 3], asked: 0.0, added: ADDED, stand: STAND });

/// GOKU's middle put at `p`, still. Asked twice for the same place, what the title really adds is read again.
pub(super) fn place(c0: u64, c1: u64, p: [f32; 3]) {
    if !p.iter().all(|c| c.is_finite()) {
        return;
    }
    let mut put = PUT.lock().unwrap_or_else(|e| e.into_inner());
    if len3(sub3(p, put.wanted)) < 0.001
        && let Some(q) = position_of(c0, c1)
        && (q[0] - p[0]).hypot(q[1] - p[1]) < 0.05
        && (0.8..1.2).contains(&(q[2] - put.asked))
    {
        put.added = q[2] - put.asked;
    }
    (put.wanted, put.asked) = (p, p[2] - put.added);
    gojo_place(c0, c1, [p[0], p[1], put.asked]);
}

/// His middle over the ground when he stands.
pub(super) fn stand() -> f32 {
    PUT.lock().unwrap_or_else(|e| e.into_inner()).stand
}

/// Told where he is while the title holds him up by itself, still and on foot: how high he stands. Not while he may still
/// hang where he was let go: what was learnt then put him 2 cm higher at each end (the player's session of 12/12, 18:13).
pub(super) fn standing(c: (u64, u64), p: [f32; 3]) {
    {
        let k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if k.by.is_some() || k.let_go.is_some() {
            return;
        }
    }
    if let Some(g) = ground(c, p)
        && (0.85..1.15).contains(&(p[2] - g))
    {
        let mut put = PUT.lock().unwrap_or_else(|e| e.into_inner());
        put.stand += (p[2] - g - put.stand) * 0.2;
    }
}

/// What he stands on under `p` (looked for from his chest: a floor over his head is not his): the map's ground; when
/// that one is well under his feet, whatever the title's ray meets before it (a car's roof, a prop, which the ground's
/// native does not know).
pub(super) fn ground(c: (u64, u64), p: [f32; 3]) -> Option<f32> {
    let map = ground_below(p[0], p[1], p[2] + 0.5);
    if map.is_some_and(|g| p[2] - g - STAND < 0.35) {
        return map;
    }
    let under = gojo_probe(c.0, c.1, p, [p[0], p[1], p[2] - STAND - 0.6]).map(|h| h.0[2]).filter(|z| z.is_finite());
    match (map, under) {
        (Some(g), Some(u)) => Some(g.max(u)),
        (g, u) => g.or(u),
    }
}

/// [`ground_or_over`] for who was just at `from`: over a slope, gone far at once, he may be well under it.
pub(super) fn ground_from(c: (u64, u64), from: [f32; 3], p: [f32; 3]) -> Option<f32> {
    let far = (p[0] - from[0]).hypot(p[1] - from[1]);
    ground_or_over(c, p).or_else(|| (far > 4.0).then(|| ground(c, [p[0], p[1], p[2] + far])).flatten())
}

/// [`ground`]; from under it, the one over him: put under the ground he falls asleep there for good (the player's session
/// of 12/12, 20:10: at each DRAGON FIST, until his next flight).
pub(super) fn ground_or_over(c: (u64, u64), p: [f32; 3]) -> Option<f32> {
    ground(c, p).or_else(|| ground(c, [p[0], p[1], p[2] + 4.0]))
}

/// Held on foot by a technique: down to the ground when it took him in the air (let go up there he stays there).
pub(super) fn settle(c: (u64, u64), at: [f32; 3], dt: f32) -> [f32; 3] {
    let to = walk(at, [0.0; 3], dt, stand(), |p| ground(c, p), |_, _| true);
    if (to[2] - at[2]).abs() > 0.01 {
        place(c.0, c.1, to);
        return to;
    }
    at
}

/// Who holds him where he stands, and what became of it since he was let go. Every move of his that stops him says so
/// here; nobody else freezes him, so that whatever goes wrong he is given back ([`watch`]).
struct Kept {
    by: Option<&'static str>,
    let_go: Option<LetGo>,
}

static KEPT: std::sync::Mutex<Kept> = std::sync::Mutex::new(Kept { by: None, let_go: None });

/// He was let go: where he was first seen after, whether he has moved since, how often he was woken.
struct LetGo {
    why: &'static str,
    since: u64,
    seen: Option<[f32; 3]>,
    /// Put a little over the ground he falls on it at once when his body is awake.
    falls: bool,
    /// He moved by himself since: what may still be done for one deaf to the stick after that (a wall does it too).
    awake: bool,
    tries: u32,
    wakes: u32,
    next: u64,
    /// Where he was when the player last began to ask him to move, and when.
    asks: Option<([f32; 3], u64)>,
    /// Taken out of the title's physics until then, to be put back in them: what the flight did, and what alone woke him
    /// in the player's session of 12/12, 20:10 (fourteen wakes without it did nothing).
    out: Option<u64>,
    /// When he was last looked at: not while no fighter of ours is played.
    watched: u64,
}

/// Awake, he has come down those two centimetres well before this (ms); asked to walk, he has moved before that.
const ASLEEP_MS: u64 = 250;
const DEAF_MS: u64 = 700;
/// Woken again at most this often, and looked after this long.
const WAKE_EVERY_MS: u64 = 350;
/// Out of the physics for two or three frames of the title (ms).
const OUT_MS: u64 = 90;
const LOOKED_AFTER_MS: u64 = 20_000;

impl LetGo {
    fn new(why: &'static str, falls: bool, now: u64) -> LetGo {
        LetGo { why, since: now, seen: None, falls, awake: false, tries: 2, wakes: 0, next: now + ASLEEP_MS, asks: None, out: None, watched: now }
    }

    /// He is at `p` now, and the player asks him to move (`wants`): whether he is stuck, so to be woken.
    fn stuck(&mut self, p: [f32; 3], wants: bool, now: u64) -> bool {
        // Not looked at for a while (the game's own character was played): where he was then says nothing any more.
        if now.saturating_sub(std::mem::replace(&mut self.watched, now)) > 1_000 {
            (self.seen, self.falls, self.asks) = (None, false, None);
        }
        let seen = *self.seen.get_or_insert(p);
        if len3(sub3(p, seen)) > 0.004 {
            (self.falls, self.awake) = (false, true);
        }
        match self.asks {
            Some((at, _)) if !wants || len3(sub3(p, at)) > 0.0015 => self.asks = wants.then_some((p, now)),
            None if wants => self.asks = Some((p, now)),
            _ => {}
        }
        let deaf = self.asks.is_some_and(|(_, since)| now.saturating_sub(since) >= DEAF_MS);
        if now < self.next || !(self.falls || deaf && (!self.awake || self.tries > 0)) {
            return false;
        }
        if self.awake {
            self.tries -= 1;
        }
        self.wakes += 1;
        self.next = now + WAKE_EVERY_MS;
        self.asks = None;
        // Put over the ground again: he is to come down again.
        (self.seen, self.falls) = (None, true);
        true
    }

    /// Nothing more to look after.
    fn done(&self, now: u64) -> bool {
        now.saturating_sub(self.since) > LOOKED_AFTER_MS || !self.falls && self.asks.is_none() && now.saturating_sub(self.since) > 5_000
    }
}

/// Held where he stands by `who`, his walk cut short.
pub(super) fn hold(c0: u64, c1: u64, who: &'static str) {
    if KEPT.lock().unwrap_or_else(|e| e.into_inner()).let_go.as_ref().is_some_and(|l| l.out.is_some()) {
        lock::through((c0, c1), false);
    }
    native(N_CLEAR_TASKS_NOW, &[c0, c1]);
    lock::frozen((c0, c1), true);
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Kept { by: Some(who), let_go: None };
}

/// Let go on his feet: on the ground when it is near (let go a little over it, the title leaves him there: 0.13 m, then
/// 0.25, in the player's session), else where he is, never higher than he stands. His body is woken: let go and put down
/// as a teleport does, it slept on for 80 s in the player's session of 12/12, 18:13, after each transformation.
pub(super) fn set_down(c0: u64, c1: u64, why: &'static str) {
    let now = waypoint_clock();
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    k.by = None;
    if k.let_go.as_ref().is_some_and(|l| l.out.is_some()) {
        lock::through((c0, c1), false);
    }
    if gojo_mover(c0, c1) != (c0, c1) {
        lock::frozen((c0, c1), false);
        k.let_go = None;
        return;
    }
    let falls = wake(c0, c1, 0.02);
    k.let_go = Some(LetGo::new(why, falls, now));
    tracing::info!(why, falls, "mod menu: GOKU, let go on his feet");
}

/// When he was last put a little over the ground to wake him (ms): that is not him moving.
static WOKEN: AtomicU64 = AtomicU64::new(0);

pub(super) fn just_woken(now: u64) -> bool {
    now.saturating_sub(WOKEN.load(Ordering::Relaxed)) < 250
}

/// The last script that held him has let him go, after he was: he comes down from where he was put.
pub(super) fn freed(c0: u64, c1: u64) {
    if KEPT.lock().unwrap_or_else(|e| e.into_inner()).by.is_none() {
        activate(c0, c1);
    }
}

fn activate(c0: u64, c1: u64) {
    native(N_DYNAMIC, &[c0, c1, 1]);
    native(N_ACTIVATE_PHYSICS, &[c0, c1]);
    native(N_SET_VELOCITY, &[c0, c1, 0, (-0.6f32).to_bits() as u64]);
}

/// Free, awake, `over` the ground he stands on and coming down. Whether there is a ground for that.
fn wake(c0: u64, c1: u64, over: f32) -> bool {
    lock::frozen((c0, c1), false);
    let Some(p) = position_of(c0, c1) else { return false };
    let floor = ground((c0, c1), p);
    let z = set_down_at(p[2], floor, stand());
    let near = z != p[2] || floor.is_some_and(|g| (z - g - stand()).abs() < 0.05);
    place(c0, c1, [p[0], p[1], if near { z - 0.02 + over } else { z }]);
    activate(c0, c1);
    WOKEN.store(waypoint_clock(), Ordering::Relaxed);
    near
}

/// Each pass: `ours`, whether a move of his has him now (a technique, a blow, the flight); `title`, whether the title does
/// (a vehicle, a fall, his death). Held with neither, he is let go; let go and still asleep, or deaf to the stick, he is
/// woken again, harder. Nothing of it while he is ours.
pub(super) fn watch(c0: u64, c1: u64, ours: bool, title: bool, wants: bool, now: u64) {
    let by = {
        let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if k.let_go.as_ref().is_some_and(|l| l.out.is_some()) && (ours || title) {
            // Taken again meanwhile: his collision is his at once (the flight takes it from him itself).
            if !larp_modmenu::features::goku_flying() {
                lock::through((c0, c1), false);
            }
            k.let_go.as_mut().unwrap().out = None;
        }
        if ours {
            return;
        }
        if title {
            if let Some(by) = k.by.take() {
                tracing::warn!(by, "mod menu: GOKU, still held and the title has him: let go");
                lock::frozen((c0, c1), false);
            }
            k.let_go = None;
            return;
        }
        k.by
    };
    if let Some(by) = by {
        tracing::warn!(by, "mod menu: GOKU, still held and nobody has him: given back");
        set_down(c0, c1, "nobody has him");
        return;
    }
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(l) = k.let_go.as_mut() else { return };
    let Some(p) = position_of(c0, c1) else { return };
    let was = l.falls;
    const OVER: [f32; 3] = [0.04, 0.1, 0.15];
    if let Some(until) = l.out {
        if now >= until {
            l.out = None;
            lock::through((c0, c1), false);
            l.falls = wake(c0, c1, OVER[(l.wakes as usize - 1).min(2)]);
            l.next = now + WAKE_EVERY_MS;
        }
        return;
    }
    if l.stuck(p, wants, now) {
        let n = l.wakes;
        // Past the first, out of the physics and back: his tasks, his collision, his weight, all anew.
        if n > 1 {
            native(N_CLEAR_TASKS_NOW, &[c0, c1]);
            lock::frozen((c0, c1), true);
            lock::through((c0, c1), true);
            l.out = Some(now + OUT_MS);
        } else {
            l.falls = wake(c0, c1, OVER[0]);
        }
        tracing::warn!(why = l.why, wakes = n, at = ?p, wants, after_ms = now - l.since, "mod menu: GOKU, stuck where he was let go: woken");
    } else if was && !l.falls && l.wakes > 0 {
        tracing::info!(why = l.why, wakes = l.wakes, after_ms = now - l.since, "mod menu: GOKU, free again");
    }
    if l.done(now) {
        k.let_go = None;
    }
}

fn set_down_at(z: f32, floor: Option<f32>, stand: f32) -> f32 {
    match floor {
        // 2 cm over it: the title sets his feet down itself.
        Some(g) if (-0.7..3.0).contains(&(z - g - stand)) => g + stand + 0.02,
        _ => z,
    }
}

/// On foot, held in a fight at `at`: where he is `dt` later, moving by `velocity` (level), his feet on the ground that
/// `floor` finds under a place. `free`: whether nothing stands in his way there.
pub(super) fn walk(at: [f32; 3], velocity: [f32; 3], dt: f32, stand: f32, floor: impl Fn([f32; 3]) -> Option<f32>, free: impl Fn([f32; 3], [f32; 3]) -> bool) -> [f32; 3] {
    let mut now = at;
    let over = |p: [f32; 3]| floor(p).map(|g| p[2] - g - stand);
    let hangs = over(at);
    let step = [velocity[0] * dt, velocity[1] * dt];
    let far = step[0].hypot(step[1]);
    if far > 1e-4 {
        let to = [at[0] + step[0], at[1] + step[1], at[2]];
        // As high as a step or a steep slope over this stretch, no more: past it, a wall; a drop, only if he is in the air.
        let up = (1.2 * far).max(0.45);
        let level = over(to);
        let ok = match (level, hangs) {
            (Some(l), Some(h)) => -l <= up && (l <= DROP || h > 1.0),
            (Some(l), None) => -l <= up,
            // No ground known there: only where none was known here.
            (None, h) => h.is_none(),
        };
        if ok && free(at, to) {
            now = to;
        }
    }
    match over(now) {
        Some(h) if h < 0.0 && h > -1.2 => now[2] -= h,
        Some(h) if h > 0.0 => now[2] -= h.min(FALLS * dt + far * 1.2),
        _ => {}
    }
    now
}

/// From this pace on (m/s), what he runs into he goes over: a car, a low wall, a bench. A step of his combos never does.
const RUNS: f32 = 8.0;
/// The highest he goes over, its top above his feet, and how fast he rises to it (m/s).
const OVER: f32 = 2.4;
const RISES: f32 = 16.0;

/// [`walk`] of who runs at someone: what stands in his way and is no higher than [`OVER`], he goes over, and comes down
/// after it. Stopped by it, a Rasengan ended against a car, before nobody (the player's session of 17/12: five of fifteen).
/// `solid`: as `free`, the characters left out: nobody is jumped over. `who`: 0 him, 1 the other, for the log.
#[allow(clippy::too_many_arguments)]
pub(super) fn goes(at: [f32; 3], velocity: [f32; 3], dt: f32, stand: f32, floor: impl Fn([f32; 3]) -> Option<f32>, free: impl Fn([f32; 3], [f32; 3]) -> bool, solid: impl Fn([f32; 3], [f32; 3]) -> bool, who: usize) -> [f32; 3] {
    let to = walk(at, velocity, dt, stand, &floor, &free);
    let pace = velocity[0].hypot(velocity[1]);
    if pace < RUNS || (to[0] - at[0]).hypot(to[1] - at[1]) > 0.3 * pace * dt {
        return to;
    }
    let way = [velocity[0] / pace, velocity[1] / pace];
    let ahead = |far: f32, up: f32| [at[0] + way[0] * far, at[1] + way[1] * far, at[2] + up];
    let far = (pace * dt).max(0.7);
    let feet = at[2] - stand;
    // Somebody in his way, or a drop: nothing to go over.
    let level = floor(ahead(far, 0.0)).map(|g| g - feet);
    if level.is_some_and(|l| l < 0.45) && solid(at, ahead(far, 0.0)) || level.is_some_and(|l| l < -DROP) {
        return to;
    }
    // The first height from which he passes: nothing before him there, and what is under it known.
    let top = [0.5, 0.9, 1.3, 1.7, 2.1, OVER].into_iter().find_map(|up| {
        let there = ahead(far, up);
        let top = floor(there)? - feet;
        (top <= up + 0.1 && solid(ahead(0.0, up), there)).then_some((up, top))
    });
    meets(at, velocity, top, who);
    match top {
        Some((up, _)) => [at[0], at[1], at[2] + (RISES * dt).min(up + 0.1)],
        None => to,
    }
}

/// What stops who runs, for the log: where, and how high it is when he goes over it. Once for each.
fn meets(at: [f32; 3], velocity: [f32; 3], top: Option<(f32, f32)>, who: usize) {
    static LAST: std::sync::Mutex<[[f32; 3]; 2]> = std::sync::Mutex::new([[f32::MAX; 3]; 2]);
    let last = &mut LAST.lock().unwrap_or_else(|e| e.into_inner())[who.min(1)];
    if (at[0] - last[0]).hypot(at[1] - last[1]) < 0.6 {
        return;
    }
    *last = at;
    match top {
        Some((rises, top)) => tracing::info!(who, ?at, pace = len3(velocity).round(), rises, top, "mod menu: MEASURE, run into something: gone over"),
        None => tracing::info!(who, ?at, pace = len3(velocity).round(), "mod menu: MEASURE, run into something too high: stopped"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn let_go_he_stands_on_the_ground_however_often() {
        // The title's own sum: what is asked plus ADDED; he then stands at `stand`.
        let (ground, stand) = (4.2, 1.0);
        let mut z = ground + stand;
        for _ in 0..500 {
            z = set_down_at(z, Some(ground), stand);
            assert!((z - ground - stand).abs() < 0.03, "{z}");
        }
        assert_eq!(set_down_at(9.0, Some(4.2), 1.0), 9.0, "in the air he falls by himself");
        assert_eq!(set_down_at(9.0, None, 1.0), 9.0);
    }

    /// The player's session of 12/12, 18:13: 80 s at one place to the millimetre, the stick pushed. Asleep he is woken
    /// within a third of a second, again until he is; awake, nothing is ever done to him, walking, standing or at a wall.
    #[test]
    fn asleep_where_he_was_let_go_he_is_woken_and_never_once_awake() {
        for wants in [false, true] {
            let mut l = LetGo::new("test", true, 0);
            let wakes: Vec<u64> = (0..200u64).map(|i| i * 16).filter(|&now| l.stuck([1.0, 2.0, 3.02], wants, now)).collect();
            assert!(wakes[0] < 300 && wakes.len() >= 4, "{wants}: {wakes:?}");
            assert!(wakes.windows(2).all(|w| w[1] - w[0] >= WAKE_EVERY_MS));
        }
        // Comes down its two centimetres in three passes, then stands.
        let mut l = LetGo::new("test", true, 0);
        assert!((0..1_000u64).all(|i| !l.stuck([1.0, 2.0, 3.02 - 0.007 * i.min(3) as f32], false, i * 16)));
        // Walks; pushes on at a wall, trembling by a few millimetres as the title's walk does.
        let mut l = LetGo::new("test", true, 0);
        for i in 0..1_000u64 {
            let x = (i as f32 * 0.05).min(20.0) + if i % 2 == 0 { 0.003 } else { 0.0 };
            assert!(!l.stuck([x, 2.0, 3.02 - 0.007 * i.min(3) as f32], true, i * 16), "{i}");
        }
        // Fallen to the ground, then deaf to the stick.
        let mut l = LetGo::new("test", true, 0);
        let z = |i: u64| 3.02 - 0.007 * i.min(3) as f32;
        assert!((0..200u64).any(|i| l.stuck([1.0, 2.0, z(i)], i > 60, i * 16)));
        // Let go as another character is picked 2.5 s later, where he walked meanwhile: nothing to wake (13/12, 21:44).
        let mut l = LetGo::new("test", true, 0);
        assert!((0..100u64).all(|i| !l.stuck([5.0, 2.0, 3.0], false, 2_500 + i * 16)));
        // In the air or over water, no ground to come down on: only if he does not answer.
        let mut l = LetGo::new("test", false, 0);
        assert!((0..500u64).all(|i| !l.stuck([1.0, 2.0, 9.0], false, i * 16)));
        assert!(l.done(6_000));
    }

    /// Fifty chains of six runs with the stops between, on one ground: never further from it than it bends.
    fn fifty_chains(floor: impl Fn([f32; 3]) -> Option<f32> + Copy, way: f32) -> [f32; 3] {
        let start = floor([0.0; 3]).unwrap();
        let mut at = [0.0, 0.0, start + 1.0];
        for chain in 0..50 {
            for pass in 0..180 {
                let runs = pass % 30 < 12;
                let a = way + chain as f32 * std::f32::consts::PI;
                let v = if runs { [25.0 * a.cos(), 25.0 * a.sin(), 6.0] } else { [0.0; 3] };
                at = walk(at, v, 0.017, 1.0, floor, |_, _| true);
                let g = floor(at).unwrap();
                assert!((at[2] - g - 1.0).abs() < 0.02, "chain {chain}: {} over its ground", at[2] - g);
            }
            at[2] = set_down_at(at[2], floor(at), 1.0);
        }
        at
    }

    #[test]
    fn fifty_chains_leave_him_on_flat_ground_and_on_a_slope() {
        let end = fifty_chains(|_| Some(3.0), 0.3);
        assert!((end[2] - 4.0).abs() < 0.03);
        // 30 degrees up and down, then sideways, then the two.
        for way in [0.0, 1.57, 0.8] {
            fifty_chains(|p| Some(10.0 + 0.577 * p[0]), way);
        }
        fifty_chains(|p| Some(0.4 * (p[0] * 0.3).sin()), 0.0);
    }

    #[test]
    fn a_wall_and_a_hole_stop_him_a_step_does_not() {
        let go = |floor: &dyn Fn([f32; 3]) -> Option<f32>, free: bool| {
            let mut at = [0.0, 0.0, 1.0];
            for _ in 0..60 {
                at = walk(at, [10.0, 0.0, 0.0], 0.017, 1.0, floor, |_, _| free);
            }
            at
        };
        let wall = go(&|p| Some(if p[0] > 3.0 { 2.0 } else { 0.0 }), true);
        assert!(wall[0] <= 3.0 && wall[2] == 1.0, "{wall:?}");
        let hole = go(&|p| Some(if p[0] > 3.0 { -4.0 } else { 0.0 }), true);
        assert!(hole[0] <= 3.0 && hole[2] == 1.0, "{hole:?}");
        let step = go(&|p| Some(if p[0] > 3.0 { 0.2 } else { 0.0 }), true);
        assert!(step[0] > 9.0 && (step[2] - 1.2).abs() < 1e-3, "{step:?}");
        assert_eq!(go(&|_| Some(0.0), false), [0.0, 0.0, 1.0], "something in his way");
    }

    /// What he runs into: over a car and down again behind it; a wall stops him; a combo's step never takes him up.
    #[test]
    fn running_he_goes_over_a_car_never_over_a_wall() {
        // `tall` metres high from x = 3 to x = 5.
        let run = |tall: f32, pace: f32, n: usize| {
            let floor = move |p: [f32; 3]| Some(if (3.0..5.0).contains(&p[0]) && p[2] > tall - 0.1 { tall } else { 0.0 });
            let clear = move |a: [f32; 3], b: [f32; 3]| !(b[0] + 0.4 > 3.0 && a[0] < 5.0 && a[2] < tall);
            let (mut at, mut high) = ([0.0, 0.0, 1.0], 0.0f32);
            for _ in 0..n {
                at = goes(at, [pace, 0.0, 0.0], 1.0 / 30.0, 1.0, floor, clear, clear, 0);
                high = high.max(at[2]);
            }
            (at, high)
        };
        let (at, high) = run(1.5, 45.0, 12);
        assert!(at[0] > 8.0 && (2.4..=3.6).contains(&high), "{at:?} {high}");
        let (at, _) = run(1.5, 45.0, 40);
        assert!((at[2] - 1.0).abs() < 0.05, "down again: {at:?}");
        let (at, high) = run(4.0, 45.0, 40);
        assert!(at[0] < 3.0 && high < 1.2, "{at:?} {high}");
        let (at, high) = run(1.5, 6.0, 60);
        assert!(at[0] < 3.0 && high < 1.2, "{at:?} {high}");
        // Somebody before him (a body, nothing solid), the edge of a roof, a wall whose top the title does not find.
        let one = |floor: &dyn Fn([f32; 3]) -> Option<f32>, free: bool, solid: bool| goes([0.0, 0.0, 1.0], [45.0, 0.0, 0.0], 1.0 / 30.0, 1.0, floor, |_, _| free, |_, _| solid, 0);
        assert_eq!(one(&|_| Some(0.0), false, true), [0.0, 0.0, 1.0]);
        assert_eq!(one(&|p| Some(if p[0] > 0.5 { -9.0 } else { 0.0 }), true, true), [0.0, 0.0, 1.0]);
        assert_eq!(one(&|p| (p[0] < 0.5).then_some(0.0), true, true), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn taken_in_the_air_he_comes_down_and_stays() {
        let mut at = [0.0, 0.0, 4.0];
        let mut last = at[2];
        for _ in 0..120 {
            at = walk(at, [0.0; 3], 0.017, 1.0, |_| Some(0.0), |_, _| true);
            assert!(at[2] <= last);
            last = at[2];
        }
        assert!((at[2] - 1.0).abs() < 1e-4);
    }
}
