//! LOCAL (GOKU, 11/12/2026, docs/custom/GOKU_PORTAGE.md): the third character's techniques, after the Dragon Ball mods
//! the player gave (MetaGTA's Goku for GTA V, JulioNIB's DBZ script mod for its sounds, the San Andreas Goku mod for
//! its animations, baked by tools/bake-sa-ifp.py to `characters\goku\anims\gk_*.vanm`). Built on SUKUNA's engine (its
//! sprites, the clips, the shared damage helpers of GOJO's): KI BLAST and its BARRAGE, KIAI, KAMEHAMEHA (SUPER,
//! INSTANT), SPIRIT BOMB, the transformations (BASE to MASTERED ULTRA INSTINCT, each its own model, an aura),
//! INSTANT TRANSMISSION, FLIGHT and the close COMBO. Everything here runs on the title's script pass, as SUKUNA's.
use super::*;
use larp_modmenu::features::FunAction as F;
use larp_modmenu::fighters::{self, Light};
use larp_modmenu::{forms, perf, remote};
use larp_modmenu::kame::{Act, CLIPS, Input, Kame, Phase, Timing};
use larp_modmenu::scene::{ORB_BLUE, ORB_FLOATS};

/// The glows of GOKU's technique, aura and flight, for the scene (with GOJO's and SUKUNA's).
pub(super) static GOKU_ORBS: std::sync::Mutex<Vec<[f32; ORB_FLOATS]>> = std::sync::Mutex::new(Vec::new());
/// The technique running.
static GOKU: std::sync::Mutex<Option<Goku>> = std::sync::Mutex::new(None);
/// Lasting sprites outside a technique: the aura, the flight's wind, a transformation's leftovers.
static AMBIENT: std::sync::Mutex<Vec<SukunaBit>> = std::sync::Mutex::new(Vec::new());
/// FLIGHT: on, the place the character is held at (it moves by the sticks and keys), the clip shown (0 none,
/// 1 hovering, 2 flying), the last pass.
struct Flight {
    on: bool,
    at: [f32; 3],
    clip: u8,
    /// Since when that pose shows (ms), and how fast he turns, to his left (degrees a second).
    since: u64,
    turning: f32,
    last: u64,
    /// Metres still to go up (the take-off); he comes down to land; since when he pushes down with the ground under his
    /// feet (0: he does not); begun by a dash, so over once it ends near the ground.
    rise: f32,
    down: bool,
    low: u64,
    dash: bool,
    /// The way his body is turned up or down to (radians).
    tilt: f32,
}
static FLIGHT: std::sync::Mutex<Flight> = std::sync::Mutex::new(Flight { on: false, at: [0.0; 3], clip: 0, since: 0, turning: 0.0, last: 0, rise: 0.0, down: false, low: 0, dash: false, tilt: 0.0 });
/// SKIN GOKU was on at the last pass (to stop the flight and the aura when it goes off).
static WAS_ON: AtomicBool = AtomicBool::new(false);
/// Which of the ki blast's two hands throws next.
static HAND: AtomicU32 = AtomicU32::new(0);

/// Metres a second the flight moves at (by the stick or the keys; Shift: 2.5 times).
const FLIGHT_SPEED: f32 = 20.0;
/// How close to the ground his feet come in flight, metres.
const FLIGHT_LEAST: f32 = 0.15;
/// The take-off asked without a dash: how high, how fast (metres a second); how fast he comes down to land at most.
const TAKE_OFF: (f32, f32) = (3.0, 11.0);
const LANDS: f32 = 20.0;

/// The teleport to the reticle (L2 + left, the player, 19/12): gone where he is, there at once where the white mark in the
/// middle of the screen points, with the player's sound; nothing met within reach, where the view points (GOJO's TELEPORT).
/// The vanish and the coming back are his form's own, as INSTANT TRANSMISSION's.
fn blink(c0: u64, c1: u64, form: usize, now: u64) {
    let Some(from) = position_of(c0, c1) else { return };
    let aimed = reticle_spot(c0, c1, 150.0);
    let to = aimed.unwrap_or_else(|| gojo_teleport_to(c0, c1, from));
    let way = norm3([to[0] - from[0], to[1] - from[1], 0.0]);
    let front = if way.iter().all(|c| c.is_finite()) { way } else { [0.0, 1.0, 0.0] };
    fight::leaves(from, front, form, now);
    {
        let mut flight = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if flight.on {
            flight.at = to;
        }
    }
    put_mover(c0, c1, to);
    fight::comes(form, to, front, now);
    blink_heard();
    tracing::info!(?from, ?to, aimed = aimed.is_some(), far_m = len3(sub3(to, from)), "mod menu: GOKU, TELEPORT to the reticle");
}

/// What moves for him put at `p`: himself exactly there, a vehicle as the title does.
fn put_mover(c0: u64, c1: u64, p: [f32; 3]) {
    let mover = gojo_mover(c0, c1);
    if mover == (c0, c1) {
        ground::place(c0, c1, p);
    } else {
        gojo_place(mover.0, mover.1, p);
    }
}

/// A ball of ki flying (KI BLAST, the barrage, the SPIRIT BOMB thrown).
#[derive(Clone, Copy)]
struct Ball {
    at: [f32; 3],
    way: [f32; 3],
    speed: f32,
    radius: f32,
    colour: [f32; 3],
    born: u64,
    life: u64,
    /// What it does where it lands: 0 a ki blast, 1 the SPIRIT BOMB.
    kind: u8,
    /// Its effect (held on it while it flies), that effect's scale, the key it plays under; and the burst where it lands.
    fx: &'static str,
    fx_scale: f32,
    key: u64,
    burst: &'static str,
    /// A thing of his (`larp_modmenu::held`) in its place, with nothing that glows.
    thing: Option<u32>,
    /// What his character's own source shows of it while it flies (`<style>_shot_<shot>`, `cards::shot`), in place of a
    /// ball of ki; its burst is `<style>_burst_<shot>`.
    look: Option<&'static str>,
}

/// GOJO's and SUKUNA's looks in a fight of the runtime's.
#[path = "modgame_goku_curse.rs"]
mod curse;
/// The layered effects of his forms.
#[path = "modgame_goku_cards.rs"]
mod cards;
pub(super) use cards::{lights as lights_now, now as cards_now};

/// The ultimate SUKUNA (the player, 20/12): those of his own techniques (modgame.rs) that are SUKUNA (CURSED CLASH MOD)'s say
/// that fighter's lines and show his game's effects, from his files (`characters\sukunatest`): his first form, when there.
fn cc_form() -> Option<usize> {
    fighters::FORMS.iter().position(|f| f.key == "sukunatest").filter(|i| larp_modmenu::features::form_there(*i))
}

/// One of his sounds (`sounds.toml`), heard now.
pub(super) fn cc_sound(role: &str) {
    if let Some(form) = cc_form() {
        moment(role, form);
    }
}

/// One of his effects held at `at` as long as it is asked for at each pass; whether it is one of his.
pub(super) fn cc_hold(key: u64, name: &str, at: [f32; 3], aim: [f32; 3], now: u64) -> bool {
    cc_form().is_some() && cards::hold(key, name, cards::Hold::Point, at, None, aim, 1.0, now)
}

/// That effect let go: it ends as its file has it.
pub(super) fn cc_release(key: u64) {
    cards::release(key);
}
pub(super) use fight::{gone, morphs_now};
use larp_modmenu::remote::React;
use larp_modmenu::vfx::Event;

/// The fight the combat runtime runs (blows, ki shots), in a file of its own.
#[path = "modgame_goku_fight.rs"]
mod fight;
#[path = "modgame_goku_measure.rs"]
mod measure;
/// Where he is put: on the ground he stands on, or where he flies.
#[path = "modgame_goku_ground.rs"]
mod ground;
/// How he stands, jumps, falls and lands with a body of the first game's.
#[path = "modgame_goku_gait.rs"]
mod gait;
/// The other fighter, when he fights one of the runtime's.
#[path = "modgame_goku_rival.rs"]
mod rival;
pub(super) use rival::puppet;
/// Their Stands, and time stopped.
#[path = "modgame_goku_stand.rs"]
mod stand;
#[path = "modgame_goku_shots.rs"]
mod shots;
/// NARUTO's doubles beside his own movements.
#[path = "modgame_goku_doubles.rs"]
mod doubles;
/// The bodies the two who fight are followed by: their Stands, those they have called, their doubles.
pub(super) fn stands() -> Vec<(u32, larp_modmenu::clips::Skeleton, Option<larp_modmenu::scene::Turned>, usize)> {
    let mut all = stand::puppets();
    all.extend(called::puppets());
    all.extend(doubles::puppets());
    all
}
/// Those of the two fighters' that a scene draws, the one he fights first if it is there: which of them time holds
/// ([`Scene::held`](larp_modmenu::scene::Scene)), `first` of its puppets being the first of these.
pub(super) fn held(first: usize, whose: &[usize]) -> u32 {
    let Some(who) = stop::holds() else { return 0 };
    let its = whose.iter().enumerate().filter(|x| *x.1 == who).map(|(i, _)| 1u32.checked_shl((first + i + 1) as u32).unwrap_or(0)).sum::<u32>();
    its | u32::from(who == 0)
}
#[path = "modgame_goku_called.rs"]
mod called;
/// What a blow leaves on somebody for a while.
#[path = "modgame_goku_marks.rs"]
mod marks;
/// What they hold and throw.
#[path = "modgame_goku_things.rs"]
mod things;
pub(super) use things::placed as things_now;
#[path = "modgame_goku_stop.rs"]
mod stop;
#[path = "modgame_goku_still.rs"]
mod still;
/// How an ultimate ends in the title's world.
#[path = "modgame_goku_great.rs"]
mod great;
/// A fight of the plugin's off the game, for the tests.
#[cfg(test)]
#[path = "modgame_goku_arena.rs"]
pub(crate) mod arena;
/// Whom a sequence of two holds.
#[path = "modgame_goku_hold.rs"]
mod hold;

#[path = "modgame_goku_clash.rs"]
mod clash;

#[path = "modgame_goku_lock.rs"]
mod lock;
/// What he is heard by.
#[path = "modgame_goku_sound.rs"]
mod sound;
use sound::{blink_heard, charge_heard, charge_quiet, due, goku_loop, goku_loop_stop, goku_sfx, goku_sound, hum, hum_step, loop_step, moment, sound_or};

/// The KI BLAST's ball, its burst at the hand and its sound.
fn ki_blast_leaves(t: &mut Goku, from: [f32; 3], way: [f32; 3], now: u64, colour: [f32; 3], looks: &FormFx) {
    t.balls.push(Ball { at: from, way, speed: 55.0, radius: 0.32, colour, born: now, life: 2_500, kind: 0, fx: looks.ball, fx_scale: 0.9, key: ball_key(), burst: looks.burst, thing: None, look: None });
    fx::play(looks.burst, Place::facing(from, way).scaled(0.18).slowed(0.04), now);
    sound_or("ki_shot", larp_modmenu::features::goku_form(), || goku_sfx("dz_enrgb"));
}

/// A key for a new ball's effect.
fn ball_key() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    FX_BALLS + NEXT.fetch_add(1, Ordering::Relaxed) % 4096
}

/// The beam of a KAMEHAMEHA: from the hands, its way, how far it reaches now, its width.
#[derive(Clone, Copy)]
struct Beam {
    from: [f32; 3],
    way: [f32; 3],
    reach: f32,
    radius: f32,
    /// Whether it stopped on something (then it bursts at its end).
    blocked: bool,
}

struct Goku {
    kind: F,
    began: u64,
    last: u64,
    from: [f32; 3],
    front: [f32; 3],
    view: [f32; 3],
    /// What was done once (bits, each technique's own).
    done: u32,
    /// The last damage tick (ms) and who was hit already.
    tick: u64,
    hit: Vec<(u64, u64)>,
    bits: Vec<SukunaBit>,
    balls: Vec<Ball>,
    beam: Option<Beam>,
    /// The one a technique is on (INSTANT KAMEHAMEHA, COMBO).
    aim: Option<((u64, u64), [f32; 3])>,
    /// The form a TRANSFORM goes to.
    to_form: usize,
    /// LOCAL (12/12): the KAMEHAMEHA in phases, when it is that one, and which; the trunk's lean to the aim (radians).
    kame: Option<Kame>,
    look: KameLook,
    lean: f32,
    /// Held still on foot while it runs.
    held: bool,
    /// The moments of it still to be heard, and when (`sound_at`).
    later: Vec<(u64, &'static str)>,
}

/// LOCAL (12/12): the KAMEHAMEHA in phases given up (POWER DOWN while it runs).
static KAME_CANCEL: AtomicBool = AtomicBool::new(false);

/// What a KAMEHAMEHA in phases shows and does, beyond its times: the form's own (`larp_modmenu::forms`), or the first
/// one (BASE, validated in game on 12/12: nothing of it changes).
#[derive(Clone)]
struct KameLook {
    clips: [String; CLIPS.len()],
    /// The beam's head, metres a second.
    speed: f32,
    /// What it throws those it meets at, metres a second.
    push: f32,
    strong: bool,
    /// He appears before the one ahead, then it goes.
    warp: bool,
}

impl Default for KameLook {
    fn default() -> KameLook {
        KameLook { clips: CLIPS.map(str::to_owned), speed: 140.0, push: 22.0, strong: false, warp: false }
    }
}

/// What technique `kind` costs him in `form` (to `to`, a TRANSFORM): BT3's where it has it (`forms.toml`), else nothing.
fn cost_of(kind: F, form: usize, to: usize) -> remote::Cost {
    let Some(f) = forms::form(form) else { return Default::default() };
    match kind {
        F::GokuKamehameha => f.cost("kame"),
        F::GokuSuperKamehameha => f.cost("superkame"),
        F::GokuInstantKamehameha => f.cost("instant"),
        F::GokuSpiritBomb => f.cost("spirit_bomb"),
        F::GokuTeleport => f.cost("teleport"),
        F::GokuTransform => f.cost(&format!("to_{}", fighters::form(to).key)),
        _ => Default::default(),
    }
}

/// `cost` taken from his ki (`ask`: only whether he has it), unless the player wants it without limit.
fn pays(cost: remote::Cost, ask: bool) -> bool {
    larp_modmenu::features::ki_free() || remote::spend(cost, ask)
}

/// What a KAMEHAMEHA is heard by, each its own: the ki gathered, the cry, the beam (`larp_modmenu::sounds`).
fn kame_roles(kind: F) -> [&'static str; 3] {
    match kind {
        F::GokuSuperKamehameha => ["superkame_gather", "superkame_cry", "superkame_beam"],
        F::GokuInstantKamehameha => ["instant_gather", "instant_cry", "instant_beam"],
        _ => ["kame_gather", "kame_cry", "kame_beam"],
    }
}

/// Its name, for one that says it in the stance (VEGETA's FINAL FLASH): nothing for the others.
fn kame_call(kind: F) -> &'static str {
    match kind {
        F::GokuSuperKamehameha => "superkame_call",
        F::GokuInstantKamehameha => "instant_call",
        _ => "kame_call",
    }
}

/// The form whose beam it is: the SUPER KAMEHAMEHA is the first game's own, SUPER SAIYAN 2's, whole (its gestures, times,
/// effect, rings and sounds), for the forms that have none (the player, 12/12). SUPER SAIYAN 4 keeps his TENFOLD one. The
/// modern forms without one take BLUE's, the modded copy's own, when it is there.
fn beam_form(kind: F, form: usize) -> usize {
    let has = |i: usize| larp_modmenu::forms::form(i).is_some_and(|f| f.superkame.is_some());
    if kind == F::GokuSuperKamehameha && fighters::of(form).first == 0 && form != 4 && !has(form) {
        if form > 4 && has(6) { 6 } else if has(2) { 2 } else { form }
    } else {
        form
    }
}

/// The KAMEHAMEHA in phases begun (the hands brought to the hip), if it is wanted and its five clips are there. A form's
/// own by X, its other beams (SUPER KAMEHAMEHA of SUPER SAIYAN 2, INSTANT KAMEHAMEHA of SUPER SAIYAN) by the keys of
/// those; a form without that one keeps the SUPER's times and size with its own gestures.
fn kame_begin(kind: F, form: usize, now: u64) -> Option<(Kame, KameLook)> {
    if !larp_modmenu::features::kame_phases() || !matches!(kind, F::GokuKamehameha | F::GokuSuperKamehameha | F::GokuInstantKamehameha) {
        return None;
    }
    let form = beam_form(kind, form);
    let own = larp_modmenu::forms::form(form).filter(|f| f.style != "base");
    let strong = kind == F::GokuSuperKamehameha;
    let beam = own.as_ref().and_then(|f| match kind {
        F::GokuSuperKamehameha => f.superkame.as_ref().or(f.kame.as_ref()),
        F::GokuInstantKamehameha => f.instant.as_ref(),
        _ => f.kame.as_ref(),
    });
    if beam.is_none() && kind == F::GokuInstantKamehameha {
        return None;
    }
    let look = beam.map_or_else(|| KameLook { strong, ..Default::default() }, |b| KameLook { clips: b.clips.clone(), speed: b.speed, push: b.push, strong, warp: b.warp });
    let mut length = [0; CLIPS.len()];
    for (l, name) in length.iter_mut().zip(&look.clips) {
        *l = larp_modmenu::clips::clip(name)?.length();
    }
    // The moment the hands arrive: the thrust's own mark.
    let fire = larp_modmenu::clips::clip(&look.clips[2])?.mark("fire");
    let timing = match (beam, own.as_ref().and_then(|f| f.superkame.as_ref())) {
        // A SUPER this form has not: its gestures, the long charge and the long beam of before.
        (Some(_), None) if strong => Timing { fire: fire.unwrap_or(200), ..Timing::new(length[0], length[2], length[4], true) },
        (Some(b), _) => Timing::of(length[0], length[2], length[4], fire.unwrap_or(200), b.held, b.charge_ms, b.beam_ms),
        (None, _) => Timing::new(length[0], length[2], length[4], strong),
    };
    let timing = if larp_modmenu::features::strict() { timing.strict() } else { timing };
    KAME_CANCEL.store(false, Ordering::Relaxed);
    let (kame, first) = Kame::new(timing, now);
    if let Act::Play { phase, began, fade } = first {
        kame_play(&look, phase, began, fade, now);
    }
    Some((kame, look))
}

/// The layered effect of a beam: the form's own of its place of the panel (the ultimate's, unless its file says another); a
/// form that has not that beam takes its first one's (the SUPER of one that has none of its own, larger: ours).
fn beam_card(kind: F, form: usize) -> Option<(String, f32)> {
    let form = beam_form(kind, form);
    let own = cards::own(form)?;
    let first = format!("{own}_tech1");
    Some(match its_beam(kind, form) {
        Some(b) => (Some(format!("{own}_{}", b.fx.as_deref().unwrap_or("tech3"))).filter(|n| cards::there(n)).unwrap_or(first), 1.0),
        None => (first, if kind == F::GokuSuperKamehameha && form == 0 { 1.4 } else { 1.0 }),
    })
}

/// The beam of the form's own that one is, when it is not its first.
fn its_beam(kind: F, form: usize) -> Option<forms::Beam> {
    let its = forms::form(beam_form(kind, form))?;
    match kind {
        F::GokuSuperKamehameha => its.superkame.clone(),
        F::GokuInstantKamehameha => its.instant.clone(),
        _ => None,
    }
}

fn kame_play(look: &KameLook, phase: Phase, began: u64, fade: u64, now: u64) {
    let i = match phase {
        Phase::Stance => 0,
        Phase::Charge => 1,
        Phase::Thrust => 2,
        Phase::Beam => 3,
        Phase::Recover => 4,
        Phase::Over => return,
    };
    let how = larp_modmenu::clips::Phase { speed: 1.0, looped: matches!(phase, Phase::Charge | Phase::Beam), fade, out: 240, planted: true };
    larp_modmenu::clips::play_phase(&look.clips[i], began, now, how);
}

/// INSTANT KAMEHAMEHA: the hands drawn back, he is before the one ahead, facing it.
fn kame_warp(t: &mut Goku, c0: u64, c1: u64, now: u64) {
    let ahead = add3(t.from, t.front, 8.0);
    let Some((h, p, _)) = gojo_targets(c0, c1, ahead, 30.0, 8).into_iter().find(|x| !x.2) else { return };
    let way = norm3([p[0] - t.from[0], p[1] - t.from[1], 0.0]);
    let to = add3(p, way, -3.5);
    if !way.iter().all(|c| c.is_finite()) || gojo_probe(c0, c1, p, to).is_some() {
        return;
    }
    let to = [to[0], to[1], ground_below(to[0], to[1], to[2] + 1.0).filter(|g| (to[2] - g).abs() < 3.0 && !larp_modmenu::features::goku_flying()).map_or(to[2], |g| g + ground::stand())];
    fx::play("goku_tele", fx_at(t.from, 0.45, 0.1), now);
    sound_or("vanish", larp_modmenu::features::goku_form(), || goku_sfx("dz_teleport"));
    ground::place(c0, c1, to);
    if larp_modmenu::features::goku_flying() {
        FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).at = to;
    }
    (t.from, t.front, t.view) = (to, way, norm3(sub3(p, to)));
    t.aim = Some((h, p));
    fx::play("goku_tele", fx_at(to, 0.45, 0.1), now);
    tracing::info!(?to, "mod menu: GOKU, before the one ahead");
}

/// The middle of the two palms as drawn at `now`, in the world: the body set at `at` (the title's centre: the phases'
/// clips are planted there) facing `front`.
fn palms_world(at: [f32; 3], front: [f32; 3], now: u64) -> Option<[f32; 3]> {
    let d = larp_modmenu::clips::drawn(now)?;
    let (r, _) = larp_modmenu::clips::palm(&d.pose, true)?;
    let (l, _) = larp_modmenu::clips::palm(&d.pose, false)?;
    let m = [(r[0] + l[0]) * 0.5 - d.pose[0][0], (r[1] + l[1]) * 0.5 - d.pose[0][1], (r[2] + l[2]) * 0.5];
    let side = [front[1], -front[0], 0.0];
    Some(add3(add3([at[0], at[1], at[2] + m[2]], side, m[0]), front, m[1]))
}

/// One pass of the KAMEHAMEHA in phases; whether it is over.
fn kame_step(t: &mut Goku, mut kame: Kame, form: usize, c0: u64, c1: u64, now: u64, dt: f32) -> bool {
    let looks = form_fx(form);
    let strong = t.look.strong;
    let is = |n: usize| native(n, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0);
    let clashes = clash::on();
    if clashes {
        kame.waits((dt * 1000.0) as u64);
    }
    let lost = clash::lost();
    let input = Input { held: larp_modmenu::features::charge_held(), cancel: KAME_CANCEL.swap(false, Ordering::Relaxed) && !clashes, broken: lost || is(N_DEAD) || is(N_IS_RAGDOLL) };
    if input.broken && clashes {
        rival::clash_over(false);
        clash::gives_up();
    }
    let card = beam_card(t.kind, form);
    let mut over = false;
    // The ultimate's is as wide as its form makes it (the player, 13/12/2026: forms.toml).
    let (wide, great) = its_beam(t.kind, form).map_or((1.0, 0.0), |b| (b.wide, b.blast));
    let radius = |power: f32| if strong { 2.2 } else { 1.3 } * (0.65 + 0.5 * power) * wide;
    for act in kame.step(now, input) {
        match act {
            Act::Play { phase, began, fade } => {
                kame_play(&t.look, phase, began, fade, now);
                if phase == Phase::Thrust {
                    if t.look.warp {
                        kame_warp(t, c0, c1, now);
                    }
                    // The cry as the hands go, then the beam's own (their frames: docs/custom/BT3_SONS.md).
                    let [_, cry, beam] = kame_roles(t.kind);
                    let its = beam_form(t.kind, form);
                    t.later.extend([due(cry, its, began, 0), due(beam, its, began, 200)]);
                    // The way he throws it, known before the hands arrive: the trunk and arms lean to it on the way.
                    t.view = view_now(t.view);
                }
                tracing::info!(?phase, power = kame.power(now), "mod menu: GOKU, KAMEHAMEHA");
            }
            Act::Fire { power, .. } => {
                let from = palms_world(t.from, t.front, now).unwrap_or_else(|| add3([t.from[0], t.from[1], t.from[2] + 0.25], t.front, 0.8));
                t.view = match t.aim {
                    Some((_, p)) if t.look.warp => norm3(sub3(p, from)),
                    _ => aim_way(c0, c1, from, view_now(t.view)),
                };
                t.beam = Some(Beam { from, way: t.view, reach: 1.0, radius: radius(power), blocked: false });
                t.tick = now;
                pays(remote::Cost { powered: false, ..cost_of(t.kind, form, form) }, false);
                if card.is_some() {
                    cards::signal(cards::BEAM, Event::Fire);
                } else {
                    fx::release(FX_CHARGE);
                    fx::play(looks.burst, Place::facing(from, t.view).scaled(0.3 + 0.2 * power).slowed(0.05), now);
                    sukuna_veil(&mut t.bits, [0.7, 0.9, 1.0], 0.2 + 0.15 * power, false, now);
                }
                let hands = sub3(from, t.from);
                tracing::info!(power, ?hands, way = ?t.view, front = ?t.front, "mod menu: GOKU, KAMEHAMEHA fired (hands: from his centre, as drawn)");
            }
            Act::BeamEnds { .. } => {
                if let Some(b) = t.beam.take() {
                    let end = add3(b.from, b.way, b.reach);
                    if great::goes_off(end, great, form, (c0, c1), now) {
                        // His ultimate: wherever it ends, the sky too.
                        rival::blast(end, great, 0.5 * beam_worth(t.kind, kame.power(now)), React::Launch, t.look.push);
                    } else if b.blocked {
                        gojo_boom_shaking(end, true, 0.6);
                        gojo_scorch(end, b.radius * 3.0);
                    }
                    if card.is_some() {
                        cards::signal(cards::BEAM, Event::Stop);
                        if b.blocked {
                            cards::burst(if strong { "blast4" } else { "blast3" }, Event::Start, end, b.way, 1.0, 0.6);
                        }
                    } else {
                        let dome = if strong { looks.final_end } else { looks.kame_end };
                        fx::play(dome, fx_at(end, b.radius * 0.22, 0.05), now);
                        fx::play("KIKEYEXPLOSE1", fx_at(end, b.radius * 1.6, 0.4), now);
                    }
                    sound_or("explosion", form, || goku_sfx("dz_big_bang1"));
                }
                fx::release(FX_BEAM_HEAD);
                fx::release(FX_BEAM_END);
            }
            Act::Over { .. } => over = true,
        }
    }
    let phase = kame.phase();
    if over {
        for f in [FX_CHARGE, FX_BEAM_HEAD, FX_BEAM_END] {
            fx::release(f);
        }
        cards::release(cards::BEAM);
        t.beam = None;
        return true;
    }
    // He turns with the view while he charges; once thrown the beam is slower to follow it (the anime's push).
    if matches!(phase, Phase::Stance | Phase::Charge) {
        let v = view_now(t.view);
        if v[0].abs() + v[1].abs() > 0.05 {
            t.front = norm3([v[0], v[1], 0.0]);
        }
    } else if let Some(b) = t.beam.as_ref().filter(|_| clashes) {
        // Held on the other's.
        t.front = norm3([b.way[0], b.way[1], 0.0]);
    } else if let Some(b) = t.beam.as_mut() {
        let wanted = if t.look.warp && t.aim.is_some() { b.way } else { aim_way(c0, c1, b.from, view_now(b.way)) };
        b.way = norm3(add3(b.way, sub3(wanted, b.way), (dt * 2.5).min(1.0)));
        if len3([b.way[0], b.way[1], 0.0]) > 0.1 {
            t.front = norm3([b.way[0], b.way[1], 0.0]);
        }
    }
    SUKUNA_FRONT.store(heading_of(t.front).to_bits(), Ordering::Relaxed);
    if matches!(phase, Phase::Stance | Phase::Charge) {
        native(N_SET_HEADING, &[c0, c1, heading_of(t.front).to_bits() as u64]);
    }
    let pitch = match phase {
        Phase::Thrust | Phase::Beam => t.beam.map_or(t.view, |b| b.way)[2].clamp(-1.0, 1.0).asin(),
        _ => 0.0,
    };
    t.lean += (pitch - t.lean) * (dt * 12.0).min(1.0);
    larp_modmenu::clips::set_lean(t.lean);
    let hands = palms_world(t.from, t.front, now);
    let power = kame.power(now);
    if t.beam.is_none() && matches!(phase, Phase::Charge | Phase::Thrust) {
        // The ball between the palms as they are drawn, carried by them until the beam leaves.
        if let Some(h) = hands {
            let g = (power * 1.1 - 0.1).clamp(0.0, 1.0);
            if let Some((name, scale)) = &card {
                cards::hold(cards::BEAM, name, cards::Hold::Hands, h, None, t.front, scale * (0.8 + 0.35 * g), now);
            } else {
                fx::hold(FX_CHARGE, looks.ball, Place::facing(h, t.front).scaled(0.1 + if strong { 0.8 } else { 0.55 } * g).slowed(0.02).carried(), now);
            }
            gojo_light(h, beam_light(form), 2.0 + 6.0 * g, 3.0 + 6.0 * g);
        }
        if strong && now / 500 != now.saturating_sub(34) / 500 {
            let ground = [t.from[0], t.from[1], t.from[2] - 0.95];
            fx::play("goku_stone", fx_at(ground, 0.4, 0.2), now);
            fx::play("S_GR1", fx_at(ground, 0.3, 0.1), now);
        }
    } else if t.beam.is_none() {
        fx::release(FX_CHARGE);
    }
    if let Some(b) = t.beam.as_mut() {
        if let Some(h) = hands {
            b.from = add3(h, b.way, 0.12);
        }
        if !beams_clash(t, &kame, dt, now) {
            beam_step(t, c0, c1, now, dt, kame_colour(form));
        }
        if let Some(b) = t.beam {
            if let Some((name, scale)) = &card {
                cards::hold(cards::BEAM, name, cards::Hold::Hands, b.from, Some(add3(b.from, b.way, b.reach)), b.way, scale * wide * (0.8 + 0.35 * power), now);
                if b.blocked {
                    cards::signal(cards::BEAM, Event::Touch);
                }
            } else {
                fx::hold(FX_BEAM_HEAD, looks.kame_head, Place::facing(b.from, b.way).scaled(b.radius * 0.16).slowed(0.04).strong(0.45), now);
                if b.blocked {
                    fx::hold(FX_BEAM_END, looks.kame_end, fx_at(add3(b.from, b.way, b.reach), b.radius * 0.1, 0.05).strong(0.6), now);
                }
            }
        }
    }
    t.kame = Some(kame);
    false
}

/// LOCAL (12/12): the spinning kick alone, from its clip; its length and hit windows are the clip's own.
const KICK: &str = "gk_bt_kick";

fn kick_step(t: &mut Goku, form: usize, c0: u64, c1: u64, now: u64, was: u64) -> bool {
    let Some(clip) = larp_modmenu::clips::clip(KICK) else { return true };
    let age = now.saturating_sub(t.began);
    let windows = clip.hit_windows();
    // Any moment of a window since the last pass (a slow pass steps over a window of 70 ms).
    let before = was.saturating_sub(t.began) as f32;
    if windows.iter().any(|w| age as f32 >= w.0 && before <= w.1) {
        let looks = form_fx(form);
        let ahead = add3(t.from, t.front, 1.0);
        for (h, p, vehicle) in gojo_targets(c0, c1, ahead, 1.7, 6) {
            if t.hit.contains(&h) {
                continue;
            }
            t.hit.push(h);
            if cards::own(form).is_some() || cards::has(form, "hit1") {
                cards::struck(form, remote::React::Launch, 1.0, true, [p[0], p[1], p[2] + 0.3], t.front);
            } else {
                fx::play(looks.punch_end, Place::facing([p[0], p[1], p[2] + 0.3], t.front).scaled(0.5).slowed(0.1), now);
            }
            sound_or("hit_heavy", form, || goku_sfx("hPunch_1"));
            if vehicle {
                gojo_throw(h.0, h.1, add3([0.0, 0.0, 3.0], t.front, 12.0));
            } else {
                gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 5.0], t.front, 16.0)));
            }
        }
    }
    age >= clip.length()
}

/// The colour of his ki in his form (linear RGB): gold, red for the god forms, cyan in Blue, silver in Ultra Instinct, violet
/// in Ultra Ego; a pale yellow in his base form.
fn ki_colour(form: usize) -> [f32; 3] {
    match fighters::form(form).light {
        Light::Base => [1.0, 0.88, 0.45],
        Light::Gold => [1.0, 0.85, 0.3],
        Light::Tenfold | Light::God => [1.0, 0.35, 0.3],
        Light::Blue => [0.3, 0.75, 1.0],
        Light::Sign | Light::Instinct => [0.75, 0.85, 1.0],
        Light::Violet => [0.75, 0.35, 1.0],
    }
}

/// His beams' colour: GOKU's blue and white, as in the anime, pink in Super Saiyan 4 (BT3's x10: docs/custom/BT3_EFFETS.md),
/// red in God; VEGETA's as his own effects have them.
fn kame_colour(form: usize) -> [f32; 3] {
    fighters::form(form).beam
}

/// What his beam lights round it: blue-white for GOKU, each form's own for another.
fn beam_light(form: usize) -> (u8, u8, u8) {
    if fighters::of(form).first == 0 {
        return (120, 200, 255);
    }
    let [r, g, b] = kame_colour(form).map(|c| (c * 255.0) as u8);
    (r, g, b)
}

/// A glowing ball for the scene (GOJO's BLUE look: a white heart in a ball of `colour` with a flaming edge).
fn glow(at: [f32; 3], radius: f32, colour: [f32; 3], strength: f32, secs: f32) -> [f32; ORB_FLOATS] {
    [at[0], at[1], at[2], radius, colour[0], colour[1], colour[2], strength, ORB_BLUE, secs, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]
}

/// The heading (degrees) a level way faces, the title's sense (0: +y, growing to the left).
fn heading_of(way: [f32; 3]) -> f32 {
    (-way[0]).atan2(way[1]).to_degrees()
}

use larp_modmenu::fx::{self, Place};

/// The DBALL Z mod's effects for a form: its aura, the flames round it, its ki ball, the ki's burst, its blow, its
/// blow's end, its flight's trail (after the mod's scripts: S and S3 share the gold ones, S4 and God the red ones).
struct FormFx {
    aura: &'static str,
    flames: &'static str,
    ball: &'static str,
    burst: &'static str,
    punch: &'static str,
    punch_end: &'static str,
    #[cfg_attr(not(test), allow(dead_code))]
    fly: &'static str,
    /// The KAMEHAMEHA's beam (its head and its end), and the SUPER's end.
    kame_head: &'static str,
    kame_end: &'static str,
    final_end: &'static str,
}

/// What his ki lights round him: blue-white, gold, then the colour of each modern form.
fn lit_by(form: usize) -> (u8, u8, u8) {
    match fighters::form(form).light {
        Light::Base => (150, 210, 255),
        Light::Gold | Light::Tenfold => (255, 235, 170),
        Light::God => (255, 130, 90),
        Light::Blue => (110, 190, 255),
        Light::Sign => (170, 190, 255),
        Light::Instinct => (220, 230, 255),
        Light::Violet => (190, 110, 255),
    }
}

fn form_fx(form: usize) -> FormFx {
    let blue = FormFx {
        aura: "goku_bF",
        flames: "uiauras_blue",
        ball: "ki_blast1",
        burst: "ki_blast",
        punch: "punch_b",
        punch_end: "punchendB",
        fly: "fly_b",
        kame_head: "kamehameha1",
        kame_end: "kamehameha",
        final_end: "final_kamehameha",
    };
    let light = fighters::form(form).light;
    match light {
        Light::Base => FormFx { aura: "", flames: "", punch: "punch", punch_end: "punchend", fly: "fly_s", ..blue },
        Light::Gold => FormFx { aura: "goku_sF", flames: "uiauras_yellow", ball: "ki_blastyellow", burst: "ki_blastyellow1", punch: "punch_s", punch_end: "punchendS", fly: "fly_s", ..blue },
        Light::Tenfold | Light::God => FormFx {
            aura: if light == Light::Tenfold { "goku_S4F" } else { "goku_gF" },
            flames: if light == Light::Tenfold { "uiauras_s4" } else { "uiauras_red" },
            ball: "ki_blastred",
            burst: "ki_blastred1",
            punch: "punch_g",
            punch_end: "punchendG",
            fly: "fly_g",
            kame_head: "kamehamehared1",
            kame_end: "kamehamehared",
            final_end: "final_kamehamehared",
        },
        Light::Blue => blue,
        // That mod has no violet: ULTRA INSTINCT SIGN's is the nearest, tinted where it can be.
        Light::Sign | Light::Violet => FormFx { aura: "goku_uF", flames: "uiauras_U", punch: "punch_u", punch_end: "punchendU", fly: "fly_u", ..blue },
        Light::Instinct => FormFx { aura: "goku_uiF", flames: "uiauras_ultra", punch: "punch_ui", punch_end: "punchendUI", fly: "fly_ui", ..blue },
    }
}

/// The keys the held effects play under (one each: asked for again every pass, they follow).
const FX_AURA: u64 = 1;
const FX_FLAMES: u64 = 2;
const FX_CHARGE: u64 = 3;
const FX_BEAM_HEAD: u64 = 4;
const FX_BEAM_END: u64 = 5;
const FX_FLY: u64 = 6;
const FX_SPEED: u64 = 7;
const FX_GATHER: u64 = 8;
/// The balls' (each its own, from this on).
const FX_BALLS: u64 = 1 << 20;

/// An effect of the mod's, its particles slowed to stay round the body (the mod launches its flames at 100 m/s for a
/// twentieth of a second; at the pass's pace here they would leave the body).
fn fx_at(at: [f32; 3], scale: f32, slow: f32) -> Place {
    Place::at(at).scaled(scale).slowed(slow)
}

/// The DBALL Z clips made for the air (the body lying on it), stood up on the ground ([`larp_modmenu::clips::stand`]).
const AIR_CLIPS: [&str; 6] = ["gk_dz_ki_blast", "gk_dz_kamehameha", "gk_dz_kamehameha1", "gk_dz_kamehameha2", "gk_dz_kamehameha3", "gk_dz_goku_punch"];

/// The KAMEHAMEHA's stages (0 the stance and the cupped hands at his side, over `charge` ms; 1 the thrust of the HA; 2
/// the way back). On the ground the classic one (`gk_dbz_kamehameha`, its 6.7 s in three parts: legs apart, the hands
/// drawn back, then thrust forward; the player, 12/12: the DBALL Z one, made for the air, was "pas sa posture"); in
/// the air the DBALL Z mod's.
fn kame_stage(stage: u8, charge: u64, now: u64) -> bool {
    if stage == 0 {
        let found = kame_stage_play(0, charge, now);
        larp_modmenu::clips::set_edit(kame_spread);
        return found;
    }
    kame_stage_play(stage, charge, now)
}

fn kame_stage_play(stage: u8, charge: u64, now: u64) -> bool {
    if larp_modmenu::features::goku_flying() {
        return match stage {
            0 => goku_clip("gk_dz_kamehameha", now, (4_000.0 / charge.max(300) as f32).clamp(0.3, 4.0), true),
            1 => goku_clip("gk_dz_kamehameha3", now, 1.0, true),
            _ => {
                larp_modmenu::clips::stop(now);
                true
            }
        };
    }
    match stage {
        0 => larp_modmenu::clips::play_span("gk_dbz_kamehameha", now, (2_330.0 / charge.max(300) as f32).clamp(0.3, 4.0), 0.0, 2_330.0, true),
        1 => larp_modmenu::clips::play_span("gk_dbz_kamehameha", now, 2.2, 2_330.0, 3_300.0, true),
        _ => larp_modmenu::clips::play_span("gk_dbz_kamehameha", now, 1.6, 5_130.0, 6_700.0, false),
    }
}

/// How far the KAMEHAMEHA's ball has grown (0 to 1) at `k` into the charge: nothing while he brings his hands back
/// (the gesture first, the player, 12/12), then from 40 %.
fn kame_growth(k: f32) -> f32 {
    ((k - 0.4) / 0.6).clamp(0.0, 1.0)
}

/// The KAMEHAMEHA's charge: the cupped hands drawn apart as the ball between them grows.
fn kame_spread(pose: &mut larp_modmenu::clips::Skeleton, k: f32) {
    let g = kame_growth(k);
    if g <= 0.0 {
        return;
    }
    let (r, l) = (pose[6], pose[9]);
    let mid = [(r[0] + l[0]) * 0.5, (r[1] + l[1]) * 0.5, (r[2] + l[2]) * 0.5];
    let d = sub3(r, l);
    let n = len3(d);
    if n < 1e-4 {
        return;
    }
    let half = (0.06 + 0.16 * g).max(n * 0.5 * (1.0 - g));
    let u = [d[0] / n, d[1] / n, d[2] / n];
    larp_modmenu::clips::reach(pose, true, add3(mid, u, half));
    larp_modmenu::clips::reach(pose, false, add3(mid, u, -half));
}

/// Both hands to `target` (each its own side of it, `apart` from the middle), from where the clip has them, by `t`.
fn both_hands(pose: &mut larp_modmenu::clips::Skeleton, up: f32, ahead: f32, apart: f32, t: f32) {
    let t = t.clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    for right in [true, false] {
        let (s, h) = if right { (4, 6) } else { (7, 9) };
        let side = if right { 1.0 } else { -1.0 };
        let sh = pose[s];
        let goal = [sh[0] - side * 0.05 + side * apart, sh[1] + ahead, sh[2] + up];
        let from = pose[h];
        larp_modmenu::clips::reach(pose, right, add3(from, sub3(goal, from), t));
    }
}

/// SPIRIT BOMB: both arms raised to the sky (the player, 12/12: "il utilise ses deux bras"), the legs still.
fn spirit_raise(pose: &mut larp_modmenu::clips::Skeleton, k: f32) {
    larp_modmenu::clips::still_legs(pose);
    both_hands(pose, 0.55, 0.08, 0.12, k * 6.0);
}

/// SPIRIT BOMB's throw: both arms from over the head thrown forward.
fn spirit_throw(pose: &mut larp_modmenu::clips::Skeleton, k: f32) {
    larp_modmenu::clips::still_legs(pose);
    if k < 0.15 {
        both_hands(pose, 0.55, 0.08, 0.12, 1.0);
    } else {
        both_hands(pose, 0.55 + (0.05 - 0.55) * ((k - 0.15) * 3.0).min(1.0), 0.08 + 0.5 * ((k - 0.15) * 3.0).min(1.0), 0.12, 1.0);
    }
}

/// Where joint `j` of the drawn pose is in the world, about `at` (the body), facing `front`.
fn joint_world(at: [f32; 3], front: [f32; 3], j: usize, now: u64) -> Option<[f32; 3]> {
    let (v, w) = larp_modmenu::clips::joint(now, j)?;
    if w < 0.5 {
        return None;
    }
    let right = [front[1], -front[0], 0.0];
    Some(add3(add3([at[0], at[1], at[2] + v[2]], right, v[0]), front, v[1]))
}

/// KI BARRAGE's balls and the time between them.
const BARRAGE_BALLS: u64 = 10;
const BARRAGE_EVERY: u64 = 200;

/// INSTANT TRANSMISSION's sign: the index and middle fingers of the right hand to the brow, raised over the first
/// third of the clip (the player, 12/12: "c'est pas ça la posture"). On a standing clip (z up, y ahead).
fn two_fingers(pose: &mut larp_modmenu::clips::Skeleton, k: f32) {
    let head = pose[3];
    let k = (k * 3.0).min(1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let hand = pose[6];
    let brow = [head[0] + 0.04, head[1] + 0.15, head[2] + 0.02];
    let target = [hand[0] + (brow[0] - hand[0]) * k, hand[1] + (brow[1] - hand[1]) * k, hand[2] + (brow[2] - hand[2]) * k];
    larp_modmenu::clips::reach(pose, true, target);
}

/// A clip of GOKU's: those made for the air stood up when he is on the ground.
fn goku_clip(name: &str, now: u64, speed: f32, hold: bool) -> bool {
    if !larp_modmenu::features::goku_flying() && AIR_CLIPS.contains(&name) {
        larp_modmenu::clips::play_upright(name, now, speed, hold)
    } else {
        larp_modmenu::clips::play(name, now, speed, hold)
    }
}

/// Whether a technique of GOKU's runs, or his flight, or his aura shows.
pub(super) fn goku_active() -> bool {
    GOKU.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        || FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).on
        || WAS_ON.load(Ordering::Relaxed)
        || larp_modmenu::features::goku_skin()
        || lock::owed()
}

/// The title's own melee turned into GOKU's COMBO (as SUKUNA's): with SKIN GOKU on and no technique running, a blow of
/// the player's that lands on someone within 2.6 m starts it. The action's bit, or 0.
pub(super) fn goku_melee(c0: u64, c1: u64) -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = waypoint_clock();
    if !larp_modmenu::features::goku_skin() || now.saturating_sub(LAST.load(Ordering::Relaxed)) < 900 {
        return 0;
    }
    if GOKU.lock().unwrap_or_else(|e| e.into_inner()).is_some() || !native(N_IN_MELEE, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0) {
        return 0;
    }
    let Some(p) = position_of(c0, c1) else { return 0 };
    let struck = gojo_targets(c0, c1, p, 2.6, 6).into_iter().any(|x| {
        !x.2 && native(N_DAMAGED_BY, &[x.0.0, x.0.1, c0, c1, 1, 1]).is_some_and(|r| r[0] & 0xFF != 0) && native(N_DEAD, &[x.0.0, x.0.1]).is_some_and(|r| r[0] & 0xFF == 0)
    });
    if !struck {
        return 0;
    }
    LAST.store(now, Ordering::Relaxed);
    1u64 << F::GokuCombo as u32
}

/// Whether the techniques' layer of the pad may have the triggers: on foot or flying, no weapon in his hands.
pub(super) fn layer_ready(c0: u64, c1: u64, now: u64) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if now >= NEXT.load(Ordering::Relaxed) || now + 1_000 < NEXT.load(Ordering::Relaxed) {
        NEXT.store(now + 100, Ordering::Relaxed);
        let armed = native(N_ARMED, &[c0, c1, 7]).is_some_and(|r| r[0] & 0xFF != 0);
        larp_modmenu::controls::ready_in(!armed && gojo_mover(c0, c1) == (c0, c1));
    }
}

/// FLIGHT asked: off the ground, or down to it; asked again on the way down, he stays up there.
fn flight_asked(c0: u64, c1: u64, now: u64) {
    if !larp_modmenu::forms::can(larp_modmenu::features::goku_form()).flight && flight_at().is_none() {
        tracing::info!("mod menu: FLIGHT asked by one who does not fly");
        return;
    }
    larp_modmenu::controls::stop_fast("the flight asked");
    let on = {
        let mut f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        let floor = ground_below(f.at[0], f.at[1], f.at[2] + 1.0);
        if f.on && f.down {
            f.down = false;
            return;
        }
        // Over nothing known (the sea), the title makes him fall as it does.
        if f.on && floor.is_some_and(|g| f.at[2] - g > ground::stand() + 1.2) {
            (f.down, f.rise, f.low) = (true, 0.0, 0);
            tracing::info!(at = ?f.at, ?floor, "mod menu: GOKU, comes down to land");
            return;
        }
        f.on
    };
    flight_switch(!on, c0, c1, now);
}

/// His way from `from` to `to` in the air: along a wall, a roof or a ceiling that stands there, never through it.
fn glide(c: (u64, u64), from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    glide_by(from, to, |a, b| gojo_probe(c.0, c.1, a, b))
}

/// How he goes through the air at a pass: ahead, to his right and up as asked (1: the stick's whole way, more with Shift),
/// how fast he turns to his left, whether he faces the one he is locked on to, goes up from the ground, comes down to land,
/// has no strength left.
#[derive(Clone, Copy, Default)]
struct Going {
    ahead: f32,
    side: f32,
    up: f32,
    turning: f32,
    faces: bool,
    rises: bool,
    lands: bool,
    tired: bool,
}

/// The first game's poses of the flight, by [`Flight::clip`] less one; what each is in the mods' clips when his own are not
/// there.
const AIR: [(&str, &str); 21] = [
    ("hover", "gk_dz_goku_flg"),
    ("hover_tired", "gk_dz_goku_flg"),
    ("ascend_start", "gk_dz_goku_jump"),
    ("ascend_loop", "gk_dz_goku_flg"),
    ("ascend_fast_loop", "gk_dz_goku_flg"),
    ("descend_loop", "gk_dz_goku_flg"),
    ("descend_fast_loop", "gk_dz_goku_flg"),
    ("fly_start", "gk_dz_goku_flf"),
    ("fly_loop", "gk_dz_goku_flf"),
    ("fly_loop_left", "gk_dz_goku_flf"),
    ("fly_loop_right", "gk_dz_goku_flf"),
    ("dash_loop", "gk_dz_goku_flf"),
    ("dash_loop_left", "gk_dz_goku_flf"),
    ("dash_loop_right", "gk_dz_goku_flf"),
    ("glide_ahead", "gk_dz_goku_flf"),
    ("glide_back", "gk_dz_goku_flb"),
    ("glide_left", "gk_dz_goku_fll"),
    ("glide_right", "gk_dz_goku_flr"),
    ("descend_end", "gk_dz_goku_flg"),
    ("descend_start", "gk_dz_goku_flg"),
    ("ascend_end", "gk_dz_goku_flg"),
];

/// The pose he takes, from the one he has (`was`, shown for `ms`): a name of [`AIR`].
fn air_pose(was: &str, ms: u64, g: Going) -> &'static str {
    let level = g.ahead.abs().max(g.side.abs());
    if g.rises || g.up > 0.3 && g.up > level {
        return match was {
            "ascend_start" if ms < 230 => "ascend_start",
            "ascend_start" | "ascend_loop" | "ascend_fast_loop" => if g.up > 1.3 { "ascend_fast_loop" } else { "ascend_loop" },
            _ if g.rises || g.up > 1.3 => "ascend_start",
            _ => "ascend_loop",
        };
    }
    if g.lands || g.up < -0.3 && -g.up > level {
        // Head down into the dive first.
        return match was {
            _ if g.up >= -1.3 => "descend_loop",
            "descend_fast_loop" => "descend_fast_loop",
            "descend_start" if ms >= 200 => "descend_fast_loop",
            _ => "descend_start",
        };
    }
    if g.ahead > 0.3 {
        if g.faces && g.ahead <= 1.3 {
            return "glide_ahead";
        }
        // Into a turn past one speed, out of it under a smaller one.
        let turns = |least: f32| if g.turning > least { 1 } else if g.turning < -least { 2 } else { 0 };
        let bent = was.ends_with("_left") && turns(18.0) == 1 || was.ends_with("_right") && turns(18.0) == 2;
        let turn = if bent { turns(18.0) } else { turns(45.0) };
        if g.ahead > 1.3 {
            return ["dash_loop", "dash_loop_left", "dash_loop_right"][turn];
        }
        let flies = was.starts_with("fly_") || was.starts_with("dash_");
        return if !flies || was == "fly_start" && ms < 230 { "fly_start" } else { ["fly_loop", "fly_loop_left", "fly_loop_right"][turn] };
    }
    if g.ahead < -0.3 {
        return "glide_back";
    }
    if g.side.abs() > 0.3 {
        return if g.side > 0.0 { "glide_right" } else { "glide_left" };
    }
    if was == "descend_fast_loop" || was == "descend_end" && ms < 110 {
        return "descend_end";
    }
    if was == "ascend_fast_loop" || was == "ascend_end" && ms < 110 {
        return "ascend_end";
    }
    if g.tired { "hover_tired" } else { "hover" }
}

/// His own clip of that name: his form's, else the mods'.
fn air_clip(role: &str) -> String {
    let own = larp_modmenu::forms::form(larp_modmenu::features::goku_form()).map(|f| format!("gk_{}_{role}", f.style));
    own.filter(|n| larp_modmenu::clips::clip(n).is_some()).unwrap_or_else(|| AIR.iter().find(|a| a.0 == role).map_or("gk_dz_goku_flg", |a| a.1).to_owned())
}

/// How close to what stands in his way his middle comes.
const BODY: f32 = 0.55;

fn glide_by(from: [f32; 3], to: [f32; 3], probe: impl Fn([f32; 3], [f32; 3]) -> Option<([f32; 3], [f32; 3])>) -> [f32; 3] {
    let step = sub3(to, from);
    let far = len3(step);
    if far < 1e-4 {
        return to;
    }
    let meets = |step: [f32; 3]| {
        let far = len3(step);
        let way = norm3(step);
        probe(from, add3(from, way, far + BODY)).filter(|(hit, _)| len3(sub3(*hit, from)) < far + BODY)
    };
    let Some((_, normal)) = meets(step) else { return to };
    let normal = norm3(normal);
    if !normal.iter().all(|c| c.is_finite()) {
        return from;
    }
    // What goes into it is left out; what goes along it, a hair off it, is kept if nothing stands there either.
    let into = step[0] * normal[0] + step[1] * normal[1] + step[2] * normal[2];
    let along = add3(add3(step, normal, -into.min(0.0)), normal, 0.004);
    if len3(along) < 0.1 * far || meets(along).is_some() { from } else { add3(from, along, 1.0) }
}

/// The flight switched on or off.
fn flight_switch(on: bool, c0: u64, c1: u64, now: u64) {
    let mut f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    if f.on == on {
        return;
    }
    let Some(p) = position_of(c0, c1) else { return };
    let form = larp_modmenu::features::goku_form();
    f.on = on;
    f.clip = 0;
    f.last = now;
    (f.rise, f.down, f.low, f.dash) = (0.0, false, 0, false);
    larp_modmenu::features::set_goku_flying(on);
    if on {
        native(N_CLEAR_TASKS_NOW, &[c0, c1]);
        lock::frozen((c0, c1), true);
        lock::through((c0, c1), true);
        // Up from where he stands, over the passes that follow.
        (f.at, f.rise) = (p, TAKE_OFF.0);
        ground::place(c0, c1, f.at);
        sound_or("flight_up", form, || {
            goku_sound("flight_start");
            goku_sfx("dz_swoop");
        });
        // Off the ground: the dust and the stones thrown up where he stood.
        let ground = [p[0], p[1], p[2] - 0.95];
        if !fighters::of(form).unmixed() {
            fx::play("goku_crush", fx_at(ground, 0.24, 0.25).strong(0.45), now);
            fx::play("S_GR1", fx_at(ground, 0.25, 0.1), now);
        }
        tracing::info!(at = ?f.at, "mod menu: GOKU, FLIGHT on");
    } else {
        lock::frozen((c0, c1), false);
        lock::through((c0, c1), false);
        // Set down on the ground under him (or where he is, over water or nothing).
        let floor = ground_below(p[0], p[1], p[2] + 1.0).filter(|g| p[2] - g < 60.0);
        if let Some(g) = floor {
            ground::place(c0, c1, [p[0], p[1], g + ground::stand() + 0.02]);
            ground::set_down(c0, c1, "landed");
            // The landing: the ground cracked, stones and dust (the mod's G_CRACK_FX, GOKU_STONE, GOKU_CRUSH).
            let ground = [p[0], p[1], g + 0.05];
            if !fighters::of(form).unmixed() {
                fx::play("g_crack_fx", Place { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], ..fx_at(ground, 0.5, 0.0) }, now);
                fx::play("goku_stone", fx_at(ground, 0.35, 0.3), now);
                fx::play("goku_crush", fx_at(ground, 0.24, 0.25).strong(0.45), now);
            }
            sound_or("landing", form, || goku_sfx("dz_groundsmash"));
        }
        let own = larp_modmenu::forms::form(form).map(|f| format!("gk_{}_land", f.style)).filter(|n| larp_modmenu::clips::clip(n).is_some());
        goku_clip(own.as_deref().unwrap_or("gk_dz_goku_land"), now, if own.is_some() { 1.0 } else { 1.2 }, false);
        fx::release(FX_FLY);
        fx::release(FX_SPEED);
        goku_loop_stop();
        if !larp_modmenu::sounds::wanted() {
            goku_sound("landing_end");
        }
        tracing::info!(?floor, "mod menu: GOKU, FLIGHT off");
    }
}

/// The flight begun where he is, with no take-off of its own: a technique left him up there, or a `dash` takes him off.
fn flight_here(at: [f32; 3], dash: bool, (c0, c1): (u64, u64), now: u64) {
    let mut f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    if !f.on {
        (f.on, f.clip, f.last, f.at) = (true, 0, now, at);
        (f.rise, f.down, f.low, f.dash) = (0.0, false, 0, dash);
        lock::frozen((c0, c1), true);
        lock::through((c0, c1), true);
        larp_modmenu::features::set_goku_flying(true);
        tracing::info!(?at, dash, "mod menu: GOKU, FLIGHT on where he is");
    }
}

/// Where the flight holds him.
fn flight_at() -> Option<[f32; 3]> {
    let f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    f.on.then_some(f.at)
}

/// His feet met the ground in a dash: on foot from here, the dash goes on along it.
fn flight_touches(c0: u64, c1: u64) {
    let mut f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    (f.on, f.dash, f.down, f.clip) = (false, false, false, 0);
    larp_modmenu::features::set_goku_flying(false);
    lock::through((c0, c1), false);
    ground::hold(c0, c1, "a fight");
    tracing::info!(at = ?f.at, "mod menu: GOKU, FLIGHT off: back on the ground in a dash");
}

/// For the panel: how he goes (nothing on foot).
fn flight_said(c: (u64, u64), dash: Option<&'static str>) -> String {
    let f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    if !f.on {
        return dash.unwrap_or_default().to_owned();
    }
    let high = ground::ground(c, f.at).map(|g| (f.at[2] - g - ground::stand()).max(0.0));
    let what = dash.unwrap_or(if f.down { "LANDING" } else { "FLYING" });
    high.map_or(what.to_owned(), |h| format!("{what}  {h:.0} M"))
}

/// One pass of the flight: the character held where the sticks and keys take it, along the camera (its pitch too),
/// up and down by the triggers or Space and Ctrl; facing the camera; hovering or flying shown by the clips.
fn flight_step(c0: u64, c1: u64, now: u64, technique: bool) {
    let fights = fight::busy();
    let mut f = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    if !f.on {
        return;
    }
    if fights {
        // The fight moves him, and says where he is; his own pose comes back after it.
        (f.last, f.clip, f.rise, f.low, f.tilt) = (now, 0, 0.0, 0, 0.0);
        return;
    }
    let dt = (now.saturating_sub(f.last).min(100)) as f32 / 1000.0;
    f.last = now;
    let (lx, ly, up) = larp_modmenu::features::noclip_sticks();
    let (kx, ky, kz) = larp_modmenu::features::move_keys();
    let (mx, my, mut mz) = ((lx + kx).clamp(-2.5, 2.5), (ly + ky).clamp(-2.5, 2.5), (up + kz).clamp(-2.5, 2.5));
    // One who does not fly was left up there by a scene or a dash: he comes down.
    if !larp_modmenu::forms::can(larp_modmenu::features::goku_form()).flight {
        (f.down, f.rise, mz) = (true, 0.0, mz.min(0.0));
    }
    // The camera shown (the player, 12/12: the game's own gameplay camera, read before, stayed where the flight began
    // while he turned his view; he kept flying the first way).
    let (dx, dy, dz) = shown_view().map_or_else(
        || {
            let h = f32::from_bits(SUKUNA_FRONT.load(Ordering::Relaxed)).to_radians();
            (-h.sin(), h.cos(), 0.0)
        },
        |v| v.1,
    );
    let yaw_deg = heading_of([dx, dy, 0.0]);
    let pitch = dz.clamp(-1.0, 1.0).asin();
    if !yaw_deg.is_finite() || !pitch.is_finite() {
        return;
    }
    // Locked on to someone he faces him, whichever way he goes.
    let foe = fight::locked().map(|(_, p)| sub3(p, f.at)).filter(|d| d[0].hypot(d[1]) > 1.5);
    let (faces, heading) = (foe.is_some(), foe.map_or(yaw_deg, |d| heading_of([d[0], d[1], 0.0])));
    native(N_SET_HEADING, &[c0, c1, heading.to_bits() as u64]);
    let before = f32::from_bits(SUKUNA_FRONT.load(Ordering::Relaxed));
    if dt > 0.0 && before.is_finite() {
        let turned = (heading - before + 540.0).rem_euclid(360.0) - 180.0;
        f.turning += ((turned / dt).clamp(-360.0, 360.0) - f.turning) * (dt * 7.0).min(1.0);
    }
    let yaw = yaw_deg.to_radians();
    let (fx, fy) = (-yaw.sin(), yaw.cos());
    let (rx, ry) = (yaw.cos(), yaw.sin());
    let moving = mx.abs() > 0.15 || my.abs() > 0.15 || mz.abs() > 0.1;
    if mz > 0.1 {
        f.down = false;
    }
    let mut lands = false;
    if moving || f.rise > 0.0 || f.down {
        let step = FLIGHT_SPEED * dt;
        let ahead = my * pitch.cos();
        let mut up = (my * pitch.sin() + mz) * step;
        if f.rise > 0.0 {
            // Off the ground fast, then slower as he gets there.
            let by = (TAKE_OFF.1 * (0.25 + 0.75 * f.rise / TAKE_OFF.0) * dt).min(f.rise);
            (up, f.rise) = (up + by, f.rise - by);
            if f.rise < 0.02 {
                f.rise = 0.0;
            }
        }
        let under = |p: [f32; 3]| ground_below(p[0], p[1], p[2] + 1.0);
        if f.down {
            let high = under(f.at).map_or(0.0, |g| f.at[2] - g - ground::stand());
            up = -(2.5 + 3.0 * high.max(0.0)).min(LANDS) * dt;
        }
        let next = [f.at[0] + (fx * ahead + rx * mx) * step, f.at[1] + (fy * ahead + ry * mx) * step, f.at[2] + up];
        let next = glide((c0, c1), f.at, next);
        // Never into the ground: his feet a hand over it at least; pushing down there, or coming down to land, he lands.
        let floor = under(next).map_or(f32::MIN, |g| g + ground::stand() + FLIGHT_LEAST);
        let low = next[2] <= floor + 0.01;
        lands = low && f.down;
        if low && mz < -0.3 {
            if f.low == 0 {
                f.low = now;
            }
            lands |= now.saturating_sub(f.low) >= 180;
        } else {
            f.low = 0;
        }
        let next = [next[0], next[1], next[2].max(floor)];
        if next.iter().all(|v| v.is_finite()) {
            f.at = next;
        }
    }
    if lands && !technique {
        drop(f);
        flight_switch(false, c0, c1, now);
        return;
    }
    ground::place(c0, c1, f.at);
    if technique {
        // The technique's own clip shows; the flight's comes back after it.
        f.clip = 0;
        return;
    }
    SUKUNA_FRONT.store(heading.to_bits(), Ordering::Relaxed);
    // The first game's poses, as he goes from where he faces.
    let turned = (heading - yaw_deg).to_radians();
    let (ahead, side) = (my * turned.cos() - mx * turned.sin(), mx * turned.cos() + my * turned.sin());
    let was = f.clip.checked_sub(1).and_then(|i| AIR.get(usize::from(i))).map_or("", |a| a.0);
    let going = Going { ahead, side, up: mz + if faces { 0.0 } else { my * pitch.sin() * 0.999 }, turning: f.turning, faces, rises: f.rise > 0.0, lands: f.down, tired: fight::tired() };
    let want = air_pose(was, now.saturating_sub(f.since), going);
    if want != was {
        f.clip = AIR.iter().position(|a| a.0 == want).map_or(1, |i| i as u8 + 1);
        f.since = now;
        let once = want.ends_with("_start") || want.ends_with("_end");
        // A start and its loop follow one another as they are; the rest is blended, as the game does.
        let fade = match (was, want) {
            ("fly_start", "fly_loop") => 40,
            (_, "ascend_start" | "descend_end") => 60,
            (w, _) if w.starts_with("fly_loop") || w.starts_with("dash_loop") => 260,
            _ => 180,
        };
        larp_modmenu::clips::play_phase(&air_clip(want), now, now, larp_modmenu::clips::Phase { speed: 1.0, looped: !once, fade, out: 200, planted: true });
        let form = larp_modmenu::features::goku_form();
        let fast = |n: &str| n.starts_with("fly_") || n.starts_with("dash_") || n.ends_with("_fast_loop");
        match want {
            "fly_start" | "dash_loop" if !fast(was) => {
                sound_or("flight_fast", form, || {
                    goku_sound("flight_start_fast");
                    goku_sfx("dz_swoop");
                });
            }
            "ascend_loop" if was != "ascend_start" && was != "ascend_fast_loop" => {
                moment("flight_up", form);
            }
            "ascend_fast_loop" | "descend_fast_loop" if !fast(was) => {
                moment("flight_fast", form);
            }
            "descend_loop" => {
                moment("flight_down", form);
            }
            _ => {}
        }
        if fast(want) && !fast(was) {
            goku_loop("flight_loop", 2_900, now);
        } else if fast(was) && !fast(want) {
            goku_loop_stop();
        }
    }
    // Flying ahead his body goes the way he goes, up or down: all of it when he lies on the air, half when he leans.
    let share = if want.starts_with("dash_") { 1.0 } else if want.starts_with("fly_") { 0.55 } else { 0.0 };
    let up = if share > 0.0 { (my * pitch.sin() + mz).atan2(my * pitch.cos()) * share } else { 0.0 };
    f.tilt += (up - f.tilt) * (dt * 9.0).min(1.0);
    larp_modmenu::clips::set_tilt(if f.tilt.abs() < 0.01 { 0.0 } else { f.tilt });
    // No trail of the mod's FLY_* and SPEED any more (the player, 12/12: the smoke and a yellow ball following him in
    // the base form); in a Super Saiyan form his aura is carried with him (`aura_step`).
}

/// The aura of a form: the mod's own (its big flame round the body and the small flames rising from it), held while
/// the form lasts, grown while he charges (`strong` 0 to 1.8); the base form shows one only while charging, white.
/// SUPER SAIYAN 2 and 3 keep their lightning.
fn aura_step(bits: &mut Vec<SukunaBit>, at: [f32; 3], form: usize, now: u64, strong: f32) {
    // The Dragon Ball mod's aura is GOKU's and VEGETA's alone (the player, 18/12: NARUTO had it while he charged and
    // changed form, lime green in BARYON MODE). The others show what their own files have, nothing over it.
    if fighters::of(form).unmixed() {
        fx::release(FX_AURA);
        fx::release(FX_FLAMES);
        return;
    }
    if cards::own(form).is_some() {
        fx::release(FX_AURA);
        fx::release(FX_FLAMES);
        // As the first game has it: from half his ki on, taller as he has more; whatever he has while he gathers it,
        // flies fast or begins a technique; at its height while he recharges or is powered up.
        let (ki, recharging, powered) = fight::gauge();
        let fast = fight::dashing() || FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).clip == 2;
        let busy = recharging || powered || fast || strong > 0.0;
        let (lit, level) = cards::aura_of(form, ki, busy);
        cards::aura(0, larp_modmenu::features::goku_shown(), lit, level, recharging || powered || strong >= 0.6, fast, now);
        return;
    }
    let light = fighters::form(form).light;
    // (GOJO and SUKUNA have their own: `curse`.)
    if light == Light::Base && strong <= 0.0 || curse::is(form) {
        fx::release(FX_AURA);
        fx::release(FX_FLAMES);
        return;
    }
    let looks = form_fx(if light == Light::Base { 1 } else { form });
    // The player, 12/12 (his video): the aura covered the body, lime green, as big as the screen while charging. Now
    // its light is added (the body seen through it), smaller, gold in the Super Saiyan forms (the file's texture is a
    // lime the mod's colour made gold), white for the base form's charge.
    let tint = match light {
        // Light blue, as BT3's base form has it (docs/custom/BT3_EFFETS.md).
        Light::Base => Some([0.55, 0.82, 1.0]),
        Light::Gold => Some([1.0, 0.72, 0.22]),
        Light::Violet => Some([0.7, 0.3, 1.0]),
        _ => None,
    };
    let k = 1.0 + 0.25 * strong.min(1.8);
    // Carried with him: flying, its flames stay on the body instead of a trail behind (the player, 12/12).
    // AURA INTENSITY: these strengths are what its first value gives.
    let much = larp_modmenu::prefs::aura() / larp_modmenu::prefs::AURA_USUAL;
    let mut aura = fx_at(at, 0.4 * k, 0.03).strong(if light == Light::Base { 0.35 } else { 0.5 } * much).glowing().carried();
    let mut flames = fx_at([at[0], at[1], at[2] - 0.6], 0.8 * k, 0.12).strong(0.8 * much).carried();
    if let Some(c) = tint {
        aura = aura.tinted(c);
        flames = flames.tinted(c);
    }
    fx::hold(FX_AURA, looks.aura, aura, now);
    fx::hold(FX_FLAMES, looks.flames, flames, now);
    // Super Saiyan 2 and 3: the blue lightning round him.
    if cards::sparks(form) && sukuna_random() < 0.25 {
        let a = sukuna_random() * std::f32::consts::TAU;
        let p = [at[0] + a.cos() * 0.45, at[1] + a.sin() * 0.45, at[2] + (sukuna_random() - 0.5) * 1.4];
        bits.push(SukunaBit { roll: sukuna_random() * std::f32::consts::TAU, ..sbit("lightning6", p, 0.7, [1.0; 3], 4.0, now, 90) });
    }
}

/// The sprites into the scene's glows (as SUKUNA's: in over a sixth of their life, out over the second half).
fn bits_orbs(bits: &[SukunaBit], now: u64, out: &mut Vec<[f32; ORB_FLOATS]>, most: usize) {
    let before = out.len();
    for b in bits.iter().filter(|b| now >= b.born) {
        if out.len() - before >= most {
            break;
        }
        let k = (now - b.born) as f32 / b.life.max(1) as f32;
        let secs = (now - b.born) as f32 / 1000.0;
        let at = add3(b.at, b.drift, secs);
        let fade = (2.0 - 2.0 * k).min(1.0).min(0.25 + k * 4.5);
        if let Some(o) = larp_modmenu::sprites::orb(b.name, at, b.half * (1.0 + (b.grow - 1.0) * k), b.colour, b.strength * fade, b.axis, b.roll, b.solid) {
            out.push(o);
        }
    }
}

/// A ki blast's landing: a blast (big for the SPIRIT BOMB), those near thrown, the light of it.
fn ball_lands(t: &mut Goku, b: &Ball, at: [f32; 3], c0: u64, c1: u64, now: u64) {
    if b.kind == 1 {
        // The SPIRIT BOMB: the whole place goes up.
        gojo_boom_shaking(at, true, 2.0);
        for k in 0..16 {
            let a = k as f32 * std::f32::consts::TAU / 8.0 + (k / 8) as f32 * 0.4;
            let r = 10.0 + 14.0 * (k / 8) as f32 + 4.0 * (k % 2) as f32;
            gojo_boom_shaking([at[0] + a.cos() * r, at[1] + a.sin() * r, at[2]], true, 0.35);
        }
        rival::blast(at, 12.0, 9_000.0, React::Launch, 25.0);
        for (h, p, vehicle) in gojo_targets(c0, c1, at, 55.0, 64) {
            let away = norm3(sub3(p, at));
            if vehicle {
                gojo_throw(h.0, h.1, add3([0.0, 0.0, 14.0], away, 25.0));
            } else {
                gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 12.0], away, 18.0)));
            }
        }
        gojo_scorch(at, 26.0);
        sukuna_veil(&mut t.bits, [0.75, 0.9, 1.0], 1.4, false, now);
        t.bits.push(SukunaBit { grow: 3.0, ..sbit("light5", at, 16.0, [0.7, 0.9, 1.0], 4.0, now, 900) });
        t.bits.push(SukunaBit { grow: 3.5, ..sflat("shockwave20", [at[0], at[1], at[2] + 0.2], 20.0, [0.8, 0.9, 1.0], 3.0, now, 1_200, false) });
        t.bits.push(SukunaBit { grow: 2.0, drift: [0.0, 0.0, 3.0], ..sbit("smokeex4", add3(at, [0.0, 0.0, 1.0], 3.0), 12.0, [1.0; 3], 2.0, now + 300, 3_000) });
        // The dome of light that swells where it landed (a ball drawn by the technique's own pass, `t.done` 1 << 20).
        t.done |= 1 << 20;
        t.tick = now;
        fx::release(b.key);
        t.balls.push(Ball { at, way: [0.0; 3], speed: 0.0, radius: b.radius, colour: b.colour, born: now, life: 1_600, kind: 2, fx: "big_bang1", fx_scale: 2.5, key: ball_key(), burst: "", thing: None, look: None });
        // The mod's BIG BANG blast: its white light swelling, its sphere, the fire and smoke, the ground torn up.
        fx::play("big_bang", fx_at(at, 0.3, 0.06), now);
        fx::play("KIKEYEXPLOSE1", fx_at(at, 7.0, 0.5), now);
        fx::play("goku_crush", fx_at(at, 2.4, 0.6).strong(0.45), now);
        fx::play("goku_stone", fx_at(at, 3.5, 0.6), now);
        sound_or("explosion_big", larp_modmenu::features::goku_form(), || {
            goku_sfx("dz_big_bang");
            goku_sound("dz_spirit_bomb3");
        });
        return;
    }
    gojo_boom_shaking(at, true, 0.12);
    for (h, p, vehicle) in gojo_targets(c0, c1, at, 3.5, 8) {
        if t.hit.contains(&h) && !vehicle {
            continue;
        }
        let away = norm3(sub3(p, at));
        if vehicle {
            gojo_throw(h.0, h.1, add3([0.0, 0.0, 4.0], away, 8.0));
        } else {
            t.hit.push(h);
            gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 4.0], add3(away, b.way, 0.7), 8.0)));
        }
    }
    // The mod's ki burst where it lands, its fire and smoke.
    fx::release(b.key);
    if !b.burst.is_empty() {
        fx::play(b.burst, Place::facing(at, b.way).scaled(0.35).slowed(0.05), now);
    }
    fx::play("KIKEYEXPLOSE1", fx_at(at, 0.6, 0.35), now);
    sound_or("explosion_small", larp_modmenu::features::goku_form(), || goku_sfx("dz_golpe3"));
}

/// The balls flying this pass: moved, stopped on what they meet (or by their life), landed.
fn balls_step(t: &mut Goku, c0: u64, c1: u64, now: u64, dt: f32) {
    let mut balls = std::mem::take(&mut t.balls);
    let mut kept = Vec::with_capacity(balls.len());
    for mut b in balls.drain(..) {
        if b.kind == 2 {
            // The SPIRIT BOMB's dome, swelling and fading.
            if now < b.born + b.life {
                let k = (now - b.born) as f32 / b.life as f32;
                fx::hold(b.key, b.fx, fx_at(b.at, b.fx_scale * (1.0 + 2.0 * k), 0.1).strong(1.0 - k), now);
                kept.push(b);
            } else {
                fx::release(b.key);
            }
            continue;
        }
        if b.speed <= 0.0 {
            if !b.fx.is_empty() {
                fx::hold(b.key, b.fx, fx_at(b.at, b.fx_scale, 0.05), now);
            }
            kept.push(b);
            continue;
        }
        let next = add3(b.at, b.way, b.speed * dt);
        let stopped = gojo_probe(c0, c1, b.at, add3(next, b.way, b.radius)).map(|h| h.0);
        let near = gojo_targets(c0, c1, next, b.radius + 1.0, 4).into_iter().find(|x| !x.2 || b.kind == 1).map(|x| x.1);
        let landed = stopped.or(near).or_else(|| (now >= b.born + b.life).then_some(next));
        match landed {
            Some(at) => {
                ball_lands(t, &b, at, c0, c1, now);
            }
            None => {
                b.at = next;
                if !b.fx.is_empty() {
                    fx::hold(b.key, b.fx, Place::facing(b.at, b.way).scaled(b.fx_scale).slowed(0.05), now);
                }
                kept.push(b);
            }
        }
    }
    // Those a landing added this pass (the SPIRIT BOMB's dome) kept with the others.
    kept.append(&mut t.balls);
    t.balls = kept;
}

/// The KAMEHAMEHA's beam this pass: grown along its way to what stops it, those along it thrown and burnt, its end
/// bursting on what it meets.
/// What his beam is worth charged this much, by his form's own.
fn beam_worth(kind: F, power: f32) -> f32 {
    let own = larp_modmenu::forms::form(larp_modmenu::features::goku_form());
    let its = own.and_then(|f| match kind {
        F::GokuSuperKamehameha => f.superkame.clone().or(f.kame.clone()),
        F::GokuInstantKamehameha => f.instant.clone().or(f.kame.clone()),
        _ => f.kame.clone(),
    });
    its.map_or(7_000.0, |k| k.damage * (1.0 + (k.full_scale - 1.0) * power.clamp(0.0, 1.0)))
}

/// His beam and the other's push each other (`clash`): whether they do at this pass, his beam then held where they meet.
fn beams_clash(t: &mut Goku, kame: &Kame, dt: f32, now: u64) -> bool {
    let Some(mut b) = t.beam else { return false };
    let Some(its) = rival::beam() else {
        clash::gives_up();
        return false;
    };
    let between = sub3(its.from, b.from);
    let far = len3(between);
    let way = norm3(between);
    if far < 1.0 || !way.iter().all(|v| v.is_finite()) {
        return false;
    }
    if !clash::on() {
        let Some(head) = its.head.filter(|_| dot3(its.way, b.way) < -0.5 && !t.hit.contains(&rival::HANDLE)) else { return false };
        let along = dot3(sub3(head, b.from), b.way).clamp(0.0, b.reach);
        if len3(sub3(head, add3(b.from, b.way, along))) > b.radius + 1.0 {
            return false;
        }
        clash::begins(len3(sub3(head, b.from)) / far, larp_modmenu::battle::level(), (beam_worth(t.kind, kame.power(now)), its.worth));
        let form = larp_modmenu::features::goku_form();
        if let Some(name) = held_beam(form, way) {
            larp_modmenu::clips::play_phase(&name, now, now, larp_modmenu::clips::Phase { speed: 1.0, looped: true, fade: 120, out: 240, planted: true });
        }
        sound_or("explosion", form, || goku_sfx("dz_big_bang1"));
    }
    match clash::goes(dt) {
        Ok(share) => {
            (b.way, b.reach, b.blocked) = (way, (far * share).max(1.0), false);
            let meet = add3(b.from, way, b.reach);
            rival::clash(meet, way.map(|v| -v));
            cards::hold(cards::CLASH, "clash", cards::Hold::Point, meet, None, way, 0.6, now);
            gojo_light(meet, (170, 190, 255), 12.0, 16.0);
            gojo_light(add3(b.from, b.way, 1.0), beam_light(larp_modmenu::features::goku_form()), 6.0, 10.0);
            t.beam = Some(b);
            true
        }
        Err(end) => {
            let meet = add3(b.from, b.way, b.reach);
            cards::signal(cards::CLASH, Event::Stop);
            cards::release(cards::CLASH);
            cards::burst("blast5", Event::Start, meet, b.way, 1.0, 0.6);
            gojo_boom_shaking(meet, true, 0.5);
            sound_or("explosion", larp_modmenu::features::goku_form(), || goku_sfx("dz_big_bang1"));
            rival::clash_over(end == clash::End::Won);
            if end == clash::End::Won {
                // His hands as they were, the beam goes on.
                kame_play(&t.look, kame.phase(), kame.began(), 120, now);
            }
            false
        }
    }
}

/// The first game's pose of one who holds his beam against another's, up, down or level.
fn held_beam(form: usize, way: [f32; 3]) -> Option<String> {
    let up = way[2].clamp(-1.0, 1.0).asin().to_degrees();
    turned(form, if up > 25.0 { "beam_up_loop" } else if up < -25.0 { "beam_down_loop" } else { "beam_loop" })
}

fn beam_step(t: &mut Goku, c0: u64, c1: u64, now: u64, dt: f32, colour: [f32; 3]) {
    let Some(mut b) = t.beam else { return };
    let most = its_beam(t.kind, larp_modmenu::features::goku_form()).map_or(90.0, |b| b.far);
    let want = (b.reach + t.look.speed * dt).min(most);
    let stop = gojo_probe(c0, c1, b.from, add3(b.from, b.way, want)).map(|h| len3(sub3(h.0, b.from)));
    b.blocked = stop.is_some();
    b.reach = stop.unwrap_or(want).max(1.0);
    let end = add3(b.from, b.way, b.reach);
    // The one he fights, once a beam: what his form's is worth, as much as it was charged.
    if let Some(p) = rival::there().filter(|_| !t.hit.contains(&rival::HANDLE)) {
        let along = dot3(sub3(p, b.from), b.way).clamp(0.0, b.reach);
        if len3(sub3(p, add3(b.from, b.way, along))) <= b.radius + 0.5 {
            t.hit.push(rival::HANDLE);
            let charged = t.kame.as_ref().map_or(0.0, |k| k.power(now));
            rival::wounded(beam_worth(t.kind, charged), React::Launch, t.look.push, b.way);
            cards::burst("blast3", Event::Start, p, b.way, 1.0, 0.6);
        }
    }
    // Every 150 ms: everyone along it thrown along it.
    if now.saturating_sub(t.tick) >= 150 {
        t.tick = now;
        let mid = add3(b.from, b.way, b.reach * 0.5);
        for (h, p, vehicle) in gojo_targets(c0, c1, mid, b.reach * 0.5 + b.radius + 2.0, 24) {
            let along = dot3(sub3(p, b.from), b.way).clamp(0.0, b.reach);
            if len3(sub3(p, add3(b.from, b.way, along))) > b.radius + if vehicle { 2.0 } else { 1.0 } {
                continue;
            }
            if vehicle {
                gojo_throw(h.0, h.1, add3([0.0, 0.0, 6.0], b.way, 30.0));
                if !t.hit.contains(&h) {
                    t.hit.push(h);
                    gojo_boom_shaking(p, true, 0.25);
                }
            } else if !t.hit.contains(&h) {
                t.hit.push(h);
                gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 3.0], b.way, t.look.push)));
            }
        }
        if b.blocked && now / 450 != (now.saturating_sub(150)) / 450 {
            gojo_boom_shaking(end, true, 0.35);
        }
    }
    gojo_light(add3(b.from, b.way, 1.0), beam_light(larp_modmenu::features::goku_form()), 6.0, 10.0);
    gojo_light(end, (140, 210, 255), 10.0, 14.0);
    if b.blocked && cards::own(larp_modmenu::features::goku_form()).is_none() {
        t.bits.push(SukunaBit { roll: sukuna_random() * std::f32::consts::TAU, grow: 1.8, ..sbit("light5", end, b.radius * 2.2, colour, 4.0, now, 120) });
    }
    let _ = colour;
    t.beam = Some(b);
}

/// The beam's glows: a chain of balls from the hands to its end, a bigger one at its head.
fn beam_orbs(b: &Beam, colour: [f32; 3], secs: f32, out: &mut Vec<[f32; ORB_FLOATS]>) {
    let n = ((b.reach / (b.radius * 0.9)).ceil() as usize).clamp(2, 40);
    for i in 0..=n {
        let at = add3(b.from, b.way, b.reach * i as f32 / n as f32);
        let wobble = 1.0 + 0.06 * ((secs * 30.0 + i as f32 * 1.7).sin());
        // Faint each (the player, 12/12: the screen white for seconds; seen from behind him the chain's balls lie one
        // over the other, their light added up to white). A white core and its blue round it.
        out.push(glow(at, b.radius * wobble, colour, 0.22, secs + i as f32 * 0.13));
        out.push(glow(at, b.radius * 0.45, [1.0, 1.0, 1.0], 0.18, secs + i as f32 * 0.13));
    }
    out.push(glow(add3(b.from, b.way, b.reach), b.radius * 1.5, colour, 0.9, secs));
    out.push(glow(b.from, b.radius * 1.0, colour, 0.6, secs));
}

/// The title's own pose of him at this picture.
pub(super) fn pose_seen(skeleton: &[[f32; 3]], now: u64) {
    gait::seen(skeleton, now);
}

/// What he is at, for the costs' line.
fn doing() -> &'static str {
    if fight::busy() {
        "fights"
    } else if GOKU.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        "technique"
    } else if larp_modmenu::features::goku_flying() {
        "flies"
    } else {
        "idle"
    }
}

/// GOKU's techniques: asked for in `fun`, then stepped every pass until done; the flight and the aura each pass while
/// SKIN GOKU is on.
pub(super) fn goku_step(fun: u64, c0: u64, c1: u64) {
    let now = waypoint_clock();
    let skin = larp_modmenu::features::goku_skin();
    // How often this runs, logged every 5 s (the player, 12/12: every technique 2 to 4 s late; the pass ran about once
    // a second, GOKU not being among the character's jobs of `run_natives`).
    {
        static PASSES: AtomicU64 = AtomicU64::new(0);
        static SINCE: AtomicU64 = AtomicU64::new(0);
        let n = PASSES.fetch_add(1, Ordering::Relaxed) + 1;
        let since = SINCE.load(Ordering::Relaxed);
        if since == 0 {
            SINCE.store(now, Ordering::Relaxed);
        } else if now.saturating_sub(since) >= 5_000 {
            tracing::info!(passes_per_second = n as f32 * 1000.0 / now.saturating_sub(since) as f32, "mod menu: GOKU, passes");
            PASSES.store(0, Ordering::Relaxed);
            SINCE.store(now, Ordering::Relaxed);
        }
    }
    // Whatever the script of this pass: what it holds and no one wants held any more.
    if lock::pay(now).contains(&(c0, c1)) {
        ground::freed(c0, c1);
    }
    // At most every 15 ms (the player, 12/12: big losses of frames; the pass comes at every script's call of
    // PLAYER_PED_ID, 750 to 900 times a second): a technique asked for is never left waiting.
    {
        static LAST_STEP: AtomicU64 = AtomicU64::new(0);
        if fun == 0 && !larp_modmenu::controls::waits() && skin && now.saturating_sub(LAST_STEP.load(Ordering::Relaxed)) < 15 {
            return;
        }
        LAST_STEP.store(now, Ordering::Relaxed);
    }
    let _timed = perf::time(perf::Part::Goku);
    if skin && let Some(costs) = perf::line(5_000, &format!("form {} {}", larp_modmenu::features::goku_form(), doing())) {
        tracing::info!(costs, "mod menu: GOKU, costs");
    }
    loop_step(now);
    hum_step(now);
    if !skin {
        shots::giant((c0, c1), 1.0, now);
        if WAS_ON.swap(false, Ordering::Relaxed) {
            flight_switch(false, c0, c1, now);
            fight::end(c0, c1, now);
            if let Some((h, _)) = GOKU.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|t| t.aim) {
                lock::frozen((h.0, h.1), false);
            }
            ground::set_down(c0, c1, "skin off");
            goku_loop_stop();
            charge_quiet();
            AMBIENT.lock().unwrap_or_else(|e| e.into_inner()).clear();
            fx::clear();
            cards::clear();
            GOKU_ORBS.lock().unwrap_or_else(|e| e.into_inner()).clear();
            *GOKU.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        return;
    }
    WAS_ON.store(true, Ordering::Relaxed);
    layer_ready(c0, c1, now);
    shots::giant((c0, c1), larp_modmenu::features::goku_nodes().map_or(1.0, |n| n.size), now);
    let form = larp_modmenu::features::goku_form();
    let mut slot = GOKU.lock().unwrap_or_else(|e| e.into_inner());
    // FLIGHT asked during a technique is kept for its end (it was dropped: he thought he was stuck in the air).
    static FLIGHT_ASKED: AtomicBool = AtomicBool::new(false);
    if fun & 1u64 << F::GokuFlight as u32 != 0 {
        FLIGHT_ASKED.store(true, Ordering::Relaxed);
    }
    if slot.is_none() && FLIGHT_ASKED.swap(false, Ordering::Relaxed) {
        flight_asked(c0, c1, now);
    }
    let fun = commanded(fun, form);
    if fun & 1u64 << F::GokuPowerDown as u32 != 0 && slot.as_ref().is_some_and(|t| t.kame.is_some()) {
        KAME_CANCEL.store(true, Ordering::Relaxed);
    }
    if fun & 1u64 << F::GokuPowerDown as u32 != 0 && slot.is_none() && form != fighters::of(form).first {
        let first = fighters::of(form).first;
        larp_modmenu::features::set_goku_form(first);
        goku_loop_stop();
        sound_or("power_down", first, || goku_sound("landing_start"));
        if let Some(p) = position_of(c0, c1) {
            let mut a = AMBIENT.lock().unwrap_or_else(|e| e.into_inner());
            if cards::own(first).is_some() {
                cards::on_body("turn_base", 0, p, 0.4);
            } else {
                a.push(SukunaBit { grow: 2.0, ..sbit("light3", p, 1.5, [1.0, 0.95, 0.8], 2.0, now, 300) });
            }
        }
        tracing::info!("mod menu: GOKU, POWER DOWN");
    }
    if fun & 1u64 << F::GokuBlink as u32 != 0 {
        if slot.is_none() {
            blink(c0, c1, form, now);
        } else {
            tracing::info!(during = ?slot.as_ref().map(|t| t.kind), "mod menu: GOKU, TELEPORT refused: a technique of his runs");
        }
    }
    const KINDS: [F; 10] = [
        F::GokuKiBlast, F::GokuKiBarrage, F::GokuKiai, F::GokuKamehameha, F::GokuSuperKamehameha, F::GokuInstantKamehameha, F::GokuSpiritBomb, F::GokuTransform,
        F::GokuTeleport, F::GokuKick,
    ];
    let combo = fun & 1u64 << F::GokuCombo as u32 != 0;
    let asked = KINDS.iter().copied().find(|k| fun & 1u64 << *k as u32 != 0).or(combo.then_some(F::GokuCombo)).or_else(fight::wanted);
    let flying = FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).on;
    let mut orbs: Vec<[f32; ORB_FLOATS]> = Vec::new();
    // LOCAL (12/12): the blows and the shots are the runtime's when it is there; a technique asked meanwhile takes over
    // (a KAMEHAMEHA in the middle of a combo).
    const FIGHTS: [F; 3] = [F::GokuKiBlast, F::GokuKiBarrage, F::GokuCombo];
    let asked = asked.filter(|k| *k != F::GokuSpiritBomb || !fight::has_the_bomb(form));
    let takes = slot.is_some() || asked.is_some_and(|k| !FIGHTS.contains(&k));
    let its_own = fight::step(fun, form, takes, (c0, c1), now, &mut orbs);
    let asked = asked.filter(|k| !its_own || !FIGHTS.contains(k));
    if let Some(kind) = asked
        && slot.is_none()
    {
        start(&mut slot, kind, form, flying, c0, c1, now);
    }
    flight_step(c0, c1, now, slot.is_some() || fight::busy());
    great::step((c0, c1), now);
    let body = position_of(c0, c1);
    {
        let mut a = AMBIENT.lock().unwrap_or_else(|e| e.into_inner());
        a.retain(|b| now < b.born + b.life);
        let charging = slot.as_ref().map_or(0.0f32, |t| match t.kind {
            F::GokuSuperKamehameha | F::GokuTransform | F::GokuKiai => 0.8,
            F::GokuKamehameha | F::GokuSpiritBomb => 0.4,
            _ => 0.0,
        }).max(0.6 * fight::charge());
        // The transformation shows its own (the form it goes to).
        let transforming = slot.as_ref().is_some_and(|t| t.kind == F::GokuTransform && t.done & 1 == 0);
        if let Some(p) = body
            && !transforming
        {
            aura_step(&mut a, p, form, now, charging);
        }
        bits_orbs(&a, now, &mut orbs, 60);
    }
    if let Some(t) = slot.as_mut() {
        let done = technique_step(t, form, c0, c1, now);
        t.bits.retain(|b| now < b.born + b.life);
        let secs = now.saturating_sub(t.began) as f32 / 1000.0;
        for b in &t.balls {
            match b.kind {
                2 => {
                    let k = (now - b.born) as f32 / b.life as f32;
                    orbs.push(glow(b.at, b.radius * (1.0 + 3.0 * k), b.colour, 2.0 * (1.0 - k), secs));
                }
                // The ki balls: the mod's sprite does the look; a small glowing heart lights it.
                0 => orbs.push(glow(b.at, b.radius * 0.55, b.colour, 1.4, secs)),
                _ => orbs.push(glow(b.at, b.radius * 0.8, b.colour, 1.6, secs)),
            }
        }
        if let Some(b) = &t.beam
            && (cards::own(form).is_none() || t.kame.is_none())
        {
            beam_orbs(b, kame_colour(form), secs, &mut orbs);
        }
        bits_orbs(&t.bits, now, &mut orbs, 170);
        if done && t.balls.is_empty() && t.beam.is_none() {
            finish(t, c0, c1, now);
            *slot = None;
        }
    }
    if clash::on() && slot.as_ref().is_none_or(|t| t.beam.is_none()) {
        clash::gives_up();
        rival::clash_over(false);
        cards::release(cards::CLASH);
    }
    let ours = slot.is_some() || fight::busy() || FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).on;
    let title = !ours && (gojo_mover(c0, c1) != (c0, c1) || [N_DEAD, N_IS_RAGDOLL].iter().any(|n| native(*n, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0)));
    // Walking only: the techniques' trigger held with the stick at rest is no wish to move (the player's session of 13/12,
    // 21:44: woken three times for it, standing in front of the panel).
    let [x, y] = larp_modmenu::features::fight_stick();
    ground::watch(c0, c1, ours, title, x.hypot(y) > 0.2, now);
    // The effects' particles first, in their slots (their places in the list kept from one pass to the next, for the
    // drawing's motion vectors), then the rest.
    let mut all = Vec::with_capacity(orbs.len() + fx::SLOTS);
    {
        let _timed = perf::time(perf::Part::Effects);
        fx::step(now, &mut all);
    }
    all.append(&mut orbs);
    if let Some((eye, _)) = shown_view() {
        great::shapes([eye.0, eye.1, eye.2], now, &mut all);
    }
    stop::shapes(now, &mut all);
    *GOKU_ORBS.lock().unwrap_or_else(|e| e.into_inner()) = all;
}

/// What GOKU's own commands are for another fighter: the technique of his panel that answers for each (`forms.toml`), or a
/// word that he has not that one. What is left for the adapter to do.
fn commanded(fun: u64, form: usize) -> u64 {
    if fighters::of(form).first == 0 {
        return fun;
    }
    let Some(its) = forms::form(form) else { return fun };
    let mut fun = fun;
    if fighters::of(form).costumes() {
        // Nobody to turn into: a technique of his there, or nothing (the player, 13/12).
        for (f, name) in [(F::GokuTransform, "transform"), (F::GokuPowerDown, "power_down")] {
            if fun & 1u64 << f as u32 == 0 {
                continue;
            }
            fun &= !(1u64 << f as u32);
            match its.commands.iter().find(|c| c.0 == name) {
                Some((_, slot)) => larp_modmenu::controls::ask_slot(*slot),
                None => larp_modmenu::hud::refuse("HE DOES NOT TRANSFORM"),
            }
        }
    }
    const GOKUS: [F; 7] = [F::GokuKamehameha, F::GokuSuperKamehameha, F::GokuInstantKamehameha, F::GokuSpiritBomb, F::GokuKiai, F::GokuTeleport, F::GokuKick];
    let mut left = fun;
    for f in GOKUS.into_iter().filter(|f| fun & 1u64 << *f as u32 != 0) {
        if f == F::GokuKamehameha && its.kame.is_some() || f == F::GokuSuperKamehameha && its.superkame.is_some() {
            continue;
        }
        left &= !(1u64 << f as u32);
        match larp_modmenu::features::commanded(f).and_then(|name| its.commands.iter().find(|c| c.0 == name)) {
            Some((_, slot)) => larp_modmenu::controls::ask_slot(*slot),
            None => {
                larp_modmenu::hud::refuse("NOT ONE OF HIS TECHNIQUES");
                tracing::info!(asked = ?f, form, "mod menu: refused, not one of this fighter's techniques");
            }
        }
    }
    left
}

/// A technique begun: its clip, its sound, the player kept whole while it runs.
fn start(slot: &mut Option<Goku>, kind: F, form: usize, flying: bool, c0: u64, c1: u64, now: u64) {
    let (Some(p), Some((_, (dx, dy, dz)))) = (position_of(c0, c1), shown_view()) else { return };
    let view = norm3([dx, dy, dz]);
    let front = if dx.abs() + dy.abs() > 0.01 { norm3([dx, dy, 0.0]) } else { [0.0, 1.0, 0.0] };
    let mut to_form = form;
    if kind == F::GokuTransform {
        to_form = larp_modmenu::features::goku_next_form(form, 1);
        let first = fighters::of(form).first;
        if to_form == first || to_form == form {
            // Past the last form: back to the base one, as POWER DOWN.
            larp_modmenu::features::set_goku_form(first);
            goku_loop_stop();
            sound_or("power_down", first, || goku_sound("landing_start"));
            return;
        }
    }
    // The DBALL Z mod's clips (the player, 12/12: the earlier ones were still poses, "zero animation") and sounds,
    // as its scripts pair them: KI_BLAST with ENRGB, KAMEHAMEHA2M with KAME then HA, GOKU_PULL with SPIRIT_BOMB, the
    // power-up DBZ_2 with SSJTRANSF, GOKU_T with TELEPORT, GOKU_F1 to F4 with GOLPE.
    // On the ground (the player, 12/12, his video: a knee raised, bent double, upside down) the standing clips of the
    // San Andreas Dragon Ball mods: a ki blast thrown by one arm then the other, legs still; the burst with the arms
    // flung out; the classic KAMEHAMEHA; the arms raised to the sky; the power-up's flexed arms; the two fingers to the
    // brow. In the air the DBALL Z mod's own.
    HAND.fetch_add(1, Ordering::Relaxed);
    // What it costs, asked before anything of it shows; a KAMEHAMEHA in phases is paid as it leaves (given up, it is not).
    let cost = cost_of(kind, form, to_form);
    if !pays(cost, true) {
        let why = remote::why::said(if cost.powered { remote::why::POWER } else if cost.stocks > 0.0 { remote::why::STOCKS } else { remote::why::ENERGY });
        larp_modmenu::hud::refuse(why);
        larp_modmenu::set_status(&format!("GOKU : {why}"));
        tracing::info!(technique = ?kind, ?cost, "mod menu: GOKU, refused, he has not that much");
        return;
    }
    let (clip, speed, hold, sound): (&str, f32, bool, &str) = match kind {
        // KI BLAST and KI BARRAGE: the DBALL Z mod's KI_BLAST again (the player, 12/12: the standing throws of one arm
        // were "encore plus nul", "remets comme avant").
        F::GokuKiBlast => ("gk_dz_ki_blast", 1.4, false, ""),
        F::GokuKiBarrage => ("gk_dz_ki_blast", 2.4, false, ""),
        F::GokuKiai => ("gk_dragonball_boomifp", 2.2, false, "auraBlast"),
        F::GokuKamehameha => ("gk_dbz_kamehameha", 1.0, true, "dz_kame"),
        F::GokuSuperKamehameha => ("gk_dbz_kamehameha", 1.0, true, "dz_kamehameha"),
        F::GokuInstantKamehameha => ("gk_dz_goku_idlestance", 1.0, true, ""),
        F::GokuSpiritBomb => ("gk_dz_goku_idlestance", 1.0, true, "dz_spirit_bomb"),
        F::GokuTransform => ("gk_dragonball_supersaiyan", 0.9, true, ""),
        F::GokuTeleport if transmission() => (TRANSMISSION, 1.0, true, ""),
        F::GokuTeleport => ("gk_dz_goku_idlestance", 1.0, true, "dz_teleport"),
        F::GokuKick => (KICK, 1.0, false, "dz_golpe3"),
        _ => ("gk_dz_goku_f1", 1.3, false, ""),
    };
    let (kame, look) = kame_begin(kind, form, now).map_or((None, KameLook::default()), |(k, l)| (Some(k), l));
    let found = match kind {
        _ if kame.is_some() => true,
        // As the first game has it: his own form gathers, the one he takes opens up. Without its clips, the earlier one.
        F::GokuTransform if turns(form, "transform_start", now, false, 180) => true,
        F::GokuKick => larp_modmenu::clips::play_phase(clip, now, now, larp_modmenu::clips::Phase { speed: 1.0, looped: false, fade: 100, out: 200, planted: true }),
        F::GokuKamehameha => kame_stage(0, 2_900, now),
        F::GokuSuperKamehameha => kame_stage(0, 4_600, now),
        F::GokuTeleport if clip == TRANSMISSION => larp_modmenu::clips::play_phase(clip, now, now, larp_modmenu::clips::Phase { speed: 1.0, looped: false, fade: 60, out: 200, planted: true }),
        F::GokuTeleport | F::GokuInstantKamehameha => larp_modmenu::clips::play_edited(clip, now, speed, hold, two_fingers),
        F::GokuSpiritBomb => larp_modmenu::clips::play_edited(clip, now, 0.25, true, spirit_raise),
        _ => goku_clip(clip, now, speed, hold),
    };
    if !found {
        larp_modmenu::set_status(&format!("GOKU : ANIMATION {clip} NOT FOUND"));
    }
    SUKUNA_FRONT.store(heading_of(front).to_bits(), Ordering::Relaxed);
    if kame.is_none() {
        pays(cost, false);
    }
    // The first sounds of a technique: the player's own for that moment, else the plugin's.
    let mut later = Vec::new();
    let beams = matches!(kind, F::GokuKamehameha | F::GokuSuperKamehameha | F::GokuInstantKamehameha);
    let began = match kind {
        _ if beams => moment("technique_start", form),
        F::GokuSpiritBomb => {
            later.push(due("spirit_bomb_line", form, now, 0));
            moment("technique_start", form)
        }
        // Its sounds are at their own moments.
        F::GokuTeleport if clip == TRANSMISSION => true,
        F::GokuTeleport => {
            later.push(due("vanish_line", form, now, 0));
            moment("vanish", form)
        }
        F::GokuKiai => moment("charged_shot_start", form),
        F::GokuKick => moment("swing_heavy", form),
        _ => false,
    };
    if began && beams {
        let its = beam_form(kind, form);
        later.extend([due(kame_roles(kind)[0], its, now, 183), due(kame_call(kind), its, now, 0)]);
    } else if !began && !sound.is_empty() {
        goku_sound(sound);
    }
    // The player kept whole while it runs and a while after, as SUKUNA's.
    let grace = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).take();
    if !larp_modmenu::god_mode() || grace.is_some_and(|g| g.1) {
        native(N_INVINCIBLE, &[c0, c1, 1]);
        *GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()) = Some((now + 30_000, true, false));
    }
    // Still while he charges (no step of the run carried into the stance).
    let held = !flying && (kame.is_some() || kind == F::GokuInstantKamehameha || matches!(kind, F::GokuKamehameha | F::GokuSuperKamehameha | F::GokuSpiritBomb | F::GokuTransform | F::GokuKiai | F::GokuKick));
    if held {
        ground::hold(c0, c1, "a technique");
    }
    native(N_SET_HEADING, &[c0, c1, heading_of(front).to_bits() as u64]);
    // His form's own gesture, where it has one (said by the phases), not the earlier clip.
    let clip = if kame.is_some() { "his own" } else { clip };
    tracing::info!(technique = ?kind, clip, found, form, to_form, "mod menu: GOKU");
    if kame.is_some() {
        rival::sees_a_beam();
    }
    *slot = Some(Goku { kind, began: now, last: now, from: p, front, view, done: 0, tick: now, hit: Vec::new(), bits: Vec::new(), balls: Vec::new(), beam: None, aim: None, to_form, kame, look, lean: 0.0, held, later });
}

/// The way his techniques go: at the one he is locked on to, else the way the view looks.
fn view_now(fallback: [f32; 3]) -> [f32; 3] {
    let at_him = fight::locked().and_then(|(_, p)| {
        let me = native(N_PLAYER_PED, &[0]).and_then(|r| position_of(r[0], r[1]))?;
        Some(norm3(sub3(p, me))).filter(|v| v.iter().all(|c| c.is_finite()))
    });
    at_him.unwrap_or_else(|| camera_now(fallback))
}

/// The way the view looks now (the camera through the reticle), else `fallback`.
fn camera_now(fallback: [f32; 3]) -> [f32; 3] {
    shown_view().map(|(_, (dx, dy, dz))| norm3([dx, dy, dz])).filter(|v| v.iter().all(|c| c.is_finite())).unwrap_or(fallback)
}

/// Where a ki ball leaves from: before the chest, by the hand that throws.
fn hand_point(t: &Goku, right: bool) -> [f32; 3] {
    let side = [t.front[1], -t.front[0], 0.0];
    add3(add3([t.from[0], t.from[1], t.from[2] + 0.35], t.front, 0.6), side, if right { 0.3 } else { -0.3 })
}

/// The ki ball's way: from `from` to the point the reticle shows (70 m on when it shows nothing).
fn aim_way(c0: u64, c1: u64, from: [f32; 3], view: [f32; 3]) -> [f32; 3] {
    let target = gojo_aim_point(c0, c1, 120.0).unwrap_or_else(|| {
        let cam = shown_view().map_or(from, |((x, y, z), _)| [x, y, z]);
        add3(cam, view, 70.0)
    });
    let way = norm3(sub3(target, from));
    if way.iter().all(|c| c.is_finite()) { way } else { view }
}

/// How long the first game's transformation gathers before its loop, and opens up after the change.
const TURN_START_MS: u64 = 1_000;
const TURN_END_MS: u64 = 980;

/// The clip of `form` for a part of its transformation, when it is there.
fn turned(form: usize, part: &str) -> Option<String> {
    let name = format!("gk_{}_{part}", larp_modmenu::forms::form(form)?.style);
    larp_modmenu::clips::clip(&name).map(|_| name)
}

fn turns(form: usize, part: &str, now: u64, looped: bool, fade: u64) -> bool {
    turned(form, part).is_some_and(|n| larp_modmenu::clips::play_phase(&n, now, now, larp_modmenu::clips::Phase { speed: 1.0, looped, fade, out: 250, planted: true }))
}

/// INSTANT TRANSMISSION on its own command is the first game's, the base form's, in every form (the player, 13/12): two
/// fingers to his brow, gone, there again, his guard. The same clip and the same moments as the panel's technique (the
/// moves' `teleport_gesture` and `vanish_end`, their frames at 60 a second); where it takes him stays this command's own.
const TRANSMISSION: &str = "gk_base_teleport_gesture";
/// He speaks, he leaves, he is there, his guard is over.
const TRANSMISSION_MS: [u64; 4] = [3 * 1000 / 60, 15 * 1000 / 60, 23 * 1000 / 60, 32 * 1000 / 60];

/// Whether his files have it.
fn transmission() -> bool {
    larp_modmenu::clips::clip(TRANSMISSION).is_some()
}

/// One pass of the technique running; whether it is over.
fn technique_step(t: &mut Goku, form: usize, c0: u64, c1: u64, now: u64) -> bool {
    let age = now.saturating_sub(t.began);
    let dt = now.saturating_sub(t.last).min(100) as f32 / 1000.0;
    let was = std::mem::replace(&mut t.last, now);
    if let Some(p) = position_of(c0, c1) {
        t.from = if t.held { ground::settle((c0, c1), p, dt) } else { p };
    }
    t.later.retain(|&(at, name)| {
        let due = now >= at;
        if due {
            sound_or(name, beam_form(t.kind, form), || match name.rsplit_once('_').map_or("", |n| n.1) {
                "cry" => goku_sound("dz_ha"),
                "beam" => goku_sfx("dz_dbzkame"),
                _ => {}
            });
        }
        !due
    });
    let ki = ki_colour(form);
    balls_step(t, c0, c1, now, dt);
    if let Some(kame) = t.kame.take() {
        return kame_step(t, kame, form, c0, c1, now, dt);
    }
    let looks = form_fx(form);
    let once = |t: &mut Goku, bit: u32, at: u64| -> bool {
        let due = age >= at && t.done & bit == 0;
        if due {
            t.done |= bit;
        }
        due
    };
    match t.kind {
        // KI BLAST: a ball of ki from the hand, 55 m a second at what the reticle shows.
        F::GokuKiBlast => {
            if once(t, 1, 210) {
                t.view = view_now(t.view);
                let from = hand_point(t, true);
                let way = aim_way(c0, c1, from, t.view);
                ki_blast_leaves(t, from, way, now, ki, &looks);
            }
            age >= 520
        }
        // KI BARRAGE: twelve balls, one every 110 ms from either hand in turn, a little spread.
        F::GokuKiBarrage => {
            // Ten balls, one every 200 ms, one arm then the other (the player, 12/12: "trop rapide", and the frames lost
            // to the twelve bursts); the burst of light at the hand on every other ball only, smaller.
            let n = (age / BARRAGE_EVERY).min(BARRAGE_BALLS) as u32;
            while t.done.count_ones() < n {
                let k = t.done.count_ones();
                t.done |= 1 << k;
                t.view = view_now(t.view);
                let right = k % 2 == 0;
                let from = hand_point(t, right);
                let spread = [(sukuna_random() - 0.5) * 0.08, (sukuna_random() - 0.5) * 0.08, (sukuna_random() - 0.5) * 0.05];
                let way = norm3(add3(aim_way(c0, c1, from, t.view), spread, 1.0));
                t.balls.push(Ball { at: from, way, speed: 60.0, radius: 0.28, colour: ki, born: now, life: 2_500, kind: 0, fx: looks.ball, fx_scale: 0.75, key: ball_key(), burst: looks.burst, thing: None, look: None });
                if k % 2 == 0 {
                    fx::play(looks.burst, Place::facing(from, way).scaled(0.09).slowed(0.04), now);
                }
                if k % 2 == 0 {
                    goku_clip("gk_dz_ki_blast", now, 2.4, false);
                }
                sound_or("ki_shot", form, || goku_sfx("dz_enrgb"));
            }
            age >= BARRAGE_BALLS * BARRAGE_EVERY + 300
        }
        // KIAI: a burst of ki all round, everyone within 14 m thrown away, cars too.
        F::GokuKiai => {
            if once(t, 1, 350) {
                let c = [t.from[0], t.from[1], t.from[2]];
                rival::blast(c, 14.0, 500.0, React::Launch, 16.0);
                for (h, p, vehicle) in gojo_targets(c0, c1, c, 14.0, 24) {
                    let away = norm3([p[0] - c[0], p[1] - c[1], 0.0]);
                    if vehicle {
                        gojo_throw(h.0, h.1, add3([0.0, 0.0, 5.0], away, 16.0));
                    } else {
                        gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 5.0], away, 14.0)));
                    }
                }
                sukuna_veil(&mut t.bits, [1.0, 0.97, 0.85], 0.8, false, now);
                // The mod's white burst of ki (S_S), the ground's ring (S_GR1), its stones and dust.
                fx::play("S_S", fx_at(c, 0.21, 0.05).strong(0.5), now);
                if let Some(g) = ground_below(c[0], c[1], c[2] + 1.0) {
                    let ground = [c[0], c[1], g + 0.05];
                    fx::play("S_GR1", fx_at(ground, 0.4, 0.1), now);
                    fx::play("goku_stone", fx_at(ground, 0.5, 0.3), now);
                    fx::play("goku_crush", fx_at(ground, 0.35, 0.3).strong(0.45), now);
                    fx::play("g_crack_fx", fx_at(ground, 0.6, 0.0), now);
                }
                sound_or("max_power", form, || goku_sfx("dz_groundsmash"));
            }
            age >= 1_200
        }
        // KAMEHAMEHA: "Ka... me... ha... me..." the ball growing in the cupped hands at his side, then "HA!" and the
        // beam along the view (it follows the camera while it lasts). SUPER: longer, wider. INSTANT: at the one ahead in
        // a blink, the beam point-blank.
        F::GokuKamehameha | F::GokuSuperKamehameha | F::GokuInstantKamehameha => {
            let (charge, fire, radius) = match t.kind {
                // As long as the cry: "kamehame..." (3 s), the SUPER's longer one (4.8 s).
                F::GokuSuperKamehameha => (4_600u64, 5_000u64, 2.2f32),
                F::GokuInstantKamehameha => (1_100, 2_800, 1.3),
                _ => (2_900, 3_600, 1.3),
            };
            let colour = kame_colour(form);
            if t.kind == F::GokuInstantKamehameha && once(t, 1 << 10, 0) {
                // At the one ahead in a blink: a metre and a half before it, facing it.
                let ahead = add3(t.from, t.front, 8.0);
                t.aim = gojo_targets(c0, c1, ahead, 30.0, 8).into_iter().find(|x| !x.2).map(|x| (x.0, x.1));
                if let Some((h, p)) = t.aim {
                    let way = norm3([p[0] - t.from[0], p[1] - t.from[1], 0.0]);
                    if way.iter().all(|c| c.is_finite()) {
                        let to = add3(p, way, -3.5);
                        fx::play("goku_tele", fx_at(t.from, 0.45, 0.1), now);
                        sound_or("vanish", form, || goku_sfx("dz_teleport"));
                        put_mover(c0, c1, to);
                        lock::frozen((h.0, h.1), true);
                        t.from = to;
                        t.front = way;
                        t.view = norm3(sub3(p, to));
                        SUKUNA_FRONT.store(heading_of(way).to_bits(), Ordering::Relaxed);
                        native(N_SET_HEADING, &[c0, c1, heading_of(way).to_bits() as u64]);
                        fx::play("goku_tele", fx_at(to, 0.45, 0.1), now);
                    }
                }
                fx::play("goku_tele", fx_at(t.from, 0.45, 0.1), now);
                kame_stage(0, 1_100, now);
                goku_sound("dz_kame");
            }
            let side = [t.front[1], -t.front[0], 0.0];
            if age < charge {
                // He turns with the camera while he charges (as GOJO's PURPLE), unless he is on someone.
                if t.aim.is_none()
                    && let Some((_, (dx, dy, _))) = shown_view()
                    && dx.abs() + dy.abs() > 0.05
                {
                    t.front = norm3([dx, dy, 0.0]);
                    SUKUNA_FRONT.store(heading_of(t.front).to_bits(), Ordering::Relaxed);
                    native(N_SET_HEADING, &[c0, c1, heading_of(t.front).to_bits() as u64]);
                }
                let k = age as f32 / charge as f32;
                // The ball of ki between his hands, where the drawing has them (the player, 12/12: the gesture first,
                // then the ball, growing as the hands draw apart); none while he brings them back.
                let g = kame_growth(k);
                let hands = match (joint_world(t.from, t.front, 6, now), joint_world(t.from, t.front, 9, now)) {
                    (Some(r), Some(l)) => [(r[0] + l[0]) * 0.5, (r[1] + l[1]) * 0.5, (r[2] + l[2]) * 0.5],
                    _ => add3(add3([t.from[0], t.from[1], t.from[2] + 0.1], t.front, -0.15), side, 0.45),
                };
                if g > 0.0 {
                    fx::hold(FX_CHARGE, looks.ball, Place::facing(hands, t.front).scaled(0.12 + 0.9 * g).slowed(0.02).carried(), now);
                    gojo_light(hands, beam_light(form), 2.0 + 6.0 * g, 3.0 + 6.0 * g);
                }
                if t.kind == F::GokuSuperKamehameha && now / 500 != now.saturating_sub(34) / 500 {
                    // The ground shaking under the charge: stones and dust rising round him.
                    let ground = [t.from[0], t.from[1], t.from[2] - 0.95];
                    fx::play("goku_stone", fx_at(ground, 0.4, 0.2), now);
                    fx::play("S_GR1", fx_at(ground, 0.3, 0.1), now);
                }
            }
            if once(t, 1, charge) {
                t.view = if let Some((_, p)) = t.aim { norm3(sub3(p, t.from)) } else { view_now(t.view) };
                let hands = add3([t.from[0], t.from[1], t.from[2] + 0.25], t.front, 0.8);
                t.beam = Some(Beam { from: hands, way: t.view, reach: 1.0, radius, blocked: false });
                // "HA!": the hands thrust forward (the mod's KAMEHAMEHA3M), the beam's roar.
                kame_stage(1, 0, now);
                let [_, cry, beam] = kame_roles(t.kind);
                t.later.extend([due(cry, form, now, 0), due(beam, form, now, 0)]);
                fx::release(FX_CHARGE);
                fx::play(looks.burst, Place::facing(hands, t.view).scaled(0.5).slowed(0.05), now);
                sukuna_veil(&mut t.bits, [0.7, 0.9, 1.0], 0.35, false, now);
                if let Some((h, _)) = t.aim {
                    lock::frozen((h.0, h.1), false);
                }
            }
            if age >= charge && age < charge + fire {
                // The beam follows the camera, slowly (the anime's push), from the hands.
                if t.aim.is_none()
                    && let Some(b) = t.beam.as_mut()
                {
                    let v = view_now(b.way);
                    b.way = norm3(add3(b.way, sub3(v, b.way), (dt * 2.5).min(1.0)));
                    let flat = [b.way[0], b.way[1], 0.0];
                    if len3(flat) > 0.1 {
                        t.front = norm3(flat);
                        SUKUNA_FRONT.store(heading_of(t.front).to_bits(), Ordering::Relaxed);
                    }
                    b.from = add3([t.from[0], t.from[1], t.from[2] + 0.25], t.front, 0.8);
                }
                beam_step(t, c0, c1, now, dt, colour);
                if let Some(b) = t.beam {
                    // The mod's beam head at the hands, its dome where it strikes.
                    fx::hold(FX_BEAM_HEAD, looks.kame_head, Place::facing(b.from, b.way).scaled(radius * 0.16).slowed(0.04).strong(0.45), now);
                    if b.blocked {
                        fx::hold(FX_BEAM_END, looks.kame_end, fx_at(add3(b.from, b.way, b.reach), radius * 0.1, 0.05).strong(0.6), now);
                    }
                }
            }
            if age >= charge + fire && t.beam.is_some() {
                // The beam's last burst where it ended.
                if let Some(b) = t.beam.take() {
                    let end = add3(b.from, b.way, b.reach);
                    if b.blocked {
                        gojo_boom_shaking(end, true, 0.6);
                        gojo_scorch(end, radius * 3.0);
                    }
                    fx::release(FX_BEAM_HEAD);
                    fx::release(FX_BEAM_END);
                    // The mod's dome of light where it ended (the SUPER's the FINAL one), fire and smoke.
                    let dome = if t.kind == F::GokuSuperKamehameha { looks.final_end } else { looks.kame_end };
                    fx::play(dome, fx_at(end, radius * 0.22, 0.05), now);
                    fx::play("KIKEYEXPLOSE1", fx_at(end, radius * 1.6, 0.4), now);
                    sound_or("explosion", form, || goku_sfx("dz_big_bang1"));
                }
                kame_stage(2, 0, now);
            }
            age >= charge + fire + 500
        }
        // SPIRIT BOMB: both hands raised, the energy of everything round gathered into a ball over him that swells to
        // seven metres; then thrown along the view, the place it lands blown away.
        F::GokuSpiritBomb => {
            const GATHER: u64 = 5_000;
            let colour = [0.55, 0.8, 1.0];
            // Bigger than before (the player, 12/12: "plus gros, plus puissant, une plus grosse zone"): 12 m across
            // over him, the blast 55 m round.
            let over = |t: &Goku, k: f32| [t.from[0], t.from[1], t.from[2] + 3.0 + 12.0 * k];
            if age < GATHER {
                let k = age as f32 / GATHER as f32;
                let centre = over(t, k);
                // The energy coming from all round: small lights drifting in.
                if sukuna_random() < 0.7 {
                    let a = sukuna_random() * std::f32::consts::TAU;
                    let r = 18.0 + sukuna_random() * 15.0;
                    let p = [centre[0] + a.cos() * r, centre[1] + a.sin() * r, centre[2] - 6.0 + sukuna_random() * 10.0];
                    let to = sub3(centre, p);
                    t.bits.push(SukunaBit { drift: [to[0] / 0.9, to[1] / 0.9, to[2] / 0.9], ..sbit("light2", p, 0.6, colour, 3.0, now, 900) });
                }
                // The mod's streaks of light rising to it from all round.
                fx::hold(FX_GATHER, "Spiritbomb1", fx_at([t.from[0], t.from[1], t.from[2] + 1.0], 0.6 + 0.8 * k, 0.6).strong(0.4), now);
                gojo_light(centre, (140, 200, 255), 10.0 + 25.0 * k, 6.0 + 10.0 * k);
                if once(t, 2, 2_400) {
                    goku_sound("dz_spirit_bomb1");
                }
            }
            if once(t, 1, GATHER) {
                t.view = view_now(t.view);
                let centre = over(t, 1.0);
                let target = gojo_aim_point(c0, c1, 200.0).unwrap_or_else(|| add3(t.from, t.view, 60.0));
                let way = norm3(sub3(target, centre));
                let way = if way.iter().all(|c| c.is_finite()) { way } else { t.view };
                t.balls.push(Ball { at: centre, way, speed: 22.0, radius: 12.0, colour, born: now, life: 8_000, kind: 1, fx: "Spiritbomb", fx_scale: 0.26, key: ball_key(), burst: "", thing: None, look: None });
                fx::release(FX_GATHER);
                fx::release(FX_CHARGE);
                // The throw: on the ground the arms brought down and forward, the legs still.
                larp_modmenu::clips::play_edited("gk_dz_goku_idlestance", now, 1.0, true, spirit_throw);
                sound_or("spirit_bomb_throw_line", form, || goku_sound("dz_spirit_bomb2"));
            }
            if age < GATHER {
                let k = age as f32 / GATHER as f32;
                t.balls.retain(|b| b.kind != 3);
                let radius = 0.5 + 11.5 * k;
                // The mod's SPIRIT BOMB sprite (a hundred metres in its file) at the ball's size.
                fx::hold(FX_CHARGE, "Spiritbomb", fx_at(over(t, k), radius * 0.022, 0.0), now);
                t.balls.push(Ball { at: over(t, k), way: [0.0; 3], speed: 0.0, radius, colour, born: now, life: 10_000, kind: 3, fx: "", fx_scale: 0.0, key: 0, burst: "", thing: None, look: None });
            } else {
                t.balls.retain(|b| b.kind != 3);
            }
            age >= GATHER + 800 && t.balls.is_empty()
        }
        // TRANSFORM: the power gathered (the ground cracking, sparks, lightning, the aura swelling), then the new form
        // in a flash and a shock wave that throws those near away. Each form its own cry.
        F::GokuTransform => {
            let to = t.to_form;
            let new = fighters::form(to);
            let long = new.long;
            // The Dragon Ball mod's show (aura, stones, lightning, flash, torn ground) is GOKU's and VEGETA's alone: the
            // others change form with their own movement, its effects and their own voice (the player, 18/12).
            let dbz = !fighters::of(to).unmixed();
            let change = if long { 3_200u64 } else { 1_700u64 };
            let colour = new.colour;
            if once(t, 8, TURN_START_MS) && age < change {
                turns(form, "transform_loop", now, true, 80);
            }
            if once(t, 4, 50) {
                // The DBALL Z mod's cries: SSJTRANSF, the long GTTRANS scream for the third and fourth, the power-up for the
                // god forms, MIGATTE's theme for Ultra Instinct (on the loop channel, it goes on after).
                if moment("transform_start", form) {
                    moment("transform_cry", form);
                } else if dbz {
                    match new.light {
                        _ if long && !new.always => goku_sound("dz_gttrans"),
                        Light::Gold => goku_sound("dz_ssjtransf"),
                        Light::God | Light::Blue => goku_sound("dz_powerup02"),
                        _ => goku_loop("sa_migatte", 0, now),
                    }
                }
            }
            if age < change {
                let k = age as f32 / change as f32;
                let mut a = std::mem::take(&mut t.bits);
                aura_step(&mut a, t.from, to, now, 0.6 + 1.2 * k);
                t.bits = a;
                if dbz && now / 450 != now.saturating_sub(34) / 450 {
                    // The ground breaking under the power: stones and dust rising.
                    let ground = [t.from[0], t.from[1], t.from[2] - 0.95];
                    fx::play("goku_stone", fx_at(ground, 0.35 + 0.3 * k, 0.2), now);
                    fx::play("S_GR1", fx_at(ground, 0.25 + 0.2 * k, 0.1), now);
                }
                let turn = cards::own(to).is_some();
                if turn {
                    cards::hold(cards::TURN, if matches!(new.key, "ssj" | "vssj") { "turn_ssj" } else { "turn" }, cards::Hold::Body, t.from, None, [0.0, 1.0, 0.0], 1.0, now);
                }
                if dbz && !turn && sukuna_random() < 0.35 {
                    let a = sukuna_random() * std::f32::consts::TAU;
                    let p = [t.from[0] + a.cos() * 0.6, t.from[1] + a.sin() * 0.6, t.from[2] + (sukuna_random() - 0.3) * 1.5];
                    t.bits.push(SukunaBit { roll: sukuna_random() * std::f32::consts::TAU, ..sbit("lightning6", p, 0.8, [1.0; 3], 4.0, now, 90) });
                }
                if dbz && !turn && sukuna_random() < 0.5 {
                    let a = sukuna_random() * std::f32::consts::TAU;
                    let r = 1.0 + sukuna_random() * 4.0;
                    let p = [t.from[0] + a.cos() * r, t.from[1] + a.sin() * r, t.from[2] - 0.9];
                    t.bits.push(SukunaBit { drift: [0.0, 0.0, 3.0 + 3.0 * k], ..sbit("sparkup4", p, 0.4, colour, 3.0, now, 700) });
                }
                gojo_light(t.from, (255, 230, 150), 6.0 + 10.0 * k, 4.0 + 10.0 * k);
            }
            if once(t, 1, change) {
                larp_modmenu::features::set_goku_form(to);
                turns(to, "transform_end", now, false, 100);
                let c = t.from;
                let turn = cards::own(to).is_some();
                if dbz {
                    sukuna_veil(&mut t.bits, [1.0, 1.0, 0.95], if turn { 0.4 } else { 1.4 }, false, now);
                }
                // The burst of the new form: the mod's white flash (S_S), its ring on the ground, the ground torn up.
                if turn {
                    cards::signal(cards::TURN, Event::Fire);
                    cards::signal(cards::TURN, Event::Stop);
                } else if dbz {
                    fx::play("S_S", fx_at(c, 0.24, 0.05).strong(0.5).tinted([colour[0].max(0.6), colour[1].max(0.6), colour[2].max(0.6)]), now);
                }
                if let Some(g) = ground_below(c[0], c[1], c[2] + 1.0).filter(|_| dbz) {
                    let ground = [c[0], c[1], g + 0.05];
                    fx::play("S_GR1", fx_at(ground, 0.6, 0.1), now);
                    fx::play("goku_crush", fx_at(ground, 0.42, 0.3).strong(0.45), now);
                    fx::play("goku_stone", fx_at(ground, 0.6, 0.3), now);
                    fx::play("g_crack_fx", fx_at(ground, 0.8, 0.0), now);
                }
                if moment("transform_done", to) {
                    moment("transform_line", to);
                } else if dbz {
                    goku_sfx("dz_groundsmash");
                }
                for (h, p, vehicle) in gojo_targets(c0, c1, c, 9.0, 16) {
                    let away = norm3([p[0] - c[0], p[1] - c[1], 0.0]);
                    if vehicle {
                        gojo_throw(h.0, h.1, add3([0.0, 0.0, 3.0], away, 10.0));
                    } else {
                        gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 4.0], away, 10.0)));
                    }
                }
                // The aura's hum after (Ultra Instinct's theme already plays).
                if dbz && !new.always && !larp_modmenu::sounds::wanted() {
                    goku_loop("dz_ssjaura", 4_300, now);
                }
                tracing::info!(form = to, name = new.name, "mod menu: GOKU, transformed");
            }
            age >= change + if turned(to, "transform_end").is_some() { TURN_END_MS } else { 700 }
        }
        // INSTANT TRANSMISSION: two fingers to his brow, gone; there in a blink, behind the one the reticle is on, else
        // where the view points (as GOJO's TELEPORT).
        F::GokuTeleport => {
            let bt3 = transmission();
            let [says, leaves, there, over] = if bt3 { TRANSMISSION_MS } else { [0, 380, 380, 800] };
            if bt3 && once(t, 4, says) {
                // His own words in this form, else the base form's.
                if !moment("teleport_line", form) {
                    moment("teleport_line", 0);
                }
            }
            if bt3 && once(t, 8, leaves) {
                fight::leaves(t.from, t.front, form, now);
                fight::out_of_sight(t.began + there);
            }
            if once(t, 1, there) {
                let from = t.from;
                let aimed = gojo_aim_point(c0, c1, 120.0)
                    .and_then(|a| gojo_targets(c0, c1, a, 3.0, 2).into_iter().find(|x| !x.2))
                    .map(|x| x.1);
                let to = match aimed {
                    Some(p) => {
                        let way = norm3([p[0] - from[0], p[1] - from[1], 0.0]);
                        let behind = add3(p, way, 1.6);
                        if way.iter().all(|c| c.is_finite()) {
                            t.front = way.map(|c| -c);
                            SUKUNA_FRONT.store(heading_of(t.front).to_bits(), Ordering::Relaxed);
                        }
                        behind
                    }
                    None => gojo_teleport_to(c0, c1, from),
                };
                if bt3 {
                    fight::out_of_sight(0);
                    fight::comes(form, to, t.front, now);
                } else {
                    // The mod's GOKU_TELE flicker where he leaves and where he comes.
                    for p in [from, to] {
                        fx::play("goku_tele", fx_at(p, 0.45, 0.1), now);
                    }
                    if !larp_modmenu::sounds::wanted() {
                        goku_sfx("dz_teleport2");
                    }
                }
                if FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).on {
                    FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).at = to;
                }
                put_mover(c0, c1, to);
                if aimed.is_some() {
                    native(N_SET_HEADING, &[c0, c1, heading_of(t.front).to_bits() as u64]);
                }
                // Back on his guard, his form's own, then whatever he does next.
                if bt3 {
                    let guard = turned(form, "guard").unwrap_or_else(|| "gk_base_guard".into());
                    larp_modmenu::clips::play_phase(&guard, now, now, larp_modmenu::clips::Phase { speed: 1.0, looped: true, fade: 50, out: 200, planted: true });
                }
                tracing::info!(?to, aimed = aimed.is_some(), bt3, "mod menu: GOKU, INSTANT TRANSMISSION");
            }
            if once(t, 2, over.saturating_sub(if bt3 { 0 } else { 150 })) {
                larp_modmenu::clips::stop(now);
            }
            age >= over
        }
        F::GokuKick => kick_step(t, form, c0, c1, now, was),
        // COMBO: at the one ahead in a blink, five blows (punches, a kick, the last one sending it flying).
        _ => {
            // The DBALL Z mod's fight clips and its blows' sounds: eight blows (the player, 12/12: "il faut améliorer le
            // combo"), jabs, a kick, the hammer kick that throws, then a ki blast after the one thrown.
            const BLOWS: [(u64, &str, &str); 8] = [
                (0, "gk_dz_goku_f1", "dz_golpe5"),
                (300, "gk_dz_pu_1", "punch_1"),
                (520, "gk_dz_pu_2", "punch_2"),
                (760, "gk_dz_goku_f2", "dz_golpe3"),
                (1_060, "gk_dz_straight_kick", "mpunch_1"),
                (1_320, "gk_dz_goku_f3", "dz_golpe5"),
                (1_700, "gk_dz_kick_3", "hPunch_1"),
                (2_050, "gk_dz_hammer_kick", "punch_final_1"),
            ];
            if once(t, 1 << 10, 0) {
                let ahead = add3(t.from, t.front, 2.5);
                t.aim = gojo_targets(c0, c1, ahead, 8.0, 6).into_iter().find(|x| !x.2).map(|x| (x.0, x.1));
                if let Some((h, p)) = t.aim {
                    let way = norm3([p[0] - t.from[0], p[1] - t.from[1], 0.0]);
                    if way.iter().all(|c| c.is_finite()) && len3(sub3(p, t.from)) > 1.6 {
                        let to = add3(p, way, -1.2);
                        put_mover(c0, c1, to);
                        t.from = to;
                        sound_or("vanish", form, || goku_sound("teleport"));
                    }
                    if way.iter().all(|c| c.is_finite()) {
                        t.front = way;
                        SUKUNA_FRONT.store(heading_of(way).to_bits(), Ordering::Relaxed);
                        native(N_SET_HEADING, &[c0, c1, heading_of(way).to_bits() as u64]);
                    }
                    lock::frozen((h.0, h.1), true);
                }
            }
            for (i, (at, clip, sound)) in BLOWS.iter().enumerate() {
                if once(t, 1 << i, *at) {
                    if i > 0 {
                        goku_clip(clip, now, 1.3, false);
                    }
                    sound_or(if i == BLOWS.len() - 1 { "hit_heavy" } else { "hit" }, form, || goku_sfx(sound));
                    if let Some((h, _)) = t.aim
                        && let Some(p) = position_of(h.0, h.1)
                    {
                        // Kept at arm's length of him, facing him (the clips' steps left out of the drawing).
                        let way = norm3([p[0] - t.from[0], p[1] - t.from[1], 0.0]);
                        // Turned to him only (moving him each blow made the camera jump 6 to 11 m: log of 12/12).
                        if way.iter().all(|c| c.is_finite()) && i > 0 && i < BLOWS.len() - 1 {
                            t.front = way;
                            SUKUNA_FRONT.store(heading_of(way).to_bits(), Ordering::Relaxed);
                        }
                        let c = [p[0], p[1], p[2] + 0.3];
                        // The mod's blow (PUNCH_* of his form) where it lands; its end burst on the last.
                        let last = i == BLOWS.len() - 1;
                        fx::play(if last { looks.punch_end } else { looks.punch }, Place::facing(c, t.front).scaled(if last { 0.5 } else { 0.4 }).slowed(0.1), now);
                        if i == BLOWS.len() - 1 {
                            lock::frozen((h.0, h.1), false);
                            gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 6.0], t.front, 20.0)));
                            sukuna_veil(&mut t.bits, [1.0, 1.0, 1.0], 0.3, false, now + 120);
                        }
                    }
                }
            }
            // After the one thrown: a ki blast from the right hand, as in the anime.
            if once(t, 1 << 12, 2_450)
                && let Some((h, _)) = t.aim
                && let Some(p) = position_of(h.0, h.1)
            {
                goku_clip("gk_dz_ki_blast", now, 1.4, false);
                let from = hand_point(t, true);
                let way = norm3(sub3([p[0], p[1], p[2] + 0.2], from));
                if way.iter().all(|c| c.is_finite()) {
                    t.balls.push(Ball { at: from, way, speed: 55.0, radius: 0.32, colour: ki, born: now, life: 2_000, kind: 0, fx: looks.ball, fx_scale: 0.8, key: ball_key(), burst: looks.burst, thing: None, look: None });
                    sound_or("ki_shot", form, || goku_sfx("dz_enrgb"));
                }
            }
            age >= 2_900
        }
    }
}

/// A technique ended: the player free again (unless he flies), the drawing the title's again, the protection given
/// back after the grace.
fn finish(t: &mut Goku, c0: u64, c1: u64, now: u64) {
    if let Some(g) = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        g.0 = now + GOJO_GRACE_MS;
    }
    let flying = FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).on;
    // Set down at his own spot (the player, 12/12: "des fois je suis bloqué en lévitation comme Sukuna").
    if !flying && !matches!(t.kind, F::GokuKiBlast | F::GokuKiBarrage) {
        ground::set_down(c0, c1, "technique end");
    }
    if let Some((h, _)) = t.aim {
        lock::frozen((h.0, h.1), false);
    }
    // Back to his guard, as the form has it; without one the title's own pose.
    if (!matches!(t.kind, F::GokuKiBlast | F::GokuKiBarrage) || flying) && !fight::guard(larp_modmenu::features::goku_form(), true, now) {
        larp_modmenu::clips::stop(now);
    }
    // What is left of its sprites goes on as the ambient ones.
    let mut a = AMBIENT.lock().unwrap_or_else(|e| e.into_inner());
    a.extend(t.bits.drain(..).filter(|b| now < b.born + b.life).take(60));
    tracing::info!(technique = ?t.kind, ms = now.saturating_sub(t.began), "mod menu: GOKU, done");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_takes_the_pose_of_the_way_he_flies() {
        let go = |ahead, side, up| Going { ahead, side, up, ..Default::default() };
        for (was, ms, g, pose) in [
            ("", 0, go(0.0, 0.0, 0.0), "hover"),
            ("hover", 900, Going { tired: true, ..go(0.0, 0.0, 0.0) }, "hover_tired"),
            ("hover", 900, Going { rises: true, ..Default::default() }, "ascend_start"),
            ("ascend_start", 100, go(0.0, 0.0, 1.0), "ascend_start"),
            ("ascend_start", 300, go(0.0, 0.0, 1.0), "ascend_loop"),
            ("ascend_loop", 900, go(0.0, 0.0, 2.0), "ascend_fast_loop"),
            ("hover", 900, go(0.0, 0.0, -1.0), "descend_loop"),
            ("hover", 900, Going { lands: true, ..Default::default() }, "descend_loop"),
            ("descend_loop", 900, go(0.0, 0.0, -2.0), "descend_start"),
            ("descend_start", 100, go(0.0, 0.0, -2.0), "descend_start"),
            ("descend_start", 300, go(0.0, 0.0, -2.0), "descend_fast_loop"),
            ("ascend_fast_loop", 900, go(0.0, 0.0, 0.0), "ascend_end"),
            ("ascend_end", 300, go(0.0, 0.0, 0.0), "hover"),
            ("descend_fast_loop", 900, go(0.0, 0.0, 0.0), "descend_end"),
            ("descend_end", 200, go(0.0, 0.0, 0.0), "hover"),
            ("hover", 900, go(1.0, 0.0, 0.0), "fly_start"),
            ("fly_start", 300, go(1.0, 0.0, 0.0), "fly_loop"),
            ("fly_loop", 900, Going { turning: 60.0, ..go(1.0, 0.0, 0.0) }, "fly_loop_left"),
            ("fly_loop_left", 900, Going { turning: 25.0, ..go(1.0, 0.0, 0.0) }, "fly_loop_left"),
            ("fly_loop_left", 900, Going { turning: 5.0, ..go(1.0, 0.0, 0.0) }, "fly_loop"),
            ("fly_loop", 900, go(2.0, 0.0, 0.0), "dash_loop"),
            ("dash_loop", 900, Going { turning: -60.0, ..go(2.0, 0.0, 0.0) }, "dash_loop_right"),
            ("hover", 900, Going { faces: true, ..go(1.0, 0.0, 0.0) }, "glide_ahead"),
            ("hover", 900, go(-1.0, 0.0, 0.0), "glide_back"),
            ("hover", 900, go(0.0, -1.0, 0.0), "glide_left"),
            ("hover", 900, go(0.0, 1.0, 0.0), "glide_right"),
        ] {
            assert_eq!(air_pose(was, ms, g), pose, "{was} {ms}");
            assert!(AIR.iter().any(|a| a.0 == pose), "{pose}");
        }
    }

    /// Every effect a form uses is one of the mod's files, when `LARP_GOKU_FX` names their folder.
    #[test]
    fn every_form_effect_is_a_file_of_the_mod() {
        let Some(dir) = std::env::var_os("LARP_GOKU_FX") else { return };
        let names: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path().file_stem().unwrap().to_string_lossy().to_ascii_lowercase()).collect();
        for form in 0..fighters::FORMS.len() {
            let f = form_fx(form);
            for n in [f.aura, f.flames, f.ball, f.burst, f.punch, f.punch_end, f.fly, f.kame_head, f.kame_end, f.final_end] {
                assert!(n.is_empty() || names.contains(&n.to_ascii_lowercase()), "form {form}: {n}");
            }
        }
        for n in ["goku_crush", "goku_stone", "g_crack_fx", "S_S", "S_GR1", "KIKEYEXPLOSE1", "goku_tele", "speed", "Spiritbomb", "Spiritbomb1", "big_bang", "big_bang1"] {
            assert!(names.contains(&n.to_ascii_lowercase()), "{n}");
        }
    }
}
