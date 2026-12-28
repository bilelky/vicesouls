//! What the STORM family asks of the runtime, with two fighters of our own (`arena.toml`): a spare stock for substitutions, a
//! guard that wears out, leaps, the dash, a charged technique carried to the other, doubles, a summon, awakenings.
#![allow(non_snake_case)]
mod world;
use ViceSoulsRuntime::abi::*;
use ViceSoulsRuntime::moveset::Moveset;
use world::{LIFE, World};

const ARENA: &str = include_str!("arena.toml");

fn arena() -> World {
    World::new([ARENA, ARENA])
}
fn run(w: &mut World, n: usize) -> Vec<VsCommand> {
    (0..n)
        .flat_map(|_| {
            w.pass();
            w.told.clone()
        })
        .collect()
}
fn clips(w: &World, who: u32) -> Vec<&str> {
    w.played.iter().filter(|p| p.0 == who).map(|p| p.1.as_str()).collect()
}
fn hits(all: &[VsCommand]) -> Vec<(u32, u64, f32, u32)> {
    all.iter().filter(|c| c.kind == VS_COMMAND_HIT).map(|c| (c.actor, c.target, c.amount, c.flags)).collect()
}

#[test]
fn its_words_are_its_own() {
    let w = arena();
    assert_eq!([0, 1, 2].map(|i| w.named(1, 5, i)), ["CHAKRA", "", "SUBSTITUTION"]);
    assert_eq!((w.named(1, 7, 0), w.named(1, 7, 1)), ("double".into(), "hound".into()));
}

#[test]
fn a_substitution_takes_a_spare_stock_and_is_behind_who_struck() {
    let mut w = arena();
    let swap = |w: &mut World| {
        w.press(0, VS_BUTTON_STRIKE);
        while w.bodies[1].clip != "hurt" {
            w.pass();
        }
        w.press(1, VS_BUTTON_DODGE);
        let y = w.bodies[0].now.at[1];
        let told = run(w, 20);
        (told.iter().any(|c| c.kind == VS_COMMAND_BLINK && c.actor == 2), y)
    };
    w.pass();
    assert_eq!((w.bodies[1].out.spares.floor(), w.bodies[1].out.spares_most), (2.0, 4.0));
    let energy = w.bodies[1].out.energy;
    let (went, y) = swap(&mut w);
    assert!(went && w.bodies[1].now.at[1] < y, "it is past the one who struck: {:?}", w.bodies[1].now.at);
    assert_eq!(w.bodies[1].out.energy, energy, "its other gauge does not pay for it");
    assert!((1.0..1.2).contains(&w.bodies[1].out.spares), "{}", w.bodies[1].out.spares);
    run(&mut w, 60);
    assert!(swap(&mut w).0);
    run(&mut w, 60);
    // None left: it stays and takes it, and is told why.
    w.press(0, VS_BUTTON_STRIKE);
    while w.bodies[1].clip != "hurt" {
        w.pass();
    }
    w.press(1, VS_BUTTON_DODGE);
    let told = run(&mut w, 10);
    assert!(told.iter().any(|c| c.kind == VS_COMMAND_REFUSED && c.actor == 2 && c.extra == VS_WHY_SPARES), "{:?}", w.bodies[1].out.spares);
    assert!(!told.iter().any(|c| c.kind == VS_COMMAND_BLINK));
    // They come back by themselves.
    run(&mut w, 700);
    assert!(w.bodies[1].out.spares >= 1.0);
}

#[test]
fn a_guard_wears_out_opens_and_comes_back() {
    let mut w = arena();
    w.bodies[1].now.held = VS_BUTTON_GUARD;
    w.pass();
    assert_eq!(w.bodies[1].out.guard, 300.0);
    let mut taken = Vec::new();
    for _ in 0..5 {
        w.press(0, VS_BUTTON_STRIKE);
        taken.extend(hits(&run(&mut w, 40)));
    }
    let flags: Vec<u32> = taken.iter().map(|h| h.3 & (VS_HIT_GUARDED | VS_HIT_CRUSHED)).collect();
    assert_eq!(flags, [VS_HIT_GUARDED; 4].into_iter().chain([VS_HIT_GUARDED | VS_HIT_CRUSHED]).collect::<Vec<_>>());
    assert!(clips(&w, 2).contains(&"opened"), "{:?}", clips(&w, 2));
    assert!(w.bodies[1].out.life > LIFE - 40.0);
    assert_eq!(w.bodies[1].out.guard, 300.0, "whole again for the next time");
    // Struck once and left alone, its strength comes back after a while.
    let mut w = arena();
    w.bodies[1].now.held = VS_BUTTON_GUARD;
    run(&mut w, 2);
    w.press(0, VS_BUTTON_STRIKE);
    run(&mut w, 30);
    assert_eq!(w.bodies[1].out.guard, 240.0);
    run(&mut w, 120);
    assert_eq!(w.bodies[1].out.guard, 300.0);
}

#[test]
fn it_leaps_twice_strikes_in_the_air_and_lands() {
    let mut w = arena();
    w.bodies[0].now.stick = [0.0, -1.0];
    w.press(0, VS_BUTTON_FLY);
    let from = w.bodies[0].now.at;
    let (mut high, mut once) = (0.0f32, 0.0f32);
    for n in 0..140 {
        if n == 20 {
            once = high;
            w.press(0, VS_BUTTON_FLY);
        }
        if n == 40 {
            w.press(0, VS_BUTTON_STRIKE);
        }
        w.pass();
        high = high.max(w.bodies[0].now.at[2]);
        assert!(w.bodies[0].out.thrown == 0);
    }
    assert!(once > 1.2 && high > once + 1.0, "{once} {high}");
    assert!(w.bodies[0].now.at[1] < from[1] - 2.0, "back, as the stick asked: {:?}", w.bodies[0].now.at);
    assert_eq!(w.bodies[0].now.at[2], 0.0);
    assert_eq!(clips(&w, 1), ["leap", "leaps_again", "air_blow", "falls", "lands"]);
}

#[test]
fn the_dash_goes_to_the_other_and_a_blow_comes_out_of_it() {
    let mut w = arena();
    w.bodies[0].now.at[1] = -14.0;
    w.press(0, VS_BUTTON_LOCK);
    w.pass();
    let energy = w.bodies[0].out.energy;
    w.bodies[0].now.stick = [0.0, 1.0];
    w.press(0, VS_BUTTON_DODGE);
    run(&mut w, 10);
    assert_eq!(w.bodies[0].out.energy, energy - 80.0);
    w.press(0, VS_BUTTON_STRIKE);
    let told = run(&mut w, 60);
    assert_eq!(hits(&told).len(), 1, "{:?} {:?}", clips(&w, 1), w.bodies[0].now.at);
    assert!(clips(&w, 1).starts_with(&["dash", "one"]), "{:?}", clips(&w, 1));
}

#[test]
fn a_technique_of_the_hand_is_worth_what_was_gathered() {
    let mut dealt = Vec::new();
    for held in [20, 70] {
        let mut w = arena();
        w.bodies[0].now.at[1] = -8.0;
        w.bodies[0].now.held = VS_BUTTON_KI;
        w.press(0, VS_BUTTON_KI);
        run(&mut w, held + 20);
        w.bodies[0].now.held = 0;
        let told = run(&mut w, 90);
        dealt.push(hits(&told).iter().map(|h| h.2).sum::<f32>());
        assert!(clips(&w, 1).starts_with(&["gathers", "carries", "lays"]), "{:?}", clips(&w, 1));
        assert!((399.0..=401.0).contains(&w.bodies[0].out.energy));
    }
    assert_eq!(dealt, [150.0, 420.0]);
}

#[test]
fn doubles_run_strike_and_vanish_and_one_blow_undoes_one() {
    let mut w = arena();
    w.bodies[1].now.at[1] = 8.0;
    w.bodies[0].now.ask = 1;
    let (mut most, mut told) = (0, Vec::new());
    for _ in 0..300 {
        w.pass();
        told.extend(w.told.clone());
        most = most.max(w.helpers.len());
        for h in &w.helpers {
            assert!((h.actor, h.what) == (1, 0) && h.at.iter().all(|c| c.is_finite()) && h.at[2].abs() < 0.01);
        }
    }
    assert_eq!((most, w.helpers.len()), (3, 0));
    // Two rounds each, none of them on who called them.
    let all = hits(&told);
    assert_eq!(all.len(), 6, "{all:?}");
    assert!(all.iter().all(|h| (h.0, h.1, h.2) == (1, 102, 25.0)));
    assert_eq!(told.iter().filter(|c| c.kind == VS_COMMAND_CALL).count(), 3);
    assert_eq!(told.iter().filter(|c| c.kind == VS_COMMAND_GONE && c.extra == 0).count(), 3);
    assert_eq!(w.bodies[1].out.life, LIFE - 150.0);
    // The other strikes when they are round it: it undoes those its blow meets.
    let mut w = arena();
    w.bodies[1].now.at[1] = 8.0;
    w.bodies[0].now.ask = 1;
    let mut undone = 0;
    for n in 0..300 {
        if n % 8 == 0 {
            w.press(1, VS_BUTTON_STRIKE);
        }
        w.pass();
        undone += w.told.iter().filter(|c| c.kind == VS_COMMAND_GONE && c.extra == 1).count();
        assert_ne!(w.bodies[1].out.locked & VS_HELPER_BODY, VS_HELPER_BODY);
    }
    assert!(undone >= 1);
}

#[test]
fn what_is_summoned_strikes_all_round_it_once() {
    let mut w = arena();
    w.bodies[1].now.at[1] = 4.0;
    w.bodies[0].now.ask = 2;
    let told = run(&mut w, 240);
    assert_eq!(hits(&told).iter().map(|h| (h.1, h.2)).collect::<Vec<_>>(), [(102, 300.0)]);
    assert!(clips(&w, 2).contains(&"sent") && w.helpers.is_empty());
    assert!(w.bodies[1].now.at[1] > 6.0, "away from what struck it: {:?}", w.bodies[1].now.at);
}

#[test]
fn an_awakening_asks_for_little_life_another_for_its_gauge() {
    let mut w = arena();
    w.bodies[0].now.ask = 3;
    let told = run(&mut w, 10);
    assert!(told.iter().any(|c| c.kind == VS_COMMAND_REFUSED && c.extra == VS_WHY_LIFE && c.target == 3), "{told:?}");
    (w.bodies[0].now.wound, w.bodies[0].now.wound_by, w.bodies[0].now.wound_way) = (700.0, 2, [0.0, -1.0, 0.0]);
    run(&mut w, 60);
    w.bodies[0].now.ask = 3;
    let told = run(&mut w, 70);
    let form: Vec<String> = told.iter().filter(|c| c.kind == VS_COMMAND_FORM).map(|c| w.named(1, 6, c.value)).collect();
    assert_eq!(form, ["fierce"]);
    w.bodies[0].now.ask = 4;
    assert!(run(&mut w, 10).iter().any(|c| c.kind == VS_COMMAND_REFUSED && c.extra == VS_WHY_ENERGY));
}

#[test]
fn the_same_fight_twice_and_an_hour_of_it_stays_sound() {
    let play = |n: usize| {
        let mut w = arena();
        for b in &mut w.bodies {
            (b.now.pilot, b.now.level) = (VS_PILOT_FIGHT, 0.8);
            b.now.flags |= VS_ACTOR_ENDLESS;
        }
        let mut most = 0;
        for i in 0..n {
            if i % 200 == 0 {
                w.bodies[i / 200 % 2].now.ask = 1 + (i / 400 % 2) as u32;
            }
            w.pass();
            most = most.max(w.helpers.len());
        }
        (w.hash, most)
    };
    assert_eq!(play(3_000), play(3_000));
    let (_, most) = play(40_000);
    assert!((1..=10).contains(&most), "{most}");
}

#[test]
fn what_does_not_read_is_said() {
    for (from, to, why) in [
        ("most = 300\nregen", "most = 0\nregen", "[guard]"),
        ("helper = \"hound\"", "helper = \"cat\"", "helper"),
        ("leap = [9.0, 6.0]", "leap = [9.0]", "leap"),
        ("does = \"hound_strikes\"\ndoes_frames = 50", "", "does nothing"),
        ("blows = [{ at = 20, blow = \"paw\" }]", "blows = [{ at = 60, blow = \"paw\" }]", "`at`"),
        ("flung = true\nfalls = 12.0", "flung = true\nair = true\nfalls = 12.0", "sent off"),
    ] {
        assert!(ARENA.contains(from), "{from}");
        let e = Moveset::read(&ARENA.replacen(from, to, 1)).expect_err(why);
        assert!(e.contains(why), "{e}");
    }
}

/// The same fighters told step by step in a file (`VS_ARENA_OUT`), for `tools/arena_film.py` to draw: one chapter a mechanism.
#[test]
fn the_arena_as_a_file() {
    use std::fmt::Write;
    let Some(out) = std::env::var_os("VS_ARENA_OUT") else { return };
    let mut text = String::new();
    type Plays = fn(&mut World, usize);
    let chapters: [(&str, usize, f32, Plays); 9] = [
        ("COMBO", 130, 3.0, |w, n| if [5, 22, 40].contains(&n) { w.press(0, VS_BUTTON_STRIKE) }),
        ("DASH THEN COMBO", 110, 16.0, |w, n| {
            w.bodies[0].now.stick = if n < 12 { [0.0, 1.0] } else { [0.0; 2] };
            match n {
                2 => w.press(0, VS_BUTTON_LOCK),
                10 => w.press(0, VS_BUTTON_DODGE),
                30 | 55 | 72 => w.press(0, VS_BUTTON_STRIKE),
                _ => {}
            }
        }),
        ("SUBSTITUTION", 120, 3.0, |w, n| {
            if n == 10 || n == 75 {
                w.press(0, VS_BUTTON_STRIKE);
            }
            if w.bodies[1].clip == "hurt" && w.bodies[1].out.spares >= 1.0 {
                w.press(1, VS_BUTTON_DODGE);
            } else if w.bodies[1].clip == "swaps" {
                w.press(1, VS_BUTTON_STRIKE);
            }
        }),
        ("GUARD WORN OUT", 260, 2.5, |w, n| {
            w.bodies[1].now.held = VS_BUTTON_GUARD;
            if n % 42 == 10 {
                w.press(0, VS_BUTTON_STRIKE);
            }
        }),
        ("DOUBLE LEAP", 130, 7.0, |w, n| {
            w.bodies[0].now.stick = [0.0, 1.0];
            match n {
                8 | 32 => w.press(0, VS_BUTTON_FLY),
                52 => w.press(0, VS_BUTTON_STRIKE),
                _ => {}
            }
        }),
        ("CHARGED IN THE HAND", 190, 9.0, |w, n| {
            w.bodies[0].now.held = if (5..95).contains(&n) { VS_BUTTON_KI } else { 0 };
            if n == 5 {
                w.press(0, VS_BUTTON_KI);
            }
        }),
        ("DOUBLES", 230, 8.0, |w, n| if n == 8 { w.bodies[0].now.ask = 1 }),
        ("SUMMON", 200, 5.0, |w, n| if n == 8 { w.bodies[0].now.ask = 2 }),
        ("AWAKENING UNDER 40% LIFE", 150, 5.0, |w, n| match n {
            5 | 80 => w.bodies[0].now.ask = 3,
            40 => (w.bodies[0].now.wound, w.bodies[0].now.wound_by, w.bodies[0].now.wound_way) = (700.0, 2, [0.0, -1.0, 0.0]),
            _ => {}
        }),
    ];
    for (name, steps, apart, plays) in chapters {
        let mut w = arena();
        for (b, y) in w.bodies.iter_mut().zip([-apart / 2.0, apart / 2.0]) {
            b.now.at[1] = y;
        }
        writeln!(text, "# {name}").unwrap();
        for n in 0..steps {
            plays(&mut w, n);
            w.pass();
            for b in &w.bodies {
                let (p, f, o) = (b.now.at, b.now.facing, &b.out);
                writeln!(text, "a {} {} {} {} {} {} {} {} {} {} {} {} {}", b.now.id, p[0], p[1], p[2], f[0], f[1], if o.busy == 0 { "stands" } else { &b.clip }, o.clip_s, o.life / LIFE, o.energy / 1000.0, o.spares, o.guard / 300.0, o.charge).unwrap();
            }
            for h in &w.helpers {
                writeln!(text, "h {} {} {} {} {} {} {}", w.named(h.set, 7, h.what), h.at[0], h.at[1], h.facing[0], h.facing[1], w.name(h.set, h.clip), h.clip_s).unwrap();
            }
            for c in &w.told {
                match c.kind {
                    VS_COMMAND_HIT => writeln!(text, "hit {} {} {}", c.target, c.amount, c.flags).unwrap(),
                    VS_COMMAND_BLINK => writeln!(text, "blink {}", c.actor).unwrap(),
                    VS_COMMAND_REFUSED => writeln!(text, "no {} {}", c.actor, c.extra).unwrap(),
                    VS_COMMAND_FORM => writeln!(text, "form {} {}", c.actor, w.named(1, 6, c.value)).unwrap(),
                    _ => {}
                }
            }
            writeln!(text, ".").unwrap();
        }
    }
    std::fs::write(out, text).unwrap();
}
