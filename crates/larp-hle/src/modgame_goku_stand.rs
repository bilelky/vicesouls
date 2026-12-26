//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/JOJO_IMPLEMENTATION.md): the Stands of the two who fight, shown: second bodies,
//! each with its model, its movements and its place, drawn beside their users and told to the combat runtime, whose blows
//! leave from them and may strike them. What a Stand does with each movement of its user: `larp_modmenu::stands`.
use super::*;
use larp_modmenu::clips::{Phase, STANDS, Skeleton};
use larp_modmenu::stands::{self, Stand};

/// It stays so long after its last blow when nobody called it (ms), and takes so long to go.
const STAYS_MS: u64 = 2_600;
const GOES_MS: u64 = 300;
/// How far before itself its fists reach (metres).
const REACH: f32 = 1.2;
/// So far before its user it stands between him and who strikes; farther than the other from him, it is somebody else's.
const AHEAD: f32 = 0.5;
const NEAR: f32 = 3.0;
/// How wide it is for who strikes it.
const WIDE: f32 = 0.4;

#[derive(Default)]
struct Out {
    /// Since when it is there; when it began to go.
    here: Option<u64>,
    goes: Option<u64>,
    /// Asked to stay, until asked to go.
    called: bool,
    /// Until when it stays.
    until: u64,
    /// From its user: to his right, before him, up.
    off: [f32; 3],
    at: [f32; 3],
    front: [f32; 3],
    clip: String,
    model: Option<u32>,
    last: u64,
    /// How far into its movement (ms) time stopped for it.
    still: Option<f32>,
}

static OUT: std::sync::Mutex<[Out; 2]> = std::sync::Mutex::new([Out::NEW, Out::NEW]);

impl Out {
    const NEW: Out = Out { here: None, goes: None, called: false, until: 0, off: [0.0; 3], at: [0.0; 3], front: [0.0, 1.0, 0.0], clip: String::new(), model: None, last: 0, still: None };

    fn plays(&mut self, who: usize, stand: &Stand, what: &str, looped: bool, fade: u64, now: u64) {
        let name = format!("gk_{}_{what}", stand.style);
        if self.clip != name && STANDS[who].play_phase(&name, now, now, Phase { speed: 1.0, looped, fade, out: 120, planted: false }) {
            self.clip = name;
        }
    }
}

/// What its user does at this pass.
pub(super) struct User<'a> {
    /// 0: the player; 1: the one he fights.
    pub who: usize,
    pub form: usize,
    pub at: [f32; 3],
    pub front: [f32; 3],
    /// The movement the runtime has him in, how far into it (ms), whether it goes round.
    pub what: Option<&'a str>,
    pub ms: f32,
    /// The one he is at.
    pub foe: Option<[f32; 3]>,
    /// He is out of sight, or out of the fight.
    pub gone: bool,
}

/// Asked to stay out or to go (its user's own call); the other way round when it is not said.
pub(super) fn call(who: usize, on: Option<bool>) -> bool {
    let mut out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let o = &mut out[who];
    o.called = on.unwrap_or(!o.called);
    if !o.called {
        o.until = 0;
    }
    o.called
}

pub(super) fn called(who: usize) -> bool {
    OUT.lock().unwrap_or_else(|e| e.into_inner())[who].called
}

/// Nobody has one any more: at once.
pub(super) fn clear(who: usize) {
    OUT.lock().unwrap_or_else(|e| e.into_inner())[who] = Out::NEW;
    STANDS[who].clear();
}

/// Where it is and how wide, for the runtime.
pub(super) fn other(who: usize) -> Option<([f32; 3], f32)> {
    let out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    out[who].here.filter(|_| out[who].goes.is_none()).map(|_| (out[who].at, WIDE))
}

/// Where a blow meant for `on`, its user, meets them: on the Stand that has gone ahead of him, as in an exchange of barrages;
/// never on the one that waits beside him.
pub(super) fn meets(who: usize, on: [f32; 3]) -> [f32; 3] {
    let out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let out = &out[who];
    let there = out.here.is_some() && out.goes.is_none() && out.off[1] > AHEAD && (0..3).map(|i| (out.at[i] - on[i]).powi(2)).sum::<f32>() < NEAR * NEAR;
    if there { out.at } else { on }
}

/// What it did at a pass, for what is heard and seen of it.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(super) enum Seen {
    Comes([f32; 3]),
    Goes([f32; 3]),
}

/// One pass of it.
pub(super) fn step(u: User, now: u64) -> Option<Seen> {
    let Some(stand) = stands::of(u.form).filter(|_| !u.gone) else {
        clear(u.who);
        return None;
    };
    let mut out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let o = &mut out[u.who];
    let passed = now.saturating_sub(std::mem::replace(&mut o.last, now)).min(100);
    let dt = passed as f32 / 1000.0;
    match stop::holds() {
        // Time stands still for its user: for it too, where it is, in the middle of what it does, whatever time it had left.
        Some(who) if who == u.who && o.here.is_some() => {
            for t in [&mut o.here, &mut o.goes].into_iter().flatten().chain([&mut o.until]) {
                *t += passed;
            }
            let ms = o.still.or_else(|| STANDS[u.who].moment(now).map(|m| m.1)).unwrap_or_default();
            o.still = Some(ms);
            STANDS[u.who].seek(ms);
            return None;
        }
        // It stays beside who stops it.
        Some(_) if o.here.is_some() && o.goes.is_none() => o.until = o.until.max(now + STAYS_MS),
        _ => {}
    }
    if o.still.take().is_some() {
        // Its movement goes on by itself again.
        o.clip.clear();
    }
    let what = u.what.filter(|w| stand.plays(w));
    let acts = what.is_some_and(|w| stand.acts(w));
    if acts {
        o.until = now + STAYS_MS;
    }
    let side = [u.front[1], -u.front[0], 0.0];
    let far = u.foe.map(|f| (f[0] - u.at[0]).hypot(f[1] - u.at[1]));
    let to = what.map_or(stand.rest, |w| stand.toward(w, u.ms, far, REACH));
    let mut seen = None;
    let wanted = o.called || now < o.until;
    let first = wanted && o.here.is_none();
    if first {
        (o.here, o.goes, o.model) = (Some(now), None, stands::model(u.form));
        // Out of him, where its blow asks, or at his shoulder.
        o.off = if acts { to } else { stand.rest };
        o.clip.clear();
        if !acts {
            o.plays(u.who, stand, "in", false, 0, now);
        }
    } else if wanted && o.goes.take().is_some() {
        o.clip.clear();
    }
    o.here?;
    if !wanted && o.goes.is_none() {
        o.goes = Some(now);
        o.plays(u.who, stand, "out", false, 80, now);
        seen = Some(Seen::Goes(o.at));
    }
    if o.goes.is_some_and(|g| now.saturating_sub(g) >= GOES_MS) {
        *o = Out { called: false, last: now, ..Out::NEW };
        STANDS[u.who].clear();
        return seen;
    }
    // In a scene it is where that has it, at once: what moves there, its own movement moves.
    let placed = what.is_some_and(|w| stand.placed(w));
    let pace = if acts { 45.0 } else { 9.0 };
    let k = if placed { 1.0 } else { 1.0 - (-dt * pace).exp() };
    o.off = std::array::from_fn(|i| o.off[i] + (to[i] - o.off[i]) * k);
    o.at = add3(add3([u.at[0], u.at[1], u.at[2] + o.off[2]], side, o.off[0]), u.front, o.off[1]);
    // At someone, it looks at him; else as its user.
    let way = u.foe.filter(|_| acts && !placed && o.off[1] > 0.0).map(|f| norm3([f[0] - o.at[0], f[1] - o.at[1], 0.0]));
    let way = way.filter(|w| w.iter().all(|v| v.is_finite()) && w[0] * u.front[0] + w[1] * u.front[1] > 0.5).unwrap_or(u.front);
    let flat = norm3(std::array::from_fn(|i| o.front[i] + (way[i] - o.front[i]) * if first || placed { 1.0 } else { (dt * 18.0).min(1.0) }));
    o.front = if flat.iter().all(|v| v.is_finite()) { flat } else { u.front };
    if first {
        seen = Some(Seen::Comes(o.at));
    }
    if o.goes.is_none() {
        let coming = o.clip.ends_with("_in") && o.here.is_some_and(|h| now.saturating_sub(h) < 500);
        match what {
            Some(w) => {
                o.plays(u.who, stand, w, false, if first || placed { 0 } else { 60 }, now);
                STANDS[u.who].seek(u.ms);
            }
            None if !coming => o.plays(u.who, stand, "guard", true, 160, now),
            None => {}
        }
    }
    seen
}

/// What each does now and how it stands, for what its movements let out.
pub(super) fn bearers() -> Vec<(usize, String, f32, bool, Skeleton, [f32; 2])> {
    let now = waypoint_clock();
    let out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let one = |who: usize| {
        let o = &out[who];
        o.here.filter(|_| who == 0 || !shots::on(now))?;
        let (clip, ms, ended) = STANDS[who].moment(now)?;
        let drawn = STANDS[who].drawn(now)?;
        let way = [o.front[0], o.front[1]];
        let mut joints: Skeleton = [o.at; larp_modmenu::scene::JOINTS.len()];
        larp_modmenu::clips::place(&mut joints, &drawn.pose, way, 1.0);
        Some((who, clip, ms, ended, joints, way))
    };
    (0..2).filter_map(one).collect()
}

/// Their bodies for the drawing of this pass.
pub(in crate::modgame) fn puppets() -> Vec<(u32, Skeleton, Option<larp_modmenu::scene::Turned>, usize)> {
    let now = waypoint_clock();
    let out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let one = |who: usize| {
        let o = &out[who];
        o.here.filter(|_| who == 0 || !shots::on(now))?;
        let drawn = STANDS[who].drawn(now)?;
        let way = [o.front[0], o.front[1]];
        let mut joints: Skeleton = [o.at; larp_modmenu::scene::JOINTS.len()];
        larp_modmenu::clips::place(&mut joints, &drawn.pose, way, 1.0);
        let turned = drawn.world.as_ref().map(|(w, share)| larp_modmenu::clips::turned(w, way, [o.at[0], o.at[1], o.at[2] + drawn.pose[0][2]], *share));
        Some((o.model?, joints, turned, who))
    };
    (0..2).filter_map(one).collect()
}
