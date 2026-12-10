# Sons de GOJO

Le dossier `gojo-mod\sounds\` (variable `LARP_GOJO_SOUNDS` / `DARNER_GOJO_SOUNDS`) reçoit un fichier `.wav` ou `.mp3`
par technique (le `.wav` passe avant). Un seul son de GOJO à la fois : une nouvelle technique coupe le son en cours.
Tous les sons ci-dessous sont fournis dans `gojo-mod\sounds\`. Pour en changer un, remplace le fichier du même nom.

| Fichier | Joué par |
|---|---|
| `bleu-max` | BLEU (W) |
| `bleu-rapide` | BLEU RAPIDE (Maj+W) |
| `bleu` | BLEU MAX (Ctrl+W) |
| `rouge` | ROUGE (X) |
| `rouge-pistolet` | ROUGE PISTOLET (Maj+X), à chaque tir |
| `rouge-frappe` | ROUGE FRAPPE (Ctrl+X) |
| `rouge-max` | ROUGE MAX (Ctrl+Maj+X) |
| `violet` | VIOLET (C) |
| `domaine` | EXTENSION DU TERRITOIRE (Maj+C) |
| `domaine-flash` | DOMAINE 0,2 SECONDE (Ctrl+C) |
| `domaine-cible` | une cible prise dans le domaine |
| `teleport` | TÉLÉPORTATION (V) |
| `provocation` | PROVOCATION (Maj+V) |
| `takedown`, `takedown-2`, `takedown-frappe`, `takedown-blackflash` | TAKE-DOWN (Ctrl+V), ses temps |
| `infini` | un coup arrêté par l'INFINI (F2) |
| `hit` | un coup porté |
| `repliques\*.wav` ou `.mp3` | une réplique au hasard 1,5 s après une technique qui a tué (au plus une toutes les 6 s, jamais deux fois la même de suite) |

## `temps.txt` (facultatif)

Cale les gestes sur tes sons, en millisecondes depuis le début du fichier :

```
bleu=4700            dans bleu.wav : l'explosion du BLEU MAX
bleu_max=13650       dans bleu-max.wav : l'écrasement du BLEU
rouge=380            le tir du ROUGE (dans rouge.wav)
rouge_fin=1300       la fin du ROUGE : la main redescend (défaut : tir + 1400)
violet=15000         le départ du VIOLET
violet_bleu=1500     le bleu apparaît (« Ao »)
violet_rouge=4500    le rouge apparaît (« Aka »)
violet_fusion=7500   les couleurs se rejoignent
```
Sans ce fichier : bleu=3200, rouge=1000, violet=2400.
