# Vice Souls

**Vice Souls** is a mod menu and an anime combat engine for the Xbox Series build (1.0.2.1) of the game running on PC through
**Vodka** or **larp**. It draws a character of yours in place of the player's, in the scene, and gives him his moves: combos,
guard, flight, techniques, transformations, and fights against a computer opponent.

It is a plugin loaded by [VISE](https://github.com/letilav0/VISE) beside **your own emulator**, as released: nothing of yours
is replaced. Single player and offline only. No protection bypass. Saves are never modified, everything is temporary.

## New in 1.9.0

<table><tr><td align="center" valign="bottom"><img src="docs/patch-notes/1.9.0/images/naruto.png" height="260" alt="NARUTO UZUMAKI"><br><b>NARUTO UZUMAKI</b></td><td align="center" valign="bottom"><img src="docs/patch-notes/1.9.0/images/hokagebaryon.png" height="260" alt="NARUTO HOKAGE"><br><b>NARUTO HOKAGE</b></td><td align="center" valign="bottom"><img src="docs/patch-notes/1.9.0/images/sasuke.png" height="260" alt="SASUKE UCHIHA"><br><b>SASUKE UCHIHA</b></td></tr></table>

- **Three new fighters:** NARUTO UZUMAKI, NARUTO HOKAGE and SASUKE UCHIHA, thirteen forms between them.
- **Models:** characters are part of the game's own depth, no longer flicker, and cast shadows on the ground.
- **VFX:** the new fighters' attacks light the scene; explosions and colors repaired.
- **Interface:** a new launcher and new in-game menus.

Every form and technique, with pictures: [the 1.9.0 patch notes](docs/patch-notes/1.9.0/README.md).

> **This repository is private.** The 1.9.0 release holds its nine fighters. Their models, animations, effects, sounds and lists of
> moves come from other works, and the right to share them has not been established: do not pass the package on, and do not make
> this repository public with it. See [Characters](docs/CHARACTERS.md).

## What you need

| | |
|---|---|
| The game | the Xbox Series build **1.0.2.1** (with another version the mod stays off) |
| The emulator | **Vodka** (tested on v0.5.5), already running the game. **larp** should work (Vodka derives from it), not tested |
| Upscaler | DLSS or FSR on: the character is in the scene, hidden behind walls. None: drawn over the picture, always visible |
| Controls | keyboard, or an Xbox (XInput) controller |

## Install and play

1. Download `vicesouls-universal-vX.Y.Z.zip` from [Releases](../../releases) and extract it anywhere.
2. The 1.9.0 package has its characters inside. Others go in `characters\<name>\`.
3. Double-click **`vicesouls.exe`**, then **INSTALL**. It finds your emulator, the game, your saves and your shader cache, and
   asks only for what it cannot find.
4. **PLAY**. In game, **F4** (or **L3 + R3**) opens the menu: CHARACTERS picks who you play.

**Updating:** extract the new package over the old folder. Your settings and your keys are kept. While this repository is private, the
launcher cannot see its releases.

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
