//! LOCAL (GOKU, 12/12/2026, docs/custom/BT3_REFERENCE.md): his blows and his ki shots, run by the combat runtime
//! (ViceSoulsRuntime.dll, `larp_modmenu::remote`) on the moveset of his form (`larp_modmenu::forms`). The runtime says
//! which clip plays, when a ball leaves, who is hit and how hard; here is what only the title can tell or do: where he
//! and the others are, the walls, the damage, the bodies that fall, the effects. And his guard, kept until he moves.
//! Without the runtime or the forms' files nothing here runs, and the plugin's own KI BLAST, BARRAGE and COMBO do.
use super::*;
use larp_modmenu::remote::{self, Body, DODGE, FLY, KI, LOCK, React, STRIKE, Said, Target, VOLLEY, why};
use larp_modmenu::vfx::Event;
use larp_modmenu::{battle, clips, controls, features, fighters, forms, hud};

type Handle = (u64, u64);

/// How long one struck stands held by a blow (the next of a combo lands before).
const HELD_MS: u64 = 450;
/// The longest a technique binds someone, in seconds.
const BOUND_MOST_S: f32 = 6.0;
/// The fastest the title's bodies are thrown, metres a second.
const THROWN_MOST: f32 = 30.0;
/// Over the ground by more than this, he ends a scene flying.
pub(super) const HIGH: f32 = 1.5;
/// The guard comes back by itself when he stands still, this long after his last blow.
const FIGHT_LASTS_MS: u64 = 10_000;
/// The guard is left as soon as his body really moves this fast (metres a second), whatever makes it move, and comes
/// back only once it has stood still, slower than the second, for this long (the player, 12/12: he slid along the ground
/// in his guard while the title walked him).
const GUARD_LEFT_AT: f32 = 0.5;
const GUARD_STILL: f32 = 0.2;
const GUARD_BACK_MS: u64 = 400;
/// How fast the guard gives way to the title's walk.
const GUARD_OUT_MS: u64 = 120;

/// Where he was over the last moments: how fast his body really goes.
#[derive(Default)]
struct Track(std::collections::VecDeque<(u64, [f32; 3])>);

impl Track {
    const fn new() -> Track {
        Track(std::collections::VecDeque::new())
    }

    /// He is at `p`; metres a second over the last tenth of a second (the title moves him once a frame, the passes come
    /// several times in one).
    fn speed(&mut self, p: [f32; 3], now: u64) -> f32 {
        if self.0.back().is_some_and(|l| len3(sub3(p, l.1)) > 3.0 || now.saturating_sub(l.0) > 400 || now < l.0) {
            self.0.clear();
        }
        self.0.push_back((now, p));
        while self.0.len() > 2 && now - self.0[1].0 >= 100 {
            self.0.pop_front();
        }
        let first = self.0[0];
        let ms = now - first.0;
        if ms < 30 { 0.0 } else { len3(sub3(p, first.1)) * 1000.0 / ms as f32 }
    }

    /// How fast he goes up over the same moments (after [`Track::speed`]).
    fn rise(&self) -> f32 {
        let (Some(a), Some(b)) = (self.0.front(), self.0.back()) else { return 0.0 };
        let ms = b.0 - a.0;
        if ms < 30 { 0.0 } else { (b.1[2] - a.1[2]) * 1000.0 / ms as f32 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stance {
    Keep,
    Leave,
    Enter,
}

/// His guard, shown or not: left at once when he asks to move or does, back once he has stood still long enough.
/// `still`: since when he stands still; `back`: for how long before it comes back.
fn stance(shown: bool, wants: bool, speed: f32, still: &mut u64, back: u64, now: u64) -> Stance {
    if wants || speed > GUARD_STILL {
        *still = now;
    }
    if shown {
        if wants || speed > GUARD_LEFT_AT { Stance::Leave } else { Stance::Keep }
    } else if now.saturating_sub(*still) >= back {
        Stance::Enter
    } else {
        Stance::Keep
    }
}

/// TEMPORARY (the player's ask, 12/12): what moves him up, said five times a second while he fights and a little after.
/// `LARP_GOKU_TRACE=0`: not said.
fn traced() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_GOKU_TRACE").map_or(true, |v| v.trim() != "0"))
}

/// Someone he fights: the points left of his life, his health as first seen.
struct Foe {
    h: Handle,
    left: f32,
    whole: i32,
}

struct Fight {
    /// The one what he does is for: told to the runtime as long as it is there, however far or however many stand nearer.
    meant: Option<Handle>,
    /// The movesets given to the runtime: their style, whether it took them (their number: the index and one).
    sets: Vec<(String, bool)>,
    busy: bool,
    charge: f32,
    /// He recharges his ki; the most health seen of him (his life's gauge).
    recharging: bool,
    whole: f32,
    /// His health at the last pass.
    health: f32,
    /// How much ki he has (0 to 1; whole without the runtime), his powered-up mode.
    ki: f32,
    /// What of it his aura shows (0 to 1), as of when.
    glow: f32,
    glowed: u64,
    powered: bool,
    /// Where he is held while he fights, his way.
    at: [f32; 3],
    front: [f32; 3],
    view: [f32; 3],
    last: u64,
    balls: Vec<Ball>,
    landed: Vec<(u32, [f32; 3])>,
    /// Struck bodies standing still, until when; bodies to throw once they have let go.
    held: Vec<(Handle, u64)>,
    thrown: Vec<(Handle, [f32; 3], u64)>,
    foes: Vec<Foe>,
    /// The guard: shown, since when he stands still, when he last fought.
    guard: bool,
    still: u64,
    fought: u64,
    track: Track,
    /// What is drawn of his jumps, his falls and his landings, with a body of the first game's.
    gait: gait::Gait,
    /// His own run, for one who has it.
    run: gait::Run,
    /// For the trace: his height over the ground when he was taken, what the ground has put him up or down since, the clip.
    began: Option<f32>,
    lifted: f32,
    clip: String,
    said: u64,
    /// The blows of the clip playing that have met nobody yet: when each is over (the clip's ms), whether it is a heavy one.
    swings: Vec<(f32, bool)>,
    /// His own handle.
    me: Handle,
    /// The body a scene of his technique holds; that technique's own effect, with how its clips begin.
    carried: Option<hold::Held>,
    /// A scene held a body since he was taken.
    scene: bool,
    effect: Option<cards::Worn>,
    /// His feet met the ground in the air's dash at this pass; how far his body is turned up or down (radians).
    touched: bool,
    tilt: f32,
    /// How fast he turns in a dash, to his left (degrees a second), and the side his clip leans to (1 left, 2 right).
    turning: f32,
    bent: u8,
    /// The scene that runs: its middle and its ahead; the ball the one it holds has in his hands; since when it has him
    /// out of sight.
    origin: Option<([f32; 3], [f32; 3])>,
    grip: Option<Grip>,
    away: Option<u64>,
    /// His guard is up: what reaches him reaches it. He lies thrown down; when he asked to be up before his time.
    open: bool,
    down: bool,
    /// His fast flight has begun (`goes_fast`); which way its stick was last pushed, and when (`fast_way`).
    fast: bool,
    way: Option<([f32; 2], u64)>,
    /// In a fight against another (`rival`): how he was thrown at the last pass, where the one his scene holds is, what
    /// is left of the life the runtime counts for him (0 to 1).
    hurled: remote::Thrown,
    prey: Option<[f32; 3]>,
    life: Option<f32>,
}

/// The ball a scene has its victim hold off, then swallow him.
pub(super) struct Grip {
    effect: String,
    /// Where he was last, and since when it has him.
    at: [f32; 3],
    bursts: Option<u64>,
}

/// From his middle to that of SUPER SPIRIT BOMB held off: its edge, as seen, is eight metres from its middle, at his hands;
/// the scene has GOKU twelve metres away, at its other side. How long it takes to him once it swallows him.
const HELD_OFF: f32 = 7.8;
const SWALLOWS_MS: f32 = 350.0;

impl Grip {
    pub(super) fn new(effect: &str, at: [f32; 3]) -> Grip {
        Grip { effect: effect.to_owned(), at, bursts: None }
    }

    /// The mark `event` of the moveset for the ball shown under `key`; whether it is still there.
    pub(super) fn told(&mut self, event: &str, key: u64, now: u64) -> bool {
        if event == "bursts" {
            self.bursts = Some(now);
            cards::signal(key, Event::Touch);
            cards::signal(key, Event::Land);
            return true;
        }
        cards::signal(key, Event::Stop);
        cards::release(key);
        false
    }

    /// Shown at this pass: between `him`, who holds it off, and `me`, who pushes it.
    pub(super) fn shows(&mut self, key: u64, him: Option<[f32; 3]>, me: [f32; 3], now: u64) {
        self.at = him.unwrap_or(self.at);
        let way = norm3(sub3(me, self.at));
        let off = HELD_OFF * (1.0 - self.bursts.map_or(0.0, |s| now.saturating_sub(s) as f32 / SWALLOWS_MS).min(1.0));
        cards::hold_from(key, &self.effect, Event::Fire, add3(self.at, way, off), way.map(|c| -c), 1.0, now);
    }
}

/// The dragon of DRAGON FIST, as the last pass has it, and when that was; whether he is out of sight.
static MORPH: std::sync::Mutex<Option<(larp_modmenu::morphs::Morph, u64)>> = std::sync::Mutex::new(None);
static GONE: AtomicU64 = AtomicU64::new(0);
/// Until when a technique of his own (INSTANT TRANSMISSION) has him out of sight: it ends by itself.
static AWAY: AtomicU64 = AtomicU64::new(0);

/// Out of sight until `until` (0: seen again).
pub(super) fn out_of_sight(until: u64) {
    AWAY.store(until, Ordering::Relaxed);
}

/// What the scene shows with him, for the drawing of this pass.
pub(in crate::modgame) fn morphs_now() -> Vec<larp_modmenu::morphs::Morph> {
    let now = waypoint_clock();
    let his = MORPH.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|m| now.saturating_sub(m.1) < 250).map(|m| m.0.clone());
    his.into_iter().chain(rival::morph(now)).collect()
}

/// A scene has him out of sight now.
pub(in crate::modgame) fn gone() -> bool {
    let (at, now) = (GONE.load(Ordering::Relaxed), waypoint_clock());
    at != 0 && now.saturating_sub(at) < 250 || now < AWAY.load(Ordering::Relaxed)
}

static FIGHT: std::sync::Mutex<Fight> = std::sync::Mutex::new(Fight {
    meant: None,
    sets: Vec::new(),
    busy: false,
    charge: 0.0,
    recharging: false,
    whole: 1.0,
    health: 0.0,
    ki: 1.0,
    glow: AT_REST,
    glowed: 0,
    powered: false,
    at: [0.0; 3],
    front: [0.0, 1.0, 0.0],
    view: [0.0, 1.0, 0.0],
    last: 0,
    balls: Vec::new(),
    landed: Vec::new(),
    held: Vec::new(),
    thrown: Vec::new(),
    foes: Vec::new(),
    guard: false,
    still: 0,
    fought: 0,
    track: Track::new(),
    gait: gait::Gait::new(),
    run: gait::Run::new(),
    began: None,
    lifted: 0.0,
    clip: String::new(),
    said: 0,
    swings: Vec::new(),
    me: (0, 0),
    carried: None,
    scene: false,
    effect: None,
    touched: false,
    tilt: 0.0,
    turning: 0.0,
    bent: 0,
    open: false,
    down: false,
    fast: false,
    way: None,
    hurled: remote::Thrown::No,
    prey: None,
    life: None,
    origin: None,
    grip: None,
    away: None,
});

/// Who he is locked on to, where he was at the last pass, and when that was (ms). Apart from [`FIGHT`]: the techniques aim by it.
static LOCKED: std::sync::Mutex<Option<(Handle, [f32; 3])>> = std::sync::Mutex::new(None);

pub(super) fn locked() -> Option<(Handle, [f32; 3])> {
    *LOCKED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The technique the runtime leaves to the adapter (it can be done: the runtime looked), for the pass after.
static WANTED: std::sync::Mutex<Option<F>> = std::sync::Mutex::new(None);

pub(super) fn wanted() -> Option<F> {
    WANTED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The adapter's own techniques by the names the movesets give them.
fn hosted(name: &str) -> Option<F> {
    Some(match name {
        "kame" => F::GokuKamehameha,
        "superkame" => F::GokuSuperKamehameha,
        "instant" => F::GokuInstantKamehameha,
        "spirit_bomb" => F::GokuSpiritBomb,
        "kiai" => F::GokuKiai,
        _ => return None,
    })
}

/// The camera brought round to keep the one he is locked on to before him: gently, only when he is far from the middle of
/// the picture, and left alone while the player turns it himself or plays with the mouse. Where it looks now is `view`.
fn follow((c0, c1): Handle, at: [f32; 3], foe: [f32; 3], view: [f32; 3], dt: f32) {
    if controls::CAMERA.get() != 0 || !controls::by_pad() || controls::looks_about() {
        return;
    }
    let Some(yaw) = turned(heading_of(view), heading_of(sub3(foe, at)), dt) else { return };
    let pitch = view[2].clamp(-1.0, 1.0).asin().to_degrees();
    gojo_cam_yaw(c0, c1, yaw, pitch);
}

/// The way `now` (degrees) a step of `dt` nearer to `to`; nothing within a few degrees.
fn turned(now: f32, to: f32, dt: f32) -> Option<f32> {
    let off = (to - now + 540.0).rem_euclid(360.0) - 180.0;
    const LEAST: f32 = 9.0;
    if !off.is_finite() || off.abs() <= LEAST {
        return None;
    }
    let past = off - LEAST.copysign(off);
    Some(now + (past * (1.0 - (-4.5 * dt).exp())).clamp(-240.0 * dt, 240.0 * dt))
}

/// Whether a blow or a shot of his runs.
pub(super) fn busy() -> bool {
    FIGHT.lock().unwrap_or_else(|e| e.into_inner()).busy
}

/// His ki or his life is low: he stands bent, out of breath.
pub(super) fn tired() -> bool {
    TIRED.load(Ordering::Relaxed)
}

static TIRED: AtomicBool = AtomicBool::new(false);
/// Under this much of his ki or his life (ours: the game's own limits were not found).
const TIRED_AT: f32 = 0.15;
/// What his aura shows of a ki that nothing costs, at rest: under the half from which the first game lights it.
const AT_REST: f32 = 0.4;

/// The pose he stands in: his guard, or that of one with no strength left when his form has it.
fn standing_clip(f: &forms::Form) -> String {
    Some(format!("gk_{}_idle_tired", f.style)).filter(|n| tired() && clips::clip(n).is_some()).unwrap_or_else(|| f.guard.clone())
}

/// His charge now (0 to 1), for the aura.
pub(super) fn charge() -> f32 {
    FIGHT.lock().unwrap_or_else(|e| e.into_inner()).charge
}

/// Whether he dashes now (his clip): the aura drawn out behind him.
pub(super) fn dashing() -> bool {
    let f = FIGHT.lock().unwrap_or_else(|e| e.into_inner());
    f.busy && moves_of(&f.clip).is_some_and(|m| m.starts_with("dash_start") || m.starts_with("dash_loop") || m.starts_with("homing"))
}

/// For the panel: the dash he is in.
fn dashes(f: &Fight) -> Option<&'static str> {
    let m = moves_of(&f.clip).filter(|_| f.busy)?;
    if m.starts_with("homing") { Some("DRAGON DASH") } else if f.fast && m.starts_with("dash") { Some("FAST FLIGHT") } else { m.starts_with("dash").then_some("DASH") }
}

/// Whether his fast flight, asked `ms` ago, goes on with this clip: in it at once or as soon as what he is in lets him, then
/// for as long as the runtime has him fly so (its shots are of it): a blow, his guard, a wall, no more ki end it.
fn goes_fast(busy: bool, clip: Option<&str>, ms: u64, flew: &mut bool) -> Result<(), &'static str> {
    let flies = busy && clip.is_some_and(|m| ["dash_start", "dash_loop", "dash_brake", "dash_ki"].iter().any(|n| m.starts_with(n)) && !m.starts_with("dash_kick"));
    *flew |= flies;
    if flies || !*flew && ms < FAST_WAITS_MS {
        return Ok(());
    }
    Err(if !*flew { "never begun" } else { "something else" })
}

/// How long it may wait for a blow to end.
const FAST_WAITS_MS: u64 = 900;

/// The stick of his fast flight (the player, 13/12: "je relâche le stick, il s'arrête"): which way he goes, whole however
/// little it is pushed; None once it has been let go for [`STICK_LETS_GO_MS`]: crossing its middle from one side to the
/// other is not letting go. `last`: the way and when it was last pushed.
fn fast_way(stick: [f32; 2], last: &mut Option<([f32; 2], u64)>, now: u64) -> Option<[f32; 2]> {
    let push = stick[0].hypot(stick[1]);
    let least = if last.is_some() { STICK_STAYS } else { STICK_BEGINS };
    if push >= least {
        *last = Some((stick.map(|c| c / push), now));
    }
    last.filter(|l| now.saturating_sub(l.1) < STICK_LETS_GO_MS).map(|l| l.0)
}

/// A worn stick rests as far as a fifth of its way: pushed past the first, let go under the second.
const STICK_BEGINS: f32 = 0.4;
const STICK_STAYS: f32 = 0.28;
const STICK_LETS_GO_MS: u64 = 90;

/// Looking this little up or down, a dash in the air is level; looking up past the second, one on the ground takes off
/// (the sines of 7 and 13 degrees).
const LEVEL: f32 = 0.122;
const RISES: f32 = 0.225;

/// The way a dash goes in the air for a view along `view`.
fn dash_way(view: [f32; 3]) -> [f32; 3] {
    let v = norm3(view);
    if !v.iter().all(|c| c.is_finite()) {
        return view;
    }
    let z = if v[2].abs() <= LEVEL { 0.0 } else { (v[2] - LEVEL.copysign(v[2])) / (1.0 - LEVEL) };
    let flat = norm3([v[0], v[1], 0.0]);
    if !flat.iter().all(|c| c.is_finite()) {
        return v;
    }
    let k = (1.0 - z * z).max(0.0).sqrt();
    [flat[0] * k, flat[1] * k, z]
}

/// Whether a dash on the ground takes off: the view up and the stick not against it, or the one he goes for (`to`, from
/// him) well over him.
fn takes_off(view: [f32; 3], stick: [f32; 2], to: Option<[f32; 3]>) -> bool {
    if let Some(d) = to {
        return d[2] > 1.6 && d[2] > 0.2 * d[0].hypot(d[1]);
    }
    let pushed = stick[0].hypot(stick[1]) >= 0.4;
    norm3(view)[2] * if pushed { stick[1] / stick[0].hypot(stick[1]) } else { 1.0 } > RISES
}

/// What a clip of his forms is of: `gk_<style>_<move>`.
pub(super) fn moves_of(clip: &str) -> Option<&str> {
    clip.strip_prefix("gk_")?.split_once('_').map(|x| x.1)
}

/// For the aura: his ki (0 to 1), whether he recharges it, whether he is powered up.
pub(super) fn gauge() -> (f32, bool, bool) {
    let f = FIGHT.lock().unwrap_or_else(|e| e.into_inner());
    (f.glow, f.recharging, f.powered)
}

/// The runtime's mark of its own helpers (`VS_HELPER_BODY`): a target whose number carries it is never one of the host's.
const HELPER_BIT: u64 = 1 << 63;

/// A target's number for the runtime. The first word of a handle is drawn again at each launch of the title and is the same
/// for all of its entities: when its top bit was set, every number carried the helpers' mark and the runtime took nobody for
/// a target (the player, 18/12: no lock, every technique "NO TARGET", a launch out of two since 14/12).
fn id_of(h: Handle) -> u64 {
    ((h.0 ^ h.1.rotate_left(32)) & !HELPER_BIT).max(1)
}

pub(super) fn yes(n: usize, h: Handle) -> bool {
    native(n, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF != 0)
}

/// The body let fall for `least` to `most` milliseconds.
pub(super) fn fall(h: Handle, least: i32, most: i32) -> bool {
    #[repr(C, align(16))]
    struct Params([u8; 128]);
    let mut p = Params([0; 128]);
    // Its kind ("script"), the least and the most time, its mode (the one that goes with "script").
    for (at, v) in [(0, 0xE7A8_CDF1u32), (4, least as u32), (8, most as u32), (12, 0xAEF7_95DB)] {
        p.0[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    native(N_RAGDOLL, &[h.0, h.1, p.0.as_mut_ptr() as u64]).is_some_and(|r| r[0] & 0xFF != 0)
}

/// How a blow of `react` sends a body along `way` (flat) at `push` metres a second.
fn thrown_at(react: React, way: [f32; 3], push: f32) -> [f32; 3] {
    let p = push.min(THROWN_MOST);
    match react {
        React::Stagger => add3([0.0, 0.0, 1.5], way, p.max(3.0)),
        React::Launch => add3([0.0, 0.0, 2.0 + 0.15 * p], way, p),
        React::Lift => add3([0.0, 0.0, (4.0 + 0.5 * p).min(18.0)], way, 0.2 * p),
        React::Slam => add3([0.0, 0.0, 1.0], way, 0.5 * p),
        React::Bind | React::None => [0.0; 3],
    }
}

/// The way out of the wall he is right at, if there is one: what he runs on, for who can.
pub(super) fn wall_at(c: Handle, at: [f32; 3], front: [f32; 3]) -> [f32; 3] {
    const REACH: f32 = 0.9;
    let flat = norm3([front[0], front[1], 0.0]);
    if !flat.iter().all(|v| v.is_finite()) {
        return [0.0; 3];
    }
    gojo_probe_of(hold::SOLID, c, at, add3(at, flat, REACH)).map(|h| h.1).filter(|n| n[2].abs() < 0.4 && n[0].hypot(n[1]) > 0.5).unwrap_or([0.0; 3])
}

/// The middle of a hand's palm as drawn, in the world.
fn palm_world(at: [f32; 3], front: [f32; 3], right: bool, now: u64) -> Option<[f32; 3]> {
    let d = clips::drawn(now)?;
    let (p, _) = clips::palm(&d.pose, right)?;
    let side = [front[1], -front[0], 0.0];
    Some(add3(add3([at[0], at[1], at[2] + p[2]], side, p[0] - d.pose[0][0]), front, p[1] - d.pose[0][1]))
}

/// The dragon of DRAGON FIST at this moment of a clip of `form`'s, for a scene that began at `origin`.
pub(super) fn dragon(form: usize, clip: &str, origin: Option<([f32; 3], [f32; 3])>, ms: f32) -> Option<larp_modmenu::morphs::Morph> {
    let step = clip.rsplit_once("_dragon_step").and_then(|(_, n)| n.parse::<u32>().ok())?;
    let which = match form {
        3 => larp_modmenu::morphs::DRAGON_SSJ3,
        4 => larp_modmenu::morphs::DRAGON_SSJ4,
        _ => return None,
    };
    let (at, way) = origin?;
    Some(larp_modmenu::morphs::Morph { which, step, time_s: ms / 1000.0, rows: larp_modmenu::morphs::upright(at, (way[0], way[1])), strength: 1.0 })
}

impl Fight {
    /// The runtime's number of `form`'s moveset, given to it the first time.
    fn set(&mut self, form: &forms::Form) -> Option<u32> {
        if let Some(i) = self.sets.iter().position(|s| s.0 == form.style) {
            return self.sets[i].1.then_some(i as u32 + 1);
        }
        let set = self.sets.len() as u32 + 1;
        let taken = match std::fs::read_to_string(&form.moves) {
            Ok(text) => remote::load(set, &text),
            Err(err) => {
                tracing::warn!(path = %form.moves.display(), %err, "mod menu: GOKU, moveset not read");
                false
            }
        };
        tracing::info!(style = form.style, set, taken, "mod menu: GOKU, moveset");
        clips::preload(format!("gk_{}_", form.style));
        self.sets.push((form.style.clone(), taken));
        taken.then_some(set)
    }

    /// Someone hit: his points taken, held or thrown, dead when none is left.
    #[allow(clippy::too_many_arguments)]
    fn hurt(&mut self, h: Handle, damage: f32, push: f32, react: React, way: [f32; 3], shot: bool, (c0, c1): Handle, now: u64) {
        if react == React::Bind {
            // Nothing of his life: he cannot move until it is over, or until the next blow.
            if self.carried.as_ref().is_none_or(|k| k.h != h) {
                lock::frozen((h.0, h.1), true);
                self.held.retain(|x| x.0 != h);
                self.held.push((h, now + (push.clamp(0.0, BOUND_MOST_S) * 1000.0) as u64));
                tracing::info!(seconds = push, "mod menu: GOKU, bound");
            }
            return;
        }
        let points = forms::all().map_or(3_000.0, |f| f.npc_points);
        let i = self.foes.iter().position(|f| f.h == h).unwrap_or_else(|| {
            if self.foes.len() >= 64 {
                self.foes.remove(0);
            }
            let whole = native(N_HEALTH, &[h.0, h.1]).map_or(100, |r| r[0] as u32 as i32);
            self.foes.push(Foe { h, left: points, whole });
            self.foes.len() - 1
        });
        let foe = &mut self.foes[i];
        foe.left -= damage;
        let left = foe.left;
        // What burns him takes his life and nothing else: he goes on with what he does, unless it was the last of it.
        if react == React::None && left > 0.0 && self.carried.as_ref().is_none_or(|k| k.h != h) {
            let whole = foe.whole;
            self.wounds(h, damage, whole);
            return;
        }
        // Held by a sequence he lives until its last blow, whatever the blows before it come to (a passer-by has a
        // hundredth of a fighter's life): each is counted, none is paid yet.
        if matches!(react, React::Stagger | React::None)
            && let Some(k) = self.carried.as_mut().filter(|k| k.h == h)
        {
            k.owed += damage;
            tracing::info!(damage, left, owed = k.owed, "mod menu: GOKU, hit, in a sequence");
            return;
        }
        // The one that sends him off: his own again first, then what it all comes to at once.
        let damage = damage + self.frees(h, "its last blow", now);
        let foe = &self.foes[i];
        let (left, whole) = (foe.left, foe.whole);
        let flat = norm3([way[0], way[1], 0.0]);
        let flat = if flat.iter().all(|c| c.is_finite()) { flat } else { self.front };
        self.held.retain(|x| x.0 != h);
        tracing::info!(damage, left, push, ?react, shot, "mod menu: GOKU, hit");
        if left <= 0.0 {
            tracing::info!("mod menu: GOKU, hit, killed");
            lock::frozen((h.0, h.1), false);
            self.foes.remove(i);
            gojo_kill_throw(h, c0, c1, Some(thrown_at(if matches!(react, React::Stagger | React::None) { React::Launch } else { react }, flat, push.max(if react == React::None { 2.0 } else { 12.0 }))));
            return;
        }
        self.wounds(h, damage, whole);
        if react == React::Stagger && !shot {
            lock::frozen((h.0, h.1), true);
            self.held.push((h, now + HELD_MS));
        } else {
            lock::frozen((h.0, h.1), false);
            let (least, most) = if react == React::Stagger { (500, 1_500) } else { (1_200, 3_500) };
            let fell = fall(h, least, most);
            tracing::info!(fell, "mod menu: GOKU, let fall");
            self.thrown.push((h, thrown_at(react, flat, push), now + 300));
        }
    }

    /// The body a sequence of two holds, where it has him now: his from here ([`hold`]), until a way out below.
    fn carry(&mut self, h: Handle, p: [f32; 3], to: [f32; 3], cut: bool, now: u64) {
        if self.carried.as_ref().is_none_or(|k| k.h != h) {
            self.drops("another one", now);
            self.held.retain(|x| x.0 != h);
            self.thrown.retain(|x| x.0 != h);
            (self.carried, self.scene) = (Some(hold::Held::take(h, p, self.at, now)), true);
        }
        if let Some(k) = &mut self.carried {
            k.wants(to, cut, now);
        }
    }

    /// `h` given back to the title if a sequence has him; what he was dealt in it, to be paid now.
    fn frees(&mut self, h: Handle, why: &'static str, now: u64) -> f32 {
        self.carried.take_if(|k| k.h == h).map_or(0.0, |k| k.let_go(why, now).1)
    }

    /// The sequence is over without its last blow (broken off, he is gone, another form, SKIN GOKU off): the one it holds
    /// is given back, and what he was dealt until then is paid, once: dead of it, or hurt by it, falling as he was going.
    fn drops(&mut self, why: &'static str, now: u64) {
        let Some(k) = self.carried.take() else { return };
        let (h, owed, speed) = k.let_go(why, now);
        if owed <= 0.0 || position_of(h.0, h.1).is_none() {
            return;
        }
        let Some(i) = self.foes.iter().position(|f| f.h == h) else { return };
        let (left, whole) = (self.foes[i].left, self.foes[i].whole);
        let speed = speed.map(|c| c.clamp(-THROWN_MOST, THROWN_MOST));
        if left <= 0.0 {
            self.foes.remove(i);
            gojo_kill_throw(h, self.me.0, self.me.1, Some(speed));
            return;
        }
        self.wounds(h, owed, whole);
        self.thrown.push((h, speed, now));
    }

    /// The title's own damage for `damage` points of ours, the same share of his health: his pain, the wound, the others
    /// who see it.
    fn wounds(&self, h: Handle, damage: f32, whole: i32) {
        let points = forms::all().map_or(3_000.0, |f| f.npc_points);
        let hands = native(N_UNARMED_WEAPON, &[self.me.0, self.me.1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
        let share = ((whole as f32 * damage / points) as i32).max(1);
        if native(N_HEALTH, &[h.0, h.1]).is_some_and(|r| r[0] as u32 as i32 > share) {
            native(N_DAMAGE_PED, &[h.0, h.1, share as u64, 0, 0, 0, hands, 0]);
        }
    }

    /// The bodies held let go in time, those that fell thrown.
    fn bodies(&mut self, now: u64, all: bool) {
        self.held.retain(|&(h, until)| {
            let keep = now < until && !all;
            if !keep {
                lock::frozen((h.0, h.1), false);
            }
            keep
        });
        self.thrown.retain(|&(h, v, until)| {
            let go = all || now >= until || yes(N_IS_RAGDOLL, h);
            if go {
                gojo_throw(h.0, h.1, v);
            }
            !go
        });
    }

    /// His body taken for a blow or a shot: held where he stands, whole while it lasts.
    fn take(&mut self, at: [f32; 3], flying: bool, (c0, c1): Handle, now: u64) {
        (self.busy, self.guard, self.at) = (true, false, at);
        (self.began, self.lifted) = (if flying { None } else { ground::ground((c0, c1), at).map(|g| at[2] - g) }, 0.0);
        features::set_fighting(true);
        if !flying {
            ground::hold(c0, c1, "a fight");
        }
        let grace = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).take();
        if !larp_modmenu::god_mode() || grace.is_some_and(|g| g.1) {
            native(N_INVINCIBLE, &[c0, c1, 1]);
            *GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()) = Some((now + 30_000, true, false));
        }
    }

    /// His body given back (`kept`: to a technique that has it already).
    fn give_back(&mut self, flying: bool, kept: bool, (c0, c1): Handle, now: u64) {
        (self.busy, self.charge, self.fought, self.open) = (false, 0.0, now, false);
        features::set_fighting(false);
        fx::release(FX_CHARGE);
        if let Some(g) = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            g.0 = now + GOJO_GRACE_MS;
        }
        if !flying && !kept {
            ground::set_down(c0, c1, "fight end");
            if let (Some(was), Some(p)) = (self.began, position_of(c0, c1))
                && let Some(g) = ground::ground((c0, c1), p)
            {
                // Over where he stood before: what the player saw on 12/12 (0.13 m more at each end).
                let higher = p[2] - g - was;
                tracing::info!(was, now = p[2] - g, higher, lifted = self.lifted, "mod menu: GOKU, height over the ground after a fight");
            }
        }
    }

    /// His guard up or down (`open`): up, the title's blows reach him, for the runtime to say what becomes of them.
    fn opens(&mut self, open: bool, (c0, c1): Handle) {
        if open != self.open && !larp_modmenu::god_mode() && GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|g| g.1) {
            native(N_INVINCIBLE, &[c0, c1, u64::from(!open)]);
        }
        self.open = open;
    }

    /// What a scene showed with him, all of it over.
    fn scene_over(&mut self) {
        (self.origin, self.away) = (None, None);
        GONE.store(0, Ordering::Relaxed);
        *MORPH.lock().unwrap_or_else(|e| e.into_inner()) = None;
        features::show_form(None);
        if self.grip.take().is_some() {
            cards::signal(cards::GRIP, Event::Stop);
            cards::release(cards::GRIP);
        }
    }

    /// Where the one a scene holds is.
    fn prey_at(&self) -> Option<[f32; 3]> {
        self.carried.as_ref().and_then(|k| position_of(k.h.0, k.h.1)).or(self.prey)
    }

    /// What a scene shows with him at this pass: the dragon at the step and the moment of his clip, the ball in the hands
    /// of the one he holds.
    fn scene_shows(&mut self, form: usize, clip_ms: f32, away: bool, now: u64) {
        *MORPH.lock().unwrap_or_else(|e| e.into_inner()) = dragon(form, &self.clip, self.origin, clip_ms).map(|m| (m, now));
        // A cut from a place of the scene to another has him away for a frame: not seen as such.
        self.away = if away { Some(self.away.unwrap_or(now)) } else { None };
        GONE.store(if self.away.is_some_and(|s| self.origin.is_none() || now.saturating_sub(s) > 60) { now } else { 0 }, Ordering::Relaxed);
        let me = self.at;
        let him = self.prey_at();
        if let Some(g) = &mut self.grip {
            g.shows(cards::GRIP, him, me, now);
        }
    }

    /// Everything of the fight let go, whatever it was doing: for each way out that is not its own end (the runtime or the
    /// moveset gone, his place unknown, SKIN GOKU off).
    fn leave(&mut self, flying: bool, kept: bool, c: Handle, now: u64) {
        self.drops("broken off", now);
        self.bodies(now, true);
        for b in std::mem::take(&mut self.balls) {
            fx::release(b.key);
            cards::signal(card_of(&b), Event::Stop);
            cards::release(card_of(&b));
        }
        if std::mem::take(&mut self.recharging) {
            cards::release(cards::RECHARGE);
        }
        charge_quiet();
        self.scene_over();
        stand::clear(0);
        called::clear(0);
        doubles::clear(0);
        marks::clear(0);
        things::clear(0);
        stop::ends(now);
        shots::back();
        cards::release(cards::SHOT);
        cards::release(cards::TECHNIQUE);
        (self.scene, self.effect, self.prey) = (false, None, None);
        self.swings.clear();
        if self.busy {
            self.give_back(flying, kept, c, now);
            clips::stop(now);
        }
        self.runs_no_more(now);
    }

    /// Something else has him: his own run is let go if it is still what is drawn.
    fn runs_no_more(&mut self, now: u64) {
        if self.run.forget() && clips::showing() && gait::may_run() {
            clips::stop_in(now, GUARD_OUT_MS);
        }
    }

    /// He moves by `velocity` for `dt` (`flying`: his height with it): stopped by the walls; on foot level, his feet on the ground (found again at each
    /// pass: where he was put before is never added to), and down to it when he was taken in the air.
    fn run(&mut self, velocity: [f32; 3], dt: f32, flying: bool, (c0, c1): Handle) {
        // In a scene he goes where it has him: the walls alone stop him, not the one it holds, whom its blows touch.
        let scene = self.origin.is_some();
        let kinds = if scene { hold::SOLID } else { u32::MAX as u64 };
        let free = |from, to| clear(kinds, (c0, c1), from, to);
        let to = if flying {
            // Put where he is at every pass, still or not: what holds him up there may fail (a script that ends).
            if len3(velocity) < 0.01 {
                ground::place(c0, c1, self.at);
                return;
            }
            let mut to = add3(self.at, velocity, dt);
            let in_flight = features::goku_flying();
            if in_flight && !scene {
                to = glide((c0, c1), self.at, to);
            }
            if let Some(g) = ground::ground_from((c0, c1), self.at, to) {
                let least = g + ground::stand() + if in_flight && !scene { FLIGHT_LEAST } else { 0.0 };
                self.touched = in_flight && !scene && velocity[2] < -0.5 && to[2] <= least;
                to[2] = to[2].max(least);
            }
            if scene || !in_flight {
                to = up_to(kinds, (c0, c1), self.at, to);
            }
            if in_flight {
                FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).at = to;
            }
            to
        } else {
            let solid = |from, to| clear(hold::SOLID, (c0, c1), from, to);
            ground::goes(self.at, velocity, dt, ground::stand(), |p| ground::ground((c0, c1), p), free, solid, 0)
        };
        if flying || len3(sub3(to, self.at)) > 0.0005 {
            self.lifted += to[2] - self.at[2];
            self.at = to;
            ground::place(c0, c1, to);
        }
    }

    /// A dash that turns: its clip for that side takes the place of the straight one (the game mixes the two by the angle).
    fn bends(&mut self, was: [f32; 3], dt_ms: u64, now: u64) {
        let dashes = ["_dash_loop", "_dash_start", "_dash_ki"].iter().any(|n| self.clip.ends_with(n));
        if !dashes || dt_ms == 0 {
            self.turning = 0.0;
            return;
        }
        let turned = (heading_of(self.front) - heading_of(was) + 540.0).rem_euclid(360.0) - 180.0;
        let dt = dt_ms as f32 / 1000.0;
        self.turning += ((turned / dt).clamp(-360.0, 360.0) - self.turning) * (dt * 8.0).min(1.0);
        let least = if self.bent == 0 { 50.0 } else { 20.0 };
        let side = if self.turning > least { 1 } else if self.turning < -least { 2 } else { 0 };
        if side != self.bent {
            let name = format!("{}{}", self.clip, ["", "_left", "_right"][usize::from(side)]);
            // (Asked only where it is: the Storm figures have no side of a dash's start, and each try was a warning in the log.)
            if (side == 0 || clips::there(&name)) && clips::play_phase(&name, now, now, clips::Phase { speed: 1.0, looped: self.clip.ends_with("_loop"), fade: 220, out: 200, planted: true }) {
                self.bent = side;
            }
        }
    }

    /// At `to` at once, behind someone: nearer to him if a wall stands there, his feet on the ground; where he is.
    fn blink(&mut self, to: [f32; 3], flying: bool, (c0, c1): Handle) -> [f32; 3] {
        let from = self.at;
        let mut to = to;
        let way = norm3(sub3(to, from));
        // From over the one he goes behind: what is past him is what matters, not what stands between.
        if way.iter().all(|c| c.is_finite())
            && let Some((hit, _)) = gojo_probe_of(hold::SOLID, (c0, c1), add3(to, way, -1.2), add3(to, way, 0.4))
        {
            to = add3(hit, way, -0.4);
        }
        if let Some(g) = ground::ground_from((c0, c1), from, to) {
            let stands = g + ground::stand();
            to[2] = if features::goku_flying() && self.origin.is_none() { to[2].max(stands + FLIGHT_LEAST) } else if flying { to[2].max(stands) } else { stands };
        }
        if features::goku_flying() {
            FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).at = to;
        }
        self.at = to;
        ground::place(c0, c1, to);
        to
    }

    /// TEMPORARY: the trace's line.
    fn trace(&mut self, c: Handle, p: [f32; 3], velocity: [f32; 3], speed: f32, flying: bool, now: u64) {
        if !traced() || now.saturating_sub(self.said) < 200 || !self.busy && now.saturating_sub(self.fought) > 2_000 {
            return;
        }
        self.said = now;
        let floor = ground::ground(c, p);
        let pelvis = clips::drawn(now).map(|d| p[2] + d.pose[0][2]);
        tracing::info!(
            ped = ?p,
            ?floor,
            over = floor.map(|g| p[2] - g),
            stand = ground::stand(),
            ?pelvis,
            held_at = self.busy.then_some(self.at[2]),
            off = self.busy.then(|| p[2] - self.at[2]),
            lifted = self.lifted,
            ?velocity,
            speed,
            flying,
            guard = self.guard,
            clip = %self.clip,
            "mod menu: GOKU, trace"
        );
    }

    /// What he has left, for the gauges; his recharge seen and heard while it lasts.
    fn tank(&mut self, tank: remote::Tank, seen: hud::Seen, form: usize, at: [f32; 3], c: Handle, now: u64) {
        let health = native(N_HEALTH, &[c.0, c.1]).map_or(0.0, |r| (r[0] as u32 as i32).max(0) as f32);
        self.whole = self.whole.max(health);
        (self.ki, self.powered) = (if tank.energy_most > 0.0 && !features::ki_free() { (tank.energy / tank.energy_most).clamp(0.0, 1.0) } else { 1.0 }, tank.powered);
        let least = TIRED_AT * if tired() { 1.4 } else { 1.0 };
        TIRED.store(self.ki < least || health > 0.0 && health / self.whole < least, Ordering::Relaxed);
        // What his aura shows of it: the energy he has gathered, not that nothing costs him any: unlimited, it grows as he
        // recharges and goes back by itself to what he has at rest (the player, 12/12).
        let secs = now.saturating_sub(std::mem::replace(&mut self.glowed, now)).min(200) as f32 / 1000.0;
        self.glow = if !features::ki_free() {
            self.ki
        } else if tank.recharging {
            (self.glow + 0.35 * secs).min(1.0)
        } else if tank.powered {
            self.glow.max(0.8)
        } else {
            (self.glow - 0.2 * secs).max(AT_REST)
        };
        hud::set(hud::Gauges { life: self.life.unwrap_or(health / self.whole), tank, free: features::ki_free() }, seen);
        if tank.recharging != self.recharging {
            self.recharging = tank.recharging;
            // As in the first game he can be hurt while he gathers his ki (whole again once he does something else).
            if !larp_modmenu::god_mode() && GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|g| g.1) {
                native(N_INVINCIBLE, &[c.0, c.1, u64::from(!tank.recharging)]);
            }
            if tank.recharging {
                if moment("charge_start", form) {
                    moment("charge_cry", form);
                } else {
                    goku_sfx("auraBlast");
                }
                charge_heard(form);
            } else {
                charge_quiet();
                cards::release(cards::RECHARGE);
            }
            tracing::info!(on = tank.recharging, ki = tank.energy, stocks = tank.stocks, power = tank.power, "mod menu: GOKU, recharge");
        }
        if tank.recharging {
            // The aura grows with what he has (`aura_step`), the light with it, the ground under him gives way.
            let k = (tank.energy / tank.energy_most.max(1.0)).clamp(0.0, 1.0);
            self.charge = 1.2 + 0.8 * k + tank.power;
            let k = self.glow;
            gojo_light(at, lit_by(form), 4.0 + 6.0 * k, (4.0 + 6.0 * k) * larp_modmenu::prefs::aura());
            if let Some(own) = cards::own(form) {
                cards::hold(cards::RECHARGE, &format!("{own}_charge"), cards::Hold::Body, at, None, [0.0, 1.0, 0.0], 1.0, now);
                // Full: what the file keeps for that moment, as he goes on to his powered-up mode.
                if k >= 1.0 {
                    cards::signal(cards::RECHARGE, Event::Fire);
                }
            }
            // The stones and the dust are the Dragon Ball mod's: GOKU's and VEGETA's alone (the player, 18/12).
            if now / 450 != now.saturating_sub(17) / 450 && !features::goku_flying() && !fighters::of(form).unmixed() {
                let ground = [at[0], at[1], at[2] - 0.95];
                fx::play("goku_stone", fx_at(ground, 0.3 + 0.2 * k, 0.2), now);
                fx::play("S_GR1", fx_at(ground, 0.2 + 0.15 * k, 0.1), now);
            }
        }
    }

    fn ball(&mut self, number: u32) -> Option<Ball> {
        let i = self.balls.iter().position(|b| b.key == FX_BALLS + 8_192 + u64::from(number))?;
        let b = self.balls.remove(i);
        fx::release(b.key);
        cards::signal(card_of(&b), Event::Stop);
        cards::release(card_of(&b));
        Some(b)
    }
}

/// A mark of what he does (docs/custom/BT3_TECHNIQUES.md): a sound of the list, a moment of one of the file's effects on
/// his body, an impact on the one he strikes.
/// The lines of someone who vanishes, or comes back, at `p`: the first game's black ones, else INSTANT TRANSMISSION's
/// flicker.
pub(super) fn lines(form: usize, p: [f32; 3], way: [f32; 3], now: u64) {
    // (The Dragon Ball games' lines are GOKU's and VEGETA's: the others have their own, or none; the player, 18/12.)
    if cards::its(form, "vanish", p, way, 0.6) || fighters::of(form).unmixed() {
    } else if cards::there("vanish") {
        cards::burst("vanish", Event::Start, p, way, 1.0, 0.4);
    } else {
        fx::play("goku_tele", fx_at(p, 0.45, 0.1), now);
    }
}

/// As [`lines`], where he comes back.
pub(super) fn comes(form: usize, p: [f32; 3], way: [f32; 3], now: u64) {
    if !cards::its(form, "appear", p, way, 0.6) {
        lines(form, p, way, now);
    }
}

/// What is heard and seen of a Stand that comes or goes.
pub(super) fn stand_seen(seen: Option<stand::Seen>, who: usize, form: usize, now: u64) {
    let (at, role) = match seen {
        None => return,
        Some(stand::Seen::Comes(at)) => (at, "stand_comes"),
        Some(stand::Seen::Goes(at)) => (at, "stand_goes"),
    };
    if who == 0 {
        moment(role, form);
    } else {
        sound::its_moment(role, form);
    }
    let shown = cards::its(form, role, at, [0.0, 1.0, 0.0], 0.8);
    if role == "stand_comes" && !shown {
        fx::play("S_S", fx_at(at, 0.12, 0.0).strong(0.35), now);
        gojo_light(at, (190, 120, 255), 4.0, 6.0);
    }
}

/// He leaves where he stands: the lines and the sound of it, a technique's and the runtime's alike.
pub(super) fn leaves(at: [f32; 3], way: [f32; 3], form: usize, now: u64) {
    if !curse::gone(form, at, now) {
        lines(form, at, way, now);
    }
    sound_or("vanish", form, || goku_sfx("dz_teleport2"));
}

fn cue(f: &mut Fight, name: &str, form: usize, at: [f32; 3], way: [f32; 3], c: Handle, now: u64) {
    let mut words = name.split(' ');
    match (words.next(), words.next(), words.next()) {
        (Some("sound"), Some(role), None) => {
            if role == "vanish" && !curse::gone(form, at, now) {
                lines(form, at, way, now);
            }
            sound_or(role, form, || {
                if role == "vanish" {
                    goku_sfx("dz_teleport2");
                }
            });
        }
        // A sound of a technique heard for as long as it lasts, `hum <its role> <the technique's key>` (SASUKE's Chidori).
        (Some("hum"), Some(role), Some(key)) => {
            if let Some(it) = forms::form(form) {
                hum(role, form, &format!("gk_{}_{key}", it.style));
            }
        }
        // One of another form's, lent to this one (casts.toml, `instead`): its sounds are that one's.
        (Some("sound"), Some(role), Some(whose)) => {
            moment(role, forms::named(whose).unwrap_or(form));
        }
        (Some("gone"), None, None) => leaves(at, way, form, now),
        // Those of a technique that is his to do himself (the runtime's when a pilot does it).
        (Some("moment"), Some(role), None) => {
            moment(role, form);
        }
        (Some("fx"), Some(effect), Some(event)) if cards::own(form).is_some() => {
            // Held once it has begun, as long as its gesture goes on.
            let beam = words.next() == Some("beam");
            f.effect = cards::Worn::told(f.effect.take(), cards::TECHNIQUE, (effect, event, beam), &f.clip, at, way, f.prey_at(), now);
            if let Some(colour) = lent(effect, form) {
                cards::tint(cards::TECHNIQUE, colour);
            }
        }
        // The ball he threw, in the hands of the one the scene holds; it swallows him; it is gone.
        (Some("ball"), Some(effect), Some(event)) if cards::own(form).is_some() => match event {
            "held" => f.grip = Some(Grip::new(effect, at)),
            _ => f.grip = f.grip.take().and_then(|mut g| g.told(event, cards::GRIP, now).then_some(g)),
        },
        (Some("ball"), ..) => {}
        // His look for the length of the scene.
        (Some("stand"), Some(how), None) => {
            stand::call(0, match how {
                "call" => Some(true),
                "dismiss" => Some(false),
                _ => None,
            });
        }
        // What stands where he was: said before he goes.
        (Some("leaves"), Some(thing), None) => {
            lines(form, at, way, now);
            if !things::leaves(form, thing, at, way, now) {
                tracing::warn!(thing, "mod menu: GOKU, nothing of his to leave behind");
            }
        }
        (Some("form"), Some(key), None) => {
            let to = forms::named(key);
            features::show_form(to);
            if to.is_some() && cards::own(form).is_some() {
                cards::on_body("turn_ssj", 0, at, 1.2);
            }
        }
        (Some("fx"), ..) => {}
        // Time stands still for a scene of his (ROAD ROLLER), until it says it goes on or for so long.
        (Some("time"), Some("stops"), Some(seconds)) => {
            stop::begins(0, position_of(c.0, c.1).unwrap_or(at), seconds.parse().unwrap_or(0.0), true, now);
            cards::its(form, "time_wind", at, way, 1.0);
        }
        (Some("time"), Some("goes"), Some("on")) => {
            stop::ends(now);
        }
        // The end of his ultimate: on the one he did it to, or where he stands.
        (Some("great"), None, None) => {
            let on = f.prey_at().unwrap_or(at);
            // A form with no radius of its own (forms.toml `blast`) still explodes there.
            if !great::goes_off(on, great::of(form), form, c, now) {
                blast(on, 2.2, || moment("explosion_big", form), now);
            }
        }
        (Some("blast"), Some(size), None) => blast(f.prey_at().unwrap_or(at), size.parse().unwrap_or(1.0), || moment("explosion_big", form), now),
        // Where it strikes, the source's own burst of it, as large as said (SASUKE's Chidori: lightning, `3sskeff1_cdr_hit00`,
        // the player, 18/12: "Éclat électrique"); the explosion where his character has none.
        (Some("burst"), Some(look), Some(size)) => {
            let on = f.prey_at().unwrap_or(at);
            let size = size.parse().unwrap_or(1.0);
            if cards::sized(form, look, [on[0], on[1], on[2] + 0.25], way, size, 0.8) {
                gojo_boom_shaking(on, true, 0.1);
            } else {
                blast(on, size, || moment("explosion_big", form), now);
            }
        }
        (Some("impact"), Some(how), quiet) => {
            let heavy = how == "heavy";
            let on = f.prey_at().map_or_else(|| add3(at, way, 1.0), |p| stand::meets(1, p));
            let on = [on[0], on[1], on[2] + 0.25];
            if cards::its(form, if heavy { "hit2" } else { "hit1" }, on, way, 0.6) {
            } else if cards::own(form).is_some() {
                cards::burst("hit6", Event::Start, on, way, if heavy { 1.5 } else { 1.0 }, 0.5);
            } else {
                fx::play(form_fx(form).punch, Place::facing(on, way).scaled(0.5).slowed(0.1), now);
            }
            // `quiet`: the scene has its own sounds, whole.
            if quiet.is_none() {
                sound_or(if heavy { "hit_heavy" } else { "hit" }, form, || goku_sfx(if heavy { "hPunch_1" } else { "punch_1" }));
            }
        }
        _ => tracing::warn!(name, "mod menu: GOKU, a mark of the moveset nobody knows"),
    }
}

/// The way the title has his character face (degrees): by its shoulders and hips, the heading the title gives staying where it
/// was while he runs (the player, 13/12: his Stand kept the place it had come at and was before him once he had turned).
fn faces(c: Handle, now: u64) -> Option<f32> {
    gojo_skeleton_heading(now).or_else(|| native(N_HEADING, &[c.0, c.1]).map(|r| f32::from_bits(r[0] as u32))).filter(|h| h.is_finite())
}

/// What is drawn over the title's turned to `to` (degrees) by a `share` of what is left, the shorter way.
fn turns_to(to: f32, share: f32) {
    let from = f32::from_bits(SUKUNA_FRONT.load(Ordering::Relaxed));
    let off = (to - from + 540.0).rem_euclid(360.0) - 180.0;
    if off.is_finite() && off.abs() > 2.0 {
        SUKUNA_FRONT.store((from + off * share.min(1.0)).to_bits(), Ordering::Relaxed);
    }
}

fn way_of(heading: f32) -> [f32; 3] {
    let (s, c) = heading.to_radians().sin_cos();
    [-s, c, 0.0]
}

/// The way he is seen to face: his own movement's while one is drawn over the title's.
fn seen_facing(c: Handle, now: u64) -> Option<[f32; 3]> {
    Some(f32::from_bits(SUKUNA_FRONT.load(Ordering::Relaxed))).filter(|h| h.is_finite()).or_else(|| faces(c, now)).map(way_of)
}

/// The colour of `form`'s ki when `effect` is another form's whose light is not his.
pub(super) fn lent(effect: &str, form: usize) -> Option<[f32; 3]> {
    let whose = forms::named(effect.split('_').next()?)?;
    (whose != form && fighters::form(whose).light != fighters::form(form).light).then(|| ki_colour(form))
}

/// Something big goes off there: the fire, the stones, the mark on the ground.
pub(super) fn blast(at: [f32; 3], size: f32, heard: impl FnOnce() -> bool, now: u64) {
    fx::play("KIKEYEXPLOSE1", fx_at(at, size, 0.35), now);
    fx::play("goku_stone", fx_at(at, 0.35 * size, 0.3), now);
    fx::play("goku_crush", fx_at(at, 0.3 * size, 0.4).strong(0.45), now);
    gojo_boom_shaking(at, true, 0.2);
    gojo_scorch(at, 2.0 * size);
    if !heard() {
        goku_sfx("dz_big_bang");
    }
}

/// A body sent off meets a wall or the ground, where `clip` has it: what flies off there, how it is heard. `front`: the way
/// it looks.
pub(super) fn crashes(clip: &str, at: [f32; 3], front: [f32; 3], now: u64) -> Option<&'static str> {
    let flat = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let under = [at[0], at[1], at[2] - 0.95];
    match clip {
        "wall_crash" | "wall_crash_back" => {
            // The wall is behind it, or before it when it went face first: cracked, the stones thrown back.
            let off = if clip == "wall_crash" { front } else { front.map(|v| -v) };
            let wall = add3([at[0], at[1], at[2] + 0.2], off, -0.3);
            let on = |scale: f32, slow: f32| Place { axes: [[off[1], -off[0], 0.0], [0.0, 0.0, 1.0], off], ..fx_at(wall, scale, slow) };
            fx::play("g_crack_fx", on(0.4, 0.0), now);
            fx::play("goku_stone", on(0.35, 0.3), now);
            fx::play("goku_crush", on(0.24, 0.25).strong(0.45), now);
            Some("landing_heavy")
        }
        n if n.starts_with("ground_crush") => {
            fx::play("g_crack_fx", Place { axes: flat, ..fx_at(under, 0.5, 0.0) }, now);
            fx::play("goku_stone", fx_at(under, 0.35, 0.3), now);
            fx::play("goku_crush", fx_at(under, 0.24, 0.25).strong(0.45), now);
            Some("landing_heavy")
        }
        n if n.starts_with("ground_bounce") || n.starts_with("ground_hit") => {
            fx::play("goku_crush", fx_at(under, 0.2, 0.25).strong(0.35), now);
            Some("landing")
        }
        _ => None,
    }
}

/// Whether nothing of `kinds` stands between `from` and a little past `to`.
pub(super) fn clear(kinds: u64, c: Handle, from: [f32; 3], to: [f32; 3]) -> bool {
    let (far, way) = (len3(sub3(to, from)), norm3(sub3(to, from)));
    gojo_probe_of(kinds, c, from, add3(to, way, 0.4)).is_none_or(|(hit, _)| len3(sub3(hit, from)) >= far + 0.35)
}

/// As far as a body goes from `from` to `to`: up to what stands in its way (`kinds`), no further.
pub(super) fn up_to(kinds: u64, c: Handle, from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    let (far, way) = (len3(sub3(to, from)), norm3(sub3(to, from)));
    match gojo_probe_of(kinds, c, from, add3(to, way, 0.4)) {
        Some((hit, _)) if len3(sub3(hit, from)) < far + 0.35 => add3(from, way, (len3(sub3(hit, from)) - 0.35).max(0.0)),
        _ => to,
    }
}

/// Whether `clip` is a blow that sends off, by its name: those of who guards or falls end the same way (`ground_hit` had him
/// shout as if he struck each time he fell: the player's session of 17/12, sixteen of sixteen).
pub(super) fn gives(clip: &str) -> bool {
    clip.ends_with("_hit") && !clip.starts_with("guard_") && !clip.starts_with("ground_")
}

/// What a gesture is heard as, from its first frame (its marks have the rest).
pub(super) fn heard(clip: &str) -> Option<&'static str> {
    Some(match clip {
        "guard_mid_hit" | "guard_high_hit" | "guard_low_hit" | "deflect_a" | "deflect_b" => "guarded",
        "guard_crush" | "deflect_last" => "guarded_heavy",
        "recover_back" | "get_up_back" | "roll_back_left" | "roll_back_right" => "recover",
        "pursuit_start" => "flight_fast",
        n if n.starts_with("hurt_") => "hurt_cry",
        n if n.starts_with("stagger_") => "hurt_heavy_cry",
        _ => return None,
    })
}

/// The sign over the one he is locked on to: a point over his head, three fainter ones turning round his shoulders. In the
/// scene: what stands before him hides it.
fn mark(p: [f32; 3], now: u64, orbs: &mut Vec<[f32; ORB_FLOATS]>) {
    let secs = (now % 1_000_000) as f32 / 1000.0;
    const RED: [f32; 3] = [1.0, 0.3, 0.2];
    orbs.push(glow([p[0], p[1], p[2] + 1.18 + 0.03 * (secs * 4.0).sin()], 0.07, RED, 1.5, secs));
    for k in 0..3 {
        let a = secs * 2.2 + k as f32 * std::f32::consts::TAU / 3.0;
        orbs.push(glow([p[0] + 0.52 * a.cos(), p[1] + 0.52 * a.sin(), p[2] + 0.35], 0.035, RED, 1.0, secs));
    }
}

/// The file's balls are of one size; the plugin's grow with their charge.
pub(super) fn ball_size(scale: f32) -> f32 {
    (0.6 + 0.4 * scale).clamp(0.8, 1.4)
}

/// The key of a ball's layered effect.
fn card_of(b: &Ball) -> u64 {
    cards::BALLS + b.key
}

/// The ball of SUPER SPIRIT BOMB (`Ball::kind`), and how far it throws the cars (the bodies are the moveset's).
pub(super) const BOMB: u8 = 9;
const BOMB_REACH: f32 = 9.0;

/// A shot's scale and the radius it is drawn with, by its name in the movesets.
pub(super) fn shot_size(shot: &str) -> (f32, f32) {
    match shot {
        "charged_1" => (1.0, 0.42),
        "charged_2" => (1.35, 0.55),
        "charged_3" => (1.8, 0.75),
        // The volley's.
        "tech2" => (1.1, 0.5),
        _ => (0.75, 0.3),
    }
}

/// What a blow that met someone is heard as.
pub(super) fn hit_role(react: React, form: usize, clip: &str) -> &'static str {
    // Who fights with a Stand holds whom its barrages meet: those are blows too, each heard. So do all who are no Saiyan.
    if !fighters::of(form).saiyan() && matches!(react, React::Stagger | React::Bind) {
        return if ["_ora_loop", "_ora_air_loop", "_rush_loop", "_rapid_loop", "_secret_blows", "_cleave"].iter().any(|c| clip.ends_with(c)) { "hit_barrage" } else { "hit" };
    }
    match react {
        React::Stagger => "hit",
        React::Launch => "hit_heavy",
        React::Lift => "hit_lift",
        React::Slam => "hit_slam",
        React::Bind => "technique_start",
        React::None => "hit_light",
    }
}

/// Where a technique's ball of `form` ends, as its forms.toml says (the player, 18/12: every Rasengan explodes, one explosion for
/// those of L2, the ultimate's, L2 + R2, a great one in rings as VEGETA's): whether it did, heard.
fn explodes(form: usize, shot: &str, at: [f32; 3], c: Handle, now: u64) -> bool {
    let Some(f) = forms::form(form) else { return false };
    let great_one = f.great.iter().any(|s| s == shot);
    if great_one && great::goes_off(at, great::of(form), form, c, now) {
        sound_or("explosion_big", form, || goku_sfx("dz_big_bang"));
        return true;
    }
    // (One of the great's with no radius in its form: one large explosion all the same.)
    let Some(size) = f.booms.iter().find(|b| b.0 == shot).map(|b| b.1).or_else(|| great_one.then_some(2.2)) else { return false };
    blast(at, size, || moment("explosion_big", form), now);
    tracing::info!(shot, size, ?at, "mod menu: thrown, it explodes");
    true
}

/// A ball's burst where it struck (nobody but the one it struck is hurt by it).
pub(super) fn bursts(b: &Ball, form: usize, at: [f32; 3], (c0, c1): Handle, now: u64) {
    // What his source shows where it ends, as large as the runtime's blast is wide.
    if let Some(look) = b.look {
        let name = look.replacen("_shot_", "_burst_", 1);
        if cards::there(&name) {
            cards::burst(&name, Event::Start, at, b.way, 1.0, 1.6);
        }
        let shot = look.split_once("_shot_").map_or("", |x| x.1);
        // OPEN's fire flies as its source draws it (SUKUNA TEST's, the game's own fire) but ends as the curse's: the blaze
        // left on the ground, the cars thrown.
        if curse::is_fire(b.kind)
            && let Some(heard) = curse::bursts(b, at, (c0, c1), now)
        {
            moment(heard, form);
            return;
        }
        if !explodes(form, shot, at, (c0, c1), now) {
            sound_or("explosion", form, || goku_sfx("dz_golpe3"));
        }
        tracing::info!(look, ?at, "mod menu: thrown, its burst");
        return;
    }
    // A thing is no ball of ki: it strikes, and that is all.
    if b.thing.is_some() {
        if cards::its(form, "thrown_hit", at, b.way, 0.6) {
            return;
        }
        fx::play("goku_crush", fx_at(at, 0.05, 0.1).strong(0.3), now);
        return;
    }
    if let Some(heard) = curse::bursts(b, at, (c0, c1), now) {
        moment(heard, form);
        return;
    }
    if b.kind == BOMB {
        if let Some(own) = cards::own(form) {
            let name = format!("{own}_tech3");
            // The file's own, as wide as it destroys here.
            let wide = (great::of(form) / 18.0).clamp(1.0, 3.2);
            cards::burst(&name, Event::Touch, at, b.way, wide, 1.3);
            cards::burst(&name, Event::Land, at, b.way, wide, 0.8);
        } else {
            fx::play("big_bang", fx_at(at, 0.12, 0.08), now);
            fx::play("goku_crush", fx_at(at, 1.2, 0.5).strong(0.45), now);
        }
        for (h, p, _) in gojo_targets(c0, c1, at, BOMB_REACH, 12).into_iter().filter(|x| x.2) {
            gojo_throw(h.0, h.1, add3([0.0, 0.0, 8.0], norm3(sub3(p, at)), 14.0));
        }
        if !great::goes_off(at, great::of(form), form, (c0, c1), now) {
            gojo_scorch(at, 7.0);
        }
        sound_or("explosion_big", form, || goku_sfx("dz_big_bang"));
        return;
    }
    if cards::own(form).is_some() {
        let charged = b.fx_scale >= 1.0;
        cards::burst(if charged { "blast2" } else { "blast1" }, Event::Start, at, b.way, if charged { 0.45 * b.fx_scale } else { 1.0 }, 0.5);
        sound_or(if charged { "explosion" } else { "explosion_small" }, form, || goku_sfx("dz_golpe3"));
        return;
    }
    if !b.burst.is_empty() {
        fx::play(b.burst, Place::facing(at, b.way).scaled(0.3 * b.fx_scale).slowed(0.05), now);
    }
    fx::play("KIKEYEXPLOSE1", fx_at(at, 0.55 * b.fx_scale, 0.35), now);
    sound_or("explosion_small", form, || goku_sfx("dz_golpe3"));
}

/// The guard of his form put on, when there is one and he is on the ground (the flight has its own pose). `fought`: he
/// comes out of a blow or a technique now.
pub(super) fn guard(form: usize, fought: bool, now: u64) -> bool {
    let Some(f) = forms::form(form) else { return false };
    if features::goku_flying() || features::leaves_guard() {
        return false;
    }
    let on = clips::play_phase(&standing_clip(&f), now, now, clips::Phase { speed: 1.0, looped: true, fade: if fought { 180 } else { gait::STANDS_FADE }, out: GUARD_OUT_MS, planted: true });
    let mut fight = FIGHT.lock().unwrap_or_else(|e| e.into_inner());
    (fight.guard, fight.still) = (on, now);
    if fought {
        fight.fought = now;
    }
    fight.track.0.clear();
    on
}

/// SKIN GOKU off: everyone let go.
pub(super) fn end(c0: u64, c1: u64, now: u64) {
    let mut f = FIGHT.lock().unwrap_or_else(|e| e.into_inner());
    f.leave(false, false, (c0, c1), now);
    *LOCKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    controls::ready_in(false);
    clash::gives_up();
    rival::end();
    (f.life, f.hurled) = (None, remote::Thrown::No);
    if std::mem::take(&mut f.guard) {
        clips::stop(now);
    }
    // What the runtime still had running is told over at its next pass.
    let _ = remote::step(0, Body { broken: true, ..Default::default() }, &[], &[]);
}

/// Whether the ball asked of `form` is the moveset's own (SUPER SPIRIT BOMB), not the plugin's.
pub(super) fn has_the_bomb(form: usize) -> bool {
    remote::there() && forms::form(form).is_some_and(|f| f.ball.is_some())
}

/// One pass: what the player asks (`fun`) and holds, given to the runtime; its answer done in the title. `taken`: a
/// technique has his body, or takes it at this pass. Whether the blows and the shots are its own (else the plugin's).
pub(super) fn step(fun: u64, form: usize, taken: bool, c: Handle, now: u64, orbs: &mut Vec<[f32; ORB_FLOATS]>) -> bool {
    let mut slot = FIGHT.lock().unwrap_or_else(|e| e.into_inner());
    let f = &mut *slot;
    let dt_ms = now.saturating_sub(std::mem::replace(&mut f.last, now)).min(100);
    f.me = c;
    f.bodies(now, false);
    let Some(own) = remote::there().then(|| forms::form(form)).flatten() else {
        f.leave(features::goku_flying(), taken, c, now);
        return false;
    };
    let Some(set) = f.set(&own) else {
        f.leave(features::goku_flying(), taken, c, now);
        return false;
    };
    let Some(p) = position_of(c.0, c.1) else {
        f.leave(features::goku_flying(), taken, c, now);
        return true;
    };
    let bit = |k: F| fun & 1u64 << k as u32 != 0;
    // What the keys and the pad said since the last pass: the dash, the lock, a technique by its slot.
    let (told, ask) = (controls::take_pressed(), controls::take_slot().or((bit(F::GokuSpiritBomb) && own.ball.is_some()).then_some(2)));
    let pressed = told | if bit(F::GokuCombo) { STRIKE } else { 0 } | if bit(F::GokuKiBlast) { KI } else { 0 } | if bit(F::GokuKiBarrage) { VOLLEY } else { 0 } | if bit(F::GokuDash) { DODGE } else { 0 };
    if clash::on() {
        clash::pushed(controls::take_pushes(), features::fight_stick());
    }
    let flying = features::goku_flying();
    // Thrown down, the dash has him on his feet at once.
    if yes(N_IS_RAGDOLL, c) && pressed & DODGE != 0 && !taken && !yes(N_DEAD, c) {
        native(N_CLEAR_TASKS_NOW, &[c.0, c.1]);
        tracing::info!("mod menu: GOKU, up again before his time");
    }
    let broken = taken || yes(N_DEAD, c) || yes(N_IS_RAGDOLL, c) || gojo_mover(c.0, c.1) != c;
    let mut held = if broken { 0 } else { features::fight_held() };
    let mut stick = features::fight_stick();
    if let Some(ms) = controls::fast() {
        if broken {
            controls::stop_fast("he has no hold of himself");
        } else if let Err(why) = goes_fast(f.busy, moves_of(&f.clip), ms, &mut f.fast) {
            controls::stop_fast(why);
        } else {
            match fast_way(stick, &mut f.way, now) {
                Some(way) => {
                    held |= FLY;
                    stick = way;
                }
                // Clicked before it is pushed: it waits for it a moment, no more.
                None if !f.fast && f.way.is_none() && ms < FAST_WAITS_MS => {}
                None => controls::stop_fast(if f.way.is_some() { "the stick let go" } else { "the stick at rest" }),
            }
        }
    }
    if controls::fast().is_none() {
        (f.fast, f.way) = (false, None);
    }
    let health = native(N_HEALTH, &[c.0, c.1]).map_or(0.0, |r| (r[0] as u32 as i32).max(0) as f32);
    let before = std::mem::replace(&mut f.health, health);
    let struck = health < before;
    // A fifth of his life at once: a car, an explosion.
    let hard = before - health > 0.2 * f.whole.max(1.0);
    let risen = std::mem::replace(&mut f.down, !taken && yes(N_IS_RAGDOLL, c)) && !broken;
    // The one he fights: the runtime's as he is, put before him when the fight begins.
    let fought = battle::on().then(|| forms::form(battle::form())).flatten().and_then(|its| f.set(&its).map(|n| (its, n)));
    if fought.is_none() && rival::there().is_some() {
        rival::end();
        (f.life, f.hurled) = (None, remote::Thrown::No);
    }
    let acts = !broken && (fought.is_some() || f.busy || pressed | held != 0 || ask.is_some() || risen || struck && controls::unarmed());
    let lock = locked();
    // Where he is held: what the title says of him may be a little under it (a pass without being held).
    let at = if f.busy { f.at } else if flying && !broken { flight_at().filter(|h| len3(sub3(*h, p)) < 30.0).unwrap_or(p) } else { p };
    // Under a source's scene camera the view is that camera's, turned about him: he would turn to it and it with him, round
    // and round when nobody is there to face (the player's game of 18/12, JOTARO's time stop alone: 11 519 degrees in 3 s).
    // The view from before it is kept.
    let scene = shots::on(now);
    if acts {
        if !scene {
            f.view = camera_now(f.view);
        }
        if !f.busy && (fought.is_none() || pressed | held != 0 || ask.is_some()) {
            let flat = norm3([f.view[0], f.view[1], 0.0]);
            // Hurt, or up again, without asking for anything: as he stands.
            let stands = (pressed | held == 0 && ask.is_none()).then(|| faces(c, now)).flatten().map(way_of);
            f.front = stands.unwrap_or(if flat.iter().all(|c| c.is_finite()) { flat } else { f.front });
        }
    }
    let side = [f.front[1], -f.front[0], 0.0];
    let hand = |right: bool| {
        let drawn = f.busy.then(|| palm_world(at, f.front, right, now)).flatten();
        drawn.unwrap_or_else(|| add3(add3([at[0], at[1], at[2] + 0.35], f.front, 0.6), side, if right { 0.3 } else { -0.3 }))
    };
    let hands = [hand(true), hand(false)];
    // Who is there, only when something may touch them.
    let mut found = if acts || struck || !f.balls.is_empty() || lock.is_some() || told != 0 || controls::panel_shown() { gojo_targets(c.0, c.1, at, if lock.is_some() { 85.0 } else { 60.0 }, 48) } else { Vec::new() };
    // The one his technique is for, past the reach or the number of those looked at.
    if let Some(h) = f.meant.filter(|h| f.busy && *h != rival::HANDLE && !found.iter().any(|x| x.0 == *h))
        && let Some(p) = position_of(h.0, h.1)
    {
        found.insert(0, (h, p, false));
    }
    // The one a sequence holds is there for it to its end, however far and however hurt.
    if let Some(h) = f.carried.as_ref().map(|k| k.h)
        && let Some(p) = position_of(h.0, h.1)
    {
        found.retain(|x| x.0 != h);
        found.insert(0, (h, p, false));
    }
    let its = fought.map(|(own, set)| {
        // Put before him: the way he looks, or the way he stood.
        let flat = norm3([f.view[0], f.view[1], 0.0]);
        let styles = f.sets.iter().map(|s| s.0.clone()).collect();
        rival::ready(&own, set, styles, c, at, if flat.iter().all(|v| v.is_finite()) { flat } else { f.front }, yes(N_DEAD, c), now)
    });
    if let Some(r) = &its {
        found.insert(0, (rival::HANDLE, r.at, false));
    }
    let mut targets: Vec<Target> = found
        .iter()
        .enumerate()
        .map(|(i, (h, p, vehicle))| {
            if *h == rival::HANDLE && let Some(r) = &its {
                return r.target;
            }
            let heading = if i < 6 { native(N_HEADING, &[h.0, h.1]).map_or(0.0, |r| f32::from_bits(r[0] as u32)).to_radians() } else { 0.0 };
            Target { id: id_of(*h), thing: *vehicle, radius: if *vehicle { 1.8 } else { 0.4 }, at: *p, facing: if i < 6 { [-heading.sin(), heading.cos(), 0.0] } else { [0.0; 3] } }
        })
        .collect();
    if its.is_some() {
        targets.push(Target { id: id_of(c), thing: false, radius: 0.4, at, facing: f.front });
    }
    // A dash goes where he looks, not at what stands there (the ground a few metres ahead).
    let dash = |f: &Fight| f.busy && moves_of(&f.clip).is_some_and(|m| m.starts_with("dash") || m.starts_with("homing"));
    let aim = if acts && (dash(f) || (pressed & DODGE | held & FLY) != 0 && !f.busy) { dash_way(f.view) } else if acts && !scene { aim_way(c.0, c.1, add3(hands[0], sub3(hands[1], hands[0]), 0.5), f.view) } else if scene { f.view } else if lock.is_some() || told != 0 || controls::panel_shown() { camera_now(f.view) } else { f.view };
    if struck && f.recharging {
        tracing::info!(health, "mod menu: GOKU, hurt while recharging: broken off");
    }
    // With a weapon in his hands he is the title's: a blow does not take him from it.
    let struck = struck && (f.busy || controls::unarmed());
    // Thrown by the other, he is on the ground when he really is.
    let floor = if acts { ground::ground_or_over(c, at).map_or(at[2], |g| g + ground::stand()) } else { 0.0 };
    let grounded = !flying && (its.is_none() || f.hurled == remote::Thrown::No || at[2] - floor < 0.3);
    let (life, whole) = its.as_ref().map_or((0.0, false), |r| (battle::HIS_LIFE, r.whole));
    let mut landed = std::mem::take(&mut f.landed);
    landed.extend(rival::landed());
    let body = Body { id: rival::HIM, body: if its.is_some() { id_of(c) } else { 0 }, life, whole, floor, struck, hard, risen, set, broken, grounded, tireless: features::ki_free(), held, pressed: if broken { pressed & !(STRIKE | KI | VOLLEY | DODGE) } else { pressed }, ask: if taken { None } else { ask }, at, facing: f.front, aim, hands, stick, other: stand::other(0), shows: called::shows(features::goku_model()), wall: if forms::can(form).walls && !broken { wall_at(c, at, f.front) } else { [0.0; 3] }, ..Default::default() };
    if taken && ask.is_some() {
        hud::refuse(why::said(why::BUSY));
    }
    if pressed & (DODGE | LOCK) != 0 || ask.is_some() {
        // What he asked and all it depends on, for the log of his session.
        tracing::info!(pressed, held, ?ask, stick = ?body.stick, ki = f.ki, powered = f.powered, recharging = f.recharging, flying, broken, taken, others = targets.iter().filter(|t| !t.thing).count(), locked = lock.is_some(), doing = %if f.busy { f.clip.as_str() } else { "" }, "mod menu: GOKU, asked");
    }
    let timed = perf::time(perf::Part::Runtime);
    #[cfg(test)]
    let body = match *arena::PILOTED.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(level) if its.is_some() => Body { pilot: remote::Pilot::Fight, level, aim: norm3(sub3(its.as_ref().map_or(at, |r| r.at), at)), ..body },
        _ => Body { ask: arena::ASKED.lock().unwrap_or_else(|e| e.into_inner()).take().or(body.ask), tireless: true, ..body },
    };
    let bodies: Vec<Body> = [Some(body), its.as_ref().map(|r| r.body)].into_iter().flatten().collect();
    let mut answers = remote::steps(dt_ms * 1_000_000, &bodies, &targets, &landed).unwrap_or_default().into_iter();
    drop(timed);
    let (Some(answer), other) = (answers.next(), answers.next()) else {
        // It failed: the plugin goes on alone, nothing of the fight left behind.
        f.leave(flying, taken, c, now);
        return false;
    };
    if measure::pass([Some(measure::Side { answer: &answer, id: id_of(c), at: if f.busy { f.at } else { at }, asked: body.ask }), its.as_ref().zip(other.as_ref()).map(|(r, o)| measure::Side { answer: o, id: id_of(rival::HANDLE), at: r.at, asked: None })], dt_ms, now) {
        cards::summed("battle over");
    }
    if its.is_some() {
        f.life = Some((answer.life / answer.life_most.max(1.0)).clamp(0.0, 1.0));
        let was = std::mem::replace(&mut f.hurled, answer.thrown);
        if answer.thrown != was && answer.thrown != remote::Thrown::No {
            // Wherever it leaves him, he stays up there or lands by himself; a flight of his own is broken by it.
            f.scene = true;
            if features::goku_flying() {
                flight_touches(c.0, c.1);
            }
        }
    }
    let score = (answer.combo, answer.dealt, answer.out);
    let looks = form_fx(form);
    let whose = |id: u64| found.iter().find(|x| id_of(x.0) == id).copied();
    f.meant = whose(answer.target).filter(|x| answer.target != 0 && !x.2).map(|x| x.0);
    // Free again, and nothing begun since; a step over the ground at the end of a dash.
    let (mut over, mut lands) = (false, false);
    // SUPER SPIRIT BOMB met someone who holds it off: the same ball goes on in his hands, nothing has exploded yet.
    let held_off = answer.said.iter().any(|s| matches!(s, Said::Scene { .. }));
    for said in answer.said {
        match said {
            Said::Play { clip, fade, looped, set: its_set } => {
                (over, lands) = (false, false);
                if !f.busy {
                    f.take(at, flying, c, now);
                }
                // Held by the other's scene, the clip is of the other's moveset.
                let name = format!("gk_{}_{clip}", f.sets.get(its_set.wrapping_sub(1) as usize).map_or(&own.style, |s| &s.0));
                if f.effect.as_ref().is_some_and(|e| !name.starts_with(&e.clips)) {
                    f.effect = None;
                }
                let how = clips::Phase { speed: 1.0, looped, fade: (fade * 1000.0) as u64, out: 200, planted: true };
                if !clips::play_phase(&name, now, now, how) {
                    larp_modmenu::set_status(&format!("GOKU : ANIMATION {name} NOT FOUND"));
                }
                tracing::info!(clip = name, "mod menu: GOKU, fight");
                f.opens(matches!(clip.as_str(), "guard_mid" | "guard_high" | "guard_low" | "guard_mid_hit" | "guard_high_hit" | "guard_low_hit" | "deflect_a" | "deflect_b" | "sway" | "sway_back_left" | "sway_side" | "sway_back"), c);
                if let Some(role) = heard(&clip) {
                    moment(role, form);
                }
                if let Some(role) = crashes(&clip, at, f.front, now) {
                    sound_or(role, form, || goku_sfx("dz_groundsmash"));
                }
                if clip.starts_with("guard_") && clip.ends_with("_hit") || clip.starts_with("deflect_") {
                    let before = add3([at[0], at[1], at[2] + 0.35], f.front, 0.45);
                    cards::burst("hit1", Event::Start, before, f.front, 0.6, 0.4);
                }
                // Those that send him flying have their cry, the rush none (docs/custom/BT3_SONS.md).
                let heavy = gives(&clip);
                if heavy {
                    moment("attack_cry", form);
                } else if clip == "kic_start" || clip == "dash_kic_start" {
                    moment("charged_shot_start", form);
                } else if clip.starts_with("step_") || clip.starts_with("air_") {
                    sound_or("step", form, || goku_sfx("dz_teleport2"));
                } else if clip == "dash_start" || clip == "homing_loop" {
                    sound_or("dash", form, || goku_sfx("auraBlast"));
                    if clip == "homing_loop" {
                        moment("dash_line", form);
                    }
                }
                f.swings = clips::clip(&name).map_or_else(Vec::new, |c| c.hit_windows().iter().map(|w| (w.1, heavy)).collect());
                f.clip = name;
                f.bent = 0;
            }
            Said::Fired { ball, shot, at, way, .. } if shot == "tech3" => {
                let key = FX_BALLS + 8_192 + u64::from(ball);
                f.balls.push(Ball { at, way, speed: 0.0, radius: own.ball.unwrap_or(7.0), colour: [0.55, 0.8, 1.0], born: now, life: 10_000, kind: BOMB, fx: "Spiritbomb", fx_scale: 0.07, key, burst: "", thing: None, look: None });
                tracing::info!(?at, ?way, "mod menu: GOKU, the ball of his ultimate thrown");
            }
            Said::Scene { at, way } => f.origin = Some((at, way)),
            Said::Fired { ball, shot, at, way, .. } => {
                // His double sent off with his technique, drawn where this shot is (NARUTO's Rasengan).
                doubles::sent(0, form, ball, &shot, at, way, f.at, now);
                let (scale, radius) = shot_size(&shot);
                let (thing, look) = (things::shot(form, &shot), cards::shot(form, &shot));
                f.balls.push(Ball { at, way, speed: 0.0, radius, colour: ki_colour(form), born: now, life: 10_000, kind: curse::kind(form, &shot), fx: looks.ball, fx_scale: scale, key: FX_BALLS + 8_192 + u64::from(ball), burst: looks.burst, thing, look });
                // What his source shows of it: his technique's gesture is heard by its own marks.
                if let (Some(look), Some(b)) = (look, f.balls.last()) {
                    cards::hold(card_of(b), look, cards::Hold::Point, at, None, way, 1.0, now);
                    tracing::info!(shot, look, ?at, ?way, "mod menu: GOKU, thrown");
                    continue;
                }
                // Theirs are heard by the marks of their gestures.
                if curse::kind(form, &shot) != 0 {
                    continue;
                }
                if thing.is_some() {
                    moment("thrown", form);
                    continue;
                }
                if let (Some(own), Some(b)) = (cards::own(form), f.balls.last()) {
                    let (key, charged) = (card_of(b), shot.starts_with("charged"));
                    if charged {
                        // The one that grew in his hand.
                        cards::rename(cards::SHOT, key);
                    }
                    cards::hold(key, &format!("{own}_{}", if charged { "bigball" } else { "ball" }), cards::Hold::Point, at, None, way, ball_size(scale), now);
                    cards::signal(key, Event::Fire);
                } else if shot != "volley" || ball % 2 == 0 {
                    fx::play(looks.burst, Place::facing(at, way).scaled(0.12 * scale).slowed(0.04), now);
                }
                if shot.starts_with("charged") {
                    moment("charged_shot_line", form);
                } else if shot != "volley" {
                    moment("ki_shot_cry", form);
                }
                sound_or("ki_shot", form, || goku_sfx("dz_enrgb"));
                tracing::info!(shot, ?at, ?way, "mod menu: GOKU, shot");
            }
            Said::Spent { ball, .. } => {
                f.ball(ball);
            }
            Said::Stop { seconds } => {
                if seconds > 0.0 {
                    stop::begins(0, position_of(c.0, c.1).unwrap_or_default(), seconds, false, now);
                    // (Its sound is the gesture's own, at the picture of the source's table: `sound time_stops`.)
                    cards::its(form, "time_wind", at, f.front, 1.0);
                } else {
                    let said = stop::said();
                    stop::ends(now);
                    if !said {
                        moment("time_goes_on", form);
                    }
                }
            }
            Said::Hit { ball, target, damage, push, react, at, way, kept, .. } => {
                if let Some(n) = ball {
                    doubles::sent_struck(0, n, at, now);
                }
                let thrown = match ball {
                    // One that met a wall at the pass before is gone.
                    Some(n) => match f.ball(n) {
                        Some(b) => Some(b),
                        None => continue,
                    },
                    None => None,
                };
                match &thrown {
                    Some(b) if b.kind == BOMB && held_off => tracing::info!(?at, "mod menu: GOKU, SUPER SPIRIT BOMB held off"),
                    Some(b) => {
                        bursts(b, form, at, c, now);
                        if b.thing.is_some() {
                            moment("thrown_hit", form);
                        }
                    }
                    // A scene's blows have their own marks for what is seen and heard.
                    None if react == React::None => {}
                    None if f.carried.is_some() || f.prey.is_some() => f.swings.clear(),
                    None if react == React::Bind => {
                        f.swings.clear();
                        curse::struck(form, &f.clip, react, [at[0], at[1], at[2] + 0.35], way, now);
                        moment(hit_role(react, form, &f.clip), form);
                    }
                    None => {
                        f.swings.clear();
                        let last = react != React::Stagger;
                        if curse::struck(form, &f.clip, react, [at[0], at[1], at[2] + 0.35], way, now) {
                        } else if cards::own(form).is_some() || cards::has(form, "hit1") {
                            cards::struck(form, react, answer.charge, f.clip.ends_with("_rush_5") || f.clip.ends_with("_rush_6") || f.clip.ends_with("_rush_10"), [at[0], at[1], at[2] + 0.35], way);
                        } else {
                            fx::play(if last { looks.punch_end } else { looks.punch }, Place::facing([at[0], at[1], at[2] + 0.35], way).scaled(if last { 0.5 } else { 0.4 }).slowed(0.1), now);
                        }
                        sound_or(hit_role(react, form, &f.clip), form, || {
                            goku_sfx(match (last, sukuna_random() < 0.5) {
                                (true, true) => "hPunch_1",
                                (true, false) => "punch_final_1",
                                (false, true) => "punch_1",
                                (false, false) => "punch_2",
                            })
                        });
                    }
                }
                let Some((h, _, vehicle)) = whose(target) else { continue };
                // Seen and heard, nothing taken of him yet: one hit for all of them comes when time goes on.
                if kept {
                    continue;
                }
                // Its life is the runtime's, which has counted it already.
                if h == rival::HANDLE {
                    continue;
                }
                // (The player's game closed with no word, 19/12 night, as the PERFECT SUSANOO's Kagutsuchi burst on a
                // passer-by: the last line of its log was the burst. Who it struck is said before anything is asked of him,
                // and nothing is asked of one who is no longer there.)
                tracing::info!(handle = h.1, vehicle, damage, ?react, shot = thrown.is_some(), "mod menu: GOKU, struck");
                if position_of(h.0, h.1).is_none() {
                    tracing::info!("mod menu: GOKU, struck, gone already");
                    continue;
                }
                if vehicle {
                    gojo_throw(h.0, h.1, add3([0.0, 0.0, 2.0], way, push.min(12.0)));
                } else {
                    f.hurt(h, damage, push, react, way, thrown.is_some(), c, now);
                }
            }
            Said::Refused { button, slot, why, needs } => {
                let name = slot.and_then(|s| answer.techniques.iter().find(|t| t.slot == s)).map(|t| t.name.to_uppercase());
                // A blow or a shot pressed faster than they go is no matter of his.
                // Nobody to go to: where he looks, as its own command does (the player, 13/12: its button always answers).
                if why & !(why::TARGET | why::FAR) == 0 && why != 0 && !f.busy && name.as_deref().is_some_and(|n| n.contains("TRANSMISSION")) {
                    features::ask_fun(features::FunAction::GokuTeleport);
                    continue;
                }
                let worth = slot.is_some() || why & !why::BUSY != 0 || button & DODGE != 0;
                if worth {
                    let what = name.clone().unwrap_or_else(|| if button & DODGE != 0 { "DASH".into() } else { String::new() });
                    hud::refuse(&hud::in_words(&if what.is_empty() { why::said(why).to_owned() } else { format!("{what} : {}", why::said(why)) }, &answer.words));
                    tracing::info!(button, ?name, why, said = why::said(why), needs, has = answer.tank.energy, "mod menu: GOKU, refused");
                }
            }
            Said::Technique { slot, host, target } => {
                let kind = hosted(&host);
                tracing::info!(slot, host, target, ?kind, "mod menu: GOKU, a technique of the panel");
                if kind.is_none() {
                    hud::refuse(why::said(why::MISSING));
                }
                *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = kind;
            }
            Said::Carry { target, at: to, cut } => {
                if let Some((h, p, false)) = whose(target) {
                    if h == rival::HANDLE {
                        (f.prey, f.scene) = (Some(p), true);
                        continue;
                    }
                    f.carry(h, p, to, cut, now);
                }
            }
            Said::Cue { name, at: here, way } => cue(f, &name, form, here, way, c, now),
            Said::Untouched => {
                // He felt it coming (WILD SENSE): what it took of his life is given back.
                if before > health {
                    native(N_SET_HEALTH, &[c.0, c.1, before as u64, 0, 0, 0, 0]);
                    f.health = before;
                }
                tracing::info!(before, health, "mod menu: GOKU, evaded");
            }
            Said::Lock { target, lost } => {
                tracing::info!(target, lost, "mod menu: GOKU, locked on");
                if lost {
                    hud::refuse("TARGET LOST");
                }
            }
            Said::Trade { share, end } => {
                hud::set_clash(if end.is_none() { Some(share) } else { None });
                if let Some(end) = end {
                    tracing::info!(?end, share, "mod menu: GOKU, the exchange of blows is over");
                }
            }
            Said::Called { at, .. } | Said::Gone { at, .. } => lines(form, at, f.front, now),
            // Another form of his own, and no one else's.
            Said::Form(name) => match forms::named(&name).filter(|i| fighters::of(form).range().contains(i)) {
                Some(to) => {
                    features::set_goku_form(to);
                    tracing::info!(name, "mod menu: GOKU, his moveset makes him another form");
                }
                None => tracing::warn!(name, "mod menu: GOKU, a form asked by its moveset that nothing gives"),
            },
            Said::Put { target, at: to, way } => {
                comes(form, to, way, now);
                match whose(target) {
                    Some((h, ..)) if h == rival::HANDLE => rival::put(to, way),
                    Some((h, ..)) => {
                        ground::place(h.0, h.1, to);
                        native(N_SET_HEADING, &[h.0, h.1, heading_of(way).to_bits() as u64]);
                    }
                    None => {}
                }
                tracing::info!(target, ?to, "mod menu: GOKU, they have changed places");
            }
            Said::Mark { what, target, seconds, holds } => {
                tracing::info!(what, target, seconds, holds, "mod menu: GOKU, what he leaves on someone");
                marks::told(0, form, &what, target, seconds, now);
            }
            Said::Weak(on) => {
                if on {
                    hud::refuse("WEAKENED UNTIL FULL KI");
                }
                tracing::info!(on, "mod menu: GOKU, weakened by his own mode");
            }
            Said::Power(on) => {
                if on {
                    if cards::own(form).is_some() {
                        cards::signal(cards::RECHARGE, Event::Fire);
                    } else {
                        fx::play("S_S", fx_at(at, 0.2, 0.05).strong(0.5), now);
                    }
                    if !flying && !fighters::of(form).unmixed() {
                        fx::play("goku_crush", fx_at([at[0], at[1], at[2] - 0.95], 0.35, 0.3).strong(0.45), now);
                    }
                    sound_or("max_power", form, || goku_sfx("dz_groundsmash"));
                    moment("max_power_line", form);
                }
                tracing::info!(on, "mod menu: GOKU, MAXIMUM POWER");
            }
            // The one it was for is gone: he is back where he was, and it is said (the game it is from does so).
            Said::Blink { target: 0, way, .. } => {
                lines(form, at, way, now);
                (f.away, f.front) = (None, way);
                hud::refuse("TARGET LOST");
                tracing::info!(?at, "mod menu: GOKU, vanish: its target gone, back where he was");
            }
            Said::Blink { at: to, way, .. } => {
                let to = f.blink(to, flying || answer.aloft, c);
                f.front = way;
                // In a scene it is the camera that cuts: what is seen and heard of it is at its own marks.
                if !answer.aloft {
                    comes(form, to, way, now);
                    // Gone for a moment first: that was seen and heard as he left.
                    if f.away.take().is_none() {
                        leaves(at, way, form, now);
                    }
                }
                tracing::info!(?to, ?way, "mod menu: GOKU, vanish");
            }
            Said::Over => {
                // A scene may end high over the ground: he stays up there, flying, rather than fall or be put down at once.
                let high = !flying && !broken && ground::ground(c, f.at).is_none_or(|g| f.at[2] - g - ground::stand() > HIGH);
                // Let go by its last blow before; here only when it never came.
                f.drops("over", now);
                stop::scene_over(0, now);
                let held = std::mem::take(&mut f.scene);
                (f.effect, f.prey) = (None, None);
                f.scene_over();
                if high && held {
                    flight_here(f.at, false, c, now);
                }
                let flying = features::goku_flying();
                f.give_back(flying, broken, c, now);
                f.tilt = 0.0;
                // A dash that took him off and left him a step over the ground: he is on it.
                if flying && FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).dash && ground::ground(c, f.at).is_some_and(|g| f.at[2] - g - ground::stand() < HIGH) {
                    lands = true;
                }
                over = !broken;
            }
        }
    }
    if f.carried.as_ref().is_some_and(|k| k.forgotten(now)) {
        f.drops("nobody says where he goes", now);
    }
    let me = f.at;
    if let Some(k) = &mut f.carried {
        k.step(me, now);
    }
    f.charge = if answer.busy { answer.charge } else { 0.0 };
    // A dash on the ground takes him off when he looks up or goes for someone up there; the flight is his after it.
    if f.busy && !flying && !answer.aloft && dash(f) {
        let homing = moves_of(&f.clip).is_some_and(|m| m.starts_with("homing"));
        let whom = if answer.locked != 0 { whose(answer.locked).map(|x| x.1) } else { None };
        let ahead = |p: [f32; 3]| norm3(sub3(p, f.at)).iter().zip(aim).map(|(a, b)| a * b).sum::<f32>();
        let whom = whom.or_else(|| found.iter().filter(|x| homing && !x.2 && ahead(x.1) > 0.9).min_by(|a, b| len3(sub3(a.1, f.at)).total_cmp(&len3(sub3(b.1, f.at)))).map(|x| x.1));
        if takes_off(f.view, body.stick, whom.filter(|_| homing).map(|p| sub3(p, f.at))) {
            flight_here(f.at, true, c, now);
            let feet = [f.at[0], f.at[1], f.at[2] - 0.95];
            if !fighters::of(form).unmixed() {
                fx::play("goku_crush", fx_at(feet, 0.2, 0.25).strong(0.4), now);
            }
            moment("flight_up", form);
        }
    }
    // The charged shot grows in his hand until it leaves.
    if f.busy && (f.clip.ends_with("_kic_start") || f.clip.ends_with("_kic_hold")) && let Some(own) = cards::own(form) {
        cards::hold(cards::SHOT, &format!("{own}_bigball"), cards::Hold::Point, hands[0], None, f.front, ball_size(1.0 + 0.8 * answer.charge), now);
    }
    // The one he is locked on to, where he is now: seen by a small light over him, told to the panel, kept before the camera.
    let foe = whose(answer.locked).filter(|_| answer.locked != 0).map(|(h, p, _)| (h, p)).or(lock.filter(|_| answer.locked != 0));
    *LOCKED.lock().unwrap_or_else(|e| e.into_inner()) = foe;
    if let Some((_, p)) = foe {
        mark(p, now, orbs);
        // Not under a scene's camera: the gameplay camera behind it was turned by that one's way, anywhere.
        if !scene {
            follow(c, at, p, camera_now(f.view), dt_ms as f32 / 1000.0);
        }
    }
    let seen = hud::Seen { form: fighters::form(form).name.to_owned(), boost_s: answer.boost_s, sense_s: answer.sense_s, techniques: answer.techniques, locked: foe.map(|(_, p)| len3(sub3(p, at))), combo: answer.combo, state: flight_said(c, dashes(f)), old: false, words: answer.words.clone() };
    f.tank(remote::Tank { plain: !forms::can(form).power, ..answer.tank }, seen, form, at, c, now);
    if f.busy {
        clips::seek(answer.clip_ms);
        // A blow that met nobody is heard once it is over.
        let clip_ms = answer.clip_ms as f32;
        f.swings.retain(|&(over, heavy)| {
            if clip_ms >= over {
                moment(if heavy { "swing_heavy" } else { "swing" }, form);
            }
            clip_ms < over
        });
        let was = f.front;
        if len3(answer.facing) > 0.5 {
            f.front = norm3(answer.facing);
        }
        f.bends(was, dt_ms, now);
        SUKUNA_FRONT.store(heading_of(f.front).to_bits(), Ordering::Relaxed);
        native(N_SET_HEADING, &[c.0, c.1, heading_of(f.front).to_bits() as u64]);
        f.run(answer.velocity, dt_ms as f32 / 1000.0, features::goku_flying() || answer.aloft, c);
        if std::mem::take(&mut f.touched) && dash(f) {
            flight_touches(c.0, c.1);
            moment("landing_light", form);
            if !fighters::of(form).unmixed() {
                fx::play("S_GR1", fx_at([f.at[0], f.at[1], f.at[2] - 0.95], 0.2, 0.1), now);
            }
        }
        // His body turned to the way he goes.
        let up = if dash(f) && features::goku_flying() && len3(answer.velocity) > 1.0 { norm3(answer.velocity)[2].clamp(-1.0, 1.0).asin() } else { 0.0 };
        f.tilt += (up - f.tilt) * (dt_ms as f32 * 0.012).min(1.0);
        clips::set_tilt(if f.tilt.abs() < 0.01 { 0.0 } else { f.tilt });
        f.scene_shows(form, answer.clip_ms, answer.away, now);
        if let Some(w) = &f.effect {
            w.shows(cards::TECHNIQUE, f.at, f.front, f.prey_at(), now);
        }
    }
    // His Stand, where this movement of his has it; whom it goes for: the one he is locked on to, else the nearest before him.
    {
        let me = if f.busy { f.at } else { at };
        let front = if f.busy { f.front } else { seen_facing(c, now).unwrap_or(f.front) };
        let before = |p: [f32; 3]| (p[0] - me[0]) * front[0] + (p[1] - me[1]) * front[1];
        let near = found.iter().filter(|x| !x.2 && before(x.1) > 0.5 * len3(sub3(x.1, me)) && len3(sub3(x.1, me)) < 12.0).min_by(|a, b| len3(sub3(a.1, me)).total_cmp(&len3(sub3(b.1, me)))).map(|x| x.1);
        let what = f.clip.clone();
        let user = stand::User { who: 0, form, at: me, front, what: moves_of(&what).filter(|_| f.busy), ms: answer.clip_ms as f32, foe: foe.map(|x| x.1).or(near), gone: broken || gone() };
        doubles::step(0, form, user.what, user.ms, me, front, user.gone, now);
        shots::step(c, form, user.what, user.ms, me, front, f.prey.is_none() && f.carried.is_none(), now);
        shots::aside(&found, now);
        stand_seen(stand::step(user, now), 0, form, now);
        let style = forms::form(form).map_or(String::new(), |f| f.style.clone());
        called::step(0, (form, &style), if broken || gone() { &[] } else { &answer.helpers }, now);
        stop::step(c, me, now);
        // Told a little before, so that the colours come back on it.
        if let Some((by, role)) = stop::soon(now) {
            if by == 0 {
                moment(role, form);
            } else {
                sound::its_moment(role, larp_modmenu::battle::form());
            }
        }
    }
    marks::step(|id| if id == id_of(c) { Some(if f.busy { f.at } else { p }) } else { whose(id).map(|x| x.1) }, now);
    if let Some(answer) = other {
        let him = if f.busy { f.at } else { p };
        rival::shows(answer, score, c, him, features::goku_flying() || f.hurled != remote::Thrown::No, whose, orbs, now);
        // It took his place and gave him its own.
        if let Some((to, way)) = rival::moved_him() {
            (f.at, f.front) = (to, way);
            if features::goku_flying() {
                FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).at = to;
            }
            ground::place(c.0, c.1, to);
        }
    }
    // The balls where it has them, each stopped by what stands in its way.
    let mut kept = Vec::with_capacity(f.balls.len());
    for mut b in f.balls.drain(..) {
        let number = (b.key - FX_BALLS - 8_192) as u32;
        let Some(there) = answer.balls.iter().find(|x| x.id == number) else {
            fx::release(b.key);
            cards::release(card_of(&b));
            continue;
        };
        if let Some((hit, _)) = gojo_probe(c.0, c.1, b.at, add3(there.at, there.way, there.radius)) {
            f.landed.push((number, hit));
            // A double sent off with it strikes what stopped it.
            doubles::sent_struck(0, number, hit, now);
            fx::release(b.key);
            cards::signal(card_of(&b), Event::Stop);
            cards::release(card_of(&b));
            bursts(&b, form, hit, c, now);
            if b.thing.is_some() {
                moment("thrown_wall", form);
                continue;
            }
            gojo_boom_shaking(hit, true, if b.kind == BOMB { 0.2 } else { 0.06 });
            continue;
        }
        (b.at, b.way) = (there.at, there.way);
        if b.thing.is_some() {
            kept.push(b);
            continue;
        }
        if let Some(look) = b.look {
            cards::hold(card_of(&b), look, cards::Hold::Point, b.at, None, b.way, 1.0, now);
        } else if curse::theirs(b.kind) {
            curse::flies(&b, now, orbs);
        } else if let (Some(own), BOMB) = (cards::own(form), b.kind) {
            cards::hold_from(card_of(&b), &format!("{own}_tech3"), Event::Fire, b.at, b.way, 1.0, now);
        } else if let Some(own) = cards::own(form) {
            cards::hold(card_of(&b), &format!("{own}_ball"), cards::Hold::Point, b.at, None, b.way, ball_size(b.fx_scale), now);
        } else {
            fx::hold(b.key, b.fx, Place::facing(b.at, b.way).scaled(b.fx_scale).slowed(0.05), now);
            orbs.push(glow(b.at, b.radius * 0.55, b.colour, 1.4, now.saturating_sub(b.born) as f32 / 1000.0));
        }
        kept.push(b);
    }
    f.balls = kept;
    doubles::sent_step(0, &f.balls.iter().map(|b| ((b.key - FX_BALLS - 8_192) as u32, b.at, b.way)).collect::<Vec<_>>(), now);
    let doing = curse::Doing { who: 0, form, what: moves_of(&f.clip).filter(|_| f.busy && !broken), ms: answer.clip_ms as f32, at: if f.busy { f.at } else { p }, front: f.front, hands, foe: foe.map(|x| x.1).or_else(rival::there) };
    curse::step(&doing, now, orbs);
    curse::draw(now, orbs);
    things::step(0, form, moves_of(&f.clip).filter(|_| f.busy && !broken), answer.clip_ms as f32, f.at, f.front, f.origin, f.balls.iter(), now);
    if over {
        f.still = now;
        drop(slot);
        if lands {
            flight_switch(false, c.0, c.1, now);
            return true;
        }
        if !guard(form, true, now) {
            clips::stop(now);
        }
        return true;
    }
    // His guard, or the title's own walk. What is drawn says whether he is in it: a technique asked that did not begin
    // leaves it drawn.
    let (stands, shown) = (standing_clip(&own), clips::plays(&own.guard) || clips::plays(&format!("gk_{}_idle_tired", own.style)));
    if shown && !f.busy && !taken && !clips::plays(&stands) {
        clips::play_phase(&stands, now, now, clips::Phase { speed: 1.0, looped: true, fade: 350, out: GUARD_OUT_MS, planted: true });
    }
    f.guard = shown;
    if f.busy || taken {
        f.still = now;
        f.gait.forget();
        f.runs_no_more(now);
        f.track.0.clear();
        f.trace(c, p, answer.velocity, 0.0, flying, now);
        return true;
    }
    if ground::just_woken(now) {
        f.track = Track::new();
    }
    let speed = f.track.speed(p, now);
    f.trace(c, p, [0.0; 3], speed, flying, now);
    if broken || flying {
        f.still = now;
        f.runs_no_more(now);
        if std::mem::take(&mut f.gait).airborne() && !flying {
            clips::stop_in(now, GUARD_OUT_MS);
        }
        if shown {
            clips::stop_in(now, GUARD_OUT_MS);
        }
        return true;
    }
    if speed < 0.05 && now.saturating_sub(f.still) > 1_000 && now / 500 != now.saturating_sub(dt_ms) / 500 {
        ground::standing(c, p);
    }
    // A body of the first game's is never left to the title's idle: his guard is the pose it stands in, and it has a jump,
    // a fall and a landing of its own. One with a weapon, or whose character does something, stays the title's.
    let recent = f.fought != 0 && now.saturating_sub(f.fought) < FIGHT_LASTS_MS;
    let bt3 = features::goku_nodes().is_some() && !native(N_ARMED, &[c.0, c.1, 7]).is_some_and(|r| r[0] & 0xFF != 0);
    let heading = || faces(c, now);
    if bt3 {
        let (rise, jumps) = (f.track.rise(), yes(N_IS_JUMPING, c));
        let over = if f.gait.looks(rise, jumps) { ground::ground(c, p).map(|g| p[2] - g - ground::stand()) } else { Some(0.0) };
        let seen = gait::Seen { rise, over, jumps, wants: features::leaves_guard() };
        let was = f.gait;
        match f.gait.step(seen, now) {
            gait::Do::Play(air) => {
                f.guard = false;
                f.run.forget();
                let on = gait::play(air, &own.style, now);
                tracing::info!(?air, rise, over = over.unwrap_or(f32::NAN), jumps, on, "mod menu: GOKU, off the ground by himself");
            }
            gait::Do::Leave => {
                clips::stop_in(now, 200);
                f.still = if was.airborne() && !seen.wants { now.saturating_sub(gait::STANDS_MS) } else { now };
            }
            gait::Do::Nothing => {}
        }
        if f.gait.airborne() {
            // He looks where his character does: a jump is steered.
            if let Some(h) = heading() {
                SUKUNA_FRONT.store(h.to_bits(), Ordering::Relaxed);
            }
            return true;
        }
    } else if std::mem::take(&mut f.gait).airborne() {
        clips::stop_in(now, GUARD_OUT_MS);
    }
    // The title runs him: his own run in the place of the title's, if he has one.
    let own_run = if bt3 { gait::own_run(&own.style) } else { None };
    if let Some(own_run) = own_run {
        let free = !f.gait.left() && (shown || gait::may_run()) && gait::only_runs(now) && !yes(N_SWIMMING, c);
        let told = speed > 1.0 && (yes(N_RUNNING, c) || yes(N_SPRINTING, c));
        match f.run.step(gait::OnFoot { told, free, speed }, dt_ms, now) {
            did @ (gait::Runs::Begins(v) | gait::Runs::Goes(v)) => {
                let on = gait::runs(&own_run, v, now);
                if matches!(did, gait::Runs::Begins(_)) {
                    tracing::info!(speed, on, "mod menu: GOKU, his own run");
                }
                (f.guard, f.still) = (false, now);
                if let Some(to) = heading() {
                    turns_to(to, dt_ms as f32 * 0.015);
                }
                return true;
            }
            gait::Runs::Ends => {
                // Unless another movement is what plays already.
                if clips::showing() && gait::may_run() {
                    clips::stop_in(now, 200);
                }
                tracing::info!(speed, told, free, "mod menu: GOKU, out of his own run");
            }
            gait::Runs::No => {}
        }
    } else {
        f.runs_no_more(now);
    }
    let waits = bt3 && gait::stands(now);
    if shown && waits && !recent && let Some(to) = heading() {
        // Turned on the spot by the title, he turns with it.
        turns_to(to, dt_ms as f32 * 0.008);
    }
    let wants = features::leaves_guard() || !recent && !waits || f.gait.left();
    match stance(shown, wants, speed, &mut f.still, if bt3 { gait::STANDS_MS } else { GUARD_BACK_MS }, now) {
        Stance::Leave => {
            f.guard = false;
            clips::stop_in(now, GUARD_OUT_MS);
            tracing::info!(speed, asked = features::leaves_guard(), "mod menu: GOKU, out of his guard");
        }
        Stance::Enter if recent || waits => {
            f.front = faces(c, now).map_or(f.front, way_of);
            SUKUNA_FRONT.store(heading_of(f.front).to_bits(), Ordering::Relaxed);
            drop(slot);
            guard(form, false, now);
        }
        _ => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stick of his fast flight: worn, it rests at a fifth; whole however little it is pushed; crossed from side to
    /// side in three readings it goes on; let go, it is over at once and waits for a real push again.
    #[test]
    fn his_fast_flight_lasts_as_long_as_its_stick_is_pushed() {
        let mut last = None;
        for t in 0..60 {
            assert_eq!(fast_way([0.14, -0.15], &mut last, t * 16), None, "worn, at rest");
        }
        assert_eq!(fast_way([0.0, 0.5], &mut last, 1_000), Some([0.0, 1.0]));
        assert!(fast_way([0.3, 0.0], &mut last, 1_016).is_some_and(|w| w[0] > 0.99), "barely held, it still says which way");
        for (t, x) in [(1_032, 0.1), (1_048, 0.0), (1_064, -0.2)] {
            assert!(fast_way([x, 0.0], &mut last, t).is_some_and(|w| w[0] > 0.99), "{x}");
        }
        assert!(fast_way([-1.0, 0.0], &mut last, 1_080).is_some_and(|w| w[0] < -0.99));
        assert!(fast_way([0.1, 0.1], &mut last, 1_096).is_some());
        assert_eq!(fast_way([0.1, 0.1], &mut last, 1_080 + STICK_LETS_GO_MS), None);
    }

    #[test]
    fn a_dash_takes_off_only_for_what_is_up_there() {
        let look = |deg: f32| [0.0, deg.to_radians().cos(), deg.to_radians().sin()];
        let ahead = [0.0, 1.0];
        assert!(!takes_off(look(-30.0), ahead, None) && !takes_off(look(0.0), ahead, None) && !takes_off(look(10.0), [0.0; 2], None));
        assert!(takes_off(look(16.0), ahead, None) && takes_off(look(50.0), [0.0; 2], None));
        // Sideways or back with the view up he stays on the ground.
        assert!(!takes_off(look(40.0), [1.0, 0.0], None) && !takes_off(look(40.0), [0.0, -1.0], None));
        // Someone in the air, not one on a kerb nor far up a slope; whatever the view.
        assert!(takes_off(look(-5.0), ahead, Some([0.0, 20.0, 8.0])) && takes_off(look(0.0), ahead, Some([0.0, 1.0, 5.0])));
        assert!(!takes_off(look(40.0), ahead, Some([0.0, 5.0, 0.4])) && !takes_off(look(0.0), ahead, Some([0.0, 50.0, 4.0])));
        // In the air: level about the horizon, then all the way up or down, always at the same speed.
        assert_eq!((dash_way(look(5.0))[2], dash_way(look(-6.0))[2]), (0.0, 0.0));
        for deg in [-89.0, -60.0, -10.0, 10.0, 30.0, 80.0] {
            let w = dash_way(look(deg));
            assert!((len3(w) - 1.0).abs() < 1e-3 && w[2].signum() == f32::signum(deg) && w[2].abs() <= deg.to_radians().sin().abs() + 1e-3, "{deg}: {w:?}");
        }
    }

    /// A dash and the flight in a street: along a wall and under a ceiling, through neither; stopped in a corner.
    #[test]
    fn in_the_air_he_goes_along_what_stands_there() {
        // A wall at y = 10, a ceiling at z = 8, another wall at x = 5.
        let probe = |a: [f32; 3], b: [f32; 3]| {
            let planes = [([0.0, 1.0, 0.0], 10.0), ([0.0, 0.0, 1.0], 8.0), ([1.0, 0.0, 0.0], 5.0f32)];
            let mut best: Option<(f32, [f32; 3])> = None;
            for (n, d) in planes {
                let (u, v): (f32, f32) = ((0..3).map(|i| a[i] * n[i]).sum(), (0..3).map(|i| b[i] * n[i]).sum());
                if u < d && v >= d {
                    let t = (d - u) / (v - u);
                    if best.is_none_or(|x| t < x.0) {
                        best = Some((t, n.map(|c: f32| -c)));
                    }
                }
            }
            best.map(|(t, n)| (add3(a, sub3(b, a), t), n))
        };
        for way in [[0.3, 1.0, 0.1], [0.0, 1.0, 0.0], [0.5, 0.5, 1.0], [0.1, 0.0, 1.0], [1.0, 1.0, 1.0]] {
            let mut p = [0.0f32; 3];
            for _ in 0..400 {
                p = glide_by(p, add3(p, norm3(way), 0.5), probe);
                assert!(p[0] < 5.0 && p[1] < 10.0 && p[2] < 8.0, "{way:?}: {p:?}");
            }
        }
        // Along the wall, not stuck to it.
        let mut p = [-40.0f32, 9.0, 1.0];
        for _ in 0..40 {
            p = glide_by(p, add3(p, norm3([1.0, 0.4, 0.0]), 0.5), probe);
        }
        assert!(p[0] > -25.0, "{p:?}");
    }

    #[test]
    fn a_body_is_thrown_along_the_blow_within_what_the_title_takes() {
        let way = [0.0, 1.0, 0.0];
        for react in [React::Stagger, React::Launch, React::Lift, React::Slam] {
            for push in [0.0, 5.0, 28.0, 55.0, 400.0] {
                let v = thrown_at(react, way, push);
                assert!(v[2] > 0.0 && v[1] >= 0.0 && len3(v) < 31.0, "{react:?} {push}: {v:?}");
            }
        }
        assert!(thrown_at(React::Lift, way, 28.0)[2] > 2.0 * thrown_at(React::Launch, way, 28.0)[2]);
    }

    /// A walk as the title and the pad give it: the guard goes at its first steps, never shows while he moves, and is back
    /// once he has stood still.
    #[test]
    fn the_guard_never_shows_while_he_moves() {
        // (until when, metres a second, stick held): a step asked, the walk, the stick let go while the title still carries
        // him (4.7 m/s seen in the player's session), a slow push under the stick's dead zone, then nothing.
        let legs = [(1_000, 0.0, false), (3_000, 4.7, true), (4_000, 4.7, false), (4_300, 1.5, false), (5_000, 0.0, false), (6_000, 1.2, false), (8_000, 0.0, false)];
        for pass in [15u64, 17, 33, 50] {
            let (mut track, mut shown, mut still, mut x, mut now) = (Track::new(), true, 0u64, 0f32, 0u64);
            let mut moving_since = None;
            while now < 8_000 {
                let (_, v, wants) = *legs.iter().find(|l| now < l.0).unwrap();
                x += v * pass as f32 / 1000.0;
                now += pass;
                let speed = track.speed([x, 0.0, 1.0], now);
                match stance(shown, wants, speed, &mut still, GUARD_BACK_MS, now) {
                    Stance::Leave => shown = false,
                    Stance::Enter => shown = true,
                    Stance::Keep => {}
                }
                moving_since = if v > 0.0 { moving_since.or(Some(now)) } else { None };
                if let Some(since) = moving_since {
                    assert!(!shown || now - since <= 120, "{pass} ms passes: in his guard at {now}, at {v} m/s");
                }
            }
            assert!(shown, "back in his guard");
        }
    }

    #[test]
    fn trembling_on_the_spot_is_not_walking() {
        let (mut track, mut still) = (Track::new(), 0);
        for n in 0..500u64 {
            let p = [0.004 * ((n * 7919) % 5) as f32, 0.0, 1.0 + 0.004 * ((n * 104_729) % 3) as f32];
            assert_eq!(stance(true, false, track.speed(p, n * 16), &mut still, GUARD_BACK_MS, n * 16), Stance::Keep, "{n}");
        }
    }

    #[test]
    fn a_target_s_number_is_its_handle_s() {
        assert_eq!(id_of((0, 0)), 1);
        assert_ne!(id_of((5, 7)), id_of((7, 5)));
        // The handles of the player's sessions of 11/12, 14/12 and 18/12: the first words of two of them have their top bit set.
        for h in [(0x3708_10d8_5b3a_6bb2, 0x2_0003_6b1c_3343), (0x3243_e3e3_20ad_bc8b, 0x2_0003_6b20_6dfb), (0xe06f_697c_f018_3c0e, 0x2_0003_6b1b_461a), (0xde0f_f2db_40c7_d57c, 0x2_0003_6b24_83ff)] {
            assert_eq!(id_of(h) & HELPER_BIT, 0, "{h:x?}");
        }
        assert_ne!(id_of((0xde0f_f2db_40c7_d57c, 0x2_0003_6b24_83ff)), id_of((0xde0f_f2db_40c7_d57c, 0x2_0001_6b24_83fb)));
    }

    /// The player, 12/12, 20:15: "les adversaires meurent avant la fin des techniques". Ten times his life in a sequence:
    /// he lives to the last blow, dies of it alone; broken off, what he was dealt is paid once, whichever way out. (Part of
    /// the test below: the forms' file is read once for the process.)
    fn in_a_sequence_he_lives_to_its_last_blow_and_pays_once() {
        static CALLS: std::sync::Mutex<Vec<(usize, Handle, u64)>> = std::sync::Mutex::new(Vec::new());
        fn call(n: usize, c: *mut NativeCall, answer: u64) {
            // SAFETY: the slots are ours (sixteen words), the result's room too (four).
            unsafe {
                CALLS.lock().unwrap().push((n, (*(*c).args, *(*c).args.add(1)), *(*c).args.add(2)));
                *(*c).result = answer;
            }
        }
        extern "C" fn invincible(c: *mut NativeCall) { call(N_INVINCIBLE, c, 0) }
        extern "C" fn damage(c: *mut NativeCall) { call(N_DAMAGE_PED, c, 0) }
        extern "C" fn falls(c: *mut NativeCall) { call(N_RAGDOLL, c, 1) }
        extern "C" fn health(c: *mut NativeCall) { call(N_HEALTH, c, 200) }
        extern "C" fn dead(c: *mut NativeCall) { call(N_DEAD, c, 0) }
        extern "C" fn somewhere(c: *mut NativeCall) {
            // SAFETY: as above.
            unsafe { (*(*c).result, *(*c).result.add(1)) = (pack(3.0, 4.0), u64::from(1.0f32.to_bits())) };
        }
        let set = [(N_INVINCIBLE, invincible as *const ()), (N_DAMAGE_PED, damage as *const ()), (N_RAGDOLL, falls as *const ()), (N_HEALTH, health as *const ()), (N_DEAD, dead as *const ()), (N_COORDS, somewhere as *const ())];
        for (n, f) in set {
            NATIVE_AT[n].store(f as usize, Ordering::Relaxed);
        }
        let (me, h) = ((1, 2), (0xA1, 0xB2));
        let told = |n: usize| CALLS.lock().unwrap().iter().filter(|c| c.0 == n && c.1 == h).map(|c| c.2).collect::<Vec<_>>();
        let doomed = || GOJO_DOOMED.lock().unwrap().iter().filter(|d| d.0 == h).count();
        let points = forms::all().map_or(3_000.0, |f| f.npc_points);
        let mut f = FIGHT.lock().unwrap_or_else(|e| e.into_inner());
        f.me = me;
        // (the blows, whether the last one comes, dead of it, how many times the title hurts him)
        for (blows, last, dies, hurts) in [(10, true, true, 0), (1, true, false, 1), (1, false, false, 1), (10, false, true, 0), (0, false, false, 0)] {
            CALLS.lock().unwrap().clear();
            GOJO_DOOMED.lock().unwrap().clear();
            f.foes.clear();
            f.thrown.clear();
            f.carry(h, [3.0, 4.0, 1.0], [3.0, 4.0, 2.0], false, 1_000);
            let damage = if blows == 10 { points * 0.9 } else { points * 0.2 };
            for n in 0..blows {
                f.hurt(h, damage, 0.0, React::Stagger, [0.0, 1.0, 0.0], false, me, 1_100 + n);
                f.carry(h, [3.0, 4.0, 1.0], [3.0, 4.0, 2.0], false, 1_100 + n);
            }
            assert!(f.carried.is_some() && doomed() == 0 && told(N_DAMAGE_PED).is_empty() && told(N_INVINCIBLE) == [1], "{blows}: {:?}", told(N_INVINCIBLE));
            if last {
                f.hurt(h, damage, 22.0, React::Slam, [0.0, 1.0, 0.0], false, me, 2_000);
            }
            // Every way out, one after the other: only the first does anything.
            f.drops("over", 2_001);
            f.drops("broken off", 2_002);
            assert!(f.carried.is_none());
            assert_eq!((told(N_INVINCIBLE), doomed(), told(N_DAMAGE_PED).len()), (vec![1, 0], usize::from(dies), hurts), "{blows} {last}");
            if hurts == 1 {
                // A fifth of his life, or two with the last blow.
                assert_eq!(told(N_DAMAGE_PED), [if last { 80 } else { 40 }]);
            }
        }
        GOJO_DOOMED.lock().unwrap().clear();
        (f.foes, f.thrown, f.scene) = (Vec::new(), Vec::new(), false);
        for (n, _) in set {
            NATIVE_AT[n].store(0, Ordering::Relaxed);
        }
    }

    /// A runtime of the test's own: a blow asked plays, hits the one there twice (held, then sent flying), shoots, ends.
    struct Scripted(std::sync::Mutex<(u32, Vec<Body>)>);
    impl remote::Runtime for Scripted {
        fn spend(&self, cost: remote::Cost, _: bool) -> Option<bool> {
            Some(cost.energy < 100.0)
        }
        fn load(&self, _: u32, text: &str) -> bool {
            text == "moves"
        }
        fn step(&self, _: u64, bodies: &[Body], targets: &[Target], _: &[(u32, [f32; 3])]) -> Option<Vec<remote::Answer>> {
            self.one(bodies[0], targets).map(|a| vec![a])
        }
    }
    impl Scripted {
        fn one(&self, body: Body, targets: &[Target]) -> Option<remote::Answer> {
            let mut s = self.0.lock().unwrap();
            if s.0 == BLINKS {
                // Asked, he is behind someone six metres on, two metres too high for this ground.
                let to = add3(body.at, [0.0, 6.0, 2.0], 1.0);
                return Some(if body.pressed & DODGE == 0 {
                    remote::Answer { said: if body.at[1] == 6.0 { vec![Said::Over] } else { vec![] }, ..Default::default() }
                } else {
                    remote::Answer { said: vec![Said::Play { clip: "guard".into(), fade: 0.03, looped: false, set: 1 }, Said::Blink { at: to, way: [0.0, -1.0, 0.0], target: 1 }], busy: true, facing: [0.0, -1.0, 0.0], ..Default::default() }
                });
            }
            if (DASHES..SCENES).contains(&s.0) {
                // As long as its button is held he dashes: level on foot, along his aim in the air.
                let (on, was) = (body.held & DODGE != 0, s.0 != DASHES);
                s.0 = if on { DASHES + 1 } else { DASHES };
                let way = if body.grounded { norm3([body.aim[0], body.aim[1], 0.0]) } else { body.aim };
                let said = match (on, was) {
                    (true, false) => vec![Said::Play { clip: "dash_loop".into(), fade: 0.03, looped: true, set: 1 }],
                    (false, true) => vec![Said::Over],
                    _ => vec![],
                };
                return Some(remote::Answer { said, busy: on, velocity: if on { way.map(|c| c * 30.0) } else { [0.0; 3] }, facing: [0.0, 1.0, 0.0], ..Default::default() });
            }
            if (SCENES..BLINKS).contains(&s.0) {
                // Asked, a scene takes him five metres up in half a second, his effect and his sound at their marks.
                let k = s.0 - SCENES;
                s.0 = if k == 0 && body.pressed & KI == 0 || k == 31 { SCENES } else { s.0 + 1 };
                let said = match k {
                    0 if body.pressed & KI != 0 => vec![Said::Play { clip: "meteor_step1".into(), fade: 0.03, looped: false, set: 1 }, Said::Carry { target: 0, at: [0.0; 3], cut: false }],
                    5 => vec![Said::Cue { name: "impact heavy".into(), at: body.at, way: [0.0, 1.0, 0.0] }, Said::Cue { name: "sound hop".into(), at: body.at, way: [0.0, 1.0, 0.0] }],
                    31 => vec![Said::Over],
                    _ => vec![],
                };
                let on = (1..31).contains(&k);
                return Some(remote::Answer { busy: on || !said.is_empty() && k == 0, aloft: on, velocity: [0.0, 0.0, if on { 10.0 } else { 0.0 }], facing: [0.0, 1.0, 0.0], said, ..Default::default() });
            }
            if s.0 >= CHAINS {
                return Some(chain(&mut s.0, &body));
            }
            s.1.push(body);
            let hit = |ball, react| Said::Hit { ball, target: targets.first().map_or(0, |t| t.id), damage: 280.0, push: 5.0, react, at: [0.0, 1.0, 0.0], way: [0.0, 1.0, 0.0], taken: None, kept: false };
            let ball = remote::Ball { id: 9, at: [0.0, 1.0, 1.0], way: [0.0, 1.0, 0.0], radius: 0.3 };
            let said = match s.0 {
                0 if body.pressed == 0 => return Some(Default::default()),
                0 => vec![Said::Play { clip: "rush_1".into(), fade: 0.08, looped: false, set: 1 }],
                1 => vec![hit(None, React::Stagger)],
                2 => vec![hit(None, React::Launch), Said::Fired { ball: 9, shot: "tap".into(), hand: 0, at: ball.at, way: ball.way }],
                3 => vec![hit(Some(9), React::Stagger), hit(Some(9), React::Stagger)],
                // Over, and another begun in the same pass.
                4 => vec![Said::Over, Said::Play { clip: "rush_2".into(), fade: 0.08, looped: false, set: 1 }],
                _ => vec![Said::Over],
            };
            s.0 += 1;
            Some(remote::Answer { said, balls: if s.0 == 3 { vec![ball] } else { vec![] }, busy: s.0 < 6, velocity: [0.0, 1.0, 0.0], facing: [0.0, 1.0, 0.0], ..Default::default() })
        }
    }

    /// From this state on, the test's runtime makes chains: a press begins one, 40 steps of it (runs of ten with their
    /// stops, aimed a little up as at someone taller), then over.
    const CHAINS: u32 = 1_000;
    const BLINKS: u32 = 999;
    const SCENES: u32 = 900;
    const DASHES: u32 = 800;

    fn chain(n: &mut u32, body: &Body) -> remote::Answer {
        let said = match *n - CHAINS {
            0 if body.pressed == 0 => return Default::default(),
            0 => vec![Said::Play { clip: "rush_1".into(), fade: 0.08, looped: false, set: 1 }],
            40 => vec![Said::Over],
            _ => vec![],
        };
        let k = *n - CHAINS;
        *n = if k == 40 { CHAINS } else { *n + 1 };
        let runs = k % 20 < 10;
        remote::Answer { said, busy: k < 40, velocity: if runs { body.aim.map(|c| c * 24.0) } else { [0.0; 3] }, facing: [0.0, 1.0, 0.0], ..Default::default() }
    }

    /// A title with one character: the ground's height under him, the metre it adds to the height asked, and the body
    /// left where it was put when it is let go (as in the player's session of 12/12).
    static TITLE: std::sync::Mutex<([f32; 3], fn(f32, f32) -> f32)> = std::sync::Mutex::new(([0.0; 3], |_, _| 0.0));

    extern "C" fn title_coords(c: *mut NativeCall) {
        let at = TITLE.lock().unwrap().0;
        // SAFETY: the result's room is ours (four words).
        unsafe { (*(*c).result, *(*c).result.add(1)) = (pack(at[0], at[1]), u64::from(at[2].to_bits())) };
    }
    extern "C" fn title_set_coords(c: *mut NativeCall) {
        // SAFETY: the slots are ours (sixteen words).
        let (xy, z) = unsafe { (*(*c).args.add(2), *(*c).args.add(3)) };
        TITLE.lock().unwrap().0 = [f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32), f32::from_bits(z as u32) + 1.027];
    }
    extern "C" fn title_ground(c: *mut NativeCall) {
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

    /// The whole pass, sixty chains on each ground, in a title that adds its metre: he ends each where a man stands.
    fn chains_on(ground: fn(f32, f32) -> f32, now: &mut u64, run: &Scripted) {
        run.0.lock().unwrap().0 = CHAINS;
        *TITLE.lock().unwrap() = ([0.0, 0.0, ground(0.0, 0.0) + 1.0], ground);
        let over = || {
            let at = TITLE.lock().unwrap().0;
            at[2] - ground(at[0], at[1])
        };
        let combo = 1u64 << F::GokuCombo as u32;
        for n in 0..60 {
            let mut highest = 0f32;
            for k in 0..60 {
                *now += 17;
                step(if k == 0 { combo } else { 0 }, 1, false, (1, 2), *now, &mut Vec::new());
                highest = highest.max((over() - 1.0).abs());
            }
            assert!(!busy(), "chain {n}");
            assert!(highest < 0.08, "chain {n}: {highest} m from where he stands");
        }
    }

    /// Only who strikes shouts: who falls or guards does not, though his clips end the same way.
    #[test]
    fn who_falls_does_not_shout_as_if_he_struck() {
        assert!(["heavy_up_hit", "rasengan_hit", "far_hit"].iter().all(|c| gives(c)));
        assert!(!["ground_hit", "guard_hit", "ground_bounce", "rush_1"].iter().any(|c| gives(c)));
    }

    /// The whole pass against a title that answers only where things are: nothing waits for itself, the body is taken and
    /// given back, a ball that struck is gone, and the second hit of the same ball is nobody's.
    #[test]
    fn a_fight_takes_the_body_and_gives_it_back() {
        extern "C" fn somewhere(c: *mut NativeCall) {
            // SAFETY: the result's room is ours (four words).
            unsafe { *(*c).result = pack(3.0, 4.0) };
            unsafe { *(*c).result.add(1) = 1.0f32.to_bits() as u64 };
        }
        // The title's natives stand in for one test at a time.
        let _one = crate::modgame::tests::GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let folder = std::env::temp_dir().join(format!("vicesouls-fight-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("anims")).unwrap();
        std::fs::write(folder.join("forms.toml"), "schema = 1\n[form.ssj]\nstyle = \"t\"\nmoves = \"t.toml\"\nguard = \"gk_t_guard\"\nhover = \"gk_t_hover\"\n").unwrap();
        std::fs::write(folder.join("t.toml"), "moves").unwrap();
        // SAFETY (edition 2024): no other test reads the first; the second as the plugin's test of its menu sets it (read
        // once for the whole process: whichever of the two runs first, the menu is there).
        unsafe {
            std::env::set_var("LARP_GOKU_ANIMS", folder.join("anims"));
            std::env::set_var("LARP_MOD_MENU", "1");
        }
        static RUN: Scripted = Scripted(std::sync::Mutex::new((0, Vec::new())));
        remote::install(&RUN);
        NATIVE_AT[N_COORDS].store(somewhere as *const () as usize, Ordering::Relaxed);
        let mut orbs = Vec::new();
        let mut pass = |fun: u64, taken: bool, now: u64| step(fun, 1, taken, (1, 2), now, &mut orbs);
        assert!(pass(0, false, 1_000) && !busy());
        assert!(!step(0, 0, false, (1, 2), 1_000, &mut Vec::new()), "BASE is not in this file: the plugin's own");
        let combo = 1u64 << F::GokuCombo as u32;
        for n in 0..5 {
            assert!(pass(if n == 0 { combo } else { 0 }, false, 1_020 + n * 20));
            assert!(busy(), "{n}");
        }
        assert!(features::fighting());
        assert!(pass(0, false, 1_200) && !busy() && !features::fighting());
        let seen = RUN.0.lock().unwrap();
        assert!(seen.1.iter().any(|b| b.pressed == STRIKE && b.set == 1 && b.at == [3.0, 4.0, 1.0]));
        drop(seen);
        for (n, f) in [(N_COORDS, title_coords as *const ()), (N_SET_COORDS, title_set_coords as *const ()), (N_GROUND_Z, title_ground as *const ())] {
            NATIVE_AT[n].store(f as usize, Ordering::Relaxed);
        }
        let mut now = 10_000;
        FIGHT.lock().unwrap().view = norm3([0.1, 1.0, 0.25]);
        chains_on(|_, _| 4.19, &mut now, &RUN);
        // A slope of 25 degrees, waves, and a wall he comes to: never over them, never through them.
        chains_on(|_, y| 10.0 + 0.466 * y, &mut now, &RUN);
        chains_on(|x, y| (x * 0.2).sin() + (y * 0.2).cos(), &mut now, &RUN);
        chains_on(|_, y| if y > 12.0 { 3.0 } else { 0.0 }, &mut now, &RUN);
        assert!(TITLE.lock().unwrap().0[1] <= 12.0, "through the wall");
        // Behind someone at once: on the ground there, and where the runtime is told he is at the pass after.
        *TITLE.lock().unwrap() = ([0.0, 0.0, 5.19], |_, y| if y > 3.0 { 4.6 } else { 4.19 });
        RUN.0.lock().unwrap().0 = BLINKS;
        // By the key itself (12/12: it was told held, never pressed, and no dash came of it), once a press.
        features::set_goku_skin(true);
        for n in 0..20 {
            now += 17;
            features::move_keys_in(|k| k == features::DASH_KEY && n < 8);
            step(0, 1, false, (1, 2), now, &mut Vec::new());
            let at = TITLE.lock().unwrap().0;
            assert!(at[1] == 6.0 && (at[2] - 5.6).abs() < 0.05, "{n}: {at:?}");
        }
        assert!(!busy());
        features::set_goku_skin(false);
        // A scene takes him up from the ground and leaves him there: he flies from where he is, no higher.
        *TITLE.lock().unwrap() = ([0.0, 0.0, 5.19], |_, _| 4.19);
        RUN.0.lock().unwrap().0 = SCENES;
        FIGHT.lock().unwrap().scene = true;
        for n in 0..40 {
            now += 17;
            step(if n == 0 { 1u64 << F::GokuKiBlast as u32 } else { 0 }, 1, false, (1, 2), now, &mut Vec::new());
        }
        let up = TITLE.lock().unwrap().0[2];
        assert!(!busy() && features::goku_flying() && (9.5..10.5).contains(&up), "{up}");
        flight_step(1, 2, now + 17, false);
        assert!((TITLE.lock().unwrap().0[2] - up).abs() < 0.01);
        flight_switch(false, 1, 2, now + 34);
        assert!((TITLE.lock().unwrap().0[2] - 5.21).abs() < 0.005);
        now += 60;
        RUN.0.lock().unwrap().0 = CHAINS;
        // Off the ground and back, sixty times: the flight ends where he stands, and a chain in the air stays up there.
        *TITLE.lock().unwrap() = ([0.0, 0.0, 5.19], |_, _| 4.19);
        for n in 0..60 {
            now += 17;
            flight_switch(true, 1, 2, now);
            let mut last = TITLE.lock().unwrap().0[2];
            // Up by himself, smoothly, never faster than the take-off.
            for _ in 0..60 {
                now += 17;
                flight_step(1, 2, now, false);
                let z = TITLE.lock().unwrap().0[2];
                assert!((-0.001..0.2).contains(&(z - last)), "{last} {z}");
                last = z;
            }
            let up = TITLE.lock().unwrap().0[2];
            // Three metres over where he stood: each landing sets him two centimetres over the ground, never more.
            let stood = if n == 0 { 5.19 } else { 5.21 };
            assert!((up - stood - 3.0).abs() < 0.03, "{up}");
            for k in 0..60 {
                now += 17;
                step(if k == 0 { combo } else { 0 }, 1, false, (1, 2), now, &mut Vec::new());
                flight_step(1, 2, now, busy());
            }
            assert!(!busy());
            flight_switch(false, 1, 2, now);
            let at = TITLE.lock().unwrap().0[2];
            assert!((at - 5.21).abs() < 0.005, "{at}");
        }
        // Dashes, the flight never asked: level he stays on foot; looking up he takes off and stays up there, and again;
        // looking down he comes back to the ground and runs on along it.
        RUN.0.lock().unwrap().0 = DASHES;
        features::set_goku_skin(true);
        *TITLE.lock().unwrap() = ([0.0, 0.0, 5.19], |_, _| 4.19);
        let mut dash = |deg: f32, passes: u32| {
            for n in 0..passes + 3 {
                now += 17;
                FIGHT.lock().unwrap().view = [0.0, deg.to_radians().cos(), deg.to_radians().sin()];
                features::move_keys_in(|k| k == features::DASH_KEY && n < passes);
                step(0, 1, false, (1, 2), now, &mut Vec::new());
                flight_step(1, 2, now, busy());
            }
            assert!(!busy());
            (TITLE.lock().unwrap().0, features::goku_flying())
        };
        let (at, flies) = dash(0.0, 30);
        assert!(!flies && at[1] > 10.0 && (at[2] - 5.2).abs() < 0.03, "{at:?}");
        let (high, flies) = dash(40.0, 30);
        assert!(flies && high[2] > 11.0, "{high:?}");
        let (at, flies) = dash(0.0, 30);
        assert!(flies && (at[2] - high[2]).abs() < 0.01 && at[1] > high[1] + 10.0, "level up there, no higher: {at:?}");
        let (at, flies) = dash(-50.0, 60);
        assert!(!flies && (at[2] - 5.2).abs() < 0.03, "{at:?}");
        features::set_goku_skin(false);
        for n in [N_COORDS, N_SET_COORDS, N_GROUND_Z] {
            NATIVE_AT[n].store(0, Ordering::Relaxed);
        }
        in_a_sequence_he_lives_to_its_last_blow_and_pays_once();
        let _ = std::fs::remove_dir_all(folder);
    }
}
