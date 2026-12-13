//! LOCAL (VICE SOULS, 12/12/2026): what our own code costs, and the frames the game shows meanwhile. Sums since the last
//! [`line`], a ring of the last frames' times; nothing is allocated, a few atomics a frame. `LARP_MOD_PERF=0` takes it
//! away. Each part is counted alone: [`Part::Goku`] holds the natives, the runtime and the effects it calls.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Part {
    /// GOKU's whole pass on the title's script thread.
    Goku,
    /// Every native of the title we call (GOKU's and the menu's others).
    Natives,
    /// The combat runtime, through the plugin's door.
    Runtime,
    /// The effects' particles.
    Effects,
    /// The clip read, blended and set on the drawing.
    Pose,
    /// Our part of a present (the menu, the crosshair, his model over the picture).
    Present,
    /// Our drawing in the title's scene, as it is recorded (the plugin: at the upscaler's call).
    Scene,
}

const PARTS: usize = 7;
const NAMES: [&str; PARTS] = ["goku", "natives", "runtime", "effects", "pose", "present", "scene"];
const FRAMES: usize = 2_048;

static SUM_NS: [AtomicU64; PARTS] = [const { AtomicU64::new(0) }; PARTS];
static MOST_NS: [AtomicU64; PARTS] = [const { AtomicU64::new(0) }; PARTS];
static CALLS: [AtomicU64; PARTS] = [const { AtomicU64::new(0) }; PARTS];
static TIMES_US: [AtomicU32; FRAMES] = [const { AtomicU32::new(0) }; FRAMES];
static SHOWN: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
static SAID: AtomicU64 = AtomicU64::new(0);
static ON: AtomicU8 = AtomicU8::new(2);

pub fn on() -> bool {
    match ON.load(Ordering::Relaxed) {
        2 => {
            let on = std::env::var("LARP_MOD_PERF").map_or(true, |v| v.trim() != "0");
            ON.store(u8::from(on), Ordering::Relaxed);
            on
        }
        v => v == 1,
    }
}

fn clock() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// Counted until dropped.
pub struct Timed(Option<(Part, Instant)>);

pub fn time(part: Part) -> Timed {
    Timed(on().then(|| (part, Instant::now())))
}

impl Drop for Timed {
    fn drop(&mut self) {
        if let Some((part, began)) = self.0 {
            let ns = began.elapsed().as_nanos() as u64;
            SUM_NS[part as usize].fetch_add(ns, Ordering::Relaxed);
            MOST_NS[part as usize].fetch_max(ns, Ordering::Relaxed);
            CALLS[part as usize].fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// The game shows a frame; how long after the last one, in milliseconds.
pub fn frame() -> Option<f32> {
    if !on() {
        return None;
    }
    let now = clock();
    let was = LAST.swap(now, Ordering::Relaxed);
    if was == 0 {
        return None;
    }
    let i = SHOWN.fetch_add(1, Ordering::Relaxed) as usize % FRAMES;
    TIMES_US[i].store(((now - was) / 1_000).min(u64::from(u32::MAX)) as u32, Ordering::Relaxed);
    Some((now - was) as f32 / 1.0e6)
}

/// What `us` (frame times) say: frames a second, mean, median, 95 %, 99 % (milliseconds), frames a second of the worst
/// hundredth.
pub fn digest(us: &mut [u32]) -> Option<[f32; 6]> {
    if us.is_empty() {
        return None;
    }
    us.sort_unstable();
    let sum: u64 = us.iter().map(|&t| u64::from(t)).sum();
    let mean = sum as f32 / us.len() as f32 / 1_000.0;
    let at = |p: f32| us[((us.len() as f32 * p).ceil() as usize).clamp(1, us.len()) - 1] as f32 / 1_000.0;
    let worst = &us[us.len() - us.len().div_ceil(100)..];
    let low = worst.iter().map(|&t| u64::from(t)).sum::<u64>() as f32 / worst.len() as f32;
    Some([1_000.0 / mean.max(1e-3), mean, at(0.5), at(0.95), at(0.99), 1.0e6 / low.max(1.0)])
}

/// Every `every_ms`, what there is to say since the last time; `doing` what he is at.
pub fn line(every_ms: u64, doing: &str) -> Option<String> {
    use std::fmt::Write;
    if !on() {
        return None;
    }
    let now = clock() / 1_000_000;
    let since = SAID.load(Ordering::Relaxed);
    if since == 0 || now < since + every_ms {
        if since == 0 {
            SAID.store(now.max(1), Ordering::Relaxed);
        }
        return None;
    }
    SAID.store(now, Ordering::Relaxed);
    let n = (SHOWN.swap(0, Ordering::Relaxed) as usize).min(FRAMES);
    let mut us: Vec<u32> = TIMES_US[..n].iter().map(|t| t.load(Ordering::Relaxed)).collect();
    let mut s = format!("{doing}:");
    if let Some([fps, mean, half, p95, p99, low]) = digest(&mut us) {
        let _ = write!(s, " {fps:.1} fps, frame {mean:.1} ms (p50 {half:.1}, p95 {p95:.1}, p99 {p99:.1}), 1% low {low:.1} fps;");
    }
    let shown = n.max(1) as f32;
    for i in 0..PARTS {
        let (sum, most, calls) = (SUM_NS[i].swap(0, Ordering::Relaxed), MOST_NS[i].swap(0, Ordering::Relaxed), CALLS[i].swap(0, Ordering::Relaxed));
        if calls > 0 {
            let _ = write!(s, " {} {:.3} ms/frame ({calls} calls, most {:.2} ms);", NAMES[i], sum as f32 / 1.0e6 / shown, most as f32 / 1.0e6);
        }
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_digest() {
        // 99 frames of 20 ms and one of 100.
        let mut us = vec![20_000u32; 99];
        us.insert(40, 100_000);
        let [fps, mean, half, p95, p99, low] = digest(&mut us).unwrap();
        assert!((mean - 20.8).abs() < 0.01 && (fps - 48.08).abs() < 0.01);
        assert_eq!((half, p95, p99), (20.0, 20.0, 20.0));
        assert!((low - 10.0).abs() < 0.01);
        assert!(digest(&mut []).is_none());
    }

    #[test]
    fn a_line_says_the_parts_since_the_last() {
        assert!(line(0, "x").is_none(), "the first only starts the clock");
        drop(time(Part::Runtime));
        frame();
        frame();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let s = line(1, "FIGHT").unwrap();
        assert!(s.starts_with("FIGHT:") && s.contains("fps") && s.contains("runtime") && !s.contains("pose"), "{s}");
    }
}
