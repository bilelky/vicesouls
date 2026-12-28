//! LOCAL (GOKU, 12/12/2026, docs/custom/BT3_EFFETS.md): the layered effects of `larp_modmenu::vfx` in the game. The
//! techniques, the fight and the aura say here what shows and where (the script's pass); the scene's pass moves them on
//! and hangs them from the body as it is drawn, so that nothing trails behind him. Nothing of it shows when the
//! player wants our own effects (EFFECTS in the menu) or when his files are not there: [`own`] says it.
use super::*;
use larp_modmenu::clips::{self, Skeleton};
use larp_modmenu::fighters::{self, FORMS};
use larp_modmenu::vfx::ledger::{Ledger, Of, TRAILS};
use larp_modmenu::vfx::{self, Arcs, Aura, Body, Event, Places, Play, View};
use std::sync::OnceLock;

/// The keys of what is held.
pub(super) const RECHARGE: u64 = 1;
pub(super) const BEAM: u64 = 2;
pub(super) const SHOT: u64 = 3;
pub(super) const TURN: u64 = 4;
pub(super) const TECHNIQUE: u64 = 5;
pub(super) const GRIP: u64 = 6;
/// Where two beams meet.
pub(super) const CLASH: u64 = 7;
/// The balls', from this on.
pub(super) const BALLS: u64 = 1 << 32;

/// Added to a key: the other fighter's (`rival`), whose body its effects hang from.
pub(super) const RIVAL: u64 = 1 << 40;

/// What is held is asked for again at each pass; forgotten this long, it ends.
const FORGOTTEN_MS: u64 = 250;
const MOST_LOOSE: usize = 24;

/// What an effect hangs from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hold {
    /// His pelvis, his two palms as they are drawn (the point given when they are not).
    Body,
    Hands,
    Point,
}

struct Held {
    key: u64,
    play: Play,
    hold: Hold,
    at: [f32; 3],
    /// The beam's head, when it has one.
    head: Option<[f32; 3]>,
    aim: [f32; 3],
    scale: f32,
    seen: u64,
    /// The colour it takes, when it is another form's lent to this one.
    tint: Option<[f32; 3]>,
}

#[derive(Default)]
struct Wish {
    style: usize,
    lit: bool,
    level: f32,
    peak: bool,
    dash: bool,
    bolts: bool,
    seen: u64,
}

/// A body's own light.
#[derive(Default)]
struct Lit {
    wish: Wish,
    aura: Option<Aura>,
    arcs: Option<Arcs>,
}

#[derive(Default)]
struct Stage {
    held: Vec<Held>,
    /// What plays once, and on whose body (0 his, 1 the other's).
    loose: Vec<(Play, Hold, Places, usize)>,
    lit: [Lit; 2],
    seed: u32,
    /// Whether his effects are drawn as light ([`shines`]), then the other's.
    hot: [bool; 2],
    last: u64,
    /// The most squares, for the log.
    most: usize,
    said: u64,
    /// What the movements themselves let out (docs/custom/STORM_EFFECTS.md).
    wakes: vfx::Wakes,
    /// What each of them was seen to be, for the log; when they were last written together.
    ledger: Ledger,
    summed: u64,
}

/// Whose effects are drawn as the light they are (the player, 28/12: "améliorer visuellement les VFX de Naruto, Naruto adulte et
/// Sasuke"), by what he plays. `LARP_MOD_HOT=0`: nobody's, all as before.
fn shines(clip: &str) -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("LARP_MOD_HOT").as_deref() != Ok("0")) && ["gk_naruto", "gk_hokage", "gk_sasuke"].iter().any(|w| clip.starts_with(w))
}

/// What the effects of a pass light round them; the explosions among `orbs` are light too while one of those fights.
pub(in crate::modgame) fn lights(quads: &[vfx::Quad], orbs: &mut [[f32; larp_modmenu::scene::ORB_FLOATS]]) -> Vec<vfx::Light> {
    use larp_modmenu::scene::{ORB_HOT, ORB_SPRITE};
    if stage(|s| s.hot != [false; 2]) {
        // (Those that face the eye: a mark on the ground lies on it.)
        orbs.iter_mut().filter(|o| o[8] == ORB_SPRITE && o[9] < ORB_HOT && o[12..15] == [0.0; 3]).for_each(|o| o[9] += ORB_HOT);
    }
    vfx::library().map_or(Vec::new(), |l| vfx::lights(quads, l, orbs))
}

static STAGE: std::sync::Mutex<Option<Stage>> = std::sync::Mutex::new(None);

fn stage<T>(f: impl FnOnce(&mut Stage) -> T) -> T {
    f(STAGE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Stage::default))
}

/// The name of `form`'s own effects when they are to be shown and his file has them: the four modern forms' come from the
/// characters he chose in his modded copy (13/12).
pub(super) fn own(form: usize) -> Option<&'static str> {
    vfx::warm();
    // Said by its recharge being in the file, looked for once: asked at every pass, of every body.
    static THERE: OnceLock<[bool; FORMS.len()]> = OnceLock::new();
    let library = vfx::library()?;
    let there = THERE.get_or_init(|| std::array::from_fn(|i| library.effect(&format!("{}_charge", FORMS[i].key)).is_some()));
    (larp_modmenu::features::bt3_effects() && *there.get(form)?).then_some(FORMS[form].key)
}

impl Stage {
    fn dice(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.seed
    }
}

/// `name` shown under `key` as long as it is asked for, its places as they are now. Whether it is one of the file's.
#[allow(clippy::too_many_arguments)]
pub(super) fn hold(key: u64, name: &str, hold: Hold, at: [f32; 3], head: Option<[f32; 3]>, aim: [f32; 3], scale: f32, now: u64) -> bool {
    stage(|s| {
        if let Some(h) = s.held.iter_mut().find(|h| h.key == key && !h.play.finishing()) {
            (h.hold, h.at, h.head, h.aim, h.scale, h.seen) = (hold, at, head, aim, scale, now);
            return true;
        }
        let Some(effect) = vfx::library().and_then(|l| l.effect(name)) else { return false };
        let seed = s.dice();
        s.held.push(Held { key, play: Play::new(&effect, seed), hold, at, head, aim, scale, seen: now, tint: None });
        true
    })
}

/// As [`hold`], of what `event` begins in it alone: a ball thrown has no more of what gathered it. Nothing begins by it, it
/// is not thrown (FINAL EXPLOSION, let out where he stands): it stays on whom gathered it.
#[allow(clippy::too_many_arguments)]
pub(super) fn hold_from(key: u64, name: &str, event: Event, at: [f32; 3], aim: [f32; 3], scale: f32, now: u64) {
    stage(|s| {
        if let Some(h) = s.held.iter_mut().find(|h| h.key == key && !h.play.finishing()) {
            (h.at, h.aim, h.scale, h.seen) = (at, aim, scale, now);
            return;
        }
        let Some(effect) = vfx::library().and_then(|l| l.effect(name)).filter(|e| e.has(event)) else { return };
        let seed = s.dice();
        s.held.push(Held { key, play: Play::moment(&effect, event, seed, f32::MAX), hold: Hold::Point, at, head: None, aim, scale, seen: now, tint: None });
    });
}

/// Something happened to what is held under `key`.
pub(super) fn signal(key: u64, event: Event) {
    stage(|s| s.held.iter_mut().filter(|h| h.key == key && !h.play.finishing()).for_each(|h| h.play.signal(event)));
}

/// How far past the one it holds the beam of a scene goes, in metres.
const PAST_HIM: f32 = 14.0;

/// The effect of a technique the runtime does, as long as its gesture goes on: on his body, or, for a scene that throws a
/// beam at the one it holds (a mark that ends by `beam`), gathered between his hands, then from them to him.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Worn {
    pub name: String,
    /// The clips it goes with begin by this.
    pub clips: String,
    /// `None`: his body; whether it has left his hands.
    pub beam: Option<bool>,
}

impl Worn {
    /// A mark (`fx name event beam`) told: what is worn from then on.
    #[allow(clippy::too_many_arguments)]
    pub fn told(was: Option<Worn>, key: u64, (name, event, beam): (&str, &str, bool), clip: &str, at: [f32; 3], way: [f32; 3], him: Option<[f32; 3]>, now: u64) -> Option<Worn> {
        let mut w = was.filter(|w| w.name == name).unwrap_or_else(|| Worn { name: name.to_owned(), clips: clip.rsplit_once('_').map_or(clip, |c| c.0).to_owned(), beam: None });
        if beam {
            w.beam = Some(event == "fire" || w.beam == Some(true));
        }
        if !w.shows(key, at, way, him, now) {
            return None;
        }
        match event {
            "fire" => signal(key, Event::Fire),
            "end" => {
                signal(key, Event::Stop);
                release(key);
                return None;
            }
            _ => {}
        }
        Some(w)
    }

    /// Shown for one more pass; `him`: the one the beam goes to. Whether it is one of the file's.
    pub fn shows(&self, key: u64, at: [f32; 3], way: [f32; 3], him: Option<[f32; 3]>, now: u64) -> bool {
        let Some(fired) = self.beam else { return hold(key, &self.name, Hold::Body, at, None, way, 1.0, now) };
        // Through him and well past him: its end is never seen on the one it carries.
        let on = him.filter(|_| fired).map(|h| [h[0], h[1], h[2] + 0.2]);
        let aim = on.map(|h| norm3(sub3(h, at))).filter(|a| a.iter().all(|v| v.is_finite())).unwrap_or(way);
        let head = on.map(|h| add3(h, aim, PAST_HIM));
        hold(key, &self.name, Hold::Hands, at, head, aim, 1.0, now)
    }
}

/// What was held under `from` goes on under `to` (the ball in his hand leaves it).
pub(super) fn rename(from: u64, to: u64) {
    stage(|s| s.held.iter_mut().filter(|h| h.key == from && !h.play.finishing()).for_each(|h| h.key = to));
}

/// What is held under `key` takes `colour` in place of its own.
pub(super) fn tint(key: u64, colour: [f32; 3]) {
    stage(|s| s.held.iter_mut().filter(|h| h.key == key).for_each(|h| h.tint = Some(colour)));
}

/// It ends, as the file has it end.
pub(super) fn release(key: u64) {
    stage(|s| s.held.iter_mut().filter(|h| h.key == key).for_each(|h| h.play.finish()));
}

/// Whether `name` is among the player's own effects and they are wanted.
pub(super) fn there(name: &str) -> bool {
    larp_modmenu::features::bt3_effects() && vfx::library().is_some_and(|l| l.effect(name).is_some())
}

/// The name of `what` among the effects of `form`'s own character (a Storm fighter's: docs/custom/STORM_EFFECTS.md).
fn named(form: usize, what: &str) -> Option<String> {
    let name = format!("{}_{what}", larp_modmenu::forms::form(form)?.style);
    there(&name).then_some(name)
}

/// What `shot` of `form` is while it flies, where its character has its own (`<style>_shot_<shot>`): asked as it leaves.
pub(super) fn shot(form: usize, shot: &str) -> Option<&'static str> {
    // Each name made once: a few, those of the shots of the movesets.
    static MADE: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let name = named(form, &format!("shot_{shot}"))?;
    let mut made = MADE.lock().ok()?;
    if let Some(n) = made.iter().find(|n| **n == name) {
        return Some(n);
    }
    let n: &'static str = Box::leak(name.into_boxed_str());
    made.push(n);
    Some(n)
}

/// Whether that character has `what` of its own.
pub(super) fn has(form: usize, what: &str) -> bool {
    named(form, what).is_some()
}

/// `what` of `form`'s own character, once, whole, at `at`; whether it has one.
pub(super) fn its(form: usize, what: &str, at: [f32; 3], aim: [f32; 3], seconds: f32) -> bool {
    sized(form, what, at, aim, 1.0, seconds)
}

/// `what` of `form`'s own character, once, whole, `scale` times as large, at `at`; whether it has one.
pub(super) fn sized(form: usize, what: &str, at: [f32; 3], aim: [f32; 3], scale: f32, seconds: f32) -> bool {
    let name = named(form, what);
    if let Some(name) = &name {
        burst(name, Event::Start, at, aim, scale, seconds);
    }
    name.is_some()
}

/// What `event` begins in `name`, once, at `at`.
pub(super) fn burst(name: &str, event: Event, at: [f32; 3], aim: [f32; 3], scale: f32, seconds: f32) {
    stage(|s| {
        let Some(effect) = vfx::library().and_then(|l| l.effect(name)) else { return };
        let seed = s.dice();
        if s.loose.len() >= MOST_LOOSE {
            s.loose.remove(0);
        }
        s.loose.push((Play::moment(&effect, event, seed, seconds), Hold::Point, Places::one(at, aim, scale), 0));
    });
}

/// `name` whole, on his body (`who` 0) or the other fighter's (1), ending after `seconds`.
pub(super) fn on_body(name: &str, who: usize, at: [f32; 3], seconds: f32) {
    stage(|s| {
        let Some(effect) = vfx::library().and_then(|l| l.effect(name)) else { return };
        let seed = s.dice();
        s.loose.push((Play::once(&effect, seed, seconds), Hold::Body, Places::one(at, [0.0, 1.0, 0.0], 1.0), who));
    });
}

/// A blow that met someone: which of the file's impacts, after the numbers of his blows there (docs/custom/BT3_EFFETS.md).
/// `level`: how charged the blow was (0 to 1); `last`: the one that ends a chain.
pub(super) fn struck(form: usize, react: remote::React, level: f32, last: bool, at: [f32; 3], way: [f32; 3]) {
    // A Storm fighter's: the blows of a chain have one, those that send away the other, whatever the charge.
    let own = match react {
        remote::React::Stagger => "hit1",
        remote::React::Launch => "hit2",
        remote::React::Lift | remote::React::Slam => "hit3",
        remote::React::Bind | remote::React::None => return,
    };
    if its(form, own, at, way, 0.6) {
        return;
    }
    let (name, event) = impact(react, level, last);
    burst(name, event, at, way, 1.0, 0.5);
}

fn impact(react: remote::React, level: f32, last: bool) -> (&'static str, Event) {
    match react {
        remote::React::Stagger => ("hit1", if last { Event::Stop } else { Event::Start }),
        remote::React::Launch => ("hit2", if level < 0.3 { Event::Start } else if level < 0.99 { Event::Fire } else { Event::Stop }),
        remote::React::Lift => ("hit3", Event::Fire),
        remote::React::Slam => ("hit3", Event::Stop),
        // A bond strikes nobody: the light of the hand that holds him is the technique's own.
        remote::React::Bind | remote::React::None => ("", Event::Start),
    }
}

/// The lightning that always runs on his body, whatever his ki and whether he has his aura: SSJ2 and SSJ3, as the first
/// game's files have it, VEGETA's SSJ2 too. SSJ4 had it for one batch at the player's request; he took it back (13/12).
pub(super) fn sparks(form: usize) -> bool {
    fighters::form(form).sparks
}

/// A form's aura on a body: whether it is lit and how tall (0 to 1), from his ki and from what he does (`busy`: gathering,
/// powered up, dashing, a technique). As the first game has it: from half his ki on, taller as he has more. The two ULTRA
/// INSTINCT always have theirs, standing still as fighting, as tall as with all his ki (the player, 13/12: his wish, not the
/// game's, which lights them as the others).
pub(super) fn aura_of(form: usize, ki: f32, busy: bool) -> (bool, f32) {
    let always = fighters::form(form).always;
    let level = if always { 1.0 } else { 0.55 + 0.9 * (ki - 0.5) };
    (always || ki >= 0.5 || busy, level.clamp(if busy { 0.6 } else { 0.0 }, 1.0))
}

/// How the aura of `who` (0 him, 1 the other fighter) is to be from now on. `level` 0 to 1.
#[allow(clippy::too_many_arguments)]
pub(super) fn aura(who: usize, form: usize, lit: bool, level: f32, peak: bool, dash: bool, now: u64) {
    stage(|s| {
        s.lit[who].wish = Wish { style: fighters::form(form).aura, lit, level, peak, dash, bolts: sparks(form), seen: now };
    });
}

/// All of it gone at once.
pub(super) fn clear() {
    summed("put away");
    *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Every effect there has been since the last time, written together.
pub(super) fn summed(why: &str) {
    let now = waypoint_clock();
    if let Some(s) = STAGE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.ledger.close(now, why == "put away");
        s.ledger.sums(why);
        s.summed = now;
    }
}

/// How often the effects are written together when no battle ends.
const SUMMED_MS: u64 = 120_000;

/// Between his two palms.
fn palms(joints: &Skeleton) -> Option<[f32; 3]> {
    let (r, l) = (clips::palm(joints, true)?.0, clips::palm(joints, false)?.0);
    let m = [0, 1, 2].map(|i| (r[i] + l[i]) * 0.5);
    m.iter().all(|v| v.is_finite()).then_some(m)
}

/// The squares of this pass, far to near: everything moved on by the time gone, hung from `joints` (him as he is drawn, then the
/// other fighter).
pub(in crate::modgame) fn now(view: &View, joints: [Option<&Skeleton>; 2]) -> Vec<vfx::Quad> {
    let mut slot = STAGE.lock().unwrap_or_else(|e| e.into_inner());
    // What a movement lets out asks for nothing: without this, nothing of it was seen before the first blow landed, of
    // whoever has no aura of his own (NARUTO, his ball, 17/12; JOTARO and DIO too).
    if slot.is_none() && larp_modmenu::features::bt3_effects() && joints.iter().any(|j| j.is_some()) {
        *slot = Some(Stage::default());
    }
    let Some(s) = slot.as_mut() else { return Vec::new() };
    let _timed = perf::time(perf::Part::Effects);
    let now = waypoint_clock();
    let dt = now.saturating_sub(std::mem::replace(&mut s.last, now)).min(100) as f32 / 1000.0;
    let mut quads = Vec::new();
    let pelvis = joints.map(|j| j.map(|j| j[0]).filter(|p| p.iter().all(|v| v.is_finite())));
    let hands = joints.map(|j| j.and_then(palms));
    let Some(library) = vfx::library() else { return quads };
    let does = [clips::HIS.moment(now), clips::RIVAL.moment(now)];
    let stands = stand::bearers();
    let sent = doubles::sent_bearers();
    // For the log: whose it is, what he does, the middle of each body.
    let doing = |who: usize| does[who].as_ref().map_or(("", 0.0), |(clip, ms, _)| (&**clip, *ms));
    let middle = |body: usize| if body < 2 { pelvis[body] } else { stands.iter().find(|s| 2 + s.0 == body).map(|s| s.4[0]) };
    let full = |q: &Vec<vfx::Quad>| q.len() >= vfx::MOST_QUADS;
    // (Kept between two movements: what is still out does not change its look when he stops.)
    (s.hot.iter_mut().zip(&does)).for_each(|(h, d)| if let Some((clip, ..)) = d { *h = shines(clip) });
    let hot = s.hot;
    let heat = |quads: &mut [vfx::Quad], hot: bool| quads.iter_mut().for_each(|q| q.hot = hot);

    for (who, (lit, b)) in s.lit.iter_mut().zip(joints.map(|j| j.and_then(Body::of))).enumerate() {
        let w = &lit.wish;
        let first = quads.len();
        let alive = now.saturating_sub(w.seen) < FORGOTTEN_MS && larp_modmenu::features::bt3_effects();
        let Some(b) = &b else { continue };
        if lit.aura.is_none() && alive && w.lit {
            lit.aura = Aura::new(&library.aura, w.style, 7);
        }
        if let Some(a) = &mut lit.aura {
            a.set_style(w.style);
            a.step(dt, b, alive && w.lit, w.level, alive && w.peak);
            a.dash(dt, alive && w.dash);
            if a.lit() {
                let before = quads.len();
                a.draw(view, 1.0, 1.0, &mut quads);
                vfx::dim(&mut quads[before..], larp_modmenu::prefs::aura());
                let of = Of { id: TRAILS >> 1 | who as u64, name: "aura", body: who, clip: "", ms: 0.0, on: "body", at: pelvis[who], motes: 0, full: full(&quads) };
                s.ledger.note(&of, &quads[before..], pelvis[who], view.eye, now);
            }
        }
        if lit.arcs.is_none() && alive && w.bolts {
            lit.arcs = Arcs::new(&library.aura, 5);
        }
        if let Some(a) = &mut lit.arcs {
            a.step(dt, b, alive && w.bolts, w.peak);
            a.draw(view, 1.0, &mut quads);
        }
        heat(&mut quads[first..], hot[who]);
    }
    for h in &mut s.held {
        if now.saturating_sub(h.seen) > FORGOTTEN_MS {
            h.play.finish();
        }
        let who = usize::from(h.key & RIVAL != 0);
        let at = match h.hold {
            Hold::Body => pelvis[who].unwrap_or(h.at),
            // The beam leaves a hand before the palms, as its line is reckoned.
            Hold::Hands => hands[who].filter(|p| len3(sub3(*p, h.at)) < 2.0).map_or(h.at, |p| if h.head.is_some() { add3(p, h.aim, 0.12) } else { p }),
            Hold::Point => h.at,
        };
        let mut places = Places::one(at, h.aim, h.scale);
        if let Some(head) = h.head {
            (places.at[4], places.at[5]) = (head, head);
        }
        h.play.step(dt, &places);
        let before = quads.len();
        h.play.draw(view, &mut quads);
        if let Some(c) = h.tint {
            vfx::recolour(&mut quads[before..], c);
        }
        if h.key & !RIVAL == RECHARGE {
            vfx::dim(&mut quads[before..], larp_modmenu::prefs::aura().powf(vfx::GATHERED));
        }
        heat(&mut quads[before..], hot[who]);
        let (clip, ms) = doing(who);
        let on = match h.hold {
            Hold::Body => "body",
            Hold::Hands => "hands",
            Hold::Point => "point",
        };
        s.ledger.note(&Of { id: h.play.id(), name: h.play.name(), body: who, clip, ms, on, at: h.play.at(), motes: h.play.motes(), full: full(&quads) }, &quads[before..], pelvis[who], view.eye, now);
    }
    s.held.retain(|h| !h.play.done());
    for (play, hold, places, who) in &mut s.loose {
        if *hold == Hold::Body
            && let Some(p) = pelvis[*who]
        {
            places.at = [p; vfx::NODES];
        }
        play.step(dt, places);
        let before = quads.len();
        play.draw(view, &mut quads);
        heat(&mut quads[before..], hot[*who]);
        let (clip, ms) = doing(*who);
        s.ledger.note(&Of { id: play.id(), name: play.name(), body: *who, clip, ms, on: if *hold == Hold::Body { "body" } else { "burst" }, at: play.at(), motes: play.motes(), full: full(&quads) }, &quads[before..], pelvis[*who], view.eye, now);
    }
    s.loose.retain(|l| !l.0.done());
    if larp_modmenu::features::bt3_effects() {
        let heading = f32::from_bits(SUKUNA_FRONT.load(Ordering::Relaxed)).to_radians();
        let fronts = [heading.is_finite().then(|| [-heading.sin(), heading.cos()]), rival::front()];
        let mut all: Vec<vfx::Bearer> = Vec::with_capacity(4);
        for (id, ((joints, front), does)) in joints.iter().zip(fronts).zip(&does).enumerate() {
            if let (Some(joints), Some(front), Some((clip, ms, ended))) = (joints, front, does) {
                all.push(vfx::Bearer { id, clip, ms: *ms, ended: *ended, joints, front });
            }
        }
        all.extend(stands.iter().map(|(who, clip, ms, ended, joints, front)| vfx::Bearer { id: 2 + who, clip, ms: *ms, ended: *ended, joints, front: *front }));
        // The doubles sent off: what their movements let out (the Rasengan they carry), on them.
        all.extend(sent.iter().map(|(id, clip, ms, ended, joints, front)| vfx::Bearer { id: *id, clip, ms: *ms, ended: *ended, joints, front: *front }));
        s.wakes.step(library, &all, dt);
        let ledger = &mut s.ledger;
        let (from, mut whose) = (quads.len(), Vec::new());
        s.wakes.draw_told(view, &mut quads, &mut |of, its| {
            whose.push((its.len(), shines(of.clip)));
            ledger.note(of, its, middle(of.body), view.eye, now)
        });
        let mut at = from;
        for (many, hot) in whose {
            heat(&mut quads[at..at + many], hot);
            at += many;
        }
    }
    s.ledger.close(now, false);
    quads.truncate(vfx::MOST_QUADS);
    vfx::temper(&mut quads, view.eye);
    vfx::sort(&mut quads, view.eye);
    s.most = s.most.max(quads.len());
    if s.most > 0 && now.saturating_sub(s.said) > 5_000 {
        tracing::info!(squares = s.most, room = vfx::MOST_QUADS, held = s.held.len(), loose = s.loose.len(), "mod menu: GOKU, layered effects");
        if s.most >= vfx::MOST_QUADS {
            tracing::warn!(squares = s.most, "mod menu: MEASURE, no room for every square: what was drawn last is cut");
        }
        (s.most, s.said) = (0, now);
    }
    if s.summed == 0 {
        s.summed = now;
    } else if now.saturating_sub(s.summed) > SUMMED_MS {
        s.ledger.sums("two minutes");
        s.summed = now;
    }
    quads
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each reaction has its own impact, and a fuller charge another one.
    #[test]
    fn every_blow_has_its_impact() {
        use remote::React::*;
        let all = [(Stagger, 0.0, false), (Stagger, 0.0, true), (Launch, 0.0, false), (Launch, 0.5, false), (Launch, 1.0, false), (Lift, 0.0, false), (Slam, 0.0, false)].map(|(r, l, e)| impact(r, l, e));
        for (i, a) in all.iter().enumerate() {
            assert!(!all[..i].contains(a), "{a:?} twice");
        }
    }

    /// ULTRA INSTINCT is lit with no ki at all and standing still, at one height, and so are the cloaks that burn of NARUTO's
    /// (KURAMA's, BARYON's); the others as the first game has it.
    #[test]
    fn ultra_instinct_always_has_its_aura() {
        assert!(FORMS[7].always && FORMS[8].always);
        for form in 0..FORMS.len() {
            let always = FORMS[form].always;
            assert_eq!(aura_of(form, 0.0, false).0, always, "{form}");
            assert_eq!(aura_of(form, 0.0, false) == aura_of(form, 1.0, false), always, "{form}");
            assert!(aura_of(form, 0.0, true).0 && aura_of(form, 0.0, true).1 >= 0.6);
            assert_eq!(sparks(form), matches!(FORMS[form].key, "ssj2" | "ssj3" | "vssj2"));
        }
    }
}
