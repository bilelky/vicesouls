//! Where the characters' files are (13/12/2026): `characters\<name>\` (models, anims, fx, props, sounds). Each is
//! installed apart: any of them may be missing, GOJO's included.
//!
//! `LARP_MOD_CHARACTERS` names the folder that holds them (the launcher does); else it is found from GOJO's first model
//! (`LARP_MOD_MODEL`, `characters\gojo\models\gojo.vmdl`), as before 1.7.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The folder that holds the characters' own.
pub fn root() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("LARP_MOD_CHARACTERS").filter(|v| !v.is_empty()) {
        return Some(named.into());
    }
    let gojo = PathBuf::from(std::env::var_os("LARP_MOD_MODEL")?);
    Some(gojo.parent()?.parent()?.parent()?.to_owned())
}

/// Those not ready yet (a fighter's `draft`) are offered: in the development install alone, which its package marks
/// (`builds\universal\DEV-ONLY-NEVER-PUBLISH.txt` beside `characters`). The players' whole menu has the finished ones only
/// (the player, 19/12: 1.8.0, "tous les persos disponibles dans le menu comme ma version dev mais pour les users").
pub fn drafts() -> bool {
    if cfg!(test) {
        return true;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| root().and_then(|r| Some(r.parent()?.join("builds").join("universal").join("DEV-ONLY-NEVER-PUBLISH.txt"))).is_some_and(|m| m.is_file()))
}

/// `characters\<name>\<kind>` (there or not), or what `var` says instead.
pub fn folder(name: &str, kind: &str, var: &str) -> Option<PathBuf> {
    match std::env::var_os(var).filter(|v| !v.is_empty()) {
        Some(named) => Some(named.into()),
        None => Some(root()?.join(name).join(kind)),
    }
}

/// A character's sounds: his folder, else (a sounds' folder named alone, the old launchers) beside GOJO's.
pub fn sounds(name: &str, var: &str) -> Option<PathBuf> {
    if let Some(named) = folder(name, "sounds", var).filter(|f| f.is_dir()) {
        return Some(named);
    }
    let gojo = PathBuf::from(std::env::var_os("LARP_GOJO_SOUNDS")?);
    Some(gojo.parent()?.parent()?.join(name).join("sounds"))
}

/// A model of ours, whoever's: what the drawing starts with, and whether there is anything to draw at all. GOJO's, else
/// the first found.
pub fn first_model() -> Option<OsString> {
    if let Some(named) = std::env::var_os("LARP_MOD_MODEL").filter(|v| !v.is_empty()) {
        return Some(named);
    }
    // Asked at every frame: looked for once.
    static FOUND: OnceLock<Option<OsString>> = OnceLock::new();
    FOUND.get_or_init(|| first_under(&root()?)).clone()
}

fn first_under(root: &std::path::Path) -> Option<OsString> {
    ["gojo", "goku", "sukuna", "vegeta", "jotaro", "dio", "naruto", "hokage", "sasuke", "sukunatest"].iter().find_map(|name| model(root, name))
}

/// A character's first model: ours, else the one made from the player's own game.
fn model(root: &std::path::Path, name: &str) -> Option<OsString> {
    let models = root.join(name).join("models");
    [models.join(format!("{name}.vmdl")), models.join("bt3").join(format!("{name}.vmdl"))].into_iter().find(|p| p.is_file()).map(PathBuf::into_os_string)
}

/// Whether a character's models are installed.
pub fn there(name: &str) -> bool {
    root().is_some_and(|r| model(&r, name).is_some())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_character_alone_is_enough_to_draw() {
        let root = std::env::temp_dir().join(format!("vicesouls-characters-{}", std::process::id()));
        let models = root.join("goku").join("models");
        std::fs::create_dir_all(&models).unwrap();
        assert_eq!(super::first_under(&root), None, "a folder without its model is not a character");
        std::fs::write(models.join("goku.vmdl"), b"x").unwrap();
        assert_eq!(super::first_under(&root), Some(models.join("goku.vmdl").into_os_string()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
