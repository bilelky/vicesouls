# vicesouls (universal)

GOJO SATORU's powers and models for the 1.0.2.1 Xbox build of the game under any larp-family emulator (Vodka first),
as a [VISE](https://github.com/letilav0/VISE) plugin instead of a patched emulator. Offline and single player only.

This is vicesouls itself: the launcher (`launcher/vicesouls.cs` of the repository) installs it beside the player's own
`vodka.exe` (a folder `vicesouls-universal\` with a copy of the exe and its D3D12 runtime, VISE and
`plugins\vicesouls.asi`) and plays from there with the mod's `LARP_MOD_*` variables. GOJO's model is drawn in the scene where the emulator upscales: at DLSS's
call (NVIDIA) or at FSR's (AMD's FidelityFX loader); with neither (the game's own upscaler) he is drawn over the
finished picture at present, as the patched builds do, without the game's walls hiding him.

## State (11/12/2026)

| Step | What | State |
|------|------|-------|
| U1 | probe: tick, natives, bones, camera, DLLs loaded | built, fake-host tested |
| U2 | NGX `EvaluateFeature` detoured, a box drawn in the scene, hidden by the game's depth | in-game seen 11/12 (box above Jason); now only with `VICESOULS_TEST_CUBE=1` |
| U3 | GOJO SATORU: game logic (the mod's `modgame.rs` and menu crate), model in the scene, menu at DXGI Present, sounds | seen working in game 11/12 (official Vodka 7c48fd8: model, looks, 15 techniques, menu; the player: "tout est bon"). XInput pad on the menu added after (tested off game); SDL pads not yet |
| U4 | everything else of the patched mod | to do |

See `docs/UNIVERSAL.md` for how it works and what it depends on.

## Build and test

```powershell
cargo build --release                                     # target\release\vicesouls.dll -> plugins\vicesouls.asi
cargo test -p vicesouls --lib                             # hook, NGX maps, GPU draws: box, GOJO (real model), menu through Present; XInput through its detour
# GOJO's draw test needs the model: $env:VICESOULS_TEST_MODEL='<package>\characters\gojo\models\gojo.vmdl'
cargo run --release -p hosttest -- target\release\vicesouls.dll   # a fake VISE host: init, 130 ticks, shutdown
```

Never run cargo while the game is running.

The plugin builds the mod's own game code and model code (`modgame.rs`, `larp-modmenu`, `skinned.rs`,
`host/modmenu.rs`, the shader of `inscene.rs`) unchanged from the mod's source, the `vodka` branch of
bilelky/gojo-modmenu-vi, expected in a folder `vodka` here (a checkout or a link; ignored by git):

```powershell
git clone -b vodka https://github.com/bilelky/gojo-modmenu-vi vodka
```

Its settings are the `LARP_MOD_*` variables the launcher passes (else `plugins\vicesouls.env` beside the plugin).

License: GPL-3.0-or-later. VISE is MIT (its licence beside its files).
