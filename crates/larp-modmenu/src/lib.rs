//! LOCAL (29/11/2026, CONFORT MAXIMAL): VICTORY: PERSONAL MOD MENU, the player's in-game menu.
//!
//! This crate is the menu's model: its pages, the cursor, the settings, the notices and what is drawn
//! (lines of text with a style each). It knows nothing of Direct3D or of the title: `larp-gpu` draws
//! [`view`] onto the picture at present time (`host/modmenu.rs`), and `larp-hle`'s input module feeds
//! it the pads ([`pad`]) and, while it is open, gives the title neither the keyboard nor the pads; the
//! settings menu's key thread (`larp-gpu/src/host/menu.rs`) feeds it the keys ([`key_event`]).
//!
//! - `LARP_MOD_MENU=1`: the menu exists (F4, or L3 + R3 on a pad, the two sticks clicked together, opens and closes it). Unset:
//!   nothing of it runs (one cached check a frame), as in the GOLDEN profiles and the benchmarks.
//! - `LARP_MOD_MENU_CONFIG=<file>`: its settings (`mod-menu.toml`, outside the repository).
//!
//! Every gameplay function is listed with its state: until its mechanism has been found and tested in
//! this build of the title (docs/custom/MOD_MENU_ROADMAP.md), it is shown as not available yet and does
//! nothing. Nothing here writes the title's memory, its files or its saves.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

mod commands;
pub mod anim;
pub mod baked;
pub mod catalogue;
pub mod clips;
pub mod doubles;
pub mod config;
pub mod controls;
pub mod features;
pub mod fighters;
pub mod forms;
pub mod fx;
pub mod moves;
pub mod battle;
pub mod characters;
pub mod chosen;
pub mod garments;
pub mod keys;
pub mod hud;
pub mod kame;
pub mod letters;
pub(crate) mod look;
pub mod morphs;
pub mod nodes;
pub mod perf;
pub mod remote;
mod outfits;
pub mod peds;
pub mod places;
pub mod bodies;
pub mod held;
pub mod props;
pub mod scene;
pub mod skel;
pub mod sounds;
pub mod sprites;
pub mod shots;
pub mod stands;
pub mod vfx;
mod pages;
pub mod prefs;
pub mod weapons;

pub use config::{Anchor, Config};
use pages::{ActionId, InfoId, Kind, PageId, SettingId, ToggleId};
pub use catalogue::{Category, Vehicle};
pub use features::Feature;

/// What the menu says it is.
pub const VERSION: &str = "1.9.0";
/// Characters per line (the dot font of `larp-gpu` has capitals, digits and `./-><*:_=()+,!?`).
pub const COLUMNS: usize = 46;
/// Item lines shown at once (the others scroll).
pub const ROWS: usize = 15;
/// The characters the dot font can draw.
pub const CHARSET: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ./-><*:_=()+,!?@ ";
/// How long a notice stays.
const NOTICE: Duration = Duration::from_secs(4);

/// Whether the menu exists in this run (`LARP_MOD_MENU=1`).
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_MOD_MENU").is_some_and(|v| v == "1");
        if on {
            tracing::info!(version = VERSION, "mod menu available (LARP_MOD_MENU=1): F4 or L3 + R3 opens it");
        }
        on
    })
}

/// The clock the plugin's log counts from (its first line), so the time on screen is the log's (the player, 12/12: "un
/// défilement synchronisé entre le menu dans le jeu et tes logs", read on his videos). Set once by the plugin; alone,
/// the first read starts it.
static CLOCK: OnceLock<Instant> = OnceLock::new();

/// The log's start, given by the plugin's log (before any read of the clock).
pub fn set_clock_origin(at: Instant) {
    let _ = CLOCK.set(at);
}

/// Seconds on the log's clock.
pub fn clock_secs() -> f64 {
    CLOCK.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Whether the clock is shown (the menu enabled; `LARP_MOD_CLOCK=0` hides it).
pub fn clock_wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    enabled() && *ON.get_or_init(|| std::env::var_os("LARP_MOD_CLOCK").is_none_or(|v| v != "0"))
}

/// The clock's text: the log's seconds to the tenth, as its lines read.
fn clock_text() -> (String, u64) {
    let secs = clock_secs();
    let tenths = (secs * 10.0) as u64;
    (format!("T {}.{}", tenths / 10, tenths % 10), tenths)
}

/// The clock alone, while the menu is closed: one line (the drawing copies that line only).
pub fn clock_view() -> Option<View> {
    if !clock_wanted() || is_open() {
        return None;
    }
    let (text, tenths) = clock_text();
    let scale = menu().config.scale;
    Some(View { lines: vec![(text, Style::Header)], scale, anchor: Anchor::Left, generation: (1 << 48) | tenths })
}

static OPEN: AtomicBool = AtomicBool::new(false);
/// Gameplay switches the game adapter (`larp-hle`) reads at each input poll.
static INFINITE_HEALTH: AtomicBool = AtomicBool::new(false);
static GOD_MODE: AtomicBool = AtomicBool::new(false);
static FILL_HEALTH: AtomicBool = AtomicBool::new(false);
/// The cheat whose vehicle is asked for (0: none), and what became of the last one.
static SPAWN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static SPAWN_STATUS: Mutex<String> = Mutex::new(String::new());
/// A catalogue vehicle asked for by its model's hash (0: none).
static SPAWN_MODEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// A study asked for by the test menu: the address whose reads are to be logged (0: none).
static WATCH_READ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Whether that study logs writes only.
static WATCH_WRITES_ONLY: AtomicBool = AtomicBool::new(false);
/// The name of the catalogue vehicle asked for, for what is said of it.
static SPAWN_NAME: Mutex<String> = Mutex::new(String::new());
/// One of the title's other cheats asked for, plus one (0: none; cheat 0 is one of them).
static GAME_CHEAT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static GAME_STATUS: Mutex<String> = Mutex::new(String::new());

/// Whether the menu is open now: the title then gets neither the keyboard nor the pads.
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// What the player asks of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Toggle,
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    Close,
}

/// How a line is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Header,
    Path,
    Normal,
    Selected,
    Disabled,
    Notice,
    Footer,
}

/// What to draw: the lines, the size multiple and where.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub lines: Vec<(String, Style)>,
    pub scale: u32,
    pub anchor: Anchor,
    /// Changes whenever the lines change, so the picture is painted again only then.
    pub generation: u64,
}

struct Menu {
    /// The pages opened, each with its cursor; the first is the main page.
    stack: Vec<(PageId, usize)>,
    notice: Option<(String, Instant)>,
    config: Config,
    /// A line the renderer gives (frame rate, memory), shown on the diagnostics page.
    status: String,
    generation: u64,
    /// The character and the line of its keys a key is waited for ([`keys`]).
    waiting: Option<(u8, u8)>,
}

fn menu() -> MutexGuard<'static, Menu> {
    static MENU: OnceLock<Mutex<Menu>> = OnceLock::new();
    MENU.get_or_init(|| Mutex::new(Menu::new(config::load())))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

impl Menu {
    fn new(config: Config) -> Menu {
        pages::ADVANCED.store(config.advanced, Ordering::Relaxed);
        Menu { stack: vec![(PageId::Main, 0)], notice: None, config, status: String::new(), generation: 1, waiting: None }
    }

    fn page(&self) -> (PageId, usize) {
        *self.stack.last().unwrap_or(&(PageId::Main, 0))
    }

    /// The menu's own settings as they are now, kept at once.
    fn keep(&mut self) {
        pages::ADVANCED.store(self.config.advanced, Ordering::Relaxed);
        if let Err(err) = config::save(&self.config) {
            tracing::warn!(%err, "mod menu: its settings not written");
        }
    }

    fn say(&mut self, text: impl Into<String>) {
        self.notice = Some((fit(&text.into()), Instant::now()));
    }

    /// Applies one event; whether anything shown changed.
    fn handle(&mut self, event: Event, open: bool) -> (bool, bool) {
        // Anything but a key (the pad, F4) ends the wait for one.
        let waited = self.wait(None);
        // (the menu open afterwards, the view changed)
        match event {
            Event::Toggle => return (!open, true),
            Event::Close => return (false, open),
            _ if !open => return (false, false),
            Event::Back | Event::Select if waited => return (true, true),
            _ => {}
        }
        let (page, at) = self.page();
        let items = pages::rows(page);
        let n = items.len().max(1);
        match event {
            Event::Up => self.set_cursor((at + n - 1) % n),
            Event::Down => self.set_cursor((at + 1) % n),
            Event::Back => {
                if self.stack.len() > 1 {
                    self.stack.pop();
                    self.notice = None;
                } else {
                    return (false, true);
                }
            }
            Event::Select | Event::Left | Event::Right => {
                let Some(item) = items.get(at) else { return (true, false) };
                match item.kind {
                    Kind::Page(next) if event != Event::Left => {
                        if next == PageId::Spawner {
                            catalogue::ask();
                        }
                        self.stack.push((next, 0));
                        self.notice = None;
                    }
                    Kind::Page(_) => {
                        if self.stack.len() > 1 {
                            self.stack.pop();
                        }
                    }
                    Kind::Unavailable(why) => self.say(why),
                    Kind::Setting(id) => {
                        let step = if event == Event::Left { -1 } else { 1 };
                        self.change(id, step);
                    }
                    Kind::Action(id) if event == Event::Select => {
                        if let Some(open) = self.act(id, &item.label) {
                            return (open, true);
                        }
                    }
                    Kind::Toggle(id) => self.toggle(id),
                    Kind::Action(_) | Kind::Info(_) => return (true, false),
                }
            }
            Event::Toggle | Event::Close => {}
        }
        (true, true)
    }

    /// Begins or ends the wait for a power's key; whether one was waited for.
    fn wait(&mut self, what: Option<(u8, u8)>) -> bool {
        keys::wait(what.is_some());
        std::mem::replace(&mut self.waiting, what).is_some()
    }

    /// A key pressed while a power waits for its own; whether it was for that.
    fn key_chosen(&mut self, vk: u16) -> bool {
        const VK_ESCAPE: u16 = 0x1B;
        const VK_F4: u16 = 0x73;
        let Some((who, line)) = self.waiting else { return false };
        let key = match vk & 0xFF {
            VK_F4 => return false,
            VK_ESCAPE => {
                self.wait(None);
                return true;
            }
            keys::NO_KEY => None,
            _ if keys::allowed(vk) => Some(vk),
            _ => {
                self.say("KEY OF THE MENU : TAKE ANOTHER");
                return true;
            }
        };
        self.wait(None);
        let said = keys::choose(who, line as usize, key);
        self.say(said);
        true
    }

    fn set_cursor(&mut self, at: usize) {
        if let Some(top) = self.stack.last_mut() {
            top.1 = at;
        }
    }

    fn change(&mut self, id: SettingId, step: i32) {
        match id {
            SettingId::Scale | SettingId::Anchor => {
                if id == SettingId::Scale {
                    self.config.scale = (self.config.scale as i32 + step).clamp(1, 4) as u32;
                } else {
                    self.config.anchor = self.config.anchor.next(step);
                }
                self.keep();
            }
            SettingId::Multiplier(w) => features::step_multiplier(w, step),
            SettingId::GuardWeapon => features::step_guard_weapon(step),
            SettingId::GojoLook => features::step_gojo_look(step),
            SettingId::SukunaLook => features::step_sukuna_look(step),
            SettingId::GokuKame => features::set_kame_phases(!features::kame_phases()),
            SettingId::GokuStrict => features::flip_strict(),
            SettingId::SceneCameras => features::flip_scene_cameras(),
            SettingId::GokuVoices => features::step_voices(step),
            SettingId::GokuVolume(i) => prefs::step_volume(i as usize, step),
            SettingId::GokuAura => prefs::step_aura(step),
            SettingId::GokuEffects => features::flip_effects(),
            SettingId::GokuModel => features::flip_model(),
            SettingId::Battle(i) => battle::step(i as usize, step),
            SettingId::Controls(i) => controls::ALL[i as usize].step(step),
            SettingId::Rotations => scene::set_rotations(!scene::rotations_on()),
        }
    }

    /// Runs an action; `Some(open)` when it opens or closes the menu.
    fn act(&mut self, id: ActionId, label: &str) -> Option<bool> {
        match id {
            ActionId::ResetAll => {
                // Every gameplay change off, and the menu's own settings back.
                INFINITE_HEALTH.store(false, Ordering::Relaxed);
                GOD_MODE.store(false, Ordering::Relaxed);
                FILL_HEALTH.store(false, Ordering::Relaxed);
                SPAWN.store(0, Ordering::Relaxed);
                SPAWN_MODEL.store(0, Ordering::Relaxed);
                GAME_CHEAT.store(0, Ordering::Relaxed);
                features::reset();
                battle::set_on(false);
                self.say("RESET ALL : EVERYTHING OFF");
            }
            ActionId::Close => return Some(false),
            ActionId::Key(who, line) => {
                self.notice = None;
                self.wait(Some((who, line)));
            }
            ActionId::FirstKeys(who) => {
                let said = keys::reset(who);
                self.say(said);
            }
            ActionId::FillHealth => {
                FILL_HEALTH.store(true, Ordering::Relaxed);
                self.say("FULL HEALTH REQUESTED");
            }
            ActionId::Spawn(n) => {
                SPAWN.store(n, Ordering::Relaxed);
                tracing::info!(cheat = n, "mod menu: vehicle asked for");
                self.say(format!("CHEAT {n} VEHICLE REQUESTED"));
            }
            ActionId::GameCheat(n) => {
                GAME_CHEAT.store(n + 1, Ordering::Relaxed);
                tracing::info!(cheat = n, "mod menu: game cheat asked for");
                self.say(format!("GAME CHEAT {n} REQUESTED"));
            }
            ActionId::Weather(h) => {
                features::ask_weather(h);
                tracing::info!(weather = format_args!("{h:#x}"), "mod menu: weather asked for");
                self.say(if h == features::WEATHER_NORMAL { "NORMAL WEATHER REQUESTED".to_owned() } else { format!("WEATHER {h:08X} REQUESTED") });
            }
            ActionId::Hour(h) => {
                features::ask_hour(h);
                tracing::info!(hour = h, "mod menu: hour asked for");
                self.say(format!("TIME : {h:02}:00 REQUESTED"));
            }
            ActionId::Revive => {
                features::ask_revive();
                self.say("REVIVE REQUESTED");
            }
            ActionId::Armour => {
                features::ask_armour();
                self.say("FULL ARMOUR REQUESTED");
            }
            ActionId::Up => {
                features::ask_up();
                self.say("TELEPORT : +50 M REQUESTED");
            }
            ActionId::GiveCollection(h) => {
                features::ask_collection(h);
                tracing::info!(collection = format_args!("{h:#010x}"), name = label, "mod menu: weapon collection asked for");
                self.say(format!("{label} : REQUESTED"));
            }
            ActionId::Equip(h) => {
                features::ask_equip(h);
                tracing::info!(weapon = format_args!("{h:#010x}"), name = label, "mod menu: weapon asked for");
                self.say(format!("{label} : EQUIPPED IF YOU HAVE IT"));
            }
            ActionId::Give(c) => {
                features::ask_give(c);
                tracing::info!(collection = format_args!("{c:#010x}"), name = label, "mod menu: weapon give asked for");
                // The weapon of its kind the character carried goes to the car's trunk.
                self.say(format!("{label} : GIVEN, OLD ONE TO THE TRUNK"));
            }
            ActionId::Drop(t) => {
                features::ask_drop(t);
                tracing::info!(pickup = format_args!("{t:#010x}"), name = label, "mod menu: weapon pickup asked for");
                self.say(format!("{label} : DROPPED IN FRONT OF YOU"));
            }
            ActionId::Teleport(g, i) => match places::place(g, i) {
                Some(p) => {
                    features::ask_goto(p.x, p.y, p.z);
                    tracing::info!(name = label, x = p.x, y = p.y, z = p.z, "mod menu: teleport to a place asked for");
                    self.say(format!("TELEPORT : {label}"));
                }
                None => self.say("PLACE NOT FOUND"),
            },
            ActionId::Waypoint => {
                features::ask_waypoint();
                self.say("TELEPORT : TO THE WAYPOINT");
            }
            ActionId::Forward => {
                features::ask_forward();
                self.say("TELEPORT : 5 M FORWARD");
            }
            ActionId::Wear(h) => {
                let off = features::ask_wear(h);
                tracing::info!(garment = format_args!("{h:#010x}"), name = label, off, "mod menu: garment asked for");
                let label = label.trim_end_matches(" (WORN)");
                self.say(if off { format!("{label} : TAKEN OFF") } else { format!("{label} : WORN (TEMPORARY)") });
            }
            ActionId::PlayerModel(m) => {
                features::ask_player_model(m);
                tracing::info!(model = format_args!("{m:#018x}"), name = label, "mod menu: player model asked for");
                self.say(if m == crate::peds::JASON_MODEL { "BACK TO JASON REQUESTED".to_string() } else { format!("{label} : CREATED, THEN TAKEN OVER") });
            }
            ActionId::Unwear(who, c) => {
                features::ask_unwear(who, c);
                tracing::info!(who, category = c, "mod menu: category taken off");
                self.say(format!("{} : {} TAKEN OFF", crate::garments::CHARACTERS[who as usize & 1], crate::garments::CATEGORIES.get(c as usize).map_or("", |(_, l)| *l)));
            }
            ActionId::Bodyguard(model) => {
                features::ask_bodyguard(model);
                tracing::info!(model = format_args!("{model:016x}"), name = label, "mod menu: bodyguard asked for");
                self.say(format!("GUARD : {label} REQUESTED"));
            }
            ActionId::Recruit => {
                features::ask_recruit();
                tracing::info!("mod menu: nearest pedestrian asked as a bodyguard");
                self.say("GUARD : NEAREST PEDESTRIAN REQUESTED");
            }
            ActionId::GuardsAway => {
                features::ask_guards_away();
                tracing::info!("mod menu: bodyguards sent away");
                self.say("BODYGUARDS DISMISSED");
            }
            ActionId::GuardOrder(order) => {
                features::ask_guard_order(order);
                self.say(match order {
                    1 => "GUARDS : FOLLOWING YOU",
                    2 => "GUARDS : WAITING HERE",
                    3 => "GUARDS : NEAREST DISMISSED",
                    5 => "GUARDS : LUCIA BEHAVIOUR COPIED",
                    _ => "GUARDS : LAST ONE DISMISSED",
                });
            }
            ActionId::KeepOutfit => match { let (who, elements) = features::look_elements(); outfits::keep(crate::garments::CHARACTERS[who as usize & 1], elements) } {
                Some(name) => {
                    tracing::info!(name, "mod menu: outfit kept");
                    self.say(format!("{name} SAVED"));
                }
                None => self.say("NOTHING TO SAVE (CHANGE A PIECE FIRST)"),
            },
            ActionId::WearSaved(i) => match outfits::list().into_iter().nth(i as usize) {
                Some(o) => {
                    tracing::info!(name = o.name, elements = o.elements.len(), "mod menu: kept outfit asked for");
                    let who = features::ask_look_set(o.elements);
                    self.say(format!("{} : REQUESTED ({})", o.name, crate::garments::CHARACTERS[who as usize & 1]));
                }
                None => self.say("OUTFIT NOT FOUND"),
            },
            ActionId::DeleteSaved(i) => match outfits::delete(i as usize) {
                Some(name) => {
                    tracing::info!(name, "mod menu: kept outfit deleted");
                    self.say(format!("{name} DELETED"));
                }
                None => self.say("NOT DELETED"),
            },
            ActionId::LookReset(who) => {
                features::ask_look_reset(who);
                tracing::info!(who, "mod menu: own outfit asked for");
                self.say(format!("{} : OWN OUTFIT BACK ON", crate::garments::CHARACTERS[who as usize & 1]));
            }
            ActionId::Outfit(h) => {
                features::ask_outfit(h);
                tracing::info!(outfit = format_args!("{h:#010x}"), name = label, "mod menu: outfit asked for");
                self.say(format!("{label} : REQUESTED"));
            }
            ActionId::BattleReset => {
                battle::ask_reset();
                self.say("BATTLE : LIFE, KI AND PLACES RESET");
            }
            ActionId::World(a) => {
                features::ask_world(a);
                tracing::info!(action = ?a, "mod menu: world action asked for");
                self.say(format!("{label} : REQUESTED"));
            }
            ActionId::Fun(a) => {
                features::ask_fun(a);
                tracing::info!(action = ?a, "mod menu: fun action asked for");
                self.say(format!("{} REQUESTED", a.label()));
            }
            ActionId::Vehicle(a) => {
                features::ask_vehicle(a);
                tracing::info!(action = ?a, "mod menu: vehicle action asked for");
                self.say(format!("{} REQUESTED", a.label()));
            }
            ActionId::SpawnModel(model) => {
                SPAWN_NAME.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&label.to_owned());
                SPAWN_MODEL.store(model, Ordering::Relaxed);
                tracing::info!(name = label, "mod menu: catalogue vehicle asked for");
                self.say(format!("{label} REQUESTED"));
            }
        }
        None
    }

    fn toggle(&mut self, id: ToggleId) {
        match id {
            ToggleId::InfiniteHealth => {
                let on = !INFINITE_HEALTH.load(Ordering::Relaxed);
                INFINITE_HEALTH.store(on, Ordering::Relaxed);
                tracing::info!(on, "mod menu: infinite health");
                self.say(if on { "INFINITE HEALTH : YES (EXPLOSIONS : NO)" } else { "INFINITE HEALTH : NO" });
            }
            ToggleId::GodMode => {
                let on = !GOD_MODE.load(Ordering::Relaxed);
                GOD_MODE.store(on, Ordering::Relaxed);
                tracing::info!(on, "mod menu: god mode");
                self.say(if on { "GOD MODE : YES (GAME INVINCIBILITY)" } else { "GOD MODE : NO" });
            }
            ToggleId::Feature(f) => {
                // GOJO or SUKUNA in a battle is worn through SKIN GOKU: taken off, the game's own character is back.
                let on = if features::lent() == Some(f) {
                    features::set(Feature::GokuSkin, false);
                    false
                } else {
                    features::flip(f)
                };
                features::one_skin(f, on);
                features::settle();
                tracing::info!(feature = ?f, on, "mod menu: native function");
                self.say(format!("{} : {}", f.label(), if on { "YES" } else { "NO" }));
            }
            ToggleId::Battle => {
                if !battle::on() && !battle::there() {
                    self.say(format!("{} : HIS FILES ARE NOT INSTALLED", battle::label(battle::WHO)));
                    return;
                }
                battle::set_on(!battle::on());
                features::settle();
                self.say(if battle::on() { "CUSTOM BATTLE : ON" } else { "CUSTOM BATTLE : OFF" });
            }
            ToggleId::Form(i) => {
                features::set_goku_form(i as usize);
                let who = fighters::of(i as usize).name;
                self.say(if features::goku_skin() { if fighters::of(i as usize).costumes() { "OUTFIT WORN" } else { "FORM TAKEN" }.to_owned() } else { format!("FORM KEPT FOR WHEN YOU PLAY {who}") });
            }
            ToggleId::Fighter(i) => {
                let on = features::play_fighter(i as usize);
                features::settle();
                let who = fighters::FIGHTERS[i as usize].name;
                tracing::info!(who, on, "mod menu: the fighter played");
                self.say(format!("{who} : {}", if on { "YES" } else { "NO" }));
            }
            ToggleId::Advanced => {
                self.config.advanced = !self.config.advanced;
                self.keep();
            }
            ToggleId::FreeKi => {
                features::flip_ki_free();
                let on = features::ki_free();
                tracing::info!(on, "mod menu: GOKU, unlimited ki");
                self.say(if on { "UNLIMITED KI : YES (NOTHING COSTS HIM)" } else { "UNLIMITED KI : NO (AS IN BT3)" });
            }
        }
    }

    fn info(&self, id: InfoId) -> String {
        match id {
            InfoId::Version => format!("VICE SOULS {VERSION}"),
            InfoId::Made(0) => "A FAN MOD, FREE, FOR SOLO PLAY".to_owned(),
            InfoId::Made(_) => "CHARACTERS BELONG TO THEIR OWNERS".to_owned(),
            InfoId::Played => format!("PLAYED NOW : {}", features::played()),
            InfoId::Keys => "KEYS : F4, ARROWS, ENTER, BACKSPACE, ESC".to_owned(),
            InfoId::KeyColumns => tabbed("COMMAND", "KEY", ""),
            InfoId::KeyHelp => "ENTER ON A LINE, THEN ITS NEW KEY".to_owned(),
            InfoId::GojoColumns => tabbed("TECHNIQUE", "KEYBOARD", "PAD"),
            InfoId::GokuRecharge => tabbed("RECHARGE KI", &format!("{} (HOLD)", controls::written_key(controls::recharge_key())), "LB+RB"),
            InfoId::Guard => tabbed("GUARD / PARRY", &controls::written_key(controls::guard_key()), "L2+L1"),
            InfoId::Grab => tabbed("GRAB", &format!("GUARD+{}", controls::written_key(keys::of(keys::GOKU_AT, keys::Power::Fun(features::FunAction::GokuCombo)).unwrap_or(0) as u8)), "L2+L1+X"),
            InfoId::Lock => tabbed("LOCK ON / LET GO", &controls::written_key(controls::lock_key()), "L2+R1"),
            InfoId::FastFlight => tabbed("FAST FLIGHT (FLYING)", &controls::fast_key(), if controls::FAST.get() == 0 { "L3" } else { "L2+CROSS (HOLD)" }),
            InfoId::LockNext => tabbed("OTHER TARGET", &controls::written_key(keys::of(keys::GOKU_AT, keys::Power::Held(7)).unwrap_or(0) as u8), "L2+LEFT/RIGHT"),
            // The commands as they are now: from the layout and the keys themselves.
            InfoId::Command(i) => {
                let written = |signs: &[controls::Sign]| signs.iter().map(controls::Sign::written).collect::<Vec<_>>().join("+");
                let name = ["SPECIAL 1", "SPECIAL 2", "ULTIMATE", "SUPPORT 1", "SUPPORT 2"][i as usize % 5];
                // The column is short: the longest sign is cut to its first letters.
                let pad = format!("L2+{}", written(&controls::slot_signs(u32::from(i), controls::Signs::PlayStation))).replace("R2+TRIANGLE", "R2+TRIANG.");
                tabbed(name, &written(&controls::slot_signs(u32::from(i), controls::Signs::Keyboard)), if controls::LAYOUT.get() == 0 { &pad } else { "-" })
            }
            InfoId::Pad => "PAD : L3+R3, D-PAD, A, B".to_owned(),
            InfoId::Status => {
                if self.status.is_empty() {
                    "STATS : -".to_owned()
                } else {
                    format!("STATS : {}", self.status)
                }
            }
            InfoId::Config => match config::path() {
                Some(_) => "SETTINGS : KEPT IN A FILE".to_owned(),
                None => "SETTINGS : NO FILE".to_owned(),
            },
            InfoId::NoFavourite => "NO FAVORITES YET".to_owned(),
            InfoId::Catalogue => "VEHICLES : READING THE GAME CATALOGUE...".to_owned(),
            InfoId::Spawn => {
                let s = SPAWN_STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if s.is_empty() { "GAME CHEATS : VEHICLES (MODELS TO CHECK)".to_owned() } else { s }
            }
            InfoId::Weapons => "NO WEAPON LIST (LOCAL FILE)".to_owned(),
            InfoId::Collections => "A SET REPLACES YOUR CURRENT WEAPONS".to_owned(),
            InfoId::Game => {
                let s = GAME_STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if s.is_empty() { "HEALTH : NOT SEARCHED YET".to_owned() } else { s }
            }
        }
    }

    fn view(&mut self) -> View {
        if self.notice.as_ref().is_some_and(|(_, at)| at.elapsed() > NOTICE) {
            self.notice = None;
        }
        let (page, at) = self.page();
        let items = pages::rows(page);
        let clock = if clock_wanted() { clock_text().0 } else { String::new() };
        let mut lines = vec![
            (fit(&format!("vicesouls  {clock:<12}{:>width$}", format!("V{VERSION}"), width = COLUMNS.saturating_sub(23))), Style::Header),
            (fit(&self.path()), Style::Path),
            (String::new(), Style::Normal),
        ];
        let first = at.saturating_sub(ROWS / 2).min(items.len().saturating_sub(ROWS));
        for (row, item) in items.iter().enumerate().skip(first).take(ROWS) {
            let cursor = if row == at { '>' } else { ' ' };
            let (value, style) = match item.kind {
                Kind::Page(_) => (">".to_owned(), Style::Normal),
                Kind::Unavailable(_) => ("NOT YET".to_owned(), Style::Disabled),
                Kind::Setting(id) => (format!("< {} >", self.setting_text(id)), Style::Normal),
                Kind::Action(_) => (String::new(), Style::Normal),
                Kind::Info(_) => (String::new(), Style::Footer),
                // A cross when on (the player, 30/11).
                Kind::Toggle(id) => (if self.toggled(id) { "(X)".to_owned() } else { "( )".to_owned() }, Style::Normal),
            };
            let text = match item.kind {
                Kind::Info(id) => {
                    let said = self.info(id);
                    let mut parts = said.split('\t');
                    match (parts.next(), parts.next(), parts.next()) {
                        (Some(name), Some(key), pad) => format!("{cursor} {}", columns(name, key, pad.unwrap_or(""))),
                        _ => format!("{cursor} {said}"),
                    }
                }
                // `NAME\tKEY\tPAD`: in columns, under the page's heading (the GOJO page).
                _ if item.label.contains('\t') => {
                    let mut parts = item.label.split('\t');
                    let (name, mut key, pad) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                    if matches!(item.kind, Kind::Action(ActionId::Key(who, line)) if self.waiting == Some((who, line))) {
                        key = "< PRESS A KEY >";
                    }
                    let label = format!("{cursor} {}", columns(name, key, pad)).trim_end().to_owned();
                    let pad = COLUMNS.saturating_sub(label.len() + value.len()).max(1);
                    format!("{label}{}{value}", " ".repeat(pad))
                }
                _ => {
                    let label = format!("{cursor} {}", item.label);
                    let pad = COLUMNS.saturating_sub(label.len() + value.len()).max(1);
                    format!("{label}{}{value}", " ".repeat(pad))
                }
            };
            let style = if row == at { Style::Selected } else { style };
            lines.push((fit(&text), style));
        }
        while lines.len() < 3 + ROWS {
            lines.push((String::new(), Style::Normal));
        }
        lines.push((fit(look::BY), Style::Footer));
        match &self.notice {
            Some((text, _)) => lines.push((text.clone(), Style::Notice)),
            None if self.waiting.is_some() => lines.push((fit("PRESS A KEY  (DEL : NO KEY, ESC : CANCEL)"), Style::Notice)),
            None => {
                let hint = items.get(at).map_or("", |i| pages::hint(i.kind));
                lines.push((fit(if hint.is_empty() { "UP/DOWN  ENTER  BACK  F4 CLOSE" } else { hint }), Style::Footer));
            }
        }
        View { lines, scale: self.config.scale, anchor: self.config.anchor, generation: self.generation }
    }

    /// The page as [`look`] draws it: the same lines as [`Menu::view`]'s, their parts apart.
    fn sheet(&mut self) -> look::Sheet {
        if self.notice.as_ref().is_some_and(|(_, at)| at.elapsed() > NOTICE) {
            self.notice = None;
            self.generation += 1;
        }
        let (page, at) = self.page();
        let items = pages::rows(page);
        let first = at.saturating_sub(ROWS / 2).min(items.len().saturating_sub(ROWS));
        let line = |(row, item): (usize, &pages::Row)| {
            let value = match item.kind {
                Kind::Page(_) => look::Value::Page,
                Kind::Unavailable(_) => look::Value::NotYet,
                Kind::Setting(id) => look::Value::Setting(self.setting_text(id)),
                Kind::Action(_) | Kind::Info(_) => look::Value::None,
                Kind::Toggle(id) => look::Value::On(self.toggled(id)),
            };
            let (text, said) = if let Kind::Info(id) = item.kind { (self.info(id), true) } else { (item.label.clone(), false) };
            let mut parts = text.split('\t').map(str::to_owned);
            let label = parts.next().unwrap_or_default();
            let mut keys = parts.next().map(|k| (k, parts.next().unwrap_or_default()));
            if let (Some(k), Kind::Action(ActionId::Key(who, n))) = (&mut keys, item.kind)
                && self.waiting == Some((who, n))
            {
                k.0 = "PRESS A KEY".to_owned();
            }
            look::Line { label, keys, value, said, picked: row == at }
        };
        let lines = items.iter().enumerate().skip(first).take(ROWS).map(line).collect();
        let notice = self.notice.as_ref().map(|n| n.0.clone()).or_else(|| self.waiting.map(|_| "PRESS A KEY  (DEL : NO KEY, ESC : CANCEL)".to_owned()));
        look::Sheet {
            path: self.stack.iter().map(|(p, _)| pages::title(*p)).collect(),
            lines,
            first,
            total: items.len(),
            notice,
            hint: items.get(at).map_or("", |i| pages::hint(i.kind)).to_owned(),
            clock: if clock_wanted() { clock_text().0 } else { String::new() },
            scale: self.config.scale,
            anchor: self.config.anchor,
        }
    }

    fn toggled(&self, id: ToggleId) -> bool {
        match id {
            ToggleId::InfiniteHealth => INFINITE_HEALTH.load(Ordering::Relaxed),
            ToggleId::GodMode => GOD_MODE.load(Ordering::Relaxed),
            ToggleId::Feature(f) => features::is_set(f) && features::lent().is_none_or(|_| f != Feature::GokuSkin) || features::lent() == Some(f),
            ToggleId::FreeKi => features::ki_free(),
            ToggleId::Form(i) => features::goku_form() == i as usize,
            ToggleId::Fighter(i) => features::plays_fighter(i as usize),
            ToggleId::Advanced => self.config.advanced,
            ToggleId::Battle => battle::on(),
        }
    }

    fn setting_text(&self, id: SettingId) -> String {
        match id {
            SettingId::Scale => format!("X{}", self.config.scale),
            SettingId::Anchor => self.config.anchor.label().to_owned(),
            SettingId::Multiplier(w) => format!("X{}", features::multiplier(w)),
            SettingId::GuardWeapon => features::guard_weapon_label(),
            SettingId::GojoLook => features::gojo_look_label(),
            SettingId::SukunaLook => features::sukuna_look_label(),
            SettingId::GokuKame => if features::kame_phases() { "PHASES" } else { "CLASSIC" }.to_owned(),
            SettingId::GokuStrict => if features::strict() { "BT3" } else { "WHILE HELD" }.to_owned(),
            SettingId::SceneCameras => if features::scene_cameras() { "THE SOURCE'S" } else { "OFF" }.to_owned(),
            SettingId::GokuVoices => ["OURS", "BT3 JAPANESE", "BT3 ENGLISH"][features::voices()].to_owned(),
            SettingId::GokuVolume(i) => prefs::volume(i as usize).to_string(),
            SettingId::GokuAura => format!("{}", prefs::aura_percent()),
            SettingId::GokuModel => features::model_label(),
            SettingId::Battle(i) => battle::label(i as usize),
            SettingId::GokuEffects => if features::bt3_effects() { "BT3" } else { "OURS" }.to_owned(),
            SettingId::Controls(i) => controls::ALL[i as usize].name().to_ascii_uppercase(),
            SettingId::Rotations => if scene::rotations_on() { "ROTATIONS" } else { "POSITIONS" }.to_owned(),
        }
    }

    fn path(&self) -> String {
        self.stack.iter().map(|(p, _)| pages::title(*p)).collect::<Vec<_>>().join(" > ")
    }
}

/// A row's three columns (technique, keyboard key, pad buttons), each at its place so the page reads as a table.
fn columns(name: &str, key: &str, pad: &str) -> String {
    format!("{name:<17} {key:<12} {pad}")
}

/// The same three, before they are put in columns.
fn tabbed(name: &str, key: &str, pad: &str) -> String {
    format!("{name}\t{key}\t{pad}")
}

/// A line made drawable: capitals, no character the font lacks, no longer than a line.
pub(crate) fn fit(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'À' | 'Â' => 'A',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => 'E',
            'î' | 'ï' | 'Î' => 'I',
            'ô' | 'ö' | 'Ô' => 'O',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' => 'U',
            'ç' | 'Ç' => 'C',
            '\'' | '"' | '[' | ']' | '|' | '#' | '%' => ' ',
            c => c.to_ascii_uppercase(),
        })
        .map(|c| if CHARSET.contains(c) { c } else { ' ' })
        .collect();
    plain.chars().take(COLUMNS).collect()
}

/// Gives the menu an event (from the keyboard or a pad); the title's input is cut while it is open.
pub fn handle(event: Event) {
    if !enabled() {
        return;
    }
    let mut m = menu();
    let (open, changed) = m.handle(event, is_open());
    if open && !is_open() {
        m.notice = None;
        sprites::read_ahead();
    }
    OPEN.store(open, Ordering::Relaxed);
    if changed {
        m.generation += 1;
    }
}

/// Added to a GOJO key by the key thread when Shift, Ctrl was held with it.
pub const KEY_SHIFT: u16 = 0x100;
pub const KEY_CTRL: u16 = 0x200;

/// Shift and Ctrl (the generic codes and both sides). Darner's keyboard stand-in pad presses L3 with Shift and R3 with
/// Ctrl: held with GOJO's keys (Shift + W, Ctrl + X…) they would also crouch or look back. While SKIN GOJO is on the
/// title gets neither, as on the earlier base where they pressed nothing.
const MODIFIERS: [u8; 6] = [0x10, 0x11, 0xA0, 0xA1, 0xA2, 0xA3];

/// Whether F2 is the character's (Infinity, Shift + F2 water walk, unless the player put them elsewhere): Darner's advisor (F2) waits while SKIN GOJO is on.
pub fn takes_f2() -> bool {
    enabled() && features::skin_on() && keys::taken(0x71)
}

/// The keys the title is given of `held`: not those still held from the menu (`stuck`), and with SKIN GOJO on
/// (`gojo`) not GOJO's keys nor Shift and Ctrl.
fn title_keys(held: Vec<u8>, stuck: &[u8], gojo: bool) -> Vec<u8> {
    held.into_iter().filter(|k| !stuck.contains(k) && !(gojo && gojo_holds(*k))).collect()
}

/// The keys of the character worn ([`keys`]) and Shift and Ctrl (Windows virtual keys), kept from the title while SKIN GOJO is on.
fn gojo_holds(vk: u8) -> bool {
    keys::taken(vk) || MODIFIERS.contains(&vk) || features::goku_skin() && controls::takes_key(vk) || features::skin_on() && controls::is_panel_key(vk)
}

/// Whether the title must not see `vk` (a Windows virtual key, as the layout gives it) held. For readers of the
/// keyboard other than [`keys_for_title`]: Darner's mouse-and-keyboard (`bindings.ini`, `View = V`, `A = Shift`,
/// `LS = Ctrl`) reads the keys itself. With SKIN GOJO on, GOJO's keys and Shift and Ctrl.
pub fn withheld_from_title(vk: u8) -> bool {
    enabled() && features::skin_on() && gojo_holds(vk)
}

/// A key the settings menu's key thread saw go down (Windows virtual key, plus [`KEY_SHIFT`] and [`KEY_CTRL`] for the
/// GOJO keys); whether the menu took it.
/// Told every few milliseconds by the keys' watch (`ours`: our window has the focus): whether the key of SUKUNA's DASH
/// (CURSED CLASH) is held, its letter alone (Shift and Ctrl may be let go while he runs).
pub fn keys_held(ours: bool, down: &dyn Fn(u16) -> bool) {
    let key = keys::of(keys::SUKUNA_AT, keys::Power::Fun(features::FunAction::SukunaDashCc)).unwrap_or(0) & 0xFF;
    features::dash_key_in(ours && key != 0 && !is_open() && down(key));
}

pub fn key_event(vk: u16) -> bool {
    const VK_BACK: u16 = 0x08;
    const VK_RETURN: u16 = 0x0D;
    const VK_ESCAPE: u16 = 0x1B;
    const VK_LEFT: u16 = 0x25;
    const VK_UP: u16 = 0x26;
    const VK_RIGHT: u16 = 0x27;
    const VK_DOWN: u16 = 0x28;
    const VK_F4: u16 = 0x73;
    if !enabled() {
        return false;
    }
    // The techniques of the character worn, menu closed (else the keys stay the title's).
    if !is_open() && features::skin_on() {
        match keys::pressed(vk) {
            Some(keys::Power::Fun(t)) => {
                features::ask_fun(t);
                return true;
            }
            Some(keys::Power::Switch(f)) => {
                flip_gojo(f);
                return true;
            }
            // Read while held (`controls::keys_in`).
            Some(keys::Power::Held(_)) | None => {}
        }
    }
    if is_open() {
        let mut m = menu();
        if m.key_chosen(vk) {
            m.generation += 1;
            return true;
        }
    }
    let vk = vk & 0xFF;
    let event = match vk {
        VK_F4 => Event::Toggle,
        _ if !is_open() => return false,
        VK_UP => Event::Up,
        VK_DOWN => Event::Down,
        VK_LEFT => Event::Left,
        VK_RIGHT => Event::Right,
        VK_RETURN => Event::Select,
        VK_BACK => Event::Back,
        VK_ESCAPE => Event::Close,
        _ => return false,
    };
    handle(event);
    true
}

/// The title's bit values of the buttons the menu reads (`larp-hle`'s pad layout).
#[derive(Clone, Copy, Debug)]
pub struct PadBits {
    pub up: u32,
    pub down: u32,
    pub left: u32,
    pub right: u32,
    pub a: u32,
    pub b: u32,
    pub lb: u32,
    pub rb: u32,
    /// The other two face buttons (GOJO's techniques under RB).
    pub x: u32,
    pub y: u32,
    /// The sticks' clicks (L3, R3): both together open and close the menu.
    pub l3: u32,
    pub r3: u32,
}

/// How long a stick's click alone is kept from the title, waiting for the other (ms): pressed together by hand,
/// the two come within a few polls.
const CHORD_WAIT_MS: u64 = 120;
/// A click let go before that wait ended is given to the title afterwards for this many polls (8 ms each), so a
/// short tap (crouch, look behind) still reaches it.
const CHORD_REPLAY_POLLS: u32 = 6;

/// The menu's combination, L3 + R3 (the player, 04/12: LB + RB + up drew the weapon or took cover). A click alone
/// is held back until the other comes or the wait ends, so neither reaches the title when both are pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Chord {
    /// The click held back, and since when (ms).
    waiting: u32,
    since: u64,
    /// The clicks given late to the title, and for how many more polls.
    replay: u32,
    replay_left: u32,
}

/// One poll of the combination: whether the menu toggles, the buttons hidden from the title, those added.
fn chord_step(c: &mut Chord, buttons: u32, pressed: u32, chord: u32, now: u64, open: bool) -> (bool, u32, u32) {
    let add = if c.replay_left > 0 {
        c.replay_left -= 1;
        c.replay
    } else {
        0
    };
    if buttons & chord == chord && pressed & chord != 0 && (open || pressed & chord == chord || c.waiting != 0) {
        *c = Chord::default();
        return (true, 0, 0);
    }
    if c.waiting != 0 {
        if buttons & c.waiting == 0 {
            // Let go before the other came: a tap, given now.
            *c = Chord { replay: c.waiting, replay_left: CHORD_REPLAY_POLLS, ..Chord::default() };
            return (false, 0, c.replay);
        }
        if now.saturating_sub(c.since) < CHORD_WAIT_MS {
            return (false, c.waiting, add);
        }
        c.waiting = 0;
        return (false, 0, add);
    }
    if !open && pressed & chord != 0 && buttons & chord != chord {
        c.waiting = pressed & chord;
        c.since = now;
        return (false, c.waiting, add);
    }
    (false, 0, add)
}

/// What the title may see of the pads this poll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadUse {
    /// All of them (the menu is closed and nothing it took is still held).
    Title,
    /// Idle pads (the menu is open).
    Idle,
    /// The pads without these buttons: held when the menu closed, hidden until let go (B or the
    /// combination that closed it must not reach the title).
    Strip(u32),
    /// The pads without `strip` and with `add` (a stick's click held back by the combination, then given late).
    Adjust { strip: u32, add: u32 },
    /// The menu is open: the pads without these buttons (the menu's own), the sticks and triggers as they are, so
    /// the character still moves (11/12, the player).
    Open(u32),
}

/// GOJO SATORU's techniques on the pad (11/12, the player): RB held, then a face button for the main attacks (X BLUE,
/// B RED, Y HOLLOW PURPLE, A kept for the TAKE-DOWN) or the D-pad for the others; LB held too gives the stronger
/// layer, as Shift and Ctrl do on the keyboard. INFINITY and WALK ON WATER are not on the pad (the menu and F2).
pub fn gojo_pad_layout(bits: &PadBits, strong: bool) -> Vec<(u32, features::FunAction)> {
    if features::is_set(features::Feature::SukunaSkin) {
        return sukuna_pad_layout(bits, strong);
    }
    if features::is_set(features::Feature::GokuSkin) {
        return goku_pad_layout(bits, strong);
    }
    gojo_techniques(bits, strong)
}

/// GOJO's own, whoever is worn.
pub fn gojo_techniques(bits: &PadBits, strong: bool) -> Vec<(u32, features::FunAction)> {
    use features::FunAction as T;
    if strong {
        vec![
            (bits.x, T::GojoBlueMax),
            (bits.b, T::GojoRedMax),
            (bits.y, T::GojoDomain),
            (bits.a, T::GojoTakedown),
            (bits.up, T::GojoDomainFlash),
            (bits.right, T::GojoRedSmash),
        ]
    } else {
        vec![
            (bits.x, T::GojoBlue),
            (bits.b, T::GojoRed),
            (bits.y, T::GojoPurple),
            (bits.a, T::GojoTakedown),
            (bits.up, T::GojoTeleport),
            (bits.left, T::GojoBlueBlast),
            (bits.right, T::GojoRedPistol),
            (bits.down, T::GojoTaunt),
        ]
    }
}

/// GOKU's techniques on the pad (SKIN GOKU on), laid out as GOJO's: RB with X KI BLAST, B KAMEHAMEHA, Y SPIRIT BOMB, A
/// COMBO, up INSTANT TRANSMISSION, left KI BARRAGE, right KIAI, down FLIGHT; LB + RB with X INSTANT KAMEHAMEHA, B SUPER
/// KAMEHAMEHA, Y TRANSFORM, A DASH / DODGE (held, with the left stick), down POWER DOWN. While he flies the left stick moves him along the camera, the triggers up
/// and down.
pub fn goku_pad_layout(bits: &PadBits, strong: bool) -> Vec<(u32, features::FunAction)> {
    use features::FunAction as T;
    if strong {
        vec![(bits.x, T::GokuInstantKamehameha), (bits.b, T::GokuSuperKamehameha), (bits.y, T::GokuTransform), (bits.a, T::GokuDash), (bits.down, T::GokuPowerDown)]
    } else {
        vec![
            (bits.x, T::GokuKiBlast),
            (bits.b, T::GokuKamehameha),
            (bits.y, T::GokuSpiritBomb),
            (bits.a, T::GokuCombo),
            (bits.up, T::GokuTeleport),
            (bits.left, T::GokuKiBarrage),
            (bits.right, T::GokuKiai),
            (bits.down, T::GokuFlight),
        ]
    }
}

/// SUKUNA's techniques on the pad (SKIN SUKUNA on), laid out as GOJO's: RB with X DISMANTLE, B CLEAVE, Y FLAME ARROW,
/// A COMBO, up TELEPORT, left DASH CLEAVE, right GROUND STOMP, down LAUGH; LB + RB with X DISMANTLE WIDE, B
/// GROUND SLAM, Y MALEVOLENT SHRINE, A DISMANTLE (CURSED CLASH), up SHRINE WITHOUT A BARRIER, left MAHORAGA, right
/// WHEEL. His DASH (CURSED CLASH) is L2 + RB (`controls::skin_layer`).
pub fn sukuna_pad_layout(bits: &PadBits, strong: bool) -> Vec<(u32, features::FunAction)> {
    use features::FunAction as T;
    if strong {
        vec![
            (bits.x, T::SukunaDismantleMax),
            (bits.b, T::SukunaSlam),
            (bits.y, T::SukunaDomain),
            (bits.a, T::SukunaDismantleCc),
            (bits.up, T::SukunaShrine),
            (bits.left, T::SukunaMahoraga),
            (bits.right, T::SukunaWheel),
        ]
    } else {
        vec![
            (bits.x, T::SukunaDismantle),
            (bits.b, T::SukunaCleave),
            (bits.y, T::SukunaFuga),
            (bits.a, T::SukunaCombo),
            (bits.up, T::SukunaTeleport),
            (bits.left, T::SukunaDashCleave),
            (bits.right, T::SukunaStomp),
            (bits.down, T::SukunaLaugh),
        ]
    }
}

/// One pad poll of GOJO's combinations: the techniques the presses ask for, and the buttons kept from the title.
/// `kept` carries the buttons used under RB from poll to poll: each stays away from the title until it is let go,
/// even once RB is (else letting RB go first would give the title a jump or a punch). RB itself, LB and the buttons
/// the layer leaves free always reach the title.
pub fn gojo_pad_step(buttons: u32, pressed: u32, bits: &PadBits, kept: &mut u32) -> (Vec<features::FunAction>, u32) {
    let rb = buttons & bits.rb == bits.rb && bits.rb != 0;
    let mut asked = Vec::new();
    if rb {
        let strong = buttons & bits.lb == bits.lb && bits.lb != 0;
        let mut used = 0;
        for (bit, what) in gojo_pad_layout(bits, strong) {
            used |= bit;
            if bit != 0 && pressed & bit != 0 {
                asked.push(what);
            }
        }
        *kept |= buttons & used;
    }
    *kept &= buttons;
    (asked, *kept)
}

/// The buttons the open menu takes from the title: its own (D-pad, A, B) and the sticks' clicks of its combination.
pub fn menu_buttons(bits: &PadBits) -> u32 {
    bits.up | bits.down | bits.left | bits.right | bits.a | bits.b | bits.l3 | bits.r3
}

/// SKIN GOJO's switches (INFINITY, WALK ON WATER), from a key or the pad: flipped, said in the menu's notice.
pub(crate) fn flip_gojo(f: features::Feature) {
    let now = features::flip(f);
    let mut m = menu();
    m.say(format!("{} {}", f.label(), if now { "ON" } else { "OFF" }));
    m.generation += 1;
}

static PAD_WAS_OPEN: AtomicBool = AtomicBool::new(false);
static PAD_STRIP: AtomicU32 = AtomicU32::new(0);

/// [`pad_with`] for a reader that does not give the triggers: the techniques' layer (`controls`) is not there.
pub fn pad(buttons: u32, bits: &PadBits) -> PadUse {
    pad_with(buttons, [0.0; 2], bits).0
}

/// The pads' buttons this poll (all pads together) and their triggers (left, right, 0 to 1): the menu's combination and
/// navigation taken, and what the title may see; whether the triggers are kept from it too.
pub fn pad_with(buttons: u32, triggers: [f32; 2], bits: &PadBits) -> (PadUse, bool) {
    static LAYER: Mutex<controls::Layer> = Mutex::new(controls::Layer { on: false, since: 0, down: 0, free: 0, right: false, was: [false; 2], kept: 0, asked: 0, dash: 0, guard: [0; 2] });
    static LAST: AtomicU32 = AtomicU32::new(0);
    if !enabled() {
        return (PadUse::Title, false);
    }
    let pressed = buttons & !LAST.swap(buttons, Ordering::Relaxed);
    if pressed != 0 || triggers[0].max(triggers[1]) > 0.35 {
        controls::used(true);
    }
    // The duel of beams has the four buttons of his thumb: the title and the techniques see none of them.
    let all = buttons;
    let thumb = if controls::dueling() && !is_open() { bits.a | bits.b | bits.x | bits.y } else { 0 };
    controls::pushed((pressed & thumb).count_ones());
    let (buttons, pressed) = (buttons & !thumb, pressed & !thumb);
    let gathers = controls::GATHER.get() == 1;
    let (mut layer, on) = {
        let mut l = LAYER.lock().unwrap_or_else(|e| e.into_inner());
        (controls::layer_step_of(&mut l, buttons, pressed, triggers, bits, controls::ready(), gathers, controls::skin(), controls::clock()), l.on)
    };
    controls::layer_in(on, triggers[0]);
    controls::done(&layer.asks);
    // SUKUNA's DASH (CURSED CLASH), L2 + RB: he runs while RB is held, L2 let go or not.
    {
        static RUNS: AtomicBool = AtomicBool::new(false);
        let asked = layer.asks.contains(&controls::Ask::Fun(features::FunAction::SukunaDashCc));
        let runs = (asked || RUNS.load(Ordering::Relaxed)) && all & bits.rb != 0;
        RUNS.store(runs, Ordering::Relaxed);
        features::dash_pad_in(runs);
    }
    // RB and the buttons under it are the layer's while it is held; what it took stays its own until let go.
    let hidden = layer.strip | if on { bits.rb } else { 0 };
    layer.strip |= all & thumb;
    let used = pad_rest(all, buttons & !hidden, on, &layer, bits);
    let used = if layer.strip == 0 {
        used
    } else {
        match used {
            PadUse::Title => PadUse::Strip(layer.strip),
            PadUse::Strip(s) => PadUse::Strip(s | layer.strip),
            PadUse::Adjust { strip, add } => PadUse::Adjust { strip: strip | layer.strip, add: add & !layer.strip },
            PadUse::Open(m) => PadUse::Open(m | layer.strip),
            PadUse::Idle => PadUse::Idle,
        }
    };
    (used, layer.triggers)
}

/// [`pad_with`] past the layer: `all` the buttons held, `buttons` those the layer (`on`) leaves.
fn pad_rest(all: u32, buttons: u32, on: bool, layer: &controls::Done, bits: &PadBits) -> PadUse {
    static BEFORE: AtomicU32 = AtomicU32::new(0);
    static CHORD: Mutex<Chord> = Mutex::new(Chord { waiting: 0, since: 0, replay: 0, replay_left: 0 });
    // A button the layer lets go of is not a press for the others.
    let before = BEFORE.swap(all, Ordering::Relaxed);
    let pressed = buttons & !before;
    let now = controls::clock();
    let (toggle, mut hide, mut add) = chord_step(&mut CHORD.lock().unwrap_or_else(|e| e.into_inner()), buttons, pressed, bits.l3 | bits.r3, now, is_open());
    // His fast flight, in the air: one click of the left stick, never the title's while he flies.
    {
        static CLICK: AtomicBool = AtomicBool::new(false);
        let ours = !is_open() && features::goku_skin() && features::goku_flying() && controls::FAST.get() == 0;
        let mut kept = CLICK.load(Ordering::Relaxed);
        if controls::click_step(&mut kept, buttons, pressed, bits, ours, toggle) {
            hide |= bits.l3;
        }
        CLICK.store(kept, Ordering::Relaxed);
        if ours {
            add &= !bits.l3;
        }
    }
    if toggle {
        handle(Event::Toggle);
        return pad_after(buttons, bits);
    }
    // GOJO SATORU's techniques on the pad: RB held with the D-pad or a face button (LB too: the stronger ones), menu
    // closed, SKIN GOJO on (`gojo_pad_step`).
    static GOJO_KEPT: AtomicU32 = AtomicU32::new(0);
    let mut kept = GOJO_KEPT.load(Ordering::Relaxed);
    let gojo = !is_open() && features::skin_on();
    let (mut asked, gojo_strip) = gojo_pad_step(if gojo { buttons } else { buttons & !bits.rb }, pressed, bits, &mut kept);
    GOJO_KEPT.store(kept, Ordering::Relaxed);
    // INSTANT KAMEHAMEHA's own button (X with both shoulders) is held like B; X alone is the ki shots'.
    static INSTANT: AtomicBool = AtomicBool::new(false);
    if asked.contains(&features::FunAction::GokuInstantKamehameha) {
        INSTANT.store(true, Ordering::Relaxed);
    }
    let instant = INSTANT.load(Ordering::Relaxed) && kept & bits.x != 0;
    INSTANT.store(instant, Ordering::Relaxed);
    features::charge_pad_in(kept & bits.b != 0 || instant || layer.holds);
    // The dash is a held button of the fight's, whatever is let go first; what it does is not asked twice.
    static DASH: AtomicBool = AtomicBool::new(false);
    let before = asked.len();
    asked.retain(|t| *t != features::FunAction::GokuDash);
    let dash = (DASH.load(Ordering::Relaxed) || asked.len() < before) && kept & bits.a != 0;
    DASH.store(dash, Ordering::Relaxed);
    let plain = buttons & bits.lb == 0;
    let goku = gojo && features::goku_skin();
    let shoulders = bits.lb | bits.rb;
    static SINCE: Mutex<Option<u64>> = Mutex::new(None);
    let recharge = features::recharge_step(goku && !on && buttons & shoulders == shoulders && kept == 0, &mut SINCE.lock().unwrap_or_else(|e| e.into_inner()), now);
    use remote::{CHARGE, DODGE, GUARD, KI, STRIKE, VOLLEY};
    let held = [
        (plain && kept & bits.a != 0 && !dash || layer.guard[1], STRIKE),
        (plain && kept & bits.x != 0 && !instant, KI),
        (plain && kept & bits.left != 0, VOLLEY),
        (recharge || layer.gathers, CHARGE),
        (dash || layer.dash, DODGE),
        (layer.guard[0], GUARD),
    ];
    // Nothing of his goes on by itself behind the menu (the player, 13/12: he flew on straight ahead).
    features::fight_pad_in(if is_open() { 0 } else { held.iter().filter(|h| h.0).map(|h| h.1).sum() });
    // LB opens the title's weapon wheel: GOKU's with RB, it is kept from the title until it is let go.
    static WHEEL: AtomicBool = AtomicBool::new(false);
    let mine = goku && (buttons & bits.rb != 0 || on || features::goku_flying() && controls::LAYOUT.get() == 0);
    let wheel = buttons & bits.lb != 0 && (mine || WHEEL.load(Ordering::Relaxed));
    WHEEL.store(wheel, Ordering::Relaxed);
    let gojo_strip = gojo_strip | if wheel { bits.lb } else { 0 };
    for t in asked {
        features::ask_fun(t);
    }
    if !is_open() {
        let after = pad_after(buttons, bits);
        let strip = hide | gojo_strip;
        if strip | add == 0 {
            return after;
        }
        return match after {
            PadUse::Strip(s) => PadUse::Adjust { strip: s | strip, add },
            _ => PadUse::Adjust { strip, add },
        };
    }
    for (bit, event) in [
        (bits.up, Event::Up),
        (bits.down, Event::Down),
        (bits.left, Event::Left),
        (bits.right, Event::Right),
        (bits.a, Event::Select),
        (bits.b, Event::Back),
    ] {
        if pressed & bit != 0 {
            handle(event);
        }
    }
    pad_after(buttons, bits)
}

/// What the title may see once this poll's events are applied.
fn pad_after(buttons: u32, bits: &PadBits) -> PadUse {
    if is_open() {
        PAD_WAS_OPEN.store(true, Ordering::Relaxed);
        return PadUse::Open(menu_buttons(bits));
    }
    if PAD_WAS_OPEN.swap(false, Ordering::Relaxed) {
        PAD_STRIP.store(buttons, Ordering::Relaxed);
    }
    let strip = PAD_STRIP.load(Ordering::Relaxed) & buttons;
    PAD_STRIP.store(strip, Ordering::Relaxed);
    if strip == 0 { PadUse::Title } else { PadUse::Strip(strip) }
}

/// The keys the title may see, of those held (virtual keys): none while the menu is open; once it has closed,
/// not those held at that moment until they are let go (the Escape that closed it must not open the title's
/// pause menu, session modmenu-check-1).
pub fn keys_for_title(held: Vec<u8>) -> Vec<u8> {
    static WAS_OPEN: AtomicBool = AtomicBool::new(false);
    static STUCK: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    if !enabled() {
        return held;
    }
    // GOKU's FLIGHT reads the moving keys itself (11/12).
    features::move_keys_in(|k| held.contains(&k));
    if is_open() {
        WAS_OPEN.store(true, Ordering::Relaxed);
        return Vec::new();
    }
    let mut stuck = STUCK.lock().unwrap_or_else(|e| e.into_inner());
    if WAS_OPEN.swap(false, Ordering::Relaxed) {
        stuck.clone_from(&held);
    }
    stuck.retain(|k| held.contains(k));
    // GOJO's keys are ours while SKIN GOJO is on.
    let gojo = features::skin_on();
    if stuck.is_empty() && !gojo {
        return held;
    }
    title_keys(held, &stuck, gojo)
}

/// Whether the player's health is to be held at its maximum (the game adapter writes it at each poll).
pub fn infinite_health() -> bool {
    enabled() && INFINITE_HEALTH.load(Ordering::Relaxed)
}

/// Whether every write lowering the player's health is to be undone at once (the game adapter's guard).
pub fn god_mode() -> bool {
    enabled() && GOD_MODE.load(Ordering::Relaxed)
}

/// The cheat whose vehicle was asked for, once per request.
pub fn take_spawn() -> Option<u8> {
    if !enabled() {
        return None;
    }
    match SPAWN.swap(0, Ordering::Relaxed) {
        0 => None,
        n => Some(n),
    }
}

/// One of the title's other cheats asked for, once per request.
pub fn take_game_cheat() -> Option<u8> {
    if !enabled() {
        return None;
    }
    match GAME_CHEAT.swap(0, Ordering::Relaxed) {
        0 => None,
        n => Some(n - 1),
    }
}

/// The address the test menu asked accesses of to be logged, and whether writes only, once per request.
pub fn take_watch_read() -> Option<(u64, bool)> {
    if !enabled() {
        return None;
    }
    match WATCH_READ.swap(0, Ordering::Relaxed) {
        0 => None,
        at => Some((at, WATCH_WRITES_ONLY.load(Ordering::Relaxed))),
    }
}

/// The catalogue vehicle asked for (its model's hash), once per request.
pub fn take_spawn_model() -> Option<(u64, String)> {
    if !enabled() {
        return None;
    }
    match SPAWN_MODEL.swap(0, Ordering::Relaxed) {
        0 => None,
        h => Some((h, std::mem::take(&mut *SPAWN_NAME.lock().unwrap_or_else(|e| e.into_inner())))),
    }
}

/// Something shown changed outside the menu's own events (the catalogue arrived): painted again if open.
pub(crate) fn touch() {
    if is_open() {
        menu().generation += 1;
    }
}

/// What became of the last vehicle asked for, shown on the spawner page.
pub fn set_spawn_status(text: &str) {
    let text = fit(text);
    let mut s = SPAWN_STATUS.lock().unwrap_or_else(|e| e.into_inner());
    if *s != text {
        *s = text;
        drop(s);
        if is_open() {
            menu().generation += 1;
        }
    }
}

/// The test menu's new commands (`LARP_MOD_MENU_COMMANDS`), applied as the menu's own actions would be.
/// Called every half second or so by the game adapter.
pub fn poll_commands() {
    if !enabled() {
        return;
    }
    for c in commands::new_commands() {
        match c {
            commands::Command::Spawn(n) => SPAWN.store(n, Ordering::Relaxed),
            commands::Command::Model(h) => SPAWN_MODEL.store(h, Ordering::Relaxed),
            commands::Command::WatchRead(at) => {
                WATCH_WRITES_ONLY.store(false, Ordering::Relaxed);
                WATCH_READ.store(at, Ordering::Relaxed);
            }
            commands::Command::WatchWrite(at) => {
                WATCH_WRITES_ONLY.store(true, Ordering::Relaxed);
                WATCH_READ.store(at, Ordering::Relaxed);
            }
            commands::Command::Cheat(n) => GAME_CHEAT.store(n + 1, Ordering::Relaxed),
            commands::Command::God(on) => GOD_MODE.store(on, Ordering::Relaxed),
            commands::Command::Feature(f, on) => {
                features::set(f, on);
                features::one_skin(f, on);
            }
            commands::Command::Revive => features::ask_revive(),
            commands::Command::Hour(h) => features::ask_hour(h),
            commands::Command::Weather(h) => features::ask_weather(h),
            commands::Command::Guard(m) => features::ask_bodyguard(m),
            commands::Command::GuardsAway => features::ask_guards_away(),
            commands::Command::Foe(m) => features::ask_foe(m),
            commands::Command::Status => features::ask_status(),
            commands::Command::Unstick(n) => features::ask_unstick(n),
            commands::Command::Hold(m) => features::set_gojo_hold(m),
            commands::Command::Gore(n) => features::ask_gore(n),
            commands::Command::Boom(n) => features::ask_boom(n),
            commands::Command::CamFix(n) => features::set_cam_fix(n),
            commands::Command::GuardOrder(o) => features::ask_guard_order(o),
            commands::Command::Recruit => features::ask_recruit(),
            commands::Command::GuardSetup(o) => features::set_guard_setup(o),
            commands::Command::GuardWeapon(n) => features::step_guard_weapon(n),
            commands::Command::GuardPlace(c) => features::set_guard_at_cheats(c),
            commands::Command::Inventory => features::ask_inventory(),
            commands::Command::Collection(h) => features::ask_collection(h),
            commands::Command::Equip(h) => features::ask_equip(h),
            commands::Command::Armour => features::ask_armour(),
            commands::Command::Up => features::ask_up(),
            commands::Command::Outfit(h) => features::ask_outfit(h),
            commands::Command::Give(c) => features::ask_give(c),
            commands::Command::Drop(t) => features::ask_drop(t),
            commands::Command::GiveAll => features::ask_gives(weapons::weapons().iter().map(|e| e.give).filter(|&c| c != 0).collect::<Vec<_>>()),
            commands::Command::GiveAdds(on) => features::set_give_adds(on),
            commands::Command::Forward => features::ask_forward(),
            commands::Command::Run => features::ask_run(),
            commands::Command::Waypoint => features::ask_waypoint(),
            commands::Command::Goto(x, y, z) => features::ask_goto(f32::from_bits(x), f32::from_bits(y), f32::from_bits(z)),
            commands::Command::Ground => features::ask_ground(),
            commands::Command::Check => features::ask_check(),
            commands::Command::Hook(on) => features::set_script_hook(on),
            commands::Command::Call(code, args) => features::ask_call(code, args),
            commands::Command::Buffer(i, words) => features::set_buffer(i, &words),
            commands::Command::OutfitApply(h) => features::ask_outfit_apply(h),
            commands::Command::Wear(h) => {
                features::ask_wear(h);
            }
            commands::Command::Unwear(who, c) => features::ask_unwear(who, c),
            commands::Command::PlayerModel(m) => features::ask_player_model(m),
            commands::Command::LookReset(who) => features::ask_look_reset(who),
            commands::Command::BodySkip(h) => {
                features::BODY_SKIP.store(h, std::sync::atomic::Ordering::Relaxed);
                features::ask_look_reset(0);
            }
            commands::Command::Vehicle(a) => features::ask_vehicle(a),
            commands::Command::Fun(a) => features::ask_fun(a),
            commands::Command::World(a) => features::ask_world(a),
            commands::Command::Infinite(on) => INFINITE_HEALTH.store(on, Ordering::Relaxed),
            commands::Command::Fill => FILL_HEALTH.store(true, Ordering::Relaxed),
            commands::Command::Reset => {
                INFINITE_HEALTH.store(false, Ordering::Relaxed);
                GOD_MODE.store(false, Ordering::Relaxed);
                FILL_HEALTH.store(false, Ordering::Relaxed);
                SPAWN.store(0, Ordering::Relaxed);
                SPAWN_MODEL.store(0, Ordering::Relaxed);
                features::reset();
            }
        }
    }
}

/// Whether the health was asked to its maximum once (taken: true once per request).
pub fn take_fill_health() -> bool {
    enabled() && FILL_HEALTH.swap(false, Ordering::Relaxed)
}

/// What the game adapter says, shown on the player page (health found, searching…).
pub fn set_game_status(text: &str) {
    let text = fit(text);
    let mut s = GAME_STATUS.lock().unwrap_or_else(|e| e.into_inner());
    if *s != text {
        *s = text;
        drop(s);
        if is_open() {
            menu().generation += 1;
        }
    }
}

/// A line of measures from the renderer (frame rate, memory) for the diagnostics page.
pub fn set_status(text: &str) {
    if !is_open() {
        return;
    }
    let mut m = menu();
    let text = fit(text);
    if m.status != text {
        m.status = text;
        if matches!(m.page().0, PageId::Diagnostics) {
            m.generation += 1;
        }
    }
}

/// What to draw now; `None` while the menu is closed (nothing is drawn, nothing is painted).
/// The open menu as shapes, for a drawer that has them ([`hud::shapes`]).
pub(crate) fn menu_shapes(width: u32, height: u32) -> Vec<hud::Shape> {
    let sheet = menu().sheet();
    look::drawn(&sheet, look::worn(), controls::signs(), (width as f32, height as f32))
}

/// The menu off the game, for a look at it: the lines gone into one after the other, the last one only pointed at; `folder`:
/// in whose colours; `signs` as [`hud::sample`]'s.
pub fn sample_menu(width: u32, height: u32, lines: &[usize], folder: &str, signs: Option<&str>, notice: Option<&str>) -> Vec<hud::Shape> {
    let mut m = Menu::new(Config::default());
    let Some((last, before)) = lines.split_last() else { return Vec::new() };
    for (i, n) in before.iter().chain([last]).enumerate() {
        for _ in 0..*n {
            m.handle(Event::Down, true);
        }
        if i < before.len() {
            m.handle(Event::Select, true);
        }
    }
    m.notice = notice.map(|n| (n.to_owned(), Instant::now()));
    let signs = match signs {
        Some("xbox") => controls::Signs::Xbox,
        Some("keyboard") => controls::Signs::Keyboard,
        _ => controls::Signs::PlayStation,
    };
    look::drawn(&m.sheet(), look::of(folder), signs, (width as f32, height as f32))
}

pub fn view() -> Option<View> {
    if !enabled() || !is_open() {
        return None;
    }
    let mut m = menu();
    let had_notice = m.notice.is_some();
    let mut v = m.view();
    if had_notice && m.notice.is_none() {
        m.generation += 1;
        v.generation = m.generation;
    }
    // The clock's tenths make it painted again as it runs.
    if clock_wanted() {
        v.generation = (v.generation << 24) | (clock_text().1 & 0xFF_FFFF);
    }
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The technique a character has on a key.
    fn fun_of(who: u8, key: u16) -> Option<features::FunAction> {
        match keys::pressed_by(who, key) {
            Some(keys::Power::Fun(f)) => Some(f),
            _ => None,
        }
    }

    fn goku_key(key: u16, shift: bool, ctrl: bool) -> Option<features::FunAction> {
        fun_of(keys::GOKU_AT, key | if shift { KEY_SHIFT } else { 0 } | if ctrl { KEY_CTRL } else { 0 })
    }

    fn walk(m: &mut Menu, events: &[Event]) -> bool {
        let mut open = false;
        for &e in events {
            open = m.handle(e, open).0;
        }
        open
    }

    /// Held by the tests that make a menu, put a skin on or ask what one takes: those settings are the whole program's.
    pub(crate) static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn opens_navigates_and_closes() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = Menu::new(Config::default());
        assert!(walk(&mut m, &[Event::Toggle]));
        assert!(!walk(&mut m, &[Event::Toggle, Event::Toggle]));
        let open = walk(&mut m, &[Event::Toggle, Event::Down, Event::Select]);
        assert!(open);
        assert_eq!(m.stack.len(), 2, "a page opened");
        let mut open = true;
        open = m.handle(Event::Back, open).0;
        assert!(open && m.stack.len() == 1, "back to the main page");
        open = m.handle(Event::Back, open).0;
        assert!(!open, "back on the main page closes");
    }

    #[test]
    fn the_main_page_is_the_players_and_hides_the_tools() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let listed = || pages::rows(PageId::Main).into_iter().map(|r| r.label).collect::<Vec<_>>();
        pages::ADVANCED.store(false, Ordering::Relaxed);
        assert_eq!(listed(), ["CHARACTERS", "TRANSFORMATIONS", "GAMEPLAY", "CUSTOM BATTLE", "APPEARANCE", "SETTINGS", "ABOUT", "CLOSE"]);
        let mut m = Menu::new(Config { advanced: true, ..Config::default() });
        assert!(listed().contains(&"ADVANCED".to_owned()));
        m.toggle(ToggleId::Advanced);
        assert!(!listed().contains(&"ADVANCED".to_owned()) && !m.config.advanced);
        // GOJO's and SUKUNA's pages keep a way to turn everything off, as GAMEPLAY has.
        for p in [PageId::Gojo, PageId::Sukuna, PageId::Gameplay] {
            assert!(pages::items(p).iter().any(|i| matches!(i.kind, Kind::Action(ActionId::ResetAll))));
        }
    }

    /// `LARP_MOD_CHARACTERS` set to the player's folder: GOJO and SUKUNA are played by the runtime while a battle lasts, in
    /// the look they had, and have their own skin again after it.
    #[test]
    fn a_battle_borrows_the_two_of_jujutsu_kaisen() {
        use super::features::{self, Feature as F};
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        if !features::form_there(32) || forms::form(32).is_none() {
            return;
        }
        let mut menu = Menu::new(config::Config::default());
        let worn = || (features::is_set(F::GojoSkin), features::is_set(F::SukunaSkin), features::goku_skin());
        features::set_goku_form(5);
        for (skin, first) in [(F::GojoSkin, 32), (F::SukunaSkin, 36)] {
            menu.toggle(ToggleId::Feature(skin));
            assert_eq!(features::lent(), None);
            menu.toggle(ToggleId::Battle);
            assert_eq!((features::lent(), worn(), features::goku_form()), (Some(skin), (false, false, true), first));
            // The menu says he is played, and not GOKU.
            assert!(menu.toggled(ToggleId::Feature(skin)) && !menu.toggled(ToggleId::Feature(F::GokuSkin)));
            assert!(features::look_of(first).is_some());
            menu.toggle(ToggleId::Battle);
            assert_eq!((features::lent(), features::is_set(skin), features::goku_skin(), features::goku_form()), (None, true, false, 5));
            // Taken off in the middle of one: nobody is worn, and nothing comes back by itself.
            menu.toggle(ToggleId::Battle);
            menu.toggle(ToggleId::Feature(skin));
            assert_eq!((features::lent(), worn()), (None, (false, false, false)));
            menu.toggle(ToggleId::Battle);
            assert_eq!((worn(), features::goku_form()), ((false, false, false), 5));
            // GOKU taken in the middle of his: GOKU it is.
            menu.toggle(ToggleId::Feature(skin));
            menu.toggle(ToggleId::Battle);
            menu.toggle(ToggleId::Fighter(0));
            assert_eq!((features::lent(), worn(), features::goku_form()), (None, (false, false, true), 0));
            menu.toggle(ToggleId::Battle);
            menu.toggle(ToggleId::Fighter(0));
            features::set_goku_form(5);
        }
        features::set_goku_form(0);
    }

    #[test]
    fn the_one_chosen_in_the_launcher_has_a_menu_of_his_own() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        chosen::tests::each_has_a_menu_of_his_own();
    }

    #[test]
    fn a_form_is_picked_by_its_name_and_marked() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = Menu::new(Config::default());
        m.stack = vec![(PageId::Main, 0), (PageId::Transformations, 0)];
        let rows = pages::rows(PageId::Transformations);
        assert_eq!(rows.len(), fighters::FIGHTERS[0].forms + 2);
        for (i, row) in rows.iter().take(fighters::FIGHTERS[0].forms).enumerate() {
            m.set_cursor(i);
            m.handle(Event::Select, true);
            assert_eq!(features::goku_form(), i, "{}", row.label);
            assert!(m.toggled(ToggleId::Form(i as u8)) && !m.toggled(ToggleId::Form(((i + 1) % 9) as u8)));
        }
        // VEGETA played: his seven forms, his first one taken; GOKU's line puts GOKU back, picked again nobody.
        m.toggle(ToggleId::Fighter(1));
        let rows = pages::rows(PageId::Transformations);
        assert_eq!((rows.len(), rows[6].label.as_str(), features::goku_form()), (9, "ULTRA EGO", 9));
        assert!(m.toggled(ToggleId::Fighter(1)) && !m.toggled(ToggleId::Fighter(0)) && features::played() == "VEGETA, BASE");
        assert!(!features::his(features::FunAction::GokuTeleport) && features::his(features::FunAction::GokuTransform));
        // JOTARO turns into nothing: his seven looks are clothes, under APPEARANCE.
        m.toggle(ToggleId::Fighter(2));
        assert!(pages::rows(PageId::Transformations).iter().all(|r| !matches!(r.kind, Kind::Toggle(_) | Kind::Action(_))));
        assert_eq!(pages::rows(PageId::Appearance).iter().filter(|r| matches!(r.kind, Kind::Toggle(ToggleId::Form(_)))).count(), 7);
        m.toggle(ToggleId::Fighter(0));
        assert!(m.toggled(ToggleId::Fighter(0)) && features::goku_form() == 0 && features::his(features::FunAction::GokuTeleport));
        m.toggle(ToggleId::Fighter(0));
        assert!(!features::goku_skin());
    }

    #[test]
    fn every_command_listed_is_in_its_columns() {
        for p in [PageId::Commands, PageId::Extras] {
            for r in pages::rows(p) {
                match r.kind {
                    Kind::Action(ActionId::Fun(_)) => assert!(r.label.split('\t').count() == 3 && r.label.split('\t').next().unwrap().len() <= 17, "{}", r.label),
                    Kind::Info(_) => {}
                    other => panic!("{other:?}"),
                }
            }
        }
    }

    #[test]
    fn unavailable_functions_only_say_so() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = Menu::new(Config::default());
        let page = PageId::Fun;
        m.stack = vec![(PageId::Main, 0), (page, 0)];
        let mut open = true;
        // Down to the first function still to be studied.
        let (first_todo, why) = pages::rows(page)
            .iter()
            .enumerate()
            .find_map(|(n, r)| match r.kind {
                Kind::Unavailable(why) => Some((n, why)),
                _ => None,
            })
            .unwrap();
        for _ in 0..first_todo {
            open = m.handle(Event::Down, open).0;
        }
        let before = (m.config.clone(), m.stack.clone());
        open = m.handle(Event::Select, open).0;
        assert!(open);
        assert!(m.notice.as_ref().is_some_and(|(t, _)| t.contains(why)), "{:?}", m.notice);
        assert_eq!((m.config.clone(), m.stack.clone()), before, "nothing else changed");
    }

    #[test]
    fn settings_stay_in_bounds() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = Menu::new(Config::default());
        for _ in 0..10 {
            m.change(SettingId::Scale, 1);
        }
        assert_eq!(m.config.scale, 4);
        for _ in 0..10 {
            m.change(SettingId::Scale, -1);
        }
        assert_eq!(m.config.scale, 1);
        let a = m.config.anchor;
        m.change(SettingId::Anchor, 1);
        m.change(SettingId::Anchor, -1);
        assert_eq!(m.config.anchor, a);
    }

    #[test]
    fn gojo_page_shows_the_pad_buttons_that_work_in_aligned_columns() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let bits = PadBits { up: 1, down: 2, left: 4, right: 8, a: 16, b: 32, lb: 64, rb: 128, x: 1024, y: 2048, l3: 256, r3: 512 };
        let named = |b: &str| match b {
            "UP" => bits.up,
            "DOWN" => bits.down,
            "LEFT" => bits.left,
            "RIGHT" => bits.right,
            "A" => bits.a,
            "B" => bits.b,
            "X" => bits.x,
            "Y" => bits.y,
            other => panic!("{other}"),
        };
        let mut shown = 0;
        for item in pages::items(PageId::Gojo) {
            let Kind::Action(ActionId::Fun(t)) = item.kind else { continue };
            let pad = item.label.split('\t').nth(2).unwrap_or_else(|| panic!("{}: no pad column", item.label));
            let (strong, button) = match pad.strip_prefix("LB+RB+") {
                Some(b) => (true, b),
                None => (false, pad.strip_prefix("RB+").unwrap()),
            };
            let bit = named(button);
            assert!(gojo_pad_layout(&bits, strong).contains(&(bit, t)), "{}", item.label);
            shown += 1;
        }
        assert_eq!(shown, 13, "every pad technique is listed");
        // The columns start at the same place on every line of the page.
        let mut m = Menu::new(Config::default());
        m.stack = vec![(PageId::Main, 0), (PageId::Gojo, 0)];
        let v = m.view();
        let table: Vec<&String> = v.lines.iter().map(|(l, _)| l).filter(|l| l.contains("RB+") || l.contains("KEYBOARD")).collect();
        assert!(table.len() >= 12, "{table:?}");
        for l in &table {
            assert_eq!(&l[19..20], " ", "{l}");
            assert_ne!(&l[20..21], " ", "{l}");
            assert_eq!(&l[32..33], " ", "{l}");
            assert_ne!(&l[33..34], " ", "{l}");
        }
    }

    #[test]
    fn one_skin_at_a_time_and_sukuna_looks_come_after_gojos() {
        use features::Feature as F;
        features::set(F::GojoSkin, true);
        features::one_skin(F::GojoSkin, true);
        features::set(F::SukunaSkin, true);
        features::one_skin(F::SukunaSkin, true);
        assert!(!features::is_set(F::GojoSkin) && features::is_set(F::SukunaSkin));
        // Without SUKUNA's model on the disk the drawing keeps a GOJO look (never an index without a file).
        assert!(features::gojo_look() < features::GOJO_LOOKS.len() || features::gojo_look_path(features::gojo_look()).is_some());
        features::set(F::GojoSkin, true);
        features::one_skin(F::GojoSkin, true);
        assert!(features::is_set(F::GojoSkin) && !features::is_set(F::SukunaSkin));
        features::set(F::GojoSkin, false);
        assert!(pages::items(PageId::Sukuna).iter().any(|i| i.label == "SKIN SUKUNA"));
    }

    #[test]
    fn sukuna_takes_the_keys_and_the_pad_while_his_skin_is_on() {
        use features::{Feature, FunAction as T};
        let bits = PadBits { up: 1, down: 2, left: 4, right: 8, a: 0x10, b: 0x20, lb: 0x40, rb: 0x80, x: 0x100, y: 0x200, l3: 0x400, r3: 0x800 };
        assert!(sukuna_pad_layout(&bits, false).contains(&(bits.x, T::SukunaDismantle)));
        assert!(sukuna_pad_layout(&bits, true).contains(&(bits.y, T::SukunaDomain)));
        assert_eq!(fun_of(1, 0x57), Some(T::SukunaDismantle));
        assert_eq!(fun_of(1, 0x43 | KEY_SHIFT), Some(T::SukunaDomain));
        assert_eq!(fun_of(1, 0x56 | KEY_CTRL), Some(T::SukunaDismantleCc));
        assert_eq!(fun_of(1, 0x41), None);
        // Every technique of the page has a key and a pad combination that asks for it.
        let mut on_pad: Vec<T> = sukuna_pad_layout(&bits, false).into_iter().chain(sukuna_pad_layout(&bits, true)).map(|p| p.1).collect();
        // Under L2 the same, and RB his DASH (CURSED CLASH).
        on_pad.extend(controls::skin_layer(&bits, controls::Skin::Sukuna, false).into_iter().filter_map(|(_, a)| if let controls::Ask::Fun(f) = a { Some(f) } else { None }));
        assert!(on_pad.contains(&T::SukunaDashCc));
        for item in pages::items(PageId::Sukuna) {
            if let Kind::Action(ActionId::Fun(f)) = item.kind {
                assert!(on_pad.contains(&f), "{f:?} is not on the pad");
                assert_eq!(item.label.split('\t').count(), 3, "{}", item.label);
            }
        }
        let _ = Feature::SukunaSkin;
    }

    #[test]
    fn every_line_of_every_page_fits_and_can_be_drawn() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = Menu::new(Config::default());
        m.status = "FPS 24.8  RAM FREE 6100 MB".to_owned();
        for page in pages::ALL {
            let n = pages::rows(page).len().max(1);
            for at in 0..n {
                m.stack = vec![(PageId::Main, 0), (page, at)];
                m.notice = Some(("NOTICE".to_owned(), Instant::now()));
                let v = m.view();
                assert_eq!(v.lines.len(), 3 + ROWS + 2);
                for (line, _) in &v.lines {
                    assert!(line.len() <= COLUMNS, "{line}");
                    assert!(line.chars().all(|c| CHARSET.contains(c)), "{line}");
                }
            }
        }
    }

    /// The drawn menu says what the plain one says, whole and in the picture, on every page and line; who made it at its foot.
    #[test]
    fn the_drawn_menu_shows_every_page_whole() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = Menu::new(Config::default());
        for page in pages::ALL {
            let n = pages::rows(page).len().max(1);
            for at in (0..n).step_by(5).chain([n - 1]) {
                m.stack = vec![(PageId::Main, 0), (page, at)];
                let sheet = m.sheet();
                assert!(sheet.lines.len() <= ROWS && sheet.lines.iter().filter(|l| l.picked).count() <= 1);
                for (w, h, scale) in [(640.0f32, 360.0f32, 1), (1920.0, 1080.0, 1), (3440.0, 1440.0, 4), (3840.0, 2160.0, 2)] {
                    for anchor in [Anchor::Left, Anchor::Center, Anchor::Right] {
                        let all = look::drawn(&look::Sheet { scale, anchor, ..sheet.clone() }, look::of("sasuke"), controls::Signs::Keyboard, (w, h));
                        assert!(all.iter().any(|s| matches!(s, hud::Shape::Text { text, .. } if text == "@bilelky")));
                        for s in &all {
                            let (hud::Shape::Box { at, .. } | hud::Shape::Slab { at, .. } | hud::Shape::Dots { at, .. } | hud::Shape::Arrow { at, .. }) = s else { continue };
                            assert!(at.iter().all(|v| v.is_finite()) && at[0] >= 0.0 && at[1] >= 0.0 && at[0] + at[2] <= w + 0.5 && at[1] + at[3] <= h + 0.5, "{page:?} {w}x{h}: {s:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn text_is_made_drawable() {
        assert_eq!(fit("Réglages enregistrés [ok]"), "REGLAGES ENREGISTRES  OK ");
        assert_eq!(fit(&"X".repeat(80)).len(), COLUMNS);
    }

    #[test]
    fn pad_combination_opens_and_the_title_sees_idle_pads() {
        // (the global menu: enabled() is false in tests, so pad() and handle() do nothing)
        let bits = PadBits { up: 1, down: 2, left: 4, right: 8, a: 16, b: 32, lb: 64, rb: 128, x: 1024, y: 2048, l3: 256, r3: 512 };
        assert_eq!(pad(256 | 512, &bits), PadUse::Title, "without LARP_MOD_MENU nothing happens");
        assert_eq!(keys_for_title(vec![0x1B]), vec![0x1B]);
        assert!(!is_open());
        assert_eq!(menu_buttons(&bits), 1 | 2 | 4 | 8 | 16 | 32 | 256 | 512, "the open menu leaves LB, RB, X, Y to the title");
    }

    #[test]
    fn gojo_pad_rb_and_lb_rb_layers_keep_their_buttons_from_the_title() {
        use features::FunAction as T;
        let bits = PadBits { up: 1, down: 2, left: 4, right: 8, a: 16, b: 32, lb: 64, rb: 128, x: 1024, y: 2048, l3: 256, r3: 512 };
        let mut kept = 0;
        // X alone: nothing, nothing kept.
        assert_eq!(gojo_pad_step(1024, 1024, &bits, &mut kept), (vec![], 0));
        // RB, then RB + X: BLUE; X kept from the title, RB not.
        assert_eq!(gojo_pad_step(128, 128, &bits, &mut kept), (vec![], 0));
        assert_eq!(gojo_pad_step(128 | 1024, 1024, &bits, &mut kept), (vec![T::GojoBlue], 1024));
        // RB let go first: X stays away until it is let go too.
        assert_eq!(gojo_pad_step(1024, 0, &bits, &mut kept), (vec![], 1024));
        assert_eq!(gojo_pad_step(0, 0, &bits, &mut kept), (vec![], 0));
        let one = |b: u32, strong: bool| {
            let mut k = 0;
            let held = 128 | if strong { 64 } else { 0 };
            gojo_pad_step(held | b, b, &bits, &mut k)
        };
        // The main attacks on the face buttons, A kept for the take-down in both layers.
        assert_eq!(one(32, false).0, vec![T::GojoRed]);
        assert_eq!(one(2048, false).0, vec![T::GojoPurple]);
        assert_eq!(one(16, false).0, vec![T::GojoTakedown]);
        assert_eq!(one(1024, true).0, vec![T::GojoBlueMax]);
        assert_eq!(one(32, true).0, vec![T::GojoRedMax]);
        assert_eq!(one(2048, true).0, vec![T::GojoDomain]);
        assert_eq!(one(16, true).0, vec![T::GojoTakedown]);
        // The D-pad.
        assert_eq!(one(1, false).0, vec![T::GojoTeleport]);
        assert_eq!(one(4, false).0, vec![T::GojoBlueBlast]);
        assert_eq!(one(8, false).0, vec![T::GojoRedPistol]);
        assert_eq!(one(2, false).0, vec![T::GojoTaunt]);
        assert_eq!(one(1, true).0, vec![T::GojoDomainFlash]);
        assert_eq!(one(8, true).0, vec![T::GojoRedSmash]);
        // A button the strong layer leaves free does nothing and reaches the title.
        assert_eq!(one(4, true), (vec![], 0));
        // Every technique of the keyboard is on the pad; INFINITY and WALK ON WATER are not (switches, not techniques).
        let mut all: Vec<T> = [false, true].iter().flat_map(|&s| gojo_pad_layout(&bits, s).into_iter().map(|(_, w)| w)).collect();
        all.sort_by_key(|w| format!("{w:?}"));
        all.dedup();
        assert_eq!(all.len(), 13);
    }

    #[test]
    fn gojo_keeps_its_keys_and_shift_and_ctrl_from_the_title() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let held = vec![0x57, 0xA0, 0x11, 0x41, 0x71];
        // SKIN GOJO off: everything as held.
        assert_eq!(title_keys(held.clone(), &[], false), held);
        // On: W, F2, LShift and Ctrl are GOJO's; A goes to the title.
        assert_eq!(title_keys(held.clone(), &[], true), vec![0x41]);
        // Keys still held from the menu stay away either way.
        assert_eq!(title_keys(held, &[0x41], false), vec![0x57, 0xA0, 0x11, 0x71]);
        assert!(!takes_f2(), "without LARP_MOD_MENU F2 stays Darner's");
    }

    #[test]
    fn darner_mouse_and_keyboard_loses_gojo_keys_only() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        // bindings.ini: View = V, A = Shift, LS = Ctrl are GOJO's with its skin; moving (Z on AZERTY), jumping
        // (Space) and the mouse buttons stay the title's.
        for vk in [0x56, 0x57, 0x58, 0x43, 0x71, 0x10, 0x11, 0xA0, 0xA3] {
            assert!(gojo_holds(vk), "{vk:#x}");
        }
        for vk in [0x5A, 0x51, 0x53, 0x44, 0x20, 0x01, 0x02, 0x46, 0x52] {
            assert!(!gojo_holds(vk), "{vk:#x}");
        }
        assert!(!withheld_from_title(0x56), "without LARP_MOD_MENU nothing is withheld");
    }

    #[test]
    fn stick_clicks_together_toggle_and_never_reach_the_title() {
        let (l3, r3, both) = (1, 2, 3);
        let mut c = Chord::default();
        // L3 first: held back; R3 30 ms later: the menu toggles, nothing given.
        assert_eq!(chord_step(&mut c, l3, l3, both, 0, false), (false, l3, 0));
        assert_eq!(chord_step(&mut c, both, r3, both, 30, false), (true, 0, 0));
        // Both in the same poll.
        let mut c = Chord::default();
        assert_eq!(chord_step(&mut c, both, both, both, 0, false), (true, 0, 0));
        // A tap of L3 alone: held back, then given once let go, for a few polls.
        let mut c = Chord::default();
        assert_eq!(chord_step(&mut c, l3, l3, both, 0, false), (false, l3, 0));
        assert_eq!(chord_step(&mut c, 0, 0, both, 50, false), (false, 0, l3));
        for _ in 0..CHORD_REPLAY_POLLS {
            assert_eq!(chord_step(&mut c, 0, 0, both, 60, false).2, l3);
        }
        assert_eq!(chord_step(&mut c, 0, 0, both, 120, false), (false, 0, 0));
        // L3 held (a sprint): given after the wait; R3 then does not open the menu.
        let mut c = Chord::default();
        chord_step(&mut c, l3, l3, both, 0, false);
        assert_eq!(chord_step(&mut c, l3, 0, both, CHORD_WAIT_MS, false), (false, 0, 0));
        assert_eq!(chord_step(&mut c, both, r3, both, CHORD_WAIT_MS + 200, false).0, false);
        // Open: either order closes it.
        let mut c = Chord::default();
        assert_eq!(chord_step(&mut c, r3, r3, both, 0, true), (false, 0, 0));
        assert_eq!(chord_step(&mut c, both, l3, both, 500, true), (true, 0, 0));
    }

    #[test]
    fn gojo_keys_with_shift_and_ctrl_pick_the_video_powers() {
        use features::FunAction as F;
        assert_eq!(fun_of(keys::GOJO_AT, 0x57), Some(F::GojoBlue));
        assert_eq!(fun_of(keys::GOJO_AT, 0x57 | KEY_SHIFT), Some(F::GojoBlueBlast));
        assert_eq!(fun_of(keys::GOJO_AT, 0x57 | KEY_CTRL), Some(F::GojoBlueMax));
        assert_eq!(fun_of(keys::GOJO_AT, 0x58 | KEY_SHIFT), Some(F::GojoRedPistol));
        assert_eq!(fun_of(keys::GOJO_AT, 0x58 | KEY_CTRL), Some(F::GojoRedSmash));
        assert_eq!(fun_of(keys::GOJO_AT, 0x58 | KEY_CTRL | KEY_SHIFT), Some(F::GojoRedMax));
        assert_eq!(fun_of(keys::GOJO_AT, 0x43 | KEY_SHIFT), Some(F::GojoDomain));
        assert_eq!(fun_of(keys::GOJO_AT, 0x43 | KEY_CTRL), Some(F::GojoDomainFlash));
        assert_eq!(fun_of(keys::GOJO_AT, 0x56), Some(F::GojoTeleport));
        assert_eq!(fun_of(keys::GOJO_AT, 0x56 | KEY_SHIFT), Some(F::GojoTaunt));
        assert_eq!(fun_of(keys::GOJO_AT, 0x56 | KEY_CTRL), Some(F::GojoTakedown));
        // F5 to F8 no more (W, X, C, V since 04/12 night).
        assert_eq!((fun_of(keys::GOJO_AT, 0x74), fun_of(keys::GOJO_AT, 0x77 | KEY_CTRL)), (None, None));
        // F2 switches INFINI, not a technique; F4 is the menu's.
        assert_eq!(fun_of(keys::GOJO_AT, 0x71), None);
        assert_eq!(fun_of(keys::GOJO_AT, 0x73), None);
        // Each fun action has its own bit of the u64 asked (GOKU's took it past 32, 11/12).
        assert!(F::ALL.len() <= 64);
        assert!(F::ALL.iter().enumerate().all(|(i, f)| *f as usize == i));
    }

    #[test]
    fn goku_keys_and_pad_reach_his_techniques() {
        use features::FunAction as F;
        assert_eq!(goku_key(0x57, false, false), Some(F::GokuKiBlast));
        assert_eq!(goku_key(0x57, true, false), Some(F::GokuKiBarrage));
        assert_eq!(goku_key(0x57, false, true), Some(F::GokuKiai));
        assert_eq!(goku_key(0x58, false, false), Some(F::GokuKamehameha));
        assert_eq!(goku_key(0x58, true, false), Some(F::GokuSuperKamehameha));
        assert_eq!(goku_key(0x58, false, true), Some(F::GokuInstantKamehameha));
        assert_eq!(goku_key(0x43, false, false), Some(F::GokuSpiritBomb));
        assert_eq!(goku_key(0x43, true, false), Some(F::GokuTransform));
        assert_eq!(goku_key(0x43, false, true), Some(F::GokuPowerDown));
        assert_eq!(goku_key(0x56, false, false), Some(F::GokuTeleport));
        assert_eq!(goku_key(0x56, true, false), Some(F::GokuFlight));
        assert_eq!(goku_key(0x56, false, true), Some(F::GokuCombo));
        // Every technique of his has a key and a pad button.
        // (SPIN KICK is a finish of his combo since batch 8: ADVANCED alone has it by itself.)
        let goku: Vec<F> = F::ALL.iter().copied().filter(|f| format!("{f:?}").starts_with("Goku")).collect();
        assert_eq!(goku.len(), 15);
        // The dash is held: the fight's own key, and a pad button of its own.
        for f in goku.into_iter().filter(|f| !matches!(f, F::GokuDash | F::GokuKick)) {
            let keyed = [0x57u16, 0x58, 0x43, 0x56].iter().any(|k| [(false, false), (true, false), (false, true), (true, true)].iter().any(|m| goku_key(*k, m.0, m.1) == Some(f)));
            assert!(keyed, "{f:?} has a key");
        }
    }
}
