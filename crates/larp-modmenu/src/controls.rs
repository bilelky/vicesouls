//! LOCAL (VICE SOULS, 12/12/2026): the commands of a character that fights by the runtime. While one trigger of the pad
//! (LT, L2) is held the other buttons ask for the techniques of his form, by their slot in its moveset, and the panel
//! (`crate::hud`) shows them; the keyboard has a key for each. Which technique a slot is, what it costs and whether it can
//! be done are the runtime's: here are only the buttons. Nothing of a character's own is here.
//!
//! The title never sees a button used so, nor the triggers while the layer is held; each is kept from it until let go. The
//! earlier commands (RB, LB + RB) stay beside it; the layout `classic` leaves them alone, with the triggers to the title.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

use crate::PadBits;
use crate::features::FunAction;
use crate::remote;

/// A setting of his among some names, set once from the launch settings or his file, then by the menu.
pub struct Pick {
    now: AtomicU8,
    env: &'static str,
    pub key: &'static str,
    pub names: &'static [&'static str],
}

const fn pick(env: &'static str, key: &'static str, names: &'static [&'static str]) -> Pick {
    Pick { now: AtomicU8::new(u8::MAX), env, key, names }
}

/// The first name of each is what he has without the file.
pub static LAYOUT: Pick = pick("LARP_GOKU_CONTROLS", "controls", &["sparking", "classic"]);
pub static SYMBOLS: Pick = pick("LARP_GOKU_SYMBOLS", "symbols", &["auto", "playstation", "xbox", "keyboard"]);
pub static PANEL: Pick = pick("LARP_GOKU_PANEL", "panel", &["held", "always", "off"]);
pub static CAMERA: Pick = pick("LARP_GOKU_LOCK_CAMERA", "lock_camera", &["follow", "free"]);
/// The layer's trigger held alone recharges his ki too, as the source game's button does.
pub static GATHER: Pick = pick("LARP_GOKU_PANEL_CHARGES", "panel_recharges", &["no", "yes"]);
/// What asks for his fast flight in the air: the left stick's click, once on and once off, or only the dash's buttons held.
pub static FAST: Pick = pick("LARP_GOKU_FAST_FLIGHT", "fast_flight", &["l3", "held"]);
pub static ALL: [&Pick; 6] = [&LAYOUT, &SYMBOLS, &PANEL, &CAMERA, &GATHER, &FAST];

impl Pick {
    pub fn get(&self) -> usize {
        if self.now.load(Ordering::Relaxed) == u8::MAX {
            let said = crate::prefs::chosen(self.env, self.key).unwrap_or_default();
            self.now.store(self.names.iter().position(|n| said == *n).unwrap_or(0) as u8, Ordering::Relaxed);
        }
        self.now.load(Ordering::Relaxed) as usize
    }
    pub fn name(&self) -> &'static str {
        self.names[self.get()]
    }
    pub(crate) fn step(&self, step: i32) {
        self.now.store((self.get() as i32 + step.signum()).rem_euclid(self.names.len() as i32) as u8, Ordering::Relaxed);
        crate::prefs::save();
    }
}

/// The techniques' slots, in the panel's order.
pub const SLOTS: usize = 5;
pub const SPECIAL_1: u32 = 0;
pub const SPECIAL_2: u32 = 1;
pub const ULTIMATE: u32 = 2;
pub const SUPPORT_1: u32 = 3;
pub const SUPPORT_2: u32 = 4;

/// What the layer asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Slot(u32),
    Fight(u32),
    Fun(FunAction),
}

/// A trigger counts as held past the first, as let go under the second.
const TRIGGER: (f32, f32) = (0.35, 0.2);
/// Let go of only once it has been under the second for this long: a reading or two lost in between do not close the panel.
const LETS_GO_MS: u64 = 70;
/// He cannot be commanded for less than this (a form changes, the adapter is late): the layer waits for him, still held.
const WAITS_MS: u64 = 400;

/// How fast he goes up or down in the air (-1 to 1): the right trigger and LB alone while the left one is the panel's, the
/// two triggers with the other layout.
pub fn flight_up(triggers: [f32; 2], buttons: u32, bits: &PadBits) -> f32 {
    if LAYOUT.get() != 0 || !crate::features::goku_flying() {
        return triggers[1] - triggers[0];
    }
    let layer = HELD.load(Ordering::Relaxed) & BY_PAD != 0;
    let down = !layer && buttons & bits.lb != 0 && buttons & bits.rb == 0;
    (if layer { 0.0 } else { triggers[1] }) - f32::from(u8::from(down))
}

/// His fast flight is asked for: since when (ms of [`clock`]), 0 when it is not.
static FLIES_FAST: AtomicU64 = AtomicU64::new(0);

/// Asked for, or no more.
pub fn flip_fast() {
    if FLIES_FAST.load(Ordering::Relaxed) != 0 {
        stop_fast("asked");
    } else if crate::features::goku_flying() {
        FLIES_FAST.store(clock(), Ordering::Relaxed);
        tracing::info!("mod menu: GOKU, fast flight on");
    }
}

pub fn stop_fast(why: &'static str) {
    if FLIES_FAST.swap(0, Ordering::Relaxed) != 0 {
        tracing::info!(why, "mod menu: GOKU, fast flight off");
    }
}

/// For how long (ms) it has been asked for; not in the menu nor on the ground.
pub fn fast() -> Option<u64> {
    let since = FLIES_FAST.load(Ordering::Relaxed);
    if since == 0 {
        return None;
    }
    if !crate::enabled() || crate::is_open() || !crate::features::goku_flying() || !crate::features::goku_skin() {
        stop_fast("not in the air any more");
        return None;
    }
    Some(clock().saturating_sub(since))
}

/// The left stick's click in the air (`click`: its bit, 0 for none), the menu closed: whether it is ours, so kept from the
/// title until let go. Pressed for the menu's combination it counts for nothing: `chord`, when that has just opened the menu.
pub fn click_step(kept: &mut bool, buttons: u32, pressed: u32, bits: &PadBits, ours: bool, chord: bool) -> bool {
    if ours && pressed & bits.l3 != 0 && buttons & bits.r3 == 0 {
        *kept = true;
        flip_fast();
    } else if chord && *kept {
        flip_fast();
    }
    *kept &= buttons & bits.l3 != 0;
    *kept
}

/// The layer from one poll of the pad to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layer {
    /// Its trigger is held, and since when (ms); the other one was used with it.
    pub on: bool,
    pub(crate) since: u64,
    /// When its trigger was last read as held; when he could last be commanded.
    pub(crate) down: u64,
    pub(crate) free: u64,
    pub(crate) right: bool,
    /// Both triggers as the last poll had them.
    pub(crate) was: [bool; 2],
    /// Buttons taken, each until let go; the technique's and the dash's among them.
    pub(crate) kept: u32,
    pub(crate) asked: u32,
    pub(crate) dash: u32,
    /// The guard's button, the blow's under it.
    pub(crate) guard: [u32; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    pub asks: Vec<Ask>,
    /// The buttons the title does not see, and whether it sees the triggers.
    pub strip: u32,
    pub triggers: bool,
    /// The button of a technique, of the dash, is still held; the trigger alone recharges.
    pub holds: bool,
    pub dash: bool,
    /// Held under the layer: the guard, a blow from it (he takes hold of someone).
    pub guard: [bool; 2],
    pub gathers: bool,
}

/// One poll: `buttons` as held, `triggers` left and right (0 to 1), `free` whether he can be commanded so now (else the pad
/// is the title's, but what was taken stays taken until let go); `None`: the adapter has not said lately, which closes nothing.
pub fn layer_step(l: &mut Layer, buttons: u32, pressed: u32, triggers: [f32; 2], bits: &PadBits, free: Option<bool>, gather: bool, now: u64) -> Done {
    let mut down: [bool; 2] = std::array::from_fn(|i| triggers[i] >= if l.was[i] { TRIGGER.1 } else { TRIGGER.0 });
    if down[0] {
        l.down = now;
    }
    if free != Some(false) {
        l.free = now;
    }
    // Read as let go for a moment in the layer: still held.
    down[0] |= l.on && now.saturating_sub(l.down) < LETS_GO_MS;
    let went = down[0] && !l.was[0];
    // Held before he could be commanded (the title's own aim), it stays the title's.
    if went && free == Some(true) {
        (l.on, l.since) = (true, now);
    }
    // It was ours and has been held since: he can be commanded again, so it is ours again without a second press.
    l.on |= down[0] && l.since != 0 && free == Some(true);
    if l.on && (!down[0] || now.saturating_sub(l.free) >= WAITS_MS) {
        l.on = false;
    }
    l.right = down[1] && (l.right || l.on);
    let mut out = Done::default();
    if l.on {
        let guards = buttons & bits.lb != 0;
        for (bit, plain, with_right) in [
            (bits.lb, Ask::Fight(remote::GUARD), Ask::Fight(remote::GUARD)),
            (if guards { bits.x } else { 0 }, Ask::Fight(remote::STRIKE), Ask::Fight(remote::STRIKE)),
            (if guards { 0 } else { bits.x }, Ask::Slot(SPECIAL_1), Ask::Slot(SUPPORT_2)),
            (bits.y, Ask::Slot(SPECIAL_2), Ask::Slot(ULTIMATE)),
            (bits.b, Ask::Slot(SUPPORT_1), Ask::Slot(SUPPORT_1)),
            (bits.a, Ask::Fight(remote::DODGE), Ask::Fight(remote::DODGE)),
            (bits.rb, Ask::Fight(remote::LOCK), Ask::Fight(remote::LOCK)),
            (bits.left, Ask::Fight(remote::LOCK_LEFT), Ask::Fight(remote::LOCK_LEFT)),
            (bits.right, Ask::Fight(remote::LOCK_RIGHT), Ask::Fight(remote::LOCK_RIGHT)),
            (bits.up, Ask::Fun(FunAction::GokuTransform), Ask::Fun(FunAction::GokuTransform)),
            (bits.down, Ask::Fun(FunAction::GokuPowerDown), Ask::Fun(FunAction::GokuPowerDown)),
        ] {
            // Down since before the trigger (the dash of the other layer): not a command of this one.
            if bit == 0 || pressed & bit == 0 {
                continue;
            }
            let ask = if down[1] { with_right } else { plain };
            match ask {
                Ask::Slot(_) => l.asked = bit,
                Ask::Fight(remote::DODGE) => l.dash = bit,
                Ask::Fight(remote::GUARD) => l.guard[0] = bit,
                Ask::Fight(remote::STRIKE) => l.guard[1] = bit,
                _ => {}
            }
            l.kept |= bit;
            out.asks.push(ask);
        }
    }
    l.kept &= buttons;
    l.asked &= buttons;
    l.dash &= buttons;
    l.guard = l.guard.map(|b| b & buttons);
    l.was = down;
    out.strip = l.kept;
    // The trigger is let go of by the title too once it was ours: it never sees the rest of its way back.
    out.triggers = l.on || l.right || l.since != 0 && triggers[0] > 0.02;
    if !l.on && triggers[0] <= 0.02 {
        l.since = 0;
    }
    (out.holds, out.dash, out.guard) = (l.asked != 0, l.dash != 0, l.guard.map(|b| b != 0));
    out.gathers = gather && l.on && l.kept == 0 && !down[1] && now.saturating_sub(l.since) >= 250;
    out
}

/// The trigger's layer is held now, by the pad or the keyboard.
static HELD: AtomicU8 = AtomicU8::new(0);
const BY_PAD: u8 = 1;
const BY_KEY: u8 = 2;

/// How often the pad's layer began and ended, for the log: what closes it while the trigger is held is to be seen there.
static TURNS: AtomicU32 = AtomicU32::new(0);

pub(crate) fn layer_in(on: bool, trigger: f32) {
    let was = if on { HELD.fetch_or(BY_PAD, Ordering::Relaxed) } else { HELD.fetch_and(!BY_PAD, Ordering::Relaxed) };
    if (was & BY_PAD != 0) != on {
        let turns = TURNS.fetch_add(1, Ordering::Relaxed);
        if turns < 400 {
            tracing::info!(on, trigger = format_args!("{trigger:.2}"), ready = ?ready(), turns, "mod menu: the techniques' layer");
        }
    }
}

pub fn layer_held() -> bool {
    HELD.load(Ordering::Relaxed) != 0
}

/// Whether the panel is to be seen now.
pub fn panel_shown() -> bool {
    match PANEL.name() {
        "always" => true,
        "off" => false,
        _ => layer_held(),
    }
}

/// Until when (ms of [`clock`]) the adapter says he can be commanded by the layer: on foot or flying, no weapon in hand.
static READY: AtomicU64 = AtomicU64::new(0);

/// Milliseconds since the first call.
pub fn clock() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

pub fn ready_in(ready: bool) {
    READY.store(if ready { clock() + 500 } else { 0 }, Ordering::Relaxed);
}

/// On foot or flying, no weapon in his hands, as the adapter last said.
pub fn unarmed() -> bool {
    READY.load(Ordering::Relaxed) > clock()
}

/// `None`: nothing was said for half a second (the title stopped for a moment), which is not a no.
pub(crate) fn ready() -> Option<bool> {
    let until = READY.load(Ordering::Relaxed);
    if !(crate::enabled() && !crate::is_open() && crate::features::goku_skin() && LAYOUT.get() == 0 && until != 0) {
        return Some(false);
    }
    (until > clock()).then_some(true)
}

/// What was asked since the adapter last looked: a slot and one, the fight's presses ([`remote::DODGE`]...).
static SLOT: AtomicU32 = AtomicU32::new(0);
static PRESSED: AtomicU32 = AtomicU32::new(0);

pub fn ask_slot(slot: u32) {
    SLOT.store(slot + 1, Ordering::Relaxed);
}

pub fn press(buttons: u32) {
    PRESSED.fetch_or(buttons, Ordering::Relaxed);
}

/// Whether something waits for the adapter; taken once.
pub fn waits() -> bool {
    SLOT.load(Ordering::Relaxed) != 0 || PRESSED.load(Ordering::Relaxed) != 0
}

pub fn take_slot() -> Option<u32> {
    SLOT.swap(0, Ordering::Relaxed).checked_sub(1)
}

pub fn take_pressed() -> u32 {
    PRESSED.swap(0, Ordering::Relaxed)
}

/// Two beams push each other: his buttons are for that alone, whatever else is held, and how often he pressed them since
/// the adapter last asked.
static DUEL: AtomicBool = AtomicBool::new(false);
static PUSHES: AtomicU32 = AtomicU32::new(0);

pub fn set_duel(on: bool) {
    PUSHES.store(0, Ordering::Relaxed);
    DUEL.store(on, Ordering::Relaxed);
}

pub(crate) fn dueling() -> bool {
    DUEL.load(Ordering::Relaxed)
}

pub fn take_pushes() -> u32 {
    PUSHES.swap(0, Ordering::Relaxed)
}

pub(crate) fn pushed(times: u32) {
    PUSHES.fetch_add(times, Ordering::Relaxed);
}

/// The keyboard's: the keys of the blows and of the ki, the left click.
pub(crate) fn duel_keys(free: bool, down: &impl Fn(u8) -> bool) {
    static WAS: AtomicU32 = AtomicU32::new(0);
    let now = [0x01u8, 0x56, 0x57].iter().enumerate().filter(|(_, k)| free && down(**k)).map(|(i, _)| 1 << i).sum::<u32>();
    let went = now & !WAS.swap(now, Ordering::Relaxed);
    if dueling() {
        pushed(went.count_ones());
    }
}

pub(crate) fn done(asks: &[Ask]) {
    for a in asks {
        match *a {
            Ask::Slot(s) => ask_slot(s),
            // Held: its press is said with the others held (`features::fight_pad_in`).
            Ask::Fight(remote::DODGE | remote::GUARD) => {}
            Ask::Fight(b) => press(b),
            Ask::Fun(f) => crate::features::ask_fun(f),
        }
    }
}

/// The keyboard's keys (Windows virtual keys), in the order of [`KEY_NAMES`]: `[keys]` of his settings' file.
const KEYS: usize = 12;
const KEY_NAMES: [&str; KEYS] = ["panel", "special_1", "special_2", "ultimate", "support_1", "support_2", "lock", "lock_next", "dash", "guard", "fast_flight", "recharge"];
/// The key left of 1 (a small 2 on a French keyboard), the digits, T and Y, N, the key between Shift and the letters: none is the title's nor ours elsewhere.
/// H, the fast flight's, is the title's again on the ground.
const KEYS_FIRST: [u8; KEYS] = [0xDE, 0x31, 0x32, 0x33, 0x34, 0x35, 0x54, 0x59, crate::features::DASH_KEY, 0xE2, 0x48, crate::features::RECHARGE_KEY];
const PANEL_KEY: usize = 0;
const LOCK_KEY: usize = 6;
const NEXT_KEY: usize = 7;
const DASH: usize = 8;
const GUARD: usize = 9;
const FAST_KEY: usize = 10;
const RECHARGE: usize = 11;

/// A key by its name: a letter or a digit, `F1` to `F12`, `0x..` its code.
fn key_named(name: &str) -> Option<u8> {
    let n = name.trim().to_ascii_uppercase();
    if let [c @ (b'A'..=b'Z' | b'0'..=b'9')] = n.as_bytes() {
        return Some(*c);
    }
    if let Some(f) = n.strip_prefix('F').and_then(|f| f.parse::<u8>().ok()).filter(|f| (1..=12).contains(f)) {
        return Some(0x6F + f);
    }
    n.strip_prefix("0X").and_then(|h| u8::from_str_radix(h, 16).ok()).filter(|k| *k > 4)
}

fn key_name(k: u8) -> String {
    match k {
        b'A'..=b'Z' | b'0'..=b'9' => (k as char).to_string(),
        0x70..=0x7B => format!("F{}", k - 0x6F),
        _ => format!("0x{k:02X}"),
    }
}

/// His keys as they are now (the menu's KEYS page, [`crate::keys`]); 0: none.
fn keys() -> [u8; KEYS] {
    crate::keys::held_keys()
}

/// The first key of the command at `i`: his settings' file's.
pub(crate) fn first_key(i: usize) -> u8 {
    first_keys()[i]
}

fn first_keys() -> &'static [u8; KEYS] {
    static READ: std::sync::OnceLock<[u8; KEYS]> = std::sync::OnceLock::new();
    READ.get_or_init(|| std::array::from_fn(|i| crate::prefs::key(KEY_NAMES[i]).as_deref().and_then(key_named).unwrap_or(KEYS_FIRST[i])))
}

/// For `crate::prefs`: each key by its name.
pub(crate) fn keys_written() -> Vec<(&'static str, String)> {
    KEY_NAMES.iter().zip(first_keys()).map(|(n, k)| (*n, key_name(*k))).collect()
}

/// Whether the title must not see `vk`: one of these keys.
pub(crate) fn takes_key(vk: u8) -> bool {
    vk != 0 && keys().iter().enumerate().any(|(i, k)| *k == vk && (i != FAST_KEY || crate::features::goku_flying()))
}

pub(crate) fn fast_key() -> String {
    shown_key(keys()[FAST_KEY])
}

pub(crate) fn dash_key() -> u8 {
    keys()[DASH]
}

pub(crate) fn guard_key() -> u8 {
    keys()[GUARD]
}

pub(crate) fn recharge_key() -> u8 {
    keys()[RECHARGE]
}

/// A command's key in words, for the pages.
pub(crate) fn written_key(k: u8) -> String {
    if k == 0 { "NONE".into() } else { shown_key(k) }
}

/// One look at the keyboard (`free`: the menu closed, his skin on); whether a technique's key is held (its charge).
pub(crate) fn keys_in(free: bool, down: &impl Fn(u8) -> bool) -> bool {
    static WAS: Mutex<[bool; KEYS]> = Mutex::new([false; KEYS]);
    let k = keys();
    let now: [bool; KEYS] = std::array::from_fn(|i| free && k[i] != 0 && down(k[i]));
    let was = std::mem::replace(&mut *WAS.lock().unwrap_or_else(|e| e.into_inner()), now);
    let went = |i: usize| now[i] && !was[i];
    if now[PANEL_KEY] { HELD.fetch_or(BY_KEY, Ordering::Relaxed) } else { HELD.fetch_and(!BY_KEY, Ordering::Relaxed) };
    for i in 0..SLOTS {
        if went(1 + i) {
            ask_slot(i as u32);
        }
    }
    if went(LOCK_KEY) {
        press(remote::LOCK);
    }
    if went(NEXT_KEY) {
        press(if down(0x10) { remote::LOCK_LEFT } else { remote::LOCK_RIGHT });
    }
    if went(FAST_KEY) {
        flip_fast();
    }
    if (0..KEY_NAMES.len()).any(went) {
        used(false);
    }
    (1..=SLOTS).any(|i| now[i])
}

/// The last thing he used was the pad (else the keyboard), for the signs shown.
static BY_THE_PAD: AtomicBool = AtomicBool::new(true);

pub(crate) fn used(pad: bool) {
    BY_THE_PAD.store(pad, Ordering::Relaxed);
}

/// Whether he plays with the pad now: the mouse turns his view by itself, nothing else may turn it then.
pub fn by_pad() -> bool {
    BY_THE_PAD.load(Ordering::Relaxed)
}

/// When he last turned his view with the right stick (ms of [`clock`]).
static LOOKED: AtomicU64 = AtomicU64::new(0);

pub fn view_stick_in(x: f32, y: f32) {
    if x.abs().max(y.abs()) > 0.2 {
        LOOKED.store(clock(), Ordering::Relaxed);
    }
}

/// He turns it himself, or did less than a second ago.
pub fn looks_about() -> bool {
    let at = LOOKED.load(Ordering::Relaxed);
    at != 0 && clock().saturating_sub(at) < 900
}

/// What a command is shown as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sign {
    Cross,
    Circle,
    Square,
    Triangle,
    /// An Xbox button: its letter.
    Letter(char),
    /// A shoulder, a trigger, a key: its name in a frame.
    Key(String),
}

impl Sign {
    /// For the menu's plain letters.
    pub fn written(&self) -> String {
        match self {
            Sign::Cross => "CROSS".into(),
            Sign::Circle => "CIRCLE".into(),
            Sign::Square => "SQUARE".into(),
            Sign::Triangle => "TRIANGLE".into(),
            Sign::Letter(c) => c.to_string(),
            Sign::Key(k) => k.replace('\u{b2}', "2 (LEFT OF 1)"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signs {
    PlayStation,
    Xbox,
    Keyboard,
}

pub fn signs() -> Signs {
    match SYMBOLS.name() {
        "playstation" => Signs::PlayStation,
        "xbox" => Signs::Xbox,
        "keyboard" => Signs::Keyboard,
        _ if !BY_THE_PAD.load(Ordering::Relaxed) => Signs::Keyboard,
        _ if pad_is_playstation() => Signs::PlayStation,
        _ => Signs::Xbox,
    }
}

/// Every pad comes as an Xbox one here: the emulator's own settings say which signs he asked it for (`Prompts`).
fn pad_is_playstation() -> bool {
    static IS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *IS.get_or_init(|| {
        let text = std::env::var_os("LARP_MNK_BINDINGS").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        prompts_playstation(&text)
    })
}

fn prompts_playstation(bindings: &str) -> bool {
    bindings.lines().filter_map(|l| l.split_once('=')).any(|(k, v)| k.trim().eq_ignore_ascii_case("Prompts") && v.trim().to_ascii_lowercase().starts_with("playstation"))
}

/// The layer's button, by itself.
pub fn layer_sign(signs: Signs) -> Sign {
    Sign::Key(match signs {
        Signs::PlayStation => "L2".into(),
        Signs::Xbox => "LT".into(),
        Signs::Keyboard => shown_key(keys()[PANEL_KEY]),
    })
}

fn shown_key(k: u8) -> String {
    match k {
        0 => "-".into(),
        0xDE => "\u{b2}".into(),
        0xE2 => "<".into(),
        _ => key_name(k),
    }
}

/// What asks for the technique of `slot`, the layer held (a key alone on the keyboard).
pub fn slot_signs(slot: u32, signs: Signs) -> Vec<Sign> {
    if signs == Signs::Keyboard {
        return keys().get(1 + slot as usize).filter(|_| (slot as usize) < SLOTS).map(|k| Sign::Key(shown_key(*k))).into_iter().collect();
    }
    let playstation = signs == Signs::PlayStation;
    let with = Sign::Key(if playstation { "R2" } else { "RT" }.into());
    let (x, y, b) = if playstation { (Sign::Square, Sign::Triangle, Sign::Circle) } else { (Sign::Letter('X'), Sign::Letter('Y'), Sign::Letter('B')) };
    match slot {
        SPECIAL_1 => vec![x],
        SPECIAL_2 => vec![y],
        ULTIMATE => vec![with, y],
        SUPPORT_1 => vec![b],
        SUPPORT_2 => vec![with, x],
        _ => Vec::new(),
    }
}

/// The other commands of the layer, for the panel's foot: what asks, what for.
pub fn other_signs(signs: Signs) -> [(Vec<Sign>, &'static str); 4] {
    let key = |s: &str| Sign::Key(s.into());
    match signs {
        Signs::Keyboard => [(vec![Sign::Key(shown_key(dash_key()))], "DASH"), (vec![Sign::Key(shown_key(keys()[LOCK_KEY]))], "LOCK"), (vec![Sign::Key(shown_key(keys()[GUARD]))], "GUARD"), (crate::keys::said_of(crate::keys::GOKU_AT, crate::keys::Power::Fun(crate::features::FunAction::GokuTransform)).unwrap_or_default().split('+').map(key).collect(), "TRANSFORM")],
        Signs::PlayStation => [(vec![Sign::Cross], "DASH"), (vec![key("R1")], "LOCK"), (vec![key("L1")], "GUARD"), (vec![key("UP")], "TRANSFORM")],
        Signs::Xbox => [(vec![Sign::Letter('A')], "DASH"), (vec![key("RB")], "LOCK"), (vec![key("LB")], "GUARD"), (vec![key("UP")], "TRANSFORM")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BITS: PadBits = PadBits { up: 1, down: 2, left: 4, right: 8, l3: 0x40, r3: 0x80, lb: 0x100, rb: 0x200, a: 0x1000, b: 0x2000, x: 0x4000, y: 0x8000 };

    struct Hand {
        l: Layer,
        before: u32,
        now: u64,
    }
    impl Hand {
        fn poll(&mut self, buttons: u32, triggers: [f32; 2], free: bool) -> Done {
            self.now += 8;
            let pressed = buttons & !std::mem::replace(&mut self.before, buttons);
            layer_step(&mut self.l, buttons, pressed, triggers, &BITS, Some(free), false, self.now)
        }
    }
    impl Hand {
        /// Long enough for the trigger to count as let go.
        fn rest(&mut self) {
            self.now += LETS_GO_MS;
            let b = self.before;
            self.poll(b, [0.0, 0.0], true);
        }
    }
    fn hand() -> Hand {
        Hand { l: Layer::default(), before: 0, now: 1 }
    }

    #[test]
    fn a_duel_counts_presses_not_what_is_held() {
        let keys = |held: &'static [u8]| duel_keys(true, &|k| held.contains(&k));
        keys(&[0x56]);
        assert_eq!(take_pushes(), 0, "no duel");
        set_duel(true);
        for held in [&[0x56][..], &[], &[0x56], &[0x56, 0x57], &[0x56, 0x57], &[0x01]] {
            keys(held);
        }
        assert_eq!((take_pushes(), take_pushes()), (3, 0));
        set_duel(false);
        keys(&[]);
        keys(&[0x57]);
        assert_eq!(take_pushes(), 0);
    }

    /// One click on, one off; never the title's while he flies; the menu's combination leaves it as it was.
    #[test]
    fn the_stick_s_click_turns_his_fast_flight_on_and_off() {
        let on = || FLIES_FAST.load(Ordering::Relaxed) != 0;
        let mut kept = false;
        let step = |kept: &mut bool, b: u32, p: u32, ours: bool, chord: bool| click_step(kept, b, p, &BITS, ours, chord);
        assert!(!step(&mut kept, BITS.l3, BITS.l3, false, false) && !on(), "on the ground it is the title's");
        step(&mut kept, 0, 0, false, false);
        FLIES_FAST.store(0, Ordering::Relaxed);
        crate::features::set_goku_flying(true);
        assert!(step(&mut kept, BITS.l3, BITS.l3, true, false) && on());
        for _ in 0..40 {
            assert!(step(&mut kept, BITS.l3, 0, true, false) && on(), "held, it counts once");
        }
        assert!(!step(&mut kept, 0, 0, true, false) && on(), "let go, it goes on");
        assert!(step(&mut kept, BITS.l3, BITS.l3, true, false) && !on());
        step(&mut kept, 0, 0, true, false);
        // The combination: the left first, then the right; the right first, then the left; both at once.
        for (first, then) in [(BITS.l3, BITS.r3), (BITS.r3, BITS.l3), (BITS.l3 | BITS.r3, 0)] {
            step(&mut kept, first, first, true, false);
            step(&mut kept, first | then, then, true, then != 0);
            assert!(!on(), "{first:x} {then:x}");
            step(&mut kept, 0, 0, false, false);
        }
        // On the ground again, it is over.
        step(&mut kept, BITS.l3, BITS.l3, true, false);
        assert!(on());
        crate::features::set_goku_flying(false);
        assert!(!on());
    }

    #[test]
    fn each_command_of_the_layer_asks_for_its_own_and_no_other() {
        let lt = [1.0, 0.0];
        let both = [1.0, 1.0];
        let mut seen = vec![];
        for (buttons, triggers, ask) in [
            (BITS.x, lt, Ask::Slot(SPECIAL_1)),
            (BITS.y, lt, Ask::Slot(SPECIAL_2)),
            (BITS.y, both, Ask::Slot(ULTIMATE)),
            (BITS.b, lt, Ask::Slot(SUPPORT_1)),
            (BITS.x, both, Ask::Slot(SUPPORT_2)),
            (BITS.a, lt, Ask::Fight(remote::DODGE)),
            (BITS.rb, lt, Ask::Fight(remote::LOCK)),
            (BITS.left, lt, Ask::Fight(remote::LOCK_LEFT)),
            (BITS.right, lt, Ask::Fight(remote::LOCK_RIGHT)),
            (BITS.up, lt, Ask::Fun(FunAction::GokuTransform)),
            (BITS.down, lt, Ask::Fun(FunAction::GokuPowerDown)),
        ] {
            let mut h = hand();
            assert_eq!(h.poll(0, triggers, true).asks, []);
            let d = h.poll(buttons, triggers, true);
            assert_eq!(d.asks, [ask]);
            assert_eq!((d.strip, d.triggers), (buttons, true), "{ask:?}: kept from the title");
            assert_eq!(h.poll(buttons, triggers, true).asks, [], "once a press");
            assert!(!seen.contains(&ask), "{ask:?} twice");
            seen.push(ask);
        }
    }

    #[test]
    fn a_held_technique_goes_on_when_the_panel_s_trigger_is_let_go() {
        let mut h = hand();
        h.poll(0, [1.0, 0.0], true);
        assert!(h.poll(BITS.x, [1.0, 0.0], true).holds);
        // The trigger let go first: the panel goes, the button is still the technique's and still not the title's.
        for t in [0.5, 0.1, 0.0, 0.0] {
            let d = h.poll(BITS.x, [t, 0.0], true);
            assert!(d.holds && d.strip == BITS.x && d.asks.is_empty());
        }
        h.rest();
        assert!(!h.l.on);
        let d = h.poll(0, [0.0, 0.0], true);
        assert_eq!(d, Done::default());
        // The dash the same.
        h.poll(0, [1.0, 0.0], true);
        h.poll(BITS.a, [1.0, 0.0], true);
        assert!(h.poll(BITS.a, [0.0, 0.0], true).dash);
    }

    /// Held 5, 15 and 30 seconds, read 125 times a second, with a reading lost now and then, a trigger that trembles about
    /// what counts as held, a form that changes (he cannot be commanded for a third of a second): on once, off once.
    #[test]
    fn the_layer_held_long_begins_once_and_ends_once() {
        for seconds in [5u64, 15, 30] {
            let mut h = hand();
            let mut turns = 0;
            let mut was = false;
            for i in 0..seconds * 125 {
                let lost = i % 97 < 2 && i > 10;
                let t = if lost { 0.0 } else if i % 5 == 0 { 0.21 + 0.2 * (i % 3) as f32 } else { 0.36 };
                let free = i % 600 < 560;
                h.poll(if i % 40 < 20 { BITS.x } else { 0 }, [if i == 0 { 1.0 } else { t }, 0.0], free);
                turns += u32::from(h.l.on != was);
                was = h.l.on;
            }
            assert!(h.l.on && turns == 1, "{seconds} s: {turns}");
            for _ in 0..40 {
                h.poll(0, [0.0, 0.0], true);
                turns += u32::from(h.l.on != was);
                was = h.l.on;
            }
            assert!(!h.l.on && turns == 2, "{seconds} s: {turns}");
        }
        // He cannot be commanded any more (a weapon, a car): off, though the trigger is held.
        let mut h = hand();
        h.poll(0, [1.0, 0.0], true);
        for _ in 0..60 {
            h.poll(0, [1.0, 0.0], false);
        }
        assert!(!h.l.on);
        // Held all along, and he can be commanded again (the weapon put away): back, without a second press.
        h.poll(0, [1.0, 0.0], true);
        assert!(h.l.on);
        // The title stops for five seconds while it is held: nothing said is not a no.
        for _ in 0..625 {
            h.now += 8;
            layer_step(&mut h.l, 0, 0, [1.0, 0.0], &BITS, None, false, h.now);
            assert!(h.l.on);
        }
    }

    #[test]
    fn the_title_never_sees_half_a_command() {
        let mut h = hand();
        // Pressed slowly: under what counts as held it is the title's own light aim, past it ours until it is all the way back.
        assert!(!h.poll(0, [0.2, 0.0], true).triggers);
        for t in [0.4, 1.0, 0.3, 0.1] {
            assert!(h.poll(0, [t, 0.0], true).triggers, "{t}");
        }
        h.rest();
        assert!(!h.poll(0, [0.0, 0.0], true).triggers);
        // The right one used with it stays ours after the left one is let go: he would strike.
        h.poll(0, [1.0, 0.0], true);
        h.poll(BITS.y, [1.0, 1.0], true);
        assert!(h.poll(0, [0.0, 1.0], true).triggers);
        h.rest();
        assert!(!h.poll(0, [0.0, 0.0], true).triggers);
        // Aiming with a weapon, or in a car: all the title's, even when he may be commanded again before it is let go.
        for free in [false, true] {
            let d = h.poll(BITS.x, [1.0, 0.0], free);
            assert_eq!(d, Done::default(), "{free}");
        }
    }

    #[test]
    fn keys_are_read_as_they_are_written() {
        for k in KEYS_FIRST {
            assert_eq!(key_named(&key_name(k)), Some(k));
        }
        assert_eq!((key_named("f5"), key_named(" q "), key_named("0xde"), key_named("mouse"), key_named("F13"), key_named("0x01")), (Some(0x74), Some(b'Q'), Some(0xDE), None, None, None));
        // None of them is one of his other keys.
        let others = [0x57, 0x58, 0x43, 0x56, 0x5A, 0x51, 0x53, 0x44, 0x20, 0x10, 0x11, 0x70, 0x71, 0x73];
        assert!(KEYS_FIRST.iter().all(|k| !others.contains(k)));
    }

    #[test]
    fn the_signs_are_those_of_his_pad() {
        assert!(prompts_playstation("; a\nMenuMouse = 1\nPrompts = playstation\n") && !prompts_playstation("Prompts = xbox\n") && !prompts_playstation(""));
        for s in [Signs::PlayStation, Signs::Xbox, Signs::Keyboard] {
            let all: Vec<_> = (0..SLOTS as u32).map(|i| slot_signs(i, s)).collect();
            assert!(all.iter().all(|x| !x.is_empty()) && (0..SLOTS).all(|i| !all[..i].contains(&all[i])), "{all:?}");
        }
        assert_eq!(slot_signs(ULTIMATE, Signs::PlayStation), [Sign::Key("R2".into()), Sign::Triangle]);
    }
}
