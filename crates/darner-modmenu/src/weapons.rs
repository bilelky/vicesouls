//! The weapon collections and the weapons the WEAPONS page offers, read from a local file outside the repository
//! (`DARNER_MOD_MENU_WEAPONS=<file>`; nothing of the game is stored in the repository): one line per entry,
//! `collection<TAB>hash<TAB>label` or `weapon<TAB>hash<TAB>label[<TAB>collection]`, the hashes as hexadecimal (a
//! weapon's is the title's weaponspec, the Girardi ES9's 0x362C337E, what HAS_PED_GOT_WEAPON and
//! SET_CURRENT_PED_WEAPON take; its collection, when there is one, is the title's weapon collection holding one of
//! its presets, the only thing the title's give takes: the Duke 556 through 0x052A9DFF), then its pickup tag (one of
//! the title's weapon pickups, CREATE_PICKUP's first argument: the weapon put on the ground in front of the
//! character; `-` or nothing for none), then its category (the weaponspec's group: `pistol`, `revolver`, `smg`,
//! `autorifle`, `tacrifle`, `shotgun`, `sniper`, `heavy`, `thrown`, `melee`, `tool`, `vehicle`, `other`). Without the file
//! the pages say so.

use std::sync::OnceLock;

/// An entry of the file: its hash, its label as the dot font draws it, and for a weapon the collection that gives
/// it and its pickup tag (0: none known).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub hash: u32,
    pub label: String,
    pub give: u32,
    pub pickup: u32,
    /// Its category's index in [`KINDS`] (the last one, AUTRES, when unknown).
    pub kind: u8,
}

/// The weapon categories, in the order the pages show them: the file's key, the label.
pub const KINDS: [(&str, &str); 12] = [
    ("pistol", "PISTOLETS"),
    ("revolver", "REVOLVERS"),
    ("smg", "MITRAILLETTES"),
    ("autorifle", "FUSILS D ASSAUT"),
    ("tacrifle", "FUSILS TACTIQUES"),
    ("shotgun", "FUSILS A POMPE"),
    ("sniper", "FUSILS DE PRECISION"),
    ("heavy", "ARMES LOURDES"),
    ("thrown", "EXPLOSIFS ET LANCERS"),
    ("melee", "CORPS A CORPS"),
    ("tool", "OUTILS"),
    ("other", "AUTRES"),
];

struct Lists {
    collections: Vec<Entry>,
    weapons: Vec<Entry>,
    outfits: Vec<Entry>,
}

fn lists() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| {
        let text = std::env::var_os("DARNER_MOD_MENU_WEAPONS").and_then(|p| std::fs::read_to_string(p).ok());
        let lists = parse(text.as_deref().unwrap_or(""));
        tracing::info!(collections = lists.collections.len(), weapons = lists.weapons.len(), outfits = lists.outfits.len(), "mod menu: weapon and outfit lists");
        lists
    })
}

fn parse(text: &str) -> Lists {
    let mut out = Lists { collections: Vec::new(), weapons: Vec::new(), outfits: Vec::new() };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut f = line.split('\t');
        let (Some(kind), Some(hash), Some(label)) = (f.next(), f.next(), f.next()) else { continue };
        let Ok(hash) = u32::from_str_radix(hash.trim().trim_start_matches("0x").trim_start_matches("0X"), 16) else { continue };
        let mut more = || f.next().and_then(|g| u32::from_str_radix(g.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok()).unwrap_or(0);
        let give = more();
        let pickup = more();
        let key = f.next().map(str::trim).unwrap_or("");
        let group = KINDS.iter().position(|(k, _)| *k == key).unwrap_or(KINDS.len() - 1) as u8;
        let entry = Entry { hash, label: crate::fit(&label.to_ascii_uppercase()), give, pickup, kind: group };
        match kind.trim() {
            "collection" => out.collections.push(entry),
            "weapon" => out.weapons.push(entry),
            "outfit" => out.outfits.push(entry),
            _ => {}
        }
    }
    out
}

/// The weapon collections of the file (each one gives the character its weapons, replacing the ones it has).
pub fn collections() -> &'static [Entry] {
    &lists().collections
}

/// The player's outfit slots of the file (saved outfits, swimwear, workout wear...: the title's outfit items).
pub fn outfits() -> &'static [Entry] {
    &lists().outfits
}

/// The weapons of the file (each one equipped if the character has it, given through its collection).
pub fn weapons() -> &'static [Entry] {
    &lists().weapons
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapon_lists_read() {
        let l = parse("# a test\ncollection\tF2B974F6\tSwat\nweapon\t0x12345678\tA pistol\nweapon\t298D4E30\tDuke 556\t052A9DFF\t027F94DC\nweapon\t13A8DC79\tLaird\t-\t0A0D255D\tshotgun\nweapon\tzz\tbad\nother\t1\tx\n");
        assert_eq!(l.collections, vec![Entry { hash: 0xF2B9_74F6, label: "SWAT".into(), give: 0, pickup: 0, kind: 11 }]);
        assert_eq!(l.weapons.len(), 3);
        assert_eq!(l.weapons[1].pickup, 0x027F_94DC);
        assert_eq!((l.weapons[2].give, l.weapons[2].pickup), (0, 0x0A0D_255D));
        assert_eq!(KINDS[l.weapons[2].kind as usize].1, "FUSILS A POMPE");
        assert_eq!(KINDS[l.weapons[1].kind as usize].1, "AUTRES");
        assert_eq!(l.weapons[0].hash, 0x1234_5678);
        assert_eq!(l.weapons[0].give, 0);
        assert_eq!(l.weapons[1].give, 0x052A_9DFF);
    }
}
