//! Inline detours on x64 functions of other modules (the upscalers' exports), with no hooking library: the first
//! instructions of the target (14 bytes or more, whole instructions, decoded by iced-x86) are re-encoded into a
//! trampoline near the target (RIP-relative operands fixed by iced's block encoder), followed by a jump back; the
//! target then starts with an absolute jump to the detour, written while the process's other threads are suspended. The
//! trampoline is the original function.

use iced_x86::{BlockEncoder, BlockEncoderOptions, Decoder, DecoderOptions, Instruction, InstructionBlock};
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS, VirtualAlloc, VirtualProtect,
};
use windows::Win32::System::Threading::GetCurrentProcess;

/// `jmp [rip+0]` then the 8-byte address: 14 bytes, reaches anywhere.
const JUMP: usize = 14;

fn absolute_jump(to: u64) -> [u8; JUMP] {
    let mut j = [0xFF, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    j[6..].copy_from_slice(&to.to_le_bytes());
    j
}

/// Executable memory within 1.5 GB of `near` (so that RIP-relative operands moved there still reach), 4 KB.
fn alloc_near(near: usize) -> Option<usize> {
    const STEP: usize = 0x1_0000;
    const RANGE: usize = 0x6000_0000;
    let base = near & !(STEP - 1);
    for k in 1..(RANGE / STEP) {
        for at in [base.wrapping_sub(k * STEP), base.wrapping_add(k * STEP)] {
            // SAFETY: asks for fresh pages at a hint; null when that place is taken.
            let p = unsafe { VirtualAlloc(Some(at as *const _), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) };
            if !p.is_null() {
                return Some(p as usize);
            }
        }
    }
    None
}

/// The whole instructions at the start of `target` covering [`JUMP`] bytes, or why not.
fn prologue(target: usize) -> Result<Vec<Instruction>, String> {
    // SAFETY: the start of a function of a loaded module: 32 readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(target as *const u8, 32) };
    let mut d = Decoder::with_ip(64, bytes, target as u64, DecoderOptions::NONE);
    let mut out = Vec::new();
    let mut len = 0;
    while len < JUMP {
        let i = d.decode();
        if i.is_invalid() {
            return Err(format!("undecodable byte at +{len}"));
        }
        use iced_x86::FlowControl::*;
        if len + i.len() < JUMP && matches!(i.flow_control(), Return | UnconditionalBranch | IndirectBranch) {
            return Err(format!("the function leaves after {} bytes", len + i.len()));
        }
        len += i.len();
        out.push(i);
    }
    Ok(out)
}

/// The function's real start: through the jumps an export may begin with (`jmp rel32`, `jmp [rip+x]`).
fn follow(mut target: usize) -> usize {
    for _ in 0..4 {
        // SAFETY: the start of a function of a loaded module: 16 readable bytes.
        let bytes = unsafe { std::slice::from_raw_parts(target as *const u8, 16) };
        let i = Decoder::with_ip(64, bytes, target as u64, DecoderOptions::NONE).decode();
        match i.code() {
            iced_x86::Code::Jmp_rel32_64 | iced_x86::Code::Jmp_rel8_64 => target = i.near_branch_target() as usize,
            iced_x86::Code::Jmp_rm64 if i.is_ip_rel_memory_operand() => {
                // SAFETY: the jump's own pointer, in the module's data.
                target = unsafe { (i.ip_rel_memory_address() as *const usize).read_unaligned() };
            }
            _ => break,
        }
    }
    target
}

/// Detours `target` to `detour`. The trampoline (call it as the original function) is stored in `original` before the
/// target is patched, every other thread of the process suspended meanwhile (none may be running the bytes replaced:
/// then nothing is patched and the call says so, to be tried again later). Returns where the patch went.
///
/// # Safety
/// `target` is the start of a function of a loaded module, at least 14 bytes long; `detour` has its signature.
pub unsafe fn install(target: usize, detour: usize, original: &std::sync::atomic::AtomicUsize) -> Result<usize, String> {
    let target = follow(target);
    let instrs = prologue(target)?;
    let taken: usize = instrs.iter().map(|i| i.len()).sum();
    let tramp = alloc_near(target).ok_or("no memory near the target")?;
    let block = InstructionBlock::new(&instrs, tramp as u64);
    let encoded = BlockEncoder::encode(64, block, BlockEncoderOptions::NONE).map_err(|e| format!("re-encoding: {e}"))?;
    let mut code = encoded.code_buffer;
    code.extend_from_slice(&absolute_jump((target + taken) as u64));
    // SAFETY: our fresh page of 4 KB, longer than the code.
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), tramp as *mut u8, code.len()) };
    original.store(tramp, std::sync::atomic::Ordering::SeqCst);
    let mut patch = absolute_jump(detour as u64).to_vec();
    patch.resize(taken, 0x90);
    // Everything allocated before the other threads stop: one of them may hold the heap's lock.
    let mut threads = Vec::with_capacity(8192);
    let stopped = threads::suspend_others(&mut threads);
    let busy = threads.iter().any(|&h| threads::running_in(h, target, taken));
    let result = if !stopped {
        Err("the process's threads could not be listed".to_owned())
    } else if busy {
        Err("a thread was in the bytes to patch; try again".to_owned())
    } else {
        let mut old = PAGE_PROTECTION_FLAGS(0);
        // SAFETY: the target's own bytes, made writable for the patch then given back their protection; no other
        // thread runs.
        unsafe {
            match VirtualProtect(target as *const _, taken, PAGE_EXECUTE_READWRITE, &mut old) {
                Ok(()) => {
                    std::ptr::copy_nonoverlapping(patch.as_ptr(), target as *mut u8, taken);
                    let mut back = PAGE_PROTECTION_FLAGS(0);
                    let _ = VirtualProtect(target as *const _, taken, old, &mut back);
                    let _ = FlushInstructionCache(GetCurrentProcess(), Some(target as *const _), taken);
                    Ok(target)
                }
                Err(e) => Err(format!("VirtualProtect: {e}")),
            }
        }
    };
    threads::resume(&threads);
    result
}

/// Stopping the process's other threads around a patch (as hooking libraries do).
mod threads {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, GetThreadContext};
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION,
        THREAD_SUSPEND_RESUME,
    };

    /// Suspends every thread of the process but this one, their handles pushed into `out` (never past its capacity:
    /// nothing is allocated). False if the threads could not be listed.
    pub fn suspend_others(out: &mut Vec<HANDLE>) -> bool {
        // SAFETY: plain system calls; the entry's size set as the API asks.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return false };
            let (pid, me) = (GetCurrentProcessId(), GetCurrentThreadId());
            let mut e = THREADENTRY32 { dwSize: std::mem::size_of::<THREADENTRY32>() as u32, ..Default::default() };
            let mut more = Thread32First(snap, &mut e).is_ok();
            while more {
                if e.th32OwnerProcessID == pid && e.th32ThreadID != me && out.len() < out.capacity() {
                    if let Ok(h) = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, false, e.th32ThreadID) {
                        if SuspendThread(h) != u32::MAX {
                            out.push(h);
                        } else {
                            let _ = CloseHandle(h);
                        }
                    }
                }
                more = Thread32Next(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        true
    }

    /// Whether the suspended thread `h` stands inside `[at, at + len)`.
    pub fn running_in(h: HANDLE, at: usize, len: usize) -> bool {
        let mut c = CONTEXT { ContextFlags: CONTEXT_CONTROL_AMD64, ..Default::default() };
        // SAFETY: a suspended thread of ours and an aligned context.
        if unsafe { GetThreadContext(h, &mut c) }.is_err() {
            return false;
        }
        (at..at + len).contains(&(c.Rip as usize))
    }

    pub fn resume(threads: &[HANDLE]) {
        for &h in threads {
            // SAFETY: threads this module suspended, resumed once each.
            unsafe {
                ResumeThread(h);
                let _ = CloseHandle(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    extern "C" fn add(a: u64, b: u64) -> u64 {
        // Long enough to be patched: a few operations the optimiser keeps (black_box).
        let x = std::hint::black_box(a).wrapping_mul(3);
        let y = std::hint::black_box(b).wrapping_add(7);
        std::hint::black_box(x.wrapping_add(y)).wrapping_sub(std::hint::black_box(3 * a + 7)).wrapping_add(a)
    }

    static ORIGINAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    extern "C" fn detour(a: u64, b: u64) -> u64 {
        let f: extern "C" fn(u64, u64) -> u64 = unsafe { std::mem::transmute(ORIGINAL.load(std::sync::atomic::Ordering::SeqCst)) };
        f(a, b) * 100
    }

    #[test]
    fn a_detoured_function_runs_the_detour_which_reaches_the_original() {
        let f: extern "C" fn(u64, u64) -> u64 = std::hint::black_box(add);
        assert_eq!(f(2, 5), 2 + 5);
        unsafe { install(add as extern "C" fn(u64, u64) -> u64 as usize, detour as extern "C" fn(u64, u64) -> u64 as usize, &ORIGINAL) }.expect("install");
        assert_eq!(f(2, 5), 700);
        assert_eq!(f(10, 1), 1100);
    }
}
