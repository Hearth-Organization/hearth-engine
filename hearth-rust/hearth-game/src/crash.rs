//! Crash reports (O3DE's CrashHandler and CrashReporting): when a game or the editor stops unexpectedly, what
//! happened is written to a report file, and the next start can show it once (so it can be sent with Send logs).
//!
//! Two kinds are caught: a panic (Rust's own: the message, where, which thread and the steps that led there), and
//! a crash from outside Rust's checks (a graphics driver or other library touching memory it shouldn't, an abort):
//! the signal and what the game is, written with only what's safe at that moment.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::OnceLock;

static WHERE: OnceLock<PathBuf> = OnceLock::new();
static ABOUT: OnceLock<std::sync::Mutex<String>> = OnceLock::new();
static PROGRAM: OnceLock<std::sync::Mutex<String>> = OnceLock::new();
/// A panic's report is written; the abort that may follow doesn't write a second, emptier one.
static PANIC_WRITTEN: AtomicBool = AtomicBool::new(false);

fn text_of(m: &OnceLock<std::sync::Mutex<String>>) -> String {
    m.get().and_then(|m| m.lock().ok().map(|s| s.clone())).unwrap_or_default()
}

fn set_text(m: &OnceLock<std::sync::Mutex<String>>, text: String) {
    if let Ok(mut s) = m.get_or_init(|| std::sync::Mutex::new(String::new())).lock() {
        *s = text;
    }
    #[cfg(unix)]
    native::prepare();
}

/// `HEARTH_CRASH_DIR`, else `$XDG_STATE_HOME/hearth-engine/crashes`, else `~/.local/state/hearth-engine/crashes`.
pub fn default_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("HEARTH_CRASH_DIR") {
        return PathBuf::from(p);
    }
    state_dir().join("hearth-engine").join("crashes")
}

/// Where a game's own reports go: `$XDG_STATE_HOME/<the game>/crashes` (`HEARTH_CRASH_DIR` wins).
pub fn game_dir(title: &str) -> PathBuf {
    if let Some(p) = std::env::var_os("HEARTH_CRASH_DIR") {
        return PathBuf::from(p);
    }
    let name: String = title.chars().map(|c| if c.is_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '-' }).collect();
    let name = name.trim_matches('-');
    state_dir().join(if name.is_empty() { "hearth-game" } else { name }).join("crashes")
}

fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))).unwrap_or_else(|| PathBuf::from("."))
}

/// What goes at the top of a report (the graphics card, what was open).
pub fn set_about(text: impl Into<String>) {
    set_text(&ABOUT, text.into());
}

/// What stopped, for the report's first line ("Hearth Engine editor 1.1.0", "Noclip Protocol").
pub fn set_program(text: impl Into<String>) {
    set_text(&PROGRAM, text.into());
}

fn program() -> String {
    let p = text_of(&PROGRAM);
    if p.is_empty() {
        format!("A Hearth Engine game ({})", env!("CARGO_PKG_VERSION"))
    } else {
        p
    }
}

/// Writes a report when anything panics (after the usual message), or crashes outside Rust's checks.
pub fn install(dir: &Path) {
    let _ = WHERE.set(dir.to_path_buf());
    let _ = std::fs::create_dir_all(dir);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "(no message)".into());
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let trace = std::backtrace::Backtrace::force_capture();
        if let Some(d) = WHERE.get() {
            if write_report(d, &what, &at, &thread, &trace.to_string()).is_ok() {
                PANIC_WRITTEN.store(true, Ordering::SeqCst);
            }
        }
    }));
    #[cfg(unix)]
    native::install();
}

pub fn write_report(dir: &Path, what: &str, at: &str, thread: &str, trace: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let about = text_of(&ABOUT);
    let text = format!("{} stopped unexpectedly.\n\nWhat happened: {what}\nWhere: {at}\nThread: {thread}\n{about}\n\nThe steps that led there:\n{trace}\n", program());
    let p = dir.join(format!("crash-{}-{:03}.txt", now.as_secs(), now.subsec_millis()));
    hearth_save::write_atomic(&p, text.as_bytes()).map_err(std::io::Error::other)?;
    Ok(p)
}

/// The newest report the person hasn't seen yet.
pub fn unseen(dir: &Path) -> Option<(PathBuf, String)> {
    let mut reports: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("crash-") && n.to_string_lossy().ends_with(".txt")))
        .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
        .collect();
    reports.sort();
    let (_, newest) = reports.pop()?;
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

/// Crashes outside Rust's checks: a signal handler that writes a short report with nothing but `open`, `write`
/// and `close` (all that's safe in one), then lets the crash go on as before (Rust's own handler or the default).
#[cfg(unix)]
mod native {
    use super::*;

    const SIGNALS: [(libc::c_int, &str); 5] = [
        (libc::SIGSEGV, "SIGSEGV: it touched memory it shouldn't have (often a graphics driver or a library)"),
        (libc::SIGBUS, "SIGBUS: it read memory that wasn't there (a file changed underneath it, or a driver)"),
        (libc::SIGILL, "SIGILL: the processor was given an instruction it can't run"),
        (libc::SIGFPE, "SIGFPE: a sum the processor can't do (a whole number divided by zero)"),
        (libc::SIGABRT, "SIGABRT: something gave up and stopped the program (a library's own check failed)"),
    ];

    /// The report's start and the file to write, made ahead of time (nothing can be built in the handler).
    struct Ready {
        path: std::ffi::CString,
        head: Vec<u8>,
    }

    static READY: AtomicPtr<Ready> = AtomicPtr::new(std::ptr::null_mut());
    static OLD: OnceLock<Vec<(libc::c_int, libc::sigaction)>> = OnceLock::new();

    pub(super) fn prepare() {
        let Some(dir) = WHERE.get() else { return };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        // Named by when the game started; `unseen` goes by when it was written.
        let path = dir.join(format!("crash-{}-native-{}.txt", now.as_secs(), std::process::id()));
        let Ok(path) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return };
        let about = text_of(&ABOUT);
        let head = format!("{} stopped unexpectedly.\n\n{about}\n\nWhat happened: ", program()).into_bytes();
        // The old one is left (a few bytes, once per change), so a handler running right now never reads freed memory.
        READY.store(Box::into_raw(Box::new(Ready { path, head })), Ordering::SeqCst);
    }

    fn write_all(fd: libc::c_int, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            // SAFETY: fd is open and bytes is a live slice; write(2) is async-signal-safe.
            let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
            if n <= 0 {
                return;
            }
            bytes = &bytes[n as usize..];
        }
    }

    extern "C" fn on_signal(sig: libc::c_int) {
        let ready = READY.load(Ordering::SeqCst);
        if !ready.is_null() && !PANIC_WRITTEN.load(Ordering::SeqCst) {
            // SAFETY: `ready` points at a Ready that is never freed.
            let r = unsafe { &*ready };
            // SAFETY: open/close are async-signal-safe; the path is a valid C string.
            let fd = unsafe { libc::open(r.path.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_CLOEXEC, 0o644) };
            if fd >= 0 {
                write_all(fd, &r.head);
                let what = SIGNALS.iter().find(|(s, _)| *s == sig).map(|(_, t)| *t).unwrap_or("a signal");
                write_all(fd, what.as_bytes());
                write_all(fd, b"\n\nThe steps that led there aren't known for this kind of crash. Send logs (Help) with this report.\n");
                // SAFETY: fd was opened above.
                unsafe { libc::close(fd) };
            }
        }
        // Then what would have happened anyway: the handler that was there before (Rust's, which tells a stack
        // overflow apart), or the default. It runs as this handler returns (the fault happens again) or from raise.
        if let Some(old) = OLD.get().and_then(|o| o.iter().find(|(s, _)| *s == sig)) {
            // SAFETY: restoring a sigaction we read earlier; sigaction and raise are async-signal-safe.
            unsafe {
                libc::sigaction(sig, &old.1, std::ptr::null_mut());
                libc::raise(sig);
            }
        }
    }

    pub(super) fn install() {
        prepare();
        let mut old = Vec::new();
        for (sig, _) in SIGNALS {
            // SAFETY: a zeroed sigaction is valid to fill; the handler is an extern "C" fn taking the signal.
            unsafe {
                let mut act: libc::sigaction = std::mem::zeroed();
                act.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                // On the thread's spare stack (Rust gives each thread one), so even a stack overflow is reported.
                act.sa_flags = libc::SA_ONSTACK;
                libc::sigemptyset(&mut act.sa_mask);
                let mut before: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, &act, &mut before) == 0 {
                    old.push((sig, before));
                }
            }
        }
        let _ = OLD.set(old);
    }
}
