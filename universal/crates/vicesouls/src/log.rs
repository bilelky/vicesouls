//! `vicesouls.log` beside the plugin: one line per event, with the time since the plugin loaded.

use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
static START: OnceLock<Instant> = OnceLock::new();

/// The folder holding this module (the plugin's own file), else the current folder.
pub fn own_dir() -> std::path::PathBuf {
    crate::natives::own_module_path().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| ".".into())
}

pub fn line(text: &str) {
    let start = *START.get_or_init(Instant::now);
    let mut f = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if f.is_none() {
        *f = std::fs::File::create(own_dir().join("vicesouls.log")).ok();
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
