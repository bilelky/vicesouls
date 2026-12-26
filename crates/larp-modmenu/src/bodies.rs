//! LOCAL (VICE SOULS, 14/12/2026, docs/custom/STORM_COMBAT_ARCHITECTURE.md): the bodies a fighter calls that are not himself (a
//! summon, a guardian): their own model and their own movements, by the helper's name in his moveset, read from
//! `characters\<who>\bodies.toml`. One that is not there is drawn as its caller is.

use crate::fighters::{self, FIGHTERS};
use std::path::PathBuf;
use std::sync::OnceLock;

/// Among the props, from this one on: so many for each of [`FIGHTERS`].
pub const FIRST: u32 = 700;
const EACH: u32 = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    /// The helper's name in the moveset.
    pub kind: String,
    /// Its model, in `models\bt3`.
    file: String,
    /// What names its clips: `gk_<style>_<what>`.
    pub style: String,
}

pub fn parse(text: &str) -> Result<Vec<Own>, String> {
    let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    if t.get("schema").and_then(|v| v.as_integer()) != Some(1) {
        return Err("schema: 1 is the one known".into());
    }
    let mut all = Vec::new();
    for (kind, b) in t.get("body").and_then(|v| v.as_table()).into_iter().flatten() {
        let word = |k: &str| b.get(k).and_then(|v| v.as_str()).filter(|n| !n.is_empty() && !n.contains(['/', '\\', ':', '.'])).map(str::to_owned).ok_or_else(|| format!("body.{kind}.{k}"));
        all.push(Own { kind: kind.clone(), file: word("file")?, style: word("style")? });
    }
    if all.len() > EACH as usize { Err(format!("more than {EACH} bodies")) } else { Ok(all) }
}

fn all(who: usize) -> &'static [Own] {
    static READ: [OnceLock<Vec<Own>>; FIGHTERS.len()] = [const { OnceLock::new() }; FIGHTERS.len()];
    READ[who].get_or_init(|| {
        let Some(path) = FIGHTERS[who].part("bodies.toml").filter(|p| p.is_file()) else { return Vec::new() };
        std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| parse(&t)).unwrap_or_else(|why| {
            tracing::warn!(path = %path.display(), %why, "mod menu: the bodies he calls are drawn as he is");
            Vec::new()
        })
    })
}

/// What `kind` called by form `form`'s fighter is, with its number among the props, when its model is there.
pub fn of(form: usize, kind: &str) -> Option<(u32, &'static Own)> {
    let who = fighters::of(form).at();
    let k = all(who).iter().position(|o| o.kind == kind)?;
    let index = FIRST + who as u32 * EACH + k as u32;
    path(index).map(|_| (index, &all(who)[k]))
}

/// The file of prop `index`, when it is one of these.
pub fn path(index: u32) -> Option<PathBuf> {
    let k = index.checked_sub(FIRST)?;
    let who = (k / EACH) as usize;
    let own = all((who < FIGHTERS.len()).then_some(who)?).get((k % EACH) as usize)?;
    FIGHTERS[who].part("models").map(|m| m.join("bt3").join(format!("{}.vmdl", own.file))).filter(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_of_its_own_is_a_model_and_its_movements() {
        let text = "schema = 1\n[body.toad]\nfile = \"toad\"\nstyle = \"toad\"\n";
        assert_eq!(parse(text).unwrap(), [Own { kind: "toad".into(), file: "toad".into(), style: "toad".into() }]);
        assert!(parse(&text.replace("file = \"toad\"", "file = \"../toad\"")).is_err() && parse("schema = 2").is_err());
        assert!(FIRST + FIGHTERS.len() as u32 * EACH <= crate::props::LOOKS && crate::held::FIRST + FIGHTERS.len() as u32 * 16 <= FIRST);
        assert!(of(0, "nobody").is_none() && path(FIRST + 7).is_none());
    }
}
