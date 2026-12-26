# Vice Souls

**Vice Souls** is a mod menu and an anime combat engine for the Xbox Series build (1.0.2.1) of the game running on PC through
**Vodka** or **larp**. It draws a character of yours in place of the player's, in the scene, and gives him his moves: combos,
guard, flight, techniques, transformations, and fights against a computer opponent.

It is a plugin loaded by [VISE](https://github.com/letilav0/VISE) beside **your own emulator**, as released: nothing of yours
is replaced. Single player and offline only. No protection bypass. Saves are never modified, everything is temporary.

![The menu](docs/menu.png)

> **This package has no character inside.** It is the engine: launcher, plugin, combat runtime, menu. The models, animations,
> effects, sounds and lists of moves of the characters come from other works, and their right to be shared has not been
> established. An update keeps the characters you already have. See [Characters](docs/CHARACTERS.md).

## What you need

| | |
|---|---|
| The game | the Xbox Series build **1.0.2.1** (with another version the mod stays off) |
| The emulator | **Vodka** (tested on v0.5.5), already running the game. **larp** should work (Vodka derives from it), not tested |
| Upscaler | DLSS or FSR on: the character is in the scene, hidden behind walls. None: drawn over the picture, always visible |
| Controls | keyboard, or an Xbox (XInput) controller |

## Install and play

1. Download `vicesouls-universal-vX.Y.Z.zip` from [Releases](../../releases) and extract it anywhere.
2. Put the characters you have the right to use in `characters\<name>\`.
3. Double-click **`vicesouls.exe`**, then **INSTALL**. It finds your emulator, the game, your saves and your shader cache, and
   asks only for what it cannot find.
4. **PLAY**. In game, **F4** (or **L3 + R3**) opens the menu: CHARACTERS picks who you play.

**Updating:** the launcher says when a newer release exists (one request to GitHub, nothing about you is sent;
`update_check=0` in `vicesouls.ini` turns it off). Your settings, your keys and your characters are kept.

**Uninstalling:** **Uninstall** in the launcher, then delete the folder. INSTALL only made one folder, `vicesouls-universal\`,
beside your emulator, with a copy of its exe, VISE and the plugin. Starting your emulator as usual loads nothing of the mod.

## Read more

- [What the mod does](docs/FEATURES.md)
- [Characters and their files](docs/CHARACTERS.md)
- [Commands, keyboard and controller, and how to change the keys](docs/CONTROLS.md)
- [Something does not work, and known limits](docs/TROUBLESHOOTING.md)
- [Building it, and how it works](docs/BUILD.md)
- [Changes](docs/CHANGELOG.md)

## License and credits

GPL-3.0-or-later, like Vodka and larp, which the mod's code derives from ([LICENSE](LICENSE), [NOTICE.md](NOTICE.md)).

**If you reuse this code, credit it.** Any copy or modified version, renamed or not, must keep this line in its README and
its source, and say that it was modified and when ([NOTICE.md](NOTICE.md), GPL sections 5(a) and 7(b)):

> Based on Vice Souls by bilelky: https://github.com/bilelky/vicesouls

VISE is MIT. No game file and no proprietary SDK binary is in this repository or its releases. The models and sounds in
`characters/gojo` belong to their authors and are not covered by the GPL. This project is independent of the game's developer and publisher,
of the emulators' authors, and of the owners of the characters' names.
