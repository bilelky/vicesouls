# vicesouls: Vodka v0.4.15 branch

Vodka v0.4.15 with the vicesouls mod menu built in (offline, single-player: GOJO SATORU's powers, model and sounds). Install, keys,
launcher, models and sounds: the `main` branch of this repository (README, `characters\` and `data\`).

The mod is the only commit on top of Vodka v0.4.15. Its code: `crates/*-modmenu`, `crates/*-hle/src/modgame.rs`,
`crates/*-gpu/src/{host/modmenu,models,skinned,inscene,preview}.rs`; its hooks into the emulator are marked `LOCAL`.
The F4 menu shows GOJO SATORU alone; the development pages come back with `LARP_MOD_MENU_FULL=1`.

```powershell
$env:RUSTFLAGS='-C target-cpu=x86-64-v3'
cargo build --release --locked -p larp     # target\release\vodka.exe (the release ships it as vodka-vicesouls.exe)
```
GPL-3.0-or-later, like the emulator.
