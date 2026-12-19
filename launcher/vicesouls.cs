// vicesouls launcher: one window, one button. INSTALL finds the emulator, the game, the saves and the shader cache
// by itself and puts the vicesouls build of Vodka (or larp) or Darner beside the emulator; then PLAY starts it with the
// characters' models and sounds (GOJO SATORU for now). It asks only for what it cannot find.
//
// Build (any Windows 10/11, no SDK needed):
//   C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe /optimize+
//     /reference:System.Web.Extensions.dll /reference:System.IO.Compression.dll
//     /reference:System.IO.Compression.FileSystem.dll /out:vicesouls.exe vicesouls.cs
//
// What it does, nothing more:
//  - copies the vicesouls build (builds\vodka\vodka-vicesouls.exe or builds\darner\darner-vicesouls.exe, beside this
//    launcher) into the emulator's folder under that name, beside the emulator's own exe, which is never replaced (its
//    D3D12, DLSS and shader folders are used as they are);
//  - starts it with the emulator's own settings (Vodka: its launcher-config.json, as vodka-launcher.exe starts
//    vodka.exe, with the saves and the shader cache already there, so nothing is compiled again; Darner: `darner play`,
//    which keeps its own settings) and with the mod's files (characters\<name>\, data\);
//  - universal mode (builds\universal in the package: VISE and the vicesouls plugin): the player's OWN emulator is
//    used, whatever its version; INSTALL makes a folder vicesouls-universal\ beside it with a copy of its exe and
//    D3D12 runtime, VISE's loader (xinput1_4.dll) and the plugin, so the emulator's own folder and exe stay as they are
//    (started from there, nothing of the mod loads); PLAY starts the copy with the same settings;
//  - "Uninstall" deletes those copies again.
//  - updates: when the window opens, the latest release of bilelky/vicesouls is read from GitHub (one request,
//    nothing of the player's sent; update_check=0 in vicesouls.ini turns it off). A newer one is shown in a banner;
//    UPDATE downloads its zip, checks it against the release's SHA256SUMS.txt and copies it over this folder
//    (vicesouls.ini and the player's own files kept), then starts the new launcher. Nothing else is downloaded.
// Settings are kept in vicesouls.ini beside this exe (GojoLauncher.ini, the old name, is read once). Nothing is
// sent anywhere, no game file and no save is touched.
//
// License: GPL-3.0-or-later (part of vicesouls).

using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

static class Program
{
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern bool SetProcessDPIAware();

    /// What went wrong, beside the launcher (vicesouls-error.txt), for whoever reports it. Returns the file, null if not written.
    public static string Note(string during, Exception e)
    {
        string f = Path.Combine(Settings.Here, "vicesouls-error.txt");
        try { File.AppendAllText(f, DateTime.Now.ToString("s") + "  v" + Updater.Version + "  " + during + "\r\n" + e + "\r\n\r\n", new UTF8Encoding(false)); return f; }
        catch { return null; }
    }

    // STAThread belongs to Main: without it Windows' folder and file choosers never show and the window freezes (up to v1.6.1).
    [STAThread]
    static int Main(string[] args)
    {
        // The screen's real size (Launch.ScreenSize), and sharp text on scaled screens.
        try { SetProcessDPIAware(); } catch { }
        // --plan <file>: write what Play would do (command line, folder, variables) into <file> instead of doing it,
        // from the saved settings. For checking the launcher without starting the game.
        if (args.Length == 2 && args[0] == "--plan")
        {
            var s = Settings.Load();
            string error;
            var plan = Launch.MakePlan(s, out error);
            File.WriteAllText(args[1], plan != null ? plan.Describe() : "ERROR: " + error, new UTF8Encoding(false));
            return plan != null ? 0 : 1;
        }
        // --detect <file>: run INSTALL's search (nothing copied, nothing saved) and write what it found into <file>.
        if (args.Length >= 2 && args[0] == "--detect")
        {
            // --detect <file> <root>...: only those folders, without this PC's settings (tests of the walk).
            var test = args.Length > 2 ? args.Skip(2).ToList() : null;
            var found = Detect.Run(Files.PackageBuild(), test != null ? new Settings() : Settings.Load(), null, test);
            File.WriteAllText(args[1], found.Describe(), new UTF8Encoding(false));
            return 0;
        }
        // --install <file>: INSTALL's copy only (no search, no NVIDIA setting), from the saved settings; the result into
        // <file>. For checking the launcher's copies without its window.
        if (args.Length == 2 && args[0] == "--install")
        {
            var s = Settings.Load();
            string error = Launch.Install(s);
            File.WriteAllText(args[1], error == null ? "OK " + Files.PlayedExe(s) + (Launch.Installed(s) ? " installed" : " NOT installed") : "ERROR: " + error, new UTF8Encoding(false));
            return error == null ? 0 : 1;
        }
        // The launcher an update replaced, left as vicesouls.exe.old (a running exe can only be renamed).
        Updater.Cleanup();
        // --check-update <file>: the latest release and whether it is newer, into <file> (VICESOULS_UPDATE_URL: another
        // release description, for tests).
        if (args.Length == 2 && args[0] == "--check-update")
        {
            string error;
            var r = Updater.Latest(out error);
            File.WriteAllText(args[1], r == null ? "ERROR: " + error : r.Describe(), new UTF8Encoding(false));
            return r != null ? 0 : 1;
        }
        // --apply-update <file>: UPDATE without the window (no restart), the result into <file>.
        if (args.Length == 2 && args[0] == "--apply-update")
        {
            string error;
            var r = Updater.Latest(out error);
            if (r != null) error = Updater.Newer(r.Tag, Updater.Version) ? Updater.Apply(r, null) : "not newer: " + r.Tag;
            File.WriteAllText(args[1], error == null ? "OK " + r.Tag : "ERROR: " + error, new UTF8Encoding(false));
            return error == null ? 0 : 1;
        }
        // --play [character]: PLAY without the window (INSTALL's copy when needed, then the start), from the saved
        // settings; the character named is the one played from then on ("menu": the whole menu).
        if ((args.Length == 1 || args.Length == 2) && args[0] == "--play")
        {
            var s = Settings.Load();
            if (args.Length == 2 && args[1].Contains("+"))
            {
                // Several at once (--play sukuna+sukunatest, the player, 20/12: both SUKUNA to try every attack of each): for
                // this launch alone, the one picked in the window is kept.
                s.WholeMenu = false;
                s.Character = args[1].ToLowerInvariant();
            }
            else if (args.Length == 2)
            {
                s.WholeMenu = args[1] == "menu";
                if (!s.WholeMenu) s.Character = args[1].ToLowerInvariant();
                s.Save();
            }
            string error;
            var plan = Launch.MakePlan(s, out error);
            if (plan != null) error = Launch.Install(s) ?? Launch.Start(plan);
            if (error != null) File.WriteAllText(Path.Combine(Settings.Here, "play-error.txt"), error, new UTF8Encoding(false));
            return error == null ? 0 : 1;
        }
        // --remove <file>: Uninstall's deletion, from the saved settings.
        if (args.Length == 2 && args[0] == "--remove")
        {
            File.WriteAllText(args[1], Launch.Remove(Settings.Load()), new UTF8Encoding(false));
            return 0;
        }
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        // --shot <dir>: draw the window and the options into main.png and options.png (checking the layout).
        if (args.Length == 2 && args[0] == "--shot")
        {
            Settings.Quiet = true;
            using (var w = new MainWindow())
            {
                w.Show();
                Application.DoEvents();
                // With VICESOULS_UPDATE_URL: the update banner drawn too (read at once, not in the background).
                if (!string.IsNullOrEmpty(Environment.GetEnvironmentVariable("VICESOULS_UPDATE_URL")))
                {
                    string error;
                    var r = Updater.Latest(out error);
                    if (r != null) w.ShowUpdate(r);
                    Application.DoEvents();
                }
                Shot(w, Path.Combine(args[1], "main.png"));
                // Each character's side, when the package has him.
                foreach (var c in Characters.All())
                {
                    var his = w.Controls.Find(c.Folder, true).OfType<Button>().FirstOrDefault(b => b.Visible);
                    if (his == null) continue;
                    his.PerformClick();
                    Application.DoEvents();
                    Shot(w, Path.Combine(args[1], c.Folder + ".png"));
                }
                using (var o = new OptionsDialog(w.Current))
                {
                    o.Show();
                    Application.DoEvents();
                    Shot(o, Path.Combine(args[1], "options.png"));
                }
            }
            return 0;
        }
        Application.ThreadException += (o, e) =>
        {
            string f = Note("in the window", e.Exception);
            MessageBox.Show("Something went wrong: " + e.Exception.Message + (f != null ? "\r\n\r\nThe details are in " + f : ""), "vicesouls", MessageBoxButtons.OK, MessageBoxIcon.Error);
        };
        Application.Run(new MainWindow());
        return 0;
    }

    static void Shot(Form f, string file)
    {
        using (var bmp = new Bitmap(f.Width, f.Height))
        {
            f.DrawToBitmap(bmp, new Rectangle(0, 0, f.Width, f.Height));
            bmp.Save(file, System.Drawing.Imaging.ImageFormat.Png);
        }
    }
}

/// The two builds the package carries.
enum Build { Vodka, Darner }

/// What the player chose, kept in vicesouls.ini.
class Settings
{
    public Build Build = Build.Vodka;
    public string EmulatorDir = "";
    public string GameExe = "";
    public string Look = "bandeau";
    /// The character played (his folder's name): the game's menu is made for him alone, and he is played by himself.
    public string Character = "";
    /// The game's menu with every character installed in it (since 1.8.0, the player, 19/12: one version, all of them in the
    /// menu); unchecked, the one picked here alone. A new key: 1.7.0 wrote whole_menu=0 for everyone.
    public bool WholeMenu = true;
    /// The pictures of the window (--shot): nothing written.
    public static bool Quiet;
    public string Console = "";
    /// "" automatic (the Vodka profile's, else the screen's for Series X), "screen", or "WxH".
    public string Resolution = "";
    /// Vodka's saves folder and shader cache, found by INSTALL (empty: Vodka's launcher's own).
    public string DataDir = "";
    public string CacheDir = "";
    /// Set by INSTALL's search (2): settings from before it (the step-by-step launcher) go through INSTALL again.
    public int Installed;
    public bool SkipIntro = true;
    public bool CloseAfterStart = true;
    /// Universal mode chosen in the options when the package carries both ways (alone it is used anyway).
    public bool Universal;
    /// The latest release looked for when the window opens (update_check=0: never).
    public bool UpdateCheck = true;

    public static string Here { get { return AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\'); } }
    static string File_ { get { return Path.Combine(Here, "vicesouls.ini"); } }
    /// The settings file of the launcher before its name (GojoLauncher, v1.1.0): read when vicesouls.ini is not there yet.
    static string Old_ { get { return Path.Combine(Here, "GojoLauncher.ini"); } }

    public static Settings Load()
    {
        var s = new Settings();
        string from = File.Exists(File_) ? File_ : File.Exists(Old_) ? Old_ : null;
        if (from == null) return s;
        foreach (var raw in File.ReadAllLines(from))
        {
            int eq = raw.IndexOf('=');
            if (eq <= 0) continue;
            string k = raw.Substring(0, eq).Trim(), v = raw.Substring(eq + 1).Trim();
            switch (k)
            {
                case "build": s.Build = v == "darner" ? Build.Darner : Build.Vodka; break;
                case "emulator": s.EmulatorDir = v; break;
                case "game": s.GameExe = v; break;
                case "look": s.Look = v; break;
                case "character": s.Character = v; break;
                case "all_characters": s.WholeMenu = v == "1"; break;
                case "console": s.Console = v; break;
                case "resolution": s.Resolution = v; break;
                case "data": s.DataDir = v; break;
                case "cache": s.CacheDir = v; break;
                case "installed": int.TryParse(v, out s.Installed); break;
                case "skip_intro": s.SkipIntro = v != "0"; break;
                case "close_after_start": s.CloseAfterStart = v != "0"; break;
                case "universal": s.Universal = v == "1"; break;
                case "update_check": s.UpdateCheck = v != "0"; break;
            }
        }
        return s;
    }

    public void Save()
    {
        if (Quiet) return;
        var lines = new[]
        {
            "build=" + (Build == Build.Darner ? "darner" : "vodka"),
            "emulator=" + EmulatorDir,
            "game=" + GameExe,
            "look=" + Look,
            "character=" + Character,
            "all_characters=" + (WholeMenu ? "1" : "0"),
            "console=" + Console,
            "resolution=" + Resolution,
            "data=" + DataDir,
            "cache=" + CacheDir,
            "installed=" + Installed,
            "skip_intro=" + (SkipIntro ? "1" : "0"),
            "close_after_start=" + (CloseAfterStart ? "1" : "0"),
            "universal=" + (Universal ? "1" : "0"),
            "update_check=" + (UpdateCheck ? "1" : "0"),
        };
        try { File.WriteAllLines(File_, lines, new UTF8Encoding(false)); } catch { }
    }
}

/// The package's files and the emulator's.
static class Files
{
    /// GOJO's files (characters\gojo: models, sounds); one folder per character.
    public static string ModDir { get { return Path.Combine(Settings.Here, "characters", "gojo"); } }

    /// Files every character uses (data: the game's weapon list).
    public static string DataDir { get { return Path.Combine(Settings.Here, "data"); } }

    /// The build this package carries (Vodka when both or none; the universal plugin counts as Vodka).
    public static Build PackageBuild()
    {
        return !HasBuild(Build.Vodka) && File.Exists(Source(Build.Darner)) ? Build.Darner : Build.Vodka;
    }

    /// Whether the package can install for `b`: its build, or for Vodka the universal plugin.
    public static bool HasBuild(Build b)
    {
        return File.Exists(Source(b)) || (b == Build.Vodka && HasUniversal());
    }

    /// builds\universal: VISE (xinput1_4.dll, vise_core.dll, vise.ini, profiles\) and plugins\vicesouls.asi.
    public static string UniversalSource { get { return Path.Combine(Settings.Here, "builds", "universal"); } }

    public static bool HasUniversal()
    {
        string d = UniversalSource;
        return File.Exists(Path.Combine(d, "xinput1_4.dll")) && File.Exists(Path.Combine(d, "vise_core.dll"))
            && File.Exists(Path.Combine(d, "plugins", "vicesouls.asi"));
    }

    /// Whether `s` plays the universal way: Vodka (or larp), the plugin in the package, chosen or the only way.
    public static bool UseUniversal(Settings s)
    {
        return s.Build == Build.Vodka && HasUniversal() && (s.Universal || !File.Exists(Source(Build.Vodka)));
    }

    /// The universal mode's folder beside the emulator's exe.
    public static string UniversalDir(string emulatorDir) { return Path.Combine(emulatorDir ?? "", "vicesouls-universal"); }

    /// The file that marks that folder as ours (Uninstall deletes the folder only with it).
    public const string UniversalMark = "vicesouls-universal.txt";

    /// The exe PLAY starts: the copy of the player's emulator in the universal folder, or the vicesouls build.
    public static string PlayedExe(Settings s)
    {
        if (UseUniversal(s))
        {
            string own = EmulatorExe(s.Build, s.EmulatorDir);
            return Path.Combine(UniversalDir(s.EmulatorDir), own != null ? Path.GetFileName(own) : "vodka.exe");
        }
        return Path.Combine(s.EmulatorDir ?? "", OurExeName(s.Build));
    }

    /// Whether the file holds this ASCII text (the patched builds name their LARP_MOD_ variables, released ones don't).
    public static bool Carries(string path, string text)
    {
        byte[] want = Encoding.ASCII.GetBytes(text), all = File.ReadAllBytes(path);
        for (int i = 0; i + want.Length <= all.Length; i++)
        {
            if (all[i] != want[0]) continue;
            int k = 1;
            while (k < want.Length && all[i + k] == want[k]) k++;
            if (k == want.Length) return true;
        }
        return false;
    }

    /// The name shown for what is installed.
    public static string ShownName(Settings s) { return UseUniversal(s) ? "vicesouls-universal\\" : OurExeName(s.Build); }

    /// builds\vodka\shader-replace beside this launcher, when the package has it.
    public static string OwnShaderReplace()
    {
        string d = Path.Combine(Settings.Here, "builds", "vodka", "shader-replace");
        return Directory.Exists(d) && Directory.EnumerateFiles(d).Any() ? d : null;
    }

    public static string OurExeName(Build b) { return b == Build.Darner ? "darner-vicesouls.exe" : "vodka-vicesouls.exe"; }

    /// Its name before vicesouls (v1.1.0), removed by INSTALL and Uninstall.
    public static string OldExeName(Build b) { return b == Build.Darner ? "darner-gojo.exe" : "vodka-gojo.exe"; }

    /// The GOJO build carried by the package.
    public static string Source(Build b)
    {
        return Path.Combine(Settings.Here, "builds", b == Build.Darner ? "darner" : "vodka", OurExeName(b));
    }

    /// The emulator's own exe in `dir` (Vodka's vodka.exe, larp's larp.exe; Darner's darner.exe), null when none.
    public static string EmulatorExe(Build b, string dir)
    {
        if (string.IsNullOrEmpty(dir) || !Directory.Exists(dir)) return null;
        var names = b == Build.Darner ? new[] { "darner.exe" } : new[] { "vodka.exe", "larp.exe" };
        foreach (var n in names)
        {
            var p = Path.Combine(dir, n);
            if (File.Exists(p)) return p;
        }
        return null;
    }

    /// A look's preview: `previews\<name>.png` of the character's folder (v1.6.1), else the old `models\<name>.png`; read
    /// into memory, the file left free (Image.FromFile kept it open: v1.5.0 and v1.6.0 could not update over it).
    public static Image Preview(string characterDir, string vmdl)
    {
        string name = Path.GetFileNameWithoutExtension(vmdl) + ".png";
        foreach (var png in new[] { Path.Combine(characterDir, "previews", name), Path.Combine(characterDir, "models", name) })
        {
            if (!File.Exists(png)) continue;
            try
            {
                using (var ms = new MemoryStream(File.ReadAllBytes(png)))
                using (var img = Image.FromStream(ms))
                    return new Bitmap(img);
            }
            catch { }
        }
        return null;
    }

    public static string Sha256(string path)
    {
        using (var sha = SHA256.Create())
        using (var f = File.OpenRead(path))
            return BitConverter.ToString(sha.ComputeHash(f)).Replace("-", "");
    }

    /// GOJO's looks present in characters\gojo\models (the first is the default one).
    public static readonly string[,] Looks =
    {
        { "bandeau", "gojo.vmdl", "Blindfold" },
        { "yeux", "gojo-yeux.vmdl", "Eyes" },
        { "realiste", "gojo-realiste.vmdl", "Realistic" },
        { "tshirt", "gojo-tshirt.vmdl", "T-shirt" },
    };
}

/// A character the window shows when his files are there.
class Character
{
    public string Folder, Name, Pick, Info;
    /// Still being made: never the one picked by itself.
    public bool Draft;
    /// His models' names and what to write under their previews.
    public string[][] Shots;

    public string Dir { get { return Path.Combine(Settings.Here, "characters", Folder); } }
    public bool There { get { return Directory.Exists(Path.Combine(Dir, "models")); } }
}

static class Characters
{
    public static string Root { get { return Path.Combine(Settings.Here, "characters"); } }

    /// The one played: the one picked, else the first that is ready; none when no character is installed.
    public static Character Chosen(Settings s)
    {
        var there = All().Where(c => c.There).ToList();
        string first = (s.Character ?? "").Split('+')[0];
        return there.FirstOrDefault(c => c.Folder == first) ?? there.FirstOrDefault(c => !c.Draft) ?? there.FirstOrDefault();
    }

    public static List<Character> All()
    {
        const string alone = "In the game, F4 opens his menu: powers, keys, CUSTOM BATTLE.\r\n";
        return new List<Character>
        {
            new Character { Folder = "gojo", Name = "GOJO SATORU", Shots = new string[0][],
                Pick = "Click a look to start with it (LOOK in his menu switches in game)",
                Info = alone + "{LEFT} Blue   X Red   C Hollow Purple   V Teleport   F2 Infinity   (Shift and Ctrl: the stronger ones)" },
            new Character { Folder = "sukuna", Name = "RYOMEN SUKUNA",
                Shots = new[] { new[] { "sukuna", "Uniform" }, new[] { "sukuna-bare", "Shirt torn" }, new[] { "sukuna-jjk", "Kimono (CC)" }, new[] { "sukuna-jjk-heian", "Heian (CC)" } },
                Pick = "His looks: LOOK in his menu picks one",
                Info = alone + "{LEFT} Dismantle   X Cleave   C Open (Fuga)   Shift+C Malevolent Shrine   V Teleport   Ctrl+Shift+X Dash" },
            new Character { Folder = "goku", Name = "SON GOKU",
                Shots = new[] { new[] { "goku", "Base" }, new[] { "goku-ssj", "Super Saiyan" }, new[] { "goku-blue", "Blue" }, new[] { "goku-mui", "Ultra Instinct" } },
                Pick = "His forms: his menu, or TRANSFORM in game, picks one",
                Info = alone + "V Combo   {LEFT} Ki Blast   1 to 5 Techniques   Shift+C Transform   Shift+V Flight   B Recharge" },
            new Character { Folder = "vegeta", Name = "VEGETA",
                Shots = new[] { new[] { "vegeta", "Base" }, new[] { "vegeta-ssj", "Super Saiyan" }, new[] { "vegeta-evo", "Blue Evolution" }, new[] { "vegeta-ego", "Ultra Ego" } },
                Pick = "His forms: his menu, or TRANSFORM in game, picks one",
                Info = alone + "V Combo   {LEFT} Ki Blast   1 to 5 Techniques   Shift+C Transform   Shift+V Flight   B Recharge" },
            new Character { Folder = "jotaro", Name = "JOTARO KUJO",
                Shots = new[] { new[] { "jotaro", "Stardust Crusaders" }, new[] { "jotaro-2", "Sand, with a scarf" }, new[] { "jotaro-3", "Violet" }, new[] { "jotaro-6", "Without his coat" } },
                Pick = "His looks: his menu, or the TRANSFORM key in game, picks one",
                Info = alone + "V Combo   1 to 4 Techniques   5 Star Platinum   Shift+C Look   Shift+V Flight   B Recharge" },
            new Character { Folder = "dio", Name = "DIO",
                Shots = new[] { new[] { "dio", "Stardust Crusaders" }, new[] { "dio-4", "With a red cape" }, new[] { "dio-3", "Purple feathers" }, new[] { "dio-7", "Dark blue straps" } },
                Pick = "His looks: his menu, or the TRANSFORM key in game, picks one",
                Info = alone + "V Combo   1 to 4 Techniques   5 The World   Shift+C Look   Shift+V Flight   B Recharge" },
            // (He does not fly: it is not offered. His techniques are those of the form he is in.)
            new Character { Folder = "naruto", Draft = true, Name = "NARUTO UZUMAKI",
                Shots = new[] { new[] { "naruto", "Shippuden" }, new[] { "narutosage", "Sage Mode" }, new[] { "narutokurama", "Kurama Mode" }, new[] { "narutosix", "Six Paths" } },
                Pick = "His forms: his menu, or TRANSFORM in game, picks one",
                Info = alone + "V Combo   1 to 5 Techniques (Rasengan, Rasenshuriken...)   Shift+C Transform   B Recharge" },
            new Character { Folder = "hokage", Draft = true, Name = "NARUTO HOKAGE",
                Shots = new[] { new[] { "hokage", "Hokage" }, new[] { "hokagekurama", "Kurama Link Mode" }, new[] { "hokagebaryon", "Baryon Mode" } },
                Pick = "His forms: his menu, or TRANSFORM in game, picks one",
                Info = alone + "V Combo   1 to 5 Techniques (Rasengan, Rasenshuriken, Bijudama...)   Shift+C Transform   B Recharge" },
            // (In the order the player chose, 18/12: SHIPPUDEN first (his white shirt, in place of the Eternal Mangekyo since 19/12), his
            // perfect Susanoo last.)
            new Character { Folder = "sasuke", Draft = true, Name = "SASUKE UCHIHA",
                Shots = new[] { new[] { "sasuke", "Shippuden" }, new[] { "sasukewings", "Wings" }, new[] { "sasukerinnegan", "Rinnegan" }, new[] { "sasukeadult", "The Cape" }, new[] { "sasukesusanoo", "Susanoo" } },
                Pick = "His forms: his menu, or TRANSFORM in game, picks one",
                Info = alone + "V Combo   1 to 5 Techniques (Chidori, Amaterasu, Kagutsuchi...)   Shift+C Transform   B Recharge" },
            // SUKUNA as Jujutsu Kaisen Cursed Clash moves him (the player, 19/12): its story mode's moveset, its two looks of SUKUNA.
            new Character { Folder = "sukunatest", Draft = true, Name = "SUKUNA (CURSED CLASH MOD)",
                Shots = new[] { new[] { "sukuna-jjk", "Base Kimono" }, new[] { "sukuna-jjk-heian", "Heian" } },
                Pick = "His looks: OUTFITS in his menu picks one",
                Info = alone + "V Combo   1 to 5 Techniques (Dismantle, Axe Kick + Stamp, Cleave + Domain, Right Fist, Open)   B Recharge" },
        };
    }
}

/// What Play starts: the program, its folder, its arguments and the variables it gets.
class Plan
{
    public string Exe, Dir;
    public List<string> Args = new List<string>();
    public SortedDictionary<string, string> Env = new SortedDictionary<string, string>();
    public List<string> Notes = new List<string>();

    public string CommandLine()
    {
        return string.Join(" ", Args.Select(Quote));
    }

    public static string Quote(string a)
    {
        if (a.Length > 0 && a.IndexOfAny(new[] { ' ', '\t', '"' }) < 0) return a;
        var sb = new StringBuilder("\"");
        int slashes = 0;
        foreach (char c in a)
        {
            if (c == '\\') { slashes++; continue; }
            if (c == '"') { sb.Append('\\', slashes * 2 + 1); sb.Append('"'); slashes = 0; continue; }
            sb.Append('\\', slashes); slashes = 0; sb.Append(c);
        }
        sb.Append('\\', slashes * 2);
        sb.Append('"');
        return sb.ToString();
    }

    public string Describe()
    {
        var sb = new StringBuilder();
        sb.AppendLine("exe: " + Exe);
        sb.AppendLine("dir: " + Dir);
        sb.AppendLine("args: " + CommandLine());
        foreach (var kv in Env) sb.AppendLine("env: " + kv.Key + "=" + kv.Value);
        foreach (var n in Notes) sb.AppendLine("note: " + n);
        return sb.ToString();
    }
}

static class Launch
{
    /// The mod's own variables (prefix LARP_ or DARNER_): the menu, GOJO's models when there, his sounds.
    static Dictionary<string, string> ModVariables(Settings s, string prefix, List<string> notes)
    {
        var v = new Dictionary<string, string>();
        v[prefix + "MOD_MENU"] = "1";
        // Each character is installed apart: any of them draws, GOJO's files there or not.
        v[prefix + "MOD_CHARACTERS"] = Characters.Root;
        if (Characters.All().Any(c => c.There)) v[prefix + "MOD_MODELS"] = "1";
        else notes.Add("characters\\: no character installed, the menu opens, with nobody to play.");
        // The menu made for the one picked; without it, the whole menu.
        var chosen = Characters.Chosen(s);
        if (chosen != null && !s.WholeMenu) v[prefix + "MOD_CHARACTER"] = chosen.Folder;
        // Several named, all installed: the menu offers each of them (chosen.rs).
        if (!s.WholeMenu && (s.Character ?? "").Contains("+")
            && s.Character.Split('+').All(f => Characters.All().Any(c => c.There && c.Folder == f)))
            v[prefix + "MOD_CHARACTER"] = s.Character;
        // The characters' keys, chosen in the menu in game (KEYS): kept here, beside vicesouls.ini.
        if (prefix == "LARP_") v[prefix + "MOD_KEYS"] = Path.Combine(Settings.Here, "vicesouls-keys.toml");
        string models = Path.Combine(Files.ModDir, "models");
        string[] keys = { "MOD_MODEL", "MOD_MODEL_EYES", "MOD_MODEL_REAL", "MOD_MODEL_TSHIRT" };
        for (int i = 0; i < 4; i++)
        {
            string f = Path.Combine(models, Files.Looks[i, 1]);
            if (File.Exists(f)) v[prefix + keys[i]] = f;
        }
        if (v.ContainsKey(prefix + "MOD_MODEL"))
        {
                v[prefix + "MOD_MODEL_LOOK"] = s.Look;
        }
        // The weapon list: GOJO's Domain ends on a shotgun head burst, its shotgun taken from there (without it, no burst).
        string weapons = Path.Combine(Files.DataDir, "weapons.tsv");
        if (File.Exists(weapons)) v[prefix + "MOD_MENU_WEAPONS"] = weapons;
        else notes.Add("data\\weapons.tsv is missing: the Domain (Shift+C) ends without its head burst.");
        string sounds = Path.Combine(Files.ModDir, "sounds");
        if (Directory.Exists(sounds)) v[prefix + "GOJO_SOUNDS"] = sounds;

        return v;
    }

    /// Vodka's launcher settings (launcher-config.json beside vodka-launcher.exe, else in %APPDATA%\app.skuza.vodka),
    /// null when there are none.
    public static Dictionary<string, object> VodkaConfig(string emulatorDir, out string where)
    {
        where = null;
        var candidates = new List<string> { Path.Combine(emulatorDir, "launcher-config.json") };
        string appdata = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        candidates.Add(Path.Combine(appdata, "app.skuza.vodka", "launcher-config.json"));
        if (Directory.Exists("F:\\UserData")) candidates.Insert(1, Path.Combine("F:\\UserData", "larp-launcher", "launcher-config.json"));
        foreach (var c in candidates)
        {
            if (!File.Exists(c)) continue;
            try
            {
                var o = new JavaScriptSerializer { MaxJsonLength = int.MaxValue }.DeserializeObject(File.ReadAllText(c)) as Dictionary<string, object>;
                if (o != null) { where = c; return o; }
            }
            catch { }
        }
        return null;
    }

    static string Str(Dictionary<string, object> o, string section, string key)
    {
        object sec;
        if (o == null || !o.TryGetValue(section, out sec)) return null;
        var d = sec as Dictionary<string, object>;
        object v;
        if (d == null || !d.TryGetValue(key, out v) || v == null) return null;
        if (v is bool) return (bool)v ? "1" : "0";
        var str = Convert.ToString(v, System.Globalization.CultureInfo.InvariantCulture);
        return string.IsNullOrEmpty(str) ? null : str;
    }

    /// The overlay theme as vodka-launcher.exe passes it: "preset;key=value;..." ("ember" by default).
    static string Theme(Dictionary<string, object> cfg)
    {
        object t;
        var parts = new List<string>();
        var d = cfg != null && cfg.TryGetValue("theme", out t) ? t as Dictionary<string, object> : null;
        object preset, colors;
        parts.Add(d != null && d.TryGetValue("preset", out preset) && preset != null ? preset.ToString() : "ember");
        var c = d != null && d.TryGetValue("colors", out colors) ? colors as Dictionary<string, object> : null;
        if (c != null) foreach (var kv in c.OrderBy(k => k.Key, StringComparer.Ordinal)) parts.Add(kv.Key + "=" + kv.Value);
        return string.Join(";", parts);
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern int GetSystemMetrics(int index);

    /// The primary screen's real size ("2560x1440"; the process is DPI aware, see Main).
    public static string ScreenSize()
    {
        int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
        return w > 0 && h > 0 ? w + "x" + h : null;
    }

    static string RuntimeDir(string root, string gameDir, string name, string marker)
    {
        foreach (var b in new[] { root, gameDir })
        {
            if (string.IsNullOrEmpty(b)) continue;
            var d = Path.Combine(b, name);
            if (File.Exists(Path.Combine(d, marker))) return d;
        }
        return null;
    }

    public static Plan MakePlan(Settings s, out string error)
    {
        error = null;
        var plan = new Plan();
        string dir = s.EmulatorDir;
        if (Files.EmulatorExe(s.Build, dir) == null)
        {
            error = s.Build == Build.Darner ? "No darner.exe in the emulator folder." : "No vodka.exe (or larp.exe) in the emulator folder.";
            return null;
        }
        if (!File.Exists(s.GameExe))
        {
            error = "The game (game_scarlett_master.exe) was not found.";
            return null;
        }
        bool universal = Files.UseUniversal(s);
        plan.Exe = Files.PlayedExe(s);
        plan.Dir = universal ? Files.UniversalDir(dir) : dir;
        if (universal) plan.Notes.Add("Universal mode: your own " + Path.GetFileName(Files.EmulatorExe(s.Build, dir)) + " with the vicesouls plugin (VISE), from " + plan.Dir);
        if (s.Build == Build.Darner)
        {
            // `darner play` keeps only the DARNER_ variables it knows; the mod's go through --set, which it keeps.
            plan.Args.Add("play");
            plan.Args.Add(s.GameExe);
            foreach (var kv in ModVariables(s, "DARNER_", plan.Notes).OrderBy(k => k.Key))
            {
                plan.Args.Add("--set");
                plan.Args.Add(kv.Key + "=" + kv.Value);
            }
            return plan;
        }
        // Vodka (and larp): started as vodka-launcher.exe starts vodka.exe, with its saved folders and options.
        string where = null;
        var cfg = VodkaConfig(dir, out where);
        plan.Notes.Add(where != null ? "Vodka settings: " + where : "No Vodka launcher settings found: Vodka's defaults.");
        string gameDir = Path.GetDirectoryName(s.GameExe);
        string appBase = where != null ? Path.GetDirectoryName(where)
            : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "app.skuza.vodka");
        var env = plan.Env;
        env["LARP_LOG"] = "info";
        env["NO_COLOR"] = "1";
        env["LARP_GAME_DIR"] = gameDir;
        env["LARP_CACHE_DIR"] = !string.IsNullOrEmpty(s.CacheDir) ? s.CacheDir : (Str(cfg, "paths", "cacheDir") ?? Path.Combine(appBase, "cache"));
        // The replacement shaders of the Vodka version the GOJO build is made from, carried by the package: a newer or
        // older Vodka beside it then changes nothing (else the user's own, as vodka-launcher.exe finds them).
        string replace = Files.OwnShaderReplace();
        if (replace == null) replace = Str(cfg, "paths", "shaderReplace");
        if (string.IsNullOrEmpty(replace) || !Directory.Exists(replace)) replace = Path.Combine(dir, "shader-replace");
        if (Directory.Exists(replace)) env["LARP_SHADER_REPLACE"] = replace;
        else plan.Notes.Add("No shader-replace folder beside vodka.exe: extract the whole vodka-win64.zip.");
        string data = !string.IsNullOrEmpty(s.DataDir) ? s.DataDir : Str(cfg, "paths", "dataDir");
        if (string.IsNullOrEmpty(data))
        {
            string packaged = Path.Combine(gameDir, "data");
            data = Directory.Exists(packaged) ? packaged : Path.Combine(appBase, "data");
        }
        env["LARP_DATA_DIR"] = data;
        env["LARP_DLSS_PATH"] = RuntimeDir(dir, gameDir, "dlss", "nvngx_dlss.dll") ?? Path.Combine(dir, "dlss");
        env["LARP_FSR_PATH"] = RuntimeDir(dir, gameDir, "fsr", "amd_fidelityfx_loader_dx12.dll") ?? Path.Combine(dir, "fsr");
        string sl = RuntimeDir(dir, gameDir, "streamline", "sl.interposer.dll");
        if (sl != null) env["LARP_STREAMLINE_DIR"] = sl;
        string bindings = Str(cfg, "paths", "bindings");
        if (string.IsNullOrEmpty(bindings) && File.Exists(Path.Combine(gameDir, "bindings.ini"))) bindings = Path.Combine(gameDir, "bindings.ini");
        // Universal mode starts a copy in a folder of its own: the bindings Vodka reads beside its exe are named.
        if (string.IsNullOrEmpty(bindings) && universal && File.Exists(Path.Combine(dir, "bindings.ini"))) bindings = Path.Combine(dir, "bindings.ini");
        if (!string.IsNullOrEmpty(bindings)) env["LARP_MNK_BINDINGS"] = bindings;
        // Every launch option vodka-launcher.exe passes (process.rs of v0.4.15), as the player saved them there; with no
        // saved profile, its defaults (config.rs): the game then starts exactly as from Vodka's own launcher.
        string console = !string.IsNullOrEmpty(s.Console) ? s.Console : (Str(cfg, "launch", "console") ?? "series-x");
        Func<string, string, string> opt = (k, d) => Str(cfg, "launch", k) ?? d;
        // Resolution: the profile's when it names one; else, for Series X, the screen's own (as play-vodka.ps1 did).
        string resolution = !string.IsNullOrEmpty(s.Resolution) ? s.Resolution : opt("resolution", "default");
        if (resolution == "screen" || resolution == "default" && Str(cfg, "launch", "resolution") == null && console == "series-x") resolution = ScreenSize();
        if (resolution != null && resolution != "default") env["LARP_RESOLUTION"] = resolution;
        if (opt("dlssPreset", "default") != "default") env["LARP_DLSS_PRESET"] = opt("dlssPreset", "default");
        string int8 = opt("dlssInt8", "off");
        if (int8 != "off")
        {
            env["LARP_DLSS_INT8"] = int8;
            env["LARP_DLSS_INT8_DIR"] = RuntimeDir(dir, gameDir, "dlss-int8", "dlssg_sm86.dll") ?? Path.Combine(dir, "dlss-int8");
        }
        var owned = new List<string>();
        if (opt("ultimateEdition", "0") == "1") owned.Add("9PN4LLBR8RCH");
        if (opt("viceCityPack", "0") == "1") owned.Add("9PLVSSH8849X");
        if (owned.Count > 0) env["LARP_OWNED"] = string.Join(",", owned);
        env["LARP_RT"] = opt("rt", "hardware");
        env["LARP_SUBRENDER_WORKERS"] = opt("subrenderWorkers", "8");
        env["LARP_LAZY_PIPELINES"] = opt("lazyPipelines", "0");
        env["LARP_PERF_OVERLAY"] = opt("perfOverlay", "0");
        env["LARP_ULTRAWIDE"] = opt("ultrawide", "0");
        if (opt("dsTriggers", "1") == "0") env["LARP_DS_TRIGGERS"] = "0";
        if (opt("dsHaptics", "1") == "0") env["LARP_DS_HAPTICS"] = "0";
        string strength = opt("dsTriggerStrength", "strong");
        if (new[] { "strong", "medium", "weak", "off" }.Contains(strength)) env["LARP_DS_TRIGGER_STRENGTH"] = strength;
        string lightbar = opt("dsLightbar", "dynamic");
        if (lightbar != "dynamic" && lightbar.Length > 0) env["LARP_DS_LIGHTBAR"] = lightbar;
        if (Str(cfg, "launch", "mipBias") != null) env["LARP_MIP_BIAS"] = Str(cfg, "launch", "mipBias");
        if (Str(cfg, "launch", "dstorageCacheGb") != null) env["LARP_DSTORAGE_CACHE_GB"] = Str(cfg, "launch", "dstorageCacheGb");
        string mfg = Str(cfg, "launch", "mfgUnlocker");
        if (opt("useMfgUnlocker", "1") == "1" && !string.IsNullOrEmpty(mfg) && File.Exists(mfg)) env["LARP_MFG_UNLOCKER"] = mfg;
        env["LARP_OVERLAY_THEME"] = Theme(cfg);
        foreach (var kv in ModVariables(s, "LARP_", plan.Notes)) env[kv.Key] = kv.Value;
        plan.Args.Add("run");
        plan.Args.Add(s.GameExe);
        plan.Args.Add("--execute");
        plan.Args.Add("--console");
        plan.Args.Add(console);
        foreach (var b in new[] { new[] { "streamBudget", "--stream-budget" }, new[] { "cardBudget", "--card-budget" } })
        {
            string v = Str(cfg, "launch", b[0]);
            if (v != null) { plan.Args.Add(b[1]); plan.Args.Add(v); }
        }
        plan.Args.Add("--");
        bool skip = Str(cfg, "launch", "skipIntro") != "0" && s.SkipIntro;
        if (skip) plan.Args.Add("-skipToIIS");
        if (!File.Exists(Path.Combine(dir, "D3D12", "D3D12Core.dll")))
            plan.Notes.Add("No D3D12\\D3D12Core.dll beside vodka.exe: install Vodka's components in its launcher first.");
        return plan;
    }

    /// Copies the vicesouls build into the emulator folder when it is missing or differs (and removes the copy made
    /// under its old name). Returns an error or null.
    public static string Install(Settings s)
    {
        if (Files.UseUniversal(s)) return InstallUniversal(s);
        string src = Files.Source(s.Build);
        if (!File.Exists(src)) return "The vicesouls build is missing from this package: " + src;
        string dst = Path.Combine(s.EmulatorDir, Files.OurExeName(s.Build));
        try
        {
            if (!File.Exists(dst) || Files.Sha256(dst) != Files.Sha256(src)) File.Copy(src, dst, true);
            string old = Path.Combine(s.EmulatorDir, Files.OldExeName(s.Build));
            if (File.Exists(old)) try { File.Delete(old); } catch { }
            return null;
        }
        catch (Exception e)
        {
            return "Could not copy " + Files.OurExeName(s.Build) + " into " + s.EmulatorDir + ": " + e.Message;
        }
    }

    /// Copies `from` into `to` when missing or different. Returns whether it copied.
    static bool CopyIfDifferent(string from, string to)
    {
        if (File.Exists(to) && new FileInfo(to).Length == new FileInfo(from).Length && Files.Sha256(to) == Files.Sha256(from)) return false;
        Directory.CreateDirectory(Path.GetDirectoryName(to));
        File.Copy(from, to, true);
        return true;
    }

    /// Universal mode: vicesouls-universal\ beside the emulator, with a copy of its exe and its D3D12 runtime (the exe
    /// finds it beside itself), and the package's VISE and plugin. The emulator's own folder is not changed otherwise.
    static string InstallUniversal(Settings s)
    {
        string own = Files.EmulatorExe(s.Build, s.EmulatorDir);
        if (own == null) return "No vodka.exe (or larp.exe) in the emulator folder.";
        // A patched build (ours) already carries the mod: with the plugin it would run twice.
        if (Files.Carries(own, "LARP_MOD_MENU"))
            return Path.GetFileName(own) + " in " + s.EmulatorDir + " is a patched build that already carries the mod: universal mode needs Vodka as released. Pick your official Vodka folder in Options.";
        string dir = Files.UniversalDir(s.EmulatorDir);
        try
        {
            Directory.CreateDirectory(dir);
            File.WriteAllText(Path.Combine(dir, Files.UniversalMark),
                "Made by the vicesouls launcher (universal mode): a copy of " + Path.GetFileName(own) + " with VISE and the vicesouls plugin.\r\n" +
                "Your emulator beside this folder is unchanged. The launcher's Uninstall deletes this folder.\r\n", new UTF8Encoding(false));
            CopyIfDifferent(own, Path.Combine(dir, Path.GetFileName(own)));
            string d3d = Path.Combine(s.EmulatorDir, "D3D12");
            if (Directory.Exists(d3d))
                foreach (var f in Directory.GetFiles(d3d)) CopyIfDifferent(f, Path.Combine(dir, "D3D12", Path.GetFileName(f)));
            string src = Files.UniversalSource;
            foreach (var f in Directory.GetFiles(src, "*", SearchOption.AllDirectories))
                CopyIfDifferent(f, Path.Combine(dir, f.Substring(src.Length + 1)));
            // The mod's settings also beside the plugin (it reads them at start; a variable it is given wins): they reach
            // it even from an emulator of the larp family that would not keep LARP_ variables it does not know.
            var lines = new List<string> { "# Written by the vicesouls launcher at each INSTALL and PLAY (the look chosen, the package's files)." };
            foreach (var kv in ModVariables(s, "LARP_", new List<string>()).OrderBy(k => k.Key)) lines.Add(kv.Key + "=" + kv.Value);
            File.WriteAllLines(Path.Combine(dir, "plugins", "vicesouls.env"), lines, new UTF8Encoding(false));
            return null;
        }
        catch (Exception e)
        {
            return "Could not make " + dir + ": " + e.Message;
        }
    }

    public static string Start(Plan p)
    {
        try
        {
            var psi = new ProcessStartInfo(p.Exe, p.CommandLine()) { UseShellExecute = false, WorkingDirectory = p.Dir };
            // The emulators keep LARP_ / DARNER_ variables they get: none left from elsewhere.
            foreach (DictionaryEntry e in Environment.GetEnvironmentVariables())
            {
                string k = (string)e.Key;
                if (k.StartsWith("LARP_", StringComparison.OrdinalIgnoreCase) || k.StartsWith("DARNER_", StringComparison.OrdinalIgnoreCase))
                    psi.EnvironmentVariables.Remove(k);
            }
            foreach (var kv in p.Env) psi.EnvironmentVariables[kv.Key] = kv.Value;
            Process.Start(psi);
            return null;
        }
        catch (Exception e)
        {
            return "Could not start " + p.Exe + ": " + e.Message;
        }
    }

    /// Vodka keeps NVIDIA's shader heap setting per program name (`vodka nvprofile`, as vodka-launcher.exe runs it
    /// before Play): run for vodka-gojo.exe too. Exit 0 set, 1 failed, 2 needs administrator rights, 3 not NVIDIA.
    /// Returns the exit code, -1 when it could not run.
    public static int NvProfile(string exe, bool elevated)
    {
        try
        {
            var psi = new ProcessStartInfo(exe, "nvprofile") { WorkingDirectory = Path.GetDirectoryName(exe) };
            if (elevated) { psi.UseShellExecute = true; psi.Verb = "runas"; psi.WindowStyle = ProcessWindowStyle.Hidden; }
            else { psi.UseShellExecute = false; psi.CreateNoWindow = true; }
            using (var p = Process.Start(psi))
            {
                if (!p.WaitForExit(30000)) return -1;
                return p.ExitCode;
            }
        }
        catch { return -1; }
    }

    /// Whether the GOJO build in the emulator folder is this package's.
    public static bool Installed(Settings s)
    {
        try
        {
            if (Files.UseUniversal(s))
            {
                string own = Files.EmulatorExe(s.Build, s.EmulatorDir), dir = Files.UniversalDir(s.EmulatorDir);
                string asi = Path.Combine(dir, "plugins", "vicesouls.asi"), srcAsi = Path.Combine(Files.UniversalSource, "plugins", "vicesouls.asi");
                string copy = own != null ? Path.Combine(dir, Path.GetFileName(own)) : null;
                return s.Installed == 2 && own != null && File.Exists(s.GameExe) && File.Exists(copy) && File.Exists(asi)
                    && File.Exists(Path.Combine(dir, "xinput1_4.dll")) && Files.Sha256(asi) == Files.Sha256(srcAsi)
                    && new FileInfo(copy).Length == new FileInfo(own).Length && Files.Sha256(copy) == Files.Sha256(own);
            }
            string dst = Path.Combine(s.EmulatorDir ?? "", Files.OurExeName(s.Build)), src = Files.Source(s.Build);
            return s.Installed == 2 && File.Exists(dst) && File.Exists(src) && File.Exists(s.GameExe) && new FileInfo(dst).Length == new FileInfo(src).Length
                && Files.Sha256(dst) == Files.Sha256(src);
        }
        catch { return false; }
    }

    /// Deletes our copies from the emulator folder (and those under the old name).
    public static string Remove(Settings s)
    {
        var removed = new List<string>();
        foreach (Build b in new[] { Build.Vodka, Build.Darner })
        {
            foreach (string name in new[] { Files.OurExeName(b), Files.OldExeName(b) })
            {
                string f = Path.Combine(s.EmulatorDir, name);
                if (!File.Exists(f)) continue;
                try { File.Delete(f); removed.Add(name); }
                catch (Exception e) { return "Could not delete " + f + ": " + e.Message; }
            }
        }
        string u = Files.UniversalDir(s.EmulatorDir);
        if (File.Exists(Path.Combine(u, Files.UniversalMark)))
        {
            try { Directory.Delete(u, true); removed.Add("vicesouls-universal\\"); }
            catch (Exception e) { return "Could not delete " + u + ": " + e.Message; }
        }
        return removed.Count == 0 ? "Nothing to remove: no vicesouls copy in " + s.EmulatorDir + "." : "Removed " + string.Join(", ", removed) + ". The emulator is as it was.";
    }
}

/// What INSTALL found. A null path: not found (the user is asked for it).
class Found
{
    public string EmulatorDir, GameExe, DataDir, CacheDir;
    public long SavesBytes;
    public int CachedPipelines;
    public List<string> Log = new List<string>();

    public string Describe()
    {
        var sb = new StringBuilder();
        sb.AppendLine("emulator: " + (EmulatorDir ?? "(not found)"));
        sb.AppendLine("game: " + (GameExe ?? "(not found)"));
        sb.AppendLine("saves: " + (DataDir ?? "(none)") + " (" + SavesBytes + " bytes of saves)");
        sb.AppendLine("cache: " + (CacheDir ?? "(none)") + " (" + CachedPipelines + " pipelines)");
        foreach (var l in Log) sb.AppendLine("log: " + l);
        return sb.ToString();
    }
}

/// INSTALL's search: the places the emulators and their launchers write down first, then a walk of the drives (a few
/// folders deep, at most ~30 s) for vodka.exe / darner.exe, game_scarlett_master.exe, saves (7952987A) and shader caches
/// (a folder holding `pipelines` and `shaders`).
static class Detect
{
    static readonly HashSet<string> Skip = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
    {
        "Windows", "ProgramData", "$Recycle.Bin", "System Volume Information",
        "Recovery", "PerfLogs", "$WinREAgent", "node_modules", ".git", "target", "WinSxS", "pipelines", "shaders", "images",
        "dstorage", "Temp", "Microsoft", "Packages", "WindowsApps", "steamapps",
    };

    public delegate void Report(int percent, string step);

    /// `roots`: the folders to walk in place of the user's folders and drives (tests), null for those.
    public static Found Run(Build b, Settings s, Report report, IList<string> roots = null)
    {
        bool testing = roots != null;
        var f = new Found();
        Report say = report ?? delegate { };
        string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        string roaming = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);

        // 1. What is written down: our own settings, Vodka's launcher settings.
        say(5, "Reading your emulator's settings...");
        var emus = new List<string>();
        var games = new List<string>();
        var datas = new List<string>();
        var caches = new List<string>();
        if (!string.IsNullOrEmpty(s.EmulatorDir)) emus.Add(s.EmulatorDir);
        if (!string.IsNullOrEmpty(s.GameExe)) games.Add(s.GameExe);
        if (!string.IsNullOrEmpty(s.DataDir)) datas.Add(s.DataDir);
        if (!string.IsNullOrEmpty(s.CacheDir)) caches.Add(s.CacheDir);
        string where = null;
        var cfg = testing ? null : Launch.VodkaConfig(Settings.Here, out where);
        foreach (var dir in new[] { Path.Combine(roaming, "app.skuza.vodka") })
        {
            if (cfg != null || testing) break;
            cfg = Launch.VodkaConfig(dir, out where);
        }
        string configEmu = null;
        if (cfg != null)
        {
            configEmu = Remember(cfg, where, f, emus, games, datas, caches);
        }
        if (!testing)
        foreach (var n in new[] { "larp", "vodka", "darner" })
        {
            datas.Add(Path.Combine(local, n, "data"));
            caches.Add(Path.Combine(local, n, "cache"));
        }
        if (!testing)
        {
            datas.Add(Path.Combine(roaming, "app.skuza.vodka", "data"));
            caches.Add(Path.Combine(roaming, "app.skuza.vodka", "cache"));
        }

        // 2. The drives, unless the emulator and the game are already known.
        bool knowEmu = emus.Any(d => Files.EmulatorExe(b, d) != null), knowGame = games.Any(File.Exists);
        bool walk = testing || !(knowEmu && knowGame && Acceptable(b, s));
        if (walk)
        {
            if (!testing)
            {
            roots = new List<string>();
            foreach (var sf in new[] { Environment.SpecialFolder.Desktop, Environment.SpecialFolder.MyDocuments })
                roots.Add(Environment.GetFolderPath(sf));
            string user = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
            roots.Add(Path.Combine(user, "Downloads"));
            roots.Add(Path.Combine(local, "Programs"));
            foreach (var d in DriveInfo.GetDrives())
            {
                // External USB disks too (games are often kept there); not network drives.
                try { if ((d.DriveType == DriveType.Fixed || d.DriveType == DriveType.Removable) && d.IsReady) roots.Add(d.RootDirectory.FullName); } catch { }
            }
            }
            // 90 s at most in all; each folder or drive gets its share of what is left (at least 8 s), so one big drive
            // does not leave the next unseen.
            var clock = Stopwatch.StartNew();
            var list = roots.Where(Directory.Exists).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
            int seen = 0;
            for (int r = 0; r < list.Count; r++)
            {
                string root = list[r];
                double left = 90 - clock.Elapsed.TotalSeconds;
                if (left <= 0) { f.Log.Add("no time left for " + root); break; }
                double until = clock.Elapsed.TotalSeconds + Math.Max(8, left / (list.Count - r));
                // Folders named like the emulators or the game (Hot) are looked into first and deeper (7 levels, else 4).
                var hot = new Queue<KeyValuePair<string, int>>();
                var queue = new Queue<KeyValuePair<string, int>>();
                queue.Enqueue(new KeyValuePair<string, int>(root, 0));
                while (hot.Count > 0 || queue.Count > 0)
                {
                    bool fromHot = hot.Count > 0;
                    if (clock.Elapsed.TotalSeconds > until) { f.Log.Add("time share over in " + root); break; }
                    var kv = fromHot ? hot.Dequeue() : queue.Dequeue();
                    string dir = kv.Key;
                    if (++seen % 200 == 0)
                        say(10 + Math.Min(60, (int)(clock.Elapsed.TotalSeconds * 0.7) + r * 60 / Math.Max(1, list.Count)), "Looking for " + (b == Build.Darner ? "Darner" : "Vodka") + ", the game, your saves and shaders...  " + Short(dir));
                    foreach (var n in new[] { "vodka.exe", "larp.exe", "darner.exe" })
                        if (File.Exists(Path.Combine(dir, n))) emus.Add(dir);
                    if (File.Exists(Path.Combine(dir, "game_scarlett_master.exe"))) games.Add(Path.Combine(dir, "game_scarlett_master.exe"));
                    if (Directory.Exists(Path.Combine(dir, "7952987A", "saves"))) datas.Add(dir);
                    if (Directory.Exists(Path.Combine(dir, "pipelines")) && Directory.Exists(Path.Combine(dir, "shaders"))) caches.Add(dir);
                    bool keyword = fromHot || Hot(Path.GetFileName(dir));
                    if (kv.Value >= (keyword ? 7 : 4)) continue;
                    string[] subs;
                    try { subs = Directory.GetDirectories(dir); } catch { continue; }
                    foreach (var sub in subs)
                    {
                        string name = Path.GetFileName(sub);
                        if (Skip.Contains(name) || name.StartsWith(".")) continue;
                        try { if ((File.GetAttributes(sub) & FileAttributes.ReparsePoint) != 0) continue; } catch { continue; }
                        (keyword || Hot(name) ? hot : queue).Enqueue(new KeyValuePair<string, int>(sub, kv.Value + 1));
                    }
                }
            }
            f.Log.Add("walked " + seen + " folders in " + clock.Elapsed.TotalSeconds.ToString("0.0") + " s");
        }

        // 3. The best of each.
        say(75, "Choosing your " + (b == Build.Darner ? "Darner" : "Vodka") + " folder and the game...");
        // The one Vodka's launcher uses wins; else the most complete install. A package that plays the universal way
        // needs a Vodka as released: one already patched with the mod comes last (taken only when there is no other).
        bool universal = b == Build.Vodka && Files.HasUniversal() && !File.Exists(Files.Source(Build.Vodka));
        f.EmulatorDir = emus.Where(d => Files.EmulatorExe(b, d) != null && d.IndexOf("\\target\\", StringComparison.OrdinalIgnoreCase) < 0)
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .OrderByDescending(d => EmulatorScore(b, d) + (configEmu != null && string.Equals(d.TrimEnd('\\'), configEmu.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase) ? 100 : 0)
                - (universal && Patched(b, d) ? 1000 : 0))
            .FirstOrDefault();
        // A portable Vodka keeps its launcher-config.json beside it: its game, saves and cache come first.
        if (b == Build.Vodka && f.EmulatorDir != null && File.Exists(Path.Combine(f.EmulatorDir, "launcher-config.json")))
        {
            string w2;
            var c2 = Launch.VodkaConfig(f.EmulatorDir, out w2);
            if (c2 != null && w2 != where)
            {
                var g2 = new List<string>();
                Remember(c2, w2, f, new List<string>(), g2, datas, caches);
                games.InsertRange(0, g2);
            }
        }
        f.GameExe = games.Where(File.Exists).FirstOrDefault();
        if (b == Build.Vodka)
        {
            say(82, "Finding your saves...");
            if (f.GameExe != null) datas.Add(Path.Combine(Path.GetDirectoryName(f.GameExe), "data"));
            if (f.EmulatorDir != null) { datas.Add(Path.Combine(f.EmulatorDir, "data")); datas.Add(f.EmulatorDir.TrimEnd('\\') + "-data"); }
            // The saves in play: among the folders holding a real progression (at least half the biggest, so a new game
            // started by mistake does not count), the one written last; copies (a "backup" in the path) only when
            // nothing else; the same saves reached two ways (a junction): Vodka's or larp's own folder first.
            var seen = datas.Distinct(StringComparer.OrdinalIgnoreCase).Select(d => new { d, n = SavesBytes(d), t = SavesTime(d) }).Where(x => x.n > 0).ToList();
            long most = seen.Count > 0 ? seen.Max(x => x.n) : 0;
            var pick = seen.Where(x => x.n * 2 >= most)
                .OrderBy(x => x.d.IndexOf("backup", StringComparison.OrdinalIgnoreCase) >= 0 ? 1 : 0)
                .ThenByDescending(x => x.t).ThenByDescending(x => Mine(x.d)).FirstOrDefault();
            if (pick != null) { f.DataDir = pick.d; f.SavesBytes = pick.n; }
            say(90, "Finding your shader cache (so nothing is compiled again)...");
            foreach (var c in caches.Distinct(StringComparer.OrdinalIgnoreCase))
            {
                if (c.IndexOf("darner", StringComparison.OrdinalIgnoreCase) >= 0 || c.IndexOf("victory", StringComparison.OrdinalIgnoreCase) >= 0 && c.IndexOf("vodka", StringComparison.OrdinalIgnoreCase) < 0) continue;
                int n = Pipelines(c);
                if (n > f.CachedPipelines) { f.CachedPipelines = n; f.CacheDir = c; }
            }
        }
        say(95, "Found everything I could.");
        return f;
    }

    /// Vodka launcher settings: their exe's folder (returned), game, saves and cache become candidates.
    static string Remember(Dictionary<string, object> cfg, string where, Found f, List<string> emus, List<string> games, List<string> datas, List<string> caches)
    {
        f.Log.Add("Vodka launcher settings: " + where);
        string exe = Str(cfg, "larpExe"), game = Str(cfg, "gameDir"), data = Str(cfg, "dataDir"), cache = Str(cfg, "cacheDir");
        string dir = null;
        try { if (exe != null) { dir = Path.GetDirectoryName(exe); emus.Add(dir); } } catch { }
        try { if (game != null) games.Add(Path.Combine(game, "game_scarlett_master.exe")); } catch { }
        if (data != null) datas.Add(data);
        if (cache != null) caches.Add(cache);
        return dir;
    }

    /// Folder names that point to the emulators or the game.
    static readonly string[] Keywords = { "vodka", "larp", "darner", "victory", "scarlett", "gta", "grand theft", "xbox", "emul", "game", "jeu", "juego", "spiel" };

    static bool Hot(string name)
    {
        if (string.IsNullOrEmpty(name)) return false;
        string n = name.ToLowerInvariant();
        return Keywords.Any(k => n.Contains(k));
    }

    static int Mine(string d)
    {
        return d != null && (d.IndexOf("vodka", StringComparison.OrdinalIgnoreCase) >= 0 || d.IndexOf("larp", StringComparison.OrdinalIgnoreCase) >= 0) ? 1 : 0;
    }

    static bool Acceptable(Build b, Settings s)
    {
        return b == Build.Darner || (!string.IsNullOrEmpty(s.DataDir) && !string.IsNullOrEmpty(s.CacheDir));
    }

    static string Str(Dictionary<string, object> o, string key)
    {
        object sec, v;
        if (o == null || !o.TryGetValue("paths", out sec)) return null;
        var d = sec as Dictionary<string, object>;
        if (d == null || !d.TryGetValue(key, out v) || v == null) return null;
        var str = v.ToString();
        return str.Length == 0 ? null : str;
    }

    static string Short(string dir) { return dir.Length > 60 ? "..." + dir.Substring(dir.Length - 57) : dir; }

    /// Whether the emulator's exe in `d` already carries the mod (a patched vicesouls build).
    static bool Patched(Build b, string d)
    {
        try { return Files.Carries(Files.EmulatorExe(b, d), "LARP_MOD_MENU"); } catch { return false; }
    }

    static int EmulatorScore(Build b, string d)
    {
        int n = 0;
        if (File.Exists(Path.Combine(d, "D3D12", "D3D12Core.dll"))) n += 4;
        if (b == Build.Vodka && Directory.Exists(Path.Combine(d, "shader-replace"))) n += 4;
        if (File.Exists(Path.Combine(d, "vodka-launcher.exe")) || File.Exists(Path.Combine(d, "larp-launcher.exe")) || File.Exists(Path.Combine(d, "darner-launcher.exe"))) n += 1;
        if (b == Build.Vodka && (File.Exists(Path.Combine(d, "vodka.exe")) || File.Exists(Path.Combine(d, "larp.exe")))) n += 2;
        return n;
    }

    /// The bytes of saves under <dir>\7952987A\saves (0 none).
    public static long SavesBytes(string dir)
    {
        try
        {
            string saves = Path.Combine(dir, "7952987A", "saves");
            if (!Directory.Exists(saves)) return 0;
            return Directory.EnumerateFiles(saves, "*", SearchOption.AllDirectories).Sum(p => new FileInfo(p).Length);
        }
        catch { return 0; }
    }

    /// When saves were last written under <dir>\7952987A\saves.
    public static DateTime SavesTime(string dir)
    {
        try
        {
            string saves = Path.Combine(dir, "7952987A", "saves");
            return Directory.EnumerateFiles(saves, "*", SearchOption.AllDirectories).Select(File.GetLastWriteTimeUtc).DefaultIfEmpty(DateTime.MinValue).Max();
        }
        catch { return DateTime.MinValue; }
    }

    /// How many pipelines a shader cache holds (0 none).
    public static int Pipelines(string dir)
    {
        try
        {
            // pipelines\blobs\<00..ff>\<pipeline>: a sample of 8 of the 256 folders, scaled.
            string blobs = Path.Combine(dir, "pipelines", "blobs");
            if (!Directory.Exists(blobs)) return 0;
            var subs = Directory.GetDirectories(blobs);
            if (subs.Length == 0) return Directory.EnumerateFiles(blobs).Count();
            int step = Math.Max(1, subs.Length / 8), n = 0, k = 0;
            for (int i = 0; i < subs.Length; i += step, k++) n += Directory.EnumerateFileSystemEntries(subs[i]).Count();
            return (int)((long)n * subs.Length / Math.Max(1, k));
        }
        catch { return 0; }
    }
}

/// What is asked of the player, always in Windows' own file explorer (FolderBrowserDialog is the old tree to scroll through).
static class Picker
{
    /// The emulator's folder, by its exe; null when the player gives up.
    public static string Emulator(IWin32Window owner, Build b, string at)
    {
        string exes = b == Build.Darner ? "darner.exe" : "vodka.exe;larp.exe", said = exes.Replace(";", " or ");
        using (var d = new OpenFileDialog { Filter = "The emulator (" + said + ")|" + exes, Title = "Find " + said })
        {
            if (!string.IsNullOrEmpty(at) && Directory.Exists(at)) d.InitialDirectory = at;
            while (d.ShowDialog(owner) == DialogResult.OK)
            {
                string dir = Path.GetDirectoryName(d.FileName);
                if (Files.EmulatorExe(b, dir) != null) return dir;
                MessageBox.Show(owner, "That is not " + said + ".", "vicesouls");
            }
        }
        return null;
    }

    /// Any folder: the same explorer, asked for folders. Null when the player gives up.
    public static string Folder(IWin32Window owner, string title, string at)
    {
        var d = (IFileOpenDialog)new FileOpenDialogClass();
        try
        {
            uint o;
            d.GetOptions(out o);
            d.SetOptions(o | 0x20 | 0x40 | 0x800); // FOS_PICKFOLDERS, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST
            d.SetTitle(title);
            IShellItem item;
            var kind = typeof(IShellItem).GUID;
            if (!string.IsNullOrEmpty(at) && Directory.Exists(at) && SHCreateItemFromParsingName(at, IntPtr.Zero, ref kind, out item) == 0) d.SetFolder(item);
            if (d.Show(owner.Handle) != 0) return null;
            d.GetResult(out item);
            string path;
            item.GetDisplayName(0x80058000, out path); // SIGDN_FILESYSPATH
            return path;
        }
        finally { System.Runtime.InteropServices.Marshal.ReleaseComObject(d); }
    }

    [System.Runtime.InteropServices.DllImport("shell32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    static extern int SHCreateItemFromParsingName(string path, IntPtr context, ref Guid kind, out IShellItem item);

    [System.Runtime.InteropServices.ComImport, System.Runtime.InteropServices.Guid("DC1C5A9C-E88A-4DDE-A5A1-60F82A20AEF7")]
    class FileOpenDialogClass { }

    [System.Runtime.InteropServices.ComImport, System.Runtime.InteropServices.Guid("42F85136-DB7E-439C-85F1-E4075D135FC8"),
     System.Runtime.InteropServices.InterfaceType(System.Runtime.InteropServices.ComInterfaceType.InterfaceIsIUnknown)]
    interface IFileOpenDialog
    {
        [System.Runtime.InteropServices.PreserveSig] int Show(IntPtr owner);
        void SetFileTypes(uint n, IntPtr types);
        void SetFileTypeIndex(uint i);
        void GetFileTypeIndex(out uint i);
        void Advise(IntPtr events, out uint cookie);
        void Unadvise(uint cookie);
        void SetOptions(uint o);
        void GetOptions(out uint o);
        void SetDefaultFolder(IShellItem i);
        void SetFolder(IShellItem i);
        void GetFolder(out IShellItem i);
        void GetCurrentSelection(out IShellItem i);
        void SetFileName([System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.LPWStr)] string n);
        void GetFileName([System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.LPWStr)] out string n);
        void SetTitle([System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.LPWStr)] string t);
        void SetOkButtonLabel([System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.LPWStr)] string t);
        void SetFileNameLabel([System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.LPWStr)] string t);
        void GetResult(out IShellItem i);
    }

    [System.Runtime.InteropServices.ComImport, System.Runtime.InteropServices.Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE"),
     System.Runtime.InteropServices.InterfaceType(System.Runtime.InteropServices.ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItem
    {
        void BindToHandler(IntPtr context, ref Guid handler, ref Guid kind, out IntPtr o);
        void GetParent(out IShellItem i);
        void GetDisplayName(uint kind, [System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.LPWStr)] out string name);
    }
}

/// The window: the characters on the left (GOJO SATORU; more later), INSTALL or PLAY on the right.
/// The releases of bilelky/vicesouls on GitHub: the latest one read, and installed over this folder on request.
static class Updater
{
    /// This launcher's version: the tag of the release it is part of (to be raised with every release).
    public const string Version = "1.8.0";
    const string Api = "https://api.github.com/repos/bilelky/vicesouls/releases/latest";

    public class Release
    {
        public string Tag = "", Page = "", Zip, ZipName, Sums;
        public long Size;

        public string Describe()
        {
            return "current v" + Version + "\r\nlatest " + Tag + "\r\nnewer " + (Newer(Tag, Version) ? "yes" : "no") + "\r\npage " + Page
                + "\r\nzip " + (ZipName ?? "(none)") + " " + Size + " bytes\r\nsums " + (Sums != null ? "yes" : "no") + "\r\n";
        }
    }

    static string Source()
    {
        var e = Environment.GetEnvironmentVariable("VICESOULS_UPDATE_URL");
        return string.IsNullOrEmpty(e) ? Api : e;
    }

    static WebClient Client()
    {
        // TLS 1.2 (GitHub refuses older; .NET 4's default may not offer it).
        try { ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072; } catch { }
        var c = new WebClient();
        c.Headers[HttpRequestHeader.UserAgent] = "vicesouls-launcher";
        c.Headers[HttpRequestHeader.Accept] = "application/vnd.github+json";
        return c;
    }

    /// "v1.4.1" or "1.4.1-beta" as three numbers.
    public static int[] Parse(string v)
    {
        var r = new int[3];
        var parts = (v ?? "").Trim().TrimStart('v', 'V').Split('.');
        for (int i = 0; i < 3 && i < parts.Length; i++)
        {
            int n;
            int.TryParse(new string(parts[i].TakeWhile(char.IsDigit).ToArray()), out n);
            r[i] = n;
        }
        return r;
    }

    public static bool Newer(string tag, string than)
    {
        int[] a = Parse(tag), b = Parse(than);
        for (int i = 0; i < 3; i++)
            if (a[i] != b[i]) return a[i] > b[i];
        return false;
    }

    /// The latest release (its universal zip and SHA256SUMS.txt), or null with the error.
    public static Release Latest(out string error)
    {
        error = null;
        try
        {
            using (var c = Client())
            {
                var d = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(c.DownloadString(Source()));
                var r = new Release { Tag = d.ContainsKey("tag_name") ? d["tag_name"] as string ?? "" : "", Page = d.ContainsKey("html_url") ? d["html_url"] as string ?? "" : "" };
                var assets = d.ContainsKey("assets") ? d["assets"] as IEnumerable : null;
                if (assets != null)
                    foreach (var o in assets)
                    {
                        var a = o as Dictionary<string, object>;
                        if (a == null || !a.ContainsKey("name") || !a.ContainsKey("browser_download_url")) continue;
                        string n = a["name"] as string ?? "", u = a["browser_download_url"] as string;
                        // The package's own name since 1.8.0 (vicesouls-vX.Y.Z.zip) taken first; the old one (vicesouls-universal-*), which
                        // the launchers before it look for, else.
                        bool named = n.StartsWith("vicesouls-v", StringComparison.OrdinalIgnoreCase), old = n.StartsWith("vicesouls-universal-", StringComparison.OrdinalIgnoreCase);
                        if ((named || old && (r.ZipName == null || !r.ZipName.StartsWith("vicesouls-v", StringComparison.OrdinalIgnoreCase))) && n.EndsWith(".zip", StringComparison.OrdinalIgnoreCase))
                        {
                            r.Zip = u;
                            r.ZipName = n;
                            r.Size = a.ContainsKey("size") ? Convert.ToInt64(a["size"]) : 0;
                        }
                        else if (n == "SHA256SUMS.txt") r.Sums = u;
                    }
                if (r.Tag == "") { error = "no release found"; return null; }
                return r;
            }
        }
        catch (Exception e)
        {
            error = e.Message;
            return null;
        }
    }

    /// Downloads the release's zip, checks it, and copies it over this folder: vicesouls.ini and vicesouls-keys.toml kept, files that are not in
    /// the zip left alone, the running launcher renamed to vicesouls.exe.old first. `progress` gets 0..100 and a text.
    /// Returns an error or null.
    public static string Apply(Release r, Action<int, string> progress)
    {
        if (r.Zip == null || r.Sums == null) return "this release has no universal zip with its SHA256SUMS.txt (download it from " + r.Page + ")";
        if (Path.GetFileName(r.ZipName) != r.ZipName) return "bad file name: " + r.ZipName;
        string temp = Path.Combine(Path.GetTempPath(), "vicesouls-update");
        try
        {
            if (Directory.Exists(temp)) Directory.Delete(temp, true);
            Directory.CreateDirectory(temp);
            string zip = Path.Combine(temp, r.ZipName);
            string sums;
            using (var c = Client())
            {
                sums = c.DownloadString(r.Sums);
                var done = new ManualResetEvent(false);
                Exception failed = null;
                c.DownloadProgressChanged += (o, e) => { if (progress != null) progress(e.ProgressPercentage, "Downloading " + r.Tag + "... " + e.BytesReceived / 1048576 + " / " + Math.Max(r.Size, e.TotalBytesToReceive) / 1048576 + " MB"); };
                c.DownloadFileCompleted += (o, e) => { failed = e.Error; done.Set(); };
                c.DownloadFileAsync(new Uri(r.Zip), zip);
                done.WaitOne();
                if (failed != null) return "download failed: " + failed.Message;
            }
            if (progress != null) progress(100, "Checking " + r.ZipName + "...");
            string want = null;
            foreach (var line in sums.Split('\n'))
            {
                var parts = line.Trim().Split(new[] { ' ', '*' }, StringSplitOptions.RemoveEmptyEntries);
                if (parts.Length == 2 && parts[1] == r.ZipName) want = parts[0];
            }
            if (want == null) return r.ZipName + " is not in the release's SHA256SUMS.txt";
            if (!string.Equals(Files.Sha256(zip), want, StringComparison.OrdinalIgnoreCase)) return r.ZipName + " does not match its SHA256 (damaged download): nothing was changed";
            if (progress != null) progress(100, "Installing " + r.Tag + "...");
            string here = Settings.Here;
            string self = Path.GetFullPath(Application.ExecutablePath);
            using (var archive = ZipFile.OpenRead(zip))
            {
                // The zip's files under its top folder (vicesouls-universal-vX.Y.Z\), checked to stay in this folder.
                var entries = archive.Entries.Where(e => e.Name != "").ToList();
                string top = entries.Count > 0 && entries.All(e => e.FullName.Contains("/") && e.FullName.Split('/')[0] == entries[0].FullName.Split('/')[0])
                    ? entries[0].FullName.Split('/')[0] + "/" : "";
                foreach (var e in entries)
                {
                    string rel = e.FullName.Substring(top.Length).Replace('/', '\\');
                    if (rel == "" || rel.Equals("vicesouls.ini", StringComparison.OrdinalIgnoreCase)
                        || rel.Equals("vicesouls-keys.toml", StringComparison.OrdinalIgnoreCase)) continue;
                    string dst = Path.GetFullPath(Path.Combine(here, rel));
                    if (!dst.StartsWith(here + "\\", StringComparison.OrdinalIgnoreCase)) return "a file of the zip points outside this folder: " + e.FullName;
                    Directory.CreateDirectory(Path.GetDirectoryName(dst));
                    if (string.Equals(dst, self, StringComparison.OrdinalIgnoreCase))
                    {
                        string old = self + ".old";
                        if (File.Exists(old)) File.Delete(old);
                        File.Move(self, old);
                    }
                    // A file in use (an antivirus, an old launcher's preview) tried again for 2 s; a preview still in
                    // use is left as it was (only a picture), anything else stops the update.
                    for (int attempt = 0; ; attempt++)
                    {
                        try { e.ExtractToFile(dst, true); break; }
                        catch (IOException)
                        {
                            if (attempt < 8) { Thread.Sleep(250); continue; }
                            if (dst.EndsWith(".png", StringComparison.OrdinalIgnoreCase)) break;
                            throw;
                        }
                    }
                }
            }
            try { Directory.Delete(temp, true); } catch { }
            return null;
        }
        catch (Exception e)
        {
            return e.Message;
        }
    }

    /// The old launcher left by an update deleted (it may still be closing: tried, never waited for).
    public static void Cleanup()
    {
        try
        {
            string old = Path.GetFullPath(Application.ExecutablePath) + ".old";
            if (File.Exists(old)) File.Delete(old);
        }
        catch { }
    }
}

class MainWindow : Form
{
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern uint MapVirtualKey(uint code, uint kind);

    /// Z on a QWERTY keyboard, W on an AZERTY one, Y on a QWERTZ one (scan code 0x2C).
    static string LeftOfX()
    {
        uint k = MapVirtualKey(0x2C, 1);
        return k >= 'A' && k <= 'Z' && k != 'X' && k != 'C' && k != 'V' ? ((char)k).ToString() : "Z";
    }

    public static readonly Color Bg = Color.FromArgb(14, 14, 20), Card = Color.FromArgb(26, 26, 38), Fg = Color.FromArgb(238, 238, 248),
        Dim = Color.FromArgb(150, 150, 172), Accent = Color.FromArgb(110, 165, 255), Red = Color.FromArgb(255, 95, 85), Good = Color.FromArgb(120, 220, 140);

    readonly Settings s = Settings.Load();
    readonly Build build = Files.PackageBuild();
    readonly Button big = new Button(), options = new Button(), uninstall = new Button();
    readonly ProgressBar bar = new ProgressBar();
    readonly Label step = new Label(), info = new Label();
    // The list's title and the words under it: they say whether the game's menu has all of them or the one picked (Refresh_).
    Label listHead, listHint;
    int listCount;
    readonly List<Panel> lookFrames = new List<Panel>();
    readonly List<string> lookKeys = new List<string>();
    bool busy, updateShown;

    public Settings Current { get { return s; } }

    public MainWindow()
    {
        Text = "vicesouls";
        ClientSize = new Size(820, 620);
        FormBorderStyle = FormBorderStyle.FixedSingle;
        MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Bg;
        ForeColor = Fg;
        Font = new Font("Segoe UI", 10f);
        try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }
        s.Build = build;

        var title = new Label { Text = "vicesouls", Font = new Font("Segoe UI", 20f, FontStyle.Bold), ForeColor = Accent };
        title.SetBounds(24, 14, 400, 40);
        var sub = new Label { Text = "for " + (build == Build.Darner ? "Darner v2026.12.04.01" : Files.UseUniversal(s) ? "your own Vodka or larp (universal, VISE plugin)" : "Vodka v0.4.15 (and larp)") + "  ·  offline, single player",
            ForeColor = Dim, Font = new Font("Segoe UI", 9.5f) };
        sub.SetBounds(27, 54, 500, 20);
        Controls.AddRange(new Control[] { title, sub });
        // Bottom right: the author and this launcher's version (the player, 11/12: to see that an update took).
        var credit = new Label { Text = "@kyoda   v" + Updater.Version, ForeColor = Dim, Font = new Font("Segoe UI", 8.5f), TextAlign = ContentAlignment.MiddleRight };
        credit.SetBounds(ClientSize.Width - 224, ClientSize.Height - 22, 210, 18);
        Controls.Add(credit);

        // Characters.
        var list = new Panel { BackColor = Card };
        list.SetBounds(24, 88, 230, 508);
        Controls.Add(list);
        var head = listHead = new Label { ForeColor = Dim, Font = new Font("Segoe UI", 9f, FontStyle.Bold) };
        head.SetBounds(14, 10, 210, 20);
        list.Controls.Add(head);
        // Every character installed (`characters\\<name>\\models`), each apart from the others.
        // Not those not ready yet (Draft): SUKUNA (CURSED CLASH MOD) is there for SUKUNA's attacks alone (1.8.0).
        var shown = Characters.All().Where(c => c.There && !c.Draft).ToList();
        var buttons = new List<Button>();
        // From seven on they stand closer: no scroll bar.
        int y = 36, row = Math.Min(54, Math.Max(40, 360 / Math.Max(1, shown.Count)));
        foreach (var c in shown)
        {
            var button = new Button { Name = c.Folder, Text = c.Name, FlatStyle = FlatStyle.Flat, BackColor = Card, ForeColor = Dim,
                Font = new Font("Segoe UI", 12f, FontStyle.Bold), TextAlign = ContentAlignment.MiddleLeft, Cursor = Cursors.Hand };
            button.FlatAppearance.BorderSize = 0;
            button.SetBounds(10, y, 210, row - 6);
            button.Padding = new Padding(10, 0, 0, 0);
            list.Controls.Add(button);
            buttons.Add(button);
            y += row;
        }
        var soon = listHint = new Label { ForeColor = Dim, Font = new Font("Segoe UI", 9f) };
        listCount = shown.Count;
        soon.SetBounds(14, y + 8, 200, 100);
        list.Controls.Add(soon);
        list.AutoScroll = true;

        // GOJO: his looks side by side, from the front; a click picks the one he starts with.
        var right = new Panel { BackColor = Card };
        right.SetBounds(270, 88, 526, 508);
        Controls.Add(right);
        var name = new Label { Font = new Font("Segoe UI", 18f, FontStyle.Bold), ForeColor = Fg };
        name.SetBounds(14, 10, 300, 36);
        right.Controls.Add(name);
        var pick = new Label { ForeColor = Dim, Font = new Font("Segoe UI", 8.5f) };
        pick.SetBounds(16, 46, 494, 18);
        right.Controls.Add(pick);
        int x = 16;
        for (int i = 0; i < Files.Looks.GetLength(0); i++)
        {
            string key = Files.Looks[i, 0], label = Files.Looks[i, 2];
            string vmdl = Path.Combine(Files.ModDir, "models", Files.Looks[i, 1]);
            if (!File.Exists(vmdl)) continue;
            var frame = new Panel { BackColor = Card, Cursor = Cursors.Hand };
            frame.SetBounds(x, 68, 118, 226);
            var pic = new PictureBox { SizeMode = PictureBoxSizeMode.Zoom, BackColor = Bg, Cursor = Cursors.Hand };
            pic.SetBounds(3, 3, 112, 196);
            var image = Files.Preview(Files.ModDir, Files.Looks[i, 1]);
            if (image != null) pic.Image = image;
            var text = new Label { Text = label, TextAlign = ContentAlignment.MiddleCenter, Font = new Font("Segoe UI", 9f, FontStyle.Bold), Cursor = Cursors.Hand };
            text.SetBounds(3, 201, 112, 22);
            frame.Controls.Add(pic);
            frame.Controls.Add(text);
            EventHandler choose = delegate { s.Look = key; s.Save(); ShowLook(); };
            frame.Click += choose; pic.Click += choose; text.Click += choose;
            right.Controls.Add(frame);
            lookFrames.Add(frame);
            lookKeys.Add(key);
            x += 124;
        }
        ShowLook();
        // The others' looks, shown only: the menu, or a key in game, picks one.
        var frames = new Dictionary<string, List<Control>> { { "gojo", lookFrames.Cast<Control>().ToList() } };
        foreach (var c in shown.Where(c => c.Folder != "gojo"))
        {
            var his = frames[c.Folder] = new List<Control>();
            // Four looks side by side; up to six, narrower, in the same width (SASUKE's six forms, 18/12/2026).
            // (Counted among those with a picture: one without leaves no narrow gap.)
            int most = Math.Min(c.Shots.Count(l => Files.Preview(c.Dir, l[0] + ".vmdl") != null), 6), apart = most > 4 ? 83 : 124, wide = apart - 6;
            foreach (var look in c.Shots)
            {
                var image = his.Count == most ? null : Files.Preview(c.Dir, look[0] + ".vmdl");
                if (image == null) continue;
                var frame = new Panel { BackColor = Card, Visible = false };
                frame.SetBounds(16 + apart * his.Count, 68, wide, 226);
                var pic = new PictureBox { SizeMode = PictureBoxSizeMode.Zoom, BackColor = Bg, Image = image };
                pic.SetBounds(3, 3, wide - 6, 196);
                var text = new Label { Text = look[1], TextAlign = ContentAlignment.MiddleCenter, ForeColor = Dim, Font = new Font("Segoe UI", most > 4 ? 7f : 9f, FontStyle.Bold) };
                text.SetBounds(3, 201, wide - 6, 22);
                frame.Controls.Add(pic);
                frame.Controls.Add(text);
                right.Controls.Add(frame);
                his.Add(frame);
            }
        }
        // The one shown is the one played, and remembered.
        Action<int> showCharacter = who =>
        {
            for (int i = 0; i < shown.Count; i++)
            {
                buttons[i].BackColor = i == who ? Accent : Card;
                buttons[i].ForeColor = i == who ? Bg : Dim;
                foreach (var f in frames[shown[i].Folder]) f.Visible = i == who;
            }
            name.Text = shown[who].Name;
            pick.Text = shown[who].Pick;
            info.Text = shown[who].Info.Replace("{LEFT}", LeftOfX());
            if (s.Character != shown[who].Folder) { s.Character = shown[who].Folder; s.Save(); }
            Refresh_();
        };
        for (int i = 0; i < shown.Count; i++)
        {
            int who = i;
            buttons[i].Click += delegate { if (!busy) showCharacter(who); };
        }
        if (shown.Count > 0) showCharacter(Math.Max(0, shown.FindIndex(c => c.Folder == Characters.Chosen(s).Folder)));
        else
        {
            name.Text = "NO CHARACTER";
            pick.Text = "The characters' files are not in this package.";
            info.Text = "Each goes in characters\\<name>\\ beside vicesouls.exe (see README.txt).\r\nPLAY still opens the game with the menu (F4).";
        }
        info.ForeColor = Dim;
        info.Font = new Font("Segoe UI", 9f);
        info.SetBounds(16, 300, 494, 50);
        right.Controls.Add(info);

        step.SetBounds(16, 352, 494, 40);
        step.ForeColor = Fg;
        step.Font = new Font("Segoe UI", 9.5f);
        right.Controls.Add(step);
        bar.SetBounds(16, 394, 494, 10);
        bar.Style = ProgressBarStyle.Continuous;
        bar.Visible = false;
        right.Controls.Add(bar);

        big.SetBounds(16, 414, 494, 52);
        big.FlatStyle = FlatStyle.Flat;
        big.FlatAppearance.BorderSize = 0;
        big.BackColor = Accent;
        big.ForeColor = Bg;
        big.Font = new Font("Segoe UI", 15f, FontStyle.Bold);
        big.Cursor = Cursors.Hand;
        big.Click += delegate { if (!busy) { if (Launch.Installed(s)) Play(); else Install(); } };
        right.Controls.Add(big);

        Small(options, "Options", 16, right);
        options.Click += delegate
        {
            using (var o = new OptionsDialog(s))
                if (o.ShowDialog(this) == DialogResult.OK) { s.Save(); Refresh_(); }
        };
        Small(uninstall, "Uninstall", 110, right);
        uninstall.Click += delegate
        {
            if (string.IsNullOrEmpty(s.EmulatorDir)) { MessageBox.Show(this, "Nothing is installed.", Text); return; }
            if (MessageBox.Show(this, "Remove " + Files.ShownName(s) + " from " + s.EmulatorDir + "?\r\nYour emulator, game and saves are not touched.",
                Text, MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes) return;
            MessageBox.Show(this, Launch.Remove(s), Text);
            Refresh_();
        };
        Refresh_();
        if (s.UpdateCheck)
            Shown += delegate
            {
                new Thread(() =>
                {
                    string error;
                    var r = Updater.Latest(out error);
                    if (r != null && Updater.Newer(r.Tag, Updater.Version))
                        try { BeginInvoke((Action)(() => ShowUpdate(r))); } catch { }
                }) { IsBackground = true }.Start();
            };
    }

    /// The banner of a newer release across the top (the window grown to make room): its version, UPDATE (installs it
    /// here and restarts), and the release page on the text.
    public void ShowUpdate(Updater.Release r)
    {
        if (updateShown) return;
        updateShown = true;
        const int high = 52;
        foreach (Control c in Controls) c.Top += high;
        ClientSize = new Size(ClientSize.Width, ClientSize.Height + high);
        var band = new Panel { BackColor = Color.FromArgb(34, 52, 96) };
        band.SetBounds(0, 0, ClientSize.Width, high);
        var head = new Label { Text = "A new update is available: vicesouls " + r.Tag, ForeColor = Fg, Font = new Font("Segoe UI", 10.5f, FontStyle.Bold), Cursor = Cursors.Hand };
        head.SetBounds(24, 7, 640, 20);
        var line = new Label { Text = "You have v" + Updater.Version + ". One click installs it here; your settings are kept. (Click here for what is new.)", ForeColor = Dim, Font = new Font("Segoe UI", 8.5f), Cursor = Cursors.Hand };
        line.SetBounds(24, 28, 640, 18);
        EventHandler page = delegate { if (r.Page != "") try { Process.Start(r.Page); } catch { } };
        head.Click += page;
        line.Click += page;
        var go = new Button { Text = "UPDATE", FlatStyle = FlatStyle.Flat, BackColor = Accent, ForeColor = Bg, Font = new Font("Segoe UI", 10f, FontStyle.Bold), Cursor = Cursors.Hand };
        go.FlatAppearance.BorderSize = 0;
        go.SetBounds(ClientSize.Width - 24 - 110, 9, 110, 34);
        go.Click += delegate
        {
            if (busy) return;
            if (MessageBox.Show(this, "Download vicesouls " + r.Tag + (r.Size > 0 ? " (" + r.Size / 1048576 + " MB)" : "") + " from GitHub and install it in\r\n" + Settings.Here
                + "?\r\nYour settings are kept; your emulator, game and saves are not touched.", Text, MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes) return;
            busy = true;
            go.Enabled = false;
            new Thread(() =>
            {
                string error = Updater.Apply(r, (k, text) => { try { BeginInvoke((Action)(() => { line.Text = text; })); } catch { } });
                BeginInvoke((Action)(() =>
                {
                    busy = false;
                    if (error != null)
                    {
                        go.Enabled = true;
                        line.Text = "Update failed.";
                        MessageBox.Show(this, "The update failed: " + error + "\r\n\r\nYou can download it from " + r.Page, Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                        return;
                    }
                    MessageBox.Show(this, "vicesouls " + r.Tag + " is installed. It starts again now (PLAY copies the new plugin).", Text);
                    try { Process.Start(Application.ExecutablePath); } catch { }
                    Close();
                }));
            }) { IsBackground = true }.Start();
        };
        band.Controls.AddRange(new Control[] { head, line, go });
        Controls.Add(band);
        band.BringToFront();
    }

    /// The chosen look framed in the accent colour, its name in it; the others plain.
    void ShowLook()
    {
        for (int i = 0; i < lookFrames.Count; i++)
        {
            bool on = lookKeys[i] == s.Look || (i == 0 && !lookKeys.Contains(s.Look));
            lookFrames[i].BackColor = on ? Accent : Card;
            foreach (Control c in lookFrames[i].Controls)
                if (c is Label) { c.ForeColor = on ? Bg : Dim; }
        }
    }

    void Small(Button b, string text, int x, Control parent)
    {
        b.Text = text;
        b.SetBounds(x, 476, 86, 22);
        b.FlatStyle = FlatStyle.Flat;
        b.FlatAppearance.BorderSize = 0;
        b.BackColor = Card;
        b.ForeColor = Dim;
        b.Font = new Font("Segoe UI", 8.5f, FontStyle.Underline);
        b.Cursor = Cursors.Hand;
        parent.Controls.Add(b);
    }

    void Refresh_()
    {
        bool installed = Launch.Installed(s);
        // Every one of them in the game's menu at once (1.8.0): the list shows them, their looks and keys; it picks no one.
        if (listHead != null)
        {
            listHead.Text = s.WholeMenu ? "IN THE GAME'S MENU" : "CHOOSE YOUR CHARACTER";
            listHint.Text = listCount == 0 ? "None installed" : s.WholeMenu
                ? "All of them, at once: in the game, F4 (or L3 + R3) and pick one. Switch whenever you like.\r\n\r\nCUSTOM BATTLE lets you fight any of the others."
                : "You play the one picked here.\r\n\r\nIn the game, CUSTOM BATTLE lets you fight any of the others.";
        }
        var who = s.WholeMenu ? null : Characters.Chosen(s);
        big.Text = !installed ? "INSTALL" : who == null ? "PLAY" : "PLAY AS " + who.Name;
        if (!busy)
        {
            if (!Files.HasBuild(build)) { step.Text = "This package has no vicesouls build (" + Files.OurExeName(build) + "): extract the whole zip."; step.ForeColor = Red; }
            else if (installed) { step.Text = "Ready.  " + (build == Build.Darner ? "Darner" : "Vodka") + (Files.UseUniversal(s) ? " (universal, your own)" : "") + ": " + s.EmulatorDir; step.ForeColor = Good; }
            else { step.Text = "INSTALL finds " + (build == Build.Darner ? "Darner" : "Vodka") + ", the game, your saves and your shaders by itself."; step.ForeColor = Dim; }
        }
        uninstall.Visible = installed;
    }

    void Busy(bool on)
    {
        busy = on;
        big.Enabled = options.Enabled = uninstall.Enabled = !on;
        bar.Visible = on;
        Cursor = on ? Cursors.AppStarting : Cursors.Default;
    }

    void Say(int percent, string text, Color? color = null)
    {
        bar.Value = Math.Max(0, Math.Min(100, percent));
        step.Text = text;
        step.ForeColor = color ?? Fg;
    }

    void Install()
    {
        if (!Files.HasBuild(build)) { Refresh_(); return; }
        Busy(true);
        var worker = new System.ComponentModel.BackgroundWorker { WorkerReportsProgress = true };
        worker.DoWork += (o, e) => e.Result = Detect.Run(build, s, (p, t) => worker.ReportProgress(p, t));
        worker.ProgressChanged += (o, e) => Say(e.ProgressPercentage, (string)e.UserState);
        worker.RunWorkerCompleted += (o, e) =>
        {
            if (e.Error != null) Program.Note("searching", e.Error);
            var f = e.Error == null ? (Found)e.Result : new Found();
            try { Finish(f); }
            catch (Exception x)
            {
                string note = Program.Note("installing", x);
                Stop("Install stopped: " + x.Message + (note != null ? "  (details: vicesouls-error.txt)" : ""));
            }
        };
        worker.RunWorkerAsync();
    }

    void Finish(Found f)
    {
        string emuName = build == Build.Darner ? "Darner (darner.exe)" : Files.UseUniversal(s) ? "Vodka or larp (vodka.exe or larp.exe)" : "Vodka (vodka.exe)";
        // Only what was not found is asked.
        if (f.EmulatorDir == null)
        {
            Say(96, "Could not find " + emuName + " by myself: please show me its exe.", Red);
            f.EmulatorDir = Picker.Emulator(this, build, null);
            if (f.EmulatorDir == null) { Stop("Install stopped: " + emuName + " was not found."); return; }
        }
        if (f.GameExe == null)
        {
            Say(97, "Could not find the game by myself: please show me game_scarlett_master.exe.", Red);
            using (var d = new OpenFileDialog { Filter = "The game|game_scarlett_master.exe", Title = "Find game_scarlett_master.exe" })
                if (d.ShowDialog(this) == DialogResult.OK) f.GameExe = d.FileName;
            if (f.GameExe == null) { Stop("Install stopped: the game was not found."); return; }
        }
        s.Build = build;
        s.EmulatorDir = f.EmulatorDir;
        s.GameExe = f.GameExe;
        if (build == Build.Vodka)
        {
            s.DataDir = f.DataDir ?? "";
            s.CacheDir = f.CacheDir ?? "";
        }
        // The emulator's own pieces.
        var missing = new List<string>();
        if (!File.Exists(Path.Combine(s.EmulatorDir, "D3D12", "D3D12Core.dll"))) missing.Add("the D3D12 runtime (D3D12\\D3D12Core.dll): install it from your emulator's launcher");
        if (build == Build.Vodka && Files.OwnShaderReplace() == null && !Directory.Exists(Path.Combine(s.EmulatorDir, "shader-replace"))) missing.Add("the shader-replace folder: extract the whole vodka-win64.zip");
        Say(98, (Files.UseUniversal(s) ? "Making vicesouls-universal (VISE and the plugin) beside " : "Copying the vicesouls build beside ") + emuName + "...");
        Application.DoEvents();
        string error = Launch.Install(s);
        if (error != null) { Stop(error); return; }
        if (build == Build.Vodka) NvProfile();
        s.Installed = 2;
        s.Save();
        Busy(false);
        var sb = new StringBuilder("Installed.  ");
        if (build == Build.Vodka)
        {
            sb.Append(f.DataDir != null ? "Saves found.  " : "No saves found: a new game.  ");
            sb.Append(f.CacheDir != null ? "Shader cache found (" + f.CachedPipelines.ToString("N0") + "): no long compile." : "No shader cache yet: the first start compiles shaders once.");
        }
        Say(100, sb.ToString(), Good);
        if (missing.Count > 0) MessageBox.Show(this, "Still needed before playing:\r\n\r\n- " + string.Join("\r\n- ", missing), Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
        big.Text = "PLAY";
        uninstall.Visible = true;
    }

    void Stop(string why)
    {
        Busy(false);
        Say(0, why, Red);
    }

    void NvProfile()
    {
        string exe = Files.PlayedExe(s);
        if (Launch.NvProfile(exe, false) != 2) return;
        var answer = MessageBox.Show(this, "Vodka sets NVIDIA's shader heap setting for each program name, once, which needs administrator rights " +
            "(Windows will ask). Without it the game may crash on NVIDIA cards.\r\n\r\nSet it now for " + Path.GetFileName(exe) + "?",
            Text, MessageBoxButtons.YesNo, MessageBoxIcon.Question);
        if (answer == DialogResult.Yes) Launch.NvProfile(exe, true);
    }

    void Play()
    {
        string error;
        var plan = Launch.MakePlan(s, out error);
        if (plan == null) { Say(0, error + "  Press INSTALL again.", Red); big.Text = "INSTALL"; return; }
        error = Launch.Install(s) ?? Launch.Start(plan);
        if (error != null) { Say(0, error, Red); return; }
        if (s.CloseAfterStart) Close();
        else Say(100, "The game is starting. Have fun!", Good);
    }
}

/// Options: GOJO's look, the console, and what INSTALL found (changeable).
class OptionsDialog : Form
{
    readonly Settings s;
    readonly ComboBox look = new ComboBox(), console = new ComboBox(), resolution = new ComboBox();
    readonly CheckBox skip = new CheckBox(), close = new CheckBox(), universal = new CheckBox(), whole = new CheckBox();
    readonly TextBox emu = new TextBox(), game = new TextBox(), data = new TextBox(), cache = new TextBox();

    public OptionsDialog(Settings settings)
    {
        s = settings;
        Text = "vicesouls: Options";
        ClientSize = new Size(640, 532);
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterParent;
        BackColor = MainWindow.Bg;
        ForeColor = MainWindow.Fg;
        Font = new Font("Segoe UI", 9.5f);
        bool vodka = s.Build == Build.Vodka;
        int y = 16;
        Row("GOJO's look at the start", look, ref y);
        for (int i = 0; i < Files.Looks.GetLength(0); i++)
            if (File.Exists(Path.Combine(Files.ModDir, "models", Files.Looks[i, 1]))) look.Items.Add(Files.Looks[i, 2]);
        if (look.Items.Count == 0) look.Items.Add("Blindfold");
        int at = 0;
        for (int i = 0; i < Files.Looks.GetLength(0); i++) if (Files.Looks[i, 0] == s.Look) at = Math.Max(0, look.Items.IndexOf(Files.Looks[i, 2]));
        look.SelectedIndex = at;
        if (vodka)
        {
            Row("Console profile", console, ref y);
            console.Items.AddRange(new object[] { "Series X (sharper)", "Series S (lighter)" });
            console.SelectedIndex = s.Console == "series-s" ? 1 : 0;
            Row("Resolution (Series X)", resolution, ref y);
            resolution.Items.AddRange(new object[] { "Automatic", "Screen (" + (Launch.ScreenSize() ?? "?") + ")", "1920x1080", "2560x1440", "3840x2160" });
            int ri = s.Resolution == "screen" ? 1 : Array.IndexOf(new[] { "", "", "1920x1080", "2560x1440", "3840x2160" }, s.Resolution);
            resolution.SelectedIndex = s.Resolution == "" ? 0 : Math.Max(0, ri);
        }
        y += 6;
        Path_("Emulator folder", emu, s.EmulatorDir, true, ref y);
        Path_("The game (game_scarlett_master.exe)", game, s.GameExe, false, ref y);
        if (vodka)
        {
            Path_("Saves folder (holds 7952987A)", data, s.DataDir, true, ref y);
            Path_("Shader cache folder", cache, s.CacheDir, true, ref y);
            skip.Text = "Skip the intro videos";
            skip.Checked = s.SkipIntro;
            skip.SetBounds(16, y, 300, 24);
            Controls.Add(skip);
            y += 28;
        }
        close.Text = "Close the launcher once the game starts";
        close.Checked = s.CloseAfterStart;
        close.SetBounds(16, y, 360, 24);
        Controls.Add(close);
        y += 28;
        whole.Text = "Every character in the game's menu (unchecked: the one picked here alone)";
        whole.Checked = s.WholeMenu;
        whole.SetBounds(16, y, 600, 24);
        Controls.Add(whole);
        y += 28;
        // Both ways in the package: the universal one (VISE plugin, the player's own Vodka) can be chosen.
        if (vodka && Files.HasUniversal() && File.Exists(Files.Source(Build.Vodka)))
        {
            universal.Text = "Universal mode: your own Vodka with the vicesouls plugin (VISE)";
            universal.Checked = s.Universal;
            universal.SetBounds(16, y, 560, 24);
            Controls.Add(universal);
        }
        var ok = new Button { Text = "OK", DialogResult = DialogResult.OK, FlatStyle = FlatStyle.Flat, BackColor = MainWindow.Accent, ForeColor = MainWindow.Bg };
        ok.SetBounds(420, 486, 96, 32);
        ok.Click += delegate { Save_(); };
        var cancel = new Button { Text = "Cancel", DialogResult = DialogResult.Cancel, FlatStyle = FlatStyle.Flat };
        cancel.SetBounds(526, 486, 96, 32);
        Controls.AddRange(new Control[] { ok, cancel });
        AcceptButton = ok;
        CancelButton = cancel;
    }

    void Row(string label, ComboBox box, ref int y)
    {
        var l = new Label { Text = label };
        l.SetBounds(16, y + 3, 280, 22);
        box.DropDownStyle = ComboBoxStyle.DropDownList;
        box.SetBounds(300, y, 220, 26);
        Controls.Add(l);
        Controls.Add(box);
        y += 34;
    }

    void Path_(string label, TextBox box, string value, bool folder, ref int y)
    {
        var l = new Label { Text = label, ForeColor = MainWindow.Dim };
        l.SetBounds(16, y, 500, 20);
        box.Text = value ?? "";
        box.SetBounds(16, y + 21, 500, 24);
        box.BackColor = MainWindow.Card;
        box.ForeColor = MainWindow.Fg;
        box.BorderStyle = BorderStyle.FixedSingle;
        var b = new Button { Text = "Change...", FlatStyle = FlatStyle.Flat };
        b.SetBounds(526, y + 20, 96, 26);
        b.Click += delegate
        {
            if (folder)
            {
                string at = box.Text.Trim().Trim('"');
                string to = box == emu ? Picker.Emulator(this, s.Build, at) : Picker.Folder(this, label, at);
                if (to != null) box.Text = to;
            }
            else
                using (var d = new OpenFileDialog { Filter = "The game|game_scarlett_master.exe" }) { if (d.ShowDialog(this) == DialogResult.OK) box.Text = d.FileName; }
        };
        Controls.AddRange(new Control[] { l, box, b });
        y += 54;
    }

    void Save_()
    {
        for (int i = 0; i < Files.Looks.GetLength(0); i++) if (Files.Looks[i, 2] == (string)look.SelectedItem) s.Look = Files.Looks[i, 0];
        if (s.Build == Build.Vodka)
        {
            s.Console = console.SelectedIndex == 1 ? "series-s" : "series-x";
            s.Resolution = new[] { "", "screen", "1920x1080", "2560x1440", "3840x2160" }[Math.Max(0, resolution.SelectedIndex)];
            s.DataDir = data.Text.Trim().Trim('"');
            s.CacheDir = cache.Text.Trim().Trim('"');
            s.SkipIntro = skip.Checked;
        }
        s.EmulatorDir = emu.Text.Trim().Trim('"');
        s.GameExe = game.Text.Trim().Trim('"');
        s.CloseAfterStart = close.Checked;
        s.WholeMenu = whole.Checked;
        if (universal.Parent != null) s.Universal = universal.Checked;
    }
}
