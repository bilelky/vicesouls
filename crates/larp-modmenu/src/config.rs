//! The menu's settings (`mod-menu.toml`, the file `LARP_MOD_MENU_CONFIG` names; the launcher keeps it in
//! its own data folder, outside the repository). Only the menu's own look is kept: a gameplay
//! change is never switched on again by a file.
//!
//! ```toml
//! [ui]
//! scale = 1          # 1 to 4, a multiple of the size that follows the picture's height
//! anchor = "left"    # left, center or right
//! advanced = false   # the ADVANCED page shown
//! ```

use std::path::PathBuf;

/// Where the box sits on the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Center,
    Right,
}

impl Anchor {
    pub(crate) fn next(self, step: i32) -> Anchor {
        const ORDER: [Anchor; 3] = [Anchor::Left, Anchor::Center, Anchor::Right];
        let at = ORDER.iter().position(|a| *a == self).unwrap_or(0) as i32;
        ORDER[(at + step).rem_euclid(3) as usize]
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Anchor::Left => "LEFT",
            Anchor::Center => "CENTER",
            Anchor::Right => "RIGHT",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Anchor::Left => "left",
            Anchor::Center => "center",
            Anchor::Right => "right",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub scale: u32,
    pub anchor: Anchor,
    pub advanced: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config { scale: 1, anchor: Anchor::Left, advanced: false }
    }
}

/// The file `LARP_MOD_MENU_CONFIG` names, else `menu.toml` beside the characters' folders: the universal launcher names none, and the menu's size was lost at each start.
pub(crate) fn path() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("LARP_MOD_MENU_CONFIG") {
        return Some(named.into());
    }
    Some(crate::characters::root()?.join("menu.toml")).filter(|p| p.parent().is_some_and(|d| d.is_dir()))
}

/// The settings in `text` (the defaults where it says nothing or something wrong).
pub fn parse(text: &str) -> Config {
    let mut c = Config::default();
    let Ok(table) = text.parse::<toml::Table>() else {
        return c;
    };
    if let Some(ui) = table.get("ui").and_then(|v| v.as_table()) {
        if let Some(s) = ui.get("scale").and_then(|v| v.as_integer()) {
            c.scale = s.clamp(1, 4) as u32;
        }
        if let Some(a) = ui.get("anchor").and_then(|v| v.as_str()) {
            c.anchor = match a {
                "center" => Anchor::Center,
                "right" => Anchor::Right,
                _ => Anchor::Left,
            };
        }
        c.advanced = ui.get("advanced").and_then(|v| v.as_bool()).unwrap_or(false);
    }
    c
}

/// The settings as a file says them.
pub fn text(c: &Config) -> String {
    format!(
        "# VICE SOULS: the menu's own settings, written by the menu.\n[ui]\nscale = {}\nanchor = \"{}\"\nadvanced = {}\n",
        c.scale,
        c.anchor.key(),
        c.advanced
    )
}

pub(crate) fn load() -> Config {
    let Some(p) = path() else { return Config::default() };
    match std::fs::read_to_string(&p) {
        Ok(t) => parse(&t),
        Err(_) => Config::default(),
    }
}

/// Writes the settings; `Ok(None)` when no file is named.
pub(crate) fn save(c: &Config) -> std::io::Result<Option<PathBuf>> {
    let Some(p) = path().filter(|_| !cfg!(test)) else { return Ok(None) };
    std::fs::write(&p, text(c))?;
    Ok(Some(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_bad_values_fall_back() {
        let c = Config { scale: 3, anchor: Anchor::Right, advanced: true };
        assert_eq!(parse(&text(&c)), c);
        assert_eq!(parse("[ui]\nscale = 99\nanchor = \"nowhere\""), Config { scale: 4, anchor: Anchor::Left, advanced: false });
        // A file of before 1.7 has no word of the tools: hidden.
        assert!(!parse("[ui]\nscale = 2\nanchor = \"center\"\n").advanced);
        assert_eq!(parse("not toml at all ="), Config::default());
    }
}
