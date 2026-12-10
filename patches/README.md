# Patches

The whole mod as a diff, to apply to a clean tree of the emulator:

| File | Applies to |
|---|---|
| `vodka-v0.4.15.diff` | Vodka v0.4.15 (skuza-oss/vodka, commit 7c48fd8) |
| `darner-v2026.12.04.01.diff` | Darner v2026.12.04.01 (commit 9b288a70) |

```powershell
git apply --index ..\gojo-modmenu-vi\patches\vodka-v0.4.15.diff
```
The `vodka` and `darner` branches of this repository already hold the result (the emulator plus one commit: the mod).
On another version of the emulator (or on larp itself), the hooks marked `LOCAL` may need hand edits.
