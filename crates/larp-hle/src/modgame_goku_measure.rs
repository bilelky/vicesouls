//! LOCAL (17/12/2026): what a fight was, in numbers, for whoever reads the log after it (the player: "tout ce qui peut etre
//! mesure et analyse sur les logs"). It reads what the runtime answers for each of the two and changes nothing. One line for
//! each thing done (`MEASURE, action`: its clips and how long each played, how near it came, whom it met and how it ended),
//! one for each blow that met someone (`MEASURE, hit`), one a second of a battle (`MEASURE, state`), one when it is over
//! (`MEASURE, battle`). What the effects looked like is `larp_modmenu::vfx::ledger`'s.
use super::*;
use larp_modmenu::remote::{Answer, React, Said};
use larp_modmenu::vfx::ledger::WHO;

/// One of the two as this pass finds it.
pub(super) struct Side<'a> {
    pub answer: &'a Answer,
    pub id: u64,
    pub at: [f32; 3],
    /// The technique asked at this pass.
    pub asked: Option<u32>,
}

/// What one of them is doing: every clip of one movement (`rasengan_start`, `rasengan_run`...).
#[derive(Clone, Debug, Default)]
struct Action {
    what: String,
    technique: String,
    clips: Vec<(String, f32)>,
    began: u64,
    from: [f32; 3],
    was: [f32; 3],
    moved: f32,
    fastest: f32,
    /// From the other: as it began, at its nearest, now.
    gap: Option<[f32; 3]>,
    hits: u32,
    guarded: u32,
    evaded: u32,
    damage: f32,
    hurt: f32,
    ki: f32,
    /// It was both striking at each other at once: how much of it was his.
    trade: Option<f32>,
}

/// What one of them did in a battle.
#[derive(Clone, Debug, Default)]
struct Count {
    actions: u32,
    landed: u32,
    hits: u32,
    guarded: u32,
    evaded: u32,
    damage: f32,
    hardest: f32,
    combo: u32,
    launched: u32,
    outs: u32,
    ki: f32,
    moved: f32,
    /// By the techniques and what each blow belongs to: times, times landed, damage.
    by: std::collections::BTreeMap<String, (u32, u32, f32)>,
}

#[derive(Debug, Default)]
struct Battle {
    began: u64,
    told: bool,
    state: u64,
    passes: u32,
    longest_ms: u64,
    late: u32,
    gap: f64,
    counts: [Count; 2],
}

#[derive(Debug, Default)]
struct Measure {
    doing: [Option<Action>; 2],
    energy: [f32; 2],
    /// The technique asked last, and when: it is what begins within a moment of it.
    asked: [Option<(String, u64)>; 2],
    battle: Option<Battle>,
}

const ASKED_MS: u64 = 500;

static MEASURE: std::sync::Mutex<Option<Measure>> = std::sync::Mutex::new(None);

/// What a clip belongs to: its first word.
fn of(clip: &str) -> &str {
    clip.split('_').next().unwrap_or(clip)
}

/// Whether he is made to do it: struck, sent off, down.
fn suffers(what: &str) -> bool {
    matches!(
        what,
        "reel"
            | "stagger"
            | "hurt"
            | "launch"
            | "lifted"
            | "bound"
            | "helpless"
            | "ground"
            | "wall"
            | "stun"
            | "knocked"
            | "crumble"
            | "guard"
            | "grab"
            | "lying"
            | "get"
            | "recover"
            | "fall"
    )
}

fn r(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

impl Action {
    fn outcome(&self, next: &str) -> &'static str {
        match () {
            _ if suffers(&self.what) => "",
            _ if self.trade.is_some() => "exchange",
            _ if self.hits > self.guarded + self.evaded => "landed",
            _ if self.guarded > 0 => "guarded",
            _ if self.evaded > 0 => "evaded",
            _ if suffers(of(next)) && of(next) != "guard" => "broken",
            _ => "met_nobody",
        }
    }

    fn written(&self, who: usize, next: &str, now: u64) {
        let clips = self
            .clips
            .iter()
            .map(|(c, ms)| format!("{c}:{ms:.0}"))
            .collect::<Vec<_>>()
            .join(" ");
        let gap = self
            .gap
            .map(|g| g.map(|v| format!("{v:.2}")).join(" "))
            .unwrap_or_default();
        tracing::info!(
            who = WHO[who], what = %self.what, technique = %self.technique, outcome = self.outcome(next), ms = now.saturating_sub(self.began), clips = %clips, gap_m = %gap, moved_m = r(self.moved), fastest = r(self.fastest),
            rose_m = r(self.was[2] - self.from[2]), hits = self.hits, guarded = self.guarded, evaded = self.evaded, damage = r(self.damage), hurt = r(self.hurt), ki = self.ki as i64, then = next, "mod menu: MEASURE, action"
        );
    }
}

impl Battle {
    fn written(&mut self, why: &str, life: [f32; 2], now: u64) {
        if std::mem::replace(&mut self.told, true) {
            return;
        }
        let n = self.passes.max(1);
        let ms = now.saturating_sub(self.began);
        tracing::info!(
            why,
            seconds = r(ms as f32 / 1000.0),
            his_life = r(life[0]),
            its_life = r(life[1]),
            passes = self.passes,
            pass_ms = r(ms as f32 / n as f32),
            longest_ms = self.longest_ms,
            over_25_ms = self.late,
            gap_m = r((self.gap / f64::from(n)) as f32),
            "mod menu: MEASURE, battle"
        );
        for (who, c) in self.counts.iter().enumerate() {
            let by =
                c.by.iter()
                    .map(|(k, (n, ok, d))| format!("{k}:{ok}/{n}:{d:.0}"))
                    .collect::<Vec<_>>()
                    .join(" ");
            tracing::info!(who = WHO[who], actions = c.actions, landed = c.landed, hits = c.hits, guarded = c.guarded, evaded = c.evaded, damage = r(c.damage), hardest = r(c.hardest), combo = c.combo, launched = c.launched, ways_out = c.outs, ki = c.ki as i64, moved_m = r(c.moved), by = %by, "mod menu: MEASURE, battle of");
        }
    }
}

/// One pass: what the runtime answers for him and, in a battle, for the other.
/// Whether a battle has just ended.
pub(super) fn pass(sides: [Option<Side>; 2], dt_ms: u64, now: u64) -> bool {
    MEASURE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Measure::default)
        .pass(sides, dt_ms, now)
}

impl Measure {
    fn pass(&mut self, sides: [Option<Side>; 2], dt_ms: u64, now: u64) -> bool {
        let m = self;
        let mut ended = false;
        let life = [0, 1].map(|k| sides[k].as_ref().map_or(0.0, |s| s.answer.life));
        let ids = [0, 1].map(|k| sides[k].as_ref().map_or(0, |s| s.id));
        let gap = sides[0]
            .as_ref()
            .zip(sides[1].as_ref())
            .map(|(a, b)| len3(sub3(a.at, b.at)));
        // A battle begins with the other, again when it is made whole, and is over with it or with one of the two.
        let whole = sides[1]
            .as_ref()
            .is_some_and(|s| !s.answer.out && s.answer.life >= s.answer.life_most);
        if m.battle
            .as_ref()
            .is_some_and(|b| b.told && whole && sides.iter().flatten().all(|s| !s.answer.out))
        {
            m.battle = None;
        }
        match (&mut m.battle, gap) {
            (None, Some(_)) => {
                m.battle = Some(Battle {
                    began: now,
                    ..Default::default()
                })
            }
            (Some(b), None) => {
                ended |= !b.told;
                b.written("left", life, now);
                m.battle = None;
            }
            _ => {}
        }
        for (k, side) in sides.iter().enumerate() {
            let Some(side) = side else {
                m.doing[k] = None;
                continue;
            };
            let a = side.answer;
            if let Some(slot) = side.asked {
                m.asked[k] = a
                    .techniques
                    .iter()
                    .find(|t| t.slot == slot)
                    .map(|t| (t.name.clone(), now));
            }
            let spent = (m.energy[k] - a.tank.energy).max(0.0);
            m.energy[k] = a.tank.energy;
            if let Some(d) = &mut m.doing[k] {
                let step = len3(sub3(side.at, d.was));
                d.moved += step;
                (d.was, d.ki) = (side.at, d.ki + spent);
                d.fastest = d.fastest.max(len3(a.velocity));
                if let (Some(g), Some(now)) = (&mut d.gap, gap) {
                    (g[1], g[2]) = (g[1].min(now), now);
                }
            }
            for said in &a.said {
                match said {
                    Said::Play { clip, .. } => {
                        let what = of(clip);
                        if m.doing[k].as_ref().is_none_or(|d| d.what != what) {
                            if let Some(d) = m.doing[k].take() {
                                d.written(k, clip, now);
                                count(&mut m.battle, k, &d, clip);
                            }
                            let technique = if suffers(what) {
                                String::new()
                            } else {
                                m.asked[k]
                                    .take()
                                    .filter(|a| now.saturating_sub(a.1) < ASKED_MS)
                                    .map(|a| a.0)
                                    .unwrap_or_default()
                            };
                            m.doing[k] = Some(Action {
                                what: what.to_owned(),
                                technique,
                                began: now,
                                from: side.at,
                                was: side.at,
                                gap: gap.map(|g| [g; 3]),
                                ..Default::default()
                            });
                        }
                        if let Some(d) = &mut m.doing[k] {
                            d.clips.push((clip.clone(), 0.0));
                        }
                        if let Some(b) = m.battle.as_mut().filter(|b| !b.told) {
                            b.counts[k].launched +=
                                u32::from(clip == "launch_start" || clip == "lifted");
                            b.counts[k].outs += u32::from(
                                clip == "guard_mid"
                                    && m.doing[k].as_ref().is_some_and(|d| d.clips.len() == 1)
                                    || clip == "guard_counter",
                            );
                        }
                    }
                    Said::Hit {
                        ball,
                        target,
                        damage,
                        push,
                        react,
                        at,
                        taken,
                        kept,
                        ..
                    } if *react != React::None || *damage > 0.0 => {
                        let whom = ids.iter().position(|id| *id != 0 && id == target);
                        let t = taken.unwrap_or_default();
                        let clip = m.doing[k]
                            .as_ref()
                            .and_then(|d| d.clips.last())
                            .map_or("", |c| c.0.as_str())
                            .to_owned();
                        let met = whom
                            .and_then(|w| m.doing[w].as_ref())
                            .and_then(|d| d.clips.last())
                            .map_or("", |c| c.0.as_str())
                            .to_owned();
                        tracing::info!(
                            who = WHO[k], whom = whom.map_or("passer_by", |w| WHO[w]), damage = r(*damage), push = r(*push), ?react, guarded = t.guarded, evaded = t.evaded, out = t.out, kept, by_ball = ball.is_some(), by = %clip, by_ms = a.clip_ms as u32,
                            while_ = %met, combo = a.combo, life = r(whom.map_or(0.0, |w| life[w])), far_m = r(len3(sub3(*at, side.at))), gap_m = r(gap.unwrap_or(0.0)), height_m = r(at[2] - side.at[2]), "mod menu: MEASURE, hit"
                        );
                        let lost = if t.evaded { 0.0 } else { *damage };
                        if let Some(d) = &mut m.doing[k] {
                            (d.hits, d.guarded, d.evaded, d.damage) = (
                                d.hits + 1,
                                d.guarded + u32::from(t.guarded),
                                d.evaded + u32::from(t.evaded),
                                d.damage + lost,
                            );
                        }
                        if let Some(d) = whom.and_then(|w| m.doing[w].as_mut()) {
                            d.hurt += lost;
                        }
                        if let Some(b) = m.battle.as_mut().filter(|b| !b.told && whom.is_some()) {
                            let c = &mut b.counts[k];
                            (c.hits, c.guarded, c.evaded, c.damage) = (
                                c.hits + 1,
                                c.guarded + u32::from(t.guarded),
                                c.evaded + u32::from(t.evaded),
                                c.damage + lost,
                            );
                            (c.hardest, c.combo) = (c.hardest.max(lost), c.combo.max(a.combo));
                        }
                    }
                    Said::Trade { share, end } => {
                        if let Some(d) = &mut m.doing[k] {
                            d.trade = Some(*share);
                        }
                        if let Some(end) = end {
                            tracing::info!(
                                who = WHO[k],
                                ?end,
                                share = r(*share),
                                "mod menu: MEASURE, exchange of blows over"
                            );
                        }
                    }
                    Said::Over => {
                        if let Some(d) = m.doing[k].take() {
                            d.written(k, "", now);
                            count(&mut m.battle, k, &d, "");
                        }
                    }
                    _ => {}
                }
            }
            if let Some(last) = m.doing[k].as_mut().and_then(|d| d.clips.last_mut()) {
                last.1 = last.1.max(a.clip_ms);
            }
        }
        if let (Some(b), Some(gap)) = (&mut m.battle, gap)
            && !b.told
        {
            b.passes += 1;
            b.gap += f64::from(gap);
            b.longest_ms = b.longest_ms.max(dt_ms);
            b.late += u32::from(dt_ms > 25);
            if now.saturating_sub(b.state) >= 1_000 {
                b.state = now;
                let say = |k: usize| {
                    let (s, d) = (
                        sides[k].as_ref(),
                        m.doing[k].as_ref().and_then(|d| d.clips.last()),
                    );
                    s.map_or(String::new(), |s| format!("life {:.0} ki {:.0} stocks {:.1} at {:.1} {:.1} {:.1} speed {:.1} {:?} {}:{:.0}", s.answer.life, s.answer.tank.energy, s.answer.tank.stocks, s.at[0], s.at[1], s.at[2], len3(s.answer.velocity), s.answer.thrown, d.map_or("free", |d| &d.0), s.answer.clip_ms))
                };
                tracing::info!(gap_m = r(gap), him = %say(0), other = %say(1), "mod menu: MEASURE, state");
            }
            if let Some(k) = sides
                .iter()
                .position(|s| s.as_ref().is_some_and(|s| s.answer.out))
            {
                for (who, d) in m.doing.iter().enumerate() {
                    if let Some(d) = d {
                        b.counts[who].add(d, "");
                    }
                }
                b.written(if k == 0 { "lost" } else { "won" }, life, now);
                ended = true;
            }
        }
        ended
    }
}

fn count(battle: &mut Option<Battle>, who: usize, d: &Action, next: &str) {
    if let Some(b) = battle.as_mut().filter(|b| !b.told) {
        b.counts[who].add(d, next);
    }
}

impl Count {
    fn add(&mut self, d: &Action, next: &str) {
        (self.ki, self.moved) = (self.ki + d.ki, self.moved + d.moved);
        if suffers(&d.what) {
            return;
        }
        let landed = d.outcome(next) == "landed";
        (self.actions, self.landed) = (self.actions + 1, self.landed + u32::from(landed));
        let name = if d.trade.is_some() {
            "exchange".to_owned()
        } else if d.technique.is_empty() {
            d.what.clone()
        } else {
            d.technique.replace([' ', ':'], "_")
        };
        let by = self.by.entry(name).or_default();
        (by.0, by.1, by.2) = (by.0 + 1, by.1 + u32::from(landed), by.2 + d.damage);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(clip: &str) -> Said {
        Said::Play {
            clip: clip.into(),
            fade: 0.0,
            looped: false,
            set: 1,
        }
    }

    /// A technique counts once, with all its clips and what it did to the other; what interrupts it is its end.
    #[test]
    fn a_technique_is_one_action_and_its_blows_are_counted() {
        let one = |clip_ms: f32, said: Vec<Said>, life: f32, out: bool| Answer {
            said,
            clip_ms,
            life,
            life_most: 100.0,
            out,
            ..Default::default()
        };
        let m = std::cell::RefCell::new(Measure::default());
        let go = |his: Answer, its: Answer, gap: f32, now: u64| {
            m.borrow_mut().pass(
                [
                    Some(Side {
                        answer: &his,
                        id: 1,
                        at: [0.0; 3],
                        asked: None,
                    }),
                    Some(Side {
                        answer: &its,
                        id: 2,
                        at: [0.0, gap, 0.0],
                        asked: None,
                    }),
                ],
                16,
                now,
            )
        };
        let seen = |f: &mut dyn FnMut(&Measure)| f(&m.borrow());
        go(
            one(0.0, vec![play("rasengan_start")], 100.0, false),
            one(0.0, vec![], 100.0, false),
            9.0,
            1_000,
        );
        go(
            one(500.0, vec![play("rasengan_run")], 100.0, false),
            one(0.0, vec![], 100.0, false),
            4.0,
            1_500,
        );
        let hit = Said::Hit {
            ball: None,
            target: 2,
            damage: 30.0,
            push: 0.0,
            react: React::Stagger,
            at: [0.0, 1.0, 0.0],
            way: [0.0, 1.0, 0.0],
            taken: Some(Default::default()),
            kept: false,
        };
        go(
            one(200.0, vec![hit], 100.0, false),
            one(0.0, vec![play("reel_left")], 70.0, false),
            1.0,
            1_700,
        );
        seen(&mut |m| {
            let d = m.doing[0].as_ref().unwrap();
            assert_eq!(
                (d.what.as_str(), d.clips.len(), d.hits, d.damage),
                ("rasengan", 2, 1, 30.0)
            );
            assert_eq!(d.gap, Some([9.0, 1.0, 1.0]));
            assert_eq!(d.outcome("reel_left"), "landed");
        });
        // Struck out of the next one, before it met anybody; then the other's end is the battle's.
        go(
            one(0.0, vec![play("heavy_up")], 100.0, false),
            one(0.0, vec![], 70.0, false),
            1.0,
            2_000,
        );
        go(
            one(0.0, vec![play("launch_start")], 90.0, false),
            one(0.0, vec![], 70.0, false),
            1.0,
            2_100,
        );
        assert!(go(
            one(0.0, vec![Said::Over], 90.0, false),
            one(0.0, vec![], 0.0, true),
            1.0,
            2_400
        ));
        assert!(
            !go(
                one(0.0, vec![], 90.0, false),
                one(0.0, vec![], 0.0, true),
                1.0,
                2_500
            ),
            "told once"
        );
        seen(&mut |m| {
            let b = m.battle.as_ref().unwrap();
            let c = &b.counts[0];
            assert!(b.told);
            assert_eq!((c.actions, c.landed, c.hits, c.launched), (2, 1, 1, 1));
            assert_eq!(c.by["rasengan"], (1, 1, 30.0));
            assert_eq!(c.by["heavy"], (1, 0, 0.0));
        });
        // Made whole again, another begins.
        go(
            one(0.0, vec![], 100.0, false),
            one(0.0, vec![], 100.0, false),
            3.0,
            9_000,
        );
        seen(&mut |m| {
            assert!(
                m.battle
                    .as_ref()
                    .is_some_and(|b| !b.told && b.began == 9_000)
            )
        });
    }
}
