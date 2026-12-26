//! LOCAL (VICE SOULS, 14/12/2026, docs/custom/MENU.md): the one character its user picked in the launcher
//! (`LARP_MOD_CHARACTER`, his folder's name). The menu is then made for him alone: his forms or his looks, his commands,
//! his keys; nobody else's. Only CUSTOM BATTLE still offers every character as the opponent. Without the variable the whole
//! menu shows (the one of those who make the mod). Two names joined by `+` (`sukuna+sukunatest`, the player, 20/12: both
//! SUKUNA in one game, to try every attack of each) make it his and the second's: one PLAY line more, the second offered in
//! CUSTOM BATTLE as he would be in his own menu.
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
static SECOND: AtomicUsize = AtomicUsize::new(NOBODY);

/// The one chosen; none: the whole menu.
pub fn who() -> Option<&'static Fighter> {
    let mut at = WHO.load(Ordering::Relaxed);
    if at == UNREAD {
        let names = std::env::var("LARP_MOD_CHARACTER").unwrap_or_default();
        let mut each = names.split('+');
        at = each.next().and_then(named).unwrap_or(NOBODY);
        let second = each.next().and_then(named).filter(|s| *s != at && at != NOBODY).unwrap_or(NOBODY);
        SECOND.store(second, Ordering::Relaxed);
        WHO.store(at, Ordering::Relaxed);
    }
    FIGHTERS.get(at)
}

/// The second one named with him, when two are.
pub fn second() -> Option<&'static Fighter> {
    who()?;
    FIGHTERS.get(SECOND.load(Ordering::Relaxed))
}

/// The menu's title: his name, or both names.
pub(crate) fn title() -> Option<&'static str> {
    static BOTH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let f = who()?;
    Some(match second() {
        Some(g) => BOTH.get_or_init(|| format!("{} + {}", f.name, g.name)).as_str(),
        None => f.name,
    })
}

fn named(folder: &str) -> Option<usize> {
    FIGHTERS.iter().position(|f| f.folder.eq_ignore_ascii_case(folder.trim()))
}

/// Chosen by his folder's name, or nobody (the films, the tests).
pub fn choose(folder: Option<&str>) {
    SECOND.store(NOBODY, Ordering::Relaxed);
    WHO.store(folder.and_then(named).unwrap_or(NOBODY), Ordering::Relaxed);
}

/// Two chosen (the tests).
#[cfg(test)]
pub(crate) fn choose_two(first: &str, other: &str) {
    choose(Some(first));
    SECOND.store(named(other).unwrap_or(NOBODY), Ordering::Relaxed);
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
    // The second named with him: played in his place from here (one is played at a time, `features::one_skin`).
    if let Some(g) = second() {
        rows.push(Row { label: format!("PLAY {}", g.name), kind: Kind::Toggle(toggle(g)) });
    }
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
        // Their files alone have them.
        (PageId::Gameplay, Kind::Setting(SettingId::SceneCameras)) => f.stand.is_some(),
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
                        // (NARUTO HOKAGE's own name says NARUTO.)
                        assert!(!r.label.replace(f.name, "").contains(other.name), "{} in the menu of {}: {p:?}", r.label, f.name);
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
            assert_eq!(who, if f.draft { vec!["GOKU", "VEGETA", "JOTARO", "DIO", "GOJO", "SUKUNA", "NARUTO", "NARUTO HOKAGE", "SASUKE", "SUKUNA (CURSED CLASH MOD)"] } else { vec!["GOKU", "VEGETA", "JOTARO", "DIO", "GOJO", "SUKUNA"] }, "{}", f.name);
        }
        // Both SUKUNA (`sukuna+sukunatest`): each may be played from the first page, the second may be fought too.
        choose_two("sukuna", "sukunatest");
        assert_eq!(title(PageId::Main), "SUKUNA + SUKUNA (CURSED CLASH MOD)");
        assert_eq!(&listed(PageId::Main)[..2], ["PLAY SUKUNA", "PLAY SUKUNA (CURSED CLASH MOD)"]);
        let pages = reached();
        assert!(pages.contains(&PageId::Sukuna) && pages.contains(&PageId::Commands) && pages.contains(&PageId::Battle), "{pages:?}");
        let mut who = Vec::new();
        for _ in 0..FIGHTERS.len() {
            let label = crate::battle::label(crate::battle::WHO);
            if who.contains(&label) {
                break;
            }
            who.push(label);
            crate::battle::step(crate::battle::WHO, 1);
        }
        assert!(who.iter().any(|w| w == "SUKUNA (CURSED CLASH MOD)") && who.iter().any(|w| w == "SUKUNA"), "{who:?}");
        choose(None);
        assert_eq!((title(PageId::Main), listed(PageId::Main)[0].as_str()), ("MENU", "CHARACTERS"));
    }
}
