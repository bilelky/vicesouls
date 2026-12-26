//! LOCAL (VICE SOULS, 15/12/2026, docs/custom/STORM_ACTING.md): his great techniques seen as their source shows them
//! (`larp_modmenu::shots`), while SCENE CAMERAS is on. The scripted camera is GOJO's own (`gojo_shot_step`): it gives the
//! gameplay camera back by itself as soon as nothing asks for it any more.
use super::*;
use larp_modmenu::{clips, features, shots};

type Handle = (u64, u64);

/// Kept so far from what is between him and it; nearer to him than this, the gameplay camera is better.
const OFF: f32 = 0.2;
const LEAST: f32 = 0.5;

/// Until when the source's camera is asked for (ms).
static UNTIL: AtomicU64 = AtomicU64::new(0);
/// Where it looks from and what it looks at, when he is alone in what it shows: whoever stands between is left out.
static LINE: std::sync::Mutex<Option<([f32; 3], [f32; 3])>> = std::sync::Mutex::new(None);
/// Those of the title's that are not seen for it.
static ASIDE: std::sync::Mutex<Vec<Handle>> = std::sync::Mutex::new(Vec::new());

/// One pass: whoever of `near` stands in the way of it is not seen as long as it lasts, and seen again after. (The source has
/// nobody there; the one he fights stood against the lens and hid him, 15/12.)
pub(super) fn aside(near: &[(Handle, [f32; 3], bool)], now: u64) {
    let mut out = ASIDE.lock().unwrap_or_else(|e| e.into_inner());
    if !on(now) {
        drop(out);
        return back();
    }
    for (h, p, vehicle) in near {
        if !vehicle && *h != rival::HANDLE && !out.contains(h) && hides(*p, now) {
            native(N_VISIBLE, &[h.0, h.1, 0]);
            out.push(*h);
        }
    }
}

/// All of them seen again.
pub(super) fn back() {
    for h in ASIDE.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        native(N_VISIBLE, &[h.0, h.1, 1]);
    }
}

/// Whether one who stands at `p` is between the source's camera and the one it shows.
pub(super) fn hides(p: [f32; 3], now: u64) -> bool {
    on(now) && LINE.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|(eye, him)| between(p, eye, him))
}

fn between(p: [f32; 3], eye: [f32; 3], him: [f32; 3]) -> bool {
    let (to, from) = ([him[0] - eye[0], him[1] - eye[1]], [p[0] - eye[0], p[1] - eye[1]]);
    let far = to[0].hypot(to[1]);
    let Some((x, y)) = (far > 0.05).then(|| (to[0] / far, to[1] / far)) else { return from[0].hypot(from[1]) < 0.9 };
    let (along, across) = (from[0] * x + from[1] * y, (from[0] * y - from[1] * x).abs());
    (-0.8..far - 0.35).contains(&along) && across < 0.75 + 0.15 * along.max(0.0) && (p[2] - eye[2].min(him[2])).abs() < 4.0
}

/// A scene is being shown: the other's Stand, that the source does not have there, is left out of it.
pub(super) fn on(now: u64) -> bool {
    now < UNTIL.load(Ordering::Relaxed)
}

/// One pass: he is `ms` into his movement `what`, `at`, facing `front` (`alone`: nobody is in his scene with him). Whether the source's camera is asked for.
#[allow(clippy::too_many_arguments)]
pub(super) fn step(c: Handle, form: usize, what: Option<&str>, ms: f32, at: [f32; 3], front: [f32; 3], alone: bool, now: u64) -> bool {
    if !features::scene_cameras() {
        return false;
    }
    let Some(eye) = what.and_then(|w| shots::of(form)?.at(w, ms)) else { return false };
    let Some(pose) = clips::drawn(now) else { return false };
    let hips = [at[0], at[1], at[2] + pose.pose[0][2]];
    let eye = eye.of(hips, front);
    let Some(from) = clear(hips, eye.at, |to| gojo_probe_of(hold::SOLID, c, hips, to).map(|h| h.0)) else { return false };
    UNTIL.store(now + 120, Ordering::Relaxed);
    *LINE.lock().unwrap_or_else(|e| e.into_inner()) = alone.then_some((from, hips));
    shot_turned(from, eye.ahead, eye.rotation(), eye.fov);
    true
}

/// How far behind a giant body the camera stands (times its size: 10.6 m for SIX's fox) and how high above his place it
/// looks (times its size: his chest).
const GIANT_BACK: f32 = 3.2;
const GIANT_LOOK: f32 = 0.45;
/// The gameplay camera's pitch kept within (degrees): never under the ground, never straight down on him.
const GIANT_PITCH: (f32, f32) = (-45.0, 15.0);
/// How it looks down on him as it begins (degrees): from above him (the player, 18/12 evening, of the fox: "je veux une caméra
/// un peu plus en hauteur"; before, it began level with his chest, the title's camera being level).
const GIANT_REST_PITCH: f32 = -20.0;
/// How fast the right stick turns it, pushed all the way (degrees a second): round him, then up or down.
const GIANT_TURN: (f32, f32) = (150.0, 90.0);
/// Under this the stick is at rest.
const STICK_REST: f32 = 0.15;
/// Whether the giant's camera was asked for at the last pass, and when it was last logged.
static GIANT: AtomicBool = AtomicBool::new(false);
static GIANT_LOGGED: AtomicU64 = AtomicU64::new(0);
/// The way it looks (pitch, yaw, degrees) and when it was last turned. Ours: while it is shown the title's own camera turns no
/// more (the player, 18/12 evening: "tu m'as lock la caméra. Je peux pas la bouger"; his game of that evening, 428 to 506 s: the
/// title's yaw stayed within 3 degrees of 0 for 80 s while he turned the fox round).
static GIANT_VIEW: std::sync::Mutex<(f32, f32, u64)> = std::sync::Mutex::new((GIANT_REST_PITCH, 0.0, 0));
/// Where he was and when (ms), when the stick last turned it (ms), how far it turned since the last log (degrees).
static GIANT_GOES: std::sync::Mutex<([f32; 3], u64, u64, f32)> = std::sync::Mutex::new(([0.0; 3], 0, 0, 0.0));
/// When he goes and the stick rests, the camera comes round behind where he goes, as the title's does: this fast at most
/// (degrees a second), once the stick has rested this long (ms), when he goes at least this fast (metres a second). Before,
/// it kept the way it began until the stick turned it (the player's game of 19/12, PERFECT SUSANOO, 354 to 426 s: three
/// ways in 70 s while he went 220 m, each where a technique's own camera gave it back; "j'ai eu des problèmes de caméra").
const GIANT_FOLLOW: (f32, u64, f32) = (70.0, 600, 2.0);
/// His speed (metres a second, flat), eased over the last tenths of a second.
static GIANT_WAY: std::sync::Mutex<[f32; 2]> = std::sync::Mutex::new([0.0; 2]);
/// How much higher the PERFECT SUSANOO's camera stands (times its size: 2.9 m for its 2.78): 30 % above the 4.3 m it had over his
/// place (the player, 19/12 night: "augmente la hauteur de la caméra. Un peu plus, genre 30%"), then 30 % more again (lot 55, his
/// second try: "il faut augmenter la hauteur de la caméra de [Susanoo], n'oublie pas"): 7.2 m.
const SUSANOO_LIFT: f32 = 1.05;

/// One pass: a body more than twice a man (SIX's fox, 3.3 times) is seen from behind it at its own scale, turned as the
/// gameplay camera is, so the stick still turns about him (the player, 18/12, picture of the fox filling the screen in the
/// game's far view: "faut mettre une caméra éloignée quand on est en kurama"). A technique's own camera comes first.
/// Whether it is asked for.
pub(super) fn giant(c: Handle, size: f32, now: u64) -> bool {
    let want = size > 2.0 && !on(now);
    let was = GIANT.swap(false, Ordering::Relaxed);
    if !want {
        if was {
            tracing::info!(size, "mod menu: GOKU, the giant's camera let go");
        }
        return false;
    }
    let (Some(at), Some([pitch, yaw, ..])) = (position_of(c.0, c.1), native(N_CAM_ROT, &[2])) else { return false };
    let (title_pitch, title_yaw) = (f32::from_bits(pitch as u32), f32::from_bits(yaw as u32));
    if !title_pitch.is_finite() || !title_yaw.is_finite() {
        return false;
    }
    let (pitch, yaw) = {
        let mut v = GIANT_VIEW.lock().unwrap_or_else(|e| e.into_inner());
        // As it begins: behind him as the title's camera was, from above him.
        if !was {
            *v = (GIANT_REST_PITCH, title_yaw, now);
        }
        let dt = now.saturating_sub(std::mem::replace(&mut v.2, now)).min(100) as f32 / 1000.0;
        let stick = features::right_stick();
        let before = v.1;
        (v.0, v.1) = turned((v.0, v.1), stick, dt);
        let mut g = GIANT_GOES.lock().unwrap_or_else(|e| e.into_inner());
        if !was {
            *g = (at, now, now, 0.0);
        }
        if stick.0.abs() >= STICK_REST || stick.1.abs() >= STICK_REST {
            g.2 = now;
        }
        g.3 += ((v.1 - before + 540.0).rem_euclid(360.0) - 180.0).abs();
        // His speed is read over a tenth of a second at least (the passes' places are a frame apart, too near to say), but the
        // camera comes round a little at every pass: turned once each tenth of a second, it went 7 degrees at a time, 1.1 m
        // across at the Susanoo's distance, ten times a second (the player, 19/12 night: "c'est en 5 FPS, ça coupe des frames").
        let span = now.saturating_sub(g.1);
        if span >= 100 {
            let s = span as f32 / 1000.0;
            let way = [(at[0] - g.0[0]) / s, (at[1] - g.0[1]) / s];
            let mut w = GIANT_WAY.lock().unwrap_or_else(|e| e.into_inner());
            *w = if was { [(w[0] + way[0]) * 0.5, (w[1] + way[1]) * 0.5] } else { way };
            (g.0, g.1) = (at, now);
        }
        if was && now.saturating_sub(g.2) >= GIANT_FOLLOW.1 {
            v.1 = followed(v.1, *GIANT_WAY.lock().unwrap_or_else(|e| e.into_inner()), dt);
        }
        (v.0, v.1)
    };
    // The title's own camera turned the same way: his stick takes him where he looks, and when it lets go nothing jumps.
    let told = gojo_cam_yaw(c.0, c.1, yaw, pitch).is_some();
    let (mut eye, look) = behind(at, size, pitch, yaw);
    if larp_modmenu::fighters::form(features::goku_form()).key == "sasukesusanoo" {
        eye[2] += SUSANOO_LIFT * size;
    }
    let Some(from) = clear(look, eye, |to| gojo_probe_of(hold::SOLID, c, look, to).map(|h| h.0)) else {
        if was {
            tracing::info!(size, "mod menu: GOKU, the giant's camera: no room behind him, the gameplay camera back");
        }
        return false;
    };
    GIANT.store(true, Ordering::Relaxed);
    if !was || now >= GIANT_LOGGED.load(Ordering::Relaxed) + 2_000 {
        GIANT_LOGGED.store(now, Ordering::Relaxed);
        let (stick, turned_deg, rested_ms) = {
            let mut g = GIANT_GOES.lock().unwrap_or_else(|e| e.into_inner());
            (features::right_stick(), std::mem::take(&mut g.3), now.saturating_sub(g.2))
        };
        tracing::info!(size, pitch, yaw, title_pitch, title_yaw, told, ?stick, turned_deg, rested_ms, back_m = len3(sub3(from, look)), wanted_m = len3(sub3(eye, look)), first = !was, "mod menu: MEASURE, giant camera");
    }
    // Carried with him between passes: the camera is set at every script's call, his place read there too.
    gojo_shot_with(from, look, 50.0, c, at);
    true
}

/// The giant's camera's way (pitch, yaw, degrees) after `dt` seconds of the right stick (`x` to the right, `y` up): pushed right,
/// it goes round him to his right (the yaw grows to the left); pushed up, it looks up.
fn turned((pitch, yaw): (f32, f32), (x, y): (f32, f32), dt: f32) -> (f32, f32) {
    let k = |s: f32| if !s.is_finite() || s.abs() < STICK_REST { 0.0 } else { s.signum() * ((s.abs() - STICK_REST) / (1.0 - STICK_REST)).min(1.0) };
    let yaw = (yaw - k(x) * GIANT_TURN.0 * dt + 540.0).rem_euclid(360.0) - 180.0;
    ((pitch + k(y) * GIANT_TURN.1 * dt).clamp(GIANT_PITCH.0, GIANT_PITCH.1), yaw)
}

/// The yaw (degrees) `dt` seconds later when he goes `way` (metres a second, flat) and the stick rests: round towards behind
/// where he goes, [`GIANT_FOLLOW`] degrees a second at most; slower than its least speed, as it was.
fn followed(yaw: f32, way: [f32; 2], dt: f32) -> f32 {
    let speed = (way[0] * way[0] + way[1] * way[1]).sqrt();
    if !(speed >= GIANT_FOLLOW.2) || !yaw.is_finite() {
        return yaw;
    }
    let want = (-way[0]).atan2(way[1]).to_degrees();
    let gap = (want - yaw + 540.0).rem_euclid(360.0) - 180.0;
    let most = GIANT_FOLLOW.0 * dt.max(0.0);
    (yaw + gap.clamp(-most, most) + 540.0).rem_euclid(360.0) - 180.0
}

/// Where the camera stands and what it looks at for a body `size` times a man at `at`, the gameplay camera turned
/// `pitch` and `yaw` (degrees; yaw 0 faces +y and grows to the left).
fn behind(at: [f32; 3], size: f32, pitch: f32, yaw: f32) -> ([f32; 3], [f32; 3]) {
    let (p, w) = (pitch.clamp(GIANT_PITCH.0, GIANT_PITCH.1).to_radians(), yaw.to_radians());
    let ahead = [-w.sin() * p.cos(), w.cos() * p.cos(), p.sin()];
    let look = [at[0], at[1], at[2] + GIANT_LOOK * size];
    (add3(look, ahead, -GIANT_BACK * size), look)
}

/// Where it is when a wall or the ground is between him and it: before that; `None`: no room.
fn clear(hips: [f32; 3], to: [f32; 3], meets: impl Fn([f32; 3]) -> Option<[f32; 3]>) -> Option<[f32; 3]> {
    let way = norm3(sub3(to, hips));
    let far = len3(sub3(to, hips));
    if far < 0.05 || !way.iter().all(|v| v.is_finite()) {
        return Some(to);
    }
    let Some(hit) = meets(add3(to, way, OFF)) else { return Some(to) };
    let room = len3(sub3(hit, hips)) - OFF;
    (room >= LEAST.min(far)).then(|| if room < far { add3(hips, way, room) } else { to })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_brings_it_nearer_and_no_room_gives_it_up() {
        let hips = [0.0, 0.0, 1.0];
        let wall = |y: f32| move |to: [f32; 3]| (to[1] > y).then_some([0.0, y, 1.0]);
        assert_eq!(clear(hips, [0.0, 4.0, 1.0], wall(9.0)), Some([0.0, 4.0, 1.0]));
        let near = clear(hips, [0.0, 4.0, 1.0], wall(2.0)).unwrap();
        assert!((near[1] - 1.8).abs() < 1.0e-4, "{near:?}");
        assert_eq!(clear(hips, [0.0, 4.0, 1.0], wall(0.4)), None);
        // It was as near in the source.
        assert_eq!(clear(hips, [0.0, 0.3, 1.0], wall(0.6)), Some([0.0, 0.3, 1.0]));
    }

    #[test]
    fn a_giant_is_seen_from_behind_at_his_own_scale() {
        // The gameplay camera level and facing +y: the fox's camera 10.6 m south of his chest, as high.
        let (eye, look) = behind([0.0, 0.0, 1.0], 3.3, 0.0, 0.0);
        assert!((look[2] - (1.0 + 0.45 * 3.3)).abs() < 1e-4);
        assert!(eye[0].abs() < 1e-4 && (eye[1] + 3.2 * 3.3).abs() < 1e-3 && (eye[2] - look[2]).abs() < 1e-4, "{eye:?}");
        // Looking down 30 degrees: above him; turned 90 degrees to the left (facing -x): east of him.
        let (eye, look) = behind([0.0; 3], 3.3, -30.0, 90.0);
        assert!(eye[2] > look[2] + 5.0 && eye[0] > 9.0 && eye[1].abs() < 1e-3, "{eye:?}");
        // Straight down is not kept: never more than 45 degrees over him.
        let (eye, look) = behind([0.0; 3], 3.3, -89.0, 0.0);
        assert!(((eye[2] - look[2]) / len3(sub3(eye, look)) - 45f32.to_radians().sin()).abs() < 1e-3);
    }

    #[test]
    fn the_giant_s_camera_comes_round_behind_where_he_goes() {
        // Going +x (yaw -90: ahead is [-sin, cos] = [1, 0]) from yaw 0: a quarter of a second turns it 17.5 degrees that way.
        let y = followed(0.0, [8.0, 0.0], 0.25);
        assert!((y + GIANT_FOLLOW.0 * 0.25).abs() < 1e-3, "{y}");
        // Long enough, it is behind him, and stays there.
        let mut y = 0.0;
        for _ in 0..40 {
            y = followed(y, [8.0, 0.0], 0.1);
        }
        assert!((y + 90.0).abs() < 1e-3, "{y}");
        // Across the half-turn it takes the short way, and standing still nothing moves.
        assert!((followed(170.0, [0.0, -5.0], 0.1) - 177.0).abs() < 1e-3);
        assert_eq!(followed(30.0, [0.5, 0.5], 0.1), 30.0);
    }

    #[test]
    fn the_susanoo_s_camera_stands_30_percent_higher_and_comes_round_a_little_each_picture() {
        // At rest over the PERFECT SUSANOO (2.78 times a man): 4.3 m over his place at first, 30 % more, then 30 % more again.
        let size = 2.7763;
        let (eye, _) = behind([0.0; 3], size, GIANT_REST_PITCH, 0.0);
        let lifted = eye[2] + SUSANOO_LIFT * size;
        assert!((lifted / eye[2] - 1.3 * 1.3).abs() < 0.02, "{} {lifted}", eye[2]);
        // At 60 pictures a second it turns by at most 1.2 degrees from one to the next (it went by 7 at a time).
        let mut y = 0.0;
        for _ in 0..30 {
            let next = followed(y, [8.0, 0.0], 1.0 / 60.0);
            assert!((next - y).abs() <= GIANT_FOLLOW.0 / 60.0 + 1e-3, "{y} {next}");
            y = next;
        }
    }

    #[test]
    fn the_right_stick_turns_the_giant_s_camera() {
        // At rest (and a little off it): where it was.
        assert_eq!(turned((-20.0, 30.0), (0.1, -0.12), 0.5), (-20.0, 30.0));
        // Pushed right all the way a second: 150 degrees round to his right; up half a second: 45 degrees up, no more than 15.
        let (p, y) = turned((-20.0, 30.0), (1.0, 0.0), 1.0);
        assert!((p + 20.0).abs() < 1e-4 && (y + 120.0).abs() < 1e-3, "{p} {y}");
        let (p, _) = turned((-20.0, 30.0), (0.0, 1.0), 0.5);
        assert!((p - 15.0).abs() < 1e-4, "{p}");
        // Round and round: always within a turn.
        let (_, y) = turned((0.0, 170.0), (-1.0, 0.0), 0.2);
        assert!((y + 160.0).abs() < 1e-3, "{y}");
    }

    #[test]
    fn only_who_stands_between_is_left_out() {
        let (eye, him) = ([0.0, 4.0, 0.6], [0.0, 0.0, 1.0]);
        for (p, out) in [([0.0, 2.0, 1.0], true), ([0.2, 4.5, 1.0], true), ([0.6, 1.0, 1.0], true), ([0.0, -2.0, 1.0], false), ([3.0, 2.0, 1.0], false), ([0.0, 9.0, 1.0], false), ([0.1, 0.0, 1.0], false)] {
            assert_eq!(between(p, eye, him), out, "{p:?}");
        }
    }
}
