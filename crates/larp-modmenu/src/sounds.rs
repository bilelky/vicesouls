//! LOCAL (VICE SOULS, 12/12/2026, docs/custom/BT3_SONS.md): whose sounds GOKU has. A private folder beside his models
//! (`characters\\goku\\voices\\sounds.toml`) may say which file answers each moment ("charge_loop", "kame_cry"...), for
//! which form, how long after the start of its gesture; it is made from the player's own game and never published.
//! Without it the plugin's own sounds play as before. With it, a voice the folder does not have in the language asked is
//! silence, never another language's nor the plugin's own (the player, 12/12: "toutes les voix de Goku en japonais").
//! Nothing here plays anything.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::prefs::Family;

#[derive(Clone, Debug, PartialEq)]
struct Sound {
    /// Under the folder; `{style}` the form's, `{lang}` the language.
    files: Vec<String>,
    gain: f32,
    family: Family,
    /// The forms that have it (none: all of them).
    styles: Vec<String>,
    /// Milliseconds after its gesture began, and for the forms whose own differ.
    after: u64,
    after_in: HashMap<String, u64>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Pack(HashMap<String, Sound>);

/// The list read, and what in it is not sound: that moment alone is silent, the others are heard all the same (12/12: one
/// line the reader did not take made the whole of it refused, and a session went by with none of the player's sounds).
fn parse(text: &str) -> Result<(Pack, Vec<String>), String> {
    let doc: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    if doc.get("schema").and_then(|v| v.as_integer()) != Some(2) {
        return Err("schema: 2 is the one known".into());
    }
    let mut all = HashMap::new();
    let mut wrong = Vec::new();
    for (role, t) in doc.get("sound").and_then(|v| v.as_table()).ok_or("no [sound]")? {
        match one(role, t) {
            Ok(s) => {
                all.insert(role.clone(), s);
            }
            Err(why) => wrong.push(format!("[sound.{role}] {why}")),
        }
    }
    Ok((Pack(all), wrong))
}

fn one(role: &str, t: &toml::Value) -> Result<Sound, &'static str> {
    let words = |t: &toml::Value, key: &str| -> Vec<String> { t.get(key).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_owned).collect() };
    let ms = |v: &toml::Value| v.as_integer().filter(|n| (0..=10_000).contains(n)).map(|n| n as u64);
    {
        let files = words(t, "files");
        // Names under the folder, nothing else.
        let sound = |f: &String| f.ends_with(".wav") && !f.contains(':') && Path::new(f).components().all(|c| matches!(c, Component::Normal(_)));
        if files.is_empty() || !files.iter().all(sound) {
            return Err("files");
        }
        let family = t.get("family").and_then(|v| v.as_str()).and_then(Family::named).ok_or("family")?;
        // Who speaks has a language. The rest may have one: a technique's own sounds are in the bank of whoever does it.
        if (family.speaks() || speaks(role)) && files.iter().any(|f| !f.contains("{lang}")) {
            return Err("a voice without its language");
        }
        let gain = t.get("gain").and_then(|v| v.as_float()).unwrap_or(1.0) as f32;
        let after_in = t.get("after_in").and_then(|v| v.as_table()).into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), ms(v)?))).collect();
        let after = t.get("after").and_then(ms).unwrap_or(0);
        Ok(Sound { files, gain: gain.clamp(0.0, 1.0), family, styles: words(t, "styles"), after, after_in })
    }
}

/// A file that answers a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub gain: f32,
    pub family: Family,
    /// Milliseconds after its gesture began.
    pub after: u64,
    /// The moment it really is (another technique's when the one asked has none of its own).
    pub role: String,
}

/// What answers a moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    File(Found),
    /// Nothing is to be heard: the voice asked is not there in that language, or his game has no sound for that moment.
    Silence,
    /// The plugin's own sound: the player has none of his own, or asked for the plugin's.
    Ours,
}

/// Every moment the plugin asks a sound for, beside those the movesets name themselves.
#[cfg(test)]
pub const ROLES: [&str; 55] = [
    "technique_start", "kame_gather", "kame_cry", "kame_beam", "superkame_gather", "superkame_cry", "superkame_beam", "instant_gather", "instant_cry", "instant_beam",
    "spirit_bomb_line", "spirit_bomb_throw_line", "explosion", "explosion_small", "explosion_big", "charge_start", "charge_loop", "charge_cry", "max_power", "max_power_line", "ki_shot",
    "ki_shot_cry", "charged_shot_start", "charged_shot_line", "swing", "swing_heavy", "hit", "hit_heavy", "hit_lift", "hit_slam", "attack_cry", "guarded", "guarded_heavy", "hurt_cry",
    "hurt_heavy_cry", "vanish", "vanish_line", "step", "dash", "dash_line", "flight_up", "flight_down", "flight_fast", "landing", "landing_heavy", "recover", "transform_start",
    "transform_cry", "transform_done", "transform_line", "power_down", "hop",
    // The name of a beam said in its stance, not as the hands go (VEGETA's FINAL FLASH).
    "kame_call", "superkame_call", "instant_call",
];

/// The moments that are somebody's voice, whoever makes the sound.
fn speaks(role: &str) -> bool {
    role.ends_with("_cry") || role.ends_with("_line") || role.ends_with("_call")
}

/// The sound for `role` in `style`: its own, else (another KAMEHAMEHA) the form's first one's.
fn pick<'a>(pack: &'a Pack, role: &str, style: &str) -> Option<(String, &'a Sound)> {
    let has = |role: &str| pack.0.get_key_value(role).filter(|(_, s)| s.styles.is_empty() || s.styles.iter().any(|x| x == style)).map(|(k, s)| (k.clone(), s));
    // A barrage's blows are its blows, when nothing of their own is said.
    has(if role == "hit_barrage" && !pack.0.contains_key(role) { "hit" } else { role }).or_else(|| {
        let (beam, part) = role.split_once('_').filter(|r| matches!(r.0, "superkame" | "instant"))?;
        // Said already, in its stance.
        if part == "cry" && has(&format!("{beam}_call")).is_some() {
            return None;
        }
        has(&format!("kame_{part}"))
    })
}

fn answer(folder: &Path, pack: &Pack, role: &str, style: &str, lang: &str, turn: usize) -> Answer {
    // Never one of the plugin's among his (the player, 12/12: "j'ai toujours les anciens des fois").
    let Some((role, s)) = pick(pack, role, style) else { return Answer::Silence };
    let path = folder.join(s.files[turn % s.files.len()].replace("{style}", style).replace("{lang}", lang));
    if !path.is_file() {
        return Answer::Silence;
    }
    let after = s.after_in.get(style).copied().unwrap_or(s.after);
    Answer::File(Found { path, gain: s.gain, family: s.family, after, role })
}

/// The player's own sounds for the fighter of that style, read once.
fn own(style: &str) -> Option<&'static (PathBuf, Pack)> {
    use crate::fighters::{FIGHTERS, of_style};
    static PACKS: [OnceLock<Option<(PathBuf, Pack)>>; FIGHTERS.len()] = [const { OnceLock::new() }; FIGHTERS.len()];
    let who = of_style(style);
    PACKS[FIGHTERS.iter().position(|f| f == who)?].get_or_init(|| {
        let folder = who.part("voices")?;
        let text = std::fs::read_to_string(folder.join("sounds.toml")).ok()?;
        match parse(&text) {
            Ok((p, wrong)) => {
                tracing::info!(moments = p.0.len(), who = who.name, "mod menu: the player's own sounds read");
                for why in wrong {
                    tracing::warn!(%why, who = who.name, "mod menu: a moment of the sounds file not taken: silent, the others play");
                }
                Some((folder, p))
            }
            Err(why) => {
                tracing::warn!(%why, who = who.name, "mod menu: sounds file not sound: the plugin's own play");
                None
            }
        }
    })
    .as_ref()
}

/// Whether the player's own sounds are there and wanted: then none of the plugin's own may be heard.
pub fn wanted() -> bool {
    crate::features::voices() != 0 && own(crate::fighters::form(crate::features::goku_form()).key).is_some()
}

/// What answers `role` for the form of `style`. Several files for one moment come in turn (never the same twice in a
/// row).
pub fn of(role: &str, style: &str) -> Answer {
    static TURNS: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);
    let lang = crate::features::voices();
    let Some((folder, pack)) = own(style).filter(|_| lang != 0) else { return Answer::Ours };
    let mut turns = TURNS.lock().unwrap_or_else(|e| e.into_inner());
    let turn = turns.get_or_insert_with(HashMap::new).entry(role.to_owned()).or_default();
    *turn += 1;
    answer(folder, pack, role, style, crate::features::VOICE_NAMES[lang], *turn)
}

/// When `role` is heard after its gesture began, if the player's own sounds say it.
pub fn after(role: &str, style: &str) -> Option<u64> {
    let (_, pack) = own(style).filter(|_| crate::features::voices() != 0)?;
    pick(pack, role, style).map(|(_, s)| s.after_in.get(style).copied().unwrap_or(s.after))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACK: &str = r#"
schema = 2
[sound.kame_cry]
files = ["{style}/{lang}/a.wav", "{style}/{lang}/b.wav"]
family = "voices"
gain = 0.5
after = 67
after_in = { ssj4 = 83 }
[sound.superkame_cry]
files = ["{style}/{lang}/c.wav"]
family = "voices"
styles = ["ssj2"]
[sound.hit]
files = ["common/hit.wav"]
family = "impacts"
"#;

    #[test]
    fn a_pack_reads_and_stays_in_its_folder() {
        let (p, wrong) = parse(PACK).unwrap();
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!((p.0["kame_cry"].gain, p.0["kame_cry"].after, p.0["hit"].family), (0.5, 67, Family::Impacts));
        for bad in ["..\\\\x.wav", "../x.wav", "C:/x.wav", "/x.wav", "x.exe", ""] {
            let (p, wrong) = parse(&format!("schema = 2\n[sound.hit]\nfamily = \"impacts\"\nfiles = [\"{bad}\"]\n")).unwrap();
            assert!(p.0.is_empty() && wrong.len() == 1, "{bad}");
        }
        assert_eq!(pick(&p, "hit_barrage", "ssj").map(|x| x.0).as_deref(), Some("hit"));
        assert!(parse("schema = 1\n[sound]\n").is_err());
        assert_eq!(parse("schema = 2\n[sound.kame_cry]\nfamily = \"voices\"\nfiles = [\"a.wav\"]\n").unwrap().1.len(), 1, "a voice says its language");
    }

    /// 12/12: a technique's explosion in the bank of the one who does it was refused, and every other sound with it.
    #[test]
    fn one_moment_refused_leaves_the_others() {
        let (p, wrong) = parse(&format!("{PACK}[sound.bad]\nfamily = \"nothing\"\nfiles = [\"a.wav\"]\n[sound.boom]\nfamily = \"explosions\"\nfiles = [\"{{style}}/{{lang}}/bank/056.wav\"]\n")).unwrap();
        assert_eq!((p.0.len(), wrong.len()), (4, 1), "{wrong:?}");
        assert!(p.0.contains_key("boom") && p.0.contains_key("hit"));
    }

    /// The list the player has, when `VICESOULS_VOICES` says which folder: all of it read, and every moment the plugin
    /// asks for answered in each of the nine forms, in Japanese, but the ones his game has no sound for.
    #[test]
    fn the_player_s_own_list_is_all_read_and_answers_every_moment() {
        let Some(folder) = std::env::var_os("VICESOULS_VOICES").map(PathBuf::from) else { return };
        let (p, wrong) = parse(&std::fs::read_to_string(folder.join("sounds.toml")).unwrap()).unwrap();
        assert!(wrong.is_empty(), "{wrong:?}");
        let mut silent = Vec::new();
        // Whose list it is, by what it names.
        let who = crate::fighters::FIGHTERS.iter().find(|f| folder.join(crate::fighters::FORMS[f.first].key).is_dir()).expect("somebody's");
        for role in ROLES {
            for style in who.range().map(|i| crate::fighters::FORMS[i].key) {
                for turn in 0..2 {
                    if answer(&folder, &p, role, style, "ja", turn) == Answer::Silence {
                        silent.push(format!("{role} {style}"));
                    }
                }
            }
        }
        silent.dedup();
        // What a Stand user does not do: GOKU's beams, ki shots and bombs.
        let beams = ["kame_", "superkame_", "instant_", "ki_shot", "charged_shot", "spirit_bomb"];
        silent.retain(|s| !who.costumes() || !beams.iter().any(|b| s.starts_with(b)));
        println!("{} moments, silent: {silent:?}", ROLES.len());
        assert!(!silent.iter().any(|s| !speaks(s.split(' ').next().unwrap()) && !s.starts_with("tech") && !s.starts_with("flight_loop")), "{silent:?}");
    }

    /// The player, 12/12: in Japanese, a voice that is missing is silence, never English nor the plugin's own.
    #[test]
    fn a_missing_voice_is_silence_never_another_language() {
        let folder = std::env::temp_dir().join(format!("goku-sounds-{}", std::process::id()));
        for f in ["ssj2/ja/c.wav", "ssj2/en/c.wav", "ssj2/en/a.wav", "ssj2/en/b.wav", "ssj/ja/a.wav", "ssj/ja/b.wav", "common/hit.wav"] {
            std::fs::create_dir_all(folder.join(f).parent().unwrap()).unwrap();
            std::fs::write(folder.join(f), b"").unwrap();
        }
        let (p, _) = parse(PACK).unwrap();
        let of = |role: &str, style: &str, lang: &str| match answer(&folder, &p, role, style, lang, 0) {
            Answer::File(f) => f.path.strip_prefix(&folder).unwrap().to_string_lossy().replace('\\', "/"),
            Answer::Silence => "silence".into(),
            Answer::Ours => "ours".into(),
        };
        assert_eq!(of("superkame_cry", "ssj2", "ja"), "ssj2/ja/c.wav");
        assert_eq!(of("superkame_cry", "ssj", "ja"), "ssj/ja/a.wav", "no SUPER of its own: the form's first one's");
        assert_eq!(of("kame_cry", "ssj2", "ja"), "silence", "there in English only");
        let (called, _) = parse(&format!("{PACK}[sound.superkame_call]\nfiles = [\"{{style}}/{{lang}}/d.wav\"]\nfamily = \"voices\"\nstyles = [\"ssj\"]\n")).unwrap();
        assert!(pick(&called, "superkame_cry", "ssj").is_none() && pick(&called, "superkame_call", "ssj").is_some(), "its name is said once");
        assert_eq!(of("spirit_bomb_line", "ssj", "ja"), "silence");
        assert_eq!(of("hit", "ssj", "ja"), "common/hit.wav");
        assert_eq!(of("boom", "ssj", "ja"), "silence", "none of the plugin's among his");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
