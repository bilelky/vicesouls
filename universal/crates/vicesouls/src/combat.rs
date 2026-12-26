//! ViceSoulsRuntime.dll as the plugin reaches it: loaded by name from the plugin's own folder, its version and its
//! structures' sizes checked, one instance, every call guarded. It may be absent, old or broken: the plugin then does
//! everything itself (`larp_modmenu::remote`). After a fault it is never called again in the session, not even to
//! destroy its instance: memory a fault went through is not trusted.
//!
//! The guard: a panic stays in the DLL (it answers `VS_PANIC`). A memory fault in it is caught by a vectored handler
//! that acts only on the thread and during the call of [`guarded`], and puts the thread back where the call was made.

#[path = "../../vicesouls-runtime/src/abi.rs"]
#[allow(dead_code)]
pub mod abi;

use abi::*;
use core::ffi::c_void;
use larp_modmenu::remote::{Answer, Ball, Body, Cost, Pilot, React, Runtime, Said, Taken, Tank, Target, Technique, Thrown, Traded};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Instant;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, EXCEPTION_POINTERS};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::core::{HSTRING, PCSTR, s};

const DLL: &str = "ViceSoulsRuntime.dll";
/// The player's number in the runtime.
const ACTOR: u32 = 1;
/// What [`guarded`] answers when the call faulted.
const FAULTED: i32 = -100;

// `vs_guarded(f, a, saved)`: f(a), the stack pointer kept in `saved` meanwhile. The handler resumes at `vs_guarded_fault`
// with that stack pointer: the registers a call must keep are there, whatever the fault left in them.
core::arch::global_asm!(
    ".globl vs_guarded",
    ".globl vs_guarded_fault",
    "vs_guarded:",
    ".seh_proc vs_guarded",
    "push rbx", ".seh_pushreg rbx",
    "push rbp", ".seh_pushreg rbp",
    "push rsi", ".seh_pushreg rsi",
    "push rdi", ".seh_pushreg rdi",
    "push r12", ".seh_pushreg r12",
    "push r13", ".seh_pushreg r13",
    "push r14", ".seh_pushreg r14",
    "push r15", ".seh_pushreg r15",
    "sub rsp, 200", ".seh_stackalloc 200",
    "movaps [rsp+32], xmm6", ".seh_savexmm xmm6, 32",
    "movaps [rsp+48], xmm7", ".seh_savexmm xmm7, 48",
    "movaps [rsp+64], xmm8", ".seh_savexmm xmm8, 64",
    "movaps [rsp+80], xmm9", ".seh_savexmm xmm9, 80",
    "movaps [rsp+96], xmm10", ".seh_savexmm xmm10, 96",
    "movaps [rsp+112], xmm11", ".seh_savexmm xmm11, 112",
    "movaps [rsp+128], xmm12", ".seh_savexmm xmm12, 128",
    "movaps [rsp+144], xmm13", ".seh_savexmm xmm13, 144",
    "movaps [rsp+160], xmm14", ".seh_savexmm xmm14, 160",
    "movaps [rsp+176], xmm15", ".seh_savexmm xmm15, 176",
    ".seh_endprologue",
    "mov [r8], rsp",
    "mov rax, rcx",
    "mov rcx, rdx",
    "call rax",
    "2:",
    "movaps xmm6, [rsp+32]",
    "movaps xmm7, [rsp+48]",
    "movaps xmm8, [rsp+64]",
    "movaps xmm9, [rsp+80]",
    "movaps xmm10, [rsp+96]",
    "movaps xmm11, [rsp+112]",
    "movaps xmm12, [rsp+128]",
    "movaps xmm13, [rsp+144]",
    "movaps xmm14, [rsp+160]",
    "movaps xmm15, [rsp+176]",
    "add rsp, 200",
    "pop r15", "pop r14", "pop r13", "pop r12", "pop rdi", "pop rsi", "pop rbp", "pop rbx",
    "ret",
    "vs_guarded_fault:",
    "mov eax, -100",
    "jmp 2b",
    ".seh_endproc",
);
unsafe extern "C" {
    fn vs_guarded(f: unsafe extern "C" fn(*mut c_void) -> i32, a: *mut c_void, saved: *mut u64) -> i32;
    fn vs_guarded_fault();
}

/// The thread in a guarded call (0: none) and its stack pointer there. One call at a time ([`COMBAT`]'s lock).
static GUARDED_THREAD: AtomicU32 = AtomicU32::new(0);
static GUARDED_STACK: AtomicU64 = AtomicU64::new(0);
/// The last fault: its code and address.
static FAULT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

unsafe extern "system" fn on_fault(p: *mut EXCEPTION_POINTERS) -> i32 {
    const SEARCH: i32 = 0;
    const RESUME: i32 = -1;
    let thread = GUARDED_THREAD.load(Ordering::Acquire);
    // SAFETY: the system's own pointers, valid in a handler; a plain query of the thread's id.
    unsafe {
        if thread == 0 || thread != GetCurrentThreadId() {
            return SEARCH;
        }
        let (record, context) = (&*(*p).ExceptionRecord, &mut *(*p).ContextRecord);
        let code = record.ExceptionCode.0 as u32;
        // Memory, alignment, illegal instruction, a division by zero: what is not a fault (a panic's own exception, a
        // debugger's) goes its way. Not a stack overflow: its guard page would be gone.
        if !matches!(code, 0xC000_0005 | 0xC000_0006 | 0x8000_0002 | 0xC000_001D | 0xC000_0094 | 0xC000_0096) {
            return SEARCH;
        }
        GUARDED_THREAD.store(0, Ordering::Release);
        FAULT[0].store(u64::from(code), Ordering::Relaxed);
        FAULT[1].store(record.ExceptionAddress as u64, Ordering::Relaxed);
        context.Rsp = GUARDED_STACK.load(Ordering::Relaxed);
        context.Rip = vs_guarded_fault as *const () as u64;
        RESUME
    }
}

/// `f` run with `a`, a fault in it answered by [`FAULTED`]. What it left half done stays so: nothing of it is used after.
fn guarded<T>(f: unsafe extern "C" fn(*mut c_void) -> i32, a: &mut T) -> i32 {
    static HANDLER: std::sync::Once = std::sync::Once::new();
    // SAFETY: a handler that lives as long as the process; first, so that the emulator's own (which takes the faults of
    // its guest's memory) never sees one of ours; it lets every other fault go at once.
    HANDLER.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(on_fault));
    });
    // SAFETY: the assembly above calls `f(a)` and comes back here whatever happens in it.
    unsafe {
        GUARDED_THREAD.store(GetCurrentThreadId(), Ordering::Release);
        let r = vs_guarded(f, core::ptr::from_mut(a).cast(), GUARDED_STACK.as_ptr());
        GUARDED_THREAD.store(0, Ordering::Release);
        r
    }
}

/// What a step gives back, copied.
#[derive(Debug, Default)]
struct Step {
    commands: Vec<VsCommand>,
    balls: Vec<VsProjectile>,
    actors: Vec<VsActorOut>,
    helpers: Vec<VsHelper>,
}

/// The kinds of names a moveset has (`vs_name`).
const KINDS: usize = 9;

struct Dll {
    instance: *mut c_void,
    step: VsStepFn,
    load: VsLoadFn,
    name: VsNameFn,
    /// The names of each moveset's clips, shots, actions, what its techniques are for the host, its marks.
    names: HashMap<u32, [Vec<String>; KINDS]>,
    techniques: VsTechniquesFn,
    perf: Option<VsPerfFn>,
    spend: VsSpendFn,
    destroy: VsDestroyFn,
}
// SAFETY: used under [`COMBAT`]'s lock only.
unsafe impl Send for Dll {}

unsafe extern "C" fn to_log(_: *mut c_void, level: i32, text: *const u8, len: usize) {
    if !text.is_null() && len < 4096 {
        // SAFETY: the runtime's text, for the call.
        let t = String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(text, len) });
        crate::log::line(&format!("runtime [{level}]: {t}"));
    }
}

impl Dll {
    fn load(path: &Path) -> Result<Dll, String> {
        // SAFETY: the DLL beside the plugin, by its full path (never searched elsewhere); its exports by the ABI's names.
        unsafe {
            let module = LoadLibraryW(&HSTRING::from(path.as_os_str())).map_err(|e| e.to_string())?;
            let get = |name: PCSTR| export(module, name);
            let version: VsApiVersionFn = core::mem::transmute(get(s!("vs_api_version")).ok_or("no vs_api_version")?);
            if version() != VS_API_VERSION {
                return Err(format!("api {}, wanted {VS_API_VERSION}", version()));
            }
            let create: VsCreateFn = core::mem::transmute(get(s!("vs_create")).ok_or("no vs_create")?);
            let step: VsStepFn = core::mem::transmute(get(s!("vs_step")).ok_or("no vs_step")?);
            let load: VsLoadFn = core::mem::transmute(get(s!("vs_load")).ok_or("no vs_load")?);
            let name: VsNameFn = core::mem::transmute(get(s!("vs_name")).ok_or("no vs_name")?);
            let spend: VsSpendFn = core::mem::transmute(get(s!("vs_spend")).ok_or("no vs_spend")?);
            let techniques: VsTechniquesFn = core::mem::transmute(get(s!("vs_techniques")).ok_or("no vs_techniques")?);
            let destroy: VsDestroyFn = core::mem::transmute(get(s!("vs_destroy")).ok_or("no vs_destroy")?);
            let perf: Option<VsPerfFn> = get(s!("vs_perf")).map(|f| core::mem::transmute(f));
            let with = VsCreate {
                size: size_of::<VsCreate>() as u32,
                api_version: VS_API_VERSION,
                input_size: size_of::<VsInput>() as u32,
                output_size: size_of::<VsOutput>() as u32,
                log: Some(to_log),
                log_user: core::ptr::null_mut(),
            };
            struct Args(VsCreateFn, VsCreate, *mut c_void);
            unsafe extern "C" fn call(a: *mut c_void) -> i32 {
                // SAFETY: [`guarded`] hands the arguments below.
                unsafe {
                    let a = &mut *a.cast::<Args>();
                    (a.0)(&a.1, &mut a.2)
                }
            }
            let mut a = Args(create, with, core::ptr::null_mut());
            match guarded(call, &mut a) {
                VS_OK if !a.2.is_null() => Ok(Dll { instance: a.2, step, load, name, names: HashMap::new(), techniques, perf, spend, destroy }),
                r => Err(format!("vs_create: {r}")),
            }
        }
    }

    /// A moveset read by the runtime, then the names it numbers its clips and shots by.
    fn load_set(&mut self, set: u32, text: &str) -> Result<bool, i32> {
        struct Args<'a> {
            dll: &'a Dll,
            set: u32,
            text: &'a str,
            /// Each name, shorter than its room, and its length; made before the call.
            names: [Vec<([u8; 64], usize)>; KINDS],
        }
        unsafe extern "C" fn call(a: *mut c_void) -> i32 {
            // SAFETY: [`guarded`] hands the arguments below; a wrong pointer of the runtime's faults here, under the guard.
            unsafe {
                let a = &mut *a.cast::<Args>();
                let r = (a.dll.load)(a.dll.instance, a.set, a.text.as_ptr(), a.text.len());
                if r != VS_OK {
                    return r;
                }
                for kind in 0..KINDS {
                    while a.names[kind].len() < a.names[kind].capacity() {
                        let (mut p, mut n) = (core::ptr::null(), 0usize);
                        if (a.dll.name)(a.dll.instance, a.set, kind as u32, a.names[kind].len() as u32, &mut p, &mut n) != VS_OK || p.is_null() || n > 64 {
                            // By slot: the one after a technique that is not the host's may be his.
                            if kind == 3 {
                                a.names[kind].push(([0; 64], 0));
                                continue;
                            }
                            break;
                        }
                        let mut t = [0u8; 64];
                        core::ptr::copy_nonoverlapping(p, t.as_mut_ptr(), n);
                        a.names[kind].push((t, n));
                    }
                }
                VS_OK
            }
        }
        let mut a = Args { dll: self, set, text, names: [1024, 256, 1024, 16, 512, 3, 32, 32, 32].map(Vec::with_capacity) };
        match guarded(call, &mut a) {
            VS_OK => {
                let names = a.names.map(|of| of.iter().map(|(t, n)| String::from_utf8_lossy(&t[..*n]).into_owned()).collect());
                self.names.insert(set, names);
                Ok(true)
            }
            VS_BAD_DATA | VS_BAD_ARGUMENT => Ok(false),
            r => Err(r),
        }
    }

    /// One step; its answer copied out of the runtime's memory while still guarded.
    fn step(&mut self, dt_ns: u64, actors: &[VsActorIn], contacts: &[VsContact], targets: &[VsTarget]) -> Result<Step, i32> {
        struct Args<'a> {
            dll: &'a Dll,
            dt_ns: u64,
            input: VsInput,
            out: Step,
        }
        unsafe extern "C" fn call(a: *mut c_void) -> i32 {
            // SAFETY: [`guarded`] hands the arguments below; the output is readable until the next step, and a wrong pointer
            // in it faults here, under the guard.
            unsafe {
                let a = &mut *a.cast::<Args>();
                let mut out = core::ptr::null();
                let r = (a.dll.step)(a.dll.instance, a.dt_ns, &a.input, &mut out);
                if r != VS_OK {
                    return r;
                }
                if out.is_null() || (*out).size as usize != size_of::<VsOutput>() || (*out).command_count > MOST as u32 || (*out).projectile_count > MOST as u32 || (*out).actor_count > BODIES as u32 || (*out).helper_count > HELPERS as u32 {
                    return VS_BAD_SIZE;
                }
                // Into room made before the call: nothing is allocated under the guard.
                for i in 0..(*out).command_count as usize {
                    a.out.commands.push(*(*out).commands.add(i));
                }
                for i in 0..(*out).projectile_count as usize {
                    a.out.balls.push(*(*out).projectiles.add(i));
                }
                for i in 0..(*out).actor_count as usize {
                    a.out.actors.push(*(*out).actors.add(i));
                }
                for i in 0..(*out).helper_count as usize {
                    a.out.helpers.push(*(*out).helpers.add(i));
                }
                VS_OK
            }
        }
        const HELPERS: usize = 64;
        const MOST: usize = 512;
        const BODIES: usize = 16;
        let mut a = Args {
            dll: self,
            dt_ns,
            input: VsInput {
                size: size_of::<VsInput>() as u32,
                actor_count: actors.len() as u32,
                actors: actors.as_ptr(),
                contact_count: contacts.len() as u32,
                contacts: contacts.as_ptr(),
                target_count: targets.len() as u32,
                targets: targets.as_ptr(),
            },
            out: Step { commands: Vec::with_capacity(MOST), balls: Vec::with_capacity(MOST), actors: Vec::with_capacity(BODIES), helpers: Vec::with_capacity(HELPERS) },
        };
        match guarded(call, &mut a) {
            VS_OK => Ok(a.out),
            r => Err(r),
        }
    }

    fn spend(&self, cost: Cost, ask: bool) -> Result<Option<bool>, i32> {
        struct Args<'a>(&'a Dll, f32, f32, u32);
        unsafe extern "C" fn call(a: *mut c_void) -> i32 {
            // SAFETY: [`guarded`] hands the arguments below.
            unsafe {
                let a = &*a.cast::<Args>();
                (a.0.spend)(a.0.instance, ACTOR, a.1, a.2, a.3)
            }
        }
        let how = if ask { VS_SPEND_ASK } else { 0 } | if cost.powered { VS_SPEND_POWERED } else { 0 };
        match guarded(call, &mut Args(self, cost.energy, cost.stocks, how)) {
            VS_OK => Ok(Some(true)),
            VS_NOT_ENOUGH => Ok(Some(false)),
            VS_BAD_ARGUMENT => Ok(None),
            r => Err(r),
        }
    }

    /// An actor's techniques as they stand after the last step.
    fn techniques(&self, actor: u32) -> Result<Vec<Technique>, i32> {
        const MOST: usize = 16;
        struct Args<'a>(&'a Dll, [VsTechnique; MOST], usize, u32);
        unsafe extern "C" fn call(a: *mut c_void) -> i32 {
            // SAFETY: [`guarded`] hands the arguments below, with room for as many as it says.
            unsafe {
                let a = &mut *a.cast::<Args>();
                let n = (a.0.techniques)(a.0.instance, a.3, a.1.as_mut_ptr(), MOST as u32);
                a.2 = (n.max(0) as usize).min(MOST);
                n.min(VS_OK)
            }
        }
        let none = VsTechnique { slot: 0, why: 0, energy: 0.0, stocks: 0.0, powered: 0, target: 0, running: 0, name: [0; 48], kind: [0; 16] };
        let mut a = Args(self, [none; MOST], 0, actor);
        let written = |t: &[u8]| String::from_utf8_lossy(t.split(|b| *b == 0).next().unwrap_or_default()).into_owned();
        match guarded(call, &mut a) {
            VS_OK => Ok(a.1[..a.2]
                .iter()
                .map(|t| Technique { slot: t.slot, name: written(&t.name), kind: written(&t.kind), energy: t.energy, stocks: t.stocks, powered: t.powered != 0, target: t.target != 0, running: t.running != 0, why: t.why })
                .collect()),
            // Not known to it yet: nothing to show.
            VS_BAD_ARGUMENT => Ok(Vec::new()),
            r => Err(r),
        }
    }

    fn perf(&self) -> Option<VsPerf> {
        let f = self.perf?;
        let mut p = VsPerf { size: size_of::<VsPerf>() as u32, ..Default::default() };
        // SAFETY: a sound instance (a faulted one is dropped) and our structure.
        (unsafe { f(self.instance, &mut p) } == VS_OK).then_some(p)
    }
}

unsafe fn export(module: HMODULE, name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    // SAFETY: a loaded module and a constant name.
    unsafe { GetProcAddress(module, name) }
}

enum State {
    NotTried,
    Off,
    On(Dll),
}

/// The runtime's calls as the host makes them, timed (the guard and the copies with them).
struct Combat {
    state: State,
    calls: u64,
    total_us: f64,
    most_us: f32,
    said: Option<Instant>,
}

static COMBAT: Mutex<Combat> = Mutex::new(Combat { state: State::NotTried, calls: 0, total_us: 0.0, most_us: 0.0, said: None });

struct Door;

fn off(state: &mut State, r: i32) {
    let why = if r == FAULTED { format!("fault {:#x} at {:#x}", FAULT[0].load(Ordering::Relaxed), FAULT[1].load(Ordering::Relaxed)) } else { format!("code {r}") };
    crate::log::line(&format!("runtime: off for this session ({why}); the plugin goes on alone"));
    // Left where it is: not destroyed, not unloaded (see the top).
    *state = State::Off;
}

impl Runtime for Door {
    fn load(&self, set: u32, text: &str) -> bool {
        let mut c = COMBAT.lock().unwrap_or_else(|e| e.into_inner());
        let State::On(dll) = &mut c.state else { return false };
        match dll.load_set(set, text) {
            Ok(taken) => taken,
            Err(r) => {
                off(&mut c.state, r);
                false
            }
        }
    }

    fn spend(&self, cost: Cost, ask: bool) -> Option<bool> {
        let mut c = COMBAT.lock().unwrap_or_else(|e| e.into_inner());
        let State::On(dll) = &c.state else { return None };
        match dll.spend(cost, ask) {
            Ok(x) => x,
            Err(r) => {
                off(&mut c.state, r);
                None
            }
        }
    }

    fn step(&self, dt_ns: u64, bodies: &[Body], targets: &[Target], landed: &[(u32, [f32; 3])]) -> Option<Vec<Answer>> {
        let mut c = COMBAT.lock().unwrap_or_else(|e| e.into_inner());
        let Combat { state, calls, total_us, most_us, said } = &mut *c;
        let State::On(dll) = state else { return None };
        let actors: Vec<VsActorIn> = bodies.iter().map(told).collect();
        let contacts: Vec<VsContact> = landed.iter().take(256).map(|l| VsContact { projectile: l.0, at: l.1 }).collect();
        let targets: Vec<VsTarget> =
            targets.iter().take(256).map(|t| VsTarget { id: t.id, flags: if t.thing { VS_TARGET_THING } else { VS_TARGET_BODY }, radius: t.radius, at: t.at, facing: t.facing, ..Default::default() }).collect();
        let began = Instant::now();
        let done = dll.step(dt_ns, &actors, &contacts, &targets).and_then(|s| actors.iter().map(|a| dll.techniques(a.id)).collect::<Result<Vec<_>, i32>>().map(|t| (s, t)));
        let us = began.elapsed().as_secs_f32() * 1e6;
        *calls += 1;
        *total_us += f64::from(us);
        *most_us = most_us.max(us);
        if said.is_none_or(|t| t.elapsed().as_secs() >= 5) {
            *said = Some(Instant::now());
            let own = dll.perf().unwrap_or_default();
            crate::log::line(&format!("runtime: {calls} calls, mean {:.1} us, most {most_us:.1} us (in the DLL: mean {:.2}, most {:.1})", *total_us / *calls as f64, own.mean_us, own.most_us));
        }
        let (out, techniques) = match done {
            Ok(x) => x,
            Err(r) => {
                off(state, r);
                return None;
            }
        };
        if out.actors.len() != bodies.len() {
            off(state, VS_BAD_SIZE);
            return None;
        }
        let name = |set: u32, kind: usize, i: u32| dll.names.get(&set).and_then(|n| n[kind].get(i as usize)).cloned().unwrap_or_default();
        Some(actors.iter().zip(&out.actors).zip(techniques).map(|((a, o), techniques)| answered(a, o, techniques, &out, &name)).collect())
    }
}

/// A body as the runtime takes it.
fn told(body: &Body) -> VsActorIn {
    let when = |on: bool, flag: u32| if on { flag } else { 0 };
    let wound = body.wound;
    VsActorIn {
        id: body.id.max(ACTOR),
        set: body.set,
        flags: when(body.broken, VS_ACTOR_BROKEN)
            | when(body.grounded, VS_ACTOR_GROUNDED)
            | when(body.tireless, VS_ACTOR_TIRELESS)
            | when(body.struck, VS_ACTOR_STRUCK)
            | when(body.struck && body.hard, VS_ACTOR_HARD)
            | when(body.risen, VS_ACTOR_RISEN)
            | when(body.whole, VS_ACTOR_WHOLE)
            | when(body.endless, VS_ACTOR_ENDLESS)
            | when(body.fearless, VS_ACTOR_FEARLESS)
            | when(body.paused, VS_ACTOR_PAUSED),
        held: body.held,
        pressed: body.pressed,
        at: body.at,
        facing: body.facing,
        aim: body.aim,
        hands: body.hands,
        stick: body.stick,
        ask: body.ask.map_or(0, |s| s + 1),
        body: body.body,
        life: body.life,
        floor: body.floor,
        pilot: match body.pilot {
            Pilot::Player => VS_PILOT_HOST,
            Pilot::Still => VS_PILOT_STILL,
            Pilot::Guard => VS_PILOT_GUARD,
            Pilot::Attack => VS_PILOT_ATTACK,
            Pilot::Fight => VS_PILOT_FIGHT,
        },
        level: body.level,
        wound: wound.map_or(0.0, |w| w.points),
        wound_by: wound.map_or(0, |w| w.by),
        wound_react: wound.map_or(0, |w| match w.react {
            React::Stagger => VS_REACT_STAGGER,
            React::Launch => VS_REACT_LAUNCH,
            React::Lift => VS_REACT_LIFT,
            React::Slam => VS_REACT_SLAM,
            React::Bind => VS_REACT_BIND,
            React::None => VS_REACT_NONE,
        }),
        wound_push: wound.map_or(0.0, |w| w.push),
        wound_way: wound.map_or([0.0; 3], |w| w.way),
        other_radius: body.other.map_or(0.0, |o| o.1),
        other: body.other.map_or([0.0; 3], |o| o.0),
        other_half: 0.0,
        shows: body.shows,
        wall: body.wall,
    }
}

/// What a step says of one of its bodies.
fn answered(body: &VsActorIn, a: &VsActorOut, techniques: Vec<Technique>, out: &Step, name: &dyn Fn(u32, usize, u32) -> String) -> Answer {
    let said = out
        .commands
        .iter()
        .filter(|k| k.actor == body.id)
        .filter_map(|k| {
            let set = if k.set != 0 { k.set } else { body.set };
            Some(match k.kind {
                VS_COMMAND_PLAY => Said::Play { clip: name(set, 0, k.value), fade: k.amount, looped: k.at[0] != 0.0, set },
                VS_COMMAND_FIRE => Said::Fired { ball: k.value, shot: name(set, 1, k.extra), hand: k.amount as u32, at: k.at, way: k.way },
                VS_COMMAND_SPENT if k.amount == 0.0 => Said::Spent { ball: k.value, at: k.at },
                VS_COMMAND_HIT => Said::Hit {
                    ball: (k.value != 0).then_some(k.value),
                    target: k.target,
                    damage: k.amount,
                    push: k.push,
                    react: match k.extra {
                        VS_REACT_LAUNCH => React::Launch,
                        VS_REACT_LIFT => React::Lift,
                        VS_REACT_SLAM => React::Slam,
                        VS_REACT_BIND => React::Bind,
                        VS_REACT_NONE => React::None,
                        _ => React::Stagger,
                    },
                    at: k.at,
                    way: k.way,
                    taken: (k.flags & VS_HIT_ACTOR != 0).then_some(Taken { guarded: k.flags & VS_HIT_GUARDED != 0, evaded: k.flags & VS_HIT_EVADED != 0, out: k.flags & VS_HIT_OUT != 0, kept: k.flags & VS_HIT_KEPT != 0 }),
                    kept: k.flags & VS_HIT_KEPT != 0,
                },
                VS_COMMAND_OVER => Said::Over,
                VS_COMMAND_REFUSED => Said::Refused { button: k.value, slot: (k.target as u32).checked_sub(1), why: k.extra, needs: k.amount },
                VS_COMMAND_TECHNIQUE => Said::Technique { slot: k.value, host: name(set, 3, k.value), target: k.target },
                VS_COMMAND_UNTOUCHED => Said::Untouched,
                VS_COMMAND_CARRY => Said::Carry { target: k.target, at: k.at, cut: k.extra != 0 },
                VS_COMMAND_CUE => Said::Cue { name: name(set, 4, k.value), at: k.at, way: k.way },
                VS_COMMAND_SCENE => Said::Scene { at: k.at, way: k.way },
                VS_COMMAND_LOCK => Said::Lock { target: k.target, lost: k.extra != 0 },
                VS_COMMAND_TRADE => Said::Trade {
                    share: k.amount,
                    end: match k.extra {
                        1 => Some(Traded::Won),
                        2 => Some(Traded::Lost),
                        3 => Some(Traded::Over),
                        _ => None,
                    },
                },
                VS_COMMAND_POWER => Said::Power(k.amount != 0.0),
                VS_COMMAND_STOP => Said::Stop { seconds: if k.amount != 0.0 { k.push } else { 0.0 } },
                VS_COMMAND_CALL => Said::Called { what: name(set, 7, k.extra), at: k.at },
                VS_COMMAND_GONE => Said::Gone { at: k.at, struck: k.extra != 0 },
                VS_COMMAND_PUT => Said::Put { target: k.target, at: k.at, way: k.way },
                VS_COMMAND_MARK => Said::Mark { what: name(set, 8, k.value), target: k.target, seconds: k.amount, holds: k.extra != 0 },
                VS_COMMAND_FORM => Said::Form(name(set, 6, k.value)),
                VS_COMMAND_WEAK => Said::Weak(k.amount != 0.0),
                VS_COMMAND_BLINK => Said::Blink { at: k.at, way: k.way, target: k.target },
                _ => return None,
            })
        })
        .collect();
    Answer {
        said,
        balls: out.balls.iter().filter(|b| b.actor == body.id).map(|b| Ball { id: b.id, at: b.at, way: b.way, radius: b.radius }).collect(),
        busy: a.busy != 0,
        clip_ms: a.clip_s * 1000.0,
        charge: a.charge,
        velocity: a.velocity,
        facing: a.facing,
        tank: Tank { energy: a.energy, energy_most: a.energy_most, stocks: a.stocks, stocks_most: a.stocks_most, power: a.power, powered: a.powered != 0, recharging: a.recharging != 0, power_s: a.power_s, spares: a.spares, spares_most: a.spares_most, guard: a.guard, guard_most: a.guard_most, plain: false },
        target: if a.busy != 0 { a.target } else { 0 },
        locked: a.locked,
        combo: a.combo,
        boost: a.boost,
        boost_s: a.boost_s,
        sense_s: a.sense_s,
        aloft: a.aloft != 0,
        away: a.away != 0,
        techniques,
        life: a.life,
        life_most: a.life_most,
        out: a.out != 0,
        thrown: match a.thrown {
            1 => Thrown::Off,
            2 => Thrown::Held,
            3 => Thrown::Down,
            _ => Thrown::No,
        },
        dealt: a.dealt,
        pressed: a.pressed,
        stopped: match a.stopped {
            1 => larp_modmenu::remote::Stopped::His,
            2 => larp_modmenu::remote::Stopped::Held,
            _ => larp_modmenu::remote::Stopped::No,
        },
        stop_s: a.stop_s,
        bound_s: if a.bound != 0 { a.bound_s } else { 0.0 },
        walled: a.walled != 0,
        helpers: out.helpers.iter().filter(|h| h.actor == body.id).map(|h| larp_modmenu::remote::Helper { id: h.id, what: name(h.set, 7, h.what), clip: name(h.set, 0, h.clip), clip_ms: h.clip_s * 1000.0, at: h.at, facing: h.facing, leaves: h.leaves != 0 }).collect(),
        words: [0, 1, 2].map(|i| name(body.set, 5, i)),
    }
}

/// At the plugin's start: the DLL beside it loaded, if it is there and sound.
pub fn start() {
    start_at(&crate::log::own_dir().join(DLL));
}

pub(crate) fn start_at(path: &Path) {
    let mut c = COMBAT.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(c.state, State::NotTried) {
        return;
    }
    c.state = State::Off;
    if !path.is_file() {
        crate::log::line(&format!("runtime: no {DLL} beside the plugin: the plugin does everything itself"));
        return;
    }
    match Dll::load(path) {
        Ok(d) => {
            c.state = State::On(d);
            larp_modmenu::remote::install(&Door);
            crate::log::line(&format!("runtime: {DLL} loaded, api {VS_API_VERSION}"));
        }
        Err(e) => crate::log::line(&format!("runtime: {DLL} refused: {e}; the plugin does everything itself")),
    }
}

/// At the plugin's end.
pub fn stop() {
    let mut c = COMBAT.lock().unwrap_or_else(|e| e.into_inner());
    if let State::On(d) = std::mem::replace(&mut c.state, State::Off) {
        // SAFETY: a sound instance, not used after.
        let r = unsafe { (d.destroy)(d.instance) };
        crate::log::line(&format!("runtime: stopped ({r})"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whole fights through the plugin as it is in the game: its pass, the DLL, the one he fights, on four grounds
    /// (`VICESOULS_TEST_DUEL`: the DLL; `LARP_GOKU_ANIMS`: his clips, his movesets beside them).
    #[test]
    #[ignore = "a fight: needs VICESOULS_TEST_DUEL and LARP_GOKU_ANIMS"]
    fn the_plugin_s_own_fights_go_to_their_end() {
        use crate::modgame::arena;
        // SAFETY (edition 2024): alone in its process, before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MENU", "1") };
        start_at(Path::new(&std::env::var_os("VICESOULS_TEST_DUEL").expect("VICESOULS_TEST_DUEL")));
        assert!(larp_modmenu::remote::there());
        let grounds: [fn(f32, f32) -> f32; 4] = [|_, _| 4.0, |_, y| 0.2 * y, |x, y| (x * 0.2).sin() + (y * 0.2).cos(), |x, _| if x > 10.0 { 3.0 } else { 0.0 }];
        let (mut now, mut seen) = (10_000, std::collections::BTreeMap::<String, u32>::new());
        for (k, ground) in grounds.into_iter().enumerate() {
            for form in 0..5usize {
                // The other one a form further each time, transforming up to another; both fight, the first better at it.
                arena::enter(form, &[(larp_modmenu::battle::FORM, 1), (larp_modmenu::battle::LEVEL, i32::from(form == 0)), (larp_modmenu::battle::UP_TO, 2)], Some(0.6), ground);
                // On the plain, a wall near the two: nobody goes through it, whoever is sent into it crashes there.
                let wall = if k == 0 { 9.0 } else { f32::MAX };
                *arena::WALL.lock().unwrap() = wall;
                let (mut last, mut over, mut played) = (arena::places(), None, std::collections::BTreeSet::new());
                let (mut farthest, mut said) = (0f32, [String::new(), String::new()]);
                for n in 0..60 * 240 {
                    now += 17;
                    arena::pass(now);
                    assert!(larp_modmenu::remote::there(), "the runtime is off");
                    let (me, other) = arena::places();
                    let other = other.expect("the one he fights");
                    for p in [me, other] {
                        assert!(p[1] < wall, "through the wall: {p:?}, {:?}", arena::clips_now());
                        assert!(p.iter().all(|v| v.is_finite()) && p[2] > ground(p[0], p[1]) + 0.7 && p[2] < 400.0, "ground {k}, form {form}, pass {n}: {p:?}, ground {}, {last:?}, {:?}", ground(p[0], p[1]), arena::clips_now());
                    }
                    for (name, was, is) in [("he", last.0, me), ("the other", last.1.unwrap_or(other), other)] {
                        let gone = (0..3).map(|i| (is[i] - was[i]).powi(2)).sum::<f32>().sqrt();
                        farthest = farthest.max(gone);
                        // A vanish or a new round moves one at once; nothing else goes past 160 m/s.
                        let clips = arena::clips_now();
                        if gone > 2.8 && !clips.iter().flatten().any(|c| ["vanish", "appear", "instant", "teleport", "homing", "scene", "step", "guard", "pursuit", "counter"].iter().any(|w| c.contains(w))) {
                            eprintln!("ground {k}, form {form}, pass {n}: {name} {gone:.1} m at once: {clips:?}");
                        }
                    }
                    last = (me, Some(other));
                    for (who, c) in arena::clips_now().into_iter().enumerate() {
                        let Some(c) = c else { continue };
                        let of = format!("{who} {}", c.split('_').skip(2).collect::<Vec<_>>().join("_"));
                        if said[who] != of {
                            *seen.entry(of[2..].to_owned()).or_default() += 1;
                            said[who] = of;
                        }
                        played.insert(c);
                    }
                    if over.is_none() && larp_modmenu::hud::rival_seen().is_some_and(|r| r.won.is_some()) {
                        over = Some(n);
                    }
                    if over.is_some_and(|o| n > o + 60 * 8) {
                        break;
                    }
                }
                let r = larp_modmenu::hud::rival_seen().expect("its gauges");
                assert!(over.is_some(), "ground {k}, form {form}: no end in four minutes, {r:?}");
                assert!(r.won.is_none() && r.life > 0.8 * r.life_most, "both whole again after the end: {r:?}");
                eprintln!("ground {k}, form {form}: over after {:.0} s, {} clips played, {farthest:.1} m at once at most", over.unwrap() as f32 * 0.017, played.len());
                arena::leave(now);
            }
        }
        eprintln!("played, how often: {seen:?}");
        assert!(["wall_crash", "trade_a", "trade_win", "trade_lose"].iter().all(|c| seen.contains_key(*c)), "{seen:?}");
        stop();
    }

    /// What the player saw on 13/12 (his session of 01:26): in flight, the title's hold of him lost, he sank in every attack
    /// that stands still and was put back up after it. Each attack of each form, in the air, with nothing holding him.
    #[test]
    #[ignore = "a fight: needs VICESOULS_TEST_DUEL and LARP_GOKU_ANIMS"]
    fn no_attack_in_flight_lets_him_fall() {
        use crate::modgame::arena;
        use larp_modmenu::{battle, controls, features::FunAction as A, remote};
        // SAFETY (edition 2024): alone in its process, before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MENU", "1") };
        start_at(Path::new(&std::env::var_os("VICESOULS_TEST_DUEL").expect("VICESOULS_TEST_DUEL")));
        let mut now = 10_000;
        for form in 0..5usize {
            // The other stands and does nothing.
            arena::enter(form, &[(battle::PILOT, if form == 0 { -3 } else { 0 }), (battle::LIFE, if form == 0 { 3 } else { 0 })], None, |_, _| 4.0);
            for n in 0..60 {
                now += 17;
                arena::pass_asking(now, (n == 10).then_some(A::GokuFlight));
            }
            assert!(larp_modmenu::features::goku_flying());
            arena::heavy(true);
            enum Do { Press(u32, u32), Hold(u32, u32), Slot(u32), Fun(A) }
            use Do::*;
            let all = [
                ("a blow", Press(remote::STRIKE, 1)), ("a combo", Press(remote::STRIKE, 12)), ("a ki shot", Press(remote::KI, 1)), ("shots", Press(remote::KI, 8)),
                ("a volley", Hold(remote::VOLLEY, 180)), ("a charged shot", Hold(remote::KI, 90)), ("recharging", Hold(remote::CHARGE, 120)), ("the guard", Hold(remote::GUARD, 90)), ("a dash", Press(remote::DODGE, 1)), ("special 1", Slot(0)), ("special 2", Slot(1)), ("the ultimate", Slot(2)),
                ("support 1", Slot(3)), ("support 2", Slot(4)), ("SPIN KICK", Fun(A::GokuKick)), ("KIAI", Fun(A::GokuKiai)), ("KAMEHAMEHA", Fun(A::GokuKamehameha)), ("SUPER KAMEHAMEHA", Fun(A::GokuSuperKamehameha)), ("TELEPORT", Fun(A::GokuTeleport)), ("SPIRIT BOMB", Fun(A::GokuSpiritBomb)),
            ];
            for (name, what) in all {
                let (mut last, mut began, mut idle) = (arena::places().0, false, 0);
                let (mut low, mut high, from) = (last[2], last[2], last[2]);
                for n in 0..60 * 25 {
                    now += 17;
                    let mut fun = None;
                    if let Hold(b, long) = what {
                        larp_modmenu::features::fight_pad_in(if n < long { b } else { 0 });
                        if n == 0 {
                            controls::press(b);
                        }
                    }
                    match what {
                        Press(b, times) if n % 14 == 0 && n / 14 < times => controls::press(b),
                        Slot(s) if n == 0 => *arena::ASKED.lock().unwrap() = Some(s),
                        Fun(f) if n == 0 => fun = Some(f),
                        _ => {}
                    }
                    arena::pass_asking(now, fun);
                    let at = arena::places().0;
                    began |= arena::busy();
                    idle = if arena::busy() { 0 } else { idle + 1 };
                    (low, high) = (low.min(at[2]), high.max(at[2]));
                    // Never put back at once where he was: as fast as the fastest of his own moves at most, but for a vanish.
                    let gone = (0..3).map(|i| (at[i] - last[i]).powi(2)).sum::<f32>().sqrt();
                    if idle > 0 {
                        assert!(gone < 0.6, "form {form}, {name}, pass {n}: {gone:.2} m at once, given back");
                    }
                    last = at;
                    let still = matches!(what, Press(_, times) if n / 14 < times) || matches!(what, Hold(_, long) if n < long);
                    if idle > 40 && !still && n > 60 {
                        break;
                    }
                }
                let fell = arena::fell();
                eprintln!("form {form}, {name}: began {began}, fell {:.1} mm between two passes at most; height {from:.2}, {low:.2} to {high:.2}, then {:.2}", fell * 1000.0, last[2]);
                assert!(fell < 0.02, "form {form}, {name}: fell {fell:.2} m");
                assert!(larp_modmenu::features::goku_flying(), "form {form}, {name}: no more in flight");
            }
            arena::heavy(false);
            arena::leave(now);
        }
        stop();
    }

    /// His fast flight: asked once it lasts for as long as the stick is pushed, goes where it says, and ends where he is
    /// when it is let go; by a second asking, a blow, his guard, a landing, a wall too.
    /// INSTANT TRANSMISSION on its own command is the first game's in every form, on the ground and in the air: the base form's
    /// gesture, out of sight a moment, elsewhere, his guard, then himself again.
    #[test]
    #[ignore = "a fight: needs VICESOULS_TEST_DUEL and LARP_GOKU_ANIMS"]
    fn the_transmission_is_the_first_game_s() {
        use crate::modgame::arena;
        use larp_modmenu::{battle, features::FunAction as A};
        // SAFETY (edition 2024): alone in its process, before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MENU", "1") };
        start_at(Path::new(&std::env::var_os("VICESOULS_TEST_DUEL").expect("VICESOULS_TEST_DUEL")));
        let mut now = 10_000;
        for form in 0..9usize {
            arena::enter(form, &[(battle::PILOT, if form == 0 { -3 } else { 0 })], None, |_, _| 4.0);
            for flying in [false, true] {
                for n in 0..70 {
                    now += 17;
                    arena::pass_asking(now, (n == 10 && flying).then_some(A::GokuFlight));
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                let from = arena::places().0;
                let (mut gesture, mut hidden, mut guard, mut moved, mut over) = (None, None, None, None, None);
                for n in 0..90u64 {
                    now += 17;
                    arena::pass_asking(now, (n == 0).then_some(A::GokuTeleport));
                    let clip = arena::clips_now()[0].clone().unwrap_or_default();
                    let at = arena::places().0;
                    let far = (0..3).map(|i| (at[i] - from[i]).powi(2)).sum::<f32>().sqrt();
                    if clip == "gk_base_teleport_gesture" {
                        gesture.get_or_insert(n);
                    }
                    if arena::hidden() {
                        hidden.get_or_insert(n);
                    }
                    if far > 2.0 {
                        moved.get_or_insert(n);
                        assert!(!arena::hidden(), "form {form}: there and still out of sight");
                    }
                    if moved.is_some() && clip.ends_with("_guard") {
                        guard.get_or_insert(n);
                    }
                    if guard.is_some() && !arena::busy() {
                        over.get_or_insert(n);
                    }
                }
                let all = [gesture, hidden, moved, guard, over];
                eprintln!("form {form}, flying {flying}: gesture, out of sight, there, guard, over at passes {all:?}");
                assert!(all.iter().all(Option::is_some) && all.windows(2).all(|w| w[0] <= w[1]) && moved.unwrap() - hidden.unwrap() >= 6, "form {form}, flying {flying}: {all:?}");
            }
            arena::leave(now);
        }
        stop();
    }

    #[test]
    #[ignore = "a fight: needs VICESOULS_TEST_DUEL and LARP_GOKU_ANIMS"]
    fn his_fast_flight_lasts_until_the_stick_is_let_go() {
        use crate::modgame::arena;
        use larp_modmenu::{battle, controls, features::{self, FunAction as A}, remote};
        // SAFETY (edition 2024): alone in its process, before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MENU", "1") };
        start_at(Path::new(&std::env::var_os("VICESOULS_TEST_DUEL").expect("VICESOULS_TEST_DUEL")));
        let mut now = 10_000;
        let wall = |_: f32, _: f32| 4.0;
        for form in 0..5usize {
            arena::enter(form, &[(battle::PILOT, if form == 0 { -3 } else { 0 })], None, wall);
            let mut go = |n: u32, fun: Option<A>| {
                for i in 0..n {
                    now += 17;
                    arena::pass_asking(now, fun.filter(|_| i == 0));
                    // The menu's clock is the machine's: the runtime answers within a few passes whatever it says.
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            };
            *arena::LOOKS.lock().unwrap() = Some([0.0, -1.0, 0.0]);
            let clip = || arena::clips_now()[0].clone().unwrap_or_default();
            go(20, None);
            controls::flip_fast();
            assert!(controls::fast().is_none(), "on the ground there is none");
            go(60, Some(A::GokuFlight));
            type End = (&'static str, fn());
            let ends: [End; 5] = [("the stick let go", || features::noclip_sticks_in(0.12, 0.1, 0.0).then_some(()).unwrap_or(())), ("asked again", || controls::flip_fast()), ("a blow", || controls::press(remote::STRIKE)), ("his guard", || features::fight_pad_in(remote::GUARD)), ("the flight's button", || {})];
            for (name, end) in ends {
                let from = arena::places().0;
                features::noclip_sticks_in(0.0, 1.0, 0.0);
                controls::flip_fast();
                go(90, None);
                let at = arena::places().0;
                let far = (at[0] - from[0]).hypot(at[1] - from[1]);
                assert!(clip().contains("dash_loop") && controls::fast().is_some() && far > 25.0, "form {form}, {name}: {} {far}", clip());
                let way = [(at[0] - from[0]) / far, (at[1] - from[1]) / far];
                // The stick to the right: he goes that way.
                features::noclip_sticks_in(1.0, 0.0, 0.0);
                go(30, None);
                let to = arena::places().0;
                let turned = (to[0] - at[0]) * way[1] - (to[1] - at[1]) * way[0];
                assert!(turned > 4.0, "form {form}, {name}: {turned} m to the right");
                // From one side to the other through its middle: it goes on.
                features::noclip_sticks_in(0.0, 0.0, 0.0);
                go(3, None);
                features::noclip_sticks_in(0.0, 0.5, 0.0);
                go(10, None);
                assert!(controls::fast().is_some() && clip().contains("dash"), "form {form}, {name}: {}", clip());
                let before = arena::places().0;
                if name == "the flight's button" {
                    go(1, Some(A::GokuFlight));
                } else {
                    end();
                }
                go(12, None);
                features::fight_pad_in(0);
                assert!(controls::fast().is_none(), "form {form}, {name}: {}", clip());
                features::noclip_sticks_in(0.12, 0.1, 0.0);
                go(60, None);
                if name == "the stick let go" {
                    // He stays up there, where he is, and nothing costs him any more.
                    let (stopped, ran) = (arena::places().0, |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt());
                    go(60, None);
                    let on = ran(arena::places().0, stopped);
                    eprintln!("form {form}, the stick let go: {:.1} m to a stop, then {on:.2} m in a second", ran(before, stopped));
                    assert!(ran(before, stopped) < 12.0 && on < 0.3 && features::goku_flying(), "form {form}: {on} m");
                    // Clicked with the stick at rest: he does not go off by himself.
                    controls::flip_fast();
                    go(80, None);
                    std::thread::sleep(std::time::Duration::from_millis(900));
                    go(3, None);
                    assert!(controls::fast().is_none() && ran(arena::places().0, stopped) < 0.5, "form {form}: off by himself");
                }
                assert!(!clip().contains("dash_loop"), "form {form}, {name}: {}", clip());
                eprintln!("form {form}, ended by {name}: {far:.0} m in 1.5 s, {turned:.0} m to the right, then {}", clip());
                if !features::goku_flying() {
                    go(60, None);
                }
            }
            features::fight_pad_in(0);
            go(120, None);
            arena::leave(now);
        }
        stop();
    }

    /// The ends of a row of blows as the player asks them: the game's own by the ki's button alone, up and down, and the last
    /// blow of the row (the SPIN KICK in BASE) with the stick to a side; on foot and in flight.
    #[test]
    #[ignore = "a fight: needs VICESOULS_TEST_DUEL and LARP_GOKU_ANIMS"]
    fn each_end_of_a_row_of_blows_is_the_one_asked() {
        use crate::modgame::arena;
        use larp_modmenu::{battle, controls, features::{self, FunAction as A}, remote};
        // SAFETY (edition 2024): alone in its process, before anything reads it.
        unsafe { std::env::set_var("LARP_MOD_MENU", "1") };
        start_at(Path::new(&std::env::var_os("VICESOULS_TEST_DUEL").expect("VICESOULS_TEST_DUEL")));
        let mut now = 10_000;
        let mut first = true;
        for (form, flies) in (0..5usize).flat_map(|f| [(f, false), (f, true)]) {
            for (stick, blows, ends) in [([1.0, 0.0], 2, "rush_10"), ([-1.0, 0.0], 4, "rush_10"), ([0.0, 1.0], 2, "lift_hit"), ([0.0, -1.0], 2, "slam_hit"), ([0.0, 0.0], 1, "")] {
                arena::enter(form, &[(battle::PILOT, if first { -3 } else { 0 }), (battle::LIFE, if first { 3 } else { 0 })], None, |_, _| 4.0);
                first = false;
                for n in 0..60 {
                    now += 17;
                    arena::pass_asking(now, (flies && n == 10).then_some(A::GokuFlight));
                }
                let (mut seen, mut asked, mut struck) = (Vec::<String>::new(), None, 0);
                let life = || larp_modmenu::hud::rival_seen().map_or(0.0, |r| r.life);
                let whole = life();
                for n in 0..60 * 12 {
                    now += 17;
                    if asked.is_none() && n % 12 == 0 && struck < blows {
                        controls::press(remote::STRIKE);
                    }
                    if asked.is_none() && struck == blows && n % 6 == 0 {
                        features::noclip_sticks_in(stick[0], stick[1], 0.0);
                        controls::press(remote::KI);
                    }
                    arena::pass(now);
                    let c = arena::clips_now()[0].clone().unwrap_or_default().split('_').skip(2).collect::<Vec<_>>().join("_");
                    if seen.last() != Some(&c) {
                        seen.push(c.clone());
                        struck = seen.iter().filter(|s| s.starts_with("rush_")).count();
                        if asked.is_none() && (struck == blows + 1 || ["lift", "slam", "heavy", "kiai", "hammer", "flykick"].iter().any(|w| c.starts_with(w))) {
                            asked = Some(c.clone());
                            features::noclip_sticks_in(0.0, 0.0, 0.0);
                        }
                    }
                    if n > 60 && !arena::busy() {
                        break;
                    }
                }
                features::noclip_sticks_in(0.0, 0.0, 0.0);
                let got = asked.unwrap_or_default();
                eprintln!("form {form}, in flight {flies}, {blows} blows, stick {stick:?}: {got}, {:.0} of life taken; {}", whole - life(), seen.join(" "));
                assert!(if ends.is_empty() { !got.is_empty() && got != "rush_10" } else { got == ends }, "{ends}");
                arena::leave(now);
            }
        }
        stop();
    }

    /// With the DLL built with its faults on (`VICESOULS_TEST_RUNTIME`): a moveset and a shot through the plugin's door, then a
    /// panic and a memory fault in the DLL, each leaving this process whole.
    #[test]
    fn a_fault_in_the_runtime_leaves_the_plugin_whole() {
        let Some(path) = std::env::var_os("VICESOULS_TEST_RUNTIME") else { return };
        let path = Path::new(&path);
        let actor = |id, pressed| VsActorIn { id, set: 3, pressed, aim: [0.0, 1.0, 0.0], ..Default::default() };
        let mut d = Dll::load(path).expect("loaded");
        assert_eq!(d.load_set(3, "nothing of a moveset"), Ok(false));
        const SET: &str = "schema = 1\nstart = [{ on = \"tap\", button = \"ki\", to = \"r\" }]\n[shot.small]\ndamage = 1\nspeed = 50\nlife = 5\n[action.r]\nclip = \"right\"\nframes = 12\nevents = [{ at = 6, do = \"fire\", hand = \"right\", shot = [\"small\"] }]\n";
        assert_eq!(d.load_set(3, SET), Ok(true));
        assert_eq!(d.names[&3][..3], [vec!["right".to_owned()], vec!["small".to_owned()], vec!["r".to_owned()]]);
        assert_eq!(d.techniques(ACTOR), Ok(vec![]), "nobody stepped yet");
        let mut fired = 0;
        for n in 0..40 {
            let out = d.step(16_666_667, &[actor(1, if n == 0 { VS_BUTTON_KI } else { 0 })], &[], &[]).unwrap();
            fired += out.commands.iter().filter(|c| c.kind == VS_COMMAND_FIRE).count();
            assert_eq!(out.balls.len(), fired);
        }
        assert_eq!(fired, 1);
        // No energy in this moveset: nothing costs.
        assert_eq!(d.spend(Cost { energy: 9e5, ..Default::default() }, false), Ok(Some(true)));
        assert_eq!(d.step(0, &[actor(0xDEAD_0001, 0)], &[], &[]).unwrap_err(), VS_PANIC);
        assert_eq!(d.step(0, &[actor(1, 0)], &[], &[]).unwrap_err(), VS_DEAD);
        // SAFETY: not used after.
        assert_eq!(unsafe { (d.destroy)(d.instance) }, VS_OK);
        // Faults, again and again, with numbers kept across each (the registers a call must keep).
        for n in 0..50u32 {
            let mut d = Dll::load(path).expect("loaded again");
            let (a, b) = (std::hint::black_box(n as f64 * 1.5), std::hint::black_box(n as f64 + 0.25));
            assert_eq!(d.step(0, &[actor(0xDEAD_0002, 0)], &[], &[]).unwrap_err(), FAULTED);
            assert_eq!((a + b, FAULT[0].load(Ordering::Relaxed)), (f64::from(n) * 2.5 + 0.25, 0xC000_0005));
        }
        assert!(std::panic::catch_unwind(|| panic!("ours")).is_err(), "our own panics still unwind");
        assert!(Dll::load(&path.with_file_name("absent.dll")).is_err());
    }
}
