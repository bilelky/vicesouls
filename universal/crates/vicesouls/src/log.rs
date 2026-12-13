//! `vicesouls.log` beside the plugin: one line per event, with the time since the plugin loaded.

use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
/// How many logs of before are kept beside the new one.
const KEPT: u32 = 4;
static START: OnceLock<Instant> = OnceLock::new();

/// The folder holding this module (the plugin's own file), else the current folder.
pub fn own_dir() -> std::path::PathBuf {
    crate::natives::own_module_path().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| ".".into())
}

pub fn line(text: &str) {
    // The mod menu's clock counts from the same instant (the time on screen is the log's).
    let start = *START.get_or_init(|| {
        let at = Instant::now();
        larp_modmenu::set_clock_origin(at);
        at
    });
    let mut f = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if f.is_none() {
        // The last launches' are kept: a fault is often told after the next one.
        let dir = own_dir();
        let name = |n: u32| dir.join(if n == 0 { "vicesouls.log".to_owned() } else { format!("vicesouls.{n}.log") });
        (0..KEPT).rev().for_each(|n| drop(std::fs::rename(name(n), name(n + 1))));
        *f = std::fs::File::create(name(0)).ok();
    }
    if let Some(file) = f.as_mut() {
        let _ = writeln!(file, "{:>9.3} {text}", start.elapsed().as_secs_f64());
        let _ = file.flush();
    }
    if let Some(h) = crate::host() {
        // SAFETY: the host's log with a view of our string, valid for the call.
        unsafe { (h.log)(h.ctx, crate::vise::LOG_INFO, crate::vise::StrView::borrowed(text)) };
    }
}

/// `tracing`'s writer (the shared game logic logs with it): its lines go to the same file.
pub struct Writer;

impl std::io::Write for Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        let text = text.trim_end();
        if !text.is_empty() {
            line(text);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
