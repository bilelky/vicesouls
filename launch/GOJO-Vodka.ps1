# GOJO MOD MENU pour Vodka (et larp, dont Vodka est un dérivé : mêmes variables LARP_*).
#
# Place ce script, GOJO-Vodka.cmd et le dossier gojo-mod\ à côté de vodka.exe (celui de cette release, construit sur
# Vodka v0.4.15). Le mod est dans vodka.exe ; ce script ne fait que lui dire où sont tes fichiers (variables LARP_MOD_*).
#
#   .\GOJO-Vodka.ps1 -Game 'D:\Jeux\GTA VI\game_scarlett_master.exe'        lance le jeu avec le mod (Series X)
#   .\GOJO-Vodka.ps1 -Game '...' -SeriesS                                   préréglage Series S de Vodka
#   .\GOJO-Vodka.ps1 -Launcher                                              ouvre vodka-launcher.exe avec le mod
#   .\GOJO-Vodka.ps1 -Persist                                               écrit les variables pour ton compte Windows
#                                                                           (tout lanceur les verra ensuite)
#   .\GOJO-Vodka.ps1 -Remove                                                efface ces variables de ton compte
#
# En jeu : F4 (ou L3 + R3 à la manette) ouvre le menu. GOJO : coche GOJO SATORU > SKIN GOJO, puis W, X, C, V (avec Maj et Ctrl).
param(
    [string]$Game,
    [switch]$SeriesS,
    [switch]$Launcher,
    [switch]$Persist,
    [switch]$Remove,
    [ValidateSet('bandeau', 'yeux', 'realiste', 'tshirt')][string]$Look = 'bandeau'
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$mod = Join-Path $here 'gojo-mod'
$names = @('LARP_MOD_MENU', 'LARP_MOD_MODELS', 'LARP_MOD_MODEL', 'LARP_MOD_MODEL_EYES', 'LARP_MOD_MODEL_REAL',
    'LARP_MOD_MODEL_TSHIRT', 'LARP_MOD_MODEL_LOOK', 'LARP_GOJO_SOUNDS', 'LARP_MOD_MENU_GARMENTS',
    'LARP_MOD_MENU_WEAPONS', 'LARP_MOD_MENU_PLACES', 'LARP_MOD_MENU_PEDS')

if ($Remove) {
    foreach ($n in $names) { [Environment]::SetEnvironmentVariable($n, $null, 'User') }
    Write-Host 'Variables du mod effacées de ton compte Windows.'
    return
}

$set = [ordered]@{ LARP_MOD_MENU = '1'; LARP_MOD_MODEL_LOOK = $Look }
# Le modèle : gojo-mod\models\gojo.vmdl et ses variantes (yeux, réaliste, tshirt).
foreach ($m in @(@('LARP_MOD_MODEL', 'gojo.vmdl'), @('LARP_MOD_MODEL_EYES', 'gojo-yeux.vmdl'),
        @('LARP_MOD_MODEL_REAL', 'gojo-realiste.vmdl'), @('LARP_MOD_MODEL_TSHIRT', 'gojo-tshirt.vmdl'))) {
    $file = Join-Path $mod "models\$($m[1])"
    if (Test-Path $file) { $set[$m[0]] = $file }
}
$set.LARP_GOJO_SOUNDS = Join-Path $mod 'sounds'
# Tableaux du menu : vêtements, armes, lieux et personnages (gojo-mod\*.tsv).
foreach ($t in @(@('LARP_MOD_MENU_GARMENTS', 'garments.tsv'), @('LARP_MOD_MENU_WEAPONS', 'weapons.tsv'),
        @('LARP_MOD_MENU_PLACES', 'places.tsv'), @('LARP_MOD_MENU_PEDS', 'peds.tsv'))) {
    $file = Join-Path $mod $t[1]
    if (Test-Path $file) { $set[$t[0]] = $file }
}
if ($set.Contains('LARP_MOD_MODEL')) {
    # Le dessin du modèle et des boules des techniques (sans modèle, il ne montrerait que des cubes de test).
    $set.LARP_MOD_MODELS = '1'
} else {
    Write-Host ('Pas de gojo-mod\models\gojo.vmdl : les pouvoirs marchent (poussées, explosions, lumières), mais sans ' +
        'le modèle de GOJO ni les boules des techniques.')
}

if ($Persist) {
    foreach ($n in $names) { [Environment]::SetEnvironmentVariable($n, $null, 'User') }
    foreach ($k in $set.Keys) { [Environment]::SetEnvironmentVariable($k, $set[$k], 'User') }
    Write-Host 'Variables du mod écrites pour ton compte Windows (rouvre ton lanceur). -Remove les efface.'
    return
}

foreach ($k in $set.Keys) { Set-Item "env:$k" $set[$k] }
$vodka = Join-Path $here 'vodka.exe'
if ($Launcher) {
    $gui = Join-Path $here 'vodka-launcher.exe'
    if (-not (Test-Path $gui)) { throw "Pas de vodka-launcher.exe à côté de ce script ($here)." }
    # Le lanceur hérite des variables de ce processus et les passe à vodka.exe.
    Start-Process $gui -WorkingDirectory $here
    return
}
if (-not $Game) { throw "Donne le jeu : -Game '<dossier du jeu>\game_scarlett_master.exe' (ou -Launcher, ou -Persist)." }
if (-not (Test-Path $vodka)) { throw "Pas de vodka.exe à côté de ce script ($here)." }
if (-not (Test-Path (Join-Path $here 'D3D12\D3D12Core.dll'))) {
    Write-Warning "Pas de D3D12\D3D12Core.dll : installe les composants de Vodka (scripts\get-runtimes.ps1 -Components D3D12)."
}
Push-Location $here
try {
    & $vodka run $Game --execute --console $(if ($SeriesS) { 'series-s' } else { 'series-x' })
} finally {
    Pop-Location
}
