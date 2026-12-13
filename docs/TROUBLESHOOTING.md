# Something does not work

| What you see | What to do |
|---|---|
| The button says INSTALL again | your emulator was updated: press INSTALL |
| The game starts, F4 does nothing | wait for the title screen to pass. Then read `vicesouls.log`, in `vicesouls-universal\plugins\`: another version of the game is named there |
| The menu opens, a character's line says HIS FILES ARE NOT INSTALLED | his folder is not in `characters\`, or it holds no `models\<name>.vmdl` |
| The character shows through walls | turn DLSS or FSR on in the emulator |
| A key types in the game too, or does nothing | another program may hold it: choose another in SETTINGS, KEYS |
| The launcher finds no emulator | Options, then pick its folder |
| Everything became wrong after a change of mine | RESET ALL in the menu; delete `vicesouls-keys.toml` for the keys |
| I want the version before | Uninstall, extract the older release in another folder, INSTALL |

To report a problem: what you did, your emulator and card, and the last lines of `vicesouls.log`. **Read them first and remove what
is personal**: they can hold folder names.

## Known limits

- The first beam of a session once froze the picture for several seconds. The cause is **not known**; the log now notes every long frame.
- A DualSense read through the emulator plays the game but does not drive the menu, unless it appears as an XInput controller.
- Only the 1.0.2.1 build is supported. larp and AMD cards are not tested.
- MAHORAGA is unfinished.
- The controller's buttons cannot be changed.
- Vodka before 0.5.5 turned gun smoke red at night: an emulator bug, fixed in 0.5.5.
