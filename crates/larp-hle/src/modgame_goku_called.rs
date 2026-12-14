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
}

static OUT: std::sync::Mutex<[[Out; CALLED_EACH]; 2]> = std::sync::Mutex::new([const { [const { Out { id: 0, at: [0.0; 3], front: [0.0, 1.0, 0.0], clip: String::new() } }; CALLED_EACH] }; 2]);

/// One pass: those of `who` as the runtime has them. Each keeps its place from a pass to the next; past the room there is for
/// them they strike unseen, which is said once.
pub(super) fn step(who: usize, style: &str, there: &[Helper], now: u64) {
    let mut out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    let mine = &mut out[who];
    for (o, p) in mine.iter_mut().zip(&CALLED[who]) {
        if o.id != 0 && !there.iter().any(|h| h.id == o.id) {
            *o = Out::default();
            p.clear();
        }
    }
    for h in there {
        let Some(i) = mine.iter().position(|o| o.id == h.id).or_else(|| mine.iter().position(|o| o.id == 0)) else {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(most = CALLED_EACH, "mod menu: more bodies called than can be shown"));
            continue;
        };
        let (o, p) = (&mut mine[i], &CALLED[who][i]);
        (o.id, o.at, o.front) = (h.id, h.at, if len3(h.facing) > 0.5 { norm3(h.facing) } else { o.front });
        if o.clip != h.clip {
            let name = format!("gk_{style}_{}", h.clip);
            if !p.play_phase(&name, now, now, Phase { speed: 1.0, looped: false, fade: if o.clip.is_empty() { 0 } else { 80 }, out: 120, planted: false }) {
                tracing::warn!(name, "mod menu: no movement for a body called");
                p.clear();
            }
            o.clip.clone_from(&h.clip);
        }
        p.seek(h.clip_ms);
    }
}

pub(super) fn clear(who: usize) {
    step(who, "", &[], 0);
}

/// Their bodies for the drawing of this pass.
pub(super) fn puppets() -> Vec<(u32, Skeleton, Option<larp_modmenu::scene::Turned>)> {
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
            all.push((model, joints, turned));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_keeps_its_place_and_leaves_it() {
        let h = |id, clip: &str| Helper { id, what: "double".into(), clip: clip.into(), clip_ms: 0.0, at: [id as f32, 0.0, 0.0], facing: [0.0, 1.0, 0.0] };
        let ids = || OUT.lock().unwrap()[0].iter().map(|o| o.id).collect::<Vec<_>>();
        step(0, "nobody", &[h(7, "a"), h(8, "a"), h(9, "a")], 10);
        assert_eq!(ids(), [7, 8, 9, 0]);
        step(0, "nobody", &[h(9, "b"), h(7, "a"), h(12, "a"), h(13, "a"), h(14, "a")], 20);
        assert_eq!(ids(), [7, 12, 9, 13], "one more than there is room for is left out");
        assert_eq!(OUT.lock().unwrap()[0][2].clip, "b");
        clear(0);
        assert_eq!(ids(), [0; 4]);
        assert!(puppets().is_empty());
    }
}
