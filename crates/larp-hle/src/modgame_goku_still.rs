//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/JOJO_IMPLEMENTATION.md): everyone's gestures held while time stands still.
//! Every character's animation is stepped by one function of the title, which reads at its start how long has gone by
//! (`vmovss xmm6, [rcx + 0x190]`, rcx the animation, [rcx + 8] its node, whose first word is the character's address). That
//! one read goes through eight words of ours: while time stands still, all but those spared are given a thousandth of it.
//! The place and what it means were found by QuicksilverVI (MIT licence, (c) 2026 ApolloVulpez,
//! github.com/ApolloVulpez/QuicksilverVI); the code is ours. Put in at the first time stop, only if the bytes are the ones
//! known, and idle the rest of the time: a compare and a jump.
use super::*;
use std::sync::atomic::AtomicI32;

const STEP_RVA: usize = 0x04ED_EBB3;
const STEP: [u8; 8] = [0xC5, 0xFA, 0x10, 0xB1, 0x90, 0x01, 0x00, 0x00];
/// Never nothing at all: the title may divide by it.
const HELD: f32 = 0.001;
const SPARED: usize = 4;

/// What the stub reads: whether time stands still, who is spared, and what the others' time is multiplied by.
#[repr(C, align(64))]
struct Table {
    on: AtomicU64,
    spared: [AtomicU64; SPARED],
    held: AtomicU64,
}
static TABLE: Table = Table { on: AtomicU64::new(0), spared: [const { AtomicU64::new(0) }; SPARED], held: AtomicU64::new(HELD.to_bits() as u64) };
/// 0 not tried, 1 there, -1 cannot be.
static THERE: AtomicI32 = AtomicI32::new(0);

/// The stub's code: at `from`, going back to `back`, reading `table`.
fn stub(from: usize, back: usize, table: u64) -> Option<Vec<u8>> {
    // push rax; push rdx; pushfq; the title's own read
    let mut s = vec![0x50, 0x52, 0x9C];
    s.extend_from_slice(&STEP);
    // mov rdx, table; cmp qword [rdx], 0; je out
    s.extend_from_slice(&[0x48, 0xBA]);
    s.extend_from_slice(&table.to_le_bytes());
    s.extend_from_slice(&[0x48, 0x83, 0x3A, 0x00, 0x74, 0]);
    let mut outs = vec![s.len() - 1];
    // mov rax, [rcx+8]; test rax, rax; je out; mov rax, [rax]; and rax, -16; je out
    s.extend_from_slice(&[0x48, 0x8B, 0x41, 0x08, 0x48, 0x85, 0xC0, 0x74, 0]);
    outs.push(s.len() - 1);
    s.extend_from_slice(&[0x48, 0x8B, 0x00, 0x48, 0x83, 0xE0, 0xF0, 0x74, 0]);
    outs.push(s.len() - 1);
    // cmp rax, [rdx + 8k]; je out
    for k in 1..=SPARED as u8 {
        s.extend_from_slice(&[0x48, 0x3B, 0x42, k * 8, 0x74, 0]);
        outs.push(s.len() - 1);
    }
    // vmulss xmm6, xmm6, [rdx + held]
    s.extend_from_slice(&[0xC5, 0xCA, 0x59, 0x72, 8 * (SPARED as u8 + 1)]);
    // out: popfq; pop rdx; pop rax; jmp back
    let out = s.len();
    for o in outs {
        s[o] = u8::try_from(out - (o + 1)).ok()?;
    }
    s.extend_from_slice(&[0x9D, 0x5A, 0x58, 0xE9]);
    let rel = i32::try_from(back as i64 - (from + s.len() + 4) as i64).ok()?;
    s.extend_from_slice(&rel.to_le_bytes());
    Some(s)
}

/// A page of ours a short jump can reach from `at`.
fn page_near(at: usize) -> usize {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
    const STEP: usize = 1 << 16;
    let base = at & !(STEP - 1);
    (1..0x7000usize)
        .flat_map(|k| [base.checked_sub(k * STEP), base.checked_add(k * STEP)])
        .flatten()
        // SAFETY: a page of our own, only where nothing is.
        .map(|p| unsafe { VirtualAlloc(p as *const _, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize)
        .find(|p| *p != 0)
        .unwrap_or(0)
}

/// `at`'s read sent through the stub, in one store of the sixteen bytes round it: whoever runs it meanwhile runs the one or
/// the other.
fn put_in(at: usize, table: u64) -> Result<(), &'static str> {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let (word, within) = (at & !15, at & 15);
    let mut was = [0u8; 16];
    if within > 8 || !read(word, &mut was) || was[within..within + 8] != STEP {
        return Err("not the bytes we know");
    }
    let page = page_near(at);
    if page == 0 {
        return Err("no page near enough");
    }
    let code = stub(page, at + 8, table).ok_or("too far")?;
    let rel = i32::try_from(page as i64 - (at + 5) as i64).map_err(|_| "too far")?;
    let mut new = was;
    new[within] = 0xE9;
    new[within + 1..within + 5].copy_from_slice(&rel.to_le_bytes());
    new[within + 5..within + 8].fill(0x90);
    let (mut protect, mut ignored) = (0u32, 0u32);
    // SAFETY: our own page, then the title's sixteen aligned bytes checked above, made writable for one whole store.
    let done = unsafe {
        std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
        FlushInstructionCache(GetCurrentProcess(), page as *const _, code.len());
        if VirtualProtect(word as *const _, 16, PAGE_EXECUTE_READWRITE, &mut protect) == 0 {
            return Err("its page cannot be written");
        }
        let (old, new) = (u128::from_le_bytes(was), u128::from_le_bytes(new));
        let found = std::arch::x86_64::cmpxchg16b(word as *mut u128, old, new, Ordering::SeqCst, Ordering::SeqCst);
        VirtualProtect(word as *const _, 16, protect, &mut ignored);
        FlushInstructionCache(GetCurrentProcess(), word as *const _, 16);
        found == old
    };
    if done { Ok(()) } else { Err("changed meanwhile") }
}

/// Everyone's gestures held but those of `spared`. Whether they are.
pub(super) fn holds(spared: &[Handle]) -> bool {
    let image = IMAGE.0.load(Ordering::Relaxed);
    if image == 0 {
        return false;
    }
    if THERE.load(Ordering::Relaxed) == 0 {
        let put = put_in(image + STEP_RVA, &raw const TABLE as u64);
        tracing::info!(put = ?put, "mod menu: the title's animation step, for the time stop");
        THERE.store(if put.is_ok() { 1 } else { -1 }, Ordering::Relaxed);
    }
    if THERE.load(Ordering::Relaxed) != 1 {
        return false;
    }
    let mut who = spared.iter().map(|h| entity_of_handle(h.0, h.1) as u64 & !15);
    for s in &TABLE.spared {
        s.store(who.next().unwrap_or(0), Ordering::Relaxed);
    }
    TABLE.on.store(1, Ordering::Release);
    true
}

/// Their time is theirs again.
pub(super) fn lets_go() {
    TABLE.on.store(0, Ordering::Release);
}

type Handle = (u64, u64);

#[cfg(test)]
mod tests {
    use super::*;

    /// The title's read, in a function of ours with the same sixteen bytes round it, sent through the stub: what comes out is
    /// the time given, or a thousandth of it for those not spared.
    #[test]
    fn only_those_spared_keep_their_time() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        // SAFETY: a page of the test's own.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
        assert_ne!(page, 0);
        // 3 bytes, the read at 3 as in the title, then: vmovaps xmm0, xmm6; and xmm6 given back.
        // sub rsp,24 (4) does not fit before: xmm6 is saved by a function that calls this place.
        let mut code = vec![0x90, 0x90, 0x90];
        code.extend_from_slice(&STEP);
        code.extend_from_slice(&[0xC5, 0xF8, 0x28, 0xC6, 0xC3]);
        let outer = {
            // sub rsp, 40; vmovups [rsp+16], xmm6; call page; vmovups xmm6, [rsp+16]; add rsp, 40; ret
            let mut o = vec![0x48, 0x83, 0xEC, 0x28, 0xC5, 0xF8, 0x11, 0x74, 0x24, 0x10, 0xE8];
            o.extend_from_slice(&(-(64i32 + 15)).to_le_bytes());
            o.extend_from_slice(&[0xC5, 0xF8, 0x10, 0x74, 0x24, 0x10, 0x48, 0x83, 0xC4, 0x28, 0xC3]);
            o
        };
        // SAFETY: within the page.
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
            std::ptr::copy_nonoverlapping(outer.as_ptr(), (page + 64) as *mut u8, outer.len());
        }
        // SAFETY: the code just written: a pointer in, a float out.
        let step = unsafe { std::mem::transmute::<usize, extern "system" fn(*const u8) -> f32>(page + 64) };
        let table = Table { on: AtomicU64::new(0), spared: [const { AtomicU64::new(0) }; SPARED], held: AtomicU64::new(HELD.to_bits() as u64) };
        // An animation, its node, its character (the title keeps marks in the low bits of that word).
        let animation = |who: u64| {
            let node = Box::leak(Box::new([who | 3, 0]));
            let a = Box::leak(Box::new([0u64; 64]));
            a[1] = node.as_ptr() as u64;
            a[0x190 / 8] = 0.016f32.to_bits() as u64;
            a.as_ptr() as *const u8
        };
        let (him, other) = (animation(0x1234_5670), animation(0x1234_9990));
        assert_eq!((step(him), step(other)), (0.016, 0.016));
        put_in(page + 3, &raw const table as u64).expect("put in");
        assert_eq!((step(him), step(other)), (0.016, 0.016), "idle, it changes nothing");
        table.spared[2].store(0x1234_5670, Ordering::Relaxed);
        table.on.store(1, Ordering::Relaxed);
        assert_eq!(step(him), 0.016);
        assert!((step(other) - 0.000_016).abs() < 1e-9, "{}", step(other));
        table.on.store(0, Ordering::Relaxed);
        assert_eq!(step(other), 0.016);
        assert!(put_in(page + 3, 0).is_err(), "never twice");
    }
}
