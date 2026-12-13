//! Step U3: the patched-emulator mod's game logic (`larp-hle/src/modgame.rs`, shared as is) run from the plugin.
//!
//! What the emulator gave it and the plugin gives it now:
//! - the game image's base (`crate::runtime::main_image`): found here by its PE headers (build 1.0.2.1's);
//! - its tick (the emulator's GameInput poll): VISE's tick, on the game's script thread;
//! - the menu's keys (a thread watching the keyboard while the game's window has the focus, as the emulator's did);
//! - its settings (`LARP_MOD_*` variables): from `vicesouls.env` beside the plugin (one `NAME=value` a line), which
//!   the launcher writes; a variable the process already has is kept.
//!   Logs (`tracing`) go to `vicesouls.log`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static STARTED: AtomicBool = AtomicBool::new(false);

/// Once, at init: settings, logging, the key watcher.
pub fn start() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let file = crate::log::own_dir().join("vicesouls.env");
    match std::fs::read_to_string(&file) {
        Ok(text) => {
            let mut n = 0;
            for (name, value) in parse_env(&text) {
                if std::env::var_os(&name).is_none() {
                    // SAFETY (edition 2024): set at init, before our threads read the environment.
                    unsafe { std::env::set_var(&name, &value) };
                    n += 1;
                }
            }
            crate::log::line(&format!("settings: {n} from {}", file.display()));
        }
        Err(_) => crate::log::line(&format!("settings: no {} (the mod menu stays off unless LARP_MOD_MENU=1 is set)", file.display())),
    }
    // The keys the player chose in the menu: the launcher's file, else one beside the plugin.
    if std::env::var_os("LARP_MOD_KEYS").is_none() {
        // SAFETY (edition 2024): as above.
        unsafe { std::env::set_var("LARP_MOD_KEYS", crate::log::own_dir().join("vicesouls-keys.toml")) };
    }
    let _ = tracing_subscriber::fmt()
        .with_writer(|| crate::log::Writer)
        .with_ansi(false)
        .with_target(false)
        .without_time()
        .with_max_level(tracing::Level::INFO)
        .try_init();
    crate::log::line(&format!("mod menu enabled: {}", larp_modmenu::enabled()));
    if larp_modmenu::enabled() {
        crate::combat::start();
    }
    watch_keys();
}

/// `NAME=value` lines; blank lines and `#` comments skipped; quotes round a value taken off.
pub fn parse_env(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().trim_matches('"').to_owned()))
        .filter(|(n, _)| !n.is_empty())
        .collect()
}

/// The game logic's tick (nothing runs while no function of the menu is on).
pub fn tick() {
    if larp_modmenu::enabled() {
        crate::modgame::tick();
        // The model's shaders and look, prepared off the render thread once wanted.
        crate::gojo::warm();
        crate::present::poll();
        crate::pad::poll();
    }
}

/// F4 opens the menu, Backspace, the arrows, Enter and Escape move in it, and the keys of the character worn
/// (`larp_modmenu::keys`, the player's choice) are sent with Shift and Ctrl when held (the emulator's `watch_mod_menu_keys`): one press per key down, every
/// 10 ms while the game's window has the focus.
fn watch_keys() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    if !larp_modmenu::enabled() {
        return;
    }
    let focused = || {
        let mut process = 0;
        // SAFETY: plain queries; a null window gives process 0.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
        process == std::process::id()
    };
    // SAFETY: a plain query.
    let down = |vk: u16| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
    let _ = std::thread::Builder::new().name("vicesouls keys".into()).spawn(move || {
        let mut keys = larp_modmenu::keys::Watch::default();
        loop {
            std::thread::sleep(Duration::from_millis(10));
            let ours = focused();
            // GOKU's FLIGHT (11/12): the moving keys held, read here as the game's own reading of the keyboard is not
            // ours in this mode.
            larp_modmenu::features::move_keys_in(|k| ours && down(u16::from(k)));
            for key in keys.look(ours, down) {
                larp_modmenu::key_event(key);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn env_lines_are_read_and_comments_skipped() {
        let v = super::parse_env("# x\nLARP_MOD_MENU=1\n\n LARP_MOD_MODELS = \"C:\\a b\\gojo.vmdl\" \nnot a line\n=bad\n");
        assert_eq!(v, vec![("LARP_MOD_MENU".into(), "1".into()), ("LARP_MOD_MODELS".into(), "C:\\a b\\gojo.vmdl".into())]);
    }
}
