//! The crash screen: when the editor or game panics, what happened is written to a report file; the next time the
//! editor starts it says so and shows the report (so it can be sent with Send logs).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static WHERE: OnceLock<PathBuf> = OnceLock::new();
static ABOUT: OnceLock<std::sync::Mutex<String>> = OnceLock::new();

/// `HEARTH_CRASH_DIR`, else `$XDG_STATE_HOME/hearth-engine/crashes`, else `~/.local/state/hearth-engine/crashes`.
pub fn default_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("HEARTH_CRASH_DIR") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))).unwrap_or_else(|| PathBuf::from("."));
    base.join("hearth-engine").join("crashes")
}

/// What goes at the top of a report (the graphics card, what was open).
pub fn set_about(text: impl Into<String>) {
    let m = ABOUT.get_or_init(|| std::sync::Mutex::new(String::new()));
    if let Ok(mut s) = m.lock() {
        *s = text.into();
    }
}

/// Writes a report when anything panics (after the usual message).
pub fn install(dir: &Path) {
    let _ = WHERE.set(dir.to_path_buf());
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "(no message)".into());
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let trace = std::backtrace::Backtrace::force_capture();
        if let Some(d) = WHERE.get() {
            let _ = write_report(d, &what, &at, &thread, &trace.to_string());
        }
    }));
}

pub fn write_report(dir: &Path, what: &str, at: &str, thread: &str, trace: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let about = ABOUT.get().and_then(|m| m.lock().ok().map(|s| s.clone())).unwrap_or_default();
    let text = format!(
        "Hearth Engine editor {} stopped unexpectedly.\n\nWhat happened: {what}\nWhere: {at}\nThread: {thread}\n{about}\n\nThe steps that led there:\n{trace}\n",
        env!("CARGO_PKG_VERSION")
    );
    let p = dir.join(format!("crash-{secs}.txt"));
    hearth_save::write_atomic(&p, text.as_bytes()).map_err(std::io::Error::other)?;
    Ok(p)
}

/// The newest report the person hasn't seen yet.
pub fn unseen(dir: &Path) -> Option<(PathBuf, String)> {
    let mut reports: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("crash-") && n.to_string_lossy().ends_with(".txt"))).collect();
    reports.sort();
    let newest = reports.pop()?;
    let seen = std::fs::read_to_string(dir.join("seen")).unwrap_or_default();
    let name = newest.file_name()?.to_string_lossy().into_owned();
    if seen.trim() == name {
        return None;
    }
    let text = std::fs::read_to_string(&newest).ok()?;
    Some((newest, text))
}

/// Remembers that the newest report was shown (the report itself is kept).
pub fn mark_seen(report: &Path) {
    if let (Some(dir), Some(name)) = (report.parent(), report.file_name()) {
        let _ = std::fs::write(dir.join("seen"), name.to_string_lossy().as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_is_shown_once_and_kept() {
        let d = std::env::temp_dir().join(format!("hearth-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(unseen(&d).is_none());
        set_about("Graphics: test card");
        let p = write_report(&d, "the door had no hinge", "src/door.rs:12", "main", "  0: door::open").unwrap();
        let (q, text) = unseen(&d).unwrap();
        assert_eq!(p, q);
        assert!(text.contains("the door had no hinge") && text.contains("src/door.rs:12") && text.contains("test card"));
        mark_seen(&q);
        assert!(unseen(&d).is_none());
        assert!(p.exists(), "the report is kept");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_panic_writes_a_report() {
        let d = std::env::temp_dir().join(format!("hearth-crash-hook-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        install(&d);
        let r = std::thread::Builder::new().name("worker".into()).spawn(|| panic!("a test crash")).unwrap().join();
        assert!(r.is_err());
        let (_, text) = unseen(&d).expect("a report was written");
        assert!(text.contains("a test crash") && text.contains("worker"), "{text}");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
