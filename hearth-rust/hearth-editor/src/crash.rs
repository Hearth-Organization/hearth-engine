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
