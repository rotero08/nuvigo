//! What happened, for the terminal and for log.txt, which helps when something does not work.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static KEPT: OnceLock<(Mutex<File>, Instant)> = OnceLock::new();
static QUIET: AtomicBool = AtomicBool::new(false);

/// Starts a new file. The one of the run before stays next to it.
pub fn keep(file: &Path) {
    let _ = std::fs::rename(file, file.with_extension("old.txt"));
    if let Ok(new) = File::create(file) {
        let _ = KEPT.set((Mutex::new(new), Instant::now()));
        crate::log!("nuvio-memento {} on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    }
}

/// For commands that print their own answer.
pub fn quiet() {
    QUIET.store(true, Ordering::Relaxed);
}

/// People share logs, so the name of their home folder stays out.
pub fn without_home(text: &str) -> String {
    match dirs::home_dir().filter(|h| h.parent().is_some()) {
        Some(home) => text.replace(&*home.to_string_lossy(), "~"),
        None => text.into(),
    }
}

pub fn write(text: &str) {
    if !QUIET.load(Ordering::Relaxed) {
        // Without a terminal on Windows there is nowhere to print, which is fine.
        let _ = writeln!(std::io::stderr(), "{text}");
    }
    if let Some((file, start)) = KEPT.get()
        && let Ok(mut file) = file.lock()
    {
        let _ = writeln!(file, "{:9.2} {}", start.elapsed().as_secs_f64(), without_home(text));
    }
}

#[macro_export]
macro_rules! log {
    ($($text:tt)*) => { $crate::log::write(&format!($($text)*)) };
}
