# Notice

vicesouls is a modified version of GPL-3.0-or-later emulators:

- **Vodka** by skuza (https://github.com/skuza-oss/vodka), a fork of **larp**. Branch `vodka`: Vodka v0.5.5 (8c65543)
  plus this mod.
- **Darner** (https://github.com/tyr0nsur/Darner). Branch `darner`: Darner v2026.12.04.01 plus this mod.

The universal plugin (`universal/`, GPL-3.0-or-later) builds the mod's own code from the `vodka` branch into a plugin
for **VISE** by letilav0 (https://github.com/letilav0/VISE, MIT, commit 26157f7): universal packages carry VISE's
loader and core built from its source, unchanged, with its license (`builds/universal/VISE-LICENSE.txt`). The plugin's
Rust dependencies (windows, iced-x86, tracing and others) are under their own MIT or Apache-2.0 licenses.

Their own notices, licenses and third-party components (`third-party/`, `LICENSE`, `THIRD_PARTY*`) are kept unchanged in
those branches. The mod's own code (mod menu, game adapter, GOJO's techniques and drawing, launcher, model
importers) is released under the same GPL-3.0-or-later, with one additional term.

## If you reuse this code: credit bilelky

Additional term under section 7(b) of the GNU GPL version 3, for the mod's own code (what bilelky added; not Vodka's,
larp's, Darner's or VISE's code). Any copy or modified version, renamed or not, must preserve this author attribution:

> Based on Vice Souls by bilelky: https://github.com/bilelky/vicesouls

It must be kept in the source (this notice), in the README or main page of the project, and in the Appropriate Legal
Notices the program displays, when it displays any. Modified versions must also say that they were modified, and when
(section 5(a)), and must not be presented as the original (section 7(c)).

This term applies to the versions published with this notice, from 26 December 2026.

Facts only, no code, were taken from:
- **Kerosene** 0.10.1 (ACDevkit/Kerosene, MIT): the names and arguments of the game functions behind its features. Each
  one was found again in the game's own executable before use.
- **CodeWalker**'s public source: the layout of GTA V PC resource files read by `tools/rsc7.py`.

Not included: no game file, no game code, no proprietary SDK binary (Agility SDK, DLSS, Streamline and others): install them
through the emulator's own downloader. The models and sounds in `characters/` belong to their respective
authors; they are not covered by the GPL.
From 1.7.0 the releases hold no character.
RYOMEN SUKUNA's models, animations, effects, props and sounds (`characters/sukuna/`, in the zips of 1.6) come from the
GTA San Andreas Sukuna mod by Tommy GTA (TommyV5), after the original mod by SenXseN (SENMA), converted to this mod's
formats; the Malevolent Shrine transition is made of frames from the Jujutsu Kaisen anime. They belong to their
authors and rights holders and are not covered by the GPL.

This project is independent of the game's developer and publisher, and of Vodka's, larp's and Darner's authors.
