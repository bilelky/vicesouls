//! LOCAL (17/12/2026): what each effect was seen to be, written once it is gone. The player's log said how many squares there
//! were and nothing of whose, how large, of what colour, how far from the hand: a ball missing or beside the palm could only
//! be told by looking. Everything here is measured on the squares as they go to the card, not on what the file asks.
use super::{Blend, Quad, V3, add, length, mul, sub};
use std::collections::HashMap;

/// Added to the number of a limb's trail: it is nobody's play.
pub const TRAILS: u64 = 1 << 63;
/// Gone after so long without being told (milliseconds).
const GONE_MS: u64 = 120;
/// The same effect of the same movement is written so many times in full between two sums ([`Ledger::sums`]), then only counted.
const IN_FULL: u32 = 4;

/// Whose squares they are.
#[derive(Clone, Copy, Debug)]
pub struct Of<'a> {
    pub id: u64,
    pub name: &'a str,
    /// 0 him, 1 the other, 2 and 3 their Stands.
    pub body: usize,
    pub clip: &'a str,
    /// Into that movement, in milliseconds.
    pub ms: f32,
    /// What it hangs from: a joint, a place beside the pelvis, or what held it and let it go.
    pub on: &'a str,
    pub at: Option<V3>,
    pub motes: usize,
    /// There was no room for more squares once its own were there.
    pub full: bool,
}

/// What some squares look like together, at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub squares: usize,
    pub middle: V3,
    /// Across all of them, corner to corner, and of the largest alone (metres).
    pub wide: f32,
    pub largest: f32,
    /// Their colour, each for what it covers and how much it shows; how much they show.
    pub colour: V3,
    pub alpha: f32,
    /// How many of them add their light.
    pub lights: usize,
}

pub fn look(quads: &[Quad]) -> Look {
    let (mut low, mut high, mut l, mut sum, mut showing) =
        ([f32::MAX; 3], [f32::MIN; 3], Look::default(), 0.0, 0.0);
    for q in quads {
        let alpha = q.alpha.iter().sum::<f32>() * 0.25;
        if alpha <= 0.004 || !q.at.iter().flatten().all(|v| v.is_finite()) {
            continue;
        }
        for p in &q.at {
            for i in 0..3 {
                (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i]));
            }
        }
        let (a, b) = (length(sub(q.at[1], q.at[0])), length(sub(q.at[2], q.at[0])));
        let covers = (a * b).max(1e-6);
        l.largest = l.largest.max(a.max(b));
        l.colour = add(l.colour, mul(q.colour, covers * alpha));
        (sum, showing) = (sum + covers, showing + covers * alpha);
        l.squares += 1;
        l.lights += usize::from(q.blend == Blend::Add);
    }
    if l.squares > 0 {
        l.middle = mul(add(low, high), 0.5);
        l.wide = length(sub(high, low));
        l.colour = mul(l.colour, 1.0 / showing);
        l.alpha = showing / sum;
    }
    l
}

/// One effect from its first picture to its last.
#[derive(Clone, Debug, Default)]
struct Seen {
    name: String,
    body: usize,
    clip: String,
    on: String,
    began_ms: f32,
    first: u64,
    last: u64,
    /// When something of it showed, for the first time and the last.
    shown: Option<(u64, u64)>,
    pictures: u32,
    seen: u32,
    squares: usize,
    most: usize,
    motes: usize,
    wide: f32,
    widest: f32,
    largest: f32,
    colour: V3,
    alpha: f32,
    brightest: f32,
    lights: usize,
    /// Its middle from what it hangs from, from its body's middle, from the eye.
    off: f32,
    off_body: f32,
    eye: f32,
    went: f32,
    was: Option<V3>,
    /// How much of what one sees it took, as the side of a square a metre away.
    fills: f32,
    cut: bool,
}

/// The same effect of the same movement, all its times together.
#[derive(Clone, Debug, Default)]
struct Sum {
    times: u32,
    unseen: u32,
    cut: u32,
    most: usize,
    widest: f32,
    off: f32,
    lasted: f32,
}

#[derive(Debug, Default)]
pub struct Ledger {
    now: HashMap<u64, Seen>,
    sums: HashMap<(usize, String, String), Sum>,
}

impl Ledger {
    /// `of` as it is drawn at `now`, by `quads`. `pelvis`: the middle of its body.
    pub fn note(&mut self, of: &Of, quads: &[Quad], pelvis: Option<V3>, eye: V3, now: u64) {
        let s = self.now.entry(of.id).or_insert_with(|| Seen {
            name: of.name.to_owned(),
            body: of.body,
            clip: of.clip.to_owned(),
            on: of.on.to_owned(),
            began_ms: of.ms,
            first: now,
            ..Default::default()
        });
        // A trail's number serves again: of another movement, it is another.
        if of.id & TRAILS != 0 && s.clip != of.clip && of.on != "left" {
            let (id, was) = (of.id, std::mem::take(s));
            self.now.remove(&id);
            self.written(was);
            return self.note(of, quads, pelvis, eye, now);
        }
        s.last = now;
        s.pictures += 1;
        s.motes = s.motes.max(of.motes);
        s.cut |= of.full;
        let l = look(quads);
        if l.squares == 0 {
            return;
        }
        s.shown = Some((s.shown.map_or(now, |x| x.0), now));
        s.seen += 1;
        s.squares += l.squares;
        s.most = s.most.max(l.squares);
        s.wide += l.wide;
        s.widest = s.widest.max(l.wide);
        s.largest = s.largest.max(l.largest);
        s.colour = add(s.colour, l.colour);
        s.alpha += l.alpha;
        s.brightest = s.brightest.max(l.alpha);
        s.lights += l.lights;
        let far = |p: V3| length(sub(l.middle, p));
        s.off = s.off.max(of.at.map_or(0.0, far));
        s.off_body = s.off_body.max(pelvis.map_or(0.0, far));
        s.eye = if s.eye == 0.0 {
            far(eye)
        } else {
            s.eye.min(far(eye))
        };
        s.fills = s.fills.max(l.wide / far(eye).max(0.3));
        s.went += s.was.map_or(0.0, |w| length(sub(l.middle, w)));
        s.was = Some(l.middle);
    }

    /// Those that are gone are written. `all`: every one of them, whatever is still there.
    pub fn close(&mut self, now: u64, all: bool) {
        let gone: Vec<u64> = self
            .now
            .iter()
            .filter(|(_, s)| all || now.saturating_sub(s.last) > GONE_MS)
            .map(|(k, _)| *k)
            .collect();
        for id in gone {
            if let Some(s) = self.now.remove(&id) {
                self.written(s);
            }
        }
    }

    fn written(&mut self, s: Seen) {
        let sum = self
            .sums
            .entry((s.body, s.clip.clone(), s.name.clone()))
            .or_default();
        let lasted = s.shown.map_or(0.0, |(a, b)| (b - a) as f32 / 1000.0);
        sum.times += 1;
        sum.unseen += u32::from(s.seen == 0);
        sum.cut += u32::from(s.cut);
        sum.most = sum.most.max(s.most);
        (sum.widest, sum.off, sum.lasted) = (
            sum.widest.max(s.widest),
            sum.off.max(s.off),
            sum.lasted.max(lasted),
        );
        if sum.times > IN_FULL {
            return;
        }
        let n = s.seen.max(1) as f32;
        let r = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
        tracing::info!(
            who = WHO[s.body.min(3)], name = %s.name, clip = %s.clip, on = %s.on, from_ms = s.began_ms as u32, late_ms = s.shown.map_or(0, |x| x.0 - s.first), shown_s = r(lasted),
            pictures = s.pictures, seen = s.seen, squares = (s.squares as f32 / n) as u32, most = s.most, motes = s.motes, wide_m = r(s.wide / n), widest_m = r(s.widest), largest_m = r(s.largest),
            colour = %s.colour.map(|c| format!("{:.2}", c / n)).join(" "), alpha = r(s.alpha / n), brightest = r(s.brightest), light = r(s.lights as f32 / s.squares.max(1) as f32),
            off_m = r(s.off), off_body_m = r(s.off_body), went_m = r(s.went), eye_m = r(s.eye), fills = r(s.fills), cut = s.cut, odd = odd(&s), "mod menu: MEASURE, effect"
        );
    }

    /// The same effects, all their times together, then counted again from nothing.
    pub fn sums(&mut self, why: &str) {
        let r = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
        let mut all: Vec<_> = self.sums.drain().collect();
        all.sort_by(|a, b| b.1.times.cmp(&a.1.times).then_with(|| a.0.cmp(&b.0)));
        tracing::info!(
            why,
            effects = all.len(),
            times = all.iter().map(|a| a.1.times).sum::<u32>(),
            never_seen = all.iter().filter(|a| a.1.unseen == a.1.times).count(),
            cut = all.iter().map(|a| a.1.cut).sum::<u32>(),
            "mod menu: MEASURE, effects together"
        );
        for ((body, clip, name), s) in all
            .into_iter()
            .filter(|a| a.1.times > IN_FULL || a.1.unseen > 0 || a.1.cut > 0)
        {
            tracing::info!(
                who = WHO[body.min(3)],
                name,
                clip,
                times = s.times,
                unseen = s.unseen,
                cut = s.cut,
                most = s.most,
                widest_m = r(s.widest),
                off_m = r(s.off),
                shown_s = r(s.lasted),
                "mod menu: MEASURE, effects sum"
            );
        }
    }
}

pub const WHO: [&str; 4] = ["him", "other", "his_stand", "its_stand"];

/// What in it is worth a look, said in one word: the log is searched by it.
fn odd(s: &Seen) -> &'static str {
    match s {
        // Told to show and gone before a fifth of a second: the movement was cut short, there is nothing to say.
        _ if s.seen == 0 && s.last - s.first < 200 => "cut_short",
        _ if s.seen == 0 => "never_seen",
        _ if s.cut => "no_room",
        _ if s.brightest < 0.03 => "nearly_invisible",
        _ if s.fills > 3.0 => "in_the_eyes",
        _ if s.widest > 25.0 => "huge",
        _ if s.off > 6.0 && s.name != "trail" => "far_from_its_place",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(at: V3, side: f32, colour: V3, alpha: f32) -> Quad {
        let h = side * 0.5;
        let c = |x: f32, z: f32| [at[0] + x * h, at[1], at[2] + z * h];
        Quad {
            ball: None,
            hot: false,
            at: [c(-1.0, 1.0), c(1.0, 1.0), c(-1.0, -1.0), c(1.0, -1.0)],
            uv: [0.0, 0.0, 1.0, 1.0],
            colour,
            alpha: [alpha; 4],
            sprite: 0,
            blend: Blend::Add,
            anchor: None,
            body: false,
            beam: false,
        }
    }

    /// What is there is what is said: size, colour, how much it shows; what shows nothing counts for nothing.
    #[test]
    fn a_look_is_what_the_squares_are() {
        let l = look(&[
            square([0.0; 3], 2.0, [1.0, 0.0, 0.0], 0.5),
            square([0.0, 0.0, 4.0], 2.0, [0.0, 0.0, 1.0], 0.5),
            square([0.0, 0.0, 90.0], 2.0, [1.0; 3], 0.0),
        ]);
        assert_eq!((l.squares, l.lights), (2, 2));
        assert_eq!(l.middle, [0.0, 0.0, 2.0]);
        assert!(
            (l.largest - 2.0).abs() < 1e-5 && (l.wide - (4.0f32 + 36.0).sqrt()).abs() < 1e-4,
            "{l:?}"
        );
        assert!(
            (l.colour[0] - 0.5).abs() < 1e-5
                && (l.colour[2] - 0.5).abs() < 1e-5
                && (l.alpha - 0.5).abs() < 1e-5
        );
        assert_eq!(look(&[]), Look::default());
    }

    /// Followed from its first picture to its last, then one line; the fifth of its kind is only counted.
    #[test]
    fn an_effect_is_followed_to_its_end() {
        let mut l = Ledger::default();
        for n in 0..6u64 {
            let of = Of {
                id: n,
                name: "ball",
                body: 0,
                clip: "run",
                ms: 100.0,
                on: "SKEL_R_Hand",
                at: Some([0.0, 0.0, 1.0]),
                motes: 3,
                full: false,
            };
            for k in 0..10 {
                let q = if k < 2 {
                    vec![]
                } else {
                    vec![square(
                        [0.1 * k as f32, 0.0, 1.0],
                        0.3,
                        [0.2, 0.5, 1.0],
                        0.8,
                    )]
                };
                l.note(&of, &q, Some([0.0; 3]), [0.0, -4.0, 1.0], n * 1000 + k * 16);
                l.close(n * 1000 + k * 16, false);
            }
            let s = &l.now[&n];
            assert_eq!(
                (s.pictures, s.seen, s.most, s.shown),
                (10, 8, 1, Some((n * 1000 + 32, n * 1000 + 144)))
            );
            assert!((s.off - 0.9).abs() < 1e-4 && (s.went - 0.7).abs() < 1e-4 && odd(s).is_empty());
            l.close(n * 1000 + 600, false);
            assert!(l.now.is_empty());
        }
        let sum = &l.sums[&(0, "run".to_owned(), "ball".to_owned())];
        assert_eq!((sum.times, sum.unseen), (6, 0));
        l.sums("test");
        assert!(l.sums.is_empty());
    }
}
