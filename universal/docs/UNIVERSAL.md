# How vicesouls runs under any larp-family emulator

## Loading

VISE's `xinput1_4.dll` proxy (beside the emulator's exe; the emulator imports xinput1_4) loads `vise_core.dll`, which
loads `plugins\*.asi`: `vicesouls.asi` is this crate's DLL. VISE is built from source (letilav0/VISE 26157f7, MSVC,
`-DVISE_BUILD_ADAPTERS=ON -DVISE_BUILD_CORE=ON -DVISE_ENABLE_IMGUI_OVERLAY=OFF`: no menu of its own, so F4 stays ours, and
nothing downloaded at build time). Beside the exe: `xinput1_4.dll`, `vise_core.dll`, `vise.ini`,
`profiles\1.0.2.1.json`, `profiles\natives.1.0.2.1.json`, `plugins\vicesouls.asi`. Logs: `vise.log` beside the exe,
`plugins\vicesouls.log` beside the plugin.

## What comes from where

| Need | Source | Depends on |
|------|--------|------------|
| a tick on the game's script thread | VISE `register_tick` | VISE ABI 1.x |
| natives (player, bones, camera, near/far clip) | VISE `invoke_native` (hash -> handler of the game's build) | the game's build (1.0.2.1) |
| drawing in the scene | detour of `_nvngx.dll!NVSDK_NGX_D3D12_EvaluateFeature` (`ngx.rs`, `hook.rs`) | NGX's public ABI |
| picture, depth, jitter, render size, exposure | NGX's parameter map: `Color`, `Depth`, `Jitter.Offset.X/Y`, `DLSS.Render.Subrect.Dimensions.*`, `DLSS.Pre.Exposure` | NGX's public ABI |
| the picture's layout before the upscaler | GENERIC_READ (enhanced barriers), seen in Vodka's own logs | larp family (Vodka); a legacy-state emulator (Darner) would need another barrier |
| the emulator's state after our draw | the emulator re-sets heaps, root signatures and pipeline after NGX (Vodka `after_foreign`) | any emulator calling NGX (NGX changes that state itself) |

Nothing reads or patches the emulator's own code: a new Vodka build changes nothing here as long as it keeps calling
NGX and keeps the picture in a readable layout.

## The detour

`hook::install` decodes the export's first instructions (iced-x86), follows a leading jump, re-encodes them into a
trampoline near the target, stores the trampoline (the original function) and only then writes a 14-byte absolute
jump over the export, with every other thread of the process suspended (none may be inside those bytes: else nothing
is written and it is tried again on a later tick, 20 tries at most). Installed from the tick once `_nvngx.dll` is in
the process (the emulator loads it when DLSS starts). Every entry the game calls catches panics.

## The draw (`render.rs`)

Before NGX's own commands, on the list it is given: the picture to RENDER_TARGET, the depth read as a shader resource
(the layout NGX reads it in allows it: no barrier on it), boxes drawn with the game's projection (reversed depth from
GET_FINAL_RENDERED_CAM_NEAR_CLIP/FAR_CLIP), the game's jitter added, the picture's pre-exposure applied, a pixel
discarded where the game's depth is nearer; the picture back to GENERIC_READ. Not yet: motion vectors for our pixels
(DLSS may smear the box while moving), the scene a frame late when the camera turns (the tick and the render thread
are not matched by frame yet; Vodka's in-scene renderer matches them by the jitter, to port in U3).

## Tests

`cargo test -p vicesouls --lib`: the detour on a local function with threads suspended; the projection; NGX's
parameter maps in both overload orders (a fake map); a real D3D12 draw on the card with the most memory (a 64x64
picture in GENERIC_READ, its depth nearest on the left half: the box shows only on the right half, read back).
`hosttest`: the plugin under a fake VISE host.

## U3: GOJO SATORU in the plugin (11/12/2026)

- **Game logic**: `modgame.rs` of the Vodka worktree is compiled into the plugin as is (`#[path]`), with the menu crate
  `larp-modmenu`. What it asked of the emulator: `runtime::main_image()` (the game image, found by its COFF stamp
  0x6AF783D4 and size, `runtime.rs`), `tracing` (sent to `vicesouls.log`), the key thread (`game.rs`, the emulator's
  `watch_mod_menu_keys`), and its tick (VISE's script-thread tick). Settings from `plugins\vicesouls.env`.
- **Model in the scene** (`gojo.rs`): the emulator's `inscene.rs` carried to the upscaler's call. Same shader (taken
  from `inscene.rs` at build time and patched by `build.rs`: the game's depth as `t2`, the pixel dropped where it is
  nearer), same model code (`skinned.rs`, as is, over a small `host.rs`), same constants and draws. Differences: the
  picture and the motion vectors moved GENERIC_READ -> RENDER_TARGET -> GENERIC_READ (enhanced barriers); a D32 depth
  of the plugin's own (reversed, cleared to 0 each upscaling) for the model's own parts; the scene chosen by
  `scene::peek(jitter)` at draw time; far plane 10 km. GPU test: the real `gojo.vmdl` drawn into a 128 x 128 picture
  whose right half is nearer: left half shows (252 pixels, motion vectors written), right half hidden.
- **Menu** (`present.rs`): the emulator's `host/modmenu.rs` as is (box of dot letters, crosshair). DXGI's Present and
  D3D12's `ExecuteCommandLists` detoured (addresses read off a swap chain and queue of our own on a hidden window). A
  D3D12 swap chain does not give its queue (`GetDevice` -> E_NOINTERFACE, seen in the test), so each thread's last
  direct queue is kept and the menu is copied on it before Present, PRESENT -> COPY_DEST -> PRESENT. Nothing recorded
  while the menu is closed and the crosshair not wanted. GPU test: hooked Present on a 1280 x 720 swap chain, box read
  back (53 392 pixels).
- **Pad** (`pad.rs`): `XInputGetState` detoured; each pad read goes through `larp_modmenu::pad` as in the emulator's
  `menu_pad` (L3 + R3 opens, nothing reaches the game while open, GOJO's melee button and NO-CLIP's sticks). Pads read
  through SDL (DualSense with SDL3.dll) not yet. The keys reach the game while the menu is open: the patched emulator
  does the same (it filters only the pad). The menu's FPS line counts presents only.
- **In game, 11/12** (official Vodka, before the pad): NGX and Present hooked on the first try, model loaded (18 497 vertices), drawn in 6 668
  pictures, looks 0 -> 1 -> 2 -> 3, 15 techniques (violet, rouge and its forms, bleu, territory, teleport) with their
  lines, menu and crosshair on about 13 500 presents, no error, about 28 fps median. The player: "tout est bon".
- **Test folder**: the official Vodka 7c48fd8 built without the mod's code, VISE, `plugins\vicesouls.asi` and `.env`.
- **Through the launcher, 11/12** (a universal package, its `--play`, an official Vodka
  folder's `vicesouls-universal\`): settings from the launcher's
  variables (no `.env`), NGX, Present and XInput hooked on the first try (XInput read 39 379 times), GOJO drawn in 8 062
  pictures, menu on 16 105 presents, techniques (violet, rouge and its forms, bleu and its forms, territory), no error.
  The player: "CA MARCHE".

## GOJO without DLSS (11/12/2026)

Three ways, picked per picture:

- **DLSS** (`ngx.rs`): `NVSDK_NGX_D3D12_EvaluateFeature` detoured, the model drawn into the colour before DLSS.
- **FSR** (`fsr.rs`): the emulator answers the game's FidelityFX upscaler with AMD's runtime by calling
  `ffxDispatch` of `amd_fidelityfx_loader_dx12.dll` (loaded from `LARP_FSR_PATH`) with the game's
  `ffxDispatchDescUpscale`, its command list and textures replaced by the host's. That export is detoured: on an
  upscale description (type `0x00010001`) the colour, depth and motion vectors (resources 0, 1, 2), the render size
  and the jitter go to the same `gojo::draw`. The textures are the ones the DLSS path gets, in the same layouts (both
  paths answer the same game barriers: GENERIC_READ on the host).
- **Over the picture** (`present.rs`): when neither upscaler drew the model within half a second
  (`gojo::drew_lately`), the present draws it over the finished back buffer with the patched emulator's own code
  (`menu::draw_models`, `skinned.rs`, `models.rs` included as-is), before the menu. No game depth there: walls do not
  hide him, as in the patched builds without DLSS.

Tests on the card (58, five runs in a row): an FSR upscale description with a picture, depth and motion vectors in
GENERIC_READ gets the model drawn on its list (506 pixels in 128 x 128, 482 motion pixels); `menu::draw_models` draws
it over a typed picture through the host shim (506 pixels); the detoured present on a 1280 x 720 R10G10B10A2 swap
chain with the models on draws it and the menu (53 392 box pixels, device intact); a function of `ffxDispatch`'s
signature, detoured, passes its arguments and answer through. The fake VISE host loads the release DLL and ticks it.
Not yet seen in game: neither the FSR path (the FidelityFX runtime is not installed on the test PC) nor the
over-picture path.

## The bodies in the game's depth (28/12/2026)

`deep.rs`: after the bodies are drawn with a depth of their own, that depth is laid into the game's (greater wins, reversed depth), taken
from GENERIC_READ to DEPTH_STENCIL_WRITE and back. DLSS, FSR and frame generation read it after us. The layout is assumed, as the
picture's is; `the_body_is_told_to_the_games_depth` starts from GENERIC_READ, DIRECT_QUEUE_GENERIC_READ and SHADER_RESOURCE and finds
the same result on an NVIDIA card. `build.rs` `JUST_UNDER`: what is at most 20 cm under a flat surface, low on a character, is drawn
all the same. `VICESOULS_DEPTH=0` turns both off.

## Shadows and lamps (28/12/2026)

`shade.rs`: each body is drawn from the title's sun (`Scene.sun`) into a map, and the picture is darkened where the ground or a body lies
behind it. `lamps.rs`: the hot squares of the effects are gathered into at most eight lamps, and the picture is multiplied by their light
where a surface stands. `the_ground_takes_his_shadow_and_the_light_of_the_effects` checks both (it needs `VICESOULS_TEST_MODEL`).
About 0.2 ms at most on the card. `VICESOULS_SHADOW=0` and `VICESOULS_LIGHT=0` turn them off. Not yet seen in the game.
