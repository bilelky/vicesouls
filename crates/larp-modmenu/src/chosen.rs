//! LOCAL (VICE SOULS, 14/12/2026, docs/custom/MENU.md): the one character its user picked in the launcher
//! (`LARP_MOD_CHARACTER`, his folder's name). The menu is then made for him alone: his forms or his looks, his commands,
//! his keys; nobody else's. Only CUSTOM BATTLE still offers every character as the opponent. Without the variable the whole
//! menu shows (the one of those who make the mod).
//!
//! He is played by himself a few seconds after the game has its character, once: the menu's first line gives the game's own
//! back, and takes him again.

use crate::features::{self, Feature};
use crate::fighters::{FIGHTERS, Fighter};
use crate::pages::{ActionId, InfoId, Item, Kind, PageId, Row, SettingId, ToggleId, page};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const UNREAD: usize = usize::MAX;
const NOBODY: usize = usize::MAX - 1;
static WHO: AtomicUsize = AtomicUsize::new(UNREAD);

/// The one chosen; none: the whole menu.
pub fn who() -> Option<&'static Fighter> {
    let mut at = WHO.load(Ordering::Relaxed);
    if at == UNREAD {
        at = std::env::var("LARP_MOD_CHARACTER").ok().and_then(|v| named(&v)).unwrap_or(NOBODY);
        WHO.store(at, Ordering::Relaxed);
    }
    FIGHTERS.get(at)
}

fn named(folder: &str) -> Option<usize> {
    FIGHTERS.iter().position(|f| f.folder.eq_ignore_ascii_case(folder.trim()))
}

/// Chosen by his folder's name, or nobody (the films, the tests).
pub fn choose(folder: Option<&str>) {
    WHO.store(folder.and_then(named).unwrap_or(NOBODY), Ordering::Relaxed);
}

/// What plays him in the menu, and what says whether he is.
pub(crate) fn toggle(f: &Fighter) -> ToggleId {
    f.skin.map_or(ToggleId::Fighter(f.at() as u8), ToggleId::Feature)
}

/// How long the game has its character, alive, without a pause in its scripts (a loading), before he takes its place.
const SETTLES_MS: u64 = 4_000;
const PAUSE_MS: u64 = 1_000;
const DONE: u64 = u64::MAX;
static SINCE: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);

/// Whether he is still to be played.
pub fn waits() -> bool {
    SINCE.load(Ordering::Relaxed) != DONE
}

/// Told while the game has its character, the clock in milliseconds: he is played, once.
pub fn arrives(now: u64) {
    let since = SINCE.load(Ordering::Relaxed);
    if since == DONE {
        return;
    }
    let Some(f) = who().filter(|f| f.there()) else {
        SINCE.store(DONE, Ordering::Relaxed);
        return;
    };
    let last = LAST.swap(now, Ordering::Relaxed);
    if since == 0 || now < since || now.saturating_sub(last) > PAUSE_MS {
        SINCE.store(now.max(1), Ordering::Relaxed);
    } else if now - since >= SETTLES_MS {
        SINCE.store(DONE, Ordering::Relaxed);
        if !features::skin_on() {
            plays(f, true);
            tracing::info!(who = f.name, "mod menu: the character chosen in the launcher is played");
        }
    }
}

/// He is played, or the game's own character is again.
pub(crate) fn plays(f: &Fighter, on: bool) {
    match f.skin {
        Some(skin) => {
            features::set(skin, on);
            features::one_skin(skin, on);
            features::settle();
        }
        None if features::plays_fighter(f.at()) != on => {
            features::play_fighter(f.at());
        }
        None => {}
    }
}

/// The main page made for him.
pub(crate) fn main(f: &Fighter) -> Vec<Row> {
    let mut rows = vec![Row { label: format!("PLAY {}", f.name), kind: Kind::Toggle(toggle(f)) }];
    let mut add = |items: &[Item]| rows.extend(items.iter().map(|i| Row { label: i.label.to_owned(), kind: i.kind }));
    match f.skin {
        Some(skin) => {
            let look = if skin == Feature::GojoSkin { SettingId::GojoLook } else { SettingId::SukunaLook };
            add(&[Item { label: "HIS LOOK", kind: Kind::Setting(look) }, page("TECHNIQUES", if skin == Feature::GojoSkin { PageId::Gojo } else { PageId::Sukuna })]);
        }
        None if f.costumes() => add(&[page("OUTFITS", PageId::Appearance), page("COMMANDS", PageId::Commands)]),
        None => add(&[page("TRANSFORMATIONS", PageId::Transformations), page("COMMANDS", PageId::Commands)]),
    }
    add(&[page("CUSTOM BATTLE", PageId::Battle)]);
    if f.skin.is_some() {
        // In a battle he has the fighters' commands (`features::settle`).
        add(&[page("BATTLE COMMANDS", PageId::Commands)]);
    }
    add(&[page("GAMEPLAY", PageId::Gameplay)]);
    if f.skin.is_none() {
        if !f.costumes() {
            add(&[page("APPEARANCE", PageId::Appearance)]);
        }
        add(&[page("SOUND AND VOICES", PageId::GokuVolumes)]);
    }
    add(&[page("KEYS", PageId::Keys(keys(f))), page("SETTINGS", PageId::Settings), page("ABOUT", PageId::About), Item { label: "CLOSE", kind: Kind::Action(ActionId::Close) }]);
    rows
}

/// Whose keys are his.
pub(crate) fn keys(f: &Fighter) -> u8 {
    match f.skin {
        Some(Feature::GojoSkin) => crate::keys::GOJO_AT,
        Some(_) => crate::keys::SUKUNA_AT,
        None => crate::keys::GOKU_AT,
    }
}

/// Whether a line of `page` is for him: those of the others, and those his main page has already, are left out.
pub(crate) fn concerns(f: &Fighter, on: PageId, kind: Kind) -> bool {
    let engine = f.skin.is_none();
    match (on, kind) {
        (PageId::Settings, Kind::Page(p)) => p == PageId::GokuControls,
        (PageId::Appearance, Kind::Setting(SettingId::GojoLook | SettingId::SukunaLook)) => false,
        // The models of before his BT3 files: GOKU's alone.
        (PageId::Appearance, Kind::Setting(SettingId::GokuModel)) => f.ours && engine,
        // The Stand's user has no aura.
        (PageId::Appearance, Kind::Setting(SettingId::GokuAura)) => f.stand.is_none(),
        (PageId::Gameplay, Kind::Toggle(ToggleId::GodMode | ToggleId::Feature(_)) | Kind::Action(ActionId::ResetAll)) => true,
        (PageId::Gameplay, Kind::Setting(SettingId::GokuStrict)) => f.at() == 0,
        (PageId::Gameplay, _) => engine,
        (PageId::Gojo | PageId::Sukuna, Kind::Toggle(ToggleId::GodMode | ToggleId::Feature(Feature::GojoSkin | Feature::SukunaSkin | Feature::NoRagdoll))) => false,
        (PageId::Gojo | PageId::Sukuna, Kind::Setting(_) | Kind::Page(_) | Kind::Action(ActionId::ResetAll)) => false,
        (PageId::About, Kind::Toggle(ToggleId::Advanced)) => false,
        (PageId::About, Kind::Info(InfoId::Played)) => true,
        _ => true,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::pages::{rows, title};

    fn listed(on: PageId) -> Vec<String> {
        rows(on).into_iter().map(|r| r.label).collect()
    }

    /// Every page reached from the main one, each once.
    fn reached() -> Vec<PageId> {
        let mut all = vec![PageId::Main];
        let mut i = 0;
        while i < all.len() {
            for r in rows(all[i]) {
                if let Kind::Page(p) = r.kind
                    && !all.contains(&p)
                {
                    all.push(p);
                }
            }
            i += 1;
        }
        all
    }

    /// Called by the menu's tests, which hold what is the whole program's.
    pub(crate) fn each_has_a_menu_of_his_own() {
        for f in &FIGHTERS {
            choose(Some(f.folder));
            assert_eq!(title(PageId::Main), f.name);
            assert_eq!(listed(PageId::Main)[0], format!("PLAY {}", f.name));
            let pages = reached();
            assert!(!pages.iter().any(|p| matches!(p, PageId::Characters | PageId::Advanced | PageId::Player | PageId::Extras)), "{}: {pages:?}", f.name);
            assert!(pages.contains(&PageId::Battle) && pages.contains(&PageId::Keys(keys(f))), "{}", f.name);
            assert_eq!(pages.iter().filter(|p| matches!(p, PageId::Keys(_))).count(), 1, "{}: his keys alone", f.name);
            for other in FIGHTERS.iter().filter(|x| x.at() != f.at()) {
                for p in &pages {
                    for r in rows(*p) {
                        assert!(!r.label.contains(other.name), "{} in the menu of {}: {p:?}", r.label, f.name);
                        assert!(r.kind != Kind::Toggle(toggle(other)) && !matches!(r.kind, Kind::Toggle(ToggleId::Form(i)) if !f.range().contains(&(i as usize))), "{:?} in the menu of {}", r.kind, f.name);
                    }
                }
            }
            for p in &pages {
                assert!(!rows(*p).is_empty(), "{}: {p:?} is empty", f.name);
            }
            // Everyone ready can be fought, whoever is played.
            let mut who = Vec::new();
            for _ in 0..FIGHTERS.len() {
                let label = crate::battle::label(crate::battle::WHO);
                if who.contains(&label) {
                    break;
                }
                who.push(label);
                crate::battle::step(crate::battle::WHO, 1);
            }
            assert_eq!(who, if f.draft { vec!["GOKU", "VEGETA", "JOTARO", "DIO", "GOJO", "SUKUNA"] } else { vec!["GOKU", "VEGETA", "GOJO", "SUKUNA"] }, "{}", f.name);
        }
        choose(None);
        assert_eq!((title(PageId::Main), listed(PageId::Main)[0].as_str()), ("MENU", "CHARACTERS"));
    }
}
