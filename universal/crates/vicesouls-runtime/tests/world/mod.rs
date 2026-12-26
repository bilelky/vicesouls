//! Two actors on a plain, through the C ABI, as a host plays them.
#![allow(dead_code)]
use ViceSoulsRuntime::abi::*;
use ViceSoulsRuntime::{sim::STEP_NS, vs_api_version, vs_create, vs_destroy, vs_load, vs_name, vs_step};
use core::ffi::c_void;

pub const LIFE: f32 = 1_000.0;

/// What a pass told of an actor: where it is, what its last clip is.
pub struct Body {
    pub now: VsActorIn,
    pub out: VsActorOut,
    pub clip: String,
    pub away: bool,
}

pub struct World {
    pub at: *mut c_void,
    pub bodies: Vec<Body>,
    /// Nobody goes past this far along y.
    pub wall: f32,
    /// Bodies that are nobody's here.
    pub others: Vec<VsTarget>,
    pub told: Vec<VsCommand>,
    pub hash: u64,
    pub helpers: Vec<VsHelper>,
    /// Every clip played, with its actor.
    pub played: Vec<(u32, String)>,
    /// Whose blows leave from a Stand: it is before him, as near the other as its fists ask, two metres from him at most.
    pub stands: [bool; 2],
    /// How long each pass lasts, in turn (ns).
    pub rate: Vec<u64>,
    pub passes: usize,
}

impl World {
    /// Actors 1 and 2 (bodies 101 and 102) three metres apart, facing each other, each with its moveset.
    pub fn new(sets: [&str; 2]) -> World {
        let with = VsCreate { size: size_of::<VsCreate>() as u32, api_version: vs_api_version(), input_size: size_of::<VsInput>() as u32, output_size: size_of::<VsOutput>() as u32, log: None, log_user: core::ptr::null_mut() };
        let mut at = core::ptr::null_mut();
        assert_eq!(unsafe { vs_create(&with, &mut at) }, VS_OK);
        let bodies = (0..2)
            .map(|i| {
                assert_eq!(unsafe { vs_load(at, i + 1, sets[i as usize].as_ptr(), sets[i as usize].len()) }, VS_OK);
                let way = if i == 0 { 1.0 } else { -1.0 };
                let now = VsActorIn { id: i + 1, set: i + 1, body: 101 + u64::from(i), life: LIFE, shows: 4, flags: VS_ACTOR_GROUNDED, at: [0.0, -1.5 * way, 0.0], facing: [0.0, way, 0.0], aim: [0.0, way, 0.0], ..Default::default() };
                Body { now, out: Default::default(), clip: String::new(), away: false }
            })
            .collect();
        World { at, bodies, wall: 1.0e9, others: Vec::new(), told: Vec::new(), helpers: Vec::new(), hash: 0, played: Vec::new(), stands: [false; 2], rate: vec![STEP_NS], passes: 0 }
    }

    /// [`World::new`], the Stands of those who have one before them.
    pub fn played(sets: [&str; 2]) -> World {
        let mut w = World::new(sets);
        w.stands = sets.map(|s| s.contains("other = true"));
        w
    }

    pub fn name(&self, set: u32, index: u32) -> String {
        self.named(set, 0, index)
    }

    pub fn named(&self, set: u32, kind: u32, index: u32) -> String {
        let (mut p, mut n) = (core::ptr::null(), 0);
        assert_eq!(unsafe { vs_name(self.at, set, kind, index, &mut p, &mut n) }, VS_OK);
        String::from_utf8(unsafe { std::slice::from_raw_parts(p, n) }.to_vec()).unwrap()
    }

    /// One pass of the host, a step of the clock long unless [`World::rate`] says another.
    pub fn pass(&mut self) {
        let dt = self.rate[self.passes % self.rate.len()];
        self.passes += 1;
        let mut actors: Vec<VsActorIn> = self.bodies.iter().map(|b| VsActorIn { hands: [b.now.at; 2], ..b.now }).collect();
        for i in (0..2).filter(|i| self.stands[*i]) {
            let (me, him) = (actors[i].at, actors[1 - i].at);
            let far = (him[0] - me[0]).hypot(him[1] - me[1]);
            let ahead = (far - 1.2).clamp(0.4, 2.0);
            (actors[i].other, actors[i].other_radius) = ([0, 1, 2].map(|k| me[k] + actors[i].facing[k] * ahead), 0.4);
        }
        let targets: Vec<VsTarget> = self.bodies.iter().map(|b| VsTarget { id: b.now.body, flags: VS_TARGET_BODY, radius: 0.35, at: b.now.at, facing: b.now.facing, ..Default::default() }).filter(|t| t.id != 0).chain(self.others.iter().copied()).collect();
        let input = VsInput { size: size_of::<VsInput>() as u32, actor_count: 2, actors: actors.as_ptr(), contact_count: 0, contacts: core::ptr::null(), target_count: targets.len() as u32, targets: targets.as_ptr() };
        let mut out = core::ptr::null();
        assert_eq!(unsafe { vs_step(self.at, dt, &input, &mut out) }, VS_OK);
        let o = unsafe { &*out };
        self.hash = o.state_hash;
        self.helpers = if o.helper_count == 0 { vec![] } else { unsafe { std::slice::from_raw_parts(o.helpers, o.helper_count as usize) }.to_vec() };
        let told = if o.command_count == 0 { vec![] } else { unsafe { std::slice::from_raw_parts(o.commands, o.command_count as usize) }.to_vec() };
        for (b, a) in self.bodies.iter_mut().zip(unsafe { std::slice::from_raw_parts(o.actors, 2) }) {
            assert_eq!(b.now.id, a.id);
            (b.out, b.now.pressed, b.now.ask) = (*a, 0, 0);
            b.now.flags &= !VS_ACTOR_WHOLE;
            b.now.wound = 0.0;
            for i in 0..3 {
                b.now.at[i] += a.velocity[i] * if dt == STEP_NS { 1.0 / 60.0 } else { dt as f32 / 1.0e9 };
                assert!(b.now.at[i].is_finite());
            }
            b.now.at[1] = b.now.at[1].min(self.wall);
            if a.aloft == 0 && b.now.at[2] < 0.3 || b.now.at[2] < 0.0 {
                b.now.at[2] = 0.0;
            }
            b.now.flags = b.now.flags & !VS_ACTOR_GROUNDED | if b.now.at[2] < 0.05 { VS_ACTOR_GROUNDED } else { 0 };
            if a.facing != [0.0; 3] {
                b.now.facing = a.facing;
            }
            b.away = a.away != 0;
        }
        for c in &told {
            let i = (c.actor - 1) as usize;
            match c.kind {
                VS_COMMAND_PLAY => {
                    let clip = self.name(c.set, c.value);
                    self.bodies[i].clip.clone_from(&clip);
                    self.played.push((c.actor, clip));
                }
                VS_COMMAND_BLINK => self.bodies[i].now.at = c.at,
                VS_COMMAND_PUT => self.bodies.iter_mut().filter(|b| b.now.body == c.target).for_each(|b| (b.now.at, b.now.facing) = (c.at, c.way)),
                _ => {}
            }
        }
        // Each looks at the other.
        let (a, b) = (self.bodies[0].now.at, self.bodies[1].now.at);
        for (i, (from, to)) in [(a, b), (b, a)].into_iter().enumerate() {
            let d = [0, 1, 2].map(|k| to[k] - from[k]);
            let l = d.iter().map(|c| c * c).sum::<f32>().sqrt();
            if l > 1e-3 {
                self.bodies[i].now.aim = d.map(|c| c / l);
            }
        }
        self.told = told;
    }

    pub fn press(&mut self, who: usize, button: u32) {
        self.bodies[who].now.pressed |= button;
    }

    pub fn hits(&self) -> Vec<VsCommand> {
        self.told.iter().filter(|c| c.kind == VS_COMMAND_HIT).copied().collect()
    }
}
impl Drop for World {
    fn drop(&mut self) {
        assert_eq!(unsafe { vs_destroy(self.at) }, VS_OK);
    }
}
