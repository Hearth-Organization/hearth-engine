//! The editor's link for Claude and Hearth's tools (the C++ editor's Claude bridge, in the Rust editor): it listens
//! on this computer only (127.0.0.1, any free port) and writes `<project>/user/ClaudeBridge/session.json` (the port,
//! a fresh token and `"kind": "rust"`, readable only by this user) and a heartbeat every 2 seconds, which hearth-link,
//! hearth-helper and the Claude panel read. One JSON line in (`op`, `token`, `id` and the op's fields), one JSON line
//! back (`{"id", "ok", "output", "error"}`). Requests are handed to the editor's frame (the world lives there) and
//! answered within the minute; each one done goes in `activity.jsonl` (the Claude panel's "Lately").

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// The Python client (`hearth_editor.py`), written next to the session for scripts.
pub const PYTHON_CLIENT: &str = include_str!("../python/hearth_editor.py");

/// Runs a Python script against the editor (Tools › Run a Python script): the client on its path, the project in
/// HEARTH_PROJECT. Gives what it printed (and said on errors), or why it couldn't run.
pub fn run_python(project: &Path, script: &Path) -> Result<String, String> {
    let folder = folder_for(project);
    let out = std::process::Command::new("python3")
        .arg(script)
        .current_dir(project)
        .env("HEARTH_PROJECT", project)
        .env("PYTHONPATH", &folder)
        .output()
        .map_err(|e| format!("can't run Python ({e}); is python3 installed?"))?;
    let mut said = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        let last: Vec<&str> = err.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
        return Err(format!("{} stopped: {}", script.display(), last.join(" / ")));
    }
    if !err.trim().is_empty() {
        said.push_str(&err);
    }
    Ok(said)
}

/// A request waiting for the editor's frame, and where its answer goes.
pub type Request = (Value, Sender<Value>);

pub struct Bridge {
    pub port: u16,
    pub folder: PathBuf,
    requests: Receiver<Request>,
    last_beat: Instant,
}

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// The bridge's folder for a project.
pub fn folder_for(project: &Path) -> PathBuf {
    project.join("user").join("ClaudeBridge")
}

/// A token nobody else can guess: from the kernel's random numbers.
fn token() -> String {
    let mut b = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = std::io::Read::read_exact(&mut f, &mut b);
    }
    if b.iter().all(|&x| x == 0) {
        // No /dev/urandom (not Linux): the time and the process, mixed.
        let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) ^ ((std::process::id() as u128) << 64);
        b = n.to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Writes a file only this user can read (the session's token is in it).
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)?.write_all(text.as_bytes())
}

/// Adds a line to what Claude did lately (the Claude panel shows the last three).
pub fn activity(folder: &Path, what: &str) {
    let line = json!({"time": now(), "what": what}).to_string() + "\n";
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("activity.jsonl")) {
        let _ = f.write_all(line.as_bytes());
    }
}

impl Bridge {
    /// Starts listening for a project; Err (with why) when it can't, and the editor works on without it.
    pub fn start(project: &Path) -> Result<Bridge, String> {
        let folder = folder_for(project);
        std::fs::create_dir_all(folder.join("chat")).map_err(|e| format!("can't make {}: {e}", folder.display()))?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("can't listen: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = token();
        let session = json!({"port": port, "token": token, "pid": std::process::id(), "started": now(), "kind": "rust"});
        write_private(&folder.join("session.json"), &session.to_string()).map_err(|e| format!("can't write the session: {e}"))?;
        // Python scripts drive the editor through this (hearth_editor.Editor).
        let _ = std::fs::write(folder.join("hearth_editor.py"), PYTHON_CLIENT);
        let (tx, requests) = channel::<Request>();
        std::thread::Builder::new()
            .name("hearth bridge".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let (tx, token) = (tx.clone(), token.clone());
                    std::thread::spawn(move || {
                        let _ = serve(stream, &token, &tx);
                    });
                }
            })
            .map_err(|e| e.to_string())?;
        let mut b = Bridge { port, folder, requests, last_beat: Instant::now() - Duration::from_secs(10) };
        b.beat();
        Ok(b)
    }

    /// The heartbeat (every 2 seconds; the frame calls this).
    pub fn beat(&mut self) {
        if self.last_beat.elapsed() >= Duration::from_secs(2) {
            self.last_beat = Instant::now();
            let _ = std::fs::write(self.folder.join("heartbeat.json"), json!({"time": now(), "port": self.port}).to_string());
        }
    }

    /// The requests that came in since the last frame.
    pub fn take(&self) -> Vec<Request> {
        self.requests.try_iter().collect()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        // Closed: nothing points at a port that's gone.
        let _ = std::fs::remove_file(self.folder.join("session.json"));
        let _ = std::fs::remove_file(self.folder.join("heartbeat.json"));
    }
}

/// One connection: a line per request, each answered in turn.
fn serve(stream: TcpStream, token: &str, tx: &Sender<Request>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
    let mut out = stream.try_clone()?;
    for line in BufReader::new(stream).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = answer(&line, token, tx);
        out.write_all((reply.to_string() + "\n").as_bytes())?;
        out.flush()?;
    }
    Ok(())
}

/// The answer to one line: checked here (the token, the JSON), done by the editor's frame.
pub fn answer(line: &str, token: &str, tx: &Sender<Request>) -> Value {
    let req: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": format!("not a JSON line: {e}")}),
    };
    let id = req["id"].clone();
    if req["token"].as_str() != Some(token) {
        return json!({"id": id, "ok": false, "error": "wrong token (read user/ClaudeBridge/session.json again)"});
    }
    if req["op"].as_str() == Some("ping") {
        return json!({"id": id, "ok": true, "output": "pong"});
    }
    let (back, wait) = channel();
    if tx.send((req, back)).is_err() {
        return json!({"id": id, "ok": false, "error": "the editor is closing"});
    }
    match wait.recv_timeout(Duration::from_secs(60)) {
        Ok(mut v) => {
            v["id"] = id;
            v
        }
        Err(_) => json!({"id": id, "ok": false, "error": "the editor didn't answer within a minute (busy, or a dialog is open)"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bridge_checks_its_token_and_hands_requests_to_the_frame() {
        let dir = std::env::temp_dir().join(format!("hearth-bridge-{}", std::process::id()));
        let b = Bridge::start(&dir).unwrap();
        let session: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("user/ClaudeBridge/session.json")).unwrap()).unwrap();
        assert_eq!(session["kind"], "rust");
        assert_eq!(session["port"], b.port);
        let token = session["token"].as_str().unwrap().to_string();
        assert_eq!(token.len(), 32);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("user/ClaudeBridge/session.json")).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "only this user can read the token");
        }
        assert!(dir.join("user/ClaudeBridge/heartbeat.json").is_file());
        // A client: one wrong token, one ping, one request the "frame" answers.
        let client = std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", session["port"].as_u64().unwrap() as u16)).unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut ask = |v: Value| -> Value {
                s.write_all((v.to_string() + "\n").as_bytes()).unwrap();
                let mut l = String::new();
                r.read_line(&mut l).unwrap();
                serde_json::from_str(&l).unwrap()
            };
            let bad = ask(json!({"op": "level", "token": "nope", "id": 1}));
            let pong = ask(json!({"op": "ping", "token": token, "id": 2}));
            let level = ask(json!({"op": "level", "token": token, "id": 3}));
            (bad, pong, level)
        });
        // The frame: answers what came in.
        let started = Instant::now();
        let mut answered = false;
        while !answered && started.elapsed() < Duration::from_secs(10) {
            for (req, back) in b.take() {
                assert_eq!(req["op"], "level");
                back.send(json!({"ok": true, "output": "{\"name\":\"Level0\",\"playing\":false}"})).unwrap();
                answered = true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (bad, pong, level) = client.join().unwrap();
        // A Python script drives it too (the editor's automation).
        assert!(dir.join("user/ClaudeBridge/hearth_editor.py").is_file());
        if std::process::Command::new("python3").arg("--version").output().is_ok() {
            let script = dir.join("drive.py");
            std::fs::write(&script, "from hearth_editor import Editor, EditorError\ned = Editor()\nprint(ed.ping())\nprint(ed.level())\ntry:\n    ed.nope()\nexcept EditorError as e:\n    print('refused:', e)\n").unwrap();
            let project = dir.clone();
            let py = std::thread::spawn(move || run_python(&project, &script));
            let started = Instant::now();
            while !py.is_finished() && started.elapsed() < Duration::from_secs(20) {
                for (req, back) in b.take() {
                    let reply = if req["op"] == "level" { json!({"ok": true, "output": "Level0"}) } else { json!({"ok": false, "error": "no such op"}) };
                    back.send(reply).unwrap();
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let said = py.join().unwrap().unwrap();
            assert!(said.contains("pong") && said.contains("Level0") && said.contains("refused: no such op"), "{said}");
        }
        assert_eq!(bad["ok"], false);
        assert_eq!(pong["output"], "pong");
        assert_eq!((level["ok"].clone(), level["id"].clone()), (json!(true), json!(3)));
        drop(b);
        assert!(!dir.join("user/ClaudeBridge/session.json").exists(), "closed: the session is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
