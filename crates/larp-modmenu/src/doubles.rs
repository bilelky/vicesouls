//! LOCAL (NARUTO, 18/12/2026, docs/custom/NARUTO_IMPLEMENTATION.md): his doubles inside his own movements, the shadow clones
//! of his source (the player, 18/12: "les clones dans chaque attaque qui requiert des clones"). Each is a body of his, with his
//! model, playing its own movement beside one of his, where and while the source has it; the blows stay his own. Read from
//! `characters\<who>\doubles-<style>.toml` (tools/providers/cc2_forms.py, from the player's own files). Who shows them is the game
//! adapter's.

use crate::fighters::{self, FORMS};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The most of them beside one movement of his.
pub const MOST: usize = 4;

/// Where it is at a time of his movement: seconds, then metres to his right, before him, up.
type Step = [f32; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Double {
    /// Its movement, `gk_<style>_<clip>`.
    pub clip: String,
    at: Vec<Step>,
    /// When it is seen, seconds into his movement.
    seen: Vec<[f32; 2]>,
}

impl Double {
    /// Where it is `ms` into his movement (right, before him, up), if it is seen then.
    pub fn at(&self, ms: f32) -> Option<[f32; 3]> {
        let s = ms / 1000.0;
        if !self.seen.iter().any(|w| (w[0]..w[1]).contains(&s)) {
            return None;
        }
        let place = |p: &Step| [p[1], p[2], p[3]];
        let steps = &self.at;
        Some(match steps.iter().position(|p| p[0] > s) {
            _ if steps.is_empty() => [0.0; 3],
            Some(0) => place(&steps[0]),
            None => place(&steps[steps.len() - 1]),
            Some(i) => {
                let (a, b) = (&steps[i - 1], &steps[i]);
                let k = (s - a[0]) / (b[0] - a[0]).max(1.0e-4);
                std::array::from_fn(|c| a[c + 1] + (b[c + 1] - a[c + 1]) * k)
            }
        })
    }
}

/// A form's doubles, by the name of his movement they are beside (`<role>`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Doubles {
    pub style: String,
    by: HashMap<String, Vec<Double>>,
}

impl Doubles {
    pub fn parse(text: &str) -> Result<Doubles, String> {
        let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        if t.get("schema").and_then(|v| v.as_integer()) != Some(1) {
            return Err("schema: 1 is the one known".into());
        }
        let style = t.get("style").and_then(|v| v.as_str()).ok_or("style: no text")?.to_owned();
        let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|i| i as f64)).map(|f| f as f32).filter(|f| f.is_finite() && f.abs() <= 600.0);
        let rows = |v: Option<&toml::Value>| -> Option<Vec<Vec<f32>>> { v?.as_array()?.iter().map(|r| r.as_array()?.iter().map(number).collect()).collect() };
        let mut by: HashMap<String, Vec<Double>> = HashMap::new();
        for (i, d) in t.get("double").and_then(|v| v.as_array()).into_iter().flatten().enumerate() {
            let text = |k: &str| d.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty() && !s.contains(['/', '\\', ':'])).ok_or(format!("double {i}: {k}"));
            let at: Option<Vec<Step>> = rows(d.get("at")).and_then(|r| r.into_iter().map(|s| s.try_into().ok()).collect());
            let at = at.filter(|s| s.windows(2).all(|w| w[0][0] <= w[1][0])).ok_or(format!("double {i}: at"))?;
            let seen: Option<Vec<[f32; 2]>> = rows(d.get("seen")).and_then(|r| r.into_iter().map(|s| s.try_into().ok()).collect());
            let seen = seen.filter(|s| !s.is_empty() && s.iter().all(|w| w[0] < w[1])).ok_or(format!("double {i}: seen"))?;
            let mine = by.entry(text("role")?.to_owned()).or_default();
            if mine.len() < MOST {
                mine.push(Double { clip: format!("gk_{style}_{}", text("clip")?), at, seen });
            }
        }
        Ok(Doubles { style, by })
    }

    /// Those beside his `what` (a role: `rush_4`, `odama`).
    pub fn beside(&self, what: &str) -> &[Double] {
        self.by.get(what).map_or(&[], Vec::as_slice)
    }

    pub fn is_empty(&self) -> bool {
        self.by.is_empty()
    }
}

/// The doubles of form `i`, if its fighter has any and their file is there.
pub fn of(form: usize) -> Option<&'static Doubles> {
    static READ: [OnceLock<Option<Doubles>>; FORMS.len()] = [const { OnceLock::new() }; FORMS.len()];
    READ.get(form)?
        .get_or_init(|| {
            let style = crate::forms::form(form)?.style.clone();
            let path = fighters::of(form).part(&format!("doubles-{style}.toml"))?;
            let text = std::fs::read_to_string(&path).ok()?;
            match Doubles::parse(&text) {
                Ok(d) if d.style == style => Some(d),
                Ok(d) => {
                    tracing::warn!(style, its = d.style, "mod menu: the doubles' file is another form's");
                    None
                }
                Err(why) => {
                    tracing::warn!(path = %path.display(), %why, "mod menu: no doubles");
                    None
                }
            }
        })
        .as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"
schema = 1
style = "naruto"

[[double]]
role = "rush_4"
clip = "rush_4_kage2"
at = [[0.0, -0.1, 0.3, 0.0], [0.5, -0.1, 0.5, 0.0]]
seen = [[0.0, 0.8]]

[[double]]
role = "rush_4"
clip = "rush_4_kage3"
at = [[0.0, 0.0, 0.2, 0.0]]
seen = [[0.1, 0.3], [0.5, 0.6]]
"#;

    #[test]
    fn a_double_is_where_and_while_its_source_has_it() {
        let d = Doubles::parse(TEXT).unwrap();
        let two = d.beside("rush_4");
        assert_eq!(two.len(), 2);
        assert_eq!(two[0].clip, "gk_naruto_rush_4_kage2");
        // Halfway between its two places, and gone after its time.
        assert_eq!(two[0].at(250.0), Some([-0.1, 0.4, 0.0]));
        assert_eq!(two[0].at(900.0), None);
        // Seen twice, not between.
        assert_eq!(two[1].at(50.0), None);
        assert!(two[1].at(200.0).is_some() && two[1].at(400.0).is_none() && two[1].at(550.0).is_some());
        assert!(d.beside("rush_5").is_empty());
    }

    #[test]
    fn a_file_out_of_order_is_refused() {
        assert!(Doubles::parse(&TEXT.replace("[0.5, -0.1", "[-0.5, -0.1")).is_err());
        assert!(Doubles::parse(&TEXT.replace("clip = \"rush_4_kage3\"", "clip = \"../x\"")).is_err());
        assert!(Doubles::parse(&TEXT.replace("schema = 1", "schema = 2")).is_err());
    }
}
