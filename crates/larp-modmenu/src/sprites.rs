//! LOCAL (SUKUNA, 11/12/2026): the sprite sheet of the effects drawn in the scene (`scene::ORB_SPRITE`): one file
//! (`.vspr`, tools/pack-sprites.py, from the San Andreas mod's PNG effect textures the player allowed) that the
//! drawing uploads whole and whose table its shader reads. Found at `LARP_MOD_SPRITES`, else
//! `characters\sukuna\fx\sprites.vspr` beside the models. Read once, when first asked for.

use std::collections::HashMap;
use std::sync::OnceLock;

/// A sound sprite sheet: its bytes as the card gets them, and each name's index.
pub struct Sheet {
    pub bytes: Vec<u8>,
    names: HashMap<String, u32>,
}

impl Sheet {
    /// A `.vspr`, checked: every sprite's pixels lie inside the file (the shader reads where the table says).
    pub fn parse(bytes: Vec<u8>) -> Result<Sheet, String> {
        let u = |at: usize| bytes.get(at..at + 4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).ok_or("short file");
        if bytes.get(..4) != Some(b"VSPR") || u(4)? != 1 {
            return Err("not a VSPR version 1".into());
        }
        let count = u(8)? as usize;
        if count == 0 || count > 4096 {
            return Err(format!("{count} sprites"));
        }
        let first = 12 + count * 40;
        let mut names = HashMap::new();
        for i in 0..count {
            let (at, wh) = (u(12 + i * 8)? as usize, u(16 + i * 8)?);
            let (w, h) = ((wh & 0xFFFF) as usize, (wh >> 16) as usize);
            if w == 0 || h == 0 || w > 2048 || h > 2048 || at % 4 != 0 || at < first || at + w * h * 4 > bytes.len() {
                return Err(format!("sprite {i}: {w} x {h} at {at} of {}", bytes.len()));
            }
            let name = bytes.get(12 + count * 8 + i * 32..12 + count * 8 + (i + 1) * 32).ok_or("short names")?;
            let name = String::from_utf8_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(32)]).into_owned();
            names.insert(name, i as u32);
        }
        Ok(Sheet { bytes, names })
    }

    /// `other`'s sprites after these: the first of them is the one numbered as this sheet's count was. A name both have stays
    /// this one's.
    pub fn join(&mut self, other: &Sheet) -> u32 {
        let table = |b: &[u8], n: usize, shift: usize| -> Vec<u8> {
            (0..n).flat_map(|i| {
                let at = 12 + i * 8;
                let from = u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize + shift;
                [&(from as u32).to_le_bytes()[..], &b[at + 4..at + 8]].concat()
            }).collect()
        };
        let (n, m) = (self.count() as usize, other.count() as usize);
        let (mine, its) = (12 + n * 40, 12 + m * 40);
        // The pixels on a four bytes' boundary, as the files have them.
        let pad = (4 - (self.bytes.len() - mine) % 4) % 4;
        let first = 12 + (n + m) * 40;
        let mut bytes = [b"VSPR".as_slice(), &1u32.to_le_bytes(), &((n + m) as u32).to_le_bytes()].concat();
        bytes.extend(table(&self.bytes, n, first - mine));
        bytes.extend(table(&other.bytes, m, first + self.bytes.len() - mine + pad - its));
        bytes.extend_from_slice(&self.bytes[12 + n * 8..mine]);
        bytes.extend_from_slice(&other.bytes[12 + m * 8..its]);
        bytes.extend_from_slice(&self.bytes[mine..]);
        bytes.resize(bytes.len() + pad, 0);
        bytes.extend_from_slice(&other.bytes[its..]);
        for (name, i) in &other.names {
            self.names.entry(name.clone()).or_insert(i + n as u32);
        }
        self.bytes = bytes;
        n as u32
    }

    pub fn count(&self) -> u32 {
        u32::from_le_bytes(self.bytes[8..12].try_into().unwrap())
    }

    pub fn index(&self, name: &str) -> Option<u32> {
        self.names.get(name).copied()
    }
}

fn path() -> Option<std::path::PathBuf> {
    if let Some(v) = std::env::var_os("LARP_MOD_SPRITES").filter(|v| !v.is_empty()) {
        return Some(v.into());
    }
    Some(crate::characters::root()?.join("sukuna").join("fx").join("sprites.vspr"))
}

/// The sheet, read once; `None` when there is none or it is not sound.
pub fn sheet() -> Option<&'static Sheet> {
    static SHEET: OnceLock<Option<Sheet>> = OnceLock::new();
    SHEET
        .get_or_init(|| {
            let p = path()?;
            match std::fs::read(&p).map_err(|e| e.to_string()).and_then(Sheet::parse) {
                Ok(s) => {
                    tracing::info!(path = %p.display(), sprites = s.names.len(), bytes = s.bytes.len(), "mod menu: sprite sheet read");
                    Some(s)
                }
                Err(err) => {
                    tracing::warn!(path = %p.display(), %err, "mod menu: sprite sheet not read");
                    None
                }
            }
        })
        .as_ref()
}

/// Has the sheet read by a thread of its own, once: the menu opens, a character may be chosen next, and reading its
/// hundreds of megabytes then held the picture still (0.3 s in the player's session, 13/12).
pub fn read_ahead() {
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        let _ = std::thread::Builder::new().name("vicesouls-sprites".into()).spawn(|| sheet().is_some());
    });
}

/// A sprite for the scene's `orbs`: `name` drawn `half` metres from its centre to the end of its longer side, tinted
/// by `colour` at `strength`, lying in the plane across `axis` (zero: facing the camera, upright), turned by `roll`
/// radians in that plane; `solid`: blended over the scene (blood, smoke), else its light added (flames, slashes).
/// `None` when the sheet or the sprite is not there (nothing is drawn).
pub fn orb(name: &str, centre: [f32; 3], half: f32, colour: [f32; 3], strength: f32, axis: [f32; 3], roll: f32, solid: bool) -> Option<[f32; crate::scene::ORB_FLOATS]> {
    let id = sheet()?.index(name)?;
    Some([
        centre[0], centre[1], centre[2], half, colour[0], colour[1], colour[2], strength, crate::scene::ORB_SPRITE, if solid { 1.0 } else { 0.0 }, 1.0, id as f32, axis[0], axis[1],
        axis[2], roll,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet_bytes() -> Vec<u8> {
        let mut b = b"VSPR".to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&2u32.to_le_bytes());
        let first = 12 + 2 * 40;
        b.extend_from_slice(&(first as u32).to_le_bytes());
        b.extend_from_slice(&[2, 0, 1, 0]); // 2 x 1
        b.extend_from_slice(&((first + 8) as u32).to_le_bytes());
        b.extend_from_slice(&[1, 0, 1, 0]); // 1 x 1
        for n in ["slash", "fire_1"] {
            let mut name = n.as_bytes().to_vec();
            name.resize(32, 0);
            b.extend_from_slice(&name);
        }
        b.extend_from_slice(&[255; 12]);
        b
    }

    #[test]
    fn two_sheets_joined_keep_every_pixel_where_the_table_says() {
        let (mut a, mut other) = (Sheet::parse(sheet_bytes()).unwrap(), sheet_bytes());
        let n = other.len();
        other[n - 12..].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        let b = Sheet::parse(other).unwrap();
        assert_eq!(a.join(&b), 2);
        // Checked again as a file is, and each sprite's pixels its own.
        let joined = Sheet::parse(a.bytes.clone()).unwrap();
        assert_eq!((joined.count(), a.index("slash"), a.bytes.len()), (4, Some(0), 12 + 4 * 40 + 24));
        let pixels = |i: usize| {
            let at = u32::from_le_bytes(a.bytes[12 + i * 8..16 + i * 8].try_into().unwrap()) as usize;
            a.bytes[at..at + 4].to_vec()
        };
        assert_eq!((pixels(1), pixels(2), pixels(3)), (vec![255; 4], vec![1, 2, 3, 4], vec![9, 10, 11, 12]));
    }

    #[test]
    fn a_sheet_names_its_sprites_and_refuses_pixels_outside_the_file() {
        let s = Sheet::parse(sheet_bytes()).unwrap();
        assert_eq!((s.index("slash"), s.index("fire_1"), s.index("none")), (Some(0), Some(1), None));
        let mut short = sheet_bytes();
        short.truncate(short.len() - 4);
        assert!(Sheet::parse(short).is_err());
        let mut odd = sheet_bytes();
        odd[12] += 2; // an offset off the 4-byte grid
        assert!(Sheet::parse(odd).is_err());
    }
}
