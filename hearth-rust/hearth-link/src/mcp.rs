//! Hearth Engine over the Model Context Protocol (MCP), so any AI app that speaks it (Claude Desktop, Claude Code,
//! others) can drive the engine and the editor: `hearth-mcp --project PATH` speaks MCP over its standard input and
//! output (JSON-RPC 2.0, one message a line), the way local MCP servers are run.
//!
//! Its tools are the editor's calls through Hearth Link (the open level, open, save, Play, Stop, tools, the
//! selection, find, select, place, move, the console, a picture of the view, given back as an image) and every one
//! of the Hearth Engine helper's operations (`hearth_build`, `hearth_logs`, `hearth_levelgen_apply`, …).
//!
//! Security stays as it was: nothing listens on the network (only the app that started it can talk to it), the
//! editor is reached with its session's own token (Hearth Link), and the helper through its request files with this
//! game's token, so Hearth Settings › Claude's switches (logs, building and playing, editing levels, asking before
//! big builds) apply to every AI the same. Tokens never appear in what a tool gives back.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::{Bridge, Editor, Transport};

/// The protocol versions this server speaks, newest first.
pub const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// The helper's operations, with what each does (kept in step with `hearth-helper/src/ops/mod.rs`; a test checks).
pub const HELPER_OPS: &[(&str, &str)] = &[
    ("build", "Build the game (args: reconfigure to set it up again; big builds may need the owner's go-ahead)"),
    ("cloud_build", "Build the game on GitHub and bring the result back (the owner must agree: owner_ok)"),
    ("cloud_status", "How the GitHub build is going"),
    ("coop_start", "Start a co-op test (a host and players on this computer)"),
    ("coop_status", "The co-op test's players and log"),
    ("coop_stop", "Stop the co-op test"),
    ("crash_report", "The last crash: what happened and what came just before"),
    ("dismiss_crash", "Mark the last crash as seen"),
    ("editor", "Ask the Rust editor open on this game (args: do, and that call's fields)"),
    ("editor_start", "Start the editor on this game"),
    ("editor_stop", "Close the editor"),
    ("engine", "The engine's own build (args: action: status, build, update, setup, stop)"),
    ("engine_check", "Check the engine's install"),
    ("engine_python", "Run one of the engine's Python editor scripts"),
    ("forge_import", "Bring a model made in Hearth Forge into the game (args: name, as, format, faces, texture, height)"),
    ("forge_made", "Models Hearth Forge has made"),
    ("forge_make", "Ask Hearth Forge for a model from words or a picture"),
    ("forge_models", "Hearth Forge's models"),
    ("forge_service", "Start or stop Hearth Forge's service"),
    ("forge_status", "Whether Hearth Forge is ready"),
    ("game_start", "Start the game (args: level)"),
    ("game_stop", "Stop the game"),
    ("hub_info", "What the Hub shows: the project, its parts, its last crash"),
    ("levelgen_apply", "Save the Level Generator's settings into Level 0"),
    ("levelgen_area", "Generate one area with the Level Generator"),
    ("levelgen_get", "The Level Generator's settings"),
    ("levelgen_play", "Play Level 0 with the Level Generator's settings as they are"),
    ("levelgen_tests", "Run the Level Generator's checks"),
    ("list_projects", "Every game in the projects folder"),
    ("logs", "The editor's and the game's logs (args: lines)"),
    ("new_project", "Make a new game"),
    ("package", "Package the game (args: target: hearthos, steam or test; version: the owner's)"),
    ("package_checks", "Check the game is ready to package"),
    ("package_status", "How packaging is going"),
    ("parts", "The engine's parts (gems) and which are on"),
    ("probe", "What's running: the editor, the game, the helper"),
    ("project_copy", "Copy files inside the project (args: from, to, glob)"),
    ("project_parts", "The game's own parts"),
    ("set_part", "Turn one engine part on or off"),
    ("set_parts", "Turn several engine parts on or off"),
    ("set_project_part", "Turn one of the game's parts on or off"),
    ("status", "The helper's status: the game, the editor, the build"),
    ("switch_project", "Switch the helper to another game"),
    ("unpack", "Unpack a zip inside the project (args: zip, to)"),
    ("voice_design", "Design a voice in Voice Studio"),
    ("voice_lines", "Make voice lines in Voice Studio"),
    ("voice_status", "Whether Voice Studio is ready"),
];

/// A tool's field: its name, its JSON kind and what it is.
type Field = (&'static str, &'static str, &'static str);

/// The editor's calls: (tool, what it does, its fields).
const EDITOR_TOOLS: &[(&str, &str, &[Field])] = &[
    ("editor_level", "The open level and whether it's playing", &[]),
    ("editor_open_level", "Open a level (like Level0)", &[("name", "string", "the level's name")]),
    ("editor_save_level", "Save the open level", &[]),
    ("editor_play", "Play the game in the World tab", &[]),
    ("editor_stop", "Stop playing", &[]),
    ("editor_open_tool", "Open a tool as a tab (like \"Voice Studio\")", &[("name", "string", "the tool's name")]),
    ("editor_selection", "What's selected", &[]),
    ("editor_find", "The things with this name", &[("name", "string", "the name")]),
    ("editor_select", "Select the things with this name", &[("name", "string", "the name")]),
    ("editor_place", "Make a new thing at a place (metres; Z is up)", &[("name", "string", "its name"), ("x", "number", "metres"), ("y", "number", "metres"), ("z", "number", "metres")]),
    ("editor_move", "Move the things with this name", &[("name", "string", "the name"), ("x", "number", "metres"), ("y", "number", "metres"), ("z", "number", "metres")]),
    ("editor_console", "Run one editor console command", &[("command", "string", "the command")]),
    ("editor_screenshot", "A picture of the 3D view", &[]),
];

/// Where the tools reach: the editor and the helper.
pub trait Backend {
    /// An editor call (`level`, `open_level`, … `screenshot`) with its fields.
    fn editor(&self, call: &str, args: &Value) -> Result<Value, String>;
    /// One of the helper's operations with its arguments.
    fn helper(&self, op: &str, args: &Value) -> Result<Value, String>;
    /// A file's bytes (a screenshot the editor saved).
    fn read(&self, path: &Path) -> Result<Vec<u8>, String> {
        std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))
    }
}

fn text(args: &Value, key: &str) -> Result<String, String> {
    args.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("{key} is needed (text)"))
}

fn number(args: &Value, key: &str) -> Result<f64, String> {
    args.get(key).and_then(Value::as_f64).filter(|n| n.is_finite()).ok_or_else(|| format!("{key} is needed (a number)"))
}

/// The game on this computer: its editor through Hearth Link, its helper through request files.
pub struct Local {
    pub project: PathBuf,
    pub transport: Transport,
    /// How long a helper operation may take.
    pub timeout: Duration,
}

impl Local {
    pub fn new(project: &Path, transport: Transport) -> Local {
        Local { project: project.to_path_buf(), transport, timeout: Duration::from_secs(1800) }
    }
}

impl Backend for Local {
    fn editor(&self, call: &str, args: &Value) -> Result<Value, String> {
        let editor = Editor::new(Bridge::connect(&self.project).map_err(|e| e.to_string())?.transport(self.transport));
        let e = |r: crate::Error| r.to_string();
        let xyz = || -> Result<[f64; 3], String> { Ok([number(args, "x")?, number(args, "y")?, number(args, "z")?]) };
        Ok(match call {
            "level" => serde_json::to_value(editor.level().map_err(e)?).map_err(|x| x.to_string())?,
            "open_level" => json!({ "ok": true, "level": editor.open_level(&text(args, "name")?).map_err(e)? }),
            "save_level" => {
                editor.save_level().map_err(e)?;
                json!({ "ok": true })
            }
            "play" => {
                editor.play().map_err(e)?;
                json!({ "ok": true })
            }
            "stop" => {
                editor.stop().map_err(e)?;
                json!({ "ok": true })
            }
            "open_tool" => json!({ "ok": true, "open": editor.open_tool(&text(args, "name")?).map_err(e)? }),
            "selection" => serde_json::to_value(editor.selection().map_err(e)?).map_err(|x| x.to_string())?,
            "find" => serde_json::to_value(editor.find(&text(args, "name")?).map_err(e)?).map_err(|x| x.to_string())?,
            "select" => json!({ "ok": true, "selected": editor.select(&text(args, "name")?).map_err(e)? }),
            "place" => serde_json::to_value(editor.place(&text(args, "name")?, xyz()?).map_err(e)?).map_err(|x| x.to_string())?,
            "move" => json!({ "ok": true, "moved": editor.move_to(&text(args, "name")?, xyz()?).map_err(e)? }),
            "console" => json!({ "ok": true, "output": editor.console(&text(args, "command")?).map_err(e)? }),
            "screenshot" => {
                let dir = self.project.join("user").join("HearthMcp");
                std::fs::create_dir_all(&dir).map_err(|x| x.to_string())?;
                let path = dir.join(format!("view-{}.png", unique()));
                let output = editor.screenshot(&path).map_err(e)?;
                json!({ "ok": true, "path": path.display().to_string(), "output": output })
            }
            other => return Err(format!("the editor has no call {other:?}")),
        })
    }

    fn helper(&self, op: &str, args: &Value) -> Result<Value, String> {
        helper_call(&self.project, op, args, self.timeout)
    }
}

fn unique() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("{}-{t}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

/// One of the helper's operations through its request files (`<game>/user/HearthAgent/inbox`), with the game's
/// token, waiting up to `timeout` for the answer in `outbox`. Gives back the operation's result.
pub fn helper_call(project: &Path, op: &str, args: &Value, timeout: Duration) -> Result<Value, String> {
    if op.is_empty() || !op.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("{op:?} isn't one of the helper's operations"));
    }
    let home = project.join("user").join("HearthAgent");
    let token = std::fs::read_to_string(home.join("token")).map_err(|_| "the Hearth Engine helper isn't set up for this game yet (start the Hub or hearth-helper once)".to_string())?;
    let (inbox, outbox) = (home.join("inbox"), home.join("outbox"));
    std::fs::create_dir_all(&inbox).map_err(|e| format!("can't reach the helper's inbox: {e}"))?;
    let id = format!("mcp-{}", unique());
    let request = json!({ "id": id, "token": token.trim(), "op": op, "args": if args.is_object() { args.clone() } else { json!({}) } });
    let tmp = inbox.join(format!("{id}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(&request).map_err(|e| e.to_string())?).map_err(|e| format!("can't write to the helper: {e}"))?;
    std::fs::rename(&tmp, inbox.join(format!("{id}.json"))).map_err(|e| format!("can't write to the helper: {e}"))?;
    let answer = outbox.join(format!("{id}.json"));
    let start = Instant::now();
    loop {
        if let Ok(bytes) = std::fs::read(&answer) {
            if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                let _ = std::fs::remove_file(&answer);
                return Ok(v.get("result").cloned().unwrap_or(Value::Null));
            }
        }
        if start.elapsed() > timeout {
            // Not picked up: taken back, so it doesn't run later by surprise.
            let _ = std::fs::remove_file(inbox.join(format!("{id}.json")));
            return Err(format!("the helper didn't answer {op} within {} s (is it running? The Hub starts it)", timeout.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Every tool: name, description and its arguments' JSON schema.
pub fn tools() -> Vec<Value> {
    let mut out = Vec::new();
    for (name, about, fields) in EDITOR_TOOLS {
        let mut props = Map::new();
        for (f, kind, what) in fields.iter() {
            props.insert(f.to_string(), json!({ "type": kind, "description": what }));
        }
        let required: Vec<&str> = fields.iter().map(|f| f.0).collect();
        out.push(json!({ "name": name, "description": format!("Editor: {about}"), "inputSchema": { "type": "object", "properties": props, "required": required, "additionalProperties": false } }));
    }
    for (op, about) in HELPER_OPS {
        out.push(json!({ "name": format!("hearth_{op}"), "description": format!("Hearth Engine helper: {about}"), "inputSchema": { "type": "object", "description": "the operation's arguments, as the Hub sends them", "additionalProperties": true } }));
    }
    out
}

/// A tool's result for the app: its answer as text (and as structured content), an error marked as one, and a
/// picture of the view as an image.
fn tool_result(backend: &dyn Backend, name: &str, args: &Value) -> Value {
    let answer = if let Some(call) = name.strip_prefix("editor_").filter(|c| EDITOR_TOOLS.iter().any(|t| t.0 == name) && !c.is_empty()) {
        backend.editor(call, args)
    } else if let Some(op) = name.strip_prefix("hearth_").filter(|op| HELPER_OPS.iter().any(|h| h.0 == *op)) {
        backend.helper(op, args)
    } else {
        return json!({ "content": [{ "type": "text", "text": format!("there's no tool called {name:?}") }], "isError": true });
    };
    match answer {
        Ok(v) => {
            let failed = v.get("ok") == Some(&Value::Bool(false));
            let mut content = vec![json!({ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() })];
            if name == "editor_screenshot" {
                if let Some(path) = v.get("path").and_then(Value::as_str) {
                    match backend.read(Path::new(path)) {
                        Ok(bytes) => content.push(json!({ "type": "image", "data": base64(&bytes), "mimeType": "image/png" })),
                        Err(e) => content.push(json!({ "type": "text", "text": e })),
                    }
                }
            }
            let mut r = json!({ "content": content, "isError": failed });
            if v.is_object() {
                r["structuredContent"] = v;
            }
            r
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Answers one message (None for notifications and for answers to us).
pub fn handle(backend: &dyn Backend, msg: &Value) -> Option<Value> {
    if let Value::Array(batch) = msg {
        let answers: Vec<Value> = batch.iter().filter_map(|m| handle(backend, m)).collect();
        return (!answers.is_empty()).then_some(Value::Array(answers));
    }
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        // An answer to a request of ours (we make none), or nonsense with an id.
        return msg.get("id").filter(|_| msg.get("result").is_none() && msg.get("error").is_none()).map(|id| error(id, -32600, "not a request"));
    };
    let id = msg.get("id")?.clone();
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(VERSIONS[0]);
            let version = VERSIONS.iter().find(|v| **v == asked).copied().unwrap_or(VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "hearth-engine", "title": "Hearth Engine", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Drives Hearth Engine: editor_* tools work the open editor (levels, things, Play, the console, a picture of the view); hearth_* tools are the engine helper's operations (build, run, logs, crash reports, the Level Generator, packaging, Hearth Forge, Voice Studio). Hearth Settings › Claude's switches decide what's allowed; an answer with needs_owner means: ask the owner first, then send it again with owner_ok: true."
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else { return Some(error(&id, -32602, "tools/call needs the tool's name")) };
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            tool_result(backend, name, &args)
        }
        "resources/list" => json!({ "resources": [] }),
        "resources/templates/list" => json!({ "resourceTemplates": [] }),
        "prompts/list" => json!({ "prompts": [] }),
        other => return Some(error(&id, -32601, &format!("no method {other:?}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Serves MCP: a message a line in, an answer a line out, until the input ends.
pub fn serve(backend: &dyn Backend, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(backend, &msg),
            Err(e) => Some(error(&Value::Null, -32700, &format!("that isn't JSON: {e}"))),
        };
        if let Some(a) = answer {
            writeln!(output, "{}", serde_json::to_string(&a).unwrap_or_default())?;
            output.flush()?;
        }
    }
    Ok(())
}

/// The set-up an AI app needs (its MCP servers list), for this game.
pub fn client_config(project: &Path) -> Value {
    json!({ "mcpServers": { "hearth-engine": { "command": "hearth-mcp", "args": ["--project", project.display().to_string()] } } })
}

/// Standard base64 (for pictures in answers).
pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = ((c[0] as u32) << 16) | ((*c.get(1).unwrap_or(&0) as u32) << 8) | (*c.get(2).unwrap_or(&0) as u32);
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<(String, Value)>>,
    }

    impl Backend for Fake {
        fn editor(&self, call: &str, args: &Value) -> Result<Value, String> {
            self.calls.borrow_mut().push((format!("editor {call}"), args.clone()));
            match call {
                "place" => Ok(json!({ "id": "7", "name": args["name"], "position": [args["x"], args["y"], args["z"]] })),
                "screenshot" => Ok(json!({ "ok": true, "path": "/tmp/view.png" })),
                _ => Err("the editor isn't open".into()),
            }
        }
        fn helper(&self, op: &str, args: &Value) -> Result<Value, String> {
            self.calls.borrow_mut().push((format!("helper {op}"), args.clone()));
            Ok(json!({ "ok": op != "package", "op": op }))
        }
        fn read(&self, _: &Path) -> Result<Vec<u8>, String> {
            Ok(b"PNG".to_vec())
        }
    }

    fn call(b: &dyn Backend, method: &str, params: Value) -> Value {
        handle(b, &json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).unwrap()
    }

    #[test]
    fn it_starts_lists_its_tools_and_calls_them() {
        let b = Fake::default();
        let init = call(&b, "initialize", json!({ "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "test" } }));
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "hearth-engine");
        assert!(handle(&b, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none(), "notifications get no answer");
        let list = call(&b, "tools/list", json!({}));
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), EDITOR_TOOLS.len() + HELPER_OPS.len());
        assert!(names.contains(&"editor_place") && names.contains(&"hearth_build") && names.contains(&"hearth_levelgen_apply"));
        let placed = call(&b, "tools/call", json!({ "name": "editor_place", "arguments": { "name": "Crate", "x": 1, "y": 2, "z": 0.5 } }));
        assert_eq!(placed["result"]["isError"], false);
        assert_eq!(placed["result"]["structuredContent"]["name"], "Crate");
        assert!(placed["result"]["content"][0]["text"].as_str().unwrap().contains("Crate"));
        let built = call(&b, "tools/call", json!({ "name": "hearth_build", "arguments": { "reconfigure": true } }));
        assert_eq!(built["result"]["isError"], false);
        assert_eq!(b.calls.borrow().last().unwrap(), &("helper build".to_string(), json!({ "reconfigure": true })));
        let refused = call(&b, "tools/call", json!({ "name": "hearth_package", "arguments": {} }));
        assert_eq!(refused["result"]["isError"], true, "ok: false is an error for the app");
        let shot = call(&b, "tools/call", json!({ "name": "editor_screenshot", "arguments": {} }));
        assert_eq!(shot["result"]["content"][1], json!({ "type": "image", "data": "UE5H", "mimeType": "image/png" }));
        let down = call(&b, "tools/call", json!({ "name": "editor_play", "arguments": {} }));
        assert_eq!(down["result"]["isError"], true);
        assert_eq!(down["result"]["content"][0]["text"], "the editor isn't open");
        let nothing = call(&b, "tools/call", json!({ "name": "hearth_rm_rf", "arguments": {} }));
        assert_eq!(nothing["result"]["isError"], true);
        assert!(b.calls.borrow().iter().all(|(c, _)| !c.contains("rm_rf")), "only listed tools reach anything");
        assert_eq!(call(&b, "nope", json!({}))["error"]["code"], -32601);
    }

    #[test]
    fn it_serves_lines_and_explains_bad_ones() {
        let b = Fake::default();
        let input = "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n\nnot json\n[{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"ping\"},{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\"}]\n";
        let mut out = Vec::new();
        serve(&b, input.as_bytes(), &mut out).unwrap();
        let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], json!({ "jsonrpc": "2.0", "id": 3, "result": {} }));
        assert_eq!(lines[1]["error"]["code"], -32700);
        assert_eq!(lines[2].as_array().map(|a| a.len()), Some(1), "the batch's one request");
    }

    #[test]
    fn helper_calls_go_through_its_request_files_with_the_games_token() {
        let project = std::env::temp_dir().join(format!("hearth-mcp-{}", std::process::id()));
        let home = project.join("user").join("HearthAgent");
        std::fs::create_dir_all(home.join("outbox")).unwrap();
        assert!(helper_call(&project, "status", &json!({}), Duration::from_millis(200)).unwrap_err().contains("isn't set up"));
        std::fs::write(home.join("token"), "s3cret\n").unwrap();
        // A stand-in helper: answers one request, checking the token.
        let h = home.clone();
        let helper = std::thread::spawn(move || {
            for _ in 0..200 {
                let files: Vec<PathBuf> = std::fs::read_dir(h.join("inbox")).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
                if let Some(f) = files.first() {
                    let req: Value = serde_json::from_slice(&std::fs::read(f).unwrap()).unwrap();
                    std::fs::remove_file(f).unwrap();
                    let ok = req["token"] == "s3cret";
                    let answer = json!({ "id": req["id"], "result": { "ok": ok, "op": req["op"], "args": req["args"] } });
                    std::fs::write(h.join("outbox").join(format!("{}.json", req["id"].as_str().unwrap())), answer.to_string()).unwrap();
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let r = helper_call(&project, "logs", &json!({ "lines": 50 }), Duration::from_secs(5)).unwrap();
        helper.join().unwrap();
        assert_eq!(r, json!({ "ok": true, "op": "logs", "args": { "lines": 50 } }));
        assert!(!r.to_string().contains("s3cret"), "the token never comes back");
        assert!(std::fs::read_dir(home.join("outbox")).unwrap().next().is_none(), "the answer is taken");
        // Nobody answering: given up, and the request taken back.
        assert!(helper_call(&project, "status", &json!({}), Duration::from_millis(150)).unwrap_err().contains("didn't answer"));
        assert!(std::fs::read_dir(home.join("inbox")).unwrap().next().is_none());
        assert!(helper_call(&project, "../x", &json!({}), Duration::from_millis(10)).is_err());
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn every_helper_operation_is_a_tool() {
        let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../hearth-helper/src/ops/mod.rs")).unwrap();
        let table = &src[src.find("pub const OPS").unwrap()..];
        let table = &table[..table.find("];").unwrap()];
        let ops: Vec<&str> = table.lines().filter_map(|l| l.trim().strip_prefix("(\"")).filter_map(|l| l.split('"').next()).collect();
        assert_eq!(ops.len(), 47);
        for op in &ops {
            assert!(HELPER_OPS.iter().any(|h| h.0 == *op), "the helper's {op} has no tool");
        }
        assert_eq!(HELPER_OPS.len(), ops.len(), "no tool for an operation the helper doesn't have");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"M"), "TQ==");
    }
}
