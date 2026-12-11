//! LOCAL (29/11/2026, CONFORT MAXIMAL): VICTORY: PERSONAL MOD MENU, the player's in-game menu.
//!
//! This crate is the menu's model: its pages, the cursor, the settings, the notices and what is drawn
//! (lines of text with a style each). It knows nothing of Direct3D or of the title: `darner-gpu` draws
//! [`view`] onto the picture at present time (`host/modmenu.rs`), and `darner-hle`'s input module feeds
//! it the pads ([`pad`]) and, while it is open, gives the title neither the keyboard nor the pads; the
//! settings menu's key thread (`darner-gpu/src/host/menu.rs`) feeds it the keys ([`key_event`]).
//!
//! - `DARNER_MOD_MENU=1`: the menu exists (F4, or L3 + R3 on a pad, the two sticks clicked together, opens and closes it). Unset:
//!   nothing of it runs (one cached check a frame), as in the GOLDEN profiles and the benchmarks.
//! - `DARNER_MOD_MENU_CONFIG=<file>`: its settings (`mod-menu.toml`, outside the repository).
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
pub mod config;
pub mod features;
pub mod moves;
pub mod garments;
mod outfits;
pub mod peds;
pub mod places;
pub mod scene;
mod pages;
pub mod weapons;

pub use config::{Anchor, Config};
use pages::{ActionId, InfoId, Kind, PageId, SettingId, ToggleId};
pub use catalogue::{Category, Vehicle};
pub use features::Feature;

/// What the menu says it is.
pub const VERSION: &str = "0.1.0";
/// Characters per line (the dot font of `darner-gpu` has capitals, digits and `./-><*:_=()+,!?`).
pub const COLUMNS: usize = 46;
/// Item lines shown at once (the others scroll).
pub const ROWS: usize = 15;
/// The characters the dot font can draw.
pub const CHARSET: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ./-><*:_=()+,!? ";
/// How long a notice stays.
const NOTICE: Duration = Duration::from_secs(4);

/// Whether the menu exists in this run (`DARNER_MOD_MENU=1`).
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("DARNER_MOD_MENU").is_some_and(|v| v == "1");
        if on {
            tracing::info!(version = VERSION, "mod menu available (DARNER_MOD_MENU=1): F4 or L3 + R3 opens it");
        }
        on
    })
}

static OPEN: AtomicBool = AtomicBool::new(false);
/// Gameplay switches the game adapter (`darner-hle`) reads at each input poll.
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
}

fn menu() -> MutexGuard<'static, Menu> {
    static MENU: OnceLock<Mutex<Menu>> = OnceLock::new();
    MENU.get_or_init(|| Mutex::new(Menu::new(config::load())))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

impl Menu {
    fn new(config: Config) -> Menu {
        Menu { stack: vec![(PageId::Main, 0)], notice: None, config, status: String::new(), generation: 1 }
    }

    fn page(&self) -> (PageId, usize) {
        *self.stack.last().unwrap_or(&(PageId::Main, 0))
    }

    fn say(&mut self, text: impl Into<String>) {
        self.notice = Some((fit(&text.into()), Instant::now()));
    }

    /// Applies one event; whether anything shown changed.
    fn handle(&mut self, event: Event, open: bool) -> (bool, bool) {
        // (the menu open afterwards, the view changed)
        match event {
            Event::Toggle => return (!open, true),
            Event::Close => return (false, open),
            _ if !open => return (false, false),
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

    fn set_cursor(&mut self, at: usize) {
        if let Some(top) = self.stack.last_mut() {
            top.1 = at;
        }
    }

    fn change(&mut self, id: SettingId, step: i32) {
        match id {
            SettingId::Scale => self.config.scale = (self.config.scale as i32 + step).clamp(1, 4) as u32,
            SettingId::Anchor => self.config.anchor = self.config.anchor.next(step),
            SettingId::Multiplier(w) => features::step_multiplier(w, step),
            SettingId::GuardWeapon => features::step_guard_weapon(step),
            SettingId::GojoLook => features::step_gojo_look(step),
        }
    }

    /// Runs an action; `Some(open)` when it opens or closes the menu.
    fn act(&mut self, id: ActionId, label: &str) -> Option<bool> {
        match id {
            ActionId::Save => {
                let said = match config::save(&self.config) {
                    Ok(Some(_)) => "REGLAGES ENREGISTRES",
                    Ok(None) => "PAS DE FICHIER DE REGLAGES (LANCEUR)",
                    Err(_) => "ENREGISTREMENT IMPOSSIBLE",
                };
                self.say(said);
            }
            ActionId::ResetAll => {
                // Every gameplay change off, and the menu's own settings back.
                INFINITE_HEALTH.store(false, Ordering::Relaxed);
                GOD_MODE.store(false, Ordering::Relaxed);
                FILL_HEALTH.store(false, Ordering::Relaxed);
                SPAWN.store(0, Ordering::Relaxed);
                SPAWN_MODEL.store(0, Ordering::Relaxed);
                GAME_CHEAT.store(0, Ordering::Relaxed);
                features::reset();
                self.config = Config::default();
                self.say("RESET ALL : TOUT EST DESACTIVE");
            }
            ActionId::Close => return Some(false),
            ActionId::FillHealth => {
                FILL_HEALTH.store(true, Ordering::Relaxed);
                self.say("VIE AU MAXIMUM DEMANDEE");
            }
            ActionId::Spawn(n) => {
                SPAWN.store(n, Ordering::Relaxed);
                tracing::info!(cheat = n, "mod menu: vehicle asked for");
                self.say(format!("VEHICULE DU CHEAT {n} DEMANDE"));
            }
            ActionId::GameCheat(n) => {
                GAME_CHEAT.store(n + 1, Ordering::Relaxed);
                tracing::info!(cheat = n, "mod menu: game cheat asked for");
                self.say(format!("CHEAT DU JEU {n} DEMANDE"));
            }
            ActionId::Weather(h) => {
                features::ask_weather(h);
                tracing::info!(weather = format_args!("{h:#x}"), "mod menu: weather asked for");
                self.say(if h == features::WEATHER_NORMAL { "METEO NORMALE DEMANDEE".to_owned() } else { format!("METEO {h:08X} DEMANDEE") });
            }
            ActionId::Hour(h) => {
                features::ask_hour(h);
                tracing::info!(hour = h, "mod menu: hour asked for");
                self.say(format!("HEURE : {h:02} H DEMANDEE"));
            }
            ActionId::Revive => {
                features::ask_revive();
                self.say("REANIMATION DEMANDEE");
            }
            ActionId::Armour => {
                features::ask_armour();
                self.say("ARMURE AU MAXIMUM DEMANDEE");
            }
            ActionId::Up => {
                features::ask_up();
                self.say("TELEPORT : +50 M DEMANDE");
            }
            ActionId::GiveCollection(h) => {
                features::ask_collection(h);
                tracing::info!(collection = format_args!("{h:#010x}"), name = label, "mod menu: weapon collection asked for");
                self.say(format!("{label} : DEMANDE"));
            }
            ActionId::Equip(h) => {
                features::ask_equip(h);
                tracing::info!(weapon = format_args!("{h:#010x}"), name = label, "mod menu: weapon asked for");
                self.say(format!("{label} : EQUIPEE SI TU L AS"));
            }
            ActionId::Give(c) => {
                features::ask_give(c);
                tracing::info!(collection = format_args!("{c:#010x}"), name = label, "mod menu: weapon give asked for");
                // The weapon of its kind the character carried goes to the car's trunk.
                self.say(format!("{label} : DONNEE, L ANCIENNE AU COFFRE"));
            }
            ActionId::Drop(t) => {
                features::ask_drop(t);
                tracing::info!(pickup = format_args!("{t:#010x}"), name = label, "mod menu: weapon pickup asked for");
                self.say(format!("{label} : POSEE DEVANT TOI"));
            }
            ActionId::Teleport(g, i) => match places::place(g, i) {
                Some(p) => {
                    features::ask_goto(p.x, p.y, p.z);
                    tracing::info!(name = label, x = p.x, y = p.y, z = p.z, "mod menu: teleport to a place asked for");
                    self.say(format!("TELEPORT : {label}"));
                }
                None => self.say("LIEU INTROUVABLE"),
            },
            ActionId::Waypoint => {
                features::ask_waypoint();
                self.say("TELEPORT : VERS LE POINT DE REPERE");
            }
            ActionId::Forward => {
                features::ask_forward();
                self.say("TELEPORT : 5 M DEVANT");
            }
            ActionId::Wear(h) => {
                let off = features::ask_wear(h);
                tracing::info!(garment = format_args!("{h:#010x}"), name = label, off, "mod menu: garment asked for");
                let label = label.trim_end_matches(" (PORTE)");
                self.say(if off { format!("{label} : RETIRE") } else { format!("{label} : PORTE (TEMPORAIRE)") });
            }
            ActionId::PlayerModel(m) => {
                features::ask_player_model(m);
                tracing::info!(model = format_args!("{m:#018x}"), name = label, "mod menu: player model asked for");
                self.say(if m == crate::peds::JASON_MODEL { "RETOUR A JASON DEMANDE".to_string() } else { format!("{label} : CREATION PUIS PRISE EN MAIN") });
            }
            ActionId::Unwear(who, c) => {
                features::ask_unwear(who, c);
                tracing::info!(who, category = c, "mod menu: category taken off");
                self.say(format!("{} : {} RETIRE", crate::garments::CHARACTERS[who as usize & 1], crate::garments::CATEGORIES.get(c as usize).map_or("", |(_, l)| *l)));
            }
            ActionId::Bodyguard(model) => {
                features::ask_bodyguard(model);
                tracing::info!(model = format_args!("{model:016x}"), name = label, "mod menu: bodyguard asked for");
                self.say(format!("GARDE : {label} DEMANDE"));
            }
            ActionId::Recruit => {
                features::ask_recruit();
                tracing::info!("mod menu: nearest pedestrian asked as a bodyguard");
                self.say("GARDE : PIETON LE PLUS PROCHE DEMANDE");
            }
            ActionId::GuardsAway => {
                features::ask_guards_away();
                tracing::info!("mod menu: bodyguards sent away");
                self.say("GARDES DU CORPS RENVOYES");
            }
            ActionId::GuardOrder(order) => {
                features::ask_guard_order(order);
                self.say(match order {
                    1 => "GARDES : ILS VOUS SUIVENT",
                    2 => "GARDES : ILS ATTENDENT ICI",
                    3 => "GARDES : LE PLUS PROCHE RENVOYE",
                    5 => "GARDES : COMPORTEMENT DE LUCIA COPIE",
                    _ => "GARDES : LE DERNIER RENVOYE",
                });
            }
            ActionId::KeepOutfit => match { let (who, elements) = features::look_elements(); outfits::keep(crate::garments::CHARACTERS[who as usize & 1], elements) } {
                Some(name) => {
                    tracing::info!(name, "mod menu: outfit kept");
                    self.say(format!("{name} ENREGISTREE"));
                }
                None => self.say("RIEN A ENREGISTRER (CHANGER UNE PIECE D ABORD)"),
            },
            ActionId::WearSaved(i) => match outfits::list().into_iter().nth(i as usize) {
                Some(o) => {
                    tracing::info!(name = o.name, elements = o.elements.len(), "mod menu: kept outfit asked for");
                    let who = features::ask_look_set(o.elements);
                    self.say(format!("{} : DEMANDEE ({})", o.name, crate::garments::CHARACTERS[who as usize & 1]));
                }
                None => self.say("TENUE INTROUVABLE"),
            },
            ActionId::DeleteSaved(i) => match outfits::delete(i as usize) {
                Some(name) => {
                    tracing::info!(name, "mod menu: kept outfit deleted");
                    self.say(format!("{name} SUPPRIMEE"));
                }
                None => self.say("PAS SUPPRIMEE"),
            },
            ActionId::LookReset(who) => {
                features::ask_look_reset(who);
                tracing::info!(who, "mod menu: own outfit asked for");
                self.say(format!("{} : TENUE D ORIGINE REMISE", crate::garments::CHARACTERS[who as usize & 1]));
            }
            ActionId::Outfit(h) => {
                features::ask_outfit(h);
                tracing::info!(outfit = format_args!("{h:#010x}"), name = label, "mod menu: outfit asked for");
                self.say(format!("{label} : DEMANDEE"));
            }
            ActionId::World(a) => {
                features::ask_world(a);
                tracing::info!(action = ?a, "mod menu: world action asked for");
                self.say(format!("{label} : DEMANDE"));
            }
            ActionId::Fun(a) => {
                features::ask_fun(a);
                tracing::info!(action = ?a, "mod menu: fun action asked for");
                self.say(format!("{} DEMANDE", a.label()));
            }
            ActionId::Vehicle(a) => {
                features::ask_vehicle(a);
                tracing::info!(action = ?a, "mod menu: vehicle action asked for");
                self.say(format!("{} DEMANDE", a.label()));
            }
            ActionId::SpawnModel(model) => {
                SPAWN_NAME.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&label.to_owned());
                SPAWN_MODEL.store(model, Ordering::Relaxed);
                tracing::info!(name = label, "mod menu: catalogue vehicle asked for");
                self.say(format!("{label} DEMANDE"));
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
                self.say(if on { "VIE INFINIE : OUI (EXPLOSIONS : NON)" } else { "VIE INFINIE : NON" });
            }
            ToggleId::GodMode => {
                let on = !GOD_MODE.load(Ordering::Relaxed);
                GOD_MODE.store(on, Ordering::Relaxed);
                tracing::info!(on, "mod menu: god mode");
                self.say(if on { "GOD MODE : OUI (INVINCIBLE DU JEU)" } else { "GOD MODE : NON" });
            }
            ToggleId::Feature(f) => {
                let on = features::flip(f);
                tracing::info!(feature = ?f, on, "mod menu: native function");
                self.say(format!("{} : {}", f.label(), if on { "OUI" } else { "NON" }));
            }
        }
    }

    fn info(&self, id: InfoId) -> String {
        match id {
            InfoId::Version => format!("VERSION {VERSION} (PHASE 2 : INTERFACE)"),
            InfoId::Keys => "CLAVIER : F4, FLECHES, ENTREE, RETOUR, ECHAP".to_owned(),
            InfoId::Pad => "MANETTE : L3+R3, CROIX, A, B".to_owned(),
            InfoId::Status => {
                if self.status.is_empty() {
                    "MESURES : -".to_owned()
                } else {
                    format!("MESURES : {}", self.status)
                }
            }
            InfoId::Config => match config::path() {
                Some(_) => "REGLAGES : MOD-MENU.TOML (LANCEUR)".to_owned(),
                None => "REGLAGES : AUCUN FICHIER".to_owned(),
            },
            InfoId::NoFavourite => "AUCUN FAVORI POUR L INSTANT".to_owned(),
            InfoId::Catalogue => "VEHICULES : LECTURE DU CATALOGUE DU JEU...".to_owned(),
            InfoId::Spawn => {
                let s = SPAWN_STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if s.is_empty() { "CHEATS DU JEU : VEHICULES (MODELES A VOIR)".to_owned() } else { s }
            }
            InfoId::Weapons => "LISTE DES ARMES ABSENTE (FICHIER LOCAL)".to_owned(),
            InfoId::Collections => "UN LOT REMPLACE TES ARMES ACTUELLES".to_owned(),
            InfoId::Game => {
                let s = GAME_STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if s.is_empty() { "VIE : PAS ENCORE CHERCHEE".to_owned() } else { s }
            }
        }
    }

    fn view(&mut self) -> View {
        if self.notice.as_ref().is_some_and(|(_, at)| at.elapsed() > NOTICE) {
            self.notice = None;
        }
        let (page, at) = self.page();
        let items = pages::rows(page);
        let mut lines = vec![
            (fit(&format!("vicesouls{:>width$}", format!("V{VERSION}"), width = COLUMNS - 9)), Style::Header),
            (fit(&self.path()), Style::Path),
            (String::new(), Style::Normal),
        ];
        let first = at.saturating_sub(ROWS / 2).min(items.len().saturating_sub(ROWS));
        for (row, item) in items.iter().enumerate().skip(first).take(ROWS) {
            let cursor = if row == at { '>' } else { ' ' };
            let (value, style) = match item.kind {
                Kind::Page(_) => (">".to_owned(), Style::Normal),
                Kind::Unavailable(_) => ("A ETUDIER".to_owned(), Style::Disabled),
                Kind::Setting(id) => (format!("< {} >", self.setting_text(id)), Style::Normal),
                Kind::Action(_) => (String::new(), Style::Normal),
                Kind::Info(_) => (String::new(), Style::Footer),
                // A cross when on (the player, 30/11).
                Kind::Toggle(id) => (if self.toggled(id) { "(X)".to_owned() } else { "( )".to_owned() }, Style::Normal),
            };
            let text = match item.kind {
                Kind::Info(id) => format!("{cursor} {}", self.info(id)),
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
        lines.push((String::new(), Style::Normal));
        match &self.notice {
            Some((text, _)) => lines.push((text.clone(), Style::Notice)),
            None => lines.push((fit("HAUT/BAS  ENTREE  RETOUR  F4 FERME"), Style::Footer)),
        }
        View { lines, scale: self.config.scale, anchor: self.config.anchor, generation: self.generation }
    }

    fn toggled(&self, id: ToggleId) -> bool {
        match id {
            ToggleId::InfiniteHealth => INFINITE_HEALTH.load(Ordering::Relaxed),
            ToggleId::GodMode => GOD_MODE.load(Ordering::Relaxed),
            ToggleId::Feature(f) => features::is_set(f),
        }
    }

    fn setting_text(&self, id: SettingId) -> String {
        match id {
            SettingId::Scale => format!("X{}", self.config.scale),
            SettingId::Anchor => self.config.anchor.label().to_owned(),
            SettingId::Multiplier(w) => format!("X{}", features::multiplier(w)),
            SettingId::GuardWeapon => features::guard_weapon_label(),
            SettingId::GojoLook => features::gojo_look_label(),
        }
    }

    fn path(&self) -> String {
        self.stack.iter().map(|(p, _)| pages::title(*p)).collect::<Vec<_>>().join(" > ")
    }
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
    }
    OPEN.store(open, Ordering::Relaxed);
    if changed {
        m.generation += 1;
    }
}

/// Added to a GOJO key by the key thread when Shift, Ctrl was held with it.
pub const KEY_SHIFT: u16 = 0x100;
pub const KEY_CTRL: u16 = 0x200;

/// GOJO SATORU's keys (menu closed, SKIN GOJO on; the GTA V mod's video, 04/12; W, X, C, V in place of F5 to F8 since
/// 04/12 night, the player's ask: the letters as the keyboard's layout names them, the bottom row of an AZERTY one): W
/// BLEU (Shift: BLEU RAPIDE, Ctrl: BLEU MAX), X ROUGE (Shift: PISTOLET, Ctrl: FRAPPE, Ctrl+Shift: ROUGE MAX), C VIOLET
/// (Shift: EXTENSION DU TERRITOIRE, Ctrl: DOMAINE 0.2), V TELEPORTATION (Shift: PROVOCATION, Ctrl: TAKE-DOWN). F2
/// switches INFINI GOJO, Shift+F2 MARCHE SUR L'EAU. (F3 is the panel's, F9 the capture's, F10 opens a window's menu,
/// F12 the debugger's.)
pub fn gojo_key(vk: u16) -> Option<features::FunAction> {
    use features::FunAction as F;
    let (key, shift, ctrl) = (vk & 0xFF, vk & KEY_SHIFT != 0, vk & KEY_CTRL != 0);
    Some(match (key, shift, ctrl) {
        (KEY_BLUE, false, false) => F::GojoBlue,
        (KEY_BLUE, true, false) => F::GojoBlueBlast,
        (KEY_BLUE, _, true) => F::GojoBlueMax,
        (KEY_RED, false, false) => F::GojoRed,
        (KEY_RED, true, false) => F::GojoRedPistol,
        (KEY_RED, false, true) => F::GojoRedSmash,
        (KEY_RED, true, true) => F::GojoRedMax,
        (KEY_PURPLE, false, false) => F::GojoPurple,
        (KEY_PURPLE, true, false) => F::GojoDomain,
        (KEY_PURPLE, _, true) => F::GojoDomainFlash,
        (KEY_TELEPORT, false, false) => F::GojoTeleport,
        (KEY_TELEPORT, true, false) => F::GojoTaunt,
        (KEY_TELEPORT, _, true) => F::GojoTakedown,
        _ => return None,
    })
}

/// GOJO's technique keys (virtual keys): W, X, C, V.
const KEY_BLUE: u16 = 0x57;
const KEY_RED: u16 = 0x58;
const KEY_PURPLE: u16 = 0x43;
const KEY_TELEPORT: u16 = 0x56;

/// The keys GOJO takes from the title while SKIN GOJO is on (F2, W, X, C, V: the title's own uses of them, and the
/// keyboard's stand-in pad's X and C, wait till SKIN GOJO is off).
const GOJO_KEYS: [u8; 5] = [0x71, 0x57, 0x58, 0x43, 0x56];

/// Shift and Ctrl (the generic codes and both sides). Darner's keyboard stand-in pad presses L3 with Shift and R3 with
/// Ctrl: held with GOJO's keys (Shift + W, Ctrl + X…) they would also crouch or look back. While SKIN GOJO is on the
/// title gets neither, as on the earlier base where they pressed nothing.
const MODIFIERS: [u8; 6] = [0x10, 0x11, 0xA0, 0xA1, 0xA2, 0xA3];

/// Whether F2 is GOJO's (Infinity, Shift + F2 water walk): Darner's advisor (F2) waits while SKIN GOJO is on.
pub fn takes_f2() -> bool {
    enabled() && features::on(features::Feature::GojoSkin)
}

/// The keys the title is given of `held`: not those still held from the menu (`stuck`), and with SKIN GOJO on
/// (`gojo`) not GOJO's keys nor Shift and Ctrl.
fn title_keys(held: Vec<u8>, stuck: &[u8], gojo: bool) -> Vec<u8> {
    held.into_iter().filter(|k| !stuck.contains(k) && !(gojo && gojo_holds(*k))).collect()
}

/// GOJO's keys and Shift and Ctrl (Windows virtual keys), kept from the title while SKIN GOJO is on.
fn gojo_holds(vk: u8) -> bool {
    GOJO_KEYS.contains(&vk) || MODIFIERS.contains(&vk)
}

/// Whether the title must not see `vk` (a Windows virtual key, as the layout gives it) held. For readers of the
/// keyboard other than [`keys_for_title`]: Darner's mouse-and-keyboard (`bindings.ini`, `View = V`, `A = Shift`,
/// `LS = Ctrl`) reads the keys itself. With SKIN GOJO on, GOJO's keys and Shift and Ctrl.
pub fn withheld_from_title(vk: u8) -> bool {
    enabled() && features::on(features::Feature::GojoSkin) && gojo_holds(vk)
}

/// A key the settings menu's key thread saw go down (Windows virtual key, plus [`KEY_SHIFT`] and [`KEY_CTRL`] for the
/// GOJO keys); whether the menu took it.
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
    // GOJO SATORU's techniques, menu closed, only while SKIN GOJO is on (else the keys stay the title's).
    if !is_open() && features::on(features::Feature::GojoSkin) {
        if let Some(t) = gojo_key(vk) {
            features::ask_fun(t);
            return true;
        }
        if vk & 0xFF == 0x71 {
            let f = if vk & KEY_SHIFT != 0 { features::Feature::GojoWaterWalk } else { features::Feature::GojoInfinity };
            let now = features::flip(f);
            let mut m = menu();
            m.say(format!("{} {}", f.label(), if now { "ON" } else { "OFF" }));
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

/// The title's bit values of the buttons the menu reads (`darner-hle`'s pad layout).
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
}

static PAD_WAS_OPEN: AtomicBool = AtomicBool::new(false);
static PAD_STRIP: AtomicU32 = AtomicU32::new(0);

/// The pads' buttons this poll (all pads together): the menu's combination and navigation taken, and what
/// the title may see.
pub fn pad(buttons: u32, bits: &PadBits) -> PadUse {
    static BEFORE: AtomicU32 = AtomicU32::new(0);
    if !enabled() {
        return PadUse::Title;
    }
    static CHORD: Mutex<Chord> = Mutex::new(Chord { waiting: 0, since: 0, replay: 0, replay_left: 0 });
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let before = BEFORE.swap(buttons, Ordering::Relaxed);
    let pressed = buttons & !before;
    let held = |b: u32| buttons & b == b;
    let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64;
    let (toggle, hide, add) = chord_step(&mut CHORD.lock().unwrap_or_else(|e| e.into_inner()), buttons, pressed, bits.l3 | bits.r3, now, is_open());
    if toggle {
        handle(Event::Toggle);
        return pad_after(buttons);
    }
    // GOJO SATORU's techniques: LB+RB with left (BLEU), right (ROUGE), down (VIOLET), A (TELEPORTATION), B (EXTENSION
    // DU TERRITOIRE), menu closed, SKIN GOJO on.
    if !is_open() && held(bits.lb | bits.rb) && features::on(features::Feature::GojoSkin) {
        for (bit, t) in [
            (bits.left, features::FunAction::GojoBlue),
            (bits.right, features::FunAction::GojoRed),
            (bits.down, features::FunAction::GojoPurple),
            (bits.a, features::FunAction::GojoTeleport),
            (bits.b, features::FunAction::GojoDomain),
        ] {
            if pressed & bit != 0 {
                features::ask_fun(t);
            }
        }
    }
    if !is_open() {
        let after = pad_after(buttons);
        if hide | add == 0 {
            return after;
        }
        return match after {
            PadUse::Strip(s) => PadUse::Adjust { strip: s | hide, add },
            _ => PadUse::Adjust { strip: hide, add },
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
    pad_after(buttons)
}

/// What the title may see once this poll's events are applied.
fn pad_after(buttons: u32) -> PadUse {
    if is_open() {
        PAD_WAS_OPEN.store(true, Ordering::Relaxed);
        return PadUse::Idle;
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
    let gojo = features::on(features::Feature::GojoSkin);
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

/// The test menu's new commands (`DARNER_MOD_MENU_COMMANDS`), applied as the menu's own actions would be.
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
            commands::Command::Feature(f, on) => features::set(f, on),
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
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(m: &mut Menu, events: &[Event]) -> bool {
        let mut open = false;
        for &e in events {
            open = m.handle(e, open).0;
        }
        open
    }

    #[test]
    fn opens_navigates_and_closes() {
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
    fn the_shipped_main_page_has_the_characters_alone() {
        let main = pages::main_items(false);
        let pagesof: Vec<PageId> = main.iter().filter_map(|i| match i.kind {
            Kind::Page(p) => Some(p),
            _ => None,
        }).collect();
        assert_eq!(pagesof, vec![PageId::Gojo]);
        assert!(matches!(main.last().map(|i| i.kind), Some(Kind::Action(ActionId::Close))));
        // GOJO's page keeps a way to turn everything off.
        assert!(pages::items(PageId::Gojo).iter().any(|i| matches!(i.kind, Kind::Action(ActionId::ResetAll))));
        assert!(pages::main_items(true).len() > main.len());
    }

    #[test]
    fn unavailable_functions_only_say_so() {
        let mut m = Menu::new(Config::default());
        // The first main page that still shows an unavailable function (PLAYER has none since CHANGER DE PERSONNAGE).
        let main = pages::items(PageId::Main);
        let (at, page) = main
            .iter()
            .enumerate()
            .find_map(|(n, i)| match i.kind {
                Kind::Page(p) if pages::rows(p).iter().any(|r| matches!(r.kind, Kind::Unavailable(_))) => Some((n, p)),
                _ => None,
            })
            .unwrap();
        let mut open = m.handle(Event::Toggle, false).0;
        for _ in 0..at {
            open = m.handle(Event::Down, open).0;
        }
        open = m.handle(Event::Select, open).0;
        assert_eq!(m.page().0, page);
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
    fn every_line_of_every_page_fits_and_can_be_drawn() {
        let mut m = Menu::new(Config::default());
        m.status = "FPS 24.8  RAM LIBRE 6100 MO".to_owned();
        for page in pages::ALL {
            let n = pages::items(page).len().max(1);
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

    #[test]
    fn text_is_made_drawable() {
        assert_eq!(fit("Réglages enregistrés [ok]"), "REGLAGES ENREGISTRES  OK ");
        assert_eq!(fit(&"X".repeat(80)).len(), COLUMNS);
    }

    #[test]
    fn pad_combination_opens_and_the_title_sees_idle_pads() {
        // (the global menu: enabled() is false in tests, so pad() and handle() do nothing)
        let bits = PadBits { up: 1, down: 2, left: 4, right: 8, a: 16, b: 32, lb: 64, rb: 128, l3: 256, r3: 512 };
        assert_eq!(pad(256 | 512, &bits), PadUse::Title, "without DARNER_MOD_MENU nothing happens");
        assert_eq!(keys_for_title(vec![0x1B]), vec![0x1B]);
        assert!(!is_open());
    }

    #[test]
    fn gojo_keeps_its_keys_and_shift_and_ctrl_from_the_title() {
        let held = vec![0x57, 0xA0, 0x11, 0x41, 0x71];
        // SKIN GOJO off: everything as held.
        assert_eq!(title_keys(held.clone(), &[], false), held);
        // On: W, F2, LShift and Ctrl are GOJO's; A goes to the title.
        assert_eq!(title_keys(held.clone(), &[], true), vec![0x41]);
        // Keys still held from the menu stay away either way.
        assert_eq!(title_keys(held, &[0x41], false), vec![0x57, 0xA0, 0x11, 0x71]);
        assert!(!takes_f2(), "without DARNER_MOD_MENU F2 stays Darner's");
    }

    #[test]
    fn darner_mouse_and_keyboard_loses_gojo_keys_only() {
        // bindings.ini: View = V, A = Shift, LS = Ctrl are GOJO's with its skin; moving (Z on AZERTY), jumping
        // (Space) and the mouse buttons stay the title's.
        for vk in [0x56, 0x57, 0x58, 0x43, 0x71, 0x10, 0x11, 0xA0, 0xA3] {
            assert!(gojo_holds(vk), "{vk:#x}");
        }
        for vk in [0x5A, 0x51, 0x53, 0x44, 0x20, 0x01, 0x02, 0x46, 0x52] {
            assert!(!gojo_holds(vk), "{vk:#x}");
        }
        assert!(!withheld_from_title(0x56), "without DARNER_MOD_MENU nothing is withheld");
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
        assert_eq!(gojo_key(0x57), Some(F::GojoBlue));
        assert_eq!(gojo_key(0x57 | KEY_SHIFT), Some(F::GojoBlueBlast));
        assert_eq!(gojo_key(0x57 | KEY_CTRL), Some(F::GojoBlueMax));
        assert_eq!(gojo_key(0x58 | KEY_SHIFT), Some(F::GojoRedPistol));
        assert_eq!(gojo_key(0x58 | KEY_CTRL), Some(F::GojoRedSmash));
        assert_eq!(gojo_key(0x58 | KEY_CTRL | KEY_SHIFT), Some(F::GojoRedMax));
        assert_eq!(gojo_key(0x43 | KEY_SHIFT), Some(F::GojoDomain));
        assert_eq!(gojo_key(0x43 | KEY_CTRL), Some(F::GojoDomainFlash));
        assert_eq!(gojo_key(0x56), Some(F::GojoTeleport));
        assert_eq!(gojo_key(0x56 | KEY_SHIFT), Some(F::GojoTaunt));
        assert_eq!(gojo_key(0x56 | KEY_CTRL), Some(F::GojoTakedown));
        // F5 to F8 no more (W, X, C, V since 04/12 night).
        assert_eq!((gojo_key(0x74), gojo_key(0x77 | KEY_CTRL)), (None, None));
        // F2 switches INFINI, not a technique; F4 is the menu's.
        assert_eq!(gojo_key(0x71), None);
        assert_eq!(gojo_key(0x73), None);
        // Each fun action has its own bit of the u32 asked.
        assert!(F::ALL.len() <= 32);
        assert!(F::ALL.iter().enumerate().all(|(i, f)| *f as usize == i));
    }
}
