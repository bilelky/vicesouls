//! Gameplay functions run through the title's own script functions, its "natives", found in this build by the
//! 64-bit codes the title gives them (the same on every console: docs/custom/MOD_MENU_PS5_STUDY.md). The menu
//! only says what is wanted; `larp-hle`'s game adapter calls the title on its own thread, at its cheat
//! processing, and keeps a switched-on function applied (a new character, after a death or a change of
//! character, gets it again within a second). Everything is temporary: off, or Reset All, gives the title its
//! own state back; nothing is saved.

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
    pub const ALL: [Feature; 42] = [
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
    /// TELEPORT, LAUGH, BLACK FLASH. Each plays the mod's own animation ([`crate::clips`]).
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
    SukunaBlackFlash,
    SukunaMahoraga,
    SukunaWheel,
    /// The mod's close combos on the one ahead, in turn (11/12, after its video).
    SukunaCombo,
}

impl FunAction {
    pub const ALL: [FunAction; 31] = [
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
        FunAction::SukunaBlackFlash,
        FunAction::SukunaMahoraga,
        FunAction::SukunaWheel,
        FunAction::SukunaCombo,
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
            FunAction::SukunaFuga => "FLAME ARROW",
            FunAction::SukunaDomain => "MALEVOLENT SHRINE",
            FunAction::SukunaShrine => "SHRINE, NO BARRIER",
            FunAction::SukunaTeleport => "TELEPORT",
            FunAction::SukunaLaugh => "LAUGH",
            FunAction::SukunaBlackFlash => "BLACK FLASH",
            FunAction::SukunaMahoraga => "MAHORAGA (BUGGY)",
            FunAction::SukunaWheel => "WHEEL",
            FunAction::SukunaCombo => "COMBO",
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

/// The fun actions asked for (bits: `1 << FunAction as u32`; 16 of them since GOJO's other powers, 04/12).
static FUN: AtomicU32 = AtomicU32::new(0);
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
    // Raw too, for SUPER COURSE and PUISSANCE (the menu closed).
    let free = crate::enabled() && !crate::is_open();
    for (a, x) in PAD_RAW.iter().zip(if free { [left_x, left_y, up] } else { [0.0; 3] }) {
        a.store(x.to_bits(), Ordering::Relaxed);
    }
    let ours = free && is_set(Feature::NoClip);
    let v = if ours { [left_x, left_y, up] } else { [0.0; 3] };
    for (a, x) in NOCLIP_STICKS.iter().zip(v) {
        a.store(x.to_bits(), Ordering::Relaxed);
    }
    ours
}

/// The pads' left stick and triggers as they are, the menu closed (all 0 while it is open): left x, left y, right
/// trigger less left trigger.
static PAD_RAW: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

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
pub const GOJO_LOOKS: [(&str, &str); 4] = [
    ("BLINDFOLD", "LARP_MOD_MODEL"),
    ("EYES, HAIR DOWN", "LARP_MOD_MODEL_EYES"),
    ("REALISTIC (KNIVESOUT)", "LARP_MOD_MODEL_REAL"),
    ("BLACK T-SHIRT, WHITE PANTS", "LARP_MOD_MODEL_TSHIRT"),
];

/// The look chosen; `u32::MAX` until first read, then `LARP_MOD_MODEL_LOOK` (0 to 3; or bandeau, yeux, realiste,
/// tshirt).
static GOJO_LOOK: AtomicU32 = AtomicU32::new(u32::MAX);

fn gojo_look_there(i: usize) -> bool {
    gojo_look_path(i).is_some()
}

/// What `LARP_MOD_MODEL_LOOK` asks for: 0 bandeau (default), 1 yeux, 2 realiste, 3 tshirt.
fn gojo_look_asked(v: Option<&str>) -> usize {
    match v.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "yeux" | "eyes") => 1,
        Some("2" | "realiste" | "real") => 2,
        Some("3" | "tshirt" | "t-shirt") => 3,
        _ => 0,
    }
}

/// SUKUNA's looks (11/12): each a model of the San Andreas mod made by tools/import-sa-dff.py, named by its variable
/// or, when the variable is unset, looked for beside GOJO's (`characters\gojo\models\gojo.vmdl` gives
/// `characters\sukuna\models\<file>`).
pub const SUKUNA_LOOKS: [(&str, &str, &str); 5] = [
    ("UNIFORM", "LARP_MOD_MODEL_SUKUNA", "sukuna.vmdl"),
    ("SHIRT TORN", "LARP_MOD_MODEL_SUKUNA_BARE", "sukuna-bare.vmdl"),
    ("MEGUMI, BLACK", "LARP_MOD_MODEL_SUKUNA_MEGUMI", "sukuna-megumi-black.vmdl"),
    ("MEGUMI, WHITE", "LARP_MOD_MODEL_SUKUNA_MEGUMI_WHITE", "sukuna-megumi-white.vmdl"),
    ("KIMONO", "LARP_MOD_MODEL_SUKUNA_KIMONO", "sukuna-kimono.vmdl"),
];
static SUKUNA_LOOK: AtomicU32 = AtomicU32::new(0);

/// Whether one of our characters is drawn in place of the player's (SKIN GOJO or SKIN SUKUNA).
pub fn skin_on() -> bool {
    on(Feature::GojoSkin) || on(Feature::SukunaSkin)
}

/// Whether SKIN SUKUNA is switched on.
pub fn sukuna_skin() -> bool {
    is_set(Feature::SukunaSkin)
}

/// One skin at a time: switching one on switches the other off.
pub(crate) fn one_skin(f: Feature, on: bool) {
    if on {
        match f {
            Feature::GojoSkin => set(Feature::SukunaSkin, false),
            Feature::SukunaSkin => set(Feature::GojoSkin, false),
            _ => {}
        }
    }
}

fn sukuna_look_path(i: usize) -> Option<std::ffi::OsString> {
    let (_, var, file) = SUKUNA_LOOKS.get(i)?;
    if let Some(v) = std::env::var_os(var).filter(|v| !v.is_empty()) {
        return Some(v);
    }
    let gojo = std::path::PathBuf::from(std::env::var_os("LARP_MOD_MODEL")?);
    let path = gojo.parent()?.parent()?.parent()?.join("sukuna").join("models").join(file);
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

/// The look our drawing shows (the renderers ask each frame): an index of [`GOJO_LOOKS`], or past them SUKUNA's
/// (`GOJO_LOOKS.len() + i`) while SKIN SUKUNA is on and its model is there.
pub fn gojo_look() -> usize {
    if is_set(Feature::SukunaSkin) {
        let i = SUKUNA_LOOK.load(Ordering::Relaxed) as usize;
        if sukuna_look_path(i).is_some() {
            return GOJO_LOOKS.len() + i;
        }
    }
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
    if i >= GOJO_LOOKS.len() {
        return sukuna_look_path(i - GOJO_LOOKS.len());
    }
    GOJO_LOOKS.get(i).and_then(|(_, var)| std::env::var_os(var)).filter(|v| !v.is_empty())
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
    GOJO_LOOK.store(next_look(gojo_look(), step, gojo_look_there) as u32, Ordering::Relaxed);
}

pub(crate) fn gojo_look_label() -> String {
    let at = gojo_look();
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

pub(crate) fn ask_fun(a: FunAction) {
    FUN.fetch_or(1 << a as u32, Ordering::Relaxed);
}

/// The fun actions asked for, once per request (bits: `1 << FunAction as u32`).
pub fn take_fun() -> u32 {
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
        assert_eq!((next_look(0, 1, all), next_look(3, 1, all), next_look(0, -1, all)), (1, 0, 3), "round the list both ways");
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
    }
}
