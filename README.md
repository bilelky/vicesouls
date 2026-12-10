# GOJO MOD MENU — mod menu et pouvoirs de GOJO SATORU

Pour la version Xbox Series du jeu (1.0.2.1) lancée sur PC avec **Vodka**, **Darner** ou **larp**. Solo et hors ligne
uniquement : aucun multijoueur, aucun service en ligne, aucun contournement de protection. Les sauvegardes ne sont jamais
modifiées, et toutes les fonctions sont temporaires (RESET ALL coupe tout).

*English summary at the end.*

## Ce que c'est

Ce n'est pas un fichier à glisser dans un dossier `mods` : le mod est intégré à l'émulateur. Chaque release fournit
donc **l'exécutable du lanceur avec le mod dedans**, à mettre à la place de l'original :

| Lanceur | Fichier de la release | Construit sur | Branche du code source |
|---|---|---|---|
| Vodka | `GojoModMenu-Vodka-v0.4.15.zip` → `vodka.exe` | Vodka v0.4.15 (skuza-oss/vodka 7c48fd8) | [`vodka`](../../tree/vodka) |
| Darner | `GojoModMenu-Darner-v2026.12.04.01.zip` → `darner.exe` | Darner v2026.12.04.01 | [`darner`](../../tree/darner) |
| larp | le zip Vodka (Vodka est larp renommé : mêmes variables `LARP_*`, mêmes dossiers `%LOCALAPPDATA%\larp`) | — | [`vodka`](../../tree/vodka) |

Pour larp, il n'y a pas de build séparé : le mod suit l'API de larp (crates `larp-*`, variables `LARP_*`). Le correctif
`patches/vodka-v0.4.15.diff` s'applique à Vodka. Sur un larp d'une autre version, il demandera des retouches aux points
d'accroche marqués `LOCAL`. **Non testé sur larp lui-même.**

## Installation

### Vodka (et larp)
1. Installe Vodka **v0.4.15** normalement (`vodka-win64.zip` de sa release officielle, puis ses composants : D3D12, DLSS…).
2. Ouvre `GojoModMenu-Vodka-v0.4.15.zip` et copie **tout** son contenu dans le dossier de Vodka : `vodka.exe` (remplace
   l'original ; garde une copie de l'original si tu veux revenir en arrière), `GOJO-Vodka.cmd`, `GOJO-Vodka.ps1` et le
   dossier `gojo-mod\`.
3. Lance le jeu de l'une de ces façons :
   - double-clic sur `GOJO-Vodka.cmd` : ouvre `vodka-launcher.exe` avec le mod actif ;
   - `GOJO-Vodka.cmd -Game "D:\Jeux\...\game_scarlett_master.exe"` : lance directement le jeu (préréglage Series X) ;
   - `powershell -File GOJO-Vodka.ps1 -Persist` : écrit les réglages du mod dans ton compte Windows, si bien que tout
     lanceur les verra (`-Remove` les efface).
4. Coupe la mise à jour automatique du lanceur de Vodka. Sinon, il peut remettre le `vodka.exe` officiel.

### Darner
1. Installe Darner **v2026.12.04.01** normalement.
2. Copie le contenu de `GojoModMenu-Darner-v2026.12.04.01.zip` à côté de `darner.exe`. Il remplace `darner.exe` ; garde
   l'original.
3. Lance `GOJO-Darner.cmd "D:\Jeux\...\game_scarlett_master.exe"`. `darner play` efface les variables qu'il ne connaît
   pas : le script passe donc les réglages du mod par `--set`, que Darner garde, même quand son menu F1 relance le jeu.

### En jeu
- **F4** (ou **L3 + R3** à la manette) : ouvrir ou fermer le menu. Flèches, Entrée, Retour, Échap.
- **GOJO SATORU > SKIN GOJO** : active GOJO, le **viseur** au centre de l'écran (là où partent les techniques) et les
  touches ci-dessous.

| Touche | Seule | Maj + | Ctrl + |
|---|---|---|---|
| **W** | BLEU (attire tout) | BLEU RAPIDE | BLEU MAX |
| **X** | ROUGE (repousse tout, pistolet du doigt) | ROUGE PISTOLET | ROUGE FRAPPE (Ctrl+Maj+X : ROUGE MAX) |
| **C** | VIOLET (anéantit tout) | EXTENSION DU TERRITOIRE | DOMAINE 0,2 SECONDE |
| **V** | TÉLÉPORTATION | PROVOCATION | TAKE-DOWN |
| **F2** | INFINI (champ de force) | MARCHE SUR L'EAU | — |

## Fumée rouge sur Vodka (bug de Vodka, pas du mod)

Sur Vodka (depuis la 0.4.13, toujours là en 0.5.1), la fumée des tirs et des explosions est **rouge la nuit et en
intérieur** : c'est le ticket skuza-oss/vodka#106, signalé par des joueurs qui n'ont pas ce mod. Ce ticket ne
concerne pas Darner. Piste en test : `LARP_SHADER_OPT=127`, qui coupe les passes d'optimisation de shaders que Vodka a ajoutées à larp.

## Le dossier `gojo-mod\` (tout est inclus)

Le dépôt et les archives de la release contiennent tout ce que le mod utilise :
- **Modèles** `gojo-mod\models\` : `gojo.vmdl` (bandeau, le modèle du démarrage), `gojo-yeux.vmdl`,
  `gojo-realiste.vmdl`, `gojo-tshirt.vmdl`. **VISAGE GOJO** les fait défiler en jeu, et `-Look` des scripts choisit celui du
  démarrage. Les `.png` sont des aperçus. Pour en fabriquer d'autres : [docs/MODELE.md](docs/MODELE.md).
- **Sons** `gojo-mod\sounds\` : un `.wav` par technique, les répliques dans `repliques\`, et `temps.txt` qui cale
  les gestes sur les sons. Voir [docs/SONS.md](docs/SONS.md).
- **Tableaux du menu** : `weapons.tsv` (ARMES), `places.tsv` (TÉLÉPORTATION), `peds.tsv` (GARDES DU CORPS) et
  `garments.tsv` (GARDE-ROBE). Formats : [docs/DONNEES.md](docs/DONNEES.md).

Les scripts de lancement trouvent tout seuls ce qui est dans `gojo-mod\`. Si un fichier manque, la fonction qui en
dépend est désactivée.

## Contenu du menu

PLAYER, VÉHICULES, SPAWNER, ARMES, TÉLÉPORTATION, MONDE (heure, météo à 46 types, recherche, gravité, foule, émeute,
carte révélée…), FUN, GOJO SATORU, FAVORIS, RÉGLAGES, DIAGNOSTICS. Liste complète :
[docs/FONCTIONS.md](docs/FONCTIONS.md). Une fonction qui n'a pas de mécanisme vérifié dans cette version du jeu est affichée
comme indisponible.

## Construire soi-même

```powershell
git clone -b vodka https://github.com/bilelky/gojo-modmenu-vi
cd gojo-modmenu-vi
$env:RUSTFLAGS='-C target-cpu=x86-64-v3'
cargo build --release --locked -p larp          # target\release\vodka.exe
```
Pour Darner : `git clone -b darner …`, puis `cargo build --profile release -p darner`. Le code du mod est dans
`crates/*-modmenu`, `crates/*-hle/src/modgame.rs` et `crates/*-gpu/src/{host/modmenu,models,skinned,inscene,preview}.rs`.
Les accroches dans le code du lanceur sont marquées `LOCAL`.

## Licence et crédits

GPL-3.0-or-later, comme Vodka, larp et Darner dont ce code dérive (voir [LICENSE](LICENSE) et [NOTICE.md](NOTICE.md)).
Ce dépôt et ses releases ne contiennent aucun fichier du jeu ni aucun binaire de SDK propriétaire. Les modèles, les sons
et les tableaux de `gojo-mod\` restent la propriété de leurs auteurs et ne relèvent pas de la GPL.

---

## English summary

An offline, single-player mod menu with GOJO SATORU's powers. It targets the Xbox Series build 1.0.2.1 of the
game running on PC through Vodka, Darner or larp. The mod lives inside the emulator, so each release ships the
launcher's executable with the mod built in: `vodka.exe` (Vodka v0.4.15; larp-compatible names) or `darner.exe` (Darner
v2026.12.04.01). Put it in place of the original, add `gojo-mod\`, and start with `GOJO-Vodka.cmd` or `GOJO-Darner.cmd`.
Press F4 for the menu, then turn on GOJO SATORU > SKIN GOJO for the crosshair and W, X, C, V (with Shift and Ctrl).
GOJO's models, sounds and the menu tables are included in `gojo-mod\` (they belong to their authors; not GPL).
Sources: branches `vodka` and `darner`. License: GPL-3.0-or-later.
