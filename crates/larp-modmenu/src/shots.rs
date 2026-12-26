//! LOCAL (VICE SOULS, 15/12/2026, docs/custom/STORM_ACTING.md): the cameras of the source's own scenes. For some of a
//! fighter's movements his folder says where the source looks from at each picture (`characters\<who>\cameras.toml`,
//! tools/providers/cc2_cameras.py, from the player's own files), told from his pelvis. Who shows it is the game adapter's.

use crate::fighters::{self, FORMS};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Pictures a second of the source.
const RATE: f32 = 30.0;

/// Where it looks from (to his right, before him, up: metres), along what, which way is up, how high it sees (degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    pub at: [f32; 3],
    pub ahead: [f32; 3],
    pub up: [f32; 3],
    pub fov: f32,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: [f32; 3]) -> Option<[f32; 3]> {
    let n = dot(v, v).sqrt();
    (n > 1.0e-3).then(|| v.map(|c| c / n))
}

impl Eye {
    fn read(r: &[f32]) -> Option<Eye> {
        let r: &[f32; 10] = r.try_into().ok()?;
        let (at, fov) = ([r[0], r[1], r[2]], r[9]);
        (at.iter().all(|v| v.abs() <= 200.0) && (5.0..=120.0).contains(&fov)).then_some(())?;
        Some(Eye { at, ahead: unit([r[3], r[4], r[5]])?, up: unit([r[6], r[7], r[8]])?, fov })
    }

    /// Between two pictures; where the source cuts, the nearer of the two.
    fn toward(&self, to: &Eye, k: f32) -> Eye {
        let far = (0..3).map(|i| (to.at[i] - self.at[i]).powi(2)).sum::<f32>().sqrt();
        if far > 1.0 || dot(self.ahead, to.ahead) < 0.9 || (to.fov - self.fov).abs() > 8.0 {
            return if k < 0.5 { *self } else { *to };
        }
        let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
        Eye { at: mix(self.at, to.at), ahead: unit(mix(self.ahead, to.ahead)).unwrap_or(self.ahead), up: unit(mix(self.up, to.up)).unwrap_or(self.up), fov: self.fov + (to.fov - self.fov) * k }
    }

    /// In the world, of someone whose pelvis is at `at` and who faces `front`.
    pub fn of(&self, at: [f32; 3], front: [f32; 3]) -> Eye {
        let turn = |v: [f32; 3]| [front[1] * v[0] + front[0] * v[1], -front[0] * v[0] + front[1] * v[1], v[2]];
        let from = turn(self.at);
        Eye { at: std::array::from_fn(|i| at[i] + from[i]), ahead: turn(self.ahead), up: turn(self.up), fov: self.fov }
    }

    /// Its turn as the title has one: pitch, roll, yaw in radians (yaw first, then pitch, then roll about the way it looks).
    pub fn rotation(&self) -> [f32; 3] {
        let a = self.ahead;
        let yaw = (-a[0]).atan2(a[1]);
        let right = [yaw.cos(), yaw.sin(), 0.0];
        let up = [right[1] * a[2], -right[0] * a[2], right[0] * a[1] - right[1] * a[0]];
        [a[2].clamp(-1.0, 1.0).asin(), dot(self.up, right).atan2(dot(self.up, up)), yaw]
    }
}

/// What a fighter's file has: the pictures of each of his movements that has a camera.
#[derive(Debug, Default, PartialEq)]
pub struct Shots(HashMap<String, Vec<Eye>>);

impl Shots {
    pub fn parse(text: &str) -> Result<Shots, String> {
        let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        if t.get("schema").and_then(|v| v.as_integer()) != Some(1) {
            return Err("schema: 1 is the one known".into());
        }
        let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|i| i as f64)).map(|f| f as f32).filter(|f| f.is_finite());
        let mut out = HashMap::new();
        for (what, rows) in t.get("shots").and_then(|v| v.as_table()).ok_or("no [shots]")? {
            let eyes: Option<Vec<Eye>> = rows.as_array().filter(|r| (1..=3_000).contains(&r.len())).and_then(|r| r.iter().map(|r| Eye::read(&r.as_array()?.iter().map(number).collect::<Option<Vec<f32>>>()?)).collect());
            out.insert(what.clone(), eyes.ok_or_else(|| format!("shots.{what}"))?);
        }
        Ok(Shots(out))
    }

    /// Where the source looks from `ms` into his movement `what`.
    pub fn at(&self, what: &str, ms: f32) -> Option<Eye> {
        let eyes = self.0.get(what)?;
        let f = (ms.max(0.0) / 1000.0 * RATE).min((eyes.len() - 1) as f32);
        let i = f as usize;
        Some(eyes[i].toward(eyes.get(i + 1).unwrap_or(&eyes[i]), f - i as f32))
    }
}

/// The cameras of form `i`, when its fighter's folder has them: its own (`cameras-<form>.toml`), else his first form's for a
/// form that plays the first one's movements (one with movements of its own, `rows-<form>.toml`, has other cameras: NARUTO's).
pub fn of(form: usize) -> Option<&'static Shots> {
    static READ: [OnceLock<Option<Shots>>; FORMS.len()] = [const { OnceLock::new() }; FORMS.len()];
    let who = fighters::of(form);
    let key = fighters::form(form).key;
    READ.get(form)?
        .get_or_init(|| {
            let own = who.part(&format!("cameras-{key}.toml")).filter(|p| p.is_file());
            let first = || who.part("cameras.toml").filter(|p| p.is_file() && !who.part(&format!("rows-{key}.toml")).is_some_and(|r| r.is_file()));
            let path = own.or_else(first)?;
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Shots::parse(&t)) {
                Ok(s) => Some(s),
                Err(why) => {
                    tracing::warn!(who = who.name, path = %path.display(), %why, "mod menu: no scene cameras");
                    None
                }
            }
        })
        .as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "schema = 1\n[shots]\nhit = [[0, 4, 1, 0, -1, 0, 0, 0, 1, 40], [0, 4.2, 1, 0, -1, 0, 0, 0, 1, 42], [3, 0, 1, -1, 0, 0, 0, 0, 1, 60]]\n";

    fn near(a: [f32; 3], b: [f32; 3]) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1.0e-4), "{a:?} {b:?}");
    }

    #[test]
    fn it_moves_between_two_pictures_and_cuts_where_the_source_does() {
        let s = Shots::parse(FILE).unwrap();
        near(s.at("hit", 1000.0 / 60.0).unwrap().at, [0.0, 4.1, 1.0]);
        near(s.at("hit", 1000.0 / 30.0 * 1.4).unwrap().at, [0.0, 4.2, 1.0]);
        near(s.at("hit", 1000.0 / 30.0 * 1.6).unwrap().at, [3.0, 0.0, 1.0]);
        near(s.at("hit", 60_000.0).unwrap().at, [3.0, 0.0, 1.0]);
        assert_eq!(s.at("guard", 0.0), None);
    }

    #[test]
    fn it_turns_with_him() {
        let e = Shots::parse(FILE).unwrap().at("hit", 0.0).unwrap().of([10.0, 20.0, 1.0], [1.0, 0.0, 0.0]);
        near(e.at, [14.0, 20.0, 2.0]);
        near(e.ahead, [-1.0, 0.0, 0.0]);
        near(e.rotation(), [0.0, 0.0, std::f32::consts::FRAC_PI_2]);
        // To his right, when he faces +x, is -y.
        near(Eye { at: [1.0, 0.0, 0.0], ..e }.of([0.0; 3], [1.0, 0.0, 0.0]).at, [0.0, -1.0, 0.0]);
    }

    #[test]
    fn the_titles_three_angles_give_back_the_way_and_the_up() {
        let mut seen = 0;
        for (pitch, roll, yaw) in [(0.0f32, 0.0f32, 0.0f32), (0.4, 0.6, 2.5), (-1.2, -0.5, -1.0), (0.9, 0.3, -3.0)] {
            let ((sp, cp), (sr, cr), (sy, cy)) = (pitch.sin_cos(), roll.sin_cos(), yaw.sin_cos());
            // Rz(yaw) Rx(pitch) Ry(roll), of y and of z.
            let ahead = [-sy * cp, cy * cp, sp];
            let up = [cy * sr + sy * sp * cr, sy * sr - cy * sp * cr, cp * cr];
            near(Eye { at: [0.0; 3], ahead, up, fov: 50.0 }.rotation(), [pitch, roll, yaw]);
            seen += 1;
        }
        assert_eq!(seen, 4);
    }

    #[test]
    fn a_file_of_another_kind_is_refused() {
        for bad in ["schema = 2\n[shots]\n", "schema = 1\n", "schema = 1\n[shots]\nx = [[0, 1]]\n", "schema = 1\n[shots]\nx = [[0, 1, 0, 0, 0, 0, 0, 0, 1, 40]]\n", "schema = 1\n[shots]\nx = [[0, 1, 0, 0, 1, 0, 0, 0, 1, 400]]\n", "schema = 1\n[shots]\nx = []\n"] {
            assert!(Shots::parse(bad).is_err(), "{bad}");
        }
    }
}
