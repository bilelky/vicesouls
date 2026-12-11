//! The test menu of phase 3 (the player allowed "un menu PowerShell" for tests): commands written to a text
//! file, one per line, read while the game runs, so that a session can be driven without keys reaching the
//! wrong window. `DARNER_MOD_MENU_COMMANDS=<path>`; absent, nothing is read.
//!
//! ```text
//! spawn 9        the vehicle of the title's cheat 9 (7 to 15)
//! model 123456789abcdef0   a vehicle of the title's catalogue by its model's 64-bit hash
//! cheat 0       one of the title's cheats that makes no vehicle (0, 1, 2, 3, 4, 6)
//! god on|off     GOD MODE
//! wanted|invisible|stamina|police|everyone|ammo|clip|streets|freeze on|off   the title's natives
//! collection f2b974f6   a weapon collection given; equip 362c337e   a weapon equipped; armour; up
//! revive         REANIMER
//! hour 12        the clock to 12 h
//! weather 54a69840  the weather type with that hash now (1: the game's own weather back)
//! inventory      a study: the player's inventory (the title's getter) logged
//! repair|clean|boost|enter   once, to the player's vehicle; nocollide|vinvisible on|off
//! watchread 54003d648   a study: who reads these 8 bytes of the game's memory (logged with the stack)
//! watchwrite d0e037b20  the same for writes only
//! infinite on|off
//! fill           VIE AU MAXIMUM
//! reset          RESET ALL
//! ```
//!
//! Lines already read are not read again (the file only grows); unknown lines are logged and skipped.

use std::sync::Mutex;

use crate::features::{Feature, FunAction, VehicleAction, WorldAction};

/// A command of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Spawn(u8),
    Model(u64),
    WatchRead(u64),
    WatchWrite(u64),
    Cheat(u8),
    Feature(crate::features::Feature, bool),
    Revive,
    Hour(u8),
    /// `weather <hex>`: SET_WEATHER_TYPE with that hash now (1: the game's own weather back).
    Weather(u32),
    /// `guard <model hex>`: a bodyguard of that model; `guardsaway`: all of them sent away.
    Guard(u64),
    GuardsAway,
    /// `foe <model hex>`: a character of that model set against the player (GOJO's tests); `status`: the player's and
    /// the enemies' health logged.
    Foe(u64),
    Status,
    /// `unstick <1-6>`: one way of giving the player its moves back.
    Unstick(u32),
    /// `hold <0-4>`: how GOJO's techniques hold the player (see `features::gojo_hold_mode`).
    Hold(u32),
    /// `gore <1-9>`: one way of bursting the head of the nearest character, for the tests (modgame's `gore_test`).
    Gore(u32),
    /// `blast <1-30>`: a seen grenade that many metres before the player (camera tests).
    Boom(u32),
    /// `camfix <0-255>`: what brings the camera back when held far (camera tests).
    CamFix(u32),
    /// `guardorder follow|hold|nearest|last`: an order for the bodyguards.
    GuardOrder(u8),
    /// `guardsetup on|off`: the bodyguard set up after its creation, or the creation alone.
    GuardSetup(bool),
    /// `guardweapon <n>`: the guards' weapon moved n places in its list (0 for none from the start).
    GuardWeapon(i32),
    /// `guardplace cheats|script`: where the bodyguard is made.
    GuardPlace(bool),
    /// `recruit`: the nearest pedestrian made a bodyguard.
    Recruit,
    Inventory,
    Collection(u32),
    Equip(u32),
    Armour,
    Up,
    Outfit(u32),
    /// A weapon collection given (the inner give with the inventory opened: see the game adapter).
    Give(u32),
    /// Every weapon of the list that has a collection.
    GiveAll,
    /// A weapon put on the ground in front of the character (its pickup tag).
    Drop(u32),
    /// How gives are made: adding (true, the inner give) or replacing (false, the native).
    GiveAdds(bool),
    Forward,
    Run,
    Waypoint,
    /// The ground probe under the character, logged.
    Ground,
    /// A teleport to x y z (their f32 bits).
    Goto(u32, u32, u32),
    Check,
    /// Where the natives run: in a script (true) or at the cheat processing.
    Hook(bool),
    /// Any native by its code, with its arguments.
    Call(u64, Vec<crate::features::CallArg>),
    /// A test buffer's words set (see `features::CALL_BUFFERS`).
    Buffer(usize, Vec<u64>),
    /// An outfit collection (its handle) put on the player's character by the title's own functions.
    OutfitApply(u32),
    /// A garment worn (its hash), temporarily.
    Wear(u32),
    /// A character's own outfit put back on (0 Jason, 1 Lucia: `lookreset [l]`).
    LookReset(u8),
    /// A piece of the body layer left out (0: none), then his own outfit put back on.
    BodySkip(u32),
    /// A character's worn pieces of a category (its index) taken off (`unwear <category> [l]`).
    Unwear(u8, u8),
    /// The player's character model (64-bit hash).
    PlayerModel(u64),
    Vehicle(crate::features::VehicleAction),
    Fun(FunAction),
    World(WorldAction),
    God(bool),
    Infinite(bool),
    Fill,
    Reset,
}

/// One line read as a command.
pub(crate) fn parse(line: &str) -> Option<Command> {
    let mut words = line.split_whitespace();
    let verb = words.next()?.to_ascii_lowercase();
    let arg = words.next().map(str::to_ascii_lowercase);
    let on = |a: &Option<String>| match a.as_deref() {
        Some("on" | "1" | "oui") => Some(true),
        Some("off" | "0" | "non") => Some(false),
        _ => None,
    };
    match verb.as_str() {
        "spawn" => arg?.parse::<u8>().ok().filter(|n| crate::pages::CHEAT_VEHICLES.contains(n)).map(Command::Spawn),
        "model" => u64::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&h| h != 0).map(Command::Model),
        "watchread" => u64::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&a| a != 0 && a % 8 == 0).map(Command::WatchRead),
        "watchwrite" => u64::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&a| a != 0 && a % 8 == 0).map(Command::WatchWrite),
        "cheat" => arg?.parse::<u8>().ok().filter(|n| [0, 1, 2, 3, 4, 6].contains(n)).map(Command::Cheat),
        "god" => on(&arg).map(Command::God),
        "wanted" => on(&arg).map(|o| Command::Feature(Feature::NeverWanted, o)),
        "invisible" => on(&arg).map(|o| Command::Feature(Feature::Invisible, o)),
        "stamina" => on(&arg).map(|o| Command::Feature(Feature::Stamina, o)),
        "police" => on(&arg).map(|o| Command::Feature(Feature::PoliceIgnore, o)),
        "everyone" => on(&arg).map(|o| Command::Feature(Feature::EveryoneIgnore, o)),
        "clip" => on(&arg).map(|o| Command::Feature(Feature::InfiniteClip, o)),
        "vgod" => on(&arg).map(|o| Command::Feature(Feature::VehicleGod, o)),
        "upright" => Some(Command::Vehicle(VehicleAction::Upright)),
        "armour" => Some(Command::Armour),
        "up" => Some(Command::Up),
        "give" => u32::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&h| h != 0).map(Command::Give),
        "giveall" => Some(Command::GiveAll),
        "drop" => u32::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&h| h != 0).map(Command::Drop),
        "givemode" => match arg.as_deref() {
            Some("adds") => Some(Command::GiveAdds(true)),
            Some("replaces") => Some(Command::GiveAdds(false)),
            _ => None,
        },
        "forward" => Some(Command::Forward),
        "run" => Some(Command::Run),
        "waypoint" => Some(Command::Waypoint),
        "groundz" => Some(Command::Ground),
        "goto" => {
            let mut f = arg.into_iter().chain(words.by_ref().map(str::to_owned)).map(|w| w.parse::<f32>());
            match (f.next(), f.next(), f.next()) {
                (Some(Ok(x)), Some(Ok(y)), Some(Ok(z))) => Some(Command::Goto(x.to_bits(), y.to_bits(), z.to_bits())),
                _ => None,
            }
        }
        "weapons" => Some(Command::Check),
        "hook" => match arg.as_deref() {
            Some("script") => Some(Command::Hook(true)),
            Some("cheats") => Some(Command::Hook(false)),
            _ => None,
        },
        "call" => call(line),
        "hour+" => Some(Command::World(WorldAction::HourPlus)),
        "hour-" => Some(Command::World(WorldAction::HourMinus)),
        "waves" => match arg.as_deref() {
            Some("calm") => Some(Command::World(WorldAction::WavesCalm)),
            Some("strong") => Some(Command::World(WorldAction::WavesStrong)),
            Some("normal") => Some(Command::World(WorldAction::WavesNormal)),
            _ => None,
        },
        "cleanme" => Some(Command::World(WorldAction::CleanPlayer)),
        "savepos" => Some(Command::World(WorldAction::SavePosition)),
        "gotopos" => Some(Command::World(WorldAction::GotoSaved)),
        "power" => match arg.as_deref() {
            Some("2") => Some(Command::Vehicle(VehicleAction::PowerX2)),
            Some("5") => Some(Command::Vehicle(VehicleAction::PowerX5)),
            Some("1") => Some(Command::Vehicle(VehicleAction::PowerNormal)),
            _ => None,
        },
        "outfitapply" => arg.and_then(|a| u32::from_str_radix(a.trim_start_matches("0x"), 16).ok()).filter(|&h| h != 0 && h as u16 != 0xFFFF).map(Command::OutfitApply),
        "wear" => arg.and_then(|a| u32::from_str_radix(a.trim_start_matches("0x"), 16).ok()).filter(|&h| h != 0).map(Command::Wear),
        "lookreset" => match arg.as_deref() {
            None | Some("j") => Some(Command::LookReset(0)),
            Some("l") => Some(Command::LookReset(1)),
            _ => None,
        },
        "pmodel" => arg.and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok()).filter(|&m| m != 0).map(Command::PlayerModel),
        "unwear" => {
            let c = arg.and_then(|a| a.parse::<u8>().ok()).filter(|&c| (c as usize) < crate::garments::CATEGORIES.len())?;
            match words.next() {
                None | Some("j") => Some(Command::Unwear(0, c)),
                Some("l") => Some(Command::Unwear(1, c)),
                _ => None,
            }
        }
        "bodyskip" => arg.and_then(|a| u32::from_str_radix(a.trim_start_matches("0x"), 16).ok()).map(Command::BodySkip),
        "buf" => {
            let i: usize = arg?.parse().ok().filter(|&i| i < 4)?;
            let words: Option<Vec<u64>> = words.map(|w| u64::from_str_radix(w.trim_start_matches("0x"), 16).ok()).collect();
            words.filter(|w| w.len() <= 16).map(|w| Command::Buffer(i, w))
        }
        "spin" => Some(Command::Vehicle(VehicleAction::Spin)),
        "doors" => match arg.as_deref() {
            Some("open") => Some(Command::Vehicle(VehicleAction::OpenDoors)),
            Some("shut") => Some(Command::Vehicle(VehicleAction::ShutDoors)),
            Some("lock") => Some(Command::Vehicle(VehicleAction::Lock)),
            Some("unlock") => Some(Command::Vehicle(VehicleAction::Unlock)),
            _ => None,
        },
        "engine" => on(&arg).map(|o| Command::Vehicle(if o { VehicleAction::EngineOn } else { VehicleAction::EngineOff })),
        "burst" => Some(Command::Vehicle(VehicleAction::BurstTyres)),
        "nearest" => Some(Command::Vehicle(VehicleAction::EnterNearest)),
        "boom" => Some(Command::Vehicle(VehicleAction::Explode)),
        "bulletproof" => on(&arg).map(|o| Command::Feature(Feature::BulletproofTyres, o)),
        "nodamage" => on(&arg).map(|o| Command::Feature(Feature::NoVisibleDamage, o)),
        "superjump" => on(&arg).map(|o| Command::Feature(Feature::SuperJump, o)),
        "noclip" => on(&arg).map(|o| Command::Feature(Feature::NoClip, o)),
        "vpower" => on(&arg).map(|o| Command::Feature(Feature::VehiclePower, o)),
        "boomshots" => on(&arg).map(|o| Command::Feature(Feature::ExplosiveBullets, o)),
        "fireshots" => on(&arg).map(|o| Command::Feature(Feature::FireBullets, o)),
        "cargun" => on(&arg).map(|o| Command::Feature(Feature::VehicleGun, o)),
        "outfit" => u32::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&h| h != 0).map(Command::Outfit),
        "collection" => u32::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&h| h != 0).map(Command::Collection),
        "equip" => u32::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&h| h != 0).map(Command::Equip),
        "ammo" => on(&arg).map(|o| Command::Feature(Feature::InfiniteAmmo, o)),
        "streets" => on(&arg).map(|o| Command::Feature(Feature::EmptyStreets, o)),
        "freeze" => on(&arg).map(|o| Command::Feature(Feature::FreezeTime, o)),
        "revive" => Some(Command::Revive),
        "inventory" => Some(Command::Inventory),
        "repair" => Some(Command::Vehicle(VehicleAction::Repair)),
        "explode" => Some(Command::Fun(FunAction::Explosion)),
        "rain" => match arg.as_deref() {
            Some("heavy") => Some(Command::World(WorldAction::RainHeavy)),
            Some("none") => Some(Command::World(WorldAction::RainNone)),
            Some("weather") => Some(Command::World(WorldAction::RainWeather)),
            _ => None,
        },
        "wind" => match arg.as_deref() {
            Some("strong") => Some(Command::World(WorldAction::WindStrong)),
            Some("none") => Some(Command::World(WorldAction::WindNone)),
            Some("weather") => Some(Command::World(WorldAction::WindWeather)),
            _ => None,
        },
        "stars" => match arg.as_deref() {
            Some("1") => Some(Command::World(WorldAction::Wanted1)),
            Some("2") => Some(Command::World(WorldAction::Wanted2)),
            Some("3") => Some(Command::World(WorldAction::Wanted3)),
            Some("4") => Some(Command::World(WorldAction::Wanted4)),
            Some("5") => Some(Command::World(WorldAction::Wanted5)),
            Some("0") => Some(Command::World(WorldAction::WantedClear)),
            _ => None,
        },
        "frozenweather" => on(&arg).map(|o| Command::Feature(Feature::FrozenWeather, o)),
        "meteors" => Some(Command::Fun(FunAction::Meteors)),
        "clearpeds" => Some(Command::Fun(FunAction::ClearPeds)),
        "gojo" => on(&arg).map(|o| Command::Feature(Feature::GojoSkin, o)),
        "blue" => Some(Command::Fun(FunAction::GojoBlue)),
        "red" => Some(Command::Fun(FunAction::GojoRed)),
        "purple" => Some(Command::Fun(FunAction::GojoPurple)),
        "blueblast" => Some(Command::Fun(FunAction::GojoBlueBlast)),
        "bluemax" => Some(Command::Fun(FunAction::GojoBlueMax)),
        "redpistol" => Some(Command::Fun(FunAction::GojoRedPistol)),
        "redsmash" => Some(Command::Fun(FunAction::GojoRedSmash)),
        "redmax" => Some(Command::Fun(FunAction::GojoRedMax)),
        "teleport" => Some(Command::Fun(FunAction::GojoTeleport)),
        "taunt" => Some(Command::Fun(FunAction::GojoTaunt)),
        "takedown" => Some(Command::Fun(FunAction::GojoTakedown)),
        "domain" => Some(Command::Fun(FunAction::GojoDomain)),
        "domainflash" => Some(Command::Fun(FunAction::GojoDomainFlash)),
        "infinity" => on(&arg).map(|o| Command::Feature(Feature::GojoInfinity, o)),
        "waterwalk" => on(&arg).map(|o| Command::Feature(Feature::GojoWaterWalk, o)),
        "slowmo" => on(&arg).map(|o| Command::Feature(Feature::SlowMotion, o)),
        "noragdoll" => on(&arg).map(|o| Command::Feature(Feature::NoRagdoll, o)),
        "breath" => on(&arg).map(|o| Command::Feature(Feature::InfiniteBreath, o)),
        "superrun" => on(&arg).map(|o| Command::Feature(Feature::SuperRun, o)),
        "focus" => on(&arg).map(|o| Command::Feature(Feature::InfiniteFocus, o)),
        "clean" => Some(Command::Vehicle(VehicleAction::Clean)),
        "boost" => Some(Command::Vehicle(VehicleAction::Boost)),
        "enter" => Some(Command::Vehicle(VehicleAction::EnterLast)),
        "nocollide" => on(&arg).map(|o| Command::Feature(Feature::NoCollision, o)),
        "vinvisible" => on(&arg).map(|o| Command::Feature(Feature::VehicleInvisible, o)),
        "hour" => arg?.parse::<u8>().ok().filter(|&h| h < 24).map(Command::Hour),
        "guard" => u64::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&m| m != 0).map(Command::Guard),
        "guardsaway" => Some(Command::GuardsAway),
        "foe" => u64::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&m| m != 0).map(Command::Foe),
        "status" => Some(Command::Status),
        "unstick" => arg?.parse::<u32>().ok().filter(|n| (1..=9).contains(n)).map(Command::Unstick),
        "hold" => arg?.parse::<u32>().ok().filter(|&n| n <= 4).map(Command::Hold),
        "blast" => arg?.parse::<u32>().ok().filter(|n| (1..=30).contains(n)).map(Command::Boom),
        "camfix" => arg?.parse::<u32>().ok().filter(|n| *n <= 255).map(Command::CamFix),
        "gore" => arg?.parse::<u32>().ok().filter(|n| (1..=11).contains(n)).map(Command::Gore),
        "guardorder" => match arg?.as_str() {
            "follow" => Some(Command::GuardOrder(1)),
            "hold" => Some(Command::GuardOrder(2)),
            "nearest" => Some(Command::GuardOrder(3)),
            "last" => Some(Command::GuardOrder(4)),
            "copy" => Some(Command::GuardOrder(5)),
            _ => None,
        },
        "recruit" => Some(Command::Recruit),
        "guardsetup" => on(&arg).map(Command::GuardSetup),
        "guardplace" => match arg?.as_str() { "cheats" => Some(Command::GuardPlace(true)), "script" => Some(Command::GuardPlace(false)), _ => None },
        "guardweapon" => arg?.parse::<i32>().ok().map(Command::GuardWeapon),
        "weather" => u32::from_str_radix(arg?.trim_start_matches("0x"), 16).ok().filter(|&h| h != 0).map(Command::Weather),
        "infinite" => on(&arg).map(Command::Infinite),
        "fill" => Some(Command::Fill),
        "reset" => Some(Command::Reset),
        _ => None,
    }
}

/// `call <code> [ped|veh|f:<float>|<hex>|d:<decimal>]...`: a native by its 64-bit code (hexadecimal), at most 12 slots.
fn call(line: &str) -> Option<Command> {
    use crate::features::CallArg;
    let mut w = line.split_whitespace().skip(1);
    let code = u64::from_str_radix(w.next()?.trim_start_matches("0x"), 16).ok().filter(|&c| c != 0)?;
    let mut args = Vec::new();
    for a in w {
        let a = a.to_ascii_lowercase();
        args.push(match a.as_str() {
            "ped" => CallArg::Character,
            "veh" => CallArg::Vehicle,
            "b0" | "b1" | "b2" | "b3" => CallArg::Buffer(a.as_bytes()[1] - b'0'),
            _ if a.starts_with("f:") => CallArg::Slot(a[2..].parse::<f32>().ok()?.to_bits() as u64),
            _ if a.starts_with("d:") => CallArg::Slot(a[2..].parse::<i64>().ok()? as u64),
            _ => CallArg::Slot(u64::from_str_radix(a.trim_start_matches("0x"), 16).ok()?),
        });
    }
    let slots: usize = args.iter().map(|a| if matches!(a, CallArg::Slot(_) | CallArg::Buffer(_)) { 1 } else { 2 }).sum();
    (slots <= 12).then_some(Command::Call(code, args))
}

/// How many lines of the file were taken already; none before the first read, which takes the lines already there
/// without running them (a command of an earlier run, a crashing call among them, is not run again).
static TAKEN: Mutex<Option<usize>> = Mutex::new(None);

/// The new commands of the file, if one is set (the caller calls this every half second or so).
pub(crate) fn new_commands() -> Vec<Command> {
    let Some(path) = std::env::var_os("DARNER_MOD_MENU_COMMANDS") else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(&path) else { return Vec::new() };
    let mut guard = TAKEN.lock().unwrap_or_else(|e| e.into_inner());
    let lines: Vec<&str> = text.lines().collect();
    // A complete line only (one being written has no end yet).
    let complete = if text.ends_with('\n') { lines.len() } else { lines.len().saturating_sub(1) };
    let Some(taken) = guard.as_mut() else {
        tracing::info!(skipped = complete, "mod menu: test commands already in the file left alone");
        *guard = Some(complete);
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in lines.iter().take(complete).skip(*taken) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match parse(line) {
            Some(c) => {
                tracing::info!(line, "mod menu: test command");
                out.push(c);
            }
            None => tracing::warn!(line, "mod menu: test command not understood"),
        }
    }
    *taken = complete.max(*taken);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_read() {
        assert_eq!(parse("spawn 9"), Some(Command::Spawn(9)));
        assert_eq!(parse("  SPAWN 15 "), Some(Command::Spawn(15)));
        assert_eq!(parse("spawn 3"), None, "not a vehicle cheat");
        assert_eq!(parse("spawn x"), None);
        assert_eq!(parse("foe 83b003ffe45ae0ec"), Some(Command::Foe(0x83b0_03ff_e45a_e0ec)));
        assert_eq!(parse("foe"), None);
        assert_eq!(parse("status"), Some(Command::Status));
        assert_eq!(parse("unstick 4"), Some(Command::Unstick(4)));
        assert_eq!(parse("unstick 10"), None);
        assert_eq!(parse("hold 2"), Some(Command::Hold(2)));
        assert_eq!(parse("hold 5"), None);
        assert_eq!(parse("gore 3"), Some(Command::Gore(3)));
        assert_eq!(parse("gore 0"), None);
        assert_eq!(parse("model 123456789abcdef0"), Some(Command::Model(0x1234_5678_9ABC_DEF0)));
        assert_eq!(parse("model 0x0FEDCBA987654321"), Some(Command::Model(0x0FED_CBA9_8765_4321)));
        assert_eq!(parse("model zz"), None);
        assert_eq!(parse("watchread 54003d648"), Some(Command::WatchRead(0x5_4003_D648)));
        assert_eq!(parse("watchread 54003d64c"), None, "8-byte aligned only");
        assert_eq!(parse("watchwrite d0e037b20"), Some(Command::WatchWrite(0xD_0E03_7B20)));
        assert_eq!(parse("cheat 0"), Some(Command::Cheat(0)));
        assert_eq!(parse("cheat 5"), None, "5 is an empty one");
        assert_eq!(parse("streets on"), Some(Command::Feature(Feature::EmptyStreets, true)));
        assert_eq!(parse("wanted off"), Some(Command::Feature(Feature::NeverWanted, false)));
        assert_eq!(parse("hour 19"), Some(Command::Hour(19)));
        assert_eq!(parse("weather 54a69840"), Some(Command::Weather(0x54A6_9840)));
        assert_eq!(parse("weather 0"), None);
        assert_eq!(parse("hour 24"), None);
        assert_eq!(parse("revive"), Some(Command::Revive));
        assert_eq!(parse("inventory"), Some(Command::Inventory));
        use crate::features::CallArg;
        assert_eq!(
            parse("call 338da2fb7665fb50 ped afef2a99 f:1.5 d:-1"),
            Some(Command::Call(0x338D_A2FB_7665_FB50, vec![CallArg::Character, CallArg::Slot(0xAFEF_2A99), CallArg::Slot(1.5f32.to_bits() as u64), CallArg::Slot(u64::MAX)]))
        );
        assert_eq!(parse("call 0 ped"), None);
        assert_eq!(parse("call 3b546f7668ff1710 c0000003 b0 b1"), Some(Command::Call(0x3B54_6F76_68FF_1710, vec![CallArg::Slot(0xC000_0003), CallArg::Buffer(0), CallArg::Buffer(1)])));
        assert_eq!(parse("buf 1 ff 0x10"), Some(Command::Buffer(1, vec![0xFF, 0x10])));
        assert_eq!(parse("buf 4 ff"), None);
        assert_eq!(parse("outfitapply 10012"), Some(Command::OutfitApply(0x10012)));
        assert_eq!(parse("outfitapply ffff"), None);
        assert_eq!(parse("wear c06d0400"), Some(Command::Wear(0xC06D_0400)));
        assert_eq!(parse("lookreset"), Some(Command::LookReset(0)));
        assert_eq!(parse("lookreset l"), Some(Command::LookReset(1)));
        assert_eq!(parse("unwear 7"), Some(Command::Unwear(0, 7)));
        assert_eq!(parse("unwear 7 l"), Some(Command::Unwear(1, 7)));
        assert_eq!(parse("unwear 7 x"), None);
        assert_eq!(parse("unwear 99"), None);
        assert_eq!(parse("collection f2b974f6"), Some(Command::Collection(0xF2B9_74F6)));
        assert_eq!(parse("equip 0x362c337e"), Some(Command::Equip(0x362C_337E)));
        assert_eq!(parse("give 052a9dff"), Some(Command::Give(0x052A_9DFF)));
        assert_eq!(parse("giveall"), Some(Command::GiveAll));
        assert_eq!(parse("waypoint"), Some(Command::Waypoint));
        assert_eq!(parse("goto -2351.6 -5522.8 8.4"), Some(Command::Goto((-2351.6f32).to_bits(), (-5522.8f32).to_bits(), 8.4f32.to_bits())));
        assert_eq!(parse("meteors"), Some(Command::Fun(FunAction::Meteors)));
        assert_eq!(parse("slowmo on"), Some(Command::Feature(Feature::SlowMotion, true)));
        assert_eq!(parse("drop 0ae05fb7"), Some(Command::Drop(0x0AE0_5FB7)));
        assert_eq!(parse("givemode replaces"), Some(Command::GiveAdds(false)));
        assert_eq!(parse("givemode"), None);
        assert_eq!(parse("stamina on"), Some(Command::Feature(Feature::Stamina, true)));
        assert_eq!(parse("repair"), Some(Command::Vehicle(VehicleAction::Repair)));
        assert_eq!(parse("nocollide on"), Some(Command::Feature(Feature::NoCollision, true)));
        assert_eq!(parse("god on"), Some(Command::God(true)));
        assert_eq!(parse("god off"), Some(Command::God(false)));
        assert_eq!(parse("infinite 1"), Some(Command::Infinite(true)));
        assert_eq!(parse("fill"), Some(Command::Fill));
        assert_eq!(parse("reset"), Some(Command::Reset));
        assert_eq!(parse("god"), None);
        assert_eq!(parse("fly"), None);
    }
}
