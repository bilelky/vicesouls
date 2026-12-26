//! The simulation: actors, their action's timeline, what may follow it, their projectiles and their blows, on a clock of
//! fixed steps. No clock of the machine is read, nothing is random: the same inputs give the same states, hashed.
#![forbid(unsafe_code)]

use crate::abi::*;
use crate::moveset::{Action, Blow, Dir, Do, Does, Face, Helper, Link, Moveset, On, Origin, Shot};
use crate::pilot::{Mind, Sight};
use std::borrow::Cow;
use std::collections::HashMap;

/// A step of the clock, in nanoseconds (60 a second): a frame of a clip.
pub const STEP_NS: u64 = 16_666_667;
const STEP_S: f32 = 1.0 / 60.0;
/// The most steps one call makes: after a stall (a loading) the time lost is not caught up.
const MOST_STEPS: u64 = 8;
/// The most projectiles alive: past it the oldest end.
const MOST_PROJECTILES: usize = 96;
/// The most marks on everybody at once.
const MOST_MARKS: usize = 64;
/// On a wall, it is kept to it by this much (metres a second).
const CLINGS: f32 = 1.0;
/// A projectile is drawn to a target this close to its first way (cosine), this far at most.
const HOMING_CONE: f32 = 0.97;
const HOMING_FAR: f32 = 120.0;
/// How far ahead a shot from over the head comes down, when nothing stops it before.
const THROWN: f32 = 30.0;
/// The least from one body's middle to the other's, when one steps into the other.
const BODIES: f32 = 0.5;
/// How close he runs to a body's side: an arm's length, nearer than a blow's whole reach.
const ARM: f32 = 0.65;
/// How much over or under a body he still is before it, in the air (a blow reaches 1.6 m up or down).
const LEVEL: f32 = 1.0;
/// The fastest a scene takes it to its place, in metres a second.
const SCENE_PACE: f32 = 150.0;
/// The fastest an exchange of blows takes the two to their places.
const TRADE_PACE: f32 = 20.0;
/// What counts as a push in it, the most of them a second, whatever a pad does.
const PUSHES: u32 = VS_BUTTON_STRIKE | VS_BUTTON_KI | VS_BUTTON_VOLLEY | VS_BUTTON_DODGE;
const MOST_PUSHES: f32 = 11.0;
/// A scene that takes someone further than this in a step does not take him there: it cuts to another place.
const CUT: f32 = 1.5;
/// How much lower than standing the middle of someone who lies is.
const LAID: f32 = 0.85;
/// A target is kept this far at least.
const KEPT: f32 = 25.0;
/// For how many steps a scene goes on without its target shown by the host, as if it still stood where it was last.
const MISSING: u32 = 40;
/// Steps without moving that make it blocked.
const STUCK: u32 = 6;
/// A stick pushed less than this says no direction.
const PUSHED: f32 = 0.4;
/// Sent off along a wall for so many steps without moving, it met it.
const WALLED: u32 = 2;
/// How much of a blow's push goes up when it sends off along the ground, and forward when it lifts or slams.
const RISES: f32 = 0.1;
const DRIFTS: f32 = 0.25;

type V3 = [f32; 3];

/// A button: down for how many steps, and the press remembered (its age in steps).
#[derive(Clone, Copy, Default)]
struct Button {
    down: Option<u32>,
    /// A press, a tap not yet used: their age; a hold not yet used, while it lasts.
    press: Option<u32>,
    tap: Option<u32>,
    hold: bool,
}

#[derive(Clone, Copy)]
struct Doing {
    action: usize,
    /// The frame it is at.
    frame: u32,
    /// Frames since it began, the turns of a loop counted.
    age: u32,
    /// Frames it has stood waiting for its target, frames left of a hit's stop.
    waited: u32,
    stop: u32,
    landed: bool,
    /// Its way as it began.
    front: V3,
    /// The place its scene is told from; whether it has left it for now.
    scene: Option<V3>,
    away: bool,
    /// The blow that sends its target off was given: the scene holds it no more.
    let_go: bool,
    /// How high the lower of its target and of the ground was as the first of its scenes began: none goes lower.
    floor: f32,
}

/// What it has left of its moveset's energy.
#[derive(Clone, Copy)]
struct Tank {
    energy: f32,
    stocks: f32,
    /// The gauge of the powered-up mode (0 to 1), the steps of it left (0: not in it).
    power: f32,
    powered: u32,
    /// It pays for a mode it gave itself: 1 once that is over, 2 now, until its energy is whole.
    weak: u8,
    spares: f32,
}
const EMPTY: Tank = Tank { energy: 0.0, stocks: 0.0, power: 0.0, powered: 0, weak: 0, spares: 0.0 };

/// Weakened, what it recharges and gets back is worth this much.
const WEAK: f32 = 0.5;
/// The bits of the buttons linked to actions, in the order of `Actor::buttons`.
const BUTTONS: [u32; 8] = [VS_BUTTON_STRIKE, VS_BUTTON_KI, VS_BUTTON_VOLLEY, VS_BUTTON_CHARGE, VS_BUTTON_DODGE, VS_BUTTON_GUARD, VS_BUTTON_POSE, VS_BUTTON_FLY];

/// What it feels coming: the actions that answer, how many steps are left of it, whether it goes on after an answer, how
/// many it has given.
struct Sensing {
    to: Vec<usize>,
    left: u32,
    again: bool,
    turn: usize,
}

struct Actor {
    now: VsActorIn,
    /// None until it has a moveset with an energy; kept through those without.
    tank: Option<Tank>,
    /// The buttons already told they ask too much (bits), until let go.
    refused: u32,
    doing: Option<Doing>,
    buttons: [Button; BUTTONS.len()],
    /// Actions of a row made in a row, blows landed in this combo.
    row: u32,
    combo: u32,
    charge: f32,
    target: u64,
    /// The blow now open: which, and who it has hit.
    blow: Option<usize>,
    struck: Vec<u64>,
    velocity: V3,
    /// What it went since the host last asked, in how many steps (a leap from a place to another is not in it).
    ran: (V3, u32),
    facing: V3,
    /// For how many steps it has not gone where it was going.
    stuck: u32,
    /// Who it is locked on to (0: nobody), and for how many steps the host has not shown it.
    locked: u64,
    lost: u32,
    /// A technique asked and not done yet: its slot, for how many steps.
    asked: Option<(u32, u32)>,
    /// Who a scene holds, where, looking which way: said once a step of the host.
    carry: Option<(u64, V3, V3)>,
    /// Where a scene had its target at the last step; whether it was put elsewhere at once since the host was told.
    carried: Option<(u64, V3)>,
    cut: bool,
    /// The target of the scene that runs as the host last showed it, and for how many steps it has not since.
    held: Option<(VsTarget, u32)>,
    /// Its blows and shots multiplied, for how many steps; what it answers the next hurt with, for how many.
    boost: ([f32; 2], u32),
    sense: Option<Sensing>,
    /// What hurt it since the last step. It is up again. How far the way asked for has just turned.
    hurt: Option<Hurt>,
    risen: bool,
    turn: f32,
    /// Whom a shot of its own met at this step, its action waiting for it; how many of its shots fly.
    met: u64,
    flying: u32,
    /// What it moved since the host last said where it is.
    moved: V3,
    seen: bool,
    /// Its life left (of `now.life`), over or not; how it goes when a blow sent it off.
    life: f32,
    out: bool,
    knock: V3,
    /// The scene of another that holds it, or has just let it go.
    by: Option<Held>,
    loose: bool,
    /// What its blows have done in a row; steps since another actor last hurt it.
    dealt: f32,
    since: u32,
    /// Steps left of what the last blow holds it for (`Blow::firm`).
    firm: u32,
    /// The exchange of blows it is in; steps until it may have another.
    trade: Option<Trading>,
    traded: u32,
    /// The strength its guard has left (`None`: whole), steps since it last stopped something.
    guard: Option<f32>,
    unguarded: u32,
    /// What another left on it holds it, for so many steps still.
    bound: u32,
    /// Its own pilot's, when it has one.
    mind: Mind,
}

/// A blow taken: from whom (0: unknown), how far, a heavy one, from behind; what it does (`None`: the host only says it hurt).
#[derive(Clone, Copy)]
struct Hurt {
    by: u64,
    far: f32,
    hard: bool,
    behind: bool,
    react: Option<u32>,
}

/// An exchange of blows, as one of the two has it.
#[derive(Clone, Copy)]
struct Trading {
    /// The other.
    with: u32,
    body: u64,
    /// Its part of it: it wins at 1, loses at 0. Its pushes a second, smoothed.
    share: f32,
    pushes: f32,
    /// How good its pilot is at this one.
    vigour: f32,
    /// Its stick at the last step: a quarter of a turn is a push too.
    stick: [f32; 2],
    /// Where it stands, for how many steps it goes on already.
    at: V3,
    steps: u32,
    /// The other has won: its last blow is on its way.
    lost: bool,
}

/// Where the scene of actor `who` holds it at this step, the frame of it, what it plays there.
#[derive(Clone, Copy)]
struct Held {
    who: u32,
    at: V3,
    way: V3,
    /// It is there at once: the scene cuts from a place to another.
    cut: bool,
    frame: u32,
    set: u32,
    clip: Option<usize>,
    /// Until which frame it can get out.
    breaks: u32,
}

struct Projectile {
    id: u32,
    actor: u32,
    set: u32,
    shot: usize,
    before: V3,
    at: V3,
    way: V3,
    target: u64,
    steps: u32,
}

/// What a helper is at.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Comes,
    Runs,
    Does,
    /// One of its orders.
    Told(usize),
    Goes,
}

impl Part {
    fn number(self) -> u32 {
        match self {
            Part::Comes => 0,
            Part::Runs => 1,
            Part::Does => 2,
            Part::Goes => 3,
            Part::Told(i) => 4 + i as u32,
        }
    }
}

/// What a blow of `actor` has left on `target`.
struct Left {
    actor: u32,
    set: u32,
    what: usize,
    target: u64,
    left: u32,
    age: u32,
    /// For how many steps its target has not been seen.
    lost: u32,
}

impl Left {
    fn ended(&self, holds: bool, commands: &mut Vec<VsCommand>) {
        commands.push(VsCommand { kind: VS_COMMAND_MARK, actor: self.actor, value: self.what as u32, extra: u32::from(holds), target: self.target, set: self.set, ..Default::default() });
    }
}

/// A body an actor called.
struct Called {
    id: u32,
    actor: u32,
    set: u32,
    what: usize,
    target: u64,
    at: V3,
    facing: V3,
    part: Part,
    frame: u32,
    age: u32,
    rounds: u32,
    life: f32,
    struck: bool,
}

impl Called {
    /// Its body's number: whose it is can be read from it.
    fn body(&self) -> u64 {
        VS_HELPER_BODY | u64::from(self.actor) << 32 | u64::from(self.id)
    }

    fn goes(&mut self, struck: bool) {
        (self.part, self.frame, self.struck) = (Part::Goes, 0, struck);
    }
}

/// Time stands still for all but actor `owner`, for so many steps.
#[derive(Clone, Copy)]
struct Stop {
    owner: u32,
    left: u32,
}

#[derive(Default)]
pub struct Sim {
    stop: Option<Stop>,
    /// What was done meanwhile to those it stands still for, one a body: the sum, the heaviest of their pushes.
    kept: Vec<VsCommand>,
    tick: u64,
    /// Nanoseconds not yet made into a step.
    left: u64,
    next_projectile: u32,
    pub sets: HashMap<u32, Moveset>,
    actors: Vec<Actor>,
    projectiles: Vec<Projectile>,
    next_helper: u32,
    helpers: Vec<Called>,
    marks: Vec<Left>,
    /// The hits of helpers among the commands (by their place there), and where each struck from.
    helped: Vec<(usize, V3)>,
    pub helpers_out: Vec<VsHelper>,
    targets: Vec<VsTarget>,
    pub commands: Vec<VsCommand>,
    pub actors_out: Vec<VsActorOut>,
    pub projectiles_out: Vec<VsProjectile>,
}

/// Whether time stands still for `a`. One that a scene of who stopped it holds goes where that has it.
fn still(stop: Option<Stop>, a: &Actor) -> bool {
    stop.is_some_and(|s| s.owner != a.now.id && a.by.is_none())
}

/// Where `shot` ends, its blast: whoever is near enough, but `but`.
#[allow(clippy::too_many_arguments)]
fn blast(set: &Moveset, shot: &Shot, actor: u32, (boost, powered): (f32, bool), at: V3, but: [u64; 2], targets: &[VsTarget], commands: &mut Vec<VsCommand>) {
    let Some((b, radius)) = shot.blast.map(|(b, r)| (&set.blows[b], r)) else { return };
    let mut done = Vec::new();
    for t in targets.iter().filter(|t| t.flags & VS_TARGET_BODY != 0 && !but.contains(&t.id)) {
        let to = sub(t.at, at);
        if len(apart(to, t)) <= radius + t.radius && !done.contains(&t.id) {
            done.push(t.id);
            let way = unit(flat(to)).unwrap_or([0.0, 1.0, 0.0]);
            commands.push(VsCommand { kind: VS_COMMAND_HIT, actor, value: 0, extra: b.react, target: t.id, amount: b.damage * boost * if powered { b.powered } else { 1.0 }, push: b.push, at: add(t.at, way, -t.radius), way, flags: leaving(b), ..Default::default() });
        }
    }
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3, k: f32) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(v: V3) -> f32 {
    dot(v, v).sqrt()
}
fn flat(v: V3) -> V3 {
    [v[0], v[1], 0.0]
}
fn unit(v: V3) -> Option<V3> {
    let l = len(v);
    (l > 1e-4 && l.is_finite()).then(|| v.map(|c| c / l))
}
fn finite(v: &V3) -> bool {
    v.iter().all(|c| c.is_finite())
}

/// `from` turned towards `to` by `by` radians at most (both unit).
fn turned(from: V3, to: V3, by: f32) -> V3 {
    let angle = dot(from, to).clamp(-1.0, 1.0).acos();
    if angle <= by || angle < 1e-4 {
        return to;
    }
    // Opposite ways have no shorter side: it goes on as it was.
    if angle > 3.1 {
        return from;
    }
    let (a, b) = (((angle - by).sin()) / angle.sin(), by.sin() / angle.sin());
    unit([from[0] * a + to[0] * b, from[1] * a + to[1] * b, from[2] * a + to[2] * b]).unwrap_or(to)
}

/// `way` turned right and up by `off` (radians).
fn aside(way: V3, off: [f32; 2]) -> V3 {
    let (flat, up) = (way[0].hypot(way[1]), way[2].clamp(-1.0, 1.0).asin() + off[1]);
    if off == [0.0; 2] || flat < 1e-4 {
        return way;
    }
    let heading = way[0].atan2(way[1]) + off[0];
    [heading.sin() * up.cos(), heading.cos() * up.cos(), up.sin()]
}

/// How far over or under `t` (its two ends included) something `up` metres from its middle is.
fn over_it(up: f32, t: &VsTarget) -> f32 {
    (up.abs() - t.half.max(0.0)).max(0.0)
}

/// `to`, the way to the middle of `t`, as the way to the nearest of its height.
fn apart(to: V3, t: &VsTarget) -> V3 {
    [to[0], to[1], over_it(to[2], t)]
}

/// The distance of the segment `a`-`b` to the middle line of `t`.
fn from(t: &VsTarget, a: V3, b: V3) -> f32 {
    if t.half <= 0.0 {
        return off(t.at, a, b);
    }
    // Where they are nearest seen from above, then up or down to its end; a shot's step is short beside it.
    let ab = sub(b, a);
    let level = dot(flat(ab), flat(ab));
    let k = if level < 1e-9 { 0.0 } else { (dot(flat(sub(t.at, a)), flat(ab)) / level).clamp(0.0, 1.0) };
    let at = |k: f32| len(apart(sub(t.at, add(a, ab, k)), t));
    at(k).min(at(0.0)).min(at(1.0))
}

/// The mark a hit leaves, carried in its flags until it is answered, over those of the contract.
const MARKS: u32 = 16;
/// Over it, for how many steps the blow holds whom it lands on (`Blow::firm`).
const FIRM: u32 = 24;
fn marks(mark: Option<usize>) -> u32 {
    mark.map_or(0, |m| (m as u32 + 1).min(0xFF) << MARKS)
}
fn leaving(b: &Blow) -> u32 {
    marks(b.mark) | b.firm.min(0xFF) << FIRM
}
const SAID: u32 = (1 << MARKS) - 1;

/// The distance of `p` to the segment `a`-`b`.
fn off(p: V3, a: V3, b: V3) -> f32 {
    let ab = sub(b, a);
    let t = (dot(sub(p, a), ab) / dot(ab, ab).max(1e-9)).clamp(0.0, 1.0);
    len(sub(p, add(a, ab, t)))
}

/// `id` is the body of `actor` (`body`) or of one of its helpers.
fn its_own(id: u64, body: u64, actor: u32) -> bool {
    body != 0 && id == body || id & VS_HELPER_BODY != 0 && (id & !VS_HELPER_BODY) >> 32 == u64::from(actor)
}

/// The targets but its own body and its helpers'.
fn others<'a>(targets: &'a [VsTarget], now: &VsActorIn) -> Cow<'a, [VsTarget]> {
    let own = |t: &VsTarget| its_own(t.id, now.body, now.id);
    if !targets.iter().any(own) { Cow::Borrowed(targets) } else { Cow::Owned(targets.iter().filter(|t| !own(t)).copied().collect()) }
}

/// Somebody to lock on to, to go to: a helper is struck when it is there, nobody looks for it.
fn somebody(t: &VsTarget) -> bool {
    t.flags & VS_TARGET_BODY != 0 && t.flags & VS_TARGET_HELPER == 0
}

impl Button {
    /// One step: `down` now, `pressed` since the last call.
    fn step(&mut self, down: bool, pressed: bool, hold: u32, buffer: u32) {
        for age in [&mut self.press, &mut self.tap] {
            *age = age.map(|a| a + 1).filter(|a| *a <= buffer);
        }
        self.hold &= down && !pressed;
        if pressed {
            self.press = Some(0);
        }
        match (self.down, down) {
            (Some(n), true) if !pressed => {
                self.down = Some(n + 1);
                self.hold |= n + 1 == hold;
            }
            (_, true) => self.down = Some(0),
            (Some(n), false) => {
                self.down = None;
                if n < hold {
                    self.tap = Some(0);
                }
            }
            // Pressed and let go between two passes.
            (None, false) if pressed => self.tap = Some(0),
            (None, false) => {}
        }
    }

    fn used(&mut self) {
        (self.press, self.tap, self.hold) = (None, None, false);
    }
}

fn button(bits: u32) -> usize {
    BUTTONS.iter().position(|b| b & bits != 0).unwrap_or(0)
}

/// The stick says one direction or none, the nearest of the four: between two, ahead or back.
fn stick(s: [f32; 2], dir: Dir) -> bool {
    let pushed = s[0].hypot(s[1]) >= PUSHED;
    let along = s[1].abs() >= s[0].abs();
    match dir {
        Dir::Any => true,
        Dir::None => !pushed,
        Dir::Up => pushed && along && s[1] > 0.0,
        Dir::Down => pushed && along && s[1] < 0.0,
        Dir::Left => pushed && !along && s[0] < 0.0,
        Dir::Right => pushed && !along && s[0] > 0.0,
    }
}

impl Actor {
    fn new(now: VsActorIn) -> Actor {
        Actor { now, tank: None, refused: 0, doing: None, buttons: Default::default(), row: 0, combo: 0, charge: 0.0, target: 0, blow: None, struck: Vec::new(), velocity: [0.0; 3], ran: ([0.0; 3], 0), facing: [0.0; 3], stuck: 0, locked: 0, lost: 0, asked: None, boost: ([1.0; 2], 0), sense: None, hurt: None, risen: false, turn: 0.0, met: 0, flying: 0, carry: None, carried: None, cut: false, held: None, moved: [0.0; 3], seen: true, life: now.life, out: false, knock: [0.0; 3], by: None, loose: false, dealt: 0.0, since: u32::MAX, firm: 0, trade: None, traded: 0, guard: None, unguarded: 0, bound: 0, mind: Mind::new(now.id) }
    }

    fn at(&self) -> V3 {
        add(self.now.at, self.moved, 1.0)
    }

    fn free(&mut self) {
        (self.doing, self.row, self.combo, self.charge, self.target, self.blow) = (None, 0, 0, 0.0, 0, None);
        (self.velocity, self.facing, self.held, self.dealt, self.trade) = ([0.0; 3], [0.0; 3], None, 0.0, None);
        self.struck.clear();
    }

    /// The target of the scene that runs, seen again at this step or not.
    fn watch(&mut self, targets: &[VsTarget]) {
        let holds = self.target != 0 && self.doing.is_some_and(|d| d.scene.is_some() && !d.let_go);
        self.held = match targets.iter().find(|t| t.id == self.target) {
            _ if !holds => None,
            Some(t) => Some((*t, 0)),
            None => self.held.filter(|h| h.0.id == self.target && h.1 < MISSING).map(|(t, n)| (t, n + 1)),
        };
    }

    /// Whether `link` may be taken now, `age` frames into its action (`ended`: past its last).
    fn may(&self, set: &Moveset, targets: &[VsTarget], link: &Link, age: u32, ended: bool, landed: bool) -> bool {
        let b = &self.buttons[button(link.button)];
        (age >= link.after || ended && link.on != On::After)
            && link.before.is_none_or(|b| age <= b)
            && (!link.landed || landed)
            && (self.firm == 0 || link.button == 0)
            && link.until_row.is_none_or(|n| self.row < n)
            && link.under.is_none_or(|u| self.worn(u))
            && stick(self.leaning(targets), link.dir)
            && link.grounded.is_none_or(|g| g == (self.now.flags & VS_ACTOR_GROUNDED != 0))
            && link.target.is_none_or(|t| t == (self.prey(targets).is_some() || self.find(set, &set.actions[link.to], targets) != 0))
            && match link.on {
                On::Press => b.press.is_some(),
                On::Tap => b.tap.is_some(),
                On::Hold => b.hold,
                On::Held => b.down.is_some() && !self.sated(link),
                On::Free => b.down.is_none() || self.sated(link),
                On::End => ended,
                On::After => true,
                On::Near => self.prey(targets).is_none_or(|t| if link.within > 0.0 { len(sub(t.at, self.at())) <= link.within } else { self.close(&t) }),
                On::Blocked => self.stuck >= STUCK,
                On::Met => self.met != 0,
                On::Spent => self.flying == 0,
                On::Struck => self.hurt.is_some_and(|h| (link.within <= 0.0 || h.far <= link.within) && (h.hard || !link.hard) && link.behind.is_none_or(|b| b == h.behind) && link.react.is_none_or(|r| h.react == Some(r))),
                On::Ground => self.knock[2] <= 0.0 && self.at()[2] <= self.now.floor + 0.05 && len(self.knock) >= link.faster,
                On::Wall => self.stuck >= WALLED && len(flat(self.knock)) >= link.faster.max(1.0),
                // Taken where they happen (`Sim::answer`).
                On::Out | On::Loose | On::Broken => false,
                On::Risen => self.risen && (link.button == 0 || b.down.is_some()),
                On::Turn => self.turn >= link.angle,
                On::Walled => self.now.wall != [0.0; 3] && (link.button == 0 || b.down.is_some()),
                On::Unwalled => self.now.wall == [0.0; 3],
                On::Dry => set.energy.is_some() && self.now.flags & VS_ACTOR_TIRELESS == 0 && self.tank.is_some_and(|t| t.energy <= 0.0),
            }
    }

    /// Who it is locked on to, where it is now.
    fn foe(&self, targets: &[VsTarget]) -> Option<VsTarget> {
        targets.iter().find(|t| self.locked != 0 && t.id == self.locked && t.flags & VS_TARGET_BODY != 0).copied()
    }

    /// The way of its aim; at the one it is locked on to when it is.
    fn aim(&self, targets: &[VsTarget], from: V3) -> Option<V3> {
        self.foe(targets).and_then(|t| unit(sub(t.at, from))).or_else(|| unit(self.now.aim))
    }

    /// The stick as it is seen from its own side: along the way to the one it is locked on to, else along its aim.
    fn leaning(&self, targets: &[VsTarget]) -> [f32; 2] {
        let s = self.now.stick;
        let (Some(foe), Some(aim)) = (self.foe(targets).and_then(|t| unit(flat(sub(t.at, self.at())))), unit(flat(self.now.aim))) else { return s };
        let way = [aim[0] * s[1] + aim[1] * s[0], aim[1] * s[1] - aim[0] * s[0]];
        [way[0] * foe[1] - way[1] * foe[0], way[0] * foe[0] + way[1] * foe[1]]
    }

    /// No more than this share of its life is left; a life that is the host's says nothing.
    fn worn(&self, under: f32) -> bool {
        self.now.life <= 0.0 || self.life <= under * self.now.life
    }

    fn can_do(&self, set: &Moveset, a: &Action) -> bool {
        self.can_pay(set, a.needs, a.stocks, a.powered) && self.lacks_spares(set, a.spares) == 0
    }

    fn lacks_spares(&self, set: &Moveset, spares: f32) -> u32 {
        let short = set.energy.is_some() && self.now.flags & VS_ACTOR_TIRELESS == 0 && self.tank.is_some_and(|t| t.spares < spares);
        u32::from(short) * VS_WHY_SPARES
    }

    /// At arm's length of `t`.
    fn close(&self, t: &VsTarget) -> bool {
        let to = sub(t.at, self.at());
        len(if self.now.flags & VS_ACTOR_GROUNDED != 0 { flat(to) } else { to }) <= ARM + t.radius
    }

    fn powered(&self) -> bool {
        self.tank.is_some_and(|t| t.powered > 0)
    }

    /// Its recharge's button does nothing more in the powered-up mode.
    fn sated(&self, link: &Link) -> bool {
        link.button == VS_BUTTON_CHARGE && self.powered()
    }

    /// Whether what costs `energy` and `stocks` can be paid now.
    fn can_pay(&self, set: &Moveset, energy: f32, stocks: f32, powered: bool) -> bool {
        let (true, Some(t)) = (set.energy.is_some(), &self.tank) else { return true };
        self.now.flags & VS_ACTOR_TIRELESS != 0 || t.energy >= energy && t.stocks >= stocks && (!powered || t.powered > 0)
    }

    /// What it lacks of these (`VS_WHY_*`).
    fn lacks(&self, energy: f32, stocks: f32, powered: bool) -> u32 {
        let (Some(t), false) = (&self.tank, self.now.flags & VS_ACTOR_TIRELESS != 0) else { return 0 };
        u32::from(t.energy < energy) * VS_WHY_ENERGY | u32::from(t.stocks < stocks) * VS_WHY_STOCKS | u32::from(powered && t.powered == 0) * VS_WHY_POWER
    }

    /// Why the technique of `slot` cannot be done now, and who it would be for.
    fn ready(&self, set: &Moveset, targets: &[VsTarget], slot: u32) -> (u32, u64) {
        let Some(t) = set.techniques.iter().find(|t| t.slot == slot) else { return (VS_WHY_MISSING, 0) };
        let mut why = if set.energy.is_some() { self.lacks(t.energy, t.stocks, t.powered) } else { 0 };
        if t.does == Does::Nothing {
            why |= VS_WHY_MISSING;
        }
        if t.under.is_some_and(|u| !self.worn(u)) {
            why |= VS_WHY_LIFE;
        }
        if let Does::Action(i) | Does::Either(i, _) = t.does {
            why |= self.lacks_spares(set, set.actions[i].spares);
        }
        if self.now.flags & VS_ACTOR_BROKEN != 0 || self.out || self.bound > 0 || self.by.is_some() || self.doing.is_some_and(|d| set.actions[d.action].commits || set.actions[d.action].flung.is_some()) {
            why |= VS_WHY_BUSY;
        }
        // The one it is locked on to, else the nearest to its aim.
        let far = t.target.unwrap_or(set.lock.map_or(0.0, |l| l.far));
        let near = |t: &VsTarget| len(sub(t.at, self.at()));
        let whom = match self.foe(targets) {
            Some(foe) if near(&foe) <= far => foe.id,
            Some(_) if t.target.is_some() => {
                why |= VS_WHY_FAR;
                0
            }
            _ => {
                let cone = set.lock.map_or(0.0, |l| l.cone);
                self.seen(targets, far, 0.0, cone)
            }
        };
        if t.target.is_some() && whom == 0 && why & VS_WHY_FAR == 0 {
            why |= VS_WHY_TARGET;
        }
        (why, whom)
    }

    /// The body nearest to its aim within `cone` and `far`, else the nearest one within `near` (0: nobody).
    fn seen(&self, targets: &[VsTarget], far: f32, near: f32, cone: f32) -> u64 {
        let aim = unit(self.now.aim).unwrap_or([0.0, 1.0, 0.0]);
        let mut best = (f32::MAX, 0);
        for t in targets.iter().filter(|t| somebody(t)) {
            let to = sub(t.at, self.at());
            let (d, cos) = (len(to), unit(to).map_or(1.0, |w| dot(w, aim)));
            let score = if d <= far && cos >= cone { (1.0 - cos) * 200.0 + d } else if d <= near { 1.0e6 + d } else { continue };
            if score < best.0 || score == best.0 && t.id < best.1 {
                best = (score, t.id);
            }
        }
        best.1
    }

    /// The lock's buttons, and the one it has gone.
    fn lock_on(&mut self, set: &Moveset, targets: &[VsTarget], pressed: u32, commands: &mut Vec<VsCommand>) {
        let was = self.locked;
        let mut lost = 0;
        let Some(rule) = set.lock else {
            self.locked = 0;
            return;
        };
        match self.foe(targets) {
            // Who fights by itself never forgets whom it fights, however far one of them was sent: it goes after it.
            Some(t) if self.now.pilot != VS_PILOT_HOST || len(sub(t.at, self.at())) <= rule.far * 1.25 => self.lost = 0,
            None if self.locked != 0 && self.lost <= rule.lost => {}
            _ if self.locked != 0 => (self.locked, lost) = (0, 1),
            _ => {}
        }
        if pressed & VS_BUTTON_LOCK != 0 {
            self.locked = if self.locked != 0 { 0 } else { self.seen(targets, rule.far, rule.near, rule.cone) };
            (self.lost, lost) = (0, 0);
            if was == 0 && self.locked == 0 {
                commands.push(VsCommand { kind: VS_COMMAND_REFUSED, actor: self.now.id, value: VS_BUTTON_LOCK, extra: VS_WHY_TARGET, ..Default::default() });
            }
        }
        let side = if pressed & VS_BUTTON_LOCK_LEFT != 0 { -1.0 } else if pressed & VS_BUTTON_LOCK_RIGHT != 0 { 1.0 } else { 0.0 };
        if side != 0.0
            && let Some(now) = self.foe(targets).and_then(|t| unit(flat(sub(t.at, self.at()))))
        {
            // The next one round that way.
            let turn = |t: &VsTarget| unit(flat(sub(t.at, self.at()))).map(|w| side * (now[0] * -w[1] + now[1] * w[0]).atan2(dot(now, w)));
            let next = targets
                .iter()
                .filter(|t| somebody(t) && t.id != self.locked && len(sub(t.at, self.at())) <= rule.far)
                .filter_map(|t| turn(t).filter(|a| *a > 0.0).map(|a| (a, t.id)))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            if let Some((_, id)) = next {
                self.locked = id;
            }
        }
        if self.locked != was {
            self.target = 0;
            commands.push(VsCommand { kind: VS_COMMAND_LOCK, actor: self.now.id, target: self.locked, extra: lost, ..Default::default() });
        }
    }

    fn pay(&mut self, set: &Moveset, energy: f32, stocks: f32) {
        if let (true, Some(t)) = (set.energy.is_some() && self.now.flags & VS_ACTOR_TIRELESS == 0, &mut self.tank) {
            (t.energy, t.stocks) = ((t.energy - energy).max(0.0), (t.stocks - stocks).max(0.0));
        }
    }

    fn give(&mut self, set: &Moveset, energy: f32, stocks: f32) {
        if let (Some(e), Some(t)) = (&set.energy, &mut self.tank) {
            (t.energy, t.stocks) = ((t.energy + energy).min(e.most), (t.stocks + stocks).min(e.stocks_most));
        }
    }

    /// The first of `links` that may be taken and paid. One it cannot pay is passed over, its press forgotten, and said
    /// once until the button is let go.
    #[allow(clippy::too_many_arguments)]
    fn choose<'a>(&mut self, set: &'a Moveset, targets: &[VsTarget], links: &'a [Link], age: u32, ended: bool, landed: bool, commands: &mut Vec<VsCommand>) -> Option<&'a Link> {
        for l in links {
            // What was refused does not start again by itself as the energy comes back: the button let go first.
            let dead = l.button != 0 && self.refused & l.button != 0 && matches!(l.on, On::Held | On::Hold);
            if dead || !self.may(set, targets, l, age, ended, landed) {
                continue;
            }
            let to: &Action = &set.actions[l.to];
            if self.can_do(set, to) {
                if let (On::Struck, Some(h)) = (l.on, self.hurt) {
                    self.target = h.by;
                }
                return Some(l);
            }
            // A button let go asks for nothing: what it cannot have is only passed over.
            if l.button != 0 && l.on != On::Free {
                self.buttons[button(l.button)].used();
                if self.refused & l.button == 0 {
                    self.refused |= l.button;
                    commands.push(VsCommand { kind: VS_COMMAND_REFUSED, actor: self.now.id, value: l.button, extra: self.lacks(to.needs, to.stocks, to.powered) | self.lacks_spares(set, to.spares), amount: to.needs, push: to.stocks, ..Default::default() });
                }
            }
        }
        None
    }

    /// The hit `c` from `by` (its body, where it is): what it costs this one, and what became of it.
    fn takes(&mut self, set: &Moveset, c: &VsCommand, by: Option<(u64, V3)>, targets: &[VsTarget], commands: &mut Vec<VsCommand>) -> (f32, u32) {
        let act = self.doing.map(|d| (d, &set.actions[d.action]));
        let mine = self.by.is_some_and(|h| h.who == c.actor);
        // Its own scene, another's, its life over and down, the frames nothing touches it.
        let nothing = self.now.flags & VS_ACTOR_FEARLESS != 0
            || self.by.is_some() && !mine
            || self.trade.is_some_and(|t| !t.lost || t.with != c.actor)
            || act.is_some_and(|(d, a)| d.scene.is_some() || a.down && self.out || a.untouched.is_some_and(|(f, t)| (f..=t).contains(&d.frame)));
        if nothing {
            return (0.0, VS_HIT_EVADED);
        }
        let from = by.map(|b| sub(b.1, self.at()));
        let facing = unit(self.facing).unwrap_or(self.now.facing);
        let behind = from.is_some_and(|f| dot(flat(f), facing) < 0.0);
        let hard = !matches!(c.extra, VS_REACT_STAGGER | VS_REACT_BIND) && c.push >= set.rules.crush;
        // A shot comes from afar, wherever who shot it stands.
        let hurt = Hurt { by: by.map_or(0, |b| b.0), far: if c.value != 0 { f32::MAX } else { from.map_or(f32::MAX, len) }, hard, behind, react: Some(c.extra) };
        // Its life alone: neither its guard nor what it does has anything to say.
        if c.extra == VS_REACT_NONE {
            let was = self.out;
            let amount = self.loses(c.amount, false);
            let falls = self.out && !was && self.by.is_none() && act.is_none_or(|(_, a)| a.flung.is_none());
            if falls && let Some(to) = set.start.iter().find(|l| l.on == On::Out).map(|l| l.to) {
                self.free();
                (self.bound, self.knock) = (0, [0.0; 3]);
                self.begin(set, to, targets, commands);
            }
            return (amount, if self.out && !was { VS_HIT_OUT } else { 0 });
        }
        let commits = act.is_some_and(|(_, a)| a.commits && a.flung.is_none());
        if !mine && !commits && let Some(to) = self.senses() {
            self.target = hurt.by;
            self.begin(set, to, targets, commands);
            return (0.0, VS_HIT_EVADED);
        }
        // Its guard, the blow before it: what it plays is its action's to say, at its next step.
        if !mine && !behind && act.is_some_and(|(_, a)| a.guards) {
            let (mut hard, mut flags) = (hurt.hard, VS_HIT_GUARDED);
            if let Some(g) = set.guard {
                // Worn out, it opens as under a blow too heavy for it, whole again for the next time.
                let left = self.guard.unwrap_or(g.most) - c.amount;
                (self.guard, self.unguarded) = (Some(left).filter(|l| *l > 0.0), 0);
                if left <= 0.0 {
                    (hard, flags) = (true, flags | VS_HIT_CRUSHED);
                }
            }
            self.hurt = Some(Hurt { hard, ..hurt });
            return (self.loses(c.amount * set.rules.guarded, true), flags);
        }
        self.since = 0;
        let was_out = self.out;
        let amount = self.loses(c.amount, false);
        let flags = if self.out && !was_out { VS_HIT_OUT } else { 0 };
        // Held, it only suffers until the blow that sends it off; a light shot does not stop a technique under way.
        if c.extra == VS_REACT_STAGGER && (mine || !self.out && commits && c.value != 0) {
            return (amount, flags);
        }
        (self.by, self.loose) = (None, false);
        let level = unit(flat(c.way)).unwrap_or(facing.map(|c| -c));
        let knock = match c.extra {
            VS_REACT_LAUNCH => add(c.way.map(|w| w * c.push), [0.0, 0.0, 1.0], if c.way[2].abs() < 0.2 { c.push * RISES } else { 0.0 }),
            VS_REACT_LIFT => add(level.map(|w| w * c.push * DRIFTS), [0.0, 0.0, 1.0], c.push),
            VS_REACT_SLAM => add(level.map(|w| w * c.push * DRIFTS), [0.0, 0.0, -1.0], c.push),
            _ => [0.0; 3],
        };
        self.hurt = Some(hurt);
        // On its feet or not, its life over with a blow that sends it nowhere: it goes down where it is.
        let what = set.start.iter().find(|l| self.out && c.extra == VS_REACT_STAGGER && l.on == On::Out);
        let what = what.or_else(|| set.start.iter().find(|l| l.on == On::Struck && self.may(set, targets, l, l.after, false, false)));
        self.hurt = None;
        // The last blow of an exchange: it goes off as the one who has lost it.
        let lost = self.trade.and(set.trade).map(|t| t.lose);
        let Some(to) = lost.or(what.map(|l| l.to)) else { return (amount, flags) };
        self.free();
        (self.target, self.knock) = (hurt.by, knock);
        self.buttons.iter_mut().for_each(Button::used);
        // It turns to the one who struck it, or its back to it.
        let turned = from.and_then(|f| unit(flat(f))).map(|w| if behind { w.map(|c| -c) } else { w });
        self.now.facing = turned.unwrap_or(facing);
        self.begin(set, to, targets, commands);
        self.facing = self.now.facing;
        (amount, flags)
    }

    /// What answers the blow it felt coming: that is all of it, unless it goes on (then the next of its answers, next time).
    fn senses(&mut self) -> Option<usize> {
        let mut s = self.sense.take()?;
        let to = s.to[s.turn % s.to.len()];
        s.turn += 1;
        self.sense = Some(s).filter(|s| s.again);
        Some(to)
    }

    /// `amount` off its life: what went. Never its end behind its guard.
    fn loses(&mut self, amount: f32, guards: bool) -> f32 {
        if self.now.life > 0.0 && self.now.flags & VS_ACTOR_ENDLESS == 0 && !self.out {
            self.life = (self.life - amount).max(if guards { self.life.min(1.0) } else { 0.0 });
            self.out = self.life <= 0.0;
        }
        amount
    }

    /// What its pilot sees: itself, the one it is locked on to, what comes at it.
    fn sees<'a>(&self, set: &'a Moveset, actors: &[Actor], sets: &HashMap<u32, Moveset>, projectiles: &[Projectile], targets: &[VsTarget]) -> Sight<'a> {
        let around = others(targets, &self.now);
        let foe = self.foe(&around);
        let other = foe.and_then(|t| actors.iter().find(|a| a.now.body == t.id));
        let does = other.and_then(|o| o.doing.zip(sets.get(&o.now.set))).map(|(d, s)| (d, &s.actions[d.action]));
        let own = self.doing.map(|d| (d, &set.actions[d.action]));
        let tank = self.tank.unwrap_or(EMPTY);
        // The soonest shot that comes at it, in steps.
        let coming = projectiles
            .iter()
            .filter(|p| p.actor != self.now.id)
            .filter_map(|p| {
                let to = sub(self.at(), p.at);
                let pace = sets.get(&p.set)?.shots.get(p.shot)?.speed * STEP_S;
                (dot(unit(to)?, p.way) > 0.95 && pace > 0.0).then_some(len(to) / pace)
            })
            .fold(f32::MAX, f32::min);
        let far = foe.map_or(f32::MAX, |t| len(sub(t.at, self.at())));
        Sight {
            set,
            pilot: self.now.pilot,
            level: self.now.level.clamp(0.0, 1.0),
            action: own.map(|(d, _)| (d.action, d.age, d.landed)),
            since: self.since,
            breaks: self.by.is_some_and(|h| h.frame < h.breaks),
            reels: self.by.is_some() || self.out || own.is_some_and(|(_, a)| a.flung.is_some() || a.down),
            energy: set.energy.map_or(1.0, |e| tank.energy / e.most),
            powered: tank.powered > 0,
            rises: tank.stocks >= 1.0 && tank.weak == 0 && set.techniques.iter().any(|t| t.powered && t.does != Does::Nothing),
            life: if self.now.life > 0.0 { self.life / self.now.life } else { 1.0 },
            ready: set.techniques.iter().filter(|t| !matches!(t.does, Does::Host(_)) && far <= t.near && self.ready(set, &around, t.slot).0 == 0).map(|t| (t.slot, t.kind.as_str())).collect(),
            locked: self.locked != 0,
            anyone: around.iter().any(somebody),
            far,
            strikes: does.is_some_and(|(d, a)| a.events.iter().any(|e| matches!(e.1, Do::Strike { .. }) && e.0 + 8 >= d.frame && e.0 <= d.frame + 30)),
            commits: does.is_some_and(|(_, a)| a.commits && a.flung.is_none()),
            guards: does.is_some_and(|(_, a)| a.guards),
            recharges: does.is_some_and(|(_, a)| a.recharge),
            fallen: other.is_some_and(|o| o.by.is_some()) || does.is_some_and(|(_, a)| a.flung.is_some() || a.down),
            over: other.is_some_and(|o| o.out),
            coming,
        }
    }

    /// Its energy, one step; whether it recharges is its action's.
    fn breathe(&mut self, set: &Moveset, commands: &mut Vec<VsCommand>) {
        if let Some(g) = set.guard {
            self.unguarded = self.unguarded.saturating_add(1);
            if self.unguarded > g.after {
                self.guard = self.guard.map(|l| l + g.regen * STEP_S).filter(|l| *l < g.most);
            }
        }
        let Some(e) = &set.energy else { return };
        let recharging = self.doing.is_some_and(|d| set.actions[d.action].recharge);
        let free = self.now.flags & VS_ACTOR_TIRELESS != 0;
        let drain = if free { 0.0 } else { self.doing.map_or(0.0, |d| set.actions[d.action].drain) };
        let t = self.tank.get_or_insert(Tank { energy: e.start, stocks: e.stocks_start, spares: e.spares_start, ..EMPTY });
        let worth = if t.weak == 2 { WEAK } else { 1.0 };
        // Another form's most.
        (t.energy, t.stocks) = (t.energy.min(e.most), (t.stocks + e.stocks_gain * STEP_S).min(e.stocks_most));
        t.spares = (t.spares + e.spares_gain * STEP_S).min(e.spares_most);
        let (mut said, mut weak) = (None, None);
        if t.weak == 2 && t.energy >= e.most {
            t.weak = 0;
            weak = Some(0.0);
        }
        if t.powered > 0 {
            t.powered -= 1;
            t.power = t.powered as f32 / e.power_lasts.max(1) as f32;
            if t.powered == 0 {
                t.power = 0.0;
                said = Some(0.0);
                if t.weak == 1 && !free {
                    t.weak = 2;
                    weak = Some(1.0);
                }
            }
        } else if recharging && t.energy < e.most {
            t.energy = (t.energy + e.charge * worth * STEP_S).min(e.most);
        } else if recharging && e.power_charge > 0 && e.power_lasts > 0 && (free || t.stocks >= 1.0) {
            t.power += 1.0 / e.power_charge as f32;
            if t.power >= 1.0 - 1e-4 {
                (t.power, t.powered) = (1.0, e.power_lasts);
                // Nothing costs him: the mode comes by his recharge as ever, its stock stays his.
                t.stocks -= f32::from(u8::from(!free));
                said = Some(1.0);
            }
        }
        if drain > 0.0 {
            t.energy = (t.energy - drain * STEP_S).max(0.0);
        } else if !recharging && t.energy < e.regen_limit {
            t.energy = (t.energy + e.regen * worth * STEP_S).min(e.regen_limit);
        }
        if let Some(amount) = weak {
            commands.push(VsCommand { kind: VS_COMMAND_WEAK, actor: self.now.id, amount, ..Default::default() });
        }
        if let Some(amount) = said {
            commands.push(VsCommand { kind: VS_COMMAND_POWER, actor: self.now.id, amount, ..Default::default() });
        }
    }

    fn begin(&mut self, set: &Moveset, to: usize, targets: &[VsTarget], commands: &mut Vec<VsCommand>) {
        let a = &set.actions[to];
        self.pay(set, a.cost, a.stocks);
        if let (true, Some(t)) = (set.energy.is_some() && self.now.flags & VS_ACTOR_TIRELESS == 0, &mut self.tank) {
            t.spares = (t.spares - a.spares).max(0.0);
        }
        if let Some([up, out]) = a.leap {
            let way = if self.now.stick[0].hypot(self.now.stick[1]) >= PUSHED { self.want() } else { [0.0; 3] };
            self.knock = add([0.0, 0.0, up], way, out);
        } else if a.air.is_some() && !self.doing.is_some_and(|d| set.actions[d.action].air.is_some()) {
            self.knock = [0.0; 3];
        }
        if a.row {
            self.row += 1;
        }
        if a.fresh_row {
            self.row = 0;
        }
        let was_charging = self.doing.is_some_and(|d| set.actions[d.action].charge > 0);
        if a.charge > 0 && !was_charging {
            self.charge = 0.0;
        }
        if a.seek && (self.prey(targets).is_none() || self.locked != 0) {
            self.target = self.find(set, a, targets);
        }
        let at = self.at();
        let aim = self.aim(targets, at).map_or(0.0, |w| w[2]);
        let clip = a.clips[if aim > set.rules.pitch { 1 } else if aim < -set.rules.pitch { 2 } else { 0 }];
        // A step goes round the one it is locked on to.
        let after = self.doing.filter(|d| d.scene.is_some() && !a.scene.is_empty()).map(|d| d.front);
        let whom = self.prey(targets).filter(|_| !a.scene.is_empty());
        let front = after.or_else(|| whom.and_then(|t| unit(flat(sub(t.at, at))))).or_else(|| self.foe(targets).and_then(|t| unit(flat(sub(t.at, at))))).or_else(|| unit(flat(self.now.facing))).unwrap_or([0.0, 1.0, 0.0]);
        // The place that puts its target, as the scene begins, where it is: where the scene before has just left it, which
        // the host has not said yet.
        let before = self.doing.and_then(|d| d.scene.map(|from| (from, d)));
        let left = before.map(|(from, d)| add(from, placed(d.front, lies(both(&set.actions[d.action].scene, d.frame).1, from, d.floor)), 1.0));
        let floor = before.map(|b| b.1.floor).or(whom.map(|t| t.at[2].min(self.now.floor))).unwrap_or(0.0);
        let scene = a.scene.first().and_then(|s| whom.map(|t| sub(left.unwrap_or(t.at), placed(front, s.2)))).map(|from| match (a.origin, before) {
            (Origin::Same, Some((same, _))) => same,
            (Origin::Ground, Some(_)) => [from[0], from[1], floor],
            // Its first place may be a step over the ground or under it, the other's is not: told from the ground they stand on.
            (_, None) if whom.is_some_and(|t| t.at[2] - floor < LAID) => [from[0], from[1], floor],
            // Half a step higher or lower than the place before: the same ground, and whoever stands on it stays on it.
            (_, Some((last, _))) if (from[2] - last[2]).abs() < 0.5 => [from[0], from[1], last[2]],
            _ => from,
        });
        let scene = scene.map(|from| {
            if a.origin != Origin::Target || before.is_none() {
                return from;
            }
            // A fall told from higher than it is now: it begins that much higher.
            let least = a.scene.iter().map(|s| s.2[2]).fold(f32::MAX, f32::min);
            [from[0], from[1], from[2].max(floor - LAID - least)]
        });
        self.doing = Some(Doing { action: to, frame: 0, age: 0, waited: 0, stop: 0, landed: false, front, scene, away: a.events.iter().any(|e| e.0 == 0 && matches!(e.1, Do::Leave)), let_go: false, floor });
        (self.blow, self.velocity, self.stuck) = (None, [0.0; 3], 0);
        self.struck.clear();
        commands.push(VsCommand { kind: VS_COMMAND_PLAY, actor: self.now.id, value: clip as u32, amount: a.fade, at: [f32::from(a.looped), 0.0, 0.0], set: self.now.set, ..Default::default() });
        if let Some(at) = scene {
            commands.push(VsCommand { kind: VS_COMMAND_SCENE, actor: self.now.id, target: self.target, at, way: front, ..Default::default() });
        }
    }

    /// Its target as it is now, unless it is gone or too far; that of a scene, however far it took them, until it has been
    /// gone for a while: the sequence is played to its end on the same one.
    fn prey(&self, targets: &[VsTarget]) -> Option<VsTarget> {
        if let Some((t, _)) = self.held.filter(|h| h.0.id == self.target) {
            return Some(t);
        }
        targets.iter().find(|t| t.id == self.target && self.target != 0 && t.flags & VS_TARGET_BODY != 0 && len(sub(t.at, self.at())) < KEPT.max(HOMING_FAR * f32::from(u8::from(self.doing.is_some())))).copied()
    }

    /// The level way the stick asks for, seen along the aim; the aim's when it rests.
    fn want(&self) -> V3 {
        let ahead = unit(flat(self.now.aim)).or_else(|| unit(flat(self.now.facing))).unwrap_or([0.0, 1.0, 0.0]);
        let [x, y] = self.now.stick;
        if x.hypot(y) >= PUSHED { unit([ahead[0] * y + ahead[1] * x, ahead[1] * y - ahead[0] * x, 0.0]).unwrap_or(ahead) } else { ahead }
    }

    /// The way the stick asks for in the air: ahead is along the aim, its height with it; its sides are level.
    fn heads(&self) -> V3 {
        let ([x, y], aim) = (self.now.stick, unit(self.now.aim).unwrap_or([0.0, 1.0, 0.0]));
        let Some(flat) = unit(flat(aim)).filter(|_| x.hypot(y) >= PUSHED) else { return aim };
        unit([aim[0] * y + flat[1] * x, aim[1] * y - flat[0] * x, aim[2] * y]).unwrap_or(aim)
    }

    /// The body to fight: the nearest within reach of a run, those ahead (of the stick, else of the aim) first.
    fn find(&self, set: &Moveset, a: &Action, targets: &[VsTarget]) -> u64 {
        if let Some(t) = self.foe(targets)
            && len(sub(t.at, self.at())) <= set.lock.map_or(0.0, |l| l.far)
        {
            return t.id;
        }
        let want = self.want();
        let aim = unit(self.now.aim).unwrap_or(want);
        let score = |t: &VsTarget| {
            let to = sub(t.at, self.at());
            let d = len(to);
            if a.cone > 0.0 {
                let cos = unit(to).map_or(1.0, |w| dot(w, aim));
                return (d <= a.seek_far && cos >= a.cone).then_some((1.0 - cos) * 1.0e4 + d);
            }
            let cos = unit(flat(to)).map_or(1.0, |w| dot(w, want));
            (d <= a.seek_far && (cos > 0.0 || d < 2.5)).then_some(d * (2.0 - cos))
        };
        targets.iter().filter(|t| somebody(t)).filter_map(|t| score(t).map(|s| (s, t.id))).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map_or(0, |x| x.1)
    }
}

/// Where a path is at `frame`: right, ahead.
fn along(path: &[(u32, f32, f32)], frame: u32) -> [f32; 2] {
    let i = path.partition_point(|p| p.0 <= frame);
    match (i.checked_sub(1).map(|i| path[i]), path.get(i)) {
        (Some(a), Some(b)) => {
            let k = (frame - a.0) as f32 / (b.0 - a.0) as f32;
            [a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k]
        }
        (Some(a), None) => [a.1, a.2],
        (None, b) => b.map_or([0.0; 2], |b| [b.1, b.2]),
    }
}

/// Right, ahead and up of `front` as a way of the world.
fn placed(front: V3, p: V3) -> V3 {
    [front[0] * p[1] + front[1] * p[0], front[1] * p[1] - front[0] * p[0], p[2]]
}

/// Where a scene has the two at `frame`.
fn both(scene: &[(u32, V3, V3)], frame: u32) -> (V3, V3) {
    let i = scene.partition_point(|p| p.0 <= frame).clamp(1, scene.len());
    let a = &scene[i - 1];
    let Some(b) = scene.get(i).filter(|_| frame >= a.0) else { return (a.1, a.2) };
    let k = (frame - a.0) as f32 / (b.0 - a.0) as f32;
    let mix = |x: V3, y: V3| add(x, sub(y, x), k);
    (mix(a.1, b.1), mix(a.2, b.2))
}

/// `p` of a scene from `from`, no lower than the `floor` it began on: the game waits under its ground, out of sight; a
/// body put there in a title's world falls asleep or is lost.
fn over(p: V3, from: V3, floor: f32) -> V3 {
    [p[0], p[1], p[2].max(floor - from[2])]
}

/// [`over`] for the one it holds, who may lie on it.
fn lies(p: V3, from: V3, floor: f32) -> V3 {
    [p[0], p[1], p[2].max(floor - LAID - from[2])]
}

/// The one of `of` for a charge (with `levels`), else for the part of the move.
fn level(of: &[usize], levels: &[f32], charge: f32, part: usize) -> usize {
    let i = if levels.is_empty() { part } else { levels.iter().filter(|l| charge >= **l).count() };
    of[i.min(of.len() - 1)]
}

impl Sim {
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// A moveset put under its number; what was running on the old one is over, its projectiles gone.
    pub fn put(&mut self, set: u32, m: Moveset) {
        self.sets.insert(set, m);
        self.actors.iter_mut().filter(|a| a.now.set == set).for_each(Actor::free);
        self.projectiles.retain(|p| p.set != set);
        self.helpers.retain(|h| h.set != set);
        self.marks.retain(|m| m.set != set);
    }

    /// `energy` and `stocks` taken from (or given to) an actor for something the host does; whether it could pay.
    pub fn spend(&mut self, id: u32, energy: f32, stocks: f32, how: u32) -> Option<bool> {
        let a = self.actors.iter_mut().find(|a| a.now.id == id)?;
        let Some(set) = self.sets.get(&a.now.set) else { return Some(true) };
        if how & VS_SPEND_GIVE != 0 {
            a.give(set, energy, stocks);
            return Some(true);
        }
        let can = a.can_pay(set, energy, stocks, how & VS_SPEND_POWERED != 0);
        if can && how & VS_SPEND_ASK == 0 {
            a.pay(set, energy, stocks);
        }
        Some(can)
    }

    /// The techniques of actor `id` as they stand now, into `out`; how many it has.
    pub fn techniques(&self, id: u32, mut out: impl FnMut(VsTechnique)) -> Option<u32> {
        let a = self.actors.iter().find(|a| a.now.id == id)?;
        let Some(set) = self.sets.get(&a.now.set) else { return Some(0) };
        let around = others(&self.targets, &a.now);
        // What it costs is said to one who pays nothing too: the host shows that it is not asked.
        let free = set.energy.is_none();
        for t in &set.techniques {
            let mut v = VsTechnique {
                slot: t.slot,
                why: a.ready(set, &around, t.slot).0,
                energy: if free { 0.0 } else { t.energy },
                stocks: if free { 0.0 } else { t.stocks },
                powered: u32::from(t.powered),
                target: u32::from(t.target.is_some()),
                running: u32::from(matches!(t.does, Does::Action(i) | Does::Either(i, _) if a.doing.is_some_and(|d| d.action == i))),
                name: [0; 48],
                kind: [0; 16],
            };
            // Whole letters only.
            let put = |to: &mut [u8], from: &str| {
                let n = (0..to.len()).rev().find(|n| from.is_char_boundary(*n)).unwrap_or(0).min(from.len());
                to[..n].copy_from_slice(&from.as_bytes()[..n]);
            };
            put(&mut v.name, &t.name);
            put(&mut v.kind, &t.kind);
            out(v);
        }
        Some(set.techniques.len() as u32)
    }

    /// `dt_ns` nanoseconds later, the world as the host says.
    pub fn step(&mut self, dt_ns: u64, actors: &[VsActorIn], contacts: &[VsContact], targets: &[VsTarget]) {
        self.commands.clear();
        self.helped.clear();
        self.targets.clear();
        self.targets.extend(targets.iter().filter(|t| t.id != 0 && t.id & VS_HELPER_BODY == 0 && finite(&t.at) && t.radius.is_finite()));
        for a in &mut self.actors {
            a.seen = false;
        }
        // A body the host does not show among the others.
        for a in actors {
            if a.body != 0 && finite(&a.at) && !self.targets.iter().any(|t| t.id == a.body) {
                self.targets.push(VsTarget { id: a.body, flags: VS_TARGET_BODY, radius: 0.35, at: a.at, facing: a.facing, ..Default::default() });
            }
        }
        // Their other bodies after them all: under a number, the first is the one that stands for it.
        for a in actors {
            if a.body != 0 && a.other_radius > 0.0 && a.other_radius.is_finite() && finite(&a.other) {
                self.targets.push(VsTarget { id: a.body, flags: VS_TARGET_BODY | VS_TARGET_OTHER, radius: a.other_radius, at: a.other, facing: a.facing, half: if a.other_half.is_finite() { a.other_half } else { 0.0 }, ..Default::default() });
            }
        }
        for h in &self.helpers {
            let Some(b) = self.sets.get(&h.set).map(|s| &s.helpers[h.what]).filter(|b| (b.life > 0.0 || b.shelters > 0.0) && h.part != Part::Goes) else { continue };
            // One that shelters its actor is a body of its actor's: what strikes both strikes once, each takes its part.
            let body = actors.iter().find(|a| a.id == h.actor).map_or(0, |a| a.body);
            let (id, flags) = if b.shelters > 0.0 && body != 0 { (body, VS_TARGET_BODY | VS_TARGET_OTHER) } else { (h.body(), VS_TARGET_BODY | VS_TARGET_HELPER) };
            self.targets.push(VsTarget { id, flags, radius: b.radius, at: h.at, facing: h.facing, half: b.half, ..Default::default() });
        }
        for a in actors {
            // A body lost for a pass (a position not finite) stays where it was.
            let sound = finite(&a.at) && finite(&a.aim) && finite(&a.facing) && a.hands.iter().all(finite) && a.stick.iter().all(|s| s.is_finite());
            let i = match self.actors.iter().position(|x| x.now.id == a.id) {
                Some(i) => i,
                None if sound => {
                    self.actors.push(Actor::new(*a));
                    self.actors.len() - 1
                }
                None => continue,
            };
            let known = &mut self.actors[i];
            known.seen = true;
            let ran = std::mem::replace(&mut known.ran, ([0.0; 3], 0)).1;
            let pressed = known.now.pressed | a.pressed;
            let changed = known.now.set != a.set;
            if sound {
                let (meant, went) = (len(known.moved), unit(known.moved).map_or(0.0, |w| dot(sub(a.at, known.now.at), w)));
                known.stuck = if meant < 0.02 {
                    known.stuck
                } else if went < 0.3 * meant {
                    known.stuck + ran
                } else {
                    0
                };
                known.now = *a;
                known.moved = [0.0; 3];
            }
            known.now.pressed = pressed;
            if a.flags & VS_ACTOR_WHOLE != 0 {
                let busy = known.doing.is_some() || known.by.is_some();
                *known = Actor::new(known.now);
                // Nothing of another's is left on it.
                let commands = &mut self.commands;
                self.marks.retain(|m| {
                    let its = a.body != 0 && m.target == a.body;
                    if its {
                        m.ended(false, commands);
                    }
                    !its
                });
                if busy {
                    self.commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: a.id, ..Default::default() });
                }
            }
            if a.flags & VS_ACTOR_ENDLESS != 0 && !known.out || known.life > a.life {
                known.life = a.life;
            }
            let around = others(&self.targets, &known.now);
            let targets: &[VsTarget] = &around;
            let set = self.sets.get(&known.now.set);
            let recharging = known.doing.is_some_and(|d| set.is_some_and(|s| s.actions.get(d.action).is_some_and(|x| x.recharge)));
            let broken_off = a.flags & VS_ACTOR_STRUCK != 0 && recharging;
            if broken_off {
                // Its button let go first: held through the blow, it does not begin again by itself.
                known.refused |= VS_BUTTON_CHARGE;
            }
            // Another moveset (another form): what it did was the old one's.
            if changed {
                known.sense = None;
            }
            if (a.flags & VS_ACTOR_BROKEN != 0 || changed || broken_off) && known.doing.is_some() {
                known.free();
                known.buttons.iter_mut().for_each(Button::used);
                self.commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: a.id, ..Default::default() });
            }
            if let Some(set) = self.sets.get(&known.now.set) {
                known.lock_on(set, targets, a.pressed, &mut self.commands);
                if a.ask != 0 {
                    known.asked = Some((a.ask - 1, 0));
                }
                // It felt it coming: what it did gives way to its answer, unless nothing may.
                let struck = a.flags & VS_ACTOR_STRUCK != 0 && a.flags & VS_ACTOR_BROKEN == 0;
                known.risen |= a.flags & VS_ACTOR_RISEN != 0;
                if struck && known.sense.is_none() {
                    let by = known.foe(targets).filter(|t| len(sub(t.at, known.at())) <= KEPT).map_or_else(|| known.seen(targets, 0.0, KEPT, 0.0), |t| t.id);
                    let to = targets.iter().find(|t| t.id == by && by != 0).map(|t| sub(t.at, known.at()));
                    known.hurt = Some(Hurt { by, far: to.map_or(f32::MAX, len), hard: a.flags & VS_ACTOR_HARD != 0, behind: to.is_some_and(|to| dot(flat(to), known.now.facing) < 0.0), react: None });
                    if known.doing.is_some_and(|d| set.actions[d.action].guards) {
                        self.commands.push(VsCommand { kind: VS_COMMAND_UNTOUCHED, actor: a.id, ..Default::default() });
                    }
                }
                if struck && known.sense.is_some() {
                    self.commands.push(VsCommand { kind: VS_COMMAND_UNTOUCHED, actor: a.id, ..Default::default() });
                    if !known.doing.is_some_and(|d| set.actions[d.action].commits) {
                        let Some(to) = known.senses() else { continue };
                        known.target = match known.foe(targets) {
                            Some(t) => t.id,
                            None => known.seen(targets, 0.0, KEPT, 0.0),
                        };
                        known.begin(set, to, targets, &mut self.commands);
                    }
                }
            }
        }
        self.actors.retain(|a| a.seen);
        for c in contacts {
            if let Some(i) = self.projectiles.iter().position(|p| p.id == c.projectile) {
                let p = self.projectiles.remove(i);
                let at = if finite(&c.at) { c.at } else { p.at };
                if let Some((set, shot)) = self.sets.get(&p.set).and_then(|s| Some((s, s.shots.get(p.shot)?))) {
                    let (boost, own) = self.actors.iter().find(|a| a.now.id == p.actor).map_or(((1.0, false), 0), |a| ((a.boost.0[1], a.powered()), a.now.body));
                    blast(set, shot, p.actor, boost, at, [0, own], &self.targets, &mut self.commands);
                }
                self.commands.push(VsCommand { kind: VS_COMMAND_SPENT, actor: p.actor, value: p.id, amount: 1.0, at, way: p.way, ..Default::default() });
            }
        }
        for a in actors.iter().filter(|a| a.body != 0 && a.wound > 0.0 && a.wound.is_finite() && a.wound_push.is_finite() && finite(&a.wound_way)) {
            // As a shot that met it: nobody's projectile.
            self.commands.push(VsCommand { kind: VS_COMMAND_HIT, actor: a.wound_by, value: u32::MAX, extra: a.wound_react, target: a.body, amount: a.wound, push: a.wound_push, at: a.at, way: a.wound_way, ..Default::default() });
        }
        self.answer(0);
        self.left += dt_ns.min(STEP_NS * MOST_STEPS);
        while self.left >= STEP_NS {
            self.left -= STEP_NS;
            self.tick += 1;
            let from = self.commands.len();
            self.time();
            self.place();
            self.think();
            self.trade();
            self.mark();
            self.fly();
            self.act();
            self.help();
            self.answer(from);
        }
        self.publish();
    }

    /// The time one of them has stopped, one step: over when its time is, or whoever stopped it is gone, out or no longer
    /// its own master. Then what was done to each meanwhile reaches it, all at once.
    fn time(&mut self) {
        let Some(s) = &mut self.stop else { return };
        s.left = s.left.saturating_sub(1);
        let owner = self.actors.iter().find(|a| a.now.id == s.owner).filter(|a| !a.out && a.by.is_none() && a.now.flags & VS_ACTOR_BROKEN == 0);
        if s.left > 0 && owner.is_some() {
            return;
        }
        let owner = s.owner;
        self.stop = None;
        self.commands.push(VsCommand { kind: VS_COMMAND_STOP, actor: owner, ..Default::default() });
        for c in std::mem::take(&mut self.kept) {
            if let Some(a) = self.actors.iter_mut().find(|a| a.now.body != 0 && a.now.body == c.target) {
                // Whatever it was doing, guarding or seeing it come: it has happened.
                a.sense = None;
                if a.doing.is_some_and(|d| d.scene.is_none()) {
                    a.free();
                }
            }
            self.commands.push(VsCommand { actor: owner, flags: c.flags & !SAID, ..c });
        }
    }

    /// What blows have left on others, one step: its points, its end. While time stands still nothing of it goes on.
    fn mark(&mut self) {
        let Sim { marks, actors, sets, targets, commands, stop, .. } = self;
        for a in actors.iter_mut() {
            a.bound = 0;
        }
        if stop.is_some() {
            for m in marks.iter().filter(|m| sets.get(&m.set).is_some_and(|s| s.marks[m.what].holds)) {
                actors.iter_mut().filter(|a| a.now.body == m.target).for_each(|a| a.bound = m.left);
            }
            return;
        }
        marks.retain_mut(|m| {
            let Some(of) = sets.get(&m.set).and_then(|s| s.marks.get(m.what)) else { return false };
            let (owner, whose) = (actors.iter().position(|a| a.now.id == m.actor), actors.iter().position(|a| a.now.body != 0 && a.now.body == m.target));
            if owner.is_some_and(|i| actors[i].now.flags & VS_ACTOR_PAUSED != 0) {
                return true;
            }
            (m.age, m.left) = (m.age + 1, m.left.saturating_sub(1));
            m.lost = if targets.iter().any(|t| t.id == m.target) { 0 } else { m.lost + 1 };
            let mut over = m.left == 0 && m.age % of.every != 0 || m.lost > MISSING || owner.is_none_or(|i| of.by_owner && (actors[i].out || actors[i].since == 0));
            if let Some(a) = whose.map(|i| &mut actors[i]) {
                let does = a.doing.and_then(|d| sets.get(&a.now.set).map(|s| &s.actions[d.action]));
                over |= a.out || of.by_recharge && does.is_some_and(|d| d.recharge) || of.by_dodge && !of.holds && a.now.pressed & VS_BUTTON_DODGE != 0;
                if of.holds {
                    m.left = m.left.saturating_sub(of.struggle * a.now.pressed.count_ones());
                    if m.left > 0 && !over {
                        a.bound = a.bound.max(m.left);
                    }
                }
            }
            if !over && of.damage > 0.0 && m.age % of.every == 0 {
                let at = targets.iter().find(|t| t.id == m.target).map_or([0.0; 3], |t| t.at);
                commands.push(VsCommand { kind: VS_COMMAND_HIT, actor: m.actor, extra: VS_REACT_NONE, target: m.target, amount: of.damage, at, way: [0.0, 1.0, 0.0], ..Default::default() });
            }
            over |= m.left == 0;
            if over {
                m.ended(of.holds, commands);
                if of.holds && let Some(i) = whose && !actors[i].out {
                    commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: actors[i].now.id, ..Default::default() });
                }
            }
            !over
        });
    }

    /// The blow of `c` leaves `what` of moveset `set` on its target: from now on, for its whole time.
    fn leaves(&mut self, c: &VsCommand, set: u32, what: usize) {
        let Some(of) = self.sets.get(&set).and_then(|s| s.marks.get(what)).copied() else { return };
        self.marks.retain(|m| !(m.target == c.target && m.set == set && m.what == what));
        if self.marks.len() >= MOST_MARKS {
            self.marks.remove(0).ended(false, &mut self.commands);
        }
        self.marks.push(Left { actor: c.actor, set, what, target: c.target, left: of.steps, age: 0, lost: 0 });
        self.commands.push(VsCommand { kind: VS_COMMAND_MARK, actor: c.actor, value: what as u32, extra: u32::from(of.holds), target: c.target, amount: of.steps as f32 * STEP_S, at: c.at, way: c.way, set, ..Default::default() });
        if !of.holds {
            return;
        }
        if let Some(a) = self.actors.iter_mut().find(|a| a.now.body != 0 && a.now.body == c.target && !a.out) {
            a.free();
            a.buttons.iter_mut().for_each(Button::used);
            (a.bound, a.knock, a.asked) = (of.steps, [0.0; 3], None);
            if let Some(clip) = of.clip {
                self.commands.push(VsCommand { kind: VS_COMMAND_PLAY, actor: a.now.id, value: clip as u32, amount: 0.08, at: [1.0, 0.0, 0.0], set, ..Default::default() });
            }
        }
    }

    /// A blow landed on it: what it ends of what is left on it.
    fn freed(&mut self, target: u64) {
        let Sim { marks, sets, actors, commands, .. } = self;
        marks.retain(|m| {
            let Some(of) = sets.get(&m.set).and_then(|s| s.marks.get(m.what)).filter(|o| m.target == target && o.by_hit) else { return true };
            m.ended(of.holds, commands);
            if of.holds {
                actors.iter_mut().filter(|a| a.now.body == target).for_each(|a| a.bound = 0);
            }
            false
        });
    }

    /// The projectiles, one step.
    fn fly(&mut self) {
        let Sim { projectiles, commands, targets, sets, actors, stop, .. } = self;
        projectiles.retain_mut(|p| {
            if actors.iter().any(|a| a.now.id == p.actor && a.now.flags & VS_ACTOR_PAUSED != 0) || stop.is_some_and(|s| s.owner != p.actor) {
                return true;
            }
            let Some(shot) = sets.get(&p.set).and_then(|s| s.shots.get(p.shot)) else { return false };
            if stop.is_some() && shot.hangs > 0.0 {
                let (own, on) = (actors.iter().find(|a| a.now.id == p.actor).map_or(0, |a| a.now.body), add(p.at, p.way, shot.hangs + shot.speed * STEP_S));
                if targets.iter().any(|t| t.id != own && from(t, p.at, on) <= t.radius + shot.radius) {
                    p.before = p.at;
                    return true;
                }
            }
            if let Some(t) = targets.iter().find(|t| t.id == p.target && p.target != 0)
                && let Some(to) = unit(sub(t.at, p.at))
                && dot(to, p.way) > 0.0
            {
                p.way = turned(p.way, to, shot.turn * STEP_S);
            }
            p.before = p.at;
            let own = actors.iter().find(|a| a.now.id == p.actor).map_or(0, |a| a.now.body);
            p.at = add(p.at, p.way, shot.speed * STEP_S);
            p.steps += 1;
            let met = targets
                .iter()
                .filter(|t| t.flags & (VS_TARGET_BODY | VS_TARGET_THING) != 0 && !its_own(t.id, own, p.actor) && from(t, p.before, p.at) <= t.radius + shot.radius)
                .min_by(|a, b| len(sub(a.at, p.before)).total_cmp(&len(sub(b.at, p.before))));
            if let Some(t) = met {
                let owner = actors.iter_mut().find(|a| a.now.id == p.actor);
                let boost = owner.as_ref().map_or((1.0, false), |a| (a.boost.0[1], a.powered()));
                // His action waits for it: what follows is its blow.
                if let Some(a) = owner
                    && somebody(t)
                    && a.doing.is_some_and(|d| sets.get(&a.now.set).is_some_and(|s| s.actions[d.action].links.iter().any(|l| l.on == On::Met)))
                {
                    a.met = t.id;
                    commands.push(VsCommand { kind: VS_COMMAND_SPENT, actor: p.actor, value: p.id, at: p.at, way: p.way, ..Default::default() });
                    return false;
                }
                // On its near side.
                let at = add(t.at, p.way, -t.radius);
                commands.push(VsCommand { kind: VS_COMMAND_HIT, actor: p.actor, value: p.id, extra: shot.react, target: t.id, amount: shot.damage * boost.0 * if boost.1 { shot.powered } else { 1.0 }, push: shot.push, at, way: p.way, flags: marks(shot.mark), ..Default::default() });
                blast(&sets[&p.set], shot, p.actor, boost, at, [t.id, own], targets, commands);
                return false;
            }
            let over = p.steps >= shot.life;
            if over {
                commands.push(VsCommand { kind: VS_COMMAND_SPENT, actor: p.actor, value: p.id, at: p.at, way: p.way, ..Default::default() });
            }
            !over
        });
        for a in actors.iter_mut() {
            a.flying = projectiles.iter().filter(|p| p.actor == a.now.id).count() as u32;
        }
    }

    /// The actors, one step.
    fn act(&mut self) {
        let Sim { actors, projectiles, commands, targets, sets, next_projectile, next_helper, helpers, stop, .. } = self;
        // Whom a scene holds at this step.
        let mut holds: Vec<(u64, Held)> = Vec::new();
        // Who has changed places with whom, and where that one is now; those nobody can do it with.
        let mut swaps: Vec<(u32, u64, V3, V3)> = Vec::new();
        let taken: Vec<u64> = actors.iter().filter(|a| a.out || a.by.is_some() || a.trade.is_some() || a.now.flags & (VS_ACTOR_FEARLESS | VS_ACTOR_PAUSED) != 0 || a.doing.is_some_and(|d| d.scene.is_some())).map(|a| a.now.body).collect();
        for a in actors.iter_mut() {
            let Some(set) = sets.get(&a.now.set) else { continue };
            let around = others(targets, &a.now);
            let targets: &[VsTarget] = &around;
            a.ran.1 += 1;
            for (i, b) in a.buttons.iter_mut().enumerate() {
                // A press that waited in vain for what it does now to leave it a place.
                if b.press.is_some_and(|age| age >= set.rules.buffer) && a.doing.is_some() {
                    commands.push(VsCommand { kind: VS_COMMAND_REFUSED, actor: a.now.id, value: BUTTONS[i], extra: VS_WHY_BUSY, ..Default::default() });
                }
                b.step(a.now.held & BUTTONS[i] != 0, a.now.pressed & BUTTONS[i] != 0, set.rules.hold, set.rules.buffer);
            }
            a.now.pressed = 0;
            // As it is until the host lets it go on.
            if a.now.flags & VS_ACTOR_PAUSED != 0 || still(*stop, a) {
                (a.velocity, a.asked, a.hurt, a.risen) = ([0.0; 3], None, None, false);
                a.buttons.iter_mut().for_each(Button::used);
                continue;
            }
            for (i, b) in a.buttons.iter().enumerate() {
                if b.down.is_none() {
                    a.refused &= !BUTTONS[i];
                }
            }
            a.since = a.since.saturating_add(1);
            a.firm = a.firm.saturating_sub(1);
            a.breathe(set, commands);
            a.boost.1 = a.boost.1.saturating_sub(1);
            if a.boost.1 == 0 {
                a.boost.0 = [1.0; 2];
            }
            a.sense = a.sense.take().map(|s| Sensing { left: s.left - 1, ..s }).filter(|s| s.left > 0);
            a.lost = if a.foe(targets).is_some() { 0 } else { a.lost.saturating_add(1) };
            if let Some((slot, age)) = a.asked {
                let (why, whom) = a.ready(set, targets, slot);
                if why == 0 {
                    a.asked = None;
                    let t = set.techniques.iter().find(|t| t.slot == slot);
                    match t.map(|t| &t.does) {
                        Some(Does::Action(to) | Does::Either(to, _)) if a.now.pilot != VS_PILOT_HOST || !matches!(t.map(|t| &t.does), Some(Does::Either(..))) => {
                            let (energy, stocks) = t.map_or((0.0, 0.0), |t| (t.pays, t.stocks));
                            a.pay(set, energy, stocks);
                            a.buttons.iter_mut().for_each(Button::used);
                            a.target = whom;
                            a.begin(set, *to, targets, commands);
                        }
                        // The host's: it says when it is paid.
                        _ => commands.push(VsCommand { kind: VS_COMMAND_TECHNIQUE, actor: a.now.id, value: slot, target: whom, ..Default::default() }),
                    }
                    continue;
                }
                // What it does now may end in time; nothing else changes by waiting.
                a.asked = Some((slot, age + 1)).filter(|_| why == VS_WHY_BUSY && age < set.rules.buffer);
                if a.asked.is_none() {
                    let (energy, stocks) = set.techniques.iter().find(|t| t.slot == slot).map_or((0.0, 0.0), |t| (t.energy, t.stocks));
                    commands.push(VsCommand { kind: VS_COMMAND_REFUSED, actor: a.now.id, extra: why, target: u64::from(slot) + 1, amount: energy, push: stocks, ..Default::default() });
                }
            }
            if a.now.flags & VS_ACTOR_BROKEN != 0 {
                (a.hurt, a.risen) = (None, false);
                continue;
            }
            // In the hands of another's scene: where that has it, whatever it asks.
            if let Some(h) = a.by {
                let to = sub(h.at, a.at());
                let far = len(to);
                let pace = if h.cut { f32::MAX } else { SCENE_PACE };
                a.velocity = if far < 1e-4 { [0.0; 3] } else { to.map(|c| c / far * (far / STEP_S).min(pace)) };
                (a.facing, a.moved, a.ran.0) = (h.way, add(a.moved, a.velocity, STEP_S), add(a.ran.0, a.velocity, 1.0));
                (a.hurt, a.risen) = (None, false);
                continue;
            }
            if a.out && a.doing.is_none() {
                continue;
            }
            if a.bound > 0 {
                (a.velocity, a.hurt, a.risen, a.asked) = ([0.0; 3], None, false, None);
                a.buttons.iter_mut().for_each(Button::used);
                continue;
            }
            let Some(mut d) = a.doing else {
                if let Some(l) = a.choose(set, targets, &set.start, 0, false, false, commands) {
                    // What goes on by itself takes nothing asked meanwhile.
                if l.button != 0 {
                    a.buttons[button(l.button)].used();
                }
                    a.begin(set, l.to, targets, commands);
                }
                (a.hurt, a.risen) = (None, false);
                continue;
            };
            let act = &set.actions[d.action];
            a.watch(targets);
            let prey = a.prey(targets);
            if !act.scene.is_empty() && !d.let_go && (prey.is_none() || d.scene.is_none()) {
                // Nobody to play it with any more.
                a.free();
                commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: a.now.id, ..Default::default() });
                continue;
            }
            let to = prey.map(|t| sub(t.at, a.at()));
            let own = if act.arm > 0.0 { act.arm } else { ARM };
            let reach = set.blows.iter().map(|b| b.reach).fold(0.0, f32::max).min(1.4).max(own + 0.3) + prey.map_or(0.0, |t| t.radius);
            let near = to.is_none_or(|t| len(flat(t)) <= reach);
            let arm = own + prey.map_or(0.0, |t| t.radius);
            // In the air, level with it too: over its head or under its feet every blow would miss, for ever.
            let afoot = a.now.flags & VS_ACTOR_GROUNDED != 0;
            let close = to.is_none_or(|t| len(flat(t)) <= arm && (afoot || t[2].abs() <= LEVEL));
            let was = a.facing;
            a.facing = match act.face {
                Face::Target => to.and_then(|t| unit(flat(t))),
                Face::Aim => a.aim(targets, a.at()).and_then(|w| unit(flat(w))),
                Face::Foe => to.or_else(|| a.aim(targets, a.at())).and_then(|w| unit(flat(w))),
                Face::Run => Some(a.want()),
                // Locked on, he looks at the other whatever he does.
                Face::Keep => a.foe(targets).and_then(|t| unit(flat(sub(t.at, a.at())))),
            }
            .unwrap_or([0.0; 3]);
            a.turn = 0.0;
            if act.face == Face::Run {
                let before = unit(flat(was)).unwrap_or(if d.age == 0 { d.front } else { a.facing });
                a.turn = dot(before, a.facing).clamp(-1.0, 1.0).acos();
                if act.turns > 0.0 {
                    // Right round, by its left: it has no shorter side.
                    let to = if a.turn > 3.1 { [-before[1], before[0], 0.0] } else { a.facing };
                    a.facing = turned(before, to, act.turns);
                }
            }
            let before = was;
            if d.stop > 0 {
                d.stop -= 1;
                a.velocity = [0.0; 3];
                a.doing = Some(d);
                continue;
            }
            // Drawn to its target until at arm's length, or until a blow landed.
            let held = d.scene.map(|from| {
                let (me, him) = both(&act.scene, d.frame + 1);
                let (me, him) = (over(me, from, d.floor), lies(him, from, d.floor));
                // From one shot to another of the same scene, and as it begins: there at once.
                let cuts = d.frame == 0 || len(sub(me, over(both(&act.scene, d.frame).0, from, d.floor))) > CUT;
                a.facing = d.front;
                if let Some(t) = prey.filter(|_| !d.let_go) {
                    let there = add(from, placed(d.front, him), 1.0);
                    let looks = act.looks.iter().rfind(|l| l.0 <= d.frame + 1).map_or(d.front, |l| {
                        let (right, ahead) = l.1.to_radians().sin_cos();
                        placed(d.front, [right, ahead, 0.0])
                    });
                    a.carry = Some((t.id, there, looks));
                    // Caught this very step, he may be far from where the scene begins: over the one who throws, say.
                    let was = a.carried.filter(|c| c.0 == t.id).map_or(t.at, |c| c.1);
                    let cut = len(sub(there, was)) > CUT;
                    (a.carried, a.cut) = (Some((t.id, there)), a.cut || cut);
                    holds.push((t.id, Held { who: a.now.id, at: there, way: looks, cut, frame: d.frame + 1, set: a.now.set, clip: act.victim, breaks: act.breaks }));
                }
                // Where the scene has it, as fast as it takes: the host may have stopped it on its way.
                let to = sub(add(from, placed(d.front, me), 1.0), a.at());
                let far = len(to);
                let pace = if cuts { f32::MAX } else { SCENE_PACE };
                if d.away || far < 1e-4 { [0.0; 3] } else { to.map(|c| c / far * (far / STEP_S).min(pace)) }
            });
            if held.is_none() || d.let_go {
                (a.carried, a.cut) = (None, false);
            }
            // Sent off: as the blow sent it, falling, slowing, never through the ground.
            if let Some((falls, slows)) = act.flung.or(act.air) {
                let keeps = (1.0 - slows * STEP_S).max(0.0);
                a.knock = [a.knock[0] * keeps, a.knock[1] * keeps, a.knock[2] * keeps - falls * STEP_S];
            }
            a.velocity = match to {
                _ if held.is_some() => held.unwrap_or_default(),
                _ if act.clings > 0.0 && let Some(out) = unit(flat(a.now.wall)) => {
                    // Up the wall, along it, kept against it; he looks into it.
                    a.facing = out.map(|c| -c);
                    let [x, y] = a.now.stick;
                    let k = if x.hypot(y) < PUSHED { 0.0 } else { act.clings / x.hypot(y).max(1.0) };
                    let up = (y * k).max((a.now.floor - a.at()[2]) / STEP_S);
                    add([-out[1] * x * k, out[0] * x * k, up], out, -CLINGS)
                }
                _ if let Some(t) = a.trade => {
                    let to = sub(t.at, a.at());
                    unit(to).map_or([0.0; 3], |w| w.map(|c| c * (len(to) / STEP_S).min(TRADE_PACE)))
                }
                _ if act.flung.is_some() => [a.knock[0], a.knock[1], a.knock[2].max((a.now.floor - a.at()[2]) / STEP_S)],
                Some(t) if act.lunge > 0.0 && d.age >= act.moves_from && !close && (!d.landed || act.looped) => {
                    let t = if afoot { flat(t) } else { t };
                    // Never past it: a step of the fastest is a metre.
                    let pace = act.lunge.min((len(t) - arm + 0.03).max(0.0) / STEP_S);
                    unit(t).map_or([0.0; 3], |w| w.map(|c| c * pace))
                }
                Some(t) if act.gives > 0.0 && d.age >= act.moves_from && len(flat(t)) < arm - 0.05 && (!d.landed || act.looped) => {
                    let pace = act.gives.min((arm - len(flat(t))) / STEP_S);
                    unit(flat(t)).map_or([0.0; 3], |w| w.map(|c| -c * pace))
                }
                _ if act.run > 0.0 && d.age >= act.moves_from && act.steered && a.now.stick[0].hypot(a.now.stick[1]) < PUSHED => [0.0; 3],
                _ if act.run > 0.0 && d.age >= act.moves_from => {
                    // On foot level; in the air along the aim itself, up or down with it, and the stick's side of it.
                    let way = if a.now.flags & VS_ACTOR_GROUNDED != 0 { a.want() } else { a.heads() };
                    unit(way).map_or([0.0; 3], |w| w.map(|c| c * act.run))
                }
                _ if !act.path.is_empty() => {
                    let ([x0, y0], [x1, y1]) = (along(&act.path, d.frame), along(&act.path, d.frame + 1));
                    let (f, r) = (d.front, [d.front[1], -d.front[0], 0.0]);
                    // Who strikes does not go through the one he strikes, however far his own step takes him (VEGETA's charged
                    // blows): past him, he would send him back the way he came.
                    let strikes = act.face == Face::Target && act.events.iter().any(|e| matches!(e.1, Do::Strike { .. }));
                    let room = to.filter(|_| strikes).map_or(f32::MAX, |t| (dot(flat(t), f) - BODIES).max(0.0));
                    let ahead = y1 - y0;
                    add(f.map(|c| c * ahead.min(room.max(ahead.min(0.0))) / STEP_S), r, (x1 - x0) / STEP_S)
                }
                _ if act.air.is_some() => [a.knock[0], a.knock[1], a.knock[2].max((a.now.floor - a.at()[2]) / STEP_S)],
                _ => [0.0; 3],
            };
            a.moved = add(a.moved, a.velocity, STEP_S);
            a.ran.0 = add(a.ran.0, a.velocity, 1.0);
            if act.charge > 0 {
                let powered = act.charge_powered > 0 && a.powered();
                a.charge = (a.charge + 1.0 / if powered { act.charge_powered } else { act.charge } as f32).min(1.0);
            }
            if let Some((at, most)) = act.wait
                && d.frame >= at
                && d.waited < most
                && !near
                && !d.landed
            {
                d.waited += 1;
                a.doing = Some(d);
                continue;
            }
            d.frame += 1;
            d.age += 1;
            for (_, what) in act.events.iter().filter(|e| e.0 == d.frame) {
                match what {
                    Do::Rest => a.blow = None,
                    Do::Leave => d.away = true,
                    Do::Come => {
                        d.away = false;
                        let Some(from) = d.scene else { continue };
                        let at = add(from, placed(d.front, over(both(&act.scene, d.frame).0, from, d.floor)), 1.0);
                        a.moved = sub(at, a.now.at);
                        (a.velocity, a.ran) = ([0.0; 3], ([0.0; 3], 0));
                        commands.push(VsCommand { kind: VS_COMMAND_BLINK, actor: a.now.id, target: a.target, at, way: d.front, ..Default::default() });
                    }
                    Do::Cue(i) => commands.push(VsCommand { kind: VS_COMMAND_CUE, actor: a.now.id, value: *i as u32, at: a.at(), way: d.front, ..Default::default() }),
                    Do::Hit { blow } => {
                        let (Some(t), b) = (prey, &set.blows[*blow]) else { continue };
                        a.combo += 1;
                        if !d.landed {
                            a.give(set, b.gain, 0.0);
                        }
                        d.landed = true;
                        // Sent off by the last blow of the last scene alone: before it, whatever the blow, it stays in the
                        // hands of the sequence.
                        let more = act.events.iter().any(|e| e.0 > d.frame && matches!(e.1, Do::Hit { .. })) || act.links.iter().any(|l| l.on == On::End && !set.actions[l.to].scene.is_empty());
                        let react = if more && d.scene.is_some() { VS_REACT_STAGGER } else { b.react };
                        if react != VS_REACT_STAGGER && d.scene.is_some() {
                            (d.let_go, a.carry) = (true, None);
                            holds.retain(|h| h.1.who != a.now.id);
                        }
                        commands.push(VsCommand { kind: VS_COMMAND_HIT, actor: a.now.id, value: 0, extra: react, target: t.id, amount: b.damage * a.boost.0[1] * if a.powered() { b.powered } else { 1.0 }, push: b.push, at: add(t.at, d.front, -t.radius), way: aside(d.front, [b.yaw, 0.0]), flags: leaving(b), ..Default::default() });
                    }
                    Do::Blink { gap } => {
                        d.away = false;
                        // The one it was for is gone: back where it was, and said so (no target).
                        let Some(t) = prey else {
                            commands.push(VsCommand { kind: VS_COMMAND_BLINK, actor: a.now.id, at: a.at(), way: d.front, ..Default::default() });
                            continue;
                        };
                        let from = unit(flat(sub(t.at, a.at()))).unwrap_or(d.front);
                        // Behind its back; past it when it does not say which way it looks.
                        let back = unit(flat(t.facing)).unwrap_or(from);
                        let at = add(t.at, back, -(gap + t.radius));
                        a.moved = sub(at, a.now.at);
                        a.facing = back;
                        commands.push(VsCommand { kind: VS_COMMAND_BLINK, actor: a.now.id, target: t.id, at, way: back, ..Default::default() });
                    }
                    Do::Strike { blows, part, powered } => {
                        let whole = a.charge >= act.levels.last().copied().unwrap_or(f32::MAX) && a.tank.is_some_and(|t| t.powered > 0);
                        a.blow = Some(powered.filter(|_| whole).unwrap_or_else(|| level(blows, &act.levels, a.charge, *part)));
                        a.struck.clear();
                    }
                    Do::Boost { blows, shots, steps } => a.boost = ([*blows, *shots], *steps),
                    Do::Sense { to, steps, again } => a.sense = Some(Sensing { to: to.clone(), left: (*steps).max(1), again: *again, turn: 0 }),
                    Do::Gain { energy, stocks, power, weakens } => {
                        a.give(set, *energy, *stocks);
                        if let (true, Some(e), Some(t)) = (*power, &set.energy, &mut a.tank)
                            && e.power_lasts > 0
                        {
                            (t.power, t.powered, t.weak) = (1.0, e.power_lasts, u8::from(*weakens));
                            commands.push(VsCommand { kind: VS_COMMAND_POWER, actor: a.now.id, amount: 1.0, ..Default::default() });
                        }
                    }
                    Do::Form(name) => commands.push(VsCommand { kind: VS_COMMAND_FORM, actor: a.now.id, value: *name as u32, at: a.at(), way: d.front, ..Default::default() }),
                    Do::Call { helper, right, ahead, instead } => {
                        let (of, front) = (&set.helpers[*helper], unit(a.facing).unwrap_or(d.front));
                        let id = a.now.id;
                        let its = |h: &Called| h.actor == id && h.part != Part::Goes;
                        // What it takes the place of: it begins where that one is.
                        let was = helpers.iter_mut().find(|h| its(h) && Some(h.what) == *instead).map(|h| {
                            h.goes(false);
                            (h.at, h.facing)
                        });
                        if a.now.shows == 0 {
                            continue;
                        }
                        // One too many of its kind, or for the host to show: the one there the longest goes.
                        while helpers.iter().filter(|h| its(h) && h.what == *helper).count() >= of.most
                            && let Some(h) = helpers.iter_mut().find(|h| its(h) && h.what == *helper)
                        {
                            h.goes(false);
                        }
                        while helpers.iter().filter(|h| its(h)).count() >= a.now.shows as usize
                            && let Some(h) = helpers.iter_mut().find(|h| its(h))
                        {
                            h.goes(false);
                        }
                        *next_helper = next_helper.wrapping_add(1).max(1);
                        let away = of.follows.unwrap_or([*right, *ahead, 0.0]);
                        let (at, front) = was.unwrap_or((add(a.at(), placed(front, away), 1.0), front));
                        let part = if of.comes.1 > 0 { Part::Comes } else if of.follows.is_some() { Part::Does } else { Part::Runs };
                        let target = if of.follows.is_some() { 0 } else { prey.map_or(a.locked, |t| t.id) };
                        helpers.push(Called { id: *next_helper, actor: id, set: a.now.set, what: *helper, target, at, facing: front, part, frame: 0, age: 0, rounds: 0, life: of.life, struck: false });
                        commands.push(VsCommand { kind: VS_COMMAND_CALL, actor: id, value: *next_helper, extra: *helper as u32, at, way: front, ..Default::default() });
                    }
                    Do::Order { helper, order } => {
                        for h in helpers.iter_mut().filter(|h| h.actor == a.now.id && h.what == *helper && h.part != Part::Goes) {
                            (h.part, h.frame) = (Part::Told(*order), 0);
                        }
                    }
                    Do::Swap { helper } => {
                        let here = a.at();
                        let there = match helper {
                            Some(k) => helpers.iter_mut().find(|h| h.actor == a.now.id && h.what == *k && h.part != Part::Goes).map(|h| (std::mem::replace(&mut h.at, here), std::mem::replace(&mut h.facing, unit(a.facing).unwrap_or(d.front)), 0)),
                            // Not one in the hands of a scene, out, or whom nothing moves. Each looks at the other.
                            None => prey.filter(|t| t.flags & VS_TARGET_HELPER == 0 && !taken.contains(&t.id)).map(|t| (t.at, unit(flat(sub(here, t.at))).unwrap_or(d.front), t.id)),
                        };
                        // Nobody: where it was, and said so, as after a blink for nobody.
                        let (at, way, whom) = there.unwrap_or((here, d.front, 0));
                        a.moved = sub(at, a.now.at);
                        (a.velocity, a.ran, a.facing) = ([0.0; 3], ([0.0; 3], 0), way);
                        let target = there.map_or(0, |t| if t.2 == 0 { VS_HELPER_BODY } else { t.2 });
                        commands.push(VsCommand { kind: VS_COMMAND_BLINK, actor: a.now.id, target, at, way, ..Default::default() });
                        if whom != 0 {
                            swaps.push((a.now.id, whom, here, way.map(|c| -c)));
                        }
                    }
                    Do::Stop { steps } => {
                        // Nobody stops a time that another has: it would not be moving.
                        *stop = Some(Stop { owner: a.now.id, left: *steps });
                        commands.push(VsCommand { kind: VS_COMMAND_STOP, actor: a.now.id, amount: 1.0, push: *steps as f32 * STEP_S, at: a.at(), way: d.front, ..Default::default() });
                    }
                    Do::Burst { blow, radius } => {
                        let b = &set.blows[*blow];
                        let mut done = Vec::new();
                        for t in targets.iter().filter(|t| t.flags & VS_TARGET_BODY != 0) {
                            let to = sub(t.at, a.at());
                            if len(apart(to, t)) > radius + t.radius || done.contains(&t.id) {
                                continue;
                            }
                            done.push(t.id);
                            let way = unit(flat(to)).unwrap_or(d.front);
                            d.landed = true;
                            commands.push(VsCommand { kind: VS_COMMAND_HIT, actor: a.now.id, value: 0, extra: b.react, target: t.id, amount: b.damage * a.boost.0[1] * if a.powered() { b.powered } else { 1.0 }, push: b.push, at: add(t.at, way, -t.radius), way, flags: leaving(b), ..Default::default() });
                        }
                    }
                    Do::Fire { hand, shots, off, rise } => {
                        let [r, l] = a.now.hands;
                        let at = match hand {
                            0 => r,
                            1 => l,
                            _ => add(r, sub(l, r), 0.5),
                        };
                        let at = [at[0], at[1], at[2] + rise];
                        // From over his head: down to the ground he looks at, as far as it goes when he looks at none.
                        let down = |w: V3| unit([w[0] * THROWN, w[1] * THROWN, (w[2] * THROWN).min(0.0) - rise]);
                        // (Facing whom he holds too: the ultimates' finishers, SASUKE's arrow let go over the head of whom he held and
                        // his meteor flying level 30 m up, films s57 of 19/12.)
                        let Some(way) = prey.filter(|_| matches!(act.face, Face::Foe | Face::Target)).and_then(|t| unit(sub(t.at, at))).or_else(|| a.aim(targets, at)).or_else(|| unit(a.now.facing)).map(|w| if *rise > 0.0 && prey.is_none() && a.foe(targets).is_none() { down(w).unwrap_or(w) } else { w }).map(|w| aside(w, *off)) else { continue };
                        // The strongest of its charge that it can pay.
                        let last = if act.levels.is_empty() { 0 } else { shots.len() - 1 };
                        let Some(shot) = (0..=last)
                            .rev()
                            .filter(|i| *i == 0 || a.charge >= act.levels.get(i - 1).copied().unwrap_or(f32::MAX))
                            .map(|i| shots[i])
                            .find(|s| a.can_pay(set, set.shots[*s].cost, 0.0, false))
                        else {
                            continue;
                        };
                        a.pay(set, set.shots[shot].cost, 0.0);
                        // The one it is drawn to: the nearest to its way.
                        let target = targets
                            .iter()
                            .filter(|t| t.flags & VS_TARGET_BODY != 0)
                            .filter_map(|t| {
                                let to = sub(t.at, at);
                                let cos = dot(unit(to)?, way);
                                (cos > HOMING_CONE && len(to) < HOMING_FAR).then_some((cos, t.id))
                            })
                            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
                            .map_or(0, |x| x.1);
                        *next_projectile = next_projectile.wrapping_add(1).max(1);
                        if projectiles.len() >= MOST_PROJECTILES {
                            let p = projectiles.remove(0);
                            commands.push(VsCommand { kind: VS_COMMAND_SPENT, actor: p.actor, value: p.id, at: p.at, way: p.way, ..Default::default() });
                        }
                        projectiles.push(Projectile { id: *next_projectile, actor: a.now.id, set: a.now.set, shot, before: at, at, way, target, steps: 0 });
                        commands.push(VsCommand { kind: VS_COMMAND_FIRE, actor: a.now.id, value: *next_projectile, extra: shot as u32, target, amount: *hand as f32, at, way, ..Default::default() });
                    }
                }
            }
            if let Some(i) = a.blow {
                let b = &set.blows[i];
                let front = unit(a.facing).or_else(|| unit(flat(a.now.facing))).unwrap_or([0.0, 1.0, 0.0]);
                let from = if b.other && a.now.other_radius > 0.0 { a.now.other } else { a.at() };
                for t in targets.iter().filter(|t| t.flags & VS_TARGET_BODY != 0) {
                    // How far from what strikes; which way from the one whose blow it is: a Stand may stand past the other.
                    let (to, way) = (sub(t.at, from), unit(flat(sub(t.at, a.at()))).unwrap_or(front));
                    if a.struck.contains(&t.id) || len(flat(to)) > b.reach + t.radius || over_it(to[2], t) > b.tall || dot(way, front) < 0.3 {
                        continue;
                    }
                    a.struck.push(t.id);
                    if !d.landed {
                        a.combo += 1;
                        a.give(set, b.gain, 0.0);
                    }
                    d.landed = true;
                    d.stop = b.stop;
                    let r = &set.rules;
                    let worn = (1.0 - r.combo_step * (a.combo + 1).saturating_sub(r.combo_from) as f32).max(r.combo_floor);
                    let behind = if dot(t.facing, front) > 0.5 { r.behind } else { 1.0 };
                    let damage = b.damage * if a.combo >= r.combo_from { worn } else { 1.0 } * behind * a.boost.0[0];
                    commands.push(VsCommand { kind: VS_COMMAND_HIT, actor: a.now.id, value: 0, extra: b.react, target: t.id, amount: damage, push: b.push, at: add(t.at, front, -t.radius), way: aside(front, [b.yaw, 0.0]), flags: leaving(b), ..Default::default() });
                }
            }
            let ended = d.frame >= act.frames;
            a.doing = Some(d);
            // Down with its life over: it stays there.
            if act.down && a.out {
                if ended {
                    a.doing = Some(Doing { frame: if act.looped { 0 } else { act.frames - 1 }, ..d });
                }
                (a.hurt, a.risen) = (None, false);
                continue;
            }
            let met = a.met;
            if met != 0 && act.links.iter().any(|l| l.on == On::Met) {
                a.target = met;
            }
            if let Some(l) = a.choose(set, targets, &act.links, d.age, ended, d.landed, commands) {
                // What goes on by itself takes nothing asked meanwhile.
                if l.button != 0 {
                    a.buttons[button(l.button)].used();
                }
                if l.on == On::Blocked {
                    commands.push(VsCommand { kind: VS_COMMAND_REFUSED, actor: a.now.id, extra: VS_WHY_BLOCKED, ..Default::default() });
                }
                if l.on == On::Turn {
                    // It brakes the way it went.
                    a.facing = before;
                    a.now.facing = unit(flat(before)).unwrap_or(a.now.facing);
                }
                // What it keeps of its pace: off the ground it comes up again, off a wall back.
                if matches!(l.on, On::Ground | On::Wall) {
                    let k = a.knock.map(|c| c * l.keep);
                    a.knock = if l.on == On::Ground { [k[0], k[1], k[2].abs()] } else { [-k[0], -k[1], k[2]] };
                }
                a.begin(set, l.to, targets, commands);
                a.met = 0;
            } else if ended && act.looped {
                a.doing = Some(Doing { frame: 0, ..d });
            } else if ended || act.leaves.is_some_and(|n| d.age >= n) && a.now.stick[0].hypot(a.now.stick[1]) >= PUSHED {
                a.free();
                commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: a.now.id, ..Default::default() });
            }
            (a.hurt, a.risen) = (None, false);
        }
        // Those it has changed places with: there at once, what they did is broken off.
        for (id, whom, at, way) in swaps {
            if let Some(t) = targets.iter_mut().find(|t| t.id == whom) {
                (t.at, t.facing) = (at, way);
            }
            if let Some(a) = actors.iter_mut().find(|a| a.now.body != 0 && a.now.body == whom) {
                let (target, busy) = (a.target, a.doing.is_some());
                a.free();
                (a.target, a.moved, a.ran, a.knock, a.now.facing) = (target, sub(at, a.now.at), ([0.0; 3], 0), [0.0; 3], way);
                if busy {
                    commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: a.now.id, ..Default::default() });
                }
            }
            commands.push(VsCommand { kind: VS_COMMAND_PUT, actor: id, target: whom, at, way, ..Default::default() });
        }
        // Whom the scenes hold now, and whom they hold no more; who gets out, of whose hands.
        let mut broken: Vec<(u32, u64)> = Vec::new();
        for a in actors.iter_mut() {
            let was = a.by;
            a.by = holds.iter().find(|h| a.now.body != 0 && h.0 == a.now.body && h.1.who != a.now.id && a.now.flags & VS_ACTOR_FEARLESS == 0).map(|h| h.1);
            a.loose |= was.is_some() && a.by.is_none();
            let Some(h) = a.by else { continue };
            if was.is_none() {
                let target = a.target;
                a.free();
                (a.target, a.knock) = (target, [0.0; 3]);
                a.buttons.iter_mut().for_each(Button::used);
            }
            if let Some(clip) = h.clip.filter(|_| was.is_none_or(|w| (w.who, w.clip) != (h.who, h.clip) || h.frame < w.frame)) {
                commands.push(VsCommand { kind: VS_COMMAND_PLAY, actor: a.now.id, value: clip as u32, amount: 0.05, set: h.set, ..Default::default() });
            }
            if h.frame <= h.breaks && !a.out && was.is_some() && a.buttons[button(VS_BUTTON_STRIKE)].press.is_some() {
                broken.push((a.now.id, a.now.body));
                broken.push((h.who, 0));
            }
        }
        for (id, body) in broken {
            let Some(a) = actors.iter_mut().find(|a| a.now.id == id) else { continue };
            let Some(set) = sets.get(&a.now.set) else { continue };
            let own = a.doing.filter(|_| body == 0).map(|d| &set.actions[d.action].links);
            let to = own.unwrap_or(&set.start).iter().find(|l| l.on == On::Broken).map(|l| l.to);
            (a.by, a.loose, a.carry) = (None, false, None);
            a.free();
            a.buttons.iter_mut().for_each(Button::used);
            match to {
                Some(to) => a.begin(set, to, &others(targets, &a.now), commands),
                None => commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: a.now.id, ..Default::default() }),
            }
        }
    }

    /// The helpers, one step.
    fn help(&mut self) {
        let Sim { helpers, actors, sets, targets, commands, stop, helped, .. } = self;
        helpers.retain_mut(|h| {
            let (Some(owner), Some(set)) = (actors.iter().find(|a| a.now.id == h.actor), sets.get(&h.set)) else { return false };
            if owner.now.flags & VS_ACTOR_PAUSED != 0 || stop.is_some_and(|s| s.owner != h.actor) {
                return true;
            }
            let of: &Helper = &set.helpers[h.what];
            h.frame += 1;
            h.age += 1;
            // The one it is for as it is now, the place it was put at by a scene included.
            let target = targets.iter().find(|t| t.id == h.target && h.target != 0).copied();
            // Who called it is out, the one it was for is gone, its time is over.
            if h.part != Part::Goes && (owner.out || h.target != 0 && target.is_none() || h.age > of.lasts) {
                h.goes(false);
            }
            if let Some(away) = of.follows {
                let front = unit(flat(owner.facing)).or_else(|| unit(flat(owner.now.facing))).unwrap_or(h.facing);
                (h.at, h.facing) = (add(owner.at(), placed(front, away), 1.0), front);
            }
            let to = target.map(|t| sub(t.at, h.at));
            if h.part != Part::Goes
                && of.follows.is_none()
                && let Some(w) = to.and_then(|t| unit(flat(t)))
            {
                h.facing = w;
            }
            match h.part {
                Part::Comes if h.frame >= of.comes.1 => (h.part, h.frame) = (if of.follows.is_some() { Part::Does } else { Part::Runs }, 0),
                Part::Runs => {
                    let room = to.map_or(0.0, |t| len(flat(t)) - of.arm - target.map_or(0.0, |t| t.radius));
                    let pace = of.pace * STEP_S;
                    if pace > 0.0 && room > 0.0 {
                        let step = pace.min(room);
                        h.at = add(h.at, h.facing, step);
                        // It runs on the ground of the one it goes to, as fast as it runs.
                        let up = to.map_or(0.0, |t| t[2]).clamp(-pace, pace);
                        h.at[2] += up;
                    }
                    if pace <= 0.0 || room <= pace {
                        (h.part, h.frame) = (Part::Does, 0);
                    }
                }
                Part::Does | Part::Told(_) => {
                    let (blows, frames) = match h.part {
                        Part::Told(i) => (&of.orders[i].blows, of.orders[i].frames),
                        _ => (&of.blows, of.does.1),
                    };
                    for (_, b) in blows.iter().filter(|b| b.0 == h.frame) {
                        let b = &set.blows[*b];
                        for t in targets.iter().filter(|t| t.flags & (VS_TARGET_BODY | VS_TARGET_OTHER) == VS_TARGET_BODY && !its_own(t.id, owner.now.body, h.actor)) {
                            let to = sub(t.at, h.at);
                            let way = unit(flat(to)).unwrap_or(h.facing);
                            let far = if of.around > 0.0 { of.around } else { b.reach };
                            if len(flat(to)) > far + t.radius || over_it(to[2], t) > far.max(b.tall) || of.around <= 0.0 && dot(way, h.facing) < 0.3 {
                                continue;
                            }
                            helped.push((commands.len(), h.at));
                            commands.push(VsCommand { kind: VS_COMMAND_HIT, actor: h.actor, extra: b.react, target: t.id, amount: b.damage * owner.boost.0[0] * if owner.powered() { b.powered } else { 1.0 }, push: b.push, at: add(t.at, way, -t.radius), way: aside(way, [b.yaw, 0.0]), flags: leaving(b), ..Default::default() });
                        }
                    }
                    if h.frame >= frames && of.follows.is_some() {
                        (h.part, h.frame) = (Part::Does, 0);
                    } else if h.frame >= frames {
                        h.rounds += 1;
                        if h.rounds >= of.rounds {
                            h.goes(false);
                        } else {
                            // It goes after the one its blow pushed away.
                            (h.part, h.frame) = (Part::Runs, 0);
                        }
                    }
                }
                _ => {}
            }
            let there = h.part != Part::Goes || h.frame < of.goes.1;
            if !there {
                commands.push(VsCommand { kind: VS_COMMAND_GONE, actor: h.actor, value: h.id, extra: u32::from(h.struck), at: h.at, way: h.facing, ..Default::default() });
            }
            there
        });
    }

    /// The bodies of the actors among the targets, where they are at this step.
    fn place(&mut self) {
        for a in self.actors.iter().filter(|a| a.now.body != 0) {
            if let Some(t) = self.targets.iter_mut().find(|t| t.id == a.now.body) {
                t.at = a.at();
                t.facing = unit(a.facing).unwrap_or(a.now.facing);
            }
        }
        for h in &self.helpers {
            if let Some(t) = self.targets.iter_mut().find(|t| t.id == h.body()) {
                (t.at, t.facing) = (h.at, h.facing);
                if h.part == Part::Goes {
                    t.flags = 0;
                }
            }
            // One that shelters its actor is under its actor's number, after its Stand's.
            let shelters = self.sets.get(&h.set).is_some_and(|s| s.helpers[h.what].shelters > 0.0);
            let body = self.actors.iter().find(|a| a.now.id == h.actor).map_or(0, |a| a.now.body);
            if shelters && body != 0 && let Some(t) = self.targets.iter_mut().rfind(|t| t.id == body && t.flags & VS_TARGET_OTHER != 0) {
                (t.at, t.facing) = (h.at, h.facing);
                if h.part == Part::Goes {
                    t.flags = 0;
                }
            }
        }
    }

    /// What the pilots press at this step, each from what all of them do now.
    fn think(&mut self) {
        let Sim { actors, sets, projectiles, targets, commands, stop, .. } = self;
        for i in 0..actors.len() {
            let Some(set) = sets.get(&actors[i].now.set) else { continue };
            if actors[i].now.pilot == VS_PILOT_HOST || still(*stop, &actors[i]) {
                continue;
            }
            let mut mind = actors[i].mind;
            let wish = mind.wish(&actors[i].sees(set, actors, sets, projectiles, targets));
            let a = &mut actors[i];
            a.mind = mind;
            let pressed = wish.held & !a.now.held;
            (a.now.held, a.now.pressed, a.now.stick) = (wish.held, pressed, wish.stick);
            if let Some(slot) = wish.ask {
                a.asked = Some((slot, 0));
            }
            if pressed & (VS_BUTTON_LOCK | VS_BUTTON_LOCK_LEFT | VS_BUTTON_LOCK_RIGHT) != 0 {
                a.lock_on(set, &others(targets, &a.now), pressed, commands);
            }
            // It fights the others that fight, not who passes by: the nearest of them, wherever it looks.
            let a = &actors[i];
            if pressed & VS_BUTTON_LOCK != 0 && set.lock.is_some() && !actors.iter().any(|o| o.now.body == a.locked && a.locked != 0) {
                let near = actors.iter().filter(|o| o.now.id != a.now.id && o.now.body != 0 && !o.out).min_by(|x, y| len(sub(x.at(), a.at())).total_cmp(&len(sub(y.at(), a.at())))).map(|o| o.now.body);
                if let Some(body) = near {
                    let a = &mut actors[i];
                    (a.locked, a.lost, a.target) = (body, 0, 0);
                    commands.push(VsCommand { kind: VS_COMMAND_LOCK, actor: a.now.id, target: body, ..Default::default() });
                }
            }
        }
    }

    /// The exchanges of blows, one step: those that go on, then those that begin.
    fn trade(&mut self) {
        let Sim { actors, sets, targets, commands, stop, tick, .. } = self;
        for i in 0..actors.len() {
            actors[i].traded = actors[i].traded.saturating_sub(1);
            let Some(t) = actors[i].trade else { continue };
            let Some(rule) = sets.get(&actors[i].now.set).and_then(|s| s.trade) else {
                actors[i].trade = None;
                continue;
            };
            // Both are still in it, or nobody is.
            let held = |a: &Actor| a.doing.is_some_and(|d| sets.get(&a.now.set).and_then(|s| s.trade).is_some_and(|r| r.plays.contains(&d.action) || d.action == r.win));
            let other = actors.iter().position(|a| a.now.id == t.with && a.now.body == t.body);
            let goes = held(&actors[i]) && other.is_some_and(|k| held(&actors[k]) && (t.lost || actors[k].trade.is_some_and(|o| o.with == actors[i].now.id)));
            if !goes || t.steps > 1_200 {
                actors[i].free();
                actors[i].buttons.iter_mut().for_each(Button::used);
                commands.push(VsCommand { kind: VS_COMMAND_TRADE, actor: actors[i].now.id, target: t.body, amount: t.share, extra: 3, ..Default::default() });
                commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: actors[i].now.id, ..Default::default() });
                continue;
            }
            let a = &mut actors[i];
            let t = a.trade.as_mut().expect("it is in one");
            t.steps += 1;
            if t.lost {
                continue;
            }
            let (was, stick) = (std::mem::replace(&mut t.stick, a.now.stick), a.now.stick);
            let turned = if was[0].hypot(was[1]) > 0.6 && stick[0].hypot(stick[1]) > 0.6 { (was[0] * stick[1] - was[1] * stick[0]).atan2(was[0] * stick[0] + was[1] * stick[1]).abs() } else { 0.0 };
            // Over the last half second or so: presses come one by one.
            t.pushes = match a.now.pilot {
                VS_PILOT_HOST => (t.pushes * (1.0 - 2.2 * STEP_S) + ((a.now.pressed & PUSHES).count_ones() as f32 + turned / std::f32::consts::FRAC_PI_2) * 2.2).min(MOST_PUSHES),
                VS_PILOT_STILL => 0.0,
                _ => t.vigour * (2.5 + 5.0 * a.now.level.clamp(0.0, 1.0)) * (1.0 + 0.3 * (t.steps as f32 * STEP_S * 2.3 + t.vigour * 100.0).sin()),
            };
            a.now.pressed &= !PUSHES;
            // Once for both, by the first of them.
            let Some(k) = other.filter(|k| *k < i) else { continue };
            let [first, second] = [k, i].map(|n| actors[n].trade.expect("both are in it"));
            let late = second.steps.saturating_sub(rule.lasts) as f32 * STEP_S;
            let more = (first.pushes - second.pushes) * rule.pace * (1.0 + 2.0 * late) + (first.share - 0.5) * 2.0 * late;
            // As good as each other to the end: the first blow struck decides, between two pilots the one in better shape.
            let pilots = [k, i].iter().all(|n| actors[*n].now.pilot != VS_PILOT_HOST);
            let end = if pilots && first.vigour < second.vigour { -0.2 } else { 0.2 };
            let share = first.share + (more + if late > 2.0 { end } else { 0.0 }) * STEP_S;
            let won = [share >= 0.95, share <= 0.05];
            for (n, (k, own)) in [(k, share), (i, 1.0 - share)].into_iter().enumerate() {
                let a = &mut actors[k];
                let t = a.trade.as_mut().expect("both are in it");
                (t.share, t.lost) = (own, won[1 - n]);
                commands.push(VsCommand { kind: VS_COMMAND_TRADE, actor: a.now.id, target: t.body, amount: own, extra: if won[n] { 1 } else { u32::from(t.lost) * 2 }, ..Default::default() });
                let body = t.body;
                if won[n] && let Some(set) = sets.get(&a.now.set) && let Some(r) = set.trade {
                    a.free();
                    a.buttons.iter_mut().for_each(Button::used);
                    a.target = body;
                    a.begin(set, r.win, &others(targets, &a.now), commands);
                }
            }
        }
        // Two blows on their way to each other: how near its moment the blow of each is (frames), about to land first.
        let blow = |a: &Actor| {
            let set = sets.get(&a.now.set)?;
            let d = a.doing.filter(|d| !d.landed && d.stop == 0 && a.trade.is_none() && a.traded == 0 && !a.out)?;
            let act = Some(&set.actions[d.action]).filter(|x| x.trades && set.trade.is_some())?;
            act.events.iter().filter(|e| matches!(e.1, Do::Strike { .. })).map(|e| e.0 as i64 - d.frame as i64).min_by_key(|n| n.abs())
        };
        for i in 0..actors.len() {
            for k in i + 1..actors.len() {
                let (Some(x), Some(y)) = (blow(&actors[i]), blow(&actors[k])) else { continue };
                let (a, b) = (&actors[i], &actors[k]);
                let Some(rule) = sets.get(&a.now.set).and_then(|s| s.trade) else { continue };
                if x.min(y) > 1 || x.max(y) > rule.within as i64 || x.min(y) < -(rule.within as i64) || (a.now.flags | b.now.flags) & VS_ACTOR_PAUSED != 0 || stop.is_some() {
                    continue;
                }
                let to = sub(b.at(), a.at());
                let Some(way) = unit(flat(to)) else { continue };
                let looks = |a: &Actor, way: V3| dot(unit(flat(a.facing)).unwrap_or(a.now.facing), way) > 0.5;
                if len(flat(to)) > rule.apart + 1.0 || to[2].abs() > 1.2 || !looks(a, way) || !looks(b, way.map(|c| -c)) || a.now.body == 0 || b.now.body == 0 {
                    continue;
                }
                // Between them, on the ground of the one who stands on it.
                let mut mid = add(a.at(), to, 0.5);
                if (a.now.flags | b.now.flags) & VS_ACTOR_GROUNDED != 0 {
                    mid[2] = a.at()[2].min(b.at()[2]);
                }
                let pair = [(i, (b.now.id, b.now.body), -0.5), (k, (a.now.id, a.now.body), 0.5)];
                for (n, (who, (with, body), side)) in pair.into_iter().enumerate() {
                    let a = &mut actors[who];
                    let Some((set, r)) = sets.get(&a.now.set).and_then(|s| Some((s, s.trade?))) else { continue };
                    a.free();
                    a.buttons.iter_mut().for_each(Button::used);
                    a.target = body;
                    let vigour = a.mind.vigour(*tick);
                    a.begin(set, r.plays[n], &others(targets, &a.now), commands);
                    (a.trade, a.traded) = (Some(Trading { with, body, share: 0.5, pushes: 0.0, vigour, stick: a.now.stick, at: add(mid, way, side * rule.apart), steps: 0, lost: false }), r.again);
                }
            }
        }
    }

    /// What the hits told since `from` do to the bodies that are actors': their life, what they play, where they go.
    fn answer(&mut self, from: usize) {
        let mut i = from;
        while i < self.commands.len() {
            let c = self.commands[i];
            i += 1;
            if c.kind != VS_COMMAND_HIT || c.flags & SAID != 0 {
                continue;
            }
            // What it leaves, of the moveset of who gave it.
            let mark = (c.flags >> MARKS & 0xFF).checked_sub(1).map(|m| m as usize);
            let firm = c.flags >> FIRM;
            let its_set = self.actors.iter().find(|a| a.now.id == c.actor).map_or(0, |a| a.now.set);
            self.commands[i - 1].flags = 0;
            if c.target & VS_HELPER_BODY != 0 {
                self.commands[i - 1].flags = VS_HIT_ACTOR;
                if let Some(h) = self.helpers.iter_mut().find(|h| h.body() == c.target && h.part != Part::Goes) {
                    h.life -= c.amount;
                    if h.life <= 0.0 {
                        h.goes(true);
                    }
                }
                continue;
            }
            if let Some(s) = self.stop {
                let whom = self.actors.iter().find(|a| a.now.body != 0 && a.now.body == c.target);
                if whom.map_or(c.actor == s.owner, |a| still(self.stop, a)) {
                    let flags = VS_HIT_KEPT | if whom.is_some() { VS_HIT_ACTOR } else { 0 };
                    if whom.is_some_and(|a| a.now.flags & VS_ACTOR_FEARLESS != 0) {
                        self.commands[i - 1].flags = flags & !VS_HIT_KEPT | VS_HIT_EVADED;
                        continue;
                    }
                    self.commands[i - 1].flags = flags;
                    match self.kept.iter_mut().find(|k| k.target == c.target) {
                        Some(k) => {
                            k.amount += c.amount;
                            k.flags = if mark.is_some() { c.flags } else { k.flags };
                            // The way of the heaviest; a hold is none.
                            if c.extra != VS_REACT_BIND && c.extra != VS_REACT_STAGGER && (k.extra == VS_REACT_STAGGER || c.push >= k.push) {
                                (k.extra, k.push, k.way, k.at) = (c.extra, c.push, c.way, c.at);
                            }
                        }
                        None => self.kept.push(VsCommand { value: 0, extra: if c.extra == VS_REACT_BIND { VS_REACT_STAGGER } else { c.extra }, ..c }),
                    }
                    continue;
                }
            }
            let Some(k) = self.actors.iter().position(|a| a.now.body != 0 && a.now.body == c.target && a.now.id != c.actor) else {
                // A body of the host's: what holds it is said with the blow.
                if let Some(of) = mark.and_then(|m| self.sets.get(&its_set)?.marks.get(m)).filter(|m| m.holds) {
                    (self.commands[i - 1].extra, self.commands[i - 1].push) = (VS_REACT_BIND, of.steps as f32 * STEP_S);
                }
                if c.extra != VS_REACT_NONE {
                    self.freed(c.target);
                }
                if let Some(m) = mark {
                    self.leaves(&c, its_set, m);
                }
                continue;
            };
            let Some(set) = self.sets.get(&self.actors[k].now.set) else { continue };
            let by = self.actors.iter().find(|a| a.now.id == c.actor).map(|a| (a.now.body, self.helped.iter().find(|h| h.0 == i - 1).map_or(a.at(), |h| h.1)));
            let around = others(&self.targets, &self.actors[k].now);
            // What shelters it takes its part; it stays where it is then, and goes on with what it does.
            let (id, sets) = (self.actors[k].now.id, &self.sets);
            let shelter = self.helpers.iter_mut().filter(|h| h.actor == id && h.part != Part::Goes).find_map(|h| Some((sets.get(&h.set).map(|s| &s.helpers[h.what]).filter(|b| b.shelters > 0.0)?, h)));
            let sheltered = shelter.filter(|_| c.extra != VS_REACT_NONE && self.actors[k].by.is_none());
            let given = sheltered.as_ref().map_or(c, |(of, _)| VsCommand { amount: c.amount * (1.0 - of.shelters), extra: VS_REACT_NONE, push: 0.0, ..c });
            let (amount, flags) = self.actors[k].takes(set, &given, by, &around, &mut self.commands);
            if let Some((of, h)) = sheltered {
                self.commands[i - 1].extra = VS_REACT_NONE;
                if flags & VS_HIT_EVADED == 0 && of.life > 0.0 {
                    h.life -= c.amount * of.shelters;
                    if h.life <= 0.0 {
                        h.goes(true);
                    }
                }
            }
            (self.commands[i - 1].amount, self.commands[i - 1].flags) = (amount, flags | VS_HIT_ACTOR);
            if let Some(a) = self.actors.iter_mut().find(|a| a.now.id == c.actor) {
                a.dealt += amount;
            }
            if flags & VS_HIT_EVADED != 0 || c.extra == VS_REACT_NONE {
                continue;
            }
            let guarded = flags & VS_HIT_GUARDED != 0;
            if !guarded {
                self.actors[k].firm = firm;
                self.freed(c.target);
            }
            if let Some(m) = mark.filter(|m| !guarded || self.sets.get(&its_set).and_then(|s| s.marks.get(*m)).is_some_and(|m| m.through)) {
                self.leaves(&c, its_set, m);
            }
        }
        // Let go by a scene without a blow that sends it off.
        for a in &mut self.actors {
            if !std::mem::take(&mut a.loose) || a.doing.is_some() || a.by.is_some() {
                continue;
            }
            let Some(set) = self.sets.get(&a.now.set) else { continue };
            let what = if a.out { On::Out } else { On::Loose };
            a.knock = [0.0; 3];
            match set.start.iter().find(|l| l.on == what) {
                Some(l) => a.begin(set, l.to, &others(&self.targets, &a.now), &mut self.commands),
                None => self.commands.push(VsCommand { kind: VS_COMMAND_OVER, actor: a.now.id, ..Default::default() }),
            }
        }
    }

    fn publish(&mut self) {
        let part = self.left as f32 / STEP_NS as f32;
        self.actors_out.clear();
        for a in &mut self.actors {
            if let Some((target, at, way)) = a.carry.take() {
                self.commands.push(VsCommand { kind: VS_COMMAND_CARRY, actor: a.now.id, target, at, way, extra: u32::from(std::mem::take(&mut a.cut)), ..Default::default() });
            }
        }
        for a in &self.actors {
            // (Time stopped holds his gesture to the hundredth: the clock's fraction of a step had it tremble, 15/12.)
            let still = a.doing.is_some_and(|d| d.stop > 0) || still(self.stop, a);
            let set = self.sets.get(&a.now.set);
            let (has, tank) = (set.and_then(|s| s.energy), a.tank.unwrap_or(EMPTY));
            self.actors_out.push(VsActorOut {
                energy: tank.energy,
                energy_most: has.map_or(0.0, |e| e.most),
                stocks: tank.stocks,
                stocks_most: has.map_or(0.0, |e| e.stocks_most),
                power: tank.power,
                powered: u32::from(tank.powered > 0),
                recharging: u32::from(set.is_some_and(|s| a.doing.is_some_and(|d| s.actions[d.action].recharge))),
                action: a.doing.map_or(0, |d| d.action as u32 + 1),
                locked: a.locked,
                power_s: tank.powered as f32 * STEP_S,
                combo: a.combo,
                boost: a.boost.0,
                boost_s: a.boost.1 as f32 * STEP_S,
                aloft: u32::from(a.by.is_some() || a.doing.zip(set).is_some_and(|(d, s)| d.scene.is_some() || s.actions[d.action].clings > 0.0 || s.actions[d.action].flung.is_some() || s.actions[d.action].air.is_some())),
                guard: set.and_then(|s| s.guard).map_or(0.0, |g| a.guard.unwrap_or(g.most)),
                guard_most: set.and_then(|s| s.guard).map_or(0.0, |g| g.most),
                spares: tank.spares,
                spares_most: has.map_or(0.0, |e| e.spares_most),
                life: a.life,
                life_most: a.now.life,
                out: u32::from(a.out),
                thrown: if a.by.is_some() { 2 } else { a.doing.zip(set).map_or(0, |(d, s)| if s.actions[d.action].down { 3 } else if s.actions[d.action].flung.is_some() { 1 } else { 0 }) },
                dealt: a.dealt,
                pressed: a.now.held,
                bound: u32::from(a.bound > 0),
                bound_s: a.bound as f32 * STEP_S,
                walled: u32::from(a.now.wall != [0.0; 3] && a.doing.zip(set).is_some_and(|(d, s)| s.actions[d.action].clings > 0.0)),
                stopped: self.stop.map_or(0, |s| if s.owner == a.now.id { 1 } else { 2 }),
                stop_s: self.stop.map_or(0.0, |s| s.left as f32 * STEP_S),
                away: u32::from(a.doing.is_some_and(|d| d.away)),
                sense_s: a.sense.as_ref().map_or(0.0, |s| s.left as f32 * STEP_S),
                id: a.now.id,
                busy: u32::from(a.doing.is_some() || a.by.is_some()),
                clip_s: match (a.by, a.doing) {
                    (Some(h), _) => (h.frame as f32 + part) * STEP_S,
                    (_, Some(d)) => (d.frame as f32 + if still { 0.0 } else { part }) * STEP_S,
                    _ => 0.0,
                },
                charge: a.charge,
                // Over several steps of the clock, their mean: the host goes that fast for the whole time.
                velocity: if a.ran.1 > 0 { a.ran.0.map(|c| c / a.ran.1 as f32) } else { a.velocity },
                facing: a.facing,
                target: a.target,
            });
        }
        self.helpers_out.clear();
        for h in &self.helpers {
            let Some(of) = self.sets.get(&h.set).map(|s| &s.helpers[h.what]) else { continue };
            let clip = match h.part {
                Part::Comes => of.comes.0,
                Part::Runs => of.runs,
                Part::Does => of.does.0,
                Part::Told(i) => of.orders[i].clip,
                Part::Goes => of.goes.0,
            };
            self.helpers_out.push(VsHelper { id: h.id, actor: h.actor, set: h.set, what: h.what as u32, clip: clip as u32, clip_s: (h.frame as f32 + if self.stop.is_some_and(|s| s.owner != h.actor) { 0.0 } else { part }) * STEP_S, at: h.at, facing: h.facing, leaves: u32::from(h.part == Part::Goes) });
        }
        self.projectiles_out.clear();
        for p in &self.projectiles {
            // Between the last two steps: a host faster or slower than the clock sees it move evenly.
            let at = std::array::from_fn(|k| p.before[k] + (p.at[k] - p.before[k]) * part);
            let radius = self.sets.get(&p.set).and_then(|s| s.shots.get(p.shot)).map_or(0.0, |s| s.radius);
            self.projectiles_out.push(VsProjectile { id: p.id, actor: p.actor, at, way: p.way, radius, age: p.steps as f32 * STEP_S });
        }
    }

    /// FNV-1a over everything the next steps depend on.
    pub fn hash(&self) -> u64 {
        let mut h = 0xCBF2_9CE4_8422_2325u64;
        let mut eat = |v: u32| {
            for b in v.to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
            }
        };
        [self.tick as u32, self.left as u32, self.next_projectile].into_iter().for_each(&mut eat);
        for a in &self.actors {
            let d = a.doing.map_or([u32::MAX; 6], |d| [d.action as u32, d.frame, d.age, d.waited, d.stop, u32::from(d.landed)]);
            [a.now.id, a.now.set, a.row, a.combo, a.charge.to_bits(), a.target as u32, (a.target >> 32) as u32, a.blow.map_or(0, |b| b as u32 + 1)].into_iter().chain(d).for_each(&mut eat);
            let t = a.tank.map_or([u32::MAX; 4], |t| [t.energy.to_bits(), t.stocks.to_bits(), t.power.to_bits(), t.powered]);
            let asked = a.asked.map_or([0; 2], |(slot, age)| [slot + 1, age]);
            t.into_iter().chain([a.refused, a.locked as u32, (a.locked >> 32) as u32, a.lost]).chain(asked).chain([a.boost.0[0].to_bits(), a.boost.0[1].to_bits(), a.boost.1]).chain(a.sense.as_ref().map_or([0; 2], |s| [s.to[s.turn % s.to.len()] as u32 + 1, s.left])).for_each(&mut eat);
            [a.held.map_or(0, |h| h.1 + 1)].into_iter().for_each(&mut eat);
            [a.life.to_bits(), u32::from(a.out), a.knock[0].to_bits(), a.knock[1].to_bits(), a.knock[2].to_bits(), a.by.map_or(0, |h| h.who + 1), a.dealt.to_bits()].into_iter().chain(a.mind.told()).chain(a.trade.map_or([0; 4], |t| [t.with, t.share.to_bits(), t.pushes.to_bits(), t.steps * 2 + u32::from(t.lost)])).chain([a.traded]).for_each(&mut eat);
            for b in &a.buttons {
                [b.down, b.press, b.tap, b.hold.then_some(1)].into_iter().for_each(|v| eat(v.map_or(0, |v| v + 1)));
            }
        }
        if let Some(s) = self.stop {
            [s.owner, s.left].into_iter().chain(self.kept.iter().flat_map(|k| [k.target as u32, k.amount.to_bits(), k.push.to_bits(), k.extra])).for_each(&mut eat);
        }
        for a in self.actors.iter().filter(|a| a.guard.is_some() || a.tank.is_some_and(|t| t.spares > 0.0)) {
            [a.guard.map_or(0, f32::to_bits), a.unguarded, a.tank.map_or(0, |t| t.spares.to_bits())].into_iter().for_each(&mut eat);
        }
        for h in &self.helpers {
            [h.id, h.actor, h.what as u32, h.part.number(), h.frame, h.age, h.rounds, h.life.to_bits()].into_iter().chain(h.at.map(f32::to_bits)).for_each(&mut eat);
        }
        for m in &self.marks {
            [m.actor, m.set, m.what as u32, m.target as u32, m.left, m.age, m.lost].into_iter().for_each(&mut eat);
        }
        for p in &self.projectiles {
            [p.id, p.actor, p.set, p.shot as u32, p.target as u32, p.steps].into_iter().for_each(&mut eat);
            p.before.iter().chain(&p.at).chain(&p.way).for_each(|v| eat(v.to_bits()));
        }
        h
    }
}
