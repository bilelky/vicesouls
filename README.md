# vicesouls — play as anime characters (GOJO SATORU first)

A mod for the Xbox Series build (1.0.2.1) of the game running on PC through **Vodka** (also for **larp** players) or
**Darner**. Single player and offline only: no multiplayer, no online service, no protection bypass. Saves are never
modified, and everything is temporary (RESET ALL turns it all off).

## What it is

The mod lives inside the emulator, so it is not a file you drop in a `mods` folder: each release ships a **vicesouls build**
of the emulator plus a **launcher** that sets it up for you. Your own emulator exe is never replaced: the launcher puts
the vicesouls build beside it (`vodka-vicesouls.exe` or `darner-vicesouls.exe`) and starts that one, with your emulator's own settings,
runtimes and saves.

| Emulator | Release file | Built on | Source branch |
|---|---|---|---|
| Vodka | `vicesouls-vodka-v0.4.15.zip` | Vodka v0.4.15 (skuza-oss/vodka 7c48fd8) | [`vodka`](../../tree/vodka) |
| Darner | `vicesouls-darner-v2026.12.04.01.zip` | Darner v2026.12.04.01 | [`darner`](../../tree/darner) |
| larp | use Vodka: Vodka is larp renamed (same `LARP_*` settings, same saves) | — | [`vodka`](../../tree/vodka) |

## Install and play

1. Install the emulator normally (Vodka **v0.4.15** with its components — D3D12, DLSS… — or Darner
   **v2026.12.04.01**) and check that it runs the game.
2. Extract the release zip **anywhere** (for example `D:\vicesouls`) and double-click **`vicesouls.exe`**.
3. Click **INSTALL**. The launcher finds by itself, with a progress bar showing each step:
   - your emulator's folder (from its launcher's settings, else a look through your folders and drives, USB disks
     included, four folders deep, a minute and a half at most);
   - the game (`game_scarlett_master.exe`);
   - your saves (the progression written last; backups and a new game started by mistake are left aside) and your
     shader cache (the fullest one), so you keep your
     game and **nothing is compiled again** — GOJO's model, sounds and effects need no shader compile.
   It asks you only for what it cannot find, and tells you if something of the emulator is missing.
4. Click **PLAY**. Next time the button is PLAY straight away.

**Options** changes GOJO's look at the start, Series X or S, and any folder INSTALL picked. On Vodka with an NVIDIA card,
the first install asks once for administrator rights: Vodka stores NVIDIA's shader heap setting per program name, so
`vodka-vicesouls.exe` needs its own entry (the same step Vodka's launcher does for `vodka.exe`).

To undo everything: **Uninstall** in the launcher, then delete the folder you extracted.

### Universal mode (preview)

A package that carries `builds\universal\` plays with **your own Vodka**, as released (any version VISE and the plugin
know the game under), instead of the vicesouls build: the mod is then a plugin loaded by
[VISE](https://github.com/letilav0/VISE) (MIT). INSTALL makes a folder `vicesouls-universal\` beside your `vodka.exe`
with a copy of it and of its `D3D12\` runtime, VISE's loader (`xinput1_4.dll`, `vise_core.dll`, `vise.ini`,
`profiles\`) and `plugins\vicesouls.asi`; your Vodka folder and exe are not changed otherwise, and starting
`vodka.exe` from there loads nothing of the mod. PLAY starts the copy with the same settings (saves, shader cache,
Vodka's launch options). When the package carries both ways, **Options** has a box to choose the universal one. A
patched build (`vodka-vicesouls.exe` copied over `vodka.exe`) is refused: the mod would run twice. Uninstall deletes the
folder. Tested on Vodka 7c48fd8 (v0.4.15 sources) with the game 1.0.2.1; pads read through SDL (DualSense) do not drive
the menu yet.

## In game

- **F4** (or **L3 + R3** on a controller) opens and closes the menu: arrows, Enter, Backspace, Esc.
- **GOJO SATORU > SKIN GOJO** turns GOJO on: his model, a small white dot crosshair at the centre of the screen (where
  the techniques go), and the keys below.

| Key | Alone | Shift + | Ctrl + |
|---|---|---|---|
| **W** | BLUE (pulls everything in) | QUICK BLUE | MAX BLUE |
| **X** | RED (pushes everything away, finger gun) | RED PISTOL | RED SMASH (Ctrl+Shift+X: MAX RED) |
| **C** | HOLLOW PURPLE (wipes everything out) | DOMAIN EXPANSION | 0.2-SECOND DOMAIN |
| **V** | TELEPORT | TAUNT | TAKE-DOWN |
| **F2** | INFINITY (force field) | WALK ON WATER | — |

The menu's own labels are in French (BLEU, ROUGE, VIOLET…); [docs/FEATURES.md](docs/FEATURES.md) lists them with their
meaning. The GOJO SATORU page also has GOD MODE, NO RAGDOLL and RESET ALL.

## What is in the package

- `vicesouls.exe` — the launcher (its source: [launcher/vicesouls.cs](launcher/vicesouls.cs));
- `builds\vodka\vodka-vicesouls.exe` or `builds\darner\darner-vicesouls.exe` — the vicesouls build (Vodka's also
  carries `builds\vodka\shader-replace\`, Vodka v0.4.15's replacement shaders);
- `builds\universal\` (universal packages) — VISE (MIT, its licence `VISE-LICENSE.txt`) and the vicesouls plugin
  `plugins\vicesouls.asi`;
- `characters\gojo\models\` — GOJO's four looks: `gojo.vmdl` (blindfold, the default), `gojo-yeux.vmdl` (eyes),
  `gojo-realiste.vmdl` (realistic), `gojo-tshirt.vmdl` (T-shirt). **VISAGE GOJO** in the menu switches between them.
  The `.png` files are previews. To make your own: [docs/MODEL.md](docs/MODEL.md);
- `data\weapons.tsv` — the game's weapon list: the DOMAIN EXPANSION ends on a shotgun head burst, its shotgun taken
  from there;
- `characters\gojo\sounds\` — one sound per technique, the voice lines in `repliques\`, and `temps.txt`, which syncs the
  gestures with the sounds: [docs/SOUNDS.md](docs/SOUNDS.md).

If a file is missing, only what depends on it is turned off (no model: the powers still work; no sounds: silent).

## Red smoke on Vodka (a Vodka bug, not the mod)

On Vodka (since 0.4.13, still there in 0.5.1), gun and explosion smoke turns **red at night and indoors**. This is
skuza-oss/vodka#106, reported by players without this mod. Darner does not have it.

## Building it yourself

```powershell
git clone -b vodka https://github.com/bilelky/gojo-modmenu-vi
cd gojo-modmenu-vi
$env:RUSTFLAGS='-C target-cpu=x86-64-v3'
cargo build --release --locked -p larp          # target\release\vodka.exe, rename it vodka-vicesouls.exe
```

For Darner: `git clone -b darner …`, then `cargo build --profile release -p darner`. The mod's code is in
`crates/*-modmenu`, `crates/*-hle/src/modgame.rs` and `crates/*-gpu/src/{host/modmenu,models,skinned,inscene,preview}.rs`;
its hooks into the emulator are marked `LOCAL`. The whole mod as a diff: [patches/](patches/README.md).

The universal plugin (`universal/`, see [universal/README.md](universal/README.md)) builds from the `vodka` branch
checked out inside it:

```powershell
cd universal
git clone -b vodka https://github.com/bilelky/gojo-modmenu-vi vodka
cargo build --release      # target\release\vicesouls.dll -> builds\universal\plugins\vicesouls.asi
```

VISE itself: https://github.com/letilav0/VISE at 26157f7, CMake with `-DVISE_BUILD_ADAPTERS=ON -DVISE_BUILD_CORE=ON
-DVISE_ENABLE_IMGUI_OVERLAY=OFF` (`xinput1_4.dll` and `vise_core.dll`).

The launcher builds with the C# compiler every Windows has:

```powershell
C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe /optimize+ /reference:System.Web.Extensions.dll /out:vicesouls.exe launcher\vicesouls.cs
```

The menu's other pages (player, vehicles, weapons, teleport, world…) are still in the code for development, hidden
unless `LARP_MOD_MENU_FULL=1` (Vodka) or `DARNER_MOD_MENU_FULL=1` (Darner) is set.

## License and credits

GPL-3.0-or-later, like Vodka, larp and Darner, which this code derives from (see [LICENSE](LICENSE) and
[NOTICE.md](NOTICE.md)). This repository and its releases contain no game file and no proprietary SDK binary. The
models and sounds in `characters\` belong to their authors and are not covered by the GPL.
