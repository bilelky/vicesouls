# Building it

Windows, [Rust](https://rustup.rs) and the Visual Studio build tools. The plugin compiles the mod's code from the [`vodka`](../../../tree/vodka) branch,
checked out inside it:

```powershell
cd universal
git clone -b vodka https://github.com/bilelky/vicesouls vodka
cargo build --release
cargo test
```

`target\release\vicesouls.dll` goes to `builds\universal\plugins\vicesouls.asi`, `ViceSoulsRuntime.dll` beside it. Replace both or neither.

To keep your own folders' names out of the programs, set this before building:

```powershell
$env:RUSTFLAGS = "--remap-path-prefix=$HOME=~ --remap-path-prefix=$((Get-Location).Path)=src"
```

VISE: https://github.com/letilav0/VISE at 26157f7, with CMake and `-DVISE_BUILD_ADAPTERS=ON -DVISE_BUILD_CORE=ON -DVISE_ENABLE_IMGUI_OVERLAY=OFF`.

The launcher, with the compiler every Windows has:

```powershell
C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe /optimize+ '/lib:C:\Windows\Microsoft.NET\Framework64\v4.0.30319\WPF' '/reference:PresentationFramework.dll,PresentationCore.dll,WindowsBase.dll,System.Xaml.dll' '/reference:System.Web.Extensions.dll,System.IO.Compression.dll,System.IO.Compression.FileSystem.dll' /out:vicesouls.exe 'launcher\*.cs'
```

## Where things are

| | |
|---|---|
| `launcher/` | `vicesouls.exe` |
| `universal/crates/vicesouls` | the plugin: hooks, drawing, the link to the game |
| `universal/crates/vicesouls-runtime` | the combat engine, a DLL with a C interface (`include/vicesouls_runtime.h`) |
| branch `vodka`, `crates/larp-modmenu` | the menu, the keys, the panel, the effects |
| branch `vodka`, `crates/larp-hle/src/modgame*.rs` | what the techniques do in the game |

How the plugin enters the emulator: [UNIVERSAL.md](../universal/docs/UNIVERSAL.md). Version 1.2.0 was also built into the emulators: see
the [`darner`](../../../tree/darner) branch and [patches](../patches/README.md). It is not updated any more.

## For a release

Raise `Updater.Version` in the launcher to the tag, and attach `vicesouls-universal-vX.Y.Z.zip` (one top folder of that name) with its
`SHA256SUMS.txt`: that is how the launcher's banner finds it.
