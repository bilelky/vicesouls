//! The C ABI of ViceSoulsRuntime.dll (also in include/vicesouls_runtime.h). Shared as a file with the plugin
//! (`#[path]`), which loads the DLL by name: neither is linked to the other.
//!
//! Who owns what: what the host passes is the host's and is read during the call only; what the runtime gives back
//! is the runtime's, readable until the next `vs_step` or `vs_destroy` of that instance. Nothing is freed across.
//! Every structure begins with its size in bytes; a size the other side does not know is refused.

use core::ffi::c_void;

/// Raised at any change of a structure or of what a function does.
pub const VS_API_VERSION: u32 = 12;

pub const VS_OK: i32 = 0;
pub const VS_BAD_ARGUMENT: i32 = -1;
/// A structure's size is not the one this version knows.
pub const VS_BAD_SIZE: i32 = -2;
pub const VS_BAD_VERSION: i32 = -3;
/// The runtime panicked during this call: the instance is dead from now on.
pub const VS_PANIC: i32 = -4;
/// The instance died before: only `vs_destroy` still acts.
pub const VS_DEAD: i32 = -5;

/// A moveset's text does not read: why is said to the host's log.
pub const VS_BAD_DATA: i32 = -6;
/// `vs_spend`: the actor has not that much; nothing was taken.
pub const VS_NOT_ENOUGH: i32 = -7;

/// The buttons of an actor (`VsActorIn::held`, `pressed`): what they do is the moveset's.
pub const VS_BUTTON_STRIKE: u32 = 1;
pub const VS_BUTTON_KI: u32 = 2;
pub const VS_BUTTON_VOLLEY: u32 = 4;
pub const VS_BUTTON_CHARGE: u32 = 8;
pub const VS_BUTTON_DODGE: u32 = 16;
/// Pressed, not linked to actions: lock on to somebody (or let go), the next one to the left, to the right.
pub const VS_BUTTON_LOCK: u32 = 32;
pub const VS_BUTTON_LOCK_LEFT: u32 = 64;
pub const VS_BUTTON_LOCK_RIGHT: u32 = 128;
/// Linked to actions as the first five.
pub const VS_BUTTON_GUARD: u32 = 256;
pub const VS_BUTTON_POSE: u32 = 512;
pub const VS_BUTTON_FLY: u32 = 1024;

/// What an actor is (`VsActorIn::flags`).
pub const VS_ACTOR_BROKEN: u32 = 1; // what it does is taken from it (dead, thrown down)
pub const VS_ACTOR_GROUNDED: u32 = 2; // it is on foot: it runs level
pub const VS_ACTOR_TIRELESS: u32 = 4; // nothing costs it anything
pub const VS_ACTOR_STRUCK: u32 = 8; // it was hurt since the last step: its recharge is broken off
pub const VS_ACTOR_HARD: u32 = 16; // with VS_ACTOR_STRUCK: a heavy one
pub const VS_ACTOR_RISEN: u32 = 32; // it was thrown down, its body is its own again
pub const VS_ACTOR_WHOLE: u32 = 64; // as at the beginning again: its life, its energy, nothing done
pub const VS_ACTOR_ENDLESS: u32 = 128; // its life never goes down
pub const VS_ACTOR_FEARLESS: u32 = 256; // nothing hurts it here, nothing moves it
pub const VS_ACTOR_PAUSED: u32 = 512; // what it does and its shots stay as they are

/// Who asks for what an actor does (`VsActorIn::pilot`): the host's buttons, or the runtime's own pilot, which presses the
/// same ones and pays the same costs.
pub const VS_PILOT_HOST: u32 = 0;
pub const VS_PILOT_STILL: u32 = 1; // presses nothing
pub const VS_PILOT_GUARD: u32 = 2; // holds its guard
pub const VS_PILOT_ATTACK: u32 = 3; // goes to the one it is locked on to and strikes, never guards
pub const VS_PILOT_FIGHT: u32 = 4; // fights

/// What became of a hit on an actor's body (`VsCommand::flags`). The first: the runtime has done it all (its life, what it
/// plays, where it goes), the host shows it and takes nothing.
pub const VS_HIT_ACTOR: u32 = 1;
pub const VS_HIT_GUARDED: u32 = 2;
pub const VS_HIT_EVADED: u32 = 4;
pub const VS_HIT_OUT: u32 = 8; // its life is over with this one
/// Time stands still for whom it struck: shown, but nothing taken yet. All of them come again as one hit when time goes on.
pub const VS_HIT_KEPT: u32 = 16;
/// With VS_HIT_GUARDED: its guard had no strength left, it opens.
pub const VS_HIT_CRUSHED: u32 = 32;

/// What a target is (`VsTarget::flags`).
pub const VS_TARGET_BODY: u32 = 1; // a living body: blows, homing shots
pub const VS_TARGET_THING: u32 = 2; // a vehicle: shots only
pub const VS_TARGET_OTHER: u32 = 4; // the runtime's own: an actor's other body (`VsActorIn::other`), under the same number
pub const VS_TARGET_HELPER: u32 = 8; // the runtime's own: a helper that can be struck; nobody locks on to it
/// The numbers of the helpers' bodies: those a host uses for its own are under it.
pub const VS_HELPER_BODY: u64 = 1 << 63;

/// The commands given back, in order.
pub const VS_COMMAND_PLAY: u32 = 1; // value: the clip (`vs_name`); amount: its fade in seconds; at[0]: 1 looped
pub const VS_COMMAND_FIRE: u32 = 2; // value: the projectile; extra: its shot (`vs_name`); at, way; amount: the hand, 0 right, 1 left, 2 both
pub const VS_COMMAND_SPENT: u32 = 3; // value: the projectile; at; amount 1: on what the host said, 0: its time was over
pub const VS_COMMAND_HIT: u32 = 4; // target; value: the projectile, 0 a blow; amount: damage; at, way; push (m/s); extra: VS_REACT_*
pub const VS_COMMAND_OVER: u32 = 5; // the actor is free again
pub const VS_COMMAND_REFUSED: u32 = 6; // what is asked is not done; extra: why (VS_WHY_*); value: the button, or target: the technique's slot + 1; amount, push: the energy and the stocks it needs
pub const VS_COMMAND_POWER: u32 = 7; // amount 1: its powered-up mode begins, 0: it is over
pub const VS_COMMAND_BLINK: u32 = 8; // it is at `at` at once, facing `way`; target: who it went to
pub const VS_COMMAND_TECHNIQUE: u32 = 9; // the host does the technique of slot `value` itself (`vs_name` kind 3) and pays it (`vs_spend`); target: for whom (0: nobody)
pub const VS_COMMAND_UNTOUCHED: u32 = 11; // what hurt it since the last step (VS_ACTOR_STRUCK) did not: the host gives back what it lost
pub const VS_COMMAND_CARRY: u32 = 12; // a scene holds `target`: its place now is `at`, looking `way`; once a step of the host; extra 1: at once, not from where it was
pub const VS_COMMAND_CUE: u32 = 13; // a mark of what it does comes; value: its name (`vs_name` kind 4); at
pub const VS_COMMAND_SCENE: u32 = 14; // a scene begins: its middle is `at`, its ahead `way` (what the host shows with it stands there)
pub const VS_COMMAND_WEAK: u32 = 15; // amount 1: it is weakened (what it gave itself has a price), 0: no more
pub const VS_COMMAND_TRADE: u32 = 16; // an exchange of blows goes on, once a step; target: with whom; amount: its share of it (0 to 1); extra 1: won, 2: lost, 3: given up
pub const VS_COMMAND_STOP: u32 = 17; // amount 1: time stands still for all but this actor, for `push` seconds; 0: it goes on
pub const VS_COMMAND_LOCK: u32 = 10; // target: who it is locked on to now (0: nobody); extra 0: as asked, 1: the one it had is lost

pub const VS_COMMAND_CALL: u32 = 18; // a helper comes; value: its number (`VsHelper::id`), extra: what it is (`vs_name` kind 7); at, way
pub const VS_COMMAND_GONE: u32 = 19; // a helper is gone; value: its number; at; extra 1: it was struck, 0: it has done what it came for
pub const VS_COMMAND_FORM: u32 = 20; // it becomes another form; value: its name (`vs_name` kind 6): the host gives it that moveset

pub const VS_COMMAND_PUT: u32 = 21; // `target` is at `at` at once, looking `way`, held by nobody: it has changed places with this actor
/// What a blow leaves on `target` begins or begins again (amount: for how many seconds), or is over (amount 0); value: what
/// (`vs_name` kind 8); extra 1: it holds it, it does nothing meanwhile.
pub const VS_COMMAND_MARK: u32 = 22;

/// Why something is not done (`VS_COMMAND_REFUSED`, extra; `VsTechnique::why`), several at once.
pub const VS_WHY_ENERGY: u32 = 1;
pub const VS_WHY_STOCKS: u32 = 2;
pub const VS_WHY_POWER: u32 = 4; // only in the powered-up mode
pub const VS_WHY_TARGET: u32 = 8; // nobody to do it to
pub const VS_WHY_FAR: u32 = 16; // there is somebody, too far
pub const VS_WHY_BUSY: u32 = 32; // what it does now has to end first
pub const VS_WHY_MISSING: u32 = 64; // its moveset names it, nothing does it yet
pub const VS_WHY_BLOCKED: u32 = 128; // something stands in its way
pub const VS_WHY_SPARES: u32 = 256; // no spare stock left
pub const VS_WHY_LIFE: u32 = 512; // it has too much life left for it

/// How `vs_spend` takes.
pub const VS_SPEND_ASK: u32 = 1; // only asks whether it could
pub const VS_SPEND_POWERED: u32 = 2; // refused out of its powered-up mode
pub const VS_SPEND_GIVE: u32 = 4; // gives instead

/// How a target takes a hit (`VS_COMMAND_HIT`, extra).
pub const VS_REACT_STAGGER: u32 = 0;
pub const VS_REACT_LAUNCH: u32 = 1;
pub const VS_REACT_LIFT: u32 = 2;
pub const VS_REACT_SLAM: u32 = 3;
pub const VS_REACT_BIND: u32 = 4; // held where it is: `push` is for how long then (seconds)
pub const VS_REACT_NONE: u32 = 5; // it goes on with what it does: its life alone is taken (a mark's, what its shelter lets by)

pub type VsLog = Option<unsafe extern "C" fn(user: *mut c_void, level: i32, text: *const u8, len: usize)>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VsCreate {
    pub size: u32,
    pub api_version: u32,
    /// The sizes the host knows of the structures exchanged at each step.
    pub input_size: u32,
    pub output_size: u32,
    pub log: VsLog,
    pub log_user: *mut c_void,
}

/// An actor as the world has it now (the player, or any body the host gives one).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VsActorIn {
    pub id: u32,
    /// Its moveset (`vs_load`).
    pub set: u32,
    pub flags: u32,
    /// The buttons down now, and those gone down since the last step (a press shorter than a pass is not lost).
    pub held: u32,
    pub pressed: u32,
    pub at: [f32; 3],
    pub facing: [f32; 3],
    /// The way to what is aimed at.
    pub aim: [f32; 3],
    /// Its hands as drawn now, right then left: where its projectiles leave from.
    pub hands: [[f32; 3]; 2],
    /// The stick: right, ahead (-1 to 1), as seen along `aim`.
    pub stick: [f32; 2],
    /// A technique asked since the last step: its slot + 1 (0: none).
    pub ask: u32,
    /// Its own body among the targets (0: none): it never strikes it, and what others do to it is answered here.
    pub body: u64,
    /// Its life when whole (0: its life is the host's, not counted here).
    pub life: f32,
    /// The height its middle stands at on the ground under it.
    pub floor: f32,
    /// `VS_PILOT_*`, and how good that one is, 0 to 1.
    pub pilot: u32,
    pub level: f32,
    /// What the host's own doing (a technique the runtime leaves to it, the world) did to it since the last step: points of
    /// its life (0: nothing), by which actor (0: none), how it is sent (`VS_REACT_*`, metres a second, its way).
    pub wound: f32,
    pub wound_by: u32,
    pub wound_react: u32,
    pub wound_push: f32,
    pub wound_way: [f32; 3],
    /// Another body of its own (a Stand) where it is drawn now, and how wide (0: none): what strikes it strikes the actor,
    /// and the blows that say so (`other = true`) leave from it.
    pub other_radius: f32,
    pub other: [f32; 3],
    /// How many of the bodies it calls the host can show: it never has more. Nobody strikes unseen.
    pub shows: u32,
    /// The way out of the wall right before it (zero: there is none).
    pub wall: [f32; 3],
    /// Half of how tall that other body is, above its width (0: a sphere).
    pub other_half: f32,
}

/// A body or a thing that can be hit, as the world has it now.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VsTarget {
    /// The host's own, never 0.
    pub id: u64,
    pub flags: u32,
    pub radius: f32,
    pub at: [f32; 3],
    pub facing: [f32; 3],
    /// Upright, so much over and under `at` before its ends round off (0: a sphere).
    pub half: f32,
    pub reserved: u32,
}

/// The world's walls and ground a projectile met on its way, found by the host between two steps.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VsContact {
    pub projectile: u32,
    pub at: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VsInput {
    pub size: u32,
    pub actor_count: u32,
    pub actors: *const VsActorIn,
    pub contact_count: u32,
    pub contacts: *const VsContact,
    pub target_count: u32,
    pub targets: *const VsTarget,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VsCommand {
    pub kind: u32,
    pub actor: u32,
    pub value: u32,
    pub extra: u32,
    pub target: u64,
    pub amount: f32,
    pub push: f32,
    pub at: [f32; 3],
    pub way: [f32; 3],
    /// The moveset `value` and `extra` number names of (the one a scene holds plays a clip of the other's).
    pub set: u32,
    /// `VS_HIT_*`.
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VsProjectile {
    pub id: u32,
    pub actor: u32,
    /// Where it is now, between two steps of the clock (smooth whatever the host's rate).
    pub at: [f32; 3],
    pub way: [f32; 3],
    pub radius: f32,
    pub age: f32,
}

/// An actor's state now.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VsActorOut {
    pub id: u32,
    /// 1: it does something; 0: free.
    pub busy: u32,
    /// How far into its action's clip it is (seconds); it stands still there during a hit's stop.
    pub clip_s: f32,
    /// The charge, 0 to 1.
    pub charge: f32,
    /// Where it wants to go (metres a second) and to face (zero: as it is).
    pub velocity: [f32; 3],
    pub facing: [f32; 3],
    /// Who it is on (0: nobody).
    pub target: u64,
    /// What it has left of its moveset's `[energy]`: its energy and its stocks (with the part of the next one), and the most
    /// of each (0: its moveset has none, nothing costs).
    pub energy: f32,
    pub energy_most: f32,
    pub stocks: f32,
    pub stocks_most: f32,
    /// Its powered-up mode: how full the gauge that begins it is, or how much of the mode is left (0 to 1).
    pub power: f32,
    pub powered: u32,
    /// 1: it recharges now.
    pub recharging: u32,
    /// What it does: its action + 1 (`vs_name` kind 2), 0: nothing.
    pub action: u32,
    /// Who it is locked on to (0: nobody).
    pub locked: u64,
    /// Seconds left of its powered-up mode.
    pub power_s: f32,
    /// Blows landed in a row.
    pub combo: u32,
    /// What its blows and what it fires are multiplied by for now, and how long still; how long it will still evade what
    /// hurts it (seconds, 0: not).
    pub boost: [f32; 2],
    pub boost_s: f32,
    pub sense_s: f32,
    /// 1: a scene takes it where it must be, its height with it (its feet are not put on the ground).
    pub aloft: u32,
    pub away: u32,
    /// Its life left, of how much (0: the host's); 1: it is over.
    pub life: f32,
    pub life_most: f32,
    pub out: u32,
    /// 1: a blow sent it off; 2: a scene of another holds it; 3: it is down.
    pub thrown: u32,
    /// What its blows in a row have done so far.
    pub dealt: f32,
    /// What its pilot presses (`VS_BUTTON_*`), for who watches.
    pub pressed: u32,
    /// Time stands still: 1 by this one, 2 for this one (0: it does not); for how long still (seconds).
    pub stopped: u32,
    pub stop_s: f32,
    /// 1: what another has left on it holds it; for how long still (seconds).
    pub bound: u32,
    pub bound_s: f32,
    /// 1: it runs on the wall before it.
    pub walled: u32,
    /// The strength its guard has left, of how much (0: it has no such measure).
    pub guard: f32,
    pub guard_most: f32,
    /// Its spare stocks (those of its substitutions, say), apart from the others; the most of them.
    pub spares: f32,
    pub spares_most: f32,
}

/// A body an actor has called: it goes to the one it was called for, does what it came for, and is gone. The host only shows
/// it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VsHelper {
    pub id: u32,
    pub actor: u32,
    /// The moveset its names are of; what it is (`vs_name` kind 7), its clip (kind 0) and how far into it (seconds).
    pub set: u32,
    pub what: u32,
    pub clip: u32,
    pub clip_s: f32,
    pub at: [f32; 3],
    pub facing: [f32; 3],
    /// 1: on its way out. It strikes nobody, nothing strikes it: the first a host short of room leaves out.
    pub leaves: u32,
}

/// A technique of an actor's moveset as it stands now (`vs_techniques`): what a host shows and what `VsActorIn::ask` does
/// are this same thing.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VsTechnique {
    /// Its place in the moveset: what it is bound to is the host's.
    pub slot: u32,
    /// 0: it can be done now; else `VS_WHY_*`.
    pub why: u32,
    /// What it costs now (0 when nothing costs its actor anything).
    pub energy: f32,
    pub stocks: f32,
    /// 1: only in the powered-up mode; 1: only with somebody to do it to.
    pub powered: u32,
    pub target: u32,
    /// 1: it is what the actor does now.
    pub running: u32,
    /// Its name and its kind (the moveset's own words), UTF-8, zero filled.
    pub name: [u8; 48],
    pub kind: [u8; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VsOutput {
    pub size: u32,
    /// The steps of the clock made since the instance began (60 a second).
    pub tick: u64,
    /// A hash of the whole state: two runs of the same inputs give the same.
    pub state_hash: u64,
    pub actor_count: u32,
    pub actors: *const VsActorOut,
    pub command_count: u32,
    pub commands: *const VsCommand,
    pub projectile_count: u32,
    pub projectiles: *const VsProjectile,
    pub helper_count: u32,
    pub helpers: *const VsHelper,
}

/// Microseconds spent in `vs_step`, over the calls since the instance began.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VsPerf {
    pub size: u32,
    pub steps: u64,
    pub mean_us: f32,
    pub most_us: f32,
}

pub type VsApiVersionFn = unsafe extern "C" fn() -> u32;
pub type VsCreateFn = unsafe extern "C" fn(*const VsCreate, *mut *mut c_void) -> i32;
/// A moveset's text (UTF-8, see docs/MOVESET.md) under the number `set`; the same number again replaces it.
pub type VsLoadFn = unsafe extern "C" fn(*mut c_void, u32, *const u8, usize) -> i32;
/// The name of a clip (`kind` 0), a shot (1), an action (2) or what the host does for the technique of a slot (3) of a
/// moveset; its marks (4), its words for its energy, its stocks and its spares (5: 0, 1, 2), the forms it becomes (6), its
/// helpers (7), its marks (8); readable until that moveset is loaded again.
pub type VsNameFn = unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut *const u8, *mut usize) -> i32;
pub type VsStepFn = unsafe extern "C" fn(*mut c_void, u64, *const VsInput, *mut *const VsOutput) -> i32;
/// `energy` and `stocks` taken at once from actor `id` for something the host does itself (both or neither): `VS_OK`, or
/// `VS_NOT_ENOUGH` and nothing taken. An actor without an `[energy]` pays nothing. The last argument: `VS_SPEND_*`.
pub type VsSpendFn = unsafe extern "C" fn(*mut c_void, u32, f32, f32, u32) -> i32;
/// The techniques of actor `id` as its moveset has them, at most so many copied; how many there are, or an error.
pub type VsTechniquesFn = unsafe extern "C" fn(*mut c_void, u32, *mut VsTechnique, u32) -> i32;
pub type VsPerfFn = unsafe extern "C" fn(*mut c_void, *mut VsPerf) -> i32;
pub type VsDestroyFn = unsafe extern "C" fn(*mut c_void) -> i32;
