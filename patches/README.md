# Correctifs

Tout le mod sous forme de différence, pour l'appliquer à un arbre propre du lanceur :

| Fichier | À appliquer sur |
|---|---|
| `vodka-v0.4.15.diff` | Vodka v0.4.15 (skuza-oss/vodka, commit 7c48fd8) |
| `darner-v2026.12.04.01.diff` | Darner v2026.12.04.01 (commit 9b288a70) |

```powershell
git apply --index ..\gojo-modmenu-vi\patches\vodka-v0.4.15.diff
```
Les branches `vodka` et `darner` de ce dépôt contiennent déjà le résultat (le lanceur, plus un commit : le mod). Sur une autre version du
lanceur (ou sur larp lui-même), les points d'accroche marqués `LOCAL` peuvent demander des retouches à la main.
