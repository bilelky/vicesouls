//! LOCAL (VICE SOULS, 14/12/2026): what a blow has left on somebody, shown on him for as long as the combat runtime says it lasts.
//! The runtime counts it and ends it; nothing here takes any life.
use super::*;

struct Mark {
    /// Whose it is, which, on whom.
    who: usize,
    form: usize,
    what: String,
    target: u64,
    until: u64,
    next: u64,
}

static MARKS: std::sync::Mutex<Vec<Mark>> = std::sync::Mutex::new(Vec::new());
const AGAIN_MS: u64 = 90;
const MOST: usize = 64;

/// It begins for so many seconds (again: from now), or it is over (0).
pub(super) fn told(who: usize, form: usize, what: &str, target: u64, seconds: f32, now: u64) {
    begins(&mut MARKS.lock().unwrap_or_else(|e| e.into_inner()), who, form, what, target, seconds, now);
}

fn begins(all: &mut Vec<Mark>, who: usize, form: usize, what: &str, target: u64, seconds: f32, now: u64) {
    all.retain(|m| !(m.who == who && m.target == target && m.what == what));
    if seconds > 0.0 && seconds.is_finite() && all.len() < MOST {
        all.push(Mark { who, form, what: what.to_owned(), target, until: now + (seconds * 1000.0) as u64, next: now });
    }
}

/// One pass: `place` says where each one is; who is not there any more has nothing on him.
pub(super) fn step(place: impl Fn(u64) -> Option<[f32; 3]>, now: u64) {
    goes_on(&mut MARKS.lock().unwrap_or_else(|e| e.into_inner()), place, now);
}

fn goes_on(all: &mut Vec<Mark>, place: impl Fn(u64) -> Option<[f32; 3]>, now: u64) {
    all.retain(|m| now < m.until && place(m.target).is_some());
    for m in all.iter_mut().filter(|m| now >= m.next) {
        m.next = now + AGAIN_MS;
        let Some(at) = place(m.target) else { continue };
        let on = [at[0] + (sukuna_random() - 0.5) * 0.5, at[1] + (sukuna_random() - 0.5) * 0.5, at[2] - 0.7 + sukuna_random() * 1.3];
        // His own files' effect of that name, else a little dust: something is always seen.
        match cards::own(m.form) {
            Some(own) => cards::burst(&format!("{own}_mark_{}", m.what), Event::Start, on, [0.0, 0.0, 1.0], 1.0, 0.3),
            None => {
                fx::play("goku_crush", fx_at(on, 0.05, 0.05).strong(0.2), now);
            }
        }
    }
}

/// All of one's are over: the fight is, or he is another.
pub(super) fn clear(who: usize) {
    ends(&mut MARKS.lock().unwrap_or_else(|e| e.into_inner()), who);
}

fn ends(all: &mut Vec<Mark>, who: usize) {
    all.retain(|m| m.who != who);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lasts_as_long_as_it_is_said_and_never_twice() {
        // Its own list: the fights of the other tests, at their own time, end what is in the game's.
        let mut all = Vec::new();
        let there = |_| Some([0.0; 3]);
        begins(&mut all, 7, 0, "cold", 5, 2.0, 1_000);
        begins(&mut all, 7, 0, "cold", 5, 2.0, 2_000);
        assert_eq!(all.len(), 1, "the same again begins again");
        goes_on(&mut all, there, 3_500);
        assert_eq!(all.len(), 1);
        goes_on(&mut all, there, 4_000);
        assert_eq!(all.len(), 0, "over by itself even if nobody says it");
        begins(&mut all, 7, 0, "cold", 5, 9.0, 5_000);
        goes_on(&mut all, |_| None, 5_100);
        assert_eq!(all.len(), 0, "he is gone");
        begins(&mut all, 7, 0, "cold", 5, 9.0, 5_000);
        begins(&mut all, 7, 0, "cold", 5, 0.0, 5_200);
        begins(&mut all, 7, 0, "cold", 5, 9.0, 5_300);
        assert_eq!(all.len(), 1, "over, then again");
        ends(&mut all, 7);
        assert_eq!(all.len(), 0);
    }
}
