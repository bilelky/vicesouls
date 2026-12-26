//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/JOJO_IMPLEMENTATION.md): what a fighter holds, throws or rides: rigid models of
//! his own (`characters\<who>\props\*.vmdl`), and where each is while a movement of his runs, read from
//! `characters\<who>\props.toml` (tools/providers/cc2_things.py, from the player's own files). Drawn as the other rigid
//! models are ([`crate::props`]); who shows them, and when, is the game adapter's.

use crate::fighters::{self, FIGHTERS};
use crate::props::Placed;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Among the props, from this one on: so many for each of [`FIGHTERS`].
pub const FIRST: u32 = 500;
const EACH: u32 = 16;

/// At a time of the movement (seconds): where (metres to the right, ahead, over the ground), how turned (x, y, z, w).
type Step = [f32; 8];

/// A thing's way while a movement runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    file: u32,
    /// Told from the place the scene of two is told from; else from him.
    pub scene: bool,
    /// Shown between these two times (seconds).
    seen: [f32; 2],
    steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Things {
    files: Vec<String>,
    /// His shots shown as one of them, by their names in the moveset.
    thrown: HashMap<String, u32>,
    held: HashMap<String, Vec<Way>>,
}

fn rows(t: [f32; 4]) -> [[f32; 3]; 3] {
    let [x, y, z, w] = t;
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

impl Things {
    pub fn parse(text: &str) -> Result<Things, String> {
        let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        if t.get("schema").and_then(|v| v.as_integer()) != Some(1) {
            return Err("schema: 1 is the one known".into());
        }
        let mut out = Things::default();
        let mut file = |v: Option<&toml::Value>, whose: &str| -> Result<u32, String> {
            let name = v.and_then(|v| v.as_str()).filter(|n| !n.is_empty() && !n.contains(['/', '\\', ':', '.'])).ok_or_else(|| format!("{whose}: no file"))?;
            let at = out.files.iter().position(|f| f == name).unwrap_or_else(|| {
                out.files.push(name.to_owned());
                out.files.len() - 1
            });
            if at as u32 >= EACH { Err(format!("more than {EACH} things")) } else { Ok(at as u32) }
        };
        let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|i| i as f64)).map(|f| f as f32).filter(|f| f.is_finite() && f.abs() <= 600.0);
        let list = |v: Option<&toml::Value>| -> Option<Vec<f32>> { v?.as_array()?.iter().map(number).collect() };
        for (shot, v) in t.get("thrown").and_then(|v| v.as_table()).into_iter().flatten() {
            out.thrown.insert(shot.clone(), file(Some(v), shot)?);
        }
        for (what, p) in t.get("held").and_then(|v| v.as_table()).into_iter().flatten() {
            let its = file(p.get("file"), what)?;
            let seen = list(p.get("seen")).and_then(|s| s.try_into().ok()).ok_or_else(|| format!("held.{what}.seen"))?;
            let steps: Option<Vec<Step>> = p.get("steps").and_then(|v| v.as_array()).into_iter().flatten().map(|s| list(Some(s))?.try_into().ok()).collect();
            let steps = steps.filter(|s| !s.is_empty() && s.windows(2).all(|w| w[0][0] < w[1][0])).ok_or_else(|| format!("held.{what}.steps"))?;
            // "knives 2": one more while the same movement runs.
            let whose = what.split_once(' ').map_or(what.as_str(), |(w, _)| w);
            out.held.entry(whose.to_owned()).or_default().push(Way { file: its, scene: p.get("on").and_then(|v| v.as_str()) == Some("scene"), seen, steps });
        }
        Ok(out)
    }

    /// The thing that shot is.
    pub fn shot(&self, shot: &str) -> Option<u32> {
        self.thrown.get(shot).copied()
    }

    /// What he has while `what` runs.
    pub fn held(&self, what: &str) -> &[Way] {
        self.held.get(what).map_or(&[], |w| w.as_slice())
    }
}

impl Way {
    /// Where it is `ms` into the movement and how it is turned, while it is to be seen.
    fn at(&self, ms: f32) -> Option<([f32; 3], [f32; 4])> {
        let s = ms / 1000.0;
        if s < self.seen[0] || s > self.seen[1] {
            return None;
        }
        let place = |p: &Step| ([p[1], p[2], p[3]], [p[4], p[5], p[6], p[7]]);
        match self.steps.iter().position(|p| p[0] > s) {
            Some(0) => Some(place(&self.steps[0])),
            None => self.steps.last().map(place),
            Some(i) => {
                let (a, b) = (&self.steps[i - 1], &self.steps[i]);
                let k = (s - a[0]) / (b[0] - a[0]).max(1.0e-4);
                let m: Step = std::array::from_fn(|c| a[c] + (b[c] - a[c]) * k);
                let long = m[4..].iter().map(|v| v * v).sum::<f32>().sqrt().max(1.0e-6);
                Some(([m[1], m[2], m[3]], [m[4] / long, m[5] / long, m[6] / long, m[7] / long]))
            }
        }
    }

    /// The thing as the scene draws it: told from `from` (on the ground), ahead being `front` (flat).
    pub fn placed(&self, form: usize, ms: f32, from: [f32; 3], front: [f32; 3]) -> Option<Placed> {
        let (p, turn) = self.at(ms)?;
        let side = [front[1], -front[0]];
        let m = rows(turn);
        // Its right, ahead and up, each along his.
        let row = |a: f32, b: f32, at: f32| [a * m[0][0] + b * m[1][0], a * m[0][1] + b * m[1][1], a * m[0][2] + b * m[1][2], at + a * p[0] + b * p[1]];
        Some((index(form, self.file)?, [row(side[0], front[0], from[0]), row(side[1], front[1], from[1]), [m[2][0], m[2][1], m[2][2], from[2] + p[2]]]))
    }
}

fn index(form: usize, file: u32) -> Option<u32> {
    let who = fighters::of(form);
    Some(FIRST + FIGHTERS.iter().position(|f| f == who)? as u32 * EACH + file)
}

/// A thing in the air, its point the way it goes.
pub fn flying(form: usize, file: u32, at: [f32; 3], way: [f32; 3]) -> Option<Placed> {
    let [x, y, z] = way;
    let flat = x.hypot(y);
    if !(flat.is_finite() && z.is_finite()) || flat + z.abs() < 1.0e-4 {
        return None;
    }
    let side = if flat > 1.0e-4 { [y / flat, -x / flat, 0.0] } else { [1.0, 0.0, 0.0] };
    let long = (flat * flat + z * z).sqrt();
    let on = [x / long, y / long, z / long];
    let up = [side[1] * on[2] - side[2] * on[1], side[2] * on[0] - side[0] * on[2], side[0] * on[1] - side[1] * on[0]];
    Some((index(form, file)?, std::array::from_fn(|i| [side[i], on[i], up[i], at[i]])))
}

/// A thing put down at `at` (on the ground), its front the way `front` (flat) goes.
pub fn put(form: usize, file: u32, at: [f32; 3], front: [f32; 3]) -> Option<Placed> {
    let heading = (-front[0]).atan2(front[1]).to_degrees();
    heading.is_finite().then_some(crate::props::placed(index(form, file)?, at, heading, 1.0))
}

/// The things of form `i`'s fighter, if he has any.
pub fn of(form: usize) -> Option<&'static Things> {
    static READ: [OnceLock<Option<Things>>; FIGHTERS.len()] = [const { OnceLock::new() }; FIGHTERS.len()];
    let who = fighters::of(form);
    let at = FIGHTERS.iter().position(|f| f == who)?;
    READ[at]
        .get_or_init(|| {
            let path = who.part("props.toml").filter(|p| p.is_file())?;
            let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Things::parse(&t));
            read.inspect_err(|why| tracing::warn!(who = who.name, path = %path.display(), %why, "mod menu: none of his things")).ok()
        })
        .as_ref()
}

/// The file of prop `index`, when it is one of these.
pub(crate) fn path(index: u32) -> Option<PathBuf> {
    let k = index.checked_sub(FIRST)?;
    let who = FIGHTERS.get((k / EACH) as usize)?;
    let file = who.part("props")?.join(format!("{}.vmdl", of(who.first)?.files.get((k % EACH) as usize)?));
    file.is_file().then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"
schema = 1
[thrown]
knife = "knife"
[held.heavy]
file = "sign"
on = "him"
seen = [0.0, 1.0]
steps = [[0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0], [1.0, 0.0, 3.0, 2.0, 0.0, 0.0, 0.7071, 0.7071]]
"#;

    #[test]
    fn what_he_holds_is_before_him_whichever_way_he_looks() {
        let t = Things::parse(TEXT).unwrap();
        assert_eq!((t.shot("knife"), t.shot("tap")), (Some(0), None));
        let [w] = t.held("heavy") else { panic!("one") };
        assert!(t.held("far").is_empty());
        let two = TEXT.replace("[held.heavy]", "[held.\"heavy 2\"]") + &TEXT[TEXT.find("[held").unwrap()..];
        assert_eq!(Things::parse(&two).unwrap().held("heavy").len(), 2, "in both hands");
        // Half way: 2 m before him, a metre up. He looks to +x.
        let (_, m) = w.placed(0, 500.0, [10.0, 20.0, 5.0], [1.0, 0.0, 0.0]).unwrap();
        for (a, b) in [m[0][3], m[1][3], m[2][3]].iter().zip([12.0, 20.0, 6.0]) {
            assert!((a - b).abs() < 1.0e-4, "{m:?}");
        }
        // At first its own ahead (+y) is his.
        let (_, m) = w.placed(0, 0.0, [0.0; 3], [1.0, 0.0, 0.0]).unwrap();
        assert!((m[0][1] - 1.0).abs() < 1.0e-5 && (m[1][0] + 1.0).abs() < 1.0e-5 && (m[2][2] - 1.0).abs() < 1.0e-5, "{m:?}");
        assert!(w.placed(0, 1_100.0, [0.0; 3], [0.0, 1.0, 0.0]).is_none(), "no longer seen");
        assert!(Things::parse("schema = 1\n[thrown]\nknife = \"../x\"\n").is_err());
    }

    #[test]
    fn what_flies_points_where_it_goes() {
        for way in [[0.0, 1.0, 0.0], [0.6, 0.0, 0.8], [0.0, 0.0, -1.0], [-0.3, -0.4, 0.2]] {
            let (_, m) = flying(0, 0, [1.0, 2.0, 3.0], way).unwrap();
            let long = way.iter().map(|v: &f32| v * v).sum::<f32>().sqrt();
            let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            let c = |k: usize| [m[0][k], m[1][k], m[2][k]];
            assert!((0..3).all(|i| (c(1)[i] - way[i] / long).abs() < 1.0e-5), "{m:?}");
            // Right-handed: none is drawn inside out.
            assert!((0..3).all(|i| (cross(c(0), c(1))[i] - c(2)[i]).abs() < 1.0e-5), "{m:?}");
        }
        assert!(flying(0, 0, [0.0; 3], [0.0; 3]).is_none());
    }
}
