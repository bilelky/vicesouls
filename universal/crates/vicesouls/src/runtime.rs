//! What the shared game logic (`modgame.rs`) asked the emulator's runtime: the game image's base. The emulator
//! maps `game_scarlett_master.exe` itself; the image is found by its PE headers: build 1.0.2.1's COFF time stamp and
//! image size (VISE's profile `1.0.2.1.json`).

use std::sync::atomic::{AtomicUsize, Ordering};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery};

pub const TIME_STAMP: u32 = 0x6AF7_83D4;
pub const IMAGE_SIZE: u32 = 184_995_840;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// The base of the game image, once mapped (searched again until found).
pub fn main_image() -> Option<usize> {
    match BASE.load(Ordering::Acquire) {
        0 => {
            let found = find(TIME_STAMP, IMAGE_SIZE)?;
            BASE.store(found, Ordering::Release);
            crate::log::line(&format!("game image: base {found:#x}"));
            Some(found)
        }
        b => Some(b),
    }
}

/// Whether `headers` (an image's first bytes) are a PE image of this time stamp and size.
pub fn matches(headers: &[u8], stamp: u32, size: u32) -> bool {
    let u32_at = |o: usize| headers.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if headers.get(..2) != Some(b"MZ") {
        return false;
    }
    let Some(pe) = u32_at(0x3C).map(|v| v as usize) else { return false };
    headers.get(pe..pe + 4) == Some(b"PE\0\0") && u32_at(pe + 8) == Some(stamp) && u32_at(pe + 24 + 56) == Some(size)
}

fn find(stamp: u32, size: u32) -> Option<usize> {
    let mut at = 0usize;
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: queries of our own address space; a region read only when committed and readable.
    while unsafe { VirtualQuery(at as *const _, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } != 0 {
        let base = info.BaseAddress as usize;
        let readable = info.State == MEM_COMMIT && info.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0 && info.Protect != 0;
        if readable && base == info.AllocationBase as usize && info.RegionSize >= 0x1000 {
            // SAFETY: a committed, readable page.
            let headers = unsafe { std::slice::from_raw_parts(base as *const u8, 0x1000) };
            if matches(headers, stamp, size) {
                return Some(base);
            }
        }
        at = base.checked_add(info.RegionSize)?;
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_image_is_told_by_its_time_stamp_and_size() {
        let mut h = vec![0u8; 0x1000];
        h[..2].copy_from_slice(b"MZ");
        h[0x3C..0x40].copy_from_slice(&0x100u32.to_le_bytes());
        h[0x100..0x104].copy_from_slice(b"PE\0\0");
        h[0x108..0x10C].copy_from_slice(&super::TIME_STAMP.to_le_bytes());
        h[0x100 + 24 + 56..0x100 + 24 + 60].copy_from_slice(&super::IMAGE_SIZE.to_le_bytes());
        assert!(super::matches(&h, super::TIME_STAMP, super::IMAGE_SIZE));
        assert!(!super::matches(&h, super::TIME_STAMP + 1, super::IMAGE_SIZE));
        // Our own exe is no game image.
        let own = unsafe { std::slice::from_raw_parts(windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().0 as *const u8, 0x1000) };
        assert!(!super::matches(own, super::TIME_STAMP, super::IMAGE_SIZE));
    }
}
