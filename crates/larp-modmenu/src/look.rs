//! How the mod looks in the game: the launcher's colours (`themes.cs`, 28/12/2026: "refais l'ui comme tu l'as fait pour le
//! launcher"), and the menu of L3 + R3 drawn with them. The menu's lines come as a [`Sheet`]; without a drawer of shapes the
//! plain box of dot letters shows the same ones ([`crate::View`]).

use crate::controls::{Sign, Signs};
use crate::hud::{Ink, Page, Shape, Side};
use crate::{Anchor, letters};

/// The ground everybody's share: ink, paper, and what is between.
pub(crate) const INK: Ink = [13, 12, 14, 255];
pub(crate) const COAL: Ink = [27, 25, 30, 255];
pub(crate) const ASH: Ink = [46, 43, 49, 255];
pub(crate) const SMOKE: Ink = [164, 157, 150, 255];
pub(crate) const PAPER: Ink = [241, 234, 220, 255];
pub(crate) const WRONG: Ink = [255, 90, 69, 255];

/// Who made it, at the menu's foot (28/12: "en bas, tu mettes @bilelky").
pub(crate) const BY: &str = "@bilelky";

/// A character's colours: the flat one, its darker plane, what is picked, the light one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Theme {
    pub(crate) slab: Ink,
    pub(crate) deep: Ink,
    pub(crate) accent: Ink,
    pub(crate) light: Ink,
}

const fn hex(v: u32) -> Ink {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]
}

const fn theme(slab: u32, deep: u32, accent: u32, light: u32) -> Theme {
    Theme { slab: hex(slab), deep: hex(deep), accent: hex(accent), light: hex(light) }
}

/// By his folder; one without a line gets [`PLAIN`].
const THEMES: [(&str, Theme); 10] = [
    ("gojo", theme(0x1746E0, 0x0B2A9A, 0x3FA2FF, 0xFFFFFF)),
    ("sukuna", theme(0xA90F16, 0x6B070D, 0xE3202A, 0xF3E6CF)),
    ("sukunatest", theme(0xA90F16, 0x6B070D, 0xE3202A, 0xF3E6CF)),
    ("goku", theme(0x17409F, 0x0C2768, 0xFF7A12, 0xFFC928)),
    ("vegeta", theme(0x45268F, 0x20124F, 0x5E8BFF, 0xFFFFFF)),
    ("jotaro", theme(0xB98A1E, 0x7A5710, 0x9B5CE0, 0xF0C860)),
    ("dio", theme(0x0F6A3F, 0x083E25, 0xF2C12E, 0xF1EADC)),
    ("naruto", theme(0xA31C1C, 0x5E0C0E, 0xFF8A1F, 0xF1EADC)),
    ("hokage", theme(0xE2601B, 0xA5330F, 0xF4E3C4, 0xFF9A4D)),
    ("sasuke", theme(0x3C1D66, 0x1F0D3A, 0xE0263C, 0xB08CFF)),
];
const PLAIN: Theme = theme(0x3C1D66, 0x1F0D3A, 0xE0263C, 0xF1EADC);

pub(crate) fn of(folder: &str) -> Theme {
    THEMES.iter().find(|t| t.0 == folder).map_or(PLAIN, |t| t.1)
}

/// Whose colours are shown: the one worn, else the one chosen in the launcher.
pub(crate) fn worn() -> Theme {
    use crate::features::{self, Feature};
    let folder = if features::goku_skin() {
        crate::fighters::of(features::goku_form()).folder
    } else if features::is_set(Feature::GojoSkin) {
        "gojo"
    } else if features::sukuna_skin() {
        "sukuna"
    } else {
        crate::chosen::who().map_or("", |f| f.folder)
    };
    of(folder)
}

/// Black or paper, whichever is read on `c`.
pub(crate) fn on(c: Ink) -> Ink {
    if f32::from(c[0]) * 0.3 + f32::from(c[1]) * 0.59 + f32::from(c[2]) * 0.11 > 105.0 { INK } else { PAPER }
}

pub(crate) fn faint(c: Ink, a: u8) -> Ink {
    [c[0], c[1], c[2], a]
}

/// What a line of the menu has at its right.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    None,
    /// It opens a page.
    Page,
    NotYet,
    Setting(String),
    On(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub(crate) label: String,
    /// Its key and its pad's buttons, on the pages that are tables.
    pub(crate) keys: Option<(String, String)>,
    pub(crate) value: Value,
    /// Something said, not something to pick.
    pub(crate) said: bool,
    pub(crate) picked: bool,
}

/// The menu's page as it is now.
#[derive(Clone, Debug)]
pub(crate) struct Sheet {
    pub(crate) path: Vec<&'static str>,
    /// The lines shown, which one is the first, how many there are.
    pub(crate) lines: Vec<Line>,
    pub(crate) first: usize,
    pub(crate) total: usize,
    pub(crate) notice: Option<String>,
    pub(crate) hint: String,
    pub(crate) clock: String,
    pub(crate) scale: u32,
    pub(crate) anchor: Anchor,
}

const WIDE: f32 = 580.0;
const TOP: f32 = 78.0;
const TITLE: f32 = 50.0;
const ROW: f32 = 32.0;
const HINT: f32 = 38.0;
const FOOT: f32 = 42.0;
/// The setting's four sizes, for a picture 1080 high (28/12: "réduit la taille du menu L3 R3"; they were 1, 1.25, 1.5 and 1.8).
const SIZES: [f32; 4] = [0.72, 0.9, 1.15, 1.45];
/// A page of a few lines is no smaller than this many.
const FEW: usize = 8;

/// VICE and SOULS, the letters of different heights, a stroke gone through both; where it ends.
fn logo(page: &mut Page, x: f32, y: f32, tall: f32, accent: Ink) -> f32 {
    const UP: [f32; 9] = [0.0, 0.10, 0.04, -0.03, 0.0, 0.09, 0.02, 0.07, -0.06];
    const GROW: [f32; 9] = [1.12, 0.84, 0.92, 1.0, 1.0, 0.84, 0.92, 0.86, 1.22];
    let (mut at, high) = (x, tall * page.s);
    for (i, c) in "VICESOULS".chars().enumerate() {
        if i == 4 {
            at += high * 0.10;
        }
        let (h, one) = (tall * GROW[i], c.to_string());
        page.cut(at, y + (UP[i] + GROW[i] / 2.0) * high, h, Side::Left, &one, if i < 4 { PAPER } else { accent });
        at += letters::width(&one, h * page.s) - letters::LEAN * h * page.s + high * 0.09;
    }
    // Thin, rising: the ground's own colour.
    page.slab(x - high * 0.1, y + high * 0.40, at - x + high * 0.3, high * 0.42, at - x + high * 0.16, 0.0, INK);
    at
}

/// The menu for a picture of `width` by `height`, back to front.
pub(crate) fn drawn(sheet: &Sheet, theme: Theme, signs: Signs, (width, height): (f32, f32)) -> Vec<Shape> {
    let shown = sheet.lines.len().max(FEW);
    let high = TOP + TITLE + 8.0 + ROW * shown as f32 + HINT + FOOT;
    // Its own size, times the setting's, as large as the picture has room for.
    let s = ((height / 1080.0).min(width / 1100.0).max(0.3) * SIZES[(sheet.scale.clamp(1, 4) - 1) as usize]).min(0.94 * height / high).min(0.94 * width / WIDE);
    let mut page = Page { s, fade: 1.0, out: Vec::new(), theme };
    let (w, h) = (WIDE * s, high * s);
    let x = match sheet.anchor {
        Anchor::Left => 0.02 * width,
        Anchor::Center => (width - w) / 2.0,
        Anchor::Right => width - w - 0.02 * width,
    };
    let top = (height - h) * 0.32;
    let p = &mut page;

    // The ground, his colour across its top under dots.
    p.rect(x, top, w, h, 0.0, faint(INK, 236));
    p.slab(x + w * 0.45, top, w * 0.20, TOP * s, 26.0 * s, 0.0, theme.deep);
    p.slab(x + w * 0.50, top, w * 0.50, TOP * s, 26.0 * s, 0.0, theme.slab);
    p.rect(x + w - 27.0 * s, top, 27.0 * s, TOP * s, 0.0, theme.slab);
    p.dots(x + w * 0.56, top, w * 0.44, TOP * s, 7.0 * s, [0.0, 1.0], theme.deep);
    p.rect(x, top, 4.0 * s, h, 0.0, theme.accent);
    logo(p, x + 24.0 * s, top + 22.0 * s, 32.0, theme.accent);
    let right = x + w - 16.0 * s;
    p.text(right, top + 22.0 * s, 17.0, Side::Right, &format!("V{}", crate::VERSION), PAPER);
    p.text(right, top + 44.0 * s, 15.0, Side::Right, &sheet.clock, faint(PAPER, 200));

    // The page's name on paper, the way to it beside.
    let y = top + TOP * s;
    let name = sheet.path.last().copied().unwrap_or("MENU");
    let tall = letters::fit(name, 21.0, 380.0);
    let long = letters::width(name, tall) * s;
    p.rect(x, y, 30.0 * s, 40.0 * s, 0.0, PAPER);
    p.slab(x, y, long + 58.0 * s, 40.0 * s, 14.0 * s, 0.0, PAPER);
    p.cut(x + 22.0 * s, y + 20.0 * s, tall, Side::Left, name, INK);
    if sheet.path.len() > 1 {
        let before = sheet.path[..sheet.path.len() - 1].join("  /  ");
        let room = (w - long - 96.0 * s) / s;
        let size = (room / (0.52 * before.chars().count().max(1) as f32)).min(17.0);
        if size >= 8.0 {
            p.text(right, y + 20.0 * s, size, Side::Right, &before, SMOKE);
        }
    }

    // The lines.
    let first = y + (TITLE + 4.0) * s;
    for (i, line) in sheet.lines.iter().enumerate() {
        row(p, line, x, first + ROW * s * i as f32, w);
    }
    if sheet.total > sheet.lines.len() {
        // Where the lines shown are among all of them.
        let (track, part) = (ROW * s * sheet.lines.len() as f32, sheet.lines.len() as f32 / sheet.total as f32);
        p.rect(x + w - 7.0 * s, first, 3.0 * s, track, 0.0, ASH);
        p.rect(x + w - 7.0 * s, first + track * sheet.first as f32 / sheet.total as f32, 3.0 * s, track * part, 0.0, theme.accent);
    }

    // What the line does, or what was just done.
    let y = first + ROW * s * shown as f32 + 6.0 * s;
    let (said, ink) = match &sheet.notice {
        Some(n) => (n.as_str(), INK),
        None => (sheet.hint.as_str(), PAPER),
    };
    if !said.is_empty() {
        let size = ((WIDE - 60.0) / (0.52 * said.chars().count() as f32)).min(17.0);
        if sheet.notice.is_some() {
            p.slab(x + 10.0 * s, y, w - 24.0 * s, 28.0 * s, 8.0 * s, 0.0, PAPER);
        } else {
            p.slab(x + 14.0 * s, y + 7.0 * s, 8.0 * s, 14.0 * s, 3.0 * s, 0.0, theme.accent);
        }
        p.text(x + 32.0 * s, y + 14.0 * s, size, Side::Left, said, ink);
    }

    // Who made it, and the buttons.
    let y = top + h - FOOT * s;
    p.rect(x + 4.0 * s, y, w - 4.0 * s, FOOT * s, 0.0, COAL);
    p.rect(x, y, 26.0 * s, FOOT * s, 0.0, theme.accent);
    p.slab(x, y, 142.0 * s, FOOT * s, 16.0 * s, 0.0, theme.accent);
    p.text(x + 20.0 * s, y + FOOT / 2.0 * s, 24.0, Side::Left, BY, on(theme.accent));
    let key = |k: &str| Sign::Key(k.into());
    let (pick, back) = match signs {
        Signs::PlayStation => (Sign::Cross, Sign::Circle),
        Signs::Xbox => (Sign::Letter('A'), Sign::Letter('B')),
        Signs::Keyboard => (key("ENTER"), key("BACK")),
    };
    let close = if signs == Signs::Keyboard { vec![key("F4")] } else { vec![key("L3"), key("R3")] };
    let mut at = x + 172.0 * s;
    for (these, word) in [(vec![pick], "SELECT"), (vec![back], "BACK"), (close, "CLOSE")] {
        p.s = s * 0.84;
        at = p.signs(at, y + FOOT / 2.0 * s, &these, false) + 8.0 * s;
        p.s = s;
        p.cut(at, y + FOOT / 2.0 * s, 11.0, Side::Left, word, SMOKE);
        at += letters::width(word, 11.0 * s) + 20.0 * s;
    }
    page.out
}

/// A line of the menu: what is picked stands out of the others by a slab of his colour.
fn row(p: &mut Page, line: &Line, x: f32, y: f32, w: f32) {
    let (s, theme) = (p.s, p.theme);
    let (high, mid) = ((ROW - 4.0) * s, y + (ROW - 4.0) / 2.0 * s);
    let ink = if line.picked {
        p.slab(x + 8.0 * s, y + 2.0 * s, w - 22.0 * s, high, 8.0 * s, 8.0 * s, PAPER);
        p.slab(x + 14.0 * s, y, w - 30.0 * s, high, 8.0 * s, 8.0 * s, theme.accent);
        on(theme.accent)
    } else {
        if !line.said && !line.label.is_empty() {
            p.slab(x + 18.0 * s, y, w - 40.0 * s, high, 8.0 * s, 0.0, faint(ASH, 150));
        }
        if line.said || line.value == Value::NotYet { SMOKE } else { PAPER }
    };
    let left = x + if line.picked { 36.0 } else { 32.0 } * s;
    let right = x + w - 32.0 * s;
    let mut end = right;
    match &line.value {
        Value::None => {}
        Value::Page => {
            p.arrow(right - 9.0 * s, mid - 6.0 * s, 9.0 * s, 12.0 * s, true, if line.picked { ink } else { theme.accent });
            end = right - 20.0 * s;
        }
        Value::NotYet => {
            p.text(right, mid, 15.0, Side::Right, "NOT YET", ink);
            end = right - 70.0 * s;
        }
        Value::On(yes) => {
            let (bx, by, bw, bh) = (right - 26.0 * s, mid - 8.0 * s, 24.0 * s, 16.0 * s);
            p.slab(bx, by, bw, bh, 5.0 * s, 0.0, INK);
            p.slab_rim(bx, by, bw, bh, 5.0 * s, 1.5 * s, if *yes || line.picked { PAPER } else { SMOKE });
            if *yes {
                p.tick(bx + 5.0 * s, mid - 9.0 * s, 17.0 * s, 14.0 * s, 3.0 * s, if line.picked { PAPER } else { theme.accent });
            }
            end = bx - 10.0 * s;
        }
        Value::Setting(v) => {
            let wide = 190.0 * s;
            let bx = right - wide;
            p.slab(bx, y + 2.0 * s, wide, high - 4.0 * s, 7.0 * s, 0.0, INK);
            let arrows = if line.picked { PAPER } else { SMOKE };
            p.arrow(bx + 12.0 * s, mid - 5.0 * s, 8.0 * s, 10.0 * s, false, arrows);
            p.arrow(right - 20.0 * s, mid - 5.0 * s, 8.0 * s, 10.0 * s, true, arrows);
            let tall = letters::fit(v, 12.0, wide / s - 54.0);
            p.cut(bx + wide / 2.0, mid, tall, Side::Centre, v, PAPER);
            end = bx - 10.0 * s;
        }
    }
    if let Some((key, pad)) = &line.keys {
        let (at, to) = (x + 0.47 * w, x + 0.74 * w);
        if line.said {
            p.text(at, mid, 16.0, Side::Left, key, ink);
        } else if !key.is_empty() {
            let size = ((to - at) / s / (0.54 * key.chars().count() as f32 + 1.4)).min(15.5);
            let wide = (0.52 * size * key.chars().count() as f32 + 16.0) * s;
            p.slab(at, mid - 9.5 * s, wide, 19.0 * s, 4.0 * s, 0.0, if line.picked { INK } else { PAPER });
            p.text(at + wide / 2.0, mid, size, Side::Centre, key, if line.picked { PAPER } else { INK });
        }
        let size = ((end - to) / s / (0.52 * pad.chars().count().max(1) as f32)).min(16.0);
        p.text(to, mid, size, Side::Left, pad, ink);
        end = at - 10.0 * s;
    }
    let room = (end - left) / s;
    if line.said {
        let size = (room / (0.52 * line.label.chars().count().max(1) as f32)).min(17.0);
        p.text(left, mid, size, Side::Left, &line.label, ink);
    } else {
        let tall = if line.picked { 15.0 } else { 14.0 };
        p.cut(left, mid, letters::fit(&line.label, tall, room), Side::Left, &line.label, ink);
    }
}
