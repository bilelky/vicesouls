//! LOCAL (29/11/2026): the player's mod menu (`larp-modmenu`) drawn onto the picture, as the settings menu is
//! (`menu.rs`): its lines painted in dot letters on the CPU only when they change, put in an upload buffer, copied to
//! a buffer of the card and from it onto the swap chain's back buffer at present time. After the title's frame and
//! its HUD, so DLSS Frame Generation (fed the title's picture without HUD) takes it for interface, not for scene.
//!
//! On Vodka (10/12/2026) one menu serves both ways a picture reaches the window: the host's present
//! (`Host::present`) and frame generation's own (`crate::dlssfg`), each calling [`draw`]; the dot letters are Darner's
//! (vendored below: Vodka's panel font is another), and the frame rate is counted here ([`frame`]).
//!
//! Closed (or `LARP_MOD_MENU` unset): nothing is recorded and nothing is painted; the buffers are made the first
//! time the menu opens and kept. The box is opaque (a copy, not a blend); its size follows the picture's height
//! (1 at 540 lines, 2 at 1080…) times the menu's own size setting, and it sits left, centre or right.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::host::{Host, transition};
use larp_modmenu::{Anchor, Style, View};

const GLYPH: (u32, u32) = (5, 7);
const CELL: (u32, u32) = (6, 9);
const RIM: u32 = 4;
const UPLOADS: usize = 4;
const COLUMNS: u32 = larp_modmenu::COLUMNS as u32;
const LINES: u32 = (3 + larp_modmenu::ROWS + 2) as u32;

/// Seven rows of five dots, the leftmost the highest bit.
#[rustfmt::skip]
#[allow(unreachable_patterns, clippy::match_overlapping_arm)]
const fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        b'1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        b'3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        b'4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        b'5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        b'6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        b'7' => [0b11111, 0b00001, 0b00010, 0b00010, 0b00100, 0b00100, 0b00100],
        b'8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        b'9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        b'A' => [0b00100, 0b01010, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001],
        b'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        b'C' => [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111],
        b'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        b'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        b'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        b'G' => [0b01111, 0b10000, 0b10000, 0b10011, 0b10001, 0b10001, 0b01111],
        b'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        b'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        b'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        b'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        b'N' => [0b10001, 0b11001, 0b11001, 0b10101, 0b10011, 0b10011, 0b10001],
        b'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        b'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        b'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        b'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        b'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        b'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        b'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        b'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        b'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        b'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        // LOCAL (11/12/2026): lower case, the letters of the mod menu's name "vicesouls" (the rest of the menu is upper case).
        b'c' => [0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110],
        b'e' => [0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110],
        b'i' => [0b00100, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'l' => [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'o' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
        b's' => [0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110],
        b'u' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        b'v' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        b'.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        b'/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        b'%' => [0b11000, 0b11001, 0b00010, 0b00100, 0b01000, 0b10011, 0b00011],
        b'-' => [0, 0, 0, 0b11111, 0, 0, 0],
        b'>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        b'<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        b'*' => [0, 0b00100, 0b10101, 0b01110, 0b10101, 0b00100, 0],
        b':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        b'_' => [0, 0, 0, 0, 0, 0, 0b11111],
        b'=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        b'(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        b')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        b'+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        b',' => [0, 0, 0, 0, 0b01100, 0b00100, 0b01000],
        b'!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        b'@' => [0b01110, 0b10001, 0b10111, 0b10101, 0b10111, 0b10000, 0b01110],
        b'?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100],
        b' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

/// The box's size in pixels at `scale`.
const fn size(scale: u32) -> (u32, u32) {
    ((COLUMNS * CELL.0 + 2 * RIM) * scale, (LINES * CELL.1 + 2 * RIM) * scale)
}

/// A pixel of colour `rgb` (sRGB) in a swap chain's format.
fn pixel(format: DXGI_FORMAT, [r, g, b]: [u8; 3]) -> Option<Vec<u8>> {
    Some(match format {
        DXGI_FORMAT_R8G8B8A8_UNORM => vec![r, g, b, 0xFF],
        DXGI_FORMAT_B8G8R8A8_UNORM => vec![b, g, r, 0xFF],
        DXGI_FORMAT_R10G10B10A2_UNORM => {
            let ten = |c: u8| u32::from(c) * 1023 / 255;
            (ten(r) | ten(g) << 10 | ten(b) << 20 | 3 << 30).to_le_bytes().to_vec()
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT => {
            // Linear light in halves (the scRGB of a 16-bit swap chain).
            let lin = |c: u8| (f32::from(c) / 255.0).powf(2.2);
            [lin(r), lin(g), lin(b), 1.0].iter().flat_map(|&v| half(v).to_le_bytes()).collect()
        }
        _ => return None,
    })
}

/// An f32 in [0, 1] as an IEEE half.
fn half(v: f32) -> u16 {
    if v <= 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    if exp <= 0 {
        return 0;
    }
    if exp >= 31 {
        return 0x7C00;
    }
    ((exp as u32) << 10 | (bits >> 13) & 0x3FF) as u16
}

/// Background and letters of a style.
fn colours(style: Style) -> ([u8; 3], [u8; 3]) {
    const BACK: [u8; 3] = [0x0E, 0x10, 0x16];
    match style {
        Style::Header => ([0x3A, 0x1F, 0x6E], [0xFF, 0xFF, 0xFF]),
        Style::Path => (BACK, [0x9E, 0xCB, 0xFF]),
        Style::Normal => (BACK, [0xE6, 0xE6, 0xE6]),
        Style::Selected => ([0x2A, 0x5B, 0xD8], [0xFF, 0xFF, 0xFF]),
        Style::Disabled => (BACK, [0x7A, 0x7A, 0x84]),
        Style::Notice => (BACK, [0xFF, 0xD0, 0x50]),
        Style::Footer => (BACK, [0xA8, 0xA8, 0xB4]),
    }
}

fn lit(text: &str, x: u32, y: u32) -> bool {
    if x % CELL.0 >= GLYPH.0 || y >= GLYPH.1 || x / CELL.0 >= COLUMNS {
        return false;
    }
    let Some(&c) = text.as_bytes().get((x / CELL.0) as usize) else { return false };
    (glyph(c)[y as usize] >> (GLYPH.0 - 1 - x % CELL.0)) & 1 != 0
}

/// The box's pixels, `pitch` bytes a row.
fn painted(view: &View, scale: u32, format: DXGI_FORMAT, pitch: usize) -> Option<Vec<u8>> {
    let (width, height) = size(scale);
    let rim = pixel(format, colours(Style::Normal).0)?;
    let bytes = rim.len();
    let styles: Vec<(Vec<u8>, Vec<u8>)> = [
        Style::Header,
        Style::Path,
        Style::Normal,
        Style::Selected,
        Style::Disabled,
        Style::Notice,
        Style::Footer,
    ]
    .iter()
    .map(|&s| {
        let (b, f) = colours(s);
        Some((pixel(format, b)?, pixel(format, f)?))
    })
    .collect::<Option<_>>()?;
    let index = |s: Style| s as usize;
    let mut out = vec![0; pitch * height as usize];
    for y in 0..height / scale {
        let top = pitch * (y * scale) as usize;
        let row = y.checked_sub(RIM).map(|r| (r / CELL.1, r % CELL.1));
        let line = row.and_then(|(n, _)| view.lines.get(n as usize));
        for x in 0..width / scale {
            let colour: &[u8] = match (line, row) {
                (Some((text, style)), Some((_, in_cell))) => {
                    let (back, front) = &styles[index(*style)];
                    let lx = x.checked_sub(RIM);
                    if lx.is_some_and(|lx| lit(text, lx, in_cell)) { front } else { back }
                }
                _ => &rim,
            };
            for i in 0..scale {
                let at = top + (x * scale + i) as usize * bytes;
                out[at..at + bytes].copy_from_slice(colour);
            }
        }
        for i in 1..scale as usize {
            out.copy_within(top..top + pitch, top + i * pitch);
        }
    }
    Some(out)
}

struct Buffers {
    format: DXGI_FORMAT,
    scale: u32,
    pitch: u32,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    used: bool,
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    fn new(host: &Host, format: DXGI_FORMAT, scale: u32) -> Option<Buffers> {
        let (width, height) = size(scale);
        let pitch = (width * pixel(format, [0, 0, 0])?.len() as u32).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(crate::hostmem::Pool::Upload, bytes)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Buffers { format, scale, pitch, uploads, card: card?, turn: 0, fresh: false, used: false })
    }

    fn write(&mut self, view: &View) {
        let Some(picture) = painted(view, self.scale, self.format, self.pitch as usize) else { return };
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: a mapped upload buffer of the picture's size, which the card read frames ago.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.fresh = true;
    }
}

/// The mod menu of a presenter.
pub(super) struct ModMenu {
    buffers: Option<Buffers>,
    painted: u64,
    failed: bool,
}

impl ModMenu {
    fn new() -> ModMenu {
        // Read once now: unset, every later frame costs one cached check.
        let _ = larp_modmenu::enabled();
        ModMenu { buffers: None, painted: 0, failed: false }
    }

    /// Records the copy of the box onto `back` (in the copy-destination state), only while the menu is open.
    fn draw(&mut self, host: &Host, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.failed || !larp_modmenu::enabled() {
            return;
        }
        let open = larp_modmenu::is_open();
        if !open && !larp_modmenu::clock_wanted() {
            return;
        }
        if open && let Some(line) = fps_text() {
            larp_modmenu::set_status(&line);
        }
        // Closed: the clock's line alone (the log's time on screen, the player's videos read against the log).
        let Some(view) = (if open { larp_modmenu::view() } else { larp_modmenu::clock_view() }) else { return };
        // The largest multiple that fits, at most the setting's.
        let base = (height / 540).max(1);
        let mut scale = (base * view.scale.clamp(1, 4)).max(1);
        while scale > 1 && (size(scale).0 > width || size(scale).1 > height) {
            scale -= 1;
        }
        if self.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
            std::mem::forget(self.buffers.take());
            self.buffers = Buffers::new(host, format, scale);
            self.failed = self.buffers.is_none();
            if self.failed {
                tracing::warn!(?format, "mod menu: no buffers for this swap chain's format; not drawn");
                return;
            }
            self.painted = 0;
        }
        let Some(buffers) = &mut self.buffers else { return };
        if view.generation != self.painted {
            self.painted = view.generation;
            buffers.write(&view);
        }
        let (w, h) = if open { size(scale) } else { ((12 * CELL.0 + 2 * RIM) * scale, (CELL.1 + 2 * RIM) * scale) };
        let (w, h) = (w.min(width), h.min(height));
        let margin = 16 * base;
        let x = match view.anchor {
            Anchor::Left => margin.min(width - w),
            Anchor::Center => (width - w) / 2,
            Anchor::Right => width.saturating_sub(w + margin),
        };
        let y = if open { ((height - h) / 6).min(height - h) } else { margin.min(height - h) };
        // SAFETY: an open list and live resources; the box lies within both.
        unsafe {
            if std::mem::take(&mut buffers.fresh) {
                if std::mem::replace(&mut buffers.used, true) {
                    list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                list.CopyResource(&buffers.card, &buffers.uploads[buffers.turn].0);
                list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffers.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size(scale).0, Height: size(scale).1, Depth: 1, RowPitch: buffers.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
    }
}

/// The menu, shared by the host's present and frame generation's (one of them shows a given picture).
static MENU: Mutex<Option<ModMenu>> = Mutex::new(None);

/// Whether [`draw`] has something to put on this picture: the menu open, or GOJO's crosshair wanted (one cached check
/// while `LARP_MOD_MENU` is unset). The presents move the back buffer to the copy-destination state only then.
pub(crate) fn shown() -> bool {
    larp_modmenu::enabled() && (larp_modmenu::is_open() || larp_modmenu::clock_wanted() || crosshair_wanted() || larp_modmenu::hud::wanted())
}

/// Records the copy of the menu's box onto `back` (in the copy-destination state, left there), only while the menu is
/// open, and GOJO's crosshair under it while SKIN GOJO is on: nothing else (one cached check) while neither shows or
/// `LARP_MOD_MENU` is unset.
pub(crate) fn draw(host: &Host, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, size: (u32, u32), format: DXGI_FORMAT) {
    if !larp_modmenu::enabled() {
        return;
    }
    if crosshair_wanted() {
        draw_crosshair(host, list, back, size, format);
    }
    draw_gauges(host, list, back, size, format);
    if !larp_modmenu::is_open() {
        return;
    }
    // LOCAL (28/12/2026): a drawer of shapes has put the menu there already, in the launcher's look.
    if larp_modmenu::hud::drawn() {
        if let Some(line) = fps_text() {
            larp_modmenu::set_status(&line);
        }
        return;
    }
    let mut menu = MENU.lock().unwrap_or_else(|e| e.into_inner());
    menu.get_or_insert_with(ModMenu::new).draw(host, list, back, size, format);
}

/// GOJO's crosshair (10/12, the player: "quand je coche skin Gojo activé, il faut un crosshair pour qu'on voie où je
/// tire les rouges, bleus, violets ; activé tant que c'est coché"): at the picture's centre, where the techniques aim
/// (along the rendered camera's view, `gojo_aim_point`). A white dot only, 2 pixels square at 720 lines, 4 at 1440 (the
/// first one's four arms and black outlines were too big, the player, 10/12 night: "mets juste un point blanc"). Drawn as the
/// menu is, by copies from a small buffer of two solid colours (no blend, no shader, nothing made per frame): over the
/// title's frame and its HUD, under the menu's box.
fn crosshair_wanted() -> bool {
    larp_modmenu::features::skin_on()
}

/// The two colours' rows in the crosshair's buffer, each this many pixels square: black first, then white.
const SOLID: u32 = 64;

struct Crosshair {
    format: DXGI_FORMAT,
    pitch: u32,
    upload: ID3D12Resource,
}

// SAFETY: a free-threaded resource, written once when made, then only read by the card.
unsafe impl Send for Crosshair {}

/// The crosshair's buffer (made the first time it shows, again if the swap chain's format changes), and a format it
/// could not be made for (its pixels unknown: not tried again).
static CROSSHAIR: Mutex<(Option<Crosshair>, Option<DXGI_FORMAT>)> = Mutex::new((None, None));

impl Crosshair {
    fn new(host: &Host, format: DXGI_FORMAT) -> Option<Crosshair> {
        let black = pixel(format, [0x00, 0x00, 0x00])?;
        let white = pixel(format, [0xFF, 0xFF, 0xFF])?;
        let bytes = black.len();
        let pitch = (SOLID * bytes as u32).next_multiple_of(256);
        let size = u64::from(pitch) * u64::from(2 * SOLID);
        let (upload, at) = host.upload_buffer(crate::hostmem::Pool::Upload, size)?;
        let mut rows = vec![0u8; size as usize];
        for y in 0..2 * SOLID {
            let colour = if y < SOLID { &black } else { &white };
            for x in 0..SOLID as usize {
                let o = (y * pitch) as usize + x * bytes;
                rows[o..o + bytes].copy_from_slice(colour);
            }
        }
        // SAFETY: a mapped upload buffer of `size` bytes, just made, not yet read by the card.
        unsafe { std::ptr::copy_nonoverlapping(rows.as_ptr(), at, rows.len()) };
        Some(Crosshair { format, pitch, upload })
    }
}

/// The crosshair's rectangles (x, y, width, height; false black, true white) for a picture of `width` by `height`:
/// one white dot on the centre, its side by the picture's height (2 at 720 lines, 4 at 1440, 6 at 2160).
fn crosshair_boxes(width: u32, height: u32) -> Vec<(u32, u32, u32, u32, bool)> {
    let side = 2 * (height / 720).max(1);
    if width < side || height < side {
        return Vec::new();
    }
    let (x, y) = (width / 2 - side / 2, height / 2 - side / 2);
    vec![(x, y, side.min(SOLID), side.min(SOLID), true)]
}

fn draw_crosshair(host: &Host, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
    let mut held = CROSSHAIR.lock().unwrap_or_else(|e| e.into_inner());
    if held.1 == Some(format) {
        return;
    }
    if held.0.as_ref().is_none_or(|c| c.format != format) {
        // The old one may still be read by a frame in flight: kept, as the menu's buffers are.
        std::mem::forget(held.0.take());
        held.0 = Crosshair::new(host, format);
        if held.0.is_none() {
            tracing::warn!(?format, "mod menu: no crosshair for this swap chain's format; not drawn");
            held.1 = Some(format);
            return;
        }
    }
    let Some(c) = &held.0 else { return };
    for (x, y, w, h, white) in crosshair_boxes(width, height) {
        let top = if white { SOLID } else { 0 };
        // SAFETY: an open list, the back buffer in the copy-destination state, the buffer alive (never freed once
        // used); the box lies within the buffer's footprint and the picture.
        unsafe {
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&c.upload),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: SOLID, Height: 2 * SOLID, Depth: 1, RowPitch: c.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top, front: 0, right: w, bottom: top + h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
    }
}

/// The gauges' plain colours (`larp_modmenu::hud::COLOURS`): a band of each, this wide and high, in one buffer.
const BAND: (u32, u32) = (1_024, 32);

/// As the crosshair's: the buffer made once for a swap chain's format, and a format it could not be made for.
static BANDS: Mutex<(Option<Crosshair>, Option<DXGI_FORMAT>)> = Mutex::new((None, None));

fn bands(host: &Host, format: DXGI_FORMAT) -> Option<Crosshair> {
    let colours: Vec<Vec<u8>> = larp_modmenu::hud::COLOURS.iter().map(|&c| pixel(format, c)).collect::<Option<_>>()?;
    let pitch = (BAND.0 * colours[0].len() as u32).next_multiple_of(256);
    let mut rows = Vec::with_capacity((pitch * BAND.1) as usize * colours.len());
    for c in &colours {
        let mut row = c.repeat(BAND.0 as usize);
        row.resize(pitch as usize, 0);
        rows.extend(row.repeat(BAND.1 as usize));
    }
    let (upload, at) = host.upload_buffer(crate::hostmem::Pool::Upload, rows.len() as u64)?;
    // SAFETY: a mapped upload buffer of `rows`' size, just made, not yet read by the card.
    unsafe { std::ptr::copy_nonoverlapping(rows.as_ptr(), at, rows.len()) };
    Some(Crosshair { format, pitch, upload })
}

/// GOKU's gauges (`larp_modmenu::hud`) onto `back` (in the copy-destination state), by copies of plain colours.
fn draw_gauges(host: &Host, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
    let boxes = larp_modmenu::hud::boxes(width, height);
    if boxes.is_empty() {
        return;
    }
    let mut held = BANDS.lock().unwrap_or_else(|e| e.into_inner());
    if held.1 == Some(format) {
        return;
    }
    if held.0.as_ref().is_none_or(|c| c.format != format) {
        // The old one may still be read by a frame in flight: kept, as the crosshair's.
        std::mem::forget(held.0.take());
        held.0 = bands(host, format);
        if held.0.is_none() {
            tracing::warn!(?format, "mod menu: no gauges for this swap chain's format; not drawn");
            held.1 = Some(format);
            return;
        }
    }
    let Some(c) = &held.0 else { return };
    let rows = BAND.1 * larp_modmenu::hud::COLOURS.len() as u32;
    for (x, y, w, h, colour) in boxes {
        let top = colour as u32 * BAND.1;
        for left in (0..w).step_by(BAND.0 as usize) {
            // SAFETY: as the crosshair's copies; the box lies within one colour's band and within the picture.
            unsafe {
                let from = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&c.upload),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: BAND.0, Height: rows, Depth: 1, RowPitch: c.pitch } },
                    },
                };
                let to = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(back),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let part = D3D12_BOX { left: 0, top, front: 0, right: (w - left).min(BAND.0), bottom: top + h.min(BAND.1), back: 1 };
                list.CopyTextureRegion(&to, x + left, y, 0, &from, Some(&part));
            }
        }
    }
}

/// The title's frames presented so far (counted at the host's present and at frame generation's for the title's own
/// picture): the menu's diagnostics line ([`fps_text`]).
static FRAMES: AtomicU64 = AtomicU64::new(0);

/// A frame of the title's was presented (one atomic add).
pub(crate) fn frame() {
    FRAMES.fetch_add(1, Ordering::Relaxed);
    // The in-scene model's shaders and launch look prepared off the render thread from the first present (10/12).
    crate::inscene::warm();
}

/// The frame rate over the last second or more, and the line shown, while the menu is open.
static METER: Mutex<Option<(Instant, u64, Option<String>)>> = Mutex::new(None);

/// The frame-rate line for the menu's diagnostics page (the title's frames, and those shown with frame generation),
/// once a second is measured.
fn fps_text() -> Option<String> {
    let now = Instant::now();
    let frames = FRAMES.load(Ordering::Relaxed);
    let mut meter = METER.lock().unwrap_or_else(|e| e.into_inner());
    let (since, at, line) = meter.get_or_insert((now, frames, None));
    let span = now.saturating_duration_since(*since).as_secs_f64();
    if span >= 1.0 {
        let fps = (frames - *at) as f64 / span;
        *line = (fps > 0.0).then(|| match crate::dlssfg::generated_each() {
            0 => format!("FPS {fps:.1}"),
            each => format!("FPS {fps:.1}  SHOWN {:.1}", fps * f64::from(each + 1)),
        });
        (*since, *at) = (now, frames);
    } else if span > 5.0 {
        *line = None;
    }
    line.clone()
}

/// Our own models (`LARP_MOD_MODELS=1`) and the player's model (`LARP_MOD_MODEL=<file.vmdl>`) over the presented
/// picture, made at the first present with a scene; whether making them failed (not tried again). Used only when the
/// player's model was not drawn in the title's scene lately (`crate::inscene`, before DLSS), and not with frame
/// generation (its pictures are made from the title's without them).
struct Over {
    models: Option<crate::models::Models>,
    models_failed: bool,
    skinned: Option<crate::skinned::Skinned>,
    skinned_failed: bool,
}

static OVER: Mutex<Over> = Mutex::new(Over { models: None, models_failed: false, skinned: None, skinned_failed: false });

/// Whether [`draw_models`] may draw this present (one cached check while `LARP_MOD_MODELS` is unset).
pub(crate) fn models_wanted() -> bool {
    larp_modmenu::scene::enabled() && !OVER.lock().unwrap_or_else(|e| e.into_inner()).models_failed
}

/// Our models over the picture on `back` (in the render-target state, left there): the player's model over the guards'
/// skeletons when there is one, else the cubes; neither when the model was drawn in the title's scene lately. Ported
/// from Darner's present (29/11, 05/12).
pub(crate) fn draw_models(host: &Host, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT, frame: u64) {
    let Some((scene, since)) = larp_modmenu::scene::current() else { return };
    // How many script passes come between two presents (0, 1, 2, 3+), reported each 600 presents: what
    // LARP_MOD_MODELS_DELAY should be.
    static SINCE: [std::sync::atomic::AtomicU32; 4] = [const { std::sync::atomic::AtomicU32::new(0) }; 4];
    SINCE[(since as usize).min(3)].fetch_add(1, Ordering::Relaxed);
    if SINCE.iter().map(|c| c.load(Ordering::Relaxed)).sum::<u32>() >= 600 {
        let n: Vec<u32> = SINCE.iter().map(|c| c.swap(0, Ordering::Relaxed)).collect();
        tracing::info!(none = n[0], one = n[1], two = n[2], more = n[3], delay = larp_modmenu::scene::delay(), "mod menu: script passes between two presents");
    }
    let mut over = OVER.lock().unwrap_or_else(|e| e.into_inner());
    let o = &mut *over;
    if o.models.as_ref().is_some_and(|m| m.format() != format) {
        o.models = None;
    }
    if o.models.is_none() {
        match crate::models::Models::new(host, format) {
            Ok(m) => o.models = Some(m),
            Err(err) => {
                o.models_failed = true;
                tracing::warn!(%err, "mod menu: our models' pipeline not made; models off");
                return;
            }
        }
    }
    let in_scene = crate::inscene::drew_lately();
    let wants_model = larp_modmenu::characters::first_model().is_some() && !scene.skeletons.is_empty() && !in_scene;
    // Another look chosen since: its model read anew (the old one is left alone, the card may still draw with it).
    static LOOK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
    let look = larp_modmenu::features::gojo_look();
    if wants_model && LOOK.swap(look, Ordering::Relaxed) != look {
        if let Some(old) = o.skinned.take() {
            std::mem::forget(old);
        }
        o.skinned_failed = false;
    }
    if wants_model && o.skinned.is_none() && !o.skinned_failed {
        match crate::skinned::Skinned::new(host, format) {
            Ok(s) => {
                tracing::info!(vertices = s.vertex_count(), "mod menu: the player's model is loaded");
                o.skinned = Some(s);
            }
            Err(err) => {
                o.skinned_failed = true;
                tracing::warn!(%err, "mod menu: the player's model not loaded; cubes instead");
            }
        }
    }
    if let (true, Some(skinned)) = (wants_model, o.skinned.as_mut()) {
        let drawn = skinned.record(host, list, back, (width, height), &scene);
        static FIRST_MODEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !FIRST_MODEL.swap(true, Ordering::Relaxed) {
            tracing::info!(frame, drawn, "mod menu: the player's model drawn over the guards");
        }
    } else if let Some(models) = o.models.as_ref().filter(|_| !in_scene) {
        let drawn = models.record(host, list, back, (width, height), &scene);
        static FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !FIRST.swap(true, Ordering::Relaxed) {
            tracing::info!(frame, drawn, width, height, format = format.0, "mod menu: our models drawn over the picture");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_of_the_ends_and_a_middle() {
        assert_eq!(half(0.0), 0);
        assert_eq!(half(1.0), 0x3C00);
        assert_eq!(half(0.5), 0x3800);
    }

    #[test]
    fn every_format_paints_a_box_of_the_right_size() {
        let view = View {
            lines: vec![("VICTORY MOD MENU".to_owned(), Style::Header), ("> PLAYER".to_owned(), Style::Selected)],
            scale: 1,
            anchor: Anchor::Left,
            generation: 1,
        };
        for format in [DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT] {
            let bytes = pixel(format, [0, 0, 0]).unwrap().len() as u32;
            let pitch = (size(2).0 * bytes).next_multiple_of(256) as usize;
            let p = painted(&view, 2, format, pitch).unwrap();
            assert_eq!(p.len(), pitch * size(2).1 as usize);
        }
        assert!(pixel(DXGI_FORMAT_R32G32B32A32_FLOAT, [0, 0, 0]).is_none());
    }

    #[test]
    fn the_crosshair_sits_at_the_centre_within_the_picture() {
        for (w, h) in [(1280u32, 720u32), (2560, 1440), (3840, 2160), (8, 8)] {
            let boxes = crosshair_boxes(w, h);
            for &(x, y, bw, bh, _) in &boxes {
                assert!(x + bw <= w && y + bh <= h && bw <= SOLID && bh <= SOLID, "{w}x{h}: {x},{y} {bw}x{bh}");
            }
            if w >= 64 {
                // One white dot on the centre, nothing else: 2 pixels at 720 lines, 4 at 1440.
                assert_eq!(boxes.len(), 1);
                let (x, y, bw, bh, white) = boxes[0];
                assert!(white && x <= w / 2 && w / 2 < x + bw && y <= h / 2 && h / 2 < y + bh);
                assert_eq!((bw, bh), (2 * (h / 720), 2 * (h / 720)));
            }
        }
    }
}

#[cfg(test)]
mod film {
    use super::*;

    /// A walk through the menu as it is drawn, off the game: `LARP_MENU_FILM` names the folder of its frames (raw, four
    /// bytes a pixel, `size.txt` beside them), `LARP_MENU_WALK` the buttons, a letter each (U D L R, S select, B back, T
    /// open or close, W wait). `tools/menu-film.py` makes the pictures and the video.
    #[test]
    #[ignore = "writes a film: needs LARP_MENU_FILM"]
    fn a_walk_through_the_menu() {
        use larp_modmenu::Event as E;
        use std::io::Write;
        let folder = std::path::PathBuf::from(std::env::var_os("LARP_MENU_FILM").expect("LARP_MENU_FILM"));
        let walk = std::env::var("LARP_MENU_WALK").unwrap_or_else(|_| "TWDSB".to_owned());
        std::fs::create_dir_all(&folder).unwrap();
        let (width, height) = size(2);
        std::fs::write(folder.join("size.txt"), format!("{width} {height}")).unwrap();
        let mut out = std::io::BufWriter::new(std::fs::File::create(folder.join("frames.bgra")).unwrap());
        for c in walk.chars() {
            match c {
                'U' => larp_modmenu::handle(E::Up),
                'D' => larp_modmenu::handle(E::Down),
                'L' => larp_modmenu::handle(E::Left),
                'R' => larp_modmenu::handle(E::Right),
                'S' => larp_modmenu::handle(E::Select),
                'B' => larp_modmenu::handle(E::Back),
                'T' => larp_modmenu::handle(E::Toggle),
                _ => {}
            }
            let picture = match larp_modmenu::view() {
                Some(v) => painted(&v, 2, DXGI_FORMAT_B8G8R8A8_UNORM, (width * 4) as usize).unwrap(),
                None => vec![0; (width * height * 4) as usize],
            };
            out.write_all(&picture).unwrap();
        }
    }
}
