# Vice Souls: the source the plugin is made from

Vodka v0.5.5 with the Vice Souls mod on top (offline, single player). What it is, how to install and build it: the `main` branch.

The mod's code: `crates/larp-modmenu`, `crates/larp-hle/src/modgame*.rs`, and in `crates/larp-gpu/src`: `host/modmenu`, `models`, `skinned`,
`inscene`, `preview`, `cards`, `morphs`. Its hooks into the emulator are marked `LOCAL`. The universal plugin compiles these files from a checkout of this branch.

Everything else is Vodka's, unchanged. GPL-3.0-or-later, like it.
