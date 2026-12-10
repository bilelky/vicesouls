# GOJO MOD MENU pour Darner.
#
# Place ce script, GOJO-Darner.cmd et le dossier gojo-mod\ à côté de darner.exe (celui de cette release, construit sur
# Darner v2026.12.04.01). Le mod est dans darner.exe ; ce script lui donne tes fichiers. `darner play` efface les
# variables DARNER_* qu'il ne connaît pas : elles passent donc par --set, qu'il garde (même quand F1 relance le jeu).
#
#   .\GOJO-Darner.ps1 -Game 'D:\Jeux\GTA VI\game_scarlett_master.exe'
#   .\GOJO-Darner.ps1 -Game '...' -Look tshirt          une autre variante du modèle
#
# En jeu : F4 (ou L3 + R3 à la manette) ouvre le menu. GOJO : coche GOJO SATORU > SKIN GOJO, puis W, X, C, V (avec Maj et Ctrl).
# Le menu F1 de Darner (darner-settings.txt) s'applique toujours par-dessus.
param(
    [Parameter(Mandatory)][string]$Game,
    [ValidateSet('bandeau', 'yeux', 'realiste', 'tshirt')][string]$Look = 'bandeau'
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$mod = Join-Path $here 'gojo-mod'
$darner = Join-Path $here 'darner.exe'
if (-not (Test-Path $darner)) { throw "Pas de darner.exe à côté de ce script ($here)." }

$set = [ordered]@{ DARNER_MOD_MENU = '1'; DARNER_MOD_MODEL_LOOK = $Look }
foreach ($m in @(@('DARNER_MOD_MODEL', 'gojo.vmdl'), @('DARNER_MOD_MODEL_EYES', 'gojo-yeux.vmdl'),
        @('DARNER_MOD_MODEL_REAL', 'gojo-realiste.vmdl'), @('DARNER_MOD_MODEL_TSHIRT', 'gojo-tshirt.vmdl'))) {
    $file = Join-Path $mod "models\$($m[1])"
    if (Test-Path $file) { $set[$m[0]] = $file }
}
$set.DARNER_GOJO_SOUNDS = Join-Path $mod 'sounds'
foreach ($t in @(@('DARNER_MOD_MENU_GARMENTS', 'garments.tsv'), @('DARNER_MOD_MENU_WEAPONS', 'weapons.tsv'),
        @('DARNER_MOD_MENU_PLACES', 'places.tsv'), @('DARNER_MOD_MENU_PEDS', 'peds.tsv'))) {
    $file = Join-Path $mod $t[1]
    if (Test-Path $file) { $set[$t[0]] = $file }
}
if ($set.Contains('DARNER_MOD_MODEL')) {
    # Le dessin du modèle et des boules des techniques (sans modèle, il ne montrerait que des cubes de test).
    $set.DARNER_MOD_MODELS = '1'
} else {
    Write-Host ('Pas de gojo-mod\models\gojo.vmdl : les pouvoirs marchent (poussées, explosions, lumières), mais sans ' +
        'le modèle de GOJO ni les boules des techniques.')
}

$playArgs = @('play', $Game)
foreach ($k in $set.Keys) { $playArgs += @('--set', "$k=$($set[$k])") }
Push-Location $here
try {
    & $darner @playArgs
} finally {
    Pop-Location
}
