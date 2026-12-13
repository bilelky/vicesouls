# What the mod does

**F4** (or **L3 + R3**) opens the menu. Its last line says what the line chosen is for. Everything is temporary: RESET ALL, or
leaving the game, undoes it.

| Page | What is in it |
|---|---|
| CHARACTERS | who you play, one at a time; again: yourself. The pages of GOJO and SUKUNA with their techniques |
| TRANSFORMATIONS | every form of the character, the current one ticked; TRANSFORM with its scene, POWER DOWN |
| GAMEPLAY | UNLIMITED KI, the Kamehameha's charge, the lock-on camera, flight, GOD MODE, NO RAGDOLL, RESET ALL |
| CUSTOM BATTLE | an opponent: its form, its behaviour, its level, its life, whether it transforms |
| APPEARANCE | where the models come from, the aura's intensity, the looks of GOJO and SUKUNA |
| SETTINGS | language and nine volumes, every command, the keys of each character, the pad, the menu's size and place |
| ABOUT | version, who is played, SHOW ADVANCED TOOLS |

## The combat engine

`ViceSoulsRuntime.dll` plays lists of moves written in text ([MOVESET.md](../universal/docs/MOVESET.md)); it knows no character.
With one loaded:

- combos, charged blows, finishers, throws, pursuit, teleport behind the target;
- guard, guard break, the dodge at the last moment, recovering after a fall;
- energy, stocks, recharge and the powered-up mode;
- flight, dash, fast flight, fighting in the air;
- a second body beside the fighter (a Stand), time stopped for the others, objects held, thrown or ridden;
- beams, balls and volleys, clashes of beams and exchanges of blows;
- an opponent that follows the same rules.

## What was tested, and how

The engine, the menu and the launcher have automatic tests. GOJO's and SUKUNA's techniques, the panel, the combat and the first
transformations were played in game; VEGETA too, in one session with the new menu. The KEYS page, JOTARO, DIO and time stopped were
tested **off game only** so far.
