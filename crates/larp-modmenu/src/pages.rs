//! The menu's pages and what each line is. A gameplay function stays `Unavailable` (shown as « A ETUDIER »,
//! with the reason when picked) until its mechanism has been found and tested in this build of the title
//! (docs/custom/MOD_MENU_ROADMAP.md): no line pretends to do something.

use crate::features::{Feature, FunAction, VehicleAction, WorldAction};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PageId {
    Main,
    Player,
    Vehicles,
    Spawner,
    /// The vehicles of a category of the running game's catalogue (its index in `Category::ALL`).
    Category(u8),
    Weapons,
    /// The weapon collections of the local list, and its weapons.
    Collections,
    Equip,
    /// The player's outfit slots of the local list (left out of the menu: see `PLAYER_ITEMS`).
    #[allow(dead_code)]
    Outfits,
    /// GARDE-ROBE: JASON, LUCIA, MES TENUES.
    Wardrobe,
    /// A character's garments by category (its index in `garments::CHARACTERS`), and their own outfit back.
    WardrobeOf(u8),
    /// The kinds of a character's category (its index in `garments::CATEGORIES`), their own pieces first.
    WardrobeCat(u8, u8),
    /// The garments of a kind of a character's category (its index in `garments::kinds`; `u16::MAX`: their own
    /// pieces).
    WardrobeKind(u8, u8, u16),
    /// MES TENUES: the outfits kept in the player's file.
    SavedOutfits,
    /// GARDES DU CORPS: the named models by first letter, then a letter's models (its index in `peds::groups()`).
    Bodyguards,
    BodyguardGroup(u16),
    /// The game's character models by group, Jason first.
    #[allow(dead_code, reason = "no item opens it while the title ignores SET_PLAYER_MODEL")]
    PlayerModels,
    /// The models of a group (its index in `peds::groups()`).
    PlayerModelGroup(u16),
    /// The weapons of the local list to give (as items, then equipped).
    Give,
    /// The weapons of the local list to put on the ground in front of the character (their pickups).
    Drop,
    /// The weapons of a category (its index in `weapons::KINDS`) to put on the ground in front of the character.
    DropKind(u8),
    /// The categories of places (0) or of secrets and collectibles (1) of the local list.
    Places(u8),
    /// The places of a category (its index in `places::groups()`).
    PlaceGroup(u16),
    /// What the Americas menu calls Fun.
    Fun,
    /// GOJO SATORU: his look and his three techniques.
    Gojo,
    Sukuna,
    /// The keys of a character (its index in `keys::CHARACTERS`).
    Keys(u8),
    /// The menu as the players have it (13/12, docs/custom/MENU.md): who is played, his forms, how he fights, how he looks,
    /// the settings with their pages, what the mod is, and the tools hidden until asked for.
    Characters,
    Transformations,
    Gameplay,
    Appearance,
    Commands,
    About,
    Advanced,
    Extras,
    /// LOCAL (12/12): how loud each family of GOKU's sounds is.
    GokuVolumes,
    GokuControls,
    Battle,
    Teleport,
    World,
    /// The weather types (WORLD → METEO).
    Weather,
    Favourites,
    Settings,
    Diagnostics,
}

#[cfg(test)]
pub(crate) const ALL: [PageId; 27] = [
    PageId::Keys(0),
    PageId::Keys(1),
    PageId::Keys(2),
    PageId::Main,
    PageId::Characters,
    PageId::Transformations,
    PageId::Gameplay,
    PageId::Appearance,
    PageId::Commands,
    PageId::About,
    PageId::Advanced,
    PageId::Extras,
    PageId::Battle,
    PageId::GokuVolumes,
    PageId::GokuControls,
    PageId::Gojo,
    PageId::Sukuna,
    PageId::Fun,
    PageId::Player,
    PageId::Vehicles,
    PageId::Spawner,
    PageId::Weapons,
    PageId::Teleport,
    PageId::World,
    PageId::Favourites,
    PageId::Settings,
    PageId::Diagnostics,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingId {
    Scale,
    Anchor,
    /// A multiplier (see `features::multiplier`): 0 course, 1 saut, 2 puissance.
    Multiplier(u8),
    /// The bodyguards' weapon (see `features::guard_weapon`).
    GuardWeapon,
    /// VISAGE GOJO: which prepared model SKIN GOJO draws (see `features::gojo_look`).
    GojoLook,
    /// SUKUNA LOOK (see `features::SUKUNA_LOOKS`).
    SukunaLook,
    /// LOCAL (12/12): the KAMEHAMEHA in phases (held, let go) or the classic one.
    GokuKame,
    /// LOCAL (12/12): the charge held or gone by itself, the ki counted or not, whose sounds.
    GokuStrict,
    /// The cameras of the source's scenes, for who has them (`crate::shots`).
    SceneCameras,
    GokuVoices,
    /// LOCAL (12/12): how loud a family of his sounds is (`prefs::FAMILIES`), whose effects he has.
    GokuVolume(u8),
    GokuAura,
    GokuEffects,
    GokuModel,
    /// CUSTOM BATTLE's lines (`battle`).
    Battle(u8),
    /// LOCAL (12/12): his commands and what is shown of them (`controls::ALL`).
    Controls(u8),
    /// LOCAL (12/12): whether clips are drawn by their rotations or their joints' positions (`scene::rotations_on`).
    Rotations,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionId {
    /// A command's key to choose (the character, its line), and a character's first keys back.
    Key(u8, u8),
    FirstKeys(u8),
    ResetAll,
    BattleReset,
    Close,
    /// The player's health to its maximum, once.
    FillHealth,
    /// The vehicle of one of the title's cheats (7 to 15, `larp-hle`'s game adapter).
    Spawn(u8),
    /// A vehicle of the running game's catalogue, by its model's hash.
    SpawnModel(u64),
    /// One of the title's other cheats: 2 full health, 3 one wanted star more, 4 one less, 6 the next weather (seen by the player).
    GameCheat(u8),
    /// The title's clock set to this hour through its native.
    Hour(u8),
    /// The weather set now (SET_WEATHER_TYPE, its type's hash; `features::WEATHER_NORMAL`: the game's own weather).
    Weather(u32),
    /// The character revived (RESURRECT_PED), its armour filled (SET_PED_ARMOUR), 50 m higher (SET_ENTITY_COORDS).
    Revive,
    Armour,
    Up,
    /// A weapon collection given (its hash), a weapon equipped (its hash).
    GiveCollection(u32),
    Equip(u32),
    /// An outfit slot made the active one (its hash).
    Outfit(u32),
    /// A garment worn, temporarily (its hash).
    Wear(u32),
    /// A character's own outfit put back on (its index in `garments::CHARACTERS`).
    LookReset(u8),
    /// MES TENUES: the look worn now kept, a kept outfit put on, one taken out of the file (its index).
    KeepOutfit,
    /// A bodyguard of this model (64-bit hash); every bodyguard sent away.
    Bodyguard(u64),
    GuardsAway,
    /// An order for the bodyguards (1 follow, 2 hold, 3 nearest away, 4 last away).
    GuardOrder(u8),
    /// The nearest pedestrian made a bodyguard (no item: the player left it out; the `recruit` command stays).
    #[allow(dead_code, reason = "RECRUTER left out of the menu by the player")]
    Recruit,
    WearSaved(u16),
    DeleteSaved(u16),
    /// A character's worn pieces of a wardrobe category (its index) taken off.
    Unwear(u8, u8),
    /// The player's character model (64-bit hash).
    PlayerModel(u64),
    /// A weapon given through its collection (the collection's hash).
    Give(u32),
    /// A weapon put on the ground 2 m in front of the character (its pickup tag).
    Drop(u32),
    /// 5 m forward.
    Forward,
    /// To the map waypoint (its area loaded, then the ground found).
    Waypoint,
    /// To a place of the local list (its category, its index there).
    Teleport(u16, u16),
    /// Something done once to the player's vehicle through the title's natives.
    Vehicle(crate::features::VehicleAction),
    /// Something done once for fun.
    Fun(FunAction),
    /// Something done once to the world or the wanted level.
    World(WorldAction),
}

/// A gameplay function switched on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToggleId {
    /// The player's health held at its maximum (`larp-hle`'s game adapter).
    InfiniteHealth,
    /// The title's own invincibility on the character (its native), every write that lowers the health undone
    /// at once (a hardware write breakpoint) and the health topped up.
    GodMode,
    /// A function run through the title's natives (`features`).
    Feature(crate::features::Feature),
    /// GOKU's ki without end (kept in his settings' file).
    FreeKi,
    /// A form taken at once, without its transformation (its index in `fighters::FORMS`).
    Form(u8),
    /// A fighter played, in his first form (his index in `fighters::FIGHTERS`).
    Fighter(u8),
    /// The tools of the ADVANCED page shown.
    Advanced,
    /// A fight against another fighter (`battle`).
    Battle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InfoId {
    Version,
    /// What the mod is, in two lines; who is played now.
    Made(u8),
    Played,
    Keys,
    Pad,
    Status,
    Config,
    NoFavourite,
    Catalogue,
    /// What the game adapter says (health found, searching, not found).
    Game,
    /// What became of the last vehicle asked for.
    Spawn,
    /// The local weapon list is missing; a collection replaces the weapons held.
    Weapons,
    Collections,
    /// The heading of the GOJO page's columns: technique, keyboard, pad.
    GojoColumns,
    /// How a character's key is changed, and the heading of its keys.
    KeyHelp,
    KeyColumns,
    /// GOKU's recharge, held (no press asks it).
    GokuRecharge,
    Guard,
    Grab,
    /// What asks for the technique of a slot; for the lock, for another target.
    Command(u8),
    Lock,
    LockNext,
    /// What turns his fast flight on and off.
    FastFlight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Page(PageId),
    /// Not available in this build yet; the text says why (at most a line).
    Unavailable(&'static str),
    Setting(SettingId),
    Action(ActionId),
    Info(InfoId),
    Toggle(ToggleId),
}

#[derive(Debug)]
pub(crate) struct Item {
    pub(crate) label: &'static str,
    pub(crate) kind: Kind,
}

pub(crate) const fn page(label: &'static str, id: PageId) -> Item {
    Item { label, kind: Kind::Page(id) }
}

const fn todo(label: &'static str, why: &'static str) -> Item {
    Item { label, kind: Kind::Unavailable(why) }
}

const fn info(id: InfoId) -> Item {
    Item { label: "", kind: Kind::Info(id) }
}

/// Why a player function is not there yet.
/// Why the vehicle and weapon functions are not there yet.
const SPAWN: &str = "NOT YET : GAME FUNCTIONS NOT FOUND";
const WORLD: &str = "NOT YET : NATIVE NOT NAMED YET";
/// Tried in game (session natives): nothing seen.
const NO_EFFECT: &str = "NOT YET : NO EFFECT IN GAME";

/// The main page (13/12, docs/custom/MENU.md): what a player looks for, by subject. The trainer's pages of before the
/// characters stay in the code, behind `LARP_MOD_MENU_FULL=1` ([`TRAINER`], under ADVANCED).
const MAIN: &[Item] = &[
    page("CHARACTERS", PageId::Characters),
    page("TRANSFORMATIONS", PageId::Transformations),
    page("GAMEPLAY", PageId::Gameplay),
    page("CUSTOM BATTLE", PageId::Battle),
    page("APPEARANCE", PageId::Appearance),
    page("SETTINGS", PageId::Settings),
    page("ABOUT", PageId::About),
    page("ADVANCED", PageId::Advanced),
    Item { label: "CLOSE", kind: Kind::Action(ActionId::Close) },
];

/// Whether the trainer's pages show too (`LARP_MOD_MENU_FULL=1`), read once. The tests walk them all.
pub(crate) fn full_menu() -> bool {
    if cfg!(test) {
        return true;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_MOD_MENU_FULL").is_ok_and(|v| v == "1"))
}

/// Whether the ADVANCED page shows (ABOUT, SHOW ADVANCED TOOLS; kept with the menu's own settings).
pub(crate) static ADVANCED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Who may be played, one at a time. A character added to the mod gets his line here and his forms below.
const CHARACTER_ITEMS: &[Item] = &[
    Item { label: "GOKU", kind: Kind::Toggle(ToggleId::Fighter(0)) },
    Item { label: "VEGETA", kind: Kind::Toggle(ToggleId::Fighter(1)) },
    Item { label: "JOTARO", kind: Kind::Toggle(ToggleId::Fighter(2)) },
    Item { label: "DIO", kind: Kind::Toggle(ToggleId::Fighter(3)) },
    Item { label: "NARUTO", kind: Kind::Toggle(ToggleId::Fighter(6)) },
    Item { label: "NARUTO HOKAGE", kind: Kind::Toggle(ToggleId::Fighter(7)) },
    Item { label: "SASUKE", kind: Kind::Toggle(ToggleId::Fighter(8)) },
    Item { label: "SUKUNA (CURSED CLASH MOD)", kind: Kind::Toggle(ToggleId::Fighter(9)) },
    Item { label: "GOJO SATORU", kind: Kind::Toggle(ToggleId::Feature(Feature::GojoSkin)) },
    Item { label: "SUKUNA", kind: Kind::Toggle(ToggleId::Feature(Feature::SukunaSkin)) },
    page("GOJO, HIS TECHNIQUES", PageId::Gojo),
    page("SUKUNA, HIS TECHNIQUES", PageId::Sukuna),
];

/// How he fights and moves.
const GAMEPLAY_ITEMS: &[Item] = &[
    Item { label: "UNLIMITED KI", kind: Kind::Toggle(ToggleId::FreeKi) },
    Item { label: "KAMEHAMEHA CHARGE", kind: Kind::Setting(SettingId::GokuStrict) },
    Item { label: "LOCK-ON CAMERA", kind: Kind::Setting(SettingId::Controls(3)) },
    Item { label: "SCENE CAMERAS", kind: Kind::Setting(SettingId::SceneCameras) },
    Item { label: "L2 ALONE RECHARGES", kind: Kind::Setting(SettingId::Controls(4)) },
    Item { label: "FLY / LAND", kind: Kind::Action(ActionId::Fun(FunAction::GokuFlight)) },
    Item { label: "FAST FLIGHT (PAD)", kind: Kind::Setting(SettingId::Controls(5)) },
    Item { label: "GOD MODE", kind: Kind::Toggle(ToggleId::GodMode) },
    Item { label: "NO RAGDOLL", kind: Kind::Toggle(ToggleId::Feature(Feature::NoRagdoll)) },
    Item { label: "RESET ALL", kind: Kind::Action(ActionId::ResetAll) },
];

/// What he looks like.
const APPEARANCE_ITEMS: &[Item] = &[
    Item { label: "MODEL SOURCE", kind: Kind::Setting(SettingId::GokuModel) },
    Item { label: "AURA INTENSITY", kind: Kind::Setting(SettingId::GokuAura) },
    Item { label: "GOJO LOOK", kind: Kind::Setting(SettingId::GojoLook) },
    Item { label: "SUKUNA LOOK", kind: Kind::Setting(SettingId::SukunaLook) },
];

const ABOUT_ITEMS: &[Item] = &[
    info(InfoId::Version),
    info(InfoId::Made(0)),
    info(InfoId::Made(1)),
    info(InfoId::Played),
    info(InfoId::Keys),
    info(InfoId::Pad),
    Item { label: "SHOW ADVANCED TOOLS", kind: Kind::Toggle(ToggleId::Advanced) },
];

/// What is there to try or to look into, never needed to play: the fallbacks of before his BT3 files, his free
/// techniques, the figures.
const ADVANCED_ITEMS: &[Item] = &[
    page("FREE TECHNIQUES", PageId::Extras),
    Item { label: "KAMEHAMEHA", kind: Kind::Setting(SettingId::GokuKame) },
    Item { label: "EFFECTS", kind: Kind::Setting(SettingId::GokuEffects) },
    Item { label: "DRAWN BY", kind: Kind::Setting(SettingId::Rotations) },
    page("DIAGNOSTICS", PageId::Diagnostics),
];

/// GOKU's techniques outside BT3's panel: ours, or BT3's asked for directly. Their keys work without this page.
const EXTRA_ITEMS: &[Item] = &[
    info(InfoId::GojoColumns),
    Item { label: "KI BARRAGE\tSHIFT+W\tRB+LEFT", kind: Kind::Action(ActionId::Fun(FunAction::GokuKiBarrage)) },
    Item { label: "KIAI\tCTRL+W\tRB+RIGHT", kind: Kind::Action(ActionId::Fun(FunAction::GokuKiai)) },
    Item { label: "KAMEHAMEHA\tX\tRB+B", kind: Kind::Action(ActionId::Fun(FunAction::GokuKamehameha)) },
    Item { label: "SUPER KAMEHA\tSHIFT+X\tLB+RB+B", kind: Kind::Action(ActionId::Fun(FunAction::GokuSuperKamehameha)) },
    Item { label: "INSTANT KAMEHA\tCTRL+X\tLB+RB+X", kind: Kind::Action(ActionId::Fun(FunAction::GokuInstantKamehameha)) },
    Item { label: "SPIRIT BOMB\tC\tRB+Y", kind: Kind::Action(ActionId::Fun(FunAction::GokuSpiritBomb)) },
    Item { label: "SPIN KICK\t-\t-", kind: Kind::Action(ActionId::Fun(FunAction::GokuKick)) },
];

/// The trainer's pages of before the characters (`LARP_MOD_MENU_FULL=1`).
const TRAINER: &[Item] = &[
    page("PLAYER", PageId::Player),
    page("VEHICLES", PageId::Vehicles),
    page("VEHICLE SPAWNER", PageId::Spawner),
    page("WEAPONS", PageId::Weapons),
    page("TELEPORT", PageId::Teleport),
    page("WORLD", PageId::World),
    page("FUN", PageId::Fun),
    page("FAVORITES", PageId::Favourites),
];

const PLAYER_ITEMS: &[Item] = &[
    info(InfoId::Game),
    Item { label: "GOD MODE (GAME INVINCIBILITY)", kind: Kind::Toggle(ToggleId::GodMode) },
    Item { label: "INFINITE HEALTH (EXPERIMENTAL)", kind: Kind::Toggle(ToggleId::InfiniteHealth) },
    Item { label: "FULL HEALTH", kind: Kind::Action(ActionId::FillHealth) },
    Item { label: "REVIVE", kind: Kind::Action(ActionId::Revive) },
    Item { label: "FULL ARMOUR", kind: Kind::Action(ActionId::Armour) },
    Item { label: "INFINITE STAMINA", kind: Kind::Toggle(ToggleId::Feature(Feature::Stamina)) },
    Item { label: "NEVER WANTED", kind: Kind::Toggle(ToggleId::Feature(Feature::NeverWanted)) },
    Item { label: "POLICE IGNORE ME", kind: Kind::Toggle(ToggleId::Feature(Feature::PoliceIgnore)) },
    Item { label: "EVERYONE IGNORES ME", kind: Kind::Toggle(ToggleId::Feature(Feature::EveryoneIgnore)) },
    Item { label: "INVISIBLE", kind: Kind::Toggle(ToggleId::Feature(Feature::Invisible)) },
    // The title's cheats 2, 3 and 4 (seen by the player: full health, one wanted star more, one less).
    Item { label: "FULL HEAL (GAME CHEAT)", kind: Kind::Action(ActionId::GameCheat(2)) },
    Item { label: "WANTED : +1 STAR", kind: Kind::Action(ActionId::GameCheat(3)) },
    Item { label: "WANTED : -1 STAR", kind: Kind::Action(ActionId::GameCheat(4)) },
    Item { label: "NO RAGDOLL", kind: Kind::Toggle(ToggleId::Feature(Feature::NoRagdoll)) },
    Item { label: "INFINITE BREATH", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteBreath)) },
    Item { label: "SUPER RUN", kind: Kind::Toggle(ToggleId::Feature(Feature::SuperRun)) },
    Item { label: "  RUN MULTIPLIER", kind: Kind::Setting(SettingId::Multiplier(0)) },
    Item { label: "INFINITE FOCUS (IF UNLOCKED)", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteFocus)) },
    Item { label: "CLEAN CHARACTER (BLOOD, WATER)", kind: Kind::Action(ActionId::World(WorldAction::CleanPlayer)) },
    // Not TENUES (the active outfit slot made another: an autosave took it, session 2026-11-30_02-56-59_auto).
    page("WARDROBE", PageId::Wardrobe),
    page("BODYGUARDS", PageId::Bodyguards),
    // The title's CHANGE_PLAYER_PED on a character made beside the player's (SET_PLAYER_MODEL only queued into a list
    // nothing of this build reads: session 2026-11-30_14-24-20_auto); REVENIR A JASON first in the list.
    page("CHANGE CHARACTER (EXPERIMENTAL)", PageId::PlayerModels),
    Item { label: "SUPER JUMP", kind: Kind::Toggle(ToggleId::Feature(Feature::SuperJump)) },
    Item { label: "  JUMP MULTIPLIER", kind: Kind::Setting(SettingId::Multiplier(1)) },
    // Left stick along the camera, triggers up and down; the right stick still turns the camera.
    Item { label: "NO-CLIP (STICK, TRIGGERS)", kind: Kind::Toggle(ToggleId::Feature(Feature::NoClip)) },
    Item { label: "FREEZE PLAYER", kind: Kind::Toggle(ToggleId::Feature(Feature::FreezePlayer)) },
    Item { label: "BRING THE OTHER CHARACTER", kind: Kind::Action(ActionId::World(WorldAction::BringOther)) },
    Item { label: "BACK TO BEFORE THE TELEPORT", kind: Kind::Action(ActionId::World(WorldAction::TeleportBack)) },
];

/// The vehicle the character is in, else the last one it was in (the title's native).
const VEHICLE_ITEMS: &[Item] = &[
    Item { label: "REPAIR VEHICLE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Repair)) },
    Item { label: "CLEAN VEHICLE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Clean)) },
    Item { label: "FORWARD BOOST (30 M/S)", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Boost)) },
    Item { label: "ENTER THE NEAREST", kind: Kind::Action(ActionId::Vehicle(VehicleAction::EnterNearest)) },
    Item { label: "OPEN DOORS", kind: Kind::Action(ActionId::Vehicle(VehicleAction::OpenDoors)) },
    Item { label: "SHUT DOORS", kind: Kind::Action(ActionId::Vehicle(VehicleAction::ShutDoors)) },
    Item { label: "LOCK", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Lock)) },
    Item { label: "UNLOCK", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Unlock)) },
    Item { label: "ENGINE OFF", kind: Kind::Action(ActionId::Vehicle(VehicleAction::EngineOff)) },
    Item { label: "ENGINE ON", kind: Kind::Action(ActionId::Vehicle(VehicleAction::EngineOn)) },
    Item { label: "BURST TYRES", kind: Kind::Action(ActionId::Vehicle(VehicleAction::BurstTyres)) },
    Item { label: "BULLETPROOF TYRES", kind: Kind::Toggle(ToggleId::Feature(Feature::BulletproofTyres)) },
    Item { label: "NO VISIBLE DAMAGE", kind: Kind::Toggle(ToggleId::Feature(Feature::NoVisibleDamage)) },
    Item { label: "POWER (RT)", kind: Kind::Toggle(ToggleId::Feature(Feature::VehiclePower)) },
    Item { label: "  POWER MULTIPLIER", kind: Kind::Setting(SettingId::Multiplier(2)) },
    Item { label: "BLOW UP VEHICLE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Explode)) },
    Item { label: "BACK IN THE LAST ONE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::EnterLast)) },
    Item { label: "FLIP UPRIGHT", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Upright)) },
    Item { label: "VEHICLE GOD MODE", kind: Kind::Toggle(ToggleId::Feature(Feature::VehicleGod)) },
    Item { label: "NO COLLISION", kind: Kind::Toggle(ToggleId::Feature(Feature::NoCollision)) },
    Item { label: "INVISIBLE VEHICLE", kind: Kind::Toggle(ToggleId::Feature(Feature::VehicleInvisible)) },
    Item { label: "AUTO REPAIR", kind: Kind::Toggle(ToggleId::Feature(Feature::AutoRepair)) },
    Item { label: "INFINITE FUEL", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteFuel)) },
    Item { label: "REFUEL", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Refuel)) },
    Item { label: "NO KEY (IMMOBILIZER OFF)", kind: Kind::Action(ActionId::Vehicle(VehicleAction::NoKey)) },
];

/// The title's cheats that create a vehicle (each its own model; 12 is 7's model again), in its cheat table.
pub(crate) const CHEAT_VEHICLES: [u8; 9] = [7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Cheat 15 makes a Sanchez (seen by the player, session modmenu-spawn-1); 7 to 14's models are not in this
/// build's catalogue (session modmenu-catalog-2). Above these lines the page lists the categories of the running
/// game's vehicles (`rows`), named as the game names them.
const SPAWNER_ITEMS: &[Item] = &[
    Item { label: "SANCHEZ (CHEAT 15)", kind: Kind::Action(ActionId::Spawn(15)) },
    todo("CHEATS 7 TO 14", "MODELS MISSING IN THIS VERSION"),
    todo("TRAINS AND TRAILERS", "LEFT OUT"),
    todo("DELETE THE LAST ONE MADE", SPAWN),
];

const WEAPON_ITEMS: &[Item] = &[
    page("GIVE A WEAPON", PageId::Give),
    page("DROP A WEAPON AHEAD", PageId::Drop),
    page("WEAPON SETS", PageId::Collections),
    page("EQUIP A WEAPON", PageId::Equip),
    Item { label: "INFINITE AMMO", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteAmmo)) },
    Item { label: "INFINITE CLIP", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteClip)) },
    Item { label: "ONE HIT KILL", kind: Kind::Toggle(ToggleId::Feature(Feature::OneHitKill)) },
    Item { label: "DELETE GUN", kind: Kind::Toggle(ToggleId::Feature(Feature::DeleteGun)) },
    Item { label: "FORCE GUN", kind: Kind::Toggle(ToggleId::Feature(Feature::ForceGun)) },
    todo("GAME CHEATS 0 AND 1", NO_EFFECT),
];

const TELEPORT_ITEMS: &[Item] = &[
    Item { label: "UP 50 M (PARACHUTE !)", kind: Kind::Action(ActionId::Up) },
    Item { label: "5 M FORWARD", kind: Kind::Action(ActionId::Forward) },
    Item { label: "TO THE WAYPOINT", kind: Kind::Action(ActionId::Waypoint) },
    Item { label: "PLACES (BY CATEGORY)", kind: Kind::Page(PageId::Places(0)) },
    Item { label: "SECRETS AND COLLECTIBLES", kind: Kind::Page(PageId::Places(1)) },
    Item { label: "SAVE POSITION", kind: Kind::Action(ActionId::World(WorldAction::SavePosition)) },
    Item { label: "GO TO SAVED POSITION", kind: Kind::Action(ActionId::World(WorldAction::GotoSaved)) },
];

const WORLD_ITEMS: &[Item] = &[
    Item { label: "TIME : 08:00", kind: Kind::Action(ActionId::Hour(8)) },
    Item { label: "TIME : 12:00", kind: Kind::Action(ActionId::Hour(12)) },
    Item { label: "TIME : 19:00", kind: Kind::Action(ActionId::Hour(19)) },
    Item { label: "TIME : 00:00", kind: Kind::Action(ActionId::Hour(0)) },
    Item { label: "TIME : +1 H", kind: Kind::Action(ActionId::World(WorldAction::HourPlus)) },
    Item { label: "TIME : -1 H", kind: Kind::Action(ActionId::World(WorldAction::HourMinus)) },
    Item { label: "FREEZE TIME", kind: Kind::Toggle(ToggleId::Feature(Feature::FreezeTime)) },
    Item { label: "EMPTY STREETS (PEDS, CARS)", kind: Kind::Toggle(ToggleId::Feature(Feature::EmptyStreets)) },
    Item { label: "PEDESTRIANS FLEE", kind: Kind::Toggle(ToggleId::Feature(Feature::PedsFlee)) },
    Item { label: "NO RANDOM COPS", kind: Kind::Toggle(ToggleId::Feature(Feature::NoRandomCops)) },
    Item { label: "KEEP AREA CLEAR", kind: Kind::Toggle(ToggleId::Feature(Feature::KeepAreaClear)) },
    Item { label: "CROWDED STREETS (X2, EXPERIMENTAL)", kind: Kind::Toggle(ToggleId::Feature(Feature::CrowdedStreets)) },
    Item { label: "RIOT (60 M)", kind: Kind::Toggle(ToggleId::Feature(Feature::Riot)) },
    Item { label: "HANDS UP : NEAREST", kind: Kind::Action(ActionId::World(WorldAction::HandsUpNearest)) },
    Item { label: "HANDS UP : ALL (40 M)", kind: Kind::Action(ActionId::World(WorldAction::HandsUpAll)) },
    Item { label: "REVEAL MAP", kind: Kind::Action(ActionId::World(WorldAction::RevealMap)) },
    Item { label: "LIGHTNING", kind: Kind::Action(ActionId::World(WorldAction::Lightning)) },
    Item { label: "GRAVITY : NORMAL", kind: Kind::Action(ActionId::World(WorldAction::GravityNormal)) },
    Item { label: "GRAVITY : LOW", kind: Kind::Action(ActionId::World(WorldAction::GravityLow)) },
    Item { label: "GRAVITY : VERY LOW", kind: Kind::Action(ActionId::World(WorldAction::GravityVeryLow)) },
    Item { label: "GRAVITY : NONE", kind: Kind::Action(ActionId::World(WorldAction::GravityNone)) },
    // The title's cheat 6 (seen by the player: the weather changes).
    Item { label: "NEXT WEATHER (GAME CHEAT)", kind: Kind::Action(ActionId::GameCheat(6)) },
    Item { label: "FREEZE WEATHER", kind: Kind::Toggle(ToggleId::Feature(Feature::FrozenWeather)) },
    Item { label: "RAIN : HEAVY", kind: Kind::Action(ActionId::World(WorldAction::RainHeavy)) },
    Item { label: "RAIN : NONE", kind: Kind::Action(ActionId::World(WorldAction::RainNone)) },
    Item { label: "RAIN : FROM WEATHER", kind: Kind::Action(ActionId::World(WorldAction::RainWeather)) },
    Item { label: "WIND : STRONG", kind: Kind::Action(ActionId::World(WorldAction::WindStrong)) },
    Item { label: "WIND : NONE", kind: Kind::Action(ActionId::World(WorldAction::WindNone)) },
    Item { label: "WIND : FROM WEATHER", kind: Kind::Action(ActionId::World(WorldAction::WindWeather)) },
    Item { label: "WANTED : 1 STAR", kind: Kind::Action(ActionId::World(WorldAction::Wanted1)) },
    Item { label: "WANTED : 2 STARS", kind: Kind::Action(ActionId::World(WorldAction::Wanted2)) },
    Item { label: "WANTED : 3 STARS", kind: Kind::Action(ActionId::World(WorldAction::Wanted3)) },
    Item { label: "WANTED : 4 STARS", kind: Kind::Action(ActionId::World(WorldAction::Wanted4)) },
    Item { label: "WANTED : 5 STARS", kind: Kind::Action(ActionId::World(WorldAction::Wanted5)) },
    Item { label: "WANTED : CLEAR", kind: Kind::Action(ActionId::World(WorldAction::WantedClear)) },
    Item { label: "WANTED : 6 STARS (EXPERIMENTAL)", kind: Kind::Action(ActionId::World(WorldAction::Wanted6)) },
    Item { label: "LOCK WANTED LEVEL", kind: Kind::Toggle(ToggleId::Feature(Feature::WantedLock)) },
    Item { label: "WAVES : CALM", kind: Kind::Action(ActionId::World(WorldAction::WavesCalm)) },
    Item { label: "WAVES : STRONG", kind: Kind::Action(ActionId::World(WorldAction::WavesStrong)) },
    Item { label: "WAVES : NORMAL", kind: Kind::Action(ActionId::World(WorldAction::WavesNormal)) },
    page("WEATHER", PageId::Weather),
];

/// The weather types: the hashes of their names (joaat), the 14 types Leonida lists, found in its data; the title
/// ignores a hash its weather table does not hold (an index past its count).
const WEATHER_ITEMS: &[Item] = &[
    Item { label: "NORMAL WEATHER (GAME)", kind: Kind::Action(ActionId::Weather(crate::features::WEATHER_NORMAL)) },
    Item { label: "SUNNY", kind: Kind::Action(ActionId::Weather(0x614A_1F91)) },
    Item { label: "CLEAR SKIES", kind: Kind::Action(ActionId::Weather(0x36A8_3D84)) },
    Item { label: "CLOUDY", kind: Kind::Action(ActionId::Weather(0x30FD_AF5C)) },
    Item { label: "OVERCAST", kind: Kind::Action(ActionId::Weather(0xBB89_8D2D)) },
    Item { label: "VERY OVERCAST", kind: Kind::Action(ActionId::Weather(0x19D4_F1D9)) },
    Item { label: "HAZY", kind: Kind::Action(ActionId::Weather(0x5974_E8E5)) },
    Item { label: "FOG", kind: Kind::Action(ActionId::Weather(0xD61B_DE01)) },
    Item { label: "DRIZZLE", kind: Kind::Action(ActionId::Weather(0x995C_7F44)) },
    Item { label: "SHOWERS", kind: Kind::Action(ActionId::Weather(0xE726_79D5)) },
    Item { label: "RAIN", kind: Kind::Action(ActionId::Weather(0x54A6_9840)) },
    Item { label: "THUNDER", kind: Kind::Action(ActionId::Weather(0xB677_829F)) },
    Item { label: "STORM", kind: Kind::Action(ActionId::Weather(0x7C1C_4A13)) },
    Item { label: "HURRICANE", kind: Kind::Action(ActionId::Weather(0x320D_0951)) },
    Item { label: "SANDSTORM", kind: Kind::Action(ActionId::Weather(0xB17F_6111)) },
    // Kerosene 0.10.1's list (10/12): the joaat of its names, which its author checked in game on 1.0.2.1.
    Item { label: "HIGH PRESSURE", kind: Kind::Action(ActionId::Weather(0x631A_746F)) }, // am_highpressure
    Item { label: "HIGH PRESSURE, COOL", kind: Kind::Action(ActionId::Weather(0x6014_DE95)) }, // am_highpressure_cool
    Item { label: "CLEAR", kind: Kind::Action(ActionId::Weather(0xCF3A_0F21)) }, // am_clear
    Item { label: "CLEAR, COOL", kind: Kind::Action(ActionId::Weather(0x8063_D721)) }, // am_clear_cool
    Item { label: "BRIGHT SUN", kind: Kind::Action(ActionId::Weather(0x57F5_3C65)) }, // am_sunny
    Item { label: "SCATTERED CLOUDS", kind: Kind::Action(ActionId::Weather(0x4C62_4F34)) }, // am_scattered_clouds
    Item { label: "CLOUDS", kind: Kind::Action(ActionId::Weather(0x7447_68B7)) }, // am_clouds
    Item { label: "MIXED CLOUDS", kind: Kind::Action(ActionId::Weather(0xE606_165B)) }, // am_mixed
    Item { label: "HEAVY MIXED CLOUDS", kind: Kind::Action(ActionId::Weather(0xA3B4_9346)) }, // am_mixed_heavy
    Item { label: "LIGHT OVERCAST", kind: Kind::Action(ActionId::Weather(0xCD48_9A71)) }, // am_overcast_light
    Item { label: "BRIGHT OVERCAST", kind: Kind::Action(ActionId::Weather(0xBCA2_F75C)) }, // am_overcast_bright
    Item { label: "DARK OVERCAST", kind: Kind::Action(ActionId::Weather(0x5EBC_0DF0)) }, // am_overcast
    Item { label: "HAZE", kind: Kind::Action(ActionId::Weather(0x1FE6_D881)) }, // am_haze
    Item { label: "HAZE, COOL", kind: Kind::Action(ActionId::Weather(0x379A_9462)) }, // am_haze_cool
    Item { label: "VERY HAZY", kind: Kind::Action(ActionId::Weather(0x5299_CDA2)) }, // am_veryhaze
    Item { label: "MISTY", kind: Kind::Action(ActionId::Weather(0x600E_B461)) }, // am_misty
    Item { label: "PATCHY MIST", kind: Kind::Action(ActionId::Weather(0x9B48_E592)) }, // am_patchymist
    Item { label: "FOG (2)", kind: Kind::Action(ActionId::Weather(0x9033_FF87)) }, // am_fog
    Item { label: "THICK FOG", kind: Kind::Action(ActionId::Weather(0x6563_BA05)) }, // am_veryfoggy
    Item { label: "SEA FOG", kind: Kind::Action(ActionId::Weather(0xAEB5_CE91)) }, // am_seafog
    Item { label: "DRIZZLE (2)", kind: Kind::Action(ActionId::Weather(0x1A53_7E25)) }, // am_drizzle
    Item { label: "SHOWER", kind: Kind::Action(ActionId::Weather(0x45FE_30AC)) }, // am_shower
    Item { label: "HEAVY SHOWERS", kind: Kind::Action(ActionId::Weather(0x4C70_F697)) }, // am_heavyshowera
    Item { label: "HEAVY SHOWERS 2", kind: Kind::Action(ActionId::Weather(0x5F16_1BE1)) }, // am_heavyshowerb
    Item { label: "RAIN (2)", kind: Kind::Action(ActionId::Weather(0x2F55_E2BE)) }, // am_rain
    Item { label: "HEAVY RAIN", kind: Kind::Action(ActionId::Weather(0xC989_B7CA)) }, // am_heavyrain
    Item { label: "STORMY", kind: Kind::Action(ActionId::Weather(0xF54C_62EE)) }, // am_convection
    Item { label: "THUNDER (2)", kind: Kind::Action(ActionId::Weather(0x6557_9A43)) }, // am_thunder
    Item { label: "THUNDER AND LIGHTNING", kind: Kind::Action(ActionId::Weather(0xD321_9601)) }, // am_thunder_lightning
    Item { label: "THUNDERSTORM", kind: Kind::Action(ActionId::Weather(0xFA4D_667F)) }, // am_thunder_storm
    Item { label: "TROPICAL STORM", kind: Kind::Action(ActionId::Weather(0x0669_5AA4)) }, // am_tropical_storm
    Item { label: "HURRICANE (2)", kind: Kind::Action(ActionId::Weather(0x0365_3F47)) }, // am_hurricane
];

/// The Americas menu's Fun page: what our natives can do of it (explosions, meteors, the black hole, the clone and
/// clearing the area use its own addresses in the PS5 game).
const FUN_ITEMS: &[Item] = &[
    Item { label: "SPIN THE CAR", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Spin)) },
    Item { label: "UP 50 M (PARACHUTE !)", kind: Kind::Action(ActionId::Up) },
    Item { label: "EXPLOSION AHEAD (20 M)", kind: Kind::Action(ActionId::Fun(FunAction::Explosion)) },
    Item { label: "EXPLOSIVE BULLETS", kind: Kind::Toggle(ToggleId::Feature(Feature::ExplosiveBullets)) },
    Item { label: "  EXPLOSION SIZE (X2 NORMAL)", kind: Kind::Setting(SettingId::Multiplier(3)) },
    Item { label: "INCENDIARY BULLETS", kind: Kind::Toggle(ToggleId::Feature(Feature::FireBullets)) },
    // The last vehicle of the VEHICLE SPAWNER, else the title's cheat motorbike; one shot about every second.
    Item { label: "VEHICLE GUN", kind: Kind::Toggle(ToggleId::Feature(Feature::VehicleGun)) },
    Item { label: "METEOR SHOWER", kind: Kind::Action(ActionId::Fun(FunAction::Meteors)) },
    Item { label: "SLOW MOTION", kind: Kind::Toggle(ToggleId::Feature(Feature::SlowMotion)) },
    Item { label: "CLEAR NEARBY PEDESTRIANS", kind: Kind::Action(ActionId::Fun(FunAction::ClearPeds)) },
    todo("CLONE ME", "NOT YET : CRASHES THE GAME (CLONE_PED)"),
    todo("BLACK HOLE, DELETE VEHICLES", WORLD),
];

/// SUKUNA (11/12): the character first; its techniques come under it as they are ported from the San Andreas mod
/// (docs/custom/SUKUNA_PORTAGE.md).
const SUKUNA_ITEMS: &[Item] = &[
    Item { label: "SKIN SUKUNA", kind: Kind::Toggle(ToggleId::Feature(Feature::SukunaSkin)) },
    Item { label: "  SUKUNA LOOK", kind: Kind::Setting(SettingId::SukunaLook) },
    page("  KEYS", PageId::Keys(crate::keys::SUKUNA_AT)),
    Item { label: "", kind: Kind::Info(InfoId::GojoColumns) },
    Item { label: "DISMANTLE\tW\tRB+X", kind: Kind::Action(ActionId::Fun(FunAction::SukunaDismantle)) },
    Item { label: "DISMANTLE, WIDE\tCTRL+W\tLB+RB+X", kind: Kind::Action(ActionId::Fun(FunAction::SukunaDismantleMax)) },
    Item { label: "CLEAVE\tX\tRB+B", kind: Kind::Action(ActionId::Fun(FunAction::SukunaCleave)) },
    Item { label: "DASH CLEAVE\tSHIFT+W\tRB+LEFT", kind: Kind::Action(ActionId::Fun(FunAction::SukunaDashCleave)) },
    Item { label: "GROUND STOMP\tSHIFT+X\tRB+RIGHT", kind: Kind::Action(ActionId::Fun(FunAction::SukunaStomp)) },
    Item { label: "GROUND SLAM\tCTRL+X\tLB+RB+B", kind: Kind::Action(ActionId::Fun(FunAction::SukunaSlam)) },
    Item { label: "OPEN (FUGA)\tC\tRB+Y", kind: Kind::Action(ActionId::Fun(FunAction::SukunaFuga)) },
    Item { label: "MALEVOLENT SHRINE\tSHIFT+C\tLB+RB+Y", kind: Kind::Action(ActionId::Fun(FunAction::SukunaDomain)) },
    Item { label: "SHRINE, OPEN\tCTRL+C\tLB+RB+UP", kind: Kind::Action(ActionId::Fun(FunAction::SukunaShrine)) },
    Item { label: "TELEPORT\tV\tRB+UP", kind: Kind::Action(ActionId::Fun(FunAction::SukunaTeleport)) },
    Item { label: "LAUGH\tSHIFT+V\tRB+DOWN", kind: Kind::Action(ActionId::Fun(FunAction::SukunaLaugh)) },
    Item { label: "COMBO\tCTRL+SHIFT+V\tRB+A", kind: Kind::Action(ActionId::Fun(FunAction::SukunaCombo)) },
    Item { label: "DISMANTLE (CURSED CLASH)\tCTRL+V\tLB+RB+A", kind: Kind::Action(ActionId::Fun(FunAction::SukunaDismantleCc)) },
    Item { label: "DASH (CURSED CLASH)\tCTRL+SHIFT+X\tL2+RB", kind: Kind::Action(ActionId::Fun(FunAction::SukunaDashCc)) },
    Item { label: "MAHORAGA (BUGGY)\tCTRL+SHIFT+W\tLB+RB+LEFT", kind: Kind::Action(ActionId::Fun(FunAction::SukunaMahoraga)) },
    Item { label: "WHEEL\tCTRL+SHIFT+C\tLB+RB+RIGHT", kind: Kind::Action(ActionId::Fun(FunAction::SukunaWheel)) },
    Item { label: "GOD MODE", kind: Kind::Toggle(ToggleId::GodMode) },
    Item { label: "NO RAGDOLL", kind: Kind::Toggle(ToggleId::Feature(Feature::NoRagdoll)) },
    Item { label: "RESET ALL", kind: Kind::Action(ActionId::ResetAll) },
];

/// The pad and the techniques' panel: the trigger's layer, what is shown of it (docs/custom/GOKU_COMMANDES.md).
const GOKU_CONTROLS: &[Item] = &[
    Item { label: "PAD LAYOUT", kind: Kind::Setting(SettingId::Controls(0)) },
    Item { label: "TECHNIQUES PANEL", kind: Kind::Setting(SettingId::Controls(2)) },
    Item { label: "HOLD L2 MESSAGE", kind: Kind::Setting(SettingId::Controls(6)) },
    Item { label: "BUTTON SIGNS", kind: Kind::Setting(SettingId::Controls(1)) },
];

/// What asks for what, as it is now; a line picked does it.
const COMMAND_ITEMS: &[Item] = &[
    info(InfoId::GojoColumns),
    info(InfoId::Command(0)),
    info(InfoId::Command(1)),
    info(InfoId::Command(2)),
    info(InfoId::Command(3)),
    info(InfoId::Command(4)),
    info(InfoId::GokuRecharge),
    Item { label: "KI BLAST\tW\tRB+X", kind: Kind::Action(ActionId::Fun(FunAction::GokuKiBlast)) },
    Item { label: "COMBO\tCTRL+V\tRB+A", kind: Kind::Action(ActionId::Fun(FunAction::GokuCombo)) },
    Item { label: "DASH / DODGE\tN\tL2+CROSS", kind: Kind::Action(ActionId::Fun(FunAction::GokuDash)) },
    info(InfoId::Guard),
    info(InfoId::Grab),
    info(InfoId::Lock),
    info(InfoId::LockNext),
    Item { label: "TRANSFORM\tSHIFT+C\tL2+UP", kind: Kind::Action(ActionId::Fun(FunAction::GokuTransform)) },
    Item { label: "POWER DOWN\tCTRL+C\tL2+DOWN", kind: Kind::Action(ActionId::Fun(FunAction::GokuPowerDown)) },
    Item { label: "TELEPORT\tCTRL+SHIFT+V\tL2+LEFT", kind: Kind::Action(ActionId::Fun(FunAction::GokuBlink)) },
    Item { label: "TRANSMISSION\tV\tRB+UP", kind: Kind::Action(ActionId::Fun(FunAction::GokuTeleport)) },
    Item { label: "FLIGHT\tSHIFT+V\tRB+DOWN", kind: Kind::Action(ActionId::Fun(FunAction::GokuFlight)) },
    info(InfoId::FastFlight),
];

/// CUSTOM BATTLE (12/12, docs/custom/BOSS_BATTLES.md): GOKU against another fighter, or the training with it.
const BATTLE_ITEMS: &[Item] = &[
    Item { label: "BATTLE", kind: Kind::Toggle(ToggleId::Battle) },
    Item { label: "OPPONENT", kind: Kind::Setting(SettingId::Battle(7)) },
    Item { label: "ITS FORM", kind: Kind::Setting(SettingId::Battle(8)) },
    Item { label: "ITS FIGHTING", kind: Kind::Setting(SettingId::Battle(1)) },
    Item { label: "DIFFICULTY", kind: Kind::Setting(SettingId::Battle(2)) },
    Item { label: "IT TRANSFORMS", kind: Kind::Setting(SettingId::Battle(6)) },
    Item { label: "ITS LIFE", kind: Kind::Setting(SettingId::Battle(3)) },
    Item { label: "ENDLESS LIFE", kind: Kind::Setting(SettingId::Battle(4)) },
    Item { label: "ITS KI UNLIMITED", kind: Kind::Setting(SettingId::Battle(5)) },
    Item { label: "RESET LIFE, KI AND PLACES", kind: Kind::Action(ActionId::BattleReset) },
];

/// GOJO SATORU (04/12): the look needs our models on at launch (LARP_MOD_MODELS=1, LARP_MOD_MODEL=gojo.vmdl);
/// the techniques work without it. Keys while SKIN GOJO is on ([`crate::keys`]; pad: RB with the face buttons
/// and the D-pad, LB + RB the stronger ones, [`crate::gojo_pad_layout`]). All the powers of the GTA V Gojo mod's video
/// (04/12). A label `NAME\tKEY\tPAD` is shown in columns under the GOJO_COLUMNS heading (11/12, the player).
const GOJO_ITEMS: &[Item] = &[
    Item { label: "SKIN GOJO", kind: Kind::Toggle(ToggleId::Feature(Feature::GojoSkin)) },
    Item { label: "  GOJO LOOK", kind: Kind::Setting(SettingId::GojoLook) },
    page("  KEYS", PageId::Keys(crate::keys::GOJO_AT)),
    Item { label: "", kind: Kind::Info(InfoId::GojoColumns) },
    Item { label: "BLUE\tW\tRB+X", kind: Kind::Action(ActionId::Fun(FunAction::GojoBlue)) },
    Item { label: "QUICK BLUE\tSHIFT+W\tRB+LEFT", kind: Kind::Action(ActionId::Fun(FunAction::GojoBlueBlast)) },
    Item { label: "MAX BLUE\tCTRL+W\tLB+RB+X", kind: Kind::Action(ActionId::Fun(FunAction::GojoBlueMax)) },
    Item { label: "RED\tX\tRB+B", kind: Kind::Action(ActionId::Fun(FunAction::GojoRed)) },
    Item { label: "RED PISTOL\tSHIFT+X\tRB+RIGHT", kind: Kind::Action(ActionId::Fun(FunAction::GojoRedPistol)) },
    Item { label: "RED SMASH\tCTRL+X\tLB+RB+RIGHT", kind: Kind::Action(ActionId::Fun(FunAction::GojoRedSmash)) },
    Item { label: "MAX RED\tCTRL+SHIFT+X\tLB+RB+B", kind: Kind::Action(ActionId::Fun(FunAction::GojoRedMax)) },
    Item { label: "HOLLOW PURPLE\tC\tRB+Y", kind: Kind::Action(ActionId::Fun(FunAction::GojoPurple)) },
    Item { label: "DOMAIN EXPANSION\tSHIFT+C\tLB+RB+Y", kind: Kind::Action(ActionId::Fun(FunAction::GojoDomain)) },
    Item { label: "0.2-SECOND DOMAIN\tCTRL+C\tLB+RB+UP", kind: Kind::Action(ActionId::Fun(FunAction::GojoDomainFlash)) },
    Item { label: "TELEPORT\tV\tRB+UP", kind: Kind::Action(ActionId::Fun(FunAction::GojoTeleport)) },
    Item { label: "TAUNT\tSHIFT+V\tRB+DOWN", kind: Kind::Action(ActionId::Fun(FunAction::GojoTaunt)) },
    Item { label: "TAKE-DOWN\tCTRL+V\tRB+A", kind: Kind::Action(ActionId::Fun(FunAction::GojoTakedown)) },
    Item { label: "INFINITY\tF2", kind: Kind::Toggle(ToggleId::Feature(Feature::GojoInfinity)) },
    Item { label: "WALK ON WATER\tSHIFT+F2", kind: Kind::Toggle(ToggleId::Feature(Feature::GojoWaterWalk)) },
    Item { label: "GOD MODE", kind: Kind::Toggle(ToggleId::GodMode) },
    Item { label: "NO RAGDOLL", kind: Kind::Toggle(ToggleId::Feature(Feature::NoRagdoll)) },
    Item { label: "RESET ALL", kind: Kind::Action(ActionId::ResetAll) },
];

const FAVOURITE_ITEMS: &[Item] = &[info(InfoId::NoFavourite)];

const SETTINGS_ITEMS: &[Item] = &[
    page("SOUND AND VOICES", PageId::GokuVolumes),
    page("COMMANDS", PageId::Commands),
    page("KEYS OF THE FIGHTERS", PageId::Keys(crate::keys::GOKU_AT)),
    page("KEYS OF GOJO", PageId::Keys(crate::keys::GOJO_AT)),
    page("KEYS OF SUKUNA", PageId::Keys(crate::keys::SUKUNA_AT)),
    page("PAD LAYOUT AND PANEL", PageId::GokuControls),
    Item { label: "MENU SIZE", kind: Kind::Setting(SettingId::Scale) },
    Item { label: "MENU POSITION", kind: Kind::Setting(SettingId::Anchor) },
];

const DIAGNOSTICS_ITEMS: &[Item] = &[
    info(InfoId::Version),
    info(InfoId::Status),
    info(InfoId::Config),
    info(InfoId::Keys),
    info(InfoId::Pad),
];

/// How loud each family of GOKU's sounds is, the first over all the others (`prefs::FAMILIES`).
const GOKU_VOLUME_ITEMS: &[Item] = &{
    const fn volume(i: u8) -> Item {
        Item { label: crate::prefs::FAMILIES[i as usize].1, kind: Kind::Setting(SettingId::GokuVolume(i)) }
    }
    [Item { label: "VOICES AND SOUNDS", kind: Kind::Setting(SettingId::GokuVoices) }, volume(0), volume(1), volume(2), volume(3), volume(4), volume(5), volume(6), volume(7), volume(8), volume(9)]
};

pub(crate) fn items(page: PageId) -> &'static [Item] {
    match page {
        PageId::Main => MAIN,
        PageId::Characters => CHARACTER_ITEMS,
        PageId::Transformations => &[],
        PageId::Gameplay => GAMEPLAY_ITEMS,
        PageId::Appearance => APPEARANCE_ITEMS,
        PageId::Commands => COMMAND_ITEMS,
        PageId::About => ABOUT_ITEMS,
        PageId::Advanced => ADVANCED_ITEMS,
        PageId::Extras => EXTRA_ITEMS,
        PageId::Player => PLAYER_ITEMS,
        PageId::Vehicles => VEHICLE_ITEMS,
        PageId::Spawner => SPAWNER_ITEMS,
        PageId::Category(_) | PageId::Keys(_) => &[],
        PageId::Weapons => WEAPON_ITEMS,
        PageId::Collections | PageId::Equip | PageId::Outfits | PageId::Give | PageId::Drop | PageId::DropKind(_) | PageId::Places(_) | PageId::PlaceGroup(_) | PageId::Wardrobe | PageId::WardrobeOf(_) | PageId::WardrobeCat(..) | PageId::WardrobeKind(..) | PageId::SavedOutfits | PageId::Bodyguards | PageId::BodyguardGroup(_) | PageId::PlayerModels | PageId::PlayerModelGroup(_) => &[],
        PageId::Fun => FUN_ITEMS,
        PageId::Gojo => GOJO_ITEMS,
        PageId::Sukuna => SUKUNA_ITEMS,
        PageId::Battle => BATTLE_ITEMS,
        PageId::GokuVolumes => GOKU_VOLUME_ITEMS,
        PageId::GokuControls => GOKU_CONTROLS,
        PageId::Teleport => TELEPORT_ITEMS,
        PageId::World => WORLD_ITEMS,
        PageId::Weather => WEATHER_ITEMS,
        PageId::Favourites => FAVOURITE_ITEMS,
        PageId::Settings => SETTINGS_ITEMS,
        PageId::Diagnostics => DIAGNOSTICS_ITEMS,
    }
}

pub(crate) fn title(page: PageId) -> &'static str {
    match page {
        PageId::Main => crate::chosen::title().unwrap_or("MENU"),
        PageId::Player => "PLAYER",
        PageId::Vehicles => "VEHICLES",
        PageId::Spawner => "VEHICLE SPAWNER",
        PageId::Category(i) => crate::catalogue::Category::from_index(i).label(),
        PageId::Weapons => "WEAPONS",
        PageId::Collections => "WEAPON SETS",
        PageId::Equip => "EQUIP A WEAPON",
        PageId::Outfits => "OUTFITS",
        PageId::Wardrobe => "WARDROBE",
        PageId::SavedOutfits => "MY OUTFITS",
        PageId::Bodyguards => "BODYGUARDS",
        PageId::BodyguardGroup(_) => "BODYGUARDS",
        PageId::PlayerModels | PageId::PlayerModelGroup(_) => "CHANGE CHARACTER",
        PageId::WardrobeOf(who) => crate::garments::CHARACTERS.get(who as usize).copied().unwrap_or("WARDROBE"),
        PageId::WardrobeCat(_, c) => crate::garments::CATEGORIES.get(c as usize).map_or("WARDROBE", |(_, l)| *l),
        PageId::WardrobeKind(_, c, u16::MAX) => crate::garments::CATEGORIES.get(c as usize).map_or("WARDROBE", |(_, l)| *l),
        PageId::WardrobeKind(who, c, k) => crate::garments::kinds(who, c).get(k as usize).map_or("WARDROBE", |(l, _)| *l),
        PageId::Give => "GIVE A WEAPON",
        PageId::Drop => "DROP A WEAPON AHEAD",
        PageId::DropKind(k) => crate::weapons::KINDS.get(k as usize).map_or("WEAPONS", |(_, l)| *l),
        PageId::Places(0) => "PLACES",
        PageId::Places(_) => "SECRETS AND COLLECTIBLES",
        PageId::PlaceGroup(i) => crate::places::groups().get(i as usize).map_or("PLACES", |g| g.label.as_str()),
        PageId::Fun => "FUN",
        PageId::Gojo => "GOJO SATORU",
        PageId::Sukuna => "SUKUNA",
        PageId::Keys(_) if crate::chosen::who().is_some() => "KEYS",
        PageId::Keys(who) => ["KEYS OF GOJO", "KEYS OF SUKUNA", "KEYS OF THE FIGHTERS"].get(who as usize).copied().unwrap_or("KEYS"),
        PageId::Characters => "CHARACTERS",
        PageId::Transformations => "TRANSFORMATIONS",
        PageId::Gameplay => "GAMEPLAY",
        PageId::Appearance => "APPEARANCE",
        PageId::Commands => "COMMANDS",
        PageId::About => "ABOUT",
        PageId::Advanced => "ADVANCED",
        PageId::Extras => "FREE TECHNIQUES",
        PageId::Battle => "CUSTOM BATTLE",
        PageId::GokuVolumes => "SOUND AND VOICES",
        PageId::GokuControls => "PAD LAYOUT AND PANEL",
        PageId::Teleport => "TELEPORT",
        PageId::World => "WORLD",
        PageId::Weather => "WEATHER",
        PageId::Favourites => "FAVORITES",
        PageId::Settings => "SETTINGS",
        PageId::Diagnostics => "DIAGNOSTICS",
    }
}

/// A line of a page as shown: a page's own line, or one made from the running game's catalogue.
#[derive(Debug)]
pub(crate) struct Row {
    pub(crate) label: String,
    pub(crate) kind: Kind,
}

/// A line's label, with the key its power has now in its middle column (`NAME\tKEY\tPAD`).
fn with_key(page: PageId, item: &Item) -> String {
    use crate::keys::{GOJO_AT, GOKU_AT, Power, SUKUNA_AT};
    let power = match item.kind {
        Kind::Action(ActionId::Fun(FunAction::GokuDash)) => Power::Held(8),
        Kind::Action(ActionId::Fun(f)) => Power::Fun(f),
        Kind::Toggle(ToggleId::Feature(f)) => Power::Switch(f),
        _ => return item.label.to_owned(),
    };
    let mut parts = item.label.splitn(3, '\t');
    let (name, first, pad) = (parts.next().unwrap_or(""), parts.next(), parts.next());
    let who = match page {
        PageId::Sukuna => SUKUNA_AT,
        PageId::Commands | PageId::Extras => GOKU_AT,
        _ => GOJO_AT,
    };
    match first.and_then(|_| crate::keys::said_of(who, power)) {
        Some(key) => format!("{name}\t{key}\t{}", pad.unwrap_or("")),
        None => item.label.to_owned(),
    }
}

/// The lines of a page: its own, and on the spawner page the catalogue's categories (or that it is being read), on
/// a category page its vehicles by name.
pub(crate) fn rows(page: PageId) -> Vec<Row> {
    let his = crate::chosen::who();
    let own = items(page).iter().filter(|i| his.is_none_or(|f| crate::chosen::concerns(f, page, i.kind))).map(|i| Row { label: with_key(page, i), kind: i.kind });
    match page {
        PageId::Main if let Some(f) = his => crate::chosen::main(f),
        PageId::Keys(who) => {
            let mut rows = vec![Row { label: String::new(), kind: Kind::Info(InfoId::KeyHelp) }, Row { label: String::new(), kind: Kind::Info(InfoId::KeyColumns) }];
            rows.extend(crate::keys::lines(who).iter().enumerate().map(|(i, l)| Row { label: format!("{}\t{}", l.label, crate::keys::said(who, i)), kind: Kind::Action(ActionId::Key(who, i as u8)) }));
            rows.push(Row { label: "DEFAULT KEYS".into(), kind: Kind::Action(ActionId::FirstKeys(who)) });
            rows
        }
        PageId::Main => own.filter(|r| r.kind != Kind::Page(PageId::Advanced) || ADVANCED.load(std::sync::atomic::Ordering::Relaxed)).collect(),
        // The whole menu: those whose files are there, and those not ready yet in the development install alone.
        PageId::Characters if his.is_none() => own
            .filter(|r| match r.kind {
                Kind::Toggle(ToggleId::Fighter(i)) => crate::fighters::FIGHTERS.get(i as usize).is_some_and(|f| f.there() && (!f.draft || crate::characters::drafts())),
                _ => true,
            })
            .collect(),
        PageId::Advanced => own.chain(TRAINER.iter().filter(|_| full_menu()).map(|i| Row { label: i.label.to_owned(), kind: i.kind })).collect(),
        PageId::Transformations => {
            // His forms by name, the one he has marked: taken at once. Then the two commands, with their scenes.
            let his = his.filter(|f| f.skin.is_none()).unwrap_or_else(|| crate::fighters::of(crate::features::goku_form()));
            if his.costumes() {
                // He turns into nothing: his looks are clothes (the player, 13/12).
                return vec![Row { label: format!("{} DOES NOT TRANSFORM", his.name), kind: Kind::Unavailable("HIS OUTFITS ARE UNDER APPEARANCE") }, Row { label: "HIS OUTFITS".into(), kind: Kind::Page(PageId::Appearance) }];
            }
            let forms = his.range().map(|i| Row {
                label: crate::fighters::form(i).name.to_owned(),
                kind: if cfg!(test) || crate::features::form_there(i) { Kind::Toggle(ToggleId::Form(i as u8)) } else { Kind::Unavailable("MODEL NOT FOUND") },
            });
            let asked = [("TRANSFORM (WITH ITS SCENE)", FunAction::GokuTransform), ("POWER DOWN", FunAction::GokuPowerDown)];
            forms.chain(asked.map(|(label, f)| Row { label: label.to_owned(), kind: Kind::Action(ActionId::Fun(f)) })).collect()
        }
        // The clothes of who has several, first; then what everyone has.
        PageId::Appearance => {
            let his = his.filter(|f| f.skin.is_none()).unwrap_or_else(|| crate::fighters::of(crate::features::goku_form()));
            let worn = his.range().filter(|_| his.costumes()).map(|i| Row {
                label: if crate::chosen::who().is_some() { crate::fighters::form(i).name.to_owned() } else { format!("{} : {}", his.name, crate::fighters::form(i).name) },
                kind: if cfg!(test) || crate::features::form_there(i) { Kind::Toggle(ToggleId::Form(i as u8)) } else { Kind::Unavailable("MODEL NOT FOUND") },
            });
            worn.chain(own).collect()
        }
        // What another fighter has not of GOKU's own techniques is not offered.
        PageId::Commands | PageId::Extras => own.filter(|r| !matches!(r.kind, Kind::Action(ActionId::Fun(f)) if !crate::features::his(f))).collect(),
        PageId::Spawner => {
            let mut rows = vec![Row { label: String::new(), kind: Kind::Info(InfoId::Spawn) }];
            let categories = crate::catalogue::categories();
            if categories.is_empty() {
                rows.push(Row { label: String::new(), kind: Kind::Info(InfoId::Catalogue) });
            }
            for (c, n) in categories {
                rows.push(Row { label: format!("{} ({n})", c.label()), kind: Kind::Page(PageId::Category(c.index())) });
            }
            rows.extend(own);
            rows
        }
        PageId::Collections => {
            let list = crate::weapons::collections();
            let mut rows = vec![Row { label: String::new(), kind: Kind::Info(if list.is_empty() { InfoId::Weapons } else { InfoId::Collections }) }];
            rows.extend(list.iter().map(|e| Row { label: e.label.clone(), kind: Kind::Action(ActionId::GiveCollection(e.hash)) }));
            rows
        }
        PageId::Equip => {
            let list = crate::weapons::weapons();
            if list.is_empty() {
                return vec![Row { label: String::new(), kind: Kind::Info(InfoId::Weapons) }];
            }
            list.iter().map(|e| Row { label: e.label.clone(), kind: Kind::Action(ActionId::Equip(e.hash)) }).collect()
        }
        PageId::Give => {
            let list = crate::weapons::weapons();
            if list.is_empty() {
                return vec![Row { label: String::new(), kind: Kind::Info(InfoId::Weapons) }];
            }
            // A given weapon takes the place of the one of its kind the character carries, which goes to the car's
            // trunk (owner 0xC0000001: the player found the weapons there); a full trunk (some 16 weapons) takes no more
            // gives. Every weapon at once filled it (session 2026-11-29_23-18-12_auto): not offered.
            let mut rows = vec![Row { label: "ALL WEAPONS".into(), kind: Kind::Unavailable("CAR TRUNK IS LIMITED : ONE BY ONE") }];
            rows.extend(list.iter().filter(|e| e.give != 0).map(|e| Row { label: e.label.clone(), kind: Kind::Action(ActionId::Give(e.give)) }));
            rows
        }
        PageId::Drop => {
            // The title's weapon pickups (825, read in session 2026-11-30_00-27-49_auto): picked up by walking over
            // them, the title's own way (its places, its swap), so no trunk in between.
            // By category first, as Leonida's weapon page.
            let list: Vec<_> = crate::weapons::weapons().iter().filter(|e| e.pickup != 0).collect();
            if list.is_empty() {
                return vec![Row { label: String::new(), kind: Kind::Info(InfoId::Weapons) }];
            }
            crate::weapons::KINDS
                .iter()
                .enumerate()
                .filter_map(|(k, (_, label))| {
                    let n = list.iter().filter(|e| e.kind as usize == k).count();
                    (n != 0).then(|| Row { label: format!("{label} ({n})"), kind: Kind::Page(PageId::DropKind(k as u8)) })
                })
                .collect()
        }
        PageId::DropKind(k) => {
            crate::weapons::weapons().iter().filter(|e| e.pickup != 0 && e.kind == k).map(|e| Row { label: e.label.clone(), kind: Kind::Action(ActionId::Drop(e.pickup)) }).collect()
        }
        PageId::Places(k) => {
            let kind = if k == 0 { crate::places::PlaceKind::Place } else { crate::places::PlaceKind::Secret };
            let rows: Vec<Row> = crate::places::groups()
                .iter()
                .enumerate()
                .filter(|(_, g)| g.kind == kind)
                .map(|(i, g)| Row { label: format!("{} ({})", g.label, g.places.len()), kind: Kind::Page(PageId::PlaceGroup(i as u16)) })
                .collect();
            if rows.is_empty() {
                return vec![Row { label: String::new(), kind: Kind::Unavailable("NO PLACES FILE (LARP_MOD_MENU_PLACES)") }];
            }
            rows
        }
        PageId::PlaceGroup(i) => crate::places::groups()
            .get(i as usize)
            .map(|g| g.places.iter().enumerate().map(|(j, p)| Row { label: p.label.clone(), kind: Kind::Action(ActionId::Teleport(i, j as u16)) }).collect())
            .unwrap_or_default(),
        PageId::PlayerModels => {
            // The game's own models (read once from its catalogue); Jason first, to come back.
            let mut rows = vec![Row { label: "BACK TO JASON".into(), kind: Kind::Action(ActionId::PlayerModel(crate::peds::JASON_MODEL)) }];
            if !crate::peds::ready() {
                crate::peds::ask();
                rows.push(Row { label: String::new(), kind: Kind::Unavailable("READING GAME MODELS (REOPEN THE PAGE)") });
                return rows;
            }
            rows.extend(crate::peds::groups().into_iter().enumerate().map(|(i, (g, n))| Row { label: format!("{g} ({n})"), kind: Kind::Page(PageId::PlayerModelGroup(i as u16)) }));
            rows
        }
        PageId::PlayerModelGroup(i) => crate::peds::of(i as usize).into_iter().map(|p| Row { label: p.name, kind: Kind::Action(ActionId::PlayerModel(p.model)) }).collect(),
        PageId::Wardrobe => {
            // Worn temporarily: a temporary outfit put on by the title's own functions, the character's saved outfit
            // and inventory left alone (docs/custom/MOD_MENU_WARDROBE.md). Each character their own pieces: Jason the
            // men's (mr1), Lucia the women's (fr1); Lucia is dressed when she is played or near.
            if crate::garments::garments().is_empty() {
                return vec![Row { label: String::new(), kind: Kind::Unavailable("NO GARMENTS FILE (LARP_MOD_MENU_GARMENTS)") }];
            }
            let mut rows: Vec<Row> = crate::garments::CHARACTERS
                .iter()
                .enumerate()
                .filter_map(|(who, name)| {
                    let n = crate::garments::of(who as u8).count();
                    (n != 0).then(|| Row { label: format!("{name} ({n})"), kind: Kind::Page(PageId::WardrobeOf(who as u8)) })
                })
                .collect();
            rows.push(Row { label: format!("MY OUTFITS ({})", crate::outfits::list().len()), kind: Kind::Page(PageId::SavedOutfits) });
            rows.push(Row { label: "SAVE THE LAST OUTFIT".into(), kind: Kind::Action(ActionId::KeepOutfit) });
            rows
        }
        PageId::WardrobeOf(who) => {
            // Their pieces (*) first in each category.
            let mut rows: Vec<Row> = crate::garments::CATEGORIES
                .iter()
                .enumerate()
                .filter_map(|(c, (_, label))| {
                    let n = crate::garments::of(who).filter(|g| g.category as usize == c).count();
                    (n != 0).then(|| Row { label: format!("{label} ({n})"), kind: Kind::Page(PageId::WardrobeCat(who, c as u8)) })
                })
                .collect();
            rows.push(Row { label: "OWN OUTFIT".into(), kind: Kind::Action(ActionId::LookReset(who)) });
            rows
        }
        PageId::Bodyguards => {
            // The game's own models, spawned beside the character, in its group (they follow and fight for it).
            // A model of the list made beside the character (5 at most); RECRUTER left out (the player, 01/12; `recruit`
            // stays for tests).
            let mut rows = vec![
                Row { label: "GUARDS WEAPON".into(), kind: Kind::Setting(SettingId::GuardWeapon) },
                Row { label: "FOLLOW".into(), kind: Kind::Action(ActionId::GuardOrder(1)) },
                Row { label: "WAIT HERE".into(), kind: Kind::Action(ActionId::GuardOrder(2)) },
                Row { label: "DISMISS THE NEAREST".into(), kind: Kind::Action(ActionId::GuardOrder(3)) },
                Row { label: "DISMISS THE LAST ONE".into(), kind: Kind::Action(ActionId::GuardOrder(4)) },
                Row { label: "COPY LUCIA BEHAVIOUR".into(), kind: Kind::Action(ActionId::GuardOrder(5)) },
                Row { label: "DISMISS ALL BODYGUARDS".into(), kind: Kind::Action(ActionId::GuardsAway) },
            ];
            if !crate::peds::ready() {
                rows.push(Row { label: String::new(), kind: Kind::Unavailable("NO PEDESTRIAN LIST (PEDS.TSV)") });
                return rows;
            }
            rows.extend(crate::peds::groups().into_iter().enumerate().map(|(i, (g, n))| Row { label: format!("{g} ({n})"), kind: Kind::Page(PageId::BodyguardGroup(i as u16)) }));
            rows
        }
        PageId::BodyguardGroup(i) => crate::peds::of(i as usize).into_iter().map(|p| Row { label: p.name, kind: Kind::Action(ActionId::Bodyguard(p.model)) }).collect(),
        PageId::SavedOutfits => {
            // Kept in the player's file, never in the game's save; put on like a look of the wardrobe.
            let list = crate::outfits::list();
            if list.is_empty() {
                return vec![Row { label: String::new(), kind: Kind::Unavailable("NONE : WARDROBE > SAVE THE LAST OUTFIT") }];
            }
            let mut rows: Vec<Row> = list.iter().enumerate().map(|(i, o)| Row { label: o.name.clone(), kind: Kind::Action(ActionId::WearSaved(i as u16)) }).collect();
            rows.extend(list.iter().enumerate().map(|(i, o)| Row { label: format!("DELETE : {}", o.name), kind: Kind::Action(ActionId::DeleteSaved(i as u16)) }));
            rows
        }
        PageId::WardrobeCat(who, c) => {
            let own = crate::garments::of(who).filter(|g| g.category == c && g.owned).count();
            let label = crate::garments::CATEGORIES.get(c as usize).map_or("", |(_, l)| *l);
            let mut rows = vec![Row { label: format!("TAKE OFF : {label}"), kind: Kind::Action(ActionId::Unwear(who, c)) }];
            if own != 0 {
                rows.push(Row { label: format!("OWN PIECES * ({own})"), kind: Kind::Page(PageId::WardrobeKind(who, c, u16::MAX)) });
            }
            rows.extend(crate::garments::kinds(who, c).into_iter().enumerate().map(|(k, (label, n))| Row { label: format!("{label} ({n})"), kind: Kind::Page(PageId::WardrobeKind(who, c, k as u16)) }));
            rows
        }
        PageId::WardrobeKind(who, c, k) => {
            let kind = crate::garments::kinds(who, c).get(k as usize).map(|(l, _)| *l);
            crate::garments::of(who)
                .filter(|g| g.category == c && if k == u16::MAX { g.owned } else { Some(g.kind.as_str()) == kind })
                .map(|g| {
                    let mut label = if g.owned { format!("{} *", g.label) } else { g.label.clone() };
                    if crate::features::is_worn(g.hash) {
                        label.push_str(" (WORN)");
                    }
                    Row { label, kind: Kind::Action(ActionId::Wear(g.hash)) }
                })
                .collect()
        }
        PageId::Outfits => {
            let list = crate::weapons::outfits();
            if list.is_empty() {
                return vec![Row { label: String::new(), kind: Kind::Info(InfoId::Weapons) }];
            }
            list.iter().map(|e| Row { label: e.label.clone(), kind: Kind::Action(ActionId::Outfit(e.hash)) }).collect()
        }
        PageId::Category(i) => crate::catalogue::of(crate::catalogue::Category::from_index(i))
            .into_iter()
            .map(|v| Row { label: v.name, kind: Kind::Action(ActionId::SpawnModel(v.model)) })
            .collect(),
        _ => own.collect(),
    }
}

/// What the line picked is for, in the menu's last line (a [`crate::COLUMNS`] at most).
pub(crate) fn hint(kind: Kind) -> &'static str {
    use crate::features::Feature as F;
    match kind {
        Kind::Page(p) => match p {
            PageId::Characters => "WHO YOU PLAY",
            PageId::Transformations => "PICK A FORM",
            PageId::Gameplay => "KI, CHARGE, LOCK-ON, FLIGHT, GOD MODE",
            PageId::Battle => "FIGHT OR TRAIN AGAINST ANOTHER FIGHTER",
            PageId::Appearance => "MODELS, AURA, LOOKS",
            PageId::Settings => "SOUND, CONTROLS, PANEL, MENU SIZE",
            PageId::About => "VERSION, HOW TO USE THE MENU",
            PageId::Advanced => "TOOLS NEVER NEEDED TO PLAY",
            PageId::Commands => "EVERY COMMAND, A LINE PICKED DOES IT",
            PageId::Keys(crate::keys::GOKU_AT) if crate::chosen::who().is_none() => "THE SAME KEYS FOR ALL BUT GOJO AND SUKUNA",
            PageId::Keys(_) => "CHOOSE THE KEYS OF THE KEYBOARD",
            PageId::GokuControls => "THE L2 PANEL AND ITS SIGNS",
            PageId::GokuVolumes => "LANGUAGE AND HOW LOUD EACH SOUND IS",
            PageId::Gojo | PageId::Sukuna => "HIS LOOK, HIS TECHNIQUES, HIS KEYS",
            PageId::Extras => "OUTSIDE THE L2 PANEL",
            _ => "",
        },
        Kind::Toggle(t) => match t {
            t if crate::chosen::who().into_iter().chain(crate::chosen::second()).any(|f| f.there() && crate::chosen::toggle(f) == t) => "OFF : THE GAME'S OWN CHARACTER AGAIN",
            ToggleId::Fighter(i) if !crate::fighters::FIGHTERS[i as usize].there() => "HIS FILES ARE NOT INSTALLED",
            ToggleId::Feature(F::GojoSkin) if !crate::characters::there("gojo") => "HIS FILES ARE NOT INSTALLED",
            ToggleId::Feature(F::SukunaSkin) if !crate::characters::there("sukuna") => "HIS FILES ARE NOT INSTALLED",
            ToggleId::Fighter(_) | ToggleId::Feature(F::GojoSkin | F::SukunaSkin) => "ONE CHARACTER AT A TIME, AGAIN : YOURSELF",
            ToggleId::Feature(F::NoRagdoll) => "THE GAME NEVER MAKES YOU FALL",
            ToggleId::GodMode => "THE GAME CANNOT HURT YOU",
            ToggleId::FreeKi => "NOTHING COSTS KI",
            ToggleId::Form(_) => "TAKEN AT ONCE, WITHOUT ITS SCENE",
            ToggleId::Battle if !crate::battle::there() => "ITS FILES ARE NOT INSTALLED",
            ToggleId::Battle if !crate::features::skin_on() => "PLAY A CHARACTER FIRST",
            ToggleId::Battle => "IT COMES BEFORE YOU, READY TO FIGHT",
            ToggleId::Advanced => "ADDS THE ADVANCED PAGE TO THE MENU",
            _ => "",
        },
        Kind::Setting(s) => match s {
            SettingId::Battle(7) => "WHO YOU FIGHT",
            SettingId::Battle(8) => "ITS FORM, OR ITS OUTFIT",
            SettingId::GokuStrict => "BT3 : GOES BY ITSELF, HELD : WHEN LET GO",
            SettingId::GokuModel => "BT3 NEEDS YOUR OWN PREPARED FILES",
            SettingId::GokuAura => "HOW BRIGHT THE AURA IS",
            SettingId::GokuVoices => "BT3 NEEDS YOUR OWN PREPARED FILES",
            SettingId::GokuVolume(0) => "OVER ALL THE OTHERS",
            SettingId::Controls(0) => "SPARKING : L2 AND A BUTTON",
            SettingId::Controls(1) => "PLAYSTATION, XBOX OR KEYBOARD SIGNS",
            SettingId::Controls(2) => "WHEN THE PANEL SHOWS",
            SettingId::Controls(3) => "WHETHER THE VIEW FOLLOWS THE TARGET",
            SettingId::Controls(4) => "RECHARGES WITHOUT R1",
            SettingId::Controls(5) => "WHAT STARTS IT WHILE FLYING",
            SettingId::Controls(6) => "THE WORDS WHILE L2 IS NOT HELD",
            SettingId::SceneCameras => "JOTARO AND DIO : THE VIEWS OF THEIR GREAT TECHNIQUES",
            SettingId::GokuKame => "CLASSIC : THE ONE OF BEFORE HIS BT3 FILES",
            SettingId::GokuEffects => "OURS : THE ONES OF BEFORE HIS BT3 FILES",
            _ => "",
        },
        Kind::Action(ActionId::Key(..)) => "ENTER, THEN THE NEW KEY",
        Kind::Action(ActionId::FirstKeys(_)) => "EVERY KEY OF THIS PAGE AS AT FIRST",
        Kind::Action(ActionId::ResetAll) => "EVERYTHING OFF, YOURSELF AGAIN",
        Kind::Action(ActionId::BattleReset) => "BOTH FIGHTERS AS AT THE START",
        _ => "",
    }
}

#[cfg(test)]
mod character_lines {
    use super::*;
    use crate::fighters::FIGHTERS;

    /// Every fighter has his line among the whole menu's characters (SASUKE had none, the player, 19/12: "y a pas Sasuke").
    #[test]
    fn every_fighter_has_his_line() {
        for f in FIGHTERS.iter() {
            let wanted = crate::chosen::toggle(f);
            assert!(CHARACTER_ITEMS.iter().any(|i| matches!(i.kind, Kind::Toggle(ref t) if *t == wanted)), "{} has no line", f.name);
        }
    }
}
