//! The crash screen: when the editor or a game panics or crashes, what happened is written to a report file
//! (hearth-game::crash, shared with games); the next time the editor starts it says so and shows the report (so it
//! can be sent with Send logs).

use std::path::Path;

pub use hearth_game::crash::{default_dir, mark_seen, set_about, unseen, write_report};

/// Writes a report when the editor panics or crashes.
pub fn install(dir: &Path) {
    hearth_game::crash::set_program(format!("Hearth Engine editor {}", env!("CARGO_PKG_VERSION")));
    hearth_game::crash::install(dir);
}

static GRAPHICS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static DOING: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn tell() {
    let g = GRAPHICS.lock().map(|s| s.clone()).unwrap_or_default();
    let d = DOING.lock().map(|s| s.clone()).unwrap_or_default();
    set_about(if d.is_empty() { g } else { format!("{g}\nDoing: {d}") });
}

/// The graphics card, for the top of a report.
pub fn set_graphics(text: impl Into<String>) {
    if let Ok(mut g) = GRAPHICS.lock() {
        *g = text.into();
    }
    tell();
}

/// What the editor is doing ("entering Play", "saving the level"): a report says it, and the crash screen too.
pub fn doing(what: &str) {
    if let Ok(mut d) = DOING.lock() {
        if *d == what {
            return;
        }
        *d = what.to_string();
    }
    tell();
}

/// Where Send logs sends to: Hearth's log service (the same one Hearth OS's Send logs uses). It keeps a report for
/// 14 days under a code the owner can look up.
pub const SERVICE: &str = "https://hearth-counter.game305-cl.workers.dev";

/// A note for a header: one line, at most 1000 bytes, anything unusual escaped.
pub fn header_note(note: &str) -> String {
    let mut n = note.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.len() > 1000 {
        let mut c = 1000;
        while !n.is_char_boundary(c) {
            c -= 1;
        }
        n.truncate(c);
    }
    n.bytes().map(|b| if b.is_ascii_alphanumeric() || b" -_.~!*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Sends a crash report with the person's note (only when they press Send). Gives the code it's kept under.
pub fn send(report: &Path, note: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(report).map_err(|e| format!("can't read the report: {e}"))?;
    let text: String = text.chars().take(400_000).collect();
    let tmp = std::env::temp_dir().join(format!("hearth-engine-send-{}.txt", std::process::id()));
    std::fs::write(&tmp, &text).map_err(|e| e.to_string())?;
    let (ver, kind, note_h) = (format!("X-Hearth-Version: Hearth Engine {}", env!("CARGO_PKG_VERSION")), "X-Hearth-Kind: engine-crash".to_string(), format!("X-Hearth-Note: {}", header_note(note)));
    let mut args = vec!["-sS".to_string(), "-m".into(), "60".into(), "-X".into(), "POST".into(), "-H".into(), "Content-Type: text/plain; charset=utf-8".into(), "-H".into(), ver, "-H".into(), kind];
    if !note.trim().is_empty() {
        args.extend(["-H".to_string(), note_h]);
    }
    args.extend(["--data-binary".to_string(), format!("@{}", tmp.display()), format!("{SERVICE}/v1/logs")]);
    let out = std::process::Command::new("curl").args(&args).output();
    let _ = std::fs::remove_file(&tmp);
    let out = out.map_err(|e| format!("couldn't send (curl: {e}); the report is still kept"))?;
    let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or(serde_json::Value::Null);
    reply["code"].as_str().map(str::to_string).ok_or_else(|| {
        format!("sending didn't work{}; check the internet connection and try again (the report is kept)", reply["error"].as_str().map(|e| format!(" ({e})")).unwrap_or_default())
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_note_fits_in_a_header() {
        assert_eq!(super::header_note("  Game\nfroze  "), "Game froze");
        assert_eq!(super::header_note("é:"), "%C3%A9%3A");
        assert!(super::header_note(&"x".repeat(2000)).len() <= 1000);
        assert!(super::send(std::path::Path::new("/nowhere/report.txt"), "").unwrap_err().contains("can't read"));
    }
}
