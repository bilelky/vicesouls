# GOJO's sounds

The folder `characters\gojo\sounds\` holds one `.wav` or `.mp3` file per technique (the `.wav` wins). One GOJO sound plays at
a time: a new technique cuts the one playing. All the sounds below are included; to change one, replace the file of the
same name.

| File | Played by |
|---|---|
| `bleu-max` | BLUE (W) |
| `bleu-rapide` | QUICK BLUE (Shift+W) |
| `bleu` | MAX BLUE (Ctrl+W) |
| `rouge` | RED (X) |
| `rouge-pistolet` | RED PISTOL (Shift+X), each shot |
| `rouge-frappe` | RED SMASH (Ctrl+X) |
| `rouge-max` | MAX RED (Ctrl+Shift+X) |
| `violet` | HOLLOW PURPLE (C) |
| `domaine` | DOMAIN EXPANSION (Shift+C) |
| `domaine-flash` | 0.2-SECOND DOMAIN (Ctrl+C) |
| `domaine-cible` | a target caught in the domain |
| `teleport` | TELEPORT (V) |
| `provocation` | TAUNT (Shift+V) |
| `takedown`, `takedown-2`, `takedown-frappe`, `takedown-blackflash` | TAKE-DOWN (Ctrl+V), its beats |
| `infini` | a hit stopped by INFINITY (F2) |
| `hit` | a hit landed |
| `repliques\*.wav` or `.mp3` | a random voice line 1.5 s after a technique that killed (at most one every 6 s, never the same twice in a row) |

## `temps.txt` (optional)

Syncs the gestures with your sounds, in milliseconds from the start of the file:

```
bleu=4700            in bleu.wav: the MAX BLUE blast
bleu_max=13650       in bleu-max.wav: the BLUE crush
rouge=380            the RED shot (in rouge.wav)
rouge_fin=1300       the end of RED: the hand comes down (default: shot + 1400)
violet=15000         HOLLOW PURPLE leaves
violet_bleu=1500     blue appears ("Ao")
violet_rouge=4500    red appears ("Aka")
violet_fusion=7500   the colours merge
```
Without the file: bleu=3200, rouge=1000, violet=2400.
