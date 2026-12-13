//! LOCAL (VICE SOULS, 12/12/2026): what changes with GOKU's form: his guard, his KAMEHAMEHAs, his moveset. Read from
//! local files beside his models (`characters\goku\forms.toml` and `moves\`), made from the player's own game by
//! tools/providers/bt3_forms.py; the repository holds none of their numbers. Without them everything is as before: the
//! validated KAMEHAMEHA, the plugin's own KI BLAST and COMBO. A file gone wrong is said once and left.

use crate::remote::Cost;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The forms' names in the file, in the order of `features::GOKU_FORMS`.
pub const KEYS: [&str; 9] = ["base", "ssj", "ssj2", "ssj3", "ssj4", "god", "blue", "ui", "mui"];

/// A KAMEHAMEHA of a form.
#[derive(Clone, Debug, PartialEq)]
pub struct Beam {
    /// Its five clips: `<clips>_stance`, `_charge`, `_thrust`, `_beam`, `_recover`.
    pub clips: [String; 5],
    /// Charged while the button is held; else it goes by itself after `charge_ms`.
    pub held: bool,
    pub charge_ms: u64,
    /// What a whole charge multiplies its damage by.
    pub full_scale: f32,
    pub beam_ms: u64,
    /// Metres a second, the beam's head and those it throws.
    pub speed: f32,
    pub push: f32,
    pub damage: f32,
    /// He appears before his target, then it goes.
    pub warp: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    /// Whose guard, KAMEHAMEHA and moves these are (a form the source game has not takes another's, as they are).
    pub style: String,
    pub guard: String,
    pub hover: String,
    pub kame: Option<Beam>,
    pub superkame: Option<Beam>,
    pub instant: Option<Beam>,
    /// Metres a second he flies at, and when he dashes (0: not said).
    pub fly: f32,
    pub dash: f32,
    /// The moveset's file.
    pub moves: PathBuf,
    /// What the techniques the adapter does itself cost (by name: `kame`, `spirit_bomb`...); one not named is free.
    pub costs: Vec<(String, Cost)>,
}

impl Form {
    pub fn cost(&self, of: &str) -> Cost {
        self.costs.iter().find(|c| c.0 == of).map_or(Cost::default(), |c| c.1)
    }
}

#[derive(Debug)]
pub struct Forms {
    pub forms: [Option<Arc<Form>>; KEYS.len()],
    /// A passer-by's whole health, in the moves' points.
    pub npc_points: f32,
}

const PARTS: [&str; 5] = ["stance", "charge", "thrust", "beam", "recover"];

fn beam(t: &toml::Table, key: &str) -> Result<Option<Beam>, String> {
    let Some(b) = t.get(key) else { return Ok(None) };
    let b = b.as_table().ok_or_else(|| format!("{key}: not a table"))?;
    let number = |k: &str, least: f32, most: f32| -> Result<f32, String> {
        let v = b.get(k).and_then(|v| v.as_float().map(|f| f as f32).or(v.as_integer().map(|i| i as f32))).ok_or_else(|| format!("{key}.{k}: not a number"))?;
        if (least..=most).contains(&v) { Ok(v) } else { Err(format!("{key}.{k}: {v}")) }
    };
    let clips = b.get("clips").and_then(|v| v.as_str()).ok_or_else(|| format!("{key}.clips"))?;
    Ok(Some(Beam {
        clips: PARTS.map(|p| format!("{clips}_{p}")),
        held: b.get("held").and_then(|v| v.as_bool()).unwrap_or(true),
        charge_ms: number("charge_ms", 0.0, 20_000.0)? as u64,
        full_scale: number("full_scale", 1.0, 10.0)?,
        beam_ms: number("beam_ms", 100.0, 20_000.0)? as u64,
        speed: number("speed", 5.0, 1_000.0)?,
        push: number("push", 0.0, 200.0)?,
        damage: number("damage", 0.0, 1.0e6)?,
        warp: b.get("warp").and_then(|v| v.as_bool()).unwrap_or(false),
    }))
}

pub fn parse(text: &str, folder: &Path) -> Result<Forms, String> {
    let doc: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    if doc.get("schema").and_then(|v| v.as_integer()) != Some(1) {
        return Err("schema: 1 is the one known".into());
    }
    let npc_points = doc.get("adapt").and_then(|a| a.get("npc_points")).and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64))).unwrap_or(3_000.0) as f32;
    let all = doc.get("form").and_then(|v| v.as_table()).ok_or("no [form]")?;
    let mut forms = [const { None }; KEYS.len()];
    for (slot, key) in forms.iter_mut().zip(KEYS) {
        let Some(t) = all.get(key).and_then(|v| v.as_table()) else { continue };
        let text = |k: &str| t.get(k).and_then(|v| v.as_str()).map(str::to_owned).ok_or_else(|| format!("[form.{key}] {k}"));
        let of = |k: &str| beam(t, k).map_err(|e| format!("[form.{key}] {e}"));
        let moves = text("moves")?;
        // A name under the folder, nothing else.
        if moves.contains("..") || moves.contains(':') || moves.starts_with(['/', '\\']) {
            return Err(format!("[form.{key}] moves = {moves}"));
        }
        let speed = |k: &str| t.get(k).and_then(|v| v.as_float()).filter(|v| (1.0..=500.0).contains(v)).unwrap_or(0.0) as f32;
        let mut costs = Vec::new();
        for (name, c) in t.get("costs").and_then(|v| v.as_table()).into_iter().flatten() {
            let of = |k: &str, most: f64| match c.get(k).map(|v| v.as_float().or(v.as_integer().map(|i| i as f64))) {
                None => Ok(0.0),
                Some(Some(v)) if (0.0..=most).contains(&v) => Ok(v as f32),
                _ => Err(format!("[form.{key}] costs.{name}.{k}")),
            };
            costs.push((name.clone(), Cost { energy: of("ki", 1.0e7)?, stocks: of("stocks", 12.0)?, powered: c.get("powered").and_then(|v| v.as_bool()).unwrap_or(false) }));
        }
        *slot = Some(Arc::new(Form { costs, fly: speed("fly"), dash: speed("dash"), style: text("style")?, guard: text("guard")?, hover: text("hover")?, kame: of("kame")?, superkame: of("superkame")?, instant: of("instant")?, moves: folder.join(moves) }));
    }
    Ok(Forms { forms, npc_points: npc_points.clamp(1.0, 1.0e6) })
}

static FORMS: OnceLock<Option<Forms>> = OnceLock::new();

pub fn all() -> Option<&'static Forms> {
    FORMS
        .get_or_init(|| {
            let folder = crate::clips::goku_folder()?.parent()?.to_path_buf();
            let path = folder.join("forms.toml");
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(_) => {
                    tracing::info!(path = %path.display(), "mod menu: GOKU, no forms file: every form has the base moves");
                    return None;
                }
            };
            match parse(&text, &folder) {
                Ok(f) => {
                    let styles: Vec<&str> = f.forms.iter().map(|f| f.as_ref().map_or("-", |f| f.style.as_str())).collect();
                    tracing::info!(?styles, npc_points = f.npc_points, "mod menu: GOKU, forms read");
                    Some(f)
                }
                Err(why) => {
                    tracing::warn!(%why, "mod menu: GOKU, forms file not sound: every form has the base moves");
                    None
                }
            }
        })
        .as_ref()
}

/// GOKU's form `i`.
pub fn form(i: usize) -> Option<Arc<Form>> {
    all()?.forms.get(i)?.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
schema = 1
[adapt]
npc_points = 2000
[form.base]
style = "base"
moves = "moves/base.toml"
guard = "gk_base_guard"
hover = "gk_base_hover"
costs = { kame = { ki = 600 }, spirit_bomb = { ki = 1000.0, stocks = 1, powered = true } }
kame = { clips = "gk_kame", held = true, charge_ms = 2000, full_scale = 1.5, beam_ms = 2000, speed = 100, push = 20.0, damage = 6000, warp = false }
[form.blue]
style = "ssj"
moves = "moves/ssj.toml"
guard = "gk_ssj_guard"
hover = "gk_ssj_hover"
"#;

    #[test]
    fn forms_read_and_a_wrong_file_says_why() {
        let f = parse(FILE, Path::new("X")).unwrap();
        assert_eq!(f.npc_points, 2_000.0);
        let base = f.forms[0].as_ref().unwrap();
        assert_eq!(base.kame.as_ref().unwrap().clips[2], "gk_kame_thrust");
        assert_eq!(base.cost("spirit_bomb"), Cost { energy: 1000.0, stocks: 1.0, powered: true });
        assert_eq!((base.cost("kame").energy, base.cost("kiai")), (600.0, Cost::default()));
        assert_eq!((base.moves.clone(), &base.instant), (Path::new("X").join("moves/base.toml"), &None));
        assert!(f.forms[1].is_none() && f.forms[6].as_ref().unwrap().style == "ssj");
        for (from, to) in [("schema = 1", "schema = 3"), ("ki = 600", "ki = -1"), ("speed = 100", "speed = -4"), ("moves/base.toml", "../x"), ("guard = \"gk_base_guard\"", ""), ("[form.base]", "[form")] {
            assert!(parse(&FILE.replace(from, to), Path::new("X")).is_err(), "{to}");
        }
        assert_eq!(KEYS.len(), crate::features::GOKU_FORMS.len());
    }

    /// The player's own files, when `LARP_GOKU_ANIMS` names his clips: every clip a form names is there and sound.
    #[test]
    fn the_player_s_forms_have_their_clips() {
        if std::env::var_os("LARP_GOKU_ANIMS").is_none() {
            return;
        }
        let Some(all) = all() else { return };
        for (key, f) in KEYS.iter().zip(&all.forms) {
            let f = f.as_ref().unwrap_or_else(|| panic!("{key}"));
            assert!(f.moves.is_file(), "{:?}", f.moves);
            let beams = [&f.kame, &f.superkame, &f.instant];
            for c in beams.iter().copied().flatten().flat_map(|b| &b.clips).chain([&f.guard, &f.hover]) {
                assert!(crate::clips::clip(c).is_some(), "{key}: {c}");
            }
            let moves: toml::Table = std::fs::read_to_string(&f.moves).unwrap().parse().unwrap();
            for (name, a) in moves["action"].as_table().unwrap() {
                let mut clips: Vec<&str> = vec![a["clip"].as_str().unwrap()];
                clips.extend(a.get("clips_by_pitch").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()));
                for c in clips {
                    let c = format!("gk_{}_{c}", f.style);
                    let clip = crate::clips::clip(&c).unwrap_or_else(|| panic!("{key} {name}: {c}"));
                    assert!(clip.rotations.is_some());
                    // His guard goes round and round: an action may hold it as long as it wants, and the raised
                    // arms are kept as they are. The dash at someone leaves its wind-up early.
                    if a["clip"].as_str() == Some("homing_start") {
                        assert!(clip.length() > (a["frames"].as_integer().unwrap() as f32 * 1000.0 / 60.0) as u64, "{key} {name}");
                    } else if a["frames"].as_integer() == Some(30_000) {
                        assert!(a.get("guards").is_some(), "{key} {name}");
                    } else if let Some(gone) = a.get("events").and_then(|v| v.as_array()).filter(|e| e.iter().any(|e| e["do"].as_str() == Some("blink"))).into_iter().flatten().find(|e| e["do"].as_str() == Some("leave")) {
                        // He leaves at his gesture's end; what is left of the action passes out of sight.
                        assert_eq!(clip.length(), (gone["at"].as_integer().unwrap() as f32 * 1000.0 / 60.0) as u64, "{key} {name}");
                    } else if a.get("loop").is_none() && a["clip"].as_str() != Some("guard") {
                        assert_eq!(clip.length(), (a["frames"].as_integer().unwrap() as f32 * 1000.0 / 60.0) as u64, "{key} {name}");
                    }
                }
            }
        }
    }
}
