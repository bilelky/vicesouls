//! The places the TELEPORT page offers, read from a local file outside the repository (`DARNER_MOD_MENU_PLACES=<file>`;
//! nothing of the game is stored in the repository): one line per place,
//! `kind<TAB>category<TAB>name<TAB>x<TAB>y<TAB>z<TAB>heading`, kind `place` (the map's places by category) or `secret`
//! (collectibles, secrets), z below -1000 for an unknown height (the ground is looked for), lines starting with `#`
//! ignored. The categories keep the file's order. Without the file the pages say so.

use std::sync::OnceLock;

/// What a group of places is: the map's places, or the secrets and collectibles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    Place,
    Secret,
}

/// A place: its label as the dot font draws it, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A category of places.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: PlaceKind,
    pub label: String,
    pub places: Vec<Place>,
}

fn label(text: &str) -> String {
    crate::fit(&text.replace('&', "ET"))
}

fn parse(text: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for line in text.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 6 {
            continue;
        }
        let kind = match f[0] {
            "place" => PlaceKind::Place,
            "secret" => PlaceKind::Secret,
            _ => continue,
        };
        let (Ok(x), Ok(y), Ok(z)) = (f[3].parse::<f32>(), f[4].parse::<f32>(), f[5].parse::<f32>()) else { continue };
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            continue;
        }
        let category = label(f[1]);
        let name = if f[2].trim().is_empty() { format!("{category} {}", groups.last().filter(|g| g.label == category).map_or(1, |g| g.places.len() + 1)) } else { label(f[2]) };
        let place = Place { label: name, x, y, z };
        match groups.iter_mut().find(|g| g.kind == kind && g.label == category) {
            Some(g) => g.places.push(place),
            None => groups.push(Group { kind, label: category, places: vec![place] }),
        }
    }
    groups
}

/// The groups of places of the file, in its order.
pub fn groups() -> &'static [Group] {
    static GROUPS: OnceLock<Vec<Group>> = OnceLock::new();
    GROUPS.get_or_init(|| {
        let text = std::env::var_os("DARNER_MOD_MENU_PLACES").and_then(|p| std::fs::read_to_string(p).ok());
        let groups = parse(text.as_deref().unwrap_or(""));
        tracing::info!(groups = groups.len(), places = groups.iter().map(|g| g.places.len()).sum::<usize>(), "mod menu: teleport places");
        groups
    })
}

/// Place `index` of group `group`.
pub fn place(group: u16, index: u16) -> Option<&'static Place> {
    groups().get(group as usize)?.places.get(index as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_read_by_category() {
        let g = parse("# test\nplace\tBanks\tFleeca - Key Lento\t-2688.0\t-6150.4\t5.1\t\nplace\tBars & Clubs\tTides Bar\t1\t2\t3\t0.5\nplace\tBanks\tLombank\t4\t5\t6\t\nsecret\tShipwrecks\t\t7\t8\t-100000\t\nsecret\tShipwrecks\t\t9\t10\t11\t\nplace\tBanks\tbad\tx\t1\t2\t\n");
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].label, "BANKS");
        assert_eq!(g[0].places.len(), 2);
        assert_eq!(g[0].places[0].label, "FLEECA - KEY LENTO");
        assert_eq!(g[1].label, "BARS ET CLUBS");
        assert_eq!(g[2].kind, PlaceKind::Secret);
        assert_eq!(g[2].places[0].label, "SHIPWRECKS 1");
        assert_eq!(g[2].places[1].label, "SHIPWRECKS 2");
        assert_eq!(g[2].places[0].z, -100000.0);
    }
}
