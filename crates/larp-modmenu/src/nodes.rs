//! LOCAL (GOKU, 12/12/2026): a body moved by its own nodes. BT3's own models of GOKU's forms (tools/providers/
//! bt3_models.py, from the player's own files: `characters\goku\models\bt3\<form>.vmdl`) have more bones than the 64
//! joints every other model is drawn on: a lower spine, collarbones, half pelvises, SUPER SAIYAN 4's tail. Beside each,
//! a `.vtrn` holds how its movements turn them in every clip the plugin plays, as the source has them. While such a
//! model is shown, [`crate::clips`] takes the pose from there, and the joints everything else goes by (the hands the ki
//! gathers in, the ground under the feet) from that body.
//!
//! Such a body is never drawn on joints that are not its own (the player, 12/12: tiny wrists, joints out of place as soon
//! as the title posed it): whatever the pose comes from, its bones keep their lengths and only their turns are taken
//! ([`Source`] says from where).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::scene::JOINTS;
use crate::skel::{Bone, IDENTITY, Pose, Quat, Skeleton, V3, conj, mul, normalize, rotate, slerp};

/// The most nodes a body has (the renderer's segments).
pub const MOST: usize = 192;
/// How many times larger than a man a body may be.
pub const LARGEST: f32 = 5.0;

/// The ground in a clip: its pelvis is the origin, standing.
const GROUND: f32 = -0.95;

/// A node out of its place, or stretched: the Stands' blows (a fist twice as large on an arm half as long again, a finger
/// that goes metres ahead). A point at rest goes to the node's place, then its turn of `by` times what it is from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bent {
    pub node: u16,
    /// In the frame of the one that carries it.
    pub place: V3,
    pub by: [[f32; 3]; 3],
}

impl Bent {
    /// Hidden: all its points at the place of the one that carries it, none of its size.
    pub fn hidden(node: u16) -> Bent {
        Bent { node, place: [0.0; 3], by: [[0.0; 3]; 3] }
    }

    fn none(skeleton: &Skeleton, node: u16) -> Bent {
        Bent { node, place: skeleton.bones[usize::from(node)].rest_translation, by: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] }
    }

    fn to(self, b: &Bent, k: f32) -> Bent {
        let go = |a: f32, b: f32| a + (b - a) * k;
        Bent { node: self.node, place: std::array::from_fn(|i| go(self.place[i], b.place[i])), by: std::array::from_fn(|r| std::array::from_fn(|c| go(self.by[r][c], b.by[r][c]))) }
    }
}

/// What is bent in `a` on its way to what is in `b`, `k` of it: a node only one of them bends goes from or to its place.
pub fn bent_between(skeleton: &Skeleton, a: &[Bent], b: &[Bent], k: f32) -> Vec<Bent> {
    if k >= 1.0 || a.is_empty() && b.is_empty() {
        return b.to_vec();
    }
    let find = |l: &[Bent], n: u16| l.iter().find(|x| x.node == n).copied();
    let mut out: Vec<Bent> = a.iter().filter(|x| usize::from(x.node) < skeleton.len()).map(|x| x.to(&find(b, x.node).unwrap_or_else(|| Bent::none(skeleton, x.node)), k)).collect();
    out.extend(b.iter().filter(|x| usize::from(x.node) < skeleton.len() && find(a, x.node).is_none()).map(|x| Bent::none(skeleton, x.node).to(x, k)));
    out
}

/// What is bent while `clip`'s bends count for `k` (nothing of its own playing: none, 0): what the body hides while none
/// of its clips says where it is ([`Block::hidden`]) on its way to the clip's, a hidden node the clip says nothing of
/// staying hidden.
pub fn bent_over_hidden(skeleton: &Skeleton, hidden: &[u16], clip: &[Bent], k: f32) -> Vec<Bent> {
    let rest: Vec<Bent> = hidden.iter().filter(|n| usize::from(**n) < skeleton.len()).map(|n| Bent::hidden(*n)).collect();
    let mut to = clip.to_vec();
    to.extend(rest.iter().filter(|h| !clip.iter().any(|x| x.node == h.node)));
    bent_between(skeleton, &rest, &to, k)
}

/// A body's nodes and how each clip turns them.
pub struct Nodes {
    pub skeleton: Skeleton,
    /// How tall it is beside a body whose hips are the title's, for which the clips are made (VEGETA: 0.863 of GOKU).
    pub size: f32,
    /// The joint of the drawing ([`JOINTS`]) each node stands for, if any.
    joints: Vec<Option<usize>>,
    /// Clip: where its rows begin, its frames, the nodes it turns.
    clips: HashMap<String, (usize, usize, Vec<usize>)>,
    /// Clip: where the rows of what it bends begin (three a node a frame), which nodes.
    bent: HashMap<String, (usize, Vec<u16>)>,
    rows: Vec<[i16; 4]>,
}

/// Each joint's parent among [`JOINTS`].
fn joint_parents() -> &'static [Option<usize>] {
    static PARENTS: std::sync::OnceLock<Vec<Option<usize>>> = std::sync::OnceLock::new();
    PARENTS.get_or_init(|| JOINTS.iter().map(|(n, _)| crate::skel::vs64_parent(n).and_then(|p| JOINTS.iter().position(|(m, _)| *m == p))).collect())
}

/// The nodes of a table (`nodes`, `parents`, `places`, `roles`): shared by the turns' file and the model's block.
pub fn skeleton_of(t: &toml::Table) -> Result<Skeleton, String> {
    let list = |k: &str| t.get(k).and_then(|v| v.as_array()).ok_or(format!("no {k}"));
    let (names, parents, places) = (list("nodes")?, list("parents")?, list("places")?);
    let n = names.len();
    if n == 0 || n > MOST || parents.len() != n || places.len() != n {
        return Err(format!("{n} nodes, {} parents, {} places", parents.len(), places.len()));
    }
    let mut at: Vec<V3> = Vec::with_capacity(n);
    for p in places {
        let v: Vec<f32> = p.as_array().into_iter().flatten().filter_map(|x| x.as_float().or(x.as_integer().map(|i| i as f64))).map(|x| x as f32).collect();
        let v: V3 = v.try_into().map_err(|_| "a place without its three numbers".to_owned())?;
        if !v.iter().all(|x| x.is_finite() && x.abs() < 10.0) {
            return Err("a place out of range".into());
        }
        at.push(v);
    }
    let roles = t.get("roles").and_then(|v| v.as_array());
    let mut bones = Vec::with_capacity(n);
    for i in 0..n {
        let parent = match parents[i].as_integer().ok_or("a parent that is no number")? {
            -1 if i == 0 => None,
            p if p >= 0 && (p as usize) < i => Some(p as usize),
            p => return Err(format!("node {i}: parent {p}")),
        };
        let from = parent.map_or([0.0; 3], |p| at[p]);
        bones.push(Bone {
            name: names[i].as_str().ok_or("a node without its name")?.to_owned(),
            parent,
            role: roles.and_then(|r| r.get(i)).and_then(|v| v.as_str()).unwrap_or_default().to_owned(),
            rest_rotation: IDENTITY,
            rest_translation: std::array::from_fn(|k| at[i][k] - from[k]),
        });
    }
    Ok(Skeleton { name: "nodes".into(), bones })
}

/// Where a pose drawn on a body with nodes of its own comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The source's own movement, every node of it.
    Native,
    /// A clip of the plugin's made for other bones, its turns put on these.
    Adapted,
    /// The title's character's pose, its turns put on these bones.
    Title,
    /// One of them fading into another, on these bones.
    Between,
}

impl Source {
    /// The weight of the clip over the title's pose, whether the nodes have turns of their own in it and their share.
    pub fn of(weight: f32, share: Option<f32>) -> Source {
        match (weight, share) {
            (w, _) if w <= 0.001 => Source::Title,
            (w, Some(s)) if w * s >= 0.999 => Source::Native,
            (w, None) if w >= 0.999 => Source::Adapted,
            _ => Source::Between,
        }
    }

    pub fn said(self) -> &'static str {
        match self {
            Source::Native => "BT3 native",
            Source::Adapted => "a clip adapted to BT3's bones",
            Source::Title => "GTA pose retargeted on BT3's bones",
            Source::Between => "between two, on BT3's bones",
        }
    }
}

/// The source told last for him (0) and the one he fights (1), the poses drawn from each since.
static TOLD: Mutex<[Option<Source>; 2]> = Mutex::new([None; 2]);

/// What the pose drawn now comes from, for the log: told when it changes, the fades left out.
pub fn tell(who: usize, source: Source) {
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let Some(last) = told.get_mut(who) else { return };
    if source != Source::Between && *last != Some(source) {
        *last = Some(source);
        let player = if who == 0 { &crate::clips::HIS } else { &crate::clips::RIVAL };
        tracing::info!(who, source = source.said(), clip = %player.name().unwrap_or_default(), "mod menu: a BT3 body's pose");
    }
}

/// A model's `NODE` block.
pub struct Block {
    pub nodes: Skeleton,
    /// Whether each node stands for a joint of the title's; the others (a lower spine, collarbones, half pelvises, a tail)
    /// go with the one that carries them when nothing says how they turn.
    pub stands: Vec<bool>,
    /// How many of the model's indices are the body's, the first ones.
    pub body: u32,
    /// Where each face's are and how many, its eyes open and closed.
    pub faces: Vec<[(u32, u32); 2]>,
    /// The nodes hidden while none of its own clips says where they are: what it carries that its movements alone put
    /// somewhere, standing where its file has it otherwise (SASUKE's sword from his pelvis into the ground under GTA's
    /// movements, the player's "son épée dans le cul", 19/12).
    pub hidden: Vec<u16>,
}

/// [`Block`] from its text, for a model of `indices` indices.
pub fn block(text: &str, indices: usize) -> Result<Block, String> {
    let t = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let number = |v: &toml::Value| v.as_integer().and_then(|v| u32::try_from(v).ok());
    let range = |v: &toml::Value| {
        let v = v.as_array()?;
        let (a, n) = (number(v.first()?)?, number(v.get(1)?)?);
        (a as usize + n as usize <= indices && n % 3 == 0).then_some((a, n))
    };
    let body = t.get("body").and_then(number).filter(|n| *n as usize <= indices && n % 3 == 0).ok_or("no body")?;
    let face = |v: &toml::Value| v.as_array().and_then(|v| Some([range(v.first()?)?, range(v.get(1)?)?]));
    let faces: Option<Vec<_>> = t.get("faces").and_then(|v| v.as_array()).ok_or("no faces")?.iter().map(face).collect();
    let nodes = skeleton_of(&t)?;
    let stands: Vec<bool> = match t.get("joints").and_then(|v| v.as_array()) {
        Some(j) if j.len() == nodes.len() => j.iter().map(|j| j.as_integer().is_some_and(|j| j >= 0)).collect(),
        _ => return Err("as many joints as nodes".into()),
    };
    let hidden = match t.get("hidden") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or("hidden: not a list")?
            .iter()
            .map(|x| x.as_integer().and_then(|x| u16::try_from(x).ok()).filter(|x| usize::from(*x) < nodes.len()).ok_or("hidden: not a node"))
            .collect::<Result<Vec<_>, _>>()?,
    };
    Ok(Block { nodes, stands, body, faces: faces.ok_or("a face past the indices")?, hidden })
}

impl Nodes {
    pub fn parse(b: &[u8]) -> Result<Nodes, String> {
        let u = |at: usize| b.get(at..at + 4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).ok_or("short file");
        if b.get(..4) != Some(b"VTRN") || u(4)? != 2 {
            return Err("not a version 2 .vtrn".into());
        }
        let len = u(8)? as usize;
        let text = std::str::from_utf8(b.get(12..12 + len).ok_or("short table")?).map_err(|e| e.to_string())?;
        let t = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
        let skeleton = skeleton_of(&t)?;
        let n = skeleton.len();
        let size = t.get("size").and_then(|v| v.as_float()).map_or(1.0, |s| s as f32);
        // (SIX's fox is 3.3 times a man, 18/12: the giants of the source are their own size.)
        if !(0.3..=LARGEST).contains(&size) {
            return Err(format!("{size} times a body"));
        }
        let joints = t.get("joints").and_then(|v| v.as_array()).ok_or("no joints")?;
        if joints.len() != n {
            return Err("as many joints as nodes".into());
        }
        let joints = joints.iter().map(|j| j.as_integer().and_then(|j| usize::try_from(j).ok()).filter(|j| *j < JOINTS.len())).collect();
        let rows: Vec<[i16; 4]> = b[12 + len..].chunks_exact(8).map(|c| std::array::from_fn(|k| i16::from_le_bytes([c[k * 2], c[k * 2 + 1]]))).collect();
        let mut clips = HashMap::new();
        for (name, v) in t.get("clips").and_then(|v| v.as_table()).ok_or("no clips")? {
            let v: Vec<usize> = v.as_array().into_iter().flatten().filter_map(|x| usize::try_from(x.as_integer()?).ok()).collect();
            let [first, frames, turned @ ..] = v.as_slice() else { return Err(format!("{name}: no rows")) };
            let turned = turned.to_vec();
            if *frames == 0 || turned.iter().any(|k| *k >= n) || first + frames * turned.len() > rows.len() {
                return Err(format!("{name}: rows past the end"));
            }
            clips.insert(name.clone(), (*first, *frames, turned));
        }
        let mut bent = HashMap::new();
        for (name, v) in t.get("bent").and_then(|v| v.as_table()).into_iter().flatten() {
            let v: Vec<usize> = v.as_array().into_iter().flatten().filter_map(|x| usize::try_from(x.as_integer()?).ok()).collect();
            let ([first, which @ ..], Some((_, frames, _))) = (v.as_slice(), clips.get(name)) else { return Err(format!("{name}: bent without its rows")) };
            if which.iter().any(|k| *k >= n) || first + frames * which.len() * 3 > rows.len() {
                return Err(format!("{name}: bent past the end"));
            }
            bent.insert(name.clone(), (*first, which.iter().map(|k| *k as u16).collect()));
        }
        Ok(Nodes { skeleton, size, joints, clips, bent, rows })
    }

    pub fn has(&self, clip: &str) -> bool {
        self.clips.contains_key(clip)
    }

    /// How `clip` turns the nodes `ms` into it (60 steps a second, held at its last); `None`: not a clip of theirs.
    pub fn pose(&self, clip: &str, ms: f32) -> Option<Pose> {
        let (first, frames, turned) = self.clips.get(clip)?;
        let x = (ms.max(0.0) * 0.06).min((frames - 1) as f32);
        let (a, f) = (x.floor() as usize, x.fract());
        let b = (a + 1).min(frames - 1);
        let mut pose = self.skeleton.rest();
        for (k, node) in turned.iter().enumerate() {
            let at = |f: usize| normalize(self.rows[first + f * turned.len() + k].map(|v| f32::from(v) / 32767.0));
            pose.rotations[*node] = slerp(at(a), at(b), f);
        }
        for x in self.bent(clip, ms) {
            pose.translations[usize::from(x.node)] = Some(x.place);
        }
        Some(pose)
    }

    /// What `clip` bends `ms` into it.
    pub fn bent(&self, clip: &str, ms: f32) -> Vec<Bent> {
        /// A row's numbers: places in quarters of a millimetre, sizes in 1024ths.
        const PLACE: f32 = 1.0 / 4096.0;
        const SIZE: f32 = 1.0 / 1024.0;
        let (Some((first, which)), Some((_, frames, _))) = (self.bent.get(clip), self.clips.get(clip)) else { return Vec::new() };
        let x = (ms.max(0.0) * 0.06).min((frames - 1) as f32);
        let (a, f) = (x.floor() as usize, x.fract());
        let b = (a + 1).min(frames - 1);
        let at = |f: usize, k: usize| -> Bent {
            let r = &self.rows[first + (f * which.len() + k) * 3..][..3];
            let v: [f32; 12] = std::array::from_fn(|i| f32::from(r[i / 4][i % 4]));
            let rest = self.skeleton.bones[usize::from(which[k])].rest_translation;
            Bent { node: which[k], place: std::array::from_fn(|i| rest[i] + v[i] * PLACE), by: std::array::from_fn(|r| std::array::from_fn(|c| v[3 + r * 3 + c] * SIZE)) }
        };
        (0..which.len()).map(|k| at(a, k).to(&at(b, k), f)).collect()
    }

    /// `joints` moved to where `world` has the body's own, by `share` (the first stays: where the body is comes from the
    /// clip, at its own height over the ground); those it has no node for go with the joint that carries them.
    pub fn place(&self, world: &[(Quat, V3)], joints: &mut crate::clips::Skeleton, share: f32) {
        let lower = (GROUND - joints[0][2]) * (1.0 - self.size) * share;
        for j in joints.iter_mut() {
            j[2] += lower;
        }
        let root = joints[0];
        let mut own = [None; JOINTS.len()];
        for (node, j) in self.joints.iter().enumerate() {
            if let Some(j) = j {
                own[*j] = Some(node);
            }
        }
        let was = *joints;
        for j in 1..JOINTS.len() {
            let to = match (own[j], joint_parents()[j]) {
                (Some(n), _) => std::array::from_fn(|k| root[k] + world[n].1[k]),
                (None, Some(p)) => std::array::from_fn(|k| joints[p][k] + was[j][k] - was[p][k]),
                (None, None) => continue,
            };
            joints[j] = if own[j].is_some() { std::array::from_fn(|k| was[j][k] + (to[k] - was[j][k]) * share) } else { to };
        }
    }
}

/// Every body asked for, by its file: `None` for one that is not there or not sound, nothing while it is read.
static READ: Mutex<Option<HashMap<PathBuf, Option<Option<Arc<Nodes>>>>>> = Mutex::new(None);

/// The nodes of the model at `path` (its `.vmdl`), read on a thread of its own the first time: `None` until they are
/// there, and for a model that has none.
pub fn of(path: &Path) -> Option<Arc<Nodes>> {
    let mut all = READ.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_with(HashMap::new);
    if let Some(known) = all.get(path) {
        return known.clone().flatten();
    }
    all.insert(path.to_owned(), None);
    let path = path.to_owned();
    let _ = std::thread::Builder::new().name("vicesouls nodes".into()).spawn(move || {
        let nodes = read(&path);
        if let Err(err) = &nodes {
            tracing::warn!(path = %path.display(), %err, "mod menu: a body's own movements not read; its clips are played on its joints");
        }
        READ.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(path, Some(nodes.ok().map(Arc::new)));
    });
    None
}

/// The body the offline films show, whatever the menu says.
static FILMED: Mutex<Option<Arc<Nodes>>> = Mutex::new(None);

/// From now on he is drawn with the model at `path` (a film); whether it has nodes of its own.
pub fn film(path: &Path) -> bool {
    let nodes = read(path).ok().map(Arc::new);
    let own = nodes.is_some();
    *FILMED.lock().unwrap_or_else(|e| e.into_inner()) = nodes;
    own
}

pub(crate) fn filmed() -> Option<Arc<Nodes>> {
    FILMED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn read(path: &Path) -> Result<Nodes, String> {
    let file = path.with_extension("vtrn");
    Nodes::parse(&std::fs::read(&file).map_err(|e| e.to_string())?)
}

/// Where each bone is at rest and in `world` (turns only, the root's place given): what the drawing turns the model by.
pub fn posed(skeleton: &Skeleton, world: &[Quat], root: V3) -> Vec<(Quat, V3)> {
    posed_bent(skeleton, world, &[], root)
}

/// The same with some of them out of their place (what stretches them is the drawing's).
pub fn posed_bent(skeleton: &Skeleton, world: &[Quat], bent: &[Bent], root: V3) -> Vec<(Quat, V3)> {
    let mut places: Vec<V3> = skeleton.bones.iter().map(|b| b.rest_translation).collect();
    for x in bent {
        if let Some(p) = places.get_mut(usize::from(x.node)) {
            *p = x.place;
        }
    }
    let mut out: Vec<(Quat, V3)> = Vec::with_capacity(world.len());
    for ((b, q), place) in skeleton.bones.iter().zip(world).zip(places) {
        let at = b.parent.map_or(root, |p| {
            let d = rotate(out[p].0, place);
            std::array::from_fn(|k| out[p].1[k] + d[k])
        });
        out.push((*q, at));
    }
    out
}

/// A chain on the chest (nodes `chain01`, `chain02`..., each carried by the one before), in `turns` that say nothing of it: laid
/// straight out by its maker, it would stand there (the player, 13/12: "comme si elle est horizontale"). It hangs, kept before
/// the chest. The same rule as tools/providers/cc2_models.py `hung`, without its swing.
pub fn hang(skeleton: &Skeleton, turns: &mut [Quat]) {
    /// How far before the chest each point after the first is at least, how far to his left, how long the last one is (metres).
    const BEFORE: [f32; 5] = [0.06, 0.13, 0.17, 0.17, 0.17];
    const SIDE: f32 = 0.09;
    const PAST: f32 = 0.1;
    let Some(first) = skeleton.bones.iter().position(|b| b.name == "chain01") else { return };
    let Some(on) = skeleton.bones.iter().position(|b| b.role == "chest") else { return };
    let mut links = vec![first];
    while let Some(next) = skeleton.bones.iter().position(|b| b.parent == links.last().copied() && b.name.starts_with("chain")) {
        links.push(next);
    }
    if links.len() < 2 || links.len() > BEFORE.len() || turns.len() != skeleton.len() || on >= first {
        return;
    }
    let add = |a: V3, b: V3| -> V3 { std::array::from_fn(|i| a[i] + b[i]) };
    let sub = |a: V3, b: V3| -> V3 { std::array::from_fn(|i| a[i] - b[i]) };
    let long = |v: V3| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    // What each link is at rest, the last one as the one before it.
    let mut rest: Vec<V3> = links[1..].iter().map(|i| skeleton.bones[*i].rest_translation).collect();
    let last = rest[rest.len() - 1];
    rest.push(last.map(|v| v * PAST / long(last).max(1.0e-6)));
    let at = posed(skeleton, turns, [0.0; 3]);
    let (chest, from) = (at[on], at[first].1);
    let mut points = vec![from];
    for r in &rest {
        points.push(add(points[points.len() - 1], [0.0, 0.0, -long(*r)]));
    }
    for _ in 0..24 {
        for k in 0..rest.len() {
            let mut own = rotate(conj(chest.0), sub(points[k + 1], chest.1));
            own[1] = own[1].max(BEFORE[k]);
            own[0] = own[0].min(-SIDE);
            let to = add(rotate(chest.0, own), chest.1);
            let d = sub(add(to, [0.0, 0.0, -0.01]), points[k]);
            let l = long(rest[k]) / long(d).max(1.0e-6);
            points[k + 1] = add(points[k], d.map(|v| v * l));
        }
    }
    let mut turn = skeleton.bones[first].parent.map_or(IDENTITY, |p| turns[p]);
    for (k, i) in links.iter().enumerate() {
        let l = long(rest[k]).max(1.0e-6);
        let was = rotate(turn, rest[k].map(|v| v / l));
        let to = sub(points[k + 1], points[k]).map(|v| v / l);
        let half = [was[1] * to[2] - was[2] * to[1], was[2] * to[0] - was[0] * to[2], was[0] * to[1] - was[1] * to[0], 1.0 + (0..3).map(|i| was[i] * to[i]).sum::<f32>()];
        if half[3] > 1.0e-3 {
            turn = normalize(mul(normalize(half), turn));
        }
        turns[*i] = turn;
    }
}

/// The turns between `a` and `b` (the body's, not each node's against the one that carries it), `k` of the way: each
/// joint goes from how the first bends it to how the second does, so that none is ever bent further than both.
pub fn between(skeleton: &Skeleton, a: &[Quat], b: &[Quat], k: f32) -> Vec<Quat> {
    let mut out: Vec<Quat> = Vec::with_capacity(a.len());
    for (i, bone) in skeleton.bones.iter().enumerate() {
        out.push(match bone.parent {
            Some(p) => normalize(mul(out[p], slerp(mul(conj(a[p]), a[i]), mul(conj(b[p]), b[i]), k))),
            None => slerp(a[i], b[i], k),
        });
    }
    out
}

/// The turns of `a` gone on as they went since `b`, a step further (the picture ahead of the last one told).
pub fn ahead(now: &mut [Quat], before: &[Quat]) {
    for (q, was) in now.iter_mut().zip(before) {
        if crate::skel::angle(*was, *q) < 40.0 {
            *q = normalize(mul(mul(*q, conj(*was)), *q));
        }
    }
}

/// The faces of such a model: its mouth (an index of the source's shapes) and whether the eyes are closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub mouth: u8,
    pub closed: bool,
}

/// Shapes of the mouth: shut, teeth clenched, then three to speak with, then a shout (the forms that have one; the
/// others clench their teeth).
pub const SHUT: u8 = 0;
pub const CLENCHED: u8 = 1;
pub const SHOUT: u8 = 5;

impl Face {
    /// The same while a voice runs: a mouth at rest takes the three shapes it has to speak with, in turn.
    pub fn speaking(self, now: u64) -> Face {
        Face { mouth: if self.mouth == SHUT { 2 + ((now / 110) % 3) as u8 } else { self.mouth }, ..self }
    }
}

/// The face he has at `now` in `clip`. OURS, not the source's (there, the voice's own track moves the mouth, and the
/// eyes blink by chance): shut at rest; teeth clenched while he strikes, is struck or gathers his ki; a shout when the
/// beam leaves or the form changes; a blink every three to five seconds.
pub fn face(clip: Option<&str>, now: u64) -> Face {
    let beat = now / 4000;
    let closed = now % 4000 > 1000 + (beat.wrapping_mul(2_654_435_761) >> 7) % 2800 && now % 4000 < 1120 + (beat.wrapping_mul(2_654_435_761) >> 7) % 2800;
    let move_ = clip.and_then(|c| c.splitn(3, '_').nth(2)).unwrap_or_default();
    let any = |words: &[&str]| words.iter().any(|w| move_.split('_').any(|m| m == *w || m.trim_end_matches(|c: char| c.is_ascii_digit()) == *w));
    let mouth = if any(&["thrust", "beam", "burst", "transform", "fire", "shout"]) {
        SHOUT
    } else if any(&["hit", "rush", "charge", "stance", "crush", "thrown", "blown", "hurt", "stun", "down", "fall", "struggle", "clash", "trade", "heavy", "smash", "slam", "lift"]) {
        CLENCHED
    } else {
        SHUT
    };
    Face { mouth, closed: closed && mouth != SHOUT }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Vec<u8> {
        let t = "nodes = [\"node_03\", \"node_10\", \"node_11\"]\nparents = [-1, 0, 1]\nroles = [\"hips\", \"\", \"chest\"]\njoints = [0, -1, 1]\nplaces = [[0, 0, 0], [0.0, 0.0, 0.2], [0.0, 0.0, 0.5]]\n[clips]\ngk_base_hover = [0, 2, 1]\n";
        let mut b = b"VTRN".to_vec();
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&(t.len() as u32).to_le_bytes());
        b.extend_from_slice(t.as_bytes());
        let half = (std::f32::consts::FRAC_1_SQRT_2 * 32767.0) as i16;
        for q in [[0, 0, 0, 32767], [half, 0, 0, half]] {
            b.extend(q.iter().flat_map(|v: &i16| v.to_le_bytes()));
        }
        b
    }

    #[test]
    fn a_node_our_skeleton_has_not_carries_what_is_above_it() {
        let n = Nodes::parse(&small()).expect("sound");
        assert!(n.has("gk_base_hover") && n.pose("gk_ssj_hover", 0.0).is_none());
        let end = n.pose("gk_base_hover", 1000.0).unwrap();
        // The lower spine turned a quarter about his right: the chest 0.2 up, then 0.3 back.
        let at = n.skeleton.fk(&end)[2].1;
        assert!((at[1] + 0.3).abs() < 1e-3 && (at[2] - 0.2).abs() < 1e-3, "{at:?}");
        let mut joints = [[0.0; 3]; JOINTS.len()];
        joints[0] = [1.0, 2.0, 3.0];
        joints[1] = [1.0, 2.0, 3.5];
        joints[2] = [1.0, 2.0, 3.8];
        n.place(&n.skeleton.fk(&end), &mut joints, 1.0);
        assert!((joints[1][1] - 1.7).abs() < 1e-3 && (joints[1][2] - 3.2).abs() < 1e-3);
        assert!((joints[2][2] - joints[1][2] - 0.3).abs() < 1e-3, "the neck went with the chest");
        assert_eq!(joints[0], [1.0, 2.0, 3.0]);
    }

    /// SIX's fox, 3.3 times a man, has his own nodes (his tails move with them, 18/12); a body past the largest has none.
    #[test]
    fn a_giant_is_read_and_what_is_past_the_largest_is_not() {
        let sized = |size: f32| {
            let b = small();
            let len = u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize;
            let text = format!("size = {size:.3}\n{}", std::str::from_utf8(&b[12..12 + len]).unwrap());
            let mut out = b"VTRN".to_vec();
            out.extend_from_slice(&2u32.to_le_bytes());
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
            out.extend_from_slice(&b[12 + len..]);
            Nodes::parse(&out)
        };
        assert!((sized(3.305).expect("the fox").size - 3.305).abs() < 1e-6);
        assert!(sized(LARGEST + 1.0).is_err());
    }

    /// Straight to his left at rest, it hangs before his chest whichever way he leans, and no link of it is longer.
    #[test]
    fn a_chain_hangs_in_a_pose_that_says_nothing_of_it() {
        let t = "nodes = [\"a\", \"chest\", \"l collar01\", \"chain01\", \"chain02\", \"chain03\"]\nparents = [-1, 0, 1, 2, 3, 4]\nroles = [\"hips\", \"chest\", \"\", \"\", \"\", \"\"]\nplaces = [[0, 0, 0], [0, 0, 0.5], [-0.1, 0.1, 0.7], [-0.13, 0.1, 0.7], [-0.2, 0.1, 0.7], [-0.27, 0.1, 0.7]]\n";
        let s = skeleton_of(&t.parse().unwrap()).unwrap();
        for lean in [0.0f32, 0.4, -0.4] {
            let lean = [(lean / 2.0).sin(), 0.0, 0.0, (lean / 2.0).cos()];
            let mut turns = vec![lean; s.len()];
            hang(&s, &mut turns);
            let at = posed(&s, &turns, [0.0; 3]);
            let d: V3 = std::array::from_fn(|i| at[5].1[i] - at[3].1[i]);
            assert!(d[2] < -0.1, "{d:?}");
            assert!((1..4).all(|i| turns[i.min(2)] == lean));
            let tip = rotate(conj(at[1].0), std::array::from_fn(|i| at[5].1[i] - at[1].1[i]));
            assert!(tip[1] > 0.11 && tip[0] < -0.08, "{tip:?}");
        }
        let mut other = vec![IDENTITY; 3];
        hang(&Nodes::parse(&small()).unwrap().skeleton, &mut other);
        assert_eq!(other, [IDENTITY; 3]);
    }

    /// A node pushed out and made larger in a clip: there at its moment, half of it half way, none of it in another clip.
    #[test]
    fn a_node_is_stretched_and_put_back() {
        let t = "nodes = [\"a\", \"b\", \"c\"]\nparents = [-1, 0, 1]\njoints = [0, -1, 1]\nplaces = [[0, 0, 0], [0.0, 0.0, 0.2], [0.0, 0.0, 0.5]]\n[clips]\npunch = [0, 2]\n[bent]\npunch = [0, 2]\n";
        let mut b = b"VTRN".to_vec();
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&(t.len() as u32).to_le_bytes());
        b.extend_from_slice(t.as_bytes());
        for r in [[0i16, 0, 0, 1024, 0, 0, 0, 1024, 0, 0, 0, 1024], [0, 4096, 0, 2048, 0, 0, 0, 2048, 0, 0, 0, 3072]] {
            b.extend(r.iter().flat_map(|v| v.to_le_bytes()));
        }
        let n = Nodes::parse(&b).expect("sound");
        let end = n.bent("punch", 1000.0);
        assert_eq!((end.len(), end[0].node, end[0].place), (1, 2, [0.0, 1.0, 0.3]));
        assert_eq!(end[0].by, [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 3.0]]);
        assert_eq!(n.skeleton.fk(&n.pose("punch", 1000.0).unwrap())[2].1, [0.0, 1.0, 0.5]);
        let half = bent_between(&n.skeleton, &end, &[], 0.5);
        assert_eq!((half[0].place, half[0].by[2][2]), ([0.0, 0.5, 0.3], 2.0));
        assert!(n.bent("kick", 0.0).is_empty() && bent_between(&n.skeleton, &end, &[], 1.0).is_empty());
        let world = posed_bent(&n.skeleton, &[IDENTITY; 3], &end, [1.0, 0.0, 0.0]);
        assert_eq!((world[1].1, world[2].1), ([1.0, 0.0, 0.2], [1.0, 1.0, 0.5]));
    }

    /// What a body hides stays hidden with nothing of its own playing, comes out as a clip that shows it comes in, and
    /// stays hidden under a clip that says nothing of it; the others go as before.
    #[test]
    fn what_he_carries_is_hidden_until_a_clip_shows_it() {
        let skel = Nodes::parse(&small()).expect("sound").skeleton;
        let none = bent_over_hidden(&skel, &[2], &[], 0.0);
        assert_eq!(none, vec![Bent::hidden(2)]);
        assert_eq!(posed_bent(&skel, &[IDENTITY; 3], &none, [0.0; 3])[2].1, posed_bent(&skel, &[IDENTITY; 3], &none, [0.0; 3])[1].1);
        let shown = Bent { node: 2, place: [0.0, 0.0, 0.3], by: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
        let half = bent_over_hidden(&skel, &[2], &[shown], 0.5);
        assert_eq!((half.len(), half[0].place, half[0].by[1][1]), (1, [0.0, 0.0, 0.15], 0.5));
        assert_eq!(bent_over_hidden(&skel, &[2], &[shown], 1.0), vec![shown]);
        let other = Bent { node: 1, ..shown };
        let under = bent_over_hidden(&skel, &[2], &[other], 1.0);
        assert!(under.contains(&other) && under.contains(&Bent::hidden(2)));
        assert_eq!(bent_over_hidden(&skel, &[], &[other], 0.5), bent_between(&skel, &[], &[other], 0.5));
        assert!(bent_over_hidden(&skel, &[], &[], 0.0).is_empty());
    }

    #[test]
    fn a_shorter_body_has_its_feet_on_the_same_ground() {
        let mut n = Nodes::parse(&small()).expect("sound");
        n.size = 0.8;
        let rest = n.skeleton.fk(&n.skeleton.rest());
        for (up, hips) in [(0.0, -0.19), (GROUND, GROUND), (1.0, 0.61)] {
            let mut joints = [[0.0, 0.0, up]; JOINTS.len()];
            n.place(&rest, &mut joints, 1.0);
            assert!((joints[0][2] - hips).abs() < 1e-4, "{up}: {}", joints[0][2]);
            assert!((joints[1][2] - hips - 0.5).abs() < 1e-4, "its own bones keep their lengths");
        }
    }

    #[test]
    fn a_broken_file_is_refused() {
        let mut b = small();
        b.truncate(b.len() - 8);
        assert!(Nodes::parse(&b).is_err());
        assert!(Nodes::parse(b"VMDL").is_err());
    }

    #[test]
    fn the_face_follows_what_he_does() {
        assert_eq!(face(Some("gk_ssj_kame_thrust"), 0).mouth, SHOUT);
        assert_eq!(face(Some("gk_ssj3_rush_4"), 0).mouth, CLENCHED);
        assert_eq!(face(Some("gk_base_hover"), 0).mouth, SHUT);
        assert_eq!([0, 110, 220, 330].map(|t| face(None, 0).speaking(t).mouth), [2, 3, 4, 2]);
        assert_eq!(face(Some("gk_ssj3_rush_4"), 0).speaking(110).mouth, CLENCHED);
        let shut = (0..40_000u64).step_by(10).filter(|t| face(None, *t).closed).count();
        assert!((60..240).contains(&shut), "about ten blinks in forty seconds: {shut}");
    }
}
