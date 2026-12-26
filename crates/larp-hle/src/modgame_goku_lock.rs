//! LOCAL (VICE SOULS, 13/12/2026): who holds a character where he stands, or lets him through walls.
//!
//! This title does not keep one flag for that: FREEZE_ENTITY_POSITION and SET_ENTITY_COLLISION put the running script's
//! own lock on a character, and only a call made while that same script runs takes it away (a public finding on this
//! build, checked against the player's session of 12/12: woken thirteen times in six seconds he never moved). Our pass
//! comes at every script's call of PLAYER_PED_ID, some fifteen of them in a frame: let go in another script's pass than
//! the one that held him, he stayed held. So each lock is kept here with its script, and taken away in a pass of its own.
//!
//! A script that ends takes its locks with it. The player's session of 13/12, 01:26: the one that had begun his flight
//! ended at about 420 s; this list still had its lock, so nothing held him any more and nobody knew, he fell in every
//! move that stands still up there (23 m in a volley of ki) and was put back up by the next one. So a lock whose script
//! is not seen any more ([`GONE_MS`]) is asked again by the one that runs, and owes nothing.
//!
//! Some scripts only sleep. The player's session of 18/12: script 29 took his lock 101 times and was away each time
//! after; once, let go on a roof after a flight, he stayed held 15.7 s, till it came back. So a script seen away while
//! the others ran, and back, sleeps ([`Locks::sleeps`]): a lock asked in its pass is taken in the next pass of one that
//! does not, in the same frame.
use super::*;

type Handle = (u64, u64);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Frozen,
    Through,
}

struct Lock {
    h: Handle,
    kind: Kind,
    by: u32,
    /// To be taken away, since when.
    due: Option<u64>,
    told: bool,
    /// Asked in a sleeper's pass: not taken yet, the next script that does not sleep takes it.
    waits: bool,
}

/// The locks; each script seen, when last; those that sleep, when last back; since when passes have come without a
/// break, and the last.
#[derive(Default)]
struct Locks {
    held: Vec<Lock>,
    seen: Vec<(u32, u64)>,
    sleepers: Vec<(u32, u64)>,
    watched: (u64, u64),
}

static LOCKS: std::sync::Mutex<Locks> =
    std::sync::Mutex::new(Locks { held: Vec::new(), seen: Vec::new(), sleepers: Vec::new(), watched: (0, 0) });

/// A script that has not come for so long while others did has ended, and its locks with it (ms). Wrong about one that only
/// sleeps, a second script holds him too, and each is told to let go when it comes.
const GONE_MS: u64 = 400;
/// What a script that never came back still owed is forgotten (ms).
const FORGOTTEN_MS: u64 = 60_000;

/// One that its script has not taken away for so long is told once in the log (ms).
const LATE_MS: u64 = 1_500;
/// No pass at all for so long: the title stopped them all (a pause, a load), nobody slept (ms).
const BREAK_MS: u64 = 250;
/// A script seen so lately runs now (ms): a frame of the title at its slowest, and more.
const RUNS_MS: u64 = 120;

impl Locks {
    /// The script `by` runs at `now`.
    fn comes(&mut self, by: u32, now: u64) {
        if now.saturating_sub(self.watched.1) > BREAK_MS {
            self.watched.0 = now;
        }
        self.watched.1 = now;
        let since = self.watched.0;
        match self.seen.iter_mut().find(|s| s.0 == by) {
            Some(s) => {
                // Away while the others ran, and back.
                if now.saturating_sub(s.1) > GONE_MS && s.1 >= since {
                    self.sleepers.retain(|z| z.0 != by);
                    self.sleepers.push((by, now));
                }
                s.1 = now;
            }
            None => {
                self.seen.retain(|s| now.saturating_sub(s.1) < FORGOTTEN_MS);
                self.sleepers.retain(|s| now.saturating_sub(s.1) < FORGOTTEN_MS);
                self.seen.push((by, now));
            }
        }
    }

    fn gone(&self, by: u32, now: u64) -> bool {
        self.seen.iter().find(|s| s.0 == by).is_none_or(|s| now.saturating_sub(s.1) > GONE_MS)
    }

    /// `by` has slept lately, and another that has not runs: what `by` would hold is left to that one.
    fn sleeps(&self, by: u32, now: u64) -> bool {
        let sleeper = |id: u32| self.sleepers.iter().any(|z| z.0 == id && now.saturating_sub(z.1) < FORGOTTEN_MS);
        sleeper(by) && self.seen.iter().any(|s| !sleeper(s.0) && now.saturating_sub(s.1) <= RUNS_MS)
    }

    /// Held by its script, or to be by the next that does not sleep.
    fn holds(&self, l: &Lock, now: u64) -> bool {
        l.waits || !self.gone(l.by, now)
    }

    /// What is still wanted and whose scripts have all ended, asked again by `by`, which runs. What was.
    fn keeps(&mut self, by: u32, now: u64, mut call: impl FnMut(Kind, Handle)) -> Vec<(Kind, u32)> {
        if self.sleeps(by, now) {
            return Vec::new();
        }
        // Asked in a sleeper's pass: taken here.
        for l in self.held.iter_mut().filter(|l| l.waits) {
            call(l.kind, l.h);
            (l.by, l.waits) = (by, false);
        }
        let mut again: Vec<(Kind, Handle, u32)> = Vec::new();
        for l in self.held.iter().filter(|l| l.due.is_none()) {
            let held = self.held.iter().any(|o| o.h == l.h && o.kind == l.kind && self.holds(o, now));
            if !held && !again.iter().any(|a| (a.0, a.1) == (l.kind, l.h)) {
                again.push((l.kind, l.h, l.by));
            }
        }
        for &(kind, h, _) in &again {
            call(kind, h);
            self.held.retain(|l| l.h != h || l.kind != kind || l.by != by);
            self.held.push(Lock { h, kind, by, due: None, told: false, waits: false });
        }
        again.into_iter().map(|a| (a.0, a.2)).collect()
    }

    /// Some lock waits for its script, which still runs.
    fn owes(&self, now: u64) -> bool {
        self.held.iter().any(|l| l.waits || l.due.is_some() && !self.gone(l.by, now))
    }

    /// `kind` asked of `h`, or no more, while the script `by` runs. `call(on)`: the native's.
    fn set(&mut self, kind: Kind, h: Handle, on: bool, by: u32, now: u64, mut call: impl FnMut(bool)) {
        self.comes(by, now);
        let mut any = false;
        if on {
            let held = self.held.iter().any(|l| l.h == h && l.kind == kind && self.holds(l, now));
            for l in self.held.iter_mut().filter(|l| l.h == h && l.kind == kind) {
                (l.due, l.told) = (None, false);
            }
            if !held {
                let waits = self.sleeps(by, now);
                if !waits {
                    call(true);
                }
                self.held.push(Lock { h, kind, by, due: None, told: false, waits });
            }
            return;
        }
        self.held.retain_mut(|l| {
            if l.h != h || l.kind != kind {
                return true;
            }
            any = true;
            // Never taken: nothing to give back.
            if l.waits {
                return false;
            }
            if l.by == by {
                call(false);
                return false;
            }
            l.due = l.due.or(Some(now));
            true
        });
        // Not one of ours: another power's, as before.
        if !any {
            call(false);
        }
    }

    /// The script `by` runs: what it owes is paid; what one that has ended owed is forgotten. Who has nothing on him any
    /// more after that.
    fn pay(&mut self, by: u32, now: u64, mut call: impl FnMut(Kind, Handle)) -> Vec<Handle> {
        let mut free = Vec::new();
        let late: Vec<bool> = self.held.iter().map(|l| l.due.is_some_and(|d| now.saturating_sub(d) > LATE_MS) && self.gone(l.by, now)).collect();
        for (l, late) in self.held.iter_mut().zip(late) {
            if late && !l.told {
                // Nothing of his own any more: he is free as far as anybody knows. Kept for when that script comes back.
                (l.told, free) = (true, [free, vec![l.h]].concat());
                tracing::info!(kind = ?l.kind, script = l.by, "mod menu: GOKU, the script of a lock has ended");
            }
        }
        self.held.retain(|l| !l.told || l.due.is_none_or(|d| now.saturating_sub(d) < FORGOTTEN_MS));
        self.held.retain(|l| {
            let pays = l.due.is_some() && l.by == by;
            if pays {
                call(l.kind, l.h);
                free.push(l.h);
            }
            !pays
        });
        free.retain(|h| !self.held.iter().any(|l| l.h == *h && !l.told));
        free.dedup();
        free
    }
}

fn locks() -> std::sync::MutexGuard<'static, Locks> {
    LOCKS.lock().unwrap_or_else(|e| e.into_inner())
}

fn call(kind: Kind, h: Handle, on: bool) {
    match kind {
        Kind::Frozen => native(N_FREEZE_POSITION, &[h.0, h.1, u64::from(on)]),
        Kind::Through => native(N_COLLISION, &[h.0, h.1, u64::from(!on), 1, 0]),
    };
}

/// Held where he stands, or no more.
pub(super) fn frozen(h: Handle, on: bool) {
    locks().set(Kind::Frozen, h, on, current_script_id(), waypoint_clock(), |on| call(Kind::Frozen, h, on));
}

/// Nothing stops him, or everything does again.
pub(super) fn through(h: Handle, on: bool) {
    locks().set(Kind::Through, h, on, current_script_id(), waypoint_clock(), |on| call(Kind::Through, h, on));
}

/// Some lock waits for its script.
pub(super) fn owed() -> bool {
    locks().owes(waypoint_clock())
}

/// Every pass, whatever its script: what this one owes is paid, what is wanted and no script holds any more is asked again.
/// Those nothing holds any more.
pub(super) fn pay(now: u64) -> Vec<Handle> {
    let mut locks = locks();
    let by = current_script_id();
    // Every pass, so that a script away while the others ran is seen to be.
    locks.comes(by, now);
    if locks.held.is_empty() {
        return Vec::new();
    }
    for (kind, was) in locks.keeps(by, now, |kind, h| call(kind, h, true)) {
        tracing::warn!(?kind, was, by, "mod menu: GOKU, the script that held him has ended: held again");
    }
    let free = locks.pay(by, now, |kind, h| call(kind, h, false));
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title as it is: a lock for each script, a character held while there is one.
    #[derive(Default)]
    struct Title(std::collections::HashSet<(Handle, u32)>);

    #[test]
    fn whoever_let_him_go_he_is_free_when_the_one_that_held_him_comes_back() {
        let (mut locks, mut title) = (Locks::default(), Title::default());
        let h = (1, 2);
        let ask = |locks: &mut Locks, title: &mut Title, on, by| {
            locks.set(Kind::Frozen, h, on, by, 0, |on| {
                if on { title.0.insert((h, by)) } else { title.0.remove(&(h, by)) };
            });
        };
        // Held by 7, let go by 9: the title still holds him until 7 runs again.
        ask(&mut locks, &mut title, true, 7);
        ask(&mut locks, &mut title, false, 9);
        assert_eq!(title.0.len(), 1);
        for by in [9, 3, 4] {
            locks.comes(by, 0);
            assert!(locks.pay(by, 0, |_, _| panic!("{by}")).is_empty());
        }
        // Held again meanwhile, by another: the one there is serves, and is not taken away under him.
        ask(&mut locks, &mut title, true, 4);
        assert!(locks.pay(7, 0, |_, _| panic!()).is_empty() && title.0.len() == 1);
        ask(&mut locks, &mut title, false, 3);
        let free = locks.pay(7, 0, |_, h| {
            title.0.remove(&(h, 7));
        });
        assert!(free == [h] && title.0.is_empty() && locks.held.is_empty());
        // Both by the same one: at once.
        ask(&mut locks, &mut title, true, 7);
        ask(&mut locks, &mut title, false, 7);
        assert!(title.0.is_empty() && locks.held.is_empty());
    }

    /// The player's session of 18/12, 8 min in: script 29 held him, let go on a roof after a flight he stayed held
    /// 15.7 s, till it came back. Once seen to sleep, what is asked in its pass is held by one that does not.
    #[test]
    fn a_script_that_sleeps_holds_nothing_and_he_is_free_when_let_go() {
        let (mut locks, mut title) = (Locks::default(), Title::default());
        let h = (1, 2);
        let held = |title: &Title| title.0.iter().any(|t| t.0 == h);
        // 29 runs, sleeps two seconds while 7 and 9 run, comes back.
        let runs = |by: u32, now: u64| by != 29 || !(1_000..3_000).contains(&now) && now < 6_000;
        let mut asked_by = None;
        for now in (0..9_000).step_by(16) {
            for by in [29, 7, 9] {
                if !runs(by, now) {
                    continue;
                }
                locks.comes(by, now);
                locks.keeps(by, now, |_, h| _ = title.0.insert((h, by)));
                for h in locks.pay(by, now, |_, h| _ = title.0.remove(&(h, by))) {
                    assert_eq!(h, (1, 2));
                }
                // Held in 29's pass once it has slept; let go in 9's, two seconds later.
                if by == 29 && now == 3_504 {
                    locks.set(Kind::Frozen, h, true, 29, now, |_| _ = title.0.insert((h, 29)));
                    assert!(!held(&title), "nothing taken in a sleeper's pass");
                }
                if by == 7 && now == 3_504 {
                    asked_by = title.0.iter().find(|t| t.0 == h).map(|t| t.1);
                }
                if by == 9 && now == 5_504 {
                    locks.set(Kind::Frozen, h, false, 9, now, |on| if !on { title.0.remove(&(h, 9)); });
                }
            }
            if (3_504..5_504).contains(&now) {
                assert!(held(&title), "{now}");
            }
            // Free within the frame, 29 asleep or not.
            if now >= 5_520 {
                assert!(!held(&title), "{now}: {:?}", title.0);
            }
        }
        assert_eq!(asked_by, Some(7));
        assert!(locks.held.is_empty() && !locks.owes(9_000));
        // A pause of the title (no pass at all) makes no sleeper.
        let mut locks = Locks::default();
        for now in [0, 16, 32, 2_000, 2_016, 2_032] {
            for by in [29, 7] {
                locks.comes(by, now);
            }
        }
        assert!(!locks.sleeps(29, 2_032) && locks.sleepers.is_empty());
    }

    /// The player's session of 13/12, 01:26: the script whose pass began his flight ends during it.
    #[test]
    fn the_script_that_held_him_ends_and_he_is_still_held() {
        let (mut locks, mut title) = (Locks::default(), Title::default());
        let h = (1, 2);
        let held = |title: &Title| title.0.iter().any(|t| t.0 == h);
        locks.set(Kind::Frozen, h, true, 41, 0, |_| _ = title.0.insert((h, 41)));
        for now in (0..4_000).step_by(16) {
            for by in [7, 41, 9] {
                // It ends at one second, and the title takes its locks away.
                if by == 41 && now >= 1_000 {
                    title.0.remove(&(h, 41));
                    continue;
                }
                locks.comes(by, now);
                locks.keeps(by, now, |_, h| _ = title.0.insert((h, by)));
                assert!(locks.pay(by, now, |_, _| panic!("still wanted")).is_empty());
            }
            assert!(held(&title) || (1_000..1_000 + GONE_MS + 32).contains(&now), "{now}");
        }
        // Let go: by the one that holds him now at once; the other owes nothing that keeps him held.
        locks.set(Kind::Frozen, h, false, 7, 4_000, |on| if !on { title.0.remove(&(h, 7)); });
        assert!(!held(&title), "{:?}", title.0);
        assert!(!locks.owes(4_000));
        let mut freed = false;
        for now in (4_000..7_000).step_by(16) {
            locks.comes(7, now);
            freed |= locks.pay(7, now, |_, _| ()).contains(&h);
        }
        assert!(freed);
        // Wanted again: really asked, whatever is left of the one that has ended. 9 was away three seconds while 7 ran:
        // it sleeps, so 7 takes it in its next pass.
        locks.set(Kind::Frozen, h, true, 9, 7_000, |_| _ = title.0.insert((h, 9)));
        locks.comes(7, 7_016);
        locks.keeps(7, 7_016, |_, h| _ = title.0.insert((h, 7)));
        assert!(held(&title) && title.0.contains(&(h, 7)), "{:?}", title.0);
    }
}
