//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/JOJO_IMPLEMENTATION.md): time stopped, for what the title moves. The people and
//! the vehicles round the one who stops it are held where they are, by the locks of `modgame_goku_lock.rs` alone, and given
//! back with the pace they had; the gestures of every character but the player are held too (`modgame_goku_still.rs`). The
//! fighters of the runtime, their shots and what they are owed are its own (`VS_COMMAND_STOP`). The title's clock, its camera
//! and its world's time are never touched.
//!
//! 15/12/2026 (the player: "les policiers continuent toujours de tirer, faut que tout s'arrete, voitures, dialogues"): held
//! where he stood with his gestures held, a man who fights still had his task, and his task still fired. So those who fight
//! are given another for as long as it lasts, one that does nothing, and hear nothing that would give them theirs again; no
//! one speaks; the sirens are out; and the title's own sound is silent (`sound::world_quiet`). All of it is given back.
use super::*;
use larp_modmenu::scene::{ORB_STOP, STOP_REACH};

type Handle = (u64, u64);

/// How far it reaches (metres), how many are held at most and how many more in one pass, how often those who come near are
/// looked for (ms). Those the title has are a few hundred at most: 64 within 90 m left the farther ones moving and firing.
const FAR: f32 = 400.0;
const MOST: usize = 512;
const AT_ONCE: usize = 96;
const LOOKS_MS: u64 = 250;
/// The vehicles nobody is in are only held if they move (metres a second): so near, so many looked at.
const ROLLS: f32 = 0.5;
const ROLLS_FAR: f32 = 90.0;
/// The runtime says when it is over; not heard of any more for so long past its time, it is over all the same (ms).
const LATE_MS: u64 = 700;
/// Whoever fought the player fights him again when it goes on, for so long before he is the title's to lead again (ms).
const AGAIN_MS: u64 = 10_000;

struct Held {
    h: Handle,
    kind: Kind,
    /// Held where it is (one sitting in a vehicle is by the vehicle).
    frozen: bool,
    pace: [f32; 3],
    /// He was fighting, and has nothing to do now; it was the player he fought.
    idle: bool,
    foe: bool,
    /// Its siren was on.
    siren: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Man,
    Vehicle,
    /// He is the player's guard, whom our own orders lead: held and silent, no more.
    Guard,
}

struct Stop {
    /// 0: the player stopped it; 1: the one he fights.
    by: usize,
    /// Where he stood.
    from: [f32; 3],
    began: u64,
    until: u64,
    /// A scene's own: nobody says when it is over, it knows.
    scene: bool,
    /// Everyone's gestures are held by the title's own clock of them: nobody needs to be made to drop his.
    still: bool,
    looked: u64,
    /// What was heard of its end: his words, then the sound.
    heard: u8,
    held: Vec<Held>,
    /// Shots seen from those it holds.
    fired: u32,
}

static STOP: std::sync::Mutex<Option<Stop>> = std::sync::Mutex::new(None);
/// When it last went on, and from where.
static OVER: std::sync::Mutex<Option<(u64, [f32; 3])>> = std::sync::Mutex::new(None);

fn stop_now() -> std::sync::MutexGuard<'static, Option<Stop>> {
    STOP.lock().unwrap_or_else(|e| e.into_inner())
}

/// Time stands still for all but `by`, for so many seconds. `scene`: a technique's scene asks for it, not the runtime.
pub(super) fn begins(by: usize, from: [f32; 3], seconds: f32, scene: bool, now: u64) {
    let was = ends(now);
    let long = (seconds.clamp(0.0, 30.0) * 1_000.0) as u64;
    *stop_now() = Some(Stop { by, from, began: now, until: now + long, scene, still: false, looked: 0, heard: if scene { 2 } else { 0 }, held: Vec::new(), fired: 0 });
    sound::world_quiet(long + LATE_MS);
    tracing::info!(by, seconds, scene, was, "mod menu: time stops");
}

/// How long before it goes on he says so, and how long before that its sound begins: it rises to what it is at its end (ms).
const SAYS_MS: u64 = 1_750;
const SOUNDS_MS: u64 = 300;

/// What is to be heard now of a stop about to end, each once: who stopped it, the moment's name.
pub(super) fn soon(now: u64) -> Option<(usize, &'static str)> {
    let mut slot = stop_now();
    let s = slot.as_mut()?;
    let left = s.until.saturating_sub(now);
    let (what, role) = match s.heard {
        0 if left <= SAYS_MS && left > SOUNDS_MS => (1, "resume"),
        0 | 1 if left <= SOUNDS_MS => (2, "time_goes_on"),
        _ => return None,
    };
    s.heard = what;
    Some((s.by, role))
}

/// Whether the sound of its end has been heard.
pub(super) fn said() -> bool {
    stop_now().as_ref().is_some_and(|s| s.heard == 2)
}

/// Whom it holds of the two: the one who did not stop it.
pub(super) fn holds() -> Option<usize> {
    stop_now().as_ref().map(|s| 1 - s.by.min(1))
}

/// One of a scene of `by`'s is over with the scene, however that ended.
pub(super) fn scene_over(by: usize, now: u64) {
    if stop_now().as_ref().is_some_and(|s| s.scene && s.by == by) {
        ends(now);
    }
}

/// What is seen of it `age` seconds after it began, `left` before its end: how big the bubble is (metres), how far what it has
/// reached goes, how far the colours are turned round (metres too), how far they are drained, how much the picture swells. The
/// source's (its scenes of it, 30 pictures a second): the picture's colours turned round within six pictures and back by
/// forty-eight (OURS: they go out and come back with the bubble; faded all over, the picture was grey and flat half way), its middle swollen then sunk for forty, the bubble at its widest at seventeen and gone by thirty-three, and the
/// cold tint as long as it stands still.
fn seen(age: f32, left: f32) -> [f32; 5] {
    let ease = |k: f32| {
        let k = k.clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    };
    // About him first, then out past everything and back into him, slower as it closes: so near, the source's own camera is in
    // it at once and saw no more than its rim go by.
    let ball = match age {
        a if a < 0.2 => 1.9 * ease(a / 0.2),
        a if a < 0.6 => 1.9 + (BUBBLE - 1.9) * ((a - 0.2) / 0.4).powi(2),
        a => BUBBLE * (1.0 - ((a - 0.6) / 0.5).min(1.0)).powf(2.2),
    };
    // It goes everywhere with the bubble and past it.
    let front = 0.5 + 220.0 * (age / 0.75).clamp(0.0, 1.0).powi(2) + ball;
    // The colours turn round as far as it has gone, then no farther than the bubble as that comes back.
    let turned = if age < 0.6 { front } else { ball + (front - ball) * (1.0 - (age - 0.6) / 0.2).max(0.0).powi(2) };
    // As it is about to go on, they turn round again: the source's end of it.
    let turned = turned.max(220.0 * (1.0 - left / 0.3).clamp(0.0, 1.0).powi(2));
    let swell = [(0.0, 0.0), (0.13, 0.22), (0.45, 0.10), (0.65, -0.12), (1.0, -0.08), (1.35, 0.0)];
    let swell = swell.windows(2).find(|w| (w[0].0..w[1].0).contains(&age)).map_or(0.0, |w| w[0].1 + (w[1].1 - w[0].1) * (age - w[0].0) / (w[1].0 - w[0].0));
    [if ball > 0.1 { ball } else { 0.0 }, front, turned, ease(age / 0.3), swell]
}

/// The bubble's size (the source's: 1.8 m of a ring, sixteen times as wide at its widest), and how long it takes to be back (s).
const BUBBLE: f32 = 29.0;
const BACK: f32 = 0.45;

/// And once it goes on, `age` seconds after: all of it back to him.
fn seen_back(age: f32) -> [f32; 5] {
    let k = (age / BACK).clamp(0.0, 1.0);
    let front = 90.0 * (1.0 - k) * (1.0 - k);
    [front.min(BUBBLE), front, front, 1.0, 0.12 * (1.0 - k) * k * 4.0]
}

/// What the world is seen through as long as it stands still and as it goes on again ([`ORB_STOP`]): one shape, the last of the
/// list, drawn before all the others whatever their number (before, it was three thin rings at the end of a list cut at 192:
/// in a busy fight they were not drawn at all; the player, 15/12).
pub(super) fn shapes(now: u64, out: &mut Vec<[f32; ORB_FLOATS]>) {
    let (at, age, [ball, front, turned, still, swell]) = {
        let slot = stop_now();
        match (slot.as_ref(), *OVER.lock().unwrap_or_else(|e| e.into_inner())) {
            (Some(s), _) => {
                let age = now.saturating_sub(s.began) as f32 / 1000.0;
                (s.from, age, seen(age, s.until.saturating_sub(now) as f32 / 1000.0))
            }
            (None, Some((t, from))) => {
                let age = now.saturating_sub(t) as f32 / 1000.0;
                if age >= BACK {
                    return;
                }
                (from, age, seen_back(age))
            }
            _ => return,
        }
    };
    out.push([at[0], at[1], at[2] + 0.2, STOP_REACH, ball, front, turned, still, ORB_STOP, age, 1.0, swell, 0.0, 0.0, 0.0, 0.0]);
}

fn pace_of(h: Handle) -> [f32; 3] {
    native(N_GET_VELOCITY, &[h.0, h.1, 0]).map_or([0.0; 3], |r| [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]).map(|v| if v.is_finite() { v } else { 0.0 })
}

fn yes(n: usize, args: &[u64]) -> bool {
    native(n, args).is_some_and(|r| r[0] & 0xFF != 0)
}

/// He says nothing more, or may again.
fn speaks(h: Handle, on: bool) {
    native(N_SPEAKS_NOT, &[h.0, h.1, u64::from(!on)]);
    native(N_PAIN_NOT, &[h.0, h.1, u64::from(!on)]);
    if !on {
        native(N_SPEECH_OFF, &[h.0, h.1, 0]);
        native(N_AMBIENT_SPEECH_OFF, &[h.0, h.1, 0]);
    }
}

/// He does nothing for `ms`, whatever he was doing, and is told of nothing.
fn idles(h: Handle, ms: u64) {
    native(N_BLOCK_EVENTS, &[h.0, h.1, 1]);
    native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
    native(N_TASK_PAUSE, &[h.0, h.1, ms]);
}

/// Each pass while it lasts: all that the title moves is held, `c` (the player) never by this.
pub(super) fn step(c: Handle, at: [f32; 3], now: u64) {
    let mut slot = stop_now();
    let Some(s) = slot.as_mut() else { return };
    if now > s.until + if s.scene { 0 } else { LATE_MS } {
        let scene = s.scene;
        drop(slot);
        ends(now);
        if !scene {
            tracing::warn!("mod menu: time goes on, nobody said so");
        }
        return;
    }
    if now < s.looked + LOOKS_MS {
        return;
    }
    let first = s.looked == 0;
    s.looked = now;
    s.still = still::holds(&[c]);
    let left = s.until.saturating_sub(now) + 2 * LATE_MS;
    // One it holds who fires all the same, or has begun to fight: he too has nothing more to do.
    for x in s.held.iter_mut().filter(|x| x.kind == Kind::Man) {
        let fires = yes(N_IS_SHOOTING, &[x.h.0, x.h.1]);
        s.fired += u32::from(fires);
        if fires || (!x.idle && yes(N_IN_COMBAT, &[x.h.0, x.h.1, 0, 0])) {
            x.foe |= yes(N_IN_COMBAT, &[x.h.0, x.h.1, c.0, c.1]);
            x.idle = true;
            idles(x.h, left);
        }
    }
    let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mine = native(N_VEHICLE_OF, &[c.0, c.1, 0]).map(|r| (r[0], r[1])).filter(|v| v.0 | v.1 != 0);
    let known: std::collections::HashSet<Handle> = s.held.iter().map(|x| x.h).collect();
    let mut new: Vec<(Handle, f32, Option<Handle>)> = Vec::new();
    for h in character_pool() {
        if h == c || h == rival::HANDLE || known.contains(&h) {
            continue;
        }
        let Some(far) = position_of(h.0, h.1).map(|p| len3(sub3(p, at))).filter(|f| *f <= FAR) else { continue };
        new.push((h, far, native(N_VEHICLE_OF, &[h.0, h.1, 0]).map(|r| (r[0], r[1])).filter(|v| v.0 | v.1 != 0)));
    }
    // The nearest first; those left over, at the next pass.
    new.sort_by(|a, b| a.1.total_cmp(&b.1));
    let room = MOST.saturating_sub(s.held.len()).min(AT_ONCE);
    if new.len() > room {
        s.looked = now - LOOKS_MS;
    }
    let mut vehicles: Vec<Handle> = Vec::new();
    for (h, _, inside) in new.into_iter().take(room) {
        // The dead who lie there are left to lie.
        let pace = pace_of(h);
        if inside.is_none() && yes(N_DEAD, &[h.0, h.1]) && len3(pace) < ROLLS {
            continue;
        }
        let kind = if guards.contains(&h) { Kind::Guard } else { Kind::Man };
        let idle = kind == Kind::Man && (yes(N_IN_COMBAT, &[h.0, h.1, 0, 0]) || yes(N_IS_SHOOTING, &[h.0, h.1]));
        let foe = idle && yes(N_IN_COMBAT, &[h.0, h.1, c.0, c.1]);
        speaks(h, false);
        if idle {
            idles(h, left);
        } else if !s.still && inside.is_none() {
            native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
        }
        if inside.is_none() {
            lock::frozen(h, true);
        }
        s.held.push(Held { h, kind, frozen: inside.is_none(), pace, idle, foe, siren: false });
        if let Some(v) = inside.filter(|v| Some(*v) != mine && !known.contains(v) && !vehicles.contains(v)) {
            vehicles.push(v);
        }
    }
    if first {
        // Those nobody is in, if they roll or fly.
        let rolls = gojo_reach_targets(c.0, c.1, at, ROLLS_FAR, 96).into_iter().filter(|t| t.2 && !vehicles.contains(&t.0)).map(|t| t.0);
        vehicles.extend(rolls.filter(|h| len3(pace_of(*h)) > ROLLS).collect::<Vec<_>>());
    }
    for h in vehicles {
        let (pace, siren) = (pace_of(h), yes(N_SIREN_ON, &[h.0, h.1]));
        if siren {
            native(N_SIREN, &[h.0, h.1, 0]);
        }
        native(N_HORN_OFF, &[h.0, h.1]);
        lock::frozen(h, true);
        s.held.push(Held { h, kind: Kind::Vehicle, frozen: true, pace, idle: false, foe: false, siren });
    }
}

/// It goes on: everyone his own again, a vehicle with the pace it had. How many were held.
pub(super) fn ends(now: u64) -> usize {
    still::lets_go();
    let Some(s) = stop_now().take() else { return 0 };
    sound::world_quiet(0);
    *OVER.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, s.from));
    let me = native(N_PLAYER_PED, &[0]).map(|r| (r[0], r[1])).filter(|c| c.0 | c.1 != 0);
    for x in &s.held {
        if x.frozen {
            lock::frozen(x.h, false);
        }
        match x.kind {
            Kind::Vehicle => {
                if x.siren {
                    native(N_SIREN, &[x.h.0, x.h.1, 1]);
                }
            }
            Kind::Man | Kind::Guard => speaks(x.h, true),
        }
        if x.idle {
            native(N_BLOCK_EVENTS, &[x.h.0, x.h.1, 0]);
            native(N_CLEAR_TASKS, &[x.h.0, x.h.1, 1]);
            if let Some(c) = me.filter(|_| x.foe) {
                native(N_COMBAT_PED, &[x.h.0, x.h.1, c.0, c.1, 0, 16, AGAIN_MS, 0]);
            }
        }
        // (One who falls or flies goes on with it, as a vehicle does.)
        let loose = || yes(N_IS_RAGDOLL, &[x.h.0, x.h.1]) || yes(N_DEAD, &[x.h.0, x.h.1]);
        if x.frozen && len3(x.pace) > ROLLS && (x.kind == Kind::Vehicle || loose()) {
            native(N_ACTIVATE_PHYSICS, &[x.h.0, x.h.1]);
            native(N_SET_VELOCITY, &[x.h.0, x.h.1, pack(x.pace[0], x.pace[1]), u64::from(x.pace[2].to_bits())]);
        }
    }
    let of = |f: fn(&Held) -> bool| s.held.iter().filter(|x| f(x)).count();
    tracing::info!(
        held = s.held.len(),
        vehicles = of(|x| x.kind == Kind::Vehicle),
        fighting = of(|x| x.idle),
        his = of(|x| x.foe),
        sirens = of(|x| x.siren),
        fired = s.fired,
        still = s.still,
        silenced = sound::silenced(),
        lasted = now.saturating_sub(s.began),
        "mod menu: time goes on"
    );
    s.held.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_look_begins_and_ends_with_nothing_seen_and_never_jumps() {
        // A stop of nine seconds, sixty pictures a second, and what comes after it.
        let at = |k: i32| {
            let t = k as f32 / 60.0;
            if t < 9.0 { seen(t, 9.0 - t) } else { seen_back(t - 9.0) }
        };
        let first = at(0);
        assert!(first[0] == 0.0 && first[2] < 1.0 && first[3] == 0.0 && first[4] == 0.0, "{first:?}");
        for k in 1..(9.4 * 60.0) as i32 {
            let (a, b) = (at(k - 1), at(k));
            assert!(b.iter().all(|v| v.is_finite()) && b[0] >= 0.0 && b[2] >= 0.0 && (0.0..=1.0).contains(&b[3]), "{k} {b:?}");
            // (As it goes on the bubble is there at once, with its sound.)
            let new = k == 9 * 60;
            assert!((b[3] - a[3]).abs() < 0.2 && (b[4] - a[4]).abs() < 0.04 && (new || (b[0] - a[0]).abs() < 4.0), "{k} {a:?} {b:?}");
        }
        // All of it seen: the bubble at its widest with the colours turned round, then the tint alone, everywhere.
        let wide = seen(0.5, 8.5);
        assert!(wide[0] > 15.0 && wide[2] > wide[0], "{wide:?}");
        let later = seen(4.0, 5.0);
        assert!(later[0] == 0.0 && later[2] == 0.0 && later[3] == 1.0 && later[1] > 200.0, "{later:?}");
        let over = seen_back(BACK);
        assert!(over[..3] == [0.0; 3], "{over:?}");
    }
}
