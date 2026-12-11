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
/// Most segments a model has (04/12: 16 for the body, head and hands, 30 for the fingers' bones).
pub(crate) const MAX_SEGMENTS: usize = 48;
/// One guard's bone constants: up to [`MAX_SEGMENTS`] segments of three float4 rows, 256-byte aligned for a root CBV.
const BONES_BYTES: usize = MAX_SEGMENTS * 48;
const BONES_STRIDE: usize = BONES_BYTES.next_multiple_of(256);
/// A vertex in memory: position, normal, colour, segments and weights, texture coordinates, atlas tile (+3 bytes).
pub(crate) const VERTEX_BYTES: usize = 44;
/// A vertex in a version 1 file: the same without texture coordinates and tile.
const VERTEX_BYTES_V1: usize = 32;

/// A prepared model, read from a .vmdl.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Vmdl {
    /// Bind positions of the joints, in [`JOINTS`]' order.
    pub joints: Vec<[f32; 3]>,
    /// Each segment: start joint, end joint, secondary (0: the hips' line, 1: the shoulders', 2: from the start joint
    /// to the joint in the fourth byte), and that joint (0 otherwise).
    pub segments: Vec<[u8; 4]>,
    /// Vertices, [`VERTEX_BYTES`] each: position, normal, colour (RGBA8), segments and weights (four bytes), texture
    /// coordinates (two f32), atlas tile (255: none) and three bytes of padding.
    pub vertices: Vec<u8>,
    pub indices: Vec<u32>,
    /// The colour textures (version 2): tile size, columns, rows, RGBA8 texels row by row.
    pub atlas: Option<Atlas>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Atlas {
    pub tile: u32,
    pub columns: u32,
    pub rows: u32,
    pub texels: Vec<u8>,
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
        at += vertices * stride;
        let idx: Vec<u32> = b.get(at..at + indices * 4).ok_or("short file")?.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        if idx.iter().any(|&i| i as usize >= vertices) {
            return Err("an index past the vertices".into());
        }
        at += indices * 4;
        let atlas = if version == 2 {
            let (tile, columns, rows) = (u32_at(at)?, u32_at(at + 4)?, u32_at(at + 8)?);
            if !(1..=4096).contains(&tile) || !(1..=16).contains(&columns) || !(1..=16).contains(&rows) {
                return Err(format!("unexpected atlas: tiles of {tile}, {columns} x {rows}"));
            }
            let bytes = (tile * columns * tile * rows * 4) as usize;
            let texels = b.get(at + 12..at + 12 + bytes).ok_or("short atlas")?.to_vec();
            let tiles = columns * rows;
            if verts.chunks(VERTEX_BYTES).any(|v| v[40] != 255 && u32::from(v[40]) >= tiles) {
                return Err("a vertex on a missing atlas tile".into());
            }
            Some(Atlas { tile, columns, rows, texels })
        } else {
            None
        };
        Ok(Vmdl { joints: bind, segments: segs, vertices: verts, indices: idx, atlas })
    }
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

const SOURCE: &str = r#"
#define RS "RootFlags(ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT), CBV(b0), RootConstants(num32BitConstants=16, b1)"
cbuffer Bones : register(b0) { float4 bones[144]; };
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
        let path = larp_modmenu::features::gojo_look_path(look).or_else(|| std::env::var_os("LARP_MOD_MODEL")).ok_or("LARP_MOD_MODEL not set")?;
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
                list.DrawIndexedInstanced(self.model.indices.len() as u32, 1, 0, 0, 0);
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

    /// The player's prepared models, when `LARP_MOD_MODEL` (or a VISAGE GOJO look's variable: `_EYES`, `_REAL`,
    /// `_TSHIRT`) names them (outside the repository, nothing to run else).
    #[test]
    fn the_players_prepared_model_reads_when_named() {
        for (_, var) in larp_modmenu::features::GOJO_LOOKS {
            let Some(path) = std::env::var_os(var).filter(|p| !p.is_empty()) else { continue };
            let m = Vmdl::parse(&std::fs::read(&path).expect("readable")).unwrap_or_else(|e| panic!("{var}: {e}"));
            assert!(frames(&m.joints, &m.segments).is_some(), "{var}: its bind joints make frames");
            if let Some(a) = &m.atlas {
                assert_eq!(a.texels.len() as u32, a.tile * a.columns * a.tile * a.rows * 4);
            }
        }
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
}
