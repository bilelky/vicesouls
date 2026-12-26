//! LOCAL (VICE SOULS, 13/12/2026, docs/custom/VEGETA.md): the fighters that the BT3 engine plays and their forms, whole: who
//! they are, where their files are, how each form is lit. Everything else (moves, numbers, techniques, effects, sounds)
//! is read from each one's own folder, `characters\<folder>\`. A fighter added is an entry here and a folder of files.
//!
//! A form is an index of [`FORMS`] everywhere in the engine: it alone says whose it is ([`of`]). The player wears one
//! fighter at a time (`features::goku_skin`: one of them is worn; `features::goku_form`: which, and in which form); the one
//! he fights has its own (`battle::form`).

use crate::features::Feature;
use std::path::PathBuf;

/// What his ki looks like where his own effects are not there, and what it lights round him.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Base,
    Gold,
    Tenfold,
    God,
    Blue,
    Sign,
    Instinct,
    Violet,
}

#[derive(Debug)]
pub struct Form {
    /// Its name in the files: `[form.<key>]`, `gk_<key>_...`, `<key>_charge`.
    pub key: &'static str,
    pub name: &'static str,
    /// Its model, in `models\bt3` (from the player's own game) or in `models` (ours, GOKU's alone).
    pub file: &'static str,
    /// Its colour when it is taken (linear RGB; black: none).
    pub colour: [f32; 3],
    pub light: Light,
    /// What his first beam throws on what is round it (linear RGB), and its colour where its own effect is not there.
    pub beam: [f32; 3],
    /// Its aura among the layered effects' (docs/custom/BT3_EFFETS.md).
    pub aura: usize,
    /// Lightning always runs on his body.
    pub sparks: bool,
    /// Its aura is always lit, whatever his ki (the player's wish for ULTRA INSTINCT, 13/12).
    pub always: bool,
    /// It takes longer to be taken.
    pub long: bool,
    /// Its model is from the player's modded copy of the game, not from the game as it was sold.
    pub modded: bool,
}

const FORM: Form = Form { key: "", name: "", file: "", colour: [0.0; 3], light: Light::Base, beam: [0.35, 0.75, 1.0], aura: 0, sparks: false, always: false, long: false, modded: false };

#[rustfmt::skip]
pub const FORMS: [Form; 56] = [
    // GOKU. The auras are what the game's own table says of the first five, of BLUE and of UI SIGN (the modded copy's: blue).
    // GOD's is gold there and MUI's blue: ours are the red and gold flame and the silver one, as in DRAGON BALL SUPER.
    Form { key: "base", name: "BASE", file: "goku.vmdl", aura: 5, ..FORM },
    Form { key: "ssj", name: "SUPER SAIYAN", file: "goku-ssj.vmdl", colour: [1.0, 0.82, 0.18], light: Light::Gold, aura: 8, ..FORM },
    Form { key: "ssj2", name: "SUPER SAIYAN 2", file: "goku-ssj2.vmdl", colour: [1.0, 0.86, 0.22], light: Light::Gold, aura: 8, sparks: true, ..FORM },
    Form { key: "ssj3", name: "SUPER SAIYAN 3", file: "goku-ssj3.vmdl", colour: [1.0, 0.8, 0.15], light: Light::Gold, aura: 9, sparks: true, long: true, ..FORM },
    Form { key: "ssj4", name: "SUPER SAIYAN 4", file: "goku-ssj4.vmdl", colour: [1.0, 0.25, 0.12], light: Light::Tenfold, beam: [1.0, 0.42, 0.72], aura: 10, long: true, ..FORM },
    Form { key: "god", name: "SUPER SAIYAN GOD", file: "goku-god.vmdl", colour: [1.0, 0.22, 0.3], light: Light::God, beam: [1.0, 0.3, 0.3], aura: 11, modded: true, ..FORM },
    Form { key: "blue", name: "SUPER SAIYAN BLUE", file: "goku-blue.vmdl", colour: [0.2, 0.7, 1.0], light: Light::Blue, aura: 0, modded: true, ..FORM },
    Form { key: "ui", name: "ULTRA INSTINCT SIGN", file: "goku-ui.vmdl", colour: [0.6, 0.7, 1.0], light: Light::Sign, aura: 0, always: true, modded: true, ..FORM },
    Form { key: "mui", name: "MASTERED ULTRA INSTINCT", file: "goku-mui.vmdl", colour: [0.85, 0.9, 1.0], light: Light::Instinct, aura: 12, always: true, long: true, modded: true, ..FORM },
    // VEGETA. What the modded copy's own table says of each, but GOD's: gold there, GOKU's red and gold flame here, as above.
    Form { key: "vbase", name: "BASE", file: "vegeta.vmdl", beam: [0.75, 0.4, 1.0], aura: 5, modded: true, ..FORM },
    Form { key: "vssj", name: "SUPER SAIYAN", file: "vegeta-ssj.vmdl", colour: [1.0, 0.82, 0.18], light: Light::Gold, beam: [1.0, 0.85, 0.4], aura: 8, modded: true, ..FORM },
    Form { key: "vssj2", name: "SUPER SAIYAN 2", file: "vegeta-ssj2.vmdl", colour: [1.0, 0.86, 0.22], light: Light::Gold, aura: 8, sparks: true, modded: true, ..FORM },
    Form { key: "vgod", name: "SUPER SAIYAN GOD", file: "vegeta-god.vmdl", colour: [1.0, 0.22, 0.3], light: Light::God, beam: [0.75, 0.4, 1.0], aura: 11, modded: true, ..FORM },
    Form { key: "vblue", name: "SUPER SAIYAN BLUE", file: "vegeta-blue.vmdl", colour: [0.2, 0.7, 1.0], light: Light::Blue, beam: [0.6, 0.5, 1.0], aura: 0, modded: true, ..FORM },
    Form { key: "vevo", name: "BLUE EVOLUTION", file: "vegeta-evo.vmdl", colour: [0.1, 0.4, 1.0], light: Light::Blue, beam: [1.0, 0.9, 0.5], aura: 0, modded: true, ..FORM },
    Form { key: "vego", name: "ULTRA EGO", file: "vegeta-ego.vmdl", colour: [0.65, 0.2, 1.0], light: Light::Violet, beam: [0.7, 0.25, 1.0], aura: 1, long: true, modded: true, ..FORM },
    // JOTARO, as in the third part; his Stand is a body beside his (`crate::stands`). No ki of his own: the colours are its.
    Form { key: "jotaro", name: "STARDUST CRUSADERS", file: "jotaro.vmdl", beam: [0.75, 0.5, 1.0], aura: 1, modded: true, ..FORM },
    // His other costumes: the same movements, moves and voice, so the same key.
    Form { key: "jotaro", name: "SAND, WITH A SCARF", file: "jotaro-2.vmdl", beam: [0.75, 0.5, 1.0], aura: 1, modded: true, ..FORM },
    Form { key: "jotaro", name: "VIOLET", file: "jotaro-3.vmdl", beam: [0.75, 0.5, 1.0], aura: 1, modded: true, ..FORM },
    Form { key: "jotaro", name: "GREEN", file: "jotaro-4.vmdl", beam: [0.75, 0.5, 1.0], aura: 1, modded: true, ..FORM },
    Form { key: "jotaro", name: "BROWN, GOLD CHAINS", file: "jotaro-5.vmdl", beam: [0.75, 0.5, 1.0], aura: 1, modded: true, ..FORM },
    Form { key: "jotaro", name: "WITHOUT HIS COAT", file: "jotaro-6.vmdl", beam: [0.75, 0.5, 1.0], aura: 1, modded: true, ..FORM },
    Form { key: "jotaro", name: "MAGENTA", file: "jotaro-7.vmdl", beam: [0.75, 0.5, 1.0], aura: 1, modded: true, ..FORM },
    // DIO, as in the third part; THE WORLD beside him.
    Form { key: "dio", name: "STARDUST CRUSADERS", file: "dio.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    Form { key: "dio", name: "SLEEVELESS", file: "dio-2.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    Form { key: "dio", name: "PURPLE, WITH FEATHERS", file: "dio-3.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    Form { key: "dio", name: "WITH A RED CAPE", file: "dio-4.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    Form { key: "dio", name: "BARE CHEST, IN SHADOW", file: "dio-5.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    Form { key: "dio", name: "PINK TUNIC, IN SHADOW", file: "dio-6.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    Form { key: "dio", name: "DARK BLUE STRAPS", file: "dio-7.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    Form { key: "dio", name: "ORANGE CLOTH, IN SHADOW", file: "dio-8.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    Form { key: "dio", name: "SLEEVELESS, HAIR DOWN", file: "dio-9.vmdl", beam: [1.0, 0.85, 0.35], aura: 1, modded: true, ..FORM },
    // GOJO and SUKUNA, to be fought (14/12): their looks of `features::{GOJO_LOOKS, SUKUNA_LOOKS}`, the same files.
    Form { key: "gojo", name: "BLINDFOLD", file: "gojo.vmdl", beam: [0.75, 0.3, 1.0], aura: 1, ..FORM },
    Form { key: "gojo", name: "SIX EYES", file: "gojo-yeux.vmdl", beam: [0.75, 0.3, 1.0], aura: 1, ..FORM },
    Form { key: "gojo", name: "REALISTIC", file: "gojo-realiste.vmdl", beam: [0.75, 0.3, 1.0], aura: 1, ..FORM },
    Form { key: "gojo", name: "T-SHIRT", file: "gojo-tshirt.vmdl", beam: [0.75, 0.3, 1.0], aura: 1, ..FORM },
    Form { key: "sukuna", name: "UNIFORM", file: "sukuna.vmdl", beam: [1.0, 0.45, 0.1], aura: 1, ..FORM },
    Form { key: "sukuna", name: "SHIRT TORN", file: "sukuna-bare.vmdl", beam: [1.0, 0.45, 0.1], aura: 1, ..FORM },
    Form { key: "sukuna", name: "MEGUMI, BLACK", file: "sukuna-megumi-black.vmdl", beam: [1.0, 0.45, 0.1], aura: 1, ..FORM },
    Form { key: "sukuna", name: "MEGUMI, WHITE", file: "sukuna-megumi-white.vmdl", beam: [1.0, 0.45, 0.1], aura: 1, ..FORM },
    Form { key: "sukuna", name: "KIMONO", file: "sukuna-kimono.vmdl", beam: [1.0, 0.45, 0.1], aura: 1, ..FORM },
    // NARUTO, as in SHIPPUDEN (17/12): a chakra of the blue everyone begins with.
    Form { key: "naruto", name: "SHIPPUDEN", file: "naruto.vmdl", modded: true, ..FORM },
    // Then the forms he takes in the source as he grows (the player, 17/12: the five that are his own, not those of an
    // episode). The Sage's eyes have no flame of their own; KURAMA's cloak burns, and the Six Paths' is gold and black.
    Form { key: "narutosage", name: "SAGE MODE", file: "narutosage.vmdl", colour: [1.0, 0.55, 0.15], light: Light::Gold, beam: [0.45, 0.8, 1.0], modded: true, ..FORM },
    Form { key: "narutokurama", name: "KURAMA MODE", file: "narutokurama.vmdl", colour: [1.0, 0.8, 0.2], light: Light::Gold, beam: [1.0, 0.75, 0.25], modded: true, ..FORM },
    Form { key: "narutosix", name: "SIX PATHS SAGE MODE", file: "narutosix.vmdl", colour: [1.0, 0.86, 0.35], light: Light::Gold, beam: [1.0, 0.8, 0.35], long: true, modded: true, ..FORM },
    // SIX's awakening (the player, 18/12): KURAMA whole, the golden fox, as large as the source has him (3.8 m).
    Form { key: "narutofox", name: "SIX PATHS KURAMA", file: "narutofox.vmdl", colour: [1.0, 0.7, 0.2], light: Light::Gold, beam: [1.0, 0.6, 0.2], long: true, modded: true, ..FORM },
    // NARUTO grown up, a fighter of his own (the player, 17/12): the HOKAGE, then KURAMA's cloak over his, then BARYON.
    Form { key: "hokage", name: "HOKAGE", file: "hokage.vmdl", modded: true, ..FORM },
    Form { key: "hokagekurama", name: "KURAMA LINK MODE", file: "hokagekurama.vmdl", colour: [1.0, 0.8, 0.2], light: Light::Gold, beam: [1.0, 0.75, 0.25], modded: true, ..FORM },
    Form { key: "hokagebaryon", name: "BARYON MODE", file: "hokagebaryon.vmdl", colour: [1.0, 0.3, 0.25], light: Light::God, beam: [1.0, 0.35, 0.45], long: true, modded: true, ..FORM },
    // SASUKE, a fighter of his own (the player, 18/12), in the order he chose: SHIPPUDEN, his white shirt open (in place of
    // the Eternal Mangekyo since 19/12: "le 49 et le 51, ils ont les mêmes movesets, quasiment"), the wings of SHIPPUDEN, the
    // Rinnegan, grown up with his cape, then his perfect Susanoo, as NARUTO's fox (the poncho of the film left, 18/12:
    // "Enlève Sasuke The Last").
    Form { key: "sasuke", name: "SHIPPUDEN, WHITE SHIRT", file: "sasuke.vmdl", beam: [0.55, 0.45, 1.0], modded: true, ..FORM },
    Form { key: "sasukewings", name: "CURSED SEAL, WINGS", file: "sasukewings.vmdl", colour: [0.55, 0.35, 0.75], light: Light::Violet, beam: [0.6, 0.4, 0.9], modded: true, ..FORM },
    Form { key: "sasukerinnegan", name: "RINNEGAN", file: "sasukerinnegan.vmdl", colour: [0.65, 0.35, 1.0], light: Light::Violet, beam: [0.7, 0.4, 1.0], modded: true, ..FORM },
    Form { key: "sasukeadult", name: "THE CAPE", file: "sasukeadult.vmdl", colour: [0.65, 0.35, 1.0], light: Light::Violet, beam: [0.7, 0.4, 1.0], modded: true, ..FORM },
    Form { key: "sasukesusanoo", name: "PERFECT SUSANOO", file: "sasukesusanoo.vmdl", colour: [0.7, 0.3, 1.0], light: Light::Violet, beam: [0.75, 0.35, 1.0], long: true, modded: true, ..FORM },
    // SUKUNA TEST (the player, 19/12): SUKUNA as Jujutsu Kaisen Cursed Clash moves him, his story mode's moveset, in the two
    // looks of that game kept for SUKUNA (lot 48). One key: costumes.
    Form { key: "sukunatest", name: "BASE KIMONO (CURSED CLASH)", file: "sukuna-jjk.vmdl", beam: [1.0, 0.45, 0.1], aura: 1, ..FORM },
    Form { key: "sukunatest", name: "HEIAN (CURSED CLASH)", file: "sukuna-jjk-heian.vmdl", beam: [1.0, 0.45, 0.1], aura: 1, ..FORM },
];

#[derive(Debug, PartialEq, Eq)]
pub struct Fighter {
    pub name: &'static str,
    pub folder: &'static str,
    /// What names his clips' folder instead, for tests.
    anims: &'static str,
    /// What names his effects' folder instead.
    fx: &'static str,
    /// His forms in [`FORMS`]: the first and how many.
    pub first: usize,
    pub forms: usize,
    /// He has models of ours beside BT3's.
    pub ours: bool,
    /// What names the clips of his Stand, when he has one.
    pub stand: Option<&'static str>,
    /// He is played by his own skin and techniques, which are none of this engine's (GOJO, SUKUNA): he is here to be fought
    /// (the player, 14/12), and for what the other does to him while he is played in a CUSTOM BATTLE.
    pub skin: Option<Feature>,
    /// Not ready to be given to all: offered as an opponent in the whole menu alone.
    pub draft: bool,
}

// (JOTARO and DIO given to all since 20/12, in the player version 1.8.0: the player, "on va faire une version ... les 4 plus
// Jotaro et Dio".)
pub const FIGHTERS: [Fighter; 10] = [
    Fighter { name: "GOKU", folder: "goku", anims: "LARP_GOKU_ANIMS", fx: "LARP_MOD_VFX", first: 0, forms: 9, ours: true, stand: None, skin: None, draft: false },
    Fighter { name: "VEGETA", folder: "vegeta", anims: "LARP_VEGETA_ANIMS", fx: "LARP_VEGETA_VFX", first: 9, forms: 7, ours: false, stand: None, skin: None, draft: false },
    Fighter { name: "JOTARO", folder: "jotaro", anims: "LARP_JOTARO_ANIMS", fx: "LARP_JOTARO_VFX", first: 16, forms: 7, ours: false, stand: Some("starplatinum"), skin: None, draft: false },
    Fighter { name: "DIO", folder: "dio", anims: "LARP_DIO_ANIMS", fx: "LARP_DIO_VFX", first: 23, forms: 9, ours: false, stand: Some("theworld"), skin: None, draft: false },
    Fighter { name: "GOJO", folder: "gojo", anims: "LARP_GOJO_ANIMS", fx: "LARP_GOJO_VFX", first: 32, forms: 4, ours: true, stand: None, skin: Some(Feature::GojoSkin), draft: false },
    Fighter { name: "SUKUNA", folder: "sukuna", anims: "LARP_MOD_ANIMS", fx: "LARP_SUKUNA_VFX", first: 36, forms: 5, ours: true, stand: None, skin: Some(Feature::SukunaSkin), draft: false },
    Fighter { name: "NARUTO", folder: "naruto", anims: "LARP_NARUTO_ANIMS", fx: "LARP_NARUTO_VFX", first: 41, forms: 5, ours: false, stand: None, skin: None, draft: true },
    Fighter { name: "NARUTO HOKAGE", folder: "hokage", anims: "LARP_HOKAGE_ANIMS", fx: "LARP_HOKAGE_VFX", first: 46, forms: 3, ours: false, stand: None, skin: None, draft: true },
    Fighter { name: "SASUKE", folder: "sasuke", anims: "LARP_SASUKE_ANIMS", fx: "LARP_SASUKE_VFX", first: 49, forms: 5, ours: false, stand: None, skin: None, draft: true },
    Fighter { name: "SUKUNA (CURSED CLASH MOD)", folder: "sukunatest", anims: "LARP_SUKUNATEST_ANIMS", fx: "LARP_SUKUNATEST_VFX", first: 54, forms: 2, ours: true, stand: None, skin: None, draft: true },
];

impl Fighter {
    /// His forms are costumes: nothing but his looks changes from one to another, and nobody turns into the next as he loses.
    /// Who has one alone turns into nothing either, nor who has several under one key (SUKUNA TEST's two looks).
    pub fn costumes(&self) -> bool {
        self.stand.is_some() || self.skin.is_some() || self.range().all(|i| FORMS[i].key == FORMS[self.first].key)
    }

    /// He is DRAGON BALL's: what he is heard and seen as when he strikes and turns into another is BT3's (GOKU, VEGETA). The
    /// others' are their own sources', whether they turn into another (NARUTO) or not.
    pub fn saiyan(&self) -> bool {
        matches!(self.folder, "goku" | "vegeta")
    }

    /// All he shows is his own source's, nothing of the Dragon Ball mods over it: no aura, no dust nor stones of theirs, no
    /// INSTANT TRANSMISSION (NARUTO, the player, 18/12). JOTARO and DIO keep what they were validated with.
    pub fn unmixed(&self) -> bool {
        matches!(self.folder, "naruto" | "hokage" | "sasuke" | "sukunatest")
    }

    /// His place in [`FIGHTERS`].
    pub fn at(&self) -> usize {
        FIGHTERS.iter().position(|f| f == self).unwrap_or(0)
    }

    pub fn range(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.forms
    }

    /// `characters\<folder>\<kind>`, there or not.
    pub fn part(&self, kind: &str) -> Option<PathBuf> {
        match kind {
            "anims" => crate::characters::folder(self.folder, "anims", self.anims),
            "fx" => crate::characters::folder(self.folder, "fx", self.fx),
            // Beside his clips, wherever those are.
            _ => Some(self.part("anims")?.parent()?.join(kind)),
        }
    }

    /// His files are installed: a model of one of his forms.
    pub fn there(&self) -> bool {
        self.range().any(|i| crate::features::form_there(i))
    }
}

/// Whose form `i` is.
pub fn of(form: usize) -> &'static Fighter {
    FIGHTERS.iter().find(|f| f.range().contains(&form)).unwrap_or(&FIGHTERS[0])
}

/// Form `i`, the first one past the end.
pub fn form(i: usize) -> &'static Form {
    FORMS.get(i).unwrap_or(&FORMS[0])
}

/// Whose style that is: GOKU's when nobody's (the clips of other mods that he alone plays).
pub fn of_style(style: &str) -> &'static Fighter {
    let its = || FIGHTERS.iter().find(|f| f.stand == Some(style)).unwrap_or(&FIGHTERS[0]);
    FORMS.iter().position(|f| f.key == style).map_or_else(its, of)
}

/// Whose a clip is, by its name (`gk_<style>_<what>`).
pub fn of_clip(name: &str) -> &'static Fighter {
    of_style(name.strip_prefix("gk_").and_then(|n| n.split_once('_')).map_or("", |n| n.0))
}

/// Where what both keep is (the fight's settings): the first one whose folder is there.
pub fn home() -> Option<PathBuf> {
    FIGHTERS.iter().filter_map(|f| f.part("")).find(|p| p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_is_somebody_s_and_every_key_its_own() {
        assert_eq!(FIGHTERS.iter().map(|f| f.forms).sum::<usize>(), FORMS.len());
        for (i, f) in FORMS.iter().enumerate() {
            assert_eq!(FIGHTERS.iter().filter(|x| x.range().contains(&i)).count(), 1, "{i}");
            assert!(FORMS.iter().filter(|x| x.key == f.key).count() == if of(i).costumes() { of(i).forms } else { 1 } && !f.key.contains('_'), "{}", f.key);
            assert_eq!(of_style(f.key), of(i));
            assert_eq!(of_clip(&format!("gk_{}_rush_1", f.key)), of(i));
        }
        assert_eq!((of_clip("gk_dz_goku_flg").name, of_clip("gk_kame_thrust").name, of_clip("gk_vego_guard").name), ("GOKU", "GOKU", "VEGETA"));
        assert_eq!((of_clip("gk_starplatinum_rush_3").name, of_clip("gk_theworld_far").name), ("JOTARO", "DIO"));
        for f in &FIGHTERS {
            assert_eq!(FORMS[f.first].colour, [0.0; 3], "{}: his base form has no colour", f.name);
        }
    }
}
