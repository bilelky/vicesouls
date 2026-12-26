//! Gameplay functions run through the title's own script functions, its "natives", found in this build by the
//! 64-bit codes the title gives them (the same on every console: docs/custom/MOD_MENU_PS5_STUDY.md). The menu
//! only says what is wanted; `larp-hle`'s game adapter calls the title on its own thread, at its cheat
//! processing, and keeps a switched-on function applied (a new character, after a death or a change of
//! character, gets it again within a second). Everything is temporary: off, or Reset All, gives the title its
//! own state back; nothing is saved.

use crate::fighters::{self, FORMS};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};

/// A function switched on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// The wanted level held at most 0 (SET_MAX_WANTED_LEVEL 0; back to 5 when off): seen working.
    NeverWanted,
    /// The player's character not drawn (SET_ENTITY_VISIBLE).
    Invisible,
    /// Stamina not used and kept full (_SET_STAMINA_DEPLETION_MULTIPLIER 0, _RESTORE_PED_STAMINA).
    Stamina,
    /// The police leave the player alone (SET_POLICE_IGNORE_PLAYER).
    PoliceIgnore,
    /// Everyone leaves the player alone (SET_EVERYONE_IGNORE_PLAYER).
    EveryoneIgnore,
    /// Ammunition without end for every weapon (_SET_PED_INFINITE_AMMO_ALL_WEAPONS).
    InfiniteAmmo,
    /// No reloading (SET_PED_INFINITE_AMMO_CLIP).
    InfiniteClip,
    /// No pedestrians nor traffic: the density multipliers at 0, at every pass.
    EmptyStreets,
    /// The clock paused (PAUSE_CLOCK).
    FreezeTime,
    /// The player's vehicle going through everything (SET_ENTITY_COLLISION off).
    NoCollision,
    /// The player's vehicle not drawn.
    VehicleInvisible,
    /// The title's invincibility on the player's vehicle (SET_ENTITY_INVINCIBLE).
    VehicleGod,
    /// The world at 0.3 of its speed (SET_TIME_SCALE; 1 when off).
    SlowMotion,
    /// The character never falls down (SET_PED_CAN_RAGDOLL 0).
    NoRagdoll,
    /// Breath underwater without end (SET_PED_MAX_TIME_UNDERWATER 50000 s; 10 s when off).
    InfiniteBreath,
    /// Running faster (SET_PED_MOVE_RATE_OVERRIDE 1.6, held every 40 ms; cleared when off).
    SuperRun,
    /// The special ability's meter kept full (_SET_PLAYER_SPECIAL_ABILITY_METER 100).
    InfiniteFocus,
    /// The weather held as it is (_SET_WEATHER_TYPE_FROZEN).
    FrozenWeather,
    /// The player's vehicle's tyres cannot burst (SET_VEHICLE_TYRES_CAN_BURST 0).
    BulletproofTyres,
    /// The player's vehicle shows no damage (SET_VEHICLE_CAN_BE_VISIBLY_DAMAGED 0).
    NoVisibleDamage,
    /// Higher jumps: at a jump's start (IS_PED_JUMPING) the character's speed made upward (SET_ENTITY_VELOCITY).
    SuperJump,
    /// Flying through everything: the character held still without collision (FREEZE_ENTITY_POSITION,
    /// SET_ENTITY_COLLISION) and moved by the left stick along the camera, up and down by the triggers.
    NoClip,
    /// PUISSANCE: the vehicle's top speed raised and its speed pushed on while RT is held (by the multiplier).
    VehiclePower,
    /// Shots make an explosion where they hit (a ray from the camera when the character shoots).
    ExplosiveBullets,
    /// Shots set fire where they hit.
    FireBullets,
    /// Shots throw a vehicle along the view (the last one the VEHICLE SPAWNER made, else the title's cheat motorbike).
    VehicleGun,
    /// SKIN GOJO (04/12): the player's character hidden and our own model (`LARP_MOD_MODEL`, Gojo Satoru made by
    /// scripts/import-gta5-ped.py) drawn on its skeleton; needs `LARP_MOD_MODELS=1` at launch. Also arms the powers'
    /// keys (W BLEU, X ROUGE, C VIOLET; RB with the D-pad and face buttons on a pad, LB + RB the stronger ones).
    GojoSkin,
    /// INFINI GOJO (after the GTA V mod's video, 04/12): the player untouchable (invincible, never falling), the bullets
    /// and blows stopped at it in a flash of blue and orange sparks, whoever comes within reach pushed back.
    GojoInfinity,
    /// MARCHE SUR L'EAU (the video's WALK ON WATER): the player held on the water's surface (GET_WATER_HEIGHT).
    GojoWaterWalk,
    /// SKIN SUKUNA (11/12, the player's next character, after the San Andreas mod of Tommy GTA and SenXseN): our
    /// model of Sukuna drawn in place of the character, as SKIN GOJO does (one of the two at a time).
    SukunaSkin,
    /// SKIN GOKU (11/12, the player's third character, after the GTA V Dragon Ball mods he gave: MetaGTA's Goku model,
    /// JulioNIB's sounds; the San Andreas Goku mod's animations): our model of Goku drawn in place of the character, in
    /// the form he has taken ([`goku_form`]). One of the three skins at a time.
    GokuSkin,
    /// Ported from Kerosene 0.10.1 (10/12; its open source read, its natives found in this build's image by their
    /// codes, docs/custom/MOD_MENU_IMPORTS.md): the player's vehicle repaired every half second (SET_VEHICLE_FIXED,
    /// SET_VEHICLE_DIRT_LEVEL 0).
    AutoRepair,
    /// The player's vehicle's tank held full (_SET_MIN_PETROL_LEVEL_FRACTION 1; 0 when off).
    InfiniteFuel,
    /// The passers-by flee from the player (SET_ALL_RANDOM_PEDS_FLEE_THIS_FRAME, at every pass).
    PedsFlee,
    /// No police made at random in the streets (SET_CREATE_RANDOM_COPS false, held; true when off).
    NoRandomCops,
    /// A shot that hits a character kills it (SET_ENTITY_HEALTH 0 on the character the reticle's ray meets).
    OneHitKill,
    /// The player's character held where it stands (FREEZE_ENTITY_POSITION).
    FreezePlayer,
    /// Kerosene 0.10.1, second batch (10/12): the passers-by within 50 m cleared every 1.5 s (CLEAR_AREA_OF_PEDS).
    KeepAreaClear,
    /// Twice the passers-by and the traffic (the density multipliers at 2 at every pass; RUES VIDES wins).
    CrowdedStreets,
    /// The wanted level held at what it was when switched on (read, then set again every second if it moved).
    WantedLock,
    /// A shot that hits a character or a vehicle deletes it (SET_ENTITY_AS_MISSION_ENTITY, then DELETE_ENTITY).
    DeleteGun,
    /// A shot that hits a character or a vehicle throws it away along the view (Kerosene's Force Gun).
    ForceGun,
    /// The passers-by within 60 m fight each other (TASK_COMBAT_PED on a neighbour, every 2 s; let go when off).
    Riot,
}

impl Feature {
    pub const ALL: [Feature; 43] = [
        Feature::NeverWanted,
        Feature::Invisible,
        Feature::Stamina,
        Feature::PoliceIgnore,
        Feature::EveryoneIgnore,
        Feature::InfiniteAmmo,
        Feature::InfiniteClip,
        Feature::EmptyStreets,
        Feature::FreezeTime,
        Feature::NoCollision,
        Feature::VehicleInvisible,
        Feature::VehicleGod,
        Feature::SlowMotion,
        Feature::NoRagdoll,
        Feature::InfiniteBreath,
        Feature::SuperRun,
        Feature::InfiniteFocus,
        Feature::FrozenWeather,
        Feature::BulletproofTyres,
        Feature::NoVisibleDamage,
        Feature::SuperJump,
        Feature::NoClip,
        Feature::VehiclePower,
        Feature::ExplosiveBullets,
        Feature::FireBullets,
        Feature::VehicleGun,
        Feature::GojoSkin,
        Feature::GojoInfinity,
        Feature::GojoWaterWalk,
        Feature::SukunaSkin,
        Feature::GokuSkin,
        Feature::AutoRepair,
        Feature::InfiniteFuel,
        Feature::PedsFlee,
        Feature::NoRandomCops,
        Feature::OneHitKill,
        Feature::FreezePlayer,
        Feature::KeepAreaClear,
        Feature::CrowdedStreets,
        Feature::WantedLock,
        Feature::DeleteGun,
        Feature::ForceGun,
        Feature::Riot,
    ];

    /// What a notice calls it.
    pub fn label(self) -> &'static str {
        match self {
            Feature::NeverWanted => "NEVER WANTED",
            Feature::Invisible => "INVISIBLE",
            Feature::Stamina => "INFINITE STAMINA",
            Feature::PoliceIgnore => "POLICE IGNORE ME",
            Feature::EveryoneIgnore => "EVERYONE IGNORES ME",
            Feature::InfiniteAmmo => "INFINITE AMMO",
            Feature::InfiniteClip => "INFINITE CLIP",
            Feature::EmptyStreets => "EMPTY STREETS",
            Feature::FreezeTime => "TIME FROZEN",
            Feature::NoCollision => "NO COLLISION",
            Feature::VehicleInvisible => "INVISIBLE VEHICLE",
            Feature::VehicleGod => "VEHICLE GOD MODE",
            Feature::SlowMotion => "SLOW MOTION",
            Feature::NoRagdoll => "NO RAGDOLL",
            Feature::InfiniteBreath => "INFINITE BREATH",
            Feature::SuperRun => "SUPER RUN",
            Feature::InfiniteFocus => "INFINITE FOCUS",
            Feature::FrozenWeather => "WEATHER FROZEN",
            Feature::BulletproofTyres => "BULLETPROOF TYRES",
            Feature::NoVisibleDamage => "NO VISIBLE DAMAGE",
            Feature::SuperJump => "SUPER JUMP",
            Feature::NoClip => "NO-CLIP",
            Feature::VehiclePower => "POWER",
            Feature::ExplosiveBullets => "EXPLOSIVE BULLETS",
            Feature::FireBullets => "INCENDIARY BULLETS",
            Feature::VehicleGun => "VEHICLE GUN",
            Feature::GojoSkin => "SKIN GOJO",
            Feature::GojoInfinity => "INFINITY",
            Feature::GojoWaterWalk => "WALK ON WATER",
            Feature::SukunaSkin => "SKIN SUKUNA",
            Feature::GokuSkin => "SKIN GOKU",
            Feature::AutoRepair => "AUTO REPAIR",
            Feature::InfiniteFuel => "INFINITE FUEL",
            Feature::PedsFlee => "PEDESTRIANS FLEE",
            Feature::NoRandomCops => "NO RANDOM COPS",
            Feature::OneHitKill => "ONE HIT KILL",
            Feature::FreezePlayer => "FREEZE PLAYER",
            Feature::KeepAreaClear => "KEEP AREA CLEAR",
            Feature::CrowdedStreets => "CROWDED STREETS",
            Feature::WantedLock => "WANTED LEVEL LOCKED",
            Feature::DeleteGun => "DELETE GUN",
            Feature::ForceGun => "FORCE GUN",
            Feature::Riot => "RIOT",
        }
    }
}

/// Something done once to the player's vehicle (the one the character is in, else the last one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehicleAction {
    Repair,
    Clean,
    /// Pushed forward at 30 m/s.
    Boost,
    /// The character put back in it, at the wheel.
    EnterLast,
    /// Put back on its wheels.
    Upright,
    /// Spun round (the Americas menu's Fun page).
    Spin,
    /// Leonida's Vehicle page: its doors opened, shut, locked, unlocked; its engine off, on; its tyres burst; blown up.
    OpenDoors,
    ShutDoors,
    Lock,
    Unlock,
    EngineOff,
    EngineOn,
    BurstTyres,
    Explode,
    /// The character put at the wheel of the nearest vehicle (within 15 m).
    EnterNearest,
    /// Its top speed raised by 100 % or 400 % (MODIFY_VEHICLE_TOP_SPEED), or back to normal (0 %).
    PowerX2,
    PowerX5,
    PowerNormal,
    /// The tank filled (_SET_PETROL_LEVEL_FRACTION 1, as Kerosene's Refuel).
    Refuel,
    /// Unlocked and its immobilizer bits cleared (Kerosene's No Key Needed: SET_VEHICLE_DOORS_LOCKED 1 and its two
    /// natives 0xE0EF4FFB6A7C23C7, 0xEF7185CF3B34C7C6 with false).
    NoKey,
}

impl VehicleAction {
    pub const ALL: [VehicleAction; 20] = [
        VehicleAction::Repair,
        VehicleAction::Clean,
        VehicleAction::Boost,
        VehicleAction::EnterLast,
        VehicleAction::Upright,
        VehicleAction::Spin,
        VehicleAction::OpenDoors,
        VehicleAction::ShutDoors,
        VehicleAction::Lock,
        VehicleAction::Unlock,
        VehicleAction::EngineOff,
        VehicleAction::EngineOn,
        VehicleAction::BurstTyres,
        VehicleAction::Explode,
        VehicleAction::EnterNearest,
        VehicleAction::PowerX2,
        VehicleAction::PowerX5,
        VehicleAction::PowerNormal,
        VehicleAction::Refuel,
        VehicleAction::NoKey,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VehicleAction::Repair => "REPAIR",
            VehicleAction::Clean => "CLEAN",
            VehicleAction::Boost => "BOOST",
            VehicleAction::EnterLast => "BACK AT THE WHEEL",
            VehicleAction::Upright => "FLIP UPRIGHT",
            VehicleAction::Spin => "SPIN",
            VehicleAction::OpenDoors => "OPEN DOORS",
            VehicleAction::ShutDoors => "SHUT DOORS",
            VehicleAction::Lock => "LOCK",
            VehicleAction::Unlock => "UNLOCK",
            VehicleAction::EngineOff => "ENGINE OFF",
            VehicleAction::EngineOn => "ENGINE ON",
            VehicleAction::BurstTyres => "BURST TYRES",
            VehicleAction::Explode => "VEHICLE EXPLOSION",
            VehicleAction::EnterNearest => "AT THE WHEEL OF THE NEAREST",
            VehicleAction::PowerX2 => "STRONG POWER",
            VehicleAction::PowerX5 => "EXTREME POWER",
            VehicleAction::PowerNormal => "NORMAL POWER",
            VehicleAction::Refuel => "REFUEL",
            VehicleAction::NoKey => "NO KEY : UNLOCKED, IMMOBILIZER OFF",
        }
    }
}

/// Something done once for fun (the Americas menu's Fun page).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunAction {
    /// An explosion 20 m in front of the character (ADD_EXPLOSION: seen by the player, session 2026-11-30_00-39-51_auto).
    Explosion,
    /// Twelve explosions around the character, 12 to 40 m away, one every 150 ms.
    Meteors,
    /// The pedestrians within 100 m removed (CLEAR_AREA_OF_PEDS).
    ClearPeds,
    /// GOJO SATORU (04/12), each a few seconds of the game adapter's passes: BLEU, a point 14 m along the view that
    /// pulls the characters and vehicles around it in, then crushes them; ROUGE, a blast pushing everything ahead
    /// away; VIOLET, a charge then a sphere going 200 m along the view through everything in its way.
    GojoBlue,
    GojoRed,
    GojoPurple,
    /// The GTA V Gojo mod's other powers (its video, 04/12): BLEU RAPIDE (a small blue orb thrown from the hand that
    /// implodes where it lands), BLEU MAX (the body glowing blue, then a giant sphere sweeping along the view),
    /// ROUGE PISTOLET (finger-gun shots of red), ROUGE FRAPPE (a jump, then a red smash on the ground), ROUGE MAX (a red
    /// aura and a black ring, then a huge red burst all round), TELEPORTATION (along the view, onto roofs looking up),
    /// PROVOCATION (the passers-by around come to fight), TAKE-DOWN (one grabbed, thrown up, followed and smashed
    /// down), EXTENSION DU TERRITOIRE (the Unlimited Void: all frozen; the one aimed at, else the nearest ahead, put
    /// down by a hand on the head; with none, all of them), DOMAINE 0.2 (a flash: all stunned for a few seconds).
    GojoBlueBlast,
    GojoBlueMax,
    GojoRedPistol,
    GojoRedSmash,
    GojoRedMax,
    GojoTeleport,
    GojoTaunt,
    GojoTakedown,
    GojoDomain,
    GojoDomainFlash,
    /// SUKUNA's techniques (11/12, after the San Andreas mod's scripts, docs/custom/SUKUNA_PORTAGE.md): DISMANTLE (Kai,
    /// a flying slash along the view; WIDE: its stronger form), CLEAVE (Hachi, a rain of slashes ahead; DASH: through
    /// the target), GROUND STOMP and SLAM, FLAME ARROW (Fuga), MALEVOLENT SHRINE (the domain; NO BARRIER: on the spot),
    /// TELEPORT, LAUGH. Each plays the mod's own animation ([`crate::clips`]). The ultimate SUKUNA (the player, 20/12): his
    /// FLAME ARROW is Cursed Clash's OPEN, BLACK FLASH gave its keys to Cursed Clash's DISMANTLE, and he has its DASH, each
    /// played with the movements, sounds and effects of SUKUNA (CURSED CLASH MOD).
    SukunaDismantle,
    SukunaDismantleMax,
    SukunaCleave,
    SukunaDashCleave,
    SukunaStomp,
    SukunaSlam,
    SukunaFuga,
    SukunaDomain,
    SukunaShrine,
    SukunaTeleport,
    SukunaLaugh,
    SukunaDismantleCc,
    SukunaMahoraga,
    SukunaWheel,
    /// The mod's close combos on the one ahead, in turn (11/12, after its video).
    SukunaCombo,
    SukunaDashCc,
    /// GOKU's techniques (11/12, docs/custom/GOKU_PORTAGE.md): KI BLAST (a ball of ki from either hand; BARRAGE: a
    /// volley), KIAI (a burst of ki all round), KAMEHAMEHA (charged, then the beam along the view; SUPER: longer and
    /// wider; INSTANT: at the one ahead in a blink, then point-blank), SPIRIT BOMB (Genki Dama: the giant sphere raised
    /// over his head, then thrown), TRANSFORM (the next form, Super Saiyan to Ultra Instinct; POWER DOWN: back to his
    /// base form), INSTANT TRANSMISSION, FLIGHT (on and off) and COMBO (the close blows, as the title's melee lands).
    GokuKiBlast,
    GokuKiBarrage,
    GokuKiai,
    GokuKamehameha,
    GokuSuperKamehameha,
    GokuInstantKamehameha,
    GokuSpiritBomb,
    GokuTransform,
    GokuPowerDown,
    GokuTeleport,
    GokuFlight,
    GokuCombo,
    /// LOCAL (12/12): one blow alone, to judge a clip drawn by its rotations.
    GokuKick,
    /// LOCAL (12/12): the dash, the dash at someone, the steps and the vanish (one button, the fight's).
    GokuDash,
    /// LOCAL (19/12): every fighter, gone and there at once where the reticle points (the white mark in the middle of the
    /// screen), with the player's own sound (the player: "je veux que ça me téléporte là où j'ai mon crosshair").
    GokuBlink,
}

impl FunAction {
    pub const ALL: [FunAction; 47] = [
        FunAction::Explosion,
        FunAction::Meteors,
        FunAction::ClearPeds,
        FunAction::GojoBlue,
        FunAction::GojoRed,
        FunAction::GojoPurple,
        FunAction::GojoBlueBlast,
        FunAction::GojoBlueMax,
        FunAction::GojoRedPistol,
        FunAction::GojoRedSmash,
        FunAction::GojoRedMax,
        FunAction::GojoTeleport,
        FunAction::GojoTaunt,
        FunAction::GojoTakedown,
        FunAction::GojoDomain,
        FunAction::GojoDomainFlash,
        FunAction::SukunaDismantle,
        FunAction::SukunaDismantleMax,
        FunAction::SukunaCleave,
        FunAction::SukunaDashCleave,
        FunAction::SukunaStomp,
        FunAction::SukunaSlam,
        FunAction::SukunaFuga,
        FunAction::SukunaDomain,
        FunAction::SukunaShrine,
        FunAction::SukunaTeleport,
        FunAction::SukunaLaugh,
        FunAction::SukunaDismantleCc,
        FunAction::SukunaMahoraga,
        FunAction::SukunaWheel,
        FunAction::SukunaCombo,
        FunAction::SukunaDashCc,
        FunAction::GokuKiBlast,
        FunAction::GokuKiBarrage,
        FunAction::GokuKiai,
        FunAction::GokuKamehameha,
        FunAction::GokuSuperKamehameha,
        FunAction::GokuInstantKamehameha,
        FunAction::GokuSpiritBomb,
        FunAction::GokuTransform,
        FunAction::GokuPowerDown,
        FunAction::GokuTeleport,
        FunAction::GokuFlight,
        FunAction::GokuCombo,
        FunAction::GokuKick,
        FunAction::GokuDash,
        FunAction::GokuBlink,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FunAction::Explosion => "EXPLOSION AHEAD",
            FunAction::Meteors => "METEOR SHOWER",
            FunAction::ClearPeds => "PEDESTRIANS CLEARED",
            FunAction::GojoBlue => "BLUE",
            FunAction::GojoRed => "RED",
            FunAction::GojoPurple => "HOLLOW PURPLE",
            FunAction::GojoBlueBlast => "QUICK BLUE",
            FunAction::GojoBlueMax => "MAX BLUE",
            FunAction::GojoRedPistol => "RED PISTOL",
            FunAction::GojoRedSmash => "RED SMASH",
            FunAction::GojoRedMax => "MAX RED",
            FunAction::GojoTeleport => "TELEPORT",
            FunAction::GojoTaunt => "TAUNT",
            FunAction::GojoTakedown => "TAKE-DOWN",
            FunAction::GojoDomain => "DOMAIN EXPANSION",
            FunAction::GojoDomainFlash => "0.2-SECOND DOMAIN",
            FunAction::SukunaDismantle => "DISMANTLE",
            FunAction::SukunaDismantleMax => "DISMANTLE, WIDE",
            FunAction::SukunaCleave => "CLEAVE",
            FunAction::SukunaDashCleave => "DASH CLEAVE",
            FunAction::SukunaStomp => "GROUND STOMP",
            FunAction::SukunaSlam => "GROUND SLAM",
            FunAction::SukunaFuga => "OPEN (FUGA)",
            FunAction::SukunaDomain => "MALEVOLENT SHRINE",
            FunAction::SukunaShrine => "SHRINE, NO BARRIER",
            FunAction::SukunaTeleport => "TELEPORT",
            FunAction::SukunaLaugh => "LAUGH",
            FunAction::SukunaDismantleCc => "DISMANTLE (CURSED CLASH)",
            FunAction::SukunaDashCc => "DASH (CURSED CLASH)",
            FunAction::SukunaMahoraga => "MAHORAGA (BUGGY)",
            FunAction::SukunaWheel => "WHEEL",
            FunAction::SukunaCombo => "COMBO",
            FunAction::GokuKiBlast => "KI BLAST",
            FunAction::GokuKiBarrage => "KI BARRAGE",
            FunAction::GokuKiai => "KIAI",
            FunAction::GokuKamehameha => "KAMEHAMEHA",
            FunAction::GokuSuperKamehameha => "SUPER KAMEHAMEHA",
            FunAction::GokuInstantKamehameha => "INSTANT KAMEHAMEHA",
            FunAction::GokuSpiritBomb => "SPIRIT BOMB",
            FunAction::GokuTransform => "TRANSFORM",
            FunAction::GokuPowerDown => "POWER DOWN",
            FunAction::GokuTeleport => "INSTANT TRANSMISSION",
            FunAction::GokuFlight => "FLIGHT",
            FunAction::GokuCombo => "COMBO",
            FunAction::GokuKick => "SPIN KICK",
            FunAction::GokuDash => "DASH / DODGE",
            FunAction::GokuBlink => "TELEPORT",
        }
    }
}

/// Something done once to the world or the wanted level (Leonida's World and Wanted Level pages).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldAction {
    RainHeavy,
    RainNone,
    /// The rain the weather gives (SET_RAIN -1).
    RainWeather,
    WindStrong,
    WindNone,
    /// The wind the weather gives (SET_WIND_SPEED -1).
    WindWeather,
    Wanted1,
    Wanted2,
    Wanted3,
    Wanted4,
    Wanted5,
    WantedClear,
    /// The clock one hour on, or one hour back (ADD_TO_CLOCK_TIME 1 h, 23 h).
    HourPlus,
    HourMinus,
    /// The waves' height scaled (SET_CALMED_WAVE_HEIGHT_SCALER 0, 3, 1).
    WavesCalm,
    WavesStrong,
    WavesNormal,
    /// The character cleaned (CLEAR_PED_BLOOD_DAMAGE, CLEAR_PED_WETNESS).
    CleanPlayer,
    /// Where the character stands kept, and gone back to.
    SavePosition,
    GotoSaved,
    /// Ported from Kerosene 0.10.1 (10/12): a lightning flash (FORCE_LIGHTNING_FLASH); the world's gravity level
    /// (SET_GRAVITY_LEVEL 0 normal, 1 low, 2 very low, 3 none: its handler stores the level for the title to read);
    /// the other playable character brought 2.5 m in front of the player (VI_GET_SECONDARY_PLAYER_PED).
    Lightning,
    GravityNormal,
    GravityLow,
    GravityVeryLow,
    GravityNone,
    BringOther,
    /// Kerosene's second batch (10/12): the map's fog cleared (SET_MINIMAP_FOW_REVEAL_COORDINATE every 25 m over the
    /// map, a slice per pass, then _SET_MINIMAP_FOW_SHOULD_UPDATE); six stars (experimental: the maximum raised to 6
    /// first); back where the last teleport started; hands up toward the player, the nearest or all within 40 m.
    RevealMap,
    Wanted6,
    TeleportBack,
    HandsUpNearest,
    HandsUpAll,
}

impl WorldAction {
    pub const ALL: [WorldAction; 31] = [
        WorldAction::RainHeavy,
        WorldAction::RainNone,
        WorldAction::RainWeather,
        WorldAction::WindStrong,
        WorldAction::WindNone,
        WorldAction::WindWeather,
        WorldAction::Wanted1,
        WorldAction::Wanted2,
        WorldAction::Wanted3,
        WorldAction::Wanted4,
        WorldAction::Wanted5,
        WorldAction::WantedClear,
        WorldAction::HourPlus,
        WorldAction::HourMinus,
        WorldAction::WavesCalm,
        WorldAction::WavesStrong,
        WorldAction::WavesNormal,
        WorldAction::CleanPlayer,
        WorldAction::SavePosition,
        WorldAction::GotoSaved,
        WorldAction::Lightning,
        WorldAction::GravityNormal,
        WorldAction::GravityLow,
        WorldAction::GravityVeryLow,
        WorldAction::GravityNone,
        WorldAction::BringOther,
        WorldAction::RevealMap,
        WorldAction::Wanted6,
        WorldAction::TeleportBack,
        WorldAction::HandsUpNearest,
        WorldAction::HandsUpAll,
    ];
}

/// The world actions asked for (bits: `1 << WorldAction as u32`).
static WORLD: AtomicU32 = AtomicU32::new(0);

/// The fun actions asked for (bits: `1 << FunAction as u32`; 64 bits since GOKU's, 11/12: 43 of them).
static FUN: AtomicU64 = AtomicU64::new(0);
/// A teleport to the map waypoint asked for.
static WAYPOINT: AtomicBool = AtomicBool::new(false);
/// A test of the ground probe under the character (logged).
static GROUND: AtomicBool = AtomicBool::new(false);
/// A teleport to a place (x, y, z; z below -1000: unknown).
static GOTO: std::sync::Mutex<Option<(f32, f32, f32)>> = std::sync::Mutex::new(None);

static ON: [AtomicBool; Feature::ALL.len()] = [const { AtomicBool::new(false) }; Feature::ALL.len()];
/// The character revived (asked once), and the hour asked for plus one (0: none).
static REVIVE: AtomicBool = AtomicBool::new(false);
static HOUR: AtomicU8 = AtomicU8::new(0);
/// NO-CLIP's sticks as the pads give them (f32 bits): left x, left y, right trigger less left trigger.
static NOCLIP_STICKS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

/// The pads' left stick and triggers for NO-CLIP; true when they are NO-CLIP's (it is on and the menu closed):
/// the title then does not see them (the character is held still; the right stick still turns the camera).
pub fn noclip_sticks_in(left_x: f32, left_y: f32, up: f32) -> bool {
    crate::controls::sticks_in(left_x, left_y);
    // Raw too, for SUPER COURSE and PUISSANCE (the menu closed).
    let free = crate::enabled() && !crate::is_open();
    for (a, x) in PAD_RAW.iter().zip(if free { [left_x, left_y, up] } else { [0.0; 3] }) {
        a.store(x.to_bits(), Ordering::Relaxed);
    }
    let ours = free && (is_set(Feature::NoClip) || goku_flying());
    let v = if ours { [left_x, left_y, up] } else { [0.0; 3] };
    for (a, x) in NOCLIP_STICKS.iter().zip(v) {
        a.store(x.to_bits(), Ordering::Relaxed);
    }
    ours
}

/// The pads' left stick and triggers as they are, the menu closed (all 0 while it is open): left x, left y, right
/// trigger less left trigger.
static PAD_RAW: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// The pads' right stick as it is, the menu closed (0 while it is open): x (right), y (up).
static RIGHT_STICK: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// The pads' right stick, each reading (x to the right, y up, -1 to 1): what turns the camera we hold ourselves (the giant's).
pub fn right_stick_in(x: f32, y: f32) {
    let free = crate::enabled() && !crate::is_open();
    // He turns his view himself: the lock-on's camera leaves it alone (it was never told: `controls::looks_about` stayed false).
    if free {
        crate::controls::view_stick_in(x, y);
    }
    for (a, v) in RIGHT_STICK.iter().zip(if free { [x, y] } else { [0.0; 2] }) {
        a.store(if v.is_finite() { v } else { 0.0 }.to_bits(), Ordering::Relaxed);
    }
}

/// The right stick, the menu closed: x (right), y (up).
pub fn right_stick() -> (f32, f32) {
    let f = |i: usize| f32::from_bits(RIGHT_STICK[i].load(Ordering::Relaxed));
    (f(0), f(1))
}

/// GOJO SATORU's fighting style (04/12 evening): the presses of the pad's melee button (B, as in a GTA V fight) the
/// title saw, the menu closed, counted; whether it is down.
static ATTACKS: AtomicU64 = AtomicU64::new(0);
static ATTACK_DOWN: AtomicBool = AtomicBool::new(false);

/// The melee button as the title sees it now (each pad read): a press counted when it goes down, the menu closed.
pub fn attack_button_in(down: bool) {
    let down = down && crate::enabled() && !crate::is_open();
    if down && !ATTACK_DOWN.swap(true, Ordering::Relaxed) {
        ATTACKS.fetch_add(1, Ordering::Relaxed);
    } else if !down {
        ATTACK_DOWN.store(false, Ordering::Relaxed);
    }
}

/// How many times the melee button was pressed (the game adapter starts a blow on each new one in a fight).
pub fn attack_presses() -> u64 {
    ATTACKS.load(Ordering::Relaxed)
}

/// Each pad button's presses the title saw, the menu closed (bit index of the pad's button mask), and the buttons
/// down at the last reading: which button this title fights with (04/12 night: B started 2 blows of 46).
static PRESSES: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
static BUTTONS_DOWN: AtomicU32 = AtomicU32::new(0);

/// The pads' buttons as the title sees them now (each pad read): a press counted for each going down.
pub fn buttons_in(buttons: u32) {
    let buttons = if crate::enabled() && !crate::is_open() { buttons & 0xFFFF } else { 0 };
    let went_down = buttons & !BUTTONS_DOWN.swap(buttons, Ordering::Relaxed);
    for (i, p) in PRESSES.iter().enumerate() {
        if went_down & (1 << i) != 0 {
            p.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Each button's presses so far (bit index of the pad's button mask).
pub fn button_presses() -> [u64; 16] {
    std::array::from_fn(|i| PRESSES[i].load(Ordering::Relaxed))
}

/// The pads' left stick and triggers, the menu closed: left x, left y, right trigger less left trigger.
pub fn pad_raw() -> (f32, f32, f32) {
    let f = |i: usize| f32::from_bits(PAD_RAW[i].load(Ordering::Relaxed));
    (f(0), f(1), f(2))
}

/// NO-CLIP's sticks: left x, left y (-1 to 1), up (-1 to 1).
pub fn noclip_sticks() -> (f32, f32, f32) {
    let f = |i: usize| f32::from_bits(NOCLIP_STICKS[i].load(Ordering::Relaxed));
    (f(0), f(1), f(2))
}

/// The multipliers of SUPER COURSE, SUPER SAUT and PUISSANCE (the player's choice, x2 to x50).
pub const MULTIPLIERS: [u32; 10] = [2, 5, 10, 15, 20, 25, 30, 35, 40, 50];
static RUN_MUL: AtomicU32 = AtomicU32::new(5);
static JUMP_MUL: AtomicU32 = AtomicU32::new(5);
static POWER_MUL: AtomicU32 = AtomicU32::new(5);
/// The explosions' size of BALLES EXPLOSIVES (10/12, after Kerosene's Explosion Size): X2 is the game's own size, each
/// step half of it more (X50: ten times, Kerosene's largest).
static BOOM_MUL: AtomicU32 = AtomicU32::new(2);

/// Which multiplier: 0 course, 1 saut, 2 puissance, 3 explosions.
fn multiplier_of(which: u8) -> &'static AtomicU32 {
    match which {
        0 => &RUN_MUL,
        1 => &JUMP_MUL,
        3 => &BOOM_MUL,
        _ => &POWER_MUL,
    }
}

/// A multiplier now (x2 to x50).
pub fn multiplier(which: u8) -> u32 {
    multiplier_of(which).load(Ordering::Relaxed)
}

/// The next or previous multiplier of the list.
pub(crate) fn step_multiplier(which: u8, step: i32) {
    let a = multiplier_of(which);
    let at = MULTIPLIERS.iter().position(|&m| m == a.load(Ordering::Relaxed)).unwrap_or(1) as i32;
    a.store(MULTIPLIERS[(at + step).clamp(0, MULTIPLIERS.len() as i32 - 1) as usize], Ordering::Relaxed);
}

/// The weather asked for (its type's hash; 0: none).
static WEATHER: AtomicU32 = AtomicU32::new(0);
/// METEO NORMALE: the overrides cleared (CLEAR_OVERRIDE_WEATHER, CLEAR_WEATHER_TYPE_PERSIST), not a type.
pub const WEATHER_NORMAL: u32 = 1;
/// The vehicle actions asked for (bits: `1 << VehicleAction as u8`).
static VEHICLE: AtomicU32 = AtomicU32::new(0);
/// A study asked by the test menu: the player's inventory found through the title's own getter and logged.
static INVENTORY: AtomicBool = AtomicBool::new(false);
/// A weapon collection to give and a weapon to equip (their hashes; 0: none), the armour to fill, a climb of 50 m.
static COLLECTION: AtomicU32 = AtomicU32::new(0);
static EQUIP: AtomicU32 = AtomicU32::new(0);
static ARMOUR: AtomicBool = AtomicBool::new(false);
static UP: AtomicBool = AtomicBool::new(false);
/// An outfit slot to make the active one (its hash; 0: none).
static OUTFIT: AtomicU32 = AtomicU32::new(0);
/// The weapon collections to give, in order (a weapon is given through the collection holding its preset; every
/// weapon at once is many of them, given one by one), and a step of 5 m forward.
static GIVES: std::sync::Mutex<VecDeque<u32>> = std::sync::Mutex::new(VecDeque::new());
/// How a weapon is given: by the title's inner give with its replacing step left out (true: the weapons add up, as
/// the Americas menu gives them), or by its native (false: each give replaces the last one of its kind).
static GIVE_ADDS: AtomicBool = AtomicBool::new(true);
/// A weapon to put on the ground in front of the character (its pickup tag; 0: none).
static DROP: AtomicU32 = AtomicU32::new(0);
static FORWARD: AtomicBool = AtomicBool::new(false);
/// Test menu (the autonomous Lucia-copy sessions, 02/12): the player's character sprints 40 m ahead (one key at a time).
static RUN: AtomicBool = AtomicBool::new(false);
/// A check asked by the test menu: which weapons of the list the character has (logged).
static CHECK: AtomicBool = AtomicBool::new(false);
/// Where the game adapter runs the natives: in a script's call of PLAYER_PED_ID (a script's thread context, which
/// the item system, PLAYER_ID and PAUSE_CLOCK need: the local player is found through it, TLS+0x1478) rather than
/// at the cheat processing (`hook cheats` of the test menu). The default since session 2026-11-29_23-56-51_auto:
/// PAUSE_CLOCK at the cheat processing crashed the title (its local player null), and gives made there never
/// reached the inventory, those made in a script did (sessions 22-30-04 and 23-18-12).
static SCRIPT_HOOK: AtomicBool = AtomicBool::new(true);

/// An argument of a native called by the test menu: the player's character or its vehicle (two slots each: their
/// 16-byte handles), or one 8-byte slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallArg {
    Character,
    Vehicle,
    Slot(u64),
    /// The address of one of the four [`CALL_BUFFERS`] (one slot).
    Buffer(u8),
}

/// Four buffers of 16 words a test call can point a native at (`b0`..`b3`): set by `buf`, kept between calls (one
/// call's record is the next one's input), logged after each call that used them.
pub static CALL_BUFFERS: [[AtomicU64; 16]; 4] = [const { [const { AtomicU64::new(0) }; 16] }; 4];

/// A garment to wear (its hash; 0: none), the characters whose own outfit is put back on and those whose look changed
/// since (Reset All then puts their outfit back on): a bit per character (its index in `garments::CHARACTERS`).
static WEAR: AtomicU32 = AtomicU32::new(0);
static LOOK_RESET: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static LOOK_CHANGED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Whose a garment is (Jason when it is not in the list).
fn whose(hash: u32) -> u8 {
    crate::garments::find(hash).map_or(0, |g| g.who)
}

/// A character model for the player (its 64-bit hash; 0: none).
static PLAYER_MODEL: AtomicU64 = AtomicU64::new(0);

/// Whether another character than Jason was asked for since (Reset All then asks for Jason back).
static PLAYER_CHANGED: AtomicBool = AtomicBool::new(false);

pub(crate) fn ask_player_model(model: u64) {
    PLAYER_CHANGED.store(model != crate::peds::JASON_MODEL, Ordering::Relaxed);
    PLAYER_MODEL.store(model, Ordering::Relaxed);
}

/// The player model asked for, once.
pub fn take_player_model() -> Option<u64> {
    if !crate::enabled() {
        return None;
    }
    match PLAYER_MODEL.swap(0, Ordering::Relaxed) {
        0 => None,
        m => Some(m),
    }
}

/// A category whose worn pieces come off (the character in the second byte, the category's index + 1 in the first;
/// 0: none), and what the menu believes is worn (the adapter keeps the truth: this marks the lists and words the
/// message).
static UNWEAR: AtomicU32 = AtomicU32::new(0);
/// Whether the garment asked comes off (it was worn).
static WEAR_OFF: AtomicBool = AtomicBool::new(false);
static WORN: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

/// Garment `hash` worn, or taken off if it is worn already (true: it was worn, it comes off).
pub(crate) fn ask_wear(hash: u32) -> bool {
    WEAR.store(hash, Ordering::Relaxed);
    LOOK_CHANGED.fetch_or(1 << whose(hash), Ordering::Relaxed);
    let mut worn = WORN.lock().unwrap_or_else(|e| e.into_inner());
    if worn.contains(&hash) {
        worn.retain(|&w| w != hash);
        WEAR_OFF.store(true, Ordering::Relaxed);
        return true;
    }
    WEAR_OFF.store(false, Ordering::Relaxed);
    if let Some(g) = crate::garments::find(hash) {
        worn.retain(|&w| crate::garments::find(w).is_none_or(|o| o.slot != g.slot));
    }
    worn.push(hash);
    false
}

/// Character `who`'s worn pieces of category `category` taken off.
pub(crate) fn ask_unwear(who: u8, category: u8) {
    UNWEAR.store((who as u32) << 8 | (category as u32 + 1), Ordering::Relaxed);
    LOOK_CHANGED.fetch_or(1 << who, Ordering::Relaxed);
    WORN.lock().unwrap_or_else(|e| e.into_inner()).retain(|&w| crate::garments::find(w).is_none_or(|g| g.who != who || g.category != category));
}

/// The category asked to come off, once: (character, category).
pub fn take_unwear() -> Option<(u8, u8)> {
    take_u32(&UNWEAR).map(|c| ((c >> 8) as u8, (c & 0xFF) as u8 - 1))
}

/// Whether the menu believes garment `hash` is worn.
pub fn is_worn(hash: u32) -> bool {
    WORN.lock().is_ok_and(|w| w.contains(&hash))
}

/// The garment asked to be worn, once, and whether it comes off instead.
pub fn take_wear() -> Option<(u32, bool)> {
    take_u32(&WEAR).map(|h| (h, WEAR_OFF.load(Ordering::Relaxed)))
}

/// What character `who` wears now, as the game adapter put it on (the menu's marks follow it).
pub fn set_worn(who: u8, hashes: Vec<u32>) {
    let mut worn = WORN.lock().unwrap_or_else(|e| e.into_inner());
    worn.retain(|&w| crate::garments::find(w).is_some_and(|g| g.who != who));
    worn.extend(hashes);
}

/// GARDES DU CORPS: a bodyguard of this model asked for (its 64-bit hash; 0: none), and all of them sent away.
static BODYGUARD: AtomicU64 = AtomicU64::new(0);
static GUARDS_AWAY: AtomicBool = AtomicBool::new(false);

pub(crate) fn ask_bodyguard(model: u64) {
    BODYGUARD.store(model, Ordering::Relaxed);
}

/// The bodyguards' weapon: 0 none, else the n-th weapon of the list that a collection gives.
static GUARD_WEAPON: AtomicU32 = AtomicU32::new(0);

fn guard_weapons() -> Vec<&'static crate::weapons::Entry> {
    crate::weapons::weapons().iter().filter(|w| w.give != 0).collect()
}

pub(crate) fn step_guard_weapon(step: i32) {
    let n = guard_weapons().len() as i32;
    let at = GUARD_WEAPON.load(Ordering::Relaxed) as i32;
    GUARD_WEAPON.store((at + step).rem_euclid(n + 1) as u32, Ordering::Relaxed);
}

pub(crate) fn guard_weapon_label() -> String {
    match GUARD_WEAPON.load(Ordering::Relaxed) {
        0 => "NONE".to_owned(),
        i => guard_weapons().get(i as usize - 1).map_or_else(|| "NONE".to_owned(), |w| w.label.clone()),
    }
}

/// The bodyguards' weapon: its collection (what the give takes) and its weaponspec (what equipping takes).
pub fn guard_weapon() -> Option<(u32, u32)> {
    match GUARD_WEAPON.load(Ordering::Relaxed) {
        0 => None,
        i => guard_weapons().get(i as usize - 1).map(|w| (w.give, w.hash)),
    }
}

/// VISAGE GOJO (06/12, the player: « si y a ce perso sans le masque et les cheveux pas en hérisson, propose-le dans le
/// mod menu »): which prepared model SKIN GOJO draws, each named by its own variable (set by scripts/play-darner.ps1,
/// made by scripts/import-gta5-ped.py from the add-on peds the player gave, or since 06/12 by scripts/import-sa-dff.py
/// from the San Andreas mod's Gojo.dff for the black T-shirt and wide white trousers of the player's image,
/// docs/custom/GOJO_VISAGES.md). A look whose variable is unset is skipped. Cosmetic: Reset All leaves it.
pub const GOJO_LOOKS: [(&str, &str); 6] = [
    ("BLINDFOLD", "LARP_MOD_MODEL"),
    ("EYES, HAIR DOWN", "LARP_MOD_MODEL_EYES"),
    ("REALISTIC (KNIVESOUT)", "LARP_MOD_MODEL_REAL"),
    ("BLACK T-SHIRT, WHITE PANTS", "LARP_MOD_MODEL_TSHIRT"),
    ("CURSED CLASH", "LARP_MOD_MODEL_JJK"),
    ("CURSED CLASH, EYES", "LARP_MOD_MODEL_JJK_EYES"),
];

/// The CURSED CLASH looks (18/12): GOJO's body of Jujutsu Kaisen Cursed Clash, made by tools/import-jjk-gltf.py, in its
/// two phases (the player in game: the two haircuts of one body drawn together were not him). Phase 1, CURSED CLASH: the
/// blindfold on the eyes, the spiky hair. Phase 2, CURSED CLASH, EYES: the blindfold down on the neck, the hair down, the
/// eyes shown. No launcher names them: when its variable is unset each is looked for in GOJO's own folder
/// (`characters\gojo\models\`), as SUKUNA's looks are, and offered only when the file is there. They have no form of
/// their own in a CUSTOM BATTLE (a form added after GOJO's four would move SUKUNA's and the later fighters' numbers):
/// there he is drawn as his last form.
const GOJO_BESIDE: [(usize, &str); 2] = [(4, "gojo-jjk.vmdl"), (5, "gojo-jjk-yeux.vmdl")];

/// The look chosen; `u32::MAX` until first read, then `LARP_MOD_MODEL_LOOK` (0 to 5; or bandeau, yeux, realiste,
/// tshirt, jjk, jjk-yeux).
static GOJO_LOOK: AtomicU32 = AtomicU32::new(u32::MAX);

fn gojo_look_there(i: usize) -> bool {
    gojo_look_path(i).is_some()
}

/// What `LARP_MOD_MODEL_LOOK` asks for: 0 bandeau (default), 1 yeux, 2 realiste, 3 tshirt, 4 jjk, 5 jjk-yeux.
fn gojo_look_asked(v: Option<&str>) -> usize {
    match v.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "yeux" | "eyes") => 1,
        Some("2" | "realiste" | "real") => 2,
        Some("3" | "tshirt" | "t-shirt") => 3,
        Some("4" | "jjk" | "cursedclash" | "cursed-clash") => GOJO_BESIDE[0].0,
        Some("5" | "jjk-yeux" | "jjk-eyes" | "jjkyeux") => GOJO_BESIDE[1].0,
        _ => 0,
    }
}

/// A GOJO look found in his own folder when its variable is unset: the CURSED CLASH ones alone ([`GOJO_BESIDE`]).
fn gojo_look_beside(i: usize) -> Option<std::ffi::OsString> {
    gojo_look_in(&crate::characters::root()?, i)
}

/// [`gojo_look_beside`] in the characters' folder `root`.
fn gojo_look_in(root: &std::path::Path, i: usize) -> Option<std::ffi::OsString> {
    let (_, file) = GOJO_BESIDE.iter().find(|(at, _)| *at == i)?;
    let path = root.join("gojo").join("models").join(file);
    path.is_file().then(|| path.into_os_string())
}

/// SUKUNA's looks (11/12): each a model of the San Andreas mod made by tools/import-sa-dff.py, named by its variable
/// or, when the variable is unset, looked for beside GOJO's (`characters\gojo\models\gojo.vmdl` gives
/// `characters\sukuna\models\<file>`). The SA mod's KIMONO is no longer offered (19/12, the player: "c'etait pas
/// lui car y en avait un 2eme qui etait la avant et c'etait lui que je voulais"); its file stays, his fifth form's
/// model in a CUSTOM BATTLE (`fighters`).
/// The two after them (19/12, the player: "le skin de base de sukuna et tu fais les 3 et tu mets cursed clash entre
/// parenthese"): Jujutsu Kaisen Cursed Clash's bodies, made by tools/import-jjk-gltf.py, his own (BASE KIMONO) and one
/// of the mods the player handed over (HEIAN, four arms and the mask). Two were taken out after the player saw them in
/// game: the gi with MAHORAGA's wheel, and the bare chest in MEGUMI's trousers, whose legs stayed thin however refitted
/// ("on va abandonner", then "retire le"). Only beside, in his folder: the launchers name none of them. In a CUSTOM
/// BATTLE they are fought in his last form's model (`settle`: the fighters' forms stay five, and the BASE KIMONO, fifth
/// here, is the KIMONO form's place).
pub const SUKUNA_LOOKS: [(&str, &str, &str); 6] = [
    ("UNIFORM", "LARP_MOD_MODEL_SUKUNA", "sukuna.vmdl"),
    ("SHIRT TORN", "LARP_MOD_MODEL_SUKUNA_BARE", "sukuna-bare.vmdl"),
    ("MEGUMI, BLACK", "LARP_MOD_MODEL_SUKUNA_MEGUMI", "sukuna-megumi-black.vmdl"),
    ("MEGUMI, WHITE", "LARP_MOD_MODEL_SUKUNA_MEGUMI_WHITE", "sukuna-megumi-white.vmdl"),
    ("BASE KIMONO (CURSED CLASH)", "LARP_MOD_MODEL_SUKUNA_JJK", "sukuna-jjk.vmdl"),
    ("HEIAN (CURSED CLASH)", "LARP_MOD_MODEL_SUKUNA_JJK_HEIAN", "sukuna-jjk-heian.vmdl"),
];
static SUKUNA_LOOK: AtomicU32 = AtomicU32::new(0);

/// Whether one of our characters is drawn in place of the player's (SKIN GOJO, SKIN SUKUNA or SKIN GOKU).
pub fn skin_on() -> bool {
    on(Feature::GojoSkin) || on(Feature::SukunaSkin) || on(Feature::GokuSkin)
}

/// Whether SKIN GOKU is switched on.
pub fn goku_skin() -> bool {
    is_set(Feature::GokuSkin)
}

/// SKIN GOKU on or off without the menu (the tests of what reads it).
pub fn set_goku_skin(on: bool) {
    set(Feature::GokuSkin, on);
}

/// Whether SKIN SUKUNA is switched on.
pub fn sukuna_skin() -> bool {
    is_set(Feature::SukunaSkin)
}

/// One skin at a time: switching one on switches the other off.
pub(crate) fn one_skin(f: Feature, on: bool) {
    if on && matches!(f, Feature::GojoSkin | Feature::SukunaSkin | Feature::GokuSkin) {
        for other in [Feature::GojoSkin, Feature::SukunaSkin, Feature::GokuSkin] {
            if other != f {
                set(other, false);
            }
        }
    }
}

/// GOJO's or SUKUNA's skin while a CUSTOM BATTLE has him played by the combat runtime, as the others are (the player, 14/12:
/// "il aura toujours la possibilité de mettre en custom battle tous les persos qu'on a"): what is worn then is SKIN GOKU, in
/// his form; and the form SKIN GOKU had before.
static LENT: std::sync::Mutex<Option<(Feature, usize)>> = std::sync::Mutex::new(None);

/// The skin a battle has taken the place of.
pub(crate) fn lent() -> Option<Feature> {
    LENT.lock().unwrap_or_else(|e| e.into_inner()).map(|l| l.0).filter(|s| goku_skin() && fighters::of(goku_form()).skin == Some(*s))
}

/// Called once something worn or the battle has changed: a battle begun, GOJO and SUKUNA fight with the runtime's moves
/// (guard, rush, gauges, what the other does to them); over, they have their own techniques again, untouched.
pub(crate) fn settle() {
    let mut lent = LENT.lock().unwrap_or_else(|e| e.into_inner());
    let on = crate::battle::on();
    if let Some((skin, before)) = *lent {
        let his = goku_skin() && fighters::of(goku_form()).skin == Some(skin);
        if his && on {
            return;
        }
        if his {
            set(Feature::GokuSkin, false);
            set(skin, true);
        }
        *lent = None;
        // (Another fighter taken meanwhile: his form is the one that counts.)
        if fighters::of(goku_form()).skin == Some(skin) {
            set_goku_form(before);
        }
        tracing::info!(skin = ?skin, "mod menu: BATTLE over, he has his own techniques again");
    }
    let worn = fighters::FIGHTERS.iter().find_map(|f| f.skin.filter(|s| is_set(*s)).map(|s| (f, s)));
    let Some((f, skin)) = worn.filter(|_| on) else { return };
    let look = if skin == Feature::GojoSkin { gojos_own_look() } else { SUKUNA_LOOK.load(Ordering::Relaxed) as usize };
    let form = f.first + look.min(f.forms - 1);
    if !form_there(form) || crate::forms::form(form).is_none() {
        tracing::warn!(who = f.name, "mod menu: BATTLE, his moves for it are not installed");
        return;
    }
    *lent = Some((skin, goku_form()));
    set_goku_form(form);
    set(Feature::GokuSkin, true);
    set(skin, false);
    tracing::info!(who = f.name, form, "mod menu: BATTLE, he fights with the runtime's moves");
}

fn sukuna_look_path(i: usize) -> Option<std::ffi::OsString> {
    let (_, var, file) = SUKUNA_LOOKS.get(i)?;
    if let Some(v) = std::env::var_os(var).filter(|v| !v.is_empty()) {
        return Some(v);
    }
    let path = crate::characters::root()?.join("sukuna").join("models").join(file);
    path.is_file().then(|| path.into_os_string())
}

pub(crate) fn step_sukuna_look(step: i32) {
    let n = SUKUNA_LOOKS.len() as i32;
    let mut at = SUKUNA_LOOK.load(Ordering::Relaxed) as i32;
    for _ in 0..n {
        at = (at + step.signum()).rem_euclid(n);
        if sukuna_look_path(at as usize).is_some() {
            break;
        }
    }
    SUKUNA_LOOK.store(at as u32, Ordering::Relaxed);
}

pub(crate) fn sukuna_look_label() -> String {
    let at = SUKUNA_LOOK.load(Ordering::Relaxed) as usize;
    if sukuna_look_path(at).is_none() {
        return "MODEL NOT FOUND".to_owned();
    }
    SUKUNA_LOOKS[at].0.to_owned()
}

/// The BT3 fighters' forms (`crate::fighters`), GOKU's first: each may be drawn by BT3's own model, prepared from the
/// player's own files by tools/providers/bt3_models.py into `characters\<who>\models\bt3`; GOKU's have ours too, under the
/// same names (11/12, made by tools/import-gta5-ped.py from MetaGTA's Goku): a file taken away gives our own model back.
/// BT3's model of form `i`, if it is there.
fn bt3_form_path(i: usize) -> Option<std::ffi::OsString> {
    let path = models(i)?.join("bt3").join(FORMS.get(i)?.file);
    path.is_file().then(|| path.into_os_string())
}

/// Whether form `i` is wanted drawn by BT3's model: as the player chose, or there is no other.
fn bt3_wanted(i: usize) -> bool {
    MODEL.get() || own_form_path(i).is_none()
}

/// Whether form `i` is drawn by BT3's model now.
fn bt3_drawn(i: usize) -> bool {
    bt3_wanted(i) && bt3_form_path(i).is_some()
}

/// The nodes of the model the player is drawn with, when it has its own ([`crate::nodes`]).
pub fn goku_nodes() -> Option<std::sync::Arc<crate::nodes::Nodes>> {
    if !is_set(Feature::GokuSkin) || !bt3_wanted(goku_shown()) {
        return crate::nodes::filmed();
    }
    crate::nodes::of(std::path::Path::new(&bt3_form_path(goku_shown())?))
}

/// What the player's form is drawn with, for a second body of his ([`crate::scene::Scene::puppets`]).
pub fn goku_model() -> Option<u32> {
    look_of(goku_shown()).map(|i| crate::props::LOOKS + i as u32)
}

/// The look form `i` is drawn with now (an index for [`gojo_look_path`]), if its model is there.
pub(crate) fn look_of(i: usize) -> Option<usize> {
    let first = GOJO_LOOKS.len() + SUKUNA_LOOKS.len();
    // GOJO and SUKUNA: the very models their skins have, already read, when they are his folder's.
    let who = fighters::of(i);
    if let Some(skin) = who.skin {
        let look = i - who.first + if skin == Feature::GojoSkin { 0 } else { GOJO_LOOKS.len() };
        let path = |p: Option<std::ffi::OsString>| p.map(std::path::PathBuf::from);
        if path(own_form_path(i)).is_some_and(|own| path(gojo_look_path(look)) == Some(own)) {
            return Some(look);
        }
    }
    if bt3_drawn(i) {
        return Some(first + FORMS.len() + i);
    }
    own_form_path(i).map(|_| first + i)
}

/// The look of the Stand of form `i`'s fighter.
pub(crate) fn stand_look(i: usize) -> usize {
    let who = fighters::of(i);
    GOJO_LOOKS.len() + SUKUNA_LOOKS.len() + 2 * FORMS.len() + fighters::FIGHTERS.iter().position(|f| f == who).unwrap_or(0)
}

/// The looks to have read before they are asked for: the other forms' models of BT3's, the nearest to his first, and
/// their nodes. A form taken in the middle of a technique (SUPER SPIRIT BOMB's last push) is there at once, whole.
pub fn looks_ahead() -> Vec<usize> {
    if !is_set(Feature::GokuSkin) {
        return Vec::new();
    }
    let at = goku_shown();
    if !bt3_wanted(at) {
        // Ours: the one the other is about to take.
        return crate::battle::next_any().and_then(look_of).into_iter().collect();
    }
    let mut forms: Vec<usize> = fighters::of(at).range().filter(|i| !fighters::of(at).costumes() && bt3_form_path(*i).is_some()).collect();
    forms.sort_by_key(|i| i.abs_diff(at));
    // The one the other is about to take, if it is another fighter's.
    forms.extend(crate::battle::next_any().filter(|i| !fighters::of(at).range().contains(i)));
    forms.into_iter().filter(|i| nodes_of(*i).is_some()).filter_map(look_of).collect()
}

/// The nodes of the model form `i` is drawn with, when it has its own.
pub(crate) fn nodes_of(i: usize) -> Option<std::sync::Arc<crate::nodes::Nodes>> {
    if !bt3_wanted(i) {
        return None;
    }
    crate::nodes::of(std::path::Path::new(&bt3_form_path(i)?))
}

/// Told rather than flipped (the films off the game).
pub fn draws_bt3(on: bool) {
    if MODEL.get() != on {
        flip_model();
    }
}

pub(crate) fn flip_model() {
    MODEL.flip();
}

/// The menu's MODEL SOURCE: which model this form has, and why when it is not the one asked for.
pub(crate) fn model_label() -> String {
    let i = goku_shown();
    match (bt3_wanted(i), bt3_form_path(i).is_some()) {
        (false, _) => "CURRENT",
        (true, true) if !fighters::form(i).modded => "BT3 ORIGINAL",
        (true, true) => "BT3 MODDED",
        (true, false) => "CURRENT (BT3 FILE NOT FOUND)",
    }
    .to_owned()
}

/// The form he has taken (an index of [`FORMS`]): whose it is says which fighter he plays.
static GOKU_FORM: AtomicU32 = AtomicU32::new(0);

/// Our own model of form `i` (GOKU's alone), if it is there.
fn own_form_path(i: usize) -> Option<std::ffi::OsString> {
    if !fighters::of(i).ours {
        return None;
    }
    let path = models(i)?.join(FORMS.get(i)?.file);
    path.is_file().then(|| path.into_os_string())
}

/// Whether form `i` can be taken: a model of it is there.
pub fn form_there(i: usize) -> bool {
    own_form_path(i).is_some() || bt3_form_path(i).is_some()
}

fn models(i: usize) -> Option<std::path::PathBuf> {
    Some(crate::characters::root()?.join(fighters::of(i).folder).join("models"))
}

/// The form he has taken.
pub fn goku_form() -> usize {
    (GOKU_FORM.load(Ordering::Relaxed) as usize).min(FORMS.len() - 1)
}

/// Fighter `i` of `fighters::FIGHTERS` played, in his first form, or nobody when he is already. Whether he is now.
pub(crate) fn play_fighter(i: usize) -> bool {
    let Some(f) = fighters::FIGHTERS.get(i) else { return false };
    let on = !plays_fighter(i);
    if on {
        set_goku_form(f.first);
    }
    set(Feature::GokuSkin, on);
    one_skin(Feature::GokuSkin, on);
    on
}

/// Whether the fighter of the form taken has `f`: each of GOKU's own techniques is the one of another's panel that answers
/// for it (`forms::Form::commands`), or nothing.
pub fn his(f: FunAction) -> bool {
    let form = goku_form();
    let Some(name) = commanded(f).filter(|_| form >= fighters::FIGHTERS[0].forms) else { return true };
    crate::forms::form(form).is_some_and(|its| match f {
        FunAction::GokuKamehameha => its.kame.is_some(),
        FunAction::GokuSuperKamehameha if its.superkame.is_some() => true,
        _ => its.commands.iter().any(|c| c.0 == name),
    })
}

/// The files' name of a technique that is GOKU's own.
pub fn commanded(f: FunAction) -> Option<&'static str> {
    Some(match f {
        FunAction::GokuKamehameha => "kame",
        FunAction::GokuSuperKamehameha => "superkame",
        FunAction::GokuInstantKamehameha => "instant",
        FunAction::GokuSpiritBomb => "spirit_bomb",
        FunAction::GokuKiai => "kiai",
        FunAction::GokuTeleport => "teleport",
        FunAction::GokuKick => "kick",
        _ => return None,
    })
}

/// Whether fighter `i` is the one worn.
pub(crate) fn plays_fighter(i: usize) -> bool {
    is_set(Feature::GokuSkin) && fighters::FIGHTERS.get(i).is_some_and(|f| f == fighters::of(goku_form()))
}

/// The form he is drawn in for the length of a scene, whatever he has taken (u32::MAX: his own).
static GOKU_SHOWN: AtomicU32 = AtomicU32::new(u32::MAX);

/// SUPER SPIRIT BOMB turns him SUPER SAIYAN while it lasts: his look alone, his moves and gauges stay his form's.
pub fn show_form(i: Option<usize>) {
    GOKU_SHOWN.store(i.filter(|i| form_there(*i)).map_or(u32::MAX, |i| i as u32), Ordering::Relaxed);
}

/// The form GOKU is drawn in.
pub fn goku_shown() -> usize {
    Some(GOKU_SHOWN.load(Ordering::Relaxed) as usize).filter(|i| *i < FORMS.len()).unwrap_or_else(goku_form)
}

/// GOKU takes form `i` (the game adapter, at a transformation; the menu's GOKU FORM).
pub fn set_goku_form(i: usize) {
    GOKU_FORM.store(i.min(FORMS.len() - 1) as u32, Ordering::Relaxed);
}

/// The next of the same fighter's forms whose model is there (back for a negative `step`), from `from`.
pub fn goku_next_form(from: usize, step: i32) -> usize {
    let his = fighters::of(from).range();
    let n = his.len() as i32;
    let mut at = (from - his.start) as i32;
    for _ in 0..n {
        at = (at + step.signum()).rem_euclid(n);
        if form_there(his.start + at as usize) {
            return his.start + at as usize;
        }
    }
    from
}

/// Who is played now, for the menu.
pub(crate) fn played() -> String {
    if goku_skin() {
        let form = goku_form();
        return format!("{}, {}", fighters::of(form).name, fighters::form(form).name);
    }
    if is_set(Feature::GojoSkin) {
        "GOJO SATORU"
    } else if sukuna_skin() {
        "SUKUNA"
    } else {
        "YOURSELF"
    }
    .to_owned()
}

/// GOKU flies (FLIGHT on): the pads' left stick and triggers and the keyboard's moving keys are his, as NO-CLIP's.
static GOKU_FLYING: AtomicBool = AtomicBool::new(false);

pub fn set_goku_flying(on: bool) {
    if !on {
        crate::controls::stop_fast("on the ground");
    }
    GOKU_FLYING.store(on, Ordering::Relaxed);
}

pub fn goku_flying() -> bool {
    GOKU_FLYING.load(Ordering::Relaxed)
}

/// LOCAL (12/12): the button of a technique charged while held (GOKU's KAMEHAMEHA: X, or B under RB), as held now.
static CHARGE_KEY: AtomicBool = AtomicBool::new(false);
static CHARGE_PAD: AtomicBool = AtomicBool::new(false);

pub(crate) fn charge_pad_in(down: bool) {
    CHARGE_PAD.store(down, Ordering::Relaxed);
}

/// LOCAL (12/12): how GOKU is played, set once from the launch settings or his settings' file (`crate::prefs`) then by the
/// menu: his ki as BT3 counts it or without end (`ki`), a KAMEHAMEHA held until its button is let go or gone by itself at
/// its whole charge as in BT3 (`charge`), BT3's effects when the player has them or the plugin's (`effects`).
struct Choice {
    now: AtomicU8,
    env: &'static str,
    key: &'static str,
    /// What the file says for off and for on, and which one without it.
    names: [&'static str; 2],
    first: bool,
}

const fn choice(env: &'static str, key: &'static str, names: [&'static str; 2], first: bool) -> Choice {
    Choice { now: AtomicU8::new(2), env, key, names, first }
}

static KI_FREE: Choice = choice("LARP_GOKU_KI", "ki", ["bt3", "free"], false);
static STRICT: Choice = choice("LARP_GOKU_STRICT", "charge", ["held", "strict"], false);
static EFFECTS: Choice = choice("LARP_GOKU_EFFECTS", "effects", ["ours", "bt3"], true);
static SCENES: Choice = choice("LARP_MOD_SCENE_CAMERAS", "scene_cameras", ["off", "on"], true);
static MODEL: Choice = choice("LARP_GOKU_MODEL", "model", ["current", "bt3"], false);

impl Choice {
    fn get(&self) -> bool {
        if self.now.load(Ordering::Relaxed) == 2 {
            let said = crate::prefs::chosen(self.env, self.key);
            let on = said.map_or(self.first, |v| v == self.names[1] || v == "1");
            self.now.store(u8::from(on), Ordering::Relaxed);
        }
        self.now.load(Ordering::Relaxed) == 1
    }
    fn flip(&self) {
        self.now.store(u8::from(!self.get()), Ordering::Relaxed);
        crate::prefs::save();
    }
}

/// What `crate::prefs` writes of these.
pub(crate) fn goku_choices() -> Vec<(&'static str, &'static str)> {
    let mut all: Vec<_> = [&KI_FREE, &STRICT, &EFFECTS, &MODEL, &SCENES].map(|c| (c.key, c.names[usize::from(c.get())])).into();
    all.push(("sounds", VOICE_NAMES[voices()]));
    all.extend(crate::controls::ALL.iter().map(|p| (p.key, p.name())));
    all
}

pub fn ki_free() -> bool {
    KI_FREE.get()
}

pub fn strict() -> bool {
    STRICT.get()
}

/// BT3's effects are wanted (they show only where the player's own files are).
pub fn bt3_effects() -> bool {
    EFFECTS.get()
}

/// The great techniques are seen as their source shows them, for who has its cameras.
pub fn scene_cameras() -> bool {
    SCENES.get()
}

pub(crate) fn flip_scene_cameras() {
    SCENES.flip();
}

pub(crate) fn flip_ki_free() {
    KI_FREE.flip();
}

pub(crate) fn flip_strict() {
    STRICT.flip();
}

pub(crate) fn flip_effects() {
    EFFECTS.flip();
}

/// Whose sounds GOKU has: 0 the plugin's, 1 and 2 those of the player's own BT3 in Japanese and in English, when their
/// folder is there (`crate::sounds`). `LARP_GOKU_VOICES` (`ours`, `ja`, `en`), else his settings' file, else Japanese.
static VOICES: AtomicU8 = AtomicU8::new(u8::MAX);
pub const VOICE_NAMES: [&str; 3] = ["ours", "ja", "en"];

pub fn voices() -> usize {
    if VOICES.load(Ordering::Relaxed) == u8::MAX {
        let said = crate::prefs::chosen("LARP_GOKU_VOICES", "sounds").unwrap_or_default();
        VOICES.store(VOICE_NAMES.iter().position(|n| said == *n).unwrap_or(1) as u8, Ordering::Relaxed);
    }
    VOICES.load(Ordering::Relaxed) as usize
}

pub(crate) fn step_voices(step: i32) {
    VOICES.store((voices() as i32 + step.signum()).rem_euclid(3) as u8, Ordering::Relaxed);
    crate::prefs::save();
}

pub fn charge_held() -> bool {
    CHARGE_KEY.load(Ordering::Relaxed) || CHARGE_PAD.load(Ordering::Relaxed)
}

/// LOCAL (12/12): the fight's buttons as held now (`crate::remote`'s bits), the keyboard's and the pad's; whether one of
/// GOKU's blows or shots runs (then V and the left click go on with the combo).
static FIGHT_KEYS: AtomicU32 = AtomicU32::new(0);
static FIGHT_PAD: AtomicU32 = AtomicU32::new(0);
static FIGHTING: AtomicBool = AtomicBool::new(false);
/// The player moves, jumps or aims by the keyboard or mouse (he leaves his guard).
static LEAVES_GUARD: AtomicBool = AtomicBool::new(false);

pub fn set_fighting(on: bool) {
    FIGHTING.store(on, Ordering::Relaxed);
}

pub fn fighting() -> bool {
    FIGHTING.load(Ordering::Relaxed)
}

/// The fight's buttons the pad holds ([`crate::remote::STRIKE`]...).
pub fn fight_pad_in(now: u32) {
    dodges(FIGHT_PAD.swap(now, Ordering::Relaxed), now);
}

/// The dash's button went down: told once, as a press. (Until 12/12 only its being held was told, and every step, dash and
/// vanish waits for a press: none ever came from his keyboard or his pad.) The others are asked as techniques
/// ([`ask_fun`]).
fn dodges(was: u32, now: u32) {
    let went = now & !was & crate::remote::DODGE;
    if went != 0 {
        crate::controls::press(went);
    }
}

/// The pad's two shoulders held, nothing else, for this long: GOKU recharges his ki (they are the strong techniques' too,
/// asked at once by a third button).
const RECHARGE_AFTER_MS: u64 = 250;

/// Whether the pad asks for the recharge at `now`, both shoulders `held` (and nothing else pressed); `since`: the moment
/// they were.
pub(crate) fn recharge_step(held: bool, since: &mut Option<u64>, now: u64) -> bool {
    if !held {
        *since = None;
        return false;
    }
    now.saturating_sub(*since.get_or_insert(now)) >= RECHARGE_AFTER_MS
}

pub fn fight_held() -> u32 {
    FIGHT_KEYS.load(Ordering::Relaxed) | FIGHT_PAD.load(Ordering::Relaxed)
}

/// The key that recharges GOKU's ki while held: B, the only one near the others that the title's keyboard and ours leave.
pub const RECHARGE_KEY: u8 = 0x42;
/// The key of GOKU's dash, steps and vanish: N, beside it, free too.
pub const DASH_KEY: u8 = 0x4E;

/// The keys of the fight (virtual keys): [`RECHARGE_KEY`] the recharge; W the ki (Shift when it goes down: the volley; Ctrl: KIAI, not the fight's),
/// V the blows under Ctrl, or alone once he fights, as the left click.
/// The keys of the fight held, for a film of one.
pub fn film_holds(buttons: u32) {
    FIGHT_KEYS.store(buttons, Ordering::Relaxed);
}

fn fight_keys_in(free: bool, down: &impl Fn(u8) -> bool) {
    use crate::remote::{CHARGE, DODGE, GUARD, KI, STRIKE, VOLLEY};
    let was = FIGHT_KEYS.load(Ordering::Relaxed);
    let (shift, ctrl) = (down(0x10), down(0x11));
    // What his keys ask for with Shift and Ctrl as they are ([`crate::keys`], the player's choice).
    let key = |f| crate::keys::of(crate::keys::GOKU_AT, crate::keys::Power::Fun(f)).map(|k| k & 0xFF).filter(|k| free && down(*k as u8));
    let asks = |k: u16| crate::keys::pressed_by(crate::keys::GOKU_AT, k | if shift { crate::KEY_SHIFT } else { 0 } | if ctrl { crate::KEY_CTRL } else { 0 });
    let (blast, volley) = (key(FunAction::GokuKiBlast), key(FunAction::GokuKiBarrage));
    let w = match was & (KI | VOLLEY) {
        // As it went down: Shift let go first does not make a charge of a volley.
        KI if blast.is_some() => KI,
        VOLLEY if volley.is_some() => VOLLEY,
        _ => match blast.or(volley).and_then(asks) {
            Some(crate::keys::Power::Fun(FunAction::GokuKiBlast)) => KI,
            Some(crate::keys::Power::Fun(FunAction::GokuKiBarrage)) => VOLLEY,
            _ => 0,
        },
    };
    let click = free && fighting() && down(0x01);
    let v = key(FunAction::GokuCombo).is_some_and(|k| was & STRIKE != 0 || asks(k) == Some(crate::keys::Power::Fun(FunAction::GokuCombo)));
    let press = |k: u8| free && k != 0 && down(k);
    let now = w | if click || v { STRIKE } else { 0 } | if press(crate::controls::recharge_key()) { CHARGE } else { 0 } | if press(crate::controls::dash_key()) { DODGE } else { 0 };
    let now = now | if press(crate::controls::guard_key()) { GUARD } else { 0 };
    FIGHT_KEYS.store(now, Ordering::Relaxed);
    dodges(was, now);
    if now & !was != 0 {
        crate::controls::used(false);
    }
    static CLICKED: AtomicBool = AtomicBool::new(false);
    if click && !CLICKED.load(Ordering::Relaxed) {
        ask_fun(FunAction::GokuCombo);
    }
    CLICKED.store(free && down(0x01), Ordering::Relaxed);
    let moves = free && crate::keys::walking().into_iter().chain([0x26, 0x28, 0x25, 0x27, 0x20, 0x01, 0x02]).any(down);
    LEAVES_GUARD.store(moves, Ordering::Relaxed);
}

/// SUKUNA's DASH (CURSED CLASH) runs while its button or its key is held (the player, 20/12: "courir tout en maintenant X").
static SUKUNA_RUN_PAD: AtomicBool = AtomicBool::new(false);
static SUKUNA_RUN_KEY: AtomicBool = AtomicBool::new(false);

pub(crate) fn dash_pad_in(on: bool) {
    SUKUNA_RUN_PAD.store(on, Ordering::Relaxed);
}

pub(crate) fn dash_key_in(on: bool) {
    SUKUNA_RUN_KEY.store(on, Ordering::Relaxed);
}

/// Whether the DASH's button or key is held now.
pub fn sukuna_dash_held() -> bool {
    SUKUNA_RUN_PAD.load(Ordering::Relaxed) || SUKUNA_RUN_KEY.load(Ordering::Relaxed)
}

/// The stick of the pad or the moving keys, right and ahead, within 1.
pub fn fight_stick() -> [f32; 2] {
    let ((px, py, _), (kx, ky, _)) = (pad_raw(), move_keys());
    [(px + kx).clamp(-1.0, 1.0), (py + ky).clamp(-1.0, 1.0)]
}

/// The player wants to move (or to use a weapon): GOKU leaves his guard. The stick from a fifth of its way (a worn one
/// rests under it; a lighter push is seen by his body's own speed), a trigger half pressed.
pub fn leaves_guard() -> bool {
    let (x, y, triggers) = pad_raw();
    LEAVES_GUARD.load(Ordering::Relaxed) || x.hypot(y) > 0.2 || triggers.abs() > 0.4
}

/// LOCAL (12/12): whether the KAMEHAMEHA is the one in phases (`crate::kame`): `LARP_MOD_KAMEHAMEHA` (`classic`: the old
/// one), then as the menu set it. Without its clips the old one plays whatever this says.
static KAME: AtomicU8 = AtomicU8::new(2);

pub fn kame_phases() -> bool {
    match KAME.load(Ordering::Relaxed) {
        2 => {
            let on = std::env::var("LARP_MOD_KAMEHAMEHA").map_or(true, |v| !v.trim().eq_ignore_ascii_case("classic"));
            KAME.store(u8::from(on), Ordering::Relaxed);
            on
        }
        v => v == 1,
    }
}

pub fn set_kame_phases(on: bool) {
    KAME.store(u8::from(on), Ordering::Relaxed);
}

/// The keyboard's moving keys while held (f32 bits): right less left, forward less back, up less down.
static MOVE_KEYS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

/// The keyboard's moving keys as held now (Windows virtual keys, as the layout names them): Z or the up arrow
/// forward, S or down back, Q or left to the left, D or right to the right (an AZERTY keyboard's; the same places on
/// the others), Space up, Ctrl down, Shift faster. Zero while the menu is open.
pub fn move_keys_in(down: impl Fn(u8) -> bool) {
    let free = crate::enabled() && !crate::is_open();
    let goku = free && is_set(Feature::GokuSkin);
    crate::controls::walks_in(&down);
    let technique = crate::controls::keys_in(goku, &down);
    if !goku {
        crate::controls::panel_key_in(free && skin_on(), &down);
    }
    let held = |f| crate::keys::of(crate::keys::GOKU_AT, crate::keys::Power::Fun(f)).is_some_and(|k| down(k as u8));
    let beam = goku && [FunAction::GokuKamehameha, FunAction::GokuSuperKamehameha, FunAction::GokuInstantKamehameha].into_iter().any(held);
    CHARGE_KEY.store(beam || technique, Ordering::Relaxed);
    fight_keys_in(goku, &down);
    crate::controls::duel_keys(goku, &down);
    let axis = |plus: &[u8], minus: &[u8]| -> f32 {
        if !free {
            return 0.0;
        }
        f32::from(u8::from(plus.iter().any(|&k| down(k)))) - f32::from(u8::from(minus.iter().any(|&k| down(k))))
    };
    let [ahead, back, left, right] = crate::keys::walking();
    let fast = if free && down(0x10) { 2.5 } else { 1.0 };
    let v = [axis(&[right, 0x27], &[left, 0x25]) * fast, axis(&[ahead, 0x26], &[back, 0x28]) * fast, axis(&[0x20], &[0x11]) * fast];
    for (a, x) in MOVE_KEYS.iter().zip(v) {
        a.store(x.to_bits(), Ordering::Relaxed);
    }
}

/// The keyboard's moving keys (see [`move_keys_in`]): right, forward, up.
pub fn move_keys() -> (f32, f32, f32) {
    let f = |i: usize| f32::from_bits(MOVE_KEYS[i].load(Ordering::Relaxed));
    (f(0), f(1), f(2))
}

/// The look our drawing shows (the renderers ask each frame): an index of [`GOJO_LOOKS`], or past them SUKUNA's
/// (`GOJO_LOOKS.len() + i`) while SKIN SUKUNA is on and its model is there, or past those GOKU's forms, then BT3's models
/// of them.
pub fn gojo_look() -> usize {
    if is_set(Feature::GokuSkin) {
        if let Some(look) = look_of(goku_shown()) {
            return look;
        }
    }
    if is_set(Feature::SukunaSkin) {
        let i = SUKUNA_LOOK.load(Ordering::Relaxed) as usize;
        if sukuna_look_path(i).is_some() {
            return GOJO_LOOKS.len() + i;
        }
    }
    gojos_own_look()
}

/// GOJO's own look, whoever is played: the menu's line asked [`gojo_look`] and went past the end of his looks while
/// another character was on (13/12, found by the menu's film).
fn gojos_own_look() -> usize {
    let at = GOJO_LOOK.load(Ordering::Relaxed);
    if at != u32::MAX {
        return at as usize;
    }
    let asked = gojo_look_asked(std::env::var("LARP_MOD_MODEL_LOOK").ok().as_deref());
    let look = if gojo_look_there(asked) { asked } else { 0 };
    GOJO_LOOK.store(look as u32, Ordering::Relaxed);
    look
}

/// The model file of look `i` (its variable's value), if named.
pub fn gojo_look_path(i: usize) -> Option<std::ffi::OsString> {
    if i >= GOJO_LOOKS.len() + SUKUNA_LOOKS.len() {
        let i = i - GOJO_LOOKS.len() - SUKUNA_LOOKS.len();
        if let Some(who) = i.checked_sub(2 * FORMS.len()) {
            return crate::stands::model_path(fighters::FIGHTERS.get(who)?.first).map(Into::into);
        }
        return if i < FORMS.len() { own_form_path(i) } else { bt3_form_path(i - FORMS.len()) };
    }
    if i >= GOJO_LOOKS.len() {
        return sukuna_look_path(i - GOJO_LOOKS.len());
    }
    GOJO_LOOKS.get(i).and_then(|(_, var)| std::env::var_os(var)).filter(|v| !v.is_empty()).or_else(|| gojo_look_beside(i))
}

/// The next look along [`GOJO_LOOKS`] (back for a negative `step`) whose model is named.
fn next_look(from: usize, step: i32, there: impl Fn(usize) -> bool) -> usize {
    let n = GOJO_LOOKS.len() as i32;
    let d = if step < 0 { -1 } else { 1 };
    let mut at = from as i32;
    for _ in 0..n {
        at = (at + d).rem_euclid(n);
        if there(at as usize) {
            return at as usize;
        }
    }
    from
}

pub(crate) fn step_gojo_look(step: i32) {
    GOJO_LOOK.store(next_look(gojos_own_look(), step, gojo_look_there) as u32, Ordering::Relaxed);
}

pub(crate) fn gojo_look_label() -> String {
    let at = gojos_own_look();
    if (0..GOJO_LOOKS.len()).filter(|&i| gojo_look_there(i)).count() <= 1 {
        return format!("{} (ONLY MODEL READY)", GOJO_LOOKS[at].0);
    }
    GOJO_LOOKS[at].0.to_owned()
}

/// The bodyguard's setup after its creation (on by default; off: the creation alone, for the study).
static GUARD_SETUP: AtomicBool = AtomicBool::new(true);

/// Where the bodyguard is made: at the title's cheat processing (default) or at a script's pass.
static GUARD_AT_CHEATS: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_guard_at_cheats(on: bool) {
    GUARD_AT_CHEATS.store(on, Ordering::Relaxed);
}

pub fn guard_at_cheats() -> bool {
    GUARD_AT_CHEATS.load(Ordering::Relaxed)
}

pub(crate) fn set_guard_setup(on: bool) {
    GUARD_SETUP.store(on, Ordering::Relaxed);
}

pub fn guard_setup() -> bool {
    GUARD_SETUP.load(Ordering::Relaxed)
}

/// RECRUTER: the nearest pedestrian made a bodyguard, asked once.
static RECRUIT: AtomicBool = AtomicBool::new(false);

pub(crate) fn ask_recruit() {
    RECRUIT.store(true, Ordering::Relaxed);
}

pub fn take_recruit() -> bool {
    crate::enabled() && RECRUIT.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_guards_away() {
    GUARDS_AWAY.store(true, Ordering::Relaxed);
}

/// The bodyguards' orders (from Bodyguard Menu 1.7's): 1 SUIVRE, 2 ATTENDRE ICI, 3 RENVOYER LE PLUS PROCHE, 4 RENVOYER
/// LE DERNIER; 0 none.
static GUARD_ORDER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn ask_guard_order(order: u8) {
    GUARD_ORDER.store(order, Ordering::Relaxed);
}

/// An order for the guards, once per request.
pub fn take_guard_order() -> Option<u8> {
    if !crate::enabled() {
        return None;
    }
    match GUARD_ORDER.swap(0, Ordering::Relaxed) {
        0 => None,
        o => Some(o),
    }
}

/// A bodyguard asked for (its model), once per request.
pub fn take_bodyguard() -> Option<u64> {
    if !crate::enabled() {
        return None;
    }
    match BODYGUARD.swap(0, Ordering::Relaxed) {
        0 => None,
        m => Some(m),
    }
}

/// The test file's ENEMIES (04/12, for GOJO's tests without GOD MODE): `foe <model>` makes a character of that model as a
/// bodyguard is made, then sets it against the player instead (armed with the guards' weapon, if one is picked);
/// `status` logs the player's health and the enemies' once.
static FOE: AtomicBool = AtomicBool::new(false);
static STATUS: AtomicBool = AtomicBool::new(false);

pub(crate) fn ask_foe(model: u64) {
    FOE.store(true, Ordering::Relaxed);
    BODYGUARD.store(model, Ordering::Relaxed);
}

/// Whether the character asked with [`take_bodyguard`] is an enemy (asked once with it).
pub fn take_foe() -> bool {
    FOE.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_status() {
    STATUS.store(true, Ordering::Relaxed);
}

pub fn take_status() -> bool {
    crate::enabled() && STATUS.swap(false, Ordering::Relaxed)
}

/// `unstick <n>`: one way of giving the player its moves back, tried alone (see the game adapter).
static UNSTICK: AtomicU32 = AtomicU32::new(0);

static GORE: AtomicU32 = AtomicU32::new(0);

/// `gore <n>`: a way of bursting the nearest character's head tried once (tests).
pub(crate) fn ask_gore(way: u32) {
    GORE.store(way, Ordering::Relaxed);
}

pub fn take_gore() -> Option<u32> {
    if !crate::enabled() {
        return None;
    }
    take_u32(&GORE)
}

/// `boom <m>`: a seen grenade m metres before the player, once (camera tests).
static BOOM: AtomicU32 = AtomicU32::new(0);

pub(crate) fn ask_boom(m: u32) {
    BOOM.store(m, Ordering::Relaxed);
}

pub fn take_boom() -> Option<u32> {
    if !crate::enabled() {
        return None;
    }
    take_u32(&BOOM)
}

/// `camfix <bits>`: what brings the title's camera back when it is held far from the player (modgame's cam_watch).
/// u32::MAX: not set (modgame's default).
static CAM_FIX: AtomicU32 = AtomicU32::new(u32::MAX);

pub(crate) fn set_cam_fix(n: u32) {
    CAM_FIX.store(n, Ordering::Relaxed);
}

pub fn cam_fix() -> Option<u32> {
    Some(CAM_FIX.load(Ordering::Relaxed)).filter(|&n| n != u32::MAX)
}

pub(crate) fn ask_unstick(way: u32) {
    UNSTICK.store(way, Ordering::Relaxed);
}

/// `hold <n>`: how GOJO's techniques hold the player (0: as LARP_GOJO_HOLD says; 1 free; 2 frozen only; 3 standing
/// still only; 4 both), for the tests of the stuck player.
static GOJO_HOLD: AtomicU32 = AtomicU32::new(0);

pub(crate) fn set_gojo_hold(mode: u32) {
    GOJO_HOLD.store(mode, Ordering::Relaxed);
}

pub fn gojo_hold_mode() -> u32 {
    GOJO_HOLD.load(Ordering::Relaxed)
}

pub fn take_unstick() -> Option<u32> {
    if !crate::enabled() {
        return None;
    }
    take_u32(&UNSTICK)
}

/// The bodyguards sent away, once per request.
pub fn take_guards_away() -> bool {
    crate::enabled() && GUARDS_AWAY.swap(false, Ordering::Relaxed)
}

/// The last look put on, as the game adapter put it on (whose, its {item, variant} words), for MES TENUES.
static LOOK_ELEMENTS: std::sync::Mutex<(u8, Vec<u64>)> = std::sync::Mutex::new((0, Vec::new()));
/// A kept outfit to put back on (whose, its elements; None: none asked).
static LOOK_SET: std::sync::Mutex<Option<(u8, Vec<u64>)>> = std::sync::Mutex::new(None);

/// The look character `who` wears now ({item, variant} words), from the game adapter.
pub fn set_look_elements(who: u8, elements: Vec<u64>) {
    *LOOK_ELEMENTS.lock().unwrap_or_else(|e| e.into_inner()) = (who, elements);
}

pub(crate) fn look_elements() -> (u8, Vec<u64>) {
    LOOK_ELEMENTS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A kept outfit put on the character whose pieces it holds.
pub(crate) fn ask_look_set(elements: Vec<u64>) -> u8 {
    WEAR.store(0, Ordering::Relaxed);
    UNWEAR.store(0, Ordering::Relaxed);
    let who = crate::garments::whose(&elements);
    LOOK_CHANGED.fetch_or(1 << who, Ordering::Relaxed);
    *LOOK_SET.lock().unwrap_or_else(|e| e.into_inner()) = Some((who, elements));
    who
}

/// A kept outfit to put on (whose, its elements), once per request.
pub fn take_look_set() -> Option<(u8, Vec<u64>)> {
    if !crate::enabled() {
        return None;
    }
    LOOK_SET.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// A piece of Jason's body layer left out of the next looks (test: which piece is what; 0: none).
pub static BODY_SKIP: AtomicU32 = AtomicU32::new(0);

/// Character `who`'s own outfit put back on.
pub(crate) fn ask_look_reset(who: u8) {
    WEAR.store(0, Ordering::Relaxed);
    UNWEAR.store(0, Ordering::Relaxed);
    WORN.lock().unwrap_or_else(|e| e.into_inner()).retain(|&w| crate::garments::find(w).is_some_and(|g| g.who != who));
    LOOK_RESET.fetch_or(1 << who, Ordering::Relaxed);
    LOOK_CHANGED.fetch_and(!(1 << who), Ordering::Relaxed);
}

/// A character whose own outfit was asked to be put back on (Jason first), once.
pub fn take_look_reset() -> Option<u8> {
    let asked = LOOK_RESET.load(Ordering::Relaxed);
    if asked == 0 {
        return None;
    }
    let who = asked.trailing_zeros() as u8;
    LOOK_RESET.fetch_and(!(1 << who), Ordering::Relaxed);
    Some(who)
}

/// An outfit collection to put on the player's character by the title's own functions (its handle; 0: none).
static OUTFIT_APPLY: AtomicU32 = AtomicU32::new(0);

pub(crate) fn ask_outfit_apply(handle: u32) {
    OUTFIT_APPLY.store(handle, Ordering::Relaxed);
}

/// The outfit collection asked to be put on, once (0: none).
pub fn take_outfit_apply() -> u32 {
    OUTFIT_APPLY.swap(0, Ordering::Relaxed)
}

/// Buffer `i`'s words from the first on set to `words`, the rest of it cleared.
pub(crate) fn set_buffer(i: usize, words: &[u64]) {
    if let Some(b) = CALL_BUFFERS.get(i) {
        for (k, w) in b.iter().enumerate() {
            w.store(words.get(k).copied().unwrap_or(0), Ordering::Relaxed);
        }
    }
}

/// A study asked by the test menu: any native of the title by its 64-bit code, with its arguments (logged with
/// its result).
static CALL: std::sync::Mutex<Option<(u64, Vec<CallArg>)>> = std::sync::Mutex::new(None);

/// Whether `f` is on (and the menu exists in this run).
pub fn on(f: Feature) -> bool {
    crate::enabled() && is_set(f)
}

/// Whether `f` is switched on in the menu, whatever the run.
pub(crate) fn is_set(f: Feature) -> bool {
    ON[f as usize].load(Ordering::Relaxed)
}

pub(crate) fn set(f: Feature, on: bool) {
    ON[f as usize].store(on, Ordering::Relaxed);
}

/// Switches `f` over; whether it is on now.
pub(crate) fn flip(f: Feature) -> bool {
    !ON[f as usize].fetch_xor(true, Ordering::Relaxed)
}

pub(crate) fn ask_revive() {
    REVIVE.store(true, Ordering::Relaxed);
}

pub(crate) fn ask_goto(x: f32, y: f32, z: f32) {
    *GOTO.lock().unwrap_or_else(|e| e.into_inner()) = Some((x, y, z));
}

/// The teleport to a place asked for, once per request.
pub fn take_goto() -> Option<(f32, f32, f32)> {
    if !crate::enabled() {
        return None;
    }
    GOTO.lock().unwrap_or_else(|e| e.into_inner()).take()
}

pub(crate) fn ask_ground() {
    GROUND.store(true, Ordering::Relaxed);
}

/// The ground probe test asked for, once per request.
pub fn take_ground() -> bool {
    crate::enabled() && GROUND.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_waypoint() {
    WAYPOINT.store(true, Ordering::Relaxed);
}

/// The teleport to the map waypoint asked for, once per request.
pub fn take_waypoint() -> bool {
    crate::enabled() && WAYPOINT.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_world(a: WorldAction) {
    WORLD.fetch_or(1 << a as u32, Ordering::Relaxed);
}

/// The world actions asked for, once per request (bits: `1 << WorldAction as u32`).
pub fn take_world() -> u32 {
    if !crate::enabled() {
        return 0;
    }
    WORLD.swap(0, Ordering::Relaxed)
}

pub fn ask_fun(a: FunAction) {
    FUN.fetch_or(1u64 << a as u32, Ordering::Relaxed);
}

/// The fun actions asked for, once per request (bits: `1 << FunAction as u32`).
pub fn take_fun() -> u64 {
    if !crate::enabled() {
        return 0;
    }
    FUN.swap(0, Ordering::Relaxed)
}

pub(crate) fn ask_vehicle(a: VehicleAction) {
    VEHICLE.fetch_or(1 << a as u8, Ordering::Relaxed);
}

/// The vehicle actions asked for, once per request.
pub fn take_vehicle() -> Vec<VehicleAction> {
    if !crate::enabled() {
        return Vec::new();
    }
    let bits = VEHICLE.swap(0, Ordering::Relaxed);
    VehicleAction::ALL.into_iter().filter(|&a| bits & (1 << a as u8) != 0).collect()
}

pub(crate) fn ask_collection(hash: u32) {
    COLLECTION.store(hash, Ordering::Relaxed);
}

pub(crate) fn ask_equip(hash: u32) {
    EQUIP.store(hash, Ordering::Relaxed);
}

fn gives() -> std::sync::MutexGuard<'static, VecDeque<u32>> {
    GIVES.lock().unwrap_or_else(|e| e.into_inner())
}

/// A weapon collection to give (a weapon's: the one holding its preset).
pub(crate) fn ask_give(collection: u32) {
    gives().push_back(collection);
}

/// Collections to give one after the other (every weapon of the list).
pub(crate) fn ask_gives(collections: impl IntoIterator<Item = u32>) {
    gives().extend(collections);
}

/// The next collection to give, one per request.
pub fn take_give() -> Option<u32> {
    if !crate::enabled() {
        return None;
    }
    gives().pop_front()
}

/// How many gives wait.
pub fn gives_waiting() -> usize {
    gives().len()
}

pub(crate) fn ask_drop(tag: u32) {
    DROP.store(tag, Ordering::Relaxed);
}

/// The weapon pickup asked for, once per request.
pub fn take_drop() -> Option<u32> {
    take_u32(&DROP)
}

pub(crate) fn set_give_adds(on: bool) {
    GIVE_ADDS.store(on, Ordering::Relaxed);
}

/// Whether a give adds to the weapons (the inner give, its replacing step left out) rather than replacing.
pub fn give_adds() -> bool {
    GIVE_ADDS.load(Ordering::Relaxed)
}

pub(crate) fn ask_call(code: u64, args: Vec<CallArg>) {
    *CALL.lock().unwrap_or_else(|e| e.into_inner()) = Some((code, args));
}

/// The native call asked for, once per request.
pub fn take_call() -> Option<(u64, Vec<CallArg>)> {
    if !crate::enabled() {
        return None;
    }
    CALL.lock().unwrap_or_else(|e| e.into_inner()).take()
}

pub(crate) fn set_script_hook(on: bool) {
    SCRIPT_HOOK.store(on, Ordering::Relaxed);
}

/// Whether the natives run inside a script's call of PLAYER_PED_ID.
pub fn script_hook() -> bool {
    SCRIPT_HOOK.load(Ordering::Relaxed)
}

pub(crate) fn ask_check() {
    CHECK.store(true, Ordering::Relaxed);
}

/// The weapon check asked for, once per request.
pub fn take_check() -> bool {
    crate::enabled() && CHECK.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_run() {
    RUN.store(true, Ordering::Relaxed);
}

pub fn take_run() -> bool {
    crate::enabled() && RUN.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_forward() {
    FORWARD.store(true, Ordering::Relaxed);
}

/// The step forward asked for, once per request.
pub fn take_forward() -> bool {
    crate::enabled() && FORWARD.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_outfit(hash: u32) {
    OUTFIT.store(hash, Ordering::Relaxed);
}

/// The outfit slot asked for, once per request.
pub fn take_outfit() -> Option<u32> {
    take_u32(&OUTFIT)
}

pub(crate) fn ask_armour() {
    ARMOUR.store(true, Ordering::Relaxed);
}

pub(crate) fn ask_up() {
    UP.store(true, Ordering::Relaxed);
}

fn take_u32(a: &AtomicU32) -> Option<u32> {
    if !crate::enabled() {
        return None;
    }
    match a.swap(0, Ordering::Relaxed) {
        0 => None,
        h => Some(h),
    }
}

/// The weapon collection asked for, once per request.
pub fn take_collection() -> Option<u32> {
    take_u32(&COLLECTION)
}

/// The weapon asked to be equipped, once per request.
pub fn take_equip() -> Option<u32> {
    take_u32(&EQUIP)
}

/// The armour asked full, once per request.
pub fn take_armour() -> bool {
    crate::enabled() && ARMOUR.swap(false, Ordering::Relaxed)
}

/// The climb of 50 m asked for, once per request.
pub fn take_up() -> bool {
    crate::enabled() && UP.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_inventory() {
    INVENTORY.store(true, Ordering::Relaxed);
}

/// The inventory study asked for, once per request.
pub fn take_inventory() -> bool {
    crate::enabled() && INVENTORY.swap(false, Ordering::Relaxed)
}

pub(crate) fn ask_hour(hour: u8) {
    HOUR.store(hour % 24 + 1, Ordering::Relaxed);
}

pub(crate) fn ask_weather(hash: u32) {
    WEATHER.store(hash, Ordering::Relaxed);
}

/// The weather asked for, once per request.
pub fn take_weather() -> Option<u32> {
    if !crate::enabled() {
        return None;
    }
    match WEATHER.swap(0, Ordering::Relaxed) {
        0 => None,
        h => Some(h),
    }
}

/// Whether anything is on or asked for (the game adapter then keeps working).
pub fn wanted() -> bool {
    crate::enabled()
        && (Feature::ALL.iter().any(|&f| is_set(f)) || REVIVE.load(Ordering::Relaxed) || HOUR.load(Ordering::Relaxed) != 0 || WEATHER.load(Ordering::Relaxed) != 0 || VEHICLE.load(Ordering::Relaxed) != 0
            || INVENTORY.load(Ordering::Relaxed)
            || COLLECTION.load(Ordering::Relaxed) != 0
            || EQUIP.load(Ordering::Relaxed) != 0
            || ARMOUR.load(Ordering::Relaxed)
            || UP.load(Ordering::Relaxed)
            || OUTFIT.load(Ordering::Relaxed) != 0
            || OUTFIT_APPLY.load(Ordering::Relaxed) != 0
            || WEAR.load(Ordering::Relaxed) != 0
            || UNWEAR.load(Ordering::Relaxed) != 0
            || PLAYER_MODEL.load(Ordering::Relaxed) != 0
            || LOOK_RESET.load(Ordering::Relaxed) != 0
            || BODYGUARD.load(Ordering::Relaxed) != 0
            || GUARDS_AWAY.load(Ordering::Relaxed)
            || GUARD_ORDER.load(Ordering::Relaxed) != 0
            || RECRUIT.load(Ordering::Relaxed)
            || LOOK_SET.lock().is_ok_and(|s| s.is_some())
            || !gives().is_empty()
            || DROP.load(Ordering::Relaxed) != 0
            || FUN.load(Ordering::Relaxed) != 0
            || WORLD.load(Ordering::Relaxed) != 0
            || WAYPOINT.load(Ordering::Relaxed)
            || GROUND.load(Ordering::Relaxed)
            || GOTO.lock().is_ok_and(|g| g.is_some())
            || FORWARD.load(Ordering::Relaxed)
            || CHECK.load(Ordering::Relaxed)
            || CALL.lock().is_ok_and(|c| c.is_some()))
}

/// The character's revival asked for, once per request.
pub fn take_revive() -> bool {
    crate::enabled() && REVIVE.swap(false, Ordering::Relaxed)
}

/// The hour asked for, once per request.
pub fn take_hour() -> Option<u8> {
    if !crate::enabled() {
        return None;
    }
    match HOUR.swap(0, Ordering::Relaxed) {
        0 => None,
        h => Some(h - 1),
    }
}

/// Everything off and nothing asked (Reset All).
pub(crate) fn reset() {
    for f in Feature::ALL {
        set(f, false);
    }
    REVIVE.store(false, Ordering::Relaxed);
    HOUR.store(0, Ordering::Relaxed);
    // The game's own weather back (nothing when the menu changed none).
    WEATHER.store(WEATHER_NORMAL, Ordering::Relaxed);
    VEHICLE.store(0, Ordering::Relaxed);
    INVENTORY.store(false, Ordering::Relaxed);
    COLLECTION.store(0, Ordering::Relaxed);
    EQUIP.store(0, Ordering::Relaxed);
    ARMOUR.store(false, Ordering::Relaxed);
    UP.store(false, Ordering::Relaxed);
    OUTFIT.store(0, Ordering::Relaxed);
    WEAR.store(0, Ordering::Relaxed);
    UNWEAR.store(0, Ordering::Relaxed);
    WORN.lock().unwrap_or_else(|e| e.into_inner()).clear();
    // The characters whose look changed get their own outfit back.
    LOOK_RESET.fetch_or(LOOK_CHANGED.swap(0, Ordering::Relaxed), Ordering::Relaxed);
    gives().clear();
    DROP.store(0, Ordering::Relaxed);
    FUN.store(0, Ordering::Relaxed);
    WORLD.store(0, Ordering::Relaxed);
    WAYPOINT.store(false, Ordering::Relaxed);
    *GOTO.lock().unwrap_or_else(|e| e.into_inner()) = None;
    FORWARD.store(false, Ordering::Relaxed);
    // The story's character played again (the adapter does nothing when it already is).
    PLAYER_MODEL.store(if PLAYER_CHANGED.swap(false, Ordering::Relaxed) { crate::peds::JASON_MODEL } else { 0 }, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_shoulders_held_recharge_and_a_third_button_does_not() {
        let mut since = None;
        assert!(!recharge_step(true, &mut since, 1_000) && !recharge_step(true, &mut since, 1_200));
        assert!(recharge_step(true, &mut since, 1_250) && recharge_step(true, &mut since, 9_000));
        // Another button, or one let go: at once, and the wait again.
        assert!(!recharge_step(false, &mut since, 9_016) && !recharge_step(true, &mut since, 9_032));
        assert!(recharge_step(true, &mut since, 9_300));
    }


    #[test]
    fn the_fight_s_keys_keep_what_they_were_when_pressed() {
        use crate::remote::{KI, STRIKE, VOLLEY};
        let keys = |held: &'static [u8]| {
            fight_keys_in(true, &|k| held.contains(&k));
            FIGHT_KEYS.load(Ordering::Relaxed)
        };
        assert_eq!(keys(&[0x57]), KI);
        assert_eq!(keys(&[]), 0);
        assert_eq!((keys(&[0x57, 0x10]), keys(&[0x57])), (VOLLEY, VOLLEY), "Shift let go first");
        assert_eq!((keys(&[]), keys(&[0x57, 0x11])), (0, 0), "Ctrl+W is KIAI's");
        // V alone is INSTANT TRANSMISSION's, until he fights.
        assert_eq!((keys(&[]), keys(&[0x56]), keys(&[0x56, 0x11]), keys(&[0x56])), (0, 0, STRIKE, STRIKE));
        assert_eq!((keys(&[]), keys(&[0x01])), (0, 0));
        set_fighting(true);
        assert_eq!((keys(&[0x56]), keys(&[]), keys(&[0x01])), (STRIKE, 0, STRIKE));
        set_fighting(false);
        keys(&[]);
    }

    #[test]
    fn features_switch_and_reset() {
        assert!(flip(Feature::Stamina));
        assert!(is_set(Feature::Stamina));
        assert!(!flip(Feature::Stamina));
        ask_collection(0xF2B9_74F6);
        set(Feature::EmptyStreets, true);
        ask_hour(25);
        assert_eq!(HOUR.load(Ordering::Relaxed), 2, "25 h is 1 h, kept plus one");
        ask_revive();
        ask_vehicle(VehicleAction::Boost);
        reset();
        assert!(take_vehicle().is_empty());
        assert_eq!(COLLECTION.load(Ordering::Relaxed), 0);
        assert!(Feature::ALL.iter().all(|&f| !is_set(f)));
        assert_eq!((REVIVE.load(Ordering::Relaxed), HOUR.load(Ordering::Relaxed)), (false, 0));
        assert_eq!(Feature::ALL.iter().enumerate().filter(|(i, f)| **f as usize != *i).count(), 0, "ALL in order");
    }

    #[test]
    fn the_gojo_looks_skip_what_is_not_prepared_and_read_the_launcher() {
        let all = |_: usize| true;
        assert_eq!((next_look(0, 1, all), next_look(5, 1, all), next_look(0, -1, all)), (1, 0, 5), "round the list both ways");
        let no_eyes = |i: usize| i != 1;
        assert_eq!((next_look(0, 1, no_eyes), next_look(2, -1, no_eyes)), (2, 0));
        let no_real = |i: usize| i != 2;
        assert_eq!((next_look(1, 1, no_real), next_look(3, -1, no_real)), (3, 1), "the T-shirt past a missing look");
        assert_eq!(next_look(0, 1, |i| i == 0), 0, "a single model stays");
        assert_eq!(gojo_look_asked(Some(" Yeux ")), 1);
        assert_eq!((gojo_look_asked(Some("2")), gojo_look_asked(Some("realiste"))), (2, 2));
        assert_eq!((gojo_look_asked(Some("3")), gojo_look_asked(Some("TShirt")), gojo_look_asked(Some("t-shirt"))), (3, 3, 3));
        assert_eq!((gojo_look_asked(None), gojo_look_asked(Some("autre"))), (0, 0));
        assert_eq!(GOJO_LOOKS[0].1, "LARP_MOD_MODEL", "the first look is the model the launcher always names");
        assert_eq!((gojo_look_asked(Some("4")), gojo_look_asked(Some(" JJK ")), gojo_look_asked(Some("cursed-clash"))), (4, 4, 4));
        assert_eq!((gojo_look_asked(Some("5")), gojo_look_asked(Some("jjk-yeux"))), (5, 5));
        assert_eq!(GOJO_LOOKS[GOJO_BESIDE[0].0].1, "LARP_MOD_MODEL_JJK", "the CURSED CLASH look is the fifth");
        assert_eq!(GOJO_LOOKS[GOJO_BESIDE[1].0].1, "LARP_MOD_MODEL_JJK_EYES", "its eyes' phase the sixth");
        assert_eq!((next_look(3, 1, all), next_look(4, 1, all)), (4, 5), "the T-shirt, then CURSED CLASH, then its eyes");
        assert_eq!(next_look(3, 1, |i| i < 4), 0, "no CURSED CLASH file: past both");
        assert_eq!(next_look(3, 1, |i| i != 4), 5, "the eyes' phase alone");
    }

    /// SUKUNA's CURSED CLASH looks (19/12): named with "(CURSED CLASH)" as the player asked, each its own file, and every
    /// look's name drawn whole on its menu line ("  SUKUNA LOOK" under SKIN SUKUNA, then "< NAME >", in COLUMNS).
    #[test]
    fn sukuna_cursed_clash_looks_are_named_and_fit_their_line() {
        let jjk: Vec<_> = SUKUNA_LOOKS.iter().filter(|l| l.0.ends_with(" (CURSED CLASH)")).collect();
        assert_eq!(jjk.len(), 2, "his own body and HEIAN: GI + WHEEL and SHIRTLESS were taken out (19/12)");
        assert!(!SUKUNA_LOOKS.iter().any(|l| l.2 == "sukuna-kimono.vmdl"), "the SA mod's KIMONO is not offered (19/12)");
        assert!(jjk.iter().all(|l| l.1.starts_with("LARP_MOD_MODEL_SUKUNA_JJK") && l.2.starts_with("sukuna-jjk")));
        let files: std::collections::HashSet<_> = SUKUNA_LOOKS.iter().map(|l| l.2).collect();
        let vars: std::collections::HashSet<_> = SUKUNA_LOOKS.iter().map(|l| l.1).collect();
        assert_eq!((files.len(), vars.len()), (SUKUNA_LOOKS.len(), SUKUNA_LOOKS.len()), "no file or variable twice");
        for name in SUKUNA_LOOKS.iter().map(|l| l.0).chain(GOJO_LOOKS.iter().map(|l| l.0)) {
            let line = format!("    SUKUNA LOOK < {name} >");
            assert!(line.len() <= crate::COLUMNS, "{line}: {} columns", line.len());
            assert!(name.chars().all(|c| crate::CHARSET.contains(c)), "{name}");
        }
    }

    /// The CURSED CLASH look in GOJO's folder: found there when the file is, not offered when it is not; the launchers'
    /// four never looked for there.
    #[test]
    fn the_cursed_clash_look_is_found_in_his_folder() {
        let dir = std::env::temp_dir().join(format!("larp-jjk-look-{}", std::process::id()));
        let models = dir.join("gojo").join("models");
        std::fs::create_dir_all(&models).unwrap();
        let absent = gojo_look_in(&dir, 4);
        std::fs::write(models.join("gojo-jjk.vmdl"), b"VMDL").unwrap();
        std::fs::write(models.join("gojo-tshirt.vmdl"), b"VMDL").unwrap();
        let there = gojo_look_in(&dir, 4);
        let eyes_absent = gojo_look_in(&dir, 5);
        std::fs::write(models.join("gojo-jjk-yeux.vmdl"), b"VMDL").unwrap();
        let eyes = gojo_look_in(&dir, 5);
        let tshirt = gojo_look_in(&dir, 3);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(absent.is_none(), "no file, no look");
        assert_eq!(there.map(std::path::PathBuf::from), Some(models.join("gojo-jjk.vmdl")));
        assert!(eyes_absent.is_none(), "each phase its own file");
        assert_eq!(eyes.map(std::path::PathBuf::from), Some(models.join("gojo-jjk-yeux.vmdl")));
        assert!(tshirt.is_none(), "the launchers' four come from their variables alone");
    }
}
