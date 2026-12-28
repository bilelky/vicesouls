//! LOCAL (JOTARO, DIO, 15/12/2026; docs/custom/STORM_EFFECTS.md): a part of kind "flock": an emitter as the effects of the
//! player's Storm files have them, so many bodies at given times or so many a second, each a square or a small mesh, with
//! its way, its size and its colour over its life. Written from the meaning of those files' numbers; the numbers themselves
//! are in the player's own `bt3.toml` (`tools/providers/cc2_effects.py`).
use super::*;

/// The squares one emitter draws at most: a body of many facets has fewer of itself.
const MOST_FACETS: usize = 900;

/// One facet of a mesh: its four corners, its rectangle of the picture, its corners' alphas.
pub type Facet = [f32; 20];

/// The numbers of one piece of what is held at one picture: three rows of its turn and size, where it is, how much it is seen.
const PIECE: usize = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pose {
    /// It faces the eye.
    Face,
    /// It faces the eye, standing up.
    Upright,
    /// Along its way.
    Along,
}

#[derive(Clone, Debug)]
pub(super) struct Flock {
    pose: Pose,
    life: f32,
    /// When it lets some out (seconds after it began); none: so many a second.
    bursts: Vec<f32>,
    count: f32,
    rate: f32,
    radius: f32,
    inner: f32,
    speed: f32,
    slower: f32,
    outward: f32,
    cone: f32,
    push: V3,
    drag: f32,
    size: Vec<f32>,
    size_more: V3,
    size_split: f32,
    colour: Vec<f32>,
    colour_split: f32,
    tumbles: bool,
    /// It stays on what let it out, turned as that is, and goes with it: what someone has in hand (NARUTO, 17/12). Its
    /// pictures go round as long as it is there.
    held: bool,
    pivot: [f32; 2],
    dir: V3,
    mesh: Option<Arc<Vec<Facet>>>,
    /// What is held, as the source moves it (the player, 18/12: the Rasengan was one ring of its twenty-six, standing
    /// still): for each of its pictures (`pose_cell` seconds each), each piece of it, `mesh` turned and sized by three rows,
    /// moved by the fourth (metres to his right, ahead, up), seen so much: 13 numbers a piece. Empty: `mesh` as it is.
    pieces: Vec<Vec<f32>>,
    pose_cell: f32,
    /// Half its width and height, where its middle is from its place (across, along), how far before it, at size 1.
    half: [f32; 2],
    centre: [f32; 2],
    near: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Mote {
    age: f32,
    at: V3,
    way: V3,
    speed: V3,
    more: f32,
    roll: f32,
}

/// A value of three keys (start, middle, end): `x` of its life gone, the middle one at `split` (0: there is none).
pub(super) fn over(v: &[f32], stages: usize, i: usize, x: f32, split: f32) -> f32 {
    if v.len() < 3 * stages {
        return v.get(i).copied().unwrap_or(0.0);
    }
    let k = |n: usize| v[n * stages + i];
    if split <= 0.0 {
        k(0) + (k(2) - k(0)) * x
    } else if x < split {
        k(0) + (k(1) - k(0)) * x / split
    } else {
        k(1) + (k(2) - k(1)) * ((x - split) / (1.0 - split).max(1e-4)).min(1.0)
    }
}

impl Flock {
    pub fn parse(p: &toml::Table, meshes: &HashMap<String, Arc<Vec<Facet>>>) -> Result<Flock, String> {
        let float = |k: &str| p.get(k).and_then(number).unwrap_or(0.0);
        let list = |k: &str| p.get(k).map(numbers).unwrap_or_default();
        let three = |k: &str| -> V3 { list(k).try_into().unwrap_or([0.0; 3]) };
        let mesh = match p.get("mesh").and_then(|v| v.as_str()) {
            Some(name) => Some(meshes.get(name).cloned().ok_or(format!("no mesh {name}"))?),
            None => None,
        };
        let pieces: Vec<Vec<f32>> = match p.get("pieces") {
            Some(toml::Value::Array(poses)) => poses.iter().map(numbers).collect(),
            _ => Vec::new(),
        };
        if pieces.iter().any(|x| x.len() % PIECE != 0) || !pieces.is_empty() && mesh.is_none() {
            return Err("pieces of 13 numbers, of a mesh".into());
        }
        let (size, colour) = (list("size"), list("colour"));
        if !matches!(size.len(), 3 | 9) || !matches!(colour.len(), 4 | 12) || float("life") <= 0.0 {
            return Err("a flock without size, colour or life".into());
        }
        Ok(Flock {
            pose: match p.get("pose").and_then(|v| v.as_str()) {
                Some("along") => Pose::Along,
                Some("upright") => Pose::Upright,
                _ => Pose::Face,
            },
            life: float("life"),
            bursts: list("bursts"),
            count: float("count"),
            rate: float("rate"),
            radius: float("radius"),
            inner: float("inner").clamp(0.0, 1.0),
            speed: float("speed"),
            slower: float("slower").clamp(0.0, 1.0),
            outward: float("outward").clamp(0.0, 1.0),
            cone: float("cone"),
            push: three("push"),
            drag: float("drag").max(0.0),
            size,
            size_more: three("size_more"),
            size_split: float("size_split").clamp(0.0, 1.0),
            colour,
            colour_split: float("colour_split").clamp(0.0, 1.0),
            tumbles: p.get("tumbles").and_then(|v| v.as_bool()).unwrap_or(false),
            held: p.get("held").and_then(|v| v.as_bool()).unwrap_or(false),
            pivot: list("pivot").try_into().unwrap_or([0.5; 2]),
            dir: p.get("dir").map(numbers).and_then(|v| v.try_into().ok()).unwrap_or([0.0, 0.0, 1.0]),
            mesh,
            pieces,
            pose_cell: float("pose_cell"),
            half: list("half").try_into().unwrap_or([0.5; 2]),
            centre: list("centre").try_into().unwrap_or([0.0; 2]),
            near: float("near"),
        })
    }

    /// The bodies of it that may be there at once.
    fn most(&self) -> usize {
        let many = self.pieces.iter().map(|p| p.len() / PIECE).max().unwrap_or(1).max(1);
        (MOST_FACETS / (self.mesh.as_ref().map_or(1, |m| m.len()) * many).max(1)).clamp(1, MOST_PARTICLES)
    }

    fn mote(&self, dice: &mut Dice, at: V3, aim: V3, scale: f32) -> Mote {
        let forth = unit(turned(&towards(aim), self.dir), aim);
        // Anywhere in a ball, or between two.
        let mut out = [dice.both(), dice.both(), dice.both()];
        out = unit(out, forth);
        let far = self.radius * (self.inner + (1.0 - self.inner) * dice.roll().cbrt());
        let tilted = {
            let (round, off) = (dice.roll(), self.cone * dice.roll().sqrt());
            let v = around(2, round, [off.sin(), 0.0, off.cos()]);
            turned(&towards(forth), v)
        };
        let way = unit(add(mul(tilted, 1.0 - self.outward), mul(out, self.outward)), tilted);
        let speed = self.speed * (1.0 - self.slower * dice.roll()) * scale;
        Mote { age: 0.0, at: add(at, mul(out, far * scale)), way, speed: mul(way, speed), more: dice.roll(), roll: if self.tumbles { dice.roll() } else { 0.0 } }
    }

    /// Moves it on; whether nothing is left of it nor to come.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&self, motes: &mut Vec<Mote>, dice: &mut Dice, t: f32, dt: f32, live: bool, due: &mut f32, at: V3, aim: V3, scale: f32) -> bool {
        for m in motes.iter_mut() {
            m.age += dt;
            m.speed = add(mul(m.speed, (-self.drag * dt).exp()), mul(self.push, dt * scale));
            m.at = add(m.at, mul(m.speed, dt));
            m.way = unit(m.speed, m.way);
        }
        motes.retain(|m| m.age < self.life && (live || !self.held));
        if self.held {
            motes.iter_mut().for_each(|m| (m.at, m.way) = (at, aim));
        }
        let mut want = 0.0;
        if live && self.bursts.is_empty() {
            *due += self.rate * dt;
            want = due.floor();
            *due -= want;
        } else if live {
            let times = self.bursts.iter().filter(|b| **b > t - dt && **b <= t || (**b <= 0.0 && t <= dt)).count();
            for _ in 0..times {
                want += self.count.floor() + f32::from(u8::from(dice.roll() < self.count.fract()));
            }
        }
        for _ in 0..want as usize {
            if motes.len() >= self.most() || self.held && !motes.is_empty() {
                break;
            }
            motes.push(self.mote(dice, at, aim, scale));
        }
        let more = live && (self.bursts.is_empty() || self.bursts.iter().any(|b| *b > t));
        motes.is_empty() && !more
    }

    pub(super) fn draw(&self, d: &Draw, motes: &[Mote], scale: f32, out: &mut Vec<Quad>) {
        let pictures = (d.part.grid[0] * d.part.grid[1]).max(1);
        for m in motes {
            let x = (m.age / self.life).min(1.0);
            let c: [f32; 4] = std::array::from_fn(|i| over(&self.colour, 4, i, x, self.colour_split).clamp(0.0, 2.0));
            let s: V3 = std::array::from_fn(|i| (over(&self.size, 3, i, x, self.size_split) + self.size_more[i] * m.more) * scale);
            if c[3] <= 0.004 || s[0] <= 0.0 || s[1] <= 0.0 {
                continue;
            }
            let n = if d.part.cell > 0.0 { (m.age / d.part.cell) as u32 } else { 0 };
            let n = if self.held { n % pictures } else { n.min(pictures - 1) };
            let sheet = cell(d.part.grid, n);
            let eye = unit(sub(d.view.at, m.at), d.view.right);
            // Its three axes: across, along, towards the eye.
            let (across, along) = match self.pose {
                Pose::Face => {
                    let (sin, cos) = (m.roll * TAU).sin_cos();
                    (add(mul(d.view.right, cos), mul(d.view.up, sin)), add(mul(d.view.up, cos), mul(d.view.right, -sin)))
                }
                Pose::Upright => (unit(cross(UP, eye), d.view.right), UP),
                Pose::Along if self.held => (unit(cross(m.way, UP), d.view.right), m.way),
                Pose::Along if self.mesh.is_some() => {
                    // A mesh turns about its way as it was let out, not with the eye.
                    let f = towards(m.way);
                    let (sin, cos) = (m.roll * TAU).sin_cos();
                    (add(mul(f[0], cos), mul(f[1], sin)), m.way)
                }
                Pose::Along => (d.side(m.at, m.way), m.way),
            };
            let colour = [c[0], c[1], c[2]];
            let sprite = d.sprite(0);
            if let Some(mesh) = &self.mesh {
                let deep = cross(across, along);
                let (w, h) = (sheet[2] - sheet[0], sheet[3] - sheet[1]);
                // Which of the source's pictures it is at: over and over while it is held, else the last one stays.
                const AS_IT_IS: [f32; PIECE] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
                let pose: &[f32] = match self.pieces.len() {
                    0 => &AS_IT_IS,
                    n => {
                        let k = if self.pose_cell > 0.0 { (m.age / self.pose_cell) as usize } else { 0 };
                        &self.pieces[if self.held { k % n } else { k.min(n - 1) }]
                    }
                };
                for piece in pose.chunks_exact(PIECE) {
                    if piece[12] <= 0.004 {
                        continue;
                    }
                    let moved = |v: [f32; 3]| -> V3 { std::array::from_fn(|r| piece[r * 3] * v[0] + piece[r * 3 + 1] * v[1] + piece[r * 3 + 2] * v[2] + piece[9 + r]) };
                    // A picture that faces the eye is a ball of light to the ground, whatever its facets.
                    let far = |f: &[f32; 20]| (0..4).map(|k| (f[k * 3] * s[0]).hypot(f[k * 3 + 1] * s[1])).fold(0.0, f32::max);
                    let wide = if self.pose == Pose::Face { mesh.iter().map(far).fold(0.0, f32::max) } else { 0.0 };
                    let first = out.len();
                    for f in mesh.iter() {
                        let on = |k: usize| {
                            let p = moved([f[k * 3], f[k * 3 + 1], f[k * 3 + 2]]);
                            add(m.at, add(add(mul(across, p[0] * s[0]), mul(along, p[1] * s[1])), mul(deep, p[2] * s[2])))
                        };
                        let uv = [sheet[0] + f[12] * w, sheet[1] + f[13] * h, sheet[0] + f[14] * w, sheet[1] + f[15] * h];
                        d.push(out, [on(0), on(1), on(2), on(3)], uv, colour, std::array::from_fn(|k| f[16 + k] * c[3] * piece[12]), sprite, d.part.blend, None);
                    }
                    if wide > 0.3 {
                        out[first..].iter_mut().for_each(|q| q.ball = Some([m.at, add(m.at, mul(across, wide))]));
                    }
                }
            } else {
                let (w, h) = (self.half[0] * s[0], self.half[1] * s[1]);
                let off = [(0.5 - self.pivot[0]) * 2.0 * w + self.centre[0] * s[0], (0.5 - self.pivot[1]) * 2.0 * h + self.centre[1] * s[1]];
                let middle = add(add(m.at, mul(eye, self.near * s[2])), add(mul(across, off[0]), mul(along, off[1])));
                let (x, y) = (mul(across, w), mul(along, h));
                let corners = [add(sub(middle, x), y), add(add(middle, x), y), sub(sub(middle, x), y), sub(add(middle, x), y)];
                d.push(out, corners, sheet, colour, [c[3]; 4], sprite, d.part.blend, Some(middle));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(pieces: &str, mesh: bool) -> toml::Table {
        let mesh = if mesh { "mesh = \"ball\"\n" } else { "" };
        format!("kind = \"flock\"\nlife = 1.0\ncount = 1\nsize = [1.0, 1.0, 1.0]\ncolour = [1.0, 1.0, 1.0, 1.0]\nheld = true\npose_cell = 0.1\n{mesh}pieces = {pieces}\n").parse().unwrap()
    }

    #[test]
    fn a_held_mesh_is_read_in_pieces_of_thirteen_numbers() {
        let meshes = HashMap::from([("ball".to_owned(), Arc::new(vec![[0.0; 20]; 3]))]);
        let one = "[1, 0, 0, 0, 1, 0, 0, 0, 1, 0.1, 0.2, 0.3, 1]";
        let f = Flock::parse(&table(&format!("[{one}, [{}, {}]]", &one[1..one.len() - 1], &one[1..one.len() - 1]), true), &meshes).unwrap();
        assert_eq!((f.pieces.len(), f.pieces[1].len(), f.pose_cell), (2, 26, 0.1));
        // Room for as many as its biggest picture has pieces, each of three faces.
        assert_eq!(f.most(), (MOST_FACETS / 6).clamp(1, MOST_PARTICLES));
        // Twelve numbers are not a piece; pieces without a mesh are nothing's.
        assert!(Flock::parse(&table("[[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]]", true), &meshes).is_err());
        assert!(Flock::parse(&table(&format!("[{one}]"), false), &meshes).is_err());
    }
}
