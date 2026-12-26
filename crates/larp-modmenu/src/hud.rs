//! LOCAL (VICE SOULS, 12/12/2026): what is seen of a character that fights by the runtime: his life, his ki by bars, his
//! stocks, his powered-up mode and its time, why something was refused, and the panel of his form's techniques while its
//! button is held (`crate::controls`). The game adapter says at each pass what the runtime has ([`set`]): the names, the costs
//! and whether a technique can be done are the runtime's own answer, nothing is written here a second time.
//!
//! [`shapes`] is the drawing: rounded boxes, button signs and letters, which the plugin puts on the picture (`vicesouls`'
//! `hud.rs`). A drawer without blending has [`boxes`]: the gauges alone in plain colours (`larp-gpu`'s `host/modmenu.rs`).
//! Nothing is drawn once the adapter says nothing any more (a loading, the skin off). The drawing is ours.

use crate::controls::{self, Part, Sign, Signs, Skin};
use crate::remote::{Tank, Technique, why};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gauges {
    /// 0 to 1.
    pub life: f32,
    pub tank: Tank,
    /// Nothing costs him anything: the sign of it, and the costs shown as not asked.
    pub free: bool,
}

/// The colours of [`boxes`], in the order of [`COLOURS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    Frame,
    Empty,
    Life,
    Low,
    Ki,
    /// Filling (the recharge), then the light of a full one.
    Filling,
    Power,
    Stock,
    Refused,
}
pub const COLOURS: [[u8; 3]; 9] = [[8, 10, 16], [44, 48, 60], [70, 214, 92], [236, 74, 52], [52, 150, 255], [150, 214, 255], [255, 208, 64], [255, 150, 40], [255, 64, 64]];

/// x, y, width, height, its colour: pixels of the picture.
pub type Box = (u32, u32, u32, u32, Colour);

/// What is said besides his gauges.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// His form as it is named.
    pub form: String,
    pub techniques: Vec<Technique>,
    /// How far the one he is locked on to is (metres).
    pub locked: Option<f32>,
    pub combo: u32,
    /// The runtime has not said his techniques for a while: these are the last known.
    pub old: bool,
    /// Seconds left of what a technique of his gives him: stronger, evading what hurts him.
    pub boost_s: f32,
    pub sense_s: f32,
    /// How he goes when it is not on foot (`FLYING`...); empty: on foot.
    pub state: String,
    /// What his moveset calls his energy, his stocks, his spare ones (empty: as ever).
    pub words: [String; 3],
}

/// The one he fights, as the runtime has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rival {
    pub name: String,
    /// In points: what is left of how much.
    pub life: f32,
    pub life_most: f32,
    pub tank: Tank,
    /// What it does when it is worth saying (GUARD, KI...), how far it is.
    pub state: String,
    pub metres: f32,
    /// His blows landed on it in a row and what they did; the same of its own on him.
    pub his: (u32, f32),
    pub its: (u32, f32),
    /// The fight is over: whether he won.
    pub won: Option<bool>,
    /// What its moveset calls its energy, its stocks, its spare ones (empty: as ever).
    pub words: [String; 3],
}

#[derive(Default)]
struct Shown {
    /// The one he fights, and when it was last told.
    rival: Option<(Rival, u64)>,
    clash: Option<(f32, u64)>,
    gauges: Gauges,
    seen: Seen,
    /// When the adapter last said it, when something was refused and what (ms of `controls::clock`, 0: never).
    at: u64,
    /// When it last came with his techniques.
    told: u64,
    refused: u64,
    line: String,
    /// The panel: how much of it is there (0 to 1), as of when; whether it last went; pictures drawn so far.
    panel: (f32, u64),
    going: bool,
    pictures: u64,
}
static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

fn shown<T>(f: impl FnOnce(&mut Shown) -> T) -> T {
    f(SHOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

pub fn set(gauges: Gauges, seen: Seen) {
    shown(|s| take(s, gauges, seen, controls::clock()));
}

/// A look that says no technique (a step that did not answer, a form between two) leaves the last ones: the panel held open
/// does not go and come back; past [`KEEPS_MS`] they are greyed ([`Seen::old`]). Another form's own are shown as soon as they
/// are known.
fn take(s: &mut Shown, gauges: Gauges, mut seen: Seen, now: u64) {
    if !seen.techniques.is_empty() {
        s.told = now;
    } else {
        seen.old = now.saturating_sub(s.told) >= KEEPS_MS;
        (seen.techniques, seen.form) = (std::mem::take(&mut s.seen.techniques), std::mem::take(&mut s.seen.form));
    }
    (s.gauges, s.seen, s.at) = (gauges, seen, now);
}

const KEEPS_MS: u64 = 1_000;

/// The one he fights, told at each pass (`None`: nobody).
pub fn set_rival(r: Option<Rival>) {
    shown(|s| s.rival = r.map(|r| (r, controls::clock())));
}

/// Two beams push each other: how far from him they meet, of the way to the other (`None`: no more).
pub fn set_clash(share: Option<f32>) {
    shown(|s| s.clash = share.map(|v| (v, controls::clock())));
}

/// The one he fights as last told.
pub fn rival_seen() -> Option<Rival> {
    shown(|s| s.rival.as_ref().map(|r| r.0.clone()))
}

/// Something he asked is not done: his ki gauge flashes when it is for want of ki, and `line` says why a moment.
pub fn refuse(line: &str) {
    shown(|s| (s.line, s.refused) = (line.to_owned(), controls::clock()));
}

/// A drawer of [`shapes`] is there: [`boxes`] has nothing more to say.
static DRAWN: AtomicBool = AtomicBool::new(false);

pub fn drawn_by_shapes() {
    DRAWN.store(true, Ordering::Relaxed);
}

/// Seen at `now`, unless `LARP_GOKU_HUD=0`.
fn on(s: &Shown, now: u64) -> bool {
    hud_wished()
        && crate::enabled()
        && !crate::is_open()
        && crate::features::goku_skin()
        && s.at != 0
        && now.saturating_sub(s.at) < KEEPS_MS
        && s.gauges.tank.energy_most > 0.0
}

pub fn wanted() -> bool {
    shown(|s| on(s, controls::clock())) || skin_seen().is_some()
}

/// GOJO or SUKUNA with his own techniques, on foot and unarmed: his panel and its few words, no gauge (nothing runs out).
fn skin_seen() -> Option<Skin> {
    (hud_wished() && controls::ready_lately(KEEPS_MS)).then(controls::skin).flatten()
}

fn hud_wished() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_GOKU_HUD").map_or(true, |v| v.trim() != "0"))
}

/// The gauges' boxes for a picture of `width` by `height`, back to front; none when [`shapes`] are drawn.
pub fn boxes(width: u32, height: u32) -> Vec<Box> {
    if DRAWN.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let now = controls::clock();
    shown(|s| if on(s, now) { laid(&s.gauges, (s.refused != 0).then(|| now.saturating_sub(s.refused)), now, width, height) } else { Vec::new() })
}

/// Where the panel stands (`[hud]` of his settings' file): its left side and its bottom as shares of the picture, above the
/// title's map; its size.
const PLACED: [(&str, f32, f32, f32); 3] = [("panel_left", 0.02, 0.0, 0.9), ("panel_bottom", 0.66, 0.2, 1.0), ("size", 1.0, 0.5, 2.0)];

fn place(i: usize) -> f32 {
    static AT: std::sync::OnceLock<[f32; 3]> = std::sync::OnceLock::new();
    AT.get_or_init(|| PLACED.map(|(name, first, least, most)| crate::prefs::hud(name, first, least, most)))[i]
}

pub(crate) fn placed() -> [(&'static str, f32); 3] {
    std::array::from_fn(|i| (PLACED[i].0, place(i)))
}

/// A colour and how much of it covers the picture.
pub type Ink = [u8; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Centre,
    Right,
}

/// A piece of the drawing, in pixels of the picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// x, y, width, height; its corners' radius; filled, or only a rim this thick.
    Box { at: [f32; 4], radius: f32, rim: f32, ink: Ink },
    /// The sign of a button, in this square, drawn this thick.
    Cross { at: [f32; 4], thick: f32, ink: Ink },
    Triangle { at: [f32; 4], thick: f32, ink: Ink },
    /// Letters `size` pixels high whose line has its middle at `y`, from `x`, about it or up to it.
    Text { x: f32, y: f32, size: u32, side: Side, text: String, ink: Ink },
}

const DARK: Ink = [10, 13, 22, 176];
const WHITE: Ink = [240, 244, 250, 255];
const GREY: Ink = [142, 150, 166, 255];
const KI: Ink = [64, 168, 255, 255];
const KI_LIGHT: Ink = [168, 224, 255, 255];
const KI_NONE: Ink = [255, 255, 255, 46];
const GOLD: Ink = [255, 206, 72, 255];
const STOCK: Ink = [255, 146, 44, 255];
const RED: Ink = [255, 92, 84, 255];
const GREEN: Ink = [92, 214, 112, 255];

/// The whole of his ki is five bars, as the source game shows it.
const BARS: f32 = 5.0;

/// What draws itself in a scale and an opacity.
struct Page {
    s: f32,
    fade: f32,
    out: Vec<Shape>,
}

impl Page {
    fn ink(&self, i: Ink) -> Ink {
        [i[0], i[1], i[2], (f32::from(i[3]) * self.fade) as u8]
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, ink: Ink) {
        if w > 0.0 && h > 0.0 {
            let ink = self.ink(ink);
            self.out.push(Shape::Box { at: [x, y, w, h], radius: radius.min(w / 2.0).min(h / 2.0), rim: 0.0, ink });
        }
    }
    fn rim(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, rim: f32, ink: Ink) {
        let ink = self.ink(ink);
        self.out.push(Shape::Box { at: [x, y, w, h], radius, rim, ink });
    }
    fn text(&mut self, x: f32, y: f32, size: f32, side: Side, text: &str, ink: Ink) {
        let ink = self.ink(ink);
        self.out.push(Shape::Text { x, y, size: ((size * self.s).round() as u32).max(8), side, text: text.to_owned(), ink });
    }

    /// A command's sign with its middle at `y`, from `x`; where it ends.
    fn sign(&mut self, x: f32, y: f32, sign: &Sign, dim: bool) -> f32 {
        let s = self.s;
        let d = 24.0 * s;
        let top = y - d / 2.0;
        let tint = |c: [u8; 3]| [c[0], c[1], c[2], if dim { 110 } else { 255 }];
        let inner = [x + 6.5 * s, top + 6.5 * s, d - 13.0 * s, d - 13.0 * s];
        match sign {
            Sign::Word(w) => {
                let wide = 10.5 * w.chars().count() as f32 * s;
                self.text(x + wide / 2.0, y, 14.0, Side::Centre, w, GREY);
                return x + wide;
            }
            Sign::Key(k) => {
                let w = (14.0 + 9.0 * k.chars().count() as f32).max(24.0) * s;
                self.rect(x, top + 1.0 * s, w, d - 2.0 * s, 5.0 * s, tint([222, 228, 238]));
                self.text(x + w / 2.0, y, 15.0, Side::Centre, k, [16, 20, 30, if dim { 150 } else { 255 }]);
                return x + w;
            }
            Sign::Letter(c) => {
                let colour = match c {
                    'A' => [96, 190, 76],
                    'B' => [222, 70, 62],
                    'X' => [56, 126, 226],
                    _ => [240, 186, 40],
                };
                self.rect(x, top, d, d, d / 2.0, tint(colour));
                self.text(x + d / 2.0, y, 16.0, Side::Centre, &c.to_string(), [255, 255, 255, if dim { 160 } else { 255 }]);
            }
            shape => {
                self.rect(x, top, d, d, d / 2.0, [30, 35, 48, if dim { 140 } else { 235 }]);
                let thick = 2.2 * s;
                match shape {
                    Sign::Cross => {
                        let ink = self.ink(tint([136, 170, 238]));
                        self.out.push(Shape::Cross { at: inner, thick, ink });
                    }
                    Sign::Triangle => {
                        let ink = self.ink(tint([84, 212, 176]));
                        self.out.push(Shape::Triangle { at: [inner[0] - s, inner[1] - 1.5 * s, inner[2] + 2.0 * s, inner[3] + 1.5 * s], thick, ink });
                    }
                    Sign::Circle => self.rim(inner[0] - 0.5 * s, inner[1] - 0.5 * s, inner[2] + s, inner[3] + s, (inner[2] + s) / 2.0, thick, tint([240, 98, 92])),
                    _ => self.rim(inner[0], inner[1], inner[2], inner[3], 1.0 * s, thick, tint([232, 140, 206])),
                }
            }
        }
        x + d
    }

    /// Without end: two rings side by side, its left at `x`.
    fn endless(&mut self, x: f32, y: f32, high: f32, ink: Ink) -> f32 {
        let (d, thick) = (high * self.s, (high * 0.19 * self.s).max(1.5));
        self.rim(x, y - d / 2.0, d, d, d / 2.0, thick, ink);
        self.rim(x + d - thick, y - d / 2.0, d, d, d / 2.0, thick, ink);
        x + 2.0 * d - thick
    }

    /// Several signs, a plus between them; where they end.
    fn signs(&mut self, x: f32, y: f32, signs: &[Sign], dim: bool) -> f32 {
        let mut x = x;
        for (i, sign) in signs.iter().enumerate() {
            let word = |s: &Sign| matches!(s, Sign::Word(_));
            if i > 0 && (word(sign) || word(&signs[i - 1])) {
                x += 6.0 * self.s;
            } else if i > 0 {
                self.text(x + 6.0 * self.s, y, 14.0, Side::Centre, "+", GREY);
                x += 12.0 * self.s;
            }
            x = self.sign(x, y, sign, dim);
        }
        x
    }
}

/// The panel's width, its lines' heights: a technique, its head, a part's title, another command, the last line.
const PANEL_W: f32 = 520.0;
const ROW: f32 = 40.0;
const HEAD: f32 = 34.0;
const TITLE: f32 = 22.0;
const LINE: f32 = 24.0;
const TIP: f32 = 26.0;

/// How high `parts` are, two commands to a line.
fn parts_high(parts: &[Part]) -> f32 {
    parts.iter().map(|p| TITLE + LINE * p.1.len().div_ceil(2) as f32).sum()
}

/// The other commands: each part's title, then two to a line, down the first column then the second.
fn parts_drawn(page: &mut Page, parts: &[Part], x: f32, mut y: f32, w: f32) {
    let s = page.s;
    for (title, commands) in parts {
        page.text(x + 16.0 * s, y + TITLE * 0.55 * s, 12.0, Side::Left, title, KI_LIGHT);
        let from = x + (28.0 + 8.6 * title.chars().count() as f32) * s;
        page.rect(from, y + TITLE * 0.55 * s - 0.5 * s, x + w - 14.0 * s - from, s.max(1.0), 0.0, KI_NONE);
        y += TITLE * s;
        let lines = commands.len().div_ceil(2);
        let half = (w - 32.0 * s) / 2.0;
        for (i, c) in commands.iter().enumerate() {
            let (left, at) = (x + 16.0 * s + (i / lines) as f32 * half, y + LINE * s * ((i % lines) as f32 + 0.5));
            // Smaller signs than the techniques': a command is a line of small letters.
            page.s = s * 0.76;
            let end = page.signs(left, at, &c.signs, false) + 9.0 * s;
            page.s = s;
            let state = if c.on.is_some() { 32.0 * s } else { 0.0 };
            let room = (left + half - 8.0 * s - end - state) / s;
            let size = (room / (0.76 * c.name.chars().count().max(1) as f32)).clamp(8.0, 13.5);
            page.text(end, at, size, Side::Left, &c.name, WHITE);
            if let Some(on) = c.on {
                page.text(left + half - 10.0 * s, at, 12.0, Side::Right, if on { "ON" } else { "OFF" }, if on { GREEN } else { GREY });
            }
        }
        y += LINE * s * lines as f32;
    }
}

/// Something worth knowing, on the panel's last line.
fn tip(page: &mut Page, said: &str, x: f32, bottom: f32) {
    let size = ((PANEL_W - 32.0) / (0.76 * said.chars().count() as f32)).min(12.0);
    page.text(x + 16.0 * page.s, bottom - TIP / 2.0 * page.s, size, Side::Left, said, GREY);
}

/// The few words where the panel stands once its button is held: white, small, over a shadow.
fn hint(page: &mut Page, signs: Signs, (width, height): (f32, f32)) {
    let s = page.s;
    let Sign::Key(key) = controls::layer_sign(signs) else { return };
    if key == "-" {
        return;
    }
    let (x, y) = (place(0) * width + 4.0 * s, (place(1) * height - 12.0 * s).max(12.0 * s));
    let said = format!("HOLD {key} FOR MENU");
    let off = (1.2 * s).max(1.0);
    page.text(x + off, y + off, 15.0, Side::Left, &said, [0, 0, 0, 210]);
    page.text(x, y, 15.0, Side::Left, &said, WHITE);
}

/// GOJO's panel, SUKUNA's: his name, what each button does; nothing runs out, so no price and no gauge.
fn skin_panel(page: &mut Page, skin: Skin, parts: &[Part], (width, height): (f32, f32)) {
    let high = HEAD + parts_high(parts) + TIP;
    page.s = page.s.min(0.96 * height / high).min(0.96 * width / PANEL_W);
    let s = page.s;
    let (w, h) = (PANEL_W * s, high * s);
    let x = (place(0) * width).min(width - w).max(0.0) - 14.0 * s * (1.0 - page.fade);
    let top = (place(1) * height - h).clamp(0.0, (height - h).max(0.0));
    let (name, ink, said) = match skin {
        Skin::Gojo => ("GOJO SATORU", KI, "INFINITY STOPS WHAT COMES AT HIM"),
        Skin::Sukuna => ("RYOMEN SUKUNA", RED, "A DOMAIN ASKED AGAIN CLOSES.  WHEEL, 4 TURNS : WORLD CUT"),
    };
    page.rect(x, top, w, h, 10.0 * s, DARK);
    page.rect(x, top + 8.0 * s, 3.0 * s, h - 16.0 * s, 1.5 * s, ink);
    page.text(x + 16.0 * s, top + HEAD / 2.0 * s, 18.0, Side::Left, name, WHITE);
    parts_drawn(page, parts, x, top + HEAD * s, w);
    tip(page, said, x, top + h);
}

/// The panel: the form, its techniques by what asks for them, then everything else he can do.
#[allow(clippy::too_many_arguments)]
fn panel(page: &mut Page, seen: &Seen, tank: &Tank, free: bool, signs: Signs, parts: &[Part], (width, height): (f32, f32)) {
    let high = HEAD + ROW * seen.techniques.len() as f32 + parts_high(parts) + TIP;
    page.s = page.s.min(0.96 * height / high).min(0.96 * width / PANEL_W);
    let s = page.s;
    let (w, row, head, pad) = (PANEL_W * s, ROW * s, HEAD * s, 12.0 * s);
    let h = high * s;
    // He slides in by a little from the side.
    let x = (place(0) * width).min(width - w).max(0.0) - 14.0 * s * (1.0 - page.fade);
    let top = (place(1) * height - h).clamp(0.0, (height - h).max(0.0));
    page.rect(x, top, w, h, 10.0 * s, DARK);
    page.rect(x, top + 8.0 * s, 3.0 * s, h - 16.0 * s, 1.5 * s, if tank.powered { GOLD } else { KI });
    let y = top + head / 2.0 + 1.0 * s;
    page.text(x + pad + 4.0 * s, y, 18.0, Side::Left, &seen.form, if tank.powered { GOLD } else { WHITE });
    if free {
        let left = x + pad + (14.0 + 11.5 * seen.form.chars().count() as f32) * s;
        let right = page.endless(left, y, 11.0, KI_LIGHT);
        page.text(right + 6.0 * s, y, 13.0, Side::Left, "NO COST", KI_LIGHT);
    }
    if signs != Signs::Keyboard {
        page.text(x + w - pad - 34.0 * s, y, 13.0, Side::Right, "HOLD", GREY);
        page.sign(x + w - pad - 30.0 * s, y, &controls::layer_sign(signs), false);
    }
    for (i, t) in seen.techniques.iter().enumerate() {
        let y0 = top + head + row * i as f32;
        let y = y0 + row / 2.0;
        // What passes by itself in an instant does not grey the line.
        let refused = t.why & !why::BUSY != 0;
        let off = refused || seen.old;
        let ultimate = t.kind == "ultimate";
        let fill = if t.running { [64, 168, 255, 84] } else if ultimate && !off { [255, 206, 72, 40] } else { [255, 255, 255, 14] };
        page.rect(x + 8.0 * s, y0 + 2.0 * s, w - 16.0 * s, row - 4.0 * s, 6.0 * s, fill);
        page.signs(x + pad + 4.0 * s, y, &controls::slot_signs(t.slot, signs), off);
        let left = x + 106.0 * s;
        let name = if off { GREY } else if ultimate { GOLD } else { WHITE };
        // What it costs: its bars of ki, its stocks; what it needs besides.
        let mut right = x + w - pad - 4.0 * s;
        let costs = right;
        if t.energy > 0.0 && tank.energy_most > 0.0 {
            let one = tank.energy_most / BARS;
            let n = (t.energy / one).ceil().min(BARS) as u32;
            for k in (0..n).rev() {
                right -= 9.0 * s;
                let has = free || tank.energy + 0.5 >= one * (k + 1) as f32;
                page.rect(right, y - 8.0 * s, 7.0 * s, 16.0 * s, 2.0 * s, if has { KI } else { KI_NONE });
            }
            right -= 5.0 * s;
        }
        if t.stocks > 0.0 {
            for k in (0..t.stocks.ceil().min(9.0) as u32).rev() {
                right -= 15.0 * s;
                let has = free || tank.stocks + 0.001 >= (k + 1) as f32;
                page.rect(right, y - 6.5 * s, 13.0 * s, 13.0 * s, 3.0 * s, if has { STOCK } else { KI_NONE });
            }
            right -= 5.0 * s;
        }
        if t.powered {
            let wide = 34.0 * s;
            right -= wide;
            let ink = if tank.powered || free { GOLD } else { GREY };
            page.rim(right, y - 8.5 * s, wide, 17.0 * s, 4.0 * s, 1.5 * s, ink);
            page.text(right + wide / 2.0, y, 12.0, Side::Centre, "MAX", ink);
            right -= 5.0 * s;
        }
        // Its price is there, struck out: nothing of it is taken.
        if free && right < costs {
            page.rect(right + 3.0 * s, y - 1.2 * s, costs - right - 1.0 * s, 2.4 * s, 1.2 * s, WHITE);
        }
        if t.target {
            // Somebody is needed: a small sight.
            right -= 15.0 * s;
            let ink = if t.why & (why::TARGET | why::FAR) == 0 { WHITE } else { RED };
            page.rim(right, y - 7.0 * s, 14.0 * s, 14.0 * s, 7.0 * s, 1.5 * s, ink);
            page.rect(right + 5.5 * s, y - 1.5 * s, 3.0 * s, 3.0 * s, 1.5 * s, ink);
        }
        // Its name in what room is left: a long one is written smaller.
        let room = (right - left) / s - 8.0;
        let size = (room / (0.76 * t.name.chars().count().max(1) as f32)).clamp(11.0, if off { 17.0 } else { 18.0 });
        page.text(left, if refused { y - 8.0 * s } else { y }, size, Side::Left, &t.name.to_uppercase(), name);
        if refused {
            page.text(left, y + 10.0 * s, 13.0, Side::Left, why::said(t.why), RED);
        }
    }
    parts_drawn(page, parts, x, top + head + row * seen.techniques.len() as f32, w);
    let stand = crate::fighters::of(crate::features::goku_form()).stand.is_some();
    tip(page, if stand { "GUARD JUST AS A BLOW LANDS : THE STAND PUSHES IT BACK" } else { "GUARD JUST BEFORE A BLOW : HE AVOIDS IT" }, x, top + h);
}

/// What the fighter worn can do besides his slots' techniques.
fn fighter_parts(seen: &Seen, signs: Signs) -> Vec<Part> {
    use crate::features::{self, FunAction};
    let him = crate::fighters::of(features::goku_form());
    // Those of GOKU's own are nobody else's: the others have theirs in the slots.
    let has = |f: FunAction| him.first == 0 || features::commanded(f).is_none() && (!him.costumes() || f == FunAction::GokuFlight && crate::forms::can(features::goku_form()).flight);
    // Who has no form to turn into has techniques there.
    let transforms = !him.costumes() && !seen.techniques.iter().any(|t| t.slot >= controls::SECRET_1);
    controls::fighter_parts(signs, transforms, !him.costumes(), features::goku_flying(), has)
}

/// His gauges, low in the middle: the title keeps its map and its weapons to the sides.
fn gauges(page: &mut Page, g: &Gauges, seen: &Seen, refused: Option<u64>, clock: u64, (width, height): (f32, f32)) {
    let s = page.s;
    let t = &g.tank;
    let w = 460.0 * s;
    let (x, y) = ((width - w) / 2.0, height - 92.0 * s);
    let share = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let blink = clock / 120 % 2 == 0;
    page.rect(x - 10.0 * s, y - 8.0 * s, w + 20.0 * s, 62.0 * s, 9.0 * s, [10, 13, 22, 132]);
    // Life.
    page.rect(x, y, w, 7.0 * s, 3.5 * s, KI_NONE);
    page.rect(x, y, w * share(g.life), 7.0 * s, 3.5 * s, if g.life < 0.25 { RED } else { GREEN });
    // Ki, bar by bar.
    let lacks = refused.is_some_and(|ms| ms < 600 && ms / 100 % 2 == 0);
    let gap = 4.0 * s;
    let bar = (w - gap * (BARS - 1.0)) / BARS;
    let has = if g.free { BARS } else { share(t.energy / t.energy_most) * BARS };
    for i in 0..BARS as u32 {
        let (at, part) = (x + i as f32 * (bar + gap), (has - i as f32).clamp(0.0, 1.0));
        page.rect(at, y + 12.0 * s, bar, 13.0 * s, 3.0 * s, if lacks { [255, 92, 84, 190] } else { KI_NONE });
        let full = part >= 0.999;
        let ink = if t.powered { if blink { GOLD } else { [255, 236, 170, 255] } } else if t.recharging && blink { KI_LIGHT } else if full { KI } else { [64, 168, 255, 150] };
        page.rect(at, y + 12.0 * s, bar * part, 13.0 * s, 3.0 * s, ink);
    }
    // Under it: his stocks, another thing than the bars; his powered-up mode, filling or running out.
    let y2 = y + 41.0 * s;
    let side = 13.0 * s;
    let most = (t.stocks_most as u32).min(12);
    for i in 0..most {
        let at = x + i as f32 * (side + 5.0 * s);
        page.rect(at, y2 - side / 2.0, side, side, 3.0 * s, KI_NONE);
        let part = if g.free { 1.0 } else { (t.stocks - i as f32).clamp(0.0, 1.0) };
        page.rect(at, y2 - side / 2.0, side * part, side, 3.0 * s, if part >= 0.999 { STOCK } else { [255, 146, 44, 120] });
    }
    // After them those of another kind (substitutions), round, with their word; the strength of his guard under the bars.
    let after = x + most as f32 * (side + 5.0 * s) + if most > 0 { 10.0 * s } else { 0.0 };
    let spares = (t.spares_most as u32).min(8);
    for i in 0..spares {
        let at = after + i as f32 * (side + 5.0 * s);
        page.rect(at, y2 - side / 2.0, side, side, side / 2.0, KI_NONE);
        let part = if g.free { 1.0 } else { (t.spares - i as f32).clamp(0.0, 1.0) };
        page.rect(at, y2 - side / 2.0 + side * (1.0 - part), side, side * part, side / 2.0 * part, if part >= 0.999 { WHITE } else { GREY });
    }
    if t.guard_most > 0.0 && t.guard < t.guard_most {
        let left = share(t.guard / t.guard_most);
        page.rect(x, y + 28.0 * s, w, 3.0 * s, 1.5 * s, KI_NONE);
        page.rect(x, y + 28.0 * s, w * left, 3.0 * s, 1.5 * s, if left < 0.3 { RED } else { WHITE });
    }
    // Who has no such mode has no gauge of it.
    let pw = if t.plain { 0.0 } else { 150.0 * s };
    let px = x + w - pw;
    if !t.plain {
        page.rect(px, y2 - 2.5 * s, pw, 5.0 * s, 2.5 * s, KI_NONE);
        page.rect(px, y2 - 2.5 * s, pw * share(t.power), 5.0 * s, 2.5 * s, GOLD);
    }
    let said = if t.powered { format!("MAX POWER {:.0}", t.power_s.ceil()) } else if t.recharging { gauge_name(&seen.words).to_owned() } else { String::new() };
    page.text(px - 8.0 * s, y2, 14.0, Side::Right, &said, if t.powered { GOLD } else { KI_LIGHT });
    if g.free {
        page.endless(x + w + 18.0 * s, y + 18.5 * s, 14.0, KI_LIGHT);
    }
    // Over it: the one he is locked on to, his ultimate when it can be done.
    let y3 = y - 19.0 * s;
    if let Some(metres) = seen.locked {
        page.text(x, y3, 14.0, Side::Left, &format!("LOCKED ON  {metres:.0} M"), RED);
    }
    if !seen.state.is_empty() {
        page.text(x, if seen.locked.is_some() { y3 - 20.0 * s } else { y3 }, 14.0, Side::Left, &seen.state, KI_LIGHT);
    }
    let mut y4 = y3 - 20.0 * s;
    for (left, what) in [(seen.boost_s, "POWER UP"), (seen.sense_s, "WILD SENSE")] {
        if left > 0.0 {
            // What waits until it serves has no count to show.
            let said = if left > 99.0 { format!("{what} READY") } else { format!("{what} {:.0}", left.ceil()) };
            page.text(x + w, y4, 14.0, Side::Right, &said, GREEN);
            y4 -= 20.0 * s;
        }
    }
    if seen.combo > 1 {
        page.text(x + w / 2.0, y3, 16.0, Side::Centre, &format!("{} HITS", seen.combo), WHITE);
    }
    if seen.techniques.iter().any(|t| t.kind == "ultimate" && t.why & !why::BUSY == 0) {
        page.text(x + w, y3, 14.0, Side::Right, "ULTIMATE READY", GOLD);
    }
}

/// What his gauge is called.
pub fn gauge_name(words: &[String; 3]) -> &str {
    if words[0].is_empty() { "KI" } else { &words[0] }
}

/// What a refusal says, in the words of his own moveset.
pub fn in_words(line: &str, words: &[String; 3]) -> String {
    let line = if words[0].is_empty() { line.to_owned() } else { line.split(' ').map(|w| if w == "KI" { &words[0] } else { w }).collect::<Vec<_>>().join(" ") };
    if words[2].is_empty() { line } else { line.replace("NO STOCK LEFT", &format!("NO {} LEFT", words[2])) }
}

/// How long why something was refused is said, and how long the panel takes to come or go (ms).
const SAID_MS: u64 = 1_800;
const PANEL_MS: f32 = 110.0;

/// How much of the panel is there `ms` after `was` of it: toward the whole or nothing, and no further. (Until lot 8 a panel
/// there whole lost a third of itself at one picture and had it back at the next: "le panneau L2 clignote".)
fn faded(was: f32, shown: bool, ms: u64) -> f32 {
    let step = ms as f32 / PANEL_MS;
    if shown { (was + step).min(1.0) } else { (was - step).max(0.0) }
}

/// For the log: the panel begins to come or to go, at which picture, and why.
fn told(st: &Shown, asked: bool, known: bool, now: u64) {
    static TIMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if TIMES.fetch_add(1, Ordering::Relaxed) < 400 {
        let why = if !asked { "its button let go" } else if !known { "no technique known" } else { "its button held" };
        tracing::info!(goes = st.going, why, picture = st.pictures, told_ms_ago = now.saturating_sub(st.told), mode = controls::PANEL.name(), "mod menu: the techniques' panel");
    }
}

/// The drawing for a picture of `width` by `height`, back to front; empty when nothing is to be seen.
pub fn shapes(width: u32, height: u32) -> Vec<Shape> {
    let now = controls::clock();
    shown(|st| {
        if let Some(skin) = skin_seen() {
            let (was, asked) = (st.panel.0, controls::panel_shown());
            st.panel = (faded(was, asked, now.saturating_sub(st.panel.1)), now);
            (st.pictures, st.told) = (st.pictures + 1, now);
            if st.panel.0 != was && (st.panel.0 < was) != st.going {
                st.going = st.panel.0 < was;
                told(st, asked, true, now);
            }
            return skin_drawing(skin, st.panel.0, controls::signs(), hinted(), width, height);
        }
        if !on(st, now) {
            return Vec::new();
        }
        let (asked, known) = (controls::panel_shown(), !st.seen.techniques.is_empty());
        let was = st.panel.0;
        st.panel = (faded(was, asked && known, now.saturating_sub(st.panel.1)), now);
        st.pictures += 1;
        if st.panel.0 != was && (st.panel.0 < was) != st.going {
            st.going = st.panel.0 < was;
            told(st, asked, known, now);
        }
        let mut all = drawing(&st.gauges, &st.seen, (st.refused != 0).then(|| (now.saturating_sub(st.refused), st.line.as_str())), st.panel.0, controls::signs(), hinted(), now, width, height);
        if let Some((r, _)) = st.rival.as_ref().filter(|r| now.saturating_sub(r.1) < KEEPS_MS) {
            all.extend(rival(r, now, width, height));
        }
        if let Some((share, _)) = st.clash.filter(|c| now.saturating_sub(c.1) < KEEPS_MS) {
            all.extend(clash(share, now, width, height));
        }
        all
    })
}

/// How much life a bar is, as the first game shows it: what is left of the one under way, the whole ones as squares.
const LIFE_BAR: f32 = 10_000.0;

/// The duel of beams: his part of the way and the other's, what to do.
fn clash(share: f32, clock: u64, width: u32, height: u32) -> Vec<Shape> {
    let (w0, h0) = (width as f32, height as f32);
    let s = (h0 / 1080.0).min(w0 / 1100.0).max(0.3) * place(2);
    let mut page = Page { s, fade: 1.0, out: Vec::new() };
    let (w, h) = (560.0 * s, 16.0 * s);
    let (x, y) = ((w0 - w) / 2.0, h0 * 0.74);
    let part = w * if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.5 };
    page.rect(x - 12.0 * s, y - 34.0 * s, w + 24.0 * s, h + 46.0 * s, 9.0 * s, DARK);
    page.text(w0 / 2.0, y - 17.0 * s, 18.0, Side::Centre, "PUSH!  PRESS THE BUTTONS OR TURN THE STICK", if clock / 160 % 2 == 0 { GOLD } else { WHITE });
    page.rect(x, y, w, h, 5.0 * s, RED);
    page.rect(x, y, part, h, 5.0 * s, KI_LIGHT);
    page.rect(x + part - 4.0 * s, y - 5.0 * s, 8.0 * s, h + 10.0 * s, 3.0 * s, WHITE);
    page.out
}

/// The gauges of the one he fights, high in the middle, and the end of the fight.
fn rival(r: &Rival, clock: u64, width: u32, height: u32) -> Vec<Shape> {
    let (w0, h0) = (width as f32, height as f32);
    let s = (h0 / 1080.0).min(w0 / 1100.0).max(0.3) * place(2);
    let mut page = Page { s, fade: 1.0, out: Vec::new() };
    let w = 520.0 * s;
    let (x, y) = ((w0 - w) / 2.0, 46.0 * s);
    page.rect(x - 12.0 * s, y - 30.0 * s, w + 24.0 * s, 84.0 * s, 9.0 * s, [10, 13, 22, 150]);
    page.text(x, y - 15.0 * s, 17.0, Side::Left, &r.name, if r.tank.powered { GOLD } else { WHITE });
    page.text(x + w, y - 15.0 * s, 14.0, Side::Right, &format!("{:.0} M{}{}", r.metres, if r.state.is_empty() { "" } else { "  " }, r.state), KI_LIGHT);
    // Its life: the bar under way over the colour of the one behind it, then how many whole ones are left.
    let left = if r.life.is_finite() { r.life.max(0.0) } else { 0.0 };
    let whole = (left / LIFE_BAR).ceil().max(1.0) as u32 - 1;
    let part = (left - whole as f32 * LIFE_BAR) / LIFE_BAR.min(r.life_most.max(1.0));
    const SHADES: [Ink; 4] = [[236, 74, 52, 255], [255, 176, 48, 255], [92, 214, 112, 255], [64, 168, 255, 255]];
    let shade = |k: u32| SHADES[(k as usize).min(3)];
    page.rect(x, y, w, 12.0 * s, 4.0 * s, if whole > 0 { let c = shade(whole - 1); [c[0] / 2, c[1] / 2, c[2] / 2, 255] } else { KI_NONE });
    page.rect(x, y, w * part.clamp(0.0, 1.0), 12.0 * s, 4.0 * s, shade(whole));
    for k in 0..whole.min(11) {
        page.rect(x + k as f32 * 13.0 * s, y + 17.0 * s, 10.0 * s, 6.0 * s, 2.0 * s, shade(k));
    }
    page.text(x + w, y + 20.0 * s, 12.0, Side::Right, &format!("{left:.0}"), GREY);
    // Its ki by bars, its stocks, its powered-up mode.
    let t = &r.tank;
    let (y2, gap) = (y + 33.0 * s, 3.0 * s);
    let bar = (w * 0.6 - gap * (BARS - 1.0)) / BARS;
    let has = if t.energy_most > 0.0 { (t.energy / t.energy_most).clamp(0.0, 1.0) * BARS } else { 0.0 };
    for i in 0..BARS as u32 {
        let (at, part) = (x + i as f32 * (bar + gap), (has - i as f32).clamp(0.0, 1.0));
        page.rect(at, y2, bar, 8.0 * s, 2.0 * s, KI_NONE);
        page.rect(at, y2, bar * part, 8.0 * s, 2.0 * s, if t.powered { GOLD } else if t.recharging && clock / 120 % 2 == 0 { KI_LIGHT } else { KI });
    }
    let side = 9.0 * s;
    for i in 0..(t.stocks_most as u32).min(12) {
        let at = x + w * 0.6 + 14.0 * s + i as f32 * (side + 3.5 * s);
        page.rect(at, y2 - 0.5 * s, side, side, 2.0 * s, KI_NONE);
        page.rect(at, y2 - 0.5 * s, side * (t.stocks - i as f32).clamp(0.0, 1.0), side, 2.0 * s, STOCK);
    }
    let y3 = y + 68.0 * s;
    if r.his.0 > 1 {
        page.text(x, y3, 17.0, Side::Left, &format!("{} HITS  {:.0}", r.his.0, r.his.1), GOLD);
    }
    if r.its.0 > 1 {
        page.text(x + w, y3, 17.0, Side::Right, &format!("{} HITS  {:.0}", r.its.0, r.its.1), RED);
    }
    if let Some(won) = r.won {
        let (line, ink) = if won { ("YOU WIN", GOLD) } else { ("YOU LOSE", RED) };
        page.rect(w0 / 2.0 - 150.0 * s, h0 * 0.36 - 34.0 * s, 300.0 * s, 68.0 * s, 10.0 * s, DARK);
        page.text(w0 / 2.0, h0 * 0.36, 40.0, Side::Centre, line, ink);
    }
    page.out
}

/// Whether the few words are to be seen: the panel comes when held, and can be asked for now.
fn hinted() -> bool {
    controls::HINT.get() == 0 && controls::PANEL.get() == 0 && controls::ready_lately(KEEPS_MS)
}

/// The picture's scale: by its height, and no wider than a narrow one has room for.
fn scale(width: u32, height: u32) -> f32 {
    (height as f32 / 1080.0).min(width as f32 / 1100.0).max(0.3) * place(2)
}

fn skin_drawing(skin: Skin, open: f32, signs: Signs, hinted: bool, width: u32, height: u32) -> Vec<Shape> {
    let size = (width as f32, height as f32);
    let mut page = Page { s: scale(width, height), fade: 1.0 - open, out: Vec::new() };
    if hinted && open < 1.0 {
        hint(&mut page, signs, size);
    }
    if open > 0.0 {
        page.fade = open;
        skin_panel(&mut page, skin, &controls::skin_parts(signs, skin), size);
    }
    page.out
}

#[allow(clippy::too_many_arguments)]
fn drawing(g: &Gauges, seen: &Seen, refused: Option<(u64, &str)>, open: f32, signs: Signs, hinted: bool, clock: u64, width: u32, height: u32) -> Vec<Shape> {
    let size = (width as f32, height as f32);
    let s = scale(width, height);
    let mut page = Page { s, fade: 1.0, out: Vec::new() };
    gauges(&mut page, g, seen, refused.filter(|r| r.1.contains(gauge_name(&seen.words))).map(|r| r.0), clock, size);
    if let Some((ms, line)) = refused.filter(|r| r.0 < SAID_MS && !r.1.is_empty()) {
        page.fade = ((SAID_MS - ms) as f32 / 400.0).min(1.0);
        let y = size.1 - 178.0 * s;
        let w = (10.5 * line.len() as f32 + 34.0) * s;
        page.rect((size.0 - w) / 2.0, y - 14.0 * s, w, 28.0 * s, 8.0 * s, DARK);
        page.text(size.0 / 2.0, y, 17.0, Side::Centre, line, RED);
    }
    if hinted && open < 1.0 {
        page.fade = 1.0 - open;
        hint(&mut page, signs, size);
    }
    if open > 0.0 {
        page.fade = open;
        panel(&mut page, seen, &g.tank, g.free, signs, &fighter_parts(seen, signs), size);
    }
    page.out
}

fn laid(g: &Gauges, refused: Option<u64>, clock: u64, width: u32, height: u32) -> Vec<Box> {
    let u = (height / 360).max(1);
    let (w, thick, rim) = (150 * u, 4 * u, u);
    // Low in the middle: the title keeps its map and its weapons to the sides.
    let Some(x) = width.checked_sub(w + 2 * rim).map(|r| r / 2) else { return Vec::new() };
    let Some(top) = height.checked_sub(34 * u) else { return Vec::new() };
    let mut out = Vec::new();
    let mut bar = |y: u32, thick: u32, share: f32, full: Colour, empty: Colour| {
        out.push((x - rim.min(x), y, w + 2 * rim, thick + 2 * rim, Colour::Frame));
        out.push((x, y + rim, w, thick, empty));
        let filled = (w as f32 * if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 }) as u32;
        if filled > 0 {
            out.push((x, y + rim, filled, thick, full));
        }
    };
    let t = &g.tank;
    let blink = clock / 120 % 2 == 0;
    bar(top, thick, g.life, if g.life < 0.25 { Colour::Low } else { Colour::Life }, Colour::Empty);
    let ki = if t.powered { if blink { Colour::Power } else { Colour::Filling } } else if t.recharging && blink { Colour::Filling } else { Colour::Ki };
    let empty = if refused.is_some_and(|ms| ms < 600 && ms / 100 % 2 == 0) { Colour::Refused } else { Colour::Empty };
    bar(top + thick + 3 * rim, thick, if g.free { 1.0 } else { t.energy / t.energy_most }, ki, empty);
    if !t.plain {
        bar(top + 2 * (thick + 3 * rim), 2 * u, t.power, Colour::Power, Colour::Empty);
    }
    // His stocks: a square each, the next one filling.
    let (side, most) = (5 * u, (t.stocks_most as u32).min(12));
    let y = top + 2 * (thick + 3 * rim) + 2 * u + 3 * rim;
    for i in 0..most {
        let x = x + i * (side + 2 * u);
        out.push((x, y, side, side, Colour::Frame));
        let share = (t.stocks - i as f32).clamp(0.0, 1.0);
        let inner = side - 2 * rim.min(side / 3);
        let filled = (inner as f32 * share) as u32;
        out.push((x + rim, y + rim, inner, inner, Colour::Empty));
        if filled > 0 {
            out.push((x + rim, y + rim, filled, inner, if share >= 1.0 { Colour::Stock } else { Colour::Ki }));
        }
    }
    out.retain(|b| b.2 > 0 && b.3 > 0 && b.0 + b.2 <= width && b.1 + b.3 <= height);
    out
}

/// The drawing with a form's techniques in every state there is, for a look at it off the game (`signs`: `xbox`,
/// `keyboard`, else a PlayStation pad's; `free`: his ki without end).
pub fn sample(width: u32, height: u32, signs: Option<&str>, free: bool) -> Vec<Shape> {
    sample_of(width, height, signs, free, None, 1.0)
}

/// The same with the form `name` and the techniques of a moveset's text (`moves/<form>.toml`).
pub fn sample_of(width: u32, height: u32, signs: Option<&str>, free: bool, of: Option<(&str, &str)>, open: f32) -> Vec<Shape> {
    let t = |slot, name: &str, kind: &str, energy, stocks, powered, target, why| Technique { slot, name: name.into(), kind: kind.into(), energy, stocks, powered, target, running: false, why };
    let mut seen = Seen {
        form: "SUPER SAIYAN 2".into(),
        techniques: vec![
            t(0, "Kamehameha", "special", 60.0, 0.0, false, false, 0),
            t(1, "Meteor Crash", "special", 80.0, 0.0, false, true, why::TARGET),
            t(2, "Super Kamehameha", "ultimate", 80.0, 0.0, true, false, why::POWER),
            t(3, "Instantaneous Transmission", "support", 0.0, 2.0, false, true, 0),
            t(4, "Full Power", "support", 0.0, 3.0, false, false, why::STOCKS),
        ],
        locked: Some(12.4),
        combo: 4,
        boost_s: 17.2,
        sense_s: 580.0,
        state: "FLYING  24 M".into(),
        old: false,
        words: Default::default(),
    };
    let mut note = (50, "METEOR CRASH : NO TARGET");
    if let Some((name, moves)) = of {
        let table: toml::Table = moves.parse().expect("a moveset");
        let of = |t: &toml::Value, k: &str| t.get(k).and_then(|v| v.as_integer().map(|i| i as f32).or(v.as_float().map(|f| f as f32))).unwrap_or(0.0);
        let says = |t: &toml::Value, k: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
        seen.form = name.into();
        // Costs are in the file's own units: a thousand a point shown.
        seen.techniques = table["technique"].as_array().expect("techniques").iter().map(|x| t(of(x, "slot") as u32, &says(x, "name"), &says(x, "kind"), of(x, "energy") / 1000.0, of(x, "stocks"), x.get("powered").is_some(), x.get("target").is_some(), 0)).collect();
        note = (50, "");
    }
    let mut tank = Tank { energy: 72.0, energy_most: 100.0, stocks: 2.5, stocks_most: 6.0, power: 0.4, ..Default::default() };
    if let Some(table) = of.and_then(|o| o.1.parse::<toml::Table>().ok()) {
        let of = |t: &str, k: &str| table.get(t).and_then(|t| t.get(k));
        let number = |t: &str, k: &str| of(t, k).and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64))).unwrap_or(0.0) as f32;
        seen.words = ["name", "stocks_name", "spares_name"].map(|k| of("energy", k).and_then(|v| v.as_str()).unwrap_or("").to_owned());
        (tank.spares_most, tank.guard_most) = (number("energy", "spares_most"), number("guard", "most"));
        (tank.spares, tank.guard) = (tank.spares_most * 0.625, tank.guard_most * 0.6);
    }
    let signs = match signs {
        Some("xbox") => Signs::Xbox,
        Some("keyboard") => Signs::Keyboard,
        _ => Signs::PlayStation,
    };
    drawing(&Gauges { life: 0.8, tank, free }, &seen, Some(note).filter(|n| !n.1.is_empty()), open, signs, true, 0, width, height)
}

/// GOJO's panel or SUKUNA's (`open` 1), or only the few words of before it (0), off the game.
pub fn sample_skin(width: u32, height: u32, signs: Option<&str>, skin: Skin, open: f32) -> Vec<Shape> {
    let signs = match signs {
        Some("xbox") => Signs::Xbox,
        Some("keyboard") => Signs::Keyboard,
        _ => Signs::PlayStation,
    };
    skin_drawing(skin, open, signs, true, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(all: &[Shape]) -> Vec<&str> {
        all.iter().filter_map(|s| if let Shape::Text { text, .. } = s { Some(text.as_str()) } else { None }).collect()
    }

    /// Closed: the few words, and nothing else of the panel. Held: everything each can do, in the picture, no gauge.
    #[test]
    fn gojo_s_and_sukuna_s_panels_say_every_technique_of_theirs() {
        for (w, h) in [(640u32, 360u32), (1280, 720), (1920, 1080), (3440, 1440)] {
            for (skin, who) in [(Skin::Gojo, crate::keys::GOJO_AT), (Skin::Sukuna, crate::keys::SUKUNA_AT)] {
                for (signs, hint) in [(None, "HOLD L2 FOR MENU"), (Some("xbox"), "HOLD LT FOR MENU"), (Some("keyboard"), "HOLD U FOR MENU")] {
                    let closed = sample_skin(w, h, signs, skin, 0.0);
                    assert_eq!(texts(&closed), [hint, hint], "its shadow, then itself");
                    assert!(closed.iter().all(|s| matches!(s, Shape::Text { .. })), "no bar");
                    let all = sample_skin(w, h, signs, skin, 1.0);
                    for line in crate::keys::lines(who).iter().filter(|l| skin == Skin::Gojo || l.label != "INFINITY") {
                        assert!(texts(&all).contains(&line.label), "{skin:?} {signs:?}: {}", line.label);
                    }
                    assert!(!texts(&all).contains(&hint));
                    for s in &all {
                        let Shape::Box { at, .. } = s else { continue };
                        assert!(at[0] >= 0.0 && at[1] >= 0.0 && at[0] + at[2] <= w as f32 + 0.5 && at[1] + at[3] <= h as f32 + 0.5, "{w}x{h}: {at:?}");
                    }
                }
            }
        }
    }

    /// The commands written nowhere before (14/12): the ki's button, the combos, the rest.
    #[test]
    fn a_fighter_s_panel_says_the_combos_and_the_other_commands() {
        for signs in [None, Some("xbox"), Some("keyboard")] {
            let all = sample(1920, 1080, signs, false);
            for t in ["KI BLAST", "10-HIT COMBO", "CHARGED HIT", "FINISHER", "LAUNCHER", "SLAM", "VANISH", "DASH / DODGE", "GUARD", "GRAB", "LOCK ON", "RECHARGE KI", "FLIGHT", "TRANSFORM", "POWER DOWN"] {
                assert!(texts(&all).contains(&t), "{signs:?}: {t}");
            }
        }
    }

    #[test]
    fn the_drawing_stays_in_the_picture_and_says_what_the_runtime_said() {
        for (w, h) in [(640u32, 360u32), (1280, 720), (1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160)] {
            for (signs, free) in [(None, false), (Some("xbox"), true), (Some("keyboard"), false)] {
                let all = sample(w, h, signs, free);
                for s in &all {
                    let (Shape::Box { at, .. } | Shape::Cross { at, .. } | Shape::Triangle { at, .. }) = s else { continue };
                    assert!(at[0] >= 0.0 && at[1] >= 0.0 && at[0] + at[2] <= w as f32 + 0.5 && at[1] + at[3] <= h as f32 + 0.5, "{w}x{h}: {s:?}");
                }
                let texts: Vec<&str> = all.iter().filter_map(|s| if let Shape::Text { text, .. } = s { Some(text.as_str()) } else { None }).collect();
                for t in ["SUPER SAIYAN 2", "KAMEHAMEHA", "METEOR CRASH", "NO TARGET", "MAXIMUM POWER NEEDED", "INSTANTANEOUS TRANSMISSION", "FULL POWER", "NOT ENOUGH STOCKS", "LOCKED ON  12 M", "4 HITS"] {
                    assert!(texts.contains(&t), "{t}: {texts:?}");
                }
            }
        }
        // The panel away, its lines are too; the gauges stay.
        let tank = Tank { energy: 72.0, energy_most: 100.0, ..Default::default() };
        let seen = Seen { techniques: vec![Technique { name: "Full Power".into(), ..Default::default() }], ..Default::default() };
        let all = drawing(&Gauges { life: 1.0, tank, free: false }, &seen, None, 0.0, Signs::Xbox, true, 0, 1920, 1080);
        assert!(!all.is_empty() && !all.iter().any(|s| matches!(s, Shape::Text { text, .. } if text == "FULL POWER")));
    }

    #[test]
    fn the_other_fighter_s_gauges_say_its_life_by_bars_and_stay_in_the_picture() {
        let tank = Tank { energy: 60_000.0, energy_most: 100_000.0, stocks: 2.5, stocks_most: 5.0, ..Default::default() };
        let of = |life, won| Rival { name: "GOKU  SUPER SAIYAN 4".into(), life, life_most: 40_000.0, tank, state: "GUARD".into(), words: Default::default(), metres: 12.0, his: (14, 5_230.0), its: (3, 900.0), won };
        for (w, h) in [(640u32, 360u32), (1920, 1080), (3440, 1440)] {
            for life in [0.0, 1.0, 10_000.0, 25_000.0, 40_000.0, f32::NAN] {
                for s in rival(&of(life, (life == 0.0).then_some(true)), 0, w, h) {
                    let Shape::Box { at, .. } = s else { continue };
                    assert!(at.iter().all(|v| v.is_finite()) && at[0] >= 0.0 && at[1] >= 0.0 && at[0] + at[2] <= w as f32 + 0.5 && at[1] + at[3] <= h as f32 + 0.5, "{w}x{h} {life}: {at:?}");
                }
            }
        }
        let squares = |life| rival(&of(life, None), 0, 1920, 1080).iter().filter(|s| matches!(s, Shape::Box { at, .. } if (at[2] - 10.0).abs() < 0.01 && (at[3] - 6.0).abs() < 0.01)).count();
        assert_eq!([40_000.0, 25_000.0, 10_000.0, 500.0].map(squares), [3, 2, 0, 0]);
    }

    /// Held 30 s at 60 pictures a second, or by pairs half a millisecond apart (frame generation): it comes once and stays
    /// whole, and where it is, to the last picture.
    #[test]
    fn a_panel_there_whole_stays_whole() {
        for gaps in [vec![17u64], vec![33], vec![0, 33], vec![1, 8, 60]] {
            let (mut there, mut t, mut i) = (0.0f32, 0u64, 0usize);
            let mut before = 0.0;
            while t < 30_000 {
                let ms = gaps[i % gaps.len()];
                (t, i) = (t + ms, i + 1);
                there = faded(there, true, ms);
                assert!(there >= before, "{gaps:?} at {t} ms: {before} then {there}");
                before = there;
            }
            assert_eq!(there, 1.0);
            for _ in 0..40 {
                there = faded(there, false, 8);
            }
            assert_eq!((there, faded(there, false, 8)), (0.0, 0.0));
        }
    }

    #[test]
    fn a_look_without_his_techniques_leaves_the_last_ones() {
        let seen = |form: &str, names: &[&str]| Seen { form: form.into(), techniques: names.iter().map(|n| Technique { name: (*n).into(), ..Default::default() }).collect(), ..Default::default() };
        let mut s = Shown::default();
        take(&mut s, Gauges::default(), seen("GOKU", &["a", "b"]), 10_000);
        for t in (10_033..10_900).step_by(33) {
            take(&mut s, Gauges::default(), seen("SUPER SAIYAN", &[]), t);
            assert_eq!((s.seen.form.as_str(), s.seen.techniques.len()), ("GOKU", 2));
        }
        take(&mut s, Gauges::default(), seen("SUPER SAIYAN", &["c"]), 10_900);
        assert_eq!((s.seen.form.as_str(), s.seen.techniques[0].name.as_str()), ("SUPER SAIYAN", "c"));
        take(&mut s, Gauges::default(), seen("", &[]), 12_000);
        assert!(s.seen.techniques.len() == 1 && s.seen.old, "the last known, and said to be");
        take(&mut s, Gauges::default(), seen("GOD", &["d"]), 12_033);
        assert!(s.seen.techniques[0].name == "d" && !s.seen.old);
    }

    #[test]
    fn a_moveset_of_its_own_words_is_read_in_them() {
        let (none, own) = (<[String; 3]>::default(), ["CHAKRA", "SEAL", "SUBSTITUTION"].map(String::from));
        assert_eq!((gauge_name(&none), gauge_name(&own)), ("KI", "CHAKRA"));
        assert_eq!((in_words("X : NO KI", &none), in_words("KICK : NO KI", &own)), ("X : NO KI".into(), "KICK : NO CHAKRA".into()));
        assert_eq!(in_words("X : NO STOCK LEFT", &own), "X : NO SUBSTITUTION LEFT");
    }

    /// The gauges as boxes in a file (`LARP_HUD_OUT`), for a picture of them outside the game.
    #[test]
    fn the_gauges_as_a_file() {
        let Some(out) = std::env::var_os("LARP_HUD_OUT") else { return };
        let of = |life, energy, stocks, power, powered, recharging| Gauges { life, tank: Tank { energy, energy_most: 100.0, stocks, stocks_most: 6.0, power, powered, recharging, ..Default::default() }, free: false };
        let states = [("au depart", of(1.0, 40.0, 0.4, 0.0, false, false), None), ("recharge", of(0.8, 72.0, 1.5, 0.0, false, true), None), ("puissance maximale", of(0.6, 100.0, 2.2, 0.7, true, false), None), ("trop peu de ki", of(0.2, 12.0, 3.0, 0.0, false, false), Some(50))];
        let mut text = String::new();
        for (name, g, refused) in states {
            for b in laid(&g, refused, 0, 1920, 1080) {
                let c = COLOURS[b.4 as usize];
                text += &format!("{name};{};{};{};{};{};{};{}\n", b.0, b.1, b.2, b.3, c[0], c[1], c[2]);
            }
        }
        std::fs::write(out, text).unwrap();
    }

    #[test]
    fn the_gauges_stay_in_the_picture_and_say_what_he_has() {
        let tank = Tank { energy: 50.0, energy_most: 100.0, stocks: 2.5, stocks_most: 6.0, ..Default::default() };
        for (w, h) in [(1, 1), (320, 200), (1280, 720), (1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160)] {
            for g in [Gauges { life: 1.0, tank, free: false }, Gauges { life: f32::NAN, tank: Tank { energy: 900.0, stocks: 99.0, ..tank }, free: true }] {
                let all = laid(&g, Some(50), 0, w, h);
                assert!(all.iter().all(|b| b.0 + b.2 <= w && b.1 + b.3 <= h && b.2 > 0 && b.3 > 0));
                assert!(all.len() > 15 || h < 300, "{w}x{h}: {}", all.len());
            }
        }
        let all = laid(&Gauges { life: 0.1, tank, free: false }, None, 0, 1920, 1080);
        let of = |c: Colour| all.iter().filter(|b| b.4 == c).map(|b| b.2).collect::<Vec<_>>();
        assert_eq!((of(Colour::Low), of(Colour::Stock).len()), (vec![45], 2));
        // Half a gauge, and half a stock.
        assert_eq!(of(Colour::Ki), [225, 4]);
        assert!(of(Colour::Refused).is_empty() && laid(&Gauges { life: 0.1, tank, free: false }, Some(50), 0, 1920, 1080).iter().any(|b| b.4 == Colour::Refused));
    }
}
