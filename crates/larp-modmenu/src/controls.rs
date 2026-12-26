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
/// The few words where the panel will stand, while it is not held.
pub static HINT: Pick = pick("LARP_GOKU_PANEL_HINT", "panel_hint", &["on", "off"]);
pub static ALL: [&Pick; 7] = [&LAYOUT, &SYMBOLS, &PANEL, &CAMERA, &GATHER, &FAST, &HINT];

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
/// Two more, of who has no form to turn into: where the others transform and power down.
pub const SECRET_1: u32 = 5;
pub const SECRET_2: u32 = 6;

/// What the layer asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Slot(u32),
    Fight(u32),
    Fun(FunAction),
    /// GOJO's and SUKUNA's switches.
    Switch(crate::features::Feature),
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

/// The two whose techniques are their own: no ki, no gauges, no slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    Gojo,
    Sukuna,
}

/// Which of the two is worn with his own techniques now (in a battle they fight by the runtime, as the others).
pub fn skin() -> Option<Skin> {
    use crate::features::{Feature, is_set};
    if crate::features::goku_skin() {
        None
    } else if is_set(Feature::SukunaSkin) {
        Some(Skin::Sukuna)
    } else {
        is_set(Feature::GojoSkin).then_some(Skin::Gojo)
    }
}

/// What the layer's buttons ask for when one of the two is worn: the same buttons as under RB, the right trigger for the
/// stronger ones (there LB), and their switches on the shoulders.
pub fn skin_layer(bits: &PadBits, skin: Skin, strong: bool) -> Vec<(u32, Ask)> {
    use crate::features::Feature;
    let table = match skin {
        Skin::Gojo => crate::gojo_techniques(bits, strong),
        Skin::Sukuna => crate::sukuna_pad_layout(bits, strong),
    };
    let mut all: Vec<_> = table.into_iter().map(|(b, f)| (b, Ask::Fun(f))).collect();
    if skin == Skin::Gojo {
        all.push((bits.lb, Ask::Switch(Feature::GojoInfinity)));
        all.push((bits.rb, Ask::Switch(Feature::GojoWaterWalk)));
    } else {
        // SUKUNA's RB is his DASH (CURSED CLASH) since 20/12, in WALK ON WATER's place (the player: "juste L2 et après
        // n'importe quelle touche ... walk on water, ça tu peux enlever").
        all.push((bits.rb, Ask::Fun(crate::features::FunAction::SukunaDashCc)));
    }
    all
}

/// One poll: `buttons` as held, `triggers` left and right (0 to 1), `free` whether he can be commanded so now (else the pad
/// is the title's, but what was taken stays taken until let go); `None`: the adapter has not said lately, which closes nothing.
pub fn layer_step(l: &mut Layer, buttons: u32, pressed: u32, triggers: [f32; 2], bits: &PadBits, free: Option<bool>, gather: bool, now: u64) -> Done {
    layer_step_of(l, buttons, pressed, triggers, bits, free, gather, None, now)
}

/// [`layer_step`] for GOJO or SUKUNA (`skin`), or a fighter (none).
#[allow(clippy::too_many_arguments)]
pub fn layer_step_of(l: &mut Layer, buttons: u32, pressed: u32, triggers: [f32; 2], bits: &PadBits, free: Option<bool>, gather: bool, skin: Option<Skin>, now: u64) -> Done {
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
    if let Some(skin) = skin.filter(|_| l.on) {
        for (bit, ask) in skin_layer(bits, skin, down[1]).into_iter().filter(|(b, _)| *b != 0 && pressed & b != 0) {
            l.kept |= bit;
            out.asks.push(ask);
        }
    } else if l.on {
        let guards = buttons & bits.lb != 0;
        for (bit, plain, with_right) in [
            (bits.lb, Ask::Fight(remote::GUARD), Ask::Fight(remote::GUARD)),
            (if guards { bits.x } else { 0 }, Ask::Fight(remote::STRIKE), Ask::Fight(remote::STRIKE)),
            (if guards { 0 } else { bits.x }, Ask::Slot(SPECIAL_1), Ask::Slot(SUPPORT_2)),
            (bits.y, Ask::Slot(SPECIAL_2), Ask::Slot(ULTIMATE)),
            (bits.b, Ask::Slot(SUPPORT_1), Ask::Slot(SUPPORT_1)),
            (bits.a, Ask::Fight(remote::DODGE), Ask::Fight(remote::DODGE)),
            (bits.rb, Ask::Fight(remote::LOCK), Ask::Fight(remote::LOCK)),
            // Left is the teleport to the reticle (the player, 19/12: "une des 4 flèches... la moins nécessaire"): right
            // alone goes round every target, the runtime turning the same way from one to the next.
            (bits.left, Ask::Fun(FunAction::GokuBlink), Ask::Fun(FunAction::GokuBlink)),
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
    out.gathers = gather && skin.is_none() && l.on && l.kept == 0 && !down[1] && now.saturating_sub(l.since) >= 250;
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

/// GOJO or SUKUNA worn, and the adapter's next step for him due: every 15 ms, as a fighter's (14/12, the player's session with
/// SUKUNA: doing nothing, he was stepped every two seconds only. His panel, whose word holds half a second, never stood, its
/// few words came and went, and what follows him, the walk on water first, did as they did).
pub fn skin_due() -> bool {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    skin().is_some() && due(&NEXT, clock())
}

fn due(next: &AtomicU64, now: u64) -> bool {
    now >= next.load(Ordering::Relaxed) && {
        next.store(now + 15, Ordering::Relaxed);
        true
    }
}

/// On foot or flying, no weapon in his hands, as the adapter last said.
pub fn unarmed() -> bool {
    READY.load(Ordering::Relaxed) > clock()
}

/// `None`: nothing was said for half a second (the title stopped for a moment), which is not a no.
pub(crate) fn ready() -> Option<bool> {
    let until = READY.load(Ordering::Relaxed);
    if !(crate::enabled() && !crate::is_open() && crate::features::skin_on() && LAYOUT.get() == 0 && until != 0) {
        return Some(false);
    }
    (until > clock()).then_some(true)
}

/// [`ready`], kept for `ms` after the adapter's last yes: what is drawn does not go and come back with the title's pauses.
pub(crate) fn ready_lately(ms: u64) -> bool {
    ready().unwrap_or_else(|| kept(READY.load(Ordering::Relaxed), ms, clock()))
}

fn kept(until: u64, ms: u64, now: u64) -> bool {
    until != 0 && now < until + ms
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
            Ask::Switch(f) => crate::flip_gojo(f),
        }
    }
}

/// The keyboard's keys (Windows virtual keys), in the order of [`KEY_NAMES`]: `[keys]` of his settings' file.
const KEYS: usize = 12;
const KEY_NAMES: [&str; KEYS] = ["panel", "special_1", "special_2", "ultimate", "support_1", "support_2", "lock", "lock_next", "dash", "guard", "fast_flight", "recharge"];
/// U, the digits, T and Y, N, the key between Shift and the letters: none is the title's nor ours elsewhere. (The panel's was
/// the key left of 1 until 14/12: a small 2 on a French keyboard alone, the apostrophe or nothing on the others.)
/// H, the fast flight's, is the title's again on the ground.
const KEYS_FIRST: [u8; KEYS] = [0x55, 0x31, 0x32, 0x33, 0x34, 0x35, 0x54, 0x59, crate::features::DASH_KEY, 0xE2, 0x48, crate::features::RECHARGE_KEY];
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
    READ.get_or_init(|| {
        std::array::from_fn(|i| match crate::prefs::key(KEY_NAMES[i]).as_deref().and_then(key_named) {
            // Written by the menu before 14/12: the old first key, chosen by nobody.
            Some(0xDE) if i == PANEL_KEY => KEYS_FIRST[i],
            Some(k) => k,
            // An American keyboard has no key there: M, beside the dash's.
            None if i == GUARD && crate::keys::american() => b'M',
            None => KEYS_FIRST[i],
        })
    })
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

pub(crate) fn lock_key() -> u8 {
    keys()[LOCK_KEY]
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

/// The panel's key alone, of who has no fighter's keys (GOJO, SUKUNA).
pub(crate) fn panel_key_in(free: bool, down: &impl Fn(u8) -> bool) {
    let k = keys()[PANEL_KEY];
    if free && k != 0 && down(k) {
        if HELD.fetch_or(BY_KEY, Ordering::Relaxed) & BY_KEY == 0 {
            used(false);
        }
    } else {
        HELD.fetch_and(!BY_KEY, Ordering::Relaxed);
    }
}

/// Whether `vk` is the panel's key.
pub(crate) fn is_panel_key(vk: u8) -> bool {
    vk != 0 && keys()[PANEL_KEY] == vk
}

/// The keys he moves with (and the space bar): held, he plays with the keyboard.
pub(crate) fn walks_in(down: &impl Fn(u8) -> bool) {
    if crate::keys::walking().into_iter().chain([0x26, 0x28, 0x25, 0x27, 0x20]).any(down) {
        used(false);
    }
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

/// A stick pushed is the pad used, as a button is; one at rest, however worn, is not.
pub(crate) fn sticks_in(x: f32, y: f32) {
    if x.hypot(y) > 0.4 {
        used(true);
    }
}

/// When he last turned his view with the right stick (ms of [`clock`]).
static LOOKED: AtomicU64 = AtomicU64::new(0);

pub fn view_stick_in(x: f32, y: f32) {
    sticks_in(x, y);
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
    /// Between two presses or after them (THEN, HOLD): letters alone, no plus about them.
    Word(&'static str),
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
            Sign::Word(w) => (*w).into(),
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
        // Its sign on this keyboard.
        _ => crate::keys::said_key(k).replace("SMALL 2", "\u{b2}"),
    }
}

/// What asks for the technique of `slot`, the layer held (a key alone on the keyboard).
pub fn slot_signs(slot: u32, signs: Signs) -> Vec<Sign> {
    if signs == Signs::Keyboard {
        if let Some(fun) = match slot {
            SECRET_1 => Some(FunAction::GokuTransform),
            SECRET_2 => Some(FunAction::GokuPowerDown),
            _ => None,
        } {
            return crate::keys::said_of(crate::keys::GOKU_AT, crate::keys::Power::Fun(fun)).unwrap_or_default().split('+').map(|k| Sign::Key(k.into())).collect();
        }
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
        SECRET_1 => vec![Sign::Key("UP".into())],
        SECRET_2 => vec![Sign::Key("DOWN".into())],
        _ => Vec::new(),
    }
}

/// A command of the panel: what asks for it, what it is, whether it is on (a switch).
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub signs: Vec<Sign>,
    pub name: String,
    pub on: Option<bool>,
}

fn command(signs: Vec<Sign>, name: &str) -> Command {
    Command { signs, name: name.into(), on: None }
}

/// A part of the panel: its title, its commands.
pub type Part = (String, Vec<Command>);

/// A pad's buttons as `signs` draws them.
struct Buttons {
    playstation: bool,
}

impl Buttons {
    fn named(&self, playstation: &str, xbox: &str) -> Sign {
        Sign::Key(if self.playstation { playstation } else { xbox }.into())
    }
    /// The button of `bit` among [`PLACES`].
    fn of(&self, bit: u32) -> Sign {
        let face = |shape: Sign, letter: char| if self.playstation { shape } else { Sign::Letter(letter) };
        match bit {
            b if b == PLACES.a => face(Sign::Cross, 'A'),
            b if b == PLACES.b => face(Sign::Circle, 'B'),
            b if b == PLACES.x => face(Sign::Square, 'X'),
            b if b == PLACES.y => face(Sign::Triangle, 'Y'),
            b if b == PLACES.lb => self.named("L1", "LB"),
            b if b == PLACES.rb => self.named("R1", "RB"),
            b if b == PLACES.up => way("UP"),
            b if b == PLACES.down => way("DOWN"),
            b if b == PLACES.left => way("LEFT"),
            _ => way("RIGHT"),
        }
    }
    fn all<const N: usize>(&self, bits: [u32; N]) -> Vec<Sign> {
        bits.map(|b| self.of(b)).into()
    }
}

fn way(name: &str) -> Sign {
    Sign::Key(name.into())
}

/// Bits of our own for the pad's tables, to draw them.
const PLACES: PadBits = PadBits { up: 1, down: 2, left: 4, right: 8, a: 0x10, b: 0x20, lb: 0x40, rb: 0x80, x: 0x100, y: 0x200, l3: 0x400, r3: 0x800 };

/// The keys of `power` of `who`, each in its frame; none when it has no key.
fn keys_of(who: u8, power: crate::keys::Power) -> Option<Vec<Sign>> {
    crate::keys::of(who, power)?;
    let said = crate::keys::said_of(who, power)?.replace("SMALL 2", "\u{b2}");
    let mut rest = said.as_str();
    let mut signs = Vec::new();
    for with in ["CTRL+", "SHIFT+"] {
        if let Some(r) = rest.strip_prefix(with) {
            signs.push(way(with.trim_end_matches('+')));
            rest = r;
        }
    }
    signs.push(way(rest));
    Some(signs)
}

/// The techniques outside the slots, by their names here; some have only a few of them.
const OWN: [(FunAction, &str); 8] = [
    (FunAction::GokuKamehameha, "KAMEHAMEHA"),
    (FunAction::GokuSpiritBomb, "SPIRIT BOMB"),
    (FunAction::GokuTeleport, "TRANSMISSION"),
    (FunAction::GokuKiBarrage, "KI BARRAGE"),
    (FunAction::GokuKiai, "KIAI"),
    (FunAction::GokuFlight, "FLIGHT"),
    (FunAction::GokuInstantKamehameha, "INSTANT KAMEHA"),
    (FunAction::GokuSuperKamehameha, "SUPER KAMEHA"),
];

const THEN: Sign = Sign::Word("THEN");

/// What a fighter can do besides his slots' techniques: while the layer is held, without it, his chains of blows.
/// `transforms`: he has forms to turn into; `ten`: his rush is the ten blows of the first game (BT3) with its vanish, else
/// five and a chase; `has`: whether an action is one of his.
pub fn fighter_parts(signs: Signs, transforms: bool, ten: bool, flying: bool, has: impl Fn(FunAction) -> bool) -> Vec<Part> {
    use crate::keys::{GOKU_AT, Power};
    use FunAction as F;
    // The others strike from afar with something else than ki.
    let shot = if ten { "KI BLAST" } else { "RANGED HIT" };
    if signs == Signs::Keyboard {
        let key = |k: u8| Sign::Key(shown_key(k));
        let fun = |f| keys_of(GOKU_AT, Power::Fun(f));
        // Once he fights, the blow's key alone (and the left click) strikes too.
        let alone = |f| crate::keys::of(GOKU_AT, Power::Fun(f)).map(|k| key(k as u8));
        let k = keys();
        let mut moves: Vec<Command> = [(DASH, "DASH / DODGE"), (GUARD, "GUARD"), (LOCK_KEY, "LOCK ON"), (NEXT_KEY, "OTHER TARGET"), (RECHARGE, if ten { "RECHARGE KI" } else { "RECHARGE" })].iter().filter(|c| k[c.0] != 0).map(|c| command(vec![key(k[c.0])], c.1)).collect();
        if let (true, Some(blow)) = (k[GUARD] != 0, alone(F::GokuCombo)) {
            moves.push(command(vec![key(k[GUARD]), blow], "GRAB"));
        }
        let mut more: Vec<(F, &str)> = vec![(F::GokuKiBlast, shot)];
        more.extend(OWN.iter().filter(|o| has(o.0)));
        if transforms {
            more.extend([(F::GokuTransform, "TRANSFORM"), (F::GokuPowerDown, "POWER DOWN")]);
        }
        more.push((F::GokuBlink, "TELEPORT"));
        moves.extend(more.into_iter().filter_map(|(f, name)| Some(command(fun(f)?, name))));
        if flying && k[FAST_KEY] != 0 {
            moves.push(command(vec![key(k[FAST_KEY])], "FAST FLIGHT"));
        }
        let [ahead, back, ..] = crate::keys::walking();
        let chains = match (fun(F::GokuCombo), alone(F::GokuCombo), alone(F::GokuKiBlast)) {
            (Some(first), Some(blow), Some(ki)) => chains(&first, &[blow], &[ki], &[key(k[DASH])], [key(ahead), key(back)], ten),
            _ => Vec::new(),
        };
        return vec![("COMMANDS".into(), moves), ("COMBOS".into(), chains)].into_iter().filter(|p: &Part| !p.1.is_empty()).collect();
    }
    let p = Buttons { playstation: signs == Signs::PlayStation };
    let b = &PLACES;
    let layer = layer_sign(signs);
    let mut held = vec![command(p.all([b.a]), "DASH / DODGE"), command(p.all([b.lb]), "GUARD"), command(p.all([b.lb, b.x]), "GRAB"), command(p.all([b.rb]), "LOCK ON"), command(vec![way("RIGHT")], "TARGET"), command(vec![way("LEFT")], "TELEPORT")];
    if transforms {
        held.extend([command(vec![way("UP")], "TRANSFORM"), command(vec![way("DOWN")], "POWER DOWN")]);
    }
    let mut free = vec![command(p.all([b.rb, b.x]), shot), command([p.all([b.lb, b.rb]), vec![Sign::Word("HOLD")]].concat(), if ten { "RECHARGE KI" } else { "RECHARGE" })];
    for (strong, with) in [(false, p.all([b.rb])), (true, p.all([b.lb, b.rb]))] {
        for (bit, f) in crate::goku_pad_layout(b, strong) {
            if let Some(o) = OWN.iter().find(|o| o.0 == f && has(f)) {
                free.push(command([with.clone(), p.all([bit])].concat(), o.1));
            }
        }
    }
    if flying && FAST.get() == 0 {
        free.push(command(vec![way("L3")], "FAST FLIGHT"));
    }
    // All of them under the same shoulder: the title says it once.
    let blow = p.all([b.a]);
    let chains = chains(&blow, &blow, &p.all([b.x]), &[layer.clone(), p.of(b.a)], [way("STICK UP"), way("STICK DOWN")], ten);
    vec![(format!("{} HELD, WITH", layer.written()), held), (format!("WITHOUT {}", layer.written()), free), (format!("COMBOS, {} HELD", p.of(b.rb).written()), chains)]
}

/// The chains every moveset has: the blows in a row (`first`, then `blow`), what the ki's button (`ki`) ends them by, the
/// dash after a blow that landed.
fn chains(first: &[Sign], blow: &[Sign], ki: &[Sign], dash: &[Sign], [up, down]: [Sign; 2], ten: bool) -> Vec<Command> {
    let of = |parts: &[&[Sign]], name| command(parts.concat(), name);
    vec![
        of(&[first, &[Sign::Word("REPEAT")]], if ten { "10-HIT COMBO" } else { "5-HIT COMBO" }),
        of(&[first, &[Sign::Word("HOLD")]], "CHARGED HIT"),
        of(&[blow, &[THEN], dash], if ten { "VANISH" } else { "CHASE" }),
        of(&[blow, &[THEN], ki], "FINISHER"),
        of(&[blow, &[THEN, up], ki], "LAUNCHER"),
        of(&[blow, &[THEN, down], ki], "SLAM"),
    ]
}

/// GOJO's and SUKUNA's: the layer's buttons, or their keys.
pub fn skin_parts(signs: Signs, skin: Skin) -> Vec<Part> {
    use crate::features::Feature;
    use crate::keys::{GOJO_AT, Power, SUKUNA_AT};
    let who = if skin == Skin::Gojo { GOJO_AT } else { SUKUNA_AT };
    let of = |signs: Vec<Sign>, power: Power| Command {
        signs,
        name: crate::keys::lines(who).iter().find(|l| l.power == power).map_or("", |l| l.label).into(),
        on: if let Power::Switch(f) = power { Some(crate::features::is_set(f)) } else { None },
    };
    if signs == Signs::Keyboard {
        // INFINITY is GOJO's, though its key works for both.
        let his = crate::keys::lines(who).iter().filter(|l| skin == Skin::Gojo || l.power != Power::Switch(Feature::GojoInfinity));
        return vec![("TECHNIQUES".into(), his.filter_map(|l| Some(of(keys_of(who, l.power)?, l.power))).collect())];
    }
    let p = Buttons { playstation: signs == Signs::PlayStation };
    let part = |strong: bool| -> Vec<Command> {
        let mut all = Vec::new();
        for (bit, ask) in skin_layer(&PLACES, skin, strong) {
            match ask {
                Ask::Fun(f) => all.push(of(p.all([bit]), Power::Fun(f))),
                // The same with the right trigger or without: said once.
                Ask::Switch(f) if !strong => all.push(of(p.all([bit]), Power::Switch(f))),
                _ => {}
            }
        }
        all
    };
    let (l2, r2) = if p.playstation { ("L2", "R2") } else { ("LT", "RT") };
    vec![(format!("{l2} HELD, WITH"), part(false)), (format!("{l2} + {r2} HELD, WITH"), part(true))]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GOJO and SUKUNA doing nothing are stepped as often as their panel's word needs (500 ms), and a pause of the title's does
    /// not take it away; what says no does at once.
    #[test]
    fn a_costume_s_panel_stands_while_he_does_nothing() {
        let next = AtomicU64::new(0);
        let steps = (0..1_000u64).filter(|ms| due(&next, 5_000 + ms)).count();
        assert!((60..=70).contains(&steps), "{steps} steps in a second");
        assert!(kept(1_500, 700, 2_100) && !kept(1_500, 700, 2_200) && !kept(0, 700, 100));
    }

    const BITS: PadBits = PadBits { up: 1, down: 2, left: 4, right: 8, l3: 0x40, r3: 0x80, lb: 0x100, rb: 0x200, a: 0x1000, b: 0x2000, x: 0x4000, y: 0x8000 };

    /// GOJO and SUKUNA under the layer's trigger (14/12): the buttons of RB, the right trigger for the stronger ones, the
    /// switches on the shoulders; each button kept from the title, none of the fighters' commands asked.
    #[test]
    fn the_layer_asks_gojo_s_and_sukuna_s_own_techniques() {
        use crate::features::{Feature, FunAction as F};
        let ask = |skin, bit: u32, right: f32| {
            let mut l = Layer::default();
            let step = |l: &mut Layer, b, p, t, now| layer_step_of(l, b, p, t, &BITS, Some(true), true, Some(skin), now);
            step(&mut l, 0, 0, [0.0, 0.0], 10);
            step(&mut l, 0, 0, [1.0, right], 20);
            let done = step(&mut l, bit, bit, [1.0, right], 30);
            assert!(done.strip & bit != 0 && done.triggers && !done.gathers && !done.dash && done.guard == [false; 2]);
            done.asks
        };
        assert_eq!(ask(Skin::Gojo, BITS.x, 0.0), [Ask::Fun(F::GojoBlue)]);
        assert_eq!(ask(Skin::Gojo, BITS.x, 1.0), [Ask::Fun(F::GojoBlueMax)]);
        assert_eq!(ask(Skin::Gojo, BITS.y, 1.0), [Ask::Fun(F::GojoDomain)]);
        assert_eq!(ask(Skin::Gojo, BITS.lb, 0.0), [Ask::Switch(Feature::GojoInfinity)]);
        assert_eq!(ask(Skin::Sukuna, BITS.x, 0.0), [Ask::Fun(F::SukunaDismantle)]);
        assert_eq!(ask(Skin::Sukuna, BITS.y, 1.0), [Ask::Fun(F::SukunaDomain)]);
        assert_eq!(ask(Skin::Sukuna, BITS.rb, 0.0), [Ask::Fun(F::SukunaDashCc)]);
        assert_eq!(ask(Skin::Gojo, BITS.rb, 0.0), [Ask::Switch(Feature::GojoWaterWalk)]);
    }

    /// What he plays with is seen by itself (14/12): walking with the keys shows the keys, a stick pushed the pad's buttons.
    #[test]
    fn the_signs_follow_what_he_plays_with() {
        let _alone = crate::tests::ALONE.lock().unwrap_or_else(|e| e.into_inner());
        sticks_in(0.0, 0.9);
        assert!(by_pad());
        walks_in(&|k| k == crate::keys::walking()[0]);
        assert!(!by_pad());
        sticks_in(0.15, 0.1);
        assert!(!by_pad(), "a worn stick at rest");
        walks_in(&|_| false);
        view_stick_in(-0.8, 0.0);
        assert!(by_pad());
    }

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
            (BITS.left, lt, Ask::Fun(FunAction::GokuBlink)),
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
