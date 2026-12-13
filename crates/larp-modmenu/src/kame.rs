//! LOCAL (VICE SOULS, 12/12/2026): the KAMEHAMEHA in phases. A state machine alone: it is told the time and the button,
//! it answers what to play and when the beam starts and stops; the game adapter does the rest (the clips, the sounds,
//! the beam, the damage). Nothing here reads a clock, a file or the game, so a sequence replays the same.
//!
//! Held, it is charged as long as the button is: whole, the power stays whole and the pose and the ball are kept until
//! the button is let go (the player's choice, 12/12). The game it comes from fires by itself at the whole charge, and
//! does not let one of its beams be charged at all: [`Timing::strict`] gives that back (`LARP_GOKU_STRICT=1`, or the
//! menu's STRICT BT3).
//!
//! Stance (the hands brought to the hip) -> Charge (looped while the button is held) -> Thrust (the hands thrown
//! ahead; the beam leaves when they arrive, [`Timing::fire`]) -> Beam (looped while it lasts) -> Recover -> over.
//! Each phase begins at the instant the one before it ended, not at the pass that saw it: the clips, made to follow one
//! another, are never held still for a pass nor cut.

/// The five clips (local files in `characters\goku\anims`).
pub const CLIPS: [&str; 5] = ["gk_kame_stance", "gk_kame_charge", "gk_kame_thrust", "gk_kame_beam", "gk_kame_recover"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Stance,
    Charge,
    Thrust,
    Beam,
    Recover,
    Over,
}

/// Milliseconds: the clips' lengths, and the technique's own choices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub stance: u64,
    pub thrust: u64,
    /// Into the thrust, when the hands are out: the beam leaves then.
    pub fire: u64,
    pub recover: u64,
    /// The least charge, the one at which the power is whole, and the longest held (it fires by itself then; `None`: never
    /// while it is held).
    pub charge_least: u64,
    pub charge_whole: u64,
    pub charge_most: Option<u64>,
    /// The beam's time without power and at whole power.
    pub beam: (u64, u64),
}

impl Timing {
    /// The technique's choices over the clips' lengths. `fire` is frame 12 of the 18 of the thrust's clip (60 a
    /// second): the frame the hands stop at, arms out, measured on the retargeted clip.
    pub fn new(stance: u64, thrust: u64, recover: u64, strong: bool) -> Timing {
        let fire = 200.min(thrust);
        if strong {
            Timing { stance, thrust, fire, recover, charge_least: 2_000, charge_whole: 4_400, charge_most: None, beam: (2_600, 4_800) }
        } else {
            Timing { stance, thrust, fire, recover, charge_least: 600, charge_whole: 2_700, charge_most: None, beam: (1_300, 3_400) }
        }
    }
}

impl Timing {
    /// A form's own (`crate::forms`): `fire` from its thrust's mark; the beam as long whatever the charge. `held`: the
    /// source game charges it while held, from nothing to whole in `charge`; else it has only a wind-up of that length,
    /// after which its power is whole: a tap makes that wind-up, and held it waits there too.
    pub fn of(stance: u64, thrust: u64, recover: u64, fire: u64, held: bool, charge: u64, beam: u64) -> Timing {
        Timing { stance, thrust, fire: fire.min(thrust), recover, charge_least: if held { 0 } else { charge }, charge_whole: charge.max(1), charge_most: None, beam: (beam, beam) }
    }

    /// As the source game has it: gone by itself once whole (one without a charge at the end of its wind-up, whatever is
    /// held).
    pub fn strict(self) -> Timing {
        Timing { charge_most: Some(self.charge_whole), ..self }
    }
}

/// What the player and the game say at a pass.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// The technique's button held.
    pub held: bool,
    /// Given up by the player: the charge let go without a beam, the beam cut short; he comes back to his guard.
    pub cancel: bool,
    /// Taken from him (dead, thrown down): over at once.
    pub broken: bool,
}

/// What the game adapter does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// A phase's clip from `began`, `fade` milliseconds over what is drawn.
    Play { phase: Phase, began: u64, fade: u64 },
    /// The beam leaves, with this power (0 to 1).
    Fire { at: u64, power: f32 },
    BeamEnds { at: u64 },
    Over { broken: bool },
}

#[derive(Clone, Debug)]
pub struct Kame {
    pub timing: Timing,
    phase: Phase,
    /// When the phase began.
    began: u64,
    /// How long it was charged.
    charged: u64,
    fired: bool,
}

impl Kame {
    pub fn new(timing: Timing, now: u64) -> (Kame, Act) {
        (Kame { timing, phase: Phase::Stance, began: now, charged: 0, fired: false }, Act::Play { phase: Phase::Stance, began: now, fade: 160 })
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The charge so far, 0 to 1 (the ball's size, then the beam's power).
    pub fn power(&self, now: u64) -> f32 {
        let ms = if self.phase == Phase::Charge { now.saturating_sub(self.began) } else { self.charged };
        (ms as f32 / self.timing.charge_whole.max(1) as f32).min(1.0)
    }

    /// Nothing of it goes on for these `ms`.
    pub fn waits(&mut self, ms: u64) {
        self.began += ms;
    }

    /// When the phase it is in began.
    pub fn began(&self) -> u64 {
        self.began
    }

    pub fn beam_ms(&self) -> u64 {
        let (least, most) = self.timing.beam;
        least + ((most - least) as f32 * self.power(self.began)) as u64
    }

    fn to(&mut self, phase: Phase, at: u64, fade: u64, out: &mut Vec<Act>) {
        self.phase = phase;
        self.began = at;
        out.push(if phase == Phase::Over { Act::Over { broken: false } } else { Act::Play { phase, began: at, fade } });
    }

    /// What happens up to `now` (several phases when the passes are far apart), in order.
    pub fn step(&mut self, now: u64, input: Input) -> Vec<Act> {
        let mut out = Vec::new();
        if self.phase == Phase::Over {
            return out;
        }
        if input.broken {
            if self.phase == Phase::Beam || self.phase == Phase::Thrust && self.fired {
                out.push(Act::BeamEnds { at: now });
            }
            self.phase = Phase::Over;
            out.push(Act::Over { broken: true });
            return out;
        }
        if input.cancel && matches!(self.phase, Phase::Stance | Phase::Charge | Phase::Beam) {
            if self.phase == Phase::Beam {
                out.push(Act::BeamEnds { at: now });
                self.to(Phase::Recover, now, 60, &mut out);
            } else {
                // From the hip, not from the arms out: a longer fade over the recovery.
                self.to(Phase::Recover, now, 180, &mut out);
            }
        }
        loop {
            let t = self.timing;
            let age = now.saturating_sub(self.began);
            match self.phase {
                Phase::Stance if age >= t.stance => self.to(Phase::Charge, self.began + t.stance, 0, &mut out),
                Phase::Charge if t.charge_most.is_some_and(|m| age >= m) || !input.held && age >= t.charge_least => {
                    // Let go before the least charge: it fires at that instant; else now.
                    let at = t.charge_most.filter(|m| age >= *m).map_or(now, |m| self.began + m);
                    self.charged = at - self.began;
                    // The loop is cut anywhere in its slow breathing: a short fade hides the few millimetres.
                    self.to(Phase::Thrust, at, 50, &mut out);
                }
                Phase::Thrust if !self.fired && age >= t.fire => {
                    self.fired = true;
                    out.push(Act::Fire { at: self.began + t.fire, power: self.power(now) });
                }
                Phase::Thrust if age >= t.thrust => self.to(Phase::Beam, self.began + t.thrust, 0, &mut out),
                Phase::Beam if age >= self.beam_ms() => {
                    let at = self.began + self.beam_ms();
                    out.push(Act::BeamEnds { at });
                    self.to(Phase::Recover, at, 50, &mut out);
                }
                Phase::Recover if age >= t.recover => {
                    self.to(Phase::Over, self.began + t.recover, 0, &mut out);
                    return out;
                }
                _ => return out,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timing() -> Timing {
        Timing::new(200, 283, 200, false)
    }

    /// The acts of a run of passes `step` ms apart, the button held until `release`.
    fn run(step: u64, release: u64, cancel: Option<u64>) -> Vec<Act> {
        let (mut k, first) = Kame::new(timing(), 1_000);
        let mut all = vec![first];
        let mut now = 1_000;
        while k.phase() != Phase::Over {
            now += step;
            all.extend(k.step(now, Input { held: now < release, cancel: cancel.is_some_and(|c| now >= c && now < c + step), broken: false }));
            assert!(now < 60_000, "never over");
        }
        all
    }

    #[test]
    fn a_held_charge_fires_when_let_go_and_each_phase_follows_the_last() {
        let all = run(16, 4_000, None);
        let phases: Vec<Phase> = all.iter().filter_map(|a| if let Act::Play { phase, .. } = a { Some(*phase) } else { None }).collect();
        assert_eq!(phases, [Phase::Stance, Phase::Charge, Phase::Thrust, Phase::Beam, Phase::Recover]);
        assert_eq!(all[1], Act::Play { phase: Phase::Charge, began: 1_200, fade: 0 });
        let Act::Play { phase: Phase::Thrust, began, .. } = all[2] else { panic!("{:?}", all[2]) };
        assert!((4_000..4_016).contains(&began));
        assert_eq!(all[3], Act::Fire { at: began + 200, power: 1.0 });
        assert_eq!(all[4], Act::Play { phase: Phase::Beam, began: began + 283, fade: 0 });
        assert_eq!(all[5], Act::BeamEnds { at: began + 283 + 3_400 });
        assert_eq!(*all.last().unwrap(), Act::Over { broken: false });
    }

    /// When it fires and how strong, the button let go at `held`, passes of `pass` ms.
    fn fires(t: Timing, held: u64, pass: u64) -> (u64, f32) {
        let (mut k, _) = Kame::new(t, 0);
        (1..60_000 / pass).map(|n| n * pass).find_map(|now| k.step(now, Input { held: now < held, ..Default::default() }).into_iter().find_map(|a| if let Act::Fire { at, power } = a { Some((at, power)) } else { None })).expect("never fired")
    }

    #[test]
    fn a_form_s_own_waits_for_the_button_and_strict_does_not() {
        let charged = Timing::of(200, 283, 200, 200, true, 2_000, 2_000);
        assert_eq!(fires(charged, 0, 1).0, 400);
        assert_eq!(fires(charged, 1_200, 1), (1_400, 0.5));
        assert_eq!(fires(charged, 9_999, 1), (9_999 + 200, 1.0));
        assert_eq!(fires(charged.strict(), 9_999, 1), (2_400, 1.0));
        assert_eq!(fires(charged.strict(), 1_200, 1), (1_400, 0.5));
        // One the source does not charge (SUPER SAIYAN 4's): its wind-up for a tap, whole; held, it waits; strict, never.
        let plain = Timing::of(400, 283, 217, 200, false, 500, 2_000);
        assert_eq!(fires(plain, 0, 1), (1_100, 1.0));
        assert_eq!(fires(plain, 9_999, 1), (9_999 + 200, 1.0));
        assert_eq!(fires(plain.strict(), 9_999, 1), fires(plain.strict(), 0, 1));
    }

    #[test]
    fn held_two_five_ten_twenty_seconds_it_waits_at_whole_power() {
        for t in [timing(), Timing::new(200, 283, 200, true), Timing::of(200, 283, 200, 200, true, 3_000, 2_000), Timing::of(400, 283, 217, 200, false, 500, 2_000)] {
            for held in [2_000, 5_000, 10_000, 20_000] {
                for pass in [1, 16, 33, 250] {
                    let (at, power) = fires(t, held, pass);
                    // Gone at the first pass after the button, not before, not later than that pass and the thrust.
                    let least = held.max(t.stance + t.charge_least) + t.fire;
                    assert!((least..least + pass.max(1) + pass).contains(&at), "{held} ms, passes of {pass}: {at}, {least}");
                    assert!(power <= 1.0 && (held < t.stance + t.charge_whole + pass || power == 1.0), "{held}: {power}");
                }
            }
            // Given up after twenty seconds: no beam.
            let (mut k, _) = Kame::new(t, 0);
            let mut all = Vec::new();
            for now in (0..25_000).step_by(16) {
                all.extend(k.step(now, Input { held: true, cancel: (20_000..20_016).contains(&now), broken: false }));
            }
            assert!(k.phase() == Phase::Over && !all.iter().any(|a| matches!(a, Act::Fire { .. })));
        }
    }

    #[test]
    fn one_beam_whatever_the_passes() {
        // Passes of 1 ms to 1 s (a stall): the same acts once each, in order, never an event lost or doubled.
        for step in [1, 7, 16, 33, 250, 1_000, 20_000] {
            let all = run(step, 0, None);
            assert_eq!(all.iter().filter(|a| matches!(a, Act::Fire { .. })).count(), 1, "{step}");
            assert_eq!(all.iter().filter(|a| matches!(a, Act::BeamEnds { .. })).count(), 1, "{step}");
            let fire = all.iter().position(|a| matches!(a, Act::Fire { .. })).unwrap();
            let end = all.iter().position(|a| matches!(a, Act::BeamEnds { .. })).unwrap();
            assert!(fire < end, "{step}");
        }
        assert_eq!(run(16, 0, None), run(16, 0, None));
    }

    #[test]
    fn a_tap_charges_the_least() {
        let fire = |all: Vec<Act>| all.into_iter().find_map(|a| if let Act::Fire { at, power } = a { Some((at, power)) } else { None }).unwrap();
        let (at, power) = fire(run(1, 0, None));
        assert_eq!(at, 1_000 + 200 + 600 + 200);
        assert!((power - 600.0 / 2_700.0).abs() < 1e-3);
    }

    #[test]
    fn given_up_there_is_no_beam_and_he_comes_back() {
        let all = run(16, u64::MAX, Some(2_000));
        assert!(!all.iter().any(|a| matches!(a, Act::Fire { .. } | Act::BeamEnds { .. })));
        assert!(matches!(all[all.len() - 2], Act::Play { phase: Phase::Recover, fade: 180, .. }));
        // The beam cut short.
        let all = run(16, 0, Some(2_600));
        assert_eq!(all.iter().filter(|a| matches!(a, Act::BeamEnds { .. })).count(), 1);
        assert!(matches!(all[all.len() - 1], Act::Over { broken: false }));
    }

    #[test]
    fn broken_it_is_over_at_once_and_the_beam_with_it() {
        let (mut k, _) = Kame::new(timing(), 0);
        for now in [500, 900, 1_150] {
            k.step(now, Input::default());
        }
        assert_eq!(k.phase(), Phase::Thrust);
        assert_eq!(k.step(1_160, Input { broken: true, ..Default::default() }), [Act::BeamEnds { at: 1_160 }, Act::Over { broken: true }]);
        assert!(k.step(1_200, Input::default()).is_empty());
    }
}
