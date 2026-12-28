//! LOCAL (VICE SOULS, 28/12/2026): where the title's sun is, for the shadows our characters throw (`crate::shade` in the
//! plugin).
//!
//! The title tells no direction. VIronMan 0.2.2, read the same day, works it out of the title's clock and of its own hours of
//! sunrise and sunset: across the sky from the east to the west in half a circle that leans to the south (0.42 of its height),
//! and none of it lower than a hundredth over the ground. The same here, so that ours lies beside the title's own shadows. A ray
//! thrown at it says whether it reaches him: under a roof, or in the shade of a house, the ground has none of it to lose.

use super::*;

/// What is asked now and then only (milliseconds): the clock, the ray.
const CLOCK_EVERY: u64 = 1_000;
const RAY_EVERY: u64 = 200;
/// How long a shadow takes to come and go, walking in and out of the sun.
const FADES: f32 = 350.0;
/// The ray's length: as far as the title's own houses throw theirs on him.
const FAR: f32 = 300.0;

struct Sun {
    asked: u64,
    way: [f32; 3],
    /// How much of it there is: its height, the weather.
    light: f32,
    rays: u64,
    reaches: bool,
    /// What is shown of it.
    shown: f32,
    at: u64,
}

static SUN: std::sync::Mutex<Sun> = std::sync::Mutex::new(Sun { asked: 0, way: [0.0, 0.0, 1.0], light: 0.0, rays: 0, reaches: false, shown: 0.0, at: 0 });

/// The way to the sun at this hour, and how much of it is over the ground.
fn way(hour: f32, rises: f32, sets: f32) -> ([f32; 3], f32) {
    let (rises, sets) = if (3.0..9.0).contains(&rises) && (15.0..22.0).contains(&sets) { (rises, sets) } else { (6.0, 18.0) };
    let (s, c) = ((hour - rises) / (sets - rises) * std::f32::consts::PI).sin_cos();
    let up = 0.9075 * s;
    let light = if hour < rises || hour > sets { 0.0 } else { ((up + 0.01) / 0.15).clamp(0.0, 1.0) };
    // (Never flatter than 10 degrees: a shadow of a street's length has no edge left.)
    (norm3([c, -0.42 * s, up.max(0.18)]), light)
}

/// How much of the sun this weather lets through (`larp_modmenu::pages`' types).
fn through(weather: u32) -> f32 {
    match weather {
        // Overcast, very overcast, dark overcast, fog, then all that rains and blows.
        0xBB89_8D2D | 0x19D4_F1D9 | 0x5EBC_0DF0 | 0xD61B_DE01 => 0.15,
        0x995C_7F44 | 0xE726_79D5 | 0x54A6_9840 | 0xB677_829F | 0x7C1C_4A13 | 0x320D_0951 | 0xB17F_6111 => 0.1,
        // Light and bright overcast.
        0xCD48_9A71 | 0xBCA2_F75C => 0.45,
        _ => 1.0,
    }
}

/// The sun for one who stands at `at` (`c0`, `c1`: whom the ray passes through): the way to it and how much of it reaches him.
pub(super) fn now(c0: u64, c1: u64, at: [f32; 3], now: u64) -> [f32; 4] {
    let mut sun = SUN.lock().unwrap_or_else(|e| e.into_inner());
    if sun.asked == 0 || now.saturating_sub(sun.asked) >= CLOCK_EVERY {
        sun.asked = now.max(1);
        let whole = |n: usize| native(n, &[]).map(|r| r[0] as u32 & 0xFF);
        let hours = |n: usize| native(n, &[]).map_or(f32::NAN, |r| f32::from_bits(r[0] as u32));
        match (whole(N_CLOCK_HOURS), whole(N_CLOCK_MINUTES)) {
            (Some(h), Some(m)) if h < 24 && m < 60 => {
                let (rises, sets) = (hours(N_SUNRISE), hours(N_SUNSET));
                (sun.way, sun.light) = way(h as f32 + m as f32 / 60.0, rises, sets);
                let weather = native(N_WEATHER_NOW, &[]).map_or(0, |r| r[0] as u32);
                sun.light *= through(weather);
                static TOLD: AtomicU64 = AtomicU64::new(u64::MAX);
                if TOLD.swap(h as u64, Ordering::Relaxed) != h as u64 {
                    tracing::info!(h, m, rises, sets, weather = format_args!("{weather:#010x}"), way = ?sun.way, light = sun.light, reaches = sun.reaches, "mod menu: the sun");
                }
            }
            _ => sun.light = 0.0,
        }
    }
    if at.iter().all(|c| c.is_finite()) && now.saturating_sub(sun.rays) >= RAY_EVERY {
        sun.rays = now;
        // From over his head: what he holds and who fights him are no roof.
        let from = add3(at, sun.way, 1.6);
        sun.reaches = sun.light > 0.0 && gojo_probe(c0, c1, from, add3(from, sun.way, FAR)).is_none();
    }
    let (wanted, step) = (if sun.reaches { sun.light } else { 0.0 }, now.saturating_sub(sun.at) as f32 / FADES);
    sun.at = now;
    sun.shown += (wanted - sun.shown).clamp(-step, step);
    [sun.way[0], sun.way[1], sun.way[2], sun.shown]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_from_the_east_to_the_west_by_the_south() {
        let ([x, _, z], light) = way(6.0, 6.0, 18.0);
        assert!(x > 0.9 && z > 0.0 && light < 0.1, "at its rise it is low in the east: {x} {z} {light}");
        let ([x, y, z], light) = way(12.0, 6.0, 18.0);
        assert!(x.abs() < 1.0e-3 && y < -0.3 && z > 0.85 && light == 1.0, "at noon it is high in the south: {x} {y} {z} {light}");
        assert!(way(17.0, 6.0, 18.0).0[0] < -0.5, "then in the west");
        assert_eq!(way(23.0, 6.0, 18.0).1, 0.0, "none at night");
        // Hours that say nothing: six and eighteen.
        assert_eq!(way(9.0, f32::NAN, 0.0), way(9.0, 6.0, 18.0));
    }
}
