// What the launcher's screen is drawn with: paper, halftone, brush strokes, each character's motif, and his poster. All of
// it is made of shapes here; the characters alone are pictures (characters\<name>\portraits).
//
// License: GPL-3.0-or-later (part of vicesouls).

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;

/// An element that is one drawing.
class Drawn : FrameworkElement
{
    readonly Action<DrawingContext> how;
    public Drawn(Action<DrawingContext> how) { this.how = how; IsHitTestVisible = false; }
    protected override void OnRender(DrawingContext dc) { how(dc); }
}

/// The characters' pictures, cut out: `portraits\<look>.png` (he, tall), `<look>-bust.png` (for his outfits), `face.png` (for the
/// list). Read into memory: no file is kept open, an update can write over them.
static class Pictures
{
    static readonly List<KeyValuePair<string, BitmapSource>> Kept = new List<KeyValuePair<string, BitmapSource>>();

    public static BitmapSource Tall(Character c, string look) { return Read(Path.Combine(c.Dir, "portraits", look + ".png")); }
    public static BitmapSource Bust(Character c, string look) { return Read(Path.Combine(c.Dir, "portraits", look + "-bust.png")); }
    public static BitmapSource Face(Character c) { return Read(Path.Combine(c.Dir, "portraits", "face.png")); }

    /// The picture of before 1.9 (not cut out), for a package without portraits.
    public static BitmapSource Old(Character c, string look)
    {
        return Read(Path.Combine(c.Dir, "previews", look + ".png")) ?? Read(Path.Combine(c.Dir, "models", look + ".png"));
    }

    public static bool Has(Character c, string look)
    {
        return new[] { Path.Combine(c.Dir, "portraits", look + ".png"), Path.Combine(c.Dir, "previews", look + ".png"), Path.Combine(c.Dir, "models", look + ".png") }.Any(File.Exists);
    }

    public static BitmapSource Read(string file)
    {
        lock (Kept)
        {
            int i = Kept.FindIndex(k => k.Key == file);
            if (i >= 0)
            {
                var k = Kept[i];
                Kept.RemoveAt(i);
                Kept.Add(k);
                return k.Value;
            }
        }
        if (!File.Exists(file)) return null;
        BitmapSource got;
        try
        {
            var b = new BitmapImage();
            using (var ms = new MemoryStream(File.ReadAllBytes(file)))
            {
                b.BeginInit();
                b.CacheOption = BitmapCacheOption.OnLoad;
                b.StreamSource = ms;
                b.EndInit();
            }
            // As the drawing wants it: nothing left to convert while it moves.
            var p = new FormatConvertedBitmap(b, PixelFormats.Pbgra32, null, 0);
            var ready = new CachedBitmap(p, BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
            ready.Freeze();
            got = ready;
        }
        catch { return null; }
        lock (Kept)
        {
            Kept.Add(new KeyValuePair<string, BitmapSource>(file, got));
            // The large ones: a dozen at once, no more.
            while (Kept.Count(k => k.Value.PixelHeight > 600) > 12) Kept.RemoveAt(Kept.FindIndex(k => k.Value.PixelHeight > 600));
        }
        return got;
    }
}

static class Art
{
    static ImageBrush grain;

    /// The paper's grain, over everything: light and dark fibres, a tile of 256.
    public static Brush Grain()
    {
        if (grain != null) return grain;
        const int n = 256;
        var r = new Random(7);
        var px = new byte[n * n * 4];
        for (int i = 0; i < n * n; i++)
        {
            int v = r.Next(100);
            byte a = (byte)(v < 50 ? r.Next(9) : 0);
            byte c = (byte)(r.Next(2) == 0 ? 0 : a);
            px[i * 4] = px[i * 4 + 1] = px[i * 4 + 2] = c;
            px[i * 4 + 3] = a;
        }
        // Fibres.
        for (int f = 0; f < 34; f++)
        {
            double x = r.Next(n), y = r.Next(n), d = r.NextDouble() * 6.28;
            byte a = (byte)r.Next(5, 11);
            byte c = (byte)(r.Next(3) == 0 ? 0 : a);
            for (int k = r.Next(8, 30); k > 0; k--)
            {
                int o = ((((int)y % n + n) % n) * n + ((int)x % n + n) % n) * 4;
                px[o] = px[o + 1] = px[o + 2] = c;
                px[o + 3] = a;
                d += (r.NextDouble() - 0.5) * 0.5;
                x += Math.Cos(d);
                y += Math.Sin(d);
            }
        }
        var b = BitmapSource.Create(n, n, 96, 96, PixelFormats.Pbgra32, null, px, n * 4);
        b.Freeze();
        grain = new ImageBrush(b) { TileMode = TileMode.Tile, Viewport = new Rect(0, 0, n, n), ViewportUnits = BrushMappingMode.Absolute };
        grain.Freeze();
        return grain;
    }

    /// Screentone: dots on a leaning grid, each as large as `size` says at its place (0 to 1; 1: they touch).
    public static Geometry Dots(Rect r, double step, Func<double, double, double> size)
    {
        var g = new StreamGeometry { FillRule = FillRule.Nonzero };
        using (var c = g.Open())
        {
            int row = 0;
            for (double y = r.Top; y < r.Bottom; y += step * 0.5, row++)
                for (double x = r.Left + (row % 2) * step * 0.5; x < r.Right; x += step)
                {
                    double k = Math.Min(1.15, size(x, y)) * step * 0.5;
                    if (k < 0.45) continue;
                    c.BeginFigure(new Point(x - k, y), true, true);
                    c.ArcTo(new Point(x + k, y), new Size(k, k), 0, false, SweepDirection.Clockwise, true, false);
                    c.ArcTo(new Point(x - k, y), new Size(k, k), 0, false, SweepDirection.Clockwise, true, false);
                }
        }
        g.Freeze();
        return g;
    }

    /// A dry brush's stroke from one point to the other: its hairs side by side, each of its own length, some lifted.
    public static Geometry Stroke(double x0, double y0, double x1, double y1, double thick, int seed)
    {
        var r = new Random(seed);
        double dx = x1 - x0, dy = y1 - y0, len = Math.Sqrt(dx * dx + dy * dy), ux = dx / len, uy = dy / len, px = -uy, py = ux;
        int hairs = Math.Max(8, (int)(thick / 2.6));
        var g = new StreamGeometry { FillRule = FillRule.Nonzero };
        using (var c = g.Open())
            for (int i = 0; i < hairs; i++)
            {
                double k = (i + 0.5) / hairs - 0.5, edge = Math.Abs(k) * 2, w = thick / hairs * (1.25 + r.NextDouble() * 0.5) / 2;
                double a = len * (0.05 * edge * edge + r.NextDouble() * 0.035), b = len * (1 - 0.10 * edge - r.NextDouble() * (0.05 + 0.17 * edge));
                // One hair in six leaves the paper for a while.
                double gap = r.Next(6) == 0 ? a + (b - a) * (0.45 + r.NextDouble() * 0.35) : -1;
                for (int part = 0; part < (gap > 0 ? 2 : 1); part++)
                {
                    double from = part == 0 ? a : gap + len * (0.02 + 0.05 * r.NextDouble()), to = part == 0 && gap > 0 ? gap : b;
                    if (to <= from) continue;
                    Func<double, double, Point> at = (s, side) => { double bow = Math.Sin(s / len * Math.PI) * thick * 0.10; return new Point(x0 + ux * s + px * (k * thick + side + bow), y0 + uy * s + py * (k * thick + side + bow)); };
                    c.BeginFigure(at(from, 0), true, true);
                    for (int s = 1; s <= 6; s++) c.LineTo(at(from + (to - from) * s / 7, -w * (0.8 + r.NextDouble() * 0.3)), true, false);
                    c.LineTo(at(to, 0), true, false);
                    for (int s = 6; s >= 1; s--) c.LineTo(at(from + (to - from) * s / 7, w * (0.8 + r.NextDouble() * 0.3)), true, false);
                }
            }
        g.Freeze();
        return g;
    }

    /// A cut that begins at nothing, is widest a third of the way and ends at nothing.
    static void Slash(StreamGeometryContext c, double x0, double y0, double x1, double y1, double wide, double bend = 0)
    {
        double dx = x1 - x0, dy = y1 - y0, len = Math.Sqrt(dx * dx + dy * dy), px = -dy / len, py = dx / len;
        Func<double, double, Point> at = (t, side) => new Point(x0 + dx * t + px * (side + bend * Math.Sin(t * Math.PI)), y0 + dy * t + py * (side + bend * Math.Sin(t * Math.PI)));
        c.BeginFigure(at(0, 0), true, true);
        c.LineTo(at(0.18, -wide * 0.34), true, false);
        c.LineTo(at(0.4, -wide * 0.5), true, false);
        c.LineTo(at(0.75, -wide * 0.24), true, false);
        c.LineTo(at(1, 0), true, false);
        c.LineTo(at(0.7, wide * 0.27), true, false);
        c.LineTo(at(0.35, wide * 0.5), true, false);
    }

    static Geometry Shape(Action<StreamGeometryContext> how)
    {
        var g = new StreamGeometry { FillRule = FillRule.Nonzero };
        using (var c = g.Open()) how(c);
        g.Freeze();
        return g;
    }

    static Pen Line(Color c, double wide, double opacity = 1)
    {
        var p = new Pen(Themes.Fill(c, opacity), wide) { StartLineCap = PenLineCap.Flat, EndLineCap = PenLineCap.Flat, LineJoin = PenLineJoin.Miter };
        p.Freeze();
        return p;
    }

    /// A character's own motif about (x, y), behind him; `w` and `h`: the poster's size.
    public static void Pattern(DrawingContext dc, Theme t, double x, double y, double w, double h)
    {
        var deep = Themes.Fill(t.Deep);
        var light = Themes.Fill(t.Light);
        var ink = Themes.Fill(Themes.Ink);
        var r = new Random(t.Folder.Length * 31 + 5);
        switch (t.Motif)
        {
            case Motif.Infinity:
                // The same eight, again and again and further away: space folded toward him.
                for (int i = 9; i >= 0; i--)
                {
                    double size = 90 + i * i * 9.5 + i * 24;
                    var g = Shape(c =>
                    {
                        for (int k = 0; k <= 120; k++)
                        {
                            double a = k / 120.0 * Math.PI * 2, d = 1 + Math.Sin(a) * Math.Sin(a);
                            double px = size * 1.35 * Math.Cos(a) / d, py = size * 1.25 * Math.Sin(a) * Math.Cos(a) / d;
                            var p = new Point(x + px - py * 0.32, y - 60 + py + px * 0.16);
                            if (k == 0) c.BeginFigure(p, false, true); else c.LineTo(p, true, true);
                        }
                    });
                    dc.DrawGeometry(null, i % 3 == 0 ? Line(t.Light, 2.2 + i * 0.5) : Line(t.Deep, 5 + i * 2.6), g);
                }
                break;
            case Motif.Slashes:
                dc.DrawGeometry(deep, null, Shape(c => { for (int i = 0; i < 5; i++) Slash(c, x - 420 + i * 150, h + 40, x + 60 + i * 170, -60, 70 + r.Next(50), 14); }));
                dc.DrawGeometry(ink, null, Shape(c =>
                {
                    Slash(c, x - 330, 470, x + 470, 40, 46, -18);
                    Slash(c, x - 250, 560, x + 520, 190, 30, -10);
                    Slash(c, x - 60, 20, x + 420, 520, 26, 16);
                }));
                dc.DrawGeometry(light, null, Shape(c => { Slash(c, x - 300, 432, x + 440, 22, 8, -18); Slash(c, x + 10, 30, x + 470, 500, 6, 16); Slash(c, x - 200, 590, x + 480, 260, 5, -8); }));
                break;
            case Motif.Speed:
                // Manga's lines of effort: they all go to him and stop before him.
                Action<Brush, int, double, double, double> burst = (b, n, near, wide, turn) => dc.DrawGeometry(b, null, Shape(c =>
                {
                    for (int i = 0; i < n; i++)
                    {
                        double a = (i + turn + r.NextDouble() * 0.7) / n * Math.PI * 2, d = near * (0.85 + r.NextDouble() * 0.7), k = wide * (0.3 + r.NextDouble());
                        c.BeginFigure(new Point(x + Math.Cos(a) * d * 1.05, y - 40 + Math.Sin(a) * d), true, true);
                        c.LineTo(new Point(x + Math.Cos(a - k) * 1200, y - 40 + Math.Sin(a - k) * 1200), true, false);
                        c.LineTo(new Point(x + Math.Cos(a + k) * 1200, y - 40 + Math.Sin(a + k) * 1200), true, false);
                    }
                }));
                burst(deep, 46, 190, 0.05, 0);
                burst(light, 19, 330, 0.013, 0.4);
                burst(Themes.Fill(t.Accent), 13, 300, 0.026, 0.2);
                break;
            case Motif.Bolts:
                Action<Brush, double, double, double, double> bolt = (b, bx, by, size, side) => dc.DrawGeometry(b, null, Letters.Poly(
                    bx, by, bx + side * 74 * size, by, bx + side * 34 * size, by + 118 * size, bx + side * 88 * size, by + 104 * size, bx - side * 30 * size, by + 330 * size,
                    bx + side * 4 * size, by + 176 * size, bx - side * 44 * size, by + 190 * size));
                bolt(deep, x - 210, -30, 2.0, 1);
                bolt(deep, x + 330, -60, 1.9, -1);
                bolt(deep, x + 60, -90, 1.5, 1);
                bolt(Themes.Fill(t.Accent), x + 262, 38, 1.32, -1);
                bolt(light, x + 236, 44, 1.05, -1);
                bolt(light, x - 236, 60, 0.62, 1);
                break;
            case Motif.Stars:
                Func<double, double, double, double, Geometry> star = (sx, sy, size, turn) => Shape(c =>
                {
                    for (int i = 0; i < 10; i++)
                    {
                        double a = turn + i * Math.PI / 5 - Math.PI / 2, d = i % 2 == 0 ? size : size * 0.42;
                        var p = new Point(sx + Math.Cos(a) * d, sy + Math.Sin(a) * d);
                        if (i == 0) c.BeginFigure(p, true, true); else c.LineTo(p, true, false);
                    }
                });
                dc.DrawGeometry(deep, null, star(x + 40, y - 60, 430, -0.14));
                dc.DrawGeometry(Themes.Fill(t.Slab), null, star(x + 40, y - 60, 345, -0.14));
                dc.DrawGeometry(light, null, star(x + 40, y - 60, 268, -0.14));
                foreach (var s in new[] { new[] { 262.0, 96, 40, 0.2 }, new[] { 318, 176, 22, -0.2 }, new[] { -262, 116, 28, 0.1 } })
                    dc.DrawGeometry(light, null, star(x + s[0], s[1], s[2], s[3]));
                break;
            case Motif.Clock:
                // A dial, stopped.
                double cy = y - 70;
                dc.DrawEllipse(deep, null, new Point(x, cy), 318, 318);
                dc.DrawEllipse(null, Line(t.Light, 9), new Point(x, cy), 292, 292);
                dc.DrawEllipse(null, Line(t.Light, 2), new Point(x, cy), 274, 274);
                dc.DrawGeometry(light, null, Shape(c =>
                {
                    for (int i = 0; i < 60; i++)
                    {
                        double a = i * Math.PI / 30, big = i % 5 == 0 ? 1 : 0, k = big == 1 ? 6 : 1.4, from = 262 - (big == 1 ? 44 : 14);
                        double cx = Math.Cos(a), sy = Math.Sin(a);
                        c.BeginFigure(new Point(x + cx * 262 - sy * k, cy + sy * 262 + cx * k), true, true);
                        c.LineTo(new Point(x + cx * 262 + sy * k, cy + sy * 262 - cx * k), true, false);
                        c.LineTo(new Point(x + cx * from + sy * k * 0.6, cy + sy * from - cx * k * 0.6), true, false);
                        c.LineTo(new Point(x + cx * from - sy * k * 0.6, cy + sy * from + cx * k * 0.6), true, false);
                    }
                }));
                dc.DrawGeometry(ink, null, Shape(c => { Slash(c, x - 60, cy + 90, x + 214, cy - 236, 26); Slash(c, x + 80, cy + 34, x - 224, cy - 116, 30); }));
                for (int i = 1; i < 4; i++)
                    dc.DrawEllipse(null, Line(t.Deep, 16 - i * 3), new Point(x, cy), 318 + i * 46, 318 + i * 46);
                break;
            case Motif.Spiral:
                Action<Brush, double, double, double, double> whirl = (b, sx, sy, size, thick) => dc.DrawGeometry(b, null, Shape(c =>
                {
                    const int n = 150;
                    const double turns = 3.1;
                    Func<int, double, Point> at = (k, side) =>
                    {
                        double u = k / (double)n, a = u * turns * Math.PI * 2 + 0.6, d = size * (0.05 + 0.95 * u) + side * thick * (0.25 + 0.75 * Math.Sin(Math.Min(1, u * 1.08) * Math.PI)) * (0.92 + 0.08 * Math.Sin(k * 1.7));
                        return new Point(sx + Math.Cos(a) * d, sy + Math.Sin(a) * d);
                    };
                    c.BeginFigure(at(0, 0), true, true);
                    for (int k = 1; k < n; k++) c.LineTo(at(k, -0.5), true, true);
                    for (int k = n; k > 0; k--) c.LineTo(at(k, 0.5), true, true);
                }));
                whirl(deep, x + 16, y - 50, 470, 92);
                whirl(light, x, y - 66, 330, 40);
                break;
            case Motif.Flames:
                Action<Brush, double, double, int> fire = (b, foot, tall, seed) =>
                {
                    var f = new Random(seed);
                    dc.DrawGeometry(b, null, Shape(c =>
                    {
                        for (double fx = x - 560; fx < x + 640; fx += 74 + f.Next(46))
                        {
                            double wide = 96 + f.Next(70), up = tall * (0.55 + f.NextDouble() * 0.55), lean = 26 + f.Next(50);
                            c.BeginFigure(new Point(fx, foot), true, true);
                            c.BezierTo(new Point(fx - wide * 0.35, foot - up * 0.42), new Point(fx + wide * 0.62, foot - up * 0.55), new Point(fx + lean, foot - up), true, false);
                            c.BezierTo(new Point(fx + wide * 1.02, foot - up * 0.72), new Point(fx + wide * 0.66, foot - up * 0.42), new Point(fx + wide, foot - up * 0.36), true, false);
                            c.BezierTo(new Point(fx + wide * 1.25, foot - up * 0.22), new Point(fx + wide * 1.1, foot - up * 0.08), new Point(fx + wide * 0.98, foot), true, false);
                        }
                    }));
                };
                fire(deep, h - 40, 780, 3);
                fire(light, h - 60, 560, 11);
                fire(Themes.Fill(t.Accent == t.Light ? t.Deep : t.Slab), h - 20, 470, 11);
                break;
            case Motif.Rings:
                double ry = y - 70;
                for (int i = 6; i >= 1; i--) dc.DrawEllipse(i % 2 == 0 ? deep : Themes.Fill(t.Slab), null, new Point(x, ry), i * 74, i * 74);
                dc.DrawEllipse(null, Line(t.Light, 5), new Point(x, ry), 222, 222);
                // Three drops chasing each other on the ring.
                for (int i = 0; i < 3; i++)
                {
                    double a = i * Math.PI * 2 / 3 - 0.5;
                    var drop = Shape(c =>
                    {
                        c.BeginFigure(new Point(-27, 0), true, true);
                        c.ArcTo(new Point(27, 0), new Size(27, 27), 0, false, SweepDirection.Clockwise, true, false);
                        c.BezierTo(new Point(30, 36), new Point(6, 62), new Point(-32, 66), true, false);
                        c.BezierTo(new Point(-4, 48), new Point(2, 32), new Point(-4, 26), true, false);
                        c.BezierTo(new Point(-18, 24), new Point(-27, 12), new Point(-27, 0), true, false);
                    }).Clone();
                    drop.Transform = new MatrixTransform(Math.Cos(a) * 1.25, Math.Sin(a) * 1.25, -Math.Sin(a) * 1.25, Math.Cos(a) * 1.25, x + Math.Cos(a) * 222, ry + Math.Sin(a) * 222);
                    dc.DrawGeometry(light, null, drop);
                }
                // Lightning across them.
                dc.DrawGeometry(ink, null, Letters.Poly(x - 420, 96, x - 214, 208, x - 238, 150, x + 10, 262, x - 22, 196, x + 420, 330, x + 70, 250, x + 96, 306, x - 160, 206, x - 138, 258));
                break;
        }
    }
}

/// One character's poster: the coloured plane and his motif, his name behind him, him, his name's edge before him.
class Poster : Canvas
{
    public readonly Character Who;
    readonly Theme t;
    readonly double w, h, foot;
    readonly bool still;
    readonly Canvas him = new Canvas(), name = new Canvas(), edge = new Canvas();
    string look;

    /// Where the coloured plane begins, at the height y.
    double Side(double y) { return 588 - (y / h) * 236; }

    /// `foot`: the height of what the bottom of the screen covers.
    public Poster(Character who, string look, double w, double h, double foot, bool still)
    {
        Who = who;
        t = Themes.Of(who != null ? who.Folder : "");
        this.w = w;
        this.h = h;
        this.foot = foot;
        this.still = still;
        Width = w;
        Height = h;
        IsHitTestVisible = false;
        double middle = Middle();
        var back = new Drawn(dc =>
        {
            dc.DrawRectangle(Themes.Fill(Themes.Ink), null, new Rect(0, 0, w, h));
            var plane = Letters.Poly(Side(0), 0, w, 0, w, h, Side(h), h);
            // The plane's edge goes to dots, away from him.
            dc.DrawGeometry(Themes.Fill(t.Slab), null, Art.Dots(new Rect(Side(h) - 190, 0, Side(0) - Side(h) + 200, h), 11, (x, y) =>
            {
                double d = Side(y) - x;
                return d < -8 || d > 185 ? 0 : 1.08 - d / 172;
            }));
            dc.DrawGeometry(Themes.Fill(t.Slab), null, plane);
            dc.PushClip(plane);
            Art.Pattern(dc, t, middle, h * 0.5, w, h);
            // A second screentone, in the corner his light does not reach.
            dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Art.Dots(new Rect(w - 420, 0, 420, h), 8, (x, y) => (x - (w - 330) + (h * 0.5 - y) * 0.42) / 520));
            dc.Pop();
            // The ink his name stands on.
            dc.DrawGeometry(Themes.Fill(Themes.Ink), null, Art.Stroke(318, h - foot - 40, w + 90, h - foot - 170, 178, 21));
        });
        // Drawn once, then only moved: the screentone is thousands of dots.
        if (!still) back.CacheMode = new BitmapCache();
        Children.Add(back);
        Title(name, false);
        Children.Add(name);
        // Wings and capes stop along the plane's own slope: the list stays clear.
        him.Clip = Letters.Poly(Side(0) - 200, 0, w, 0, w, h, Side(h) - 24, h);
        Children.Add(him);
        Title(edge, true);
        Children.Add(edge);
        Look(look, false);
    }

    double Middle() { return 352 + (w - 352) * 0.535 + t.X; }

    void Title(Canvas on, bool edged)
    {
        string all = Who != null ? Who.Name : "NO CHARACTER";
        string[] words = all.Split(' ');
        string last = words[words.Length - 1], first = string.Join(" ", words.Take(words.Length - 1));
        double wide = w - 396 - 40, tall = Letters.Fit(last, 196, wide), low = h - foot - 30, small = Math.Min(74, tall * 0.44);
        on.Children.Add(new Drawn(dc =>
        {
            var big = Letters.Make(last, 372, low - tall, tall);
            if (edged)
            {
                var pen = new Pen(Themes.Fill(Themes.Paper), 1.6) { LineJoin = PenLineJoin.Miter };
                pen.Freeze();
                dc.DrawGeometry(null, pen, big);
                // The first name before him, on its own shadow: it is always read.
                if (first == "") return;
                var small_ = Letters.Make(first, 372 + tall * 0.20, low - tall - small - 13, small);
                dc.PushTransform(new TranslateTransform(-5, 5));
                dc.DrawGeometry(Themes.Fill(Themes.Ink), null, small_);
                dc.Pop();
                dc.DrawGeometry(Themes.Fill(t.Accent), null, small_);
                return;
            }
            dc.DrawGeometry(Themes.Fill(Themes.Paper), null, big);
        }));
    }

    /// Him in another outfit; the one before goes.
    public void Look(string to, bool moves)
    {
        if (to == look && him.Children.Count > 0) return;
        look = to;
        if (Who == null) return;
        var old = him.Children.Cast<UIElement>().ToList();
        var pic = Pictures.Tall(Who, to);
        FrameworkElement now;
        if (pic != null)
        {
            // The files are all framed alike (tools\launcher-art.py): him down to his legs, which the bottom of the screen covers.
            double tall = (h - 98) * t.Zoom, wide = tall * pic.PixelWidth / pic.PixelHeight;
            var both = new Canvas();
            // His shadow on the poster: his own outline in ink, set aside.
            var shape = new ImageBrush(pic) { Stretch = Stretch.Fill };
            shape.Freeze();
            both.Children.Add(Put(new System.Windows.Shapes.Rectangle { Width = wide, Height = tall, Fill = Themes.Fill(Themes.Ink), OpacityMask = shape }, Middle() - wide / 2 - 20, 32 + t.Y + 13));
            var img = new Image { Source = pic, Width = wide, Height = tall, Stretch = Stretch.Uniform };
            RenderOptions.SetBitmapScalingMode(img, BitmapScalingMode.HighQuality);
            both.Children.Add(Put(img, Middle() - wide / 2, 32 + t.Y));
            now = both;
        }
        else
        {
            // Not cut out: a manga panel, leaning, that the picture fills without being pulled.
            var flat = Pictures.Old(Who, to);
            if (flat == null) { him.Children.Clear(); return; }
            double x = Middle() - 150, y = 46, high = h - foot - 60, wide = 330;
            now = new Drawn(dc =>
            {
                var frame = Letters.Poly(x + 60, y, x + wide + 60, y, x + wide - 30, y + high, x - 30, y + high);
                double k = Math.Max((wide + 90) / flat.PixelWidth, high / flat.PixelHeight), pw = flat.PixelWidth * k, ph = flat.PixelHeight * k;
                dc.DrawGeometry(Themes.Fill(Themes.Ink), new Pen(Themes.Fill(Themes.Paper), 7), frame);
                dc.PushClip(frame);
                dc.DrawImage(flat, new Rect(x + 15 + wide / 2 - pw / 2, y + high / 2 - ph / 2, pw, ph));
                dc.Pop();
            });
        }
        him.Children.Add(now);
        if (!moves || still) { foreach (var o in old) him.Children.Remove(o); return; }
        var slide = new TranslateTransform(26, 0);
        now.RenderTransform = slide;
        now.Opacity = 0;
        // The one before stays whole until he covers it: never two see-through figures.
        now.BeginAnimation(OpacityProperty, new DoubleAnimation(1, TimeSpan.FromMilliseconds(90)));
        slide.BeginAnimation(TranslateTransform.XProperty, Ease(0, 190));
        foreach (var o in old)
        {
            var gone = o;
            var off = new DoubleAnimation(0, TimeSpan.FromMilliseconds(50)) { BeginTime = TimeSpan.FromMilliseconds(80) };
            off.Completed += delegate { him.Children.Remove(gone); };
            gone.BeginAnimation(OpacityProperty, off);
        }
    }

    static UIElement Put(UIElement e, double x, double y) { SetLeft(e, x); SetTop(e, y); return e; }

    public static DoubleAnimation Ease(double to, int ms) { return new DoubleAnimation(to, TimeSpan.FromMilliseconds(ms)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } }; }

    /// He and his name come in, each at its own pace.
    public void Enter()
    {
        foreach (var e in new[] { new { On = him, From = 58.0, Ms = 280 }, new { On = name, From = -120.0, Ms = 230 }, new { On = edge, From = -120.0, Ms = 230 } })
        {
            var slide = new TranslateTransform(e.From, 0);
            e.On.RenderTransform = slide;
            slide.BeginAnimation(TranslateTransform.XProperty, Ease(0, e.Ms));
        }
    }
}
