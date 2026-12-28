//! LOCAL (GOKU, 12/12/2026): our player of layered effects. An effect is a list of parts (particles, flat planes,
//! glows, ribbons, lightning, keyed cards, fans and bursts of rays), each with its picture, its tracks over time, the
//! event that starts it and the one that ends it, and the place of the character it hangs from. It is described by a
//! text file of the player's (`bt3.toml`, with its pictures `bt3.vspr`, written by `tools/providers/bt3_effects.py`
//! from his own game's files; docs/custom/BT3_EFFETS.md), so nothing of a character is written here. Every part ends
//! up as textured squares in the world ([`Quad`]), which the in-scene drawing sends to the card in one go.
//!
//! Metres, seconds and turns. The simulation runs in the file's own axes (y down, the z axis along what is aimed at)
//! and the squares come out in the title's (z up).

use std::collections::{HashMap, VecDeque};
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use crate::sprites::Sheet;

mod flock;
pub mod ledger;
mod wake;
pub use wake::{Bearer, Wakes};

pub type V3 = [f32; 3];

/// Steps a second of what changes in steps (flicker, jitter, the pictures of a sheet).
const RATE: f32 = 30.0;
/// The squares of one picture at most, and the particles of one part. Two fighters with their Stands let out nearly nine
/// thousand together (`the_heaviest_movements_together`); at three thousand, what was drawn last was not there (NARUTO's
/// ball in a battle, the player's session of 17/12). The Rasengan whole, as its source has it, is nearly seven thousand, and
/// the RASEN RENGAN has two (18/12): 24 000, 2.7 MB a recording.
pub const MOST_QUADS: usize = 24_000;
const MOST_PARTICLES: usize = 140;
const MOST_CHAINS: usize = 10;

/// How a square meets what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// Painted over it.
    Over,
    /// Its light added.
    Add,
    /// Its light taken away.
    Under,
}

/// One textured square of the world: corners (u0 v0), (u1 v0), (u0 v1), (u1 v1), an alpha each, one colour (1: the
/// picture as it is). `anchor`: the point whose depth the whole square takes (a sprite does not cut into the ground).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub at: [V3; 4],
    pub uv: [f32; 4],
    pub colour: [f32; 3],
    pub alpha: [f32; 4],
    pub sprite: u32,
    pub blend: Blend,
    pub anchor: Option<V3>,
    /// One of the layers a great ball is made of (SUPER SPIRIT BOMB): a thing that is there, not a flash. It hides some of
    /// what is behind it, and [`temper`] leaves it its light.
    pub body: bool,
    /// One of the beam itself: whatever lights up round it, it is never put out.
    pub beam: bool,
    /// Drawn as the light it is (28/12, NARUTO, HOKAGE and SASUKE): round, so that the ground does not cut it along a line, its
    /// heart brighter than the screen's white, and lighting what stands round it ([`lights`]).
    pub hot: bool,
    /// One facet of a picture that faces the eye: the picture's middle and a point of its rim. Its depth stays its own.
    pub ball: Option<[V3; 2]>,
}

/// The floats of a [`Quad`] as the card reads it.
pub const QUAD_FLOATS: usize = 28;

impl Quad {
    pub fn floats(&self) -> [f32; QUAD_FLOATS] {
        let mut f = [0f32; QUAD_FLOATS];
        for (k, p) in self.at.iter().enumerate() {
            f[k * 3..k * 3 + 3].copy_from_slice(p);
        }
        f[12..16].copy_from_slice(&self.uv);
        f[16..19].copy_from_slice(&self.colour);
        f[19..23].copy_from_slice(&self.alpha);
        f[23] = self.sprite as f32;
        f[24] = self.blend as u8 as f32 + if self.anchor.is_some() { 4.0 } else { 0.0 } + if self.body { 8.0 } else { 0.0 } + if self.hot { 16.0 } else { 0.0 };
        f[25..28].copy_from_slice(&self.anchor.or(self.ball.map(|b| b[0])).unwrap_or([0.0; 3]));
        // How wide it is, after the point of the number above (1/1024 for a metre).
        if let (None, Some([middle, rim])) = (self.anchor, self.ball) {
            f[24] += (length(sub(rim, middle)) / 1024.0).clamp(0.0, 0.99);
        }
        f
    }
}

/// The camera the squares are turned to (the title's axes).
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: V3,
    pub right: V3,
    pub up: V3,
}

// Vectors, and the file's axes against the title's.

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}
fn unit(a: V3, or: V3) -> V3 {
    let n = length(a);
    if n > 1e-6 && n.is_finite() { mul(a, 1.0 / n) } else { or }
}
fn into_file(a: V3) -> V3 {
    [a[0], -a[2], a[1]]
}
fn into_world(a: V3) -> V3 {
    [a[0], a[2], -a[1]]
}
const UP: V3 = [0.0, -1.0, 0.0];

/// A rotation, as where the three axes go.
type Frame = [V3; 3];
const STILL: Frame = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn turned(f: &Frame, v: V3) -> V3 {
    add(add(mul(f[0], v[0]), mul(f[1], v[1])), mul(f[2], v[2]))
}
/// The frame whose z axis is `to`, its x axis level.
fn towards(to: V3) -> Frame {
    let z = unit(to, [0.0, 0.0, 1.0]);
    let x = unit(cross([0.0, 1.0, 0.0], z), [1.0, 0.0, 0.0]);
    [x, cross(z, x), z]
}
fn around(axis: usize, turns: f32, v: V3) -> V3 {
    let (s, c) = (turns * TAU).sin_cos();
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut out = v;
    out[a] = v[a] * c - v[b] * s;
    out[b] = v[a] * s + v[b] * c;
    out
}

/// Dice of our own: the same effect plays the same from the same seed.
#[derive(Clone, Debug)]
struct Dice(u32);

impl Dice {
    fn new(seed: u32) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9) | 1)
    }
    /// 0 to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_215.0
    }
    fn heads(&mut self) -> bool {
        self.roll() < 0.5
    }
    /// -1 to 1, most often near 0.
    fn both(&mut self) -> f32 {
        self.roll() - self.roll()
    }
}

// What the file says.

/// A value over the life of what it moves: one key, or three.
#[derive(Clone, Debug, Default)]
struct Track(Vec<f32>);

impl Track {
    /// Value `i` of `stages` at key `k` (0 to 2).
    fn at(&self, k: f32, i: usize, stages: usize) -> f32 {
        let v = &self.0;
        if v.len() < stages {
            return 0.0;
        }
        if v.len() < 3 * stages {
            return v[i];
        }
        let (n, f) = if k >= 1.0 { (1, (k - 1.0).min(1.0)) } else { (0, k.max(0.0)) };
        let (a, b) = (v[n * stages + i], v[(n + 1) * stages + i]);
        a + (b - a) * f
    }
    fn one(&self, k: f32) -> f32 {
        self.at(k, 0, 1)
    }
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Particles,
    Planes,
    Glow,
    Ribbon,
    Bolts,
    Cards,
    Fan,
    Burst,
    /// A ball of lightning: shells of one round picture, each turned its own way, coming and going.
    Ball,
    /// An emitter of a Storm file ([`flock`]).
    Flock,
}

/// What happens to an effect, in the order of the file's own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    /// The shot leaves; the charge reaches its peak.
    Fire,
    /// The shot ends.
    Stop,
    /// What was thrown lands.
    Land,
    /// The beam has a head.
    Touch,
    End,
    Never,
}

impl Event {
    fn parse(s: &str) -> Option<Event> {
        Some(match s {
            "start" => Event::Start,
            "fire" => Event::Fire,
            "stop" => Event::Stop,
            "land" => Event::Land,
            "touch" => Event::Touch,
            "end" => Event::End,
            "never" => Event::Never,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Key {
    at: f32,
    place: V3,
    turn: V3,
    scale: V3,
    colour: [f32; 4],
}

#[derive(Clone, Debug)]
struct Card {
    picture: u32,
    blend: Blend,
    speed: f32,
    length: f32,
    facing: bool,
    turning: bool,
    /// Its picture is a quarter of what is seen, the middle at its last corner: drawn four times.
    four: bool,
    shake: [f32; 2],
    grid: [u32; 2],
    cell: f32,
    any_cell: bool,
    /// The key it goes back from, the one it goes back to, how many times (under 0: for ever).
    again: Option<(usize, usize, i32)>,
    keys: Vec<Key>,
}

#[derive(Clone, Debug)]
struct Part {
    kind: Kind,
    on: Event,
    until: Option<Event>,
    node: usize,
    way: u8,
    picture: Vec<u32>,
    blend: Blend,
    exact: bool,
    front: bool,
    wait: f32,
    hold: f32,
    linger: f32,
    lasts: f32,
    ahead: f32,
    ahead_end: f32,
    spread: f32,
    links: usize,
    size: Vec<f32>,
    keys: [f32; 2],
    grid: [u32; 2],
    cell: f32,
    shape: u8,
    flags: Vec<String>,
    tracks: HashMap<&'static str, Track>,
    cards: Vec<Card>,
    loops: bool,
    rays: Vec<Vec<f32>>,
    flock: Option<flock::Flock>,
}

impl Part {
    fn track(&self, name: &'static str) -> &Track {
        static NONE: Track = Track(Vec::new());
        self.tracks.get(name).unwrap_or(&NONE)
    }
    fn is(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f == flag)
    }
    /// Which key (0 to 2) `t` seconds after it began.
    fn key(&self, t: f32) -> f32 {
        let [time, split] = self.keys;
        if time <= 0.0 {
            return 2.0;
        }
        let first = time * split.clamp(0.0, 1.0);
        if t < first { t / first } else if t < time { 1.0 + (t - first) / (time - first).max(1e-4) } else { 2.0 }
    }
    fn size(&self, t: f32) -> f32 {
        let s = |k: usize| self.size.get(k).copied().unwrap_or(0.0);
        let (time, step) = (s(3), s(5));
        if time > 0.0 {
            let first = time * s(4);
            return if t < first {
                s(0) + (s(1) - s(0)) * t / first
            } else if t < time {
                s(1) + (s(2) - s(1)) * (t - first) / (time - first).max(1e-4)
            } else {
                s(2)
            }
            .max(0.0);
        }
        let v = s(0) + step * t;
        if s(2) != 0.0 && step > 0.0 { v.min(s(2)) } else if step < 0.0 { v.max(s(2)).max(0.0) } else { v }
    }
}

#[derive(Debug)]
pub struct Effect {
    name: String,
    parts: Vec<Part>,
}

impl Effect {
    /// Whether `event` begins anything in it.
    pub fn has(&self, event: Event) -> bool {
        self.parts.iter().any(|p| p.on == event)
    }

    /// Whether `part` is a layer of the great ball this effect is: the ball itself, the glow in it and the cards round it,
    /// as long as it is gathered, thrown or held.
    fn body(&self, part: &Part) -> bool {
        matches!(part.kind, Kind::Ball | Kind::Glow | Kind::Cards) && matches!(part.on, Event::Start | Event::Fire) && self.parts.iter().any(|p| p.kind == Kind::Ball)
    }
}

/// The flames round a character, in the file's own order of numbers.
#[derive(Debug, Default)]
pub struct AuraKit {
    numbers: Vec<f32>,
    /// For the two kinds of flame picture: the four corners' x, the near edge's z and the far edge's.
    corner: Vec<[f32; 6]>,
    colour: Vec<[f32; 4]>,
    picture: Vec<Vec<u32>>,
    /// The tall flames of a dash, in the same colours; the lightning's band and its sheet of four sparks.
    dash: Vec<Vec<u32>>,
    bolt: Vec<u32>,
}

/// What the file and its pictures hold.
pub struct Library {
    effects: HashMap<String, Arc<Effect>>,
    /// What a clip lets out of the body that plays it.
    wakes: HashMap<String, Vec<wake::Wake>>,
    pub aura: Arc<AuraKit>,
    pub sheet: Sheet,
}

const TRACKS: &[&str] = & [
    "every", "life", "life_more", "middle", "drift", "drift_kind", "fall", "radius", "radius_more", "ring", "ring_more", "along", "cone", "cone_from", "around",
    "around_more", "ahead", "ahead_more", "flatten", "fade_in", "fade_out", "roll", "roll_more", "spin", "spin_more", "spin_after", "spin_after_more",
    "speed", "speed_more", "width", "width_more", "height", "height_more", "width_pulse", "height_pulse", "turn", "colour", "colour_more", "colour_end",
    "colour_end_more", "tint_pulse", "count", "count_more", "fades", "half", "grow", "grow_more", "pace", "pace_more", "step", "x", "x_more", "y", "y_more",
    "z", "z_more", "turn_more", "width2", "slide", "colour2", "pitch", "pitch_more", "yaw", "yaw_more", "nodes", "from_r", "from_r_more", "to_r", "to_r_more",
    "jitter", "bend_pitch", "bend_pitch_more", "bend_yaw", "bend_yaw_more", "wide", "inner",
];
const MORE_TRACKS: &[&str] =
    &["scatter", "last_at", "last_width", "last_alpha", "move", "move_more", "crawl_pitch", "crawl_pitch_more", "crawl_yaw", "crawl_yaw_more", "shrink", "grow_by"];

fn number(v: &toml::Value) -> Option<f32> {
    v.as_float().map(|f| f as f32).or_else(|| v.as_integer().map(|i| i as f32)).filter(|f| f.is_finite())
}
fn numbers(v: &toml::Value) -> Vec<f32> {
    match v.as_array() {
        Some(a) => a.iter().filter_map(number).collect(),
        None => number(v).into_iter().collect(),
    }
}
fn blend(s: Option<&str>) -> Blend {
    match s {
        Some("over") => Blend::Over,
        Some("under") => Blend::Under,
        _ => Blend::Add,
    }
}

impl Library {
    /// The text and its sheet, every picture it names checked against the sheet.
    pub fn parse(text: &str, sheet: Sheet) -> Result<Library, String> {
        let root: toml::Table = text.parse().map_err(|e: toml::de::Error| e.message().to_string())?;
        if root.get("version").and_then(|v| v.as_integer()) != Some(1) {
            return Err("not version 1".into());
        }
        let most = sheet.count();
        let mut meshes = HashMap::new();
        for m in root.get("mesh").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_table()) {
            let Some(name) = m.get("name").and_then(|v| v.as_str()) else { continue };
            let facets: Vec<flock::Facet> = m.get("facets").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|f| numbers(f).try_into().ok()).collect();
            meshes.insert(name.to_owned(), Arc::new(facets));
        }
        let mut effects = HashMap::new();
        for e in root.get("effect").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_table()) {
            let Some(name) = e.get("name").and_then(|v| v.as_str()) else { continue };
            let mut parts = Vec::new();
            for p in e.get("part").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_table()) {
                parts.push(part(p, most, &meshes).map_err(|err| format!("{name}: {err}"))?);
            }
            effects.insert(name.to_string(), Arc::new(Effect { name: name.to_owned(), parts }));
        }
        let mut aura = AuraKit::default();
        if let Some(t) = root.get("aura").and_then(|v| v.as_table()) {
            let rows = |k: &str| t.get(k).and_then(|v| v.as_array()).into_iter().flatten().map(numbers).collect::<Vec<_>>();
            aura.numbers = t.get("numbers").map(numbers).unwrap_or_default();
            aura.corner = rows("corner").iter().filter_map(|r| r.as_slice().try_into().ok()).collect();
            aura.colour = rows("colour").iter().filter_map(|r| r.as_slice().try_into().ok()).collect();
            let pictures = |r: &[f32]| r.iter().map(|n| *n as u32).filter(|n| *n < most).collect::<Vec<_>>();
            aura.picture = rows("picture").iter().map(|r| pictures(r)).collect();
            aura.dash = rows("dash").iter().map(|r| pictures(r)).collect();
            aura.bolt = t.get("bolt").map(|v| pictures(&numbers(v))).unwrap_or_default();
        }
        Ok(Library { effects, wakes: wake::parse(&root, most)?, aura: Arc::new(aura), sheet })
    }

    /// Another fighter's effects with these. What both have (the impacts, the aura's kit) is the same: this one's.
    fn join(&mut self, mut other: Library) {
        let first = self.sheet.join(&other.sheet);
        wake::shift(&mut other.wakes, first);
        self.wakes.extend(other.wakes);
        for (name, mut effect) in other.effects {
            if self.effects.contains_key(&name) {
                continue;
            }
            for p in Arc::get_mut(&mut effect).into_iter().flat_map(|e| &mut e.parts) {
                p.picture.iter_mut().chain(p.cards.iter_mut().map(|c| &mut c.picture)).for_each(|n| *n += first);
            }
            self.effects.insert(name, effect);
        }
    }

    pub fn effect(&self, name: &str) -> Option<Arc<Effect>> {
        self.effects.get(name).cloned()
    }
    /// What `clip` lets out, under its own name or that of the clip it is another name of.
    fn wakes_of(&self, clip: &str) -> &[wake::Wake] {
        self.wakes.get(clip).or_else(|| self.wakes.get(crate::clips::alias(clip)?)).map_or(&[], |v| v)
    }
    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.effects.keys()
    }
}

fn part(p: &toml::Table, most: u32, meshes: &HashMap<String, Arc<Vec<flock::Facet>>>) -> Result<Part, String> {
    let text = |k: &str| p.get(k).and_then(|v| v.as_str());
    let float = |k: &str| p.get(k).and_then(number).unwrap_or(0.0);
    let kind = match text("kind") {
        Some("particles") => Kind::Particles,
        Some("planes") => Kind::Planes,
        Some("glow") => Kind::Glow,
        Some("ribbon") => Kind::Ribbon,
        Some("bolts") => Kind::Bolts,
        Some("cards") => Kind::Cards,
        Some("fan") => Kind::Fan,
        Some("burst") => Kind::Burst,
        Some("ball") => Kind::Ball,
        Some("flock") => Kind::Flock,
        other => return Err(format!("a part of kind {other:?}")),
    };
    let picture: Vec<u32> = p.get("picture").map(numbers).unwrap_or_default().iter().map(|n| *n as u32).collect();
    if picture.iter().any(|n| *n >= most) || (picture.is_empty() && !matches!(kind, Kind::Cards | Kind::Burst)) {
        return Err(format!("picture {picture:?} of {most}"));
    }
    let pair = |k: &str, or: [f32; 2]| p.get(k).map(numbers).and_then(|v| v.try_into().ok()).unwrap_or(or);
    let grid = |t: &toml::Table| -> [u32; 2] {
        t.get("grid").map(numbers).filter(|v| v.len() == 2).map_or([1, 1], |v| [(v[0] as u32).clamp(1, 16), (v[1] as u32).clamp(1, 16)])
    };
    let mut tracks = HashMap::new();
    let mut flags = Vec::new();
    for (k, v) in p {
        if v.as_bool() == Some(true) {
            flags.push(k.clone());
        }
        // Lightning grows so many links a second: its own word, `grow` being the planes' three stages.
        let name = if kind == Kind::Bolts && k == "grow" { "grow_by" } else { k.as_str() };
        if let Some(name) = TRACKS.iter().chain(MORE_TRACKS).find(|t| **t == name) {
            tracks.insert(*name, Track(numbers(v)));
        }
    }
    for (k, v) in [("keep", "world"), ("keep", "follow"), ("from", "ring"), ("from", "disc"), ("tint", "always"), ("tint", "never")] {
        if text(k) == Some(v) {
            flags.push(v.to_string());
        }
    }
    let mut cards = Vec::new();
    for l in p.get("layers").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_table()) {
        let f = |k: &str| l.get(k).and_then(number).unwrap_or(0.0);
        let on = |k: &str| l.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let picture = f("picture") as u32;
        if picture >= most {
            return Err(format!("picture {picture} of {most}"));
        }
        let keys: Vec<Key> = l
            .get("keys")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .map(numbers)
            .filter(|k| k.len() == 14)
            .map(|k| Key { at: k[0], place: [k[1], k[2], k[3]], turn: [k[4], k[5], k[6]], scale: [k[7], k[8], k[9]], colour: [k[10], k[11], k[12], k[13]] })
            .collect();
        let again = l.get("again").map(numbers).filter(|v| v.len() == 3).map(|v| (v[0] as usize, v[1] as usize, v[2] as i32)).filter(|(from, to, _)| from >= to && *from < keys.len());
        let shake = l.get("shake").map(numbers).and_then(|v| v.try_into().ok()).unwrap_or([0.0; 2]);
        cards.push(Card {
            picture,
            blend: blend(l.get("blend").and_then(|v| v.as_str())),
            speed: f("speed"),
            length: f("length"),
            facing: on("facing"),
            turning: on("turning"),
            four: on("four"),
            shake,
            grid: grid(l),
            cell: f("cell"),
            any_cell: on("any_cell"),
            again,
            keys,
        });
    }
    Ok(Part {
        kind,
        on: text("on").and_then(Event::parse).unwrap_or(Event::Start),
        until: text("until").and_then(Event::parse).filter(|e| *e != Event::Start),
        node: (float("node") as usize).min(NODES - 1),
        way: match text("way") {
            Some("back") => 1,
            Some("up_side") => 2,
            Some("down_side") => 3,
            Some("up") => 4,
            Some("down") => 5,
            _ => 0,
        },
        picture,
        blend: blend(text("blend")),
        exact: p.get("exact").and_then(|v| v.as_bool()).unwrap_or(false),
        front: p.get("front").and_then(|v| v.as_bool()).unwrap_or(false),
        wait: float("wait"),
        hold: float("hold"),
        linger: float("linger"),
        lasts: float("lasts"),
        ahead: float("ahead_by"),
        ahead_end: float("ahead_end"),
        spread: float("spread"),
        links: float("links") as usize,
        size: p.get("size").map(numbers).filter(|s| !s.is_empty()).unwrap_or_else(|| vec![1.0]),
        keys: pair("keys", [0.0, 0.0]),
        grid: grid(p),
        cell: float("cell"),
        shape: match text("shape") {
            Some("square" | "trail" | "crawl") => 1,
            Some("flat" | "trail_ends" | "fan") => 2,
            _ => 0,
        },
        flags,
        tracks,
        cards,
        loops: p.get("loop").and_then(|v| v.as_bool()).unwrap_or(false),
        rays: p.get("rays").and_then(|v| v.as_array()).into_iter().flatten().map(numbers).filter(|r| r.len() == RAY).collect(),
        flock: if kind == Kind::Flock { Some(flock::Flock::parse(p, meshes)?) } else { None },
    })
}

/// The numbers of one ray of a fan: three keys of (height, half width, colour), the two ranges its width flickers
/// between and how fast, the two ends of its tint and how fast, its angle, its turning, its keys' time and split, when
/// it shows.
const RAY: usize = 35;

// What is playing.

/// The places an effect hangs from: 0 the hands as they gather (the character's middle for what surrounds him), 1
/// where the shot leaves, 2 and 3 what is struck, 4 and 5 the head of the beam or the ball, 6 the opponent.
pub const NODES: usize = 8;

/// Where those places are now (the title's axes), what is aimed at, and the scale (1: as it is in the file).
#[derive(Clone, Copy, Debug)]
pub struct Places {
    pub at: [V3; NODES],
    pub aim: V3,
    pub scale: f32,
}

impl Places {
    /// All of them at one point.
    pub fn one(at: V3, aim: V3, scale: f32) -> Places {
        Places { at: [at; NODES], aim, scale }
    }
}

#[derive(Clone, Debug)]
struct Bit {
    age: f32,
    life: f32,
    split: f32,
    axis: V3,
    travel: V3,
    origin: V3,
    base: Option<V3>,
    pull: V3,
    speed: V3,
    width: V3,
    height: V3,
    roll: f32,
    spin: f32,
    spin_after: f32,
    from: [f32; 4],
    to: [f32; 4],
    fade_in: f32,
    fade_out: f32,
    beat: [f32; 2],
    frame: f32,
    turn: V3,
    spins: V3,
}

#[derive(Clone, Debug)]
struct Chain {
    age: f32,
    life: f32,
    fade_in: f32,
    fade_out: f32,
    shown: f32,
    from: [f32; 4],
    to: [f32; 4],
    tinted: bool,
    /// Of each link: its place, its width, how far it strays.
    links: Vec<(V3, f32, f32)>,
    stray: Vec<V3>,
    drift: V3,
    at: V3,
    crawl: [f32; 4],
}

#[derive(Clone, Debug, Default)]
struct Running {
    begun: bool,
    /// Seconds since it was asked for (its wait included).
    age: f32,
    stop: Option<f32>,
    over: bool,
    shift: V3,
    due: f32,
    tick: f32,
    roll: f32,
    turns: V3,
    slot: usize,
    slots: [[f32; 2]; 4],
    bits: Vec<Bit>,
    chains: Vec<Chain>,
    motes: Vec<flock::Mote>,
    trail: VecDeque<V3>,
    flick: u32,
    glow_turn: [f32; 2],
    mirrored: bool,
    /// Where it was last frame (its trail).
    last: V3,
}

/// An effect being played.
#[derive(Clone, Debug)]
pub struct Play {
    /// Which it is among all those there have been, for the log.
    id: u64,
    effect: Arc<Effect>,
    parts: Vec<Running>,
    dice: Dice,
    age: f32,
    /// When it ends by itself.
    auto: Option<f32>,
    closed: bool,
    /// What was already signalled (bits).
    told: u8,
    places: Option<Places>,
    /// Its light, 1 as it is in the file.
    pub strength: f32,
}

fn wave(low: f32, high: f32, time: f32, t: f32) -> f32 {
    if time <= 0.0 {
        return 1.0;
    }
    let x = (t / time).rem_euclid(2.0);
    low + (high - low) * if x < 1.0 { x } else { 2.0 - x }
}

impl Play {
    pub fn new(effect: &Arc<Effect>, seed: u32) -> Play {
        let mut play = Play::still(effect, seed);
        play.signal(Event::Start);
        play
    }

    /// Only what `event` begins in it, for `seconds`: the effects of the blows are so many moments of a few assemblies.
    pub fn moment(effect: &Arc<Effect>, event: Event, seed: u32, seconds: f32) -> Play {
        let mut play = Play::still(effect, seed);
        play.auto = Some(seconds);
        play.signal(event);
        play
    }

    fn still(effect: &Arc<Effect>, seed: u32) -> Play {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Play {
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            effect: effect.clone(),
            parts: vec![Running::default(); effect.parts.len()],
            dice: Dice::new(seed ^ 0x5bd1),
            age: 0.0,
            auto: None,
            closed: false,
            told: 0,
            places: None,
            strength: 1.0,
        }
    }

    /// One that ends by itself after `seconds`.
    pub fn once(effect: &Arc<Effect>, seed: u32, seconds: f32) -> Play {
        Play { auto: Some(seconds), ..Play::new(effect, seed) }
    }

    /// Something happened (once: told again it changes nothing).
    pub fn signal(&mut self, event: Event) {
        let bit = 1u8 << event as u8;
        if self.told & bit != 0 && event != Event::End {
            return;
        }
        self.told |= bit;
        for k in 0..self.parts.len() {
            let part = &self.effect.parts[k];
            let run = &mut self.parts[k];
            let before = run.begun;
            if part.on == event && !run.begun && !(self.closed && event != Event::End) {
                run.begun = true;
                run.slots = std::array::from_fn(|_| [self.dice.roll(), self.dice.roll()]);
                let more = part.track("turn_more");
                run.glow_turn = [more.at(0.0, 0, 2) * self.dice.both(), more.at(0.0, 1, 2) * self.dice.both()];
                run.mirrored = part.is("mirror") && self.dice.heads();
                run.turns = std::array::from_fn(|a| part.track("turn").at(0.0, 4 * a, 12) + part.track("turn").at(0.0, 4 * a + 1, 12) * self.dice.roll());
            }
            // What begins and ends on the same event is shown once, whole.
            if before && run.stop.is_none() && part.until == Some(event) {
                run.stop = Some(run.age);
            }
        }
    }

    /// Asks for the end: what keeps going fades, nothing new begins but what closes it.
    pub fn finish(&mut self) {
        if self.closed {
            return;
        }
        self.signal(Event::Stop);
        self.closed = true;
        self.signal(Event::End);
        for (part, run) in self.effect.parts.iter().zip(&mut self.parts) {
            if run.begun && run.stop.is_none() && part.on != Event::End {
                run.stop = Some(run.age);
            }
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// The effect's own name in the file.
    pub fn name(&self) -> &str {
        &self.effect.name
    }

    /// Where it hangs.
    pub fn at(&self) -> Option<V3> {
        self.places.map(|p| p.at[0])
    }

    /// The particles there are of it now.
    pub fn motes(&self) -> usize {
        self.parts.iter().map(|r| r.motes.len()).sum()
    }

    pub fn finishing(&self) -> bool {
        self.closed
    }

    /// Nothing left of it.
    pub fn done(&self) -> bool {
        self.closed && self.parts.iter().all(|r| !r.begun || r.over)
    }

    pub fn age(&self) -> f32 {
        self.age
    }

    /// Moves it on by `dt` seconds, with its places where they are now.
    pub fn step(&mut self, dt: f32, places: &Places) {
        let dt = dt.clamp(0.0, 0.1);
        self.age += dt;
        self.places = Some(*places);
        if self.auto.is_some_and(|t| self.age >= t) {
            self.finish();
        }
        let aim = unit(into_file(places.aim), [0.0, 0.0, 1.0]);
        let effect = self.effect.clone();
        for (part, run) in effect.parts.iter().zip(&mut self.parts) {
            if !run.begun || run.over {
                continue;
            }
            run.age += dt;
            let t = run.age - part.wait;
            if t < 0.0 {
                // Stopped before it showed.
                run.over = run.stop.is_some();
                continue;
            }
            if part.lasts > 0.0 && t >= part.lasts && run.stop.is_none() {
                run.stop = Some(run.age);
            }
            let live = run.stop.is_none_or(|s| run.age < s + part.hold);
            let gone = run.stop.map_or(0.0, |s| (run.age - s - part.hold).max(0.0));
            let size = part.size(t) * places.scale;
            let at = place(part, places, aim, places.scale);
            let way = way(part.way, aim);
            if t <= dt {
                run.last = at;
                if part.spread > 0.0 {
                    let r = part.spread * self.dice.roll();
                    run.shift = turned(&towards(aim), around(2, self.dice.roll(), [0.0, r, 0.0]));
                }
            }
            let at = add(at, run.shift);
            run.tick += dt * RATE;
            let ticked = run.tick >= 1.0;
            if ticked {
                run.tick = run.tick.rem_euclid(1.0);
                run.flick = run.flick.wrapping_add(1);
            }
            run.over = match part.kind {
                Kind::Particles => particles(part, run, &mut self.dice, t, dt, live, at, way, size) && !live,
                Kind::Planes => planes(part, run, &mut self.dice, t, dt, live) && !live,
                Kind::Bolts => bolts(part, run, &mut self.dice, t, dt, live, ticked, way, size) && !live,
                Kind::Glow => !live && gone >= part.track("fades").at(0.0, 1, 2),
                Kind::Ribbon => {
                    if ticked && part.shape > 0 {
                        run.trail.push_front(at);
                        run.trail.truncate(part.links.clamp(2, 40));
                    }
                    !live && gone >= part.track("fades").at(0.0, 1, 2)
                }
                Kind::Cards => {
                    let ended = !part.loops && part.cards.iter().all(|c| card_time(c, t).is_none());
                    ended || (!live && gone >= part.linger)
                }
                Kind::Fan | Kind::Burst | Kind::Ball => !live && gone >= part.linger,
                Kind::Flock => part.flock.as_ref().is_none_or(|f| f.step(&mut run.motes, &mut self.dice, t, dt, live, &mut run.due, at, aim, places.scale)),
            };
            run.last = at;
        }
    }

    /// Its squares, seen by `view`.
    pub fn draw(&self, view: &View, out: &mut Vec<Quad>) {
        let Some(places) = &self.places else { return };
        let aim = unit(into_file(places.aim), [0.0, 0.0, 1.0]);
        let view = Eye { at: into_file(view.eye), right: into_file(view.right), up: into_file(view.up) };
        let from = out.len();
        for (n, (part, run)) in self.effect.parts.iter().zip(&self.parts).enumerate() {
            let t = run.age - part.wait;
            if !run.begun || run.over || t < 0.0 || out.len() >= MOST_QUADS {
                continue;
            }
            let gone = run.stop.map_or(0.0, |s| (run.age - s - part.hold).max(0.0));
            let mut at = add(place(part, places, aim, places.scale), run.shift);
            if part.front {
                // Drawn in front of him: brought towards the camera by the depth of a body.
                at = add(at, mul(unit(sub(view.at, at), UP), 0.35 * places.scale));
            }
            let d = Draw {
                part,
                run,
                t,
                k: part.key(t),
                size: part.size(t) * places.scale,
                at,
                way: way(part.way, aim),
                fade: if gone > 0.0 && part.linger > 0.0 { (1.0 - gone / part.linger).max(0.0) } else { 1.0 },
                gone,
                view: &view,
                seed: n as u32,
                body: self.effect.body(part),
            };
            match part.kind {
                Kind::Particles => d.particles(out),
                Kind::Planes => d.planes(out),
                Kind::Glow => d.glow(out),
                Kind::Ribbon => {
                    let head = places.at[4.min(NODES - 1)];
                    d.ribbon(add(into_file(head), mul(aim, part.ahead_end * places.scale)), out);
                }
                Kind::Bolts => d.bolts(out),
                Kind::Cards => d.cards(out),
                Kind::Fan => d.fan(out),
                Kind::Burst => d.burst(out),
                Kind::Ball => d.ball(out),
                Kind::Flock => {
                    if let Some(f) = &part.flock {
                        f.draw(&d, &run.motes, places.scale, out);
                    }
                }
            }
        }
        out.truncate(MOST_QUADS);
        for q in &mut out[from..] {
            q.at = q.at.map(into_world);
            q.anchor = q.anchor.map(into_world);
            q.ball = q.ball.map(|b| b.map(into_world));
            q.alpha = q.alpha.map(|a| (a * self.strength).clamp(0.0, 2.0));
        }
    }
}

struct Eye {
    at: V3,
    right: V3,
    up: V3,
}

fn way(way: u8, aim: V3) -> V3 {
    let side = |sign: f32| {
        let over = sub(UP, mul(aim, dot(aim, UP)));
        mul(unit(over, [1.0, 0.0, 0.0]), sign)
    };
    match way {
        1 => mul(aim, -1.0),
        2 => side(1.0),
        3 => side(-1.0),
        4 => UP,
        5 => mul(UP, -1.0),
        _ => aim,
    }
}

fn place(part: &Part, places: &Places, aim: V3, scale: f32) -> V3 {
    let at = into_file(places.at[part.node]);
    if part.exact { at } else { add(at, mul(way(part.way, aim), part.ahead * scale)) }
}

fn pulse(track: &Track, k: f32, t: f32) -> f32 {
    if track.is_empty() { 1.0 } else { wave(track.at(k, 0, 3), track.at(k, 1, 3), track.at(k, 2, 3), t) }
}
fn tint(track: &Track, k: f32, t: f32) -> V3 {
    if track.is_empty() {
        return [1.0; 3];
    }
    let time = track.at(k, 6, 7);
    std::array::from_fn(|c| wave(track.at(k, 2 * c, 7), track.at(k, 2 * c + 1, 7), time, t))
}
fn colours(part: &Part, k: f32, dice: &mut Dice) -> ([f32; 4], [f32; 4]) {
    let mut one = |name, more| {
        let (a, b) = (part.track(name), part.track(more));
        std::array::from_fn(|c| a.at(k, c, 4) + b.at(k, c, 4) * dice.roll())
    };
    (one("colour", "colour_more"), one("colour_end", "colour_end_more"))
}
fn staged(v: V3, t: f32, split: f32) -> f32 {
    if t < split { v[0] + (v[1] - v[0]) * t / split.max(1e-4) } else { v[1] + (v[2] - v[1]) * ((t - split) / (1.0 - split).max(1e-4)).min(1.0) }
}
/// Which picture of a sheet, as (u0 v0 u1 v1).
fn cell(grid: [u32; 2], n: u32) -> [f32; 4] {
    let n = n % (grid[0] * grid[1]).max(1);
    let (w, h) = (1.0 / grid[0] as f32, 1.0 / grid[1] as f32);
    let (u, v) = ((n % grid[0]) as f32 * w, (n / grid[0]) as f32 * h);
    [u, v, u + w, v + h]
}

// The moving of each kind. They answer whether nothing of theirs is left.

#[allow(clippy::too_many_arguments)]
fn particles(part: &Part, run: &mut Running, dice: &mut Dice, t: f32, dt: f32, live: bool, at: V3, way: V3, size: f32) -> bool {
    let k = part.key(t);
    if live {
        run.due -= dt;
        let mut bursts = 0;
        while run.due <= 0.0 && bursts < 4 {
            let more = part.track("count_more").one(k);
            let count = part.track("count").one(k) + if more >= 1.0 { (dice.roll() * (more + 0.999)).floor() } else { 0.0 };
            for _ in 0..count.round().clamp(0.0, 64.0) as usize {
                if run.bits.len() < MOST_PARTICLES {
                    let bit = particle(part, run, dice, k, at, way, size);
                    run.bits.push(bit);
                }
            }
            run.due += part.track("every").one(k).max(1.0 / RATE);
            bursts += 1;
        }
        run.due = run.due.max(0.0);
    }
    for b in &mut run.bits {
        b.age += dt;
        let x = b.age / b.life;
        b.roll += if x < b.split { b.spin } else { b.spin_after } * dt;
        let speed = staged(b.speed, x, b.split) * size;
        b.travel = add(b.travel, mul(b.axis, speed * dt));
        b.axis = unit(add(b.axis, mul(b.pull, dt * RATE)), b.axis);
    }
    run.bits.retain(|b| b.age < b.life);
    run.bits.is_empty()
}

fn particle(part: &Part, run: &mut Running, dice: &mut Dice, k: f32, at: V3, way: V3, size: f32) -> Bit {
    let one = |name: &'static str| part.track(name).one(k);
    let mut spread = |name: &'static str, more: &'static str| one(name) + one(more) * dice.roll();
    let life = spread("life", "life_more").max(1.0 / RATE);
    let (roll, spin, spin_after) = (spread("roll", "roll_more"), spread("spin", "spin_more"), spread("spin_after", "spin_after_more"));
    let ahead = spread("ahead", "ahead_more");
    let out = spread("radius", "radius_more") * 1.0;
    let ring = spread("ring", "ring_more");
    let round = spread("around", "around_more");
    let mut three = |name: &'static str, more: &'static str| -> V3 {
        std::array::from_fn(|i| part.track(name).at(k, i, 3) + part.track(more).at(k, i, 3) * dice.roll())
    };
    let (speed, width, height) = (three("speed", "speed_more"), three("width", "width_more"), three("height", "height_more"));
    let sign = if part.is("either_way") && dice.heads() { -1.0 } else { 1.0 };
    let aimed = towards(way);
    let fall = one("fall");
    let axis = if part.is("upright") {
        [0.0, if fall < 0.0 { -1.0 } else { 1.0 }, 0.0]
    } else {
        let (a, b) = (one("cone"), one("cone_from"));
        let mut v = around(2, run.roll, around(0, b + (a - b) * dice.roll(), [0.0, 0.0, 1.0]));
        v[0] *= one("flatten") + 1.0;
        turned(&aimed, unit(v, [0.0, 0.0, 1.0]))
    };
    let far = (out * dice.roll() + ring) * size;
    let [x, y, z] = run.turns;
    let origin = if part.is("ring") {
        around(1, y, [0.0, 0.0, far])
    } else if part.is("disc") {
        add(turned(&aimed, around(2, z, around(1, y, [0.0, far, 0.0]))), mul(way, one("along") * dice.roll()))
    } else {
        around(1, y, around(0, x, [0.0, 0.0, far]))
    };
    let from = match part.track("drift_kind").one(0.0) as i32 {
        1 => unit(origin, axis),
        2 => unit(add(unit(origin, axis), axis), axis),
        _ => axis,
    };
    let mut pull = mul(unit(sub(way, from), [0.0; 3]), one("drift"));
    pull[1] += fall;
    let (from, to) = colours(part, k, dice);
    let keep = if part.is("world") { true } else if part.is("follow") { false } else { dice.heads() };
    let split = part.track("middle").one(k).clamp(0.02, 0.98);
    let mut travel = mul(axis, ahead * size);
    let mut axis = axis;
    if part.is("inward") {
        // It starts where it would have ended, and comes back.
        let mean = (speed[0] + speed[1]) * 0.5 * split + (speed[1] + speed[2]) * 0.5 * (1.0 - split);
        travel = add(travel, mul(axis, mean * life * size));
        axis = mul(axis, -1.0);
    }
    run.roll = (run.roll + round).rem_euclid(1.0);
    let turn = part.track("turn");
    for a in 0..3 {
        run.turns[a] = (run.turns[a] + turn.at(0.0, 4 * a + 2, 12) + turn.at(0.0, 4 * a + 3, 12) * dice.roll()).rem_euclid(1.0);
    }
    Bit {
        age: 0.0,
        life,
        split,
        axis,
        travel,
        origin,
        base: keep.then_some(at),
        pull,
        speed,
        width,
        height,
        roll,
        spin: spin * sign,
        spin_after: spin_after * sign,
        from,
        to,
        fade_in: one("fade_in"),
        fade_out: one("fade_out"),
        beat: if part.is("pulse_apart") { [dice.roll() * 2.0, dice.roll() * 2.0] } else { [0.0; 2] },
        frame: 0.0,
        turn: [0.0; 3],
        spins: [0.0; 3],
    }
}

fn planes(part: &Part, run: &mut Running, dice: &mut Dice, t: f32, dt: f32, live: bool) -> bool {
    let k = part.key(t);
    if live {
        run.due -= dt;
        let mut bursts = 0;
        while run.due <= 0.0 && bursts < 4 {
            for _ in 0..part.track("count").one(k).round().clamp(0.0, 32.0) as usize {
                if run.bits.len() >= MOST_PARTICLES {
                    break;
                }
                let mut one = |name: &'static str, more: &'static str| part.track(name).one(k) + part.track(more).one(k) * dice.roll();
                let (life, origin) = (one("life", "life_more"), [one("x", "x_more"), one("y", "y_more"), one("z", "z_more")]);
                if life <= 0.0 {
                    continue;
                }
                let mut three = |name: &'static str, more: &'static str| -> V3 {
                    std::array::from_fn(|i| part.track(name).at(k, i, 3) + part.track(more).at(k, i, 3) * dice.roll())
                };
                let (width, speed, mut turn, mut spins) = (three("grow", "grow_more"), three("pace", "pace_more"), three("roll", "roll_more"), three("spin", "spin_more"));
                turn = add(turn, run.turns);
                if part.is("back") != (part.is("either_way") && dice.heads()) {
                    spins[2] = -spins[2];
                }
                let half = part.track("half");
                let goes = part.track("speed");
                let (from, to) = colours(part, k, dice);
                let [a, b] = [part.track("fades").at(0.0, 0, 2), part.track("fades").at(0.0, 1, 2)];
                run.bits.push(Bit {
                    age: 0.0,
                    life,
                    split: part.track("middle").one(0.0).clamp(0.02, 0.98),
                    axis: [0.0, 0.0, 1.0],
                    travel: [0.0; 3],
                    origin,
                    base: None,
                    pull: [0.0; 3],
                    speed: mul(speed, goes.at(0.0, 0, 2) + goes.at(0.0, 1, 2) * dice.roll()),
                    width: mul(width, half.at(0.0, 0, 2) + half.at(0.0, 1, 2) * dice.roll()),
                    height: [0.0; 3],
                    roll: 0.0,
                    spin: 0.0,
                    spin_after: 0.0,
                    from,
                    to,
                    fade_in: life * a,
                    fade_out: life * (1.0 - b),
                    beat: [0.0; 2],
                    frame: (dice.roll() * (part.grid[0] * part.grid[1]) as f32).floor(),
                    turn,
                    spins,
                });
                let step: V3 = std::array::from_fn(|i| part.track("step").at(k, i, 3));
                run.turns = add(run.turns, step);
            }
            run.due += part.track("every").one(k).max(1.0 / RATE);
            bursts += 1;
        }
        run.due = run.due.max(0.0);
    }
    for b in &mut run.bits {
        b.age += dt;
        b.turn = add(b.turn, mul(b.spins, dt));
        b.travel = add(b.travel, mul(b.axis, staged(b.speed, b.age / b.life, b.split).max(0.0) * dt));
    }
    run.bits.retain(|b| b.age < b.life);
    run.bits.is_empty()
}

/// A point at `r` from the middle, `pitch` then `yaw` then `roll` turns off the z axis.
fn polar(r: f32, pitch: f32, yaw: f32, roll: f32) -> V3 {
    around(2, roll, around(1, yaw, around(0, pitch, [0.0, 0.0, r])))
}

#[allow(clippy::too_many_arguments)]
fn bolts(part: &Part, run: &mut Running, dice: &mut Dice, t: f32, dt: f32, live: bool, ticked: bool, way: V3, size: f32) -> bool {
    let k = part.key(t);
    let one = |name: &'static str| part.track(name).one(k);
    let frame = if part.is("aimed") { towards(way) } else { STILL };
    if live {
        run.due -= dt;
        let mut bursts = 0;
        while run.due <= 0.0 && bursts < 4 {
            let more = part.track("count_more").one(0.0);
            let count = part.track("count").one(0.0) + (dice.roll() * more).floor();
            for _ in 0..count.round().clamp(0.0, 8.0) as usize {
                if run.chains.len() >= MOST_CHAINS {
                    break;
                }
                let mut spread = |name: &'static str, more: &'static str| one(name) + one(more) * dice.roll();
                let life = spread("life", "life_more").max(1.0 / RATE);
                let side = if run.slot.is_multiple_of(2) { 1.0 } else { -1.0 };
                let (r0, r1) = (spread("from_r", "from_r_more") * size, spread("to_r", "to_r_more") * size);
                let bend = [spread("bend_pitch", "bend_pitch_more") * side, spread("bend_yaw", "bend_yaw_more") * side];
                let moves = spread("move", "move_more");
                let crawl = [spread("crawl_pitch", "crawl_pitch_more") * side * moves, spread("crawl_yaw", "crawl_yaw_more") * side * moves];
                let turns = [spread("pitch", "pitch_more"), spread("yaw", "yaw_more")];
                let round = spread("around", "around_more");
                let n = one("nodes").round().clamp(3.0, 24.0) as usize;
                let (mut pitch, mut yaw, roll) = if part.shape == 2 { (turns[0], 0.0, run.roll) } else { (run.slots[run.slot][0], run.slots[run.slot][1], run.roll) };
                if part.shape == 2 {
                    run.roll = (run.roll + round).rem_euclid(1.0);
                }
                let gap = (r1 - r0) / n as f32;
                let mut links: Vec<(V3, f32, f32)> = Vec::with_capacity(n);
                for i in 0..n {
                    let at = turned(&frame, polar(r0 + gap * i as f32, pitch, yaw, roll));
                    let stray = links.last().map_or(0.0, |l| length(sub(at, l.0)) * one("jitter"));
                    let wide = (one("width") + one("width_more") * dice.roll()) * if i == 0 || i + 1 == n { 0.2 } else { 1.0 };
                    links.push((at, wide, stray));
                    pitch += bend[0];
                    yaw += bend[1];
                }
                let drift = mul(sub(links[n - 1].0, links[n - 2].0), moves);
                let (from, to) = colours(part, k, dice);
                run.chains.push(Chain {
                    age: 0.0,
                    life,
                    fade_in: one("fade_in"),
                    fade_out: one("fade_out"),
                    shown: 0.0,
                    from,
                    to,
                    tinted: part.is("always") || (!part.is("never") && dice.heads()),
                    stray: links.iter().map(|l| std::array::from_fn(|_| l.2 * dice.both())).collect(),
                    links,
                    drift,
                    at: [0.0; 3],
                    crawl: [crawl[0], crawl[1], pitch, yaw],
                });
                let s = run.slot;
                run.slots[s] = [(run.slots[s][0] + turns[0] * side).rem_euclid(1.0), (run.slots[s][1] + turns[1] * side).rem_euclid(1.0)];
                run.slot = (s + 1) % 4;
            }
            run.due += one("every").max(1.0 / RATE);
            bursts += 1;
        }
        run.due = run.due.max(0.0);
    }
    let (grow, shrink) = (one("grow_by"), one("shrink"));
    for c in &mut run.chains {
        c.age += dt;
        let n = c.links.len() as f32;
        c.shown = if grow > 0.0 { (c.shown + grow * dt).min(n) } else { n };
        if shrink > 0.0 {
            c.shown = c.shown.min((c.life - c.age).max(0.0) * shrink);
        }
        if ticked && c.shown >= n {
            if part.shape == 1 {
                // It crawls: every link takes the next one's place.
                c.links.rotate_left(1);
                let r = length(c.links[c.links.len() - 2].0);
                let last = c.links.len() - 1;
                c.links[last].0 = turned(&frame, polar(r, c.crawl[2], c.crawl[3], 0.0));
                c.crawl[2] += c.crawl[0];
                c.crawl[3] += c.crawl[1];
                c.stray.rotate_left(1);
                c.stray[last] = std::array::from_fn(|_| c.links[last].2 * dice.both());
            } else {
                c.at = add(c.at, c.drift);
                c.stray = c.links.iter().map(|l| std::array::from_fn(|_| l.2 * dice.both())).collect();
            }
        }
    }
    run.chains.retain(|c| c.age < c.life);
    run.chains.is_empty()
}

/// Where a card is in its keys `t` seconds after it began, or `None` when it is over.
fn card_time(c: &Card, t: f32) -> Option<f32> {
    let mut x = t * c.speed.max(0.0);
    let (first, last) = (c.keys.first()?.at, c.keys.last()?.at);
    if let Some((from, to, times)) = c.again {
        let (end, start) = (c.keys[from].at, c.keys[to].at);
        let lap = end - start;
        if lap > 1e-4 && x > end {
            let laps = ((x - end) / lap).ceil();
            let laps = if times < 0 { laps } else { laps.min(times as f32) };
            x -= laps * lap;
        } else if lap.abs() <= 1e-4 && times < 0 {
            // Back to the key it is at, for ever: it stays as it is there (the blue of SUPER SPIRIT BOMB, its edge).
            x = x.min(end);
        }
    }
    if x < first {
        return Some(-1.0);
    }
    let over = if c.length > 0.0 { last.min(c.length) } else { last };
    (x <= over.max(last) + 1e-4).then_some(x)
}

// Their drawing.

struct Draw<'a> {
    part: &'a Part,
    run: &'a Running,
    t: f32,
    k: f32,
    size: f32,
    at: V3,
    way: V3,
    fade: f32,
    gone: f32,
    view: &'a Eye,
    seed: u32,
    body: bool,
}

impl Draw<'_> {
    fn sprite(&self, n: usize) -> u32 {
        self.part.picture.get(n).or(self.part.picture.last()).copied().unwrap_or(0)
    }

    /// Something that fades in and out by itself, its light and its tint.
    fn light(&self, b: &Bit) -> Option<([f32; 3], f32)> {
        let x = (b.age / b.life).min(1.0);
        let mut c: [f32; 4] = std::array::from_fn(|i| b.from[i] + if self.part.track("colour_end").is_empty() { 0.0 } else { (b.to[i] - b.from[i]) * x });
        if self.part.kind == Kind::Planes {
            // A plane keeps its own alpha, its colour alone turns.
            c[3] = b.from[3];
        }
        let mut a = c[3].max(0.0) * self.fade;
        if b.fade_in > 0.0 {
            a *= (b.age / b.fade_in).min(1.0);
        }
        if b.fade_out > 0.0 {
            a *= ((b.life - b.age) / b.fade_out).clamp(0.0, 1.0);
        }
        let tint = tint(self.part.track("tint_pulse"), self.k, b.age);
        (a > 0.004).then(|| (std::array::from_fn(|i| (c[i] * tint[i]).clamp(0.0, 2.0)), a))
    }

    fn facing(&self, at: V3, w: f32, h: f32, roll: f32) -> [V3; 4] {
        let (s, c) = (roll * TAU).sin_cos();
        let x = add(mul(self.view.right, c), mul(self.view.up, s));
        let y = add(mul(self.view.up, c), mul(self.view.right, -s));
        let (x, y) = (mul(x, w), mul(y, h));
        [add(sub(at, x), y), add(add(at, x), y), sub(sub(at, x), y), sub(add(at, x), y)]
    }

    #[allow(clippy::too_many_arguments)]
    fn push(&self, out: &mut Vec<Quad>, at: [V3; 4], uv: [f32; 4], colour: [f32; 3], alpha: [f32; 4], sprite: u32, blend: Blend, anchor: Option<V3>) {
        if out.len() < MOST_QUADS && at.iter().flatten().all(|v| v.is_finite()) {
            out.push(Quad { at, uv, colour, alpha, sprite, blend, anchor, body: self.body, beam: self.part.kind == Kind::Ribbon && self.part.shape == 0, hot: false, ball: None });
        }
    }

    /// A strip facing the camera from `a` to `b`, `wa` and `wb` wide on each side; its picture's u along it.
    #[allow(clippy::too_many_arguments)]
    fn strip(&self, out: &mut Vec<Quad>, a: V3, b: V3, sides: [V3; 2], uv: [f32; 4], colour: [f32; 3], alpha: [f32; 2], sprite: u32) {
        let at = [add(a, sides[0]), add(b, sides[1]), sub(a, sides[0]), sub(b, sides[1])];
        self.push(out, at, uv, colour, [alpha[0], alpha[1], alpha[0], alpha[1]], sprite, self.part.blend, None);
    }
    fn side(&self, at: V3, along: V3) -> V3 {
        unit(cross(along, sub(self.view.at, at)), self.view.right)
    }

    fn particles(&self, out: &mut Vec<Quad>) {
        let p = self.part;
        let sprite = self.sprite(0);
        for b in &self.run.bits {
            let Some((colour, a)) = self.light(b) else { continue };
            let x = b.age / b.life;
            let w = staged(b.width, x, b.split) * self.size * pulse(p.track("width_pulse"), self.k, b.age + b.beat[0]) * 0.5;
            let h = staged(b.height, x, b.split) * self.size * pulse(p.track("height_pulse"), self.k, b.age + b.beat[1]);
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            let at = add(add(b.travel, b.origin), b.base.unwrap_or(self.at));
            let pictures = (p.grid[0] * p.grid[1]).max(1);
            let uv = cell(p.grid, if p.cell > 0.0 { (b.age / p.cell) as u32 % pictures } else { 0 });
            if p.shape == 0 {
                let side = mul(self.side(at, b.axis), w);
                let (near, far) = if p.is("centred") { (add(at, mul(b.axis, -h * 0.5)), add(at, mul(b.axis, h * 0.5))) } else { (at, add(at, mul(b.axis, h))) };
                // The picture's top goes ahead of it, or stays where it started.
                let (top, bottom) = if p.is("head_first") { (near, far) } else { (far, near) };
                let corners = [add(top, side), sub(top, side), add(bottom, side), sub(bottom, side)];
                self.push(out, corners, uv, colour, [a; 4], sprite, p.blend, None);
            } else {
                let (w, h) = if p.shape == 1 { (h * 0.5, h * 0.5) } else { (w, h * 0.5) };
                self.push(out, self.facing(at, w, h, b.roll), uv, colour, [a; 4], sprite, p.blend, Some(at));
            }
        }
    }

    fn planes(&self, out: &mut Vec<Quad>) {
        let p = self.part;
        let sprite = self.sprite(0);
        let frame = towards(self.way);
        for b in &self.run.bits {
            let Some((colour, a)) = self.light(b) else { continue };
            let half = staged(b.width, b.age / b.life, b.split).max(0.0) * self.size * pulse(p.track("width_pulse"), self.k, b.age);
            if half <= 0.0 {
                continue;
            }
            let spot = |v: V3| {
                let v = add(around(1, b.turn[1], around(0, b.turn[0], around(2, b.turn[2], v))), mul(add(b.origin, b.travel), self.size));
                add(self.at, turned(&frame, v))
            };
            let centre = spot([0.0; 3]);
            let mut uv = cell(p.grid, b.frame as u32 + if p.cell > 0.0 { (b.age / p.cell) as u32 } else { 0 });
            if p.is("mirror") && b.spins[2] < 0.0 {
                uv.swap(0, 2);
            }
            let mut square = |x0: f32, y0: f32, x1: f32, y1: f32| {
                let corners = if p.is("facing") {
                    let (s, c) = (b.turn[2] * TAU).sin_cos();
                    let on = |x: f32, y: f32| add(centre, add(mul(self.view.right, x * c - y * s), mul(self.view.up, x * s + y * c)));
                    [on(x0, y0), on(x1, y0), on(x0, y1), on(x1, y1)]
                } else {
                    [spot([x0, y0, 0.0]), spot([x1, y0, 0.0]), spot([x0, y1, 0.0]), spot([x1, y1, 0.0])]
                };
                self.push(out, corners, uv, colour, [a; 4], sprite, p.blend, p.is("facing").then_some(centre));
            };
            if p.is("four") {
                // A quarter of the figure, its middle at the picture's last corner, four times.
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    square(half * sx, half * sy, 0.0, 0.0);
                }
            } else {
                square(-half, -half, half, half);
            }
        }
    }

    fn faded(&self) -> f32 {
        let f = self.part.track("fades");
        let (a, b) = (f.at(0.0, 0, 2), f.at(0.0, 1, 2));
        let mut k = if a > 0.0 { (self.t / a).min(1.0) } else { 1.0 };
        if self.gone > 0.0 {
            k *= if b > 0.0 { (1.0 - self.gone / b).max(0.0) } else { 0.0 };
        }
        k
    }

    fn glow(&self, out: &mut Vec<Quad>) {
        let p = self.part;
        let (k, t) = (self.k, self.t);
        let c = p.track("colour");
        let tint = tint(p.track("tint_pulse"), k, t);
        let a = c.at(k, 3, 4) * self.faded();
        let w = p.track("width").one(k) * self.size * pulse(p.track("width_pulse"), k, t);
        let h = p.track("height").one(k) * self.size * pulse(p.track("height_pulse"), k, t);
        if a <= 0.004 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let colour = std::array::from_fn(|i| (c.at(k, i, 4) * tint[i]).clamp(0.0, 2.0));
        let turn = self.run.glow_turn[1] + (self.run.glow_turn[0] + p.track("spin").one(k)) * t;
        let uv = cell(p.grid, if p.cell > 0.0 { (t / p.cell) as u32 } else { 0 });
        if p.is("lying") {
            let f = towards(self.way);
            let on = |x: f32, y: f32| add(self.at, turned(&f, around(2, turn, [x, y, 0.0])));
            self.push(out, [on(-w, -h), on(w, -h), on(-w, h), on(w, h)], uv, colour, [a; 4], self.sprite(0), p.blend, None);
        } else {
            self.push(out, self.facing(self.at, w, h, turn), uv, colour, [a; 4], self.sprite(0), p.blend, Some(self.at));
        }
    }

    fn ribbon(&self, head: V3, out: &mut Vec<Quad>) {
        let p = self.part;
        let (k, t) = (self.k, self.t);
        let faded = self.faded();
        let beat = pulse(p.track("width_pulse"), k, t);
        let tint = tint(p.track("tint_pulse"), k, t);
        let points: Vec<V3> = if p.shape == 0 {
            let far = length(sub(head, self.at));
            if far < 0.02 {
                return;
            }
            let n = ((far / 6.0) as usize + 4).min(40);
            (0..n).map(|i| add(self.at, mul(sub(head, self.at), i as f32 / (n - 1) as f32))).collect()
        } else {
            std::iter::once(self.at).chain(self.run.trail.iter().copied()).collect()
        };
        let n = points.len();
        if n < 2 {
            return;
        }
        // The side of each joint, shared by the two segments that meet there.
        let sides: Vec<V3> = (0..n).map(|i| self.side(points[i], sub(points[(i + 1).min(n - 1)], points[i.saturating_sub(1)]))).collect();
        for (layer, (width, colour)) in [("width", "colour"), ("width2", "colour2")].into_iter().enumerate() {
            let c = p.track(colour);
            let half = p.track(width).one(k) * self.size * beat * faded;
            let a = c.at(k, 3, 4) * if p.shape == 0 { 1.0 } else { faded };
            if half <= 0.0 || a <= 0.004 {
                continue;
            }
            let colour = std::array::from_fn(|i| (c.at(k, i, 4) * tint[i]).clamp(0.0, 2.0));
            let slide = if layer == 1 { (p.track("slide").one(k) * t).rem_euclid(1.0) } else { 0.0 };
            for i in 0..n - 1 {
                let picture = match p.shape {
                    0 => if i == 0 { 0 } else if i + 2 == n { 2 } else { 1 },
                    1 => 0,
                    _ => if i == 0 { 2 } else if i + 2 == n { 0 } else { 1 },
                };
                let mut uv = [slide, 0.0, 1.0 + slide, 1.0];
                if p.shape > 0 {
                    uv.swap(0, 2);
                }
                if self.run.mirrored {
                    uv.swap(1, 3);
                }
                // A trail goes away towards its end.
                let left = |j: usize| if p.shape == 0 { 1.0 } else { 1.0 - j as f32 / (n - 1) as f32 };
                let ends = |j: usize| if layer == 1 && (j == 0 || j + 1 == n) { 0.0 } else { a * left(j) };
                self.strip(out, points[i], points[i + 1], [mul(sides[i], half), mul(sides[i + 1], half)], uv, colour, [ends(i), ends(i + 1)], self.sprite(picture));
            }
        }
    }

    fn bolts(&self, out: &mut Vec<Quad>) {
        let p = self.part;
        let one = |name: &'static str| p.track(name).one(self.k);
        for c in &self.run.chains {
            let x = c.age / c.life;
            let mut a = 1.0f32;
            if c.fade_in > 0.0 {
                a *= (c.age / c.fade_in).min(1.0);
            }
            if c.fade_out > 0.0 {
                a *= ((c.life - c.age) / c.fade_out).clamp(0.0, 1.0);
            }
            let mut wide = self.size.max(0.0) * pulse(p.track("width_pulse"), self.k, c.age);
            let last = one("last_at");
            if last > 0.0 && x >= last && x < last + 1.0 / (c.life * RATE) {
                wide *= one("last_width");
                a *= one("last_alpha");
            }
            let tint = tint(p.track("tint_pulse"), self.k, c.age);
            let turn = if c.tinted { x } else { 0.0 };
            let colour: [f32; 4] = std::array::from_fn(|i| c.from[i] + (c.to[i] - c.from[i]) * turn);
            let rgb = std::array::from_fn(|i| (colour[i] * tint[i]).clamp(0.0, 2.0));
            a *= colour[3] * self.fade;
            let shown = c.shown as usize;
            if a <= 0.004 || shown < 2 {
                continue;
            }
            let points: Vec<V3> = c.links.iter().zip(&c.stray).take(shown).map(|(l, s)| add(add(self.at, c.at), add(l.0, *s))).collect();
            let sides: Vec<V3> =
                (0..shown).map(|i| mul(self.side(points[i], sub(points[(i + 1).min(shown - 1)], points[i.saturating_sub(1)])), c.links[i].1 * wide)).collect();
            let light = |i: usize| {
                // Its head is fainter while it runs out.
                let head = if p.shape == 1 { 1.0 } else if i + 1 == shown { 0.3 } else if i + 2 == shown { 0.7 } else { 1.0 };
                // No cut end to be seen on the widest ones.
                let end = if p.is("soft_ends") && (i == 0 || i + 1 == shown) { 0.0 } else { 1.0 };
                a * head * end
            };
            for i in 0..shown - 1 {
                self.strip(out, points[i], points[i + 1], [sides[i], sides[i + 1]], [0.0, 0.0, 1.0, 1.0], rgb, [light(i), light(i + 1)], self.sprite(0));
            }
        }
    }

    fn cards(&self, out: &mut Vec<Quad>) {
        let p = self.part;
        let frame = towards(self.way);
        for (n, c) in p.cards.iter().enumerate() {
            let mut t = self.t;
            if p.loops {
                let lap = p.cards.iter().map(|c| c.keys.last().map_or(0.0, |k| k.at) / c.speed.max(0.01)).fold(0.0, f32::max);
                if lap > 0.0 {
                    t %= lap;
                }
            }
            let Some(x) = card_time(c, t).filter(|x| *x >= 0.0) else { continue };
            let i = c.keys.iter().rposition(|k| k.at <= x).unwrap_or(0);
            let (a, b) = (&c.keys[i], c.keys.get(i + 1).unwrap_or(&c.keys[i]));
            let f = if b.at > a.at { ((x - a.at) / (b.at - a.at)).clamp(0.0, 1.0) } else { 0.0 };
            let mix = |a: V3, b: V3| add(a, mul(sub(b, a), f));
            let colour: [f32; 4] = std::array::from_fn(|i| a.colour[i] + (b.colour[i] - a.colour[i]) * f);
            let alpha = colour[3] * self.fade;
            let mut dice = Dice::new(self.run.flick ^ (self.seed << 8) ^ (n as u32) << 4);
            let mut scale = mix(a.scale, b.scale);
            scale[0] += c.shake[0] * dice.roll();
            scale[1] += c.shake[1] * dice.roll();
            let turn = if c.turning { mul(c.keys[0].turn, self.t * 2.0 * RATE) } else { mix(a.turn, b.turn) };
            if alpha <= 0.004 || (scale[0] * scale[1]).abs() < 1e-6 {
                continue;
            }
            let centre = add(self.at, turned(&frame, mul(mix(a.place, b.place), self.size)));
            let half = [scale[0] * 0.5 * self.size, scale[1] * 0.5 * self.size];
            let pictures = (c.grid[0] * c.grid[1]).max(1);
            let uv = cell(c.grid, if c.any_cell { (dice.roll() * pictures as f32) as u32 } else if c.cell > 0.0 { (self.t / c.cell) as u32 } else { 0 });
            let (corners, anchor): ([V3; 4], _) = if c.facing {
                (self.facing(centre, half[0], half[1], turn[2]), Some(centre))
            } else {
                let on = |x: f32, y: f32| add(centre, turned(&frame, around(2, turn[2], around(1, turn[1], around(0, turn[0], [x * half[0], y * half[1], 0.0])))));
                ([on(-1.0, -1.0), on(1.0, -1.0), on(-1.0, 1.0), on(1.0, 1.0)], None)
            };
            let rgb = [colour[0], colour[1], colour[2]];
            if c.four {
                for (k, outer) in corners.into_iter().enumerate() {
                    let (beside, over) = (mul(add(outer, corners[k ^ 2]), 0.5), mul(add(outer, corners[k ^ 1]), 0.5));
                    self.push(out, [outer, over, beside, centre], uv, rgb, [alpha; 4], c.picture, c.blend, anchor);
                }
                continue;
            }
            self.push(out, corners, uv, rgb, [alpha; 4], c.picture, c.blend, anchor);
        }
    }

    fn fan(&self, out: &mut Vec<Quad>) {
        let mut dice = Dice::new(self.run.flick / 2 ^ (self.seed << 8));
        for r in &self.part.rays {
            let t = self.t - r[34];
            if t < 0.0 {
                continue;
            }
            let (time, split) = (r[32], r[33]);
            let first = time * split;
            let k = if time <= 0.0 || t >= time { 2.0 } else if t < first { t / first } else { 1.0 + (t - first) / (time - first).max(1e-4) };
            let key = |i: usize| {
                let (n, f) = if k >= 1.0 { (1, k - 1.0) } else { (0, k) };
                r[n * 6 + i] + (r[(n + 1) * 6 + i] - r[n * 6 + i]) * f
            };
            let flick = if r[22] > 0.0 { wave(r[18] + r[19] * dice.roll(), r[20] + r[21] * dice.roll(), r[22], t) } else { 1.0 };
            let (w, h) = (key(1) * self.size * flick, key(0) * self.size);
            let a = key(5) * self.fade;
            if a <= 0.004 || w <= 0.0 || h <= 0.0 {
                continue;
            }
            let colour = std::array::from_fn(|i| (key(2 + i) * wave(r[23 + i], r[26 + i], r[29], t)).clamp(0.0, 2.0));
            let (s, c) = ((r[30] + r[31] * t) * TAU).sin_cos();
            let out_to = add(mul(self.view.up, c), mul(self.view.right, s));
            let across = mul(add(mul(self.view.right, c), mul(self.view.up, -s)), w);
            let far = add(self.at, mul(out_to, h));
            self.push(out, [sub(far, across), add(far, across), sub(self.at, across), add(self.at, across)], [0.0, 0.05, 1.0, 1.0], colour, [a; 4], self.sprite(0), self.part.blend, Some(self.at));
        }
    }

    /// Thin rays of light thrown from a point, others each time; with no picture: the plain square, its ends faded.
    fn ball(&self, out: &mut Vec<Quad>) {
        let p = self.part;
        let n = (p.track("count").one(self.k) as usize).clamp(1, 16);
        let life = p.track("life").one(self.k).max(0.1);
        let fade = (p.track("fade_in").one(self.k) / life).clamp(0.02, 0.5);
        let c = p.track("colour");
        let colour = std::array::from_fn(|i| c.at(self.k, i, 4).clamp(0.0, 2.0));
        for i in 0..n {
            let at = self.t / life + i as f32 / n as f32;
            let x = at.fract();
            let mut dice = Dice::new((at as u32).wrapping_mul(31) ^ ((i as u32) << 8) ^ (self.seed << 16));
            let roll = dice.roll() + p.track("spin").one(self.k) * x * life * if dice.heads() { 1.0 } else { -1.0 };
            let r = staged(std::array::from_fn(|s| p.track("width").at(self.k, s, 3)), x, 0.5) * self.size;
            let a = c.at(self.k, 3, 4) * self.fade * (x / fade).min((1.0 - x) / fade).min(1.0);
            if a > 0.004 && r > 0.0 {
                // Seen from the other side every other time: the same lines never meet twice.
                let uv = if dice.heads() { [1.0, 0.0, 0.0, 1.0] } else { [0.0, 0.0, 1.0, 1.0] };
                self.push(out, self.facing(self.at, r, r, roll), uv, colour, [a; 4], self.sprite(0), p.blend, Some(self.at));
            }
        }
    }

    fn burst(&self, out: &mut Vec<Quad>) {
        let p = self.part;
        let one = |name: &'static str| p.track(name).one(0.0);
        let n = (one("count") as usize).clamp(1, 60);
        let mut dice = Dice::new(self.run.flick ^ (self.seed << 8));
        for i in 0..n {
            let (s, c) = ((i as f32 + dice.roll()) / n as f32 * TAU).sin_cos();
            let along = add(mul(self.view.right, c), mul(self.view.up, s));
            let across = add(mul(self.view.up, c), mul(self.view.right, -s));
            let near = one("inner") + one("scatter") * dice.roll();
            let reach = near + 1.5 + 2.5 * dice.roll();
            let w = (one("wide") * 2.5 * dice.roll()).max(0.006);
            let (a, b) = (add(self.at, mul(along, near)), add(self.at, mul(along, reach)));
            let side = mul(across, w);
            let alpha = 0.55 * self.fade * (0.5 + 0.5 * dice.roll());
            self.push(out, [add(a, side), add(b, side), sub(a, side), sub(b, side)], [0.0, 0.0, 1.0, 1.0], [1.3; 3], [alpha, 0.0, alpha, 0.0], PLAIN, Blend::Add, Some(self.at));
        }
    }
}

/// The picture of what has none: plain white.
pub const PLAIN: u32 = u32::MAX >> 12;

// The flames round a body.

/// The limbs the flames come from, as the two ends of each and the hip they lean away from, in the body's own words:
/// [`Body`] says where they are.
const LIMBS: [(usize, usize, usize); 10] = [
    (FOOT_R, KNEE_R, HIP_R),
    (FOOT_L, KNEE_L, HIP_L),
    (KNEE_R, HIP_R, HIP_R),
    (KNEE_L, HIP_L, HIP_L),
    (HIP_R, COLLAR_R, HIP_R),
    (HIP_L, COLLAR_L, HIP_L),
    (HIP_R, ARM_R, HIP_R),
    (HIP_L, ARM_L, HIP_L),
    (COLLAR_R, NECK, HIP_R),
    (COLLAR_L, NECK, HIP_L),
];
const FOOT_R: usize = 0;
const FOOT_L: usize = 1;
const KNEE_R: usize = 2;
const KNEE_L: usize = 3;
const HIP_R: usize = 4;
const HIP_L: usize = 5;
const COLLAR_R: usize = 6;
const COLLAR_L: usize = 7;
const ARM_R: usize = 8;
const ARM_L: usize = 9;
const NECK: usize = 10;
const CHEST: usize = 11;
const HEAD: usize = 12;
/// Where he is clear of flames.
const CLEAR: [usize; 7] = [COLLAR_L, COLLAR_R, ARM_R, ARM_L, CHEST, NECK, HEAD];

/// The points of a body the flames need (the title's axes).
#[derive(Clone, Copy, Debug)]
pub struct Body(pub [V3; 13]);

impl Body {
    /// From our models' joints ([`crate::scene::JOINTS`]).
    pub fn of(s: &[V3; crate::scene::JOINTS.len()]) -> Option<Body> {
        let mix = |a: V3, b: V3, k: f32| add(a, mul(sub(b, a), k));
        let b = Body([s[12], s[16], s[11], s[15], s[10], s[14], mix(s[2], s[4], 0.15), mix(s[2], s[7], 0.15), s[4], s[7], s[2], mix(s[0], s[2], 0.6), s[3]]);
        b.0.iter().flatten().all(|v| v.is_finite()).then_some(b)
    }
}

#[derive(Clone, Debug)]
struct Flame {
    limb: usize,
    follow: f32,
    offset: V3,
    moved: V3,
    dir: V3,
    start: V3,
    turn: V3,
    speed: f32,
    life: f32,
    left: f32,
    wide: [f32; 4],
    tall: [f32; 4],
    end: f32,
    light: f32,
    shade: f32,
    picture: usize,
    flip: bool,
    followed: bool,
}

/// The aura of one character: what is alight, and how strong it is.
#[derive(Clone, Debug)]
pub struct Aura {
    kit: Arc<AuraKit>,
    style: usize,
    flames: Vec<Flame>,
    dice: Dice,
    shown: f32,
    burst: f32,
    body: Option<(Body, V3)>,
    centre: V3,
    speed: V3,
    /// How far into a dash he is (0 to 1), and the time, for its flames.
    rush: f32,
    time: f32,
}

impl Aura {
    pub fn new(kit: &Arc<AuraKit>, style: usize, seed: u32) -> Option<Aura> {
        (kit.numbers.len() >= 106 && kit.corner.len() == 2 && style < kit.colour.len() && kit.picture.get(style).is_some_and(|p| !p.is_empty())).then(|| Aura {
            kit: kit.clone(),
            style,
            flames: Vec::new(),
            dice: Dice::new(seed),
            shown: 0.0,
            burst: 0.0,
            body: None,
            centre: [0.0; 3],
            speed: [0.0; 3],
            rush: 0.0,
            time: 0.0,
        })
    }

    /// He dashes: the tall flames over the others, against his way.
    pub fn dash(&mut self, dt: f32, on: bool) {
        self.time += dt;
        self.rush = (self.rush + dt * if on { 6.0 } else { -5.0 }).clamp(0.0, 1.0);
    }

    pub fn style(&self) -> usize {
        self.style
    }
    /// Takes another form's colours; what is alight goes on in them.
    pub fn set_style(&mut self, style: usize) {
        if style < self.kit.colour.len() && self.kit.picture.get(style).is_some_and(|p| !p.is_empty()) {
            self.style = style;
        }
    }
    pub fn lit(&self) -> bool {
        self.shown > 0.0
    }

    /// `wanted`: alight or going out; `level` (0 to 1): how tall; `peak`: he gathers it all.
    pub fn step(&mut self, dt: f32, body: &Body, wanted: bool, level: f32, peak: bool) {
        let dt = dt.clamp(0.0, 0.1);
        let kit = self.kit.clone();
        let n = &kit.numbers;
        let steps = dt * RATE;
        self.shown = if wanted { self.shown + steps / n[101].max(1.0) } else { self.shown - steps / n[102].max(1.0) }.clamp(0.0, 1.0);
        self.burst = (self.burst + if peak { 0.15 * steps } else { -0.1 * steps }).clamp(0.0, 1.0);
        let body = Body(body.0.map(into_file));
        let hips = mul(add(body.0[HIP_R], body.0[HIP_L]), 0.5);
        if let Some((_, was)) = self.body
            && dt > 1e-4
        {
            let v = mul(sub(hips, was), 1.0 / dt);
            // A jump in space is not a speed.
            self.speed = if length(v) < 120.0 { add(mul(self.speed, 0.7), mul(v, 0.3)) } else { [0.0; 3] };
        }
        self.centre = hips;
        self.body = Some((body, hips));
        if self.shown <= 0.0 {
            self.flames.clear();
            return;
        }
        if self.flames.is_empty() {
            for limb in 0..LIMBS.len() {
                let (a, b, _) = LIMBS[limb];
                let far = length(sub(body.0[a], body.0[b]));
                let count = ((far / (n[4].max(1.0) * 0.1)).round() + 1.0).clamp(1.0, 4.0) as usize;
                for i in 0..count {
                    let follow = (i as f32 + self.dice.roll()) / count as f32;
                    self.light(limb, follow, level);
                    // Not all of one age.
                    let k = self.dice.roll();
                    if let Some(f) = self.flames.last_mut() {
                        f.left = f.life * (0.35 + 0.65 * k);
                    }
                }
            }
        }
        let (grow, again) = (n[1], n[0]);
        let mut born = Vec::new();
        for f in &mut self.flames {
            let t = (f.left / f.life).clamp(0.0, 1.0);
            let (a, b, _) = LIMBS[f.limb];
            let root = add(add(body.0[a], mul(sub(body.0[b], body.0[a]), f.follow)), f.offset);
            // It goes off the way it was thrown, then bends back over the limb it came from.
            let late = t * t * t;
            let kind = &n[65..73];
            let back = unit(sub(root, add(root, f.moved)), [0.0; 3]);
            let mut d = add(f.dir, mul(f.start, (1.0 - late) * 0.1 * kind[6] * steps));
            d = add(d, mul(f.turn, (1.0 - t) * 0.08 * kind[6] * steps));
            d = add(d, mul(back, late * 0.15 * kind[6] * steps * 0.2));
            f.dir = unit(d, f.dir);
            f.speed = (f.speed + n[14] * (1.0 - t) * kind[7] * steps) * (t * 0.2 + 0.8).powf(steps);
            f.moved = add(f.moved, mul(f.dir, (f.speed + n[105] * self.burst) * 0.1 * steps));
            f.left -= steps;
            if f.left <= f.life * again && !f.followed {
                f.followed = true;
                born.push(f.limb);
            }
        }
        self.flames.retain(|f| f.left > 0.0);
        if wanted {
            for limb in born {
                let follow = self.dice.roll();
                self.light(limb, follow, level);
            }
        }
        debug_assert!(grow > 0.0);
    }

    fn light(&mut self, limb: usize, follow: f32, level: f32) {
        let Some((body, hips)) = self.body else { return };
        let kit = self.kit.clone();
        let n = &kit.numbers;
        let dice = &mut self.dice;
        let (a, b, _) = LIMBS[limb];
        let root = add(body.0[a], mul(sub(body.0[b], body.0[a]), follow));
        // Away from the line he stands on, level.
        let mut out = sub(root, hips);
        out[1] *= n[100];
        let out = unit(out, [dice.both(), 0.0, dice.both()]);
        let pace = length(self.speed);
        let quick = (pace * 10.0 / RATE * n[99]).min(1.0);
        // Up when he stands, behind him when he goes.
        let behind = unit(mul(self.speed, -1.0), [0.0; 3]);
        let rise = add(mul(UP, 1.0 - 0.8 * quick), mul(behind, quick * 2.0));
        let kind = &n[65..73];
        let side = [dice.both(), 0.0, dice.both()];
        let spread = kind[4] + kind[5] * dice.roll();
        let mut dir = add(unit(rise, UP), mul(side, kind[0] + (kind[2] + kind[3]) * dice.roll()));
        dir = add(dir, mul(out, (spread + n[104] * self.burst) * (1.0 - quick)));
        let dir = unit(dir, UP);
        let tall_style = tall(self.style);
        let stretch = n[if tall_style { 41 } else { 39 }];
        let sizes = n[if tall_style { 45 } else { 43 }];
        let (big, fat) = (1.0 + (n[36] - 1.0) * self.burst, 1.0 + (n[33] - 1.0) * self.burst);
        let wild = (n[47] + n[48] * dice.roll() + pace * n[49]).min(1.0);
        let level = level.clamp(0.0, 1.0);
        let life = (if tall_style { n[9] + n[9] * dice.roll() } else { n[7] + n[8] * dice.roll() }) * (1.0 - 0.15 * self.burst);
        self.flames.push(Flame {
            limb,
            follow,
            offset: mul(out, 0.02),
            moved: mul(dir, n[2] * 0.1),
            dir,
            start: dir,
            turn: unit(sub(dir, unit(rise, UP)), [0.0; 3]),
            speed: (pace * 10.0 / RATE * n[15] + n[13] + n[18] * self.burst) * level * (n[19] + n[20] * dice.roll()),
            life: life.max(2.0),
            left: life.max(2.0),
            wide: std::array::from_fn(|i| n[25 + i] * stretch * wild * fat * level),
            tall: std::array::from_fn(|i| n[29 + i] * sizes * big * level),
            end: (n[56] + n[57] * dice.roll() - quick * n[58]).max(0.65),
            light: n[89] * n[91] * (1.0 + (n[94] / n[91].max(0.01) - 1.0) * self.burst),
            shade: 1.0 + 0.2 * dice.roll(),
            picture: (dice.roll() * 7.99) as usize,
            flip: dice.heads(),
            followed: false,
        });
    }

    /// Its squares, seen by `view`; `scale` the height of the body against the file's.
    pub fn draw(&self, view: &View, scale: f32, strength: f32, out: &mut Vec<Quad>) {
        let Some((body, hips)) = &self.body else { return };
        self.draw_dash(body, view, scale, strength, out);
        let n = &self.kit.numbers;
        let colour = self.kit.colour[self.style];
        let corner = &self.kit.corner[usize::from(tall(self.style))];
        let pictures = &self.kit.picture[self.style];
        let eye = into_file(view.eye);
        for f in &self.flames {
            let (a, b, hip) = LIMBS[f.limb];
            let root = add(add(body.0[a], mul(sub(body.0[b], body.0[a]), f.follow)), f.offset);
            let at = add(root, f.moved);
            let look = unit(sub(at, eye), [0.0, 0.0, 1.0]);
            // Leaned off the line of sight, so that one coming at the camera still shows its length.
            let mut z = f.dir;
            let facing = dot(look, z);
            let mut away = sub(body.0[hip], *hips);
            away[1] = 0.0;
            z = add(z, mul(unit(away, [0.0; 3]), facing.abs() * 0.5));
            let off = unit(sub(z, mul(look, dot(look, z))), UP);
            let z = unit(add(z, mul(off, facing.abs() * n[5])), UP);
            let x = unit(cross(look, z), [1.0, 0.0, 0.0]);
            let t = 1.0 - f.left / f.life;
            let phase = |v: &[f32; 4]| {
                let (grown, last) = (n[1], 1.0 - n[0]);
                if t < grown { v[0] + (v[1] - v[0]) * t / grown.max(0.01) } else if t < last { v[1] + (v[2] - v[1]) * (t - grown) / (last - grown).max(0.01) } else { v[2] + (v[3] - v[2]) * ((t - last) / n[0].max(0.01)).min(1.0) }
            };
            let (w, h) = (phase(&f.wide) * scale, phase(&f.tall) * scale);
            let age = f.life - f.left;
            let mut light = colour[3] * f.light * self.shown * strength;
            light *= (age / n[11].max(1.0)).min(1.0) * (f.left / n[12].max(1.0)).min(1.0);
            if light <= 0.004 || w <= 0.0 || h <= 0.0 {
                continue;
            }
            let on = |i: usize| {
                let z_at = corner[if i < 2 { 4 } else { 5 }] * h * if i < 2 { 1.0 } else { f.end };
                add(at, add(mul(x, corner[i] * w), mul(z, z_at)))
            };
            // The file's corners: the near edge first. The picture's bottom is the near edge.
            let corners = [on(2), on(3), on(0), on(1)];
            let clear = |p: V3| {
                let near = CLEAR.iter().map(|k| length(sub(p, body.0[*k]))).fold(f32::MAX, f32::min);
                0.5 + 0.5 * (near / (0.45 * scale)).min(1.0)
            };
            let alpha = [clear(corners[0]), clear(corners[1]), clear(corners[2]) * 0.1, clear(corners[3]) * 0.1].map(|k| (k * light).min(2.0));
            let uv = if f.flip { [1.0, 0.0, 0.0, 1.0] } else { [0.0, 0.0, 1.0, 1.0] };
            out.push(Quad {
                at: corners.map(into_world),
                uv,
                colour: [colour[0] * f.shade, colour[1] * f.shade, colour[2] * f.shade],
                alpha,
                sprite: pictures[f.picture % pictures.len()],
                blend: Blend::Over,
                anchor: None,
                body: false,
                beam: false,
                hot: false,
                ball: None,
            });
        }
    }
}

impl Aura {
    /// One flame at the middle of each limb, its point thrown back along his way, its two drawings in turn. Their place
    /// and pictures are the file's; their size and flicker are ours (the numbers of this one are not known).
    fn draw_dash(&self, body: &Body, view: &View, scale: f32, strength: f32, out: &mut Vec<Quad>) {
        let pace = length(self.speed);
        let Some(pictures) = self.kit.dash.get(self.style).filter(|p| !p.is_empty()) else { return };
        let light = self.rush * strength * ((pace - 2.0) / 6.0).clamp(0.0, 1.0);
        if light <= 0.01 {
            return;
        }
        let back = mul(self.speed, -1.0 / pace.max(0.01));
        let eye = into_file(view.eye);
        let beat = (self.time * RATE) as u32;
        for (k, (a, b, _)) in LIMBS.iter().enumerate() {
            let mut dice = Dice::new(beat.wrapping_mul(31).wrapping_add(k as u32 * 7 + 3));
            dice.roll();
            let middle = mul(add(body.0[*a], body.0[*b]), 0.5);
            let (wide, tall) = ((0.34 + 0.1 * dice.roll()) * scale, (1.5 + 0.7 * dice.roll()) * scale);
            let root = add(middle, mul(back, -0.22 * scale));
            let across = mul(unit(cross(sub(middle, eye), back), [1.0, 0.0, 0.0]), wide);
            let tip = add(root, mul(back, tall));
            let cell = ((beat as usize + k) % 2) as f32 * 0.5;
            let alpha = light * 0.9;
            out.push(Quad {
                at: [sub(tip, across), add(tip, across), sub(root, across), add(root, across)].map(into_world),
                uv: [cell, 0.0, cell + 0.5, 1.0],
                colour: [1.0; 3],
                alpha: [alpha, alpha, alpha * 0.5, alpha * 0.5],
                sprite: pictures[k % pictures.len()],
                blend: Blend::Add,
                anchor: None,
                body: false,
                beam: false,
                hot: false,
                ball: None,
            });
        }
    }
}

/// Whether a style's flame is one of the tall ones (the Super Saiyans'); the silver one after them is drawn as the plain.
fn tall(style: usize) -> bool {
    (8..=11).contains(&style)
}

// The lightning on a body.

/// The body's points on either side, feet to head.
const SIDES: [[usize; 6]; 2] = [[FOOT_R, KNEE_R, HIP_R, COLLAR_R, ARM_R, HEAD], [FOOT_L, KNEE_L, HIP_L, COLLAR_L, ARM_L, HEAD]];
const MOST_ARCS: usize = 3;
const ARC_LIFE: f32 = 1.0;

#[derive(Clone, Debug)]
struct Arcing {
    age: f32,
    ends: [usize; 2],
    /// Where its joints stray, drawn again at every other step.
    stray: Vec<V3>,
    step: u32,
}

/// The lightning running on a charged body: up to three bolts, one side then the other, each a zigzag between two
/// points of it, with a spark where it begins.
#[derive(Clone, Debug)]
pub struct Arcs {
    kit: Arc<AuraKit>,
    bolts: Vec<Arcing>,
    dice: Dice,
    side: usize,
    due: f32,
    body: Option<Body>,
}

impl Arcs {
    pub fn new(kit: &Arc<AuraKit>, seed: u32) -> Option<Arcs> {
        (kit.bolt.len() == 2).then(|| Arcs { kit: kit.clone(), bolts: Vec::new(), dice: Dice::new(seed), side: 0, due: 0.0, body: None })
    }

    /// `often`: he gathers his power, one follows the other.
    pub fn step(&mut self, dt: f32, body: &Body, wanted: bool, often: bool) {
        self.body = Some(Body(body.0.map(into_file)));
        for a in &mut self.bolts {
            a.age += dt;
        }
        self.bolts.retain(|a| a.age < ARC_LIFE);
        self.due -= dt;
        if wanted && self.due <= 0.0 && self.bolts.len() < MOST_ARCS {
            self.side ^= 1;
            let from = (self.dice.roll() * 4.99) as usize;
            let to = (from + 1 + (self.dice.roll() * 1.99) as usize).min(5);
            let side = &SIDES[self.side];
            let joints = 5 + (self.dice.roll() * 4.99) as usize;
            self.bolts.push(Arcing { age: 0.0, ends: [side[from], side[to]], stray: vec![[0.0; 3]; joints], step: u32::MAX });
            self.due = if often { 0.05 } else { (12.0 + 6.0 * self.dice.roll()) / RATE };
        }
        for a in &mut self.bolts {
            let step = (a.age * RATE / 2.0) as u32;
            if step != a.step {
                a.step = step;
                let n = a.stray.len();
                for (i, s) in a.stray.iter_mut().enumerate() {
                    let wide = if i == 0 || i + 1 == n { 0.03 } else { 0.13 };
                    *s = [self.dice.both() * wide, self.dice.both() * wide * 0.6, self.dice.both() * wide];
                }
            }
        }
    }

    pub fn draw(&self, view: &View, scale: f32, out: &mut Vec<Quad>) {
        let Some(body) = &self.body else { return };
        let eye = into_file(view.eye);
        for a in &self.bolts {
            let (from, to) = (body.0[a.ends[0]], body.0[a.ends[1]]);
            let n = a.stray.len();
            let at: Vec<V3> = a.stray.iter().enumerate().map(|(i, s)| add(add(from, mul(sub(to, from), i as f32 / (n - 1) as f32)), mul(*s, scale))).collect();
            let light = (a.age * 10.0).min(1.0) * ((ARC_LIFE - a.age) * 4.0).min(1.0) * if a.step % 3 == 2 { 0.4 } else { 1.0 };
            let front = |p: V3| add(p, mul(unit(sub(eye, p), UP), 0.15 * scale));
            for (i, w) in at.windows(2).enumerate() {
                let (p, q) = (front(w[0]), front(w[1]));
                let across = mul(unit(cross(sub(q, p), sub(p, eye)), UP), 0.07 * scale);
                let u = (i % 2) as f32 * 0.5;
                out.push(Quad {
                    at: [sub(p, across), sub(q, across), add(p, across), add(q, across)].map(into_world),
                    uv: [u, 0.0, u + 0.5, 1.0],
                    colour: [1.2; 3],
                    alpha: [light; 4],
                    sprite: self.kit.bolt[0],
                    blend: Blend::Add,
                    anchor: None,
                    body: false,
                    beam: false,
                    hot: false,
                    ball: None,
                });
            }
            if a.age < 0.35 {
                let cell = (a.step % 4) as f32;
                let (u, v) = ((cell % 2.0) * 0.5, (cell / 2.0).floor() * 0.5);
                let p = front(at[0]);
                let (x, y) = (mul(into_file(view.right), 0.16 * scale), mul(into_file(view.up), 0.16 * scale));
                out.push(Quad {
                    at: [add(sub(p, x), y), add(add(p, x), y), sub(sub(p, x), y), sub(add(p, x), y)].map(into_world),
                    uv: [u, v, u + 0.5, v + 0.5],
                    colour: [1.2; 3],
                    alpha: [light; 4],
                    sprite: self.kit.bolt[1],
                    blend: Blend::Add,
                    anchor: None,
                    body: false,
                    beam: false,
                    hot: false,
                    ball: None,
                });
            }
        }
    }
}

/// How much light the squares that fill the view may add up to: his eyes are nearer to him than the first game's camera
/// ever was, and a flash of ten metres would be a white screen for as long as it lasts.
const FILLS: f32 = 0.9;
/// What a beam keeps of its own light at least, when all that comes off it fills the view (its core went out for half a
/// second in the widest of them, 13/12).
const BEAM_KEEPS: f32 = 0.55;

/// The light these squares add to the picture brought to about `k` of what it is (1: as the file has it), mostly by covering
/// less, a little by shining less. They lie a dozen deep: each covers much less than `k` says for the whole to come to it
/// (measured on the preview against the same picture without them: 0.49 for 0.55). Their shapes, their places, their times and their hues stay. A flame thicker than one whole layer counts as one,
/// so that a dozen of them one over the other are not a white wall.
pub fn dim(quads: &mut [Quad], k: f32) {
    let k = k.clamp(0.0, 1.5);
    if (k - 1.0).abs() < 0.005 {
        return;
    }
    let (less, shade, add) = (k.powf(1.5), k.powf(0.5 / 2.2), k.powf(1.2));
    for q in quads {
        match q.blend {
            Blend::Over => {
                q.alpha = q.alpha.map(|a| if k < 1.0 { a.min(1.0 + (a - 1.0).max(0.0) * k * 0.5) } else { a } * less);
                q.colour = q.colour.map(|c| c * shade);
            }
            Blend::Add => q.alpha = q.alpha.map(|a| a * add),
            Blend::Under => {}
        }
    }
}

/// Their colours turned to `colour`, each as bright as it was: an effect of a gold form on a violet one.
pub fn recolour(quads: &mut [Quad], colour: V3) {
    let light = |c: V3| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    let own = light(colour).max(0.05);
    for q in quads.iter_mut().filter(|q| q.blend != Blend::Under) {
        // They lie many deep, added one to the other: little of their own left in each makes the whole theirs again.
        const HUE: f32 = 0.9;
        let most = q.colour.iter().copied().fold(0.0, f32::max);
        let k = (light(q.colour) / own).min(1.2 * most / colour.iter().copied().fold(0.05, f32::max));
        q.colour = std::array::from_fn(|i| q.colour[i] * (1.0 - HUE) + colour[i] * k * HUE);
    }
}

/// The recharge's own effect is made of more layers yet, added to the aura: [`dim`] for it.
pub const GATHERED: f32 = 1.8;

/// Those that fill the view dimmed, alone and together; the others untouched.
pub fn temper(quads: &mut [Quad], eye: V3) {
    let fills = |q: &Quad| {
        let c = mul(add(add(q.at[0], q.at[1]), add(q.at[2], q.at[3])), 0.25);
        let far = length(sub(c, eye)).max(0.3);
        let side = |a: V3, b: V3| (length(sub(a, b)) / far / 0.9).min(1.0);
        side(q.at[0], q.at[1]) * side(q.at[0], q.at[2])
    };
    let mut sum = 0.0;
    for q in quads.iter_mut().filter(|q| q.body) {
        // The eyes in the ball itself: it thins out, it does not go.
        let c = q.anchor.unwrap_or(q.at[0]);
        let half = 0.5 * length(sub(q.at[1], q.at[0])).min(length(sub(q.at[2], q.at[0])));
        let k = (length(sub(c, eye)) / (0.6 * half).max(0.1)).clamp(0.3, 1.0);
        q.alpha = q.alpha.map(|a| a * k);
    }
    for q in quads.iter_mut().filter(|q| q.blend != Blend::Under && !q.body) {
        let k = fills(q);
        if k > 0.3 {
            let dim = 1.0 - 0.5 * (k - 0.3) / 0.7;
            q.alpha = q.alpha.map(|a| a * dim);
            sum += k * q.alpha.iter().fold(0.0f32, |m, a| m.max(*a));
        }
    }
    if sum > FILLS {
        for q in quads.iter_mut().filter(|q| q.blend != Blend::Under && !q.body) {
            if fills(q) > 0.3 {
                let k = (FILLS / sum).max(if q.beam { BEAM_KEEPS } else { 0.0 });
                q.alpha = q.alpha.map(|a| a * k);
            }
        }
    }
}

/// The most lights the drawing takes, and the numbers of each: where, how wide it is, its colour (linear, times how much of it
/// there is, in square metres of white), 0.
pub const LIGHTS: usize = 8;
pub type Light = [f32; 8];

/// What picture `i` of a sheet is on the whole: its colour (the screen's, weighed by what shows of it) and how much of it
/// shows. Read once, at the first time it is drawn (a few hundred of its points say it).
fn mean(sheet: &Sheet, i: u32, known: &mut HashMap<u32, [f32; 4]>) -> [f32; 4] {
    if i >= sheet.count() {
        // A thin ray of light.
        return [1.0, 1.0, 1.0, 0.3];
    }
    *known.entry(i).or_insert_with(|| {
        let u = |at: usize| u32::from_le_bytes(sheet.bytes[at..at + 4].try_into().unwrap());
        let (at, wh) = (u(12 + i as usize * 8) as usize, u(16 + i as usize * 8) as usize);
        let many = (wh & 0xFFFF) * (wh >> 16);
        let (mut sum, mut n) = ([0f32; 4], 0.0);
        for p in (0..many).step_by((many / 400).max(1)) {
            let px = &sheet.bytes[at + p * 4..at + p * 4 + 4];
            let a = px[3] as f32 / 255.0;
            (0..3).for_each(|c| sum[c] += px[c] as f32 / 255.0 * a);
            sum[3] += a;
            n += 1.0;
        }
        let shows = sum[3].max(1.0e-3);
        [sum[0] / shows, sum[1] / shows, sum[2] / shows, sum[3] / n]
    })
}

/// The light that the [`Quad::hot`] squares throw on what stands round them: gathered in a few lamps, each where most of its
/// squares are. What is painted (smoke, stones) throws little, and the more its colour is a colour the more it does: fire.
pub fn lights(quads: &[Quad], library: &Library, orbs: &[[f32; crate::scene::ORB_FLOATS]]) -> Vec<Light> {
    type Known = [HashMap<u32, [f32; 4]>; 2];
    static KNOWN: std::sync::Mutex<Option<Known>> = std::sync::Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let [of_quads, of_orbs] = known.get_or_insert_with(Default::default);
    // Where, how wide, its picture's mean, its colour, how much of it, whether its light is added.
    let mut shown: Vec<(V3, f32, f32, [f32; 4], [f32; 3], f32, bool)> = Vec::new();
    for q in quads.iter().filter(|q| q.hot && q.blend != Blend::Under) {
        let (a, b) = (length(sub(q.at[1], q.at[0])), length(sub(q.at[2], q.at[0])));
        let at = q.anchor.unwrap_or_else(|| mul(add(add(q.at[0], q.at[1]), add(q.at[2], q.at[3])), 0.25));
        shown.push((at, 0.5 * a.min(b), a * b, mean(&library.sheet, q.sprite, of_quads), q.colour, q.alpha.iter().sum::<f32>() / 4.0, q.blend == Blend::Add));
    }
    if let Some(sheet) = crate::sprites::sheet() {
        for o in orbs.iter().filter(|o| o[8] == crate::scene::ORB_SPRITE && o[9] >= crate::scene::ORB_HOT && o[3] > 0.0) {
            shown.push(([o[0], o[1], o[2]], o[3] * 0.6, 4.0 * o[3] * o[3], mean(sheet, o[11] as u32, of_orbs), [o[4], o[5], o[6]], o[7], o[9] < crate::scene::ORB_HOT + 0.5));
        }
    }
    struct Lamp {
        at: V3,
        wide: f32,
        colour: V3,
        weight: f32,
    }
    let mut lamps: Vec<Lamp> = Vec::with_capacity(LIGHTS);
    for (at, wide, area, mean, colour, alpha, added) in shown {
        let c: V3 = std::array::from_fn(|i| (mean[i] * colour[i].max(0.0)).min(1.0).powf(2.2));
        let (most, least) = (c.iter().copied().fold(0.0, f32::max), c.iter().copied().fold(1.0, f32::min));
        let shines = if added { 1.0 } else { ((most - least) / most.max(1.0e-3)).powi(2) * 0.6 };
        // A veil of ten metres over the whole view is no lamp of a hundred square metres.
        let weight = most * shines * mean[3] * alpha.clamp(0.0, 1.0) * area.min(9.0);
        if !(weight > 1.0e-4) || !at.iter().all(|v| v.is_finite()) {
            continue;
        }
        let full = lamps.len() == LIGHTS;
        let near = lamps.iter_mut().map(|l| (length(sub(l.at, at)) - l.wide, l)).min_by(|a, b| a.0.total_cmp(&b.0));
        match near {
            Some((far, l)) if far < 1.5 || full => {
                let k = weight / (l.weight + weight);
                l.wide += (wide.max(length(sub(l.at, at)) * 0.7) - l.wide) * k;
                l.at = add(l.at, mul(sub(at, l.at), k));
                l.colour = std::array::from_fn(|i| l.colour[i] + c[i] / most * weight);
                l.weight += weight;
            }
            _ => lamps.push(Lamp { at, wide, colour: c.map(|c| c / most * weight), weight }),
        }
    }
    // They lie many deep, and what is behind another shines no more: a lamp's own surface is the most it has.
    lamps.iter().map(|l| {
        let most = 2.0 + 3.0 * l.wide * l.wide;
        let k = most * (1.0 - (-l.weight / most).exp()) / l.weight;
        [l.at[0], l.at[1], l.at[2], l.wide.clamp(0.15, 6.0), l.colour[0] * k, l.colour[1] * k, l.colour[2] * k, 0.0]
    }).collect()
}

/// The squares sorted far to near, as they must be painted.
pub fn sort(quads: &mut [Quad], eye: V3) {
    let far = |q: &Quad| {
        let c = q.anchor.unwrap_or_else(|| mul(add(add(q.at[0], q.at[1]), add(q.at[2], q.at[3])), 0.25));
        let d = sub(c, eye);
        dot(d, d)
    };
    // Each one's distance reckoned once: at every comparison, it was most of what the effects cost.
    let mut order: Vec<(f32, u32)> = quads.iter().zip(0..).map(|(q, i)| (far(q), i)).collect();
    order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let was = quads.to_vec();
    quads.iter_mut().zip(&order).for_each(|(q, o)| *q = was[o.1 as usize]);
}


static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();

/// Reads the player's effects, once (a few tens of milliseconds: off the title's threads, `crate::vfx::warm`).
pub fn load() -> Option<&'static Library> {
    LIBRARY
        .get_or_init(|| {
            let mut all: Option<Library> = None;
            for its in crate::fighters::FIGHTERS.iter().filter_map(|f| read(f.part("fx")?)) {
                match &mut all {
                    Some(all) => all.join(its),
                    None => all = Some(its),
                }
            }
            all
        })
        .as_ref()
}

/// One fighter's.
fn read(dir: PathBuf) -> Option<Library> {
    let (text, pictures) = (dir.join("bt3.toml"), dir.join("bt3.vspr"));
    if !text.is_file() {
        return None;
    }
    let read = || -> Result<Library, String> {
        let sheet = Sheet::parse(std::fs::read(&pictures).map_err(|e| format!("{}: {e}", pictures.display()))?)?;
        Library::parse(&std::fs::read_to_string(&text).map_err(|e| e.to_string())?, sheet)
    };
    match read() {
        Ok(l) => {
            tracing::info!(path = %text.display(), effects = l.effects.len(), pictures = l.sheet.count(), "mod menu: the layered effects read");
            Some(l)
        }
        Err(err) => {
            tracing::warn!(path = %text.display(), %err, "mod menu: the layered effects not read; ours are shown instead");
            None
        }
    }
}

/// Starts [`load`] on a thread of its own, once.
pub fn warm() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        let _ = std::thread::Builder::new().name("larp-vfx-read".into()).spawn(|| {
            load();
        });
    }
}

/// The effects, if they are read and sound (never waits).
pub fn library() -> Option<&'static Library> {
    LIBRARY.get()?.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn sheet() -> Sheet {
        let mut b = b"VSPR".to_vec();
        let count = 3u32;
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&count.to_le_bytes());
        for i in 0..count {
            b.extend_from_slice(&(12 + count * 40 + i * 4).to_le_bytes());
            b.extend_from_slice(&[1, 0, 1, 0]);
        }
        for i in 0..count {
            let mut n = format!("p{i}").into_bytes();
            n.resize(32, 0);
            b.extend_from_slice(&n);
        }
        b.extend_from_slice(&[255; 12]);
        Sheet::parse(b).unwrap()
    }

    const TEXT: &str = r#"
version = 1
[[effect]]
name = "shot"
[[effect.part]]
kind = "ribbon"
on = "fire"
until = "stop"
node = 1
picture = [0, 1, 2]
shape = "between"
fades = [0.0, 0.2]
width = [0.5]
colour = [1.0, 1.0, 1.0, 1.0]
size = [2.0]
[[effect.part]]
kind = "particles"
on = "start"
until = "end"
picture = [0]
keep = "follow"
from = "ball"
shape = "flat"
count = [2]
every = [0.1]
life = [0.5]
middle = [0.5]
cone = [0.4]
around_more = [1.0]
speed = [3.0, 3.0, 3.0]
width = [0.2, 0.2, 0.2]
height = [0.2, 0.2, 0.2]
colour = [1.0, 0.5, 0.0, 1.0]
[[effect]]
name = "spark"
[[effect.part]]
kind = "cards"
on = "start"
layers = [{ picture = 2, blend = "add", speed = 1, length = 0.2, facing = true, keys = [[0.0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1], [0.2, 0, 0, 0, 0, 0, 0, 3, 3, 1, 1, 1, 1, 0]] }]
"#;

    fn view() -> View {
        View { eye: [0.0, -10.0, 1.0], right: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0] }
    }

    fn places() -> Places {
        let mut p = Places::one([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 1.0);
        p.at[4] = [0.0, 20.0, 1.0];
        p.at[5] = p.at[4];
        p
    }

    /// A ring kept as a quarter: whole on screen, the same size, its middle the same.
    #[test]
    fn a_quarter_is_drawn_four_times_about_its_middle() {
        let drawn = |text: &str| {
            let lib = Library::parse(text, sheet()).unwrap();
            let mut play = Play::new(&lib.effect("spark").unwrap(), 1);
            play.step(0.05, &places());
            let mut q = Vec::new();
            play.draw(&view(), &mut q);
            q
        };
        let (one, four) = (drawn(TEXT), drawn(&TEXT.replace("length = 0.2, facing", "length = 0.2, four = true, facing")));
        assert_eq!((one.len(), four.len()), (1, 4));
        for (k, q) in four.iter().enumerate() {
            assert_eq!((q.at[0], q.uv), (one[0].at[k], one[0].uv));
            let middle = mul(add(one[0].at[0], one[0].at[3]), 0.5);
            assert!(length(sub(q.at[3], middle)) < 1e-4, "{k}");
            // Its first edge goes along the picture's top: level with its own corner.
            assert!((q.at[1][2] - q.at[0][2]).abs() < 1e-4 && (q.at[2][0] - q.at[0][0]).abs() < 1e-4, "{k}");
        }
    }

    #[test]
    fn a_beam_starts_at_its_shot_goes_to_its_head_and_leaves_after_its_stop() {
        let lib = Library::parse(TEXT, sheet()).unwrap();
        let mut play = Play::new(&lib.effect("shot").unwrap(), 1);
        let count = |p: &Play| {
            let mut q = Vec::new();
            p.draw(&view(), &mut q);
            (q.iter().filter(|q| q.anchor.is_none()).count(), q)
        };
        play.step(0.03, &places());
        assert_eq!(count(&play).0, 0, "no beam before the shot");
        play.signal(Event::Fire);
        play.step(0.03, &places());
        let (n, q) = count(&play);
        assert!(n >= 4);
        let beam: Vec<_> = q.iter().filter(|q| q.anchor.is_none()).collect();
        // From the hands to the head, its three pictures in order, as wide as asked (0.5 x 2 on each side).
        assert_eq!((beam[0].sprite, beam[1].sprite, beam[n - 1].sprite), (0, 1, 2));
        assert!((beam[0].at[0][1]).abs() < 1e-3 && (beam[n - 1].at[1][1] - 20.0).abs() < 1e-3);
        assert!((length(sub(beam[0].at[0], beam[0].at[2])) - 2.0).abs() < 1e-3);
        play.signal(Event::Stop);
        for _ in 0..10 {
            play.step(0.03, &places());
        }
        assert_eq!(count(&play).0, 0, "the beam has gone after its stop");
        assert!(!play.done(), "its sparks go on until the end");
        play.finish();
        for _ in 0..25 {
            play.step(0.03, &places());
        }
        assert!(play.done());
    }

    #[test]
    fn a_card_grows_fades_and_ends_by_itself() {
        let lib = Library::parse(TEXT, sheet()).unwrap();
        let mut play = Play::once(&lib.effect("spark").unwrap(), 3, 1.0);
        let one = |p: &Play| {
            let mut q = Vec::new();
            p.draw(&view(), &mut q);
            q.first().copied()
        };
        play.step(0.05, &places());
        let early = one(&play).unwrap();
        play.step(0.1, &places());
        let late = one(&play).unwrap();
        let wide = |q: &Quad| length(sub(q.at[0], q.at[1]));
        assert!(wide(&late) > wide(&early) && late.alpha[0] < early.alpha[0]);
        assert_eq!(late.sprite, 2);
        play.step(0.1, &places());
        assert_eq!(one(&play), None);
    }

    #[test]
    fn the_same_seed_plays_the_same_and_the_count_is_bounded() {
        let lib = Library::parse(TEXT, sheet()).unwrap();
        let run = |seed| {
            let mut play = Play::new(&lib.effect("shot").unwrap(), seed);
            for _ in 0..200 {
                play.step(0.02, &places());
            }
            let mut q = Vec::new();
            play.draw(&view(), &mut q);
            q
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
        assert!(run(7).len() <= MOST_PARTICLES);
    }

    /// A ball of so many shells, never larger than its file says, that goes once it is stopped.
    #[test]
    fn a_ball_keeps_its_size_and_ends() {
        let lib = Library::parse("version = 1\n[[effect]]\nname = \"b\"\n[[effect.part]]\nkind = \"ball\"\nuntil = \"end\"\npicture = [0]\nsize = [10.0]\ncount = [9]\nlife = [1.0]\nfade_in = [0.2]\nwidth = [0.3, 0.31, 0.32]\nlinger = 0.1\nblend = \"add\"\ncolour = [1.0, 1.0, 1.0, 0.5]\n", sheet()).unwrap();
        let mut play = Play::new(&lib.effect("b").unwrap(), 3);
        for i in 0..200 {
            if i == 150 {
                play.finish();
            }
            play.step(1.0 / 30.0, &places());
            let mut q = Vec::new();
            play.draw(&view(), &mut q);
            assert!(q.len() <= 9);
            assert!((i < 5 || i >= 150) || q.len() > 5, "{i}: {}", q.len());
            assert!(q.iter().all(|q| length(sub(q.at[0], q.anchor.unwrap())) < 3.2 * 1.42 * places().scale));
        }
        assert!(play.done());
    }

    #[test]
    fn a_picture_that_is_not_there_is_refused() {
        let Err(err) = Library::parse(&TEXT.replace("picture = [0, 1, 2]", "picture = [0, 1, 9]"), sheet()) else { panic!("read") };
        assert!(err.contains("shot"), "{err}");
    }

    #[test]
    fn the_axes_of_the_file_come_back_to_the_worlds() {
        for v in [[1.0, 2.0, 3.0], [-4.0, 0.5, 0.0]] {
            assert_eq!(into_world(into_file(v)), v);
        }
        assert_eq!(into_world(UP), [0.0, 0.0, 1.0]);
        let f = towards([0.3, -0.4, 0.5]);
        assert!(dot(f[0], f[1]).abs() < 1e-6 && (dot(cross(f[0], f[1]), f[2]) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_flash_that_fills_the_view_is_dimmed_and_the_rest_is_not() {
        let quad = |half: f32, far: f32| Quad {
            at: [[-half, far, half], [half, far, half], [-half, far, -half], [half, far, -half]],
            uv: [0.0, 0.0, 1.0, 1.0],
            colour: [1.0; 3],
            alpha: [1.0; 4],
            sprite: 0,
            blend: Blend::Add,
            anchor: None,
            body: false,
            beam: false,
            hot: false,
            ball: None,
        };
        let mut q = vec![quad(10.0, 5.0); 6];
        q.push(quad(0.2, 5.0));
        temper(&mut q, [0.0; 3]);
        assert!(q[..6].iter().map(|q| q.alpha[0]).sum::<f32>() <= FILLS + 1e-3);
        assert_eq!(q[6].alpha, [1.0; 4]);
    }

    /// What the player saw of SUPER SPIRIT BOMB (12/12): its lightning without the ball. Its layers fill the view when the
    /// camera is near: they were brought to nothing with the flashes, and its blue went out after a second.
    #[test]
    fn a_great_ball_keeps_its_light_and_its_layers() {
        let quad = |half: f32, far: f32, body: bool| Quad {
            at: [[-half, far, half], [half, far, half], [-half, far, -half], [half, far, -half]],
            uv: [0.0, 0.0, 1.0, 1.0],
            colour: [1.0; 3],
            alpha: [0.5; 4],
            sprite: 0,
            blend: Blend::Add,
            anchor: Some([0.0, far, 0.0]),
            body,
            beam: false,
            hot: false,
            ball: None,
        };
        // Twelve layers of a ball ten metres round, seen from nine: whole; the flashes there at the same time are not.
        let mut q: Vec<Quad> = (0..12).map(|_| quad(10.0, 9.0, true)).chain((0..12).map(|_| quad(10.0, 9.0, false))).collect();
        temper(&mut q, [0.0; 3]);
        assert!(q[..12].iter().all(|q| q.alpha == [0.5; 4]), "{:?}", q[0].alpha);
        assert!(q[12..].iter().map(|q| q.alpha[0]).sum::<f32>() <= FILLS + 1e-3);
        // A beam among as many flashes stays lit; they do not.
        let mut q: Vec<Quad> = (0..12).map(|i| Quad { beam: i == 0, ..quad(10.0, 9.0, false) }).collect();
        temper(&mut q, [0.0; 3]);
        assert!(q[0].alpha[0] > 0.1 && q[1].alpha[0] < 0.1, "{:?} {:?}", q[0].alpha, q[1].alpha);
        // His eyes in it: less, never nothing.
        let mut q = vec![quad(10.0, 0.5, true)];
        temper(&mut q, [0.0; 3]);
        assert!((0.1..0.3).contains(&q[0].alpha[0]), "{:?}", q[0].alpha);
        // A card told to go back to its last key stays at it.
        let key = |at: f32| Key { at, place: [0.0; 3], turn: [0.0; 3], scale: [1.0; 3], colour: [1.0; 4] };
        let card = |again| Card { picture: 0, blend: Blend::Add, speed: 1.0, length: 1.0, facing: true, turning: false, four: false, shake: [0.0; 2], again, grid: [1, 1], cell: 0.0, any_cell: false, keys: vec![key(0.0), key(0.3), key(1.0)] };
        assert_eq!(card_time(&card(Some((2, 2, -1))), 60.0), Some(1.0));
        assert_eq!(card_time(&card(None), 60.0), None);
    }

    /// The same on the player's own file: from the gathering to the throw there is always a ball, whole.
    #[test]
    #[ignore = "reads the player's effects: needs LARP_MOD_VFX"]
    fn super_spirit_bomb_has_its_ball_from_end_to_end() {
        let lib = load().expect("LARP_MOD_VFX");
        let effect = lib.effect("base_tech3").expect("base_tech3");
        for event in [Event::Start, Event::Fire] {
            let mut play = Play::moment(&effect, event, 3, f32::MAX);
            for n in 0..300 {
                play.step(1.0 / 60.0, &places());
                let mut quads = Vec::new();
                play.draw(&view(), &mut quads);
                let light: f32 = quads.iter().filter(|q| q.body).map(|q| q.alpha[0]).sum();
                assert!(n < 12 || light > 2.0, "{event:?} {n}: {light}");
                assert!(quads.len() < MOST_QUADS / 2, "{n}: {}", quads.len());
            }
        }
    }

    #[test]
    fn a_moment_plays_only_what_its_event_begins() {
        let lib = Library::parse(TEXT, sheet()).unwrap();
        let mut play = Play::moment(&lib.effect("shot").unwrap(), Event::Fire, 1, 0.2);
        let mut q = Vec::new();
        for _ in 0..4 {
            play.step(0.04, &places());
            play.draw(&view(), &mut q);
        }
        assert!(!q.is_empty() && q.iter().all(|q| q.anchor.is_none()), "the beam, none of the sparks of its start");
        for _ in 0..12 {
            play.step(0.04, &places());
        }
        assert!(play.done());
    }

    #[test]
    fn the_lightning_stays_on_the_body_and_leaves() {
        let kit = Arc::new(AuraKit { bolt: vec![0, 1], ..Default::default() });
        let mut arcs = Arcs::new(&kit, 3).unwrap();
        let body = Body(std::array::from_fn(|i| [0.0, 0.0, i as f32 * 0.1]));
        let mut q = Vec::new();
        for _ in 0..120 {
            arcs.step(1.0 / 60.0, &body, true, true);
            q.clear();
            arcs.draw(&view(), 1.0, &mut q);
            assert!(q.len() <= MOST_ARCS * 10);
            assert!(q.iter().flat_map(|q| q.at).all(|p| p[0].abs() < 0.6 && (-0.6..2.0).contains(&p[2])), "{q:?}");
        }
        assert!(!q.is_empty());
        for _ in 0..70 {
            arcs.step(1.0 / 60.0, &body, false, false);
        }
        q.clear();
        arcs.draw(&view(), 1.0, &mut q);
        assert!(q.is_empty());
    }

    /// The player's own file, when it is there (`LARP_VFX_FILES`): every effect plays and ends.
    #[test]
    fn the_players_effects_all_play_and_end() {
        let Some(dir) = std::env::var_os("LARP_VFX_FILES").map(PathBuf::from) else { return };
        let sheet = Sheet::parse(std::fs::read(dir.join("bt3.vspr")).unwrap()).unwrap();
        let lib = Library::parse(&std::fs::read_to_string(dir.join("bt3.toml")).unwrap(), sheet).unwrap();
        let mut names: Vec<_> = lib.names().cloned().collect();
        names.sort();
        for name in names {
            let mut play = Play::new(&lib.effect(&name).unwrap(), 5);
            let (mut most, mut took) = (0, std::time::Duration::ZERO);
            for i in 0..400 {
                match i {
                    60 => play.signal(Event::Fire),
                    70 => {
                        play.signal(Event::Touch);
                        play.signal(Event::Land);
                    }
                    200 => play.signal(Event::Stop),
                    230 => play.finish(),
                    _ => {}
                }
                let mut q = Vec::new();
                let begun = std::time::Instant::now();
                play.step(1.0 / 60.0, &places());
                play.draw(&view(), &mut q);
                took = took.max(begun.elapsed());
                most = most.max(q.len());
                assert!(q.iter().all(|q| q.sprite < lib.sheet.count() || q.sprite == PLAIN), "{name}");
            }
            assert!(most > 0, "{name} shows nothing");
            assert!(play.done(), "{name} does not end");
            println!("{name}: {most} squares at most, {:.2} ms at worst", took.as_secs_f32() * 1000.0);
        }
        let body = Body([[0.1, 0.0, 0.1], [-0.1, 0.0, 0.1], [0.1, 0.0, 0.5], [-0.1, 0.0, 0.5], [0.1, 0.0, 1.0], [-0.1, 0.0, 1.0], [0.05, 0.0, 1.5], [-0.05, 0.0, 1.5], [0.2, 0.0, 1.45], [-0.2, 0.0, 1.45], [0.0, 0.0, 1.55], [0.0, 0.0, 1.3], [0.0, 0.0, 1.7]]);
        for style in [5, 8, 9, 10] {
            let mut aura = Aura::new(&lib.aura, style, 4).expect("the aura's numbers");
            for _ in 0..300 {
                aura.step(1.0 / 60.0, &body, true, 1.0, false);
            }
            let mut q = Vec::new();
            aura.draw(&view(), 1.0, 1.0, &mut q);
            assert!((10..120).contains(&q.len()), "style {style}: {} flames", q.len());
            for _ in 0..60 {
                aura.step(1.0 / 60.0, &body, false, 1.0, false);
            }
            assert!(!aura.lit());
        }
    }
}
