// GOJO MOD MENU launcher: a small step-by-step window that installs and starts the GOJO build of Vodka (or larp) or
// Darner, with GOJO's models and sounds, without typing a command.
//
// Build (any Windows 10/11, no SDK needed):
//   C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe /optimize+
//     /reference:System.Web.Extensions.dll /out:GojoLauncher.exe GojoLauncher.cs
//
// What it does, nothing more:
//  - copies the GOJO build (builds\vodka\vodka-gojo.exe or builds\darner\darner-gojo.exe, beside this launcher) into
//    the emulator's folder under that name, beside the emulator's own exe, which is never replaced (its D3D12, DLSS and
//    shader folders are used as they are);
//  - starts it with the emulator's own settings (Vodka: its launcher-config.json, as vodka-launcher.exe starts
//    vodka.exe; Darner: `darner play`, which keeps its own settings) and with the mod's files (gojo-mod\);
//  - "Remove" deletes those copies again.
// Settings are kept in GojoLauncher.ini beside this exe. Nothing is downloaded, nothing is sent anywhere, no game file
// and no save is touched.
//
// License: GPL-3.0-or-later (part of the GOJO MOD MENU).

using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows.Forms;

static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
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
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        // --shot <dir>: draw the four steps into step1.png .. step4.png (checking the layout without clicking).
        if (args.Length == 2 && args[0] == "--shot")
        {
            using (var w = new Wizard())
            {
                w.Show();
                for (int i = 0; i < 4; i++)
                {
                    w.Show(i);
                    Application.DoEvents();
                    using (var bmp = new Bitmap(w.Width, w.Height))
                    {
                        w.DrawToBitmap(bmp, new Rectangle(0, 0, w.Width, w.Height));
                        bmp.Save(Path.Combine(args[1], "step" + (i + 1) + ".png"));
                    }
                }
            }
            return 0;
        }
        Application.Run(new Wizard());
        return 0;
    }
}

/// The two builds the package carries.
enum Build { Vodka, Darner }

/// What the player chose, kept in GojoLauncher.ini.
class Settings
{
    public Build Build = Build.Vodka;
    public string EmulatorDir = "";
    public string GameExe = "";
    public string Look = "bandeau";
    public string Console = "";
    /// Vodka's saves folder when chosen here (empty: the one Vodka's launcher uses).
    public string DataDir = "";
    public bool SkipIntro = true;
    public bool CloseAfterStart = true;

    public static string Here { get { return AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\'); } }
    static string File_ { get { return Path.Combine(Here, "GojoLauncher.ini"); } }

    public static Settings Load()
    {
        var s = new Settings();
        if (!File.Exists(File_)) return s;
        foreach (var raw in File.ReadAllLines(File_))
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
                case "console": s.Console = v; break;
                case "data": s.DataDir = v; break;
                case "skip_intro": s.SkipIntro = v != "0"; break;
                case "close_after_start": s.CloseAfterStart = v != "0"; break;
            }
        }
        return s;
    }

    public void Save()
    {
        var lines = new[]
        {
            "build=" + (Build == Build.Darner ? "darner" : "vodka"),
            "emulator=" + EmulatorDir,
            "game=" + GameExe,
            "look=" + Look,
            "console=" + Console,
            "data=" + DataDir,
            "skip_intro=" + (SkipIntro ? "1" : "0"),
            "close_after_start=" + (CloseAfterStart ? "1" : "0"),
        };
        try { File.WriteAllLines(File_, lines, new UTF8Encoding(false)); } catch { }
    }
}

/// The package's files and the emulator's.
static class Files
{
    public static string ModDir { get { return Path.Combine(Settings.Here, "gojo-mod"); } }

    public static string OurExeName(Build b) { return b == Build.Darner ? "darner-gojo.exe" : "vodka-gojo.exe"; }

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

    public static string Sha256(string path)
    {
        using (var sha = SHA256.Create())
        using (var f = File.OpenRead(path))
            return BitConverter.ToString(sha.ComputeHash(f)).Replace("-", "");
    }

    /// GOJO's looks present in gojo-mod\models (the first is the default one).
    public static readonly string[,] Looks =
    {
        { "bandeau", "gojo.vmdl", "Blindfold" },
        { "yeux", "gojo-yeux.vmdl", "Eyes" },
        { "realiste", "gojo-realiste.vmdl", "Realistic" },
        { "tshirt", "gojo-tshirt.vmdl", "T-shirt" },
    };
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
        string models = Path.Combine(Files.ModDir, "models");
        string[] keys = { "MOD_MODEL", "MOD_MODEL_EYES", "MOD_MODEL_REAL", "MOD_MODEL_TSHIRT" };
        for (int i = 0; i < 4; i++)
        {
            string f = Path.Combine(models, Files.Looks[i, 1]);
            if (File.Exists(f)) v[prefix + keys[i]] = f;
        }
        if (v.ContainsKey(prefix + "MOD_MODEL"))
        {
            v[prefix + "MOD_MODELS"] = "1";
            v[prefix + "MOD_MODEL_LOOK"] = s.Look;
        }
        else notes.Add("gojo-mod\\models\\gojo.vmdl is missing: the powers work, without GOJO's model.");
        string sounds = Path.Combine(Files.ModDir, "sounds");
        if (Directory.Exists(sounds)) v[prefix + "GOJO_SOUNDS"] = sounds;
        else notes.Add("gojo-mod\\sounds is missing: the techniques are silent.");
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
        plan.Exe = Path.Combine(dir, Files.OurExeName(s.Build));
        plan.Dir = dir;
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
        string where;
        var cfg = VodkaConfig(dir, out where);
        plan.Notes.Add(where != null ? "Vodka settings: " + where : "No Vodka launcher settings found: Vodka's defaults.");
        string gameDir = Path.GetDirectoryName(s.GameExe);
        string appBase = where != null ? Path.GetDirectoryName(where)
            : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "app.skuza.vodka");
        var env = plan.Env;
        env["LARP_LOG"] = "info";
        env["NO_COLOR"] = "1";
        env["LARP_GAME_DIR"] = gameDir;
        env["LARP_CACHE_DIR"] = Str(cfg, "paths", "cacheDir") ?? Path.Combine(appBase, "cache");
        string replace = Str(cfg, "paths", "shaderReplace");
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
        if (!string.IsNullOrEmpty(bindings)) env["LARP_MNK_BINDINGS"] = bindings;
        // The launch options vodka-launcher.exe passes, as saved there.
        var map = new[]
        {
            new[] { "rt", "LARP_RT" }, new[] { "dlssPreset", "LARP_DLSS_PRESET" }, new[] { "subrenderWorkers", "LARP_SUBRENDER_WORKERS" },
            new[] { "lazyPipelines", "LARP_LAZY_PIPELINES" }, new[] { "perfOverlay", "LARP_PERF_OVERLAY" }, new[] { "ultrawide", "LARP_ULTRAWIDE" },
            new[] { "mipBias", "LARP_MIP_BIAS" }, new[] { "dstorageCacheGb", "LARP_DSTORAGE_CACHE_GB" },
        };
        foreach (var m in map)
        {
            var v = Str(cfg, "launch", m[0]);
            if (v != null) env[m[1]] = v;
        }
        if (!env.ContainsKey("LARP_RT")) env["LARP_RT"] = "hardware";
        string console = !string.IsNullOrEmpty(s.Console) ? s.Console : (Str(cfg, "launch", "console") ?? "series-x");
        string resolution = Str(cfg, "launch", "resolution");
        if (!string.IsNullOrEmpty(resolution) && console == "series-x") env["LARP_RESOLUTION"] = resolution;
        foreach (var kv in ModVariables(s, "LARP_", plan.Notes)) env[kv.Key] = kv.Value;
        plan.Args.Add("run");
        plan.Args.Add(s.GameExe);
        plan.Args.Add("--execute");
        plan.Args.Add("--console");
        plan.Args.Add(console);
        plan.Args.Add("--");
        if (s.SkipIntro) plan.Args.Add("-skipToIIS");
        if (!File.Exists(Path.Combine(dir, "D3D12", "D3D12Core.dll")))
            plan.Notes.Add("No D3D12\\D3D12Core.dll beside vodka.exe: install Vodka's components in its launcher first.");
        return plan;
    }

    /// Copies the GOJO build into the emulator folder when it is missing or differs. Returns an error or null.
    public static string Install(Settings s)
    {
        string src = Files.Source(s.Build);
        if (!File.Exists(src)) return "The GOJO build is missing from this package: " + src;
        string dst = Path.Combine(s.EmulatorDir, Files.OurExeName(s.Build));
        try
        {
            if (!File.Exists(dst) || Files.Sha256(dst) != Files.Sha256(src)) File.Copy(src, dst, true);
            return null;
        }
        catch (Exception e)
        {
            return "Could not copy " + Files.OurExeName(s.Build) + " into " + s.EmulatorDir + ": " + e.Message;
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

    /// Deletes the GOJO copies from the emulator folder.
    public static string Remove(Settings s)
    {
        var removed = new List<string>();
        foreach (Build b in new[] { Build.Vodka, Build.Darner })
        {
            string f = Path.Combine(s.EmulatorDir, Files.OurExeName(b));
            if (!File.Exists(f)) continue;
            try { File.Delete(f); removed.Add(Files.OurExeName(b)); }
            catch (Exception e) { return "Could not delete " + f + ": " + e.Message; }
        }
        return removed.Count == 0 ? "Nothing to remove: no GOJO copy in " + s.EmulatorDir + "." : "Removed " + string.Join(", ", removed) + ". The emulator is as it was.";
    }
}

/// The window: four steps, Back / Next, then Play.
class Wizard : Form
{
    static readonly Color Bg = Color.FromArgb(18, 18, 24), Panel_ = Color.FromArgb(28, 28, 38), Fg = Color.FromArgb(235, 235, 245),
        Dim = Color.FromArgb(150, 150, 170), Accent = Color.FromArgb(120, 170, 255), Red = Color.FromArgb(255, 90, 80), Good = Color.FromArgb(120, 220, 140);

    readonly Settings s = Settings.Load();
    int step;
    readonly Label title = new Label(), stepLabel = new Label();
    readonly Panel body = new Panel();
    readonly Button back = new Button(), next = new Button();
    readonly Panel[] pages = new Panel[4];

    // Step 1
    readonly RadioButton goalPlay = new RadioButton(), goalRemove = new RadioButton();
    // Step 2
    readonly RadioButton buildVodka = new RadioButton(), buildDarner = new RadioButton();
    readonly TextBox emuBox = new TextBox();
    readonly Label emuStatus = new Label();
    // Step 3
    readonly TextBox gameBox = new TextBox();
    readonly Label gameStatus = new Label();
    readonly ComboBox lookBox = new ComboBox(), consoleBox = new ComboBox();
    readonly CheckBox skipIntro = new CheckBox(), closeAfter = new CheckBox();
    readonly Label consoleLabel = new Label(), dataLabel = new Label();
    readonly TextBox dataBox = new TextBox();
    readonly Button dataBrowse = new Button();
    // Step 4
    readonly Label summary = new Label();

    public Wizard()
    {
        Text = "GOJO MOD MENU";
        ClientSize = new Size(760, 540);
        FormBorderStyle = FormBorderStyle.FixedSingle;
        MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Bg;
        ForeColor = Fg;
        Font = new Font("Segoe UI", 10f);
        try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }

        title.Text = "GOJO MOD MENU";
        title.Font = new Font("Segoe UI", 22f, FontStyle.Bold);
        title.ForeColor = Accent;
        title.SetBounds(28, 18, 500, 44);
        stepLabel.Font = new Font("Segoe UI", 10.5f);
        stepLabel.ForeColor = Dim;
        stepLabel.SetBounds(30, 64, 700, 24);
        body.SetBounds(28, 100, 704, 370);
        body.BackColor = Panel_;
        Controls.AddRange(new Control[] { title, stepLabel, body });

        StyleButton(back, "Back", 470);
        StyleButton(next, "Next", 610);
        back.Click += delegate { Go(step - 1); };
        next.Click += delegate { OnNext(); };
        Controls.AddRange(new Control[] { back, next });

        for (int i = 0; i < 4; i++)
        {
            pages[i] = new Panel { Dock = DockStyle.Fill, BackColor = Panel_, Visible = false };
            body.Controls.Add(pages[i]);
        }
        BuildGoal(pages[0]);
        BuildEmulator(pages[1]);
        BuildGame(pages[2]);
        BuildReady(pages[3]);
        Go(0);
    }

    void StyleButton(Button b, string text, int x)
    {
        b.Text = text;
        b.SetBounds(x, 486, 122, 38);
        b.FlatStyle = FlatStyle.Flat;
        b.FlatAppearance.BorderColor = Accent;
        b.BackColor = Panel_;
        b.ForeColor = Fg;
        b.Cursor = Cursors.Hand;
    }

    static Label Text_(Control parent, string text, int x, int y, int w, int h, Color? color = null, float size = 10f, FontStyle style = FontStyle.Regular)
    {
        var l = new Label { Text = text, ForeColor = color ?? Fg, Font = new Font("Segoe UI", size, style) };
        l.SetBounds(x, y, w, h);
        parent.Controls.Add(l);
        return l;
    }

    static void Radio(Control parent, RadioButton r, string text, string detail, int y)
    {
        r.Text = text;
        r.Font = new Font("Segoe UI", 11.5f, FontStyle.Bold);
        r.ForeColor = Fg;
        r.SetBounds(24, y, 640, 28);
        r.Cursor = Cursors.Hand;
        parent.Controls.Add(r);
        Text_(parent, detail, 48, y + 28, 620, 44, Dim, 9.5f);
    }

    void BuildGoal(Panel p)
    {
        Text_(p, "What do you want to do?", 24, 20, 640, 30, Fg, 13f, FontStyle.Bold);
        Radio(p, goalPlay, "Play as GOJO SATORU", "Install the GOJO build beside your emulator (its own exe is never replaced) and start the game with GOJO's model, sounds and powers.", 70);
        Radio(p, goalRemove, "Remove GOJO from my emulator", "Delete the GOJO copies (vodka-gojo.exe, darner-gojo.exe) from the emulator folder. Your saves and the emulator are not touched.", 150);
        goalPlay.Checked = true;
        Text_(p, "In game: F4 opens the menu, GOJO SATORU > SKIN GOJO turns GOJO on (and a white dot crosshair).\r\n" +
                 "W blue, X red, C purple, V teleport (with Shift and Ctrl), F2 Infinity. Offline, single player only.",
              24, 260, 660, 60, Dim, 9.5f);
    }

    void BuildEmulator(Panel p)
    {
        Text_(p, "Which emulator do you play with?", 24, 20, 640, 30, Fg, 13f, FontStyle.Bold);
        Radio(p, buildVodka, "Vodka v0.4.15  (also for larp)", "Vodka is larp renamed: same settings, same saves. larp players: install Vodka v0.4.15 and pick it here.", 62);
        Radio(p, buildDarner, "Darner v2026.12.04.01", "Darner, with its own F1 settings menu.", 134);
        buildVodka.Checked = s.Build == Build.Vodka;
        buildDarner.Checked = s.Build == Build.Darner;
        foreach (var pair in new[] { Tuple.Create(buildVodka, Build.Vodka), Tuple.Create(buildDarner, Build.Darner) })
        {
            if (File.Exists(Files.Source(pair.Item2))) continue;
            pair.Item1.Enabled = false;
            pair.Item1.Text += "  — not in this package";
            if (pair.Item1.Checked) (pair.Item2 == Build.Vodka ? buildDarner : buildVodka).Checked = true;
        }
        buildVodka.CheckedChanged += delegate { CheckEmulator(); };
        Text_(p, "Emulator folder (the one with vodka.exe or darner.exe):", 24, 200, 640, 24);
        emuBox.SetBounds(24, 226, 540, 28);
        emuBox.BackColor = Bg;
        emuBox.ForeColor = Fg;
        emuBox.BorderStyle = BorderStyle.FixedSingle;
        emuBox.Text = s.EmulatorDir;
        emuBox.TextChanged += delegate { CheckEmulator(); };
        p.Controls.Add(emuBox);
        var browse = new Button { Text = "Browse..." };
        StyleButton(browse, "Browse...", 574);
        browse.SetBounds(574, 224, 106, 30);
        browse.Click += delegate
        {
            using (var d = new FolderBrowserDialog { Description = "The emulator's folder (vodka.exe or darner.exe)", SelectedPath = emuBox.Text })
                if (d.ShowDialog(this) == DialogResult.OK) emuBox.Text = d.SelectedPath;
        };
        p.Controls.Add(browse);
        emuStatus.SetBounds(24, 266, 660, 90);
        emuStatus.Font = new Font("Segoe UI", 9.5f);
        p.Controls.Add(emuStatus);
    }

    Build Chosen { get { return buildDarner.Checked ? Build.Darner : Build.Vodka; } }

    bool CheckEmulator()
    {
        var b = Chosen;
        string dir = emuBox.Text.Trim().Trim('"');
        string exe = Files.EmulatorExe(b, dir);
        var lines = new List<string>();
        bool ok = exe != null;
        if (!ok) lines.Add("✗ " + (b == Build.Darner ? "No darner.exe" : "No vodka.exe") + " in this folder.");
        else
        {
            lines.Add("✓ Found " + Path.GetFileName(exe) + ".");
            if (b == Build.Vodka && Path.GetFileName(exe).Equals("larp.exe", StringComparison.OrdinalIgnoreCase))
                lines.Add("! This is larp: the GOJO build is made for Vodka v0.4.15. Installing Vodka is recommended.");
            lines.Add(File.Exists(Path.Combine(dir, "D3D12", "D3D12Core.dll")) ? "✓ D3D12 runtime present." : "! No D3D12\\D3D12Core.dll: install the emulator's components first.");
            if (b == Build.Vodka)
                lines.Add(Directory.Exists(Path.Combine(dir, "shader-replace")) ? "✓ shader-replace folder present." : "! No shader-replace folder: extract the whole Vodka archive.");
        }
        if (!File.Exists(Files.Source(b))) { ok = false; lines.Add("✗ This package has no " + Files.OurExeName(b) + " (builds folder missing?)."); }
        emuStatus.Text = string.Join("\r\n", lines);
        emuStatus.ForeColor = ok ? Good : Red;
        return ok;
    }

    void BuildGame(Panel p)
    {
        Text_(p, "The game and GOJO's options", 24, 20, 640, 30, Fg, 13f, FontStyle.Bold);
        Text_(p, "The game (game_scarlett_master.exe):", 24, 60, 640, 24);
        gameBox.SetBounds(24, 86, 540, 28);
        gameBox.BackColor = Bg;
        gameBox.ForeColor = Fg;
        gameBox.BorderStyle = BorderStyle.FixedSingle;
        gameBox.TextChanged += delegate { CheckGame(); };
        p.Controls.Add(gameBox);
        var browse = new Button();
        StyleButton(browse, "Browse...", 574);
        browse.SetBounds(574, 84, 106, 30);
        browse.Click += delegate
        {
            using (var d = new OpenFileDialog { Filter = "The game|game_scarlett_master.exe|Programs|*.exe", Title = "Find game_scarlett_master.exe" })
            {
                if (File.Exists(gameBox.Text)) d.InitialDirectory = Path.GetDirectoryName(gameBox.Text);
                if (d.ShowDialog(this) == DialogResult.OK) gameBox.Text = d.FileName;
            }
        };
        p.Controls.Add(browse);
        gameStatus.SetBounds(24, 118, 660, 24);
        gameStatus.Font = new Font("Segoe UI", 9.5f);
        p.Controls.Add(gameStatus);

        Text_(p, "GOJO's look at the start (VISAGE GOJO changes it in game):", 24, 156, 420, 24);
        lookBox.DropDownStyle = ComboBoxStyle.DropDownList;
        lookBox.SetBounds(450, 154, 230, 28);
        lookBox.BackColor = Bg;
        lookBox.ForeColor = Fg;
        lookBox.FlatStyle = FlatStyle.Flat;
        p.Controls.Add(lookBox);

        consoleLabel.Text = "Console profile:";
        consoleLabel.SetBounds(24, 196, 420, 24);
        p.Controls.Add(consoleLabel);
        consoleBox.DropDownStyle = ComboBoxStyle.DropDownList;
        consoleBox.Items.AddRange(new object[] { "Series X (sharper)", "Series S (lighter)" });
        consoleBox.SetBounds(450, 194, 230, 28);
        consoleBox.BackColor = Bg;
        consoleBox.ForeColor = Fg;
        consoleBox.FlatStyle = FlatStyle.Flat;
        p.Controls.Add(consoleBox);

        dataLabel.Text = "Saves folder (empty = the one Vodka's launcher uses):";
        dataLabel.SetBounds(24, 232, 420, 24);
        p.Controls.Add(dataLabel);
        dataBox.SetBounds(24, 256, 540, 28);
        dataBox.BackColor = Bg;
        dataBox.ForeColor = Fg;
        dataBox.BorderStyle = BorderStyle.FixedSingle;
        dataBox.Text = s.DataDir;
        p.Controls.Add(dataBox);
        dataBrowse.Text = "Browse...";
        StyleButton(dataBrowse, "Browse...", 574);
        dataBrowse.SetBounds(574, 254, 106, 30);
        dataBrowse.Click += delegate
        {
            using (var d = new FolderBrowserDialog { Description = "Vodka's data folder (it holds 7952987A, your saves)", SelectedPath = dataBox.Text })
                if (d.ShowDialog(this) == DialogResult.OK) dataBox.Text = d.SelectedPath;
        };
        p.Controls.Add(dataBrowse);

        skipIntro.Text = "Skip the intro videos";
        skipIntro.SetBounds(24, 296, 400, 28);
        skipIntro.Checked = s.SkipIntro;
        p.Controls.Add(skipIntro);
        closeAfter.Text = "Close this window once the game starts";
        closeAfter.SetBounds(24, 326, 400, 28);
        closeAfter.Checked = s.CloseAfterStart;
        p.Controls.Add(closeAfter);
    }

    void FillGame()
    {
        if (string.IsNullOrEmpty(gameBox.Text))
        {
            string text = s.GameExe;
            if (string.IsNullOrEmpty(text) && Chosen == Build.Vodka)
            {
                string where;
                var cfg = Launch.VodkaConfig(emuBox.Text.Trim(), out where);
                object paths, game;
                if (cfg != null && cfg.TryGetValue("paths", out paths) && ((Dictionary<string, object>)paths).TryGetValue("gameDir", out game) && game != null)
                {
                    string f = Path.Combine(game.ToString(), "game_scarlett_master.exe");
                    if (File.Exists(f)) text = f;
                }
            }
            gameBox.Text = text;
        }
        lookBox.Items.Clear();
        int chosen = 0;
        for (int i = 0; i < Files.Looks.GetLength(0); i++)
        {
            if (!File.Exists(Path.Combine(Files.ModDir, "models", Files.Looks[i, 1]))) continue;
            lookBox.Items.Add(new LookItem(Files.Looks[i, 0], Files.Looks[i, 2]));
            if (Files.Looks[i, 0] == s.Look) chosen = lookBox.Items.Count - 1;
        }
        if (lookBox.Items.Count == 0) lookBox.Items.Add(new LookItem("bandeau", "(no model in gojo-mod)"));
        lookBox.SelectedIndex = chosen;
        bool vodka = Chosen == Build.Vodka;
        consoleLabel.Visible = consoleBox.Visible = skipIntro.Visible = dataLabel.Visible = dataBox.Visible = dataBrowse.Visible = vodka;
        string console = s.Console;
        if (string.IsNullOrEmpty(console) && vodka)
        {
            string where;
            var cfg = Launch.VodkaConfig(emuBox.Text.Trim(), out where);
            object launch, c;
            if (cfg != null && cfg.TryGetValue("launch", out launch) && ((Dictionary<string, object>)launch).TryGetValue("console", out c) && c != null) console = c.ToString();
        }
        consoleBox.SelectedIndex = console == "series-s" ? 1 : 0;
        CheckGame();
    }

    class LookItem
    {
        public readonly string Key, Name;
        public LookItem(string key, string name) { Key = key; Name = name; }
        public override string ToString() { return Name; }
    }

    bool CheckGame()
    {
        bool ok = File.Exists(gameBox.Text.Trim().Trim('"')) && Path.GetFileName(gameBox.Text.Trim().Trim('"')).EndsWith(".exe", StringComparison.OrdinalIgnoreCase);
        gameStatus.Text = ok ? "✓ Game found." : "✗ Choose game_scarlett_master.exe (the Xbox Series game, build 1.0.2.1).";
        gameStatus.ForeColor = ok ? Good : Red;
        return ok;
    }

    void BuildReady(Panel p)
    {
        Text_(p, "Ready", 24, 20, 640, 30, Fg, 13f, FontStyle.Bold);
        summary.SetBounds(24, 60, 660, 300);
        summary.Font = new Font("Segoe UI", 10f);
        p.Controls.Add(summary);
    }

    void Collect()
    {
        s.Build = Chosen;
        s.EmulatorDir = emuBox.Text.Trim().Trim('"');
        s.GameExe = gameBox.Text.Trim().Trim('"');
        var look = lookBox.SelectedItem as LookItem;
        if (look != null) s.Look = look.Key;
        s.Console = Chosen == Build.Vodka ? (consoleBox.SelectedIndex == 1 ? "series-s" : "series-x") : s.Console;
        if (Chosen == Build.Vodka) s.DataDir = dataBox.Text.Trim().Trim('"');
        s.SkipIntro = skipIntro.Checked;
        s.CloseAfterStart = closeAfter.Checked;
    }

    public void Show(int to) { Go(to); }

    void Go(int to)
    {
        if (to < 0 || to > 3) return;
        step = to;
        for (int i = 0; i < 4; i++) pages[i].Visible = i == step;
        string[] names = { "Goal", "Emulator", "Game and options", "Play" };
        stepLabel.Text = "Step " + (step + 1) + " of 4  —  " + names[step];
        back.Visible = step > 0;
        next.Text = step == 3 ? "PLAY" : (step == 1 && goalRemove.Checked ? "Remove" : "Next");
        next.BackColor = step == 3 ? Accent : Panel_;
        next.ForeColor = step == 3 ? Bg : Fg;
        if (step == 1) CheckEmulator();
        if (step == 2) FillGame();
        if (step == 3)
        {
            Collect();
            string error;
            var plan = Launch.MakePlan(s, out error);
            var sb = new StringBuilder();
            sb.AppendLine("Emulator:  " + (s.Build == Build.Darner ? "Darner v2026.12.04.01" : "Vodka v0.4.15") + "  (" + s.EmulatorDir + ")");
            sb.AppendLine("Game:  " + s.GameExe);
            var look = lookBox.SelectedItem as LookItem;
            sb.AppendLine("GOJO's look:  " + (look != null ? look.Name : s.Look) + (s.Build == Build.Vodka ? "      Console:  " + (s.Console == "series-s" ? "Series S" : "Series X") : ""));
            sb.AppendLine();
            sb.AppendLine("PLAY copies " + Files.OurExeName(s.Build) + " into the emulator folder (if needed) and starts the game.");
            sb.AppendLine("The first start may compile shaders for a while; later ones are quick.");
            sb.AppendLine();
            sb.AppendLine("In game:  F4 menu  ·  GOJO SATORU > SKIN GOJO  ·  W  X  C  V  (+ Shift, Ctrl)  ·  F2 Infinity");
            if (plan == null) sb.AppendLine().AppendLine("✗ " + error);
            else foreach (var n in plan.Notes.Where(n => !n.StartsWith("Vodka settings"))) sb.AppendLine("! " + n);
            summary.Text = sb.ToString();
            summary.ForeColor = plan == null ? Red : Fg;
        }
    }

    void OnNext()
    {
        if (step == 0) { Go(1); return; }
        if (step == 1)
        {
            if (goalRemove.Checked)
            {
                s.EmulatorDir = emuBox.Text.Trim().Trim('"');
                if (!Directory.Exists(s.EmulatorDir)) { MessageBox.Show(this, "Choose the emulator folder first.", "GOJO MOD MENU"); return; }
                MessageBox.Show(this, Launch.Remove(s), "GOJO MOD MENU");
                s.Save();
                return;
            }
            if (!CheckEmulator()) { MessageBox.Show(this, emuStatus.Text, "GOJO MOD MENU", MessageBoxButtons.OK, MessageBoxIcon.Warning); return; }
            Go(2);
            return;
        }
        if (step == 2)
        {
            if (!CheckGame()) { MessageBox.Show(this, gameStatus.Text, "GOJO MOD MENU", MessageBoxButtons.OK, MessageBoxIcon.Warning); return; }
            Go(3);
            return;
        }
        Collect();
        s.Save();
        string error;
        var plan = Launch.MakePlan(s, out error);
        if (plan == null) { MessageBox.Show(this, error, "GOJO MOD MENU", MessageBoxButtons.OK, MessageBoxIcon.Error); return; }
        Cursor = Cursors.WaitCursor;
        error = Launch.Install(s);
        if (error == null && s.Build == Build.Vodka && Launch.NvProfile(plan.Exe, false) == 2)
        {
            Cursor = Cursors.Default;
            var answer = MessageBox.Show(this, "Vodka sets NVIDIA's shader heap setting for each program name, once, which needs " +
                "administrator rights (Windows will ask). Without it the game may crash on NVIDIA cards.\r\n\r\nSet it now for " +
                Files.OurExeName(s.Build) + "?", "GOJO MOD MENU", MessageBoxButtons.YesNo, MessageBoxIcon.Question);
            if (answer == DialogResult.Yes) Launch.NvProfile(plan.Exe, true);
            Cursor = Cursors.WaitCursor;
        }
        if (error == null) error = Launch.Start(plan);
        Cursor = Cursors.Default;
        if (error != null) { MessageBox.Show(this, error, "GOJO MOD MENU", MessageBoxButtons.OK, MessageBoxIcon.Error); return; }
        if (s.CloseAfterStart) Close();
        else MessageBox.Show(this, "The game is starting. Have fun!", "GOJO MOD MENU");
    }
}
