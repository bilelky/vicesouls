# GOJO's model

When **SKIN GOJO** is on, the mod draws its own model in place of the player's character: a `.vmdl` file (the mod's
format: skeleton, skin, texture atlas) read from `characters\gojo\models\gojo.vmdl`. Optional variants that **VISAGE GOJO**
cycles through: `gojo-yeux.vmdl`, `gojo-realiste.vmdl`, `gojo-tshirt.vmdl` (the launcher picks the one at the start).
All four are included. This page explains how to make others.

## Making a `.vmdl`

Python 3 with `numpy` and `Pillow` (`pip install numpy pillow`). The input files are read as data, nothing in them is
run (start Python with `-I`).

**From a GTA V PC add-on ped** (`.ydd` drawable, `.yft` skeleton, `.ytd` textures; classic PC resources, not Gen9):
```powershell
python -I tools\import-gta5-ped.py "<ped folder>" "<base name>" characters\gojo\models\gojo
```
`--parts head_000_r,uppr_000_u,...` picks the pieces. The script writes `gojo.vmdl`, its atlas `gojo-atlas.png` and a
preview `gojo.png` (front and side) to check it.

**From a GTA San Andreas ped** (`.dff` and `.txd`):
```powershell
python -I tools\import-sa-dff.py "<model.dff>" "<textures.txd>" characters\gojo\models\gojo
```

The model's skeleton is put back on the game character's every frame; the hands and fingers follow the techniques'
gestures. A model whose proportions are far from an adult human's will get misplaced limbs.
