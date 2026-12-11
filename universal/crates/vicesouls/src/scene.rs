//! What the renderer draws, read on the game's script thread (the tick) and handed to the render thread.

use std::sync::Mutex;

#[derive(Clone, Copy, Debug)]
pub struct Box3 {
    /// World position, metres.
    pub centre: [f32; 3],
    /// Half the side, metres.
    pub half: f32,
    /// Linear RGB before the picture's exposure.
    pub colour: [f32; 3],
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// GET_FINAL_RENDERED_CAM_COORD.
    pub camera: [f32; 3],
    /// GET_FINAL_RENDERED_CAM_ROT (order 2): pitch, roll, yaw, in radians in this game (larp_modmenu::scene::Scene).
    pub rotation: [f32; 3],
    /// GET_FINAL_RENDERED_CAM_FOV, vertical, degrees.
    pub fov: f32,
    /// GET_FINAL_RENDERED_CAM_NEAR_CLIP and FAR_CLIP, metres.
    pub near: f32,
    pub far: f32,
    pub boxes: Vec<Box3>,
}

static LATEST: Mutex<Option<Scene>> = Mutex::new(None);

pub fn publish(scene: Scene) {
    *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(scene);
}

/// The newest scene, if the tick has published one and the lock is free (the render thread never waits).
pub fn latest() -> Option<Scene> {
    LATEST.try_lock().ok().and_then(|s| s.clone())
}

/// The matrix taking a point relative to the camera (world axes, metres) to clip space, rows first, for a picture of
/// `aspect`, with the game's reversed depth: 1 at the near plane, 0 at the far one (larp_modmenu::scene's
/// `clip_matrix_range`, the same projection Vodka's in-scene renderer tests against the game's depth with).
pub fn clip_matrix(scene: &Scene, aspect: f32) -> [[f32; 4]; 4] {
    let (pitch, yaw) = (scene.rotation[0], scene.rotation[2]);
    let forward = [-yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()];
    let right = [yaw.cos(), yaw.sin(), 0.0];
    let up = [
        right[1] * forward[2] - right[2] * forward[1],
        right[2] * forward[0] - right[0] * forward[2],
        right[0] * forward[1] - right[1] * forward[0],
    ];
    let sy = 1.0 / (scene.fov.clamp(1.0, 170.0).to_radians() * 0.5).tan();
    let sx = sy / aspect.max(0.1);
    let near = scene.near.clamp(0.01, 10.0);
    let far = scene.far.max(near + 1.0);
    let (a, b) = (-near / (far - near), near * far / (far - near));
    [
        [right[0] * sx, right[1] * sx, right[2] * sx, 0.0],
        [up[0] * sy, up[1] * sy, up[2] * sy, 0.0],
        [forward[0] * a, forward[1] * a, forward[2] * a, b],
        [forward[0], forward[1], forward[2], 0.0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 4] {
        let mut o = [0.0; 4];
        for (r, row) in m.iter().enumerate() {
            o[r] = row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3];
        }
        o
    }

    #[test]
    fn depth_is_reversed_one_at_near_zero_at_far_and_the_view_looks_along_yaw() {
        // Yaw 0 looks along +y.
        let s = Scene { fov: 50.0, near: 0.15, far: 10000.0, ..Default::default() };
        let m = clip_matrix(&s, 16.0 / 9.0);
        let at = |d: f32| {
            let c = apply(&m, [0.0, d, 0.0]);
            c[2] / c[3]
        };
        assert!((at(0.15) - 1.0).abs() < 1e-4, "{}", at(0.15));
        assert!(at(10000.0).abs() < 1e-4, "{}", at(10000.0));
        assert!(at(1.0) > at(2.0));
        // A point to the right (+x at yaw 0) lands right of centre; one above lands above.
        let r = apply(&m, [1.0, 5.0, 0.0]);
        assert!(r[0] / r[3] > 0.0);
        let u = apply(&m, [0.0, 5.0, 1.0]);
        assert!(u[1] / u[3] > 0.0);
    }
}
