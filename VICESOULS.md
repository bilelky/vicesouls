# vicesouls: Darner v2026.12.04.01 branch

Darner v2026.12.04.01 with the vicesouls mod menu built in (offline, single-player: GOJO SATORU's powers, model and sounds). Install, keys,
launcher, models and sounds: the `main` branch of this repository (README, `characters\` and `data\`).

The mod is the only commit on top of Darner v2026.12.04.01. Its code: `crates/*-modmenu`, `crates/*-hle/src/modgame.rs`,
`crates/*-gpu/src/{host/modmenu,models,skinned,inscene,preview}.rs`; its hooks into the emulator are marked `LOCAL`.
The F4 menu shows GOJO SATORU alone; the development pages come back with `DARNER_MOD_MENU_FULL=1`.

```powershell

cargo build --profile release -p darner   # target\release\darner.exe (the release ships it as darner-vicesouls.exe)
```
GPL-3.0-or-later, like the emulator.
