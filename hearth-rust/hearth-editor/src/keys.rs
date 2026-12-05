//! Keys the person changes (Settings › Controls and keys): "Ctrl+Shift+L" read and written, which command a
//! saved name means, and the next key pressed taken as a command's new keys.

use crate::palette::{Command, COMMANDS};

/// "Ctrl+Shift+L", "F11", "Del", "Q" into egui's modifiers and key; None for anything else.
pub fn parse(text: &str) -> Option<(egui::Modifiers, egui::Key)> {
    let mut m = egui::Modifiers::NONE;
    let mut key = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" => m = m | egui::Modifiers::COMMAND,
            "shift" => m = m | egui::Modifiers::SHIFT,
            "alt" => m = m | egui::Modifiers::ALT,
            "del" => key = Some(egui::Key::Delete),
            _ => key = Some(egui::Key::from_name(part).or_else(|| egui::Key::from_name(&part.to_ascii_uppercase()))?),
        }
    }
    key.map(|k| (m, k))
}

/// How keys are written: "Ctrl+Shift+L", "Del", "F11".
pub fn label(m: egui::Modifiers, k: egui::Key) -> String {
    let mut parts = Vec::new();
    if m.command || m.ctrl {
        parts.push("Ctrl".to_string());
    }
    if m.shift {
        parts.push("Shift".into());
    }
    if m.alt {
        parts.push("Alt".into());
    }
    parts.push(if k == egui::Key::Delete { "Del".into() } else { k.name().to_string() });
    parts.join("+")
}

/// The command a saved name means ("Build"), if there is one.
pub fn command_named(name: &str) -> Option<Command> {
    COMMANDS.iter().map(|c| c.0).find(|c| format!("{c:?}") == name)
}

/// A command's usual keys.
pub fn usual(c: Command) -> &'static str {
    COMMANDS.iter().find(|x| x.0 == c).map(|x| x.3).unwrap_or("")
}

/// A command's keys now: the person's, else the usual ones.
pub fn of(c: Command, mine: &std::collections::BTreeMap<String, String>) -> String {
    mine.get(&format!("{c:?}")).cloned().unwrap_or_else(|| usual(c).to_string())
}

/// Which other command has these keys now (so giving them to one takes them from the other).
pub fn taken_by(keys: &str, but: Command, mine: &std::collections::BTreeMap<String, String>) -> Option<Command> {
    let want = parse(keys)?;
    COMMANDS.iter().map(|c| c.0).filter(|c| *c != but).find(|c| parse(&of(*c, mine)) == Some(want))
}

/// Gives `c` these keys (taking them from a command that had them, which is then left with none); keys back to
/// the usual ones aren't kept as a change. What the person should be told, if anything.
pub fn give(c: Command, keys: &str, mine: &mut std::collections::BTreeMap<String, String>) -> Option<String> {
    let said = taken_by(keys, c, mine).map(|other| {
        mine.insert(format!("{other:?}"), String::new());
        format!("{keys} was {}'s; it has no keys now", crate::palette::label(other).split(" (").next().unwrap_or(""))
    });
    if keys == usual(c) {
        mine.remove(&format!("{c:?}"));
    } else {
        mine.insert(format!("{c:?}"), keys.to_string());
    }
    said
}

/// The keys pressed this frame, as a command's new keys (a key with or without Ctrl, Shift or Alt); Escape is
/// None (stop choosing).
pub fn pressed(ui: &egui::Ui) -> Option<Option<String>> {
    ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } => Some(None),
            egui::Event::Key { key, pressed: true, modifiers, .. } => Some(Some(label(*modifiers, *key))),
            _ => None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_read_write_and_move_between_commands() {
        assert_eq!(parse("Ctrl+Shift+L"), Some((egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::L)));
        assert_eq!(parse("Del"), Some((egui::Modifiers::NONE, egui::Key::Delete)));
        assert_eq!(parse("F11"), Some((egui::Modifiers::NONE, egui::Key::F11)));
        assert_eq!(parse("Ctrl+"), None);
        assert_eq!(label(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::L), "Ctrl+Shift+L");
        for (c, .., keys) in COMMANDS.iter().filter(|c| !c.3.is_empty()) {
            assert!(parse(keys).is_some(), "{c:?}'s usual keys read back: {keys}");
            assert_eq!(command_named(&format!("{c:?}")), Some(*c));
        }
        let mut mine = Default::default();
        // Build to Ctrl+J: changed. Then Ctrl+S to Build: Save loses it and says so.
        assert_eq!(give(Command::Build, "Ctrl+J", &mut mine), None);
        assert_eq!(of(Command::Build, &mine), "Ctrl+J");
        let said = give(Command::Build, "Ctrl+S", &mut mine).unwrap();
        assert!(said.contains("Save"), "{said}");
        assert_eq!(of(Command::Save, &mine), "");
        // Back to the usual: not kept as a change.
        give(Command::Build, "Ctrl+B", &mut mine);
        assert!(!mine.contains_key("Build"));
    }
}
