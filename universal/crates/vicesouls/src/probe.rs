//! Step U1: what vicesouls can read from any larp-family emulator through VISE, logged once a second; and every tick,
//! the scene step U2 draws (`crate::scene`).

use crate::log::line;
use crate::natives::{call, hash, loaded, pack, vector};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Bones read (GTA VI names and ids, as `larp_modmenu::scene::JOINTS`).
const BONES: [(&str, u32); 3] = [("SKEL_Head", 0x34C5_3E77), ("SKEL_R_Hand", 0xB35A_BA83), ("SKEL_Pelvis", 0x8133_DE19)];

/// DLLs the renderer (step U2) would hook: the graphics API and the upscalers' runtimes.
const DLLS: [&str; 9] = [
    "d3d12.dll",
    "dxgi.dll",
    "D3D12Core.dll",
    "sl.interposer.dll",
    "nvngx_dlss.dll",
    "_nvngx.dll",
    "amd_fidelityfx_dx12.dll",
    "amd_fidelityfx_loader_dx12.dll",
    "amd_fidelityfx_upscaler_dx12.dll",
];

struct State {
    last: Option<Instant>,
    ticks: u32,
    busy: Duration,
    dlls_logged: u32,
}

static STATE: Mutex<State> = Mutex::new(State { last: None, ticks: 0, busy: Duration::ZERO, dlls_logged: 0 });

pub fn at_init() {
    line(&format!("process: {}", crate::natives::exe_path().map_or("?".into(), |p| p.display().to_string())));
    log_dlls();
}

fn log_dlls() {
    let found: Vec<String> = DLLS.iter().map(|d| format!("{d}={}", loaded(d).map_or("-".into(), |p| p.display().to_string()))).collect();
    line(&format!("dlls: {}", found.join("  ")));
}

pub fn tick(_dt: f64) {
    let started = Instant::now();
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.ticks += 1;
    let due = s.last.is_none_or(|l| l.elapsed() >= Duration::from_secs(1));
    if due {
        let window = s.last.map_or(0.0, |l| l.elapsed().as_secs_f64());
        let rate = if window > 0.0 { f64::from(s.ticks) / window } else { 0.0 };
        let cost = if s.ticks > 0 { s.busy.as_secs_f64() * 1e6 / f64::from(s.ticks) } else { 0.0 };
        line(&format!("tick: {rate:.1}/s, {cost:.1} us each, thread {}", crate::natives::thread_id()));
        sample();
        line(&crate::ngx::status());
        line(&crate::fsr::status());
        line(&crate::present::status());
        line(&crate::pad::status());
        // The upscalers load when the game first renders: listed again for the first minute.
        if s.dlls_logged < 60 {
            s.dlls_logged += 1;
            if s.dlls_logged % 10 == 0 {
                log_dlls();
            }
        }
        s.last = Some(Instant::now());
        s.ticks = 0;
        s.busy = Duration::ZERO;
    }
    drop(s);
    publish();
    STATE.lock().unwrap_or_else(|e| e.into_inner()).busy += started.elapsed();
}

/// Step U2's scene, every tick: the rendered camera and a box 0.6 m above the player's head.
fn publish() {
    let f = |r: [u64; 4]| f32::from_bits(r[0] as u32);
    let (Ok(camera), Ok(rotation), Ok(fov)) = (
        call(hash::GET_FINAL_RENDERED_CAM_COORD, &[]).map(vector),
        call(hash::GET_FINAL_RENDERED_CAM_ROT, &[2]).map(vector),
        call(hash::GET_FINAL_RENDERED_CAM_FOV, &[]).map(f),
    ) else {
        return;
    };
    let near = call(hash::GET_FINAL_RENDERED_CAM_NEAR_CLIP, &[]).map(f).unwrap_or(0.15);
    let far = call(hash::GET_FINAL_RENDERED_CAM_FAR_CLIP, &[]).map(f).unwrap_or(10000.0);
    let mut boxes = Vec::new();
    if let Ok(r) = call(hash::PLAYER_PED_ID, &[]) {
        if let Ok(head) = call(hash::GET_PED_BONE_COORDS, &[r[0], r[1], u64::from(BONES[0].1), pack(0.0, 0.0), 0]).map(vector) {
            if head.iter().all(|v| v.is_finite()) && head != [0.0; 3] {
                boxes.push(crate::scene::Box3 { centre: [head[0], head[1], head[2] + 0.6], half: 0.15, colour: [1.0, 0.45, 0.1] });
            }
        }
    }
    crate::scene::publish(crate::scene::Scene { camera, rotation, fov, near, far, boxes });
}

fn sample() {
    let timer = call(hash::GET_GAME_TIMER, &[]).map(|r| r[0] as u32);
    let ped = match call(hash::PLAYER_PED_ID, &[]) {
        Ok(r) => (r[0], r[1]),
        Err(e) => {
            line(&format!("PLAYER_PED_ID refused: status {e} (natives not ready yet?)"));
            return;
        }
    };
    let at = call(hash::GET_ENTITY_COORDS, &[ped.0, ped.1, 1]).map(vector);
    let bones: Vec<String> = BONES
        .iter()
        .map(|(n, id)| match call(hash::GET_PED_BONE_COORDS, &[ped.0, ped.1, u64::from(*id), pack(0.0, 0.0), 0]) {
            Ok(r) => format!("{n}={:?}", vector(r).map(|v| (v * 100.0).round() / 100.0)),
            Err(e) => format!("{n}=refused({e})"),
        })
        .collect();
    let cam = call(hash::GET_FINAL_RENDERED_CAM_COORD, &[]).map(vector);
    let rot = call(hash::GET_FINAL_RENDERED_CAM_ROT, &[2]).map(vector);
    let f = |r: [u64; 4]| f32::from_bits(r[0] as u32);
    let fov = call(hash::GET_FINAL_RENDERED_CAM_FOV, &[]).map(f);
    let near = call(hash::GET_FINAL_RENDERED_CAM_NEAR_CLIP, &[]).map(f);
    let far = call(hash::GET_FINAL_RENDERED_CAM_FAR_CLIP, &[]).map(f);
    line(&format!(
        "game timer {timer:?}; ped {:#x}:{:#x} at {at:?}; {}; camera {cam:?} rot {rot:?} fov {fov:?} near {near:?} far {far:?}",
        ped.0,
        ped.1,
        bones.join(" ")
    ));
}
