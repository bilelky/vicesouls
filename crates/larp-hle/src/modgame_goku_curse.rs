//! LOCAL (VICE SOULS, 14/12/2026, docs/custom/BOSS_BATTLES.md): what GOJO and SUKUNA look like when the combat runtime makes
//! them fight, in a CUSTOM BATTLE: whom he meets, and himself while one is on. Their own techniques (modgame.rs), played one
//! at a time by the one who has the pad, stay as they are; here are the same looks, made small enough for a fight that goes
//! on: GOJO's BLUE, RED, PURPLE and VOID are the scene's own shapes, SUKUNA's cuts and his fire the sprites of his mod.
use super::*;
use larp_modmenu::scene::{ORB_BARRIER, ORB_BOLTS, ORB_FLASH, ORB_LINES, ORB_PURPLE, ORB_RED, ORB_RING, ORB_VOID};

type Orbs = Vec<[f32; ORB_FLOATS]>;
const UP: [f32; 3] = [0.0, 0.0, 1.0];
const BLUE: [f32; 3] = [0.1, 0.45, 1.0];
const PALE: [f32; 3] = [0.3, 0.6, 1.0];
const RED: [f32; 3] = [0.95, 0.02, 0.03];
const PURPLE: [f32; 3] = [0.5, 0.1, 1.0];
const CUT: [f32; 3] = [1.0, 0.1, 0.1];
const FIRE: [f32; 3] = [1.0, 0.72, 0.3];

/// Their shots (`Ball::kind`), by their names in the movesets. SUKUNA TEST's DISMANTLE throws the line and the cross under names
/// of its own (they cost nothing: the technique has paid).
const SHOTS: [(&str, u8); 11] = [
    ("bluespark", 20), ("redspark", 21), ("blue", 22), ("red", 23), ("purple", 24), ("kai", 25), ("kaisweep", 26), ("kaicross", 27), ("fuga", 28),
    ("dismantle", 26), ("dismantle_last", 27),
];

/// A shape that opens and goes out by itself.
struct Flash {
    at: [f32; 3],
    look: f32,
    /// Its radius, from its first moment to its last.
    size: [f32; 2],
    colour: [f32; 3],
    strength: f32,
    /// Across which way it is flat.
    flat: Option<[f32; 3]>,
    born: u64,
    life: u64,
}

#[derive(Default)]
struct Seen {
    bits: Vec<SukunaBit>,
    flashes: Vec<Flash>,
    /// What each of the two was doing at the last pass, so that a moment of it is told once.
    was: [(String, f32); 2],
}

static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Seen) -> T) -> T {
    f(SEEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// Whether he is one of the two.
pub(super) fn is(form: usize) -> bool {
    matches!(fighters::form(form).key, "gojo" | "sukuna" | "sukunatest")
}

/// Whether he is SUKUNA TEST: Cursed Clash's own movements, whose moments come later than those of the San Andreas mod's.
fn test(form: usize) -> bool {
    fighters::form(form).key == "sukunatest"
}

/// SUKUNA TEST shows the game's own effects (his `fx/bt3.toml`, tools/providers/jjk_effects.py) where he has them: then the cuts
/// of the SA mod's sprites are not drawn over them.
fn game_fx(form: usize) -> bool {
    test(form) && super::cards::has(form, "hit1")
}

/// What that shot of his is (0: none of theirs).
pub(super) fn kind(form: usize, shot: &str) -> u8 {
    if is(form) { SHOTS.iter().find(|s| s.0 == shot).map_or(0, |s| s.1) } else { 0 }
}

pub(super) fn theirs(kind: u8) -> bool {
    SHOTS.iter().any(|s| s.1 == kind)
}

/// Whether it is OPEN's arrow of fire (whose end is the curse's own blaze, whatever draws its flight).
pub(super) fn is_fire(kind: u8) -> bool {
    kind == 28
}

fn shape(at: [f32; 3], radius: f32, c: [f32; 3], strength: f32, look: f32, secs: f32, flat: Option<[f32; 3]>, own: f32) -> [f32; ORB_FLOATS] {
    let thin = match flat {
        Some(_) if look == ORB_LINES => LINES_TALL,
        Some(_) if look < ORB_VOID => 0.06,
        _ => 1.0,
    };
    let a = flat.unwrap_or([0.0; 3]);
    [at[0], at[1], at[2], radius, c[0], c[1], c[2], strength, look, secs, thin, own, a[0], a[1], a[2], 0.0]
}

fn turn() -> f32 {
    sukuna_random() * std::f32::consts::TAU
}

/// A cut's sprite, its half size and its turn: the line upright, the line level, the two crossed.
fn cut(kind: u8) -> (&'static str, f32, f32) {
    match kind {
        25 => ("kai_fx3", 1.3, 0.0),
        26 => ("kai_fx1", 1.9, 1.5708),
        _ => ("kai_fx2", 3.0, 0.0),
    }
}

/// One of their shots, where it is now.
pub(super) fn flies(b: &Ball, now: u64, orbs: &mut Orbs) {
    let secs = now.saturating_sub(b.born) as f32 / 1000.0;
    let pulse = 1.0 + 0.05 * (secs * 18.0).sin();
    let mut ball = |size: f32, colour: [f32; 3], look: f32, strength: f32, gap: f32, tails: usize| {
        let at = over_ground(b.at, 0.7 * size);
        orbs.push(shape(at, size * pulse, colour, strength, look, secs, None, 0.0));
        for j in 0..tails.min((secs * 12.0) as usize) {
            let k = j as f32;
            orbs.push(shape(add3(at, b.way, -gap * (k + 1.0)), size * (0.75 - 0.2 * k), colour, strength * (0.4 - 0.12 * k), look, secs, None, 0.0));
        }
        at
    };
    match b.kind {
        20 => {
            ball(0.22, BLUE, ORB_BLUE, 1.2, 0.5, 2);
            gojo_light(b.at, (60, 140, 255), 4.0, 8.0);
        }
        21 => {
            ball(0.16, RED, ORB_RED, 1.4, 0.7, 3);
            gojo_light(b.at, (255, 35, 25), 4.0, 10.0);
        }
        22 => {
            let at = ball(0.95, BLUE, ORB_BLUE, 1.3, 0.9, 3);
            orbs.push(shape(at, 1.5 + 0.3 * (secs * 6.0).sin(), PALE, 0.5, ORB_RING, secs, Some(b.way), 0.0));
            gojo_light(at, (60, 140, 255), 11.0, 26.0);
        }
        23 => {
            ball(0.35 + (0.9 * secs).min(0.45), RED, ORB_RED, 1.4, 1.7, 3);
            gojo_light(b.at, (255, 35, 25), 9.0, 30.0);
        }
        24 => {
            let at = ball(1.5 + (2.0 * secs).min(0.9), PURPLE, ORB_PURPLE, 1.4, 1.6, 3);
            gojo_light(at, (160, 60, 255), 18.0, 40.0);
        }
        25..=27 => {
            let (name, half, roll) = cut(b.kind);
            with(|s| s.bits.push(SukunaBit { roll, ..sbit(name, b.at, half, CUT, 5.0, now, 130) }));
        }
        28 => {
            let frame = ["bfuga_1", "bfuga_2", "bfuga_3", "bfuga_4"][(now / 50 % 4) as usize];
            with(|s| {
                s.bits.push(SukunaBit { grow: 1.5, ..sbit(frame, b.at, 0.9, FIRE, 6.0, now, 220) });
                if let Some(z) = ground_below(b.at[0], b.at[1], b.at[2] + 0.5).filter(|z| b.at[2] - z < 6.0) {
                    let flame = ["flame1", "flame2", "flame3", "flame4"][(now / 50 % 4) as usize];
                    s.bits.push(SukunaBit { grow: 1.4, drift: [0.0, 0.0, 0.8], ..sbit(flame, [b.at[0], b.at[1], z + 0.5], 0.8 + sukuna_random() * 0.4, FIRE, 3.0, now, 1_400) });
                }
            });
            gojo_light(b.at, (255, 190, 60), 14.0, 12.0);
        }
        _ => {}
    }
}

/// One of their shots ended on something at `at`; whether it was one of theirs.
pub(super) fn bursts(b: &Ball, at: [f32; 3], c: (u64, u64), now: u64) -> Option<&'static str> {
    if !theirs(b.kind) {
        return None;
    }
    let ring = |size: f32, colour: [f32; 3], flat: [f32; 3], life: u64| Flash { at, look: ORB_RING, size: [0.4, size], colour, strength: 1.3, flat: Some(flat), born: now, life };
    let ball = |size: [f32; 2], colour: [f32; 3], look: f32, life: u64| Flash { at, look, size, colour, strength: 1.5, flat: None, born: now, life };
    // What stands near it thrown: cars alone, the bodies are the moveset's.
    let throws = |reach: f32, pace: f32| {
        for (h, p, _) in gojo_targets(c.0, c.1, at, reach, 12).into_iter().filter(|x| x.2) {
            gojo_throw(h.0, h.1, add3([0.0, 0.0, 0.5 * pace], norm3(sub3(p, at)), pace));
        }
    };
    with(|s| match b.kind {
        20 => s.flashes.extend([ring(1.6, PALE, b.way, 260), ball([0.5, 0.1], BLUE, ORB_BLUE, 260)]),
        21 => {
            s.flashes.extend([ring(2.2, RED, b.way, 280), ball([0.2, 1.1], RED, ORB_RED, 260)]);
            gojo_boom_shaking(at, true, 0.08);
        }
        // What it drew in is held there: it closes on itself.
        22 => {
            s.flashes.extend([Flash { size: [5.0, 0.4], life: 650, ..ring(0.0, PALE, UP, 0) }, ball([1.5, 0.1], BLUE, ORB_BLUE, 750), ring(4.5, PALE, b.way, 500)]);
            gojo_boom_shaking(at, true, 0.15);
        }
        23 => {
            s.flashes.extend([ring(10.0, RED, UP, 650), ring(5.0, RED, b.way, 420), ball([0.6, 3.2], RED, ORB_RED, 520)]);
            gojo_boom_shaking(at, true, 0.4);
            gojo_scorch(at, 3.0);
            throws(6.0, 14.0);
        }
        24 => {
            s.flashes.extend([ball([2.4, 8.5], PURPLE, ORB_PURPLE, 900), ring(18.0, PURPLE, UP, 900), ring(8.0, PURPLE, b.way, 600)]);
            gojo_boom_shaking(at, true, 0.8);
            gojo_scorch(at, 8.0);
            throws(10.0, 18.0);
        }
        28 => {
            gojo_boom_shaking(at, true, 0.8);
            gojo_scorch(at, 8.0);
            throws(11.0, 16.0);
            s.bits.push(SukunaBit { grow: 1.6, ..sbit("bfuga_1", add3(at, UP, 1.5), 4.0, [1.0; 3], 3.0, now, 600) });
            s.bits.push(SukunaBit { grow: 1.5, ..sbit("inferno1", add3(at, UP, 2.2), 5.5, FIRE, 4.0, now + 200, 1_400) });
            // The fire left there, each flame at its moment.
            for k in 0..40u64 {
                let (a, r) = (turn(), sukuna_random() * 7.0);
                let name = ["fuga_bblaze1", "fuga_bblaze2", "fuga_bblaze3", "fuga_bblaze4", "blaze1", "blaze2", "blaze3", "blaze4"][(sukuna_random() * 8.0) as usize % 8];
                s.bits.push(SukunaBit { grow: 1.5, drift: [0.0, 0.0, 2.6], ..sbit(name, [at[0] + a.cos() * r, at[1] + a.sin() * r, at[2] + 0.6], 1.6 + sukuna_random() * 1.6, FIRE, 4.0, now + 60 * k, 520) });
            }
        }
        _ => {
            let (name, half, roll) = cut(b.kind);
            s.bits.push(SukunaBit { roll, grow: 1.2, ..sbit(name, at, half * 1.2, CUT, 6.0, now, 260) });
            s.bits.push(SukunaBit { roll: turn(), grow: 1.5, ..sbit("imp_fx10", at, 0.4 * half + 0.5, [1.0, 0.85, 0.85], 4.0, now, 140) });
            if b.kind == 27 {
                gojo_boom_shaking(at, true, 0.15);
            }
        }
    });
    Some(match b.kind {
        20 | 25 | 26 => "explosion_small",
        21..=23 | 27 => "explosion",
        _ => "explosion_big",
    })
}

/// A blow of `form`'s met someone at `at`, going `way`: seen here; whether it is.
pub(super) fn struck(form: usize, clip: &str, react: React, at: [f32; 3], way: [f32; 3], now: u64) -> bool {
    if !is(form) {
        return false;
    }
    let his = fight::moves_of(clip).unwrap_or(clip);
    let sukuna = fighters::form(form).key != "gojo";
    with(|s| match his {
        // BLACK FLASH: the bolts thrown out of the fist (not in Cursed Clash's moveset of SUKUNA TEST).
        "finish" | "heavy" | "air_heavy" | "trade_win" if !test(form) => {
            s.flashes.push(Flash { at, look: ORB_BOLTS, size: [1.5, 2.4], colour: [1.0, 0.06, 1.0], strength: 1.3, flat: None, born: now, life: 420 });
            s.flashes.push(Flash { at, look: ORB_RING, size: [0.3, 4.0], colour: RED, strength: 1.0, flat: Some(way), born: now, life: 320 });
            gojo_boom_shaking(at, true, 0.15);
        }
        "cleave" | "dashcleave" => {
            let last = react != React::Bind;
            let name = ["hachi_fx1", "hachi_fx2", "hachi_fx3", "kai_fx1"][(sukuna_random() * 4.0) as usize % 4];
            let near = [at[0] + (sukuna_random() - 0.5) * 0.7, at[1] + (sukuna_random() - 0.5) * 0.7, at[2] + (sukuna_random() - 0.5) * 1.0];
            s.bits.push(SukunaBit { roll: turn(), grow: 1.2, ..sbit(name, near, if last { 2.6 } else { 1.3 }, CUT, 6.0, now, if last { 300 } else { 190 }) });
            if last {
                s.bits.push(SukunaBit { roll: turn(), grow: 1.5, ..sbit("imp_fx10", at, 1.5, [1.0, 0.85, 0.85], 4.0, now, 150) });
            }
        }
        _ => {
            let strong = react != React::Stagger;
            s.bits.push(SukunaBit { roll: turn(), grow: 1.5, ..sbit(if strong { "imp_fx10" } else { "imp_fx1" }, at, if strong { 0.9 } else { 0.45 }, if sukuna { [1.0, 0.8, 0.8] } else { [0.8, 0.9, 1.0] }, 3.0, now, if strong { 140 } else { 100 }) });
            if strong {
                s.flashes.push(Flash { at, look: ORB_RING, size: [0.2, 2.2], colour: if sukuna { RED } else { PALE }, strength: 0.9, flat: Some(way), born: now, life: 260 });
            }
        }
    });
    true
}

/// He is gone from `p`, as each of them goes: GOJO's black strokes, SUKUNA's. Whether he is one of them.
pub(super) fn gone(form: usize, p: [f32; 3], now: u64) -> bool {
    if !is(form) {
        return false;
    }
    with(|s| {
        if fighters::form(form).key == "gojo" {
            s.flashes.push(Flash { at: [p[0], p[1], p[2] + 0.1], look: ORB_LINES, size: [LINES_RADIUS; 2], colour: [1.0, sukuna_random(), 0.0], strength: 1.0, flat: Some(UP), born: now, life: 260 });
            return;
        }
        for k in 0..5 {
            let name = ["sukuna_tp", "tele", "blitz_fx3", "sukuna_tp", "tele"][k];
            let near = [p[0] + (sukuna_random() - 0.5) * 0.5, p[1] + (sukuna_random() - 0.5) * 0.5, p[2] - 0.7 + k as f32 * 0.4];
            s.bits.push(SukunaBit { solid: true, grow: 1.3, drift: [0.0, 0.0, 1.5], ..sbit(name, near, 1.1, [0.02; 3], 1.0, now, 260) });
        }
    });
    true
}

/// One of the two at this pass.
pub(super) struct Doing<'a> {
    pub who: usize,
    pub form: usize,
    /// What he does (the clip's name after his own), since when (milliseconds of it).
    pub what: Option<&'a str>,
    pub ms: f32,
    pub at: [f32; 3],
    pub front: [f32; 3],
    /// His palms, the right one first.
    pub hands: [[f32; 3]; 2],
    /// Whom he fights.
    pub foe: Option<[f32; 3]>,
}

fn ramp(x: f32, from: f32, to: f32) -> f32 {
    let k = ((x - from) / (to - from)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// What a technique has in his hands and round him while its gesture runs.
pub(super) fn step(d: &Doing, now: u64, orbs: &mut Orbs) {
    if !is(d.form) {
        return;
    }
    let what = d.what.unwrap_or("");
    let before = with(|s| std::mem::replace(&mut s.was[d.who], (what.to_owned(), d.ms)));
    // Whether the gesture came to that moment at this pass.
    let comes = |ms: f32| d.ms >= ms && (before.0 != what || before.1 < ms || before.1 > d.ms) && d.ms < ms + 200.0;
    let secs = (now % 1_000_000) as f32 / 1000.0;
    let pulse = 1.0 + 0.06 * (secs * 16.0).sin();
    let feet = [d.at[0], d.at[1], d.at[2] - 0.93];
    let ahead = |hand: [f32; 3], far: f32| add3(hand, d.front, far);
    let gojo = fighters::form(d.form).key == "gojo";
    let sukuna_test = test(d.form);
    match what {
        "charge_start" | "charge_loop" | "jojo_start" => {
            let k = if what == "charge_start" { ramp(d.ms, 0.0, 350.0) } else { 1.0 };
            let (c, look, light) = if gojo { (BLUE, ORB_BLUE, (60, 140, 255)) } else { (RED, ORB_RED, (255, 35, 25)) };
            orbs.push(shape(add3(d.at, UP, 0.1), 1.05 * pulse, c, 0.45 * k, look, secs * 0.6, None, 0.0));
            orbs.push(shape(feet, 1.5 + 0.2 * (secs * 5.0).sin(), if gojo { PALE } else { RED }, 0.7 * k, ORB_RING, secs, Some(UP), 0.0));
            gojo_light(d.at, light, 6.0, 8.0 * k);
        }
        // The INFINITY: what comes stops before it.
        "guard_mid" | "guard_mid_on" | "guard_mid_hit" if gojo => {
            let fresh = if what == "guard_mid_hit" { 1.0 - ramp(d.ms, 0.0, 420.0) } else { 0.0 };
            orbs.push(shape(add3(d.at, UP, 0.05), 1.35, [0.72, 0.84, 1.0], 0.55 + 0.6 * fresh, ORB_BARRIER, secs, Some(d.front), fresh));
        }
        "blue" | "far" if gojo => {
            let (end, size, hand) = if what == "blue" { (766.0, 0.34, d.hands[0]) } else { (433.0, 0.16, d.hands[1]) };
            if d.ms < end {
                let k = ramp(d.ms, 0.0, end);
                orbs.push(shape(ahead(hand, 0.12 + 0.2 * size), (0.04 + size * k) * pulse, BLUE, 1.2, ORB_BLUE, secs * 1.5, None, 0.0));
                if what == "blue" {
                    orbs.push(shape(ahead(hand, 0.2), 1.6 - 1.2 * k, PALE, 0.8 * k, ORB_RING, secs, Some(d.front), 0.0));
                }
                gojo_light(hand, (60, 140, 255), 3.0 + 4.0 * k, 12.0 * k);
            }
        }
        "red" | "overhead" if gojo => {
            let (end, size) = if what == "red" { (933.0, 0.13) } else { (500.0, 0.07) };
            if d.ms < end {
                let k = ramp(d.ms, 100.0, end);
                orbs.push(shape(add3(ahead(d.hands[0], 0.12), UP, 0.06), (0.02 + size * k) * pulse, RED, 1.4, ORB_RED, secs, None, 0.0));
                gojo_light(d.hands[0], (255, 35, 25), 2.0 + 4.0 * k, 6.0 + 20.0 * k);
            } else if comes(end) {
                with(|s| s.flashes.push(Flash { at: ahead(d.hands[0], 0.2), look: ORB_RING, size: [0.1, 1.2], colour: RED, strength: 1.0, flat: Some(d.front), born: now, life: 260 }));
            }
        }
        "purple" if gojo && d.ms < 2_533.0 => {
            // BLUE on one side, RED on the other, drawn together into one.
            let mid = ahead(add3(d.at, UP, 0.55), 0.75);
            let side = [d.front[1], -d.front[0], 0.0];
            let (near, born) = (ramp(d.ms, 650.0, 1_400.0), ramp(d.ms, 1_250.0, 1_550.0));
            if born < 1.0 {
                let (k, off) = (ramp(d.ms, 0.0, 500.0) * (1.0 - born), 0.85 * (1.0 - near));
                orbs.push(shape(add3(mid, side, -off), 0.24 * k, BLUE, 1.3, ORB_BLUE, secs, None, 0.0));
                orbs.push(shape(add3(mid, side, off), 0.2 * k, RED, 1.4, ORB_RED, secs, None, 0.0));
                gojo_light(add3(mid, side, -off), (60, 140, 255), 5.0, 14.0 * k);
                gojo_light(add3(mid, side, off), (255, 35, 25), 5.0, 14.0 * k);
            }
            if born > 0.0 {
                let grown = ramp(d.ms, 1_400.0, 2_500.0);
                orbs.push(shape(ahead(mid, 0.4 * grown), (0.15 + 0.85 * grown) * born * pulse, PURPLE, 1.3 + 0.3 * grown, ORB_PURPLE, secs, None, 0.0));
                orbs.push(shape(feet, 1.0 + 2.5 * grown, PURPLE, 0.9 * born, ORB_RING, secs, Some(UP), 0.0));
                gojo_light(mid, (160, 60, 255), 6.0 + 10.0 * grown, 14.0 + 22.0 * grown);
            }
        }
        "void" if gojo => {
            let k = ramp(d.ms, 0.0, 700.0);
            if d.ms < 1_967.0 {
                orbs.push(shape(feet, 1.2 + 1.6 * k, PALE, 0.9 * k, ORB_RING, secs, Some(UP), 0.0));
                gojo_light(d.at, (120, 170, 255), 5.0, 12.0 * k);
            }
            let out = 1.0 - ramp(d.ms, 3_050.0, 3_350.0);
            if d.ms >= 1_900.0 && out > 0.0 {
                let (centre, radius) = bubble(d, shown_view().map(|v| [v.0.0, v.0.1, v.0.2]));
                orbs.push(shape(centre, radius + 0.05, [1.0; 3], ramp(d.ms, 1_950.0, 2_100.0) * out, ORB_VOID, secs, Some(norm3(add3(d.front, UP, 0.55))), 0.22));
                orbs.push(shape(centre, radius, [1.0; 3], ramp(d.ms, 1_900.0, 1_960.0) * (1.0 - ramp(d.ms, 1_960.0, 2_350.0)), ORB_FLASH, secs, None, 0.0));
            }
        }
        // The line he cuts, at his hand, as it leaves. SUKUNA TEST's (pictures of 60 a second, his cast's `fires`): far 22, DISMANTLE
        // 22 then 83 (the game's G_02_01 then G_03_01), the line level then crossed.
        "far" | "overhead" | "dismantle" if !game_fx(d.form) && comes(match (what, sukuna_test) { ("far", false) => 180.0, ("far", true) => 367.0, ("overhead", _) => 200.0, (_, false) => 780.0, _ => 367.0 }) => {
            let kind = match what { "far" => 25, "overhead" => 26, _ if sukuna_test => 26, _ => 27 };
            let (name, half, roll) = cut(kind);
            with(|s| {
                s.bits.push(SukunaBit { roll, grow: 1.4, ..sbit(name, ahead(add3(d.at, UP, 0.3), 1.6), half * 1.3, CUT, 6.0, now, 190) });
                s.bits.push(SukunaBit { grow: 1.6, ..sbit("imp_fx1", add3(d.at, UP, 0.3), 0.5 * half, [1.0; 3], 2.0, now, 130) });
            });
        }
        // The cuts fall on whom he holds whether each is felt or not.
        "cleave" if !sukuna_test && (300.0..1_450.0).contains(&d.ms) && d.foe.is_some() => {
            let foe = d.foe.unwrap_or(d.at);
            for _ in 0..2 {
                let name = ["hachi_fx1", "hachi_fx2", "hachi_fx3"][(sukuna_random() * 3.0) as usize % 3];
                let p = [foe[0] + (sukuna_random() - 0.5) * 2.4, foe[1] + (sukuna_random() - 0.5) * 2.4, foe[2] + (sukuna_random() - 0.4) * 2.0];
                let white = sukuna_random() < 0.35;
                with(|s| s.bits.push(SukunaBit { roll: turn(), grow: 1.15, ..sbit(name, p, 0.9 + sukuna_random(), if white { [1.0; 3] } else { CUT }, 5.0, now, 150) }));
            }
        }
        "dismantle" if sukuna_test && !game_fx(d.form) && comes(1_383.0) => {
            let (name, half, roll) = cut(27);
            with(|s| {
                s.bits.push(SukunaBit { roll, grow: 1.4, ..sbit(name, ahead(add3(d.at, UP, 0.3), 1.6), half * 1.4, CUT, 6.0, now, 220) });
                s.bits.push(SukunaBit { grow: 1.6, ..sbit("imp_fx10", add3(d.at, UP, 0.3), 0.6 * half, [1.0; 3], 2.0, now, 150) });
            });
        }
        // CLEAVE, then his Domain as the game's cinematic has it (his cast: the Cleave 101 pictures, the hands joined from 1683 ms,
        // the sign held from 2950 ms, the last cut at 4700 ms): its edge spreads on the ground round them both as his hands join.
        "cleave" if sukuna_test && d.ms < 5_000.0 => {
            let k = ramp(d.ms, 1_683.0, 2_950.0) * (1.0 - ramp(d.ms, 4_800.0, 5_000.0));
            let mid = d.foe.map_or(d.at, |f| add3(d.at, sub3(f, d.at), 0.5));
            orbs.push(shape([mid[0], mid[1], feet[2] + 0.05], 1.0 + 8.0 * k + 0.3 * (secs * 3.0).sin(), RED, 0.9 * k, ORB_RING, secs, Some(UP), 0.0));
            orbs.push(shape(add3(d.at, UP, 0.1), 1.1 * pulse, RED, 0.4 * k, ORB_RED, secs * 0.6, None, 0.0));
            gojo_light(d.at, (255, 35, 25), 8.0, 2.0 + 8.0 * k);
            if d.foe.is_some() && (200.0..4_700.0).contains(&d.ms) && !game_fx(d.form) {
                let foe = d.foe.unwrap_or(d.at);
                for _ in 0..2 {
                    let name = ["hachi_fx1", "hachi_fx2", "hachi_fx3"][(sukuna_random() * 3.0) as usize % 3];
                    let p = [foe[0] + (sukuna_random() - 0.5) * 2.4, foe[1] + (sukuna_random() - 0.5) * 2.4, foe[2] + (sukuna_random() - 0.4) * 2.0];
                    let white = sukuna_random() < 0.35;
                    with(|s| s.bits.push(SukunaBit { roll: turn(), grow: 1.15, ..sbit(name, p, 0.9 + sukuna_random(), if white { [1.0; 3] } else { CUT }, 5.0, now, 150) }));
                }
            }
        }
        // The fire as a bow in his hands, until it leaves them (SUKUNA TEST's leaves at the 140th picture).
        "fuga" if d.ms < if sukuna_test { 2_333.0 } else { 2_300.0 } => {
            let k = ramp(d.ms, 150.0, if sukuna_test { 2_150.0 } else { 2_100.0 });
            let frame = ["fuga_1", "fuga_2", "fuga_3", "fuga_4", "fuga_5", "fuga_6", "fuga_7", "fuga_8"][(d.ms as u64 / 60 % 8) as usize];
            let bow = ahead(d.hands[1], 0.1);
            with(|s| s.bits.push(sbit(frame, bow, 0.3 + 0.8 * k, FIRE, 4.0, now, 70)));
            gojo_light(bow, (255, 200, 60), 5.0 + 5.0 * k, 4.0 + 8.0 * k);
        }
        "dashcleave" if comes(250.0) => with(|s| {
            s.bits.push(SukunaBit { roll: 1.5708, grow: 1.3, ..sbit("kai_fx1", ahead(add3(d.at, UP, 0.2), 0.8), 3.2, CUT, 6.0, now, 240) });
        }),
        // The STAMP's wave: SUKUNA TEST's at the start of D_01_02 in his AXE KICK, STAMP (179 pictures in).
        "stomp" | "chain" if comes(if what == "chain" { 2_983.0 } else { 600.0 }) && (what == "stomp" || sukuna_test) => {
            gojo_scorch(feet, 3.0);
            gojo_boom_shaking(feet, true, 0.4);
            fx::play("g_crack_fx", fx_at(feet, 0.9, 0.0), now);
            fx::play("goku_stone", fx_at(feet, 0.5, 0.3), now);
            // His game's own wave is there instead (FX_CP_020_00111, his `fx/bt3.toml`).
            if !game_fx(d.form) {
                with(|s| {
                    s.flashes.push(Flash { at: add3(feet, UP, 0.1), look: ORB_RING, size: [0.5, 8.0], colour: RED, strength: 1.2, flat: Some(UP), born: now, life: 480 });
                    s.bits.push(SukunaBit { roll: turn(), grow: 1.6, ..sflat("imp_fx10", add3(feet, UP, 0.1), 2.4, [1.0; 3], 4.0, now, 220, false) });
                });
            }
        }
        _ => {}
    }
}

/// The Domain round them: a ball that stands on the ground and holds both of them and the one who looks.
fn bubble(d: &Doing, eye: Option<[f32; 3]>) -> ([f32; 3], f32) {
    const R: f32 = 30.0;
    let foe = d.foe.unwrap_or(d.at);
    let mid = add3(d.at, sub3(foe, d.at), 0.5);
    let floor = d.at[2].min(foe[2]) - 0.98;
    let sink = [Some(d.at), Some(foe), eye].into_iter().flatten().map(|p| {
        let far = ((p[0] - mid[0]).powi(2) + (p[1] - mid[1]).powi(2)).min(R * R * 0.9);
        R - (R * R - far).sqrt() - (p[2] - 0.98 - floor).max(0.0)
    });
    let sink = sink.fold(0.0f32, f32::max) + 0.35;
    ([mid[0], mid[1], floor - sink + R], R)
}

/// What has been lit and is not yet out, once a pass.
pub(super) fn draw(now: u64, orbs: &mut Orbs) {
    let Some(s) = &mut *SEEN.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    s.bits.retain(|b| now < b.born + b.life);
    s.flashes.retain(|f| now < f.born + f.life);
    for f in &s.flashes {
        let k = now.saturating_sub(f.born) as f32 / f.life.max(1) as f32;
        let out = 1.0 - (1.0 - k) * (1.0 - k);
        let (size, strength) = (f.size[0] + (f.size[1] - f.size[0]) * out, f.strength * (1.0 - k * k));
        let (secs, colour) = (now.saturating_sub(f.born) as f32 / 1000.0, match f.look {
            // The strokes come down then go; the bolts come out.
            ORB_LINES => [(4.0 * k * (1.0 - k)).min(1.0), f.colour[1], 0.0],
            ORB_BOLTS => [f.colour[0], f.colour[1], (k * 5.0).min(1.0)],
            _ => f.colour,
        });
        orbs.push(shape(f.at, size, colour, strength, f.look, secs, f.flat, 0.0));
    }
    // (The picture holds 320 shapes in all: the latest of them, the others' kept.)
    let from = s.bits.len().saturating_sub(170);
    bits_orbs(&s.bits[from..], now, orbs, 150);
}

/// The fight is over: nothing of theirs stays.
pub(super) fn clear() {
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doing(form: usize, what: &str, ms: f32) -> Doing<'_> {
        Doing { who: 1, form, what: Some(what), ms, at: [0.0, 0.0, 1.0], front: [0.0, 1.0, 0.0], hands: [[0.3, 0.6, 1.3], [-0.3, 0.6, 1.3]], foe: Some([0.0, 8.0, 1.0]) }
    }

    #[test]
    fn their_shots_are_theirs_alone() {
        let of = |key: &str| fighters::FORMS.iter().position(|f| f.key == key).unwrap();
        assert!(is(of("gojo")) && is(of("sukuna")) && !is(of("base")) && !is(of("jotaro")));
        assert_eq!((kind(of("gojo"), "purple"), kind(of("base"), "purple"), kind(of("sukuna"), "volley")), (24, 0, 0));
        assert!(SHOTS.iter().all(|s| theirs(s.1)) && !theirs(0) && !theirs(fight::BOMB));
    }

    /// Both who fight and the one who looks are inside the Domain, wherever they stand.
    #[test]
    fn the_domain_holds_everyone() {
        for (foe, eye) in [([0.0, 14.0, 1.0], [1.0, -6.0, 2.2]), ([9.0, 0.0, 6.0], [-7.0, 3.0, 1.2]), ([0.0, 0.5, 1.0], [0.0, -3.0, 0.4])] {
            let d = Doing { foe: Some(foe), ..doing(32, "void", 2_000.0) };
            let (c, r) = bubble(&d, Some(eye));
            for p in [d.at, foe, eye, [0.0, 0.0, 0.05], [foe[0], foe[1], foe[2] - 0.95]] {
                assert!(len3(sub3(p, c)) < r, "{p:?} is out of {c:?} {r}");
            }
        }
    }

    /// Every look of theirs stays within what the picture holds, finite, and goes out.
    #[test]
    fn what_is_lit_goes_out() {
        let (gojo, sukuna) = (32, 36);
        let mut now = 10_000;
        for (form, what) in [(gojo, "blue"), (gojo, "red"), (gojo, "purple"), (gojo, "void"), (gojo, "charge_loop"), (gojo, "guard_mid_hit"), (sukuna, "cleave"), (sukuna, "fuga"), (sukuna, "dismantle"), (sukuna, "stomp"), (sukuna, "dashcleave")] {
            for n in 0..240 {
                let mut orbs = Vec::new();
                step(&doing(form, what, n as f32 * 16.6), now, &mut orbs);
                if n == 30 {
                    struck(form, "gk_x_finish", React::Launch, [0.0, 8.0, 1.0], [0.0, 1.0, 0.0], now);
                    gone(form, [0.0; 3], now);
                }
                draw(now, &mut orbs);
                assert!(orbs.len() < 200 && orbs.iter().flatten().all(|v| v.is_finite()), "{what} {}", orbs.len());
                now += 16;
            }
        }
        let mut orbs = Vec::new();
        draw(now + 10_000, &mut orbs);
        assert!(orbs.is_empty());
        clear();
    }
}
