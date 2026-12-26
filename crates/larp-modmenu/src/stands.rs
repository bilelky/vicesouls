//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/JOJO_IMPLEMENTATION.md): a fighter's Stand: a second body of his, with its own
//! model, its own movements and its own place, never hung on one of his joints. What each of his movements has it do, and
//! where, is read from `characters\<who>\stand.toml` (tools/providers/cc2_forms.py, from the player's own files).
//! Who shows it, and when, is the game adapter's.

use crate::fighters::{self, FIGHTERS};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Where it is at a time of its user's movement: seconds, then metres to his right, before him, up.
type Step = [f32; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Stand {
    pub name: String,
    /// What names its clips: `gk_<style>_<what>`.
    pub style: String,
    /// Its model, in `models\bt3`.
    pub file: String,
    /// How far from him it may go for someone (metres).
    pub range: f32,
    /// Where it is when it is there and does nothing.
    pub rest: [f32; 3],
    /// What it does with each of his movements, by the name of it; nothing said of where: it stays at rest.
    plays: HashMap<String, Vec<Step>>,
    /// Those of a scene: it is where the source has it at each picture, whoever is there, as its user faces.
    scenes: HashSet<String>,
}

impl Stand {
    pub fn parse(text: &str) -> Result<Stand, String> {
        let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        if t.get("schema").and_then(|v| v.as_integer()) != Some(1) {
            return Err("schema: 1 is the one known".into());
        }
        let text = |k: &str| t.get(k).and_then(|v| v.as_str()).map(str::to_owned).ok_or_else(|| format!("{k}: no text"));
        let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|i| i as f64)).map(|f| f as f32).filter(|f| f.is_finite() && f.abs() <= 600.0);
        let row = |v: &toml::Value| -> Option<Vec<f32>> { v.as_array()?.iter().map(number).collect() };
        let file = text("file")?;
        if file.contains(['/', '\\', ':']) || file.contains("..") {
            return Err(format!("file = {file}"));
        }
        let rest = t.get("rest").and_then(row).and_then(|r| r.try_into().ok()).ok_or("rest: three numbers")?;
        let range = t.get("range").and_then(number).filter(|r| (0.5..=60.0).contains(r)).ok_or("range: metres")?;
        let (mut plays, mut scenes) = (HashMap::new(), HashSet::new());
        for (what, p) in t.get("plays").and_then(|v| v.as_table()).ok_or("no [plays]")? {
            let steps: Option<Vec<Step>> = p.get("at").and_then(|v| v.as_array()).into_iter().flatten().map(|s| row(s)?.try_into().ok()).collect();
            let steps = steps.filter(|s| s.windows(2).all(|w| w[0][0] <= w[1][0])).ok_or_else(|| format!("plays.{what}.at"))?;
            if p.get("scene").and_then(|v| v.as_bool()) == Some(true) && !steps.is_empty() {
                scenes.insert(what.clone());
            }
            plays.insert(what.clone(), steps);
        }
        Ok(Stand { name: text("name")?, style: text("style")?, file, range, rest, plays, scenes })
    }

    /// It has a movement of its own beside his `what`.
    pub fn plays(&self, what: &str) -> bool {
        self.plays.contains_key(what)
    }

    /// It leaves its rest for `what`: a blow of its own, a guard.
    pub fn acts(&self, what: &str) -> bool {
        self.plays.get(what).is_some_and(|s| !s.is_empty())
    }

    /// `what` is a scene's: its place is the source's.
    pub fn placed(&self, what: &str) -> bool {
        self.scenes.contains(what)
    }

    /// Where it is `ms` into his `what` (right, before him, up).
    pub fn at(&self, what: &str, ms: f32) -> [f32; 3] {
        let Some(steps) = self.plays.get(what).filter(|s| !s.is_empty()) else { return self.rest };
        let s = ms / 1000.0;
        let place = |p: &Step| [p[1], p[2], p[3]];
        let next = steps.iter().position(|p| p[0] > s);
        match next {
            Some(0) => place(&steps[0]),
            None => place(&steps[steps.len() - 1]),
            Some(i) => {
                let (a, b) = (&steps[i - 1], &steps[i]);
                let k = (s - a[0]) / (b[0] - a[0]).max(1.0e-4);
                // Off and there without a jerk.
                let k = if self.placed(what) { k } else { k * k * (3.0 - 2.0 * k) };
                std::array::from_fn(|c| a[c + 1] + (b[c + 1] - a[c + 1]) * k)
            }
        }
    }

    /// As [`Self::at`], going for someone `far` metres before him: as far as its blow asks and it can.
    pub fn toward(&self, what: &str, ms: f32, far: Option<f32>, reach: f32) -> [f32; 3] {
        let mut p = self.at(what, ms);
        let Some(steps) = self.plays.get(what).filter(|_| !self.placed(what)) else { return p };
        let most = steps.iter().map(|s| s[2]).fold(0.0, f32::max);
        if let Some(far) = far.filter(|_| most > 0.3 && p[1] > 0.0) {
            let to = (far - reach).clamp(most.min(0.4), self.range.max(most));
            p[1] *= to / most;
        }
        p
    }
}

/// The Stand of form `i`'s fighter, if he has one and its files are there.
pub fn of(form: usize) -> Option<&'static Stand> {
    static READ: [OnceLock<Option<Stand>>; FIGHTERS.len()] = [const { OnceLock::new() }; FIGHTERS.len()];
    let who = fighters::of(form);
    who.stand?;
    let at = FIGHTERS.iter().position(|f| f == who)?;
    READ[at]
        .get_or_init(|| {
            let path = who.part("stand.toml")?;
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Stand::parse(&t)) {
                Ok(s) if Some(s.style.as_str()) == who.stand => Some(s),
                Ok(s) => {
                    tracing::warn!(who = who.name, style = s.style, "mod menu: the Stand's file is another's");
                    None
                }
                Err(why) => {
                    tracing::warn!(who = who.name, path = %path.display(), %why, "mod menu: no Stand");
                    None
                }
            }
        })
        .as_ref()
}

/// Its model's file.
pub(crate) fn model_path(form: usize) -> Option<std::path::PathBuf> {
    let path = fighters::of(form).part("models")?.join("bt3").join(format!("{}.vmdl", of(form)?.file));
    path.is_file().then_some(path)
}

/// What draws it ([`crate::scene::Scene::puppets`]).
pub fn model(form: usize) -> Option<u32> {
    model_path(form)?;
    Some(crate::props::LOOKS + crate::features::stand_look(form) as u32)
}

/// Its nodes; the player's, the other's.
pub(crate) fn his() -> Option<std::sync::Arc<crate::nodes::Nodes>> {
    crate::nodes::of(&model_path(crate::features::goku_form())?)
}

pub(crate) fn its() -> Option<std::sync::Arc<crate::nodes::Nodes>> {
    crate::nodes::of(&model_path(crate::battle::form())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "schema = 1\nname = \"A\"\nstyle = \"a\"\nfile = \"a\"\nrange = 2.0\nrest = [-0.5, -0.6, 0.1]\n[plays]\nguard = {}\nblow = { at = [[0, -0.5, -0.6, 0.1], [0.2, 0, 0.8, 0], [1, 0, 0.8, 0], [1.2, -0.5, -0.6, 0.1]] }\n";

    #[test]
    fn in_a_scene_it_is_where_the_scene_has_it() {
        let s = Stand::parse(&FILE.replace("blow = {", "blow = { scene = true,")).unwrap();
        assert!(s.placed("blow") && s.acts("blow") && !s.placed("guard"));
        // Straight from one picture to the next, and no farther for someone who is far.
        assert!((s.toward("blow", 50.0, Some(30.0), 1.0)[1] - (-0.6 + 1.4 * 0.25)).abs() < 1.0e-5);
        assert!(!Stand::parse(FILE).unwrap().placed("blow"));
    }

    #[test]
    fn it_leaves_its_rest_and_comes_back() {
        let s = Stand::parse(FILE).unwrap();
        assert!(s.plays("guard") && !s.acts("guard") && s.acts("blow") && !s.plays("walk"));
        assert_eq!((s.at("guard", 500.0), s.at("walk", 0.0), s.at("blow", 0.0)), (s.rest, s.rest, s.rest));
        assert_eq!((s.at("blow", 500.0), s.at("blow", 9_000.0)), ([0.0, 0.8, 0.0], s.rest));
        // For someone far it goes as far as it can, for someone near it stays near; never past its range.
        assert!((s.toward("blow", 500.0, Some(2.5), 1.0)[1] - 1.5).abs() < 1.0e-5);
        assert!((s.toward("blow", 500.0, Some(30.0), 1.0)[1] - 2.0).abs() < 1.0e-5);
        assert!((s.toward("blow", 500.0, Some(0.5), 1.0)[1] - 0.4).abs() < 1.0e-5);
        assert_eq!(s.toward("blow", 500.0, None, 1.0)[1], 0.8);
        for (from, to) in [("schema = 1", "schema = 2"), ("range = 2.0", "range = 900"), ("file = \"a\"", "file = \"../a\""), ("[0.2, 0,", "[5, 0,"), ("rest = [-0.5, -0.6, 0.1]", "rest = [1]")] {
            assert!(Stand::parse(&FILE.replace(from, to)).is_err(), "{to}");
        }
    }
}
