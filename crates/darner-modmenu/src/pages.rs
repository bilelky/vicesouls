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
    Teleport,
    World,
    /// The weather types (WORLD → METEO).
    Weather,
    Favourites,
    Settings,
    Diagnostics,
}

#[cfg(test)]
pub(crate) const ALL: [PageId; 10] = [
    PageId::Main,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionId {
    Save,
    ResetAll,
    Close,
    /// The player's health to its maximum, once.
    FillHealth,
    /// The vehicle of one of the title's cheats (7 to 15, `darner-hle`'s game adapter).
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
    /// The player's health held at its maximum (`darner-hle`'s game adapter).
    InfiniteHealth,
    /// The title's own invincibility on the character (its native), every write that lowers the health undone
    /// at once (a hardware write breakpoint) and the health topped up.
    GodMode,
    /// A function run through the title's natives (`features`).
    Feature(crate::features::Feature),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InfoId {
    Version,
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

const fn page(label: &'static str, id: PageId) -> Item {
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
const SPAWN: &str = "A ETUDIER : FONCTIONS DU JEU NON TROUVEES";
const WORLD: &str = "A ETUDIER : NATIVE PAS ENCORE NOMMEE";
/// Tried in game (session natives): nothing seen.
const NO_EFFECT: &str = "A ETUDIER : SANS EFFET EN JEU";

/// The main page as the mod ships (10/12/2026 night, the player: "dans le menu F4, tu dois mettre que Gojo Satoru ...
/// je vais faire d'autres personnages, juste en dessous de Gojo ... tu m'enlèves tout ce qu'il y a d'autre"): the
/// characters, then FERMER. The other pages stay in the code, behind `DARNER_MOD_MENU_FULL=1` ([`MAIN`]).
const MAIN_CHARACTERS: &[Item] = &[
    page("GOJO SATORU", PageId::Gojo),
    Item { label: "FERMER", kind: Kind::Action(ActionId::Close) },
];

/// Whether the whole menu shows (`DARNER_MOD_MENU_FULL=1`), read once; the characters alone otherwise. The tests walk the
/// whole menu.
pub(crate) fn full_menu() -> bool {
    if cfg!(test) {
        return true;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("DARNER_MOD_MENU_FULL").is_ok_and(|v| v == "1"))
}

/// The main page: the whole one or the characters alone.
pub(crate) fn main_items(full: bool) -> &'static [Item] {
    if full { MAIN } else { MAIN_CHARACTERS }
}

const MAIN: &[Item] = &[
    page("PLAYER", PageId::Player),
    page("VEHICLES", PageId::Vehicles),
    page("VEHICLE SPAWNER", PageId::Spawner),
    page("WEAPONS", PageId::Weapons),
    page("TELEPORT", PageId::Teleport),
    page("WORLD", PageId::World),
    page("FUN", PageId::Fun),
    page("GOJO SATORU", PageId::Gojo),
    page("FAVORITES", PageId::Favourites),
    page("SETTINGS", PageId::Settings),
    page("DIAGNOSTICS", PageId::Diagnostics),
    Item { label: "FERMER", kind: Kind::Action(ActionId::Close) },
];

const PLAYER_ITEMS: &[Item] = &[
    info(InfoId::Game),
    Item { label: "GOD MODE (INVINCIBLE DU JEU)", kind: Kind::Toggle(ToggleId::GodMode) },
    Item { label: "VIE INFINIE (EXPERIMENTAL)", kind: Kind::Toggle(ToggleId::InfiniteHealth) },
    Item { label: "VIE AU MAXIMUM", kind: Kind::Action(ActionId::FillHealth) },
    Item { label: "REANIMER", kind: Kind::Action(ActionId::Revive) },
    Item { label: "ARMURE AU MAXIMUM", kind: Kind::Action(ActionId::Armour) },
    Item { label: "ENDURANCE INFINIE", kind: Kind::Toggle(ToggleId::Feature(Feature::Stamina)) },
    Item { label: "JAMAIS RECHERCHE", kind: Kind::Toggle(ToggleId::Feature(Feature::NeverWanted)) },
    Item { label: "LA POLICE M IGNORE", kind: Kind::Toggle(ToggleId::Feature(Feature::PoliceIgnore)) },
    Item { label: "TOUT LE MONDE M IGNORE", kind: Kind::Toggle(ToggleId::Feature(Feature::EveryoneIgnore)) },
    Item { label: "INVISIBLE", kind: Kind::Toggle(ToggleId::Feature(Feature::Invisible)) },
    // The title's cheats 2, 3 and 4 (seen by the player: full health, one wanted star more, one less).
    Item { label: "SOIN COMPLET (CHEAT DU JEU)", kind: Kind::Action(ActionId::GameCheat(2)) },
    Item { label: "RECHERCHE : +1 ETOILE", kind: Kind::Action(ActionId::GameCheat(3)) },
    Item { label: "RECHERCHE : -1 ETOILE", kind: Kind::Action(ActionId::GameCheat(4)) },
    Item { label: "PAS DE RAGDOLL", kind: Kind::Toggle(ToggleId::Feature(Feature::NoRagdoll)) },
    Item { label: "RESPIRATION INFINIE", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteBreath)) },
    Item { label: "SUPER COURSE", kind: Kind::Toggle(ToggleId::Feature(Feature::SuperRun)) },
    Item { label: "  MULTIPLICATEUR COURSE", kind: Kind::Setting(SettingId::Multiplier(0)) },
    Item { label: "FOCUS INFINI (SI DEBLOQUE)", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteFocus)) },
    Item { label: "NETTOYER LE PERSO (SANG, EAU)", kind: Kind::Action(ActionId::World(WorldAction::CleanPlayer)) },
    // Not TENUES (the active outfit slot made another: an autosave took it, session 2026-11-30_02-56-59_auto).
    page("GARDE-ROBE", PageId::Wardrobe),
    page("GARDES DU CORPS", PageId::Bodyguards),
    // The title's CHANGE_PLAYER_PED on a character made beside the player's (SET_PLAYER_MODEL only queued into a list
    // nothing of this build reads: session 2026-11-30_14-24-20_auto); REVENIR A JASON first in the list.
    page("CHANGER DE PERSONNAGE (EXPERIMENTAL)", PageId::PlayerModels),
    Item { label: "SUPER SAUT", kind: Kind::Toggle(ToggleId::Feature(Feature::SuperJump)) },
    Item { label: "  MULTIPLICATEUR SAUT", kind: Kind::Setting(SettingId::Multiplier(1)) },
    // Left stick along the camera, triggers up and down; the right stick still turns the camera.
    Item { label: "NO-CLIP (STICK, GACHETTES)", kind: Kind::Toggle(ToggleId::Feature(Feature::NoClip)) },
    Item { label: "FIGER LE JOUEUR", kind: Kind::Toggle(ToggleId::Feature(Feature::FreezePlayer)) },
    Item { label: "AMENER L AUTRE PERSONNAGE", kind: Kind::Action(ActionId::World(WorldAction::BringOther)) },
    Item { label: "RETOUR AVANT LA TELEPORTATION", kind: Kind::Action(ActionId::World(WorldAction::TeleportBack)) },
];

/// The vehicle the character is in, else the last one it was in (the title's native).
const VEHICLE_ITEMS: &[Item] = &[
    Item { label: "REPARER LE VEHICULE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Repair)) },
    Item { label: "NETTOYER LE VEHICULE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Clean)) },
    Item { label: "BOOST AVANT (30 M/S)", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Boost)) },
    Item { label: "MONTER DANS LE PLUS PROCHE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::EnterNearest)) },
    Item { label: "OUVRIR LES PORTES", kind: Kind::Action(ActionId::Vehicle(VehicleAction::OpenDoors)) },
    Item { label: "FERMER LES PORTES", kind: Kind::Action(ActionId::Vehicle(VehicleAction::ShutDoors)) },
    Item { label: "VERROUILLER", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Lock)) },
    Item { label: "DEVERROUILLER", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Unlock)) },
    Item { label: "COUPER LE MOTEUR", kind: Kind::Action(ActionId::Vehicle(VehicleAction::EngineOff)) },
    Item { label: "ALLUMER LE MOTEUR", kind: Kind::Action(ActionId::Vehicle(VehicleAction::EngineOn)) },
    Item { label: "CREVER LES PNEUS", kind: Kind::Action(ActionId::Vehicle(VehicleAction::BurstTyres)) },
    Item { label: "PNEUS INCREVABLES", kind: Kind::Toggle(ToggleId::Feature(Feature::BulletproofTyres)) },
    Item { label: "PAS DE DEGATS VISIBLES", kind: Kind::Toggle(ToggleId::Feature(Feature::NoVisibleDamage)) },
    Item { label: "PUISSANCE (RT)", kind: Kind::Toggle(ToggleId::Feature(Feature::VehiclePower)) },
    Item { label: "  MULTIPLICATEUR PUISSANCE", kind: Kind::Setting(SettingId::Multiplier(2)) },
    Item { label: "FAIRE EXPLOSER LE VEHICULE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Explode)) },
    Item { label: "REMONTER DANS LE DERNIER", kind: Kind::Action(ActionId::Vehicle(VehicleAction::EnterLast)) },
    Item { label: "REMETTRE SUR SES ROUES", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Upright)) },
    Item { label: "GOD MODE VEHICULE", kind: Kind::Toggle(ToggleId::Feature(Feature::VehicleGod)) },
    Item { label: "SANS COLLISION", kind: Kind::Toggle(ToggleId::Feature(Feature::NoCollision)) },
    Item { label: "VEHICULE INVISIBLE", kind: Kind::Toggle(ToggleId::Feature(Feature::VehicleInvisible)) },
    Item { label: "REPARATION AUTO", kind: Kind::Toggle(ToggleId::Feature(Feature::AutoRepair)) },
    Item { label: "ESSENCE INFINIE", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteFuel)) },
    Item { label: "FAIRE LE PLEIN", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Refuel)) },
    Item { label: "SANS CLE (IMMOBILISEUR COUPE)", kind: Kind::Action(ActionId::Vehicle(VehicleAction::NoKey)) },
];

/// The title's cheats that create a vehicle (each its own model; 12 is 7's model again), in its cheat table.
pub(crate) const CHEAT_VEHICLES: [u8; 9] = [7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Cheat 15 makes a Sanchez (seen by the player, session modmenu-spawn-1); 7 to 14's models are not in this
/// build's catalogue (session modmenu-catalog-2). Above these lines the page lists the categories of the running
/// game's vehicles (`rows`), named as the game names them.
const SPAWNER_ITEMS: &[Item] = &[
    Item { label: "SANCHEZ (CHEAT 15)", kind: Kind::Action(ActionId::Spawn(15)) },
    todo("CHEATS 7 A 14", "MODELES ABSENTS DE CETTE VERSION"),
    todo("TRAINS ET REMORQUES", "LAISSES DE COTE"),
    todo("SUPPRIMER LE DERNIER CREE", SPAWN),
];

const WEAPON_ITEMS: &[Item] = &[
    page("DONNER UNE ARME", PageId::Give),
    page("POSER UNE ARME DEVANT", PageId::Drop),
    page("LOTS D ARMES", PageId::Collections),
    page("EQUIPER UNE ARME", PageId::Equip),
    Item { label: "MUNITIONS INFINIES", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteAmmo)) },
    Item { label: "CHARGEUR INFINI", kind: Kind::Toggle(ToggleId::Feature(Feature::InfiniteClip)) },
    Item { label: "UN TIR, UN MORT", kind: Kind::Toggle(ToggleId::Feature(Feature::OneHitKill)) },
    Item { label: "TIR QUI EFFACE", kind: Kind::Toggle(ToggleId::Feature(Feature::DeleteGun)) },
    Item { label: "TIR DE FORCE", kind: Kind::Toggle(ToggleId::Feature(Feature::ForceGun)) },
    todo("CHEATS DU JEU 0 ET 1", NO_EFFECT),
];

const TELEPORT_ITEMS: &[Item] = &[
    Item { label: "MONTER DE 50 M (PARACHUTE !)", kind: Kind::Action(ActionId::Up) },
    Item { label: "5 M DEVANT", kind: Kind::Action(ActionId::Forward) },
    Item { label: "VERS LE POINT DE REPERE", kind: Kind::Action(ActionId::Waypoint) },
    Item { label: "LIEUX (PAR CATEGORIE)", kind: Kind::Page(PageId::Places(0)) },
    Item { label: "SECRETS ET COLLECTIBLES", kind: Kind::Page(PageId::Places(1)) },
    Item { label: "ENREGISTRER LA POSITION", kind: Kind::Action(ActionId::World(WorldAction::SavePosition)) },
    Item { label: "ALLER A LA POSITION ENREGISTREE", kind: Kind::Action(ActionId::World(WorldAction::GotoSaved)) },
];

const WORLD_ITEMS: &[Item] = &[
    Item { label: "HEURE : 08 H", kind: Kind::Action(ActionId::Hour(8)) },
    Item { label: "HEURE : 12 H", kind: Kind::Action(ActionId::Hour(12)) },
    Item { label: "HEURE : 19 H", kind: Kind::Action(ActionId::Hour(19)) },
    Item { label: "HEURE : 00 H", kind: Kind::Action(ActionId::Hour(0)) },
    Item { label: "HEURE : +1 H", kind: Kind::Action(ActionId::World(WorldAction::HourPlus)) },
    Item { label: "HEURE : -1 H", kind: Kind::Action(ActionId::World(WorldAction::HourMinus)) },
    Item { label: "FIGER L HEURE", kind: Kind::Toggle(ToggleId::Feature(Feature::FreezeTime)) },
    Item { label: "RUES VIDES (PIETONS, VOITURES)", kind: Kind::Toggle(ToggleId::Feature(Feature::EmptyStreets)) },
    Item { label: "LES PIETONS FUIENT", kind: Kind::Toggle(ToggleId::Feature(Feature::PedsFlee)) },
    Item { label: "PAS DE POLICE AU HASARD", kind: Kind::Toggle(ToggleId::Feature(Feature::NoRandomCops)) },
    Item { label: "ZONE NETTOYEE EN CONTINU", kind: Kind::Toggle(ToggleId::Feature(Feature::KeepAreaClear)) },
    Item { label: "RUES BONDEES (X2, EXPERIMENTAL)", kind: Kind::Toggle(ToggleId::Feature(Feature::CrowdedStreets)) },
    Item { label: "EMEUTE (60 M)", kind: Kind::Toggle(ToggleId::Feature(Feature::Riot)) },
    Item { label: "MAINS EN L AIR : LE PLUS PROCHE", kind: Kind::Action(ActionId::World(WorldAction::HandsUpNearest)) },
    Item { label: "MAINS EN L AIR : TOUS (40 M)", kind: Kind::Action(ActionId::World(WorldAction::HandsUpAll)) },
    Item { label: "REVELER LA CARTE", kind: Kind::Action(ActionId::World(WorldAction::RevealMap)) },
    Item { label: "ECLAIR", kind: Kind::Action(ActionId::World(WorldAction::Lightning)) },
    Item { label: "GRAVITE : NORMALE", kind: Kind::Action(ActionId::World(WorldAction::GravityNormal)) },
    Item { label: "GRAVITE : FAIBLE", kind: Kind::Action(ActionId::World(WorldAction::GravityLow)) },
    Item { label: "GRAVITE : TRES FAIBLE", kind: Kind::Action(ActionId::World(WorldAction::GravityVeryLow)) },
    Item { label: "GRAVITE : AUCUNE", kind: Kind::Action(ActionId::World(WorldAction::GravityNone)) },
    // The title's cheat 6 (seen by the player: the weather changes).
    Item { label: "METEO SUIVANTE (CHEAT DU JEU)", kind: Kind::Action(ActionId::GameCheat(6)) },
    Item { label: "METEO FIGEE", kind: Kind::Toggle(ToggleId::Feature(Feature::FrozenWeather)) },
    Item { label: "PLUIE : FORTE", kind: Kind::Action(ActionId::World(WorldAction::RainHeavy)) },
    Item { label: "PLUIE : AUCUNE", kind: Kind::Action(ActionId::World(WorldAction::RainNone)) },
    Item { label: "PLUIE : COMME LA METEO", kind: Kind::Action(ActionId::World(WorldAction::RainWeather)) },
    Item { label: "VENT : FORT", kind: Kind::Action(ActionId::World(WorldAction::WindStrong)) },
    Item { label: "VENT : AUCUN", kind: Kind::Action(ActionId::World(WorldAction::WindNone)) },
    Item { label: "VENT : COMME LA METEO", kind: Kind::Action(ActionId::World(WorldAction::WindWeather)) },
    Item { label: "RECHERCHE : 1 ETOILE", kind: Kind::Action(ActionId::World(WorldAction::Wanted1)) },
    Item { label: "RECHERCHE : 2 ETOILES", kind: Kind::Action(ActionId::World(WorldAction::Wanted2)) },
    Item { label: "RECHERCHE : 3 ETOILES", kind: Kind::Action(ActionId::World(WorldAction::Wanted3)) },
    Item { label: "RECHERCHE : 4 ETOILES", kind: Kind::Action(ActionId::World(WorldAction::Wanted4)) },
    Item { label: "RECHERCHE : 5 ETOILES", kind: Kind::Action(ActionId::World(WorldAction::Wanted5)) },
    Item { label: "RECHERCHE : EFFACER", kind: Kind::Action(ActionId::World(WorldAction::WantedClear)) },
    Item { label: "RECHERCHE : 6 ETOILES (EXPERIMENTAL)", kind: Kind::Action(ActionId::World(WorldAction::Wanted6)) },
    Item { label: "RECHERCHE VERROUILLEE", kind: Kind::Toggle(ToggleId::Feature(Feature::WantedLock)) },
    Item { label: "VAGUES : CALMES", kind: Kind::Action(ActionId::World(WorldAction::WavesCalm)) },
    Item { label: "VAGUES : FORTES", kind: Kind::Action(ActionId::World(WorldAction::WavesStrong)) },
    Item { label: "VAGUES : NORMALES", kind: Kind::Action(ActionId::World(WorldAction::WavesNormal)) },
    page("METEO", PageId::Weather),
];

/// The weather types: the hashes of their names (joaat), the 14 types Leonida lists, found in its data; the title
/// ignores a hash its weather table does not hold (an index past its count).
const WEATHER_ITEMS: &[Item] = &[
    Item { label: "METEO NORMALE (DU JEU)", kind: Kind::Action(ActionId::Weather(crate::features::WEATHER_NORMAL)) },
    Item { label: "ENSOLEILLE", kind: Kind::Action(ActionId::Weather(0x614A_1F91)) },
    Item { label: "DEGAGE", kind: Kind::Action(ActionId::Weather(0x36A8_3D84)) },
    Item { label: "NUAGEUX", kind: Kind::Action(ActionId::Weather(0x30FD_AF5C)) },
    Item { label: "COUVERT", kind: Kind::Action(ActionId::Weather(0xBB89_8D2D)) },
    Item { label: "TRES COUVERT", kind: Kind::Action(ActionId::Weather(0x19D4_F1D9)) },
    Item { label: "BRUMEUX", kind: Kind::Action(ActionId::Weather(0x5974_E8E5)) },
    Item { label: "BROUILLARD", kind: Kind::Action(ActionId::Weather(0xD61B_DE01)) },
    Item { label: "BRUINE", kind: Kind::Action(ActionId::Weather(0x995C_7F44)) },
    Item { label: "AVERSES", kind: Kind::Action(ActionId::Weather(0xE726_79D5)) },
    Item { label: "PLUIE", kind: Kind::Action(ActionId::Weather(0x54A6_9840)) },
    Item { label: "TONNERRE", kind: Kind::Action(ActionId::Weather(0xB677_829F)) },
    Item { label: "ORAGE", kind: Kind::Action(ActionId::Weather(0x7C1C_4A13)) },
    Item { label: "OURAGAN", kind: Kind::Action(ActionId::Weather(0x320D_0951)) },
    Item { label: "TEMPETE DE SABLE", kind: Kind::Action(ActionId::Weather(0xB17F_6111)) },
    // Kerosene 0.10.1's list (10/12): the joaat of its names, which its author checked in game on 1.0.2.1.
    Item { label: "HAUTE PRESSION", kind: Kind::Action(ActionId::Weather(0x631A_746F)) }, // am_highpressure
    Item { label: "HAUTE PRESSION, FRAIS", kind: Kind::Action(ActionId::Weather(0x6014_DE95)) }, // am_highpressure_cool
    Item { label: "CLAIR", kind: Kind::Action(ActionId::Weather(0xCF3A_0F21)) }, // am_clear
    Item { label: "CLAIR, FRAIS", kind: Kind::Action(ActionId::Weather(0x8063_D721)) }, // am_clear_cool
    Item { label: "GRAND SOLEIL", kind: Kind::Action(ActionId::Weather(0x57F5_3C65)) }, // am_sunny
    Item { label: "NUAGES EPARS", kind: Kind::Action(ActionId::Weather(0x4C62_4F34)) }, // am_scattered_clouds
    Item { label: "NUAGES", kind: Kind::Action(ActionId::Weather(0x7447_68B7)) }, // am_clouds
    Item { label: "NUAGES MELES", kind: Kind::Action(ActionId::Weather(0xE606_165B)) }, // am_mixed
    Item { label: "NUAGES MELES EPAIS", kind: Kind::Action(ActionId::Weather(0xA3B4_9346)) }, // am_mixed_heavy
    Item { label: "LEGEREMENT COUVERT", kind: Kind::Action(ActionId::Weather(0xCD48_9A71)) }, // am_overcast_light
    Item { label: "COUVERT LUMINEUX", kind: Kind::Action(ActionId::Weather(0xBCA2_F75C)) }, // am_overcast_bright
    Item { label: "COUVERT SOMBRE", kind: Kind::Action(ActionId::Weather(0x5EBC_0DF0)) }, // am_overcast
    Item { label: "BRUME SECHE", kind: Kind::Action(ActionId::Weather(0x1FE6_D881)) }, // am_haze
    Item { label: "BRUME SECHE, FRAIS", kind: Kind::Action(ActionId::Weather(0x379A_9462)) }, // am_haze_cool
    Item { label: "TRES BRUMEUX", kind: Kind::Action(ActionId::Weather(0x5299_CDA2)) }, // am_veryhaze
    Item { label: "HUMIDE ET BRUMEUX", kind: Kind::Action(ActionId::Weather(0x600E_B461)) }, // am_misty
    Item { label: "BRUME PAR ENDROITS", kind: Kind::Action(ActionId::Weather(0x9B48_E592)) }, // am_patchymist
    Item { label: "BROUILLARD (2)", kind: Kind::Action(ActionId::Weather(0x9033_FF87)) }, // am_fog
    Item { label: "BROUILLARD EPAIS", kind: Kind::Action(ActionId::Weather(0x6563_BA05)) }, // am_veryfoggy
    Item { label: "BROUILLARD DE MER", kind: Kind::Action(ActionId::Weather(0xAEB5_CE91)) }, // am_seafog
    Item { label: "BRUINE (2)", kind: Kind::Action(ActionId::Weather(0x1A53_7E25)) }, // am_drizzle
    Item { label: "AVERSE", kind: Kind::Action(ActionId::Weather(0x45FE_30AC)) }, // am_shower
    Item { label: "FORTES AVERSES", kind: Kind::Action(ActionId::Weather(0x4C70_F697)) }, // am_heavyshowera
    Item { label: "FORTES AVERSES 2", kind: Kind::Action(ActionId::Weather(0x5F16_1BE1)) }, // am_heavyshowerb
    Item { label: "PLUIE (2)", kind: Kind::Action(ActionId::Weather(0x2F55_E2BE)) }, // am_rain
    Item { label: "PLUIE FORTE", kind: Kind::Action(ActionId::Weather(0xC989_B7CA)) }, // am_heavyrain
    Item { label: "ORAGEUX", kind: Kind::Action(ActionId::Weather(0xF54C_62EE)) }, // am_convection
    Item { label: "TONNERRE (2)", kind: Kind::Action(ActionId::Weather(0x6557_9A43)) }, // am_thunder
    Item { label: "TONNERRE ET ECLAIRS", kind: Kind::Action(ActionId::Weather(0xD321_9601)) }, // am_thunder_lightning
    Item { label: "GROS ORAGE", kind: Kind::Action(ActionId::Weather(0xFA4D_667F)) }, // am_thunder_storm
    Item { label: "TEMPETE TROPICALE", kind: Kind::Action(ActionId::Weather(0x0669_5AA4)) }, // am_tropical_storm
    Item { label: "OURAGAN (2)", kind: Kind::Action(ActionId::Weather(0x0365_3F47)) }, // am_hurricane
];

/// The Americas menu's Fun page: what our natives can do of it (explosions, meteors, the black hole, the clone and
/// clearing the area use its own addresses in the PS5 game).
const FUN_ITEMS: &[Item] = &[
    Item { label: "FAIRE TOURNER LA VOITURE", kind: Kind::Action(ActionId::Vehicle(VehicleAction::Spin)) },
    Item { label: "MONTER DE 50 M (PARACHUTE !)", kind: Kind::Action(ActionId::Up) },
    Item { label: "EXPLOSION DEVANT (20 M)", kind: Kind::Action(ActionId::Fun(FunAction::Explosion)) },
    Item { label: "BALLES EXPLOSIVES", kind: Kind::Toggle(ToggleId::Feature(Feature::ExplosiveBullets)) },
    Item { label: "  TAILLE DES EXPLOSIONS (X2 NORMALE)", kind: Kind::Setting(SettingId::Multiplier(3)) },
    Item { label: "BALLES INCENDIAIRES", kind: Kind::Toggle(ToggleId::Feature(Feature::FireBullets)) },
    // The last vehicle of the VEHICLE SPAWNER, else the title's cheat motorbike; one shot about every second.
    Item { label: "TIR DE VEHICULES", kind: Kind::Toggle(ToggleId::Feature(Feature::VehicleGun)) },
    Item { label: "PLUIE DE METEORES", kind: Kind::Action(ActionId::Fun(FunAction::Meteors)) },
    Item { label: "RALENTI", kind: Kind::Toggle(ToggleId::Feature(Feature::SlowMotion)) },
    Item { label: "SUPPRIMER LES PIETONS AUTOUR", kind: Kind::Action(ActionId::Fun(FunAction::ClearPeds)) },
    todo("CLONE DE MOI", "A ETUDIER : PLANTE LE JEU (CLONE_PED)"),
    todo("TROU NOIR, SUPPRIMER LES VEHICULES", WORLD),
];

/// GOJO SATORU (04/12): the look needs our models on at launch (DARNER_MOD_MODELS=1, DARNER_MOD_MODEL=gojo.vmdl);
/// the techniques work without it. Keys while SKIN GOJO is on ([`crate::gojo_key`]; pad: LB+RB with left, right,
/// down, A, B). All the powers of the GTA V Gojo mod's video (04/12).
const GOJO_ITEMS: &[Item] = &[
    Item { label: "SKIN GOJO", kind: Kind::Toggle(ToggleId::Feature(Feature::GojoSkin)) },
    Item { label: "  VISAGE GOJO", kind: Kind::Setting(SettingId::GojoLook) },
    Item { label: "BLEU (ATTIRE TOUT)  W", kind: Kind::Action(ActionId::Fun(FunAction::GojoBlue)) },
    Item { label: "BLEU RAPIDE  MAJ+W", kind: Kind::Action(ActionId::Fun(FunAction::GojoBlueBlast)) },
    Item { label: "BLEU MAX  CTRL+W", kind: Kind::Action(ActionId::Fun(FunAction::GojoBlueMax)) },
    Item { label: "ROUGE (REPOUSSE TOUT)  X", kind: Kind::Action(ActionId::Fun(FunAction::GojoRed)) },
    Item { label: "ROUGE PISTOLET  MAJ+X", kind: Kind::Action(ActionId::Fun(FunAction::GojoRedPistol)) },
    Item { label: "ROUGE FRAPPE  CTRL+X", kind: Kind::Action(ActionId::Fun(FunAction::GojoRedSmash)) },
    Item { label: "ROUGE MAX  CTRL+MAJ+X", kind: Kind::Action(ActionId::Fun(FunAction::GojoRedMax)) },
    Item { label: "VIOLET (ANEANTIT TOUT)  C", kind: Kind::Action(ActionId::Fun(FunAction::GojoPurple)) },
    Item { label: "EXTENSION DU TERRITOIRE  MAJ+C", kind: Kind::Action(ActionId::Fun(FunAction::GojoDomain)) },
    Item { label: "DOMAINE 0.2 SECONDE  CTRL+C", kind: Kind::Action(ActionId::Fun(FunAction::GojoDomainFlash)) },
    Item { label: "TELEPORTATION  V", kind: Kind::Action(ActionId::Fun(FunAction::GojoTeleport)) },
    Item { label: "PROVOCATION  MAJ+V", kind: Kind::Action(ActionId::Fun(FunAction::GojoTaunt)) },
    Item { label: "TAKE-DOWN  CTRL+V", kind: Kind::Action(ActionId::Fun(FunAction::GojoTakedown)) },
    Item { label: "INFINI GOJO (CHAMP DE FORCE)  F2", kind: Kind::Toggle(ToggleId::Feature(Feature::GojoInfinity)) },
    Item { label: "MARCHE SUR L EAU  MAJ+F2", kind: Kind::Toggle(ToggleId::Feature(Feature::GojoWaterWalk)) },
    Item { label: "GOD MODE", kind: Kind::Toggle(ToggleId::GodMode) },
    Item { label: "PAS DE RAGDOLL", kind: Kind::Toggle(ToggleId::Feature(Feature::NoRagdoll)) },
    Item { label: "RESET ALL", kind: Kind::Action(ActionId::ResetAll) },
];

const FAVOURITE_ITEMS: &[Item] = &[info(InfoId::NoFavourite)];

const SETTINGS_ITEMS: &[Item] = &[
    Item { label: "TAILLE", kind: Kind::Setting(SettingId::Scale) },
    Item { label: "POSITION", kind: Kind::Setting(SettingId::Anchor) },
    info(InfoId::Keys),
    info(InfoId::Pad),
    Item { label: "ENREGISTRER LES REGLAGES", kind: Kind::Action(ActionId::Save) },
    Item { label: "RESET ALL", kind: Kind::Action(ActionId::ResetAll) },
];

const DIAGNOSTICS_ITEMS: &[Item] = &[
    info(InfoId::Version),
    info(InfoId::Status),
    info(InfoId::Config),
    info(InfoId::Keys),
    info(InfoId::Pad),
];

pub(crate) fn items(page: PageId) -> &'static [Item] {
    match page {
        PageId::Main => main_items(full_menu()),
        PageId::Player => PLAYER_ITEMS,
        PageId::Vehicles => VEHICLE_ITEMS,
        PageId::Spawner => SPAWNER_ITEMS,
        PageId::Category(_) => &[],
        PageId::Weapons => WEAPON_ITEMS,
        PageId::Collections | PageId::Equip | PageId::Outfits | PageId::Give | PageId::Drop | PageId::DropKind(_) | PageId::Places(_) | PageId::PlaceGroup(_) | PageId::Wardrobe | PageId::WardrobeOf(_) | PageId::WardrobeCat(..) | PageId::WardrobeKind(..) | PageId::SavedOutfits | PageId::Bodyguards | PageId::BodyguardGroup(_) | PageId::PlayerModels | PageId::PlayerModelGroup(_) => &[],
        PageId::Fun => FUN_ITEMS,
        PageId::Gojo => GOJO_ITEMS,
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
        PageId::Main => "MENU",
        PageId::Player => "PLAYER",
        PageId::Vehicles => "VEHICLES",
        PageId::Spawner => "VEHICLE SPAWNER",
        PageId::Category(i) => crate::catalogue::Category::from_index(i).label(),
        PageId::Weapons => "WEAPONS",
        PageId::Collections => "LOTS D ARMES",
        PageId::Equip => "EQUIPER UNE ARME",
        PageId::Outfits => "TENUES",
        PageId::Wardrobe => "GARDE-ROBE",
        PageId::SavedOutfits => "MES TENUES",
        PageId::Bodyguards => "GARDES DU CORPS",
        PageId::BodyguardGroup(_) => "GARDES DU CORPS",
        PageId::PlayerModels | PageId::PlayerModelGroup(_) => "CHANGER DE PERSONNAGE",
        PageId::WardrobeOf(who) => crate::garments::CHARACTERS.get(who as usize).copied().unwrap_or("GARDE-ROBE"),
        PageId::WardrobeCat(_, c) => crate::garments::CATEGORIES.get(c as usize).map_or("GARDE-ROBE", |(_, l)| *l),
        PageId::WardrobeKind(_, c, u16::MAX) => crate::garments::CATEGORIES.get(c as usize).map_or("GARDE-ROBE", |(_, l)| *l),
        PageId::WardrobeKind(who, c, k) => crate::garments::kinds(who, c).get(k as usize).map_or("GARDE-ROBE", |(l, _)| *l),
        PageId::Give => "DONNER UNE ARME",
        PageId::Drop => "POSER UNE ARME DEVANT",
        PageId::DropKind(k) => crate::weapons::KINDS.get(k as usize).map_or("ARMES", |(_, l)| *l),
        PageId::Places(0) => "LIEUX",
        PageId::Places(_) => "SECRETS ET COLLECTIBLES",
        PageId::PlaceGroup(i) => crate::places::groups().get(i as usize).map_or("LIEUX", |g| g.label.as_str()),
        PageId::Fun => "FUN",
        PageId::Gojo => "GOJO SATORU",
        PageId::Teleport => "TELEPORT",
        PageId::World => "WORLD",
        PageId::Weather => "METEO",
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

/// The lines of a page: its own, and on the spawner page the catalogue's categories (or that it is being read), on
/// a category page its vehicles by name.
pub(crate) fn rows(page: PageId) -> Vec<Row> {
    let own = items(page).iter().map(|i| Row { label: i.label.to_owned(), kind: i.kind });
    match page {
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
            let mut rows = vec![Row { label: "TOUTES LES ARMES".into(), kind: Kind::Unavailable("COFFRE DE LA VOITURE LIMITE : UNE PAR UNE") }];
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
                return vec![Row { label: String::new(), kind: Kind::Unavailable("PAS DE FICHIER DE LIEUX (DARNER_MOD_MENU_PLACES)") }];
            }
            rows
        }
        PageId::PlaceGroup(i) => crate::places::groups()
            .get(i as usize)
            .map(|g| g.places.iter().enumerate().map(|(j, p)| Row { label: p.label.clone(), kind: Kind::Action(ActionId::Teleport(i, j as u16)) }).collect())
            .unwrap_or_default(),
        PageId::PlayerModels => {
            // The game's own models (read once from its catalogue); Jason first, to come back.
            let mut rows = vec![Row { label: "REVENIR A JASON".into(), kind: Kind::Action(ActionId::PlayerModel(crate::peds::JASON_MODEL)) }];
            if !crate::peds::ready() {
                crate::peds::ask();
                rows.push(Row { label: String::new(), kind: Kind::Unavailable("LECTURE DES MODELES DU JEU (ROUVRIR LA PAGE)") });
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
                return vec![Row { label: String::new(), kind: Kind::Unavailable("PAS DE FICHIER DE VETEMENTS (DARNER_MOD_MENU_GARMENTS)") }];
            }
            let mut rows: Vec<Row> = crate::garments::CHARACTERS
                .iter()
                .enumerate()
                .filter_map(|(who, name)| {
                    let n = crate::garments::of(who as u8).count();
                    (n != 0).then(|| Row { label: format!("{name} ({n})"), kind: Kind::Page(PageId::WardrobeOf(who as u8)) })
                })
                .collect();
            rows.push(Row { label: format!("MES TENUES ({})", crate::outfits::list().len()), kind: Kind::Page(PageId::SavedOutfits) });
            rows.push(Row { label: "ENREGISTRER LA DERNIERE TENUE".into(), kind: Kind::Action(ActionId::KeepOutfit) });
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
            rows.push(Row { label: "TENUE D ORIGINE".into(), kind: Kind::Action(ActionId::LookReset(who)) });
            rows
        }
        PageId::Bodyguards => {
            // The game's own models, spawned beside the character, in its group (they follow and fight for it).
            // A model of the list made beside the character (5 at most); RECRUTER left out (the player, 01/12; `recruit`
            // stays for tests).
            let mut rows = vec![
                Row { label: "ARME DES GARDES".into(), kind: Kind::Setting(SettingId::GuardWeapon) },
                Row { label: "SUIVRE".into(), kind: Kind::Action(ActionId::GuardOrder(1)) },
                Row { label: "ATTENDRE ICI".into(), kind: Kind::Action(ActionId::GuardOrder(2)) },
                Row { label: "RENVOYER LE PLUS PROCHE".into(), kind: Kind::Action(ActionId::GuardOrder(3)) },
                Row { label: "RENVOYER LE DERNIER".into(), kind: Kind::Action(ActionId::GuardOrder(4)) },
                Row { label: "COPIER LE COMPORTEMENT DE LUCIA".into(), kind: Kind::Action(ActionId::GuardOrder(5)) },
                Row { label: "RENVOYER LES GARDES DU CORPS".into(), kind: Kind::Action(ActionId::GuardsAway) },
            ];
            if !crate::peds::ready() {
                rows.push(Row { label: String::new(), kind: Kind::Unavailable("PAS DE LISTE DES PIETONS (PEDS.TSV)") });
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
                return vec![Row { label: String::new(), kind: Kind::Unavailable("AUCUNE : GARDE-ROBE > ENREGISTRER LA DERNIERE TENUE") }];
            }
            let mut rows: Vec<Row> = list.iter().enumerate().map(|(i, o)| Row { label: o.name.clone(), kind: Kind::Action(ActionId::WearSaved(i as u16)) }).collect();
            rows.extend(list.iter().enumerate().map(|(i, o)| Row { label: format!("SUPPRIMER : {}", o.name), kind: Kind::Action(ActionId::DeleteSaved(i as u16)) }));
            rows
        }
        PageId::WardrobeCat(who, c) => {
            let own = crate::garments::of(who).filter(|g| g.category == c && g.owned).count();
            let label = crate::garments::CATEGORIES.get(c as usize).map_or("", |(_, l)| *l);
            let mut rows = vec![Row { label: format!("RETIRER : {label}"), kind: Kind::Action(ActionId::Unwear(who, c)) }];
            if own != 0 {
                rows.push(Row { label: format!("LES SIENNES * ({own})"), kind: Kind::Page(PageId::WardrobeKind(who, c, u16::MAX)) });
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
                        label.push_str(" (PORTE)");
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
