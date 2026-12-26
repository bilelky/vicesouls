//! What an actor can do, read from a text the host gives (docs/MOVESET.md): its actions, each on a clip of frames 60 a
//! second, with events at frames and links to what may follow; its shots; its blows. Nothing here knows whose they are.
#![forbid(unsafe_code)]

use crate::abi::*;
use std::collections::HashMap;

type V3 = [f32; 3];
use toml::{Table, Value};

/// The most techniques of a moveset.
pub const MOST_SLOTS: u32 = 16;

#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// A button down this long (frames) is held, shorter is a tap.
    pub hold: u32,
    /// How long a press is remembered.
    pub buffer: u32,
    pub seek: f32,
    /// From this blow of a combo on, each takes `combo_step` less, never under `combo_floor`.
    pub combo_from: u32,
    pub combo_step: f32,
    pub combo_floor: f32,
    pub behind: f32,
    /// The aim this far up or down (sine) takes a move's other versions.
    pub pitch: f32,
    /// What its guard lets through of a blow, the push from which a blow breaks it (m/s).
    pub guarded: f32,
    pub crush: f32,
}

/// What its actions cost it, and how it comes back (`[energy]`). A second is 60 steps.
#[derive(Clone, Copy, Debug)]
pub struct Energy {
    pub most: f32,
    pub start: f32,
    /// A second: while it recharges, and by itself as long as it has less than `regen_limit`.
    pub charge: f32,
    pub regen: f32,
    pub regen_limit: f32,
    /// Stocks: the most, at the start, and how many come by themselves in a second.
    pub stocks_most: f32,
    pub stocks_start: f32,
    pub stocks_gain: f32,
    /// Full and with a stock, going on recharging fills another gauge in so many steps; full, it takes a stock and the
    /// powered-up mode lasts so many (0: none).
    pub power_charge: u32,
    pub power_lasts: u32,
    /// Stocks of another kind, apart from the others: the most, at the start, how many come by themselves in a second.
    pub spares_most: f32,
    pub spares_start: f32,
    pub spares_gain: f32,
}

/// The strength of its guard (`[guard]`): what its guard stops wears it, at nothing it opens.
#[derive(Clone, Copy, Debug)]
pub struct Guarding {
    pub most: f32,
    /// A second, once it has not guarded anything for `after` steps.
    pub regen: f32,
    pub after: u32,
}

/// A body its actor calls (`[helper.x]`): a double, something summoned. It comes, goes to the one it is for, does what it came
/// for (`rounds` times) and goes.
#[derive(Clone, Debug)]
pub struct Helper {
    /// Each a clip and its frames (0 frames: none).
    pub comes: (usize, u32),
    pub runs: usize,
    pub does: (usize, u32),
    pub goes: (usize, u32),
    /// What it can take before it is gone (0: nothing touches it).
    pub life: f32,
    /// The steps it is there at most.
    pub lasts: u32,
    /// Metres a second; how near it stops (from middle to middle less the other's width).
    pub pace: f32,
    pub arm: f32,
    /// Its blows: frame, which.
    pub blows: Vec<(u32, usize)>,
    /// Above 0: they reach whoever is this near, all round it.
    pub around: f32,
    pub rounds: u32,
    /// The most of them its actor has at once: one more, and the oldest goes.
    pub most: usize,
    pub radius: f32,
    /// Half of how tall it is, over its width.
    pub half: f32,
    /// It goes nowhere by itself: it stays this far from its actor (right, ahead, up), turned as it is, `does` again and
    /// again, until its time is over.
    pub follows: Option<V3>,
    /// The part of what its actor is dealt that it takes instead; what is left moves its actor no more.
    pub shelters: f32,
    /// What its actor has it do meanwhile (`[[helper.x.orders]]`).
    pub orders: Vec<Order>,
}

/// Something one that follows does when told: its name, a clip and its frames, its blows.
#[derive(Clone, Debug)]
pub struct Order {
    pub name: String,
    pub clip: usize,
    pub frames: u32,
    pub blows: Vec<(u32, usize)>,
}

/// What a blow leaves on whom it lands on (`[mark.x]`).
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub steps: u32,
    /// Its points, each `every` steps.
    pub every: u32,
    pub damage: f32,
    /// It does nothing meanwhile; what it plays; the steps a press of its takes off.
    pub holds: bool,
    pub clip: Option<usize>,
    pub struggle: u32,
    /// What ends it before its time: a blow, what it does to be rid of it, whoever left it hurt or out.
    pub by_hit: bool,
    pub by_dodge: bool,
    pub by_recharge: bool,
    pub by_owner: bool,
    /// Left through its guard too.
    pub through: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// The energy it takes when it leaves.
    pub cost: f32,
    pub damage: f32,
    pub speed: f32,
    /// Radians a second towards its target.
    pub turn: f32,
    pub life: u32,
    pub push: f32,
    pub radius: f32,
    /// Where it ends on something, whoever is this near takes this blow.
    pub blast: Option<(usize, f32)>,
    pub react: u32,
    /// Its damage in its actor's powered-up mode, times this.
    pub powered: f32,
    /// In the time its actor has stopped, it stays this far before whoever it would reach, until time goes on (0: it
    /// strikes).
    pub hangs: f32,
    pub mark: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct Blow {
    /// It leaves from its actor's other body (a Stand), where it has one.
    pub other: bool,
    /// The energy it gives when it lands.
    pub gain: f32,
    pub damage: f32,
    pub push: f32,
    pub reach: f32,
    pub react: u32,
    pub stop: u32,
    /// Whom it sends off goes this far to the right of its way (radians).
    pub yaw: f32,
    /// Its damage in its actor's powered-up mode, times this.
    pub powered: f32,
    /// How far over and under it reaches.
    pub tall: f32,
    /// What it leaves on whom it lands on.
    pub mark: Option<usize>,
    /// For so many steps whom it lands on gets out of it by no button: the next blow of a technique finds them there.
    pub firm: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum On {
    /// A press remembered.
    Press,
    /// Let go before it was held.
    Tap,
    /// Just held.
    Hold,
    /// Down now.
    Held,
    /// Not down now.
    Free,
    End,
    /// At `after`, whatever is done.
    After,
    /// Its target is at arm's length, or there is none any more.
    Near,
    /// There is a wall right before it; there is none any more.
    Walled,
    Unwalled,
    /// No energy left.
    Dry,
    /// It goes nowhere: something stands in its way.
    Blocked,
    /// A shot of its own has just reached someone, who is its target from now on: what follows takes the blow's place.
    Met,
    /// None of its shots flies any more.
    Spent,
    /// It was hurt since the last step: whoever did it (the one it is locked on to, else the nearest) is its target.
    Struck,
    /// It was thrown down and is up again.
    Risen,
    /// The way asked for turned by `angle` at once while it faces where it goes.
    Turn,
    /// Sent off, it meets the ground, a wall; its life is over; a scene that held it lets it go.
    Ground,
    Wall,
    Out,
    Loose,
    /// The hold of two is broken: from it for who held, from the start for who was held.
    Broken,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir {
    Any,
    /// The stick at rest.
    None,
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub struct Link {
    pub on: On,
    pub button: u32,
    pub dir: Dir,
    pub to: usize,
    pub after: u32,
    pub landed: bool,
    /// Only while fewer than these were made in a row.
    pub until_row: Option<u32>,
    /// Only with this share of its life left at most (a life that is the host's says nothing: always).
    pub under: Option<f32>,
    /// `near`: this far, centre to centre (0: at arm's length).
    pub within: f32,
    /// Only with (or without) someone its action would take as a target; only on foot (or in the air).
    pub target: Option<bool>,
    pub grounded: Option<bool>,
    /// Only this soon in its action (frames); `struck`: only by a heavy blow; `turn`: its least angle (radians).
    pub before: Option<u32>,
    pub hard: bool,
    /// `struck`: only by somebody behind it (or not).
    pub behind: Option<bool>,
    pub angle: f32,
    /// `Struck`: only by a blow that does this. Sent off: only at this pace at least, and what it keeps of it.
    pub react: Option<u32>,
    pub faster: f32,
    pub keep: f32,
}

#[derive(Clone, Debug)]
pub enum Do {
    /// `off`: its way turned from the aim, right and up (radians).
    /// `rise`: from so many metres over the hands, down to its target (or the ground ahead).
    Fire { hand: u32, shots: Vec<usize>, off: [f32; 2], rise: f32 },
    /// `powered`: the one of a whole charge in the powered-up mode.
    Strike { blows: Vec<usize>, part: usize, powered: Option<usize> },
    Rest,
    /// Its target takes the blow, wherever it stands.
    Hit { blow: usize },
    /// A mark for the host, by its name.
    Cue(usize),
    /// In a scene: it stays where it is until it comes back, at once where the scene has it then.
    Leave,
    Come,
    /// At its target at once, behind it, this far.
    Blink { gap: f32 },
    /// Whoever is this near takes the blow, all round it.
    Burst { blow: usize, radius: f32 },
    /// Its blows and its shots are worth so much more for so many steps.
    Boost { blows: f32, shots: f32, steps: u32 },
    /// Energy and stocks given; `power`: the powered-up mode at once, without its stock.
    /// `weakens`: once that mode is over it is slow to recharge until its energy is whole again.
    Gain { energy: f32, stocks: f32, power: bool, weakens: bool },
    /// For so many steps, the next thing that hurts it does not, and it answers by this action. `again`: so does whatever
    /// comes after, until they are over, by each of the actions in turn.
    Sense { to: Vec<usize>, steps: u32, again: bool },
    /// Time stands still for everyone else for so many steps.
    Stop { steps: u32 },
    /// A helper comes, this far to its right and ahead of it.
    /// `instead`: in the place of another, which goes at once (what it becomes).
    Call { helper: usize, right: f32, ahead: f32, instead: Option<usize> },
    /// One that follows it does what it is told.
    Order { helper: usize, order: usize },
    /// It and its target (or the first of its helpers of a kind) each stand where the other stood.
    Swap { helper: Option<usize> },
    /// It becomes another form, by its name: the host's to do.
    Form(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    Keep,
    Aim,
    Target,
    /// Its target, its shots going to it; the aim when there is none.
    Foe,
    /// The way the stick asks for, seen along the aim.
    Run,
}

/// The place a scene is told from, when one comes before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    /// The one that has its target where the scene before left it.
    #[default]
    Target,
    /// That of the scene before: both go on in it.
    Same,
    /// Its target's, its height that of someone who stands on the ground: the fall before it ends there.
    Ground,
}

#[derive(Clone, Debug)]
pub struct Action {
    /// Metres a second on the wall before it, as the stick says: up and down, along it (0: it does not go on walls).
    pub clings: f32,
    /// Level, up, down.
    pub clips: [usize; 3],
    pub frames: u32,
    pub looped: bool,
    pub fade: f32,
    pub face: Face,
    pub events: Vec<(u32, Do)>,
    pub links: Vec<Link>,
    /// Frames for a whole charge while it runs (0: none).
    pub charge: u32,
    /// The charges from which the second, the third shot or blow of an event is taken.
    pub levels: Vec<f32>,
    /// Metres a second towards its target, until it is at arm's length.
    pub lunge: f32,
    /// How near that takes it, from middle to middle less its target's width (0: an arm's length); from there its blows
    /// reach (those of a Stand).
    pub arm: f32,
    /// Metres a second back from a target nearer than that: who lets his Stand strike makes room for it.
    pub gives: f32,
    pub seek: bool,
    /// How far it takes a target from (the rules' when it says none).
    pub seek_far: f32,
    /// Above 0: only who is this near the aim (a cosine), the nearest to it first.
    pub cone: f32,
    /// Metres a second along the aim.
    pub run: f32,
    /// `run` only while the stick is pushed: let go, it stays where it is.
    pub steered: bool,
    /// `lunge` and `run` from this frame on.
    pub moves_from: u32,
    /// From this frame on, what is left of it is only its body coming to rest: the stick pushed, it is over.
    pub leaves: Option<u32>,
    /// Where it goes by itself: (frame, right, ahead) from where it began, in its own way then.
    pub path: Vec<(u32, f32, f32)>,
    /// Where a scene has it and its target, by frame: right, ahead, up, from a place that puts the target where it is
    /// as it begins. One after another keep their heading. Without its target the scene is over.
    pub scene: Vec<(u32, [f32; 3], [f32; 3])>,
    /// Where that scene stands after another.
    pub origin: Origin,
    /// Energy it takes a second.
    pub drain: f32,
    /// Its time stands at this frame while the target is further than the blow reaches, this many frames at most.
    pub wait: Option<(u32, u32)>,
    pub row: bool,
    pub fresh_row: bool,
    /// What beginning it takes, and the least it takes to begin (its first shot's cost with it).
    pub cost: f32,
    pub stocks: f32,
    pub needs: f32,
    pub spares: f32,
    /// Only in the powered-up mode.
    pub powered: bool,
    /// Its energy comes back while it runs.
    pub recharge: bool,
    /// No technique takes its place while it runs.
    pub commits: bool,
    /// Its blow, met by another like it, begins an exchange of blows (`[trade]`).
    pub trades: bool,
    /// What hurts it while it runs does not.
    pub guards: bool,
    /// Frames for a whole charge in the powered-up mode (0: as ever).
    pub charge_powered: u32,
    /// Facing the way asked for, it turns there this fast (radians a step; 0: at once).
    pub turns: f32,
    /// What the one its scene holds plays meanwhile.
    pub victim: Option<usize>,
    /// Which way its scene has the one held look, from such a frame on: degrees to the right of the scene's own way (none: along
    /// it, what a movement of two that turns the one held by itself asks for).
    pub looks: Vec<(u32, f32)>,
    /// For how many frames of its scene the one held can still get out of it (0: not at all).
    pub breaks: u32,
    /// Its body goes as the blow sent it: how much it falls (m/s, each second), how much of its pace it loses (a second).
    pub flung: Option<(f32, f32)>,
    /// In the air by itself, falling and slowing as one sent off does: from a leap (m/s up, and where the stick asks), or as
    /// what it did before had it.
    pub air: Option<(f32, f32)>,
    pub leap: Option<[f32; 2]>,
    /// It is on the ground, down: its life over, it stays so.
    pub down: bool,
    /// The frames nothing touches it.
    pub untouched: Option<(u32, u32)>,
}

/// Who it can lock on to (`[lock]`): the nearest to its aim within `cone` (a cosine), else whoever is within `near`.
#[derive(Clone, Copy, Debug)]
pub struct Lock {
    pub far: f32,
    pub near: f32,
    pub cone: f32,
    /// Steps it may be out of sight of the host's list before it is lost.
    pub lost: u32,
}

/// Two who strike at the same moment trade blows (`[trade]`): what each plays meanwhile (the first, the other), what the one
/// who wins does, how the one who loses is sent off by it.
#[derive(Clone, Copy, Debug)]
pub struct Trade {
    pub plays: [usize; 2],
    pub win: usize,
    pub lose: usize,
    /// Metres between them.
    pub apart: f32,
    /// How many frames apart their two blows may be.
    pub within: u32,
    /// What one push a second more than the other's is worth, in shares a second; after how many steps it weighs more and more.
    pub pace: f32,
    pub lasts: u32,
    /// Steps before another may begin.
    pub again: u32,
}

/// What does a technique: one of the moveset's actions, the host itself (by this name), or nothing yet.
#[derive(Clone, Debug, PartialEq)]
pub enum Does {
    Action(usize),
    Host(String),
    /// The host's for an actor whose buttons are the host's; this action for one with a pilot of its own.
    Either(usize, String),
    Nothing,
}

/// A technique its actor has at hand, by its slot (`[[technique]]`).
#[derive(Clone, Debug)]
pub struct Technique {
    pub slot: u32,
    pub name: String,
    /// The moveset's own word for what sort it is.
    pub kind: String,
    pub energy: f32,
    /// What it takes of it as it begins (the rest is an action's `cost`).
    pub pays: f32,
    pub stocks: f32,
    pub powered: bool,
    /// Only with this share of its life left at most.
    pub under: Option<f32>,
    /// Somebody to do it to is needed, this far at most.
    pub target: Option<f32>,
    /// How far its shots go before the one they go to has had the time to leave (metres): a pilot does not do it from
    /// further. Infinite without any.
    pub near: f32,
    pub does: Does,
}

#[derive(Debug)]
pub struct Moveset {
    pub rules: Rules,
    pub energy: Option<Energy>,
    pub clips: Vec<String>,
    pub shot_names: Vec<String>,
    pub action_names: Vec<String>,
    /// The marks' names.
    pub cues: Vec<String>,
    /// What it calls its energy, its stocks, its spares; the forms it becomes; its helpers.
    pub words: Vec<String>,
    pub forms: Vec<String>,
    pub helper_names: Vec<String>,
    pub helpers: Vec<Helper>,
    pub mark_names: Vec<String>,
    pub marks: Vec<Mark>,
    pub guard: Option<Guarding>,
    pub lock: Option<Lock>,
    pub trade: Option<Trade>,
    pub techniques: Vec<Technique>,
    pub shots: Vec<Shot>,
    pub blows: Vec<Blow>,
    pub actions: Vec<Action>,
    pub start: Vec<Link>,
}

/// The seconds a shot is given to get to whom it is meant for.
const IN_TIME: f32 = 1.5;

/// [`Technique::near`] of one that begins with `first`: the shots of it and of what follows it by itself.
fn reached(actions: &[Action], shots: &[Shot], first: usize) -> f32 {
    let (mut seen, mut next, mut near) = (vec![false; actions.len()], vec![first], f32::INFINITY);
    while let Some(i) = next.pop() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let a = &actions[i];
        for s in a.events.iter().filter_map(|e| if let Do::Fire { shots, .. } = &e.1 { Some(shots) } else { None }).flatten() {
            near = near.min(shots[*s].speed * (shots[*s].life as f32 / 60.0).min(IN_TIME) + shots[*s].radius);
        }
        next.extend(a.links.iter().filter(|l| matches!(l.on, On::End | On::After)).map(|l| l.to));
    }
    near
}

struct At<'a>(&'a Table, String);

impl At<'_> {
    fn bad<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("{}: {what}", self.1))
    }
    fn number(&self, key: &str, default: Option<f32>) -> Result<f32, String> {
        match (self.0.get(key), default) {
            (Some(Value::Float(f)), _) if f.is_finite() => Ok(*f as f32),
            (Some(Value::Integer(i)), _) => Ok(*i as f32),
            (None, Some(d)) => Ok(d),
            _ => self.bad(&format!("`{key}` is not a number")),
        }
    }
    fn positive(&self, key: &str, default: Option<f32>) -> Result<f32, String> {
        let v = self.number(key, default)?;
        if (0.0..=1.0e6).contains(&v) { Ok(v) } else { self.bad(&format!("`{key}` = {v}")) }
    }
    fn frames(&self, key: &str, default: Option<u32>) -> Result<u32, String> {
        Ok(self.positive(key, default.map(|d| d as f32))?.min(36_000.0) as u32)
    }
    fn text(&self, key: &str) -> Result<&str, String> {
        self.0.get(key).and_then(Value::as_str).ok_or_else(|| format!("{}: `{key}` is not a text", self.1))
    }
    fn flag(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }
    fn list(&self, key: &str) -> Result<Vec<At<'_>>, String> {
        let Some(v) = self.0.get(key) else { return Ok(Vec::new()) };
        let Some(v) = v.as_array() else { return self.bad(&format!("`{key}` is not a list")) };
        v.iter().enumerate().map(|(i, x)| x.as_table().map(|t| At(t, format!("{} {key}[{i}]", self.1))).ok_or_else(|| format!("{} {key}[{i}] is not a table", self.1))).collect()
    }
    /// Names looked up in `known`.
    fn names(&self, key: &str, known: &HashMap<&str, usize>) -> Result<Vec<usize>, String> {
        let Some(v) = self.0.get(key).and_then(Value::as_array) else { return self.bad(&format!("`{key}` is not a list")) };
        let found: Vec<usize> = v.iter().map(|x| x.as_str().and_then(|n| known.get(n).copied()).ok_or_else(|| format!("{}: `{key}` {x} is unknown", self.1))).collect::<Result<_, _>>()?;
        if found.is_empty() { self.bad(&format!("`{key}` is empty")) } else { Ok(found) }
    }
}

fn tables<'a>(doc: &'a Table, key: &str) -> Result<Vec<(&'a str, At<'a>)>, String> {
    let Some(v) = doc.get(key) else { return Ok(Vec::new()) };
    let Some(v) = v.as_table() else { return Err(format!("[{key}] is not a table")) };
    v.iter().map(|(n, x)| x.as_table().map(|t| (n.as_str(), At(t, format!("[{key}.{n}]")))).ok_or_else(|| format!("[{key}.{n}] is not a table"))).collect()
}

fn index<'a>(of: &[(&'a str, At<'a>)]) -> HashMap<&'a str, usize> {
    of.iter().enumerate().map(|(i, x)| (x.0, i)).collect()
}

/// How a blow is taken, by its name.
fn react(t: &At) -> Result<u32, String> {
    Ok(match t.text("react")? {
        "stagger" => VS_REACT_STAGGER,
        "launch" => VS_REACT_LAUNCH,
        "lift" => VS_REACT_LIFT,
        "slam" => VS_REACT_SLAM,
        "bind" => VS_REACT_BIND,
        "none" => VS_REACT_NONE,
        r => return t.bad(&format!("`react` = {r}")),
    })
}

/// `under`: a share of its life.
fn share(t: &At) -> Result<Option<f32>, String> {
    if t.0.contains_key("under") { Ok(Some(t.positive("under", None)?.min(1.0))) } else { Ok(None) }
}

fn link(t: &At, actions: &HashMap<&str, usize>) -> Result<Link, String> {
    let on = match t.text("on")? {
        "press" => On::Press,
        "tap" => On::Tap,
        "hold" => On::Hold,
        "held" => On::Held,
        "free" => On::Free,
        "end" => On::End,
        "after" => On::After,
        "near" => On::Near,
        "dry" => On::Dry,
        "walled" => On::Walled,
        "unwalled" => On::Unwalled,
        "blocked" => On::Blocked,
        "met" => On::Met,
        "spent" => On::Spent,
        "struck" => On::Struck,
        "risen" => On::Risen,
        "turn" => On::Turn,
        "ground" => On::Ground,
        "wall" => On::Wall,
        "out" => On::Out,
        "loose" => On::Loose,
        "broken" => On::Broken,
        o => return t.bad(&format!("`on` = {o}")),
    };
    let button = match t.0.get("button").and_then(Value::as_str) {
        Some("strike") => VS_BUTTON_STRIKE,
        Some("ki") => VS_BUTTON_KI,
        Some("volley") => VS_BUTTON_VOLLEY,
        Some("charge") => VS_BUTTON_CHARGE,
        Some("dodge") => VS_BUTTON_DODGE,
        Some("guard") => VS_BUTTON_GUARD,
        Some("pose") => VS_BUTTON_POSE,
        Some("fly") => VS_BUTTON_FLY,
        None if matches!(on, On::End | On::After | On::Near | On::Dry | On::Walled | On::Unwalled | On::Blocked | On::Met | On::Spent | On::Struck | On::Risen | On::Turn | On::Ground | On::Wall | On::Out | On::Loose | On::Broken) => 0,
        b => return t.bad(&format!("`button` = {b:?}")),
    };
    let dir = match t.0.get("dir").and_then(Value::as_str) {
        None => Dir::Any,
        Some("none") => Dir::None,
        Some("up") => Dir::Up,
        Some("down") => Dir::Down,
        Some("left") => Dir::Left,
        Some("right") => Dir::Right,
        Some(d) => return t.bad(&format!("`dir` = {d}")),
    };
    let either = |key: &str| t.0.get(key).and_then(Value::as_bool);
    let under = share(t)?;
    let to = t.text("to")?;
    let Some(&to) = actions.get(to) else { return t.bad(&format!("no action {to}")) };
    Ok(Link { on, button, dir, to, under, after: t.frames("after", Some(0))?, landed: t.flag("landed"), until_row: if t.0.contains_key("until_row") { Some(t.frames("until_row", None)?) } else { None }, within: t.positive("within", Some(0.0))?, target: either("target"), grounded: either("grounded"), before: if t.0.contains_key("before") { Some(t.frames("before", None)?) } else { None }, hard: t.flag("hard"), behind: either("behind"), angle: t.positive("angle", Some(120.0))?.to_radians(), react: if t.0.contains_key("react") { Some(react(t)?) } else { None }, faster: t.positive("faster", Some(0.0))?, keep: t.positive("keep", Some(1.0))? })
}

impl Moveset {
    pub fn read(text: &str) -> Result<Moveset, String> {
        let doc: Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        if doc.get("schema").and_then(Value::as_integer) != Some(1) {
            return Err("schema: 1 is the one known".into());
        }
        let none = Table::new();
        let r = At(doc.get("rules").and_then(Value::as_table).unwrap_or(&none), "[rules]".into());
        let rules = Rules {
            hold: r.frames("hold_frames", Some(12))?.max(1),
            buffer: r.frames("buffer_frames", Some(15))?,
            seek: r.positive("seek", Some(8.0))?,
            combo_from: r.frames("combo_from", Some(36_000))?,
            combo_step: r.positive("combo_step", Some(0.0))?,
            combo_floor: r.positive("combo_floor", Some(1.0))?,
            behind: r.positive("behind", Some(1.0))?,
            pitch: r.positive("pitch_deg", Some(20.0))?.to_radians().sin(),
            guarded: r.positive("guarded", Some(0.0))?.min(1.0),
            crush: r.positive("crush", Some(40.0))?,
        };
        let energy = match doc.get("energy").and_then(Value::as_table) {
            None => None,
            Some(e) => {
                let e = At(e, "[energy]".into());
                let most = e.positive("most", None)?;
                if most <= 0.0 {
                    return e.bad("`most` is nothing");
                }
                let stocks_most = e.positive("stocks_most", Some(0.0))?;
                let spares_most = e.positive("spares_most", Some(0.0))?;
                Some(Energy {
                    most,
                    start: e.positive("start", Some(most))?.min(most),
                    charge: e.positive("charge", Some(0.0))?,
                    regen: e.positive("regen", Some(0.0))?,
                    regen_limit: e.positive("regen_limit", Some(most))?.min(most),
                    stocks_most,
                    stocks_start: e.positive("stocks_start", Some(0.0))?.min(stocks_most),
                    stocks_gain: e.positive("stocks_gain", Some(0.0))?,
                    spares_most,
                    spares_start: e.positive("spares_start", Some(spares_most))?.min(spares_most),
                    spares_gain: e.positive("spares_gain", Some(0.0))?,
                    power_charge: (e.positive("power_charge_s", Some(0.0))? * 60.0).min(36_000.0) as u32,
                    power_lasts: (e.positive("power_s", Some(0.0))? * 60.0).min(36_000.0) as u32,
                })
            }
        };
        let words = ["name", "stocks_name", "spares_name"].map(|k| doc.get("energy").and_then(|e| e.get(k)).and_then(Value::as_str).unwrap_or_default().to_owned()).to_vec();
        let guard = match doc.get("guard").and_then(Value::as_table) {
            None => None,
            Some(g) => {
                let g = At(g, "[guard]".into());
                let most = g.positive("most", None)?;
                if most <= 0.0 {
                    return g.bad("`most` is nothing");
                }
                Some(Guarding { most, regen: g.positive("regen", Some(0.0))?, after: (g.positive("after_s", Some(1.0))? * 60.0).min(36_000.0) as u32 })
            }
        };
        let (shots, blows, actions, helpers, marks) = (tables(&doc, "shot")?, tables(&doc, "blow")?, tables(&doc, "action")?, tables(&doc, "helper")?, tables(&doc, "mark")?);
        let (of_shot, of_blow, of_action, of_helper, of_mark) = (index(&shots), index(&blows), index(&actions), index(&helpers), index(&marks));
        let mark = |t: &At| match t.0.get("mark").map(Value::as_str) {
            None => Ok(None),
            Some(Some(m)) if of_mark.contains_key(m) => Ok(Some(of_mark[m])),
            m => t.bad(&format!("`mark` = {m:?}")),
        };
        let shot_names = shots.iter().map(|s| s.0.to_owned()).collect();
        let shots = shots
            .iter()
            .map(|(_, t)| {
                Ok(Shot {
                    cost: t.positive("cost", Some(0.0))?,
                    damage: t.positive("damage", None)?,
                    speed: t.positive("speed", None)?,
                    turn: t.positive("turn", Some(0.0))?.to_radians(),
                    life: (t.positive("life", None)? * 60.0).clamp(1.0, 3_600.0) as u32,
                    push: t.positive("push", Some(0.0))?,
                    radius: t.positive("radius", Some(0.3))?,
                    powered: t.positive("powered", Some(1.0))?,
                    hangs: t.positive("hangs", Some(0.0))?,
                    mark: mark(t)?,
                    react: if t.0.contains_key("react") { react(t)? } else { VS_REACT_STAGGER },
                    blast: match t.0.get("blast").and_then(Value::as_str) {
                        None => None,
                        Some(b) => Some((*of_blow.get(b).ok_or_else(|| format!("{}: no blow {b}", t.1))?, t.positive("blast_radius", None)?)),
                    },
                })
            })
            .collect::<Result<Vec<Shot>, String>>()?;
        let blows = blows
            .iter()
            .map(|(_, t)| {
                let react = react(t)?;
                Ok(Blow { tall: t.positive("tall", Some(1.6))?, mark: mark(t)?, other: t.flag("other"), powered: t.positive("powered", Some(1.0))?, gain: t.positive("gain", Some(0.0))?, damage: t.positive("damage", None)?, push: t.positive("push", Some(0.0))?, reach: t.positive("reach", None)?, react, stop: t.frames("stop_frames", Some(0))?.min(60), firm: t.frames("firm_frames", Some(0))?.min(255), yaw: t.number("yaw", Some(0.0))?.to_radians() })
            })
            .collect::<Result<_, String>>()?;
        let mut clips: Vec<String> = Vec::new();
        let mut clip = |n: &str| {
            clips.iter().position(|c| c == n).unwrap_or_else(|| {
                clips.push(n.to_owned());
                clips.len() - 1
            })
        };
        let seconds = |e: &At| Ok::<u32, String>((e.positive("seconds", None)? * 60.0).min(36_000.0) as u32);
        let left = marks
            .iter()
            .map(|(_, t)| {
                let holds = t.flag("holds");
                let damage = t.positive("damage", Some(0.0))?;
                if !holds && damage <= 0.0 {
                    return t.bad("it does nothing");
                }
                let ends: Vec<&str> = t.0.get("ends").and_then(Value::as_array).into_iter().flatten().map(|v| v.as_str().unwrap_or("?")).collect();
                if let Some(e) = ends.iter().find(|e| !["hit", "dodge", "recharge", "owner"].contains(e)) {
                    return t.bad(&format!("`ends` {e}"));
                }
                let steps = |key: &str, default: Option<f32>| Ok::<u32, String>((t.positive(key, default)? * 60.0).round().min(36_000.0) as u32);
                Ok(Mark {
                    steps: steps("lasts", None)?.max(1),
                    every: steps("every", Some(0.5))?.max(1),
                    damage,
                    holds,
                    clip: if t.0.contains_key("clip") { Some(clip(t.text("clip")?)) } else { None },
                    struggle: steps("struggle", Some(0.0))?,
                    by_hit: ends.contains(&"hit"),
                    by_dodge: ends.contains(&"dodge"),
                    by_recharge: ends.contains(&"recharge"),
                    by_owner: ends.contains(&"owner"),
                    through: t.flag("through"),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut bodies = Vec::new();
        for (_, t) in &helpers {
            let mut part = |key: &str| match (t.0.get(key), t.0.get(&format!("{key}_frames")).and_then(Value::as_integer)) {
                (None, None) => Ok((0, 0)),
                (Some(Value::String(c)), Some(n)) if (1..=36_000).contains(&n) => Ok((clip(c), n as u32)),
                _ => t.bad(&format!("`{key}`, `{key}_frames`")),
            };
            let (comes, does, goes) = (part("comes")?, part("does")?, part("goes")?);
            if does.1 == 0 {
                return t.bad("it does nothing");
            }
            let struck = |t: &At, frames: u32| {
                t.list("blows")?
                    .iter()
                    .map(|b| {
                        let which = b.text("blow")?;
                        let at = b.frames("at", None)?;
                        if at == 0 || at > frames {
                            return b.bad("`at` is not in what it does");
                        }
                        Ok((at, *of_blow.get(which).ok_or_else(|| format!("{}: no blow {which}", b.1))?))
                    })
                    .collect::<Result<Vec<_>, String>>()
            };
            let blows = struck(t, does.1)?;
            let follows: Option<V3> = match t.0.get("follows") {
                None => None,
                Some(v) => {
                    let n: Vec<f32> = v.as_array().into_iter().flatten().filter_map(|x| x.as_float().or(x.as_integer().map(|i| i as f64))).map(|f| f as f32).filter(|f| f.abs() <= 50.0).collect();
                    Some(n.try_into().map_err(|_| format!("{}: `follows` is not three numbers", t.1))?)
                }
            };
            let mut orders = Vec::new();
            for o in t.list("orders")? {
                let frames = o.frames("frames", None)?.max(1);
                orders.push(Order { name: o.text("name")?.to_owned(), clip: clip(o.text("clip")?), frames, blows: struck(&o, frames)? });
            }
            let shelters = t.positive("shelters", Some(0.0))?.min(1.0);
            if follows.is_none() && (shelters > 0.0 || !orders.is_empty()) {
                return t.bad("`shelters`, `orders`: only one that follows");
            }
            let pace = t.positive("pace", Some(0.0))?;
            let runs = if pace > 0.0 { clip(t.text("runs")?) } else { does.0 };
            bodies.push(Helper { comes, runs, does, goes, life: t.positive("life", Some(0.0))?, lasts: ((t.positive("lasts", None)? * 60.0) as u32).clamp(1, 36_000), pace, arm: t.positive("arm", Some(0.8))?, blows, around: t.positive("around", Some(0.0))?, rounds: t.frames("rounds", Some(1))?.max(1), most: t.frames("most", Some(4))?.clamp(1, 16) as usize, radius: t.positive("radius", Some(0.35))?, half: t.positive("half", Some(0.0))?, follows, shelters, orders });
        }
        let mut forms: Vec<String> = Vec::new();
        let mut made = Vec::new();
        let mut cues: Vec<String> = Vec::new();
        let helper = |e: &At, key: &str| match e.0.get(key).map(Value::as_str) {
            None => Ok(None),
            Some(Some(h)) if of_helper.contains_key(h) => Ok(Some(of_helper[h])),
            h => e.bad(&format!("`{key}` = {h:?}")),
        };
        for (_, t) in &actions {
            let level = clip(t.text("clip")?);
            let clips = match t.0.get("clips_by_pitch").and_then(Value::as_array) {
                None => [level; 3],
                Some(v) => match v.iter().map(Value::as_str).collect::<Option<Vec<_>>>().as_deref() {
                    Some([a, b, c]) => [clip(a), clip(b), clip(c)],
                    _ => return t.bad("`clips_by_pitch` is not three names"),
                },
            };
            let mut events = Vec::new();
            for e in t.list("events")? {
                let what = match e.text("do")? {
                    "fire" => Do::Fire { hand: ["right", "left", "both"].iter().position(|h| Ok(*h) == e.text("hand")).ok_or_else(|| format!("{}: `hand`", e.1))? as u32, shots: e.names("shot", &of_shot)?, off: [e.number("yaw", Some(0.0))?.to_radians(), e.number("pitch", Some(0.0))?.to_radians()], rise: e.positive("rise", Some(0.0))? },
                    "strike" => Do::Strike { blows: e.names("blow", &of_blow)?, part: e.frames("part", Some(0))? as usize, powered: if e.0.contains_key("powered") { Some(e.text("powered").ok().and_then(|b| of_blow.get(b).copied()).ok_or_else(|| format!("{}: `powered`", e.1))?) } else { None } },
                    "rest" => Do::Rest,
                    "hit" => Do::Hit { blow: e.text("blow").ok().and_then(|b| of_blow.get(b).copied()).ok_or_else(|| format!("{}: `blow`", e.1))? },
                    "cue" => {
                        let name = e.text("cue")?;
                        Do::Cue(cues.iter().position(|c| c == name).unwrap_or_else(|| {
                            cues.push(name.to_owned());
                            cues.len() - 1
                        }))
                    }
                    "leave" => Do::Leave,
                    "come" => Do::Come,
                    "blink" => Do::Blink { gap: e.positive("gap", Some(1.0))? },
                    "burst" => Do::Burst { blow: e.text("blow").ok().and_then(|b| of_blow.get(b).copied()).ok_or_else(|| format!("{}: `blow`", e.1))?, radius: e.positive("radius", None)? },
                    "boost" => Do::Boost { blows: e.positive("blows", Some(1.0))?, shots: e.positive("shots", Some(1.0))?, steps: seconds(&e)? },
                    "gain" => Do::Gain { energy: e.positive("energy", Some(0.0))?, stocks: e.positive("stocks", Some(0.0))?, power: e.flag("power"), weakens: e.flag("weakens") },
                    "sense" => {
                        let to = match e.0.get("to") {
                            Some(Value::Array(_)) => e.names("to", &of_action)?,
                            _ => vec![e.text("to").ok().and_then(|a| of_action.get(a).copied()).ok_or_else(|| format!("{}: `to`", e.1))?],
                        };
                        Do::Sense { to, steps: seconds(&e)?, again: e.flag("again") }
                    }
                    "call" => Do::Call { helper: e.text("helper").ok().and_then(|h| of_helper.get(h).copied()).ok_or_else(|| format!("{}: `helper`", e.1))?, right: e.number("right", Some(0.0))?, ahead: e.number("ahead", Some(0.0))?, instead: helper(&e, "instead")? },
                    "order" => {
                        let (Some(helper), order) = (helper(&e, "helper")?, e.text("order")?) else { return e.bad("`helper`") };
                        let Some(order) = bodies[helper].orders.iter().position(|o| o.name == order) else { return e.bad(&format!("`order` = {order}")) };
                        Do::Order { helper, order }
                    }
                    "swap" => Do::Swap { helper: helper(&e, "helper")? },
                    "form" => {
                        let name = e.text("form")?;
                        Do::Form(forms.iter().position(|f| f == name).unwrap_or_else(|| {
                            forms.push(name.to_owned());
                            forms.len() - 1
                        }))
                    }
                    "stop" => Do::Stop { steps: seconds(&e)?.max(1) },
                    d => return e.bad(&format!("`do` = {d}")),
                };
                events.push((e.frames("at", None)?, what));
            }
            events.sort_by_key(|e: &(u32, Do)| e.0);
            let wait = match t.0.get("wait").and_then(Value::as_table) {
                None => None,
                Some(w) => {
                    let w = At(w, format!("{} wait", t.1));
                    Some((w.frames("at", None)?, w.frames("most", None)?))
                }
            };
            let levels = match t.0.get("levels").and_then(Value::as_array) {
                None => Vec::new(),
                Some(v) => v.iter().map(|x| x.as_float().map(|f| f as f32).ok_or_else(|| format!("{}: `levels`", t.1))).collect::<Result<_, _>>()?,
            };
            let path = match t.0.get("path").and_then(Value::as_array) {
                None => Vec::new(),
                Some(v) => v
                    .iter()
                    .map(|p| {
                        let n: Vec<f32> = p.as_array().into_iter().flatten().filter_map(|x| x.as_float().or(x.as_integer().map(|i| i as f64))).map(|f| f as f32).filter(|f| f.is_finite() && f.abs() < 1.0e4).collect();
                        if let [f, right, ahead] = n[..] && f >= 0.0 { Ok((f as u32, right, ahead)) } else { Err(format!("{}: `path`", t.1)) }
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            };
            if !path.is_sorted_by(|a, b| a.0 < b.0) {
                return t.bad("`path` is not in order");
            }
            let scene = match t.0.get("scene").and_then(Value::as_array) {
                None => Vec::new(),
                Some(v) => v
                    .iter()
                    .map(|p| {
                        let n: Vec<f32> = p.as_array().into_iter().flatten().filter_map(|x| x.as_float().or(x.as_integer().map(|i| i as f64))).map(|f| f as f32).filter(|f| f.is_finite() && f.abs() < 1.0e4).collect();
                        if let [f, a, b, c, x, y, z] = n[..] && f >= 0.0 { Ok((f as u32, [a, b, c], [x, y, z])) } else { Err(format!("{}: `scene`", t.1)) }
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            };
            if !scene.is_sorted_by(|a, b| a.0 < b.0) {
                return t.bad("`scene` is not in order");
            }
            let cost = t.positive("cost", Some(0.0))?;
            let first = events.iter().find_map(|e: &(u32, Do)| if let Do::Fire { shots: of, .. } = &e.1 { Some(shots[of[0]].cost) } else { None }).unwrap_or(0.0);
            let falls = (t.positive("falls", Some(0.0))?, t.positive("slows", Some(0.0))?);
            let leap = match t.0.get("leap").and_then(Value::as_array).map(|v| v.iter().map(|x| x.as_float().or(x.as_integer().map(|i| i as f64)).map(|f| f as f32).filter(|f| (0.0..=100.0).contains(f))).collect::<Option<Vec<_>>>()) {
                None if t.0.contains_key("leap") => return t.bad("`leap` is not two speeds"),
                None => None,
                Some(Some(v)) if v.len() == 2 => Some([v[0], v[1]]),
                _ => return t.bad("`leap` is not two speeds"),
            };
            if t.flag("flung") && (leap.is_some() || t.flag("air")) {
                return t.bad("sent off and in the air by itself");
            }
            made.push(Action {
                clings: t.positive("clings", Some(0.0))?,
                cost,
                spares: t.positive("spares", Some(0.0))?,
                air: (leap.is_some() || t.flag("air")).then_some(falls),
                leap,
                stocks: t.positive("stocks", Some(0.0))?,
                needs: t.positive("needs", Some(0.0))?.max(cost + first),
                powered: t.flag("powered"),
                recharge: t.flag("recharge"),
                commits: t.flag("commits"),
                trades: t.flag("trades"),
                guards: t.flag("guards"),
                charge_powered: t.frames("charge_powered", Some(0))?,
                turns: t.positive("turns", Some(0.0))?.to_radians() / 60.0,
                clips,
                frames: t.frames("frames", None)?.max(1),
                looped: t.flag("loop"),
                fade: t.positive("fade", Some(0.08))?,
                face: match t.0.get("face").and_then(Value::as_str) {
                    None | Some("keep") => Face::Keep,
                    Some("aim") => Face::Aim,
                    Some("target") => Face::Target,
                    Some("foe") => Face::Foe,
                    Some("run") => Face::Run,
                    Some(f) => return t.bad(&format!("`face` = {f}")),
                },
                events,
                links: t.list("links")?.iter().map(|l| link(l, &of_action)).collect::<Result<_, _>>()?,
                charge: t.frames("charge", Some(0))?,
                levels,
                lunge: t.positive("lunge", Some(0.0))?,
                arm: t.positive("arm", Some(0.0))?,
                gives: t.positive("gives", Some(0.0))?,
                seek: t.flag("seek") || t.0.contains_key("seek_far"),
                seek_far: t.positive("seek_far", Some(rules.seek))?,
                cone: t.positive("cone", Some(0.0))?,
                run: t.positive("run", Some(0.0))?,
                steered: t.flag("steered"),
                moves_from: t.frames("moves_from", Some(0))?,
                leaves: if t.0.contains_key("leaves") { Some(t.frames("leaves", None)?) } else { None },
                path,
                scene,
                origin: match t.0.get("origin").and_then(Value::as_str) {
                    None | Some("target") => Origin::Target,
                    Some("same") => Origin::Same,
                    Some("ground") => Origin::Ground,
                    Some(o) => return t.bad(&format!("`origin` = {o}")),
                },
                drain: t.positive("drain", Some(0.0))?,
                wait,
                row: t.flag("row"),
                fresh_row: t.flag("fresh_row"),
                victim: match t.0.get("victim") {
                    None => None,
                    Some(_) => Some(clip(t.text("victim")?)),
                },
                looks: match t.0.get("looks").map(Value::as_array) {
                    None => Vec::new(),
                    Some(Some(v)) if t.0.contains_key("scene") => {
                        let looks = v
                            .iter()
                            .map(|p| {
                                let n: Vec<f32> = p.as_array().into_iter().flatten().filter_map(|x| x.as_float().or(x.as_integer().map(|i| i as f64))).map(|f| f as f32).collect();
                                if let [f, degrees] = n[..] && (0.0..=36_000.0).contains(&f) && degrees.abs() <= 360.0 { Ok((f as u32, degrees)) } else { Err(format!("{}: `looks`", t.1)) }
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        if !looks.is_sorted_by(|a, b| a.0 < b.0) {
                            return t.bad("`looks` is not in order");
                        }
                        looks
                    }
                    Some(_) => return t.bad("`looks`"),
                },
                breaks: match t.0.get("breaks").map(Value::as_integer) {
                    None => 0,
                    Some(Some(n)) if (1..=600).contains(&n) && t.0.contains_key("scene") => n as u32,
                    _ => return t.bad("`breaks`"),
                },
                flung: if t.flag("flung") { Some(falls) } else { None },
                down: t.flag("down"),
                untouched: match t.0.get("untouched").and_then(Value::as_array).map(|v| v.iter().map(Value::as_integer).collect::<Option<Vec<_>>>()) {
                    None => None,
                    Some(Some(v)) if v.len() == 2 && 0 <= v[0] && v[0] <= v[1] => Some((v[0] as u32, v[1].min(36_000) as u32)),
                    _ => return t.bad("`untouched` is not two frames"),
                },
            });
        }
        // A loop nothing leaves would hold the actor for ever.
        if let Some(i) = made.iter().position(|a| a.looped && !a.links.iter().any(|l| matches!(l.on, On::Free | On::After))) {
            return Err(format!("{}: a loop nothing ends", actions[i].1.1));
        }
        let start = At(&doc, "the moveset".into()).list("start")?.iter().map(|l| link(l, &of_action)).collect::<Result<_, _>>()?;
        let lock = match doc.get("lock").and_then(Value::as_table) {
            None => None,
            Some(l) => {
                let l = At(l, "[lock]".into());
                let far = l.positive("far", None)?;
                Some(Lock { far, near: l.positive("near", Some(0.0))?.min(far), cone: l.number("cone", Some(0.0))?.clamp(-1.0, 1.0), lost: l.frames("lost_frames", Some(30))? })
            }
        };
        let trade = match doc.get("trade").and_then(Value::as_table) {
            None => None,
            Some(t) => {
                let t = At(t, "[trade]".into());
                let named = |key: &str| t.text(key).and_then(|a| of_action.get(a).copied().ok_or_else(|| format!("{}: no action {a}", t.1)));
                let (plays, win, lose) = ([named("first")?, named("other")?], named("win")?, named("lose")?);
                if plays.iter().any(|i| !made[*i].looped || !made[*i].commits) {
                    return t.bad("what is played meanwhile is a loop that commits");
                }
                if made[lose].flung.is_none() {
                    return t.bad("the one who loses is sent off");
                }
                Some(Trade { plays, win, lose, apart: t.positive("apart", Some(1.0))?, within: t.frames("within", Some(8))?, pace: t.positive("pace", Some(0.07))?, lasts: t.frames("lasts", Some(150))?, again: t.frames("again", Some(600))? })
            }
        };
        let mut techniques: Vec<Technique> = Vec::new();
        for t in At(&doc, "the moveset".into()).list("technique")? {
            let slot = t.frames("slot", None)?;
            if slot >= MOST_SLOTS || techniques.iter().any(|x| x.slot == slot) {
                return t.bad(&format!("`slot` = {slot}"));
            }
            let does = match (t.0.get("to").and_then(Value::as_str), t.0.get("host").and_then(Value::as_str)) {
                (Some(a), None) => Does::Action(*of_action.get(a).ok_or_else(|| format!("{}: no action {a}", t.1))?),
                (None, Some(h)) => Does::Host(h.to_owned()),
                (None, None) => Does::Nothing,
                (Some(a), Some(h)) => Does::Either(*of_action.get(a).ok_or_else(|| format!("{}: no action {a}", t.1))?, h.to_owned()),
            };
            let near = match does {
                Does::Action(a) | Does::Either(a, _) => reached(&made, &shots, a),
                _ => f32::INFINITY,
            };
            techniques.push(Technique {
                near,
                slot,
                name: t.text("name")?.to_owned(),
                kind: t.text("kind")?.to_owned(),
                energy: t.positive("energy", Some(0.0))?,
                pays: t.positive("pays", Some(t.positive("energy", Some(0.0))?))?,
                stocks: t.positive("stocks", Some(0.0))?,
                powered: t.flag("powered"),
                under: share(&t)?,
                target: if t.0.contains_key("target") { Some(t.positive("target", None)?) } else { None },
                does,
            });
        }
        techniques.sort_by_key(|t| t.slot);
        let action_names = actions.iter().map(|a| a.0.to_owned()).collect();
        Ok(Moveset { rules, energy, clips, shot_names, action_names, cues, words, forms, helper_names: helpers.iter().map(|h| h.0.to_owned()).collect(), helpers: bodies, mark_names: marks.iter().map(|m| m.0.to_owned()).collect(), marks: left, guard, lock, trade, techniques, shots, blows, actions: made, start })
    }
}
