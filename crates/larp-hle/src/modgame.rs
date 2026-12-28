//! LOCAL (mod menu): the game adapter behind the PLAYER page of VICTORY: PERSONAL MOD MENU
//! (`larp-modmenu`, docs/custom/MOD_MENU_ROADMAP.md). Nothing of it runs unless `LARP_MOD_MENU=1` and a
//! player function was switched on from the menu: then the input poll calls [`tick`] every 8 ms. It never
//! touches the title's files or saves, only the running title's memory, and only while a function is on
//! (RESET ALL turns them all off; nothing is kept from one launch to the next).
//!
//! What it knows of this build of the title (found with Cheat Engine in session confort-2k and checked in
//! modmenu-god-1, 29/11/2026): a playable character's health is an f32 `A` in a structure that reads
//!
//! ```text
//! A-64  u32 5, u32 3, a pointer
//! A-48  a pointer P, then a pointer into the title's image at RVA 0x008DCC90
//! A-32  P again,     then a pointer into the title's image at RVA 0x008DD160
//! A-16  0.0, 100.0, the maximum (130.0), 200.0
//! A     the health, u32 2, ...
//! ```
//!
//! The two image pointers (virtual tables, it seems) are the same at each launch relative to the image base.
//! The search looks for the first one in the title's memory and keeps the places whose neighbours match:
//! two at the house on stilts, the two playable characters. Both are held (two hardware breakpoints); with
//! more than two (other characters of the same kind), the first one to lose health is taken for the player's.
//!
//! - VIE INFINIE: each tick writes the maximum to the health (a blow that kills at once still kills).
//! - VIE AU MAXIMUM: once.
//! - GOD MODE: also a hardware write breakpoint (DR0, DR1) on each health, on every thread: the exception
//!   handler puts the maximum back right after any write that leaves it lower, before the code that wrote it
//!   reads it again. The writers are noted (RVA, count, before and after) and logged to runtime.log.
//!
//! Session god-test (29/11): every write of the health is one instruction, RVA 0x008DC4E3 (`vmovss
//! [rsi+0x40], xmm0`, the breakpoint reports 0x008DC4E8 after it), in a function that refreshes the
//! structure from the game's own store of the value (kept obfuscated: never decoded nor written here) and
//! then hands `new - old`, computed from a copy kept in `xmm8`, to the structure's change callbacks. Falls
//! and blows were undone; the gas station explosion (a write of 0) still killed, the callbacks having been
//! told -130. Setting `xmm8` (and `xmm0`) to the maximum at that instruction too (session god-test-2) made the
//! difference 0: the callbacks were told nothing, the explosion still killed the character (another way,
//! the health untouched) and, told nothing, the game never respawned it; the bar was never redrawn either.
//! So that is off unless `LARP_MOD_GOD_REGISTERS=1` (an experiment). Instead the guard notes which
//! functions led to each lowering write (the return addresses on the stack at the trap, in the title's
//! image): the way to the damage code and to the explosion's own kill.

//!
//! Instant deaths (sessions god-test-2, heli-chute): every write of the health undone, the character still died:
//! the title gives it a dying task (25 places create one: falls, explosions, drowning...), whose state handler
//! asks RVA 0x017DEE00 "does this dying character die?" (17 callers, all of death) and only then runs the death
//! handler (dead flags, health set to 0). With GOD MODE on, an execution breakpoint (DR3) on that decision answers
//! no for the player's character (the title's own pointer to it, RVA 0x0AB56E38): the title then takes its own
//! branch for a character that does not die. Any other character's call runs the title's code.
//! Session god-mort: no death, but the character lay on the ground for good (its official health still 0, the
//! dying task could not end). So the guard also sets the health through the title's own function (RVA
//! 0x0191D9B0, the one its death handler sets 0 with and its scripts heal with: the title encodes its value
//! itself, nothing of the obfuscated value is read or forged here), at the decision and, after any blow the
//! guard undid, at the title's next pass through its cheat processing: the official health stays full.
//!
//! Vehicle names (session noms, 29/11): each model info holds the title's one-at-a-time hash (lower case) of its
//! internal name at +0x68; the title keeps one record per vehicle (virtual table at RVA 0x63DF640, the internal
//! name at +8), and its vehicle texts (objects with the virtual table at RVA 0x6501A20, the text at +8) in an array
//! its index of {key, object} pairs precedes; a vehicle's name is the text keyed by the hash of
//! "VEHICLESPEC_<NAME>_BASE_SPEC_ITEM", its description "..._DESC" (327 of 327 named by a record, 315 names, 272
//! descriptions). All read from the running game when the spawner page opens; nothing of it is kept.
//!
//! VEHICLE SPAWNER (29/11): the title keeps its cheats' functions (a table of 16 at RVA 0x063B6D10, cheat n
//! at n; 7 to 15 each create a vehicle of their own model through RVA 0x03011D30, in front of the player)
//! but not their codes: its pad reader still fills the 19 last inputs, and only a string hashing to 0 would
//! run cheat 0. Asked for a vehicle, the adapter sets an execution breakpoint (DR2) at the start of that
//! reader (RVA 0x01BAE8A0, run every frame by the title's update functions); at the next frame, on the
//! title's own thread and where it would have run a cheat itself, the handler calls the cheat's function
//! from the table (its own checks and sound included), then the breakpoint is taken away. The table, the
//! reader and the vehicle function are checked byte by byte first; otherwise nothing is called.
//! The vehicle function only creates a model already loaded and cancels its own request otherwise (session
//! modmenu-spawn-2: cheat 15 made its vehicle at once, the 7 others nothing in 5 tries). So the model is asked
//! for first, at the title's passes, with the title's own functions (model lookup, request, loaded?,
//! release, as the cheat calls them), the request kept until the model is loaded; then the cheat is run.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, EXCEPTION_SINGLE_STEP, INVALID_HANDLE_VALUE, NTSTATUS};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, CONTEXT_DEBUG_REGISTERS_AMD64, EXCEPTION_CONTINUE_EXECUTION,
    EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS, GetThreadContext, ReadProcessMemory, SetThreadContext,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
};

/// The two image pointers of the health's structure, as RVAs, and how far before the health they are.
const FIRST_RVA: usize = 0x008D_CC90;
const SECOND_RVA: usize = 0x008D_D160;
const FIRST_BEFORE: usize = 40;
/// The instruction that writes the health, as the breakpoint reports it (just after it), and the bytes
/// before that address: `vmovaps xmm8, xmm0` then `vmovss [rsi+0x40], xmm0`.
const WRITE_RVA: usize = 0x008D_C4E8;
const WRITE_BYTES: [u8; 9] = [0xC5, 0x78, 0x28, 0xC0, 0xC5, 0xFA, 0x11, 0x46, 0x40];
/// The structure read around a health: from 64 bytes before it, 72 bytes.
const FROM: usize = 64;
const LEN: usize = 72;
/// The maximum is this far before the health.
const MAX_BEFORE: usize = 8;
/// The title's memory (xmem's ranges, 0x1_0000_0000 to 0xE_1C80_0000 in the logs).
const SEARCH: (usize, usize) = (0x1_0000_0000, 0xF_0000_0000);
/// At most this many places kept from a search.
const CANDIDATES: usize = 256;
/// A search again at most this often while none is found.
const SEARCH_AGAIN: Duration = Duration::from_secs(10);
/// Ticks (8 ms) between looks for threads started since the breakpoints were set, and between reports.
const ARM_EVERY: u64 = 64;
const REPORT_EVERY: u64 = 625;

/// Healths watched at once: debug register slots 0 and 1 (2 and 3 are left to anyone else).
const SLOTS: usize = 2;
type Watch = [usize; SLOTS];
const NONE: Watch = [0; SLOTS];

/// The addresses the breakpoints watch (0: none), whether writes lowering them are undone, and their last
/// values (f32 bits) as the handler saw them.
static WATCHED: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static LAST: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
static GUARD: AtomicBool = AtomicBool::new(false);
/// Whether a breakpoint was ever set: from then on a single step with none of the other slots' bits is ours
/// (a thread not cleared yet may still trap after the guard is off).
static ARMED_EVER: AtomicBool = AtomicBool::new(false);
static UNDONE: AtomicU32 = AtomicU32::new(0);
/// Where the breakpoint lands after the health's writing instruction (0: its bytes were not as expected), and
/// how often its register copy was set too, or could not be (a context without the vector registers).
static KNOWN_WRITE: AtomicUsize = AtomicUsize::new(0);
/// `LARP_MOD_GOD_REGISTERS=1`: the register copy set too (off: it stopped the respawn, god-test-2).
static SET_REGISTERS: AtomicBool = AtomicBool::new(false);
/// The title's image, for telling return addresses on the stack.
static IMAGE: (AtomicUsize, AtomicUsize) = (AtomicUsize::new(0), AtomicUsize::new(0));
/// The functions that led to lowering writes at the known instruction: per caller (the return address of the
/// writing function), how often, the lowest value written, and the next return addresses in the image found
/// on the stack (taken the first time).
const CALLERS: usize = 16;
const DEPTH: usize = 8;
static CALLER: [AtomicUsize; CALLERS] = [const { AtomicUsize::new(0) }; CALLERS];
static CALLER_HITS: [AtomicU32; CALLERS] = [const { AtomicU32::new(0) }; CALLERS];
static CALLER_LOWEST: [AtomicU32; CALLERS] = [const { AtomicU32::new(0) }; CALLERS];
static CALLER_STACK: [[AtomicUsize; DEPTH]; CALLERS] = [const { [const { AtomicUsize::new(0) }; DEPTH] }; CALLERS];
/// The writing function's frame at the trap: four registers pushed and 0x68 bytes, so its return address is
/// at `rsp + 0x88` (from its prologue at RVA 0x8DC4A0: push r14, rsi, rdi, rbx; sub rsp, 0x68).
const RETURN_AT: usize = 0x88;
/// The title's per-frame cheat processing (its pad reader for cheat codes, among the frame's update functions
/// under 0x6359B29E): `sub rsp,28h; call 0x1BAE8B0; mov al,1; add rsp,28h; ret`.
const CHEATS_RVA: usize = 0x01BA_E8A0;
const CHEATS_BYTES: [u8; 16] = [0x48, 0x83, 0xEC, 0x28, 0xE8, 0x07, 0x00, 0x00, 0x00, 0xB0, 0x01, 0x48, 0x83, 0xC4, 0x28, 0xC3];
/// The title's cheat table (cheat n's function at n) and its vehicle cheats' functions.
const CHEAT_TABLE_RVA: usize = 0x063B_6D10;
/// The title's other cheats kept with a function (5 is an empty one): 2 full health, 3 one wanted star more, 4 one
/// less, 6 the next weather (seen by the player, session vehicules-noms). 0 and 1 share one function (0x3011950):
/// with the player's character there, it posts one of the title's events (class table 0x63ED5E0, through the
/// object at 0x6B0D1F0's virtual 0x180) and shows the text of key 0xF62FC3B9: its effect is to be seen (armes).
const PLAIN_CHEATS: [(u8, usize); 6] =
    [(0, 0x0301_1950), (1, 0x0301_1950), (2, 0x0301_19E0), (3, 0x0301_1BC0), (4, 0x0301_1C00), (6, 0x0301_1CB0)];
const VEHICLE_CHEATS: [(u8, usize); 9] = [
    (7, 0x0301_1CE0),
    (8, 0x0301_3300),
    (9, 0x0301_3330),
    (10, 0x0301_3360),
    (11, 0x0301_33B0),
    (12, 0x0301_33E0),
    (13, 0x0301_3410),
    (14, 0x0301_3440),
    (15, 0x0301_3470),
];
/// The function they create their vehicle with (a model's 64-bit hash): `push rsi; sub rsp,7E0h`.
const SPAWN_RVA: usize = 0x0301_1D30;
const SPAWN_BYTES: [u8; 8] = [0x56, 0x48, 0x81, 0xEC, 0xE0, 0x07, 0x00, 0x00];
/// The title's model functions, as the vehicle function calls them, with their first bytes: lookup (a model's
/// hash to its index, 0x3FFFFF if none), request (a 16-bit handle and the index), loaded? (the handle) and
/// release (the handle).
const MODEL_FUNCTIONS: [(usize, [u8; 8]); 4] = [
    (0x000B_F810, [0x56, 0x57, 0x55, 0x53, 0x48, 0x85, 0xC9, 0x74]),
    (0x03B2_5440, [0x56, 0x48, 0x83, 0xEC, 0x60, 0x89, 0x54, 0x24]),
    (0x051E_7FF0, [0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE]),
    (0x052D_56F0, [0x56, 0x48, 0x83, 0xEC, 0x20, 0x0F, 0xB7, 0x01]),
];
/// Where each vehicle cheat loads its model's hash (`mov rcx, imm64`: 48 B9 then the hash).
const MODEL_LOADS: [(u8, usize); 9] = [
    (7, 0x0301_1D0A),
    (8, 0x0301_3304),
    (9, 0x0301_3334),
    (10, 0x0301_338A),
    (11, 0x0301_33B4),
    (12, 0x0301_33E4),
    (13, 0x0301_3414),
    (14, 0x0301_3444),
    (15, 0x0301_3474),
];
const NO_MODEL: u32 = 0x3F_FFFF;
/// The title's passes a model may take to load (some 40 s at 22 frames a second).
const LOAD_PASSES: u32 = 900;
/// The model loading's stage: the poll thread sets [`ASK`]; the title's thread, at its passes, moves on.
const IDLE: u32 = 0;
const ASK: u32 = 1;
const LOADING: u32 = 2;
const RAN: u32 = 3;
const UNKNOWN_MODEL: u32 = 4;
const NOT_LOADED: u32 = 5;
static STAGE: AtomicU32 = AtomicU32::new(IDLE);
static MODEL_HASH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LOAD_SEEN: AtomicU32 = AtomicU32::new(0);
/// The title's request handle (it writes 16 bits at this address) and its model functions' addresses.
static REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static MODEL_FNS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
/// The model request kept (not released) once its function ran: a player model's, which the title loads into the
/// player later (its change is only queued: released at once, the model was gone and nothing changed, session
/// 2026-11-30_14-19-19_auto).
static MODEL_KEEP: AtomicBool = AtomicBool::new(false);

/// The title's model catalogue, as its model lookup (RVA 0xBF810) reads it: buckets from image+0x76D5CD0 (their
/// count at +4; 0x58 bytes each: +0x0C the number of models, +0x10 their hashes, +0x20 their indices), model
/// infos at [image+0x76D5C98] + index * [image+0x76D5CA0]. The vehicles' infos have their virtual table at RVA
/// 0x63E5DE0 and their family at +0x1DC (session modmenu-catalog-2: 327 vehicles of 39084 models).
const CATALOGUE_RVA: usize = 0x076D_5CD0;
const INFOS_RVA: usize = 0x076D_5C98;
const INFOS_STRIDE_RVA: usize = 0x076D_5CA0;
const VEHICLE_INFO_RVA: usize = 0x063E_5DE0;
/// The characters' model infos' virtual table (Jason's own: 2714 models, session 2026-11-30_14-04-15_auto).
const PED_INFO_RVA: usize = 0x0650_53A0;
const FAMILY_AT: usize = 0x1DC;

/// The model records' and the text objects' virtual tables, and where a model info holds its internal name's hash.
const RECORD_VTABLE_RVA: usize = 0x063D_F640;
const TEXT_VTABLE_RVA: usize = 0x0650_1A20;
const NAME_HASH_AT: usize = 0x68;

/// A vehicle of the running game's catalogue: its model's hash, its family and its internal name's hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CatalogueVehicle {
    model: u64,
    family: u32,
    name_hash: u32,
}

/// The vehicles of the running game's catalogue, in the catalogue's order.
type Catalogue = Vec<CatalogueVehicle>;

/// The title's decision "does this dying character die?" (`rcx` the character; `mov al,1; test dl,dl; jns`), and
/// its pointer to the player's character (its cheats read the player's position from it).
const DEATH_DECISION_RVA: usize = 0x017D_EE00;
const DEATH_DECISION_BYTES: [u8; 8] = [0xB0, 0x01, 0x84, 0xD2, 0x79, 0x12, 0x48, 0x85];
const PLAYER_PED_RVA: usize = 0x0AB5_6E38;
/// The decision's address once its breakpoint is set (it stays: a late trap there is still ours), the player's
/// pointer's address, whether GOD MODE is on, and how many deaths of the player were answered no.
static DEATH_AT: AtomicUsize = AtomicUsize::new(0);
static PLAYER_PED_AT: AtomicUsize = AtomicUsize::new(0);
static GOD_ON: AtomicBool = AtomicBool::new(false);
static DEATHS_STOPPED: AtomicU32 = AtomicU32::new(0);
/// A study (test menu `watchread`): the 8 bytes whose reads are logged through slot 3 (free while the death guard
/// is off), and the first reads seen: where (RIP, after the reading instruction) and the image addresses then on
/// the stack.
static READ_WATCH: AtomicUsize = AtomicUsize::new(0);
/// Whether the study's watch takes writes only (R/W3 = 01) rather than reads and writes (11).
static WATCH_WRITES: AtomicBool = AtomicBool::new(false);
const READS: usize = 16;
static READ_RIP: [AtomicUsize; READS] = [const { AtomicUsize::new(0) }; READS];
static READ_STACK: [[AtomicUsize; DEPTH]; READS] = [const { [const { AtomicUsize::new(0) }; DEPTH] }; READS];
static READ_HITS: [AtomicU32; READS] = [const { AtomicU32::new(0) }; READS];
/// The title's "set this character's health" (character, value, flag): `push rsi; push rbx; sub rsp,38h; vmovaps`.
const SET_HEALTH_RVA: usize = 0x0191_D9B0;
const SET_HEALTH_BYTES: [u8; 8] = [0x56, 0x53, 0x48, 0x83, 0xEC, 0x38, 0xC5, 0xF8];
/// Its address once checked, the health to set (f32 bits: the held structures' maximum), whether a top-up waits
/// for the title's next pass, and how many were made.
static SET_HEALTH_AT: AtomicUsize = AtomicUsize::new(0);
static HEALTH_MAX: AtomicU32 = AtomicU32::new(0);
static HEAL_PENDING: AtomicBool = AtomicBool::new(false);
static HEALS: AtomicU32 = AtomicU32::new(0);

/// The title's slot of the last vehicle its cheats made: the handle the creation callback (RVA 0x03011FA0)
/// stores (`[vehicle+0x9C]`); its low 17 bits all set when there is none.
const LAST_VEHICLE_RVA: usize = 0x06A9_3230;
const NO_VEHICLE: u32 = 0x1_FFFF;
/// The vehicle function only creates a model already loaded: a cheat that made nothing is run again, this
/// many times in all, this long apart (a model asked for may be loaded by then).
const SPAWN_TRIES: u8 = 5;
const SPAWN_CHECK: Duration = Duration::from_millis(1500);
/// How long a cheat waits for the title's next pass before it is dropped.
const HOOK_WAIT: Duration = Duration::from_secs(5);
/// The execution breakpoint's address once set (it stays: a late trap there is still ours), the cheat function
/// to run at the next pass, and how many ran.
static HOOK_AT: AtomicUsize = AtomicUsize::new(0);
/// Whether the pass running now trapped in a script's call of PLAYER_PED_ID (a script's context there: see
/// `features::script_hook`): set by the trap from the trapping address, never from the place the poll thread
/// means (while the breakpoint moves, a pass may still trap at the old place: session 2026-11-30_00-17-40_auto,
/// a car's model asked for in a script's call that way crashed the title).
static IN_SCRIPT: AtomicBool = AtomicBool::new(false);
/// Whether this build's PLAYER_PED_ID handler was found (the script's place can be taken), and its address.
static SCRIPT_PLACE: AtomicBool = AtomicBool::new(false);
static SCRIPT_AT: AtomicUsize = AtomicUsize::new(0);
static PENDING_CHEAT: AtomicUsize = AtomicUsize::new(0);
static CHEATS_RUN: AtomicU32 = AtomicU32::new(0);
/// The argument of the function waiting (a model's hash for the vehicle function; 0: none).
static PENDING_ARG: AtomicUsize = AtomicUsize::new(0);

/// The title's natives (its script functions) the menu calls: the 64-bit code the title gives each one, its name in
/// the community's table of this game's natives (NotHGM gta6-hash-database, `data/natives/natives.tsv`; the names
/// of what the PS5 menu called its tests were wrong: docs/custom/MOD_MENU_PS5_STUDY.md) and its handler in this
/// build. A handler counts only if it starts as a native's does (`cmp dword ptr [rcx+10h], 0`: a negative count asks
/// it for its code) and its identification branch writes that code (`mov rcx, code; mov [rax], rcx`) within its
/// first 0x100 bytes. Arguments are 8-byte slots (an entity or a vector is two: 16 bytes; a float is its bits in the
/// low half).
const NATIVES: [(u64, usize); 252] = [
    (0x2DFE_46C8_D8A0_DAA1, 0x0450_13E0), // GET_PLAYER_PED (player 0) -> the player's character
    (0x3BD9_0347_5A3C_78C9, 0x03C1_4370), // SET_ENTITY_INVINCIBLE (entity, on)
    (0x7463_9FCA_8E43_717C, 0x04BD_5550), // RESURRECT_PED (character)
    (0x11DC_91E6_D75B_42D3, 0x03E9_0B70), // SET_MAX_WANTED_LEVEL (level): seen working
    (0x37B2_7ED0_E86B_4B03, 0x03C1_4F80), // SET_ENTITY_VISIBLE (entity, visible)
    (0x7FB3_84F8_DD8F_14DF, 0x0450_8020), // SET_PLAYER_INVINCIBLE (player, on)
    (0xBE0F_39BF_DF49_C015, 0x022D_3120), // PLAYER_ID -> the player
    (0xB974_9640_0434_A90C, 0x04A9_0BD0), // _SET_PED_INFINITE_AMMO_ALL_WEAPONS (character, on)
    (0x04D2_1127_C5AD_3A60, 0x03CD_69A0), // SET_CLOCK_TIME (hour, minute, second, 0): seen working
    (0x6D40_C881_B2E5_A6F3, 0x03CD_53C0), // PAUSE_CLOCK (on)
    // The density multipliers for this frame (factor): vehicles, random vehicles, parked vehicles, scenario and
    // ambient pedestrians, and the six WORLD ones the PS5 menu called (unnamed).
    (0x03D8_4ECC_9F9C_8B14, 0x04A9_2990),
    (0x6F1E_15F3_E06E_2BBB, 0x04A9_0FD0),
    (0xC729_E2B5_0120_5689, 0x04A9_08C0),
    (0x5E3F_C767_85AA_9EBC, 0x04BD_B5E0),
    (0x1DF5_91DA_54F2_AAC0, 0x04BD_BD40),
    (0x68EF_9B06_B887_1B09, 0x04BD_6540),
    (0xE5D1_5782_9F6B_52FE, 0x04BF_5050), // GET_VEHICLE_PED_IS_IN (character, last) -> vehicle: seen working
    (0x562E_51A9_867E_ED7D, 0x04A9_3300), // SET_VEHICLE_FIXED (vehicle): seen working
    (0x116E_A2F5_8A73_CB9F, 0x04A9_2AA0), // SET_VEHICLE_DIRT_LEVEL (vehicle, level)
    (0x60ED_0918_0606_D50B, 0x04A9_33C0), // SET_VEHICLE_FORWARD_SPEED (vehicle, m/s, 0)
    (0x61E3_F9C2_08A4_F29D, 0x04BF_8EA0), // SET_PED_INTO_VEHICLE (character, vehicle, seat)
    (0xF6BA_C473_0990_7DF6, 0x03C1_34D0), // SET_ENTITY_COLLISION (entity, on, keep physics, 0)
    (0x7A27_6DB4_10A5_C2DD, 0x04BD_B850), // _SET_STAMINA_DEPLETION_MULTIPLIER (character, factor)
    (0x7640_5DE0_98A9_7F2F, 0x04BD_54C0), // _RESTORE_PED_STAMINA (character, amount)
    (0x3447_39AA_F8F2_9535, 0x04BD_7A70), // SET_PED_ARMOUR (character, amount)
    (0x3CDC_5451_252F_7504, 0x03E9_0FF0), // SET_POLICE_IGNORE_PLAYER (character, on)
    (0x4943_58BE_0455_E1F9, 0x04A9_0C30), // SET_PED_INFINITE_AMMO_CLIP (character, on)
    (0x338D_A2FB_7665_FB50, 0x04A8_7EA0), // _GIVE_WEAPON_COLLECTION_TO_PED (character, collection, 0)
    (0xAB68_83F3_5209_6D4D, 0x04A8_ECA0), // SET_CURRENT_PED_WEAPON (character, weapon, equip now, ...)
    (0x6C66_0BB2_5792_A0F9, 0x03C0_9D00), // GET_ENTITY_COORDS (entity, alive) -> vector
    (0xF9F5_FD94_F97B_C258, 0x03C1_3760), // SET_ENTITY_COORDS (entity, vector, ...)
    (0xFE1F_80AD_8D9C_CCDA, 0x04A9_4020), // SET_VEHICLE_ON_GROUND_PROPERLY (vehicle, ...)
    (0x76DA_47AD_CB9C_F589, 0x03E9_0490), // SET_EVERYONE_IGNORE_PLAYER (character, on)
    // The outfits of a persistent character (Jason, Lucia): its index, its active outfit slot (index, 0) and the one
    // to make active (index, slot, 1), and what the character wears (an experiment: session tenues).
    (0xC2AF_EF69_CD5E_1C47, 0x04BC_DD80), // _GET_PERSCHAR_INDEX_FROM_PED_INDEX (character) -> index
    (0x191B_F9A5_3177_25A0, 0x03E8_48E0), // _GET_ACTIVE_PERSCHAR_OUTFIT_HASH (index, 0) -> slot
    (0xD6F4_C201_E1AF_E58E, 0x03E8_FDA0), // _SET_ACTIVE_PERSCHAR_OUTFIT_HASH (index, slot, 1)
    (0xC876_0534_6745_7493, 0x03E8_55A0), // _GET_EQUIPPED_OUTFIT_FOR_PED (character) -> outfit
    // From the Americas menu v0.1.100 (its release keeps the options its author confirmed): its god mode is "player +
    // entity invincible" with SET_ENTITY_CAN_BE_DAMAGED, its flip SET_ENTITY_ROTATION, its spin
    // SET_ENTITY_ANGULAR_VELOCITY, its repair the tyres too.
    (0x46F1_79E0_F2F9_2ADD, 0x03C1_3310), // SET_ENTITY_CAN_BE_DAMAGED (entity, can)
    (0x6C02_4422_F1CA_C1EA, 0x03C1_2E90), // SET_ENTITY_ANGULAR_VELOCITY (entity, vector)
    (0x0121_BBE1_6337_CEB2, 0x03C1_4D00), // SET_ENTITY_ROTATION (entity, rotation, order, 1)
    (0x91D0_AAF8_3DCF_226A, 0x03C0_9ED0), // GET_ENTITY_HEADING (entity) -> degrees
    (0xE96D_F8FD_94B9_3678, 0x04A9_4CE0), // SET_VEHICLE_TYRE_FIXED (vehicle, tyre)
    (0x770B_D743_7213_4FD0, 0x04A8_81D0), // HAS_PED_GOT_WEAPON (character, weapon, 0, 0) -> bool
    (0xA8FE_D254_7BDA_3A0F, 0x04A8_5C40), // GET_SELECTED_PED_WEAPON (character) -> weapon
    // CREATE_PICKUP (pickup tag, position, flags, -1, network 0, 0, 0, 0.0, attach 0, 0) -> pickup: a weapon pickup tag
    // of the table at image+0xAAE38B8 becomes its pickup (0x4C204A0); session 2026-11-30_00-27-49_auto: a Kozlov
    // KZ-59 pickup made 1.5 m from the character, DOES_PICKUP_EXIST 1.
    (0xC22A_05A7_045F_73AF, 0x04C1_2CA0),
    (0x6256_DACF_8290_A709, 0x03C0_4930), // ADD_EXPLOSION (position, type, scale, audible, invisible, shake)
    (0xAF7A_B7A9_697D_509F, 0x03E9_1720), // SET_TIME_SCALE (scale)
    (0x13EF_4B1E_67AE_2185, 0x04BC_77D0), // CLEAR_AREA_OF_PEDS (position, radius, 0, 0, 0)
    // The waypoint teleport (names from VIctoryTrainer 2.0.1's table for this build, read only): the waypoint's
    // place, its area loaded, the ground's height written where its third slot points.
    (0x3954_A11B_DFD4_E440, 0x044C_0DE0), // IS_WAYPOINT_ACTIVE () -> bool
    (0x3C08_78C4_D64C_F2F8, 0x044B_E440), // _GET_WAYPOINT_COORDS () -> position
    (0x40D0_E830_AEC0_755A, 0x0446_0840), // NEW_LOAD_SCENE_START_SPHERE (position, radius, 0) -> bool
    (0xA3F8_F868_F6F6_08E4, 0x0445_FA60), // IS_LOAD_SCENE_LOADED () -> bool
    (0x63C1_863C_A574_FEE6, 0x0446_08B0), // NEW_LOAD_SCENE_STOP ()
    (0x9CE6_1954_D5D6_3565, 0x03E8_5910), // GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD (position, &z, &normal) -> bool
    (0x9D5F_CC36_F5C8_DF0E, 0x0446_9E80), // REQUEST_COLLISION_AT_COORD (position)
    // The PLAYER page after Leonida's Self page (names: our table and VIctoryTrainer 2.0.1's).
    (0xA95A_B1D5_4ED7_C88F, 0x04BD_83B0), // SET_PED_CAN_RAGDOLL (character, can)
    (0xD726_1ADD_945B_D73A, 0x04BD_9A50), // SET_PED_MAX_TIME_UNDERWATER (character, seconds)
    (0x5AF5_C62E_F7A4_07F0, 0x04BD_6370), // SET_PED_MOVE_RATE_OVERRIDE (character, rate)
    (0xA61F_8F08_4BE6_748A, 0x04BC_8270), // _CLEAR_PED_MOVE_RATE_OVERRIDE (character)
    (0x74C5_D2DA_F356_C98E, 0x0450_8320), // _SET_PLAYER_SPECIAL_ABILITY_METER (character, slot, value)
    (0xCB46_5154_10D6_6217, 0x0450_1440), // _GET_PLAYER_SPECIAL_ABILITY_METER (character, slot) -> value
    // The WORLD page after Leonida's World and Wanted Level pages.
    (0xD97C_F029_E6C2_03FA, 0x03E9_13F0), // SET_RAIN (level; -1: the weather's)
    (0x23FB_5660_2FF3_D27D, 0x03E9_21A0), // SET_WIND_SPEED (speed; -1: the weather's)
    (0x247E_EB50_28B5_3208, 0x03E9_1FC0), // _SET_WEATHER_TYPE_FROZEN (frozen)
    (0x88C9_7E5E_37D8_2C5F, 0x03E9_1DB0), // SET_PLAYER_WANTED_LEVEL (character, stars)
    (0x6D73_8559_B1B4_6693, 0x03E8_3400), // CLEAR_PLAYER_WANTED_LEVEL (character)
    (0xF674_0262_543A_CD06, 0x03E8_85A0), // GET_PLAYER_WANTED_LEVEL (character) -> stars
    // The VEHICLES page after Leonida's Vehicle page.
    (0x5B98_DBED_AAF3_1C6D, 0x04A9_2E20), // SET_VEHICLE_DOOR_OPEN (vehicle, door, loose, instantly)
    (0xA4EE_0DA5_5B00_329B, 0x04A9_3040), // SET_VEHICLE_DOORS_SHUT (vehicle, instantly)
    (0xF8A2_AA26_6908_7595, 0x04A9_2FE0), // SET_VEHICLE_DOORS_LOCKED (vehicle, 1 unlocked / 2 locked)
    (0x3465_D187_49B3_05EB, 0x04A9_3160), // SET_VEHICLE_ENGINE_ON (vehicle, on, instantly, no auto start)
    (0x7EBE_F0D1_E7E8_8C8D, 0x04A9_4C70), // SET_VEHICLE_TYRE_BURST (vehicle, tyre, on rim, damage)
    (0xCAEF_901A_142F_5B16, 0x04A9_4D40), // SET_VEHICLE_TYRES_CAN_BURST (vehicle, can)
    (0x17EE_ABE3_B407_ECE5, 0x04A9_2270), // SET_VEHICLE_CAN_BE_VISIBLY_DAMAGED (vehicle, can)
    (0xB0DB_962C_3798_02EB, 0x04A8_6480), // GET_VEHICLE_DOOR_LOCK_STATUS (vehicle) -> status
    (0x0522_993D_5719_2214, 0x04A8_AAF0), // IS_VEHICLE_TYRE_BURST (vehicle, tyre, completely) -> bool
    (0x098A_5D55_219F_EBD4, 0x04A8_6410), // GET_VEHICLE_DOOR_ANGLE_RATIO (vehicle, door) -> ratio
    (0xC9BA_E7E4_AD0B_A2FC, 0x04A8_24C0), // GET_CLOSEST_VEHICLE (position, radius, model 64 bits or 0, flags) -> vehicle
    // The wardrobe: the outfit handle of a persistent character's slot (read only).
    (0x0E21_C276_1D0F_B0EB, 0x03E8_5A00), // _GET_HANDLE_OF_PERSCHAR_OUTFIT (character key, slot) -> outfit handle
    // Leonida's next batch (names: our table).
    (0x5A5B_A7E8_701D_D98A, 0x04BC_7CA0), // CLEAR_PED_BLOOD_DAMAGE (character)
    (0x255B_C181_638D_F889, 0x04BC_8650), // CLEAR_PED_WETNESS (character)
    (0x88FE_2CC9_5483_DAE3, 0x03CC_D6D0), // ADD_TO_CLOCK_TIME (hours, minutes, seconds)
    (0x7231_1B09_CC69_CACF, 0x04A8_E870), // SET_CALMED_WAVE_HEIGHT_SCALER (scale)
    (0x8B35_3295_CA52_6C73, 0x04A8_BE20), // MODIFY_VEHICLE_TOP_SPEED (vehicle, percent)
    // Queues a player model change (RVA 0x451BDA0: a ring of requests {player, 0x1FFFF, model, flag}, no script context).
    (0x895C_EAF9_12BF_C7FF, 0x044F_CDC0), // SET_PLAYER_MODEL (player index, model 64 bits, flag)
    // The weather (RVA 0x3E950F0: an unknown type's hash is an index past the table's count, left alone). Session
    // 2026-11-30_15-03-04_auto, the type in use read at image+0xAB46190: (hash, 1, 0, 0, 0 s) changes nothing; (hash, 1,
    // 1, 0, 0 s) sets it at once, the title taking its region's variant (thunderstorm 0x7C1C4A13 gives n° 43,
    // 0xFA4D667F); the type of before set again the same way, then CLEAR_WEATHER_TYPE_PERSIST, and the cycle goes on.
    (0x01F6_A4A5_A6E8_B0E5, 0x03E9_20D0), // SET_WEATHER_TYPE (hash, now, persist, transition, seconds, ?, ?)
    (0x9001_C33C_7F5C_670E, 0x03E8_30B0), // CLEAR_OVERRIDE_WEATHER ()
    (0xECE1_B516_27A2_01A3, 0x03E8_3470), // CLEAR_WEATHER_TYPE_PERSIST ()
    (0x4358_CD16_B414_BD51, 0x03E8_6EC0), // GET_PREV_WEATHER_TYPE_HASH_NAME () -> the type in use
    // SUPER SAUT and NO-CLIP (names: our table; vectors as GET_ENTITY_COORDS gives them: x and y, then z).
    (0xFF5F_4068_3125_43A6, 0x04BD_0EA0), // IS_PED_JUMPING (character) -> bool
    (0x2730_6B56_B7FA_2D4E, 0x03C0_AAB0), // GET_ENTITY_VELOCITY (entity, 0) -> vector
    (0x9169_2E90_E366_4484, 0x03C1_4F10), // SET_ENTITY_VELOCITY (entity, vector)
    (0xA7D6_A859_FDAD_2D4A, 0x03CD_1FC0), // GET_GAMEPLAY_CAM_ROT (order 2) -> pitch, roll, yaw (degrees)
    (0x294E_68AB_8261_0485, 0x03C0_8A00), // FREEZE_ENTITY_POSITION (entity, on)
    (0xBA3B_9AE4_30D4_63F9, 0x03C1_3B80), // SET_ENTITY_HEADING (entity, degrees)
    // INVISIBLE off: the other visibility native too (the player, 30/11: back to visible did not show him again).
    (0x7CD0_27BC_1586_0A21, 0x03C0_8000), // SET_ENTITY_VISIBLE (entity, visible, 0)
    // The weather's state now (previous type, next type, how far to the next, on), its override over time.
    (0x5E21_92A2_05C1_C357, 0x03E9_2010), // SET_CURR_WEATHER_STATE (hash, hash, 0 to 1, on)
    (0xB271_E5BC_174B_BA1F, 0x03E9_2070), // _SET_WEATHER_OVERRIDE_OVERTIME_PERSIST (hash, seconds, ?)
    // BALLES EXPLOSIVES / INCENDIAIRES: a shot seen, a ray from the camera, an explosion where it ends.
    (0x32F8_0E5E_CB9E_97D7, 0x04BD_1930), // IS_PED_SHOOTING (character) -> bool
    (0xF467_A691_A6AC_DFDF, 0x03CD_1E40), // GET_GAMEPLAY_CAM_COORD () -> vector
    (0x5CE1_AA79_C886_F927, 0x0446_2E00), // START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE (from, to, flags, ignored, 7) -> test
    (0xAEF7_04E2_1217_5383, 0x0445_F390), // GET_SHAPE_TEST_RESULT (test, *hit, *end, *normal, *entity, 0) -> state
    // GARDES DU CORPS (names: our table; the creation's arguments read in its handler: model, position, heading, network,
    // script host, an options pair, a flag, a vector, a word; it answers 8 bytes).
    (0xC3A8_018F_37C8_3A00, 0x04BC_8DC0), // CREATE_PED (model, position, heading, 0, 1, 0, 0, 0, 0, 0, 0) -> character
    (0xCF9B_81F4_F8A3_9054, 0x0450_0FD0), // GET_PLAYER_GROUP (player 0) -> group
    (0x9A24_CE4A_60CB_7F01, 0x04BD_7B80), // SET_PED_AS_GROUP_MEMBER (character, group)
    (0x9D26_A0FB_8242_2FB7, 0x04BC_D6A0), // GET_PED_RELATIONSHIP_GROUP_HASH (character) -> hash
    (0x7D62_226D_37F5_8B53, 0x04BD_A5D0), // SET_PED_RELATIONSHIP_GROUP_HASH (character, hash)
    (0xC94D_0257_389D_D3F2, 0x03CD_79C0), // SET_PED_COMBAT_ABILITY (character, 0 to 2)
    (0xE2B6_2149_8510_47A3, 0x04BD_78E0), // SET_PED_ACCURACY (character, 0 to 100)
    (0xF7D1_A791_23E6_3D77, 0x03C1_2F00), // SET_ENTITY_AS_MISSION_ENTITY (entity, 1, 1)
    (0x04EB_943D_128B_FF80, 0x04BD_43F0), // REMOVE_PED_FROM_GROUP (character)
    // The camera drawn on screen (the aiming one while aiming: the gameplay camera's view sat beside the reticle, the
    // player, 30/11).
    (0x13D4_BE90_ACAD_1FDA, 0x03CD_2F10), // GET_FINAL_RENDERED_CAM_COORD () -> vector
    (0x7A22_D935_9FD9_7A42, 0x03CD_3090), // GET_FINAL_RENDERED_CAM_ROT (order 2) -> pitch, roll, yaw
    // The bodyguard found after its creation (CREATE_PED answers the same 8 bytes for every character: not it).
    (0x5880_7E9B_3CC5_4789, 0x04BC_A8C0), // GET_CLOSEST_PED (position, radius, 1, 1, *character, 0, 1, 0, 0) -> found
    (0x6DEF_2C9A_2589_560C, 0x03C0_A460), // GET_ENTITY_MODEL (entity) -> model (64 bits)
    (0x622A_2E49_ED7C_4747, 0x0446_95E0), // HAS_MODEL_LOADED (model 64 bits) -> bool
    (0x9DB9_03CF_05D7_01C5, 0x0446_1060), // REQUEST_MODEL (model 64 bits)
    // The bodyguards' answer to whoever hurts the player.
    (0xD2AD_2781_66CB_163B, 0x03C0_D050), // HAS_ENTITY_BEEN_DAMAGED_BY_ANY_PED (entity) -> bool
    (0xE956_E867_1642_9496, 0x03C0_A4C0), // _GET_ENTITY_MOST_RECENT_DAMAGER (entity) -> entity
    (0xB231_02F0_44E6_5382, 0x03C0_63A0), // CLEAR_ENTITY_LAST_DAMAGE_ENTITY (entity)
    (0xF845_3B7B_0E99_1B7B, 0x044C_4990), // TASK_COMBAT_PED (character, target, 0, 16, duration ms, 0)
    // The bodyguards following (the player's group answered 0 and they walked off: the player, 01/12).
    (0xCA84_7381_CFB5_1BD1, 0x044C_58A0), // TASK_FOLLOW_TO_OFFSET_OF_ENTITY (character, target, offset, speed, timeout, stop, _, _, persist, _, ?)
    (0xB92F_6357_3DF1_AF55, 0x04BF_A020), // TASK_ENTER_VEHICLE (character, vehicle, timeout ms, seat, speed, flags)
    (0xC090_DDB8_AFB2_AB20, 0x044C_7440), // TASK_LEAVE_ANY_VEHICLE (character, 0, 0)
    (0xEA19_D1F9_563A_A0E3, 0x04A8_4370), // GET_VEHICLE_MAX_NUMBER_OF_PASSENGERS (vehicle) -> count
    // The bodyguards neither flee nor give up (the player, 01/12: they vanished during a fight with the police).
    (0x9268_240B_6075_56B2, 0x04BD_5CB0), // SET_BLOCKING_OF_NON_TEMPORARY_EVENTS (character, on)
    (0x8371_2836_8F5D_2EEC, 0x04BD_8D60), // SET_PED_FLEE_ATTRIBUTES (character, attributes, on)
    (0xF86A_1FE6_6088_6B8C, 0x03CD_7A40), // SET_PED_COMBAT_ATTRIBUTES (character, attribute, on)
    (0xF043_FD10_68E2_C789, 0x04BD_95E0), // SET_PED_KEEP_TASK (character, on)
    // The bodyguards as allies (they shot each other and the player: the player, 01/12).
    (0xC8A5_C852_40DA_1476, 0x04BD_B410), // SET_RELATIONSHIP_BETWEEN_GROUPS (level, group, group)
    (0x79B6_1FEA_F10E_504E, 0x03C1_32B0), // SET_ENTITY_CAN_BE_DAMAGED_BY_RELATIONSHIP_GROUP (entity, can, group)
    // The bodyguards made on the ground, out of walls (three of five were lost in a narrow alley: session
    // 2026-12-01_08-17-42_auto).
    (0x75BE_6635_49E3_7178, 0x04BC_E580), // GET_SAFE_COORD_FOR_PED (position, on ground, out position, flags) -> found
    // The bodyguards' state, logged every 5 s (what they do in a fight, out of the camera's sight).
    (0x158C_3F08_7DC9_7878, 0x03C0_9F50), // GET_ENTITY_HEALTH (entity) -> health
    (0x18AF_B445_82A4_E077, 0x03C0_DDB0), // IS_ENTITY_DEAD (entity) -> dead
    (0xF5C1_568E_3496_F097, 0x04A8_9230), // IS_PED_ARMED (character, kinds) -> armed
    (0xC7E0_7B7D_4433_1FF4, 0x04BD_05E0), // IS_PED_FLEEING (character) -> fleeing
    // A fleeing bodyguard stopped (they fled the police and put their weapons away: session 2026-12-01_08-35-17_auto).
    (0xE950_0D32_1E10_C3ED, 0x044B_D630), // CLEAR_PED_TASKS (character, at once)
    // The bodyguards told to fight the hated (the police while the player is wanted): hating alone, they still fled
    // the gunfire like passers-by (session 2026-12-01_08-44-04_auto).
    (0x407C_AB01_6DDD_0CFF, 0x03CD_57D0), // REGISTER_HATED_TARGETS_AROUND_PED (character, radius, on)
    (0x5D64_2A68_7E7D_4A9E, 0x044C_4890), // TASK_COMBAT_HATED_TARGETS (character, centre, radius, 0, 0, 0, 0, 0.0)
    // Who is fighting around the player, by group (logged with the bodyguards' state).
    (0x4717_A060_54BE_A8CB, 0x04BC_8BB0), // _COUNT_RELATIONSHIP_GROUP_MEMBERS_IN_COMBAT_IN_AREA (group, centre, radius, ?) -> count
    (0x620D_66EB_6419_777A, 0x04BC_8B40), // _COUNT_RELATIONSHIP_GROUP_MEMBERS_IN_AREA (group, centre, radius, ?) -> count
    // Who is after the player or a guard (GOD MODE on, nobody hurts the player and no damager is ever read: the player
    // wants anyone who shoots at or hits him targeted, civilians, gangs, police: 01/12).
    (0x6BFF_5F4A_3299_015D, 0x03CD_1250), // GET_CURRENT_TARGET_FOR_PED (character) -> entity
    // The player's own target ("Assassinate the Target" of jedijosh920's Bodyguard Menu 1.7 for GTA V, read 01/12):
    // whom the player aims at and has hurt, the guards attack too.
    (0xF47C_F152_597E_83EE, 0x044F_F1E0), // GET_ENTITY_PLAYER_IS_FREE_AIMING_AT (player, out entity) -> aiming
    (0xEEBC_5379_8491_8413, 0x03C0_D1A0), // HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY (entity, by, 1, 1) -> damaged
    // Hits on the player with GOD MODE on (no damage, no damager): bullets that hit it, the one punching it (the
    // player, 01/12: the guards strike only at whoever touched him, a shot or a blow, not at whoever only aims).
    (0x5B02_1AE7_68FC_C610, 0x03E8_6A00), // _GET_NUMBER_OF_BULLETS_IMPACTED_ENTITY (entity, ?, ?) -> count
    (0xED68_02C6_E75C_1611, 0x04BC_B5B0), // GET_MELEE_TARGET_FOR_PED (character) -> entity
    // The bodyguards' orders (ATTENDRE ICI).
    (0x126C_E6A6_6E64_1EC1, 0x044C_84E0), // TASK_STAND_STILL (character, ms)
    // The guards' enemies in a group of their own, hated both ways: told to attack one character (TASK_COMBAT_PED) the
    // guards fled and never aimed (the player's sessions 13-24-44 and 14-14-11), while hating a group and told to fight
    // the hated they never fled and aimed (sessions 08-52-06, 09-01-49).
    (0xD6A6_DBC9_C781_CF9A, 0x04BC_66A0), // ADD_RELATIONSHIP_GROUP (name hash, out group) -> made
    (0x05CB_045D_D0DA_2651, 0x03CD_5B20), // REGISTER_TARGET (character, target, on)
    // Invincible, they have no use for cover (the player, 01/12: "ils sont en god mode, pourquoi se mettre à couvert"):
    // standing where they are and shooting at the highest rate.
    (0x6504_2FA8_B263_5EFF, 0x03CD_7CC0), // SET_PED_COMBAT_MOVEMENT (character, 0 stationary)
    (0x66F8_AD23_9EB2_5FDD, 0x03CD_84D0), // SET_PED_SHOOT_RATE (character, rate)
    // The guards fight within a sphere around the player that follows it (they drifted 30 to 80 m away, fleeing and
    // stopped 700 times: the player's session 2026-12-01_18-26-40). Slots read by its handler: character, entity,
    // offset (+0x20), radius (+0x30), two flags (+0x38, +0x40).
    (0x9BF4_C613_E7AB_DE83, 0x03CD_8180), // _SET_PED_DEFENSIVE_SPHERE_ATTACHED_TO_ENTITY (character, entity, offset, radius, ?, ?)
    // Lucia found as the player's group member or passenger (GET_CLOSEST_PED never gave her, mission character in a
    // fight beside the player: session 2026-12-01_19-55-07_lucia). Both read a 16-byte first argument and an index at
    // +0x10, and write a 16-byte character.
    (0x30DC_1268_AEBA_AB7C, 0x04BC_BA60), // GET_PED_AS_GROUP_MEMBER (group, index) -> character
    (0x8F49_AC99_44BF_22DD, 0x04A8_5110), // GET_PED_IN_VEHICLE_SEAT (vehicle, seat) -> character
    // Lucia's config flags copied onto the guards through the title's setter (index at +0x10, on at +0x18).
    (0x40BE_3B9C_E6EC_01B3, 0x04BD_8670), // SET_PED_CONFIG_FLAG (character, flag, on)
    // A combat attribute's effective value: from the character's own component 0x0F when it has one, else from its
    // defaults (*(component 0x25 + 0x1568) + 0x10: RVA 0x4EDB76E). Lucia has no component 0x0F (session
    // 2026-12-01_20-27-47): her attributes are her model's defaults.
    (0x91D6_1B1C_33D4_DFA6, 0x03CD_2A40), // _GET_PED_COMBAT_ATTRIBUTE (character, attribute) -> on
    // The guards keep the player's pace (the player, 01/12: "quand je cours elle court aussi, quand je m'arrête elle
    // vient pile à côté de moi") and draw or put away their weapon with it ("quand je sors une arme sans tirer, il la
    // sort aussi"): its gait, and the hand weapon of a character (what SET_CURRENT_PED_WEAPON puts away with).
    (0xD3F0_3E97_A81B_A832, 0x044C_14B0), // IS_PED_SPRINTING (character) -> yes
    (0xE890_D75D_3AD7_9003, 0x044C_1430), // IS_PED_RUNNING (character) -> yes
    (0xD464_F8E5_21B3_E7B4, 0x044C_09C0), // IS_PED_WALKING (character) -> yes
    (0x12D1_91DE_F700_EF66, 0x04A8_2C80), // _GET_DEFAULT_UNARMED_WEAPON_HASH (character) -> weapon
    // A guard too far in a fight comes back to the player still aiming at its target (the player, 01/12: "il s'éloigne
    // de moi, il faudrait qu'il reste près de moi à chaque fois"). The handler reads the character, the entity to go to
    // (+0x10), the one aimed at (+0x20), the speed (float +0x30), a float (+0x38, the task's +0x234: its radius), a
    // dword kept at the task's +0x268 (+0x40), flags or'ed into its +0x280 (+0x48) and a dword (+0x50) (RVA 0x44E6030).
    (0x2CAD_EF16_68B9_A779, 0x044C_6340), // TASK_GO_TO_ENTITY_WHILE_AIMING_AT_ENTITY
    (0x4B18_598A_0E9D_1ECC, 0x04BC_C890), // GET_PED_GROUP_INDEX (entity; its group's 16-byte handle)
    (0x8705_C177_A43B_B734, 0x044C_5EF0), // TASK_GO_TO_COORD_ANY_MEANS (entity, coords, speed, ...)
    // CHANGE_PLAYER_PED (player, character 16 bytes, keep tasks, flag, flag) -> changed: its handler 0x44FCEA0 calls
    // 0x451BC50, which takes the player's manager (0x5506990) to 0x284A940 and 0x5C72EF0 -> 0x1EBA830 (old character,
    // new one): the title's own change of the player's character (the same addresses as Menyoo DX12's change_player_ped
    // and post-swap functions, read in its rvas.json, never run).
    (0x0AB7_68C9_0340_657C, 0x044F_CEA0),
    // A character's bones, for drawing our own model over a hidden character (docs/custom/MOD_MENU_MODEL_SWAP.md, step
    // A; handlers checked on the exe on disk, 02/12): the bone's index from its id (entity, id) -> index (-1: none), its
    // position in the world (entity, index) -> vector, as last drawn (same), and GET_PED_BONE_COORDS (entity, id,
    // offset vector) -> vector.
    (0x41A5_51CE_C0BD_72F7, 0x04BC_BFF0), // GET_PED_BONE_INDEX
    (0xCB97_E35A_7D30_5AF1, 0x03C0_CCF0), // GET_WORLD_POSITION_OF_ENTITY_BONE
    (0x7F9A_6E15_A1DE_BEED, 0x03C0_B570), // _GET_LAST_DRAWN_POSITION_OF_ENTITY_BONE
    (0xBF17_94B1_E83F_8039, 0x04BC_BF70), // GET_PED_BONE_COORDS
    // _GET_WORLD_ROTATION_OF_ENTITY_BONE (entity, index, other path, order) -> Euler angles: its handler passes slot 2
    // (index), slot 3 != 0 and slot 4 to 0x3C2D9C0, which takes the entity's skeleton (vtable +0xA8, bone count at
    // +0x1D4), the bone's rotation from 0x5129280 (true: a path through the model's drawable instead) and converts it
    // with 0x5EFB3E0 in that rotation order (2 for SET_ENTITY_ROTATION here).
    (0x8D09_B8C0_C54C_5889, 0x03C0_CD60),
    // The camera drawn on screen for our own models (LARP_MOD_MODELS, docs/custom/MOD_MENU_MODEL_SWAP.md step B).
    (0xE1AF_7095_FB50_8868, 0x03CD_2FD0), // GET_FINAL_RENDERED_CAM_FOV () -> degrees
    (0x5C1A_A3DF_0CD6_0C71, 0x03CD_3030), // GET_FINAL_RENDERED_CAM_NEAR_CLIP () -> metres
    // GOJO SATORU's techniques (04/12): pushes and the techniques' coloured light. APPLY_FORCE_TO_ENTITY's code and
    // handler are also VIper's (viper-layout game.rs, its typed Entity::apply_force: entity, kind, force, offset,
    // component, direction relative, 0, force relative, 0, 1); ACTIVATE_PHYSICS too (a body at rest ignores pushes).
    (0xCCC0_F63B_0EA1_70A2, 0x03C0_5850), // APPLY_FORCE_TO_ENTITY (entity, kind, force, offset, 0, 0, 0, 0, 0, 1)
    (0xF206_D80B_2D26_1FB3, 0x03C0_7A90), // DRAW_LIGHT_WITH_RANGE (position, r, g, b, range, intensity), this frame
    (0x0F1D_F8CF_8EFC_EE52, 0x044F_BB70), // ACTIVATE_PHYSICS (entity)
    // SET_PED_DESIRED_HEADING (character, degrees): GOJO SATORU's turn to where it casts held (SET_ENTITY_HEADING
    // alone was undone by the character's own turning back, session 2026-12-04_00-55-59_gojo-anim).
    (0xD557_018F_55A5_8131, 0x04BD_89B0),
    // GOJO SATORU, 04/12 (the player: BLEU pulls the passers-by and whatever breaks, signs, fences, posts; names and
    // handlers from our study tables, `study/our_natives_named2.tsv`, each checked by its bytes at start): props made
    // movable, the ones held in a hand left alone, characters seen fallen, the camera's shaking stopped at the end.
    (0x0993_1CBB_0403_BB8C, 0x03C1_38E0), // SET_ENTITY_DYNAMIC (entity, on)
    (0x40A6_3F48_1195_29C5, 0x03C0_DC90), // IS_ENTITY_ATTACHED (entity) -> bool
    (0xA7E3_A4AA_B81B_1688, 0x04BD_1410), // IS_PED_RAGDOLL (character) -> bool
    (0x6F04_9A06_1F21_BC2D, 0x03CD_9380), // STOP_GAMEPLAY_CAM_SHAKING (at once)
    (0x5C8A_0210_F5D8_5AB9, 0x03C0_D940), // IS_ENTITY_AN_OBJECT (entity) -> bool
    // Which of the title's frames our models' scene is (to draw the one the picture shows, 04/12).
    (0x030E_FF3E_8820_56A7, 0x03E8_5700), // GET_FRAME_COUNT () -> count
    // GOJO SATORU after the GTA V mod's video (04/12): walking on the water, the Domain's kills and night, the melee.
    (0xD77E_C096_0357_4DC0, 0x04A8_79A0), // GET_WATER_HEIGHT (position, &height) -> found
    (0x7420_54EA_53D8_9812, 0x03C1_3BE0), // SET_ENTITY_HEALTH (entity, health, killer entity, 0, 0)
    (0xED6A_4B3D_621C_D89C, 0x04BD_1AB0), // IS_PED_SWIMMING (character) -> bool
    (0x3D4E_6E66_37D3_0DF7, 0x03CD_0E10), // GET_CLOCK_HOURS () -> hour
    (0x47DC_2440_B1E9_DDCE, 0x03CD_0E60), // GET_CLOCK_MINUTES () -> minute
    (0xE152_AEA6_B1DF_64D3, 0x04BD_0AF0), // IS_PED_IN_MELEE_COMBAT (character) -> bool
    (0x834C_DF67_555C_B075, 0x044B_D5C0), // CLEAR_PED_TASKS_IMMEDIATELY (character): the test file's `unstick 4`
    (0x2142_081B_5B71_B7FE, 0x03C1_2A50), // FREEZE_ENTITY_POSITION's other candidate (entity, on): `unstick 8`
    // The Domain's head crushed (the player, 04/12: the gore is on in the game): blood under the body, and the
    // title's damage packs by the hash of their name (read: the handler takes a 32-bit value at +0x10, then two
    // floats, and looks the entity up first; an unknown hash finds nothing).
    (0x0C14_16C0_2031_7316, 0x03C0_4430), // _ADD_BLOOD_POOLS_FOR_PED (character)
    (0x7734_F6C0_B920_6E78, 0x04BC_69E0), // APPLY_PED_DAMAGE_PACK (character, name hash, damage, multiplier)
    (0xD2DC_5E53_0320_0848, 0x03C0_D2C0), // HAS_ENTITY_CLEAR_LOS_TO_ENTITY (from, to, trace flags, 0) -> bool
    (0x6794_003C_E830_F2E7, 0x03C0_5E80), // _BREAK_ENTITY_FRAGMENT_AT_BONE (entity, bone index, ?)
    (0xD336_C479_8690_C1D2, 0x03C0_EBB0), // _IS_FRAGMENT_BONE_BROKEN (entity, bone index) -> bool
    (0x29C0_E72B_968E_A831, 0x04BD_88B0), // APPLY_DAMAGE_TO_PED (character, damage, armour first, damager, weapon, ?)
    (0xB7CB_1BED_799F_158E, 0x03CD_4260), // IS_GAMEPLAY_CAM_RENDERING -> bool
    (0xCE55_2407_4083_87F8, 0x03CD_3D20), // IS_CINEMATIC_CAM_RENDERING -> bool
    (0x5C72_F0C5_D2FA_312C, 0x04BC_F150), // EXPLODE_PED_HEAD (character, weapon)
    (0x389F_90D3_7989_AB34, 0x03E8_44A0), // SHOOT_SINGLE_BULLET_BETWEEN_COORDS (from, to, damage, ?, weapon, owner, audible, speed, ?)
    (0x7477_751D_7B7C_1671, 0x04A8_21A0), // GET_BEST_PED_WEAPON (character, ?) -> weapon
    (0x703C_39E5_3E85_6B33, 0x04BD_A4E0), // _SET_PED_RAGDOLL_BONE_SCALE (character, bone index, scale vector)
    // The title's own cameras that took the view 30 to 40 m off after a TAKE-DOWN (gojo-test30: far shots of the trees,
    // the road and the pond for 6 s, IS_GAMEPLAY_CAM_RENDERING still 1).
    (0x7A1B_32DF_74B5_2D9A, 0x03CD_3DC0), // IS_CINEMATIC_IDLE_CAM_RENDERING () -> on
    (0xFDDC_69CD_2E8E_CC64, 0x03CD_4300), // IS_GAMEPLAY_HINT_ACTIVE () -> on
    (0x2FD8_7D99_7979_56E1, 0x03CD_9330), // STOP_CODE_GAMEPLAY_HINT (at once)
    // Tried to bring the camera back when the title holds it far from the player (`camfix`, the player's session
    // gojo-joueur3: 30 far spells of 46 to 783 m, 3 to 15 s each, after explosions and blows).
    (0x9594_1094_E5DD_8264, 0x03CD_6210), // _RESET_GAMEPLAY_CAM_HEADING_AND_PITCH ()
    (0x45F0_6CF4_5EEF_51DA, 0x03CD_7460), // SET_FOLLOW_PED_CAM_VIEW_MODE (mode)
    (0xBCEC_0400_5EA6_1048, 0x03CD_43A0), // _IS_IN_GAMEPLAY_CAM_VIEW_MODE (mode) -> on
    (0x6F04_9A06_1F21_BC2D, 0x03CD_9380), // STOP_GAMEPLAY_CAM_SHAKING (at once)
    (0xE18B_6473_5188_6512, 0x03CC_DB70), // _CAM_SET_GAMEPLAY_HEADING_AND_PITCH (heading, pitch, rate, ?)
    // The player kept on its feet while SKIN GOJO is on (its camera went far each time it was knocked down, even with
    // SET_PED_CAN_RAGDOLL 0: gojo-joueur3, head 1.5 m lower all through each far spell).
    (0x16F5_45DA_2066_C11A, 0x04BD_8330), // SET_PED_CAN_RAGDOLL_FROM_PLAYER_IMPACT (character, can)
    (0x988D_727B_D996_A138, 0x04BD_B3B0), // SET_RAGDOLL_BLOCKING_FLAGS (character, flags)
    (0x302F_F5B4_2792_EFE0, 0x04BC_8860), // CLEAR_RAGDOLL_BLOCKING_FLAGS (character, flags)
    (0x9076_F447_0511_F663, 0x03C1_4AC0), // SET_ENTITY_PROOFS (entity, proofs, on)
    // What the vehicle pool gave checked (its handles took the player along into BLEU: gojo-test36).
    (0xA033_13B3_3C26_950B, 0x03C0_D8E0), // IS_ENTITY_A_VEHICLE (entity) -> bool
    // The Domain's cinematic shot (the player, 04/12 night: "des caméras cinématiques en face du joueur quand il
    // explose la tête"): the gameplay camera swung round to the front of the player, the time slowed. Not a scripted
    // camera (CREATE_CAMERA and RENDER_SCRIPT_CAMS belong to the running script: our passes also run where none runs,
    // and one left rendered would hold the view). From the study's table (data/modmenu/study/our_natives_named.tsv),
    // their identification checked in the image (04/12 night). The time: SET_TIME_SCALE, above.
    (0x9DE5_429C_2D9A_B686, 0x03CC_DBD0), // _CAM_SET_GAMEPLAY_RELATIVE_HEADING_AND_PITCH (heading, pitch, rate)
    (0xFB76_6755_3B54_0AC9, 0x03CD_1F00), // GET_GAMEPLAY_CAM_RELATIVE_HEADING () -> degrees
    // The Domain's locked shot (05/12 night, the player: "faut vraiment que ça lock comme si j'appuyais sur R3"): a
    // scripted camera, from our_natives_named.tsv (the community's table crossed with this build's handlers); each
    // checked at its handler as all the others.
    (0xD81D_29F4_6746_6460, 0x03CC_FEE0), // CREATE_CAMERA_WITH_PARAMS (name, position, rotation, fov, active, order) -> camera
    (0x611B_6219_0611_82BE, 0x03CD_6540), // SET_CAM_COORD (camera, position, 0)
    (0xE3C5_BF3D_6B74_C6CB, 0x03CD_5500), // POINT_CAM_AT_COORD (camera, position)
    (0x7726_2BD6_D899_91A6, 0x03CD_6640), // SET_CAM_FOV (camera, degrees)
    (0x9EC7_FF37_78D6_A435, 0x03CD_64A0), // SET_CAM_ACTIVE (camera, on)
    (0x1B6B_D1B0_CCD7_EE98, 0x03CD_5EE0), // RENDER_SCRIPT_CAMS (on, ease, ms, 1, 0, 0)
    (0x2802_AEBA_B198_1F49, 0x03CD_00E0), // DESTROY_CAM (camera, 0)
    (0x89B0_28FB_EAC5_2BA8, 0x03CD_0250), // DOES_CAM_EXIST (camera) -> on
    // Ported from Kerosene 0.10.1 (10/12, docs/custom/MOD_MENU_IMPORTS.md): codes and arguments read in its open
    // source, handlers found in this build's image by their codes (scripts' natfind, the same answer as the study's
    // runtime table for the flee; SET_ENTITY_HEALTH, used for UN TIR, UN MORT, was already ours at the same handler) and
    // their first bytes read: the petrol ones take a vehicle and a float at +0x10, the cops' a bool, the flee's an entity
    // (it accepts none), SET_GRAVITY_LEVEL stores its int in a global for the title to read, the secondary player's
    // returns a 16-byte entity.
    (0x27AF_2B2C_B362_AC7B, 0x04A9_0D90), // _SET_PETROL_LEVEL_FRACTION (vehicle, fraction)
    (0x6B5A_E56C_DDA2_D72A, 0x04A9_05B0), // _SET_MIN_PETROL_LEVEL_FRACTION (vehicle, fraction)
    (0xFDB2_AC92_EFD1_974D, 0x04BD_5F60), // SET_CREATE_RANDOM_COPS (on)
    (0xAEF0_5F7F_C962_4A4D, 0x03E8_4720), // FORCE_LIGHTNING_FLASH ()
    (0xD0E2_14F5_2A3E_6759, 0x03E9_0040), // SET_ALL_RANDOM_PEDS_FLEE_THIS_FRAME (entity)
    (0x469B_4D71_49A5_CD26, 0x03E9_07E0), // SET_GRAVITY_LEVEL (level 0 to 3)
    (0xDA47_D31E_9BE2_9968, 0x0450_0980), // VI_GET_SECONDARY_PLAYER_PED () -> character
    (0xD225_B15A_307E_896E, 0x03C0_D880), // IS_ENTITY_A_PED (entity) -> bool
    // Kerosene's second batch (10/12), found the same way; first bytes read: the fog's reveal takes a 16-byte vector and
    // the map's hash at +0x10, its update a bool and the hash at +8; TASK_HANDS_UP the character, a duration at +0x10,
    // the character faced at +0x18, two ints; the immobilizer natives a vehicle and a bool at +0x10 (the first's
    // handler starts at 0x4A93EA0, right after the function before it, no padding); DELETE_ENTITY hands its first slot
    // as it is to the title's delete: a pointer to the entity (the 16 bytes are read there).
    (0xA991_3491_8CCB_7BFD, 0x044C_26C0), // SET_MINIMAP_FOW_REVEAL_COORDINATE (vector, map hash)
    (0x0815_AC2C_9CD5_5EF4, 0x044C_36E0), // _SET_MINIMAP_FOW_SHOULD_UPDATE (on, map hash)
    (0x8658_06EF_0D15_4CE6, 0x044C_6A30), // TASK_HANDS_UP (character, ms, faced character, -1, 0)
    (0xE0EF_4FFB_6A7C_23C7, 0x04A9_3EA0), // immobilizer bit 13 (vehicle, on): Kerosene's kImmobilizerA
    (0xEF71_85CF_3B34_C7C6, 0x04A9_3F00), // immobilizer bit 12 (vehicle, on): Kerosene's kImmobilizerB
    (0x42E6_5B68_B32C_7387, 0x03C0_6FF0), // DELETE_ENTITY (pointer to the entity)
    // GOKU's blows (12/12): the body let fall for a while. Its arguments as VISE's public documentation says them; the
    // handler found by its code in this build's image.
    (0x54B6_2956_7F80_CD9A, 0x04BD_49E0), // _REQUEST_RAGDOLL_FOR_PED (character, pointer to its 128 bytes of parameters) -> bool
    // The source's scenes lean (15/12): the community's table, checked at its handler as all the others.
    (0xF528_78E6_9C20_597E, 0x03CD_67E0), // SET_CAM_ROT (camera, pitch roll yaw in radians, order, 0)
    // Time stopped for all (15/12): the community's table, each checked at its handler.
    (0x9959_D871_B7A6_0E03, 0x03CD_46A0), // IS_PED_IN_COMBAT (character, whom: 0 anyone) -> bool
    (0x4F35_6FBD_18C5_D992, 0x044C_76D0), // TASK_PAUSE (character, ms)
    (0xAADF_1C2C_629B_28BF, 0x04BF_8B40), // STOP_PED_SPEAKING (character, on)
    (0x90F1_24F0_4741_3F35, 0x04BF_9A90), // STOP_CURRENT_PLAYING_AMBIENT_SPEECH (character, 0)
    (0x907E_26F2_862D_0F19, 0x04BF_9AF0), // STOP_CURRENT_PLAYING_SPEECH (character, 0)
    (0x6BF0_4F17_565B_E3E1, 0x04BF_8BC0), // DISABLE_PED_PAIN_AUDIO (character, on)
    (0x2BD8_340A_7E06_12F6, 0x04A8_A7E0), // IS_VEHICLE_SIREN_ON (vehicle) -> bool
    (0xBF8D_B170_0AE9_3DC1, 0x04A9_4660), // SET_VEHICLE_SIREN (vehicle, on)
    (0xF11E_7CCD_193A_47CC, 0x04A9_5A40), // _STOP_VEHICLE_HORN (vehicle)
    (0x3374_F139_34AF_2850, 0x03C0_C570), // GET_SCREEN_COORD_FROM_WORLD_COORD (place, pointer to x, pointer to y: shares of the picture) -> seen
    // The sun's hours (28/12, `modgame_sun`). Their places are not in our tables: 0, looked for by their codes at the start.
    (0x60C3_ABAF_41CD_75E1, 0), // the hour the sun rises () -> hours, a float
    (0xCEA3_CA9C_BC0E_6009, 0), // the hour it sets () -> hours, a float
];
const N_PLAYER_PED: usize = 0;
const N_INVINCIBLE: usize = 1;
const N_RESURRECT: usize = 2;
const N_MAX_WANTED: usize = 3;
const N_VISIBLE: usize = 4;
/// Checked, not called: PLAYER_ID needs a running script (a crash), and SET_PLAYER_INVINCIBLE a player from it.
#[allow(dead_code)]
const N_PLAYER_INVINCIBLE: usize = 5;
#[allow(dead_code)]
const N_PLAYER_ID: usize = 6;
const N_AMMO: usize = 7;
const N_CLOCK: usize = 8;
const N_PAUSE_CLOCK: usize = 9;
const N_DENSITIES: std::ops::Range<usize> = 10..16;
const N_VEHICLE_OF: usize = 16;
const N_FIXED: usize = 17;
const N_DIRT: usize = 18;
const N_FORWARD: usize = 19;
const N_INTO: usize = 20;
const N_COLLISION: usize = 21;
const N_STAMINA_USE: usize = 22;
const N_STAMINA_RESTORE: usize = 23;
const N_ARMOUR: usize = 24;
const N_POLICE_IGNORE: usize = 25;
const N_CLIP: usize = 26;
const N_COLLECTION: usize = 27;
const N_EQUIP: usize = 28;
const N_COORDS: usize = 29;
const N_SET_COORDS: usize = 30;
const N_ON_GROUND: usize = 31;
const N_EVERYONE_IGNORE: usize = 32;
const N_PERSCHAR_OF: usize = 33;
const N_ACTIVE_OUTFIT: usize = 34;
const N_SET_ACTIVE_OUTFIT: usize = 35;
const N_EQUIPPED_OUTFIT: usize = 36;
const N_CAN_BE_DAMAGED: usize = 37;
const N_SPIN: usize = 38;
const N_ROTATION: usize = 39;
const N_HEADING: usize = 40;
const N_TYRE: usize = 41;
const N_HAS_WEAPON: usize = 42;
const N_SELECTED_WEAPON: usize = 43;
const N_CREATE_PICKUP: usize = 44;
const N_EXPLOSION: usize = 45;
const N_TIME_SCALE: usize = 46;
const N_CLEAR_PEDS: usize = 47;
const N_WAYPOINT_ON: usize = 48;
const N_WAYPOINT_AT: usize = 49;
const N_LOAD_SCENE: usize = 50;
// 51: IS_LOAD_SCENE_LOADED, kept in the table for the study (the ground probe decides now).
const N_SCENE_STOP: usize = 52;
const N_GROUND_Z: usize = 53;
const N_COLLISION_AT: usize = 54;
const N_CAN_RAGDOLL: usize = 55;
const N_UNDERWATER: usize = 56;
const N_MOVE_RATE: usize = 57;
const N_CLEAR_MOVE_RATE: usize = 58;
const N_SET_FOCUS: usize = 59;
const N_GET_FOCUS: usize = 60;
const N_RAIN: usize = 61;
const N_WIND: usize = 62;
const N_WEATHER_FROZEN: usize = 63;
const N_SET_WANTED: usize = 64;
const N_CLEAR_WANTED: usize = 65;
const N_GET_WANTED: usize = 66;
const N_DOOR_OPEN: usize = 67;
const N_DOORS_SHUT: usize = 68;
const N_DOORS_LOCKED: usize = 69;
const N_ENGINE_ON: usize = 70;
const N_TYRE_BURST: usize = 71;
const N_TYRES_CAN_BURST: usize = 72;
const N_VISIBLY_DAMAGED: usize = 73;
const N_LOCK_STATUS: usize = 74;
const N_IS_TYRE_BURST: usize = 75;
const N_DOOR_ANGLE: usize = 76;
const N_CLOSEST_VEHICLE: usize = 77;
const N_OUTFIT_HANDLE: usize = 78;
const N_CLEAR_BLOOD: usize = 79;
const N_CLEAR_WET: usize = 80;
const N_ADD_CLOCK: usize = 81;
const N_WAVES: usize = 82;
const N_TOP_SPEED: usize = 83;
// Kept in the table (its order gives the indices); no longer called (CHANGE_PLAYER_PED changes the character).
#[allow(dead_code)]
const N_SET_PLAYER_MODEL: usize = 84;
const N_WEATHER: usize = 85;
const N_CLEAR_OVERRIDE_WEATHER: usize = 86;
const N_CLEAR_WEATHER_PERSIST: usize = 87;
const N_WEATHER_NOW: usize = 88;
const N_IS_JUMPING: usize = 89;
const N_GET_VELOCITY: usize = 90;
const N_SET_VELOCITY: usize = 91;
const N_CAM_ROT: usize = 92;
const N_FREEZE_POSITION: usize = 93;
const N_SET_HEADING: usize = 94;
const N_VISIBLE_TOO: usize = 95;
const N_IS_SHOOTING: usize = 98;
const N_CREATE_PED: usize = 102;
const N_PLAYER_GROUP: usize = 103;
const N_GROUP_MEMBER: usize = 104;
const N_GET_RELATIONSHIP: usize = 105;
const N_SET_RELATIONSHIP: usize = 106;
const N_COMBAT_ABILITY: usize = 107;
const N_ACCURACY: usize = 108;
const N_MISSION_ENTITY: usize = 109;
const N_LEAVE_GROUP: usize = 110;
const N_SHOWN_CAM_COORD: usize = 111;
const N_SHOWN_CAM_ROT: usize = 112;
const N_CLOSEST_PED: usize = 113;
const N_ENTITY_MODEL: usize = 114;
const N_MODEL_LOADED: usize = 115;
const N_REQUEST_MODEL: usize = 116;
#[allow(dead_code, reason = "kept in the table: it stayed no while the police shot Jason")]
const N_DAMAGED_BY_PED: usize = 117;
const N_LAST_DAMAGER: usize = 118;
const N_CLEAR_DAMAGER: usize = 119;
#[allow(dead_code, reason = "kept: TASK_COMBAT_PED and the law's hate left, the guards fled under them")]
const N_COMBAT_PED: usize = 120;
const N_FOLLOW: usize = 121;
const N_ENTER_VEHICLE: usize = 122;
const N_LEAVE_VEHICLE: usize = 123;
const N_PASSENGERS: usize = 124;
const N_BLOCK_EVENTS: usize = 125;
const N_FLEE_ATTRIBUTES: usize = 126;
const N_COMBAT_ATTRIBUTES: usize = 127;
const N_KEEP_TASK: usize = 128;
const N_RELATIONSHIP_BETWEEN: usize = 129;
const N_DAMAGED_BY_GROUP: usize = 130;
const N_SAFE_COORD: usize = 131;
const N_HEALTH: usize = 132;
const N_DEAD: usize = 133;
const N_ARMED: usize = 134;
const N_FLEEING: usize = 135;
const N_CLEAR_TASKS: usize = 136;
const N_REGISTER_HATED: usize = 137;
const N_COMBAT_HATED: usize = 138;
const N_GROUP_IN_COMBAT: usize = 139;
const N_GROUP_IN_AREA: usize = 140;
const N_CURRENT_TARGET: usize = 141;
const N_FREE_AIM_AT: usize = 142;
const N_DAMAGED_BY: usize = 143;
const N_BULLETS_IN: usize = 144;
const N_MELEE_TARGET: usize = 145;
const N_STAND_STILL: usize = 146;
const N_ADD_GROUP: usize = 147;
const N_REGISTER_TARGET: usize = 148;
const N_COMBAT_MOVEMENT: usize = 149;
const N_SHOOT_RATE: usize = 150;
const N_DEFENSIVE_SPHERE: usize = 151;
const N_GROUP_MEMBER_AT: usize = 152;
const N_IN_SEAT: usize = 153;
const N_CONFIG_FLAG: usize = 154;
const N_GET_COMBAT_ATTRIBUTE: usize = 155;
const N_SPRINTING: usize = 156;
const N_RUNNING: usize = 157;
const N_WALKING: usize = 158;
const N_UNARMED_WEAPON: usize = 159;
const N_GO_TO_AIMING: usize = 160;
/// GET_PED_GROUP_INDEX: a character's group as the 16-byte handle SET_PED_AS_GROUP_MEMBER takes (its slots 2-3, read
/// whole by 0x4BE21E0; GET_PLAYER_GROUP answers a 4-byte number, which it never found: no guard was ever in a group,
/// no group record, session 2026-12-02_07-57-26).
const N_GROUP_OF: usize = 161;
/// TASK_GO_TO_COORD_ANY_MEANS (the test menu's `run`: the player's character sprinting 40 m ahead).
const N_GO_ANY_MEANS: usize = 162;
const N_CHANGE_PLAYER: usize = 163;
const N_BONE_INDEX: usize = 164;
const N_BONE_POSITION: usize = 165;
const N_BONE_DRAWN: usize = 166;
const N_BONE_COORDS: usize = 167;
const N_BONE_ROTATION: usize = 168;
const N_SHOWN_CAM_FOV: usize = 169;
const N_SHOWN_CAM_NEAR: usize = 170;
const N_FORCE: usize = 171;
const N_LIGHT: usize = 172;
const N_ACTIVATE_PHYSICS: usize = 173;
const N_DESIRED_HEADING: usize = 174;
const N_DYNAMIC: usize = 175;
const N_ATTACHED: usize = 176;
const N_IS_RAGDOLL: usize = 177;
const N_STOP_SHAKING: usize = 178;
#[allow(dead_code)]
const N_IS_OBJECT: usize = 179;
const N_FRAME_COUNT: usize = 180;
const N_WATER_HEIGHT: usize = 181;
const N_SET_HEALTH: usize = 182;
const N_SWIMMING: usize = 183;
const N_CLOCK_HOURS: usize = 184;
const N_CLOCK_MINUTES: usize = 185;
const N_IN_MELEE: usize = 186;
const N_CLEAR_TASKS_NOW: usize = 187;
const N_FREEZE_OTHER: usize = 188;
const N_BLOOD_POOLS: usize = 189;
const N_DAMAGE_PACK: usize = 190;
const N_CLEAR_LOS: usize = 191;
const N_BREAK_FRAGMENT: usize = 192;
const N_FRAGMENT_BROKEN: usize = 193;
const N_DAMAGE_PED: usize = 194;
const N_CAM_GAMEPLAY: usize = 195;
const N_CAM_CINEMATIC: usize = 196;
const N_EXPLODE_HEAD: usize = 197;
const N_SHOOT_BULLET: usize = 198;
const N_BEST_WEAPON: usize = 199;
const N_BONE_SCALE: usize = 200;
const N_CAM_IDLE: usize = 201;
const N_CAM_HINT: usize = 202;
const N_STOP_HINT: usize = 203;
const N_CAM_RESET: usize = 204;
const N_CAM_VIEW_MODE: usize = 205;
const N_CAM_IN_VIEW_MODE: usize = 206;
const N_CAM_STOP_SHAKE: usize = 207;
const N_CAM_HEADING_PITCH: usize = 208;
const N_RAGDOLL_FROM_IMPACT: usize = 209;
const N_RAGDOLL_BLOCK: usize = 210;
const N_RAGDOLL_UNBLOCK: usize = 211;
const N_PROOFS: usize = 212;
const N_IS_VEHICLE: usize = 213;
const N_CAM_RELATIVE: usize = 214;
const N_CAM_GET_RELATIVE: usize = 215;
const N_CAM_CREATE: usize = 216;
const N_CAM_COORD: usize = 217;
const N_CAM_POINT: usize = 218;
const N_CAM_FOV: usize = 219;
const N_CAM_ACTIVE: usize = 220;
const N_CAM_RENDER: usize = 221;
const N_CAM_DESTROY: usize = 222;
const N_CAM_EXISTS: usize = 223;
const N_PETROL: usize = 224;
const N_PETROL_MIN: usize = 225;
const N_RANDOM_COPS: usize = 226;
const N_LIGHTNING: usize = 227;
const N_PEDS_FLEE: usize = 228;
const N_GRAVITY: usize = 229;
const N_OTHER_PLAYER: usize = 230;
const N_IS_PED: usize = 231;
const N_FOW_REVEAL: usize = 232;
const N_FOW_UPDATE: usize = 233;
const N_HANDS_UP: usize = 234;
const N_IMMOBILIZER_A: usize = 235;
const N_IMMOBILIZER_B: usize = 236;
const N_DELETE: usize = 237;
const N_RAGDOLL: usize = 238;
const N_CAM_TURN: usize = 239;
const N_IN_COMBAT: usize = 240;
const N_TASK_PAUSE: usize = 241;
const N_SPEAKS_NOT: usize = 242;
const N_AMBIENT_SPEECH_OFF: usize = 243;
const N_SPEECH_OFF: usize = 244;
const N_PAIN_NOT: usize = 245;
const N_SIREN_ON: usize = 246;
const N_SIREN: usize = 247;
const N_HORN_OFF: usize = 248;
const N_SCREEN: usize = 249;
const N_SUNRISE: usize = 250;
const N_SUNSET: usize = 251;
/// The test menu's `run`, for the next script pass.
static NATIVE_RUN: AtomicBool = AtomicBool::new(false);

/// A character's 163 combat attributes as the title answers them (its own or its defaults), as bits.
fn combat_bits(g0: u64, g1: u64) -> [u8; 24] {
    let mut bits = [0u8; 24];
    for i in 0..COMBAT_ATTRIBUTES {
        if native(N_GET_COMBAT_ATTRIBUTE, &[g0, g1, i as u64]).is_some_and(|r| r[0] & 0xFF != 0) {
            bits[i / 8] |= 1 << (i % 8);
        }
    }
    bits
}
/// The guards' fighting sphere around the player (m), and how far in a fight a guard is brought back next to it (m).
const DEFENSE_RADIUS: f32 = 5.0;
const LEASH_FIGHT_M: f32 = 30.0;
/// In a fight, past this distance (m) a guard comes back to the player aiming at its target (told again every 2 s at
/// most), and fights again from its side once within [`COME_BACK_DONE_M`].
const COME_BACK_M: f32 = 5.0;
const COME_BACK_DONE_M: f32 = 2.5;
/// The guards' combat movement (SET_PED_COMBAT_MOVEMENT, kept at the combat component's +0x15B0 by RVA 0x5DAD246): 0
/// stationary, told with every combat order.
const GUARD_COMBAT_MOVEMENT: u64 = 0;
/// When each guard was last told to come back (ms; 0: not coming back), and how many times (logged as `come_backs`).
static GUARD_BACK: std::sync::Mutex<Vec<((u64, u64), u64)>> = std::sync::Mutex::new(Vec::new());
static COME_BACKS: AtomicU32 = AtomicU32::new(0);
/// The guards' enemies' relationship group (made once: ADD_RELATIONSHIP_GROUP of a name of ours; 0: not yet), hated by
/// the player's group and hating it; whoever touches us is put in it.
static ENEMY_GROUP: AtomicU64 = AtomicU64::new(0);
const ENEMY_GROUP_NAME: u64 = 0x5643_5445; // "VCTE", any name of ours
/// How often a guard is told again to fight the hated when it aims at none (ms).
const HATED_AGAIN_MS: u64 = 5_000;

/// The flee gate: the title's only giver of a flee task (RVA 0x50ADEE0, the character in rdx: `mov ebx, [rdx+0x9C]` at
/// RVA 0x50ADF05; it leaves with nothing given at RVA 0x50AE390) stops at once for a bodyguard. Its fear gauge held at 0
/// at every pass was not enough: it went back up to 7.7 between two passes and the guards fled 964 times in one fight
/// (the player's session 2026-12-01_20-51-49). Its first 12 bytes (the eight pushes, checked) moved to a trampoline and
/// replaced by a jump to a stub of ours that compares rdx with the guards' entities (at most 8, refreshed at every pass)
/// and returns 0 for one of them (counting it), else goes on into the title's code with every register as it was (the
/// stub only uses rax and r10, both free at a call). Put in at the first bodyguard; other characters flee as before.
const FLEE_GIVER_RVA: usize = 0x050A_DEE0;
const FLEE_GIVER_HEAD: [u8; 16] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0xB8];
/// The guards' entities (8 slots), then the flights stopped by the gate (slot 8).
static GUARD_ENTITIES: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
/// PROVOCATION's passers-by (10 slots) the gate stops as well while they are taunted (they fled the player: their mean
/// distance 14 m then 26 m in 15 s, session 2026-12-04_08-33_gojo-fix5).
static TAUNT_ENTITIES: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];
static FLEE_GATE: AtomicBool = AtomicBool::new(false);

fn install_flee_gate(image: usize) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if image == 0 || FLEE_GATE.swap(true, Ordering::Relaxed) {
        return false;
    }
    let at = image + FLEE_GIVER_RVA;
    let mut code = [0u8; 16];
    if at & 15 != 0 || !read(at, &mut code) || code != FLEE_GIVER_HEAD {
        return false;
    }
    // SAFETY: a page of our own for the trampoline and the stub.
    let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
    if page == 0 {
        return false;
    }
    // The trampoline: the twelve pushes, then `jmp [rip+0]` back to the title's `sub rsp, 0x2B8`.
    let mut t = code[..12].to_vec();
    t.extend_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    t.extend_from_slice(&((at + 12) as u64).to_le_bytes());
    let stub_at = page + 64;
    let table = GUARD_ENTITIES.as_ptr() as u64;
    // mov r10, table
    let mut s = vec![0x49, 0xBA];
    s.extend_from_slice(&table.to_le_bytes());
    // cmp rdx, [r10 + 8k]; je block  (8 times)
    let mut jumps = Vec::new();
    for k in 0..8u8 {
        s.extend_from_slice(&[0x49, 0x3B, 0x52, k * 8, 0x74, 0]);
        jumps.push(s.len() - 1);
    }
    // jmp next (over the block)
    s.extend_from_slice(&[0xEB, 8]);
    // block: lock inc qword [r10+0x40]; xor eax, eax; ret
    let block = s.len();
    s.extend_from_slice(&[0xF0, 0x49, 0xFF, 0x42, 0x40, 0x31, 0xC0, 0xC3]);
    for j in jumps {
        s[j] = (block - (j + 1)) as u8;
    }
    // next: mov rax, taunted; cmp rdx, [rax + 8k]; je block (backwards, 10 times)
    s.extend_from_slice(&[0x48, 0xB8]);
    s.extend_from_slice(&(TAUNT_ENTITIES.as_ptr() as u64).to_le_bytes());
    for k in 0..10u8 {
        s.extend_from_slice(&[0x48, 0x3B, 0x50, k * 8, 0x74, 0]);
        let j = s.len() - 1;
        s[j] = (block as isize - (j as isize + 1)) as i8 as u8;
    }
    // jmp [rip+0] -> trampoline
    s.extend_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    s.extend_from_slice(&(page as u64).to_le_bytes());
    // SAFETY: our own page, executable.
    unsafe {
        std::ptr::copy_nonoverlapping(t.as_ptr(), page as *mut u8, t.len());
        std::ptr::copy_nonoverlapping(s.as_ptr(), stub_at as *mut u8, s.len());
        FlushInstructionCache(GetCurrentProcess(), page as *const _, 4096);
    }
    let mut new = code;
    new[..2].copy_from_slice(&[0x48, 0xB8]);
    new[2..10].copy_from_slice(&(stub_at as u64).to_le_bytes());
    new[10..12].copy_from_slice(&[0xFF, 0xE0]);
    let mut protect = 0u32;
    // SAFETY: the function's 16 aligned bytes, checked above, made writable for one whole store and put back.
    unsafe {
        if VirtualProtect(at as *const _, 16, PAGE_EXECUTE_READWRITE, &mut protect) == 0 {
            return false;
        }
        let (o, n) = (u128::from_le_bytes(code), u128::from_le_bytes(new));
        let was = std::arch::x86_64::cmpxchg16b(at as *mut u128, o, n, Ordering::SeqCst, Ordering::SeqCst);
        let mut ignored = 0u32;
        VirtualProtect(at as *const _, 16, protect, &mut ignored);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, 16);
        was == o
    }
}

/// The title's getter of a character's component 0x2C (its pool index in ecx, the component's address back or 0), checked
/// by its first bytes, and the float at +0xF3C of that component: the only code that gives a character a flee task
/// (RVA 0x50ADEE0: found from the flee task's Clone, whose callers' stack in the player's session 2026-12-01_19-12-05
/// was always the same) gives it when that float reaches 2.5 (`vucomiss` against 2.5 at RVA 0x50AEE4B). Held at 0 on
/// the guards, they should not flee; its highest value seen is logged (`fear_max`).
const FEAR_COMPONENT_RVA: usize = 0x04D9_F7C0;
const FEAR_COMPONENT_BYTES: [u8; 12] = [0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00];
const FEAR_OFFSET: usize = 0xF3C;
static FEAR_MAX: AtomicU32 = AtomicU32::new(0);
static FEARS_CLEARED: AtomicU32 = AtomicU32::new(0);

/// A guard's fear gauge read (its highest value kept for the log) and set to 0.
fn guard_calm(g0: u64, g1: u64) {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut head = [0u8; 12];
    if image == 0 || !read(image + FEAR_COMPONENT_RVA, &mut head) || head != FEAR_COMPONENT_BYTES {
        return;
    }
    let entity = entity_of_handle(g0, g1);
    let mut index = [0u8; 4];
    if entity == 0 || !read(entity + 0x9C, &mut index) {
        return;
    }
    // SAFETY: the title's own getter checked by its first bytes (a plain function: index in ecx, address back in rax).
    let get = unsafe { std::mem::transmute::<usize, extern "C" fn(u32) -> usize>(image + FEAR_COMPONENT_RVA) };
    let component = get(u32::from_le_bytes(index));
    let mut value = [0u8; 4];
    if component == 0 || !read(component + FEAR_OFFSET, &mut value) {
        return;
    }
    let fear = f32::from_le_bytes(value);
    if fear.is_finite() && fear > f32::from_bits(FEAR_MAX.load(Ordering::Relaxed)) {
        FEAR_MAX.store(fear.to_bits(), Ordering::Relaxed);
    }
    if fear != 0.0 {
        // SAFETY: the float read just above in the character's component, on the title's thread.
        unsafe { std::ptr::write_unaligned((component + FEAR_OFFSET) as *mut f32, 0.0) };
        FEARS_CLEARED.fetch_add(1, Ordering::Relaxed);
    }
}

/// COPIER LE COMPORTEMENT DE LUCIA: a companion of the story fights at the player's side without fleeing; its
/// behaviour lies in its components (the player, 01/12: "copie-colle ses faits et gestes en mémoire"). The title's
/// getters of a character's components (pool index in ecx, address back), checked by their first bytes: the flee
/// attributes (component 0x25, 0x4FA1860, +0x1580: the guard's 0x680 set by SET_PED_FLEE_ATTRIBUTES showed there), the
/// 163 combat attributes' bits (component 0x0F, 0x4EDB7B0, +0x15C8: the title's setter 0x208D8A0 and getter 0x4EDB730
/// both reach it; read at 0x25 in session 2026-12-01_20-18-18 they were no attributes at all), the config flags
/// (0x4EF6280: bits at +0x10, 0x45C of them), the state (0x4E63D10: flags at +0x234), the fear gauge (0x4D9F7C0: +0xF3C).
const COMPONENT_HEAD: [u8; 12] = [0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00];
const BEHAVIOUR_RVA: usize = 0x04FA_1860;
const COMBAT_RVA: usize = 0x04ED_B7B0;
/// A character's running tasks: component 0x46 (getter 0x4DA10F0), their count at +0x3B8, each one a word pair at
/// +0x350 + 4 * i with its task type at +0x352 (as IS_PED_FLEEING reads them, RVA 0x2144D90: flee = type 0xCF).
const TASKS_RVA: usize = 0x04DA_10F0;
/// The combat attributes (0..=0xA2) and config flags (0..=0x45B) the title's setters take.
const COMBAT_ATTRIBUTES: usize = 0xA3;
const CONFIG_FLAGS: usize = 0x45C;
const CONFIG_RVA: usize = 0x04EF_6280;
const STATE_RVA: usize = 0x04E6_3D10;
const LUCIA_MODEL: u64 = 0x6B13_B6B4_3F95_9856;
/// What was copied from the companion (also kept in `companion.txt` beside the garments file, read back at the next
/// start): its relationship group, flee attributes, combat attributes' bits and config flags' bits.
#[derive(Clone, Copy)]
struct Copied {
    group: u32,
    flee: u32,
    combat: [u8; 24],
    config: [u8; 0x8C],
}
static COPIED_BEHAVIOUR: std::sync::Mutex<Option<Copied>> = std::sync::Mutex::new(None);
static COPIED_LOADED: AtomicBool = AtomicBool::new(false);

fn companion_file() -> Option<std::path::PathBuf> {
    std::env::var_os("LARP_MOD_MENU_GARMENTS").map(|g| std::path::PathBuf::from(g).with_file_name("companion.txt"))
}

fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn bytes_of(s: &str, out: &mut [u8]) -> bool {
    if s.len() != out.len() * 2 {
        return false;
    }
    out.iter_mut().enumerate().all(|(i, o)| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map(|v| *o = v).is_ok())
}

/// The copy kept in the file, read once (none: nothing copied yet).
fn copied() -> Option<Copied> {
    if !COPIED_LOADED.swap(true, Ordering::Relaxed) {
        if let Some(text) = companion_file().and_then(|p| std::fs::read_to_string(p).ok()) {
            let mut c = Copied { group: 0, flee: 0, combat: [0; 24], config: [0; 0x8C] };
            let mut ok = 0;
            for line in text.lines() {
                let Some((k, v)) = line.split_once('=') else { continue };
                ok += match k.trim() {
                    "group" => u32::from_str_radix(v.trim(), 16).map(|x| c.group = x).is_ok() as u32,
                    "flee" => u32::from_str_radix(v.trim(), 16).map(|x| c.flee = x).is_ok() as u32,
                    "combat" => bytes_of(v.trim(), &mut c.combat) as u32,
                    "config" => bytes_of(v.trim(), &mut c.config) as u32,
                    _ => 0,
                };
            }
            if ok == 4 {
                *COPIED_BEHAVIOUR.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
            }
        }
    }
    *COPIED_BEHAVIOUR.lock().unwrap_or_else(|e| e.into_inner())
}
static COMPANION_LINES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// The companion picked by the last copy (its handle), followed by the study when Lucia's model is not found.
static COMPANION_PICKED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// A character's component through the title's getter at `rva` (0: none).
fn component(g0: u64, g1: u64, rva: usize) -> usize {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut head = [0u8; 12];
    if image == 0 || !read(image + rva, &mut head) || head != COMPONENT_HEAD {
        return 0;
    }
    let entity = entity_of_handle(g0, g1);
    let mut index = [0u8; 4];
    if entity == 0 || !read(entity + 0x9C, &mut index) {
        return 0;
    }
    // SAFETY: the title's own getter checked by its first bytes (index in ecx, address back in rax).
    let get = unsafe { std::mem::transmute::<usize, extern "C" fn(u32) -> usize>(image + rva) };
    get(u32::from_le_bytes(index))
}

fn hex_at(at: usize, len: usize) -> String {
    let mut b = vec![0u8; len];
    if at == 0 || !read(at, &mut b) {
        return "-".into();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A character's running list's types (the tasks component's word pairs at +0x350, type in the high word).
fn running_types(g0: u64, g1: u64) -> Vec<u16> {
    let tasks = component(g0, g1, TASKS_RVA);
    let mut out = Vec::new();
    let mut count = [0u8; 4];
    if tasks != 0 && read(tasks + 0x3B8, &mut count) {
        for i in 0..u32::from_le_bytes(count).min(32) as usize {
            let mut e = [0u8; 4];
            if read(tasks + 0x350 + 4 * i, &mut e) {
                out.push(u16::from_le_bytes([e[2], e[3]]));
            }
        }
    }
    out
}

/// STUDY (the player, 02/12: "un copier-coller de Lucia"): the objects with a vtable in the title's .rdata that a
/// character reaches, as one line: those whose address lies in its entity at +0x6800..+0x6C00 (its task data at
/// +0x6838, as 0xA703F0 takes it) or in its tasks component (0x46, first 0x400 bytes), each `offset:vtable/type`
/// (the u32 at +0x10, a task's type), then one level into each (its first 0x200 bytes) in braces. Memory reads only.
fn object_tree(g0: u64, g1: u64) -> String {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let entity = entity_of_handle(g0, g1);
    if image == 0 || entity == 0 {
        return String::new();
    }
    let is_vtable = |v: usize| v >= image + 0x05F4_1000 && v < image + 0x067E_1C0C;
    let objects = |base: usize, len: usize| -> Vec<(usize, usize, usize, u32)> {
        let mut raw = vec![0u8; len];
        let mut found = Vec::new();
        if base == 0 || !read(base, &mut raw) {
            return found;
        }
        for k in (0..len).step_by(8) {
            let p = u64::from_le_bytes(raw[k..k + 8].try_into().unwrap_or_default()) as usize;
            if p < 0x10000 || p & 7 != 0 || (p >= image && p < image + 0x0B10_0000) {
                continue;
            }
            let mut head = [0u8; 0x18];
            if !read(p, &mut head) {
                continue;
            }
            let vt = u64::from_le_bytes(head[..8].try_into().unwrap_or_default()) as usize;
            if is_vtable(vt) {
                found.push((k, p, vt - image, u32::from_le_bytes(head[0x10..0x14].try_into().unwrap_or_default())));
            }
        }
        found
    };
    let mut out = String::new();
    for (label, base, len) in [("entity+0x6800", entity + 0x6800, 0x400), ("tasks", component(g0, g1, TASKS_RVA), 0x400)] {
        out.push_str(&format!("{label}=["));
        for (k, p, vt, ty) in objects(base, len).into_iter().take(24) {
            out.push_str(&format!("{k:#x}:{vt:#x}/{ty:#x}"));
            let children = objects(p, 0x200);
            if !children.is_empty() {
                let shown: Vec<String> = children.iter().take(10).map(|&(ck, _, cvt, cty)| format!("{ck:#x}:{cvt:#x}/{cty:#x}")).collect();
                out.push_str(&format!("{{{}}}", shown.join(" ")));
            }
            out.push(' ');
        }
        out.push_str("] ");
    }
    // Its running tasks (the tasks component's list: a word pair each, the type in the high word) and the objects of
    // those types it reaches: any pointer in the entity's first 0x8000 bytes or the component's first 0x1000 to an
    // object with a vtable in .rdata and one of those types at +0x10 (`e`/`c` + offset:vtable/type), with the pointers
    // in its first 0x180 bytes to other such objects (offset>type), to find where its task tree lies and its root.
    let tasks = component(g0, g1, TASKS_RVA);
    let mut running: Vec<u32> = Vec::new();
    let mut words = Vec::new();
    let mut count = [0u8; 4];
    if tasks != 0 && read(tasks + 0x3B8, &mut count) {
        for i in 0..u32::from_le_bytes(count).min(32) as usize {
            let mut e = [0u8; 4];
            if read(tasks + 0x350 + 4 * i, &mut e) {
                let (low, ty) = (u16::from_le_bytes([e[0], e[1]]), u16::from_le_bytes([e[2], e[3]]));
                running.push(ty as u32);
                words.push(format!("{ty:#x}(+{low:#x})"));
            }
        }
    }
    out.push_str(&format!("running=[{}] ", words.join(" ")));
    let typed = |p: usize| -> Option<(usize, u32)> {
        if !(0x1_0000_0000..0x100_0000_0000).contains(&p) || p & 7 != 0 {
            return None;
        }
        let mut head = [0u8; 0x18];
        if !read(p, &mut head) {
            return None;
        }
        let vt = u64::from_le_bytes(head[..8].try_into().unwrap_or_default()) as usize;
        let ty = u32::from_le_bytes(head[0x10..0x14].try_into().unwrap_or_default());
        (is_vtable(vt) && running.contains(&ty)).then_some((vt - image, ty))
    };
    let mut found: Vec<String> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for (tag, base, len) in [("e", entity, 0x8000usize), ("c", tasks, 0x1000)] {
        if base == 0 {
            continue;
        }
        for chunk in (0..len).step_by(0x1000) {
            let mut raw = vec![0u8; 0x1000];
            if !read(base + chunk, &mut raw) {
                continue;
            }
            for k in (0..0x1000).step_by(8) {
                let p = u64::from_le_bytes(raw[k..k + 8].try_into().unwrap_or_default()) as usize;
                let Some((vt, ty)) = typed(p) else { continue };
                let mut item = format!("{tag}+{:#x}:{vt:#x}/{ty:#x}", chunk + k);
                if !seen.contains(&p) {
                    seen.push(p);
                    let mut body = [0u8; 0x180];
                    if read(p, &mut body) {
                        let links: Vec<String> = (8..0x180)
                            .step_by(8)
                            .filter_map(|o| {
                                let q = u64::from_le_bytes(body[o..o + 8].try_into().unwrap_or_default()) as usize;
                                typed(q).map(|(_, t)| format!("+{o:#x}>{t:#x}"))
                            })
                            .collect();
                        if !links.is_empty() {
                            item.push_str(&format!("{{{}}}", links.join(" ")));
                        }
                    }
                } else {
                    item.push_str("(again)");
                }
                found.push(item);
                if found.len() >= 40 {
                    break;
                }
            }
        }
    }
    out.push_str(&format!("running_objects=[{}]", found.join(" ")));
    out
}

/// A character's behaviour in memory, as lines for the log.
fn behaviour_dump(who: &str, g0: u64, g1: u64) {
    let model = native(N_ENTITY_MODEL, &[g0, g1]).map_or(0, |r| r[0]);
    let group = native(N_GET_RELATIONSHIP, &[g0, g1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    let behaviour = component(g0, g1, BEHAVIOUR_RVA);
    let combat = component(g0, g1, COMBAT_RVA);
    let config = component(g0, g1, CONFIG_RVA);
    let state = component(g0, g1, STATE_RVA);
    let fear = component(g0, g1, FEAR_COMPONENT_RVA);
    let mut lines = COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner());
    lines.push(format!("{who}: model={model:#018x} group={group:#x} behaviour={behaviour:#x} combat={combat:#x} config={config:#x} state={state:#x} fear_component={fear:#x}"));
    lines.push(format!("{who}: flee_attributes(+0x1580)={} combat_attributes(0x0F+0x15C8)={} combat_attributes(answered)={}", hex_at(behaviour + 0x1580, 4), hex_at(combat + 0x15C8, 24), hex_of(&combat_bits(g0, g1))));
    lines.push(format!("{who}: combat_component+0x1500..0x1640={}", hex_at(combat + 0x1500, 0x140)));
    let tasks = component(g0, g1, TASKS_RVA);
    let mut count = [0u8; 4];
    let mut types = Vec::new();
    if tasks != 0 && read(tasks + 0x3B8, &mut count) {
        for i in 0..u32::from_le_bytes(count).min(32) as usize {
            let mut e = [0u8; 4];
            if read(tasks + 0x350 + 4 * i, &mut e) {
                types.push(format!("{:#x}(+{:#x})", u16::from_le_bytes([e[2], e[3]]), u16::from_le_bytes([e[0], e[1]])));
            }
        }
    }
    lines.push(format!("{who}: tasks_component={tasks:#x} running_task_types=[{}] flag(+0x3C1)={}", types.join(", "), hex_at(tasks + 0x3C1, 1)));
    lines.push(format!("{who}: behaviour+0x1500..0x1640={}", hex_at(behaviour + 0x1500, 0x140)));
    lines.push(format!("{who}: config_flags(+0x10)={}", hex_at(config + 0x10, 0x8C)));
    lines.push(format!("{who}: config_flags(+0x9C)={}", hex_at(config + 0x9C, 0x8C)));
    lines.push(format!("{who}: state(+0x230)={} fear(+0xF30)={}", hex_at(state + 0x230, 8), hex_at(fear + 0xF30, 0x20)));
}

/// The character pool (the entity pools' table at RVA 0xABBE7C0, pool 3 = characters, read as the title does at RVA
/// 0x1A5310F): base (+0), element size (+8), capacity (+0xC), per-slot words (+0x28), used mask (+0x30); a slot's full
/// index is `slot + ((word << 5) & 0xFFC00000) + 0x60000`, checked again by the title's own `entity_of_index`. The first
/// character of `model` (its handle), and how many characters were looked at.
const CHARACTER_POOL_RVA: usize = 0x0ABB_E7D8;

/// Every character of the pool: its handle (made by the title's handle_of from the slot checked by entity_of_index).
fn character_pool() -> Vec<(u64, u64)> {
    entity_pool(3)
}

/// The pool of each entity type (8 bytes each: 2 vehicles, 3 characters, 4 objects; VIper's `ENTITY_TYPE_POOLS` of
/// this build, read in its SDK, 04/12), its pool laid out as the character pool's above; a slot's full index carries
/// the type at bit 17 (0x60000 for the characters).
const ENTITY_TYPE_POOLS_RVA: usize = 0x0ABB_E7C0;
const OBJECT_TYPE: u32 = 4;

/// Every live entity of a type's pool: its handle (made when it has none: only for the characters, few).
fn entity_pool(kind: u32) -> Vec<(u64, u64)> {
    pool_addresses(kind).into_iter().filter_map(handle_of).collect()
}

/// Every live entity of a type's pool: its address (checked by the title's entity_of_index).
fn pool_addresses(kind: u32) -> Vec<usize> {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut word = [0u8; 8];
    if image == 0 || !read(image + ENTITY_TYPE_POOLS_RVA + 8 * kind as usize, &mut word) {
        return Vec::new();
    }
    let pool = u64::from_le_bytes(word) as usize;
    let (mut capacity, mut info, mut mask) = ([0u8; 4], [0u8; 8], [0u8; 4]);
    if pool == 0 || !read(pool + 0xC, &mut capacity) || !read(pool + 0x28, &mut info) || !read(pool + 0x30, &mut mask) {
        return Vec::new();
    }
    let (capacity, info, mask) = (u32::from_le_bytes(capacity).min(16384), u64::from_le_bytes(info) as usize, u32::from_le_bytes(mask));
    let mut out = Vec::new();
    for slot in 0..capacity {
        let mut w = [0u8; 4];
        if !read(info + slot as usize * 4, &mut w) {
            break;
        }
        let w = u32::from_le_bytes(w);
        if !w & mask != 0 {
            continue;
        }
        let address = entity_of_index(slot.wrapping_add((w << 5) & 0xFFC0_0000).wrapping_add(kind << 17));
        if address != 0 {
            out.push(address);
        }
    }
    out
}

fn find_in_character_pool(model: u64) -> (Option<(u64, u64)>, u32) {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut word = [0u8; 8];
    if image == 0 || !read(image + CHARACTER_POOL_RVA, &mut word) {
        return (None, 0);
    }
    let pool = u64::from_le_bytes(word) as usize;
    let (mut capacity, mut info, mut mask) = ([0u8; 4], [0u8; 8], [0u8; 4]);
    if pool == 0 || !read(pool + 0xC, &mut capacity) || !read(pool + 0x28, &mut info) || !read(pool + 0x30, &mut mask) {
        return (None, 0);
    }
    let (capacity, info, mask) = (u32::from_le_bytes(capacity).min(4096), u64::from_le_bytes(info) as usize, u32::from_le_bytes(mask));
    let mut looked = 0;
    for slot in 0..capacity {
        let mut w = [0u8; 4];
        if !read(info + slot as usize * 4, &mut w) {
            break;
        }
        let w = u32::from_le_bytes(w);
        if !w & mask != 0 {
            continue;
        }
        let index = slot.wrapping_add((w << 5) & 0xFFC0_0000).wrapping_add(0x6_0000);
        let address = entity_of_index(index);
        if address == 0 {
            continue;
        }
        looked += 1;
        let Some((h0, h1)) = handle_of(address) else { continue };
        if native(N_ENTITY_MODEL, &[h0, h1]).map_or(0, |r| r[0]) == model {
            return (Some((h0, h1)), looked);
        }
    }
    (None, looked)
}

/// The companion (Lucia, else the nearest character within 6 m that is neither the player nor a guard): its
/// behaviour logged, a guard's too, and its flee and combat attributes copied onto every guard (and kept for the next).
fn copy_companion(c0: u64, c1: u64) {
    let Some(r) = native(N_COORDS, &[c0, c1, 1]) else { return };
    let (px, py, pz) = vector(r);
    let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let player = entity_of_handle(c0, c1);
    let ours: Vec<usize> = guards.iter().map(|&(g0, g1)| entity_of_handle(g0, g1)).collect();
    // Lucia looked for among all the characters (the pool), then as a group member or passenger, then close by.
    let (in_pool, looked) = find_in_character_pool(LUCIA_MODEL);
    COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("companion: {looked} characters looked at in the pool, Lucia {}", if in_pool.is_some() { "found" } else { "not there" }));
    let mut lucia = in_pool;
    let mut nearest = None;
    if lucia.is_none() {
        let mut around: Vec<(f32, (u64, u64), u64)> = character_pool()
            .into_iter()
            .filter_map(|(h0, h1)| {
                let address = entity_of_handle(h0, h1);
                if address == 0 || address == player || ours.contains(&address) {
                    return None;
                }
                let r = native(N_COORDS, &[h0, h1, 1])?;
                let (x, y, z) = vector(r);
                let d = ((x - px).powi(2) + (y - py).powi(2) + (z - pz).powi(2)).sqrt();
                d.is_finite().then(|| (d, (h0, h1), native(N_ENTITY_MODEL, &[h0, h1]).map_or(0, |r| r[0])))
            })
            .collect();
        around.sort_by(|a, b| a.0.total_cmp(&b.0));
        let shown: Vec<String> = around.iter().take(5).map(|(d, _, m)| format!("{m:#018x} at {d:.1} m")).collect();
        COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("companion: nearest characters: {}", shown.join(", ")));
        if let Some(&(d, h, _)) = around.first() {
            if d <= 5.0 {
                lucia = Some(h);
            }
        }
    }
    // The player's group members and the passengers of its vehicle (a mission companion: never given by GET_CLOSEST_PED).
    let mut candidates: Vec<(u64, u64, &str)> = Vec::new();
    let group = native(N_PLAYER_GROUP, &[0]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    for i in 0..8u64 {
        if let Some([m0, m1, ..]) = native(N_GROUP_MEMBER_AT, &[group, 0, i]) {
            if m0 | m1 != 0 {
                candidates.push((m0, m1, "group member"));
            }
        }
    }
    if let Some([v0, v1, ..]) = native(N_VEHICLE_OF, &[c0, c1, 0]) {
        if v0 | v1 != 0 {
            for seat in [-1i32, 0, 1, 2, 3] {
                if let Some([s0, s1, ..]) = native(N_IN_SEAT, &[v0, v1, seat as u32 as u64]) {
                    if s0 | s1 != 0 {
                        candidates.push((s0, s1, "passenger"));
                    }
                }
            }
        }
    }
    for &(k0, k1, how) in &candidates {
        let address = entity_of_handle(k0, k1);
        let model = native(N_ENTITY_MODEL, &[k0, k1]).map_or(0, |r| r[0]);
        COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("companion candidate: {how} model={model:#018x} entity={address:#x}"));
        if address == 0 || address == player || ours.contains(&address) {
            continue;
        }
        if model == LUCIA_MODEL && lucia.is_none() {
            lucia = Some((k0, k1));
        } else if nearest.is_none() {
            nearest = Some((k0, k1));
        }
    }
    let mut points = if lucia.is_some() { Vec::new() } else { vec![(px, py, 6.0f32)] };
    for (ring, within) in [(4.0f32, 4.0f32), (10.0, 6.0), (18.0, 8.0)] {
        if lucia.is_some() {
            break;
        }
        for k in 0..8 {
            let a = (k as f32 * 45.0).to_radians();
            points.push((px + a.cos() * ring, py + a.sin() * ring, within));
        }
    }
    for (i, (x, y, within)) in points.into_iter().enumerate() {
        #[repr(C, align(16))]
        struct Place([u64; 4]);
        let mut found = Place([0; 4]);
        let near = native(N_CLOSEST_PED, &[pack(x, y), pz.to_bits() as u64, within.to_bits() as u64, 1, 1, found.0.as_mut_ptr() as u64, 0, 1, 0, 0])
            .is_some_and(|r| r[0] & 0xFF != 0);
        let (f0, f1) = (found.0[0], found.0[1]);
        let address = entity_of_handle(f0, f1);
        if !near || address == 0 || address == player || ours.contains(&address) {
            continue;
        }
        if native(N_ENTITY_MODEL, &[f0, f1]).map_or(0, |r| r[0]) == LUCIA_MODEL {
            lucia = Some((f0, f1));
            break;
        }
        if i == 0 && nearest.is_none() {
            nearest = Some((f0, f1));
        }
    }
    if let Some((p0, p1)) = lucia.or(nearest) {
        // The study follows this companion from now on (its model may not be Lucia's known one).
        COMPANION_PICKED[0].store(p0, Ordering::Relaxed);
        COMPANION_PICKED[1].store(p1, Ordering::Relaxed);
        study::LUCIA[0].store(p0, Ordering::Relaxed);
        study::LUCIA[1].store(p1, Ordering::Relaxed);
    }
    let Some((l0, l1)) = lucia.or(nearest) else {
        COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push("companion: none found near the player".into());
        return;
    };
    behaviour_dump(if lucia.is_some() { "lucia" } else { "nearest" }, l0, l1);
    if let Some(&(g0, g1)) = guards.first() {
        behaviour_dump("guard", g0, g1);
    }
    let (behaviour, config) = (component(l0, l1, BEHAVIOUR_RVA), component(l0, l1, CONFIG_RVA));
    let mut c = Copied { group: 0, flee: 0, combat: combat_bits(l0, l1), config: [0; 0x8C] };
    let mut flee = [0u8; 4];
    if behaviour == 0 || config == 0 || !read(behaviour + 0x1580, &mut flee) || !read(config + 0x10, &mut c.config) {
        COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push("companion: its components could not be read; nothing copied".into());
        return;
    }
    c.flee = u32::from_le_bytes(flee);
    c.group = native(N_GET_RELATIONSHIP, &[l0, l1]).map_or(0, |r| r[0] as u32);
    // Empty answers (model, group and combat attributes all 0: the player's session 2026-12-01_21-29-48, every
    // character's model read 0 at that moment) are never kept: the good copy in the file would be lost.
    let model = native(N_ENTITY_MODEL, &[l0, l1]).map_or(0, |r| r[0]);
    if model == 0 || c.group == 0 || c.combat.iter().all(|&b| b == 0) || c.config.iter().all(|&b| b == 0) {
        COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!(
            "companion: empty answers (model {model:#x}, group {:#x}); nothing copied, the file kept as it was",
            c.group
        ));
        return;
    }
    *COPIED_BEHAVIOUR.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
    COPIED_LOADED.store(true, Ordering::Relaxed);
    if let Some(path) = companion_file() {
        let text = format!(
            "# Lucia's behaviour copied by the mod menu (COPIER LE COMPORTEMENT DE LUCIA), applied to every bodyguard.\ngroup={:08x}\nflee={:08x}\ncombat={}\nconfig={}\n",
            c.group,
            c.flee,
            hex_of(&c.combat),
            hex_of(&c.config)
        );
        let saved = std::fs::write(&path, text).is_ok();
        COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("companion: kept in {} ({})", path.display(), if saved { "written" } else { "NOT written" }));
    }
    for (g0, g1) in guards {
        apply_copied(g0, g1);
    }
}

/// The companion's behaviour set on a guard through the title's own setters: each combat attribute and each config flag
/// that differs set to the companion's value, its flee attributes (never flee, never cower, no hands up kept on: they
/// cost nothing), its relationship group (hating the enemies both ways). Logged: how many of each were changed.
fn apply_copied(g0: u64, g1: u64) {
    let Some(c) = copied() else { return };
    let config = component(g0, g1, CONFIG_RVA);
    let now_combat = combat_bits(g0, g1);
    let mut now_config = [0u8; 0x8C];
    if config == 0 || !read(config + 0x10, &mut now_config) {
        return;
    }
    let bit = |b: &[u8], i: usize| b[i / 8] >> (i % 8) & 1;
    let mut changed = (0, 0);
    for i in 0..COMBAT_ATTRIBUTES {
        if bit(&now_combat, i) != bit(&c.combat, i) {
            native(N_COMBAT_ATTRIBUTES, &[g0, g1, i as u64, u64::from(bit(&c.combat, i))]);
            changed.0 += 1;
        }
    }
    for i in 0..CONFIG_FLAGS {
        if bit(&now_config, i) != bit(&c.config, i) {
            native(N_CONFIG_FLAG, &[g0, g1, i as u64, u64::from(bit(&c.config, i))]);
            changed.1 += 1;
        }
    }
    native(N_FLEE_ATTRIBUTES, &[g0, g1, 0x7FF, 0]);
    native(N_FLEE_ATTRIBUTES, &[g0, g1, u64::from(c.flee | 512 | 1024 | 128), 1]);
    if c.group != 0 {
        native(N_SET_RELATIONSHIP, &[g0, g1, u64::from(c.group)]);
        GUARD_GROUP[0].store(u64::from(c.group), Ordering::Relaxed);
        let enemies = enemy_group(u64::from(c.group));
        native(N_RELATIONSHIP_BETWEEN, &[RELATIONSHIP_HATE, u64::from(c.group), enemies]);
        native(N_RELATIONSHIP_BETWEEN, &[RELATIONSHIP_HATE, enemies, u64::from(c.group)]);
    }
    COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!(
        "companion: applied to guard {:x}: {} combat attributes and {} config flags changed, group {:#x}",
        g1 & 0xFFFF,
        changed.0,
        changed.1,
        c.group
    ));
}

/// The enemies' group, made (and hated both ways with the guards' group) at the first need.
fn enemy_group(ours: u64) -> u64 {
    let g = ENEMY_GROUP.load(Ordering::Relaxed);
    if g != 0 {
        return g;
    }
    #[repr(C, align(16))]
    struct Out([u64; 2]);
    let mut out = Out([0; 2]);
    native(N_ADD_GROUP, &[ENEMY_GROUP_NAME, out.0.as_mut_ptr() as u64]);
    let made = match out.0[0] & 0xFFFF_FFFF {
        0 => ENEMY_GROUP_NAME,
        h => h,
    };
    native(N_RELATIONSHIP_BETWEEN, &[RELATIONSHIP_HATE, ours, made]);
    native(N_RELATIONSHIP_BETWEEN, &[RELATIONSHIP_HATE, made, ours]);
    ENEMY_GROUP.store(made, Ordering::Relaxed);
    made
}

/// A character that touched us put in the enemies' group (hated by the guards; hating the player and the guards).
fn make_enemy(h0: u64, h1: u64, ours: u64) {
    let enemies = enemy_group(ours);
    if native(N_GET_RELATIONSHIP, &[h0, h1]).map_or(0, |r| r[0] & 0xFFFF_FFFF) != enemies {
        native(N_SET_RELATIONSHIP, &[h0, h1, enemies]);
    }
}
/// TASK_COMBAT_PED's fifth argument is a duration in ms (the handler's callee at RVA 0x44EA980 takes it as an integer,
/// makes it a float and multiplies it by 0.001): with 0 the guards' fights ended at once, they never aimed at their
/// target and fled (the player's session 2026-12-01_13-24-44: 69 orders, aiming=false all along). 30 s, told again
/// when they no longer aim at it.
#[allow(dead_code, reason = "TASK_COMBAT_PED left: the guards fled under it")]
const COMBAT_MS: u64 = 30_000;
/// The bullets counted on the player at the last look (two readings, the count's two flags off and on; -1: none yet),
/// and the hits seen (logged in the state report).
static BULLETS_SEEN: [AtomicU64; 2] = [const { AtomicU64::new(u64::MAX) }; 2];
static HITS_SEEN: AtomicU32 = AtomicU32::new(0);
/// Attackers seen dead (logged in the state report as `down`).
static HOSTILES_DOWN: AtomicU32 = AtomicU32::new(0);
/// Guards' flights stopped (logged in the state report as `flees`).
static FLEES_STOPPED: AtomicU32 = AtomicU32::new(0);
/// Guards brought back in a fight (logged in the state report as `leashed`).
static LEASHED: AtomicU32 = AtomicU32::new(0);
/// Whoever touched the player or a guard (a shot, a blow) or was hurt by the player: fought until dead or 80 m away
/// (handle, address).
static HOSTILES: std::sync::Mutex<Vec<((u64, u64), usize)>> = std::sync::Mutex::new(Vec::new());
/// ATTENDRE ICI: the guards hold where they are (no following) until SUIVRE.
static GUARDS_HOLD: AtomicBool = AtomicBool::new(false);
/// An order for the guards from the menu (0 none, 1 follow, 2 hold, 3 send the nearest away, 4 the last one).
static NATIVE_GUARD_ORDER: AtomicU32 = AtomicU32::new(0);
/// When COPIER LE COMPORTEMENT DE LUCIA was asked and is waiting for the usual script's call (0: not waiting).
static COPY_ASKED: AtomicU64 = AtomicU64::new(0);
static NATIVE_GUARD_ORDER_LAST: AtomicU32 = AtomicU32::new(0);
/// Guards sent away one by one (logged).
static GUARD_SENT_ONE: AtomicU32 = AtomicU32::new(0);
/// Characters the player hurt that the guards were sent at (logged in the state report).
static PLAYER_TARGETS: AtomicU32 = AtomicU32::new(0);
/// Whether the guards were fighting someone found at the last looks, and when one was last found (ms): the fight over
/// (none for FIGHT_OVER_MS, the player not wanted), they follow again.
static FOUGHT: AtomicBool = AtomicBool::new(false);
static FOUND_AT: AtomicU64 = AtomicU64::new(0);
const FIGHT_OVER_MS: u64 = 4_000;
/// While the player is wanted, the guards told every HATED_EVERY_MS to fight the hated around it (ms of the last).
static HATED_AT: AtomicU64 = AtomicU64::new(0);
#[allow(dead_code, reason = "kept for the study: told to fight the hated, they only aimed (session 2026-12-01_09-25-47)")]
const HATED_EVERY_MS: u64 = 8_000;
/// While the player is wanted, the police around it looked for every TARGETS_EVERY_MS and each guard sent at one
/// (TASK_COMBAT_PED), told again when its target changes or every TARGET_AGAIN_MS: hating the police and told to fight
/// the hated, they only aimed; with GOD MODE nobody hurt the player and the attacker was never known (the player's
/// session 2026-12-01_09-25-47, 4 stars).
const TARGETS_EVERY_MS: u64 = 1_000;
#[allow(dead_code, reason = "kept: TASK_COMBAT_PED and the law's hate left, the guards fled under them")]
const TARGET_AGAIN_MS: u64 = 6_000;
/// Per guard: its target and when it was sent at it (ms).
static GUARD_TARGETS: std::sync::Mutex<Vec<((u64, u64), (u64, u64), u64)>> = std::sync::Mutex::new(Vec::new());
/// The police found at the last look, the relationship groups of the others found (logged in the state report).
static TARGETS_FOUND: AtomicU32 = AtomicU32::new(0);
/// Characters found after the player or a guard (all looks), logged in the state report.
static ATTACKERS_FOUND: AtomicU32 = AtomicU32::new(0);
static OTHER_GROUPS: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
const HATED_RADIUS: f32 = 80.0;
/// The police's relationship group (joaat "COP": the group of the police that shot Jason, session
/// 2026-12-01_08-17-42_auto).
const COP_GROUP_HASH: u64 = 0xA49E_591C;
/// Whether the player's group (the bodyguards') hates the police: while the player is wanted (the guards fled the
/// police rather than fight it when nobody hurt the player, Jason invincible: session 2026-12-01_08-35-17_auto).
static GUARDS_HATE_COPS: AtomicBool = AtomicBool::new(false);
/// The law's relationship groups the guards fight while the player is wanted: COP, the agents' (0xAD7B8C13: the only
/// other group met around the player at 4 stars, agents shooting at him, session 2026-12-01_12-27-17), and the group of
/// whoever hurts the player (added as met).
static LAW_GROUPS: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
const AGENT_GROUP_HASH: u64 = 0xAD7B_8C13;
fn law_groups() -> Vec<u64> {
    let mut g = LAW_GROUPS.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_empty() {
        g.extend([COP_GROUP_HASH, AGENT_GROUP_HASH]);
    }
    g.clone()
}
/// The relationship levels: companions, neutral, hate.
#[allow(dead_code, reason = "kept: TASK_COMBAT_PED and the law's hate left, the guards fled under them")]
const RELATIONSHIP_NEUTRAL: u64 = 3;
const RELATIONSHIP_HATE: u64 = 5;
/// The bodyguards' state every GUARD_REPORT_MS (per guard: distance to the player, health, dead, armed, fleeing, in a
/// vehicle, fighting), logged when it changes number.
static GUARD_REPORT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static GUARD_REPORTS: AtomicU32 = AtomicU32::new(0);
/// Times the guards' hate of the police changed (logged in the state report).
static HATE_CHANGES: AtomicU32 = AtomicU32::new(0);
/// Times the guards were told to fight the hated around the player (logged in the state report).
static HATED_ORDERS: AtomicU32 = AtomicU32::new(0);
static GUARD_REPORT_AT: AtomicU64 = AtomicU64::new(0);
const GUARD_REPORT_MS: u64 = 5_000;
/// The player's relationship group (joaat "PLAYER", read on Jason in session 2026-11-30_20-22-19): the bodyguards' too.
const PLAYER_GROUP_HASH: u64 = 0x6F07_83F5;
/// Whether the player is kept from the damage of its own group while there are bodyguards (undone when they go).
static PLAYER_SHIELDED: AtomicBool = AtomicBool::new(false);
/// The player's character the guards were tied to (its entity's address) and that character's relationship group: the
/// game's own switch (Jason to Lucia) gives the player another character, outside the guards' group and ped group. The
/// player, 02/12 evening (session 2026-12-02_20-16-24_gardes-voiture4): after switching to Lucia, the guards fought a
/// gang beside her, then shot at her; they no longer got into her car on their own either. See [`guards_rejoin`].
static GUARDS_PLAYER: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static GUARDS_REJOINED: AtomicU32 = AtomicU32::new(0);
/// The bodyguards' own state: per guard, when it was last told to follow (ms) and since when it is getting into the
/// player's vehicle (ms; 0: not); the clock of the last look (every GUARDS_EVERY_MS) and until when they fight rather
/// than follow (ms).
static GUARD_STATE: std::sync::Mutex<Vec<((u64, u64), u64, u64)>> = std::sync::Mutex::new(Vec::new());
/// The pace each guard was last told to follow at (1 walk, 2 run, 3 sprint; 0 none yet) and whether the player was still.
static GUARD_PACE: std::sync::Mutex<Vec<((u64, u64), u8)>> = std::sync::Mutex::new(Vec::new());
/// The guards' weapon following the player's: drawn and put away (logged in the state report as `drawn`/`put_away`).
static WEAPONS_DRAWN: AtomicU32 = AtomicU32::new(0);
static WEAPONS_PUT_AWAY: AtomicU32 = AtomicU32::new(0);
/// The guards' places around the player (its right, its left, then behind on each side, then behind it), in the
/// player's frame (x to its right, y ahead), m: close beside it (the player, 01/12: "elle vient pile à côté de moi").
const GUARD_SPOTS: [(f32, f32); 5] = [(1.0, -0.3), (-1.0, -0.3), (1.3, -1.5), (-1.3, -1.5), (0.0, -2.0)];
static GUARDS_AT: AtomicU64 = AtomicU64::new(0);
const GUARDS_EVERY_MS: u64 = 500;
static FIGHT_UNTIL: AtomicU64 = AtomicU64::new(0);
/// The bodyguards: at most this many (the player's wish), how many now, and the clock of the last look at who hurt the
/// player (ms), every DEFEND_EVERY_MS.
const GUARDS_MAX: u32 = 5;
static GUARD_COUNT: AtomicU32 = AtomicU32::new(0);
static DEFEND_AT: AtomicU64 = AtomicU64::new(0);
const DEFEND_EVERY_MS: u64 = 250;
static DEFENDS: AtomicU32 = AtomicU32::new(0);
/// Damagers read on the player (any, the guards' own included), logged with the defences.
static DAMAGERS_SEEN: AtomicU32 = AtomicU32::new(0);
/// The last damager read: its handle, its entity's address, its relationship group and the verdict (0 attacked, 1 the
/// player, 2 a bodyguard, 3 of the bodyguards' group, 4 no entity), logged with the defences.
static LAST_DAMAGER: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
/// The bodyguards' relationship group as set and as read back on the last one set up (logged).
static GUARD_GROUP: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The finding of the last made character: tries so far (GET_CLOSEST_PED at a growing radius).
static GUARD_TRIES: AtomicU32 = AtomicU32::new(0);
/// The made characters found in the character pool (see [`bodyguard_setup`]).
static GUARD_FOUND_IN_POOL: AtomicU32 = AtomicU32::new(0);
/// The weapon each guard was given (ARME DES GARDES: the guard, the weaponspec, when to take it in hand, ms; 0 once
/// done), so that a weapon chosen after the guard was made reaches it once (see `guards_follow`), and how many so.
static GUARD_ARMS: Mutex<Vec<((u64, u64), u32, u64)>> = Mutex::new(Vec::new());
static GUARD_ARMED_LATER: AtomicU32 = AtomicU32::new(0);
/// Where the bodyguards were made: at a safe place, at the character's (the safe place too far), where asked (none).
static GUARD_PLACES: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static GUARDS_FULL: AtomicBool = AtomicBool::new(false);
/// GARDES DU CORPS: the creation waits until HAS_MODEL_LOADED says yes, then GUARD_LOADED_MS more, GUARD_LOAD_MS at most
/// (the player's session 2026-12-01_05-50-10: made 2 min after loading, during a heavy streaming catch-up, the title
/// crashed in the new character's processing at RVA 0x558F1EA, as in session 2026-11-30_20-22-19).
static GUARD_WAIT: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
const GUARD_LOADED_MS: u64 = 1_500;
/// The scripts seen at the natives' passes (their id, how often), and the one bodyguards are made in: the most frequent.
/// CREATE_PED leaves an object in the running script's memory; made in a rarely seen one, its type differed and the
/// title's walk of that memory read it at the wrong size (RVA 0x558F1EA; session 2026-12-01_06-42-42_auto, 5th of 5).
static SCRIPT_SEEN: [(AtomicU32, AtomicU32); 16] = [const { (AtomicU32::new(0), AtomicU32::new(0)) }; 16];
const SCRIPT_SEEN_ENOUGH: u32 = 64;
/// The last script lookup's steps (TLS slots, block 0, context, thread), logged when a bodyguard is given up.
static SCRIPT_PROBE: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// The id of the script running on this thread, from the title's own lookup (RVA 0x4F61F00: the thread's TLS block 0
/// +0x1478, its +8, there +0x348; 0: none). Called, not redone: the emulator rewrites the title's `gs:[0x58]` reads
/// (its first instruction is a call at run time), so a direct read gave the host's TLS (session 2026-12-01_07-00-04_auto).
fn current_script_id() -> u32 {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut tail = [0u8; 10];
    if image == 0 || !read(image + SCRIPT_ID_RVA + 9, &mut tail) || tail != SCRIPT_ID_TAIL {
        return 0;
    }
    let mut id = 0u32;
    // SAFETY: the title's own function, its bytes after the rewritten first instruction checked, called on its thread
    // with a 4-byte out place, as its natives call it.
    let lookup = unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u32)>(image + SCRIPT_ID_RVA) };
    lookup(&mut id);
    SCRIPT_PROBE[0].store(id as u64 | 1 << 63, Ordering::Relaxed);
    id
}
const SCRIPT_ID_RVA: usize = 0x04F6_1F00;
const SCRIPT_ID_TAIL: [u8; 10] = [0x48, 0x8B, 0x00, 0x48, 0x8B, 0x90, 0x78, 0x14, 0x00, 0x00];

/// This pass's script counted.
fn script_seen(id: u32) {
    if id == 0 {
        return;
    }
    for (s, n) in &SCRIPT_SEEN {
        if s.load(Ordering::Relaxed) == id {
            n.fetch_add(1, Ordering::Relaxed);
            return;
        }
    }
    for (s, n) in &SCRIPT_SEEN {
        if s.compare_exchange(0, id, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
            n.store(1, Ordering::Relaxed);
            return;
        }
    }
}

/// The most frequent script so far and how often it was seen.
fn script_usual() -> (u32, u32) {
    SCRIPT_SEEN.iter().map(|(s, n)| (s.load(Ordering::Relaxed), n.load(Ordering::Relaxed))).max_by_key(|&(_, n)| n).unwrap_or((0, 0))
}
const GUARD_LOAD_MS: u64 = 20_000;
/// The script the last bodyguard was made in and how often it had been seen (logged).
static GUARD_SCRIPT: AtomicU64 = AtomicU64::new(0);
/// TIR DE VEHICULES: a shot asked a vehicle (taken by the spawn queue), the spawn in flight is the gun's, its vehicle to
/// throw at the next pass, the last vehicle the VEHICLE SPAWNER made (its model), the clock of the last throw (ms).
static VGUN_SHOT: AtomicBool = AtomicBool::new(false);
static VGUN_PENDING: AtomicBool = AtomicBool::new(false);
static NATIVE_VGUN_THROW: AtomicBool = AtomicBool::new(false);
static LAST_SPAWN_MODEL: AtomicU64 = AtomicU64::new(0);
static VGUN_AT: AtomicU64 = AtomicU64::new(0);
const VGUN_EVERY_MS: u64 = 900;
/// TIR DE VEHICULES: since when the gun's vehicle is awaited in the title's last-vehicle slot (ms; 0: none). The vehicle
/// function only asks for the vehicle (RVA 0x7920B0, its callback 0x3011FA0): it is made later, floating above the
/// character, and its pool index then lands in the slot (the player, 30/11: a Sanchez up there, never thrown).
static VGUN_WAIT_SINCE: AtomicU64 = AtomicU64::new(0);
const VGUN_WAIT_MS: u64 = 5_000;
/// An entity's 16-byte script handle from its address (RVA 0x2A6520, kind 2, as GET_PLAYER_PED and the shape tests
/// make theirs), and an entity's address from a pool index (RVA 0x4DD0BD0, as the vehicle function reads the slot).
const HANDLE_OF_RVA: usize = 0x002A_6520;
const HANDLE_OF_BYTES: [u8; 9] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38];
const ENTITY_OF_HANDLE_RVA: usize = 0x0526_E340;
const ENTITY_OF_HANDLE_BYTES: [u8; 6] = [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8];
const ENTITY_OF_INDEX_RVA: usize = 0x04DD_0BD0;
const ENTITY_OF_INDEX_BYTES: [u8; 9] = [0x89, 0xC8, 0x25, 0xFF, 0xFF, 0x01, 0x00, 0x3D, 0xFF];

/// The script handle of the entity at `address` (None: the helper not this build's, or no handle).
fn handle_of(address: usize) -> Option<(u64, u64)> {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut b = [0u8; 9];
    if image == 0 || address < 0x1_0000 || !read(image + HANDLE_OF_RVA, &mut b) || b != HANDLE_OF_BYTES {
        return None;
    }
    #[repr(C, align(16))]
    struct Handle([u64; 2]);
    let mut h = Handle([0; 2]);
    // SAFETY: the title's own function checked by its first bytes, called on its thread as its natives call it (the
    // entity's address, a 16-byte out place, kind 2).
    let make = unsafe { std::mem::transmute::<usize, extern "C" fn(usize, *mut u64, u32)>(image + HANDLE_OF_RVA) };
    make(address, h.0.as_mut_ptr(), 2);
    (h.0 != [0, 0]).then_some((h.0[0], h.0[1]))
}

/// The address of the entity of a 16-byte script handle (0: none), as the natives' handlers find theirs (RVA 0x526E340).
fn entity_of_handle(h0: u64, h1: u64) -> usize {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut b = [0u8; 6];
    if image == 0 || h0 | h1 == 0 || !read(image + ENTITY_OF_HANDLE_RVA, &mut b) || b != ENTITY_OF_HANDLE_BYTES {
        return 0;
    }
    #[repr(C, align(16))]
    struct Handle([u64; 2]);
    let h = Handle([h0, h1]);
    // SAFETY: the title's own function checked by its first bytes, called on its thread as its natives call it.
    let of = unsafe { std::mem::transmute::<usize, extern "C" fn(*const u64) -> usize>(image + ENTITY_OF_HANDLE_RVA) };
    of(h.0.as_ptr())
}

/// The address of the entity of pool index `index` (0: none).
fn entity_of_index(index: u32) -> usize {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut b = [0u8; 9];
    if image == 0 || index & 0x1_FFFF == 0x1_FFFF || !read(image + ENTITY_OF_INDEX_RVA, &mut b) || b != ENTITY_OF_INDEX_BYTES {
        return 0;
    }
    // SAFETY: as above (a pool index, the entity's address back or 0).
    let of = unsafe { std::mem::transmute::<usize, extern "C" fn(u32) -> usize>(image + ENTITY_OF_INDEX_RVA) };
    of(index)
}
static VGUN_THROWS: AtomicU32 = AtomicU32::new(0);
/// GARDES DU CORPS: the model loaded for the next bodyguard (made at the next script pass; 0: none), those made (their
/// handles, the 8 bytes CREATE_PED answers with 0 after), all sent away, and what the last creation gave (logged).
static NATIVE_BODYGUARD: AtomicU64 = AtomicU64::new(0);
static GUARDS: std::sync::Mutex<Vec<(u64, u64)>> = std::sync::Mutex::new(Vec::new());
static NATIVE_GUARDS_AWAY: AtomicBool = AtomicBool::new(false);
/// RECRUTER asked (done at the next script pass).
static NATIVE_RECRUIT: AtomicBool = AtomicBool::new(false);
static GUARD_SEEN: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// The give of the last guard's weapon (its status, bit 63 when there was one), logged.
static GUARD_GIVEN: AtomicU64 = AtomicU64::new(0);
/// The 8 words at CREATE_PED's answer right after the creation (the study), and its address (0: none).
static GUARD_ANSWER_WORDS: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
/// CREATE_PED's objects cleared (see `bodyguard_make`).
static GUARD_ANSWER_CLEARED: AtomicU32 = AtomicU32::new(0);
/// Bodyguards given up: their model never said loaded in [`GUARD_LOAD_MS`].
static GUARD_NOT_LOADED: AtomicU32 = AtomicU32::new(0);
/// The last character made: its model, when (ms; 0: none), where (x and y bits, z bits); looked for and set up
/// [`GUARD_SETTLE_MS`] after.
static GUARD_MADE: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// 0.5 s, not 1.5: under fire the new characters ran off before (session 2026-12-01_12-44-23).
const GUARD_SETTLE_MS: u64 = 500;
/// A guard's weapon to equip: its handle, the weaponspec, when (ms; 0: none).
static GUARD_EQUIP: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const GUARD_EQUIP_MS: u64 = 4_000;
const N_PROBE: usize = 100;
const N_PROBE_RESULT: usize = 101;
/// BALLES EXPLOSIVES / INCENDIAIRES: the clock of the last shot made to explode (ms), at most one each SHOT_EVERY_MS.
static SHOT_AT: AtomicU64 = AtomicU64::new(0);
const SHOT_EVERY_MS: u64 = 120;
static SHOTS: AtomicU32 = AtomicU32::new(0);
/// SUPER SAUT: since when the last jump given its speed is in the air (ms; 0: none), and the passes it has been still.
static JUMP_SINCE: AtomicU64 = AtomicU64::new(0);
static JUMP_STILL: AtomicU32 = AtomicU32::new(0);
/// The fall of a super jump held at this speed (m/s): a fall of 35 m can kill the character in the title even
/// invincible (see the death guard); at 8 m/s it lands as from 3 m.
const JUMP_FALL_MAX: f32 = 8.0;
/// SUPER COURSE: the running speed per unit of its multiplier (m/s; Jason's sprint is about 7).
const RUN_SPEED_PER_UNIT: f32 = 3.5;
/// PUISSANCE: the vehicle whose top speed was raised, and by which multiplier (0: none).
static POWER_VEHICLE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static POWER_APPLIED: AtomicU32 = AtomicU32::new(0);
/// The explosions of the shots: a grenade's (as EXPLOSION DEVANT) and a fire's (type 3 in GTA V: to be seen here).
const EXPLOSION_GRENADE: u64 = 0;
const EXPLOSION_FIRE: u64 = 3;
/// PUISSANCE: its multiplier while it is on (0: off).
static POWER_LEVEL: AtomicU32 = AtomicU32::new(0);
/// RECHERCHE EFFACER: the wanted level capped at 0 until then (ms; 0: not), then back to 5 unless JAMAIS RECHERCHE.
static WANTED_HOLD_UNTIL: AtomicU64 = AtomicU64::new(0);
static NEVER_WANTED_ON: AtomicBool = AtomicBool::new(false);
static NO_RAGDOLL_ON: AtomicBool = AtomicBool::new(false);
/// What is held besides the features: PUISSANCE.
const F_POWER_HELD: u32 = 1 << 30;
/// SUPER SAUT: this jump already given its speed (until the character no longer jumps).
static JUMP_GIVEN: AtomicBool = AtomicBool::new(false);
/// SUPER SAUT: the jumps given their speed (logged as it grows).
static JUMPS: AtomicU32 = AtomicU32::new(0);
/// NO-CLIP: the clock of its last move (ms), for the distance of the next one.
static NOCLIP_AT: AtomicU64 = AtomicU64::new(0);
/// NO-CLIP's own position (x and y bits, then z bits; 0: to be read). GET_ENTITY_COORDS of the held character lags
/// behind SET_ENTITY_COORDS: moves made from it went one step in all (session 2026-11-30_15-49-42_auto: W held 2 s,
/// 0.7 m), so the position is carried here from the first read.
static NOCLIP_POS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// SUPER SAUT's height per unit of its multiplier (m: x5 about 35 m, the player's wish) and how much of the run is
/// kept forward; NO-CLIP's speed (m/s).
const JUMP_METRES_PER_UNIT: f32 = 7.0;
const JUMP_FORWARD: f32 = 1.5;
const NOCLIP_SPEED: f32 = 14.0;
/// The weather type in use before the menu's first change (0: the menu changed nothing), for METEO NORMALE.
static WEATHER_BEFORE: AtomicU32 = AtomicU32::new(0);
/// The position kept by ENREGISTRER LA POSITION (x and y as GET_ENTITY_COORDS gives them, z's bits; 0: none).
static SAVED_XY: AtomicU64 = AtomicU64::new(0);
static SAVED_Z: AtomicU64 = AtomicU64::new(0);
/// PLAYER_PED_ID, which the title's scripts call all the time: in its handler's first instruction, a script's
/// thread context is there (the item system's, PLAYER_ID's).
const PLAYER_PED_ID_RVA: usize = 0x0450_4480;
const PLAYER_PED_ID_CODE: u64 = 0x6471_F11F_F69D_8A77;
/// Each native's handler once checked (0: not this build's).
static NATIVE_AT: [AtomicUsize; NATIVES.len()] = [const { AtomicUsize::new(0) }; NATIVES.len()];
/// The functions to apply at the title's next pass, on and off (bits: `F_*`), the revival and the hour asked
/// (plus one), whether the streets are emptied at every pass, and the natives run so far.
static NATIVE_ON: AtomicU32 = AtomicU32::new(0);
static NATIVE_OFF: AtomicU32 = AtomicU32::new(0);
static NATIVE_REVIVE: AtomicBool = AtomicBool::new(false);
static NATIVE_HOUR: AtomicU32 = AtomicU32::new(0);
/// The weather type's hash asked for (`features::WEATHER_NORMAL`: the overrides cleared; 0: none).
static NATIVE_WEATHER: AtomicU32 = AtomicU32::new(0);
static EMPTY_STREETS: AtomicBool = AtomicBool::new(false);
static NATIVES_RUN: AtomicU32 = AtomicU32::new(0);
/// Passes that found no character for the player (a cutscene, a load).
static NO_PLAYER: AtomicU32 = AtomicU32::new(0);
/// Jobs that need a script's context left undone because the natives ran at the cheat processing.
static NO_SCRIPT: AtomicU32 = AtomicU32::new(0);
const F_INVINCIBLE: u32 = 1;
const F_WANTED: u32 = 1 << 1;
const F_INVISIBLE: u32 = 1 << 2;
const F_AMMO: u32 = 1 << 5;
const F_FREEZE: u32 = 1 << 6;
const F_NO_COLLISION: u32 = 1 << 7;
const F_VEHICLE_INVISIBLE: u32 = 1 << 8;
const F_STAMINA: u32 = 1 << 9;
const F_POLICE_IGNORE: u32 = 1 << 10;
const F_CLIP: u32 = 1 << 11;
const F_VEHICLE_GOD: u32 = 1 << 12;
const F_EVERYONE_IGNORE: u32 = 1 << 13;
const F_SLOWMO: u32 = 1 << 14;
const F_NO_RAGDOLL: u32 = 1 << 15;
const F_BREATH: u32 = 1 << 16;
const F_SUPER_RUN: u32 = 1 << 17;
const F_FOCUS: u32 = 1 << 18;
const F_WEATHER_FROZEN: u32 = 1 << 19;
const F_BULLETPROOF_TYRES: u32 = 1 << 20;
const F_NO_VISIBLE_DAMAGE: u32 = 1 << 21;
const F_SUPER_JUMP: u32 = 1 << 22;
const F_NOCLIP: u32 = 1 << 23;
const F_BOOM_SHOTS: u32 = 1 << 24;
const F_FIRE_SHOTS: u32 = 1 << 25;
const F_VEHICLE_GUN: u32 = 1 << 26;
const F_GOJO_SKIN: u32 = 1 << 27;
const F_GOJO_INFINITY: u32 = 1 << 28;
const F_GOJO_WATER: u32 = 1 << 29;
/// UN TIR, UN MORT in [`HELD_ON`] only (bit 3 is no `F_*`): the shots watched as for the explosive bullets.
const H_ONE_HIT: u32 = 1 << 3;
/// Kerosene's switches ported on 10/12 (bits `X_*`): what the menu has on (the menu's thread), what the title's thread
/// last applied, and when the half-second ones were last held (they are held again, as Kerosene does: the title resets
/// the cops' switch, a new vehicle has its own tank).
static EXTRA_ON: AtomicU32 = AtomicU32::new(0);
static EXTRA_DONE: AtomicU32 = AtomicU32::new(0);
static EXTRA_AT: AtomicU64 = AtomicU64::new(0);
const EXTRA_EVERY_MS: u64 = 500;
const X_AUTO_REPAIR: u32 = 1;
const X_FUEL: u32 = 1 << 1;
const X_FLEE: u32 = 1 << 2;
const X_NO_COPS: u32 = 1 << 3;
const X_FREEZE: u32 = 1 << 4;
const X_KEEP_CLEAR: u32 = 1 << 5;
const X_CROWDED: u32 = 1 << 6;
const X_WANTED_LOCK: u32 = 1 << 7;
const X_RIOT: u32 = 1 << 8;
/// TIR QUI EFFACE and TIR DE FORCE in [`HELD_ON`] (bits 4 and 31 are neither an `F_*` nor [`F_POWER_HELD`]).
const H_DELETE: u32 = 1 << 4;
const H_FORCE: u32 = 1 << 31;
/// RECHERCHE VERROUILLEE's level plus one (0: not read yet), ZONE NETTOYEE's and EMEUTE's last times, the rioters (let
/// go when off).
static WANTED_LOCKED: AtomicU32 = AtomicU32::new(0);
static CLEAR_AT: AtomicU64 = AtomicU64::new(0);
static RIOT_AT: AtomicU64 = AtomicU64::new(0);
static RIOTERS: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());
/// REVELER LA CARTE: the next point of the grid plus one (0: not under way), Kerosene's map hash and bounds (25 m apart).
static REVEAL_NEXT: AtomicU64 = AtomicU64::new(0);
const FOW_MAP: u64 = 0x3654_8962;
const REVEAL_X: (f32, f32) = (-10_500.0, 3_800.0);
const REVEAL_Y: (f32, f32) = (-8_700.0, 9_600.0);
const REVEAL_STEP: f32 = 25.0;
/// How long a pass may reveal (Kerosene: 4 ms a frame).
const REVEAL_BUDGET: Duration = Duration::from_millis(2);
/// Where the last teleport started (x and y packed; z's bits with bit 32 set), for RETOUR AVANT LA TELEPORTATION.
static BACK_XY: AtomicU64 = AtomicU64::new(0);
static BACK_Z: AtomicU64 = AtomicU64::new(0);
/// The vehicle whose tank was held full (its 16 bytes), to let it go when the switch is off or another is driven.
static FUEL_VEHICLE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Kills made by UN TIR, UN MORT (logged).
static ONE_HIT_KILLS: AtomicU32 = AtomicU32::new(0);
/// Entities deleted by TIR QUI EFFACE (logged with the kills).
static DELETED: AtomicU32 = AtomicU32::new(0);
/// SKIN GOJO on (the menu's thread writes it): our model drawn on the player's skeleton, the player hidden.
static GOJO_SKIN_ON: AtomicBool = AtomicBool::new(false);
/// INFINI GOJO, MARCHE SUR L'EAU on (04/12).
static GOJO_INFINITY_ON: AtomicBool = AtomicBool::new(false);
static GOJO_WATER_ON: AtomicBool = AtomicBool::new(false);
/// What the last vehicle actions left, read back for the log: bit 63 done; the lock status, door 0's angle ratio's
/// bits, tyre 0 burst.
static VEHICLE_SEEN: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// The world actions asked for (bits: `1 << WorldAction`), and the wanted level read back after the last change
/// (bit 63: done).
static NATIVE_WORLD: AtomicU32 = AtomicU32::new(0);
static WANTED_SEEN: AtomicU64 = AtomicU64::new(0);
/// What is on and held at every pass rather than once a second (the move rate is a frame's), when it was last
/// held, and the focus meter read back after the last fill (bits; logged).
static HELD_ON: AtomicU32 = AtomicU32::new(0);
static HELD_AT: AtomicU64 = AtomicU64::new(0);
static FOCUS_SEEN: AtomicU64 = AtomicU64::new(0);
/// How often what is held at every pass is held again (ms).
const HELD_EVERY_MS: u64 = 40;
/// The fun actions asked for (bits: `1 << FunAction`), the meteors left to fall (one per pass), and a seed for where.
static NATIVE_FUN: AtomicU64 = AtomicU64::new(0);
static METEORS_LEFT: AtomicU32 = AtomicU32::new(0);
static METEOR_SEED: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
/// When the next meteor may fall ([`waypoint_clock`] milliseconds): one every 150 ms, not one a pass (passes come
/// hundreds of times a second).
static METEOR_NEXT: AtomicU64 = AtomicU64::new(0);
/// The waypoint teleport: asked; then, while its area loads, the place (x, y and the waypoint's z) and the passes so
/// far (0: none under way); what came of it for the log (bit 63 done; 1 no waypoint, 2 put on the ground, 3 no ground
/// found: put 150 m up with the parachute) and where.
static NATIVE_WAYPOINT: AtomicBool = AtomicBool::new(false);
/// The ground probe test: asked, and what it found from 5 m and 50 m above the character (bit 63 done; then for each
/// a found flag in bit 32 and the height's bits).
static NATIVE_GROUND: AtomicBool = AtomicBool::new(false);
static GROUND_SEEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static WAYPOINT_AT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static WAYPOINT_PASSES: AtomicU32 = AtomicU32::new(0);
static WAYPOINT_SEEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// How long the waypoint's area may take to load before the character is let go 150 m up (the passes are no clock:
/// a script's PLAYER_PED_ID runs hundreds of times a second, 450 of them went by in 2.3 s in session
/// 2026-11-30_01-24-40_auto), and when the teleport began (milliseconds since [`waypoint_clock`]'s start).
const WAYPOINT_LOAD_MS: u64 = 15_000;
static WAYPOINT_SINCE: AtomicU64 = AtomicU64::new(0);
/// The heights the character is held at while the ground is looked for (Leonida is low: from 40 m up), the time at
/// the first (the area loading) and at each after, and the step under way with when it began.
const WAYPOINT_HEIGHTS: [f32; 7] = [40.0, 80.0, 120.0, 180.0, 260.0, 400.0, 600.0];
const WAYPOINT_FIRST_MS: u64 = 3_000;
const WAYPOINT_STEP_MS: u64 = 600;
static WAYPOINT_STEP: AtomicU32 = AtomicU32::new(0);
static WAYPOINT_STEP_AT: AtomicU64 = AtomicU64::new(0);
/// A teleport to a place asked for (x and y packed; z's bits with bit 63 set: asked), and the height the place
/// gives (its bits; NaN: none, the ground is looked for from 40 m up as for the waypoint).
static NATIVE_GOTO: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static WAYPOINT_HINT: AtomicU32 = AtomicU32::new(0x7FC0_0000);
/// The ground is trusted only after this much loading (an early probe answered before the collisions were there and
/// the character fell through: session 2026-11-30_01-58-48_auto); once put down, the character is watched this long
/// and put back if it falls more than [`SETTLE_FALL`] below; the height it was put at (bits; 0: not settling) and
/// until when.
const GROUND_TRUST_MS: u64 = 1_500;
const SETTLE_MS: u64 = 3_000;
const SETTLE_FALL: f32 = 8.0;
static SETTLE_AT: AtomicU32 = AtomicU32::new(0);
/// Falls through the ground caught by the watch, since the start (logged).
static SETTLE_FALLS: AtomicU32 = AtomicU32::new(0);
static SETTLE_UNTIL: AtomicU64 = AtomicU64::new(0);

/// A test's own time instead (0: none).
#[cfg(test)]
static CLOCK: AtomicU64 = AtomicU64::new(0);

/// Milliseconds since the first call (the waypoint teleport's clock).
fn waypoint_clock() -> u64 {
    #[cfg(test)]
    if CLOCK.load(Ordering::Relaxed) != 0 {
        return CLOCK.load(Ordering::Relaxed);
    }
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}
/// What is done once to the character: a weapon collection given and a weapon equipped (their hashes; 0: none),
/// the armour filled, a climb of 50 m.
static NATIVE_COLLECTION: AtomicU32 = AtomicU32::new(0);
static NATIVE_EQUIP: AtomicU32 = AtomicU32::new(0);
static NATIVE_ARMOUR: AtomicBool = AtomicBool::new(false);
static NATIVE_UP: AtomicBool = AtomicBool::new(false);
/// The outfit slot to make active (0: none), and what the last try saw: the persistent character's index, its active
/// slot and the character's outfit before and after (logged by the poll thread; 0: not yet).
static NATIVE_OUTFIT: AtomicU32 = AtomicU32::new(0);
static OUTFIT_SEEN: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// A weapon collection to give (its hash; 0: none: see [`GIVE_INNER_RVA`]), and a step of 5 m forward.
static NATIVE_GIVE: AtomicU32 = AtomicU32::new(0);
static NATIVE_FORWARD: AtomicBool = AtomicBool::new(false);
/// A weapon pickup to put 2 m in front of the character (its tag; 0: none), and what came of the last one (the
/// tag in the low half, bit 63 done; the pickup's handle).
static NATIVE_DROP: AtomicU32 = AtomicU32::new(0);
static DROP_SEEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// The weapon check: asked, and what it saw (the list's weapons held, bit i for entry i; the weapon in hand; a
/// done flag in bit 63 of the first word).
static NATIVE_CHECK: AtomicBool = AtomicBool::new(false);
static CHECK_SEEN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The test menu's native call: the handler (0: none asked), its slots with the character's and the vehicle's places
/// marked, how many, and what it gave (a done flag, the four words of its result, the handles used).
static CALL_AT: AtomicUsize = AtomicUsize::new(0);
static CALL_SLOTS: [AtomicU64; 12] = [const { AtomicU64::new(0) }; 12];
static CALL_KINDS: AtomicU32 = AtomicU32::new(0);
static CALL_COUNT: AtomicU32 = AtomicU32::new(0);
static CALL_DONE: AtomicBool = AtomicBool::new(false);
static CALL_RESULT: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// The test buffers the last call was given (a bit each).
static CALL_BUFFERS_USED: AtomicU32 = AtomicU32::new(0);
/// The vehicle actions asked for (bits: `1 << VehicleAction`), and the passes that found no vehicle.
static NATIVE_VEHICLE: AtomicU32 = AtomicU32::new(0);
static NO_VEHICLE_SEEN: AtomicU32 = AtomicU32::new(0);
/// The title's getter of a character's inventory by its entity number (+0x9C): its component's +0x18 (the
/// game's item count for cash reads it this way, RVA 0xB7C940), checked by its first bytes.
const INVENTORY_RVA: usize = 0x050A_B0D0;
const INVENTORY_BYTES: [u8; 16] = [0x48, 0x83, 0xEC, 0x28, 0xE8, 0x17, 0x00, 0x00, 0x00, 0x48, 0x85, 0xC0, 0x74, 0x09, 0x48, 0x8B];
/// The study: the getter to call at the next pass (0: none), and the inventory it gave (0: not yet).
static INVENTORY_ASK: AtomicUsize = AtomicUsize::new(0);
static INVENTORY_AT: AtomicUsize = AtomicUsize::new(0);
/// A function on is applied again every second (a new character after a death or a change has not got it).
const REAPPLY_EVERY: u64 = 125;

/// The title's give (what GIVE_LOADOUT_TO_PED and _GIVE_WEAPON_COLLECTION_TO_PED reach through RVA 0x19B0140) takes a
/// weapon collection (its sorted table at image+0xAA552A8, 569 in this build: RVA 0x11CF810 finds one) and asks a
/// gate first (RVA 0x4DD0A0): the inventory's owner, `inv+8` (its vtable's second function reads it), must not be a
/// story character's, class 0xC0 but for 1 and 6 to 8. Jason's is 0xC0000003: the title refuses every give to him
/// (session 2026-11-29_22-30-04_auto: nothing in many tries, the catalogues `story000:/data/itemdatabase/catalog_*_sp`
/// all loaded and ready). With 0xC0000001 there for the call (what the Americas menu does, putting the owner back
/// in its completion callback), the Duke 556 then the Kozlov KZ-59 came, a few seconds later (the give is
/// asynchronous; the gate is asked only in the call). The owner is put back right after the call. The inner give
/// (RVA 0x4DD290) is what the outer one calls with its fifth argument 1, which first takes back the last give of
/// the same kind (RVA 0x4DD6D0): with 0 the weapons add up (the Americas menu's weapon give); the kind is the one
/// the title passes itself (RVA 0x19B0126). Each function is checked by its first bytes; the title's lock of its
/// natives is taken around the call, as a native's handler does.
const GIVE_INNER_RVA: usize = 0x004D_D290;
const GIVE_INNER_BYTES: [u8; 16] = [0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x88];
const GIVE_GATE_RVA: usize = 0x004D_D0A0;
const GIVE_GATE_BYTES: [u8; 16] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x01, 0x48, 0x89, 0xCF, 0xFF, 0x50, 0x08, 0x89];
const COLLECTION_OF_RVA: usize = 0x011C_F810;
const COLLECTION_OF_BYTES: [u8; 16] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x85, 0xC9, 0x74, 0x53, 0x48, 0x8D, 0x74, 0x24, 0x20, 0x89];
const LOCK_ENTER_RVA: usize = 0x0000_4B40;
const LOCK_ENTER_BYTES: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28];
const LOCK_LEAVE_RVA: usize = 0x04D9_DAB0;
const LOCK_LEAVE_BYTES: [u8; 8] = [0x48, 0x8B, 0x01, 0xFF, 0x49, 0x10, 0x75, 0x2A];
/// Outfits by the title's own functions (sessions 2026-11-30_02-56-59 and 03-10-31_auto, read statically): an outfit
/// collection by its handle (pool at image+0x78A34D8, 0x80 bytes an entry; its elements {item, variant} at +0x48;
/// +0x7B prepared, +0x7C its assets asked, +0x7D its load registered), under the outfits' lock (image+0x7895AB8). The
/// title puts an outfit on a character (RVA 0x27992C0) by preparing it (RVA 0x1AAB2B0, only when nothing is asked
/// yet), asking its load (RVA 0x27993D0: the assets, then the load registered with two callbacks), and when loaded
/// (its callback, RVA 0x2799250) putting it on (RVA 0x27782F0, two empty callbacks: the title's own call) and
/// releasing the request (RVA 0x27724C0). Here the same with empty callbacks and a short wait in place of the load
/// callback. The entity of a 16-byte handle: RVA 0x526E340. The native 0xCB938A84ADA7AA53 (misnamed
/// _ADD_INVENTORY_ITEM_TO_PED) ties the request to a script's resources (TLS+0x1478, its fourth argument an index):
/// with 0 the title crashed (session 2026-11-30_02-44-06_auto); not used. The asset request alone (RVA 0x27743B0)
/// left +0x7D at 0 and, cleaned up by the title, emptied the outfit (session 03-10-31): not used.
const OUTFIT_ENTRY_RVA: usize = 0x0277_2490;
const OUTFIT_ENTRY_BYTES: [u8; 5] = [0x0F, 0xB7, 0xC1, 0x3B, 0x05];
const OUTFIT_PREPARE_RVA: usize = 0x01AA_B2B0;
const OUTFIT_PREPARE_BYTES: [u8; 12] = [0x56, 0x48, 0x83, 0xEC, 0x30, 0x89, 0xCE, 0x48, 0x8D, 0x0D, 0xFA, 0xA7];
const OUTFIT_LOAD_RVA: usize = 0x0279_93D0;
const OUTFIT_LOAD_BYTES: [u8; 12] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x98, 0x00, 0x00, 0x00];
const OUTFIT_APPLY_RVA: usize = 0x0277_82F0;
const OUTFIT_APPLY_BYTES: [u8; 12] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x80, 0x00, 0x00];
const OUTFIT_RELEASE_RVA: usize = 0x0277_24C0;
const OUTFIT_RELEASE_BYTES: [u8; 12] = [0x56, 0x48, 0x83, 0xEC, 0x30, 0x89, 0xCE, 0x48, 0x8D, 0x0D, 0xEA, 0x35];
const ENTITY_OF_RVA: usize = 0x0526_E340;
const ENTITY_OF_BYTES: [u8; 6] = [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8];
const OUTFIT_LOCK_RVA: usize = 0x0789_5AB8;
/// A new empty outfit (RVA 0x1AD8D40: what _REQUEST_OUTFIT_COLLECTION calls, no script resource: a free entry,
/// its generation up), and an element added to one (RVA 0x3EB9560: what native 0x702229C7017811F7 calls).
const OUTFIT_CREATE_RVA: usize = 0x01AD_8D40;
const OUTFIT_CREATE_BYTES: [u8; 10] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE];
const OUTFIT_ADD_RVA: usize = 0x03EB_9560;
const OUTFIT_ADD_BYTES: [u8; 12] = [0x48, 0x83, 0xEC, 0x28, 0x41, 0x89, 0xC8, 0x31, 0xC0, 0x66, 0x41, 0x83];
/// A persistent character's base elements added to an outfit (RVA 0x2774420, the title's outfit creation calls it:
/// for `player_jason` 0x7D49E472 and 0x76978833): without them the player saw the clothes and no body (30/11).
const OUTFIT_BASE_RVA: usize = 0x0277_4420;
const OUTFIT_BASE_BYTES: [u8; 12] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x89, 0xCE, 0x81, 0xFA, 0x9F, 0x81];
/// Jason's persistent character key (`player_jason`), the kind the title's scripts create outfits with, how long
/// after a put-on its temporary outfit is released (ms; the title releases its own in its load callback).
const JASON_KEY: u64 = 0x072B_3FF4;
/// Lucia's (`player_lucia`), the other key the base elements' function knows (RVA 0x2774420: `cmp edx, 0xD058819F`).
const LUCIA_KEY: u64 = 0xD058_819F;
const OUTFIT_KIND: u8 = 6;
const LOOK_RELEASE_MS: u64 = 30_000;
/// A look asked (bit 63; the garment to wear in the low word, 0: Jason's own outfit back), what the character shows
/// (its outfit elements {item, variant}, sorted by item), the temporary outfit put on and when it is released, and
/// what came of the last look (step | bit 63, Jason's outfit handle, the elements, the temporary outfit).
static NATIVE_LOOK: AtomicU64 = AtomicU64::new(0);
/// Per character (0 Jason, 1 Lucia: bit 59 of the job), and whom the last look's put-on is for (their handle).
static LOOK_NOW: [std::sync::Mutex<Vec<u64>>; 2] = [const { std::sync::Mutex::new(Vec::new()) }; 2];
static LOOK_TARGET: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Jason's body layer as the character wore it before the first look (an outfit of the pool in use holding his base
/// element 0x7D49E472, the biggest: 39 elements, his hair among them, variant 0x339EBDBA on the base element). His
/// garments alone, even with the base elements the title adds (RVA 0x2774420), showed the clothes and no body
/// (the player, 30/11; session 2026-11-30_09-11-25_auto).
/// Lucia's the same way: the outfit holding one of her base elements (the function at RVA 0x2774420 adds 0x5BA5864B,
/// 0x1058A252 and 0xC4A50FF5 for `player_lucia`, 0x7D49E472 and 0x76978833 for Jason).
static LOOK_BODY: [std::sync::Mutex<Vec<u64>>; 2] = [const { std::sync::Mutex::new(Vec::new()) }; 2];
const JASON_BASE_ITEM: u32 = 0x7D49_E472;
const LUCIA_BASE_ITEMS: [u32; 3] = [0x5BA5_864B, 0x1058_A252, 0xC4A5_0FF5];
/// The outfit pool (see [`OUTFIT_ENTRY_RVA`]) and its entry count.
const OUTFIT_POOL_RVA: usize = 0x078A_34D8;
const OUTFIT_COUNT_RVA: usize = 0x078A_34D4;
static LOOK_TEMP: AtomicU32 = AtomicU32::new(0);
/// MES TENUES: the kept outfit's elements for the look job of bit 60.
static LOOK_SET: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
static LOOK_RELEASE_AT: AtomicU64 = AtomicU64::new(0);
static LOOK_SEEN: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// Not before when the put-on starts (ms): a temporary outfit made and filled in one pass then prepared and loaded
/// at once was given back by the title before its put-on (session 2026-11-30_08-15-34_auto); by hand, seconds
/// apart, it was put on.
static OUTFIT_NOT_BEFORE: AtomicU64 = AtomicU64::new(0);
const LOOK_START_MS: u64 = 150;
/// How long after its load is asked an outfit is put on (ms; the title waits for its load callback).
const OUTFIT_SETTLE_MS: u64 = 600;
/// The outfit places once checked (0: not this build's): the entry lookup, the preparation, the load, the put-on,
/// the release, the entity lookup, the lock, the creation, the element add, the character's base elements.
static OUTFIT_AT: [AtomicUsize; 10] = [const { AtomicUsize::new(0) }; 10];
/// The outfit to put on (its handle; 0: none), since when its load is asked (ms; 0: not yet) and what the
/// preparation and the load said (bits 0 and 1), and what came of it (`PUT_ON_SEEN`): step and handle (bit 63 when
/// set), the put-on's result, the three state bytes before.
static NATIVE_OUTFIT_APPLY: AtomicU32 = AtomicU32::new(0);
static OUTFIT_SINCE: AtomicU64 = AtomicU64::new(0);
static OUTFIT_ASKED: AtomicU64 = AtomicU64::new(0);
static OUTFIT_BYTES: AtomicU64 = AtomicU64::new(0);
static PUT_ON_SEEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The lock the natives' handlers take, the inventory class's vtable, the title's failed-request code.
const NATIVE_LOCK_RVA: usize = 0x0AAD_44E0;
const INVENTORY_VTABLE_RVA: usize = 0x0639_3B60;
const GIVE_FAILED_RVA: usize = 0x0AB3_CD80;
/// The give kind the title passes itself, and the owner the gate lets through.
const GIVE_KIND: u32 = 0x0665_32DD;
const OPEN_OWNER: u32 = 0xC000_0001;
/// The give's places once checked (0: not this build's): the inner give, the gate, the collection lookup, the lock's
/// enter and leave, the inventory getter, the lock, the vtable, the failed code.
static GIVE_AT: [AtomicUsize; 9] = [const { AtomicUsize::new(0) }; 9];
/// What the last give saw, for the poll thread's log: the collection (bit 63: done), the owner found, whether it
/// was opened, the request's status, the failed code, the collection's entries, how (bit 0: adding).
static GIVE_SEEN: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
/// Passes of the poll thread between two gives of a queue (every weapon at once): about 0.2 s.
const GIVE_EVERY: u64 = 25;

/// A native's call as the title's handlers read it: the argument slots, the result's, the count of argument slots.
#[repr(C)]
struct NativeCall {
    args: *mut u64,
    result: *mut u64,
    count: u32,
    zero: u32,
}

/// A vehicle asked for: a cheat's, or a catalogue model by its hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spawn {
    Cheat(u8),
    Model(u64),
    /// The player's character model: loaded as a vehicle's, then SET_PLAYER_MODEL queued.
    PlayerModel(u64),
    /// A bodyguard: its model loaded as a vehicle's, then made at the next script pass (unused: REQUEST_MODEL now).
    #[allow(dead_code, reason = "kept for the study: the bodyguard's model is asked for by REQUEST_MODEL now")]
    Bodyguard(u64),
    /// One of the title's cheats that makes no vehicle: run at once, nothing to look at after.
    Plain(u8),
    /// TIR DE VEHICULES: a vehicle made as the spawner makes them, then thrown at the next pass.
    GunCar,
}

impl Spawn {
    fn label(self) -> String {
        match self {
            Spawn::Cheat(n) => format!("CHEAT {n}"),
            Spawn::Model(h) => format!("MODEL {:08X}", h >> 32),
            Spawn::PlayerModel(h) => format!("PERSONNAGE {:08X}", h >> 32),
            Spawn::Bodyguard(h) => format!("GARDE {}", larp_modmenu::peds::name_of(h)),
            Spawn::Plain(n) => format!("CHEAT {n}"),
            Spawn::GunCar => "VEHICLE GUN".to_owned(),
        }
    }
}
/// The two words at `A-64` of the playable characters' structures (others: 1 1, maximum 20).
const PLAYABLE: (u32, u32) = (5, 3);
static REGISTERS_SET: AtomicU32 = AtomicU32::new(0);
static REGISTERS_MISSED: AtomicU32 = AtomicU32::new(0);

/// The instructions that wrote a watched health: where (RIP, after the write), how often, how often lower,
/// and the last value before and after (f32 bits). Filled by the handler without a lock.
const SITES: usize = 32;
static SITE_RIP: [AtomicUsize; SITES] = [const { AtomicUsize::new(0) }; SITES];
static SITE_HITS: [AtomicU32; SITES] = [const { AtomicU32::new(0) }; SITES];
static SITE_LOWER: [AtomicU32; SITES] = [const { AtomicU32::new(0) }; SITES];
static SITE_BEFORE: [AtomicU32; SITES] = [const { AtomicU32::new(0) }; SITES];
static SITE_AFTER: [AtomicU32; SITES] = [const { AtomicU32::new(0) }; SITES];
static SITES_FULL: AtomicU32 = AtomicU32::new(0);

/// The two image pointers a health's structure holds in this launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tags {
    first: u64,
    second: u64,
}

impl Tags {
    fn of(image: usize) -> Tags {
        Tags { first: (image + FIRST_RVA) as u64, second: (image + SECOND_RVA) as u64 }
    }
}

/// The adapter's state, kept by the input poll's thread.
struct Game {
    image: usize,
    image_size: usize,
    tags: Tags,
    /// The healths held (the playable characters'), at most [`SLOTS`].
    targets: Vec<usize>,
    /// More places than slots: the health each had at the last tick (the first one that loses health is the
    /// player's).
    candidates: Vec<(usize, f32)>,
    searching: Option<std::thread::JoinHandle<Vec<usize>>>,
    searched: Option<Instant>,
    fill: bool,
    ticks: u64,
    /// Threads with the breakpoints set, and the addresses they watch.
    armed: Vec<u32>,
    armed_at: Watch,
    reported: u32,
    /// Per site, the count of lowering writes last logged (`u32::MAX`: never logged).
    logged: [u32; SITES],
    status: String,
    /// Whether the cheat table, reader and vehicle function are this build's (checked once).
    cheats_known: Option<bool>,
    /// Threads with the execution breakpoint set; the cheat waited for, since when, and the runs seen then.
    hooked: Vec<u32>,
    hook_what: Spawn,
    hook_since: Option<Instant>,
    runs_seen: u32,
    /// Runs of the cheat so far, the title's last-vehicle slot before the last run, and when to look at it.
    tries: u8,
    slot_before: u32,
    check_at: Option<Instant>,
    /// The running game's vehicle catalogue (read once, on a thread of its own), and a vehicle waiting for it.
    /// The vehicle list being read (catalogue and names), and whether the menu has it.
    naming: Option<std::thread::JoinHandle<Vec<larp_modmenu::Vehicle>>>,
    named: bool,
    /// The character models being read, and whether the menu has them.
    ped_naming: Option<std::thread::JoinHandle<Vec<larp_modmenu::peds::Ped>>>,
    peds_named: bool,
    peds_asked: bool,
    /// The name of the vehicle asked for, for what is said of it.
    hook_label: String,
    /// Whether the death decision is this build's (checked once), and the threads with its breakpoint set.
    death_known: Option<bool>,
    death_hooked: Vec<u32>,
    death_armed: bool,
    /// Whether the cheat processing's breakpoint is held for a top-up.
    heal_hooked: bool,
    /// Threads with the study's read watch set, and the reads already logged.
    watching: Vec<u32>,
    reads_logged: u32,
    /// Whether the natives were checked (and how many are this build's), the functions applied on, whether the
    /// cheat processing's breakpoint is held for them, and the runs last logged.
    natives_known: Option<usize>,
    natives_applied: u32,
    /// UN TIR, UN MORT's kills last logged.
    kills_seen: u32,
    natives_hooked: bool,
    /// SUPER SAUT's jumps already logged.
    jumps_seen: u32,
    /// The shots made to explode, already logged.
    shots_seen: u32,
    throws_seen: u32,
    defends_seen: u32,
    guard_reports_seen: u32,
    damagers_seen: u32,
    natives_logged: u32,
}

static GAME: Mutex<Option<Game>> = Mutex::new(None);

/// One look from the input poll (every 8 ms): nothing at all while no player function is on.
pub(crate) fn tick() {
    if !larp_modmenu::enabled() {
        return;
    }
    // The test menu's commands, every half second (`LARP_MOD_MENU_COMMANDS`; absent, nothing read).
    static POLLS: AtomicU32 = AtomicU32::new(0);
    if POLLS.fetch_add(1, Ordering::Relaxed) % 64 == 0 {
        larp_modmenu::poll_commands();
    }
    let infinite = larp_modmenu::infinite_health();
    let god = larp_modmenu::god_mode();
    let fill = larp_modmenu::take_fill_health();
    let spawn = larp_modmenu::take_spawn()
        .map(|n| (Spawn::Cheat(n), String::new()))
        .or_else(|| larp_modmenu::features::take_player_model().and_then(|m| if m == larp_modmenu::peds::JASON_MODEL { SWAP_BACK.store(true, Ordering::Relaxed); None } else { Some((Spawn::PlayerModel(m), format!("PERSONNAGE {:08X}", m >> 32))) }))
        .or_else(|| larp_modmenu::take_spawn_model().map(|(h, name)| (Spawn::Model(h), name)))
        .or_else(|| larp_modmenu::take_game_cheat().map(|n| (Spawn::Plain(n), format!("GAME CHEAT {n}"))))
        .or_else(|| (STAGE.load(Ordering::Relaxed) == IDLE && VGUN_SHOT.swap(false, Ordering::Relaxed)).then(|| (Spawn::GunCar, String::new())));
    let asked = larp_modmenu::catalogue::asked();
    let peds_asked = larp_modmenu::peds::asked();
    let watch = larp_modmenu::take_watch_read();
    let natives = larp_modmenu::features::wanted();
    let mut slot = GAME.lock().unwrap_or_else(|e| e.into_inner());
    let wanted = infinite || god || fill;
    if !wanted
        && !natives
        && spawn.is_none()
        && !asked
        && !peds_asked
        && watch.is_none()
        && slot.as_ref().is_none_or(|g| g.armed.is_empty() && g.searching.is_none() && !g.fill && g.hook_since.is_none() && g.check_at.is_none() && g.naming.is_none() && g.ped_naming.is_none() && !g.heal_hooked && g.watching.is_empty() && !g.natives_hooked && g.natives_applied == 0)
        // Never idle while a bodyguard is asked for, being made or there (sessions 2026-12-02_06-19-29 and
        // 08-07-07_lucia-duo: the pass that took the request back for its model's loading raced this check, the tick went
        // idle for good, the request never ran again and the guard made stood unknown to us).
        && NATIVE_BODYGUARD.load(Ordering::Relaxed) == 0
        && GUARD_MADE[1].load(Ordering::Relaxed) == 0
        && GUARD_COUNT.load(Ordering::Relaxed) == 0
        && !SWAP_BACK.load(Ordering::Relaxed)
    {
        return;
    }
    if slot.is_none() {
        let Some(image) = crate::runtime::main_image() else { return };
        *slot = Some(Game::new(image));
    }
    let Some(g) = slot.as_mut() else { return };
    g.fill |= fill;
    g.ticks += 1;
    g.watch_step(watch);
    g.peds_asked |= peds_asked;
    g.catalogue_step(asked);
    g.spawn_step(spawn);
    g.step(infinite, god, wanted);
    g.natives_step(god);
}

impl Game {
    fn new(image: usize) -> Game {
        let mut code = [0u8; WRITE_BYTES.len()];
        let at = image + WRITE_RVA;
        let known = read(at - code.len(), &mut code) && code == WRITE_BYTES;
        KNOWN_WRITE.store(if known { at } else { 0 }, Ordering::Relaxed);
        let registers = std::env::var_os("LARP_MOD_GOD_REGISTERS").is_some_and(|v| v == "1");
        SET_REGISTERS.store(registers, Ordering::Relaxed);
        let size = image_size(image);
        IMAGE.0.store(image, Ordering::Relaxed);
        IMAGE.1.store(image + size, Ordering::Relaxed);
        tracing::info!(
            known,
            code = hex(&code),
            registers,
            "mod menu: the health's writing instruction (RVA 0x8dc4e3): callers noted; register copy set only with LARP_MOD_GOD_REGISTERS=1"
        );
        Game {
            image,
            image_size: size,
            tags: Tags::of(image),
            targets: Vec::new(),
            candidates: Vec::new(),
            searching: None,
            searched: None,
            fill: false,
            ticks: 0,
            armed: Vec::new(),
            armed_at: NONE,
            reported: 0,
            logged: [u32::MAX; SITES],
            status: String::new(),
            cheats_known: None,
            hooked: Vec::new(),
            hook_what: Spawn::Cheat(0),
            hook_since: None,
            runs_seen: 0,
            tries: 0,
            slot_before: NO_VEHICLE,
            check_at: None,
            naming: None,
            named: false,
            ped_naming: None,
            peds_named: false,
            peds_asked: false,
            hook_label: String::new(),
            death_known: None,
            heal_hooked: false,
            watching: Vec::new(),
            reads_logged: 0,
            natives_known: None,
            natives_applied: 0,
            kills_seen: 0,
            natives_hooked: false,
            jumps_seen: 0,
            shots_seen: 0,
            throws_seen: 0,
            defends_seen: 0,
            guard_reports_seen: 0,
            damagers_seen: 0,
            natives_logged: 0,
            death_hooked: Vec::new(),
            death_armed: false,
        }
    }

    /// The study's read watch: set on every thread (new ones every half second), its reads logged as they come.
    fn watch_step(&mut self, watch: Option<(u64, bool)>) {
        if let Some((at, writes)) = watch {
            if self.death_armed {
                tracing::warn!("mod menu: read watch refused, slot 3 holds the death guard");
            } else {
                install();
                ARMED_EVER.store(true, Ordering::Relaxed);
                WATCH_WRITES.store(writes, Ordering::Relaxed);
                READ_WATCH.store(at as usize, Ordering::Relaxed);
                self.watching.clear();
                tracing::info!(at = format_args!("{at:#x}"), writes, "mod menu: read watch on");
            }
        }
        let at = READ_WATCH.load(Ordering::Relaxed);
        if at == 0 {
            return;
        }
        if self.watching.is_empty() || self.ticks % ARM_EVERY == 0 {
            let threads = threads();
            self.watching.retain(|id| threads.contains(id));
            for id in threads {
                if !self.watching.contains(&id) && set_read_watch(id, at) {
                    self.watching.push(id);
                }
            }
        }
        let image = self.image;
        for i in self.reads_logged as usize..READS {
            let rip = READ_RIP[i].load(Ordering::Relaxed);
            if rip == 0 {
                break;
            }
            let stack: Vec<String> = READ_STACK[i]
                .iter()
                .map(|w| w.load(Ordering::Relaxed))
                .filter(|&w| w != 0)
                .map(|w| format!("{:#x}", w.wrapping_sub(image)))
                .collect();
            tracing::info!(
                rva = format_args!("{:#x}", rip.wrapping_sub(image)),
                hits = READ_HITS[i].load(Ordering::Relaxed),
                stack = stack.join(" "),
                "mod menu: a read of the watched address"
            );
            self.reads_logged = i as u32 + 1;
        }
    }

    /// The menu asked for the vehicle list (its spawner page opened): the catalogue and the names read once, on a
    /// thread of their own, then handed to the menu.
    fn catalogue_step(&mut self, asked: bool) {
        if asked && self.naming.is_none() && !self.named {
            // The layout is trusted only if the title's model lookup is this build's.
            if self.cheat_function(15).is_none() {
                larp_modmenu::set_spawn_status("GAME CATALOGUE : NOT FOUND (OTHER VERSION ?)");
                return;
            }
            let image = self.image;
            larp_modmenu::set_spawn_status("VEHICLES : READING THE NAMES...");
            self.naming = std::thread::Builder::new()
                .name("darner-modgame-catalogue".into())
                .spawn(move || name_vehicles(image))
                .ok();
        }
        if self.peds_asked && self.ped_naming.is_none() && !self.peds_named && self.cheat_function(15).is_some() {
            let image = self.image;
            self.ped_naming = std::thread::Builder::new().name("darner-modgame-peds".into()).spawn(move || name_peds(image)).ok();
            self.peds_asked = false;
        }
        if self.ped_naming.as_ref().is_some_and(|n| n.is_finished()) {
            let list = self.ped_naming.take().and_then(|n| n.join().ok()).unwrap_or_default();
            self.peds_named = !list.is_empty();
            larp_modmenu::peds::set_peds(list);
        }
        if self.naming.as_ref().is_some_and(|n| n.is_finished()) {
            let list = self.naming.take().and_then(|n| n.join().ok()).unwrap_or_default();
            self.named = !list.is_empty();
            larp_modmenu::set_spawn_status(&format!("VEHICLES : {} IN THE MENU", list.len()));
            larp_modmenu::catalogue::set_vehicles(list);
        }
    }

    /// A vehicle asked for: its model loaded and its cheat (or the vehicle function) run at the title's passes;
    /// then the breakpoint taken away and the title's last-vehicle slot looked at.
    fn spawn_step(&mut self, spawn: Option<(Spawn, String)>) {
        if let Some((what, label)) = spawn {
            self.hook_label = label;
            self.tries = 0;
            self.check_at = None;
            if !self.try_spawn(what) {
                larp_modmenu::set_spawn_status("GAME CHEATS : NOT FOUND (OTHER VERSION ?)");
            }
        }
        let what = self.hook_what;
        let label = if self.hook_label.is_empty() { what.label() } else { self.hook_label.clone() };
        if let Some(at) = self.check_at
            && Instant::now() >= at
        {
            self.check_at = None;
            let slot = self.last_vehicle();
            if slot & NO_VEHICLE != NO_VEHICLE && slot != self.slot_before {
                tracing::info!(what = %label, tries = self.tries, handle = format_args!("{slot:#x}"), "mod menu: vehicle created");
                larp_modmenu::set_spawn_status(&format!("{label} : VEHICLE CREATED"));
            } else if self.tries < SPAWN_TRIES {
                larp_modmenu::set_spawn_status(&format!("{label} : TRYING AGAIN ({})", self.tries + 1));
                self.try_spawn(what);
            } else {
                tracing::info!(what = %label, tries = self.tries, "mod menu: nothing created");
                larp_modmenu::set_spawn_status(&format!("{label} : NOT CREATED"));
            }
        }
        let Some(since) = self.hook_since else { return };
        let stage = STAGE.load(Ordering::Acquire);
        if stage == UNKNOWN_MODEL || stage == NOT_LOADED {
            tracing::warn!(what = %label, stage, passes = LOAD_SEEN.load(Ordering::Relaxed), "mod menu: the model was not loaded");
            larp_modmenu::set_spawn_status(&format!(
                "{label} : {}",
                if stage == UNKNOWN_MODEL { "MODEL UNKNOWN TO THE GAME" } else { "MODEL NOT LOADED (40 S)" }
            ));
            STAGE.store(IDLE, Ordering::Relaxed);
            PENDING_CHEAT.store(0, Ordering::Relaxed);
            PENDING_ARG.store(0, Ordering::Relaxed);
            self.hook_since = None;
            self.release_hook();
            return;
        }
        if stage == LOADING && self.ticks % 32 == 0 {
            larp_modmenu::set_spawn_status(&format!("{label} : LOADING THE MODEL"));
        }
        if CHEATS_RUN.load(Ordering::Relaxed) != self.runs_seen {
            STAGE.store(IDLE, Ordering::Relaxed);
            tracing::info!(what = %label, try_ = self.tries, ms = since.elapsed().as_millis() as u64, "mod menu: run by the title's thread");
            larp_modmenu::set_spawn_status(&format!("{label} : STARTED BY THE GAME"));
            self.hook_since = None;
            if VGUN_PENDING.swap(false, Ordering::Relaxed) {
                NATIVE_VGUN_THROW.store(true, Ordering::Relaxed);
            } else if matches!(what, Spawn::Bodyguard(_)) {
                tracing::info!(what = %label, "mod menu: bodyguard's model loaded, made at the next script pass");
                larp_modmenu::set_spawn_status(&format!("{label} : ARRIVED"));
            } else if matches!(what, Spawn::PlayerModel(_)) {
                tracing::info!(what = %label, "mod menu: player model change queued");
                larp_modmenu::set_spawn_status(&format!("{label} : MODEL ASKED OF THE GAME"));
            } else if !matches!(what, Spawn::Plain(_)) {
                self.check_at = Some(Instant::now() + SPAWN_CHECK);
            }
            self.release_hook();
        } else if (stage == ASK || matches!(what, Spawn::Plain(_))) && since.elapsed() >= HOOK_WAIT {
            // Only a request the title never took is dropped here (one taken is released on its thread).
            let _ = STAGE.compare_exchange(ASK, IDLE, Ordering::AcqRel, Ordering::Relaxed);
            PENDING_CHEAT.store(0, Ordering::Relaxed);
            PENDING_ARG.store(0, Ordering::Relaxed);
            tracing::warn!(what = %label, "mod menu: the title did not pass through its cheat processing in 5 s");
            larp_modmenu::set_spawn_status(&format!("{label} : NOT STARTED (5 S)"));
            self.hook_since = None;
            self.release_hook();
        } else if self.ticks % ARM_EVERY == 0 {
            self.hook_now();
        }
    }

    /// A vehicle waiting for the title's next pass (false: not this build's cheats or vehicle function): a
    /// cheat's own function, or the vehicle function with the model's hash.
    fn try_spawn(&mut self, what: Spawn) -> bool {
        let (function, argument, model) = match what {
            Spawn::Cheat(n) => {
                let Some(f) = self.cheat_function(n) else { return false };
                let Some(model) = self.model_of(n) else { return false };
                (f, 0, model)
            }
            Spawn::Plain(n) => {
                let image = self.image;
                let Some(&(_, rva)) = PLAIN_CHEATS.iter().find(|c| c.0 == n) else { return false };
                if self.cheat_function(15).is_none() || table_entry(image, n) != Some(image + rva) {
                    return false;
                }
                (image + rva, 0, 0)
            }
            Spawn::PlayerModel(model) => {
                // Our own function, run where the vehicle function would be, its model loaded.
                if self.cheat_function(15).is_none() {
                    return false;
                }
                MODEL_KEEP.store(true, Ordering::Relaxed);
                (player_model_now as *const () as usize, model, model)
            }
            Spawn::Bodyguard(model) => {
                if self.cheat_function(15).is_none() {
                    return false;
                }
                MODEL_KEEP.store(true, Ordering::Relaxed);
                (bodyguard_loaded as *const () as usize, model, model)
            }
            Spawn::Model(hash) => {
                // The vehicle function is checked with the cheats.
                if self.cheat_function(15).is_none() {
                    return false;
                }
                LAST_SPAWN_MODEL.store(hash, Ordering::Relaxed);
                (self.image + SPAWN_RVA, hash, hash)
            }
            Spawn::GunCar => {
                if self.cheat_function(15).is_none() {
                    return false;
                }
                let hash = match LAST_SPAWN_MODEL.load(Ordering::Relaxed) {
                    0 => match self.model_of(15) {
                        Some(h) => h,
                        None => return false,
                    },
                    h => h,
                };
                VGUN_PENDING.store(true, Ordering::Relaxed);
                (self.image + SPAWN_RVA, hash, hash)
            }
        };
        self.slot_before = self.last_vehicle();
        self.tries += 1;
        PENDING_ARG.store(argument as usize, Ordering::Relaxed);
        PENDING_CHEAT.store(function, Ordering::Relaxed);
        MODEL_HASH.store(model, Ordering::Relaxed);
        LOAD_SEEN.store(0, Ordering::Relaxed);
        STAGE.store(if matches!(what, Spawn::Plain(_)) { IDLE } else { ASK }, Ordering::Release);
        self.hook_what = what;
        self.hook_since = Some(Instant::now());
        self.runs_seen = CHEATS_RUN.load(Ordering::Relaxed);
        self.hook_now();
        let label = if self.hook_label.is_empty() { what.label() } else { self.hook_label.clone() };
        tracing::info!(what = %label, try_ = self.tries, threads = self.hooked.len(), "mod menu: vehicle waiting for the title's pass");
        larp_modmenu::set_spawn_status(&format!("{label} : WAITING FOR THE GAME"));
        true
    }

    /// Cheat `n`'s model hash, read where the cheat loads it (`mov rcx, imm64`).
    fn model_of(&self, n: u8) -> Option<u64> {
        let at = MODEL_LOADS.iter().find(|m| m.0 == n)?.1;
        let mut b = [0u8; 10];
        (read(self.image + at, &mut b) && b[..2] == [0x48, 0xB9]).then(|| u64::from_le_bytes(b[2..].try_into().unwrap_or_default()))
    }

    /// The title's last-vehicle slot ([`NO_VEHICLE`] when unreadable).
    fn last_vehicle(&self) -> u32 {
        let mut b = [0u8; 4];
        if read(self.image + LAST_VEHICLE_RVA, &mut b) { u32::from_le_bytes(b) } else { NO_VEHICLE }
    }

    /// Cheat `n`'s function, if the table, the reader and the vehicle function are this build's.
    fn cheat_function(&mut self, n: u8) -> Option<usize> {
        let image = self.image;
        let known = *self.cheats_known.get_or_insert_with(|| {
            let mut reader = [0u8; CHEATS_BYTES.len()];
            let mut spawn = [0u8; SPAWN_BYTES.len()];
            let table = VEHICLE_CHEATS.iter().all(|&(c, rva)| table_entry(image, c) == Some(image + rva));
            let models = MODEL_FUNCTIONS.iter().enumerate().all(|(i, (rva, bytes))| {
                let mut b = [0u8; 8];
                let ok = read(image + rva, &mut b) && b == *bytes;
                MODEL_FNS[i].store(if ok { image + rva } else { 0 }, Ordering::Relaxed);
                ok
            });
            let known = models
                && read(image + CHEATS_RVA, &mut reader)
                && reader == CHEATS_BYTES
                && read(image + SPAWN_RVA, &mut spawn)
                && spawn == SPAWN_BYTES
                && table;
            tracing::info!(known, reader = hex(&reader), spawn = hex(&spawn), table, models, "mod menu: the title's cheats");
            known
        });
        let rva = VEHICLE_CHEATS.iter().find(|c| c.0 == n)?.1;
        (known && table_entry(image, n) == Some(image + rva)).then_some(image + rva)
    }

    /// The breakpoint at the place the work waiting runs: the cheat processing while a vehicle, a game cheat or a
    /// top-up waits (a model asked for in a script's call made the title assert: session 2026-11-30_00-09-44_auto,
    /// image+0x9d9c1f under the model request 0x3b25440), otherwise (the default, `hook cheats` of the test menu
    /// to stay at the cheat processing) a script's call of PLAYER_PED_ID, its handler checked by its bytes.
    fn hook_now(&mut self) {
        let mut at = self.image + CHEATS_RVA;
        // GOD MODE's top-up waits while there are bodyguards: it moved the hook to the cheat processing at every blow,
        // where the guards' work (a script's) does not run, and in a GOD MODE fight they got almost no orders (the
        // player's session 2026-12-01_20-33-32). The invincibility native and the health guard still hold.
        let cheats_wait = PENDING_CHEAT.load(Ordering::Relaxed) != 0
            || matches!(STAGE.load(Ordering::Acquire), ASK | LOADING)
            || (HEAL_PENDING.load(Ordering::Relaxed) && GUARD_COUNT.load(Ordering::Relaxed) == 0);
        let studied = study::install(self.image);
        if studied != 0 {
            tracing::info!(detours = studied, "mod menu: the natives' study is on (LARP_MOD_NATIVE_STUDY): the title's calls are recorded");
        }
        let handler = self.image + PLAYER_PED_ID_RVA;
        let mut head = [0u8; 0x100];
        let script_place = read(handler, &mut head) && is_native(&head, PLAYER_PED_ID_CODE);
        SCRIPT_PLACE.store(script_place, Ordering::Relaxed);
        SCRIPT_AT.store(if script_place { handler } else { 0 }, Ordering::Relaxed);
        if larp_modmenu::features::script_hook() && script_place && !cheats_wait {
            at = handler;
        }
        self.hook(at);
    }

    /// The execution breakpoint at `at` on every thread but this one not set yet (all threads again when the place
    /// changed).
    fn hook(&mut self, at: usize) {
        let before = HOOK_AT.load(Ordering::Relaxed);
        if before != 0 && before != at {
            self.unhook();
            tracing::info!(at = format_args!("{:#x}", at - self.image), "mod menu: the natives' place changed");
        }
        install();
        HOOK_AT.store(at, Ordering::Relaxed);
        ARMED_EVER.store(true, Ordering::Relaxed);
        let threads = threads();
        self.hooked.retain(|id| threads.contains(id));
        for id in threads {
            if !self.hooked.contains(&id) && set_exec(id, at) {
                self.hooked.push(id);
            }
        }
    }

    /// The cheat processing's breakpoint taken away unless a top-up or the natives still need it.
    fn release_hook(&mut self) {
        if !self.heal_hooked && !self.natives_hooked {
            self.unhook();
        }
    }

    fn unhook(&mut self) {
        let threads = threads();
        for id in std::mem::take(&mut self.hooked).into_iter().filter(|id| threads.contains(id)) {
            set_exec(id, 0);
        }
    }

    fn step(&mut self, infinite: bool, god: bool, wanted: bool) {
        let wanted = wanted || self.fill;
        self.take_search();
        if self.targets.is_empty() {
            self.choose();
        }
        if !self.targets.is_empty() {
            let hold = infinite || god || self.fill;
            let mut shown = Vec::new();
            let mut lost = false;
            for &at in &self.targets {
                match health_at(self.tags, at) {
                    Some(h) => {
                        if hold && !(h.now >= h.max) {
                            // SAFETY: the health was read just now (an f32 of the title's, aligned).
                            unsafe { std::ptr::write_volatile(at as *mut f32, h.max) };
                        }
                        let now = if infinite || god { h.max } else { h.now };
                        shown.push(format!("{:.0}/{:.0}", now.max(0.0), h.max));
                    }
                    None => lost = true,
                }
            }
            self.fill = false;
            if lost {
                tracing::info!(targets = ?self.targets, "mod menu: a health is gone, searching again");
                self.targets.clear();
                self.searched = None;
                self.say("HEALTH LOST : SEARCHING AGAIN");
            } else {
                self.say(&format!("HEALTH : {}{}", shown.join(" AND "), if god { " GOD" } else { "" }));
            }
        }
        if wanted && self.targets.is_empty() && self.candidates.is_empty() && self.searching.is_none()
            && self.searched.is_none_or(|t| t.elapsed() >= SEARCH_AGAIN)
        {
            let tags = self.tags;
            self.searched = Some(Instant::now());
            self.say("HEALTH : SEARCHING...");
            self.searching = std::thread::Builder::new()
                .name("darner-modgame-search".into())
                .spawn(move || search(tags.first, FIRST_BEFORE))
                .ok();
        }
        let mut watch = NONE;
        if god {
            for (w, &t) in watch.iter_mut().zip(&self.targets) {
                *w = t;
            }
        }
        GUARD.store(watch != NONE, Ordering::Relaxed);
        GOD_ON.store(god, Ordering::Relaxed);
        self.death_step(god);
        if watch != self.armed_at || (watch != NONE && self.ticks % ARM_EVERY == 0) {
            self.arm(watch);
        }
        if self.ticks % REPORT_EVERY == 0 {
            self.report();
        }
    }

    /// GOD MODE on: the breakpoint on the title's death decision on every thread (new ones every half second);
    /// off: taken away.
    fn death_step(&mut self, god: bool) {
        let at = self.image + DEATH_DECISION_RVA;
        if god {
            let image = self.image;
            let known = *self.death_known.get_or_insert_with(|| {
                let mut b = [0u8; 8];
                let known = read(at, &mut b) && b == DEATH_DECISION_BYTES;
                let mut s = [0u8; 8];
                let healer = read(image + SET_HEALTH_RVA, &mut s) && s == SET_HEALTH_BYTES;
                SET_HEALTH_AT.store(if healer { image + SET_HEALTH_RVA } else { 0 }, Ordering::Relaxed);
                tracing::info!(known, healer, code = hex(&b), "mod menu: the title's death decision (RVA 0x17dee00), set-health (0x191d9b0)");
                known
            });
            PLAYER_PED_AT.store(self.image + PLAYER_PED_RVA, Ordering::Relaxed);
            self.heal_step();
            // The death guard is an experiment (session god-v5: answered no every frame, 2142 times, and topped up
            // 2303 times, the character still lay in its dying task for good, which is worse than dying): only with
            // LARP_MOD_GOD_DEATH=1.
            if !death_guard_asked() {
                if self.death_armed {
                    let threads = threads();
                    for id in std::mem::take(&mut self.death_hooked).into_iter().filter(|id| threads.contains(id)) {
                        set_exec_slot(id, 3, 0);
                    }
                    self.death_armed = false;
                }
                return;
            }
            if !known || (self.death_armed && self.ticks % ARM_EVERY != 0) {
                return;
            }
            install();
            DEATH_AT.store(at, Ordering::Relaxed);
            ARMED_EVER.store(true, Ordering::Relaxed);
            let threads = threads();
            self.death_hooked.retain(|id| threads.contains(id));
            for id in threads {
                if !self.death_hooked.contains(&id) && set_exec_slot(id, 3, at) {
                    self.death_hooked.push(id);
                }
            }
            if !self.death_armed {
                tracing::info!(threads = self.death_hooked.len(), "mod menu: god mode death guard on");
            }
            self.death_armed = true;
        } else if self.death_armed || self.heal_hooked {
            if self.heal_hooked && self.hook_since.is_none() && !self.natives_hooked {
                self.unhook();
            }
            self.heal_hooked = false;
            HEAL_PENDING.store(false, Ordering::Relaxed);
            let threads = threads();
            for id in std::mem::take(&mut self.death_hooked).into_iter().filter(|id| threads.contains(id)) {
                set_exec_slot(id, 3, 0);
            }
            self.death_armed = false;
            tracing::info!(stopped = DEATHS_STOPPED.load(Ordering::Relaxed), "mod menu: god mode death guard off");
        }
    }

    /// The health to top up to (the held structures' maximum), and the cheat processing's breakpoint while a top-up
    /// waits for the title's pass (shared with the vehicles: taken away only when none of them waits).
    fn heal_step(&mut self) {
        let max = self.targets.iter().filter_map(|&t| health_at(self.tags, t)).map(|h| h.max).fold(0.0f32, f32::max);
        HEALTH_MAX.store(max.to_bits(), Ordering::Relaxed);
        if SET_HEALTH_AT.load(Ordering::Relaxed) == 0 || PLAYER_PED_AT.load(Ordering::Relaxed) == 0 {
            return;
        }
        let pending = HEAL_PENDING.load(Ordering::Relaxed);
        if pending && (!self.heal_hooked || self.ticks % ARM_EVERY == 0) {
            self.hook_now();
            self.heal_hooked = true;
        } else if !pending && self.heal_hooked {
            if self.hook_since.is_none() && !self.natives_hooked {
                self.unhook();
            }
            self.heal_hooked = false;
        }
    }

    /// The functions run through the title's natives: what changed (or, once a second, what is on) handed to the
    /// title's next pass through its cheat processing, and its breakpoint held while something waits there.
    fn natives_step(&mut self, god: bool) {
        use larp_modmenu::features::{self, Feature};
        // The study put in as soon as the title's image is there (not at the first native work: a companion's lasting
        // order given at a mission's start was missed, the detours put in later: session 2026-12-01_21-03-34).
        if self.image != 0 {
            let studied = study::install(self.image);
            if studied != 0 {
                tracing::info!(detours = studied, "mod menu: the natives' study is on from the start (LARP_MOD_NATIVE_STUDY)");
            }
        }
        if self.image != 0 && GUARD_COUNT.load(Ordering::Relaxed) != 0 && !FLEE_GATE.load(Ordering::Relaxed) {
            let ok = install_flee_gate(self.image);
            tracing::info!(ok, "mod menu: the bodyguards' flee gate (the title's flee giver stops at once for them)");
        }
        let bit = |f: Feature, b: u32| if features::on(f) { b } else { 0 };
        POWER_LEVEL.store(if features::on(Feature::VehiclePower) { features::multiplier(2) } else { 0 }, Ordering::Relaxed);
        let wanted = if god { F_INVINCIBLE } else { 0 }
            | bit(Feature::NeverWanted, F_WANTED)
            | bit(Feature::Invisible, F_INVISIBLE)
            | bit(Feature::InfiniteAmmo, F_AMMO)
            | bit(Feature::FreezeTime, F_FREEZE)
            | bit(Feature::NoCollision, F_NO_COLLISION)
            | bit(Feature::VehicleInvisible, F_VEHICLE_INVISIBLE)
            | bit(Feature::Stamina, F_STAMINA)
            | bit(Feature::PoliceIgnore, F_POLICE_IGNORE)
            | bit(Feature::InfiniteClip, F_CLIP)
            | bit(Feature::VehicleGod, F_VEHICLE_GOD)
            | bit(Feature::EveryoneIgnore, F_EVERYONE_IGNORE)
            | bit(Feature::SlowMotion, F_SLOWMO)
            | bit(Feature::NoRagdoll, F_NO_RAGDOLL)
            | bit(Feature::InfiniteBreath, F_BREATH)
            | bit(Feature::SuperRun, F_SUPER_RUN)
            | bit(Feature::InfiniteFocus, F_FOCUS)
            | bit(Feature::FrozenWeather, F_WEATHER_FROZEN)
            | bit(Feature::BulletproofTyres, F_BULLETPROOF_TYRES)
            | bit(Feature::NoVisibleDamage, F_NO_VISIBLE_DAMAGE)
            | bit(Feature::SuperJump, F_SUPER_JUMP)
            | bit(Feature::NoClip, F_NOCLIP)
            | bit(Feature::ExplosiveBullets, F_BOOM_SHOTS)
            | bit(Feature::FireBullets, F_FIRE_SHOTS)
            | bit(Feature::VehicleGun, F_VEHICLE_GUN)
            | bit(Feature::GojoSkin, F_GOJO_SKIN)
            // SKIN SUKUNA hides the character and draws our model the same way (11/12).
            | bit(Feature::SukunaSkin, F_GOJO_SKIN)
            | bit(Feature::GokuSkin, F_GOJO_SKIN)
            | bit(Feature::GojoInfinity, F_GOJO_INFINITY)
            | bit(Feature::GojoWaterWalk, F_GOJO_WATER);
        GOJO_SKIN_ON.store(wanted & F_GOJO_SKIN != 0, Ordering::Relaxed);
        GOJO_INFINITY_ON.store(wanted & F_GOJO_INFINITY != 0, Ordering::Relaxed);
        GOJO_WATER_ON.store(wanted & F_GOJO_WATER != 0, Ordering::Relaxed);
        let seen = VEHICLE_SEEN[0].swap(0, Ordering::Relaxed);
        if seen == 1 << 63 | 1 {
            tracing::info!("mod menu: vehicle actions with no vehicle (none in, no last one)");
        } else if seen >> 63 != 0 {
            tracing::info!(lock_status = VEHICLE_SEEN[1].load(Ordering::Relaxed), door0_angle = f32::from_bits(VEHICLE_SEEN[2].load(Ordering::Relaxed) as u32), tyre0_burst = VEHICLE_SEEN[3].load(Ordering::Relaxed) != 0, "mod menu: vehicle after the actions");
        }
        let power = if POWER_LEVEL.load(Ordering::Relaxed) != 0 { F_POWER_HELD } else { 0 };
        let one_hit = if features::on(Feature::OneHitKill) { H_ONE_HIT } else { 0 }
            | if features::on(Feature::DeleteGun) { H_DELETE } else { 0 }
            | if features::on(Feature::ForceGun) { H_FORCE } else { 0 };
        HELD_ON.store(wanted & (F_SUPER_RUN | F_SUPER_JUMP | F_NOCLIP | F_BOOM_SHOTS | F_FIRE_SHOTS | F_VEHICLE_GUN) | power | one_hit, Ordering::Relaxed);
        let extra = bit(Feature::AutoRepair, X_AUTO_REPAIR)
            | bit(Feature::InfiniteFuel, X_FUEL)
            | bit(Feature::PedsFlee, X_FLEE)
            | bit(Feature::NoRandomCops, X_NO_COPS)
            | bit(Feature::FreezePlayer, X_FREEZE)
            | bit(Feature::KeepAreaClear, X_KEEP_CLEAR)
            | bit(Feature::CrowdedStreets, X_CROWDED)
            | bit(Feature::WantedLock, X_WANTED_LOCK)
            | bit(Feature::Riot, X_RIOT);
        if EXTRA_ON.swap(extra, Ordering::Relaxed) != extra {
            tracing::info!(extra = format_args!("{extra:#x}"), "mod menu: Kerosene's switches (1 repair, 2 fuel, 4 flee, 8 no cops, 16 freeze)");
        }
        let kills = ONE_HIT_KILLS.load(Ordering::Relaxed);
        if kills != self.kills_seen {
            self.kills_seen = kills;
            tracing::info!(kills, deleted = DELETED.load(Ordering::Relaxed), "mod menu: UN TIR, UN MORT kills");
        }
        NEVER_WANTED_ON.store(wanted & F_WANTED != 0, Ordering::Relaxed);
        NO_RAGDOLL_ON.store(wanted & F_NO_RAGDOLL != 0, Ordering::Relaxed);
        if GUARD_SEEN[0].load(Ordering::Relaxed) >> 63 != 0 {
            let seen: Vec<u64> = GUARD_SEEN.iter().map(|a| a.swap(0, Ordering::Relaxed)).collect();
            let setup = seen[0] == 1 << 63 | 1 << 62;
            tracing::info!(
                step = if setup { "set up" } else { "made" },
                model = format_args!("{:#x}", if setup { seen[1] } else { seen[0] & !(1 << 63) }),
                answer = format_args!("{:#x}", if setup { 0 } else { seen[1] }),
                x = f32::from_bits(seen[2] as u32),
                y = f32::from_bits((seen[2] >> 32) as u32),
                z = f32::from_bits(seen[3] as u32),
                handle0 = format_args!("{:#x}", seen[4]),
                handle1 = format_args!("{:#x}", seen[5]),
                safe_places = GUARD_PLACES[0].load(Ordering::Relaxed),
                at_character = GUARD_PLACES[1].load(Ordering::Relaxed),
                as_asked = GUARD_PLACES[2].load(Ordering::Relaxed),
                "mod menu: bodyguard made"
            );
        }
        let damagers = DAMAGERS_SEEN.load(Ordering::Relaxed);
        if damagers != self.damagers_seen {
            self.damagers_seen = damagers;
            let d = |i: usize| LAST_DAMAGER[i].load(Ordering::Relaxed);
            tracing::info!(
                damagers,
                handle0 = format_args!("{:#x}", d(0)),
                handle1 = format_args!("{:#x}", d(1)),
                entity = format_args!("{:#x}", d(2)),
                group = format_args!("{:#x}", d(3)),
                verdict = d(4),
                guards_group = format_args!("{:#x}", GUARD_GROUP[0].load(Ordering::Relaxed)),
                guards_group_read = format_args!("{:#x}", GUARD_GROUP[1].load(Ordering::Relaxed)),
                "mod menu: someone hurt the player (the last damager read; verdict 0 attacked, 1 player, 2 guard, 3 their group, 4 none)"
            );
        }
        for line in std::mem::take(&mut *COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner())) {
            tracing::info!(line = %line, "mod menu: companion");
        }
        for line in std::mem::take(&mut *LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner())) {
            tracing::info!(line = %line, "mod menu: Lucia's behaviour (buddy component; outcomes: 0 given, 5 function unlike, 6 veto not put in, 7 not a character, 8 pool full, 9 had one)");
        }
        for line in study::take_lines() {
            tracing::info!(call = %line, "mod menu: title's call");
        }
        let reports = GUARD_REPORTS.load(Ordering::Relaxed);
        if reports != self.guard_reports_seen {
            self.guard_reports_seen = reports;
            let report = GUARD_REPORT.lock().unwrap_or_else(|e| e.into_inner()).clone();
            tracing::info!(report = %report, "mod menu: bodyguards' state");
        }
        let defends = DEFENDS.load(Ordering::Relaxed);
        if defends != self.defends_seen {
            self.defends_seen = defends;
            tracing::info!(defends, damagers = DAMAGERS_SEEN.load(Ordering::Relaxed), guards = GUARD_COUNT.load(Ordering::Relaxed), "mod menu: bodyguards sent at the player's attacker");
        }
        let throws = VGUN_THROWS.load(Ordering::Relaxed);
        if throws != self.throws_seen {
            self.throws_seen = throws;
            tracing::info!(throws, "mod menu: vehicles thrown");
        }
        let answer = GUARD_ANSWER_WORDS[0].swap(0, Ordering::Relaxed);
        if answer != 0 {
            let w: Vec<String> = GUARD_ANSWER_WORDS[1..].iter().map(|a| format!("{:x}", a.load(Ordering::Relaxed))).collect();
            let script = GUARD_SCRIPT.load(Ordering::Relaxed);
            let scripts: Vec<String> = SCRIPT_SEEN.iter().filter(|(s, _)| s.load(Ordering::Relaxed) != 0).map(|(s, n)| format!("{}:{}", s.load(Ordering::Relaxed), n.load(Ordering::Relaxed))).collect();
            tracing::info!(answer = format_args!("{answer:#x}"), words = w.join(" "), cleared = GUARD_ANSWER_CLEARED.load(Ordering::Relaxed), script = script & 0xFFFF_FFFF, seen = script >> 32, scripts = scripts.join(" "), "mod menu: CREATE_PED's answer, its first words");
        }
        if GUARD_NOT_LOADED.swap(0, Ordering::Relaxed) != 0 {
            let p: Vec<String> = SCRIPT_PROBE.iter().map(|a| format!("{:#x}", a.load(Ordering::Relaxed))).collect();
            let scripts: Vec<String> = SCRIPT_SEEN.iter().filter(|(s, _)| s.load(Ordering::Relaxed) != 0).map(|(s, n)| format!("{}:{}", s.load(Ordering::Relaxed), n.load(Ordering::Relaxed))).collect();
            tracing::warn!(probe = p.join(" "), scripts = scripts.join(" "), "mod menu: bodyguard given up (model not loaded or no usual script)");
            larp_modmenu::set_spawn_status("GUARD : MODEL NOT LOADED (15 S)");
        }
        let given = GUARD_GIVEN.swap(0, Ordering::Relaxed);
        if given >> 63 != 0 {
            tracing::info!(status = format_args!("{:#x}", given & 0xFFFF_FFFF), "mod menu: bodyguard's weapon given");
        }
        let shots = SHOTS.load(Ordering::Relaxed);
        if shots != self.shots_seen {
            self.shots_seen = shots;
            tracing::info!(shots, "mod menu: shots made to explode");
        }
        let jumps = JUMPS.load(Ordering::Relaxed);
        if jumps != self.jumps_seen {
            self.jumps_seen = jumps;
            tracing::info!(jumps, "mod menu: super jump given");
        }
        let focus = FOCUS_SEEN.swap(0, Ordering::Relaxed);
        if focus >> 63 != 0 {
            tracing::info!(meter = f32::from_bits(focus as u32), "mod menu: focus meter after the fill");
        }
        let streets = features::on(Feature::EmptyStreets);
        let revive = features::take_revive();
        let hour = features::take_hour();
        let weather = features::take_weather();
        let vehicle = features::take_vehicle().iter().fold(0u32, |b, &a| b | 1 << a as u32);
        let inventory = features::take_inventory();
        let collection = features::take_collection();
        let equip = features::take_equip();
        let armour = features::take_armour();
        let up = features::take_up();
        let outfit = features::take_outfit();
        // One give of the queue at a time, the last one taken (every weapon at once is many gives).
        let give = if NATIVE_GIVE.load(Ordering::Relaxed) == 0 && self.ticks % GIVE_EVERY == 0 { features::take_give() } else { None };
        let forward = features::take_forward();
        if features::take_run() {
            NATIVE_RUN.store(true, Ordering::Relaxed);
        }
        let check = features::take_check();
        let drop = features::take_drop();
        let fun = features::take_fun();
        let world = features::take_world();
        let waypoint = features::take_waypoint();
        let ground = features::take_ground();
        let goto = features::take_goto();
        let call = features::take_call();
        // One wardrobe request at a time: the others wait in the menu until the look in hand is taken (two asked at
        // once, Reset All's two characters, would overwrite each other).
        let look_free = NATIVE_LOOK.load(Ordering::Relaxed) == 0;
        let unwear = if look_free { features::take_unwear() } else { None };
        let look_set = if look_free && unwear.is_none() { features::take_look_set() } else { None };
        let wear = if look_free && unwear.is_none() && look_set.is_none() { features::take_wear() } else { None };
        let look_reset = if look_free && unwear.is_none() && look_set.is_none() && wear.is_none() { features::take_look_reset() } else { None };
        if let Some(model) = features::take_bodyguard().filter(|_| {
            let room = GUARD_COUNT.load(Ordering::Relaxed) < GUARDS_MAX;
            if !room {
                GUARDS_FULL.store(true, Ordering::Relaxed);
            }
            room
        }) {
            // Its model asked for as the title's scripts ask (REQUEST_MODEL at script passes, then HAS_MODEL_LOADED): the
            // vehicles' loader may leave out what a character needs besides its model (its clothes' assets), and the title
            // crashed right after making it (RVA 0x558F1EA) in fresh sessions of the player's settings.
            let foe = features::take_foe();
            FOE_NEXT.store(foe, Ordering::Relaxed);
            tracing::info!(model = format_args!("{model:#x}"), name = %larp_modmenu::peds::name_of(model), foe, "mod menu: bodyguard's model asked for");
            NATIVE_BODYGUARD.store(model, Ordering::Relaxed);
        }
        if features::take_status() {
            STATUS_ASKED.store(true, Ordering::Relaxed);
        }
        if let Some(n) = features::take_gore() {
            GORE.store(n, Ordering::Relaxed);
        }
        if let Some(n) = features::take_boom() {
            BOOM.store(n, Ordering::Relaxed);
        }
        if let Some(n) = features::take_unstick() {
            UNSTICK.store(n, Ordering::Relaxed);
            STATUS_ASKED.store(true, Ordering::Relaxed);
        }
        if features::take_recruit() {
            if GUARD_COUNT.load(Ordering::Relaxed) < GUARDS_MAX {
                NATIVE_RECRUIT.store(true, Ordering::Relaxed);
            } else {
                GUARDS_FULL.store(true, Ordering::Relaxed);
            }
        }
        if GUARDS_FULL.swap(false, Ordering::Relaxed) {
            tracing::info!(max = GUARDS_MAX, "mod menu: bodyguards at their limit");
            larp_modmenu::set_spawn_status("GUARDS : 5 AT MOST (DISMISS TO CHANGE)");
        }
        if features::take_guards_away() {
            NATIVE_GUARDS_AWAY.store(true, Ordering::Relaxed);
        }
        if let Some(order) = features::take_guard_order() {
            NATIVE_GUARD_ORDER_LAST.store(u32::from(order), Ordering::Relaxed);
            NATIVE_GUARD_ORDER.store(u32::from(order), Ordering::Relaxed);
            tracing::info!(order, "mod menu: bodyguards' order (1 follow, 2 hold, 3 nearest away, 4 last away, 5 copy the companion)");
        }
        let outfit_apply = features::take_outfit_apply();
        let once_more = wear.is_some() || look_reset.is_some() || look_set.is_some() || NATIVE_GUARDS_AWAY.load(Ordering::Relaxed) || NATIVE_GUARD_ORDER.load(Ordering::Relaxed) != 0 || NATIVE_RECRUIT.load(Ordering::Relaxed) || NATIVE_BODYGUARD.load(Ordering::Relaxed) != 0 || SWAP_BACK.load(Ordering::Relaxed) || STATUS_ASKED.load(Ordering::Relaxed) || UNSTICK.load(Ordering::Relaxed) != 0 || FOES_ON.load(Ordering::Relaxed) || unwear.is_some() || outfit_apply != 0 || collection.is_some() || equip.is_some() || armour || up || outfit.is_some() || give.is_some() || forward || check || call.is_some() || drop.is_some() || fun != 0 || waypoint || ground || goto.is_some() || world != 0;
        if wanted == 0 && self.natives_applied == 0 && EXTRA_ON.load(Ordering::Relaxed) == 0 && EXTRA_DONE.load(Ordering::Relaxed) == 0 && REVEAL_NEXT.load(Ordering::Relaxed) == 0 && HELD_ON.load(Ordering::Relaxed) == 0 && !streets && !revive && hour.is_none() && weather.is_none() && POWER_LEVEL.load(Ordering::Relaxed) == 0 && POWER_APPLIED.load(Ordering::Relaxed) == 0 && WANTED_HOLD_UNTIL.load(Ordering::Relaxed) == 0 && vehicle == 0 && !inventory && !once_more && !self.natives_hooked {
            return;
        }
        let image = self.image;
        let known = *self.natives_known.get_or_insert_with(|| {
            let mut bytes = [0u8; 0x100];
            let mut known = 0;
            for (i, &(code, rva)) in NATIVES.iter().enumerate() {
                let ok = read(image + rva, &mut bytes) && {
                    study::as_before(image + rva, &mut bytes);
                    is_native(&bytes, code)
                };
                NATIVE_AT[i].store(if ok { image + rva } else { 0 }, Ordering::Relaxed);
                known += ok as usize;
            }
            tracing::info!(known, of = NATIVES.len(), "mod menu: the title's natives");
            // Those whose place is not known: looked for off this thread (the whole image is read).
            let size = self.image_size;
            let _ = std::thread::Builder::new().name("natives by code".into()).spawn(move || {
                for (i, &(code, _)) in NATIVES.iter().enumerate().filter(|(_, n)| n.1 == 0) {
                    let at = find_native(image, size, code);
                    NATIVE_AT[i].store(at.unwrap_or(0), Ordering::Relaxed);
                    tracing::info!(code = format_args!("{code:#018x}"), at = format_args!("{:#x}", at.map_or(0, |a| a - image)), "mod menu: a native looked for by its code");
                }
            });
            let checked = |rva: usize, bytes: &[u8]| {
                let mut b = [0u8; 16];
                let b = &mut b[..bytes.len()];
                if read(image + rva, b) && {
                    study::as_before(image + rva, b);
                    b == bytes
                } {
                    image + rva
                } else {
                    0
                }
            };
            let places = [
                checked(GIVE_INNER_RVA, &GIVE_INNER_BYTES),
                checked(GIVE_GATE_RVA, &GIVE_GATE_BYTES),
                checked(COLLECTION_OF_RVA, &COLLECTION_OF_BYTES),
                checked(LOCK_ENTER_RVA, &LOCK_ENTER_BYTES),
                checked(LOCK_LEAVE_RVA, &LOCK_LEAVE_BYTES),
                checked(INVENTORY_RVA, &INVENTORY_BYTES),
                image + NATIVE_LOCK_RVA,
                image + INVENTORY_VTABLE_RVA,
                image + GIVE_FAILED_RVA,
            ];
            let give_ok = places[..6].iter().all(|&a| a != 0);
            for (a, v) in GIVE_AT.iter().zip(places) {
                a.store(if give_ok { v } else { 0 }, Ordering::Relaxed);
            }
            if give_ok {
                PLAYER_PED_AT.store(image + PLAYER_PED_RVA, Ordering::Relaxed);
            }
            let outfit = [
                checked(OUTFIT_ENTRY_RVA, &OUTFIT_ENTRY_BYTES),
                checked(OUTFIT_PREPARE_RVA, &OUTFIT_PREPARE_BYTES),
                checked(OUTFIT_LOAD_RVA, &OUTFIT_LOAD_BYTES),
                checked(OUTFIT_APPLY_RVA, &OUTFIT_APPLY_BYTES),
                checked(OUTFIT_RELEASE_RVA, &OUTFIT_RELEASE_BYTES),
                checked(ENTITY_OF_RVA, &ENTITY_OF_BYTES),
                image + OUTFIT_LOCK_RVA,
                checked(OUTFIT_CREATE_RVA, &OUTFIT_CREATE_BYTES),
                checked(OUTFIT_ADD_RVA, &OUTFIT_ADD_BYTES),
                checked(OUTFIT_BASE_RVA, &OUTFIT_BASE_BYTES),
            ];
            let outfit_ok = give_ok && outfit.iter().all(|&a| a != 0);
            for (a, v) in OUTFIT_AT.iter().zip(outfit) {
                a.store(if outfit_ok { v } else { 0 }, Ordering::Relaxed);
            }
            tracing::info!(outfit_ok, "mod menu: the title's outfit functions");
            tracing::info!(give_ok, "mod menu: the title's give");
            known
        });
        // The breakpoint is the cheat processing's: its reader must be this build's.
        if known == 0 || self.cheat_function(15).is_none() {
            if self.ticks % REPORT_EVERY == 0 {
                larp_modmenu::set_spawn_status("GAME NATIVES : NOT FOUND (OTHER VERSION ?)");
            }
            self.natives_applied = wanted;
            return;
        }
        let mut fresh = false;
        // The character in bit 59 (0 Jason, 1 Lucia).
        if let Some((who, c)) = unwear {
            tracing::info!(who, category = c, "mod menu: look asked: a category off");
            NATIVE_LOOK.store(1 << 63 | 1 << 62 | ((who & 1) as u64) << 59 | c as u64, Ordering::Relaxed);
            fresh = true;
        } else if let Some((who, set)) = look_set {
            tracing::info!(who, elements = set.len(), "mod menu: look asked: a kept outfit");
            *LOOK_SET.lock().unwrap_or_else(|e| e.into_inner()) = set;
            NATIVE_LOOK.store(1 << 63 | 1 << 60 | ((who & 1) as u64) << 59, Ordering::Relaxed);
            fresh = true;
        } else if wear.is_some() || look_reset.is_some() {
            // The list read here, on this thread (a file), before the title's thread looks garments up.
            let listed = larp_modmenu::garments::garments().len();
            let (garment, off) = wear.unwrap_or((0, false));
            let who = match look_reset {
                Some(who) => who,
                None => larp_modmenu::garments::find(garment).map_or(0, |g| g.who),
            };
            tracing::info!(who, garment = format_args!("{garment:#010x}"), off, listed, "mod menu: look asked");
            NATIVE_LOOK.store(1 << 63 | (off as u64) << 61 | ((who & 1) as u64) << 59 | garment as u64, Ordering::Relaxed);
            fresh = true;
        }
        let look = LOOK_SEEN[0].load(Ordering::Relaxed);
        if look >> 63 != 0 {
            LOOK_SEEN[0].store(0, Ordering::Relaxed);
            let step = ["outfit functions not this build's", "no own outfit", "own outfit unreadable", "garment not in the list", "no temporary outfit", "temporary outfit made", "character not there"];
            let who = (look >> 8 & 1) as usize;
            match look & 0xFF {
                6 => larp_modmenu::set_spawn_status(if who == 1 { "LUCIA : NOT HERE (PLAYED OR NEARBY)" } else { "JASON : NOT HERE (PLAYED OR NEARBY)" }),
                1 | 2 => larp_modmenu::set_spawn_status(if who == 1 { "LUCIA : OUTFIT NOT READABLE" } else { "JASON : OUTFIT NOT READABLE" }),
                _ => {}
            }
            tracing::info!(
                step = step.get((look & 0xFF) as usize).copied().unwrap_or("?"),
                who,
                own = format_args!("{:#x}", LOOK_SEEN[1].load(Ordering::Relaxed)),
                elements = LOOK_SEEN[2].load(Ordering::Relaxed),
                temporary = format_args!("{:#x}", LOOK_SEEN[3].load(Ordering::Relaxed)),
                "mod menu: look"
            );
        }
        if outfit_apply != 0 {
            tracing::info!(handle = format_args!("{outfit_apply:#x}"), "mod menu: outfit put-on asked");
            OUTFIT_SINCE.store(0, Ordering::Relaxed);
            NATIVE_OUTFIT_APPLY.store(outfit_apply, Ordering::Relaxed);
            fresh = true;
        }
        let put = PUT_ON_SEEN[0].load(Ordering::Relaxed);
        if put >> 63 != 0 {
            PUT_ON_SEEN[0].store(0, Ordering::Relaxed);
            let step = ["functions not this build's", "no such outfit", "already asked", "no entity", "put on", "not prepared", "load not asked"];
            tracing::info!(
                handle = format_args!("{:#x}", (put >> 8) as u32),
                step = step.get((put & 0xFF) as usize).copied().unwrap_or("?"),
                result = PUT_ON_SEEN[1].load(Ordering::Relaxed),
                bytes = format_args!("{:#08x}", PUT_ON_SEEN[2].load(Ordering::Relaxed)),
                asked = OUTFIT_ASKED.load(Ordering::Relaxed),
                "mod menu: outfit put-on"
            );
        }
        let again = if self.ticks % REAPPLY_EVERY == 0 { wanted } else { 0 };
        let on = (wanted & !self.natives_applied) | again;
        let off = self.natives_applied & !wanted;
        if on != 0 {
            NATIVE_ON.fetch_or(on, Ordering::Relaxed);
            fresh |= on & !again != 0;
        }
        if off != 0 {
            NATIVE_OFF.fetch_or(off, Ordering::Relaxed);
            fresh = true;
        }
        if on & !again != 0 || off != 0 {
            tracing::info!(on = format_args!("{:#x}", on & !again), off = format_args!("{off:#x}"), "mod menu: natives asked for");
        }
        self.natives_applied = wanted;
        if revive {
            NATIVE_REVIVE.store(true, Ordering::Relaxed);
            fresh = true;
        }
        if let Some(h) = hour {
            NATIVE_HOUR.store(h as u32 + 1, Ordering::Relaxed);
            fresh = true;
        }
        if let Some(w) = weather {
            NATIVE_WEATHER.store(w, Ordering::Relaxed);
            fresh = true;
        }
        if vehicle != 0 {
            NATIVE_VEHICLE.fetch_or(vehicle, Ordering::Relaxed);
            fresh = true;
        }
        if let Some(c) = collection {
            NATIVE_COLLECTION.store(c, Ordering::Relaxed);
            fresh = true;
        }
        if let Some(w) = equip {
            NATIVE_EQUIP.store(w, Ordering::Relaxed);
            fresh = true;
        }
        if armour {
            NATIVE_ARMOUR.store(true, Ordering::Relaxed);
            fresh = true;
        }
        if up {
            NATIVE_UP.store(true, Ordering::Relaxed);
            fresh = true;
        }
        if let Some(o) = outfit {
            NATIVE_OUTFIT.store(o, Ordering::Relaxed);
            fresh = true;
        }
        if let Some(w) = give {
            NATIVE_GIVE.store(w, Ordering::Relaxed);
            fresh = true;
        }
        if forward {
            NATIVE_FORWARD.store(true, Ordering::Relaxed);
            fresh = true;
        }
        if let Some(t) = drop {
            NATIVE_DROP.store(t, Ordering::Relaxed);
            fresh = true;
        }
        if fun != 0 {
            NATIVE_FUN.fetch_or(fun, Ordering::Relaxed);
            fresh = true;
        }
        if world != 0 {
            NATIVE_WORLD.fetch_or(world, Ordering::Relaxed);
            fresh = true;
        }
        let stars = WANTED_SEEN.swap(0, Ordering::Relaxed);
        if stars >> 63 != 0 {
            tracing::info!(stars = stars as u32, "mod menu: wanted level after the change");
        }
        if waypoint {
            NATIVE_WAYPOINT.store(true, Ordering::Relaxed);
            fresh = true;
        }
        if ground {
            NATIVE_GROUND.store(true, Ordering::Relaxed);
            fresh = true;
        }
        if let Some((x, y, z)) = goto {
            NATIVE_GOTO[0].store(x.to_bits() as u64 | (y.to_bits() as u64) << 32, Ordering::Relaxed);
            NATIVE_GOTO[1].store(z.to_bits() as u64 | 1 << 63, Ordering::Relaxed);
            fresh = true;
        }
        if GROUND_SEEN[0].swap(0, Ordering::Relaxed) >> 63 != 0 {
            let at = |i: usize| { let v = GROUND_SEEN[i].load(Ordering::Relaxed); (v >> 32 & 1 != 0, f32::from_bits(v as u32)) };
            let ((f5, z5), (f50, z50)) = (at(1), at(2));
            tracing::info!(found_from_5m = f5, z_from_5m = z5, found_from_50m = f50, z_from_50m = z50, "mod menu: ground probe under the character");
        }
        let went = WAYPOINT_SEEN[0].load(Ordering::Relaxed);
        if went >> 63 != 0 {
            WAYPOINT_SEEN[0].store(0, Ordering::Relaxed);
            let w = |i: usize| f32::from_bits(WAYPOINT_SEEN[i].load(Ordering::Relaxed) as u32);
            let xy = WAYPOINT_SEEN[1].load(Ordering::Relaxed);
            let (x, y) = (f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32));
            let what = match went & 0xFF { 1 => "no waypoint", 2 => "on the ground", _ => "no ground found: 150 m up" };
            tracing::info!(what, x, y, z = w(2), falls_caught_before = SETTLE_FALLS.load(Ordering::Relaxed), "mod menu: waypoint teleport");
            larp_modmenu::set_spawn_status(match went & 0xFF { 1 => "NO WAYPOINT ON THE MAP", 2 => "TELEPORTED TO THE WAYPOINT", _ => "WAYPOINT : NO GROUND FOUND (PARACHUTE)" });
        }
        let dropped = DROP_SEEN[0].load(Ordering::Relaxed);
        if dropped >> 63 != 0 {
            DROP_SEEN[0].store(0, Ordering::Relaxed);
            tracing::info!(tag = format_args!("{:#010x}", dropped as u32), pickup = format_args!("{:#x} {:#x}", DROP_SEEN[1].load(Ordering::Relaxed), DROP_SEEN[2].load(Ordering::Relaxed)), "mod menu: weapon pickup made");
        }
        if check {
            // The list read here, on this thread (a file), before the title's thread walks it.
            let listed = larp_modmenu::weapons::weapons().len();
            tracing::info!(listed, "mod menu: weapon check asked");
            NATIVE_CHECK.store(true, Ordering::Relaxed);
            fresh = true;
        }
        if let Some((code, args)) = call {
            match find_native(image, self.image_size, code) {
                Some(at) => {
                    // Kinds, two bits a slot: 0 a word, 1 the character's first half, 2 the vehicle's, 3 a buffer's
                    // address (its number in the slot).
                    let (mut n, mut kinds) = (0usize, 0u32);
                    for a in &args {
                        match *a {
                            features::CallArg::Slot(v) => {
                                CALL_SLOTS[n].store(v, Ordering::Relaxed);
                                n += 1;
                            }
                            features::CallArg::Buffer(b) => {
                                CALL_SLOTS[n].store(b as u64, Ordering::Relaxed);
                                kinds |= 3 << (2 * n);
                                n += 1;
                            }
                            features::CallArg::Character | features::CallArg::Vehicle => {
                                let k = if matches!(a, features::CallArg::Character) { 1 } else { 2 };
                                kinds |= k << (2 * n);
                                n += 2;
                            }
                        }
                    }
                    CALL_KINDS.store(kinds, Ordering::Relaxed);
                    CALL_COUNT.store(n as u32, Ordering::Relaxed);
                    CALL_AT.store(at, Ordering::Relaxed);
                    tracing::info!(code = format_args!("{code:#018x}"), handler = format_args!("{:#x}", at - image), slots = n, args = ?args, "mod menu: native call asked");
                    fresh = true;
                }
                None => tracing::warn!(code = format_args!("{code:#018x}"), "mod menu: native call: no such native in this build"),
            }
        }
        let seen = GIVE_SEEN[0].load(Ordering::Relaxed);
        if seen >> 63 != 0 {
            GIVE_SEEN[0].store(0, Ordering::Relaxed);
            let w = |i: usize| GIVE_SEEN[i].load(Ordering::Relaxed);
            tracing::info!(
                collection = format_args!("{:#010x}", seen as u32),
                owner = format_args!("{:#010x}", w(1)),
                opened = w(2) != 0,
                status = format_args!("{:#010x}", w(3)),
                failed = w(3) == w(4),
                entries = w(5),
                adds = w(6) & 1 != 0,
                waiting = features::gives_waiting(),
                "mod menu: weapon give"
            );
        }
        if CALL_DONE.swap(false, Ordering::Relaxed) {
            let r: Vec<String> = CALL_RESULT.iter().map(|w| format!("{:#x}", w.load(Ordering::Relaxed))).collect();
            tracing::info!(result = %r[..4].join(" "), as_float = f32::from_bits(CALL_RESULT[0].load(Ordering::Relaxed) as u32), character = %r[4], vehicle = %r[5], "mod menu: native call done");
            // The buffers the call was given, as words (all 16).
            let used = CALL_BUFFERS_USED.swap(0, Ordering::Relaxed);
            for (i, b) in features::CALL_BUFFERS.iter().enumerate().filter(|(i, _)| used & 1 << i != 0) {
                let words: Vec<String> = b.iter().map(|w| format!("{:016x}", w.load(Ordering::Relaxed))).collect();
                tracing::info!(buffer = i, words = %words.join(" "), "mod menu: native call buffer");
            }
        }
        let held = CHECK_SEEN[0].load(Ordering::Relaxed);
        if held >> 63 != 0 {
            CHECK_SEEN[0].store(0, Ordering::Relaxed);
            let list = larp_modmenu::weapons::weapons();
            let names: Vec<&str> = list.iter().enumerate().filter(|(i, _)| *i < 63 && held & (1 << i) != 0).map(|(_, e)| e.label.as_str()).collect();
            tracing::info!(held = names.len(), of = list.len(), in_hand = format_args!("{:#010x}", CHECK_SEEN[1].load(Ordering::Relaxed)), names = names.join(", "), "mod menu: weapons the character has");
        }
        if OUTFIT_SEEN[0].load(Ordering::Relaxed) != 0 {
            let seen: Vec<String> = OUTFIT_SEEN.iter().map(|a| format!("{:#x}", a.swap(0, Ordering::Relaxed))).collect();
            tracing::info!(slot = %seen[0], index = %seen[1], active_before = %seen[2], active_after = %seen[3], wears_before = %seen[4], wears_after = %seen[5], "mod menu: outfit tried");
        }
        if once_more {
            tracing::info!(collection = ?collection.map(|c| format!("{c:#010x}")), equip = ?equip.map(|w| format!("{w:#010x}")), armour, up, "mod menu: natives asked once");
        }
        if inventory {
            let mut b = [0u8; INVENTORY_BYTES.len()];
            let known = read(image + INVENTORY_RVA, &mut b) && b == INVENTORY_BYTES;
            tracing::info!(known, code = hex(&b), "mod menu: the inventory getter (RVA 0x50ab0d0)");
            if known {
                PLAYER_PED_AT.store(image + PLAYER_PED_RVA, Ordering::Relaxed);
                INVENTORY_ASK.store(image + INVENTORY_RVA, Ordering::Relaxed);
                fresh = true;
            }
        }
        let inv = INVENTORY_AT.swap(0, Ordering::Relaxed);
        if inv != 0 {
            let mut head = [0u8; 0x80];
            let ok = read(inv, &mut head);
            let word = |o: usize| u64::from_le_bytes(head[o..o + 8].try_into().unwrap_or_default());
            let items = word(0x10) as usize;
            let mut first = [0u8; 0x100];
            let items_ok = items != 0 && read(items, &mut first);
            tracing::info!(
                at = format_args!("{inv:#x}"),
                ok,
                head = hex(&head),
                items = format_args!("{items:#x}"),
                first = if items_ok { hex(&first) } else { String::new() },
                "mod menu: the player's inventory"
            );
        }
        EMPTY_STREETS.store(streets, Ordering::Relaxed);
        let pending = NATIVE_ON.load(Ordering::Relaxed) | NATIVE_OFF.load(Ordering::Relaxed) != 0
            || NATIVE_REVIVE.load(Ordering::Relaxed)
            || NATIVE_HOUR.load(Ordering::Relaxed) != 0
            || NATIVE_WEATHER.load(Ordering::Relaxed) != 0
            || NATIVE_BODYGUARD.load(Ordering::Relaxed) != 0
            || SWAP_BACK.load(Ordering::Relaxed)
            || GUARD_MADE[1].load(Ordering::Relaxed) != 0
            || GUARD_EQUIP[3].load(Ordering::Relaxed) != 0
            || NATIVE_VGUN_THROW.load(Ordering::Relaxed)
            || VGUN_WAIT_SINCE.load(Ordering::Relaxed) != 0
            || NATIVE_GUARDS_AWAY.load(Ordering::Relaxed)
            || NATIVE_GUARD_ORDER.load(Ordering::Relaxed) != 0
            || NATIVE_RECRUIT.load(Ordering::Relaxed)
            || GUARD_COUNT.load(Ordering::Relaxed) != 0
            || POWER_LEVEL.load(Ordering::Relaxed) != 0
            || POWER_APPLIED.load(Ordering::Relaxed) != 0
            || WANTED_HOLD_UNTIL.load(Ordering::Relaxed) != 0
            || NATIVE_VEHICLE.load(Ordering::Relaxed) != 0
            || INVENTORY_ASK.load(Ordering::Relaxed) != 0
            || NATIVE_COLLECTION.load(Ordering::Relaxed) != 0
            || NATIVE_EQUIP.load(Ordering::Relaxed) != 0
            || NATIVE_ARMOUR.load(Ordering::Relaxed)
            || NATIVE_UP.load(Ordering::Relaxed)
            || NATIVE_OUTFIT.load(Ordering::Relaxed) != 0
            || NATIVE_GIVE.load(Ordering::Relaxed) != 0
            || features::gives_waiting() != 0
            || NATIVE_FORWARD.load(Ordering::Relaxed)
            || NATIVE_CHECK.load(Ordering::Relaxed)
            || NATIVE_DROP.load(Ordering::Relaxed) != 0
            || NATIVE_FUN.load(Ordering::Relaxed) != 0
            || NATIVE_WORLD.load(Ordering::Relaxed) != 0
            || METEORS_LEFT.load(Ordering::Relaxed) != 0
            || gojo_active()
            // Whether their panel can be asked for is looked at all the time (14/12).
            || larp_modmenu::controls::skin().is_some()
            // SUKUNA's techniques, Mahoraga and the wheel want every pass too (11/12: without this they were stepped
            // only when something else asked for a pass: effects and damage came two seconds late, in bursts).
            || sukuna_active()
            || NATIVE_WAYPOINT.load(Ordering::Relaxed)
            || NATIVE_GROUND.load(Ordering::Relaxed)
            || NATIVE_GOTO[1].load(Ordering::Relaxed) != 0
            || WAYPOINT_PASSES.load(Ordering::Relaxed) != 0
            || CALL_AT.load(Ordering::Relaxed) != 0
            || NATIVE_OUTFIT_APPLY.load(Ordering::Relaxed) != 0
            || NATIVE_LOOK.load(Ordering::Relaxed) != 0
            || LOOK_TEMP.load(Ordering::Relaxed) != 0
            || streets
            || EXTRA_ON.load(Ordering::Relaxed) != 0
            || EXTRA_DONE.load(Ordering::Relaxed) != 0
            || REVEAL_NEXT.load(Ordering::Relaxed) != 0
            || HELD_ON.load(Ordering::Relaxed) != 0
            || wanted != 0;
        if pending && (fresh || !self.natives_hooked || self.ticks % ARM_EVERY == 0) {
            self.hook_now();
            self.natives_hooked = true;
        } else if !pending && self.natives_hooked {
            self.natives_hooked = false;
            if self.hook_since.is_none() {
                self.release_hook();
            }
        }
        let runs = NATIVES_RUN.load(Ordering::Relaxed);
        if self.ticks % REPORT_EVERY == 0 && runs != self.natives_logged {
            tracing::info!(runs, no_player = NO_PLAYER.load(Ordering::Relaxed), no_script = NO_SCRIPT.load(Ordering::Relaxed), no_vehicle = NO_VEHICLE_SEEN.load(Ordering::Relaxed), streets, applied = format_args!("{wanted:#x}"), "mod menu: natives run");
            self.natives_logged = runs;
        }
    }

    /// A search that ended: its places that look like a health; up to [`SLOTS`] of them, all held.
    fn take_search(&mut self) {
        if !self.searching.as_ref().is_some_and(|s| s.is_finished()) {
            return;
        }
        let Some(found) = self.searching.take().and_then(|s| s.join().ok()) else { return };
        let tags = self.tags;
        let healths: Vec<(usize, Health)> =
            found.iter().filter_map(|&a| health_at(tags, a).map(|h| (a, h))).take(CANDIDATES).collect();
        for (a, h) in healths.iter().take(32) {
            tracing::info!(
                at = format_args!("{a:#x}"),
                health = h.now,
                max = h.max,
                before = h.before,
                after = h.after,
                kind = format_args!("{} {}", h.kind.0, h.kind.1),
                owner = format_args!("{:#x}", h.owner),
                "mod menu: a health found"
            );
        }
        tracing::info!(pointers = found.len(), healths = healths.len(), "mod menu: health search done");
        // The playable characters' structures (5 3) when there are no more of them than slots: no blow to take first.
        let playable: Vec<usize> = healths.iter().filter(|(_, h)| h.kind == PLAYABLE).map(|(a, _)| *a).collect();
        if !playable.is_empty() && playable.len() <= SLOTS {
            tracing::info!(targets = playable.len(), of = healths.len(), "mod menu: the playable characters' health (5 3), all held");
            self.targets = playable;
            return;
        }
        match healths.len() {
            0 => {
                self.fill = false;
                self.say("HEALTH : NOT FOUND (AGAIN IN 10 S)");
            }
            n if n <= SLOTS => {
                self.targets = healths.iter().map(|(a, _)| *a).collect();
                tracing::info!(targets = n, "mod menu: the playable characters' health, all held");
            }
            n => {
                self.candidates = healths.iter().map(|(a, h)| (*a, h.now)).collect();
                self.say(&format!("HEALTH : {n} CANDIDATES, TAKE A HIT"));
            }
        }
    }

    /// The player's health among more places than slots: the first that loses health.
    fn choose(&mut self) {
        if self.candidates.is_empty() {
            return;
        }
        let tags = self.tags;
        let mut chosen = None;
        self.candidates.retain_mut(|(a, last)| match health_at(tags, *a) {
            Some(h) => {
                if chosen.is_none() && h.now < *last - 0.5 {
                    chosen = Some(*a);
                }
                *last = h.now;
                true
            }
            None => false,
        });
        if chosen.is_none() && self.candidates.len() <= SLOTS && !self.candidates.is_empty() {
            self.targets = self.candidates.iter().map(|c| c.0).collect();
            self.candidates.clear();
        } else if let Some(a) = chosen {
            tracing::info!(at = format_args!("{a:#x}"), of = self.candidates.len(), "mod menu: the player's health");
            self.targets = vec![a];
            self.candidates.clear();
        }
    }

    /// The breakpoints on `at` (all 0: off) on every thread but this one, or on those started since.
    fn arm(&mut self, at: Watch) {
        if at != NONE {
            install();
        }
        let threads = threads();
        if at != self.armed_at {
            if at != NONE {
                for (i, &a) in at.iter().enumerate() {
                    // SAFETY: an f32 of the title's (read just now by the tick), read before the handler compares.
                    let now = if a == 0 { 0 } else { unsafe { std::ptr::read_volatile(a as *const u32) } };
                    LAST[i].store(now, Ordering::Relaxed);
                    WATCHED[i].store(a, Ordering::Relaxed);
                }
                ARMED_EVER.store(true, Ordering::Relaxed);
            }
            // Every thread set before is set again (or cleared).
            let old = std::mem::take(&mut self.armed);
            for id in old.into_iter().filter(|id| threads.contains(id)) {
                if set_watch(id, at) && at != NONE {
                    self.armed.push(id);
                }
            }
            self.armed_at = at;
            if at == NONE {
                for w in &WATCHED {
                    w.store(0, Ordering::Relaxed);
                }
                tracing::info!(undone = UNDONE.load(Ordering::Relaxed), "mod menu: god mode guard off");
                self.report();
                return;
            }
        }
        let fresh = self.armed.is_empty();
        let mut set = 0;
        let mut failed = 0;
        self.armed.retain(|id| threads.contains(id));
        for id in threads {
            if self.armed.contains(&id) {
                continue;
            }
            if set_watch(id, at) {
                self.armed.push(id);
                set += 1;
            } else {
                failed += 1;
            }
        }
        if fresh || failed > 0 {
            tracing::info!(watch = ?at, set, failed, threads = self.armed.len(), "mod menu: god mode guard on");
        }
    }

    /// The writers of the healths noted since the last report, to runtime.log.
    fn report(&mut self) {
        let total: u32 = SITE_HITS.iter().map(|h| h.load(Ordering::Relaxed)).sum();
        if total == self.reported {
            return;
        }
        self.reported = total;
        for i in 0..SITES {
            let rip = SITE_RIP[i].load(Ordering::Relaxed);
            if rip == 0 {
                break;
            }
            let lower = SITE_LOWER[i].load(Ordering::Relaxed);
            if self.logged[i] == lower {
                continue;
            }
            self.logged[i] = lower;
            let rva = rip.checked_sub(self.image).filter(|&r| r < self.image_size);
            let mut code = [0u8; 32];
            let code = if read(rip - 24, &mut code) { hex(&code) } else { String::new() };
            tracing::info!(
                rip = format_args!("{rip:#x}"),
                rva = format_args!("{}", rva.map_or_else(|| "outside the title".to_owned(), |r| format!("{r:#x}"))),
                hits = SITE_HITS[i].load(Ordering::Relaxed),
                lower,
                before = f32::from_bits(SITE_BEFORE[i].load(Ordering::Relaxed)),
                after = f32::from_bits(SITE_AFTER[i].load(Ordering::Relaxed)),
                code_before_rip_and_after = code,
                "mod menu: a writer of the health"
            );
        }
        let full = SITES_FULL.load(Ordering::Relaxed);
        let image = self.image;
        for i in 0..CALLERS {
            let caller = CALLER[i].load(Ordering::Relaxed);
            if caller == 0 {
                break;
            }
            let stack: Vec<String> = CALLER_STACK[i]
                .iter()
                .map(|w| w.load(Ordering::Relaxed))
                .filter(|&w| w != 0)
                .map(|w| format!("{:#x}", w - image))
                .collect();
            tracing::info!(
                caller_rva = format_args!("{:#x}", caller - image),
                hits = CALLER_HITS[i].load(Ordering::Relaxed),
                lowest = f32::from_bits(CALLER_LOWEST[i].load(Ordering::Relaxed)),
                then = stack.join(" "),
                "mod menu: a way to a lowering write of the health"
            );
        }
        tracing::info!(
            writes = total,
            undone = UNDONE.load(Ordering::Relaxed),
            registers = REGISTERS_SET.load(Ordering::Relaxed),
            registers_missed = REGISTERS_MISSED.load(Ordering::Relaxed),
            unnoted = full,
            deaths_stopped = DEATHS_STOPPED.load(Ordering::Relaxed),
            heals = HEALS.load(Ordering::Relaxed),
            "mod menu: health writes so far"
        );
    }

    fn say(&mut self, text: &str) {
        if self.status != text {
            text.clone_into(&mut self.status);
            larp_modmenu::set_game_status(text);
        }
    }
}

/// What lies around a health (see the module's notes).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Health {
    /// The two u32 at A-64 (5 and 3 for the playable characters).
    kind: (u32, u32),
    owner: u64,
    owner_again: u64,
    tags: Tags,
    before: f32,
    max: f32,
    after: f32,
    now: f32,
}

/// The health at `at` if the place still looks like one (both image pointers, a sane maximum and value).
fn health_at(tags: Tags, at: usize) -> Option<Health> {
    let mut bytes = [0u8; LEN];
    if at < SEARCH.0 + FROM || !read(at - FROM, &mut bytes) {
        return None;
    }
    let h = parse(&bytes);
    (h.tags == tags && looks_like_health(&h)).then_some(h)
}

/// The [`LEN`] bytes from `at - FROM`.
fn parse(b: &[u8; LEN]) -> Health {
    let d = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let f = |o: usize| f32::from_bits(d(o));
    let q = |o: usize| u64::from(d(o)) | u64::from(d(o + 4)) << 32;
    Health {
        kind: (d(0), d(4)),
        owner: q(16),
        owner_again: q(32),
        tags: Tags { first: q(24), second: q(40) },
        before: f(52),
        max: f(56),
        after: f(60),
        now: f(64),
    }
}

fn looks_like_health(h: &Health) -> bool {
    h.owner == h.owner_again
        && h.max.is_finite()
        && (1.0..=100_000.0).contains(&h.max)
        && h.now.is_finite()
        && h.now >= -100_000.0
        && h.now <= h.max * 4.0
}

/// Every 8-aligned place in the title's memory holding `tag`, plus `before`: places of a health.
fn search(tag: u64, before: usize) -> Vec<usize> {
    const CHUNK: usize = 1 << 20;
    let began = Instant::now();
    let mut found = Vec::new();
    let mut words = vec![0u64; CHUNK / 8];
    let mut scanned = 0usize;
    let mut at = SEARCH.0;
    while at < SEARCH.1 && found.len() < 4 * CANDIDATES {
        // SAFETY: plain data the query fills in.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query on an address of our own process.
        if unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let end = (info.BaseAddress as usize).saturating_add(info.RegionSize).min(SEARCH.1);
        if info.State == MEM_COMMIT && readable(info.Protect) {
            let mut p = at.max(info.BaseAddress as usize);
            while p < end {
                let n = CHUNK.min(end - p);
                // SAFETY: the buffer holds `n` bytes; a page that went away fails the read, not us.
                let bytes = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), n) };
                let got = read_some(p, bytes);
                scanned += got;
                for (i, w) in words[..got / 8].iter().enumerate() {
                    if *w == tag {
                        found.push(p + i * 8 + before);
                    }
                }
                p += n;
            }
        }
        at = end.max(at + 0x1000);
    }
    tracing::info!(
        mib = scanned >> 20,
        ms = began.elapsed().as_millis() as u64,
        found = found.len(),
        "mod menu: title memory searched for the health"
    );
    found
}

/// What can be read without a fault: committed, neither no-access nor a guard page.
fn readable(protect: u32) -> bool {
    const PAGE_GUARD: u32 = 0x100;
    protect & PAGE_GUARD == 0 && matches!(protect & 0xFF, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80)
}

/// Reads `buf.len()` bytes at `at`, or fails (a page that is not there): no fault either way.
fn read(at: usize, buf: &mut [u8]) -> bool {
    let mut got = 0usize;
    // SAFETY: our own process; the system checks the source and fills at most `buf.len()` bytes.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, buf.as_mut_ptr().cast(), buf.len(), &mut got) };
    ok != 0 && got == buf.len()
}

/// As many bytes at `at` as can be read, page by page past the first failure.
fn read_some(at: usize, buf: &mut [u8]) -> usize {
    if read(at, buf) {
        return buf.len();
    }
    let mut got = 0;
    for (i, page) in buf.chunks_mut(0x1000).enumerate() {
        if !read(at + i * 0x1000, page) {
            break;
        }
        got += page.len();
    }
    got
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SizeOfImage from the image's own headers.
fn image_size(image: usize) -> usize {
    let mut b = [0u8; 4];
    if !read(image + 0x3C, &mut b) {
        return 0;
    }
    let nt = image + u32::from_le_bytes(b) as usize;
    if !read(nt + 0x50, &mut b) {
        return 0;
    }
    u32::from_le_bytes(b) as usize
}

/// The threads of this process but the calling one.
fn threads() -> Vec<u32> {
    let mut out = Vec::new();
    // SAFETY: plain queries.
    let (pid, me) = unsafe { (GetCurrentProcessId(), GetCurrentThreadId()) };
    // SAFETY: a plain snapshot request, closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
        return out;
    }
    // SAFETY: plain data the calls fill in.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: a valid snapshot and a sized entry.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == pid && entry.th32ThreadID != me {
            out.push(entry.th32ThreadID);
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: the snapshot opened above.
    unsafe { CloseHandle(snapshot) };
    out
}

/// `GetThreadContext` wants a 16-byte aligned context.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

/// Slots 0 and 1 of the thread's debug registers on writes of 4 bytes at `at` (0: that slot off); the other
/// slots as they were. Nothing allocates or locks while the thread is suspended.
fn set_watch(id: u32, at: Watch) -> bool {
    // SAFETY: a thread of our own process, suspended only between the two calls below; the context is
    // plain data and only the debug registers are read and written.
    unsafe {
        let thread = OpenThread(THREAD_GET_CONTEXT | THREAD_SET_CONTEXT | THREAD_SUSPEND_RESUME, 0, id);
        if thread.is_null() {
            return false;
        }
        let mut context = Aligned(std::mem::zeroed());
        context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
        let mut ok = false;
        if SuspendThread(thread) != u32::MAX {
            if GetThreadContext(thread, &mut context.0) != 0 {
                let ([dr0, dr1], dr7) = watch_registers([context.0.Dr0, context.0.Dr1], context.0.Dr7, at);
                context.0.Dr0 = dr0;
                context.0.Dr1 = dr1;
                context.0.Dr7 = dr7;
                context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
                ok = SetThreadContext(thread, &context.0) != 0;
            }
            ResumeThread(thread);
        }
        CloseHandle(thread);
        ok
    }
}

/// Slot 2 of the thread's debug registers on executing `at` (0: off); the other slots as they were.
fn set_exec(id: u32, at: usize) -> bool {
    set_exec_slot(id, 2, at)
}

/// Slot 3 of the thread's debug registers on reads and writes of the 8 bytes at `at` (R/W3 = 11, LEN3 = 10).
fn set_read_watch(id: u32, at: usize) -> bool {
    // SAFETY: as in `set_watch`.
    unsafe {
        let thread = OpenThread(THREAD_GET_CONTEXT | THREAD_SET_CONTEXT | THREAD_SUSPEND_RESUME, 0, id);
        if thread.is_null() {
            return false;
        }
        let mut context = Aligned(std::mem::zeroed());
        context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
        let mut ok = false;
        if SuspendThread(thread) != u32::MAX {
            if GetThreadContext(thread, &mut context.0) != 0 {
                context.0.Dr3 = at as u64;
                context.0.Dr7 = (context.0.Dr7 & !slot_bits(3)) | read_watch_bits(WATCH_WRITES.load(Ordering::Relaxed));
                context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
                ok = SetThreadContext(thread, &context.0) != 0;
            }
            ResumeThread(thread);
        }
        CloseHandle(thread);
        ok
    }
}

/// DR7 bits of slot 3 on reads and writes (R/W3 = 11) or writes only (01) of 8 bytes: L3, LEN3 = 10.
const fn read_watch_bits(writes_only: bool) -> u64 {
    (1 << 6) | ((if writes_only { 0b01 } else { 0b11 }) << 28) | (0b10 << 30)
}

/// Slot `slot` (2 or 3) of the thread's debug registers on executing `at` (0: off); the other slots as they were.
fn set_exec_slot(id: u32, slot: usize, at: usize) -> bool {
    // SAFETY: as in `set_watch`.
    unsafe {
        let thread = OpenThread(THREAD_GET_CONTEXT | THREAD_SET_CONTEXT | THREAD_SUSPEND_RESUME, 0, id);
        if thread.is_null() {
            return false;
        }
        let mut context = Aligned(std::mem::zeroed());
        context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
        let mut ok = false;
        if SuspendThread(thread) != u32::MAX {
            if GetThreadContext(thread, &mut context.0) != 0 {
                let was = if slot == 3 { context.0.Dr3 } else { context.0.Dr2 };
                let (dr, dr7) = exec_registers_slot(was, context.0.Dr7, at, slot);
                if slot == 3 {
                    context.0.Dr3 = dr;
                } else {
                    context.0.Dr2 = dr;
                }
                context.0.Dr7 = dr7;
                context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
                ok = SetThreadContext(thread, &context.0) != 0;
            }
            ResumeThread(thread);
        }
        CloseHandle(thread);
        ok
    }
}

/// DR2 and DR7 for an execution breakpoint at `at` (R/W2 = 00, LEN2 = 00; 0: off), the other slots kept.
#[cfg(test)]
fn exec_registers(dr2: u64, dr7: u64, at: usize) -> (u64, u64) {
    exec_registers_slot(dr2, dr7, at, 2)
}

/// The same for slot `slot`: its address register and DR7 (local enable `L<slot>`, R/W and LEN 00).
fn exec_registers_slot(dr: u64, dr7: u64, at: usize, slot: usize) -> (u64, u64) {
    let bits = slot_bits(slot);
    let kept = dr7 & !bits;
    if at == 0 { (if dr7 & bits != 0 { 0 } else { dr }, kept) } else { (at as u64, kept | 1 << (2 * slot)) }
}

/// DR7 bits of slot `i`: its local enable, R/W and LEN.
const fn slot_bits(i: usize) -> u64 {
    (0b11 << (2 * i)) | (0xF << (16 + 4 * i))
}

/// Slot `i` enabled, on writes (R/W = 01) of 4 bytes (LEN = 11).
const fn slot_write4(i: usize) -> u64 {
    (1 << (2 * i)) | (0b01 << (16 + 4 * i)) | (0b11 << (18 + 4 * i))
}

/// DR0, DR1 and DR7 watching `at` (a 0: that slot off), slots 2 and 3 kept.
fn watch_registers(dr: [u64; SLOTS], dr7: u64, at: Watch) -> ([u64; SLOTS], u64) {
    let mut out = dr;
    let mut bits = dr7;
    for i in 0..SLOTS {
        let was_on = dr7 & slot_bits(i) != 0;
        bits &= !slot_bits(i);
        if at[i] != 0 {
            out[i] = at[i] as u64;
            bits |= slot_write4(i);
        } else if was_on {
            out[i] = 0;
        }
    }
    (out, bits)
}

/// The handler of the breakpoints, first of the process's: notes the write and, guard on, puts the maximum
/// back when a health was left lower.
/// Breakpoints met at the natives' place before it moved (handled; logged).
static STALE_STEPS: AtomicU32 = AtomicU32::new(0);

fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the handler only reads the exception and the watched healths and writes the latter.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(on_step));
    });
}

unsafe extern "system" fn on_step(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: the system passes the exception being dispatched.
    let r = unsafe { &*(*info).ExceptionRecord };
    if r.ExceptionCode != EXCEPTION_SINGLE_STEP as NTSTATUS || !ARMED_EVER.load(Ordering::Relaxed) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    // SAFETY: as above.
    let context = unsafe { &mut *(*info).ContextRecord };
    let hook = HOOK_AT.load(Ordering::Relaxed);
    if hook != 0 && context.Rip as usize == hook {
        let script = SCRIPT_AT.load(Ordering::Relaxed);
        IN_SCRIPT.store(script != 0 && hook == script, Ordering::Relaxed);
        on_cheat_pass();
        // RF: the instruction runs once without trapping again.
        context.EFlags |= 0x1_0000;
        context.Dr6 = 0;
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    // A breakpoint of the place before: the natives' place moved (a game cheat asked for again and again moved it between
    // the script's PLAYER_PED_ID and the cheat processing) while this thread ran towards the old one, still armed on it.
    // Left unhandled, it crashed the title (the player's session 2026-12-01_20-48-25: single step at 0x4504480 right
    // after a move to 0x1bae8a0). Ours: taken off this thread, the instruction run as it is.
    let image = IMAGE.0.load(Ordering::Relaxed);
    let rip = context.Rip as usize;
    if image != 0 && (rip == image + PLAYER_PED_ID_RVA || rip == image + CHEATS_RVA) {
        for (n, dr) in [&mut context.Dr0, &mut context.Dr1, &mut context.Dr2, &mut context.Dr3].into_iter().enumerate() {
            if *dr as usize == rip {
                *dr = 0;
                context.Dr7 &= !(3u64 << (2 * n));
            }
        }
        context.EFlags |= 0x1_0000;
        context.Dr6 = 0;
        STALE_STEPS.fetch_add(1, Ordering::Relaxed);
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    let watched = READ_WATCH.load(Ordering::Relaxed);
    if watched != 0 && context.Dr6 & 0b1000 != 0 {
        note_read(context.Rip as usize, context.Rsp as usize);
        context.Dr6 = 0;
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    let death = DEATH_AT.load(Ordering::Relaxed);
    if death != 0 && context.Rip as usize == death {
        if GOD_ON.load(Ordering::Relaxed) && is_player(context.Rcx as usize) {
            // The decision answered no as by its own `ret`: al 0, back to the caller.
            // SAFETY: the return address the caller pushed, on the interrupted thread's stack.
            let back = unsafe { std::ptr::read_volatile(context.Rsp as *const u64) };
            heal(context.Rcx as usize);
            context.Rax &= !0xFF;
            context.Rip = back;
            context.Rsp += 8;
            DEATHS_STOPPED.fetch_add(1, Ordering::Relaxed);
        } else {
            context.EFlags |= 0x1_0000;
        }
        context.Dr6 = 0;
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    let slots = our_slots(context.Dr6);
    if slots == 0 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    for i in (0..SLOTS).filter(|i| slots & (1 << i) != 0) {
        let at = WATCHED[i].load(Ordering::Relaxed);
        if at == 0 {
            continue;
        }
        // SAFETY: a health written just now by this thread (or, without status bits, watched and held): there,
        // aligned.
        let now = unsafe { std::ptr::read_volatile(at as *const u32) };
        let before = LAST[i].swap(now, Ordering::Relaxed);
        if now == before {
            continue;
        }
        note(context.Rip as usize, before, now);
        if GUARD.load(Ordering::Relaxed) {
            // SAFETY: the maximum is in the same structure, 8 bytes before.
            let max = unsafe { std::ptr::read_volatile((at - MAX_BEFORE) as *const f32) };
            if undo(f32::from_bits(now), max) {
                LAST[i].store(max.to_bits(), Ordering::Relaxed);
                UNDONE.fetch_add(1, Ordering::Relaxed);
                if GOD_ON.load(Ordering::Relaxed) {
                    HEAL_PENDING.store(true, Ordering::Relaxed);
                }
                // SAFETY: as above. (This write traps again, at full health: nothing undone that time.)
                unsafe { std::ptr::write_volatile(at as *mut f32, max) };
                let known = KNOWN_WRITE.load(Ordering::Relaxed);
                if known != 0 && context.Rip as usize == known {
                    note_callers(context.Rsp as usize, f32::from_bits(now));
                }
                if known != 0 && context.Rip as usize == known && SET_REGISTERS.load(Ordering::Relaxed) {
                    if set_copies(context, max) {
                        REGISTERS_SET.fetch_add(1, Ordering::Relaxed);
                    } else {
                        REGISTERS_MISSED.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
    }
    context.Dr6 = 0;
    EXCEPTION_CONTINUE_EXECUTION
}

/// At each pass of the title through its cheat processing (its thread): the model asked for, then waited for,
/// then the cheat run and the request released; without a model step, the cheat at once.
fn on_cheat_pass() {
    run_natives();
    if IN_SCRIPT.load(Ordering::Relaxed) {
        // Not in a script's call: the title asserts there on a model request (see `hook_now`); they wait for the
        // cheat processing, where the breakpoint goes back while they wait.
        return;
    }
    if HEAL_PENDING.swap(false, Ordering::Relaxed) && GOD_ON.load(Ordering::Relaxed) {
        let at = PLAYER_PED_AT.load(Ordering::Relaxed);
        // SAFETY: the title's pointer to the player's character, in its image.
        heal(if at == 0 { 0 } else { unsafe { std::ptr::read_volatile(at as *const usize) } });
    }
    let fns: [usize; 4] = std::array::from_fn(|i| MODEL_FNS[i].load(Ordering::Relaxed));
    match STAGE.load(Ordering::Acquire) {
        ASK if fns.iter().all(|&f| f != 0) => {
            // SAFETY: the title's model functions, checked against this build, called as its vehicle function
            // calls them, on its thread.
            unsafe {
                let lookup = std::mem::transmute::<usize, extern "C" fn(u64, *mut u32, u64)>(fns[0]);
                let request = std::mem::transmute::<usize, extern "C" fn(*mut u64, u32) -> *mut u64>(fns[1]);
                let mut index = NO_MODEL;
                lookup(MODEL_HASH.load(Ordering::Relaxed), &mut index, 0);
                if !index & NO_MODEL == 0 {
                    STAGE.store(UNKNOWN_MODEL, Ordering::Release);
                    return;
                }
                REQUEST.store(0, Ordering::Relaxed);
                request(REQUEST.as_ptr(), index);
            }
            STAGE.store(LOADING, Ordering::Release);
        }
        LOADING => {
            // SAFETY: as above, on the request made at an earlier pass.
            unsafe {
                let loaded = std::mem::transmute::<usize, extern "C" fn(*mut u64) -> u8>(fns[2]);
                let release = std::mem::transmute::<usize, extern "C" fn(*mut u64)>(fns[3]);
                if loaded(REQUEST.as_ptr()) != 0 {
                    run_pending_cheat();
                    if !MODEL_KEEP.swap(false, Ordering::Relaxed) {
                        release(REQUEST.as_ptr());
                    }
                    STAGE.store(RAN, Ordering::Release);
                } else if LOAD_SEEN.fetch_add(1, Ordering::Relaxed) >= LOAD_PASSES {
                    release(REQUEST.as_ptr());
                    STAGE.store(NOT_LOADED, Ordering::Release);
                }
            }
        }
        IDLE => run_pending_cheat(),
        _ => {}
    }
}

/// Whether these bytes are the start of the handler of the native of this code (see [`NATIVES`]).
fn is_native(bytes: &[u8], code: u64) -> bool {
    let starts = bytes.windows(4).take(0x20).any(|w| w == [0x83, 0x79, 0x10, 0x00]);
    let mut tells = [0u8; 13];
    tells[..2].copy_from_slice(&[0x48, 0xB9]);
    tells[2..10].copy_from_slice(&code.to_le_bytes());
    tells[10..].copy_from_slice(&[0x48, 0x89, 0x08]);
    starts && bytes.windows(tells.len()).any(|w| w == tells)
}

/// The handler of the native of this code in the image (its identification branch, then the native's start before
/// it, checked as [`NATIVES`]' are), read in chunks of the mapped image.
fn find_native(image: usize, size: usize, code: u64) -> Option<usize> {
    let mut tells = [0u8; 13];
    tells[..2].copy_from_slice(&[0x48, 0xB9]);
    tells[2..10].copy_from_slice(&code.to_le_bytes());
    tells[10..].copy_from_slice(&[0x48, 0x89, 0x08]);
    let mut chunk = vec![0u8; 1 << 20];
    let mut at = image + 0x1000;
    while at < image + size {
        let n = chunk.len().min(image + size - at);
        if read(at, &mut chunk[..n]) {
            if let Some(p) = chunk[..n].windows(tells.len()).position(|w| w == tells) {
                let found = at + p;
                // The native's start: the nearest `cmp dword ptr [rcx+10h], 0` before, at most 0x400 bytes back, its
                // function's first byte after the `int 3` padding before it.
                let mut back = [0u8; 0x420];
                let from = found - back.len();
                if !read(from, &mut back) {
                    return None;
                }
                let cmp = back.windows(4).rposition(|w| w == [0x83, 0x79, 0x10, 0x00])?;
                let start = (0..=cmp).rev().find(|&k| k == 0 || back[k - 1] == 0xCC)?;
                let handler = from + start;
                let mut head = [0u8; 0x100];
                return (read(handler, &mut head) && {
                    study::as_before(handler, &mut head);
                    is_native(&head, code)
                })
                .then_some(handler);
            }
        }
        at += n.saturating_sub(tells.len()).max(1);
    }
    None
}

/// Native `i` of [`NATIVES`] called with these argument slots (on the title's thread: the handler takes the
/// title's lock of its natives itself); its result's first four words, or `None` when it is not this build's.
fn native(i: usize, args: &[u64]) -> Option<[u64; 4]> {
    let f = NATIVE_AT[i].load(Ordering::Relaxed);
    // Sixteen slots: CREATE_PICKUP reads up to +0x58, CREATE_PED up to +0x60 (with twelve it read what lay after them:
    // the creations of sessions 2026-11-30_20-22-19 and 20-31-34_auto crashed); the slots after the arguments are 0.
    if f == 0 || args.len() > 16 {
        return None;
    }
    let mut slots = [0u64; 16];
    slots[..args.len()].copy_from_slice(args);
    let mut result = [0u64; 4];
    let mut call = NativeCall { args: slots.as_mut_ptr(), result: result.as_mut_ptr(), count: args.len() as u32, zero: 0 };
    // SAFETY: a handler of the title's natives checked against this build (Windows x64 convention, the call's
    // address in rcx), given the slots it reads and room for what it writes, as the title's scripts call it.
    let handler = unsafe { std::mem::transmute::<usize, extern "C" fn(*mut NativeCall)>(f) };
    let was = study::OURS.with(|o| o.replace(true));
    let timed = larp_modmenu::perf::time(larp_modmenu::perf::Part::Natives);
    handler(&mut call);
    drop(timed);
    study::OURS.with(|o| o.set(was));
    NATIVES_RUN.fetch_add(1, Ordering::Relaxed);
    Some(result)
}

/// LOCAL (study, `LARP_MOD_NATIVE_STUDY=1`, off by default): how the title's own scripts call the natives that set
/// characters up for a fight (combat and flee attributes, combat styles, relationships, combat tasks), recorded from
/// detours on their handlers, so that the bodyguards are set up as this title does it rather than with GTA V's values
/// (the player, 01/12: "on est pas dans GTA 5, c'est le 6: trouve un moyen de traduire"). Each handler's first
/// instructions (12 to 15 bytes, checked against this build) are moved to a trampoline and replaced by a jump to a
/// recorder that notes the arguments (not those of our own calls), the character's model and the running script, then
/// runs the handler. Each new combination is logged once ("mod menu: title's call").
mod study {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
    use std::sync::Mutex;

    thread_local! {
        /// Inside one of our own native calls (not the title's).
        pub(super) static OURS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// A handler studied: its name, RVA, the bytes its first instructions must be (moved whole), whether its first
    /// two slots are a character (its model logged), and the slots logged after it.
    struct Entry {
        name: &'static str,
        rva: usize,
        head: &'static [u8],
        character: bool,
        slots: &'static [usize],
    }
    const A: &[u8] = &[0x56, 0x57, 0x48, 0x83, 0xEC]; // push rsi; push rdi; sub rsp, imm8 (+ cmp [rcx+0x10], 0; mov rsi, rcx)
    const ENTRIES: [Entry; 16] = [
        Entry { name: "TASK_COMBAT_PED", rva: 0x044C_4990, head: A, character: true, slots: &[4, 5, 6, 7] },
        Entry { name: "SET_PED_COMBAT_ATTRIBUTES", rva: 0x03CD_7A40, head: A, character: true, slots: &[2, 3] },
        Entry { name: "SET_PED_FLEE_ATTRIBUTES", rva: 0x04BD_8D60, head: A, character: true, slots: &[2, 3] },
        Entry { name: "SET_PED_COMBAT_ABILITY", rva: 0x03CD_79C0, head: &[0x56, 0x48, 0x83, 0xEC], character: true, slots: &[2] },
        Entry { name: "_SET_PED_COMBAT_BEHAVIOUR", rva: 0x03CD_7AC0, head: &[0x56, 0x48, 0x83, 0xEC], character: true, slots: &[2] },
        Entry { name: "_SET_PED_COMBAT_GOAL", rva: 0x03CD_7B40, head: &[0x56, 0x48, 0x83, 0xEC], character: true, slots: &[2] },
        Entry { name: "_SET_PED_COMBAT_ATTRIBUTE_HASH", rva: 0x03CD_7BC0, head: &[0x56, 0x48, 0x83, 0xEC], character: true, slots: &[2] },
        Entry { name: "_SET_PED_COMBAT_INFO", rva: 0x03CD_7C40, head: &[0x56, 0x48, 0x83, 0xEC], character: true, slots: &[2] },
        Entry { name: "SET_PED_COMBAT_MOVEMENT", rva: 0x03CD_7CC0, head: &[0x56, 0x48, 0x83, 0xEC], character: true, slots: &[2] },
        Entry { name: "SET_PED_COMBAT_RANGE", rva: 0x03CD_7D40, head: &[0x56, 0x48, 0x83, 0xEC], character: true, slots: &[2] },
        Entry { name: "_SET_PED_COMBAT_STYLE_MOD", rva: 0x03CD_7DC0, head: &[0x56, 0x48, 0x83, 0xEC, 0x40, 0xC5, 0xF8, 0x29, 0x74, 0x24, 0x30, 0x83, 0x79, 0x10, 0x00], character: true, slots: &[2, 3] },
        Entry { name: "_SET_PED_COMBAT_STYLE", rva: 0x03CD_7E50, head: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x48, 0xC5, 0xF8, 0x29, 0x74, 0x24, 0x30], character: true, slots: &[2, 3, 4] },
        Entry { name: "SET_RELATIONSHIP_BETWEEN_GROUPS", rva: 0x04BD_B410, head: A, character: false, slots: &[0, 1, 2] },
        Entry { name: "SET_PED_CONFIG_FLAG", rva: 0x04BD_8670, head: A, character: true, slots: &[2, 3] },
        Entry { name: "TASK_COMBAT_HATED_TARGETS", rva: 0x044C_4890, head: A, character: true, slots: &[4, 5, 6, 7, 8, 9] },
        Entry { name: "SET_BLOCKING_OF_NON_TEMPORARY_EVENTS", rva: 0x04BD_5CB0, head: A, character: true, slots: &[2] },
    ];
    /// How many bytes are moved: the head plus, for the two forms of `A` and its one-push variant, the
    /// `cmp dword [rcx+0x10], 0; mov rsi, rcx` that follows (the flags stay for the `js` after it).
    fn moved(e: &Entry) -> usize {
        match e.head.len() {
            5 => 13,
            4 => 12,
            n => n,
        }
    }

    static TRAMPOLINES: [AtomicUsize; 16] = [const { AtomicUsize::new(0) }; 16];
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    pub(super) static RECORDED: AtomicU32 = AtomicU32::new(0);
    static SEEN: Mutex<Option<HashMap<(usize, u64, u32, [u64; 6]), u32>>> = Mutex::new(None);
    static PENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());

    extern "C" fn detour<const N: usize>(call: *mut super::NativeCall) {
        if !OURS.with(|o| o.get()) {
            record(N, call);
        }
        // SAFETY: the trampoline made for this handler (its moved instructions, then a jump back into it).
        let f = unsafe { std::mem::transmute::<usize, extern "C" fn(*mut super::NativeCall)>(TRAMPOLINES[N].load(Ordering::Relaxed)) };
        f(call);
    }
    const DETOURS: [extern "C" fn(*mut super::NativeCall); 16] = [
        detour::<0>, detour::<1>, detour::<2>, detour::<3>, detour::<4>, detour::<5>, detour::<6>, detour::<7>,
        detour::<8>, detour::<9>, detour::<10>, detour::<11>, detour::<12>, detour::<13>, detour::<14>, detour::<15>,
    ];

    fn record(n: usize, call: *mut super::NativeCall) {
        let e = &ENTRIES[n];
        // SAFETY: the title's own call block (its arguments' address first), as the handler reads it.
        let args = unsafe { (*call).args } as usize;
        if args == 0 {
            return;
        }
        let mut raw = [0u8; 8 * 10];
        if !super::read(args, &mut raw) {
            return;
        }
        let slot = |i: usize| u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap_or_default());
        let model = if e.character {
            let (c0, c1) = (slot(0), slot(1));
            OURS.with(|o| o.set(true));
            let m = super::native(super::N_ENTITY_MODEL, &[c0, c1]).map_or(0, |r| r[0]);
            OURS.with(|o| o.set(false));
            m
        } else {
            0
        };
        let mut values = [0u64; 6];
        for (v, &i) in values.iter_mut().zip(e.slots) {
            *v = slot(i);
        }
        let script = super::current_script_id();
        let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
        let map = seen.get_or_insert_with(HashMap::new);
        if map.len() >= 4_000 {
            return;
        }
        let count = map.entry((n, model, script, values)).or_insert(0);
        *count += 1;
        if *count == 1 {
            let shown: Vec<String> = values[..e.slots.len()].iter().map(|v| format!("{v:#x}")).collect();
            let line = format!("{} script={script} model={model:#018x} args=[{}]", e.name, shown.join(", "));
            drop(seen);
            PENDING.lock().unwrap_or_else(|p| p.into_inner()).push(line);
            RECORDED.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The flee task's Clone (its vtable at RVA 0x6278F50, slot 140 at 0x62793B0, the function at 0x26A6910): the title
    /// clones a flee task to give one to a character; a detour in that slot records who asked (the stack's return
    /// addresses in the image), to find the code that decides a fight's flight (no direct creation of a flee task in a
    /// fight was found in the code: the player, 01/12, wants the guards forbidden to flee).
    const FLEE_CLONE_SLOT: usize = 0x0627_93B0;
    const FLEE_CLONE_FN: usize = 0x026A_6910;
    static FLEE_CLONE: AtomicUsize = AtomicUsize::new(0);
    static IMAGE_AT: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn flee_clone(this: usize) -> usize {
        use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
        let image = IMAGE_AT.load(Ordering::Relaxed);
        let mut frames = [std::ptr::null_mut(); 14];
        // SAFETY: our own array of frames.
        let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
        let rvas: Vec<usize> = frames[..n].iter().map(|&f| f as usize).filter(|&a| a > image && a < image + 0x0800_0000).map(|a| a - image).collect();
        let mut key = [0u64; 6];
        for (k, r) in key.iter_mut().zip(&rvas) {
            *k = *r as u64;
        }
        {
            let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
            let map = seen.get_or_insert_with(HashMap::new);
            let count = map.entry((99, 0, 0, key)).or_insert(0);
            *count += 1;
            if *count == 1 {
                let shown: Vec<String> = rvas.iter().map(|r| format!("{r:#x}")).collect();
                drop(seen);
                PENDING.lock().unwrap_or_else(|p| p.into_inner()).push(format!("FLEE_TASK_CLONE stack=[{}]", shown.join(", ")));
                RECORDED.fetch_add(1, Ordering::Relaxed);
            }
        }
        // SAFETY: the title's own Clone, kept from the slot.
        let f = unsafe { std::mem::transmute::<usize, extern "C" fn(usize) -> usize>(FLEE_CLONE.load(Ordering::Relaxed)) };
        f(this)
    }

    /// The flee task's Clone slot pointed at the recorder (checked: it held the title's Clone).
    fn hook_flee_clone(image: usize) -> bool {
        use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
        let slot = image + FLEE_CLONE_SLOT;
        let mut was = [0u8; 8];
        if !super::read(slot, &mut was) || u64::from_le_bytes(was) as usize != image + FLEE_CLONE_FN {
            return false;
        }
        IMAGE_AT.store(image, Ordering::Relaxed);
        FLEE_CLONE.store(image + FLEE_CLONE_FN, Ordering::Relaxed);
        let mut old = 0u32;
        // SAFETY: the vtable's 8-byte slot in the title's read-only data, checked above, made writable for one aligned
        // store and put back.
        unsafe {
            if VirtualProtect(slot as *const _, 8, PAGE_READWRITE, &mut old) == 0 {
                return false;
            }
            (*(slot as *const std::sync::atomic::AtomicUsize)).store(flee_clone as *const () as usize, Ordering::SeqCst);
            let mut ignored = 0u32;
            VirtualProtect(slot as *const _, 8, old, &mut ignored);
        }
        true
    }

    /// Lucia's running tasks (read in her tasks component, session 2026-12-01_21-29-48: types 0xDD, 0xFB, 0xC9 beside
    /// two events) are given by cloning, as the flee task is (Clone in slot 140 of each vtable: 0xDD's at RVA 0x627FC10,
    /// 0xC9's at 0x62748A0, 0xFB's at 0x6268A40). Their Clone slots record who asks (the stack's return addresses in the
    /// image), to find the title's code that drives her (the player, 02/12: "je veux un copier-coller de Lucia"; she is
    /// the second protagonist, run by the title's partner code, and no native creates these tasks).
    const TASK_VTABLES: [(usize, u32); 3] = [(0x0627_FC10, 0xDD), (0x0627_48A0, 0xC9), (0x0626_8A40, 0xFB)];
    static TASK_CLONES: [(AtomicUsize, AtomicUsize); 3] = [const { (AtomicUsize::new(0), AtomicUsize::new(0)) }; 3];

    extern "C" fn task_clone(this: usize) -> usize {
        use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
        let mut vtable = [0u8; 8];
        let vt = if super::read(this, &mut vtable) { u64::from_le_bytes(vtable) as usize } else { 0 };
        let Some(k) = TASK_CLONES.iter().position(|(v, _)| v.load(Ordering::Relaxed) == vt) else {
            return 0;
        };
        let image = IMAGE_AT.load(Ordering::Relaxed);
        let mut frames = [std::ptr::null_mut(); 16];
        // SAFETY: our own array of frames.
        let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
        let rvas: Vec<usize> = frames[..n].iter().map(|&f| f as usize).filter(|&a| a > image && a < image + 0x0800_0000).map(|a| a - image).collect();
        let mut key = [0u64; 6];
        for (slot, r) in key.iter_mut().zip(&rvas) {
            *slot = *r as u64;
        }
        {
            let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
            let map = seen.get_or_insert_with(HashMap::new);
            let count = map.entry((98, k as u64, 0, key)).or_insert(0);
            *count += 1;
            if *count == 1 || count.is_power_of_two() {
                let shown: Vec<String> = rvas.iter().map(|r| format!("{r:#x}")).collect();
                let times = *count;
                drop(seen);
                PENDING.lock().unwrap_or_else(|p| p.into_inner()).push(format!(
                    "TASK_CLONE type={:#x} times={times} stack=[{}]",
                    TASK_VTABLES[k].1,
                    shown.join(", ")
                ));
                RECORDED.fetch_add(1, Ordering::Relaxed);
            }
        }
        // SAFETY: the title's own Clone of that vtable, kept from its slot.
        let f = unsafe { std::mem::transmute::<usize, extern "C" fn(usize) -> usize>(TASK_CLONES[k].1.load(Ordering::Relaxed)) };
        f(this)
    }

    /// Each task vtable's Clone slot pointed at the recorder (checked: it held a function of the image's code).
    fn hook_task_clones(image: usize) -> u32 {
        use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
        IMAGE_AT.store(image, Ordering::Relaxed);
        let mut done = 0;
        for (k, &(vt, _)) in TASK_VTABLES.iter().enumerate() {
            let slot = image + vt + 140 * 8;
            let mut was = [0u8; 8];
            if !super::read(slot, &mut was) {
                continue;
            }
            let was = u64::from_le_bytes(was) as usize;
            if was <= image + 0x1000 || was >= image + 0x0600_0000 {
                continue;
            }
            TASK_CLONES[k].1.store(was, Ordering::Relaxed);
            TASK_CLONES[k].0.store(image + vt, Ordering::Relaxed);
            let mut old = 0u32;
            // SAFETY: the vtable's 8-byte slot in the title's read-only data, checked above, made writable for one aligned
            // store and put back.
            unsafe {
                if VirtualProtect(slot as *const _, 8, PAGE_READWRITE, &mut old) == 0 {
                    continue;
                }
                (*(slot as *const AtomicUsize)).store(task_clone as *const () as usize, Ordering::SeqCst);
                let mut ignored = 0u32;
                VirtualProtect(slot as *const _, 8, old, &mut ignored);
            }
            done += 1;
        }
        done
    }

    /// The wide study (the player, 01/12: copy all of Lucia's doings, following, running, getting in the car, drawing
    /// her weapon): every native of `study-natives.tsv` beside the garments file (hash, handler RVA, prologue form A or
    /// B, name; the entity-first natives of the character, task, entity, weapon... families, local data) gets a relay
    /// that passes its number to one recorder; the recorder keeps the calls whose first or second argument is Lucia (her
    /// handle found in the character pool every 2 s), each new combination logged once ("LUCIA <native> ...").
    pub(super) static LUCIA: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    static WIDE: std::sync::OnceLock<(Vec<String>, Vec<usize>)> = std::sync::OnceLock::new();
    static WIDE_SEEN: Mutex<Option<HashMap<(u32, u8, [u64; 6]), u32>>> = Mutex::new(None);
    pub(super) static WIDE_RECORDED: AtomicU32 = AtomicU32::new(0);
    /// The first 16 bytes of each handler the wide study detoured, as they were: the natives' table is checked by the
    /// handlers' bytes, and with the study put in first 78 of 161 were not recognized (CREATE_PED among them: no
    /// bodyguard came, session 2026-12-02_04-47-38).
    static ORIGINALS: Mutex<Option<HashMap<usize, [u8; 16]>>> = Mutex::new(None);

    /// `bytes` (read at `at`) with a detoured handler's first 16 bytes put back as they were.
    pub(super) fn as_before(at: usize, bytes: &mut [u8]) {
        let originals = ORIGINALS.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(head) = originals.as_ref().and_then(|m| m.get(&at)) {
            let n = bytes.len().min(16);
            bytes[..n].copy_from_slice(&head[..n]);
        }
    }

    extern "C" fn wide_recorder(call: *mut super::NativeCall, index: u32) {
        let Some((names, trampolines)) = WIDE.get() else { return };
        if !OURS.with(|o| o.get()) {
            let (l0, l1) = (LUCIA[0].load(Ordering::Relaxed), LUCIA[1].load(Ordering::Relaxed));
            // SAFETY: the title's own call block, as the handler reads it.
            let args = unsafe { (*call).args } as usize;
            let mut raw = [0u8; 8 * 10];
            if l0 | l1 != 0 && args != 0 && super::read(args, &mut raw) {
                let slot = |i: usize| u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap_or_default());
                let at = if (slot(0), slot(1)) == (l0, l1) {
                    Some(0u8)
                } else if (slot(2), slot(3)) == (l0, l1) {
                    Some(2u8)
                } else {
                    None
                };
                if let Some(at) = at {
                    let mut values = [0u64; 6];
                    let rest: Vec<usize> = (0..8).filter(|&i| i != at as usize && i != at as usize + 1).take(6).collect();
                    for (v, &i) in values.iter_mut().zip(&rest) {
                        *v = slot(i);
                    }
                    let mut seen = WIDE_SEEN.lock().unwrap_or_else(|p| p.into_inner());
                    let map = seen.get_or_insert_with(HashMap::new);
                    if map.len() < 20_000 {
                        let count = map.entry((index, at, values)).or_insert(0);
                        *count += 1;
                        if *count == 1 {
                            let shown: Vec<String> = values.iter().map(|v| format!("{v:#x}")).collect();
                            let name = names.get(index as usize).map_or("?", |s| s.as_str());
                            let script = super::current_script_id();
                            drop(seen);
                            PENDING.lock().unwrap_or_else(|p| p.into_inner()).push(format!(
                                "LUCIA {name} script={script} lucia_at_slot={at} other_slots=[{}]",
                                shown.join(", ")
                            ));
                            WIDE_RECORDED.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }
        }
        if let Some(&t) = trampolines.get(index as usize) {
            // SAFETY: this handler's trampoline (its moved instructions, then a jump back into it).
            let f = unsafe { std::mem::transmute::<usize, extern "C" fn(*mut super::NativeCall)>(t) };
            f(call);
        }
    }

    /// The wide study's relays put in (each handler checked: 16-aligned, form A or B as listed); how many.
    fn install_wide(image: usize) -> u32 {
        use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualProtect};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let Some(path) = std::env::var_os("LARP_MOD_MENU_GARMENTS").map(|g| std::path::PathBuf::from(g).with_file_name("study-natives.tsv")) else {
            return 0;
        };
        let Ok(text) = std::fs::read_to_string(path) else { return 0 };
        let mut wanted: Vec<(usize, usize, String)> = Vec::new();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 4 {
                continue;
            }
            let Ok(rva) = usize::from_str_radix(f[1], 16) else { continue };
            let len = match f[2] {
                "A" => 13,
                "B" => 12,
                _ => continue,
            };
            wanted.push((rva, len, f[3].to_owned()));
            if wanted.len() >= 4096 {
                break;
            }
        }
        // Each entry: 32 bytes of trampoline, then 32 of relay.
        // SAFETY: pages of our own for the trampolines and relays.
        let page = unsafe { VirtualAlloc(std::ptr::null(), wanted.len() * 64 + 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
        if page == 0 {
            return 0;
        }
        let mut names = Vec::with_capacity(wanted.len());
        let mut trampolines = Vec::with_capacity(wanted.len());
        let mut patches: Vec<(usize, [u8; 16], [u8; 16])> = Vec::new();
        for (rva, len, name) in wanted {
            let at = image + rva;
            let mut code = [0u8; 16];
            let head_ok = super::read(at, &mut code)
                && at & 15 == 0
                && if len == 13 {
                    code[..5] == [0x56, 0x57, 0x48, 0x83, 0xEC] && code[6..13] == [0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE]
                } else {
                    code[..4] == [0x56, 0x48, 0x83, 0xEC] && code[5..12] == [0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE]
                };
            if !head_ok {
                continue;
            }
            let index = names.len();
            let tramp = page + index * 64;
            let relay = tramp + 32;
            let mut t = Vec::with_capacity(32);
            t.extend_from_slice(&code[..len]);
            t.extend_from_slice(&[0x48, 0xB8]);
            t.extend_from_slice(&((at + len) as u64).to_le_bytes());
            t.extend_from_slice(&[0xFF, 0xE0]);
            // The relay: `mov edx, index; mov rax, recorder; jmp rax` (rcx, the call block, untouched).
            let mut r = Vec::with_capacity(32);
            r.push(0xBA);
            r.extend_from_slice(&(index as u32).to_le_bytes());
            r.extend_from_slice(&[0x48, 0xB8]);
            r.extend_from_slice(&(wide_recorder as *const () as usize as u64).to_le_bytes());
            r.extend_from_slice(&[0xFF, 0xE0]);
            // SAFETY: our own pages, executable.
            unsafe {
                std::ptr::copy_nonoverlapping(t.as_ptr(), tramp as *mut u8, t.len());
                std::ptr::copy_nonoverlapping(r.as_ptr(), relay as *mut u8, r.len());
            }
            let mut new = code;
            new[..2].copy_from_slice(&[0x48, 0xB8]);
            new[2..10].copy_from_slice(&(relay as u64).to_le_bytes());
            new[10..12].copy_from_slice(&[0xFF, 0xE0]);
            names.push(name);
            trampolines.push(tramp);
            ORIGINALS.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(HashMap::new).insert(at, code);
            patches.push((at, code, new));
        }
        // SAFETY: our pages, written above.
        unsafe { FlushInstructionCache(GetCurrentProcess(), page as *const _, names.len() * 64 + 4096) };
        if WIDE.set((names, trampolines)).is_err() {
            return 0;
        }
        let mut done = 0;
        for (at, old, new) in patches {
            let mut protect = 0u32;
            // SAFETY: the handler's 16 aligned bytes, checked above, made writable for one whole store and put back.
            let ok = unsafe {
                if VirtualProtect(at as *const _, 16, PAGE_EXECUTE_READWRITE, &mut protect) == 0 {
                    false
                } else {
                    let (o, n) = (u128::from_le_bytes(old), u128::from_le_bytes(new));
                    let was = std::arch::x86_64::cmpxchg16b(at as *mut u128, o, n, Ordering::SeqCst, Ordering::SeqCst);
                    let mut ignored = 0u32;
                    VirtualProtect(at as *const _, 16, protect, &mut ignored);
                    FlushInstructionCache(GetCurrentProcess(), at as *const _, 16);
                    was == o
                }
            };
            if ok {
                done += 1;
            }
        }
        done
    }

    /// Whether the study is on.
    pub(super) fn enabled() -> bool {
        INSTALLED.load(Ordering::Relaxed)
    }

    /// The lines to log (the new combinations since the last call).
    pub(super) fn take_lines() -> Vec<String> {
        std::mem::take(&mut *PENDING.lock().unwrap_or_else(|p| p.into_inner()))
    }

    /// The detours put in once (with `LARP_MOD_NATIVE_STUDY=1`), each handler checked by its first bytes.
    pub(super) fn install(image: usize) -> u32 {
        if image == 0 || std::env::var_os("LARP_MOD_NATIVE_STUDY").is_none_or(|v| v != "1") || INSTALLED.swap(true, Ordering::Relaxed) {
            return 0;
        }
        use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualProtect};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        // SAFETY: a page of our own for the trampolines.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
        if page == 0 {
            return 0;
        }
        let mut done = 0;
        for (n, e) in ENTRIES.iter().enumerate() {
            let at = image + e.rva;
            let len = moved(e);
            let mut code = [0u8; 16];
            if at & 15 != 0 || !super::read(at, &mut code) || !code.starts_with(e.head) {
                continue;
            }
            // The form A / one-push heads go on with `cmp dword [rcx+0x10], 0; mov rsi, rcx`.
            if e.head.len() <= 5 && code[len - 7..len] != [0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE] {
                continue;
            }
            // Trampoline: the moved instructions, then `mov rax, at + len; jmp rax` (rax holds nothing of the call's).
            let tramp = page + n * 32;
            let mut t = Vec::with_capacity(32);
            t.extend_from_slice(&code[..len]);
            t.extend_from_slice(&[0x48, 0xB8]);
            t.extend_from_slice(&((at + len) as u64).to_le_bytes());
            t.extend_from_slice(&[0xFF, 0xE0]);
            // SAFETY: our own page, executable.
            unsafe { std::ptr::copy_nonoverlapping(t.as_ptr(), tramp as *mut u8, t.len()) };
            TRAMPOLINES[n].store(tramp, Ordering::Relaxed);
            // The handler's first 16 bytes: `mov rax, detour; jmp rax` then what was there, in one 16-byte store.
            let mut new = code;
            new[..2].copy_from_slice(&[0x48, 0xB8]);
            new[2..10].copy_from_slice(&(DETOURS[n] as usize as u64).to_le_bytes());
            new[10..12].copy_from_slice(&[0xFF, 0xE0]);
            let old_word = u128::from_le_bytes(code);
            let new_word = u128::from_le_bytes(new);
            let mut protect = 0u32;
            // SAFETY: the handler's 16 aligned bytes, checked above, in the title's mapped code, made writable for the
            // one store and put back; the store is whole for other threads.
            let ok = unsafe {
                if VirtualProtect(at as *const _, 16, PAGE_EXECUTE_READWRITE, &mut protect) == 0 {
                    false
                } else {
                    let was = std::arch::x86_64::cmpxchg16b(at as *mut u128, old_word, new_word, Ordering::SeqCst, Ordering::SeqCst);
                    let mut ignored = 0u32;
                    VirtualProtect(at as *const _, 16, protect, &mut ignored);
                    FlushInstructionCache(GetCurrentProcess(), at as *const _, 16);
                    was == old_word
                }
            };
            if ok {
                done += 1;
            }
        }
        // SAFETY: our trampolines' page.
        unsafe { FlushInstructionCache(GetCurrentProcess(), page as *const _, 4096) };
        if hook_flee_clone(image) {
            done += 1;
        }
        done + hook_task_clones(image) + install_wide(image)
    }
}

/// LOCAL (`LARP_MOD_MODELS=1`, off by default; step B of docs/custom/MOD_MENU_MODEL_SWAP.md): at each pass, the
/// camera drawn on screen and a mark on each guard's head and pelvis (bones SKEL_Head and SKEL_Pelvis, ids the joaat
/// of their names, session 2026-12-02_21-37-38_os-gardes) handed to the renderer, which draws a cube at each.
fn models_step() {
    const MARKS: [(u32, f32); 2] = [(0x34C5_3E77, 0.12), (0x8133_DE19, 0.16)];
    let (Some(at), Some(rot), Some([fov, ..]), Some([near, ..])) = (
        native(N_SHOWN_CAM_COORD, &[]),
        native(N_SHOWN_CAM_ROT, &[2]),
        native(N_SHOWN_CAM_FOV, &[]),
        native(N_SHOWN_CAM_NEAR, &[]),
    ) else {
        return;
    };
    // SKIN GOJO: the player's character alone (its guards keep their looks), hidden only when a model is there to
    // draw in its place; else the guards.
    let skin = GOJO_SKIN_ON.load(Ordering::Relaxed) && larp_modmenu::characters::first_model().is_some();
    let guards = if skin {
        native(N_PLAYER_PED, &[0]).map(|r| vec![(r[0], r[1])]).unwrap_or_default()
    } else {
        GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
    };
    // Mahoraga's guard (a bodyguard of the title's, unseen) goes through the same reading: its joints become a puppet.
    let maho = *MAHORAGA_PED.lock().unwrap_or_else(|e| e.into_inner());
    let mut guards = guards;
    if let Some(m) = maho {
        if !guards.contains(&m) {
            guards.push(m);
        }
    }
    let mut maho_puppets: Vec<(u32, [[f32; 3]; larp_modmenu::scene::JOINTS.len()])> = Vec::new();
    let mut marks = Vec::new();
    let mut skeletons = Vec::new();
    // The rotations of the clip drawn on each skeleton (12/12), when it carries some and they are wanted.
    let mut turned_all: Vec<Option<larp_modmenu::scene::Turned>> = Vec::new();
    // The guards made invisible under our model: with LARP_MOD_MODEL set unless LARP_MOD_MODELS_HIDE=0, or with
    // LARP_MOD_MODELS_HIDE=1. Asked again every 60 passes (the title may show a ped again).
    static HIDDEN: std::sync::Mutex<Vec<(u64, u64)>> = std::sync::Mutex::new(Vec::new());
    static HIDE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static PASSES: AtomicU32 = AtomicU32::new(0);
    let hide = *HIDE.get_or_init(|| match std::env::var("LARP_MOD_MODELS_HIDE").ok().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => larp_modmenu::characters::first_model().is_some(),
    });
    if PASSES.fetch_add(1, Ordering::Relaxed) % 60 == 0 {
        HIDDEN.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    // Where a bone of a guard is, by its name (the joaat of it lower-cased), if the title's skeleton has it. A virtual
    // joint ("SKEL_Head+Y", 04/12): GET_PED_BONE_COORDS of its bone with an offset along that local axis (session
    // 2026-12-04_00-37-06_gojo-sonde: the axes come out unit long, the head's y following the head as it turns).
    let bone_at = |g0: u64, g1: u64, name: &str| -> Option<(i32, [f32; 3])> {
        let (bone, axis) = larp_modmenu::scene::virtual_joint(name).map_or((name, None), |(b, a)| (b, Some(a)));
        let id = larp_modmenu::scene::joaat(bone);
        let [index, ..] = native(N_BONE_INDEX, &[g0, g1, id as u64])?;
        let index = index as u32 as i32;
        if index < 0 {
            return None;
        }
        let (x, y, z) = match axis {
            None => native(N_BONE_POSITION, &[g0, g1, index as u64]).map(vector)?,
            Some(axis) => {
                let mut o = [0f32; 3];
                o[axis] = larp_modmenu::scene::VIRTUAL_METRES;
                native(N_BONE_COORDS, &[g0, g1, id as u64, o[0].to_bits() as u64 | (o[1].to_bits() as u64) << 32, o[2].to_bits() as u64]).map(vector)?
            }
        };
        (x.is_finite() && y.is_finite() && z.is_finite() && (x, y, z) != (0.0, 0.0, 0.0)).then_some((index, [x, y, z]))
    };
    // Each guard's joint names, looked for once (its own name, then the others): the name each joint was found under,
    // None when not found. The first time, the skeleton is reported: names, joints made up, the probed names.
    type Names = [Option<&'static str>; larp_modmenu::scene::JOINTS.len()];
    static NAMES: std::sync::Mutex<Vec<((u64, u64), Names)>> = std::sync::Mutex::new(Vec::new());
    for &(g0, g1) in &guards {
        use larp_modmenu::scene::{JOINTS, OTHER_NAMES, PROBED};
        let is_maho = maho == Some((g0, g1));
        let skin = skin && !is_maho;
        let mut skeleton = [[f32::NAN; 3]; JOINTS.len()];
        let known = NAMES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(g, _)| *g == (g0, g1)).map(|(_, n)| *n);
        let first = known.is_none();
        let mut under: [Option<(&str, i32)>; JOINTS.len()] = [None; JOINTS.len()];
        for (i, joint) in skeleton.iter_mut().enumerate() {
            let names: Vec<&'static str> = match known {
                Some(n) => n[i].into_iter().collect(),
                None => std::iter::once(JOINTS[i].0).chain(OTHER_NAMES[i].iter().copied()).collect(),
            };
            for name in names {
                if let Some((index, at)) = bone_at(g0, g1, name) {
                    *joint = at;
                    under[i] = Some((name, index));
                    break;
                }
            }
        }
        // The title's fingers moved down a bone into ours (06/12: its Finger10 is the palm's base, GTA V's and ours the
        // knuckle), with their fourth bones if it has them (looked for once per guard, then only those found).
        static DISTAL: std::sync::Mutex<Vec<((u64, u64), [bool; 8])>> = std::sync::Mutex::new(Vec::new());
        let had = DISTAL.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(g, _)| *g == (g0, g1)).map(|(_, h)| *h);
        let mut distal = [[None; 4]; 2];
        let mut distal_found = [false; 8];
        for (k, name) in larp_modmenu::scene::DISTAL_NAMES.iter().enumerate() {
            if had.is_none_or(|h| h[k]) {
                if let Some((_, at)) = bone_at(g0, g1, name) {
                    distal[k / 4][k % 4] = Some(at);
                    distal_found[k] = true;
                }
            }
        }
        if had.is_none() {
            let mut d = DISTAL.lock().unwrap_or_else(|e| e.into_inner());
            d.retain(|(g, _)| guards.contains(g));
            d.push(((g0, g1), distal_found));
        }
        let fingers_moved = larp_modmenu::scene::fingers_from_title(&mut skeleton, distal);
        let made = larp_modmenu::scene::complete(&mut skeleton);
        // Kept only once enough is found (a guard just made may not have its skeleton yet); a failure reported once.
        static FAILED: std::sync::Mutex<Vec<(u64, u64)>> = std::sync::Mutex::new(Vec::new());
        let report = first && {
            if made.is_some() {
                let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
                names.retain(|(g, _)| guards.contains(g));
                names.push(((g0, g1), std::array::from_fn(|i| under[i].map(|(n, _)| n))));
                true
            } else {
                let mut failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
                let new = !failed.contains(&(g0, g1));
                if new {
                    failed.push((g0, g1));
                }
                new
            }
        };
        if report {
            let pelvis = skeleton[0];
            let rel = |at: [f32; 3]| format!("{:.2},{:.2},{:.2}", at[0] - pelvis[0], at[1] - pelvis[1], at[2] - pelvis[2]);
            let joints: Vec<String> = (0..JOINTS.len())
                .map(|i| match under[i] {
                    Some((name, index)) => format!("{}={name}#{index}@{}", JOINTS[i].0, rel(skeleton[i])),
                    None => format!("{}=MISSING", JOINTS[i].0),
                })
                .collect();
            let probed: Vec<String> = PROBED
                .iter()
                .filter_map(|&name| bone_at(g0, g1, name).map(|(index, at)| format!("{name}#{index}@{}", rel(at))))
                .collect();
            tracing::info!(guard = format!("{g0:#x}"), made = ?made.map(|m| format!("{m:#07x}")), fingers_moved = ?fingers_moved, distal = ?distal_found, joints = joints.join(" "), probed = probed.join(" "), "mod menu: a guard's skeleton for our model");
        }
        // Turned to the view first while ROUGE or VIOLET wants it (the title kept its own heading, gojo-test41).
        // Given back over 0.4 s after (not snapped round).
        if made.is_some() && skin {
            let now = waypoint_clock();
            let until = GOJO_TURN_UNTIL.load(Ordering::Relaxed);
            let wanted = f32::from_bits(GOJO_TURN.load(Ordering::Relaxed));
            let weight = 1.0 - ramp(now, until, until + 400);
            // The way the skeleton itself faces (its shoulders and hips; the entity's heading can differ: an animation
            // turned it round, its face seen during ROUGE, gojo-test42), measured every pass since 06/12: the gestures
            // are set in it when nothing turns the drawing (the player, 06/12: arms behind the back, the right arm
            // across to a red on the left, walking towards the camera: they were set by the entity's heading).
            // Smoothed (10/12, `smooth_heading`): the shoulders swing with each stride, and the drawing turned by their raw way swayed the
            // legs and the gestures from side to side at the walk's rhythm (the player: "le tremblement quand il
            // bouge").
            let raw = skeleton_heading(&skeleton);
            let last = f32::from_bits(GOJO_SKELETON_HEADING.load(Ordering::Relaxed));
            let measured = raw.map(|h| smooth_heading(last.is_finite().then_some((last, GOJO_SKELETON_AT.load(Ordering::Relaxed))), h, now));
            GOJO_SKELETON_HEADING.store(measured.unwrap_or(f32::NAN).to_bits(), Ordering::Relaxed);
            GOJO_SKELETON_AT.store(now, Ordering::Relaxed);
            if weight > 0.0 && wanted.is_finite() {
                if let Some(real) = measured.or_else(|| native(N_HEADING, &[g0, g1]).map(|r| f32::from_bits(r[0] as u32))).filter(|r| r.is_finite()) {
                    // The shorter way round.
                    let delta = (wanted - real + 540.0).rem_euclid(360.0) - 180.0;
                    turn_skeleton(&mut skeleton, real, real + delta * weight);
                }
            }
        }
        // SUKUNA's animations (11/12): the mod's baked clip set on the drawing, about the title's pelvis, facing the
        // way the skeleton faced when the clip began (the title's own pose under it may turn or sway).
        let mut clip_on = false;
        let mut turned: Option<larp_modmenu::scene::Turned> = None;
        if made.is_some() && skin {
            let now = waypoint_clock();
            let _timed = larp_modmenu::perf::time(larp_modmenu::perf::Part::Pose);
            goku::pose_seen(&skeleton, now);
            match larp_modmenu::clips::drawn(now) {
                Some(larp_modmenu::clips::Drawn { pose, weight, world, planted }) => {
                    clip_on = true;
                    let title = skeleton;
                    let mut front = f32::from_bits(SUKUNA_FRONT.load(Ordering::Relaxed));
                    if !front.is_finite() {
                        front = skeleton_heading(&skeleton).unwrap_or(0.0);
                        SUKUNA_FRONT.store(front.to_bits(), Ordering::Relaxed);
                    }
                    let (s, c) = front.to_radians().sin_cos();
                    let mut pose = pose;
                    if SUKUNA_LAUGHING.load(Ordering::Relaxed) {
                        // LAUGH: the upper body alone plays (the player, 11/12); the hips and legs keep the clip's
                        // first, standing pose, set on the ground where the ped stands (the title's ped crouched
                        // under the laugh, 0.6 m down, and the drawing went into the ground with its pelvis).
                        if let Some(first) = larp_modmenu::clips::clip("s_laugh").map(|c| c.at(0.0)) {
                            let drop = pose[0][2] - first[0][2];
                            let hips = [pose[0][0], pose[0][1], first[0][2]];
                            for (j, (name, _)) in larp_modmenu::scene::JOINTS.iter().enumerate() {
                                let low = j == 0 || ["Thigh", "Calf", "Foot", "Toe"].iter().any(|k| name.contains(k));
                                if low {
                                    pose[j] = add3(hips, sub3(first[j], first[0]), 1.0);
                                } else {
                                    pose[j][2] -= drop;
                                }
                            }
                        }
                        if let Some(p) = position_of(g0, g1) {
                            skeleton[0][2] = p[2];
                        }
                    } else {
                        // A technique's phases stand where the title's character does (its centre), not on its pelvis: the
                        // title's own idle sways and dips under the drawing, and the feet slid and sank with it.
                        if planted && let Some(p) = position_of(g0, g1) {
                            for k in 0..3 {
                                skeleton[0][k] += (p[k] - skeleton[0][k]) * weight;
                            }
                        }
                        // His feet on the ground (the player, 20/12: "des fois je suis lévité au sol", after a teleport, in
                        // the dash and in Cursed Clash's movements, whose feet stand at the fighters' height, 0.95 m under
                        // the centre, where the title's ped has its own 0.99 to 1.04 m over the ground: session of 20/12):
                        // the clip's first pose set on the ground measured under him, its own rises and falls kept. Not
                        // while he is off the ground (a quarter metre or more), nor for another than SUKUNA's own.
                        if larp_modmenu::features::sukuna_skin() {
                            let fix = sukuna_feet_fix(&skeleton, position_of(g0, g1));
                            skeleton[0][2] += fix * weight;
                        }
                        if larp_modmenu::scene::rotations_on()
                            && let Some((world, share)) = &world
                        {
                            let root = [skeleton[0][0], skeleton[0][1], skeleton[0][2] + pose[0][2]];
                            let mut t = larp_modmenu::clips::turned(world, [-s, c], root, weight * share);
                            if weight < 0.999 && *share >= 0.999 {
                                t.over = Some(Box::new(title));
                            }
                            turned = Some(t);
                        }
                    }
                    larp_modmenu::clips::place(&mut skeleton, &pose, [-s, c], weight);
                }
                None => SUKUNA_FRONT.store(f32::NAN.to_bits(), Ordering::Relaxed),
            }
            // Drawn higher than the title's ped stands (MALEVOLENT SHRINE: on the shrine's floor while it shows),
            // the ped itself left on the ground.
            let lift = f32::from_bits(SUKUNA_DRAW_LIFT.load(Ordering::Relaxed));
            if lift.is_finite() && lift != 0.0 {
                for j in skeleton.iter_mut() {
                    j[2] += lift;
                }
                if let Some(t) = &mut turned {
                    t.root[2] += lift;
                    for j in t.over.iter_mut().flat_map(|o| o.iter_mut()) {
                        j[2] += lift;
                    }
                }
            }
        }
        // GOJO SATORU's kicks and the fighting style's blows, set in the body's frame (04/12 evening).
        // Not over a clip of SUKUNA's (the player, 11/12: in the combos the fists stayed still, the arms held level and
        // the body came apart: GOJO's fighting stance and gestures were set over the mod's animation).
        if made.is_some() && skin && !clip_on {
            let pose = *GOJO_BODY_POSE.lock().unwrap_or_else(|e| e.into_inner());
            if waypoint_clock().saturating_sub(pose.written) < 300 {
                larp_modmenu::moves::apply(&mut skeleton, &pose.pose);
            }
        }
        // GOJO SATORU's gestures, on the player's drawing only.
        if made.is_some() && skin && !clip_on {
            let anchors = *GOJO_ANCHOR.lock().unwrap_or_else(|e| e.into_inner());
            let elbows = *GOJO_ELBOW.lock().unwrap_or_else(|e| e.into_inner());
            for (k, hand) in gojo_pose().iter().enumerate() {
                if let Some((grip, weight)) = hand {
                    let shoulder = skeleton[if k == 0 { 4 } else { 7 }];
                    let grip = match anchors[k] {
                        Some(a) if shoulder.iter().all(|v| v.is_finite()) && len3(sub3(shoulder, a)) < 1.5 => {
                            larp_modmenu::scene::Grip { at: add3(grip.at, sub3(shoulder, a), 1.0), ..*grip }
                        }
                        _ => *grip,
                    };
                    // Never locked, blended in the hand's space (05/12 night, `scene::reach_soft`).
                    larp_modmenu::scene::reach_soft(&mut skeleton, k == 0, &grip, *weight, elbows[k], larp_modmenu::scene::ARM_HELD_OUT);
                }
            }
        }
        if made.is_some() {
            if is_maho {
                // Its blow: SUKUNA's clip set on the guard's joints, in and out over 100 ms.
                let playing = *MAHORAGA_CLIP.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((name, since, speed, front)) = playing
                    && let Some(clip) = larp_modmenu::clips::clip(name)
                {
                    let ms = waypoint_clock().saturating_sub(since) as f32 * speed;
                    let length = clip.length() as f32;
                    if ms < length {
                        let weight = (ms / 100.0).min((length - ms) / 100.0).clamp(0.0, 1.0);
                        larp_modmenu::clips::place(&mut skeleton, &clip.at(ms), front, weight);
                    }
                }
                // 1.3 times a man, about its pelvis's place on the ground.
                let low = skeleton.iter().map(|j| j[2]).filter(|z| z.is_finite()).fold(f32::INFINITY, f32::min);
                let o = skeleton[0];
                let mut joints = skeleton;
                for j in &mut joints {
                    *j = [o[0] + (j[0] - o[0]) * MAHORAGA_SCALE, o[1] + (j[1] - o[1]) * MAHORAGA_SCALE, low + (j[2] - low) * MAHORAGA_SCALE];
                }
                if joints.iter().flatten().all(|v| v.is_finite()) {
                    maho_puppets.push((larp_modmenu::props::MAHORAGA, joints));
                }
            } else {
                skeletons.push(skeleton);
                turned_all.push(turned);
            }
            if hide || skin || is_maho {
                let mut hidden = HIDDEN.lock().unwrap_or_else(|e| e.into_inner());
                if !hidden.contains(&(g0, g1)) {
                    native(N_VISIBLE, &[g0, g1, 0]);
                    hidden.push((g0, g1));
                }
            }
        }
        for (bone, half) in MARKS {
            let Some([index, ..]) = native(N_BONE_INDEX, &[g0, g1, bone as u64]) else { continue };
            let index = index as u32 as i32;
            if index < 0 {
                continue;
            }
            if let Some((x, y, z)) = native(N_BONE_POSITION, &[g0, g1, index as u64]).map(vector) {
                if x.is_finite() && y.is_finite() && z.is_finite() && (x, y, z) != (0.0, 0.0, 0.0) {
                    marks.push([x, y, z, half]);
                }
            }
        }
    }
    let (cx, cy, cz) = vector(at);
    let (pitch, roll, yaw) = vector(rot);
    let mut scene = larp_modmenu::scene::Scene {
        camera: [cx, cy, cz],
        rotation: [pitch, roll, yaw],
        fov: f32::from_bits(fov as u32),
        near: f32::from_bits(near as u32),
        marks,
        props: sukuna_props_now(&skeletons),
        skeletons,
        turned: turned_all,
        orbs: gojo_orbs_now(),
        cards: Vec::new(),
        puppets: maho_puppets,
        puppets_turned: Vec::new(),
        held: 0,
        morphs: goku::morphs_now(),
        frame: native(N_FRAME_COUNT, &[]).map_or(0, |r| r[0] as u32),
        sun: [0.0; 4],
        lights: Vec::new(),
    };
    if let (Some(&(c0, c1)), Some(his)) = (guards.first(), scene.skeletons.first()) {
        scene.sun = sun::now(c0, c1, his[0], waypoint_clock());
    }
    scene.props.extend(goku::things_now());
    let rival = goku::puppet();
    let (first, mut whose) = (scene.puppets.len(), Vec::new());
    if let Some((model, joints, turned)) = &rival {
        scene.puppets_turned = vec![None; scene.puppets.len()];
        scene.puppets.push((*model, *joints));
        scene.puppets_turned.push(turned.clone());
        whose.push(1);
    }
    for (model, joints, turned, who) in goku::stands() {
        whose.push(who);
        scene.puppets_turned.resize(scene.puppets.len(), None);
        scene.puppets.push((model, joints));
        scene.puppets_turned.push(turned);
    }
    scene.held = goku::held(first, &whose);
    let its = rival.as_ref().map(|r| &r.1);
    if goku::gone() && !scene.skeletons.is_empty() {
        // A scene of his technique has him out of sight (DRAGON FIST: he is the dragon).
        scene.skeletons.remove(0);
        if !scene.turned.is_empty() {
            scene.turned.remove(0);
        }
        scene.cards = goku::cards_now(&scene.view(), [None, its]);
    } else {
        scene.cards = goku::cards_now(&scene.view(), [scene.skeletons.first(), its]);
    }
    scene.lights = goku::lights_now(&scene.cards, &mut scene.orbs);
    static LOGGED: AtomicU32 = AtomicU32::new(0);
    if !scene.marks.is_empty() && LOGGED.fetch_add(1, Ordering::Relaxed) % 600 == 0 {
        tracing::info!(camera = ?scene.camera, rotation = ?scene.rotation, fov = scene.fov, near = scene.near, marks = ?scene.marks, skeletons = ?scene.skeletons, "mod menu: our models' scene");
    }
    leaning(&scene);
    larp_modmenu::scene::set(scene);
}

/// Where the title itself sees a point of one of our characters while its camera leans, and where we draw it (both from the
/// picture's top left, 0 to 1), said in the log once a second: that the two agree is what keeps a character standing up in a
/// scene whose camera turns about him (the player, 15/12/2026).
fn leaning(scene: &larp_modmenu::scene::Scene) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = waypoint_clock();
    if scene.rotation[1].abs() < 0.05 || now.saturating_sub(LAST.load(Ordering::Relaxed)) < 1_000 {
        return;
    }
    let Some(p) = scene.skeletons.first().and_then(|s| s.first()).map(|p| [p[0], p[1], p[2]]) else { return };
    let (mut x, mut y) = (0.0f32, 0.0f32);
    // Two results by address, each a number of 32 bits (read in the handler: the point in slots 0 and 1, then the two addresses).
    let seen = native(N_SCREEN, &[p[0].to_bits() as u64 | (p[1].to_bits() as u64) << 32, p[2].to_bits() as u64, &raw mut x as u64, &raw mut y as u64]);
    if seen.is_none_or(|r| r[0] as u8 == 0) {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    let m = larp_modmenu::scene::clip_matrix(scene, 16.0 / 9.0);
    let from: [f32; 3] = std::array::from_fn(|i| p[i] - scene.camera[i]);
    let c: [f32; 4] = std::array::from_fn(|k| m[k][0] * from[0] + m[k][1] * from[1] + m[k][2] * from[2] + m[k][3]);
    let ours = [0.5 + 0.5 * c[0] / c[3], 0.5 - 0.5 * c[1] / c[3]];
    tracing::info!(roll = scene.rotation[1].to_degrees(), title = ?[x, y], ?ours, "mod menu: a camera that leans");
}

/// LOCAL (`LARP_MOD_MENU_BONES=1`, off by default): whether the state report gives each guard's bones (step A of
/// docs/custom/MOD_MENU_MODEL_SWAP.md).
fn bones_wanted() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_MOD_MENU_BONES").is_ok_and(|v| v == "1"))
}

/// A character's bones for the state report: for each, its id tried both as GTA V's 16-bit tag and as the joaat of
/// its name (the code of this title has the joaat values: SKEL_Head 0x34C53E77), the index found, and the positions
/// given by the three natives relative to the character's own (`x,y,z` in metres; `-`: no answer).
fn bones_line(g0: u64, g1: u64, gx: f32, gy: f32, gz: f32) -> String {
    const BONES: [(&str, u32, u32); 5] = [
        ("head", 31086, 0x34C5_3E77),
        ("pelvis", 11816, 0x8133_DE19),
        ("r_hand", 57005, 0xB35A_BA83),
        ("l_hand", 18905, 0xA49B_BD43),
        ("root", 0, 0x6686_685C),
    ];
    let rel = |r: Option<[u64; 4]>| {
        r.map(vector).filter(|v| v.0.is_finite() && v.0 != 0.0).map_or_else(|| "-".to_owned(), |(x, y, z)| format!("{:.2},{:.2},{:.2}", x - gx, y - gy, z - gz))
    };
    let mut out = String::new();
    for (name, tag, joaat) in BONES {
        for (kind, id) in [("tag", tag), ("joaat", joaat)] {
            let index = native(N_BONE_INDEX, &[g0, g1, id as u64]).map_or(-2, |r| r[0] as u32 as i32);
            let world = if index >= 0 { rel(native(N_BONE_POSITION, &[g0, g1, index as u64])) } else { "-".to_owned() };
            let drawn = if index >= 0 { rel(native(N_BONE_DRAWN, &[g0, g1, index as u64])) } else { "-".to_owned() };
            let coords = rel(native(N_BONE_COORDS, &[g0, g1, id as u64, 0, 0]));
            let rotation = if index >= 0 {
                native(N_BONE_ROTATION, &[g0, g1, index as u64, 0, 2]).map(vector).map_or_else(|| "-".to_owned(), |(x, y, z)| format!("{x:.3},{y:.3},{z:.3}"))
            } else {
                "-".to_owned()
            };
            out.push_str(&format!(" {name}/{kind}={index} w={world} d={drawn} c={coords} r={rotation}"));
        }
    }
    out
}

fn vector(r: [u64; 4]) -> (f32, f32, f32) {
    (f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32))
}

fn set_velocity(e0: u64, e1: u64, x: f32, y: f32, z: f32) {
    if x.is_finite() && y.is_finite() && z.is_finite() {
        native(N_SET_VELOCITY, &[e0, e1, x.to_bits() as u64 | (y.to_bits() as u64) << 32, z.to_bits() as u64]);
    }
}

/// SUPER SAUT: a jump just begun gets its upward speed once (7 m high per unit of the multiplier: x5 about 35 m), its
/// run kept and a little more; then, until it lands (still three passes in a row), its fall held at [`JUMP_FALL_MAX`]
/// and the character kept from falling down.
fn super_jump_step(c0: u64, c1: u64) {
    let now = waypoint_clock().max(1);
    let since = JUMP_SINCE.load(Ordering::Relaxed);
    if since != 0 {
        let Some(r) = native(N_GET_VELOCITY, &[c0, c1, 0]) else { return };
        let (vx, vy, vz) = vector(r);
        let still = if vz.abs() < 0.3 {
            JUMP_STILL.fetch_add(1, Ordering::Relaxed) + 1
        } else {
            JUMP_STILL.store(0, Ordering::Relaxed);
            0
        };
        let flown = now.saturating_sub(since);
        if (flown > 800 && still >= 3) || flown > 60_000 {
            JUMP_SINCE.store(0, Ordering::Relaxed);
            if !NO_RAGDOLL_ON.load(Ordering::Relaxed) && !skin_guard_ragdoll() {
                native(N_CAN_RAGDOLL, &[c0, c1, 1]);
            }
        } else if vz < -JUMP_FALL_MAX {
            set_velocity(c0, c1, vx, vy, -JUMP_FALL_MAX);
        }
        return;
    }
    let jumping = native(N_IS_JUMPING, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0);
    if !jumping {
        JUMP_GIVEN.store(false, Ordering::Relaxed);
        return;
    }
    if JUMP_GIVEN.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(r) = native(N_GET_VELOCITY, &[c0, c1, 0]) {
        let (vx, vy, _) = vector(r);
        let height = JUMP_METRES_PER_UNIT * larp_modmenu::features::multiplier(1) as f32;
        native(N_CAN_RAGDOLL, &[c0, c1, 0]);
        set_velocity(c0, c1, vx * JUMP_FORWARD, vy * JUMP_FORWARD, (2.0 * 9.81 * height).sqrt());
        JUMP_STILL.store(0, Ordering::Relaxed);
        JUMP_SINCE.store(now, Ordering::Relaxed);
        JUMPS.fetch_add(1, Ordering::Relaxed);
    }
}

/// SUPER COURSE: on foot, the left stick pushed, on the ground and running: the run held at 3.5 m/s per unit of the
/// multiplier (x5 about 18 m/s, Jason's sprint about 7), along where the character goes.
fn super_run_step(c0: u64, c1: u64) {
    let (lx, ly, _) = larp_modmenu::features::pad_raw();
    if lx * lx + ly * ly < 0.25 || native(N_VEHICLE_OF, &[c0, c1, 0]).is_some_and(|r| r[0] | r[1] != 0) {
        return;
    }
    let target = (RUN_SPEED_PER_UNIT * larp_modmenu::features::multiplier(0) as f32).max(7.0);
    let Some(r) = native(N_GET_VELOCITY, &[c0, c1, 0]) else { return };
    let (vx, vy, vz) = vector(r);
    let speed = (vx * vx + vy * vy).sqrt();
    if vz.abs() > 2.5 || !(2.0..target).contains(&speed) {
        return;
    }
    let k = target / speed;
    set_velocity(c0, c1, vx * k, vy * k, vz);
}

/// PUISSANCE: the vehicle the character is in gets its top speed raised ((multiplier - 1) x 100 %) and, RT held and
/// going forward, its speed pushed on each pass (1 % per unit of the multiplier at full RT) up to 15 m/s per unit.
fn power_step(c0: u64, c1: u64) {
    let level = POWER_LEVEL.load(Ordering::Relaxed);
    let Some([v0, v1, ..]) = native(N_VEHICLE_OF, &[c0, c1, 0]) else { return };
    if level == 0 || v0 | v1 == 0 {
        return;
    }
    if POWER_VEHICLE[0].load(Ordering::Relaxed) != v0 || POWER_VEHICLE[1].load(Ordering::Relaxed) != v1 || POWER_APPLIED.load(Ordering::Relaxed) != level {
        native(N_TOP_SPEED, &[v0, v1, ((level as f32 - 1.0) * 100.0).to_bits() as u64]);
        POWER_VEHICLE[0].store(v0, Ordering::Relaxed);
        POWER_VEHICLE[1].store(v1, Ordering::Relaxed);
        POWER_APPLIED.store(level, Ordering::Relaxed);
    }
    let (_, _, up) = larp_modmenu::features::pad_raw();
    if up < 0.3 {
        return;
    }
    let Some(r) = native(N_GET_VELOCITY, &[v0, v1, 0]) else { return };
    let (vx, vy, vz) = vector(r);
    let speed = (vx * vx + vy * vy).sqrt();
    let cap = (15.0 * level as f32).max(30.0);
    if !(1.0..cap).contains(&speed) {
        return;
    }
    let k = (1.0 + 0.01 * level as f32 * up).min(cap / speed);
    set_velocity(v0, v1, vx * k, vy * k, vz);
}

/// PUISSANCE off: the last vehicle's top speed back to its own.
fn power_undo() {
    let (v0, v1) = (POWER_VEHICLE[0].swap(0, Ordering::Relaxed), POWER_VEHICLE[1].swap(0, Ordering::Relaxed));
    POWER_APPLIED.store(0, Ordering::Relaxed);
    if v0 | v1 != 0 {
        native(N_TOP_SPEED, &[v0, v1, 0f32.to_bits() as u64]);
    }
}

/// The camera drawn on screen: its position and the unit vector it looks along (the title's angles: pitch, then yaw
/// with 0 facing +y and growing to the left, **in radians**: GET_FINAL_RENDERED_CAM_ROT gave pitch -0.13, yaw -0.94 in
/// session 2026-12-02_21-56-02_cubes-gardes; read as degrees, the ray always went north, which is why the explosive
/// bullets missed the reticle, the player, 30/11).
fn shown_view() -> Option<((f32, f32, f32), (f32, f32, f32))> {
    let (Some(at), Some(rot)) = (native(N_SHOWN_CAM_COORD, &[]), native(N_SHOWN_CAM_ROT, &[2])) else { return None };
    let (x, y, z) = vector(at);
    let (p, _, w) = vector(rot);
    let dir = (-w.sin() * p.cos(), w.cos() * p.cos(), p.sin());
    (x.is_finite() && y.is_finite() && z.is_finite() && dir.0.is_finite() && (x, y, z) != (0.0, 0.0, 0.0)).then_some(((x, y, z), dir))
}

fn pack(a: f32, b: f32) -> u64 {
    a.to_bits() as u64 | (b.to_bits() as u64) << 32
}

/// EMEUTE (Kerosene's Riot Mode): the passers-by within 60 m (24 at most), their own fears shut, each told to fight a
/// neighbour of the list; the player is left out (Kerosene's default).
fn riot_step(c0: u64, c1: u64, now: u64) {
    let Some(p) = position_of(c0, c1) else { return };
    let peds: Vec<(u64, u64)> = gojo_targets(c0, c1, p, 60.0, 24).into_iter().filter(|t| !t.2).map(|t| t.0).collect();
    if peds.len() < 2 {
        return;
    }
    let mut list = RIOTERS.lock().unwrap_or_else(|e| e.into_inner());
    let shift = 1 + (now / 3_000) as usize % (peds.len() - 1);
    for (i, &h) in peds.iter().enumerate() {
        if !list.contains(&h) {
            native(N_BLOCK_EVENTS, &[h.0, h.1, 1]);
            list.push(h);
        }
        let t = peds[(i + shift) % peds.len()];
        native(N_COMBAT_PED, &[h.0, h.1, t.0, t.1, 0, 16, COMBAT_MS, 0]);
    }
}

/// AMENER L'AUTRE PERSONNAGE (Kerosene's Bring Other Protagonist): the other playable character put 2.5 m in front of
/// the player's, facing it.
fn bring_other(c0: u64, c1: u64) {
    let Some([o0, o1, ..]) = native(N_OTHER_PLAYER, &[]) else { return };
    if o0 | o1 == 0 || (o0, o1) == (c0, c1) {
        tracing::info!("mod menu: no other playable character to bring");
        return;
    }
    let (Some([xy, zw, ..]), Some([h, ..])) = (native(N_COORDS, &[c0, c1, 1]), native(N_HEADING, &[c0, c1])) else { return };
    let heading = f32::from_bits(h as u32);
    let (x, y, z) = (f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32), f32::from_bits(zw as u32));
    let r = heading.to_radians();
    let (px, py) = (x - r.sin() * 2.5, y + r.cos() * 2.5);
    native(N_SET_COORDS, &[o0, o1, pack(px, py), z.to_bits() as u64, 0, 0, 0, 0, 0]);
    native(N_SET_HEADING, &[o0, o1, (heading + 180.0).rem_euclid(360.0).to_bits() as u64]);
    tracing::info!(x = px, y = py, z, "mod menu: the other playable character brought");
}

/// Where the player stands kept for RETOUR AVANT LA TELEPORTATION (Kerosene's Back where you were).
fn remember_spot(c0: u64, c1: u64) {
    if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
        BACK_XY.store(xy, Ordering::Relaxed);
        BACK_Z.store(zw & 0xFFFF_FFFF | 1 << 32, Ordering::Relaxed);
    }
}

/// REVELER LA CARTE: the fog cleared point after point of the grid for [`REVEAL_BUDGET`] each pass (in a script's call
/// when the script's place is known, as Kerosene runs it from its script), then the map told to update.
fn reveal_step() {
    let columns = ((REVEAL_X.1 - REVEAL_X.0) / REVEAL_STEP) as u64 + 1;
    let rows = ((REVEAL_Y.1 - REVEAL_Y.0) / REVEAL_STEP) as u64 + 1;
    let start = Instant::now();
    let mut next = REVEAL_NEXT.load(Ordering::Relaxed) - 1;
    while next < columns * rows && start.elapsed() < REVEAL_BUDGET {
        let (x, y) = (REVEAL_X.0 + (next % columns) as f32 * REVEAL_STEP, REVEAL_Y.0 + (next / columns) as f32 * REVEAL_STEP);
        if native(N_FOW_REVEAL, &[pack(x, y), 0, FOW_MAP]).is_none() {
            tracing::info!("mod menu: the fog's native is not this build's; map not cleared");
            REVEAL_NEXT.store(0, Ordering::Relaxed);
            return;
        }
        next += 1;
    }
    if next >= columns * rows {
        native(N_FOW_UPDATE, &[1, FOW_MAP]);
        REVEAL_NEXT.store(0, Ordering::Relaxed);
        tracing::info!(points = columns * rows, "mod menu: the map's fog cleared");
    } else {
        REVEAL_NEXT.store(next + 1, Ordering::Relaxed);
    }
}

/// Kerosene's switches (10/12) at the title's pass: the flee at every pass (it lasts a frame), the others every
/// [`EXTRA_EVERY_MS`]; a switch turned off gives the title its own state back once.
fn extra_step(c0: u64, c1: u64) {
    let on = EXTRA_ON.load(Ordering::Relaxed);
    let done = EXTRA_DONE.load(Ordering::Relaxed);
    let off = done & !on;
    if on & X_FLEE != 0 {
        native(N_PEDS_FLEE, &[c0, c1]);
    }
    let now = waypoint_clock();
    let due = on & !done != 0 || now.saturating_sub(EXTRA_AT.load(Ordering::Relaxed)) >= EXTRA_EVERY_MS;
    if off & X_NO_COPS != 0 {
        native(N_RANDOM_COPS, &[1]);
    }
    if off & X_FREEZE != 0 {
        native(N_FREEZE_POSITION, &[c0, c1, 0]);
    }
    if off & X_WANTED_LOCK != 0 {
        WANTED_LOCKED.store(0, Ordering::Relaxed);
    }
    if off & X_RIOT != 0 {
        for (h0, h1) in std::mem::take(&mut *RIOTERS.lock().unwrap_or_else(|e| e.into_inner())) {
            native(N_BLOCK_EVENTS, &[h0, h1, 0]);
            native(N_CLEAR_TASKS, &[h0, h1, 1]);
        }
    }
    if on & X_KEEP_CLEAR != 0 && now.saturating_sub(CLEAR_AT.load(Ordering::Relaxed)) >= 1_500 {
        CLEAR_AT.store(now, Ordering::Relaxed);
        if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
            native(N_CLEAR_PEDS, &[xy, zw, 50f32.to_bits() as u64, 0, 0, 0]);
        }
    }
    if on & X_RIOT != 0 && now.saturating_sub(RIOT_AT.load(Ordering::Relaxed)) >= 3_000 {
        RIOT_AT.store(now, Ordering::Relaxed);
        riot_step(c0, c1, now);
    }
    let held = FUEL_VEHICLE.each_ref().map(|a| a.load(Ordering::Relaxed));
    if off & X_FUEL != 0 && held[0] | held[1] != 0 {
        native(N_PETROL_MIN, &[held[0], held[1], 0]);
        FUEL_VEHICLE.iter().for_each(|a| a.store(0, Ordering::Relaxed));
    }
    if due && on != 0 {
        EXTRA_AT.store(now, Ordering::Relaxed);
        if on & X_NO_COPS != 0 {
            native(N_RANDOM_COPS, &[0]);
        }
        if on & X_FREEZE != 0 {
            native(N_FREEZE_POSITION, &[c0, c1, 1]);
        }
        if on & X_WANTED_LOCK != 0 {
            let level = native(N_GET_WANTED, &[c0, c1]).map(|r| (r[0] & 0xFFFF_FFFF) as u32);
            match (WANTED_LOCKED.load(Ordering::Relaxed), level) {
                (0, Some(l)) => WANTED_LOCKED.store(l + 1, Ordering::Relaxed),
                (locked, Some(l)) if l + 1 != locked => {
                    native(N_SET_WANTED, &[c0, c1, (locked - 1) as u64]);
                }
                _ => {}
            }
        }
        if on & (X_AUTO_REPAIR | X_FUEL) != 0 {
            let (v0, v1) = match native(N_VEHICLE_OF, &[c0, c1, 0]) {
                Some([v0, v1, ..]) => (v0, v1),
                None => (0, 0),
            };
            if on & X_AUTO_REPAIR != 0 && v0 | v1 != 0 {
                native(N_FIXED, &[v0, v1]);
                native(N_DIRT, &[v0, v1, 0f32.to_bits() as u64]);
            }
            if on & X_FUEL != 0 && (v0, v1) != (held[0], held[1]) {
                // The vehicle left (or another taken) gets its own tank back; the one driven is held full.
                if held[0] | held[1] != 0 {
                    native(N_PETROL_MIN, &[held[0], held[1], 0]);
                }
                FUEL_VEHICLE[0].store(v0, Ordering::Relaxed);
                FUEL_VEHICLE[1].store(v1, Ordering::Relaxed);
            }
            if on & X_FUEL != 0 && v0 | v1 != 0 {
                native(N_PETROL_MIN, &[v0, v1, 1f32.to_bits() as u64]);
            }
        }
    }
    EXTRA_DONE.store(on, Ordering::Relaxed);
}

/// BALLES EXPLOSIVES / INCENDIAIRES: the character shooting, a ray from the camera drawn on screen through the reticle
/// (its centre; 300 m, the character left out) and an explosion where it ends: a grenade's, or a fire's.
fn shots_step(c0: u64, c1: u64, held: u32) {
    let (blast, explosive, one_hit) = (held & (F_BOOM_SHOTS | F_FIRE_SHOTS) != 0, held & F_BOOM_SHOTS != 0, held & H_ONE_HIT != 0);
    let shooting = native(N_IS_SHOOTING, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0);
    let now = waypoint_clock();
    if !shooting || now.saturating_sub(SHOT_AT.load(Ordering::Relaxed)) < SHOT_EVERY_MS {
        return;
    }
    let Some(((x, y, z), (dx, dy, dz))) = shown_view() else { return };
    let reach = 300.0;
    let (tx, ty, tz) = (x + dx * reach, y + dy * reach, z + dz * reach);
    let Some([test, ..]) = native(N_PROBE, &[pack(x, y), z.to_bits() as u64, pack(tx, ty), tz.to_bits() as u64, u32::MAX as u64, c0, c1, 7]) else { return };
    // The result's places: its own buffers (16-byte vectors, the entity's 16 bytes), zeroed.
    #[repr(C, align(16))]
    struct Place([u64; 4]);
    let (mut hit, mut end, mut normal, mut entity) = (Place([0; 4]), Place([0; 4]), Place([0; 4]), Place([0; 4]));
    let (hit, end, normal, entity) = (&mut hit.0, &mut end.0, &mut normal.0, &mut entity.0);
    let state = native(
        N_PROBE_RESULT,
        &[test & 0xFFFF_FFFF, hit.as_mut_ptr() as u64, end.as_mut_ptr() as u64, normal.as_mut_ptr() as u64, entity.as_mut_ptr() as u64, 0],
    );
    if state.is_none() || hit[0] & 0xFF == 0 {
        return;
    }
    // UN TIR, UN MORT (Kerosene's One-Hit Kills): the character met, not the player's, put at 0 health with the player
    // as its killer.
    let (e0, e1) = (entity[0], entity[1]);
    if one_hit && e0 | e1 != 0 && (e0, e1) != (c0, c1) && native(N_IS_PED, &[e0, e1]).is_some_and(|r| r[0] & 0xFF != 0) {
        native(N_SET_HEALTH, &[e0, e1, 0, c0, c1, 0, 0]);
        ONE_HIT_KILLS.fetch_add(1, Ordering::Relaxed);
    }
    // TIR DE FORCE, TIR QUI EFFACE (Kerosene's Force Gun, Delete Gun): what was hit, neither the player nor its vehicle.
    let mine = native(N_VEHICLE_OF, &[c0, c1, 0]).map(|r| (r[0], r[1]));
    let other = e0 | e1 != 0 && (e0, e1) != (c0, c1) && mine != Some((e0, e1));
    if other && held & H_FORCE != 0 {
        gojo_throw(e0, e1, [dx * 40.0, dy * 40.0, dz * 40.0 + 8.0]);
    }
    if other && held & H_DELETE != 0 {
        #[repr(C, align(16))]
        struct Handle([u64; 2]);
        let mut handle = Handle([e0, e1]);
        native(N_MISSION_ENTITY, &[e0, e1, 1, 1]);
        native(N_DELETE, &[handle.0.as_mut_ptr() as u64]);
        DELETED.fetch_add(1, Ordering::Relaxed);
    }
    if !blast {
        SHOT_AT.store(now, Ordering::Relaxed);
        return;
    }
    let one = 1f32.to_bits() as u64;
    // TAILLE DES EXPLOSIONS: X2 the game's size, up to ten times it.
    let size = (larp_modmenu::features::multiplier(3) as f32 / 2.0).clamp(1.0, 10.0);
    let kind = if explosive { EXPLOSION_GRENADE } else { EXPLOSION_FIRE };
    native(N_EXPLOSION, &[end[0], end[1], kind, size.to_bits() as u64, 1, 0, if explosive { one } else { 0 }]);
    SHOT_AT.store(now, Ordering::Relaxed);
    SHOTS.fetch_add(1, Ordering::Relaxed);
}

/// TIR DE VEHICULES: the vehicle just made (its handle) put 6 m ahead of the camera drawn on screen, facing along it,
/// and thrown along it at 60 m/s.
fn vehicle_throw(v0: u64, v1: u64) {
    let Some(((x, y, z), (dx, dy, dz))) = shown_view() else { return };
    let ahead = 6.0;
    let (px, py, pz) = (x + dx * ahead, y + dy * ahead, z + dz * ahead);
    // Not held still (the spawner's vehicle floats until it is let go).
    native(N_FREEZE_POSITION, &[v0, v1, 0]);
    native(N_SET_COORDS, &[v0, v1, pack(px, py), pz.to_bits() as u64, 0, 0, 0, 0, 0]);
    let heading = (-dx).atan2(dy).to_degrees();
    native(N_SET_HEADING, &[v0, v1, heading.to_bits() as u64]);
    let speed = 60.0;
    set_velocity(v0, v1, dx * speed, dy * speed, dz * speed);
    VGUN_THROWS.fetch_add(1, Ordering::Relaxed);
}

/// GARDES DU CORPS: a character of `model` (loaded) made 2 m in front of the player's, facing the same way; it is set
/// up [`GUARD_SETTLE_MS`] later (see [`bodyguard_setup`]) unless the study asked for the creation alone.
fn bodyguard_make(model: u64, c0: u64, c1: u64) {
    let (Some([xy, zw, ..]), Some([h, ..])) = (native(N_COORDS, &[c0, c1, 1]), native(N_HEADING, &[c0, c1])) else { return };
    let heading = f32::from_bits(h as u32);
    let (x, y, z) = (f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32), f32::from_bits(zw as u32));
    // Each one at its own place around the character (2.5 m, 72 degrees apart, the first in front), so that the one
    // found after is the new one; moved to the nearest safe place on the ground (navigation mesh) when the title gives
    // one within 6 m of the character (made inside walls in a narrow alley, three of five were never found: session
    // 2026-12-01_08-17-42_auto), else at the character's own place.
    let r = (heading + 72.0 * GUARD_COUNT.load(Ordering::Relaxed) as f32).to_radians();
    let (px, py, pz) = (x, y, z);
    let (x, y) = (x - r.sin() * 2.5, y + r.cos() * 2.5);
    #[repr(C, align(16))]
    struct Out([f32; 8]);
    let mut out = Out([f32::NAN; 8]);
    let asked = pack(x, y);
    let safe = native(N_SAFE_COORD, &[asked, z.to_bits() as u64, 1, out.0.as_mut_ptr() as u64, 0]).is_some_and(|r| r[0] & 0xFF != 0);
    let (sx, sy, sz) = (out.0[0], out.0[1], out.0[2]);
    let near = |ax: f32, ay: f32, az: f32| ((ax - px).powi(2) + (ay - py).powi(2)).sqrt() < 6.0 && (az - pz).abs() < 3.0;
    let (x, y, z) = if safe && sx.is_finite() && sy.is_finite() && sz.is_finite() && near(sx, sy, sz) {
        GUARD_PLACES[0].fetch_add(1, Ordering::Relaxed);
        (sx, sy, sz + 0.1)
    } else if safe {
        GUARD_PLACES[1].fetch_add(1, Ordering::Relaxed);
        (px - r.sin() * 0.8, py + r.cos() * 0.8, pz)
    } else {
        GUARD_PLACES[2].fetch_add(1, Ordering::Relaxed);
        (x, y, z)
    };
    let at = x.to_bits() as u64 | (y.to_bits() as u64) << 32;
    // Model, position, heading, not networked, not the script's own (with 1, its record in the running script's memory
    // was walked at the wrong size depending on the character: Abe Gonzales crashed after Zach, the player's session
    // 2026-12-01_07-19-05), then 0 for the options (slots 6 to 12).
    let Some([made, ..]) = native(N_CREATE_PED, &[model, at, z.to_bits() as u64, heading.to_bits() as u64, 0, 0, 0, 0, 0, 0, 0, 0, 0]) else { return };
    let seen = [model | 1 << 63, made, 0, 0, 0, 0];
    let mut words = [0u8; 64];
    if made > 0x1_0000 && read(made as usize, &mut words) {
        for (i, c) in words.chunks_exact(8).enumerate() {
            GUARD_ANSWER_WORDS[i + 1].store(u64::from_le_bytes(c.try_into().unwrap_or_default()), Ordering::Relaxed);
        }
        GUARD_ANSWER_WORDS[0].store(made, Ordering::Relaxed);
        // The object CREATE_PED leaves in the running script's collected heap ({a per-model type, a count, 0x30000}):
        // its sweep (RVA 0x558F170) takes the object's size from that type and, for some models, walked past it and
        // read 0x30000 as an object (RVA 0x558F1EA; Abe Gonzales, sessions 2026-12-01_07-19-05 and 07-46-12_auto).
        // Nothing of ours holds it: its three words cleared, the sweep steps over them as free space.
        let count = u64::from_le_bytes(words[8..16].try_into().unwrap_or_default());
        let mark = u64::from_le_bytes(words[16..24].try_into().unwrap_or_default());
        if count < 0x100 && mark == 0x3_0000 {
            // SAFETY: the 24 bytes just read at the address CREATE_PED answered, in the title's heap, on its thread.
            unsafe { std::ptr::write_bytes(made as *mut u8, 0, 24) };
            GUARD_ANSWER_CLEARED.fetch_add(1, Ordering::Relaxed);
        }
    }
    for (a, v) in GUARD_SEEN.iter().zip(seen).rev() {
        a.store(v, Ordering::Relaxed);
    }
    if larp_modmenu::features::guard_setup() || SWAP_NEXT.load(Ordering::Relaxed) || FOE_NEXT.load(Ordering::Relaxed) {
        GUARD_MADE[0].store(model, Ordering::Relaxed);
        GUARD_MADE[2].store(at, Ordering::Relaxed);
        GUARD_MADE[3].store(z.to_bits() as u64, Ordering::Relaxed);
        GUARD_TRIES.store(0, Ordering::Relaxed);
        GUARD_MADE[1].store(waypoint_clock().max(1), Ordering::Relaxed);
    }
}

/// The character made [`GUARD_SETTLE_MS`] ago: the nearest one to where it was made (2 m), taken only if its model
/// is the one asked (never another character); then kept by the script (mission entity), in the player's group (it
/// follows and fights for it) and relationship group, a good shot, invincible. What came of it in [`GUARD_SEEN`].
fn bodyguard_setup(c0: u64, c1: u64) {
    // Looked for by its model around its place, out to 30 m (under fire the new characters ran off at once and were
    // never found within 6 m, staying unarmed passers-by fleeing: the player's session 2026-12-01_12-44-23), from its
    // place then on rings of 3, 6, 10, 16 and 24 m; six tries 400 ms apart; never the player or a guard already.
    const TRIES: usize = 6;
    let tries = GUARD_TRIES.load(Ordering::Relaxed) as usize;
    let model = GUARD_MADE[0].load(Ordering::Relaxed);
    let (at, z) = (GUARD_MADE[2].load(Ordering::Relaxed), GUARD_MADE[3].load(Ordering::Relaxed));
    let (ax, ay) = (f32::from_bits(at as u32), f32::from_bits((at >> 32) as u32));
    let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // First among all the characters (the pool): the nearest one of the model to where it was made, within 40 m, never
    // the player, a guard or the story's character kept apart. GET_CLOSEST_PED gives one character per point, and around
    // the player that one was the player, a guard or a policeman (the player's session 2026-12-02_11-58-01, 3 stars, 12
    // hostiles: two guards made, never found on the rings, fled as passers-by).
    let kept_apart = *SWAP_ORIGINAL.lock().unwrap_or_else(|e| e.into_inner());
    let pool = character_pool();
    let in_pool = pool
        .iter()
        .copied()
        .filter(|&h| h != (c0, c1) && !guards.contains(&h) && Some(h) != kept_apart)
        .filter(|&(h0, h1)| native(N_ENTITY_MODEL, &[h0, h1]).map_or(0, |r| r[0]) == model)
        .filter_map(|(h0, h1)| {
            let (x, y, _) = vector(native(N_COORDS, &[h0, h1, 1])?);
            let d = ((x - ax).powi(2) + (y - ay).powi(2)).sqrt();
            (d.is_finite() && d <= 40.0).then_some((d, (h0, h1)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((d, (_, h1))) = in_pool {
        GUARD_FOUND_IN_POOL.fetch_add(1, Ordering::Relaxed);
        tracing::info!(made = format_args!("{:x}", h1), distance = d, characters = pool.len(), tries, "mod menu: the character made found in the character pool");
    }
    let mut points = if in_pool.is_some() { Vec::new() } else { vec![(ax, ay, 1.5f32)] };
    for (ring, within) in [(3.0f32, 2.5f32), (6.0, 3.0), (10.0, 4.0), (16.0, 6.0), (24.0, 8.0)] {
        if in_pool.is_some() {
            break;
        }
        for k in 0..8 {
            let a = (k as f32 * 45.0 + ring * 7.0).to_radians();
            points.push((ax + a.cos() * ring, ay + a.sin() * ring, within));
        }
    }
    let mut picked = in_pool.map(|(_, h)| h);
    for (x, y, within) in points {
        #[repr(C, align(16))]
        struct Place([u64; 4]);
        let mut found = Place([0; 4]);
        let near = native(N_CLOSEST_PED, &[pack(x, y), z, within.to_bits() as u64, 1, 1, found.0.as_mut_ptr() as u64, 0, 1, 0, 0])
            .is_some_and(|r| r[0] & 0xFF != 0);
        let (f0, f1) = (found.0[0], found.0[1]);
        if !near || f0 | f1 == 0 || (f0, f1) == (c0, c1) || guards.contains(&(f0, f1)) {
            continue;
        }
        if native(N_ENTITY_MODEL, &[f0, f1]).map_or(0, |r| r[0]) == model {
            picked = Some((f0, f1));
            break;
        }
    }
    if picked.is_none() && tries + 1 < TRIES {
        GUARD_TRIES.store(tries as u32 + 1, Ordering::Relaxed);
        // Again in 400 ms (the setup comes GUARD_SETTLE_MS after GUARD_MADE[1]).
        GUARD_MADE[1].store((waypoint_clock() + 400).saturating_sub(GUARD_SETTLE_MS).max(1), Ordering::Relaxed);
        return;
    }
    GUARD_TRIES.store(0, Ordering::Relaxed);
    GUARD_MADE[0].store(0, Ordering::Relaxed);
    GUARD_MADE[1].store(0, Ordering::Relaxed);
    if SWAP_NEXT.swap(false, Ordering::Relaxed) {
        match picked {
            Some((g0, g1)) => player_swap(g0, g1, c0, c1),
            None => {
                SWAP_FAILED.fetch_add(1, Ordering::Relaxed);
                tracing::warn!(model = format_args!("{model:#018x}"), "mod menu: character change: the character made was not found");
                larp_modmenu::set_spawn_status("CHARACTER : NOT FOUND AFTER CREATION");
            }
        }
        return;
    }
    if FOE_NEXT.swap(false, Ordering::Relaxed) {
        match picked {
            Some((g0, g1)) => foe_setup(g0, g1, c0, c1),
            None => tracing::warn!(model = format_args!("{model:#018x}"), "mod menu: TEST enemy: the character made was not found"),
        }
        return;
    }
    let (g0, g1) = picked.unwrap_or((0, 0));
    guard_setup(g0, g1, if picked.is_some() { model } else { 0 }, c0, c1);
}

/// CHANGER DE PERSONNAGE (experimental). The character model asked for is made beside the player's character (as a
/// bodyguard, [`bodyguard_make`]), found by its model ([`bodyguard_setup`]), then the title's own CHANGE_PLAYER_PED gives
/// it the player (player index, its handle, tasks not kept, 0, 0: the old character refreshed too, 0x284A940). The
/// story's character (Jason) is kept apart while another is played: kept by the script, invincible, deaf to events
/// (it stands), to be played again by REVENIR A JASON or Reset All ([`player_swap_back`]).
static SWAP_NEXT: AtomicBool = AtomicBool::new(false);
static SWAP_BACK: AtomicBool = AtomicBool::new(false);
/// The story's character while another is played (its handle), and the characters made to be played.
static SWAP_ORIGINAL: Mutex<Option<(u64, u64)>> = Mutex::new(None);
static SWAP_MADE: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());
static SWAP_DONE: AtomicU32 = AtomicU32::new(0);
static SWAP_FAILED: AtomicU32 = AtomicU32::new(0);

/// The local player's index for the natives that take one: 0. Their player getter (RVA 0x4B0330) gives the player for
/// index 0 only, and PLAYER_ID's answer is not an index (its low byte was 0xD0: CHANGE_PLAYER_PED refused, the player's
/// session 2026-12-02_19-58-06_gardes-voiture3; the free-aim target likewise never found one, `player_targets=0`).
fn player_index() -> u64 {
    0
}

fn player_swap(g0: u64, g1: u64, c0: u64, c1: u64) {
    native(N_MISSION_ENTITY, &[g0, g1, 1, 1]);
    let player = player_index();
    let changed = native(N_CHANGE_PLAYER, &[player, g0, g1, 0, 0, 0]).is_some_and(|r| r[0] & 0xFF != 0);
    let now = native(N_PLAYER_PED, &[0]).map(|r| (r[0], r[1]));
    if changed {
        SWAP_DONE.fetch_add(1, Ordering::Relaxed);
        let mut original = SWAP_ORIGINAL.lock().unwrap_or_else(|e| e.into_inner());
        if original.is_none() {
            *original = Some((c0, c1));
            // The story's character kept where it stands, unharmed, until it is played again.
            native(N_MISSION_ENTITY, &[c0, c1, 1, 1]);
            native(N_INVINCIBLE, &[c0, c1, 1]);
            native(N_BLOCK_EVENTS, &[c0, c1, 1]);
        } else if *original != Some((c0, c1)) {
            // A character made earlier and played until now: left to the title as a passer-by.
            native(N_MISSION_ENTITY, &[c0, c1, 0, 0]);
        }
        SWAP_MADE.lock().unwrap_or_else(|e| e.into_inner()).push((g0, g1));
        larp_modmenu::set_spawn_status("CHARACTER : TAKEN OVER (PICK JASON TO GO BACK)");
    } else {
        SWAP_FAILED.fetch_add(1, Ordering::Relaxed);
        native(N_MISSION_ENTITY, &[g0, g1, 0, 0]);
        larp_modmenu::set_spawn_status("CHARACTER : THE GAME REFUSED THE SWITCH");
    }
    tracing::info!(changed, player, made = format_args!("{:x}", g1), before = format_args!("{:x}", c1), after = ?now.map(|(_, b)| format!("{b:x}")), "mod menu: character change (CHANGE_PLAYER_PED)");
}

/// The story's character played again where the played one stands (moved there first), the played one left to the
/// title. Nothing when none was changed.
fn player_swap_back(c0: u64, c1: u64) {
    let Some((o0, o1)) = *SWAP_ORIGINAL.lock().unwrap_or_else(|e| e.into_inner()) else {
        larp_modmenu::set_spawn_status("JASON : ALREADY PLAYED");
        return;
    };
    if (o0, o1) == (c0, c1) {
        *SWAP_ORIGINAL.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
        native(N_SET_COORDS, &[o0, o1, xy, zw & 0xFFFF_FFFF, 0, 0, 0, 0, 0]);
    }
    let changed = native(N_CHANGE_PLAYER, &[player_index(), o0, o1, 0, 0, 0]).is_some_and(|r| r[0] & 0xFF != 0);
    if changed {
        *SWAP_ORIGINAL.lock().unwrap_or_else(|e| e.into_inner()) = None;
        native(N_BLOCK_EVENTS, &[o0, o1, 0]);
        native(N_INVINCIBLE, &[o0, o1, 0]);
        native(N_MISSION_ENTITY, &[c0, c1, 0, 0]);
        SWAP_MADE.lock().unwrap_or_else(|e| e.into_inner()).clear();
        larp_modmenu::set_spawn_status("JASON : BACK");
    } else {
        SWAP_FAILED.fetch_add(1, Ordering::Relaxed);
        larp_modmenu::set_spawn_status("JASON : THE GAME REFUSED THE SWITCH");
    }
    tracing::info!(changed, jason = format_args!("{o1:x}"), played = format_args!("{c1:x}"), "mod menu: character change back to the story's character");
}

/// RECRUTER: the nearest pedestrian within 15 m of the player's character (never it) made a bodyguard.
fn bodyguard_recruit(c0: u64, c1: u64) {
    let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) else { return };
    #[repr(C, align(16))]
    struct Place([u64; 4]);
    let mut found = Place([0; 4]);
    let near = native(N_CLOSEST_PED, &[xy, zw, 15f32.to_bits() as u64, 1, 1, found.0.as_mut_ptr() as u64, 0, 1, 0, 0]).is_some_and(|r| r[0] & 0xFF != 0);
    let (f0, f1) = (found.0[0], found.0[1]);
    let ok = near && f0 | f1 != 0 && (f0, f1) != (c0, c1);
    let model = if ok { native(N_ENTITY_MODEL, &[f0, f1]).map_or(0, |r| r[0]) } else { 0 };
    let (g0, g1) = if ok { (f0, f1) } else { (0, 0) };
    guard_setup(g0, g1, model, c0, c1);
}

/// The bodyguards keep with the player: on foot, told to follow it (each at its own place around it, persistently; told
/// again when more than 6 m away, every 5 s at most; brought next to it past 80 m), unless they are fighting (8 s after
/// an attack, within 30 m); the player in a vehicle, each one told to get in at its own seat (its passengers in order),
/// put in that seat after 8 s; the player out of it, they get out.
/// LUCIA'S OWN BEHAVIOUR ON THE GUARDS (the player, 02/12: "un copier-coller de Lucia, pas une réplique").
/// Session 2026-12-02_05-18-03 (each character's running list, the tasks component's word pairs at +0x350): Lucia
/// always runs task 0x1AE (268 of 284 lists), a guard 0x21 (270 of 270), the player 0x10. In the title's code:
/// - the default task chooser 0x44CB70 makes 0x1AE (class 0x66D3810, constructor 0x4AE6F50, type at +0xD0) for a
///   character that has the buddy component (component slot 0xE: 0x4E725B0), its flag at +0x90 bit 1 off (0x36003B0)
///   and its component 0x12's byte +0x2B as checked;
/// - the buddy component's activation 0x39A1380 (queued as 0x39A1370 by its initialisation 0x39A0D20) reads whom the
///   character follows (component 0x23 +0xE80), sets its config and combat, and, while 0x1AE is not in its list, asks
///   the chooser and puts the task in;
/// - the buddy component is added by the buddy system's facet (object 0x99480E0, vtable 0x6562FA0): slot 1 = 0x3F1A860
///   (system, entity, entity index, 0: takes one from the pool, puts it in slot 0xE, then slot 4 = 0x3F1AB00 sets the
///   entity and runs 0x39A0D20, which also puts the character in Lucia's group a448ef1c when 0x4E238F0 says so).
/// So a guard gets the buddy component the title's way, and the title then drives it as it drives Lucia. The pool's
/// emptiness is checked first (0x3F1A860 stops on int3 when its pool is full). A guard running 0x1AE gets no order of
/// ours (follow, vehicle, combat, weapon).
const BUDDY_SYSTEM_RVA: usize = 0x0994_80E0;
const BUDDY_SYSTEM_VTABLE: usize = 0x0656_2FA0;
const BUDDY_ADD_RVA: usize = 0x03F1_A860;
const BUDDY_ADD_HEAD: [u8; 16] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x44, 0x89, 0xC0, 0x4C, 0x89, 0xCB, 0x44];
const BUDDY_INIT_RVA: usize = 0x03F1_AB00;
const BUDDY_POOL_RVA: usize = 0x099A_B0B8;
/// The buddy component's relationship hash setter (0x39A1330: component, hash; writes +0x680, then the character's
/// relationship group): the buddy initialisation 0x39A0D20 calls it with 0xA448EF1C only for a playable character
/// (0x4E238F0), so Lucia's component holds it and a guard's stayed 0, and 0x39A2920 never found whom it goes with
/// (+0x664 0x20001 for her, 0x1FFFF for it; session 2026-12-02_08-07-07_lucia-duo). Called the same for the guards.
const BUDDY_GROUP_SET_RVA: usize = 0x039A_1330;
const BUDDY_GROUP_SET_HEAD: [u8; 16] = [0x56, 0x48, 0x83, 0xEC, 0x20, 0x89, 0x91, 0x80, 0x06, 0x00, 0x00, 0x48, 0x89, 0xCE, 0x48, 0x8B];
const LUCIA_RELATIONSHIP: u32 = 0xA448_EF1C;
const LUCIA_TASK: u16 = 0x1AE;
/// Per guard: the last outcome (0 component given, 5 a function not this build's, 6 the veto not put in, 7 not a
/// character, 8 the pool full, 9 it had one already), when it was last tried and how often.
static LUCIA_COPY: Mutex<Vec<((u64, u64), u8, u64, u32)>> = Mutex::new(Vec::new());
static LUCIA_COPY_SENT: AtomicU32 = AtomicU32::new(0);
static LUCIA_DRIVEN: AtomicU32 = AtomicU32::new(0);
static LUCIA_COPY_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Per guard: since when it has been over 50 m from the player.
static LUCIA_STUCK: Mutex<Vec<((u64, u64), u64)>> = Mutex::new(Vec::new());
/// Per guard: when its flee was last taken away; the title's flee task type (IS_PED_FLEEING reads 0xCF).
static LUCIA_FLEE: Mutex<Vec<((u64, u64), u64)>> = Mutex::new(Vec::new());
const FLEE_TASK_TYPE: u16 = 0xCF;
/// Per guard: since when the player has been out of a vehicle with the guard still in one, when last told to leave.
static LUCIA_OUT: Mutex<Vec<((u64, u64), u64, u64)>> = Mutex::new(Vec::new());
/// The guards whose non-temporary events were unblocked once they ran Lucia's task.
static LUCIA_HEARING: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());
/// The guards whose script task was taken away once they ran Lucia's task (how often, when last).
static LUCIA_CLEARED: Mutex<Vec<((u64, u64), u32, u64)>> = Mutex::new(Vec::new());
/// The title's task type for scripts' orders (constructors 0x34F04xx.. write it at +0xD0).
const SCRIPT_TASK: u16 = 0x108;

fn checked_at(rva: usize, head: &[u8]) -> usize {
    let image = IMAGE.0.load(Ordering::Relaxed);
    let mut b = [0u8; 16];
    let b = &mut b[..head.len()];
    if image != 0 && read(image + rva, b) && b == head { image + rva } else { 0 }
}

fn word_at(at: usize) -> usize {
    let mut b = [0u8; 8];
    if at != 0 && read(at, &mut b) { u64::from_le_bytes(b) as usize } else { 0 }
}

/// THE BUDDY COMPONENT KEPT (session 2026-12-02_07-08-24: given three times, taken away three times; Lucia's kept).
/// The buddy system's removal (facet slot 2 = 0x3F1A9A0) first asks each of its vetoes (count at facet +0x12C, room at
/// +0x128, entries {context, function(context, character's full index) -> bool} at the pointer +0x130) and removes
/// nothing when one answers yes. Ours answers yes for the guards' characters (their entities kept in GUARD_ENTITIES at
/// every pass, so a guard sent away is no longer kept), put in once on the title's thread.
static BUDDY_VETO: AtomicBool = AtomicBool::new(false);
static BUDDY_VETOED: AtomicU32 = AtomicU32::new(0);

extern "win64" fn buddy_veto(_context: usize, index: u32) -> bool {
    for slot in &GUARD_ENTITIES[..8] {
        let entity = slot.load(Ordering::Relaxed) as usize;
        let mut ix = [0u8; 4];
        if entity != 0 && read(entity + 0x9C, &mut ix) && u32::from_le_bytes(ix) == index {
            BUDDY_VETOED.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    false
}

/// Our veto put in the buddy system's list (once; its room and our absence checked); whether it is there.
fn install_buddy_veto() -> bool {
    if BUDDY_VETO.load(Ordering::Relaxed) {
        return true;
    }
    let image = IMAGE.0.load(Ordering::Relaxed);
    let system = image + BUDDY_SYSTEM_RVA;
    if image == 0 || word_at(system) != image + BUDDY_SYSTEM_VTABLE {
        return false;
    }
    let mut head = [0u8; 8];
    if !read(system + 0x128, &mut head) {
        return false;
    }
    let (room, count) = (u32::from_le_bytes(head[..4].try_into().unwrap_or_default()), u32::from_le_bytes(head[4..].try_into().unwrap_or_default()));
    let entries = word_at(system + 0x130);
    let ours = buddy_veto as *const () as usize;
    if entries < 0x10000 || count >= room || room > 0x100 {
        return false;
    }
    for k in 0..count as usize {
        if word_at(entries + k * 16 + 8) == ours {
            BUDDY_VETO.store(true, Ordering::Relaxed);
            return true;
        }
    }
    // SAFETY: the buddy system's own veto list (its room checked above), an entry written whole then counted, on the
    // title's thread, as the title's own registrations add theirs.
    unsafe {
        std::ptr::write_unaligned((entries + count as usize * 16) as *mut [u64; 2], [0, ours as u64]);
        std::ptr::write_unaligned((system + 0x12C) as *mut u32, count + 1);
    }
    BUDDY_VETO.store(true, Ordering::Relaxed);
    LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("our veto put in the buddy system's list (entry {count} of room {room})"));
    true
}

/// The buddy component given to a guard the title's way (see above); the outcome.
fn give_buddy_component(g0: u64, g1: u64) -> u8 {
    let image = IMAGE.0.load(Ordering::Relaxed);
    if !install_buddy_veto() {
        return 6;
    }
    let add = checked_at(BUDDY_ADD_RVA, &BUDDY_ADD_HEAD);
    let system = image + BUDDY_SYSTEM_RVA;
    let vt = word_at(system);
    if image == 0 || add == 0 || vt != image + BUDDY_SYSTEM_VTABLE || word_at(vt + 8) != add || word_at(vt + 0x20) != image + BUDDY_INIT_RVA {
        return 5;
    }
    let entity = entity_of_handle(g0, g1);
    let mut ix = [0u8; 4];
    if entity == 0 || !read(entity + 0x9C, &mut ix) {
        return 7;
    }
    let index = u32::from_le_bytes(ix);
    if index & 0x3E_0000 != 0x6_0000 {
        return 7;
    }
    // Lucia's own group first (its leader the player), else the player's: the buddy's activation reads whom it follows
    // from the group record (component 0x23), which the guards never had.
    let lucia = {
        let (f, _) = find_in_character_pool(LUCIA_MODEL);
        f
    };
    let group = lucia
        .and_then(|(l0, l1)| native(N_GROUP_OF, &[l0, l1]))
        .filter(|r| r[0] | r[1] != 0)
        .map(|r| (r[0], r[1], "lucia's"))
        .or_else(|| {
            let [c0, c1, ..] = native(N_PLAYER_PED, &[0])?;
            native(N_GROUP_OF, &[c0, c1]).filter(|r| r[0] | r[1] != 0).map(|r| (r[0], r[1], "the player's"))
        });
    if let Some((q0, q1, whose)) = group {
        native(N_GROUP_MEMBER, &[g0, g1, q0, q1]);
        LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!(
            "guard {g1:x}: put in {whose} group {q0:#x}:{q1:#x}; group record now {}",
            component(g0, g1, FOLLOW_RECORD_RVA) != 0
        ));
    }
    let pool = word_at(image + BUDDY_POOL_RVA);
    let mut free = [0u8; 4];
    if pool == 0 || !read(pool + 0x20, &mut free) || u32::from_le_bytes(free) == 0x1_FFFE {
        return 8;
    }
    // SAFETY: the buddy system's own slot 1, checked by its bytes and by the facet's vtable (its slot 4 too), called as
    // the title calls it (the facet, the character's entity and full index, no component of ours) on the title's
    // thread, its pool checked not full first.
    let f = unsafe { std::mem::transmute::<usize, extern "win64" fn(usize, usize, u32, usize) -> usize>(add) };
    let component = f(system, entity, index, 0);
    if component == 0 {
        return 9;
    }
    // Its relationship hash, as the title sets Lucia's (see BUDDY_GROUP_SET_RVA).
    let set = checked_at(BUDDY_GROUP_SET_RVA, &BUDDY_GROUP_SET_HEAD);
    if set != 0 {
        // SAFETY: the title's setter checked by its bytes, called as 0x39A0D20 calls it (the new component, the hash),
        // on the title's thread.
        let f = unsafe { std::mem::transmute::<usize, extern "win64" fn(usize, u32)>(set) };
        f(component, LUCIA_RELATIONSHIP);
    }
    LUCIA_COPY_SENT.fetch_add(1, Ordering::Relaxed);
    LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: buddy component given at {component:#x}, relationship {}", if set != 0 { "set as Lucia's" } else { "setter unlike" }));
    0
}

/// The buddy component of a character (component slot 0xE, the title's getter 0x7BA8D0), 0: none.
const BUDDY_COMPONENT_RVA: usize = 0x007B_A8D0;
const BUDDY_COMPONENT_LEN: usize = 0xD00;
/// The title's lookup of a running task by type (0x4F3EA40: the tasks component's +0x650 object, the type), as
/// 0x36C6280 uses it; Lucia's 0x1AE found this way in session 2026-12-02_05-46-32 (class 0x66D3810).
const TASK_FIND_RVA: usize = 0x04F3_EA40;
const TASK_FIND_HEAD: [u8; 16] = [0x44, 0x8B, 0x41, 0x10, 0x41, 0x83, 0xF8, 0xFF, 0x0F, 0x85, 0x12, 0x00, 0x00, 0x00, 0x31, 0xC0];
const LUCIA_TASK_LEN: usize = 0xB00;
/// The follow record (component 0x23, getter 0x4F02DE0; +0xE80 = whom it follows).
const FOLLOW_RECORD_RVA: usize = 0x04F0_2DE0;

fn task_of_type(g0: u64, g1: u64, ty: u32) -> usize {
    let find = checked_at(TASK_FIND_RVA, &TASK_FIND_HEAD);
    let tasks = component(g0, g1, TASKS_RVA);
    let manager = if tasks != 0 { word_at(tasks + 0x650) } else { 0 };
    if find == 0 || manager < 0x10000 {
        return 0;
    }
    // SAFETY: the title's lookup checked by its bytes (the +0x650 object, the type), on the title's thread.
    let f = unsafe { std::mem::transmute::<usize, extern "win64" fn(usize, u32) -> usize>(find) };
    f(manager, ty)
}

fn word_diff(a: &[u8], b: &[u8], from: usize, base: usize) -> Vec<String> {
    let mut out = Vec::new();
    for o in (from..a.len().min(b.len())).step_by(4) {
        let (x, y) = (u32::from_le_bytes(a[o..o + 4].try_into().unwrap_or_default()), u32::from_le_bytes(b[o..o + 4].try_into().unwrap_or_default()));
        if x != y {
            out.push(format!("+{:#x}:{x:#x}/{y:#x}", base + o));
        }
    }
    out
}
static BUDDY_DIFF_AT: AtomicU64 = AtomicU64::new(0);
static BUDDY_DIFF_LAST: Mutex<String> = Mutex::new(String::new());
static BUDDY_DIFF_LINES: AtomicU32 = AtomicU32::new(0);
static LUCIA_SEEN: Mutex<(u64, u64, u64)> = Mutex::new((0, 0, 0));

/// A character's running list as word pairs (type and its low word: its place in the tree).
fn running_pairs(g0: u64, g1: u64) -> String {
    let tasks = component(g0, g1, TASKS_RVA);
    let mut out = Vec::new();
    let mut count = [0u8; 4];
    if tasks != 0 && read(tasks + 0x3B8, &mut count) {
        for i in 0..u32::from_le_bytes(count).min(32) as usize {
            let mut e = [0u8; 4];
            if read(tasks + 0x350 + 4 * i, &mut e) {
                out.push(format!("{:#x}(+{:#x})", u16::from_le_bytes([e[2], e[3]]), u16::from_le_bytes([e[0], e[1]])));
            }
        }
    }
    out.join(" ")
}

/// COMPARING (the player, 02/12: the guard follows late, never gets in the car; Lucia is right beside him): every 5 s,
/// the 32-bit words where Lucia's buddy component and a driven guard's differ (0x10..0xD00, the owner at +8 left out),
/// with both running lists, logged when it changes (150 lines at most). Memory reads only.
fn buddy_diff(g0: u64, g1: u64, now: u64) {
    if now.saturating_sub(BUDDY_DIFF_AT.load(Ordering::Relaxed)) < 5_000 || BUDDY_DIFF_LINES.load(Ordering::Relaxed) >= 150 {
        return;
    }
    BUDDY_DIFF_AT.store(now.max(1), Ordering::Relaxed);
    let (l0, l1) = {
        let mut seen = LUCIA_SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if seen.2 == 0 || now.saturating_sub(seen.2) >= 10_000 || seen.0 | seen.1 == 0 {
            let (f, _) = find_in_character_pool(LUCIA_MODEL);
            let (h0, h1) = f.unwrap_or((0, 0));
            *seen = (h0, h1, now.max(1));
        }
        (seen.0, seen.1)
    };
    if l0 | l1 == 0 {
        return;
    }
    let (hers, his) = (component(l0, l1, BUDDY_COMPONENT_RVA), component(g0, g1, BUDDY_COMPONENT_RVA));
    // Her buddy mode word +0x684 copied onto the guard's (1 for her in the duo, 0 for a guard: which places around the
    // player the buddy takes, 0x39A3C80 reading it; the title sets it in pairs by scripts' natives, 0x39A7210 and
    // 0x39A6AC0). Session 2026-12-02_09-51 lucia-duo: with her relationship hash set, the guards' components differed
    // from hers by 8 words, timestamps and this one.
    let mut mode = [0u8; 4];
    if hers != 0 && his != 0 && read(hers + 0x684, &mut mode) {
        let m = u32::from_le_bytes(mode);
        if m <= 1 {
            // SAFETY: the guard's buddy component (the title's getter), its mode word, on the title's thread.
            unsafe { std::ptr::write_unaligned((his + 0x684) as *mut u32, m) };
        }
    }
    let (mut a, mut b) = (vec![0u8; BUDDY_COMPONENT_LEN], vec![0u8; BUDDY_COMPONENT_LEN]);
    if hers == 0 || his == 0 || !read(hers, &mut a) || !read(his, &mut b) {
        let line = format!("buddy components: lucia {hers:#x} guard {his:#x} (one missing or unreadable)");
        let mut last = BUDDY_DIFF_LAST.lock().unwrap_or_else(|e| e.into_inner());
        if *last != line {
            *last = line.clone();
            BUDDY_DIFF_LINES.fetch_add(1, Ordering::Relaxed);
            LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(line);
        }
        return;
    }
    let mut diffs = Vec::new();
    for o in (0x10..BUDDY_COMPONENT_LEN).step_by(4) {
        let (x, y) = (u32::from_le_bytes(a[o..o + 4].try_into().unwrap_or_default()), u32::from_le_bytes(b[o..o + 4].try_into().unwrap_or_default()));
        if x != y {
            diffs.push(format!("+{o:#x}:{x:#x}/{y:#x}"));
        }
    }
    // Their 0x1AE task objects (vtable at +0 checked the same), whom they follow, their weapon in hand.
    let (ta, tb) = (task_of_type(l0, l1, LUCIA_TASK as u32), task_of_type(g0, g1, LUCIA_TASK as u32));
    let (mut x, mut y) = (vec![0u8; LUCIA_TASK_LEN], vec![0u8; LUCIA_TASK_LEN]);
    let task_part = if ta != 0 && tb != 0 && read(ta, &mut x) && read(tb, &mut y) {
        let d = word_diff(&x, &y, 8, 0);
        format!("task 0x1ae vt {:#x}/{:#x}, {} words: {}", word_at(ta).wrapping_sub(IMAGE.0.load(Ordering::Relaxed)), word_at(tb).wrapping_sub(IMAGE.0.load(Ordering::Relaxed)), d.len(), d.iter().take(150).cloned().collect::<Vec<_>>().join(" "))
    } else {
        format!("task 0x1ae lucia {ta:#x} guard {tb:#x}")
    };
    let (fa, fb) = (component(l0, l1, FOLLOW_RECORD_RVA), component(g0, g1, FOLLOW_RECORD_RVA));
    let (mut p, mut q) = (vec![0u8; 0x100], vec![0u8; 0x100]);
    let follow_part = if fa != 0 && fb != 0 && read(fa + 0xE00, &mut p) && read(fb + 0xE00, &mut q) {
        format!("follow record +0xe80 {:#x}/{:#x}, diff {}", u32::from_le_bytes(p[0x80..0x84].try_into().unwrap_or_default()), u32::from_le_bytes(q[0x80..0x84].try_into().unwrap_or_default()), word_diff(&p, &q, 0, 0xE00).join(" "))
    } else {
        format!("follow record lucia {fa:#x} guard {fb:#x}")
    };
    let armed = |h0: u64, h1: u64| native(N_ARMED, &[h0, h1, 7]).is_some_and(|r| r[0] & 0xFF != 0);
    let from_player = |h0: u64, h1: u64| -> f32 {
        let Some([c0, c1, ..]) = native(N_PLAYER_PED, &[0]) else { return f32::NAN };
        match (native(N_COORDS, &[c0, c1, 1]), native(N_COORDS, &[h0, h1, 1])) {
            (Some(p), Some(q)) => {
                let ((px, py, pz), (qx, qy, qz)) = (vector(p), vector(q));
                ((px - qx).powi(2) + (py - qy).powi(2) + (pz - qz).powi(2)).sqrt()
            }
            _ => f32::NAN,
        }
    };
    let line = format!(
        "buddy diff (lucia/guard, {} words): {} || {} || {} || armed {}/{} || from the player {:.1}/{:.1} m || lucia [{}] || guard [{}]",
        diffs.len(),
        diffs.iter().take(120).cloned().collect::<Vec<_>>().join(" "),
        task_part,
        follow_part,
        armed(l0, l1),
        armed(g0, g1),
        from_player(l0, l1),
        from_player(g0, g1),
        running_pairs(l0, l1),
        running_pairs(g0, g1)
    );
    let mut last = BUDDY_DIFF_LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != line {
        *last = line.clone();
        BUDDY_DIFF_LINES.fetch_add(1, Ordering::Relaxed);
        LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(line);
    }
}

/// Whether a guard runs Lucia's task 0x1AE (then the title drives it as it drives her); when not, the buddy component
/// given (three tries at most, 3 s apart).
/// The guards running Lucia's task getting into the player's vehicle before anything else, fights included: per guard,
/// since when the player has been in (ms), when it was last told (ms), whether its events are shut by us, and when it
/// was first told (ms).
static LUCIA_BOARD: Mutex<Vec<((u64, u64), u64, u64, bool, u64)>> = Mutex::new(Vec::new());
/// Guards set in their seat (SET_PED_INTO_VEHICLE) after failing to get in.
static LUCIA_SEATED: AtomicU32 = AtomicU32::new(0);

/// The player in a vehicle (1 s): a guard running Lucia's task, on foot, gets into its free seat, its fight broken off
/// (its events shut and its tasks cleared at once, then told to get in, again every 12 s while out); its events heard
/// again once seated or when the player is out, so that it shoots from the car and fights on foot. The player's session
/// 2026-12-02_15-00-14_gardes-arme: in the car under fire, the four guards kept aiming at the police beside it (the
/// buddy's own getting in waits for the end of its fight; Lucia's copy skipped our seat orders).
/// Not in 8 s after the first order, or 20 m from the vehicle (left behind), it is set in its seat (its seat empty;
/// every 3 s at most): session 2026-12-02_19-37-22_gardes-voiture, three guards got in and shot from the car, the fourth
/// stood at its door (tasks 0xD6 0xDA 0xF2; the order's time limit set nobody in), was left 145 m behind, set beside the
/// moving car by the 50 m bring-back twice, its getting-in task still running, and the game ended 6 s later.
fn lucia_board(g0: u64, g1: u64, player_vehicle: Option<(u64, u64)>, seat: Option<u64>, now: u64) {
    let mut board = LUCIA_BOARD.lock().unwrap_or_else(|e| e.into_inner());
    board.retain(|(g, _, _, _, _)| GUARDS.lock().unwrap_or_else(|e| e.into_inner()).contains(g));
    let at = match board.iter().position(|(g, _, _, _, _)| *g == (g0, g1)) {
        Some(p) => p,
        None => {
            board.push(((g0, g1), 0, 0, false, 0));
            board.len() - 1
        }
    };
    let guard_vehicle = match native(N_VEHICLE_OF, &[g0, g1, 0]) {
        Some([v0, v1, ..]) if v0 | v1 != 0 => Some((v0, v1)),
        _ => None,
    };
    let boarding = match (player_vehicle, seat) {
        (Some(v), Some(_)) => guard_vehicle != Some(v),
        _ => false,
    };
    if !boarding {
        board[at].1 = 0;
        board[at].2 = 0;
        board[at].4 = 0;
        if std::mem::take(&mut board[at].3) {
            native(N_BLOCK_EVENTS, &[g0, g1, 0]);
        }
        return;
    }
    let (Some((v0, v1)), Some(seat)) = (player_vehicle, seat) else { return };
    if board[at].1 == 0 {
        board[at].1 = now.max(1);
        return;
    }
    if now.saturating_sub(board[at].1) < 1_000 {
        return;
    }
    let far = match (native(N_COORDS, &[v0, v1, 1]), native(N_COORDS, &[g0, g1, 1])) {
        (Some(p), Some(q)) => {
            let ((px, py, pz), (qx, qy, qz)) = (vector(p), vector(q));
            ((px - qx).powi(2) + (py - qy).powi(2) + (pz - qz).powi(2)).sqrt()
        }
        _ => f32::NAN,
    };
    let first_told = board[at].4;
    let stuck = first_told != 0 && (now.saturating_sub(first_told) >= BOARD_TIMEOUT_MS || far > 20.0);
    if stuck {
        if board[at].2 != 0 && now.saturating_sub(board[at].2) < 3_000 {
            return;
        }
        board[at].2 = now.max(1);
        drop(board);
        let empty = matches!(native(N_IN_SEAT, &[v0, v1, seat]), Some([s0, s1, ..]) if s0 | s1 == 0);
        if empty {
            native(N_CLEAR_TASKS, &[g0, g1, 1]);
            native(N_INTO, &[g0, g1, v0, v1, seat]);
            LUCIA_SEATED.fetch_add(1, Ordering::Relaxed);
            LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: set in its seat {seat} ({far:.0} m from the vehicle, not in after its order)"));
        }
        return;
    }
    if board[at].2 != 0 && now.saturating_sub(board[at].2) < 12_000 {
        return;
    }
    let first = first_told == 0;
    board[at].2 = now.max(1);
    board[at].3 = true;
    if first {
        board[at].4 = now.max(1);
    }
    drop(board);
    native(N_BLOCK_EVENTS, &[g0, g1, 1]);
    if guard_vehicle.is_none() {
        native(N_CLEAR_TASKS, &[g0, g1, 1]);
    }
    native(N_ENTER_VEHICLE, &[g0, g1, v0, v1, BOARD_TIMEOUT_MS, seat, 2f32.to_bits() as u64, 1]);
    LUCIA_BOARDED.fetch_add(1, Ordering::Relaxed);
    if first {
        LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: told to get into the player's vehicle (seat {seat}), its fight broken off"));
    }
}
/// The guards found to be animals (logged once each; see `guards_follow`).
static GUARD_ANIMALS: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());
static LUCIA_BOARDED: AtomicU32 = AtomicU32::new(0);
/// The getting-in order's time limit: past it the title sets the character in its seat (GTA's TASK_ENTER_VEHICLE timeout;
/// the player's session 2026-12-02_15-00-14_gardes-arme: three guards stood at the van's back doors, tasks 0xDA 0xD6 0xF2,
/// the order told again every 10 s at 20 s, its limit never reached). Told again only after it.
const BOARD_TIMEOUT_MS: u64 = 8_000;

/// The guards running Lucia's task brought back to the player in fights: per guard, since when it has been far (ms),
/// when last told (ms; 0: not coming back), whether its events are shut by us.
static LUCIA_BACK: Mutex<Vec<((u64, u64), u64, u64, bool)>> = Mutex::new(Vec::new());
static LUCIA_CAME_BACK: AtomicU32 = AtomicU32::new(0);
/// Past this in a fight for 3 s, a guard running Lucia's task comes back; done within LUCIA_BACK_DONE_M. Halved from
/// 15 and 5 m (the player, 02/12 evening, session 2026-12-02_19-58-06_gardes-voiture3: "ils restent trop longtemps fixe
/// quand je bouge").
const LUCIA_BACK_M: f32 = 7.5;
const LUCIA_BACK_DONE_M: f32 = 2.5;
/// ...but only while the player moves on (LUCIA_BACK_MOVING_M in the last LUCIA_BACK_TRAIL_MS); standing in the fight,
/// a guard comes back past this only, as before 02/12 evening. The player, 04/12 (session
/// 2026-12-03_22-55-53_bodyguard-screenshot): "ils attaquent même plus, presque pas" - 41 come-backs in 6 minutes of a
/// fight with the police, each one a guard running back, its events shut, instead of fighting.
const LUCIA_BACK_STILL_M: f32 = 15.0;
const LUCIA_BACK_MOVING_M: f32 = 3.0;
const LUCIA_BACK_TRAIL_MS: u64 = 3_000;
/// The player's recent positions (ms, x, y, z), sampled every 250 ms, for [`player_moving`].
static PLAYER_TRAIL: Mutex<Vec<(u64, f32, f32, f32)>> = Mutex::new(Vec::new());

/// Whether the player went LUCIA_BACK_MOVING_M or more in the last LUCIA_BACK_TRAIL_MS (now at `x, y, z`).
fn player_moving(now: u64, x: f32, y: f32, z: f32) -> bool {
    let mut trail = PLAYER_TRAIL.lock().unwrap_or_else(|e| e.into_inner());
    if trail.last().is_none_or(|l| now.saturating_sub(l.0) >= 250) {
        trail.push((now, x, y, z));
    }
    trail.retain(|l| now.saturating_sub(l.0) <= LUCIA_BACK_TRAIL_MS);
    trail.iter().any(|&(_, a, b, c)| ((a - x).powi(2) + (b - y).powi(2) + (c - z).powi(2)).sqrt() >= LUCIA_BACK_MOVING_M)
}

fn lucia_coming_back(g: (u64, u64)) -> bool {
    LUCIA_BACK.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(h, _, told, _)| *h == g && *told != 0)
}

/// In a fight, on foot, a guard running Lucia's task past [`LUCIA_BACK_M`] from the player for 3 s runs back to it
/// still aiming at its target (TASK_GO_TO_ENTITY_WHILE_AIMING_AT_ENTITY; to the player's place when it has none), its
/// events shut meanwhile so that its fight's responses do not take it back (told again every 3 s), until within
/// [`LUCIA_BACK_DONE_M`]: then its events heard again, fighting from there. The player's session
/// 2026-12-02_15-00-14_gardes-arme: a guard fought on from where it stood, 37-44 m away for a minute, while the player
/// went on (the buddy keeps to its fight; only the 50 m bring-back moved it).
fn lucia_come_back(g0: u64, g1: u64, c0: u64, c1: u64, player_in_vehicle: bool, fighting: bool, now: u64) {
    // Not Mahoraga: walked back to the player in every fight, it never reached its prey (log of 11/12).
    if g1 != 0 && g1 == MAHORAGA_G1.load(Ordering::Relaxed) {
        return;
    }
    let far = match (native(N_COORDS, &[c0, c1, 1]), native(N_COORDS, &[g0, g1, 1])) {
        (Some(p), Some(q)) => {
            let ((px, py, pz), (qx, qy, qz)) = (vector(p), vector(q));
            Some((((px - qx).powi(2) + (py - qy).powi(2) + (pz - qz).powi(2)).sqrt(), px, py, pz))
        }
        _ => None,
    };
    let guard_in_car = matches!(native(N_VEHICLE_OF, &[g0, g1, 0]), Some([v0, v1, ..]) if v0 | v1 != 0);
    let mut backs = LUCIA_BACK.lock().unwrap_or_else(|e| e.into_inner());
    backs.retain(|(g, _, _, _)| GUARDS.lock().unwrap_or_else(|e| e.into_inner()).contains(g));
    let at = match backs.iter().position(|(g, _, _, _)| *g == (g0, g1)) {
        Some(p) => p,
        None => {
            backs.push(((g0, g1), 0, 0, false));
            backs.len() - 1
        }
    };
    let active = fighting && !player_in_vehicle && !guard_in_car;
    let Some((d, px, py, pz)) = far.filter(|f| f.0.is_finite() && active) else {
        backs[at].1 = 0;
        backs[at].2 = 0;
        if std::mem::take(&mut backs[at].3) {
            native(N_BLOCK_EVENTS, &[g0, g1, 0]);
        }
        return;
    };
    let coming = backs[at].2 != 0;
    // Past 7.5 m while the player moves on, past 15 m when it stands; a come-back ends at 2.5 m, or as soon as the
    // player stands again within 15 m (the guard fights from where it is).
    let reach = if player_moving(now, px, py, pz) { LUCIA_BACK_M } else { LUCIA_BACK_STILL_M };
    if d <= LUCIA_BACK_DONE_M || (d <= reach && (!coming || reach == LUCIA_BACK_STILL_M)) {
        backs[at].1 = 0;
        backs[at].2 = 0;
        if std::mem::take(&mut backs[at].3) {
            native(N_BLOCK_EVENTS, &[g0, g1, 0]);
        }
        return;
    }
    if backs[at].1 == 0 {
        backs[at].1 = now.max(1);
    }
    if (!coming && now.saturating_sub(backs[at].1) < 3_000) || (coming && now.saturating_sub(backs[at].2) < 3_000) {
        return;
    }
    backs[at].2 = now.max(1);
    let first = !backs[at].3;
    backs[at].3 = true;
    drop(backs);
    native(N_BLOCK_EVENTS, &[g0, g1, 1]);
    if first {
        native(N_CLEAR_TASKS, &[g0, g1, 1]);
    }
    let aimed = match native(N_CURRENT_TARGET, &[g0, g1]) {
        Some([t0, t1, ..]) if t0 | t1 != 0 => Some((t0, t1)),
        _ => None,
    };
    let own = GUARD_TARGETS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(g, _, _)| *g == (g0, g1)).map(|s| s.1);
    let target = aimed.or(own).or_else(|| HOSTILES.lock().unwrap_or_else(|e| e.into_inner()).first().map(|h| h.0));
    let speed: f32 = if d > 10.0 { 3.0 } else { 2.0 };
    match target {
        Some((t0, t1)) => {
            native(N_GO_TO_AIMING, &[g0, g1, c0, c1, t0, t1, speed.to_bits() as u64, 1.5f32.to_bits() as u64, 0, 0, 0]);
        }
        None => {
            native(N_GO_ANY_MEANS, &[g0, g1, pack(px, py), pz.to_bits() as u64, speed.to_bits() as u64, 0, 0, 0, 0, 0]);
        }
    }
    LUCIA_CAME_BACK.fetch_add(1, Ordering::Relaxed);
    if first {
        LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: comes back to the player in the fight ({d:.0} m away, aiming: {})", target.is_some()));
    }
}

fn lucia_driven(g0: u64, g1: u64, now: u64) -> bool {
    let running = running_types(g0, g1);
    if running.contains(&LUCIA_TASK) {
        LUCIA_DRIVEN.fetch_add(1, Ordering::Relaxed);
        buddy_diff(g0, g1, now);
        // Events heard again, as Lucia hears them (session 2026-12-02_08-07-07_lucia-duo, 3 stars: Lucia's fight came
        // from an event's response at priority 2, tasks 0x12, 0x152, 0x18E, 0x192..., her weapon out; the guard, set by
        // our setup to block non-temporary events, kept to its 0x1AE's waiting 0x1B2, unarmed). Once per guard.
        let mut heard = LUCIA_HEARING.lock().unwrap_or_else(|e| e.into_inner());
        if !heard.contains(&(g0, g1)) {
            heard.push((g0, g1));
            drop(heard);
            native(N_BLOCK_EVENTS, &[g0, g1, 0]);
            LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: events heard again (as Lucia)"));
        }
        // Our last order taken away once (session 2026-12-02_06-08-39: 0x1AE in, but our follow order 0x108 still ran
        // above it, the guard 25-46 m away; Lucia never runs 0x108): only the title's own tasks are left, as on her.
        // Out of the car when the player is (session 2026-12-02_08-28 lucia-duo: the guard got into the player's car by
        // its buddy decision maker's response to the leader's getting in, tasks 0x169 and 0x166 at the events'
        // priority, and stayed seated after the player got out, 5 m away; Lucia gets out with him). Told to leave once
        // the player has been out 2 s, again every 4 s while it stays.
        let in_car = matches!(native(N_VEHICLE_OF, &[g0, g1, 0]), Some([v0, v1, ..]) if v0 | v1 != 0);
        let player_out = native(N_PLAYER_PED, &[0]).and_then(|r| native(N_VEHICLE_OF, &[r[0], r[1], 0])).is_some_and(|r| r[0] | r[1] == 0);
        {
            let mut outs = LUCIA_OUT.lock().unwrap_or_else(|e| e.into_inner());
            outs.retain(|(g, _, _)| GUARDS.lock().unwrap_or_else(|e| e.into_inner()).contains(g));
            let at = match outs.iter().position(|(g, _, _)| *g == (g0, g1)) {
                Some(p) => p,
                None => {
                    outs.push(((g0, g1), 0, 0));
                    outs.len() - 1
                }
            };
            if in_car && player_out {
                if outs[at].1 == 0 {
                    outs[at].1 = now.max(1);
                }
                if now.saturating_sub(outs[at].1) >= 2_000 && now.saturating_sub(outs[at].2) >= 4_000 {
                    outs[at].2 = now.max(1);
                    drop(outs);
                    native(N_LEAVE_VEHICLE, &[g0, g1, 0, 0]);
                    LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: out of the car with the player"));
                }
            } else {
                outs[at].1 = 0;
            }
        }
        // Brought back beside the player when stuck far away, as the title brings Lucia back (session
        // 2026-12-02_10-13 lucia-duo: after the player was moved, both guards stayed 65 m away, their tasks moving them
        // nowhere): past 50 m for 8 s, set 2 m behind the player (on foot only).
        // Never while the player is in a vehicle (the seat orders take the guards in; set beside a moving car while its
        // getting-in task ran, the game ended 6 s later: session 2026-12-02_19-37-22_gardes-voiture).
        if let (Some([c0, c1, ..]), false, false) = (native(N_PLAYER_PED, &[0]), in_car, !player_out) {
            let far = match (native(N_COORDS, &[c0, c1, 1]), native(N_COORDS, &[g0, g1, 1])) {
                (Some(p), Some(q)) => {
                    let ((px, py, pz), (qx, qy, qz)) = (vector(p), vector(q));
                    Some(((px - qx).powi(2) + (py - qy).powi(2) + (pz - qz).powi(2)).sqrt()).map(|d| (d, px, py, pz))
                }
                _ => None,
            };
            let mut stuck = LUCIA_STUCK.lock().unwrap_or_else(|e| e.into_inner());
            let at = match stuck.iter().position(|(g, _)| *g == (g0, g1)) {
                Some(p) => p,
                None => {
                    stuck.push(((g0, g1), 0));
                    stuck.len() - 1
                }
            };
            match far {
                Some((d, px, py, pz)) if d.is_finite() && d > 50.0 && g1 != MAHORAGA_G1.load(Ordering::Relaxed) => {
                    if stuck[at].1 == 0 {
                        stuck[at].1 = now.max(1);
                    } else if now.saturating_sub(stuck[at].1) >= 8_000 {
                        stuck[at].1 = 0;
                        drop(stuck);
                        native(N_SET_COORDS, &[g0, g1, pack(px - 1.5, py - 1.5), pz.to_bits() as u64, 0, 0, 0, 0, 0]);
                        LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: brought back beside the player ({d:.0} m away 8 s)"));
                    }
                }
                _ => stuck[at].1 = 0,
            }
        }
        // Never fleeing, as Lucia (session 2026-12-02_08-46 lucia-duo: a second guard made under fire got the flee task
        // 0xCF before it was ours and kept it, 97 m away): its tasks cleared at once (on foot), every 3 s at most, Lucia's
        // task taking over again.
        if running.contains(&FLEE_TASK_TYPE) && !in_car {
            let mut flees = LUCIA_FLEE.lock().unwrap_or_else(|e| e.into_inner());
            flees.retain(|(g, _)| GUARDS.lock().unwrap_or_else(|e| e.into_inner()).contains(g));
            let at = match flees.iter().position(|(g, _)| *g == (g0, g1)) {
                Some(p) => p,
                None => {
                    flees.push(((g0, g1), 0));
                    flees.len() - 1
                }
            };
            if now.saturating_sub(flees[at].1) >= 3_000 {
                flees[at].1 = now.max(1);
                drop(flees);
                native(N_CLEAR_TASKS, &[g0, g1, 1]);
                LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: its flee taken away (Lucia never flees)"));
            }
        }
        // Session 2026-12-02_07-08-24: our script task (type 0x108, the title's wrapper of scripts' orders, at the
        // script priority above 0x1AE) stayed: our setup's SET_PED_KEEP_TASK kept it through a gentle clear. Keeping
        // off, then cleared at once (on foot), checked again 2 s later, three times at most.
        let mut cleared = LUCIA_CLEARED.lock().unwrap_or_else(|e| e.into_inner());
        let at = match cleared.iter().position(|(g, _, _)| *g == (g0, g1)) {
            Some(p) => p,
            None => {
                cleared.push(((g0, g1), 0, 0));
                cleared.len() - 1
            }
        };
        // Never while the player is in a vehicle: our script task is then the order to get in (see `lucia_board`).
        let player_in = native(N_PLAYER_PED, &[0]).and_then(|r| native(N_VEHICLE_OF, &[r[0], r[1], 0])).is_some_and(|r| r[0] | r[1] != 0);
        if running.contains(&SCRIPT_TASK) && !player_in && !lucia_coming_back((g0, g1)) && cleared[at].1 < 3 && now.saturating_sub(cleared[at].2) >= 2_000 {
            cleared[at].1 += 1;
            cleared[at].2 = now.max(1);
            let tries = cleared[at].1;
            drop(cleared);
            let on_foot = !matches!(native(N_VEHICLE_OF, &[g0, g1, 0]), Some([v0, v1, ..]) if v0 | v1 != 0);
            native(N_KEEP_TASK, &[g0, g1, 0]);
            native(N_CLEAR_TASKS, &[g0, g1, u64::from(on_foot)]);
            LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!(
                "guard {g1:x}: runs Lucia's task; our script task taken away (try {tries}, list was [{}])",
                running_pairs(g0, g1)
            ));
        }
        return true;
    }
    let mut copies = LUCIA_COPY.lock().unwrap_or_else(|e| e.into_inner());
    let at = match copies.iter().position(|(g, _, _, _)| *g == (g0, g1)) {
        Some(p) => p,
        None => {
            copies.push(((g0, g1), 255, 0, 0));
            copies.len() - 1
        }
    };
    if copies[at].3 >= 3 || now.saturating_sub(copies[at].2) < 3_000 {
        return false;
    }
    copies[at].2 = now.max(1);
    copies[at].3 += 1;
    drop(copies);
    let outcome = give_buddy_component(g0, g1);
    let mut copies = LUCIA_COPY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = copies.iter_mut().find(|(g, _, _, _)| *g == (g0, g1)) {
        if c.1 != outcome {
            LUCIA_COPY_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("guard {g1:x}: outcome {outcome}, its list [{}]", running_types(g0, g1).iter().map(|t| format!("{t:#x}")).collect::<Vec<_>>().join(" ")));
        }
        c.1 = outcome;
    }
    false
}

fn guards_follow(c0: u64, c1: u64) {
    let now = waypoint_clock();
    let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut state = GUARD_STATE.lock().unwrap_or_else(|e| e.into_inner());
    state.retain(|(g, _, _)| guards.contains(g));
    let Some(r) = native(N_COORDS, &[c0, c1, 1]) else { return };
    let (px, py, pz) = vector(r);
    let player_vehicle = match native(N_VEHICLE_OF, &[c0, c1, 0]) {
        Some([v0, v1, ..]) if v0 | v1 != 0 => Some((v0, v1)),
        _ => None,
    };
    let seats = player_vehicle.and_then(|(v0, v1)| native(N_PASSENGERS, &[v0, v1])).map_or(0, |r| (r[0] & 0xFF) as usize);
    // The passenger seats the guards take, in order (seat -1 is the driver's, never given: the title's
    // GET_PED_IN_VEHICLE_SEAT adds 1 to the seat at RVA 0x4AAE92C, as GTA's numbering), the player's own left out when it
    // rides as a passenger (the player, 01/12: "sans me retirer moi du côté conducteur").
    let free_seats: Vec<u64> = match player_vehicle {
        Some((v0, v1)) => (0..seats.min(15) as u64)
            .filter(|&s| !matches!(native(N_IN_SEAT, &[v0, v1, s]), Some([s0, s1, ..]) if (s0, s1) == (c0, c1)))
            .collect(),
        None => Vec::new(),
    };
    // The player's pace (3 sprint, 2 run, 1 walk, 0 still) and weapon (out or not; its unarmed weapon, to put away with).
    let yes = |n: usize| native(n, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0);
    let pace: u8 = if yes(N_SPRINTING) {
        3
    } else if yes(N_RUNNING) {
        2
    } else if yes(N_WALKING) {
        1
    } else {
        0
    };
    let player_armed = native(N_ARMED, &[c0, c1, 7]).is_some_and(|r| r[0] & 0xFF != 0);
    let unarmed = native(N_UNARMED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    let mut paces = GUARD_PACE.lock().unwrap_or_else(|e| e.into_inner());
    paces.retain(|(g, _)| guards.contains(g));
    let fighting = now < FIGHT_UNTIL.load(Ordering::Relaxed);
    if now.saturating_sub(GUARD_REPORT_AT.load(Ordering::Relaxed)) >= GUARD_REPORT_MS {
        GUARD_REPORT_AT.store(now, Ordering::Relaxed);
        let count = |n: usize, group: u64| native(n, &[group, pack(px, py), pz.to_bits() as u64, 80f32.to_bits() as u64, 0]).map_or(-1, |r| r[0] as u32 as i32);
        let group = match GUARD_GROUP[0].load(Ordering::Relaxed) {
            0 => PLAYER_GROUP_HASH,
            g => g,
        };
        let mut report = format!(
            "fighting={fighting} player_vehicle={} hate_cops={} hate_changes={} combat_orders={} targets={} attackers_seen={} player_targets={} hits={} bullets={}/{} hostiles={} down={} flees={} leashed={} fear_max={:.2} fears_cleared={} flee_gate={} come_backs={} drawn={} put_away={} hold={} other_groups={:x?} ours_in_combat={}/{} cops_in_combat={}/{}",
            player_vehicle.is_some(),
            GUARDS_HATE_COPS.load(Ordering::Relaxed),
            HATE_CHANGES.load(Ordering::Relaxed),
            HATED_ORDERS.load(Ordering::Relaxed),
            TARGETS_FOUND.load(Ordering::Relaxed),
            ATTACKERS_FOUND.load(Ordering::Relaxed),
            PLAYER_TARGETS.load(Ordering::Relaxed),
            HITS_SEEN.load(Ordering::Relaxed),
            BULLETS_SEEN[0].load(Ordering::Relaxed) as i64,
            BULLETS_SEEN[1].load(Ordering::Relaxed) as i64,
            HOSTILES.lock().unwrap_or_else(|e| e.into_inner()).len(),
            HOSTILES_DOWN.load(Ordering::Relaxed),
            FLEES_STOPPED.load(Ordering::Relaxed),
            LEASHED.load(Ordering::Relaxed),
            f32::from_bits(FEAR_MAX.load(Ordering::Relaxed)),
            FEARS_CLEARED.load(Ordering::Relaxed),
            GUARD_ENTITIES[8].load(Ordering::Relaxed),
            COME_BACKS.load(Ordering::Relaxed),
            WEAPONS_DRAWN.load(Ordering::Relaxed),
            WEAPONS_PUT_AWAY.load(Ordering::Relaxed),
            GUARDS_HOLD.load(Ordering::Relaxed),
            OTHER_GROUPS.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            count(N_GROUP_IN_COMBAT, group),
            count(N_GROUP_IN_AREA, group),
            count(N_GROUP_IN_COMBAT, COP_GROUP_HASH),
            count(N_GROUP_IN_AREA, COP_GROUP_HASH),
        );
        for &(g0, g1) in &guards {
            let flag = |n: usize, args: &[u64]| native(n, args).is_some_and(|r| r[0] & 0xFF != 0);
            let at = native(N_COORDS, &[g0, g1, 1]).map(vector);
            let far = at.map_or(f32::NAN, |(gx, gy, gz)| ((gx - px).powi(2) + (gy - py).powi(2) + (gz - pz).powi(2)).sqrt());
            let bones = match at {
                Some((gx, gy, gz)) if bones_wanted() => format!(
                    " heading={:.0} bones=[{}]",
                    native(N_HEADING, &[g0, g1]).map_or(f32::NAN, |r| f32::from_bits(r[0] as u32)),
                    bones_line(g0, g1, gx, gy, gz).trim_start()
                ),
                _ => String::new(),
            };
            let health = native(N_HEALTH, &[g0, g1]).map_or(-1, |r| r[0] as u32 as i32);
            let in_vehicle = matches!(native(N_VEHICLE_OF, &[g0, g1, 0]), Some([v0, v1, ..]) if v0 | v1 != 0);
            // Unarmed when it should have its weapon out (in a fight, or the player's weapon out): the weapon drawn,
            // and given again for the next report (two of five never drew theirs, the others put it away fleeing).
            let lucias = running_types(g0, g1).contains(&LUCIA_TASK);
            if !lucias && (fighting || flag(N_ARMED, &[c0, c1, 7])) && !flag(N_ARMED, &[g0, g1, 7]) {
                if let Some((collection, spec)) = larp_modmenu::features::guard_weapon() {
                    native(N_EQUIP, &[g0, g1, spec as u64, 1, 0, 0, 0, 0]);
                    let character = entity_of_handle(g0, g1);
                    if character != 0 {
                        let mut given = [0u64; 7];
                        give_to(character, collection, true, g0, g1, &mut given);
                    }
                }
            }
            let aiming = native(N_CURRENT_TARGET, &[g0, g1]).is_some_and(|r| r[0] | r[1] != 0);
            report.push_str(&format!(
                " | {:x}: {far:.1} m hp={health} aiming={aiming} dead={} armed={} fleeing={} vehicle={in_vehicle} lucia_task={lucias} group_record={} buddy={} running=[{}]{bones}",
                g1 & 0xFFFF,
                flag(N_DEAD, &[g0, g1]),
                flag(N_ARMED, &[g0, g1, 7]),
                flag(N_FLEEING, &[g0, g1]),
                component(g0, g1, FOLLOW_RECORD_RVA) != 0,
                component(g0, g1, BUDDY_COMPONENT_RVA) != 0,
                running_types(g0, g1).iter().map(|t| format!("{t:#x}")).collect::<Vec<_>>().join(" "),
            ));
        }
        report.push_str(&format!(
            " || lucia_copy: buddy_components_given={} driven_passes={} removals_vetoed={} || found_in_pool={} armed_later={} boarding_orders={} seated={} fight_come_backs={} rejoined={}",
            LUCIA_COPY_SENT.load(Ordering::Relaxed),
            LUCIA_DRIVEN.load(Ordering::Relaxed),
            BUDDY_VETOED.load(Ordering::Relaxed),
            GUARD_FOUND_IN_POOL.load(Ordering::Relaxed),
            GUARD_ARMED_LATER.load(Ordering::Relaxed),
            LUCIA_BOARDED.load(Ordering::Relaxed),
            LUCIA_SEATED.load(Ordering::Relaxed),
            LUCIA_CAME_BACK.load(Ordering::Relaxed),
            GUARDS_REJOINED.load(Ordering::Relaxed)
        ));
        *GUARD_REPORT.lock().unwrap_or_else(|e| e.into_inner()) = report;
        GUARD_REPORTS.fetch_add(1, Ordering::Relaxed);
    }
    // ARME DES GARDES chosen or changed after the guards were made: given to each once, Lucia's copies too, then taken
    // in hand 4 s later (the give's inventory is not ready at once, as at the setup); in a fight, an armed guard with
    // nothing in hand takes it again, every 3 s at most. The player's session 2026-12-02_11-58-01: a guard made
    // unarmed, the weapon chosen after, never given (the weapon code skipped the guards running Lucia's task); under
    // fire it crouched by the player, as an unarmed buddy takes cover.
    {
        let mut arms = GUARD_ARMS.lock().unwrap_or_else(|e| e.into_inner());
        arms.retain(|(g, _, _)| guards.contains(g));
        let chosen = larp_modmenu::features::guard_weapon();
        for &(g0, g1) in &guards {
            let at = arms.iter().position(|(g, _, _)| *g == (g0, g1));
            if let Some((collection, spec)) = chosen {
                if at.is_none_or(|p| arms[p].1 != spec) {
                    let character = entity_of_handle(g0, g1);
                    if character == 0 {
                        continue;
                    }
                    let mut given = [0u64; 7];
                    give_to(character, collection, true, g0, g1, &mut given);
                    arms.retain(|(g, _, _)| *g != (g0, g1));
                    arms.push(((g0, g1), spec, now + GUARD_EQUIP_MS));
                    GUARD_ARMED_LATER.fetch_add(1, Ordering::Relaxed);
                    tracing::info!(guard = format_args!("{:x}", g1 & 0xFFFF), status = format_args!("{:#x}", given[3] & 0xFFFF_FFFF), "mod menu: bodyguard's weapon given after it was made");
                    continue;
                }
            }
            let Some(p) = at else { continue };
            let (_, spec, take_at) = arms[p];
            let in_car = matches!(native(N_VEHICLE_OF, &[g0, g1, 0]), Some([v0, v1, ..]) if v0 | v1 != 0);
            if take_at != 0 && now >= take_at && !in_car {
                native(N_EQUIP, &[g0, g1, spec as u64, 1, 0, 0, 0, 0]);
                arms[p].2 = 0;
            } else if take_at == 0 && fighting && !in_car && !native(N_ARMED, &[g0, g1, 7]).is_some_and(|r| r[0] & 0xFF != 0) {
                arms[p].2 = now + 3_000;
            }
        }
    }
    // The animals among the guards (their unarmed weapon not the player's: GTA's animals have their own, the title has
    // no IS_PED_HUMAN) take no seat: the player's session 2026-12-02_19-37-22_gardes-voiture, an Indian peafowl guard was
    // told to get into the car, stood at its door, and was set beside the moving car. The seats go to the others in order.
    let seat_of: Vec<Option<u64>> = {
        let mut next = 0;
        guards
            .iter()
            .map(|&(g0, g1)| {
                let own = native(N_UNARMED_WEAPON, &[g0, g1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
                let animal = unarmed != 0 && own != 0 && own != unarmed;
                if animal {
                    let mut seen = GUARD_ANIMALS.lock().unwrap_or_else(|e| e.into_inner());
                    if !seen.contains(&(g0, g1)) {
                        seen.push((g0, g1));
                        tracing::info!(guard = format_args!("{:x}", g1 & 0xFFFF), own = format_args!("{own:#x}"), player = format_args!("{unarmed:#x}"), "mod menu: a guard is an animal (its unarmed weapon not the player's): no seat");
                    }
                    return None;
                }
                next += 1;
                free_seats.get(next - 1).copied()
            })
            .collect()
    };
    for (i, &(g0, g1)) in guards.iter().enumerate() {
        if lucia_driven(g0, g1, now) {
            lucia_board(g0, g1, player_vehicle, seat_of[i], now);
            lucia_come_back(g0, g1, c0, c1, player_vehicle.is_some(), fighting, now);
            continue;
        }
        let at = match state.iter().position(|(g, _, _)| *g == (g0, g1)) {
            Some(at) => at,
            None => {
                state.push(((g0, g1), 0, 0));
                state.len() - 1
            }
        };
        let guard_vehicle = match native(N_VEHICLE_OF, &[g0, g1, 0]) {
            Some([v0, v1, ..]) if v0 | v1 != 0 => Some((v0, v1)),
            _ => None,
        };
        // A fleeing guard stopped at once and, in a fight, told to fight again in the same pass: left to the title
        // during fights (its flee drawn as a move to cover), the guards fled for good, out of the player's car too when
        // the police came (the player's session 2026-12-01_17-21-42); stopped without a new order (before), they stood
        // aiming at no one. In a vehicle the stop is not at once, so that it stays seated.
        // Fleeing while aiming, on foot in a fight: its combat's own moves (a retreat, cover), the title's flee giver being
        // shut for the guards (the flee gate): left alone (stopped every 500 ms, they kept breaking off their shooting:
        // 107 times in the player's session 2026-12-01_21-52-01); brought back below when it goes too far.
        let fleeing = native(N_FLEEING, &[g0, g1]).is_some_and(|r| r[0] & 0xFF != 0);
        let aimed = match native(N_CURRENT_TARGET, &[g0, g1]) {
            Some([t0, t1, ..]) if t0 | t1 != 0 => Some((t0, t1)),
            _ => None,
        };
        if fleeing && !(fighting && aimed.is_some() && guard_vehicle.is_none()) {
            native(N_CLEAR_TASKS, &[g0, g1, u64::from(guard_vehicle.is_none())]);
            state[at].1 = 0;
            FLEES_STOPPED.fetch_add(1, Ordering::Relaxed);
            // Its own target again (sent at the first hostile, the guards kept changing targets: the player saw an
            // animal guard look everywhere, 01/12), else the first hostile.
            let own = GUARD_TARGETS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(g, _, _)| *g == (g0, g1)).map(|s| s.1);
            let first = own.or_else(|| HOSTILES.lock().unwrap_or_else(|e| e.into_inner()).first().map(|h| h.0));
            if let (true, None, Some((t0, t1))) = (fighting && g1 != MAHORAGA_G1.load(Ordering::Relaxed), guard_vehicle, first) {
                native(N_REGISTER_TARGET, &[g0, g1, t0, t1, 1]);
                native(N_COMBAT_MOVEMENT, &[g0, g1, GUARD_COMBAT_MOVEMENT]);
                native(N_COMBAT_HATED, &[g0, g1, pack(px, py), pz.to_bits() as u64, HATED_RADIUS.to_bits() as u64, 0, 0, 0, 0, 0]);
            }
        }
        // The weapon follows the player's (out of a fight, on foot): drawn when it draws one, put away when it puts it away.
        // Not Mahoraga's: bare hands always.
        if !fighting && guard_vehicle.is_none() && g1 != MAHORAGA_G1.load(Ordering::Relaxed) {
            let armed = native(N_ARMED, &[g0, g1, 7]).is_some_and(|r| r[0] & 0xFF != 0);
            if player_armed && !armed {
                if let Some((_, spec)) = larp_modmenu::features::guard_weapon() {
                    native(N_EQUIP, &[g0, g1, spec as u64, 1, 0, 0, 0, 0]);
                    WEAPONS_DRAWN.fetch_add(1, Ordering::Relaxed);
                }
            } else if !player_armed && armed && unarmed != 0 {
                native(N_EQUIP, &[g0, g1, unarmed, 1, 0, 0, 0, 0]);
                WEAPONS_PUT_AWAY.fetch_add(1, Ordering::Relaxed);
            }
        }
        if let Some((v0, v1)) = player_vehicle {
            let Some(seat) = seat_of[i] else {
                state[at].2 = 0;
                continue;
            };
            if guard_vehicle == Some((v0, v1)) {
                state[at].2 = 0;
                continue;
            }
            // Walking to it and getting in with the title's animation (no warp: the player saw them teleport in), told
            // again every 10 s while not in.
            let since = state[at].2;
            if since == 0 || now.saturating_sub(since) > 12_000 {
                native(N_ENTER_VEHICLE, &[g0, g1, v0, v1, BOARD_TIMEOUT_MS, seat, 2f32.to_bits() as u64, 1]);
                state[at].2 = now.max(1);
            }
            continue;
        }
        state[at].2 = 0;
        if guard_vehicle.is_some() {
            native(N_LEAVE_VEHICLE, &[g0, g1, 0, 0]);
            state[at].1 = 0;
            continue;
        }
        if GUARDS_HOLD.load(Ordering::Relaxed) {
            // ATTENDRE ICI: where they are (told once; again after a fight), still fighting whoever touches us.
            if state[at].1 == 0 && !fighting {
                native(N_STAND_STILL, &[g0, g1, u32::MAX as u64]);
                state[at].1 = now.max(1);
            }
            continue;
        }
        let Some(r) = native(N_COORDS, &[g0, g1, 1]) else { continue };
        let (gx, gy, gz) = vector(r);
        let far = ((gx - px).powi(2) + (gy - py).powi(2) + (gz - pz).powi(2)).sqrt();
        let mut backs = GUARD_BACK.lock().unwrap_or_else(|e| e.into_inner());
        backs.retain(|(g, _)| guards.contains(g));
        let back = match backs.iter().position(|(g, _)| *g == (g0, g1)) {
            Some(p) => p,
            None => {
                backs.push(((g0, g1), 0));
                backs.len() - 1
            }
        };
        if fighting && far.is_finite() && far > COME_BACK_M && far <= LEASH_FIGHT_M && guard_vehicle.is_none() {
            // Back to the player's side aiming at its target (its own, else the first hostile), running (sprinting past
            // 10 m), stopping within 1.5 m; no teleport.
            let own = GUARD_TARGETS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(g, _, _)| *g == (g0, g1)).map(|s| s.1);
            let target = aimed.or(own).or_else(|| HOSTILES.lock().unwrap_or_else(|e| e.into_inner()).first().map(|h| h.0));
            if let Some((t0, t1)) = target {
                if now.saturating_sub(backs[back].1) > 2_000 {
                    let speed: f32 = if far > 10.0 { 3.0 } else { 2.0 };
                    native(N_GO_TO_AIMING, &[g0, g1, c0, c1, t0, t1, speed.to_bits() as u64, 1.5f32.to_bits() as u64, 0, 0, 0]);
                    backs[back].1 = now.max(1);
                    COME_BACKS.fetch_add(1, Ordering::Relaxed);
                }
                continue;
            }
        }
        if backs[back].1 != 0 && far.is_finite() && far <= COME_BACK_DONE_M {
            // Back at the player's side: fighting again from there.
            backs[back].1 = 0;
            let own = GUARD_TARGETS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(g, _, _)| *g == (g0, g1)).map(|s| s.1);
            if let (true, Some((t0, t1))) = (fighting && g1 != MAHORAGA_G1.load(Ordering::Relaxed), aimed.or(own)) {
                native(N_REGISTER_TARGET, &[g0, g1, t0, t1, 1]);
                native(N_COMBAT_MOVEMENT, &[g0, g1, GUARD_COMBAT_MOVEMENT]);
                native(N_COMBAT_HATED, &[g0, g1, pack(px, py), pz.to_bits() as u64, HATED_RADIUS.to_bits() as u64, 0, 0, 0, 0, 0]);
            }
        }
        if !fighting {
            backs[back].1 = 0;
        }
        drop(backs);
        // Not Mahoraga: it goes where its prey is (the player, 11/12: it came back to him between two blows).
        if fighting && far.is_finite() && far > LEASH_FIGHT_M && guard_vehicle.is_none() && g1 != MAHORAGA_G1.load(Ordering::Relaxed) {
            // Too far in a fight: brought back beside the player, and told to fight again from there.
            let angle = (i as f32 * 72.0).to_radians();
            native(N_SET_COORDS, &[g0, g1, pack(px + angle.sin() * 2.0, py - angle.cos() * 2.0), pz.to_bits() as u64, 0, 0, 0, 0, 0]);
            GUARD_TARGETS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(g, _, _)| *g != (g0, g1));
            LEASHED.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        if !far.is_finite() || fighting {
            continue;
        }
        let (ox, oy) = GUARD_SPOTS[i % GUARD_SPOTS.len()];
        if far > 80.0 {
            native(N_SET_COORDS, &[g0, g1, pack(px + ox, py + oy), pz.to_bits() as u64, 0, 0, 0, 0, 0]);
            state[at].1 = 0;
        }
        // Its pace: the player's (walk 1, run 2, sprint 3), faster when far behind (run past 6 m, sprint past 15 m),
        // walking up to its place when the player stands still. Told again when that pace changes.
        let catch_up = if far > 15.0 {
            3
        } else if far > 6.0 {
            2
        } else {
            1
        };
        let speed = pace.max(catch_up).max(1);
        let told = match paces.iter().position(|(g, _)| *g == (g0, g1)) {
            Some(p) => p,
            None => {
                paces.push(((g0, g1), 0));
                paces.len() - 1
            }
        };
        let code = speed | if pace == 0 { 0x10 } else { 0 };
        if state[at].1 == 0 || paces[told].1 != code || (far > 6.0 && now.saturating_sub(state[at].1) > 5_000) {
            // Character, target, offset (x, y, z) in the player's frame, speed, no timeout, stopping range (0.4 m at a
            // stop: right beside it; 1 m moving), persistent.
            let stop: f32 = if pace == 0 { 0.4 } else { 1.0 };
            native(N_FOLLOW, &[g0, g1, c0, c1, pack(ox, oy), 0, f32::from(speed).to_bits() as u64, u32::MAX as u64, stop.to_bits() as u64, 0, 0, 1, 0, 0]);
            state[at].1 = now.max(1);
            paces[told].1 = code;
        }
    }
}

/// The bodyguards' answer: someone (not one of them) hurt the player's character since the last look, by a shot or a
/// blow: every bodyguard sent at that one at once (TASK_COMBAT_PED), the last damager then cleared.
/// The characters around the player (sampled with GET_CLOSEST_PED at 32 points on four rings, 3, 10, 18 and 30 m,
/// never the player, a guard, or a dead one) that are after the player or a guard (their current target), and, while
/// the player is wanted, those of the law's groups; each guard sent at one of them in turn. Whether any was found.
fn guards_look(c0: u64, c1: u64, now: u64, wanted: bool) -> bool {
    let Some(r) = native(N_COORDS, &[c0, c1, 1]) else { return false };
    let (px, py, pz) = vector(r);
    let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let player = entity_of_handle(c0, c1);
    let ours: Vec<usize> = guards.iter().map(|&(g0, g1)| entity_of_handle(g0, g1)).collect();
    let mut targets: Vec<((u64, u64), usize)> = Vec::new();
    let hurt_by_player = |f0: u64, f1: u64| native(N_DAMAGED_BY, &[f0, f1, c0, c1, 1, 1]).is_some_and(|r| r[0] & 0xFF != 0);
    // Whom the player aims at, when the player hurt it (aiming alone is not enough: everyone aimed at would die).
    {
        #[repr(C, align(16))]
        struct Out([u64; 4]);
        let mut aimed = Out([0; 4]);
        let aiming = native(N_FREE_AIM_AT, &[player_index(), aimed.0.as_mut_ptr() as u64]).is_some_and(|r| r[0] & 0xFF != 0);
        let (a0, a1) = (aimed.0[0], aimed.0[1]);
        if aiming && a0 | a1 != 0 {
            let address = entity_of_handle(a0, a1);
            let dead = native(N_DEAD, &[a0, a1]).is_some_and(|r| r[0] & 0xFF != 0);
            if address != 0 && address != player && !ours.contains(&address) && !dead && hurt_by_player(a0, a1) {
                targets.push(((a0, a1), address));
                PLAYER_TARGETS.fetch_add(1, Ordering::Relaxed);
                let mut hostiles = HOSTILES.lock().unwrap_or_else(|e| e.into_inner());
                if !hostiles.iter().any(|h| h.1 == address) && hostiles.len() < 32 {
                    hostiles.push(((a0, a1), address));
                }
            }
        }
    }
    // Bullets on the player since the last look (either reading of the count rising).
    let mut shot = false;
    for (i, flag) in [0u64, 1].into_iter().enumerate() {
        let count = native(N_BULLETS_IN, &[c0, c1, flag, flag]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
        let last = BULLETS_SEEN[i].swap(count, Ordering::Relaxed);
        if last != u64::MAX && count > last {
            shot = true;
        }
    }
    if shot {
        HITS_SEEN.fetch_add(1, Ordering::Relaxed);
    }
    // Those who touched us before, still alive and near.
    let mut hostiles = HOSTILES.lock().unwrap_or_else(|e| e.into_inner());
    hostiles.retain(|&((h0, h1), address)| {
        let there = entity_of_handle(h0, h1) == address;
        let dead = there && native(N_DEAD, &[h0, h1]).is_some_and(|r| r[0] & 0xFF != 0);
        if dead {
            // An attacker down (the player unarmed or not shooting: the guards' doing, mostly).
            HOSTILES_DOWN.fetch_add(1, Ordering::Relaxed);
        }
        let alive = there && !dead;
        let near = native(N_COORDS, &[h0, h1, 1]).is_some_and(|r| {
            let (x, y, z) = vector(r);
            ((x - px).powi(2) + (y - py).powi(2) + (z - pz).powi(2)).sqrt() < 80.0
        });
        alive && near
    });
    for &(h, address) in hostiles.iter() {
        if !targets.iter().any(|t| t.1 == address) {
            targets.push((h, address));
        }
    }
    drop(hostiles);
    let mut newly: Vec<((u64, u64), usize)> = Vec::new();
    let mut others = OTHER_GROUPS.lock().unwrap_or_else(|e| e.into_inner());
    for (ring, within) in [(3.0f32, 3.0f32), (10.0, 7.0), (18.0, 9.0), (30.0, 12.0)] {
        for k in 0..8 {
            let a = (k as f32 * 45.0).to_radians();
            let (x, y) = (px + a.cos() * ring, py + a.sin() * ring);
            #[repr(C, align(16))]
            struct Place([u64; 4]);
            let mut found = Place([0; 4]);
            let near = native(N_CLOSEST_PED, &[pack(x, y), pz.to_bits() as u64, within.to_bits() as u64, 1, 1, found.0.as_mut_ptr() as u64, 0, 1, 0, 0])
                .is_some_and(|r| r[0] & 0xFF != 0);
            let (f0, f1) = (found.0[0], found.0[1]);
            if !near || f0 | f1 == 0 {
                continue;
            }
            let address = entity_of_handle(f0, f1);
            if address == 0 || address == player || ours.contains(&address) || targets.iter().any(|t| t.1 == address) {
                continue;
            }
            if native(N_DEAD, &[f0, f1]).is_some_and(|r| r[0] & 0xFF != 0) {
                continue;
            }
            // Touched the player or a guard (whoever: a passer-by, a driver pulled out of his car, a gang, the police):
            // after us while bullets hit the player, or punching one of us. Aiming alone is not enough (the player,
            // 01/12: the police yelling "hands up" are left alone until they shoot).
            let after = native(N_CURRENT_TARGET, &[f0, f1]).map_or(0, |r| entity_of_handle(r[0], r[1]));
            let melee = native(N_MELEE_TARGET, &[f0, f1]).map_or(0, |r| entity_of_handle(r[0], r[1]));
            let us = |a: usize| a != 0 && (a == player || ours.contains(&a));
            let group = native(N_GET_RELATIONSHIP, &[f0, f1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
            let shooting = || native(N_IS_SHOOTING, &[f0, f1]).is_some_and(|r| r[0] & 0xFF != 0);
            if (us(after) && (shot || shooting())) || us(melee) {
                targets.push(((f0, f1), address));
                newly.push(((f0, f1), address));
                ATTACKERS_FOUND.fetch_add(1, Ordering::Relaxed);
            } else if hurt_by_player(f0, f1) {
                // Someone the player shot or hit (the player, 01/12: "j'ai tiré sur un PNJ").
                targets.push(((f0, f1), address));
                newly.push(((f0, f1), address));
                PLAYER_TARGETS.fetch_add(1, Ordering::Relaxed);
            } else if group != 0 && !others.contains(&group) && others.len() < 12 {
                others.push(group);
            }
        }
    }
    drop(others);
    // The law is fought once it touches us, like anyone (it stays hated while the player is wanted).
    let _ = wanted;
    if !newly.is_empty() {
        let mut hostiles = HOSTILES.lock().unwrap_or_else(|e| e.into_inner());
        for n in newly {
            if !hostiles.iter().any(|h| h.1 == n.1) && hostiles.len() < 32 {
                hostiles.push(n);
            }
        }
    }
    TARGETS_FOUND.store(targets.len() as u32, Ordering::Relaxed);
    if targets.is_empty() {
        return false;
    }
    let ours_group = match GUARD_GROUP[0].load(Ordering::Relaxed) {
        0 => PLAYER_GROUP_HASH,
        g => g,
    };
    for &((t0, t1), _) in &targets {
        make_enemy(t0, t1, ours_group);
    }
    let mut sent = GUARD_TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    sent.retain(|(g, _, _)| guards.contains(g));
    for (i, &(g0, g1)) in guards.iter().enumerate() {
        if matches!(native(N_VEHICLE_OF, &[g0, g1, 0]), Some([v0, v1, ..]) if v0 | v1 != 0) || running_types(g0, g1).contains(&LUCIA_TASK) {
            continue;
        }
        // Mahoraga is sent by its own fight (`mahoraga_fight`): the guards' orders kept it standing (combat movement 0).
        if g1 == MAHORAGA_G1.load(Ordering::Relaxed) {
            continue;
        }
        // Its own target while it is still there, else the next one in turn.
        let kept = sent.iter().find(|(g, _, _)| *g == (g0, g1)).map(|s| (s.1, s.2));
        let target = match kept {
            // (by its entity too: one character can come back under another handle; reassigned, they were told again
            // every second)
            Some((t, _)) if targets.iter().any(|x| x.0 == t || x.1 == entity_of_handle(t.0, t.1)) => t,
            _ => targets[i % targets.len()].0,
        };
        // Told again only when its target changed, or it is no longer after it (TARGET_AGAIN_MS on): told again every
        // 6 s while fighting, they kept restarting their aim and hardly shot (the player's session 12-53-44: "ils
        // attaquent pas" after 105 orders for 3 guards).
        let on_it = || {
            let t = native(N_CURRENT_TARGET, &[g0, g1]).map_or(0, |r| entity_of_handle(r[0], r[1]));
            t != 0 && targets.iter().any(|x| x.0 == target && x.1 == t)
        };
        let aiming_any = || native(N_CURRENT_TARGET, &[g0, g1]).is_some_and(|r| r[0] | r[1] != 0);
        let again = match kept {
            Some((t, at)) if t != target => now.saturating_sub(at) >= 1_000 && !on_it(),
            Some((_, at)) => now.saturating_sub(at) >= HATED_AGAIN_MS && !aiming_any(),
            None => true,
        };
        if again {
            native(N_REGISTER_TARGET, &[g0, g1, target.0, target.1, 1]);
            native(N_REGISTER_HATED, &[g0, g1, HATED_RADIUS.to_bits() as u64, 1]);
            native(N_COMBAT_MOVEMENT, &[g0, g1, GUARD_COMBAT_MOVEMENT]);
            native(N_COMBAT_HATED, &[g0, g1, pack(px, py), pz.to_bits() as u64, HATED_RADIUS.to_bits() as u64, 0, 0, 0, 0, 0]);
            sent.retain(|(g, _, _)| *g != (g0, g1));
            sent.push(((g0, g1), target, now.max(1)));
            HATED_ORDERS.fetch_add(1, Ordering::Relaxed);
        }
    }
    true
}

/// The guards tied again to the player's character when it is another one (the game's switch, CHANGER DE PERSONNAGE) or
/// when that character's relationship group changed: allies both ways with it, in its ped group, unhurt by it and it by
/// them, their fights (against it, maybe) stopped on foot, and it taken out of the enemies' group or the hostiles.
fn guards_rejoin(c0: u64, c1: u64) {
    let address = entity_of_handle(c0, c1) as u64;
    if address == 0 {
        return;
    }
    let mut theirs = native(N_GET_RELATIONSHIP, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    let before = (GUARDS_PLAYER[0].swap(address, Ordering::Relaxed), GUARDS_PLAYER[1].swap(theirs, Ordering::Relaxed));
    if before.0 == 0 || before == (address, theirs) {
        return;
    }
    let ours = match GUARD_GROUP[0].load(Ordering::Relaxed) {
        0 => PLAYER_GROUP_HASH,
        g => g,
    };
    let enemies = ENEMY_GROUP.load(Ordering::Relaxed);
    let was_enemy = enemies != 0 && theirs == enemies;
    if was_enemy {
        native(N_SET_RELATIONSHIP, &[c0, c1, ours]);
        theirs = ours;
        GUARDS_PLAYER[1].store(theirs, Ordering::Relaxed);
    }
    if theirs != 0 && theirs != ours {
        native(N_RELATIONSHIP_BETWEEN, &[0, ours, theirs]);
        native(N_RELATIONSHIP_BETWEEN, &[0, theirs, ours]);
    }
    let player_group = native(N_GROUP_OF, &[c0, c1]).filter(|r| r[0] | r[1] != 0);
    let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut cleared = 0;
    for &(g0, g1) in &guards {
        if let Some([p0, p1, ..]) = player_group {
            native(N_GROUP_MEMBER, &[g0, g1, p0, p1]);
        }
        if theirs != 0 {
            native(N_DAMAGED_BY_GROUP, &[g0, g1, 0, theirs]);
        }
        let in_car = matches!(native(N_VEHICLE_OF, &[g0, g1, 0]), Some([v0, v1, ..]) if v0 | v1 != 0);
        if before.0 != address && !in_car {
            native(N_CLEAR_TASKS, &[g0, g1, 1]);
            cleared += 1;
        }
    }
    native(N_DAMAGED_BY_GROUP, &[c0, c1, 0, ours]);
    PLAYER_SHIELDED.store(true, Ordering::Relaxed);
    HOSTILES.lock().unwrap_or_else(|e| e.into_inner()).retain(|h| h.1 as u64 != address);
    GUARD_TARGETS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    GUARDS_REJOINED.fetch_add(1, Ordering::Relaxed);
    tracing::info!(
        character_changed = before.0 != address,
        group_before = format_args!("{:#x}", before.1),
        group = format_args!("{theirs:#x}"),
        guards_group = format_args!("{ours:#x}"),
        was_enemy,
        ped_group = player_group.is_some(),
        guards = guards.len(),
        cleared,
        "mod menu: guards tied again to the player's character"
    );
}

fn guards_defend(c0: u64, c1: u64) {
    let wanted = native(N_GET_WANTED, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF) != 0;
    let group = match GUARD_GROUP[0].load(Ordering::Relaxed) {
        0 => PLAYER_GROUP_HASH,
        g => g,
    };
    if wanted != GUARDS_HATE_COPS.swap(wanted, Ordering::Relaxed) {
        // The law no longer hated on sight: told to fight the hated, the guards would shoot every officer around; only
        // whoever touches us is hated (put among the enemies).
        let _ = (group, law_groups());
        HATE_CHANGES.fetch_add(1, Ordering::Relaxed);
        HATED_AT.store(0, Ordering::Relaxed);
        if !wanted {
            // Following again at once.
            for s in GUARD_STATE.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
                s.1 = 0;
            }
        }
    }
    let now = waypoint_clock();
    if wanted {
        FIGHT_UNTIL.store(now + 3_000, Ordering::Relaxed);
    }
    let at = HATED_AT.load(Ordering::Relaxed);
    if at == 0 || now.saturating_sub(at) >= TARGETS_EVERY_MS {
        HATED_AT.store(now.max(1), Ordering::Relaxed);
        if guards_look(c0, c1, now, wanted) {
            FOUGHT.store(true, Ordering::Relaxed);
            FOUND_AT.store(now, Ordering::Relaxed);
            FIGHT_UNTIL.store(now + FIGHT_OVER_MS, Ordering::Relaxed);
        } else if !wanted && now.saturating_sub(FOUND_AT.load(Ordering::Relaxed)) >= FIGHT_OVER_MS && FOUGHT.swap(false, Ordering::Relaxed) {
            // The fight over: following again at once.
            GUARD_TARGETS.lock().unwrap_or_else(|e| e.into_inner()).clear();
            for s in GUARD_STATE.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
                s.1 = 0;
            }
        }
    }
    // The last damager read at every look (HAS_ENTITY_BEEN_DAMAGED_BY_ANY_PED stayed no while the police shot Jason:
    // session 2026-12-01_07-28-47_auto), then cleared so that a new one shows.
    let attacker = native(N_LAST_DAMAGER, &[c0, c1]).map_or((0, 0), |r| (r[0], r[1]));
    if attacker.0 | attacker.1 == 0 {
        return;
    }
    native(N_CLEAR_DAMAGER, &[c0, c1]);
    let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // Compared by their entities' addresses too (a handle may come back written otherwise: the player, 01/12, saw the
    // guards turn on him and on one another), and never one of the player's group (the guards' own).
    let address = entity_of_handle(attacker.0, attacker.1);
    let group = native(N_GET_RELATIONSHIP, &[attacker.0, attacker.1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    let ours = GUARD_GROUP[0].load(Ordering::Relaxed);
    let verdict = if address == 0 {
        4
    } else if attacker == (c0, c1) || address == entity_of_handle(c0, c1) {
        1
    } else if guards.contains(&attacker) || guards.iter().any(|&(g0, g1)| entity_of_handle(g0, g1) == address) {
        2
    } else if ours != 0 && group == ours {
        3
    } else {
        0
    };
    for (a, v) in LAST_DAMAGER.iter().zip([attacker.0, attacker.1, address as u64, group, verdict]) {
        a.store(v, Ordering::Relaxed);
    }
    DAMAGERS_SEEN.fetch_add(1, Ordering::Relaxed);
    if verdict != 0 {
        return;
    }

    {
        let mut hostiles = HOSTILES.lock().unwrap_or_else(|e| e.into_inner());
        if !hostiles.iter().any(|h| h.1 == address) && hostiles.len() < 32 {
            hostiles.push((attacker, address));
        }
    }
    make_enemy(attacker.0, attacker.1, if ours != 0 { ours } else { PLAYER_GROUP_HASH });
    if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
        for (g0, g1) in guards.into_iter().filter(|g| g.1 != MAHORAGA_G1.load(Ordering::Relaxed)) {
            native(N_REGISTER_TARGET, &[g0, g1, attacker.0, attacker.1, 1]);
            native(N_COMBAT_MOVEMENT, &[g0, g1, GUARD_COMBAT_MOVEMENT]);
            native(N_COMBAT_HATED, &[g0, g1, xy, zw, HATED_RADIUS.to_bits() as u64, 0, 0, 0, 0, 0]);
        }
    }
    FIGHT_UNTIL.store(waypoint_clock() + 8_000, Ordering::Relaxed);
    DEFENDS.fetch_add(1, Ordering::Relaxed);
}

/// A character `(g0, g1)` made a bodyguard: in the player's group (it follows and fights for it) and relationship group,
/// a good shot, invincible, its weapon given; what came of it in [`GUARD_SEEN`] (nothing done for no character).
fn guard_setup(g0: u64, g1: u64, model: u64, c0: u64, c1: u64) {
    let mut seen = [1 << 63 | 1 << 62, model, 0, 0, g0, g1];
    if g0 | g1 != 0 {
        if let Some([gxy, gzw, ..]) = native(N_COORDS, &[g0, g1, 1]) {
            seen[2] = gxy;
            seen[3] = gzw;
        }
        // Kept by the script (mission entity: not cleaned away; set up only in the usual script, see `run_natives`),
        // never fleeing, always fighting, keeping its tasks. Not deaf to events (SET_BLOCKING_OF_NON_TEMPORARY_EVENTS):
        // so blocked they no longer answered the police shooting at Jason (session 2026-12-01_07-39-34_auto), while
        // unblocked they had fought it on their own (07-28-47_auto).
        native(N_MISSION_ENTITY, &[g0, g1, 1, 1]);
        // Deaf again (session 2026-12-01_08-44-04_auto: hating the police, they still fled its gunfire): they fight
        // as told, the player's attacker (`guards_defend`) and, while it is wanted, the hated around it.
        native(N_BLOCK_EVENTS, &[g0, g1, 1]);
        // Whatever it was doing (fleeing the gunfire it was made into) stopped at once.
        native(N_CLEAR_TASKS, &[g0, g1, 1]);
        // Flee attributes: an 11-bit mask (the title keeps `attributes & 0x7FF`, set or cleared: RVA 0x2144740), the
        // eleven of GTA V in that order; 0 changed nothing and they fled every fight (session 14-43-02). On: never flee
        // (512), never cower (1024), no hands up (128); off: cover, vehicle, scream, pavements, wander, crowds, return.
        native(N_FLEE_ATTRIBUTES, &[g0, g1, 512 | 1024 | 128, 1]);
        native(N_FLEE_ATTRIBUTES, &[g0, g1, 1 | 2 | 4 | 8 | 16 | 32 | 64, 0]);
        for attribute in [5u64, 46, 58] {
            native(N_COMBAT_ATTRIBUTES, &[g0, g1, attribute, 1]);
        }
        native(N_COMBAT_ATTRIBUTES, &[g0, g1, 17, 0]);
        // No cover (attribute 0 off), standing where they are (combat movement 0), shooting as fast as they can.
        native(N_COMBAT_ATTRIBUTES, &[g0, g1, 0, 0]);
        // Stationary (0): no retreats, cover or flanking in a fight (the player, 01/12: "supprime ces déplacements de
        // combat, repli, mise à couvert"; defensive, 1, had them swing between 1 and 14 m: session 2026-12-01_21-52-01).
        // Left where the fight found them before; now brought back to the player's side aiming (COME_BACK_M).
        native(N_COMBAT_MOVEMENT, &[g0, g1, GUARD_COMBAT_MOVEMENT]);
        native(N_DEFENSIVE_SPHERE, &[g0, g1, c0, c1, 0, 0, DEFENSE_RADIUS.to_bits() as u64, 0, 0]);
        // The companion's behaviour copied (COPIER LE COMPORTEMENT DE LUCIA), when it was.
        apply_copied(g0, g1);
        native(N_SHOOT_RATE, &[g0, g1, 1000]);
        native(N_KEEP_TASK, &[g0, g1, 1]);
        // In the player's group: its 16-byte handle (GET_PED_GROUP_INDEX of the player), as SET_PED_AS_GROUP_MEMBER
        // reads it (GET_PLAYER_GROUP's 4-byte number was never found by it).
        if let Some([p0, p1, ..]) = native(N_GROUP_OF, &[c0, c1]).filter(|r| r[0] | r[1] != 0) {
            native(N_GROUP_MEMBER, &[g0, g1, p0, p1]);
        }
        // Allies: in the player's group (companions within it: level 0), unhurt by that group (a stray shot of another
        // guard or of the player started their fights), fully invincible; the player unhurt by its group while it has
        // bodyguards.
        let relationship = native(N_GET_RELATIONSHIP, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
        let group = if relationship != 0 { relationship } else { PLAYER_GROUP_HASH };
        native(N_SET_RELATIONSHIP, &[g0, g1, group]);
        GUARD_GROUP[0].store(group, Ordering::Relaxed);
        GUARD_GROUP[1].store(native(N_GET_RELATIONSHIP, &[g0, g1]).map_or(0, |r| r[0] & 0xFFFF_FFFF), Ordering::Relaxed);
        native(N_RELATIONSHIP_BETWEEN, &[0, group, group]);
        native(N_DAMAGED_BY_GROUP, &[g0, g1, 0, group]);
        native(N_CAN_BE_DAMAGED, &[g0, g1, 0]);
        if !PLAYER_SHIELDED.swap(true, Ordering::Relaxed) {
            native(N_DAMAGED_BY_GROUP, &[c0, c1, 0, group]);
        }
        native(N_COMBAT_ABILITY, &[g0, g1, 2]);
        native(N_ACCURACY, &[g0, g1, 80]);
        native(N_INVINCIBLE, &[g0, g1, 1]);
        let mut guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner());
        if !guards.contains(&(g0, g1)) {
            guards.push((g0, g1));
        }
        GUARD_COUNT.store(guards.len() as u32, Ordering::Relaxed);
        drop(guards);
        // Mahoraga (SUKUNA): this guard is it. Bare hands, unseen (its model is drawn over it).
        let maho = MAHORAGA_NEXT.swap(false, Ordering::Relaxed);
        if maho {
            *MAHORAGA_PED.lock().unwrap_or_else(|e| e.into_inner()) = Some((g0, g1));
            MAHORAGA_G1.store(g1, Ordering::Relaxed);
            native(N_VISIBLE, &[g0, g1, 0]);
            tracing::info!(guard = format!("{g0:#x}"), "mod menu: SUKUNA, Mahoraga is this bodyguard");
        }
        if let Some((collection, spec)) = larp_modmenu::features::guard_weapon().filter(|_| !maho) {
            let character = entity_of_handle(g0, g1);
            if character != 0 {
                let mut given = [0u64; 7];
                give_to(character, collection, true, g0, g1, &mut given);
                GUARD_EQUIP[0].store(g0, Ordering::Relaxed);
                GUARD_EQUIP[1].store(g1, Ordering::Relaxed);
                GUARD_EQUIP[2].store(spec as u64, Ordering::Relaxed);
                GUARD_EQUIP[3].store(waypoint_clock() + GUARD_EQUIP_MS, Ordering::Relaxed);
                GUARD_GIVEN.store(given[3] | 1 << 63, Ordering::Relaxed);
                // Known as given (taken in hand by GUARD_EQUIP), so that `guards_follow` gives it only on a change.
                let mut arms = GUARD_ARMS.lock().unwrap_or_else(|e| e.into_inner());
                arms.retain(|(g, _, _)| *g != (g0, g1));
                arms.push(((g0, g1), spec, 0));
            }
        }
    }
    for (a, v) in GUARD_SEEN.iter().zip(seen).rev() {
        a.store(v, Ordering::Relaxed);
    }
}

/// The test file's ENEMIES (`foe <model>`, GOJO's tests without GOD MODE, 04/12): the next character made is set
/// against the player; those made, told again every 2 s, and `status` asked once.
static FOE_NEXT: AtomicBool = AtomicBool::new(false);
static FOES_ON: AtomicBool = AtomicBool::new(false);
static STATUS_ASKED: AtomicBool = AtomicBool::new(false);
/// The test file's `unstick <n>`: one way of giving the player its moves back, tried alone (0: none asked).
static UNSTICK: AtomicU32 = AtomicU32::new(0);
/// `gore <n>` asked, for the next pass (see [`gore_test`]).
static GORE: AtomicU32 = AtomicU32::new(0);
static BOOM: AtomicU32 = AtomicU32::new(0);
static FOES: Mutex<(u64, Vec<(u64, u64)>)> = Mutex::new((0, Vec::new()));
/// The test enemies are killed when the player's health falls to this (of 130).
const FOE_SAFE_HEALTH: i32 = 50;

/// A character just made set against the player: kept, never fleeing, in the enemies' group, armed with the guards'
/// weapon if one is picked, fighting the player (as PROVOCATION's passers-by, which came).
fn foe_setup(g0: u64, g1: u64, c0: u64, c1: u64) {
    native(N_MISSION_ENTITY, &[g0, g1, 1, 1]);
    native(N_BLOCK_EVENTS, &[g0, g1, 1]);
    native(N_CLEAR_TASKS, &[g0, g1, 1]);
    native(N_FLEE_ATTRIBUTES, &[g0, g1, 512 | 1024 | 128, 1]);
    native(N_FLEE_ATTRIBUTES, &[g0, g1, 1 | 2 | 4 | 8 | 16 | 32 | 64, 0]);
    for attribute in [5u64, 46] {
        native(N_COMBAT_ATTRIBUTES, &[g0, g1, attribute, 1]);
    }
    native(N_COMBAT_ABILITY, &[g0, g1, 2]);
    native(N_ACCURACY, &[g0, g1, 60]);
    let ours = native(N_GET_RELATIONSHIP, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    make_enemy(g0, g1, if ours != 0 { ours } else { PLAYER_GROUP_HASH });
    let mut armed = false;
    if let Some((collection, spec)) = larp_modmenu::features::guard_weapon() {
        let character = entity_of_handle(g0, g1);
        if character != 0 {
            let mut given = [0u64; 7];
            give_to(character, collection, true, g0, g1, &mut given);
            GUARD_EQUIP[0].store(g0, Ordering::Relaxed);
            GUARD_EQUIP[1].store(g1, Ordering::Relaxed);
            GUARD_EQUIP[2].store(spec as u64, Ordering::Relaxed);
            GUARD_EQUIP[3].store(waypoint_clock() + GUARD_EQUIP_MS, Ordering::Relaxed);
            armed = true;
        }
    }
    native(N_REGISTER_TARGET, &[g0, g1, c0, c1, 1]);
    native(N_COMBAT_PED, &[g0, g1, c0, c1, 0, 16, COMBAT_MS, 0]);
    let mut foes = FOES.lock().unwrap_or_else(|e| e.into_inner());
    if !foes.1.contains(&(g0, g1)) {
        foes.1.push((g0, g1));
    }
    foes.0 = 0;
    FOES_ON.store(true, Ordering::Relaxed);
    let health = native(N_HEALTH, &[g0, g1]).map_or(-1, |r| r[0] as u32 as i32);
    tracing::info!(enemy = format_args!("{:x}", g1), armed, health, count = foes.1.len(), "mod menu: TEST enemy made");
}

/// The enemies told again to fight round the player every 2 s, and the state logged then (or at once for `status`):
/// the player's health, each enemy's health, distance and whether dead; the dead dropped after their line.
fn foes_step(c0: u64, c1: u64, asked: bool) {
    let now = waypoint_clock();
    let mut foes = FOES.lock().unwrap_or_else(|e| e.into_inner());
    if !asked && now < foes.0 {
        return;
    }
    foes.0 = now + 2_000;
    let body = position_of(c0, c1);
    let xyzw = native(N_COORDS, &[c0, c1, 1]);
    let player_health = native(N_HEALTH, &[c0, c1]).map_or(-1, |r| r[0] as u32 as i32);
    let player_dead = native(N_DEAD, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0);
    // The player low or dead: the enemies killed at once. Left on, two unarmed ones beat GOJO to death while nothing was
    // asked (session gojo-test7: respawned 300 m off, on the player's own save).
    if player_dead || (0..=FOE_SAFE_HEALTH).contains(&player_health) {
        for (h0, h1) in std::mem::take(&mut foes.1) {
            if native(N_DEAD, &[h0, h1]).is_none_or(|r| r[0] & 0xFF == 0) {
                gojo_kill((h0, h1), c0, c1);
            }
        }
        FOES_ON.store(false, Ordering::Relaxed);
        tracing::warn!(player_health, player_dead, "mod menu: TEST enemies killed, the player low");
        return;
    }
    let mut lines = Vec::new();
    foes.1.retain(|&(h0, h1)| {
        let dead = native(N_DEAD, &[h0, h1]).is_some_and(|r| r[0] & 0xFF != 0);
        let health = native(N_HEALTH, &[h0, h1]).map_or(-1, |r| r[0] as u32 as i32);
        let d = match (position_of(h0, h1), body) {
            (Some(p), Some(b)) => len3(sub3(p, b)),
            _ => -1.0,
        };
        lines.push(format!("{:x}:{}{}@{:.1}m", h1 & 0xFFFF, health, if dead { "(mort)" } else { "" }, d));
        if !dead && now >= GOJO_HOLDING.load(Ordering::Relaxed) {
            guard_calm(h0, h1);
            if let Some([xy, zw, ..]) = xyzw {
                native(N_COMBAT_HATED, &[h0, h1, xy, zw, 60f32.to_bits() as u64, 0, 0, 0, 0, 0]);
            }
        }
        !dead
    });
    FOES_ON.store(!foes.1.is_empty(), Ordering::Relaxed);
    let at = body.map_or_else(String::new, |b| format!("{:.2} {:.2} {:.2}", b[0], b[1], b[2]));
    let attached = native(N_ATTACHED, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0);
    let ragdoll = native(N_IS_RAGDOLL, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0);
    tracing::info!(player_health, player_dead, at, attached, ragdoll, hold_mode = larp_modmenu::features::gojo_hold_mode(), gojo = gojo_active(), enemies = lines.join(" "), asked, "mod menu: TEST state");
}

/// NO-CLIP: the character (held still, without collision) moved by the left stick along the camera (its pitch
/// too) and up or down by the triggers, the distance from the time since the last move; facing the camera.
fn noclip_step(c0: u64, c1: u64) {
    let now = waypoint_clock();
    let last = NOCLIP_AT.swap(now, Ordering::Relaxed);
    let dt = if last == 0 { 0.04 } else { (now.saturating_sub(last).min(100)) as f32 / 1000.0 };
    let (lx, ly, up) = larp_modmenu::features::noclip_sticks();
    let Some([rot, yaw_bits, ..]) = native(N_CAM_ROT, &[2]) else { return };
    let (xy, zw) = match NOCLIP_POS[0].load(Ordering::Relaxed) {
        0 => {
            let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) else { return };
            (xy, zw)
        }
        xy => (xy, NOCLIP_POS[1].load(Ordering::Relaxed)),
    };
    let yaw_deg = f32::from_bits(yaw_bits as u32);
    if !yaw_deg.is_finite() {
        return;
    }
    native(N_SET_HEADING, &[c0, c1, yaw_deg.to_bits() as u64]);
    if lx.abs() < 0.15 && ly.abs() < 0.15 && up.abs() < 0.1 {
        return;
    }
    let (yaw, pitch) = (yaw_deg.to_radians(), f32::from_bits(rot as u32).to_radians());
    // The title's headings: 0 faces +y, growing to the left.
    let (fx, fy) = (-yaw.sin(), yaw.cos());
    let (rx, ry) = (yaw.cos(), yaw.sin());
    let step = NOCLIP_SPEED * dt;
    let (x, y, z) = (f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32), f32::from_bits(zw as u32));
    let ahead = ly * pitch.cos();
    let (x, y, z) = (x + (fx * ahead + rx * lx) * step, y + (fy * ahead + ry * lx) * step, z + (ly * pitch.sin() + up) * step);
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        return;
    }
    let xy = x.to_bits() as u64 | (y.to_bits() as u64) << 32;
    NOCLIP_POS[1].store(z.to_bits() as u64, Ordering::Relaxed);
    NOCLIP_POS[0].store(xy, Ordering::Relaxed);
    native(N_SET_COORDS, &[c0, c1, xy, z.to_bits() as u64, 0, 0, 0, 0, 0]);
}

/// The fun actions (see `features::FunAction`) at the character's place: an explosion 20 m in front, a meteor of
/// the shower (12 to 40 m around, the character never under it), the pedestrians within 100 m removed.
fn fun_step(fun: u64, c0: u64, c1: u64) {
    use larp_modmenu::features::FunAction;
    let (Some([xy, zw, ..]), Some([h, ..])) = (native(N_COORDS, &[c0, c1, 1]), native(N_HEADING, &[c0, c1])) else { return };
    let (x, y) = (f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32));
    let at = |dx: f32, dy: f32| ((x + dx).to_bits() as u64 | ((y + dy).to_bits() as u64) << 32, zw);
    let one = 1f32.to_bits() as u64;
    // Type 0, scale 1, audible, visible, shake 1: the session's call the player saw.
    let boom = |(p0, p1): (u64, u64)| native(N_EXPLOSION, &[p0, p1, 0, one, 1, 0, one]);
    if fun & 1 << FunAction::Explosion as u32 != 0 {
        let a = f32::from_bits(h as u32).to_radians();
        boom(at(-20.0 * a.sin(), 20.0 * a.cos()));
    }
    let now = waypoint_clock();
    if METEORS_LEFT.load(Ordering::Relaxed) != 0 && now >= METEOR_NEXT.load(Ordering::Relaxed) {
        METEOR_NEXT.store(now + 150, Ordering::Relaxed);
        // xorshift: where this one falls.
        let mut s = METEOR_SEED.load(Ordering::Relaxed) ^ xy.rotate_left(17);
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        METEOR_SEED.store(s, Ordering::Relaxed);
        let angle = (s & 0xFFFF) as f32 / 65536.0 * std::f32::consts::TAU;
        let dist = 12.0 + ((s >> 16) & 0xFFFF) as f32 / 65536.0 * 28.0;
        boom(at(dist * angle.cos(), dist * angle.sin()));
        METEORS_LEFT.fetch_sub(1, Ordering::Relaxed);
    }
    if fun & 1 << FunAction::ClearPeds as u32 != 0 {
        native(N_CLEAR_PEDS, &[xy, zw, 100f32.to_bits() as u64, 0, 0, 0]);
    }
}

/// GOJO SATORU's techniques (04/12, `FunAction::GojoBlue`, `GojoRed`, `GojoPurple`; menu GOJO SATORU, keys F5 to F7):
/// the one running, on the title's thread, a few seconds of passes each. Made only of natives found in this build:
/// explosions (ADD_EXPLOSION, the type the player saw), velocities (SET_ENTITY_VELOCITY), pushes (APPLY_FORCE_TO_ENTITY,
/// ACTIVATE_PHYSICS) and coloured light (DRAW_LIGHT_WITH_RANGE, held every pass). The characters are the pool's, the
/// vehicles those they are in; neither the player, its vehicle nor its guards are touched. The player is made
/// invincible and kept from falling while it runs (unless GOD MODE or PAS DE RAGDOLL already are), then given back.
struct Technique {
    /// 1 BLEU, 2 ROUGE, 3 VIOLET.
    kind: u8,
    start: u64,
    /// BLEU's orb, ROUGE's blast, VIOLET's hands; the view's direction (unit).
    at: [f32; 3],
    dir: [f32; 3],
    next: u64,
    next_boom: u64,
    /// What the technique put on the player, to take off at the end.
    protected: bool,
    no_fall: bool,
    slowed: bool,
    /// Each target touched: its handle, its distance to the technique's point when first seen, and the last one.
    seen: Vec<((u64, u64), f32, f32)>,
    pushes: u32,
    booms: u32,
    /// BLEU's crush done (its ring of light still drawn).
    burst: bool,
    /// BLEU's fan after the crush: how many times its throws were given (three, the blast's own push between).
    scatter: u8,
    /// The player held where it stands (its position frozen, standing still) until `hold` ms (04/12: casting while
    /// running threw the camera about and the arms off).
    frozen: bool,
    hold: u64,
    /// When its standing still is given again (ms): in pieces of STILL_PIECE_MS, never for the whole hold (the player,
    /// 04/12, session 2026-12-04_08-01-22_gojo-video-joueur: still held ~34 s after a VIOLET. Its 15.4 s of standing
    /// still counted in the title's time, slowed to 0.45 while it charges, and the clearing at the release waited for it).
    still: u64,
    /// The passers-by the technique touched (whose deaths make GOJO speak), the props it moved.
    peds: Vec<(u64, u64)>,
    props: u32,
    /// The knock-down blasts given, one entry a blast (session 2026-12-04_02-26-42_gojo-up2: 97 in one BLEU, the dead
    /// never ragdolling were blasted every tick, the picture fell to 3 fps): at most 2 a passer-by, 16 a technique.
    knocked: Vec<(u64, u64)>,
    /// The other powers (04/12, the GTA V Gojo mod's video): the one aimed at, a second point (BLEU RAPIDE's landing,
    /// BLEU MAX's start, ROUGE FRAPPE's take-off, TELEPORTATION's arrival, the take-down's launch, a Domain's last
    /// kill), a step, a moment (ms of its age), ROUGE PISTOLET's shots (when, from, to, burst), the passers-by a
    /// Domain froze, the clock it changed (hours, minutes).
    target: Option<(u64, u64)>,
    aux: [f32; 3],
    stage: u32,
    mark: u64,
    shots: Vec<(u64, [f32; 3], [f32; 3], bool)>,
    held_peds: Vec<(u64, u64)>,
    clock: Option<(u64, u64)>,
    /// VIOLET: where its sphere was at the last look (None before its flight), its path since then swept for kills.
    swept: Option<[f32; 3]>,
    /// The Domain: where the player cast it (brought back there for its Hollow Purple).
    home: Option<[f32; 3]>,
    /// The Domain's cinematic shot: 0 not begun, 1 the camera swung (logged), 2 its place read back (logged).
    shot: u8,
    /// The Domain's target set on the ground as the player stands, how many times (`gojo_level_with`).
    snaps: u8,
    /// TAKE-DOWN: this one's blow is a BLACK FLASH (one take-down in two, 05/12 night).
    black: bool,
}

/// The techniques' names (logs), by kind.
const GOJO_NAMES: [&str; 14] = [
    "",
    "BLEU",
    "ROUGE",
    "VIOLET",
    "BLEU RAPIDE",
    "BLEU MAX",
    "ROUGE PISTOLET",
    "ROUGE FRAPPE",
    "ROUGE MAX",
    "TELEPORTATION",
    "PROVOCATION",
    "TAKE-DOWN",
    "EXTENSION DU TERRITOIRE",
    "DOMAINE 0.2",
];
/// Their sounds' names (`<name>.wav` or `.mp3` in `LARP_GOJO_SOUNDS`), by kind; ROUGE PISTOLET's is played at each
/// shot, the take-down's smash has its own (`takedown-frappe`). BLEU and BLEU MAX swapped theirs (the player, 04/12
/// evening: "tu inverses les sons, tu modifies aussi la durée"): BLEU plays bleu-max (15.7 s, its crush near its
/// end), BLEU MAX plays bleu (its burst at the crush the player set in it).
/// The Domain with a target's sound (06/12: the player's 1205.wav, its video 1205.mp4 the sequence's model).
const DOMAIN_TARGET_SOUND: &str = "domaine-cible";
/// TAKE-DOWN's second sound (06/12, the player's takedown.mp3 with the blink mixed in), and the BLACK FLASH strike's
/// (his takedownchopped.mp3: "tu le mets que quand il y a le black flash dans le takedown").
const TAKEDOWN_SECOND_SOUND: &str = "takedown-2";
const TAKEDOWN_BLACK_SOUND: &str = "takedown-blackflash";
const GOJO_SOUNDS: [&str; 14] =
    ["", "bleu-max", "rouge", "violet", "bleu-rapide", "bleu", "", "rouge-frappe", "rouge-max", "teleport", "provocation", "takedown", "domaine", "domaine-flash"];

static GOJO: std::sync::Mutex<Option<Technique>> = std::sync::Mutex::new(None);
/// The running technique's glowing shapes for our drawing in the scene (`scene::Scene::orbs`), written each pass.
static GOJO_ORBS: std::sync::Mutex<Vec<[f32; larp_modmenu::scene::ORB_FLOATS]>> = std::sync::Mutex::new(Vec::new());
/// The running technique's gestures for our model (04/12, after the KnivesOut Gojo's previews: the hand held out to
/// BLEU, the finger raised to ROUGE, the hands meeting for VIOLET): each hand's grip and its weight.
static GOJO_POSE: std::sync::Mutex<[Option<(larp_modmenu::scene::Grip, f32)>; 2]> = std::sync::Mutex::new([None, None]);
/// Where each gesture's shoulder was reckoned (BLEU and ROUGE cast on the move): our drawing moves the hand by how far
/// the real shoulder is from it, so the arm keeps its place on the body as it runs and sways (reckoned from the
/// character's position alone, the hand stayed behind a running body and the arm was thrown about: the player, 04/12).
static GOJO_ANCHOR: std::sync::Mutex<[Option<[f32; 3]>; 2]> = std::sync::Mutex::new([None, None]);
/// Where each gesture's elbow goes (world direction; none: down and outward), written with [`GOJO_POSE`] (05/12
/// night: VIOLET's hand signs with their elbows out to the sides; the other gestures keep down and outward).
static GOJO_ELBOW: std::sync::Mutex<[Option<[f32; 3]>; 2]> = std::sync::Mutex::new([None, None]);
/// ROUGE: the red point charged at the raised index before the face, the hand swung to aim at its end, then shot like
/// a pistol (ms; the anime, the player's pictures, 04/12).
const RED_CHARGE_MS: u64 = 1_000;
/// BLEU: its ring of light after the crush (ms).
const BLUE_RING_MS: u64 = 400;
static GOJO_RUNNING: AtomicBool = AtomicBool::new(false);
/// BLEU lasts this long, then crushes what it holds (ms): our own sound's (nos-sons\bleu.wav), the hand signs' scale.
const BLUE_MS: u64 = 3_200;
/// BLEU's crush in its sound since the swap (bleu-max.wav, 15.7 s, even all along: where BLEU MAX's sphere burst,
/// 2.4 s of charge and 90 m at 8 m/s); `bleu_max=` in temps.txt.
const BLUE_LONG_MS: u64 = 13_650;
/// ROUGE: the blast's pushes and light (ms).
const RED_MS: u64 = 1_400;
/// VIOLET: the charge (the hand signs of the Hollow Purple clip, the two colours meeting, the world slowed), then the
/// flight at its speed over its reach.
const PURPLE_CHARGE_MS: u64 = 2_400;
const PURPLE_SPEED: f32 = 70.0;
const PURPLE_REACH: f32 = 220.0;
/// VIOLET kills only within this of its start (m); see its sweep.
const PURPLE_KILL_M: f32 = 30.0;

/// BLEU and ROUGE in all their forms (not ROUGE FRAPPE, which jumps the player itself): cast walking or running.
fn gojo_walks(kind: u8) -> bool {
    matches!(kind, 1 | 2 | 4 | 5 | 6 | 8)
}

fn gojo_active() -> bool {
    GOJO_RUNNING.load(Ordering::Relaxed)
}

/// The running technique's gestures: [right hand, left hand].
fn gojo_pose() -> [Option<(larp_modmenu::scene::Grip, f32)>; 2] {
    *GOJO_POSE.lock().unwrap_or_else(|e| e.into_inner())
}

/// LOCAL (`LARP_GOJO_SOUNDS=<folder>`, 04/12): a technique's sounds, `<name>.wav` or `.mp3` (made by
/// scripts/make-gojo-sounds.py, or the player's own), else `<name>-voix.*` (the player's own, none made), played
/// through Windows' MCI on a thread of its own that ends with it, alone ([`gojo_play`]). `LARP_GOJO_VOLUME` 0 to 1000 (default 1000). None in
/// the folder or no folder: silence (the title's explosions are still heard).
fn gojo_sound(name: &str) {
    static DIR: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    let Some(dir) = DIR.get_or_init(|| std::env::var_os("LARP_GOJO_SOUNDS").map(std::path::PathBuf::from)) else { return };
    // One sound at a time (04/12): the technique's own, else its `-voix`.
    let found = [name.to_owned(), format!("{name}-voix")].into_iter().find_map(|part| ["wav", "mp3"].iter().map(|e| dir.join(format!("{part}.{e}"))).find(|f| f.is_file()));
    if let Some(file) = found {
        gojo_play(file);
    }
}

/// The last blow's sound (ms): one blow, one sound (ours and the title's counted mark of it come a pass apart).
static GOJO_LAST_HIT: AtomicU64 = AtomicU64::new(0);

/// The sound playing that a blow may cut (its serial: a line's or a blow's; 0: none).
static GOJO_SOUND_SOFT: AtomicU32 = AtomicU32::new(0);

/// A blow's sound (hit.wav, 0.26 s), at every blow that lands (06/12): over a line or the blow before (it cut short),
/// never over a technique's sound, during the technique or after it while it still plays (06/12, the player: "des
/// fois dans les takedown j'ai takedown-frappe qui se lance 2 fois, le deuxième son se lance à la moitié du premier":
/// the take-down's strike, counted as the player's blow once it had ended, played hit.wav, which cut takedown-frappe,
/// itself opening on the same hit). Before, any sound playing kept it silent.
fn gojo_hit_sound(now: u64) {
    let playing = GOJO_SOUND_NOW.load(Ordering::Relaxed);
    if gojo_active() || (playing != 0 && playing != GOJO_SOUND_SOFT.load(Ordering::Relaxed)) || now.saturating_sub(GOJO_LAST_HIT.load(Ordering::Relaxed)) < 200 {
        return;
    }
    GOJO_LAST_HIT.store(now, Ordering::Relaxed);
    gojo_sound("hit");
    GOJO_SOUND_SOFT.store(GOJO_SOUND_NOW.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// The sound of GOJO's playing (its serial; 0: none). One at a time (the player, 04/12: "2 sons ne peuvent pas se
/// jouer en même temps"): a new one stops the one playing, and a line waits for it to end ([`gojo_sound_busy`]).
static GOJO_SOUND_NOW: AtomicU32 = AtomicU32::new(0);

fn gojo_sound_busy() -> bool {
    GOJO_SOUND_NOW.load(Ordering::Relaxed) != 0
}

/// A sound file played through MCI on a thread of its own that ends with it (`LARP_GOJO_VOLUME`); the one playing
/// before stops.
fn gojo_play(file: std::path::PathBuf) {
    gojo_play_on(file, &GOJO_SOUND_NOW);
}

/// SUKUNA's voice: a second channel, so a line is heard over a technique's own sound (the player, 11/12: "quand je
/// fais une attaque, j'ai pas de voix").
static SUKUNA_VOICE_NOW: AtomicU32 = AtomicU32::new(0);

/// [`gojo_play`] on a channel of its own: `channel` holds the serial of the sound playing on it.
fn gojo_play_on(file: std::path::PathBuf, channel: &'static AtomicU32) {
    static VOLUME: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    static SERIAL: AtomicU32 = AtomicU32::new(0);
    let volume = *VOLUME.get_or_init(|| std::env::var("LARP_GOJO_VOLUME").ok().and_then(|v| v.parse().ok()).unwrap_or(1000u32).min(1000));
    {
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed).wrapping_add(1).max(1);
        // The one playing sees it is no longer the one and stops (each thread speaks only to its own MCI device).
        channel.store(serial, Ordering::Relaxed);
        let alias = format!("darner_gojo_{serial}");
        let spawned = std::thread::Builder::new().name("gojo-sound".into()).spawn(move || {
            #[cfg(windows)]
            {
                let ask = |command: &str, answer: &mut [u16]| -> u32 {
                    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
                    // SAFETY: a NUL-terminated command of ours, a return buffer of ours of the length given (or none),
                    // no window to notify.
                    unsafe {
                        windows_sys::Win32::Media::Multimedia::mciSendStringW(
                            wide.as_ptr(),
                            if answer.is_empty() { std::ptr::null_mut() } else { answer.as_mut_ptr() },
                            answer.len() as u32,
                            std::ptr::null_mut(),
                        )
                    }
                };
                let send = |command: &str| ask(command, &mut []);
                let opened = send(&format!("open \"{}\" type mpegvideo alias {alias}", file.display()));
                if opened != 0 {
                    tracing::warn!(file = %file.display(), error = opened, "mod menu: GOJO sound not opened");
                    let _ = channel.compare_exchange(serial, 0, Ordering::Relaxed, Ordering::Relaxed);
                    return;
                }
                send(&format!("set {alias} time format milliseconds"));
                let mut answer = [0u16; 32];
                let length = if ask(&format!("status {alias} length"), &mut answer) == 0 {
                    String::from_utf16_lossy(&answer[..answer.iter().position(|c| *c == 0).unwrap_or(answer.len())]).trim().parse::<u64>().unwrap_or(30_000)
                } else {
                    30_000
                };
                send(&format!("setaudio {alias} volume to {volume}"));
                let played = send(&format!("play {alias}"));
                if played != 0 {
                    tracing::warn!(file = %file.display(), error = played, "mod menu: GOJO sound not played");
                }
                let start = std::time::Instant::now();
                while played == 0 && channel.load(Ordering::Relaxed) == serial && (start.elapsed().as_millis() as u64) < length.min(60_000) + 150 {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                send(&format!("stop {alias}"));
                send(&format!("close {alias}"));
            }
            let _ = channel.compare_exchange(serial, 0, Ordering::Relaxed, Ordering::Relaxed);
        });
        if spawned.is_err() {
            tracing::warn!("mod menu: GOJO sound thread not made");
        }
    }
}

/// The player given back after a technique's hold: its position unfrozen and its standing still ended. Left to its
/// own time, TASK_STAND_STILL kept it in place for minutes after BLEU and ROUGE (the player, 04/12: freed after 5 to
/// 10 minutes away).
///
/// Never CLEAR_PED_TASKS on the player: with it (its second slot 1, "at once"), the player turned on the spot but never
/// walked again until its death (the player, 04/12: "je fais un violet, je suis encore bloqué"; at= unchanged to the
/// hundredth between techniques in sessions gojo-fix4 to gojo-fix6). The standing still is given in short pieces
/// ([`STILL_PIECE_MS`]) that end by themselves.
fn gojo_free(c0: u64, c1: u64) {
    native(N_FREEZE_POSITION, &[c0, c1, 0]);
}

/// After a technique moved the player (TELEPORTATION, TAKE-DOWN, the Domain): until when it is watched for floating,
/// since when it floats, which remedy comes next, when, and whether its height was logged once.
/// The player's session gojo-joueur4: after each TAKE-DOWN its character hung about 1 m over the ground in the fall's
/// pose and never came down ("il veut pas tomber", the pelvis 2 m over the ground for over 10 s).
static LAND_WATCH: std::sync::Mutex<(u64, u64, u8, u64, bool)> = std::sync::Mutex::new((0, 0, 0, 0, false));

/// The player watched for 8 s from now.
fn land_watch_arm(now: u64) {
    *LAND_WATCH.lock().unwrap_or_else(|e| e.into_inner()) = (now + 8_000, 0, 0, 0, false);
}

/// Every pass with no technique running (and through TAKE-DOWN's last stage): while watched, the player on foot with
/// nothing under it within 1.7 m of its pelvis (a ray down, vehicles and props included) and not falling (under 1 m/s)
/// for 400 ms floats: its physics woken and pushed down first (6 m/s), then, 400 ms later, put back 1 m over what is
/// under it, then its physics woken again; each step logged.
fn land_watch_step(c0: u64, c1: u64, now: u64) {
    let mut w = LAND_WATCH.lock().unwrap_or_else(|e| e.into_inner());
    if now >= w.0 {
        return;
    }
    let Some(p) = position_of(c0, c1) else { return };
    if native(N_VEHICLE_OF, &[c0, c1, 0]).is_none_or(|r| r[0] | r[1] != 0) {
        return;
    }
    let under = gojo_probe(c0, c1, p, add3(p, [0.0, 0.0, -1.0], 6.0)).map(|(e, _)| p[2] - e[2]);
    let (vx, vy, vz) = native(N_GET_VELOCITY, &[c0, c1, 0]).map_or((0.0, 0.0, 0.0), vector);
    if !w.4 {
        w.4 = true;
        tracing::info!(?under, vz, "mod menu: GOJO landing watched");
    }
    let floating = under.is_none_or(|h| h > 1.7) && vz.abs() < 1.0;
    if !floating {
        if w.1 != 0 {
            tracing::info!(?under, vz, step = w.2, "mod menu: GOJO landing: on its feet again");
        }
        w.1 = 0;
        return;
    }
    if w.1 == 0 {
        w.1 = now;
        w.3 = now + 400;
    }
    if now < w.3 || w.2 >= 3 {
        return;
    }
    w.3 = now + 400;
    // The physics woken first since 05/12: in the player's session of 05/12 16:03 the push and the putting back did
    // nothing (the pelvis 2.03 m over the ground through both, 1.3 to 3.1 s floating), the physics woken set it down
    // every time.
    match w.2 {
        0 => {
            native(N_DYNAMIC, &[c0, c1, 1]);
            native(N_ACTIVATE_PHYSICS, &[c0, c1]);
            native(N_SET_VELOCITY, &[c0, c1, pack(vx, vy), (-6.0f32).to_bits() as u64]);
        }
        1 => {
            let floor = under.map_or_else(|| ground_below(p[0], p[1], p[2] + 0.3).unwrap_or(p[2] - 1.0), |h| p[2] - h);
            gojo_free(c0, c1);
            native(N_SET_COORDS, &[c0, c1, pack(p[0], p[1]), (floor + 1.0).to_bits() as u64, 0, 0, 0, 0, 0]);
            native(N_SET_VELOCITY, &[c0, c1, 0, 0]);
        }
        _ => {
            native(N_DYNAMIC, &[c0, c1, 1]);
            native(N_ACTIVATE_PHYSICS, &[c0, c1]);
        }
    }
    tracing::warn!(?under, vz, step = w.2, floating_ms = now - w.1, "mod menu: GOJO landing: the player floats (0 physics woken and pushed down, 1 put back on the ground, 2 physics woken again)");
    w.2 += 1;
}

/// How a technique holds the player on foot: 1 free (`LARP_GOJO_HOLD=0`), 2 its position frozen, 3 standing still
/// (the default), 4 both; the test file's `hold <n>` overrides it. Never both by default: standing still given while
/// frozen left the player frozen for good, turning on the spot, floating 1 m up if moved, until its death; nothing
/// freed it (FREEZE off, either clear of its tasks, physics, collision, a resurrection: session 2026-12-04_11-08
/// gojo-test2, `hold 4`); `hold 2` and `hold 3` each gave it back at once, and standing still alone held it through
/// VIOLET's charge with the key down (gojo-test3).
fn gojo_hold_mode() -> u32 {
    match larp_modmenu::features::gojo_hold_mode() {
        0 if std::env::var("LARP_GOJO_HOLD").is_ok_and(|v| v == "0") => 1,
        0 => 3,
        m => m,
    }
}

/// The standing still a technique's hold gives, a piece at a time (title's ms; at most 1.1 s of ours when slowed).
const STILL_PIECE_MS: u64 = 500;

/// 0 before `from`, 1 after `to`, smooth between (ms).
fn ramp(age: u64, from: u64, to: u64) -> f32 {
    let k = ((age as f32 - from as f32) / (to.saturating_sub(from).max(1)) as f32).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// How far TELEPORTATION's strokes came down for a blink at `at` (ms): down over the 150 ms before it, back up over
/// the 360 ms after it.
fn blink(age: u64, at: u64) -> f32 {
    ramp(age, at.saturating_sub(150), at) * (1.0 - ramp(age, at + 60, at + 420))
}

/// How far `a` is from the character's pelvis `body`.
fn body_dist(a: [f32; 3], body: [f32; 3]) -> f32 {
    len3(sub3(a, body))
}

/// TAKE-DOWN's kick in the air (ms from its start), and how far our drawing is turned past facing the target then
/// (degrees). A spinning circular kick (the player's video, 04/12 night: "un genre de coup de pied retourné circulaire
/// et tu pivotes"; a half turn and an upright body before): a turn and a quarter over the 650 ms before, slow then
/// fast (the right leg out to the side sweeps a whole circle and comes round onto the target, the body side on to it),
/// then the quarter given back after (facing it).
/// Since 05/12 the strikes are `larp_modmenu::moves` (three of them, one each time in turn): the same poses as the
/// preview videos made off the game.
const TAKEDOWN_KICK: u64 = larp_modmenu::moves::STRIKE;

/// The strike of the TAKE-DOWN running now (an index of `larp_modmenu::moves::Takedown::ALL`), and the next one's.
static TAKEDOWN_NOW: AtomicU32 = AtomicU32::new(0);
static TAKEDOWN_NEXT: AtomicU32 = AtomicU32::new(0);

/// The strike of the TAKE-DOWN running now.
fn takedown_kind() -> larp_modmenu::moves::Takedown {
    larp_modmenu::moves::Takedown::ALL[TAKEDOWN_NOW.load(Ordering::Relaxed) as usize % 3]
}

/// The next TAKE-DOWN's strike, taken: the three in turn (the spinning kick, the front flip, the punch), or always
/// the one `LARP_MOD_GOJO_TAKEDOWN` names (spin, flip, punch).
fn takedown_pick() -> larp_modmenu::moves::Takedown {
    use larp_modmenu::moves::Takedown;
    let fixed = std::env::var("LARP_MOD_GOJO_TAKEDOWN").ok().and_then(|s| Takedown::parse(&s));
    let i = match fixed {
        Some(k) => Takedown::ALL.iter().position(|&x| x == k).unwrap_or(0) as u32,
        None => TAKEDOWN_NEXT.fetch_add(1, Ordering::Relaxed) % 3,
    };
    TAKEDOWN_NOW.store(i, Ordering::Relaxed);
    Takedown::ALL[i as usize]
}

/// A spinning kick's turn (degrees) from `from` to `to` (ms): a turn and a quarter (the side of the kicking leg comes
/// onto what faces the body at 0), slow then fast (its speed the greatest as it strikes, not eased off); `way` 1 the
/// right leg (heading rising), -1 the left.
fn spin_kick(age: u64, from: u64, to: u64, way: f32) -> f32 {
    let k = ((age as f32 - from as f32) / to.saturating_sub(from).max(1) as f32).clamp(0.0, 1.0);
    way * 450.0 * k * k
}

/// A spinning kick's leg out to the side at hip height (body frame; right `side` 1, left -1), `drop` metres lower,
/// its instep leading the sweep; its chamber, the knee drawn up and out.
fn kick_out(side: f32, drop: f32) -> larp_modmenu::scene::Kick {
    larp_modmenu::moves::kick_out(side, drop)
}

fn kick_chamber(side: f32) -> larp_modmenu::scene::Kick {
    larp_modmenu::moves::kick_chamber(side)
}

/// TELEPORTATION's strokes' shell round the character (04/12 night): its half width (metres) and how many times higher
/// than wide it is. The strokes stand on a box inside it (0.45 m half wide, 1 m half high, `inscene`'s LINES): from the
/// ground to 0.25 m over the head of a character whose pelvis is 1 m up. The box's corners stay within the shell.
const LINES_RADIUS: f32 = 0.9;
const LINES_TALL: f32 = 1.65;

fn norm3(a: [f32; 3]) -> [f32; 3] {
    let l = len3(a).max(1e-6);
    [a[0] / l, a[1] / l, a[2] / l]
}

/// The heading (degrees) SUKUNA's playing clip faces; NaN while none plays.
static SUKUNA_FRONT: AtomicU32 = AtomicU32::new(f32::NAN.to_bits());
/// Which of DISMANTLE's two animations comes next (the mod alternates them).
static SUKUNA_KAI: AtomicU32 = AtomicU32::new(0);

/// GOKU (11/12/2026): his techniques, in a file of their own beside this one.
#[path = "modgame_goku.rs"]
mod goku;
#[path = "modgame_sun.rs"]
mod sun;
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use goku::arena;

/// A technique of SUKUNA's running (11/12, after the San Andreas mod's scripts, their timings as fractions of each
/// animation turned into milliseconds; the damage by time, not by frame as theirs).
struct Sukuna {
    kind: larp_modmenu::features::FunAction,
    began: u64,
    /// The pass before this one (ms), for what advances by time.
    last: u64,
    /// The player's centre and the level way it faced at the cast, and the full way the view looked.
    from: [f32; 3],
    front: [f32; 3],
    view: [f32; 3],
    /// The point the technique works at (CLEAVE's rain, the arrow's end).
    at: [f32; 3],
    /// What was done once (bits, each technique's own).
    done: u32,
    /// The flying slash or arrow: where it is, and whether it still flies.
    shot: [f32; 3],
    flying: bool,
    /// The last damage tick (ms) and who was already hit.
    tick: u64,
    hit: Vec<(u64, u64)>,
    /// When a domain was told to close (ms; 0: not yet).
    stop: u64,
    /// Short-lived sprites: (name, place, half size, colour, strength, axis, roll, born, life ms, solid).
    bits: Vec<SukunaBit>,
    /// DISMANTLE's form: 0 three upright lines (the arm raised), 1 one level blade (the arm swept).
    form: u8,
    /// The one a shot is on (a domain's close-up, BLACK FLASH's victim), and where it stood.
    aim: Option<((u64, u64), [f32; 3])>,
}

/// A sprite facing the view, still, as it is.
fn sbit(name: &'static str, at: [f32; 3], half: f32, colour: [f32; 3], strength: f32, now: u64, life: u64) -> SukunaBit {
    SukunaBit { name, at, half, colour, strength, axis: [0.0; 3], roll: 0.0, born: now, life, solid: false, grow: 1.0, drift: [0.0; 3] }
}

impl SukunaBit {
    fn with_grow(self, grow: f32) -> Self {
        Self { grow, ..self }
    }
}

/// The same lying on the ground.
fn sflat(name: &'static str, at: [f32; 3], half: f32, colour: [f32; 3], strength: f32, now: u64, life: u64, solid: bool) -> SukunaBit {
    SukunaBit { axis: [0.0, 0.0, 1.0], solid, ..sbit(name, at, half, colour, strength, now, life) }
}

/// The whole picture veiled for a pass (the mod's one-frame screens: black, white, red): a soft disc a metre before
/// the view, far wider than it. `solid`: it hides (black when the colour is none); else it adds its colour.
fn sukuna_veil(bits: &mut Vec<SukunaBit>, colour: [f32; 3], strength: f32, solid: bool, now: u64) {
    let Some(((x, y, z), (dx, dy, dz))) = shown_view() else { return };
    let at = add3([x, y, z], norm3([dx, dy, dz]), 1.0);
    bits.push(SukunaBit { solid, ..sbit("sphere", at, 9.0, colour, strength, now, 70) });
}

#[derive(Clone, Copy)]
struct SukunaBit {
    name: &'static str,
    at: [f32; 3],
    half: f32,
    colour: [f32; 3],
    strength: f32,
    axis: [f32; 3],
    roll: f32,
    born: u64,
    life: u64,
    solid: bool,
    /// How much it grows over its life (1: none).
    grow: f32,
    /// Metres a second it moves.
    drift: [f32; 3],
}

static SUKUNA: std::sync::Mutex<Option<Sukuna>> = std::sync::Mutex::new(None);
/// Metres SUKUNA is drawn over where the title's ped stands (f32 bits; 0: none): on the shrine's floor in MALEVOLENT
/// SHRINE (the player, 11/12: on the ground, the skulls before him hid him), the ped kept on the ground so that
/// nothing is left in the air after.
static SUKUNA_DRAW_LIFT: AtomicU32 = AtomicU32::new(0);
/// The ultimate SUKUNA's OPEN (FUGA) and DISMANTLE (CURSED CLASH): SUKUNA (CURSED CLASH MOD)'s movements, read from his folder.
const CC_FUGA: &str = "gk_sukunatest_fuga";
const CC_DISMANTLE: &str = "gk_sukunatest_dismantle";
/// What his game's effects are held under while they fly (one key each, clear of the fights').
const CC_CARD: u64 = 1 << 48;

/// Where a joint of the clip drawn now stands, a clip of Cursed Clash's played planted at `at` facing `front` (as
/// `clips::place` sets it).
fn cc_joint(name: &str, at: [f32; 3], front: [f32; 3], now: u64) -> Option<[f32; 3]> {
    let j = larp_modmenu::scene::JOINTS.iter().position(|x| x.0 == name)?;
    let d = larp_modmenu::clips::drawn(now)?;
    let (p, o) = (d.pose[j], d.pose[0]);
    let (x, y) = (p[0] - o[0], p[1] - o[1]);
    Some([at[0] + front[1] * x + front[0] * y, at[1] - front[0] * x + front[1] * y, at[2] + p[2]])
}
/// LAUGH runs (its clip's hips and legs held, see the scene).
static SUKUNA_LAUGHING: AtomicBool = AtomicBool::new(false);
/// Until when (`now`) the player is let go each pass after a domain closed.
static SUKUNA_FREE_UNTIL: AtomicU64 = AtomicU64::new(0);
/// When the player is set down again where he stands after a domain (0: done).
static SUKUNA_FREE_PLACE: AtomicU64 = AtomicU64::new(0);

/// The player set down again where he stands, as a teleport does (the player, 11/12, log: let go, tasks cleared, yet
/// unmoved for 90 s after MALEVOLENT SHRINE, through SHRINE OPEN and two laughs, until his TELEPORT freed him at once).
/// 0.9 m under the root (the title puts the root about 1 m over the z given): a 10 cm drop, no ground read.
fn sukuna_set_down(c0: u64, c1: u64, why: &str) {
    if gojo_mover(c0, c1) != (c0, c1) {
        return;
    }
    let Some(p) = position_of(c0, c1) else { return };
    native(N_FREEZE_POSITION, &[c0, c1, 0]);
    gojo_place(c0, c1, [p[0], p[1], p[2] - 0.9]);
    tracing::info!(why, at = ?p, "mod menu: SUKUNA, the player set down again after the domain");
}
/// Cars blown by the domain running (reset when one is cast).
static SUKUNA_CARS_BLOWN: AtomicU32 = AtomicU32::new(0);
/// How long MALEVOLENT SHRINE's opening film (the sheet's mv1, mv2, ..., 12 a second) runs after the ms pictures.
const SHRINE_FILM_MS: u64 = 5_670;

/// The film's frames found in the sheet (mv1 up to the first missing), named once.
fn shrine_film() -> &'static [&'static str] {
    static NAMES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let sheet = larp_modmenu::sprites::sheet();
        (1..400)
            .map(|i| format!("mv{i}"))
            .take_while(|n| sheet.as_ref().and_then(|s| s.index(n)).is_some())
            .map(|n| &*Box::leak(n.into_boxed_str()))
            .collect()
    })
}
/// SUKUNA's sprites for the scene, replaced each pass while a technique runs.
static SUKUNA_ORBS: std::sync::Mutex<Vec<[f32; larp_modmenu::scene::ORB_FLOATS]>> = std::sync::Mutex::new(Vec::new());
/// SUKUNA's rigid models for the scene (the shrine, its skulls, the dome), set by the domain's step.
static SUKUNA_PROPS: std::sync::Mutex<Vec<larp_modmenu::props::Placed>> = std::sync::Mutex::new(Vec::new());
/// The bodies to cut once they are down: (handle, when).
static SUKUNA_CUTS: std::sync::Mutex<Vec<((u64, u64), u64)>> = std::sync::Mutex::new(Vec::new());

fn sukuna_active() -> bool {
    SUKUNA.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        || MAHORAGA_PED.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        || SUKUNA_WHEEL.load(Ordering::Relaxed) != 0
        || waypoint_clock().saturating_sub(SUKUNA_WHEEL_BURST.load(Ordering::Relaxed)) < 900
        || !SUKUNA_CUTS.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

/// Mahoraga (11/12): the mod summons a character with SUKUNA's animations and another model, fighting beside the
/// player. Here it is a puppet of ours: no character of the title under it, its joints from the mod's clips, drawn
/// with its own model ([`larp_modmenu::props::MAHORAGA`]); it runs at whoever stands near the player and strikes.
struct Mahoraga {
    /// Its feet on the ground, the level way it faces.
    at: [f32; 3],
    front: [f32; 2],
    born: u64,
    last: u64,
    /// When it was sent away (ms; 0: not yet).
    gone: u64,
    /// The clip it plays and since when; an attack's is played once, its blow given half way.
    clip: &'static str,
    since: u64,
    attack: bool,
    struck: bool,
    blows: u32,
    bits: Vec<SukunaBit>,
}

static MAHORAGA: std::sync::Mutex<Option<Mahoraga>> = std::sync::Mutex::new(None);
static MAHORAGA_ORBS: std::sync::Mutex<Vec<[f32; larp_modmenu::scene::ORB_FLOATS]>> = std::sync::Mutex::new(Vec::new());
static SUKUNA_PUPPETS: std::sync::Mutex<Vec<(u32, [[f32; 3]; larp_modmenu::scene::JOINTS.len()])>> = std::sync::Mutex::new(Vec::new());
/// The wheel over the player's head: since when (ms; 0: off), and where it is drawn.
static SUKUNA_WHEEL: AtomicU64 = AtomicU64::new(0);
static SUKUNA_WHEEL_PROP: std::sync::Mutex<Option<larp_modmenu::props::Placed>> = std::sync::Mutex::new(None);
/// Mahoraga's size against the clips' (SUKUNA's) skeleton.
const MAHORAGA_SCALE: f32 = 1.3;
const MAHORAGA_RISE_MS: u64 = 2_000;

/// SUKUNA's props for the scene: the domain's, and the wheel.
fn sukuna_props_now(skeletons: &[larp_modmenu::clips::Skeleton]) -> Vec<larp_modmenu::props::Placed> {
    let mut props = SUKUNA_PROPS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(mut wheel) = *SUKUNA_WHEEL_PROP.lock().unwrap_or_else(|e| e.into_inner()) {
        // Over the head as it is drawn this frame (set from the body's place it lagged a frame behind and shook: the
        // player, 11/12): the skeleton whose pelvis is nearest to where the step put it.
        let at = [wheel.1[0][3], wheel.1[1][3], wheel.1[2][3]];
        let head = skeletons
            .iter()
            .filter(|s| s[0].iter().chain(s[3].iter()).all(|v| v.is_finite()))
            .map(|s| (len3(sub3([s[0][0], s[0][1], at[2] - 0.98], [at[0], at[1], at[2] - 0.98])), s[3]))
            .filter(|x| x.0 < 3.0)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, head)) = head {
            (wheel.1[0][3], wheel.1[1][3], wheel.1[2][3]) = (head[0], head[1], head[2] + 0.36);
        }
        props.push(wheel);
    }
    props
}

/// How far the drawing is to go down (or up) for its clip's first pose to stand on the ground under him, smoothed from pass
/// to pass; 0 when he is off it.
fn sukuna_feet_fix(skeleton: &[[f32; 3]], at: Option<[f32; 3]>) -> f32 {
    static FIX: AtomicU32 = AtomicU32::new(0);
    static FEET: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
    let feet = FEET.get_or_init(|| larp_modmenu::scene::JOINTS.iter().enumerate().filter(|(_, j)| j.0.contains("Foot") || j.0.contains("Toe")).map(|(i, _)| i).collect());
    let first = larp_modmenu::clips::HIS.name().and_then(|n| larp_modmenu::clips::clip(&n)).map(|c| c.at(0.0));
    let wanted = match (at, first) {
        (Some(p), Some(first)) if !feet.is_empty() => {
            let low = feet.iter().map(|&j| first[j][2]).fold(f32::INFINITY, f32::min);
            ground_below(p[0], p[1], p[2] + 0.3).map(|g| g - (skeleton[0][2] + low)).filter(|w| w.abs() < 0.25)
        }
        _ => None,
    };
    let was = f32::from_bits(FIX.load(Ordering::Relaxed));
    let now = was + (wanted.unwrap_or(0.0) - was) * 0.35;
    FIX.store(now.to_bits(), Ordering::Relaxed);
    now
}

/// What a technique left lit once it lets him go (the player, 20/12: "j'ai un temps d'attente et des fois c'est 5-10
/// secondes": each waited for the last of its sprites, FUGA its fire's 8 s, a cut its blots' 2.6 s): its sprites, and FUGA's
/// fire where it fell, until when. The next technique comes at once; these go out by themselves.
struct SukunaLeft {
    bits: Vec<SukunaBit>,
    fire: Option<([f32; 3], u64)>,
}

static SUKUNA_LEFT: std::sync::Mutex<SukunaLeft> = std::sync::Mutex::new(SukunaLeft { bits: Vec::new(), fire: None });

/// The most of them drawn.
const SUKUNA_LEFT_MOST: usize = 96;

/// A technique's sprites, and its fire, left to go out.
fn sukuna_leave(bits: Vec<SukunaBit>, fire: Option<([f32; 3], u64)>) {
    let mut left = SUKUNA_LEFT.lock().unwrap_or_else(|e| e.into_inner());
    left.bits.extend(bits);
    let over = left.bits.len().saturating_sub(4 * SUKUNA_LEFT_MOST);
    left.bits.drain(..over);
    if fire.is_some() {
        left.fire = fire;
    }
}

/// What is left lit, a pass on: FUGA's fire spreads till its time, as it did under the technique.
fn sukuna_left_orbs(now: u64) -> Vec<[f32; larp_modmenu::scene::ORB_FLOATS]> {
    let mut left = SUKUNA_LEFT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, until)) = left.fire {
        if now < until {
            for _ in 0..2 {
                let a = sukuna_random() * 6.28;
                let r = sukuna_random() * 9.0;
                let p = [at[0] + a.cos() * r, at[1] + a.sin() * r, at[2] + 0.8];
                let name = ["fuga_bblaze1", "fuga_bblaze2", "fuga_bblaze3", "fuga_bblaze4", "blaze1", "blaze2", "blaze3", "blaze4"][(sukuna_random() * 8.0) as usize % 8];
                left.bits.push(SukunaBit { name, at: p, half: 2.2 + sukuna_random() * 2.0, colour: [1.0, 0.7, 0.3], strength: 4.0, axis: [0.0; 3], roll: 0.0, born: now, life: 500, solid: false, grow: 1.5, drift: [0.0, 0.0, 3.0] });
            }
            gojo_light(add3(at, [0.0, 0.0, 1.0], 2.0), (255, 170, 50), 22.0, 12.0);
        } else {
            left.fire = None;
        }
    }
    if left.bits.is_empty() {
        return Vec::new();
    }
    sukuna_bits_orbs(&mut left.bits, now, SUKUNA_LEFT_MOST)
}

/// The sprites alive among `bits` as the scene's, the dead dropped.
fn sukuna_bits_orbs(bits: &mut Vec<SukunaBit>, now: u64, most: usize) -> Vec<[f32; larp_modmenu::scene::ORB_FLOATS]> {
    bits.retain(|b| now < b.born + b.life);
    bits.iter()
        .filter(|b| now >= b.born)
        .filter_map(|b| {
            let k = (now - b.born) as f32 / b.life as f32;
            let at = add3(b.at, b.drift, (now - b.born) as f32 / 1000.0);
            larp_modmenu::sprites::orb(b.name, at, b.half * (1.0 + (b.grow - 1.0) * k), b.colour, b.strength * (2.0 - 2.0 * k).min(1.0).min(0.25 + k * 4.5), b.axis, b.roll, b.solid)
        })
        .take(most)
        .collect()
}

/// The wheel (the mod's key I): over the player's head, spinning; while it turns the player takes no damage (the mod
/// refills its health every frame).
static SUKUNA_WHEEL_BURST: AtomicU64 = AtomicU64::new(0);
/// MALEVOLENT SHRINE's victims, held in rows before him.
static SUKUNA_LINEUP: std::sync::Mutex<Vec<(u64, u64)>> = std::sync::Mutex::new(Vec::new());
/// The wheel's last turn (ms) and its turns since it was put on (4: adapted).
static SUKUNA_WHEEL_TURN: AtomicU64 = AtomicU64::new(0);
static SUKUNA_ADAPTED: AtomicU32 = AtomicU32::new(0);

/// The World Cutting Slash (the wheel turned four times, then DISMANTLE): one cut 90 m long, upright, from him along the
/// view; everyone and every car within 3 m of it cut, blasts along it. The adaptation is spent.
fn sukuna_world_cut(c0: u64, c1: u64, now: u64) {
    let (Some(p), Some((_, d))) = (position_of(c0, c1), shown_view()) else { return };
    let f = norm3([d.0, d.1, 0.0]);
    SUKUNA_ADAPTED.store(0, Ordering::Relaxed);
    larp_modmenu::clips::play("kai_1", now, 0.8, false);
    sukuna_sound("kai");
    sukuna_sound_on("slashes_e", &SUKUNA_VOICE_NOW);
    larp_modmenu::set_status("WORLD CUTTING SLASH");
    let mut bits = MAHORAGA_BITS.lock().unwrap_or_else(|e| e.into_inner());
    for i in 0..9 {
        let at = add3(add3(p, f, 5.0 + i as f32 * 10.0), [0.0, 0.0, 1.0], 3.0);
        let roll = (f[1]).atan2(f[0]);
        bits.push(SukunaBit { roll, ..sbit("kai_fx1", at, 7.0, [1.0; 3], 6.0, now + i as u64 * 25, 900) });
        bits.push(SukunaBit { roll, solid: true, ..sbit("hachi_fx2", at, 6.5, [0.0; 3], 3.0, now + i as u64 * 25, 1_100) });
        if i % 2 == 1 {
            gojo_boom_shaking(add3(p, f, 5.0 + i as f32 * 10.0), true, 0.15);
        }
    }
    drop(bits);
    for (h, q, vehicle) in gojo_targets(c0, c1, add3(p, f, 45.0), 50.0, 96) {
        let rel = sub3(q, p);
        let along = rel[0] * f[0] + rel[1] * f[1];
        let off = (rel[0] * f[1] - rel[1] * f[0]).abs();
        if !(0.0..=92.0).contains(&along) || off > 3.0 {
            continue;
        }
        if vehicle {
            gojo_boom_shaking(q, true, 0.1);
            gojo_throw(h.0, h.1, [f[1] * 9.0, -f[0] * 9.0, 10.0]);
        } else {
            sukuna_slash_kill(h, c0, c1, [f[1] * 4.0, -f[0] * 4.0, 3.0], now);
        }
    }
    for (v, q) in sukuna_vehicles(c0, c1, add3(p, f, 45.0), 50.0) {
        let rel = sub3(q, p);
        let along = rel[0] * f[0] + rel[1] * f[1];
        if (0.0..=92.0).contains(&along) && (rel[0] * f[1] - rel[1] * f[0]).abs() <= 3.0 {
            gojo_boom_shaking(q, true, 0.1);
            gojo_throw(v.0, v.1, [f[1] * 9.0, -f[0] * 9.0, 10.0]);
        }
    }
    tracing::info!("mod menu: SUKUNA, World Cutting Slash");
}
static SUKUNA_WHEEL_ORBS: std::sync::Mutex<Vec<[f32; larp_modmenu::scene::ORB_FLOATS]>> = std::sync::Mutex::new(Vec::new());

fn sukuna_wheel_step(asked: bool, c0: u64, c1: u64, now: u64) {
    let mut since = SUKUNA_WHEEL.load(Ordering::Relaxed);
    if asked {
        since = if since == 0 { now } else { 0 };
        SUKUNA_WHEEL.store(since, Ordering::Relaxed);
        sukuna_sound("ulti2");
        // The video: put on or taken off in 0.75 s of yellow smoke and flame spread level over the head.
        SUKUNA_WHEEL_BURST.store(now, Ordering::Relaxed);
        tracing::info!(on = since != 0, "mod menu: SUKUNA, the wheel");
    }
    let place = match (since, position_of(c0, c1)) {
        (0, _) | (_, None) => None,
        (_, Some(p)) => {
            let age = now - since;
            // Kept whole: the protection is taken each second and given back a second after the wheel goes.
            *GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()) = Some((now + 1_000, true, false));
            if age % 1_000 < 40 || age < 40 {
                native(N_INVINCIBLE, &[c0, c1, 1]);
            }
            // 1.6 heads wide, just over the hair, turning slowly.
            let grown = (age as f32 / 170.0).min(1.0) * 0.4;
            Some(larp_modmenu::props::placed(larp_modmenu::props::WHEEL, [p[0], p[1], p[2] + 0.98], -((now % 6_000) as f32) * 0.06, grown))
        }
    };
    // The wheel adapts, as in the anime: each blow taken turns it a notch (a clack, a flash; whoever struck becomes the
    // guards' and Mahoraga's foe); after four turns he has adapted and his next DISMANTLE is the World Cutting Slash
    // (how SUKUNA cut GOJO through his Infinity once the wheel had turned).
    if since != 0 {
        let attacker = native(N_LAST_DAMAGER, &[c0, c1]).map_or((0, 0), |r| (r[0], r[1]));
        if attacker.0 | attacker.1 != 0 {
            native(N_CLEAR_DAMAGER, &[c0, c1]);
            {
                let mut hostiles = HOSTILES.lock().unwrap_or_else(|e| e.into_inner());
                if attacker != (c0, c1) && !hostiles.iter().any(|x| x.0 == attacker) {
                    hostiles.push((attacker, 0));
                }
            }
            if now.saturating_sub(SUKUNA_WHEEL_TURN.load(Ordering::Relaxed)) > 1_200 {
                SUKUNA_WHEEL_TURN.store(now, Ordering::Relaxed);
                let turns = (SUKUNA_ADAPTED.load(Ordering::Relaxed) + 1).min(4);
                SUKUNA_ADAPTED.store(turns, Ordering::Relaxed);
                SUKUNA_WHEEL_BURST.store(now, Ordering::Relaxed);
                sukuna_sound_on("tp", &SUKUNA_VOICE_NOW);
                larp_modmenu::set_status(if turns >= 4 { "ADAPTED : WORLD CUTTING SLASH (DISMANTLE)" } else { ["ADAPTATION 1/4", "ADAPTATION 2/4", "ADAPTATION 3/4"][turns as usize - 1] });
                tracing::info!(turns, "mod menu: SUKUNA, the wheel turns");
            }
        }
    } else {
        SUKUNA_ADAPTED.store(0, Ordering::Relaxed);
    }
    // A notch: the wheel turns 45 degrees in 300 ms.
    let turned = now.saturating_sub(SUKUNA_WHEEL_TURN.load(Ordering::Relaxed));
    let notch = SUKUNA_ADAPTED.load(Ordering::Relaxed) as f32 * 45.0 - if turned < 300 { 45.0 * (1.0 - turned as f32 / 300.0) } else { 0.0 };
    let place = place.map(|mut w| {
        let a = (notch - ((now % 6_000) as f32) * 0.06).to_radians();
        let k = (w.1[0][0].powi(2) + w.1[1][0].powi(2) + w.1[2][0].powi(2)).sqrt();
        let (c, s) = (a.cos() * k, a.sin() * k);
        w.1[0][0] = c;
        w.1[0][1] = -s;
        w.1[1][0] = s;
        w.1[1][1] = c;
        w
    });
    *SUKUNA_WHEEL_PROP.lock().unwrap_or_else(|e| e.into_inner()) = place;
    let burst = now.saturating_sub(SUKUNA_WHEEL_BURST.load(Ordering::Relaxed));
    let mut orbs = Vec::new();
    if let (true, Some(p)) = (burst < 750, position_of(c0, c1)) {
        let k = burst as f32 / 750.0;
        let over = [p[0], p[1], p[2] + 1.0];
        let strength = 3.0 * (2.0 - 2.0 * k).min(1.0);
        orbs.extend(larp_modmenu::sprites::orb("mahora", over, 0.6 + 2.2 * k, [1.0, 0.85, 0.3], strength, [0.0, 0.0, 1.0], k * 2.0, false));
        orbs.extend(larp_modmenu::sprites::orb("aurea", over, 0.5 + 1.2 * k, [1.0, 0.85, 0.3], strength, [0.0; 3], 0.0, false));
    }
    *SUKUNA_WHEEL_ORBS.lock().unwrap_or_else(|e| e.into_inner()) = orbs;
}

/// Mahoraga summoned or sent away (`asked`), then stepped: it rises 12 m ahead, runs at the nearest of those near the
/// player, strikes (a blow that throws, every fourth a stomp that throws all within 6 m), comes back beside him.
static MAHORAGA_BITS: std::sync::Mutex<Vec<SukunaBit>> = std::sync::Mutex::new(Vec::new());

/// Mahoraga's own fight (the player, 11/12: it stood behind him while the police shot at him; a guard only learns of
/// an attacker when the player is hurt, and SUKUNA is kept whole). Every 600 ms: the police, the guards' hostiles and
/// those the player hurt, within 40 m of him; the nearest to Mahoraga is struck when within 4.5 m (thrown, every
/// fourth blow a stomp that throws all within 7 m), else Mahoraga is sent at it (TASK_COMBAT_PED).
fn mahoraga_fight(h: (u64, u64), c0: u64, c1: u64, now: u64) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    static PASS: AtomicU64 = AtomicU64::new(0);
    static BLOWS: AtomicU32 = AtomicU32::new(0);
    static SENT: AtomicU64 = AtomicU64::new(0);
    static NEXT: AtomicU64 = AtomicU64::new(0);
    static HIT_AT: AtomicU64 = AtomicU64::new(0);
    static TARGET: std::sync::Mutex<Option<(u64, u64)>> = std::sync::Mutex::new(None);
    let dt = now.saturating_sub(PASS.swap(now, Ordering::Relaxed)).min(100) as f32 / 1000.0;
    let (Some(player), Some(at)) = (position_of(c0, c1), position_of(h.0, h.1)) else { return };
    let mut target = TARGET.lock().unwrap_or_else(|e| e.into_inner());
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) >= 500 {
        LAST.store(now, Ordering::Relaxed);
        // Bare hands always (the player, 11/12: it took a gun off the ground and shot the police from where it stood).
        if native(N_ARMED, &[h.0, h.1, 7]).is_some_and(|r| r[0] & 0xFF != 0) {
            let unarmed = native(N_UNARMED_WEAPON, &[h.0, h.1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
            if unarmed != 0 {
                native(N_EQUIP, &[h.0, h.1, unarmed, 1, 0, 0, 0, 0]);
                tracing::info!("mod menu: SUKUNA, Mahoraga's weapon put away");
            }
        }
        let hostiles: Vec<(u64, u64)> = HOSTILES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|x| x.0).collect();
        *target = gojo_targets(c0, c1, player, 40.0, 48)
            .into_iter()
            .filter(|x| !x.2 && x.0 != h)
            .filter(|x| {
                hostiles.contains(&x.0)
                    || native(N_GET_RELATIONSHIP, &[x.0.0, x.0.1]).is_some_and(|r| r[0] & 0xFFFF_FFFF == u64::from(COP_GROUP_HASH))
                    || native(N_DAMAGED_BY, &[x.0.0, x.0.1, c0, c1, 1, 1]).is_some_and(|r| r[0] & 0xFF != 0)
                // No GET_CURRENT_TARGET_FOR_PED here: asked of every character around (animals, passers-by), it
                // crashed the game at Mahoraga's first look (11/12). Who shoots the player is already in HOSTILES
                // (the guards' last-damager reading).
            })
            .filter(|x| native(N_DEAD, &[x.0.0, x.0.1]).is_some_and(|r| r[0] & 0xFF == 0))
            .min_by(|a, b| len3(sub3(a.1, at)).total_cmp(&len3(sub3(b.1, at))))
            .map(|x| x.0);
    }
    static SAID: AtomicU64 = AtomicU64::new(0);
    let said = target.map_or(0, |t| t.1);
    if SAID.swap(said, Ordering::Relaxed) != said {
        tracing::info!(prey = format!("{said:#x}"), "mod menu: SUKUNA, Mahoraga's prey");
    }
    let Some(prey) = *target else { return };
    let Some(p) = position_of(prey.0, prey.1) else {
        *target = None;
        return;
    };
    drop(target);
    let to = [p[0] - at[0], p[1] - at[1], 0.0];
    let far = (to[0] * to[0] + to[1] * to[1]).sqrt();
    // Where it is, every 5 s (whether it moves: the player, 11/12, saw it stand still).
    static SEEN: AtomicU64 = AtomicU64::new(0);
    if now / 5_000 != SEEN.swap(now / 5_000, Ordering::Relaxed) {
        let armed = native(N_ARMED, &[h.0, h.1, 7]).is_some_and(|r| r[0] & 0xFF != 0);
        tracing::info!(at = ?at, far, armed, "mod menu: SUKUNA, Mahoraga");
    }
    let dir = norm3(to);
    // Faces its prey.
    native(N_SET_HEADING, &[h.0, h.1, (-dir[0]).atan2(dir[1]).to_degrees().to_bits() as u64]);
    let striking = HIT_AT.load(Ordering::Relaxed) != 0 || now < NEXT.load(Ordering::Relaxed);
    let _ = dt;
    if far > 2.0 && !striking {
        // It runs there on its own legs (no more sliding: the player, 11/12, saw it teleport), told again every two
        // seconds or when the prey changes, and runs faster than a man.
        let key = prey.0 ^ prey.1.rotate_left(17) ^ (now / 2_000);
        if SENT.swap(key, Ordering::Relaxed) != key {
            // Offensive (3: it closes in), not the guards' standing (0), which kept it where it was (the player, 11/12).
            native(N_COMBAT_MOVEMENT, &[h.0, h.1, 3]);
            native(N_COMBAT_PED, &[h.0, h.1, prey.0, prey.1, 0, 16]);
        }
        native(N_MOVE_RATE, &[h.0, h.1, 1.5f32.to_bits() as u64]);
    }
    // A blow when at arm's length: SUKUNA's chain (the mod's Mahoraga plays his animations), the blow landing a third
    // of the way in; every third a ground slam.
    if far <= 2.0 && !striking {
        let blow = BLOWS.fetch_add(1, Ordering::Relaxed);
        let (name, speed) = [("atk_1", 1.6f32), ("atk_2", 1.6), ("skn_ground", 1.1)][(blow % 3) as usize];
        let length = larp_modmenu::clips::clip(name).map_or(600, |c| c.length());
        let lasts = (length as f32 / speed) as u64;
        *MAHORAGA_CLIP.lock().unwrap_or_else(|e| e.into_inner()) = Some((name, now, speed, [dir[0], dir[1]]));
        HIT_AT.store(now + lasts / 3, Ordering::Relaxed);
        NEXT.store(now + lasts.max(250), Ordering::Relaxed);
        sukuna_sound_on(["atk_1", "atk_2", "groundsmash"][(blow % 3) as usize], &SUKUNA_VOICE_NOW);
    }
    let hit = HIT_AT.load(Ordering::Relaxed);
    if hit == 0 || now < hit {
        return;
    }
    HIT_AT.store(0, Ordering::Relaxed);
    let slam = MAHORAGA_CLIP.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|c| c.0 == "skn_ground");
    let mut bits = MAHORAGA_BITS.lock().unwrap_or_else(|e| e.into_inner());
    if slam {
        // Everyone and every car within 10 m thrown, the ground cracked.
        for (v, q, vehicle) in gojo_targets(c0, c1, at, 10.0, 24) {
            let out = norm3([q[0] - at[0], q[1] - at[1], 0.0]);
            if vehicle {
                gojo_boom_shaking(q, true, 0.05);
                gojo_throw(v.0, v.1, add3([0.0, 0.0, 10.0], out, 10.0));
            } else if v != h {
                gojo_kill_throw(v, c0, c1, Some(add3([0.0, 0.0, 11.0], out, 16.0)));
            }
        }
        bits.push(SukunaBit { grow: 6.0, ..sflat("shockwave10", [at[0], at[1], at[2] - 0.8], 1.8, [1.0; 3], 3.0, now, 450, false) });
        bits.push(SukunaBit { roll: sukuna_random() * 6.28, ..sflat("g_crack_fx", [at[0], at[1], at[2] - 0.9], 5.0, [1.0; 3], 1.0, now, 3_000, true) });
        sukuna_sound_on("g_stomp", &SUKUNA_VOICE_NOW);
    } else {
        // The one struck and those behind it within 3 m thrown far.
        for (v, q, vehicle) in gojo_targets(c0, c1, p, 3.0, 6) {
            if !vehicle && v != h {
                let out = norm3([q[0] - at[0], q[1] - at[1], 0.0]);
                gojo_kill_throw(v, c0, c1, Some(add3([0.0, 0.0, 7.0], out, 30.0)));
            }
        }
        bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.8, ..sbit("imp_fx10", [p[0], p[1], p[2] + 0.3], 1.8, [1.0; 3], 4.0, now, 160) });
        bits.push(SukunaBit { grow: 2.0, ..sbit("sp_hit", [p[0], p[1], p[2] + 0.3], 1.6, [1.0; 3], 4.0, now, 200) });
        sukuna_sound_on(["Hit_02", "Hit_04", "HIt_05"][(BLOWS.load(Ordering::Relaxed) % 3) as usize], &SUKUNA_VOICE_NOW);
    }
}

/// The clip Mahoraga plays over the guard's own movement: name, since, speed, facing (level).
static MAHORAGA_CLIP: std::sync::Mutex<Option<(&'static str, u64, f32, [f32; 2])>> = std::sync::Mutex::new(None);

static MAHORAGA_NEXT: AtomicBool = AtomicBool::new(false);
/// Mahoraga's guard's handle (its second word; 0: none), read by the guards' leash without a lock.
static MAHORAGA_G1: AtomicU64 = AtomicU64::new(0);
static MAHORAGA_PED: std::sync::Mutex<Option<(u64, u64)>> = std::sync::Mutex::new(None);

/// Mahoraga summoned or sent away (the player, 11/12: "tu donnes le meme comportement des bodyguards", his BETTER
/// BODYGUARD): a bodyguard of the title's is made as the menu makes them (the player's own model, bare hands, the
/// guards' set-up and orders: it follows, defends him, fights who attacks him), kept unseen, and Mahoraga's model is
/// drawn on its joints at 1.3 times its size. The same key removes it.
fn mahoraga_step(asked: bool, c0: u64, c1: u64, now: u64) {
    let mut ped = MAHORAGA_PED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = *ped {
        // Gone by another way (the menu's SEND AWAY, Reset All): forgotten.
        if !GUARDS.lock().unwrap_or_else(|e| e.into_inner()).contains(&h) || position_of(h.0, h.1).is_none() {
            *ped = None;
        } else {
            if now / 2_000 != (now.saturating_sub(40)) / 2_000 {
                native(N_VISIBLE, &[h.0, h.1, 0]);
            }
            mahoraga_fight(h, c0, c1, now);
        }
    }
    MAHORAGA_G1.store(ped.map_or(0, |h| h.1), Ordering::Relaxed);
    let mut bits = MAHORAGA_BITS.lock().unwrap_or_else(|e| e.into_inner());
    *MAHORAGA_ORBS.lock().unwrap_or_else(|e| e.into_inner()) = sukuna_bits_orbs(&mut bits, now, 24);
    drop(bits);
    if !asked {
        return;
    }
    match *ped {
        Some(h) => {
            #[repr(C, align(16))]
            struct Handle([u64; 2]);
            let mut handle = Handle([h.0, h.1]);
            native(N_MISSION_ENTITY, &[h.0, h.1, 1, 1]);
            native(N_DELETE, &[handle.0.as_mut_ptr() as u64]);
            let mut guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner());
            guards.retain(|g| *g != h);
            GUARD_COUNT.store(guards.len() as u32, Ordering::Relaxed);
            *ped = None;
            sukuna_sound("tp");
            tracing::info!("mod menu: SUKUNA, Mahoraga sent away");
        }
        None if !MAHORAGA_NEXT.load(Ordering::Relaxed) => {
            let model = native(N_ENTITY_MODEL, &[c0, c1]).map_or(0, |r| r[0]);
            let found = larp_modmenu::props::path(larp_modmenu::props::MAHORAGA).is_some();
            tracing::info!(model = format_args!("{model:#x}"), found, "mod menu: SUKUNA, Mahoraga asked for (a bodyguard)");
            if model != 0 {
                MAHORAGA_NEXT.store(true, Ordering::Relaxed);
                NATIVE_BODYGUARD.store(model, Ordering::Relaxed);
                sukuna_sound("groundsmash");
                larp_modmenu::set_status(if found { "MAHORAGA" } else { "SUKUNA : MAHORAGA'S MODEL NOT FOUND" });
            }
        }
        None => {}
    }
}

/// The first Mahoraga (a puppet walked by us on the mod's clips), kept for reference.
#[allow(dead_code, reason = "replaced by a bodyguard of the title's, 11/12")]
fn mahoraga_step_puppet(asked: bool, c0: u64, c1: u64, now: u64) {
    use larp_modmenu::clips::clip;
    let mut slot = MAHORAGA.lock().unwrap_or_else(|e| e.into_inner());
    let Some(player) = position_of(c0, c1) else { return };
    if asked {
        match slot.as_mut() {
            Some(m) if m.gone == 0 => m.gone = now,
            Some(_) => {}
            None => {
                let front = shown_view().map_or([0.0, 1.0, 0.0], |(_, (x, y, _))| norm3([x, y, 0.0]));
                let ahead = add3(player, front, 12.0);
                let at = [ahead[0], ahead[1], ground_below(ahead[0], ahead[1], ahead[2] + 3.0).unwrap_or(player[2] - 1.0)];
                sukuna_sound("groundsmash");
                tracing::info!(?at, model = larp_modmenu::props::path(larp_modmenu::props::MAHORAGA).is_some(), "mod menu: SUKUNA, Mahoraga summoned");
                if larp_modmenu::props::path(larp_modmenu::props::MAHORAGA).is_none() {
                    larp_modmenu::set_status("SUKUNA : MAHORAGA'S MODEL NOT FOUND");
                }
                *slot = Some(Mahoraga { at, front: [-front[0], -front[1]], born: now, last: now, gone: 0, clip: "sukuna_idle", since: now, attack: false, struck: false, blows: 0, bits: Vec::new() });
            }
        }
    }
    let Some(m) = slot.as_mut() else {
        SUKUNA_PUPPETS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        MAHORAGA_ORBS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        return;
    };
    let age = now.saturating_sub(m.born);
    let dt = now.saturating_sub(m.last).min(100) as f32 / 1000.0;
    m.last = now;
    let aura = |m: &mut Mahoraga, wide: f32| {
        let a = sukuna_random() * 6.28;
        let p = [m.at[0] + a.cos() * wide, m.at[1] + a.sin() * wide, m.at[2] + 0.6 + sukuna_random()];
        m.bits.push(SukunaBit { name: "aurea", at: p, half: 1.4, colour: [1.0; 3], strength: 2.5, axis: [0.0; 3], roll: a, born: now, life: 380, solid: false, grow: 1.6, drift: [0.0, 0.0, 2.0] });
    };
    // Under the ground while it rises, and again when it goes.
    let mut sunk = (1.0 - age as f32 / MAHORAGA_RISE_MS as f32).max(0.0) * 3.4;
    if age < MAHORAGA_RISE_MS && now / 80 != now.saturating_sub((dt * 1000.0) as u64 + 1) / 80 {
        aura(m, 1.2);
    }
    if m.gone != 0 {
        let k = (now - m.gone) as f32 / 1_200.0;
        if k >= 1.0 {
            *slot = None;
            SUKUNA_PUPPETS.lock().unwrap_or_else(|e| e.into_inner()).clear();
            MAHORAGA_ORBS.lock().unwrap_or_else(|e| e.into_inner()).clear();
            return;
        }
        sunk = k * 3.4;
        if now / 60 != now.saturating_sub((dt * 1000.0) as u64 + 1) / 60 {
            aura(m, 1.0);
        }
    }
    let set = |m: &mut Mahoraga, name: &'static str, attack: bool| {
        if m.clip != name || attack {
            (m.clip, m.since, m.attack, m.struck) = (name, now, attack, false);
        }
    };
    let flat = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let walk = |m: &mut Mahoraga, to: [f32; 3], speed: f32| {
        let d = [to[0] - m.at[0], to[1] - m.at[1]];
        let far = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-3);
        m.front = [d[0] / far, d[1] / far];
        let step = (speed * dt).min(far);
        let (x, y) = (m.at[0] + m.front[0] * step, m.at[1] + m.front[1] * step);
        m.at = [x, y, ground_below(x, y, m.at[2] + 2.5).unwrap_or(m.at[2])];
    };
    if age >= MAHORAGA_RISE_MS && m.gone == 0 {
        if m.attack {
            let length = clip(m.clip).map_or(800, |c| c.length()).max(200);
            let t = now - m.since;
            if !m.struck && t >= length * 45 / 100 {
                m.struck = true;
                m.blows += 1;
                let front = [m.front[0], m.front[1], 0.0];
                if m.clip == "gstomp" {
                    m.bits.push(SukunaBit { name: "shockwave10", at: add3(m.at, [0.0, 0.0, 1.0], 0.15), half: 2.0, colour: [1.0; 3], strength: 3.0, axis: [0.0, 0.0, 1.0], roll: 0.0, born: now, life: 420, solid: false, grow: 5.0, drift: [0.0; 3] });
                    m.bits.push(SukunaBit { name: "g_crack_fx", at: add3(m.at, [0.0, 0.0, 1.0], 0.06), half: 4.0, colour: [1.0; 3], strength: 1.0, axis: [0.0, 0.0, 1.0], roll: sukuna_random() * 6.28, born: now, life: 3_000, solid: true, grow: 1.0, drift: [0.0; 3] });
                    for (h, p, vehicle) in gojo_targets(c0, c1, m.at, 6.0, 12) {
                        if !vehicle {
                            gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 12.0], norm3([p[0] - m.at[0], p[1] - m.at[1], 0.0]), 10.0)));
                        }
                    }
                } else {
                    let reach = add3(add3(m.at, front, 1.6), [0.0, 0.0, 1.0], 1.3);
                    for (h, p, vehicle) in gojo_targets(c0, c1, reach, 3.2, 4) {
                        if vehicle {
                            gojo_throw(h.0, h.1, add3([0.0, 0.0, 6.0], front, 25.0));
                        } else {
                            gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 7.0], front, 30.0)));
                            m.bits.push(SukunaBit { name: "sp_hit", at: [p[0], p[1], p[2] + 0.3], half: 1.8, colour: [1.0; 3], strength: 5.0, axis: [0.0; 3], roll: 0.0, born: now, life: 200, solid: false, grow: 1.8, drift: [0.0; 3] });
                        }
                    }
                }
            }
            if t >= length {
                set(m, "sukuna_idle", false);
                m.attack = false;
            }
        } else {
            // The nearest of those near the player (and not too far from Mahoraga to reach).
            // As the bodyguards (the player, 11/12: "le comportement de Lucia"): it goes at those who attacked the
            // player (the guards' own list) and at those the player has hurt, within 30 m of him; nobody else. Without
            // any it stays by him.
            let mut wanted: Vec<(u64, u64)> = HOSTILES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|h| h.0).collect();
            for (h, _, vehicle) in gojo_targets(c0, c1, player, 30.0, 24) {
                if !vehicle && !wanted.contains(&h) && native(N_DAMAGED_BY, &[h.0, h.1, c0, c1, 1, 1]).is_some_and(|r| r[0] & 0xFF != 0) {
                    wanted.push(h);
                }
            }
            let prey = wanted
                .into_iter()
                .filter(|h| native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0))
                .filter_map(|h| position_of(h.0, h.1))
                .filter(|p| flat(*p, player) < 30.0)
                .map(|p| (flat(p, m.at), p))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            match prey {
                Some((far, p)) if far > 2.4 => {
                    walk(m, p, 8.0);
                    set(m, "sukuna_sprint", false);
                }
                Some((_, p)) => {
                    let d = norm3([p[0] - m.at[0], p[1] - m.at[1], 0.0]);
                    m.front = [d[0], d[1]];
                    let name = if m.blows % 4 == 3 { "gstomp" } else { ["atk_1", "atk_2", "atk_3", "atk_4"][(m.blows % 4) as usize] };
                    set(m, name, true);
                }
                None if flat(player, m.at) > 3.5 => {
                    walk(m, player, if flat(player, m.at) > 25.0 { 14.0 } else { 6.5 });
                    set(m, "sukuna_run", false);
                }
                None => set(m, "sukuna_idle", false),
            }
            // Left too far behind (a teleport, a car): it comes up again beside him.
            if flat(player, m.at) > 90.0 {
                m.at = [player[0] + 3.0, player[1], ground_below(player[0] + 3.0, player[1], player[2] + 2.0).unwrap_or(player[2] - 1.0)];
                (m.born, m.since) = (now, now);
            }
        }
    }
    // Its joints: the clip's pose (the model's frame, about a centre a metre over the feet) at its size, facing its way.
    let pose = clip(m.clip).or_else(|| clip("sukuna_idle")).map(|c| {
        let length = c.length().max(1);
        let t = now - m.since;
        c.at(if m.attack { t.min(length) } else { t % length } as f32)
    });
    let mut puppets = Vec::new();
    if let Some(pose) = pose {
        let (front, right) = (m.front, [m.front[1], -m.front[0]]);
        let centre = [m.at[0], m.at[1], m.at[2] + MAHORAGA_SCALE - sunk];
        let mut joints = [[f32::NAN; 3]; larp_modmenu::scene::JOINTS.len()];
        for (j, p) in joints.iter_mut().zip(pose.iter()) {
            // Without the clip's own travel (it ran ahead of where it stood, then jumped back each loop).
            let q = [(p[0] - pose[0][0]) * MAHORAGA_SCALE, (p[1] - pose[0][1]) * MAHORAGA_SCALE, p[2] * MAHORAGA_SCALE];
            *j = [centre[0] + right[0] * q[0] + front[0] * q[1], centre[1] + right[1] * q[0] + front[1] * q[1], centre[2] + q[2]];
        }
        if joints.iter().flatten().all(|v| v.is_finite()) {
            puppets.push((larp_modmenu::props::MAHORAGA, joints));
        }
    }
    *SUKUNA_PUPPETS.lock().unwrap_or_else(|e| e.into_inner()) = puppets;
    *MAHORAGA_ORBS.lock().unwrap_or_else(|e| e.into_inner()) = sukuna_bits_orbs(&mut m.bits, now, 24);
}

/// A number from 0 to 1 that changes at every call.
fn sukuna_random() -> f32 {
    static SEED: AtomicU32 = AtomicU32::new(0x9E37_79B9);
    let mut x = SEED.load(Ordering::Relaxed) ^ (waypoint_clock() as u32).wrapping_mul(0x85EB_CA6B);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    SEED.store(x, Ordering::Relaxed);
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// One of SUKUNA's sounds (the San Andreas mod's own files): `<name>.mp3` or `.wav` in `LARP_SUKUNA_SOUNDS`, else in
/// `characters\sukuna\sounds` beside GOJO's sounds' folder. Played as GOJO's are (one at a time).
fn sukuna_sound(name: &str) {
    sukuna_sound_on(name, &GOJO_SOUND_NOW);
}

fn sukuna_sound_on(name: &str, channel: &'static AtomicU32) {
    static DIR: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| {
        larp_modmenu::characters::sounds("sukuna", "LARP_SUKUNA_SOUNDS")
    });
    let Some(dir) = dir else { return };
    if let Some(file) = ["mp3", "wav"].iter().map(|e| dir.join(format!("{name}.{e}"))).find(|f| f.is_file()) {
        gojo_play_on(file, channel);
    }
}

/// A character killed by a slash: put down and thrown, then cut (head, arms and legs broken off as the title breaks
/// fragments, its gore's packs) once it is down.
fn sukuna_slash_kill(h: (u64, u64), c0: u64, c1: u64, throw: [f32; 3], now: u64) {
    sukuna_burst(h, c0, c1);
    gojo_kill_throw(h, c0, c1, Some(throw));
    let mut cuts = SUKUNA_CUTS.lock().unwrap_or_else(|e| e.into_inner());
    if !cuts.iter().any(|c| c.0 == h) && cuts.len() < 64 {
        cuts.push((h, now + DOOM_MS + 120));
    }
}

/// Every vehicle within `radius`, driven or not (GOJO's `gojo_targets` only knows those somebody sits in: the player,
/// 11/12, parked cars were left whole by the shrines), never the player's own.
fn sukuna_vehicles(c0: u64, c1: u64, around: [f32; 3], radius: f32) -> Vec<((u64, u64), [f32; 3])> {
    let mine = native(N_VEHICLE_OF, &[c0, c1, 0]).map(|r| (r[0], r[1])).filter(|v| v.0 | v.1 != 0);
    entity_pool(VEHICLE_TYPE)
        .into_iter()
        .filter(|v| Some(*v) != mine)
        .filter_map(|v| position_of(v.0, v.1).map(|p| (v, p)))
        .filter(|x| len3(sub3(x.1, around)) <= radius)
        .collect()
}

/// SUKUNA's sound stopped (a combo's long sound ran on after it).
fn sukuna_sound_stop() {
    GOJO_SOUND_NOW.store(0, Ordering::Relaxed);
}

/// The title's own melee turned into the mod's combos (the player, 11/12: "quand j'appuie sur carre, c'est pas comme
/// dans la video"): with SKIN SUKUNA on and no technique running, a blow of the player's that lands on someone within
/// 2.6 m starts COMBO on it. The action's bit, or 0.
fn sukuna_melee(c0: u64, c1: u64) -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = waypoint_clock();
    if !larp_modmenu::features::sukuna_skin() || now.saturating_sub(LAST.load(Ordering::Relaxed)) < 900 {
        return 0;
    }
    if SUKUNA.lock().unwrap_or_else(|e| e.into_inner()).is_some() || !native(N_IN_MELEE, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0) {
        return 0;
    }
    let Some(p) = position_of(c0, c1) else { return 0 };
    let struck = gojo_targets(c0, c1, p, 2.6, 6).into_iter().any(|x| {
        !x.2 && native(N_DAMAGED_BY, &[x.0.0, x.0.1, c0, c1, 1, 1]).is_some_and(|r| r[0] & 0xFF != 0) && native(N_DEAD, &[x.0.0, x.0.1]).is_some_and(|r| r[0] & 0xFF == 0)
    });
    if !struck {
        return 0;
    }
    LAST.store(now, Ordering::Relaxed);
    1u64 << larp_modmenu::features::FunAction::SukunaCombo as u32
}

/// The head and the four limbs burst (the player, 11/12: "on va faire exploser la tete et les 4 autres membres"), as
/// GOJO's Domain bursts the head: the title's shotgun at point-blank range, here also three pellets into each elbow
/// and knee (silent, unseen, the player their owner). What the title shows of it is to be seen in game.
fn sukuna_burst(h: (u64, u64), c0: u64, c1: u64) {
    native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
    gojo_head_burst(h, c0, c1);
    let gun = gojo_shotgun(c0, c1);
    let Some(centre) = position_of(h.0, h.1) else { return };
    if gun == 0 {
        return;
    }
    let mut shot = 0;
    for name in ["SKEL_R_Forearm", "SKEL_L_Forearm", "SKEL_R_Calf", "SKEL_L_Calf"] {
        let Some([index, ..]) = native(N_BONE_INDEX, &[h.0, h.1, u64::from(joaat(name))]) else { continue };
        if (index as u32 as i32) < 0 {
            continue;
        }
        let Some((x, y, z)) = native(N_BONE_POSITION, &[h.0, h.1, index & 0xFFFF_FFFF]).map(vector) else { continue };
        let joint = [x, y, z];
        // From outside the body, 0.35 m off the joint, through it.
        let out = norm3([joint[0] - centre[0], joint[1] - centre[1], 0.0]);
        let out = if out.iter().all(|v| v.is_finite()) && len3(out) > 0.5 { out } else { [1.0, 0.0, 0.0] };
        for k in 0..3 {
            let lift = (k as f32 - 1.0) * 0.04;
            let from = add3(add3(joint, out, 0.35), [0.0, 0.0, 1.0], lift);
            let to = add3(add3(joint, out, -0.25), [0.0, 0.0, 1.0], -lift);
            shot += native(N_SHOOT_BULLET, &[pack(from[0], from[1]), from[2].to_bits() as u64, pack(to[0], to[1]), to[2].to_bits() as u64, 500, 1, gun, c0, c1, 0, (-1.0f32).to_bits() as u64, 0]).is_some() as u32;
        }
    }
    tracing::info!(victim = format!("{:#x}", h.1), shot, "mod menu: SUKUNA, the limbs burst");
}

/// The bodies whose time has come are cut.
fn sukuna_cut_step(now: u64) {
    use larp_modmenu::scene::joint_id;
    let due: Vec<(u64, u64)> = {
        let mut cuts = SUKUNA_CUTS.lock().unwrap_or_else(|e| e.into_inner());
        let due = cuts.iter().filter(|c| c.1 <= now).map(|c| c.0).collect();
        cuts.retain(|c| c.1 > now);
        due
    };
    for h in due {
        if position_of(h.0, h.1).is_none() {
            continue;
        }
        // The fragments did not break (the player's session of 11/12: broken=0 for every bone): the title's gore
        // packs only; the head and the limbs are burst at the hit ([`sukuna_burst`]).
        let _ = joint_id;
        gojo_gore(h);
    }
}

/// SUKUNA's techniques (11/12): asked for in `fun`, then stepped every pass until done. Each plays the mod's
/// animation and sound, draws the mod's effect textures as sprites, and hurts by time.
fn sukuna_step(fun: u64, c0: u64, c1: u64) {
    use larp_modmenu::features::FunAction as F;
    let now = waypoint_clock();
    // Adapted: DISMANTLE is the World Cutting Slash.
    let mut fun = fun;
    if fun & 1 << F::SukunaDismantle as u32 != 0 && SUKUNA_WHEEL.load(Ordering::Relaxed) != 0 && SUKUNA_ADAPTED.load(Ordering::Relaxed) >= 4 {
        fun &= !(1 << F::SukunaDismantle as u32);
        sukuna_world_cut(c0, c1, now);
    }
    sukuna_cut_step(now);
    mahoraga_step(fun & 1 << F::SukunaMahoraga as u32 != 0, c0, c1, now);
    sukuna_wheel_step(fun & 1 << F::SukunaWheel as u32 != 0, c0, c1, now);
    let mut slot = SUKUNA.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() && now < SUKUNA_FREE_UNTIL.load(Ordering::Relaxed) {
        native(N_FREEZE_POSITION, &[c0, c1, 0]);
        SUKUNA_DRAW_LIFT.store(0, Ordering::Relaxed);
    }
    let place = SUKUNA_FREE_PLACE.load(Ordering::Relaxed);
    if slot.is_none() && place != 0 && now >= place {
        SUKUNA_FREE_PLACE.store(0, Ordering::Relaxed);
        sukuna_set_down(c0, c1, "again");
    }
    const KINDS: [F; 14] = [
        F::SukunaDismantle, F::SukunaDismantleMax, F::SukunaCleave, F::SukunaDashCleave, F::SukunaStomp, F::SukunaSlam, F::SukunaFuga, F::SukunaDomain, F::SukunaShrine,
        F::SukunaTeleport, F::SukunaLaugh, F::SukunaDismantleCc, F::SukunaCombo, F::SukunaDashCc,
    ];
    if let Some(&kind) = KINDS.iter().find(|k| fun & 1 << **k as u32 != 0) {
        // A domain open is closed by its own key (the mod's U again).
        if let Some(t) = slot.as_mut() {
            if t.kind == kind && matches!(kind, F::SukunaDomain | F::SukunaShrine) && t.stop == 0 && now.saturating_sub(t.began) > 4_000 {
                t.stop = now;
            }
            // The DASH too: he stops running.
            if t.kind == kind && kind == F::SukunaDashCc && t.stop == 0 {
                t.stop = now;
            }
        }
        if slot.is_none() {
            let (Some(p), Some((_, (dx, dy, dz)))) = (position_of(c0, c1), shown_view()) else { return };
            let view = norm3([dx, dy, dz]);
            let front = norm3([dx, dy, 0.0]);
            let (clip, speed, sound) = match kind {
                F::SukunaDismantle if SUKUNA_KAI.fetch_add(1, Ordering::Relaxed) % 2 == 1 => ("kai_2", 1.0, "kai"),
                F::SukunaDismantle => ("kai_1", 1.0, "kai"),
                F::SukunaDismantleMax => ("kai_evd", 1.3, "kai"),
                F::SukunaCleave => ("hachi", 1.0, "slashes2"),
                F::SukunaDashCleave => ("skn_cl2", 1.0, "sdash"),
                F::SukunaStomp => ("gstomp", 1.0, "g_stomp"),
                F::SukunaSlam => ("s_stomp1", 1.0, "g_slam"),
                // The ultimate SUKUNA's (the player, 20/12): SUKUNA (CURSED CLASH MOD)'s own movements, their sounds his.
                F::SukunaFuga => (CC_FUGA, 1.0, ""),
                F::SukunaDismantleCc => (CC_DISMANTLE, 1.0, ""),
                F::SukunaDashCc => ("gk_sukunatest_dash_start", 1.0, ""),
                F::SukunaDomain => ("fukuma", 0.35, "fukuma_01"),
                F::SukunaShrine => ("fukuma", 0.35, "fukuma2_02"),
                F::SukunaTeleport => ("telep", 0.3, "tp"),
                F::SukunaLaugh => ("s_laugh", 1.0, "s_laugh2"),
                _ => ("atk_1", 1.0, "atk_1"),
            };
            // Cursed Clash's are played as the fights play them: on the title's character where it stands (their feet are
            // at the fighters' height, not at the San Andreas mod's), their last pose held until they are let go.
            let found = if clip.starts_with("gk_") {
                larp_modmenu::clips::play_phase(clip, now, now, larp_modmenu::clips::Phase { speed, looped: false, fade: 120, out: 240, planted: true })
            } else {
                larp_modmenu::clips::play(clip, now, speed, matches!(kind, F::SukunaDomain | F::SukunaShrine))
            };
            // The drawing faces the view while the animation plays (the mod turns the player to the camera's way).
            SUKUNA_FRONT.store((-front[0]).atan2(front[1]).to_degrees().to_bits(), Ordering::Relaxed);
            // LAUGH is the laugh alone (taunt.mp3, the same as s_laugh2: it goes with the animation); no line over an
            // attack's own sound (the player, 11/12): his lines come after the attacks, one time in two. STOMP's and
            // SLAM's at their impact (the player, 11/12: heard at the press, the kick a while after).
            if !matches!(kind, F::SukunaStomp | F::SukunaSlam) && !sound.is_empty() {
                sukuna_sound(sound);
            }
            let at = match kind {
                F::SukunaCleave => gojo_aim_point(c0, c1, 30.0).filter(|a| len3(sub3(*a, p)) > 2.0).unwrap_or_else(|| add3(p, front, 5.0)),
                F::SukunaTeleport => gojo_teleport_to(c0, c1, p),
                // DASH CLEAVE ends 12 m ahead, or a metre before what stands in the way.
                F::SukunaDashCleave => match gojo_probe(c0, c1, p, add3(p, front, 12.0)) {
                    Some(hit) => add3(p, front, (len3(sub3(hit.0, p)) - 1.0).max(0.0)),
                    None => add3(p, front, 12.0),
                },
                // The DASH: how high his centre stands over the ground (kept as he runs over it).
                F::SukunaDashCc => [0.0, 0.0, ground_below(p[0], p[1], p[2] + 0.5).map_or(1.0, |g| (p[2] - g).clamp(0.5, 1.5))],
                _ => add3(p, view, 60.0),
            };
            // The player kept whole while it runs and a while after (its own blasts stand near it), as GOJO's does.
            let grace = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).take();
            let god = larp_modmenu::god_mode();
            if !god || grace.is_some_and(|g| g.1) {
                native(N_INVINCIBLE, &[c0, c1, 1]);
                *GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()) = Some((now + 20_000, true, false));
            }
            tracing::info!(technique = ?kind, clip, found, ?at, "mod menu: SUKUNA");
            if !found {
                larp_modmenu::set_status(&format!("SUKUNA : ANIMATION {clip} NOT FOUND"));
            }
            if matches!(kind, F::SukunaDomain | F::SukunaShrine | F::SukunaLaugh | F::SukunaFuga | F::SukunaDismantleCc) {
                // Still from the press on: no step of the run carried into the sign (LAUGH too: the player, 11/12,
                // saw him half under the ground, the title's ped still walking under the drawing).
                native(N_CLEAR_TASKS_NOW, &[c0, c1]);
                native(N_FREEZE_POSITION, &[c0, c1, 1]);
            }
            SUKUNA_LAUGHING.store(kind == F::SukunaLaugh, Ordering::Relaxed);
            SUKUNA_CARS_BLOWN.store(0, Ordering::Relaxed);
            *slot = Some(Sukuna { kind, began: now, last: now, from: p, front, view, at, done: 0, shot: p, flying: false, tick: 0, hit: Vec::new(), stop: 0, bits: Vec::new(), form: if clip == "kai_2" { 1 } else { 0 }, aim: None });
        }
    }
    let Some(t) = slot.as_mut() else {
        *SUKUNA_ORBS.lock().unwrap_or_else(|e| e.into_inner()) = sukuna_left_orbs(now);
        return;
    };
    let age = now.saturating_sub(t.began);
    let dt = now.saturating_sub(t.last).min(100) as f32 / 1000.0;
    t.last = now;
    // The pass before, for what comes every so many milliseconds.
    let before = now.saturating_sub((dt * 1000.0) as u64 + 1);
    // Cursed Clash's movements let go at their end (their last pose is held till then).
    const LET_GO: u32 = 1 << 20;
    let theirs = match t.kind {
        F::SukunaFuga => Some(CC_FUGA),
        F::SukunaDismantleCc => Some(CC_DISMANTLE),
        _ => None,
    };
    if let Some(clip) = theirs
        && t.done & LET_GO == 0
        && larp_modmenu::clips::clip(clip).is_none_or(|c| age >= c.length())
    {
        t.done |= LET_GO;
        larp_modmenu::clips::stop_in(now, 240);
    }
    // Their sounds at their pictures (of 60 a second: his moveset's cues, `characters\sukunatest\moves`).
    let cues: &[(u64, &str)] = match t.kind {
        F::SukunaFuga => &[(33, "fuga_line"), (133, "fuga_bow"), (167, "fuga_draw"), (2_250, "fuga")],
        F::SukunaDismantleCc => &[(33, "dismantle_line"), (300, "dismantle"), (1_283, "dismantle_more")],
        F::SukunaDashCc => &[(0, "dash_line"), (0, "dash")],
        _ => &[],
    };
    for (i, (at, role)) in cues.iter().enumerate() {
        let bit = 1 << (21 + i);
        if age >= *at && t.done & bit == 0 {
            t.done |= bit;
            goku::cc_sound(role);
        }
    }
    let once = |t: &mut Sukuna, bit: u32, at: u64| -> bool {
        let due = age >= at && t.done & bit == 0;
        if due {
            t.done |= bit;
        }
        due
    };
    let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 0.35];
    let right = [t.front[1], -t.front[0], 0.0];
    let end: u64;
    match t.kind {
        // DISMANTLE (Kai), as the mod's video shows it: the hit is there within a quarter second. Three forms: the arm
        // raised (three upright lines), the arm swept (one level blade), the flip (two blades crossed, WIDE). A white
        // burst on him, the picture red for a frame, a starburst and a cloud of blood on each one cut, a black blot left
        // on the ground, smoke.
        // DISMANTLE (CURSED CLASH), in BLACK FLASH's place since 20/12 (the player: "le black flash, tu le supprimes ... et tu
        // mets à la place le L2 carré"): SUKUNA (CURSED CLASH MOD)'s, the game's G_02 then G_03, two cuts let go at the 22nd
        // and 83rd pictures of 60 a second (the line level, then crossed), his game's effects on his hands (its wakes, by the
        // clip's name) and on the cuts as they fly, his sounds.
        F::SukunaDismantle | F::SukunaDismantleMax | F::SukunaDismantleCc => {
            let cc = t.kind == F::SukunaDismantleCc;
            let (first, last) = (if cc { 367u64 } else if t.kind == F::SukunaDismantleMax { 610 } else { 240 }, 1_383u64);
            let fresh = if cc && t.done & 1 != 0 { once(t, 4, last) } else { once(t, 1, first) };
            let second = cc && t.done & 4 != 0;
            let wide = t.kind == F::SukunaDismantleMax || second;
            let form = if wide { 2 } else if cc { 1 } else { t.form };
            let (_, reach, speed, life) = if wide { (610u64, 4.0f32, 240.0f32, 420u64) } else { (240, 2.5, 280.0, 320) };
            let leave = if second { last } else { first };
            let (sprite, half, roll) = [("kai_fx3", 2.2f32, 0.0f32), ("kai_fx1", 3.2, 1.5708), ("kai_fx2", 3.6, 0.0)][form as usize];
            let card = if second { "sukunatest_shot_dismantle_last" } else { "sukunatest_shot_dismantle" };
            const RED: [f32; 3] = [1.0, 0.1, 0.1];
            // Cursed Clash's: free at its movement's end (1 850 ms), the second cut flown by then.
            end = if cc { 1_850 } else { leave + life + 900 };
            if fresh {
                t.shot = add3(chest(t.from), t.view, if wide { 1.0 } else { 2.0 });
                t.flying = true;
                t.hit.clear();
                // His own: the San Andreas mod's burst, the picture red for a frame, a blot on the ground.
                if !cc {
                    t.bits.push(SukunaBit { grow: 1.6, ..sbit("imp_fx1", chest(t.from), 1.9, [1.0; 3], 2.5, now, 140) });
                    t.bits.push(SukunaBit { roll, grow: 1.3, ..sbit(sprite, add3(t.shot, t.view, 2.0), half * 1.6, RED, 6.0, now, 200) });
                    sukuna_veil(&mut t.bits, [0.9, 0.05, 0.05], 0.45, false, now);
                    let under = add3(t.from, t.front, 3.0);
                    if let Some(z) = ground_below(under[0], under[1], under[2] + 1.0) {
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, ..sflat("sukuna_tp5", [under[0], under[1], z + 0.05], 5.0, [0.0; 3], 1.0, now, 2_600, true) });
                    }
                }
            }
            if t.flying {
                let step = speed * dt;
                let next = add3(t.shot, t.view, step);
                let stopped = gojo_probe(c0, c1, t.shot, next).map(|h| h.0);
                let to = stopped.unwrap_or(next);
                for (h, p, vehicle) in gojo_targets(c0, c1, add3(t.shot, t.view, step * 0.5), reach + step * 0.5, 24) {
                    // How far from the slash's way this pass.
                    let along = dot3(sub3(p, t.shot), t.view).clamp(0.0, step);
                    if len3(sub3(p, add3(t.shot, t.view, along))) > reach + if vehicle { 1.5 } else { 0.0 } || t.hit.contains(&h) {
                        continue;
                    }
                    t.hit.push(h);
                    if vehicle {
                        gojo_throw(h.0, h.1, add3([0.0, 0.0, 6.0], t.view, 30.0));
                        gojo_boom_shaking(p, true, 0.3);
                    } else {
                        sukuna_slash_kill(h, c0, c1, add3([0.0, 0.0, 3.0], t.view, if wide { 14.0 } else { 8.0 }), now);
                        let c = chest(p);
                        t.bits.push(SukunaBit { roll, ..sbit(sprite, c, half, RED, 6.0, now, 260) });
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.5, ..sbit("imp_fx10", c, 1.3, [1.0, 0.85, 0.85], 4.0, now, 130) });
                        t.bits.push(SukunaBit { solid: true, roll: sukuna_random() * 6.28, grow: 1.7, drift: [0.0, 0.0, 0.6], ..sbit("bgore", c, 1.1, [0.8, 0.02, 0.02], 1.5, now + 120, 700) });
                        t.bits.push(SukunaBit { solid: true, grow: 3.0, drift: [0.0, 0.0, 2.2], ..sbit("smokehit2", c, 1.2, [0.12; 3], 1.0, now + 250, 1_200) });
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, ..sflat("sukuna_tp5", [p[0], p[1], p[2] - 0.92], 4.5, [0.0; 3], 1.0, now, 2_600, true) });
                    }
                }
                // The line it draws on its way (Cursed Clash's: his game's cut, its picture without his files).
                let key = CC_CARD + 1 + u64::from(second);
                if !(cc && goku::cc_hold(key, card, to, t.view, now)) {
                    t.bits.push(SukunaBit { roll, ..sbit(sprite, to, half, RED, 5.0, now, 150) });
                }
                t.shot = to;
                if stopped.is_some() || age >= leave + life {
                    if cc {
                        goku::cc_release(key);
                    }
                    t.flying = false;
                    t.bits.push(SukunaBit { grow: 1.6, ..sbit("imp_fx10", to, 2.0, [1.0, 0.8, 0.8], 3.0, now, 180) });
                }
            }
        }
        // CLEAVE (Hachi), as the video: a cream burst on him, a quarter second later 1.5 s of thin straight red and white
        // streaks at the point in a volume 9 x 12 x 4.5 m, white sparks, black crossing cut lines on the ground; those
        // in it are held and struck; then one red line across the picture at chest height and each one bursts in blood.
        F::SukunaCleave => {
            let (from, until) = (440u64, 1_940u64);
            end = until + 900;
            let across = norm3([t.at[0] - t.from[0], t.at[1] - t.from[1], 0.0]);
            let side = [across[1], -across[0], 0.0];
            if once(t, 1, from - 250) {
                t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.4, ..sbit("imp_fx10", chest(t.from), 1.9, [1.0, 0.95, 0.8], 3.0, now, 150) });
            }
            if age >= from && age < until {
                let fresh = ((dt * 130.0).round() as usize).clamp(2, 6);
                for k in 0..fresh {
                    let (x, y, z) = ((sukuna_random() - 0.5) * 9.0, (sukuna_random() - 0.5) * 12.0, sukuna_random() * 4.5 - 0.5);
                    let p = add3(add3(add3(t.at, side, x), across, y), [0.0, 0.0, 1.0], z);
                    let (name, colour) = [("hachi_fx1", [1.0, 0.2, 0.2]), ("hachi_fx2", [1.0, 0.95, 0.9]), ("hachi_fx3", [1.0, 0.3, 0.3])][((sukuna_random() * 3.0) as usize + k) % 3];
                    t.bits.push(SukunaBit { roll: (sukuna_random() - 0.5) * 3.1, grow: 1.3, ..sbit(name, p, 1.2 + sukuna_random() * 2.6, colour, 6.0, now, 200) });
                }
                if now / 70 != before / 70 {
                    let p = add3(add3(add3(t.at, side, (sukuna_random() - 0.5) * 7.0), across, (sukuna_random() - 0.5) * 9.0), [0.0, 0.0, 1.0], sukuna_random() * 2.5);
                    t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.4, ..sbit("light5", p, 0.7, [1.0; 3], 4.0, now, 110) });
                    // The cuts on the ground.
                    let (x, y) = (t.at[0] + (sukuna_random() - 0.5) * 12.0, t.at[1] + (sukuna_random() - 0.5) * 12.0);
                    if let Some(z) = ground_below(x, y, t.at[2] + 1.5) {
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, ..sflat("clv_imp_fx2", [x, y, z + 0.05], 3.0 + sukuna_random() * 3.0, [0.0; 3], 1.0, now, (until + 1_000).saturating_sub(age), true) });
                    }
                }
                gojo_light(add3(t.at, [0.0, 0.0, 1.0], 2.0), (255, 60, 60), 14.0, 6.0);
                if now.saturating_sub(t.tick) >= 100 {
                    t.tick = now;
                    for (h, p, vehicle) in gojo_targets(c0, c1, t.at, 9.0, 24) {
                        let d = sub3(p, t.at);
                        if dot3(d, side).abs() > 5.0 || dot3(d, across).abs() > 6.5 || d[2].abs() > 4.5 {
                            continue;
                        }
                        if vehicle {
                            // The mod takes 250 a tick off a car: it burns after a few.
                            let hits = t.hit.iter().filter(|x| **x == h).count();
                            t.hit.push(h);
                            if hits == 3 {
                                gojo_boom_shaking(p, true, 0.3);
                                gojo_throw(h.0, h.1, [(sukuna_random() - 0.5) * 6.0, (sukuna_random() - 0.5) * 6.0, 9.0]);
                            }
                        } else {
                            if !t.hit.contains(&h) {
                                t.hit.push(h);
                                native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                            }
                            t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.4, ..sbit("imp_fx6", chest(p), 0.8, [1.0; 3], 4.0, now, 90) });
                        }
                    }
                }
            }
            if once(t, 2, until) {
                // The closing line, level across the picture, and the blood.
                let mid = add3(t.at, [0.0, 0.0, 1.0], 0.35);
                t.bits.push(SukunaBit { roll: 1.5708, ..sbit("hachi_fx4", mid, 16.0, [1.0, 0.2, 0.2], 6.0, now, 480) });
                sukuna_sound("slashes_e");
                for h in t.hit.clone() {
                    if native(N_IS_VEHICLE, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF != 0) {
                        continue;
                    }
                    let Some(p) = position_of(h.0, h.1) else { continue };
                    sukuna_slash_kill(h, c0, c1, [(sukuna_random() - 0.5) * 3.0, (sukuna_random() - 0.5) * 3.0, 1.5], now);
                    t.bits.push(SukunaBit { solid: true, roll: sukuna_random() * 6.28, grow: 1.6, drift: [0.0, 0.0, 0.4], ..sbit("bgore", chest(p), 1.0, [0.8, 0.02, 0.02], 1.5, now, 750) });
                }
            }
        }
        // GROUND STOMP, as the video: the view from above a quarter second after he lands; a red disc on the ground 16 m
        // round him, veined at first, a ring of black streaks pulsing, small black rocks about him; 1.25 s later the
        // view low behind him and a white bloom ahead; at 2 s the rocks go up in a column and fall. GROUND SLAM: a low
        // close view behind, the ground red, an upright red ring with a black heart ahead of him for 2.4 s, black spikes
        // shooting up from it, and the mod's three waves of blasts crawling ahead.
        F::SukunaStomp | F::SukunaSlam => {
            let slam = t.kind == F::SukunaSlam;
            let land = if slam { 600u64 } else { 520 };
            end = land + if slam { 2_700 } else { 3_000 };
            let ground = |p: [f32; 3]| [p[0], p[1], ground_below(p[0], p[1], p[2] + 1.0).unwrap_or(p[2] - 1.0)];
            let up = [0.0, 0.0, 1.0];
            let ring = add3(add3(t.from, t.front, 2.6), up, 0.5);
            // g_stomp.mp3 is loud from its first instant; g_slam.mp3 swells over 200 ms.
            if once(t, 1 << 20, if slam { land - 150 } else { land }) {
                sukuna_sound(if slam { "g_slam" } else { "g_stomp" });
            }
            if once(t, 1, land) {
                let feet = ground(t.from);
                t.shot = feet;
                gojo_boom_shaking(add3(feet, t.front, 1.0), true, 1.0);
                let low = add3(feet, up, 0.05);
                t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, ..sflat("g_crack_fx", add3(low, up, 0.03), 5.0, [1.0; 3], 1.0, now, 3_200, true) });
                t.bits.push(SukunaBit { grow: 6.0, ..sflat("shockwave10", add3(feet, up, 0.15), 2.0, [1.0; 3], 3.0, now, 420, false) });
                t.bits.push(sflat("sphere", low, if slam { 8.0 } else { 17.0 }, [1.0, 0.03, 0.03], 2.2, now, if slam { 2_600 } else { 2_300 }, false));
                t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, ..sflat("fuga_bblaze1", add3(low, up, 0.02), if slam { 5.0 } else { 9.0 }, [1.0; 3], 1.5, now, 4_000, true) });
                for k in 0..if slam { 10 } else { 26 } {
                    let (a, r) = (sukuna_random() * 6.28, 0.8 + sukuna_random() * 3.4);
                    let p = [feet[0] + a.cos() * r, feet[1] + a.sin() * r, feet[2] + 0.2 + sukuna_random() * 1.0];
                    let name = if k % 5 == 0 { "stone4" } else { "stone1" };
                    // They hang, then go up with the column.
                    t.bits.push(SukunaBit { solid: true, roll: sukuna_random() * 6.28, drift: [0.0, 0.0, 0.25], ..sbit(name, p, 0.16 + sukuna_random() * 0.2, [0.25; 3], 1.0, now, 1_500) });
                    t.bits.push(SukunaBit { solid: true, roll: sukuna_random() * 6.28, drift: [(sukuna_random() - 0.5) * 2.0, (sukuna_random() - 0.5) * 2.0, 9.0 + sukuna_random() * 9.0], ..sbit(name, add3(p, up, 0.4), 0.2 + sukuna_random() * 0.3, [0.25; 3], 1.0, now + 1_500, 1_000 + (sukuna_random() * 400.0) as u64) });
                }
                if !slam {
                    for (h, p, vehicle) in gojo_targets(c0, c1, t.from, 14.0, 24) {
                        let away = norm3([p[0] - t.from[0], p[1] - t.from[1], 0.0]);
                        if vehicle {
                            gojo_boom_shaking(p, true, 0.2);
                            gojo_throw(h.0, h.1, add3([0.0, 0.0, 9.0], away, 6.0));
                        } else {
                            gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 9.0], away, 9.0)));
                        }
                    }
                    sukuna_veil(&mut t.bits, [0.9, 0.05, 0.05], 0.4, false, now);
                } else {
                    t.bits.push(SukunaBit { grow: 1.15, ..sbit("sukuna_flash3", ring, 2.6, [1.0; 3], 4.0, now, 2_400) });
                }
            }
            if age >= land && t.stop == 0 {
                let since = age - land;
                if slam {
                    if since < 2_400 {
                        // The crown of black spikes, the red arcs.
                        if now / 110 != before / 110 {
                            let p = add3(add3(ring, right, (sukuna_random() - 0.5) * 3.0), up, 0.5);
                            t.bits.push(SukunaBit { solid: true, drift: [0.0, 0.0, 7.0], grow: 1.5, ..sbit("blitz_fx3", p, 1.6, [0.0; 3], 1.0, now, 420) });
                            t.bits.push(SukunaBit { grow: 2.4, ..sbit("shockwave5", ring, 1.4, [1.0, 0.1, 0.1], 3.0, now, 380) });
                        }
                        gojo_light(ring, (255, 40, 30), 14.0, 10.0);
                    }
                } else if since >= 250 && since < 1_250 {
                    // The ring of black streaks, pulsing.
                    if now / 160 != before / 160 {
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.5, ..sflat("sukuna_tp5", add3(t.shot, up, 0.09), 3.6, [0.0; 3], 1.0, now, 300, true) });
                    }
                } else if since >= 1_250 && since < 2_700 {
                    if once(t, 4, land + 1_250) {
                        t.bits.push(SukunaBit { grow: 2.2, ..sbit("light5", add3(add3(t.from, t.front, 40.0), up, 2.0), 9.0, [1.0; 3], 4.0, now, 800) });
                    }
                    if once(t, 8, land + 2_000) {
                        gojo_boom_shaking(add3(t.shot, up, 0.5), true, 0.8);
                    }
                }
            }
            // GROUND SLAM: three shock waves crawl ahead, 4 m apart, a blast every 3 m for 21 m.
            if slam && age >= land && now.saturating_sub(t.tick) >= 110 && t.hit.len() < 7 {
                t.tick = now;
                let reach = 3.0 + t.hit.len() as f32 * 3.0;
                t.hit.push((0, 0));
                for lane in [-1.0f32, 0.0, 1.0] {
                    let p = ground(add3(add3(t.from, t.front, reach), right, lane * (1.5 + reach * 0.25)));
                    gojo_boom_shaking(add3(p, up, 0.3), true, 0.2);
                    t.bits.push(SukunaBit { grow: 3.0, ..sflat("shockwave10", add3(p, up, 0.15), 1.2, [1.0; 3], 3.0, now, 300, false) });
                    t.bits.push(SukunaBit { solid: true, drift: [0.0, 0.0, 8.0], ..sbit("stone1", add3(p, up, 0.5), 0.3, [0.25; 3], 1.0, now, 700) });
                    for (h, q, vehicle) in gojo_targets(c0, c1, p, 3.5, 8) {
                        if vehicle {
                            gojo_throw(h.0, h.1, add3([0.0, 0.0, 10.0], norm3(sub3(q, t.from)), 5.0));
                        } else {
                            gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 6.0], norm3(sub3(q, t.from)), 8.0)));
                        }
                    }
                }
            }
        }
        // FLAME ARROW (Fuga): fire gathers in the left hand, then both; the bow is drawn at 0.88 of the animation and
        // the arrow flies along the view; where it lands, a blaze 12 m wide.
        // Since 20/12 (the player: "le Fuga de Cursed Clash, tu le mets dans Vice Souls"), Cursed Clash's OPEN: SUKUNA (CURSED
        // CLASH MOD)'s movement (H_03_01 at its third level), the bow let go at its 140th picture of 60 a second, his sounds at
        // theirs, the arrow his game's own effect while it flies (`sukunatest_shot_fuga`); its blaze stays this one's.
        F::SukunaFuga => {
            let (drawn, life) = (2_333u64, 1_800u64);
            // Free a little after the arrow's blaze: its fire burns on by itself (`sukuna_leave`).
            end = if t.done & 2 != 0 { (t.tick.saturating_sub(t.began) + 400).max(3_283) } else { drawn + life + 600 };
            // As GOJO's PURPLE: he stands where he is while he draws, turned with the camera, the bow, the yellow and
            // the shot's way following it (the player, 11/12: he walked off and the yellow stayed behind).
            if age < drawn
                && let Some((_, (dx, dy, dz))) = shown_view()
            {
                let flat = [dx, dy, 0.0];
                if len3(flat) > 0.1 {
                    t.view = norm3([dx, dy, dz]);
                    t.front = norm3(flat);
                    SUKUNA_FRONT.store((-t.front[0]).atan2(t.front[1]).to_degrees().to_bits(), Ordering::Relaxed);
                    native(N_SET_HEADING, &[c0, c1, (-t.front[0]).atan2(t.front[1]).to_degrees().to_bits() as u64]);
                }
            }
            let right = [t.front[1], -t.front[0], 0.0];
            // The bow before his left palm, as the fights draw it (`curse::step`).
            let hand = cc_joint("SKEL_L_Hand", t.from, t.front, now).map_or_else(|| add3(add3(chest(t.from), t.front, 0.5), right, -0.35), |h| add3(h, t.front, 0.1));
            if age < drawn {
                let k = (age as f32 / drawn as f32).min(1.0);
                let frame = ["fuga_1", "fuga_2", "fuga_3", "fuga_4", "fuga_5", "fuga_6", "fuga_7", "fuga_8"][(age / 60 % 8) as usize];
                t.bits.push(SukunaBit { name: frame, at: hand, half: 0.35 + 0.9 * k, colour: [1.0, 0.75, 0.3], strength: 4.0, axis: [0.0; 3], roll: 0.0, born: now, life: 70, solid: false, grow: 1.0, drift: [0.0; 3] });
                gojo_light(hand, (255, 200, 60), 5.0 + 5.0 * k, 4.0 + 6.0 * k);
                // The glow at his feet and the oval about him (two still spirals) left out (the player, 11/12).
                // No fire while he draws (the player, 11/12): only the yellow; the fire comes with the shot.
            }
            if once(t, 1, drawn) {
                // Free again once it flies.
                native(N_FREEZE_POSITION, &[c0, c1, 0]);
                t.shot = add3(hand, t.view, 1.0);
                t.flying = true;
                gojo_scorch(t.from, 3.0);
            }
            if t.flying {
                let step = 70.0 * dt;
                let next = add3(t.shot, t.view, step);
                let stopped = gojo_probe(c0, c1, t.shot, next).map(|h| h.0);
                let to = stopped.unwrap_or(next);
                // His game's arrow; without his files, the San Andreas mod's, and the fire it lays on the ground under
                // its way (half the size since the player's "divise en 2", 11/12, the arrow's own flames too).
                if !goku::cc_hold(CC_CARD, "sukunatest_shot_fuga", to, t.view, now) {
                    if let Some(z) = ground_below(to[0], to[1], to[2] + 0.5).filter(|z| to[2] - z < 8.0) {
                        let name = ["flame1", "flame2", "flame3", "flame4"][(now / 50 % 4) as usize];
                        t.bits.push(SukunaBit { grow: 1.4, drift: [0.0, 0.0, 0.8], ..sbit(name, [to[0], to[1], z + 0.5], 0.8 + sukuna_random() * 0.5, [1.0, 0.75, 0.3], 3.0, now, 2_600) });
                    }
                    t.bits.push(SukunaBit { name: ["bfuga_1", "bfuga_2", "bfuga_3", "bfuga_4"][(now / 50 % 4) as usize], at: to, half: 0.9, colour: [1.0, 0.75, 0.3], strength: 6.0, axis: [0.0; 3], roll: 0.0, born: now, life: 240, solid: false, grow: 1.5, drift: [0.0; 3] });
                }
                gojo_light(to, (255, 190, 60), 14.0, 10.0);
                t.shot = to;
                let near = gojo_targets(c0, c1, to, 3.0, 4).into_iter().any(|x| !x.2);
                if stopped.is_some() || near || age >= drawn + life {
                    goku::cc_release(CC_CARD);
                    t.flying = false;
                    t.at = to;
                    t.done |= 2;
                    t.tick = now;
                    // The blaze: blasts across 12 m, everyone in it burnt and thrown.
                    gojo_boom_shaking(to, true, 1.0);
                    for k in 0..6 {
                        let a = k as f32 * 1.047;
                        gojo_boom_shaking([to[0] + a.cos() * 6.0, to[1] + a.sin() * 6.0, to[2]], true, 0.2);
                    }
                    for (h, p, vehicle) in gojo_targets(c0, c1, to, 12.0, 24) {
                        if !vehicle {
                            gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 10.0], norm3(sub3(p, to)), 14.0)));
                        }
                    }
                    gojo_scorch(to, 9.0);
                    // The video: a dark red dome, an orange ball flattened over it, then a pillar of flame far taller
                    // than the picture for eight seconds.
                    t.bits.push(SukunaBit { grow: 1.6, ..sbit("bfuga_1", add3(to, [0.0, 0.0, 1.0], 2.0), 5.0, [1.0; 3], 3.0, now, 700) });
                    t.bits.push(SukunaBit { grow: 1.5, ..sbit("inferno1", add3(to, [0.0, 0.0, 1.0], 3.0), 8.0, [1.0, 0.7, 0.3], 4.0, now + 250, 1_800) });
                    // The two yellow pillars (fuga_9) left out (the player, 11/12: "enlève le gros truc jaune").
                    sukuna_veil(&mut t.bits, [1.0, 0.95, 0.8], 1.2, false, now);
                }
            }
            // The fire left where it landed, 2.4 s.
            if t.done & 2 != 0 && now.saturating_sub(t.tick) < 8_000 {
                for _ in 0..2 {
                    let a = sukuna_random() * 6.28;
                    let r = sukuna_random() * 9.0;
                    let p = [t.at[0] + a.cos() * r, t.at[1] + a.sin() * r, t.at[2] + 0.8];
                    t.bits.push(SukunaBit { name: ["fuga_bblaze1", "fuga_bblaze2", "fuga_bblaze3", "fuga_bblaze4", "blaze1", "blaze2", "blaze3", "blaze4"][(sukuna_random() * 8.0) as usize % 8], at: p, half: 2.2 + sukuna_random() * 2.0, colour: [1.0, 0.7, 0.3], strength: 4.0, axis: [0.0; 3], roll: 0.0, born: now, life: 500, solid: false, grow: 1.5, drift: [0.0, 0.0, 3.0] });
                }
                gojo_light(add3(t.at, [0.0, 0.0, 1.0], 2.0), (255, 170, 50), 22.0, 12.0);
            }
        }
        // TELEPORT: a column of black streaks where he was and where he is (the video's blink).
        F::SukunaTeleport => {
            end = 700;
            let burst = |t: &mut Sukuna, p: [f32; 3]| {
                for k in 0..5 {
                    let z = -0.7 + k as f32 * 0.4;
                    let name = ["sukuna_tp", "tele", "blitz_fx3", "sukuna_tp", "tele"][k];
                    t.bits.push(SukunaBit { solid: true, grow: 1.3, drift: [0.0, 0.0, 1.5], ..sbit(name, [p[0] + (sukuna_random() - 0.5) * 0.5, p[1] + (sukuna_random() - 0.5) * 0.5, p[2] + z], 1.1, [0.02; 3], 1.0, now, 260) });
                }
            };
            if once(t, 1, 80) {
                burst(t, t.from);
                let mover = gojo_mover(c0, c1);
                gojo_place(mover.0, mover.1, t.at);
                burst(t, t.at);
            }
        }
        // MALEVOLENT SHRINE and SHRINE, NO BARRIER, shot by shot as the mod's video.
        // With the barrier: two seconds on the hand sign from the front ("Domain Expansion:"), black, a picture of dark
        // red smoke, one of pink claws, black; then the shrine is there behind him, the view coming down from its roof
        // and drawing back ("Malevolent Shrine"), the red sky and the floor of blood about them; a far still shot with
        // needles of red and black crossing before the shrine; a victim from close on white, cut every frame; him from
        // three quarters, low, the view closing in; black, and the shrine left a moment in the street before it goes in
        // a red mist. Without: the sign from low and further with a red aura behind him, half a second of black, the
        // shrine up round him in under half a second, the view drawing back, then from high behind the shrine, turning,
        // while long straight lines of white and red cross a whole block, black cuts pile on the ground, cars fly.
        F::SukunaDomain | F::SukunaShrine => {
            let barrier = t.kind == F::SukunaDomain;
            let (dark, show, active, radius, length) = if barrier { (2_000u64, 4_750 + SHRINE_FILM_MS, 7_500 + SHRINE_FILM_MS, 50.0f32, 7_500 + SHRINE_FILM_MS + LINEUP_END) } else { (2_750, 3_250, 5_500, 60.0, 44_000) };
            // With the barrier the shrine is seen sinking into the ground after the black, shards of its wood thrown up
            // (the player's video, 11/12).
            let close: u64 = if barrier { 4_000 } else { 2_300 };
            // MALEVOLENT SHRINE (the player, 11/12: "je vois pas de PNJ"): everyone within 40 m is held in rows before
            // him, 10 to 15 m off; after the far shot (2.5 s) a shot on them alone, four cleaves 700 ms apart, the
            // fourth cuts them all; then it closes.
            const LINEUP_SHOT: u64 = 2_500;
            // Each cleave is the CLEAVE attack (the X key): a storm of cuts 1.5 s through the rows, then its level red
            // line; the fourth's line cuts them all (the player, 11/12: not one by one).
            const CLEAVES: [u64; 4] = [2_700, 4_400, 6_100, 7_800];
            // Each storm runs into the next (the player, 11/12: a pause between two cleaves was not pretty).
            const STORM: u64 = 1_900;
            const LINEUP_END: u64 = 9_900;
            if t.stop == 0 && age >= length {
                t.stop = now;
            }
            end = if t.stop != 0 { t.stop - t.began + close } else { u64::MAX };
            // The player kept whole all along.
            if let Some(g) = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                g.0 = now + GOJO_GRACE_MS;
            }
            let up = [0.0, 0.0, 1.0];
            // The ground under him and under the shrine read once (read every pass the shrine shook): `shot` and `at`.
            // The shrine's middle 4.5 m behind him (he stands before its mouth), 2.5 m without the barrier (in it).
            if t.done & 16 == 0 {
                t.done |= 16;
                t.shot = [t.from[0], t.from[1], ground_below(t.from[0], t.from[1], t.from[2] + 1.0).unwrap_or(t.from[2] - 1.0)];
                let back = add3(t.from, t.front, -4.5);
                t.at = [back[0], back[1], ground_below(back[0], back[1], back[2] + 2.0).unwrap_or(t.shot[2]).min(t.shot[2] + 0.3)];
                larp_modmenu::set_status("DOMAIN EXPANSION:");
                if barrier {
                    let right = [t.front[1], -t.front[0], 0.0];
                    // People only: an animal's unarmed weapon is not the player's (the title has no IS_PED_HUMAN).
                    let unarmed = native(N_UNARMED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
                    let peds: Vec<((u64, u64), [f32; 3])> = gojo_targets(c0, c1, t.from, 40.0, 24)
                        .into_iter()
                        .filter(|x| !x.2)
                        .filter(|x| {
                            let own = native(N_UNARMED_WEAPON, &[x.0.0, x.0.1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
                            unarmed == 0 || own == 0 || own == unarmed
                        })
                        .map(|x| (x.0, x.1))
                        .take(14)
                        .collect();
                    // Each keeps his place as seen from him (the player's video, 11/12: who stood left of another stays
                    // left of him, the nearer nearer), only drawn in: his bearing folded into 28 degrees either side
                    // ahead, his distance into 9 to 15 m, then pushed 1.3 m apart.
                    let mut spots: Vec<[f32; 2]> = peds
                        .iter()
                        .map(|(_, q)| {
                            let rel = sub3(*q, t.from);
                            let (along, side) = (dot3(rel, t.front), dot3(rel, right));
                            let bearing = side.atan2(along) * (0.49 / std::f32::consts::PI);
                            let far = 9.0 + 6.0 * ((along.hypot(side) - 3.0) / 37.0).clamp(0.0, 1.0);
                            [far * bearing.cos(), far * bearing.sin()]
                        })
                        .collect();
                    for _ in 0..12 {
                        for i in 0..spots.len() {
                            for j in i + 1..spots.len() {
                                let (dx, dy) = (spots[j][0] - spots[i][0], spots[j][1] - spots[i][1]);
                                let d = dx.hypot(dy);
                                if d < 1.3 {
                                    let (ux, uy) = if d > 0.01 { (dx / d, dy / d) } else { (0.0, 1.0) };
                                    let push = (1.3 - d) / 2.0;
                                    spots[i] = [spots[i][0] - ux * push, spots[i][1] - uy * push];
                                    spots[j] = [spots[j][0] + ux * push, spots[j][1] + uy * push];
                                }
                            }
                        }
                    }
                    let peds: Vec<(u64, u64)> = peds.into_iter().map(|x| x.0).collect();
                    for (h, spot) in peds.iter().zip(&spots) {
                        let at = add3(add3(t.from, t.front, spot[0]), right, spot[1]);
                        let z = ground_below(at[0], at[1], t.from[2] + 2.0).map_or(t.from[2], |g| g + 1.0);
                        native(N_CLEAR_TASKS_NOW, &[h.0, h.1]);
                        gojo_place(h.0, h.1, [at[0], at[1], z]);
                        native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                        native(N_SET_HEADING, &[h.0, h.1, (t.front[0]).atan2(-t.front[1]).to_degrees().to_bits() as u64]);
                        t.hit.push(*h);
                    }
                    *SUKUNA_LINEUP.lock().unwrap_or_else(|e| e.into_inner()) = peds;
                }
                // He stands where he cast it until it closes (the player, 11/12: he could be walked about, still
                // holding the sign).
                native(N_FREEZE_POSITION, &[c0, c1, 1]);
            }
            // Held where he cast it every pass (the player, 11/12: he still moved a little in the cinematic).
            // Only if he slid aside; set 1 m under where he stood (the title puts a ped's root about 1 m over the z
            // given: the log of 11/12 showed him 1.03 m up after each such placing, in the air during the sign).
            if t.stop == 0 && position_of(c0, c1).is_some_and(|q| (q[0] - t.from[0]).hypot(q[1] - t.from[1]) > 0.15) {
                native(N_FREEZE_POSITION, &[c0, c1, 1]);
                gojo_place(c0, c1, [t.from[0], t.from[1], t.from[2] - 1.0]);
            }
            let feet = t.shot;
            let head = add3(t.from, up, 0.55);
            let top = add3(t.at, up, 4.0);
            let secs = age as f32 / 1000.0;
            if t.stop == 0 {
                if age < dark || (barrier && age < show) {
                    if barrier {
                        // Kept through the black too: the camera no longer went back behind him for 2.75 s.
                        gojo_shot_want(add3(add3(head, t.front, 1.5), up, -0.1), head, 50.0);
                    } else {
                        gojo_shot_want(add3(add3(t.from, t.front, 4.6), up, -0.45), add3(t.from, up, 0.5), 50.0);
                        // The red aura behind him, its rings spreading.
                        let behind = add3(chest(t.from), t.front, -0.5);
                        t.bits.push(sbit("sphere", behind, 1.6, [1.0, 0.04, 0.04], 2.0, now, 70));
                        if now / 350 != before / 350 {
                            t.bits.push(SukunaBit { grow: 4.0, ..sbit("shockwave5", behind, 0.9, [1.0, 0.1, 0.1], 2.0, now, 700) });
                        }
                    }
                }
                // The mod's opening (ms1 to ms27, the anime's shrine mouth closing, 100 ms each) over the whole
                // picture, half a metre before the view; the black veil where the sheet has none.
                let pictures = barrier && larp_modmenu::sprites::sheet().and_then(|s| s.index("ms1")).is_some();
                if age < dark {
                    // The sign's shot, above.
                } else if age < show && pictures {
                    // Then the anime's opening the player cut himself from a 1080p source (mv1 to mv68, 12 a second,
                    // 1280 x 720 as he asked, 11/12: the drop in water, the red flames, the eyes, the claws).
                    let film = larp_modmenu::sprites::sheet().and_then(|s| s.index("mv1")).is_some();
                    if film
                        && age >= dark + 2_750
                        && let Some(((x, y, z), (dx, dy, dz))) = shown_view()
                    {
                        let names = shrine_film();
                        let k = (((age - dark - 2_750) as usize * names.len()) / (show - dark - 2_750) as usize).min(names.len() - 1);
                        let fwd = norm3([dx, dy, dz]);
                        sukuna_veil(&mut t.bits, [0.0; 3], 1.0, true, now);
                        t.bits.push(SukunaBit { solid: true, ..sbit(names[k], add3([x, y, z], fwd, 0.5), 0.5, [1.0; 3], 1.0, now, 60) });
                    } else if let Some(((x, y, z), (dx, dy, dz))) = shown_view() {
                        const NAMES: [&str; 27] = [
                            "ms1", "ms2", "ms3", "ms4", "ms5", "ms6", "ms7", "ms8", "ms9", "ms10", "ms11", "ms12", "ms13", "ms14",
                            "ms15", "ms16", "ms17", "ms18", "ms19", "ms20", "ms21", "ms22", "ms23", "ms24", "ms25", "ms26", "ms27",
                        ];
                        let span = if film { 2_750 } else { show - dark };
                        let k = (((age - dark) * 27) / span).min(26) as usize;
                        let fwd = norm3([dx, dy, dz]);
                        sukuna_veil(&mut t.bits, [0.0; 3], 1.0, true, now);
                        t.bits.push(SukunaBit { solid: true, ..sbit(NAMES[k], add3([x, y, z], fwd, 0.5), 0.5, [1.0; 3], 1.0, now, 60) });
                    }
                } else if age < show {
                    sukuna_veil(&mut t.bits, [0.0; 3], 1.0, true, now);
                    if barrier && age >= dark + 250 && age < show - 250 {
                        if let Some(((x, y, z), (dx, dy, dz))) = shown_view() {
                            let fwd = norm3([dx, dy, dz]);
                            let side = norm3([fwd[1], -fwd[0], 0.0]);
                            let mid = add3([x, y, z], fwd, 0.8);
                            let at = add3(add3(mid, side, (sukuna_random() - 0.5) * 0.9), up, (sukuna_random() - 0.5) * 0.5);
                            if age < dark + 1_750 {
                                // Dark red smoke drifting.
                                if now / 120 != before / 120 {
                                    t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.5, drift: add3([0.0; 3], side, 0.15), ..sbit("smoke3", at, 0.35, [0.5, 0.02, 0.04], 1.2, now, 900) });
                                }
                            } else if now / 60 != before / 60 {
                                // Pink-white claws.
                                t.bits.push(SukunaBit { roll: (sukuna_random() - 0.5) * 1.2 + 0.6, grow: 1.2, ..sbit(["kai_fx3", "atk2_fx2", "kai_fx1"][(now / 60 % 3) as usize], at, 0.45, [1.0, 0.55, 0.7], 4.0, now, 160) });
                            }
                        }
                    }
                } else if age < active {
                    let k = (age - show) as f32 / (active - show) as f32;
                    let k = k * k * (3.0 - 2.0 * k);
                    if barrier {
                        // From the roof down to him, drawing back.
                        gojo_shot_want(add3(add3(t.from, t.front, 2.5 + 6.5 * k), up, 6.5 - 5.6 * k), add3(add3(t.from, t.front, -2.0 + 2.0 * k), up, 5.5 - 5.0 * k), 50.0);
                        if now / 260 != before / 260 && k < 0.6 {
                            let at = add3(add3(add3(t.from, t.front, 2.0), right, (sukuna_random() - 0.5) * 5.0), up, 1.0 + sukuna_random() * 4.0);
                            t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.6, ..sbit("smokehit3", at, 1.4, [0.7, 0.03, 0.03], 1.2, now, 700) });
                        }
                    } else {
                        gojo_shot_want(add3(add3(t.from, t.front, 4.6 + 6.0 * k), up, -0.45 + 1.6 * k), add3(t.from, up, 0.5 + 1.5 * k), 50.0);
                    }
                } else {
                    let since = age - active;
                    if barrier {
                        if since < LINEUP_SHOT {
                            gojo_shot_want(add3(add3(t.from, t.front, 22.0), up, 0.4), add3(top, up, -1.0), 50.0);
                        } else if since < CLEAVES[3]
                            && let Some((i, h)) = {
                                let lineup = SUKUNA_LINEUP.lock().unwrap_or_else(|e| e.into_inner()).clone();
                                let i = ((since - LINEUP_SHOT) / 1_325) as usize;
                                (!lineup.is_empty()).then(|| (i, lineup[i % lineup.len()]))
                            }
                            && let Some(p) = position_of(h.0, h.1)
                        {
                            // One of them at a time, 1.3 s each (the player's video, 11/12): before his face, closing
                            // in; then over his shoulder toward the shrine.
                            let k = ((since - LINEUP_SHOT) % 1_325) as f32 / 1_325.0;
                            let to_him = norm3([t.from[0] - p[0], t.from[1] - p[1], 0.0]);
                            let aside = [to_him[1], -to_him[0], 0.0];
                            let sign = if i % 4 < 2 { 1.0 } else { -1.0 };
                            if i % 2 == 0 {
                                gojo_shot_want(add3(add3(add3(p, to_him, 3.4 - 0.8 * k), aside, 0.9 * sign), up, 0.45), add3(p, up, 0.35), 50.0);
                            } else {
                                gojo_shot_want(add3(add3(add3(p, to_him, -2.2 - 0.3 * k), aside, 0.7 * sign), up, 0.95), add3(t.from, up, 2.8), 55.0);
                            }
                        } else {
                            // On them all: from his side, high, closing in slowly.
                            let k = ((since - LINEUP_SHOT) as f32 / (LINEUP_END - LINEUP_SHOT) as f32).min(1.0);
                            let g = add3(t.from, t.front, 11.3);
                            gojo_shot_want(add3(add3(add3(t.from, t.front, 2.5 + 2.0 * k), right, 3.5 - 1.0 * k), up, 2.4 - 0.6 * k), add3(g, up, -0.4), 60.0);
                        }
                    } else {
                        // High behind the shrine, turning about it, rising and falling (the player wanted it back,
                        // 11/12, after a try with the gameplay camera).
                        let a = (-t.front[1]).atan2(-t.front[0]) + (since as f32 / 1000.0) * 0.07;
                        let high = 19.0 + 4.0 * (secs * 0.12).sin();
                        gojo_shot_want([t.at[0] + a.cos() * 27.0, t.at[1] + a.sin() * 27.0, t.at[2] + high], add3(top, up, -1.0), 55.0);
                    }
                }
            } else {
                let since = now - t.stop;
                if barrier && since < 500 {
                    sukuna_veil(&mut t.bits, [0.0; 3], 1.0, true, now);
                } else if since < 1_700 {
                    sukuna_veil(&mut t.bits, [1.0, 0.25, 0.05], 0.1, false, now);
                }
                if barrier && since < close - 300 {
                    // Before him, far enough for the shrine behind him to be seen going down.
                    let k = since as f32 / close as f32;
                    gojo_shot_want(add3(add3(t.from, t.front, 11.0 - 2.5 * k), up, 1.3), add3(t.from, up, 2.6), 50.0);
                } else if since < close - 300 {
                    let k = since as f32 / close as f32;
                    gojo_shot_want(add3(add3(add3(t.from, t.front, 8.0 - 3.0 * k), right, 2.0 * (1.0 - k)), up, 0.6), add3(t.from, up, 1.6), 50.0);
                }
            }
            // He holds the sign (its last pose) all along, as in the video: the clip is held, nothing played over it.
            // The shrine: there when the black lifts (up in 0.4 s without the barrier), left 1.5 s after the end.
            let shown = age >= show && (t.stop == 0 || now - t.stop < if barrier { 2_600 } else { 1_500 });
            // With the barrier it goes down into the ground as in the anime (the player, 11/12: "le plus important"):
            // the shrine from 1.3 s after the end, in 0.6 s, faster and faster; the skulls 0.5 s after it.
            let sunk = |from: u64, deep: f32| {
                if !barrier || t.stop == 0 {
                    return 0.0;
                }
                let k = ((now - t.stop) as f32 - from as f32).max(0.0) / 600.0;
                deep * k.min(1.0) * k.min(1.0)
            };
            // On the shrine's wooden floor (2.07 m up at its mouth) while the shrine stands round him, the drawing
            // only; back on the ground when it closes.
            let lifted = barrier && age >= show && t.stop == 0;
            SUKUNA_DRAW_LIFT.store(if lifted { 2.07f32 } else { 0.0f32 }.to_bits(), Ordering::Relaxed);
            let risen = if barrier { 1.0 } else { ((age.saturating_sub(show)) as f32 / 400.0).clamp(0.0, 1.0) };
            let mut props = Vec::new();
            if shown {
                let heading = (-t.front[0]).atan2(t.front[1]).to_degrees() + 180.0;
                let base = [t.at[0], t.at[1], t.at[2] + 2.14 - 9.0 * (1.0 - risen) * (1.0 - risen)];
                props.push(larp_modmenu::props::placed(larp_modmenu::props::SHRINE, [base[0], base[1], base[2] - sunk(1_300, 16.0)], heading, 1.0));
                props.push(larp_modmenu::props::placed(larp_modmenu::props::SKULLS, [base[0], base[1], base[2] - sunk(1_800, 5.0)], heading, 1.0));
                if barrier && (t.stop == 0 || now - t.stop < 400) {
                    // Its floor (the model's z -2.4: the blood) a hand over the ground under him.
                    let scale = radius / 200.0;
                    props.push(larp_modmenu::props::placed(larp_modmenu::props::DOME, [feet[0], feet[1], feet[2] + 2.4 * scale + 0.08], heading, scale));
                }
                if once(t, 2, show) {
                    larp_modmenu::set_status("MALEVOLENT SHRINE");
                    gojo_boom_shaking(add3(base, up, -30.0), false, 0.6);
                    if !barrier {
                        sukuna_veil(&mut t.bits, [1.0, 0.05, 0.05], 0.8, false, now);
                        for k in 0..6 {
                            let a = k as f32 * 1.047;
                            t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.8, drift: [0.0, 0.0, 1.0], ..sbit("smokehit3", [t.at[0] + a.cos() * 4.0, t.at[1] + a.sin() * 4.0, t.at[2] + 1.5], 2.0, [0.6, 0.02, 0.02], 1.2, now, 700) });
                        }
                    }
                }
            }
            *SUKUNA_PROPS.lock().unwrap_or_else(|e| e.into_inner()) = props;
            if age >= active && t.stop == 0 {
                let since = age - active;
                gojo_light(add3(head, t.front, 1.5), (255, 126, 126), 30.0, 8.0);
                if barrier && since < LINEUP_SHOT {
                    // The far shot: needles before the shrine and about him, new every frame, the white burst over it.
                    let fresh = ((dt * 200.0).round() as usize).clamp(2, 9);
                    for _ in 0..fresh {
                        let (a, r) = (sukuna_random() * 6.28, 1.5 + sukuna_random() * sukuna_random() * 22.0);
                        let p = [t.from[0] + a.cos() * r, t.from[1] + a.sin() * r, feet[2] + sukuna_random() * 7.0];
                        let name = ["hachi_fx1", "hachi_fx2", "hachi_fx3", "kai_fx1"][(sukuna_random() * 4.0) as usize % 4];
                        let colour = [[1.0, 0.2, 0.2], [1.0, 0.95, 0.9], [1.0, 0.3, 0.3]][(sukuna_random() * 3.0) as usize % 3];
                        t.bits.push(SukunaBit { roll: (sukuna_random() - 0.5) * 3.1, grow: 1.3, ..sbit(name, p, 1.5 + sukuna_random() * 4.0, colour, 6.0, now, 220) });
                    }
                    if now / 200 != before / 200 {
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.3, ..sbit("imp_fx1", add3(add3(t.from, t.front, 2.0), up, 2.0), 9.0, [1.0; 3], 1.6, now, 260) });
                    }
                } else if barrier {
                    // The shot on them: nothing else but four cleaves on them, the fourth cuts them all.
                    let lineup = SUKUNA_LINEUP.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let right = [t.front[1], -t.front[0], 0.0];
                    let mid = add3(add3(t.from, t.front, 12.2), up, -0.6);
                    let before_since = before.saturating_sub(t.began + active);
                    for (n, at) in CLEAVES.iter().enumerate() {
                        // The storm: cuts all through the rows' room, flashes, cuts on the ground, a hit on each.
                        if (*at..*at + STORM).contains(&since) {
                            let fresh = ((dt * 150.0).round() as usize).clamp(2, 7);
                            for k in 0..fresh {
                                let (x, y, z) = ((sukuna_random() - 0.5) * 15.0, (sukuna_random() - 0.5) * 7.5, sukuna_random() * 4.5 - 0.3);
                                let q = add3(add3(add3(mid, right, x), t.front, y), up, z);
                                let (name, colour) = [("hachi_fx1", [1.0, 0.2, 0.2]), ("hachi_fx2", [1.0, 0.95, 0.9]), ("hachi_fx3", [1.0, 0.3, 0.3])][((sukuna_random() * 3.0) as usize + k) % 3];
                                t.bits.push(SukunaBit { roll: (sukuna_random() - 0.5) * 3.1, grow: 1.3, ..sbit(name, q, 1.2 + sukuna_random() * 2.6, colour, 6.0, now, 200) });
                            }
                            if now / 70 != before / 70 {
                                let q = add3(add3(add3(mid, right, (sukuna_random() - 0.5) * 9.0), t.front, (sukuna_random() - 0.5) * 6.0), up, sukuna_random() * 2.5);
                                t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.4, ..sbit("light5", q, 0.7, [1.0; 3], 4.0, now, 110) });
                                let g = add3(add3(mid, right, (sukuna_random() - 0.5) * 12.0), t.front, (sukuna_random() - 0.5) * 8.0);
                                if let Some(z) = ground_below(g[0], g[1], t.shot[2] + 2.0) {
                                    t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, ..sflat("clv_imp_fx2", [g[0], g[1], z + 0.05], 3.0 + sukuna_random() * 3.0, [0.0; 3], 1.0, now, 4_000, true) });
                                }
                            }
                            gojo_light(add3(mid, up, 2.0), (255, 60, 60), 14.0, 6.0);
                            if now / 100 != before / 100 {
                                for h in &lineup {
                                    if let Some(p) = position_of(h.0, h.1) {
                                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.4, ..sbit("imp_fx6", chest(p), 0.8, [1.0; 3], 4.0, now, 90) });
                                    }
                                }
                            }
                        }
                        if since < at + STORM - 400 || before_since >= at + STORM - 400 {
                            // Its start: the burst on him and the sound, once.
                            if since >= *at && before_since < *at {
                                t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.4, ..sbit("imp_fx10", chest(t.from), 1.9, [1.0, 0.95, 0.8], 3.0, now, 150) });
                                sukuna_sound_on("slashes", &SUKUNA_VOICE_NOW);
                            }
                            continue;
                        }
                        // Its end: the level red line across the rows.
                        t.bits.push(SukunaBit { roll: 1.5708, ..sbit("hachi_fx4", add3(mid, up, 1.0), 16.0, [1.0, 0.2, 0.2], 6.0, now, 480) });
                        sukuna_sound(if n == 3 { "chopped" } else { "slashes_e" });
                        if n == 3 {
                            for h in &lineup {
                                let Some(p) = position_of(h.0, h.1) else { continue };
                                sukuna_slash_kill(*h, c0, c1, [(sukuna_random() - 0.5) * 3.0, (sukuna_random() - 0.5) * 3.0, 1.5], now);
                                t.bits.push(SukunaBit { solid: true, roll: sukuna_random() * 6.28, grow: 1.6, drift: [0.0, 0.0, 0.4], ..sbit("bgore", chest(p), 1.0, [0.8, 0.02, 0.02], 1.5, now, 750) });
                            }
                            // The 12 nearest only (every car within 40 m at once could fill the title's particle pool).
                            let mut cars = sukuna_vehicles(c0, c1, t.from, 40.0);
                            cars.sort_by(|a, b| len3(sub3(a.1, t.from)).total_cmp(&len3(sub3(b.1, t.from))));
                            cars.truncate(12);
                            for (v, q) in cars {
                                gojo_boom_shaking(q, true, 0.08);
                                gojo_throw(v.0, v.1, [(sukuna_random() - 0.5) * 10.0, (sukuna_random() - 0.5) * 10.0, 11.0]);
                            }
                            SUKUNA_LINEUP.lock().unwrap_or_else(|e| e.into_inner()).clear();
                        }
                    }
                } else {
                    // Long straight lines every way over the whole block and in the sky, white and red.
                    let fresh = ((dt * 200.0).round() as usize).clamp(2, 9);
                    for _ in 0..fresh {
                        let (a, r) = (sukuna_random() * 6.28, sukuna_random().sqrt() * radius);
                        let p = [t.from[0] + a.cos() * r, t.from[1] + a.sin() * r, feet[2] + sukuna_random() * sukuna_random() * 26.0];
                        if shown_view().is_some_and(|((x, y, z), _)| len3(sub3(p, [x, y, z])) < 9.0) {
                            continue;
                        }
                        let white = sukuna_random() < 0.5;
                        let name = if white { "hachi_fx2" } else { ["hachi_fx1", "hachi_fx3"][(sukuna_random() * 2.0) as usize % 2] };
                        t.bits.push(SukunaBit { roll: (sukuna_random() - 0.5) * 3.1, ..sbit(name, p, 5.0 + sukuna_random() * 17.0, if white { [1.0, 0.95, 0.85] } else { [1.0, 0.2, 0.2] }, 5.0, now, 420 + (sukuna_random() * 260.0) as u64).with_grow(1.35) });
                    }
                    // Black cuts left on the ground, white stars where they land.
                    if now / 240 != before / 240 {
                        let (a, r) = (sukuna_random() * 6.28, 4.0 + sukuna_random() * 40.0);
                        let (x, y) = (t.from[0] + a.cos() * r, t.from[1] + a.sin() * r);
                        if let Some(z) = ground_below(x, y, t.from[2] + 3.0) {
                            // Where a slash lands it blasts (the player, 11/12: "tout doit exploser, le chaos total");
                            // not within 9 m of him.
                            if r > 9.0 && now / 480 != before / 480 {
                                gojo_boom_shaking([x, y, z + 0.4], true, 0.08);
                            }
                            t.bits.push(SukunaBit { roll: a * 3.0, ..sflat("clv_imp_fx2", [x, y, z + 0.05], 4.0 + sukuna_random() * 6.0, [0.0; 3], 1.0, now, 8_000, true) });
                            t.bits.push(SukunaBit { roll: a, grow: 1.5, ..sbit("imp_fx10", [x, y, z + 0.6], 1.6, [1.0; 3], 4.0, now, 140) });
                        }
                    }
                    // The white bloom now and then; the strongest as it ends, then red.
                    if since % 5_000 < 160 || (length - age < 1_300 && length - age > 900) {
                        sukuna_veil(&mut t.bits, [1.0, 0.97, 0.9], if length - age < 1_300 { 1.5 } else { 0.5 }, false, now);
                    } else if length - age <= 900 && length - age > 600 {
                        sukuna_veil(&mut t.bits, [0.9, 0.05, 0.05], 0.5, false, now);
                    }
                }
                if !barrier && now.saturating_sub(t.tick) >= 100 {
                    t.tick = now;
                    // Cars: one driven a tick and one parked each 300 ms, 40 at most a domain (5 every 100 ms, 284
                    // parked cars about, filled the title's particle pool and crashed it 12 s in: 11/12).
                    let total = SUKUNA_CARS_BLOWN.load(Ordering::Relaxed);
                    let (mut cut, mut blown) = (0, if total >= 40 { 99 } else { 0 });
                    for (h, p, vehicle) in gojo_targets(c0, c1, t.from, radius, 32) {
                        if t.hit.contains(&h) || t.aim.is_some_and(|a| a.0 == h) {
                            continue;
                        }
                        // With the barrier the first three seconds are the far shot: the cutting waits for it.
                        if vehicle {
                            // Every car in it goes, two a tick without the barrier.
                            if blown < 1 && (!barrier || now / 100 % 4 == 0) {
                                blown += 1;
                                SUKUNA_CARS_BLOWN.fetch_add(1, Ordering::Relaxed);
                                t.hit.push(h);
                                gojo_boom_shaking(p, true, 0.2);
                                gojo_throw(h.0, h.1, [(sukuna_random() - 0.5) * 10.0, (sukuna_random() - 0.5) * 10.0, 12.0]);
                            }
                        } else if cut < if barrier { 3 } else { 8 } {
                            cut += 1;
                            t.hit.push(h);
                            sukuna_slash_kill(h, c0, c1, [(sukuna_random() - 0.5) * 5.0, (sukuna_random() - 0.5) * 5.0, 3.0], now);
                            t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.5, ..sbit("imp_fx10", chest(p), 1.3, [1.0; 3], 4.0, now, 140) });
                            for k in 0..3 {
                                let q = [p[0] + (sukuna_random() - 0.5) * 2.0, p[1] + (sukuna_random() - 0.5) * 2.0, p[2] + sukuna_random() * 1.5 - 0.3];
                                t.bits.push(SukunaBit { roll: (sukuna_random() - 0.5) * 3.0, grow: 1.2, ..sbit(["hachi_fx1", "hachi_fx2", "hachi_fx3"][k], q, 1.6, [1.0, 0.25, 0.25], 5.0, now + k as u64 * 60, 140) });
                            }
                        }
                    }
                    // The cars nobody sits in too, three a tick, the nearest first.
                    let mut cars = sukuna_vehicles(c0, c1, t.from, radius);
                    cars.sort_by(|a, b| len3(sub3(a.1, t.from)).total_cmp(&len3(sub3(b.1, t.from))));
                    for (v, p) in cars {
                        if blown >= 2 || now / 300 == before / 300 {
                            break;
                        }
                        if t.hit.contains(&v) {
                            continue;
                        }
                        blown += 1;
                        SUKUNA_CARS_BLOWN.fetch_add(1, Ordering::Relaxed);
                        t.hit.push(v);
                        gojo_boom_shaking(p, true, 0.1);
                        gojo_throw(v.0, v.1, [(sukuna_random() - 0.5) * 10.0, (sukuna_random() - 0.5) * 10.0, 11.0]);
                    }
                    if t.hit.len() > 600 {
                        t.hit.drain(..300);
                    }
                }
            }
            // Closing: the last cut; the shrine gone in a red mist 1.5 s later.
            if t.stop != 0 && t.done & 8 == 0 {
                t.done |= 8;
                sukuna_sound(if barrier { "chopped" } else { "slashes_e" });
                larp_modmenu::clips::stop(now);
                native(N_FREEZE_POSITION, &[c0, c1, 0]);
                if let Some((h, _)) = t.aim.take() {
                    sukuna_slash_kill(h, c0, c1, [0.0, 0.0, 1.5], now);
                }
                for (h, _, vehicle) in gojo_targets(c0, c1, t.from, radius, 32) {
                    if !vehicle && !t.hit.contains(&h) {
                        sukuna_slash_kill(h, c0, c1, [0.0, 0.0, 4.0], now);
                    }
                }
                t.bits.retain(|b| b.life < 1_000);
                if barrier {
                    // Dark shards of its wood thrown up as it sinks, then falling (three straight legs each: up fast,
                    // slow at the top, down), from 1.3 s to 2.6 s after the end.
                    for _ in 0..70 {
                        let (a, r) = (sukuna_random() * 6.28, sukuna_random() * 6.5);
                        let mut q = [t.at[0] + a.cos() * r, t.at[1] + a.sin() * r, t.at[2] + sukuna_random() * 3.0];
                        let side = [(sukuna_random() - 0.5) * 6.0, (sukuna_random() - 0.5) * 6.0];
                        let rise = 7.0 + sukuna_random() * 9.0;
                        let (name, half) = if sukuna_random() < 0.15 { ("stone1", 0.35 + sukuna_random() * 0.5) } else { ("stone4", 0.08 + sukuna_random() * 0.22) };
                        let roll = sukuna_random() * 6.28;
                        let mut born = now + 1_300 + (sukuna_random() * 1_300.0) as u64;
                        for (life, up_speed, spread) in [(380u64, rise, 1.0f32), (320, rise * 0.25, 0.7), (1_100, -rise * 0.7, 0.5)] {
                            let drift = [side[0] * spread, side[1] * spread, up_speed];
                            t.bits.push(SukunaBit { solid: true, roll, drift, ..sbit(name, q, half, [0.13, 0.08, 0.05], 1.0, born, life) });
                            q = add3(q, drift, life as f32 / 1000.0);
                            born += life;
                        }
                    }
                }
                for k in 0..if barrier { 0 } else { 10 } {
                    let a = k as f32 * 0.628;
                    let at = [t.at[0] + a.cos() * 3.0, t.at[1] + a.sin() * 3.0, t.at[2] + 1.0 + (k % 3) as f32 * 1.6];
                    t.bits.push(SukunaBit { solid: true, roll: sukuna_random() * 6.28, grow: 2.0, drift: [0.0, 0.0, 0.8], ..sbit("bgore", at, 2.4, [0.8, 0.02, 0.02], 1.5, now + 1_450, 800) });
                }
            }
        }
        // DASH (CURSED CLASH), L2 + RB on the pad (the player, 20/12: "le L2 croix pour courir, le dash, tu le mets dans Vice
        // Souls"; then "juste L2 et après n'importe quelle touche"): SUKUNA (CURSED CLASH MOD)'s run as his moveset has it,
        // dash_start (24 m a second from its fourth picture), dash_loop, dash_end, for as long as its button or key is held
        // ("courir tout en maintenant X"), the way the left stick (or the moving keys) points from the camera, straight
        // ahead without it; the camera stays the player's ("la caméra elle est lock ... je suis coincé dans une seule
        // direction"). Over the ground, stopped a metre before what stands in the way; its key pressed again stops him too.
        F::SukunaDashCc => {
            const RUN: f32 = 24.0;
            const GO: u64 = 67;
            const LOOP: u64 = 300;
            // At least the start, at most this long.
            const LEAST: u64 = 250;
            const MOST: u64 = 8_000;
            const ENDS: u64 = 500;
            const TURNS: f32 = 10.0;
            let held = larp_modmenu::features::sukuna_dash_held();
            if t.done & 8 == 0 && t.stop == 0 && age >= LEAST && (!held || age >= MOST) {
                t.stop = now;
            }
            if t.done & 8 != 0 && t.stop == 0 {
                t.stop = t.tick;
            }
            let stops = if t.stop != 0 { t.stop.saturating_sub(t.began).max(GO) } else { u64::MAX };
            end = stops.saturating_add(ENDS);
            let phase = |clip: &str, looped: bool| {
                larp_modmenu::clips::play_phase(clip, now, now, larp_modmenu::clips::Phase { speed: 1.0, looped, fade: 0, out: 240, planted: true });
            };
            if age < stops && once(t, 2, LOOP) {
                phase("gk_sukunatest_dash_loop", true);
            }
            if age >= GO && age < stops
                && let Some(here) = position_of(c0, c1)
            {
                // Where he is sent: the stick from the camera's way, else on as he goes.
                if let Some((_, (dx, dy, _))) = shown_view() {
                    let ahead = norm3([dx, dy, 0.0]);
                    let side = [ahead[1], -ahead[0], 0.0];
                    let [sx, sy] = larp_modmenu::features::fight_stick();
                    let want = add3(add3([0.0; 3], side, sx), ahead, sy);
                    if len3(want) > 0.3 && len3(ahead) > 0.5 {
                        let to = norm3(want);
                        let k = (TURNS * dt).min(1.0);
                        let turned = norm3(add3(t.front, sub3(to, t.front), k));
                        if turned.iter().all(|v| v.is_finite()) && len3(turned) > 0.5 {
                            t.front = turned;
                        }
                    }
                }
                SUKUNA_FRONT.store((-t.front[0]).atan2(t.front[1]).to_degrees().to_bits(), Ordering::Relaxed);
                native(N_SET_HEADING, &[c0, c1, (-t.front[0]).atan2(t.front[1]).to_degrees().to_bits() as u64]);
                let next = add3(here, t.front, RUN * dt);
                // What stands in the way, at his chest, a metre further.
                if gojo_probe(c0, c1, chest(here), chest(add3(next, t.front, 1.0))).is_some() {
                    t.done |= 8;
                    t.tick = now;
                } else {
                    // The title adds about a metre to the height it is asked (the player's session of 20/12: 3.84 m before
                    // the run, 4.87 m in it, 1.027 m more, as `goku::ground` measured on 12/12): asked that much lower,
                    // what it really adds read again at each pass from his height over the ground (`t.shot[2]`).
                    const ADDED: f32 = 1.027;
                    if t.done & 64 == 0 {
                        t.done |= 64;
                        t.shot[2] = ADDED;
                    } else if let Some(g) = ground_below(here[0], here[1], here[2] + 0.5).filter(|g| (here[2] - g - t.at[2]).abs() < 1.5) {
                        t.shot[2] = (t.shot[2] + 0.5 * (here[2] - g - t.at[2])).clamp(0.0, 1.5);
                    }
                    let z = ground_below(next[0], next[1], here[2] + 1.0).filter(|g| (here[2] - t.at[2] - g).abs() < 2.5).map_or(here[2] - t.at[2], |g| g) + t.at[2] - t.shot[2];
                    let mover = gojo_mover(c0, c1);
                    gojo_place(mover.0, mover.1, [next[0], next[1], z]);
                }
            }
            if age >= stops && once(t, 16, 0) {
                phase("gk_sukunatest_dash_end", false);
            }
            if age >= stops.saturating_add(ENDS - 20) && once(t, 32, 0) {
                larp_modmenu::clips::stop_in(now, 240);
            }
        }
        // DASH CLEAVE: he crosses the way in 220 ms, a red slash behind him, whoever stood within 2.5 m of it cut.
        F::SukunaDashCleave => {
            let (go, arrive) = (150u64, 370u64);
            end = 1_100;
            if age >= go && t.done & 2 == 0 {
                let k = ((age - go) as f32 / (arrive - go) as f32).min(1.0);
                let here = add3(t.from, sub3(t.at, t.from), k);
                let mover = gojo_mover(c0, c1);
                gojo_place(mover.0, mover.1, here);
                t.bits.push(SukunaBit { name: ["hachi_fx1", "hachi_fx2", "hachi_fx3"][(now / 30 % 3) as usize], at: chest(here), half: 2.0, colour: [1.0, 0.25, 0.25], strength: 5.0, axis: [0.0; 3], roll: 1.2, born: now, life: 260, solid: false, grow: 1.2, drift: [0.0; 3] });
                for (h, p, vehicle) in gojo_targets(c0, c1, here, 2.5, 8) {
                    if !vehicle && !t.hit.contains(&h) {
                        t.hit.push(h);
                        sukuna_slash_kill(h, c0, c1, add3([0.0, 0.0, 5.0], right, if dot3(sub3(p, here), right) < 0.0 { -8.0 } else { 8.0 }), now);
                        t.bits.push(SukunaBit { name: "clv_imp_fx2", at: chest(p), half: 1.8, colour: [1.0, 0.3, 0.3], strength: 4.0, axis: [0.0; 3], roll: sukuna_random() * 6.28, born: now, life: 240, solid: false, grow: 1.5, drift: [0.0; 3] });
                    }
                }
                if k >= 1.0 {
                    t.done |= 2;
                    sukuna_sound("slash");
                }
            }
            // The view goes with him (the player, 11/12: he left 20 m and the camera stayed where it was): behind and
            // over him through the dash and half a second after, then the title's own view again.
            if age >= go && age < arrive + 500 {
                let k = ((age - go) as f32 / (arrive - go) as f32).min(1.0);
                let here = add3(t.from, sub3(t.at, t.from), k);
                gojo_shot_want(add3(add3(here, t.front, -4.5), [0.0, 0.0, 1.0], 1.3), add3(here, [0.0, 0.0, 1.0], 0.5), 55.0);
            }
        }
        // COMBO: the mod's close combos on the one ahead, one after the other at each press (its video): 0 the red
        // upright slash that sends the victim up, a kick at roof height, the fall; 1 a punch, a turning kick, both rise
        // and he drives it into the ground (a red pillar, a web of cracks, rocks); 2 the launch, six kicks climbing, a
        // red and black crescent; 3 the dash through it (a black line through the chest, a red burst) seen from the
        // side, then from the front as it falls. Each opens with his blink. Nobody ahead: one swing.
        F::SukunaCombo => {
            let up = [0.0, 0.0, 1.0];
            static NEXT: AtomicU32 = AtomicU32::new(0);
            if once(t, 1, 0) {
                t.aim = gojo_targets(c0, c1, add3(t.from, t.front, 3.0), 9.0, 8).into_iter().find(|x| !x.2).map(|v| (v.0, v.1));
                if let Some((h, p)) = t.aim {
                    t.form = (NEXT.fetch_add(1, Ordering::Relaxed) % 4) as u8;
                    native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                    let way = norm3([p[0] - t.from[0], p[1] - t.from[1], 0.0]);
                    if way.iter().all(|v| v.is_finite()) && len3(way) > 0.5 {
                        t.front = way;
                        SUKUNA_FRONT.store((-way[0]).atan2(way[1]).to_degrees().to_bits(), Ordering::Relaxed);
                    }
                    for k in 0..4 {
                        t.bits.push(SukunaBit { solid: true, drift: [0.0, 0.0, 1.5], ..sbit(["sukuna_tp", "tele", "blitz_fx3", "sukuna_tp"][k], add3(t.from, up, -0.6 + k as f32 * 0.4), 1.1, [0.02; 3], 1.0, now, 220) });
                    }
                    let here = add3(p, t.front, -1.2);
                    t.from = [here[0], here[1], t.from[2].max(p[2])];
                    let mover = gojo_mover(c0, c1);
                    gojo_place(mover.0, mover.1, t.from);
                    // The ground under the victim, kept.
                    t.shot = [p[0], p[1], ground_below(p[0], p[1], p[2] + 1.0).unwrap_or(p[2] - 1.0)];
                    if t.form == 3 {
                        larp_modmenu::clips::play("clv_dsh00", now, 1.0, true);
                    }
                    tracing::info!(combo = t.form, "mod menu: SUKUNA, a combo");
                }
            }
            let d = t.front;
            let side = [d[1], -d[0], 0.0];
            let alone = t.aim.is_none();
            let (h, v0) = t.aim.unwrap_or(((0, 0), t.from));
            let me = t.from;
            let mover = gojo_mover(c0, c1);
            let spark = |t: &mut Sukuna, at: [f32; 3], half: f32| {
                t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.5, ..sbit("imp_fx10", at, half, [1.0; 3], 4.0, now, 120) });
            };
            // Smooth 0 to 1 between two times.
            let ease = |from: u64, to: u64| {
                let k = (age.saturating_sub(from) as f32 / (to - from) as f32).clamp(0.0, 1.0);
                k * k * (3.0 - 2.0 * k)
            };
            let kill = |t: &mut Sukuna, throw: [f32; 3]| {
                sukuna_burst(h, c0, c1);
                gojo_kill_throw(h, c0, c1, Some(throw));
                gojo_throw(h.0, h.1, throw);
                t.aim = Some((h, v0));
            };
            let launch = |t: &mut Sukuna| {
                // The red and black upright slash.
                t.bits.push(SukunaBit { grow: 1.2, ..sbit("kai_fx1", add3(v0, up, 1.0), 2.4, [1.0, 0.1, 0.1], 6.0, now, 260) });
                t.bits.push(SukunaBit { solid: true, grow: 1.2, ..sbit("atk1_fx4", add3(v0, up, 1.0), 2.2, [0.0; 3], 1.0, now, 260) });
                sukuna_sound("hit_01");
            };
            if alone {
                end = 700;
                if once(t, 2, 200) {
                    t.bits.push(SukunaBit { roll: 0.4, grow: 1.3, ..sbit("atk2_fx6", add3(chest(t.from), d, 1.0), 1.3, [1.0; 3], 3.0, now, 180) });
                }
            } else {
            match t.form {
                0 => {
                    end = 1_700;
                    const HIGH: f32 = 13.0;
                    if once(t, 2, 200) {
                        launch(t);
                        spark(t, chest(v0), 1.2);
                    }
                    let rise = ease(250, 750) * HIGH;
                    if age < 1_000 && t.done & 8 == 0 {
                        gojo_place(h.0, h.1, add3(v0, up, rise));
                    }
                    if once(t, 4, 720) {
                        for k in 0..3 {
                            t.bits.push(SukunaBit { solid: true, drift: [0.0, 0.0, 1.5], ..sbit(["sukuna_tp", "tele", "blitz_fx3"][k], add3(me, up, -0.4 + k as f32 * 0.4), 1.1, [0.02; 3], 1.0, now, 220) });
                        }
                        larp_modmenu::clips::play("s_fightb_7", now, 1.0, true);
                        sukuna_sound("atk_3");
                    }
                    if (720..1_200).contains(&age) {
                        gojo_place(mover.0, mover.1, add3(add3(v0, d, -1.2), up, HIGH + 0.3));
                    }
                    if once(t, 8, 1_000) {
                        let at = add3(v0, up, HIGH);
                        spark(t, at, 1.8);
                        t.bits.push(SukunaBit { grow: 1.8, ..sbit("imp_fx1", at, 2.0, [1.0, 0.15, 0.15], 4.0, now, 200) });
                        sukuna_sound("hit_04");
                        kill(t, [0.0, 0.0, -38.0]);
                        // The red and black trail of its fall, the burst where it lands.
                        for k in 0..6 {
                            t.bits.push(SukunaBit { ..sbit("hachi_fx1", add3(v0, up, HIGH - 1.0 - k as f32 * 2.0), 1.6, [1.0, 0.1, 0.1], 5.0, now + 60 + k as u64 * 45, 200) });
                        }
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.6, ..sflat("imp_fx10", add3(t.shot, up, 0.1), 2.2, [1.0; 3], 4.0, now + 420, 220, false) });
                    }
                    if once(t, 16, 1_200) {
                        // Back on the ground at once (the player, 11/12: left falling for ever, stuck).
                        gojo_place(mover.0, mover.1, [me[0], me[1], t.shot[2] + 1.0]);
                        larp_modmenu::clips::stop(now);
                    }
                    if once(t, 32, 2_450) {
                        larp_modmenu::clips::stop(now);
                    }
                }
                1 => {
                    end = 2_400;
                    if once(t, 2, 180) {
                        spark(t, chest(v0), 0.9);
                        sukuna_sound("hit_02");
                    }
                    if once(t, 4, 450) {
                        larp_modmenu::clips::play("atk_3", now, 1.0, true);
                        sukuna_sound("atk_2");
                    }
                    if once(t, 8, 650) {
                        spark(t, add3(v0, up, -0.3), 1.3);
                        sukuna_sound("hit_03");
                    }
                    if once(t, 16, 800) {
                        larp_modmenu::clips::play("fslam_1", now, 1.0, true);
                    }
                    let high = ease(800, 1_150) * 5.0 * (1.0 - ease(1_230, 1_300));
                    if (800..1_300).contains(&age) {
                        gojo_place(h.0, h.1, add3(v0, up, high));
                        gojo_place(mover.0, mover.1, add3(add3(v0, d, -0.7), up, high + 1.1));
                    }
                    if once(t, 32, 1_300) {
                        let low = add3(t.shot, up, 0.06);
                        gojo_place(mover.0, mover.1, [me[0], me[1], t.shot[2] + 1.0]);
                        // fslam_2 ends lying flat (the one slammed's): he lands crouched instead.
                        larp_modmenu::clips::play("skn_land", now, 1.0, false);
                        // face_slam.mp3 hits 1.5 s in: its cut from the blow (face_slam_hit.mp3) on the slam.
                        sukuna_sound("face_slam_hit");
                        t.bits.push(SukunaBit { ..sbit("hachi_fx4", add3(t.shot, up, 3.2), 3.4, [1.0, 0.15, 0.15], 6.0, now, 150) });
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, ..sflat("g_crack_fx", low, 4.6, [1.0; 3], 1.0, now, 5_000, true) });
                        t.bits.push(SukunaBit { grow: 5.0, ..sflat("shockwave10", add3(low, up, 0.1), 1.5, [1.0; 3], 3.0, now, 380, false) });
                        for k in 0..16 {
                            let (a, r) = (sukuna_random() * 6.28, sukuna_random() * 2.5);
                            let name = if k % 4 == 0 { "stone4" } else { "stone1" };
                            t.bits.push(SukunaBit { solid: true, roll: sukuna_random() * 6.28, drift: [a.cos() * 2.5, a.sin() * 2.5, 6.0 + sukuna_random() * 7.0], ..sbit(name, [t.shot[0] + a.cos() * r, t.shot[1] + a.sin() * r, t.shot[2] + 0.3], 0.18 + sukuna_random() * 0.25, [0.25; 3], 1.0, now, 900) });
                        }
                        t.bits.push(SukunaBit { solid: true, grow: 2.6, drift: [0.0, 0.0, 1.5], ..sbit("smokehit2", add3(t.shot, up, 0.8), 1.6, [0.3; 3], 1.0, now, 1_000) });
                        gojo_boom_shaking(add3(t.shot, up, -30.0), false, 0.8);
                        kill(t, [0.0, 0.0, -6.0]);
                    }
                }
                2 => {
                    end = 2_700;
                    if once(t, 2, 200) {
                        launch(t);
                    }
                    // Six kicks, each 2.2 m higher.
                    let step = (age.saturating_sub(400) / 230).min(6) as f32;
                    let smooth = (age.saturating_sub(400) % 230) as f32 / 230.0;
                    let high = if age < 400 { 0.0 } else if step >= 6.0 { 15.2 } else { 2.0 + (step + smooth.min(1.0) * 0.999) * 2.2 };
                    if age < 1_950 && t.done & 16 == 0 {
                        gojo_place(h.0, h.1, add3(v0, up, high));
                        if age >= 400 {
                            gojo_place(mover.0, mover.1, add3(add3(v0, d, -1.1), up, high - 0.2));
                        }
                    }
                    for k in 0..6u64 {
                        if once(t, 64 << k, 400 + k * 230) {
                            larp_modmenu::clips::play(["s_fightb_1", "s_fightb_2", "s_fightb_3", "s_fightb_4", "s_fightb_5", "s_fightb_6"][k as usize], now, 1.6, true);
                            spark(t, add3(v0, up, high - 0.4), 1.0);
                            sukuna_sound(["hit_01", "hit_02", "hit_03", "hit_04", "hit_05", "hit_06"][k as usize]);
                        }
                    }
                    if once(t, 4, 1_800) {
                        larp_modmenu::clips::play("s_fightb_9", now, 1.0, true);
                        sukuna_sound("atk_4");
                    }
                    if once(t, 16, 1_950) {
                        // The crescent, red on black, a second.
                        let at = add3(v0, up, high);
                        t.bits.push(SukunaBit { roll: 0.5, grow: 1.25, ..sbit("atk2_fx6", at, 3.6, [1.0, 0.1, 0.1], 6.0, now, 950) });
                        t.bits.push(SukunaBit { solid: true, roll: 0.5, grow: 1.25, ..sbit("atk2_fx2", at, 3.4, [0.0; 3], 1.0, now, 950) });
                        spark(t, at, 2.0);
                        kill(t, add3([0.0, 0.0, 4.0], d, 28.0));
                    }
                    if (1_950..2_300).contains(&age) {
                        gojo_place(mover.0, mover.1, add3(add3(v0, d, -1.1), up, high - 0.2));
                    }
                    if once(t, 8, 2_300) {
                        gojo_place(mover.0, mover.1, [me[0], me[1], t.shot[2] + 1.0]);
                        larp_modmenu::clips::stop(now);
                    }
                    if once(t, 32, 3_050) {
                        larp_modmenu::clips::stop(now);
                    }
                }
                _ => {
                    end = 3_900;
                    let mid = add3(v0, up, 0.3);
                    let past = add3(v0, d, 2.6);
                    if once(t, 2, 250) {
                        t.bits.push(SukunaBit { grow: 2.0, ..sbit("light5", chest(me), 1.6, [1.0; 3], 4.0, now, 160) });
                        sukuna_veil(&mut t.bits, [0.9, 0.05, 0.05], 0.6, false, now);
                        sukuna_sound("sdash");
                    }
                    if once(t, 4, 400) {
                        t.from = [past[0], past[1], me[2]];
                        gojo_place(mover.0, mover.1, t.from);
                        larp_modmenu::clips::play("clv_dsh02", now, 1.0, true);
                        // The black line through the chest, the red and white burst.
                        t.bits.push(SukunaBit { solid: true, roll: 1.5708, ..sbit("hachi_fx2", mid, 3.2, [0.0; 3], 1.0, now, 1_200) });
                        t.bits.push(SukunaBit { roll: sukuna_random() * 6.28, grow: 1.5, ..sbit("imp_fx1", mid, 3.6, [1.0, 0.15, 0.15], 4.0, now, 420) });
                        spark(t, mid, 2.2);
                        for k in 0..5 {
                            t.bits.push(SukunaBit { roll: (sukuna_random() - 0.5) * 3.1, drift: add3([0.0; 3], d, 6.0), ..sbit("hachi_fx1", add3(mid, up, (k as f32 - 2.0) * 0.3), 1.6, [1.0, 0.1, 0.1], 5.0, now + k as u64 * 50, 240) });
                        }
                        sukuna_sound("slash");
                    }
                    if (400..1_650).contains(&age) {
                        gojo_shot_want(add3(add3(mid, side, 6.5), up, 0.1), add3(mid, d, 1.0), 50.0);
                    } else if (1_650..3_600).contains(&age) {
                        gojo_shot_want(add3(add3(past, d, 4.2), up, 0.3), add3(mid, d, 1.3), 50.0);
                    }
                    if once(t, 8, 1_650) {
                        larp_modmenu::clips::play("hachi2_1", now, 0.6, true);
                    }
                    if once(t, 16, 2_000) {
                        sukuna_sound("gore");
                        kill(t, add3([0.0, 0.0, 0.2], d, -0.5));
                        for k in 0..4 {
                            t.bits.push(SukunaBit { solid: true, roll: sukuna_random() * 6.28, grow: 1.7, drift: [0.0, 0.0, 0.4], ..sbit("bgore", add3(chest(v0), up, -0.2 * k as f32), 1.0, [0.8, 0.02, 0.02], 1.5, now + k as u64 * 150, 900) });
                        }
                    }
                    if once(t, 32, 3_500) {
                        larp_modmenu::clips::stop(now);
                    }
                }
            }
            }
        }
        // LAUGH: the animation and its sound.
        _ => end = 2_500,
    }
    // The sprites alive, for the scene.
    t.bits.retain(|b| now < b.born + b.life);
    let mut orbs: Vec<[f32; larp_modmenu::scene::ORB_FLOATS]> = t
        .bits
        .iter()
        .filter(|b| now >= b.born)
        .filter_map(|b| {
            let k = (now - b.born) as f32 / b.life as f32;
            let secs = (now - b.born) as f32 / 1000.0;
            let at = add3(b.at, b.drift, secs);
            // Full for the first half of its life, then fading out.
            // In over its first sixth, full, then out over its second half (they popped: the player, 11/12).
            let fade = (2.0 - 2.0 * k).min(1.0).min(0.25 + k * 4.5);
            larp_modmenu::sprites::orb(b.name, at, b.half * (1.0 + (b.grow - 1.0) * k), b.colour, b.strength * fade, b.axis, b.roll, b.solid)
        })
        .take(176)
        .collect();
    orbs.extend(sukuna_left_orbs(now));
    *SUKUNA_ORBS.lock().unwrap_or_else(|e| e.into_inner()) = orbs;
    // Done once its gesture is (what it lit goes on by itself: `sukuna_leave`).
    if age >= end && !t.flying {
        // The protection given back after GOJO's grace.
        if let Some(g) = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            g.0 = now + GOJO_GRACE_MS;
        }
        if matches!(t.kind, F::SukunaLaugh | F::SukunaFuga | F::SukunaDismantleCc) {
            native(N_FREEZE_POSITION, &[c0, c1, 0]);
        }
        SUKUNA_DRAW_LIFT.store(0, Ordering::Relaxed);
        SUKUNA_LAUGHING.store(false, Ordering::Relaxed);
        if matches!(t.kind, F::SukunaDomain | F::SukunaShrine) {
            // Free again and on the ground (the player, 11/12: left frozen in the air after the domain).
            // Only let go: no more setting down (the ground read 2 m under a road put him a metre into it, stuck until
            // three or four teleports: log of 11/12). The ped never leaves the ground now (the drawing alone is lifted).
            native(N_FREEZE_POSITION, &[c0, c1, 0]);
            // Still stuck after MALEVOLENT SHRINE (the player, 11/12, log: let go at its end, yet unable to move 6 s,
            // seen in the air): the held clip dropped, his tasks cleared, the drawing's lift gone, and let go again
            // each pass for 2 s.
            larp_modmenu::clips::stop(now);
            native(N_CLEAR_TASKS_NOW, &[c0, c1]);
            SUKUNA_FREE_UNTIL.store(now + 2_000, Ordering::Relaxed);
            // Set down where he stands, as TELEPORT does (it alone freed him), and once more a second later.
            sukuna_set_down(c0, c1, "end");
            SUKUNA_FREE_PLACE.store(now + 1_000, Ordering::Relaxed);
            for h in SUKUNA_LINEUP.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
                native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
            }
        }
        if t.kind == F::SukunaCombo {
            // Its sounds do not run on after it, the drawing is the title's again.
            sukuna_sound_stop();
            larp_modmenu::clips::stop(now);
        }
        // After an attack, one time in two, one of his lines (as GOJO speaks after his): the other laugh and the mod's
        // voices, FACE SLAM's left out (the player, 11/12).
        if t.kind != F::SukunaLaugh {
            const LINES: [&str; 21] = [
                "s_laugh", "voice/midvoice0", "voice/midvoice1", "voice/midvoice2", "voice/midvoice3", "voice/midvoice4", "voice/midvoice5",
                "voice/midvoice6", "voice/midvoice7", "voice/midvoice8", "voice/midvoice9", "voice/midvoice10", "voice/midvoice11",
                "voice/shortvoice1", "voice/shortvoice2", "voice/shortvoice3", "voice/shortvoice4", "voice/shortvoice5",
                "voice/shortvoice6", "voice/shortvoice7", "voice/subarashi",
            ];
            static TURN: AtomicU32 = AtomicU32::new(0);
            static LINE: AtomicU32 = AtomicU32::new(0);
            if TURN.fetch_add(1, Ordering::Relaxed) % 2 == 1 {
                // In turn from a random step, so none comes twice running.
                let n = LINE.fetch_add(1 + (sukuna_random() * 4.0) as u32, Ordering::Relaxed) as usize % LINES.len();
                sukuna_sound_on(LINES[n], &SUKUNA_VOICE_NOW);
            }
        }
        // FUGA's fire burns on where it fell, 8 s from then, as before.
        let fire = (t.kind == F::SukunaFuga && t.done & 2 != 0).then_some((t.at, t.tick + 8_000));
        sukuna_leave(std::mem::take(&mut t.bits), fire);
        *slot = None;
        SUKUNA_PROPS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

fn gojo_asked(fun: u64) -> bool {
    use larp_modmenu::features::FunAction as F;
    [F::GojoBlue, F::GojoRed, F::GojoPurple, F::GojoBlueBlast, F::GojoBlueMax, F::GojoRedPistol, F::GojoRedSmash, F::GojoRedMax, F::GojoTeleport, F::GojoTaunt, F::GojoTakedown, F::GojoDomain, F::GojoDomainFlash]
        .iter()
        .any(|f| fun & 1 << *f as u32 != 0)
}

fn add3(a: [f32; 3], b: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn len3(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// An entity's position (None when the title gives none).
fn position_of(e0: u64, e1: u64) -> Option<[f32; 3]> {
    let (x, y, z) = native(N_COORDS, &[e0, e1, 1]).map(vector)?;
    (x.is_finite() && y.is_finite() && z.is_finite() && (x, y, z) != (0.0, 0.0, 0.0)).then_some([x, y, z])
}

fn gojo_light(at: [f32; 3], (r, g, b): (u8, u8, u8), range: f32, intensity: f32) {
    native(N_LIGHT, &[pack(at[0], at[1]), at[2].to_bits() as u64, r as u64, g as u64, b as u64, range.to_bits() as u64, intensity.max(0.0).to_bits() as u64]);
}

/// The ground's height under (x, y), looked for from `from` down (GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD).
fn ground_below(x: f32, y: f32, from: f32) -> Option<f32> {
    let mut z = 0f32;
    let mut normal = [0f32; 4];
    // SAFETY: the native writes the height and the normal where its third and fourth slots point: ours, alive during
    // the call (as the waypoint teleport calls it).
    let found = native(N_GROUND_Z, &[pack(x, y), from.to_bits() as u64, &mut z as *mut f32 as u64, normal.as_mut_ptr() as u64]).is_some_and(|r| r[0] & 0xFF != 0);
    (found && z.is_finite()).then_some(z)
}

/// A point kept at least `above` metres over the ground under it (the techniques' spheres went under the road when
/// the camera looked down: session 2026-12-04_00-18-09_gojo).
fn over_ground(at: [f32; 3], above: f32) -> [f32; 3] {
    match ground_below(at[0], at[1], at[2] + 30.0) {
        Some(g) if at[2] < g + above => [at[0], at[1], g + above],
        _ => at,
    }
}

/// An explosion: seen and heard (the grenade's, scale 1; the camera shaken only by `shake`: at 1 on every one, the
/// camera went wild during VIOLET's 34, the player, 04/12), or a silent unseen one of `LARP_GOJO_POKE_SCALE`
/// (default 0: no harm) that only makes the characters there fall.
/// A deadly blast neither seen nor heard (a grenade's, unseen and silent, no shake): how passers-by are put down.
fn gojo_put_down(at: [f32; 3]) {
    native(N_EXPLOSION, &[pack(at[0], at[1]), at[2].to_bits() as u64, EXPLOSION_GRENADE, 1.0f32.to_bits() as u64, 0, 1, 0]);
}

fn gojo_boom(at: [f32; 3], seen: bool) {
    gojo_boom_shaking(at, seen, 0.0);
}

fn gojo_boom_shaking(at: [f32; 3], seen: bool, shake: f32) {
    static POKE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    let poke = *POKE.get_or_init(|| std::env::var("LARP_GOJO_POKE_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0));
    let (scale, audible, invisible, shake) = if seen { (1.0f32, 1, 0, shake) } else { (poke, 0, 1, 0.0) };
    native(N_EXPLOSION, &[pack(at[0], at[1]), at[2].to_bits() as u64, EXPLOSION_GRENADE, scale.to_bits() as u64, audible, invisible, shake.to_bits() as u64]);
    if seen {
        gojo_scorch(at, 2.4);
    }
}

/// The heading (degrees, its bits) our drawing of GOJO SATORU is turned to while ROUGE and VIOLET face the view, and
/// until when (`waypoint_clock`): the title's own heading stayed put whatever SET_ENTITY_HEADING and
/// SET_PED_DESIRED_HEADING asked (gojo-test41), so the skeleton read from it is turned about the pelvis instead.
static GOJO_TURN: AtomicU32 = AtomicU32::new(0);
static GOJO_TURN_UNTIL: AtomicU64 = AtomicU64::new(0);
/// The heading the player's skeleton was last seen facing before it was turned (its bits; for the facing log).
static GOJO_SKELETON_HEADING: AtomicU32 = AtomicU32::new(0x7FC0_0000);
/// When it was measured (`waypoint_clock`).
static GOJO_SKELETON_AT: AtomicU64 = AtomicU64::new(0);

/// The heading the player's skeleton faces as drawn, measured within the last 300 ms.
fn gojo_skeleton_heading(now: u64) -> Option<f32> {
    let h = f32::from_bits(GOJO_SKELETON_HEADING.load(Ordering::Relaxed));
    (h.is_finite() && now.saturating_sub(GOJO_SKELETON_AT.load(Ordering::Relaxed)) < 300).then_some(h)
}

/// Our drawing's legs and hands set in the frame of the body as drawn (`scene::body_frame`: metres from the pelvis
/// along its forward, its right, up), and when written (`waypoint_clock`; not used once 300 ms old): TAKE-DOWN's kick,
/// the fighting style's blows (04/12 evening). Right first.
/// Since 05/12 a `larp_modmenu::moves::Pose` (legs, hands, lean, and TAKE-DOWN's flip and move), put on by
/// `moves::apply`.
#[derive(Clone, Copy)]
struct BodyPose {
    pose: larp_modmenu::moves::Pose,
    written: u64,
}
static GOJO_BODY_POSE: std::sync::Mutex<BodyPose> = std::sync::Mutex::new(BodyPose { pose: larp_modmenu::moves::Pose::NONE, written: 0 });

fn gojo_body_pose(legs: [Option<(larp_modmenu::scene::Kick, f32)>; 2], hands: [Option<(larp_modmenu::scene::Grip, f32)>; 2]) {
    gojo_body_pose_leaning(legs, hands, 0.0);
}

fn gojo_body_pose_leaning(legs: [Option<(larp_modmenu::scene::Kick, f32)>; 2], hands: [Option<(larp_modmenu::scene::Grip, f32)>; 2], lean: f32) {
    gojo_body_pose_full(larp_modmenu::moves::Pose { legs, hands, lean, ..larp_modmenu::moves::Pose::NONE });
}

fn gojo_body_pose_full(pose: larp_modmenu::moves::Pose) {
    *GOJO_BODY_POSE.lock().unwrap_or_else(|e| e.into_inner()) = BodyPose { pose, written: waypoint_clock() };
}

/// The heading GOJO SATORU is drawn with now, if a technique turns it.
fn gojo_drawn_heading(now: u64) -> Option<f32> {
    (now < GOJO_TURN_UNTIL.load(Ordering::Relaxed)).then(|| f32::from_bits(GOJO_TURN.load(Ordering::Relaxed))).filter(|h| h.is_finite())
}

/// The heading (degrees, as GET_ENTITY_HEADING: forward is (-sin, cos)) a skeleton faces by its shoulders and hips
/// ([`larp_modmenu::scene::JOINTS`]: 4 and 7 the upper arms, 10 and 14 the thighs), None when they lie on a line
/// seen from above.
fn skeleton_heading(skeleton: &[[f32; 3]]) -> Option<f32> {
    let across = |r: usize, l: usize| -> Option<[f32; 2]> {
        let (a, b) = (skeleton.get(r)?, skeleton.get(l)?);
        let d = [a[0] - b[0], a[1] - b[1]];
        d.iter().all(|v| v.is_finite()).then_some(d)
    };
    let (s, h) = (across(4, 7)?, across(10, 14).unwrap_or([0.0; 2]));
    let right = [s[0] + h[0], s[1] + h[1]];
    if (right[0] * right[0] + right[1] * right[1]).sqrt() < 0.05 {
        return None;
    }
    // Forward is up x right: (-right.y, right.x).
    let forward = [-right[1], right[0]];
    Some((-forward[0]).atan2(forward[1]).to_degrees())
}

/// How fast the skeleton's smoothed heading follows its measure (s): a stride's shoulder swing (about 1 a second) cut by
/// half, a real turn followed within a second (86 % after 0.5 s).
const HEADING_SMOOTH_S: f32 = 0.25;
/// A jump this large (degrees) is taken at once (an animation turned the body round, a cut).
const HEADING_SNAP: f32 = 75.0;

/// The skeleton's heading (degrees) smoothed: the last one and when (`waypoint_clock` ms), the new measure, now. Taken
/// as it is when there is no last one, it is more than 300 ms old, or the jump is over [`HEADING_SNAP`]; else moved
/// towards the measure the shorter way round, by 1 - e^(-dt / [`HEADING_SMOOTH_S`]).
fn smooth_heading(last: Option<(f32, u64)>, measured: f32, now: u64) -> f32 {
    let Some((last, at)) = last.filter(|(l, at)| l.is_finite() && now.saturating_sub(*at) <= 300) else { return measured };
    let delta = (measured - last + 540.0).rem_euclid(360.0) - 180.0;
    if delta.abs() > HEADING_SNAP {
        return measured;
    }
    let k = 1.0 - (-(now.saturating_sub(at) as f32 / 1000.0) / HEADING_SMOOTH_S).exp();
    (last + delta * k + 540.0).rem_euclid(360.0) - 180.0
}

/// `skeleton` turned about its pelvis's vertical from the title's `real` heading to `wanted` (degrees).
fn turn_skeleton(skeleton: &mut [[f32; 3]], real: f32, wanted: f32) {
    let Some(&pivot) = skeleton.first() else { return };
    let (s, c) = (wanted - real).to_radians().sin_cos();
    for j in skeleton.iter_mut() {
        let (x, y) = (j[0] - pivot[0], j[1] - pivot[1]);
        j[0] = pivot[0] + x * c - y * s;
        j[1] = pivot[1] + x * s + y * c;
    }
}

/// The burnt patches left on the ground (the player, 04/12: "quand je lâche un violet sur la route ou sur l'herbe,
/// il faut qu'il y ait un truc de brûlé sur le sol; pareil pour le bleu, rouge"): when made, where (on the ground),
/// how wide. Drawn by us ([`larp_modmenu::scene::ORB_SCORCH`]): the title's grenades left none.
static GOJO_SCORCHES: std::sync::Mutex<Vec<(u64, [f32; 3], f32)>> = std::sync::Mutex::new(Vec::new());
/// How long a patch stays (ms), the last part fading; how many at once (the oldest go first).
const SCORCH_MS: u64 = 120_000;
const SCORCH_FADE_MS: u64 = 30_000;
const SCORCHES_MAX: usize = 24;

/// A burnt patch where a seen blast went off, when the ground is within 6 m under it (none in the air); one already
/// there (within half its width) is made fresh again and a little wider instead.
fn gojo_scorch(at: [f32; 3], radius: f32) {
    let ground = ground_below(at[0], at[1], at[2] + 1.0);
    // Within 6 m (VIOLET flies level: with the ground falling away 24 of its 34 blasts left none at 4 m, gojo-test39).
    let Some(g) = ground.filter(|g| at[2] - g < 6.0 && *g - at[2] < 1.5) else {
        tracing::info!(?at, ?ground, "mod menu: GOJO scorch, none: no ground near under the blast");
        return;
    };
    // Not on water (a black patch floated on a pond's bed, gojo-test36).
    let mut water = f32::NAN;
    // SAFETY: the native writes the height where its third slot points: ours, alive during the call.
    let wet = native(N_WATER_HEIGHT, &[pack(at[0], at[1]), (g + 3.0).to_bits() as u64, &mut water as *mut f32 as u64]).is_some_and(|r| r[0] & 0xFF != 0);
    if wet && water.is_finite() && water > g - 0.3 {
        tracing::info!(?at, g, water, "mod menu: GOJO scorch, none: water");
        return;
    }
    tracing::info!(?at, g, radius, "mod menu: GOJO scorch");
    let now = waypoint_clock();
    let spot = [at[0], at[1], g + 0.04];
    let mut all = GOJO_SCORCHES.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|s| now.saturating_sub(s.0) < SCORCH_MS);
    if let Some(s) = all.iter_mut().find(|s| len3(sub3(s.1, spot)) < s.2 * 0.5) {
        s.0 = now;
        s.2 = (s.2 + 0.3).min(radius * 1.6);
        return;
    }
    if all.len() >= SCORCHES_MAX {
        all.remove(0);
    }
    all.push((now, spot, radius));
}

/// A target given a velocity (and a push of the same direction, for bodies the velocity alone does not move).
fn gojo_throw(e0: u64, e1: u64, v: [f32; 3]) {
    if !v.iter().all(|c| c.is_finite()) {
        return;
    }
    native(N_ACTIVATE_PHYSICS, &[e0, e1]);
    native(N_SET_VELOCITY, &[e0, e1, pack(v[0], v[1]), v[2].to_bits() as u64]);
    // ImpulseNoSpin (3), at the centre, world axes.
    native(N_FORCE, &[e0, e1, 3, pack(v[0], v[1]), v[2].to_bits() as u64, 0, 0, 0, 0, 0, 0, 0, 1]);
}

/// The characters and vehicles within `radius` of `around`: (handle, position, vehicle), the nearest first, at most
/// `most`; never the player, its vehicle or its guards.
fn gojo_targets(c0: u64, c1: u64, around: [f32; 3], radius: f32, most: usize) -> Vec<((u64, u64), [f32; 3], bool)> {
    let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mine = native(N_VEHICLE_OF, &[c0, c1, 0]).map(|r| (r[0], r[1])).filter(|v| v.0 | v.1 != 0);
    let mut out: Vec<((u64, u64), [f32; 3], bool)> = Vec::new();
    let sukuna = larp_modmenu::features::sukuna_skin() || larp_modmenu::features::goku_skin();
    for h in character_pool() {
        if h == (c0, c1) || guards.contains(&h) {
            continue;
        }
        let Some(p) = position_of(h.0, h.1) else { continue };
        if len3(sub3(p, around)) > radius {
            continue;
        }
        // SKIN SUKUNA locks on the living only (the player, 11/12: combos and shrines took bodies, and 17 bodies
        // round him filled the 48 nearest Mahoraga looked through).
        if sukuna && native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF != 0) {
            continue;
        }
        match native(N_VEHICLE_OF, &[h.0, h.1, 0]).map(|r| (r[0], r[1])).filter(|v| v.0 | v.1 != 0) {
            Some(v) if Some(v) != mine && !out.iter().any(|(o, _, _)| *o == v) => {
                if let Some(vp) = position_of(v.0, v.1) {
                    out.push((v, vp, true));
                }
            }
            Some(_) => {}
            None => out.push((h, p, false)),
        }
    }
    out.sort_by(|a, b| len3(sub3(a.1, around)).total_cmp(&len3(sub3(b.1, around))));
    out.truncate(most);
    out
}

const VEHICLE_TYPE: u32 = 2;

/// [`gojo_targets`] and the vehicles nobody is in (parked, left), from the vehicle pool: their places read in memory,
/// a handle given only to the nearest (as [`gojo_objects`]). The player, 04/12: "le bleu n'attire pas tous les
/// véhicules" (the characters' pool alone gave only those with someone inside).
fn gojo_reach_targets(c0: u64, c1: u64, around: [f32; 3], radius: f32, most: usize) -> Vec<((u64, u64), [f32; 3], bool)> {
    let mut out = gojo_targets(c0, c1, around, radius, most);
    let mine = native(N_VEHICLE_OF, &[c0, c1, 0]).map(|r| (r[0], r[1])).filter(|v| v.0 | v.1 != 0);
    let mut near: Vec<(usize, [f32; 3])> = pool_addresses(VEHICLE_TYPE)
        .into_iter()
        .filter_map(|a| entity_place(a).map(|p| (a, p)))
        .filter(|(_, p)| len3(sub3(*p, around)) <= radius)
        .collect();
    near.sort_by(|a, b| len3(sub3(a.1, around)).total_cmp(&len3(sub3(b.1, around))));
    near.truncate(most);
    for (address, p) in near {
        let Some(h) = handle_of(address) else { continue };
        if h == (c0, c1) || Some(h) == mine || out.iter().any(|(o, _, _)| *o == h) {
            continue;
        }
        if native(N_IS_VEHICLE, &[h.0, h.1]).is_none_or(|r| r[0] & 0xFF == 0) {
            continue;
        }
        out.push((h, p, true));
    }
    out.sort_by(|a, b| len3(sub3(a.1, around)).total_cmp(&len3(sub3(b.1, around))));
    out.truncate(most);
    out
}

/// What BLEU's pulls are multiplied by (the player, 04/12: "la puissance d'attraction, fois double", every BLEU).
const BLUE_POWER: f32 = 2.0;

/// BLEU pulls the characters and vehicles within this (m; 35 before the player's "up" of 04/12), the props within
/// the second; ROUGE throws those ahead within the third.
const BLUE_REACH: f32 = 60.0;
const BLUE_PROP_REACH: f32 = 45.0;
const RED_REACH: f32 = 75.0;

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The props (the object pool) within `radius` of `around`, the nearest first, at most `most`: neither those held or
/// carried (attached: the weapons in hands) nor those within 2 m of the player. Their places are read in memory and
/// only the nearest are given a script handle: making one for each of the pool's objects stopped the title on a
/// breakpoint in its handle maker (session 2026-12-04_02-19-44_gojo-up, RVA 0x2A6520's callee).
fn gojo_objects(around: [f32; 3], radius: f32, most: usize, player: [f32; 3]) -> Vec<((u64, u64), [f32; 3])> {
    let mut near: Vec<(usize, [f32; 3])> = pool_addresses(OBJECT_TYPE)
        .into_iter()
        .filter_map(|a| entity_place(a).map(|p| (a, p)))
        .filter(|(_, p)| len3(sub3(*p, around)) <= radius && len3(sub3(*p, player)) >= 2.0)
        .collect();
    near.sort_by(|a, b| len3(sub3(a.1, around)).total_cmp(&len3(sub3(b.1, around))));
    near.truncate(most);
    let mut out: Vec<((u64, u64), [f32; 3])> = Vec::new();
    for (address, p) in near {
        let Some(h) = handle_of(address) else { continue };
        if native(N_ATTACHED, &[h.0, h.1]).is_none_or(|r| r[0] & 0xFF != 0) {
            continue;
        }
        out.push((h, p));
    }
    out
}

/// An entity's place read in its memory (VIper's layout of this build: +0x70 x and y within a 32 m cell, z, then the
/// cell's two i16), when it is in the world (+0xA4 not 0x7FFE) with a physics instance (+0x38): what can be moved.
fn entity_place(address: usize) -> Option<[f32; 3]> {
    let (mut b, mut inst, mut slot) = ([0u8; 16], [0u8; 8], [0u8; 4]);
    if !read(address + 0x70, &mut b) || !read(address + 0x38, &mut inst) || !read(address + 0xA4, &mut slot) {
        return None;
    }
    if u64::from_le_bytes(inst) == 0 || u32::from_le_bytes(slot) & 0xFFFE == 0x7FFE {
        return None;
    }
    let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let cell = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]) as f32 * 32.0;
    let p = [f(0) + cell(12), f(4) + cell(14), f(8)];
    p.iter().all(|c| c.is_finite() && c.abs() < 1.0e5).then_some(p)
}

/// A silent, unseen grenade blast of `scale` that knocks the characters there down (their bodies then follow the
/// velocities given); 0: none.
fn gojo_poke(at: [f32; 3], scale: f32) {
    if scale > 0.0 {
        native(N_EXPLOSION, &[pack(at[0], at[1]), at[2].to_bits() as u64, EXPLOSION_GRENADE, scale.to_bits() as u64, 0, 1, 0]);
    }
}

/// Whether passer-by `h` may get another knock-down blast (`knocked`: one entry a blast so far): not dead (the dead
/// never ragdoll), at most 3 each and 48 in all (16 left the others standing, unmoved: the player, 04/12, "un bleu
/// n'attire pas les piétons").
fn may_knock(knocked: &[(u64, u64)], h: (u64, u64)) -> bool {
    knocked.len() < 48 && knocked.iter().filter(|k| **k == h).count() < 3 && native(N_DEAD, &[h.0, h.1]).is_none_or(|r| r[0] & 0xFF == 0)
}

/// `LARP_GOJO_KNOCK` (0 to 1, default 0.15): the scale of the blasts that knock the passers-by down for BLEU and
/// ROUGE (standing, they ignored the pull: the player, 04/12).
fn blue_poke() -> f32 {
    static SCALE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *SCALE.get_or_init(|| std::env::var("LARP_GOJO_KNOCK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.15f32).clamp(0.0, 1.0))
}

/// The techniques' times (ms from the start of their sound).
#[derive(Clone, Copy, Debug, PartialEq)]
struct GojoTimes {
    /// The moment in bleu.wav (`bleu=`): BLEU's crush before the swap, BLEU MAX's burst since (04/12 evening).
    blue: u64,
    /// The moment in bleu-max.wav (`bleu_max=`): BLEU's crush since the swap.
    blue_max: u64,
    /// ROUGE's shot.
    red: u64,
    /// ROUGE after its shot, its blast's pushes and light until the hand comes down (`rouge_fin=`, the end in the
    /// sound; 06/12: the player's aka1.wav, 1.47 s with its shot at 0.38 s, the technique shortened with it).
    red_after: u64,
    /// VIOLET's launch.
    purple: u64,
    /// VIOLET's blue born (the "Ao" said), its red born (the "Aka"), the hands meeting before the face (the fusion's
    /// start); within the charge, in that order.
    ao: u64,
    aka: u64,
    fusion: u64,
}

/// Ours by default (our sounds are made on them); a `temps.txt` in the sounds' folder, one `key=ms` a line (`bleu`,
/// `rouge`, `violet`; for VIOLET also `violet_bleu`, `violet_rouge`, `violet_fusion`), puts the hand signs on the
/// player's own sounds. VIOLET's marks not given follow its launch as ours do (100, 100, 900 of 2400).
fn parse_gojo_times(text: &str) -> GojoTimes {
    let mut t = GojoTimes { blue: BLUE_MS, blue_max: BLUE_LONG_MS, red: RED_CHARGE_MS, red_after: RED_MS, purple: PURPLE_CHARGE_MS, ao: 0, aka: 0, fusion: 0 };
    let (mut ao, mut aka, mut fusion, mut red_end) = (None, None, None, None);
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let Ok(ms) = v.trim().parse::<u64>() else { continue };
        match k.trim() {
            "bleu" => t.blue = ms.clamp(1_000, 8_000),
            "bleu_max" => t.blue_max = ms.clamp(1_000, 20_000),
            "rouge" => t.red = ms.clamp(300, 4_000),
            "rouge_fin" => red_end = Some(ms),
            // Up to 25 s: the player's Hollow Purple, from the anime, launches at 15 s (04/12).
            "violet" => t.purple = ms.clamp(800, 25_000),
            "violet_bleu" => ao = Some(ms),
            "violet_rouge" => aka = Some(ms),
            "violet_fusion" => fusion = Some(ms),
            _ => {}
        }
    }
    // At least the blast's pushes (500 ms) and its four explosions (400 ms) after the shot.
    if let Some(end) = red_end {
        t.red_after = end.saturating_sub(t.red).clamp(600, 3_000);
    }
    let of = |ours: u64| ours * t.purple / PURPLE_CHARGE_MS;
    t.fusion = fusion.unwrap_or(of(900)).min(t.purple.saturating_sub(300));
    t.ao = ao.unwrap_or(of(100)).min(t.fusion);
    t.aka = aka.unwrap_or(of(100)).min(t.fusion);
    t
}

fn gojo_times_all() -> GojoTimes {
    static TIMES: std::sync::OnceLock<GojoTimes> = std::sync::OnceLock::new();
    *TIMES.get_or_init(|| {
        let text = std::env::var_os("LARP_GOJO_SOUNDS").and_then(|d| std::fs::read_to_string(std::path::Path::new(&d).join("temps.txt")).ok());
        let t = parse_gojo_times(text.as_deref().unwrap_or(""));
        if text.is_some() {
            tracing::info!(times = ?t, "mod menu: GOJO times from temps.txt");
        }
        t
    })
}

/// BLEU's crush (in bleu-max.wav since the swap), ROUGE's shot, VIOLET's launch ([`GojoTimes`]).
fn gojo_times() -> (u64, u64, u64) {
    let t = gojo_times_all();
    (t.blue_max, t.red, t.purple)
}

/// The passers-by a technique touched, looked at once it has ended (when, who): any dead, GOJO says a line.
static GOJO_KILLS: std::sync::Mutex<Option<(u64, Vec<(u64, u64)>)>> = std::sync::Mutex::new(None);
static GOJO_LAST_LINE: AtomicU64 = AtomicU64::new(0);

fn gojo_kill_pending() -> bool {
    GOJO_KILLS.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The player's protection kept a while after a technique (04/12, session 2026-12-04_04-05-01_gojo-video1: BLEU
/// RAPIDE's explosion set a parked car on fire, which blew up 2 s after the end and killed the player): when it is
/// given back (ms), and what to give back (invincible and damageable, ragdoll). A new technique takes it over.
const GOJO_GRACE_MS: u64 = 5_000;
static GOJO_UNGUARD: std::sync::Mutex<Option<(u64, bool, bool)>> = std::sync::Mutex::new(None);

fn gojo_unguard_pending() -> bool {
    GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The protection given back once its grace is over (not while INFINI GOJO, GOD MODE or PAS DE RAGDOLL hold it).
fn gojo_unguard_check(now: u64, c0: u64, c1: u64, god: bool, no_ragdoll: bool) {
    let mut pending = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner());
    let Some((due, protected, no_fall)) = *pending else { return };
    if now < due {
        return;
    }
    *pending = None;
    let infinity = GOJO_INFINITY_ON.load(Ordering::Relaxed);
    if protected && !god && !infinity {
        native(N_INVINCIBLE, &[c0, c1, 0]);
        native(N_CAN_BE_DAMAGED, &[c0, c1, 1]);
    }
    if no_fall && !no_ragdoll && !infinity && !skin_guard_ragdoll() {
        native(N_CAN_RAGDOLL, &[c0, c1, 1]);
    }
    tracing::info!("mod menu: GOJO protection given back after its grace");
}

fn gojo_kill_check(now: u64) {
    let mut pending = GOJO_KILLS.lock().unwrap_or_else(|e| e.into_inner());
    let Some((due, peds)) = pending.as_ref() else { return };
    // One sound at a time: the line waits for the technique's sound to end. Since 06/12 never over a technique or
    // another sound (the player's clip of 01:54: DOMAINE 0.2's line, kept 20 s, came over the next Domain's 1205 after
    // the 20 s of waiting and the line was said in the middle of it): still waiting after 20 s, it is not said.
    if now < *due || gojo_active() || gojo_sound_busy() || gojo_shot_held() {
        if now > *due + 20_000 {
            *pending = None;
            tracing::info!("mod menu: GOJO's line given up (a technique or a sound all along)");
        }
        return;
    }
    let dead = peds.iter().filter(|h| native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF != 0)).count();
    *pending = None;
    drop(pending);
    // Not more than one line every 6 s; after any attack since 06/12 (only after the dead before).
    if now.saturating_sub(GOJO_LAST_LINE.load(Ordering::Relaxed)) > 6_000 {
        GOJO_LAST_LINE.store(now, Ordering::Relaxed);
        let line = gojo_line(now);
        tracing::info!(dead, line = ?line, "mod menu: GOJO's line after the dead");
    }
}

/// One of the player's lines (`repliques\*.wav` or `.mp3` in the sounds' folder), picked by the clock, never the last
/// one twice running; played. Its name, or None.
fn gojo_line(now: u64) -> Option<String> {
    static LAST: AtomicU64 = AtomicU64::new(u64::MAX);
    let dir = std::path::PathBuf::from(std::env::var_os("LARP_GOJO_SOUNDS")?).join("repliques");
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("mp3")))
        .collect();
    files.sort();
    if files.is_empty() {
        return None;
    }
    let mut i = (now.wrapping_mul(2_654_435_761) >> 7) as usize % files.len();
    if files.len() > 1 && i as u64 == LAST.load(Ordering::Relaxed) {
        i = (i + 1) % files.len();
    }
    LAST.store(i as u64, Ordering::Relaxed);
    let name = files[i].file_name().map(|n| n.to_string_lossy().into_owned());
    gojo_play(files[i].clone());
    GOJO_SOUND_SOFT.store(GOJO_SOUND_NOW.load(Ordering::Relaxed), Ordering::Relaxed);
    name
}

fn gojo_step(fun: u64, c0: u64, c1: u64, god: bool, no_ragdoll: bool) {
    use larp_modmenu::features::FunAction as F;
    let now = waypoint_clock();
    gojo_doom_step(now);
    gojo_kill_check(now);
    gojo_unguard_check(now, c0, c1, god, no_ragdoll);
    if !GOJO_RUNNING.load(Ordering::Relaxed) {
        land_watch_step(c0, c1, now);
    }
    let mut slot = GOJO.lock().unwrap_or_else(|e| e.into_inner());
    if gojo_asked(fun) && slot.is_none() {
        const KINDS: [(F, u8); 13] = [
            (F::GojoPurple, 3),
            (F::GojoRed, 2),
            (F::GojoBlue, 1),
            (F::GojoBlueBlast, 4),
            (F::GojoBlueMax, 5),
            (F::GojoRedPistol, 6),
            (F::GojoRedSmash, 7),
            (F::GojoRedMax, 8),
            (F::GojoTeleport, 9),
            (F::GojoTaunt, 10),
            (F::GojoTakedown, 11),
            (F::GojoDomain, 12),
            (F::GojoDomainFlash, 13),
        ];
        let kind = KINDS.iter().find(|(f, _)| fun & 1 << *f as u32 != 0).map_or(1, |k| k.1);
        let (Some(p), Some((_, (dx, dy, dz)))) = (position_of(c0, c1), shown_view()) else { return };
        // Along the view, but never downwards (looking slightly down put the spheres under the road): level, or up
        // when the camera looks up.
        let dz = dz.max(0.0);
        let n = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
        let dir = [dx / n, dy / n, dz / n];
        // The character's position is its pelvis: the chest 0.5 m above, the hands' height 0.3 m; VIOLET's hands
        // within reach before the chest.
        let at = match kind {
            1 => over_ground(add3([p[0], p[1], p[2] + 0.8], dir, 8.0), 1.6),
            2 => add3([p[0], p[1], p[2] + 0.5], dir, 2.0),
            3 => add3([p[0], p[1], p[2] + 0.42], dir, 0.55),
            _ => p,
        };
        // The one aimed at (TAKE-DOWN, the Domain), the second point.
        let flat_dir = norm3([dir[0], dir[1], 0.0]);
        let target = match kind {
            11 => gojo_pick(c0, c1, p, flat_dir, 10.0),
            // The Domain's two ways (the video's WITH TARGET and WITHOUT TARGET): a target only when aimed at or
            // straight ahead within 12 m; any passer-by ahead within 30 m made it always the first, the beat-down and
            // its Hollow Purple never seen in a street.
            // The one the camera looks at (the body stands any way round once still: a foe 2 m off at its side
            // was left out, gojo-test12), or the one aimed at; else none and the beat-down.
            12 => {
                // Chosen here among those within 12 m seen within 25 degrees of the middle of the screen, from the
                // camera (from the player, a foe 2 m off at its side, right in the view, was out of the cone:
                // gojo-test15; gojo_pick's best ahead could also be one outside it, then refused).
                let (eye, look) = shown_view().map_or((p, flat_dir), |((x, y, z), d)| ([x, y, z], norm3([d.0, d.1, 0.0])));
                gojo_aimed(c0, c1).or_else(|| {
                    gojo_targets(c0, c1, p, 12.0, 30)
                        .into_iter()
                        .filter(|(h, _, vehicle)| !vehicle && native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0))
                        .filter_map(|(h, tp, _)| {
                            let to = sub3(tp, eye);
                            let d = (to[0] * to[0] + to[1] * to[1]).sqrt().max(0.01);
                            let along = (to[0] * look[0] + to[1] * look[1]) / d;
                            (along > 0.9).then_some((h, d * (2.0 - along)))
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|x| x.0)
                })
                // Else the one at the player's side, within 3 m (one fighting it, 1.9 m off at the screen's edge, was
                // left out and the beat-down went on through the houses round, gojo-test20).
                .or_else(|| {
                    gojo_targets(c0, c1, p, 3.0, 4)
                        .into_iter()
                        .find(|(h, _, vehicle)| !vehicle && native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0))
                        .map(|x| x.0)
                })
            }
            _ => None,
        };
        if kind == 11 && target.is_none() {
            tracing::info!("mod menu: GOJO TAKE-DOWN: nobody within 10 m");
            return;
        }
        // The Domain's target held from the cast, INFINI's push off: thrown 10 m/s during the sign, it was frozen in
        // mid-air 2 m off at the flash, out of the hand's reach (gojo-test22). Let go by gojo_release at the end.
        if kind == 12 {
            // With a target, the 1205 sequence (39.2 s) and a margin.
            GOJO_HOLDING.store(waypoint_clock() + if target.is_some() { 41_000 } else { 25_000 }, Ordering::Relaxed);
            if let Some(h) = target {
                native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
                native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
            }
        }
        let dir = match target.and_then(|h| position_of(h.0, h.1)) {
            Some(tp) if kind == 11 => norm3([tp[0] - p[0], tp[1] - p[1], 0.0]),
            _ if kind >= 7 => flat_dir,
            _ => dir,
        };
        let aux = match kind {
            // At least 12 m away (looking down put it 6 m from the player, its explosion beside a car: 04/12).
            4 => gojo_aim_point(c0, c1, 45.0)
                .filter(|a| len3([a[0] - p[0], a[1] - p[1], 0.0]) >= 12.0)
                .map(|a| over_ground(a, 1.0))
                .unwrap_or_else(|| over_ground(add3([p[0], p[1], p[2] + 0.8], dir, 35.0), 1.0)),
            5 => over_ground(add3([p[0], p[1], p[2] + 0.6], dir, 7.0), 3.0),
            7 => [p[0], p[1], ground_below(p[0], p[1], p[2] + 1.0).unwrap_or(p[2] - 1.0)],
            9 => gojo_teleport_to(c0, c1, p),
            _ => p,
        };
        // The Domain with a target on the player's own 1205.wav (06/12), without one on domaine.wav as before.
        // TAKE-DOWN on one of its two sounds, taken by the clock (06/12, the player: "faut pas qu'il soit le principal,
        // faut que ça change entre sons"): takedown.wav or takedown-2.wav (his takedown.mp3).
        let sound = match kind {
            12 if target.is_some() => DOMAIN_TARGET_SOUND,
            11 if (now / 7) % 2 == 1 => TAKEDOWN_SECOND_SOUND,
            _ => GOJO_SOUNDS[kind as usize],
        };
        gojo_sound(sound);
        // The player kept whole while it runs: its own explosions near it (a grace still pending: this one gives it back).
        let grace = GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()).take();
        let protected = !god || grace.is_some_and(|g| g.1);
        if protected {
            native(N_INVINCIBLE, &[c0, c1, 1]);
            native(N_CAN_BE_DAMAGED, &[c0, c1, 0]);
        }
        let no_fall = !no_ragdoll || grace.is_some_and(|g| g.2);
        if no_fall {
            native(N_CAN_RAGDOLL, &[c0, c1, 0]);
        }
        let slowed = kind == 3 && !larp_modmenu::features::on(larp_modmenu::Feature::SlowMotion);
        if slowed {
            native(N_TIME_SCALE, &[0.45f32.to_bits() as u64]);
        }
        // On foot, held where it stands while it casts (`LARP_GOJO_HOLD=0`: free, as before 04/12).
        let (_, _, purple_charge) = gojo_times();
        // BLEU and ROUGE in all their forms leave the player free to walk and run (the player, 04/12: "pour toutes
        // les attaques bleu et rouge je puisse marcher courir"); turned once to where it casts, then its own.
        let hold = match kind {
            k if gojo_walks(k) => 0,
            3 => purple_charge + 400,
            10 => 1_300,
            // DOMAINE 0.2 held through its sign until its flash (06/12: 2.9 s into its new sound).
            13 => 3_200,
            // TAKE-DOWN holds the player itself (frozen only, never standing still with it: both together left it
            // floating; the player's session gojo-joueur4: 1 m over the ground after each TAKE-DOWN, "il veut pas
            // tomber").
            11 => 0,
            // Held through the Domain (the beat-down moves it itself; on its sound since 04/12 night); with a target,
            // through the 1205 sequence (06/12) until the world is back.
            12 if target.is_some() => 39_000,
            12 => 21_000,
            // ROUGE FRAPPE held while it charges the red on its shout (06/12), then it moves the player itself; so does
            // TELEPORTATION.
            7 => 900,
            _ => 0,
        };
        let on_foot = native(N_VEHICLE_OF, &[c0, c1, 0]).is_some_and(|r| r[0] | r[1] == 0);
        let mode = gojo_hold_mode();
        let frozen = hold > 0 && on_foot && mode != 1;
        if frozen {
            native(N_SET_VELOCITY, &[c0, c1, 0, 0]);
            if mode != 2 {
                native(N_STAND_STILL, &[c0, c1, hold.min(STILL_PIECE_MS)]);
            }
            if mode != 3 {
                native(N_FREEZE_POSITION, &[c0, c1, 1]);
            }
        }
        if gojo_walks(kind) && on_foot {
            let heading = (-flat_dir[0]).atan2(flat_dir[1]).to_degrees().to_bits() as u64;
            native(N_SET_HEADING, &[c0, c1, heading]);
            native(N_DESIRED_HEADING, &[c0, c1, heading]);
        }
        tracing::info!(technique = GOJO_NAMES[kind as usize], at = ?at, dir = ?dir, aux = ?aux, target = target.is_some(), "mod menu: GOJO technique");
        *slot = Some(Technique { kind, start: now, at, dir, next: now, next_boom: now, protected, no_fall, slowed, seen: Vec::new(), pushes: 0, booms: 0, burst: false, scatter: 0, frozen, hold: if frozen { hold } else { 0 }, still: now + 250, peds: Vec::new(), props: 0, knocked: Vec::new(), target, aux, stage: 0, mark: 0, shots: Vec::new(), held_peds: if kind == 12 { target.into_iter().collect() } else { Vec::new() }, clock: None, swept: None, home: None, shot: 0, snaps: 0, black: false });
        GOJO_RUNNING.store(true, Ordering::Relaxed);
    }
    let Some(t) = slot.as_mut() else {
        GOJO_RUNNING.store(false, Ordering::Relaxed);
        return;
    };
    let age = now.saturating_sub(t.start);
    let tick = now >= t.next;
    let (blue_ms, red_charge, purple_charge) = gojo_times();
    // On foot, the character kept turned to where it casts (heading: forward is (-sin, cos)), so that the gestures of
    // our model go ahead of it: its heading and the heading it wants, every pass (once, it turned back). Held, only
    // while held, and its position frozen again (turned every pass while it ran, it threw the camera about: the
    // player, 04/12); free, as before.
    let held = t.frozen && age < t.hold;
    if t.frozen && !held {
        gojo_free(c0, c1);
        t.frozen = false;
    }
    // TAKE-DOWN back on the ground (stage 5 on) leaves the player its own at once: turned every pass until the burst
    // (up to 1.5 s more), it could neither walk nor turn ("bloqué pendant quelques secondes", the player, 05/12).
    let landed = t.kind == 11 && t.stage >= 5;
    if held || (!t.frozen && t.hold == 0 && !t.burst && !landed && !gojo_walks(t.kind) && native(N_VEHICLE_OF, &[c0, c1, 0]).is_some_and(|r| r[0] | r[1] == 0)) {
        let heading = (-t.dir[0]).atan2(t.dir[1]).to_degrees().to_bits() as u64;
        native(N_SET_HEADING, &[c0, c1, heading]);
        native(N_DESIRED_HEADING, &[c0, c1, heading]);
        let mode = gojo_hold_mode();
        if held {
            if mode != 3 {
                native(N_FREEZE_POSITION, &[c0, c1, 1]);
            }
            if now >= t.still && mode != 2 {
                t.still = now + 250;
                native(N_STAND_STILL, &[c0, c1, (t.hold - age).min(STILL_PIECE_MS)]);
            }
        }
    }
    // VIOLET until its launch and ROUGE until its shot: the cast follows where the camera looks and the body is turned
    // to it every pass, then kept so through ROUGE's shot (the player, 04/12: VIOLET's character turned 90 degrees as
    // he looked round during its 18 s, "il faut qu'il reste fixe là où je regarde, que je le voie de dos"; ROUGE aimed
    // ahead with its arms behind him, the body still turned the way it walked).
    let (follow, turn) = match t.kind {
        3 => (purple_charge, purple_charge),
        2 => (red_charge, red_charge + 600),
        _ => (0, 0),
    };
    if age < turn && native(N_VEHICLE_OF, &[c0, c1, 0]).is_some_and(|r| r[0] | r[1] == 0) {
        if age < follow {
            if let (Some(p), Some((_, (dx, dy, dz)))) = (position_of(c0, c1), shown_view()) {
                let n = (dx * dx + dy * dy + dz.max(0.0) * dz.max(0.0)).sqrt().max(1e-6);
                if (dx * dx + dy * dy).sqrt() / n > 0.2 {
                    t.dir = [dx / n, dy / n, dz.max(0.0) / n];
                    t.at = if t.kind == 3 { add3([p[0], p[1], p[2] + 0.42], t.dir, 0.55) } else { add3([p[0], p[1], p[2] + 0.5], t.dir, 2.0) };
                }
            }
        }
        let wanted = (-t.dir[0]).atan2(t.dir[1]).to_degrees();
        native(N_SET_HEADING, &[c0, c1, wanted.to_bits() as u64]);
        native(N_DESIRED_HEADING, &[c0, c1, wanted.to_bits() as u64]);
        // The title kept its own heading (gojo-test41: 3 degrees against -53.5 asked, through all of ROUGE and VIOLET):
        // our drawing is turned to it instead (`gojo_drawn_heading`).
        GOJO_TURN.store(wanted.to_bits(), Ordering::Relaxed);
        GOJO_TURN_UNTIL.store(now + 200, Ordering::Relaxed);
        // Twice a second: the heading it really has against the one given and the view's (gojo-test40: its face seen
        // during ROUGE; which of the three disagrees).
        static FACING_LOG: AtomicU64 = AtomicU64::new(0);
        if now >= FACING_LOG.load(Ordering::Relaxed) {
            FACING_LOG.store(now + 500, Ordering::Relaxed);
            let real = native(N_HEADING, &[c0, c1]).map_or(f32::NAN, |r| f32::from_bits(r[0] as u32));
            let view = shown_view().map_or(f32::NAN, |(_, (dx, dy, _))| (-dx).atan2(dy).to_degrees());
            let skeleton = f32::from_bits(GOJO_SKELETON_HEADING.load(Ordering::Relaxed));
            tracing::info!(technique = GOJO_NAMES[t.kind as usize], age, follow, turn, wanted, real, skeleton, view, "mod menu: GOJO facing");
        }
    }
    // TAKE-DOWN and the Domain with a target: our drawing turned to the one it faces (the title keeps its own heading).
    // (The Domain with a target from its cast since 06/12: its close shots on the face filmed the back of the head.)
    if (t.kind == 11 && t.stage >= 1 && !t.burst) || (t.kind == 12 && t.target.is_some() && t.scatter == 0) {
        // TAKE-DOWN's strike: the spinning kick's turn and a quarter, the punch's turn into it (05/12, `moves`).
        let spin = if t.kind == 11 { larp_modmenu::moves::strike(takedown_kind(), age).spin } else { 0.0 };
        let wanted = (-t.dir[0]).atan2(t.dir[1]).to_degrees() + spin;
        GOJO_TURN.store(wanted.to_bits(), Ordering::Relaxed);
        GOJO_TURN_UNTIL.store(now + 200, Ordering::Relaxed);
    }
    // BLEU, ROUGE and their forms: our drawing turned to where the technique goes while an arm gesture is on, and
    // ROUGE FRAPPE all through its jump (06/12, the player: "le rouge qui est à gauche mais il le donne du bras droit
    // […] faut trouver une manière de fixer qui fait tout du bras droit", "les bras qui peuvent aller derrière soi";
    // walking towards the camera, the gestures went where the camera looked, behind the body). The orb then always
    // stands before the drawing, the right arm reaching it on its own side.
    if gojo_walks(t.kind) || t.kind == 7 {
        let own_turn = t.kind == 2 && age < turn;
        let arm_on = GOJO_POSE.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p.is_some_and(|(_, w)| w > 0.05));
        if !own_turn && (arm_on || t.kind == 7) {
            let aim = match t.kind {
                6 => shown_view().map(|(_, d)| [d.0, d.1]),
                1 => position_of(c0, c1).map(|p| [t.at[0] - p[0], t.at[1] - p[1]]).filter(|d| d[0].hypot(d[1]) > 1.5),
                _ => None,
            }
            .unwrap_or([t.dir[0], t.dir[1]]);
            if aim[0].hypot(aim[1]) > 1e-3 {
                let wanted = (-aim[0]).atan2(aim[1]).to_degrees();
                GOJO_TURN.store(wanted.to_bits(), Ordering::Relaxed);
                GOJO_TURN_UNTIL.store(now + 200, Ordering::Relaxed);
            }
        }
    }
    let mut done = false;
    use larp_modmenu::scene::{Grip, HAND_CLASP, HAND_CLAW, HAND_CROSS, HAND_FIST, HAND_GUN, HAND_OPEN, HAND_POINT, HandPose, ORB_BLUE, ORB_ARC, ORB_FLASH, ORB_FLOATS, ORB_LINES, ORB_PURPLE, ORB_RED, ORB_RING, ORB_STREAKS, ORB_VOID, track};
    let mut orbs: Vec<[f32; ORB_FLOATS]> = Vec::new();
    let secs = age as f32 / 1000.0;
    // A glow: centre, radius, colour, strength, look; `ring` gives a flat one across that axis.
    // A look's own value for the next shapes (06/12: ARC's seed, VOID's eclipse size), set through `shape_own!`.
    let own = std::cell::Cell::new(0.0f32);
    let mut shape = |at: [f32; 3], radius: f32, (r, g, b): (f32, f32, f32), strength: f32, look: f32, spin: f32, ring: Option<[f32; 3]>| {
        if radius > 0.005 && strength > 0.0 {
            // The Domain's looks take the axis without being flattened (the eclipse's, the streaks' direction).
            // LINES: an upright shell, LINES_TALL times as high as it is wide (a character's shape).
            let (flat, axis) = ring.map_or((1.0, [0.0; 3]), |a| (if look == ORB_LINES { LINES_TALL } else if look >= ORB_VOID { 1.0 } else { 0.06 }, a));
            orbs.push([at[0], at[1], at[2], radius, r, g, b, strength, look, secs * spin, flat, own.get(), axis[0], axis[1], axis[2], 0.0]);
        }
    };
    macro_rules! shape_own {
        ($w:expr, $($arg:expr),+ $(,)?) => {{
            own.set($w);
            shape($($arg),+);
            own.set(0.0);
        }};
    }
    // TELEPORTATION's black strokes (the player's picture, 04/12), `k` how far they came down (0 to 1): on the
    // character, not on the screen (the player, 04/12 evening): an upright shell round its body (LINES_RADIUS across,
    // LINES_TALL times that high), its pelvis at the middle, the strokes hanging over it from above its head.
    macro_rules! lines {
        ($k:expr, $seed:expr) => {{
            let k: f32 = $k;
            if k > 0.002 {
                if let Some(p) = position_of(c0, c1) {
                    shape([p[0], p[1], p[2] + 0.1], LINES_RADIUS, (k, $seed, 0.0), 1.0, ORB_LINES, 1.0, Some([0.0, 0.0, 1.0]));
                }
            }
        }};
    }
    let seed = (t.start % 89) as f32 / 89.0;
    // The character's frame now (it may walk): its pelvis, the flat forward of the technique, its right, its shoulders.
    let body = position_of(c0, c1).unwrap_or([t.at[0], t.at[1], t.at[2] - 0.5]);
    let up = [0.0f32, 0.0, 1.0];
    // Its forward as it really stands (GET_ENTITY_HEADING): the gestures go before the body whichever way it turned.
    // Along the cast's direction, a character that had not turned (the camera looking behind it) put its arms behind
    // its back, and one running another way had its arm thrown about (the player, 04/12).
    // While ROUGE and VIOLET turn the drawing to the view, the heading it is drawn with.
    let ahead = gojo_drawn_heading(now)
        .or_else(|| gojo_skeleton_heading(now))
        .or_else(|| native(N_HEADING, &[c0, c1]).map(|r| f32::from_bits(r[0] as u32)))
        .map(f32::to_radians)
        .filter(|a| a.is_finite())
        .map_or(norm3([t.dir[0], t.dir[1], 0.0]), |a| [-a.sin(), a.cos(), 0.0]);
    let right = [ahead[1], -ahead[0], 0.0];
    // A direction kept before the body (at most about 70 degrees off its forward, its height kept): walking away from
    // where it cast, an arm aimed back at it went behind the back.
    let front = |d: [f32; 3]| -> [f32; 3] {
        let flat = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if flat < 1e-3 || (d[0] * ahead[0] + d[1] * ahead[1]) / flat >= 0.35 {
            return d;
        }
        let side = if d[0] * right[0] + d[1] * right[1] >= 0.0 { 0.937 } else { -0.937 };
        norm3([(ahead[0] * 0.35 + right[0] * side) * flat, (ahead[1] * 0.35 + right[1] * side) * flat, d[2]])
    };
    let left = [-right[0], -right[1], 0.0];
    let shoulder_r = add3(add3(body, up, 0.42), right, 0.19);
    let shoulder_l = add3(add3(body, up, 0.42), right, -0.19);
    let down = [0.0f32, 0.0, -1.0];
    // A hand's grip: where its joint goes, where its fingers point, which way its palm faces, its sign.
    let grip = |at: [f32; 3], fingers: [f32; 3], palm: [f32; 3], hand: HandPose| Grip { at, fingers: norm3(fingers), palm: norm3(palm), hand: Some(hand) };
    // Where ROUGE's red point sits for a grip held with the index straight: 23 cm out from the hand joint (19 before)
    // and 4.5 cm to the index's side, up from the fingers' line (the player, 10/12, the finger gun of X: "le rouge est
    // en bas", "relève-le un tout petit peu pour que ce soit au niveau de l'index, et éloigne-le un tout petit peu").
    // The index lies on the hand's upper side when it is held as a gun; with the finger raised, up is along it.
    let index_tip = |g: &Grip| {
        let along = g.fingers[0] * up[0] + g.fingers[1] * up[1] + g.fingers[2] * up[2];
        let side = sub3(up, [g.fingers[0] * along, g.fingers[1] * along, g.fingers[2] * along]);
        let side = if len3(side) > 0.3 { norm3(side) } else { [0.0; 3] };
        add3(add3(g.at, g.fingers, 0.23), side, 0.045)
    };
    let mut pose: [Option<(Grip, f32)>; 2] = [None, None];
    // Each hand's elbow direction (`GOJO_ELBOW`; none: down and outward).
    let mut elbows: [Option<[f32; 3]>; 2] = [None, None];
    const BLUE: (f32, f32, f32) = (0.1, 0.45, 1.0);
    const RED: (f32, f32, f32) = (0.95, 0.02, 0.03);
    const PURPLE: (f32, f32, f32) = (0.5, 0.1, 1.0);
    match t.kind {
        // BLEU: the right hand held out open to it; the orb leaves the palm and grows 8 m away (12 before the player's "distance entre moi et l'activation", 04/12), the hand clawing as
        // it pulls in everything within 60 m (passers-by knocked down first, vehicles, and the props that break:
        // signs, fences, posts, the player, 04/12), then closing into a fist as it crushes it; what it held is then
        // thrown out in a fan before the player, left to right (the player: "la moitié d'un cercle, uniquement devant
        // moi").
        1 => {
            // The hand signs on the time of the sound (`temps.txt`).
            let sign_age = age * BLUE_MS / blue_ms;
            let aim = front(norm3(sub3(t.at, shoulder_r)));
            let w = ramp(age, 0, 200) * (1.0 - ramp(age, blue_ms + 100, blue_ms + 450));
            let open = grip(add3(shoulder_r, aim, 0.6), add3([0.0, 0.0, 0.7], aim, 0.3), aim, HAND_OPEN);
            // The crush pulls: the fist drawn 10 cm back to the body as it closes (05/12 night; it closed where it was).
            let pulled = Grip { hand: Some(HAND_FIST), at: add3(add3(open.at, aim, -0.1), up, 0.02), ..open };
            let keys = [(0, open), (900, Grip { hand: Some(HAND_CLAW), ..open }), (BLUE_MS - 60, pulled)];
            pose[0] = track(sign_age, &keys, 260).map(|g| (g, w));
            let pulse = 1.0 + 0.12 * ((age as f32) * 0.012).sin();
            if age < blue_ms {
                gojo_light(t.at, (40, 110, 255), 9.0 * pulse, 22.0 * pulse);
                gojo_light([t.at[0], t.at[1], t.at[2] + 0.2], (170, 220, 255), 2.5, 40.0);
                let k = ramp(age, 0, 350);
                let palm = add3(shoulder_r, aim, 0.75);
                let centre = add3(palm, sub3(t.at, palm), k);
                let shrink = 1.0 - 0.9 * ramp(age, blue_ms - 250, blue_ms);
                shape(centre, (0.12 + 0.65 * k) * pulse * shrink, BLUE, 1.0, ORB_BLUE, 1.0, None);
            }
            // Since the player's "baisse un peu l'attraction du premier bleu… l'attraction du premier, tu la mets au
            // troisième" (04/12 night): BLEU MAX's pull (characters and vehicles within 39 m, props within 27 m), BLEU
            // MAX BLEU's (60 m and 45 m).
            if tick && age < blue_ms {
                t.next = now + 120;
                let at = t.at;
                gojo_pull(t, c0, c1, at, 26.0, 30);
                gojo_pull_props(t, c0, c1, at, 18.0, 30);
            }
            if age >= blue_ms && !t.burst {
                gojo_boom_shaking(t.at, true, 0.08);
                gojo_light(t.at, (120, 180, 255), 25.0, 80.0);
                t.booms += 1;
                t.burst = true;
            }
            // The fan: what the orb held, thrown out ahead of the player, each to its own side (sorted from left to
            // right as they lie), given again after the blast's own push (which goes every way).
            if t.burst && t.scatter < 3 && age >= blue_ms + [0, 110, 240][t.scatter as usize] {
                let mut held: Vec<((u64, u64), [f32; 3])> = t.seen.iter().filter_map(|s| position_of(s.0.0, s.0.1).map(|p| (s.0, p))).filter(|(_, p)| len3(sub3(*p, t.at)) < 18.0).collect();
                held.sort_by(|a, b| (-dot3(sub3(a.1, t.at), right)).total_cmp(&-dot3(sub3(b.1, t.at), right)));
                let n = held.len().max(1) as f32;
                for (i, (h, _)) in held.iter().enumerate() {
                    let wobble = (((h.0 ^ h.1) % 1000) as f32 / 1000.0 - 0.5) * 0.18;
                    let a = (-1.0 + 2.0 * (i as f32 + 0.5) / n) * 1.25 + wobble;
                    let out = add3(add3([0.0; 3], ahead, a.cos()), right, a.sin());
                    let speed = 26.0 + 12.0 * (((h.0 >> 8) % 100) as f32 / 100.0);
                    gojo_throw(h.0, h.1, [out[0] * speed, out[1] * speed, 6.0 + 4.0 * (((h.1 >> 4) % 100) as f32 / 100.0)]);
                    t.pushes += 1;
                }
                t.scatter += 1;
            }
            if t.burst {
                let e = ramp(age, blue_ms, blue_ms + BLUE_RING_MS);
                shape(t.at, 0.5 + 9.0 * e, (0.3, 0.6, 1.0), 1.3 * (1.0 - e), ORB_RING, 1.0, Some(t.dir));
                shape(t.at, 0.3 + 1.4 * (1.0 - e), BLUE, 1.8 * (1.0 - e), ORB_BLUE, 1.0, None);
            }
            if age >= blue_ms + BLUE_RING_MS && t.scatter >= 3 {
                done = true;
            }
        }
        // ROUGE: the index raised beside the head, the red point swelling at its tip; then the hand swung out at arm's
        // length as a finger gun, shot: the point flies out 32 m and bursts, the hand kicking up; four explosions along
        // the view (to 34 m), everything in front within 75 m (and close around) thrown away.
        2 => {
            let red_after = gojo_times_all().red_after;
            // Beside the head, not before it: from the third-person camera, behind, a hand before the face was hidden.
            let raised = grip(add3(add3(add3(body, up, 0.55), ahead, 0.25), right, 0.24), up, ahead, HAND_POINT);
            let aim = front(t.dir);
            let gun = grip(add3(shoulder_r, aim, 0.6), aim, left, HAND_GUN);
            if age < red_charge {
                let w = ramp(age, 0, 220);
                let keys = [(0, raised), (red_charge, gun)];
                let hand = track(age, &keys, 200).unwrap_or(raised);
                pose[0] = Some((hand, w));
                let k = ramp(age, 150, red_charge);
                let tip = index_tip(&hand);
                gojo_light(tip, (255, 35, 25), 2.0 + 5.0 * k, 15.0 + 45.0 * k);
                shape(tip, 0.02 + 0.07 * k, RED, 1.3, ORB_RED, 1.0, None);
            } else {
                let a = age - red_charge;
                let w = 1.0 - ramp(age, red_charge + red_after / 2, red_charge + red_after);
                // The shot's kick: the fingers thrown up fast, then back down.
                let kick = (a as f32 / 80.0).min(1.0) * (1.0 - ramp(a, 80, 380));
                // The recoil also drives the hand back (05/12 night: it only rose).
                pose[0] = Some((Grip { fingers: norm3(add3(aim, up, 0.7 * kick)), at: add3(add3(gun.at, up, 0.05 * kick), aim, -0.06 * kick), ..gun }, w));
                let muzzle = index_tip(&gun);
                // Its light only while the red point flies (520 ms), small (held through the four blasts at 14 m and 45
                // before). The red smoke the player saw (10/12) was not this: it is Vodka's own (skuza-oss/vodka#106, red
                // smoke at night and indoors, LarpCity normal), still there with the light shortened (session
                // 2026-12-10_20-55-25_jeu).
                if a < 520 {
                    let f = a as f32 / 520.0;
                    gojo_light(add3(muzzle, t.dir, 32.0 * f), (255, 35, 25), 5.0, 30.0 * (1.0 - f));
                }
                let e = ramp(a, 0, 250);
                shape(add3(muzzle, t.dir, 0.1), 0.08 + 0.7 * e, (0.95, 0.03, 0.03), 0.9 * (1.0 - e), ORB_RING, 1.0, Some(t.dir));
                if a < 520 {
                    // The red point flies out ahead and swells as it bursts, a fading trail behind it.
                    let f = a as f32 / 520.0;
                    let centre = over_ground(add3(muzzle, t.dir, 32.0 * f), 0.3 + 1.4 * f);
                    shape(centre, 0.1 + 1.3 * f, RED, 1.4 - 0.6 * f, ORB_RED, 1.0, None);
                    for (j, back) in [1.6f32, 3.4, 5.4].iter().enumerate() {
                        if 32.0 * f > *back {
                            shape(add3(centre, t.dir, -back), (0.1 + 1.3 * f) * (0.6 - 0.15 * j as f32), RED, (1.4 - 0.6 * f) * (0.45 - 0.12 * j as f32), ORB_RED, 1.0, None);
                        }
                    }
                }
                if t.booms < 4 && now >= t.next_boom {
                    // Not too near the player (at 4 m the blast threw it and its camera about).
                    let reach = [8.0, 15.0, 24.0, 34.0][t.booms as usize];
                    gojo_boom_shaking(over_ground(add3(t.at, t.dir, reach), 0.3), true, if t.booms == 0 { 0.1 } else { 0.0 });
                    t.booms += 1;
                    t.next_boom = now + 100;
                }
            }
            if tick && age >= red_charge && age < red_charge + 500 {
                t.next = now + 150;
                let flat = {
                    let n = (t.dir[0] * t.dir[0] + t.dir[1] * t.dir[1]).sqrt().max(1e-6);
                    [t.dir[0] / n, t.dir[1] / n, 0.0]
                };
                for (h, p, vehicle) in gojo_reach_targets(c0, c1, t.at, RED_REACH, 60) {
                    let away = sub3(p, t.at);
                    let d = len3(away).max(0.01);
                    let ahead = (away[0] * flat[0] + away[1] * flat[1]) / d;
                    if ahead < 0.35 && d > 10.0 {
                        continue;
                    }
                    match t.seen.iter_mut().find(|s| s.0 == h) {
                        Some(s) => s.2 = d,
                        None => {
                            t.seen.push((h, d, d));
                            if !vehicle {
                                t.peds.push(h);
                                if may_knock(&t.knocked, h) {
                                    gojo_poke(p, blue_poke());
                                    t.knocked.push(h);
                                }
                            }
                        }
                    }
                    let strength = (1.0 - d / 100.0).clamp(0.45, 1.0) * if vehicle { 60.0 } else { 50.0 };
                    let v = [away[0] / d * strength, away[1] / d * strength, if vehicle { 12.0 } else { 10.0 }];
                    gojo_throw(h.0, h.1, v);
                    t.pushes += 1;
                }
                let me = position_of(c0, c1).unwrap_or(t.at);
                for (h, p) in gojo_objects(t.at, 40.0, 30, me) {
                    let away = sub3(p, t.at);
                    let d = len3(away).max(0.01);
                    if (away[0] * flat[0] + away[1] * flat[1]) / d < 0.5 {
                        continue;
                    }
                    if !t.seen.iter().any(|s| s.0 == h) {
                        t.seen.push((h, d, d));
                        native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
                        native(N_DYNAMIC, &[h.0, h.1, 1]);
                        t.props += 1;
                    }
                    gojo_throw(h.0, h.1, [away[0] / d * 40.0, away[1] / d * 40.0, 8.0]);
                    t.pushes += 1;
                }
            }
            if age >= red_charge + red_after {
                // Where the first ones are now.
                for s in t.seen.iter_mut() {
                    if let Some(p) = position_of(s.0.0, s.0.1) {
                        s.2 = len3(sub3(p, t.at));
                    }
                }
                done = true;
            }
        }
        // BLEU RAPIDE (the video's AO BLAST): a small blue orb grows in the open right hand, is thrown where the view
        // points (45 m at most), and implodes there: what is within 12 m drawn in, then crushed and thrown out.
        4 => {
            const THROW: u64 = 800;
            const LAND: u64 = 1_150;
            const CRUSH: u64 = 2_050;
            let aim = front(norm3(sub3(t.aux, shoulder_r)));
            let open = grip(add3(shoulder_r, aim, 0.6), add3([0.0, 0.0, 0.5], aim, 0.5), aim, HAND_OPEN);
            // A throw (05/12 night; the arm was held out still, the orb leaving it): the orb grows in the hand drawn
            // back by the shoulder, the arm thrown out at THROW, the fingers clawing after it.
            let cocked = grip(add3(add3(add3(shoulder_r, aim, 0.28), up, 0.04), right, 0.06), add3(up, aim, 0.4), aim, HAND_CLAW);
            let thrown = Grip { hand: Some(HAND_CLAW), ..open };
            let w = ramp(age, 0, 150) * (1.0 - ramp(age, 1_300, 1_600));
            let hand = track(age, &[(0, cocked), (THROW - 90, cocked), (THROW + 30, open), (THROW + 200, thrown)], 120).unwrap_or(open);
            pose[0] = Some((hand, w));
            let palm = add3(if age < THROW { hand.at } else { open.at }, aim, 0.12);
            if age < THROW {
                let k = ramp(age, 0, THROW);
                gojo_light(palm, (40, 110, 255), 2.0 + 3.0 * k, 5.0 + 25.0 * k);
                shape(palm, 0.05 + 0.2 * k, BLUE, 1.2, ORB_BLUE, 1.5, None);
            } else if age < LAND {
                let f = ramp(age, THROW, LAND);
                let at = add3(palm, sub3(t.aux, palm), f);
                gojo_light(at, (40, 110, 255), 5.0, 30.0);
                shape(at, 0.25 + 0.15 * f, BLUE, 1.3, ORB_BLUE, 1.5, None);
            } else if age < CRUSH {
                let k = ramp(age, LAND, LAND + 250);
                gojo_light(t.aux, (40, 110, 255), 10.0, 40.0);
                shape(t.aux, 0.4 + 1.4 * k, BLUE, 1.2, ORB_BLUE, 1.0, None);
                let e = ramp(age, LAND, LAND + 350);
                shape(t.aux, 0.5 + 5.0 * e, (0.3, 0.6, 1.0), 1.2 * (1.0 - e), ORB_RING, 1.0, Some(t.dir));
                if tick {
                    t.next = now + 100;
                    let at = t.aux;
                    gojo_pull(t, c0, c1, at, 12.0, 20);
                    gojo_pull_props(t, c0, c1, at, 10.0, 20);
                }
            } else {
                if !t.burst {
                    t.burst = true;
                    gojo_boom_shaking(t.aux, true, 0.05);
                    t.booms += 1;
                    let at = t.aux;
                    gojo_blast(t, c0, c1, at, 9.0, 20.0, 8.0);
                }
                let e = ramp(age, CRUSH, CRUSH + 450);
                shape(t.aux, 0.5 + 7.0 * e, (0.3, 0.6, 1.0), 1.3 * (1.0 - e), ORB_RING, 1.0, Some(t.dir));
                shape(t.aux, 0.3 + 1.2 * (1.0 - e), BLUE, 1.6 * (1.0 - e), ORB_BLUE, 1.0, None);
                if age >= CRUSH + 500 {
                    done = true;
                }
            }
        }
        // BLEU MAX (the video's AO MAX): the body glowing blue, the hands raised clawed, then the right palm pushed out:
        // a giant blue sphere born ahead goes along the view, drawing in and crushing everything within 26 m of it, and
        // bursts at its end. Since it plays bleu.wav (the swap, 04/12 evening): launched 1.4 s in, it bursts at the
        // crush the player set in that sound (`bleu=` of temps.txt, 4.7 s), 60 m out (it went 90 m at 8 m/s, 13.6 s).
        5 => {
            const LAUNCH: u64 = 1_400;
            const REACH: f32 = 60.0;
            let burst_at = gojo_times_all().blue.max(LAUNCH + 1_500);
            let speed = (REACH * 1_000.0 / (burst_at - LAUNCH) as f32).clamp(8.0, 30.0);
            let glow = ramp(age, 0, 800) * (1.0 - ramp(age, LAUNCH, LAUNCH + 600));
            if glow > 0.0 {
                let pulse = 1.0 + 0.08 * (secs * 7.0).sin();
                shape(add3(body, up, 0.1), 1.05 * pulse, BLUE, 0.55 * glow, ORB_BLUE, 0.6, None);
                gojo_light(add3(body, up, 0.3), (40, 110, 255), 6.0, 30.0 * glow);
            }
            let raise_r = grip(add3(add3(shoulder_r, up, 0.25), ahead, 0.3), up, ahead, HAND_CLAW);
            let raise_l = grip(add3(add3(shoulder_l, up, 0.25), ahead, 0.3), up, ahead, HAND_CLAW);
            let push = grip(add3(shoulder_r, ahead, 0.62), add3(up, ahead, 0.3), ahead, HAND_OPEN);
            // Drawn back by the shoulder before the push (05/12 night: the wind-up a push reads by; it went straight
            // from raised to out).
            let cocked = grip(add3(add3(add3(shoulder_r, ahead, 0.16), up, 0.06), right, 0.05), add3(up, ahead, 0.2), ahead, HAND_OPEN);
            let w = ramp(age, 0, 250) * (1.0 - ramp(age, LAUNCH + 900, LAUNCH + 1_300));
            pose[0] = track(age, &[(0, raise_r), (LAUNCH - 230, raise_r), (LAUNCH - 80, cocked), (LAUNCH + 40, push)], 130).map(|g| (g, w));
            pose[1] = Some((raise_l, w * (1.0 - ramp(age, LAUNCH - 200, LAUNCH + 100))));
            if age >= LAUNCH {
                let gone = ((age - LAUNCH) as f32 / 1_000.0 * speed).min(REACH);
                let size = 0.6 + 4.4 * ramp(age, LAUNCH, LAUNCH + 900);
                let sphere = over_ground(add3(t.aux, t.dir, gone), size * 0.6);
                t.at = sphere;
                let pulse = 1.0 + 0.06 * (secs * 4.0).sin();
                gojo_light(sphere, (40, 110, 255), 18.0, 60.0);
                gojo_light(sphere, (170, 220, 255), 5.0, 70.0);
                if !t.burst {
                    shape(sphere, size * pulse, BLUE, 1.2, ORB_BLUE, 0.7, None);
                    shape(sphere, size * 1.5 + 0.4 * (secs * 6.0).sin(), (0.3, 0.6, 1.0), 0.45, ORB_RING, 1.0, Some(t.dir));
                }
                if tick && gone < REACH {
                    t.next = now + 140;
                    // BLEU's old pull (04/12 night): within 60 m, props within 45 m.
                    gojo_pull(t, c0, c1, sphere, BLUE_REACH / 1.5, 40);
                    gojo_pull_props(t, c0, c1, sphere, BLUE_PROP_REACH / 1.5, 34);
                }
                if now >= t.next_boom && gone > 6.0 && gone < REACH {
                    gojo_boom(sphere, true);
                    t.booms += 1;
                    t.next_boom = now + 650;
                }
                if gone >= REACH && !t.burst {
                    for s in [0.0f32, 5.0, -5.0] {
                        gojo_boom_shaking(add3(sphere, right, s), true, if s == 0.0 { 0.15 } else { 0.0 });
                    }
                    t.booms += 3;
                    t.burst = true;
                    t.mark = age;
                    gojo_blast(t, c0, c1, sphere, 20.0, 30.0, 10.0);
                }
                if t.burst {
                    let e = ramp(age, t.mark, t.mark + 500);
                    shape(sphere, size + 12.0 * e, (0.3, 0.6, 1.0), 1.3 * (1.0 - e), ORB_RING, 1.0, Some(up));
                    shape(sphere, size * (1.0 - e), BLUE, 1.6 * (1.0 - e), ORB_BLUE, 1.0, None);
                    if age >= t.mark + 550 {
                        done = true;
                    }
                }
            }
        }
        // ROUGE PISTOLET (the video's AKA PISTOL): a red glow on the ground under the player, the right hand a finger
        // gun following the view, five red shots one after the other, each bursting where it lands.
        6 => {
            const FIRST: u64 = 450;
            const EVERY: u64 = 420;
            const SHOTS: u32 = 5;
            let last = FIRST + EVERY * u64::from(SHOTS);
            let feet = add3(body, up, -0.95);
            let g = ramp(age, 0, 300) * (1.0 - ramp(age, last + 200, last + 600));
            shape(feet, 1.8, RED, 0.9 * g, ORB_RING, 0.5, Some(up));
            gojo_light(add3(feet, up, 0.3), (255, 30, 20), 4.0, 25.0 * g);
            if let Some((_, d)) = shown_view() {
                t.dir = norm3([d.0, d.1, d.2.max(-0.3)]);
            }
            let aim = front(t.dir);
            let gun = grip(add3(shoulder_r, aim, 0.62), aim, left, HAND_GUN);
            let since = age.saturating_sub(FIRST) % EVERY;
            let kick = if age >= FIRST && age < last { (since as f32 / 60.0).min(1.0) * (1.0 - ramp(since, 60, 300)) } else { 0.0 };
            pose[0] = Some((Grip { fingers: norm3(add3(aim, up, 0.6 * kick)), at: add3(add3(gun.at, up, 0.04 * kick), aim, -0.05 * kick), ..gun }, ramp(age, 0, 200) * (1.0 - ramp(age, last + 300, last + 600))));
            let muzzle = index_tip(&gun);
            shape(muzzle, 0.05, RED, 1.3 * g, ORB_RED, 1.0, None);
            if t.stage < SHOTS && age >= FIRST + EVERY * u64::from(t.stage) {
                // Where it is aimed, from 1.5 m (at least 10 m before 04/12 night: "quand je le vise sur un truc à côté,
                // il y a rien du tout"; a shot closer than 8 m bursts without a grenade, see below).
                let to = gojo_aim_point(c0, c1, 120.0).filter(|a| len3(sub3(*a, muzzle)) >= 1.5).unwrap_or(add3(muzzle, t.dir, 60.0));
                t.shots.push((now, muzzle, to, false));
                t.stage += 1;
                gojo_sound("rouge-pistolet");
            }
            for k in 0..t.shots.len() {
                let (when, from, to, hit) = t.shots[k];
                // 160 m/s.
                let flight = ((len3(sub3(to, from)) / 160.0 * 1_000.0) as u64).max(60);
                let a = now.saturating_sub(when);
                if a < flight {
                    let at = add3(from, sub3(to, from), a as f32 / flight as f32);
                    shape(at, 0.18, RED, 1.4, ORB_RED, 1.0, None);
                    gojo_light(at, (255, 35, 25), 4.0, 30.0);
                } else if !hit {
                    t.shots[k].3 = true;
                    // Those it lands on hurt hard (bare hands, the player's), whatever the distance.
                    let hands = native(N_UNARMED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
                    let struck: Vec<(u64, u64)> = gojo_reach_targets(c0, c1, to, 1.6, 3).into_iter().filter(|x| !x.2).map(|x| x.0).collect();
                    for h in &struck {
                        native(N_DAMAGE_PED, &[h.0, h.1, 150, 0, 0, 0, hands, 0]);
                        t.peds.push(*h);
                    }
                    // A grenade only 8 m off and more (one beside the player threw its camera about, and hurt it).
                    let near = body_dist(to, body) < 8.0;
                    if !near {
                        gojo_boom(to, true);
                        t.booms += 1;
                    }
                    gojo_blast(t, c0, c1, to, if near { 4.0 } else { 7.0 }, 22.0, 7.0);
                    tracing::info!(distance = body_dist(to, body), near, struck = struck.len(), "mod menu: GOJO ROUGE PISTOLET, a shot landed");
                } else if a < flight + 300 {
                    let e = ramp(a, flight, flight + 300);
                    shape(to, 0.3 + 2.5 * e, RED, 1.2 * (1.0 - e), ORB_RED, 1.0, None);
                }
            }
            if t.stage >= SHOTS && t.shots.iter().all(|s| s.3) && age > last + 700 {
                done = true;
            }
        }
        // ROUGE FRAPPE (the video's AKA SMASH): a jump 5.5 m up and 3 m ahead, the fist red, then down onto the ground:
        // a red ring and burst where it lands, explosions in a half circle ahead, everything within 20 m thrown out.
        // Since 06/12 (the player: "des fois il saute derrière, je veux qu'il saute devant, et t'ajoutes une petite
        // animation, il saute et il met un coup de poing au sol", on his aka2.mp3): along the camera's way at the cast
        // (the drawing turned to it; it jumped along the entity's heading, which can face the camera), on its sound:
        // the red charged at the hip while it shouts (held, 0.9 s), the jump, and the landing on the sound's blow
        // (1.72 s) as a punch into the ground, crouched on one knee.
        7 => {
            const TAKE_OFF: u64 = 900;
            const TOP: u64 = 1_380;
            const LAND: u64 = 1_720;
            let fw = {
                let f = [t.dir[0], t.dir[1], 0.0];
                if len3(f) > 1e-3 { norm3(f) } else { ahead }
            };
            let charge = grip(add3(add3(add3(shoulder_r, up, -0.3), fw, -0.08), right, 0.06), norm3(add3(down, fw, 0.4)), left, HAND_FIST);
            let fist = grip(add3(add3(shoulder_r, up, 0.2), fw, 0.3), up, fw, HAND_FIST);
            // At the jump's top the fist goes up over the head, cocked, then comes down (05/12 night: it stayed by
            // the face, a small move for a smash).
            let cocked = grip(add3(add3(add3(shoulder_r, up, 0.4), fw, 0.02), right, 0.03), norm3(add3(up, fw, -0.35)), fw, HAND_FIST);
            let slam = grip(add3(add3(shoulder_r, up, -0.35), fw, 0.45), down, fw, HAND_FIST);
            if age < TAKE_OFF {
                // The red gathering in the fist at the hip while it shouts; the knees giving a little before the jump.
                let k = ramp(age, 0, TAKE_OFF);
                pose[0] = Some((charge, ramp(age, 0, 200)));
                let on = charge.at;
                shape(add3(on, fw, 0.05), 0.06 + 0.2 * k, RED, 1.2 + 0.4 * k, ORB_RED, 1.0, None);
                gojo_light(on, (255, 35, 25), 2.0 + 3.0 * k, 15.0 + 25.0 * k);
                let dip = ramp(age, TAKE_OFF - 300, TAKE_OFF - 60) * (1.0 - ramp(age, TAKE_OFF - 60, TAKE_OFF));
                gojo_body_pose_full(larp_modmenu::moves::Pose { bend: 14.0 * dip, ..larp_modmenu::moves::Pose::NONE });
            } else if age < LAND {
                pose[0] = track(age, &[(TAKE_OFF, fist), (TOP - 200, fist), (TOP, cocked), (LAND, slam)], 150).map(|g| (g, 1.0));
                let a = age - TAKE_OFF;
                let (up_ms, down_ms) = ((TOP - TAKE_OFF) as f32, (LAND - TOP) as f32);
                let height = if age < TOP { 5.5 * (1.0 - (1.0 - a as f32 / up_ms).powi(2)) } else { 5.5 * (1.0 - ((age - TOP) as f32 / down_ms).powi(2)) };
                let p = add3(add3(t.aux, fw, 3.0 * a as f32 / (LAND - TAKE_OFF) as f32), up, height + 1.0);
                gojo_place(c0, c1, p);
                // The red on the fist where it is (the swing up and down).
                let on = pose[0].map_or(fist.at, |(g, _)| g.at);
                shape(add3(on, fw, 0.1), 0.25 + 0.2 * ramp(age, TAKE_OFF, TOP), RED, 1.3, ORB_RED, 1.0, None);
                gojo_light(body, (255, 35, 25), 5.0, 35.0);
            } else {
                if !t.burst {
                    t.burst = true;
                    t.at = add3(t.aux, fw, 3.0);
                    gojo_place(c0, c1, add3(t.at, up, 1.0));
                    // Not on the player (a blast at its feet threw its camera about): a half circle ahead, 7 m off.
                    let side = [fw[1], -fw[0], 0.0];
                    for k in 0..5 {
                        let a = (k as f32 - 2.0) * 0.7;
                        let p = add3(add3(t.at, fw, 7.0 * a.cos()), side, 7.0 * a.sin());
                        gojo_boom_shaking(over_ground(p, 0.2), true, if k == 2 { 0.15 } else { 0.0 });
                    }
                    t.booms += 5;
                    let at = t.at;
                    gojo_blast(t, c0, c1, at, 20.0, 28.0, 10.0);
                    tracing::info!(at = ?t.at, "mod menu: GOJO ROUGE FRAPPE, the punch into the ground");
                }
                let a = age - LAND;
                let e = ramp(a, 0, 500);
                // The punch into the ground: crouched, the right foot before, the left knee down, the back bent, the
                // fist driven into the ground before the right foot; held a moment, then up.
                let w = ramp(a, 0, 70) * (1.0 - ramp(a, 450, 800));
                let right_leg = larp_modmenu::scene::Kick { at: [0.32, 0.12, -0.52], toes: [0.6, 0.0, -1.0], knee: [1.0, 0.05, 0.7] };
                let left_leg = larp_modmenu::scene::Kick { at: [-0.42, -0.12, -0.5], toes: [-0.3, 0.0, -1.0], knee: [0.5, -0.05, -0.85] };
                gojo_body_pose_full(larp_modmenu::moves::Pose {
                    legs: [Some((right_leg, w)), Some((left_leg, w))],
                    bend: 38.0 * w,
                    shift: [0.0, 0.0, -0.42 * w],
                    ..larp_modmenu::moves::Pose::NONE
                });
                let ground = add3(add3(t.at, fw, 0.6), up, 0.08);
                let punch = grip(ground, norm3(add3(down, fw, 0.15)), fw, HAND_FIST);
                pose[0] = Some((punch, w.max(1.0 - ramp(a, 300, 700)) * (1.0 - ramp(a, 650, 850))));
                shape(add3(t.at, up, 0.1), 0.5 + 13.0 * e, RED, 1.4 * (1.0 - e), ORB_RING, 1.0, Some(up));
                shape(add3(ground, up, 0.3), 0.5 + 2.5 * e, RED, 1.5 * (1.0 - e), ORB_RED, 1.0, None);
                // A flash at the punch only (250 ms, 8 m; was 500 ms at 18 m).
                gojo_light(t.at, (255, 35, 25), 8.0, 50.0 * (1.0 - ramp(a, 0, 250)));
                if a >= 900 {
                    done = true;
                }
            }
        }
        // ROUGE MAX (the video's AKA MAX): the index raised, a red aura round the body and a black ring on the ground
        // growing for seconds, then the hand thrown open: a huge red burst all round, two rings of explosions, all
        // within 45 m thrown away.
        8 => {
            // On its sound: since 06/12 the player's aka.mp3 (7.9 s, its blow at 3.94 s, loud until 7 s; the one
            // before blew at 5.9 s).
            const BURST: u64 = 3_900;
            const END: u64 = 6_900;
            let raised = grip(add3(add3(add3(body, up, 0.55), ahead, 0.25), right, 0.24), up, ahead, HAND_POINT);
            // The burst throws both arms open, forward and out (05/12 night: the right hand alone opened ahead; the
            // burst goes all round).
            let open_to = |side: f32| norm3(add3(add3(ahead, right, 0.75 * side), up, 0.45));
            let spread = grip(add3(shoulder_r, open_to(1.0), 0.6), add3(open_to(1.0), up, 0.4), ahead, HAND_OPEN);
            let spread_l = grip(add3(shoulder_l, open_to(-1.0), 0.6), add3(open_to(-1.0), up, 0.4), ahead, HAND_OPEN);
            let w = ramp(age, 0, 250) * (1.0 - ramp(age, BURST + 600, BURST + 1_000));
            pose[0] = track(age, &[(0, raised), (BURST - 150, raised), (BURST, spread)], 150).map(|g| (g, w));
            pose[1] = Some((spread_l, w * ramp(age, BURST - 150, BURST)));
            if age < BURST {
                let k = ramp(age, 0, BURST);
                let pulse = 1.0 + 0.1 * (secs * (6.0 + 10.0 * k)).sin();
                shape(add3(body, up, 0.1), (0.9 + 0.3 * k) * pulse, RED, 0.5 + 0.4 * k, ORB_RED, 0.8, None);
                // RED's black band, flat on the ground: the ink ring round the player.
                shape(add3(body, up, -0.9), 2.4 + 0.6 * k, RED, 0.9, ORB_RED, 0.5, Some(up));
                shape(add3(body, up, -0.9), 3.2 + 0.5 * k, RED, 0.5 + 0.5 * k, ORB_RING, 0.4, Some(up));
                shape(index_tip(&raised), 0.04 + 0.12 * k, RED, 1.4, ORB_RED, 1.0, None);
                gojo_light(add3(body, up, 0.3), (255, 30, 20), 5.0 + 6.0 * k, (20.0 + 40.0 * k) * pulse);
            } else {
                let a = age - BURST;
                if !t.burst {
                    t.burst = true;
                    gojo_blast(t, c0, c1, body, 45.0, 48.0, 13.0);
                }
                if t.booms < 16 && now >= t.next_boom {
                    let i = t.booms;
                    let ring = if i < 8 { 9.0 } else { 17.0 };
                    let ang = (i % 8) as f32 * std::f32::consts::TAU / 8.0 + if i >= 8 { 0.39 } else { 0.0 };
                    gojo_boom_shaking(over_ground(add3(add3(body, ahead, ring * ang.cos()), right, ring * ang.sin()), 0.2), true, if i == 0 { 0.25 } else { 0.0 });
                    t.booms += 1;
                    t.next_boom = now + 45;
                }
                let e = ramp(a, 0, 450);
                let fade = 1.0 - ramp(a, 300, END - BURST);
                shape(add3(body, up, 0.3), 0.6 + 9.0 * e, RED, 1.5 * fade, ORB_RED, 1.0, None);
                shape(add3(body, up, -0.5), 1.0 + 28.0 * ramp(a, 0, 700), RED, 1.3 * (1.0 - ramp(a, 0, 700)), ORB_RING, 1.0, Some(up));
                // A flash at the burst only (300 ms, 12 m; was held at 30 m).
                gojo_light(body, (255, 35, 25), 12.0, 70.0 * (1.0 - ramp(a, 0, 300)));
                if age >= END {
                    done = true;
                }
            }
        }
        // TELEPORTATION (the video's TELEPORT): a blue blink, the player (or its vehicle) put where the view points,
        // on the roof looking up at a building, a ring of light where it left and where it arrives.
        // The blink: black strokes come down over the view (no blue: the player, 04/12, "téléportation, tu mets des
        // traits noirs verticaux, t'enlèves l'animation du bleu"), the player is moved under them, they go back up.
        9 => {
            const JUMP: u64 = 150;
            lines!(blink(age, JUMP), seed);
            if age >= JUMP && !t.burst {
                t.burst = true;
                let (e0, e1) = gojo_mover(c0, c1);
                native(N_SET_COORDS, &[e0, e1, pack(t.aux[0], t.aux[1]), t.aux[2].to_bits() as u64, 0, 0, 0, 0, 0]);
                native(N_SET_VELOCITY, &[e0, e1, 0, 0]);
                land_watch_arm(now);
            }
            if age >= JUMP + 450 {
                done = true;
            }
        }
        // PROVOCATION (the video's TAUNT NPC): the right hand held out palm up, the fingers beckoning ("come here"),
        // and the passers-by within 45 m (ten at most) sent to fight the player.
        10 => {
            let base = grip(add3(add3(shoulder_r, ahead, 0.45), up, -0.05), add3(ahead, up, 0.6), up, HAND_OPEN);
            let curl = Grip { hand: Some(HAND_CLAW), fingers: norm3(add3(up, ahead, -0.2)), ..base };
            let w = ramp(age, 0, 200) * (1.0 - ramp(age, 1_300, 1_600));
            pose[0] = Some((if age > 250 && (age / 220) % 2 == 1 { curl } else { base }, w));
            if !t.burst && age >= 300 {
                t.burst = true;
                let mut sent = 0;
                // Ten on foot (the ten nearest counted vehicles too, skipped here: 0 to 2 came in the player's town,
                // session 2026-12-04_08-01-22_gojo-video-joueur).
                for (h, _, vehicle) in gojo_targets(c0, c1, body, 45.0, 60) {
                    if sent >= 10 {
                        break;
                    }
                    if vehicle || native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF != 0) {
                        continue;
                    }
                    native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
                    // Deaf to fear, never fleeing nor cowering, as the test file's enemies (`foe`), which came at once
                    // and fought; told only to fight, the taunted stood 20 to 30 m off (session gojo-test3). Given back
                    // when the taunt ends.
                    native(N_BLOCK_EVENTS, &[h.0, h.1, 1]);
                    // Kept by the script while taunted (fully run as the enemies are: the ambient ones 30 m off never
                    // moved, their positions unchanged to the hundredth of a millimetre for 20 s, session gojo-test4).
                    native(N_MISSION_ENTITY, &[h.0, h.1, 1, 1]);
                    native(N_FLEE_ATTRIBUTES, &[h.0, h.1, 1 | 2 | 4 | 8 | 16 | 32 | 64, 0]);
                    native(N_FLEE_ATTRIBUTES, &[h.0, h.1, 512 | 1024 | 128, 1]);
                    native(N_COMBAT_ABILITY, &[h.0, h.1, 2]);
                    // Always fight (46), can fight armed peds (5).
                    native(N_COMBAT_ATTRIBUTES, &[h.0, h.1, 46, 1]);
                    native(N_COMBAT_ATTRIBUTES, &[h.0, h.1, 5, 1]);
                    // Only sent running to the player here: made enemies at once, the unarmed far off chose to flee
                    // every 2 s, held still by the gate (9 of 10 never came, 164 flights stopped in 30 s, session
                    // gojo-test7). Made enemies and sent to fight once within 5 m (`gojo_taunt_step`).
                    if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
                        native(N_GO_ANY_MEANS, &[h.0, h.1, xy, zw & 0xFFFF_FFFF, 3f32.to_bits() as u64, 0, 0, 0, 0, 0]);
                    }
                    t.peds.push(h);
                    sent += 1;
                }
                t.pushes = sent;
                // Told again to fight the hated round the player every 2 s for TAUNT_MS (what made the guards fight, 01/12;
                // with TASK_COMBAT_PED alone none of the ten came, session gojo-fix4), their distances logged.
                *GOJO_TAUNTED.lock().unwrap_or_else(|e| e.into_inner()) = (now + TAUNT_MS, 0, t.peds.iter().map(|&h| (h, false)).collect());
                for (k, slot) in TAUNT_ENTITIES.iter().enumerate() {
                    slot.store(t.peds.get(k).map_or(0, |&(h0, h1)| entity_of_handle(h0, h1)) as u64, Ordering::Relaxed);
                }
                if !FLEE_GATE.load(Ordering::Relaxed) {
                    let ok = install_flee_gate(IMAGE.0.load(Ordering::Relaxed));
                    tracing::info!(ok, "mod menu: the flee gate put in for PROVOCATION");
                }
            }
            if age >= 1_700 {
                done = true;
            }
        }
        // TAKE-DOWN, as the player asked it (04/12 evening: "plus compréhensible, plus beau, plus fluide"): a blink to the
        // one aimed at, on the side the player stands (before it or behind it), the hand on its head; a blue at the palm
        // throws it up; a blink beside it in the air, a spinning back kick that sends it down; a blink back to the ground before
        // where it falls, the view on it; it smashes into the ground (dead), a ring of light and the others near thrown.
        // The player is held by its position alone (frozen) from the first blink to the last: placed in the air pass
        // after pass as before, it floated 1 m over the ground after (gojo-joueur4).
        11 => {
            // Its moments: `larp_modmenu::moves` (the preview videos' too).
            use larp_modmenu::moves::{DOWN, LAUNCH, NEAR, UP};
            const KICK: u64 = TAKEDOWN_KICK;
            // Never started without one.
            let h = t.target.unwrap_or((0, 0));
            let tp = position_of(h.0, h.1).unwrap_or(t.at);
            let view = shown_view().map(|(_, d)| norm3([d.0, d.1, 0.0])).filter(|v| len3(*v) > 0.5).unwrap_or(t.dir);
            lines!(blink(age, NEAR).max(blink(age, UP)).max(blink(age, DOWN)), seed + t.stage as f32 * 0.21);
            // 1. Beside it on the player's side, facing it, the target held where it stands.
            if age >= NEAR && t.stage == 0 {
                t.stage = 1;
                let kind = takedown_pick();
                // One take-down in two lands as a BLACK FLASH (05/12 night, the player: "genre 1 fois sur 2 dans les
                // takedown ajoute des éclairs noirs et rouges pour faire un effet de black flash dans le coup").
                t.black = TAKEDOWN_COUNT.fetch_add(1, Ordering::Relaxed) % 2 == 1;
                tracing::info!(strike = kind.name(), black_flash = t.black, "mod menu: GOJO TAKE-DOWN, this time's strike");
                native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
                native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                let side = [body[0] - tp[0], body[1] - tp[1], 0.0];
                let side = if len3(side) < 0.3 { [-view[0], -view[1], 0.0] } else { norm3(side) };
                gojo_place(c0, c1, add3(tp, side, 0.75));
                native(N_FREEZE_POSITION, &[c0, c1, 1]);
                t.dir = [-side[0], -side[1], 0.0];
                t.home = Some(tp);
            }
            // The hand on its head, a blue swelling in the palm.
            if t.stage == 1 && age < LAUNCH {
                let head = add3(tp, up, 0.66);
                let to = norm3(sub3(head, shoulder_r));
                let rest = grip(add3(head, up, 0.1), norm3(add3(to, down, 0.3)), down, HAND_OPEN);
                pose[0] = Some((rest, ramp(age, NEAR, NEAR + 300)));
                let k = ramp(age, NEAR + 300, LAUNCH);
                let palm = add3(head, up, 0.22);
                shape(palm, 0.05 + 0.25 * k, BLUE, 1.2, ORB_BLUE, 1.5, None);
                gojo_light(palm, (40, 110, 255), 2.0 + 4.0 * k, 10.0 + 30.0 * k);
                t.aux = head;
            }
            // 2. The blue bursts: thrown up (again for 300 ms: a body standing takes the velocity once it falls).
            if age >= LAUNCH && t.stage == 1 {
                t.stage = 2;
                native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
                gojo_poke(tp, blue_poke());
            }
            if t.stage == 2 {
                if age < LAUNCH + 300 {
                    gojo_throw(h.0, h.1, [0.0, 0.0, 30.0]);
                }
                let e = ramp(age, LAUNCH, LAUNCH + 420);
                shape(t.aux, 0.3 + 2.0 * e, BLUE, 1.6 * (1.0 - e), ORB_BLUE, 1.5, None);
                let feet = add3(t.home.unwrap_or(tp), up, -0.9);
                shape(feet, 0.4 + 4.5 * e, (0.3, 0.6, 1.0), 1.2 * (1.0 - e), ORB_RING, 1.0, Some(up));
                shape(tp, 0.35, BLUE, 0.9 * (1.0 - ramp(age, LAUNCH + 300, UP)), ORB_BLUE, 2.0, None);
                pose[0] = Some((grip(add3(shoulder_r, norm3(add3(ahead, up, 1.2)), 0.6), up, ahead, HAND_OPEN), 1.0 - ramp(age, LAUNCH + 250, LAUNCH + 650)));
            }
            // 3. A blink beside it in the air, the view along it (the camera behind the player has it ahead); both held
            // there. How far back, aside and high goes by the strike (`Takedown::air_place`: the flip higher, its heel
            // brought down onto the chest; the punch nearer and lower, the fist at the face).
            let kind = takedown_kind();
            if age >= UP && t.stage == 2 {
                t.stage = 3;
                native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                // V4.1: further back, lower and to the view's left, turned to face the target (on the player's right
                // and higher on the screen; our drawing closes in on it as it loads the strike, `moves::closed`).
                let (back, aside, high) = kind.air_place();
                let left = [-view[1], view[0], 0.0];
                let spot = add3(add3(add3(tp, view, -back), left, aside), up, high);
                gojo_place(c0, c1, spot);
                native(N_FREEZE_POSITION, &[c0, c1, 1]);
                let face = norm3([tp[0] - spot[0], tp[1] - spot[1], 0.0]);
                t.dir = if len3(face) > 0.5 { face } else { view };
                let over = t.home.map_or(0.0, |s| tp[2] - s[2]);
                tracing::info!(over, strike = kind.name(), "mod menu: GOJO TAKE-DOWN, beside it in the air");
            }
            // The strike, posed by `larp_modmenu::moves` (the poses the preview videos show, 05/12): the spinning
            // circular kick (the player's video, 04/12 night: "un genre de coup de pied retourné circulaire et tu
            // pivotes"; its arms now out straight: "les bras pliés en V, mets-les tendus"), the front flip ending in a
            // kick brought down onto it, or the straight punch ("un coup de pied en front flip et un autre en coup de
            // poing", 05/12). A glow follows the foot or the fist.
            let chest = add3(tp, up, 0.25);
            let to = norm3(sub3(chest, add3(body, up, 0.6)));
            let strike = larp_modmenu::moves::strike(kind, age);
            // Written from the blink up to END, through the blink down (05/12 night: written only to the blink down, the
            // last pose stayed on for 300 ms then snapped to standing; `strike` lets it go over DOWN - 30..DOWN + 70).
            if (3..=5).contains(&t.stage) && age < larp_modmenu::moves::END {
                gojo_body_pose_full(strike);
            }
            if t.stage == 3 {
                let k = ramp(age, UP + 100, KICK);
                if let Some(p) = larp_modmenu::moves::striker(kind, &strike) {
                    shape(add3(add3(add3(body, ahead, p[0]), right, p[1]), up, p[2]), 0.06 + 0.12 * k, (0.75, 0.9, 1.0), 1.1, ORB_BLUE, 2.0, None);
                }
            }
            // 4. The strike lands: sent down hard.
            if age >= KICK && t.stage == 3 {
                t.stage = 4;
                t.mark = age;
                t.aux = chest;
                native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
                gojo_sound(if t.black { TAKEDOWN_BLACK_SOUND } else { "takedown-frappe" });
                // Each strike throws it its own way (V4, `moves::throw`, the preview's too), in the view's frame, its
                // right the player's right (until then 4 m/s along the view and 30 down for all three).
                let [f, r, u] = kind.throw();
                let side = [view[1], -view[0]];
                gojo_throw(h.0, h.1, [view[0] * f + side[0] * r, view[1] * f + side[1] * r, u]);
                tracing::info!(strike = kind.name(), "mod menu: GOJO TAKE-DOWN, the strike lands");
            }
            if t.stage >= 4 && !t.burst && age < t.mark + 500 && !t.black {
                let e = ramp(age, t.mark, t.mark + 450);
                shape(t.aux, 0.2 + 2.6 * e, (0.8, 0.92, 1.0), 1.7 * (1.0 - e), ORB_RING, 1.0, Some(to));
                shape(t.aux, 0.15 + 0.5 * (1.0 - e), (0.75, 0.9, 1.0), 1.5 * (1.0 - e), ORB_BLUE, 2.0, None);
                gojo_light(t.aux, (200, 225, 255), 6.0, 50.0 * (1.0 - e));
            }
            // BLACK FLASH (the player's picture; since 06/12 free bolts, "je ne veux pas que ce soit un cercle, je veux
            // vraiment que ce soit des éclairs libres, rouges et noirs et rouges"): no ring, no disc, no ball. Fourteen
            // bolts of lightning loose in space (ORB_ARC), each its own way, length and shape, changed 12 times a
            // second: eight thrown out of the blow in 120 ms, six crawling over the body as it flies off, black at the
            // core in a red glow, one in three red-hot; the view red for an instant, a strong red light; gone by 900 ms.
            // Nothing else changes (the sound, the throw, the time).
            if t.stage >= 4 && !t.burst && age < t.mark + 900 && t.black {
                let a = age - t.mark;
                let fade = 1.0 - ramp(age, t.mark + 450, t.mark + 900);
                let flick = (a / 83) as u32;
                let hash = |i: u32| (i.wrapping_mul(2_654_435_761) >> 8) as f32 / 16_777_216.0;
                for k in 0..14u32 {
                    let thrown = k < 8;
                    let r = |i: u32| hash(k.wrapping_mul(7_919) ^ flick.wrapping_mul(104_729) ^ i.wrapping_mul(31) ^ (t.start as u32));
                    let from = if thrown { add3(t.aux, to, -0.05) } else { add3(add3(add3(tp, up, 0.1 + 0.5 * (r(9) - 0.5)), to, 0.2 * (r(10) - 0.5)), [to[1], -to[0], 0.0], 0.3 * (r(11) - 0.5)) };
                    let way = norm3([r(1) - 0.5, r(2) - 0.5, r(3) - 0.4]);
                    let half = if thrown { 0.45 + 0.75 * r(4) } else { 0.18 + 0.3 * r(4) };
                    let grow = if thrown { ramp(age, t.mark + 10 * u64::from(k), t.mark + 120 + 10 * u64::from(k)) } else { ramp(a, 60, 160) };
                    if grow > 0.0 && (thrown || a >= 60) {
                        shape_own!((k as f32 * 0.137 + flick as f32 * 0.071) % 1.0, add3(from, way, half), half, (1.0, if k % 3 == 0 { 1.0 } else { 0.0 }, grow), 1.7 * fade, ORB_ARC, 1.0, Some(way));
                    }
                }
                gojo_light(t.aux, (255, 25, 20), 10.0, 70.0 * fade);
                // The view red for an instant: a red wash round the camera (as the Domain's flash), 140 ms.
                if let Some(((x, y, z), _)) = shown_view() {
                    let wash = 1.0 - ramp(age, t.mark + 30, t.mark + 170);
                    if wash > 0.0 {
                        shape([x, y, z], 1.5, (0.7, 0.0, 0.02), 0.55 * wash, ORB_FLASH, 1.0, None);
                    }
                }
            }
            // Falling: never faster than what lands it 1 m above the ground in a pass (48 m/s went through the ground,
            // the camera after it: gojo-test28).
            let ground = ground_below(tp[0], tp[1], tp[2] + 1.0).unwrap_or(tp[2] - 40.0);
            if (t.stage == 4 || t.stage == 5) && !t.burst && age >= t.mark + 120 {
                let fall = ((tp[2] - ground - 1.0) * 30.0).clamp(0.0, 48.0);
                gojo_throw(h.0, h.1, [0.0, 0.0, -fall]);
            }
            // 5. A blink back to the ground, 8 m before where it falls (a grenade within 2 m of the player threw the
            // camera about, gojo-test31), shorter when something stands there, facing it: let go there.
            if age >= DOWN && t.stage == 4 {
                t.stage = 5;
                let fall_at = [tp[0], tp[1], ground];
                let eye = add3(fall_at, up, 1.5);
                let reach = gojo_probe(h.0, h.1, eye, add3(eye, view, -8.0)).map_or(8.0, |(e, _)| (len3(sub3(e, eye)) - 1.0).max(3.0));
                let spot = add3(fall_at, view, -reach);
                let floor = ground_below(spot[0], spot[1], spot[2] + 3.0).unwrap_or(ground);
                gojo_free(c0, c1);
                gojo_place(c0, c1, [spot[0], spot[1], floor + 1.0]);
                // Out of the fall it was frozen in (V4, the player 05/12: "mon perso est bloqué pendant quelques
                // secondes et ensuite il revient sur le sol, il lévite"): its physics woken and a little speed down so
                // the title finds the ground under it now (never a clear of its tasks: see `gojo_free`).
                native(N_DYNAMIC, &[c0, c1, 1]);
                native(N_ACTIVATE_PHYSICS, &[c0, c1]);
                native(N_SET_VELOCITY, &[c0, c1, 0, (-2.0f32).to_bits() as u64]);
                t.dir = view;
                t.home = Some(fall_at);
                land_watch_arm(now);
                tracing::info!(reach, "mod menu: GOJO TAKE-DOWN, back on the ground");
            }
            // 6. It smashes into the ground: dead, held still through its own blast (its push threw it far, the camera
            // after it: gojo-test28).
            // Watched for floating from the blink down on, not only once the technique is over (up to 2.3 s later).
            if t.stage == 5 {
                land_watch_step(c0, c1, now);
            }
            if t.stage == 5 && !t.burst && (tp[2] - ground < 1.6 || age > DOWN + 1_500) {
                t.burst = true;
                t.mark = age;
                t.aux = [tp[0], tp[1], ground];
                native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                gojo_kill(h, c0, c1);
                gojo_boom_shaking(add3(t.aux, up, 0.3), true, 0.2);
                t.booms += 1;
                t.peds.push(h);
                let at = t.aux;
                gojo_blast(t, c0, c1, at, 10.0, 18.0, 6.0);
            }
            if t.burst {
                let e = ramp(age, t.mark, t.mark + 500);
                shape(add3(t.aux, up, 0.1), 0.5 + 10.0 * e, (0.3, 0.6, 1.0), 1.4 * (1.0 - e), ORB_RING, 1.0, Some(up));
                shape(add3(t.aux, up, 0.3), 0.4 + 1.8 * (1.0 - e), BLUE, 1.6 * (1.0 - e), ORB_BLUE, 1.0, None);
                if age >= t.mark + 800 {
                    native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
                    done = true;
                }
            }
        }
        // EXTENSION DU TERRITOIRE, after the video's DOMAIN EXPANSION (6:36 to 8:10, frames read 04/12): the hand sign,
        // a white flash (2 s), black, the tunnel of red, blue and white streaks, red rings closing in and the eclipse
        // lit in colours, then the Unlimited Void round the player (stars, white ink clouds, the eclipse); all within
        // 40 m frozen. With a target (aimed at, else the nearest ahead within 30 m): the player before it, the hand on
        // its head, then its head bursts in blood and it drops. Without: the player blinks to the frozen one after the
        // other and strikes each away in a cyan ring, then signs with a blue orb at its left and a red one at its right
        // and ends it in a Hollow Purple bursting over all left. Then a flash and the world back.
        12 => {
            // Without a target, on its sound (domaine.wav, 20.7 s; its strong onsets read 04/12 night: 3.25, 8.75, 10.65,
            // 12.0 to 13.0, 15.8, 16.75, 18.45, 20.25 s), as the player asked ("en corrélation avec le son, qu'il dure un
            // peu plus longtemps"): the hand sign through its rise, the flash on its first blow (0.9 s before), the Void
            // on the second (7 s), the beat-down from the third, one blow every 0.75 s (on 12.15, 12.9, 15.9), the orbs
            // on 16.75, the Purple on 18.45, the world back on its last blow; 21.8 s in all (20.5 before).
            // With a target since 06/12, on the player's own 1205.wav and after its video 1205.mp4 (39.2 s, its cuts
            // and its sound's onsets read 06/12: docs/custom/DOMAINE_1205.md; the player: "tu vas me faire à la
            // perfection l'extension du domaine, tu vas reproduire et tu vas mettre ce son"): the incantation close on
            // the face, the hand up at it, the eyes; the sign from 4.8 s; the white flash at 6.7 s; black at 7.53 s; the
            // tunnel of purple, red and white streaks from 7.9 s, white strobes through it (8.8 to 11.37 s); Gojo's eye;
            // the black hole ringed with light beyond the target (13.87 s); the Void and its white ink (15.93 s); the
            // hand on its head (17.2 s), the Void's knowledge on four blows of the sound; the grip (27.42 s); the head
            // crushed on 33.46 s (the sound's loudest blow) in white ink and blood; the sphere seen from far outside,
            // dark then white (34.73 s), bursting in sparks (37.4 s); the world back at 38.7 s. One scripted camera cut
            // to fifteen shots after the video's.
            let tgt = t.target.is_some();
            #[allow(non_snake_case)]
            let (FLASH, BLACK, TUNNEL, RINGS, VOID, KILL, END, DONE): (u64, u64, u64, u64, u64, u64, u64, u64) =
                if tgt { (6_700, 7_530, 7_900, 12_900, 15_930, 33_460, 38_700, 39_200) } else { (3_250, 4_950, 5_650, 7_700, 8_750, 15_800, 20_250, 21_800) };
            const BLOOD_MS: u64 = 2_600;
            const BEAT: u64 = 10_650;
            const BEAT_EACH: u64 = 750;
            const BEAT_MOST: u8 = 8;
            const ORBS: u64 = 16_750;
            const BURST: u64 = 18_450;
            // With a target only (1205): the sign, the hole, the hand on the head, the knowledge's blows, the grip, the
            // camera outside, the sphere's burst.
            const SIGN_AT: u64 = 4_800;
            const HOLE: u64 = 13_870;
            const HAND_ON: u64 = 17_200;
            const KNOW: [u64; 4] = [17_840, 19_160, 22_940, 23_920];
            const GRIP: u64 = 27_420;
            const OUTSIDE: u64 = 34_730;
            const SPARKS: u64 = 37_400;
            // The lift by the head and the white of the burst (the 1205 video: 32.7 s, white with black ink from 32.7
            // to 34.3 s, the blood red on it).
            const LIFT_AT: u64 = 32_300;
            const WHITE: u64 = 32_700;
            const WHITE_END: u64 = 34_500;
            // The sphere seen from outside: its radius (m).
            const OUT_R: f32 = 3.2;
            // The sign: the index and middle crossed (06/12, the player: "quand gojo croise l'index et le majeur").
            let sign = grip(add3(add3(add3(body, up, 0.5), ahead, 0.3), right, 0.05), up, left, HAND_CROSS);
            if tgt {
                // The 1205 video (read frame by frame, 06/12 night): the left hand holds the collar up at the chin from
                // the start to the flash; the right hand at the collar too through the incantation, then raised beside
                // the face, the index and middle crossed (the sign), until the flash.
                let collar_l = grip(add3(add3(add3(body, up, 0.5), ahead, 0.17), right, -0.06), norm3(add3(up, ahead, -0.3)), [-ahead[0], -ahead[1], -ahead[2]], HAND_CLAW);
                let collar_r = grip(add3(add3(add3(body, up, 0.49), ahead, 0.17), right, 0.06), norm3(add3(up, ahead, -0.3)), [-ahead[0], -ahead[1], -ahead[2]], HAND_CLAW);
                let face_sign = grip(add3(add3(add3(body, up, 0.68), ahead, 0.2), right, 0.17), norm3(add3(up, ahead, 0.15)), [-ahead[0], -ahead[1], -ahead[2]], HAND_CROSS);
                let w = ramp(age, 0, 300) * (1.0 - ramp(age, FLASH, FLASH + 400));
                if age < FLASH + 400 {
                    pose[1] = Some((collar_l, w));
                    pose[0] = track(age, &[(0, collar_r), (SIGN_AT - 350, collar_r), (SIGN_AT, face_sign)], 300).map(|g| (g, w));
                }
            } else if age < FLASH + 400 {
                pose[0] = Some((sign, ramp(age, 0, 200) * (1.0 - ramp(age, FLASH, FLASH + 400))));
            }
            if age >= FLASH && t.stage == 0 {
                t.stage = 1;
                t.home = Some(body);
                gojo_night(t);
                if let Some(h) = t.target {
                    if let Some(tp) = position_of(h.0, h.1) {
                        // Under the flash, both moved (the player, 04/12 evening: "l'adversaire, tu le mets devant moi,
                        // moi je dois avoir le bras sur sa tête; s'il y a des objets, tu le téléportes là où il n'y en a
                        // pas, juste à côté; tu me téléportes moi aussi, derrière lui"): the target on a clear spot
                        // just ahead along the view, its back to the player, the player close behind it, the hand on
                        // its head (at 0.95 m it stopped 40 cm short, gojo-test23).
                        let view = shown_view().map(|(_, d)| norm3([d.0, d.1, 0.0])).filter(|v| len3(*v) > 0.5).unwrap_or(ahead);
                        let spot = gojo_clear_spot(c0, c1, h, body, view).unwrap_or(tp);
                        let fwd = {
                            let f = [spot[0] - body[0], spot[1] - body[1], 0.0];
                            if len3(f) < 0.3 { view } else { norm3(f) }
                        };
                        gojo_place_learning(h, spot);
                        // One Domain in two face to face, else its back to the player (06/12, the player: "soit face à
                        // moi, soit de face, mais moi je vois son dos ... je fais genre 1 fois sur 2 pour les deux").
                        let face = GOJO_DOMAIN_COUNT.fetch_add(1, Ordering::Relaxed) % 2 == 1;
                        GOJO_DOMAIN_FACE.store(face, Ordering::Relaxed);
                        native(N_SET_HEADING, &[h.0, h.1, gojo_domain_heading(fwd).to_bits() as u64]);
                        gojo_place(c0, c1, add3(spot, fwd, -0.55));
                        t.dir = fwd;
                        tracing::info!(moved = len3(sub3(spot, tp)), face_to_face = face, "mod menu: GOJO Domain, the target before the player");
                    }
                }
                gojo_freeze_around(t, c0, c1, body, if tgt { 33_000 } else { 25_000 });
            }
            // The target set on the ground by its feet: once the player has landed under the flash (its tasks cleared
            // first, so that it stands rather than hangs as falling), again in the black, then every 1.5 s until the
            // blow (05/12 night: it floated before the player; 06/12: still, its feet off the ground).
            if let Some(h) = t.target {
                let n = u64::from(t.snaps);
                let due = match n {
                    0 => FLASH + 350,
                    1 => BLACK + 200,
                    _ => BLACK + 200 + (n - 1) * 1_500,
                };
                if due < LIFT_AT.min(KILL - 300) && age >= due && t.scatter == 0 && t.snaps < 100 {
                    t.snaps += 1;
                    if n == 0 {
                        native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
                        native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                    }
                    // Its back to the player, facing the way the two of them face, or face to face (one Domain in two).
                    gojo_level_with(h, c0, c1, Some(gojo_domain_heading(t.dir)));
                }
                // Lifted by the head before the blow (the 1205 video, 32.7 s: the arm raises it), 35 cm.
                if tgt && t.scatter == 0 && age >= LIFT_AT && age < KILL {
                    if let Some((who, asked)) = *GOJO_PLACED.lock().unwrap_or_else(|e| e.into_inner()) {
                        if who == h {
                            if t.home.is_some() && t.mark == 0 {
                                // The height asked before the lift, kept in t.mark's place (its bits).
                                t.mark = u64::from(asked.to_bits()) | 1 << 40;
                            }
                        }
                    }
                    if t.mark >> 40 == 1 {
                        let base = f32::from_bits(t.mark as u32);
                        if let Some(tp) = position_of(h.0, h.1) {
                            let z = base + 0.35 * ramp(age, LIFT_AT, LIFT_AT + 800);
                            native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
                            gojo_place(h.0, h.1, [tp[0], tp[1], z]);
                            native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                        }
                    }
                }
            }
            let centre = add3(body, up, 0.5);
            // The bubble the world is hidden beyond: a sphere whose bottom touches the ground under the player's feet,
            // just big enough to hold the camera. Everything outside it is covered: the ground everywhere but under
            // the feet (it rises from there), the houses round; only the player and who stands within a metre or two
            // of it stay (centred between camera and player, the ground and the house fronts 3 m off still showed:
            // the player, 04/12, "je veux qu'on soit vraiment dans un monde où le domaine nous encercle").
            // With a target, from the camera's leaving it (34.73 s), OUT_R round the two, seen from outside.
            let shown = shown_view();
            // Once the head is crushed, the bottom let down 0.35 m so the body falling at the player's feet stays in
            // (it lay just outside and vanished, gojo-test18); the floor shows about 2 m round then.
            let sink = if t.target.is_some() && t.scatter >= 1 { 0.35 * ramp(age, t.mark, t.mark + 300) } else { 0.0 };
            let feet = body[2] - 0.98 - sink;
            let outside = tgt && age >= OUTSIDE;
            let (bc, br) = if outside {
                ([body[0], body[1], feet - 0.04 + OUT_R], OUT_R)
            } else {
                let (h2, dz) = shown.map_or((16.0, 1.6), |((x, y, z), _)| ((x - body[0]).powi(2) + (y - body[1]).powi(2), z - feet));
                // The camera inside by M at least: |eye - c| <= r - M with c over the feet at r.
                const M: f32 = 0.6;
                let r = if dz > M + 0.15 { ((h2 + dz * dz - M * M) / (2.0 * (dz - M))).clamp(3.0, 40.0) + 0.3 } else { 40.0 };
                ([body[0], body[1], feet - 0.04 + r], r)
            };
            let view = shown.map_or(t.dir, |(_, d)| norm3([d.0, d.1, d.2]));
            let eye = shown.map_or(centre, |((x, y, z), _)| [x, y, z]);
            // With a target, the eclipse where the hole opened: ahead of the two, a little up.
            let eclipse = if tgt { norm3(add3(t.dir, up, 0.35)) } else { norm3(add3(ahead, up, 0.55)) };
            // With a target, in the shots: the eclipse in the picture's upper right, sized to the shot (06/12, the player:
            // "la lune de l'infini ... je veux qu'elle soit visible pendant la cinématique, genre pendant que je lui
            // prends sa tête, à droite"; ahead and up in the sky, it was seen only when the camera could be raised).
            let (eclipse, eclipse_size) = match (tgt, gojo_shot_fov()) {
                (true, Some(fov)) => gojo_in_picture(view, fov, 0.55, 0.38).map_or((eclipse, 0.22), |d| (d, (fov.to_radians() * 0.16).clamp(0.05, 0.22))),
                _ => (eclipse, 0.22),
            };
            if age >= FLASH && age < BLACK {
                shape(bc, br, (1.0, 1.0, 1.0), 1.0 - ramp(age, if tgt { FLASH + 350 } else { FLASH + 1_000 }, BLACK), ORB_FLASH, 1.0, None);
            }
            // Black until the Void has come up (it showed the street lit for half a second between them, gojo-test12).
            if age >= BLACK && age < VOID + 800 {
                shape(bc, br, (0.0, 0.0, 0.0), 1.0 - ramp(age, VOID, VOID + 800), ORB_FLASH, 1.0, None);
            }
            if age >= TUNNEL && age < RINGS + 700 {
                // With a target the 1205 video's tunnel: its cold lines purple.
                let col = if tgt { (0.75, 0.2, 1.0) } else { (1.0, 1.0, 1.0) };
                shape(bc, br, col, ramp(age, TUNNEL, TUNNEL + 300) * (1.0 - ramp(age, RINGS, RINGS + 700)), ORB_STREAKS, 1.0, Some(view));
            }
            // Red rings closing in on the middle of the view (the video's red spiral), then (without a target) the
            // eclipse lit in cyan and magenta before the Void opens; with one, the rings until the hole.
            let rings_end = if tgt { HOLE } else { VOID };
            if age >= RINGS && age < rings_end {
                for k in 0..4u64 {
                    let e = ramp(age, RINGS + k * 180, RINGS + k * 180 + 900);
                    if e > 0.0 && e < 1.0 {
                        shape(add3(eye, view, 6.0), 5.5 - 4.8 * e, (1.0, 0.05, 0.1), 1.5 * (1.0 - e), ORB_RING, 1.0, Some(view));
                    }
                }
            }
            if !tgt && age >= VOID - 500 && age < VOID + 500 {
                let e = ramp(age, VOID - 500, VOID + 500);
                shape(add3(eye, view, 8.0), 1.0 + 1.4 * e, (0.3, 0.9, 1.0), 1.6 * (1.0 - e), ORB_RING, 1.0, Some(view));
                shape(add3(eye, view, 8.0), 1.12 + 1.4 * e, (1.0, 0.3, 0.8), 1.3 * (1.0 - e), ORB_RING, 1.0, Some(view));
            }
            if !tgt && age >= VOID && age < END + 400 {
                // Just past the black, which fades over it.
                shape(bc, br + 0.05, (1.0, 1.0, 1.0), ramp(age, VOID, VOID + 800) * (1.0 - ramp(age, END, END + 400)), ORB_VOID, 1.0, Some(eclipse));
            }
            if tgt && age >= VOID && age < SPARKS + 400 {
                // Its eclipse bigger (0.22 rad), the hole gone into it; seen from outside from 34.73 s, until it bursts.
                let w = ramp(age, VOID, VOID + 800) * (1.0 - ramp(age, SPARKS, SPARKS + 400));
                shape_own!(eclipse_size, bc, br + 0.05, (1.0, 1.0, 1.0), w, ORB_VOID, 1.0, Some(eclipse));
            }
            if !tgt && age >= END && age < DONE {
                shape(bc, br, (1.0, 1.0, 1.0), 1.0 - ramp(age, END + 300, DONE), ORB_FLASH, 1.0, None);
            }
            if tgt {
                let tp_now = if t.scatter == 0 { t.target.and_then(|h| position_of(h.0, h.1)) } else { Some(add3(t.aux, up, -0.66)) };
                let fw = if age < FLASH { ahead } else { t.dir };
                let sd = [fw[1], -fw[0], 0.0];
                let me_head = add3(body, up, 0.64);
                // Face to face (one Domain in two), the shots of its face from beside the two of them, turned a little
                // to the player (from ahead, they filmed the back of its head); `tf` the way its face looks.
                let face = GOJO_DOMAIN_FACE.load(Ordering::Relaxed);
                let tf = if face { [-fw[0], -fw[1], 0.0] } else { fw };
                // The fifteen shots (the video's cuts, docs/custom/DOMAINE_1205.md), cut from one to the next.
                let shot: Option<(u8, [f32; 3], [f32; 3], f32)> = match tp_now {
                    // The mouth over the collar held up, close; the eyes, very close; the face and the hands (the sign
                    // beside the face), coming in a little.
                    _ if age < 1_750 => Some((1, add3(add3(add3(me_head, fw, 0.55), sd, 0.12), up, -0.12), add3(add3(me_head, up, -0.1), fw, 0.05), 32.0)),
                    _ if age < 4_000 => Some((2, add3(add3(add3(me_head, fw, 0.4), sd, 0.04), up, 0.05), add3(add3(me_head, up, 0.05), fw, 0.08), 28.0)),
                    _ if age < FLASH => {
                        let e = ramp(age, 4_000, FLASH);
                        Some((3, add3(add3(add3(me_head, fw, 1.25 - 0.15 * e), sd, 0.12), up, -0.08), add3(me_head, up, -0.14), 40.0))
                    }
                    Some(tp) => {
                        let mid = [(tp[0] + body[0]) * 0.5, (tp[1] + body[1]) * 0.5, (tp[2] + body[2]) * 0.5];
                        let th = add3(tp, up, 0.66);
                        match age {
                            a if a < 8_800 => Some((4, add3(add3(add3(mid, fw, 4.2), sd, 2.0), up, 0.7), add3(mid, up, 0.35), 50.0)),
                            a if a < 11_670 && face => Some((5, add3(add3(add3(th, sd, 1.1 - 0.25 * ramp(a, 8_800, 11_670)), tf, 0.3), up, 0.02), add3(th, up, -0.03), 40.0)),
                            a if a < 11_670 => Some((5, add3(add3(th, fw, 1.15 - 0.25 * ramp(a, 8_800, 11_670)), up, 0.02), add3(th, up, -0.03), 40.0)),
                            a if a < 12_530 => Some((6, add3(add3(me_head, sd, 0.48), fw, 0.12), add3(me_head, fw, 0.1), 30.0)),
                            // From behind the target, low (the video, 12.7 s), the tunnel before it.
                            a if a < HOLE => Some((7, add3(add3(add3(tp, sd, 1.1), fw, -0.25), up, -0.6), add3(add3(tp, fw, 3.0), up, 0.5), 55.0)),
                            a if a < VOID => Some((8, add3(add3(add3(body, fw, -1.9), sd, 0.85), up, 0.75), add3(add3(tp, fw, 3.0), up, 0.6), 50.0)),
                            a if a < HAND_ON => Some((9, add3(add3(add3(mid, fw, 3.4), sd, -2.6), up, 1.4), add3(mid, up, 0.3), 55.0)),
                            a if a < 18_570 && face => Some((10, add3(add3(add3(th, sd, -0.8), tf, 0.3), up, 0.16), add3(th, up, 0.08), 34.0)),
                            a if a < 18_570 => Some((10, add3(add3(add3(th, sd, 0.72), fw, 0.38), up, 0.16), add3(th, up, 0.08), 34.0)),
                            a if a < 22_080 => {
                                let e = ramp(a, 18_570, 22_080);
                                Some((11, add3(add3(add3(mid, sd, 4.6 - 0.9 * e), fw, 0.3), up, 0.55), add3(mid, up, 0.4), 45.0))
                            }
                            a if a < 25_200 => Some((12, add3(add3(add3(tp, fw, 2.5), sd, 0.3), up, 0.55), add3(mid, up, 0.55), 42.0)),
                            a if a < GRIP => Some((13, add3(add3(add3(me_head, fw, 1.0), sd, 0.78), up, 0.02), me_head, 32.0)),
                            a if a < 29_370 && face => Some((14, add3(add3(add3(th, tf, 0.35), sd, 0.9), up, 0.35), add3(th, up, 0.15), 38.0)),
                            a if a < 29_370 => Some((14, add3(add3(add3(th, fw, 0.8), sd, 0.5), up, 0.35), add3(th, up, 0.15), 38.0)),
                            a if a < 30_830 => Some((15, add3(add3(me_head, fw, 1.0), sd, -0.78), me_head, 30.0)),
                            a if a < 32_630 && face => Some((16, add3(add3(add3(th, sd, 0.78), tf, 0.25), up, 0.02), th, 32.0)),
                            a if a < 32_630 => Some((16, add3(add3(th, fw, 0.72), up, 0.02), th, 32.0)),
                            // The locked shot before the two of them (05/12 night), through the blow and the blood.
                            a if a < OUTSIDE => Some((17, add3(add3(add3(tp, fw, 2.2), sd, 0.55), up, 0.5), add3(add3(add3(tp, sub3(body, tp), 0.35), up, 0.55), sd, 0.05), 42.0)),
                            // Far outside, the sphere over the street, slowly drawing back.
                            a if a < END => {
                                let e = ramp(a, OUTSIDE, END);
                                Some((18, add3(add3(add3(mid, fw, 10.0 + 2.0 * e), sd, 8.0 + 1.5 * e), up, 3.5 + 0.8 * e), [body[0], body[1], feet + OUT_R], 50.0))
                            }
                            _ => None,
                        }
                    }
                    None => None,
                };
                if let Some((k, at, look, fov)) = shot {
                    gojo_shot_want(at, look, fov);
                    if t.shot != k && !gojo_shot_failed() {
                        t.shot = k;
                        tracing::info!(shot = k, ?at, ?look, held = gojo_shot_held(), "mod menu: GOJO Domain 1205, shot");
                    }
                }
                // No white strobes through the tunnel since 06/12 (the player, his clip of 01:54 and its picture: "corrige
                // aussi les flash blanc dans le domain expension"; 0.45 white every 280 ms from 8.8 to 11.37 s and 0.9 at
                // 9 s greyed the whole view, its lines on it, half the time).
                // Gojo's eye catching the light (the video's close-up, 11.67 to 12.53 s).
                if age >= 11_670 && age < 12_530 {
                    let e = ramp(age, 11_850, 12_050) * (1.0 - ramp(age, 12_250, 12_530));
                    let glint = add3(add3(add3(body, up, 0.68), t.dir, 0.1), sd, 0.035);
                    shape(glint, 0.012 + 0.02 * e, (0.55, 0.9, 1.0), 2.5 * e, ORB_FLASH, 1.0, None);
                    shape(glint, 0.03 + 0.1 * e, (0.4, 0.8, 1.0), 1.2 * e, ORB_RING, 1.0, Some(sd));
                    gojo_light(glint, (120, 200, 255), 0.6, 15.0 * e);
                }
                // The black hole ringed with light beyond the target (13.87 to 15.93 s), within the bubble (beyond it
                // the black covers all): growing, then gone into the Void's eclipse.
                if age >= HOLE && age < VOID + 300 {
                    let e = ramp(age, HOLE, HOLE + 900);
                    let gone = 1.0 - ramp(age, VOID - 300, VOID + 300);
                    // The 1205 video (14 to 17 s): a big black hole beside the target at its height, a bright white and
                    // blue ring swirling round it, a little gold in it, the target seen from behind before it.
                    let hz = feet + 1.5 - bc[2];
                    let reach = (br * br - hz * hz).max(0.0).sqrt();
                    let hc = add3(add3([body[0], body[1], feet + 1.5], fw, 0.85 * reach), sd, -0.3 * reach);
                    let facing = norm3(sub3(eye, hc));
                    let r0 = (0.6 + 2.6 * e).min(0.42 * reach.max(1.0));
                    let swirl = 1.0 + 0.03 * (secs * 7.0).sin();
                    shape(hc, r0 * swirl, (1.0, 1.0, 1.0), 2.4 * e * gone, ORB_RING, 1.0, Some(facing));
                    shape(hc, r0 * 1.07, (0.55, 0.75, 1.0), 1.7 * e * gone, ORB_RING, 1.0, Some(facing));
                    shape(hc, r0 * 1.16, (1.0, 0.85, 0.6), 0.9 * e * gone, ORB_RING, 1.0, Some(facing));
                    shape(hc, r0 * 1.3, (0.4, 0.6, 1.0), 0.6 * e * gone, ORB_RING, 1.0, Some(facing));
                    gojo_light(hc, (200, 225, 255), 10.0, 45.0 * e * gone);
                }
                // From outside: the dark sphere going white (36 to 37 s), then bursting in sparks (37.4 s).
                if age >= 36_000 && age < SPARKS + 400 {
                    let white = ramp(age, 36_000, 37_000) * (1.0 - ramp(age, SPARKS, SPARKS + 400));
                    shape(bc, br + 0.08, (1.0, 1.0, 1.0), white, ORB_FLASH, 1.0, None);
                    gojo_light(bc, (230, 235, 255), 14.0, 60.0 * white);
                }
                if age >= SPARKS && age < SPARKS + 1_300 {
                    let e = ramp(age, SPARKS, SPARKS + 1_300);
                    let fly = (age - SPARKS) as f32 / 1_000.0;
                    shape(bc, br + 0.3 + 8.0 * e, (0.9, 0.95, 1.0), 1.8 * (1.0 - e), ORB_RING, 1.0, Some(norm3(sub3(eye, bc))));
                    for k in 0..30u32 {
                        let h1 = ((k * 2_654_435_761u32) >> 8) as f32 / 16_777_216.0;
                        let h2 = ((k.wrapping_mul(40_503) ^ 0x5bd1) % 1_000) as f32 / 1_000.0;
                        let ang = h1 * std::f32::consts::TAU;
                        let z = 2.0 * h2 - 1.0;
                        let out = [ang.cos() * (1.0 - z * z).sqrt(), ang.sin() * (1.0 - z * z).sqrt(), z];
                        let p = add3(bc, out, br + fly * (5.0 + 5.0 * h2));
                        shape(p, 0.07 + 0.08 * h1, (0.85, 0.93, 1.0), 2.6 * (1.0 - e), ORB_FLASH, 1.0, None);
                    }
                    gojo_light(bc, (230, 235, 255), 18.0, 80.0 * (1.0 - e));
                }
            }
            match t.target {
                Some(h) => {
                    // The hand on its head (the 1205 video, from 17.2 s), gripping it from 27.42 s, raised and brought
                    // down with all the arm's force on 33.46 s: the head crushed (the player, 04/12: "il explose sa tête
                    // avec la force de son bras").
                    const SLAM_BEFORE: u64 = 220;
                    let slam = KILL - SLAM_BEFORE;
                    if age + 150 >= slam && age < KILL + 650 {
                        GOJO_SLOW_UNTIL.store(now + 120, Ordering::Relaxed);
                    }
                    // The title refusing the scripted camera: the gameplay camera swung round the two of them as before
                    // 05/12 night, 50 degrees to one side, then before the player as the hand rises, and back behind.
                    if age >= VOID + 800 && age < KILL + 2_200 && gojo_shot_failed() {
                        if let Some(tp) = position_of(h.0, h.1) {
                            let lift = KILL - 1_100;
                            let to = norm3([tp[0] - body[0], tp[1] - body[1], 0.0]);
                            let behind = (-to[0]).atan2(to[1]).to_degrees();
                            let round = -50.0 * ramp(age, VOID + 800, lift) + 195.0 * ramp(age, lift, slam);
                            let swing = round * (1.0 - ramp(age, KILL + 1_300, KILL + 2_100));
                            let relative = gojo_cam_yaw(c0, c1, behind + swing, -4.0 * swing.max(0.0) / 145.0);
                            if t.shot < 100 && relative.is_some() {
                                t.shot = 100;
                                tracing::info!(?relative, "mod menu: GOJO Domain, no scripted camera: the gameplay camera swung");
                            }
                            if t.shot == 100 && age >= slam {
                                t.shot = 101;
                                let seen = native(N_CAM_GET_RELATIVE, &[]).map(|r| f32::from_bits(r[0] as u32));
                                tracing::info!(?relative, ?seen, "mod menu: GOJO Domain, the swung camera before the player");
                            }
                        }
                    }
                    if age >= HAND_ON && age < KILL {
                        if let Some(tp) = position_of(h.0, h.1) {
                            let head = add3(tp, up, 0.66);
                            let to = norm3(sub3(head, shoulder_r));
                            let rest = grip(add3(head, up, 0.1), norm3(add3(to, down, 0.3)), down, HAND_OPEN);
                            let held_on = grip(add3(head, up, 0.07), norm3(add3(to, down, 0.35)), down, HAND_CLAW);
                            let raised = grip(add3(add3(head, up, 0.5), to, -0.25), norm3(add3(to, up, 0.6)), norm3(add3(to, down, 0.2)), HAND_CLAW);
                            let crush = grip(add3(head, up, -0.02), norm3(add3(to, down, 0.6)), down, HAND_CLAW);
                            let hand = track(age, &[(0, rest), (GRIP, rest), (GRIP + 450, held_on), (slam - 700, held_on), (slam - 150, raised), (KILL, crush)], 350).unwrap_or(rest);
                            pose[0] = Some((hand, ramp(age, HAND_ON, HAND_ON + 300)));
                            let flicker = 0.6 + 0.4 * ((secs * 19.0).sin() * (secs * 31.0).cos()).abs();
                            gojo_light(head, (220, 230, 255), 2.0, 30.0 * flicker * (1.0 - ramp(age, slam - 700, slam)));
                            if age >= slam {
                                gojo_light(head, (255, 40, 30), 3.0, 40.0);
                            }
                            // The Void's endless knowledge poured into its head on four blows of the sound: a white ring
                            // closing on it, a flash, the light up.
                            for &k in &KNOW {
                                if age >= k && age < k + 500 {
                                    let w = 1.0 - ramp(age, k, k + 400);
                                    let toward = norm3(sub3(head, add3(body, up, 0.6)));
                                    shape(head, 0.12 + 0.6 * w, (0.85, 0.92, 1.0), 1.5 * w, ORB_RING, 1.0, Some(toward));
                                    shape(head, 0.1 + 0.07 * w, (0.9, 0.95, 1.0), 1.3 * w, ORB_FLASH, 1.0, None);
                                    gojo_light(head, (220, 235, 255), 3.0, 55.0 * w);
                                }
                            }
                            // The grip: a cold ring tightening on the head.
                            if age >= GRIP && age < GRIP + 600 {
                                let w = ramp(age, GRIP, GRIP + 600);
                                shape(head, 0.6 - 0.45 * w, (0.5, 0.8, 1.0), 1.6 * (1.0 - w), ORB_RING, 1.0, Some(up));
                            }
                            t.aux = head;
                        }
                    }
                    if age >= KILL && t.scatter == 0 {
                        t.scatter = 1;
                        t.mark = age;
                        // Let go first (05/12 night, the player: "des fois ça explose la tête, des fois non"; it was
                        // still frozen when the shotgun's burst came, and only the drops below always showed).
                        native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
                        // The head burst as the title's shotgun does it, then the title's gore.
                        gojo_head_burst(h, c0, c1);
                        gojo_gore(h);
                        // No head torn off: this version has no dismemberment (`gore 1` to `gore 9`, gojo-test27 and
                        // gojo-test28: fragment break, EXPLODE_PED_HEAD with the player's gun, bullets at the head, the
                        // head's ragdoll bone scaled to 0.01, all leave the head whole; no such native among the 6 616
                        // named). The blood above is all the title can show.
                        // Driven down by the blow, falling where it stood (thrown 1.5 m/s on and -7 down, it slid out of
                        // the bubble, gojo-test18). EXPLODE_PED_HEAD with bare hands (gojo-test22) only made it hold its
                        // head: no burst in this title without a weapon we can name, not kept.
                        gojo_kill_throw(h, c0, c1, Some([0.0, 0.0, -3.0]));
                        t.held_peds.retain(|p| *p != h);
                    }
                    // The title's burst asked once more 150 ms on, the target no longer frozen.
                    if t.scatter == 1 && t.snaps < 200 && age >= t.mark + 150 {
                        t.snaps = 200;
                        let gun = gojo_shotgun(c0, c1);
                        if gun != 0 {
                            let again = native(N_EXPLODE_HEAD, &[h.0, h.1, gun]).is_some();
                            tracing::info!(again, "mod menu: GOJO head burst, asked again");
                        }
                    }
                    // The hand kept down a moment on what is left, then let go.
                    if t.scatter == 1 && age < t.mark + 600 {
                        let to = norm3(sub3(t.aux, shoulder_r));
                        let crush = grip(add3(t.aux, up, -0.12), norm3(add3(to, down, 0.6)), down, HAND_CLAW);
                        pose[0] = Some((crush, 1.0 - ramp(age, t.mark + 300, t.mark + 600)));
                    }
                    // Blood under it once it lies (asked again: given while it stood, nothing may stay).
                    if t.scatter == 1 && age >= t.mark + 900 {
                        t.scatter = 2;
                        native(N_BLOOD_POOLS, &[h.0, h.1]);
                    }
                    // The 1205 video's white (32.7 to 34.3 s): the world behind the two of them white as the target is lifted
                    // and its head bursts, the blood red on it.
                    if age >= WHITE && age < WHITE_END {
                        let w = ramp(age, WHITE, WHITE + 120) * (1.0 - ramp(age, WHITE_END - 250, WHITE_END));
                        shape(bc, br, (1.0, 1.0, 1.0), w, ORB_FLASH, 1.0, None);
                    }
                    // Its head bursting (the video, 7:12), made ours whatever the title shows (05/12 night, the player:
                    // "mets des gouttes pour accentuer et forcer l'explosion de la tête"): a dark red pop and a mist
                    // swelling, two sprays (flat round the head, and up towards the view), then 54 drops of all sizes,
                    // a third of them streaked, and 8 heavier bits, thrown out and up and falling to the floor under
                    // the title's gravity; their clock slowed as the world is (0.3 until 650 ms after the blow).
                    if t.scatter >= 1 && age < t.mark + BLOOD_MS {
                        let a = age - t.mark;
                        let e = ramp(age, t.mark, t.mark + BLOOD_MS);
                        let fade = 1.0 - ramp(age, t.mark + BLOOD_MS - 700, t.mark + BLOOD_MS);
                        // Seconds of flight in the world's time.
                        let fly_s = (a.min(650) as f32 * SLOWMO + a.saturating_sub(650) as f32) / 1_000.0;
                        let floor = body[2] - 0.98 - sink + 0.02;
                        let pop = 1.0 - ramp(age, t.mark + 60, t.mark + 420);
                        if pop > 0.0 {
                            shape(t.aux, 0.08 + 0.16 * ramp(age, t.mark, t.mark + 200), (0.4, 0.0, 0.01), 3.0 * pop, ORB_FLASH, 1.0, None);
                        }
                        let mist = ramp(age, t.mark, t.mark + 500);
                        shape(t.aux, 0.15 + 0.5 * mist, (0.3, 0.0, 0.01), 1.4 * (1.0 - mist), ORB_FLASH, 1.0, None);
                        let spray = ramp(age, t.mark, t.mark + 260);
                        let spray_fade = 1.0 - ramp(age, t.mark + 120, t.mark + 560);
                        shape(t.aux, 0.1 + 1.3 * spray, (0.55, 0.0, 0.02), 2.4 * spray_fade, ORB_RING, 1.0, Some(up));
                        let toward = norm3(add3(sub3(eye, t.aux), up, 0.4));
                        shape(add3(t.aux, toward, 0.05), 0.08 + 0.8 * spray, (0.5, 0.0, 0.02), 2.0 * spray_fade, ORB_RING, 1.0, Some(toward));
                        let g = 9.8f32;
                        for k in 0..62u32 {
                            let heavy = k >= 54;
                            let h1 = ((k * 2_654_435_761u32) >> 8) as f32 / 16_777_216.0;
                            let h2 = ((k.wrapping_mul(40_503) ^ 0x5bd1) % 1_000) as f32 / 1_000.0;
                            let h3 = ((k.wrapping_mul(9_973) + 17) % 997) as f32 / 997.0;
                            let ang = h1 * std::f32::consts::TAU;
                            // Out round the head, up (the blow comes down: they leap up and out), some towards the view.
                            let out = norm3(add3([ang.cos(), ang.sin(), 0.25 + 1.1 * h2], toward, 0.35 * h3));
                            let speed = if heavy { 1.6 + 1.6 * h3 } else { 2.2 + 3.8 * h3 * h3 + 1.2 * h2 };
                            let v = add3([0.0; 3], out, speed);
                            let mut p = add3(add3(t.aux, v, fly_s), up, -0.5 * g * fly_s * fly_s);
                            let landed = p[2] <= floor;
                            if landed {
                                p[2] = floor;
                            }
                            let size = if heavy { 0.045 + 0.03 * h2 } else { 0.012 + 0.03 * h2 * h2 + 0.008 * h3 };
                            let red = if heavy { (0.28, 0.0, 0.01) } else { (0.45 + 0.15 * h3, 0.0, 0.02) };
                            let strength = 2.6 * fade * if landed { 0.7 } else { 1.0 };
                            shape(p, size * if landed { 1.4 } else { 1.0 }, red, strength, ORB_FLASH, 1.0, None);
                            // A streak behind a third of the drops while they fly (motion along their way).
                            if !heavy && !landed && k % 3 == 0 && e < 0.6 {
                                let vel = norm3(add3(v, up, -g * fly_s));
                                // One streak each: the Void, the sprays, the drops and these stay within 96 glows.
                                shape(add3(p, vel, -0.05), size * 0.7, red, strength * 0.8, ORB_FLASH, 1.0, None);
                            }
                        }
                    }
                }
                None => {
                    // The beat-down: the next frozen one still standing, the player put before it, it struck away.
                    if age >= BEAT && age < ORBS - 400 && now >= t.next_boom && t.scatter < BEAT_MOST {
                        t.next_boom = now + BEAT_EACH;
                        // Only those on the same level (one on a roof put the player on it, gojo-test12).
                        let floor = t.home.map_or(body[2], |h| h[2]);
                        let next = t.held_peds.iter().copied().find(|h| {
                            native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0)
                                && position_of(h.0, h.1).is_some_and(|p| (p[2] - floor).abs() < 1.2 && len3(sub3(p, body)) < 25.0)
                                // Seen from where the player stands: the camera follows along that line (one behind a
                                // house corner took the camera into the house, gojo-test20). Unread, let through.
                                && native(N_CLEAR_LOS, &[c0, c1, h.0, h.1, 17, 0]).is_none_or(|r| r[0] & 0xFF != 0)
                        });
                        if t.scatter == 0 {
                            let seen: Vec<_> = t.held_peds.iter().map(|h| native(N_CLEAR_LOS, &[c0, c1, h.0, h.1, 17, 0]).map(|r| r[0] & 0xFF)).collect();
                            tracing::info!(?seen, "mod menu: GOJO beat-down, clear lines of sight");
                        }
                        if let Some(h) = next {
                            if let Some(p) = position_of(h.0, h.1) {
                                t.scatter += 1;
                                let to = norm3([p[0] - body[0], p[1] - body[1], 0.0]);
                                gojo_place(c0, c1, add3(p, to, -1.1));
                                t.dir = to;
                                gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 6.0], to, 16.0)));
                                t.held_peds.retain(|q| *q != h);
                                t.aux = add3(p, up, 0.3);
                                t.mark = age;
                            }
                        } else {
                            t.scatter = BEAT_MOST;
                        }
                    }
                    if t.mark != 0 && age < t.mark + 450 {
                        let e = ramp(age, t.mark, t.mark + 450);
                        pose[0] = Some((grip(add3(add3(shoulder_r, ahead, 0.55), up, 0.05), ahead, left, HAND_FIST), 1.0 - ramp(age, t.mark + 250, t.mark + 450)));
                        shape(t.aux, 0.3 + 2.2 * e, (0.35, 0.95, 1.0), 1.6 * (1.0 - e), ORB_RING, 1.0, Some(ahead));
                        shape(add3(t.aux, up, -1.1), 0.5 + 3.0 * e, (0.35, 0.95, 1.0), 1.2 * (1.0 - e), ORB_RING, 1.0, Some(up));
                        shape(t.aux, 0.25 * (1.0 - e), BLUE, 1.4, ORB_BLUE, 2.0, None);
                    }
                    // Back where it cast, the hands signed, blue at its left and red at its right.
                    if age >= ORBS && t.stage == 1 {
                        t.stage = 3;
                        if let Some(home) = t.home {
                            gojo_place(c0, c1, home);
                        }
                    }
                    if age >= ORBS && age < BURST + 200 {
                        let g = ramp(age, ORBS, ORBS + 900);
                        let chest = add3(add3(body, up, 0.36), ahead, 0.3);
                        pose[0] = Some((grip(chest, up, left, HAND_CLASP), g));
                        let blue_at = add3(add3(body, up, 0.7), left, 1.5);
                        let red_at = add3(add3(body, up, 0.7), right, 1.5);
                        let breathe = 1.0 + 0.08 * (secs * 7.0).sin();
                        shape(blue_at, (0.15 + 0.4 * g) * breathe, BLUE, 1.3, ORB_BLUE, 1.0, None);
                        shape(red_at, (0.12 + 0.3 * g) * breathe, RED, 1.3, ORB_RED, 1.0, None);
                        gojo_light(blue_at, (40, 110, 255), 4.0, 25.0 * g);
                        gojo_light(red_at, (255, 35, 25), 4.0, 25.0 * g);
                    }
                    // The Hollow Purple over all left: killed and thrown out (blasts only within PURPLE_KILL_M).
                    if age >= BURST && t.stage == 3 {
                        t.stage = 4;
                        for h in std::mem::take(&mut t.held_peds) {
                            match position_of(h.0, h.1) {
                                Some(p) if len3(sub3(p, body)) <= PURPLE_KILL_M => {
                                    let away = norm3([p[0] - body[0], p[1] - body[1], 0.0]);
                                    gojo_kill_throw(h, c0, c1, Some(add3([0.0, 0.0, 9.0], away, 22.0)));
                                }
                                _ => {
                                    native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
                                }
                            }
                        }
                        // Far enough not to knock the player down (at 6 m it lay on the ground after, gojo-test12).
                        gojo_boom_shaking(add3(body, ahead, 16.0), true, 0.25);
                        t.booms += 1;
                    }
                    if age >= BURST && age < END + 300 {
                        let e = ramp(age, BURST, BURST + 1_300);
                        shape(centre, 1.0 + 26.0 * e, PURPLE, 1.8 * (1.0 - 0.6 * e), ORB_PURPLE, 1.0, None);
                        shape(add3(body, up, -0.5), 2.0 + 40.0 * e, (0.75, 0.3, 1.0), 1.6 * (1.0 - e), ORB_RING, 1.0, Some(up));
                        gojo_light(centre, (170, 40, 255), 16.0, 80.0 * (1.0 - e));
                        if age >= BURST + 800 {
                            shape(bc, br, (0.95, 0.8, 1.0), ramp(age, BURST + 800, END), ORB_FLASH, 1.0, None);
                        }
                    }
                }
            }
            // With a target, the day given back under the white (06/12, the player's clip of 01:54: "corrige les flash
            // blanc"; given back at the end, the world came back white for two seconds, the picture's brightness set
            // for the night and the Void): the world is seen round the sphere from 34.73 s, the brightness comes back
            // to it before the sphere bursts.
            if tgt && age >= WHITE {
                gojo_day(t);
            }
            if age >= END && t.stage != 2 {
                t.stage = 2;
                gojo_day(t);
                gojo_release(t);
            }
            if age >= DONE {
                done = true;
            }
        }
        // DOMAINE 0.2 SECONDE, after the video's DOMAIN 0.2 (8:13 to 8:25): the hand sign, a white flash, then for
        // 2.5 s the Void over the town (the sky and all beyond 90 m gone to stars, ink and the eclipse, the street
        // still there) and a white glowing sphere round the player; all within 40 m frozen. Since the player's "il sert à
        // quoi? quand je le fais à côté des ennemis, il se passe rien" (04/12 night), as in the anime (their minds
        // flooded for 0.2 s, they drop): as the Void goes, each falls to the ground hurt (a silent, unseen knock, or for
        // those within 4 m of the player, the title's damage), then is held where it lies, out of the fight, until 13 s.
        13 => {
            // On its sound: since 06/12 the player's infinity_void2.mp3 (11.1 s: the voice to 1.3 s, a silence, the
            // blow at 2.9 s loud to 4.1 s, silence to 5 s, its tail to 8 s): the flash on the blow, the Void through
            // it and its silence, the world back as the tail starts (0.8 s, 3.6 s, 13 s before, on a 3.6 s sound).
            const FLASH: u64 = 2_900;
            const SKY: u64 = 5_000;
            const KNOCK: u64 = SKY + 500;
            const PIN: u64 = KNOCK + 1_600;
            const FREE: u64 = 14_400;
            let sign = grip(add3(add3(add3(body, up, 0.5), ahead, 0.3), right, 0.05), up, left, HAND_CROSS);
            if age < FLASH + 300 {
                pose[0] = Some((sign, ramp(age, 0, 200) * (1.0 - ramp(age, FLASH, FLASH + 300))));
            }
            if age >= FLASH && t.stage == 0 {
                t.stage = 1;
                gojo_freeze_around(t, c0, c1, body, FREE - FLASH);
            }
            let centre = add3(body, up, 0.5);
            if age >= FLASH && age < FLASH + 900 {
                let e = ramp(age, FLASH, FLASH + 700);
                let inside = shown_view().map_or(7.0, |((x, y, z), _)| len3(sub3([x, y, z], centre)) + 2.0).max(7.0);
                shape(centre, inside, (1.0, 1.0, 1.0), 1.0 - ramp(age, FLASH + 100, FLASH + 700), ORB_FLASH, 1.0, None);
                shape(add3(body, up, 0.2), 1.0 + 34.0 * e, (0.85, 0.92, 1.0), 1.4 * (1.0 - e), ORB_RING, 1.0, Some(up));
            }
            if age >= FLASH + 200 && age < SKY + 500 {
                let w = ramp(age, FLASH + 200, FLASH + 600) * (1.0 - ramp(age, SKY, SKY + 500));
                // The sky and what stands past 40 m (at 90 m nothing of it showed in town, gojo-test12; the video keeps
                // the houses across the street).
                shape(centre, 40.0, (1.0, 1.0, 1.0), w, ORB_VOID, 1.0, Some(norm3(add3(ahead, up, 0.6))));
                // The glowing sphere at its back, as seen: a white-hot ball with a bluish torn edge (a FLASH seen from
                // outside was a flat grey disc, gojo-test12).
                let view = shown_view().map_or(ahead, |(_, d)| norm3([d.0, d.1, 0.0]));
                let behind = add3(centre, view, 0.9);
                let pulse = 1.0 + 0.05 * (secs * 9.0).sin();
                shape(behind, 1.1 * pulse, (0.8, 0.9, 1.0), 1.1 * w, ORB_BLUE, 1.0, None);
                gojo_light(behind, (200, 225, 255), 6.0, 20.0 * w);
            }
            // They drop: let go, knocked down, hurt.
            if age >= KNOCK && t.stage == 1 {
                t.stage = 2;
                let hands = native(N_UNARMED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
                let (mut knocked, mut hurt) = (0, 0);
                for h in t.held_peds.clone() {
                    native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
                    native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
                    native(N_DAMAGE_PED, &[h.0, h.1, 40, 0, 0, 0, hands, 0]);
                    hurt += 1;
                    if let Some(p) = position_of(h.0, h.1).filter(|p| len3(sub3(*p, body)) > 4.0) {
                        gojo_poke(p, blue_poke());
                        knocked += 1;
                    } else {
                        gojo_throw(h.0, h.1, [0.0, 0.0, -3.0]);
                    }
                }
                t.booms += knocked;
                tracing::info!(held = t.held_peds.len(), knocked, hurt, "mod menu: GOJO DOMAINE 0.2, they drop");
            }
            // Held where they lie (out of the fight) until the end.
            if age >= PIN && t.stage == 2 {
                t.stage = 3;
                GOJO_HOLDING.store(now + (FREE - PIN), Ordering::Relaxed);
                for h in t.held_peds.clone() {
                    native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
                    native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
                }
            }
            if age >= FREE {
                gojo_release(t);
                done = true;
            }
        }
        // VIOLET, after the Hollow Purple clip: the hands clasped before the chest, blue rising at the left and red at
        // the right; the right hand raised before the eyes while the left reaches to the blue; the hands meeting, the
        // left above clawed and the right below open, the two colours drawn in and fused into purple between them;
        // the right arm thrust out, hand clawed, the purple swelling at it, the left hand back at the chest; then the
        // sphere along the view.
        _ => {
            let chest = add3(add3(body, up, 0.36), ahead, 0.28);
            let face = add3(add3(add3(body, up, 0.52), ahead, 0.32), right, 0.06);
            let meet = add3(add3(body, up, 0.38), ahead, 0.5);
            let blue_side = add3(add3(add3(body, up, 0.42), ahead, 0.3), right, -0.62);
            let red_side = add3(add3(add3(body, up, 0.42), ahead, 0.3), right, 0.62);
            let flat_palm = norm3(sub3(up, [t.dir[0] * t.dir[2], t.dir[1] * t.dir[2], t.dir[2] * t.dir[2]]));
            let thrust = grip(add3(shoulder_r, t.dir, 0.62), t.dir, flat_palm, HAND_CLAW);
            // The marks of the sound (`temps.txt`; the anime's Hollow Purple, 04/12: "Ao" the blue, "Aka" the red,
            // the hand before the face, the hands meeting with the purple between them for seconds, the arm thrust
            // out, the launch). Ours: 100, 100, 900, meeting 1500, thrust 2100, launch 2400.
            let marks = gojo_times_all();
            let (ao, aka, fusion) = (marks.ao, marks.aka, marks.fusion);
            let met = fusion + 1_000.min((purple_charge - fusion) * 2 / 5).max(1);
            let thrust_at = purple_charge - 1_500.min((purple_charge - fusion) / 5);
            let right_keys = [
                (0, grip(add3(chest, right, 0.035), up, left, HAND_CLASP)),
                (fusion, grip(face, up, ahead, HAND_OPEN)),
                (met, grip(add3(add3(meet, up, -0.08), ahead, -0.06), ahead, up, HAND_OPEN)),
                (thrust_at.max(met + 1), thrust),
            ];
            let left_keys = [
                (0, grip(add3(chest, right, -0.035), up, right, HAND_CLASP)),
                (fusion, grip(add3(add3(blue_side, right, 0.14), ahead, -0.08), add3(ahead, up, 0.6), right, HAND_CLAW)),
                (met, grip(add3(add3(meet, up, 0.12), ahead, -0.08), add3(ahead, down, 0.5), down, HAND_CLAW)),
                (thrust_at.max(met + 1), grip(add3(add3(chest, up, 0.08), right, -0.06), up, right, HAND_FIST)),
            ];
            // The hand signs with their elbows out to the sides (05/12 night, the anime's Hollow Purple: down and
            // outward left them by the ribs), down and out again as the right arm thrusts.
            let signing = 1.0 - ramp(age, thrust_at.saturating_sub(260), thrust_at);
            let out_r = norm3(add3(add3(right, down, 0.55), ahead, -0.15));
            let usual_r = norm3(add3(down, right, 0.5));
            elbows[0] = Some(norm3(add3(add3([0.0; 3], usual_r, 1.0 - signing), out_r, signing)));
            elbows[1] = Some(norm3(add3(add3(left, down, 0.55), ahead, -0.15)));
            if age < purple_charge {
                let w = ramp(age, 0, 220);
                pose[0] = track(age, &right_keys, 260).map(|g| (g, w));
                pose[1] = track(age, &left_keys, 260).map(|g| (g, w));
                // The two colours: the blue born at the left on "Ao", the red at the right on "Aka", drawn in from the
                // fusion's start, fused into purple when the hands meet; the purple swells between them until the
                // thrust, then goes to the thrust hand.
                let fused = met + 100;
                let pull = ramp(age, fusion, fused);
                let blue_at = add3(blue_side, sub3(meet, blue_side), pull);
                let red_at = add3(red_side, sub3(meet, red_side), pull);
                if age < fused {
                    let blue_grow = ramp(age, ao, ao + 700);
                    let red_grow = ramp(age, aka, aka + 700);
                    let breathe = 1.0 + 0.06 * (secs * 5.0).sin();
                    if age >= ao {
                        gojo_light(blue_at, (40, 110, 255), 4.0, 30.0 * blue_grow);
                        shape(blue_at, (0.05 + 0.13 * blue_grow) * breathe, BLUE, 1.0, ORB_BLUE, 1.0, None);
                    }
                    if age >= aka {
                        gojo_light(red_at, (255, 35, 25), 4.0, 30.0 * red_grow);
                        shape(red_at, (0.04 + 0.09 * red_grow) * breathe, RED, 1.2, ORB_RED, 1.0, None);
                    }
                } else {
                    let born = ramp(age, fused, fused + 300);
                    let out = ramp(age, thrust_at.saturating_sub(200).max(fused), thrust_at + 50);
                    let at = add3(meet, sub3(add3(thrust.at, t.dir, 0.3), meet), out);
                    let r = 0.12 + 0.2 * born + 0.25 * ramp(age, fused + 400, purple_charge);
                    // Crackling while it waits between the hands (the anime's lightning): a flicker of its light.
                    let crackle = if age < thrust_at { 0.8 + 0.4 * ((secs * 23.0).sin() * (secs * 37.0).cos()).abs() } else { 1.0 };
                    gojo_light(at, (170, 40, 255), (4.0 + 6.0 * born) * crackle, 40.0 + 60.0 * born);
                    shape(at, r, PURPLE, (1.2 + 0.6 * born) * crackle, ORB_PURPLE, 1.0, None);
                }
            } else {
                if t.slowed {
                    native(N_TIME_SCALE, &[1f32.to_bits() as u64]);
                    t.slowed = false;
                }
                let gone = (age - purple_charge) as f32 / 1_000.0 * PURPLE_SPEED;
                // The arm let down 0.7 s after the launch over half a second (05/12 night, V4.2's lesson: held out
                // until the sphere was 130 m away, some 2 s, it read frozen).
                pose[0] = Some((Grip { hand: Some(HAND_OPEN), ..thrust }.mix(&thrust, 1.0 - ramp(age, purple_charge, purple_charge + 150)), 1.0 - ramp(age, purple_charge + 700, purple_charge + 1_200)));
                pose[1] = track(age, &left_keys, 260).map(|g| (g, 1.0 - ramp(age, purple_charge, purple_charge + 400)));
                let _ = shoulder_l;
                // Kept over the ground: its lower part grazes it at most.
                // Leaves the hand at its charge size and swells over its first 20 m: at full size 3 m off, it hid
                // the whole view (gojo-anime, 04/12).
                let swell = (gone / 20.0).clamp(0.0, 1.0);
                let size = 0.55 + 1.85 * swell;
                let sphere = over_ground(add3(add3(thrust.at, t.dir, 0.3), t.dir, gone.min(PURPLE_REACH) + 0.9 * size), 0.75 * size);
                gojo_light(sphere, (170, 40, 255), 16.0, 70.0);
                gojo_light(sphere, (240, 200, 255), 4.0, 90.0);
                shape(sphere, size, PURPLE, 1.4, ORB_PURPLE, 1.0, None);
                // A fading trail along its path.
                for (j, back) in [1.2f32, 2.6].iter().enumerate() {
                    if gone > back * size {
                        shape(add3(sphere, t.dir, -back * size), size * (0.75 - 0.2 * j as f32), PURPLE, 0.5 - 0.18 * j as f32, ORB_PURPLE, 1.0, None);
                    }
                }
                shape(sphere, 1.3 * size + 0.25 * (secs * 9.0).sin() * swell, (0.6, 0.2, 1.0), 0.5, ORB_RING, 1.0, Some(t.dir));
                if now >= t.next_boom && gone > 9.0 {
                    gojo_boom(sphere, true);
                    t.booms += 1;
                    t.next_boom = now + 70;
                }
                if tick {
                    t.next = now + 100;
                    // BLEU's pull, merged in (the player, 04/12 evening: "le violet doit être un mélange du bleu et du
                    // rouge, super puissant; tu recopies les propriétés du bleu et du rouge et tu les fusionnes"):
                    // all within 30 m of the sphere drawn in toward it as it passes (passers-by knocked down, parked
                    // cars, the props that break), then swept and thrown out by it below.
                    gojo_pull(t, c0, c1, sphere, 20.0, 30);
                    gojo_pull_props(t, c0, c1, sphere, 16.0, 25);
                    // The path swept since the last look, from the hand at its first: at 70 m/s it moves 5.6 m between
                    // two looks, and two enemies 1 m from the player were never within reach of the sphere itself
                    // (props=0, both alive, session gojo-test7).
                    let from = t.swept.unwrap_or(add3(thrust.at, t.dir, 0.3));
                    t.swept = Some(sphere);
                    let path = sub3(sphere, from);
                    let long = dot3(path, path).max(1e-6);
                    let reach = len3(path) * 0.5 + 1.2 * size + 2.0;
                    let mid = add3(from, path, 0.5);
                    for (h, p, vehicle) in gojo_reach_targets(c0, c1, mid, reach.max(14.0), 30) {
                        let away = sub3(p, sphere);
                        let d = len3(away).max(0.01);
                        if !t.seen.iter().any(|s| s.0 == h) {
                            t.seen.push((h, d, d));
                        }
                        let on = add3(from, path, (dot3(sub3(p, from), path) / long).clamp(0.0, 1.0));
                        let swept = len3(sub3(p, on));
                        // Erased within its reach of its path (the anime's Hollow Purple): two enemies at the player's
                        // side were thrown 30 to 70 m alive, 85 and 101 of 150 (session gojo-test3). Only within
                        // PURPLE_KILL_M of its start: SET_ENTITY_HEALTH on a passer-by some 50 m off read a null
                        // pointer in the title (0xC0000005 at RVA 0x3C13C39, 0.8 s after the two near were killed,
                        // session gojo-test9); farther ones are thrown and blasted as before. Never one whose state
                        // cannot be read.
                        // ROUGE's push, merged in: out of its path and on along it, harder than ROUGE's own.
                        let v = add3([away[0] / d * 22.0, away[1] / d * 22.0, 10.0], t.dir, if vehicle { 60.0 } else { 50.0 });
                        if !vehicle
                            && swept <= 1.2 * size + 2.0
                            && len3(sub3(p, t.at)) <= PURPLE_KILL_M
                            && native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0)
                            && native(N_HEALTH, &[h.0, h.1]).is_some_and(|r| r[0] as u32 as i32 > 0)
                        {
                            // Thrown once dead (frozen until then).
                            gojo_kill_throw(h, c0, c1, Some(v));
                            // Counted in the end line's `props` (VIOLET moves no props).
                            t.props += 1;
                            t.pushes += 1;
                            continue;
                        }
                        gojo_throw(h.0, h.1, v);
                        t.pushes += 1;
                    }
                }
                if gone >= PURPLE_REACH {
                    let end = over_ground(add3(t.at, t.dir, PURPLE_REACH + 3.0), 1.0);
                    for s in [0.0f32, 4.0, -4.0] {
                        gojo_boom_shaking(add3(end, right, s), true, if s == 0.0 { 0.2 } else { 0.0 });
                    }
                    // ROUGE MAX's burst where it ends: a ring of explosions and all within 45 m thrown away.
                    for k in 0..6 {
                        let a = k as f32 * std::f32::consts::TAU / 6.0;
                        gojo_boom(over_ground(add3(add3(end, ahead, 10.0 * a.cos()), right, 10.0 * a.sin()), 0.2), true);
                    }
                    gojo_blast(t, c0, c1, end, 45.0, 48.0, 13.0);
                    t.booms += 9;
                    done = true;
                }
            }
        }
    }
    *GOJO_POSE.lock().unwrap_or_else(|e| e.into_inner()) = if done { [None, None] } else { pose };
    *GOJO_ELBOW.lock().unwrap_or_else(|e| e.into_inner()) = if done { [None, None] } else { elbows };
    *GOJO_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = if gojo_walks(t.kind) && !done { [Some(shoulder_r), Some(shoulder_l)] } else { [None, None] };
    *GOJO_ORBS.lock().unwrap_or_else(|e| e.into_inner()) = if done { Vec::new() } else { orbs };
    // Ended, or stuck (no pass for long, a cutscene): the player given back.
    // (The Domain with a target runs 39.2 s since 06/12.)
    if done || age > 14_000 + blue_ms.max(red_charge).max(purple_charge).max(if t.kind == 12 { 30_000 } else { 20_000 }) {
        // TAKE-DOWN freezes the player itself (also when cut short).
        if t.frozen || t.kind == 11 {
            gojo_free(c0, c1);
        }
        // Those that moved the player: watched until it stands on something again.
        if matches!(t.kind, 7 | 9 | 11 | 12) {
            land_watch_arm(now);
        }
        // A Domain's frozen let go and its clock given back (also when it was cut short).
        gojo_release(t);
        gojo_day(t);
        native(N_STOP_SHAKING, &[1]);
        // A line after every attack, those it touched or not (06/12, the player: "après avoir tué quelqu'un ou après
        // avoir fait une attaque"); not after TELEPORTATION or PROVOCATION.
        if !t.peds.is_empty() || matches!(t.kind, 1..=8 | 11..=13) {
            *GOJO_KILLS.lock().unwrap_or_else(|e| e.into_inner()) = Some((now + 1_500, std::mem::take(&mut t.peds)));
        }
        GOJO_ORBS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *GOJO_POSE.lock().unwrap_or_else(|e| e.into_inner()) = [None, None];
        *GOJO_ELBOW.lock().unwrap_or_else(|e| e.into_inner()) = [None, None];
        *GOJO_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = [None, None];
        // Given back GOJO_GRACE_MS later (fires and cars its explosions lit still blow up).
        if t.protected || t.no_fall {
            *GOJO_UNGUARD.lock().unwrap_or_else(|e| e.into_inner()) = Some((now + GOJO_GRACE_MS, t.protected, t.no_fall));
        }
        if t.slowed {
            native(N_TIME_SCALE, &[1f32.to_bits() as u64]);
        }
        let n = t.seen.len().max(1) as f32;
        let first = t.seen.iter().map(|s| s.1).sum::<f32>() / n;
        let last = t.seen.iter().map(|s| s.2).sum::<f32>() / n;
        tracing::info!(
            technique = GOJO_NAMES[t.kind as usize],
            ms = age,
            targets = t.seen.len(),
            props = t.props,
            pushes = t.pushes,
            explosions = t.booms,
            mean_distance_first = first,
            mean_distance_last = last,
            "mod menu: GOJO technique done (BLEU: last < first when pulled; ROUGE: last > first when pushed)"
        );
        *slot = None;
        GOJO_RUNNING.store(false, Ordering::Relaxed);
    }
}

/// A target touched by a technique: its distance kept (first and last), a passer-by counted for GOJO's lines.
fn gojo_note(t: &mut Technique, h: (u64, u64), d: f32, vehicle: bool) {
    match t.seen.iter_mut().find(|s| s.0 == h) {
        Some(s) => s.2 = d,
        None => {
            t.seen.push((h, d, d));
            if !vehicle {
                t.peds.push(h);
            }
        }
    }
}

/// The characters and vehicles within `reach` of `at` drawn in toward it (round it when close; a passer-by standing
/// knocked down first, as BLEU does).
fn gojo_pull(t: &mut Technique, c0: u64, c1: u64, at: [f32; 3], reach: f32, most: usize) {
    let mut pokes = 0;
    for (h, p, vehicle) in gojo_reach_targets(c0, c1, at, reach * 1.5, most + most / 2) {
        let to = sub3(at, p);
        let d = len3(to).max(0.01);
        gojo_note(t, h, d, vehicle);
        if !vehicle && pokes < 6 && may_knock(&t.knocked, h) && native(N_IS_RAGDOLL, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0) {
            gojo_poke(p, blue_poke());
            t.knocked.push(h);
            t.booms += 1;
            pokes += 1;
        }
        let v = if d < 2.5 {
            [-to[1] / d * 7.0, to[0] / d * 7.0, 1.0]
        } else {
            let speed = (d * 2.5 * BLUE_POWER).clamp(6.0 * BLUE_POWER, 32.0 * BLUE_POWER);
            [to[0] / d * speed, to[1] / d * speed, to[2] / d * speed + if vehicle { 0.5 } else { 1.5 }]
        };
        gojo_throw(h.0, h.1, v);
        t.pushes += 1;
    }
}

/// The props within `reach` of `at` freed and drawn in toward it.
fn gojo_pull_props(t: &mut Technique, c0: u64, c1: u64, at: [f32; 3], reach: f32, most: usize) {
    let me = position_of(c0, c1).unwrap_or(at);
    for (h, p) in gojo_objects(at, reach * 1.5, most + most / 2, me) {
        let to = sub3(at, p);
        let d = len3(to).max(0.01);
        if !t.seen.iter().any(|s| s.0 == h) {
            t.seen.push((h, d, d));
            native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
            native(N_DYNAMIC, &[h.0, h.1, 1]);
            t.props += 1;
        }
        let v = if d < 2.0 { [-to[1] / d * 6.0, to[0] / d * 6.0, 1.5] } else {
            let speed = (d * 3.0 * BLUE_POWER).clamp(6.0 * BLUE_POWER, 26.0 * BLUE_POWER);
            [to[0] / d * speed, to[1] / d * speed, to[2] / d * speed + 1.0]
        };
        gojo_throw(h.0, h.1, v);
        t.pushes += 1;
    }
}

/// The characters, vehicles and props within `reach` of `at` thrown away from it (flat, at `speed`, less far out; up
/// at `lift`), each passer-by knocked down once.
fn gojo_blast(t: &mut Technique, c0: u64, c1: u64, at: [f32; 3], reach: f32, speed: f32, lift: f32) {
    for (h, p, vehicle) in gojo_reach_targets(c0, c1, at, reach, 50) {
        // The one aimed at (TAKE-DOWN, the Domain) never thrown by the blast: the title's camera keeps it in view (the
        // one the player fights), and flung 20 to 35 m it dragged the camera after it, under the ground once
        // (gojo-test28: same rotation, 21, 35, 32 m off for 6 s after the TAKE-DOWN's smash).
        if t.target == Some(h) {
            continue;
        }
        let away = sub3(p, at);
        let d = len3(away).max(0.01);
        let first = !t.seen.iter().any(|s| s.0 == h);
        gojo_note(t, h, d, vehicle);
        if first && !vehicle && may_knock(&t.knocked, h) {
            gojo_poke(p, blue_poke());
            t.knocked.push(h);
        }
        let s = speed * (1.0 - d / (reach * 1.6)).clamp(0.4, 1.0);
        let flat = norm3([away[0], away[1], 0.0]);
        gojo_throw(h.0, h.1, [flat[0] * s, flat[1] * s, lift]);
        t.pushes += 1;
    }
    let me = position_of(c0, c1).unwrap_or(at);
    for (h, p) in gojo_objects(at, reach.min(35.0), 25, me) {
        let away = sub3(p, at);
        if !t.seen.iter().any(|s| s.0 == h) {
            t.seen.push((h, len3(away), len3(away)));
            native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
            native(N_DYNAMIC, &[h.0, h.1, 1]);
            t.props += 1;
        }
        let flat = norm3([away[0], away[1], 0.0]);
        gojo_throw(h.0, h.1, [flat[0] * speed * 0.8, flat[1] * speed * 0.8, lift]);
        t.pushes += 1;
    }
}

/// Where a ray from `from` to `to` first hits (the player left out): the point and the surface's normal.
fn gojo_probe(c0: u64, c1: u64, from: [f32; 3], to: [f32; 3]) -> Option<([f32; 3], [f32; 3])> {
    gojo_probe_of(u32::MAX as u64, (c0, c1), from, to)
}

/// [`gojo_probe`] for some kinds of things only (the title's bits), `but` left out.
fn gojo_probe_of(kinds: u64, but: (u64, u64), from: [f32; 3], to: [f32; 3]) -> Option<([f32; 3], [f32; 3])> {
    let [test, ..] = native(N_PROBE, &[pack(from[0], from[1]), from[2].to_bits() as u64, pack(to[0], to[1]), to[2].to_bits() as u64, kinds, but.0, but.1, 7])?;
    // The result's places: its own buffers (16-byte vectors, the entity's 16 bytes), zeroed (as shots_step does).
    #[repr(C, align(16))]
    struct Place([u64; 4]);
    let (mut hit, mut end, mut normal, mut entity) = (Place([0; 4]), Place([0; 4]), Place([0; 4]), Place([0; 4]));
    let state = native(
        N_PROBE_RESULT,
        &[test & 0xFFFF_FFFF, hit.0.as_mut_ptr() as u64, end.0.as_mut_ptr() as u64, normal.0.as_mut_ptr() as u64, entity.0.as_mut_ptr() as u64, 0],
    );
    if state.is_none() || hit.0[0] & 0xFF == 0 {
        return None;
    }
    let v = |p: &Place| [f32::from_bits(p.0[0] as u32), f32::from_bits((p.0[0] >> 32) as u32), f32::from_bits(p.0[1] as u32)];
    let e = v(&end);
    e.iter().all(|c| c.is_finite() && c.abs() < 1.0e5).then(|| (e, v(&normal)))
}

/// Where the view points (the camera drawn on screen through the reticle), within `reach`.
fn gojo_aim_point(c0: u64, c1: u64, reach: f32) -> Option<[f32; 3]> {
    let ((x, y, z), d) = shown_view()?;
    let from = [x, y, z];
    let d = norm3([d.0, d.1, d.2]);
    gojo_probe(c0, c1, from, add3(from, d, reach)).map(|h| h.0)
}

/// What a technique moves for the player: its vehicle when it is in one, else its character.
fn gojo_mover(c0: u64, c1: u64) -> (u64, u64) {
    match native(N_VEHICLE_OF, &[c0, c1, 0]) {
        Some([v0, v1, ..]) if v0 | v1 != 0 => (v0, v1),
        _ => (c0, c1),
    }
}

/// An entity put at `p` (its centre: a character's pelvis), still.
fn gojo_place(e0: u64, e1: u64, p: [f32; 3]) {
    if p.iter().all(|c| c.is_finite()) {
        native(N_SET_COORDS, &[e0, e1, pack(p[0], p[1]), p[2].to_bits() as u64, 0, 0, 0, 0, 0]);
        native(N_SET_VELOCITY, &[e0, e1, 0, 0]);
    }
}

/// Bone ids of this title (the joaat of their names, which its code holds): SKEL_Head, SKEL_Neck_1.
const BONE_HEAD: u32 = 0x34C5_3E77;
const BONE_NECK: u32 = 0x912C_4DB2;

/// The head torn off as the title breaks a fragment off an entity (_BREAK_ENTITY_FRAGMENT_AT_BONE at each bone given,
/// `how` its third argument), what broke logged (_IS_FRAGMENT_BONE_BROKEN). Whether one broke.
fn gojo_behead(h: (u64, u64), bones: &[u32], how: u64) -> bool {
    let mut any = false;
    for &bone in bones {
        let Some([index, ..]) = native(N_BONE_INDEX, &[h.0, h.1, u64::from(bone)]) else { continue };
        let index = index & 0xFFFF_FFFF;
        if (index as u32 as i32) < 0 {
            continue;
        }
        let done = native(N_BREAK_FRAGMENT, &[h.0, h.1, index, how]).is_some();
        let broken = native(N_FRAGMENT_BROKEN, &[h.0, h.1, index]).map(|r| r[0] & 0xFF);
        tracing::info!(bone = format_args!("{bone:#x}"), index, how, done, ?broken, "mod menu: GOJO head torn off (fragment)");
        any |= broken.is_some_and(|b| b != 0);
    }
    any
}

/// Killed by the title's own damage (APPLY_DAMAGE_TO_PED, bare hands, nobody's): no blast beside the player. The
/// silent blast that put passers-by down flung their bodies up and the camera after them, 30 to 150 m off for
/// seconds (the player's session gojo-joueur2: the Domain's end, both TAKE-DOWNs). Whether it is dead.
fn gojo_damage_kill(h: (u64, u64), c0: u64, c1: u64) -> bool {
    let hands = native(N_UNARMED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    let done = native(N_DAMAGE_PED, &[h.0, h.1, 10_000, 0, 0, 0, hands, 0]).is_some();
    let dead = native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF != 0);
    let health = native(N_HEALTH, &[h.0, h.1]).map_or(-1, |r| r[0] as u32 as i32);
    tracing::info!(done, dead, health, "mod menu: GOJO killed by damage");
    dead || health <= 0
}

/// Which camera the title shows, logged when it changes (gameplay, cinematic, idle, hint: 1 yes, 0 no, 9 unread;
/// far: the view more than 12 m from the player).
static CAM_STATE: AtomicU32 = AtomicU32::new(u32::MAX);
/// Hints stopped (STOP_CODE_GAMEPLAY_HINT with the view far off).
static HINTS_STOPPED: AtomicU32 = AtomicU32::new(0);

/// Since when (waypoint clock, ms) the view is far; 0 not far.
static CAM_FAR_SINCE: AtomicU64 = AtomicU64::new(0);
/// A spell of the camera running wild (10/12 night, the player on Vodka: "quand je saute et que je grimpe des voitures,
/// j'escalade des barres, j'ai la caméra qui part en vrille, c'est revenu"; no `CAM_JUMP_BACK` was logged in any Vodka
/// session: the view never went 7 -> 9 m off). Every pass with SKIN GOJO on, the view more than 6 m off or turning faster
/// than 360°/s opens a spell; when it ends, one line says how far, how fast, how long, how much the body rose, the view
/// mode, which camera, and whether a technique ran, so the next session says what "en vrille" is.
#[derive(Clone, Copy, Default)]
struct CamSpell {
    /// The last pass: its clock (ms) and the view's heading (radians), 0 clock none.
    last_at: u64,
    last_heading: f32,
    /// The spell: since (ms, 0 none), last wild pass, farthest off, fastest turn (°/s), heading turned (°), body rise.
    since: u64,
    wild_at: u64,
    max_off: f32,
    max_turn: f32,
    turned: f32,
    z0: f32,
    max_rise: f32,
    passes: u32,
}
static CAM_SPELL: std::sync::Mutex<CamSpell> = std::sync::Mutex::new(CamSpell { last_at: 0, last_heading: 0.0, since: 0, wild_at: 0, max_off: 0.0, max_turn: 0.0, turned: 0.0, z0: 0.0, max_rise: 0.0, passes: 0 });

/// One pass of [`CamSpell`]: `heading` the shown view's (radians), `off` its distance to the body, `z` the body's height.
/// Returns the spell to log when one has just ended (no wild pass for 400 ms).
fn cam_spell_step(s: &mut CamSpell, now: u64, heading: f32, off: f32, z: f32) -> Option<CamSpell> {
    let turn = if s.last_at != 0 && now > s.last_at {
        let mut d = heading - s.last_heading;
        while d > std::f32::consts::PI {
            d -= std::f32::consts::TAU;
        }
        while d < -std::f32::consts::PI {
            d += std::f32::consts::TAU;
        }
        let dt = (now - s.last_at) as f32 / 1000.0;
        (d.to_degrees(), d.to_degrees().abs() / dt.max(0.001))
    } else {
        (0.0, 0.0)
    };
    s.last_at = now;
    s.last_heading = heading;
    let wild = off > 6.0 || turn.1 > 360.0;
    if wild {
        if s.since == 0 {
            *s = CamSpell { since: now.max(1), z0: z, ..*s };
            s.max_off = 0.0;
            s.max_turn = 0.0;
            s.turned = 0.0;
            s.max_rise = 0.0;
            s.passes = 0;
        }
        s.wild_at = now;
        s.max_off = s.max_off.max(off);
        s.max_turn = s.max_turn.max(turn.1);
        s.turned += turn.0;
        if z.is_finite() && s.z0.is_finite() {
            s.max_rise = s.max_rise.max(z - s.z0);
        }
        s.passes += 1;
        None
    } else if s.since != 0 && now.saturating_sub(s.wild_at) > 400 {
        let done = *s;
        s.since = 0;
        Some(done)
    } else {
        None
    }
}
/// The view mode to set back at the next pass (`camfix` bit 2), u32::MAX none.
static CAM_VIEW_BACK: AtomicU32 = AtomicU32::new(u32::MAX);
/// When the next fix may be tried (ms).
static CAM_NEXT_FIX: AtomicU64 = AtomicU64::new(0);
/// What brings the camera back by default (bits, see `cam_watch`).
const CAM_FIX_DEFAULT: u32 = GUARD_RAGDOLL | CAM_JUMP_BACK;
/// `camfix` bit 128: the gameplay camera thrown out of a sudden (near the player, then more than 9 m off within
/// 1.5 s, no technique, no cinematic nor hint) is brought back by switching the view to another third-person mode for
/// a pass and back. The player (04/12 evening, gojo-joueur5): vaulting a barrier, climbing on a car, the view went 11 to
/// 16 m off for about a second, twice, the body rising 3 m.
const CAM_JUMP_BACK: u32 = 128;
/// When the view was last within 7 m of the player, and since when it is more than 9 m off (0: not).
static CAM_NEAR_AT: AtomicU64 = AtomicU64::new(0);
static CAM_OUT_SINCE: AtomicU64 = AtomicU64::new(0);
/// The player's height when the view was last near (f32 bits), for the log (a climb raises it).
static CAM_NEAR_Z: AtomicU32 = AtomicU32::new(0);
/// What was tried since the view went out (0 nothing, 1 the view mode switched, 2 the heading and pitch reset too):
/// once each per spell out (gojo-joueur7: the switch given every 1.4 s, 7 times, the view held at 11.85 m all along).
static CAM_JUMP_TRIES: AtomicU32 = AtomicU32::new(0);
/// Still out this long after the view mode was switched (ms): the heading and pitch reset too. The player's game of 18/12 at
/// 2 h 43: the view switched 133 ms out, 4.2 km off, flew back 1.4 s through the town; reset at 1.5 s, it was back 26 ms
/// after. Every other time the switch alone had it back within 100 ms.
const CAM_JUMP_RESET_MS: u64 = 450;

/// Every pass with SKIN GOJO on: which camera the title shows, logged when it changes (gameplay, cinematic, idle,
/// hint: 1 yes, 0 no, 9 unread; far: the view more than 15 m from the player), and, when the view stays far 300 ms,
/// what `camfix` asks (bits: 1 _RESET_GAMEPLAY_CAM_HEADING_AND_PITCH, 2 the view mode switched for a pass and back,
/// 4 STOP_GAMEPLAY_CAM_SHAKING, 8 _CAM_SET_GAMEPLAY_HEADING_AND_PITCH 0 0, 16 STOP_CODE_GAMEPLAY_HINT), every 500 ms.
fn cam_watch(c0: u64, c1: u64) {
    let back = CAM_VIEW_BACK.swap(u32::MAX, Ordering::Relaxed);
    if back != u32::MAX {
        native(N_CAM_VIEW_MODE, &[u64::from(back)]);
    }
    let read = |n: usize| native(n, &[]).map_or(9, |r| (r[0] & 0xFF) as u32);
    let (g, c, idle, hint) = (read(N_CAM_GAMEPLAY), read(N_CAM_CINEMATIC), read(N_CAM_IDLE), read(N_CAM_HINT));
    let at = shown_view().map(|((x, y, z), _)| [x, y, z]);
    let off = at.zip(position_of(c0, c1)).map(|(a, b)| len3(sub3(a, b)));
    let far = off.is_some_and(|d| d > 15.0);
    let now = waypoint_clock();
    let since = if far {
        match CAM_FAR_SINCE.load(Ordering::Relaxed) {
            0 => {
                CAM_FAR_SINCE.store(now.max(1), Ordering::Relaxed);
                now
            }
            s => s,
        }
    } else {
        CAM_FAR_SINCE.store(0, Ordering::Relaxed);
        now
    };
    let all = larp_modmenu::features::cam_fix().unwrap_or(CAM_FIX_DEFAULT);
    // Thrown out of a sudden (`CAM_JUMP_BACK`).
    let body_z = position_of(c0, c1).map_or(f32::NAN, |b| b[2]);
    match off {
        Some(d) if d < 7.0 => {
            CAM_NEAR_AT.store(now, Ordering::Relaxed);
            CAM_NEAR_Z.store(body_z.to_bits(), Ordering::Relaxed);
            CAM_OUT_SINCE.store(0, Ordering::Relaxed);
            CAM_JUMP_TRIES.store(0, Ordering::Relaxed);
        }
        Some(d) if d > 9.0 => {
            let out = match CAM_OUT_SINCE.load(Ordering::Relaxed) {
                0 => {
                    CAM_OUT_SINCE.store(now.max(1), Ordering::Relaxed);
                    now
                }
                s => s,
            };
            let near_at = CAM_NEAR_AT.load(Ordering::Relaxed);
            let sudden = near_at != 0 && out.saturating_sub(near_at) < 1_500;
            let tries = CAM_JUMP_TRIES.load(Ordering::Relaxed);
            // The view mode switched once 120 ms out; still out a little later, the heading and pitch reset once; then
            // left alone till the view comes near again.
            let due = match tries {
                0 => now.saturating_sub(out) >= 120,
                1 => now.saturating_sub(out) >= CAM_JUMP_RESET_MS,
                _ => false,
            };
            if all & CAM_JUMP_BACK != 0 && sudden && (g, c, idle, hint) == (1, 0, 0, 0) && !gojo_active() && due && now >= CAM_NEXT_FIX.load(Ordering::Relaxed) {
                CAM_NEXT_FIX.store(now + if tries == 0 { CAM_JUMP_RESET_MS - 120 } else { 1_000 }, Ordering::Relaxed);
                CAM_JUMP_TRIES.store(tries + 1, Ordering::Relaxed);
                let mode = (0..5u32).find(|&m| native(N_CAM_IN_VIEW_MODE, &[u64::from(m)]).is_some_and(|r| r[0] & 0xFF != 0));
                if tries == 0 {
                    // Third person only (first person is never thrown out; switching to it would flash it for a pass).
                    if let Some(m) = mode.filter(|m| *m <= 2) {
                        native(N_CAM_VIEW_MODE, &[if m == 0 { 1 } else { 0 }]);
                        CAM_VIEW_BACK.store(m, Ordering::Relaxed);
                    }
                } else {
                    native(N_CAM_RESET, &[]);
                }
                let rose = body_z - f32::from_bits(CAM_NEAR_Z.load(Ordering::Relaxed));
                let how = if tries == 0 { "view mode switched" } else { "heading and pitch reset" };
                tracing::info!(off = d, ?mode, out_ms = now - out, near_ms_before = out - near_at, rose, how, "mod menu: camera thrown out of a sudden, brought back");
            }
        }
        _ => {}
    }
    // The camera running wild (`CamSpell`): logged when a spell ends, at most one line a second.
    if let (Some(d), Some((_, dir))) = (off, shown_view()) {
        let heading = (-dir.0).atan2(dir.1);
        let ended = cam_spell_step(&mut CAM_SPELL.lock().unwrap_or_else(|e| e.into_inner()), now, heading, d, body_z);
        static LOGGED: AtomicU64 = AtomicU64::new(0);
        if let Some(sp) = ended.filter(|sp| sp.passes >= 2 && now >= LOGGED.load(Ordering::Relaxed)) {
            LOGGED.store(now + 1_000, Ordering::Relaxed);
            let mode = (0..5u32).find(|&m| native(N_CAM_IN_VIEW_MODE, &[u64::from(m)]).is_some_and(|r| r[0] & 0xFF != 0));
            tracing::info!(ms = sp.wild_at - sp.since, passes = sp.passes, max_off = sp.max_off, max_turn_deg_s = sp.max_turn, turned_deg = sp.turned, rose = sp.max_rise, ?mode, gameplay = g, cinematic = c, idle, hint, technique = gojo_active(), tries = CAM_JUMP_TRIES.load(Ordering::Relaxed), "mod menu: camera ran wild");
        }
    }
    let fix = all & 31;
    if far && fix != 0 && now.saturating_sub(since) >= 300 && now >= CAM_NEXT_FIX.load(Ordering::Relaxed) {
        CAM_NEXT_FIX.store(now + 500, Ordering::Relaxed);
        if fix & 1 != 0 {
            native(N_CAM_RESET, &[]);
        }
        let mut mode = None;
        if fix & 2 != 0 {
            mode = (0..5u32).find(|&m| native(N_CAM_IN_VIEW_MODE, &[u64::from(m)]).is_some_and(|r| r[0] & 0xFF != 0));
            if let Some(m) = mode {
                native(N_CAM_VIEW_MODE, &[if m == 4 { 1 } else { 4 }]);
                CAM_VIEW_BACK.store(m, Ordering::Relaxed);
            }
        }
        if fix & 4 != 0 {
            native(N_CAM_STOP_SHAKE, &[1]);
        }
        if fix & 8 != 0 {
            native(N_CAM_HEADING_PITCH, &[0, 0, 1.0f32.to_bits() as u64, 0]);
        }
        if fix & 16 != 0 {
            native(N_STOP_HINT, &[1]);
            HINTS_STOPPED.fetch_add(1, Ordering::Relaxed);
        }
        let wanted = native(N_GET_WANTED, &[c0, c1]).map_or(9, |r| r[0] & 0xFFFF_FFFF);
        tracing::info!(fix, ?off, held_ms = now - since, ?mode, wanted, "mod menu: camera held far, brought back");
    }
    let ragdoll = native(N_IS_RAGDOLL, &[c0, c1]).map_or(9, |r| (r[0] & 0xFF != 0) as u32);
    let s = ragdoll * 100_000 + g * 10_000 + c * 1_000 + idle * 100 + hint * 10 + u32::from(far);
    if CAM_STATE.swap(s, Ordering::Relaxed) != s {
        let stopped = HINTS_STOPPED.load(Ordering::Relaxed);
        let wanted = native(N_GET_WANTED, &[c0, c1]).map_or(9, |r| r[0] & 0xFFFF_FFFF);
        let body = position_of(c0, c1);
        let guard = SKIN_GUARD.load(Ordering::Relaxed);
        tracing::info!(gameplay = g, cinematic = c, idle, hint, far, ragdoll, guard, ?off, ?at, ?body, stopped, wanted, "mod menu: camera now");
    }
}

/// What keeps the player on its feet while SKIN GOJO is on (bits of `camfix`, given every second): 32 no ragdoll
/// (SET_PED_CAN_RAGDOLL 0, from the player's impacts 0, SET_RAGDOLL_BLOCKING_FLAGS all), 64 SET_ENTITY_PROOFS all.
/// The guard's bits given now (0 none), and when next.
static SKIN_GUARD: AtomicU32 = AtomicU32::new(0);
static SKIN_GUARD_NEXT: AtomicU64 = AtomicU64::new(0);
const GUARD_RAGDOLL: u32 = 32;
const GUARD_PROOFS: u32 = 64;
const GUARD_ALL_FLAGS: u64 = 0xFFFF_FFFF;

/// Every pass with SKIN GOJO on (`on`), or once when it goes off: the guard given, again every second, or taken back
/// (the ragdoll given back unless PAS DE RAGDOLL or INFINI GOJO holds it).
fn skin_guard(c0: u64, c1: u64, on: bool, no_ragdoll: bool) {
    let want = if on { larp_modmenu::features::cam_fix().unwrap_or(CAM_FIX_DEFAULT) & (GUARD_RAGDOLL | GUARD_PROOFS) } else { 0 };
    let had = SKIN_GUARD.load(Ordering::Relaxed);
    let now = waypoint_clock();
    if want == had && (want == 0 || now < SKIN_GUARD_NEXT.load(Ordering::Relaxed)) {
        return;
    }
    SKIN_GUARD_NEXT.store(now + 1_000, Ordering::Relaxed);
    SKIN_GUARD.store(want, Ordering::Relaxed);
    if want & GUARD_RAGDOLL != 0 {
        native(N_CAN_RAGDOLL, &[c0, c1, 0]);
        native(N_RAGDOLL_FROM_IMPACT, &[c0, c1, 0]);
        native(N_RAGDOLL_BLOCK, &[c0, c1, GUARD_ALL_FLAGS]);
    } else if had & GUARD_RAGDOLL != 0 {
        native(N_RAGDOLL_UNBLOCK, &[c0, c1, GUARD_ALL_FLAGS]);
        native(N_RAGDOLL_FROM_IMPACT, &[c0, c1, 1]);
        if !no_ragdoll && !GOJO_INFINITY_ON.load(Ordering::Relaxed) && !gojo_active() {
            native(N_CAN_RAGDOLL, &[c0, c1, 1]);
        }
    }
    if want & GUARD_PROOFS != 0 {
        native(N_PROOFS, &[c0, c1, GUARD_ALL_FLAGS, 1]);
    } else if had & GUARD_PROOFS != 0 {
        native(N_PROOFS, &[c0, c1, 0, 0]);
    }
    if want != had {
        tracing::info!(want, had, "mod menu: GOJO keeps the player on its feet");
    }
}

/// Whether the guard holds the player's ragdoll off now (then nothing gives it back).
fn skin_guard_ragdoll() -> bool {
    SKIN_GUARD.load(Ordering::Relaxed) & GUARD_RAGDOLL != 0
}

/// `boom <m>`: a seen grenade `m` metres before the player (the camera tests: the player's camera went far when blasts
/// hit it, gojo-joueur3).
/// `blast 21` to `blast 30`: instead, the nearest character alive within 15 m thrown away from the player at
/// (n - 20) x 6 m/s (does the title's camera follow the one the player fights when it is flung?).
fn boom_test(c0: u64, c1: u64, m: u32) {
    let Some(body) = position_of(c0, c1) else { return };
    if m > 20 {
        let speed = (m - 20) as f32 * 6.0;
        let nearest = gojo_targets(c0, c1, body, 15.0, 8)
            .into_iter()
            .find(|(h, _, vehicle)| !vehicle && native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0));
        if let Some((h, p, _)) = nearest {
            let away = norm3([p[0] - body[0], p[1] - body[1], 0.0]);
            gojo_poke(p, blue_poke());
            gojo_throw(h.0, h.1, [away[0] * speed, away[1] * speed, speed * 0.3]);
            tracing::info!(speed, distance = len3(sub3(p, body)), "mod menu: TEST fling");
        } else {
            tracing::info!("mod menu: TEST fling: nobody within 15 m");
        }
        return;
    }
    let ahead = shown_view().map_or([1.0, 0.0, 0.0], |(_, d)| norm3([d.0, d.1, 0.0]));
    let at = add3(body, ahead, m as f32);
    gojo_boom(at, true);
    tracing::info!(m, ?at, "mod menu: TEST boom");
}

/// `gore <n>` on the nearest character alive within 8 m: 1 the head's fragment broken, 2 the neck's, 3 the head's
/// with 0, 4 killed by damage, 5 the Domain's kill (damage packs, head and neck, then damage), 6 killed first, then
/// head and neck broken.
fn gore_test(c0: u64, c1: u64, way: u32) {
    let Some(body) = position_of(c0, c1) else { return };
    let Some((h, p, _)) = gojo_targets(c0, c1, body, 8.0, 8)
        .into_iter()
        .filter(|(h, _, vehicle)| !vehicle && native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0))
        .min_by(|a, b| len3(sub3(a.1, body)).total_cmp(&len3(sub3(b.1, body))))
    else {
        tracing::info!(way, "mod menu: TEST gore: nobody alive within 8 m");
        return;
    };
    tracing::info!(way, distance = len3(sub3(p, body)), "mod menu: TEST gore");
    match way {
        1 => { gojo_behead(h, &[BONE_HEAD], 1); }
        2 => {
            gojo_damage_kill(h, c0, c1);
            gojo_head_scale(h, 0.01);
        }
        3 => { gojo_head_scale(h, 0.01); }
        4 => { gojo_damage_kill(h, c0, c1); }
        5 => {
            gojo_gore(h);
            gojo_behead(h, &[BONE_HEAD, BONE_NECK], 1);
            gojo_damage_kill(h, c0, c1);
        }
        6 => {
            gojo_damage_kill(h, c0, c1);
            gojo_behead(h, &[BONE_HEAD, BONE_NECK], 1);
        }
        7 => {
            let weapon = gojo_gun(c0, c1);
            let done = native(N_EXPLODE_HEAD, &[h.0, h.1, weapon]).is_some();
            tracing::info!(weapon = format_args!("{weapon:#x}"), done, "mod menu: TEST gore EXPLODE_PED_HEAD");
        }
        8 | 9 => {
            let weapon = gojo_gun(c0, c1);
            gojo_head_shot(h, body, weapon, if way == 8 { 1 } else { 3 });
        }
        // A shotgun (04/12 night): EXPLODE_PED_HEAD and pellets owned by the player; 11 the Domain's blood after.
        10 => gojo_head_burst(h, c0, c1),
        11 => {
            gojo_head_burst(h, c0, c1);
            gojo_gore(h);
        }
        _ => {}
    }
}

/// The head's bone scaled (_SET_PED_RAGDOLL_BONE_SCALE, the same on the three axes), logged.
fn gojo_head_scale(h: (u64, u64), s: f32) {
    for bone in [BONE_HEAD, BONE_NECK] {
        let Some([index, ..]) = native(N_BONE_INDEX, &[h.0, h.1, u64::from(bone)]) else { continue };
        let index = index & 0xFFFF_FFFF;
        if (index as u32 as i32) < 0 {
            continue;
        }
        let done = native(N_BONE_SCALE, &[h.0, h.1, index, pack(s, s), s.to_bits() as u64]).is_some();
        tracing::info!(bone = format_args!("{bone:#x}"), index, s, done, "mod menu: GOJO head bone scaled");
    }
}

/// The player's best gun (GET_BEST_PED_WEAPON, else the one in hand), its hash.
fn gojo_gun(c0: u64, c1: u64) -> u64 {
    let best = native(N_BEST_WEAPON, &[c0, c1, 0]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    let hand = native(N_SELECTED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    let unarmed = native(N_UNARMED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
    tracing::info!(best = format_args!("{best:#x}"), hand = format_args!("{hand:#x}"), unarmed = format_args!("{unarmed:#x}"), "mod menu: GOJO guns");
    if best != 0 && best != unarmed { best } else { hand }
}

/// Real bullets of `weapon` into the head from half a metre before it (on the player's side), nobody's: the title's own
/// head-shot gore.
fn gojo_head_shot(h: (u64, u64), body: [f32; 3], weapon: u64, shots: u32) {
    let Some(p) = position_of(h.0, h.1) else { return };
    let head = add3(p, [0.0, 0.0, 1.0], 0.66);
    let toward = norm3(sub3(body, p));
    let from = add3(add3(head, toward, 0.5), [0.0, 0.0, 1.0], 0.1);
    for _ in 0..shots {
        let done = native(N_SHOOT_BULLET, &[pack(from[0], from[1]), from[2].to_bits() as u64, pack(head[0], head[1]), head[2].to_bits() as u64, 500, 1, weapon, 0, 0, 1, (-1.0f32).to_bits() as u64, 0]).is_some();
        tracing::info!(weapon = format_args!("{weapon:#x}"), done, "mod menu: GOJO head shot");
    }
}

/// A shotgun's hash (the player's own if it has one, else the first of the weapon list's shotguns; 0 without the list,
/// `LARP_MOD_MENU_WEAPONS`): the player, 04/12 night, "je sais qu'avec un fusil à pompe, tu peux faire ça dans le jeu"
/// (the head burst). gojo-test28's bullets and EXPLODE_PED_HEAD were an assault rifle's (AdB FRA, its best weapon).
fn gojo_shotgun(c0: u64, c1: u64) -> u64 {
    let kind = larp_modmenu::weapons::KINDS.iter().position(|k| k.0 == "shotgun").unwrap_or(usize::MAX);
    let guns: Vec<u64> = larp_modmenu::weapons::weapons().iter().filter(|e| usize::from(e.kind) == kind).map(|e| u64::from(e.hash)).collect();
    let own = guns.iter().copied().find(|&g| native(N_HAS_WEAPON, &[c0, c1, g, 0, 0]).is_some_and(|r| r[0] & 0xFF != 0));
    own.or_else(|| guns.first().copied()).unwrap_or(0)
}

/// The head burst as a shotgun at point-blank range does it in this title (the player): EXPLODE_PED_HEAD with a
/// shotgun, then its pellets from 0.4 m into the head (silent, unseen, the player their owner, 500 each), five a little
/// apart. Logged; what it shows is to be seen in game.
fn gojo_head_burst(h: (u64, u64), c0: u64, c1: u64) {
    let Some(p) = position_of(h.0, h.1) else { return };
    let gun = gojo_shotgun(c0, c1);
    if gun == 0 {
        tracing::info!("mod menu: GOJO head burst: no shotgun known (LARP_MOD_MENU_WEAPONS unset)");
        return;
    }
    let exploded = native(N_EXPLODE_HEAD, &[h.0, h.1, gun]).is_some();
    let head = add3(p, [0.0, 0.0, 1.0], 0.66);
    let body = position_of(c0, c1).unwrap_or(add3(p, [1.0, 0.0, 0.0], 1.0));
    let toward = norm3([body[0] - p[0], body[1] - p[1], 0.0]);
    let side = [toward[1], -toward[0], 0.0];
    let mut shot = 0;
    for k in 0..5 {
        let spread = (k as f32 - 2.0) * 0.03;
        let from = add3(add3(add3(head, toward, 0.4), [0.0, 0.0, 1.0], 0.12), side, spread);
        let to = add3(add3(head, side, spread * 0.5), toward, -0.3);
        shot += native(N_SHOOT_BULLET, &[pack(from[0], from[1]), from[2].to_bits() as u64, pack(to[0], to[1]), to[2].to_bits() as u64, 500, 1, gun, c0, c1, 0, (-1.0f32).to_bits() as u64, 0]).is_some() as u32;
    }
    let dead = native(N_DEAD, &[h.0, h.1]).map(|r| r[0] & 0xFF);
    tracing::info!(gun = format_args!("{gun:#x}"), exploded, shot, ?dead, "mod menu: GOJO head burst, a shotgun at the head");
}

/// The time slowed for a cinematic shot until then (`waypoint_clock`, ms; 0 none), and whether it is now.
static GOJO_SLOW_UNTIL: AtomicU64 = AtomicU64::new(0);
/// The take-downs begun since the start: every second one a BLACK FLASH.
static TAKEDOWN_COUNT: AtomicU32 = AtomicU32::new(0);

/// The Domains with a target cast (one in two face to face) and whether this one is (06/12).
static GOJO_DOMAIN_COUNT: AtomicU32 = AtomicU32::new(0);
static GOJO_DOMAIN_FACE: AtomicBool = AtomicBool::new(false);

/// The Domain's target's heading (degrees, the title's: 0 north, counter-clockwise) for the two of them facing `fwd`:
/// its back to the player, or turned to it when face to face.
fn gojo_domain_heading(fwd: [f32; 3]) -> f32 {
    if GOJO_DOMAIN_FACE.load(Ordering::Relaxed) {
        fwd[0].atan2(-fwd[1]).to_degrees()
    } else {
        (-fwd[0]).atan2(fwd[1]).to_degrees()
    }
}
static GOJO_SLOWED: AtomicBool = AtomicBool::new(false);
/// How slow (SET_TIME_SCALE).
const SLOWMO: f32 = 0.3;

/// Every pass: the time slowed while a shot wants it, given back after (SET_TIME_SCALE, in a script's call only: our
/// passes at the cheat processing run where no script runs; tried again at the next pass).
fn gojo_slowmo_step() {
    let want = waypoint_clock() < GOJO_SLOW_UNTIL.load(Ordering::Relaxed);
    if GOJO_SLOWED.load(Ordering::Relaxed) == want || !IN_SCRIPT.load(Ordering::Relaxed) {
        return;
    }
    if native(N_TIME_SCALE, &[(if want { SLOWMO } else { 1.0f32 }).to_bits() as u64]).is_some() {
        GOJO_SLOWED.store(want, Ordering::Relaxed);
        tracing::info!(slowed = want, "mod menu: GOJO slow motion");
    }
}

/// LOCAL (05/12 night, the player: the Domain's automatic camera "bug, faut vraiment que ça lock comme si j'appuyais sur
/// R3 pour la touche qui fait la caméra opposée, donc devant moi"): a scripted camera held before the player while a
/// shot wants it. The gameplay camera's heading set each pass did not hold: asked 145 degrees round, it read -0.5 to
/// 1.4 at the blow in four Domains of 05/12 (sessions 17-03-09 and 22-47-49); the heading it was reckoned from is the
/// entity's, which our drawing turns away from.
struct ShotCam {
    /// The camera (0: none).
    handle: u32,
    /// Wanted until then (`waypoint_clock`, ms), where, looking at what, how wide.
    until: u64,
    at: [f32; 3],
    look: [f32; 3],
    fov: f32,
    /// Its own turn (pitch, roll, yaw in radians), for a source's scene: then it is there at once, as a cut, and back sooner.
    turn: Option<[f32; 3]>,
    /// Let go at (ms; 0 not letting go): destroyed once the way back to the gameplay camera is over.
    leaving: u64,
    /// The title would not make one this Domain: the gameplay camera's heading is used instead.
    failed: bool,
    /// The script whose call made it and turned it on (0: unknown): turned off and destroyed in that script's call.
    owner: u32,
    /// Destroyed at (ms; 0: not watching): until 4 s after, the gameplay camera is checked to be back.
    released: u64,
    /// Let go again from other scripts since the release (logged once).
    again: u32,
    /// The way back to the gameplay camera chosen at the release (ms; 0 a cut).
    out: u64,
    /// Carried with someone: his handle and where he was when `at` and `look` were set. At each script's call his place is read
    /// again and both moved as far: set only at our passes (every 15 ms at most), the giant's camera lagged him by a frame on some
    /// pictures and not on others.
    with: Option<(u64, u64, [f32; 3])>,
}
static GOJO_SHOT: std::sync::Mutex<ShotCam> =
    std::sync::Mutex::new(ShotCam { handle: 0, until: 0, at: [0.0; 3], look: [0.0; 3], fov: 45.0, turn: None, leaving: 0, failed: false, owner: 0, released: 0, again: 0, out: 0, with: None });
/// Waited for the owner script's call before the camera is let go from another one (ms).
const SHOT_OWNER_WAIT_MS: u64 = 3_000;
/// The way into the shot and back out of it (ms).
const SHOT_IN_MS: u64 = 700;
const SHOT_OUT_MS: u64 = 900;
/// Out of a source's scene.
const SCENE_OUT_MS: u64 = 350;
/// Out of a source's scene, eased only when the gameplay camera looks within this of its way (degrees); else a cut, as the
/// source cuts back to its fight's camera. The player's games of 17 and 18/12: eased 350 ms, the view swung 90 to 168
/// degrees at up to 1 890 degrees a second after every time stop and every scene of JOTARO and DIO.
const SCENE_EASED_DEG: f32 = 45.0;

/// The way back out of a source's scene whose camera looked along `scene_yaw` (radians), the gameplay camera along
/// `gameplay_yaw` (degrees, unread: None): ms, 0 a cut.
fn scene_out(scene_yaw: f32, gameplay_yaw: Option<f32>) -> u64 {
    let off = gameplay_yaw.map(|g| ((g - scene_yaw.to_degrees() + 540.0).rem_euclid(360.0) - 180.0).abs());
    if off.is_some_and(|o| o <= SCENE_EASED_DEG) { SCENE_OUT_MS } else { 0 }
}

/// RENDER_SCRIPT_CAMS's slots for a shot that begins: at once for a source's scene.
fn shot_in(turn: Option<[f32; 3]>) -> [u64; 6] {
    if turn.is_some() { [1, 0, 0, 1, 0, 0] } else { [1, 1, SHOT_IN_MS, 1, 0, 0] }
}

/// A shot wanted for the next 200 ms: the camera at `at` looking at `look`.
fn gojo_shot_want(at: [f32; 3], look: [f32; 3], fov: f32) {
    let mut s = GOJO_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    s.until = waypoint_clock() + 200;
    (s.at, s.look, s.fov, s.turn, s.with) = (at, look, fov, None, None);
}

/// The same, carried with `c` (standing at `him` now) until the next pass.
fn gojo_shot_with(at: [f32; 3], look: [f32; 3], fov: f32, c: (u64, u64), him: [f32; 3]) {
    let mut s = GOJO_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    s.until = waypoint_clock() + 200;
    (s.at, s.look, s.fov, s.turn, s.with) = (at, look, fov, None, Some((c.0, c.1, him)));
}

/// The same for a source's scene: looking along `ahead`, turned so (pitch, roll, yaw in radians), no way in.
fn shot_turned(at: [f32; 3], ahead: [f32; 3], turn: [f32; 3], fov: f32) {
    let mut s = GOJO_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    s.until = waypoint_clock() + 120;
    (s.at, s.look, s.fov, s.turn, s.with) = (at, add3(at, ahead, 5.0), fov, Some(turn), None);
}

/// The scene's camera while one is asked for: where, its turn, its width (the films').
#[cfg(test)]
fn shot_now() -> Option<([f32; 3], [f32; 3], f32)> {
    let s = GOJO_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    s.turn.filter(|_| waypoint_clock() < s.until).map(|t| (s.at, t, s.fov))
}

/// Whether the shot is on (else the caller turns the gameplay camera itself).
fn gojo_shot_held() -> bool {
    let s = GOJO_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    s.handle != 0 && s.leaving == 0
}

/// Whether the title refused the shot this time.
/// The shot's width (degrees, the title's vertical field) while it is on.
fn gojo_shot_fov() -> Option<f32> {
    let s = GOJO_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    (s.handle != 0 && s.leaving == 0).then_some(s.fov)
}

/// The direction seen at (`x`, `y`) of the picture (-1 to 1 from its middle to its edges, y up) for a camera looking
/// along `view` with a vertical field of `fov` degrees, 16:9. None when looking straight up or down.
fn gojo_in_picture(view: [f32; 3], fov: f32, x: f32, y: f32) -> Option<[f32; 3]> {
    let right = [view[1], -view[0], 0.0];
    if len3(right) < 1e-3 {
        return None;
    }
    let right = norm3(right);
    // The camera's up: right x view.
    let cam_up = [right[1] * view[2] - right[2] * view[1], right[2] * view[0] - right[0] * view[2], right[0] * view[1] - right[1] * view[0]];
    let tv = (fov.to_radians() * 0.5).tan();
    Some(norm3(add3(add3(view, right, x * tv * 16.0 / 9.0), cam_up, y * tv)))
}

fn gojo_shot_failed() -> bool {
    GOJO_SHOT.lock().unwrap_or_else(|e| e.into_inner()).failed
}

/// Every pass (in a script's call only, as the time scale): the shot made when wanted, moved to where it is wanted,
/// eased back to the gameplay camera when no longer wanted and destroyed after.
/// Since 06/12 (the player's clip of 01:54, second Domain: "la caméra s'est bloquée"; the log said "back to the
/// gameplay camera" and the gameplay camera never rendered again, the shot's last place kept 36 s on): the script
/// cameras' rendering is asked per script, and our passes run in the call of whichever script is at the hook. The
/// camera is turned on, off and destroyed in the call of the script that made it (another one's 3 s at most after
/// the end); for 4 s after, the gameplay camera not rendering, rendering is let go again from each script's call.
fn gojo_shot_step() {
    if !IN_SCRIPT.load(Ordering::Relaxed) {
        return;
    }
    let now = waypoint_clock();
    let here = current_script_id();
    let mut s = GOJO_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    let own = s.owner == 0 || here == s.owner;
    let wanted = now < s.until;
    let v = |p: [f32; 3]| [pack(p[0], p[1]), p[2].to_bits() as u64];
    // Made only in the usual script's call (the one at the hook every frame): made in script 26, the camera could
    // never be turned off again once that script stopped coming (the player, 11/12: frozen after MALEVOLENT SHRINE,
    // "still_there=true", the shot's last place kept on).
    let (usual, seen) = script_usual();
    let may_make = seen < SCRIPT_SEEN_ENOUGH || here == usual;
    if wanted {
        if s.handle == 0 && !s.failed && may_make {
            // GTA V's scripted camera's name (this title's own are unknown; refused, the gameplay camera is turned).
            let name = u64::from(joaat("DEFAULT_SCRIPTED_CAMERA"));
            let [a0, a1] = v(s.at);
            let made = native(N_CAM_CREATE, &[name, a0, a1, 0, 0, s.fov.to_bits() as u64, 1, 2]).map(|r| r[0] as u32);
            let exists = made.filter(|&c| c != 0 && c != u32::MAX).and_then(|c| native(N_CAM_EXISTS, &[u64::from(c)]).map(|r| (c, r[0] & 0xFF != 0)));
            match exists {
                Some((c, true)) => {
                    s.handle = c;
                    s.leaving = 0;
                    s.owner = here;
                    s.released = 0;
                    native(N_CAM_ACTIVE, &[u64::from(c), 1]);
                    native(N_CAM_RENDER, &shot_in(s.turn));
                    tracing::info!(camera = c, script = here, "mod menu: GOJO shot, the scripted camera on");
                }
                _ => {
                    s.failed = true;
                    tracing::info!(?made, ?exists, "mod menu: GOJO shot, no scripted camera made (the gameplay camera is turned instead)");
                }
            }
        }
        if s.handle != 0 {
            if s.leaving != 0 && own {
                // Wanted again while leaving: back on.
                s.leaving = 0;
                native(N_CAM_ACTIVE, &[u64::from(s.handle), 1]);
                native(N_CAM_RENDER, &shot_in(s.turn));
            }
            // Carried: as far as he went since our pass.
            let moved = s.with.and_then(|(c0, c1, then)| position_of(c0, c1).map(|p| sub3(p, then))).filter(|d| d.iter().all(|v| v.is_finite()) && len3(*d) < 3.0);
            let (at, look) = moved.map_or((s.at, s.look), |d| (add3(s.at, d, 1.0), add3(s.look, d, 1.0)));
            let ([a0, a1], [l0, l1]) = (v(at), v(look));
            native(N_CAM_COORD, &[u64::from(s.handle), a0, a1, 0]);
            // (A build without that native: it looks the same way, level.)
            let turned = s.turn.is_some_and(|t| {
                let [t0, t1] = v(t);
                native(N_CAM_TURN, &[u64::from(s.handle), t0, t1, 2, 0]).is_some()
            });
            if !turned {
                native(N_CAM_POINT, &[u64::from(s.handle), l0, l1]);
            }
            native(N_CAM_FOV, &[u64::from(s.handle), s.fov.to_bits() as u64]);
        }
        return;
    }
    // No longer wanted since (ms).
    let gone = s.until;
    if s.handle != 0 && s.leaving == 0 && (own || now >= gone + SHOT_OWNER_WAIT_MS) {
        s.out = match s.turn {
            Some(t) => scene_out(t[2], native(N_CAM_ROT, &[2]).map(|r| f32::from_bits(r[1] as u32)).filter(|y| y.is_finite())),
            None => SHOT_OUT_MS,
        };
        native(N_CAM_RENDER, &[0, u64::from(s.out != 0), s.out, 1, 0, 0]);
        s.leaving = now.max(1);
        tracing::info!(script = here, owner = s.owner, ms = s.out, "mod menu: GOJO shot, back to the gameplay camera");
    }
    let out = s.out;
    if s.handle != 0 && s.leaving != 0 && now >= s.leaving + out + 100 && (own || now >= s.leaving + out + SHOT_OWNER_WAIT_MS) {
        native(N_CAM_DESTROY, &[u64::from(s.handle), 0]);
        let left = native(N_CAM_EXISTS, &[u64::from(s.handle)]).is_some_and(|r| r[0] & 0xFF != 0);
        tracing::info!(camera = s.handle, script = here, owner = s.owner, still_there = left, "mod menu: GOJO shot, the scripted camera destroyed");
        s.handle = 0;
        s.leaving = 0;
        s.released = now.max(1);
        s.again = 0;
    }
    // Watched 4 s after: the gameplay camera not back, rendering let go from this script's call (once each 300 ms).
    if s.handle == 0 && s.released != 0 {
        if now > s.released + 4_000 {
            s.released = 0;
            s.owner = 0;
        } else if now > s.released + 300 + u64::from(s.again) * 300 {
            let gameplay = native(N_CAM_GAMEPLAY, &[]).is_some_and(|r| r[0] & 0xFF != 0);
            if !gameplay {
                native(N_CAM_RENDER, &[0, 0, 0, 1, 0, 0]);
                s.again += 1;
                tracing::info!(script = here, owner = s.owner, again = s.again, "mod menu: GOJO shot, the gameplay camera not back: let go again");
            } else {
                s.released = 0;
                s.owner = 0;
            }
        }
    }
    // Tried again at the next shot.
    if s.handle == 0 && now > s.until + 2_000 {
        s.failed = false;
    }
}

/// The Domain's target set on the ground as the player stands (05/12 night, the player: "la cible est en lévitation
/// devant moi, elle est pas sol à sol avec moi"): its height the player's own over the ground, the ground under each
/// read; frozen, it keeps it. Placed at the ground's height + 1 m, it could hang over it (the title's characters stand
/// lower) and stayed there frozen.
/// Since 06/12 (the player: "le perso dans le domain expension n'est toujours pas au sol, il a plus de hauteur que moi
/// et touche pas le sol avec ses pieds"; its entity stood within 3 cm of the player's in the log): set by its feet. The
/// lowest of its foot and toe bones is put as far over the ground under it as the player's own lowest is over the
/// ground under the player (the ankle bones stand a few cm up); the entity rule above when the bones are not read.
/// Called again about every 1.5 s until the blow, frozen as it is.
/// Since 06/12 night (the player: "toujours pas au sol"; session 2026-12-06_01-02-03: set at 8.71 it read 9.74 a
/// second later, at 8.94 it read 9.97: the title puts a frozen character 1.03 m over the height asked, its feet 1 m
/// off the ground): the offset learnt from the last placing (what it reads against what was asked) and taken off; and
/// its heading given again each time (it faced the player in the shots that wanted its face, unfrozen to turn it).
fn gojo_level_with(h: (u64, u64), c0: u64, c1: u64, heading: Option<f32>) {
    let (Some(tp), Some(me)) = (position_of(h.0, h.1), position_of(c0, c1)) else { return };
    let under_me = ground_below(me[0], me[1], me[2] + 0.5);
    let under_it = ground_below(tp[0], tp[1], tp[2] + 0.5);
    let by_entity = match (under_me, under_it) {
        (Some(gm), Some(gt)) if (gt - gm).abs() < 0.6 && (me[2] - gm) > 0.5 && (me[2] - gm) < 1.4 => gt + (me[2] - gm),
        _ => me[2],
    };
    // A foot between 0.4 and 1.4 m under its entity: else a bone read wrong.
    let foot_it = gojo_feet_low(h).filter(|f| (tp[2] - f) > 0.4 && (tp[2] - f) < 1.4);
    let foot_me = gojo_feet_low((c0, c1)).filter(|f| (me[2] - f) > 0.4 && (me[2] - f) < 1.4);
    let clear = match (foot_me, under_me) {
        (Some(f), Some(g)) if (f - g) > -0.1 && (f - g) < 0.35 => (f - g).clamp(0.0, 0.25),
        _ => 0.08,
    };
    let z = match (foot_it, under_it) {
        // The ground under it plausible (0.3 to 2.5 m under its entity), the change at most 0.8 m.
        (Some(f), Some(gt)) if (tp[2] - gt) > 0.3 && (tp[2] - gt) < 2.5 => tp[2] + (gt + clear - f).clamp(-0.8, 0.8),
        _ => by_entity,
    };
    let offset = gojo_place_offset(h, tp[2]);
    let turned = heading.map(|w| (w, native(N_HEADING, &[h.0, h.1]).map(|r| f32::from_bits(r[0] as u32))));
    let off_heading = turned.is_some_and(|(w, r)| r.is_none_or(|r| ((r - w + 540.0).rem_euclid(360.0) - 180.0).abs() > 10.0));
    if (tp[2] - z).abs() > 0.02 || off_heading {
        native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
        gojo_place_learning(h, [tp[0], tp[1], z - offset]);
        if let Some((w, _)) = turned {
            native(N_SET_HEADING, &[h.0, h.1, w.to_bits() as u64]);
            native(N_DESIRED_HEADING, &[h.0, h.1, w.to_bits() as u64]);
        }
        native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
        tracing::info!(was = tp[2], wanted = z, asked = z - offset, offset, by_entity, ?foot_it, ?foot_me, ?under_it, ?under_me, clear, player = me[2], ?turned, "mod menu: GOJO Domain, the target set on the ground by its feet");
    }
}

/// The last height asked for a character (who, z asked), to learn what the title adds to it.
static GOJO_PLACED: std::sync::Mutex<Option<((u64, u64), f32)>> = std::sync::Mutex::new(None);

/// A character placed, the height asked kept (see [`gojo_place_offset`]).
fn gojo_place_learning(h: (u64, u64), p: [f32; 3]) {
    gojo_place(h.0, h.1, p);
    *GOJO_PLACED.lock().unwrap_or_else(|e| e.into_inner()) = Some((h, p[2]));
}

/// What the title added to the height last asked for `h`, now that it reads `z` (0 to 1.6 m; 1.03 seen for a frozen
/// character; 1.0 before it is known).
fn gojo_place_offset(h: (u64, u64), z: f32) -> f32 {
    match *GOJO_PLACED.lock().unwrap_or_else(|e| e.into_inner()) {
        Some((who, asked)) if who == h && (-0.1..1.6).contains(&(z - asked)) => (z - asked).max(0.0),
        _ => 1.0,
    }
}

/// The lowest of a character's foot and toe bones (world z), if the title's skeleton gives any.
fn gojo_feet_low(h: (u64, u64)) -> Option<f32> {
    let mut low: Option<f32> = None;
    for name in ["SKEL_L_Foot", "SKEL_R_Foot", "SKEL_L_Toe0", "SKEL_R_Toe0"] {
        let Some([index, ..]) = native(N_BONE_INDEX, &[h.0, h.1, u64::from(joaat(name))]) else { continue };
        let index = index as u32 as i32;
        if index < 0 {
            continue;
        }
        let Some((x, y, z)) = native(N_BONE_POSITION, &[h.0, h.1, index as u64]).map(vector) else { continue };
        if !(x.is_finite() && y.is_finite() && z.is_finite()) || (x, y, z) == (0.0, 0.0, 0.0) {
            continue;
        }
        low = Some(low.map_or(z, |l| l.min(z)));
    }
    low
}

/// The gameplay camera turned to look along `yaw` (world heading, degrees), through its heading relative to the
/// player's ([`N_CAM_RELATIVE`]); in a script's call only.
fn gojo_cam_yaw(c0: u64, c1: u64, yaw: f32, pitch: f32) -> Option<f32> {
    if !IN_SCRIPT.load(Ordering::Relaxed) {
        return None;
    }
    let ped = native(N_HEADING, &[c0, c1]).map(|r| f32::from_bits(r[0] as u32)).filter(|h| h.is_finite())?;
    let relative = (yaw - ped + 540.0).rem_euclid(360.0) - 180.0;
    native(N_CAM_RELATIVE, &[relative.to_bits() as u64, pitch.to_bits() as u64, 1.0f32.to_bits() as u64])?;
    Some(relative)
}

/// The head crushed, as the title's gore has it: its damage packs of a head blown and a body thrown (GTA V's names,
/// their hashes: one this title lacks finds nothing), the face splashed, blood under the body.
fn gojo_gore(h: (u64, u64)) {
    for name in ["Explosion_Large", "BigHitByVehicle", "SCR_Torture", "Splashback_Face_0", "Splashback_Face_1"] {
        let done = native(N_DAMAGE_PACK, &[h.0, h.1, u64::from(joaat(name)), 0f32.to_bits() as u64, 1f32.to_bits() as u64]);
        tracing::info!(name, done = done.is_some(), "mod menu: GOJO damage pack");
    }
    native(N_BLOOD_POOLS, &[h.0, h.1]);
}

/// A passer-by put down (SET_ENTITY_HEALTH 0, the player the killer) when it is alive and within PURPLE_KILL_M of the
/// player; else, or without that native, a blast at it.
fn gojo_kill(h: (u64, u64), c0: u64, c1: u64) {
    gojo_kill_throw(h, c0, c1, None);
}

/// Those to put down: frozen first, killed at a later pass, then let go (and thrown, when asked). SET_ENTITY_HEALTH
/// crashed the title four times on passers-by (0xC0000005 reading 0x20: VIOLET's sweep, gojo-test9; the Domain's
/// beat-down, gojo-test11; its Hollow Purple, gojo-test13 and gojo-test14), never on the test enemies. Read in the
/// title (04/12): the ped health setter (0x144BEFAE0) takes, for some entities, a way that makes them a component
/// on the spot (0x141A448F0) and reads it back without a check: null when it could not be made. Made a mission
/// entity first, the passer-by still crashed it (gojo-test14). The passers-by are therefore put down as the title's
/// own explosions do it, which never crashed in hundreds of deaths: a silent, unseen blast at them; only the test
/// enemies get SET_ENTITY_HEALTH.
/// Who, when (ms), how fast thrown once dead, the killer.
static GOJO_DOOMED: std::sync::Mutex<Vec<((u64, u64), u64, Option<[f32; 3]>, (u64, u64))>> = std::sync::Mutex::new(Vec::new());
/// How long a doomed one stays frozen before it is killed (ms; a few passes).
const DOOM_MS: u64 = 120;

fn gojo_doomed_pending() -> bool {
    !GOJO_DOOMED.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

/// [`gojo_kill`], then thrown at `v` once dead.
fn gojo_kill_throw(h: (u64, u64), c0: u64, c1: u64, v: Option<[f32; 3]>) {
    let Some(p) = position_of(h.0, h.1) else { return };
    let alive = native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0) && native(N_HEALTH, &[h.0, h.1]).is_some_and(|r| r[0] as u32 as i32 > 0);
    if !alive {
        return;
    }
    let near = position_of(c0, c1).is_some_and(|b| len3(sub3(p, b)) <= PURPLE_KILL_M);
    if !near {
        gojo_boom(p, true);
        return;
    }
    let mut doomed = GOJO_DOOMED.lock().unwrap_or_else(|e| e.into_inner());
    if doomed.iter().any(|d| d.0 == h) {
        return;
    }
    native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
    doomed.push((h, waypoint_clock() + DOOM_MS, v, (c0, c1)));
}

/// The doomed whose time has come: killed while still frozen, let go, thrown.
fn gojo_doom_step(now: u64) {
    let due: Vec<_> = {
        let mut doomed = GOJO_DOOMED.lock().unwrap_or_else(|e| e.into_inner());
        let (due, wait): (Vec<_>, Vec<_>) = doomed.drain(..).partition(|d| now >= d.1);
        *doomed = wait;
        due
    };
    for (h, _, v, (c0, c1)) in due {
        // One the world took away while it waited (a passer-by goes as the game likes) is asked nothing more.
        if position_of(h.0, h.1).is_none() {
            tracing::info!(handle = h.1, "mod menu: GOJO doomed, gone already");
            continue;
        }
        let alive = native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0);
        native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
        if alive {
            let foe = FOES.lock().unwrap_or_else(|e| e.into_inner()).1.contains(&h);
            // The test enemies by SET_ENTITY_HEALTH; the others by the title's damage (the silent blast, kept for those it
            // leaves standing, flung the bodies and the camera after them: gojo-joueur2).
            if !(foe && native(N_SET_HEALTH, &[h.0, h.1, 0, c0, c1, 0, 0]).is_some()) && !gojo_damage_kill(h, c0, c1) {
                if let Some(p) = position_of(h.0, h.1) {
                    tracing::warn!("mod menu: GOJO damage left it standing, the silent blast instead");
                    gojo_put_down(add3(p, [0.0, 0.0, 1.0], 0.3));
                }
            }
        }
        if let Some(v) = v {
            gojo_throw(h.0, h.1, v);
        }
    }
}

/// TELEPORTATION's arrival: where the view points within 70 m, a little back from what it hits; on top of it when it
/// is a wall looked up at (a building's roof), else on the ground there; 45 m along the view when nothing is hit
/// (in the air, looking up). The character's centre, 1 m above where it stands.
/// Where one stands (the pelvis, a metre over the ground) at what the view's ray from `cam` along `d` meets within `reach`
/// metres: short of a wall, on the top of one looked up at; `None` when it meets nothing.
fn reticle_stand(c0: u64, c1: u64, cam: [f32; 3], d: [f32; 3], reach: f32) -> Option<[f32; 3]> {
    let stand = |p: [f32; 3], from: f32| ground_below(p[0], p[1], from).map(|g| [p[0], p[1], g + 1.0]);
    let (end, normal) = gojo_probe(c0, c1, cam, add3(cam, d, reach))?;
    let back = add3(end, d, -0.8);
    let spot = if normal[2] < 0.5 && d[2] > 0.15 {
        // A wall looked up at: its top, just past the edge.
        let over = add3(end, norm3([d[0], d[1], 0.0]), 1.5);
        stand(over, end[2] + 80.0).filter(|p| p[2] > end[2]).or_else(|| stand(back, back[2] + 3.0))
    } else {
        stand(back, back[2] + 3.0)
    };
    Some(spot.unwrap_or([back[0], back[1], back[2] + 1.0]))
}

/// Where the reticle points, to stand there: what the view's ray meets within `reach` metres, else `None`.
fn reticle_spot(c0: u64, c1: u64, reach: f32) -> Option<[f32; 3]> {
    let ((x, y, z), d) = shown_view()?;
    reticle_stand(c0, c1, [x, y, z], norm3([d.0, d.1, d.2]), reach)
}

fn gojo_teleport_to(c0: u64, c1: u64, body: [f32; 3]) -> [f32; 3] {
    let Some(((x, y, z), d)) = shown_view() else { return body };
    let cam = [x, y, z];
    let d = norm3([d.0, d.1, d.2]);
    let stand = |p: [f32; 3], from: f32| ground_below(p[0], p[1], from).map(|g| [p[0], p[1], g + 1.0]);
    let to = match reticle_stand(c0, c1, cam, d, 70.0) {
        Some(spot) => spot,
        None => {
            let far = add3(cam, d, 45.0);
            if d[2] > 0.25 { far } else { stand(far, far[2] + 40.0).unwrap_or(far) }
        }
    };
    // The ground met near (the camera looks a little down: 3 to 20 m in the player's session
    // 2026-12-04_08-01-22_gojo-video-joueur): 30 m ahead along the view, stopped before what stands in the way.
    let flat = norm3([d[0], d[1], 0.0]);
    let ahead = len3([to[0] - body[0], to[1] - body[1], 0.0]);
    let to = if ahead < 25.0 && d[2] > -0.6 && ground_below(to[0], to[1], to[2] + 0.5).is_some_and(|g| (to[2] - 1.0 - g).abs() < 0.6) {
        let eye = add3(body, [0.0, 0.0, 0.6], 1.0);
        let far = add3(eye, flat, 30.0);
        let reach = gojo_probe(c0, c1, eye, far).map_or(30.0, |(end, _)| (len3(sub3(end, eye)) - 1.0).max(ahead));
        let p = add3(eye, flat, reach);
        ground_below(p[0], p[1], p[2] + 3.0).map_or(to, |g| [p[0], p[1], g + 1.0])
    } else {
        to
    };
    if len3(sub3(to, body)) < 2.0 {
        body
    } else {
        to
    }
}

/// The one a technique is aimed at: the character the player aims at, else the nearest passer-by ahead (along `dir`,
/// within a cone) within `reach`; never the player, its guards or the dead.
/// The character the player aims at (free aim), if any.
fn gojo_aimed(_c0: u64, _c1: u64) -> Option<(u64, u64)> {
    #[repr(C, align(16))]
    struct Out([u64; 4]);
    let mut aimed = Out([0; 4]);
    let aiming = native(N_FREE_AIM_AT, &[player_index(), aimed.0.as_mut_ptr() as u64]).is_some_and(|r| r[0] & 0xFF != 0);
    (aiming && aimed.0[0] | aimed.0[1] != 0).then_some((aimed.0[0], aimed.0[1]))
}

fn gojo_pick(c0: u64, c1: u64, body: [f32; 3], dir: [f32; 3], reach: f32) -> Option<(u64, u64)> {
    #[repr(C, align(16))]
    struct Out([u64; 4]);
    let mut aimed = Out([0; 4]);
    let aiming = native(N_FREE_AIM_AT, &[player_index(), aimed.0.as_mut_ptr() as u64]).is_some_and(|r| r[0] & 0xFF != 0);
    let candidates = gojo_targets(c0, c1, body, reach, 30);
    let alive = |h: (u64, u64)| native(N_DEAD, &[h.0, h.1]).is_none_or(|r| r[0] & 0xFF == 0);
    if aiming && aimed.0[0] | aimed.0[1] != 0 {
        let h = (aimed.0[0], aimed.0[1]);
        if candidates.iter().any(|(c, _, vehicle)| *c == h && !vehicle) && alive(h) {
            return Some(h);
        }
    }
    let flat = norm3([dir[0], dir[1], 0.0]);
    // Ahead first (within 53 degrees of the view), the nearer and the more ahead the better; else whoever is within
    // 6 m on any side (an attacker beside or behind: TAKE-DOWN answered "nobody ahead" with a fighter punching the
    // player 1.7 m away, session gojo-test3); else the nearest on the view's side.
    let people: Vec<((u64, u64), f32, f32)> = candidates
        .into_iter()
        .filter(|(h, _, vehicle)| !vehicle && alive(*h))
        .map(|(h, p, _)| {
            let to = sub3(p, body);
            let d = len3(to).max(0.01);
            (h, d, (to[0] * flat[0] + to[1] * flat[1]) / d)
        })
        .collect();
    let best = |keep: &dyn Fn(f32, f32) -> bool| {
        people.iter().filter(|(_, d, along)| keep(*d, *along)).min_by(|a, b| (a.1 * (2.0 - a.2)).total_cmp(&(b.1 * (2.0 - b.2)))).map(|x| x.0)
    };
    best(&|_, along| along > 0.6).or_else(|| best(&|d, _| d <= 6.0)).or_else(|| best(&|_, along| along > 0.0))
}

/// The Domain's spot for its target (its pelvis): 1.6 m from the player along the view, else turned up to 80 degrees
/// either side, else 2.4 m off; on the player's level (its ground within 0.9 m), the way there and a ring 0.6 m round it
/// at the chest free of anything (rays, the target itself left out). None when none is free.
fn gojo_clear_spot(c0: u64, c1: u64, h: (u64, u64), body: [f32; 3], view: [f32; 3]) -> Option<[f32; 3]> {
    let chest = add3(body, [0.0, 0.0, 1.0], 0.4);
    for dist in [1.6f32, 2.4] {
        for deg in [0.0f32, 25.0, -25.0, 50.0, -50.0, 80.0, -80.0] {
            let (s, c) = deg.to_radians().sin_cos();
            let d = [view[0] * c - view[1] * s, view[0] * s + view[1] * c, 0.0];
            let at = add3(body, d, dist);
            let Some(g) = ground_below(at[0], at[1], body[2] + 1.0) else { continue };
            if (g + 1.0 - body[2]).abs() > 0.9 {
                continue;
            }
            let spot = [at[0], at[1], g + 1.0];
            let mid = add3(spot, [0.0, 0.0, 1.0], 0.4);
            // The way from the player's chest (the target, standing in it, is not a wall).
            if gojo_probe(c0, c1, chest, mid).is_some_and(|(e, _)| len3(sub3(e, mid)) > 0.3) && gojo_probe(h.0, h.1, chest, mid).is_some() {
                continue;
            }
            let ring = [[1.0f32, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];
            if ring.iter().any(|r| gojo_probe(h.0, h.1, mid, add3(mid, [r[0], r[1], 0.0], 0.6)).is_some()) {
                continue;
            }
            return Some(spot);
        }
    }
    None
}

/// The Domain's night: the clock kept (to give back) and put at midnight, held.
fn gojo_night(t: &mut Technique) {
    let hours = native(N_CLOCK_HOURS, &[]).map(|r| r[0] & 0xFF);
    let minutes = native(N_CLOCK_MINUTES, &[]).map(|r| r[0] & 0xFF);
    if let (Some(h), Some(m)) = (hours, minutes) {
        if h < 24 && m < 60 {
            t.clock = Some((h, m));
            native(N_CLOCK, &[0, 0, 0, 0]);
            native(N_PAUSE_CLOCK, &[1]);
        }
    }
}

/// The clock given back after the Domain (held only if HEURE FIGEE is on).
fn gojo_day(t: &mut Technique) {
    if let Some((h, m)) = t.clock.take() {
        native(N_CLOCK, &[h, m, 0, 0]);
        native(N_PAUSE_CLOCK, &[u64::from(larp_modmenu::features::on(larp_modmenu::Feature::FreezeTime))]);
    }
}
/// The passers-by within 40 m of `body` (24 at most) and the target frozen where they are (`_ms`: no longer used).
/// The passers-by within 40 m of `body` (24 at most) and the target frozen where they are, standing still for `ms`.
/// Until when (ms) a Domain holds those round the player: the test enemies are not sent back at it meanwhile (told
/// to fight every 2 s, the Domain's target kept punching through the Void, gojo-test16).
static GOJO_HOLDING: AtomicU64 = AtomicU64::new(0);

fn gojo_freeze_around(t: &mut Technique, c0: u64, c1: u64, body: [f32; 3], ms: u64) {
    GOJO_HOLDING.store(waypoint_clock() + ms, Ordering::Relaxed);
    let mut held: Vec<(u64, u64)> = gojo_targets(c0, c1, body, 40.0, 24)
        .into_iter()
        .filter(|(h, _, vehicle)| !vehicle && native(N_DEAD, &[h.0, h.1]).is_none_or(|r| r[0] & 0xFF == 0))
        .map(|(h, _, _)| h)
        .collect();
    if let Some(h) = t.target {
        if !held.contains(&h) {
            held.insert(0, h);
        }
    }
    // Frozen only: standing still given while frozen kept a character frozen for good (the player, `hold 4`,
    // session gojo-test2); the domain's passers-by were never let go.
    for h in &held {
        native(N_CLEAR_TASKS, &[h.0, h.1, 1]);
        native(N_FREEZE_POSITION, &[h.0, h.1, 1]);
        if !t.peds.contains(h) {
            t.peds.push(*h);
        }
    }
    t.held_peds = held;
}

/// GOJO SATORU's fighting style (the player, 04/12 evening: "le plus avancé que tu puisses trouver avec des coups de
/// pied en priorité et des coups de poing en rafale"): with SKIN GOJO, in a fight, each blow the player throws is
/// drawn as the next of a chain, kicks first: a roundhouse, a spinning hook kick, a flurry of punches, a front snap
/// kick, and an axe kick that throws the target far in a blue ring; the chain starts again after a pause.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Blow {
    Roundhouse,
    SpinHook,
    Flurry,
    Snap,
    Axe,
}

const COMBO: [Blow; 5] = [Blow::Roundhouse, Blow::SpinHook, Blow::Flurry, Blow::Snap, Blow::Axe];
/// SUPER PUNCH (06/12): how a blow of GOJO's throws the one it lands on (m/s along the blow and up; the finisher's
/// 22 and 7 before) and how much it hurts (the title's characters have about 200 of health).
const SUPER_PUNCH_SPEED: f32 = 30.0;
const SUPER_PUNCH_UP: f32 = 11.0;
const SUPER_PUNCH_HARM: u64 = 150;
/// The chain starts again this long (ms) after a blow ended (2.5 s before 04/12 night: the title's own blows come 2
/// to 3 s apart, 36 of 46 blows of gojo-joueur6 were the first, one the flurry).
const COMBO_RESET_MS: u64 = 6_000;
/// The flurry's punches: how many, one every (ms), the first at.
/// 75 ms apart, two or three frames each, they were hardly seen (the player, 04/12 night: "j'ai pas la rafale").
const FLURRY_PUNCHES: u64 = 6;
const FLURRY_EVERY: u64 = 140;
const FLURRY_FIRST: u64 = 110;

impl Blow {
    fn name(self) -> &'static str {
        match self {
            Blow::Roundhouse => "spinning roundhouse",
            Blow::SpinHook => "spinning hook kick",
            Blow::Flurry => "flurry",
            Blow::Snap => "front snap kick",
            Blow::Axe => "axe kick",
        }
    }

    /// How long it lasts (ms).
    fn length(self) -> u64 {
        match self {
            Blow::Roundhouse => 760,
            Blow::SpinHook => 820,
            Blow::Flurry => FLURRY_FIRST + FLURRY_PUNCHES * FLURRY_EVERY + 160,
            Blow::Snap => 400,
            Blow::Axe => 720,
        }
    }

    /// When it strikes (ms from its start).
    fn impacts(self) -> Vec<u64> {
        match self {
            Blow::Roundhouse => vec![480],
            Blow::SpinHook => vec![520],
            Blow::Flurry => (0..FLURRY_PUNCHES).map(|k| FLURRY_FIRST + k * FLURRY_EVERY).collect(),
            Blow::Snap => vec![190],
            Blow::Axe => vec![430],
        }
    }

    /// How much our drawing is turned past facing the target at `age` (degrees). The two spinning kicks (the
    /// player's video, 04/12 night: "un genre de coup de pied retourné circulaire et tu pivotes"; the roundhouse was
    /// thrown from a still body before): a turn and a quarter up to the impact, slow then fast, the side of the
    /// kicking leg onto the target as it strikes, then the quarter given back (facing it). The roundhouse turns the
    /// right leg round (heading rising), the hook kick the left (falling).
    fn spin(self, age: u64) -> f32 {
        match self {
            Blow::Roundhouse => spin_kick(age, 0, 480, 1.0) - 90.0 * ramp(age, 560, 740),
            Blow::SpinHook => spin_kick(age, 40, 520, -1.0) + 90.0 * ramp(age, 600, 800),
            _ => 0.0,
        }
    }

    /// How far the upper body leans away from the kicking leg at `age` (degrees, positive: to the left).
    fn lean(self, age: u64) -> f32 {
        match self {
            Blow::Roundhouse => 35.0 * ramp(age, 80, 380) * (1.0 - ramp(age, 560, 740)),
            Blow::SpinHook => -35.0 * ramp(age, 120, 420) * (1.0 - ramp(age, 600, 800)),
            _ => 0.0,
        }
    }

    /// Where its feet and fists are at `age` (ms), in the frame of the body (forward, right, up from the pelvis), with
    /// their weights; right first.
    #[allow(clippy::type_complexity)]
    fn pose(self, age: u64) -> ([Option<(larp_modmenu::scene::Kick, f32)>; 2], [Option<(larp_modmenu::scene::Grip, f32)>; 2]) {
        use larp_modmenu::scene::{Grip, HAND_FIST, Kick, track};
        let w = ramp(age, 0, 80) * (1.0 - ramp(age, self.length().saturating_sub(140), self.length()));
        // Fists up to guard (the fingers up, the palms in), and thrown (the fingers ahead, the palms down).
        let guard = |right: bool| {
            let s = if right { 1.0 } else { -1.0 };
            Grip { at: [0.28, 0.11 * s, 0.52], fingers: [0.35, 0.0, 0.94], palm: [0.0, -s, 0.0], hand: Some(HAND_FIST) }
        };
        let punch = |right: bool| {
            let s = if right { 1.0 } else { -1.0 };
            Grip { at: [0.66, 0.03 * s, 0.44], fingers: [1.0, 0.0, 0.0], palm: [0.0, 0.0, -1.0], hand: Some(HAND_FIST) }
        };
        let rest = |right: bool| {
            let s = if right { 1.0 } else { -1.0 };
            Kick { at: [0.05, 0.12 * s, -0.9], toes: [1.0, 0.0, -0.3], knee: [1.0, 0.0, 0.0] }
        };
        let guards = [Some((guard(true), w)), Some((guard(false), w))];
        match self {
            Blow::Roundhouse => {
                // The right knee chambered up and out as the turn starts, the leg thrown out straight to the side at
                // hip height and held there while the body turns (it sweeps a circle), the instep coming onto the
                // target as the turn strikes; drawn back to the chamber and down as the body faces it again.
                let r = track(age, &[(0, rest(true)), (200, kick_chamber(1.0)), (380, kick_out(1.0, 0.0)), (560, kick_out(1.0, 0.0)), (650, kick_chamber(1.0)), (750, rest(true))], 120);
                ([r.map(|k| (k, w)), None], guards)
            }
            Blow::SpinHook => {
                // The other way round, the left leg out at chest height (the heel strikes).
                let l = track(age, &[(0, rest(false)), (240, kick_chamber(-1.0)), (420, kick_out(-1.0, -0.25)), (600, kick_out(-1.0, -0.25)), (700, kick_chamber(-1.0)), (810, rest(false))], 120);
                ([None, l.map(|k| (k, w))], guards)
            }
            Blow::Flurry => {
                // Fists in turn, each thrown out and drawn back between two impacts, the right first.
                let mut hands = guards;
                for (side, right) in [(0usize, true), (1usize, false)] {
                    let mut keys = vec![(0, guard(right))];
                    for k in 0..FLURRY_PUNCHES {
                        if (k % 2 == 0) == right {
                            let at = FLURRY_FIRST + k * FLURRY_EVERY;
                            keys.push((at, punch(right)));
                            keys.push((at + FLURRY_EVERY, guard(right)));
                        }
                    }
                    hands[side] = track(age, &keys, 90).map(|g| (g, w));
                }
                ([None, None], hands)
            }
            Blow::Snap => {
                // The knee up, the foot snapped out straight ahead (the ball of the foot), and back.
                let chamber = Kick { at: [0.3, 0.1, -0.4], toes: [1.0, 0.0, -0.4], knee: [1.0, 0.0, 0.2] };
                let strike = Kick { at: [0.8, 0.08, 0.0], toes: [0.8, 0.0, 0.6], knee: [0.0, 0.0, 1.0] };
                let r = track(age, &[(0, rest(true)), (100, chamber), (190, strike), (290, chamber), (390, rest(true))], 90);
                ([r.map(|k| (k, w)), None], guards)
            }
            Blow::Axe => {
                // The left leg raised straight up high before the body, then brought down hard (the heel strikes).
                let high = Kick { at: [0.42, -0.06, 0.9], toes: [0.2, 0.0, 1.0], knee: [-1.0, 0.0, 0.2] };
                let strike = Kick { at: [0.72, -0.06, -0.25], toes: [0.6, 0.0, -0.8], knee: [1.0, 0.0, 0.3] };
                let l = track(age, &[(0, rest(false)), (300, high), (430, strike), (560, strike), (710, rest(false))], 150);
                ([None, l.map(|k| (k, w))], guards)
            }
        }
    }

    /// Where it strikes in the body's frame (forward, right, up), for the impact's ring; the punch of the flurry
    /// `k`-th.
    fn contact(self, k: usize) -> [f32; 3] {
        match self {
            Blow::Roundhouse => [0.95, 0.0, -0.05],
            Blow::SpinHook => [0.95, 0.0, 0.2],
            Blow::Flurry => [0.8, if k % 2 == 0 { 0.06 } else { -0.06 }, 0.44],
            Blow::Snap => [0.9, 0.08, 0.05],
            Blow::Axe => [0.85, -0.06, -0.1],
        }
    }
}

/// The fighting style's chain: the blow drawn (its place in [`COMBO`], when it started, on whom), the next asked
/// while it plays, the presses seen, when the last ended, the impacts done.
struct Combo {
    step: usize,
    start: u64,
    playing: bool,
    queued: bool,
    target: (u64, u64),
    presses: u64,
    ended: u64,
    struck: usize,
    /// Each pad button's presses at the last blow (which button the title fights with, logged).
    buttons: [u64; 16],
}

static GOJO_COMBO: std::sync::Mutex<Combo> =
    std::sync::Mutex::new(Combo { step: 0, start: 0, playing: false, queued: false, target: (0, 0), presses: u64::MAX, ended: 0, struck: 0, buttons: [0; 16] });

/// The fighting style, each pass (SKIN GOJO, no technique): a blow started on each press of the melee button (or a
/// blow of the player's the title counted) while it fights someone within 3 m; its pose written, the drawing turned to
/// the target, its impacts struck.
fn gojo_combo_step(c0: u64, c1: u64, now: u64, fighting: Option<(u64, u64)>, hurt: bool) {
    use larp_modmenu::scene::{ORB_BLUE, ORB_RING};
    let mut c = GOJO_COMBO.lock().unwrap_or_else(|e| e.into_inner());
    let presses = larp_modmenu::features::attack_presses();
    let pressed = c.presses != u64::MAX && presses > c.presses;
    c.presses = presses;
    let body = position_of(c0, c1);
    let near = |h: (u64, u64)| body.zip(position_of(h.0, h.1)).filter(|(b, p)| len3(sub3(*p, *b)) < 3.0).map(|(_, p)| p);
    let target = fighting.filter(|h| near(*h).is_some());
    if let Some(h) = target {
        if c.playing {
            c.queued |= pressed;
        } else if pressed || hurt {
            if now.saturating_sub(c.ended) > COMBO_RESET_MS {
                c.step = 0;
            }
            c.playing = true;
            c.start = now;
            c.target = h;
            c.struck = 0;
            let blow = COMBO[c.step % COMBO.len()];
            let d = near(h).zip(body).map_or(f32::NAN, |(p, b)| len3(sub3(p, b)));
            // The pad's buttons pressed since the last blow (bit indexes of the pad's mask: 2 A, 3 B, 4 X, 5 Y, 10 LB,
            // 11 RB; the triggers are axes, not counted).
            let buttons = larp_modmenu::features::button_presses();
            let since: Vec<String> = (0..16).filter(|&i| buttons[i] > c.buttons[i]).map(|i| format!("{i}x{}", buttons[i] - c.buttons[i])).collect();
            c.buttons = buttons;
            tracing::info!(blow = blow.name(), step = c.step, trigger = if pressed { "button" } else { "hit" }, distance = d, buttons = since.join(" "), "mod menu: GOJO combo blow");
        }
    }
    if !c.playing {
        return;
    }
    let blow = COMBO[c.step % COMBO.len()];
    let age = now.saturating_sub(c.start);
    // Turned to its target (and once round for the spinning kick).
    if let (Some(b), Some(p)) = (body, position_of(c.target.0, c.target.1)) {
        let to = norm3([p[0] - b[0], p[1] - b[1], 0.0]);
        let wanted = (-to[0]).atan2(to[1]).to_degrees() + blow.spin(age);
        GOJO_TURN.store(wanted.to_bits(), Ordering::Relaxed);
        GOJO_TURN_UNTIL.store(now + 200, Ordering::Relaxed);
        // Its impacts: a ring where it strikes, the target pushed back (the last of the chain throws it far).
        let impacts = blow.impacts();
        while c.struck < impacts.len() && age >= impacts[c.struck] {
            let k = c.struck;
            c.struck += 1;
            let d = len3(sub3(p, b));
            if d > 2.8 {
                continue;
            }
            let right = [to[1], -to[0], 0.0];
            let local = blow.contact(k);
            let at = [b[0] + to[0] * local[0] + right[0] * local[1], b[1] + to[1] * local[0] + right[1] * local[1], b[2] + local[2]];
            // Its own damage (the title's blows land or not, ours always do): bare hands, the player's.
            let hands = native(N_UNARMED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
            // The blow's sound on it (06/12, the player: "le son hit, tu le mets quand je frappe quelqu'un").
            gojo_hit_sound(now);
            // SUPER PUNCH (06/12, the player: "quand je frappe une fois, c'est comme si j'avais un super punch, les
            // persos s'envolent, j'ai juste à les frapper une seule fois, beaucoup de force", in the mod itself): the
            // first blow that lands throws it far and high whatever the blow, hurt badly; the chain's others then miss
            // (it is gone). The finisher's flash and the blue impact with it.
            if k == 0 && blow != Blow::Axe {
                native(N_DAMAGE_PED, &[c.target.0, c.target.1, SUPER_PUNCH_HARM, 0, 0, 0, hands, 0]);
                gojo_poke(p, blue_poke());
                gojo_throw(c.target.0, c.target.1, [to[0] * SUPER_PUNCH_SPEED, to[1] * SUPER_PUNCH_SPEED, SUPER_PUNCH_UP]);
                native(N_CLEAR_DAMAGER, &[c.target.0, c.target.1]);
                gojo_flash(now, 300, at, 1.2, (0.6, 0.8, 1.0), 1.4, ORB_RING, Some(to));
                gojo_flash(now, 220, at, 0.35, (0.1, 0.45, 1.0), 1.2, ORB_BLUE, None);
                tracing::info!(blow = blow.name(), "mod menu: GOJO super punch, thrown");
                continue;
            }
            let harm: u64 = match blow {
                Blow::Axe => SUPER_PUNCH_HARM,
                Blow::Flurry => 8,
                _ => 25,
            };
            native(N_DAMAGE_PED, &[c.target.0, c.target.1, harm, 0, 0, 0, hands, 0]);
            match blow {
                Blow::Axe => {
                    gojo_poke(p, blue_poke());
                    gojo_throw(c.target.0, c.target.1, [to[0] * SUPER_PUNCH_SPEED, to[1] * SUPER_PUNCH_SPEED, SUPER_PUNCH_UP]);
                    native(N_CLEAR_DAMAGER, &[c.target.0, c.target.1]);
                    gojo_flash(now, 300, p, 1.4, (0.3, 0.6, 1.0), 1.3, ORB_RING, Some(to));
                    gojo_flash(now, 250, p, 0.4, (0.1, 0.45, 1.0), 1.2, ORB_BLUE, None);
                    tracing::info!("mod menu: GOJO combo finisher, thrown");
                }
                Blow::Flurry => {
                    native(N_SET_VELOCITY, &[c.target.0, c.target.1, pack(to[0] * 1.6, to[1] * 1.6), 0f32.to_bits() as u64]);
                    gojo_flash(now, 110, at, 0.22, (0.75, 0.85, 1.0), 1.0, ORB_RING, Some(to));
                }
                _ => {
                    gojo_throw(c.target.0, c.target.1, [to[0] * 6.0, to[1] * 6.0, 1.5]);
                    gojo_flash(now, 200, at, 0.5, (0.6, 0.8, 1.0), 1.2, ORB_RING, Some(to));
                }
            }
        }
    }
    if age >= blow.length() {
        c.playing = false;
        c.ended = now;
        c.step += 1;
        if std::mem::take(&mut c.queued) && target.is_some() {
            // The next asked during this one: at once.
            c.playing = true;
            c.start = now;
            c.struck = 0;
            tracing::info!(blow = COMBO[c.step % COMBO.len()].name(), step = c.step, trigger = "queued", "mod menu: GOJO combo blow");
        }
        if !c.playing {
            gojo_body_pose([None, None], [None, None]);
            return;
        }
    }
    let blow = COMBO[c.step % COMBO.len()];
    let age = now.saturating_sub(c.start);
    let (legs, hands) = blow.pose(age);
    gojo_body_pose_leaning(legs, hands, blow.lean(age));
}

/// The passers-by a Domain froze let go.
fn gojo_release(t: &mut Technique) {
    GOJO_HOLDING.store(0, Ordering::Relaxed);
    for h in std::mem::take(&mut t.held_peds) {
        native(N_FREEZE_POSITION, &[h.0, h.1, 0]);
        native(N_CLEAR_TASKS, &[h.0, h.1, 0]);
    }
}

/// GOJO's lasting powers (04/12, after the GTA V Gojo mod's video): INFINI GOJO, MARCHE SUR L'EAU, and with SKIN GOJO
/// the melee that throws. What they keep between passes.
struct Passive {
    infinity: bool,
    /// The bullets that hit the player, as each reading of IS_BULLET_IN_AREA... counts them (u64::MAX: unread).
    bullets: [u64; 2],
    last_hit: u64,
    last_sound: u64,
    next_push: u64,
    next_assert: u64,
    walking: bool,
    /// The fighting style: those within 2.6 m (alive, on foot), when next looked for, the last "weapon put away" log.
    close: Vec<(u64, u64)>,
    next_close: u64,
    last_disarm_log: u64,
}

static GOJO_PASSIVE: std::sync::Mutex<Passive> = std::sync::Mutex::new(Passive {
    infinity: false,
    bullets: [u64::MAX; 2],
    last_hit: 0,
    last_sound: 0,
    next_push: 0,
    next_assert: 0,
    walking: false,
    close: Vec::new(),
    next_close: 0,
    last_disarm_log: 0,
});
/// How long PROVOCATION's passers-by are held to the fight (ms; 15 s before 04/12 noon).
const TAUNT_MS: u64 = 30_000;
/// PROVOCATION's passers-by: until when they are held, when next told again, who (and whether already made an enemy
/// and sent to fight, once within 5 m).
static GOJO_TAUNTED: std::sync::Mutex<(u64, u64, Vec<((u64, u64), bool)>)> = std::sync::Mutex::new((0, 0, Vec::new()));

/// PROVOCATION's passers-by told again to fight the hated round the player (every 2 s), their distances logged.
fn gojo_taunt_step(c0: u64, c1: u64, now: u64) {
    let mut taunted = GOJO_TAUNTED.lock().unwrap_or_else(|e| e.into_inner());
    if taunted.2.is_empty() || now < taunted.1 {
        return;
    }
    if now > taunted.0 {
        for ((h0, h1), _) in std::mem::take(&mut taunted.2) {
            native(N_BLOCK_EVENTS, &[h0, h1, 0]);
            native(N_MISSION_ENTITY, &[h0, h1, 0, 0]);
        }
        for slot in &TAUNT_ENTITIES {
            slot.store(0, Ordering::Relaxed);
        }
        return;
    }
    taunted.1 = now + 2_000;
    let Some(body) = position_of(c0, c1) else { return };
    let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) else { return };
    let (mut alive, mut sum, mut fighting) = (0u32, 0f32, 0u32);
    let mut each = Vec::new();
    for ((h0, h1), engaged) in taunted.2.iter_mut() {
        let (h0, h1) = (*h0, *h1);
        if native(N_DEAD, &[h0, h1]).is_some_and(|r| r[0] & 0xFF != 0) {
            continue;
        }
        let Some(p) = position_of(h0, h1) else { continue };
        alive += 1;
        let d = len3(sub3(p, body));
        sum += d;
        each.push(format!("{d:.0}"));
        guard_calm(h0, h1);
        // Far, sent running to the player at every look (told only to fight, they stood where they were: gojo-test4;
        // told every 6 s, they tried to flee between, held still by the gate, 135 times in 25 s: gojo-test6). Within
        // 5 m, made enemies of the player's group (they keep fighting once the order ends), the player their target,
        // and sent to fight it; once so, kept fighting wherever they are.
        if !*engaged && d <= 5.0 {
            *engaged = true;
            let ours = native(N_GET_RELATIONSHIP, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
            make_enemy(h0, h1, if ours != 0 { ours } else { PLAYER_GROUP_HASH });
            native(N_REGISTER_TARGET, &[h0, h1, c0, c1, 1]);
        }
        if *engaged {
            fighting += 1;
            // Its duration (ms) in the seventh slot: 0 ended the fight at once (none came, session
            // 2026-12-04_09-23_gojo-fix3, as the guards' fights of 01/12: COMBAT_MS).
            native(N_COMBAT_PED, &[h0, h1, c0, c1, 0, 16, COMBAT_MS, 0]);
        } else {
            native(N_GO_ANY_MEANS, &[h0, h1, xy, zw & 0xFFFF_FFFF, 3f32.to_bits() as u64, 0, 0, 0, 0, 0]);
        }
    }
    tracing::info!(alive, fighting, mean_distance = sum / alive.max(1) as f32, each = each.join(" "), flights_stopped = GUARD_ENTITIES[8].load(Ordering::Relaxed), "mod menu: GOJO PROVOCATION, those taunted");
}

/// The lasting powers' flashes for our drawing, each until its time (added to the technique's glows).
static GOJO_FLASHES: std::sync::Mutex<Vec<(u64, [f32; larp_modmenu::scene::ORB_FLOATS])>> = std::sync::Mutex::new(Vec::new());

/// A flash of `ms` from now: centre, radius, colour, strength, look (a ring across `axis` when given).
fn gojo_flash(now: u64, ms: u64, at: [f32; 3], radius: f32, (r, g, b): (f32, f32, f32), strength: f32, look: f32, axis: Option<[f32; 3]>) {
    let (flat, a) = axis.map_or((1.0, [0.0; 3]), |a| (0.06, a));
    let mut flashes = GOJO_FLASHES.lock().unwrap_or_else(|e| e.into_inner());
    flashes.retain(|f| f.0 > now);
    if flashes.len() < 6 {
        flashes.push((now + ms, [at[0], at[1], at[2], radius, r, g, b, strength, look, 0.0, flat, 0.0, a[0], a[1], a[2], 0.0]));
    }
}

/// INFINI GOJO's barrier: where (its centre, at the player's waist), when last kept (ms), since when on, the last
/// blow and the side it came from.
struct Barrier {
    at: [f32; 3],
    seen: u64,
    since: u64,
    hit: u64,
    from: [f32; 3],
}
static GOJO_BARRIER: std::sync::Mutex<Barrier> = std::sync::Mutex::new(Barrier { at: [0.0; 3], seen: 0, since: 0, hit: 0, from: [1.0, 0.0, 0.0] });
const BARRIER_RADIUS: f32 = 1.25;

/// The barrier's glow at `now`, if INFINI GOJO kept it within 300 ms: rising over 0.6 s (bright, then the faint aura
/// it keeps), lit for 0.6 s after a blow, a ring running over it from that side.
fn barrier_orb(b: &Barrier, now: u64) -> Option<[f32; larp_modmenu::scene::ORB_FLOATS]> {
    if b.seen == 0 || now.saturating_sub(b.seen) > 300 {
        return None;
    }
    let age = now.saturating_sub(b.since);
    let rise = ramp(age, 0, 600);
    let fresh = if b.hit == 0 { 0.0 } else { 1.0 - ramp(now.saturating_sub(b.hit), 0, 600) };
    let strength = 0.3 + 1.0 * (1.0 - ramp(age, 500, 1_400)) + 0.9 * fresh;
    let r = BARRIER_RADIUS * (0.55 + 0.45 * rise);
    let a = b.at;
    Some([a[0], a[1], a[2], r, 0.72, 0.84, 1.0, strength, larp_modmenu::scene::ORB_BARRIER, age as f32 / 1000.0, 1.0, fresh, b.from[0], b.from[1], b.from[2], 0.0])
}

/// The glows to draw now: the technique's, then the lasting powers' flashes still on.
fn gojo_orbs_now() -> Vec<[f32; larp_modmenu::scene::ORB_FLOATS]> {
    // GOKU's first: his effects' particles keep their places in the list from one frame to the next (the drawing's
    // motion vectors follow each by its place).
    let mut orbs = goku::GOKU_ORBS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    orbs.extend(GOJO_ORBS.lock().unwrap_or_else(|e| e.into_inner()).iter().copied());
    orbs.extend(SUKUNA_ORBS.lock().unwrap_or_else(|e| e.into_inner()).iter().copied());
    orbs.extend(MAHORAGA_ORBS.lock().unwrap_or_else(|e| e.into_inner()).iter().copied());
    orbs.extend(SUKUNA_WHEEL_ORBS.lock().unwrap_or_else(|e| e.into_inner()).iter().copied());
    let now = waypoint_clock();
    if let Some(o) = barrier_orb(&GOJO_BARRIER.lock().unwrap_or_else(|e| e.into_inner()), now) {
        orbs.push(o);
    }
    let mut flashes = GOJO_FLASHES.lock().unwrap_or_else(|e| e.into_inner());
    flashes.retain(|f| f.0 > now);
    orbs.extend(flashes.iter().map(|f| f.1));
    drop(flashes);
    let mut scorches = GOJO_SCORCHES.lock().unwrap_or_else(|e| e.into_inner());
    scorches.retain(|s| now.saturating_sub(s.0) < SCORCH_MS);
    for (born, p, r) in scorches.iter() {
        let age = now.saturating_sub(*born);
        let strength = 1.0 - ramp(age, SCORCH_MS - SCORCH_FADE_MS, SCORCH_MS);
        // Flat across the up axis (0.06 of its width high: drawn from its top face, what stands lower on it is darkened).
        orbs.push([p[0], p[1], p[2], *r, 1.0, 0.32, 0.06, strength, larp_modmenu::scene::ORB_SCORCH, age as f32 / 1000.0, 0.06, 0.0, 0.0, 0.0, 1.0, 0.0]);
    }
    orbs
}

/// The lasting powers, every pass while one is on (`skin`: SKIN GOJO, its melee).
fn gojo_passive(c0: u64, c1: u64, skin: bool, infinity: bool, water: bool, god: bool, no_ragdoll: bool) {
    let now = waypoint_clock();
    gojo_taunt_step(c0, c1, now);
    let technique = gojo_active();
    let mut s = GOJO_PASSIVE.lock().unwrap_or_else(|e| e.into_inner());
    // INFINI GOJO: untouchable while on; given back when off (unless GOD MODE, PAS DE RAGDOLL or a technique holds it).
    if infinity != s.infinity {
        s.infinity = infinity;
        s.bullets = [u64::MAX; 2];
        if !infinity && !technique {
            if !god {
                native(N_INVINCIBLE, &[c0, c1, 0]);
                native(N_CAN_BE_DAMAGED, &[c0, c1, 1]);
            }
            if !no_ragdoll && !skin_guard_ragdoll() {
                native(N_CAN_RAGDOLL, &[c0, c1, 1]);
            }
        }
        tracing::info!(infinity, "mod menu: INFINI GOJO");
        // Seen and heard (on, nothing showed it: the player turned it off after 2 s): the barrier rises round the
        // player (`GOJO_BARRIER`; no blue since the player's "t'enlèves le bleu, tu mets une barrière aura", 04/12).
        let mut b = GOJO_BARRIER.lock().unwrap_or_else(|e| e.into_inner());
        b.since = now;
        b.hit = 0;
        if infinity && !gojo_sound_busy() {
            gojo_sound("infini");
        }
    }
    // The barrier follows the player while on (drawn by `gojo_orbs_now` while kept fresh).
    if infinity {
        if let Some(p) = position_of(c0, c1) {
            let mut b = GOJO_BARRIER.lock().unwrap_or_else(|e| e.into_inner());
            b.at = add3(p, [0.0, 0.0, 1.0], 0.12);
            b.seen = now;
        }
    }
    let body = position_of(c0, c1);
    if infinity {
        // Again every second (a technique's end gives the player back as it was before it).
        if now >= s.next_assert && !technique {
            s.next_assert = now + 1_000;
            native(N_INVINCIBLE, &[c0, c1, 1]);
            native(N_CAN_BE_DAMAGED, &[c0, c1, 0]);
            native(N_CAN_RAGDOLL, &[c0, c1, 0]);
        }
        let mut hit = false;
        // The side the last blow came from (an attacker thrown), else one picked by the clock (a bullet).
        let mut from: Option<[f32; 3]> = None;
        for (i, flag) in [0u64, 1].into_iter().enumerate() {
            let count = native(N_BULLETS_IN, &[c0, c1, flag, flag]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
            let last = std::mem::replace(&mut s.bullets[i], count);
            if last != u64::MAX && count > last {
                hit = true;
            }
        }
        if let Some(body) = body {
            // The blows of those close (a passer-by punching): stopped too. Not while a Domain holds them (its target,
            // put 0.95 m before the player, was thrown off at 10 m/s, its hand never on its head) nor the dead (its
            // body, fallen at the player's feet, flung out of sight: gojo-test18 and gojo-test19).
            if now >= s.next_push && now >= GOJO_HOLDING.load(Ordering::Relaxed) {
                s.next_push = now + 150;
                for (h, p, vehicle) in gojo_targets(c0, c1, body, 4.5, 6) {
                    let away = sub3(p, body);
                    let d = len3(away);
                    let flat = norm3([away[0], away[1], 0.0]);
                    if !vehicle && d < 1.6 && native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0) {
                        gojo_throw(h.0, h.1, [flat[0] * 10.0, flat[1] * 10.0, 2.5]);
                        hit = true;
                        from = Some(flat);
                    } else if vehicle && d < 4.0 {
                        gojo_throw(h.0, h.1, [flat[0] * 6.0, flat[1] * 6.0, 0.5]);
                        hit = true;
                    }
                }
            }
            // One flash every 0.4 s at most: an attacker kept within reach set one off every 150 ms, the glow over
            // the player all along (session gojo-test3).
            if hit && now.saturating_sub(s.last_hit) > 400 {
                s.last_hit = now;
                // Where it stopped (a side picked by the clock): a blue glow and orange sparks, the field's ring.
                // Small, on the attacker's side, 0.65 m out: at 0.35 m wide and 1 m for the ring, the glow hid the
                // whole player at every blow (session gojo-test4).
                // The barrier lit from that side, a ring running over it (no blue glow nor sparks since 04/12 evening).
                let a = (now % 628) as f32 / 100.0;
                let toward = from.unwrap_or([a.cos(), a.sin(), 0.0]);
                let mut b = GOJO_BARRIER.lock().unwrap_or_else(|e| e.into_inner());
                b.hit = now;
                b.from = toward;
                if !gojo_sound_busy() && now.saturating_sub(s.last_sound) > 700 {
                    s.last_sound = now;
                    gojo_sound("infini");
                }
            }
        }
    }
    // MARCHE SUR L'EAU: over deep water (its floor 0.3 m and more below its surface), held on the surface.
    if water && !technique {
        if let Some(body) = body {
            let on_foot = native(N_VEHICLE_OF, &[c0, c1, 0]).is_some_and(|r| r[0] | r[1] == 0);
            let mut h = 0f32;
            // SAFETY: the native writes the height where its third slot points: ours, alive during the call.
            let found = on_foot && native(N_WATER_HEIGHT, &[pack(body[0], body[1]), (body[2] + 2.0).to_bits() as u64, &mut h as *mut f32 as u64]).is_some_and(|r| r[0] & 0xFF != 0);
            // Swimming already (fallen in before it was on): deep whatever the floor.
            let swimming = found && native(N_SWIMMING, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0);
            let deep = found && h.is_finite() && (swimming || ground_below(body[0], body[1], body[2] + 1.0).is_none_or(|g| g < h - 0.3));
            let stand = h + 1.0;
            let walking = deep && body[2] < stand + 0.05 && body[2] > h - 3.0;
            if walking {
                let (vx, vy, _) = native(N_GET_VELOCITY, &[c0, c1, 0]).map_or((0.0, 0.0, 0.0), vector);
                native(N_SET_COORDS, &[c0, c1, pack(body[0], body[1]), stand.to_bits() as u64, 0, 0, 0, 0, 0]);
                native(N_SET_VELOCITY, &[c0, c1, pack(vx, vy), 0]);
            }
            if walking != s.walking {
                s.walking = walking;
                tracing::info!(walking, water = h, "mod menu: MARCHE SUR L'EAU");
            }
        }
    }
    // The melee with SKIN GOJO: the fighting style (04/12 evening, `gojo_combo_step`; before, whom the player hit was
    // thrown far at the first blow). A blow of the player's the title counted starts one too (then its mark cleared).
    // Since the player's second look (04/12 night: "ça marche à moitié… trouve un truc pour forcer… un ped avec une arme,
    // le perso se force à lui retirer en premier, je veux la panoplie de coups"): not only the title's melee target but
    // whoever stands within 2.6 m (looked for every 100 ms), their weapons put away (the title's melee disarms an
    // armed one first, its own move instead of ours), a blow of the player's on any of them counted.
    if skin && !technique {
        let melee = native(N_IN_MELEE, &[c0, c1])
            .is_some_and(|r| r[0] & 0xFF != 0)
            .then(|| native(N_MELEE_TARGET, &[c0, c1]).map(|r| (r[0], r[1])))
            .flatten()
            .filter(|h| h.0 | h.1 != 0 && *h != (c0, c1));
        if now >= s.next_close {
            s.next_close = now + 100;
            s.close = body.map_or(Vec::new(), |b| {
                gojo_targets(c0, c1, b, 2.6, 4)
                    .into_iter()
                    .filter(|(h, _, vehicle)| !vehicle && native(N_DEAD, &[h.0, h.1]).is_some_and(|r| r[0] & 0xFF == 0))
                    .map(|(h, _, _)| h)
                    .collect()
            });
            for h in s.close.clone() {
                if native(N_ARMED, &[h.0, h.1, 7]).is_some_and(|r| r[0] & 0xFF != 0) {
                    let unarmed = native(N_UNARMED_WEAPON, &[h.0, h.1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
                    if unarmed != 0 {
                        native(N_EQUIP, &[h.0, h.1, unarmed, 1, 0, 0, 0, 0]);
                        if now.saturating_sub(s.last_disarm_log) > 2_000 {
                            s.last_disarm_log = now;
                            tracing::info!("mod menu: GOJO combo, the one close made to put its weapon away");
                        }
                    }
                }
            }
        }
        let hit = melee.into_iter().chain(s.close.iter().copied()).find(|h| native(N_DAMAGED_BY, &[h.0, h.1, c0, c1, 1, 1]).is_some_and(|r| r[0] & 0xFF != 0));
        if let Some(h) = hit {
            native(N_CLEAR_DAMAGER, &[h.0, h.1]);
            // The title's own blows sound too (06/12, the player: "le son hit, je l'ai pas à chaque fois que je frappe,
            // je l'ai peut-être une fois sur 4"; the session of 00:45 counted 3 blows of ours in 12 minutes, the
            // others the title's, silent).
            gojo_hit_sound(now);
        }
        let fighting = hit.or(melee).or_else(|| s.close.first().copied());
        drop(s);
        // Not with SKIN SUKUNA: its melee is the mod's combos (GOJO's blows threw the player during them).
        if !larp_modmenu::features::sukuna_skin() && !larp_modmenu::features::goku_skin() {
            gojo_combo_step(c0, c1, now, fighting, hit.is_some());
        }
    }
}

/// The waypoint teleport (on the title's thread): asked, the waypoint's area asked to load and the character, or the
/// vehicle it is in, held at the waypoint 40 m up, then higher step by step ([`WAYPOINT_HEIGHTS`]): collisions load
/// round the player's place, height included (held 600 m up, no ground was ever found). At each pass the ground's
/// height is looked for from just above the held height; found, the character is put 1 m above it; none at any
/// height within [`WAYPOINT_LOAD_MS`]: let go 150 m up (the parachute).
fn waypoint_step(asked: bool, goto: Option<(u64, f32)>, c0: u64, c1: u64) {
    let done = |what: u64, xy: u64, z: f32| {
        WAYPOINT_SEEN[1].store(xy, Ordering::Relaxed);
        WAYPOINT_SEEN[2].store(z.to_bits() as u64, Ordering::Relaxed);
        WAYPOINT_SEEN[0].store(what | 1 << 63, Ordering::Relaxed);
    };
    if asked || goto.is_some() {
        let (xy, zw, hint) = match goto {
            // A place of the list: its height, when it has one, is where the ground is looked for first.
            Some((xy, z)) => (xy, z.to_bits() as u64, if z > -1000.0 && z < 3000.0 { z } else { f32::NAN }),
            None => {
                if !native(N_WAYPOINT_ON, &[]).is_some_and(|r| r[0] & 0xFF != 0) {
                    done(1, 0, 0.0);
                    return;
                }
                let Some([xy, zw, ..]) = native(N_WAYPOINT_AT, &[]) else { return };
                (xy, zw, f32::NAN)
            }
        };
        WAYPOINT_HINT.store(hint.to_bits(), Ordering::Relaxed);
        native(N_LOAD_SCENE, &[xy, zw, 150f32.to_bits() as u64, 0]);
        let (e0, e1) = match native(N_VEHICLE_OF, &[c0, c1, 0]) {
            Some([v0, v1, ..]) if v0 | v1 != 0 => (v0, v1),
            _ => (c0, c1),
        };
        let first = if hint.is_nan() { WAYPOINT_HEIGHTS[0] } else { hint + 1.5 };
        native(N_SET_COORDS, &[e0, e1, xy, first.to_bits() as u64, 0, 0, 0, 0, 0]);
        WAYPOINT_STEP.store(0, Ordering::Relaxed);
        WAYPOINT_STEP_AT.store(waypoint_clock(), Ordering::Relaxed);
        WAYPOINT_AT[0].store(xy, Ordering::Relaxed);
        WAYPOINT_AT[1].store(zw, Ordering::Relaxed);
        WAYPOINT_SINCE.store(waypoint_clock(), Ordering::Relaxed);
        WAYPOINT_PASSES.store(1, Ordering::Relaxed);
        return;
    }
    WAYPOINT_PASSES.fetch_add(1, Ordering::Relaxed);
    let settle = SETTLE_AT.load(Ordering::Relaxed);
    if settle != 0 {
        // Put down: watched a while, put back where it was put if it falls through.
        let xy = WAYPOINT_AT[0].load(Ordering::Relaxed);
        let height = f32::from_bits(settle);
        let (e0, e1) = match native(N_VEHICLE_OF, &[c0, c1, 0]) {
            Some([v0, v1, ..]) if v0 | v1 != 0 => (v0, v1),
            _ => (c0, c1),
        };
        if let Some([_, zw, ..]) = native(N_COORDS, &[e0, e1, 1]) {
            if f32::from_bits(zw as u32) < height - SETTLE_FALL {
                native(N_SET_COORDS, &[e0, e1, xy, height.to_bits() as u64, 0, 0, 0, 0, 0]);
                SETTLE_FALLS.fetch_add(1, Ordering::Relaxed);
            }
        }
        if waypoint_clock() >= SETTLE_UNTIL.load(Ordering::Relaxed) {
            SETTLE_AT.store(0, Ordering::Relaxed);
            WAYPOINT_PASSES.store(0, Ordering::Relaxed);
        }
        return;
    }
    let loading = waypoint_clock().saturating_sub(WAYPOINT_SINCE.load(Ordering::Relaxed));
    let waited = loading >= WAYPOINT_LOAD_MS;
    let xy = WAYPOINT_AT[0].load(Ordering::Relaxed);
    // The held height: the next one once this one had its time.
    let now = waypoint_clock();
    let mut step = WAYPOINT_STEP.load(Ordering::Relaxed) as usize;
    let dwell = if step == 0 { WAYPOINT_FIRST_MS } else { WAYPOINT_STEP_MS };
    if now.saturating_sub(WAYPOINT_STEP_AT.load(Ordering::Relaxed)) >= dwell {
        step = (step + 1) % WAYPOINT_HEIGHTS.len();
        WAYPOINT_STEP.store(step as u32, Ordering::Relaxed);
        WAYPOINT_STEP_AT.store(now, Ordering::Relaxed);
    }
    // A place's own height first (step 0), then the steps from 40 m up.
    let hint = f32::from_bits(WAYPOINT_HINT.load(Ordering::Relaxed));
    let held = if step == 0 && !hint.is_nan() { hint + 1.5 } else { WAYPOINT_HEIGHTS[step] };
    native(N_COLLISION_AT, &[xy, held.to_bits() as u64]);
    let mut z = 0f32;
    let mut normal = [0f32; 4];
    let from = (held + 5.0).to_bits() as u64;
    // SAFETY: the native writes the height and the normal where its third and fourth slots point: ours, alive
    // during the call (checked: RVA 0x19AFE80 stores the float through its pointer argument).
    let found = loading >= GROUND_TRUST_MS
        && native(N_GROUND_Z, &[xy, from, &mut z as *mut f32 as u64, normal.as_mut_ptr() as u64]).is_some_and(|r| r[0] & 0xFF != 0)
        && z.is_finite();
    // The vehicle the character is in (not the last one: 0), else the character.
    let (e0, e1) = match native(N_VEHICLE_OF, &[c0, c1, 0]) {
        Some([v0, v1, ..]) if v0 | v1 != 0 => (v0, v1),
        _ => (c0, c1),
    };
    if !found && !waited {
        // Held up there while the area loads round it.
        native(N_SET_COORDS, &[e0, e1, xy, held.to_bits() as u64, 0, 0, 0, 0, 0]);
        return;
    }
    let (what, height) = if found { (2, z + 1.0) } else { (3, 150.0) };
    native(N_SET_COORDS, &[e0, e1, xy, height.to_bits() as u64, 0, 0, 0, 0, 0]);
    native(N_SCENE_STOP, &[]);
    // Watched a while (see [`SETTLE_MS`]) when put on the ground; let go at once from up high.
    if found {
        SETTLE_AT.store(height.to_bits(), Ordering::Relaxed);
        SETTLE_UNTIL.store(waypoint_clock() + SETTLE_MS, Ordering::Relaxed);
    } else {
        WAYPOINT_PASSES.store(0, Ordering::Relaxed);
    }
    done(what, xy, height);
}

/// The outfit [`NATIVE_OUTFIT_APPLY`] put on the player's character (handle `c0`, `c1`) by the title's own functions
/// (see [`OUTFIT_APPLY_RVA`]), on its thread: prepared and its load asked at the first pass, put on and the request
/// released at the first pass [`OUTFIT_SETTLE_MS`] later; what came of it in [`PUT_ON_SEEN`].
fn outfit_apply_step(c0: u64, c1: u64) {
    let handle = NATIVE_OUTFIT_APPLY.load(Ordering::Relaxed);
    if handle == 0 {
        return;
    }
    let finish = |step: u64, result: u64| {
        PUT_ON_SEEN[1].store(result, Ordering::Relaxed);
        PUT_ON_SEEN[2].store(OUTFIT_BYTES.load(Ordering::Relaxed), Ordering::Relaxed);
        PUT_ON_SEEN[0].store(1 << 63 | (handle as u64) << 8 | step, Ordering::Relaxed);
        NATIVE_OUTFIT_APPLY.store(0, Ordering::Relaxed);
    };
    let at = |i: usize| OUTFIT_AT[i].load(Ordering::Relaxed);
    let (enter_at, leave_at) = (GIVE_AT[3].load(Ordering::Relaxed), GIVE_AT[4].load(Ordering::Relaxed));
    if (0..10).any(|i| at(i) == 0) || enter_at == 0 || leave_at == 0 {
        finish(0, 0);
        return;
    }
    // SAFETY: the title's own functions checked by their first bytes, called on its thread (Windows x64
    // convention) as its own code calls them: its recursive lock's enter and leave, the outfit lookup by handle, the
    // preparation, the load (empty callbacks: zero, as the title passes them), the put-on, the release (not called:
    // see the end), the entity
    // lookup by a 16-byte handle.
    let (enter, leave, entry_of, prepare, load, put_on, _release, entity_of) = unsafe {
        (
            std::mem::transmute::<usize, extern "C" fn(usize)>(enter_at),
            std::mem::transmute::<usize, extern "C" fn(usize)>(leave_at),
            std::mem::transmute::<usize, extern "C" fn(u32) -> usize>(at(0)),
            std::mem::transmute::<usize, extern "C" fn(u32) -> u8>(at(1)),
            std::mem::transmute::<usize, extern "C" fn(u32, u8, *const u8, *const u8) -> u8>(at(2)),
            std::mem::transmute::<usize, extern "C" fn(usize, u32, *const u8, *const u8) -> u8>(at(3)),
            std::mem::transmute::<usize, extern "C" fn(u32)>(at(4)),
            std::mem::transmute::<usize, extern "C" fn(*const u64) -> usize>(at(5)),
        )
    };
    let now = waypoint_clock().max(1);
    if now < OUTFIT_NOT_BEFORE.load(Ordering::Relaxed) {
        return;
    }
    let since = OUTFIT_SINCE.load(Ordering::Relaxed);
    if since == 0 {
        enter(at(6));
        let entry = entry_of(handle);
        let mut state = [0u8; 3];
        let found = entry != 0 && read(entry + 0x7B, &mut state);
        leave(at(6));
        if !found {
            finish(1, 0);
            return;
        }
        OUTFIT_BYTES.store(u32::from_le_bytes([state[0], state[1], state[2], 0]) as u64, Ordering::Relaxed);
        if state[1] != 0 && state[2] != 0 {
            // Loaded by an earlier put-on (kept: see below): put on at once.
            OUTFIT_ASKED.store(4, Ordering::Relaxed);
            OUTFIT_SINCE.store(1, Ordering::Relaxed);
        } else if state[1] != 0 || state[2] != 0 {
            // Asked by the title, half way: left alone.
            finish(2, 0);
            return;
        } else {
            let prepared = prepare(handle);
            if prepared == 0 {
                finish(5, 0);
                return;
            }
            let (done, failed) = (NoCallback([0; 0x80]), NoCallback([0; 0x80]));
            let loading = load(handle, 1, done.0.as_ptr(), failed.0.as_ptr());
            OUTFIT_ASKED.store(prepared as u64 | (loading as u64) << 1, Ordering::Relaxed);
            if loading == 0 {
                finish(6, 0);
                return;
            }
            OUTFIT_SINCE.store(now, Ordering::Relaxed);
            return;
        }
    }
    if OUTFIT_SINCE.load(Ordering::Relaxed) != 1 && now.saturating_sub(OUTFIT_SINCE.load(Ordering::Relaxed)) < OUTFIT_SETTLE_MS {
        return;
    }
    // A look's temporary outfit goes to its character (Lucia beside the player), any other to the player's.
    let target = (LOOK_TARGET[0].load(Ordering::Relaxed), LOOK_TARGET[1].load(Ordering::Relaxed));
    let handle16 = if handle == LOOK_TEMP.load(Ordering::Relaxed) && target != (0, 0) { [target.0, target.1] } else { [c0, c1] };
    let entity = entity_of(handle16.as_ptr());
    if entity == 0 {
        finish(3, 0);
        return;
    }
    let (done, failed) = (NoCallback([0; 0x80]), NoCallback([0; 0x80]));
    let result = put_on(entity, handle, done.0.as_ptr(), failed.0.as_ptr());
    // Not released: the release (RVA 0x27724C0) clears +0x7B and sets +0x7E, and the title then took the
    // character's own outfit back and gave its entry to another (session 2026-11-30_03-21-18_auto: the handle
    // stale, put right by the next load). Kept loaded, the next put-on goes at once.
    finish(4, result as u64);
}

/// The look [`NATIVE_LOOK`] asked (on the title's thread), for Jason or Lucia (bit 59): the character found (the
/// player's character when it is them, else theirs in the character pool), their own outfit read (their active slot's,
/// never changed), the garment in place of the one of its slot (by the garments list), all of it in a new temporary
/// outfit made by the title's own functions and handed to [`outfit_apply_step`] for that character; the temporary
/// outfit released [`LOOK_RELEASE_MS`] after. One look at a time; what came of it in [`LOOK_SEEN`].
fn look_step(c0: u64, c1: u64) {
    let at = |i: usize| OUTFIT_AT[i].load(Ordering::Relaxed);
    let (enter_at, leave_at, natives_lock) = (GIVE_AT[3].load(Ordering::Relaxed), GIVE_AT[4].load(Ordering::Relaxed), GIVE_AT[6].load(Ordering::Relaxed));
    let usable = (0..10).all(|i| at(i) != 0) && enter_at != 0 && leave_at != 0 && natives_lock != 0;
    let job = NATIVE_LOOK.load(Ordering::Relaxed);
    let who = (job >> 59 & 1) as usize;
    let seen = |step: u64, own: u64, elements: u64, temporary: u64| {
        for (a, v) in LOOK_SEEN[1..].iter().zip([own, elements, temporary]) {
            a.store(v, Ordering::Relaxed);
        }
        LOOK_SEEN[0].store(1 << 63 | (who as u64) << 8 | step, Ordering::Relaxed);
    };
    if !usable {
        if job != 0 {
            NATIVE_LOOK.store(0, Ordering::Relaxed);
            seen(0, 0, 0, 0);
        }
        return;
    }
    // SAFETY: the title's own functions checked by their first bytes, called on its thread (Windows x64
    // convention) as its own code calls them: its recursive lock's enter and leave, the outfit lookup by handle,
    // the release, the creation (out handle, out reused, kind), the element add (handle, element), the character's
    // base elements (handle, character key).
    let (enter, leave, entry_of, release, create, add, _base) = unsafe {
        (
            std::mem::transmute::<usize, extern "C" fn(usize)>(enter_at),
            std::mem::transmute::<usize, extern "C" fn(usize)>(leave_at),
            std::mem::transmute::<usize, extern "C" fn(u32) -> usize>(at(0)),
            std::mem::transmute::<usize, extern "C" fn(u32)>(at(4)),
            std::mem::transmute::<usize, extern "C" fn(*mut u32, *mut u8, u8)>(at(7)),
            std::mem::transmute::<usize, extern "C" fn(u32, u64) -> u8>(at(8)),
            std::mem::transmute::<usize, extern "C" fn(u32, u32)>(at(9)),
        )
    };
    let now = waypoint_clock();
    let temp = LOOK_TEMP.load(Ordering::Relaxed);
    if temp != 0 && NATIVE_OUTFIT_APPLY.load(Ordering::Relaxed) != temp && now >= LOOK_RELEASE_AT.load(Ordering::Relaxed) {
        release(temp);
        LOOK_TEMP.store(0, Ordering::Relaxed);
    }
    if job == 0 || NATIVE_OUTFIT_APPLY.load(Ordering::Relaxed) != 0 {
        return;
    }
    NATIVE_LOOK.store(0, Ordering::Relaxed);
    // A category off (bit 62, its index in the low byte), a garment worn (or off when worn already), else his own
    // outfit back.
    let unwear = job >> 62 & 1 != 0;
    let set = job >> 60 & 1 != 0;
    let wear = if unwear || set { 0 } else { job as u32 };
    let reset = !unwear && !set && wear == 0;
    let off = !unwear && job >> 61 & 1 != 0;
    let (key, bases, model): (u64, &[u32], u64) = if who == 1 { (LUCIA_KEY, &LUCIA_BASE_ITEMS, LUCIA_MODEL) } else { (JASON_KEY, &[JASON_BASE_ITEM], larp_modmenu::peds::JASON_MODEL) };
    // Whom it is for: the player's character when it is them, else theirs among the characters (Lucia beside Jason).
    let played = native(N_ENTITY_MODEL, &[c0, c1]).map_or(0, |r| r[0]) == model;
    // Jason played as another model (CHANGER DE PERSONNAGE): his looks still go to the player's character, as before.
    let target = if played || who == 0 { Some((c0, c1)) } else { find_in_character_pool(model).0 };
    let Some((t0, t1)) = target else {
        seen(6, 0, 0, 0);
        return;
    };
    let mut look = LOOK_NOW[who].lock().unwrap_or_else(|e| e.into_inner());
    let word = |r: Option<[u64; 4]>| r.map_or(0, |r| r[0] & 0xFFFF_FFFF) as u32;
    let own_slot = word(native(N_ACTIVE_OUTFIT, &[key, 0]));
    let own = if own_slot != 0 { word(native(N_OUTFIT_HANDLE, &[key, own_slot as u64])) } else { 0 };
    if set {
        let kept = std::mem::take(&mut *LOOK_SET.lock().unwrap_or_else(|e| e.into_inner()));
        if !kept.is_empty() {
            *look = kept;
        }
    }
    if look.is_empty() || reset {
        if own == 0 || own as u16 == 0xFFFF {
            seen(1, own as u64, 0, 0);
            return;
        }
        // His outfit's elements, read under the outfits' lock.
        enter(at(6));
        let entry = entry_of(own);
        let mut head = [0u8; 16];
        let mut elements = Vec::new();
        if entry != 0 && read(entry + 0x48, &mut head) {
            let n = u32::from_le_bytes(head[4..8].try_into().unwrap_or_default()) as usize;
            let list = usize::from_le_bytes(head[8..16].try_into().unwrap_or_default());
            let mut bytes = vec![0u8; 8 * n.min(64)];
            if n <= 64 && list != 0 && read(list, &mut bytes) {
                elements = bytes.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap_or_default())).collect();
            }
        }
        leave(at(6));
        if elements.is_empty() {
            seen(2, own as u64, 0, 0);
            return;
        }
        *look = elements;
    }
    // Their body layer, read once before the first look changes what they wear (see [`LOOK_BODY`]).
    let mut body = LOOK_BODY[who].lock().unwrap_or_else(|e| e.into_inner());
    if body.is_empty() {
        let image = at(6) - OUTFIT_LOCK_RVA;
        let mut count = [0u8; 4];
        let n = if read(image + OUTFIT_COUNT_RVA, &mut count) { u32::from_le_bytes(count).min(512) as usize } else { 0 };
        enter(at(6));
        let mut best: Vec<u64> = Vec::new();
        for i in 0..n {
            let entry = image + OUTFIT_POOL_RVA + 0x80 * i;
            let mut e = [0u8; 0x80];
            if !read(entry, &mut e) || e[0x7A] == 0 || i as u16 == own as u16 {
                continue;
            }
            let count = u32::from_le_bytes(e[0x4C..0x50].try_into().unwrap_or_default()) as usize;
            let list = usize::from_le_bytes(e[0x50..0x58].try_into().unwrap_or_default());
            if count <= best.len() || count > 96 || list == 0 {
                continue;
            }
            let mut bytes = vec![0u8; 8 * count];
            if !read(list, &mut bytes) {
                continue;
            }
            let elements: Vec<u64> = bytes.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap_or_default())).collect();
            if elements.iter().any(|&x| bases.contains(&(x as u32))) {
                best = elements;
            }
        }
        leave(at(6));
        // The body only: what the character wears there too (the composite outfit holds his garments) left out, his
        // hair and beard kept (a RETIRER of his T-shirt left it on: session 2026-11-30_10-23-42_auto).
        let cats = larp_modmenu::garments::CATEGORIES;
        best.retain(|&x| {
            !look.iter().any(|&l| l as u32 == x as u32)
                && larp_modmenu::garments::find(x as u32).is_none_or(|g| matches!(cats.get(g.category as usize).map(|c| c.0), Some("coiffures" | "barbes")))
        });
        *body = best;
    }
    if unwear {
        // That category's worn pieces off; hair and beard: their marker (CHAUVE, RASE) takes the body's piece away.
        let cat = job as u8;
        look.retain(|&e| larp_modmenu::garments::find(e as u32).is_none_or(|g| g.category != cat));
        if let Some(m) = larp_modmenu::garments::marker(who as u8, cat) {
            look.push(m.hash as u64);
        }
    }
    if wear != 0 && off {
        // Worn already (the menu says so): off.
        look.retain(|&e| e as u32 != wear);
    } else if wear != 0 {
        let Some(g) = larp_modmenu::garments::find(wear) else {
            seen(3, own as u64, look.len() as u64, 0);
            return;
        };
        look.retain(|&e| e as u32 != wear && larp_modmenu::garments::find(e as u32).is_none_or(|o| o.slot != g.slot));
        look.push((g.variant as u64) << 32 | wear as u64);
        look.sort_by_key(|&e| e as u32);
    }
    if temp != 0 && LOOK_TEMP.load(Ordering::Relaxed) == temp {
        // The last one not released yet: released now (its put-on is done).
        release(temp);
        LOOK_TEMP.store(0, Ordering::Relaxed);
    }
    let (mut handle, mut reused) = (0u32, 0u8);
    create(&mut handle, &mut reused, OUTFIT_KIND);
    if handle == 0 || handle as u16 == 0xFFFF {
        seen(4, own as u64, look.len() as u64, handle as u64);
        return;
    }
    enter(natives_lock);
    // Jason's body layer first, then what he wears: a piece of the body layer in the slot of a worn one (his hair,
    // a hair style chosen) left to the worn one.
    let worn_slots: Vec<u32> = look.iter().filter_map(|&l| larp_modmenu::garments::find(l as u32).map(|g| g.slot)).collect();
    let kept = |b: u64| !look.iter().any(|&l| l as u32 == b as u32) && larp_modmenu::garments::find(b as u32).is_none_or(|g| !worn_slots.contains(&g.slot));
    let skip = larp_modmenu::features::BODY_SKIP.load(Ordering::Relaxed);
    for &e in body.iter().filter(|&&b| kept(b) && b as u32 != skip) {
        add(handle, e);
    }
    // A worn piece of variant 0 (RASE) only takes its slot's place.
    for &e in look.iter().filter(|&&e| e >> 32 != 0) {
        add(handle, e);
    }
    leave(natives_lock);
    LOOK_TARGET[0].store(t0, Ordering::Relaxed);
    LOOK_TARGET[1].store(t1, Ordering::Relaxed);
    LOOK_TEMP.store(handle, Ordering::Relaxed);
    LOOK_RELEASE_AT.store(now + OUTFIT_SETTLE_MS + LOOK_RELEASE_MS, Ordering::Relaxed);
    OUTFIT_SINCE.store(0, Ordering::Relaxed);
    OUTFIT_NOT_BEFORE.store(now + LOOK_START_MS, Ordering::Relaxed);
    NATIVE_OUTFIT_APPLY.store(handle, Ordering::Relaxed);
    // What he wears now, for the menu's marks (his own pieces among them).
    larp_modmenu::features::set_worn(who as u8, look.iter().map(|&e| e as u32).collect());
    larp_modmenu::features::set_look_elements(who as u8, look.clone());
    seen(5, own as u64, (body.len() as u64) << 16 | look.len() as u64, handle as u64);
}

/// Whether a job that needs a script's context, met at the cheat processing, can wait for the script's place.
fn wait_for_script() -> bool {
    larp_modmenu::features::script_hook() && SCRIPT_PLACE.load(Ordering::Relaxed)
}

/// A callback the title's give takes (a functor of its own: pointers at +0x20 to +0x60, called when set): none.
#[repr(C, align(16))]
struct NoCallback([u8; 0x80]);

/// Collection `collection` given to the player's character (on the title's thread), the inventory's owner opened for
/// the title's gate during the call and put back right after (see [`GIVE_INNER_RVA`]): by the inner give, adding,
/// or by the native, replacing. What it saw, as [`GIVE_SEEN`] holds it.
fn give_opened(collection: u32, adds: bool, c0: u64, c1: u64) -> [u64; 7] {
    let at = |i: usize| GIVE_AT[i].load(Ordering::Relaxed);
    let mut seen = [collection as u64 | 1 << 63, 0, 0, 0xFFFF_FFFF, 0, 0, adds as u64];
    let player = PLAYER_PED_AT.load(Ordering::Relaxed);
    if at(0) == 0 || player == 0 {
        return seen;
    }
    // SAFETY: the title's own functions checked by their first bytes, called on its thread as its natives do (Windows
    // x64 convention): the collection lookup by hash, the inventory getter by entity number, the gate on an
    // inventory; the character is the title's player pointer, read as its cheats read it.
    let collection_of = unsafe { std::mem::transmute::<usize, extern "C" fn(u32) -> usize>(at(2)) };
    let def = collection_of(collection);
    let mut entries = [0u8; 2];
    if def == 0 || !read(def + 0x10, &mut entries) {
        return seen;
    }
    seen[5] = u16::from_le_bytes(entries) as u64;
    let mut word = [0u8; 8];
    let character = if read(player, &mut word) { usize::from_le_bytes(word) } else { 0 };
    give_to(character, collection, adds, c0, c1, &mut seen);
    seen
}

/// A weapon collection given to `character` (its address): its inventory found by its entity number (+0x9C), the
/// gate's owner word opened for the call when it is of class 0xC0 (the story characters'), the inner give.
fn give_to(character: usize, collection: u32, adds: bool, c0: u64, c1: u64, seen: &mut [u64; 7]) {
    let at = |i: usize| GIVE_AT[i].load(Ordering::Relaxed);
    if at(0) == 0 {
        return;
    }
    let inventory_of = unsafe { std::mem::transmute::<usize, extern "C" fn(u32) -> usize>(at(5)) };
    let gate = unsafe { std::mem::transmute::<usize, extern "C" fn(usize) -> u8>(at(1)) };
    let mut id = [0u8; 4];
    if character == 0 || !read(character + 0x9C, &mut id) {
        return;
    }
    let inv = inventory_of(u32::from_le_bytes(id));
    let mut head = [0u8; 12];
    let ours = inv != 0 && read(inv, &mut head) && usize::from_le_bytes(head[..8].try_into().unwrap_or_default()) == at(7);
    let owner = u32::from_le_bytes(head[8..12].try_into().unwrap_or_default());
    seen[1] = owner as u64;
    let owner_at = (inv + 8) as *mut u32;
    let opened = ours && gate(inv) == 0 && owner & 0xFF00_0000 == 0xC000_0000;
    if opened {
        // SAFETY: the owner word of the title's inventory object checked above (its class by its vtable).
        unsafe { std::ptr::write_volatile(owner_at, OPEN_OWNER) };
    }
    seen[2] = opened as u64;
    if adds {
        let mut status = 0xFFFF_FFFFu32;
        let (mut local, mut on_done, mut on_fail) = (NoCallback([0; 0x80]), NoCallback([0; 0x80]), NoCallback([0; 0x80]));
        // SAFETY: the inner give checked by its first bytes, called as the outer one calls it (its fifth argument 0:
        // nothing taken back), with no callback, under the natives' lock taken as their handlers take it.
        unsafe {
            let enter = std::mem::transmute::<usize, extern "C" fn(usize)>(at(3));
            let leave = std::mem::transmute::<usize, extern "C" fn(usize)>(at(4));
            let give = std::mem::transmute::<usize, extern "C" fn(*mut u32, usize, u32, u32, u8, u8, *mut u8, *mut u8, *mut u8)>(at(0));
            enter(at(6));
            give(&mut status, character, collection, GIVE_KIND, 0, 0, local.0.as_mut_ptr(), on_done.0.as_mut_ptr(), on_fail.0.as_mut_ptr());
            leave(at(6));
        }
        seen[3] = status as u64;
    } else {
        native(N_COLLECTION, &[c0, c1, collection as u64, GIVE_KIND as u64]);
    }
    // SAFETY: as above; put back only if the title has not changed it meanwhile.
    if opened && unsafe { std::ptr::read_volatile(owner_at) } == OPEN_OWNER {
        unsafe { std::ptr::write_volatile(owner_at, owner) };
    }
    let mut failed = [0u8; 4];
    seen[4] = if read(at(8), &mut failed) { u32::from_le_bytes(failed) as u64 } else { 0 };
}

/// What the menu asked of the natives, at the title's pass through its cheat processing (its thread).
fn run_natives() {
    let on = NATIVE_ON.swap(0, Ordering::Relaxed);
    let off = NATIVE_OFF.swap(0, Ordering::Relaxed);
    let revive = NATIVE_REVIVE.swap(false, Ordering::Relaxed);
    let hour = NATIVE_HOUR.swap(0, Ordering::Relaxed);
    let weather = NATIVE_WEATHER.swap(0, Ordering::Relaxed);
    let vehicle = NATIVE_VEHICLE.swap(0, Ordering::Relaxed);
    let collection = NATIVE_COLLECTION.swap(0, Ordering::Relaxed);
    let equip = NATIVE_EQUIP.swap(0, Ordering::Relaxed);
    let armour = NATIVE_ARMOUR.swap(false, Ordering::Relaxed);
    let up = NATIVE_UP.swap(false, Ordering::Relaxed);
    let outfit = NATIVE_OUTFIT.swap(0, Ordering::Relaxed);
    let give = NATIVE_GIVE.swap(0, Ordering::Relaxed);
    let forward = NATIVE_FORWARD.swap(false, Ordering::Relaxed);
    let check = NATIVE_CHECK.swap(false, Ordering::Relaxed);
    let drop = NATIVE_DROP.swap(0, Ordering::Relaxed);
    let fun = NATIVE_FUN.swap(0, Ordering::Relaxed);
    let world = NATIVE_WORLD.swap(0, Ordering::Relaxed);
    if fun & 1 << larp_modmenu::features::FunAction::Meteors as u32 != 0 {
        METEORS_LEFT.store(12, Ordering::Relaxed);
    }
    let meteor = METEORS_LEFT.load(Ordering::Relaxed) != 0;
    let waypoint = NATIVE_WAYPOINT.swap(false, Ordering::Relaxed);
    let ground = NATIVE_GROUND.swap(false, Ordering::Relaxed);
    let goto = match NATIVE_GOTO[1].swap(0, Ordering::Relaxed) {
        0 => None,
        z => Some((NATIVE_GOTO[0].load(Ordering::Relaxed), f32::from_bits(z as u32))),
    };
    let teleporting = WAYPOINT_PASSES.load(Ordering::Relaxed) != 0;
    let call_at = CALL_AT.swap(0, Ordering::Relaxed);
    let getter = INVENTORY_ASK.swap(0, Ordering::Relaxed);
    let at = PLAYER_PED_AT.load(Ordering::Relaxed);
    if getter != 0 && at != 0 {
        // SAFETY: the title's pointer to the player's character (in its image), then the character's entity
        // number at +0x9C as the title's own code reads it; the getter checked against this build.
        let character = unsafe { std::ptr::read_volatile(at as *const usize) };
        if character != 0 {
            let id = unsafe { std::ptr::read_volatile((character + 0x9C) as *const u32) };
            let get = unsafe { std::mem::transmute::<usize, extern "C" fn(u32) -> usize>(getter) };
            INVENTORY_AT.store(get(id), Ordering::Relaxed);
        }
    }
    if EMPTY_STREETS.load(Ordering::Relaxed) {
        for i in N_DENSITIES {
            native(i, &[0f32.to_bits() as u64]);
        }
    } else if EXTRA_ON.load(Ordering::Relaxed) & X_CROWDED != 0 {
        for i in N_DENSITIES {
            native(i, &[2f32.to_bits() as u64]);
        }
    }
    let asked = on | off;
    let is_on = |b: u32| on & b != 0;
    if hour != 0 {
        native(N_CLOCK, &[(hour - 1) as u64, 0, 0, 0]);
    }
    let set_weather = |hash: u32| native(N_WEATHER, &[hash as u64, 1, 1, 0, 0f32.to_bits() as u64, 0, 0]);
    if weather == larp_modmenu::features::WEATHER_NORMAL {
        // The type of before back, then the cycle let go (nothing when the menu changed nothing).
        let before = WEATHER_BEFORE.swap(0, Ordering::Relaxed);
        if before != 0 {
            set_weather(before);
            native(N_CLEAR_WEATHER_PERSIST, &[]);
            native(N_CLEAR_OVERRIDE_WEATHER, &[]);
        }
    } else if weather != 0 {
        if WEATHER_BEFORE.load(Ordering::Relaxed) == 0 {
            if let Some([now, ..]) = native(N_WEATHER_NOW, &[]) {
                WEATHER_BEFORE.store(now as u32, Ordering::Relaxed);
            }
        }
        set_weather(weather);
    }
    let in_script = IN_SCRIPT.load(Ordering::Relaxed);
    // What is held at every pass (the move rate), at most every HELD_EVERY_MS.
    let held = HELD_ON.load(Ordering::Relaxed);
    let now = waypoint_clock();
    let held_due = held != 0 && now.saturating_sub(HELD_AT.load(Ordering::Relaxed)) >= HELD_EVERY_MS;
    if held_due {
        HELD_AT.store(now, Ordering::Relaxed);
    }
    if POWER_LEVEL.load(Ordering::Relaxed) == 0 && POWER_APPLIED.load(Ordering::Relaxed) != 0 {
        power_undo();
    }
    if larp_modmenu::scene::enabled() {
        models_step();
    }
    let hold = WANTED_HOLD_UNTIL.load(Ordering::Relaxed);
    if hold != 0 && now >= hold {
        WANTED_HOLD_UNTIL.store(0, Ordering::Relaxed);
        if !NEVER_WANTED_ON.load(Ordering::Relaxed) {
            native(N_MAX_WANTED, &[5]);
        }
    }
    if asked & F_FREEZE != 0 {
        // PAUSE_CLOCK finds the local player through the running script: at the cheat processing it is null and the
        // title crashed (session 2026-11-29_23-56-51_auto, image+0x29974e8 under 0x3cd53ec).
        if in_script {
            native(N_PAUSE_CLOCK, &[is_on(F_FREEZE) as u64]);
        } else if wait_for_script() {
            NATIVE_ON.fetch_or(on & F_FREEZE, Ordering::Relaxed);
            NATIVE_OFF.fetch_or(off & F_FREEZE, Ordering::Relaxed);
        } else {
            NO_SCRIPT.fetch_add(1, Ordering::Relaxed);
        }
    }
    if asked & F_WEATHER_FROZEN != 0 {
        native(N_WEATHER_FROZEN, &[is_on(F_WEATHER_FROZEN) as u64]);
    }
    if world != 0 {
        use larp_modmenu::features::WorldAction as W;
        let has = |a: W| world & 1 << a as u32 != 0;
        for (a, level) in [(W::RainHeavy, 1.0f32), (W::RainNone, 0.0), (W::RainWeather, -1.0)] {
            if has(a) {
                native(N_RAIN, &[level.to_bits() as u64]);
            }
        }
        for (a, speed) in [(W::WindStrong, 12.0f32), (W::WindNone, 0.0), (W::WindWeather, -1.0)] {
            if has(a) {
                native(N_WIND, &[speed.to_bits() as u64]);
            }
        }
    }
    if asked & F_SLOWMO != 0 {
        let scale: f32 = if is_on(F_SLOWMO) { 0.3 } else { 1.0 };
        native(N_TIME_SCALE, &[scale.to_bits() as u64]);
    }
    if asked & F_WANTED != 0 {
        native(N_MAX_WANTED, &[if is_on(F_WANTED) { 0 } else { 5 }]);
    }
    let character_jobs = asked & !(F_FREEZE | F_WANTED) != 0 || revive || vehicle != 0 || collection != 0 || equip != 0 || armour || up || outfit != 0 || give != 0 || forward || check || call_at != 0 || drop != 0 || fun != 0 || meteor || gojo_active() || sukuna_active() || goku::goku_active() || larp_modmenu::controls::skin_due() || waypoint || teleporting || ground || goto.is_some() || held_due || world >> 6 != 0 || NATIVE_OUTFIT_APPLY.load(Ordering::Relaxed) != 0 || NATIVE_LOOK.load(Ordering::Relaxed) != 0 || LOOK_TEMP.load(Ordering::Relaxed) != 0
        // The bodyguard and the gun's vehicle wait for a pass too (without a held feature none came: session
        // 2026-11-30_20-31-34_auto).
        || NATIVE_BODYGUARD.load(Ordering::Relaxed) != 0 || SWAP_BACK.load(Ordering::Relaxed) || GUARD_MADE[1].load(Ordering::Relaxed) != 0 || GUARD_EQUIP[3].load(Ordering::Relaxed) != 0 || NATIVE_GUARDS_AWAY.load(Ordering::Relaxed) || NATIVE_GUARD_ORDER.load(Ordering::Relaxed) != 0 || NATIVE_RECRUIT.load(Ordering::Relaxed) || GUARD_COUNT.load(Ordering::Relaxed) != 0 || NATIVE_VGUN_THROW.load(Ordering::Relaxed) || VGUN_WAIT_SINCE.load(Ordering::Relaxed) != 0
        || STATUS_ASKED.load(Ordering::Relaxed) || FOES_ON.load(Ordering::Relaxed);
    // LOCAL (14/12): the character chosen in the launcher takes the game's place once it stands there.
    if larp_modmenu::chosen::waits() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let now = waypoint_clock();
        if now >= NEXT.load(Ordering::Relaxed) {
            NEXT.store(now + 200, Ordering::Relaxed);
            if let Some([c0, c1, ..]) = native(N_PLAYER_PED, &[0]).filter(|r| r[0] | r[1] != 0)
                && position_of(c0, c1).is_some_and(|p| p.iter().all(|v| v.is_finite()) && p != [0.0; 3])
                && native(N_DEAD, &[c0, c1]).is_some_and(|r| r[0] & 0xFF == 0)
            {
                larp_modmenu::chosen::arrives(now);
            }
        }
    }
    if !character_jobs {
        return;
    }
    let Some([c0, c1, ..]) = native(N_PLAYER_PED, &[0]) else { return };
    // The wide study: Lucia's handle found in the character pool every 2 s.
    if study::enabled() {
        static LUCIA_AT: AtomicU64 = AtomicU64::new(0);
        let now = waypoint_clock();
        if now.saturating_sub(LUCIA_AT.load(Ordering::Relaxed)) >= 2_000 {
            LUCIA_AT.store(now, Ordering::Relaxed);
            let (found, _) = find_in_character_pool(LUCIA_MODEL);
            let picked = (COMPANION_PICKED[0].load(Ordering::Relaxed), COMPANION_PICKED[1].load(Ordering::Relaxed));
            let (h0, h1) = found.unwrap_or(picked);
            study::LUCIA[0].store(h0, Ordering::Relaxed);
            study::LUCIA[1].store(h1, Ordering::Relaxed);
            // Lucia's object tree beside a guard's, and the player's (who drives her: the partner code).
            static LAST_TREES: Mutex<[String; 3]> = Mutex::new([String::new(), String::new(), String::new()]);
            let guard = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).first().copied();
            let mut last = LAST_TREES.lock().unwrap_or_else(|e| e.into_inner());
            for (k, who, handle) in [(0, "lucia", (h0 != 0).then_some((h0, h1))), (1, "guard", guard), (2, "player", Some((c0, c1)))] {
                let Some((g0, g1)) = handle else { continue };
                let line = object_tree(g0, g1);
                if !line.is_empty() && line != last[k] {
                    COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(format!("TREE {who}: {line}"));
                    last[k] = line;
                }
            }
        }
    }
    // The guards' fear gauges held at 0 at every pass, in a script's call or at the cheat processing alike (memory reads
    // and writes, no native): every 250 ms in a script's call only, they still reached 3.5 and 5.8 in a GOD MODE fight
    // (the player's session 2026-12-01_20-33-32), the hook being at the cheat processing for GOD MODE's top-ups.
    if GUARD_COUNT.load(Ordering::Relaxed) != 0 {
        let guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for (k, slot) in GUARD_ENTITIES[..8].iter().enumerate() {
            // A dead guard left out (the buddy component's veto keeps only the living ones).
            let entity = guards
                .get(k)
                .filter(|&&(g0, g1)| !native(N_DEAD, &[g0, g1]).is_some_and(|r| r[0] & 0xFF != 0))
                .map_or(0, |&(g0, g1)| entity_of_handle(g0, g1));
            slot.store(entity as u64, Ordering::Relaxed);
        }
        for (g0, g1) in guards {
            guard_calm(g0, g1);
        }
    } else if GUARD_ENTITIES[0].load(Ordering::Relaxed) != 0 {
        for slot in &GUARD_ENTITIES[..8] {
            slot.store(0, Ordering::Relaxed);
        }
    }
    if c0 == 0 && c1 == 0 {
        NO_PLAYER.fetch_add(1, Ordering::Relaxed);
        // Asked again at the next pass (the character is not there yet).
        NATIVE_ON.fetch_or(on & !(F_FREEZE | F_WANTED), Ordering::Relaxed);
        NATIVE_OFF.fetch_or(off & !(F_FREEZE | F_WANTED), Ordering::Relaxed);
        NATIVE_REVIVE.fetch_or(revive, Ordering::Relaxed);
        NATIVE_VEHICLE.fetch_or(vehicle, Ordering::Relaxed);
        return;
    }
    look_step(c0, c1);
    outfit_apply_step(c0, c1);
    let flag = |b: u32| is_on(b) as u64;
    if asked & F_INVINCIBLE != 0 {
        // Not PLAYER_ID: it reads the running script's thread, there is none here (session natives-nommees:
        // a crash at image+0x53692ec under 0x22d3143); so not SET_PLAYER_INVINCIBLE either.
        native(N_INVINCIBLE, &[c0, c1, flag(F_INVINCIBLE)]);
        native(N_CAN_BE_DAMAGED, &[c0, c1, !is_on(F_INVINCIBLE) as u64]);
    }
    if asked & F_INVISIBLE != 0 {
        native(N_VISIBLE, &[c0, c1, !is_on(F_INVISIBLE) as u64]);
        if !is_on(F_INVISIBLE) {
            native(N_VISIBLE_TOO, &[c0, c1, 1, 0]);
        }
    }
    if asked & F_STAMINA != 0 {
        let use_factor: f32 = if is_on(F_STAMINA) { 0.0 } else { 1.0 };
        native(N_STAMINA_USE, &[c0, c1, use_factor.to_bits() as u64]);
        if is_on(F_STAMINA) {
            native(N_STAMINA_RESTORE, &[c0, c1, 100f32.to_bits() as u64]);
        }
    }
    if asked & F_POLICE_IGNORE != 0 {
        native(N_POLICE_IGNORE, &[c0, c1, flag(F_POLICE_IGNORE)]);
    }
    if asked & F_EVERYONE_IGNORE != 0 {
        native(N_EVERYONE_IGNORE, &[c0, c1, flag(F_EVERYONE_IGNORE)]);
    }
    if asked & F_AMMO != 0 {
        native(N_AMMO, &[c0, c1, flag(F_AMMO)]);
    }
    if asked & F_NO_RAGDOLL != 0 {
        native(N_CAN_RAGDOLL, &[c0, c1, !is_on(F_NO_RAGDOLL) as u64]);
    }
    if asked & F_BREATH != 0 {
        let seconds: f32 = if is_on(F_BREATH) { 50_000.0 } else { 10.0 };
        native(N_UNDERWATER, &[c0, c1, seconds.to_bits() as u64]);
    }
    if asked & F_SUPER_RUN != 0 && !is_on(F_SUPER_RUN) {
        native(N_CLEAR_MOVE_RATE, &[c0, c1]);
    }
    if held_due && held & F_SUPER_RUN != 0 {
        native(N_MOVE_RATE, &[c0, c1, 1.6f32.to_bits() as u64]);
        super_run_step(c0, c1);
    }
    if held_due && held & F_POWER_HELD != 0 {
        power_step(c0, c1);
    }
    let script = if in_script { current_script_id() } else { 0 };
    if in_script {
        script_seen(script);
    }
    if in_script {
        // Read, not taken: cleared only once made or given up (taken and put back, it raced the tick's idle check).
        let model = NATIVE_BODYGUARD.load(Ordering::Relaxed);
        if model != 0 {
            // Waited for: the model loaded as the title says it, and a second more.
            let now = waypoint_clock().max(1);
            if GUARD_WAIT[0].load(Ordering::Relaxed) != model {
                GUARD_WAIT[0].store(model, Ordering::Relaxed);
                GUARD_WAIT[1].store(now, Ordering::Relaxed);
                GUARD_WAIT[2].store(0, Ordering::Relaxed);
            }
            let loaded = native(N_MODEL_LOADED, &[model]).is_some_and(|r| r[0] & 0xFF != 0);
            if !loaded {
                native(N_REQUEST_MODEL, &[model]);
            }
            if loaded && GUARD_WAIT[2].load(Ordering::Relaxed) == 0 {
                GUARD_WAIT[2].store(now, Ordering::Relaxed);
            }
            let since_loaded = GUARD_WAIT[2].load(Ordering::Relaxed);
            let (usual, seen) = script_usual();
            let right_script = seen >= SCRIPT_SEEN_ENOUGH && script == usual;
            if loaded && right_script && now.saturating_sub(since_loaded) >= GUARD_LOADED_MS {
                // Cleared only if still this request (a newer one asked meanwhile is kept for the next pass).
                let _ = NATIVE_BODYGUARD.compare_exchange(model, 0, Ordering::Relaxed, Ordering::Relaxed);
                GUARD_WAIT[0].store(0, Ordering::Relaxed);
                GUARD_SCRIPT.store(script as u64 | (seen as u64) << 32, Ordering::Relaxed);
                bodyguard_make(model, c0, c1);
            } else if now.saturating_sub(GUARD_WAIT[1].load(Ordering::Relaxed)) >= GUARD_LOAD_MS {
                let _ = NATIVE_BODYGUARD.compare_exchange(model, 0, Ordering::Relaxed, Ordering::Relaxed);
                GUARD_WAIT[0].store(0, Ordering::Relaxed);
                GUARD_NOT_LOADED.fetch_add(1, Ordering::Relaxed);
                SWAP_NEXT.store(false, Ordering::Relaxed);
                FOE_NEXT.store(false, Ordering::Relaxed);
            }
        }
        let equip_at = GUARD_EQUIP[3].load(Ordering::Relaxed);
        if equip_at != 0 && waypoint_clock() >= equip_at {
            GUARD_EQUIP[3].store(0, Ordering::Relaxed);
            let (g0, g1, spec) = (GUARD_EQUIP[0].load(Ordering::Relaxed), GUARD_EQUIP[1].load(Ordering::Relaxed), GUARD_EQUIP[2].load(Ordering::Relaxed));
            native(N_EQUIP, &[g0, g1, spec, 1, 0, 0, 0, 0]);
        }
        let made_at = GUARD_MADE[1].load(Ordering::Relaxed);
        let (usual, seen) = script_usual();
        if made_at != 0 && waypoint_clock().saturating_sub(made_at) >= GUARD_SETTLE_MS && seen >= SCRIPT_SEEN_ENOUGH && script == usual {
            bodyguard_setup(c0, c1);
        }
        if NATIVE_RECRUIT.swap(false, Ordering::Relaxed) {
            bodyguard_recruit(c0, c1);
        }
        if let n @ 1.. = GORE.swap(0, Ordering::Relaxed) {
            gore_test(c0, c1, n);
        }
        match UNSTICK.swap(0, Ordering::Relaxed) {
            0 => {}
            n => {
                match n {
                    1 => { native(N_FREEZE_POSITION, &[c0, c1, 0]); }
                    2 => { native(N_CLEAR_TASKS, &[c0, c1, 0]); }
                    3 => { native(N_CLEAR_TASKS, &[c0, c1, 1]); }
                    4 => { native(N_CLEAR_TASKS_NOW, &[c0, c1]); }
                    5 => { native(N_STAND_STILL, &[c0, c1, 1]); }
                    7 => {
                        native(N_DYNAMIC, &[c0, c1, 1]);
                        native(N_ACTIVATE_PHYSICS, &[c0, c1]);
                    }
                    8 => { native(N_FREEZE_OTHER, &[c0, c1, 0]); }
                    9 => { native(N_COLLISION, &[c0, c1, 1, 1, 0]); }
                    6 => {
                        if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
                            native(N_SET_COORDS, &[c0, c1, xy, zw & 0xFFFF_FFFF, 0, 0, 0, 0, 0]);
                        }
                    }
                    _ => {}
                }
                tracing::info!(way = n, "mod menu: TEST unstick (1 unfreeze, 2 clear tasks, 3 clear at once, 4 clear immediately, 5 stand still 1 ms, 6 put back in place, 7 dynamic + physics, 8 the other freeze off, 9 collision on)");
            }
        }
        if FOES_ON.load(Ordering::Relaxed) || STATUS_ASKED.load(Ordering::Relaxed) {
            foes_step(c0, c1, STATUS_ASKED.swap(false, Ordering::Relaxed));
        }
        if SWAP_BACK.swap(false, Ordering::Relaxed) {
            player_swap_back(c0, c1);
        }
        if GUARD_COUNT.load(Ordering::Relaxed) != 0 && waypoint_clock().saturating_sub(DEFEND_AT.load(Ordering::Relaxed)) >= DEFEND_EVERY_MS {
            DEFEND_AT.store(waypoint_clock(), Ordering::Relaxed);
            guards_rejoin(c0, c1);
            guards_defend(c0, c1);
        }
        if GUARD_COUNT.load(Ordering::Relaxed) != 0 && waypoint_clock().saturating_sub(GUARDS_AT.load(Ordering::Relaxed)) >= GUARDS_EVERY_MS {
            GUARDS_AT.store(waypoint_clock(), Ordering::Relaxed);
            guards_follow(c0, c1);
        }
        match NATIVE_GUARD_ORDER.swap(0, Ordering::Relaxed) {
            // In the usual script's call only (as the guards' setup), else asked again at the next pass for 10 s.
            5 if seen >= SCRIPT_SEEN_ENOUGH && script == usual => {
                COPY_ASKED.store(0, Ordering::Relaxed);
                copy_companion(c0, c1);
            }
            5 => {
                let now = waypoint_clock().max(1);
                let asked = match COPY_ASKED.load(Ordering::Relaxed) {
                    0 => {
                        COPY_ASKED.store(now, Ordering::Relaxed);
                        now
                    }
                    t => t,
                };
                if now.saturating_sub(asked) < 10_000 {
                    NATIVE_GUARD_ORDER.store(5, Ordering::Relaxed);
                } else {
                    COPY_ASKED.store(0, Ordering::Relaxed);
                    COMPANION_LINES.lock().unwrap_or_else(|e| e.into_inner()).push("companion: the usual script never ran in 10 s; nothing copied".into());
                }
            }
            1 | 2 => {
                // SUIVRE / ATTENDRE ICI: told afresh at the next look.
                GUARDS_HOLD.store(NATIVE_GUARD_ORDER_LAST.load(Ordering::Relaxed) == 2, Ordering::Relaxed);
                for s in GUARD_STATE.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
                    s.1 = 0;
                }
            }
            which @ (3 | 4) => {
                // RENVOYER LE PLUS PROCHE / LE DERNIER: that one let go (as RENVOYER does for all).
                let mut guards = GUARDS.lock().unwrap_or_else(|e| e.into_inner());
                let pick = if which == 4 {
                    guards.len().checked_sub(1)
                } else {
                    let (px, py, pz) = native(N_COORDS, &[c0, c1, 1]).map_or((0.0, 0.0, 0.0), vector);
                    guards
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &(g0, g1))| {
                            native(N_COORDS, &[g0, g1, 1]).map(|r| {
                                let (x, y, z) = vector(r);
                                (i, (x - px).powi(2) + (y - py).powi(2) + (z - pz).powi(2))
                            })
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(i, _)| i)
                };
                if let Some(i) = pick {
                    let (g0, g1) = guards.remove(i);
                    native(N_LEAVE_GROUP, &[g0, g1]);
                    native(N_INVINCIBLE, &[g0, g1, 0]);
                    native(N_MISSION_ENTITY, &[g0, g1, 0, 0]);
                    GUARD_COUNT.store(guards.len() as u32, Ordering::Relaxed);
                    GUARD_SENT_ONE.fetch_add(1, Ordering::Relaxed);
                }
                if guards.is_empty() {
                    NATIVE_GUARDS_AWAY.store(true, Ordering::Relaxed);
                }
            }
            _ => {}
        }
        if NATIVE_GUARDS_AWAY.swap(false, Ordering::Relaxed) {
            GUARDS_HOLD.store(false, Ordering::Relaxed);
            HOSTILES.lock().unwrap_or_else(|e| e.into_inner()).clear();
            GUARD_COUNT.store(0, Ordering::Relaxed);
            if PLAYER_SHIELDED.swap(false, Ordering::Relaxed) {
                native(N_DAMAGED_BY_GROUP, &[c0, c1, 1, PLAYER_GROUP_HASH]);
            }
            GUARDS_HATE_COPS.store(false, Ordering::Relaxed);
            for (g0, g1) in std::mem::take(&mut *GUARDS.lock().unwrap_or_else(|e| e.into_inner())) {
                native(N_LEAVE_GROUP, &[g0, g1]);
                native(N_INVINCIBLE, &[g0, g1, 0]);
                native(N_MISSION_ENTITY, &[g0, g1, 0, 0]);
            }
        }
    }
    if held_due && held & (F_BOOM_SHOTS | F_FIRE_SHOTS | H_ONE_HIT | H_DELETE | H_FORCE) != 0 {
        shots_step(c0, c1, held);
    }
    extra_step(c0, c1);
    if REVEAL_NEXT.load(Ordering::Relaxed) != 0 && (in_script || !wait_for_script()) {
        reveal_step();
    }
    if held_due && held & F_VEHICLE_GUN != 0 {
        let now = waypoint_clock();
        if now.saturating_sub(VGUN_AT.load(Ordering::Relaxed)) >= VGUN_EVERY_MS && native(N_IS_SHOOTING, &[c0, c1]).is_some_and(|r| r[0] & 0xFF != 0) {
            VGUN_AT.store(now, Ordering::Relaxed);
            VGUN_SHOT.store(true, Ordering::Relaxed);
        }
    }
    if NATIVE_VGUN_THROW.swap(false, Ordering::Relaxed) {
        VGUN_WAIT_SINCE.store(waypoint_clock().max(1), Ordering::Relaxed);
    }
    let waiting = VGUN_WAIT_SINCE.load(Ordering::Relaxed);
    if waiting != 0 {
        let image = IMAGE.0.load(Ordering::Relaxed);
        let mut slot = [0u8; 4];
        let index = if image != 0 && read(image + LAST_VEHICLE_RVA, &mut slot) { u32::from_le_bytes(slot) } else { NO_VEHICLE };
        let vehicle = entity_of_index(index);
        if vehicle != 0 {
            VGUN_WAIT_SINCE.store(0, Ordering::Relaxed);
            if let Some((v0, v1)) = handle_of(vehicle) {
                vehicle_throw(v0, v1);
            }
        } else if waypoint_clock().saturating_sub(waiting) > VGUN_WAIT_MS {
            VGUN_WAIT_SINCE.store(0, Ordering::Relaxed);
        }
    }
    if held_due && held & F_SUPER_JUMP != 0 {
        super_jump_step(c0, c1);
    }
    if asked & F_NOCLIP != 0 {
        let on = is_on(F_NOCLIP);
        native(N_FREEZE_POSITION, &[c0, c1, on as u64]);
        native(N_COLLISION, &[c0, c1, !on as u64, 1, 0]);
        NOCLIP_AT.store(0, Ordering::Relaxed);
        NOCLIP_POS[0].store(0, Ordering::Relaxed);
    }
    if held_due && held & F_NOCLIP != 0 {
        noclip_step(c0, c1);
    }
    if asked & F_FOCUS != 0 && is_on(F_FOCUS) {
        native(N_SET_FOCUS, &[c0, c1, 0, 100f32.to_bits() as u64]);
        let meter = native(N_GET_FOCUS, &[c0, c1, 0]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
        FOCUS_SEEN.store(meter | 1 << 63, Ordering::Relaxed);
    }
    if asked & F_CLIP != 0 {
        native(N_CLIP, &[c0, c1, flag(F_CLIP)]);
    }
    if revive {
        native(N_RESURRECT, &[c0, c1]);
    }
    if armour {
        native(N_ARMOUR, &[c0, c1, 100]);
        // Health back too (130, the player's full health read in the state reports): below FOE_SAFE_HEALTH the test
        // enemies are killed as soon as made (gojo-test29, the player at 42 after the earlier fights).
        native(N_SET_HEALTH, &[c0, c1, 130, 0, 0, 0, 0]);
    }
    if !in_script && (collection != 0 || give != 0) {
        // Gives made outside a script never reached the inventory (sessions 2026-11-29_23-56-51_auto and before):
        // they wait for the script's place.
        if wait_for_script() {
            if collection != 0 {
                NATIVE_COLLECTION.store(collection, Ordering::Relaxed);
            }
            if give != 0 {
                NATIVE_GIVE.store(give, Ordering::Relaxed);
            }
        } else {
            NO_SCRIPT.fetch_add(1, Ordering::Relaxed);
        }
    } else if collection != 0 {
        // A loadout, the same way as a weapon (the inner give: session 2026-11-29_23-18-12_auto, the native's way
        // left weapons on the character but out of its inventory).
        let seen = give_opened(collection, larp_modmenu::features::give_adds(), c0, c1);
        for (a, v) in GIVE_SEEN.iter().zip(seen) {
            a.store(v, Ordering::Relaxed);
        }
    }
    if equip != 0 {
        // Equip now; no attach point or option.
        native(N_EQUIP, &[c0, c1, equip as u64, 1, 0, 0, 0, 0]);
    }
    if call_at != 0 {
        let kinds = CALL_KINDS.load(Ordering::Relaxed);
        let n = CALL_COUNT.load(Ordering::Relaxed) as usize;
        let needs_vehicle = (0..12).any(|i| (kinds >> (2 * i)) & 3 == 2);
        let mut buffers_used = 0u32;
        let vehicle = if needs_vehicle { native(N_VEHICLE_OF, &[c0, c1, 1]).map(|r| (r[0], r[1])) } else { None };
        let mut slots = [0u64; 12];
        let mut i = 0;
        while i < n.min(12) {
            match (kinds >> (2 * i)) & 3 {
                1 if i + 1 < 12 => {
                    slots[i] = c0;
                    slots[i + 1] = c1;
                    i += 2;
                }
                2 if i + 1 < 12 => {
                    let (v0, v1) = vehicle.unwrap_or((0, 0));
                    slots[i] = v0;
                    slots[i + 1] = v1;
                    i += 2;
                }
                3 => {
                    // A buffer of ours: the native reads and writes it as a script's variables.
                    let b = (CALL_SLOTS[i].load(Ordering::Relaxed) as usize).min(3);
                    slots[i] = larp_modmenu::features::CALL_BUFFERS[b].as_ptr() as u64;
                    buffers_used |= 1 << b;
                    i += 1;
                }
                _ => {
                    slots[i] = CALL_SLOTS[i].load(Ordering::Relaxed);
                    i += 1;
                }
            }
        }
        let mut result = [0u64; 4];
        let mut call = NativeCall { args: slots.as_mut_ptr(), result: result.as_mut_ptr(), count: n as u32, zero: 0 };
        // SAFETY: a handler of the title's natives found by its code and checked against this build (see
        // `find_native`), given 12 slots and 4 words of result, as the title's scripts call it.
        let handler = unsafe { std::mem::transmute::<usize, extern "C" fn(*mut NativeCall)>(call_at) };
        handler(&mut call);
        for (w, v) in CALL_RESULT.iter().zip(result.into_iter().chain([c0, vehicle.map_or(0, |v| v.0)])) {
            w.store(v, Ordering::Relaxed);
        }
        CALL_BUFFERS_USED.store(buffers_used, Ordering::Relaxed);
        CALL_DONE.store(true, Ordering::Relaxed);
    }
    if check {
        // The list was read on the poll thread before the check was asked (its OnceLock is set).
        let mut held = 1u64 << 63;
        for (i, e) in larp_modmenu::weapons::weapons().iter().enumerate().take(63) {
            if native(N_HAS_WEAPON, &[c0, c1, e.hash as u64, 0, 0]).is_some_and(|r| r[0] & 0xFF != 0) {
                held |= 1 << i;
            }
        }
        let in_hand = native(N_SELECTED_WEAPON, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
        CHECK_SEEN[1].store(in_hand, Ordering::Relaxed);
        CHECK_SEEN[0].store(held, Ordering::Relaxed);
    }
    if give != 0 && in_script {
        // A weapon's collection, adding to the weapons (or replacing: `givemode`).
        let seen = give_opened(give, larp_modmenu::features::give_adds(), c0, c1);
        for (a, v) in GIVE_SEEN.iter().zip(seen) {
            a.store(v, Ordering::Relaxed);
        }
    }
    if fun != 0 || meteor {
        fun_step(fun, c0, c1);
    }
    if larp_modmenu::controls::skin().is_some() {
        goku::layer_ready(c0, c1, waypoint_clock());
    }
    if gojo_asked(fun) || gojo_active() || gojo_kill_pending() || gojo_unguard_pending() || gojo_doomed_pending() {
        gojo_step(fun, c0, c1, larp_modmenu::god_mode(), NO_RAGDOLL_ON.load(Ordering::Relaxed));
    }
    let fun = fun | sukuna_melee(c0, c1);
    if fun != 0 || sukuna_active() {
        sukuna_step(fun, c0, c1);
    }
    // GOKU (11/12): his techniques, flight and aura (modgame_goku.rs).
    let fun = fun | goku::goku_melee(c0, c1);
    if goku::goku_active() {
        goku::goku_step(fun, c0, c1);
    }
    gojo_slowmo_step();
    gojo_shot_step();
    let (skin_on, infinity_on, water_on) = (GOJO_SKIN_ON.load(Ordering::Relaxed), GOJO_INFINITY_ON.load(Ordering::Relaxed), GOJO_WATER_ON.load(Ordering::Relaxed));
    if skin_on || SKIN_GUARD.load(Ordering::Relaxed) != 0 {
        skin_guard(c0, c1, skin_on, NO_RAGDOLL_ON.load(Ordering::Relaxed));
    }
    if skin_on {
        // Out of the script's block: there it never ran (gojo-test34).
        if let n @ 1.. = BOOM.swap(0, Ordering::Relaxed) {
            boom_test(c0, c1, n);
        }
        cam_watch(c0, c1);
    }
    if skin_on || infinity_on || water_on || off & F_GOJO_INFINITY != 0 {
        gojo_passive(c0, c1, skin_on, infinity_on, water_on, larp_modmenu::god_mode(), NO_RAGDOLL_ON.load(Ordering::Relaxed));
    }
    if off & F_GOJO_SKIN != 0 {
        // SKIN GOJO off: the character shown again (unless INVISIBLE is on).
        let invisible = larp_modmenu::features::on(larp_modmenu::Feature::Invisible);
        native(N_VISIBLE, &[c0, c1, !invisible as u64]);
        if !invisible {
            native(N_VISIBLE_TOO, &[c0, c1, 1, 0]);
        }
    }
    if world & 0xFC0 != 0 {
        // The wanted level (actions 6 to 11): set, or cleared, then read back.
        use larp_modmenu::features::WorldAction as W;
        if world & 1 << W::WantedClear as u32 != 0 {
            // Cleared, and held at 0 for 3 s so that the police let go (the player, 30/11: the clear alone did not
            // take the stars away), then back to 5.
            native(N_MAX_WANTED, &[0]);
            native(N_SET_WANTED, &[c0, c1, 0]);
            native(N_CLEAR_WANTED, &[c0, c1]);
            WANTED_HOLD_UNTIL.store(waypoint_clock() + 3_000, Ordering::Relaxed);
        }
        for (a, stars) in [(W::Wanted1, 1u64), (W::Wanted2, 2), (W::Wanted3, 3), (W::Wanted4, 4), (W::Wanted5, 5)] {
            if world & 1 << a as u32 != 0 {
                native(N_SET_WANTED, &[c0, c1, stars]);
            }
        }
        let now = native(N_GET_WANTED, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
        WANTED_SEEN.store(now | 1 << 63, Ordering::Relaxed);
    }
    if world >> 12 != 0 {
        // Leonida's next batch: the clock, the waves, the character cleaned, a position kept and gone back to.
        use larp_modmenu::features::WorldAction as W;
        let has = |a: W| world & 1 << a as u32 != 0;
        if has(W::HourPlus) {
            native(N_ADD_CLOCK, &[1, 0, 0]);
        }
        if has(W::HourMinus) {
            native(N_ADD_CLOCK, &[23, 0, 0]);
        }
        for (a, scale) in [(W::WavesCalm, 0.0f32), (W::WavesStrong, 3.0), (W::WavesNormal, 1.0)] {
            if has(a) {
                native(N_WAVES, &[scale.to_bits() as u64]);
            }
        }
        if has(W::CleanPlayer) {
            native(N_CLEAR_BLOOD, &[c0, c1]);
            native(N_CLEAR_WET, &[c0, c1]);
        }
        if has(W::SavePosition) {
            if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
                SAVED_XY.store(xy, Ordering::Relaxed);
                SAVED_Z.store(zw & 0xFFFF_FFFF | 1 << 32, Ordering::Relaxed);
            }
        }
        let z = SAVED_Z.load(Ordering::Relaxed);
        if has(W::Lightning) {
            native(N_LIGHTNING, &[]);
        }
        for (a, level) in [(W::GravityNormal, 0u64), (W::GravityLow, 1), (W::GravityVeryLow, 2), (W::GravityNone, 3)] {
            if has(a) {
                native(N_GRAVITY, &[level]);
            }
        }
        if has(W::BringOther) {
            bring_other(c0, c1);
        }
        if has(W::Wanted6) {
            // Kerosene raises the cap to 6 (and a score cap, a native not found here) before the level.
            native(N_MAX_WANTED, &[6]);
            native(N_SET_WANTED, &[c0, c1, 6]);
            let now = native(N_GET_WANTED, &[c0, c1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
            WANTED_SEEN.store(now | 1 << 63, Ordering::Relaxed);
        }
        if has(W::RevealMap) && REVEAL_NEXT.load(Ordering::Relaxed) == 0 {
            REVEAL_NEXT.store(1, Ordering::Relaxed);
            tracing::info!("mod menu: the map's fog being cleared");
        }
        if has(W::HandsUpNearest) || has(W::HandsUpAll) {
            if let Some(p) = position_of(c0, c1) {
                let (radius, most) = if has(W::HandsUpAll) { (40.0, 24) } else { (15.0, 1) };
                for (h, _, vehicle) in gojo_targets(c0, c1, p, radius, most) {
                    if !vehicle {
                        native(N_HANDS_UP, &[h.0, h.1, 10_000, c0, c1, u32::MAX as u64, 0]);
                    }
                }
            }
        }
        if has(W::TeleportBack) {
            let bz = BACK_Z.load(Ordering::Relaxed);
            if bz != 0 {
                native(N_SET_COORDS, &[c0, c1, BACK_XY.load(Ordering::Relaxed), bz & 0xFFFF_FFFF, 0, 0, 0, 0, 0]);
            }
        }
        if has(W::GotoSaved) && z != 0 {
            remember_spot(c0, c1);
            // Put there at its own height (by the place teleport, the ground probe from 5 m above found the roof
            // over the balcony: session 2026-11-30_12-52-04_auto).
            native(N_SET_COORDS, &[c0, c1, SAVED_XY.load(Ordering::Relaxed), z & 0xFFFF_FFFF, 0, 0, 0, 0, 0]);
        }
    }
    if waypoint || goto.is_some() {
        remember_spot(c0, c1);
    }
    if waypoint || teleporting || goto.is_some() {
        waypoint_step(waypoint, goto, c0, c1);
    }
    if ground {
        if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
            let z0 = f32::from_bits(zw as u32);
            for (i, up) in [(1usize, 5.0f32), (2, 50.0)] {
                let mut z = 0f32;
                let mut normal = [0f32; 4];
                // SAFETY: as in `waypoint_step`: the native writes through the third and fourth slots, ours.
                let found = native(N_GROUND_Z, &[xy, (z0 + up).to_bits() as u64, &mut z as *mut f32 as u64, normal.as_mut_ptr() as u64]).is_some_and(|r| r[0] & 0xFF != 0);
                GROUND_SEEN[i].store((found as u64) << 32 | z.to_bits() as u64, Ordering::Relaxed);
            }
        }
        GROUND_SEEN[0].store(1 << 63, Ordering::Relaxed);
    }
    if drop != 0 {
        // 2 m in front (GET_ENTITY_HEADING in degrees: forward is (-sin, cos)), at the character's height; the
        // arguments as the session's call that made one (no network, no amount, nothing attached).
        if let (Some([xy, zw, ..]), Some([h, ..])) = (native(N_COORDS, &[c0, c1, 1]), native(N_HEADING, &[c0, c1])) {
            let (x, y) = (f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32));
            let a = f32::from_bits(h as u32).to_radians();
            let (nx, ny) = (x - 2.0 * a.sin(), y + 2.0 * a.cos());
            if nx.is_finite() && ny.is_finite() {
                let at = nx.to_bits() as u64 | (ny.to_bits() as u64) << 32;
                let made = native(N_CREATE_PICKUP, &[drop as u64, at, zw, 0, u64::MAX, 0, 0, 0]).unwrap_or_default();
                DROP_SEEN[1].store(made[0], Ordering::Relaxed);
                DROP_SEEN[2].store(made[1], Ordering::Relaxed);
            }
        }
        DROP_SEEN[0].store(drop as u64 | 1 << 63, Ordering::Relaxed);
    }
    if in_script && NATIVE_RUN.swap(false, Ordering::Relaxed) {
        // The test menu's `run`: sprinting (3.0) 40 m ahead, by the title's own task.
        if let (Some([xy, zw, ..]), Some([h, ..])) = (native(N_COORDS, &[c0, c1, 1]), native(N_HEADING, &[c0, c1])) {
            let (x, y) = (f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32));
            let a = f32::from_bits(h as u32).to_radians();
            let (nx, ny) = (x - 40.0 * a.sin(), y + 40.0 * a.cos());
            if nx.is_finite() && ny.is_finite() {
                native(N_GO_ANY_MEANS, &[c0, c1, pack(nx, ny), zw & 0xFFFF_FFFF, 3f32.to_bits() as u64, 0, 0, 0, 0, 0]);
            }
        }
    }
    if forward {
        // GET_ENTITY_HEADING in degrees: forward is (-sin, cos).
        if let (Some([xy, zw, ..]), Some([h, ..])) = (native(N_COORDS, &[c0, c1, 1]), native(N_HEADING, &[c0, c1])) {
            let (x, y) = (f32::from_bits(xy as u32), f32::from_bits((xy >> 32) as u32));
            let a = f32::from_bits(h as u32).to_radians();
            let (nx, ny) = (x - 5.0 * a.sin(), y + 5.0 * a.cos());
            if nx.is_finite() && ny.is_finite() {
                let xy = nx.to_bits() as u64 | (ny.to_bits() as u64) << 32;
                native(N_SET_COORDS, &[c0, c1, xy, zw, 0, 0, 0, 0, 0]);
            }
        }
    }
    if outfit != 0 {
        let first = |r: Option<[u64; 4]>| r.map_or(0, |r| r[0]);
        let wears_before = first(native(N_EQUIPPED_OUTFIT, &[c0, c1]));
        let index = first(native(N_PERSCHAR_OF, &[c0, c1])) & 0xFFFF_FFFF;
        let active_before = first(native(N_ACTIVE_OUTFIT, &[index, 0]));
        native(N_SET_ACTIVE_OUTFIT, &[index, outfit as u64, 1]);
        let active_after = first(native(N_ACTIVE_OUTFIT, &[index, 0]));
        let wears_after = first(native(N_EQUIPPED_OUTFIT, &[c0, c1]));
        for (a, v) in OUTFIT_SEEN.iter().zip([outfit as u64, index, active_before, active_after, wears_before, wears_after]) {
            a.store(v, Ordering::Relaxed);
        }
        // Seen by the poll thread even when the slot's hash would read as nothing.
        OUTFIT_SEEN[0].store(outfit as u64 | 1 << 32, Ordering::Relaxed);
    }
    if up {
        // The character's position (x, y, z packed in 16 bytes), then the same 50 m higher.
        if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
            let z = f32::from_bits(zw as u32) + 50.0;
            if z.is_finite() {
                let zw = (zw & !0xFFFF_FFFF) | z.to_bits() as u64;
                native(N_SET_COORDS, &[c0, c1, xy, zw, 0, 0, 0, 0, 0]);
            }
        }
    }
    let vehicle_jobs = asked & (F_NO_COLLISION | F_VEHICLE_INVISIBLE | F_VEHICLE_GOD | F_BULLETPROOF_TYRES | F_NO_VISIBLE_DAMAGE) != 0 || vehicle != 0;
    if !vehicle_jobs {
        return;
    }
    use larp_modmenu::features::VehicleAction as A;
    if vehicle & (1 << A::EnterNearest as u32) != 0 {
        // The nearest vehicle within 15 m, any model (flags 70 as the title's scripts pass them, else 0); the
        // character put at its wheel (seat -1), before the player's vehicle is looked for below.
        if let Some([xy, zw, ..]) = native(N_COORDS, &[c0, c1, 1]) {
            let radius = 15f32.to_bits() as u64;
            let found = [70u64, 0].into_iter().find_map(|flags| match native(N_CLOSEST_VEHICLE, &[xy, zw, radius, 0, flags]) {
                Some([n0, n1, ..]) if n0 | n1 != 0 => Some((n0, n1)),
                _ => None,
            });
            match found {
                Some((n0, n1)) => {
                    native(N_INTO, &[c0, c1, n0, n1, u32::MAX as u64]);
                }
                None => {
                    NO_VEHICLE_SEEN.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
    // The vehicle the character is in, else its last one (none: told in the log line of the actions).
    let (v0, v1) = match native(N_VEHICLE_OF, &[c0, c1, 1]) {
        Some([v0, v1, ..]) if v0 | v1 != 0 => (v0, v1),
        _ => {
            NO_VEHICLE_SEEN.fetch_add(1, Ordering::Relaxed);
            if vehicle != 0 {
                VEHICLE_SEEN[0].store(1 << 63 | 1, Ordering::Relaxed);
            }
            return;
        }
    };
    let wants = |a: A| vehicle & (1 << a as u32) != 0;
    if wants(A::Repair) {
        native(N_FIXED, &[v0, v1]);
        for tyre in 0..8 {
            native(N_TYRE, &[v0, v1, tyre]);
        }
    }
    if wants(A::Clean) {
        native(N_DIRT, &[v0, v1, 0f32.to_bits() as u64]);
    }
    if wants(A::Refuel) {
        native(N_PETROL, &[v0, v1, 1f32.to_bits() as u64]);
    }
    if wants(A::NoKey) {
        native(N_DOORS_LOCKED, &[v0, v1, 1]);
        native(N_IMMOBILIZER_A, &[v0, v1, 0]);
        native(N_IMMOBILIZER_B, &[v0, v1, 0]);
    }
    if wants(A::Boost) {
        native(N_FORWARD, &[v0, v1, 30f32.to_bits() as u64, 0]);
    }
    if wants(A::EnterLast) {
        // Seat -1: the driver's.
        native(N_INTO, &[c0, c1, v0, v1, u32::MAX as u64]);
    }
    if wants(A::Upright) {
        // Level, facing where it faced (rotation order 2, as the title's scripts pass it).
        let yaw = native(N_HEADING, &[v0, v1]).map_or(0, |r| r[0] & 0xFFFF_FFFF);
        native(N_ROTATION, &[v0, v1, 0, yaw, 2, 1]);
        native(N_ON_GROUND, &[v0, v1, 0, 0, 0]);
    }
    if wants(A::Spin) {
        // Round its own vertical axis, 5 rad/s (the Americas menu's spin).
        native(N_SPIN, &[v0, v1, 0, 5f32.to_bits() as u64]);
    }
    if wants(A::OpenDoors) {
        for door in 0..6 {
            native(N_DOOR_OPEN, &[v0, v1, door, 0, 0]);
        }
    }
    if wants(A::ShutDoors) {
        native(N_DOORS_SHUT, &[v0, v1, 0]);
    }
    if wants(A::Lock) {
        native(N_DOORS_LOCKED, &[v0, v1, 2]);
    }
    if wants(A::Unlock) {
        native(N_DOORS_LOCKED, &[v0, v1, 1]);
    }
    if wants(A::EngineOff) {
        native(N_ENGINE_ON, &[v0, v1, 0, 1, 1]);
    }
    if wants(A::EngineOn) {
        native(N_ENGINE_ON, &[v0, v1, 1, 1, 0]);
    }
    if wants(A::BurstTyres) {
        for tyre in 0..8 {
            native(N_TYRE_BURST, &[v0, v1, tyre, 1, 1000f32.to_bits() as u64]);
        }
    }
    if wants(A::Explode) {
        // ADD_EXPLOSION at the vehicle, as the explosion the player saw (type 0, scale 1, audible, shake 1).
        if let Some([xy, zw, ..]) = native(N_COORDS, &[v0, v1, 1]) {
            let one = 1f32.to_bits() as u64;
            native(N_EXPLOSION, &[xy, zw, 0, one, 1, 0, one]);
        }
    }
    for (a, percent) in [(A::PowerX2, 200f32), (A::PowerX5, 900.0), (A::PowerNormal, 0.0)] {
        if wants(a) {
            native(N_TOP_SPEED, &[v0, v1, percent.to_bits() as u64]);
        }
    }
    if asked & F_BULLETPROOF_TYRES != 0 {
        native(N_TYRES_CAN_BURST, &[v0, v1, !is_on(F_BULLETPROOF_TYRES) as u64]);
    }
    if asked & F_NO_VISIBLE_DAMAGE != 0 {
        native(N_VISIBLY_DAMAGED, &[v0, v1, !is_on(F_NO_VISIBLE_DAMAGE) as u64]);
    }
    if vehicle != 0 {
        // What the actions left, read back (a burst or an open door shows a pass or two later).
        let word = |r: Option<[u64; 4]>| r.map_or(0, |r| r[0] & 0xFFFF_FFFF);
        VEHICLE_SEEN[1].store(word(native(N_LOCK_STATUS, &[v0, v1])), Ordering::Relaxed);
        VEHICLE_SEEN[2].store(word(native(N_DOOR_ANGLE, &[v0, v1, 0])), Ordering::Relaxed);
        VEHICLE_SEEN[3].store(word(native(N_IS_TYRE_BURST, &[v0, v1, 0, 0])) & 0xFF, Ordering::Relaxed);
        VEHICLE_SEEN[0].store(1 << 63, Ordering::Relaxed);
    }
    if asked & F_NO_COLLISION != 0 {
        native(N_COLLISION, &[v0, v1, !is_on(F_NO_COLLISION) as u64, 1, 0]);
    }
    if asked & F_VEHICLE_INVISIBLE != 0 {
        native(N_VISIBLE, &[v0, v1, !is_on(F_VEHICLE_INVISIBLE) as u64]);
    }
    if asked & F_VEHICLE_GOD != 0 {
        native(N_INVINCIBLE, &[v0, v1, flag(F_VEHICLE_GOD)]);
    }
}

/// The character's health set to the held maximum through the title's own function (on the title's thread).
fn heal(character: usize) {
    let f = SET_HEALTH_AT.load(Ordering::Relaxed);
    let max = f32::from_bits(HEALTH_MAX.load(Ordering::Relaxed));
    if f == 0 || character == 0 || !(max > 0.0 && max.is_finite()) {
        return;
    }
    // SAFETY: the title's set-health (character, value, flag; Windows x64 convention), checked against this build,
    // called on its thread as its own code calls it.
    let set = unsafe { std::mem::transmute::<usize, extern "C" fn(usize, f32, u32)>(f) };
    set(character, max, 1);
    HEALS.fetch_add(1, Ordering::Relaxed);
}

/// `LARP_MOD_GOD_DEATH=1`: GOD MODE also answers no to the title's death decision for the player (an experiment:
/// the character then lies in its dying task for good).
fn death_guard_asked() -> bool {
    static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| std::env::var_os("LARP_MOD_GOD_DEATH").is_some_and(|v| v == "1"))
}

/// Notes a read of the watched address: the instruction (by RIP), how often, and the image addresses on the stack the
/// first time (by the system's copy, nothing allocated).
fn note_read(rip: usize, rsp: usize) {
    for i in 0..READS {
        let seen = READ_RIP[i].load(Ordering::Relaxed);
        let fresh = seen == 0 && READ_RIP[i].compare_exchange(0, rip, Ordering::Relaxed, Ordering::Relaxed).is_ok();
        if !fresh && READ_RIP[i].load(Ordering::Relaxed) != rip {
            continue;
        }
        READ_HITS[i].fetch_add(1, Ordering::Relaxed);
        if fresh {
            let (lo, hi) = (IMAGE.0.load(Ordering::Relaxed), IMAGE.1.load(Ordering::Relaxed));
            let mut words = [0u8; 8 * 128];
            if lo != 0 && read(rsp, &mut words) {
                let mut d = 0;
                for k in 0..128 {
                    let w = usize::from_le_bytes(words[8 * k..8 * k + 8].try_into().unwrap_or_default());
                    if (lo..hi).contains(&w) && d < DEPTH {
                        READ_STACK[i][d].store(w, Ordering::Relaxed);
                        d += 1;
                    }
                }
            }
        }
        return;
    }
}

/// Whether `character` is the player's (the title's own pointer to it).
fn is_player(character: usize) -> bool {
    let at = PLAYER_PED_AT.load(Ordering::Relaxed);
    // SAFETY: a pointer of the title's image, always mapped.
    character != 0 && at != 0 && unsafe { std::ptr::read_volatile(at as *const usize) } == character
}

/// The cheat function waiting, if any, called here: on the title's thread, at the start of its cheat processing.
fn run_pending_cheat() {
    let f = PENDING_CHEAT.swap(0, Ordering::Relaxed);
    let argument = PENDING_ARG.swap(0, Ordering::Relaxed);
    if f != 0 && argument != 0 {
        // SAFETY: the title's vehicle function (a model's hash, Windows x64 convention), checked against this
        // build; called where the title would run a vehicle cheat, its model loaded.
        let spawn: extern "C" fn(u64) = unsafe { std::mem::transmute::<usize, extern "C" fn(u64)>(f) };
        spawn(argument as u64);
        CHEATS_RUN.fetch_add(1, Ordering::Relaxed);
    } else if f != 0 {
        // SAFETY: a function of the title's cheat table (no argument, Windows x64 convention), checked against
        // this build; called where the title would run it.
        let cheat: extern "C" fn() = unsafe { std::mem::transmute::<usize, extern "C" fn()>(f) };
        cheat();
        CHEATS_RUN.fetch_add(1, Ordering::Relaxed);
    }
}

/// The vehicles of the running game's catalogue, read from its memory as its model lookup reads it (each read
/// by the system's copy: a page that is not there fails the read, not us).
fn read_catalogue(image: usize) -> Catalogue {
    let began = Instant::now();
    let mut out = Catalogue::new();
    let u32_at = |at: usize| {
        let mut b = [0u8; 4];
        read(at, &mut b).then(|| u32::from_le_bytes(b))
    };
    let u64_at = |at: usize| {
        let mut b = [0u8; 8];
        read(at, &mut b).then(|| u64::from_le_bytes(b))
    };
    let base = image + CATALOGUE_RVA;
    let buckets = u32_at(base + 4).unwrap_or(0).min(100_000) as usize;
    let infos = u64_at(image + INFOS_RVA).unwrap_or(0) as usize;
    let stride = u32_at(image + INFOS_STRIDE_RVA).unwrap_or(0) as usize;
    let vehicle = (image + VEHICLE_INFO_RVA) as u64;
    let mut models = 0usize;
    if infos != 0 && stride != 0 {
        for i in 0..buckets {
            let bucket = base + i * 0x58;
            let count = u32_at(bucket + 0x0C).unwrap_or(0) as usize;
            if count == 0 || count > 100_000 {
                continue;
            }
            let (Some(hashes), Some(indices)) = (u64_at(bucket + 0x10), u64_at(bucket + 0x20)) else { continue };
            let mut hb = vec![0u8; count * 8];
            let mut ib = vec![0u8; count * 4];
            if !read(hashes as usize, &mut hb) || !read(indices as usize, &mut ib) {
                continue;
            }
            for k in 0..count {
                models += 1;
                let index = u32::from_le_bytes([ib[4 * k], ib[4 * k + 1], ib[4 * k + 2], ib[4 * k + 3]]) & NO_MODEL;
                if index == NO_MODEL {
                    continue;
                }
                let Some(info) = u64_at(infos + index as usize * stride).filter(|&i| i != 0) else { continue };
                if u64_at(info as usize) != Some(vehicle) {
                    continue;
                }
                let (Some(family), Some(name_hash)) = (u32_at(info as usize + FAMILY_AT), u32_at(info as usize + NAME_HASH_AT)) else {
                    continue;
                };
                let model = u64::from_le_bytes(hb[8 * k..8 * k + 8].try_into().unwrap_or_default());
                out.push(CatalogueVehicle { model, family, name_hash });
            }
        }
    }
    tracing::info!(models, vehicles = out.len(), ms = began.elapsed().as_millis() as u64, "mod menu: the running game's vehicle catalogue");
    out
}

/// The title's one-at-a-time hash of a text, lower case (as its own string hash, RVA 0x4FC21D0).
fn joaat(text: &str) -> u32 {
    let mut h: u32 = 0;
    for c in text.bytes().map(|c| c.to_ascii_lowercase()) {
        h = h.wrapping_add(u32::from(c));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// A NUL-ended text of the game's at `at` (at most `max` bytes, UTF-8 as the game writes it).
fn text_at(at: usize, max: usize) -> Option<String> {
    let mut b = vec![0u8; max];
    let got = read_some(at, &mut b);
    let end = b[..got].iter().position(|&c| c == 0)?;
    (end > 0).then(|| String::from_utf8_lossy(&b[..end]).into_owned())
}

/// From the title's memory, in one pass: its model records (internal name hash to the name) and its texts kept with
/// an index before their array (key to text).
fn read_names(image: usize) -> (HashMap<u32, String>, HashMap<u32, String>) {
    const CHUNK: usize = 1 << 20;
    let began = Instant::now();
    let (record, text) = ((image + RECORD_VTABLE_RVA) as u64, (image + TEXT_VTABLE_RVA) as u64);
    let mut records = Vec::new();
    let mut objects = Vec::new();
    let mut words = vec![0u64; CHUNK / 8];
    let mut at = SEARCH.0;
    while at < SEARCH.1 {
        // SAFETY: plain data the query fills in.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query on an address of our own process.
        if unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let end = (info.BaseAddress as usize).saturating_add(info.RegionSize).min(SEARCH.1);
        if info.State == MEM_COMMIT && readable(info.Protect) {
            let mut p = at.max(info.BaseAddress as usize);
            while p < end {
                let n = CHUNK.min(end - p);
                // SAFETY: the buffer holds `n` bytes.
                let bytes = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), n) };
                let got = read_some(p, bytes) / 8;
                for (i, &w) in words[..got].iter().enumerate() {
                    if w == record {
                        records.push(p + i * 8);
                    } else if w == text {
                        objects.push(p + i * 8);
                    }
                }
                p += n;
            }
        }
        at = end.max(at + 0x1000);
    }
    let mut names = HashMap::new();
    for r in records {
        let mut b = [0u8; 8];
        if read(r + 8, &mut b)
            && let Some(name) = text_at(usize::from_le_bytes(b), 64)
        {
            names.insert(joaat(&name), name);
        }
    }
    // The text objects lie in arrays, 16 bytes apart; an array's index of {key, object} pairs lies before it.
    objects.sort_unstable();
    let mut texts = HashMap::new();
    let mut runs = Vec::new();
    let mut i = 0;
    while i < objects.len() {
        let mut j = i;
        while j + 1 < objects.len() && objects[j + 1] == objects[j] + 16 {
            j += 1;
        }
        if j - i + 1 >= 16 {
            runs.push((objects[i], objects[j] + 16));
        }
        i = j + 1;
    }
    for &(start, end) in &runs {
        const BACK: usize = 0x20000;
        let from = start.saturating_sub(BACK).max(SEARCH.0);
        let mut b = vec![0u8; start - from];
        let got = read_some(from, &mut b) & !7;
        for o in (8..got).step_by(8) {
            let v = usize::from_le_bytes(b[o..o + 8].try_into().unwrap_or_default());
            if v < start || v >= end || (v - start) % 16 != 0 {
                continue;
            }
            let key = u32::from_le_bytes(b[o - 8..o - 4].try_into().unwrap_or_default());
            let mut t = [0u8; 8];
            if key != 0
                && read(v + 8, &mut t)
                && let Some(s) = text_at(usize::from_le_bytes(t), 200)
            {
                texts.insert(key, s);
            }
        }
    }
    tracing::info!(names = names.len(), texts = texts.len(), runs = runs.len(), ms = began.elapsed().as_millis() as u64, "mod menu: the game's vehicle names and texts");
    (names, texts)
}

/// The running game's vehicles, named and sorted for the menu (trailers, trains and wrecks left out).
/// The character models of the running game's catalogue (infos of [`PED_INFO_RVA`]), named by the model records.
fn name_peds(image: usize) -> Vec<larp_modmenu::peds::Ped> {
    let began = Instant::now();
    let u32_at = |at: usize| {
        let mut b = [0u8; 4];
        read(at, &mut b).then(|| u32::from_le_bytes(b))
    };
    let u64_at = |at: usize| {
        let mut b = [0u8; 8];
        read(at, &mut b).then(|| u64::from_le_bytes(b))
    };
    let base = image + CATALOGUE_RVA;
    let buckets = u32_at(base + 4).unwrap_or(0).min(100_000) as usize;
    let infos = u64_at(image + INFOS_RVA).unwrap_or(0) as usize;
    let stride = u32_at(image + INFOS_STRIDE_RVA).unwrap_or(0) as usize;
    let ped = (image + PED_INFO_RVA) as u64;
    let mut found: Vec<(u64, u32)> = Vec::new();
    if infos != 0 && stride != 0 {
        for i in 0..buckets {
            let bucket = base + i * 0x58;
            let count = u32_at(bucket + 0x0C).unwrap_or(0) as usize;
            if count == 0 || count > 100_000 {
                continue;
            }
            let (Some(hashes), Some(indices)) = (u64_at(bucket + 0x10), u64_at(bucket + 0x20)) else { continue };
            let mut hb = vec![0u8; count * 8];
            let mut ib = vec![0u8; count * 4];
            if !read(hashes as usize, &mut hb) || !read(indices as usize, &mut ib) {
                continue;
            }
            for k in 0..count {
                let index = u32::from_le_bytes([ib[4 * k], ib[4 * k + 1], ib[4 * k + 2], ib[4 * k + 3]]) & NO_MODEL;
                if index == NO_MODEL {
                    continue;
                }
                let Some(info) = u64_at(infos + index as usize * stride).filter(|&i| i != 0) else { continue };
                if u64_at(info as usize) != Some(ped) {
                    continue;
                }
                let model = u64::from_le_bytes(hb[8 * k..8 * k + 8].try_into().unwrap_or_default());
                found.push((model, u32_at(info as usize + NAME_HASH_AT).unwrap_or(0)));
            }
        }
    }
    let (names, _) = read_names(image);
    let out: Vec<larp_modmenu::peds::Ped> = found
        .iter()
        .map(|&(model, h)| larp_modmenu::peds::Ped { model, name: names.get(&h).cloned().unwrap_or_else(|| format!("MODEL {:08X}", model >> 32)) })
        .collect();
    let sample: Vec<&str> = out.iter().take(12).map(|p| p.name.as_str()).collect();
    tracing::info!(peds = out.len(), named = out.iter().filter(|p| !p.name.starts_with("MODEL ")).count(), ms = began.elapsed().as_millis() as u64, sample = ?sample, "mod menu: the running game's character models");
    out
}

/// The player's character model changed to `model` (on the title's thread, its model loaded): SET_PLAYER_MODEL,
/// player 0 (the story's only player), which queues the change for the title.
extern "C" fn bodyguard_loaded(model: u64) {
    // At the cheat processing (the title's main thread, no script running). By default the character is made here: made
    // at a script's pass, CREATE_PED tied it to whatever script had called PLAYER_PED_ID (RVA 0x4F61F30), and the title
    // crashed the same frame in its main thread's walk of that block (RVA 0x558F1EA; the player's sessions
    // 2026-11-30_20-22-19 and 2026-12-01_05-50-10, then 2026-12-01_05-57-14_auto). `guardplace script` for the old way.
    // Not made here: CREATE_PED read a null script at the cheat processing (RVA 0x4BEC3BF, the player's session
    // 2026-12-01_06-22-04_auto).
    SWAP_NEXT.store(false, Ordering::Relaxed);
    NATIVE_BODYGUARD.store(model, Ordering::Relaxed);
}

extern "C" fn player_model_now(model: u64) {
    // At the cheat processing, its model loaded: made at the next script pass as a bodyguard is, then the player's
    // character changed to it ([`player_swap`]). SET_PLAYER_MODEL only queued into a list nothing reads (session
    // 2026-11-30_14-24-20_auto).
    SWAP_NEXT.store(true, Ordering::Relaxed);
    NATIVE_BODYGUARD.store(model, Ordering::Relaxed);
}

fn name_vehicles(image: usize) -> Vec<larp_modmenu::Vehicle> {
    let catalogue = read_catalogue(image);
    let (names, texts) = read_names(image);
    compose(&catalogue, &names, &texts)
}

fn compose(catalogue: &[CatalogueVehicle], names: &HashMap<u32, String>, texts: &HashMap<u32, String>) -> Vec<larp_modmenu::Vehicle> {
    let mut out = Vec::new();
    let (mut shown, mut described) = (0, 0);
    for v in catalogue {
        let internal = names.get(&v.name_hash).cloned().unwrap_or_default();
        let label = format!("VEHICLESPEC_{}_BASE_SPEC_ITEM", internal.to_ascii_uppercase());
        let display = (!internal.is_empty()).then(|| texts.get(&joaat(&label))).flatten();
        let description = (!internal.is_empty()).then(|| texts.get(&joaat(&format!("{label}_DESC")))).flatten();
        shown += usize::from(display.is_some());
        described += usize::from(description.is_some());
        let shown_name = display.map_or("", |d| d.as_str());
        let Some(category) = larp_modmenu::catalogue::classify(v.family, description.map_or("", |d| d.as_str()), shown_name, &internal) else {
            continue;
        };
        let name = match display {
            Some(d) => d.clone(),
            None if !internal.is_empty() => internal.to_ascii_uppercase(),
            None => format!("MODEL {:08X}", v.model >> 32),
        };
        out.push(larp_modmenu::Vehicle { category, name, model: v.model });
    }
    tracing::info!(catalogue = catalogue.len(), named = shown, described, listed = out.len(), "mod menu: vehicles for the menu");
    out
}

/// Cheat `n`'s function as the title's table holds it (a relocated pointer).
fn table_entry(image: usize, n: u8) -> Option<usize> {
    let mut b = [0u8; 8];
    read(image + CHEAT_TABLE_RVA + 8 * n as usize, &mut b).then(|| u64::from_le_bytes(b) as usize)
}

/// Notes the functions that led to a lowering write: the writing function's return address, then the next
/// words of the stack that point into the title's image (return addresses, mostly). Reads by the system's
/// copy (no fault if the stack ends), nothing allocated.
fn note_callers(rsp: usize, value: f32) {
    let (lo, hi) = (IMAGE.0.load(Ordering::Relaxed), IMAGE.1.load(Ordering::Relaxed));
    let mut words = [0u8; 8 * 96];
    if lo == 0 || !read(rsp + RETURN_AT, &mut words) {
        return;
    }
    let word = |i: usize| usize::from_le_bytes(words[8 * i..8 * i + 8].try_into().unwrap_or_default());
    let caller = word(0);
    if !(lo..hi).contains(&caller) {
        return;
    }
    for i in 0..CALLERS {
        let seen = CALLER[i].load(Ordering::Relaxed);
        let fresh = seen == 0 && CALLER[i].compare_exchange(0, caller, Ordering::Relaxed, Ordering::Relaxed).is_ok();
        if !fresh && CALLER[i].load(Ordering::Relaxed) != caller {
            continue;
        }
        let hits = CALLER_HITS[i].fetch_add(1, Ordering::Relaxed);
        if hits == 0 || value < f32::from_bits(CALLER_LOWEST[i].load(Ordering::Relaxed)) {
            CALLER_LOWEST[i].store(value.to_bits(), Ordering::Relaxed);
        }
        if fresh {
            let mut d = 0;
            for w in (1..96).map(word).filter(|w| (lo..hi).contains(w)) {
                if d == DEPTH {
                    break;
                }
                CALLER_STACK[i][d].store(w, Ordering::Relaxed);
                d += 1;
            }
        }
        return;
    }
}

/// `xmm8` and `xmm0` of the interrupted thread to `value` (their low float), if the context carries them.
fn set_copies(context: &mut CONTEXT, value: f32) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::CONTEXT_FLOATING_POINT_AMD64;
    if context.ContextFlags & CONTEXT_FLOATING_POINT_AMD64 != CONTEXT_FLOATING_POINT_AMD64 {
        return false;
    }
    let low = |was: u64| (was & !0xFFFF_FFFF) | u64::from(value.to_bits());
    // SAFETY: the vector registers' view of the context's floating point area, which it carries.
    unsafe {
        let x = &mut context.Anonymous.Anonymous;
        x.Xmm8.Low = low(x.Xmm8.Low);
        x.Xmm0.Low = low(x.Xmm0.Low);
    }
    true
}

/// The slots (bit `i` for slot `i`) a single step is for: those of B0 and B1; both when the status says
/// nothing (the context without its debug registers); none when it is another slot's or a single step (BS).
fn our_slots(dr6: u64) -> u8 {
    if dr6 & 0b11 != 0 {
        (dr6 & 0b11) as u8
    } else if dr6 & 0x400C == 0 {
        0b11
    } else {
        0
    }
}

/// Whether the guard puts `max` back over `now`.
fn undo(now: f32, max: f32) -> bool {
    max.is_finite() && max > 0.0 && !(now >= max)
}

/// Notes a write of a health by the instruction before `rip`.
fn note(rip: usize, before: u32, after: u32) {
    for i in 0..SITES {
        let seen = SITE_RIP[i].load(Ordering::Relaxed);
        let mine = seen == rip
            || (seen == 0
                && match SITE_RIP[i].compare_exchange(0, rip, Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => true,
                    Err(other) => other == rip,
                });
        if mine {
            SITE_HITS[i].fetch_add(1, Ordering::Relaxed);
            if f32::from_bits(after) < f32::from_bits(before) {
                SITE_LOWER[i].fetch_add(1, Ordering::Relaxed);
            }
            SITE_BEFORE[i].store(before, Ordering::Relaxed);
            SITE_AFTER[i].store(after, Ordering::Relaxed);
            return;
        }
    }
    SITES_FULL.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_wild_camera_spell_is_measured_and_ends_after_a_calm() {
        let mut s = super::CamSpell::default();
        // Calm: 3 m off, still.
        assert!(super::cam_spell_step(&mut s, 1000, 0.0, 3.0, 10.0).is_none());
        // A spin: 90° in 33 ms passes (about 2700°/s), the body rising.
        let mut h = 0.0f32;
        for k in 1..=6u64 {
            h += std::f32::consts::FRAC_PI_2;
            assert!(super::cam_spell_step(&mut s, 1000 + 33 * k, h, 4.0, 10.0 + 0.2 * k as f32).is_none());
        }
        // Calm again: nothing for 400 ms, then the spell comes out once.
        let mut out = None;
        for k in 1..=20u64 {
            if let Some(sp) = super::cam_spell_step(&mut s, 1198 + 33 * k, h, 3.0, 11.2) {
                assert!(out.is_none());
                out = Some(sp);
            }
        }
        let sp = out.expect("the spell ends");
        assert_eq!(sp.passes, 6);
        assert!(sp.max_turn > 2000.0, "{}", sp.max_turn);
        assert!((sp.max_rise - 1.0).abs() < 0.01, "{}", sp.max_rise);
        // Far without turning is wild too.
        assert!(super::cam_spell_step(&mut s, 3000, h, 12.0, 11.0).is_none());
        assert_ne!(s.since, 0);
    }
    #[test]
    fn the_skeleton_heading_is_smoothed_not_lagged() {
        use super::smooth_heading;
        // First measure, old or snapped: as it is.
        assert_eq!(smooth_heading(None, 30.0, 1000), 30.0);
        assert_eq!(smooth_heading(Some((0.0, 0)), 30.0, 1000), 30.0);
        assert_eq!(smooth_heading(Some((0.0, 1000)), 120.0, 1033), 120.0);
        // A stride's swing of 10 degrees, once a second at 30 passes a second: little more than half of it shows.
        let mut h = 0.0;
        let mut most = 0.0f32;
        for i in 1..120u64 {
            let swing = 10.0 * (i as f32 / 30.0 * std::f32::consts::TAU).sin();
            h = smooth_heading(Some((h, (i - 1) * 33)), swing, i * 33);
            if i > 30 {
                most = most.max(h.abs());
            }
        }
        assert!(most < 6.0, "{most}");
        // A real turn of 60 degrees is followed: within 3 degrees after 1 s.
        let mut h = 0.0;
        for i in 1..=30u64 {
            h = smooth_heading(Some((h, (i - 1) * 33)), 60.0, i * 33);
        }
        assert!((h - 60.0).abs() < 3.0, "{h}");
        // Across the wrap: from 170 to -170 goes through 180, not through 0.
        let h = smooth_heading(Some((170.0, 0)), -170.0, 33);
        assert!(h > 170.0 || h < -170.0, "{h}");
    }

    use super::*;

    /// The guard's state is the process's: its tests one at a time.
    pub(crate) static GUARD_TESTS: Mutex<()> = Mutex::new(());

    /// A skeleton standing at `at` facing `heading` (degrees, GET_ENTITY_HEADING's way): pelvis, upper arms, thighs.
    fn standing(at: [f32; 3], heading: f32) -> Vec<[f32; 3]> {
        let a = heading.to_radians();
        let right = [a.cos(), a.sin()];
        let side = |k: f32, up: f32| [at[0] + right[0] * k, at[1] + right[1] * k, at[2] + up];
        let mut s = vec![at; 16];
        (s[4], s[7], s[10], s[14]) = (side(0.19, 0.42), side(-0.19, 0.42), side(0.1, -0.1), side(-0.1, -0.1));
        s
    }

    #[test]
    fn the_teleport_strokes_come_down_then_go_back_up() {
        assert_eq!(blink(0, 150), 0.0);
        assert!(blink(100, 150) > 0.3 && blink(100, 150) < 1.0);
        assert_eq!(blink(150, 150), 1.0, "all down when the player is moved");
        assert!(blink(300, 150) > 0.0 && blink(300, 150) < 1.0);
        assert_eq!(blink(600, 150), 0.0);
    }

    #[test]
    fn the_barrier_shows_while_kept_and_lights_on_a_blow() {
        let mut b = Barrier { at: [1.0, 2.0, 3.0], seen: 0, since: 1_000, hit: 0, from: [0.0, 1.0, 0.0] };
        assert!(barrier_orb(&b, 1_100).is_none(), "never kept: none");
        b.seen = 5_000;
        let o = barrier_orb(&b, 5_100).unwrap();
        assert_eq!(o[8], larp_modmenu::scene::ORB_BARRIER);
        assert!((o[3] - BARRIER_RADIUS).abs() < 1e-5 && (o[7] - 0.3).abs() < 1e-5 && o[11] == 0.0, "the faint aura");
        b.hit = 5_000;
        let o = barrier_orb(&b, 5_100).unwrap();
        assert!(o[7] > 1.0 && o[11] > 0.8 && o[13] == 1.0, "lit, the ring from the blow's side");
        assert!(barrier_orb(&b, 5_400).is_none(), "not kept for 400 ms: gone");
    }

    #[test]
    fn a_skeleton_is_turned_to_the_heading_asked() {
        for heading in [0.0f32, 3.0, -49.6, 90.0, 175.0] {
            let s = standing([10.0, -4.0, 2.0], heading);
            let seen = skeleton_heading(&s).unwrap();
            assert!(((seen - heading + 540.0).rem_euclid(360.0) - 180.0).abs() < 0.01, "{heading} seen {seen}");
        }
        // Seen facing 44 degrees (gojo-test43), turned to the view's -49.6: it faces it, its pelvis kept.
        let mut s = standing([10.0, -4.0, 2.0], 44.0);
        turn_skeleton(&mut s, 44.0, -49.6);
        let seen = skeleton_heading(&s).unwrap();
        assert!((seen + 49.6).abs() < 0.01, "seen {seen}");
        assert_eq!(s[0], [10.0, -4.0, 2.0]);
        // Shoulders on a line seen from above: unknown.
        assert_eq!(skeleton_heading(&vec![[0.0; 3]; 16]), None);
    }

    #[test]
    fn the_fighting_style_kicks_first_then_punches_in_a_flurry() {
        // Four kicks of five blows, the flurry in the middle, the axe kick last (it throws).
        let kicks = COMBO.iter().filter(|b| **b != Blow::Flurry).count();
        assert_eq!((COMBO.len(), kicks, COMBO[0], COMBO[COMBO.len() - 1]), (5, 4, Blow::Roundhouse, Blow::Axe));
        for blow in COMBO {
            let len = blow.length();
            assert!(blow.impacts().iter().all(|&i| i > 0 && i < len), "{blow:?} strikes within itself");
            // Nothing at its start nor at its end: blended in and out.
            let weights = |age: u64| {
                let (legs, hands) = blow.pose(age);
                legs.iter().flatten().map(|l| l.1).chain(hands.iter().flatten().map(|h| h.1)).fold(0.0f32, f32::max)
            };
            assert_eq!(weights(0), 0.0, "{blow:?}");
            assert_eq!(weights(len), 0.0, "{blow:?}");
            let (legs, _) = blow.pose(blow.impacts()[0]);
            if blow == Blow::Flurry {
                assert!(legs.iter().all(Option::is_none), "the flurry leaves the legs to the title");
            } else {
                // At the impact, a foot out well ahead of the pelvis; for the spinning kicks, out to the side, the
                // body turned side on (a turn and a quarter: that side faces the target).
                let foot = legs.iter().flatten().next().expect("a kick moves a leg").0;
                let turn = blow.spin(blow.impacts()[0]);
                if turn != 0.0 {
                    assert!(foot.at[1].abs() > 0.8 && foot.at[1].signum() == turn.signum(), "{blow:?}: {:?}", foot.at);
                    assert!((turn.abs() - 450.0).abs() < 1.0, "{blow:?}: {turn}");
                    assert!(blow.spin(blow.length()).rem_euclid(360.0) < 1.0, "{blow:?} faces it again");
                } else {
                    assert!(foot.at[0] > 0.55, "{blow:?}: {:?}", foot.at);
                }
            }
        }
        // The flurry: six punches, right then left by turns, each fist out at its own impact.
        let impacts = Blow::Flurry.impacts();
        assert_eq!(impacts.len(), 6);
        for (k, &at) in impacts.iter().enumerate() {
            let (_, hands) = Blow::Flurry.pose(at);
            let side = k % 2;
            let (out, back) = (hands[side].unwrap().0.at[0], hands[1 - side].unwrap().0.at[0]);
            assert!(out > 0.6 && back < out - 0.15, "punch {k}: {out} against {back}");
        }
        // The spinning kicks turn, slow then fast, the others not at all; the take-down's kick the same way.
        assert_eq!((Blow::SpinHook.spin(0), Blow::Snap.spin(200), Blow::Snap.lean(200)), (0.0, 0.0, 0.0));
        assert!(Blow::Roundhouse.spin(240) < 0.3 * 450.0 && Blow::Roundhouse.lean(480) > 30.0);
        assert!((larp_modmenu::moves::spin_turn(TAKEDOWN_KICK) - 450.0).abs() < 1.0 && (larp_modmenu::moves::spin_turn(TAKEDOWN_KICK + 600) - 360.0).abs() < 1.0);
    }

    #[test]
    fn gojo_times_from_the_players_file() {
        // None given: ours.
        let ours = parse_gojo_times("");
        assert_eq!((ours.blue, ours.red, ours.purple, ours.ao, ours.aka, ours.fusion), (BLUE_MS, RED_CHARGE_MS, PURPLE_CHARGE_MS, 100, 100, 900));
        // The player's Hollow Purple (04/12): its marks as given.
        let anime = parse_gojo_times("bleu=4700\nrouge=2800\nviolet=15000\nviolet_bleu=1500\nviolet_rouge=4500\nviolet_fusion=7500\n");
        assert_eq!((anime.blue, anime.red, anime.purple, anime.ao, anime.aka, anime.fusion), (4700, 2800, 15000, 1500, 4500, 7500));
        // BLEU and BLEU MAX swapped their sounds (04/12 evening): BLEU's crush is in bleu-max.wav, near its end.
        assert_eq!((ours.blue_max, anime.blue_max), (BLUE_LONG_MS, BLUE_LONG_MS));
        assert_eq!(parse_gojo_times("bleu_max=99999").blue_max, 20_000);
        assert_eq!((GOJO_SOUNDS[1], GOJO_SOUNDS[5]), ("bleu-max", "bleu"));
        // Only the launch: the marks follow it as ours do; out of bounds or out of order: kept within.
        let long = parse_gojo_times("violet=4800");
        assert_eq!((long.ao, long.aka, long.fusion), (200, 200, 1800));
        let odd = parse_gojo_times("violet=99999\nviolet_fusion=30000\nviolet_bleu=40000\nrouge=x");
        assert_eq!((odd.purple, odd.fusion, odd.ao, odd.red), (25_000, 24_700, 24_700, RED_CHARGE_MS));
        // ROUGE after its shot (06/12, aka1.wav: the shot at 0.38 s, the sound over at 1.3 s); none given: ours.
        assert_eq!(ours.red_after, RED_MS);
        let aka1 = parse_gojo_times("rouge=380
rouge_fin=1300");
        assert_eq!((aka1.red, aka1.red_after), (380, 920));
        assert_eq!(parse_gojo_times("rouge=380
rouge_fin=400").red_after, 600);
    }

    #[test]
    fn debug_registers_slots_zero_and_one_only() {
        // Slot 2 of someone else's (L2 and its R/W2, LEN2) stays as it was.
        let other = (1 << 4) | (0b1111 << 24);
        let ([dr0, dr1], dr7) = watch_registers([0, 0], other, [0x1234_5670, 0x1234_5680]);
        assert_eq!((dr0, dr1), (0x1234_5670, 0x1234_5680));
        assert_eq!(dr7, other | slot_write4(0) | slot_write4(1));
        assert_eq!(dr7 & 0b1111, 0b0101, "local enables of slots 0 and 1");
        assert_eq!((dr7 >> 16) & 0xFF, 0b1101_1101, "on writes of 4 bytes, both slots");
        assert_eq!(watch_registers([dr0, dr1], dr7, NONE), ([0, 0], other));
        // One slot only; off where it was not ours to begin with: DR0 left alone.
        assert_eq!(watch_registers([0x99, 0], other, [0, 0x40]).0, [0x99, 0x40]);
    }

    #[test]
    fn execution_breakpoint_registers() {
        let health = slot_write4(0) | slot_write4(1);
        let (dr2, dr7) = exec_registers(0, health, 0x1_4000_1000);
        assert_eq!(dr2, 0x1_4000_1000);
        assert_eq!(dr7, health | 1 << 4, "L2 on, R/W2 and LEN2 0 (execution)");
        assert_eq!(exec_registers(dr2, dr7, 0), (0, health));
    }

    #[test]
    fn execution_breakpoint_slot_three() {
        let (dr3, dr7) = exec_registers_slot(0, 1 << 4, 0x1_4000_2000, 3);
        assert_eq!((dr3, dr7), (0x1_4000_2000, 1 << 4 | 1 << 6), "L3 on, slot 2 kept");
        assert_eq!(exec_registers_slot(dr3, dr7, 0, 3), (0, 1 << 4));
    }

    static DECIDED: AtomicU32 = AtomicU32::new(0);
    static FAKE_PLAYER: AtomicUsize = AtomicUsize::new(0x7_1234_5000);

    #[inline(never)]
    extern "C" fn decide(_character: usize, _flags: u8) -> u8 {
        DECIDED.fetch_add(1, Ordering::SeqCst);
        1
    }

    /// GOD MODE's death guard: the decision answers no for the player's character without running, yes (its own
    /// code) for another; GOD MODE off, the player's too.
    #[test]
    fn death_decision_answers_no_for_the_player() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let target = std::hint::black_box(decide as extern "C" fn(usize, u8) -> u8);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (named, name) = std::sync::mpsc::channel::<u32>();
        let (asked, answers) = std::sync::mpsc::channel::<u8>();
        let (next, ready) = std::sync::mpsc::channel::<()>();
        let player = FAKE_PLAYER.load(Ordering::Relaxed);
        let worker = std::thread::spawn(move || {
            // SAFETY: the thread's id, for the breakpoint.
            named.send(unsafe { GetCurrentThreadId() }).unwrap();
            wait.recv().unwrap();
            asked.send(target(player, 0)).unwrap();
            ready.recv().unwrap();
            asked.send(target(0x9_9999_0000, 0)).unwrap();
            ready.recv().unwrap();
            asked.send(target(player, 0)).unwrap();
        });
        let id = name.recv().unwrap();
        install();
        PLAYER_PED_AT.store(FAKE_PLAYER.as_ptr() as usize, Ordering::Relaxed);
        DEATH_AT.store(target as usize, Ordering::Relaxed);
        GOD_ON.store(true, Ordering::Relaxed);
        ARMED_EVER.store(true, Ordering::Relaxed);
        let stopped = DEATHS_STOPPED.load(Ordering::Relaxed);
        assert!(set_exec_slot(id, 3, target as usize));
        go.send(()).unwrap();
        assert_eq!(answers.recv().unwrap(), 0, "the player's death answered no");
        assert_eq!(DECIDED.load(Ordering::SeqCst), 0, "without running the decision");
        next.send(()).unwrap();
        assert_eq!(answers.recv().unwrap(), 1, "another character's: the title's code");
        assert_eq!(DECIDED.load(Ordering::SeqCst), 1);
        GOD_ON.store(false, Ordering::Relaxed);
        next.send(()).unwrap();
        assert_eq!(answers.recv().unwrap(), 1, "GOD MODE off: the title's code for the player too");
        worker.join().unwrap();
        assert_eq!(DEATHS_STOPPED.load(Ordering::Relaxed), stopped + 1);
        DEATH_AT.store(0, Ordering::Relaxed);
        PLAYER_PED_AT.store(0, Ordering::Relaxed);
    }

    static HEALED: std::sync::Mutex<Option<(usize, f32, u32)>> = std::sync::Mutex::new(None);

    extern "C" fn fake_set_health(character: usize, value: f32, flag: u32) {
        *HEALED.lock().unwrap() = Some((character, value, flag));
    }

    /// A top-up: the title's set-health called with the player's character and the held maximum at the next pass;
    /// none with GOD MODE off or no maximum known.
    #[test]
    fn top_up_through_the_titles_set_health() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        SET_HEALTH_AT.store(fake_set_health as *const () as usize, Ordering::Relaxed);
        PLAYER_PED_AT.store(FAKE_PLAYER.as_ptr() as usize, Ordering::Relaxed);
        HEALTH_MAX.store(130.0f32.to_bits(), Ordering::Relaxed);
        GOD_ON.store(true, Ordering::Relaxed);
        HEAL_PENDING.store(true, Ordering::Relaxed);
        on_cheat_pass();
        assert_eq!(*HEALED.lock().unwrap(), Some((FAKE_PLAYER.load(Ordering::Relaxed), 130.0, 1)));
        assert!(!HEAL_PENDING.load(Ordering::Relaxed));
        *HEALED.lock().unwrap() = None;
        on_cheat_pass();
        assert_eq!(*HEALED.lock().unwrap(), None, "once per blow");
        GOD_ON.store(false, Ordering::Relaxed);
        HEAL_PENDING.store(true, Ordering::Relaxed);
        on_cheat_pass();
        assert_eq!(*HEALED.lock().unwrap(), None, "GOD MODE off");
        HEALTH_MAX.store(0, Ordering::Relaxed);
        heal(FAKE_PLAYER.load(Ordering::Relaxed));
        assert_eq!(*HEALED.lock().unwrap(), None, "no maximum known");
        SET_HEALTH_AT.store(0, Ordering::Relaxed);
        PLAYER_PED_AT.store(0, Ordering::Relaxed);
    }

    /// A pass that trapped in a script's call runs no top-up and no vehicle step (the title asserted on a model asked
    /// for there); the same pass at the cheat processing does.
    #[test]
    fn script_pass_runs_no_vehicle_nor_top_up() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        SET_HEALTH_AT.store(fake_set_health as *const () as usize, Ordering::Relaxed);
        PLAYER_PED_AT.store(FAKE_PLAYER.as_ptr() as usize, Ordering::Relaxed);
        HEALTH_MAX.store(130.0f32.to_bits(), Ordering::Relaxed);
        GOD_ON.store(true, Ordering::Relaxed);
        HEAL_PENDING.store(true, Ordering::Relaxed);
        *HEALED.lock().unwrap() = None;
        IN_SCRIPT.store(true, Ordering::Relaxed);
        on_cheat_pass();
        assert_eq!(*HEALED.lock().unwrap(), None, "in a script: left for the cheat processing");
        assert!(HEAL_PENDING.load(Ordering::Relaxed), "still waiting");
        IN_SCRIPT.store(false, Ordering::Relaxed);
        on_cheat_pass();
        assert_eq!(*HEALED.lock().unwrap(), Some((FAKE_PLAYER.load(Ordering::Relaxed), 130.0, 1)));
        *HEALED.lock().unwrap() = None;
        GOD_ON.store(false, Ordering::Relaxed);
        HEALTH_MAX.store(0, Ordering::Relaxed);
        SET_HEALTH_AT.store(0, Ordering::Relaxed);
        PLAYER_PED_AT.store(0, Ordering::Relaxed);
    }

    /// The study's read watch: another thread reading the watched 8 bytes is noted (its instruction), once per site.
    #[test]
    fn read_watch_notes_the_reader() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let cell = Box::new(0x1234_5678_u64);
        let at = &*cell as *const u64 as usize;
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (named, name) = std::sync::mpsc::channel::<u32>();
        let worker = std::thread::spawn(move || {
            // SAFETY: the thread's id, for the watch.
            named.send(unsafe { GetCurrentThreadId() }).unwrap();
            wait.recv().unwrap();
            // SAFETY: the boxed value, alive until the test ends.
            unsafe { std::ptr::read_volatile(at as *const u64) }
        });
        let id = name.recv().unwrap();
        install();
        ARMED_EVER.store(true, Ordering::Relaxed);
        READ_WATCH.store(at, Ordering::Relaxed);
        let before: u32 = READ_HITS.iter().map(|h| h.load(Ordering::Relaxed)).sum();
        assert!(set_read_watch(id, at));
        go.send(()).unwrap();
        assert_eq!(worker.join().unwrap(), 0x1234_5678, "the read itself unchanged");
        READ_WATCH.store(0, Ordering::Relaxed);
        let after: u32 = READ_HITS.iter().map(|h| h.load(Ordering::Relaxed)).sum();
        assert_eq!(after, before + 1, "the read noted");
        drop(cell);
    }

    static HOOKED_RAN: AtomicU32 = AtomicU32::new(0);
    static CHEAT_RAN: AtomicU32 = AtomicU32::new(0);

    #[inline(never)]
    extern "C" fn hooked() -> u32 {
        HOOKED_RAN.fetch_add(1, Ordering::SeqCst) + 1
    }

    extern "C" fn cheat() {
        CHEAT_RAN.fetch_add(1, Ordering::SeqCst);
    }

    /// An execution breakpoint on a function another thread calls: the waiting cheat runs once on that thread,
    /// then the function itself, once (RF), and calling it again runs nothing more.
    #[test]
    fn cheat_run_at_the_hooked_function() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let target = std::hint::black_box(hooked as extern "C" fn() -> u32);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (named, name) = std::sync::mpsc::channel::<u32>();
        let worker = std::thread::spawn(move || {
            // SAFETY: the thread's id, for the breakpoint.
            named.send(unsafe { GetCurrentThreadId() }).unwrap();
            wait.recv().unwrap();
            let first = target();
            let second = target();
            (first, second)
        });
        let id = name.recv().unwrap();
        install();
        let at = target as usize;
        HOOK_AT.store(at, Ordering::Relaxed);
        PENDING_CHEAT.store(cheat as *const () as usize, Ordering::Relaxed);
        ARMED_EVER.store(true, Ordering::Relaxed);
        let runs = CHEATS_RUN.load(Ordering::Relaxed);
        assert!(set_exec(id, at));
        go.send(()).unwrap();
        let (first, second) = worker.join().unwrap();
        HOOK_AT.store(0, Ordering::Relaxed);
        assert_eq!(CHEAT_RAN.load(Ordering::SeqCst), 1, "the cheat ran once");
        assert_eq!((first, second), (1, 2), "the hooked function ran each time");
        assert_eq!(CHEATS_RUN.load(Ordering::Relaxed), runs + 1);
        assert_eq!(PENDING_CHEAT.load(Ordering::Relaxed), 0);
    }

    static LOOKED_UP: AtomicU32 = AtomicU32::new(0);
    static RELEASED: AtomicU32 = AtomicU32::new(0);
    static LOADED_AFTER: AtomicU32 = AtomicU32::new(0);
    static RAN_CHEAT: AtomicU32 = AtomicU32::new(0);

    extern "C" fn fake_lookup(hash: u64, index: *mut u32, _: u64) {
        LOOKED_UP.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the index the caller passes.
        unsafe { *index = if hash == 0xDEAD { NO_MODEL } else { 42 } };
    }
    extern "C" fn fake_request(handle: *mut u64, index: u32) -> *mut u64 {
        // SAFETY: the handle the caller passes (16 bits written, as the title does).
        unsafe { *(handle as *mut u16) = index as u16 };
        handle
    }
    extern "C" fn fake_loaded(_: *mut u64) -> u8 {
        u8::from(LOADED_AFTER.fetch_sub(1, Ordering::SeqCst) == 0)
    }
    extern "C" fn fake_release(_: *mut u64) {
        RELEASED.fetch_add(1, Ordering::SeqCst);
    }
    extern "C" fn fake_cheat() {
        RAN_CHEAT.fetch_add(1, Ordering::SeqCst);
    }

    /// The passes of the title through its cheat processing: the model asked for at the first, the cheat run
    /// and the request released once it is loaded; a model the title does not know ends there.
    #[test]
    fn model_loaded_before_the_cheat() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let fns = [fake_lookup as *const () as usize, fake_request as *const () as usize, fake_loaded as *const () as usize, fake_release as *const () as usize];
        for (slot, f) in MODEL_FNS.iter().zip(fns) {
            slot.store(f, Ordering::Relaxed);
        }
        PENDING_CHEAT.store(fake_cheat as *const () as usize, Ordering::Relaxed);
        MODEL_HASH.store(0x1234, Ordering::Relaxed);
        LOADED_AFTER.store(2, Ordering::SeqCst);
        STAGE.store(ASK, Ordering::Relaxed);
        on_cheat_pass();
        assert_eq!(STAGE.load(Ordering::Relaxed), LOADING);
        assert_eq!(REQUEST.load(Ordering::Relaxed) & 0xFFFF, 42, "the request made with the model's index");
        on_cheat_pass();
        on_cheat_pass();
        assert_eq!(RAN_CHEAT.load(Ordering::SeqCst), 0, "not before the model is loaded");
        on_cheat_pass();
        assert_eq!(STAGE.load(Ordering::Relaxed), RAN);
        assert_eq!(RAN_CHEAT.load(Ordering::SeqCst), 1);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1, "the request released");
        on_cheat_pass();
        assert_eq!(RAN_CHEAT.load(Ordering::SeqCst), 1, "once");
        // A model the title does not know.
        MODEL_HASH.store(0xDEAD, Ordering::Relaxed);
        PENDING_CHEAT.store(fake_cheat as *const () as usize, Ordering::Relaxed);
        STAGE.store(ASK, Ordering::Relaxed);
        on_cheat_pass();
        assert_eq!(STAGE.load(Ordering::Relaxed), UNKNOWN_MODEL);
        assert_eq!(RAN_CHEAT.load(Ordering::SeqCst), 1);
        STAGE.store(IDLE, Ordering::Relaxed);
        PENDING_CHEAT.store(0, Ordering::Relaxed);
        for slot in &MODEL_FNS {
            slot.store(0, Ordering::Relaxed);
        }
    }

    static SPAWNED_MODEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    extern "C" fn fake_spawn(model: u64) {
        SPAWNED_MODEL.store(model, Ordering::SeqCst);
    }

    /// A made-up image with the title's catalogue layout: two buckets, three models of which two are vehicles
    /// (families 5 and 7) and one is not (another virtual table); a fourth index is none.
    #[test]
    fn catalogue_read_as_the_title_lays_it_out() {
        use windows_sys::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
        const SIZE: usize = 0x0800_0000;
        // SAFETY: memory of our own: reserved, then the few pages used committed.
        let image = unsafe { VirtualAlloc(std::ptr::null(), SIZE, MEM_RESERVE, PAGE_READWRITE) } as usize;
        assert_ne!(image, 0);
        let commit = |at: usize, len: usize| {
            // SAFETY: inside the reservation above.
            let p = unsafe { VirtualAlloc(at as *const _, len, MEM_COMMIT, PAGE_READWRITE) };
            assert!(!p.is_null());
        };
        let put = |at: usize, bytes: &[u8]| {
            // SAFETY: committed above.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
        };
        commit(image + INFOS_RVA & !0xFFF, 0x2000);
        commit(image + 0x0100_0000, 0x10000);
        let data = image + 0x0100_0000;
        let (hashes, indices, infos) = (data, data + 0x100, data + 0x200);
        let info = |i: usize| data + 0x1000 + i * 0x430;
        // Bucket 0: three models; bucket 1: one, with no index.
        let base = image + CATALOGUE_RVA;
        put(base + 4, &2u32.to_le_bytes());
        put(base + 0x0C, &3u32.to_le_bytes());
        put(base + 0x10, &(hashes as u64).to_le_bytes());
        put(base + 0x20, &(indices as u64).to_le_bytes());
        put(base + 0x58 + 0x0C, &1u32.to_le_bytes());
        put(base + 0x58 + 0x10, &((hashes + 0x18) as u64).to_le_bytes());
        put(base + 0x58 + 0x20, &((indices + 0x0C) as u64).to_le_bytes());
        for (k, h) in [0xAAAA_u64, 0xBBBB, 0xCCCC, 0xDDDD].iter().enumerate() {
            put(hashes + 8 * k, &h.to_le_bytes());
        }
        for (k, i) in [0u32, 1, 2, NO_MODEL].iter().enumerate() {
            put(indices + 4 * k, &i.to_le_bytes());
        }
        put(image + INFOS_RVA, &(infos as u64).to_le_bytes());
        put(image + INFOS_STRIDE_RVA, &8u32.to_le_bytes());
        for (i, (vtable, family)) in [(image + VEHICLE_INFO_RVA, 5u32), (image + VEHICLE_INFO_RVA, 7), (image + 0x40, 5)].iter().enumerate() {
            put(infos + 8 * i, &(info(i) as u64).to_le_bytes());
            put(info(i), &(*vtable as u64).to_le_bytes());
            put(info(i) + FAMILY_AT, &family.to_le_bytes());
            put(info(i) + NAME_HASH_AT, &(0x100 + i as u32).to_le_bytes());
        }
        let catalogue = read_catalogue(image);
        let families: Vec<(u64, u32)> = catalogue.iter().map(|v| (v.model, v.family)).collect();
        assert_eq!(families, vec![(0xAAAA, 5), (0xBBBB, 7)], "the model of another kind and the one with no index left out");
        // SAFETY: the reservation above.
        unsafe { VirtualFree(image as *mut _, 0, MEM_RELEASE) };
    }

    /// The title's string hash: the vehicle name labels of session noms (a hash of our own text, checked against
    /// the keys the game's text index held).
    #[test]
    fn one_at_a_time_hash() {
        assert_eq!(joaat("VEHICLESPEC_SANCHEZ_BASE_SPEC_ITEM"), 0xBB48_8490);
        assert_eq!(joaat("vehiclespec_sanchez_base_spec_item"), 0xBB48_8490, "lower case");
        assert_eq!(joaat(""), 0);
    }

    /// Names and texts from made-up memory with the title's layout: two model records, an array of text objects
    /// with its index before it; then the menu's list (a trailer left out, a model with no record named by its hash).
    #[test]
    fn names_read_as_the_title_lays_them_out() {
        use windows_sys::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
        let image = 0x7_7700_0000usize;
        // SAFETY: memory of our own, at the first free place of the search range found.
        let block = (0x3_0000_0000..0x9_0000_0000usize)
            .step_by(0x1000_0000)
            .find_map(|at| {
                let p = unsafe { VirtualAlloc(at as *const _, 0x40000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
                (!p.is_null()).then_some(p as usize)
            })
            .expect("a free block in the search range");
        let put = |at: usize, bytes: &[u8]| {
            // SAFETY: inside the block.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
        };
        let q = |v: usize| (v as u64).to_le_bytes();
        let strings = block + 0x100;
        put(strings, b"sanchez\0trailerbox\0Sanchez\0Une moto de course.\0Bidon\0");
        let (s_sanchez, s_trailer, s_name, s_desc, s_other) = (strings, strings + 8, strings + 19, strings + 27, strings + 47);
        // Two model records.
        put(block + 0x1000, &q(image + RECORD_VTABLE_RVA));
        put(block + 0x1008, &q(s_sanchez));
        put(block + 0x1040, &q(image + RECORD_VTABLE_RVA));
        put(block + 0x1048, &q(s_trailer));
        // An array of 16 text objects, its index before it.
        let array = block + 0x30000;
        for k in 0..16 {
            put(array + 16 * k, &q(image + TEXT_VTABLE_RVA));
            put(array + 16 * k + 8, &q(if k == 3 { s_name } else if k == 4 { s_desc } else { s_other }));
        }
        let label = "VEHICLESPEC_SANCHEZ_BASE_SPEC_ITEM";
        let index = array - 0x100;
        put(index, &joaat(label).to_le_bytes());
        put(index + 8, &q(array + 16 * 3));
        put(index + 16, &joaat(&format!("{label}_DESC")).to_le_bytes());
        put(index + 24, &q(array + 16 * 4));
        let (names, texts) = read_names(image);
        assert_eq!(names.get(&joaat("sanchez")).map(String::as_str), Some("sanchez"));
        assert_eq!(texts.get(&joaat(label)).map(String::as_str), Some("Sanchez"));
        let catalogue = [
            CatalogueVehicle { model: 0x10, family: 7, name_hash: joaat("sanchez") },
            CatalogueVehicle { model: 0x20, family: 0, name_hash: joaat("trailerbox") },
            CatalogueVehicle { model: 0x1234_5678_0000_0030, family: 5, name_hash: 0xDEAD },
        ];
        let list = compose(&catalogue, &names, &texts);
        let shown: Vec<(&str, u64)> = list.iter().map(|v| (v.name.as_str(), v.model)).collect();
        assert_eq!(shown, vec![("Sanchez", 0x10), ("MODEL 12345678", 0x1234_5678_0000_0030)]);
        assert_eq!(list[0].category, larp_modmenu::Category::Motorbikes);
        assert_eq!(list[1].category, larp_modmenu::Category::Helicopters);
        // SAFETY: the block allocated above.
        unsafe { VirtualFree(block as *mut _, 0, MEM_RELEASE) };
    }

    /// A catalogue vehicle: the vehicle function is called with the model's hash, once.
    #[test]
    fn vehicle_function_gets_the_model() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        PENDING_CHEAT.store(fake_spawn as *const () as usize, Ordering::Relaxed);
        PENDING_ARG.store(0x1234_5678_9ABC_DEF0, Ordering::Relaxed);
        run_pending_cheat();
        assert_eq!(SPAWNED_MODEL.load(Ordering::SeqCst), 0x1234_5678_9ABC_DEF0);
        assert_eq!((PENDING_CHEAT.load(Ordering::Relaxed), PENDING_ARG.load(Ordering::Relaxed)), (0, 0));
        SPAWNED_MODEL.store(0, Ordering::SeqCst);
        run_pending_cheat();
        assert_eq!(SPAWNED_MODEL.load(Ordering::SeqCst), 0, "once");
    }

    #[test]
    fn status_bits() {
        assert_eq!(our_slots(1), 1);
        assert_eq!(our_slots(2), 2);
        assert_eq!(our_slots(3 | 0x4000), 3, "B0 and B1 win");
        assert_eq!(our_slots(0), 3, "no status: the context has no debug registers");
        assert_eq!(our_slots(0x4), 0, "slot 2's");
        assert_eq!(our_slots(0x4000), 0, "a single step");
    }

    #[test]
    fn guard_puts_back_less_than_full() {
        assert!(undo(91.0, 130.0));
        assert!(undo(-20.0, 130.0));
        assert!(undo(f32::NAN, 130.0));
        assert!(!undo(130.0, 130.0));
        assert!(!undo(200.0, 130.0));
        assert!(!undo(50.0, f32::NAN));
        assert!(!undo(50.0, 0.0));
    }

    /// The structure of modmenu-god-1 at 0x9325CBD60 (the health 64 bytes in).
    fn place(tags: Tags, max: f32, now: f32) -> [u8; LEN] {
        let mut b = [0u8; LEN];
        let mut put = |o: usize, v: &[u8]| b[o..o + v.len()].copy_from_slice(v);
        put(0, &5u32.to_le_bytes());
        put(4, &3u32.to_le_bytes());
        put(8, &0x9_327C_B490_u64.to_le_bytes());
        put(16, &0x9_327C_A750_u64.to_le_bytes());
        put(24, &tags.first.to_le_bytes());
        put(32, &0x9_327C_A750_u64.to_le_bytes());
        put(40, &tags.second.to_le_bytes());
        put(52, &100.0f32.to_le_bytes());
        put(56, &max.to_le_bytes());
        put(60, &200.0f32.to_le_bytes());
        put(64, &now.to_le_bytes());
        put(68, &2u32.to_le_bytes());
        b
    }

    #[test]
    fn health_layout_of_modmenu_god_1() {
        let tags = Tags::of(0x7FFA_AED8_0000);
        assert_eq!(tags, Tags { first: 0x7FFA_AF65_CC90, second: 0x7FFA_AF65_D160 });
        let h = parse(&place(tags, 130.0, 118.0));
        assert_eq!((h.before, h.max, h.after, h.now), (100.0, 130.0, 200.0, 118.0));
        assert_eq!(h.kind, (5, 3));
        assert_eq!(h.owner, 0x9_327C_A750);
        assert_eq!(h.tags, tags);
        assert!(looks_like_health(&h));
        assert!(!looks_like_health(&parse(&place(tags, f32::NAN, 118.0))));
        assert!(!looks_like_health(&parse(&place(tags, 0.0, 0.0))));
        assert!(!looks_like_health(&parse(&place(tags, 130.0, 1.0e9))));
        let mut other_owner = place(tags, 130.0, 118.0);
        other_owner[32] ^= 0x10;
        assert!(!looks_like_health(&parse(&other_owner)));
    }

    /// The title's two instructions (`vmovaps xmm8, xmm0`, `vmovss [rsi+0x40], xmm0`) run by another thread
    /// with the guard on the health: the memory and the register copy both come back at the maximum.
    #[test]
    fn register_copy_set_at_the_known_write() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let mut block = vec![0u8; 0x100];
        let base = (block.as_mut_ptr() as usize + 0x3F) & !0x3F;
        let health = base + 0x40;
        // SAFETY: inside the buffer above.
        unsafe {
            std::ptr::write_volatile((health - MAX_BEFORE) as *mut f32, 130.0);
            std::ptr::write_volatile(health as *mut f32, 130.0);
        }
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (named, name) = std::sync::mpsc::channel::<u32>();
        let known = KNOWN_WRITE.as_ptr() as usize;
        let worker = std::thread::spawn(move || {
            // SAFETY: the thread's id, for the breakpoint.
            named.send(unsafe { GetCurrentThreadId() }).unwrap();
            wait.recv().unwrap();
            let copy: u32;
            // SAFETY: writes the made-up health and the address after its store into KNOWN_WRITE (an
            // AtomicUsize); xmm0 and xmm8 are declared clobbered.
            unsafe {
                std::arch::asm!(
                    "lea {s}, [rip + 2f]",
                    "mov qword ptr [{k}], {s}",
                    "vmovd xmm0, {v:e}",
                    "vmovaps xmm8, xmm0",
                    "vmovss dword ptr [{p} + 0x40], xmm0",
                    "2:",
                    "vmovd {o:e}, xmm8",
                    s = out(reg) _,
                    k = in(reg) known,
                    v = in(reg) 0.0f32.to_bits(),
                    p = in(reg) base,
                    o = lateout(reg) copy,
                    out("xmm0") _,
                    out("xmm8") _,
                );
            }
            f32::from_bits(copy)
        });
        let id = name.recv().unwrap();
        install();
        LAST[0].store(130.0_f32.to_bits(), Ordering::Relaxed);
        WATCHED[0].store(health, Ordering::Relaxed);
        GUARD.store(true, Ordering::Relaxed);
        ARMED_EVER.store(true, Ordering::Relaxed);
        SET_REGISTERS.store(true, Ordering::Relaxed);
        let before = REGISTERS_SET.load(Ordering::Relaxed);
        assert!(set_watch(id, [health, 0]));
        go.send(()).unwrap();
        let copy = worker.join().unwrap();
        GUARD.store(false, Ordering::Relaxed);
        WATCHED[0].store(0, Ordering::Relaxed);
        KNOWN_WRITE.store(0, Ordering::Relaxed);
        SET_REGISTERS.store(false, Ordering::Relaxed);
        // SAFETY: inside the buffer.
        assert_eq!(unsafe { std::ptr::read_volatile(health as *const f32) }, 130.0, "the memory put back");
        assert_eq!(copy, 130.0, "the register copy put back too");
        assert!(REGISTERS_SET.load(Ordering::Relaxed) > before);
        drop(block);
    }

    /// A made-up stack: the writing function's return address at `rsp + 0x88`, then words in and out of the
    /// image; only those in it are kept, in order, after the caller.
    #[test]
    fn callers_from_the_stack() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let (lo, hi) = (0x7_1000_0000usize, 0x7_2000_0000usize);
        IMAGE.0.store(lo, Ordering::Relaxed);
        IMAGE.1.store(hi, Ordering::Relaxed);
        let mut stack = vec![0usize; 0x200];
        let first = RETURN_AT / 8;
        stack[first] = lo + 0x8D_1234;
        stack[first + 1] = 5;
        stack[first + 2] = lo + 0x55_5555;
        stack[first + 3] = 0x3_0000_0000;
        stack[first + 4] = lo + 0x66_6666;
        let rsp = stack.as_ptr() as usize;
        note_callers(rsp, 50.0);
        note_callers(rsp, 0.0);
        let i = (0..CALLERS).find(|&i| CALLER[i].load(Ordering::Relaxed) == lo + 0x8D_1234).expect("the caller noted");
        assert_eq!(CALLER_HITS[i].load(Ordering::Relaxed), 2);
        assert_eq!(f32::from_bits(CALLER_LOWEST[i].load(Ordering::Relaxed)), 0.0);
        assert_eq!(CALLER_STACK[i][0].load(Ordering::Relaxed), lo + 0x55_5555);
        assert_eq!(CALLER_STACK[i][1].load(Ordering::Relaxed), lo + 0x66_6666);
        assert_eq!(CALLER_STACK[i][2].load(Ordering::Relaxed), 0);
        // A return address outside the image: nothing noted.
        stack[first] = 0x1234;
        note_callers(rsp, 1.0);
        assert!((0..CALLERS).all(|i| CALLER[i].load(Ordering::Relaxed) != 0x1234));
        IMAGE.0.store(0, Ordering::Relaxed);
        IMAGE.1.store(0, Ordering::Relaxed);
    }

    #[test]
    fn protections_read() {
        assert!(readable(0x04));
        assert!(readable(0x02));
        assert!(!readable(0x01), "no access");
        assert!(!readable(0x104), "guard page");
        assert!(!readable(0));
    }

    /// Two made-up healths in memory of the search's range, found by their image pointer; then the hardware
    /// guard on both, with another thread lowering each: put back at once, and the writes noted.
    #[test]
    fn search_and_guard_in_this_process() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        use windows_sys::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
        let tags = Tags { first: 0x7FF0_1234_5678_u64 & !7, second: 0x7FF0_1234_9990 };
        // SAFETY: memory of our own, at the first free place of the range found.
        let block = (0x2_0000_0000..0x8_0000_0000usize)
            .step_by(0x1000_0000)
            .find_map(|at| {
                let p = unsafe { VirtualAlloc(at as *const _, 0x10000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
                (!p.is_null()).then_some(p as usize)
            })
            .expect("a free block in the search range");
        let healths = [block + 0x7C0, block + 0x2C50];
        for &h in &healths {
            let bytes = place(tags, 130.0, 130.0);
            // SAFETY: the block committed above.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (h - FROM) as *mut u8, LEN) };
        }
        let found = search(tags.first, FIRST_BEFORE);
        assert!(healths.iter().all(|h| found.contains(h)), "{found:x?}");
        let h = health_at(tags, healths[1]).unwrap();
        assert_eq!((h.now, h.max), (130.0, 130.0));
        assert!(health_at(Tags { second: 1, ..tags }, healths[1]).is_none(), "the second pointer counts");

        // A thread that lowers each health when told to.
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (named, name) = std::sync::mpsc::channel::<u32>();
        let (done, finished) = std::sync::mpsc::channel::<[f32; 2]>();
        let worker = std::thread::spawn(move || {
            // SAFETY: the thread's id, for the breakpoints.
            named.send(unsafe { GetCurrentThreadId() }).unwrap();
            wait.recv().unwrap();
            // SAFETY: the made-up healths.
            unsafe {
                std::ptr::write_volatile(healths[1] as *mut f32, 91.0);
                std::ptr::write_volatile(healths[0] as *mut f32, -5.0);
                done.send([std::ptr::read_volatile(healths[0] as *const f32), std::ptr::read_volatile(healths[1] as *const f32)])
                    .unwrap();
            }
        });
        let id = name.recv().unwrap();
        install();
        for i in 0..SLOTS {
            LAST[i].store(130.0_f32.to_bits(), Ordering::Relaxed);
            WATCHED[i].store(healths[i], Ordering::Relaxed);
        }
        GUARD.store(true, Ordering::Relaxed);
        ARMED_EVER.store(true, Ordering::Relaxed);
        assert!(set_watch(id, healths));
        go.send(()).unwrap();
        let seen = finished.recv().unwrap();
        worker.join().unwrap();
        GUARD.store(false, Ordering::Relaxed);
        for w in &WATCHED {
            w.store(0, Ordering::Relaxed);
        }
        assert_eq!(seen, [130.0, 130.0], "the guard put the maximum back before the thread read it");
        assert!(UNDONE.load(Ordering::Relaxed) >= 2);
        let lowered: u32 = (0..SITES).map(|i| SITE_LOWER[i].load(Ordering::Relaxed)).sum();
        assert!(lowered >= 2, "the lowering writes noted");
        // SAFETY: the block allocated above.
        unsafe { VirtualFree(block as *mut _, 0, MEM_RELEASE) };
    }

    /// A handler's bytes as this build's natives look: its start, then its identification branch.
    #[test]
    fn native_handlers_known_by_their_bytes() {
        let code = 0x1234_5678_9ABC_DEF0u64;
        let mut b = vec![0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x30];
        b.resize(0x60, 0xCC);
        b.extend_from_slice(&[0x48, 0x8B, 0x06, 0x48, 0xB9]);
        b.extend_from_slice(&code.to_le_bytes());
        b.extend_from_slice(&[0x48, 0x89, 0x08]);
        b.resize(0x100, 0xCC);
        assert!(is_native(&b, code));
        assert!(!is_native(&b, code ^ 1), "another native's code");
        let mut late = vec![0xCC; 0x40];
        late.extend_from_slice(&b);
        late.truncate(0x100);
        assert!(!is_native(&late, code), "no native start in its first bytes");
    }

    static SEEN_ARGS: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];
    extern "C" fn fake_player(call: *mut NativeCall) {
        // SAFETY: the call `native` made, its slots and its result.
        unsafe {
            assert_eq!(((*call).count, (*call).zero, *(*call).args), (1, 0, 0));
            let says = PLAYER_SAYS.load(Ordering::Relaxed) as u64;
            *(*call).result = says;
            *(*call).result.add(1) = if says == 0 { 0 } else { 0x22 };
        }
    }
    static PLAYER_SAYS: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn fake_setter(call: *mut NativeCall) {
        // SAFETY: as above.
        unsafe {
            SEEN_ARGS[0].store((*call).count as usize, Ordering::Relaxed);
            for i in 0..(*call).count as usize {
                SEEN_ARGS[1 + i.min(3)].store(*(*call).args.add(i) as usize, Ordering::Relaxed);
            }
        }
    }

    /// A function asked on: the player's character first, then the native with it; no character yet: asked again.
    #[test]
    fn natives_run_with_the_players_character() {
        let _one = GUARD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        NATIVE_AT[N_PLAYER_PED].store(fake_player as *const () as usize, Ordering::Relaxed);
        NATIVE_AT[N_INVINCIBLE].store(fake_setter as *const () as usize, Ordering::Relaxed);
        PLAYER_SAYS.store(0x11, Ordering::Relaxed);
        NATIVE_ON.store(F_INVINCIBLE, Ordering::Relaxed);
        run_natives();
        let seen: Vec<usize> = SEEN_ARGS.iter().map(|a| a.load(Ordering::Relaxed)).collect();
        assert_eq!(seen[..4], [3, 0x11, 0x22, 1], "three slots: the character's handle, then on");
        assert_eq!(NATIVE_ON.load(Ordering::Relaxed), 0);
        // Off, and the character not there: kept for the next pass.
        PLAYER_SAYS.store(0, Ordering::Relaxed);
        SEEN_ARGS[0].store(0, Ordering::Relaxed);
        NATIVE_OFF.store(F_INVINCIBLE, Ordering::Relaxed);
        run_natives();
        assert_eq!(SEEN_ARGS[0].load(Ordering::Relaxed), 0, "nothing called without the character");
        assert_eq!(NATIVE_OFF.swap(0, Ordering::Relaxed), F_INVINCIBLE);
        // A native not this build's: nothing called, no harm.
        NATIVE_AT[N_PLAYER_PED].store(0, Ordering::Relaxed);
        NATIVE_ON.store(F_INVINCIBLE, Ordering::Relaxed);
        run_natives();
        assert_eq!(SEEN_ARGS[0].load(Ordering::Relaxed), 0);
        NATIVE_AT[N_INVINCIBLE].store(0, Ordering::Relaxed);
    }

    /// Out of a source's scene: eased only when the gameplay camera already looks its way; a cut otherwise, or unread.
    #[test]
    fn a_scene_cuts_back_to_a_gameplay_camera_that_looks_elsewhere() {
        assert_eq!(scene_out(0.0, Some(30.0)), SCENE_OUT_MS);
        assert_eq!(scene_out(0.0, Some(-44.0)), SCENE_OUT_MS);
        // JOTARO's time stop of 18/12: the scene before him, the gameplay camera behind (163 degrees round).
        assert_eq!(scene_out(0.0, Some(163.0)), 0);
        assert_eq!(scene_out(0.0, Some(60.0)), 0);
        // Round the half turn: 177.6 degrees and -175 are 7.4 apart.
        assert_eq!(scene_out(3.1, Some(-175.0)), SCENE_OUT_MS);
        assert_eq!(scene_out(1.0, None), 0);
    }

    /// A native found by its code in a mapped block: its handler's start, before its identification branch.
    #[test]
    fn natives_found_by_their_code() {
        let code = 0x0BAD_C0DE_1234_5678u64;
        let mut block = vec![0xCCu8; 0x4000];
        let start = 0x2100;
        let body = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x30];
        block[start..start + body.len()].copy_from_slice(&body);
        let tell = start + 0x60;
        block[tell..tell + 3].copy_from_slice(&[0x48, 0x8B, 0x06]);
        block[tell + 3..tell + 5].copy_from_slice(&[0x48, 0xB9]);
        block[tell + 5..tell + 13].copy_from_slice(&code.to_le_bytes());
        block[tell + 13..tell + 16].copy_from_slice(&[0x48, 0x89, 0x08]);
        let base = block.as_ptr() as usize;
        assert_eq!(find_native(base, block.len(), code), Some(base + start));
        assert_eq!(find_native(base, block.len(), code ^ 0xFF), None, "another code");
    }
}