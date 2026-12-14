//! The runtime's own pilots: what an actor without a player presses. A pilot only presses the buttons a player has (and asks
//! for techniques by their slot), so it pays the same costs, waits for the same frames and is refused the same things. It
//! weighs what it sees: how far the other is, what that one does, what comes at it, what it has left. Better pilots see
//! sooner, guard oftener and pick the costly thing at the right time. Its little luck is its own: the same inputs give the
//! same fight.
#![forbid(unsafe_code)]

use crate::abi::*;
use crate::moveset::Moveset;

/// What an actor's pilot sees at a step.
pub struct Sight<'a> {
    pub set: &'a Moveset,
    pub pilot: u32,
    /// 0 a beginner, 1 the best.
    pub level: f32,
    /// What its actor does: the action, for how many frames, whether a blow of it landed.
    pub action: Option<(usize, u32, bool)>,
    /// Steps since the other last hurt it. Its body is not its own: held, sent off, down.
    pub since: u32,
    pub reels: bool,
    /// Held, and it can still get out.
    pub breaks: bool,
    /// Its energy, of the most; its life, of the whole.
    pub energy: f32,
    pub life: f32,
    pub powered: bool,
    /// It has the stock its powered-up mode costs, and a last technique to do in it.
    pub rises: bool,
    /// The techniques it could do now, with their kind.
    pub ready: Vec<(u32, &'a str)>,
    pub locked: bool,
    /// Somebody to fight is there.
    pub anyone: bool,
    /// Of the one it is locked on to: how far, whether it strikes now, is in a technique, guards, recharges, is down or sent
    /// off, has lost.
    pub far: f32,
    pub strikes: bool,
    pub commits: bool,
    pub guards: bool,
    pub recharges: bool,
    pub fallen: bool,
    pub over: bool,
    /// Steps until the next shot reaches it.
    pub coming: f32,
}

#[derive(Default)]
pub struct Wish {
    pub held: u32,
    pub stick: [f32; 2],
    pub ask: Option<u32>,
}

/// What it has in mind, and for how many steps still.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Plan {
    Wait,
    /// Goes to it, strikes, strikes on as long as it lands.
    Close,
    Strike,
    /// A charged blow: the button held.
    Smash,
    Shoot,
    Charge,
    /// Recharges past whole, to its powered-up mode.
    Power,
    Guard,
    Step,
}

#[derive(Clone, Copy)]
pub struct Mind {
    luck: u32,
    plan: Plan,
    left: u32,
    /// Steps since it last looked, since a danger began.
    looked: u32,
    danger: u32,
    /// What it decided about that danger; which side it steps to.
    answers: bool,
    side: f32,
    beat: u32,
}

/// Steps between two looks, for the worst and the best. Not fewer for the best: at 8 it went at the other's guard again and
/// again, and lost more than half its fights to the one just under it (13/12: 45 of 100, 72 since, sixteen movesets).
const LOOKS: [f32; 2] = [42.0, 19.0];
/// Steps before it answers a danger.
const REACTS: [f32; 2] = [40.0, 5.0];
/// How near it fights by hand (metres).
const NEAR: f32 = 2.6;
/// From how far it thinks of nothing but coming back, nearly always.
const AWAY: f32 = 60.0;

fn mix(of: [f32; 2], level: f32) -> f32 {
    of[0] + (of[1] - of[0]) * level
}

impl Mind {
    pub fn new(seed: u32) -> Mind {
        Mind { luck: seed.wrapping_mul(0x9E37_79B9) | 1, plan: Plan::Wait, left: 0, looked: 0, danger: 0, answers: false, side: 1.0, beat: 0 }
    }

    /// What the next steps depend on.
    pub fn told(&self) -> [u32; 4] {
        [self.luck, self.plan as u32 | self.left << 8, self.looked | self.danger << 16, self.beat]
    }

    /// True `of` times out of one (xorshift).
    fn chance(&mut self, of: f32) -> bool {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 17;
        self.luck ^= self.luck << 5;
        (self.luck >> 8) as f32 / 16_777_216.0 < of
    }

    /// How it is at an exchange of blows that begins at step `now`: of two as good as each other, not always the same wins,
    /// nor the same one at the first exchange of every fight.
    pub fn vigour(&mut self, now: u64) -> f32 {
        self.luck = (self.luck ^ (now as u32).wrapping_mul(0x9E37_79B9)) | 1;
        self.chance(0.0);
        0.8 + 0.4 * ((self.luck >> 8) as f32 / 16_777_216.0)
    }

    fn take(&mut self, plan: Plan, left: u32) {
        (self.plan, self.left, self.beat) = (plan, left, 0);
    }

    pub fn wish(&mut self, s: &Sight) -> Wish {
        let mut w = Wish::default();
        self.beat = self.beat.wrapping_add(1);
        if s.pilot == VS_PILOT_STILL {
            return w;
        }
        // The one to fight first.
        if !s.locked {
            w.held = if s.anyone && self.beat % 20 == 1 { VS_BUTTON_LOCK } else { 0 };
            return w;
        }
        if s.over {
            return w;
        }
        if s.pilot == VS_PILOT_GUARD {
            w.held = VS_BUTTON_GUARD;
            return w;
        }
        let fights = s.pilot == VS_PILOT_FIGHT;
        if s.breaks && fights && self.chance(mix([0.005, 0.08], s.level)) {
            w.held = VS_BUTTON_STRIKE;
            return w;
        }
        if s.reels {
            // Sent off or down: it catches itself, the better the sooner.
            self.take(Plan::Wait, 0);
            self.danger = 0;
            if fights && self.chance(mix([0.004, 0.06], s.level)) {
                w.held = VS_BUTTON_DODGE;
            }
            return w;
        }
        let doing = s.action.map(|(a, age, landed)| (&s.set.actions[a], age, landed));
        if doing.is_some_and(|(a, ..)| a.commits) {
            self.left = self.left.min(6);
            return w;
        }
        // --- What comes at it: seen after its time to react, answered once.
        // (Its own row landing, it goes on with it: the other cannot answer.)
        let danger = s.strikes && s.far < 3.6 && !doing.is_some_and(|(_, _, landed)| landed) || s.coming < 36.0;
        self.danger = if danger { self.danger + 1 } else { 0 };
        if fights && danger && self.danger == mix(REACTS, s.level) as u32 {
            self.answers = self.chance(mix([0.15, 0.85], s.level));
            if self.answers {
                let steps = s.energy > 0.25 && self.chance(0.3 + 0.3 * s.level);
                self.side = if self.chance(0.5) { 1.0 } else { -1.0 };
                self.take(if steps { Plan::Step } else { Plan::Guard }, if steps { 10 } else { 34 });
            }
        }
        // Struck, it does not go on as if it were not: two who strike back at once would trade blows for ever.
        if s.since == 1 && fights {
            self.side = if self.chance(0.5) { 1.0 } else { -1.0 };
            if self.chance(mix([0.15, 0.75], s.level)) {
                self.take(Plan::Guard, 40);
            } else if self.chance(0.35) {
                self.take(Plan::Step, 34);
            } else {
                let more = if self.chance(0.5) { 12 } else { 0 };
                self.take(Plan::Wait, 24 + more);
            }
        }
        // Its guard's time is over, the other's row is not: it does not let go just before the last blow.
        if self.left == 0 && self.plan == Plan::Guard && danger && fights && self.chance(mix([0.3, 0.9], s.level)) {
            self.left = 12;
        }
        if self.left == 0 || self.plan == Plan::Wait && s.since > 40 && self.looked >= mix(LOOKS, s.level) as u32 {
            self.choose(s, fights, &mut w);
            self.looked = 0;
        }
        self.looked += 1;
        self.left = self.left.saturating_sub(1);
        // A press is an edge: a button down for a few steps, then up.
        let tap = |every: u32, down: u32| self.beat % every < down;
        match self.plan {
            Plan::Wait => {}
            Plan::Guard => w.held = VS_BUTTON_GUARD,
            Plan::Step => {
                w.stick = [self.side, 0.0];
                w.held = if self.beat == 2 || self.beat == 26 { VS_BUTTON_DODGE } else { 0 };
            }
            Plan::Charge => {
                w.held = VS_BUTTON_CHARGE;
                // Whole, or the other is on it: no more.
                if s.energy >= 0.999 && !(s.level > 0.5 && !s.powered && s.far > 12.0) || danger && self.danger as f32 > mix(REACTS, s.level) {
                    self.left = 0;
                }
            }
            Plan::Power => {
                w.held = VS_BUTTON_CHARGE;
                if s.powered || danger && self.danger as f32 > mix(REACTS, s.level) {
                    self.left = 0;
                }
            }
            Plan::Close => {
                // A dash at the one it looks at; it strikes from its run.
                // (From very far it runs on, the button held: a dash at a time, they would take a minute to meet.)
                w.held = if self.beat == 2 || self.beat > 2 && s.far > AWAY { VS_BUTTON_DODGE } else { 0 };
                if s.far <= NEAR {
                    self.take(Plan::Strike, if fights { mix([26.0, 130.0], s.level) as u32 } else { 90 });
                }
            }
            Plan::Strike => {
                let landed = doing.is_some_and(|(_, _, l)| l);
                // A row that meets nobody, or a guard: something else.
                if s.far > NEAR + 2.5 || s.fallen && !landed {
                    self.left = 0;
                } else if tap(9, 2) {
                    // Its end: a finisher when it has struck enough, and always as its time is over: a row begun again and
                    // again on one who has nothing left to get out of it with would last to the end of the fight.
                    let ends = landed && fights && (self.left < 20 || self.beat > mix([30.0, 95.0], s.level) as u32 && self.chance(mix([0.1, 0.5], s.level)));
                    w.held = if ends { VS_BUTTON_KI } else { VS_BUTTON_STRIKE };
                    // Which end: the stick says, as for the player.
                    if ends {
                        let one = |m: &mut Mind| if m.chance(0.5) { 1.0 } else { -1.0 };
                        w.stick = if self.chance(0.45) { [0.0; 2] } else if self.chance(0.5) { [one(self), 0.0] } else { [0.0, one(self)] };
                    }
                }
            }
            Plan::Smash => w.held = if s.far < 8.0 && self.left > 4 { VS_BUTTON_STRIKE } else { 0 },
            Plan::Shoot => w.held = if tap(12, 3) { VS_BUTTON_KI } else { 0 },
        }
        w
    }

    /// What it does next.
    fn choose(&mut self, s: &Sight, fights: bool, w: &mut Wish) {
        let calm = s.far > 9.0 && s.coming > 60.0;
        let slow = mix([40.0, 4.0], s.level) as u32;
        if s.fallen && !fights {
            return self.take(Plan::Wait, 20);
        }
        if fights {
            if s.far > AWAY && s.coming > 60.0 && self.chance(0.75) {
                return self.take(Plan::Close, 90);
            }
            // Out of ki, or the other is out of the way: it recharges, if it is let.
            // (Nothing is recharged in the powered-up mode: it would stand there until its end.)
            let low = mix([0.12, 0.35], s.level);
            if !s.powered && ((s.energy < low || s.fallen && s.energy < 0.8) && calm || s.energy < 0.05) {
                return self.take(Plan::Charge, 60 + (s.level * 120.0) as u32);
            }
            // Sent far off, or far away, the other leaves it the time to gather all it has: what its last technique asks for.
            if s.rises && !s.powered && (s.fallen && s.far > 4.0 || calm) && self.chance(mix([0.04, 0.5], s.level)) {
                return self.take(Plan::Power, 330);
            }
            // The costly ones when the other cannot answer: it recharges, is in something, or is far; the last of all in its
            // powered-up mode, when there is enough left to finish.
            let open = s.recharges || s.commits || s.far > 6.0 && !s.guards;
            if open && !s.fallen && !s.ready.is_empty() {
                let of = |kind: &str| s.ready.iter().filter(|r| r.1 == kind).map(|r| r.0).collect::<Vec<_>>();
                let (last, special, support) = (of("ultimate"), of("special"), of("support"));
                let pick = if !last.is_empty() && self.chance(mix([0.2, 0.9], s.level)) {
                    last
                } else if !special.is_empty() && self.chance(mix([0.06, 0.3], s.level)) {
                    special
                } else if !support.is_empty() && self.chance(mix([0.02, 0.12], s.level)) {
                    support
                } else {
                    Vec::new()
                };
                if !pick.is_empty() {
                    let n = if self.chance(0.5) { 0 } else { pick.len() - 1 };
                    w.ask = Some(pick[n]);
                    return self.take(Plan::Wait, 30);
                }
            }
        }
        if s.fallen {
            // It waits for the other to be up, or goes after it when it is good.
            let after = s.level > 0.6 && s.far > 5.0 && self.chance(0.4);
            return self.take(if after { Plan::Close } else { Plan::Wait }, if after { 50 } else { 24 });
        }
        if s.far <= NEAR {
            if s.guards && fights && self.chance(mix([0.1, 0.6], s.level)) {
                return self.take(Plan::Smash, 50);
            }
            // A beginner hesitates in front of the other, and strikes a few blows at a time.
            if fights && !self.chance(mix([0.35, 1.0], s.level)) {
                return self.take(Plan::Wait, 10 + slow);
            }
            return self.take(Plan::Strike, if fights { mix([26.0, 130.0], s.level) as u32 } else { 90 });
        }
        // (One who throws nothing from his hands, a Stand's user, has nothing to do from there but to come; nor one whose only
        // shots, paid by nothing of their own, are a technique's: thrown knives.)
        if fights && s.far > 8.0 && s.set.shots.iter().any(|x| x.cost > 0.0) && self.chance(0.4) {
            return self.take(Plan::Shoot, 40);
        }
        if self.chance(mix([0.35, 0.9], s.level)) || !fights {
            return self.take(Plan::Close, 70);
        }
        self.take(Plan::Wait, slow.max(6));
    }
}
