//! The runtime through its C ABI, as the host sees it: refusals, a KI BLAST whole, the same run twice, odd rates, cost.
#![allow(non_snake_case)]
use ViceSoulsRuntime::abi::*;
use ViceSoulsRuntime::{sim::STEP_NS, vs_api_version, vs_create, vs_destroy, vs_load, vs_name, vs_perf, vs_spend, vs_step, vs_techniques};
use core::ffi::c_void;

fn create() -> VsCreate {
    VsCreate {
        size: size_of::<VsCreate>() as u32,
        api_version: vs_api_version(),
        input_size: size_of::<VsInput>() as u32,
        output_size: size_of::<VsOutput>() as u32,
        log: None,
        log_user: core::ptr::null_mut(),
    }
}

struct Run(*mut c_void);
impl Run {
    fn new() -> Run {
        let mut i = core::ptr::null_mut();
        assert_eq!(unsafe { vs_create(&create(), &mut i) }, VS_OK);
        Run(i)
    }
    fn load(&self, set: u32, text: &str) -> i32 {
        unsafe { vs_load(self.0, set, text.as_ptr(), text.len()) }
    }
    fn name(&self, kind: u32, index: u32) -> String {
        let (mut p, mut n) = (core::ptr::null(), 0);
        assert_eq!(unsafe { vs_name(self.0, 1, kind, index, &mut p, &mut n) }, VS_OK);
        String::from_utf8(unsafe { std::slice::from_raw_parts(p, n) }.to_vec()).unwrap()
    }
    fn step(&self, dt: u64, actors: &[VsActorIn], contacts: &[VsContact], targets: &[VsTarget]) -> Out {
        let input = VsInput {
            size: size_of::<VsInput>() as u32,
            actor_count: actors.len() as u32,
            actors: actors.as_ptr(),
            contact_count: contacts.len() as u32,
            contacts: contacts.as_ptr(),
            target_count: targets.len() as u32,
            targets: targets.as_ptr(),
        };
        let mut out = core::ptr::null();
        assert_eq!(unsafe { vs_step(self.0, dt, &input, &mut out) }, VS_OK);
        let o = unsafe { &*out };
        fn many<T: Clone>(p: *const T, n: u32) -> Vec<T> {
            if n == 0 { vec![] } else { unsafe { std::slice::from_raw_parts(p, n as usize) }.to_vec() }
        }
        Out { hash: o.state_hash, commands: many(o.commands, o.command_count), balls: many(o.projectiles, o.projectile_count), actors: many(o.actors, o.actor_count) }
    }
}
struct Out {
    hash: u64,
    commands: Vec<VsCommand>,
    balls: Vec<VsProjectile>,
    actors: Vec<VsActorOut>,
}
impl Drop for Run {
    fn drop(&mut self) {
        assert_eq!(unsafe { vs_destroy(self.0) }, VS_OK);
    }
}

const KI: u32 = VS_BUTTON_KI;
const STRIKE: u32 = VS_BUTTON_STRIKE;

/// A small moveset of its own (no game's numbers).
const SET: &str = r#"
schema = 1
start = [
  { on = "tap", button = "ki", to = "r" },
  { on = "hold", button = "ki", to = "up" },
  { on = "held", button = "volley", to = "v" },
  { on = "tap", button = "strike", to = "one" },
]
[rules]
hold_frames = 12
buffer_frames = 15
seek = 9.0
combo_from = 2
combo_step = 0.1
combo_floor = 0.5
[shot]
small = { damage = 100, speed = 60.0, life = 2.0, turn = 50, push = 5, radius = 0.3 }
big = { damage = 500, speed = 60.0, life = 2.0 }
[blow]
jab = { damage = 100, push = 2, reach = 1.2, react = "stagger", stop_frames = 3 }
last = { damage = 300, push = 20, reach = 1.2, react = "launch", stop_frames = 6 }
[action.r]
clip = "right"
frames = 10
row = true
face = "aim"
events = [{ at = 6, do = "fire", hand = "right", shot = ["small"] }]
links = [{ on = "tap", button = "ki", to = "l", after = 8, until_row = 3 }]
[action.l]
clip = "left"
frames = 10
row = true
events = [{ at = 5, do = "fire", hand = "left", shot = ["small"] }]
links = [{ on = "tap", button = "ki", to = "r", after = 8, until_row = 3 }]
[action.v]
clip = "right"
frames = 10
events = [{ at = 6, do = "fire", hand = "both", shot = ["small"] }]
links = [{ on = "held", button = "volley", to = "v", after = 10 }]
[action.up]
clip = "raise"
frames = 20
loop = true
charge = 60
links = [{ on = "free", button = "ki", to = "throw" }]
[action.throw]
clip = "throw"
frames = 20
levels = [0.5]
events = [{ at = 5, do = "fire", hand = "both", shot = ["small", "big"] }]
[action.one]
clip = "jab"
frames = 20
face = "target"
seek = true
lunge = 18.0
wait = { at = 3, most = 60 }
events = [{ at = 4, do = "strike", blow = ["jab"] }, { at = 8, do = "rest" }]
links = [{ on = "press", button = "strike", to = "two", after = 10, landed = true }]
[action.two]
clip = "kick"
frames = 20
face = "target"
seek = true
events = [{ at = 4, do = "strike", blow = ["last"] }, { at = 8, do = "rest" }]
"#;

fn goku(held: u32) -> VsActorIn {
    VsActorIn { id: 1, set: 1, held, hands: [[0.3, 0.6, 1.2], [-0.3, 0.6, 1.2]], aim: [0.0, 2.0, 0.0], facing: [0.0, 1.0, 0.0], ..Default::default() }
}
fn man(id: u64, at: [f32; 3]) -> VsTarget {
    VsTarget { id, flags: VS_TARGET_BODY, radius: 0.35, at, facing: [0.0, -1.0, 0.0], ..Default::default() }
}
fn ready() -> Run {
    let r = Run::new();
    assert_eq!(r.load(1, SET), VS_OK);
    r
}

#[test]
fn what_does_not_fit_is_refused() {
    let mut i = core::ptr::null_mut();
    unsafe {
        assert_eq!(vs_create(core::ptr::null(), &mut i), VS_BAD_ARGUMENT);
        assert_eq!(vs_create(&VsCreate { size: 8, ..create() }, &mut i), VS_BAD_SIZE);
        assert_eq!(vs_create(&VsCreate { api_version: 99, ..create() }, &mut i), VS_BAD_VERSION);
        assert_eq!(vs_create(&VsCreate { input_size: 4, ..create() }, &mut i), VS_BAD_SIZE);
        assert!(i.is_null());
    }
    let r = Run::new();
    let mut out = core::ptr::null();
    let none = VsInput { size: size_of::<VsInput>() as u32, actor_count: 0, actors: core::ptr::null(), contact_count: 0, contacts: core::ptr::null(), target_count: 0, targets: core::ptr::null() };
    unsafe {
        assert_eq!(vs_step(r.0, 0, &none, &mut out), VS_OK);
        assert_eq!(vs_step(r.0, 0, &VsInput { size: 1, ..none }, &mut out), VS_BAD_SIZE);
        assert_eq!(vs_step(r.0, 0, &VsInput { actor_count: 1, ..none }, &mut out), VS_BAD_ARGUMENT);
        assert_eq!(vs_step(r.0, 0, &VsInput { target_count: 1, ..none }, &mut out), VS_BAD_ARGUMENT);
        assert_eq!(vs_step(r.0, 0, &VsInput { actor_count: 1 << 30, actors: &goku(0), ..none }, &mut out), VS_BAD_ARGUMENT);
        assert!(out.is_null());
        assert_eq!(vs_step(core::ptr::null_mut(), 0, &none, &mut out), VS_BAD_ARGUMENT);
    }
}

#[test]
fn a_moveset_gone_wrong_is_refused_and_nothing_is_lost() {
    let r = ready();
    for bad in [
        "", "schema = 2", "not toml [", &SET.replace("to = \"two\"", "to = \"nowhere\""), &SET.replace("shot = [\"small\"]", "shot = []"), &SET.replace("speed = 60.0", "speed = -1.0"),
        &SET.replace("react = \"launch\"", "react = \"dance\""), &SET.replace("links = [{ on = \"free\", button = \"ki\", to = \"throw\" }]", ""),
    ] {
        assert_eq!(r.load(1, bad), VS_BAD_DATA, "{bad:.60}");
    }
    assert_eq!(unsafe { vs_load(r.0, 1, [0xFFu8, 0xFE].as_ptr(), 2) }, VS_BAD_DATA);
    // The one read before is still there.
    assert_eq!(r.name(0, 0), "left");
    assert_eq!(r.name(1, 1), "small");
}

/// What a run of passes of 1/60 s says: (pass, command).
fn play(r: &Run, passes: u64, held: impl Fn(u64) -> u32, targets: &[VsTarget]) -> Vec<(u64, VsCommand)> {
    play_as(r, passes, held, targets, 0)
}
fn play_as(r: &Run, passes: u64, held: impl Fn(u64) -> u32, targets: &[VsTarget], flags: u32) -> Vec<(u64, VsCommand)> {
    let (mut out, mut before) = (vec![], 0);
    let mut at = [0.0f32; 3];
    for n in 0..passes {
        let h = held(n);
        let o = r.step(STEP_NS, &[VsActorIn { pressed: h & !before, at, flags, ..goku(h) }], &[], targets);
        before = h;
        if let Some(a) = o.actors.first() {
            (0..3).for_each(|k| at[k] += a.velocity[k] / 60.0);
        }
        out.extend(o.commands.into_iter().map(|c| (n, c)));
    }
    out
}
fn clips(r: &Run, all: &[(u64, VsCommand)]) -> Vec<String> {
    all.iter().filter(|c| c.1.kind == VS_COMMAND_PLAY).map(|c| r.name(0, c.1.value)).collect()
}

#[test]
fn taps_shoot_one_hand_then_the_other_and_stop_at_the_row_s_end() {
    let r = ready();
    // A tap every 8 passes, far more than the row takes.
    let all = play(&r, 60, |n| if n % 8 < 3 && n < 40 { KI } else { 0 }, &[]);
    let shots: Vec<(f32, f32)> = all.iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).map(|c| (c.1.amount, c.1.at[0])).collect();
    assert_eq!(shots[..3], [(0.0, 0.3), (1.0, -0.3), (0.0, 0.3)]);
    assert_eq!(clips(&r, &all)[..3], ["right", "left", "right"]);
    // The row over, he is free before the next one begins.
    let over = all.iter().position(|c| c.1.kind == VS_COMMAND_OVER).unwrap();
    assert_eq!(all[..over].iter().filter(|c| c.1.kind == VS_COMMAND_PLAY).count(), 3);
}

#[test]
fn held_it_charges_and_the_charge_chooses_the_shot() {
    for (held, shot) in [(20, "small"), (70, "big")] {
        let r = ready();
        let all = play(&r, 140, |n| if n < held { KI } else { 0 }, &[]);
        assert_eq!(clips(&r, &all), ["raise", "throw"], "{held}");
        let fired: Vec<String> = all.iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).map(|c| r.name(1, c.1.extra)).collect();
        assert_eq!(fired, [shot], "{held}");
    }
}

#[test]
fn held_the_volley_goes_on_and_stops_when_let_go() {
    let r = ready();
    let all = play(&r, 120, |n| if n < 60 { VS_BUTTON_VOLLEY } else { 0 }, &[]);
    let n = all.iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).count();
    assert!((6..=7).contains(&n), "{n}");
    assert_eq!(all.iter().filter(|c| c.1.kind == VS_COMMAND_OVER).count(), 1);
}

#[test]
fn he_runs_at_his_target_and_the_next_blow_waits_for_the_first_to_land() {
    let r = ready();
    let him = [man(7, [0.0, 6.0, 0.0])];
    let all = play(&r, 120, |n| if n % 12 < 3 { STRIKE } else { 0 }, &him);
    let hits: Vec<(u32, f32, f32)> = all.iter().filter(|c| c.1.kind == VS_COMMAND_HIT).map(|c| (c.1.extra, c.1.amount, c.1.push)).collect();
    // The second blow of a combo takes a tenth less here.
    assert_eq!(hits[..2], [(VS_REACT_STAGGER, 100.0, 2.0), (VS_REACT_LAUNCH, 270.0, 20.0)]);
    assert!(all.iter().filter(|c| c.1.kind == VS_COMMAND_HIT).all(|c| c.1.target == 7 && c.1.way == [0.0, 1.0, 0.0]));
    // Nobody there: the first blow again and again, never the second.
    let r = ready();
    assert!(clips(&r, &play(&r, 120, |n| if n % 12 < 3 { STRIKE } else { 0 }, &[])).iter().all(|c| c == "jab"));
}

#[test]
fn a_shot_finds_the_one_aimed_at_and_hits_once() {
    let r = ready();
    let him = [man(7, [0.6, 30.0, 1.2]), man(8, [0.0, -5.0, 1.2])];
    let all = play(&r, 90, |n| if n < 3 { KI } else { 0 }, &him);
    let hits: Vec<&VsCommand> = all.iter().filter(|c| c.1.kind == VS_COMMAND_HIT).map(|c| &c.1).collect();
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].target, hits[0].amount, hits[0].push), (7, 100.0, 5.0));
    assert!(!all.iter().any(|c| c.1.kind == VS_COMMAND_SPENT));
}

#[test]
fn taken_from_him_or_in_another_moveset_it_is_over_at_once() {
    let r = ready();
    assert_eq!(r.load(2, SET), VS_OK);
    for change in [VsActorIn { flags: VS_ACTOR_BROKEN, ..goku(0) }, VsActorIn { set: 2, ..goku(0) }] {
        r.step(STEP_NS, &[VsActorIn { pressed: KI, ..goku(0) }], &[], &[]);
        assert_eq!(r.step(STEP_NS, &[goku(0)], &[], &[]).actors[0].busy, 1);
        let o = r.step(STEP_NS, &[change], &[], &[]);
        assert_eq!((o.commands.len(), o.commands[0].kind, o.actors[0].busy), (1, VS_COMMAND_OVER, 0));
        r.step(STEP_NS, &[goku(0)], &[], &[]);
    }
    // A moveset that is not there: nothing happens.
    let o = r.step(STEP_NS, &[VsActorIn { set: 9, pressed: KI, ..goku(KI) }], &[], &[]);
    assert!(o.commands.is_empty());
}

/// The small moveset with an energy (no game's numbers): a shot costs 100 of 1 000, the big one 400.
fn tired() -> String {
    SET.replace("[rules]", "[energy]\nmost = 1000\nstart = 250\ncharge = 1000\nregen = 60\nregen_limit = 400\nstocks_most = 3\nstocks_start = 1\nstocks_gain = 0.1\npower_charge_s = 1.0\npower_s = 2.0\n[rules]")
        .replace("small = { ", "small = { cost = 100, ")
        .replace("big = { ", "big = { cost = 400, ")
        .replace("jab = { ", "jab = { gain = 50, ")
        .replace("start = [", "start = [\n  { on = \"held\", button = \"charge\", to = \"focus\" },")
        + "[action.focus]\nclip = \"focus\"\nframes = 10\nloop = true\nrecharge = true\nlinks = [{ on = \"free\", button = \"charge\", to = \"rise\" }]\n[action.rise]\nclip = \"rise\"\nframes = 10\n"
}
fn has(r: &Run) -> VsActorOut {
    r.step(0, &[goku(0)], &[], &[]).actors[0]
}

#[test]
fn what_costs_too_much_does_not_begin_and_a_volley_stops() {
    let r = Run::new();
    assert_eq!(r.load(1, &tired()), VS_OK);
    // 250: two shots of 100, then none, though what comes back by itself would soon pay another: the button is still held.
    let all = play(&r, 100, |_| VS_BUTTON_VOLLEY, &[]);
    let shots = all.iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).count();
    let refused: Vec<(u32, f32)> = all.iter().filter(|c| c.1.kind == VS_COMMAND_REFUSED).map(|c| (c.1.value, c.1.amount)).collect();
    assert_eq!((shots, &refused[..]), (2, &[(VS_BUTTON_VOLLEY, 100.0)][..]), "said once while it is held");
    assert!(has(&r).energy >= 100.0 && has(&r).busy == 0);
    // Let go and held again: it shoots.
    play(&r, 2, |_| 0, &[]);
    assert_eq!(play(&r, 12, |_| VS_BUTTON_VOLLEY, &[]).iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).count(), 1);
    // Nothing asked, it comes back by itself as far as its limit, not past it.
    play(&r, 600, |_| 0, &[]);
    assert!((has(&r).energy - 400.0).abs() < 1.1, "{}", has(&r).energy);
    // The charged shot it cannot pay whole leaves as the one it can.
    assert!(unsafe { vs_spend(r.0, 1, 100.0, 0.0, 0) } == VS_OK);
    let all = play(&r, 100, |n| if n < 50 { KI } else { 0 }, &[]);
    assert_eq!(all.iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).map(|c| r.name(1, c.1.extra)).collect::<Vec<_>>(), ["small"]);
    // Tireless, nothing is taken.
    let before = has(&r).energy;
    for n in 0..60 {
        r.step(STEP_NS, &[VsActorIn { flags: VS_ACTOR_TIRELESS, pressed: if n == 0 { KI } else { 0 }, ..goku(0) }], &[], &[]);
    }
    assert!(has(&r).energy >= before);
}

/// Tireless and recharging because he wants to: the gauge fills, then the mode comes, for no stock even with none left;
/// only by that, never by itself; and once he pays again he has what he had.
#[test]
fn tireless_he_still_recharges_and_powers_up_only_by_it() {
    let r = Run::new();
    assert_eq!(r.load(1, &tired()), VS_OK);
    play_as(&r, 2, |_| 0, &[], VS_ACTOR_TIRELESS);
    let had = has(&r).stocks;
    assert!(unsafe { vs_spend(r.0, 1, 0.0, had, 0) } == VS_OK);
    play_as(&r, 300, |_| 0, &[], VS_ACTOR_TIRELESS);
    assert_eq!((has(&r).powered, has(&r).power), (0, 0.0), "nothing by itself");
    let all = play_as(&r, 400, |_| VS_BUTTON_CHARGE, &[], VS_ACTOR_TIRELESS);
    assert!(all.iter().any(|c| c.1.kind == VS_COMMAND_POWER && c.1.amount == 1.0));
    let kept = has(&r).stocks;
    play_as(&r, 60, |_| 0, &[], 0);
    assert!(has(&r).stocks >= kept, "{kept}");
}

#[test]
fn recharged_it_fills_then_powers_up_for_a_stock() {
    let r = Run::new();
    assert_eq!(r.load(1, &tired()), VS_OK);
    let all = play(&r, 80, |_| VS_BUTTON_CHARGE, &[]);
    assert_eq!((clips(&r, &all), has(&r).energy, has(&r).recharging), (vec!["focus".to_owned()], 1000.0, 1));
    assert!(has(&r).power > 0.0 && has(&r).powered == 0);
    // Full, a stock spent: powered up, the recharge over though the button is still held, and not begun again.
    let all = play(&r, 60, |_| VS_BUTTON_CHARGE, &[]);
    assert_eq!(all.iter().filter(|c| c.1.kind == VS_COMMAND_POWER).map(|c| c.1.amount).collect::<Vec<_>>(), [1.0]);
    assert_eq!(clips(&r, &all), ["rise"]);
    let a = has(&r);
    assert!(a.powered == 1 && a.power > 0.5 && a.stocks < 0.5 && a.busy == 0, "{a:?}");
    assert_eq!(unsafe { vs_spend(r.0, 1, 900.0, 0.0, VS_SPEND_POWERED) }, VS_OK);
    let all = play(&r, 120, |_| 0, &[]);
    assert_eq!(all.iter().filter(|c| c.1.kind == VS_COMMAND_POWER).map(|c| c.1.amount).collect::<Vec<_>>(), [0.0]);
    assert_eq!(has(&r).powered, 0);
}

#[test]
fn hurt_it_stops_recharging_until_its_button_is_let_go() {
    let r = Run::new();
    assert_eq!(r.load(1, &tired()), VS_OK);
    play(&r, 20, |_| VS_BUTTON_CHARGE, &[]);
    assert_eq!(has(&r).recharging, 1);
    let hurt = VsActorIn { flags: VS_ACTOR_STRUCK, held: VS_BUTTON_CHARGE, ..goku(0) };
    let out = r.step(STEP_NS, &[hurt], &[], &[]);
    assert!(out.commands.iter().any(|c| c.kind == VS_COMMAND_OVER) && out.actors[0].recharging == 0);
    let had = has(&r).energy;
    assert!(clips(&r, &play(&r, 60, |_| VS_BUTTON_CHARGE, &[])).is_empty() && has(&r).energy < had + 70.0);
    play(&r, 2, |_| 0, &[]);
    assert_eq!(clips(&r, &play(&r, 5, |_| VS_BUTTON_CHARGE, &[])), ["focus"]);
    // What is not a recharge goes on.
    play(&r, 60, |_| 0, &[]);
    r.step(STEP_NS, &[VsActorIn { flags: VS_ACTOR_STRUCK, pressed: KI, ..goku(0) }], &[], &[]);
    assert_eq!(r.step(STEP_NS, &[VsActorIn { flags: VS_ACTOR_STRUCK, ..goku(0) }], &[], &[]).actors[0].busy, 1);
}

#[test]
fn what_the_host_does_is_paid_whole_or_not_at_all() {
    let r = Run::new();
    assert_eq!(r.load(1, &tired()), VS_OK);
    let spend = |e, s, how| unsafe { vs_spend(r.0, 1, e, s, how) };
    assert_eq!(spend(1.0, 0.0, 0), VS_BAD_ARGUMENT, "nobody yet");
    play(&r, 1, |_| 0, &[]);
    assert_eq!(spend(200.0, 2.0, 0), VS_NOT_ENOUGH);
    assert_eq!(spend(200.0, 0.0, VS_SPEND_POWERED), VS_NOT_ENOUGH);
    assert_eq!(spend(200.0, 1.0, VS_SPEND_ASK), VS_OK);
    assert!(has(&r).energy >= 250.0 && has(&r).stocks >= 1.0);
    assert_eq!(spend(200.0, 1.0, 0), VS_OK);
    assert!(has(&r).energy < 60.0 && has(&r).stocks < 0.1);
    assert_eq!(spend(200.0, 0.0, 0), VS_NOT_ENOUGH);
    assert_eq!(spend(5000.0, 9.0, VS_SPEND_GIVE), VS_OK);
    assert_eq!((has(&r).energy, has(&r).stocks), (1000.0, 3.0));
    assert_eq!((spend(f32::NAN, 0.0, 0), spend(-1.0, 0.0, 0)), (VS_BAD_ARGUMENT, VS_BAD_ARGUMENT));
    // A blow that lands gives; another form keeps what is left.
    spend(500.0, 0.0, 0);
    play(&r, 60, |n| if n < 3 { STRIKE } else { 0 }, &[man(7, [0.0, 2.0, 0.0])]);
    assert!((has(&r).energy - 550.0).abs() < 1.0, "{}", has(&r).energy);
    assert_eq!(r.load(2, &tired()), VS_OK);
    let a = r.step(STEP_NS, &[VsActorIn { set: 2, ..goku(0) }], &[], &[]).actors[0];
    assert!((a.energy - 550.0).abs() < 1.0);
}

/// On foot it runs level at one higher or lower; in the air straight at him.
#[test]
fn on_foot_it_runs_level() {
    for (flags, level) in [(VS_ACTOR_GROUNDED, true), (0, false)] {
        let r = ready();
        let him = [man(7, [0.0, 5.0, 2.0])];
        r.step(STEP_NS, &[VsActorIn { flags, pressed: STRIKE, ..goku(0) }], &[], &him);
        r.step(STEP_NS, &[VsActorIn { flags, ..goku(0) }], &[], &him);
        let v = r.step(STEP_NS, &[VsActorIn { flags, ..goku(0) }], &[], &him).actors[0].velocity;
        assert!(v[1] > 15.0 && (v[2] == 0.0) == level, "{v:?}");
    }
}

/// Ten seconds of inputs, uneven passes: the same hash at the end of each run, and nothing lost or doubled at any rate.
#[test]
fn the_same_inputs_give_the_same_state_and_no_rate_loses_an_event() {
    let run = |rate: &dyn Fn(u64) -> u64| {
        let r = ready();
        let (mut at, mut n, mut shots, mut ends, mut hash) = (0u64, 0u64, 0, 0, 0);
        let mut asked = 0;
        while at < 10_000_000_000 {
            let dt = rate(n);
            at += dt;
            n += 1;
            let ask = at / 1_000_000_000 > asked;
            if ask {
                asked += 1;
            }
            let o = r.step(dt, &[VsActorIn { pressed: if ask { KI } else { 0 }, at: [n as f32 * 0.01, 0.0, 0.0], ..goku(0) }], &[], &[]);
            hash = o.hash;
            shots += o.commands.iter().filter(|c| c.kind == VS_COMMAND_FIRE).count();
            ends += o.commands.iter().filter(|c| c.kind == VS_COMMAND_SPENT).count();
        }
        (hash, shots, ends)
    };
    let uneven = |n: u64| 4_000_000 + (n * 7_919 % 31) * 1_000_000;
    assert_eq!(run(&uneven), run(&uneven));
    for hz in [24, 30, 60, 66, 144, 900] {
        let (_, shots, ends) = run(&|_| 1_000_000_000 / hz);
        assert!((9..=10).contains(&shots) && ends >= shots - 3, "{hz} Hz: {shots} shots, {ends} ends");
    }
}

#[test]
fn it_moves_evenly_between_its_steps_and_a_stall_is_not_caught_up() {
    let r = ready();
    r.step(0, &[VsActorIn { pressed: KI, ..goku(0) }], &[], &[]);
    let mut last = None;
    for n in 0..80 {
        let o = r.step(6_944_444, &[VsActorIn { pressed: if n == 0 { KI } else { 0 }, ..goku(0) }], &[], &[]); // 144 a second
        if let Some(b) = o.balls.first() {
            if let Some(y) = last {
                let step: f32 = b.at[1] - y;
                assert!(step >= -1e-3 && step < 60.0 / 144.0 * 1.1, "{step}");
            }
            last = Some(b.at[1]);
        }
    }
    let before = r.step(0, &[goku(0)], &[], &[]).balls[0].at[1];
    let after = r.step(30_000_000_000, &[goku(0)], &[], &[]).balls[0].at[1];
    assert!(after - before < 60.0 * 8.0 / 60.0 + 0.1);
}

/// The cost of a fight: one actor never idle, forty-eight targets, a volley in the air.
#[test]
fn its_cost_is_said() {
    let r = ready();
    let crowd: Vec<VsTarget> = (0..48).map(|i| man(i + 1, [(i % 7) as f32 * 3.0 - 9.0, 40.0 + i as f32, 0.0])).collect();
    for n in 0..20_000u64 {
        r.step(STEP_NS, &[goku(if n % 200 < 150 { VS_BUTTON_VOLLEY } else { STRIKE * u32::from(n % 12 < 3) })], &[], &crowd);
    }
    let mut p = VsPerf { size: size_of::<VsPerf>() as u32, ..Default::default() };
    assert_eq!(unsafe { vs_perf(r.0, &mut p) }, VS_OK);
    eprintln!("vs_step in a fight: {} calls, mean {:.3} us, most {:.1} us", p.steps, p.mean_us, p.most_us);
    assert!(p.mean_us < 100.0);
}

/// The player's own movesets, when VICESOULS_MOVES names their folder: each reads, every action can be left, and every
/// button does something.
#[test]
fn the_player_s_movesets_play() {
    let Some(dir) = std::env::var_os("VICESOULS_MOVES") else { return };
    for f in std::fs::read_dir(dir).unwrap().flatten() {
        let text = std::fs::read_to_string(f.path()).unwrap();
        let m = ViceSoulsRuntime::moveset::Moveset::read(&text).unwrap_or_else(|e| panic!("{:?}: {e}", f.path()));
        assert!(m.actions.len() > 30);
        if text.parse::<toml::Table>().unwrap().get("shot").and_then(|s| s.get("volley")).is_none() {
            // One whose blows leave from his Stand, with no ki to throw (knives at most): another hand (`a_stand_user_s_moveset_plays`).
            stands(&text, &f.file_name().to_string_lossy());
            continue;
        }
        let him = [man(7, [0.0, 4.0, 0.0])];
        let r = Run::new();
        assert_eq!(r.load(1, &text), VS_OK);
        let fight = play(&r, 900, |n| if n % 10 < 3 && n < 600 { STRIKE } else { 0 }, &him);
        let seen = clips(&r, &fight);
        let hits = fight.iter().filter(|c| c.1.kind == VS_COMMAND_HIT).count();
        eprintln!("{:?}: {} hits, {:?}", f.file_name(), hits, &seen[..seen.len().min(12)]);
        for step in 1..=10 {
            assert!(seen.contains(&format!("rush_{step}")), "{:?}: step {step}", f.file_name());
        }
        let r = Run::new();
        assert_eq!(r.load(1, &text), VS_OK);
        let held = |n| if n < 480 { VS_BUTTON_VOLLEY } else { 0 };
        let fired = |all: &[(u64, VsCommand)]| all.iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).map(|c| (c.0, c.1.amount)).collect::<Vec<_>>();
        // Nothing costs him: shots as long as it is held, one hand then the other.
        let free = fired(&play_as(&r, 600, held, &[], VS_ACTOR_TIRELESS));
        assert!(free.len() > 30 && free[..10].windows(2).all(|w| w[0].1 != w[1].1), "{free:?}");
        // His ki counted: as many as it pays for, then refused, said once, and never one more while it stays held.
        if let Some(e) = &m.energy {
            let r = Run::new();
            assert_eq!(r.load(1, &text), VS_OK);
            let cost = text.parse::<toml::Table>().unwrap()["shot"]["volley"]["cost"].as_integer().unwrap() as f32;
            // (BLUE EVOLUTION's cost little: eight seconds are not enough to spend it all.)
            let all = play(&r, 900, |n| if n < 780 { VS_BUTTON_VOLLEY } else { 0 }, &[]);
            let shots = fired(&all);
            let last = shots.last().unwrap().0;
            // It comes back by itself up to the form's own limit only (BLUE EVOLUTION's is under what he begins with).
            let mut left = e.start;
            for n in 0..=last {
                left += if left < e.regen_limit { (e.regen / 60.0).min(e.regen_limit - left) } else { 0.0 };
                left -= if shots.iter().any(|s| s.0 == n) { cost } else { 0.0 };
                assert!(left > -2.0, "{:?}: {left} at {n}", f.file_name());
            }
            assert!(left < cost + 1.0, "{:?}: {} shots of {cost}, {left} left", f.file_name(), shots.len());
            assert_eq!(all.iter().filter(|c| c.1.kind == VS_COMMAND_REFUSED).count(), 1, "{:?}", f.file_name());
            assert!(last < 600, "{last}");
            // The recharge held: full at its rate, then the powered-up mode for a stock; let go, the body is his again.
            let r = Run::new();
            assert_eq!(r.load(1, &text), VS_OK);
            let full = ((e.most - e.start) / e.charge * 60.0) as u64;
            play(&r, full - 5, |_| VS_BUTTON_CHARGE, &[]);
            assert!(has(&r).recharging != 0 && has(&r).energy < e.most && has(&r).energy > e.most * 0.95, "{}", has(&r).energy);
            let stock = (60.0 / e.stocks_gain) as u64;
            let all = play(&r, stock + u64::from(e.power_charge) + 60, |_| VS_BUTTON_CHARGE, &[]);
            assert_eq!(all.iter().filter(|c| c.1.kind == VS_COMMAND_POWER && c.1.amount > 0.0).count(), 1, "{:?}", f.file_name());
            assert!(has(&r).powered != 0 && has(&r).stocks < 1.0);
            let all = play(&r, u64::from(e.power_lasts) + 60, |_| 0, &[]);
            assert!(all.iter().any(|c| c.1.kind == VS_COMMAND_POWER && c.1.amount == 0.0));
            assert!(has(&r).powered == 0 && has(&r).busy == 0 && has(&r).recharging == 0);
        }
        gets_about(&text, &f.file_name().to_string_lossy());
        defends(&text, &f.file_name().to_string_lossy());
        does_its_techniques(&text, &f.file_name().to_string_lossy());
        its_scenes(&text, &f.file_name().to_string_lossy());
        for (held, shot) in [(14, "charged_1"), (45, "charged_2"), (100, "charged_3")] {
            let r = Run::new();
            assert_eq!(r.load(1, &text), VS_OK);
            let all = play(&r, 300, |n| if n < held { KI } else { 0 }, &[]);
            let fired: Vec<String> = all.iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).map(|c| r.name(1, c.1.extra)).collect();
            assert_eq!(fired, [shot], "{:?} {held}", f.file_name());
        }
    }
}

/// Where a Stand stands before its user at `at` for `him`: as near as its fists ask, `most` metres from its user.
fn stand_before(at: [f32; 3], him: [f32; 3], most: f32) -> [f32; 3] {
    let d = [him[0] - at[0], him[1] - at[1]];
    let far = d[0].hypot(d[1]).max(0.01);
    let go = (far - 1.2).clamp(0.4, most) / far;
    [at[0] + d[0] * go, at[1] + d[1] * go, at[2]]
}

/// [`play`], his Stand before him: as near the first of `targets` as its fists ask, `most` metres from him.
fn with_stand(r: &Run, passes: u64, held: impl Fn(u64) -> u32, targets: &[VsTarget], most: f32) -> Vec<(u64, VsCommand)> {
    let (mut out, mut before, mut at) = (vec![], 0, [0.0f32; 3]);
    for n in 0..passes {
        let h = held(n);
        let other = stand_before(at, targets[0].at, most);
        let o = r.step(STEP_NS, &[VsActorIn { pressed: h & !before, at, other, other_radius: 0.4, flags: VS_ACTOR_GROUNDED, ..goku(h) }], &[], targets);
        before = h;
        (0..3).for_each(|k| at[k] += o.actors[0].velocity[k] / 60.0);
        out.extend(o.commands.into_iter().map(|c| (n, c)));
    }
    out
}

/// A moveset of one who fights with a Stand: his chain goes to its end, every button gives blows that land, what is held
/// stops when let go, each technique pays its cost and lands, time stops for its time.
fn stands(text: &str, who: &str) {
    let hits = |all: &[(u64, VsCommand)]| all.iter().filter(|c| c.1.kind == VS_COMMAND_HIT).count();
    let him = [man(7, [0.0, 3.0, 0.0])];
    // How far its Stand goes is the host's to know (`stand.toml`): one that has a blow from nine metres goes that far.
    let most = if text.lines().filter_map(|l| l.strip_prefix("arm = ")?.parse::<f32>().ok()).fold(0.0, f32::max) > 6.0 { 10.0 } else { 2.0 };
    let run = || {
        let r = Run::new();
        assert_eq!(r.load(1, text), VS_OK);
        r
    };
    let r = run();
    let fight = with_stand(&r, 900, |n| if n % 10 < 3 && n < 600 { STRIKE } else { 0 }, &him, most);
    let seen = clips(&r, &fight);
    for step in 1..=5 {
        assert!(seen.contains(&format!("rush_{step}")), "{who}: step {step}, {seen:?}");
    }
    assert!(hits(&fight) > 8, "{who}");
    for (button, held) in [(STRIKE, 20), (KI, 3), (KI, 20), (VS_BUTTON_VOLLEY, 120)] {
        let r = run();
        let all = with_stand(&r, 420, |n| if n < held { button } else { 0 }, &him, most);
        // A blow that lands, or a shot that leaves (GOJO, SUKUNA: what it does where it ends is the host's to tell).
        let fired = all.iter().any(|c| c.1.kind == VS_COMMAND_FIRE);
        assert!(hits(&all) > 0 || fired, "{who}: {button} for {held}: {:?}", clips(&r, &all));
        assert_eq!(has(&r).busy, 0, "{who}: {button} for {held} never ends: {:?}", clips(&r, &all));
    }
    does_its_techniques(text, who);
}

/// The sequences of two, frame by frame (12/12: "le PNJ n'est pas toujours au bon endroit"): GOKU, the one he holds and
/// the middle what is drawn with them stands on (the dragon) are where the files have them, told from one same place a step;
/// a jump of the files' is told as one; neither is under the ground. On foot and thirty metres up, at 60 and 30 passes a
/// second, the world a pass late. `VICESOULS_PATHS`: a folder for the paths, as CSV.
fn its_scenes(text: &str, file: &str) {
    let table: toml::Table = text.parse().unwrap();
    let keys = |clip: &str| table["action"][clip].get("scene").map(|s| s.as_array().unwrap().iter().map(|k| k.as_array().unwrap().iter().map(|x| x.as_float().unwrap_or_else(|| x.as_integer().unwrap() as f64) as f32).collect::<Vec<_>>()).collect::<Vec<_>>());
    let of = |keys: &[Vec<f32>], frame: f32| -> Vec<f32> {
        let i = keys.partition_point(|k| k[0] <= frame).clamp(1, keys.len());
        let Some(b) = keys.get(i) else { return keys[i - 1][1..].to_vec() };
        let a = &keys[i - 1];
        let k = ((frame - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
        a[1..].iter().zip(&b[1..]).map(|(x, y)| x + (y - x) * k).collect()
    };
    let dist = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
    for t in table["technique"].as_array().unwrap() {
        let to = t.get("to").and_then(|x| x.as_str()).unwrap_or_default();
        let what = to.split('_').next().unwrap();
        if !table["action"].as_table().unwrap().contains_key(&format!("{what}_step1")) {
            continue;
        }
        // Paid once, all or in two halves: what is left of the ki never keeps the scene from beginning.
        let ki = |t: &toml::Value, key: &str| t.get(key).and_then(toml::Value::as_integer);
        let (whole, first) = (ki(t, "energy").unwrap_or(0), ki(&table["action"][&format!("{what}_step1")], "cost").unwrap_or(0));
        assert!(ki(t, "pays").unwrap_or(whole) + first <= whole, "{file} {what}: {first} more than its {whole}");
        for (height, rate) in [(1.0f32, 60u32), (1.0, 30), (31.0, 60)] {
            let r = Run::new();
            assert_eq!(r.load(1, text), VS_OK);
            const FLOOR: f32 = 1.0;
            let (mut at, mut him) = ([0.0f32, 0.0, height], [0.0f32, 12.0, height]);
            let (mut clip, mut origin, mut cuts, mut seen, mut worst) = (String::new(), None::<[f32; 3]>, 0, Vec::<String>::new(), 0.0f32);
            let mut csv = String::from("step,frame,me_x,me_y,me_z,him_x,him_y,him_z,from_x,from_y,from_z,away,cut,hit\n");
            let slot = t["slot"].as_integer().unwrap() as u32;
            for n in 0..40 * rate {
                let flags = VS_ACTOR_TIRELESS | if height < 2.0 { VS_ACTOR_GROUNDED } else { 0 };
                let o = r.step(1_000_000_000 / u64::from(rate) + 1, &[VsActorIn { at, flags, floor: FLOOR, hands: goku(0).hands.map(|h| [h[0] + at[0], h[1] + at[1], h[2] + at[2]]), ask: if n == 400 * rate / 60 { slot + 1 } else { 0 }, held: if n < 390 * rate / 60 { VS_BUTTON_CHARGE } else { 0 }, aim: [0.0, 1.0, 0.0], ..goku(0) }], &[], &[man(7, him)]);
                let a = o.actors[0];
                (0..3).for_each(|k| at[k] += a.velocity[k] / rate as f32);
                let (mut cut, mut hit, mut to) = (false, false, None);
                for c in &o.commands {
                    match c.kind {
                        VS_COMMAND_PLAY => (clip, origin) = (r.name(0, c.value), None),
                        VS_COMMAND_SCENE => origin = Some(c.at),
                        VS_COMMAND_CARRY => (to, cut) = (Some(c.at), c.extra == 1),
                        VS_COMMAND_BLINK => at = c.at,
                        VS_COMMAND_HIT => hit = true,
                        _ => {}
                    }
                }
                let Some((from, to)) = origin.zip(to) else { continue };
                if !seen.contains(&clip) {
                    seen.push(clip.clone());
                }
                cuts += u32::from(cut);
                assert!(cut || dist(to, him) < 1.5 * (60 / rate) as f32 + 0.1, "{file} {clip}: {:?} to {to:?}, not told as a jump", him);
                him = to;
                assert!(at[2] > FLOOR - 0.02 && him[2] > FLOOR - 0.87, "{file} {clip}: under the ground: {at:?} {him:?}");
                // Where the files have them at this frame, from that middle; a front of +y.
                let frame = a.clip_s * 60.0;
                let file_s = of(&keys(&clip).unwrap(), frame.floor());
                let next = of(&keys(&clip).unwrap(), frame.floor() + 1.0);
                for (p, k, least) in [(at, 0, FLOOR), (him, 3, FLOOR - 0.85)] {
                    let is = |s: &[f32]| [from[0] + s[k], from[1] + s[k + 1], (from[2] + s[k + 2]).max(least)];
                    if k == 0 && a.away != 0 || frame < 2.0 {
                        continue;
                    }
                    worst = worst.max(dist(p, is(&file_s)).min(dist(p, is(&next))));
                }
                csv += &format!("{clip},{frame:.0},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{},{}\n", at[0], at[1], at[2], him[0], him[1], him[2], from[0], from[1], from[2], a.away, u8::from(cut), u8::from(hit));
            }
            let steps = table["action"].as_table().unwrap().keys().filter(|k| k.starts_with(&format!("{what}_step"))).count();
            eprintln!("{file} {what} at {height} m, {rate} a second: {} steps, {cuts} cuts, {worst:.2} m at the most from the files'", seen.len());
            assert_eq!(seen.len(), steps, "{file} {what} {height} {rate}: {seen:?}");
            assert!(worst < 0.6 * (60 / rate) as f32, "{file} {what} {height}: {worst} m from the files'");
            assert_eq!(has(&r).busy, 0);
            if let Some(dir) = std::env::var_os("VICESOULS_PATHS") {
                std::fs::write(std::path::Path::new(&dir).join(format!("{}_{what}_{height:.0}m_{rate}.csv", file.trim_end_matches(".toml"))), csv).unwrap();
            }
        }
    }
}

/// Every technique the moveset does itself, for each way of being: on foot and in the air, out of the recharge with its
/// button still held, with everything it asks for. It begins at once, reaches the other, and leaves the body free. Then the
/// dash and the steps out of the recharge, its button still held.
/// How many blows the wave of `slot` gives someone this far (from his middle to the other's side).
fn wave_at(text: &str, slot: u32, far: f32) -> usize {
    let r = Run::new();
    assert_eq!(r.load(1, text), VS_OK);
    let him = man(7, [0.0, far + 0.35, 0.0]);
    (0..900u64).map(|n| r.step(STEP_NS, &[VsActorIn { flags: VS_ACTOR_TIRELESS | VS_ACTOR_GROUNDED, ask: if n == 30 { slot + 1 } else { 0 }, ..goku(0) }], &[], &[him]).commands.iter().filter(|c| c.kind == VS_COMMAND_HIT).count()).sum()
}

/// What a technique of one blow says it does: its points, and above 0 how far around itself it reaches (a wave). `None`: it has
/// shots, a sequence or several blows, whose sum only is known to be large.
fn its_only_blow(table: &toml::Table, technique: &toml::Value) -> Option<(f32, f32)> {
    let (mut next, mut seen, mut blows) = (vec![technique.get("to")?.as_str()?], Vec::new(), Vec::new());
    while let Some(n) = next.pop() {
        if seen.contains(&n) {
            continue;
        }
        seen.push(n);
        let a = &table["action"][n];
        for e in a.get("events").and_then(|e| e.as_array()).into_iter().flatten() {
            let name = |v: &toml::Value| v.as_array().map_or(v, |l| &l[0]).as_str().unwrap().to_owned();
            match e["do"].as_str().unwrap() {
                "fire" | "hit" => return None,
                "strike" => blows.push((name(&e["blow"]), 0.0)),
                "burst" => blows.push((name(&e["blow"]), e["radius"].as_float().or(e["radius"].as_integer().map(|i| i as f64)).unwrap() as f32)),
                _ => {}
            }
        }
        for l in a.get("links").and_then(|l| l.as_array()).into_iter().flatten() {
            if matches!(l["on"].as_str().unwrap(), "end" | "after" | "near") {
                next.push(l["to"].as_str().unwrap());
            }
        }
    }
    let [(blow, radius)] = &blows[..] else { return None };
    let b = &table["blow"][blow.as_str()]["damage"];
    Some((b.as_float().or(b.as_integer().map(|i| i as f64)).unwrap() as f32, *radius))
}

fn does_its_techniques(text: &str, file: &str) {
    let table: toml::Table = text.parse().unwrap();
    let behind = table.get("rules").and_then(|r| r.get("behind")).and_then(|b| b.as_float()).unwrap_or(1.0) as f32;
    let list = table["technique"].as_array().unwrap();
    assert!((5..=7).contains(&list.len()), "{file}");
    // One who fights with a Stand has him nearer (his techniques go no further) and no ten blows to his chain.
    let stands = text.contains("other = true");
    for t in list {
        let (slot, name) = (t["slot"].as_integer().unwrap() as u32, t["name"].as_str().unwrap());
        assert!(t.get("to").is_some() || t.get("host").is_some(), "{file} {name}");
        for (grounded, recharging) in [(true, false), (false, false), (true, true), (false, true)] {
            let r = Run::new();
            assert_eq!(r.load(1, text), VS_OK);
            let (mut at, mut him, mut held_up) = ([0.0f32; 3], [2.0f32, if stands { 6.0 } else { 12.0 }, 0.0], 0.0f32);
            // A wave around him is for who is in it: he stands at four fifths of it when that is nearer.
            let only = its_only_blow(&table, t);
            if let Some((_, radius)) = only.filter(|o| o.1 > 0.0) {
                him[1] = him[1].min((radius * radius * 0.64 - 4.0).max(0.25).sqrt());
            }
            let flags = VS_ACTOR_TIRELESS | if grounded { VS_ACTOR_GROUNDED } else { 0 };
            let charge = if recharging { VS_BUTTON_CHARGE } else { 0 };
            let (mut plays, mut hits, mut host, mut cues, mut free) = (Vec::new(), Vec::new(), 0, 0, None);
            for n in 0..1_800u64 {
                let hurt = if n == 260 { VS_ACTOR_STRUCK } else { 0 };
                let other = stand_before(at, him, 2.0);
                let o = r.step(STEP_NS, &[VsActorIn { at, other, other_radius: if stands { 0.4 } else { 0.0 }, flags: flags | hurt, ask: if n == 30 { slot + 1 } else { 0 }, ..goku(if n < 40 { charge } else { 0 }) }], &[], &[man(7, him)]);
                let a = o.actors[0];
                (0..3).for_each(|k| at[k] += a.velocity[k] / 60.0);
                for c in &o.commands {
                    match c.kind {
                        VS_COMMAND_PLAY if n >= 30 => plays.push((n, r.name(0, c.value))),
                        VS_COMMAND_HIT => hits.push((n, c.amount)),
                        VS_COMMAND_TECHNIQUE => host += 1,
                        VS_COMMAND_CUE => cues += 1,
                        VS_COMMAND_BLINK => at = c.at,
                        VS_COMMAND_CARRY => {
                            him = c.at;
                            held_up = held_up.min(him[2]);
                        }
                        VS_COMMAND_REFUSED => panic!("{file} {name}: refused, {}", c.extra),
                        _ => {}
                    }
                    assert!(c.at.iter().all(|v| v.is_finite()));
                }
                if n > 300 && a.busy == 0 && free.is_none() {
                    free = Some(n);
                }
            }
            let what = format!("{file} {name} ({})", if grounded { "on foot" } else { "in the air" });
            assert!(free.is_some(), "{what}: never free");
            if t.get("host").is_some() {
                assert_eq!(host, 1, "{what}");
                continue;
            }
            assert!(plays.first().is_some_and(|p| p.0 <= 32), "{what}: {plays:?}");
            // He stands at nought, so the ground is a metre lower; crushed on it (SSJ4's DRAGON FIST), he lies 0.81 under.
            assert!(held_up > -0.87, "{what}: he is taken under the ground, {held_up}");
            if t["kind"].as_str() != Some("support") {
                let all: f32 = hits.iter().map(|h| h.1).sum();
                assert!(cues > 0, "{what}: nothing is seen or heard of it");
                match only {
                    // One blow, once, worth what the file says: from behind it is worth the rules' share more.
                    Some((says, radius)) if says > 0.0 => {
                        let worth = [says, says * behind];
                        let right = hits.len() == 1 && worth[..if radius > 0.0 { 1 } else { 2 }].iter().any(|w| (all - w).abs() < 0.5);
                        assert!(right, "{what}: {hits:?}, its file says {says}");
                        if radius > 0.0 {
                            assert_eq!(wave_at(text, slot, radius + 0.5), 0, "{what}: it reaches past its {radius} m");
                        }
                    }
                    Some(_) => {}
                    None => assert!(all > 4_000.0, "{what}: {hits:?}"),
                }
                if grounded && !recharging {
                    eprintln!("{what}: {} blows, {all}, over at {:?}", hits.len(), free);
                }
            }
        }
    }
    for (stick, clip) in [([0.0, 0.0], "homing_start"), ([1.0, 0.0], "step_right"), ([-1.0, 0.0], "step_left"), ([0.0, -1.0], "step_down")] {
        let r = Run::new();
        assert_eq!(r.load(1, text), VS_OK);
        let mut seen = Vec::new();
        for n in 0..120 {
            let held = VS_BUTTON_CHARGE | if n >= 60 { VS_BUTTON_DODGE } else { 0 };
            let o = r.step(STEP_NS, &[VsActorIn { flags: VS_ACTOR_GROUNDED, stick, pressed: if n == 60 { VS_BUTTON_DODGE } else { 0 }, ..goku(held) }], &[], &[man(7, [0.0, 12.0, 0.0])]);
            seen.extend(o.commands.iter().filter(|c| c.kind == VS_COMMAND_PLAY && n >= 60).map(|c| r.name(0, c.value)));
        }
        assert_eq!(seen.first().map(String::as_str), Some(clip), "{file}: out of the recharge, {stick:?}: {seen:?}");
    }
}

/// The dash, the steps, the dash at someone, the vanish of one of the player's movesets.
fn gets_about(text: &str, file: &str) {
    let able = || {
        let r = Run::new();
        assert_eq!(r.load(1, text), VS_OK);
        r
    };
    const FOOT: u32 = VS_ACTOR_GROUNDED | VS_ACTOR_TIRELESS;
    let tap = |n: u64| if n < 3 { DODGE } else { 0 };
    let table: toml::Table = text.parse().unwrap();
    // How far the picture of an action goes, by its own path.
    let goes_by = |action: &str| {
        let last = table["action"][action]["path"].as_array().unwrap().last().unwrap().as_array().unwrap();
        (last[1].as_float().unwrap() as f32).hypot(last[2].as_float().unwrap() as f32)
    };
    // A tap with a direction: one step that way, as far as the picture goes, on foot or in the air.
    for (stick, clip, way) in [([0.0, 1.0], "up", [0.0, 1.0]), ([0.0, -1.0], "down", [0.0, -1.0]), ([-1.0, 0.0], "left", [-1.0, 0.0]), ([1.0, 0.0], "right", [1.0, 0.0])] {
        for (flags, place) in [(FOOT, "step"), (VS_ACTOR_TIRELESS, if clip == "up" { "step" } else { "air" })] {
            let r = able();
            let (at, all) = goes(&r, 60, STEP_NS, tap, stick, flags, true, &[]);
            assert_eq!(clips(&r, &all), [format!("{place}_{clip}")], "{file}");
            let far = at[0] * way[0] + at[1] * way[1];
            let its = goes_by(&format!("{place}_{clip}"));
            assert!((far - its).abs() < 0.1 && (1.2..3.0).contains(&its) && (at[0] * way[1]).abs() + (at[1] * way[0]).abs() < 0.1, "{file} {place}_{clip}: {at:?}");
        }
    }
    // Held: the dash, until let go.
    let r = able();
    let (at, all) = goes(&r, 80, STEP_NS, |n| if n < 60 { DODGE } else { 0 }, [0.0; 2], FOOT, true, &[]);
    assert_eq!(clips(&r, &all), ["dash_start", "dash_loop", "dash_end"], "{file}");
    assert!(at[1] > 25.0, "{file}: {at:?}");
    // Someone there: at him, then behind him when asked again.
    let him = [man(7, [0.0, 40.0, 0.0])];
    let r = able();
    let (at, all) = goes(&r, 120, STEP_NS, tap, [0.0; 2], FOOT, true, &him);
    assert_eq!(clips(&r, &all), ["homing_start", "homing_loop", "homing_end"], "{file}");
    assert!((at[1] - 39.0).abs() < 0.1, "{file}: {at:?}");
    eprintln!("{file}: at someone 40 m away in {} frames", all.iter().filter(|c| c.1.kind == VS_COMMAND_PLAY).last().unwrap().0);
    let r = able();
    let (at, all) = goes(&r, 60, STEP_NS, |n| if n < 3 || (27..30).contains(&n) { DODGE } else { 0 }, [0.0; 2], FOOT, true, &him);
    assert_eq!(clips(&r, &all)[..3], ["homing_start", "homing_loop", "vanish"], "{file}");
    assert!((at[1] - 41.05).abs() < 0.05, "{file}: {at:?}");
    // A blow landed, asked: behind him, and the blows go on.
    let near = [man(7, [0.0, 2.0, 0.0])];
    // The button may come over a good while (some first blows are two, some one), not at one frame.
    let behind = |at: u64| {
        let r = able();
        let all = goes(&r, 140, STEP_NS, |n| if n < 3 || (at + 22..at + 25).contains(&n) { STRIKE } else if (at..at + 3).contains(&n) { DODGE } else { 0 }, [0.0; 2], FOOT, true, &near).1;
        clips(&r, &all).get(..4).is_some_and(|c| c == ["rush_1", "vanish", "guard", "rush_1"])
    };
    let good = (4..40).filter(|n| behind(*n)).count();
    assert!(good >= 12, "{file}: {good} frames");
    // Sent off by the charged blow: after him, and he is hit again at the end of it.
    let r = able();
    let (mut at, mut foe, mut flies, mut seen, mut hits, mut before) = ([0.0f32; 3], [0.0, 2.0, 0.0f32], None::<u64>, vec![], 0, 0);
    for n in 0..240u64 {
        let h = match flies {
            None => if n < 30 { STRIKE } else { 0 },
            Some(t) => if (4..7).contains(&(n - t)) { DODGE } else if (30..33).contains(&(n - t)) || seen.ends_with(&["pursuit_end".to_owned()]) { STRIKE } else { 0 },
        };
        let o = r.step(STEP_NS, &[VsActorIn { pressed: h & !before, at, flags: FOOT, ..goku(h) }], &[], &[man(7, foe)]);
        before = h;
        (0..3).for_each(|k| at[k] += o.actors[0].velocity[k] / 60.0);
        if o.commands.iter().any(|c| c.kind == VS_COMMAND_HIT) {
            hits += 1;
            flies = flies.or(Some(n));
        }
        // A light blow holds the one it meets where he is: caught, he flies no further.
        if hits < 2 && flies.is_some_and(|t| n - t < 40) {
            foe[1] += 0.5;
        }
        seen.extend(o.commands.iter().filter(|c| c.kind == VS_COMMAND_PLAY).map(|c| r.name(0, c.value)));
    }
    assert!(seen.windows(4).any(|w| w == ["smash_hit", "pursuit_start", "pursuit_loop", "pursuit_end"]) && seen.ends_with(&["rush_1".into()]), "{file}: {seen:?}");
    assert!(hits >= 2 && (foe[1] - at[1]) < 1.6, "{file}: {hits} hits, {} m from him", foe[1] - at[1]);
}

/// In its powered-up mode a shot and a blow that say so strike harder; the others do not.
#[test]
fn powered_up_it_strikes_harder() {
    let text = tired().replace("small = { ", "small = { powered = 1.2, ");
    let him = [man(7, [0.0, 10.0, 1.2])];
    let hit = |powered: bool| {
        let r = Run::new();
        assert_eq!(r.load(1, &text), VS_OK);
        play(&r, 150, |n| if powered && n < 130 { VS_BUTTON_CHARGE } else { 0 }, &[]);
        assert_eq!(has(&r).powered != 0, powered);
        let all = play_as(&r, 60, |n| if n < 3 { KI } else { 0 }, &him, VS_ACTOR_TIRELESS);
        all.iter().find(|c| c.1.kind == VS_COMMAND_HIT).unwrap().1.amount
    };
    assert!((hit(true) / hit(false) - 1.2).abs() < 1e-3);
}

/// The guard, the counter, the holds, the hurts, the poses and the charged blows by their side.
fn defends(text: &str, file: &str) {
    const GUARD: u32 = VS_BUTTON_GUARD;
    const HIT: u32 = VS_ACTOR_STRUCK;
    // (pass, what is held, the stick, the flags) to what is played, the commands, where he ends.
    let run = |free_ki: bool, far: f32, passes: u64, how: &dyn Fn(u64) -> (u32, [f32; 2], u32)| {
        let r = Run::new();
        assert_eq!(r.load(1, text), VS_OK);
        let (mut at, mut him, mut before, mut seen, mut all) = ([0.0f32; 3], [0.0, far, 0.0f32], 0, vec![], vec![]);
        for n in 0..passes {
            let (h, stick, flags) = how(n);
            let o = r.step(STEP_NS, &[VsActorIn { pressed: h & !before, at, stick, flags: VS_ACTOR_GROUNDED | flags | if free_ki { VS_ACTOR_TIRELESS } else { 0 }, ..goku(h) }], &[], &[man(7, him)]);
            before = h;
            (0..3).for_each(|k| at[k] += o.actors[0].velocity[k] / 60.0);
            for c in &o.commands {
                match c.kind {
                    VS_COMMAND_PLAY => seen.push(r.name(0, c.value)),
                    VS_COMMAND_BLINK => at = c.at,
                    VS_COMMAND_CARRY => him = c.at,
                    _ => {}
                }
            }
            all.extend(o.commands.into_iter().map(|c| (n, c)));
        }
        (seen, all, at, r.step(0, &[goku(0)], &[], &[]).actors[0])
    };
    let untouched = |all: &[(u64, VsCommand)]| all.iter().filter(|c| c.1.kind == VS_COMMAND_UNTOUCHED).count();
    let still = [0.0f32; 2];
    // Up long before: each blow is held, the pose follows the stick; let go, he is free.
    for (stick, pose) in [(still, "mid"), ([0.0, 1.0], "high"), ([0.0, -1.0], "low")] {
        let (seen, all, _, now) = run(true, 1.0, 120, &|n| (if n < 80 { GUARD } else { 0 }, stick, if n == 30 || n == 60 { HIT } else { 0 }));
        let (up, hit) = (format!("guard_{pose}"), format!("guard_{pose}_hit"));
        assert_eq!(seen, [&up, &hit, &up, &hit, &up, "guard"], "{file}");
        assert!(untouched(&all) == 2 && now.busy == 0, "{file}");
    }
    // Shot from afar: turned aside, one way then the other. A heavy one opens it.
    let (seen, all, ..) = run(true, 12.0, 90, &|n| (GUARD, still, if n == 30 || n == 37 { HIT } else { 0 }));
    assert!(seen == ["guard_mid", "deflect_a", "deflect_b", "guard_mid"] && untouched(&all) == 2, "{file}: {seen:?}");
    let (seen, ..) = run(true, 1.0, 60, &|n| (GUARD, still, if n == 30 { HIT | VS_ACTOR_HARD } else { 0 }));
    assert_eq!(seen, ["guard_mid", "guard_crush"], "{file}");
    // Just in time: behind the one who struck; without the ki for it he sways, and strikes back. The two ULTRA INSTINCT
    // always sway, one way then another, from near or far.
    let instinct = file.starts_with("ui") || file.starts_with("mui");
    if instinct {
        for far in [1.0, 12.0] {
            let (seen, all, ..) = run(true, far, 60, &|n| (if n < 40 { GUARD } else { 0 }, still, if n == 6 || n == 12 { HIT } else { 0 }));
            assert!(seen.starts_with(&["guard_mid".into(), "sway_back_left".into(), "sway_side".into()]) && untouched(&all) == 2, "{file}: {seen:?}");
        }
        let (seen, ..) = run(true, 1.0, 60, &|n| (if n < 20 { GUARD } else { 0 } | if (12..15).contains(&n) { STRIKE } else { 0 }, still, if n == 6 { HIT } else { 0 }));
        assert!(seen.contains(&"ki_strike".into()), "{file}: {seen:?}");
    } else {
    let (seen, all, at, _) = run(true, 1.0, 60, &|n| (if n < 40 { GUARD } else { 0 }, still, if n == 6 { HIT } else { 0 }));
    assert_eq!(seen[..4], ["guard_mid", "guard_counter", "vanish", "guard"], "{file}: {seen:?}");
    assert!(at[1] > 1.5 && untouched(&all) == 1, "{file}: {at:?}");
    let (seen, all, ..) = run(false, 1.0, 560, &|n| (if n < 400 { VS_BUTTON_VOLLEY } else if (440..480).contains(&n) { GUARD } else { 0 } | if (452..455).contains(&n) { STRIKE } else { 0 }, still, if n == 446 { HIT } else { 0 }));
    let from = seen.iter().position(|c| c == "guard_mid").unwrap();
    assert!(seen[from..].starts_with(&["guard_mid".into(), "sway".into(), "ki_strike".into()]) && untouched(&all) == 1, "{file}: {:?}", &seen[from..]);
    }
    // The holds: short, or swung round; he is sent off at the end, and can be gone after.
    for (from, to, start, throw) in [(20, 24, "grab2_start", "throw2"), (20, 50, "grab_start", "throw")] {
        let (seen, all, _, now) = run(true, 1.2, 460, &|n| (if n < 60 { GUARD } else { 0 } | if (from..to).contains(&n) { STRIKE } else { 0 }, still, 0));
        assert_eq!(seen[..4], ["guard_mid", start, throw, &format!("{throw}_end")], "{file}: {seen:?}");
        let hits: Vec<_> = all.iter().filter(|c| c.1.kind == VS_COMMAND_HIT).collect();
        assert!(hits.last().unwrap().1.extra == VS_REACT_LAUNCH && hits.last().unwrap().1.amount > 500.0 && now.busy == 0, "{file}: {hits:?}");
        let held: Vec<_> = all.iter().filter(|c| c.1.kind == VS_COMMAND_CARRY).map(|c| c.1.at).collect();
        // (GOD's is over in a third of a second.) He is taken as far as the scene itself takes him from where it found him.
        let table: toml::Table = text.parse().unwrap();
        let number = |v: &toml::Value| v.as_float().unwrap_or_else(|| v.as_integer().unwrap() as f64) as f32;
        let far = table["action"][throw]["scene"].as_array().unwrap();
        let far = far.iter().map(|k| (number(&k[4]) - number(&far[0][4])).hypot(number(&k[5]) - number(&far[0][5]))).fold(0.0, f32::max);
        assert!(held.len() > 12 && far < 20.0 && held.iter().all(|p| p[2] > -0.5 && p[0].hypot(p[1]) < far + 2.0), "{file}: {far} {held:?}");
        let (seen, ..) = run(true, 20.0, 200, &|n| (if n < 60 { GUARD } else { 0 } | if (from..to).contains(&n) { STRIKE } else { 0 }, still, 0));
        assert!(!seen.iter().any(|c| c == throw), "{file}: nobody there, {seen:?}");
    }
    // Hurt: by hand only, the way the stick is; what he asks for next is not kept waiting.
    let (seen, all, _, now) = run(true, 1.0, 60, &|n| (0, still, if n == 10 { HIT } else { 0 }));
    assert!(seen == ["hurt_head"] && now.busy == 0 && untouched(&all) == 0, "{file}: {seen:?}");
    assert!(run(true, 20.0, 60, &|n| (0, still, if n == 10 { HIT } else { 0 })).0.is_empty(), "{file}");
    let (seen, ..) = run(true, 1.0, 60, &|n| (if (19..22).contains(&n) { STRIKE } else { 0 }, still, if n == 10 { HIT } else { 0 }));
    assert_eq!(seen[..2], ["hurt_head", "rush_1"], "{file}");
    // Up again.
    for (held, stick, clip) in [(0, still, "get_up_back"), (0, [-1.0, 0.0], "roll_back_left"), (DODGE, still, "recover_back")] {
        assert_eq!(run(true, 20.0, 60, &|n| (if n >= 10 { held } else { 0 }, stick, if n == 10 { VS_ACTOR_RISEN } else { 0 })).0.first().map(String::as_str), Some(clip), "{file}");
    }
    // Nothing asks for his poses any more.
    let (seen, _, _, now) = run(true, 20.0, 60, &|n| (if n < 3 { VS_BUTTON_POSE } else { 0 }, [0.0, 1.0], 0));
    assert!(seen.is_empty() && now.busy == 0, "{file}: {seen:?}");
    // The charged blows by their side, each sent its own way, on the spot and out of a dash.
    for (stick, side, react) in [([-1.0, 0.0], "left", VS_REACT_LAUNCH), ([1.0, 0.0], "right", VS_REACT_LAUNCH), ([0.0, 1.0], "up", VS_REACT_LIFT), ([0.0, -1.0], "down", VS_REACT_SLAM)] {
        let (seen, all, ..) = run(true, 1.2, 120, &|n| (if n < 40 { STRIKE } else { 0 }, stick, 0));
        assert_eq!(seen[..3], [format!("smash_{side}_start"), format!("smash_{side}_hold"), format!("smash_{side}_hit")], "{file}");
        let hit = all.iter().find(|c| c.1.kind == VS_COMMAND_HIT).unwrap().1;
        assert!(hit.extra == react && if stick[0] == 0.0 { hit.way[0].abs() < 0.2 } else { hit.way[0] * stick[0] > 0.5 }, "{file} {side}: {hit:?}");
    }
    let (seen, all, ..) = run(true, 30.0, 160, &|n| (if n < 3 { DODGE } else if (24..60).contains(&n) { STRIKE } else { 0 }, still, 0));
    assert!(seen.iter().any(|c| c == "dash_smash_hit") && all.iter().any(|c| c.1.kind == VS_COMMAND_HIT), "{file}: {seen:?}");
    // (Each form has its own number of shots in a dash.)
    let table: toml::Table = text.parse().unwrap();
    let shots = table["action"]["dash_ki"]["events"].as_array().unwrap().iter().filter(|e| e["do"].as_str() == Some("fire")).count();
    // Alone: shots in the dash, a brake when he is sent back the way he came.
    let (seen, all, ..) = run(true, 900.0, 160, &|n| (if n < 120 { DODGE } else { 0 } | if (40..43).contains(&n) { KI } else { 0 }, still, 0));
    assert!(seen.starts_with(&["dash_start".into(), "dash_loop".into(), "dash_ki".into(), "dash_loop".into()]) && all.iter().filter(|c| c.1.kind == VS_COMMAND_FIRE).count() == shots, "{file}: {shots} shots, {seen:?}");
    let (seen, _, at, _) = run(true, 900.0, 160, &|n| (if n < 140 { DODGE } else { 0 }, if n < 60 { [0.0, 1.0] } else { [0.0, -1.0] }, 0));
    assert!(seen.windows(3).any(|w| w == ["dash_loop", "dash_brake", "dash_loop"]) || seen.first().is_some_and(|c| c == "step_up"), "{file}: {seen:?}");
    eprintln!("{file}: sent back, {at:?} {seen:?}");
}

/// The C header says the same version and the same structures (their sizes by the fields' types).
#[test]
fn the_header_has_the_version() {
    let h = include_str!("../include/vicesouls_runtime.h");
    assert!(h.contains(&format!("#define VS_API_VERSION {VS_API_VERSION}u")));
    for (name, size) in [("VsCreate", size_of::<VsCreate>()), ("VsActorIn", size_of::<VsActorIn>()), ("VsContact", size_of::<VsContact>()), ("VsTarget", size_of::<VsTarget>()), ("VsInput", size_of::<VsInput>()), ("VsCommand", size_of::<VsCommand>()), ("VsProjectile", size_of::<VsProjectile>()), ("VsActorOut", size_of::<VsActorOut>()), ("VsOutput", size_of::<VsOutput>()), ("VsPerf", size_of::<VsPerf>()), ("VsTechnique", size_of::<VsTechnique>()), ("VsHelper", size_of::<VsHelper>())] {
        assert!(h.contains(&format!("VS_SIZE({name}, {size})")), "{name}: {size}");
    }
}

/// Getting about (no game's numbers): a run, a chase, a step, a blink.
fn mobile() -> String {
    tired().replace("start = [", "start = [
  { on = \"press\", button = \"dodge\", dir = \"left\", to = \"side\" },
  { on = \"press\", button = \"dodge\", dir = \"down\", grounded = false, to = \"air\" },
  { on = \"press\", button = \"dodge\", dir = \"none\", target = true, to = \"chase\" },
  { on = \"press\", button = \"dodge\", to = \"run\" },")
        + r#"
[action.side]
clip = "side"
frames = 30
path = [[0, 0, 0], [6, 0, 0], [18, -2.0, 0.5], [30, -2.0, 0.5]]
[action.air]
clip = "air"
frames = 10
[action.run]
clip = "run"
frames = 10
loop = true
run = 30.0
moves_from = 2
face = "run"
drain = 100
links = [{ on = "dry", to = "stop" }, { on = "blocked", to = "stop" }, { on = "free", button = "dodge", to = "stop" }]
[action.stop]
clip = "stop"
frames = 5
[action.chase]
clip = "chase"
frames = 10
loop = true
face = "target"
seek_far = 60.0
cone = 0.9
lunge = 50.0
links = [{ on = "near", to = "stop" }, { on = "press", button = "dodge", after = 3, to = "behind" }, { on = "after", after = 240, to = "stop" }]
[action.behind]
clip = "behind"
frames = 12
face = "target"
cost = 200
events = [{ at = 4, do = "blink", gap = 1.0 }]
"#
}
const DODGE: u32 = VS_BUTTON_DODGE;

/// Where he is after `passes` of `dt`, the stick and the button held as said; the world lets him through or not.
fn goes(r: &Run, passes: u64, dt: u64, held: impl Fn(u64) -> u32, stick: [f32; 2], flags: u32, free: bool, targets: &[VsTarget]) -> ([f32; 3], Vec<(u64, VsCommand)>) {
    let (mut at, mut before, mut out) = ([0.0f32; 3], 0, vec![]);
    for n in 0..passes {
        let h = held(n);
        let o = r.step(dt, &[VsActorIn { pressed: h & !before, at, flags, stick, ..goku(h) }], &[], targets);
        before = h;
        if free {
            (0..3).for_each(|k| at[k] += o.actors[0].velocity[k] * dt as f32 / 1e9);
        }
        for c in o.commands {
            if c.kind == VS_COMMAND_BLINK {
                at = c.at;
            }
            out.push((n, c));
        }
    }
    (at, out)
}
fn able() -> Run {
    let r = Run::new();
    assert_eq!(r.load(1, &mobile()), VS_OK);
    r
}

#[test]
fn he_runs_as_long_as_his_button_is_held_where_the_stick_asks() {
    const FOOT: u32 = VS_ACTOR_GROUNDED;
    // 30 m/s less the frame he begins at and the two he gathers himself, whatever the rate of the host.
    for dt in [STEP_NS, STEP_NS * 2, 25_000_000] {
        let r = able();
        let passes = 500_000_000 / dt;
        let (at, all) = goes(&r, passes, dt, |_| DODGE, [0.0; 2], FOOT, true, &[]);
        let steps = passes * dt / STEP_NS;
        assert!((at[1] - (steps - 3) as f32 * 0.5).abs() < 0.51 && at[0] == 0.0, "{dt}: {at:?}");
        assert_eq!(clips(&r, &all), ["run"]);
    }
    // To his right.
    let (at, _) = goes(&able(), 30, STEP_NS, |_| DODGE, [1.0, 0.0], FOOT, true, &[]);
    assert!(at[0] > 13.0 && at[1].abs() < 0.01, "{at:?}");
    // Let go, he stops; what it takes is taken a second.
    let r = able();
    let all = goes(&r, 60, STEP_NS, |n| if n < 30 { DODGE } else { 0 }, [0.0; 2], FOOT, true, &[]).1;
    assert_eq!(clips(&r, &all), ["run", "stop"]);
    assert!((has(&r).energy - (250.0 - 50.0 + 30.0)).abs() < 6.0, "{}", has(&r).energy);
    // Nothing left: he stops by himself. A wall: too.
    let r = able();
    assert_eq!(clips(&r, &goes(&r, 170, STEP_NS, |_| DODGE, [0.0; 2], FOOT, true, &[]).1), ["run", "stop"]);
    let r = able();
    let all = goes(&r, 30, STEP_NS, |_| DODGE, [0.0; 2], FOOT, false, &[]).1;
    assert_eq!(clips(&r, &all), ["run", "stop"]);
}

#[test]
fn the_end_of_a_movement_is_left_by_the_stick_and_no_sooner() {
    let r = Run::new();
    assert_eq!(r.load(1, &mobile().replace("clip = \"stop\"\nframes = 5", "clip = \"stop\"\nframes = 60\nleaves = 20")), VS_OK);
    // He runs, lets go and stops: sixty frames of it, or twenty for someone who walks on.
    let over = |stick: [f32; 2]| {
        let r = Run::new();
        assert_eq!(r.load(1, &mobile().replace("clip = \"stop\"\nframes = 5", "clip = \"stop\"\nframes = 60\nleaves = 20")), VS_OK);
        let all = goes(&r, 120, STEP_NS, |n| if n < 10 { DODGE } else { 0 }, stick, VS_ACTOR_GROUNDED, true, &[]).1;
        let at = |kind: u32, skip: usize| all.iter().filter(|c| c.1.kind == kind).nth(skip).map(|c| c.0).unwrap();
        at(VS_COMMAND_OVER, 0) - at(VS_COMMAND_PLAY, 1)
    };
    let (still, walks) = (over([0.0; 2]), over([0.0, 1.0]));
    assert!((59..=61).contains(&still) && (19..=21).contains(&walks), "{still} {walks}");
}

#[test]
fn he_goes_to_the_one_he_looks_at_and_stops_at_arm_s_length() {
    // One near beside him, one far ahead and up: the one he looks at; with nobody near his aim, the run.
    let him = [man(7, [0.5, 30.0, 0.0]), man(8, [3.0, 1.0, 0.0])];
    for dt in [STEP_NS, 25_000_000] {
        let r = able();
        let (at, all) = goes(&r, 1_000_000_000 / dt, dt, |n| if n < 3 { DODGE } else { 0 }, [0.0; 2], 0, true, &him);
        assert_eq!(clips(&r, &all), ["chase", "stop"], "{dt}");
        let left = (at[0] - 0.5).hypot(at[1] - 30.0);
        assert!((0.8..=1.3).contains(&left), "{dt}: {left} m from him");
    }
    let r = able();
    assert_eq!(clips(&r, &goes(&r, 10, STEP_NS, |_| DODGE, [0.0; 2], 0, true, &him[1..]).1), ["run"]);
}

#[test]
fn asked_again_he_is_behind_him_at_once() {
    let r = able();
    let him = [man(7, [0.0, 30.0, 0.0])];
    let (at, all) = goes(&r, 60, STEP_NS, |n| if n < 3 || (8..11).contains(&n) { DODGE } else { 0 }, [0.0; 2], VS_ACTOR_GROUNDED, true, &him);
    let blink = all.iter().find(|c| c.1.kind == VS_COMMAND_BLINK).expect("a blink").1;
    // He looks to -y: behind him is past him, a metre from his side; he then looks at his back.
    assert_eq!((blink.target, blink.way), (7, [0.0, -1.0, 0.0]));
    assert!((at[1] - 31.35).abs() < 0.01 && at == blink.at, "{at:?}");
    // 200 paid once; one second of what comes back by itself.
    assert!((has(&r).energy - 110.0).abs() < 2.0, "{}", has(&r).energy);
}

#[test]
fn one_he_goes_behind_gone_meanwhile_he_is_back_where_he_was_and_it_is_said() {
    let r = Run::new();
    assert_eq!(r.load(1, &mobile().replace(r#"events = [{ at = 4, do = "blink", gap = 1.0 }]"#, r#"events = [{ at = 2, do = "leave" }, { at = 8, do = "blink", gap = 1.0 }]"#)), VS_OK);
    for there in [true, false] {
        let (mut at, mut before, mut away, mut blink) = ([0.0f32; 3], 0, 0, None);
        for n in 0..60u64 {
            let h = if n < 3 || (8..11).contains(&n) { DODGE } else { 0 };
            let him = [man(7, [0.0, 30.0, 0.0])];
            let o = r.step(STEP_NS, &[VsActorIn { pressed: h & !before, at, flags: VS_ACTOR_GROUNDED, ..goku(h) }], &[], if there || away == 0 { &him } else { &[] });
            before = h;
            away += o.actors[0].away;
            (0..3).for_each(|k| at[k] += o.actors[0].velocity[k] * STEP_NS as f32 / 1e9);
            if let Some(c) = o.commands.iter().find(|c| c.kind == VS_COMMAND_BLINK) {
                assert!(blink.is_none(), "twice");
                blink = Some((c.target, (0..3).map(|k| (c.at[k] - at[k]).powi(2)).sum::<f32>().sqrt()));
                at = c.at;
            }
        }
        let (target, far) = blink.expect("a blink, whatever became of the target");
        assert_eq!((target, away), (if there { 7 } else { 0 }, 6), "{there}");
        assert!(if there { far > 20.0 } else { far < 0.1 }, "{there}: {far} m");
        // All over before the next.
        for _ in 0..300 {
            r.step(STEP_NS, &[VsActorIn { at, flags: VS_ACTOR_GROUNDED, ..goku(0) }], &[], &[]);
        }
    }
}

#[test]
fn a_step_goes_its_own_path_from_where_he_stood() {
    for dt in [STEP_NS, STEP_NS * 2, 40_000_000] {
        let r = able();
        let (at, all) = goes(&r, 600_000_000 / dt, dt, |n| if n < 2 { DODGE } else { 0 }, [-1.0, 0.0], VS_ACTOR_GROUNDED, true, &[]);
        assert_eq!(clips(&r, &all), ["side"]);
        assert!((at[0] + 2.0).abs() < 0.02 && (at[1] - 0.5).abs() < 0.02, "{dt}: {at:?}");
    }
    // The one of the air, only there.
    for (flags, clip) in [(0, "air"), (VS_ACTOR_GROUNDED, "run")] {
        let r = able();
        assert_eq!(clips(&r, &goes(&r, 3, STEP_NS, |_| DODGE, [0.0, -1.0], flags, true, &[]).1), [clip]);
    }
}

/// A lock and techniques on top of it (no game's numbers).
fn locking() -> String {
    mobile() + r#"
[lock]
far = 60.0
near = 6.0
cone = 0.5
lost_frames = 20
[action.ray]
clip = "ray"
frames = 30
commits = true
face = "target"
events = [{ at = 10, do = "fire", hand = "both", shot = ["big"] }]
[[technique]]
slot = 0
name = "Ray"
kind = "special"
energy = 200
to = "ray"
[[technique]]
slot = 2
name = "Great one"
kind = "ultimate"
powered = true
energy = 500
host = "great"
[[technique]]
slot = 1
name = "Hold"
kind = "special"
energy = 100
target = 8.0
host = "hold"
[[technique]]
slot = 3
name = "Later"
kind = "support"
stocks = 1
"#
}
fn locks() -> Run {
    let r = Run::new();
    assert_eq!(r.load(1, &locking()), VS_OK);
    r
}
impl Run {
    fn techniques(&self) -> Vec<VsTechnique> {
        let mut v = vec![VsTechnique { slot: 99, why: 0, energy: 0.0, stocks: 0.0, powered: 0, target: 0, running: 0, name: [0; 48], kind: [0; 16] }; 8];
        let n = unsafe { vs_techniques(self.0, 1, v.as_mut_ptr(), 8) };
        assert!(n >= 0, "{n}");
        v.truncate(n as usize);
        v
    }
    /// One pass: the buttons pressed, the technique asked.
    fn pass(&self, pressed: u32, ask: u32, stick: [f32; 2], targets: &[VsTarget]) -> Out {
        self.step(STEP_NS, &[VsActorIn { pressed, ask, stick, ..goku(pressed) }], &[], targets)
    }
}
fn word(b: &[u8]) -> &str {
    std::str::from_utf8(b).unwrap().trim_end_matches('\0')
}

#[test]
fn he_locks_on_changes_and_loses_him_cleanly() {
    let r = locks();
    let locked = |o: &Out| o.commands.iter().filter(|c| c.kind == VS_COMMAND_LOCK).map(|c| (c.target, c.extra)).collect::<Vec<_>>();
    // Nobody: said why, and nothing is locked.
    let o = r.pass(VS_BUTTON_LOCK, 0, [0.0; 2], &[]);
    assert!(locked(&o).is_empty() && o.commands.iter().any(|c| c.kind == VS_COMMAND_REFUSED && c.value == VS_BUTTON_LOCK && c.extra == VS_WHY_TARGET));
    let all = [man(7, [1.0, 20.0, 0.0]), man(8, [12.0, 16.0, 0.0]), man(9, [-9.0, 16.0, 0.0])];
    let o = r.pass(VS_BUTTON_LOCK, 0, [0.0; 2], &all);
    assert_eq!((locked(&o), o.actors[0].locked), (vec![(7, 0)], 7));
    // The next one that way, and back; none further that way.
    assert_eq!(locked(&r.pass(VS_BUTTON_LOCK_RIGHT, 0, [0.0; 2], &all)), [(8, 0)]);
    assert!(locked(&r.pass(0, 0, [0.0; 2], &all)).is_empty());
    assert_eq!(locked(&r.pass(VS_BUTTON_LOCK_LEFT, 0, [0.0; 2], &all)), [(7, 0)]);
    assert_eq!(locked(&r.pass(VS_BUTTON_LOCK_LEFT, 0, [0.0; 2], &all)), [(9, 0)]);
    // Out of the list for an instant he is kept, longer he is lost, and that is said once.
    let mut said = vec![];
    for n in 0..60 {
        let o = r.pass(0, 0, [0.0; 2], if n < 5 || n >= 10 { &all[..2] } else { &all });
        said.extend(locked(&o).into_iter().map(|l| (n, l)));
    }
    assert!(matches!(said[..], [(n, (0, 1))] if (28..34).contains(&n)), "{said:?}");
    // Too far: lost at once. Asked again while locked: let go.
    assert_eq!(locked(&r.pass(VS_BUTTON_LOCK, 0, [0.0; 2], &all)), [(7, 0)]);
    assert_eq!(locked(&r.pass(0, 0, [0.0; 2], &[man(7, [0.0, 90.0, 0.0])])), [(0, 1)]);
    r.pass(VS_BUTTON_LOCK, 0, [0.0; 2], &all);
    assert_eq!(locked(&r.pass(VS_BUTTON_LOCK, 0, [0.0; 2], &all)), [(0, 0)]);
}

#[test]
fn locked_on_he_moves_about_the_other_and_faces_him() {
    // The other is on his right while he looks ahead: the stick's right, seen along the aim, is toward him.
    let r = locks();
    let him = [man(7, [4.0, 1.0, 0.0])];
    r.pass(VS_BUTTON_LOCK, 0, [0.0; 2], &him);
    let o = r.pass(0, 0, [0.0; 2], &him);
    assert_eq!(o.actors[0].locked, 7);
    // Ahead on the stick is now his left as he faces the other: the step to the side, round him.
    let o = r.pass(DODGE, 0, [0.0, 1.0], &him);
    assert_eq!(clips(&r, &o.commands.iter().map(|c| (0, *c)).collect::<Vec<_>>()), ["side"]);
    let face = r.pass(0, 0, [0.0, 1.0], &him).actors[0].facing;
    assert!(face[0] > 0.9 && face[1] > 0.1, "{face:?}");
    // The chase goes for the locked one, not for the one in front.
    let r = locks();
    let two = [man(7, [1.0, 20.0, 0.0]), man(8, [12.0, 16.0, 0.0])];
    r.pass(VS_BUTTON_LOCK, 0, [0.0; 2], &two);
    r.pass(VS_BUTTON_LOCK_RIGHT, 0, [0.0; 2], &two);
    let mut o = r.pass(DODGE, 0, [0.0; 2], &two);
    for _ in 0..3 {
        o = r.pass(0, 0, [0.0; 2], &two);
    }
    assert_eq!(o.actors[0].target, 8);
}

#[test]
fn the_stick_says_its_nearest_direction() {
    // A little more to the left than behind, not all the way: to the left.
    for (stick, clip) in [([-0.4, -0.3], "side"), ([-0.38, -0.42], "air"), ([-0.2, 0.1], "run")] {
        let r = able();
        let o = r.step(STEP_NS, &[VsActorIn { pressed: DODGE, stick, ..goku(DODGE) }], &[], &[]);
        assert_eq!(clips(&r, &o.commands.iter().map(|c| (0, *c)).collect::<Vec<_>>())[..1], [clip], "{stick:?}");
    }
}

#[test]
fn its_techniques_say_what_they_cost_and_why_not_now() {
    let r = locks();
    assert_eq!(unsafe { vs_techniques(r.0, 1, core::ptr::null_mut(), 0) }, VS_BAD_ARGUMENT, "nobody there yet");
    r.pass(0, 0, [0.0; 2], &[]);
    let t = r.techniques();
    assert_eq!(t.iter().map(|t| (t.slot, word(&t.name), word(&t.kind))).collect::<Vec<_>>(), [(0, "Ray", "special"), (1, "Hold", "special"), (2, "Great one", "ultimate"), (3, "Later", "support")]);
    assert_eq!(t[0].why, 0);
    assert_eq!(t[1].why, VS_WHY_TARGET);
    assert_eq!(t[2].why & VS_WHY_POWER, VS_WHY_POWER);
    assert_eq!(t[3].why & VS_WHY_MISSING, VS_WHY_MISSING);
    // Asked with nobody there: refused, once, with the reason it was shown with.
    let o = r.pass(0, 2, [0.0; 2], &[]);
    assert!(matches!(o.commands[..], [VsCommand { kind: VS_COMMAND_REFUSED, target: 2, extra: VS_WHY_TARGET, value: 0, .. }]), "{:?}", o.commands);
    // Somebody near: the host's to do, and for whom; nothing is paid until it says so.
    let him = [man(7, [0.0, 6.0, 0.0])];
    let before = r.pass(0, 0, [0.0; 2], &him).actors[0].energy;
    let o = r.pass(0, 2, [0.0; 2], &him);
    let c = o.commands.iter().find(|c| c.kind == VS_COMMAND_TECHNIQUE).unwrap();
    assert_eq!((c.value, c.target, r.name(3, c.value).as_str()), (1, 7, "hold"));
    assert!(o.actors[0].energy >= before);
    // Locked on somebody out of its reach: too far, though another is near.
    let two = [man(7, [0.0, 6.0, 0.0]), man(8, [12.0, 16.0, 0.0])];
    r.pass(VS_BUTTON_LOCK, 0, [0.0; 2], &two);
    r.pass(VS_BUTTON_LOCK_RIGHT, 0, [0.0; 2], &two);
    assert_eq!(r.techniques()[1].why, VS_WHY_FAR);
    // The moveset's own: paid and begun at once, said to be running, and nothing else takes its place meanwhile.
    let o = r.pass(0, 1, [0.0; 2], &two);
    let a = o.actors[0];
    assert!((before - a.energy - 200.0).abs() < 30.0, "{before} {}", a.energy);
    assert_eq!((r.name(2, a.action - 1).as_str(), r.techniques()[0].running), ("ray", 1));
    assert_eq!(r.techniques()[1].why & VS_WHY_BUSY, VS_WHY_BUSY);
    // Asked again too early it waits a little, then says so.
    assert_eq!(unsafe { vs_spend(r.0, 1, 900.0, 0.0, VS_SPEND_GIVE) }, VS_OK);
    let mut why = vec![];
    for n in 0..20 {
        let o = r.pass(0, u32::from(n == 0), [0.0; 2], &two);
        why.extend(o.commands.iter().filter(|c| c.kind == VS_COMMAND_REFUSED).map(|c| (n, c.target, c.extra)));
    }
    assert!(matches!(why[..], [(n, 1, VS_WHY_BUSY)] if n >= 14), "{why:?}");
}

#[test]
fn what_it_does_to_itself_lasts_its_time() {
    let r = Run::new();
    let text = r#"
schema = 1
start = [{ on = "tap", button = "ki", to = "shoot" }, { on = "tap", button = "strike", to = "hit" }]
[energy]
most = 100
start = 10
stocks_most = 5
stocks_start = 5
power_charge_s = 2
power_s = 4
[shot.ball]
damage = 10
speed = 60
life = 1
[blow.fist]
damage = 10
reach = 1.5
react = "stagger"
[blow.wave]
damage = 30
push = 12
reach = 1
react = "launch"
[action.shoot]
clip = "shoot"
frames = 40
events = [{ at = 2, do = "fire", hand = "right", shot = ["ball"] }, { at = 3, do = "fire", hand = "left", shot = ["ball"], yaw = 90 }, { at = 4, do = "fire", hand = "left", shot = ["ball"], pitch = 30 }]
[action.hit]
clip = "hit"
frames = 20
events = [{ at = 2, do = "strike", blow = ["fist"] }]
[action.angry]
clip = "angry"
frames = 10
commits = true
events = [{ at = 5, do = "boost", blows = 2.0, shots = 1.5, seconds = 2 }]
[action.full]
clip = "full"
frames = 10
events = [{ at = 5, do = "gain", energy = 60, power = true }]
[action.feel]
clip = "feel"
frames = 2
events = [{ at = 1, do = "sense", to = "out", seconds = 3 }]
[action.out]
clip = "out"
frames = 10
events = [{ at = 2, do = "blink", gap = 1 }]
[action.feels]
clip = "feels"
frames = 2
events = [{ at = 1, do = "sense", to = ["out", "aside"], seconds = 2, again = true }]
[action.aside]
clip = "aside"
frames = 10
[action.wave]
clip = "wave"
frames = 30
commits = true
events = [{ at = 10, do = "burst", blow = "wave", radius = 6 }]
[[technique]]
slot = 0
name = "Angry"
kind = "support"
to = "angry"
[[technique]]
slot = 1
name = "Full"
kind = "support"
stocks = 3
to = "full"
[[technique]]
slot = 2
name = "Feel"
kind = "support"
to = "feel"
[[technique]]
slot = 4
name = "Feels"
kind = "support"
to = "feels"
[[technique]]
slot = 3
name = "Wave"
kind = "special"
to = "wave"
"#;
    assert_eq!(r.load(1, text), VS_OK);
    let near = [man(7, [0.0, 1.0, 0.0])];
    let run = |n: u32, ask: u32, pressed: u32, flags: u32, targets: &[VsTarget]| -> Vec<(VsCommand, VsActorOut)> {
        (0..n).flat_map(|i| {
            let first = i == 0;
            let o = r.step(16_666_667, &[VsActorIn { ask: if first { ask } else { 0 }, pressed: if first { pressed } else { 0 }, flags: if first { flags } else { 0 }, ..goku(0) }], &[], targets);
            let a = o.actors[0];
            o.commands.into_iter().map(move |c| (c, a)).collect::<Vec<_>>()
        }).collect()
    };
    let damage = |all: &[(VsCommand, VsActorOut)]| all.iter().filter(|c| c.0.kind == VS_COMMAND_HIT).map(|c| c.0.amount).collect::<Vec<_>>();
    assert_eq!(damage(&run(30, 0, STRIKE, 0, &near)), [10.0]);
    run(20, 1, 0, 0, &near);
    assert_eq!(damage(&run(30, 0, STRIKE, 0, &near)), [20.0], "worth twice");
    run(80, 0, 0, 0, &near);
    assert_eq!(damage(&run(30, 0, STRIKE, 0, &near)), [10.0], "two seconds, no more");
    // Full at once, its three stocks gone, and not a fourth.
    let all = run(12, 2, 0, 0, &near);
    let last = all.last().unwrap().1;
    assert!(all.iter().any(|c| c.0.kind == VS_COMMAND_POWER && c.0.amount == 1.0), "{all:?}");
    assert_eq!((last.powered, last.energy, last.stocks), (1, 70.0, 2.0));
    run(260, 0, 0, 0, &near);
    assert!(run(5, 2, 0, 0, &near).iter().any(|c| c.0.kind == VS_COMMAND_REFUSED && c.0.extra == VS_WHY_STOCKS));
    // The next hurt, and that one only, is not one: he is behind him.
    run(10, 3, 0, 0, &near);
    let all = run(12, 0, 0, VS_ACTOR_STRUCK, &near);
    assert!(all.iter().any(|c| c.0.kind == VS_COMMAND_UNTOUCHED) && all.iter().any(|c| c.0.kind == VS_COMMAND_BLINK && c.0.target == 7), "{all:?}");
    assert!(!run(12, 0, 0, VS_ACTOR_STRUCK, &near).iter().any(|c| c.0.kind == VS_COMMAND_UNTOUCHED));
    run(10, 3, 0, 0, &near);
    run(200, 0, 0, 0, &near);
    assert!(!run(12, 0, 0, VS_ACTOR_STRUCK, &near).iter().any(|c| c.0.kind == VS_COMMAND_UNTOUCHED), "felt three seconds");
    // One that goes on: each blow has the next of its answers, until its time is over.
    run(10, 5, 0, 0, &near);
    let answers: Vec<String> = (0..4).flat_map(|_| run(20, 0, 0, VS_ACTOR_STRUCK, &near)).filter(|c| c.0.kind == VS_COMMAND_PLAY).map(|c| r.name(0, c.0.value)).collect();
    assert_eq!(answers, ["out", "aside", "out", "aside"]);
    run(60, 0, 0, 0, &near);
    assert!(!run(12, 0, 0, VS_ACTOR_STRUCK, &near).iter().any(|c| c.0.kind == VS_COMMAND_UNTOUCHED), "two seconds, no more");
    // All round him, not past its edge.
    let all = run(30, 4, 0, 0, &[man(7, [0.0, 5.0, 0.0]), man(8, [0.0, -5.0, 0.0]), man(9, [9.0, 0.0, 0.0])]);
    let hit: Vec<_> = all.iter().filter(|c| c.0.kind == VS_COMMAND_HIT).map(|c| (c.0.target, c.0.way)).collect();
    assert_eq!(hit, [(7, [0.0, 1.0, 0.0]), (8, [0.0, -1.0, 0.0])]);
    // Shots aside and up.
    let ways: Vec<_> = run(30, 0, KI, 0, &[]).iter().filter(|c| c.0.kind == VS_COMMAND_FIRE).map(|c| c.0.way).collect();
    let close = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4);
    assert!(close(ways[0], [0.0, 1.0, 0.0]) && close(ways[1], [1.0, 0.0, 0.0]) && close(ways[2], [0.0, 0.75f32.sqrt(), 0.5]), "{ways:?}");
}

/// In the air his dash goes along the aim, up and down with it, and to the stick's side of it.
#[test]
fn in_the_air_it_runs_along_the_aim() {
    let up = |stick: [f32; 2], flags: u32| {
        let r = able();
        let mut at = [0.0f32; 3];
        for n in 0..30 {
            let o = r.step(STEP_NS, &[VsActorIn { pressed: if n == 0 { DODGE } else { 0 }, at, flags, stick, aim: [0.0, 0.8, 0.6], ..goku(DODGE) }], &[], &[]);
            (0..3).for_each(|k| at[k] += o.actors[0].velocity[k] / 60.0);
        }
        at
    };
    let ahead = up([0.0, 1.0], 0);
    assert!(ahead[1] > 9.0 && (ahead[2] / ahead[1] - 0.75).abs() < 0.01, "{ahead:?}");
    let aside = up([1.0, 0.0], 0);
    assert!(aside[0] > 12.0 && aside[2].abs() < 0.01, "{aside:?}");
    assert!(up([0.0, 1.0], VS_ACTOR_GROUNDED)[2].abs() < 1e-4, "on foot it stays on the ground");
}

/// A shot from over the head: met by someone while his action waits for it, a scene takes the blow's place; else it
/// bursts where it ends, on whoever is near.
#[test]
fn a_shot_that_meets_someone_begins_what_waits_for_it() {
    let text = r#"
schema = 1
start = [{ on = "press", button = "ki", to = "throw" }]
[shot.bomb]
damage = 100
speed = 30
life = 2
radius = 1
blast = "blast"
blast_radius = 8
[blow.blast]
damage = 40
push = 20
reach = 1
react = "launch"
[blow.end]
damage = 70
reach = 1
react = "slam"
[action.throw]
clip = "throw"
frames = 10
face = "foe"
seek_far = 60
cone = 0.94
events = [{ at = 5, do = "fire", hand = "both", shot = ["bomb"], rise = 6 }]
links = [{ on = "met", to = "scene" }, { on = "end", to = "hold" }]
[action.hold]
clip = "hold"
frames = 10
loop = true
links = [{ on = "met", to = "scene" }, { on = "spent", to = "rest" }, { on = "after", after = 300, to = "rest" }]
[action.rest]
clip = "rest"
frames = 4
[action.scene]
clip = "scene"
frames = 20
scene = [[0, 0, -2, 4, 0, 0, 0], [20, 0, -2, 4, 0, 0, 0]]
events = [{ at = 15, do = "hit", blow = "end" }]
"#;
    let play = |targets: &[VsTarget], wall: Option<f32>| {
        let r = Run::new();
        assert_eq!(r.load(1, text), VS_OK);
        let (mut out, mut down) = (vec![], vec![]);
        for n in 0..150u64 {
            let o = r.step(STEP_NS, &[VsActorIn { pressed: if n == 0 { KI } else { 0 }, ..goku(0) }], &down, targets);
            down = o.balls.iter().filter(|p| wall.is_some_and(|y| p.at[1] >= y)).map(|p| VsContact { projectile: p.id, at: p.at, ..Default::default() }).collect();
            out.extend(o.commands.into_iter().map(|c| (n, c)));
        }
        (clips(&r, &out), out)
    };
    let hits = |out: &[(u64, VsCommand)]| out.iter().filter(|c| c.1.kind == VS_COMMAND_HIT).map(|c| (c.1.target, c.1.amount)).collect::<Vec<_>>();
    // On the one ahead: the scene, its blow alone.
    let (did, all) = play(&[man(7, [0.0, 12.0, 0.0]), man(8, [3.0, 12.0, 0.0])], None);
    assert_eq!(did, ["throw", "hold", "scene"]);
    assert_eq!(hits(&all), [(7, 70.0)]);
    let fired = all.iter().find(|c| c.1.kind == VS_COMMAND_FIRE).unwrap().1;
    assert!(fired.at[2] > 5.9 && fired.way[2] < 0.0, "{fired:?}");
    // On the ground beside them: both take its blast, and he is free once it is gone.
    let (did, all) = play(&[man(7, [5.0, 12.0, 0.0]), man(8, [-5.0, 12.0, 0.0]), man(9, [30.0, 12.0, 0.0])], Some(12.0));
    assert_eq!(did, ["throw", "hold", "rest"]);
    assert_eq!(hits(&all), [(7, 40.0), (8, 40.0)]);
}

/// A technique of two: a rush at him, then a scene that holds them both, each blow at its mark, one place after another.
#[test]
fn a_scene_holds_them_both() {
    let text = r#"
schema = 1
start = []
[energy]
most = 100
start = 100
[blow.knock]
damage = 10
reach = 1
react = "stagger"
[blow.last]
damage = 50
push = 30
reach = 1
react = "slam"
[action.dash]
clip = "dash"
frames = 20
loop = true
lunge = 60
seek_far = 50
links = [{ on = "near", target = true, within = 3.0, to = "one" }, { on = "near", to = "miss" }, { on = "after", after = 90, to = "miss" }]
[action.miss]
clip = "miss"
frames = 5
[action.one]
clip = "one"
frames = 30
cost = 30
commits = true
scene = [[0, 0, -2, 0.5, 0, 2, 0], [10, 0, 1, 0, 0, 2, 0], [30, 0, 3, 4, 1, 4, 6]]
looks = [[0, 180], [15, 90]]
events = [{ at = 10, do = "hit", blow = "knock" }, { at = 10, do = "cue", cue = "boom" }]
links = [{ on = "end", to = "two" }]
[action.two]
clip = "two"
frames = 20
commits = true
scene = [[0, 0, -10, 0, 0, 0, 0], [20, 0, -1, 0, 0, 0, -2]]
events = [{ at = 1, do = "leave" }, { at = 6, do = "come" }, { at = 15, do = "hit", blow = "last" }]
[[technique]]
slot = 1
name = "Two of us"
kind = "special"
energy = 60
pays = 30
target = 40
to = "dash"
"#;
    let r = Run::new();
    assert_eq!(r.load(1, text), VS_OK);
    // He looks along y; the other stands at 20 m of him on x, locked by being the nearest ahead.
    let (mut at, mut him) = ([0.0f32; 3], [20.0f32, 0.0, 0.0]);
    let (mut said, mut floor, mut looked) = (Vec::new(), 0.0f32, Vec::new());
    for n in 0..240 {
        let o = r.step(16_666_667, &[VsActorIn { ask: if n == 0 { 2 } else { 0 }, at, aim: [1.0, 0.0, 0.0], facing: [1.0, 0.0, 0.0], ..goku(0) }], &[], &[man(7, him)]);
        let a = o.actors[0];
        (0..3).for_each(|k| at[k] += a.velocity[k] / 60.0);
        for c in &o.commands {
            match c.kind {
                VS_COMMAND_CARRY => {
                    assert_eq!((c.target, a.aloft), (7, a.busy));
                    him = c.at;
                    looked.push(c.way);
                }
                VS_COMMAND_BLINK => at = c.at,
                _ => {}
            }
            if c.kind != VS_COMMAND_CARRY {
                said.push((n, *c, at, him));
            }
        }
        floor = floor.max(him[2]);
        if said.iter().any(|s| s.1.kind == VS_COMMAND_OVER) {
            break;
        }
    }
    let hits: Vec<_> = said.iter().filter(|s| s.1.kind == VS_COMMAND_HIT).collect();
    assert_eq!(hits.iter().map(|h| (h.1.target, h.1.amount, h.1.extra)).collect::<Vec<_>>(), [(7, 10.0, VS_REACT_STAGGER), (7, 50.0, VS_REACT_SLAM)], "{said:?}");
    // Whom it is done to looks at him, then to the right of the scene's way; along it in the scene that says nothing.
    looked.dedup_by(|a, b| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01));
    let ways = [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]];
    assert!(looked.len() == 3 && looked.iter().zip(ways).all(|(a, b)| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01)), "{looked:?}");
    // At the blow he stands a metre before the other, who went up six metres, then down two from there.
    let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 0.3);
    assert!(near(hits[0].2, [19.0, 0.0, 0.0]), "{:?}", hits[0]);
    assert!((floor - 6.0).abs() < 0.01 && near(him, [22.0, -1.0, 4.6]), "{floor} {him:?}");
    let come = said.iter().find(|s| s.1.kind == VS_COMMAND_BLINK).unwrap();
    assert!(near(come.1.at, [22.0 - 7.3, -1.0, 6.0]), "{come:?}");
    let cue = said.iter().find(|s| s.1.kind == VS_COMMAND_CUE).unwrap();
    assert_eq!(cue.0, hits[0].0);
    assert!(said.last().unwrap().1.kind == VS_COMMAND_OVER && has(&r).energy == 40.0, "half as it began, half as it touched: {}", has(&r).energy);
    // Nobody left to play it with: over at once.
    let r = Run::new();
    assert_eq!(r.load(1, text), VS_OK);
    let mut over = 0;
    for n in 0..60 {
        let him = man(7, [2.0, 0.0, 0.0]);
        let o = r.step(16_666_667, &[VsActorIn { ask: if n == 0 { 2 } else { 0 }, aim: [1.0, 0.0, 0.0], ..goku(0) }], &[], if n < 15 { std::slice::from_ref(&him) } else { &[] });
        over += o.commands.iter().filter(|c| c.kind == VS_COMMAND_OVER).count();
    }
    assert_eq!((over, has(&r).busy), (1, 0));
}

/// The player's session of 12/12, 20:10: a sequence broke off as soon as its target died or was not shown for a pass, and
/// put him under the ground where the game waits out of sight. It goes on over a gap, however far it takes them; a heavy
/// blow in its midst does not let go; nobody is put lower than where it began.
#[test]
fn a_sequence_goes_on_to_its_last_blow() {
    let text = r#"
schema = 1
start = [{ on = "press", button = "strike", target = true, to = "one" }]
[blow.throw]
damage = 10
push = 20
reach = 1
react = "launch"
[action.one]
clip = "one"
frames = 30
seek_far = 5
commits = true
scene = [[0, 0, -2, 0, 0, 0, 0], [30, 0, -2, 0, 0, 80, 60]]
events = [{ at = 5, do = "hit", blow = "throw" }, { at = 20, do = "hit", blow = "throw" }]
links = [{ on = "end", to = "two" }]
[action.two]
clip = "two"
frames = 30
commits = true
scene = [[0, 0, -8, -65, 0, 0, 0], [30, 0, -1, 0, 0, 0, 0]]
events = [{ at = 1, do = "leave" }, { at = 2, do = "come" }, { at = 20, do = "hit", blow = "throw" }, { at = 25, do = "hit", blow = "throw" }]
"#;
    // Shown all along; not for 30 steps in its midst; never again.
    for (hidden, whole) in [(0..0, true), (12..42, true), (12..400, false)] {
        let r = Run::new();
        assert_eq!(r.load(1, text), VS_OK);
        let (mut at, mut him) = ([0.0f32, 0.0, 10.0], [0.0f32, 2.0, 10.0]);
        let (mut hits, mut over, mut far) = (Vec::new(), None, 0.0f32);
        for n in 0..160 {
            let there = [man(7, him)];
            let o = r.step(16_666_667, &[VsActorIn { at, floor: 10.0, pressed: if n == 1 { VS_BUTTON_STRIKE } else { 0 }, aim: [0.0, 1.0, 0.0], facing: [0.0, 1.0, 0.0], ..goku(0) }], &[], if hidden.contains(&n) { &[] } else { &there });
            (0..3).for_each(|k| at[k] += o.actors[0].velocity[k] / 60.0);
            for c in &o.commands {
                match c.kind {
                    VS_COMMAND_CARRY => {
                        // Followed as it goes, in whatever time: no jump between a step and the next.
                        assert!((0..3).all(|k| (c.at[k] - him[k]).abs() < 4.0), "{n}: {:?} {him:?}", c.at);
                        him = c.at;
                    }
                    VS_COMMAND_BLINK => at = c.at,
                    VS_COMMAND_HIT => hits.push((c.target, c.extra)),
                    VS_COMMAND_OVER => over = over.or(Some(n)),
                    _ => {}
                }
            }
            assert!(at[2] > 9.99, "{n}: {at:?}");
            far = far.max(him[1]);
        }
        if whole {
            assert_eq!(hits, [(7, VS_REACT_STAGGER), (7, VS_REACT_STAGGER), (7, VS_REACT_STAGGER), (7, VS_REACT_LAUNCH)], "{hidden:?}");
            assert!(far > 80.0 && over.is_some_and(|n| (58..66).contains(&n)), "{hidden:?}: {far} {over:?}");
        } else {
            assert!(over.is_some_and(|n| (50..56).contains(&n)), "{over:?}");
        }
        assert_eq!(has(&r).busy, 0);
    }
}

#[test]
fn a_button_let_go_is_never_refused() {
    let text = mobile() + r#"
[action.ki_up]
clip = "up"
frames = 10
loop = true
recharge = true
links = [{ on = "free", button = "charge", to = "burst" }, { on = "free", button = "charge", to = "stop" }]
[action.burst]
clip = "burst"
frames = 10
powered = true
"#;
    let text = text.replace("start = [", "start = [{ on = \"held\", button = \"charge\", to = \"ki_up\" },");
    let r = Run::new();
    assert_eq!(r.load(1, &text), VS_OK);
    let all = play(&r, 60, |n| if n < 20 { VS_BUTTON_CHARGE } else { 0 }, &[]);
    assert_eq!(clips(&r, &all), ["up", "stop"]);
    assert!(all.iter().all(|c| c.1.kind != VS_COMMAND_REFUSED), "{all:?}");
}
