# vicesouls: play as anime characters (GOJO SATORU, RYOMEN SUKUNA)

**vicesouls** turns the player into **GOJO SATORU** or **RYOMEN SUKUNA** in the Xbox Series build (1.0.2.1) of the game running on PC through
**Vodka** or **larp**: their models in the scene, their techniques with their sounds and voice lines, and a small menu to drive them.

It is **universal**: the mod is a plugin loaded by [VISE](https://github.com/letilav0/VISE) beside **your own Vodka** (or
larp, which Vodka derives from), as released. No patched emulator, nothing of yours replaced. Single player and offline only: no multiplayer, no online
service, no protection bypass. Saves are never modified, and everything is temporary (RESET ALL turns it all off).

## What you need

| | |
|---|---|
| The game | the Xbox Series build **1.0.2.1** (the mod looks for it at start; with another version it stays off) |
| The emulator | **Vodka**, or **larp** (Vodka is larp renamed and extended: same `LARP_*` settings, same saves, the launcher takes `larp.exe` too), with its components (D3D12, DLSS…), already running the game. Tested on Vodka v0.4.15; larp not tested yet |
| GOJO's model | any card. With **DLSS** (NVIDIA) or **FSR** (AMD) on in Vodka he is drawn in the scene, hidden behind walls and cars. With no upscaler he is drawn over the finished picture: always visible, walls do not hide him |
| Controls | keyboard, or an Xbox (XInput) controller for the menu. A DualSense read through SDL plays the game but does not drive the menu yet |

## Install and play

1. Download **`vicesouls-universal-v1.6.3.zip`** from [Releases](../../releases) and extract it **anywhere** (for
   example `D:\vicesouls`).
2. Double-click **`vicesouls.exe`**, then click **INSTALL**. The launcher finds by itself, with a progress bar:
   - your Vodka folder (from its launcher's settings, else a look through your folders and drives, USB disks included);
   - the game (`game_scarlett_master.exe`);
   - your saves (the progression written last) and your shader cache (the fullest one), so you keep your game and
     **nothing is compiled again**.

   It asks only for what it cannot find, and tells you if something of Vodka is missing.
3. Click **PLAY**. Next time the button is PLAY straight away.

**Options** changes GOJO's look at the start, Series X or S, the resolution, and any folder INSTALL picked. With an
NVIDIA card the first install may ask once for administrator rights: Vodka stores NVIDIA's shader heap setting per
program, the same step Vodka's own launcher does.

To undo everything: **Uninstall** in the launcher, then delete the folder you extracted.

### Updates (from v1.5.0)

When the launcher opens, it asks GitHub for the latest vicesouls release (one request; nothing about you is sent).
If it is newer, a banner says so at the top: **UPDATE** downloads it, checks it against the release's
`SHA256SUMS.txt` and installs it over the folder, keeping your `vicesouls.ini` and any file of your own, then the
launcher starts again (PLAY copies the new plugin). Clicking the banner's text opens the release page. To never check:
`update_check=0` in `vicesouls.ini`. Versions before v1.5.0 have no banner: download v1.5.0 once by hand.

### What INSTALL changes on your PC

Only one new folder, **`vicesouls-universal\`**, beside your `vodka.exe` (or `larp.exe`):

- a copy of your emulator's exe and of its `D3D12\` runtime (the copy finds it beside itself);
- VISE's loader and core (`xinput1_4.dll`, `vise_core.dll`, `vise.ini`, `profiles\`);
- the plugin, `plugins\vicesouls.asi`, and its settings `plugins\vicesouls.env` (GOJO's look and the package's files,
  written again at each PLAY).

Your emulator's folder and exe are not changed otherwise: starting it as usual loads nothing of the mod. PLAY starts
the copy with your Vodka settings (saves, shader cache, launch options, key bindings). When you update the emulator, the
button shows INSTALL again and copies the new exe. A Vodka already patched with an older vicesouls build is refused (the mod
would run twice). Uninstall deletes the folder.

## In game

- **F4** (or **L3 + R3** on an Xbox controller) opens and closes the menu: arrows, Enter, Backspace, Esc (D-pad, A, B
  on the controller). With the menu open, the sticks and triggers still move the character.
- **GOJO SATORU > SKIN GOJO** turns GOJO on: his model, a small white dot crosshair at the centre of the screen (where
  the techniques go), and the keys below.
- **KEYS**, on each character's page, changes them: Enter on a power, then press its new key (see
  [Change the keys](#change-the-keys)).

The first key is the one left of X on your keyboard: **Z** on QWERTY, **W** on AZERTY, **Y** on QWERTZ (it was W
everywhere before v1.6.3, which is walking forward on a QWERTY keyboard).

| Key | Alone | Shift + | Ctrl + |
|---|---|---|---|
| **Z** (left of X) | BLUE (pulls everything in) | QUICK BLUE | MAX BLUE |
| **X** | RED (pushes everything away, finger gun) | RED PISTOL | RED SMASH (Ctrl+Shift+X: MAX RED) |
| **C** | HOLLOW PURPLE (wipes everything out) | DOMAIN EXPANSION | 0.2-SECOND DOMAIN |
| **V** | TELEPORT | TAUNT | TAKE-DOWN |
| **F2** | INFINITY (force field) | WALK ON WATER | (none) |

On an Xbox controller, hold **RB** (or **LB + RB** for the stronger layer) and press:

| Button | RB | LB + RB |
|---|---|---|
| **X** | BLUE | MAX BLUE |
| **B** | RED | MAX RED |
| **Y** | HOLLOW PURPLE | DOMAIN EXPANSION |
| **A** | TAKE-DOWN | TAKE-DOWN |
| **Up** | TELEPORT | 0.2-SECOND DOMAIN |
| **Left** | QUICK BLUE | (free) |
| **Right** | RED PISTOL | RED SMASH |
| **Down** | TAUNT | (free) |

INFINITY and WALK ON WATER stay on the keyboard (F2, Shift+F2) and in the menu. The GOJO SATORU page lists every
technique with its key and its controller buttons.

**GOJO LOOK** in the menu switches between his four looks; [docs/FEATURES.md](docs/FEATURES.md) lists every item. The
GOJO SATORU page also has GOD MODE, NO RAGDOLL and RESET ALL.

### RYOMEN SUKUNA (v1.6.0)

**SUKUNA > SKIN SUKUNA** turns SUKUNA on (**SUKUNA LOOK**: uniform, shirt torn, Megumi black or white, kimono).

| Key | Alone | Shift + | Ctrl + | Ctrl + Shift + |
|---|---|---|---|---|
| **Z** (left of X) | DISMANTLE | DASH CLEAVE | DISMANTLE, WIDE | MAHORAGA (buggy for now) |
| **X** | CLEAVE | GROUND STOMP | GROUND SLAM | (none) |
| **C** | FLAME ARROW | MALEVOLENT SHRINE | SHRINE, OPEN | WHEEL |
| **V** | TELEPORT | LAUGH | BLACK FLASH | COMBO |

On an Xbox controller: RB (or LB + RB) with the face buttons and the D-pad, as GOJO; the SUKUNA page of the menu lists
every technique with its key and its buttons. A domain's key pressed again closes it. His effects take about 400 MB
of RAM once his first technique is used.

### Change the keys

Open the menu (F4), the character's page, then **KEYS**. Each character has his own.

- Enter on a power, then press its new key, alone or with Shift and Ctrl. A to Z, 0 to 9, F1 to F24 (except F4 and F10),
  the numeric keypad, Space, Tab, punctuation and the mouse's middle and side buttons can be used.
- Delete instead of a key leaves the power without one; Esc cancels.
- Moving a power from a key alone to another one takes along what the old key did with Shift and Ctrl. To move only one of
  those, choose its own line.
- A key another power has is exchanged with it, so two powers never share one.
- **DEFAULT KEYS** puts that character's first keys back.

They are saved at once in `vicesouls-keys.toml` beside `vicesouls.exe`, and kept by the updates. The controller's buttons
are not changed there.

## What is in the package

- `vicesouls.exe`: the launcher ([launcher/vicesouls.cs](launcher/vicesouls.cs));
- `builds\universal\`: VISE (MIT, its licence `VISE-LICENSE.txt`) and the vicesouls plugin `plugins\vicesouls.asi`;
- `characters\gojo\models\`: GOJO's four looks: `gojo.vmdl` (blindfold, the default), `gojo-yeux.vmdl` (eyes),
  `gojo-realiste.vmdl` (realistic), `gojo-tshirt.vmdl` (T-shirt); their previews in `previews\`. To make your own:
  [docs/MODEL.md](docs/MODEL.md);
- `characters\gojo\sounds\`: one sound per technique, the voice lines in `repliques\`, and `temps.txt`, which syncs the
  gestures with the sounds: [docs/SOUNDS.md](docs/SOUNDS.md);
- `characters\sukuna\`: SUKUNA's looks (`models\`), animations (`anims\`, from the San Andreas Sukuna mod), effects
  (`fx\sprites.vspr`), shrine and props (`props\`) and sounds; only in the release zip (too big for the repository);
- `data\weapons.tsv`: the game's weapon list: the DOMAIN EXPANSION ends on a shotgun head burst, its shotgun taken
  from there.

If a file is missing, only what depends on it is turned off (no model: the powers still work; no sounds: silent).

## How it works

VISE loads the plugin into the emulator's process and ticks it on the game's script thread. The plugin:

- runs the mod's game logic (the techniques, the menu, the sounds) by calling the game's own functions, found in the
  1.0.2.1 executable;
- draws GOJO into the game's picture just before the upscaler (DLSS: NVIDIA's `EvaluateFeature`; FSR: AMD's
  `ffxDispatch`), under the game's depth so that its walls and cars hide him, and writes his motion vectors so that the
  upscaler keeps him sharp; with no upscaler, over the finished picture at present (no depth there);
- draws the menu and the crosshair on the finished picture, at the window's present;
- reads the Xbox controller for the menu (`XInputGetState`).

The details, and what was measured in game: [universal/docs/UNIVERSAL.md](universal/docs/UNIVERSAL.md).

## Building it yourself

The plugin (`universal/`, Rust) builds the mod's code from the [`vodka`](../../tree/vodka) branch checked out inside it:

```powershell
cd universal
git clone -b vodka https://github.com/bilelky/vicesouls vodka
cargo build --release      # target\release\vicesouls.dll -> builds\universal\plugins\vicesouls.asi
cargo test -p vicesouls --lib
```

VISE: https://github.com/letilav0/VISE at 26157f7, built with CMake and `-DVISE_BUILD_ADAPTERS=ON -DVISE_BUILD_CORE=ON
-DVISE_ENABLE_IMGUI_OVERLAY=OFF` (gives `xinput1_4.dll` and `vise_core.dll`).

The launcher builds with the C# compiler every Windows has:

```powershell
C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe /optimize+ /reference:System.Web.Extensions.dll /reference:System.IO.Compression.dll /reference:System.IO.Compression.FileSystem.dll /out:vicesouls.exe launcher\vicesouls.cs
```

For each release (so that the launcher's banner finds it): raise `Updater.Version` in the launcher to the release's
tag, and attach the universal zip named `vicesouls-universal-vX.Y.Z.zip` (one top folder of the same name) with a
`SHA256SUMS.txt` listing it (as `make-zip.py` writes them). Test without publishing: `vicesouls.exe --check-update
out.txt`, and `--apply-update out.txt` in a copy, with `VICESOULS_UPDATE_URL` pointing at a release description of
your own (`file:///...` links work).

The menu's other pages (player, vehicles, weapons, teleport, world…) are in the code for development, hidden unless
`LARP_MOD_MENU_FULL=1` is set.

## On Darner: the patched builds

The same mod also exists built into the emulator (release **v1.2.0**): `vicesouls-vodka-v0.4.15.zip` (Vodka, and larp
players) and `vicesouls-darner-v2026.12.04.01.zip` (Darner, which the universal plugin does not cover). Their source:
the [`vodka`](../../tree/vodka) and [`darner`](../../tree/darner) branches (the mod is in `crates/*-modmenu`,
`crates/*-hle/src/modgame.rs` and `crates/*-gpu/src/{host/modmenu,models,skinned,inscene,preview}.rs`, its hooks marked
`LOCAL`; the whole mod as a diff in [patches/](patches/README.md)). The same launcher sets them up.

## Red smoke on Vodka (a Vodka bug, not the mod)

On Vodka (since 0.4.13, still there in 0.5.1), gun and explosion smoke turns **red at night and indoors**. This is
skuza-oss/vodka#106, reported by players without this mod.

## License and credits

GPL-3.0-or-later, like Vodka and larp, which the mod's code derives from (see [LICENSE](LICENSE) and
[NOTICE.md](NOTICE.md)). VISE is MIT. This repository and its releases contain no game file and no proprietary SDK
binary. The models and sounds in `characters\` belong to their authors and are not covered by the GPL.

<img width="736" height="737" alt="image" src="https://github.com/user-attachments/assets/dff44245-ff17-4b41-be2a-b5a3e855eca3" />
