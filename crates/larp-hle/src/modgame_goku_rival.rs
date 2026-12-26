//! LOCAL (VICE SOULS, 12/12/2026, docs/custom/BOSS_BATTLES.md): the one he fights (CUSTOM BATTLE in the menu). A fighter of
//! the combat runtime's exactly as he is: the same moveset, the same rules, the same commands of the runtime done here;
//! only its buttons are pressed by the runtime's pilot rather than by a pad. It is no character of the title's: a body of
//! ours, drawn on our joints, moved over the ground the title knows. Nothing of the title's hurts it, and what it does to
//! the player is counted by the runtime in the moveset's points, never on the title's character.
use super::sound::{its_hum, its_moment, its_place, its_sound_or};
use super::*;
use larp_modmenu::battle;
use larp_modmenu::clips::{Phase, RIVAL as PLAYER, Skeleton};
use larp_modmenu::remote::{Answer, Body, Pilot, React, Said, Target, Thrown, Wound};
use larp_modmenu::{clips, fighters, forms, hud};

type Handle = (u64, u64);

/// The player's number and its own for the runtime; the handle it goes by among those of the title's.
pub(super) const HIM: u32 = 1;
const ID: u32 = 2;
pub(super) const HANDLE: Handle = (0x5649_4345, 0);
/// Its number among the targets (`fight::id_of`).
const BODY: u64 = HANDLE.0;

/// How far before him it is put (metres); past the second from him it is put there again (he left, the title moved him).
const BEFORE: f32 = 6.0;
const LEFT_BEHIND: f32 = 110.0;
/// The end is shown this long, then both are whole again.
const END_MS: u64 = 6_000;
/// It goes up after him when he flies this much higher, and comes down when he is on the ground; how fast.
const FOLLOWS_UP: f32 = 2.0;
const CLIMBS: f32 = 9.0;
/// The least between the two when neither does anything (metres).
const ROOM: f32 = 0.9;

/// A beam of its own between its hands, then out of them.
struct Ray {
    /// The action's name before its parts (`kame`), the effect, its scale.
    what: String,
    card: String,
    scale: f32,
    way: [f32; 3],
    head: Option<[f32; 3]>,
    ball: Option<u32>,
    /// How far a duel won had already brought it.
    reached: f32,
}

/// Its beam, for his to meet.
pub(super) struct Beam {
    pub from: [f32; 3],
    pub way: [f32; 3],
    pub head: Option<[f32; 3]>,
    /// What it does.
    pub worth: f32,
}

/// It takes another form: the one it goes to, since when, whether it has it.
struct Turn {
    to: usize,
    began: u64,
    changed: bool,
}

/// It waits this long for a moment of its own before it transforms whatever it does (ms); then what that lasts.
const TURN_WAITS_MS: u64 = 1_500;
const TURN_GATHERS_MS: u64 = 2_000;
/// It does not answer a beam nearer than that (m): its own would come too late.
const ANSWERS_FROM: f32 = 8.0;

struct Shot {
    number: u32,
    ball: Ball,
    charged: bool,
}

struct Rival {
    /// Its moveset has just made it this other form.
    becomes: Option<usize>,
    form: usize,
    style: String,
    /// The movesets' styles by their number.
    styles: Vec<String>,
    at: [f32; 3],
    front: [f32; 3],
    /// Up there by itself, not thrown.
    flies: bool,
    busy: bool,
    /// Where its beam and his meet, the way its own goes.
    clash: Option<([f32; 3], [f32; 3])>,
    /// He gathers a beam: when it asks for its own.
    answers: Option<u64>,
    /// Its life is low enough for another form, since when; the one it takes.
    due: Option<u64>,
    turn: Option<Turn>,
    thrown: Thrown,
    clip: String,
    tank: remote::Tank,
    charge: f32,
    recharging: bool,
    tilt: f32,
    shots: Vec<Shot>,
    ray: Option<Ray>,
    effect: Option<cards::Worn>,
    origin: Option<([f32; 3], [f32; 3])>,
    away: Option<u64>,
    /// The ball of its scene, held off by him.
    grip: Option<fight::Grip>,
    wound: Option<Wound>,
    landed: Vec<(u32, [f32; 3])>,
    /// Both made whole at the next pass; when one of them was out, and whether he won.
    whole: bool,
    over: Option<(u64, bool)>,
    last: u64,
}

static RIVAL: std::sync::Mutex<Option<Rival>> = std::sync::Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Rival) -> T) -> Option<T> {
    RIVAL.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(f)
}

/// What the runtime is told of it at a pass.
pub(super) struct Ready {
    pub body: Body,
    pub target: Target,
    pub at: [f32; 3],
    /// Both are to be whole again.
    pub whole: bool,
}

/// One of its palms as drawn.
fn palm(at: [f32; 3], front: [f32; 3], right: bool, now: u64) -> [f32; 3] {
    let side = [front[1], -front[0], 0.0];
    let drawn = PLAYER.drawn(now).and_then(|d| clips::palm(&d.pose, right).map(|(p, _)| add3(add3([at[0], at[1], at[2] + p[2]], side, p[0] - d.pose[0][0]), front, p[1] - d.pose[0][1])));
    drawn.unwrap_or_else(|| add3(add3([at[0], at[1], at[2] + 0.35], front, 0.6), side, if right { 0.3 } else { -0.3 }))
}

/// Whether the way from one place to the other is free (the title's walls, cars and people, not the player).
fn free(kinds: u64, c: Handle, from: [f32; 3], to: [f32; 3]) -> bool {
    let far = len3(sub3(to, from));
    let way = norm3(sub3(to, from));
    gojo_probe_of(kinds, c, from, add3(to, way, 0.4)).is_none_or(|(hit, _)| len3(sub3(hit, from)) >= far + 0.35)
}

/// Where it stands before him, on the ground there, nearer when a wall is in the way.
fn before(c: Handle, at: [f32; 3], front: [f32; 3]) -> [f32; 3] {
    let mut far = BEFORE;
    if let Some((hit, _)) = gojo_probe(c.0, c.1, at, add3(at, front, BEFORE + 0.6)) {
        far = (len3(sub3(hit, at)) - 0.6).clamp(1.2, BEFORE);
    }
    let to = add3(at, front, far);
    match ground::ground_or_over(c, to) {
        Some(g) => [to[0], to[1], g + ground::stand()],
        None => to,
    }
}

/// The fight is on with this moveset (`set`; `styles` by their numbers), him at `at`: its body for the runtime.
#[allow(clippy::too_many_arguments)]
pub(super) fn ready(own: &forms::Form, set: u32, styles: Vec<String>, c: Handle, at: [f32; 3], front: [f32; 3], stops: bool, now: u64) -> Ready {
    let mut slot = RIVAL.lock().unwrap_or_else(|e| e.into_inner());
    let asked = battle::take_reset();
    let form = battle::form();
    if slot.is_none() {
        tracing::info!(form, style = own.style, level = battle::level(), life = battle::life(), "mod menu: BATTLE on");
    }
    let r = slot.get_or_insert_with(|| Rival {
        form,
        style: own.style.clone(),
        styles: Vec::new(),
        at,
        front,
        flies: false,
        busy: false,
        clash: None,
        answers: None,
        due: None,
        turn: None,
        thrown: Thrown::No,
        clip: String::new(),
        tank: Default::default(),
        charge: 0.0,
        recharging: false,
        tilt: 0.0,
        shots: Vec::new(),
        ray: None,
        effect: None,
        origin: None,
        away: None,
        grip: None,
        wound: None,
        landed: Vec::new(),
        whole: true,
        over: None,
        last: now,
        becomes: None,
    });
    r.styles = styles;
    if (r.turn.as_ref().is_some_and(|t| t.changed && t.to == form) || r.becomes.take() == Some(form)) && r.form != form {
        // It has transformed: the same fight goes on.
        (r.form, r.style) = (form, own.style.clone());
    } else if r.form != form || r.style != own.style {
        (r.form, r.style, r.whole) = (form, own.style.clone(), true);
        cards::on_body(if form == 1 { "turn_ssj" } else { "turn" }, 1, r.at, 0.8);
    }
    let lost = len3(sub3(r.at, at)) > LEFT_BEHIND || !r.at.iter().all(|v| v.is_finite());
    if asked || r.over.is_some_and(|o| now.saturating_sub(o.0) > END_MS) {
        r.whole = true;
    }
    if r.whole {
        (r.due, r.turn, r.clash, r.answers) = (None, None, None, None);
        battle::rises(None);
    }
    if r.whole || lost {
        (r.at, r.front) = (before(c, at, front), front.map(|v| -v));
        (r.flies, r.wound) = (false, None);
        if r.whole {
            r.over = None;
        }
        tracing::info!(at = ?r.at, whole = r.whole, "mod menu: BATTLE, it is put before him");
    }
    let whole = std::mem::take(&mut r.whole);
    let floor = ground::ground_or_over(c, r.at).map_or(r.at[2], |g| g + ground::stand());
    let way = norm3(sub3(at, r.at));
    let ask = r.answers.filter(|t| now >= *t).map(|_| 0);
    if ask.is_some() {
        r.answers = None;
    }
    #[cfg(test)]
    let ask = arena::ITS_ASK.lock().unwrap_or_else(|e| e.into_inner()).take().or(ask);
    let body = Body {
        ask,
        broken: r.turn.is_some(),
        fearless: r.turn.is_some(),
        paused: r.clash.is_some(),
        id: ID,
        body: BODY,
        set,
        whole,
        endless: battle::endless(),
        life: battle::life(),
        floor,
        pilot: if stops || r.over.is_some() { Pilot::Still } else { battle::pilot() },
        level: battle::level(),
        tireless: battle::ki_free(),
        grounded: !r.flies && r.at[2] - floor < 0.3,
        at: r.at,
        facing: r.front,
        aim: if way.iter().all(|v| v.is_finite()) { way } else { r.front },
        hands: [palm(r.at, r.front, true, now), palm(r.at, r.front, false, now)],
        wound: r.wound.take(),
        other: stand::other(1),
        shows: called::shows(battle::model()),
        wall: if forms::can(form).walls { fight::wall_at(c, r.at, r.front) } else { [0.0; 3] },
        ..Default::default()
    };
    Ready { body, target: Target { id: BODY, thing: false, radius: 0.4, at: r.at, facing: r.front }, at: r.at, whole }
}

/// Where it has put the player, changing places with him, and which way he looks.
static MOVED: std::sync::Mutex<Option<([f32; 3], [f32; 3])>> = std::sync::Mutex::new(None);

pub(super) fn moved_him() -> Option<([f32; 3], [f32; 3])> {
    MOVED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// He has changed places with it: it is there now.
pub(super) fn put(at: [f32; 3], way: [f32; 3]) {
    with(|r| {
        r.at = at;
        let flat = norm3([way[0], way[1], 0.0]);
        if flat.iter().all(|v| v.is_finite()) {
            r.front = flat;
        }
    });
}

/// What met a wall since the last pass, for the runtime.
pub(super) fn landed() -> Vec<(u32, [f32; 3])> {
    with(|r| std::mem::take(&mut r.landed)).unwrap_or_default()
}

/// Where it is, when the fight is on.
pub(super) fn there() -> Option<[f32; 3]> {
    with(|r| r.at)
}

/// What one of his own techniques (not the runtime's) does to it, told at the next pass.
pub(super) fn wounded(points: f32, react: React, push: f32, way: [f32; 3]) {
    with(|r| {
        // The heaviest of those of a same pass.
        if r.wound.is_none_or(|w| w.points < points) {
            r.wound = Some(Wound { points, by: HIM, react, push, way });
            tracing::info!(points, push, ?react, "mod menu: BATTLE, one of his own techniques reaches it");
        }
    });
}

/// Its beam, when it has one out.
pub(super) fn beam() -> Option<Beam> {
    let now = waypoint_clock();
    with(|r| {
        let ray = r.ray.as_ref().filter(|x| x.ball.is_some())?;
        let own = forms::form(r.form)?;
        let tech = if ray.what == "superkame" { own.superkame.clone() } else if ray.what == "instant" { own.instant.clone() } else { None }.or(own.kame.clone());
        let (right, left) = (palm(r.at, r.front, true, now), palm(r.at, r.front, false, now));
        // Half charged: as its moveset has it fire.
        Some(Beam { from: add3(right, sub3(left, right), 0.5), way: ray.way, head: ray.head, worth: tech.map_or(7_000.0, |k| k.damage * (1.0 + (k.full_scale - 1.0) * 0.5)) })
    })
    .flatten()
}

/// Its beam and his meet at `meet`: it holds its own there, `way`.
pub(super) fn clash(meet: [f32; 3], way: [f32; 3]) {
    with(|r| {
        r.clash = Some((meet, way));
        if let Some(ray) = r.ray.as_mut() {
            ray.head = Some(meet);
        }
    });
}

/// That is over. `won`: by him, its beam is no more.
pub(super) fn clash_over(won: bool) {
    with(|r| {
        let Some((meet, _)) = r.clash.take() else { return };
        // What it does is shown again as it was.
        let was = std::mem::take(&mut r.clip);
        let Some(ray) = r.ray.as_mut() else { return };
        if !won {
            ray.reached = len3(sub3(meet, r.at));
            let name = format!("gk_{}_{}_beam", r.style, ray.what);
            PLAYER.play_phase(&name, waypoint_clock(), waypoint_clock(), Phase { speed: 1.0, looped: true, fade: 120, out: 200, planted: true });
            r.clip = name;
            return;
        }
        r.clip = was;
        if let Some(n) = ray.ball.take() {
            r.landed.push((n, meet));
        }
        r.beams("");
    });
}

/// He gathers a beam before it: it may answer with its own, the better it is.
pub(super) fn sees_a_beam() {
    let now = waypoint_clock();
    let him = PLAYER_AT.lock().map_or([0.0; 3], |p| *p);
    with(|r| {
        let far = len3(sub3(r.at, him));
        let good = battle::level();
        if battle::pilot() == Pilot::Fight && r.over.is_none() && r.turn.is_none() && (ANSWERS_FROM..60.0).contains(&far) && sukuna_random() < 0.2 + 0.6 * good {
            r.answers = Some(now + 80 + (320.0 * (1.0 - good)) as u64);
            tracing::info!(far, "mod menu: BATTLE, it answers his beam with its own");
        }
    });
}

/// Where he was at the last pass.
static PLAYER_AT: std::sync::Mutex<[f32; 3]> = std::sync::Mutex::new([0.0; 3]);

/// Wounded if it is within `radius` of `at`, sent away from there.
pub(super) fn blast(at: [f32; 3], radius: f32, points: f32, react: React, push: f32) {
    if let Some(p) = there().filter(|p| len3(sub3(*p, at)) <= radius) {
        let way = norm3(sub3(p, at));
        wounded(points, react, push, if way.iter().all(|v| v.is_finite()) { way } else { [0.0, 0.0, 1.0] });
    }
}

/// The fight is over, or SKIN GOKU off: nothing of it left.
pub(super) fn end() {
    let Some(mut r) = RIVAL.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    r.quiet();
    battle::rises(None);
    PLAYER.clear();
    stand::clear(1);
    called::clear(1);
    doubles::clear(1);
    marks::clear(1);
    things::clear(1);
    curse::clear();
    hud::set_rival(None);
    tracing::info!("mod menu: BATTLE off");
}

impl Rival {
    /// Every effect of its own let go.
    fn quiet(&mut self) {
        for s in self.shots.drain(..) {
            cards::release(card(s.number));
        }
        for k in [cards::RECHARGE, cards::BEAM, cards::SHOT, cards::TECHNIQUE] {
            cards::release(cards::RIVAL | k);
        }
        (self.ray, self.effect, self.origin, self.away, self.recharging) = (None, None, None, None, false);
        self.scene_over();
    }

    /// What a scene showed with it, all of it over.
    fn scene_over(&mut self) {
        battle::show_form(None);
        if let Some(mut g) = self.grip.take() {
            g.told("end", cards::RIVAL | cards::GRIP, 0);
        }
    }

    fn over_the_ground(&self, c: Handle) -> f32 {
        ground::ground(c, self.at).map_or(f32::MAX, |g| self.at[2] - g - ground::stand())
    }

    /// It moves by `velocity` for `dt`; `up`: its height with it (else its feet on the ground). As the player does
    /// (`Fight::run`), without a body of the title's to take along.
    fn runs(&mut self, velocity: [f32; 3], dt: f32, up: bool, c: Handle) {
        // A scene takes it where it has it: the walls alone stop it.
        let kinds = if self.origin.is_some() { hold::SOLID } else { u32::MAX as u64 };
        self.at = if up {
            let mut to = add3(self.at, velocity, dt);
            if let Some(g) = ground::ground_from(c, self.at, to) {
                to[2] = to[2].max(g + ground::stand());
            }
            if len3(sub3(to, self.at)) > 1e-4 { fight::up_to(kinds, c, self.at, to) } else { to }
        } else {
            ground::goes(self.at, velocity, dt, ground::stand(), |p| ground::ground(c, p), |a, b| free(kinds, c, a, b), |a, b| free(hold::SOLID, c, a, b), 1)
        };
    }

    fn plays(&mut self, name: &str, looped: bool, fade: u64, now: u64) {
        if self.clip != name || PLAYER.name().as_deref() != Some(name) {
            PLAYER.play_phase(name, now, now, Phase { speed: 1.0, looped, fade, out: 200, planted: true });
            name.clone_into(&mut self.clip);
        }
    }

    /// A clip of an action begun: its beam gathered or let go.
    fn beams(&mut self, clip: &str) {
        let (what, part) = clip.split_once('_').unwrap_or((clip, ""));
        let kind = match what {
            "kame" => Some(F::GokuKamehameha),
            "superkame" => Some(F::GokuSuperKamehameha),
            "instant" => Some(F::GokuInstantKamehameha),
            _ => None,
        };
        let goes_on = kind.is_some() && part != "recover";
        if !goes_on || self.ray.as_ref().is_some_and(|r| r.what != what) {
            if self.ray.take().is_some() {
                cards::signal(cards::RIVAL | cards::BEAM, Event::Stop);
                cards::release(cards::RIVAL | cards::BEAM);
            }
            PLAYER.set_lean(0.0);
        }
        if goes_on
            && self.ray.is_none()
            && let Some((card, scale)) = kind.and_then(|k| beam_card(k, self.form))
        {
            self.ray = Some(Ray { what: what.to_owned(), card, scale, way: self.front, head: None, ball: None, reached: 0.0 });
        }
    }

    /// A mark of the moveset (see `fight::cue`): the same words, on its own body.
    fn cue(&mut self, name: &str, at: [f32; 3], way: [f32; 3], him: [f32; 3], now: u64) {
        let mut words = name.split(' ');
        match (words.next(), words.next(), words.next()) {
            (Some("sound" | "moment"), Some(role), None) => {
                if role == "vanish" && !curse::gone(self.form, at, now) {
                    fight::lines(self.form, at, way, now);
                }
                its_moment(role, self.form);
            }
            (Some("sound"), Some(role), Some(whose)) => {
                its_moment(role, forms::named(whose).unwrap_or(self.form));
            }
            (Some("hum"), Some(role), Some(key)) => {
                if let Some(it) = forms::form(self.form) {
                    its_hum(role, self.form, &format!("gk_{}_{key}", it.style));
                }
            }
            (Some("gone"), None, None) => {
                if !curse::gone(self.form, at, now) {
                    fight::lines(self.form, at, way, now);
                }
                its_sound_or("vanish", self.form, || goku_sfx("dz_teleport2"));
            }
            (Some("fx"), Some(effect), Some(event)) if cards::own(self.form).is_some() => {
                let key = cards::RIVAL | cards::TECHNIQUE;
                let beam = words.next() == Some("beam");
                self.effect = cards::Worn::told(self.effect.take(), key, (effect, event, beam), &self.clip, at, way, Some(him), now);
                if let Some(colour) = fight::lent(effect, self.form) {
                    cards::tint(key, colour);
                }
            }
            (Some("blast"), Some(size), None) => fight::blast(him, size.parse().unwrap_or(1.0), || its_moment("explosion_big", self.form), now),
            // The source's own burst where it strikes (SASUKE's Chidori), the explosion where his character has none.
            (Some("burst"), Some(look), Some(size)) => {
                let size = size.parse().unwrap_or(1.0);
                if !cards::sized(self.form, look, [him[0], him[1], him[2] + 0.25], way, size, 0.8) {
                    fight::blast(him, size, || its_moment("explosion_big", self.form), now);
                }
            }
            // Its ultimate's end: one large explosion on whom it took, the rings of the player's would take him and the passers-by.
            (Some("great"), None, None) => fight::blast(him, 3.0, || its_moment("explosion_big", self.form), now),
            (Some("time"), Some("stops"), Some(seconds)) => {
                stop::begins(1, at, seconds.parse().unwrap_or(0.0), true, now);
                cards::its(self.form, "time_wind", at, way, 1.0);
            }
            (Some("time"), Some("goes"), Some("on")) => {
                stop::ends(now);
            }
            (Some("impact"), Some(how), quiet) => {
                let heavy = how == "heavy";
                let him = stand::meets(0, him);
                let on = [him[0], him[1], him[2] + 0.25];
                if !cards::its(self.form, if heavy { "hit2" } else { "hit1" }, on, way, 0.6) && cards::own(self.form).is_some() {
                    cards::burst("hit6", Event::Start, on, way, if heavy { 1.5 } else { 1.0 }, 0.5);
                }
                // `quiet`: the scene has its own sounds, whole.
                if quiet.is_none() {
                    its_sound_or(if heavy { "hit_heavy" } else { "hit" }, self.form, || goku_sfx(if heavy { "hPunch_1" } else { "punch_1" }));
                }
            }
            (Some("ball"), Some(effect), Some("held")) if cards::own(self.form).is_some() => self.grip = Some(fight::Grip::new(effect, him)),
            (Some("ball"), Some(_), Some(event)) => self.grip = self.grip.take().and_then(|mut g| g.told(event, cards::RIVAL | cards::GRIP, now).then_some(g)),
            (Some("stand"), Some(how), None) => {
                stand::call(1, match how {
                    "call" => Some(true),
                    "dismiss" => Some(false),
                    _ => None,
                });
            }
            (Some("leaves"), Some(thing), None) => {
                fight::lines(self.form, at, way, now);
                things::leaves(self.form, thing, at, way, now);
            }
            (Some("form"), Some(key), None) => {
                let to = forms::named(key);
                battle::show_form(to);
                if to.is_some() && cards::own(self.form).is_some() {
                    cards::on_body("turn_ssj", 1, at, 1.2);
                }
            }
            _ => {}
        }
    }

    fn fired(&mut self, number: u32, shot: &str, at: [f32; 3], way: [f32; 3], now: u64) {
        if let Some(ray) = self.ray.as_mut().filter(|r| r.what == shot) {
            (ray.ball, ray.way, ray.head) = (Some(number), way, Some(at));
            cards::signal(cards::RIVAL | cards::BEAM, Event::Fire);
            PLAYER.set_lean(way[2].clamp(-1.0, 1.0).asin());
            return;
        }
        let (scale, radius) = fight::shot_size(shot);
        let thrown = forms::form(self.form).and_then(|f| f.ball).filter(|_| shot == "tech3");
        let bomb = thrown.is_some();
        let looks = form_fx(self.form);
        let ball = Ball { at, way, speed: 0.0, radius: thrown.unwrap_or(radius), colour: ki_colour(self.form), born: now, life: 10_000, kind: if bomb { fight::BOMB } else { curse::kind(self.form, shot) }, fx: looks.ball, fx_scale: scale, key: 0, burst: looks.burst, thing: things::shot(self.form, shot), look: cards::shot(self.form, shot) };
        let charged = shot.starts_with("charged");
        if charged {
            cards::rename(cards::RIVAL | cards::SHOT, card(number));
        }
        let thing = ball.thing.is_some();
        self.shots.push(Shot { number, ball, charged });
        if thing {
            its_moment("thrown", self.form);
            return;
        }
        // Theirs are heard by the marks of their gestures.
        if curse::kind(self.form, shot) != 0 {
            return;
        }
        self.shows_shot(self.shots.len() - 1, now);
        if !bomb {
            cards::signal(card(number), Event::Fire);
        }
        its_sound_or("ki_shot", self.form, || goku_sfx("dz_enrgb"));
    }

    fn shows_shot(&self, i: usize, now: u64) {
        let s = &self.shots[i];
        if s.ball.thing.is_some() {
            return;
        }
        if let Some(look) = s.ball.look {
            cards::hold(card(s.number), look, cards::Hold::Point, s.ball.at, None, s.ball.way, 1.0, now);
            return;
        }
        let Some(own) = cards::own(self.form) else { return };
        if s.ball.kind == fight::BOMB {
            cards::hold_from(card(s.number), &format!("{own}_tech3"), Event::Fire, s.ball.at, s.ball.way, 1.0, now);
        } else {
            cards::hold(card(s.number), &format!("{own}_{}", if s.charged { "bigball" } else { "ball" }), cards::Hold::Point, s.ball.at, None, s.ball.way, fight::ball_size(s.ball.fx_scale), now);
        }
    }

    /// The shot `number` taken out of those that fly.
    fn spent(&mut self, number: u32) -> Option<Shot> {
        let i = self.shots.iter().position(|s| s.number == number)?;
        cards::signal(card(number), Event::Stop);
        cards::release(card(number));
        Some(self.shots.remove(i))
    }

    /// Its beam's head met something at `at`; whether `number` was its beam.
    fn strikes(&mut self, number: u32, at: [f32; 3]) -> bool {
        let Some(ray) = self.ray.as_mut().filter(|r| r.ball == Some(number)) else { return false };
        (ray.head, ray.ball) = (Some(at), None);
        cards::signal(cards::RIVAL | cards::BEAM, Event::Touch);
        cards::burst("blast3", Event::Start, at, ray.way, 1.0, 0.6);
        gojo_boom_shaking(at, true, 0.4);
        its_sound_or("explosion", self.form, || goku_sfx("dz_big_bang1"));
        true
    }
}

impl Rival {
    /// Another form when its life is low enough (`left`, 0 to 1), by the first game's gestures: it gathers, it changes, it
    /// opens up; nothing reaches it meanwhile.
    fn transforms(&mut self, left: f32, now: u64) {
        let Some(turn) = self.turn.as_mut() else {
            let Some(to) = battle::next_form(left).filter(|to| forms::form(*to).is_some() && self.over.is_none() && left > 0.0) else {
                self.due = None;
                return;
            };
            let since = *self.due.get_or_insert(now);
            let free = self.thrown == Thrown::No && self.origin.is_none() && self.away.is_none() && self.clash.is_none() && self.ray.is_none();
            if !free || self.busy && now.saturating_sub(since) < TURN_WAITS_MS {
                return;
            }
            (self.turn, self.due, self.answers) = (Some(Turn { to, began: now, changed: false }), None, None);
            its_moment("transform_start", self.form);
            its_moment("transform_cry", self.form);
            tracing::info!(to, left, "mod menu: BATTLE, it transforms");
            return;
        };
        let (to, age, changed) = (turn.to, now.saturating_sub(turn.began), turn.changed);
        if !changed && age >= TURN_GATHERS_MS {
            turn.changed = true;
            battle::rises(Some(to));
            cards::signal(cards::RIVAL | cards::TURN, Event::Fire);
            cards::signal(cards::RIVAL | cards::TURN, Event::Stop);
            its_moment("transform_done", to);
            its_moment("transform_line", to);
            tracing::info!(form = to, "mod menu: BATTLE, it has transformed");
        }
        if changed && age >= TURN_GATHERS_MS + TURN_END_MS {
            self.turn = None;
            self.busy = false;
            return;
        }
        let part = match age {
            _ if age >= TURN_GATHERS_MS => "transform_end",
            _ if age >= TURN_START_MS => "transform_loop",
            _ => "transform_start",
        };
        if let Some(name) = turned(if part == "transform_end" { to } else { self.form }, part) {
            self.plays(&name, part == "transform_loop", 120, now);
        }
        if age < TURN_GATHERS_MS {
            cards::hold(cards::RIVAL | cards::TURN, if to == 1 { "turn_ssj" } else { "turn" }, cards::Hold::Body, self.at, None, [0.0, 1.0, 0.0], 1.0, now);
            gojo_light(self.at, (255, 230, 150), 8.0, 10.0);
        }
    }
}

/// How it goes off (m/s, level) when it stands where he is.
fn apart(at: [f32; 3], him: [f32; 3], front: [f32; 3]) -> [f32; 3] {
    let d = [at[0] - him[0], at[1] - him[1]];
    let far = d[0].hypot(d[1]);
    if far >= ROOM || (at[2] - him[2]).abs() > 1.5 {
        return [0.0; 3];
    }
    let way = if far > 0.05 { [d[0] / far, d[1] / far] } else { [-front[0], -front[1]] };
    let pace = ((ROOM - far) * 6.0).max(0.2);
    [way[0] * pace, way[1] * pace, 0.0]
}

fn card(number: u32) -> u64 {
    cards::RIVAL | (cards::BALLS + u64::from(number))
}

/// The answer to its body done: what it plays, where it goes, what it throws. `his`: the hits he has landed in a row and
/// what they did, whether he is out; `whose`: one of those it may have hit, by its number.
#[allow(clippy::too_many_arguments)]
pub(super) fn shows(answer: Answer, his: (u32, f32, bool), c: Handle, him: [f32; 3], he_flies: bool, whose: impl Fn(u64) -> Option<(Handle, [f32; 3], bool)>, orbs: &mut Vec<[f32; ORB_FLOATS]>, now: u64) {
    let mut slot = RIVAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(r) = slot.as_mut() else { return };
    let dt = now.saturating_sub(std::mem::replace(&mut r.last, now)).min(100) as f32 / 1000.0;
    (r.tank, r.charge) = (remote::Tank { plain: !forms::can(r.form).power, ..answer.tank }, answer.charge);
    *PLAYER_AT.lock().unwrap_or_else(|e| e.into_inner()) = him;
    its_place(len3(sub3(r.at, him)));
    let held_off = answer.said.iter().any(|s| matches!(s, Said::Scene { .. }));
    for said in answer.said {
        match said {
            Said::Play { clip, fade, looped, set } => {
                r.busy = true;
                // Held by his scene, the clip is of his moveset.
                let style = r.styles.get(set.wrapping_sub(1) as usize).unwrap_or(&r.style).clone();
                r.beams(&clip);
                if r.grip.is_some() && !clip.starts_with("superbomb") {
                    r.scene_over();
                }
                let name = format!("gk_{style}_{clip}");
                if r.effect.as_ref().is_some_and(|e| !name.starts_with(&e.clips)) {
                    r.effect = None;
                }
                // Asked again, it begins again.
                r.clip.clear();
                r.plays(&name, looped, (fade * 1000.0) as u64, now);
                if let Some(role) = fight::heard(&clip) {
                    its_moment(role, r.form);
                }
                if let Some(role) = fight::crashes(&clip, r.at, r.front, now) {
                    its_sound_or(role, r.form, || goku_sfx("dz_groundsmash"));
                }
                if clip.starts_with("guard_") && clip.ends_with("_hit") || clip.starts_with("deflect_") {
                    cards::burst("hit1", Event::Start, add3([r.at[0], r.at[1], r.at[2] + 0.35], r.front, 0.45), r.front, 0.6, 0.4);
                } else if fight::gives(&clip) {
                    its_moment("attack_cry", r.form);
                } else if clip.starts_with("step_") || clip.starts_with("air_") {
                    its_sound_or("step", r.form, || goku_sfx("dz_teleport2"));
                } else if clip == "dash_start" || clip == "homing_loop" {
                    its_sound_or("dash", r.form, || goku_sfx("auraBlast"));
                }
                tracing::info!(clip = name, "mod menu: BATTLE, it plays");
            }
            Said::Fired { ball, shot, at, way, .. } => {
                doubles::sent(1, r.form, ball, &shot, at, way, r.at, now);
                r.fired(ball, &shot, at, way, now)
            }
            Said::Spent { ball, .. } => {
                r.spent(ball);
                if let Some(ray) = r.ray.as_mut().filter(|x| x.ball == Some(ball)) {
                    ray.ball = None;
                }
            }
            Said::Stop { seconds } => {
                if seconds > 0.0 {
                    stop::begins(1, r.at, seconds, false, now);
                    cards::its(r.form, "time_wind", r.at, r.front, 1.0);
                } else {
                    let said = stop::said();
                    stop::ends(now);
                    if !said {
                        its_moment("time_goes_on", r.form);
                    }
                }
            }
            Said::Hit { ball, target, push, react, at, way, kept, .. } => {
                match ball {
                    Some(n) => {
                        doubles::sent_struck(1, n, at, now);
                        if !r.strikes(n, at)
                            && let Some(s) = r.spent(n)
                        {
                            if s.ball.kind != fight::BOMB || !held_off {
                                fight::bursts(&s.ball, r.form, at, c, now);
                                if s.ball.thing.is_some() {
                                    its_moment("thrown_hit", r.form);
                                }
                            }
                        }
                    }
                    None if react == React::None => {}
                    None => {
                        if !curse::struck(r.form, &r.clip, react, [at[0], at[1], at[2] + 0.35], way, now) && react != React::Bind && (cards::own(r.form).is_some() || cards::has(r.form, "hit1")) {
                            cards::struck(r.form, react, r.charge, r.clip.ends_with("_rush_5") || r.clip.ends_with("_rush_6") || r.clip.ends_with("_rush_10"), [at[0], at[1], at[2] + 0.35], way);
                        }
                        its_sound_or(fight::hit_role(react, r.form, &r.clip), r.form, || goku_sfx(if react == React::Stagger { "punch_1" } else { "hPunch_1" }));
                    }
                }
                // A passer-by or a car in its way: pushed, let fall, no more.
                if let Some((h, _, vehicle)) = whose(target).filter(|x| x.0 != c && x.0 != HANDLE && react != React::Bind && !kept)
                    && (vehicle || fight::fall(h, 1_200, 3_000))
                {
                    gojo_throw(h.0, h.1, add3([0.0, 0.0, 2.0], way, push.min(12.0)));
                }
            }
            Said::Cue { name, at, way } => r.cue(&name, at, way, him, now),
            Said::Scene { at, way } => r.origin = Some((at, way)),
            Said::Blink { at: to, way, target } => {
                // Not into a wall, as him.
                let from = std::mem::replace(&mut r.at, to);
                let on = norm3(sub3(to, from));
                if target != 0
                    && on.iter().all(|v| v.is_finite())
                    && let Some((hit, _)) = gojo_probe_of(hold::SOLID, c, add3(to, on, -1.2), add3(to, on, 0.4))
                {
                    r.at = add3(hit, on, -0.4);
                }
                let to = r.at;
                // As him: nothing of its own in a scene, nothing again when it was gone for a moment first.
                let seen = !answer.aloft && r.away.take().is_none();
                if !answer.aloft {
                    fight::comes(r.form, to, way, now);
                }
                if seen {
                    fight::lines(r.form, from, way, now);
                }
                if let Some(g) = ground::ground_or_over(c, to) {
                    r.at[2] = to[2].max(g + ground::stand());
                }
                let flat = norm3([way[0], way[1], 0.0]);
                r.front = if flat.iter().all(|v| v.is_finite()) { flat } else { r.front };
                if seen {
                    its_sound_or("vanish", r.form, || goku_sfx("dz_teleport2"));
                }
            }
            Said::Power(on) => {
                if on {
                    cards::signal(cards::RIVAL | cards::RECHARGE, Event::Fire);
                    its_sound_or("max_power", r.form, || goku_sfx("dz_groundsmash"));
                }
            }
            Said::Over => {
                stop::scene_over(1, now);
                r.busy = false;
                (r.origin, r.effect) = (None, None);
                r.scene_over();
                r.beams("");
                cards::release(cards::RIVAL | cards::TECHNIQUE);
                // Left over the ground, by a throw or a scene: it stays up there.
                r.flies = r.over_the_ground(c) > fight::HIGH;
            }
            Said::Carry { .. } | Said::Lock { .. } | Said::Refused { .. } | Said::Technique { .. } | Said::Untouched | Said::Weak(_) | Said::Trade { .. } => {}
            Said::Form(name) => {
                if let Some(to) = forms::named(&name).filter(|i| fighters::of(r.form).range().contains(i)) {
                    r.becomes = Some(to);
                    battle::rises(Some(to));
                }
            }
            Said::Put { at, way, .. } => {
                fight::lines(r.form, at, way, now);
                *MOVED.lock().unwrap_or_else(|e| e.into_inner()) = Some((at, way));
            }
            Said::Mark { what, target, seconds, .. } => marks::told(1, r.form, &what, target, seconds, now),
            Said::Called { at, .. } | Said::Gone { at, .. } => fight::lines(r.form, at, r.front, now),
        }
    }
    r.busy &= answer.busy;
    r.thrown = answer.thrown;
    let mut going = [0.0; 3];
    // Two bodies are not in the same place: up again or at rest inside him, it goes off a little.
    let apart = apart(r.at, him, r.front);
    r.transforms(answer.life / answer.life_most.max(1.0), now);
    if r.turn.is_some() {
        // Nothing else moves it.
    } else if let Some((_, way)) = r.clash {
        let flat = norm3([way[0], way[1], 0.0]);
        if flat.iter().all(|v| v.is_finite()) {
            r.front = flat;
            if let Some(name) = held_beam(r.form, way) {
                r.plays(&name, true, 120, now);
            }
            PLAYER.set_lean(0.0);
            if let Some(ray) = r.ray.as_mut() {
                ray.way = way;
            }
        }
    } else if r.busy {
        PLAYER.seek(answer.clip_ms);
        let flat = norm3([answer.facing[0], answer.facing[1], 0.0]);
        if len3(answer.facing) > 0.5 && flat.iter().all(|v| v.is_finite()) {
            r.front = flat;
        }
        if r.thrown == Thrown::Down {
            r.flies = false;
        }
        going = if r.thrown == Thrown::Down { add3(answer.velocity, apart, 1.0) } else { answer.velocity };
        r.runs(going, dt, r.flies || answer.aloft, c);
    } else {
        // Between two actions: facing him, up to where he is or back to the ground, in its guard.
        let flat = norm3([him[0] - r.at[0], him[1] - r.at[1], 0.0]);
        if flat.iter().all(|v| v.is_finite()) {
            r.front = flat;
        }
        let high = him[2] - r.at[2];
        let over = r.over_the_ground(c);
        // Who does not fly waits for him on the ground, and comes down to it.
        let he_flies = he_flies && forms::can(r.form).flight;
        r.flies |= he_flies && high > FOLLOWS_UP;
        if r.flies {
            let to = if he_flies { high } else { -over.min(1.0e3) };
            going = apart;
            going[2] = (to * 4.0).clamp(-CLIMBS, CLIMBS);
            r.runs(going, dt, true, c);
            if !he_flies && r.over_the_ground(c) < 0.05 {
                r.flies = false;
                its_moment("landing_light", r.form);
            }
        } else {
            r.runs(apart, dt, false, c);
        }
        if let Some(own) = forms::form(r.form) {
            r.plays(if r.flies { &own.hover } else { &own.guard }, true, 180, now);
        }
    }
    // Its body turned to the way it dashes.
    let dashes = fight::moves_of(&r.clip).is_some_and(|m| r.busy && (m.starts_with("dash") || m.starts_with("homing")));
    let up = if dashes && r.flies && len3(going) > 1.0 { norm3(going)[2].clamp(-1.0, 1.0).asin() } else { 0.0 };
    r.tilt += (up - r.tilt) * (dt * 12.0).min(1.0);
    PLAYER.set_tilt(if r.tilt.abs() < 0.01 { 0.0 } else { r.tilt });
    // Its shots where the runtime has them, each stopped by what stands in its way.
    for i in (0..r.shots.len()).rev() {
        let number = r.shots[i].number;
        let Some(there) = answer.balls.iter().find(|b| b.id == number) else {
            r.spent(number);
            continue;
        };
        if let Some((hit, _)) = gojo_probe(c.0, c.1, r.shots[i].ball.at, add3(there.at, there.way, there.radius)) {
            r.landed.push((number, hit));
            doubles::sent_struck(1, number, hit, now);
            if let Some(s) = r.spent(number) {
                fight::bursts(&s.ball, r.form, hit, c, now);
                if s.ball.thing.is_some() {
                    its_moment("thrown_wall", r.form);
                } else {
                    gojo_boom_shaking(hit, true, 0.06);
                }
            }
            continue;
        }
        (r.shots[i].ball.at, r.shots[i].ball.way) = (there.at, there.way);
        r.shows_shot(i, now);
        if curse::theirs(r.shots[i].ball.kind) {
            curse::flies(&r.shots[i].ball, now, orbs);
        } else if cards::own(r.form).is_none() && r.shots[i].ball.thing.is_none() && r.shots[i].ball.look.is_none() {
            orbs.push(glow(there.at, r.shots[i].ball.radius * 0.8, r.shots[i].ball.colour, 1.4, 0.0));
        }
    }
    doubles::sent_step(1, &r.shots.iter().map(|s| (s.number, s.ball.at, s.ball.way)).collect::<Vec<_>>(), now);
    // Its beam: from its hands to its head.
    let meets = r.ray.as_ref().filter(|_| r.clash.is_none()).and_then(|ray| {
        let (n, from) = (ray.ball?, ray.head?);
        let b = answer.balls.iter().find(|b| b.id == n)?;
        Some((n, b.at, gojo_probe(c.0, c.1, from, add3(b.at, b.way, b.radius)).map(|h| h.0)))
    });
    if let Some((n, at, hit)) = meets {
        let from = r.at;
        if let Some(ray) = r.ray.as_mut() {
            // Won from his, it goes on from where it had pushed it.
            let way = norm3(sub3(at, from));
            let far = len3(sub3(at, from)).max(ray.reached);
            ray.head = Some(if way.iter().all(|v| v.is_finite()) { add3(from, way, far) } else { at });
        }
        if let Some(hit) = hit {
            r.strikes(n, hit);
            r.landed.push((n, hit));
        }
    }
    if let Some(ray) = &r.ray {
        let (right, left) = (palm(r.at, r.front, true, now), palm(r.at, r.front, false, now));
        let hands = add3(right, sub3(left, right), 0.5);
        cards::hold(cards::RIVAL | cards::BEAM, &ray.card, cards::Hold::Hands, hands, ray.head, if ray.head.is_some() { ray.way } else { r.front }, ray.scale, now);
        gojo_light(hands, beam_light(r.form), 5.0, 6.0);
    }
    if r.busy && (r.clip.ends_with("_kic_start") || r.clip.ends_with("_kic_hold")) && let Some(own) = cards::own(r.form) {
        cards::hold(cards::RIVAL | cards::SHOT, &format!("{own}_bigball"), cards::Hold::Point, palm(r.at, r.front, true, now), None, r.front, fight::ball_size(1.0 + 0.8 * r.charge), now);
    }
    if let Some(w) = &r.effect {
        w.shows(cards::RIVAL | cards::TECHNIQUE, r.at, r.front, Some(him), now);
    }
    let me = r.at;
    if let Some(g) = &mut r.grip {
        g.shows(cards::RIVAL | cards::GRIP, Some(him), me, now);
    }
    r.away = if answer.away { Some(r.away.unwrap_or(now)) } else { None };
    // Its ki: the recharge, the aura as his (`aura_step`).
    let ki = if r.tank.energy_most > 0.0 { (r.tank.energy / r.tank.energy_most).clamp(0.0, 1.0) } else { 0.0 };
    if r.tank.recharging {
        if !r.recharging {
            its_moment("charge_start", r.form);
        }
        if let Some(own) = cards::own(r.form) {
            cards::hold(cards::RIVAL | cards::RECHARGE, &format!("{own}_charge"), cards::Hold::Body, r.at, None, [0.0, 1.0, 0.0], 1.0, now);
        }
        gojo_light(r.at, lit_by(r.form), 4.0 + 6.0 * ki, (4.0 + 6.0 * ki) * larp_modmenu::prefs::aura());
    } else if r.recharging {
        cards::release(cards::RIVAL | cards::RECHARGE);
    }
    r.recharging = r.tank.recharging;
    // (Not on NARUTO: the Dragon Ball aura is none of his, the player, 18/12.)
    if cards::own(r.form).is_some() && !fighters::of(r.form).unmixed() {
        let bright = r.recharging || r.tank.powered || dashes || r.ray.is_some();
        let (lit, level) = cards::aura_of(r.form, ki, bright);
        cards::aura(1, r.form, lit, level, r.recharging || r.tank.powered, dashes, now);
    }
    let doing = curse::Doing { who: 1, form: r.form, what: fight::moves_of(&r.clip).filter(|_| r.busy), ms: answer.clip_ms as f32, at: r.at, front: r.front, hands: [palm(r.at, r.front, true, now), palm(r.at, r.front, false, now)], foe: Some(him) };
    curse::step(&doing, now, orbs);
    // Its Stand, for him.
    let user = stand::User { who: 1, form: r.form, at: r.at, front: r.front, what: fight::moves_of(&r.clip).filter(|_| r.busy), ms: answer.clip_ms as f32, foe: Some(him), gone: r.away.is_some() || r.over.is_some() };
    doubles::step(1, r.form, user.what, user.ms, r.at, r.front, user.gone, now);
    fight::stand_seen(stand::step(user, now), 1, r.form, now);
    called::step(1, (r.form, &r.style), if r.away.is_some() || r.over.is_some() { &[] } else { &answer.helpers }, now);
    things::step(1, r.form, fight::moves_of(&r.clip).filter(|_| r.busy), answer.clip_ms as f32, r.at, r.front, r.origin, r.shots.iter().map(|s| &s.ball), now);
    // The end, then its gauges.
    if r.over.is_none() && (answer.out || his.2) {
        r.over = Some((now, answer.out));
        tracing::info!(won = answer.out, "mod menu: BATTLE, over");
    }
    let state = match (fight::moves_of(&r.clip).unwrap_or(""), r.thrown) {
        _ if r.turn.is_some() => "TRANSFORMS",
        _ if r.clash.is_some() => "BEAM DUEL",
        _ if !r.busy || r.over.is_some() => "",
        (_, Thrown::Off) => "THROWN",
        (_, Thrown::Held) => "HELD",
        (_, Thrown::Down) => "DOWN",
        (m, _) if m.starts_with("trade_") => "EXCHANGE",
        (m, _) if m.starts_with("guard_") || m.starts_with("deflect") => "GUARD",
        _ if r.recharging => "KI",
        _ => "",
    };
    hud::set_rival(Some(hud::Rival {
        name: format!("{}  {}", fighters::of(r.form).name, fighters::form(r.form).name),
        life: answer.life,
        life_most: answer.life_most,
        tank: r.tank,
        state: state.to_owned(),
        metres: len3(sub3(r.at, him)),
        his: (his.0, his.1),
        its: (answer.combo, answer.dealt),
        won: r.over.map(|o| o.1),
        words: answer.words,
    }));
}

/// Its body for the drawing of this pass: what it is drawn with, its joints in the world, its bones' turns.
pub(in crate::modgame) fn puppet() -> Option<(u32, Skeleton, Option<larp_modmenu::scene::Turned>)> {
    let now = waypoint_clock();
    let (at, front, gone) = with(|r| (r.at, r.front, r.away.is_some_and(|s| r.origin.is_none() || now.saturating_sub(s) > 60)))?;
    let model = battle::model()?;
    let drawn = PLAYER.drawn(now).filter(|_| !gone && !shots::hides(at, now))?;
    let way = [front[0], front[1]];
    let mut joints: Skeleton = [at; larp_modmenu::scene::JOINTS.len()];
    clips::place(&mut joints, &drawn.pose, way, 1.0);
    let turned = drawn.world.as_ref().map(|(w, share)| clips::turned(w, way, [at[0], at[1], at[2] + drawn.pose[0][2]], *share));
    Some((model, joints, turned))
}

/// How it stands.
pub(super) fn front() -> Option<[f32; 2]> {
    with(|r| [r.front[0], r.front[1]])
}

/// Its dragon, when its scene has one.
pub(super) fn morph(now: u64) -> Option<larp_modmenu::morphs::Morph> {
    let (form, clip, origin) = with(|r| (r.form, r.clip.clone(), r.origin))?;
    fight::dragon(form, &clip, origin, PLAYER.at(now)?)
}
