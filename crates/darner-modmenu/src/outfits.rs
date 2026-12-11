//! MES TENUES: looks made in GARDE-ROBE kept in a file of the player's (`DARNER_MOD_MENU_OUTFITS=<file>`, else
//! `outfits.tsv` beside the garments file), never in the game's save: one line per outfit, its name, a tab, then its
//! elements as the game adapter wears them ({item, variant} words in hexadecimal, comma-separated). Put back on, an
//! outfit is a temporary outfit like any look of the wardrobe.

use std::path::PathBuf;
use std::sync::Mutex;

/// A kept outfit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outfit {
    pub name: String,
    pub elements: Vec<u64>,
}

static LIST: Mutex<Option<Vec<Outfit>>> = Mutex::new(None);

fn path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("DARNER_MOD_MENU_OUTFITS") {
        return Some(PathBuf::from(p));
    }
    let garments = PathBuf::from(std::env::var_os("DARNER_MOD_MENU_GARMENTS")?);
    Some(garments.with_file_name("outfits.tsv"))
}

fn parse(text: &str) -> Vec<Outfit> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once('\t')?;
            let elements: Vec<u64> = rest.split(',').filter_map(|w| u64::from_str_radix(w.trim(), 16).ok()).filter(|&w| w != 0).collect();
            (!name.trim().is_empty() && !elements.is_empty()).then(|| Outfit { name: name.trim().to_owned(), elements })
        })
        .collect()
}

fn format(list: &[Outfit]) -> String {
    list.iter()
        .map(|o| format!("{}\t{}\n", o.name, o.elements.iter().map(|e| format!("{e:x}")).collect::<Vec<_>>().join(",")))
        .collect()
}

fn with<T>(f: impl FnOnce(&mut Vec<Outfit>) -> T) -> T {
    let mut guard = LIST.lock().unwrap_or_else(|e| e.into_inner());
    let list = guard.get_or_insert_with(|| path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default());
    f(list)
}

fn write(list: &[Outfit]) -> bool {
    let Some(p) = path() else { return false };
    let tmp = p.with_extension("tsv.tmp");
    std::fs::write(&tmp, format(list)).is_ok() && std::fs::rename(&tmp, &p).is_ok()
}

/// The kept outfits, in the order they were kept.
pub(crate) fn list() -> Vec<Outfit> {
    with(|l| l.clone())
}

/// The look worn now kept under the next free name ("TENUE 3"); its name, or None (nothing worn by the wardrobe, or
/// the file could not be written).
pub(crate) fn keep(who: &str, elements: Vec<u64>) -> Option<String> {
    if elements.is_empty() {
        return None;
    }
    with(|l| {
        // Named for whose it is (put back on, it goes to the character whose pieces it holds).
        let name = (1..).map(|n| format!("{who} {n}")).find(|n| !l.iter().any(|o| &o.name == n)).unwrap_or_default();
        l.push(Outfit { name: name.clone(), elements });
        if write(l) {
            Some(name)
        } else {
            l.pop();
            None
        }
    })
}

/// Outfit `index` taken out of the file; its name.
pub(crate) fn delete(index: usize) -> Option<String> {
    with(|l| {
        if index >= l.len() {
            return None;
        }
        let gone = l.remove(index);
        write(l).then_some(gone.name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outfits_read_back_as_written() {
        let list = vec![
            Outfit { name: "TENUE 1".into(), elements: vec![0x339e_bdba_7d49_e472, 0x1234] },
            Outfit { name: "TENUE 2".into(), elements: vec![0xabc] },
        ];
        assert_eq!(parse(&format(&list)), list);
        assert!(parse("sans tab\nX\t\n\tff\n").is_empty(), "lines without a name or elements are left out");
    }
}
