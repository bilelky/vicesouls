//! LOCAL (NARUTO, 18/12/2026, docs/custom/NARUTO_IMPLEMENTATION.md): his doubles beside his own movements, where his source has
//! them (`larp_modmenu::doubles`; the player, 18/12: "les clones dans chaque attaque qui requiert des clones"): bodies with his
//! model, each playing its own movement in step with his, where it is about him, while the source shows it. His blows stay his.
use super::*;
use larp_modmenu::clips::{DOUBLES, Phase, SENT, Skeleton};
use larp_modmenu::doubles::MOST;

#[derive(Clone)]
struct Out {
    at: [f32; 3],
    front: [f32; 3],
    clip: String,
    shown: bool,
}

impl Out {
    const NEW: Out = Out { at: [0.0; 3], front: [0.0, 1.0, 0.0], clip: String::new(), shown: false };
}

static OUT: std::sync::Mutex<[[Out; MOST]; 2]> = std::sync::Mutex::new([[Out::NEW; MOST], [Out::NEW; MOST]]);

/// One pass of those of `who` (0: the player, 1: the one he fights): his form, his movement (`what`, as `rush_4`), how far
/// into it (ms), where he is and the way he looks; `gone`: out of sight or out of the fight. How many are seen.
#[allow(clippy::too_many_arguments)]
pub(super) fn step(who: usize, form: usize, what: Option<&str>, ms: f32, at: [f32; 3], front: [f32; 3], gone: bool, now: u64) -> usize {
    let beside = larp_modmenu::doubles::of(form).filter(|_| !gone).zip(what).map_or(&[][..], |(d, w)| d.beside(w));
    let side = [front[1], -front[0], 0.0];
    let mut out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = 0;
    for (i, (o, p)) in out[who].iter_mut().zip(&DOUBLES[who]).enumerate() {
        let Some((d, off)) = beside.get(i).and_then(|d| Some((d, d.at(ms)?))) else {
            if o.shown {
                // (Where its body was last seen, before it is let go.)
                puff(form, p.drawn(now).map_or(o.at, |d| standing(o.at, [o.front[0], o.front[1]], d.pose[0])), o.front);
                p.clear();
                tracing::info!(who, at = ?o.at, "mod menu: a double gone");
            }
            *o = Out::NEW;
            continue;
        };
        o.at = add3(add3([at[0], at[1], at[2] + off[2]], side, off[0]), front, off[1]);
        o.front = front;
        if o.clip != d.clip {
            if p.play_phase(&d.clip, now, now, Phase { speed: 1.0, looped: false, fade: 0, out: 120, planted: false }) {
                o.clip.clone_from(&d.clip);
            } else {
                tracing::warn!(clip = d.clip, "mod menu: no movement for a double");
                continue;
            }
        }
        p.seek(ms);
        if !o.shown {
            puff(form, p.drawn(now).map_or(o.at, |d| standing(o.at, [front[0], front[1]], d.pose[0])), front);
            tracing::info!(who, clip = d.clip, at = ?o.at, "mod menu: a double comes");
        }
        o.shown = true;
        seen += 1;
    }
    seen
}

/// The smoke a double comes and goes in, as in the source (`cc2_cast_naruto.LOOKS`, "double"): about its body (`at`, where it
/// is drawn, its middle), where his form has one.
fn puff(form: usize, at: [f32; 3], front: [f32; 3]) {
    cards::its(form, "double", [at[0], at[1], at[2] - PUFF_LOW], front, 0.6);
}

/// How far below a body's middle its smoke is let out: about its waist.
const PUFF_LOW: f32 = 0.15;

/// None of them any more, at once, nor the one sent off.
pub(super) fn clear(who: usize) {
    let mut out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    for (o, p) in out[who].iter_mut().zip(&DOUBLES[who]) {
        *o = Out::NEW;
        p.clear();
    }
    drop(out);
    sent_clear(who);
}

/// Where a double's body is drawn: `at` (his place, with what its own movement does not keep of where it is about him) and
/// the way its own movement carries its hips over the ground (`hips`: right, ahead, up, in its frame), which
/// `clips::place` leaves out of a body's drawing. Without it SAGE's two clones of the RASEN RENGAN, 0.95 m to his sides
/// in the source, were drawn on him (the player, 18/12: "ces clones se mélangent avec lui, se fusionnent avec lui").
fn standing(at: [f32; 3], front: [f32; 2], hips: [f32; 3]) -> [f32; 3] {
    let right = [front[1], -front[0]];
    [at[0] + right[0] * hips[0] + front[0] * hips[1], at[1] + right[1] * hips[0] + front[1] * hips[1], at[2]]
}

/// A double sent off with his technique, he staying where he is (the player, 18/12 evening: "c'est le clone qui doit aller vers
/// l'endroit où le Rasengan doit être. Le Naruto originel, donc nous, il doit rester là où il est"). The runtime has it as a shot
/// of his, `sent_<technique>` (tools/providers/cc2_form.py, SENT), that strikes where it meets whom it is for: drawn here where that
/// shot is, running with his `<technique>_run`; where it strikes, playing his `<technique>` there, gone in its smoke after it.
#[derive(Clone)]
struct Sent {
    number: u32,
    form: usize,
    /// Its blow's movement, `gk_<style>_<technique>`.
    blow: String,
    /// Where its body is (as his own place: about his middle) and the way it runs.
    at: [f32; 3],
    front: [f32; 3],
    /// How far above its place its shot flies: his hand's, as it left.
    high: f32,
    /// Since when it strikes.
    struck: Option<u64>,
}

static SENDS: std::sync::Mutex<[Option<Sent>; 2]> = std::sync::Mutex::new([None, None]);

/// How far into its blow's movement it is as its shot strikes (ms): its last blow's picture, 8 of ours in each Rasengan
/// (`rasengan`, `odama`: their strike at 8; `gathered`'s at twice the source's fourth picture).
const STRUCK_FROM_MS: u64 = 133;
/// The longest it stays once it struck, whatever its movement.
const STRIKES_MS: u64 = 1_500;

/// Of a shot of `who` (0 the player, 1 the one he fights): whether it is a double of his, sent off (then drawn from now on). `at`,
/// where it leaves from; `him`, where he is.
pub(super) fn sent(who: usize, form: usize, number: u32, shot: &str, at: [f32; 3], way: [f32; 3], him: [f32; 3], now: u64) -> bool {
    let Some(what) = shot.strip_prefix("sent_") else { return false };
    let style = larp_modmenu::forms::form(form).map_or(String::new(), |f| f.style.clone());
    let p = &SENT[who.min(1)];
    let runs = [format!("gk_{style}_{what}_run"), format!("gk_{style}_run")];
    let Some(clip) = runs.iter().find(|c| p.play_phase(c, now, now, Phase { speed: 1.0, looped: true, fade: 0, out: 120, planted: false })) else {
        tracing::warn!(shot, "mod menu: no movement for a double sent off");
        return true;
    };
    let front = flat_way(way).unwrap_or([0.0, 1.0, 0.0]);
    let place = [at[0], at[1], him[2]];
    let mut s = SENDS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(was) = s[who.min(1)].take() {
        puff(was.form, was.at, was.front);
    }
    s[who.min(1)] = Some(Sent { number, form, blow: format!("gk_{style}_{what}"), at: place, front, high: at[2] - him[2], struck: None });
    puff(form, place, front);
    tracing::info!(who, shot, clip, ?at, "mod menu: a double sent off");
    true
}

/// Its shot struck (`number`, at `at`): it plays its blow there.
pub(super) fn sent_struck(who: usize, number: u32, at: [f32; 3], now: u64) {
    let mut s = SENDS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(d) = s[who.min(1)].as_mut().filter(|d| d.number == number && d.struck.is_none()) else { return };
    let blow = Phase { speed: 1.0, looped: false, fade: 60, out: 120, planted: false };
    if !SENT[who.min(1)].play_phase(&d.blow, now.saturating_sub(STRUCK_FROM_MS), now, blow) {
        tracing::warn!(clip = d.blow, "mod menu: no blow for a double sent off");
    }
    d.struck = Some(now);
    tracing::info!(who, clip = d.blow, ?at, from = ?d.at, "mod menu: a double sent off strikes");
}

/// One pass of the double `who` sent off: where its shot is now (`shots`: the number, where, the way), or gone in its smoke when its
/// shot is gone without striking, or when its blow is over.
pub(super) fn sent_step(who: usize, shots: &[(u32, [f32; 3], [f32; 3])], now: u64) {
    let mut s = SENDS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(d) = s[who.min(1)].as_mut() else { return };
    let p = &SENT[who.min(1)];
    if follows(d, shots, p.moment(now).map(|m| m.2), now) {
        puff(d.form, p.drawn(now).map_or(d.at, |x| standing(d.at, [d.front[0], d.front[1]], x.pose[0])), d.front);
        tracing::info!(who, struck = d.struck.is_some(), "mod menu: a double sent off gone");
        p.clear();
        s[who.min(1)] = None;
    }
}

/// Where it is now that its shot is where `shots` has it; whether it is over: its shot gone without striking, or its blow over
/// (`ended`: whether its movement is at its end, None when nothing plays).
fn follows(d: &mut Sent, shots: &[(u32, [f32; 3], [f32; 3])], ended: Option<bool>, now: u64) -> bool {
    if let Some(since) = d.struck {
        return now.saturating_sub(since) > STRIKES_MS || ended.unwrap_or(true);
    }
    let Some((_, at, way)) = shots.iter().find(|x| x.0 == d.number) else { return true };
    d.at = [at[0], at[1], at[2] - d.high];
    d.front = flat_way(*way).unwrap_or(d.front);
    false
}

/// None sent off any more, at once.
fn sent_clear(who: usize) {
    SENDS.lock().unwrap_or_else(|e| e.into_inner())[who.min(1)] = None;
    SENT[who.min(1)].clear();
}

/// The way along the ground, if it has one.
fn flat_way(way: [f32; 3]) -> Option<[f32; 3]> {
    let l = way[0].hypot(way[1]);
    (l > 1e-3 && l.is_finite()).then(|| [way[0] / l, way[1] / l, 0.0])
}

/// The doubles sent off, for the effects their movements let out (the Rasengan in their hand): (which body, what it plays, how far
/// into it, whether at its end, its joints, the way it looks). Bodies 4 and 5, after the two fighters and their Stands.
pub(super) fn sent_bearers() -> Vec<(usize, String, f32, bool, Skeleton, [f32; 2])> {
    let now = waypoint_clock();
    let s = SENDS.lock().unwrap_or_else(|e| e.into_inner());
    s.iter()
        .enumerate()
        .filter_map(|(who, d)| {
            let (d, p) = (d.as_ref()?, &SENT[who]);
            let (clip, ms, ended) = p.moment(now)?;
            let (joints, way) = drawn_at(d, p.drawn(now)?);
            Some((4 + who, clip, ms, ended, joints, way))
        })
        .collect()
}

/// Its joints as drawn, and the way it looks.
fn drawn_at(d: &Sent, drawn: larp_modmenu::clips::Drawn) -> (Skeleton, [f32; 2]) {
    let way = [d.front[0], d.front[1]];
    let at = standing(d.at, way, drawn.pose[0]);
    let mut joints: Skeleton = [at; larp_modmenu::scene::JOINTS.len()];
    larp_modmenu::clips::place(&mut joints, &drawn.pose, way, 1.0);
    (joints, way)
}

/// Their bodies for the drawing of this pass: each with the model of the one it is the double of.
pub(super) fn puppets() -> Vec<(u32, Skeleton, Option<larp_modmenu::scene::Turned>, usize)> {
    let now = waypoint_clock();
    let mut all = Vec::new();
    let model = |who: usize| if who == 0 { larp_modmenu::features::goku_model() } else { larp_modmenu::battle::model() };
    for (who, d) in SENDS.lock().unwrap_or_else(|e| e.into_inner()).iter().enumerate() {
        let (Some(d), Some(model)) = (d, model(who)) else { continue };
        let Some(drawn) = SENT[who].drawn(now) else { continue };
        let way = [d.front[0], d.front[1]];
        let at = standing(d.at, way, drawn.pose[0]);
        let turned = drawn.world.as_ref().map(|(w, share)| larp_modmenu::clips::turned(w, way, [at[0], at[1], at[2] + drawn.pose[0][2]], *share));
        let (joints, _) = drawn_at(d, drawn);
        all.push((model, joints, turned, who));
    }
    let out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    for (who, mine) in out.iter().enumerate() {
        if !mine.iter().any(|o| o.shown) {
            continue;
        }
        let Some(model) = (if who == 0 { larp_modmenu::features::goku_model() } else { larp_modmenu::battle::model() }) else { continue };
        for (o, p) in mine.iter().zip(&DOUBLES[who]).filter(|x| x.0.shown) {
            let Some(drawn) = p.drawn(now) else { continue };
            let way = [o.front[0], o.front[1]];
            let at = standing(o.at, way, drawn.pose[0]);
            let mut joints: Skeleton = [at; larp_modmenu::scene::JOINTS.len()];
            larp_modmenu::clips::place(&mut joints, &drawn.pose, way, 1.0);
            let turned = drawn.world.as_ref().map(|(w, share)| larp_modmenu::clips::turned(w, way, [at[0], at[1], at[2] + drawn.pose[0][2]], *share));
            all.push((model, joints, turned, who));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_stands_where_its_own_movement_carries_it() {
        // Facing north: 0.95 m to his right and 0.5 m behind is east and south of where he is.
        let at = standing([10.0, 20.0, 1.0], [0.0, 1.0], [0.95, -0.5, 0.3]);
        assert!((at[0] - 10.95).abs() < 1e-5 && (at[1] - 19.5).abs() < 1e-5 && (at[2] - 1.0).abs() < 1e-5, "{at:?}");
        // Facing east: his right is south.
        let at = standing([0.0; 3], [1.0, 0.0], [0.95, 0.0, 0.0]);
        assert!(at[0].abs() < 1e-5 && (at[1] + 0.95).abs() < 1e-5, "{at:?}");
    }

    #[test]
    fn a_double_sent_off_runs_where_its_shot_is_and_goes_with_it() {
        // Not one of his: nothing is sent off.
        assert!(!sent(1, 0, 3, "ball", [0.0; 3], [0.0, 1.0, 0.0], [0.0; 3], 5));
        let mut d = Sent { number: 7, form: 0, blow: "gk_x_rasengan".into(), at: [0.0; 3], front: [0.0, 1.0, 0.0], high: 0.3, struck: None };
        // Where its shot is, as low as he stood under his hand; turned to the way it goes, along the ground.
        assert!(!follows(&mut d, &[(7, [1.0, 2.0, 1.3], [1.0, 0.0, 0.2])], Some(false), 10));
        assert!((d.at[2] - 1.0).abs() < 1e-5 && d.at[0] == 1.0 && d.at[1] == 2.0 && d.front == [1.0, 0.0, 0.0], "{:?} {:?}", d.at, d.front);
        // Its shot gone without striking: it is gone too.
        assert!(follows(&mut d.clone(), &[(8, [0.0; 3], [0.0, 1.0, 0.0])], Some(false), 20));
        // Struck: there until its blow is over, a second and a half at most, wherever its shot is.
        d.struck = Some(100);
        assert!(!follows(&mut d, &[], Some(false), 600));
        assert!(follows(&mut d, &[], Some(true), 700) && follows(&mut d, &[], Some(false), 1_700));
    }

    #[test]
    fn nobody_has_doubles_beside_what_has_none() {
        // (A form past the last: the table of forms is not read here, the fight's test reads it once from its own folder.)
        let none = larp_modmenu::fighters::FORMS.len();
        clear(1);
        assert_eq!(step(1, none, Some("rush_4"), 100.0, [0.0; 3], [0.0, 1.0, 0.0], false, 10), 0);
        assert_eq!(step(1, none, None, 0.0, [0.0; 3], [0.0, 1.0, 0.0], true, 20), 0);
        assert!(OUT.lock().unwrap_or_else(|e| e.into_inner())[1].iter().all(|o| !o.shown));
    }
}
