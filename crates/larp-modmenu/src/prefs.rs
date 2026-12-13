//! LOCAL (VICE SOULS, 12/12/2026): how the player wants GOKU, kept from one game to the next in
//! `characters\goku\goku.toml` (written by the menu, read once): how loud each family of his sounds is, whose sounds
//! he has, whose effects, his ki counted or not, his KAMEHAMEHA. A launch setting (`LARP_GOKU_...`) wins over the file.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// The families of his sounds: the key in the file, the name in the menu. The first is over all the others.
pub const FAMILIES: [(&str, &str); 10] = [
    ("general", "ALL THE FIGHTERS"),
    ("voices", "VOICES"),
    ("cries", "FIGHT CRIES"),
    ("effects", "SOUND EFFECTS"),
    ("impacts", "BLOWS"),
    ("explosions", "EXPLOSIONS"),
    ("charge", "KI RECHARGE"),
    ("auras", "AURAS"),
    ("flight", "FLIGHT"),
    ("beams", "BEAMS"),
];

/// A family of sounds, by its place in [`FAMILIES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Voices = 1,
    Cries,
    Effects,
    Impacts,
    Explosions,
    Charge,
    Auras,
    Flight,
    Beams,
}

impl Family {
    pub const ALL: [Family; 9] = [Family::Voices, Family::Cries, Family::Effects, Family::Impacts, Family::Explosions, Family::Charge, Family::Auras, Family::Flight, Family::Beams];

    pub fn named(key: &str) -> Option<Family> {
        Family::ALL.into_iter().find(|f| FAMILIES[*f as usize].0 == key)
    }

    /// Somebody's voice: it has a language.
    pub fn speaks(self) -> bool {
        matches!(self, Family::Voices | Family::Cries)
    }
}

/// Half as loud as before, all families even (the player, 12/12: "une diminution d'environ 50 %").
const FIRST: [u8; FAMILIES.len()] = [50, 100, 100, 100, 100, 100, 100, 100, 100, 100];
const MOST: u8 = 150;
static VOLUMES: [AtomicU8; FAMILIES.len()] = [const { AtomicU8::new(u8::MAX) }; FAMILIES.len()];

fn path() -> Option<PathBuf> {
    // The name is from before there was another fighter; what he chose there serves them all.
    Some(crate::fighters::home()?.join("goku.toml"))
}

fn table(path: &Path) -> toml::Table {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.parse().unwrap_or_else(|err| {
        tracing::warn!(path = %path.display(), %err, "mod menu: GOKU, settings not read");
        toml::Table::new()
    })
}

fn read() -> &'static toml::Table {
    static FILE: OnceLock<toml::Table> = OnceLock::new();
    FILE.get_or_init(|| path().map(|p| table(&p)).unwrap_or_default())
}

/// What was chosen for `key`: the launch setting `env`, else the file's.
pub(crate) fn chosen(env: &str, key: &str) -> Option<String> {
    std::env::var(env).ok().filter(|v| !v.trim().is_empty()).or_else(|| Some(read().get("goku")?.get(key)?.as_str()?.to_owned())).map(|v| v.trim().to_ascii_lowercase())
}

/// The key chosen for the command `name` (`[keys]` of the file).
pub(crate) fn key(name: &str) -> Option<String> {
    Some(read().get("keys")?.get(name)?.as_str()?.to_owned())
}

/// Where the panel stands, as a share of the picture (`[hud]` of the file): its left side, its bottom, its size.
pub(crate) fn hud(name: &str, first: f32, least: f32, most: f32) -> f32 {
    let v = read().get("hud").and_then(|t| t.get(name)).and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64)));
    v.map_or(first, |v| v as f32).clamp(least, most)
}

fn percent(of: &toml::Table, i: usize) -> u8 {
    of.get("volume").and_then(|v| v.get(FAMILIES[i].0)).and_then(|v| v.as_integer()).map_or(FIRST[i], |v| v.clamp(0, MOST.into()) as u8)
}

/// How loud the family at `i` is, in hundredths.
pub fn volume(i: usize) -> u8 {
    let Some(v) = VOLUMES.get(i) else { return 100 };
    if v.load(Ordering::Relaxed) == u8::MAX {
        v.store(percent(read(), i), Ordering::Relaxed);
    }
    v.load(Ordering::Relaxed)
}

/// What a sound of `family` is multiplied by, over its own loudness.
pub fn gain(family: Family) -> f32 {
    f32::from(volume(0)) * f32::from(volume(family as usize)) / 10_000.0
}

pub(crate) fn step_volume(i: usize, step: i32) {
    VOLUMES[i].store((i32::from(volume(i)) + 10 * step.signum()).clamp(0, MOST.into()) as u8, Ordering::Relaxed);
    save();
}

/// How bright his aura is, in hundredths of what the first game's numbers give in the title's light: the player, 12/12:
/// "réduire l'intensité maximale à environ 50 à 60 %".
const AURA_FIRST: u8 = 55;
/// What the aura is at first, for a look whose own strength was chosen with it.
pub const AURA_USUAL: f32 = AURA_FIRST as f32 / 100.0;
const AURA: (u8, u8, u8) = (10, 150, 5);
static AURA_NOW: AtomicU8 = AtomicU8::new(u8::MAX);

fn aura_in(of: &toml::Table) -> u8 {
    of.get("look").and_then(|v| v.get("aura")).and_then(|v| v.as_integer()).map_or(AURA_FIRST, |v| v.clamp(AURA.0.into(), AURA.1.into()) as u8)
}

pub fn aura_percent() -> u8 {
    if AURA_NOW.load(Ordering::Relaxed) == u8::MAX {
        let said = std::env::var("LARP_GOKU_AURA").ok().and_then(|v| v.trim().parse::<u8>().ok()).map(|v| v.clamp(AURA.0, AURA.1));
        AURA_NOW.store(said.unwrap_or_else(|| aura_in(read())), Ordering::Relaxed);
    }
    AURA_NOW.load(Ordering::Relaxed)
}

pub fn aura() -> f32 {
    f32::from(aura_percent()) / 100.0
}

pub(crate) fn step_aura(step: i32) {
    AURA_NOW.store((i32::from(aura_percent()) + i32::from(AURA.2) * step.signum()).clamp(AURA.0.into(), AURA.1.into()) as u8, Ordering::Relaxed);
    save();
}

/// The file as it stands now.
fn written() -> String {
    let mut out = String::from("# GOKU's settings, written by the menu (F4). Volumes in hundredths, 0 to 150; general is over all the others.\n");
    out += "[volume]\n";
    for (i, (key, _)) in FAMILIES.iter().enumerate() {
        out += &format!("{key} = {}\n", volume(i));
    }
    out += &format!("\n# How bright his aura is, in hundredths of the first game's: 10 to 150.\n[look]\naura = {}\n", aura_percent());
    out += "\n[goku]\n";
    for (key, value) in crate::features::goku_choices() {
        out += &format!("{key} = \"{value}\"\n");
    }
    out += "\n# A letter, a digit, F1 to F12, or 0x and the key's code. Read when the game starts.\n[keys]\n";
    for (key, value) in crate::controls::keys_written() {
        out += &format!("{key} = \"{value}\"\n");
    }
    out += "\n# The techniques' panel: its left side and its bottom as shares of the picture, its size. Read when the game starts.\n[hud]\n";
    for (key, value) in crate::hud::placed() {
        out += &format!("{key} = {value:?}\n");
    }
    out
}

/// Written through a file beside it: a game stopped meanwhile leaves the old one whole. Nothing without his folder.
pub(crate) fn save() {
    let Some(p) = path().filter(|_| !cfg!(test)) else { return };
    let beside = p.with_extension("toml.new");
    if let Err(err) = std::fs::write(&beside, written()).and_then(|()| std::fs::rename(&beside, &p)) {
        tracing::warn!(path = %p.display(), %err, "mod menu: GOKU, settings not written");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_as_loud_unless_the_file_says_otherwise() {
        let none = toml::Table::new();
        assert_eq!((percent(&none, 0), percent(&none, 5)), (50, 100));
        let t: toml::Table = "[volume]\ngeneral = 70\ncharge = 900\nvoices = -3\n".parse().unwrap();
        assert_eq!((percent(&t, 0), percent(&t, Family::Charge as usize), percent(&t, 1), percent(&t, 2)), (70, 150, 0, 100));
    }

    #[test]
    fn every_family_has_its_name_and_the_file_reads_back() {
        for f in Family::ALL {
            assert_eq!(Family::named(FAMILIES[f as usize].0), Some(f));
        }
        assert_eq!(Family::named("general"), None);
        let back: toml::Table = written().parse().unwrap();
        assert_eq!((percent(&back, 0), aura_in(&back)), (volume(0), aura_percent()));
        assert!(back["goku"].as_table().is_some_and(|t| t.len() >= 4));
    }
}
