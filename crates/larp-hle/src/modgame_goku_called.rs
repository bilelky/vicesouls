//! LOCAL (VICE SOULS, 14/12/2026, docs/custom/STORM_COMBAT_ARCHITECTURE.md): the bodies the two who fight have called (doubles of
//! themselves), shown where the combat runtime has them, with their caller's own model and movements. What they do, for how
//! long and whom they strike is the moveset's.
use super::*;
use larp_modmenu::clips::{CALLED, CALLED_EACH, Phase, Skeleton};
use larp_modmenu::remote::Helper;

#[derive(Clone, Default)]
struct Out {
    /// Its number in the runtime (0: nobody).
    id: u32,
    at: [f32; 3],
    front: [f32; 3],
    clip: String,
    /// Its own model among the props; none: its caller's.
    own: Option<u32>,
    style: String,
}

static OUT: std::sync::Mutex<[[Out; CALLED_EACH]; 2]> = std::sync::Mutex::new([const { [const { Out { id: 0, at: [0.0; 3], front: [0.0, 1.0, 0.0], clip: String::new(), own: None, style: String::new() } }; CALLED_EACH] }; 2]);

/// How many more bodies can be shown for one whose own model is there: what the runtime is told, which never has more.
pub(super) fn shows(model: Option<u32>) -> u32 {
    model.map_or(0, |_| CALLED_EACH as u32)
}

/// One pass: those of `who` (in `form`) as the runtime has them. Each keeps its place from a pass to the next. The runtime never
/// has more of them fighting than there are places; those on their way out, which strike nobody, are the ones that give theirs.
pub(super) fn step(who: usize, (form, style): (usize, &str), there: &[Helper], now: u64) {
    let here = there.iter().filter(|h| !h.leaves).chain(there.iter().filter(|h| h.leaves)).take(CALLED_EACH);
    let there: Vec<&Helper> = here.collect();
    let mut out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let mine = &mut out[who];
    for (o, p) in mine.iter_mut().zip(&CALLED[who]) {
        if o.id != 0 && !there.iter().any(|h| h.id == o.id) {
            *o = Out::default();
            p.clear();
            p.wears(None);
        }
    }
    for h in there {
        let Some(i) = mine.iter().position(|o| o.id == h.id).or_else(|| mine.iter().position(|o| o.id == 0)) else {
            continue;
        };
        let (o, p) = (&mut mine[i], &CALLED[who][i]);
        (o.id, o.at, o.front) = (h.id, h.at, if len3(h.facing) > 0.5 { norm3(h.facing) } else { o.front });
        if o.clip.is_empty() {
            let own = larp_modmenu::bodies::of(form, &h.what);
            o.own = own.map(|b| b.0);
            o.style = own.map_or(style, |b| b.1.style.as_str()).to_owned();
            p.wears(o.own.and_then(larp_modmenu::bodies::path));
        }
        if o.clip != h.clip {
            let how = Phase { speed: 1.0, looped: false, fade: if o.clip.is_empty() { 0 } else { 80 }, out: 120, planted: false };
            let name = format!("gk_{}_{}", o.style, h.clip);
            // Without that movement it stands there all the same, in what it did or on its guard: nobody strikes unseen.
            if !p.play_phase(&name, now, now, how) {
                tracing::warn!(name, "mod menu: no movement for a body called");
                if p.name().is_none() {
                    p.play_phase(&format!("gk_{}_guard", o.style), now, now, Phase { looped: true, ..how });
                }
            }
            o.clip.clone_from(&h.clip);
        }
        p.seek(h.clip_ms);
    }
}

pub(super) fn clear(who: usize) {
    step(who, (0, ""), &[], 0);
}

/// Their bodies for the drawing of this pass.
pub(super) fn puppets() -> Vec<(u32, Skeleton, Option<larp_modmenu::scene::Turned>, usize)> {
    let now = waypoint_clock();
    let out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = Vec::new();
    for (who, mine) in out.iter().enumerate() {
        if mine.iter().all(|o| o.id == 0) {
            continue;
        }
        let Some(model) = (if who == 0 { larp_modmenu::features::goku_model() } else { larp_modmenu::battle::model() }) else { continue };
        for (o, p) in mine.iter().zip(&CALLED[who]).filter(|x| x.0.id != 0) {
            let Some(drawn) = p.drawn(now) else { continue };
            let way = [o.front[0], o.front[1]];
            let mut joints: Skeleton = [o.at; larp_modmenu::scene::JOINTS.len()];
            larp_modmenu::clips::place(&mut joints, &drawn.pose, way, 1.0);
            let turned = drawn.world.as_ref().map(|(w, share)| larp_modmenu::clips::turned(w, way, [o.at[0], o.at[1], o.at[2] + drawn.pose[0][2]], *share));
            all.push((o.own.unwrap_or(model), joints, turned, who));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_keeps_its_place_and_leaves_it() {
        let h = |id, clip: &str| Helper { id, what: "double".into(), clip: clip.into(), clip_ms: 0.0, at: [id as f32, 0.0, 0.0], facing: [0.0, 1.0, 0.0], leaves: false };
        let goes = |id| Helper { leaves: true, ..h(id, "a") };
        let ids = || OUT.lock().unwrap()[0].iter().map(|o| o.id).collect::<Vec<_>>();
        let of = (0, "nobody");
        step(0, of, &[h(7, "a"), h(8, "a"), h(9, "a")], 10);
        assert_eq!(ids()[..3], [7, 8, 9]);
        step(0, of, &[h(9, "b"), h(7, "a"), h(12, "a")], 20);
        assert_eq!(ids()[..3], [7, 12, 9]);
        assert_eq!(OUT.lock().unwrap()[0][2].clip, "b");
        // As many as can be, beside all those on their way out: everyone who fights is shown.
        let full: Vec<Helper> = [goes(7), goes(12)].into_iter().chain((20..20 + CALLED_EACH as u32).map(|id| h(id, "a"))).collect();
        step(0, of, &full, 30);
        assert!((20..20 + CALLED_EACH as u32).all(|id| ids().contains(&id)), "{:?}", ids());
        clear(0);
        assert!(ids().iter().all(|id| *id == 0) && puppets().is_empty());
        assert_eq!((shows(None), shows(Some(1))), (0, CALLED_EACH as u32));
    }
}
