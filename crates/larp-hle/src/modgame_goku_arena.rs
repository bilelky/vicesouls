//! Tests only: a whole fight of the plugin's, off the game: GOKU's pass as the title's script runs it (`goku_step`), the
//! combat runtime's DLL, the one he fights (`rival`), on a plain the title would know. Both can be given to the runtime's
//! pilots. What it gives at each picture is what the scene's pass would have drawn.
use super::*;
use larp_modmenu::scene::Scene;
use larp_modmenu::{battle, clips, features};

const ME: (u64, u64) = (1, 2);
/// Where the title has him, the ground's height there, and the ground.
static TITLE: std::sync::Mutex<([f32; 3], fn(f32, f32) -> f32)> = std::sync::Mutex::new(([0.0, 0.0, 1.0], |_, _| 0.0));

extern "C" fn coords(c: *mut NativeCall) {
    let at = TITLE.lock().unwrap().0;
    // SAFETY: the result's room is the caller's (four words).
    unsafe { (*(*c).result, *(*c).result.add(1)) = (pack(at[0], at[1]), u64::from(at[2].to_bits())) };
}
extern "C" fn set_coords(c: *mut NativeCall) {
    // SAFETY: the slots are the caller's (sixteen words).
    let (xy, z) = unsafe { (*(*c).args.add(2), *(*c).args.add(3)) };
    TITLE.lock().unwrap().0 = [f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32), f32::from_bits(z as u32) + 1.027];
    // Put somewhere, he has no speed left.
    if let Some(w) = WEIGHT.lock().unwrap().as_mut() {
        w.0 = 0.0;
    }
}

/// His weight, when the title's own hold of him fails: how fast he falls, the farthest he fell between two passes.
static WEIGHT: std::sync::Mutex<Option<(f32, f32, u64)>> = std::sync::Mutex::new(None);

/// Nothing of the title's holds him any more (the script that did has ended): he falls whenever he is not put somewhere.
pub(crate) fn heavy(on: bool) {
    *WEIGHT.lock().unwrap() = on.then_some((0.0, 0.0, CLOCK.load(Ordering::Relaxed)));
}

/// The farthest he fell between two places he was put at, since the last time this was asked.
pub(crate) fn fell() -> f32 {
    WEIGHT.lock().unwrap().as_mut().map_or(0.0, |w| std::mem::take(&mut w.1))
}

/// The title's time between two passes: he falls, never under the ground.
fn falls(now: u64) {
    static FALLEN: std::sync::Mutex<f32> = std::sync::Mutex::new(0.0);
    let mut w = WEIGHT.lock().unwrap();
    let Some(w) = w.as_mut() else { return };
    let dt = now.saturating_sub(std::mem::replace(&mut w.2, now)).min(100) as f32 / 1000.0;
    let mut fallen = FALLEN.lock().unwrap();
    if w.0 == 0.0 {
        *fallen = 0.0;
    }
    w.0 += 9.81 * dt;
    let mut t = TITLE.lock().unwrap();
    let least = (t.1)(t.0[0], t.0[1]) + 1.0;
    let z = (t.0[2] - w.0 * dt).max(least.min(t.0[2]));
    *fallen += t.0[2] - z;
    w.1 = w.1.max(*fallen);
    t.0[2] = z;
}
extern "C" fn ground_under(c: *mut NativeCall) {
    // SAFETY: as above; the third slot is the caller's own place for the height.
    unsafe {
        let (xy, from) = (*(*c).args, f32::from_bits(*(*c).args.add(1) as u32));
        let z = (TITLE.lock().unwrap().1)(f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32));
        if z <= from {
            *(*(*c).args.add(2) as *mut f32) = z;
            *(*c).result = 1;
        }
    }
}

extern "C" fn player_ped(c: *mut NativeCall) {
    // SAFETY: as above.
    unsafe { (*(*c).result, *(*c).result.add(1)) = ME };
}
/// The way the player looks, whoever is there.
pub(crate) static LOOKS: std::sync::Mutex<Option<[f32; 3]>> = std::sync::Mutex::new(None);

/// Where the other was as the pass began: what asks for the view may hold him already.
static OTHER_WAS: std::sync::Mutex<Option<[f32; 3]>> = std::sync::Mutex::new(None);

/// The view: behind him, at the one he fights.
fn view() -> ([f32; 3], [f32; 3]) {
    let at = TITLE.lock().unwrap().0;
    let way = LOOKS.lock().unwrap().unwrap_or_else(|| norm3(sub3(OTHER_WAS.lock().unwrap().unwrap_or(add3(at, [0.0, 1.0, 0.0], 5.0)), at)));
    (add3(at, way, -4.0), [way[2].asin(), 0.0, (-way[0]).atan2(way[1])])
}
extern "C" fn view_at(c: *mut NativeCall) {
    let p = view().0;
    // SAFETY: as above.
    unsafe { (*(*c).result, *(*c).result.add(1)) = (pack(p[0], p[1]), u64::from(p[2].to_bits())) };
}
extern "C" fn view_turned(c: *mut NativeCall) {
    let p = view().1;
    // SAFETY: as above.
    unsafe { (*(*c).result, *(*c).result.add(1)) = (pack(p[0], p[1]), u64::from(p[2].to_bits())) };
}

/// A wall across the plain, at this far along y: nothing goes through it.
pub(crate) static WALL: std::sync::Mutex<f32> = std::sync::Mutex::new(f32::MAX);
/// The last way asked about: from, to.
static ASKED_WAY: std::sync::Mutex<[[f32; 3]; 2]> = std::sync::Mutex::new([[0.0; 3]; 2]);

extern "C" fn probe(c: *mut NativeCall) {
    // SAFETY: as above.
    unsafe {
        let v = |i: usize| f32::from_bits(*(*c).args.add(i) as u32);
        let high = |i: usize| f32::from_bits((*(*c).args.add(i) >> 32) as u32);
        *ASKED_WAY.lock().unwrap() = [[v(0), high(0), v(1)], [v(2), high(2), v(3)]];
        *(*c).result = 1;
    }
}
extern "C" fn probed(c: *mut NativeCall) {
    let ([from, to], wall) = (*ASKED_WAY.lock().unwrap(), *WALL.lock().unwrap());
    if from[1] >= wall || to[1] <= wall {
        return;
    }
    let at = add3(from, sub3(to, from), (wall - from[1]) / (to[1] - from[1]));
    // SAFETY: the places are the caller's own, of 32 bytes each.
    unsafe {
        let place = |i: usize, p: [f32; 3]| {
            let to = *(*c).args.add(i) as *mut u64;
            (*to, *to.add(1)) = (pack(p[0], p[1]), u64::from(p[2].to_bits()));
        };
        *(*(*c).args.add(1) as *mut u64) = 1;
        place(2, at);
        place(3, [0.0, -1.0, 0.0]);
    }
}

/// The title's natives stood in for.
const STUBS: [(usize, extern "C" fn(*mut NativeCall)); 8] =
    [(N_PROBE, probe), (N_PROBE_RESULT, probed), (N_COORDS, coords), (N_SET_COORDS, set_coords), (N_GROUND_Z, ground_under), (N_PLAYER_PED, player_ped), (N_SHOWN_CAM_COORD, view_at), (N_SHOWN_CAM_ROT, view_turned)];

/// The fight made ready: the title's natives stood in for, SKIN GOKU on in `form`, the battle's lines set (`battle::step`
/// from their first values), the player given to a pilot of this level or left to the keys.
pub(crate) fn enter(form: usize, lines: &[(usize, i32)], piloted: Option<f32>, ground: fn(f32, f32) -> f32) {
    for (n, f) in STUBS {
        NATIVE_AT[n].store(f as *const () as usize, Ordering::Relaxed);
    }
    *TITLE.lock().unwrap() = ([0.0, 0.0, ground(0.0, 0.0) + 1.0], ground);
    features::set_goku_skin(true);
    features::set_goku_form(form);
    for (line, by) in lines {
        battle::step(*line, *by);
    }
    battle::set_on(true);
    *PILOTED.lock().unwrap() = piloted;
}

/// Everything let go, as SKIN GOKU off does.
pub(crate) fn leave(now: u64) {
    battle::set_on(false);
    features::set_goku_skin(false);
    pass(now);
    for (n, _) in STUBS {
        NATIVE_AT[n].store(0, Ordering::Relaxed);
    }
    *PILOTED.lock().unwrap() = None;
    *WALL.lock().unwrap() = f32::MAX;
    CLOCK.store(0, Ordering::Relaxed);
}

/// The player's pilot's level, when he has one.
pub(super) static PILOTED: std::sync::Mutex<Option<f32>> = std::sync::Mutex::new(None);

/// The technique the player asks at the next pass, when nobody plays him (then nothing costs him anything).
pub(crate) static ASKED: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);

/// The same for the other, at its next pass.
pub(crate) static ITS_ASK: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);

/// He pushes his beam against the other's: so many presses since the last pass.
pub(crate) fn pushes(presses: u32) {
    clash::pushed(presses, [0.0; 2]);
}

/// One pass of the script at `now` (ms).
pub(crate) fn pass(now: u64) {
    pass_asking(now, None);
}

/// The same, with one of the menu's functions asked.
pub(crate) fn pass_asking(now: u64, what: Option<F>) {
    CLOCK.store(now, Ordering::Relaxed);
    let there = rival::there();
    *OTHER_WAS.lock().unwrap() = there;
    falls(now);
    goku_step(what.map_or(0, |k| 1u64 << k as u32), ME.0, ME.1);
}

/// Whether a technique or a blow has him.
pub(crate) fn busy() -> bool {
    fight::busy() || GOKU.lock().unwrap().is_some()
}

/// Whether he is out of sight at this pass.
pub(crate) fn hidden() -> bool {
    fight::gone()
}

/// The camera of the source's scene, while one is asked for: where, its turn, its width.
pub(crate) fn scene_view() -> Option<([f32; 3], [f32; 3], f32)> {
    shot_now()
}

/// Where the two are.
pub(crate) fn places() -> ([f32; 3], Option<[f32; 3]>) {
    (TITLE.lock().unwrap().0, rival::there())
}

/// What they both play.
pub(crate) fn clips_now() -> [Option<String>; 2] {
    [clips::HIS.name(), clips::RIVAL.name()]
}

/// What the scene's pass would draw of them now, seen from `camera` with this `rotation` (radians, as the scene has it).
pub(crate) fn picture(camera: [f32; 3], rotation: [f32; 3], fov: f32) -> Scene {
    let now = waypoint_clock();
    let mut scene = Scene { camera, rotation, fov, near: 0.15, orbs: GOKU_ORBS.lock().unwrap().clone(), morphs: morphs_now(), sun: [0.488, -0.390, 0.781, 1.0], ..Default::default() };
    // What washes the view is round the eye that looks here, not the fight's own.
    scene.orbs.iter_mut().filter(|o| o[8] == larp_modmenu::scene::ORB_FLASH).for_each(|o| o[..3].copy_from_slice(&camera));
    let at = TITLE.lock().unwrap().0;
    if let Some(d) = clips::drawn(now).filter(|_| !gone()) {
        let front = f32::from_bits(SUKUNA_FRONT.load(Ordering::Relaxed));
        let (s, c) = if front.is_finite() { front } else { 0.0 }.to_radians().sin_cos();
        let mut joints = [at; larp_modmenu::scene::JOINTS.len()];
        clips::place(&mut joints, &d.pose, [-s, c], 1.0);
        scene.turned.push(d.world.as_ref().map(|(w, share)| clips::turned(w, [-s, c], [at[0], at[1], at[2] + d.pose[0][2]], *share)));
        scene.skeletons.push(joints);
    }
    let its = puppet();
    let mut whose = Vec::new();
    if let Some((model, joints, turned)) = &its {
        scene.puppets.push((*model, *joints));
        scene.puppets_turned.push(turned.clone());
        whose.push(1);
    }
    for (model, joints, turned, who) in stands() {
        whose.push(who);
        scene.puppets.push((model, joints));
        scene.puppets_turned.push(turned);
    }
    scene.held = held(0, &whose);
    scene.props = things_now();
    scene.cards = cards_now(&scene.view(), [scene.skeletons.first(), its.as_ref().map(|r| &r.1)]);
    scene.lights = lights_now(&scene.cards, &mut scene.orbs);
    scene
}

/// `LARP_TEST_RUNNER=1`, with `LARP_MOD_CHARACTERS`: a folder where GOKU has a run of his own (`gk_base_run`) or none. He
/// stands, the title walks him, runs him, has him jump as he runs, then stops him; each pass as the title's script runs it.
#[test]
fn one_who_has_a_run_of_his_own_is_drawn_with_it_when_the_title_runs_him() {
    use larp_modmenu::remote;
    /// A runtime that has nothing to say: nobody fights.
    struct Nobody;
    impl remote::Runtime for Nobody {
        fn load(&self, _: u32, _: &str) -> bool {
            true
        }
        fn step(&self, _: u64, bodies: &[remote::Body], _: &[remote::Target], _: &[(u32, [f32; 3])]) -> Option<Vec<remote::Answer>> {
            Some(vec![remote::Answer::default(); bodies.len()])
        }
        fn spend(&self, _: remote::Cost, _: bool) -> Option<bool> {
            None
        }
    }
    static RUNS: AtomicBool = AtomicBool::new(false);
    static JUMPS: AtomicBool = AtomicBool::new(false);
    extern "C" fn jumping(c: *mut NativeCall) {
        // SAFETY: the result's room is the caller's.
        unsafe { *(*c).result = u64::from(JUMPS.load(Ordering::Relaxed)) };
    }
    extern "C" fn running(c: *mut NativeCall) {
        // SAFETY: the result's room is the caller's.
        unsafe { *(*c).result = u64::from(RUNS.load(Ordering::Relaxed)) };
    }
    if std::env::var_os("LARP_TEST_RUNNER").is_none() {
        return;
    }
    remote::install(&Nobody);
    enter(0, &[], None, |_, _| 0.0);
    battle::set_on(false);
    NATIVE_AT[N_RUNNING].store(running as *const () as usize, Ordering::Relaxed);
    NATIVE_AT[N_IS_JUMPING].store(jumping as *const () as usize, Ordering::Relaxed);
    // His nodes are read on a thread of their own.
    (0..200).take_while(|_| features::goku_nodes().is_none()).for_each(|_| std::thread::sleep(std::time::Duration::from_millis(20)));
    assert!(features::goku_nodes().is_some() && larp_modmenu::forms::form(0).is_some(), "his files are not in that folder");
    let has = clips::there("gk_base_run");
    let mut now = 1_000;
    // So many passes at this speed, jumping at `up` from the first: what was drawn at each.
    let mut go = |passes: u32, speed: f32, up: f32| -> Vec<String> {
        RUNS.store(speed > 2.0, Ordering::Relaxed);
        (0..passes)
            .map(|i| {
                now += 16;
                let t = i as f32 * 0.016;
                let mut at = TITLE.lock().unwrap();
                (at.0[1], at.0[2]) = (at.0[1] + speed * 0.016, 1.0 + (up * t - 4.9 * t * t).max(0.0));
                drop(at);
                JUMPS.store(up > 0.0 && t < 0.4, Ordering::Relaxed);
                pass(now);
                clips::HIS.name().unwrap_or_default()
            })
            .collect()
    };
    let last = |v: &[String]| v.last().unwrap().clone();
    assert_eq!(last(&go(60, 0.0, 0.0)), "gk_base_guard");
    let walk = go(60, 1.5, 0.0);
    assert_eq!(last(&walk), "", "the title's own walk");
    let run = go(120, 5.0, 0.0);
    let (its, leap, again, stop) = (if has { "gk_base_run" } else { "" }, go(50, 5.0, 4.0), go(60, 5.0, 0.0), go(60, 0.0, 0.0));
    eprintln!("run {has}: drawn {} passes of 120; then {:?}", run.iter().filter(|n| n.ends_with("_run")).count(), leap.iter().fold(Vec::<&String>::new(), |mut v, n| { if v.last() != Some(&n) { v.push(n) } v }));
    assert!(run[30..].iter().all(|n| n == its), "{run:?}");
    assert!(leap.iter().any(|n| n == "gk_base_jump_loop"), "{leap:?}");
    assert!(last(&again) == its && last(&stop) == "gk_base_guard" && !walk.iter().any(|n| n.ends_with("_run")), "{again:?} {stop:?}");
    [N_RUNNING, N_IS_JUMPING].iter().for_each(|n| NATIVE_AT[*n].store(0, Ordering::Relaxed));
    leave(now + 16);
}
