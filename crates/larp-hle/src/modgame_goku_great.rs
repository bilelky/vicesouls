//! LOCAL (VICE SOULS, 13/12/2026): how an ultimate ends in the title's world. OURS, asked by the player ("augmente le rayon
//! d'explosion, le rayon de destruction"): the source has one opponent and an arena, its blasts are a few metres wide. What
//! is here goes out from where the technique ended, ring after ring, to the radius its form has (casts.toml, `might`):
//! whoever the front reaches is killed and thrown, the vehicles go with them, the ground burns behind it.
use super::*;
use larp_modmenu::scene::{ORB_FLASH, ORB_RING};

type Handle = (u64, u64);

/// How long the front takes to its radius (ms), in how many rings it goes off, how many bodies it takes at most.
const GOES_MS: u64 = 520;
const RINGS: u32 = 5;
const MOST: usize = 64;
/// The explosions of a ring: so many metres apart, so many at most; none this near the one who did it (metres).
const APART: f32 = 9.0;
const MOST_A_RING: usize = 8;
/// The title's explosions are asked of it one at a time, this far apart (ms): up to twelve in one frame, sixty in half a second,
/// and pieces of them stayed in the world for good (the player, 14/12, after ULTRA EGO's, the widest).
const EACH_MS: u64 = 20;
const SPARED: f32 = 8.0;
/// How long its light lasts (ms).
const SEEN_MS: u64 = 1_500;

struct Great {
    at: [f32; 3],
    radius: f32,
    colour: [f32; 3],
    began: u64,
    rings: u32,
    /// The explosions still to be asked for (where, how much each shakes the view), and when the last was.
    due: std::collections::VecDeque<([f32; 3], f32)>,
    asked: u64,
    /// Who is in its reach, the nearest first, and how far each is.
    left: std::collections::VecDeque<(Handle, [f32; 3], bool, f32)>,
}

static GREATS: std::sync::Mutex<Vec<Great>> = std::sync::Mutex::new(Vec::new());

/// How far the front is after `ms`, as a share of its radius: fast, then slower.
fn front(ms: u64) -> f32 {
    let k = (ms as f32 / GOES_MS as f32).clamp(0.0, 1.0);
    1.0 - (1.0 - k) * (1.0 - k)
}

/// The places of ring `n` (from 0, its middle) round `at`.
fn ring(n: u32, at: [f32; 3], radius: f32) -> Vec<[f32; 3]> {
    if n == 0 {
        return vec![at];
    }
    let r = radius * n as f32 / RINGS as f32 * 0.92;
    let many = ((std::f32::consts::TAU * r / APART).round() as usize).clamp(4, MOST_A_RING);
    (0..many)
        .map(|i| {
            let a = (i as f32 + 0.5 * (n % 2) as f32) * std::f32::consts::TAU / many as f32;
            [at[0] + a.cos() * r, at[1] + a.sin() * r, at[2]]
        })
        .collect()
}

/// An explosion of the title's, seen and heard, with no burnt patch of ours under it: a ring of them left a ring of dark, glowing
/// bits for two minutes.
fn bang(at: [f32; 3], shake: f32) {
    native(N_EXPLOSION, &[pack(at[0], at[1]), at[2].to_bits() as u64, EXPLOSION_GRENADE, 1.0f32.to_bits() as u64, 1, 0, shake.to_bits() as u64]);
}

/// How wide a patch lies on the ground round `at`, `wanted` at most: it is flat, on a slope its far side would hang in the air.
fn lies(at: [f32; 3], wanted: f32, ground: impl Fn(f32, f32) -> Option<f32>) -> f32 {
    let Some(mid) = ground(at[0], at[1]) else { return 0.0 };
    let level = |r: f32| (0..8).all(|i| {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        ground(at[0] + a.cos() * r, at[1] + a.sin() * r).is_some_and(|z| (z - mid).abs() < 0.5)
    });
    [1.0, 0.75, 0.5, 0.35].into_iter().map(|k| k * wanted).find(|r| level(*r)).unwrap_or(2.4)
}

/// The one burnt patch it leaves: already cold (no embers), fading from the start.
fn burnt(at: [f32; 3], wanted: f32, now: u64) {
    let wide = lies(at, wanted, |x, y| ground_below(x, y, at[2] + 6.0));
    if wide <= 0.0 {
        return;
    }
    gojo_scorch(at, wide);
    let mut all = GOJO_SCORCHES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = all.last_mut().filter(|s| len3(sub3([s.1[0], s.1[1], at[2]], at)) < 0.1) {
        s.0 = now.saturating_sub(SCORCH_MS - SCORCH_FADE_MS);
    }
}

/// How far `form`'s ultimate destroys, when it is a ball or a sequence (a beam says its own).
pub(super) fn of(form: usize) -> f32 {
    forms::form(form).and_then(|f| f.blast).unwrap_or(0.0)
}

/// It goes off at `at`, so far round, in the colour of `form`. Whether it does (no radius: nothing of this).
pub(super) fn goes_off(at: [f32; 3], radius: f32, form: usize, c: Handle, now: u64) -> bool {
    if radius <= 0.0 || !at.iter().all(|v| v.is_finite()) {
        return false;
    }
    let left: std::collections::VecDeque<_> = gojo_reach_targets(c.0, c.1, at, radius, MOST)
        .into_iter()
        .filter(|x| x.0 != rival::HANDLE)
        .map(|(h, p, vehicle)| (h, p, vehicle, len3(sub3(p, at))))
        .collect();
    tracing::info!(?at, radius, form, reached = left.len(), "mod menu: GOKU, his ultimate goes off");
    // What is seen at its middle: a heart of fire and stones, never as wide as the whole, whoever stands in it would see
    // nothing but white.
    let size = (radius / 18.0).min(1.7);
    cards::burst("blast4", Event::Start, at, [0.0, 1.0, 0.0], 1.4 * size, 0.9);
    fx::play("big_bang", fx_at(at, 0.1 * size, 0.06).strong(0.5), now);
    fx::play("KIKEYEXPLOSE1", fx_at(at, 1.3 * size, 0.35).strong(0.5), now);
    fx::play("goku_stone", fx_at(at, 1.6 * size, 0.5), now);
    fx::play("goku_crush", fx_at(at, 0.8 * size, 0.5).strong(0.35), now);
    burnt(at, (0.3 * radius).min(14.0), now);
    let mut all = GREATS.lock().unwrap_or_else(|e| e.into_inner());
    all.push(Great { at, radius, colour: ki_colour(form), began: now, rings: 0, due: Default::default(), asked: 0, left });
    if all.len() > 4 {
        all.remove(0);
    }
    true
}

/// Each pass: the rings due, those the front has reached.
pub(super) fn step(c: Handle, now: u64) {
    let mut all = std::mem::take(&mut *GREATS.lock().unwrap_or_else(|e| e.into_inner()));
    if all.is_empty() {
        return;
    }
    let me = position_of(c.0, c.1);
    for g in &mut all {
        let ms = now.saturating_sub(g.began);
        while g.rings <= RINGS && front(ms) >= g.rings as f32 / RINGS as f32 * 0.98 {
            for at in ring(g.rings, g.at, g.radius) {
                if me.is_some_and(|m| len3(sub3(m, at)) < SPARED) {
                    continue;
                }
                // On the ground where there is some near.
                let on = ground_below(at[0], at[1], at[2] + 12.0).filter(|z| (z - at[2]).abs() < 14.0).map_or(at, |z| [at[0], at[1], z + 0.4]);
                g.due.push_back((on, if g.rings == 0 { (g.radius / 20.0).min(2.5) } else { 0.3 }));
            }
            g.rings += 1;
        }
        if now.saturating_sub(g.asked) >= EACH_MS
            && let Some((at, shake)) = g.due.pop_front()
        {
            g.asked = now;
            bang(at, shake);
        }
        let reached = front(ms) * g.radius;
        while g.left.front().is_some_and(|x| x.3 <= reached) {
            let Some((h, p, vehicle, far)) = g.left.pop_front() else { break };
            let away = norm3(sub3(p, g.at));
            let away = if away.iter().all(|v| v.is_finite()) { away } else { [0.0, 0.0, 1.0] };
            // The nearer, the harder.
            let k = 1.0 - 0.5 * (far / g.radius).clamp(0.0, 1.0);
            if vehicle {
                gojo_throw(h.0, h.1, add3([0.0, 0.0, 14.0 * k], away, 30.0 * k));
            } else {
                gojo_kill_throw(h, c.0, c.1, Some(add3([0.0, 0.0, 11.0 * k], away, 24.0 * k)));
            }
        }
    }
    all.retain(|g| now.saturating_sub(g.began) < SEEN_MS);
    let mut kept = GREATS.lock().unwrap_or_else(|e| e.into_inner());
    all.append(&mut kept);
    *kept = all;
}

/// Its light: the ring over the ground that says how far it goes, the flash. No dome of ours: the file's own is shown as wide
/// as it asks, and a lit ball with the view inside it is a white picture.
pub(super) fn shapes(eye: [f32; 3], now: u64, out: &mut Vec<[f32; ORB_FLOATS]>) {
    for g in GREATS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        let ms = now.saturating_sub(g.began);
        let (age, k) = (ms as f32 / 1000.0, front(ms));
        let dies = (1.0 - ms.saturating_sub(GOES_MS) as f32 / (SEEN_MS - GOES_MS) as f32).clamp(0.0, 1.0);
        let [r, b, c] = g.colour;
        out.push([g.at[0], g.at[1], g.at[2] + 0.4, (0.1 + 1.05 * k) * g.radius, r, b, c, 1.4 * dies, ORB_RING, age, 0.05, 0.0, 0.0, 0.0, 1.0, 0.0]);
        let flash = (1.0 - age / 0.2).clamp(0.0, 1.0);
        if flash > 0.01 {
            out.push([eye[0], eye[1], eye[2], 0.6, r, b, c, 0.3 * flash, ORB_FLASH, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_goes_ring_after_ring_to_its_radius() {
        assert_eq!((front(0), front(GOES_MS), front(GOES_MS * 3)), (0.0, 1.0, 1.0));
        let far = |n: u32| ring(n, [10.0, 20.0, 5.0], 60.0).iter().map(|p| len3(sub3(*p, [10.0, 20.0, 5.0]))).fold(0.0, f32::max);
        assert_eq!(ring(0, [1.0, 2.0, 3.0], 60.0), vec![[1.0, 2.0, 3.0]]);
        assert!((1..=RINGS).all(|n| far(n) > far(n - 1) && far(n) < 60.0));
        assert!((1..=RINGS).all(|n| (4..=MOST_A_RING).contains(&ring(n, [0.0; 3], 18.0).len())));
        // Never more than this in all: the title makes each of them.
        assert!((0..=RINGS).map(|n| ring(n, [0.0; 3], 60.0).len()).sum::<usize>() <= 41);
        // All of them asked for before it is over.
        assert!(41 * EACH_MS + GOES_MS < SEEN_MS);
    }

    #[test]
    fn its_patch_lies_on_the_ground() {
        assert_eq!(lies([0.0; 3], 14.0, |_, _| Some(0.0)), 14.0);
        assert_eq!(lies([0.0; 3], 14.0, |x, _| Some(0.07 * x)), 0.5 * 14.0);
        assert_eq!(lies([0.0; 3], 14.0, |x, _| Some(x)), 2.4);
        assert_eq!(lies([0.0; 3], 14.0, |_, _| None), 0.0);
    }
}
