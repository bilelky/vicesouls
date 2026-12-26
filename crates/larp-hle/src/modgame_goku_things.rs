//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/JOJO_IMPLEMENTATION.md): what the two who fight hold, throw or ride, shown: the
//! rigid models of `larp_modmenu::held`, each where the movement that runs has it, or where the runtime has the shot it is.
use super::*;
use larp_modmenu::held;
use larp_modmenu::props::Placed;

/// Of the player, of the one he fights: when said, and what.
static THINGS: std::sync::Mutex<[(u64, Vec<Placed>); 2]> = std::sync::Mutex::new([(0, Vec::new()), (0, Vec::new())]);
/// What was left where one of them was, since when.
static LEFT: std::sync::Mutex<Vec<(u64, Placed)>> = std::sync::Mutex::new(Vec::new());
/// How long it stays (ms), and how many at once.
const LEFT_MS: u64 = 1_400;
const LEFT_MOST: usize = 4;

/// `name`, one of his things, is where he was (`at`, his middle): what takes his place when he is not there any more.
pub(super) fn leaves(form: usize, name: &str, at: [f32; 3], front: [f32; 3], now: u64) -> bool {
    let put = shot(form, name).and_then(|file| held::put(form, file, [at[0], at[1], at[2] - ground::stand()], front));
    let mut left = LEFT.lock().unwrap_or_else(|e| e.into_inner());
    left.retain(|l| now.saturating_sub(l.0) < LEFT_MS);
    if left.len() >= LEFT_MOST {
        left.remove(0);
    }
    left.extend(put.map(|p| (now, p)));
    put.is_some()
}

/// Not told again for so long (ms), they are gone.
const LASTS_MS: u64 = 200;

/// The thing his shot is, if it is one.
pub(super) fn shot(form: usize, shot: &str) -> Option<u32> {
    held::of(form)?.shot(shot)
}

/// One pass: `what` runs since `ms`; he is `at`, looking `front`; `scene`: where his scene of two is told from; his shots.
#[allow(clippy::too_many_arguments)]
pub(super) fn step<'a>(who: usize, form: usize, what: Option<&str>, ms: f32, at: [f32; 3], front: [f32; 3], scene: Option<([f32; 3], [f32; 3])>, shots: impl Iterator<Item = &'a Ball>, now: u64) {
    let mut all: Vec<Placed> = shots.filter_map(|b| held::flying(form, b.thing?, b.at, b.way)).collect();
    for w in held::of(form).zip(what).map_or(&[][..], |(t, what)| t.held(what)) {
        let told = if w.scene { scene } else { Some((at, front)) };
        all.extend(told.and_then(|(p, way)| {
            let flat = norm3([way[0], way[1], 0.0]);
            w.placed(form, ms, [p[0], p[1], p[2] - ground::stand()], if flat.iter().all(|v| v.is_finite()) { flat } else { front })
        }));
    }
    THINGS.lock().unwrap_or_else(|e| e.into_inner())[who] = (now, all);
}

pub(super) fn clear(who: usize) {
    THINGS.lock().unwrap_or_else(|e| e.into_inner())[who].1.clear();
}

/// For the drawing of this pass.
pub(in crate::modgame) fn placed() -> Vec<Placed> {
    let now = waypoint_clock();
    let left: Vec<Placed> = LEFT.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|l| now.saturating_sub(l.0) < LEFT_MS).map(|l| l.1).collect();
    THINGS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|t| now.saturating_sub(t.0) < LASTS_MS).flat_map(|t| t.1.iter().copied()).chain(left).collect()
}
