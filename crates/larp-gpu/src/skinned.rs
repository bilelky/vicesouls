//! LOCAL (`LARP_MOD_MODELS=1` with `LARP_MOD_MODEL=<file.vmdl>`, off by default): a character model of the
//! player's (prepared by scripts/prepare-model.py) drawn over each guard, bent by the guard's joints, step C of
//! docs/custom/MOD_MENU_MODEL_SWAP.md.
//!
//! Each vertex is bound to one or two segments of the skeleton (pelvis, chest, head, upper arms, forearms, thighs,
//! calves, feet). A segment's frame is made from joint positions only, the same way the preparation made it in the
//! model's A-pose: x along its start -> end joints, y the hips' or the shoulders' line made orthogonal to x. A vertex
//! moves with `current frame * bind frame^-1`. The model's own depth (a D32 texture of ours, reversed: 0 is far) keeps
//! its faces in order; the title's depth is not used yet (it is drawn over walls).

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use crate::host::Host;
use larp_modmenu::scene::{JOINTS, Scene, joint_id};

/// Most guards drawn at once, and how many frames' bone constants are kept (presents in the air).
const MOST: usize = 8;
const SLOTS: usize = 8;
/// Most segments a model has (04/12: 16 for the body, head and hands, 30 for the fingers' bones; 12/12: a body with
/// its own nodes has one a node; 13/12: the Storm games' bodies have up to 215, of which nothing hangs on the last).
pub(crate) const MAX_SEGMENTS: usize = 192;
/// One guard's bone constants: up to [`MAX_SEGMENTS`] segments of three float4 rows, 256-byte aligned for a root CBV.
const BONES_BYTES: usize = MAX_SEGMENTS * 48;
const BONES_STRIDE: usize = BONES_BYTES.next_multiple_of(256);
/// A vertex in memory: position, normal, colour, segments and weights, texture coordinates, atlas tile (+3 bytes).
pub(crate) const VERTEX_BYTES: usize = 44;
/// A vertex in a version 1 file: the same without texture coordinates and tile.
const VERTEX_BYTES_V1: usize = 32;

/// The constants of one draw in the scene (`Draw` in inscene.rs's shader), for both drawings (the emulator's and the
/// plugin's): two matrices, three float4s, then eight float4s a segment: its rows now, its rows at the picture before, its
/// bind axis, its fitting. A glow reads the first two segments only and takes no more room than them.
pub(crate) const HEAD: usize = 44;
pub(crate) const SEGMENT: usize = 32;
pub(crate) const MODEL_STRIDE: usize = ((HEAD + MAX_SEGMENTS * SEGMENT) * 4).next_multiple_of(256);
pub(crate) const GLOW_STRIDE: usize = ((HEAD + 2 * SEGMENT) * 4).next_multiple_of(256);

/// What every draw of a picture shares.
pub(crate) struct Shared {
    pub clip: [[f32; 4]; 4],
    pub prev_clip: [[f32; 4]; 4],
    pub jitter: [f32; 4],
    pub copied: [f32; 4],
}

impl Shared {
    fn head(&self, look: [f32; 4], segments: usize) -> Vec<f32> {
        let mut c = vec![0f32; HEAD + segments * SEGMENT];
        c[0..16].copy_from_slice(self.clip.as_flattened());
        c[16..32].copy_from_slice(self.prev_clip.as_flattened());
        c[32..36].copy_from_slice(&self.jitter);
        c[36..40].copy_from_slice(&look);
        c[40..44].copy_from_slice(&self.copied);
        c
    }

    /// A character's.
    pub(crate) fn character(&self, look: [f32; 4], model: &Vmdl, bind: &[([V3; 3], V3)], rows: &ActorRows) -> Vec<f32> {
        let mut c = self.head(look, rows.rows.len().min(MAX_SEGMENTS));
        for (i, s) in c[HEAD..].chunks_exact_mut(SEGMENT).enumerate() {
            s[..12].copy_from_slice(&rows.rows[i]);
            s[12..24].copy_from_slice(rows.prev_rows.get(i).unwrap_or(&rows.rows[i]));
            let (Some((frame, origin)), Some(&k)) = (bind.get(i), rows.fit.get(i)) else { continue };
            let x = frame[0];
            let j = model.segments[i];
            let d = sub(model.joints[j[1] as usize], model.joints[j[0] as usize]);
            let length = dot(d, d).sqrt();
            s[24..28].copy_from_slice(&[x[0], x[1], x[2], dot(x, *origin)]);
            s[28..30].copy_from_slice(&[k, if k != 1.0 { length } else { 0.0 }]);
        }
        c
    }

    /// A rigid model's, whole on its first segment: its matrix about each camera.
    pub(crate) fn prop(&self, look: [f32; 4], at: &[[f32; 4]; 3], camera: V3, prev_camera: V3) -> Vec<f32> {
        let mut c = self.head(look, 2);
        for (r, row) in at.iter().enumerate() {
            c[HEAD + r * 4..HEAD + 4 + r * 4].copy_from_slice(&[row[0], row[1], row[2], row[3] - camera[r]]);
            c[HEAD + 12 + r * 4..HEAD + 16 + r * 4].copy_from_slice(&[row[0], row[1], row[2], row[3] - prev_camera[r]]);
        }
        c
    }

    /// A glow's: its five rows, the last two where a second segment has its first.
    pub(crate) fn glow(&self, look: [f32; 4], now: &[f32; 20], before: &[f32; 20]) -> Vec<f32> {
        let mut c = self.head(look, 2);
        for (from, rows) in [(HEAD, now), (HEAD + 12, before)] {
            c[from..from + 12].copy_from_slice(&rows[..12]);
            c[from + SEGMENT..from + SEGMENT + 8].copy_from_slice(&rows[12..]);
        }
        c
    }
}

/// How the shader takes a model's picture: 0 it has none, 1 lit, 2 cel shaded (a model with nodes of its own).
pub(crate) fn shaded(model: &Vmdl) -> f32 {
    model.atlas.as_ref().map_or(0.0, |_| if model.own.is_some() { 2.0 } else { 1.0 })
}

/// A prepared model, read from a .vmdl.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Vmdl {
    /// Bind positions of the joints, in [`JOINTS`]' order.
    pub joints: Vec<[f32; 3]>,
    /// Each segment: start joint, end joint, secondary (0: the hips' line, 1: the shoulders', 2: from the start joint
    /// to the joint in the fourth byte), and that joint (0 otherwise).
    pub segments: Vec<[u8; 4]>,
    /// Vertices, [`VERTEX_BYTES`] each: position, normal, colour (RGBA8), segments and weights (four bytes), texture
    /// coordinates (two f32), atlas tile (255: none), then for a body with nodes of its own its ramp + 1 (255: what
    /// it shows away from the light is a picture, not a ramp), the tile of the ramps or of that picture, and 1 where two
    /// more segments and their weights are in the colour's place (4 a vertex).
    pub vertices: Vec<u8>,
    pub indices: Vec<u32>,
    /// The colour textures (version 2): tile size, columns, rows, RGBA8 texels row by row.
    pub atlas: Option<Atlas>,
    /// LOCAL (VICE SOULS step 0B, 12/12/2026): the model's named skeleton, read from a `SKEL` block after the atlas
    /// (a "version 3" file: a version 2 file with the block appended, docs/custom/VICESOULS_SPEC_0A.md §4.2, written
    /// by tools/vmdl-add-skel.py). Readers from before the block (the published v1.6.1 plugin included) stop after
    /// the atlas and never look at it. Its rest pose must land every joint on the bind positions within 1 mm.
    pub skel: Option<larp_modmenu::skel::Skeleton>,
    /// LOCAL (12/12): what the rotation path turns this model by, worked out once; `None`: a model without the marks or
    /// the fingers, drawn by its joints' positions only.
    pub turning: Option<Turning>,
    /// LOCAL (GOKU, 12/12): the body's own nodes and faces, from a `NODE` block after the skeleton's
    /// (tools/providers/bt3_models.py); such a model is drawn cel shaded with its source's ramps.
    pub own: Option<Own>,
    /// LOCAL (KURAMA's coat, 18/12): from a `FIRE` block after the `NODE` one (tools/providers/cc2_models.py),
    /// [`FIRE_BYTES`] a vertex: where it falls on the picture of the flames that eat its edge (two f16, in the first
    /// cell's units), that picture's tile + 1 (0: none), its columns and rows of cells, and how many of the title's frames
    /// each cell stays. `None`: no flames, the shader is given zeros.
    pub fire: Option<Vec<u8>>,
}

/// A vertex's flames (the second vertex buffer of the in-scene drawing).
pub(crate) const FIRE_BYTES: usize = 8;

/// The title's frame (`Scene::frame`), for the cells of the flames: in the first segment's fitting, whose last two floats
/// are spare (`segments[7].z` in the shader). Kept below 2^16, where an f32 holds every one: a power of two, so that 32
/// cells go round evenly.
pub(crate) fn with_frame(c: &mut [f32], frame: u32) {
    if let Some(x) = c.get_mut(HEAD + 30) {
        *x = (frame % 65536) as f32;
    }
}

/// A model's flames as the second vertex buffer reads them: its `FIRE` block, or zeros (no flames) for each vertex.
pub(crate) fn fire_of(model: &Vmdl) -> Vec<u8> {
    let n = model.vertices.len() / VERTEX_BYTES;
    model.fire.clone().filter(|f| f.len() == n * FIRE_BYTES).unwrap_or_else(|| vec![0; n.max(1) * FIRE_BYTES])
}

/// A view of a look's vertices and of their flames, the two vertex buffers.
pub(crate) fn views(vertices: &ID3D12Resource, fire: &ID3D12Resource, vertex_bytes: usize) -> [D3D12_VERTEX_BUFFER_VIEW; 2] {
    let n = vertex_bytes / VERTEX_BYTES;
    // SAFETY: buffers made here, alive while the list that reads them is recorded.
    unsafe {
        [
            D3D12_VERTEX_BUFFER_VIEW { BufferLocation: vertices.GetGPUVirtualAddress(), SizeInBytes: vertex_bytes as u32, StrideInBytes: VERTEX_BYTES as u32 },
            D3D12_VERTEX_BUFFER_VIEW { BufferLocation: fire.GetGPUVirtualAddress(), SizeInBytes: (n.max(1) * FIRE_BYTES) as u32, StrideInBytes: FIRE_BYTES as u32 },
        ]
    }
}


/// What a model with nodes of its own adds: a segment a node, in the same order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Own {
    pub nodes: larp_modmenu::skel::Skeleton,
    rest: Vec<([f32; 4], V3)>,
    stands: Vec<bool>,
    /// From each ankle to the ground under it, standing.
    soles: f32,
    /// The nodes that are its feet.
    feet: [usize; 2],
    /// Those of its right arm and leg, then its left's: upper arm, forearm, hand, thigh, calf, foot.
    limbs: [[usize; 6]; 2],
    /// Those of its tail, from the hips on, when it has one.
    tail: Vec<usize>,
    /// How many indices the body has (the first ones), then each face's: where it begins and how many, its eyes open
    /// and closed.
    body: u32,
    faces: Vec<[(u32, u32); 2]>,
    /// The nodes hidden while none of its own clips says where they are ([`larp_modmenu::nodes::Block::hidden`]).
    hidden: Vec<u16>,
}

impl Own {
    fn parse(text: &str, segments: &[[u8; 4]], vertices: &[u8], indices: usize) -> Result<Own, String> {
        let larp_modmenu::nodes::Block { nodes, stands, body, faces, hidden } = larp_modmenu::nodes::block(text, indices).map_err(|e| format!("NODE block: {e}"))?;
        if nodes.len() != segments.len() {
            return Err(format!("NODE block: {} nodes for {} segments", nodes.len(), segments.len()));
        }
        let rest = nodes.fk(&nodes.rest());
        let foot = |joint: usize| segments.iter().zip(&stands).position(|(s, on)| *on && s[0] as usize == joint).ok_or("NODE block: no foot");
        let feet = [foot(12)?, foot(16)?];
        let limbs = [[foot(4)?, foot(5)?, foot(6)?, foot(10)?, foot(11)?, feet[0]], [foot(7)?, foot(8)?, foot(9)?, foot(14)?, foot(15)?, feet[1]]];
        // What hangs from the hips, behind, and carries nothing else.
        let mut tail: Vec<usize> = Vec::new();
        for (i, b) in nodes.bones.iter().enumerate() {
            let from = b.parent.is_some_and(|p| tail.last().map_or(p == 0 && b.rest_translation[1] < -0.06, |l| *l == p));
            if from && !stands[i] {
                tail.push(i);
            }
        }
        let low = vertices.chunks(VERTEX_BYTES).map(|v| f32::from_le_bytes([v[8], v[9], v[10], v[11]])).fold(f32::MAX, f32::min);
        let soles = (rest[feet[0]].1[2].min(rest[feet[1]].1[2]) - low).clamp(0.02, 0.3);
        Ok(Own { nodes, rest, stands, soles, feet, limbs, tail, body, faces, hidden })
    }

    /// Its arms' turns made whole from the ways their bones go: a pose made for other bones says where an elbow and a wrist
    /// are, not how the bones between are twisted, and what [`frames`] makes of it is half a turn off on a body that
    /// rests its arms straight out (measured 12/12 on the five of them: 160 to 178 degrees of twist at the elbow and as
    /// much at the wrist, 12 and 21 in their own movements): the skin closed there like a wrapped sweet, the player's "tiny
    /// wrists". The upper arm is turned so that the elbow folds the way it folds at rest, the forearm follows it and takes
    /// [`HANDS`] of the hand's own twist.
    fn untwist(&self, turns: &mut [[f32; 4]]) {
        use larp_modmenu::skel::{about, conj, mul, normalize, rotate, slerp};
        /// How much of the hand's twist its forearm takes.
        const HANDS: f32 = 0.5;
        let way = |a: usize, b: usize| norm(self.nodes.bones[b].rest_translation).filter(|_| self.nodes.bones[b].parent == Some(a));
        let arc = |a: V3, b: V3| -> [f32; 4] {
            let d = dot(a, b);
            if d < -0.9999 {
                let side = if a[2].abs() < 0.9 { cross(a, [0.0, 0.0, 1.0]) } else { cross(a, [1.0, 0.0, 0.0]) };
                return norm(side).map_or([0.0, 0.0, 0.0, 1.0], |x| about(x, std::f32::consts::PI));
            }
            let c = cross(a, b);
            normalize([c[0], c[1], c[2], 1.0 + d])
        };
        for (side, [upper, fore, hand, ..]) in [1.0f32, -1.0].into_iter().zip(self.limbs) {
            let (Some(u), Some(f), Some(carrier)) = (way(upper, fore), way(fore, hand), self.nodes.bones[upper].parent) else { continue };
            let (to_u, to_f) = (rotate(turns[upper], u), rotate(turns[fore], f));
            // Swung from the collarbone with no twist of its own, then about its length so that the elbow folds about its
            // own hinge (at rest, ahead), the more the further it is folded: a straight arm says nothing.
            let swung = mul(arc(rotate(turns[carrier], u), to_u), turns[carrier]);
            let mut q = swung;
            let fold = cross(to_u, to_f);
            let sine = dot(fold, fold).sqrt();
            if let Some(hinge) = norm(fold) {
                let at_rest = norm(sub([0.0, 0.0, side], std::array::from_fn(|k| u[k] * u[2] * side))).unwrap_or([0.0, 0.0, side]);
                let is = rotate(swung, at_rest);
                let angle = dot(cross(is, hinge), to_u).atan2(dot(is, hinge));
                let sure = ((sine - 0.12) / 0.3).clamp(0.0, 1.0);
                q = slerp(swung, mul(about(to_u, angle), swung), sure * sure * (3.0 - 2.0 * sure));
            }
            turns[upper] = q;
            let follows = mul(arc(rotate(q, f), to_f), q);
            let rel = mul(turns[hand], conj(follows));
            let mut twist = 2.0 * dot([rel[0], rel[1], rel[2]], to_f).atan2(rel[3]);
            twist = (twist + std::f32::consts::PI * 3.0).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            turns[fore] = mul(about(to_f, twist * HANDS), follows);
        }
    }

    /// Its tail hanging behind it, as in its own jump (no other body says anything of a tail: it stuck out like a rod).
    /// A body that is down keeps it along its back.
    fn hang_tail(&self, turns: &mut [[f32; 4]]) {
        use larp_modmenu::skel::{about, mul, rotate, slerp};
        /// How far down each of its bones points, radians.
        const DOWN: [f32; 4] = [0.75, 1.15, 1.42, 1.35];
        let (up, ahead) = (rotate(turns[0], [0.0, 0.0, 1.0]), rotate(turns[0], [0.0, 1.0, 0.0]));
        let Some(ahead) = norm([ahead[0], ahead[1], 0.0]) else { return };
        let heading = about([0.0, 0.0, 1.0], (-ahead[0]).atan2(ahead[1]));
        let upright = ((up[2] - 0.4) / 0.4).clamp(0.0, 1.0);
        for (i, &node) in self.tail.iter().enumerate() {
            turns[node] = slerp(turns[node], mul(heading, about([1.0, 0.0, 0.0], DOWN[i.min(3)])), upright);
        }
    }

    /// The turns and the place of its root that stand for a pose drawn for other bones: `rows` (a segment a node) have the
    /// turns, `joints` the place. Its pelvis as high as its own legs put it, its feet on the ground where the pose has its
    /// own. Its lengths are never touched.
    fn follows(&self, rows: &[[f32; 12]], joints: &[V3; JOINTS.len()]) -> Option<(Vec<[f32; 4]>, V3)> {
        use larp_modmenu::skel::from_axes;
        /// From an ankle of the title's to the ground (its models: 9.2 to 9.6 cm).
        const TITLES: f32 = 0.094;
        let mut turns: Vec<[f32; 4]> = Vec::with_capacity(rows.len());
        for ((row, bone), stands) in rows.iter().zip(&self.nodes.bones).zip(&self.stands) {
            turns.push(match bone.parent {
                Some(p) if !stands => turns[p],
                _ => from_axes([row[0], row[4], row[8]], [row[1], row[5], row[9]]),
            });
        }
        self.untwist(&mut turns);
        self.hang_tail(&mut turns);
        let mut root = joints[0];
        let its = larp_modmenu::nodes::posed(&self.nodes, &turns, root);
        let lowest = |a: f32, b: f32| a.min(b);
        let (title, own) = (lowest(joints[12][2], joints[16][2]) - TITLES, lowest(its[self.feet[0]].1[2], its[self.feet[1]].1[2]) - self.soles);
        if (title - own).is_finite() {
            root[2] += title - own;
        }
        (turns.iter().flatten().chain(&root).all(|v| v.is_finite())).then_some((turns, root))
    }
}

/// The rotation path's side of a model: its skeleton (the file's `SKEL` block, else the same derived from the bind
/// joints: a model installed before the block is turned too) and its bones at rest, in [`JOINTS`]' order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Turning {
    pub skel: larp_modmenu::skel::Skeleton,
    rest: Vec<([f32; 4], V3)>,
    /// The joint each segment starts from.
    bones: Vec<usize>,
}

impl Turning {
    fn of(skel: Option<&larp_modmenu::skel::Skeleton>, bind: &[V3], segments: &[[u8; 4]]) -> Option<Turning> {
        let own = skel.filter(|s| s.bones.len() == JOINTS.len() && s.bones.iter().zip(&JOINTS).all(|(b, j)| b.name == j.0));
        let skel = own.cloned().or_else(|| larp_modmenu::skel::Skeleton::vs64(bind))?;
        let rest = skel.fk(&skel.rest());
        Some(Turning { skel, rest, bones: segments.iter().map(|s| s[0] as usize).collect() })
    }

    /// The model's bones posed by `turned`: the rotations as they are, the places along the model's own bones.
    fn world(&self, turned: &larp_modmenu::scene::Turned) -> Vec<([f32; 4], V3)> {
        let mut out: Vec<([f32; 4], V3)> = Vec::with_capacity(JOINTS.len());
        for (i, b) in self.skel.bones.iter().enumerate() {
            let at = match b.parent {
                None => turned.root,
                Some(p) => {
                    let place = turned.moved.iter().find(|m| m.0 as usize == i).map_or(b.rest_translation, |m| m.1);
                    let d = larp_modmenu::skel::rotate(out[p].0, place);
                    let from: V3 = out[p].1;
                    [from[0] + d[0], from[1] + d[1], from[2] + d[2]]
                }
            };
            out.push((turned.rotations[i], at));
        }
        out
    }
}

/// What a character's constants hold: each segment's rows now and at the picture before, and its fit to the joints'
/// lengths (1: the model's own).
pub(crate) struct ActorRows {
    pub rows: Vec<[f32; 12]>,
    pub prev_rows: Vec<[f32; 12]>,
    pub fit: Vec<f32>,
    /// Where the pose comes from, for a body with nodes of its own.
    pub source: Option<larp_modmenu::nodes::Source>,
}

/// A character as a scene has it: its joints, the rotations of the clip on it (if any), the camera.
#[derive(Clone, Copy)]
pub(crate) struct Posed<'a> {
    pub joints: &'a [V3; JOINTS.len()],
    pub turned: Option<&'a larp_modmenu::scene::Turned>,
    pub camera: V3,
}

/// The rows a character is drawn with, for both drawings (the emulator's and the plugin's): the position path as it
/// always was, then, where a clip's rotations come with the pose and this model can be turned, the rotation path
/// ([`rows_from_rotations`], what the preview draws) in their place, as much of it as the clip's weight. `None`: a
/// joint missing, nothing to draw.
pub(crate) fn actor_rows(model: &Vmdl, bind: &[([V3; 3], V3)], now: Posed, before: Posed) -> Option<ActorRows> {
    if let Some(own) = &model.own {
        // A body with nodes of its own is drawn on them alone: neither the places nor the lengths of other bones.
        let turned = now.turned.filter(|t| sound(t));
        let rows = own_rows(own, model, bind, now)?;
        let prev_rows = own_rows(own, model, bind, before).unwrap_or_else(|| rows.clone());
        let source = larp_modmenu::nodes::Source::of(turned.map_or(0.0, |t| t.weight), turned.and_then(|t| t.nodes.as_ref()).map(|n| n.1));
        return Some(ActorRows { fit: vec![1.0; rows.len()], rows, prev_rows, source: Some(source) });
    }
    let place = |p: Posed| -> Option<Vec<([V3; 3], V3)>> {
        // The fingers with the model's own lengths, now and before alike.
        let own: Vec<V3> = model_fingers(&model.joints, p.joints).into_iter().map(|j| sub(j, p.camera)).collect();
        frames(&own, &model.segments)
    };
    let at = place(now)?;
    let was = place(before).unwrap_or_else(|| at.clone());
    // Each segment fitted to this skeleton's lengths between its joints (`bend` in the shader; the same fit before and
    // now: lengths barely change), rigid frames after it.
    let mut fit = stretch(&model.joints, now.joints, &model.segments, true);
    let (mut rows, mut prev_rows) = (bone_rows(bind, &at), bone_rows(bind, &was));
    if let Some(t) = &model.turning {
        if let Some(turned) = now.turned.filter(|t| sound(t)) {
            turn_rows(t, turned, now.camera, &mut rows);
            for k in &mut fit {
                *k += (1.0 - *k) * turned.weight.clamp(0.0, 1.0);
            }
        }
        if let Some(turned) = before.turned.filter(|t| sound(t)) {
            turn_rows(t, turned, before.camera, &mut prev_rows);
        }
    }
    Some(ActorRows { rows, prev_rows, fit, source: None })
}

/// Whether a pose by rotations can be drawn (nothing lost or not finite): else the positions are.
fn sound(t: &larp_modmenu::scene::Turned) -> bool {
    t.weight > 0.0 && t.root.iter().all(|v| v.is_finite()) && t.moved.iter().all(|m| m.1.iter().all(|v| v.is_finite())) && t.rotations.iter().all(|q| (q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 0.02)
}

/// `rows` (the position path's) taken to the rotation path's by the clip's weight: each segment's turn by the shortest
/// way, its origin straight.
fn turn_rows(t: &Turning, turned: &larp_modmenu::scene::Turned, camera: V3, rows: &mut [[f32; 12]]) {
    take_rows(&t.rest, &t.world(turned), &t.bones, camera, turned.weight, rows);
}

/// The rows of a model with nodes of its own: each pose that counts put on its own bones first (the title's, whole; the
/// clip's, by its nodes or, for what was made for other bones, by its turns), then one taken to the other joint by joint.
/// `None`: no pose is whole.
fn own_rows(own: &Own, model: &Vmdl, bind: &[([V3; 3], V3)], at: Posed) -> Option<Vec<[f32; 12]>> {
    use larp_modmenu::nodes::between;
    type On = (Vec<[f32; 4]>, V3);
    let by_places = |joints: &[V3; JOINTS.len()]| -> Option<On> {
        // About the pelvis: a finger's bone is too short for the world's numbers.
        let near: [V3; JOINTS.len()] = std::array::from_fn(|j| sub(joints[j], joints[0]));
        let mut on = own.follows(&bone_rows(bind, &frames(&model_fingers(&model.joints, &near), &model.segments)?), joints)?;
        larp_modmenu::nodes::hang(&own.nodes, &mut on.0);
        Some(on)
    };
    let by_turns = |t: &larp_modmenu::scene::Turned| -> Option<On> {
        let nodes = t.nodes.as_ref().filter(|n| n.0.len() == own.rest.len() && n.1 > 0.0 && n.0.iter().flatten().all(|v| v.is_finite()));
        if let Some((its, share)) = nodes
            && *share >= 0.999
        {
            return Some((its.clone(), t.root));
        }
        let turning = model.turning.as_ref()?;
        let world = turning.world(t);
        let joints = std::array::from_fn(|j| world[j].1);
        let (mut turns, root) = own.follows(&rows_from_rotations(&turning.rest, &world, &turning.bones, t.root), &joints)?;
        larp_modmenu::nodes::hang(&own.nodes, &mut turns);
        Some(match nodes {
            Some((its, k)) => (between(&own.nodes, &turns, its, *k), std::array::from_fn(|i| root[i] + (t.root[i] - root[i]) * k)),
            None => (turns, root),
        })
    };
    let clip = at.turned.filter(|t| sound(t)).and_then(|t| Some((t, by_turns(t)?)));
    let (turns, root) = match clip {
        Some((t, on)) if t.weight >= 0.999 => on,
        Some((t, on)) => match by_places(t.over.as_deref().unwrap_or(at.joints)) {
            Some(title) => (between(&own.nodes, &title.0, &on.0, t.weight), std::array::from_fn(|i| title.1[i] + (on.1[i] - title.1[i]) * t.weight)),
            None => on,
        },
        None => by_places(at.joints)?,
    };
    // What its clip puts out of place or stretches, by how much of it is drawn; what it carries hidden until a clip of
    // its own shows it (under GTA's movements SASUKE's sword stood from his pelvis into the ground, 19/12).
    let bent = match at.turned.filter(|t| sound(t) && !t.bent.is_empty()) {
        Some(t) => larp_modmenu::nodes::bent_over_hidden(&own.nodes, &own.hidden, &t.bent, t.weight * t.nodes.as_ref().map_or(0.0, |n| n.1)),
        None => larp_modmenu::nodes::bent_over_hidden(&own.nodes, &own.hidden, &[], 0.0),
    };
    let cur = larp_modmenu::nodes::posed_bent(&own.nodes, &turns, &bent, root);
    let each: Vec<usize> = (0..turns.len()).collect();
    let mut rows = rows_from_rotations(&own.rest, &cur, &each, at.camera);
    for x in &bent {
        let k = usize::from(x.node);
        let (Some(row), true) = (rows.get_mut(k), x.by.iter().flatten().all(|v| v.is_finite())) else { continue };
        let (rest, to) = (own.rest[k].1, sub(cur[k].1, at.camera));
        for r in 0..3 {
            let was = [row[r * 4], row[r * 4 + 1], row[r * 4 + 2]];
            let m: V3 = std::array::from_fn(|c| (0..3).map(|i| was[i] * x.by[i][c]).sum());
            row[r * 4..r * 4 + 3].copy_from_slice(&m);
            row[r * 4 + 3] = to[r] - dot(m, rest);
        }
    }
    Some(rows)
}

/// `rows` taken by `weight` to those of the bones `cur` (at rest in `rest`), `bones[i]` being that of segment `i`.
fn take_rows(rest: &[([f32; 4], V3)], cur: &[([f32; 4], V3)], bones: &[usize], camera: V3, weight: f32, rows: &mut [[f32; 12]]) {
    use larp_modmenu::skel::{conj, from_axes, mul, normalize, slerp};
    let w = weight.clamp(0.0, 1.0);
    let whole = rows_from_rotations(rest, cur, bones, camera);
    if w >= 0.999 {
        rows.copy_from_slice(&whole);
        return;
    }
    for (row, &k) in rows.iter_mut().zip(bones) {
        let ob = rest[k].1;
        // Where the position path puts this segment's start, and how it turns it.
        let from: V3 = std::array::from_fn(|r| row[r * 4] * ob[0] + row[r * 4 + 1] * ob[1] + row[r * 4 + 2] * ob[2] + row[r * 4 + 3]);
        let was = from_axes([row[0], row[4], row[8]], [row[1], row[5], row[9]]);
        let to = sub(cur[k].1, camera);
        let m = quat_matrix(slerp(was, normalize(mul(cur[k].0, conj(rest[k].0))), w));
        for r in 0..3 {
            let o = from[r] + (to[r] - from[r]) * w;
            row[r * 4..r * 4 + 3].copy_from_slice(&m[r]);
            row[r * 4 + 3] = o - (0..3).map(|c| m[r][c] * ob[c]).sum::<f32>();
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Atlas {
    pub tile: u32,
    /// How high a tile is, as wide or not.
    pub high: u32,
    pub columns: u32,
    pub rows: u32,
    /// The texels, row by row; then, once [`Vmdl::add_smaller`] has run, the same atlas at half its size, at a quarter...
    pub texels: Vec<u8>,
    /// Whether the smaller ones are there.
    pub smaller: bool,
}

/// No tile smaller than this (the shader's own rule, `sample_tile`): past it the pieces of a body run into each other.
const LEAST_TILE: u32 = 16;

/// Which texels of `atlas` the triangles show.
fn shown_texels(atlas: &Atlas, vertices: &[u8], indices: &[u32]) -> Vec<bool> {
    let (w, h) = (atlas.tile as i64, atlas.high as i64);
    let wide = (atlas.tile * atlas.columns) as usize;
    let mut shown = vec![false; wide * (atlas.high * atlas.rows) as usize];
    // Its picture, and the picture it shows away from the light where it has one (the Storm games': ramp 255), read at the
    // same coordinates and at the same smaller sizes.
    let at = |i: u32| -> Option<([u8; 2], [f32; 2])> {
        let v = vertices.get(i as usize * VERTEX_BYTES..)?.get(..VERTEX_BYTES)?;
        let shade = if v[41] == 255 && v[42] != v[40] { v[42] } else { 255 };
        Some(([v[40], shade], [f32::from_le_bytes(v[32..36].try_into().ok()?) * w as f32, f32::from_le_bytes(v[36..40].try_into().ok()?) * h as f32]))
    };
    for (t, tile) in indices.chunks_exact(3).flat_map(|t| [0, 1].map(move |k| (t, k))) {
        let (Some((tiles, a)), Some((_, b)), Some((_, c))) = (at(t[0]), at(t[1]), at(t[2])) else { continue };
        let tile = tiles[tile];
        if u32::from(tile) >= atlas.columns * atlas.rows || ![a, b, c].as_flattened().iter().all(|x| x.is_finite() && x.abs() < 1e6) {
            continue;
        }
        let corner = ((u32::from(tile) % atlas.columns * atlas.tile) as usize, (u32::from(tile) / atlas.columns * atlas.high) as usize);
        let mut put = |x: i64, y: i64| shown[(corner.1 + y.rem_euclid(h) as usize) * wide + corner.0 + x.rem_euclid(w) as usize] = true;
        let low = |k: usize| (a[k].min(b[k]).min(c[k]) - 1.0).floor() as i64;
        let most = |k: usize| (a[k].max(b[k]).max(c[k]) + 1.0).ceil() as i64;
        let (x0, x1, y0, y1) = (low(0), most(0), low(1), most(1));
        if x1 - x0 >= 2 * w || y1 - y0 >= 2 * h {
            // A picture repeated over a large face: all of it is seen.
            (0..h).for_each(|y| (0..w).for_each(|x| put(x, y)));
            continue;
        }
        // Inside, or within a texel of an edge (the bilinear reads those beside).
        let edges = [[a, b], [b, c], [c, a]].map(|[p, q]| {
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            (p, dx, dy, (dx * dx + dy * dy).sqrt())
        });
        let turn = if (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) < 0.0 { -1.0 } else { 1.0 };
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                if edges.iter().all(|&(p, dx, dy, long)| turn * (dx * (py - p[1]) - dy * (px - p[0])) >= -long) {
                    put(x, y);
                }
            }
        }
    }
    shown
}

/// The atlas at half its size, what each texel weighs (0: shown by nothing) with it. The colours are averaged as light and by
/// what is shown of them, the cut-outs' empty places left out: nothing of the ground between a body's pieces comes in.
fn halved(texels: &[u8], weight: &[f32], wide: usize) -> (Vec<u8>, Vec<f32>) {
    let high = weight.len() / wide;
    let (w, h) = (wide / 2, high / 2);
    let mut out = vec![0u8; w * h * 4];
    let mut weights = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (mut light, mut seen, mut alpha, mut sum) = ([0f32; 3], 0f32, 0f32, 0f32);
            let mut plain = [0f32; 3];
            for at in [(2 * y) * wide + 2 * x, (2 * y) * wide + 2 * x + 1, (2 * y + 1) * wide + 2 * x, (2 * y + 1) * wide + 2 * x + 1] {
                let t = &texels[at * 4..at * 4 + 4];
                let s = weight[at];
                let solid = s * f32::from(t[3]) / 255.0;
                for k in 0..3 {
                    let v = (f32::from(t[k]) / 255.0).powi(2);
                    light[k] += v * solid;
                    plain[k] += v / 4.0;
                }
                seen += solid;
                alpha += f32::from(t[3]) * s;
                sum += s;
            }
            let i = y * w + x;
            let rgb = if seen > 1e-4 { light.map(|v| v / seen) } else { plain };
            for k in 0..3 {
                out[i * 4 + k] = (rgb[k].sqrt() * 255.0).round() as u8;
            }
            out[i * 4 + 3] = if sum > 0.0 { (alpha / sum).round() as u8 } else { 255 };
            weights[i] = sum / 4.0;
        }
    }
    // What nothing shows takes the colour of what is shown beside it: the bilinear reads it at the edges.
    let before = out.clone();
    for y in 0..h {
        for x in 0..w {
            if weights[y * w + x] > 0.0 {
                continue;
            }
            let (mut sum, mut n) = ([0f32; 4], 0f32);
            for (yy, xx) in (y.saturating_sub(1)..(y + 2).min(h)).flat_map(|yy| (x.saturating_sub(1)..(x + 2).min(w)).map(move |xx| (yy, xx))) {
                if weights[yy * w + xx] > 0.0 {
                    (0..4).for_each(|k| sum[k] += f32::from(before[(yy * w + xx) * 4 + k]));
                    n += 1.0;
                }
            }
            if n > 0.0 {
                (0..4).for_each(|k| out[(y * w + x) * 4 + k] = (sum[k] / n).round() as u8);
            }
        }
    }
    (out, weights)
}

/// The share of a tile's shown texels that are not cut out, their alpha `times` as large.
fn kept(texels: &[u8], weight: &[f32], wide: usize, corner: [usize; 2], size: [usize; 2], times: f32) -> f32 {
    let (mut on, mut all) = (0f32, 0f32);
    for y in corner[1]..corner[1] + size[1] {
        for i in (y * wide + corner[0])..(y * wide + corner[0] + size[0]) {
            all += weight[i];
            on += if f32::from(texels[i * 4 + 3]) * times >= 127.5 { weight[i] } else { 0.0 };
        }
    }
    on / all.max(1e-6)
}

impl Vmdl {
    /// LOCAL (14/12, the player: SUKUNA and GOJO still twinkle, GOKU no longer): the atlas at smaller sizes after its own, for
    /// the shader to read the one whose texels are as large as the picture's pixels. A character 3 m away has ten texels and
    /// more under each pixel; read at the atlas's own size, another one came out at every picture. The bodies that are cel
    /// shaded too since 18/12 (the player: "c'est pixelisé... adoucis toutes les textures"): JOTARO's and DIO's tiles of
    /// 2048 x 1024, the Storm games' of 512, had their black lines in steps once 3 m away.
    pub(crate) fn add_smaller(&mut self) {
        // `LARP_MOD_MODELS_SMALLER=0`: without, as before (`=own`: without for the bodies that are cel shaded only).
        let without = std::env::var("LARP_MOD_MODELS_SMALLER").map(|v| v.trim().to_owned()).unwrap_or_default();
        if without == "0" || (without == "own" && self.own.is_some()) {
            return;
        }
        let Some(atlas) = self.atlas.as_mut().filter(|a| !a.smaller) else { return };
        let mut shown = shown_texels(atlas, &self.vertices, &self.indices);
        // The pictures of flames: every cell of them is read in turn, all of each is shown.
        let flames: std::collections::BTreeSet<u32> = self.fire.iter().flat_map(|f| f.chunks(FIRE_BYTES).filter(|f| f[4] != 0).map(|f| u32::from(f[4]) - 1)).collect();
        let wide = (atlas.tile * atlas.columns) as usize;
        for t in flames.into_iter().filter(|t| *t < atlas.columns * atlas.rows) {
            let (x, y) = ((t % atlas.columns * atlas.tile) as usize, (t / atlas.columns * atlas.high) as usize);
            for row in y..y + atlas.high as usize {
                shown[row * wide + x..row * wide + x + atlas.tile as usize].fill(true);
            }
        }
        let mut weight: Vec<f32> = shown.into_iter().map(|s| s as u8 as f32).collect();
        let (mut tile, mut high) = (atlas.tile, atlas.high);
        let mut now = atlas.texels.clone();
        let (columns, rows) = (atlas.columns, atlas.rows);
        let tiles = |tile: u32, high: u32| (0..columns * rows).map(move |t| [(t % columns * tile) as usize, (t / columns * high) as usize]);
        let first: Vec<f32> = tiles(tile, high).map(|c| kept(&now, &weight, (tile * columns) as usize, c, [tile as usize, high as usize], 1.0)).collect();
        let mut all = Vec::new();
        while tile % 2 == 0 && high % 2 == 0 && tile.min(high) >= 2 * LEAST_TILE {
            (now, weight) = halved(&now, &weight, (tile * columns) as usize);
            (tile, high) = (tile / 2, high / 2);
            let wide = (tile * columns) as usize;
            // Cut-outs (hair, lashes) keep the share they had: averaged, thin ones would go.
            let mut written = now.clone();
            for (corner, want) in tiles(tile, high).zip(&first) {
                let size = [tile as usize, high as usize];
                if *want > 0.999 || *want < 0.001 {
                    continue;
                }
                let (mut low, mut most) = (0.25f32, 4.0f32);
                for _ in 0..12 {
                    let half = (low + most) / 2.0;
                    if kept(&now, &weight, wide, corner, size, half) < *want { low = half } else { most = half }
                }
                for y in corner[1]..corner[1] + size[1] {
                    for i in (y * wide + corner[0])..(y * wide + corner[0] + size[0]) {
                        written[i * 4 + 3] = (f32::from(now[i * 4 + 3]) * most).round().min(255.0) as u8;
                    }
                }
            }
            all.extend_from_slice(&written);
        }
        atlas.smaller = !all.is_empty();
        atlas.texels.extend_from_slice(&all);
    }
}

impl Atlas {
    /// Its columns as the shader takes them: with 4 096 times its rows where its smaller sizes follow.
    pub(crate) fn across(&self) -> f32 {
        (self.columns + if self.smaller { self.rows * 4096 } else { 0 }) as f32
    }

    /// Its tiles' size as the shader takes it: the width, and 4 096 times the height of those that are not square.
    pub(crate) fn size(&self) -> f32 {
        (self.tile + if self.high == self.tile { 0 } else { self.high * 4096 }) as f32
    }
}

impl Vmdl {
    pub(crate) fn parse(b: &[u8]) -> Result<Vmdl, String> {
        let u32_at = |o: usize| b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or("short file");
        let f32_at = |o: usize| u32_at(o).map(f32::from_bits);
        let version = u32_at(4)?;
        if b.get(0..4) != Some(b"VMDL") || !(1..=2).contains(&version) {
            return Err("not a version 1 or 2 .vmdl".into());
        }
        let stride = if version == 1 { VERTEX_BYTES_V1 } else { VERTEX_BYTES };
        let (joints, segments, vertices, indices) = (u32_at(8)? as usize, u32_at(12)? as usize, u32_at(16)? as usize, u32_at(20)? as usize);
        // 18 joints: a file from before the virtual joints of the head and hands (04/12), 24 from before the fingers
        // (04/12), whose segments use none of the later ones.
        if !matches!(joints, 18 | 24) && joints != JOINTS.len() || segments == 0 || segments > MAX_SEGMENTS || vertices == 0 || indices % 3 != 0 {
            return Err(format!("unexpected counts: {joints} joints, {segments} segments, {vertices} vertices, {indices} indices"));
        }
        let mut at = 24;
        let mut bind = Vec::with_capacity(joints);
        for i in 0..joints {
            let id = u32_at(at)?;
            if id != joint_id(i) {
                return Err(format!("joint {i} is {id:#x}, expected {} ({:#x})", JOINTS[i].0, joint_id(i)));
            }
            bind.push([f32_at(at + 4)?, f32_at(at + 8)?, f32_at(at + 12)?]);
            at += 16;
        }
        bind.resize(JOINTS.len(), [0.0; 3]);
        let mut segs = Vec::with_capacity(segments);
        for _ in 0..segments {
            let s = b.get(at..at + 4).ok_or("short file")?;
            if s[0] as usize >= joints || s[1] as usize >= joints || s[2] > 4 || (s[2] >= 2 && s[3] as usize >= joints) {
                return Err("bad segment".into());
            }
            if s[2] >= 3 && hand_of(s[3] as usize).is_none() {
                return Err("a finger's segment not turned by a hand".into());
            }
            segs.push([s[0], s[1], s[2], if s[2] >= 2 { s[3] } else { 0 }]);
            at += 4;
        }
        let raw = b.get(at..at + vertices * stride).ok_or("short file")?;
        let verts: Vec<u8> = if version == 1 {
            // No texture coordinates: (0, 0) and no tile.
            raw.chunks(stride).flat_map(|v| v.iter().copied().chain([0u8; 8]).chain([255, 0, 0, 0])).collect()
        } else {
            raw.to_vec()
        };
        if verts.chunks(VERTEX_BYTES).any(|v| v[28] as usize >= segments || v[29] as usize >= segments) {
            return Err("a vertex bound to a missing segment".into());
        }
        if verts.chunks(VERTEX_BYTES).any(|v| v[43] & 1 == 1 && (v[24] as usize >= segments || v[25] as usize >= segments)) {
            return Err("a vertex bound to a missing further segment".into());
        }
        at += vertices * stride;
        let idx: Vec<u32> = b.get(at..at + indices * 4).ok_or("short file")?.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        if idx.iter().any(|&i| i as usize >= vertices) {
            return Err("an index past the vertices".into());
        }
        at += indices * 4;
        let atlas = if version == 2 {
            let (size, columns, rows) = (u32_at(at)?, u32_at(at + 4)?, u32_at(at + 8)?);
            // Its high half: how high a tile is, where it is not as wide.
            let (tile, high) = (size & 0xFFFF, if size >> 16 == 0 { size } else { size >> 16 });
            if !(1..=4095).contains(&tile) || !(1..=4095).contains(&high) || !(1..=16).contains(&columns) || !(1..=16).contains(&rows) {
                return Err(format!("unexpected atlas: tiles of {tile}, {columns} x {rows}"));
            }
            let bytes = tile as usize * columns as usize * high as usize * rows as usize * 4;
            let texels = b.get(at + 12..at + 12 + bytes).ok_or("short atlas")?.to_vec();
            let tiles = columns * rows;
            if verts.chunks(VERTEX_BYTES).any(|v| v[40] != 255 && u32::from(v[40]) >= tiles) {
                return Err("a vertex on a missing atlas tile".into());
            }
            // Its last byte past its lowest bit: the tile of its edge light + 1 (the chakra of the Storm games), 0: none.
            if verts.chunks(VERTEX_BYTES).any(|v| u32::from(v[43] >> 1) > tiles) {
                return Err("an edge light on a missing atlas tile".into());
            }
            at += 12 + bytes;
            Some(Atlas { tile, high, columns, rows, texels, smaller: false })
        } else {
            None
        };
        let skel = skel_block(b, at, &bind)?;
        let turning = Turning::of(skel.as_ref(), &bind, &segs);
        if skel.is_some() {
            at += 8 + u32_at(at + 4)? as usize;
        }
        let own = if b.get(at..at + 4) == Some(b"NODE") {
            let len = u32_at(at + 4)? as usize;
            let text = std::str::from_utf8(b.get(at + 8..at + 8 + len).ok_or("short NODE block")?).map_err(|e| format!("NODE block not UTF-8: {e}"))?;
            let tiles = atlas.as_ref().map_or(0, |a| a.columns * a.rows);
            if verts.chunks(VERTEX_BYTES).any(|v| u32::from(v[42]) >= tiles || u32::from(v[41]) > atlas.as_ref().map_or(0, |a| a.high.max(if v[41] == 255 { 255 } else { 0 }))) {
                return Err("a vertex without its ramp".into());
            }
            Some(Own::parse(text, &segs, &verts, idx.len())?)
        } else {
            None
        };
        if own.is_some() {
            at += 8 + u32_at(at + 4)? as usize;
        }
        let fire = if b.get(at..at + 4) == Some(b"FIRE") {
            let len = u32_at(at + 4)? as usize;
            if len != vertices * FIRE_BYTES {
                return Err(format!("FIRE block of {len} bytes for {vertices} vertices"));
            }
            let fire = b.get(at + 8..at + 8 + len).ok_or("short FIRE block")?.to_vec();
            let tiles = atlas.as_ref().map_or(0, |a| a.columns * a.rows);
            if fire.chunks(FIRE_BYTES).any(|f| f[4] != 0 && (u32::from(f[4]) > tiles || f[5] == 0 || f[6] == 0 || f[7] == 0)) {
                return Err("flames on a missing atlas tile, or with no cells".into());
            }
            Some(fire)
        } else {
            None
        };
        Ok(Vmdl { joints: bind, segments: segs, vertices: verts, indices: idx, atlas, skel, turning, own, fire })
    }

    /// The parts of the indices to draw for this face: where each begins and how many. All of them for a model that
    /// has one face.
    pub(crate) fn parts(&self, face: larp_modmenu::nodes::Face) -> Vec<(u32, u32)> {
        let Some(own) = &self.own else { return vec![(0, self.indices.len() as u32)] };
        let mouth = [face.mouth as usize, usize::from(larp_modmenu::nodes::CLENCHED), 0].into_iter().find_map(|m| own.faces.get(m));
        std::iter::once((0, own.body)).chain(mouth.map(|m| m[usize::from(face.closed)])).collect()
    }
}

/// The `SKEL` block at `at` (`SKEL`, u32 length, a TOML table as [`larp_modmenu::skel::Skeleton::from_toml`] reads
/// it); `None` when the file ends there or carries something else (left to later blocks). A block that does not
/// put every joint of the drawing on its bind position within 1 mm is refused: the model would be drawn wrong.
fn skel_block(b: &[u8], at: usize, bind: &[V3]) -> Result<Option<larp_modmenu::skel::Skeleton>, String> {
    if b.get(at..at + 4) != Some(b"SKEL") {
        return Ok(None);
    }
    let len = u32::from_le_bytes(b.get(at + 4..at + 8).ok_or("short SKEL block")?.try_into().unwrap()) as usize;
    let text = std::str::from_utf8(b.get(at + 8..at + 8 + len).ok_or("short SKEL block")?).map_err(|e| format!("SKEL block not UTF-8: {e}"))?;
    let skel = larp_modmenu::skel::Skeleton::from_text(text).map_err(|e| format!("SKEL block: {e}"))?;
    let Some(at_rest) = skel.joints(&skel.rest()) else {
        return Err(format!("SKEL block: skeleton {} does not name every joint of the drawing", skel.name));
    };
    for (j, (name, _)) in JOINTS.iter().enumerate() {
        let d = sub(at_rest[j], bind[j]);
        if dot(d, d).sqrt() > 0.001 {
            return Err(format!("SKEL block: {name} rests {:.1} mm from its bind position", dot(d, d).sqrt() * 1000.0));
        }
    }
    Ok(Some(skel))
}

type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> Option<V3> {
    let l = dot(a, a).sqrt();
    (l > 1e-5 && l.is_finite()).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

/// LOCAL (V7.1, 05/12/2026) `LARP_MOD_MODEL_TWIST=1` (off by default: a prototype the player judges on the preview's
/// videos): the limbs' axial twist rebuilt from the joints. A limb segment's y is the shoulders' or the hips' line made
/// orthogonal to it: an arm or a leg turned about its own axis (a thigh turned in for a roundhouse kick, an arm raised
/// with the elbow up, the forearm bent at the elbow from the model's A-pose) is drawn untwisted, 30 to 60 degrees off on
/// average on the spinning kick's Mixamo frames (`scripts/blender/twist_study.py`, docs/custom/TAKEDOWN_V7_1.md). With it
/// on, the upper arm and forearm take the elbow's hinge axis (the normal of the shoulder-elbow-wrist plane, elbows
/// bending forward), the thigh and calf the knee's (knees bending back) once the joint is bent (10 to 30 degrees: the old
/// line, then the hinge): 4 to 18 degrees off on the same frames. Joints only: the tracks, the game's skeleton and the
/// models stay as they are; bind (straight limbs) and current poses go through the same rule.
pub(crate) fn twist_on() -> bool {
    static TWIST: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TWIST.get_or_init(|| std::env::var("LARP_MOD_MODEL_TWIST").is_ok_and(|v| v.trim() == "1"))
}

/// The hinge a limb segment starting at joint `start` bends about (V7.1, [`twist_on`]): its chain's three joints and
/// the sign that turns `upper x lower` to the body's right (elbows bend forward: right; knees back: left).
fn hinge_of(start: usize) -> Option<([usize; 3], f32)> {
    match start {
        4 | 5 => Some(([4, 5, 6], 1.0)),
        7 | 8 => Some(([7, 8, 9], 1.0)),
        10 | 11 => Some(([10, 11, 12], -1.0)),
        14 | 15 => Some(([14, 15, 16], -1.0)),
        _ => None,
    }
}

/// A limb segment's y with the twist rebuilt (see [`twist_on`]): `line` (the old y) turned toward the hinge's axis by
/// how bent the joint is.
fn hinged(joints: &[V3], start: usize, x: V3, line: V3) -> V3 {
    let Some(([a, b, c], sign)) = hinge_of(start) else { return line };
    let (Some(upper), Some(lower)) = (norm(sub(joints[b], joints[a])), norm(sub(joints[c], joints[b]))) else { return line };
    let bend = dot(upper, lower).clamp(-1.0, 1.0).acos().to_degrees();
    let w = ((bend - 10.0) / 20.0).clamp(0.0, 1.0);
    let w = w * w * (3.0 - 2.0 * w);
    if w <= 0.0 {
        return line;
    }
    let n = cross(upper, lower);
    let n = [n[0] * sign, n[1] * sign, n[2] * sign];
    let k = dot(n, x);
    let Some(axis) = norm([n[0] - k * x[0], n[1] - k * x[1], n[2] - k * x[2]]) else { return line };
    let mixed = [line[0] * (1.0 - w) + axis[0] * w, line[1] * (1.0 - w) + axis[1] * w, line[2] * (1.0 - w) + axis[2] * w];
    let k = dot(mixed, x);
    norm([mixed[0] - k * x[0], mixed[1] - k * x[1], mixed[2] - k * x[2]]).unwrap_or(if w > 0.5 { axis } else { line })
}

/// The hand whose "along" virtual joint is joint `along` of [`JOINTS`]: its joint and its "flat" virtual joint.
fn hand_of(along: usize) -> Option<(usize, usize)> {
    let name = JOINTS.get(along)?.0;
    let (bone, axis) = name.split_once('+')?;
    let at = |n: &str| JOINTS.iter().position(|(x, _)| *x == n);
    (axis == "X").then_some(())?;
    Some((at(bone)?, at(&format!("{bone}+Y"))?))
}

/// Each segment's frame (columns x, y, z) and origin, from joint positions (scripts/prepare-model.py `frames`). A
/// segment of secondary 2 (the head and hands, 04/12) takes its y from its start to its fourth joint: with the virtual
/// joints of [`JOINTS`] along the bone's own axes, its frame turns as the bone does. Secondaries 3 and 4 (a finger's
/// bones, 04/12; the fourth joint a hand's "along" joint): y from the hand's y (3, the fingers: across them) or its
/// z (4, the thumb, which lies along the hand's y), the other one when the bone lies along it.
pub(crate) fn frames(joints: &[V3], segments: &[[u8; 4]]) -> Option<Vec<([V3; 3], V3)>> {
    frames_twisted(joints, segments, twist_on())
}

/// [`frames`], the limbs' twist rebuilt or not ([`twist_on`]).
pub(crate) fn frames_twisted(joints: &[V3], segments: &[[u8; 4]], twist: bool) -> Option<Vec<([V3; 3], V3)>> {
    let j = |name: &str| JOINTS.iter().position(|(n, _)| *n == name).map(|i| joints[i]);
    let hips = sub(j("SKEL_R_Thigh")?, j("SKEL_L_Thigh")?);
    let shoulders = sub(j("SKEL_R_UpperArm")?, j("SKEL_L_UpperArm")?);
    let across = |side: V3, x: V3| {
        let k = dot(side, x);
        norm([side[0] - k * x[0], side[1] - k * x[1], side[2] - k * x[2]])
    };
    segments
        .iter()
        .map(|s| {
            let (a, b) = (joints[s[0] as usize], joints[s[1] as usize]);
            let x = norm(sub(b, a))?;
            let y = match s[2] {
                0 if twist => hinged(joints, s[0] as usize, x, across(hips, x)?),
                1 if twist => hinged(joints, s[0] as usize, x, across(shoulders, x)?),
                0 => across(hips, x)?,
                1 => across(shoulders, x)?,
                2 => across(sub(joints[s[3] as usize], a), x)?,
                sec => {
                    let (hand, flat) = hand_of(s[3] as usize)?;
                    let o = joints[hand];
                    let hx = norm(sub(joints[s[3] as usize], o))?;
                    let hy = across(sub(joints[flat], o), hx)?;
                    let hz = cross(hx, hy);
                    let (first, second) = if sec == 3 { (hy, hz) } else { (hz, hy) };
                    across(first, x).filter(|_| dot(first, x).abs() < 0.95).or_else(|| across(second, x))?
                }
            };
            Some(([x, y, cross(x, y)], a))
        })
        .collect()
}

/// Each segment's matrix (three rows of a 3x4, translation last) taking a bind-pose vertex to `current` (positions
/// relative to the camera): `F_cur * F_bind^T`, then the origins.
pub(crate) fn bone_rows(bind: &[([V3; 3], V3)], current: &[([V3; 3], V3)]) -> Vec<[f32; 12]> {
    bone_rows_stretched(bind, current, &[])
}

/// LOCAL (04/12, GOJO SATORU): how much each segment is stretched along itself so that a model of other proportions
/// (Gojo, from another game: pelvis 0.30 m and chest 0.29 m where the player's are 0.19 and 0.33, session
/// 2026-12-04_00-18-09_gojo, which left his collar 4 cm under the neck: "le cou allongé") meets the skeleton it is
/// drawn on at every joint: the current length over the bind length.
/// - `between_joints` (the drawing in the scene, whose shader stretches only the part between the two joints and moves
///   what lies past the end as a whole): every segment, within 0.5 to 1.6;
/// - else (a whole segment scaled by its matrix): the upper arms, forearms, thighs and calves only, within 0.75 to
///   1.33 (a head squeezed along its segment looks wrong).
/// A segment of secondary 2 and up (head, hands, fingers: their end is a virtual joint or a finger's, near or
/// rigid on both skeletons) is never stretched.
/// `LARP_MOD_MODEL_FIT=0`: none; `=1`: limbs only.
pub(crate) fn stretch(bind_joints: &[V3], current_joints: &[V3], segments: &[[u8; 4]], between_joints: bool) -> Vec<f32> {
    static FIT: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    let fit = *FIT.get_or_init(|| match std::env::var("LARP_MOD_MODEL_FIT").ok().as_deref() {
        Some("0") => 0,
        Some("1") => 1,
        _ => 2,
    });
    let (fit, low, high) = if between_joints { (fit, 0.5, 1.6) } else { (fit.min(1), 0.75, 1.33) };
    // Joints of JOINTS starting a limb's segment: upper arms, forearms, thighs, calves.
    const LIMBS: [u8; 8] = [4, 5, 7, 8, 10, 11, 14, 15];
    let length = |j: &[V3], s: &[u8; 4]| {
        let d = sub(j[s[1] as usize], j[s[0] as usize]);
        dot(d, d).sqrt()
    };
    segments
        .iter()
        .map(|s| {
            let wanted = s[2] < 2 && (fit >= 1 && LIMBS.contains(&s[0]) || fit >= 2 && between_joints);
            let (b, c) = (length(bind_joints, s), length(current_joints, s));
            if wanted && b > 1e-3 && c.is_finite() { (c / b).clamp(low, high) } else { 1.0 }
        })
        .collect()
}

/// LOCAL (06/12, the player: "trouve des solutions pour avoir les doigts et bras bien pliables et contrôlables, par
/// exemple dans le domain expansion quand gojo croise l'index et le majeur"): the fingers of `skeleton` rebuilt for a
/// model of other hand proportions (`bind_joints`, its bind pose). A finger's bones are drawn rigid, each from its own
/// joint: where the model's are shorter than the skeleton's (the T-shirt look's, 2.7 to 3.8 cm against 4.5 to 5.5)
/// its phalanges came apart at the joints, and where its hand is longer (knuckles 10.9 cm from the wrist against 8.8
/// to 10) its fingers began inside its palm. Each finger now starts where the model's hand has it (its base joint
/// carried by the hand's turn from the bind pose to `skeleton`, [`larp_modmenu::scene::hand_frame`]) and each bone
/// keeps the skeleton's direction with the model's length: the title's or a sign's bend and spread, the model's hand.
/// Unchanged when a hand's frame cannot be had, or a joint is not finite. `LARP_MOD_MODEL_FINGERS=0`: off.
pub(crate) fn model_fingers(bind_joints: &[V3], skeleton: &[V3]) -> Vec<V3> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let on = *ON.get_or_init(|| std::env::var("LARP_MOD_MODEL_FINGERS").map_or(true, |v| v.trim() != "0"));
    model_fingers_if(on, bind_joints, skeleton)
}

/// [`model_fingers`], on or off.
pub(crate) fn model_fingers_if(on: bool, bind_joints: &[V3], skeleton: &[V3]) -> Vec<V3> {
    use larp_modmenu::scene::{finger_joint, hand_frame};
    let mut out = skeleton.to_vec();
    let (Ok(b), Ok(s)) = (<&[V3; JOINTS.len()]>::try_from(bind_joints), <&[V3; JOINTS.len()]>::try_from(skeleton)) else {
        return out;
    };
    if !on {
        return out;
    }
    let finite = |v: V3| v.iter().all(|c| c.is_finite());
    for right in [true, false] {
        let (Some((ob, fb)), Some((oc, fc))) = (hand_frame(b, right), hand_frame(s, right)) else { continue };
        for f in 0..5 {
            let j = |k: usize| finger_joint(right, f, k);
            if !(0..4).all(|k| finite(b[j(k)]) && finite(s[j(k)])) {
                continue;
            }
            let rel = sub(b[j(0)], ob);
            let local = [dot(rel, fb[0]), dot(rel, fb[1]), dot(rel, fb[2])];
            let mut at: V3 = std::array::from_fn(|c| oc[c] + fc[0][c] * local[0] + fc[1][c] * local[1] + fc[2][c] * local[2]);
            let mut chain = [at; 4];
            let whole = (1..4).all(|k| {
                let Some(d) = norm(sub(s[j(k)], s[j(k - 1)])) else { return false };
                let l = sub(b[j(k)], b[j(k - 1)]);
                let l = dot(l, l).sqrt();
                at = std::array::from_fn(|c| at[c] + d[c] * l);
                chain[k] = at;
                true
            });
            if whole {
                for (k, p) in chain.into_iter().enumerate() {
                    out[j(k)] = p;
                }
            }
        }
    }
    out
}

/// [`bone_rows`] with each segment stretched along itself by `stretch` (missing: 1): `F_cur * S * F_bind^T`.
pub(crate) fn bone_rows_stretched(bind: &[([V3; 3], V3)], current: &[([V3; 3], V3)], stretch: &[f32]) -> Vec<[f32; 12]> {
    bind.iter()
        .zip(current)
        .enumerate()
        .map(|(i, ((fb, ob), (fc, oc)))| {
            let along = stretch.get(i).copied().unwrap_or(1.0);
            let mut m = [[0f32; 3]; 3];
            for (r, row) in m.iter_mut().enumerate() {
                for (c, v) in row.iter_mut().enumerate() {
                    *v = (0..3).map(|k| fc[k][r] * fb[k][c] * if k == 0 { along } else { 1.0 }).sum();
                }
            }
            let t: V3 = std::array::from_fn(|r| oc[r] - (0..3).map(|c| m[r][c] * ob[c]).sum::<f32>());
            [m[0][0], m[0][1], m[0][2], t[0], m[1][0], m[1][1], m[1][2], t[1], m[2][0], m[2][1], m[2][2], t[2]]
        })
        .collect()
}

/// LOCAL (VICE SOULS step 0B, 12/12/2026): the rotation path. Each segment's matrix from the model's own skeleton
/// (`Vmdl::skel`) bent by `pose` (local rotations, the root's translation): the world rotation of the bone that
/// starts the segment against its rest world rotation (`R_cur * R_bind^T`), the origin carried along
/// (`p_cur - R * p_bind`, `camera` taken off as the drawing wants). The joints' positions come from the skeleton's own
/// rest translations (this model's bone lengths), the twist about each bone from the rotations themselves (which the
/// position path, [`frames_twisted`], can only guess): a pure swing gives the same rows as the position path, a twist
/// gives what the position path cannot see. No stretch: the pose is the model's. `None` without a `SKEL` block or
/// with a segment whose start joint has no bone.
#[allow(dead_code)] // the offline preview's
pub(crate) fn rotation_rows(vmdl: &Vmdl, pose: &larp_modmenu::skel::Pose, camera: V3) -> Option<Vec<[f32; 12]>> {
    let skel = vmdl.skel.as_ref().or(vmdl.turning.as_ref().map(|t| &t.skel))?;
    let bind = skel.fk(&skel.rest());
    let cur = skel.fk(pose);
    let bones: Option<Vec<usize>> = vmdl.segments.iter().map(|s| skel.index(JOINTS.get(s[0] as usize)?.0)).collect();
    Some(rows_from_rotations(&bind, &cur, &bones?, camera))
}

/// [`rotation_rows`] from world (rotation, position) pairs at bind and now, `bones[i]` being the bone of segment `i`.
pub(crate) fn rows_from_rotations(bind: &[([f32; 4], V3)], cur: &[([f32; 4], V3)], bones: &[usize], camera: V3) -> Vec<[f32; 12]> {
    use larp_modmenu::skel::{conj, mul, normalize};
    bones
        .iter()
        .map(|&k| {
            let q = normalize(mul(cur[k].0, conj(bind[k].0)));
            let m = quat_matrix(q);
            let (ob, oc) = (bind[k].1, sub(cur[k].1, camera));
            let t: V3 = std::array::from_fn(|r| oc[r] - (0..3).map(|c| m[r][c] * ob[c]).sum::<f32>());
            [m[0][0], m[0][1], m[0][2], t[0], m[1][0], m[1][1], m[1][2], t[1], m[2][0], m[2][1], m[2][2], t[2]]
        })
        .collect()
}

/// The rotation matrix (rows) of a unit quaternion (x, y, z, w).
pub(crate) fn quat_matrix(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [x, y, z, w] = q;
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

const SOURCE: &str = r#"
#define RS "RootFlags(ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT), CBV(b0), RootConstants(num32BitConstants=16, b1)"
cbuffer Bones : register(b0) { float4 bones[576]; };
cbuffer View : register(b1) { row_major float4x4 clip; };
struct I { float3 p : POSITION; float3 n : NORMAL; float4 c : COLOR; uint2 s : BLENDINDICES; float2 w : BLENDWEIGHT; };
struct V { float4 at : SV_Position; float3 n : NORMAL; float4 c : COLOR; };
float3 place(uint s, float4 p) { return float3(dot(bones[s * 3], p), dot(bones[s * 3 + 1], p), dot(bones[s * 3 + 2], p)); }
[RootSignature(RS)]
V vs(I i) {
    float3 p = place(i.s.x, float4(i.p, 1)) * i.w.x + place(i.s.y, float4(i.p, 1)) * i.w.y;
    float3 n = place(i.s.x, float4(i.n, 0)) * i.w.x + place(i.s.y, float4(i.n, 0)) * i.w.y;
    V v;
    v.at = mul(clip, float4(p, 1));
    v.n = n;
    v.c = i.c;
    return v;
}
[RootSignature(RS)]
float4 ps(V v) : SV_Target {
    float light = 0.55 + 0.45 * saturate(dot(normalize(v.n), normalize(float3(0.35, -0.45, 0.82))));
    return float4(v.c.rgb * light, 1);
}
"#;

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointer is ours.
    unsafe {
        D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("skinned"), None, None, entry, target, 0, 0, &mut code, None)?;
    }
    code.ok_or_else(windows::core::Error::empty)
}

pub(crate) struct Skinned {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    model: Vmdl,
    bind: Vec<([V3; 3], V3)>,
    vertices: ID3D12Resource,
    indices: ID3D12Resource,
    bones: (ID3D12Resource, *mut u8),
    depth: Option<(ID3D12Resource, (u32, u32))>,
    turn: usize,
}
// SAFETY: D3D12 objects are free-threaded; the mapped bone memory is only written under the presenter's lock.
unsafe impl Send for Skinned {}
// SAFETY: as above.
unsafe impl Sync for Skinned {}

impl Skinned {
    /// The model of `LARP_MOD_MODEL` and its pipeline for back buffers of `format`.
    pub(crate) fn new(host: &Host, format: DXGI_FORMAT) -> Result<Self, String> {
        // The look chosen (the player, 11/12: GOJO was drawn on the pause menu and on black screens with SKIN SUKUNA on).
        let look = larp_modmenu::features::gojo_look();
        let path = larp_modmenu::features::gojo_look_path(look).or_else(larp_modmenu::characters::first_model).ok_or("no model of ours installed")?;
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.to_string_lossy()))?;
        let model = Vmdl::parse(&bytes)?;
        let bind = frames(&model.joints, &model.segments).ok_or("the model's bind joints make no frames")?;
        let (vs, ps) = (compile(s!("vs"), s!("vs_5_1")).map_err(|e| e.to_string())?, compile(s!("ps"), s!("ps_5_1")).map_err(|e| e.to_string())?);
        let upload = |data: &[u8]| -> Result<ID3D12Resource, String> {
            let (res, ptr) = host.upload_buffer(crate::hostmem::Pool::Upload, data.len() as u64).ok_or("upload buffer not made")?;
            // SAFETY: a mapped upload buffer of this size.
            unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len()) };
            Ok(res)
        };
        let vertices = upload(&model.vertices)?;
        let index_bytes: Vec<u8> = model.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let indices = upload(&index_bytes)?;
        let bones = host.upload_buffer(crate::hostmem::Pool::Upload, (SLOTS * MOST * BONES_STRIDE) as u64).ok_or("bone buffer not made")?;
        // SAFETY: the blobs' own bytes, alive through the calls.
        unsafe {
            let blob = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize());
            let device = &host.device;
            let root: ID3D12RootSignature = device.CreateRootSignature(0, blob(&vs)).map_err(|e| e.to_string())?;
            let code = |b: &ID3DBlob| D3D12_SHADER_BYTECODE { pShaderBytecode: b.GetBufferPointer(), BytecodeLength: b.GetBufferSize() };
            let element = |name: PCSTR, format: DXGI_FORMAT, offset: u32| D3D12_INPUT_ELEMENT_DESC {
                SemanticName: name,
                SemanticIndex: 0,
                Format: format,
                InputSlot: 0,
                AlignedByteOffset: offset,
                InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            };
            let layout = [
                element(s!("POSITION"), DXGI_FORMAT_R32G32B32_FLOAT, 0),
                element(s!("NORMAL"), DXGI_FORMAT_R32G32B32_FLOAT, 12),
                element(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, 24),
                element(s!("BLENDINDICES"), DXGI_FORMAT_R8G8_UINT, 28),
                element(s!("BLENDWEIGHT"), DXGI_FORMAT_R8G8_UNORM, 30),
            ];
            let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: code(&vs),
                PS: code(&ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: false.into(),
                    ..Default::default()
                },
                DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                    DepthEnable: true.into(),
                    DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
                    DepthFunc: D3D12_COMPARISON_FUNC_GREATER,
                    ..Default::default()
                },
                InputLayout: D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: layout.as_ptr(), NumElements: layout.len() as u32 },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                DSVFormat: DXGI_FORMAT_D32_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            desc.RTVFormats[0] = format;
            desc.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            let pso = device.CreateGraphicsPipelineState(&desc).map_err(|e| e.to_string())?;
            Ok(Skinned { root, pso, model, bind, vertices, indices, bones, depth: None, turn: 0 })
        }
    }

    pub(crate) fn vertex_count(&self) -> usize {
        self.model.vertices.len() / VERTEX_BYTES
    }

    fn depth(&mut self, host: &Host, size: (u32, u32)) -> Option<ID3D12Resource> {
        if self.depth.as_ref().is_some_and(|(_, s)| *s == size) {
            return self.depth.as_ref().map(|(d, _)| d.clone());
        }
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(size.0),
            Height: size.1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_D32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
            ..Default::default()
        };
        let clear = D3D12_CLEAR_VALUE {
            Format: DXGI_FORMAT_D32_FLOAT,
            Anonymous: D3D12_CLEAR_VALUE_0 { DepthStencil: D3D12_DEPTH_STENCIL_VALUE { Depth: 0.0, Stencil: 0 } },
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a depth texture, kept in the depth-write state.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_DEPTH_WRITE, Some(&clear), &mut made)
                .ok()?;
        }
        let made = made?;
        self.depth = Some((made.clone(), size));
        Some(made)
    }

    /// The model drawn over each skeleton of `scene` on `back` (render-target state); the number drawn.
    pub(crate) fn record(
        &mut self,
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        scene: &Scene,
    ) -> usize {
        let Some(depth) = self.depth(host, (width, height)) else { return 0 };
        let clip = larp_modmenu::scene::clip_matrix(scene, width as f32 / height.max(1) as f32);
        self.turn = (self.turn + 1) % SLOTS;
        let slot = self.turn * MOST * BONES_STRIDE;
        let mut drawn = 0;
        // SAFETY: an open list, live resources in the states named, constants copied by the calls; the bone slot
        // written is not read by a frame in the air (SLOTS frames apart).
        unsafe {
            let rtv = host.rtv(0, Some(back), None);
            let dsv = host.dsv(&depth, None);
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0.0, 0, None);
            list.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&self.pso);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.IASetVertexBuffers(
                0,
                Some(&[D3D12_VERTEX_BUFFER_VIEW {
                    BufferLocation: self.vertices.GetGPUVirtualAddress(),
                    SizeInBytes: self.model.vertices.len() as u32,
                    StrideInBytes: VERTEX_BYTES as u32,
                }]),
            );
            list.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW {
                BufferLocation: self.indices.GetGPUVirtualAddress(),
                SizeInBytes: (self.model.indices.len() * 4) as u32,
                Format: DXGI_FORMAT_R32_UINT,
            }));
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }]);
            let flat: Vec<f32> = clip.iter().flatten().copied().collect();
            list.SetGraphicsRoot32BitConstants(1, 16, flat.as_ptr().cast(), 0);
            for skeleton in scene.skeletons.iter().take(MOST) {
                let relative: Vec<V3> = skeleton.iter().map(|j| sub(*j, scene.camera)).collect();
                let Some(current) = frames(&relative, &self.model.segments) else { continue };
                let rows = bone_rows_stretched(&self.bind, &current, &stretch(&self.model.joints, &relative, &self.model.segments, false));
                let at = slot + drawn * BONES_STRIDE;
                std::ptr::copy_nonoverlapping(rows.as_ptr().cast::<u8>(), self.bones.1.add(at), rows.len() * 48);
                list.SetGraphicsRootConstantBufferView(0, self.bones.0.GetGPUVirtualAddress() + at as u64);
                for (first, count) in self.model.parts(Default::default()) {
                    list.DrawIndexedInstanced(count, 1, first, 0, 0);
                }
                drawn += 1;
            }
        }
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny(joints: &[V3]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"VMDL");
        for v in [1u32, JOINTS.len() as u32, 1, 3, 3] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for (i, j) in joints.iter().enumerate() {
            b.extend_from_slice(&joint_id(i).to_le_bytes());
            for c in j {
                b.extend_from_slice(&c.to_le_bytes());
            }
        }
        b.extend_from_slice(&[0, 1, 0, 0]);
        for _ in 0..3 {
            b.extend_from_slice(&[0u8; 28]);
            b.extend_from_slice(&[0, 0, 255, 0]);
        }
        for i in 0..3u32 {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b
    }

    fn standing() -> Vec<V3> {
        // An upright skeleton facing +y, right at +x (the order of JOINTS).
        let body = [
            [0.0, 0.0, 0.0], [0.0, 0.0, 0.33], [0.0, 0.0, 0.48], [0.0, 0.0, 0.62],
            [0.18, 0.0, 0.46], [0.25, 0.0, 0.2], [0.46, 0.0, 0.05],
            [-0.18, 0.0, 0.46], [-0.25, 0.0, 0.2], [-0.46, 0.0, 0.05],
            [0.1, 0.0, -0.05], [0.11, 0.0, -0.49], [0.15, 0.0, -0.9], [0.17, 0.16, -0.97],
            [-0.1, 0.0, -0.05], [-0.11, 0.0, -0.49], [-0.15, 0.0, -0.9], [-0.17, 0.16, -0.97],
            // Virtual joints: the head's +y (ahead) and +z (its left), each hand's +x (on along the forearm) and +y.
            [0.0, 0.1, 0.62], [-0.1, 0.0, 0.62],
            [0.53, 0.0, -0.02], [0.46, 0.1, 0.05], [-0.53, 0.0, -0.02], [-0.46, 0.1, 0.05],
        ];
        // The fingers, made from the hands as the game adapter makes them when the title has none.
        let mut all = [[f32::NAN; 3]; JOINTS.len()];
        all[..body.len()].copy_from_slice(&body);
        larp_modmenu::scene::complete(&mut all).expect("a whole skeleton");
        all.to_vec()
    }

    /// An atlas of one tile, left half red and shown, right half bright green and shown by nothing, a cut-out in two columns of
    /// every four: its smaller sizes hold no green, keep the cut-out's share, and stop at the least tile.
    #[test]
    fn the_smaller_atlases_hold_what_is_shown_only() {
        let n = 64usize;
        let texels: Vec<u8> = (0..n * n).flat_map(|i| if i % n < n / 2 { [255, 0, 0, if i % 4 < 2 { 255 } else { 0 }] } else { [0, 255, 0, 255] }).collect();
        let vertex = |x: f32, y: f32| {
            let mut v = vec![0u8; VERTEX_BYTES];
            v[32..36].copy_from_slice(&x.to_le_bytes());
            v[36..40].copy_from_slice(&y.to_le_bytes());
            v
        };
        let edge = 0.5 - 2.0 / n as f32;
        let vertices: Vec<u8> = [(0.0, 0.0), (edge, 0.0), (0.0, 1.0), (edge, 1.0)].iter().flat_map(|&(x, y)| vertex(x, y)).collect();
        let atlas = Atlas { tile: n as u32, high: n as u32, columns: 1, rows: 1, texels, smaller: false };
        let mut m = Vmdl { joints: vec![], segments: vec![], vertices, indices: vec![0, 1, 2, 2, 1, 3], atlas: Some(atlas), skel: None, turning: None, own: None, fire: None };
        m.add_smaller();
        let a = m.atlas.as_ref().unwrap();
        assert_eq!(a.texels.len(), 4 * (64 * 64 + 32 * 32 + 16 * 16));
        assert_eq!(a.across(), 4097.0);
        let level = &a.texels[4 * (64 * 64 + 32 * 32)..];
        for y in 0..16 {
            for x in 0..8 {
                let t = &level[(y * 16 + x) * 4..][..4];
                assert!(t[0] > 250 && t[1] == 0, "{x},{y}: {t:?}");
            }
        }
        let before = a.texels.len();
        m.add_smaller();
        assert_eq!(m.atlas.unwrap().texels.len(), before, "once only");
    }

    /// A Storm body's triangle (ramp 255): the picture it shows away from the light is shown where its own picture is.
    #[test]
    fn the_shaded_side_of_a_storm_body_is_shown_too() {
        let vertex = |x: f32, y: f32| {
            let mut v = vec![0u8; VERTEX_BYTES];
            v[32..36].copy_from_slice(&x.to_le_bytes());
            v[36..40].copy_from_slice(&y.to_le_bytes());
            v[40..44].copy_from_slice(&[0, 255, 1, 1]);
            v
        };
        let vertices: Vec<u8> = [(0.0, 0.0), (0.4, 0.0), (0.0, 0.4)].iter().flat_map(|&(x, y)| vertex(x, y)).collect();
        let atlas = Atlas { tile: 16, high: 16, columns: 2, rows: 1, texels: vec![255; 32 * 16 * 4], smaller: false };
        let shown = shown_texels(&atlas, &vertices, &[0, 1, 2]);
        assert!(shown[2 * 32 + 2] && shown[2 * 32 + 16 + 2], "both tiles at the same place");
        assert!(!shown[12 * 32 + 10] && !shown[12 * 32 + 16 + 10], "nothing far from it");
    }

    /// The time the smaller sizes take on a real body (off the render thread): `LARP_TEST_VMDL=<file.vmdl>`.
    #[test]
    #[ignore = "needs LARP_TEST_VMDL"]
    fn the_smaller_sizes_of_a_real_body() {
        let path = std::env::var("LARP_TEST_VMDL").expect("LARP_TEST_VMDL");
        let mut m = Vmdl::parse(&std::fs::read(&path).unwrap()).unwrap();
        let before = m.atlas.as_ref().map_or(0, |a| a.texels.len());
        let began = std::time::Instant::now();
        m.add_smaller();
        let after = m.atlas.as_ref().map_or(0, |a| a.texels.len());
        println!("{path}: {:.0} ms, atlas {:.1} -> {:.1} MB", began.elapsed().as_secs_f64() * 1e3, before as f64 / 1e6, after as f64 / 1e6);
        assert!(after > before);
    }

    #[test]
    fn a_stretched_segment_puts_its_bind_end_on_the_current_end() {
        // A forearm of 0.25 m in the bind pose drawn on one of 0.3 m: its end joint lands on the current end.
        let mut bind = [[0f32; 3]; JOINTS.len()];
        let j = |n: &str| JOINTS.iter().position(|(x, _)| *x == n).unwrap();
        for (n, at) in [("SKEL_R_Thigh", [0.1, 0.0, 0.0]), ("SKEL_L_Thigh", [-0.1, 0.0, 0.0]), ("SKEL_R_UpperArm", [0.2, 0.0, 0.5]), ("SKEL_L_UpperArm", [-0.2, 0.0, 0.5]), ("SKEL_R_Forearm", [0.2, 0.0, 0.25]), ("SKEL_R_Hand", [0.2, 0.0, 0.0])] {
            bind[j(n)] = at;
        }
        let segs = [[j("SKEL_R_Forearm") as u8, j("SKEL_R_Hand") as u8, 1, 0]];
        let mut cur = bind;
        cur[j("SKEL_R_Hand")] = [0.2, 0.0, -0.05];
        let s = stretch(&bind, &cur, &segs, false);
        assert!((s[0] - 1.2).abs() < 1e-5, "0.3 / 0.25");
        let rows = bone_rows_stretched(&frames(&bind, &segs).unwrap(), &frames(&cur, &segs).unwrap(), &s);
        let p = [0.2f32, 0.0, 0.0, 1.0];
        let r = &rows[0];
        let out: Vec<f32> = (0..3).map(|k| (0..4).map(|c| r[k * 4 + c] * p[c]).sum()).collect();
        assert!((out[0] - 0.2).abs() < 1e-5 && out[1].abs() < 1e-5 && (out[2] + 0.05).abs() < 1e-5, "{out:?}");
        // The head is never stretched.
        let head = [[j("SKEL_Neck_1") as u8, j("SKEL_Head") as u8, 1, 0]];
        assert_eq!(stretch(&bind, &cur, &head, false), vec![1.0]);
        // Nor a segment of secondary 2, even between joints.
        let skull = [[j("SKEL_Head") as u8, j("SKEL_Head+Y") as u8, 2, j("SKEL_Head+Z") as u8]];
        let mut far = bind;
        far[j("SKEL_Head+Y")] = [0.0, 0.3, 0.0];
        assert_eq!(stretch(&bind, &far, &skull, true), vec![1.0]);
    }

    #[test]
    fn a_vmdl_is_read_and_checked() {
        let joints = standing();
        let m = Vmdl::parse(&tiny(&joints)).expect("parsed");
        assert_eq!(m.joints.len(), JOINTS.len());
        assert_eq!(m.indices, vec![0, 1, 2]);
        let mut bad = tiny(&joints);
        bad[24] ^= 1;
        assert!(Vmdl::parse(&bad).is_err(), "a wrong joint id is refused");
        assert!(Vmdl::parse(&tiny(&joints)[..40]).is_err(), "a short file is refused");
    }

    /// A `FIRE` block after the rest: eight bytes a vertex, its tiles on the atlas; and the frame where the shader reads it.
    #[test]
    fn the_flames_of_a_model_are_read_and_checked() {
        let joints = standing();
        let with = |fire: &[u8]| {
            let mut b = tiny(&joints);
            b.extend_from_slice(b"FIRE");
            b.extend_from_slice(&(fire.len() as u32).to_le_bytes());
            b.extend_from_slice(fire);
            b
        };
        assert_eq!(Vmdl::parse(&tiny(&joints)).unwrap().fire, None);
        let none = Vmdl::parse(&with(&[0; 3 * FIRE_BYTES])).expect("flames on no tile");
        assert_eq!(none.fire.as_deref(), Some(&[0u8; 3 * FIRE_BYTES][..]));
        assert_eq!(fire_of(&none), vec![0; 3 * FIRE_BYTES]);
        assert!(Vmdl::parse(&with(&[0; 2 * FIRE_BYTES])).is_err(), "one vertex short");
        let mut on = [0u8; 3 * FIRE_BYTES];
        on[4..8].copy_from_slice(&[1, 4, 8, 1]);
        assert!(Vmdl::parse(&with(&on)).is_err(), "a tile this model has no atlas for");
        // Without a block, zeros all the same (the second vertex buffer is always bound).
        assert_eq!(fire_of(&Vmdl::parse(&tiny(&joints)).unwrap()), vec![0; 3 * FIRE_BYTES]);
        let mut c = vec![0f32; HEAD + SEGMENT];
        with_frame(&mut c, 65536 + 33);
        assert_eq!(c[HEAD + 30], 33.0);
        let mut glow = vec![0f32; HEAD];
        with_frame(&mut glow, 5);
        assert!(glow.iter().all(|x| *x == 0.0), "nowhere to put it");
    }

    /// The player's prepared models, when `LARP_MOD_MODEL` (or a VISAGE GOJO look's variable: `_EYES`, `_REAL`,
    /// `_TSHIRT`) names them (outside the repository, nothing to run else).
    #[test]
    fn the_players_prepared_model_reads_when_named() {
        for (_, var) in larp_modmenu::features::GOJO_LOOKS {
            let Some(path) = std::env::var_os(var).filter(|p| !p.is_empty()) else { continue };
            let m = Vmdl::parse(&std::fs::read(&path).expect("readable")).unwrap_or_else(|e| panic!("{var}: {e}"));
            assert!(frames(&m.joints, &m.segments).is_some(), "{var}: its bind joints make frames");
            if let Some(a) = &m.atlas {
                assert_eq!(a.texels.len() as u32, a.tile * a.columns * a.high * a.rows * 4);
            }
        }
    }


    /// A hierarchical vs64 skeleton on `joints` (identity rest rotations: a bone's local axes are the world's, its
    /// rest translation the offset from its parent), the limbs chained, the rest under the pelvis.
    fn hierarchy(joints: &[V3]) -> larp_modmenu::skel::Skeleton {
        use larp_modmenu::skel::{Bone, Skeleton as Bones};
        let parent = |i: usize| -> Option<usize> {
            let n = JOINTS[i].0;
            if i == 0 {
                return None;
            }
            let p = match n {
                "SKEL_Spine3" => "SKEL_Pelvis", "SKEL_Neck_1" => "SKEL_Spine3", "SKEL_Head" | "SKEL_Head+Y" | "SKEL_Head+Z" => "SKEL_Neck_1",
                n if n.ends_with("UpperArm") => "SKEL_Spine3", n if n.ends_with("Thigh") => "SKEL_Pelvis",
                "SKEL_R_Forearm" => "SKEL_R_UpperArm", "SKEL_L_Forearm" => "SKEL_L_UpperArm",
                "SKEL_R_Hand" | "SKEL_R_Hand+X" | "SKEL_R_Hand+Y" => "SKEL_R_Forearm", "SKEL_L_Hand" | "SKEL_L_Hand+X" | "SKEL_L_Hand+Y" => "SKEL_L_Forearm",
                "SKEL_R_Calf" => "SKEL_R_Thigh", "SKEL_L_Calf" => "SKEL_L_Thigh", "SKEL_R_Foot" => "SKEL_R_Calf", "SKEL_L_Foot" => "SKEL_L_Calf",
                "SKEL_R_Toe0" => "SKEL_R_Foot", "SKEL_L_Toe0" => "SKEL_L_Foot",
                n if n.contains("_R_") => "SKEL_R_Hand",
                _ => "SKEL_L_Hand",
            };
            JOINTS.iter().position(|(x, _)| *x == p)
        };
        let bones = (0..JOINTS.len())
            .map(|i| Bone {
                name: JOINTS[i].0.to_owned(),
                parent: parent(i),
                role: String::new(),
                rest_rotation: [0.0, 0.0, 0.0, 1.0],
                rest_translation: match parent(i) { None => joints[i], Some(p) => sub(joints[i], joints[p]) },
            })
            .collect();
        Bones { name: "vs64".into(), bones }
    }

    fn axis_angle(axis: V3, degrees: f32) -> [f32; 4] {
        let a = norm(axis).unwrap();
        let (s, c) = (degrees.to_radians() / 2.0).sin_cos();
        [a[0] * s, a[1] * s, a[2] * s, c]
    }

    #[test]
    fn the_rotation_path_gives_the_position_path_on_a_pure_swing_and_sees_the_twist_it_cannot() {
        let joints = standing();
        let skel = hierarchy(&joints);
        let mut vmdl = Vmdl::parse(&tiny(&joints)).unwrap();
        // The right arm's segments: upper arm and forearm about the shoulders' line, the hand across its +Y marker.
        vmdl.segments = vec![[4, 5, 1, 0], [5, 6, 1, 0], [6, 20, 2, 21]];
        vmdl.skel = Some(skel.clone());
        let bind = frames(&joints, &vmdl.segments).unwrap();
        let rest = skel.rest();
        assert_eq!(rotation_rows(&vmdl, &rest, [0.0; 3]).unwrap().len(), 3);
        let identity = rotation_rows(&vmdl, &rest, [0.0; 3]).unwrap();
        for r in &identity {
            let want = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
            assert!(r.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-5), "{r:?}");
        }
        // A swing: the upper arm turned 40 degrees about the shoulders' line (x). The forearm and the hand follow
        // rigidly; the position path on the resulting joints gives the same rows (frames about the same line).
        let mut swing = rest.clone();
        swing.rotations[4] = axis_angle([1.0, 0.0, 0.0], 40.0);
        let moved = skel.joints(&swing).unwrap();
        let by_rotations = rotation_rows(&vmdl, &swing, [0.0; 3]).unwrap();
        let by_positions = bone_rows(&bind, &frames(&moved, &vmdl.segments).unwrap());
        for (seg, (a, b)) in by_rotations.iter().zip(&by_positions).enumerate() {
            let gap = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
            assert!(gap < 1e-4, "segment {seg}: rotations {a:?} positions {b:?}");
        }
        // A point on the hand (its marker's bind position) lands where the bones put it, by either path.
        let put = |r: &[f32; 12], p: V3| -> V3 { std::array::from_fn(|i| r[i * 4] * p[0] + r[i * 4 + 1] * p[1] + r[i * 4 + 2] * p[2] + r[i * 4 + 3]) };
        let hand_marker = put(&by_rotations[2], joints[21]);
        assert!((0..3).all(|c| (hand_marker[c] - moved[21][c]).abs() < 1e-4), "{hand_marker:?} vs {:?}", moved[21]);
        // The camera comes off the origins only.
        let shifted = rotation_rows(&vmdl, &swing, [1.0, 2.0, 3.0]).unwrap();
        assert!((shifted[0][3] - (by_rotations[0][3] - 1.0)).abs() < 1e-5 && (shifted[0][0] - by_rotations[0][0]).abs() < 1e-6);
        // A twist: the upper arm turned 90 degrees about itself. Its own joints stay (the hand, off the axis, swings
        // round, as it must), so the position path sees nothing on the upper arm's segment; the rotation path turns
        // its vertices about the bone.
        let mut twist = rest.clone();
        twist.rotations[4] = axis_angle(sub(joints[5], joints[4]), 90.0);
        let still = skel.joints(&twist).unwrap();
        assert!([4usize, 5].iter().all(|&j| (0..3).all(|c| (still[j][c] - joints[j][c]).abs() < 1e-5)), "the shoulder and the elbow stayed");
        let by_positions = bone_rows(&bind, &frames(&still, &vmdl.segments).unwrap());
        let by_rotations = rotation_rows(&vmdl, &twist, [0.0; 3]).unwrap();
        let side = norm(cross(norm(sub(joints[5], joints[4])).unwrap(), [0.0, 0.0, 1.0])).unwrap();
        let off_axis: V3 = std::array::from_fn(|c| joints[4][c] + side[c] * 0.05);
        let (p, r) = (put(&by_positions[0], off_axis), put(&by_rotations[0], off_axis));
        assert!((0..3).all(|c| (p[c] - off_axis[c]).abs() < 1e-4), "positions: unmoved");
        let d = sub(r, off_axis);
        assert!(dot(d, d).sqrt() > 0.06, "rotations: the vertex went round the bone, {r:?} from {off_axis:?}");
        // A model without a SKEL block has no rotation path.
        (vmdl.skel, vmdl.turning) = (None, None);
        assert!(rotation_rows(&vmdl, &twist, [0.0; 3]).is_none());
    }

    #[test]
    fn a_skel_block_after_the_atlas_is_read_checked_and_ignored_by_the_reader_that_stops_at_the_atlas() {
        use larp_modmenu::skel::{Bone, Skeleton as Bones};
        let joints = standing();
        let v1 = tiny(&joints);
        // The skeleton: every joint under the pelvis, identity rest rotations, so the rest translations are the
        // offsets from the pelvis.
        let bones: Vec<Bone> = (0..JOINTS.len())
            .map(|i| Bone {
                name: JOINTS[i].0.to_owned(),
                parent: (i > 0).then_some(0),
                role: String::new(),
                rest_rotation: [0.0, 0.0, 0.0, 1.0],
                rest_translation: if i == 0 { joints[0] } else { sub(joints[i], joints[0]) },
            })
            .collect();
        let sk = Bones { name: "vs64".into(), bones };
        let text = sk.to_text();
        let mut with = v1.clone();
        with.extend_from_slice(b"SKEL");
        with.extend_from_slice(&(text.len() as u32).to_le_bytes());
        with.extend_from_slice(text.as_bytes());
        let plain = Vmdl::parse(&v1).unwrap();
        let read = Vmdl::parse(&with).unwrap();
        assert!(plain.skel.is_none());
        assert_eq!(read.skel.as_ref().map(|s| s.bones.len()), Some(64));
        // Everything the old reader sees is the same: the block changes nothing before it.
        assert_eq!((&read.joints, &read.segments, &read.vertices, &read.indices, &read.atlas), (&plain.joints, &plain.segments, &plain.vertices, &plain.indices, &plain.atlas));
        // A block whose rest pose misses a joint by 5 mm is refused; bytes that are not a block are left alone.
        let mut moved = sk.clone();
        moved.bones[3].rest_translation[2] += 0.005;
        let off = moved.to_text();
        let mut bad = v1.clone();
        bad.extend_from_slice(b"SKEL");
        bad.extend_from_slice(&(off.len() as u32).to_le_bytes());
        bad.extend_from_slice(off.as_bytes());
        assert!(Vmdl::parse(&bad).err().unwrap().contains("mm from its bind position"), "{:?}", Vmdl::parse(&bad).err());
        let mut other = v1.clone();
        other.extend_from_slice(b"XXXXjunk");
        assert!(Vmdl::parse(&other).unwrap().skel.is_none());
    }

    /// `LARP_TEST_VMDL=<file.vmdl>` set: that file (one of the player's, outside the repository) is read and its
    /// `SKEL` block, when it has one, must be there; nothing when the variable is not set.
    #[test]
    fn the_players_vmdl_with_a_skel_block_is_read() {
        let Some(path) = std::env::var_os("LARP_TEST_VMDL") else { return };
        let b = std::fs::read(&path).expect("the file");
        let m = Vmdl::parse(&b).unwrap_or_else(|e| panic!("{}: {e}", path.to_string_lossy()));
        assert!(m.skel.is_some(), "no SKEL block in {}", path.to_string_lossy());
        eprintln!("{}: {} joints, skeleton {} of {} bones", path.to_string_lossy(), m.joints.len(), m.skel.as_ref().unwrap().name, m.skel.as_ref().unwrap().len());
    }

    #[test]
    fn a_version_2_vmdl_brings_its_coordinates_tiles_and_atlas() {
        let joints = standing();
        let mut b = Vec::new();
        b.extend_from_slice(b"VMDL");
        for v in [2u32, JOINTS.len() as u32, 1, 3, 3] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for (i, j) in joints.iter().enumerate() {
            b.extend_from_slice(&joint_id(i).to_le_bytes());
            for c in j {
                b.extend_from_slice(&c.to_le_bytes());
            }
        }
        b.extend_from_slice(&[0, 1, 0, 0]);
        for k in 0..3u8 {
            b.extend_from_slice(&[0u8; 28]);
            b.extend_from_slice(&[0, 0, 255, 0]);
            b.extend_from_slice(&0.25f32.to_le_bytes());
            b.extend_from_slice(&0.75f32.to_le_bytes());
            b.extend_from_slice(&[if k == 2 { 255 } else { 0 }, 0, 0, 0]);
        }
        for i in 0..3u32 {
            b.extend_from_slice(&i.to_le_bytes());
        }
        for v in [2u32, 1, 1] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&[7u8; 16]);
        let m = Vmdl::parse(&b).expect("parsed");
        assert_eq!(m.vertices.len(), 3 * VERTEX_BYTES);
        assert_eq!(&m.vertices[32..36], &0.25f32.to_le_bytes());
        assert_eq!(m.vertices[40], 0);
        assert_eq!(m.vertices[VERTEX_BYTES * 2 + 40], 255);
        assert_eq!(m.atlas.as_ref().map(|a| (a.tile, a.texels.len())), Some((2, 16)));
        // A tile past the atlas is refused; a version 1 file gets no tile.
        let mut bad = b.clone();
        let first_tile = 24 + JOINTS.len() * 16 + 4 + 40;
        bad[first_tile] = 3;
        assert!(Vmdl::parse(&bad).is_err());
        let v1 = Vmdl::parse(&tiny(&joints)).expect("version 1");
        assert!(v1.atlas.is_none() && v1.vertices.chunks(VERTEX_BYTES).all(|v| v[40] == 255));
    }

    #[test]
    fn the_same_pose_gives_identity_and_a_turned_moved_pose_moves_the_model_with_it() {
        let joints = standing();
        let segs = vec![[0u8, 1, 0, 0], [1, 2, 1, 0], [4, 5, 1, 0]];
        let bind = frames(&joints, &segs).unwrap();
        let rows = bone_rows(&bind, &bind);
        for r in &rows {
            let expect = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
            assert!(r.iter().zip(expect).all(|(a, b)| (a - b).abs() < 1e-5), "{r:?}");
        }
        // The whole skeleton turned a quarter turn to the left (facing -x) and moved 10 m along y.
        let turn = |p: V3| [-p[1], p[0] + 10.0, p[2]];
        let moved: Vec<V3> = joints.iter().map(|&p| turn(p)).collect();
        let cur = frames(&moved, &segs).unwrap();
        let rows = bone_rows(&bind, &cur);
        let point: V3 = [0.05, 0.1, 0.2];
        let r = &rows[0];
        let out = [
            r[0] * point[0] + r[1] * point[1] + r[2] * point[2] + r[3],
            r[4] * point[0] + r[5] * point[1] + r[6] * point[2] + r[7],
            r[8] * point[0] + r[9] * point[1] + r[10] * point[2] + r[11],
        ];
        let want = turn(point);
        assert!(out.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4), "{out:?} != {want:?}");
    }

    #[test]
    fn the_twist_rule_keeps_the_bind_pose_and_follows_a_turned_knee() {
        let joints = standing();
        // (This test skeleton's arms bend 39 degrees sideways at the elbow, not a pose a model is bound in: the legs.)
        let segs = vec![[10u8, 11, 0, 0], [11, 12, 0, 0]];
        // Straight legs: the old rule's frames, so a model's bind pose is unchanged.
        let (old, new) = (frames_twisted(&joints, &segs, false).unwrap(), frames_twisted(&joints, &segs, true).unwrap());
        for (a, b) in old.iter().zip(&new) {
            for k in 0..3 {
                assert!((0..3).all(|c| (a.0[k][c] - b.0[k][c]).abs() < 1e-4), "{a:?} {b:?}");
            }
        }
        // The right leg bent 70 degrees at the knee and the whole leg turned 40 degrees in about the vertical through
        // the hip (a roundhouse kick's thigh): the knee's hinge turns with it, the hips' line does not.
        let mut bent = joints.clone();
        let (hip, knee) = (bent[10], bent[11]);
        let thigh = len3(sub(knee, hip));
        let calf = len3(sub(bent[12], knee));
        let (a, k) = (20f32.to_radians(), 70f32.to_radians());
        // Thigh 20 deg forward of straight down, calf 70 deg further back: in the sagittal plane (y forward).
        let new_knee = [hip[0], hip[1] + thigh * a.sin(), hip[2] - thigh * a.cos()];
        let back = a - k;
        let new_foot = [hip[0], new_knee[1] + calf * back.sin(), new_knee[2] - calf * back.cos()];
        let turn = |p: V3, deg: f32| {
            let (s, c) = (deg.to_radians().sin(), deg.to_radians().cos());
            let d = sub(p, hip);
            [hip[0] + c * d[0] - s * d[1], hip[1] + s * d[0] + c * d[1], p[2]]
        };
        bent[11] = turn(new_knee, 40.0);
        bent[12] = turn(new_foot, 40.0);
        bent[13] = turn([new_foot[0], new_foot[1] + 0.15, new_foot[2]], 40.0);
        let hinge = [40f32.to_radians().cos(), 40f32.to_radians().sin(), 0.0];
        let angle = |y: V3| dot(y, hinge).clamp(-1.0, 1.0).acos().to_degrees();
        let old = frames_twisted(&bent, &segs, false).unwrap();
        let new = frames_twisted(&bent, &segs, true).unwrap();
        for s in 0..2 {
            assert!(angle(new[s].0[1]) < 1.0, "segment {s}: {} deg off the knee's hinge", angle(new[s].0[1]));
            assert!(angle(old[s].0[1]) > 20.0, "segment {s}: the old rule {} deg off", angle(old[s].0[1]));
        }
    }

    fn len3(a: V3) -> f32 {
        dot(a, a).sqrt()
    }

    #[test]
    fn a_head_turned_by_its_own_axes_turns_the_skull_and_not_the_neck() {
        let joints = standing();
        let j = |n: &str| JOINTS.iter().position(|(x, _)| *x == n).unwrap() as u8;
        let segs = vec![[j("SKEL_Neck_1"), j("SKEL_Head"), 1, 0], [j("SKEL_Head"), j("SKEL_Head+Y"), 2, j("SKEL_Head+Z")]];
        let bind = frames(&joints, &segs).unwrap();
        // The head looks 90 degrees to its left (from +y to -x): only its virtual joints move.
        let mut cur = joints.clone();
        let head = joints[j("SKEL_Head") as usize];
        cur[j("SKEL_Head+Y") as usize] = [head[0] - 0.1, head[1], head[2]];
        cur[j("SKEL_Head+Z") as usize] = [head[0], head[1] - 0.1, head[2]];
        let rows = bone_rows(&bind, &frames(&cur, &segs).unwrap());
        let apply = |r: &[f32; 12], p: V3| -> V3 { std::array::from_fn(|k| r[k * 4] * p[0] + r[k * 4 + 1] * p[1] + r[k * 4 + 2] * p[2] + r[k * 4 + 3]) };
        let nose = [head[0], head[1] + 0.1, head[2] + 0.05];
        let out = apply(&rows[1], nose);
        assert!((out[0] - (head[0] - 0.1)).abs() < 1e-4 && (out[1] - head[1]).abs() < 1e-4 && (out[2] - nose[2]).abs() < 1e-4, "{out:?}");
        let throat = [0.0, 0.03, 0.55];
        let still = apply(&rows[0], throat);
        assert!(still.iter().zip(throat).all(|(a, b)| (a - b).abs() < 1e-5), "the neck stays: {still:?}");
        // A file of 18 joints still reads (its joints padded), a segment pointing past them does not.
        let mut old = tiny(&joints[..18]);
        old[8..12].copy_from_slice(&18u32.to_le_bytes());
        assert_eq!(Vmdl::parse(&old).expect("18 joints").joints.len(), JOINTS.len());
        let at = 24 + 18 * 16;
        old[at..at + 4].copy_from_slice(&[0, 1, 2, 20]);
        assert!(Vmdl::parse(&old).is_err(), "joint 20 is not in an 18-joint file");
    }

    #[test]
    fn the_skinned_shaders_compile() {
        compile(s!("vs"), s!("vs_5_1")).expect("vertex shader");
        compile(s!("ps"), s!("ps_5_1")).expect("pixel shader");
    }

    #[test]
    fn a_models_fingers_keep_its_lengths_and_its_hand_and_take_the_skeletons_directions() {
        use larp_modmenu::scene::{HAND_CROSS, finger_joint, shape};
        let skeleton = standing();
        let close = |a: V3, b: V3| (0..3).all(|c| (a[c] - b[c]).abs() < 1e-4);
        // On its own bind pose a model's fingers are where they are.
        let same = model_fingers_if(true, &skeleton, &skeleton);
        assert!(same.iter().zip(&skeleton).all(|(a, b)| close(*a, *b)));
        // A model whose knuckles lie 1.5 cm further from the wrist and whose bones are 0.6 as long, on a skeleton
        // making the Domain's sign.
        let mut bind = skeleton.clone();
        for right in [true, false] {
            let hand = bind[if right { 6 } else { 9 }];
            for f in 0..5 {
                let j = |k: usize| finger_joint(right, f, k);
                let base = skeleton[j(0)];
                let d = norm(sub(base, hand)).unwrap();
                bind[j(0)] = std::array::from_fn(|c| base[c] + d[c] * 0.015);
                for k in 1..4 {
                    bind[j(k)] = std::array::from_fn(|c| bind[j(k - 1)][c] + (skeleton[j(k)][c] - skeleton[j(k - 1)][c]) * 0.6);
                }
            }
        }
        let mut posed: [V3; JOINTS.len()] = skeleton.clone().try_into().unwrap();
        shape(&mut posed, true, &HAND_CROSS, 1.0);
        let out = model_fingers_if(true, &bind, &posed);
        let length = |a: V3, b: V3| dot(sub(a, b), sub(a, b)).sqrt();
        for f in 0..5 {
            let j = |k: usize| finger_joint(true, f, k);
            // The hand has not turned: the base is the model's, relative to the hand.
            assert!(close(sub(out[j(0)], posed[6]), sub(bind[j(0)], bind[6])), "finger {f}'s base");
            for k in 1..4 {
                assert!((length(out[j(k)], out[j(k - 1)]) - length(bind[j(k)], bind[j(k - 1)])).abs() < 1e-4, "finger {f} bone {k}'s length");
                let (a, b) = (norm(sub(out[j(k)], out[j(k - 1)])).unwrap(), norm(sub(posed[j(k)], posed[j(k - 1)])).unwrap());
                assert!(dot(a, b) > 0.9999, "finger {f} bone {k}'s direction");
            }
        }
        // Off, or a joint not had: as the skeleton has them.
        assert_eq!(model_fingers_if(false, &bind, &posed), posed.to_vec());
        let mut missing = posed;
        missing[finger_joint(true, 2, 1)] = [f32::NAN; 3];
        let out = model_fingers_if(true, &bind, &missing);
        assert!((0..4).all(|k| out[finger_joint(true, 2, k)].iter().zip(missing[finger_joint(true, 2, k)]).all(|(a, b)| a == &b || a.is_nan() && b.is_nan())));
        assert!(!close(out[finger_joint(true, 1, 1)], missing[finger_joint(true, 1, 1)]), "the other fingers are rebuilt");
    }

    /// A body of 64 joints, arms out, for the rotation path's tests.
    fn body_joints() -> Vec<V3> {
        let mut j = vec![[0.0f32; 3]; JOINTS.len()];
        let mut set = |n: &str, p: V3| j[JOINTS.iter().position(|(x, _)| *x == n).unwrap()] = p;
        set("SKEL_Pelvis", [0.0, 0.0, 0.0]);
        set("SKEL_Spine3", [0.0, 0.0, 0.35]);
        set("SKEL_Neck_1", [0.0, 0.01, 0.55]);
        set("SKEL_Head", [0.0, 0.02, 0.63]);
        set("SKEL_Head+Y", [0.0, 0.02, 0.73]);
        set("SKEL_Head+Z", [0.0, 0.12, 0.63]);
        for (s, k) in [("R", 1.0f32), ("L", -1.0)] {
            set(&format!("SKEL_{s}_UpperArm"), [0.2 * k, 0.0, 0.5]);
            set(&format!("SKEL_{s}_Forearm"), [0.45 * k, -0.02, 0.45]);
            set(&format!("SKEL_{s}_Hand"), [0.7 * k, 0.0, 0.42]);
            set(&format!("SKEL_{s}_Hand+X"), [0.8 * k, 0.0, 0.41]);
            set(&format!("SKEL_{s}_Hand+Y"), [0.7 * k, 0.1, 0.42]);
            set(&format!("SKEL_{s}_Thigh"), [0.1 * k, 0.0, -0.05]);
            set(&format!("SKEL_{s}_Calf"), [0.12 * k, 0.02, -0.48]);
            set(&format!("SKEL_{s}_Foot"), [0.13 * k, -0.02, -0.88]);
            set(&format!("SKEL_{s}_Toe0"), [0.14 * k, 0.12, -0.96]);
            for f in 0..5 {
                for b in 0..4 {
                    let name = if b == 3 { format!("SKEL_{s}_Finger{f}_Tip") } else { format!("SKEL_{s}_Finger{f}{b}") };
                    let across = 0.04 - 0.02 * f as f32;
                    set(&name, [(0.78 + 0.03 * b as f32) * k, across + if f == 0 { 0.02 * b as f32 } else { 0.0 }, 0.41]);
                }
            }
        }
        j
    }

    /// The scene's entry for `pose` (the model's frame) at `place`, facing `front`, as the game adapter makes it:
    /// the joints set by `clips::place` and the rotations by `clips::turned`.
    fn in_game(skel: &larp_modmenu::skel::Skeleton, pose: &larp_modmenu::skel::Pose, place: V3, front: [f32; 2], title: [V3; JOINTS.len()], weight: f32) -> ([V3; JOINTS.len()], larp_modmenu::scene::Turned) {
        let joints = skel.joints(pose).unwrap();
        let world = skel.fk(pose);
        let moved = (1..JOINTS.len()).filter_map(|j| pose.translations[j].map(|t| (j as u8, t))).collect();
        let turns = larp_modmenu::clips::Turns { rotations: std::array::from_fn(|j| world[j].0), moved, nodes: None, bent: Vec::new(), face: Default::default() };
        let mut skeleton = title;
        skeleton[0] = place;
        let turned = larp_modmenu::clips::turned(&turns, front, [place[0], place[1], place[2] + joints[0][2]], weight);
        larp_modmenu::clips::place(&mut skeleton, &joints, front, weight);
        (skeleton, turned)
    }

    /// The most any of `rows` puts a bind point near its segment away from where `wanted` does, metres.
    fn rows_apart(model: &Vmdl, rows: &[[f32; 12]], wanted: &[[f32; 12]]) -> f32 {
        let put = |m: &[f32; 12], p: V3| -> V3 { std::array::from_fn(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3]) };
        let mut most = 0.0f32;
        for ((a, b), s) in rows.iter().zip(wanted).zip(&model.segments) {
            let o = model.joints[s[0] as usize];
            for d in [[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0], [0.0, 0.0, 0.1]] {
                let p = [o[0] + d[0], o[1] + d[1], o[2] + d[2]];
                let e = sub(put(a, p), put(b, p));
                most = most.max(dot(e, e).sqrt());
            }
        }
        most
    }

    /// A model of `joints` with a segment for each limb, hand and finger.
    fn jointed(joints: Vec<V3>) -> Vmdl {
        let at = |n: &str| JOINTS.iter().position(|(x, _)| *x == n).unwrap() as u8;
        let mut segments = vec![[0, 1, 0, 0], [1, 2, 1, 0], [2, 3, 1, 0], [3, 18, 2, 19]];
        for s in ["R", "L"] {
            let n = |p: &str| at(&format!("SKEL_{s}_{p}"));
            segments.extend([[n("UpperArm"), n("Forearm"), 1, 0], [n("Forearm"), n("Hand"), 1, 0], [n("Hand"), n("Hand+X"), 2, n("Hand+Y")]]);
            segments.extend([[n("Thigh"), n("Calf"), 0, 0], [n("Calf"), n("Foot"), 0, 0], [n("Foot"), n("Toe0"), 0, 0]]);
            segments.extend([[n("Finger10"), n("Finger11"), 3, n("Hand+X")], [n("Finger00"), n("Finger01"), 4, n("Hand+X")]]);
        }
        let turning = Turning::of(None, &joints, &segments);
        Vmdl { joints, segments, vertices: Vec::new(), indices: Vec::new(), atlas: None, skel: None, turning, own: None, fire: None }
    }

    fn heading_rows(rows: &[[f32; 12]], front: [f32; 2], place: V3) -> Vec<[f32; 12]> {
        // The preview's rows (body at the origin, facing y) turned to `front` (a level unit vector) and carried to `place`.
        let h = [[front[1], front[0], 0.0], [-front[0], front[1], 0.0], [0.0, 0.0, 1.0]];
        rows.iter()
            .map(|m| {
                let mut out = [0.0; 12];
                for r in 0..3 {
                    for c in 0..4 {
                        out[r * 4 + c] = (0..3).map(|k| h[r][k] * m[k * 4 + c]).sum::<f32>() + if c == 3 { place[r] } else { 0.0 };
                    }
                }
                out
            })
            .collect()
    }

    #[test]
    fn the_game_draws_a_clip_as_the_preview_does() {
        use larp_modmenu::skel::about;
        let m = jointed(body_joints());
        let t = m.turning.as_ref().expect("a body with its marks is turned");
        let mut pose = t.skel.rest();
        // A twist the positions cannot tell, a swing, a moved chest, a dipped and travelled root.
        let n = |s: &str| t.skel.index(s).unwrap();
        t.skel.turn(&mut pose, n("SKEL_R_Forearm"), about([1.0, 0.0, 0.0], 1.1));
        t.skel.turn(&mut pose, n("SKEL_L_UpperArm"), about([0.0, 1.0, 0.0], 0.8));
        t.skel.turn(&mut pose, n("SKEL_Spine3"), about([0.0, 0.0, 1.0], 0.5));
        pose.translations[0] = Some([0.3, 0.9, -0.2]);
        let chest = t.skel.bones[1].rest_translation;
        pose.translations[1] = Some([chest[0] + 0.03, chest[1], chest[2]]);
        let bind = frames(&m.joints, &m.segments).unwrap();
        let angle = 0.7f32;
        let front = [-angle.sin(), angle.cos()];
        let (place, camera) = ([120.0, -45.0, 8.0], [118.0, -48.0, 9.0]);
        let title: [V3; JOINTS.len()] = std::array::from_fn(|j| [place[0] + m.joints[j][0], place[1] + m.joints[j][1], place[2] + m.joints[j][2]]);
        let (joints, turned) = in_game(&t.skel, &pose, place, front, title, 1.0);
        let posed = Posed { joints: &joints, turned: Some(&turned), camera };
        let got = actor_rows(&m, &bind, posed, posed).expect("drawn");
        // The preview's, its travel over the ground (0.3, 0.9) left out as in the game.
        let mut there = pose.clone();
        there.translations[0] = Some([0.0, 0.0, -0.2]);
        let wanted = heading_rows(&rotation_rows(&m, &there, [0.0; 3]).unwrap(), front, sub(place, camera));
        assert!(rows_apart(&m, &got.rows, &wanted) < 1e-3, "{} m", rows_apart(&m, &got.rows, &wanted));
        assert!(rows_apart(&m, &got.prev_rows, &wanted) < 1e-3);
        assert!(got.fit.iter().all(|k| (k - 1.0).abs() < 1e-4));
        // The positions alone miss the twist: the same scene without the rotations is off.
        let alone = Posed { turned: None, ..posed };
        let old = actor_rows(&m, &bind, alone, alone).unwrap();
        assert!(rows_apart(&m, &old.rows, &wanted) > 0.05);

        // No rotations: the position path, unchanged to the last bit.
        let own: Vec<V3> = model_fingers(&m.joints, &joints).into_iter().map(|j| sub(j, camera)).collect();
        assert_eq!(old.rows, bone_rows(&bind, &frames(&own, &m.segments).unwrap()));
        assert_eq!(old.fit, stretch(&m.joints, &joints, &m.segments, true));

        // Coming in: from the position path at no weight to the rotations at full, with no jump between two steps.
        let mut last: Option<Vec<[f32; 12]>> = None;
        for k in 0..=100 {
            let w = k as f32 / 100.0;
            let (joints, turned) = in_game(&t.skel, &pose, place, front, title, w);
            let p = Posed { joints: &joints, turned: Some(&turned), camera };
            let rows = actor_rows(&m, &bind, p, p).unwrap().rows;
            if k == 0 {
                assert_eq!(rows, actor_rows(&m, &bind, Posed { turned: None, ..p }, p).unwrap().rows);
            }
            if let Some(l) = &last {
                let step = rows_apart(&m, &rows, l);
                assert!(step < 0.05, "a jump of {step} m at weight {w}");
            }
            last = Some(rows);
        }

        // Something lost: the positions stand in.
        let mut bad = turned.clone();
        bad.rotations[4] = [f32::NAN; 4];
        let p = Posed { turned: Some(&bad), ..posed };
        assert_eq!(actor_rows(&m, &bind, p, p).unwrap().rows, old.rows);
        // A model without its marks is not turned.
        let mut flat = body_joints();
        for j in flat.iter_mut().skip(18) {
            *j = [0.0; 3];
        }
        assert!(Turning::of(None, &flat, &m.segments).is_none());
    }

    /// The real models: the skeleton derived from the bind joints is the one the tools wrote in the file's `SKEL` block,
    /// and each clip of `LARP_TEST_CLIPS` is drawn in the game as in the preview. `LARP_TEST_MODELS`: `.vmdl` with
    /// the block, separated by `;`.
    #[test]
    fn the_real_models_and_clips_draw_in_the_game_as_in_the_preview() {
        let (Some(models), Some(clips)) = (std::env::var_os("LARP_TEST_MODELS"), std::env::var_os("LARP_TEST_CLIPS")) else { return };
        let mut clips: Vec<_> = std::fs::read_dir(clips).unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".vs64.vanm")).collect();
        clips.sort();
        for path in models.to_string_lossy().split(';') {
            let m = Vmdl::parse(&std::fs::read(path).unwrap()).unwrap();
            let block = m.skel.as_ref().expect("a SKEL block");
            let own = larp_modmenu::skel::Skeleton::vs64(&m.joints).expect("derived");
            let (a, b) = (block.fk(&block.rest()), own.fk(&own.rest()));
            let off = a.iter().zip(&b).map(|(x, y)| larp_modmenu::skel::angle(x.0, y.0)).fold(0.0f32, f32::max);
            assert!(off < 0.1, "{path}: derived {off} degrees off the block");
            let bind = frames(&m.joints, &m.segments).unwrap();
            let (mut most, mut count) = (0.0f32, 0);
            for c in &clips {
                let clip = larp_modmenu::clips::Clip::parse(&std::fs::read(c).unwrap()).unwrap();
                for k in 0..clip.frames.len() * 2 {
                    let Some(pose) = clip.pose_at(k as f32 * 500.0 / clip.rate) else { break };
                    let front = [-(0.3f32.sin()), 0.3f32.cos()];
                    let (place, camera) = ([20.0, -45.0, 8.0], [18.0, -48.0, 9.0]);
                    let (joints, turned) = in_game(&clip.rotations.as_ref().unwrap().skeleton, &pose, place, front, [[0.0; 3]; JOINTS.len()], 1.0);
                    let p = Posed { joints: &joints, turned: Some(&turned), camera };
                    let got = actor_rows(&m, &bind, p, p).unwrap();
                    let mut there = pose.clone();
                    there.translations[0] = there.translations[0].map(|t| [0.0, 0.0, t[2]]);
                    let wanted = heading_rows(&rotation_rows(&m, &there, [0.0; 3]).unwrap(), front, sub(place, camera));
                    most = most.max(rows_apart(&m, &got.rows, &wanted));
                    count += 1;
                }
            }
            eprintln!("{path}: {count} poses of {} clips, at most {:.4} mm from the preview; derived skeleton {off:.4} degrees off the block", clips.len(), most * 1000.0);
            assert!(most < 1e-3, "{path}: {most} m");
        }
    }

    /// The worst of `rows` on a body with nodes of its own: how far from each other a node and the one that carries it put
    /// the place where they meet (metres), and how far a row is from a turn (a stretch, a shear).
    fn held_together(own: &Own, rows: &[[f32; 12]]) -> (f32, f32) {
        let put = |m: &[f32; 12], p: V3| -> V3 { std::array::from_fn(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3]) };
        let (mut apart, mut bent) = (0.0f32, 0.0f32);
        for (i, row) in rows.iter().enumerate() {
            let x: [V3; 3] = std::array::from_fn(|c| [row[c], row[4 + c], row[8 + c]]);
            for a in 0..3 {
                for b in 0..3 {
                    bent = bent.max((dot(x[a], x[b]) - if a == b { 1.0 } else { 0.0 }).abs());
                }
            }
            if let Some(p) = own.nodes.bones[i].parent {
                let d = sub(put(row, own.rest[i].1), put(&rows[p], own.rest[i].1));
                apart = apart.max(dot(d, d).sqrt());
            }
        }
        (apart, bent)
    }

    /// The player, 12/12: "je ne veux plus qu'un modele BT3 puisse etre deforme par une pose GTA incompatible". The real
    /// bodies over raw poses made for other bones (and for bones a fifth longer or shorter), at every step of a fade
    /// to a movement of their own, with a clip that has no turns for their nodes, and with their file not read yet: never a
    /// bone longer or shorter, never a wrist off its forearm, the pose's own source told.
    /// `LARP_TEST_BT3`: the characters' folder with `models` and `anims`.
    #[test]
    fn a_bt3_body_is_never_bent_by_a_pose_made_for_other_bones() {
        use larp_modmenu::nodes::{Nodes, Source};
        let Some(dir) = std::env::var_os("LARP_TEST_BT3").map(std::path::PathBuf::from) else { return };
        let others: Vec<_> = ["gk_dz_goku_idle", "gk_dz_goku_walk", "gk_dz_goku_run", "gk_dz_goku_sprint", "gk_dz_goku_jump", "gk_dz_goku_fall", "gk_dz_goku_land", "gk_dz_ko_back"]
            .iter()
            .filter_map(|n| larp_modmenu::clips::Clip::parse(&std::fs::read(dir.join("anims").join(format!("{n}.vanm"))).ok()?).ok())
            .collect();
        assert!(others.len() >= 6, "{} clips made for other bones", others.len());
        for (form, style) in [("goku", "base"), ("goku-ssj", "ssj"), ("goku-ssj2", "ssj2"), ("goku-ssj3", "ssj3"), ("goku-ssj4", "ssj4")] {
            let path = dir.join("models").join(form);
            let m = Vmdl::parse(&std::fs::read(path.with_extension("vmdl")).unwrap()).unwrap();
            let nodes = Nodes::parse(&std::fs::read(path.with_extension("vtrn")).unwrap()).unwrap();
            let own = m.own.as_ref().expect("nodes of its own");
            let bind = frames(&m.joints, &m.segments).unwrap();
            let (place, camera) = ([20.0, -45.0, 8.0], [18.0, -48.0, 9.0]);
            let (mut apart, mut bent, mut sunk, mut count) = (0.0f32, 0.0f32, 0.0f32, 0);
            let (mut jump, mut elbow, mut wrist) = (0.0f32, 0.0f32, 0.0f32);
            for clip in &others {
                for size in [0.8f32, 1.0, 1.2] {
                    for k in (0..clip.frames.len()).step_by(3) {
                        let pose = clip.frames[k];
                        let title: [V3; JOINTS.len()] = std::array::from_fn(|j| std::array::from_fn(|c| place[c] + (pose[j][c] - if c < 2 { pose[0][c] } else { 0.0 }) * size));
                        let raw = actor_rows(&m, &bind, Posed { joints: &title, turned: None, camera }, Posed { joints: &title, turned: None, camera }).expect("drawn");
                        assert_eq!(raw.source, Some(Source::Title));
                        let mut last: Option<Vec<[f32; 12]>> = None;
                        for step in 0..=40 {
                            let w = step as f32 / 40.0;
                            // A movement of its own, as `clips::drawn` gives it; then the same with its file not read yet.
                            for (read, name) in [(true, format!("gk_{style}_hover")), (false, String::new())] {
                                let t = larp_modmenu::skel::Skeleton::vs64(&m.joints).unwrap();
                                let world = t.fk(&t.rest());
                                let its = read.then(|| nodes.pose(&name, 200.0).map(|p| (own.nodes.fk(&p).iter().map(|b| b.0).collect::<Vec<_>>(), 1.0))).flatten();
                                assert_eq!(its.is_some(), read, "{name}");
                                let turns = larp_modmenu::clips::Turns { rotations: std::array::from_fn(|j| world[j].0), moved: Vec::new(), bent: Vec::new(), nodes: its, face: Default::default() };
                                let mut joints = title;
                                let mut turned = larp_modmenu::clips::turned(&turns, [0.0, 1.0], place, w);
                                turned.over = Some(Box::new(title));
                                let rest: [V3; JOINTS.len()] = std::array::from_fn(|j| world[j].1);
                                larp_modmenu::clips::place(&mut joints, &rest, [0.0, 1.0], w);
                                let p = Posed { joints: &joints, turned: Some(&turned), camera };
                                let got = actor_rows(&m, &bind, p, p).expect("drawn");
                                assert!(got.fit.iter().all(|k| *k == 1.0), "a bone fitted to another's length");
                                let drawn: Vec<[f32; 4]> = got.rows.iter().map(|r| larp_modmenu::skel::from_axes([r[0], r[4], r[8]], [r[1], r[5], r[9]])).collect();
                                let t = twists(own, &drawn);
                                (elbow, wrist) = (elbow.max(t[1]), wrist.max(t[2]));
                                for rows in [&got.rows, &got.prev_rows] {
                                    let (a, b) = held_together(own, rows);
                                    (apart, bent) = (apart.max(a), bent.max(b));
                                }
                                assert_eq!(got.source, Some(Source::of(w, read.then_some(1.0))));
                                if read {
                                    if let Some(l) = &last {
                                        jump = jump.max(rows_apart(&m, &got.rows, l));
                                    }
                                    last = Some(got.rows);
                                }
                                count += 1;
                            }
                        }
                        // Its soles where the pose's are (its own ankles over the ground), never under it.
                        let low = own.feet.iter().map(|f| { let (r, p) = (&raw.rows[*f], own.rest[*f].1); r[8] * p[0] + r[9] * p[1] + r[10] * p[2] + r[11] + camera[2] }).fold(f32::MAX, f32::min) - own.soles;
                        sunk = sunk.max((low - (title[12][2].min(title[16][2]) - 0.094)).abs());
                    }
                }
            }
            eprintln!("{form}: {count} poses, joints {:.4} mm apart at most, rows {bent:.6} off a turn, soles {:.3} mm off, a fortieth of a fade moves {:.1} cm at most, ankles {:.3} m over the soles; twisted {elbow:.0} degrees at the elbow at most, {wrist:.0} at the wrist", apart * 1e3, sunk * 1e3, jump * 100.0, own.soles);
            assert!(apart < 1e-4 && bent < 1e-4 && sunk < 1e-3);
            // The most their own movements have is 85 and 99 (`twist_report`).
            assert!(elbow < 85.0 && wrist < 95.0, "an arm wrapped like a sweet");
        }
    }

    /// How far each joint of an arm or a leg is twisted, degrees: shoulder, elbow, wrist, hip, knee, ankle (the larger of
    /// both sides): the turn of a node against the one that carries it, about its own length. A model's skin is drawn by
    /// two nodes at a joint: past a right angle it closes like a wrapped sweet, whatever the bones' lengths.
    fn twists(own: &Own, turns: &[[f32; 4]]) -> [f32; 6] {
        use larp_modmenu::skel::{conj, mul};
        let mut out = [0.0f32; 6];
        for [a, b, c, d, e, f] in [own.limbs[0], own.limbs[1]].map(|l| l) {
            for (k, n) in [a, b, c, d, e, f].into_iter().enumerate() {
                let p = own.nodes.bones[n].parent.unwrap();
                let rel = mul(conj(turns[p]), turns[n]);
                let child = own.nodes.bones.iter().position(|x| x.parent == Some(n));
                let Some(axis) = child.and_then(|c| norm(own.nodes.bones[c].rest_translation)) else { continue };
                let t = 2.0 * dot([rel[0], rel[1], rel[2]], axis).atan2(rel[3]).to_degrees();
                let t = (t + 540.0).rem_euclid(360.0) - 180.0;
                out[k] = out[k].max(t.abs());
            }
        }
        out
    }

    #[test]
    fn twist_report() {
        use larp_modmenu::nodes::Nodes;
        let Some(dir) = std::env::var_os("LARP_TEST_BT3").map(std::path::PathBuf::from) else { return };
        for form in ["goku", "goku-ssj4"] {
            let path = dir.join("models").join(form);
            let m = Vmdl::parse(&std::fs::read(path.with_extension("vmdl")).unwrap()).unwrap();
            let nodes = Nodes::parse(&std::fs::read(path.with_extension("vtrn")).unwrap()).unwrap();
            let own = m.own.as_ref().unwrap();
            let bind = frames(&m.joints, &m.segments).unwrap();
            let show = |what: &str, mut all: Vec<[f32; 6]>| {
                let mut line = String::new();
                for k in 0..6 {
                    all.sort_by(|a, b| a[k].total_cmp(&b[k]));
                    line += &format!("  {} {:.0}/{:.0}/{:.0}", ["shoulder", "elbow", "wrist", "hip", "knee", "ankle"][k], all[all.len() / 2][k], all[all.len() * 95 / 100][k], all[all.len() - 1][k]);
                }
                eprintln!("{form} {what} (half/95 %/most):{line}");
            };
            let mut native = Vec::new();
            for name in std::fs::read_dir(dir.join("anims")).unwrap().flatten().filter_map(|e| Some(e.path().file_stem()?.to_str()?.to_owned())).filter(|n| nodes.has(n)) {
                for k in 0..6 {
                    let p = nodes.pose(&name, k as f32 * 150.0).unwrap();
                    native.push(twists(own, &own.nodes.fk(&p).iter().map(|b| b.0).collect::<Vec<_>>()));
                }
            }
            show("native", native);
            // Its own movements told by the ways of their bones alone, made whole again.
            let mut off = [Vec::new(), Vec::new(), Vec::new()];
            for name in std::fs::read_dir(dir.join("anims")).unwrap().flatten().filter_map(|e| Some(e.path().file_stem()?.to_str()?.to_owned())).filter(|n| nodes.has(n)) {
                for k in 0..6 {
                    let was: Vec<_> = own.nodes.fk(&nodes.pose(&name, k as f32 * 150.0).unwrap()).iter().map(|b| b.0).collect();
                    let mut now = was.clone();
                    own.untwist(&mut now);
                    for l in &own.limbs {
                        off[0].push(larp_modmenu::skel::angle(was[l[0]], now[l[0]]));
                        off[1].push(larp_modmenu::skel::angle(was[l[1]], now[l[1]]));
                    }
                    off[2].push(twists(own, &now)[1].max(twists(own, &now)[2]));
                }
            }
            for (o, n) in off.iter_mut().zip(["upper arm off", "forearm off", "twist after"]) {
                o.sort_by(f32::total_cmp);
                eprintln!("{form} {n}: {:.0} half, {:.0} for 90 %, {:.0} for 99 %", o[o.len() / 2], o[o.len() * 9 / 10], o[o.len() * 99 / 100]);
            }
            for n in ["idle", "walk", "run", "sprint", "jump", "fall"] {
                let clip = larp_modmenu::clips::Clip::parse(&std::fs::read(dir.join("anims").join(format!("gk_dz_goku_{n}.vanm"))).unwrap()).unwrap();
                let mut raw = Vec::new();
                for s in &clip.frames {
                    let pose = std::array::from_fn(|j| sub(s[j], s[0]));
                    let cur = frames(&model_fingers(&m.joints, &pose), &m.segments).unwrap();
                    raw.push(twists(own, &own.follows(&bone_rows(&bind, &cur), &pose).unwrap().0));
                }
                show(n, raw);
            }
        }
    }
}
