# Characters and their files

Each character is a folder of its own, `characters\<name>\`, beside `vicesouls.exe`. Any of them can be missing: the launcher lists
those installed, and the menu says HIS FILES ARE NOT INSTALLED for the others.

| Character | Folder | In the release | What the engine has for him |
|---|---|---|---|
| GOJO SATORU | `gojo` | no | 16 techniques, four looks |
| RYOMEN SUKUNA | `sukuna` | no | 16 techniques, five looks |
| SON GOKU | `goku` | no | the combat engine, nine forms: Base, Super Saiyan 1 to 4, God, Blue, Ultra Instinct Sign, Mastered Ultra Instinct |
| VEGETA | `vegeta` | no | the combat engine, seven forms: Base, Super Saiyan 1 and 2, God, Blue, Blue Evolution, Ultra Ego |
| JOTARO KUJO | `jotaro` | no | the combat engine, a Stand with a body of its own, time stopped, seven looks |
| DIO | `dio` | no | the same, thrown and held objects, nine looks |
| NARUTO UZUMAKI | `naruto` | private 1.9.0 | the combat engine, five forms: Shippuden, Sage Mode, Kurama Mode, Six Paths Sage Mode, Six Paths Kurama |
| NARUTO HOKAGE | `hokage` | private 1.9.0 | the combat engine, three forms: Hokage, Kurama Link Mode, Baryon Mode |
| SASUKE UCHIHA | `sasuke` | private 1.9.0 | the combat engine, five forms: Shippuden, Cursed Seal with wings, Rinnegan, The Cape, Perfect Susanoo |

**Why they are not in the release:** their models, animations, sounds and effects were made by others, or come from commercial games.
Owning a game or downloading a mod does not give the right to share its files. Nobody's permission was found for those of GOKU, VEGETA, JOTARO and DIO. The rights of GOJO's
and SUKUNA's have not been verified.

Do not ask for them in the issues, and do not post them there.

## What a folder holds

| Folder | Files |
|---|---|
| `models\` | `.vmdl`, one per look or form: [MODEL.md](MODEL.md) says how to make one from a model you have the right to use |
| `portraits\` | `.png`, what the launcher shows, made by `tools/launcher-art.py` |
| `anims\` | `.vanm`, the gestures |
| `fx\`, `props\` | the effects and the objects |
| `sounds\` | `.wav` and `.mp3`: [SOUNDS.md](SOUNDS.md) |
| `moves\` | `.toml`, the combat engine's lists: [MOVESET.md](../universal/docs/MOVESET.md) |

A file missing turns off only what depends on it: no sound is silence, no model leaves the powers.
