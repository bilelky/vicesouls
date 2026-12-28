//! LOCAL (JOTARO, DIO, 15/12/2026; docs/custom/STORM_EFFECTS.md): what a movement lets out of the body that does it, as the
//! player's own files have it: the effects hung from a joint at their moment of the movement, and the trail a limb leaves
//! behind it. They go by the movement's own time: held, slowed or stopped with it.
use super::*;
use crate::clips::Skeleton;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Spot {
    Joint(usize),
    /// Metres from the pelvis: to its right, ahead, up.
    Place(V3),
}

#[derive(Clone, Debug)]
pub(super) enum Wake {
    Effect { name: String, on: Spot, aim: V3 },
    Trail { ends: [usize; 2], at: f32, until: f32, life: f32, colour: Vec<f32>, split: f32, picture: u32, blend: Blend },
}

/// `[[wake]]`: by the clip each goes with.
pub(super) fn parse(root: &toml::Table, most: u32) -> Result<HashMap<String, Vec<Wake>>, String> {
    let mut out: HashMap<String, Vec<Wake>> = HashMap::new();
    let joint = |t: &toml::Table, k: &str| t.get(k).and_then(|v| v.as_str()).and_then(|n| crate::scene::JOINTS.iter().position(|j| j.0 == n));
    for t in root.get("wake").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_table()) {
        let text = |k: &str| t.get(k).and_then(|v| v.as_str());
        let float = |k: &str| t.get(k).and_then(number).unwrap_or(0.0);
        let three = |k: &str| t.get(k).map(numbers).and_then(|v| V3::try_from(v).ok());
        let clip = text("clip").ok_or("a wake of no clip")?;
        let wake = if let Some(name) = text("effect") {
            let on = joint(t, "joint").map(Spot::Joint).or_else(|| three("place").map(Spot::Place)).ok_or_else(|| format!("{clip}: {name} hangs from nothing known"))?;
            Wake::Effect { name: name.to_owned(), on, aim: three("aim").unwrap_or([0.0, 1.0, 0.0]) }
        } else {
            let (a, b) = joint(t, "a").zip(joint(t, "b")).ok_or_else(|| format!("{clip}: a trail between no joints"))?;
            let (picture, colour) = (float("picture") as u32, t.get("colour").map(numbers).unwrap_or_default());
            if picture >= most || colour.len() != 12 {
                return Err(format!("{clip}: a trail of picture {picture} and {} colours", colour.len()));
            }
            Wake::Trail { ends: [a, b], at: float("at"), until: float("until"), life: float("life").max(1.0 / RATE), colour, split: float("split"), picture, blend: super::blend(text("blend")) }
        };
        out.entry(clip.to_owned()).or_default().push(wake);
    }
    Ok(out)
}

/// A body as it is drawn now, and where it is in its movement.
pub struct Bearer<'a> {
    /// Which of the bodies there are.
    pub id: usize,
    pub clip: &'a str,
    /// Milliseconds into it, and whether it is at its end.
    pub ms: f32,
    pub ended: bool,
    pub joints: &'a Skeleton,
    pub front: [f32; 2],
}

#[derive(Debug)]
struct Band {
    life: f32,
    split: f32,
    colour: Vec<f32>,
    picture: u32,
    blend: Blend,
    /// Which of its clip's it is, while that clip lasts.
    of: Option<usize>,
    /// Newest first: its two edges, how long ago.
    marks: VecDeque<(V3, V3, f32)>,
}

#[derive(Debug, Default)]
struct Trace {
    clip: String,
    ms: f32,
    plays: Vec<(Play, Option<(Spot, V3)>)>,
    bands: Vec<Band>,
    seen: bool,
}

/// What every body there is leaves behind it.
#[derive(Debug, Default)]
pub struct Wakes {
    /// In their order: what is drawn last is the same one at every picture.
    bodies: std::collections::BTreeMap<usize, Trace>,
    seed: u32,
}

impl Wakes {
    /// `dt`: the seconds gone by, for what outlives its movement.
    pub fn step(&mut self, library: &Library, bearers: &[Bearer], dt: f32) {
        self.bodies.values_mut().for_each(|b| b.seen = false);
        for b in bearers {
            if !b.joints[0].iter().all(|v| v.is_finite()) {
                continue;
            }
            let trace = self.bodies.entry(b.id).or_default();
            trace.seen = true;
            let its = library.wakes_of(b.clip);
            let again = trace.clip != b.clip || b.ms + 1.0 < trace.ms;
            let before = if again { 0.0 } else { trace.ms };
            if again {
                trace.leaves();
                trace.clip = b.clip.to_owned();
                for w in its {
                    if let Wake::Effect { name, on, aim } = w
                        && let Some(effect) = library.effect(name)
                    {
                        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        trace.plays.push((Play::new(&effect, self.seed), Some((*on, *aim))));
                    }
                }
            }
            trace.ms = b.ms;
            let gone = if b.ended { dt } else { ((b.ms - before) / 1000.0).max(0.0) };
            let (right, ahead) = ([b.front[1], -b.front[0], 0.0], [b.front[0], b.front[1], 0.0]);
            let about = |v: V3| add(add(mul(right, v[0]), mul(ahead, v[1])), [0.0, 0.0, v[2]]);
            for (play, spot) in &mut trace.plays {
                let Some((on, aim)) = spot else { continue };
                let at = match on {
                    Spot::Joint(j) => b.joints[*j],
                    Spot::Place(p) => add(b.joints[0], about(*p)),
                };
                // One that began long ago is caught up with, a tenth of a second at a time; no further than two seconds.
                let mut left = gone.min(2.0);
                loop {
                    play.step(left, &Places::one(at, about(*aim), 1.0));
                    left -= 0.1;
                    if left <= 0.0 {
                        break;
                    }
                }
            }
            for (i, w) in its.iter().enumerate() {
                let Wake::Trail { ends, at, until, life, colour, split, picture, blend } = w else { continue };
                let t = b.ms / 1000.0;
                let [p, q] = ends.map(|j| b.joints[j]);
                if t < *at || t > *until || b.ended || ![p, q].iter().flatten().all(|v| v.is_finite()) {
                    continue;
                }
                let band = match trace.bands.iter_mut().position(|x| x.of == Some(i)) {
                    Some(k) => &mut trace.bands[k],
                    None => {
                        trace.bands.push(Band { life: *life, split: *split, colour: colour.clone(), picture: *picture, blend: *blend, of: Some(i), marks: VecDeque::new() });
                        trace.bands.last_mut().unwrap()
                    }
                };
                if gone > 0.0 || band.marks.is_empty() {
                    band.marks.push_front((p, q, -gone));
                }
            }
            for band in &mut trace.bands {
                band.older(if band.of.is_some() { gone } else { dt });
            }
        }
        for trace in self.bodies.values_mut() {
            if !trace.seen {
                trace.leaves();
                trace.clip.clear();
                trace.bands.iter_mut().for_each(|b| b.older(dt));
            }
            for (play, _) in trace.plays.iter_mut().filter(|p| p.1.is_none()) {
                if let Some(places) = play.places {
                    play.step(dt, &places);
                }
            }
            trace.plays.retain(|(p, _)| !p.done() && p.places.is_some());
            trace.bands.retain(|b| !b.marks.is_empty());
        }
        self.bodies.retain(|_, t| t.seen || !t.plays.is_empty() || !t.bands.is_empty());
    }

    pub fn draw(&self, view: &View, out: &mut Vec<Quad>) {
        self.draw_told(view, out, &mut |_, _| {});
    }

    /// As [`Wakes::draw`], each told once its squares are there (from the first of them on), for the log.
    pub fn draw_told(&self, view: &View, out: &mut Vec<Quad>, told: &mut dyn FnMut(&ledger::Of, &[Quad])) {
        for (body, trace) in &self.bodies {
            for (play, spot) in &trace.plays {
                let from = out.len();
                play.draw(view, out);
                let on = match spot {
                    Some((Spot::Joint(j), _)) => crate::scene::JOINTS[*j].0,
                    Some((Spot::Place(_), _)) => "place",
                    None => "left",
                };
                told(&ledger::Of { id: play.id(), name: play.name(), body: *body, clip: &trace.clip, ms: trace.ms, on, at: play.at(), motes: play.motes(), full: out.len() >= MOST_QUADS }, &out[from..]);
            }
            for (i, band) in trace.bands.iter().enumerate() {
                let from = out.len();
                band.draw(out);
                // One for each of its movement's, as long as the movement lasts; let go, it goes on with its last.
                let id = ledger::TRAILS | (*body as u64) << 32 | band.of.unwrap_or(i) as u64;
                told(&ledger::Of { id, name: "trail", body: *body, clip: &trace.clip, ms: trace.ms, on: if band.of.is_some() { "limb" } else { "left" }, at: band.marks.front().map(|m| m.1), motes: band.marks.len(), full: out.len() >= MOST_QUADS }, &out[from..]);
            }
        }
    }
}

impl Trace {
    /// Its movement is over: what is out goes on by itself, what was to come does not.
    fn leaves(&mut self) {
        for (play, spot) in &mut self.plays {
            if spot.take().is_some() {
                play.finish();
            }
        }
        self.bands.iter_mut().for_each(|b| b.of = None);
    }
}

impl Band {
    fn older(&mut self, dt: f32) {
        self.marks.iter_mut().for_each(|m| m.2 += dt);
        while self.marks.back().is_some_and(|m| m.2 > self.life) {
            self.marks.pop_back();
        }
    }

    fn draw(&self, out: &mut Vec<Quad>) {
        let shade = |age: f32| -> [f32; 4] { std::array::from_fn(|i| flock::over(&self.colour, 4, i, (age / self.life).clamp(0.0, 1.0), self.split).clamp(0.0, 2.0)) };
        for (a, b) in self.marks.iter().zip(self.marks.iter().skip(1)) {
            let (x, y) = (shade(a.2), shade(b.2));
            // The end of it fades whatever its colours say: it has no edge.
            let k = |age: f32| (1.0 - age / self.life).clamp(0.0, 1.0);
            if out.len() >= MOST_QUADS {
                return;
            }
            out.push(Quad {
                // Its picture goes from one edge to the other, and down with time.
                at: [a.0, a.1, b.0, b.1],
                uv: [0.0, (a.2 / self.life).clamp(0.0, 1.0), 1.0, (b.2 / self.life).clamp(0.0, 1.0)],
                colour: std::array::from_fn(|i| (x[i] + y[i]) * 0.5),
                alpha: [x[3] * k(a.2), x[3] * k(a.2), y[3] * k(b.2), y[3] * k(b.2)],
                sprite: self.picture,
                blend: self.blend,
                anchor: None,
                body: false,
                beam: false,
                hot: false,
                ball: None,
            });
        }
    }
}

/// The pictures of another sheet put after ours.
pub(super) fn shift(wakes: &mut HashMap<String, Vec<Wake>>, first: u32) {
    for w in wakes.values_mut().flatten() {
        if let Wake::Trail { picture, .. } = w {
            *picture += first;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
version = 1
[[mesh]]
name = "m0"
facets = [[-1.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0], [0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]]
[[effect]]
name = "x_hit1"
[[effect.part]]
kind = "flock"
picture = [0]
blend = "over"
pose = "face"
life = 0.2
bursts = [0.0, 0.1]
count = 3
size = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 0.5, 0.5, 0.5]
size_split = 0.5
colour = [1.0, 0.5, 0.25, 1.0]
[[effect.part]]
kind = "flock"
picture = [0]
mesh = "m0"
pose = "along"
life = 0.5
rate = 30.0
lasts = 0.2
speed = 2.0
size = [1.0, 1.0, 1.0]
colour = [1.0, 1.0, 1.0, 1.0]
[[effect]]
name = "x_late"
[[effect.part]]
kind = "flock"
picture = [0]
life = 0.1
wait = 0.3
bursts = [0.0]
count = 1
size = [1.0, 1.0, 1.0]
colour = [1.0, 1.0, 1.0, 1.0]
[[wake]]
clip = "gk_x_rush_1"
effect = "x_late"
joint = "SKEL_R_Hand"
aim = [0.0, 1.0, 0.0]
[[wake]]
clip = "gk_x_rush_1"
a = "SKEL_R_Forearm"
b = "SKEL_R_Hand"
at = 0.1
until = 0.3
life = 0.1
colour = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]
split = 0.0
picture = 0
blend = "over"
"#;

    fn library() -> Library {
        Library::parse(FILE, crate::vfx::tests::sheet()).unwrap()
    }
    const VIEW: View = View { eye: [0.0, -5.0, 1.0], right: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0] };

    fn drawn(p: &Play) -> Vec<Quad> {
        let mut q = Vec::new();
        p.draw(&VIEW, &mut q);
        q
    }

    /// What the heaviest movements there are cost together, two fighters and their Stands: squares and milliseconds.
    #[test]
    #[ignore = "reads the player's effects: needs LARP_MOD_CHARACTERS"]
    fn the_heaviest_movements_together() {
        let lib = crate::vfx::load().expect("the characters");
        let mut all: Vec<(usize, String, usize)> = Vec::new();
        let joints: Skeleton = std::array::from_fn(|i| [0.02 * (i % 7) as f32, 0.02 * (i % 5) as f32, 1.0 + 0.02 * (i % 11) as f32]);
        let clips: Vec<String> = lib.wakes.keys().cloned().collect();
        let of = |wakes: &mut Wakes, set: &[&str], ms: f32| {
            let b: Vec<Bearer> = set.iter().enumerate().map(|(id, clip)| Bearer { id, clip, ms, ended: false, joints: &joints, front: [0.0, 1.0] }).collect();
            wakes.step(lib, &b, 1.0 / 60.0);
        };
        for clip in &clips {
            let (mut w, mut most) = (Wakes::default(), (0, 0));
            for n in 0..90 {
                of(&mut w, &[clip], n as f32 * 16.7);
                let mut q = Vec::new();
                w.draw(&VIEW, &mut q);
                most = most.max((q.len(), n));
            }
            all.push((most.0, clip.clone(), most.1));
        }
        all.sort_by(|a, b| b.cmp(a));
        all.iter().take(12).for_each(|a| println!("{:6} {} at {}", a.0, a.1, a.2));
        let set: Vec<&str> = all.iter().take(4).map(|a| a.1.as_str()).collect();
        let (mut w, mut worst) = (Wakes::default(), ([0.0f64; 4], 0));
        for n in 0..90 {
            let mut t = [0.0; 4];
            let mut timed = |k: usize, f: &mut dyn FnMut()| {
                let from = std::time::Instant::now();
                f();
                t[k] = from.elapsed().as_secs_f64() * 1e3;
            };
            let mut q = Vec::new();
            timed(0, &mut || of(&mut w, &set, n as f32 * 16.7));
            timed(1, &mut || w.draw(&VIEW, &mut q));
            timed(2, &mut || crate::vfx::temper(&mut q, VIEW.eye));
            timed(3, &mut || crate::vfx::sort(&mut q, VIEW.eye));
            if t.iter().sum::<f64>() > worst.0.iter().sum::<f64>() {
                worst = (t, q.len());
            }
        }
        println!("four at once: {} squares, step {:.2} draw {:.2} temper {:.2} sort {:.2} ms", worst.1, worst.0[0], worst.0[1], worst.0[2], worst.0[3]);
    }

    /// So many at each of its times, as large as its three sizes say, and a mesh has all its facets, along its way.
    #[test]
    fn a_flock_lets_out_what_its_file_says() {
        let l = library();
        let mut p = Play::once(&l.effect("x_hit1").unwrap(), 3, 1.0);
        let at = Places::one([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 1.0);
        p.step(0.001, &at);
        let faces = |q: &[Quad]| q.iter().filter(|q| q.colour[1] == 0.5).copied().collect::<Vec<_>>();
        assert_eq!(faces(&drawn(&p)).len(), 3);
        let wide = |q: &Quad| length(sub(q.at[1], q.at[0]));
        assert!((wide(&faces(&drawn(&p))[0]) - 1.0).abs() < 0.05);
        (0..10).for_each(|_| p.step(0.01, &at));
        let now = faces(&drawn(&p));
        assert_eq!(now.len(), 6, "the second burst");
        assert!(now.iter().any(|q| (wide(q) - 2.0).abs() < 0.1), "its middle size");
        (0..15).for_each(|_| p.step(0.01, &at));
        let meshes: Vec<_> = drawn(&p).into_iter().filter(|q| q.colour[1] == 1.0).collect();
        assert!(meshes.len() >= 10 && meshes.len() <= 12 && meshes.len().is_multiple_of(2), "30 a second for 0.2 seconds, two facets each: {}", meshes.len());
        // Their long side goes where they go: ahead.
        let along = sub(meshes[0].at[2], meshes[0].at[0]);
        assert!(along[1] > 0.9 && along[0].abs() + along[2].abs() < 1e-3, "{along:?}");
        (0..100).for_each(|_| p.step(0.01, &at));
        assert!(p.done() && drawn(&p).is_empty());
    }

    /// What he has in hand is there once, goes where the hand goes, turned as he is, and is gone with the movement.
    #[test]
    fn what_is_held_goes_with_the_hand() {
        let file = format!("{FILE}\n[[effect]]\nname = \"x_ball\"\n[[effect.part]]\nkind = \"flock\"\npicture = [0]\nmesh = \"m0\"\npose = \"along\"\nheld = true\nlife = 60.0\nbursts = [0.0]\ncount = 1\nsize = [1.0, 1.0, 1.0]\ncolour = [1.0, 1.0, 1.0, 1.0]\n");
        let l = Library::parse(&file, crate::vfx::tests::sheet()).unwrap();
        let mut p = Play::new(&l.effect("x_ball").unwrap(), 3);
        p.step(0.0, &Places::one([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 1.0));
        let first = drawn(&p);
        for k in 1..6 {
            p.step(0.1, &Places::one([k as f32, 0.0, 1.0], [0.0, 1.0, 0.0], 1.0));
        }
        let then = drawn(&p);
        assert_eq!((first.len(), then.len()), (2, 2), "one ball");
        assert!((then[0].at[0][0] - first[0].at[0][0] - 5.0).abs() < 1e-3, "with the hand");
        // Facing ahead, what is to its right is to the right.
        assert!(first.iter().flat_map(|q| q.at).any(|v| v[0] > 0.9));
        p.finish();
        p.step(0.01, &Places::one([5.0, 0.0, 1.0], [0.0, 1.0, 0.0], 1.0));
        assert!(p.done() && drawn(&p).is_empty());
    }

    /// By the movement's own time: nothing while it is held, nothing more to come once it has given way to another.
    #[test]
    fn a_wake_follows_its_movement() {
        let l = library();
        let hand = crate::scene::JOINTS.iter().position(|j| j.0 == "SKEL_R_Hand").unwrap();
        let mut joints: Skeleton = [[0.0, 0.0, 1.0]; crate::scene::JOINTS.len()];
        let count = |w: &Wakes| {
            let mut q = Vec::new();
            w.draw(&VIEW, &mut q);
            q
        };
        let mut w = Wakes::default();
        let mut go = |w: &mut Wakes, clip: &str, ms: f32| {
            joints[hand] = [ms / 1000.0, 0.5, 1.2];
            w.step(&l, &[Bearer { id: 0, clip, ms, ended: false, joints: &joints, front: [0.0, 1.0] }], 0.016);
        };
        (0..=6).for_each(|i| go(&mut w, "gk_x_rush_1", i as f32 * 15.0));
        assert!(count(&w).is_empty(), "before its time");
        (7..=13).for_each(|i| go(&mut w, "gk_x_rush_1", i as f32 * 15.0));
        let trail = count(&w).len();
        assert!((4..=7).contains(&trail), "{trail}");
        (0..50).for_each(|_| go(&mut w, "gk_x_rush_1", 195.0));
        assert_eq!(count(&w).len(), trail, "time stands still: so does it");
        (14..=21).for_each(|i| go(&mut w, "gk_x_rush_1", i as f32 * 15.0));
        let q = count(&w);
        let on_hand = q.iter().find(|q| q.anchor.is_some()).expect("the effect at 0.3 s");
        assert!((on_hand.anchor.unwrap()[0] - 0.3).abs() < 0.02, "{:?}", on_hand.anchor);
        // Cut short at its beginning: what was to come does not.
        let mut w = Wakes::default();
        go(&mut w, "gk_x_rush_1", 0.0);
        (0..60).for_each(|i| go(&mut w, "gk_x_guard", i as f32 * 15.0));
        assert!(count(&w).is_empty() && w.bodies.values().all(|b| b.plays.is_empty()));
        // Nobody is there any more: what is left goes by itself.
        let mut w = Wakes::default();
        (0..=13).for_each(|i| go(&mut w, "gk_x_rush_1", i as f32 * 15.0));
        (0..30).for_each(|_| w.step(&l, &[], 0.016));
        assert!(w.bodies.is_empty());
    }
}
