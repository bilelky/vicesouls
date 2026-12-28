// The launcher's own letters: heavy, narrow, cut with a knife (corners taken off, ends at an angle). Drawn for vicesouls, so
// that no font has to be installed or shipped. A hundred units tall, y down.
//
// License: GPL-3.0-or-later (part of vicesouls).

using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Media;

static class Letters
{
    /// Each letter: its width, then its outline; what is after the first outline is cut out of it.
    static readonly Dictionary<char, KeyValuePair<double, Geometry>> Cut = new Dictionary<char, KeyValuePair<double, Geometry>>();

    /// The same letters thinner, for small sizes: what is cut out of them stays open.
    static readonly Dictionary<char, Geometry> Fine = new Dictionary<char, Geometry>(), Middle = new Dictionary<char, Geometry>();

    static void Add(char c, double wide, string path)
    {
        var g = Geometry.Parse("F0 " + path);
        g.Freeze();
        Cut[c] = new KeyValuePair<double, Geometry>(wide, g);
        Fine[c] = Thinner(g, 7.5);
        Middle[c] = Thinner(g, 3.6);
    }

    static Geometry Thinner(Geometry g, double by)
    {
        var thin = Geometry.Combine(g, g.GetWidenedPathGeometry(new Pen(Brushes.Black, by) { LineJoin = PenLineJoin.Miter }), GeometryCombineMode.Exclude, null);
        thin.Freeze();
        return thin;
    }

    static Letters()
    {
        Add('A', 56, "M13,0 43,0 56,100 32,100 30,82 26,82 24,100 0,100Z M28,24 31.5,63 24.5,63Z");
        Add('B', 56, "M0,0 46,0 55,9 55,42 48,50 56,58 56,91 47,100 0,100Z M24,19 31,19 31,41 24,41Z M24,59 32,59 32,81 24,81Z");
        Add('C', 55, "M9,0 47,0 56,9 56,30 52,36 32,36 32,20 24,20 24,80 32,80 32,64 56,64 56,91 47,100 9,100 0,91 0,9Z");
        Add('D', 56, "M0,0 46,0 56,10 56,90 46,100 0,100Z M24,20 32,20 32,80 24,80Z");
        Add('E', 48, "M0,0 51,0 46,20 24,20 24,40 45,40 40,59 24,59 24,80 50,80 45,100 0,100Z");
        Add('F', 47, "M0,0 51,0 46,20 24,20 24,42 45,42 40,62 24,62 24,100 0,100Z");
        Add('G', 56, "M9,0 47,0 56,9 56,30 52,35 32,35 32,20 24,20 24,80 32,80 32,64 28,64 28,46 56,46 56,100 43,100 40,93 34,100 9,100 0,91 0,9Z");
        Add('H', 56, "M0,0 24,0 24,39 32,39 32,0 56,0 56,100 32,100 32,60 24,60 24,100 0,100Z");
        Add('I', 24, "M0,0 24,0 24,100 0,100Z");
        Add('J', 52, "M28,0 52,0 52,91 43,100 9,100 0,91 0,62 22,62 22,80 28,80Z");
        Add('K', 58, "M0,0 24,0 24,37 33,0 59,0 45,47 59,100 33,100 24,64 24,100 0,100Z");
        Add('L', 46, "M0,0 24,0 24,80 49,80 44,100 0,100Z");
        Add('M', 76, "M0,0 27,0 38,46 49,0 76,0 76,100 53,100 53,46 43,84 33,84 23,46 23,100 0,100Z");
        Add('N', 57, "M0,0 24,0 34,47 34,0 57,0 57,100 34,100 23,52 23,100 0,100Z");
        Add('O', 56, "M9,0 47,0 56,9 56,91 47,100 9,100 0,91 0,9Z M24,20 32,20 32,80 24,80Z");
        Add('P', 55, "M0,0 46,0 56,10 56,54 46,64 24,64 24,100 0,100Z M24,19 32,19 32,45 24,45Z");
        Add('Q', 56, "M9,0 47,0 56,9 56,88 63,106 41,106 38,100 9,100 0,91 0,9Z M24,20 32,20 32,80 24,80Z");
        Add('R', 57, "M0,0 46,0 56,10 56,48 48,56 58,100 33,100 26,62 24,62 24,100 0,100Z M24,19 32,19 32,44 24,44Z");
        Add('S', 55, "M9,0 47,0 55,9 55,28 51,33 32,33 32,19 23,19 23,34 55,56 55,91 46,100 9,100 0,91 0,66 23,66 23,81 32,81 32,66 0,44 0,9Z");
        Add('T', 53, "M0,0 57,0 52,20 40,20 40,100 16,100 16,20 0,20Z");
        Add('U', 56, "M0,0 24,0 24,80 32,80 32,0 56,0 56,91 47,100 9,100 0,91Z");
        Add('V', 57, "M0,0 25,0 29,58 33,0 58,0 43,100 15,100Z");
        Add('W', 80, "M0,0 23,0 26,54 33,10 47,10 54,54 57,0 80,0 68,100 47,100 40,56 33,100 12,100Z");
        Add('X', 60, "M0,0 26,0 30,27 34,0 60,0 44,49 60,100 34,100 30,73 26,100 0,100 16,49Z");
        Add('Y', 57, "M0,0 25,0 29,36 33,0 58,0 41,62 41,100 17,100 17,62Z");
        Add('Z', 52, "M0,0 53,0 53,22 27,80 53,80 48,100 0,100 0,78 25,20 0,20Z");
        Add('0', 56, "M9,0 47,0 56,9 56,91 47,100 9,100 0,91 0,9Z M24,20 32,20 32,80 24,80Z");
        Add('1', 34, "M12,0 33,0 33,100 9,100 9,25 0,29 0,10Z");
        Add('2', 55, "M9,0 46,0 55,9 55,44 26,80 55,80 50,100 0,100 0,78 31,38 31,20 23,20 23,34 0,34 0,9Z");
        Add('3', 55, "M9,0 46,0 55,9 55,42 48,50 55,58 55,91 46,100 9,100 0,91 0,66 23,66 23,81 31,81 31,59 18,59 18,41 31,41 31,19 23,19 23,34 0,34 0,9Z");
        Add('4', 56, "M22,0 48,0 48,60 57,60 53,78 48,78 48,100 25,100 25,78 0,78 0,58Z M25,32 25,60 15,60Z");
        Add('5', 55, "M0,0 53,0 48,20 23,20 23,38 46,38 55,47 55,91 46,100 9,100 0,91 0,68 23,68 23,81 31,81 31,57 0,57Z");
        Add('6', 55, "M9,0 46,0 55,9 55,28 51,32 32,32 32,19 23,19 23,40 46,40 55,49 55,91 46,100 9,100 0,91 0,9Z M23,58 32,58 32,81 23,81Z");
        Add('7', 52, "M0,0 54,0 54,20 34,100 9,100 29,20 0,20Z");
        Add('8', 56, "M9,0 47,0 56,9 56,42 49,50 56,58 56,91 47,100 9,100 0,91 0,58 7,50 0,42 0,9Z M24,18 32,18 32,41 24,41Z M24,59 32,59 32,82 24,82Z");
        Add('9', 55, "M9,0 46,0 55,9 55,91 46,100 9,100 0,91 0,72 4,68 23,68 23,81 32,81 32,60 9,60 0,51 0,9Z M23,19 32,19 32,42 23,42Z");
        Add('.', 22, "M0,78 22,78 22,100 0,100Z");
        Add(',', 22, "M2,78 24,78 18,112 0,112Z");
        Add('-', 34, "M2,42 38,42 33,60 -3,60Z");
        Add('+', 48, "M15,28 33,28 33,42 48,42 48,59 33,59 33,74 15,74 15,59 0,59 0,42 15,42Z");
        Add(':', 22, "M0,24 22,24 22,46 0,46Z M0,70 22,70 22,92 0,92Z");
        Add('\'', 20, "M0,0 22,0 16,34 4,34Z");
        Add('/', 44, "M26,0 48,0 20,100 -2,100Z");
        Add('(', 32, "M12,0 34,0 24,20 24,80 34,100 12,100 0,82 0,18Z");
        Add(')', 32, "M22,0 0,0 10,20 10,80 0,100 22,100 34,82 34,18Z");
        Add('!', 24, "M0,0 25,0 21,66 4,66Z M1,78 23,78 23,100 1,100Z");
        Add('?', 54, "M9,0 46,0 55,9 55,40 38,54 38,66 15,66 15,46 31,34 31,20 23,20 23,34 0,34 0,9Z M15,78 38,78 38,100 15,100Z");
        Add('%', 78, "M5,0 25,0 30,5 30,42 25,47 5,47 0,42 0,5Z M12,12 18,12 18,35 12,35Z M52,0 66,0 27,100 13,100Z M53,53 73,53 78,58 78,95 73,100 53,100 48,95 48,58Z M60,65 66,65 66,88 60,88Z");
    }

    const double Space = 26, Between = 5;

    /// How wide `text` is, `tall` high (its lean left out).
    public static double Width(string text, double tall)
    {
        double x = 0;
        foreach (char c in text.ToUpperInvariant())
        {
            KeyValuePair<double, Geometry> l;
            x += Cut.TryGetValue(c, out l) ? l.Key + Between : Space;
        }
        return Math.Max(0, x - Between) * tall / 100;
    }

    /// `text` as one outline: its top left at (x, y), `tall` high, leaning by `lean` (the top pushed right by that much of its height).
    public static Geometry Make(string text, double x, double y, double tall, double lean = 0.18)
    {
        var all = new GeometryGroup { FillRule = FillRule.Nonzero };
        double at = 0, k = tall / 100;
        foreach (char c in text.ToUpperInvariant())
        {
            KeyValuePair<double, Geometry> l;
            if (!Cut.TryGetValue(c, out l)) { at += Space; continue; }
            var one = (tall < 34 ? Fine[c] : Middle[c]).Clone();
            one.Transform = new MatrixTransform(k, 0, -lean * k, k, x + (at + 100 * lean) * k, y);
            all.Children.Add(one);
            at += l.Key + Between;
        }
        var flat = all.GetFlattenedPathGeometry();
        flat.Freeze();
        return flat;
    }

    /// The largest height, `tall` at most, at which `text` is no wider than `wide`.
    public static double Fit(string text, double tall, double wide) { return Math.Min(tall, tall * wide / Math.Max(1, Width(text, tall) + tall * 0.18)); }

    // The logo: VICE and SOULS cut apart by one stroke, the letters of different heights, the last S gone through.
    public static void Logo(DrawingContext dc, double x, double y, double tall, Brush paper, Brush accent, Brush ink)
    {
        string word = "VICESOULS";
        double[] up = { 0, 0.10, 0.04, -0.03, 0, 0.09, 0.02, 0.07, -0.06 }, grow = { 1.12, 0.84, 0.92, 1.0, 1.0, 0.84, 0.92, 0.86, 1.22 };
        double at = x;
        var all = new GeometryGroup { FillRule = FillRule.Nonzero };
        var second = new GeometryGroup { FillRule = FillRule.Nonzero };
        for (int i = 0; i < word.Length; i++)
        {
            if (i == 4) at += tall * 0.07;
            double h = tall * grow[i];
            var g = Make(word[i].ToString(), at, y + up[i] * tall, h);
            (i < 4 ? all : second).Children.Add(g);
            at += Width(word[i].ToString(), h) + tall * 0.05;
        }
        double wide = at - x;
        // The stroke, thin where it begins, goes through both words: what it takes from the letters is ink.
        var cut = Poly(x - tall * 0.12, y + tall * 0.86, x + wide * 0.5, y + tall * 0.60, x + wide + tall * 0.42, y + tall * 0.30, x + wide * 0.62, y + tall * 0.625, x + wide * 0.3, y + tall * 0.75);
        dc.DrawGeometry(paper, null, Geometry.Combine(all, cut, GeometryCombineMode.Exclude, null));
        dc.DrawGeometry(accent, null, Geometry.Combine(second, cut, GeometryCombineMode.Exclude, null));
    }

    public static Geometry Poly(params double[] p)
    {
        var g = new StreamGeometry();
        using (var c = g.Open())
        {
            c.BeginFigure(new Point(p[0], p[1]), true, true);
            for (int i = 2; i + 1 < p.Length; i += 2) c.LineTo(new Point(p[i], p[i + 1]), true, false);
        }
        g.Freeze();
        return g;
    }
}
