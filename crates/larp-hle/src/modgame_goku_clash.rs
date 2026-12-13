//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/BOSS_BATTLES.md): two beams that meet. Neither goes through the other: where
//! they meet goes to the one who pushes less, until it is on him. He pushes by his attack buttons, one press after
//! another, or by turning the left stick; the other by how good it is. A stronger beam weighs on it too.
//!
//! Meanwhile both stay as they are: his technique waits ([`Kame::waits`]), what the other does and its beam's head too
//! (`Body::paused`). Won, its beam is gone and his goes on to it; lost, the other way round.
use super::*;
use larp_modmenu::hud;

/// How fast where they meet goes for one push a second more than the other (shares of the way between them a second).
const PACE: f32 = 0.032;
/// After so long neither holds any more: what makes the difference weighs more and more, who is ahead gains (s).
const LONG: f32 = 4.0;
/// He has lost under this share of the way, won over the rest.
const LEAST: f32 = 0.1;
/// Pushes a second that count at most, whatever a pad does.
const MOST: f32 = 11.0;

pub(super) struct Clash {
    /// How far from him they meet, of the way to the other (0 to 1).
    share: f32,
    for_s: f32,
    /// His pushes a second, smoothed; the other's; what his beam is worth against its own.
    his: f32,
    its: f32,
    weight: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum End {
    Won,
    Lost,
}

impl Clash {
    /// They meet at `share` of the way; `level`: how good the other is (0 to 1); `worth`: what each beam does.
    fn new(share: f32, level: f32, worth: (f32, f32)) -> Clash {
        let ratio = (worth.0.max(1.0) / worth.1.max(1.0)).clamp(0.25, 4.0);
        Clash { share: share.clamp(0.25, 0.75), for_s: 0.0, his: 0.0, its: 2.5 + 5.0 * level.clamp(0.0, 1.0), weight: ratio.ln() * 1.5 }
    }

    /// `dt` later, with `pushes` of his since.
    fn goes(&mut self, dt: f32, pushes: f32) -> Option<End> {
        self.for_s += dt;
        // Over the last half second or so: presses come one by one.
        self.his = (self.his * (-dt * 2.2).exp() + pushes * 2.2).min(MOST);
        let its = self.its * (1.0 + 0.3 * (self.for_s * 2.3).sin());
        let late = (self.for_s - LONG).max(0.0);
        self.share += ((self.his - its + self.weight) * PACE * (1.0 + late) + (self.share - 0.5) * 0.25 * late) * dt;
        match self.share {
            s if s <= LEAST => Some(End::Lost),
            s if s >= 1.0 - LEAST => Some(End::Won),
            _ => None,
        }
    }
}

static CLASH: std::sync::Mutex<Option<Clash>> = std::sync::Mutex::new(None);
/// His pushes since they were last counted (thousandths), and the stick's way then.
static PUSHES: AtomicU32 = AtomicU32::new(0);
static STICK: std::sync::Mutex<[f32; 2]> = std::sync::Mutex::new([0.0; 2]);
static LOST: AtomicBool = AtomicBool::new(false);

fn clash() -> std::sync::MutexGuard<'static, Option<Clash>> {
    CLASH.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn on() -> bool {
    clash().is_some()
}

/// How often he pressed since the last pass, and his stick: a quarter of a turn counts as a press.
pub(super) fn pushed(presses: u32, stick: [f32; 2]) {
    let mut pushes = presses as f32;
    let was = std::mem::replace(&mut *STICK.lock().unwrap_or_else(|e| e.into_inner()), stick);
    if was[0].hypot(was[1]) > 0.6 && stick[0].hypot(stick[1]) > 0.6 {
        let turned = (was[0] * stick[1] - was[1] * stick[0]).atan2(was[0] * stick[0] + was[1] * stick[1]).abs();
        pushes += turned / std::f32::consts::FRAC_PI_2;
    }
    PUSHES.fetch_add((pushes * 1000.0) as u32, Ordering::Relaxed);
}

/// They meet.
pub(super) fn begins(share: f32, level: f32, worth: (f32, f32)) {
    PUSHES.store(0, Ordering::Relaxed);
    LOST.store(false, Ordering::Relaxed);
    *clash() = Some(Clash::new(share, level, worth));
    larp_modmenu::controls::set_duel(true);
    tracing::info!(share, level, ?worth, "mod menu: BATTLE, two beams meet");
}

/// Where they meet now, or who has won.
pub(super) fn goes(dt: f32) -> Result<f32, End> {
    let pushes = PUSHES.swap(0, Ordering::Relaxed) as f32 / 1000.0;
    let mut slot = clash();
    let Some(c) = slot.as_mut() else { return Err(End::Won) };
    let Some(end) = c.goes(dt, pushes) else {
        hud::set_clash(Some(c.share));
        return Ok(c.share);
    };
    tracing::info!(?end, after_s = c.for_s, his = c.his, its = c.its, weight = c.weight, "mod menu: BATTLE, the duel of beams is over");
    *slot = None;
    over();
    LOST.store(end == End::Lost, Ordering::Relaxed);
    Err(end)
}

fn over() {
    hud::set_clash(None);
    larp_modmenu::controls::set_duel(false);
}

/// He has just lost it: his beam is broken.
pub(super) fn lost() -> bool {
    LOST.swap(false, Ordering::Relaxed)
}

/// One of the two has something else on his mind: nobody's.
pub(super) fn gives_up() {
    if clash().take().is_some() {
        over();
        tracing::info!("mod menu: BATTLE, the duel of beams given up");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A duel at 60 passes a second with so many presses a second: who wins, after how long.
    fn plays(a_second: f32, level: f32, worth: (f32, f32)) -> (End, f32) {
        let (mut c, mut due) = (Clash::new(0.5, level, worth), 0.0);
        for n in 1..3_600 {
            due += a_second / 60.0;
            let pushes = f32::floor(due);
            due -= pushes;
            if let Some(end) = c.goes(1.0 / 60.0, pushes) {
                return (end, n as f32 / 60.0);
            }
        }
        panic!("a minute and nobody has won: {}", c.share);
    }

    #[test]
    fn who_pushes_more_wins_and_it_is_never_long() {
        for level in [0.0, 0.5, 1.0] {
            let (nothing, quickly) = plays(0.0, level, (1.0, 1.0));
            assert!(nothing == End::Lost && (1.0..6.0).contains(&quickly), "{level}: {quickly}");
            let (fast, after) = plays(10.5, level, (1.0, 1.0));
            assert!(fast == End::Won && (1.2..9.0).contains(&after), "{level}: {fast:?} {after}");
            // As fast as the other: it still ends.
            assert!(plays(2.5 + 5.0 * level, level, (1.0, 1.0)).1 < 15.0, "{level}");
        }
        // A steady hand beats a weak one, not the strongest.
        assert!(plays(5.5, 0.25, (1.0, 1.0)).0 == End::Won && plays(5.5, 1.0, (1.0, 1.0)).0 == End::Lost);
        // A stronger beam needs less.
        assert!(plays(6.0, 0.75, (20_000.0, 8_000.0)).0 == End::Won && plays(6.0, 0.75, (8_000.0, 20_000.0)).0 == End::Lost);
    }

    #[test]
    fn a_quarter_turn_of_the_stick_is_a_press() {
        PUSHES.store(0, Ordering::Relaxed);
        for k in 0..=40 {
            let a = k as f32 / 40.0 * std::f32::consts::TAU;
            pushed(0, [a.cos(), a.sin()]);
        }
        let all = PUSHES.swap(0, Ordering::Relaxed);
        assert!((3_900..4_100).contains(&all), "{all}");
        pushed(2, [0.0; 2]);
        assert_eq!(PUSHES.swap(0, Ordering::Relaxed), 2_000);
    }
}
