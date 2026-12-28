// The launcher's window: a fighter-select screen. The characters on the left, the one picked on his poster, his outfits
// under him, INSTALL (then PLAY) at the bottom right; Options, Uninstall and the versions in the bar at the top.
// Everything is laid out on a screen 750 units tall (at least 1080 wide), then scaled to the window and to Windows' scaling.
// Keys: up and down pick a character, left and right an outfit, Enter is the button.
//
// License: GPL-3.0-or-later (part of vicesouls).

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Shell;
using System.Windows.Threading;

/// Words other than titles: Windows' own narrow and sober faces.
static class Words
{
    public static readonly FontFamily Face = new FontFamily("Bahnschrift, Segoe UI");

    public static FormattedText Text(string s, double size, Brush b, double wide = 0, bool bold = false, int lines = 0)
    {
#pragma warning disable 618 // the other one needs a newer .NET
        var t = new FormattedText(s, System.Globalization.CultureInfo.InvariantCulture, FlowDirection.LeftToRight,
            new Typeface(Face, FontStyles.Normal, bold ? FontWeights.SemiBold : FontWeights.Normal, FontStretches.SemiCondensed), size, b);
        if (wide > 0) t.MaxTextWidth = wide;
        if (lines > 0) { t.MaxLineCount = lines; t.Trimming = TextTrimming.CharacterEllipsis; }
        return t;
    }
}

/// Something to press: how far the mouse is on it (Hover, 0 to 1), how far it is picked (On) and pressed (Down), each on its way.
abstract class Pressed : FrameworkElement
{
    static DependencyProperty Way(string name) { return DependencyProperty.Register(name, typeof(double), typeof(Pressed), new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender)); }
    public static readonly DependencyProperty HoverProperty = Way("Hover"), OnProperty = Way("On"), DownProperty = Way("Down");
    public double Hover { get { return (double)GetValue(HoverProperty); } set { SetValue(HoverProperty, value); } }
    public double On { get { return (double)GetValue(OnProperty); } set { SetValue(OnProperty, value); } }
    public double Down { get { return (double)GetValue(DownProperty); } set { SetValue(DownProperty, value); } }
    public Action Do;

    protected Pressed() { Cursor = Cursors.Hand; }

    public void Go(DependencyProperty p, double to, int ms)
    {
        BeginAnimation(p, Poster.Ease(to, ms));
    }

    /// At once, for a picture of the window.
    public void Set(DependencyProperty p, double to) { BeginAnimation(p, null); SetValue(p, to); }

    protected override void OnMouseEnter(MouseEventArgs e) { Go(HoverProperty, 1, 130); }
    protected override void OnMouseLeave(MouseEventArgs e) { Go(HoverProperty, 0, 170); Go(DownProperty, 0, 120); }
    protected override void OnMouseLeftButtonDown(MouseButtonEventArgs e) { if (IsEnabled) Go(DownProperty, 1, 50); e.Handled = true; }
    protected override void OnMouseLeftButtonUp(MouseButtonEventArgs e)
    {
        bool was = Down > 0;
        Go(DownProperty, 0, 160);
        e.Handled = true;
        if (was && IsEnabled && Do != null) Do();
    }

    protected static Color Mix(Color a, Color b, double k)
    {
        k = Math.Max(0, Math.Min(1, k));
        return Color.FromRgb((byte)(a.R + (b.R - a.R) * k), (byte)(a.G + (b.G - a.G) * k), (byte)(a.B + (b.B - a.B) * k));
    }
}

/// A character in the list: a leaning strip with his face; the picked one comes out of the list in his own colour.
class Row : Pressed
{
    public readonly Character Who;
    readonly Theme t;
    readonly BitmapSource face;
    readonly double tall;
    public const double Wide = 356;

    public Row(Character who, double pitch)
    {
        Who = who;
        t = Themes.Of(who.Folder);
        tall = pitch - 5;
        face = Pictures.Face(who);
        Width = Wide;
        Height = pitch;
        Name = who.Folder;
    }

    protected override void OnRender(DrawingContext dc)
    {
        double lean = tall * 0.30, on = On, x = 22 + 7 * Hover * (1 - on) + 14 * on, right = x + 262 + 34 * on;
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, 300, Height));
        // His strip's shadow on the poster, when picked.
        if (on > 0.01) dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Letters.Poly(x + lean + 7, 6, right + lean + 9, 6, right + 9, tall + 5, x + 7, tall + 5));
        Color ground = Mix(Mix(Themes.Coal, Themes.Ash, Hover), t.Accent, on);
        // The end is cut the other way on the picked one: a blade.
        var strip = Letters.Poly(x + lean, 0, right + lean - 10 * on, 0, right + 12 * on, tall * 0.5, right - 4 * on, tall, x, tall);
        dc.DrawGeometry(Themes.Fill(ground), null, strip);
        // His face, in the strip's own shape.
        double fx = x + 7 * on, wide = 74;
        var hole = Letters.Poly(fx + lean, 0, fx + lean + wide, 0, fx + wide, tall, fx, tall);
        dc.DrawGeometry(Themes.Fill(Mix(Mix(Themes.Ash, t.Deep, 0.55 + 0.3 * Hover), t.Slab, on)), null, hole);
        if (face != null)
        {
            dc.PushClip(hole);
            dc.PushOpacity(0.72 + 0.28 * Math.Max(on, Hover));
            double h = tall * (1.0 + 0.08 * Math.Max(on, Hover)), w = h * face.PixelWidth / face.PixelHeight;
            dc.DrawImage(face, new Rect(fx + (wide + lean) / 2 - w / 2, tall - h, w, h));
            dc.Pop();
            dc.Pop();
        }
        // The marker: a blade of paper before the picked one, a thin one under the mouse.
        double blade = 7 * on + 3 * Hover * (1 - on);
        if (blade > 0.1) dc.DrawGeometry(Themes.Fill(Themes.Paper), null, Letters.Poly(x + lean - 6, 0, x + lean - 6 + blade, 0, x - 6 + blade, tall, x - 6, tall));
        // (Never half way: it would be the strip's own grey.)
        Color ink = on > 0.4 ? Themes.On(t.Accent) : Mix(Themes.Smoke, Themes.Paper, 0.45 + 0.55 * Hover);
        double most = right - (x + wide + lean) - 14, cap = Letters.Fit(Who.Name, Math.Min(20, tall * 0.44), most);
        dc.DrawGeometry(Themes.Fill(ink), null, Letters.Make(Who.Name, x + wide + lean * 0.5 + 12, (tall - cap) / 2, cap));
    }
}

/// An outfit: a leaning manga panel with him to the chest.
class Panel_ : Pressed
{
    public readonly string Look;
    readonly Theme t;
    readonly BitmapSource pic;
    readonly bool cut;
    public const double Lean = 13;

    public Panel_(Character who, string look, double wide, double tall)
    {
        Look = look;
        t = Themes.Of(who.Folder);
        pic = Pictures.Bust(who, look);
        cut = pic != null;
        if (!cut) pic = Pictures.Old(who, look);
        Width = wide + Lean;
        Height = tall + 14;
    }

    protected override void OnRender(DrawingContext dc)
    {
        double w = Width - Lean, h = Height - 14, up = 12 - 5 * Hover * (1 - On) - 12 * On;
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, Width, Height));
        dc.PushTransform(new TranslateTransform(0, up));
        if (On > 0.01) dc.DrawGeometry(Themes.Fill(t.Accent), null, Letters.Poly(Lean + 5, 6, w + Lean + 5, 6, w + 5, h + 5, 5, h + 5));
        var frame = Letters.Poly(Lean, 0, w + Lean, 0, w, h, 0, h);
        dc.DrawGeometry(Themes.Fill(Mix(Mix(t.Deep, Themes.Ink, 0.35), t.Slab, Math.Max(On, Hover * 0.7))), null, frame);
        dc.PushClip(frame);
        dc.PushOpacity(0.62 + 0.38 * Math.Max(On, Hover));
        if (pic != null)
        {
            // Never pulled: as large as covers the panel, his head kept in it.
            double k = Math.Max((w + Lean) / pic.PixelWidth, h / pic.PixelHeight);
            double pw = pic.PixelWidth * k, ph = pic.PixelHeight * k;
            dc.DrawImage(pic, new Rect((w + Lean - pw) / 2, cut ? h - ph : Math.Min(0, (h - ph) * 0.12), pw, ph));
        }
        dc.Pop();
        dc.Pop();
        var edge = new Pen(Themes.Fill(Mix(Mix(Themes.Smoke, Themes.Paper, Hover), Themes.Paper, On)), 1.6 + 2 * On) { LineJoin = PenLineJoin.Miter };
        dc.DrawGeometry(null, edge, frame);
        dc.Pop();
    }
}

/// INSTALL, then PLAY: a slab cut with a knife. While it installs, it fills.
class Big : Pressed
{
    public static readonly DependencyProperty FullProperty = DependencyProperty.Register("Full", typeof(double), typeof(Big), new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender));
    public static readonly DependencyProperty ColourProperty = DependencyProperty.Register("Colour", typeof(Color), typeof(Big), new FrameworkPropertyMetadata(Colors.White, FrameworkPropertyMetadataOptions.AffectsRender));
    string text = "", under = "";
    bool working;

    public Color Colour { get { return (Color)GetValue(ColourProperty); } set { SetValue(ColourProperty, value); } }
    public bool Working { get { return working; } set { working = value; InvalidateVisual(); } }
    public string Text { get { return text; } }

    public Big() { Width = 316; Height = 92; }

    public void Say(string big, string small) { text = big; under = small; InvalidateVisual(); }

    protected override void OnRender(DrawingContext dc)
    {
        double w = Width - 14, h = Height - 12, push = 5 * Down, x = -7 * Hover * (working ? 0 : 1);
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, Width, Height));
        Func<double, double, Geometry> slab = (dx, dy) => Letters.Poly(24 + dx, dy, w - 34 + dx, dy, w - 30 + dx, dy + 9, w + dx, dy + 6, w - 25 + dx, dy + h, 96 + dx, dy + h, 92 + dx, dy + h - 7, dx, dy + h - 3);
        // The sheet under it, that it is pressed onto.
        dc.DrawGeometry(Themes.Fill(working ? Themes.Ash : Themes.Paper), null, slab(9, 9));
        dc.PushTransform(new TranslateTransform(x + push, push));
        var shape = slab(0, 0);
        Color ground = working ? Themes.Coal : Mix(Colour, Themes.Paper, Hover);
        dc.DrawGeometry(Themes.Fill(ground), null, shape);
        Color ink = Themes.On(ground);
        dc.PushClip(shape);
        double full = (double)GetValue(FullProperty);
        var bar = Letters.Poly(-30, 0, -30 + (w + 60) * full + 25, 0, -30 + (w + 60) * full, h, -30, h);
        if (working) dc.DrawGeometry(Themes.Fill(Colour), null, bar);
        else if (Hover > 0.01)
            // Cuts of his colour come through from the right.
            for (int i = 0; i < 3; i++)
            {
                double at = w + 30 - Hover * (44 + i * 26), wide = 15 - i * 5;
                dc.DrawGeometry(Themes.Fill(Colour), null, Letters.Poly(at + 24, 0, at + 24 + wide, 0, at + wide, h, at, h));
            }
        dc.Pop();
        bool two = !string.IsNullOrEmpty(under);
        double tall = Letters.Fit(text, two ? 38 : 48, w - 96), wide_ = Letters.Width(text, tall);
        double tx = (w - wide_) / 2 - tall * 0.09 + 2 - 8 * Hover * (working ? 0 : 1), ty = two ? 12 : (h - tall) / 2;
        var word = Letters.Make(text, tx, ty, tall);
        dc.DrawGeometry(Themes.Fill(ink), null, word);
        // Over the bar, the same word in the ink read there.
        if (working)
        {
            dc.PushClip(Geometry.Combine(bar, shape, GeometryCombineMode.Intersect, null));
            dc.DrawGeometry(Themes.Fill(Themes.On(Colour)), null, word);
            dc.Pop();
        }
        if (two)
        {
            double s = Letters.Fit(under, 13, w - 110);
            dc.DrawGeometry(Themes.Fill(ink), null, Letters.Make(under, (w - Letters.Width(under, s)) / 2 - 8 * Hover - 6, h - 13 - s, s));
        }
        dc.Pop();
    }
}

/// A word to press (the top bar, the dialogs).
class Link : Pressed
{
    readonly string text;
    readonly double tall;
    readonly bool strong;
    /// `strong`: on a cut slab.
    public Link(string text, double tall, bool strong = false)
    {
        this.text = text;
        this.tall = tall;
        this.strong = strong;
        Width = Letters.Width(text, tall) + (strong ? 44 : 20);
        Height = strong ? tall + 20 : 32;
    }

    protected override void OnRender(DrawingContext dc)
    {
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, Width, Height));
        double y = (Height - tall) / 2;
        if (strong)
        {
            Color ground = Mix(On > 0.5 ? Themes.Paper : Themes.Ash, On > 0.5 ? Colors.White : Themes.Smoke, Hover);
            dc.PushTransform(new TranslateTransform(2 * Down, 2 * Down));
            dc.DrawGeometry(Themes.Fill(ground), null, Letters.Poly(9, 0, Width, 0, Width - 9, Height, 0, Height));
            dc.DrawGeometry(Themes.Fill(Themes.On(ground)), null, Letters.Make(text, 21, y, tall));
            dc.Pop();
            return;
        }
        dc.DrawGeometry(Themes.Fill(Mix(Themes.Smoke, Themes.Paper, Hover)), null, Letters.Make(text, 9, y, tall));
        if (Hover > 0.01) dc.DrawGeometry(Themes.Fill(Themes.Paper), null, Letters.Poly(9, y + tall + 4, 9 + (Width - 20) * Hover, y + tall + 4, 7 + (Width - 20) * Hover, y + tall + 6, 8, y + tall + 6));
    }
}

/// Minimize, maximize and close, drawn.
class Mark : Pressed
{
    readonly int kind;
    readonly Window of;
    public Mark(Window of, int kind) { this.of = of; this.kind = kind; Width = 42; Height = 32; Do = Act; Cursor = Cursors.Arrow; }

    void Act()
    {
        if (kind == 0) of.WindowState = WindowState.Minimized;
        else if (kind == 1) of.WindowState = of.WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
        else of.Close();
    }

    protected override void OnRender(DrawingContext dc)
    {
        dc.DrawRectangle(Themes.Fill(kind == 2 ? Themes.Wrong : Themes.Ash, Hover), null, new Rect(0, 0, Width, Height));
        var p = new Pen(Themes.Fill(Mix(Themes.Smoke, kind == 2 ? Themes.Ink : Themes.Paper, Hover)), 1.6);
        double x = Width / 2, y = Height / 2;
        if (kind == 0) dc.DrawLine(p, new Point(x - 5, y + 4), new Point(x + 5, y + 4));
        else if (kind == 1) dc.DrawRectangle(null, p, new Rect(x - 5, y - 5, 10, 10));
        else { dc.DrawLine(p, new Point(x - 5, y - 5), new Point(x + 5, y + 5)); dc.DrawLine(p, new Point(x - 5, y + 5), new Point(x + 5, y - 5)); }
    }
}

/// What both windows are: ink, paper's grain, Windows' own frame taken off (its snapping and its edges kept).
class Sheet : Window, System.Windows.Forms.IWin32Window
{
    protected readonly Canvas all = new Canvas { ClipToBounds = true };
    readonly Border margin = new Border();

    public IntPtr Handle { get { return new WindowInteropHelper(this).Handle; } }

    protected Sheet(bool sized)
    {
        Background = Themes.Fill(Themes.Ink);
        UseLayoutRounding = true;
        WindowStyle = WindowStyle.SingleBorderWindow;
        ResizeMode = sized ? ResizeMode.CanResize : ResizeMode.NoResize;
        WindowChrome.SetWindowChrome(this, new WindowChrome { CaptionHeight = 0, CornerRadius = new CornerRadius(0), GlassFrameThickness = new Thickness(0, 0, 0, 1), ResizeBorderThickness = new Thickness(sized ? 6 : 0), UseAeroCaptionButtons = false });
        try { using (var i = System.Drawing.Icon.ExtractAssociatedIcon(System.Windows.Forms.Application.ExecutablePath)) Icon = Imaging.CreateBitmapSourceFromHIcon(i.Handle, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions()); } catch { }
        margin.Child = all;
        Content = margin;
        // Maximized, Windows puts the edges out of the screen.
        StateChanged += delegate
        {
            var b = SystemParameters.WindowResizeBorderThickness;
            margin.Padding = WindowState == WindowState.Maximized ? new Thickness(b.Left + 4, b.Top + 4, b.Right + 4, b.Bottom + 4) : new Thickness(0);
        };
    }

    /// The bar that moves the window.
    protected void Handle_(UIElement e)
    {
        e.MouseLeftButtonDown += (o, a) =>
        {
            if (a.ClickCount == 2 && ResizeMode == ResizeMode.CanResize) { WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized; return; }
            if (a.ButtonState == MouseButtonState.Pressed) try { DragMove(); } catch (InvalidOperationException) { }
        };
    }

    protected static T Put<T>(Canvas on, T e, double x, double y) where T : UIElement
    {
        Canvas.SetLeft(e, x);
        Canvas.SetTop(e, y);
        if (!on.Children.Contains(e)) on.Children.Add(e);
        return e;
    }

    Size posed;

    /// The window's content as a picture, without the window shown (--shot).
    public void Picture(double wide, double high, double scale, string file)
    {
        // (The border itself: what is taken out of its parent is never laid out again.)
        if (posed != new Size(wide, high)) Pose(wide, high);
        posed = new Size(wide, high);
        all.Width = wide;
        all.Height = high;
        all.Background = Background;
        margin.Measure(new Size(wide, high));
        margin.Arrange(new Rect(0, 0, wide, high));
        margin.UpdateLayout();
        if (file == null) return;
        var b = new RenderTargetBitmap((int)Math.Round(wide * scale), (int)Math.Round(high * scale), 96 * scale, 96 * scale, PixelFormats.Pbgra32);
        b.Render(margin);
        var png = new PngBitmapEncoder();
        png.Frames.Add(BitmapFrame.Create(b));
        using (var f = File.Create(file)) png.Save(f);
    }

    /// Lays everything out for this size.
    protected virtual void Pose(double wide, double high) { }
}

class MainWindow : Sheet
{
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern uint MapVirtualKey(uint code, uint kind);

    /// Z on a QWERTY keyboard, W on an AZERTY one, Y on a QWERTZ one (scan code 0x2C).
    static string LeftOfX()
    {
        uint k = MapVirtualKey(0x2C, 1);
        return k >= 'A' && k <= 'Z' && k != 'X' && k != 'C' && k != 'V' ? ((char)k).ToString() : "Z";
    }

    readonly Settings s = Settings.Load();
    readonly Build build = Files.PackageBuild();
    readonly bool still;
    readonly List<Character> shown = Characters.All().Where(c => c.Offered).ToList();
    readonly List<Row> rows = new List<Row>();
    readonly List<Panel_> panels = new List<Panel_>();
    // The planes, from the back: the posters, what passes between two of them, the rest.
    readonly Canvas screen = new Canvas(), posters = new Canvas(), sweep = new Canvas(), front = new Canvas(), outfits = new Canvas();
    readonly ScaleTransform scale = new ScaleTransform(1, 1);
    readonly Big big = new Big();
    readonly Link options = new Link("OPTIONS", 12), uninstall = new Link("UNINSTALL", 12);
    readonly Border bar = new Border { Background = Brushes.Transparent };
    Mark[] marks;
    Poster poster;
    Drawn said, foot, about, keys, logo;
    string step = "", lookShown = "", hovered;
    Color stepColour = Themes.Smoke;
    double w = 1200, h = 750;
    int at = -1;
    bool busy;
    Updater.Release newer;
    FrameworkElement band;
    string bandText;
    /// How much of the bottom the outfits and the button take.
    const double Foot = 158;

    public Settings Current { get { return s; } }
    public List<Character> Shown_ { get { return shown; } }

    /// `still`: for a picture (nothing moves, nothing is asked of the network).
    public MainWindow(bool still = false) : base(true)
    {
        this.still = still;
        Title = "vicesouls";
        s.Build = build;
        MinWidth = 860;
        MinHeight = 560;
        var room = SystemParameters.WorkArea;
        Width = Math.Min(1200, room.Width * 0.96);
        Height = Math.Min(750, room.Height * 0.96);
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        screen.LayoutTransform = scale;
        all.Children.Add(screen);
        screen.Children.Add(posters);
        screen.Children.Add(sweep);
        screen.Children.Add(front);
        marks = new[] { new Mark(this, 0), new Mark(this, 1), new Mark(this, 2) };
        Handle_(bar);
        big.Do = Press;
        options.Do = delegate
        {
            if (busy) return;
            var o = new OptionsDialog(s) { Owner = this };
            if (o.ShowDialog() == true) { s.Save(); if (Who != null && Who.Folder == "gojo") lookShown = FirstLook(); Pose(all.ActualWidth, all.ActualHeight); Refresh_(); }
        };
        uninstall.Do = delegate
        {
            if (busy) return;
            if (string.IsNullOrEmpty(s.EmulatorDir)) { Ask.Tell(this, "UNINSTALL", "Nothing is installed."); return; }
            if (!Ask.Yes(this, "UNINSTALL", "Remove " + Files.ShownName(s) + " from " + s.EmulatorDir + "?\r\nYour emulator, game and saves are not touched.", "REMOVE", "KEEP")) return;
            Ask.Tell(this, "UNINSTALL", Launch.Remove(s));
            Refresh_();
        };
        PreviewKeyDown += Keyed;
        all.SizeChanged += (o, e) => { if (all.ActualWidth > 0) Pose(all.ActualWidth, all.ActualHeight); };
        at = shown.Count > 0 ? Math.Max(0, shown.FindIndex(c => c.Folder == Characters.Chosen(s).Folder)) : -1;
        lookShown = FirstLook();
        Refresh_();
        if (still) return;
        ContentRendered += delegate
        {
            // The others' pictures read ahead, while nothing is asked.
            var early = new Thread(() =>
            {
                foreach (var c in shown)
                {
                    Pictures.Face(c);
                    foreach (var l in LooksOf(c)) Pictures.Bust(c, l[0]);
                    var first = LooksOf(c).FirstOrDefault();
                    if (first != null) Pictures.Tall(c, first[0]);
                }
            }) { IsBackground = true, Priority = ThreadPriority.BelowNormal };
            early.Start();
        };
        // (Never over the local package: the public one would take its place.)
        if (s.UpdateCheck && !Settings.Local)
            Loaded += delegate
            {
                new Thread(() =>
                {
                    string error;
                    var r = Updater.Latest(out error);
                    if (r != null && Updater.Newer(r.Tag, Updater.Version))
                        try { Dispatcher.BeginInvoke((Action)(() => ShowUpdate(r))); } catch { }
                }) { IsBackground = true }.Start();
            };
    }

    Character Who { get { return at >= 0 ? shown[at] : null; } }
    Theme T { get { return Themes.Of(Who != null ? Who.Folder : ""); } }

    /// A character's outfits that have a picture here: the file's name, what it is called, GOJO's setting for it.
    static List<string[]> LooksOf(Character c)
    {
        var all = c.Folder == "gojo"
            ? Enumerable.Range(0, Files.Looks.GetLength(0)).Where(i => File.Exists(Path.Combine(Files.ModDir, "models", Files.Looks[i, 1])))
                .Select(i => new[] { Path.GetFileNameWithoutExtension(Files.Looks[i, 1]), Files.Looks[i, 2], Files.Looks[i, 0] }).Concat(c.Shots.Select(l => new[] { l[0], l[1], null }))
            : c.Shots.Select(l => new[] { l[0], l[1], null });
        return all.Where(l => Pictures.Has(c, l[0])).ToList();
    }

    /// The one shown first: GOJO's is the one he starts with.
    string FirstLook()
    {
        if (Who == null) return "";
        var l = LooksOf(Who);
        var his = l.FirstOrDefault(x => x[2] != null && x[2] == s.Look) ?? l.FirstOrDefault();
        return his != null ? his[0] : "";
    }

    protected override void Pose(double wide, double high)
    {
        double k = Math.Min(high / 750, wide / 1080);
        w = wide / k;
        h = high / k;
        scale.ScaleX = scale.ScaleY = k;
        screen.Width = w;
        screen.Height = h;
        sweep.Children.Clear();
        posters.Children.Clear();
        poster = new Poster(Who, lookShown, w, h, Foot, still);
        posters.Children.Add(poster);
        front.Children.Clear();
        rows.Clear();
        double top = 32 + (band != null ? 50 : 0);

        // The bottom: torn ink, over his legs.
        foot = Put(front, new Drawn(dc =>
        {
            var ink = Themes.Fill(Themes.Ink);
            var r = new Random(4);
            var p = new List<double> { 0, h, 0, h - 92 };
            for (double x = 0; x < w + 20; x += 13 + r.Next(16)) { p.Add(x); p.Add(h - 92 - (Foot - 92) * Math.Min(1, Math.Max(0, (x - 180) / 300)) + r.Next(-4, 5)); }
            p.Add(w); p.Add(h);
            dc.DrawGeometry(ink, null, Letters.Poly(p.ToArray()));
        }), 0, 0);
        // The bar.
        Put(front, new Drawn(dc => dc.DrawRectangle(Themes.Fill(Themes.Ink), null, new Rect(0, 0, w, 32))), 0, 0);
        bar.Width = w;
        bar.Height = 32;
        Put(front, bar, 0, 0);
        about = Put(front, new Drawn(dc => dc.DrawText(Words.Text("For " + (build == Build.Darner ? "Darner v2026.12.04.01" : Files.UseUniversal(s) ? "your own Vodka or larp (universal, VISE plugin)" : "Vodka v0.4.15 (and larp)")
            + ".  Offline, single player.", 11.5, Themes.Fill(Themes.Smoke)), new Point(30, 9))), 0, 0);
        for (int i = 0; i < 3; i++) Put(front, marks[i], w - 126 + i * 42, 0);
        var version = Words.Text("@kyoda   v" + Updater.Version + (Settings.Local ? " local" : ""), 11.5, Themes.Fill(Themes.Smoke));
        double vx = w - 126 - 16 - version.Width;
        Put(front, new Drawn(dc => dc.DrawText(version, new Point(vx, 9))), 0, 0);
        Put(front, options, vx - 22 - options.Width, 0);
        Put(front, uninstall, vx - 22 - options.Width - 6 - uninstall.Width, 0);

        logo = Put(front, new Drawn(dc =>
        {
            Letters.Logo(dc, 33, top + 17, 46, Themes.Fill(Themes.Ash), Themes.Fill(Themes.Ash), null);
            Letters.Logo(dc, 30, top + 14, 46, Themes.Fill(Themes.Paper), Themes.Fill(T.Accent), null);
        }), 0, 0);

        // The characters.
        double y = top + 100, low = h - 100;
        double pitch = Math.Min(56, (low - y) / Math.Max(1, shown.Count));
        Put(front, new Drawn(dc => dc.DrawGeometry(Themes.Fill(Themes.Smoke), null, Letters.Make("CHARACTER SELECT", 36, y - 21, 12))), 0, 0);
        for (int i = 0; i < shown.Count; i++)
        {
            int who = i;
            var row = new Row(shown[i], pitch) { Do = delegate { Pick(who); } };
            if (i == at) row.Set(Pressed.OnProperty, 1);
            rows.Add(row);
            Put(front, row, 0, y + i * pitch);
        }
        string hint = shown.Count == 0 ? "None installed." : s.WholeMenu
            ? "All of them at once: in the game, F4 (or L3 + R3), pick one and switch whenever you like. CUSTOM BATTLE lets you fight any of the others."
            : "You play the one picked here. In the game, CUSTOM BATTLE lets you fight any of the others.";
        Put(front, new Drawn(dc => dc.DrawText(Words.Text(hint, 11.5, Themes.Fill(Themes.Smoke), 272, false, 4), new Point(26, h - 80))), 0, 0);

        keys = Put(front, new Drawn(Keys_), 0, 0);
        Put(front, outfits, 0, 0);
        Put(front, big, w - big.Width - 18, h - big.Height - 14);
        big.Colour = T.Accent;
        said = Put(front, new Drawn(dc =>
        {
            var t = Words.Text(step, 12, Themes.Fill(stepColour), 306, false, 3);
            dc.DrawText(t, new Point(w - 322, h - big.Height - 18 - t.Height));
        }), 0, 0);
        Outfits(false);
        if (band != null) Put(front, band, 0, 32);
        Put(front, new Drawn(dc => dc.DrawRectangle(Art.Grain(), null, new Rect(0, 0, w, h))), 0, 0);
    }

    /// His keys, from his Info: each key on a cut of paper, what it does beside it.
    void Keys_(DrawingContext dc)
    {
        string info = Who != null ? Who.Info.Replace("{LEFT}", LeftOfX())
            : "The characters' files are not in this package.\r\nEach goes in characters\\<name>\\ beside vicesouls.exe (see README.txt). PLAY still opens the game with the menu (F4).";
        var lines = info.Split(new[] { "\r\n" }, StringSplitOptions.None);
        double right = w - 26, y = 58 + (band != null ? 50 : 0);
        Action<string, bool> note = (text, first) =>
        {
            var t = Words.Text(text, 11.5, Themes.Fill(Themes.Paper), 196);
            dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Letters.Poly(right - 212, y - 5, right + 26, y - 5, right + 26, y + t.Height + 6, right - 220, y + t.Height + 6));
            dc.DrawText(t, new Point(right - 204, y));
            y += t.Height + 17;
        };
        if (Who == null) { foreach (var l in lines) note(l, true); return; }
        foreach (var part in Regex.Split(lines.Length > 1 ? lines[1] : "", " {3,}").Where(p => p.Trim() != ""))
        {
            var m = Regex.Match(part.Trim(), @"^(\d to \d|\S+) (.+)$");
            if (!m.Success || part.StartsWith("(")) { note(part.Trim('(', ')'), false); continue; }
            string what = m.Groups[2].Value, more = null;
            var paren = Regex.Match(what, @"^(\S+) \((.+)\)$");
            if (paren.Success && what.StartsWith("Techniques")) { what = paren.Groups[1].Value; more = paren.Groups[2].Value; }
            string key = m.Groups[1].Value;
            double k = Letters.Width(key, 11) + 20;
            var named = Words.Text(what, 14, Themes.Fill(Themes.Paper), 0, true);
            var also = more != null ? Words.Text(more, 11, Themes.Fill(Themes.Smoke), 190) : null;
            double tall = 23 + (also != null ? also.Height + 3 : 0), wide = Math.Max(k + 14 + named.Width, also != null ? also.Width + 8 : 0) + 10;
            dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Letters.Poly(right - wide, y, right + 26, y, right + 26, y + tall, right - wide - 7, y + tall));
            double kx = right - (k + 14 + named.Width) - 10;
            dc.DrawGeometry(Themes.Fill(Themes.Paper), null, Letters.Poly(kx, y, kx + k, y, kx + k - 7, y + 23, kx - 7, y + 23));
            dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Letters.Make(key, kx + 6, y + 6, 11));
            dc.DrawText(named, new Point(kx + k + 7, y + 3));
            if (also != null) dc.DrawText(also, new Point(right - 3 - also.Width, y + 23));
            y += tall + 5;
        }
    }

    /// His outfits, under him.
    void Outfits(bool moves)
    {
        outfits.Children.Clear();
        panels.Clear();
        if (Who == null) return;
        var looks = LooksOf(Who);
        const double x = 362, tall = 88;
        double room = w - 340 - x - 24, wide = Math.Min(86, room / Math.Max(1, looks.Count) - 8);
        for (int i = 0; i < looks.Count; i++)
        {
            var l = looks[i];
            var p = new Panel_(Who, l[0], wide, tall) { Do = delegate { Wear(l); }, ToolTip = null };
            if (l[0] == lookShown) p.Set(Pressed.OnProperty, 1);
            p.MouseEnter += delegate { hovered = l[0]; Caption(); };
            p.MouseLeave += delegate { hovered = null; Caption(); };
            panels.Add(p);
            Put(outfits, p, x + i * (wide + 8), h - 18 - tall - 14);
            if (!moves || still) continue;
            // They are dealt, one after the other.
            var rise = new TranslateTransform(0, 44);
            p.RenderTransform = rise;
            p.Opacity = 0;
            var wait = TimeSpan.FromMilliseconds(70 + i * 18);
            var up = Poster.Ease(0, 170);
            up.BeginTime = wait;
            rise.BeginAnimation(TranslateTransform.YProperty, up);
            p.BeginAnimation(OpacityProperty, new DoubleAnimation(1, TimeSpan.FromMilliseconds(100)) { BeginTime = wait });
        }
        caption = new Drawn(dc =>
        {
            var l = looks.FirstOrDefault(q => q[0] == (hovered ?? lookShown));
            if (l == null) return;
            double wn = Letters.Width(l[1], 14);
            dc.DrawGeometry(Themes.Fill(Themes.Paper), null, Letters.Make(l[1], x + 14, h - 143, 14));
            dc.DrawText(Words.Text(Who.Folder == "gojo" && l[2] == null ? "LOOK in his menu picks it" : Who.Pick, 11.5, Themes.Fill(Themes.Smoke), Math.Max(60, room - wn - 26), false, 1), new Point(x + 14 + wn + 18, h - 143));
        });
        outfits.Children.Add(caption);
    }

    Drawn caption;
    void Caption() { if (caption != null) caption.InvalidateVisual(); }

    /// An outfit pressed: shown, and for GOJO kept as the one he starts with.
    void Wear(string[] l)
    {
        lookShown = l[0];
        if (l[2] != null) { s.Look = l[2]; s.Save(); }
        ShowLook();
    }

    void ShowLook()
    {
        foreach (var p in panels) p.Go(Pressed.OnProperty, p.Look == lookShown ? 1 : 0, 150);
        if (poster != null) poster.Look(lookShown, true);
        Caption();
    }

    /// A character picked: the one shown is the one played (alone) or presented, and remembered.
    public void Pick(int who)
    {
        if (busy || who == at || who < 0 || who >= shown.Count) return;
        Color was = T.Accent;
        Turn(rows[at], 0, 160);
        at = who;
        Turn(rows[at], 1, 180);
        hovered = null;
        lookShown = FirstLook();
        if (s.Character != Who.Folder) { s.Character = Who.Folder; s.Save(); }
        // The new poster comes over the old one, behind a leaning blade of his two colours.
        while (posters.Children.Count > 1) posters.Children.RemoveAt(0);
        sweep.Children.Clear();
        var old = poster;
        old.Clip = null;
        poster = new Poster(Who, lookShown, w, h, Foot, still);
        posters.Children.Add(poster);
        if (still) posters.Children.Remove(old);
        else
        {
            const int ms = 270;
            const double lean = 210;
            double from = 250 - lean, way = w + lean + 60 - from;
            var open = new StreamGeometry();
            using (var c = open.Open())
            {
                c.BeginFigure(new Point(-way - lean, 0), true, true);
                c.LineTo(new Point(lean, 0), false, false);
                c.LineTo(new Point(0, h), false, false);
                c.LineTo(new Point(-way - lean, h), false, false);
            }
            var go = new TranslateTransform(from, 0);
            open.Transform = go;
            poster.Clip = open;
            Theme now = T;
            var blade = new Drawn(dc =>
            {
                dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Letters.Poly(lean - 14, 0, lean + 96, 0, 62, h, -14, h));
                dc.DrawGeometry(Themes.Fill(now.Accent), null, Letters.Poly(lean + 8, 0, lean + 66, 0, 40, h, 4, h));
                dc.DrawGeometry(Themes.Fill(Themes.Paper), null, Letters.Poly(lean + 78, 0, lean + 86, 0, 54, h, 50, h));
            }) { RenderTransform = go };
            sweep.Children.Add(blade);
            var a = new DoubleAnimation(from + way, TimeSpan.FromMilliseconds(ms)) { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut } };
            var mine = poster;
            a.Completed += delegate
            {
                if (poster != mine) return;
                mine.Clip = null;
                posters.Children.Remove(old);
                sweep.Children.Remove(blade);
            };
            go.BeginAnimation(TranslateTransform.XProperty, a);
            poster.Enter();
        }
        if (still) big.Colour = T.Accent;
        else big.BeginAnimation(Big.ColourProperty, new ColorAnimation(was, T.Accent, TimeSpan.FromMilliseconds(240)));
        logo.InvalidateVisual();
        keys.InvalidateVisual();
        Outfits(true);
        Refresh_();
    }

    void Turn(Pressed what, double to, int ms) { if (still) what.Set(Pressed.OnProperty, to); else what.Go(Pressed.OnProperty, to, ms); }

    void Keyed(object o, KeyEventArgs e)
    {
        if (busy) return;
        e.Handled = OnKey(e.Key, e.IsRepeat);
    }

    bool OnKey(Key k, bool again = false)
    {
        if (k == Key.Down && shown.Count > 0) Pick((at + 1) % shown.Count);
        else if (k == Key.Up && shown.Count > 0) Pick((at + shown.Count - 1) % shown.Count);
        else if ((k == Key.Left || k == Key.Right) && panels.Count > 0)
        {
            var l = LooksOf(Who);
            int i = l.FindIndex(x => x[0] == lookShown);
            Wear(l[(i + (k == Key.Right ? 1 : l.Count - 1)) % l.Count]);
        }
        else if (k == Key.Enter) { if (!again) Press(); }
        else return false;
        return true;
    }

    void Press() { if (!busy) { if (Launch.Installed(s)) Play(); else Install(); } }

    /// The bar of a newer release under the top one: its version, UPDATE (installs it here and restarts), and the
    /// release's page on the text.
    public void ShowUpdate(Updater.Release r)
    {
        if (newer != null) return;
        newer = r;
        bandText = "You have v" + Updater.Version + ". One click installs it here; your settings are kept. (Click here for what is new.)";
        var c = new Canvas { Width = 4000, Height = 50, Background = Themes.Fill(Themes.Paper), Cursor = Cursors.Hand };
        var line = new Drawn(dc =>
        {
            dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Letters.Make("NEW: VICESOULS " + r.Tag, 30, 9, 15));
            dc.DrawText(Words.Text(bandText, 12, Themes.Fill(Themes.Ash)), new Point(30, 29));
        });
        c.Children.Add(line);
        c.MouseLeftButtonUp += delegate { if (r.Page != "") try { Process.Start(r.Page); } catch { } };
        var go = new Link("UPDATE", 15, true);
        Canvas.SetTop(go, 7);
        c.Children.Add(go);
        c.LayoutUpdated += delegate { Canvas.SetLeft(go, w - go.Width - 24); };
        go.Do = delegate
        {
            if (busy) return;
            if (!Ask.Yes(this, "UPDATE", "Download vicesouls " + r.Tag + (r.Size > 0 ? " (" + r.Size / 1048576 + " MB)" : "") + " from GitHub and install it in\r\n" + Settings.Here
                + "?\r\nYour settings are kept; your emulator, game and saves are not touched.", "UPDATE", "NOT NOW")) return;
            busy = true;
            go.IsEnabled = false;
            new Thread(() =>
            {
                string error = Updater.Apply(r, (k, text) => { try { Dispatcher.BeginInvoke((Action)(() => { bandText = text; line.InvalidateVisual(); })); } catch { } });
                Dispatcher.BeginInvoke((Action)(() =>
                {
                    busy = false;
                    if (error != null)
                    {
                        go.IsEnabled = true;
                        bandText = "Update failed.";
                        line.InvalidateVisual();
                        Ask.Tell(this, "UPDATE FAILED", error + "\r\n\r\nYou can download it from " + r.Page);
                        return;
                    }
                    Ask.Tell(this, "UPDATED", "vicesouls " + r.Tag + " is installed. It starts again now (PLAY copies the new plugin).");
                    try { Process.Start(System.Windows.Forms.Application.ExecutablePath); } catch { }
                    Close();
                }));
            }) { IsBackground = true }.Start();
        };
        band = c;
        if (all.ActualWidth > 0) Pose(all.ActualWidth, all.ActualHeight);
    }

    void Refresh_()
    {
        bool installed = Launch.Installed(s);
        // Every one of them in the game's menu at once (1.8.0): the list shows them, their looks and keys; it picks no one.
        var who = s.WholeMenu ? null : Characters.Chosen(s);
        big.Say(!installed ? "INSTALL" : "PLAY", installed && who != null ? "AS " + who.Name : null);
        if (!busy)
        {
            if (!Files.HasBuild(build)) Said("This package has no vicesouls build (" + Files.OurExeName(build) + "): extract the whole zip.", Themes.Wrong);
            else if (installed) Said("Ready.  " + (build == Build.Darner ? "Darner" : "Vodka") + (Files.UseUniversal(s) ? " (universal, your own)" : "") + ":\r\n" + Short(s.EmulatorDir), Themes.Smoke);
            else Said("INSTALL finds " + (build == Build.Darner ? "Darner" : "Vodka") + ", the game, your saves and your shaders by itself.", Themes.Smoke);
        }
        uninstall.Visibility = installed ? Visibility.Visible : Visibility.Hidden;
    }

    /// A long path, its middle left out.
    static string Short(string path) { return path == null || path.Length <= 50 ? path : path.Substring(0, 16) + "..." + path.Substring(path.Length - 31); }

    void Said(string text, Color c)
    {
        step = text;
        stepColour = c;
        if (said != null) said.InvalidateVisual();
    }

    void Busy(bool on)
    {
        busy = on;
        big.IsEnabled = options.IsEnabled = uninstall.IsEnabled = !on;
        big.Working = on;
        if (on) big.BeginAnimation(Big.FullProperty, null);
        Cursor = on ? Cursors.AppStarting : Cursors.Arrow;
    }

    void Say(int percent, string text, Color? color = null)
    {
        double to = Math.Max(0, Math.Min(100, percent)) / 100.0;
        if (still) { big.BeginAnimation(Big.FullProperty, null); big.SetValue(Big.FullProperty, to); }
        else big.BeginAnimation(Big.FullProperty, Poster.Ease(to, 220));
        if (busy) big.Say(percent + "%", null);
        Said(text, color ?? Themes.Paper);
    }

    /// For the pictures: the button as it is at that much of an installation, or under the mouse.
    public void Pretend(int percent, bool hover)
    {
        if (percent >= 0) { Busy(true); Say(percent, "Looking for the shader cache..."); }
        else { Busy(false); Refresh_(); }
        big.Set(Pressed.HoverProperty, hover ? 1 : 0);
        if (rows.Count > 2) rows[(at + 1) % rows.Count].Set(Pressed.HoverProperty, hover ? 1 : 0);
    }

    /// For the pictures: his outfit number `i`; false when he has no such one.
    public bool Outfit(int i)
    {
        if (i >= panels.Count) return false;
        lookShown = panels[i].Look;
        foreach (var p in panels) p.Set(Pressed.OnProperty, p.Look == lookShown ? 1 : 0);
        poster.Look(lookShown, false);
        Caption();
        return true;
    }

    static void Wait(int ms)
    {
        var f = new DispatcherFrame();
        var t = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(ms) };
        t.Tick += delegate { t.Stop(); f.Continue = false; };
        t.Start();
        Dispatcher.PushFrame(f);
    }

    void Frame(string file)
    {
        var b = new RenderTargetBitmap((int)all.ActualWidth, (int)all.ActualHeight, 96, 96, PixelFormats.Pbgra32);
        b.Render(all);
        var png = new PngBitmapEncoder();
        png.Frames.Add(BitmapFrame.Create(b));
        using (var f = File.Create(file)) png.Save(f);
    }

    /// --try: the real window, out of the screen and never the active one, gone through as a player would; what passes
    /// between two characters and two outfits as pictures, how long each took, whether every choice held, into try.txt.
    public string Try(string dir)
    {
        var said = new StringBuilder();
        ShowActivated = false;
        ShowInTaskbar = false;
        WindowStartupLocation = WindowStartupLocation.Manual;
        Left = -4000;
        Top = -4000;
        var clock = Stopwatch.StartNew();
        Show();
        Wait(1);
        said.AppendLine("shown in " + clock.ElapsedMilliseconds + " ms");
        Wait(1500);
        Action<Key> press = k => OnKey(k);
        for (int i = 0; i < shown.Count; i++)
        {
            clock.Restart();
            press(Key.Down);
            long picked = clock.ElapsedMilliseconds;
            if (i < 3)
                for (int f = 0; f < 5; f++) { Frame(Path.Combine(dir, "passage-" + i + "-" + f + ".png")); Wait(20); }
            else Wait(400);
            string who = Who.Folder, first = lookShown;
            int looks = LooksOf(Who).Count;
            for (int l = 0; l < looks; l++) { press(Key.Right); if (l == 0 && i < 3) { Wait(40); Frame(Path.Combine(dir, "tenue-" + i + ".png")); } Wait(30); }
            said.AppendLine(who + ": picked in " + picked + " ms, " + looks + " outfits, back to the first: " + (lookShown == first) + ", kept: " + (Settings.Load().Character == who) + ", posters left: " + posters.Children.Count);
        }
        // As fast as a held key: nothing piles up.
        for (int i = 0; i < 60; i++) { press(Key.Down); Wait(15); }
        Wait(600);
        said.AppendLine("60 picks in a row: posters " + posters.Children.Count + ", blades " + sweep.Children.Count + ", clip " + (poster.Clip == null ? "none" : "LEFT") + ", memory " + Process.GetCurrentProcess().PrivateMemorySize64 / 1048576 + " MB");
        // Every option changed, saved, read again, then put back.
        string ini = Path.Combine(Settings.Here, "vicesouls.ini"), kept = File.ReadAllText(ini);
        var o = new OptionsDialog(Settings.Load());
        said.AppendLine("options: " + o.Try());
        File.WriteAllText(ini, kept, new UTF8Encoding(false));
        foreach (var size in new[] { new[] { 860, 560 }, new[] { 1600, 900 }, new[] { 1200, 750 } }) { Width = size[0]; Height = size[1]; Wait(120); said.AppendLine("sized " + size[0] + "x" + size[1] + ": laid out " + (int)w + "x" + (int)h); }
        // (Only beside a false emulator, made for it: the search goes over the whole disk and could install beside a real one.)
        if (Environment.GetEnvironmentVariable("VICESOULS_TRY_INSTALL") == "1" && !Launch.Installed(s))
        {
            clock.Restart();
            Dispatcher.Invoke(big.Do);
            int n = 0;
            while (busy && clock.ElapsedMilliseconds < 300000) { if (n++ % 10 == 0) said.AppendLine("  " + big.Text + "  " + step); Wait(100); }
        }
        said.AppendLine("then: " + big.Text + " / " + step.Replace("\r\n", " ") + " / uninstall " + uninstall.Visibility);
        Frame(Path.Combine(dir, "fin.png"));
        Close();
        return said.ToString();
    }

    void Install()
    {
        if (!Files.HasBuild(build)) { Refresh_(); return; }
        Busy(true);
        Say(0, "Looking for " + (build == Build.Darner ? "Darner" : "Vodka") + "...");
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
            Say(96, "Could not find " + emuName + " by myself: please show me its exe.", Themes.Wrong);
            f.EmulatorDir = Picker.Emulator(this, build, null);
            if (f.EmulatorDir == null) { Stop("Install stopped: " + emuName + " was not found."); return; }
        }
        if (f.GameExe == null)
        {
            Say(97, "Could not find the game by myself: please show me game_scarlett_master.exe.", Themes.Wrong);
            using (var d = new System.Windows.Forms.OpenFileDialog { Filter = "The game|game_scarlett_master.exe", Title = "Find game_scarlett_master.exe" })
                if (d.ShowDialog(this) == System.Windows.Forms.DialogResult.OK) f.GameExe = d.FileName;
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
        // What was just said is drawn before the copy holds the window.
        Dispatcher.Invoke((Action)(() => { }), DispatcherPriority.ContextIdle);
        string error = Launch.Install(s);
        if (error != null) { Stop(error); return; }
        if (build == Build.Vodka) NvProfile();
        s.Installed = 2;
        s.Save();
        Busy(false);
        Refresh_();
        var sb = new StringBuilder("Installed.  ");
        if (build == Build.Vodka)
        {
            sb.Append(f.DataDir != null ? "Saves found.  " : "No saves found: a new game.  ");
            sb.Append(f.CacheDir != null ? "Shader cache found (" + f.CachedPipelines.ToString("N0") + "): no long compile." : "No shader cache yet: the first start compiles shaders once.");
        }
        Say(100, sb.ToString());
        if (missing.Count > 0) Ask.Tell(this, "STILL NEEDED", "Before playing:\r\n\r\n- " + string.Join("\r\n- ", missing));
    }

    void Stop(string why)
    {
        Busy(false);
        Refresh_();
        Say(0, why, Themes.Wrong);
    }

    void NvProfile()
    {
        string exe = Files.PlayedExe(s);
        if (Launch.NvProfile(exe, false) != 2) return;
        if (Ask.Yes(this, "NVIDIA", "Vodka sets NVIDIA's shader heap setting for each program name, once, which needs administrator rights " +
            "(Windows will ask). Without it the game may crash on NVIDIA cards.\r\n\r\nSet it now for " + Path.GetFileName(exe) + "?", "SET IT", "NOT NOW")) Launch.NvProfile(exe, true);
    }

    void Play()
    {
        string error;
        var plan = Launch.MakePlan(s, out error);
        if (plan == null) { Say(0, error + "  Press INSTALL again.", Themes.Wrong); big.Say("INSTALL", null); return; }
        error = Launch.Install(s) ?? Launch.Start(plan);
        if (error != null) { Say(0, error, Themes.Wrong); return; }
        if (s.CloseAfterStart) Close();
        else Say(100, "The game is starting. Have fun!");
    }
}

/// What both small windows share: a title in the launcher's letters, the ink, the buttons at the bottom right.
class Small : Sheet
{
    protected readonly double wide;
    protected Small(string title, double wide, double tall) : base(false)
    {
        this.wide = wide;
        Title = "vicesouls: " + title;
        Width = wide;
        Height = tall;
        ShowInTaskbar = false;
        WindowStartupLocation = WindowStartupLocation.CenterOwner;
        var move = new Border { Width = wide, Height = 62, Background = Brushes.Transparent };
        Put(all, new Drawn(dc =>
        {
            dc.DrawRectangle(Themes.Fill(Themes.Ink), new Pen(Themes.Fill(Themes.Ash), 2), new Rect(1, 1, wide - 2, tall - 2));
            dc.DrawGeometry(Themes.Fill(Themes.Paper), null, Letters.Poly(0, 0, 58 + Letters.Width(title, 22) + 28, 0, 58 + Letters.Width(title, 22) + 8, 46, 0, 52));
            dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Letters.Make(title.ToUpperInvariant(), 26, 13, 22));
        }), 0, 0);
        Handle_(move);
        Put(all, move, 0, 0);
        PreviewKeyDown += (o, e) => { if (e.Key == Key.Escape) { DialogResult = false; e.Handled = true; } };
    }

    protected void Buttons(double tall, string yes, string no, Action onYes)
    {
        double x = wide - 24;
        foreach (var b in new[] { no, yes })
        {
            if (b == null) continue;
            bool ok = b == yes;
            var l = new Link(b, 15, true) { Do = delegate { if (ok && onYes != null) onYes(); DialogResult = ok; } };
            l.Set(Pressed.OnProperty, ok ? 1 : 0);
            x -= l.Width;
            Put(all, l, x, tall - l.Height - 20);
            x -= 8;
        }
    }
}

/// A question, or something told, in the launcher's own window.
class Ask : Small
{
    static double Tall(string text) { return Math.Max(170, Words.Text(text, 14, Brushes.White, 472).Height + 146); }

    Ask(string title, string text, string yes, string no) : base(title, 520, Tall(text))
    {
        Put(all, new Drawn(dc => dc.DrawText(Words.Text(text, 14, Themes.Fill(Themes.Paper), 472), new Point(26, 74))), 0, 0);
        Buttons(Tall(text), yes, no, null);
        PreviewKeyDown += (o, e) => { if (e.Key == Key.Enter) { DialogResult = true; e.Handled = true; } };
    }

    /// For --shot.
    public static void Picture(double scale, string file)
    {
        const string text = "Remove vodka-vicesouls.exe from D:\\Games\\Vodka?\r\nYour emulator, game and saves are not touched.";
        new Ask("UNINSTALL", text, "REMOVE", "KEEP").Picture(520, Tall(text), scale, file);
    }

    public static bool Yes(Window owner, string title, string text, string yes, string no) { return new Ask(title, text, yes, no) { Owner = owner }.ShowDialog() == true; }
    public static void Tell(Window owner, string title, string text) { new Ask(title, text, "OK", null) { Owner = owner }.ShowDialog(); }
}

/// One choice among a few: the one before, the one shown, the next.
class Steps : Pressed
{
    readonly List<string> names;
    int i;
    public int Index { get { return i; } }
    public string Chosen { get { return names[i]; } }

    public Steps(IEnumerable<string> names, int at)
    {
        this.names = names.ToList();
        i = Math.Max(0, Math.Min(this.names.Count - 1, at));
        Width = 268;
        Height = 30;
        Focusable = true;
        FocusVisualStyle = null;
    }

    public void Next() { i = (i + 1) % names.Count; InvalidateVisual(); }

    protected override void OnMouseLeftButtonUp(MouseButtonEventArgs e)
    {
        i = (i + (e.GetPosition(this).X < 40 ? names.Count - 1 : 1)) % names.Count;
        InvalidateVisual();
        e.Handled = true;
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        if (e.Key != Key.Left && e.Key != Key.Right) return;
        i = (i + (e.Key == Key.Left ? names.Count - 1 : 1)) % names.Count;
        InvalidateVisual();
        e.Handled = true;
    }
    protected override void OnGotFocus(RoutedEventArgs e) { Go(HoverProperty, 1, 100); }
    protected override void OnLostFocus(RoutedEventArgs e) { Go(HoverProperty, 0, 100); }

    protected override void OnRender(DrawingContext dc)
    {
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, Width, Height));
        dc.DrawGeometry(Themes.Fill(Mix(Themes.Coal, Themes.Ash, Hover)), null, Letters.Poly(8, 0, Width, 0, Width - 8, Height, 0, Height));
        var b = Themes.Fill(names.Count > 1 ? Mix(Themes.Smoke, Themes.Paper, Hover) : Themes.Ash);
        dc.DrawGeometry(b, null, Letters.Poly(26, 9, 26, 21, 17, 15));
        dc.DrawGeometry(b, null, Letters.Poly(Width - 26, 9, Width - 26, 21, Width - 17, 15));
        var t = Words.Text(names[i], 13.5, Themes.Fill(Themes.Paper), 200, true, 1);
        dc.DrawText(t, new Point((Width - t.Width) / 2, 7));
    }
}

/// Yes or no: a box cut like the rest.
class Tick : Pressed
{
    readonly string text;
    public bool Checked;
    public Tick(string text, bool on)
    {
        this.text = text;
        Checked = on;
        Set(OnProperty, on ? 1 : 0);
        Width = 600;
        Height = 26;
        Focusable = true;
        FocusVisualStyle = null;
        Do = Turn;
    }
    void Turn() { Checked = !Checked; Go(OnProperty, Checked ? 1 : 0, 130); }
    protected override void OnKeyDown(KeyEventArgs e) { if (e.Key == Key.Space) { Turn(); e.Handled = true; } }
    protected override void OnGotFocus(RoutedEventArgs e) { Go(HoverProperty, 1, 100); }
    protected override void OnLostFocus(RoutedEventArgs e) { Go(HoverProperty, 0, 100); }

    protected override void OnRender(DrawingContext dc)
    {
        dc.DrawRectangle(Brushes.Transparent, null, new Rect(0, 0, Width, Height));
        dc.DrawGeometry(Themes.Fill(Themes.Coal), new Pen(Themes.Fill(Mix(Themes.Smoke, Themes.Paper, Hover)), 1.5), Letters.Poly(6, 4, 24, 4, 20, 21, 2, 21));
        if (On > 0.01)
        {
            dc.PushOpacity(On);
            dc.DrawGeometry(Themes.Fill(Themes.Paper), null, Letters.Poly(8, 11, 13, 14, 25, 0, 28, 3, 13, 21, 6, 15));
            dc.Pop();
        }
        dc.DrawText(Words.Text(text, 13.5, Themes.Fill(Mix(Themes.Smoke, Themes.Paper, Math.Max(On, Hover)))), new Point(36, 4));
    }
}

/// Options: GOJO's look, the console, and what INSTALL found (changeable).
class OptionsDialog : Small
{
    readonly Settings s;
    readonly Steps look, console, resolution;
    readonly Tick skip, close, whole, universal;
    readonly TextBox emu, game, data, cache;

    public OptionsDialog(Settings settings) : base("OPTIONS", 660, Tall)
    {
        s = settings;
        bool vodka = s.Build == Build.Vodka;
        double y = 78;
        var looks = Enumerable.Range(0, Files.Looks.GetLength(0)).Where(i => File.Exists(Path.Combine(Files.ModDir, "models", Files.Looks[i, 1]))).ToList();
        look = Row_("GOJO's look at the start", looks.Count == 0 ? new[] { "Blindfold" } : looks.Select(i => Files.Looks[i, 2]), looks.FindIndex(i => Files.Looks[i, 0] == s.Look), ref y);
        if (vodka)
        {
            console = Row_("Console profile", new[] { "Series X (sharper)", "Series S (lighter)" }, s.Console == "series-s" ? 1 : 0, ref y);
            int ri = s.Resolution == "" ? 0 : s.Resolution == "screen" ? 1 : Array.IndexOf(new[] { "", "", "1920x1080", "2560x1440", "3840x2160" }, s.Resolution);
            resolution = Row_("Resolution (Series X)", new[] { "Automatic", "Screen (" + (Launch.ScreenSize() ?? "?") + ")", "1920x1080", "2560x1440", "3840x2160" }, ri, ref y);
        }
        y += 8;
        emu = Path_("Emulator folder", s.EmulatorDir, true, ref y);
        game = Path_("The game (game_scarlett_master.exe)", s.GameExe, false, ref y);
        if (vodka)
        {
            data = Path_("Saves folder (holds 7952987A)", s.DataDir, true, ref y);
            cache = Path_("Shader cache folder", s.CacheDir, true, ref y);
            skip = Tick_("Skip the intro videos", s.SkipIntro, ref y);
        }
        close = Tick_("Close the launcher once the game starts", s.CloseAfterStart, ref y);
        whole = Tick_("Every character in the game's menu (unchecked: the one picked here alone)", s.WholeMenu, ref y);
        // Both ways in the package: the universal one (VISE plugin, the player's own Vodka) can be chosen.
        if (vodka && Files.HasUniversal() && File.Exists(Files.Source(Build.Vodka)))
            universal = Tick_("Universal mode: your own Vodka with the vicesouls plugin (VISE)", s.Universal, ref y);
        Buttons(Tall, "SAVE", "CANCEL", Save_);
    }

    public const double Tall = 610;

    void Label_(string text, double x, double y, double size, Color c) { Put(all, new Drawn(dc => dc.DrawText(Words.Text(text, size, Themes.Fill(c)), new Point(x, y))), 0, 0); }

    Steps Row_(string label, IEnumerable<string> names, int at, ref double y)
    {
        Label_(label, 26, y + 7, 13.5, Themes.Paper);
        var b = Put(all, new Steps(names, at), wide - 26 - 268, y);
        y += 37;
        return b;
    }

    Tick Tick_(string text, bool on, ref double y)
    {
        var t = Put(all, new Tick(text, on), 24, y);
        y += 29;
        return t;
    }

    TextBox Path_(string label, string value, bool folder, ref double y)
    {
        Label_(label, 26, y, 12, Themes.Smoke);
        var box = new TextBox
        {
            Text = value ?? "", Width = 480, Height = 28, FontFamily = Words.Face, FontSize = 13, Padding = new Thickness(6, 4, 6, 2), Background = Themes.Fill(Themes.Coal), Foreground = Themes.Fill(Themes.Paper),
            CaretBrush = Themes.Fill(Themes.Paper), SelectionBrush = Themes.Fill(Themes.Smoke), BorderBrush = Themes.Fill(Themes.Ash), BorderThickness = new Thickness(0, 0, 0, 2),
        };
        Put(all, box, 26, y + 17);
        var b = new Link("CHANGE", 12, true) { Do = delegate
        {
            if (folder)
            {
                string at = box.Text.Trim().Trim('"');
                string to = box == emu ? Picker.Emulator(this, s.Build, at) : Picker.Folder(this, label, at);
                if (to != null) box.Text = to;
            }
            else
                using (var d = new System.Windows.Forms.OpenFileDialog { Filter = "The game|game_scarlett_master.exe" }) { if (d.ShowDialog(this) == System.Windows.Forms.DialogResult.OK) box.Text = d.FileName; }
        } };
        Put(all, b, wide - 26 - b.Width, y + 15);
        y += 55;
        return box;
    }

    /// For --try: every choice moved by one, saved and read again; what did not hold.
    public string Try()
    {
        look.Next(); skip.Checked ^= true; close.Checked ^= true; whole.Checked ^= true; console.Next(); resolution.Next(); data.Text += "2";
        Save_();
        s.Save();
        var r = Settings.Load();
        var bad = new List<string>();
        if (r.Look != s.Look || look.Chosen != Files.Looks[Enumerable.Range(0, Files.Looks.GetLength(0)).First(i => Files.Looks[i, 0] == r.Look), 2]) bad.Add("look");
        if (r.SkipIntro != skip.Checked) bad.Add("skip");
        if (r.CloseAfterStart != close.Checked) bad.Add("close");
        if (r.WholeMenu != whole.Checked) bad.Add("whole");
        if (r.Console != (console.Index == 1 ? "series-s" : "series-x")) bad.Add("console");
        if (r.Resolution != s.Resolution || r.Resolution == "") bad.Add("resolution");
        if (r.DataDir != data.Text) bad.Add("data");
        return bad.Count == 0 ? "all hold" : "LOST: " + string.Join(", ", bad);
    }

    void Save_()
    {
        for (int i = 0; i < Files.Looks.GetLength(0); i++) if (Files.Looks[i, 2] == look.Chosen) s.Look = Files.Looks[i, 0];
        if (s.Build == Build.Vodka)
        {
            s.Console = console.Index == 1 ? "series-s" : "series-x";
            s.Resolution = new[] { "", "screen", "1920x1080", "2560x1440", "3840x2160" }[resolution.Index];
            s.DataDir = data.Text.Trim().Trim('"');
            s.CacheDir = cache.Text.Trim().Trim('"');
            s.SkipIntro = skip.Checked;
        }
        s.EmulatorDir = emu.Text.Trim().Trim('"');
        s.GameExe = game.Text.Trim().Trim('"');
        s.CloseAfterStart = close.Checked;
        s.WholeMenu = whole.Checked;
        if (universal != null) s.Universal = universal.Checked;
    }
}
