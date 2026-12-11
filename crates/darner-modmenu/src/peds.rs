//! The game's character models with a name, for PLAYER → GARDES DU CORPS (and MODELE DU JOUEUR, unavailable in this
//! build): a local file of the player's (`DARNER_MOD_MENU_PEDS=<file>`, else `peds.tsv` beside the garments file),
//! one line per model, its 64-bit hash in hexadecimal, a tab, its name. Nothing of the game's is kept in the
//! repository. Without the file, the game adapter's catalogue reading (unnamed) is kept as before.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// Jason's model (GET_ENTITY_MODEL of the player's character, session 2026-11-30_14-04-15_auto): MODELE D ORIGINE.
pub const JASON_MODEL: u64 = 0xFBF1_DAE4_1545_B75D;

/// A character model of the running game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ped {
    pub model: u64,
    /// Its name, as the dot font draws it.
    pub name: String,
}

static PEDS: Mutex<Vec<Ped>> = Mutex::new(Vec::new());
static ASKED: AtomicBool = AtomicBool::new(false);

fn parse(text: &str) -> Vec<Ped> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let (hash, name) = l.split_once('\t')?;
            let model = u64::from_str_radix(hash.trim(), 16).ok().filter(|&m| m != 0)?;
            let name = crate::fit(&name.trim().to_ascii_uppercase());
            (!name.trim().is_empty()).then_some(Ped { model, name })
        })
        .collect()
}

/// The file's list, read once, sorted by name.
fn from_file() -> &'static [Ped] {
    static LIST: OnceLock<Vec<Ped>> = OnceLock::new();
    LIST.get_or_init(|| {
        let path = std::env::var_os("DARNER_MOD_MENU_PEDS")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("DARNER_MOD_MENU_GARMENTS").map(|g| std::path::PathBuf::from(g).with_file_name("peds.tsv")));
        let mut list = path.and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    })
}

/// Whether a model is the law's (police, sheriffs, agents...): left out of the list, a police model made a bodyguard
/// joined the police once the player was wanted (the player, 01/12: an invincible ex-bodyguard shooting at him).
fn is_law(name: &str) -> bool {
    const LAW: [&str; 20] = [
        "COP", "POLICE", "SWAT", "DEPUTY", "SHERIFF", "TROOPER", "OFFICER", "RANGER", "AGENT", "FIB", "DETECTIVE", "PATROL",
        "CORRECTION", "PRISON", "MARSHAL", "BORDER", "NOOSE", "BAILIFF", "SECURITY", "GUARD",
    ];
    LAW.iter().any(|w| name.contains(w))
}

/// The models: the file's, else the game adapter's; the law's left out.
fn all() -> Vec<Ped> {
    let file = from_file();
    let list = if !file.is_empty() { file.to_vec() } else { PEDS.lock().unwrap_or_else(|e| e.into_inner()).clone() };
    list.into_iter().filter(|p| !is_law(&p.name)).collect()
}

/// The game adapter's list (unnamed models of its catalogue): kept sorted by name.
pub fn set_peds(mut list: Vec<Ped>) {
    for p in &mut list {
        p.name = crate::fit(&p.name.to_ascii_uppercase());
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    *PEDS.lock().unwrap_or_else(|e| e.into_inner()) = list;
    crate::touch();
}

/// A model's group: the first letter of its name (digits together).
fn group_of(name: &str) -> String {
    match name.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => c.to_string(),
        _ => "0-9".to_owned(),
    }
}

/// The groups with their count, in name order.
pub(crate) fn groups() -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for p in all() {
        let g = group_of(&p.name);
        match out.last_mut() {
            Some((last, n)) if *last == g => *n += 1,
            _ => out.push((g, 1)),
        }
    }
    out
}

/// The models of group `index` (in `groups()`).
pub(crate) fn of(index: usize) -> Vec<Ped> {
    let Some((g, _)) = groups().into_iter().nth(index) else { return Vec::new() };
    all().into_iter().filter(|p| group_of(&p.name) == g).collect()
}

/// A model's name (its hash when unnamed).
pub fn name_of(model: u64) -> String {
    all().into_iter().find(|p| p.model == model).map_or_else(|| format!("{model:016X}"), |p| p.name)
}

/// Whether the list is there.
pub(crate) fn ready() -> bool {
    !from_file().is_empty() || !PEDS.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

/// Asks the game adapter for its list (the page opened with no file and none yet).
pub(crate) fn ask() {
    if !ready() {
        ASKED.store(true, Ordering::Relaxed);
    }
}

/// Whether the menu asked for the list (once per request).
pub fn asked() -> bool {
    ASKED.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn law_models_left_out() {
        assert!(is_law("DIRTYCOP 01") && is_law("POLICE AMBIENT BV (M)") && is_law("ARMORED SWAT (M)") && is_law("PARK RANGER (F)"));
        assert!(!is_law("ZACH") && !is_law("ABE GONZALES") && !is_law("CISCO BILLYSGANG"));
    }

    #[test]
    fn models_grouped_by_their_first_letter() {
        assert_eq!(group_of("ARMORED SWAT (M)"), "A");
        assert_eq!(group_of("1990 COP"), "0-9");
        let list = parse("# header\nfbf1dae41545b75d\tJason Duval\n0\tNobody\nzz\tBad\n");
        assert_eq!(list, vec![Ped { model: JASON_MODEL, name: "JASON DUVAL".into() }]);
    }
}
