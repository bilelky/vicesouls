//! LOCAL (VICE SOULS, 12/12/2026): GOKU's sounds. One small mixer of ours plays them all into one output: each brought to
//! the loudness its family should have, times the player's volumes (`larp_modmenu::prefs`, changed while they play), the
//! whole held under a ceiling so that many at once never saturate. Before, each sound opened an output of its own at full
//! scale and Windows added them up (the player, 12/12: "le volume est trop élevé"). The files are only read: every level
//! is made here.
//!
//! Which file answers a moment is `larp_modmenu::sounds`' to say; what it said is told in the log.
use super::*;
use larp_modmenu::prefs::{self, Family};
use larp_modmenu::sounds::{self, Answer};
use std::sync::Arc;

/// The output: 48 kHz, two channels, blocks of a hundredth of a second, as many waiting.
const RATE: u32 = 48_000;
const BLOCK: usize = 480;
const WAITING: usize = 5;
/// The loudest the whole may be (the title's own sounds play beside it), and how fast it comes back up after.
const CEILING: f32 = 0.5;
const BACK: f32 = 1.0 / (RATE as f32 * 0.25);
/// Sounds at once, and of one same file (a volley's shots): past that the oldest gives way.
const MOST: usize = 24;
const MOST_ALIKE: usize = 3;
/// A sound cut short fades over this long, seconds.
const CUT: f32 = 0.025;

/// How loud a family's sounds are at a volume of 100 (their loudest third of a second, dB under full scale). A long one is
/// heard more than a blow: the recharge, which lasts as long as he wants, is well under.
fn level(family: Family) -> f32 {
    match family {
        Family::Voices => -9.0,
        Family::Cries => -11.5,
        Family::Effects => -12.0,
        Family::Impacts => -10.5,
        Family::Explosions => -9.0,
        Family::Charge => -15.5,
        Family::Auras => -19.0,
        Family::Flight => -14.0,
        Family::Beams => -10.5,
    }
}

/// The plugin's own sounds that a voice may be in, whoever speaks it: English in most (the mods they come from).
const OWN_VOICES: [&str; 17] = [
    "dz_kame",
    "dz_ha",
    "dz_kamehameha",
    "dz_dbzkame",
    "dz_dbzkame2",
    "dz_dbzkameha2",
    "dz_ssjtransf",
    "dz_gttrans",
    "dz_powerup02",
    "dz_spirit_bomb",
    "dz_spirit_bomb1",
    "dz_spirit_bomb2",
    "dz_spirit_bomb3",
    "dz_final_flash",
    "dz_galick_gun",
    "dz_lkl",
    "sa_migatte",
];

/// The family of one of the plugin's own sounds.
fn own_family(name: &str) -> Family {
    match name {
        "dz_dbzkame" => Family::Beams,
        _ if OWN_VOICES.contains(&name) => Family::Voices,
        "dz_ssjaura" | "sa_ssjaura" => Family::Auras,
        "auraBlast" => Family::Charge,
        "dz_swoop" => Family::Flight,
        "dz_big_bang" | "dz_big_bang1" | "dz_groundsmash" => Family::Explosions,
        _ if name.starts_with("flight") || name.starts_with("landing") => Family::Flight,
        _ if name.to_ascii_lowercase().contains("punch") || name.starts_with("dz_golpe") => Family::Impacts,
        _ => Family::Effects,
    }
}

/// A sound read: two channels at its own rate, and how loud its loudest third of a second is (dB).
struct Wav {
    rate: u32,
    samples: Vec<[i16; 2]>,
    loud: f32,
}

/// The PCM of a RIFF WAV file (`fmt ` then `data`), `None` for anything else.
fn read_wav(bytes: &[u8]) -> Option<Wav> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let (mut at, mut format, mut data) = (12usize, None, None);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = bytes.get(at + 8..at.saturating_add(8 + size).min(bytes.len()))?;
        if id == b"fmt " && body.len() >= 16 {
            if u16::from_le_bytes([body[0], body[1]]) != 1 {
                return None;
            }
            format = Some((usize::from(u16::from_le_bytes([body[2], body[3]])), u32::from_le_bytes(body[4..8].try_into().ok()?), u16::from_le_bytes([body[14], body[15]])));
        } else if id == b"data" {
            data = Some(body);
        }
        at = at.saturating_add(8 + size + (size & 1));
    }
    let (channels, rate, bits) = format?;
    if channels == 0 || !(4_000..=192_000).contains(&rate) || !matches!(bits, 8 | 16) {
        return None;
    }
    let wide = usize::from(bits / 8);
    let one = |frame: &[u8], c: usize| {
        let at = c.min(channels - 1) * wide;
        if bits == 16 { i16::from_le_bytes([frame[at], frame[at + 1]]) } else { (i16::from(frame[at]) - 128) * 256 }
    };
    let samples: Vec<[i16; 2]> = data?.chunks_exact(channels * wide).map(|f| [one(f, 0), one(f, 1)]).collect();
    (!samples.is_empty()).then(|| Wav { rate, loud: loudest(&samples, rate), samples })
}

fn loudest(samples: &[[i16; 2]], rate: u32) -> f32 {
    let power = |s: &[i16; 2]| s.iter().map(|v| (f64::from(*v) / 32_768.0).powi(2)).sum::<f64>() / 2.0;
    let wide = (rate as usize * 3 / 10).min(samples.len()).max(1);
    let mut sum: f64 = samples[..wide].iter().map(power).sum();
    let mut most = sum;
    for i in wide..samples.len() {
        sum += power(&samples[i]) - power(&samples[i - wide]);
        most = most.max(sum);
    }
    10.0 * ((most / wide as f64).max(1e-9) as f32).log10()
}

/// What a sound is multiplied by to be as loud as its family: brought down as much as it takes, up by `raised` at most.
fn even(loud: f32, family: Family, raised: f32) -> f32 {
    10f32.powf((level(family) - loud) / 20.0).clamp(0.03, raised)
}

struct Voice {
    wav: Arc<Wav>,
    family: Family,
    gain: f32,
    at: f64,
    round: bool,
    /// Where it plays alone: another number there cuts it.
    channel: Option<(&'static AtomicU32, u32)>,
    /// 1 while it plays, down to 0 once cut.
    left: f32,
    cut: bool,
}

struct Mixer {
    voices: Vec<Voice>,
    /// What the whole is multiplied by to stay under the ceiling.
    held: f32,
}

impl Mixer {
    fn add(&mut self, v: Voice) {
        let alike = |x: &Voice| Arc::ptr_eq(&x.wav, &v.wav) && !x.cut;
        if self.voices.iter().filter(|x| alike(x)).count() >= MOST_ALIKE
            && let Some(x) = self.voices.iter_mut().find(|x| alike(x))
        {
            x.cut = true;
        }
        if self.voices.len() >= MOST {
            self.voices.remove(0);
        }
        self.voices.push(v);
    }

    /// The next block; `volume`: each family's, now.
    fn mix(&mut self, out: &mut [i16], volume: impl Fn(Family) -> f32) {
        let mut sum = [[0f32; 2]; BLOCK];
        self.voices.retain_mut(|v| {
            v.cut |= v.channel.is_some_and(|(c, n)| c.load(Ordering::Relaxed) != n);
            let step = f64::from(v.wav.rate) / f64::from(RATE);
            let gain = v.gain * volume(v.family) / 32_768.0;
            let n = v.wav.samples.len();
            for s in &mut sum {
                if v.cut {
                    v.left -= 1.0 / (CUT * RATE as f32);
                }
                if v.left <= 0.0 || v.at >= n as f64 {
                    return false;
                }
                let i = v.at as usize;
                let next = if i + 1 < n { i + 1 } else if v.round { 0 } else { i };
                let k = (v.at - i as f64) as f32;
                for c in 0..2 {
                    s[c] += (f32::from(v.wav.samples[i][c]) * (1.0 - k) + f32::from(v.wav.samples[next][c]) * k) * gain * v.left;
                }
                v.at += step;
                if v.round && v.at >= n as f64 {
                    v.at -= n as f64;
                }
            }
            true
        });
        // Down quickly to what its loudest needs, back up slowly.
        let peak = sum.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
        let wanted = (CEILING / peak.max(1e-6)).min(1.0);
        let from = self.held;
        for (i, (s, o)) in sum.iter().zip(out.chunks_exact_mut(2)).enumerate() {
            self.held = if wanted < from { from + (wanted - from) * ((i + 1) as f32 / 64.0).min(1.0) } else { (self.held + BACK).min(wanted) };
            for c in 0..2 {
                o[c] = ((s[c] * self.held).clamp(-CEILING, CEILING) * 32_767.0) as i16;
            }
        }
    }
}

/// What is to be played next, and whether the mixer's thread runs.
struct Desk {
    waiting: Vec<Voice>,
    running: bool,
}

static DESK: std::sync::Mutex<Desk> = std::sync::Mutex::new(Desk { waiting: Vec::new(), running: false });

/// The mixer's thread: there while something plays and ten seconds after (opening an output takes a while).
#[cfg(windows)]
fn run() {
    use windows_sys::Win32::Media::Audio::*;
    let format = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
    let desk = || DESK.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: HWAVEOUT = std::ptr::null_mut();
    // SAFETY: a handle of ours to fill, a format of ours; no callback.
    if unsafe { waveOutOpen(&mut out, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) } != 0 {
        tracing::warn!("mod menu: GOKU, no sound output");
        let mut d = desk();
        d.waiting.clear();
        d.running = false;
        return;
    }
    let size = std::mem::size_of::<WAVEHDR>() as u32;
    // Leaked to nobody: both live to the end of this function, after the output is closed.
    let mut blocks = vec![[0i16; BLOCK * 2]; WAITING];
    let block = blocks.as_mut_ptr();
    // SAFETY: the pointers into `blocks`, one block each.
    let mut heads: Vec<WAVEHDR> = (0..WAITING).map(|i| WAVEHDR { lpData: unsafe { block.add(i) }.cast(), dwBufferLength: (BLOCK * 4) as u32, ..Default::default() }).collect();
    let head = heads.as_mut_ptr();
    // SAFETY: the headers are ours; the output is given each with its block, and neither is touched while it has them (its
    // flag alone is read).
    unsafe {
        for i in 0..WAITING {
            waveOutPrepareHeader(out, head.add(i), size);
            (*head.add(i)).dwFlags |= WHDR_DONE;
        }
    }
    let mut mixer = Mixer { voices: Vec::new(), held: 1.0 };
    let mut quiet = 0usize;
    'runs: loop {
        for i in 0..WAITING {
            // SAFETY: as above.
            if unsafe { std::ptr::read_unaligned(std::ptr::addr_of!((*head.add(i)).dwFlags)) } & WHDR_DONE == 0 {
                continue;
            }
            {
                let mut d = desk();
                d.waiting.drain(..).for_each(|v| mixer.add(v));
                quiet = if mixer.voices.is_empty() { quiet + 1 } else { 0 };
                if quiet > 1_000 {
                    d.running = false;
                    break 'runs;
                }
            }
            // SAFETY: the output is done with this block and its header.
            let given = unsafe {
                mixer.mix(&mut *block.add(i), prefs::gain);
                (*head.add(i)).dwFlags &= !WHDR_DONE;
                waveOutWrite(out, head.add(i), size)
            };
            if given != 0 {
                tracing::warn!(given, "mod menu: GOKU, the sound output is gone");
                let mut d = desk();
                d.waiting.clear();
                d.running = false;
                break 'runs;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    // SAFETY: as above.
    unsafe {
        waveOutReset(out);
        for i in 0..WAITING {
            waveOutUnprepareHeader(out, head.add(i), size);
        }
        waveOutClose(out);
    }
}

#[cfg(not(windows))]
fn run() {
    let mut d = DESK.lock().unwrap_or_else(|e| e.into_inner());
    d.waiting.clear();
    d.running = false;
}

/// `wav` played now, `gain` over its family's level; on `channel` it takes the place of what played there, and 0 stored in
/// it stops it; `round`: again and again until then.
fn start(wav: Arc<Wav>, family: Family, gain: f32, channel: Option<&'static AtomicU32>, round: bool) {
    static SERIAL: AtomicU32 = AtomicU32::new(0);
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed).wrapping_add(1).max(1);
    if let Some(c) = channel {
        c.store(serial, Ordering::Relaxed);
    }
    if cfg!(test) {
        return;
    }
    static WHOLE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    let whole = *WHOLE.get_or_init(|| std::env::var("LARP_GOJO_VOLUME").ok().and_then(|v| v.parse::<f32>().ok()).map_or(1.0, |v| (v / 1000.0).clamp(0.0, 1.0)));
    let mut d = DESK.lock().unwrap_or_else(|e| e.into_inner());
    d.waiting.push(Voice { wav, family, gain: gain * whole, at: 0.0, round, channel: channel.map(|c| (c, serial)), left: 1.0, cut: false });
    if !d.running {
        d.running = std::thread::Builder::new().name("goku-sounds".into()).spawn(run).is_ok();
    }
}

/// GOKU's sounds' folder: `LARP_GOKU_SOUNDS`, else `characters\goku\sounds` beside GOJO's sounds' folder. JulioNIB's
/// GTA V files under their names, the San Andreas mods' as `sa_*` and `dz_*` (DBALL Z, 12/12), all made 16-bit PCM WAV
/// with their leading silence cut (the player, 12/12: "un probleme de son un probleme de delai").
fn sounds_dir() -> Option<&'static std::path::PathBuf> {
    static DIR: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        larp_modmenu::characters::sounds("goku", "LARP_GOKU_SOUNDS")
    })
    .as_ref()
}

/// The sound kept under `name`, else read from the file `path` says.
fn wav_at(name: &str, path: impl FnOnce() -> Option<std::path::PathBuf>) -> Option<Arc<Wav>> {
    static READ: std::sync::Mutex<Option<std::collections::HashMap<String, Option<Arc<Wav>>>>> = std::sync::Mutex::new(None);
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    let map = read.get_or_insert_with(Default::default);
    if let Some(w) = map.get(name) {
        return w.clone();
    }
    let found = path().and_then(|p| std::fs::read(p).ok()).and_then(|b| read_wav(&b)).map(Arc::new);
    if found.is_none() {
        tracing::warn!(name, "mod menu: GOKU, a sound not found (or not 16-bit PCM WAV)");
    }
    map.insert(name.to_string(), found.clone());
    found
}

fn own_wav(name: &str) -> Option<Arc<Wav>> {
    wav_at(name, || sounds_dir().map(|dir| dir.join(format!("{name}.wav"))))
}

fn style_of(form: usize) -> String {
    forms::form(form).map_or_else(|| "base".to_owned(), |f| f.style.clone())
}

/// A moment heard from the player's own files, if they answer it: a voice on the voice's channel (the next one cuts it),
/// the rest over everything. `false`: the plugin's own sound is to play. A voice they do not have is silence: `true`.
pub(super) fn moment(role: &str, form: usize) -> bool {
    answered(role, form, None)
}

thread_local! {
    /// Whether what is heard now is the one he fights, not him (whose mouth moves).
    static OTHER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The voice of the one he fights: another GOKU says the same words, and neither cuts the other.
static ITS_VOICE: AtomicU32 = AtomicU32::new(0);
/// How far it is from him (metres).
static ITS_FAR: AtomicU32 = AtomicU32::new(0);

pub(super) fn its_place(far: f32) {
    ITS_FAR.store(far.to_bits(), Ordering::Relaxed);
}

/// What is left of its sounds from `far` metres: all of it at arm's length, a third past fifty metres.
fn heard_from(far: f32) -> f32 {
    (1.0 - (far - 4.0).max(0.0) / 46.0 * 0.67).clamp(0.33, 1.0)
}

/// [`moment`] of the one he fights.
pub(super) fn its_moment(role: &str, form: usize) -> bool {
    OTHER.set(true);
    let heard = moment(role, form);
    OTHER.set(false);
    heard
}

fn answered(role: &str, form: usize, round: Option<&'static AtomicU32>) -> bool {
    let style = style_of(form);
    let language = larp_modmenu::features::VOICE_NAMES[larp_modmenu::features::voices()];
    let found = match sounds::of(role, &style) {
        Answer::Ours => return false,
        Answer::Silence => {
            if told(format!("{style} {role} silent")) {
                tracing::info!(form, style, role, language, "mod menu: GOKU, sound: his game has none for this, silence");
            }
            return true;
        }
        Answer::File(f) => f,
    };
    // Every voice told, an effect the first time only.
    let speaks = found.family.speaks();
    if speaks || told(format!("{style} {role}")) {
        let instead = (found.role != role).then_some(&found.role);
        tracing::info!(form, style, role, ?instead, language, file = %found.path.display(), family = ?found.family, "mod menu: GOKU, sound");
    }
    let Some(w) = wav_at(&found.path.to_string_lossy(), || Some(found.path.clone())) else { return speaks };
    if speaks && w.rate > 0 {
        let until = waypoint_clock() + w.samples.len() as u64 * 1000 / u64::from(w.rate);
        if OTHER.get() { &larp_modmenu::clips::RIVAL } else { &larp_modmenu::clips::HIS }.speaks(until);
    }
    let its = OTHER.get();
    let gain = found.gain * even(w.loud, found.family, 1.5) * if its { heard_from(f32::from_bits(ITS_FAR.load(Ordering::Relaxed))) } else { 1.0 };
    start(w, found.family, gain, round.or(speaks.then_some(if its { &ITS_VOICE } else { &GOJO_SOUND_NOW })), round.is_some());
    true
}

/// Whether `what` is said for the first time.
fn told(what: String) -> bool {
    static TOLD: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);
    TOLD.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(what)
}

/// As [`moment`], else the plugin's own sound.
pub(super) fn sound_or(role: &str, form: usize, own: impl FnOnce()) {
    if !moment(role, form) {
        own();
    }
}

/// [`sound_or`] of the one he fights.
pub(super) fn its_sound_or(role: &str, form: usize, own: impl FnOnce()) {
    if !its_moment(role, form) {
        own();
    }
}

/// `role` heard when its gesture, begun at `began`, comes to it; `or`: when nothing says it.
pub(super) fn due(role: &'static str, form: usize, began: u64, or: u64) -> (u64, &'static str) {
    (began + sounds::after(role, &style_of(form)).unwrap_or(or), role)
}

/// One of the plugin's own sounds, unless the player has his own files: then none of these is ever heard among them.
fn own(name: &str, channel: Option<&'static AtomicU32>) {
    if sounds::wanted() {
        if told(format!("own {name}")) {
            tracing::info!(name, "mod menu: GOKU, sound: one of the plugin's own not played among his");
        }
        return;
    }
    let Some(w) = own_wav(name) else { return };
    let family = own_family(name);
    // The DBALL Z voices are quiet beside the blasts: raised.
    let gain = even(w.loud, family, if family.speaks() { 2.6 } else { 1.0 });
    start(w, family, gain, channel, false);
}

/// A cry or a technique's sound: on the technique's channel (the next one cuts it).
pub(super) fn goku_sound(name: &str) {
    own(name, Some(&GOJO_SOUND_NOW));
}

/// A blow, a blast, a whoosh: heard over everything else, never cut.
pub(super) fn goku_sfx(name: &str) {
    own(name, None);
}

/// The recharge's sound, round and round until [`charge_quiet`]: one at a time, whatever asks for it again (its channel).
static CHARGE_SOUND: AtomicU32 = AtomicU32::new(0);

pub(super) fn charge_heard(form: usize) {
    // The aura's hum of the plugin's own sounds, left by a transformation, would be heard under it (the player, 12/12: the
    // recharge twice from SUPER SAIYAN on). A theme plays on.
    if LOOP.lock().unwrap_or_else(|e| e.into_inner()).0 == "dz_ssjaura" {
        goku_loop_stop();
    }
    if !answered("charge_loop", form, Some(&CHARGE_SOUND))
        && let Some(w) = own_wav("sa_ssjaura")
    {
        let gain = even(w.loud, Family::Charge, 1.0);
        start(w, Family::Charge, gain, Some(&CHARGE_SOUND), true);
    }
}

pub(super) fn charge_quiet() {
    CHARGE_SOUND.store(0, Ordering::Relaxed);
}

/// A second channel (the aura's and flight's loops, Ultra Instinct's theme), heard over a technique's.
static GOKU_LOOP_NOW: AtomicU32 = AtomicU32::new(0);
/// The loop playing (its name, how often it starts again, when next; 0: never).
static LOOP: std::sync::Mutex<(&str, u64, u64)> = std::sync::Mutex::new(("", 0, 0));

/// A sound on the loop channel, started again `again` ms later while wanted (0: once).
pub(super) fn goku_loop(name: &'static str, again: u64, now: u64) {
    own(name, Some(&GOKU_LOOP_NOW));
    *LOOP.lock().unwrap_or_else(|e| e.into_inner()) = (name, again, if again == 0 { 0 } else { now + again });
}

/// The loop channel quiet.
pub(super) fn goku_loop_stop() {
    *LOOP.lock().unwrap_or_else(|e| e.into_inner()) = ("", 0, 0);
    GOKU_LOOP_NOW.store(0, Ordering::Relaxed);
}

pub(super) fn loop_step(now: u64) {
    let (name, every, next) = *LOOP.lock().unwrap_or_else(|e| e.into_inner());
    if next != 0 && now >= next {
        goku_loop(name, every, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav_bytes(tag: u8, channels: u16, samples: &[i16]) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&[tag, 0]);
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&44_100u32.to_le_bytes());
        b.extend_from_slice(&(44_100 * 2 * u32::from(channels)).to_le_bytes());
        b.extend_from_slice(&[(2 * channels) as u8, 0, 16, 0]);
        b.extend_from_slice(b"LIST");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]); // odd size, padded
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
        samples.iter().for_each(|s| b.extend_from_slice(&s.to_le_bytes()));
        b
    }

    #[test]
    fn a_pcm_wav_reads_and_anything_else_does_not() {
        let w = read_wav(&wav_bytes(1, 2, &[1, 2, 3, 4])).expect("reads");
        assert_eq!((w.rate, w.samples), (44_100, vec![[1, 2], [3, 4]]));
        assert_eq!(read_wav(&wav_bytes(1, 1, &[5, 6])).unwrap().samples, vec![[5, 5], [6, 6]], "one channel on both sides");
        assert!(read_wav(b"ID3\x03 an mp3").is_none());
        assert!(read_wav(&wav_bytes(3, 2, &[1, 2])).is_none(), "only PCM");
        assert!(read_wav(&wav_bytes(1, 2, &[])).is_none());
    }

    /// Full scale, a second of it.
    fn loud() -> Arc<Wav> {
        let samples: Vec<[i16; 2]> = (0..44_100).map(|i| [if i / 50 % 2 == 0 { 32_000 } else { -32_000 }; 2]).collect();
        Arc::new(Wav { rate: 44_100, loud: loudest(&samples, 44_100), samples })
    }

    fn voice(wav: &Arc<Wav>, family: Family) -> Voice {
        Voice { wav: wav.clone(), family, gain: even(wav.loud, family, 1.0), at: 0.0, round: false, channel: None, left: 1.0, cut: false }
    }

    fn peak(out: &[i16]) -> f32 {
        out.iter().map(|v| f32::from(*v).abs() / 32_767.0).fold(0.0, f32::max)
    }

    #[test]
    fn the_player_s_volume_is_what_is_heard_and_changes_while_it_plays() {
        let mut m = Mixer { voices: vec![voice(&loud(), Family::Voices)], held: 1.0 };
        let mut out = [0i16; BLOCK * 2];
        m.mix(&mut out, |_| 1.0);
        let whole = peak(&out);
        m.mix(&mut out, |_| 0.5);
        assert!((peak(&out) / whole - 0.5).abs() < 0.02);
        m.mix(&mut out, |_| 0.0);
        assert_eq!(peak(&out), 0.0);
    }

    #[test]
    fn many_at_once_never_saturate_and_a_volley_gives_way_to_itself() {
        let mut m = Mixer { voices: Vec::new(), held: 1.0 };
        for _ in 0..10 {
            for f in Family::ALL {
                m.add(voice(&loud(), f));
            }
        }
        assert!(m.voices.len() <= MOST);
        let mut out = [0i16; BLOCK * 2];
        for _ in 0..40 {
            m.mix(&mut out, |_| 1.5);
            assert!(peak(&out) <= CEILING + 0.001);
        }
        let (mut m, one) = (Mixer { voices: Vec::new(), held: 1.0 }, loud());
        (0..12).for_each(|_| m.add(voice(&one, Family::Impacts)));
        assert_eq!(m.voices.iter().filter(|v| !v.cut).count(), MOST_ALIKE);
        (0..4).for_each(|_| m.mix(&mut out, |_| 1.0));
        assert_eq!(m.voices.len(), MOST_ALIKE, "the others faded");
    }

    #[test]
    fn the_other_one_is_heard_from_where_it_is() {
        assert_eq!((heard_from(0.0), heard_from(4.0)), (1.0, 1.0));
        assert!((heard_from(27.0) - 0.665).abs() < 0.01 && heard_from(500.0) == 0.33);
    }

    #[test]
    fn a_channel_taken_by_another_sound_lets_the_first_fade() {
        static CHANNEL: AtomicU32 = AtomicU32::new(7);
        let mut m = Mixer { voices: vec![Voice { channel: Some((&CHANNEL, 7)), round: true, ..voice(&loud(), Family::Charge) }], held: 1.0 };
        let mut out = [0i16; BLOCK * 2];
        (0..300).for_each(|_| m.mix(&mut out, |_| 1.0));
        assert_eq!(m.voices.len(), 1, "round and round");
        CHANNEL.store(0, Ordering::Relaxed);
        (0..4).for_each(|_| m.mix(&mut out, |_| 1.0));
        assert!(m.voices.is_empty());
    }

    /// A file at full scale and a quiet one come out as loud as their family.
    #[test]
    fn a_family_is_even() {
        let l = loud().loud;
        for f in Family::ALL {
            assert!((l + 20.0 * even(l, f, 1.0).log10() - level(f)).abs() < 0.1);
            let q = level(f) - 6.0;
            assert!((q + 20.0 * even(q, f, 2.6).log10() - level(f)).abs() < 0.1);
            assert_eq!(even(q, f, 1.0), 1.0, "an effect is never raised");
        }
    }

    /// What a fight would put out, from the player's files, when `LARP_GOKU_MIX` says where to write it (a WAV) and
    /// `LARP_GOKU_MIX_PLAN` what is in it ("ms family file" a line).
    #[test]
    fn a_mix_is_written_when_asked() {
        let Some(to) = std::env::var_os("LARP_GOKU_MIX") else { return };
        let plan = std::env::var("LARP_GOKU_MIX_PLAN").unwrap();
        let mut plan: Vec<(u64, Family, Arc<Wav>)> = plan
            .lines()
            .map(|l| {
                let w: Vec<&str> = l.splitn(3, ' ').collect();
                (w[0].parse().unwrap(), Family::named(w[1]).unwrap(), Arc::new(read_wav(&std::fs::read(w[2]).unwrap()).unwrap()))
            })
            .collect();
        plan.sort_by_key(|p| p.0);
        let (last, mut all, mut m) = (plan.last().unwrap().0 + 3_000, Vec::new(), Mixer { voices: Vec::new(), held: 1.0 });
        for block in 0..last / 10 {
            while plan.first().is_some_and(|p| p.0 <= block * 10) {
                let (_, f, w) = plan.remove(0);
                m.add(Voice { gain: even(w.loud, f, 1.5), ..voice(&w, f) });
            }
            let mut out = [0i16; BLOCK * 2];
            m.mix(&mut out, prefs::gain);
            all.extend(out);
        }
        let mut b = wav_bytes(1, 2, &all);
        b[24..28].copy_from_slice(&RATE.to_le_bytes());
        b[28..32].copy_from_slice(&(RATE * 4).to_le_bytes());
        std::fs::write(to, b).unwrap();
    }
}
