//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/JOJO_IMPLEMENTATION.md): time stopped, for what the title moves: the people and
//! the vehicles round the one who stops it are held where they are, by the locks of `modgame_goku_lock.rs` alone, and given
//! back with the pace they had. The fighters of the runtime, their shots and what they are owed are its own
//! (`VS_COMMAND_STOP`). The title's clock, its camera and its world's time are never touched.
use super::*;
use larp_modmenu::scene::{ORB_FLASH, ORB_RING};

type Handle = (u64, u64);

/// How far it reaches (metres), how many are held at most, how often those who come near are looked for (ms).
const FAR: f32 = 55.0;
const MOST: usize = 40;
const LOOKS_MS: u64 = 250;
/// The runtime says when it is over; not heard of any more for so long past its time, it is over all the same (ms).
const LATE_MS: u64 = 700;

struct Held {
    h: Handle,
    vehicle: bool,
    pace: [f32; 3],
}

struct Stop {
    /// 0: the player stopped it; 1: the one he fights.
    by: usize,
    /// Where he stood.
    from: [f32; 3],
    began: u64,
    until: u64,
    looked: u64,
    held: Vec<Held>,
}

static STOP: std::sync::Mutex<Option<Stop>> = std::sync::Mutex::new(None);
/// When it last went on, and from where.
static OVER: std::sync::Mutex<Option<(u64, [f32; 3])>> = std::sync::Mutex::new(None);

/// Who stopped it, how long ago and how long is left (ms).
pub(super) fn on(now: u64) -> Option<(usize, u64, u64)> {
    STOP.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| (s.by, now.saturating_sub(s.began), s.until.saturating_sub(now)))
}

/// Time stands still for all but `by`, for so many seconds.
pub(super) fn begins(by: usize, from: [f32; 3], seconds: f32, now: u64) {
    let was = ends(now);
    *STOP.lock().unwrap_or_else(|e| e.into_inner()) = Some(Stop { by, from, began: now, until: now + (seconds.clamp(0.0, 30.0) * 1_000.0) as u64, looked: 0, held: Vec::new() });
    tracing::info!(by, seconds, was, "mod menu: time stops");
}

/// What is seen of it from `eye`: a flash, waves that leave him all round, and the colours of the world drained towards a cold
/// violet as long as it stands still; as it goes on, the waves come back to him and the flash again. OURS: the source turns the
/// picture's colours round, which what we draw in the title's scene cannot (it adds light and takes some away).
pub(super) fn shapes(eye: [f32; 3], now: u64, out: &mut Vec<[f32; ORB_FLOATS]>) {
    const WAVES: [(f32, [f32; 3]); 3] = [(0.0, [0.0, 0.0, 1.0]), (0.08, [0.9, 0.0, 0.45]), (0.16, [-0.35, 0.85, 0.4])];
    let mut wash = |colour: [f32; 3], strength: f32| {
        if strength > 0.01 {
            out.push([eye[0], eye[1], eye[2], 0.6, colour[0], colour[1], colour[2], strength, ORB_FLASH, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        }
    };
    let on = on(now);
    let over = *OVER.lock().unwrap_or_else(|e| e.into_inner());
    let (at, age, back) = match (on, over) {
        (Some((_, age, left)), _) => {
            let age = age as f32 / 1000.0;
            wash([0.45, 0.36, 0.6], 0.5 * (1.0 - age / 0.28).clamp(0.0, 1.0));
            wash([0.006, 0.002, 0.016], 0.6 * (age / 0.35).min(1.0) * (left as f32 / 250.0).clamp(0.0, 1.0));
            (STOP.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(eye, |s| s.from), age, false)
        }
        (None, Some((t, from))) => {
            let age = now.saturating_sub(t) as f32 / 1000.0;
            wash([0.5, 0.45, 0.6], 0.4 * (1.0 - age / 0.22).clamp(0.0, 1.0));
            (from, age, true)
        }
        _ => return,
    };
    for (late, axis) in WAVES {
        let k = (age - late) / 0.7;
        if (0.0..1.0).contains(&k) {
            let k = if back { 1.0 - k } else { k };
            out.push([at[0], at[1], at[2] + 0.2, 0.8 + 26.0 * k * k, 0.62, 0.4, 1.0, 1.6 * (1.0 - k * k), ORB_RING, age, 0.06, 0.0, axis[0], axis[1], axis[2], 0.0]);
        }
    }
}

/// Each pass while it lasts: those who are near are held, `c` (the player) never by this.
pub(super) fn step(c: Handle, at: [f32; 3], now: u64) {
    let mut slot = STOP.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = slot.as_mut() else { return };
    if now > s.until + LATE_MS {
        drop(slot);
        ends(now);
        tracing::warn!("mod menu: time goes on, nobody said so");
        return;
    }
    if now < s.looked + LOOKS_MS {
        return;
    }
    s.looked = now;
    for (h, _, vehicle) in gojo_targets(c.0, c.1, at, FAR, MOST) {
        if s.held.len() >= MOST {
            break;
        }
        if h == rival::HANDLE || s.held.iter().any(|x| x.h == h) {
            continue;
        }
        let pace = native(N_GET_VELOCITY, &[h.0, h.1, 0]).map_or([0.0; 3], |r| [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]);
        if !vehicle {
            native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
        }
        lock::frozen(h, true);
        s.held.push(Held { h, vehicle, pace });
    }
}

/// It goes on: everyone his own again, a vehicle with the pace it had. How many were held.
pub(super) fn ends(now: u64) -> usize {
    let Some(s) = STOP.lock().unwrap_or_else(|e| e.into_inner()).take() else { return 0 };
    *OVER.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, s.from));
    for x in &s.held {
        lock::frozen(x.h, false);
        if x.vehicle && x.pace.iter().all(|v| v.is_finite()) && len3(x.pace) > 0.5 {
            native(N_ACTIVATE_PHYSICS, &[x.h.0, x.h.1]);
            native(N_SET_VELOCITY, &[x.h.0, x.h.1, pack(x.pace[0], x.pace[1]), u64::from(x.pace[2].to_bits())]);
        }
    }
    tracing::info!(held = s.held.len(), lasted = now.saturating_sub(s.began), "mod menu: time goes on");
    s.held.len()
}
