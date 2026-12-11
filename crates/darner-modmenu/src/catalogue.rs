//! The vehicle catalogue the game adapter (darner-hle) reads from the running game and hands to the menu: each
//! vehicle's name as the game shows it, its category, and its model's hash (to spawn it). Nothing of the game's is
//! kept here: the list lives only while the game runs. The categories are our own sorting of the game's own
//! description of each vehicle ("Supersportive...", "Muscle car...", "Pick-up...") and of its family (the field
//! at +0x1DC of its model info).

use std::sync::Mutex;

/// A category of the spawner, in the order the page shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    SuperSports,
    Sports,
    Muscle,
    Coupes,
    Sedans,
    Suvs,
    Pickups,
    OffRoad,
    Vans,
    Trucks,
    Buses,
    Emergency,
    Industrial,
    Military,
    Others,
    Motorbikes,
    Bicycles,
    Quads,
    Helicopters,
    Planes,
    Boats,
}

impl Category {
    pub const ALL: [Category; 21] = [
        Category::SuperSports,
        Category::Sports,
        Category::Muscle,
        Category::Coupes,
        Category::Sedans,
        Category::Suvs,
        Category::Pickups,
        Category::OffRoad,
        Category::Vans,
        Category::Trucks,
        Category::Buses,
        Category::Emergency,
        Category::Industrial,
        Category::Military,
        Category::Others,
        Category::Motorbikes,
        Category::Bicycles,
        Category::Quads,
        Category::Helicopters,
        Category::Planes,
        Category::Boats,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::SuperSports => "SUPER SPORTIVES",
            Category::Sports => "SPORTIVES",
            Category::Muscle => "MUSCLE CARS",
            Category::Coupes => "COUPES ET CABRIOLETS",
            Category::Sedans => "BERLINES ET COMPACTES",
            Category::Suvs => "SUV",
            Category::Pickups => "PICK-UP",
            Category::OffRoad => "TOUT-TERRAIN",
            Category::Vans => "UTILITAIRES",
            Category::Trucks => "CAMIONS",
            Category::Buses => "BUS",
            Category::Emergency => "URGENCES",
            Category::Industrial => "INDUSTRIELS",
            Category::Military => "MILITAIRES",
            Category::Others => "AUTRES",
            Category::Motorbikes => "MOTOS",
            Category::Bicycles => "VELOS",
            Category::Quads => "QUADS",
            Category::Helicopters => "HELICOPTERES",
            Category::Planes => "AVIONS (IL FAUT DE LA PLACE)",
            Category::Boats => "BATEAUX",
        }
    }

    pub fn index(self) -> u8 {
        Category::ALL.iter().position(|&c| c == self).unwrap_or(0) as u8
    }

    pub fn from_index(i: u8) -> Category {
        Category::ALL.get(i as usize).copied().unwrap_or(Category::Others)
    }
}

/// A vehicle of the running game's catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vehicle {
    pub category: Category,
    /// As the game shows it (its own text), or its internal name when it has none.
    pub name: String,
    /// The model's 64-bit hash, to spawn it.
    pub model: u64,
}

/// The category of a vehicle from its family (the title's field at +0x1DC), its description and name in the game's
/// language (French here) and its internal name; none for what is not to be spawned (trailers, trains, wrecks).
/// Session noms: the first words of the 233 cars' descriptions are Berline 28, Pick-up 23, SUV 21, Coupé 17,
/// Muscle 17, Supersportive 9, Voiture 8, Camionnette 7, Camion 6...; some have none (the name then counts).
pub fn classify(family: u32, description: &str, name: &str, internal: &str) -> Option<Category> {
    let inner = internal.to_ascii_lowercase();
    if inner.contains("trailer") || inner.ends_with("_dmg") || inner.ends_with("_frag") || inner.starts_with("inflatable")
        || inner == "wheelchair"
    {
        return None;
    }
    match family {
        1 => return Some(Category::Planes),
        2 => return Some(Category::Quads),
        5 => return Some(Category::Helicopters),
        7 => return Some(Category::Motorbikes),
        8 => return Some(Category::Bicycles),
        9 | 10 => return Some(Category::Boats),
        12 | 13 => return None,
        _ => {}
    }
    let d = plain(&format!("{description} | {name}"));
    let has = |w: &str| d.contains(w);
    Some(if has("supersportive") || has("hypercar") {
        Category::SuperSports
    } else if has("muscle car") {
        Category::Muscle
    } else if has("pick-up") || has("pickup") {
        Category::Pickups
    } else if has("ambulance") || has("police") || has("pompier") || has("garde-cote") || has("sherif") || has("urgence") {
        Category::Emergency
    } else if has("chariot") || has("bulldozer") || has("pelleteuse") || has("tractopelle") || has("grue")
        || has("chantier") || has("remorqueur") || has("agricol") || has("epandeu") || has("balayeu")
        || has("pulveris") || has("moissonneu")
    {
        Category::Industrial
    } else if has("char ") || d.starts_with("char ") || has("blinde") || has("militaire") || has("armee") {
        Category::Military
    } else if has("suv") || has("4x4") {
        Category::Suvs
    } else if has("monster") || has("buggy") || has("tout-terrain") || has("hors-piste") || has("dune") {
        Category::OffRoad
    } else if d.starts_with("bus") || has(" bus") || d.starts_with("car ") || has("autocar") {
        Category::Buses
    } else if has("semi-remorque") || (has("camion") && !has("camionnette")) || has("tracteur") || has("benne")
        || has("citerne")
    {
        Category::Trucks
    } else if has("camionnette") || has("fourgon") || has("utilitaire") || has("camping-car") || has("food-truck")
        || has("van ") || has("livraison")
    {
        Category::Vans
    } else if has("sport") || has("roadster") || has("course") {
        Category::Sports
    } else if d.starts_with("coupe") || has("decapotable") || has("cabriolet") {
        Category::Coupes
    } else if has("berline") || has("break") || has("compacte") || has("monospace") || has("citadine") || has("taxi")
        || has("petite voiture") || has("familiale")
    {
        Category::Sedans
    } else {
        Category::Others
    })
}

/// Lower case, the French accents of the descriptions taken away.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => 'e',
            'à' | 'â' | 'À' | 'Â' => 'a',
            'î' | 'ï' | 'Î' => 'i',
            'ô' | 'Ô' => 'o',
            'û' | 'ù' | 'ü' | 'Û' => 'u',
            'ç' | 'Ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

static VEHICLES: Mutex<Vec<Vehicle>> = Mutex::new(Vec::new());
static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The game adapter's list: kept sorted by category, then name.
pub fn set_vehicles(mut list: Vec<Vehicle>) {
    list.sort_by(|a, b| (a.category, &a.name).cmp(&(b.category, &b.name)));
    *VEHICLES.lock().unwrap_or_else(|e| e.into_inner()) = list;
    crate::touch();
}

/// The vehicles of a category.
pub(crate) fn of(category: Category) -> Vec<Vehicle> {
    VEHICLES.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|v| v.category == category).cloned().collect()
}

/// The categories that have vehicles, with their count.
pub(crate) fn categories() -> Vec<(Category, usize)> {
    let list = VEHICLES.lock().unwrap_or_else(|e| e.into_inner());
    Category::ALL.iter().map(|&c| (c, list.iter().filter(|v| v.category == c).count())).filter(|&(_, n)| n > 0).collect()
}

/// Asks the game adapter for the list (the spawner page opened with none yet).
pub(crate) fn ask() {
    if VEHICLES.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
        ASKED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Whether the menu asked for the list (once per request).
pub fn asked() -> bool {
    ASKED.swap(false, std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_from_the_games_descriptions() {
        let c = |f, d: &str, n: &str| classify(f, d, "", n);
        assert_eq!(c(0, "Supersportive italienne de luxe, reconnaissable a ses larges aerations.", "x"), Some(Category::SuperSports));
        assert_eq!(c(0, "Muscle car classique, adaptée au hors-piste grâce à une suspension surélevée.", "x"), Some(Category::Muscle));
        assert_eq!(c(0, "Pick-up populaire doté d'une suspension surélevée.", "x"), Some(Category::Pickups));
        assert_eq!(c(0, "SUV de grande taille à empattement long.", "x"), Some(Category::Suvs));
        assert_eq!(c(0, "Coupé sportif agile et moderne au design arrondi.", "x"), Some(Category::Sports));
        assert_eq!(c(0, "Coupé américain classique au style emblématique des années 1970.", "x"), Some(Category::Coupes));
        assert_eq!(c(0, "Berline compacte et moderne.", "x"), Some(Category::Sedans));
        assert_eq!(c(0, "Camionnette commerciale robuste, connue depuis les années 1970.", "x"), Some(Category::Vans));
        assert_eq!(c(0, "Camion utilitaire qui peut servir sur les chantiers.", "x"), Some(Category::Industrial));
        assert_eq!(c(0, "Semi-remorque puissant pour le transport de marchandises.", "x"), Some(Category::Trucks));
        assert_eq!(c(0, "Ambulance lourde souvent envoyée sur les lieux de graves accidents.", "x"), Some(Category::Emergency));
        assert_eq!(c(0, "Petit bus de location utilisé par des institutions.", "x"), Some(Category::Buses));
        assert_eq!(c(0, "Monster truck capable d'écraser presque tout.", "x"), Some(Category::OffRoad));
        assert_eq!(c(0, "", "voyager"), Some(Category::Others));
        assert_eq!(c(7, "Superbike très performante.", "x"), Some(Category::Motorbikes));
        assert_eq!(c(5, "", "x"), Some(Category::Helicopters));
        assert_eq!(c(10, "", "x"), Some(Category::Boats));
        assert_eq!(c(0, "", "trailerboats1"), None, "trailers left out");
        assert_eq!(c(0, "", "bus2_dmg"), None, "wrecks left out");
        assert_eq!(c(12, "", "freightcar"), None, "trains left out");
        assert_eq!(c(0, "Chariot télescopique lourd avec un bras élévateur.", "x"), Some(Category::Industrial), "a chariot is no tank");
        assert_eq!(c(0, "Pick-up musclé aux roues surdimensionnées.", "x"), Some(Category::Pickups), "musclé is no muscle car");
        assert_eq!(classify(0, "", "Camion de pompiers", "firetruk"), Some(Category::Emergency), "the name counts without a description");
        assert_eq!(classify(0, "", "Tractopelle", "x"), Some(Category::Industrial));
    }

    #[test]
    fn category_indices_round_trip() {
        for c in Category::ALL {
            assert_eq!(Category::from_index(c.index()), c);
        }
    }
}
