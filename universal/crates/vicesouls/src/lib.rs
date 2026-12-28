//! vicesouls: anime characters' powers and models (GOJO SATORU first) for the 1.0.2.1 Xbox build of the game under any
//! larp-family emulator (Vodka, larp, CNF-Larp, Darner...), offline and single player only.
//!
//! Loaded as a VISE plugin (`plugins\vicesouls.asi`): VISE puts it in the emulator's process and calls its tick on the
//! game's script thread, where natives are called (`invoke_native`). Nothing here depends on the emulator's version,
//! only on the game's build: see docs/UNIVERSAL.md.
//!
//! Step U1 (`probe`): once a second `vicesouls.log` (beside the plugin) gets the player's position, three of its bones,
//! the rendered camera, the tick rate and cost, and which graphics and upscaling DLLs the emulator has loaded.
//! Step U2 (`ngx`, `render`, `scene`): NGX's evaluation is detoured and a box is drawn in the game's scene above the
//! player's head, hidden by what stands in front of it.

mod combat;
mod game;
mod gojo;
mod hook;
mod host;
mod hostmem;
mod hud;
mod log;
mod natives;

mod deep;
mod fsr;
mod ngx;
mod pad;
mod present;
mod probe;
mod render;
mod runtime;
mod scene;
mod lamps;
mod shade;
#[cfg(test)]
mod testgpu;
mod vise;

/// The patched-emulator mod's game adapter, shared as is with the Vodka worktree (U3, `game.rs`).
#[path = "../../../vodka/crates/larp-hle/src/modgame.rs"]
#[allow(warnings, clippy::all)]
mod modgame;

/// The layered effects' drawing, shared as is (12/12, `gojo.rs`).
#[path = "../../../vodka/crates/larp-gpu/src/cards.rs"]
#[allow(dead_code)]
mod cards;

/// The models with a motion of their own (DRAGON FIST's dragon), shared as is.
#[path = "../../../vodka/crates/larp-gpu/src/morphs.rs"]
#[allow(dead_code)]
mod morphs;

/// The patched-emulator mod's model code (.vmdl, skinning), shared as is (U3, `gojo.rs`).
#[path = "../../../vodka/crates/larp-gpu/src/skinned.rs"]
#[allow(warnings, clippy::all)]
mod skinned;

/// The patched-emulator mod's cubes over the picture (used by `menu::draw_models` when there is no model), as is.
#[path = "../../../vodka/crates/larp-gpu/src/models.rs"]
#[allow(warnings, clippy::all)]
mod models;

/// The patched-emulator mod's menu drawer (box of dot letters, crosshair), shared as is (U3, `present.rs`).
#[path = "../../../vodka/crates/larp-gpu/src/host/modmenu.rs"]
#[allow(warnings, clippy::all)]
mod menu;

/// What the menu drawer asks of the emulator's other modules, as the plugin has it.
mod inscene {
    pub(crate) fn warm() {
        crate::gojo::warm();
    }
    /// The model was drawn in the scene lately (at the upscaler's call, `crate::gojo`): then not over the picture.
    pub(crate) fn drew_lately() -> bool {
        crate::gojo::drew_lately()
    }
}
mod dlssfg {
    /// Frame generation's pictures are not counted by the plugin.
    pub(crate) fn generated_each() -> u32 {
        0
    }
}

use core::ffi::c_void;
use std::sync::OnceLock;

/// The host table VISE gave at init; it outlives the plugin (VISE keeps it until after shutdown).
struct Host(&'static vise::HostApi);
// SAFETY: VISE's table is immutable and its functions are thread-safe by its ABI (docs/abi.md).
unsafe impl Send for Host {}
unsafe impl Sync for Host {}

static HOST: OnceLock<Host> = OnceLock::new();

pub(crate) fn host() -> Option<&'static vise::HostApi> {
    HOST.get().map(|h| h.0)
}

/// VISE's entry point: checks the host, registers the tick, fills the plugin's name.
///
/// # Safety
/// Called by VISE with its own host table and an info struct to fill, as its ABI says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vise_plugin_init(host: *const vise::HostApi, info: *mut vise::PluginInfo) -> vise::Status {
    if host.is_null() || info.is_null() {
        return vise::ERR_ABI_MISMATCH;
    }
    // SAFETY: both checked non-null; VISE keeps the host table alive while the plugin is loaded.
    let (host, info) = unsafe { (&*host, &mut *info) };
    *info = vise::PluginInfo {
        size: core::mem::size_of::<vise::PluginInfo>() as u32,
        abi_major: vise::ABI_MAJOR,
        abi_minor: vise::ABI_MINOR,
        name: vise::StrView::of("vicesouls"),
        version: vise::StrView::of(env!("CARGO_PKG_VERSION")),
        author: vise::StrView::of("vicesouls"),
    };
    if !vise::compatible(host) {
        return vise::ERR_ABI_MISMATCH;
    }
    let _ = HOST.set(Host(host));
    log::line(&format!("vicesouls {} loaded; host ABI {}.{}", env!("CARGO_PKG_VERSION"), host.abi_major, host.abi_minor));
    let mut handle = vise::Handle::default();
    // SAFETY: the host's own function, its context, a tick of ours that lives as long as the module.
    let status = unsafe { (host.register_tick)(host.ctx, tick, core::ptr::null_mut(), &mut handle) };
    log::line(&format!("tick registered: status {status}, handle {}", handle.id));
    probe::at_init();
    game::start();
    status
}

/// Called once by VISE before the module goes.
///
/// # Safety
/// Called by VISE with the host table given at init.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vise_plugin_shutdown(_host: *const vise::HostApi) {
    combat::stop();
    log::line("vicesouls shut down");
}

/// VISE's tick, on the game's script thread.
unsafe extern "C" fn tick(_user: *mut c_void, dt: f64) {
    // A panic never reaches the game's thread.
    let _ = std::panic::catch_unwind(|| {
        probe::tick(dt);
        ngx::poll();
        fsr::poll();
        game::tick();
    });
}
