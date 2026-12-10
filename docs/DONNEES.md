# Tableaux du menu

Fichiers texte (UTF-8, séparés par des tabulations, lignes en `#` ignorées), lus au lancement depuis `gojo-mod\`. Sans
l'un d'eux, la page concernée le dit. Les hachages sont en hexadécimal.

| Fichier | Variable | Page | Ligne |
|---|---|---|---|
| `garments.tsv` | `*_MOD_MENU_GARMENTS` | PLAYER > GARDE-ROBE | `hash slot variant catégorie genre libellé possédé [qui]` (qui : `j` Jason, `l` Lucia) |
| `weapons.tsv` | `*_MOD_MENU_WEAPONS` | ARMES | `collection hash libellé` ou `weapon hash libellé [collection] [pickup] [catégorie]` |
| `places.tsv` | `*_MOD_MENU_PLACES` | TÉLÉPORTATION > LIEUX | `place|secret catégorie nom x y z cap` (z < -1000 : hauteur inconnue, le sol est cherché) |
| `peds.tsv` | `*_MOD_MENU_PEDS` | PLAYER > GARDES DU CORPS | `modèle(64 bits) nom` |

`outfits.tsv` (tes tenues enregistrées) et `companion.txt` sont écrits par le menu à côté de `garments.tsv`.

Les quatre tableaux sont fournis dans `gojo-mod\`. Le détail exact des colonnes est dans le commentaire en tête de
`crates/*-modmenu/src/{weapons,places,peds,garments}.rs`.
