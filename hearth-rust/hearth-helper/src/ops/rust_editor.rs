//! The Rust editor (`hearth-editor`, installed as `hearth-engine-rust-editor`): found by its program, started on the
//! game's latest level, and driven through its own link (hearth-editor's bridge.rs: `<game>/user/ClaudeBridge/
//! session.json` with `"kind": "rust"`, its port and token; one JSON line in, one back). The C++ editor is driven
//! through Python as before; everything the helper does with "the editor" works with either.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::ctx::p;
use crate::util::*;

/// The Rust editor's program names (built, and as the .deb installs it).
pub const PROGRAMS: [&str; 2] = ["hearth-editor", "hearth-engine-rust-editor"];

/// What the helper may ask the Rust editor to do (its bridge's ops), and which of Hearth Settings › Claude's
/// switches each one needs.
pub const OPS: [(&str, &str); 17] = [
    ("level", "readLogs"),
    ("selection", "readLogs"),
    ("find", "readLogs"),
    ("screenshot", "readLogs"),
    ("console", "readLogs"),
    ("open_level", "editLevels"),
    ("save_level", "editLevels"),
    ("select", "editLevels"),
    ("place", "editLevels"),
    ("move", "editLevels"),
    ("open_tool", "editLevels"),
    ("keep", "editLevels"),
    // Live parts: Rust game code Claude writes (all of a part's src/lib.rs in "code"), built on its own and swapped in
    // while playing; `parts` says how each build went and what the parts said.
    ("parts", "readLogs"),
    ("part_write", "editLevels"),
    ("play", "buildAndPlay"),
    ("stop", "buildAndPlay"),
    // Let Claude drive (the person turns it on in the Play menu): hold controls for some seconds, and look.
    ("drive", "buildAndPlay"),
];

/// The Rust editors open on this game: their program, and the game's folder in their level's path or as where they
/// were started.
pub fn processes() -> Vec<(i32, Vec<String>)> {
    let me = std::fs::canonicalize(&p().project).unwrap_or_else(|_| p().project.clone());
    PROGRAMS
        .iter()
        .flat_map(|name| find_processes(name))
        .filter(|(_, a)| PROGRAMS.contains(&basename(&a[0]).as_str()))
        .filter(|(pid, a)| belongs_to(&me, *pid, a))
        .collect()
}

fn belongs_to(project: &Path, pid: i32, args: &[String]) -> bool {
    if let Some(level) = args.get(1) {
        let level = std::fs::canonicalize(level).unwrap_or_else(|_| PathBuf::from(level));
        return level.starts_with(project);
    }
    std::fs::read_link(format!("/proc/{pid}/cwd")).map(|cwd| std::fs::canonicalize(&cwd).unwrap_or(cwd) == project).unwrap_or(false)
}

/// The Rust editor's link for this game, if one is open: (port, token). Only a session marked `"kind": "rust"` whose
/// heartbeat is fresh (the editor writes it every 2 seconds).
pub fn session() -> Option<(u16, String)> {
    let folder = &p().bridge;
    session_in(folder, now())
}

pub fn session_in(folder: &Path, now: f64) -> Option<(u16, String)> {
    let s: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("session.json")).ok()?).ok()?;
    if s["kind"].as_str() != Some("rust") {
        return None;
    }
    let beat: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("heartbeat.json")).ok()?).ok()?;
    if now - beat["time"].as_f64().unwrap_or(0.0) > 10.0 {
        return None;
    }
    Some((u16::try_from(s["port"].as_u64()?).ok()?, s["token"].as_str()?.to_string()))
}

/// One request to the Rust editor: its answer (`{"ok", "output", "error"}`), or why it couldn't be asked.
pub fn request(op: &str, fields: &Value) -> Result<Value, String> {
    let (port, token) = session().ok_or("the Rust editor isn't open on this game")?;
    ask(port, &token, op, fields)
}

pub fn ask(port: u16, token: &str, op: &str, fields: &Value) -> Result<Value, String> {
    let mut line = match fields {
        Value::Object(m) => Value::Object(m.clone()),
        _ => json!({}),
    };
    line["op"] = json!(op);
    line["token"] = json!(token);
    line["id"] = json!(1);
    let stream = TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(3)).map_err(|e| format!("can't reach the Rust editor: {e}"))?;
    // The editor answers within its minute (bridge.rs), or says it couldn't.
    stream.set_read_timeout(Some(Duration::from_secs(70))).map_err(|e| e.to_string())?;
    let mut out = stream.try_clone().map_err(|e| e.to_string())?;
    out.write_all((line.to_string() + "\n").as_bytes()).map_err(|e| format!("can't ask the Rust editor: {e}"))?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).map_err(|e| format!("the Rust editor didn't answer: {e}"))?;
    serde_json::from_str(reply.trim()).map_err(|e| format!("the Rust editor's answer isn't JSON: {e}"))
}

/// The Rust editor's program here, if it's installed: HEARTH_RUST_EDITOR, then the .deb's command, then a build's.
pub fn program() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("HEARTH_RUST_EDITOR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(v));
    }
    which("hearth-engine-rust-editor").or_else(|| which("hearth-editor")).or_else(|| {
        let opt = PathBuf::from("/opt/hearth-engine-rust/bin/hearth-editor");
        opt.is_file().then_some(opt)
    })
}

/// The game's level the Rust editor opens: the one named (its file's name without `.json`, as the editor's own
/// open_level finds it), else the one changed last. A level is a JSON file with a `format` number and `entities`
/// (hearth-game's serialize), not a prefab (`.prefab.json`), outside the game's build, cache and user folders.
pub fn level_to_open(project: &Path, name: &str) -> Option<PathBuf> {
    let mut found: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
    let mut stack = vec![(project.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let file = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if depth < 6 && !file.starts_with('.') && !["build", "Cache", "user", "target", "node_modules"].contains(&file.as_str()) {
                    stack.push((path, depth + 1));
                }
            } else if file.ends_with(".json") && !file.ends_with(".prefab.json") && file != "project.json" && is_level(&path) {
                let when = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                found.push((path, when));
            }
        }
    }
    let wanted = name.trim();
    if !wanted.is_empty() {
        let stem = |p: &Path| p.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        return found.into_iter().find(|(p, _)| stem(p) == wanted).map(|(p, _)| p);
    }
    found.into_iter().max_by_key(|(_, t)| *t).map(|(p, _)| p)
}

fn is_level(p: &Path) -> bool {
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_some_and(|v| v["format"].as_u64().is_some() && v.get("entities").is_some())
}

/// `editor` {"do": one of OPS, and that op's fields}: asks the Rust editor open on this game. With the C++ editor
/// open, says to use its own ops (Python through engine_python).
pub fn op_editor(args: &Value) -> Value {
    let what = text(args, "do");
    if !OPS.iter().any(|(o, _)| *o == what) {
        return err(format!("'do' is one of: {}", OPS.iter().map(|(o, _)| *o).collect::<Vec<_>>().join(", ")));
    }
    if let Some(key) = OPS.iter().find(|(o, _)| *o == what).map(|(_, k)| *k) {
        if !setting_bool("claude", key, true) {
            return err(format!("Hearth Settings › Claude: '{key}' is off"));
        }
    }
    let mut fields = args.clone();
    if let Some(m) = fields.as_object_mut() {
        m.remove("do");
    }
    match request(&what, &fields) {
        Ok(v) => v,
        Err(e) => err(if crate::util::editor_processes().is_empty() { format!("{e} (start it with editor_start)") } else { e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rust_editor_s_session_is_used_only_while_its_heartbeat_is_fresh() {
        let dir = std::env::temp_dir().join(format!("hearth-helper-rust-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(session_in(&dir, 100.0), None, "no session, no editor");
        std::fs::write(dir.join("session.json"), json!({"port": 4100, "token": "abc", "kind": "rust"}).to_string()).unwrap();
        std::fs::write(dir.join("heartbeat.json"), json!({"time": 95.0, "port": 4100}).to_string()).unwrap();
        assert_eq!(session_in(&dir, 100.0), Some((4100, "abc".to_string())));
        assert_eq!(session_in(&dir, 120.0), None, "a stale heartbeat: the editor is gone or frozen");
        std::fs::write(dir.join("session.json"), json!({"port": 4100, "token": "abc"}).to_string()).unwrap();
        assert_eq!(session_in(&dir, 100.0), None, "the C++ editor's session isn't the Rust one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn requests_go_to_the_rust_editor_as_one_json_line_with_its_token() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(s.try_clone().unwrap()).read_line(&mut line).unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            let mut out = s;
            out.write_all((json!({"id": req["id"], "ok": true, "output": {"name": req["name"]}}).to_string() + "\n").as_bytes()).unwrap();
            req
        });
        let reply = ask(port, "tok", "open_level", &json!({"name": "Level0"})).unwrap();
        let req = seen.join().unwrap();
        assert_eq!(req["op"], "open_level");
        assert_eq!(req["token"], "tok");
        assert_eq!(req["name"], "Level0");
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["output"]["name"], "Level0");
    }

    #[test]
    fn the_level_to_open_is_the_one_named_or_the_one_changed_last() {
        let dir = std::env::temp_dir().join(format!("hearth-helper-levels-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Levels")).unwrap();
        std::fs::create_dir_all(dir.join("build")).unwrap();
        let level = json!({"format": 3, "entities": []}).to_string();
        std::fs::write(dir.join("Levels/Level0.json"), &level).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.join("Levels/Arena.json"), &level).unwrap();
        std::fs::write(dir.join("Levels/door.prefab.json"), &level).unwrap();
        std::fs::write(dir.join("Levels/notes.json"), "{\"other\": 1}").unwrap();
        std::fs::write(dir.join("build/Copy.json"), &level).unwrap();
        assert_eq!(level_to_open(&dir, ""), Some(dir.join("Levels/Arena.json")), "the one changed last (never a prefab, a build copy or other JSON)");
        assert_eq!(level_to_open(&dir, "Level0"), Some(dir.join("Levels/Level0.json")), "by name, as the editor's open_level");
        assert_eq!(level_to_open(&dir, "notes"), None, "not a level");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
