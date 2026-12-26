//! LOCAL (VICE SOULS, 13/12/2026): each character's keys, chosen by the player in the menu (GOJO SATORU > KEYS, SUKUNA >
//! KEYS, SETTINGS > KEYS OF THE FIGHTERS) and kept in the file `LARP_MOD_KEYS` names.
//!
//! A key is a Windows virtual key (the letter as the keyboard's layout names it), with [`KEY_SHIFT`] and [`KEY_CTRL`]
//! added when it is pressed with them. Only what differs from the first keys is written, so a first key that follows the
//! layout ([`LEFT_OF_X`]) goes on doing so.
//!
//! ```toml
//! [gojo]
//! blue = "G"
//! quick-blue = "SHIFT+G"
//! infinity = "NONE"
//! ```

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::features::{Feature, FunAction as F};
use crate::{KEY_CTRL, KEY_SHIFT};

/// What a key asks for: a technique, or one of the switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Fun(F),
    Switch(Feature),
    /// A command of GOKU's fight read while it is held (its place in `controls::KEY_NAMES`): never with Shift nor Ctrl.
    Held(usize),
}

/// A line of a character's keys: its name in the file, on the page, what it asks for, its first key.
pub(crate) struct Line {
    file: &'static str,
    pub(crate) label: &'static str,
    pub(crate) power: Power,
    first: u16,
}

/// The first key of the characters' lightest attacks: the one left of X on the keyboard, whatever its letter (W on an
/// AZERTY one, Z on a QWERTY one, Y on a QWERTZ one). It was W everywhere until v1.6.3: on a QWERTY keyboard, the key
/// that walks forward.
const LEFT_OF_X: u16 = 0xFF;
const X: u16 = 0x58;
const C: u16 = 0x43;
const V: u16 = 0x56;
const F2: u16 = 0x71;
const BOTH: u16 = KEY_SHIFT | KEY_CTRL;

const fn fun(file: &'static str, label: &'static str, what: F, first: u16) -> Line {
    Line { file, label, power: Power::Fun(what), first }
}

const fn switch(file: &'static str, label: &'static str, what: Feature, first: u16) -> Line {
    Line { file, label, power: Power::Switch(what), first }
}

/// GOJO's (the GTA V mod's video, 04/12) and SUKUNA's, in their pages' order.
const GOJO: &[Line] = &[
    fun("blue", "BLUE", F::GojoBlue, LEFT_OF_X),
    fun("quick-blue", "QUICK BLUE", F::GojoBlueBlast, LEFT_OF_X | KEY_SHIFT),
    fun("max-blue", "MAX BLUE", F::GojoBlueMax, LEFT_OF_X | KEY_CTRL),
    fun("red", "RED", F::GojoRed, X),
    fun("red-pistol", "RED PISTOL", F::GojoRedPistol, X | KEY_SHIFT),
    fun("red-smash", "RED SMASH", F::GojoRedSmash, X | KEY_CTRL),
    fun("max-red", "MAX RED", F::GojoRedMax, X | BOTH),
    fun("hollow-purple", "HOLLOW PURPLE", F::GojoPurple, C),
    fun("domain-expansion", "DOMAIN EXPANSION", F::GojoDomain, C | KEY_SHIFT),
    fun("short-domain", "0.2-SECOND DOMAIN", F::GojoDomainFlash, C | KEY_CTRL),
    fun("teleport", "TELEPORT", F::GojoTeleport, V),
    fun("taunt", "TAUNT", F::GojoTaunt, V | KEY_SHIFT),
    fun("take-down", "TAKE-DOWN", F::GojoTakedown, V | KEY_CTRL),
    switch("infinity", "INFINITY", Feature::GojoInfinity, F2),
    switch("walk-on-water", "WALK ON WATER", Feature::GojoWaterWalk, F2 | KEY_SHIFT),
];

const SUKUNA: &[Line] = &[
    fun("dismantle", "DISMANTLE", F::SukunaDismantle, LEFT_OF_X),
    fun("dismantle-wide", "DISMANTLE, WIDE", F::SukunaDismantleMax, LEFT_OF_X | KEY_CTRL),
    fun("cleave", "CLEAVE", F::SukunaCleave, X),
    fun("dash-cleave", "DASH CLEAVE", F::SukunaDashCleave, LEFT_OF_X | KEY_SHIFT),
    fun("ground-stomp", "GROUND STOMP", F::SukunaStomp, X | KEY_SHIFT),
    fun("ground-slam", "GROUND SLAM", F::SukunaSlam, X | KEY_CTRL),
    fun("flame-arrow", "OPEN (FUGA)", F::SukunaFuga, C),
    fun("malevolent-shrine", "MALEVOLENT SHRINE", F::SukunaDomain, C | KEY_SHIFT),
    fun("shrine-open", "SHRINE, OPEN", F::SukunaShrine, C | KEY_CTRL),
    fun("teleport", "TELEPORT", F::SukunaTeleport, V),
    fun("laugh", "LAUGH", F::SukunaLaugh, V | KEY_SHIFT),
    fun("combo", "COMBO", F::SukunaCombo, V | BOTH),
    fun("dismantle-cc", "DISMANTLE (CC)", F::SukunaDismantleCc, V | KEY_CTRL),
    fun("dash-cc", "DASH (CC)", F::SukunaDashCc, X | BOTH),
    fun("mahoraga", "MAHORAGA (BUGGY)", F::SukunaMahoraga, LEFT_OF_X | BOTH),
    fun("wheel", "WHEEL", F::SukunaWheel, C | BOTH),
    // The INFINITY's switch stays within reach whoever is worn, as before; WALK ON WATER is GOJO's alone since 20/12 (the
    // player: "walk on water, ça tu peux enlever": its L2 + RB is the DASH's).
    switch("infinity", "INFINITY", Feature::GojoInfinity, F2),
];

const fn held(file: &'static str, label: &'static str, at: usize) -> Line {
    Line { file, label, power: Power::Held(at), first: 0 }
}

/// GOKU's: the commands of his fight, then his techniques outside the panel. The first keys of the former are those of his
/// settings' file (`[keys]` of `goku.toml`, where they were chosen before 1.7).
const GOKU: &[Line] = &[
    held("special-1", "SPECIAL 1", 1),
    held("special-2", "SPECIAL 2", 2),
    held("ultimate", "ULTIMATE", 3),
    held("support-1", "SUPPORT 1", 4),
    held("support-2", "SUPPORT 2", 5),
    held("panel", "TECHNIQUES PANEL", 0),
    held("recharge", "RECHARGE KI", 11),
    held("dash", "DASH / DODGE", 8),
    held("guard", "GUARD", 9),
    held("lock", "LOCK ON", 6),
    held("other-target", "OTHER TARGET", 7),
    held("fast-flight", "FAST FLIGHT", 10),
    fun("ki-blast", "KI BLAST", F::GokuKiBlast, LEFT_OF_X),
    fun("combo", "COMBO", F::GokuCombo, V | KEY_CTRL),
    fun("transform", "TRANSFORM", F::GokuTransform, C | KEY_SHIFT),
    fun("power-down", "POWER DOWN", F::GokuPowerDown, C | KEY_CTRL),
    fun("transmission", "TRANSMISSION", F::GokuTeleport, V),
    fun("flight", "FLIGHT", F::GokuFlight, V | KEY_SHIFT),
    fun("ki-barrage", "KI BARRAGE", F::GokuKiBarrage, LEFT_OF_X | KEY_SHIFT),
    fun("kiai", "KIAI", F::GokuKiai, LEFT_OF_X | KEY_CTRL),
    fun("kamehameha", "KAMEHAMEHA", F::GokuKamehameha, X),
    fun("super-kamehameha", "SUPER KAMEHA", F::GokuSuperKamehameha, X | KEY_SHIFT),
    fun("instant-kamehameha", "INSTANT KAMEHA", F::GokuInstantKamehameha, X | KEY_CTRL),
    fun("spirit-bomb", "SPIRIT BOMB", F::GokuSpiritBomb, C),
    fun("teleport", "TELEPORT", F::GokuBlink, V | KEY_SHIFT | KEY_CTRL),
];

/// The characters that have keys: their name in the file and their lines.
pub(crate) const CHARACTERS: [(&str, &[Line]); 3] = [("gojo", GOJO), ("sukuna", SUKUNA), ("goku", GOKU)];
pub(crate) const GOJO_AT: u8 = 0;
pub(crate) const SUKUNA_AT: u8 = 1;
pub(crate) const GOKU_AT: u8 = 2;

/// The character whose keys are in use: the one worn (GOJO's with none, for the pages).
fn worn() -> u8 {
    if crate::features::goku_skin() {
        GOKU_AT
    } else if crate::features::is_set(Feature::SukunaSkin) {
        SUKUNA_AT
    } else {
        GOJO_AT
    }
}

pub(crate) fn lines(who: u8) -> &'static [Line] {
    CHARACTERS.get(who as usize).map_or(&[], |c| c.1)
}

/// The letter on the key left of X, kept by [`layout`]; 0 until then. Then those that walk: forward, back, left, right
/// (Z, S, Q, D on an AZERTY keyboard; W, S, A, D on a QWERTY one).
static LEFT: AtomicU16 = AtomicU16::new(0);
static WALK: [AtomicU16; 4] = [const { AtomicU16::new(0) }; 4];

/// The letters at `places` (scan codes) on the keyboard as the game's window has it.
#[cfg(all(windows, not(test)))]
fn letters<const N: usize>(places: [u32; N]) -> [u16; N] {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
        fn GetKeyboardLayout(thread: u32) -> isize;
        fn MapVirtualKeyExW(code: u32, kind: u32, layout: isize) -> u32;
    }
    const SCAN_TO_KEY: u32 = 1;
    // SAFETY: plain queries; a null window, or one of another program, gives the calling thread's layout.
    unsafe {
        let mut process = 0;
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        let layout = GetKeyboardLayout(if process == std::process::id() { thread } else { 0 });
        places.map(|p| MapVirtualKeyExW(p, SCAN_TO_KEY, layout) as u16)
    }
}

#[cfg(any(not(windows), test))]
fn letters<const N: usize>(places: [u32; N]) -> [u16; N] {
    places.map(|p| match p {
        0x2C => 0x57,
        0x11 => 0x5A,
        0x1F => 0x53,
        0x1E => 0x51,
        _ => 0x44,
    })
}

/// Reads the keyboard's layout again (the key threads, when the game's window gets the focus).
pub fn layout() {
    let [left, walk @ ..] = letters([0x2C, 0x11, 0x1F, 0x1E, 0x20]);
    for (to, key) in WALK.iter().zip(walk) {
        to.store(key, Ordering::Relaxed);
    }
    // A layout with X, C or V there, or nothing that can be chosen: Z.
    LEFT.store(if key_name(left).is_some() && ![X, C, V].contains(&left) { left } else { 0x5A }, Ordering::Relaxed);
}

/// The keys that walk: forward, back, left, right.
pub(crate) fn walking() -> [u8; 4] {
    if LEFT.load(Ordering::Relaxed) == 0 {
        layout();
    }
    std::array::from_fn(|i| WALK[i].load(Ordering::Relaxed) as u8)
}

/// A first key as it is on this keyboard.
fn on_this_keyboard(key: u16) -> u16 {
    if key & 0xFF != LEFT_OF_X {
        return key;
    }
    if LEFT.load(Ordering::Relaxed) == 0 {
        layout();
    }
    LEFT.load(Ordering::Relaxed) | key & BOTH
}

/// The first key of a line.
fn first_key(line: &Line) -> u16 {
    match line.power {
        Power::Held(i) => crate::controls::first_key(i).into(),
        _ => on_this_keyboard(line.first),
    }
}

/// The name of a key alone, as the file and the page say it; `None`: a key that cannot be chosen. The menu's own keys
/// (arrows, Enter, Backspace, Escape, F4) and Windows' (F10, the Windows keys, Alt) are not, nor the first two buttons of
/// the mouse (aiming and shooting).
fn key_name(vk: u16) -> Option<String> {
    Some(match vk {
        0x41..=0x5A | 0x30..=0x39 => char::from(vk as u8).to_string(),
        0x04..=0x06 => format!("MOUSE{}", vk - 1),
        0x09 => "TAB".into(),
        0x14 => "CAPSLOCK".into(),
        0x20 => "SPACE".into(),
        0x21 => "PGUP".into(),
        0x22 => "PGDOWN".into(),
        0x23 => "END".into(),
        0x24 => "HOME".into(),
        0x2D => "INSERT".into(),
        0x60..=0x69 => format!("NUM{}", vk - 0x60),
        0x6A => "NUM*".into(),
        0x6B => "NUM+".into(),
        0x6D => "NUM-".into(),
        0x6E => "NUM.".into(),
        0x6F => "NUM/".into(),
        0x73 | 0x79 => return None,
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        // The punctuation keys, which no two layouts name alike.
        0xBA..=0xC0 | 0xDB..=0xDF | 0xE2 => format!("KEY{vk:02X}"),
        _ => return None,
    })
}

/// A key with Shift and Ctrl, in words.
fn name(key: Option<u16>) -> String {
    let Some(key) = key else { return "NONE".into() };
    let alone = key_name(key & 0xFF).unwrap_or_default();
    format!("{}{}{alone}", if key & KEY_CTRL != 0 { "CTRL+" } else { "" }, if key & KEY_SHIFT != 0 { "SHIFT+" } else { "" })
}

/// The same for the page: a key Windows only numbers says its sign on this keyboard.
fn shown(key: Option<u16>) -> String {
    let said = name(key);
    let Some((before, number)) = said.split_once("KEY") else { return said };
    let sign = match u16::from_str_radix(number, 16).ok().map(sign) {
        Some(0xB2) => "SMALL 2".to_owned(),
        Some(c @ 0x21..0x7F) => char::from(c as u8).to_string(),
        _ => return said,
    };
    format!("{before}{sign}")
}

/// The character a key types alone.
#[cfg(all(windows, not(test)))]
fn sign(key: u16) -> u32 {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MapVirtualKeyW(code: u32, kind: u32) -> u32;
    }
    // SAFETY: a plain query.
    unsafe { MapVirtualKeyW(key.into(), 2) }
}

#[cfg(any(not(windows), test))]
fn sign(key: u16) -> u32 {
    match key {
        0xDE => 0xB2,
        0xE2 => 0x3C,
        _ => 0,
    }
}

/// A key alone as the page says it.
pub(crate) fn said_key(key: u8) -> String {
    shown(Some(key.into()))
}

/// Whether the game's window has an American keyboard (no key between Shift and the letters).
#[cfg(all(windows, not(test)))]
pub(crate) fn american() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
        fn GetKeyboardLayout(thread: u32) -> isize;
    }
    // SAFETY: plain queries; a null window gives the calling thread's layout.
    unsafe { (GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut())) >> 16) & 0xFFFF == 0x0409 }
}

#[cfg(any(not(windows), test))]
pub(crate) fn american() -> bool {
    false
}

/// The key `text` names: `Some(None)` for none at all, `None` when it names nothing.
fn named(text: &str) -> Option<Option<u16>> {
    let text = text.trim().to_ascii_uppercase();
    if text == "NONE" {
        return Some(None);
    }
    let (mut rest, mut with) = (text.as_str(), 0);
    loop {
        if let Some(r) = rest.strip_prefix("CTRL+") {
            (rest, with) = (r, with | KEY_CTRL);
        } else if let Some(r) = rest.strip_prefix("SHIFT+") {
            (rest, with) = (r, with | KEY_SHIFT);
        } else {
            break;
        }
    }
    (1..0xFF).find(|vk| key_name(*vk).as_deref() == Some(rest)).map(|vk| Some(vk | with))
}

/// What each character's keys are: as first (`None`), or chosen (a key, or none).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Keys {
    chosen: [Vec<Option<Option<u16>>>; CHARACTERS.len()],
}

impl Keys {
    fn first() -> Keys {
        Keys { chosen: std::array::from_fn(|who| vec![None; CHARACTERS[who].1.len()]) }
    }

    /// The choices in `text`; what it does not say, or says wrong, stays as first.
    fn parse(text: &str) -> Keys {
        let mut keys = Keys::first();
        let table: toml::Table = text.trim_start_matches('\u{feff}').parse().unwrap_or_else(|err| {
            tracing::warn!(%err, "mod menu: the keys' file is not read");
            toml::Table::new()
        });
        for (who, (file, lines)) in CHARACTERS.iter().enumerate() {
            for (i, line) in lines.iter().enumerate() {
                let Some(said) = table.get(*file).and_then(|t| t.get(line.file)).and_then(|v| v.as_str()) else { continue };
                match named(said) {
                    Some(key) => keys.put(who as u8, i, key),
                    None => tracing::warn!(character = file, power = line.file, said, "mod menu: no key of that name, the first one kept"),
                }
            }
        }
        keys
    }

    fn text(&self) -> String {
        let mut out = String::from(
            "# The characters' keys, written by the menu (F4, the character's page, KEYS). Only what was changed is here.\n\
             # A key: A to Z, 0 to 9, F1 to F24 (not F4 nor F10), NUM0 to NUM9, SPACE, TAB, MOUSE3 to MOUSE5, or NONE;\n\
             # SHIFT+ and CTRL+ before it.\n",
        );
        for (who, (file, lines)) in CHARACTERS.iter().enumerate() {
            let changed: Vec<_> = lines.iter().zip(&self.chosen[who]).filter_map(|(l, c)| c.map(|c| (l.file, c))).collect();
            if changed.is_empty() {
                continue;
            }
            out += &format!("\n[{file}]\n");
            for (line, key) in changed {
                out += &format!("{line} = \"{}\"\n", name(key));
            }
        }
        out
    }

    fn key(&self, who: u8, i: usize) -> Option<u16> {
        match self.chosen.get(who as usize).and_then(|c| c.get(i)) {
            Some(Some(chosen)) => *chosen,
            _ => lines(who).get(i).map(first_key),
        }
    }

    fn put(&mut self, who: u8, i: usize, key: Option<u16>) {
        let first = first_key(&lines(who)[i]);
        self.chosen[who as usize][i] = (key != Some(first)).then_some(key);
    }

    /// What `key` (with Shift and Ctrl) asks for. A key pressed with Shift or Ctrl that nothing has with them is the key
    /// without: running holds Shift.
    fn pressed(&self, who: u8, key: u16) -> Option<Power> {
        // Once he fights, the combo's key alone goes on with it (V, which takes him elsewhere otherwise).
        if who == GOKU_AT && crate::features::fighting() {
            let combo = lines(who).iter().position(|l| l.power == Power::Fun(F::GokuCombo)).and_then(|i| self.key(who, i));
            if combo.is_some_and(|c| key == c & 0xFF) {
                return Some(Power::Fun(F::GokuCombo));
            }
        }
        [key, key & !KEY_SHIFT, key & !KEY_CTRL, key & !BOTH]
            .into_iter()
            .find_map(|k| (0..lines(who).len()).find(|i| self.key(who, *i) == Some(k)))
            .map(|i| lines(who)[i].power)
    }

    /// Gives the line `i` the key `key`, and says it. Two lines never have the same one: they exchange them. From a key
    /// alone to another alone, what the two keys do with Shift and Ctrl goes along.
    fn choose(&mut self, who: u8, i: usize, key: Option<u16>) -> String {
        let label = lines(who)[i].label;
        let is_held = |j: usize| matches!(lines(who)[j].power, Power::Held(_));
        let key = key.map(|k| if is_held(i) { k & 0xFF } else { k });
        let old = self.key(who, i);
        let now: Vec<_> = (0..lines(who).len()).map(|j| self.key(who, j)).collect();
        // The line that had the key, to be said.
        let other = now.iter().enumerate().position(|(j, k)| j != i && key.is_some() && *k == key);
        match (old, key) {
            (Some(from), Some(to)) if from != to && from & BOTH == 0 && to & BOTH == 0 => {
                let mut along = false;
                for (j, k) in now.iter().enumerate() {
                    let Some(k) = *k else { continue };
                    let base = k & 0xFF;
                    if base == from {
                        self.put(who, j, Some(to | k & BOTH));
                        along |= j != i;
                    } else if base == to {
                        self.put(who, j, Some(from | k & BOTH));
                    }
                }
                if along && other.is_none() {
                    return format!("{label} : {} (SHIFT, CTRL TOO)", name(key));
                }
            }
            _ => {
                self.put(who, i, key);
                if let Some(j) = other {
                    self.put(who, j, old.filter(|o| !is_held(j) || o & BOTH == 0));
                }
            }
        }
        match other {
            Some(j) => format!("{label} : {}, {} : {}", name(key), lines(who)[j].label, name(self.key(who, j))),
            None => format!("{label} : {}", name(key)),
        }
    }
}

fn path() -> Option<PathBuf> {
    std::env::var_os("LARP_MOD_KEYS").filter(|p| !p.is_empty()).map(PathBuf::from)
}

fn keys() -> MutexGuard<'static, Keys> {
    static KEYS: OnceLock<Mutex<Keys>> = OnceLock::new();
    KEYS.get_or_init(|| Mutex::new(path().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Keys::first, |t| Keys::parse(&t))))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// What `key` asks for, of the character worn.
pub(crate) fn pressed(key: u16) -> Option<Power> {
    keys().pressed(worn(), key)
}

/// What `key` asks for, of the character `who`.
pub(crate) fn pressed_by(who: u8, key: u16) -> Option<Power> {
    keys().pressed(who, key)
}

/// Whether the character worn has a power on `vk`, alone or not.
pub(crate) fn taken(vk: u8) -> bool {
    let (keys, who) = (keys(), worn());
    (0..lines(who).len()).any(|i| keys.key(who, i).is_some_and(|k| k & 0xFF == u16::from(vk)))
}

/// The key of `power` for `who` now (with Shift and Ctrl).
pub(crate) fn of(who: u8, power: Power) -> Option<u16> {
    let i = lines(who).iter().position(|l| l.power == power)?;
    keys().key(who, i)
}

/// GOKU's keys read while held, in the order of `controls::KEY_NAMES` (0: none).
pub(crate) fn held_keys<const N: usize>() -> [u8; N] {
    let keys = keys();
    let mut all = [0; N];
    for (i, line) in GOKU.iter().enumerate() {
        if let Power::Held(at) = line.power {
            all[at] = keys.key(GOKU_AT, i).unwrap_or(0) as u8;
        }
    }
    all
}

/// The key of a line, in words.
pub(crate) fn said(who: u8, i: usize) -> String {
    shown(keys().key(who, i))
}

/// The key of `power` on the pages of `who`, in words.
pub(crate) fn said_of(who: u8, power: Power) -> Option<String> {
    lines(who).iter().position(|l| l.power == power).map(|i| said(who, i))
}

/// Writes the choices; the notice's end when they could not be.
fn save(keys: &Keys) -> &'static str {
    let Some(path) = path() else { return " (NOT SAVED)" };
    match std::fs::write(&path, keys.text()) {
        Ok(()) => "",
        Err(err) => {
            tracing::warn!(path = %path.display(), %err, "mod menu: the keys are not saved");
            " (NOT SAVED)"
        }
    }
}

pub(crate) fn choose(who: u8, i: usize, key: Option<u16>) -> String {
    let mut keys = keys();
    let said = keys.choose(who, i, key);
    tracing::info!(character = CHARACTERS[who as usize].0, said, "mod menu: key chosen");
    said + save(&keys)
}

/// Every key of `who` as first.
pub(crate) fn reset(who: u8) -> String {
    let mut keys = keys();
    keys.chosen[who as usize].fill(None);
    tracing::info!(character = CHARACTERS[who as usize].0, "mod menu: first keys back");
    format!("DEFAULT KEYS BACK{}", save(&keys))
}

/// Whether `key` can be a power's.
pub(crate) fn allowed(key: u16) -> bool {
    key_name(key & 0xFF).is_some()
}

/// While the menu waits for a key, the key threads look at all of them.
static WAITING: AtomicBool = AtomicBool::new(false);

pub(crate) fn wait(on: bool) {
    WAITING.store(on, Ordering::Relaxed);
}

/// The menu's own keys: arrows, Enter, Escape, F4, Backspace.
const MENU: [u8; 8] = [0x26, 0x28, 0x25, 0x27, 0x0D, 0x1B, 0x73, 0x08];
/// Delete, while a key is waited for: no key.
pub(crate) const NO_KEY: u16 = 0x2E;

/// The keys to look at now: the menu's, those of the character worn, all of them while one is chosen. Shift and Ctrl are
/// not among them ([`KEY_SHIFT`], [`KEY_CTRL`] say them).
fn watched() -> [bool; 256] {
    let mut on = [false; 256];
    for k in MENU {
        on[k as usize] = true;
    }
    if WAITING.load(Ordering::Relaxed) {
        for vk in 1..0xFF {
            on[vk as usize] |= vk == NO_KEY || key_name(vk).is_some();
        }
    } else if crate::features::skin_on() {
        let (keys, who) = (keys(), worn());
        for i in 0..lines(who).len() {
            if let Some(k) = keys.key(who, i) {
                on[(k & 0xFF) as usize] = true;
            }
        }
    }
    on
}

/// What a key thread keeps from one look to the next.
pub struct Watch {
    held: [bool; 256],
    looked: [bool; 256],
    ours: bool,
}

impl Default for Watch {
    fn default() -> Watch {
        Watch { held: [false; 256], looked: [false; 256], ours: false }
    }
}

impl Watch {
    /// One look at the keyboard (every 10 ms): the keys gone down since the last one, with Shift and Ctrl. `ours`: the
    /// game's window has the focus. A key already down when it begins to be looked at is not a press.
    pub fn look(&mut self, ours: bool, down: impl Fn(u16) -> bool) -> Vec<u16> {
        if ours && !self.ours {
            layout();
        }
        self.ours = ours;
        let watched = watched();
        let mut pressed = Vec::new();
        for vk in 1..0xFF_u16 {
            let i = vk as usize;
            if !watched[i] {
                self.looked[i] = false;
                continue;
            }
            let now = ours && down(vk);
            if now && !self.held[i] && self.looked[i] {
                pressed.push(vk | if down(0x10) { KEY_SHIFT } else { 0 } | if down(0x11) { KEY_CTRL } else { 0 });
            }
            self.held[i] = now;
            self.looked[i] = true;
        }
        pressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u16 = 0x57;
    const G: u16 = 0x47;

    fn at(who: u8, file: &str) -> usize {
        lines(who).iter().position(|l| l.file == file).unwrap()
    }

    #[test]
    fn first_keys_are_all_different_and_have_names() {
        let keys = Keys::first();
        for who in [GOJO_AT, SUKUNA_AT, GOKU_AT] {
            let all: Vec<_> = (0..lines(who).len()).map(|i| keys.key(who, i).unwrap()).collect();
            for (i, k) in all.iter().enumerate() {
                assert!(!all[..i].contains(k), "{}", lines(who)[i].label);
                assert_eq!(named(&name(Some(*k))), Some(Some(*k)));
                assert!(lines(who)[i].label.len() <= 17);
            }
        }
        // Every key that can be chosen has a name of its own.
        let names: Vec<_> = (1..0xFF).filter_map(key_name).collect();
        assert!(names.iter().enumerate().all(|(i, n)| !names[..i].contains(n)), "{names:?}");
        for menu in MENU {
            assert!(!allowed(menu.into()), "{menu:#x}");
        }
        for vk in [0x01, 0x02, 0x10, 0x11, 0x12, 0x5B, 0x79, NO_KEY] {
            assert!(!allowed(vk), "{vk:#x}");
        }
    }

    #[test]
    fn a_key_alone_takes_what_it_does_with_shift_and_ctrl_along() {
        let mut keys = Keys::first();
        assert_eq!(keys.choose(GOJO_AT, at(GOJO_AT, "blue"), Some(G)), "BLUE : G (SHIFT, CTRL TOO)");
        assert_eq!(keys.pressed(GOJO_AT, G), Some(Power::Fun(F::GojoBlue)));
        assert_eq!(keys.pressed(GOJO_AT, G | KEY_SHIFT), Some(Power::Fun(F::GojoBlueBlast)));
        assert_eq!(keys.pressed(GOJO_AT, G | KEY_CTRL), Some(Power::Fun(F::GojoBlueMax)));
        for with in [0, KEY_SHIFT, KEY_CTRL, BOTH] {
            assert_eq!(keys.pressed(GOJO_AT, W | with), None, "W walks again");
        }
        // SUKUNA's are his own.
        assert_eq!(keys.pressed(SUKUNA_AT, W), Some(Power::Fun(F::SukunaDismantle)));
        // Onto another power's key: the two keys are exchanged, whole.
        assert_eq!(keys.choose(GOJO_AT, at(GOJO_AT, "blue"), Some(X)), "BLUE : X, RED : G");
        assert_eq!(keys.pressed(GOJO_AT, X | KEY_CTRL), Some(Power::Fun(F::GojoBlueMax)));
        assert_eq!(keys.pressed(GOJO_AT, G | BOTH), Some(Power::Fun(F::GojoRedMax)));
        // The key it has already.
        let before = keys.clone();
        assert_eq!(keys.choose(GOJO_AT, at(GOJO_AT, "blue"), Some(X)), "BLUE : X");
        assert_eq!(keys, before);
    }

    #[test]
    fn one_power_alone_moves_and_two_never_share_a_key() {
        let mut keys = Keys::first();
        let max = at(GOJO_AT, "max-blue");
        assert_eq!(keys.choose(GOJO_AT, max, Some(G)), "MAX BLUE : G");
        assert_eq!(keys.pressed(GOJO_AT, G), Some(Power::Fun(F::GojoBlueMax)));
        assert_eq!(keys.pressed(GOJO_AT, W), Some(Power::Fun(F::GojoBlue)));
        // Running (Shift held), a key that has nothing with Shift does what it does alone.
        assert_eq!(keys.pressed(GOJO_AT, G | KEY_SHIFT), Some(Power::Fun(F::GojoBlueMax)));
        assert_eq!(keys.choose(GOJO_AT, at(GOJO_AT, "taunt"), Some(G)), "TAUNT : G, MAX BLUE : SHIFT+V");
        // No key at all, then one again, which its owner gives away.
        assert_eq!(keys.choose(GOJO_AT, max, None), "MAX BLUE : NONE");
        assert_eq!(keys.choose(GOJO_AT, max, Some(F2)), "MAX BLUE : F2, INFINITY : NONE");
        assert_eq!(keys.pressed(GOJO_AT, F2), Some(Power::Fun(F::GojoBlueMax)));
        let all: Vec<_> = (0..GOJO.len()).filter_map(|i| keys.key(GOJO_AT, i)).collect();
        assert!(all.iter().enumerate().all(|(i, k)| !all[..i].contains(k)));
    }

    #[test]
    fn a_numbered_key_says_its_sign() {
        assert_eq!([0xDE, 0xE2 | KEY_SHIFT, 0x42].map(|k| shown(Some(k))), ["SMALL 2", "SHIFT+<", "B"]);
    }

    #[test]
    fn goku_s_held_commands_change_with_his_techniques() {
        let mut keys = Keys::first();
        let (dash, special, kame) = (at(GOKU_AT, "dash"), at(GOKU_AT, "special-1"), at(GOKU_AT, "super-kamehameha"));
        // A command held has no Shift: the key alone is taken, and its owner gets the command's.
        assert_eq!(keys.choose(GOKU_AT, dash, Some(G | KEY_SHIFT)), "DASH / DODGE : G");
        assert_eq!(keys.choose(GOKU_AT, special, Some(G)), "SPECIAL 1 : G, DASH / DODGE : 1");
        assert_eq!(keys.key(GOKU_AT, dash), Some(0x31));
        // A technique with Shift gives its key to no held command.
        assert_eq!(keys.choose(GOKU_AT, kame, Some(G)), "SUPER KAMEHA : G, SPECIAL 1 : NONE");
        assert_eq!(keys.pressed(GOKU_AT, G), Some(Power::Fun(F::GokuSuperKamehameha)));
        assert_eq!(Keys::parse(&keys.text()), keys);
        assert!(keys.text().contains("[goku]\nspecial-1 = \"NONE\"\n"), "{}", keys.text());
    }

    #[test]
    fn the_file_says_only_what_was_changed() {
        let mut keys = Keys::first();
        assert!(!keys.text().contains('['));
        keys.choose(SUKUNA_AT, at(SUKUNA_AT, "cleave"), Some(0x05));
        keys.choose(SUKUNA_AT, at(SUKUNA_AT, "laugh"), None);
        let text = keys.text();
        for line in ["[sukuna]\ncleave = \"MOUSE4\"\n", "ground-slam = \"CTRL+MOUSE4\"\n", "laugh = \"NONE\"\n"] {
            assert!(text.contains(line), "{text}");
        }
        assert!(!text.contains("[gojo]"));
        assert_eq!(Keys::parse(&text), keys);
        // Back on its first key, it is not written any more.
        keys.choose(SUKUNA_AT, at(SUKUNA_AT, "cleave"), Some(X));
        keys.choose(SUKUNA_AT, at(SUKUNA_AT, "laugh"), Some(V | KEY_SHIFT));
        assert_eq!(keys, Keys::first());
        // Written wrong by hand: the first keys.
        assert_eq!(Keys::parse("[gojo]\nblue = \"ENTER\"\nred = 3\n[nobody]\nx = \"A\""), Keys::first());
        assert_eq!(Keys::parse("[gojo"), Keys::first());
        assert_eq!(Keys::parse("[gojo]\nblue = \" shift+ctrl+g \"").key(GOJO_AT, 0), Some(G | BOTH));
    }
}
