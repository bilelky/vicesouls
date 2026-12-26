# Vice Souls: the source the plugin is made from

Vodka v0.5.5 with the Vice Souls mod on top (offline, single player). What it is, how to install and build it: the `main` branch.

The mod's code: `crates/larp-modmenu`, `crates/larp-hle/src/modgame*.rs`, and in `crates/larp-gpu/src`: `host/modmenu`, `models`, `skinned`,
`inscene`, `preview`, `cards`, `morphs`. Its hooks into the emulator are marked `LOCAL`. The universal plugin compiles these files from a checkout of this branch.

Everything else is Vodka's, unchanged. GPL-3.0-or-later, like it.

## If you reuse the mod's code: credit bilelky

Additional term under section 7(b) of the GNU GPL version 3, for the mod's own code named above, not for Vodka's. Any copy
or modified version, renamed or not, must preserve this author attribution in its source and in its README:

> Based on Vice Souls by bilelky: https://github.com/bilelky/vicesouls

Modified versions must also say that they were modified, and when (section 5(a)). The full text: `NOTICE.md` of the `main` branch.
This term applies to the versions published with this notice, from 26 December 2026.
