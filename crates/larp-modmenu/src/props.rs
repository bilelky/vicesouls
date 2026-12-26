//! LOCAL (SUKUNA, 11/12/2026): rigid models drawn in the scene (the Malevolent Shrine, its ring of skulls, the
//! domain's dome, Mahoraga's wheel). Each is a `.vmdl` whose vertices all follow segment 0 (tools/import-sa-prop.py,
//! from the San Andreas mod's objects the player allowed), drawn with one matrix. The scene lists what to draw
//! ([`crate::scene::Scene::props`]: an index of [`PROPS`] and its matrix); the drawing loads a prop's file the first
//! time it is asked for. Found in `LARP_MOD_PROPS`, else `characters\sukuna\props` beside the models.

/// The props by index: their files' names (without `.vmdl`).
pub const PROPS: [&str; 5] = ["malevolent_s", "bull_skull", "ms_env", "mahora_w", "mahora"];
pub const SHRINE: u32 = 0;
pub const SKULLS: u32 = 1;
pub const DOME: u32 = 2;
pub const WHEEL: u32 = 3;
/// Mahoraga: a skinned model, drawn on a skeleton of ours ([`crate::scene::Scene::puppets`]).
pub const MAHORAGA: u32 = 4;

/// From this on, the looks of the characters (`features::gojo_look_path`): another one drawn on joints of ours.
pub const LOOKS: u32 = 1_000;

/// A prop in the scene: which, and its rows (world: x, y, z each as a row of three and its translation).
pub type Placed = (u32, [[f32; 4]; 3]);

/// The file of prop `index`, when it is there.
pub fn path(index: u32) -> Option<std::path::PathBuf> {
    if let Some(look) = index.checked_sub(LOOKS) {
        return crate::features::gojo_look_path(look as usize).map(Into::into);
    }
    if index >= crate::bodies::FIRST {
        return crate::bodies::path(index);
    }
    if index >= crate::held::FIRST {
        return crate::held::path(index);
    }
    let name = PROPS.get(index as usize)?;
    let file = crate::characters::folder("sukuna", "props", "LARP_MOD_PROPS")?.join(format!("{name}.vmdl"));
    file.is_file().then_some(file)
}

/// A prop standing at `at`, turned `heading` degrees about the vertical (0: its front to +y, growing to the left, as
/// the title's headings) and scaled by `scale`.
pub fn placed(index: u32, at: [f32; 3], heading: f32, scale: f32) -> Placed {
    let (s, c) = heading.to_radians().sin_cos();
    // The model's x goes to (c, s), its y to (-s, c).
    (index, [[c * scale, -s * scale, 0.0, at[0]], [s * scale, c * scale, 0.0, at[1]], [0.0, 0.0, scale, at[2]]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placed_prop_keeps_its_front_along_the_heading() {
        // Heading 90 degrees: the front (model +y) points to world -x.
        let (_, m) = placed(SHRINE, [1.0, 2.0, 3.0], 90.0, 2.0);
        let front = [m[0][1], m[1][1], m[2][1]];
        assert!((front[0] + 2.0).abs() < 1e-5 && front[1].abs() < 1e-5 && front[2].abs() < 1e-5);
        assert_eq!([m[0][3], m[1][3], m[2][3]], [1.0, 2.0, 3.0]);
    }
}
