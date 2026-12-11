//! U3: the pad for the mod menu, as the patched emulator gives it (`menu_pad` in larp-hle's gameinput.rs): every
//! XInput pad read by the emulator goes through `larp_modmenu::pad` (L3 + R3 opens the menu, the D-pad, A, B, LB and
//! RB move in it, nothing reaches the game while it is open, what closed it is hidden until let go), GOJO's melee
//! button (X) and buttons are told to the game logic, and NO-CLIP takes the left stick and the triggers. The plugin
//! detours `XInputGetState` (the emulator asks it for each connected pad each poll; `hook::install` follows the
//! loader's jump to the system's function). Pads the emulator reads through SDL (DualSense with SDL3.dll beside it)
//! are not covered yet.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::core::{s, w};

/// XINPUT_GAMEPAD.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gamepad {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

/// XINPUT_STATE.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub packet: u32,
    pub pad: Gamepad,
}

const DPAD_UP: u32 = 0x0001;
const DPAD_DOWN: u32 = 0x0002;
const DPAD_LEFT: u32 = 0x0004;
const DPAD_RIGHT: u32 = 0x0008;
const LEFT_THUMB: u32 = 0x0040;
const RIGHT_THUMB: u32 = 0x0080;
const LEFT_SHOULDER: u32 = 0x0100;
const RIGHT_SHOULDER: u32 = 0x0200;
const A: u32 = 0x1000;
const B: u32 = 0x2000;
const X: u32 = 0x4000;
const Y: u32 = 0x8000;

type GetStateFn = unsafe extern "system" fn(u32, *mut State) -> u32;

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static HOOKED: AtomicBool = AtomicBool::new(false);
static TRIES: AtomicU32 = AtomicU32::new(0);
static READS: AtomicU32 = AtomicU32::new(0);

pub fn status() -> String {
    format!("pad: hooked {}, reads {}", HOOKED.load(Ordering::Relaxed), READS.load(Ordering::Relaxed))
}

/// The pad as the game is to see it, by what the menu took of it.
pub fn apply(used: larp_modmenu::PadUse, pad: Gamepad) -> Gamepad {
    match used {
        larp_modmenu::PadUse::Title => pad,
        larp_modmenu::PadUse::Idle => Gamepad::default(),
        // The menu open: its buttons only are taken; the sticks and triggers still move the character (11/12).
        larp_modmenu::PadUse::Open(mask) => Gamepad { buttons: pad.buttons & !(mask as u16), ..pad },
        larp_modmenu::PadUse::Strip(mask) => Gamepad { buttons: pad.buttons & !(mask as u16), ..pad },
        larp_modmenu::PadUse::Adjust { strip, add } => Gamepad { buttons: (pad.buttons & !(strip as u16)) | add as u16, ..pad },
    }
}

/// The emulator's `menu_pad` on one XInput pad.
fn filter(pad: Gamepad) -> Gamepad {
    let bits = larp_modmenu::PadBits {
        up: DPAD_UP,
        down: DPAD_DOWN,
        left: DPAD_LEFT,
        right: DPAD_RIGHT,
        a: A,
        b: B,
        lb: LEFT_SHOULDER,
        rb: RIGHT_SHOULDER,
        x: X,
        y: Y,
        l3: LEFT_THUMB,
        r3: RIGHT_THUMB,
    };
    let shown = apply(larp_modmenu::pad(u32::from(pad.buttons), &bits), pad);
    larp_modmenu::features::attack_button_in(u32::from(shown.buttons) & X != 0);
    larp_modmenu::features::buttons_in(u32::from(shown.buttons));
    let axis = |v: i16| (f32::from(v) / 32767.0).clamp(-1.0, 1.0);
    let up = f32::from(pad.right_trigger) / 255.0 - f32::from(pad.left_trigger) / 255.0;
    if larp_modmenu::features::noclip_sticks_in(axis(pad.thumb_lx), axis(pad.thumb_ly), up) {
        return Gamepad { thumb_lx: 0, thumb_ly: 0, left_trigger: 0, right_trigger: 0, ..shown };
    }
    shown
}

unsafe extern "system" fn detour(slot: u32, state: *mut State) -> u32 {
    // SAFETY: the trampoline to XInput's own function, stored before the detour was written.
    let original: GetStateFn = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    let result = unsafe { original(slot, state) };
    if result == 0 && !state.is_null() && larp_modmenu::enabled() {
        READS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller's state, just filled by XInput.
        let pad = unsafe { (*state).pad };
        if let Ok(shown) = std::panic::catch_unwind(|| filter(pad)) {
            // SAFETY: as above.
            unsafe { (*state).pad = shown };
        }
    }
    result
}

/// Called from the tick until hooked (a few tries).
pub fn poll() {
    if HOOKED.load(Ordering::Relaxed) || !larp_modmenu::enabled() || TRIES.fetch_add(1, Ordering::Relaxed) >= 5 {
        return;
    }
    // SAFETY: XInput's export, of the signature `GetStateFn`; the detour has it too.
    let hooked = unsafe {
        let module = GetModuleHandleW(w!("xinput1_4.dll")).or_else(|_| LoadLibraryW(w!("xinput1_4.dll")));
        match module.ok().and_then(|m| GetProcAddress(m, s!("XInputGetState"))) {
            Some(f) => crate::hook::install(f as usize, detour as GetStateFn as usize, &ORIGINAL),
            None => Err("no XInputGetState".into()),
        }
    };
    match hooked {
        Ok(at) => {
            HOOKED.store(true, Ordering::Relaxed);
            crate::log::line(&format!("pad: XInputGetState at {at:#x} detoured"));
        }
        Err(e) => crate::log::line(&format!("pad: not detoured: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_modmenu::PadUse;

    #[test]
    fn what_the_menu_takes_is_hidden_from_the_game() {
        let pad = Gamepad { buttons: (A | B | DPAD_UP | X) as u16, left_trigger: 9, thumb_lx: 1000, ..Default::default() };
        assert_eq!(apply(PadUse::Title, pad), pad);
        assert_eq!(apply(PadUse::Idle, pad), Gamepad::default());
        let open = apply(PadUse::Open(B | DPAD_UP), pad);
        assert_eq!((open.buttons, open.thumb_lx), ((A | X) as u16, 1000), "the menu's buttons taken, the stick kept");
        assert_eq!(apply(PadUse::Strip(B), pad).buttons, (A | DPAD_UP | X) as u16);
        assert_eq!(apply(PadUse::Strip(B), pad).thumb_lx, 1000);
        assert_eq!(apply(PadUse::Adjust { strip: A, add: LEFT_THUMB }, pad).buttons, (B | DPAD_UP | X | LEFT_THUMB) as u16);
        assert_eq!(std::mem::size_of::<State>(), 16);
    }

    /// The real XInputGetState detoured in the test process: a call goes through the detour and gives XInput's answer.
    #[test]
    fn xinput_answers_through_the_detour() {
        // Hooked directly: poll() would read LARP_MOD_MENU (set once per process) before the menu test sets it.
        {
            unsafe {
                let m = LoadLibraryW(w!("xinput1_4.dll")).unwrap();
                let f = GetProcAddress(m, s!("XInputGetState")).unwrap();
                crate::hook::install(f as usize, detour as GetStateFn as usize, &ORIGINAL).unwrap();
            }
        }
        unsafe {
            let m = GetModuleHandleW(w!("xinput1_4.dll")).unwrap();
            let f: GetStateFn = std::mem::transmute(GetProcAddress(m, s!("XInputGetState")).unwrap());
            let mut state = State::default();
            // Slot 3: no pad on a test machine most likely (ERROR_DEVICE_NOT_CONNECTED 1167), or one (0).
            let r = f(3, &mut state);
            assert!(r == 0 || r == 1167, "XInput's own answer: {r}");
        }
    }
}
