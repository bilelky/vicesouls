//! LOCAL (VICE SOULS step 0B, 12/12/2026, docs/custom/VICESOULS_SPEC_0A.md): a named skeleton (any number of bones,
//! each with a parent, a role, and its rest rotation and translation in its parent's frame), the forward kinematics
//! that turn local rotations into world positions, and the pose operations the runtime will layer: a blend under a
//! mask, an additive delta, a left/right mirror. It carries the `[rest]` block of a VANM v2 clip and the `SKEL` block
//! of a VMDL (both the same TOML). Nothing here touches the title: pure data, every function total on sound input.
//!
//! Quaternions are `[x, y, z, w]`, right-handed; `mul(a, b)` is the rotation `b` then `a` (as tools/vsanim/quat.py).
//! A bone's local rotation is its full rotation in its parent's frame, rest included: the rest pose is one pose
//! among others.

use std::collections::HashMap;

use crate::scene::JOINTS;

pub type Quat = [f32; 4];
pub type V3 = [f32; 3];

pub const IDENTITY: Quat = [0.0, 0.0, 0.0, 1.0];

pub fn mul(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

pub fn conj(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

pub fn normalize(q: Quat) -> Quat {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if n > 1e-12 && n.is_finite() { [q[0] / n, q[1] / n, q[2] / n, q[3] / n] } else { IDENTITY }
}

pub fn rotate(q: Quat, v: V3) -> V3 {
    let (u, w) = ([q[0], q[1], q[2]], q[3]);
    let t = cross(u, v);
    let t = [2.0 * t[0], 2.0 * t[1], 2.0 * t[2]];
    let c = cross(u, t);
    [v[0] + w * t[0] + c[0], v[1] + w * t[1] + c[1], v[2] + w * t[2] + c[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The rotation `t` of the way from `a` to `b` (`t` 0 to 1), by the shortest arc (normalized lerp: enough for the
/// small steps of a blend, and cheap).
pub fn slerp(a: Quat, b: Quat, t: f32) -> Quat {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let s = if dot < 0.0 { -1.0 } else { 1.0 };
    normalize([a[0] + (s * b[0] - a[0]) * t, a[1] + (s * b[1] - a[1]) * t, a[2] + (s * b[2] - a[2]) * t, a[3] + (s * b[3] - a[3]) * t])
}

/// The angle in degrees between two rotations.
pub fn angle(a: Quat, b: Quat) -> f32 {
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]).abs().min(1.0);
    2.0 * dot.acos().to_degrees()
}

/// The rotation whose columns are `x`, `y` and `x` cross `y` (unit, square to each other).
pub fn from_axes(x: V3, y: V3) -> Quat {
    let z = cross(x, y);
    let m = [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]];
    let t = m[0][0] + m[1][1] + m[2][2];
    normalize(if t > 0.0 {
        let s = (t + 1.0).sqrt() * 2.0;
        [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, 0.25 * s]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        [0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s, (m[2][1] - m[1][2]) / s]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        [(m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s, (m[0][2] - m[2][0]) / s]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        [(m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s, (m[1][0] - m[0][1]) / s]
    })
}

/// The rotation of `angle` radians about the unit `axis`.
pub fn about(axis: V3, angle: f32) -> Quat {
    let (s, c) = (angle * 0.5).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// The bone a joint of the drawing hangs from (tools/vsanim/vs64.py `_parent`).
pub(crate) fn vs64_parent(name: &str) -> Option<String> {
    let own = |p: &str| Some(p.to_owned());
    match name {
        "SKEL_Pelvis" => return None,
        "SKEL_Spine3" => return own("SKEL_Pelvis"),
        "SKEL_Neck_1" => return own("SKEL_Spine3"),
        "SKEL_Head" => return own("SKEL_Neck_1"),
        _ => {}
    }
    if let Some((bone, _)) = name.split_once('+') {
        return own(bone);
    }
    let side = name.get(5..6)?;
    let part = name.get(7..)?;
    Some(match part {
        "UpperArm" => "SKEL_Spine3".to_owned(),
        "Forearm" => format!("SKEL_{side}_UpperArm"),
        "Hand" => format!("SKEL_{side}_Forearm"),
        "Thigh" => "SKEL_Pelvis".to_owned(),
        "Calf" => format!("SKEL_{side}_Thigh"),
        "Foot" => format!("SKEL_{side}_Calf"),
        "Toe0" => format!("SKEL_{side}_Foot"),
        f => {
            let finger = f.strip_prefix("Finger")?;
            let n = finger.get(..1)?;
            match finger.get(1..)? {
                "0" => format!("SKEL_{side}_Hand"),
                "1" => format!("SKEL_{side}_Finger{n}0"),
                "2" => format!("SKEL_{side}_Finger{n}1"),
                _ => format!("SKEL_{side}_Finger{n}2"),
            }
        }
    })
}

/// The joint a bone's x axis points at (tools/vsanim/vs64.py `POINTS_AT`); `None`: the parent's frame.
fn vs64_points_at(name: &str) -> Option<String> {
    let own = |p: &str| Some(p.to_owned());
    match name {
        "SKEL_Pelvis" => return own("SKEL_Spine3"),
        "SKEL_Spine3" => return own("SKEL_Neck_1"),
        "SKEL_Neck_1" => return own("SKEL_Head"),
        "SKEL_Head" => return own("SKEL_Head+Y"),
        _ if name.contains('+') => return None,
        _ => {}
    }
    let side = name.get(5..6)?;
    Some(match name.get(7..)? {
        "UpperArm" => format!("SKEL_{side}_Forearm"),
        "Forearm" => format!("SKEL_{side}_Hand"),
        "Hand" => format!("SKEL_{side}_Hand+X"),
        "Thigh" => format!("SKEL_{side}_Calf"),
        "Calf" => format!("SKEL_{side}_Foot"),
        "Foot" => format!("SKEL_{side}_Toe0"),
        f => {
            let finger = f.strip_prefix("Finger")?;
            let n = finger.get(..1)?;
            match finger.get(1..)? {
                "0" => format!("SKEL_{side}_Finger{n}1"),
                "1" => format!("SKEL_{side}_Finger{n}2"),
                "2" => format!("SKEL_{side}_Finger{n}_Tip"),
                _ => return None,
            }
        }
    })
}

/// A joint's role (tools/vsanim/vs64.py `_role`); empty for a mark.
fn vs64_role(name: &str) -> String {
    match name {
        "SKEL_Pelvis" => return "hips".into(),
        "SKEL_Spine3" => return "chest".into(),
        "SKEL_Neck_1" => return "neck".into(),
        "SKEL_Head" => return "head".into(),
        _ if name.contains('+') => return String::new(),
        _ => {}
    }
    let (Some(side), Some(part)) = (name.get(5..6), name.get(7..)) else { return String::new() };
    match part {
        "Toe0" => format!("toe_{side}"),
        "UpperArm" | "Forearm" | "Hand" | "Thigh" | "Calf" | "Foot" => format!("{}_{side}", part.to_ascii_lowercase()),
        f => {
            let Some(finger) = f.strip_prefix("Finger") else { return String::new() };
            let n: usize = finger.get(..1).and_then(|c| c.parse().ok()).unwrap_or(0);
            let which = ["thumb", "index", "middle", "ring", "pinky"][n.min(4)];
            match finger.get(1..) {
                Some("0") => format!("{which}_1_{side}"),
                Some("1") => format!("{which}_2_{side}"),
                Some("2") => format!("{which}_3_{side}"),
                _ => format!("{which}_tip_{side}"),
            }
        }
    }
}

/// The rotation mirrored across the plane x = 0 (right and left exchanged in a frame whose x is the body's right).
pub fn mirror_x(q: Quat) -> Quat {
    [q[0], -q[1], -q[2], q[3]]
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub role: String,
    pub rest_rotation: Quat,
    pub rest_translation: V3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    pub name: String,
    pub bones: Vec<Bone>,
}

/// A pose: one local rotation per bone, and the local translation of the bones that have one (the others at rest).
#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    pub rotations: Vec<Quat>,
    pub translations: Vec<Option<V3>>,
}

impl Skeleton {
    /// The drawing's own skeleton (`vs64`) from a model's bind joints, as tools/vsanim/vs64.py derives it for the clips
    /// (the same hierarchy, the same rest frames: x along the bone, y from the hips, the shoulders, the head's or the
    /// hand's own marks): what a model installed without a `SKEL` block is turned by. `None` when a bone has no
    /// length (an older model without the marks or the fingers: the position path draws it).
    pub fn vs64(bind: &[V3]) -> Option<Skeleton> {
        if bind.len() != JOINTS.len() || !bind.iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let at = |n: &str| JOINTS.iter().position(|(x, _)| *x == n);
        let sub = |a: V3, b: V3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let unit = |v: V3| {
            let n = dot(v, v).sqrt();
            (n > 1e-6 && n.is_finite()).then(|| [v[0] / n, v[1] / n, v[2] / n])
        };
        // `side` made square to `x`.
        let across = |side: V3, x: V3| {
            let k = dot(side, x);
            unit([side[0] - k * x[0], side[1] - k * x[1], side[2] - k * x[2]])
        };
        let hips = sub(bind[at("SKEL_R_Thigh")?], bind[at("SKEL_L_Thigh")?]);
        let shoulders = sub(bind[at("SKEL_R_UpperArm")?], bind[at("SKEL_L_UpperArm")?]);
        let mut world: Vec<(Quat, V3)> = Vec::with_capacity(JOINTS.len());
        let mut bones = Vec::with_capacity(JOINTS.len());
        for (i, (name, _)) in JOINTS.iter().enumerate() {
            let parent = match vs64_parent(name) {
                Some(p) => Some(at(&p).filter(|p| *p < i)?),
                None => None,
            };
            let rot = match vs64_points_at(name) {
                // A mark, a toe, a finger's tip: its parent's frame.
                None => world[parent?].0,
                Some(target) => {
                    let x = unit(sub(bind[at(&target)?], bind[i]))?;
                    let y = if matches!(*name, "SKEL_Pelvis") || ["Thigh", "Calf", "Foot"].iter().any(|k| name.contains(k)) {
                        across(hips, x)
                    } else if matches!(*name, "SKEL_Spine3" | "SKEL_Neck_1") || ["UpperArm", "Forearm"].iter().any(|k| name.contains(k)) {
                        across(shoulders, x)
                    } else if *name == "SKEL_Head" {
                        across(sub(bind[at("SKEL_Head+Z")?], bind[i]), x)
                    } else if name.ends_with("_Hand") {
                        across(sub(bind[at(&format!("{name}+Y"))?], bind[i]), x)
                    } else {
                        // A finger: across the hand, the thumb by the hand's z; the other one when it lies along it.
                        let side = &name[5..6];
                        let hand = bind[at(&format!("SKEL_{side}_Hand"))?];
                        let hx = sub(bind[at(&format!("SKEL_{side}_Hand+X"))?], hand);
                        let hy = sub(bind[at(&format!("SKEL_{side}_Hand+Y"))?], hand);
                        let hz = cross(hx, hy);
                        let (first, second) = if name.contains("Finger0") { (hy, hz) } else { (hz, hy) };
                        match across(first, x) {
                            Some(y) if dot(unit(first)?, x).abs() <= 0.95 => Some(y),
                            _ => across(second, x),
                        }
                    }?;
                    from_axes(x, y)
                }
            };
            let (rest_rotation, rest_translation) = match parent {
                None => (rot, bind[i]),
                Some(p) => {
                    let inv = conj(world[p].0);
                    (normalize(mul(inv, rot)), rotate(inv, sub(bind[i], bind[p])))
                }
            };
            world.push((rot, bind[i]));
            bones.push(Bone { name: (*name).to_owned(), parent, role: vs64_role(name), rest_rotation, rest_translation });
        }
        Some(Skeleton { name: "vs64".into(), bones })
    }

    /// The skeleton of a TOML table: `skeleton` (name), `bones` (names), `parents` (-1 for a root), `roles`
    /// (optional), `[rest] translation = [[x, y, z], ...]`, `rotation = [[x, y, z, w], ...]`. Parents come before
    /// their children; names are unique; rest rotations are unit.
    pub fn from_toml(t: &toml::Table) -> Result<Skeleton, String> {
        let name = t.get("skeleton").and_then(|v| v.as_str()).ok_or("no skeleton name")?.to_owned();
        let strings = |k: &str| -> Result<Vec<String>, String> {
            t.get(k).and_then(|v| v.as_array()).ok_or(format!("no {k}"))?.iter().map(|v| v.as_str().map(str::to_owned).ok_or(format!("{k}: not a string"))).collect()
        };
        let bones = strings("bones")?;
        let n = bones.len();
        if n == 0 || n > 1024 {
            return Err(format!("{n} bones"));
        }
        let parents: Vec<i64> = t.get("parents").and_then(|v| v.as_array()).ok_or("no parents")?.iter().map(|v| v.as_integer().ok_or("parents: not an integer".to_owned())).collect::<Result<_, _>>()?;
        let roles = strings("roles").unwrap_or_else(|_| vec![String::new(); n]);
        let rest = t.get("rest").and_then(|v| v.as_table()).ok_or("no rest pose")?;
        let floats = |k: &str, w: usize| -> Result<Vec<Vec<f32>>, String> {
            let rows = rest.get(k).and_then(|v| v.as_array()).ok_or(format!("rest: no {k}"))?;
            rows.iter()
                .map(|r| {
                    let r = r.as_array().ok_or(format!("rest.{k}: not a row"))?;
                    if r.len() != w {
                        return Err(format!("rest.{k}: a row of {} values", r.len()));
                    }
                    r.iter().map(|v| v.as_float().or(v.as_integer().map(|i| i as f64)).map(|f| f as f32).ok_or(format!("rest.{k}: not a number"))).collect()
                })
                .collect()
        };
        let (tr, rot) = (floats("translation", 3)?, floats("rotation", 4)?);
        if parents.len() != n || roles.len() != n || tr.len() != n || rot.len() != n {
            return Err(format!("{n} bones but {} parents, {} roles, {} translations, {} rotations", parents.len(), roles.len(), tr.len(), rot.len()));
        }
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let parent = match parents[i] {
                -1 => None,
                p if (0..i as i64).contains(&p) => Some(p as usize),
                p => return Err(format!("bone {}: parent {p} not before it", bones[i])),
            };
            let q = [rot[i][0], rot[i][1], rot[i][2], rot[i][3]];
            let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            if !(0.99..=1.01).contains(&len) || !tr[i].iter().all(|v| v.is_finite() && v.abs() < 100.0) {
                return Err(format!("bone {}: rest not sound", bones[i]));
            }
            out.push(Bone { name: bones[i].clone(), parent, role: roles[i].clone(), rest_rotation: normalize(q), rest_translation: [tr[i][0], tr[i][1], tr[i][2]] });
        }
        let mut seen = std::collections::HashSet::new();
        if !out.iter().all(|b| seen.insert(b.name.as_str())) {
            return Err("a bone named twice".into());
        }
        Ok(Skeleton { name, bones: out })
    }

    /// The same table, written (the `SKEL` block of a VMDL, the `[rest]` of a VANM v2).
    pub fn to_toml(&self) -> toml::Table {
        let mut t = toml::Table::new();
        t.insert("skeleton".into(), self.name.clone().into());
        t.insert("bones".into(), toml::Value::Array(self.bones.iter().map(|b| b.name.clone().into()).collect()));
        t.insert("parents".into(), toml::Value::Array(self.bones.iter().map(|b| toml::Value::Integer(b.parent.map_or(-1, |p| p as i64))).collect()));
        t.insert("roles".into(), toml::Value::Array(self.bones.iter().map(|b| b.role.clone().into()).collect()));
        let row = |v: &[f32]| toml::Value::Array(v.iter().map(|x| toml::Value::Float(f64::from(*x))).collect());
        let mut rest = toml::Table::new();
        rest.insert("translation".into(), toml::Value::Array(self.bones.iter().map(|b| row(&b.rest_translation)).collect()));
        rest.insert("rotation".into(), toml::Value::Array(self.bones.iter().map(|b| row(&b.rest_rotation)).collect()));
        t.insert("rest".into(), toml::Value::Table(rest));
        t
    }

    /// [`from_toml`] on text.
    pub fn from_text(text: &str) -> Result<Skeleton, String> {
        Self::from_toml(&text.parse::<toml::Table>().map_err(|e| format!("skeleton: {e}"))?)
    }

    /// [`to_toml`] as text.
    pub fn to_text(&self) -> String {
        toml::to_string(&self.to_toml()).unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.bones.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bones.is_empty()
    }

    pub fn index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    pub fn by_role(&self, role: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.role == role)
    }

    pub fn rest(&self) -> Pose {
        Pose { rotations: self.bones.iter().map(|b| b.rest_rotation).collect(), translations: vec![None; self.bones.len()] }
    }

    /// World rotation and position of every bone for `pose`.
    pub fn fk(&self, pose: &Pose) -> Vec<(Quat, V3)> {
        let mut out: Vec<(Quat, V3)> = Vec::with_capacity(self.bones.len());
        for (i, b) in self.bones.iter().enumerate() {
            let rot = pose.rotations.get(i).copied().unwrap_or(b.rest_rotation);
            let tr = pose.translations.get(i).copied().flatten().unwrap_or(b.rest_translation);
            out.push(match b.parent {
                None => (rot, tr),
                Some(p) => {
                    let (pr, pt) = out[p];
                    let d = rotate(pr, tr);
                    (normalize(mul(pr, rot)), [pt[0] + d[0], pt[1] + d[1], pt[2] + d[2]])
                }
            });
        }
        out
    }

    /// Local rotations back from world rotations (the inverse of [`fk`]'s rotations).
    pub fn locals(&self, world: &[Quat]) -> Vec<Quat> {
        self.bones.iter().enumerate().map(|(i, b)| match b.parent {
            None => world[i],
            Some(p) => normalize(mul(conj(world[p]), world[i])),
        }).collect()
    }

    /// `pose` with `bone` (and all it carries) turned by `q`, a rotation of the model's own axes: a trunk leant to
    /// the aim, whatever the pose under it.
    pub fn turn(&self, pose: &mut Pose, bone: usize, q: Quat) {
        let world = self.fk(pose);
        let parent = self.bones[bone].parent.map_or(IDENTITY, |p| world[p].0);
        pose.rotations[bone] = normalize(mul(conj(parent), mul(q, world[bone].0)));
    }

    /// The positions of [`JOINTS`] (the drawing's 64 joints) in `pose`, by bone name; `None` when a joint of the
    /// drawing has no bone of that name (a clip of another skeleton: it must be retargeted first).
    pub fn joints(&self, pose: &Pose) -> Option<[V3; JOINTS.len()]> {
        let world = self.fk(pose);
        let at: HashMap<&str, usize> = self.bones.iter().enumerate().map(|(i, b)| (b.name.as_str(), i)).collect();
        let mut out = [[0.0f32; 3]; JOINTS.len()];
        for (j, (name, _)) in JOINTS.iter().enumerate() {
            out[j] = world[*at.get(name)?].1;
        }
        Some(out)
    }

    /// Whether every joint of the drawing has a bone here.
    pub fn covers_joints(&self) -> bool {
        JOINTS.iter().all(|(n, _)| self.index(n).is_some())
    }

    /// The bones under `root` (itself included), for a mask.
    pub fn subtree(&self, root: usize) -> Vec<bool> {
        let mut m = vec![false; self.bones.len()];
        for i in 0..self.bones.len() {
            m[i] = i == root || self.bones[i].parent.is_some_and(|p| m[p]);
        }
        m
    }

    /// A named mask: `full`, `upper` (the chest's subtree), `lower` (the hips' other children: the legs), or a bone
    /// name (its subtree).
    pub fn mask(&self, name: &str) -> Option<Vec<bool>> {
        match name {
            "full" | "" => Some(vec![true; self.bones.len()]),
            "upper" => Some(self.subtree(self.by_role("chest")?)),
            "lower" => {
                let upper = self.subtree(self.by_role("chest")?);
                let hips = self.by_role("hips")?;
                Some((0..self.bones.len()).map(|i| i != hips && !upper[i]).collect())
            }
            n => Some(self.subtree(self.index(n)?)),
        }
    }

    /// The bone on the other side of `i` (`_R` and `_L` exchanged in its name or role), itself when it has none.
    pub fn mirror_of(&self, i: usize) -> usize {
        let swap = |s: &str| -> Option<String> {
            if let Some(p) = s.find("_R_") { return Some(format!("{}_L_{}", &s[..p], &s[p + 3..])); }
            if let Some(p) = s.find("_L_") { return Some(format!("{}_R_{}", &s[..p], &s[p + 3..])); }
            if let Some(r) = s.strip_suffix("_R") { return Some(format!("{r}_L")); }
            if let Some(l) = s.strip_suffix("_L") { return Some(format!("{l}_R")); }
            None
        };
        let b = &self.bones[i];
        swap(&b.name).and_then(|n| self.index(&n)).or_else(|| swap(&b.role).and_then(|r| self.by_role(&r))).unwrap_or(i)
    }

    /// `pose` mirrored left to right: each bone's world rotation relative to its rest is reflected across x = 0 and
    /// handed to the bone on the other side (so the frames' own conventions, which differ between the two sides, are
    /// left alone), translations have their x negated. Exact when the rest pose is itself symmetric.
    pub fn mirror(&self, pose: &Pose) -> Pose {
        let rest = self.fk(&self.rest());
        let cur = self.fk(pose);
        let mut world = vec![IDENTITY; self.bones.len()];
        for i in 0..self.bones.len() {
            let m = self.mirror_of(i);
            let delta = mul(cur[m].0, conj(rest[m].0));
            world[i] = normalize(mul(mirror_x(delta), rest[i].0));
        }
        let translations = (0..self.bones.len())
            .map(|i| {
                let m = self.mirror_of(i);
                pose.translations.get(m).copied().flatten().map(|t| {
                    // The translation lives in the parent's frame: take it to the world, reflect, bring it back.
                    let p = self.bones[m].parent;
                    let w = p.map_or(t, |p| rotate(cur[p].0, t));
                    let w = [-w[0], w[1], w[2]];
                    self.bones[i].parent.map_or(w, |p| rotate(conj(world[p]), w))
                })
            })
            .collect();
        Pose { rotations: self.locals(&world), translations }
    }
}

/// `a` towards `b` by `weight` on the bones of `mask` (all when `None`); the translations too.
pub fn blend(a: &Pose, b: &Pose, weight: f32, mask: Option<&[bool]>) -> Pose {
    let n = a.rotations.len();
    let on = |i: usize| mask.is_none_or(|m| m.get(i).copied().unwrap_or(false));
    Pose {
        rotations: (0..n).map(|i| if on(i) { slerp(a.rotations[i], b.rotations[i], weight) } else { a.rotations[i] }).collect(),
        translations: (0..n)
            .map(|i| match (a.translations.get(i).copied().flatten(), b.translations.get(i).copied().flatten()) {
                (Some(x), Some(y)) if on(i) => Some([x[0] + (y[0] - x[0]) * weight, x[1] + (y[1] - x[1]) * weight, x[2] + (y[2] - x[2]) * weight]),
                (x, y) => if on(i) && weight >= 1.0 { y } else { x },
            })
            .collect(),
    }
}

/// `base` with the change from `reference` to `layer` added on top, scaled by `weight`, on the bones of `mask`: an
/// additive layer (a breath, a flinch) over any pose. Translations: the difference added.
pub fn additive(base: &Pose, layer: &Pose, reference: &Pose, weight: f32, mask: Option<&[bool]>) -> Pose {
    let n = base.rotations.len();
    let on = |i: usize| mask.is_none_or(|m| m.get(i).copied().unwrap_or(false));
    Pose {
        rotations: (0..n)
            .map(|i| {
                if !on(i) {
                    return base.rotations[i];
                }
                let delta = slerp(IDENTITY, mul(layer.rotations[i], conj(reference.rotations[i])), weight);
                normalize(mul(delta, base.rotations[i]))
            })
            .collect(),
        translations: (0..n)
            .map(|i| {
                let b = base.translations.get(i).copied().flatten();
                match (layer.translations.get(i).copied().flatten(), reference.translations.get(i).copied().flatten(), b) {
                    (Some(l), Some(r), Some(b)) if on(i) => Some([b[0] + (l[0] - r[0]) * weight, b[1] + (l[1] - r[1]) * weight, b[2] + (l[2] - r[2]) * weight]),
                    _ => b,
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small symmetric body: pelvis, chest, each side an upper arm and a forearm; rest frames x along the bone, y
    /// the hips' line (the right side's) or its opposite (the left's, as frames_twisted gives them: the same world y
    /// for both sides, which is why the mirror works on deltas).
    fn body() -> Skeleton {
        let from_axes = |x: V3, y: V3| -> Quat {
            let z = cross(x, y);
            // Shepperd, trace branch is enough for these frames.
            let m = [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]];
            let t = m[0][0] + m[1][1] + m[2][2];
            if t > 0.0 {
                let s = (t + 1.0).sqrt() * 2.0;
                normalize([(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, 0.25 * s])
            } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
                let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
                normalize([0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s, (m[2][1] - m[1][2]) / s])
            } else if m[1][1] > m[2][2] {
                let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
                normalize([(m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s, (m[0][2] - m[2][0]) / s])
            } else {
                let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
                normalize([(m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s, (m[1][0] - m[0][1]) / s])
            }
        };
        // World positions (x right, y ahead, z up) and world frames.
        let pos = [[0.0, 0.0, 1.0], [0.0, 0.0, 1.4], [0.2, 0.0, 1.4], [0.5, 0.0, 1.4], [-0.2, 0.0, 1.4], [-0.5, 0.0, 1.4]];
        let world = [
            from_axes([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            from_axes([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            from_axes([1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            from_axes([1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            from_axes([-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            from_axes([-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ];
        let names = ["hips", "chest", "upperarm_R", "forearm_R", "upperarm_L", "forearm_L"];
        let parents = [None, Some(0), Some(1), Some(2), Some(1), Some(4)];
        let bones = (0..6)
            .map(|i| {
                let (rot, tr) = match parents[i] {
                    None => (world[i], pos[i]),
                    Some(p) => (normalize(mul(conj(world[p]), world[i])), rotate(conj(world[p]), [pos[i][0] - pos[p][0], pos[i][1] - pos[p][1], pos[i][2] - pos[p][2]])),
                };
                Bone { name: names[i].to_owned(), parent: parents[i], role: names[i].to_owned(), rest_rotation: rot, rest_translation: tr }
            })
            .collect();
        Skeleton { name: "six".into(), bones }
    }

    fn close(a: V3, b: V3) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-4)
    }

    fn axis_angle(axis: V3, deg: f32) -> Quat {
        let (s, c) = (deg.to_radians() / 2.0).sin_cos();
        [axis[0] * s, axis[1] * s, axis[2] * s, c]
    }

    #[test]
    fn the_rest_pose_comes_back_through_fk_and_the_toml_round_trips() {
        let sk = body();
        let w = sk.fk(&sk.rest());
        assert!(close(w[3].1, [0.5, 0.0, 1.4]) && close(w[5].1, [-0.5, 0.0, 1.4]), "{w:?}");
        let text = toml::to_string(&sk.to_toml()).unwrap();
        let back = Skeleton::from_toml(&text.parse::<toml::Table>().unwrap()).unwrap();
        assert_eq!(back.name, "six");
        for (a, b) in back.bones.iter().zip(&sk.bones) {
            assert!(angle(a.rest_rotation, b.rest_rotation) < 1e-3 && close(a.rest_translation, b.rest_translation), "{a:?} {b:?}");
        }
        assert_eq!(sk.locals(&w.iter().map(|x| x.0).collect::<Vec<_>>()).iter().zip(&sk.bones).map(|(a, b)| angle(*a, b.rest_rotation)).fold(0.0, f32::max) < 1e-3, true);
    }

    #[test]
    fn a_table_that_is_not_sound_is_refused() {
        let sk = body();
        let mut t = sk.to_toml();
        t.insert("parents".into(), toml::Value::Array(vec![toml::Value::Integer(-1), 0.into(), 5.into(), 2.into(), 1.into(), 4.into()]));
        assert!(Skeleton::from_toml(&t).unwrap_err().contains("parent 5"));
        let mut t = sk.to_toml();
        t.remove("rest");
        assert!(Skeleton::from_toml(&t).is_err());
        let mut t = sk.to_toml();
        t.insert("bones".into(), toml::Value::Array(vec!["a".into(); 6]));
        assert!(Skeleton::from_toml(&t).unwrap_err().contains("twice"));
    }

    #[test]
    fn the_right_forearm_bent_up_mirrors_to_the_left_forearm_bent_up() {
        let sk = body();
        let mut pose = sk.rest();
        // The right elbow bends: the forearm turns 90 degrees about the world y (ahead) so its hand drops.
        let world_delta = axis_angle([0.0, 1.0, 0.0], 90.0);
        let rest = sk.fk(&sk.rest());
        let new_world = mul(world_delta, rest[3].0);
        pose.rotations[3] = normalize(mul(conj(rest[2].0), new_world));
        let w = sk.fk(&pose);
        assert!(close(w[3].1, [0.5, 0.0, 1.4]), "the forearm's start stays: {:?}", w[3].1);
        // Its end (a point 0.3 along its x) dropped.
        let end = rotate(w[3].0, [0.3, 0.0, 0.0]);
        assert!(close(end, [0.0, 0.0, -0.3]), "{end:?}");
        let m = sk.mirror(&pose);
        let wm = sk.fk(&m);
        assert!(close(wm[5].1, [-0.5, 0.0, 1.4]), "{:?}", wm[5].1);
        let end_l = rotate(wm[5].0, [0.3, 0.0, 0.0]);
        assert!(close(end_l, [0.0, 0.0, -0.3]), "the left hand drops too: {end_l:?}");
        assert!(angle(wm[3].0, rest[3].0) < 1e-3, "the right arm is back at rest");
        // Mirroring twice gives the pose back.
        let twice = sk.mirror(&m);
        for i in 0..6 {
            assert!(angle(twice.rotations[i], pose.rotations[i]) < 1e-2, "bone {i}");
        }
        // A hips translation has its x negated.
        pose.translations[0] = Some([0.1, 0.2, 1.0]);
        assert!(close(sk.mirror(&pose).translations[0].unwrap(), [-0.1, 0.2, 1.0]));
    }

    #[test]
    fn masks_blends_and_additive_layers_touch_only_their_bones() {
        let sk = body();
        assert_eq!(sk.mask("upper").unwrap(), [false, true, true, true, true, true]);
        assert_eq!(sk.mask("lower").unwrap(), [false; 6]);
        assert_eq!(sk.mask("upperarm_L").unwrap(), [false, false, false, false, true, true]);
        assert!(sk.mask("nothing").is_none());
        let rest = sk.rest();
        let mut bent = rest.clone();
        bent.rotations[3] = mul(axis_angle([0.0, 0.0, 1.0], 60.0), rest.rotations[3]);
        bent.rotations[5] = mul(axis_angle([0.0, 0.0, 1.0], 60.0), rest.rotations[5]);
        let half = blend(&rest, &bent, 0.5, Some(&sk.mask("upperarm_L").unwrap()));
        assert!(angle(half.rotations[3], rest.rotations[3]) < 1e-3, "the right side is masked out");
        assert!((angle(half.rotations[5], rest.rotations[5]) - 30.0).abs() < 0.1, "{}", angle(half.rotations[5], rest.rotations[5]));
        // Additive: the bend as a delta from rest, laid over a pose where the forearm already turned the other way.
        let mut base = rest.clone();
        base.rotations[5] = mul(axis_angle([0.0, 0.0, 1.0], -20.0), rest.rotations[5]);
        let added = additive(&base, &bent, &rest, 1.0, None);
        assert!((angle(added.rotations[5], rest.rotations[5]) - 40.0).abs() < 0.1, "{}", angle(added.rotations[5], rest.rotations[5]));
        assert!(angle(additive(&base, &bent, &rest, 0.0, None).rotations[5], base.rotations[5]) < 1e-3);
    }

    #[test]
    fn the_drawing_joints_come_by_name_or_not_at_all() {
        let sk = body();
        assert!(sk.joints(&sk.rest()).is_none() && !sk.covers_joints());
        let mut t = sk.to_toml();
        let names: Vec<toml::Value> = JOINTS.iter().map(|(n, _)| (*n).into()).collect::<Vec<_>>()[..6].to_vec();
        t.insert("bones".into(), toml::Value::Array(names));
        let six = Skeleton::from_toml(&t).unwrap();
        assert_eq!(six.bones[0].name, "SKEL_Pelvis");
        assert!(six.joints(&six.rest()).is_none(), "six of the 64 joints only");
    }
}
