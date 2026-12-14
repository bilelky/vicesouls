//! Two actors against each other, through the C ABI: their bodies among the targets, their lives, how they take each
//! other's blows, scenes that hold one of them, the runtime's own pilots. The world here is a plain (and a wall).
#![allow(non_snake_case)]
use ViceSoulsRuntime::abi::*;
use ViceSoulsRuntime::{sim::STEP_NS, vs_api_version, vs_create, vs_destroy, vs_load, vs_name, vs_step};
use core::ffi::c_void;
use std::collections::BTreeMap;

const LIFE: f32 = 1_000.0;

/// What a pass told of an actor: where it is, what its last clip is.
struct Body {
    now: VsActorIn,
    out: VsActorOut,
    clip: String,
    away: bool,
}

struct World {
    at: *mut c_void,
    bodies: Vec<Body>,
    /// Nobody goes past this far along y.
    wall: f32,
    told: Vec<VsCommand>,
    hash: u64,
    /// Every clip played, with its actor.
    played: Vec<(u32, String)>,
    /// Whose blows leave from a Stand: it is before him, as near the other as its fists ask, two metres from him at most.
    stands: [bool; 2],
    /// How long each pass lasts, in turn (ns).
    rate: Vec<u64>,
    passes: usize,
}

impl World {
    /// Actors 1 and 2 (bodies 101 and 102) three metres apart, facing each other, each with its moveset.
    fn new(sets: [&str; 2]) -> World {
        let with = VsCreate { size: size_of::<VsCreate>() as u32, api_version: vs_api_version(), input_size: size_of::<VsInput>() as u32, output_size: size_of::<VsOutput>() as u32, log: None, log_user: core::ptr::null_mut() };
        let mut at = core::ptr::null_mut();
        assert_eq!(unsafe { vs_create(&with, &mut at) }, VS_OK);
        let bodies = (0..2)
            .map(|i| {
                assert_eq!(unsafe { vs_load(at, i + 1, sets[i as usize].as_ptr(), sets[i as usize].len()) }, VS_OK);
                let way = if i == 0 { 1.0 } else { -1.0 };
                let now = VsActorIn { id: i + 1, set: i + 1, body: 101 + u64::from(i), life: LIFE, flags: VS_ACTOR_GROUNDED, at: [0.0, -1.5 * way, 0.0], facing: [0.0, way, 0.0], aim: [0.0, way, 0.0], ..Default::default() };
                Body { now, out: Default::default(), clip: String::new(), away: false }
            })
            .collect();
        World { at, bodies, wall: 1.0e9, told: Vec::new(), hash: 0, played: Vec::new(), stands: [false; 2], rate: vec![STEP_NS], passes: 0 }
    }

    /// [`World::new`], the Stands of those who have one before them.
    fn played(sets: [&str; 2]) -> World {
        let mut w = World::new(sets);
        w.stands = sets.map(|s| s.contains("other = true"));
        w
    }

    fn name(&self, set: u32, index: u32) -> String {
        let (mut p, mut n) = (core::ptr::null(), 0);
        assert_eq!(unsafe { vs_name(self.at, set, 0, index, &mut p, &mut n) }, VS_OK);
        String::from_utf8(unsafe { std::slice::from_raw_parts(p, n) }.to_vec()).unwrap()
    }

    /// One pass of the host, a step of the clock long unless [`World::rate`] says another.
    fn pass(&mut self) {
        let dt = self.rate[self.passes % self.rate.len()];
        self.passes += 1;
        let mut actors: Vec<VsActorIn> = self.bodies.iter().map(|b| VsActorIn { hands: [b.now.at; 2], ..b.now }).collect();
        for i in (0..2).filter(|i| self.stands[*i]) {
            let (me, him) = (actors[i].at, actors[1 - i].at);
            let far = (him[0] - me[0]).hypot(him[1] - me[1]);
            let ahead = (far - 1.2).clamp(0.4, 2.0);
            (actors[i].other, actors[i].other_radius) = ([0, 1, 2].map(|k| me[k] + actors[i].facing[k] * ahead), 0.4);
        }
        let targets: Vec<VsTarget> = self.bodies.iter().map(|b| VsTarget { id: b.now.body, flags: VS_TARGET_BODY, radius: 0.35, at: b.now.at, facing: b.now.facing }).collect();
        let input = VsInput { size: size_of::<VsInput>() as u32, actor_count: 2, actors: actors.as_ptr(), contact_count: 0, contacts: core::ptr::null(), target_count: 2, targets: targets.as_ptr() };
        let mut out = core::ptr::null();
        assert_eq!(unsafe { vs_step(self.at, dt, &input, &mut out) }, VS_OK);
        let o = unsafe { &*out };
        self.hash = o.state_hash;
        let told = if o.command_count == 0 { vec![] } else { unsafe { std::slice::from_raw_parts(o.commands, o.command_count as usize) }.to_vec() };
        for (b, a) in self.bodies.iter_mut().zip(unsafe { std::slice::from_raw_parts(o.actors, 2) }) {
            assert_eq!(b.now.id, a.id);
            (b.out, b.now.pressed, b.now.ask) = (*a, 0, 0);
            b.now.flags &= !VS_ACTOR_WHOLE;
            b.now.wound = 0.0;
            for i in 0..3 {
                b.now.at[i] += a.velocity[i] * if dt == STEP_NS { 1.0 / 60.0 } else { dt as f32 / 1.0e9 };
                assert!(b.now.at[i].is_finite());
            }
            b.now.at[1] = b.now.at[1].min(self.wall);
            if a.aloft == 0 && b.now.at[2] < 0.3 || b.now.at[2] < 0.0 {
                b.now.at[2] = 0.0;
            }
            b.now.flags = b.now.flags & !VS_ACTOR_GROUNDED | if b.now.at[2] < 0.05 { VS_ACTOR_GROUNDED } else { 0 };
            if a.facing != [0.0; 3] {
                b.now.facing = a.facing;
            }
            b.away = a.away != 0;
        }
        for c in &told {
            let i = (c.actor - 1) as usize;
            match c.kind {
                VS_COMMAND_PLAY => {
                    let clip = self.name(c.set, c.value);
                    self.bodies[i].clip.clone_from(&clip);
                    self.played.push((c.actor, clip));
                }
                VS_COMMAND_BLINK => self.bodies[i].now.at = c.at,
                _ => {}
            }
        }
        // Each looks at the other.
        let (a, b) = (self.bodies[0].now.at, self.bodies[1].now.at);
        for (i, (from, to)) in [(a, b), (b, a)].into_iter().enumerate() {
            let d = [0, 1, 2].map(|k| to[k] - from[k]);
            let l = d.iter().map(|c| c * c).sum::<f32>().sqrt();
            if l > 1e-3 {
                self.bodies[i].now.aim = d.map(|c| c / l);
            }
        }
        self.told = told;
    }

    fn press(&mut self, who: usize, button: u32) {
        self.bodies[who].now.pressed |= button;
    }

    fn hits(&self) -> Vec<VsCommand> {
        self.told.iter().filter(|c| c.kind == VS_COMMAND_HIT).copied().collect()
    }
}
impl Drop for World {
    fn drop(&mut self) {
        assert_eq!(unsafe { vs_destroy(self.at) }, VS_OK);
    }
}

/// A moveset of its own (no game's numbers): a jab, a kick that sends off, one that lifts, one that slams, a guard, a throw
/// that holds the other.
const SET: &str = r#"
schema = 1
start = [
  { on = "out", to = "ko" },
  { on = "loose", to = "fall" },
  { on = "struck", react = "launch", to = "sent" },
  { on = "struck", react = "lift", to = "up" },
  { on = "struck", react = "slam", to = "fall" },
  { on = "struck", react = "stagger", behind = true, to = "hurt_behind" },
  { on = "struck", react = "stagger", to = "hurt" },
  { on = "held", button = "guard", to = "guard" },
  { on = "tap", button = "strike", to = "jab" },
  { on = "press", button = "ki", to = "kick" },
  { on = "press", button = "volley", to = "toss" },
  { on = "press", button = "dodge", to = "hold" },
]
technique = [{ slot = 0, name = "Shot", kind = "special", to = "shoot" }]
[rules]
seek = 9.0
guarded = 0.2
crush = 40.0
[lock]
far = 60.0
near = 60.0
cone = -1.0
[shot]
small = { damage = 50, speed = 60.0, life = 2.0, push = 5, radius = 0.3 }
[blow]
jab = { damage = 100, push = 2, reach = 1.2, react = "stagger", stop_frames = 2 }
kick = { damage = 300, push = 25, reach = 1.2, react = "launch", stop_frames = 2 }
toss = { damage = 100, push = 12, reach = 1.2, react = "lift" }
hold = { damage = 10, push = 0, reach = 1.2, react = "stagger" }
thrown = { damage = 200, push = 30, reach = 1.2, react = "launch" }
[action.jab]
clip = "jab"
frames = 14
face = "target"
seek = true
lunge = 18.0
wait = { at = 3, most = 60 }
events = [{ at = 4, do = "strike", blow = ["jab"] }, { at = 8, do = "rest" }]
links = [{ on = "press", button = "strike", to = "jab", after = 8 }]
[action.kick]
clip = "kick"
frames = 20
face = "target"
seek = true
lunge = 18.0
wait = { at = 3, most = 60 }
events = [{ at = 4, do = "strike", blow = ["kick"] }, { at = 8, do = "rest" }]
[action.toss]
clip = "toss"
frames = 20
face = "target"
seek = true
lunge = 18.0
wait = { at = 3, most = 60 }
events = [{ at = 4, do = "strike", blow = ["toss"] }, { at = 8, do = "rest" }]
[action.shoot]
clip = "shoot"
frames = 12
commits = true
face = "aim"
events = [{ at = 6, do = "fire", hand = "right", shot = ["small"] }]
[action.hold]
clip = "hold"
frames = 12
face = "target"
seek = true
lunge = 18.0
wait = { at = 3, most = 60 }
events = [{ at = 4, do = "strike", blow = ["hold"] }]
links = [{ on = "after", after = 4, landed = true, target = true, to = "throw" }]
[action.throw]
clip = "throw"
frames = 40
commits = true
victim = "held"
scene = [[0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], [20, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0], [40, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0]]
events = [{ at = 20, do = "hit", blow = "jab" }, { at = 39, do = "hit", blow = "thrown" }]
[action.guard]
clip = "guard"
frames = 1000
guards = true
links = [{ on = "struck", hard = true, to = "crushed" }, { on = "struck", to = "guarded" }, { on = "free", button = "guard", to = "lowers" }]
[action.lowers]
clip = "lowers"
frames = 4
[action.guarded]
clip = "guarded"
frames = 12
guards = true
[action.crushed]
clip = "crushed"
frames = 30
[action.hurt]
clip = "hurt"
frames = 24
[action.hurt_behind]
clip = "hurt_behind"
frames = 24
[action.sent]
clip = "sent"
frames = 12
loop = true
flung = true
falls = 10.0
slows = 0.2
links = [{ on = "wall", faster = 8.0, keep = 0.1, to = "wall" }, { on = "ground", to = "lands", after = 6 }, { on = "after", after = 240, to = "fall" }]
[action.up]
clip = "up"
frames = 12
loop = true
flung = true
falls = 20.0
links = [{ on = "ground", to = "lands", after = 6 }, { on = "after", after = 240, to = "fall" }]
[action.fall]
clip = "fall"
frames = 12
loop = true
flung = true
falls = 20.0
links = [{ on = "ground", keep = 0.0, to = "lands" }, { on = "after", after = 240, to = "lands" }]
[action.wall]
clip = "wall"
frames = 20
flung = true
slows = 30.0
links = [{ on = "end", to = "fall" }]
[action.lands]
clip = "lands"
frames = 10
flung = true
falls = 20.0
slows = 6.0
links = [{ on = "end", to = "lies" }]
[action.lies]
clip = "lies"
frames = 10
loop = true
down = true
flung = true
falls = 20.0
untouched = [0, 1000]
links = [{ on = "after", after = 40, to = "rises" }]
[action.rises]
clip = "rises"
frames = 20
untouched = [0, 20]
[action.ko]
clip = "ko"
frames = 20
untouched = [0, 1000]
links = [{ on = "end", to = "lies" }]
"#;

#[test]
fn a_blow_hurts_the_other_never_its_own_body() {
    let mut w = World::new([SET, SET]);
    w.press(0, VS_BUTTON_STRIKE);
    let mut hits = Vec::new();
    for _ in 0..40 {
        w.pass();
        hits.extend(w.hits());
    }
    assert_eq!(hits.iter().map(|h| (h.actor, h.target, h.amount, h.flags)).collect::<Vec<_>>(), [(1, 102, 100.0, VS_HIT_ACTOR)]);
    assert_eq!((w.bodies[0].out.life, w.bodies[1].out.life, w.bodies[1].out.life_most), (LIFE, LIFE - 100.0, LIFE));
    assert_eq!(w.played.iter().map(|p| (p.0, p.1.as_str())).collect::<Vec<_>>(), [(1, "jab"), (2, "hurt")]);
    // From behind, the other way of taking it.
    let mut w = World::new([SET, SET]);
    w.bodies[1].now.facing = [0.0, 1.0, 0.0];
    w.press(0, VS_BUTTON_STRIKE);
    (0..40).for_each(|_| w.pass());
    assert!(w.played.contains(&(2, "hurt_behind".into())), "{:?}", w.played);
}

#[test]
fn sent_off_it_flies_lands_lies_and_rises() {
    let mut w = World::new([SET, SET]);
    w.press(0, VS_BUTTON_KI);
    let (mut high, mut thrown) = (0.0f32, std::collections::BTreeSet::new());
    for _ in 0..400 {
        w.pass();
        high = high.max(w.bodies[1].now.at[2]);
        assert!(w.bodies[1].now.at[2] >= 0.0);
        thrown.insert(w.bodies[1].out.thrown);
    }
    let of = |who| w.played.iter().filter(|p| p.0 == who).map(|p| p.1.as_str()).collect::<Vec<_>>();
    assert_eq!(of(2), ["sent", "lands", "lies", "rises"]);
    assert!(high > 0.2 && high < 2.0 && w.bodies[1].now.at[1] > 6.0, "{high} {:?}", w.bodies[1].now.at);
    assert!(thrown.contains(&1) && thrown.contains(&3) && w.bodies[1].out.busy == 0 && w.bodies[1].now.at[2] == 0.0);
    // Down, nothing touches it; lifted it comes down where it was.
    let mut w = World::new([SET, SET]);
    w.press(0, VS_BUTTON_VOLLEY);
    let mut high = 0.0f32;
    for _ in 0..300 {
        w.pass();
        high = high.max(w.bodies[1].now.at[2]);
    }
    assert!(high > 2.0 && w.played.contains(&(2, "up".into())), "{high} {:?}", w.played);
    // A wall on its way: stopped there, then down.
    let mut w = World::new([SET, SET]);
    w.wall = 4.0;
    w.press(0, VS_BUTTON_KI);
    (0..400).for_each(|_| w.pass());
    let of: Vec<_> = w.played.iter().filter(|p| p.0 == 2).map(|p| p.1.as_str()).collect();
    assert_eq!(of, ["sent", "wall", "fall", "lands", "lies", "rises"]);
}

#[test]
fn a_guard_lets_little_through_and_never_the_end() {
    let mut w = World::new([SET, SET]);
    w.bodies[1].now.held = VS_BUTTON_GUARD;
    (0..5).for_each(|_| w.pass());
    let mut hits = Vec::new();
    for i in 0..1200 {
        if i % 30 == 0 {
            w.press(0, VS_BUTTON_STRIKE);
        }
        w.pass();
        hits.extend(w.hits());
    }
    assert!(hits.len() > 20 && hits[0].flags == VS_HIT_ACTOR | VS_HIT_GUARDED && (hits[0].amount - 20.0).abs() < 1e-3);
    assert!(w.played.contains(&(2, "guarded".into())));
    // A blow a tenth of a second after another may find it between two guards; never out behind one.
    assert!(w.bodies[1].out.out == 0 || hits.iter().any(|h| h.flags & VS_HIT_GUARDED == 0));
}

#[test]
fn its_life_over_it_stays_down_until_made_whole() {
    let mut w = World::new([SET, SET]);
    let mut out = 0;
    for i in 0..1500 {
        if i % 20 == 0 {
            w.press(0, VS_BUTTON_STRIKE);
        }
        w.pass();
        out += w.hits().iter().filter(|h| h.flags & VS_HIT_OUT != 0).count();
    }
    let b = &w.bodies[1];
    assert_eq!((out, b.out.out, b.out.life, b.clip.as_str(), b.out.thrown), (1, 1, 0.0, "lies", 3), "{:?}", w.played);
    // It can do nothing; struck again, nothing.
    w.press(1, VS_BUTTON_STRIKE);
    (0..60).for_each(|_| w.pass());
    assert_eq!(w.bodies[1].clip, "lies");
    w.bodies[1].now.flags |= VS_ACTOR_WHOLE;
    w.pass();
    assert_eq!((w.bodies[1].out.out, w.bodies[1].out.life, w.bodies[1].out.busy), (0, LIFE, 0));
    w.press(1, VS_BUTTON_STRIKE);
    (0..40).for_each(|_| w.pass());
    assert_eq!(w.bodies[1].clip, "jab");
}

#[test]
fn endless_it_is_hurt_and_never_out() {
    let mut w = World::new([SET, SET]);
    w.bodies[1].now.flags |= VS_ACTOR_ENDLESS;
    for i in 0..1500 {
        if i % 20 == 0 {
            w.press(0, VS_BUTTON_STRIKE);
        }
        w.bodies[1].now.flags |= VS_ACTOR_ENDLESS;
        w.pass();
    }
    assert_eq!((w.bodies[1].out.out, w.bodies[1].out.life), (0, LIFE));
    assert!(w.played.iter().filter(|p| p.1 == "hurt").count() > 20);
}

/// A scene of one holds the other: it plays its part where the scene has it, does nothing of its own, is hurt, and the last
/// blow sends it off.
#[test]
fn a_scene_holds_the_other_actor_to_its_last_blow() {
    let mut w = World::new([SET, SET]);
    w.press(0, VS_BUTTON_DODGE);
    let (mut held, mut lives) = (0, Vec::new());
    for _ in 0..500 {
        // Held, it asks for everything.
        if w.bodies[1].out.thrown == 2 {
            w.press(1, VS_BUTTON_STRIKE | VS_BUTTON_KI);
            w.bodies[1].now.ask = 1;
        }
        w.pass();
        lives.push(w.bodies[1].out.life);
        if w.bodies[1].out.thrown == 2 {
            held += 1;
            assert_eq!(w.bodies[1].clip, "held");
            let (a, b) = (w.bodies[0].now.at, w.bodies[1].now.at);
            let d = (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!(held < 3 || (0.6..1.2).contains(&d), "{d}");
        }
        if w.bodies[1].clip == "sent" {
            break;
        }
    }
    assert!((36..=40).contains(&held), "{held}");
    assert_eq!(w.bodies[1].out.life, LIFE - 10.0 - 100.0 - 200.0);
    assert_eq!(w.played.iter().filter(|p| p.0 == 2).map(|p| p.1.as_str()).collect::<Vec<_>>(), ["hurt", "held", "sent"]);
    // The one who holds gone (made whole again), the other falls on its feet.
    let mut w = World::new([SET, SET]);
    w.press(0, VS_BUTTON_DODGE);
    while w.bodies[1].out.thrown != 2 {
        w.pass();
    }
    (0..20).for_each(|_| w.pass());
    w.bodies[0].now.flags |= VS_ACTOR_WHOLE;
    (0..200).for_each(|_| w.pass());
    assert!(w.played.contains(&(2, "fall".into())) && w.bodies[1].out.busy == 0 && w.bodies[1].now.at[2] == 0.0, "{:?}", w.played);
}

/// Both at once: a trade, neither before the other for being told first.
#[test]
fn two_blows_at_once_hurt_both() {
    let mut w = World::new([SET, SET]);
    w.press(0, VS_BUTTON_STRIKE);
    w.press(1, VS_BUTTON_STRIKE);
    (0..40).for_each(|_| w.pass());
    assert_eq!((w.bodies[0].out.life, w.bodies[1].out.life), (LIFE - 100.0, LIFE - 100.0));
}

/// What the host does to one by itself counts as any blow: its guard, its life, how it is sent off.
#[test]
fn the_host_s_own_blow_is_answered_too() {
    let mut w = World::new([SET, SET]);
    let beam = |w: &mut World, points: f32, react: u32| {
        let b = &mut w.bodies[1].now;
        (b.wound, b.wound_by, b.wound_react, b.wound_push, b.wound_way) = (points, 1, react, 20.0, [0.0, 1.0, 0.0]);
    };
    beam(&mut w, 250.0, VS_REACT_LAUNCH);
    w.pass();
    assert_eq!((w.bodies[1].out.life, w.bodies[0].out.dealt, w.bodies[1].clip.as_str()), (LIFE - 250.0, 250.0, "sent"));
    (0..400).for_each(|_| w.pass());
    w.bodies[1].now.held = VS_BUTTON_GUARD;
    (0..10).for_each(|_| w.pass());
    beam(&mut w, 100.0, VS_REACT_STAGGER);
    w.pass();
    assert_eq!(w.bodies[1].out.life, LIFE - 250.0 - 20.0);
}

/// A shot of its own goes through its body, finds the other; a light one does not stop a technique.
#[test]
fn a_shot_finds_the_other() {
    let mut w = World::new([SET, SET]);
    (w.bodies[0].now.ask, w.bodies[1].now.ask) = (1, 1);
    (0..60).for_each(|_| w.pass());
    assert_eq!((w.bodies[0].out.life, w.bodies[1].out.life), (LIFE - 50.0, LIFE - 50.0));
    // Both were still at it, or just done.
    assert!(w.played.iter().filter(|p| p.1 == "shoot").count() == 2);
}

/// Kept as it is by the host (two beams that push each other), neither what it does nor its shot goes on; let go, both do.
#[test]
fn paused_it_and_its_shot_stay_as_they_are() {
    for before in 1..40 {
        let mut w = World::new([SET, SET]);
        w.bodies[0].now.ask = 1;
        (0..before).for_each(|_| w.pass());
        let (clip_s, action, life) = (w.bodies[0].out.clip_s, w.bodies[0].out.action, w.bodies[1].out.life);
        w.bodies[0].now.flags |= VS_ACTOR_PAUSED;
        for _ in 0..200 {
            w.bodies[0].now.pressed = VS_BUTTON_KI;
            w.pass();
            let o = w.bodies[0].out;
            assert_eq!((o.clip_s, o.action, o.velocity, w.bodies[1].out.life), (clip_s, action, [0.0; 3], life), "after {before}");
        }
        w.bodies[0].now.flags &= !VS_ACTOR_PAUSED;
        (0..80).for_each(|_| w.pass());
        assert_eq!((w.bodies[0].out.busy, w.bodies[1].out.life), (0, LIFE - 50.0), "after {before}");
    }
}

/// The player's movesets (local, `VICESOULS_MOVES`), each against each with the runtime's pilots: they strike, guard, are
/// sent off, get up, use their techniques, pay for them; the same fight twice; its cost.
#[test]
fn the_player_s_movesets_fight() {
    let Some(dir) = std::env::var_os("VICESOULS_MOVES") else { return };
    let there = |f: &str| std::path::Path::new(&dir).join(format!("{f}.toml")).is_file();
    let read = |f: &str| std::fs::read_to_string(std::path::Path::new(&dir).join(format!("{f}.toml"))).unwrap();
    let fight = |a: &str, b: &str, levels: [f32; 2], apart: f32, say: bool| {
        let (a, b) = (read(a), read(b));
        let mut w = World::played([&a, &b]);
        w.wall = 60.0;
        w.bodies[1].now.at[1] += apart;
        for (b, l) in w.bodies.iter_mut().zip(levels) {
            (b.now.life, b.now.pilot, b.now.level) = (40_000.0, VS_PILOT_FIGHT, l);
        }
        let (mut hits, mut guarded, mut last, mut most, mut ends, began) = ([0u32; 2], 0, 0u32, 0.0f32, None, std::time::Instant::now());
        let mut techniques = BTreeMap::new();
        for i in 0..180 * 60 {
            w.pass();
            for h in w.hits() {
                assert_ne!(u64::from(h.actor) + 100, h.target, "its own body");
                hits[h.actor as usize - 1] += 1;
                guarded += u32::from(h.flags & VS_HIT_GUARDED != 0);
                last = i;
            }
            for c in w.told.iter().filter(|c| c.kind == VS_COMMAND_TECHNIQUE) {
                *techniques.entry((c.actor, c.value)).or_insert(0) += 1;
            }
            let d = [0, 1, 2].map(|k| w.bodies[0].now.at[k] - w.bodies[1].now.at[k]).iter().map(|c| c * c).sum::<f32>().sqrt();
            most = most.max(d);
            if ends.is_none() && w.bodies.iter().any(|b| b.out.out != 0) {
                ends = Some(i / 60);
            }
        }
        if say {
            let mut clips = BTreeMap::new();
            w.played.iter().for_each(|p| *clips.entry(p.clone()).or_insert(0) += 1);
            println!("{levels:?}: hits {hits:?}, {guarded} guarded, the last at {} s, over at {ends:?} s, at most {most:.0} m apart, lives {:?}, host's techniques {techniques:?}, {:.2} us a pass\n  {clips:?}", last / 60, [w.bodies[0].out.life, w.bodies[1].out.life], began.elapsed().as_micros() as f32 / (180.0 * 60.0));
        }
        (w.hash, hits, ends, [w.bodies[0].out.life, w.bodies[1].out.life])
    };
    for (a, b) in [("base", "base"), ("ssj", "ssj4"), ("ssj2", "ssj3"), ("god", "blue"), ("ui", "mui"), ("base", "vbase"), ("vssj", "vssj2"), ("vgod", "vblue"), ("vevo", "vego"), ("jotaro", "jotaro"), ("base", "jotaro"), ("jotaro", "vbase"), ("dio", "dio"), ("jotaro", "dio"), ("dio", "base"), ("gojo", "gojo"), ("sukuna", "sukuna"), ("gojo", "sukuna"), ("base", "gojo"), ("sukuna", "vbase"), ("jotaro", "gojo")] {
        if !there(a) || !there(b) {
            continue;
        }
        let one = fight(a, b, [0.5, 0.5], 0.0, true);
        assert_eq!(one, fight(a, b, [0.5, 0.5], 0.0, false), "{a} {b}: not the same twice");
        assert!(one.1[0] > 5 && one.1[1] > 5, "{a} {b}: {:?}", one.1);
    }
    // The better pilot wins, each level over the one before: every form, from several distances, on either side.
    let duel = |better: f32, worse: f32| {
        let (mut won, mut of) = (0, 0);
        for f in ["base", "ssj", "ssj2", "ssj3", "ssj4", "vbase", "vssj", "vssj2", "vblue", "gojo", "sukuna"].into_iter().filter(|f| there(f)) {
            let before = won;
            // (Closer than a few metres, every one of these fights is the same.)
            for apart in [4.2, 7.9, 11.6, 15.3, 19.0, 22.7] {
                let (a, b) = (fight(f, f, [better, worse], apart, false).3, fight(f, f, [worse, better], apart, false).3);
                won += u32::from(a[0] > a[1]) + u32::from(b[1] > b[0]);
                of += 2;
            }
            print!("{f} {} of 12, ", won - before);
        }
        println!("{better} against {worse}: {won} of {of}");
        won as f32 / of as f32
    };
    assert!(duel(0.95, 0.1) >= 0.8);
    for (better, worse) in [(0.25, 0.0), (0.5, 0.25), (0.75, 0.5), (1.0, 0.75)] {
        assert!(duel(better, worse) > 0.55);
    }
}

/// Of two pilots as good as each other, neither wins the exchanges of blows for being told first (13/12: the first did, three
/// times out of four: its second wind always came before the other's).
#[test]
fn exchanges_are_won_by_either() {
    let Some(dir) = std::env::var_os("VICESOULS_MOVES") else { return };
    let mut all = [0; 2];
    for f in ["base", "vbase", "jotaro", "dio", "gojo", "sukuna"] {
        let Ok(set) = std::fs::read_to_string(std::path::Path::new(&dir).join(format!("{f}.toml"))) else { continue };
        let mut won = [0; 2];
        for k in 0..240 {
            let mut w = World::played([&set, &set]);
            w.wall = 60.0;
            // (Each begins at its own moment: begun at the same one, their first exchange is one and the same.)
            for _ in 0..k {
                w.pass();
            }
            for b in w.bodies.iter_mut() {
                (b.now.life, b.now.pilot, b.now.level) = (40_000.0, VS_PILOT_FIGHT, 0.4 + 0.0024 * k as f32);
            }
            for _ in 0..300 * 60 {
                if w.bodies.iter().any(|b| b.out.out != 0) {
                    break;
                }
                w.pass();
                trades(&w).iter().filter(|t| t.1 == 1).for_each(|t| won[t.0 as usize - 1] += 1);
            }
        }
        println!("{f}: exchanges won {won:?}");
        all = [all[0] + won[0], all[1] + won[1]];
    }
    assert!(all.iter().all(|n| *n * 5 > (all[0] + all[1]) * 2), "{all:?}");
}

/// What a fight shows of each form: its techniques, by how good the pilot is (the player's movesets, as above).
#[test]
fn a_fight_shows_the_techniques() {
    let Some(dir) = std::env::var_os("VICESOULS_MOVES") else { return };
    let there = |f: &str| std::path::Path::new(&dir).join(format!("{f}.toml")).is_file();
    let read = |f: &str| std::fs::read_to_string(std::path::Path::new(&dir).join(format!("{f}.toml"))).unwrap();
    let field = |line: &str, name: &str| line.split(&format!("{name} = \"")).nth(1).map(|l| l.split('"').next().unwrap().to_owned());
    for level in [0.25, 0.5, 1.0] {
        let (mut all, mut won) = (0, [0; 2]);
        for f in ["base", "ssj", "ssj2", "ssj3", "ssj4", "god", "blue", "ui", "mui", "vbase", "vssj", "vssj2", "vgod", "vblue", "vevo", "vego", "jotaro", "dio", "gojo", "sukuna"].into_iter().filter(|f| there(f)) {
            let set = read(f);
            let slots: Vec<(String, String)> = set.lines().filter(|l| l.contains("slot = ")).filter_map(|l| Some((field(l, "to")?, field(l, "kind")?))).collect();
            let mut shown = BTreeMap::new();
            let (mut over, mut traded) = (Vec::new(), [0; 2]);
            for apart in [0.0, 2.0, 4.0, 6.0, 9.0, 12.0, 15.0, 20.0] {
                let mut w = World::played([&set, &set]);
                w.wall = 60.0;
                w.bodies[1].now.at[1] += apart;
                for b in w.bodies.iter_mut() {
                    (b.now.life, b.now.pilot, b.now.level) = (40_000.0, VS_PILOT_FIGHT, level);
                }
                // Endless is a fight in which nobody touches anybody any more, however long a close one is.
                let (mut i, mut still, mut longest) = (0, 0, 0);
                while i < 300 * 60 && w.bodies.iter().all(|b| b.out.out == 0) {
                    w.pass();
                    i += 1;
                    still = if w.hits().is_empty() { still + 1 } else { 0 };
                    longest = longest.max(still);
                    trades(&w).iter().filter(|t| t.1 == 1).for_each(|t| traded[t.0 as usize - 1] += 1);
                }
                assert!(i < 300 * 60 && longest < 45 * 60, "{longest} steps without a blow, {f}, {apart} m apart at first: a fight without an end, {:?}, their last {:?}", w.bodies.iter().map(|b| (b.out.life, b.now.at)).collect::<Vec<_>>(), &w.played[w.played.len() - 40..]);
                over.push(i / 60);
                for (_, clip) in &w.played {
                    if let Some((to, kind)) = slots.iter().find(|(to, _)| clip == to) {
                        *shown.entry(format!("{kind} {to}")).or_insert(0) += 1;
                    }
                }
            }
            won = [won[0] + traded[0], won[1] + traded[1]];
            all += shown.values().sum::<u32>();
            println!("{level} {f}: over at {over:?} s, {traded:?} exchanges, {shown:?}");
            assert!(level < 1.0 || shown.keys().any(|k| k.starts_with("ultimate")), "{f}: never its last technique");
        }
        // Two as good as each other: either may win an exchange.
        println!("{level}: {all}, exchanges won {won:?}");
        assert!(won.iter().all(|n| *n * 5 > won[0] + won[1]), "{won:?}");
    }
}

/// A hold that can be broken: struck in time, the one held gets out and both step back; too late, it goes to its last blow.
#[test]
fn a_hold_is_broken_in_time_alone() {
    let set = SET
        .replace("victim = \"held\"\n", "victim = \"held\"\nbreaks = 10\nlinks = [{ on = \"broken\", to = \"apart\" }]\n")
        .replace("start = [\n", "start = [\n  { on = \"broken\", to = \"apart\" },\n")
        + "[action.apart]\nclip = \"apart\"\nframes = 20\npath = [[0, 0.0, 0.0], [20, 0.0, -1.0]]\n";
    for (wait, gets_out) in [(0, true), (6, true), (14, false)] {
        let mut w = World::new([&set, &set]);
        w.press(0, VS_BUTTON_DODGE);
        let mut held = 0;
        for _ in 0..300 {
            if w.bodies[1].out.thrown == 2 {
                held += 1;
                if held == wait + 1 {
                    w.press(1, VS_BUTTON_STRIKE);
                }
            }
            w.pass();
        }
        let both = [1, 2].map(|i| w.played.contains(&(i, "apart".into())));
        assert_eq!(both, [gets_out; 2], "{wait}: {:?}", w.played);
        assert_eq!(w.bodies[1].out.life, if gets_out { LIFE - 10.0 } else { LIFE - 310.0 }, "{wait}");
        assert!(w.bodies.iter().all(|b| b.out.busy == 0), "{wait}");
    }
}

/// Bound, it stays where it is and does nothing until its time is over; a blow wakes it before.
#[test]
fn bound_it_waits_for_its_time_or_the_next_blow() {
    let own = SET.replacen("start = [", "start = [{ on = \"struck\", react = \"bind\", to = \"bound\" }, ", 1) + "[action.bound]\nclip = \"bound\"\nframes = 60\n";
    let binds = SET.replace("reach = 1.2, react = \"stagger\", stop", "reach = 1.2, react = \"bind\", stop");
    let mut w = World::new([&binds, &own]);
    w.press(0, VS_BUTTON_STRIKE);
    (0..30).for_each(|_| w.pass());
    let at = w.bodies[1].now.at;
    assert_eq!(w.bodies[1].clip, "bound");
    w.press(1, VS_BUTTON_STRIKE);
    (0..20).for_each(|_| w.pass());
    assert_eq!((w.bodies[1].clip.as_str(), w.bodies[1].now.at), ("bound", at));
    (0..40).for_each(|_| w.pass());
    assert_eq!(w.bodies[1].out.busy, 0);
    let mut w = World::new([&binds, &own]);
    w.press(0, VS_BUTTON_STRIKE);
    (0..24).for_each(|_| w.pass());
    w.bodies[1].now.wound = 50.0;
    w.bodies[1].now.wound_by = 1;
    (0..4).for_each(|_| w.pass());
    assert_eq!(w.bodies[1].clip, "hurt");
}

/// `SET`, whose jab met by another's begins an exchange of blows.
fn trading() -> String {
    SET.replace("[action.jab]\n", "[action.jab]\ntrades = true\n")
        + r#"
[trade]
first = "trade_a"
other = "trade_b"
win = "trade_win"
lose = "trade_lose"
[action.trade_a]
clip = "trade_a"
frames = 30
loop = true
commits = true
links = [{ on = "after", after = 2000, to = "lowers" }]
[action.trade_b]
clip = "trade_b"
frames = 30
loop = true
commits = true
links = [{ on = "after", after = 2000, to = "lowers" }]
[action.trade_win]
clip = "trade_win"
frames = 24
commits = true
face = "target"
events = [{ at = 8, do = "strike", blow = ["kick"] }, { at = 12, do = "rest" }]
[action.trade_lose]
clip = "trade_lose"
frames = 12
flung = true
falls = 10.0
links = [{ on = "end", to = "sent" }]
"#
}

/// What an exchange said at this pass, to whom.
fn trades(w: &World) -> Vec<(u32, u32, f32)> {
    w.told.iter().filter(|c| c.kind == VS_COMMAND_TRADE).map(|c| (c.actor, c.extra, c.amount)).collect()
}

/// Both strike at once; one of them goes on pressing. Whichever it is, it wins; the other goes off.
#[test]
fn two_blows_at_once_are_an_exchange_won_by_who_presses_more() {
    let set = trading();
    for best in 0..2 {
        let mut w = World::new([&set, &set]);
        // Not in the same frame: a few apart are enough.
        w.press(best, VS_BUTTON_STRIKE);
        (0..3).for_each(|_| w.pass());
        w.press(1 - best, VS_BUTTON_STRIKE);
        let (mut said, mut hits) = (Vec::new(), Vec::new());
        for n in 0..600 {
            if n % 8 == 0 {
                w.press(best, VS_BUTTON_STRIKE);
            }
            if n % 30 == 0 {
                w.press(1 - best, VS_BUTTON_STRIKE);
            }
            w.pass();
            said.extend(trades(&w));
            hits.extend(w.hits());
            if n == 60 {
                let apart = w.bodies[1].now.at[1] - w.bodies[0].now.at[1];
                assert!((apart - 1.0).abs() < 0.05, "{apart} m between them");
                assert_eq!((w.bodies[0].clip.as_str(), w.bodies[1].clip.as_str()), ("trade_a", "trade_b"));
            }
            if !hits.is_empty() {
                break;
            }
        }
        let (won, lost) = (best as u32 + 1, 2 - best as u32);
        assert!(said.iter().any(|s| (s.0, s.1) == (won, 1)) && said.iter().any(|s| (s.0, s.1) == (lost, 2)), "{:?}", said.last());
        assert!(said.windows(2).step_by(2).all(|p| (p[0].2 + p[1].2 - 1.0).abs() < 1e-5), "the two shares are one");
        // The only blow of it: the kick that wins, on the one who has lost.
        assert_eq!(hits.iter().map(|h| (h.actor, h.target, h.amount, h.flags)).collect::<Vec<_>>(), [(won, u64::from(lost) + 100, 300.0, VS_HIT_ACTOR)]);
        assert_eq!(w.bodies[2 - won as usize].clip, "trade_lose");
        (0..20).for_each(|_| w.pass());
        assert_eq!(w.bodies[2 - won as usize].clip, "sent");
    }
}

/// Nobody presses: it ends all the same. One of the two is called away: the other is free again. No second one at once.
#[test]
fn an_exchange_never_lasts_for_ever() {
    let set = trading();
    let starts = || {
        let mut w = World::new([&set, &set]);
        w.press(0, VS_BUTTON_STRIKE);
        w.press(1, VS_BUTTON_STRIKE);
        (0..30).for_each(|_| w.pass());
        assert_eq!((w.bodies[0].clip.as_str(), w.bodies[1].clip.as_str()), ("trade_a", "trade_b"));
        w
    };
    let mut w = starts();
    let ended = (0..600).position(|_| {
        w.pass();
        !w.hits().is_empty()
    });
    assert!(ended.is_some_and(|n| n > 120), "{ended:?}");
    let mut w = starts();
    w.bodies[0].now.flags |= VS_ACTOR_BROKEN;
    let mut said = Vec::new();
    for _ in 0..3 {
        w.pass();
        said.extend(trades(&w));
        w.bodies[0].now.flags &= !VS_ACTOR_BROKEN;
    }
    assert!(said.contains(&(2, 3, 0.5)), "{said:?}");
    assert_eq!((w.bodies[0].out.busy, w.bodies[1].out.busy), (0, 0));
    // Their next blows are only blows.
    w.press(0, VS_BUTTON_STRIKE);
    w.press(1, VS_BUTTON_STRIKE);
    (0..40).for_each(|_| w.pass());
    assert!(w.bodies.iter().all(|b| b.out.life == LIFE - 100.0), "{:?}", w.played);
}

#[test]
fn an_exchange_that_cannot_be_is_refused() {
    let set = trading();
    for (was, now) in [("win = \"trade_win\"", "win = \"nothing\""), ("lose = \"trade_lose\"", "lose = \"trade_win\""), ("first = \"trade_a\"", "first = \"jab\"")] {
        let bad = set.replace(was, now);
        assert!(ViceSoulsRuntime::moveset::Moveset::read(&bad).is_err(), "{now}");
    }
}

/// Sent further than one can lock on from, both by themselves: they come back to each other.
#[test]
fn however_far_apart_they_find_each_other_again() {
    let Some(dir) = std::env::var_os("VICESOULS_MOVES") else { return };
    let set = std::fs::read_to_string(std::path::Path::new(&dir).join("base.toml")).unwrap();
    for apart in [70.0, 120.0, 200.0] {
        let mut w = World::new([&set, &set]);
        w.bodies[1].now.at[1] += apart;
        for b in w.bodies.iter_mut() {
            (b.now.life, b.now.pilot, b.now.level) = (40_000.0, VS_PILOT_FIGHT, 0.5);
        }
        let met = (0..60 * 60).position(|_| {
            w.pass();
            w.hits().iter().any(|h| h.value == 0)
        });
        assert!(met.is_some(), "{apart} m: {:?}", w.bodies.iter().map(|b| b.now.at).collect::<Vec<_>>());
        println!("{apart} m: a blow after {} s", met.unwrap() / 60);
    }
}

/// [`SET`] with a Stand's blow, a way to stop time, knives that hang in it.
fn with_stand() -> String {
    SET.replace(
        "technique = [{ slot = 0, name = \"Shot\", kind = \"special\", to = \"shoot\" }]",
        "technique = [{ slot = 0, name = \"Shot\", kind = \"special\", to = \"shoot\" }, { slot = 1, name = \"Time\", kind = \"special\", to = \"time\" }, { slot = 2, name = \"Fist\", kind = \"special\", to = \"fist\" }, { slot = 3, name = \"Knife\", kind = \"special\", to = \"knife\" }]",
    )
    .replace("[shot]\n", "[shot]\nknife = { damage = 70, speed = 30.0, life = 3.0, push = 5, radius = 0.1, hangs = 1.0 }\n")
    .replace("[blow]\n", "[blow]\nfist = { damage = 80, push = 2, reach = 1.0, react = \"stagger\", other = true }\n")
        + r#"
[action.time]
clip = "time"
frames = 10
commits = true
events = [{ at = 5, do = "stop", seconds = 2.0 }]
[action.knife]
clip = "knife"
frames = 10
face = "aim"
events = [{ at = 3, do = "fire", hand = "right", shot = ["knife"] }]
[action.fist]
clip = "fist"
frames = 12
face = "target"
seek = true
events = [{ at = 4, do = "strike", blow = ["fist"] }, { at = 8, do = "rest" }]
"#
}

#[test]
fn time_stands_still_for_the_other_and_what_was_done_meanwhile_reaches_it_at_once() {
    let set = with_stand();
    let mut w = World::new([&set, &set]);
    // The other is at it: its shot has left, it goes on with what it does.
    w.bodies[1].now.ask = 1;
    (0..8).for_each(|_| w.pass());
    // Out of the way of that shot; then he stops time.
    w.bodies[0].now.at[0] = 1.5;
    w.bodies[0].now.ask = 2;
    let (mut began, mut over, mut hits, mut held, mut n) = (None, None, Vec::new(), None, 0);
    while over.is_none() && n < 400 {
        w.pass();
        n += 1;
        for c in &w.told {
            match c.kind {
                VS_COMMAND_STOP if c.amount == 1.0 => began = Some((n, c.push)),
                VS_COMMAND_STOP => over = Some(n),
                VS_COMMAND_HIT if c.actor == 1 => hits.push(*c),
                _ => {}
            }
        }
        if let Some((at, _)) = began
            && over.is_none()
        {
            assert_eq!((w.bodies[0].out.stopped, w.bodies[1].out.stopped, w.bodies[1].out.life), (1, 2, LIFE), "nothing is taken yet");
            assert_eq!(w.bodies[1].out.velocity, [0.0; 3]);
            let now = (w.bodies[1].out.clip_s, w.bodies[1].out.action);
            assert_eq!(*held.get_or_insert(now), now, "what it does stands still");
            // He strikes it twice meanwhile: a blow, then the one that sends off.
            if n == at + 10 {
                w.press(0, VS_BUTTON_STRIKE);
            }
            if n == at + 50 {
                w.press(0, VS_BUTTON_KI);
            }
        }
    }
    let (began, over) = (began.expect("it began"), over.expect("it ended"));
    assert_eq!((began.1, over - began.0), (2.0, 120));
    assert_eq!(hits.iter().map(|h| (h.amount, h.flags, h.extra)).collect::<Vec<_>>(), [(100.0, VS_HIT_ACTOR | VS_HIT_KEPT, VS_REACT_STAGGER), (300.0, VS_HIT_ACTOR | VS_HIT_KEPT, VS_REACT_LAUNCH), (400.0, VS_HIT_ACTOR, VS_REACT_LAUNCH)]);
    assert_eq!((w.bodies[1].out.life, w.bodies[1].out.thrown, w.bodies[1].clip.as_str()), (LIFE - 400.0, 1, "sent"));
    (0..300).for_each(|_| w.pass());
    assert_eq!((w.bodies[0].out.stopped, w.bodies[1].out.stopped, w.bodies[1].out.busy), (0, 0, 0), "its body is its own again");
}

/// Whoever stopped it struck down by the host, gone or made whole: time goes on at once.
#[test]
fn no_time_stays_stopped_without_its_owner() {
    let set = with_stand();
    for flag in [VS_ACTOR_BROKEN, 0] {
        let mut w = World::new([&set, &set]);
        w.bodies[0].now.ask = 2;
        (0..20).for_each(|_| w.pass());
        assert_eq!(w.bodies[1].out.stopped, 2);
        if flag != 0 {
            w.bodies[0].now.flags |= flag;
        } else {
            (w.bodies[0].now.wound, w.bodies[0].now.wound_by) = (2.0 * LIFE, 2);
        }
        (0..2).for_each(|_| w.pass());
        assert_eq!(w.bodies[1].out.stopped, 0, "{flag}");
    }
}

#[test]
fn knives_hang_before_it_until_time_goes_on() {
    let set = with_stand();
    let mut w = World::new([&set, &set]);
    w.bodies[0].now.ask = 2;
    (0..12).for_each(|_| w.pass());
    w.bodies[0].now.ask = 4;
    let mut hits = Vec::new();
    for _ in 0..100 {
        w.pass();
        hits.extend(w.hits());
    }
    assert!(hits.is_empty() && w.bodies[1].out.stopped == 2);
    for _ in 0..30 {
        w.pass();
        hits.extend(w.hits());
    }
    assert_eq!(hits.iter().map(|h| (h.amount, h.flags)).collect::<Vec<_>>(), [(70.0, VS_HIT_ACTOR)]);
}

/// Its Stand ahead of it: its blow reaches from there, and what strikes the Stand strikes it, once.
#[test]
fn a_stand_strikes_and_is_struck_for_its_user() {
    let set = with_stand();
    let mut w = World::new([&set, &set]);
    w.bodies[0].now.ask = 3;
    (0..20).for_each(|_| w.pass());
    assert_eq!(w.bodies[1].out.life, LIFE, "three metres away, without a Stand");
    (w.bodies[0].now.other, w.bodies[0].now.other_radius) = ([0.0, 0.7, 0.0], 0.35);
    w.bodies[0].now.ask = 3;
    let mut hits = Vec::new();
    for _ in 0..20 {
        w.pass();
        hits.extend(w.hits());
    }
    assert_eq!(hits.iter().map(|h| (h.target, h.amount)).collect::<Vec<_>>(), [(102, 80.0)]);
    // The other's kick goes to its user, finds the Stand first.
    let mut w = World::new([&set, &set]);
    (w.bodies[0].now.other, w.bodies[0].now.other_radius) = ([0.0, 0.4, 0.0], 0.35);
    w.bodies[1].now.ask = 1;
    let mut hits = Vec::new();
    for _ in 0..60 {
        w.pass();
        hits.extend(w.hits());
    }
    assert_eq!(hits.iter().map(|h| (h.target, h.amount)).collect::<Vec<_>>(), [(101, 50.0)]);
    assert!(hits[0].at[1] > 0.3, "on the Stand: {:?}", hits[0].at);
}

/// The pictures a second change nothing to it: 30, 60, 120, 144, and passes of any length.
fn rates() -> [(&'static str, Vec<u64>); 5] {
    [("60", vec![STEP_NS]), ("30", vec![STEP_NS * 2]), ("120", vec![STEP_NS / 2]), ("144", vec![6_944_444]), ("uneven", vec![9_000_000, 31_000_000, 14_000_000, 47_000_000, 16_000_000])]
}

#[test]
fn time_stopped_lasts_as_long_at_any_rate() {
    let set = with_stand();
    for (name, rate) in rates() {
        let mut w = World::new([&set, &set]);
        w.rate = rate;
        w.bodies[0].now.at[1] = 0.0;
        w.bodies[0].now.ask = 2;
        let (mut at, mut began, mut over, mut struck, mut hits) = (0u64, None, None, false, Vec::new());
        while at < 5_000_000_000 {
            at += w.rate[w.passes % w.rate.len()];
            w.pass();
            for c in w.told.iter().filter(|c| c.kind == VS_COMMAND_STOP) {
                if c.amount == 1.0 { began = Some(at) } else { over = Some(at) }
            }
            if let (Some(b), false) = (began, struck)
                && at > b + 300_000_000
            {
                struck = true;
                w.press(0, VS_BUTTON_STRIKE);
            }
            if began.is_some() && over.is_none() {
                assert_eq!((w.bodies[1].out.stopped, w.bodies[1].out.life), (2, LIFE), "{name}");
            }
            hits.extend(w.hits().iter().map(|h| (h.amount, h.flags & VS_HIT_KEPT != 0)));
        }
        let lasted = (over.unwrap() - began.unwrap()) as f32 / 1.0e9;
        assert!((lasted - 2.0).abs() < 0.06, "{name}: {lasted} s");
        assert_eq!(hits, [(100.0, true), (100.0, false)], "{name}");
        assert_eq!((w.bodies[1].out.stopped, w.bodies[1].out.life), (0, LIFE - 100.0), "{name}");
    }
}

/// The player's movesets at those rates: every technique that needs nobody's help is done, and time always goes on again.
#[test]
fn the_player_s_movesets_at_any_rate() {
    let Some(dir) = std::env::var_os("VICESOULS_MOVES") else { return };
    for f in ["base", "vbase", "jotaro", "dio", "gojo", "sukuna"] {
        let Ok(set) = std::fs::read_to_string(std::path::Path::new(&dir).join(format!("{f}.toml"))) else { continue };
        for (name, rate) in rates() {
            let mut w = World::played([&set, &set]);
            w.wall = 60.0;
            w.rate = rate;
            for b in w.bodies.iter_mut() {
                (b.now.life, b.now.pilot, b.now.level) = (40_000.0, VS_PILOT_FIGHT, 0.75);
            }
            let (mut at, mut hits, mut stops, mut longest, mut since) = (0u64, 0, 0, 0u64, 0u64);
            while at < 120_000_000_000 {
                let dt = w.rate[w.passes % w.rate.len()];
                at += dt;
                w.pass();
                hits += w.hits().len();
                stops += w.told.iter().filter(|c| c.kind == VS_COMMAND_STOP && c.amount == 1.0).count();
                since = if w.bodies.iter().any(|b| b.out.stopped != 0) { since + dt } else { 0 };
                longest = longest.max(since);
            }
            println!("{f} at {name}: {hits} hits, {stops} times stopped, {:.2} s at most, lives {:?}", longest as f32 / 1.0e9, [w.bodies[0].out.life, w.bodies[1].out.life]);
            assert!(hits > 20 && longest < 12_000_000_000, "{f} at {name}");
        }
    }
}
