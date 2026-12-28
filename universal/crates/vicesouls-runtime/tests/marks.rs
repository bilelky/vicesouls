//! What lasts on somebody, changing places, a great body round its actor, walls: on our own fighter (marks.toml).
mod world;
use ViceSoulsRuntime::abi::*;
use world::{LIFE, World};

const SET: &str = include_str!("marks.toml");

fn ring() -> World {
    World::new([SET; 2])
}
fn run(w: &mut World, n: usize) -> Vec<VsCommand> {
    (0..n)
        .flat_map(|_| {
            w.pass();
            w.told.clone()
        })
        .collect()
}
fn asks(w: &mut World, who: usize, slot: u32, n: usize) -> Vec<VsCommand> {
    w.bodies[who].now.ask = slot + 1;
    run(w, n)
}
fn marks(all: &[VsCommand]) -> Vec<(u64, bool)> {
    all.iter().filter(|c| c.kind == VS_COMMAND_MARK).map(|c| (c.target, c.amount > 0.0)).collect()
}
fn life(w: &World, who: usize) -> f32 {
    w.bodies[who].out.life
}

#[test]
fn a_fire_burns_for_its_time_and_disturbs_nothing() {
    let mut w = ring();
    run(&mut w, 2);
    let all = asks(&mut w, 0, 0, 30);
    assert_eq!(marks(&all), [(102, true)]);
    run(&mut w, 30);
    // What he does goes on under it.
    w.bodies[1].now.pressed = VS_BUTTON_STRIKE;
    let all = run(&mut w, 240);
    let burnt: Vec<_> = all.iter().filter(|c| c.kind == VS_COMMAND_HIT && c.extra == VS_REACT_NONE).collect();
    assert!(burnt.iter().all(|c| c.target == 102 && c.amount == 20.0 && c.flags & VS_HIT_ACTOR != 0), "{burnt:?}");
    assert_eq!(marks(&all), [(102, false)]);
    assert_eq!(life(&w, 1), LIFE - 10.0 - 8.0 * 20.0);
    assert!(w.played.contains(&(2, "cut".into())), "a burn does not break what he does: {:?}", w.played);
    assert_eq!(w.played.iter().filter(|p| **p == (2, "hurt".into())).count(), 1, "the blow alone makes him reel");
    // Nothing is left of it.
    run(&mut w, 200);
    assert_eq!(life(&w, 1), LIFE - 170.0);
}

#[test]
fn a_fire_again_begins_again_and_resting_puts_it_out() {
    let mut w = ring();
    run(&mut w, 2);
    asks(&mut w, 0, 0, 60);
    let all = asks(&mut w, 0, 0, 40);
    // One fire at a time, however often it is lit.
    assert_eq!(marks(&all), [(102, true)]);
    w.bodies[1].now.held = VS_BUTTON_CHARGE;
    w.bodies[1].now.pressed = VS_BUTTON_CHARGE;
    let all = run(&mut w, 10);
    assert_eq!(marks(&all), [(102, false)]);
    let left = life(&w, 1);
    run(&mut w, 300);
    assert_eq!(life(&w, 1), left);
}

#[test]
fn a_fire_may_be_the_end_and_a_new_fight_puts_it_out() {
    let mut w = ring();
    run(&mut w, 2);
    w.bodies[1].now.life = 40.0;
    w.bodies[1].now.flags |= VS_ACTOR_WHOLE;
    run(&mut w, 1);
    let all = asks(&mut w, 0, 0, 200);
    assert!(all.iter().any(|c| c.kind == VS_COMMAND_HIT && c.flags & VS_HIT_OUT != 0) && w.bodies[1].out.out == 1);
    assert_eq!(w.bodies[1].clip, "ko");
    assert_eq!(marks(&all).last(), Some(&(102, false)));
    w.bodies[1].now.flags |= VS_ACTOR_WHOLE;
    run(&mut w, 2);
    asks(&mut w, 0, 0, 20);
    w.bodies[1].now.flags |= VS_ACTOR_WHOLE;
    let all = run(&mut w, 200);
    assert_eq!(marks(&all), [(102, false)]);
    assert_eq!(life(&w, 1), 40.0);
}

#[test]
fn a_stare_holds_one_alone_until_a_blow_a_struggle_or_its_end() {
    let held = |struggles: bool, strikes: bool| {
        let mut w = ring();
        run(&mut w, 2);
        asks(&mut w, 0, 1, 15);
        assert_eq!((w.bodies[1].out.bound, w.bodies[1].clip.as_str()), (1, "stands"));
        // The one who stares is as free as ever: time goes on for him.
        assert_eq!((w.bodies[0].out.stopped, w.bodies[1].out.stopped, w.bodies[0].out.bound), (0, 0, 0));
        let mut n = 0;
        while w.bodies[1].out.bound == 1 {
            if struggles && n % 6 == 0 {
                w.bodies[1].now.pressed = VS_BUTTON_STRIKE;
            }
            if strikes && n == 30 {
                w.bodies[0].now.at = [0.0, w.bodies[1].now.at[1] - 1.0, 0.0];
                w.bodies[0].now.pressed = VS_BUTTON_STRIKE;
            }
            w.pass();
            assert!(w.played.iter().all(|p| p.0 != 2 || p.1 != "cut"), "held, he strikes nobody");
            n += 1;
            assert!(n < 400);
        }
        // His own again at once.
        run(&mut w, 60);
        w.bodies[1].now.pressed = VS_BUTTON_STRIKE;
        run(&mut w, 3);
        assert_eq!(w.bodies[1].clip, "cut");
        n
    };
    let (whole, less, broken) = (held(false, false), held(true, false), held(false, true));
    assert!((165..=180).contains(&whole) && less < whole / 2 + 20 && (30..60).contains(&broken), "{whole} {less} {broken}");
}

#[test]
fn who_stares_lets_go_when_hurt_and_a_passer_by_is_held_by_the_host() {
    let mut w = ring();
    run(&mut w, 2);
    asks(&mut w, 0, 1, 40);
    w.bodies[0].now.wound = 10.0;
    let all = run(&mut w, 3);
    assert_eq!((marks(&all), w.bodies[1].out.bound), (vec![(102, false)], 0));
    // One of the host's: the blow says for how long.
    let mut w = ring();
    run(&mut w, 2);
    (w.bodies[1].now.body, w.bodies[1].now.life) = (0, 0.0);
    w.others.push(VsTarget { id: 7, flags: VS_TARGET_BODY, radius: 0.35, at: [0.0, 3.0, 0.0], ..Default::default() });
    let all = asks(&mut w, 0, 1, 15);
    let hit = all.iter().find(|c| c.kind == VS_COMMAND_HIT).unwrap();
    assert!(hit.target == 7 && hit.extra == VS_REACT_BIND && (hit.push - 3.0).abs() < 0.02, "{hit:?}");
}

#[test]
fn two_change_places_and_none_is_anywhere_else() {
    let mut w = ring();
    run(&mut w, 2);
    w.bodies[1].now.at = [4.0, 6.0, 0.0];
    run(&mut w, 1);
    let (a, b) = (w.bodies[0].now.at, w.bodies[1].now.at);
    w.bodies[1].now.pressed = VS_BUTTON_STRIKE;
    w.bodies[0].now.ask = 3;
    let mut cut = false;
    for _ in 0..40 {
        let was = (w.bodies[0].now.at, w.bodies[1].now.at);
        w.pass();
        if w.told.iter().any(|c| c.kind == VS_COMMAND_PUT) {
            cut = true;
            let near = |x: [f32; 3], y: [f32; 3]| (0..3).all(|i| (x[i] - y[i]).abs() < 0.15);
            assert!(near(w.bodies[0].now.at, was.1) && near(w.bodies[1].now.at, was.0), "{was:?} {:?} {:?}", w.bodies[0].now.at, w.bodies[1].now.at);
            assert!(near(w.bodies[0].now.at, b) || near(was.1, w.bodies[0].now.at));
            let _ = a;
            assert_eq!(w.told.iter().filter(|c| c.kind == VS_COMMAND_OVER && c.actor == 2).count(), 1, "his blow is broken off");
        }
    }
    assert!(cut);
    // One whom nothing moves stays, and so does the other.
    w.bodies[1].now.flags |= VS_ACTOR_FEARLESS;
    let was = w.bodies[0].now.at;
    let all = asks(&mut w, 0, 2, 40);
    assert!(!all.iter().any(|c| c.kind == VS_COMMAND_PUT));
    assert!(all.iter().any(|c| c.kind == VS_COMMAND_BLINK && c.target == 0) && w.bodies[0].now.at == was);
}

#[test]
fn it_changes_places_with_a_double() {
    let mut w = ring();
    run(&mut w, 2);
    w.bodies[1].now.at = [0.0, 30.0, 0.0];
    asks(&mut w, 0, 6, 31);
    let was = w.bodies[0].now.at;
    let all = asks(&mut w, 0, 7, 8);
    let there = all.iter().find(|c| c.kind == VS_COMMAND_BLINK).unwrap();
    assert!(there.target != 0 && there.at != was && w.bodies[0].now.at == there.at);
    assert!(!all.iter().any(|c| c.kind == VS_COMMAND_PUT));
}

#[test]
fn no_double_the_host_cannot_show_is_ever_there() {
    for shows in [0, 1, 3, 4, 7, 16] {
        let mut w = ring();
        w.bodies[0].now.shows = shows;
        run(&mut w, 2);
        let mut most = 0;
        let mut struck = 0;
        for n in 0..400 {
            if n % 60 == 0 {
                w.bodies[0].now.ask = 7;
            }
            w.pass();
            // Those on their way out strike nobody: a host short of room shows those that are there.
            let there = w.helpers.iter().filter(|h| w.name(h.set, h.clip) != "gone").count();
            most = most.max(there);
            assert!(there <= shows as usize, "{there} there, {shows} can be shown");
            struck += w.told.iter().filter(|c| c.kind == VS_COMMAND_HIT && c.actor == 1).count();
        }
        assert_eq!(most, shows.min(7).max(if shows > 7 { most as u32 } else { 0 }) as usize);
        assert_eq!(struck > 0, shows > 0);
    }
}

#[test]
fn a_guardian_takes_its_part_strikes_when_told_and_grows() {
    let mut w = ring();
    run(&mut w, 2);
    asks(&mut w, 0, 3, 60);
    assert_eq!(w.helpers.len(), 1);
    // Round its user wherever he goes.
    let h = w.helpers[0];
    let me = w.bodies[0].now;
    assert!((h.at[1] - (me.at[1] - 0.5 * me.facing[1])).abs() < 0.05 && (h.at[2] - me.at[2] - 1.5).abs() < 0.05);
    // A blow on him: a fifth of it, and he is not moved.
    w.bodies[1].now.at = [0.0, me.at[1] + 1.0, 0.0];
    w.bodies[1].now.pressed = VS_BUTTON_STRIKE;
    let all = run(&mut w, 30);
    assert_eq!(all.iter().filter(|c| c.kind == VS_COMMAND_HIT && c.target == 101).count(), 1, "both bodies, one blow");
    assert_eq!(life(&w, 0), LIFE - 10.0);
    assert!(!w.played.contains(&(1, "hurt".into())));
    // Told to, it strikes as far and as high as it is.
    w.bodies[1].now.at = [0.0, me.at[1] + 3.5, 3.0];
    w.bodies[1].now.flags &= !VS_ACTOR_GROUNDED;
    w.bodies[0].now.ask = 5;
    let mut seen = false;
    for _ in 0..30 {
        w.bodies[1].now.at = [0.0, me.at[1] + 3.5, 3.0];
        w.pass();
        seen |= w.helpers.iter().any(|h| w.name(h.set, h.clip) == "sweep");
    }
    assert!(seen && life(&w, 1) == LIFE - 150.0, "{}", life(&w, 1));
    // It becomes a greater one, where it is: that one alone is left, and nothing reaches him.
    let all = asks(&mut w, 0, 5, 60);
    assert_eq!(all.iter().filter(|c| c.kind == VS_COMMAND_GONE).count(), 1);
    assert_eq!(w.helpers.iter().map(|h| w.named(h.set, 7, h.what)).collect::<Vec<_>>(), ["greater"]);
    let left = life(&w, 0);
    for n in 0..14 {
        w.bodies[1].now.at = [0.0, w.bodies[0].now.at[1] + 1.0, 0.0];
        w.bodies[1].now.pressed = VS_BUTTON_STRIKE;
        run(&mut w, 40);
        // Twelve blows of fifty are its six hundred; the next is his.
        assert_eq!(life(&w, 0) < left, n >= 12, "blow {n}");
    }
    assert!(w.helpers.is_empty());
}

#[test]
fn a_shot_meets_a_tall_one_at_its_height() {
    // Straight at a man the shot goes over: his guardian is as tall as that.
    let shot = format!("{SET}\n[shot.dart]\ndamage = 5\nspeed = 30.0\nlife = 2.0\nradius = 0.1\n[action.darts]\nclip = \"sign\"\nframes = 20\nface = \"aim\"\nevents = [{{ at = 2, do = \"fire\", hand = \"right\", shot = [\"dart\"] }}]\n").replace("{ slot = 7, name = \"Trade with a double\", kind = \"special\", to = \"slips\" }", "{ slot = 7, name = \"Dart\", kind = \"special\", to = \"darts\" }");
    for guarded in [false, true] {
        let mut w = World::new([&shot, &shot]);
        run(&mut w, 2);
        if guarded {
            asks(&mut w, 1, 3, 60);
        }
        w.bodies[0].now.at[2] = 3.0;
        w.bodies[0].now.ask = 8;
        let mut struck = 0;
        for _ in 0..60 {
            (w.bodies[0].now.at[2], w.bodies[0].now.aim) = (3.0, [0.0, 1.0, 0.0]);
            w.pass();
            struck += w.told.iter().filter(|c| c.kind == VS_COMMAND_HIT && c.target == 102).count();
        }
        assert_eq!(struck, usize::from(guarded));
    }
}

#[test]
fn it_runs_up_a_wall_and_leaves_it() {
    let mut w = ring();
    run(&mut w, 2);
    w.bodies[1].now.at = [0.0, 40.0, 0.0];
    (w.bodies[0].now.pressed, w.bodies[0].now.held, w.bodies[0].now.stick) = (VS_BUTTON_FLY, VS_BUTTON_FLY, [0.0, 1.0]);
    let wall = w.bodies[0].now.at[1] + 1.0;
    let (mut high, mut past) = (0.0f32, false);
    for _ in 0..90 {
        let at = w.bodies[0].now.at;
        w.bodies[0].now.wall = if at[1] > wall - 0.6 && !past { [0.0, -1.0, 0.0] } else { [0.0; 3] };
        w.pass();
        w.bodies[0].now.at[1] = w.bodies[0].now.at[1].min(wall - 0.35);
        high = high.max(w.bodies[0].now.at[2]);
        past |= high > 8.0;
        assert_eq!(w.bodies[0].out.walled == 1, w.bodies[0].clip == "wall_run" && w.bodies[0].now.wall != [0.0; 3]);
    }
    assert!(high > 7.5 && w.played.contains(&(1, "wall_run".into())), "{high} {:?}", w.played);
    assert_ne!(w.bodies[0].clip, "wall_run", "past its top there is no wall");
}

#[test]
fn the_same_twice_at_any_rate_and_what_does_not_read_is_said() {
    let fight = || {
        let mut w = ring();
        w.rate = vec![7_000_000, 33_000_000, 16_666_667, 2_000_000];
        let mut hashes = Vec::new();
        for n in 0..4_000usize {
            if n % 37 == 0 {
                w.bodies[n / 37 % 2].now.ask = (n as u32 / 74) % 8 + 1;
            }
            w.bodies[(n / 50) % 2].now.pressed = if n % 50 == 0 { VS_BUTTON_STRIKE } else { 0 };
            w.pass();
            if w.bodies.iter().any(|b| b.out.out == 1) {
                w.bodies.iter_mut().for_each(|b| b.now.flags |= VS_ACTOR_WHOLE);
            }
            hashes.push(w.hash);
        }
        hashes
    };
    assert_eq!(fight(), fight());
    let mut r = ring();
    for (from, to, said) in [
        ("mark = \"stare\"", "mark = \"nobody\"", "mark"),
        ("holds = true", "holds = false", "nothing"),
        ("ends = [\"recharge\"]", "ends = [\"rain\"]", "ends"),
        ("order = \"sweep\" }]", "order = \"jump\" }]", "order"),
        ("instead = \"guardian\"", "instead = \"cat\"", "instead"),
        ("follows = [0, -0.5, 1.5]\n", "", "follows"),
        ("follows = [0, -0.5, 1.5]", "follows = [0, 1]", "follows"),
    ] {
        assert!(SET.contains(from), "{from}");
        let why = ViceSoulsRuntime::moveset::Moveset::read(&SET.replacen(from, to, 1)).err().unwrap_or_default();
        assert!(why.contains(said), "{to}: {why}");
    }
    run(&mut r, 1);
}
