//! ViceSoulsRuntime.dll: the combat simulation, apart from the game. It never reads the game's memory nor calls its
//! natives: the host (the plugin) tells it the actors, what they ask and what their projectiles met; it answers with
//! states and commands. See `abi` for the rules, `sim` for the simulation.
#![allow(non_snake_case)]

pub mod abi;
pub mod moveset;
pub mod pilot;
pub mod sim;

use abi::*;
use core::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

struct Instance {
    sim: sim::Sim,
    out: VsOutput,
    dead: bool,
    log: VsLog,
    log_user: *mut c_void,
    steps: u64,
    total_us: f64,
    most_us: f32,
}

impl Instance {
    fn say(&self, level: i32, text: &str) {
        if let Some(log) = self.log {
            // SAFETY: the host's function and its own pointer, given at `vs_create` for the instance's life.
            unsafe { log(self.log_user, level, text.as_ptr(), text.len()) };
        }
    }
}

/// The most actors or contacts a step takes (a count past it is a host gone wrong).
const MOST: u32 = 256;

#[unsafe(no_mangle)]
pub extern "C" fn vs_api_version() -> u32 {
    VS_API_VERSION
}

/// # Safety
/// `create` a `VsCreate` (or null: refused), `out` where the instance goes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vs_create(create: *const VsCreate, out: *mut *mut c_void) -> i32 {
    if create.is_null() || out.is_null() {
        return VS_BAD_ARGUMENT;
    }
    // SAFETY: the host's structure; its size is read before anything else of it.
    let c = unsafe {
        *out = core::ptr::null_mut();
        if (*create).size as usize != size_of::<VsCreate>() {
            return VS_BAD_SIZE;
        }
        *create
    };
    if c.api_version != VS_API_VERSION {
        return VS_BAD_VERSION;
    }
    if c.input_size as usize != size_of::<VsInput>() || c.output_size as usize != size_of::<VsOutput>() {
        return VS_BAD_SIZE;
    }
    let made = catch_unwind(|| {
        // SAFETY: an output of nulls and zeroes is a sound empty one.
        let out = unsafe { core::mem::zeroed::<VsOutput>() };
        Box::new(Instance { sim: sim::Sim::default(), out, dead: false, log: c.log, log_user: c.log_user, steps: 0, total_us: 0.0, most_us: 0.0 })
    });
    let Ok(i) = made else { return VS_PANIC };
    i.say(0, &format!("ViceSoulsRuntime {} (api {VS_API_VERSION}) created", env!("CARGO_PKG_VERSION")));
    // SAFETY: checked non-null.
    unsafe { *out = Box::into_raw(i).cast() };
    VS_OK
}

/// # Safety
/// `instance` from `vs_create` and not destroyed; `text` of `len` bytes readable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vs_load(instance: *mut c_void, set: u32, text: *const u8, len: usize) -> i32 {
    if instance.is_null() || text.is_null() || len > 1 << 20 {
        return VS_BAD_ARGUMENT;
    }
    // SAFETY: as the contract says.
    let (i, text) = unsafe { (&mut *instance.cast::<Instance>(), core::slice::from_raw_parts(text, len)) };
    if i.dead {
        return VS_DEAD;
    }
    let read = catch_unwind(AssertUnwindSafe(|| core::str::from_utf8(text).map_err(|e| e.to_string()).and_then(moveset::Moveset::read)));
    match read {
        Ok(Ok(m)) => {
            i.say(0, &format!("moveset {set}: {} actions, {} shots, {} blows, {} clips", m.actions.len(), m.shots.len(), m.blows.len(), m.clips.len()));
            i.sim.put(set, m);
            VS_OK
        }
        Ok(Err(why)) => {
            i.say(1, &format!("moveset {set} refused: {why}"));
            VS_BAD_DATA
        }
        Err(_) => {
            i.dead = true;
            VS_PANIC
        }
    }
}

/// # Safety
/// `instance` from `vs_create` and not destroyed; `text` and `len` where the name goes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vs_name(instance: *mut c_void, set: u32, kind: u32, index: u32, text: *mut *const u8, len: *mut usize) -> i32 {
    if instance.is_null() || text.is_null() || len.is_null() {
        return VS_BAD_ARGUMENT;
    }
    // SAFETY: as the contract says.
    unsafe {
        let i = &*instance.cast::<Instance>();
        let Some(m) = i.sim.sets.get(&set) else { return VS_BAD_ARGUMENT };
        let host = || m.techniques.iter().find(|t| t.slot == index).and_then(|t| if let moveset::Does::Host(h) | moveset::Does::Either(_, h) = &t.does { Some(h) } else { None });
        let found = match kind {
            0 => m.clips.get(index as usize),
            1 => m.shot_names.get(index as usize),
            2 => m.action_names.get(index as usize),
            3 => host(),
            4 => m.cues.get(index as usize),
            5 => m.words.get(index as usize),
            6 => m.forms.get(index as usize),
            7 => m.helper_names.get(index as usize),
            8 => m.mark_names.get(index as usize),
            _ => None,
        };
        let Some(name) = found else { return VS_BAD_ARGUMENT };
        *text = name.as_ptr();
        *len = name.len();
    }
    VS_OK
}

/// # Safety
/// `instance` from `vs_create` and not destroyed, one call at a time; `input` and its arrays readable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vs_step(instance: *mut c_void, dt_ns: u64, input: *const VsInput, out: *mut *const VsOutput) -> i32 {
    if instance.is_null() || input.is_null() || out.is_null() {
        return VS_BAD_ARGUMENT;
    }
    // SAFETY: as the contract says; the size is read before the rest.
    let (i, input) = unsafe {
        *out = core::ptr::null();
        let i = &mut *instance.cast::<Instance>();
        if i.dead {
            return VS_DEAD;
        }
        if (*input).size as usize != size_of::<VsInput>() {
            return VS_BAD_SIZE;
        }
        (i, *input)
    };
    if input.actor_count > MOST || input.contact_count > MOST || input.target_count > MOST || input.target_count > 0 && input.targets.is_null() || input.actor_count > 0 && input.actors.is_null() || input.contact_count > 0 && input.contacts.is_null() {
        return VS_BAD_ARGUMENT;
    }
    let began = Instant::now();
    let done = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: counts checked, arrays the host's for the call.
        let (actors, contacts, targets) = unsafe {
            (
                if input.actor_count == 0 { &[][..] } else { core::slice::from_raw_parts(input.actors, input.actor_count as usize) },
                if input.contact_count == 0 { &[][..] } else { core::slice::from_raw_parts(input.contacts, input.contact_count as usize) },
                if input.target_count == 0 { &[][..] } else { core::slice::from_raw_parts(input.targets, input.target_count as usize) },
            )
        };
        #[cfg(feature = "faults")]
        faults::maybe(actors);
        i.sim.step(dt_ns, actors, contacts, targets);
        i.out = VsOutput {
            size: size_of::<VsOutput>() as u32,
            tick: i.sim.tick(),
            state_hash: i.sim.hash(),
            actor_count: i.sim.actors_out.len() as u32,
            actors: i.sim.actors_out.as_ptr(),
            command_count: i.sim.commands.len() as u32,
            commands: i.sim.commands.as_ptr(),
            projectile_count: i.sim.projectiles_out.len() as u32,
            projectiles: i.sim.projectiles_out.as_ptr(),
            helper_count: i.sim.helpers_out.len() as u32,
            helpers: i.sim.helpers_out.as_ptr(),
        };
    }));
    if done.is_err() {
        i.dead = true;
        i.say(2, "a panic in vs_step: this instance is dead");
        return VS_PANIC;
    }
    let us = began.elapsed().as_secs_f32() * 1e6;
    i.steps += 1;
    i.total_us += f64::from(us);
    i.most_us = i.most_us.max(us);
    // SAFETY: checked non-null.
    unsafe { *out = &i.out };
    VS_OK
}

/// # Safety
/// `instance` from `vs_create` and not destroyed, not during another call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vs_spend(instance: *mut c_void, actor: u32, energy: f32, stocks: f32, how: u32) -> i32 {
    if instance.is_null() || !(energy.is_finite() && stocks.is_finite() && energy >= 0.0 && stocks >= 0.0) {
        return VS_BAD_ARGUMENT;
    }
    // SAFETY: as the contract says.
    let i = unsafe { &mut *instance.cast::<Instance>() };
    if i.dead {
        return VS_DEAD;
    }
    match catch_unwind(AssertUnwindSafe(|| i.sim.spend(actor, energy, stocks, how))) {
        Ok(Some(true)) => VS_OK,
        Ok(Some(false)) => VS_NOT_ENOUGH,
        Ok(None) => VS_BAD_ARGUMENT,
        Err(_) => {
            i.dead = true;
            VS_PANIC
        }
    }
}

/// # Safety
/// `instance` from `vs_create` and not destroyed, not during another call; `out` room for `most` of them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vs_techniques(instance: *mut c_void, actor: u32, out: *mut VsTechnique, most: u32) -> i32 {
    if instance.is_null() || out.is_null() && most > 0 {
        return VS_BAD_ARGUMENT;
    }
    // SAFETY: as the contract says.
    let i = unsafe { &mut *instance.cast::<Instance>() };
    if i.dead {
        return VS_DEAD;
    }
    let mut n = 0;
    let found = catch_unwind(AssertUnwindSafe(|| {
        i.sim.techniques(actor, |t| {
            if n < most {
                // SAFETY: less than the room the host gave.
                unsafe { out.add(n as usize).write(t) };
                n += 1;
            }
        })
    }));
    match found {
        Ok(Some(n)) => n as i32,
        Ok(None) => VS_BAD_ARGUMENT,
        Err(_) => {
            i.dead = true;
            VS_PANIC
        }
    }
}

/// # Safety
/// As `vs_step`; `perf` a `VsPerf` whose size is set.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vs_perf(instance: *mut c_void, perf: *mut VsPerf) -> i32 {
    if instance.is_null() || perf.is_null() {
        return VS_BAD_ARGUMENT;
    }
    // SAFETY: as the contract says.
    unsafe {
        if (*perf).size as usize != size_of::<VsPerf>() {
            return VS_BAD_SIZE;
        }
        let i = &*instance.cast::<Instance>();
        *perf = VsPerf { size: size_of::<VsPerf>() as u32, steps: i.steps, mean_us: (i.total_us / i.steps.max(1) as f64) as f32, most_us: i.most_us };
    }
    VS_OK
}

/// # Safety
/// `instance` from `vs_create`, not used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vs_destroy(instance: *mut c_void) -> i32 {
    if instance.is_null() {
        return VS_BAD_ARGUMENT;
    }
    // SAFETY: made by `Box::into_raw` in `vs_create`.
    let i = unsafe { Box::from_raw(instance.cast::<Instance>()) };
    i.say(0, "destroyed");
    match catch_unwind(AssertUnwindSafe(|| drop(i))) {
        Ok(()) => VS_OK,
        Err(_) => VS_PANIC,
    }
}

/// Faults on purpose, for the host's tests only (feature `faults`, never in what is installed): an actor of id
/// 0xDEAD_0001 panics, 0xDEAD_0002 writes to no memory.
#[cfg(feature = "faults")]
mod faults {
    pub fn maybe(actors: &[crate::abi::VsActorIn]) {
        for a in actors {
            match a.id {
                0xDEAD_0001 => panic!("asked to"),
                // SAFETY: none: the fault is the point.
                0xDEAD_0002 => unsafe { core::ptr::write_volatile(8 as *mut u32, 1) },
                _ => {}
            }
        }
    }
}
