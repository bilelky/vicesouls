// The launcher's colours, one place for all of them. To add a character: a line in Characters.All (vicesouls.cs) and one
// here, his pictures in characters\<folder>\portraits (tools\launcher-art.py makes them). One without a line gets Plain.
//
// License: GPL-3.0-or-later (part of vicesouls).

using System.Linq;
using System.Windows.Media;

/// What is drawn on a character's poster, behind him (Motifs in art.cs).
enum Motif { None, Infinity, Slashes, Speed, Bolts, Stars, Clock, Spiral, Flames, Rings }

class Theme
{
    public string Folder;
    /// The poster's flat colour, its darker plane, what is picked and pressed, and the light ink on the poster.
    public Color Slab, Deep, Accent, Light;
    public Motif Motif;
    /// Where he stands: his middle from the poster's (design units), how far down his top is, how large.
    public double X, Y = 0, Zoom = 1;
}

static class Themes
{
    /// The common ground: ink, paper, and what is between.
    public static readonly Color Ink = Hex(0x0D0C0E), Coal = Hex(0x19171B), Ash = Hex(0x2A272C), Smoke = Hex(0x9C958F), Paper = Hex(0xF1EADC),
        Wrong = Hex(0xFF5A45), Right = Hex(0xF1EADC);

    static readonly Theme[] All =
    {
        new Theme { Folder = "gojo",   Slab = Hex(0x1746E0), Deep = Hex(0x0B2A9A), Accent = Hex(0x3FA2FF), Light = Hex(0xFFFFFF), Motif = Motif.Infinity },
        new Theme { Folder = "sukuna", Slab = Hex(0xA90F16), Deep = Hex(0x6B070D), Accent = Hex(0xE3202A), Light = Hex(0xF3E6CF), Motif = Motif.Slashes },
        new Theme { Folder = "goku",   Slab = Hex(0x17409F), Deep = Hex(0x0C2768), Accent = Hex(0xFF7A12), Light = Hex(0xFFC928), Motif = Motif.Speed },
        new Theme { Folder = "vegeta", Slab = Hex(0x45268F), Deep = Hex(0x20124F), Accent = Hex(0x5E8BFF), Light = Hex(0xFFFFFF), Motif = Motif.Bolts },
        new Theme { Folder = "jotaro", Slab = Hex(0xB98A1E), Deep = Hex(0x7A5710), Accent = Hex(0x9B5CE0), Light = Hex(0x2B1147), Motif = Motif.Stars },
        new Theme { Folder = "dio",    Slab = Hex(0x0F6A3F), Deep = Hex(0x083E25), Accent = Hex(0xF2C12E), Light = Hex(0xF2C12E), Motif = Motif.Clock },
        new Theme { Folder = "naruto", Slab = Hex(0xA31C1C), Deep = Hex(0x5E0C0E), Accent = Hex(0xFF8A1F), Light = Hex(0xFF8A1F), Motif = Motif.Spiral, X = 34 },
        new Theme { Folder = "hokage", Slab = Hex(0xE2601B), Deep = Hex(0xA5330F), Accent = Hex(0xF4E3C4), Light = Hex(0xF4E3C4), Motif = Motif.Flames, X = -30 },
        new Theme { Folder = "sasuke", Slab = Hex(0x3C1D66), Deep = Hex(0x1F0D3A), Accent = Hex(0xE0263C), Light = Hex(0xE0263C), Motif = Motif.Rings, X = 40 },
    };

    static readonly Theme Plain = new Theme { Folder = "", Slab = Hex(0x4A443E), Deep = Hex(0x2E2A26), Accent = Hex(0xE8C547), Light = Hex(0xF1EADC), Motif = Motif.None };

    public static Theme Of(string folder) { return All.FirstOrDefault(t => t.Folder == folder) ?? Plain; }

    public static Color Hex(int v) { return Color.FromRgb((byte)(v >> 16), (byte)(v >> 8), (byte)v); }

    /// A brush that never changes.
    public static SolidColorBrush Fill(Color c, double opacity = 1)
    {
        var b = new SolidColorBrush(c) { Opacity = opacity };
        b.Freeze();
        return b;
    }

    /// Black or paper, whichever is read on `c`.
    public static Color On(Color c) { return c.R * 0.3 + c.G * 0.59 + c.B * 0.11 > 105 ? Ink : Paper; }
}
