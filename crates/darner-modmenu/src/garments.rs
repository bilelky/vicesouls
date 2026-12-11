//! Jason's and Lucia's garments for the GARDE-ROBE page, read from a local file outside the repository
//! (`DARNER_MOD_MENU_GARMENTS=<file>`; nothing of the game is stored in the repository): one line per garment,
//! `hash<TAB>slot<TAB>variant<TAB>category<TAB>kind<TAB>label<TAB>owned[<TAB>who]` (hashes in hexadecimal: the item,
//! its wardrobe slot, the variant its outfit element carries; the category one of [`CATEGORIES`]' keys; the kind of piece
//! the page groups by; owned 1 when the character's wardrobe has it; who `j` Jason (the default) or `l` Lucia), lines
//! starting with `#` ignored. Wearing one is temporary: only what the character shows changes (see
//! `docs/custom/MOD_MENU_WARDROBE.md`). Without the file the page says so.

use std::sync::OnceLock;

/// The story's characters the wardrobe dresses, by their index in [`Garment::who`].
pub const CHARACTERS: [&str; 2] = ["JASON", "LUCIA"];

/// The page's categories: the file's key, the label shown.
pub const CATEGORIES: [(&str, &str); 13] = [
    ("hauts", "T-SHIRTS ET DEBARDEURS"),
    ("chemises", "CHEMISES"),
    ("sweats", "SWEATS"),
    ("vestes", "VESTES"),
    ("bas", "PANTALONS ET SHORTS"),
    // Lucia's dresses, skirts and one-piece garments (in the lower layer's slot).
    ("robes", "ROBES ET JUPES"),
    ("chaussures", "CHAUSSURES"),
    ("chapeaux", "CHAPEAUX ET MASQUES"),
    ("lunettes", "LUNETTES"),
    ("bijoux", "MONTRES ET BIJOUX"),
    ("gilets", "GILETS"),
    // Hair styles: of Jason's body layer, the one of his hair's type in place (his own: LA SIENNE).
    ("coiffures", "COIFFURES"),
    // Beards, the same way; RASE (variant 0) takes the beard's place and puts nothing on.
    ("barbes", "BARBES"),
];

/// A garment of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Garment {
    pub hash: u32,
    /// Its wardrobe slot: a garment worn takes the place of the one in the same slot.
    pub slot: u32,
    /// The second word of its outfit element.
    pub variant: u32,
    /// Its index in [`CATEGORIES`].
    pub category: u8,
    /// The kind of piece (T-SHIRT COL ROND, BASKETS...).
    pub kind: String,
    pub label: String,
    /// Whether the character's wardrobe has it.
    pub owned: bool,
    /// Whose it is: its index in [`CHARACTERS`].
    pub who: u8,
}

fn parse(text: &str) -> Vec<Garment> {
    let hex = |s: &str| u32::from_str_radix(s.trim(), 16).ok();
    text.lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 7 {
                return None;
            }
            let category = CATEGORIES.iter().position(|(k, _)| *k == f[3].trim())? as u8;
            let hash = hex(f[0]).filter(|&h| h != 0)?;
            let who = match f.get(7).map(|w| w.trim()) {
                None | Some("j" | "J" | "") => 0,
                Some("l" | "L") => 1,
                Some(_) => return None,
            };
            Some(Garment { hash, slot: hex(f[1])?, variant: hex(f[2])?, category, kind: crate::fit(f[4].trim()), label: crate::fit(f[5].trim()), owned: f[6].trim() == "1", who })
        })
        .collect()
}

/// The garments of the file, in its order.
pub fn garments() -> &'static [Garment] {
    static GARMENTS: OnceLock<Vec<Garment>> = OnceLock::new();
    GARMENTS.get_or_init(|| {
        let text = std::env::var_os("DARNER_MOD_MENU_GARMENTS").and_then(|p| std::fs::read_to_string(p).ok());
        let list = parse(text.as_deref().unwrap_or(""));
        tracing::info!(garments = list.len(), lucia = list.iter().filter(|g| g.who == 1).count(), owned = list.iter().filter(|g| g.owned).count(), "mod menu: wardrobe garments");
        list
    })
}

/// The garments of a character (its index in [`CHARACTERS`]), in the file's order.
pub fn of(who: u8) -> impl Iterator<Item = &'static Garment> {
    garments().iter().filter(move |g| g.who == who)
}

/// The kinds of a character's category, in the file's order, with how many garments each.
pub fn kinds(who: u8, category: u8) -> Vec<(&'static str, usize)> {
    let mut out: Vec<(&'static str, usize)> = Vec::new();
    for g in of(who).filter(|g| g.category == category) {
        match out.iter_mut().find(|(k, _)| *k == g.kind) {
            Some((_, n)) => *n += 1,
            None => out.push((g.kind.as_str(), 1)),
        }
    }
    out
}

/// The garment of the file with this hash (a hash is one character's: their pieces and markers differ).
pub fn find(hash: u32) -> Option<&'static Garment> {
    garments().iter().find(|g| g.hash == hash)
}

/// A character's marker of a category (variant 0: CHAUVE, RASE), which takes the place of the body's piece.
pub fn marker(who: u8, category: u8) -> Option<&'static Garment> {
    of(who).find(|g| g.category == category && g.variant == 0)
}

/// Whose most of these outfit elements are ({item, variant} words; Jason when none is known).
pub fn whose(elements: &[u64]) -> u8 {
    let count = |who: u8| elements.iter().filter(|&&e| find(e as u32).is_some_and(|g| g.who == who)).count();
    u8::from(count(1) > count(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garments_read_by_category() {
        let g = parse("# test\nafec22c6\t025dd593\t44e21c90\thauts\tT-SHIRT COL ROND\tT-SHIRT COL ROND 012/160\t1\n5f119040\t85fc2386\t1e2f0834\tchaussures\tToiles\tToiles 001/013\t0\tj\n12345678\t1\t2\tinconnue\tX\tX\t1\nzz\t1\t2\thauts\tX\tX\t1\n0c6e1c09\t7b3af719\t44e21c90\trobes\tROBE DE SOIREE\tROBE DE SOIREE 005/009\t0\tl\n11111111\t1\t2\thauts\tX\tX\t0\tq\n");
        assert_eq!(g.len(), 3);
        assert_eq!(g[0], Garment { hash: 0xAFEC_22C6, slot: 0x025D_D593, variant: 0x44E2_1C90, category: 0, kind: "T-SHIRT COL ROND".into(), label: "T-SHIRT COL ROND 012/160".into(), owned: true, who: 0 });
        assert_eq!(g[1].kind, "TOILES");
        assert_eq!(g[1].category, 6);
        assert_eq!(g[1].label, "TOILES 001/013");
        assert!(!g[1].owned);
        assert_eq!(g[1].who, 0);
        // Lucia's dress: its own category, hers; an unknown character's line left out.
        assert_eq!((g[2].category, g[2].who), (5, 1));
    }
}
