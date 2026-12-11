//! LOCAL (29/11/2026): the player's mod menu (`darner-modmenu`) drawn onto the picture, as the settings menu is
//! (`menu.rs`): its lines painted in dot letters on the CPU only when they change, put in an upload buffer, copied to
//! a buffer of the card and from it onto the swap chain's back buffer at present time. After the title's frame and
//! its HUD, so DLSS Frame Generation (fed the title's picture without HUD) takes it for interface, not for scene.
//!
//! Closed (or `DARNER_MOD_MENU` unset): nothing is recorded and nothing is painted; the buffers are made the first
//! time the menu opens and kept. The box is opaque (a copy, not a blend); its size follows the picture's height
//! (1 at 540 lines, 2 at 1080…) times the menu's own size setting, and it sits left, centre or right.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::font::glyph;
use crate::host::{Host, HostList, transition};
use darner_modmenu::{Anchor, Style, View};

const GLYPH: (u32, u32) = (5, 7);
const CELL: (u32, u32) = (6, 9);
const RIM: u32 = 4;
const UPLOADS: usize = 4;
const COLUMNS: u32 = darner_modmenu::COLUMNS as u32;
const LINES: u32 = (3 + darner_modmenu::ROWS + 2) as u32;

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
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>()?;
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
    /// GOJO's crosshair's buffer, and a format it could not be made for (not tried again).
    crosshair: Option<Crosshair>,
    crosshair_failed: Option<DXGI_FORMAT>,
}

impl ModMenu {
    pub(super) fn new() -> ModMenu {
        // Read once now: unset, every later frame costs one cached check.
        let _ = darner_modmenu::enabled();
        ModMenu { buffers: None, painted: 0, failed: false, crosshair: None, crosshair_failed: None }
    }

    /// Records the copy of the box onto `back` (in the copy-destination state), only while the menu is open; GOJO's
    /// crosshair under it while SKIN GOJO is on.
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if darner_modmenu::enabled() && crosshair_wanted() {
            self.draw_crosshair(host, list, back, (width, height), format);
        }
        if self.failed || !darner_modmenu::enabled() || !darner_modmenu::is_open() {
            return;
        }
        if let Some(line) = super::menu::fps_text() {
            darner_modmenu::set_status(&line);
        }
        let Some(view) = darner_modmenu::view() else { return };
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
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
        let (w, h) = size(scale);
        let (w, h) = (w.min(width), h.min(height));
        let margin = 16 * base;
        let x = match view.anchor {
            Anchor::Left => margin.min(width - w),
            Anchor::Center => (width - w) / 2,
            Anchor::Right => width.saturating_sub(w + margin),
        };
        let y = ((height - h) / 6).min(height - h);
        let list = &list.list;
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

impl ModMenu {
    fn draw_crosshair(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.crosshair_failed == Some(format) {
            return;
        }
        if self.crosshair.as_ref().is_none_or(|c| c.format != format) {
            // The old one may still be read by a frame in flight: kept, as the menu's buffers are.
            std::mem::forget(self.crosshair.take());
            self.crosshair = Crosshair::new(host, format);
            if self.crosshair.is_none() {
                tracing::warn!(?format, "mod menu: no crosshair for this swap chain's format; not drawn");
                self.crosshair_failed = Some(format);
                return;
            }
        }
        let Some(c) = &self.crosshair else { return };
        let list = &list.list;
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
}

/// GOJO's crosshair (10/12, the player: "quand je coche skin Gojo activé, il faut un crosshair pour qu'on voie où je
/// tire les rouges, bleus, violets ; activé tant que c'est coché"): at the picture's centre, where the techniques aim
/// (along the rendered camera's view, `gojo_aim_point`). A white dot only, 2 pixels square at 720 lines, 4 at 1440 (the
/// first one's four arms and black outlines were too big, the player, 10/12 night: "mets juste un point blanc"). Drawn as the
/// menu is, by copies from a small buffer of two solid colours (no blend, no shader, nothing made per frame): over the
/// title's frame and its HUD, under the menu's box.
fn crosshair_wanted() -> bool {
    darner_modmenu::features::on(darner_modmenu::features::Feature::GojoSkin)
}

/// The two colours' rows in the crosshair's buffer, each this many pixels square: black first, then white.
const SOLID: u32 = 64;

struct Crosshair {
    format: DXGI_FORMAT,
    pitch: u32,
    upload: ID3D12Resource,
}

impl Crosshair {
    fn new(host: &Host, format: DXGI_FORMAT) -> Option<Crosshair> {
        let black = pixel(format, [0x00, 0x00, 0x00])?;
        let white = pixel(format, [0xFF, 0xFF, 0xFF])?;
        let bytes = black.len();
        let pitch = (SOLID * bytes as u32).next_multiple_of(256);
        let size = u64::from(pitch) * u64::from(2 * SOLID);
        let (upload, at) = host.upload_buffer(size)?;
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
