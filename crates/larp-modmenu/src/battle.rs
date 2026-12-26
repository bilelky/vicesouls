//! LOCAL (VICE SOULS, 12/12/2026, docs/custom/BOSS_BATTLES.md): a fight against another fighter of the runtime's: who it
//! is, its form, who presses its buttons, how long its life is. The menu writes it here, the game adapter reads it at each
//! pass. Nothing of it is kept from one session to the next.

use crate::fighters;
use crate::remote::Pilot;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// What the menu chooses, by line.
pub const FORM: usize = 0;
pub const PILOT: usize = 1;
pub const LEVEL: usize = 2;
pub const LIFE: usize = 3;
pub const ENDLESS: usize = 4;
pub const KI: usize = 5;
/// How far it transforms as its life goes down.
pub const UP_TO: usize = 6;
/// What is kept; the two lines after it say and change [`FORM`]: whose it is, and which of his.
const KEPT: usize = 7;
pub const WHO: usize = 7;
pub const LOOK: usize = 8;
pub const LINES: usize = 9;

/// Every form has a moveset of its own (13/12: the modern ones too), every fighter's may be the opponent's.
pub const FORMS: usize = fighters::FORMS.len();
const PILOTS: [(&str, Pilot); 4] = [("STANDS STILL", Pilot::Still), ("GUARDS", Pilot::Guard), ("ATTACKS ONLY", Pilot::Attack), ("FIGHTS", Pilot::Fight)];
/// The names are ours: five levels, as many as the first game has.
const LEVELS: [(&str, f32); 5] = [("VERY WEAK", 0.0), ("WEAK", 0.25), ("MEDIUM", 0.5), ("STRONG", 0.75), ("VERY STRONG", 1.0)];
/// In the moveset's points: the first game's bars are of 10 000 each.
const LIVES: [f32; 6] = [10_000.0, 20_000.0, 40_000.0, 60_000.0, 80_000.0, 120_000.0];

static ON: AtomicBool = AtomicBool::new(false);
static RESET: AtomicBool = AtomicBool::new(false);
static CHOSEN: [AtomicU32; KEPT] = [AtomicU32::new(0), AtomicU32::new(3), AtomicU32::new(1), AtomicU32::new(2), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

fn counts(line: usize) -> usize {
    // As far as the forms of the one chosen go.
    let most = || Some(fighters::of(at(FORM))).filter(|f| !f.costumes()).map_or(1, |f| f.forms);
    match line {
        FORM => FORMS,
        PILOT => PILOTS.len(),
        LEVEL => LEVELS.len(),
        LIFE => LIVES.len(),
        UP_TO => most(),
        _ => 2,
    }
}

/// Who may be fought: everyone, but for those not ready yet in the menu of one character (the player, 14/12: "il aura
/// toujours la possibilité de mettre en custom battle tous les persos qu'on a").
fn offered(f: &fighters::Fighter) -> bool {
    !f.draft || crate::characters::drafts() && (crate::chosen::who().is_none_or(|his| his.draft) || crate::chosen::second().is_some_and(|g| g.draft))
}

/// The next one that may be fought, from `form`'s, in his first form.
fn other(form: usize, by: i32) -> usize {
    let n = fighters::FIGHTERS.len() as i32;
    let mut i = fighters::of(form).at() as i32;
    loop {
        i = (i + by.signum()).rem_euclid(n);
        if offered(&fighters::FIGHTERS[i as usize]) {
            return fighters::FIGHTERS[i as usize].first;
        }
    }
}

/// The opponent's files are there: its model and its moveset.
pub fn there() -> bool {
    let i = at(FORM);
    crate::features::form_there(i) && crate::forms::form(i).is_some()
}

fn at(line: usize) -> usize {
    (CHOSEN[line].load(Ordering::Relaxed) as usize).min(counts(line) - 1)
}

pub fn step(line: usize, by: i32) {
    let form = at(FORM);
    let to = match line {
        _ if by == 0 => return,
        WHO => other(form, by),
        LOOK => {
            let his = fighters::of(form).range();
            his.start + (form as i32 - his.start as i32 + by).rem_euclid(his.len() as i32) as usize
        }
        _ => form,
    };
    if line == WHO || line == LOOK {
        CHOSEN[FORM].store(to as u32, Ordering::Relaxed);
        rises(None);
        return;
    }
    let n = counts(line) as i32;
    CHOSEN[line].store((at(line) as i32 + by).rem_euclid(n) as u32, Ordering::Relaxed);
    if line == FORM {
        rises(None);
    }
}

/// The highest form it may take: the fighter's own, counted from his first.
fn highest() -> usize {
    fighters::of(at(FORM)).first + at(UP_TO)
}

/// A line's value as the menu shows it.
pub fn label(line: usize) -> String {
    let i = if line >= KEPT { at(FORM) } else { at(line) };
    match line {
        FORM => format!("{} : {}", fighters::of(i).name, fighters::form(i).name),
        WHO => fighters::of(i).name.to_owned(),
        LOOK => fighters::form(i).name.to_owned(),
        PILOT => PILOTS[i].0.to_owned(),
        LEVEL => LEVELS[i].0.to_owned(),
        UP_TO if i == 0 => "NEVER".to_owned(),
        UP_TO => format!("UP TO {}", fighters::form(highest()).name),
        LIFE => format!("{} BARS", LIVES[i] / 10_000.0),
        _ => ["OFF", "ON"][i].to_owned(),
    }
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
    if on {
        ask_reset();
    }
}

/// Both made whole, the other put before him again.
pub fn ask_reset() {
    RESET.store(true, Ordering::Relaxed);
}

pub fn take_reset() -> bool {
    RESET.swap(false, Ordering::Relaxed)
}

/// The form it fights in: the one chosen, or the one it has taken since.
pub fn form() -> usize {
    Some(RISEN.load(Ordering::Relaxed) as usize).filter(|i| *i < FORMS).unwrap_or_else(|| at(FORM))
}

static RISEN: AtomicU32 = AtomicU32::new(u32::MAX);

/// It has transformed (`None`: as chosen again).
pub fn rises(to: Option<usize>) {
    RISEN.store(to.map_or(u32::MAX, |i| i as u32), Ordering::Relaxed);
}

/// The form it takes when `left` of its life is left (0 to 1): the next one up to the highest it may take, its life cut
/// in as many parts as it has forms to show. Our own rule: the first game's opponents follow each fight's script.
pub fn next_form(left: f32) -> Option<usize> {
    next_of(at(FORM), form(), highest(), left)
}

/// The one it may take next, whatever its life: its model is read before.
pub fn next_any() -> Option<usize> {
    next_of(at(FORM), form(), highest(), 0.0).filter(|_| on())
}

fn next_of(first: usize, now: usize, most: usize, left: f32) -> Option<usize> {
    let parts = most.checked_sub(first).filter(|_| !fighters::of(first).costumes())?;
    let done = now.checked_sub(first)?;
    (done < parts && left <= 1.0 - (done + 1) as f32 / (parts + 1) as f32).then_some(now + 1)
}

/// The form it is drawn in for the length of a scene (SUPER SPIRIT BOMB), `None`: its own.
static SHOWN: AtomicU32 = AtomicU32::new(u32::MAX);

pub fn show_form(i: Option<usize>) {
    SHOWN.store(i.map_or(u32::MAX, |i| i as u32), Ordering::Relaxed);
}

fn shown() -> usize {
    Some(SHOWN.load(Ordering::Relaxed) as usize).filter(|i| crate::features::look_of(*i).is_some()).unwrap_or_else(form)
}

pub fn pilot() -> Pilot {
    PILOTS[at(PILOT)].1
}

pub fn level() -> f32 {
    LEVELS[at(LEVEL)].1
}

/// The other's life when whole; its own choice of a life without end.
pub fn life() -> f32 {
    LIVES[at(LIFE)]
}

pub fn endless() -> bool {
    at(ENDLESS) == 1
}

/// Its ki without end (to see its techniques one after another). Off: it pays as he does.
pub fn ki_free() -> bool {
    at(KI) == 1
}

/// The player's own life in a fight: the first game's four bars.
pub const HIS_LIFE: f32 = 40_000.0;

/// The nodes of the model it is drawn with ([`crate::nodes`]).
pub(crate) fn nodes() -> Option<std::sync::Arc<crate::nodes::Nodes>> {
    crate::features::nodes_of(shown())
}

/// What it is drawn with, for [`crate::scene::Scene::puppets`].
pub fn model() -> Option<u32> {
    crate::features::look_of(shown()).map(|i| crate::props::LOOKS + i as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_transforms_once_for_each_part_of_its_life() {
        // BASE up to SUPER SAIYAN 3: at three quarters, half and a quarter.
        for (now, left, to) in [(0, 0.76, None), (0, 0.75, Some(1)), (1, 0.6, None), (1, 0.5, Some(2)), (2, 0.2, Some(3)), (3, 0.0, None)] {
            assert_eq!(next_of(0, now, 3, left), to, "{now} {left}");
        }
        // Never, or asked to stay under what it is.
        assert!(next_of(0, 0, 0, 0.0).is_none() && next_of(3, 3, 1, 0.0).is_none());
        assert_eq!(next_of(2, 2, 4, 0.6), Some(3));
    }

    #[test]
    fn every_line_goes_round_and_says_itself() {
        for line in 0..KEPT {
            let first = label(line);
            let mut seen = vec![first.clone()];
            for _ in 1..counts(line) {
                step(line, 1);
                assert!(!seen.contains(&label(line)), "{line}: {seen:?}");
                seen.push(label(line));
            }
            step(line, 1);
            assert_eq!(label(line), first);
            step(line, -1);
            step(line, 1);
            assert_eq!(label(line), first);
        }
        // One fighter never turns into another (here: what is chosen is shared by the whole test).
        let vegeta = fighters::FIGHTERS[1].first;
        for _ in 0..vegeta {
            step(FORM, 1);
        }
        step(UP_TO, -1);
        let last = vegeta + fighters::FIGHTERS[1].forms - 1;
        assert_eq!((highest(), next_form(0.0)), (last, Some(vegeta + 1)));
        assert_eq!(label(UP_TO), "UP TO ULTRA EGO");
        rises(Some(last));
        assert_eq!(next_form(0.0), None);
        step(UP_TO, 1);
        for _ in 0..vegeta {
            step(FORM, -1);
        }
        assert_eq!((at(FORM), at(UP_TO), form()), (0, 0, 0));
    }
}
