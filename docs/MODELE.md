# Le modèle de GOJO

Le mod dessine son propre modèle à la place du personnage du joueur quand **SKIN GOJO** est coché : un fichier `.vmdl`
(format du mod : squelette, peau, atlas de textures), lu depuis `gojo-mod\models\gojo.vmdl`. Variantes facultatives que
**VISAGE GOJO** fait défiler : `gojo-yeux.vmdl`, `gojo-realiste.vmdl`, `gojo-tshirt.vmdl` (`-Look` des scripts pour
celle du démarrage). Les quatre sont fournis dans `gojo-mod\models\`. Cette fiche explique comment en fabriquer d'autres.

## Fabriquer un `.vmdl`

Python 3 avec `numpy` et `Pillow` (`pip install numpy pillow`). Les fichiers sont lus comme des données, rien n'y est
exécuté (lance Python avec `-I`).

**Depuis un ped *add-on* GTA V PC** (`.ydd` dessin, `.yft` squelette, `.ytd` textures ; ressources PC classiques, pas
Gen9) :
```powershell
python -I tools\import-gta5-ped.py "<dossier du ped>" "<nom de base>" gojo-mod\models\gojo
```
`--parts head_000_r,uppr_000_u,...` choisit les morceaux. Le script écrit `gojo.vmdl`, son atlas `gojo-atlas.png` et un
aperçu `gojo.png` (face et profil) pour vérifier.

**Depuis un ped GTA San Andreas** (`.dff` et `.txd`) :
```powershell
python -I tools\import-sa-dff.py "<modèle.dff>" "<textures.txd>" gojo-mod\models\gojo
```

Le squelette du modèle est replacé sur celui du personnage du jeu à chaque image ; les mains et les doigts suivent les
gestes des techniques. Un modèle aux proportions très différentes d'un humain adulte donnera des membres décalés.
