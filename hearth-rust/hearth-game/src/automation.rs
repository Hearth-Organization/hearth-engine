//! Running a game from outside it (Iron Horizon's built-in automation): console lines over the remote console
//! (`remote`), plus `log` (what the game said lately, a problem repeated a thousand times folded into one line) and
//! `screenshot` (the next frame's picture saved as a PNG). Repeats are folded for anyone watching too: the first one,
//! then a line at 10, 100 and 1000 times.

use std::path::PathBuf;

use hearth_world::World;

/// One thing the game said, and how often.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub text: String,
    pub count: u64,
    /// Seconds since the game started: the first and the latest time.
    pub first: f64,
    pub last: f64,
}

/// What the game said lately (a world resource), repeats folded.
#[derive(Clone, Debug, Default)]
pub struct NoteLog {
    pub entries: Vec<LogEntry>,
}

/// The most kept.
pub const KEPT: usize = 500;

impl NoteLog {
    /// Adds a note; gives how many times it's been said now (1: new). A repeat of one of the last 50 is folded into it
    /// (and moved to the end, as the latest).
    pub fn add(&mut self, text: &str, now: f64) -> u64 {
        let from = self.entries.len().saturating_sub(50);
        if let Some(i) = self.entries[from..].iter().position(|e| e.text == text).map(|i| i + from) {
            let mut e = self.entries.remove(i);
            e.count += 1;
            e.last = now;
            let n = e.count;
            self.entries.push(e);
            return n;
        }
        self.entries.push(LogEntry { text: text.to_string(), count: 1, first: now, last: now });
        if self.entries.len() > KEPT {
            let extra = self.entries.len() - KEPT;
            self.entries.drain(..extra);
        }
        1
    }

    /// The last `n`, newest last: "text" or "text (x37, first at 12.0 s)".
    pub fn lines(&self, n: usize) -> Vec<String> {
        let from = self.entries.len().saturating_sub(n);
        self.entries[from..].iter().map(|e| if e.count > 1 { format!("{} (x{}, first at {:.1} s)", e.text, e.count, e.first) } else { e.text.clone() }).collect()
    }
}

/// Whether a repeat is passed on to watchers: the first time, then at 10, 100, 1000 ...
pub fn worth_telling(count: u64) -> bool {
    let mut n = count;
    while n >= 10 && n.is_multiple_of(10) {
        n /= 10;
    }
    n == 1
}

/// A screenshot asked for (`screenshot` in the console): the window saves its next picture there.
#[derive(Clone, Debug, Default)]
pub struct ScreenshotRequest(pub Option<PathBuf>);

/// Where a screenshot goes when no file is named.
pub fn default_shot() -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    std::env::temp_dir().join("hearth-shots").join(format!("shot-{stamp}.png"))
}

/// The console's `log` and `screenshot` (Console::default adds them).
pub fn add_commands(c: &mut crate::console::Console) {
    c.command("log", "log [N]: the last N things the game said (20), a problem repeated many times on one line", |w, words| {
        let n = words.first().and_then(|s| s.parse().ok()).unwrap_or(20usize).clamp(1, KEPT);
        let lines = w.resource::<NoteLog>().map(|l| l.lines(n)).unwrap_or_default();
        if lines.is_empty() { "nothing said yet".into() } else { lines.join("\n") }
    });
    c.command("screenshot", "screenshot [FILE.png]: saves the next frame's picture (says where)", |w: &mut World, words| {
        let path = words.first().map(PathBuf::from).unwrap_or_else(default_shot);
        let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) { path } else { path.with_extension("png") };
        w.insert_resource(ScreenshotRequest(Some(path.clone())));
        format!("saving the next frame to {}", path.display())
    });
}

/// Saves a picture (RGBA rows, top first) where a screenshot was asked for.
pub fn save_png(path: &std::path::Path, width: u32, height: u32, rgba: Vec<u8>) -> Result<PathBuf, String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    }
    let img = image::RgbaImage::from_raw(width, height, rgba).ok_or("the picture came back the wrong size")?;
    img.save(path).map_err(|e| format!("can't save {}: {e}", path.display()))?;
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_repeated_a_thousand_times_is_one_line() {
        let mut l = NoteLog::default();
        assert_eq!(l.add("rail 7 has no next piece", 1.0), 1);
        l.add("loaded the level", 1.5);
        for i in 0..999 {
            l.add("rail 7 has no next piece", 2.0 + i as f64);
        }
        let lines = l.lines(20);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[1], "rail 7 has no next piece (x1000, first at 1.0 s)", "the latest last");
        assert_eq!(lines[0], "loaded the level");
        assert!(worth_telling(1) && worth_telling(10) && worth_telling(100) && worth_telling(1000));
        assert!(!worth_telling(2) && !worth_telling(11) && !worth_telling(110) && !worth_telling(999));
        for i in 0..(KEPT + 40) {
            l.add(&format!("note {i}"), 0.0);
        }
        assert_eq!(l.entries.len(), KEPT, "the oldest go");
    }

    #[test]
    fn the_console_gives_the_log_and_asks_for_a_screenshot() {
        let mut w = World::new();
        w.insert_resource(crate::console::Console::default());
        let mut l = NoteLog::default();
        l.add("hello", 0.0);
        l.add("hello", 1.0);
        w.insert_resource(l);
        assert_eq!(crate::console::run(&mut w, "log"), "hello (x2, first at 0.0 s)");
        let said = crate::console::run(&mut w, "screenshot /tmp/hearth-shot-test");
        assert!(said.contains("/tmp/hearth-shot-test.png"), "{said}");
        assert_eq!(w.resource::<ScreenshotRequest>().and_then(|r| r.0.clone()), Some(PathBuf::from("/tmp/hearth-shot-test.png")));
        let p = save_png(&std::env::temp_dir().join(format!("hearth-auto-{}/a.png", std::process::id())), 2, 2, vec![200; 16]).unwrap();
        assert!(p.is_file());
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}
