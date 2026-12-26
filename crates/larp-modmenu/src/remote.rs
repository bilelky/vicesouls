//! LOCAL (VICE SOULS, 12/12/2026): the door to a combat runtime living elsewhere (ViceSoulsRuntime.dll, loaded by the
//! plugin). The game adapter asks here; without a runtime, or once it failed, the answer is `None` and the adapter
//! does the technique itself, as it always did. Nothing here knows how the runtime is reached.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

type V3 = [f32; 3];

/// A body that fights and what it asks, at a pass: the player's, or one the runtime pilots.
#[derive(Clone, Copy, Debug, Default)]
pub struct Body {
    /// His moveset ([`load`]).
    pub set: u32,
    /// What he does is taken from him.
    pub broken: bool,
    /// On foot: he runs level. Nothing costs him anything (the player's choice).
    pub grounded: bool,
    pub tireless: bool,
    /// Hurt since the last pass: his recharge is broken off.
    pub struck: bool,
    /// That was a heavy blow; he was thrown down and is up again.
    pub hard: bool,
    pub risen: bool,
    /// The buttons down, and gone down since the last pass ([`STRIKE`], [`KI`], [`VOLLEY`]).
    pub held: u32,
    pub pressed: u32,
    pub at: V3,
    pub facing: V3,
    pub aim: V3,
    /// His hands as drawn: right, left.
    pub hands: [V3; 2],
    /// Right, ahead.
    pub stick: [f32; 2],
    /// The technique asked since the last pass, by its slot.
    pub ask: Option<u32>,
    /// Its number (0: the player's, 1), and its body's among the targets: the others' blows on it are the runtime's to
    /// answer (0: the adapter's).
    pub id: u32,
    pub body: u64,
    /// Its life when whole, in the moveset's points (0: the adapter's own matter); the height it stands at there.
    pub life: f32,
    pub floor: f32,
    pub pilot: Pilot,
    /// How good that one is (0 to 1).
    pub level: f32,
    /// Made whole again; its life never goes down; nothing done to it counts.
    pub whole: bool,
    pub endless: bool,
    pub fearless: bool,
    /// What it does and its shots stay as they are (two beams that push each other).
    pub paused: bool,
    /// What the adapter's own techniques did to it since the last pass.
    pub wound: Option<Wound>,
    /// How many of the bodies it calls can be shown: it never has more, nobody strikes unseen.
    pub shows: u32,
    /// The way out of the wall right before it (zero: none).
    pub wall: V3,
    /// Its Stand out, where it is and how wide: what strikes it strikes this one, whose blows may leave from it.
    pub other: Option<(V3, f32)>,
}

/// Who presses a body's buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pilot {
    /// The adapter: the player.
    #[default]
    Player,
    /// Nobody; one that only guards; one that only strikes; one that fights.
    Still,
    Guard,
    Attack,
    Fight,
}

/// A blow of the adapter's own: its points, by whom (a body's number), how it sends off, at how many metres a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wound {
    pub points: f32,
    pub by: u32,
    pub react: React,
    pub push: f32,
    pub way: V3,
}

pub const STRIKE: u32 = 1;
pub const KI: u32 = 2;
pub const VOLLEY: u32 = 4;
pub const CHARGE: u32 = 8;
pub const DODGE: u32 = 16;
/// Pressed: lock on (or let go), the next one to the left, to the right.
pub const LOCK: u32 = 32;
pub const LOCK_LEFT: u32 = 64;
pub const LOCK_RIGHT: u32 = 128;
/// Held: his guard. (The runtime's button 512 is the poses': nothing of his asks for it any more, 12/12.)
pub const GUARD: u32 = 256;
/// His fast flight, asked once: held as long as it lasts (`crate::controls::fast`).
pub const FLY: u32 = 1024;

/// Why something is not done: several at once.
pub mod why {
    pub const ENERGY: u32 = 1;
    pub const STOCKS: u32 = 2;
    pub const POWER: u32 = 4;
    pub const TARGET: u32 = 8;
    pub const FAR: u32 = 16;
    pub const BUSY: u32 = 32;
    pub const MISSING: u32 = 64;
    pub const BLOCKED: u32 = 128;
    pub const SPARES: u32 = 256;
    pub const LIFE: u32 = 512;

    /// The one thing to say of `why`: what nothing can change first, what passes by itself last.
    pub fn said(why: u32) -> &'static str {
        const ALL: [(u32, &str); 10] = [
            (MISSING, "NOT MADE YET"),
            (POWER, "MAXIMUM POWER NEEDED"),
            (STOCKS, "NOT ENOUGH STOCKS"),
            (ENERGY, "NOT ENOUGH KI"),
            (SPARES, "NO STOCK LEFT"),
            (LIFE, "TOO MUCH LIFE LEFT"),
            (TARGET, "NO TARGET"),
            (FAR, "TARGET TOO FAR"),
            (BLOCKED, "OBSTACLE"),
            (BUSY, "MOVE IN PROGRESS"),
        ];
        ALL.iter().find(|a| why & a.0 != 0).map_or("", |a| a.1)
    }
}

/// A technique of his form as it stands now: what the panel shows and what asking for it does are this same thing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Technique {
    pub slot: u32,
    pub name: String,
    /// `special`, `ultimate`, `support`.
    pub kind: String,
    pub energy: f32,
    pub stocks: f32,
    /// Only in the powered-up mode; only with somebody to do it to.
    pub powered: bool,
    pub target: bool,
    pub running: bool,
    /// 0: it can be done now; else [`why`].
    pub why: u32,
}

/// Someone (or a vehicle) that can be hit; `id` the adapter's own, never 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Target {
    pub id: u64,
    pub thing: bool,
    pub radius: f32,
    pub at: V3,
    pub facing: V3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum React {
    Stagger,
    Launch,
    Lift,
    Slam,
    /// Held where he is for `push` seconds, or until the next blow.
    Bind,
    /// It goes on with what it does: its life alone is taken (what burns it).
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// `set`: the moveset whose clip it is (another's, for one a scene of another holds).
    Play { clip: String, fade: f32, looped: bool, set: u32 },
    /// A ball left from `at` its way; `hand` 0 right, 1 left, 2 both.
    Fired { ball: u32, shot: String, hand: u32, at: V3, way: V3 },
    /// A ball ended without touching anyone.
    Spent { ball: u32, at: V3 },
    /// Someone hit, by a ball or a blow (`None`); `push` metres a second. `kept`: time stands still for them, the blow is
    /// shown and takes nothing yet (one for all of them comes when time goes on).
    Hit { ball: Option<u32>, target: u64, damage: f32, push: f32, react: React, at: V3, way: V3, taken: Option<Taken>, kept: bool },
    /// Time stands still for all but this one, for so long; 0: it goes on.
    Stop { seconds: f32 },
    /// A helper came, or is gone (`struck`: by a blow).
    Called { what: String, at: V3 },
    Gone { at: V3, struck: bool },
    /// It has changed places with `target`, who is at `at` now, looking `way`.
    Put { target: u64, at: V3, way: V3 },
    /// What a blow of its leaves on `target`, for so many seconds (0: it is over); `holds`: it does nothing meanwhile.
    Mark { what: String, target: u64, seconds: f32, holds: bool },
    /// He becomes another form, by its name in the files.
    Form(String),
    /// The body is his again.
    Over,
    /// What a button, or the technique of a slot, asks is not done ([`why`]).
    Refused { button: u32, slot: Option<u32>, why: u32, needs: f32 },
    /// The technique of a slot is the adapter's to do (`host`: its own name for it), at `target` (0: nobody).
    Technique { slot: u32, host: String, target: u64 },
    /// What hurt him since the last pass did not: he evaded it.
    Untouched,
    /// He is locked on to `target` now (0: nobody); `lost`: the one he had is gone.
    Lock { target: u64, lost: bool },
    /// A scene of a technique holds `target`: he is at `at` now.
    Carry { target: u64, at: V3, cut: bool },
    /// One begins: its middle, its ahead.
    Scene { at: V3, way: V3 },
    /// A mark of what he does: a sound, a moment of an effect, an impact (`sound x`, `fx x fire`, `impact heavy`).
    Cue { name: String, at: V3, way: V3 },
    /// He and the other trade blows: how much of it is his (0 to 1), how it ended.
    Trade { share: f32, end: Option<Traded> },
    /// His powered-up mode begins, or is over.
    Power(bool),
    /// He pays for a mode he gave himself: slow to recharge until his ki is whole.
    Weak(bool),
    /// He is at `at` at once, behind the one he fights, looking `way`; `target`: that one (0: it was gone, he is back where
    /// he was).
    Blink { at: V3, way: V3, target: u64 },
}

/// How an exchange of blows ended for one of the two; `Over`: for neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Traded {
    Won,
    Lost,
    Over,
}

/// How a body of the runtime's took a blow (its life is already counted).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub guarded: bool,
    pub evaded: bool,
    /// Its last.
    pub out: bool,
    pub kept: bool,
}

/// Time stands still: by this one, for this one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stopped {
    #[default]
    No,
    His,
    Held,
}

/// What a body's own movement is worth now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Thrown {
    #[default]
    No,
    /// Sent off; held by another's scene; down.
    Off,
    Held,
    Down,
}

/// What he has left; nothing (`energy_most` 0) when his moveset has no energy.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tank {
    /// It has no powered-up mode: no gauge of it.
    pub plain: bool,
    pub energy: f32,
    pub energy_most: f32,
    pub stocks: f32,
    pub stocks_most: f32,
    /// How full the gauge that begins the powered-up mode is, or what is left of the mode.
    pub power: f32,
    pub powered: bool,
    pub recharging: bool,
    /// Seconds left of the powered-up mode.
    pub power_s: f32,
    /// Stocks of another kind (a fighter's substitutions), the strength his guard has left; each of how much (0: none).
    pub spares: f32,
    pub spares_most: f32,
    pub guard: f32,
    pub guard_most: f32,
}

/// A body one of them has called: which of his moveset's, its clip and how far into it, where.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Helper {
    /// On its way out: it strikes nobody any more, nothing strikes it.
    pub leaves: bool,
    pub id: u32,
    pub what: String,
    pub clip: String,
    pub clip_ms: f32,
    pub at: V3,
    pub facing: V3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ball {
    pub id: u32,
    pub at: V3,
    pub way: V3,
    pub radius: f32,
}

/// What the runtime answers: what happened, where each ball is, and his state.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub said: Vec<Said>,
    pub balls: Vec<Ball>,
    pub busy: bool,
    /// A scene has him out of sight.
    pub away: bool,
    /// Milliseconds into his clip (it stands still during a blow's stop).
    pub clip_ms: f32,
    pub charge: f32,
    pub velocity: V3,
    pub facing: V3,
    /// The one what he does is for (0: nobody).
    pub target: u64,
    pub tank: Tank,
    /// Who he is locked on to (0: nobody), his blows landed in a row, his form's techniques.
    pub locked: u64,
    pub combo: u32,
    /// His blows and his shots are worth so much more, for how long still; how long he still evades what hurts him (s).
    pub boost: [f32; 2],
    pub boost_s: f32,
    pub sense_s: f32,
    /// A scene holds his height too: his feet are not put on the ground.
    pub aloft: bool,
    pub techniques: Vec<Technique>,
    /// The life the runtime counts for it, of the whole; its end; what its blows have done in a row.
    pub life: f32,
    pub life_most: f32,
    pub out: bool,
    pub thrown: Thrown,
    pub dealt: f32,
    /// The buttons its pilot has down.
    pub pressed: u32,
    pub stopped: Stopped,
    pub stop_s: f32,
    /// What another has left on it holds it, for how long still (0: nothing does); it runs on the wall before it.
    pub bound_s: f32,
    pub walled: bool,
    pub helpers: Vec<Helper>,
    /// What his moveset calls his energy, his stocks, his spare ones (empty: as ever).
    pub words: [String; 3],
}

/// What a technique the adapter does itself asks of him.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pub energy: f32,
    pub stocks: f32,
    /// Only in the powered-up mode.
    pub powered: bool,
}

pub trait Runtime: Send + Sync {
    /// A moveset's text under a number; whether it was taken.
    fn load(&self, set: u32, text: &str) -> bool;
    /// `dt_ns` later; `landed`: the balls that met the world's walls or ground since the last call, and where. `None`:
    /// it is not there, or failed (then it is not asked again).
    fn step(&self, dt_ns: u64, bodies: &[Body], targets: &[Target], landed: &[(u32, V3)]) -> Option<Vec<Answer>>;
    /// `cost` taken from him (`ask`: only whether it could). `None`: it cannot say.
    fn spend(&self, cost: Cost, ask: bool) -> Option<bool>;
}

static RUNTIME: OnceLock<&'static dyn Runtime> = OnceLock::new();
/// Wanted by the player (`LARP_MOD_RUNTIME`, 1 unless it says 0).
static WANTED: OnceLock<bool> = OnceLock::new();
static FAILED: AtomicBool = AtomicBool::new(false);

pub fn install(r: &'static dyn Runtime) {
    let _ = RUNTIME.set(r);
}

/// Whether a runtime can be asked now.
pub fn there() -> bool {
    RUNTIME.get().is_some() && !FAILED.load(Ordering::Relaxed) && *WANTED.get_or_init(|| std::env::var("LARP_MOD_RUNTIME").map_or(true, |v| v.trim() != "0"))
}

pub fn load(set: u32, text: &str) -> bool {
    there() && RUNTIME.get().is_some_and(|r| r.load(set, text))
}

/// The player alone.
pub fn step(dt_ns: u64, body: Body, targets: &[Target], landed: &[(u32, V3)]) -> Option<Answer> {
    steps(dt_ns, &[body], targets, landed)?.into_iter().next()
}

/// Every body that fights, the player's first; as many answers, in the same order.
pub fn steps(dt_ns: u64, bodies: &[Body], targets: &[Target], landed: &[(u32, V3)]) -> Option<Vec<Answer>> {
    if !there() {
        return None;
    }
    let a = RUNTIME.get()?.step(dt_ns, bodies, targets, landed).filter(|a| a.len() == bodies.len());
    if a.is_none() {
        FAILED.store(true, Ordering::Relaxed);
        crate::set_status("RUNTIME OFF : THE PLUGIN DOES IT ALONE");
        tracing::warn!("mod menu: the combat runtime failed; not asked again this session");
    }
    a
}

/// Whether he can pay `cost`; taken at once unless `ask`. Without a runtime nothing costs.
pub fn spend(cost: Cost, ask: bool) -> bool {
    !there() || RUNTIME.get().and_then(|r| r.spend(cost, ask)).unwrap_or(true)
}
