//! The remote console (RemoteConsole, RemoteTools): a running game listens on this computer only (127.0.0.1), so the
//! editor or a terminal can type console lines into it and read the answers, while it runs full screen.
//! One line in, the answer back, then an empty line. `Game::listen_remote(port)` turns it on.
//!
//! Also: `Game::listen_remote_open(port, password)` takes other computers too (they start with `hello PASSWORD`;
//! this computer needs none) and tells the network it's there; `watch` turns a connection into a feed of the game's
//! notes as they happen; and the editor finds running games with `running` (this computer) and `find_on_network`.

use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hearth_world::World;

/// The port games say they're there on, across the local network.
pub const BEACON_PORT: u16 = 47871;

/// A running game the editor can talk to.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RunningGame {
    pub title: String,
    pub port: u16,
    /// Where it is ("127.0.0.1" on this computer).
    pub host: String,
    pub pid: u32,
    /// Other computers need the password.
    pub open: bool,
}

/// The default port (Hearth Link is 47860).
pub const PORT: u16 = 47870;

type Watchers = Arc<Mutex<Vec<Sender<String>>>>;

pub struct RemoteConsole {
    pub port: u16,
    lines: Receiver<(String, Sender<String>)>,
    watchers: Watchers,
    registered: Option<std::path::PathBuf>,
}

impl RemoteConsole {
    /// Sends a line to every connection that asked to `watch` (Game::note does this with each note).
    pub fn tell_watchers(&self, line: &str) {
        if let Ok(mut w) = self.watchers.lock() {
            w.retain(|tx| tx.send(line.to_string()).is_ok());
        }
    }
}

impl Drop for RemoteConsole {
    fn drop(&mut self) {
        if let Some(p) = &self.registered {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Where running games on this computer list themselves.
fn running_dir() -> std::path::PathBuf {
    std::env::var_os("HEARTH_RUNNING_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("XDG_RUNTIME_DIR").map(|d| std::path::PathBuf::from(d).join("hearth-games")))
        .unwrap_or_else(|| std::env::temp_dir().join(format!("hearth-games-{}", std::env::var("USER").unwrap_or_default())))
}

/// Starts listening on this computer only (port 0: any free one). Returns the port.
pub fn listen(world: &mut World, port: u16) -> Result<u16, String> {
    start(world, port, None, "")
}

/// Like `listen`, listed for the editor under the game's name.
pub fn listen_named(world: &mut World, port: u16, title: &str) -> Result<u16, String> {
    start(world, port, None, title)
}

/// Starts listening for this computer and others on the network (they need `password`), and says it's there.
pub fn listen_open(world: &mut World, port: u16, password: &str, title: &str) -> Result<u16, String> {
    if password.trim().len() < 4 {
        return Err("other computers need a password of at least 4 letters to type into the game".into());
    }
    start(world, port, Some(password.trim().to_string()), title)
}

fn start(world: &mut World, port: u16, password: Option<String>, title: &str) -> Result<u16, String> {
    let bind: IpAddr = if password.is_some() { [0, 0, 0, 0].into() } else { [127, 0, 0, 1].into() };
    let listener = TcpListener::bind((bind, port)).map_err(|e| format!("the remote console can't listen on port {port}: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (tx, rx) = channel::<(String, Sender<String>)>();
    let watchers: Watchers = Arc::new(Mutex::new(Vec::new()));
    let w2 = watchers.clone();
    let open = password.is_some();
    std::thread::Builder::new()
        .name("remote console".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let (tx, watchers, password) = (tx.clone(), w2.clone(), password.clone());
                let _ = std::thread::Builder::new().name("remote console client".into()).spawn(move || serve(stream, tx, watchers, password));
            }
        })
        .map_err(|e| e.to_string())?;
    // Listed for the editor on this computer, and (open) said on the network every two seconds.
    let me = RunningGame { title: title.to_string(), port, host: "127.0.0.1".into(), pid: std::process::id(), open };
    let dir = running_dir();
    let file = dir.join(format!("{}-{port}.json", std::process::id()));
    let registered = std::fs::create_dir_all(&dir).ok().and_then(|_| serde_json::to_vec(&me).ok()).and_then(|b| std::fs::write(&file, b).ok()).map(|_| file);
    if open {
        let beacon = serde_json::to_vec(&me).unwrap_or_default();
        let _ = std::thread::Builder::new().name("remote console beacon".into()).spawn(move || {
            let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) else { return };
            let _ = sock.set_broadcast(true);
            loop {
                let _ = sock.send_to(&beacon, ("255.255.255.255", BEACON_PORT));
                let _ = sock.send_to(&beacon, ("127.0.0.1", BEACON_PORT));
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }
    world.insert_resource(RemoteConsole { port, lines: rx, watchers, registered });
    Ok(port)
}

fn serve(stream: TcpStream, tx: Sender<(String, Sender<String>)>, watchers: Watchers, password: Option<String>) {
    let Ok(mut out) = stream.try_clone() else { return };
    let local = stream.peer_addr().map(|a| a.ip().is_loopback()).unwrap_or(false);
    let mut let_in = local || password.is_none();
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        if !let_in || line.starts_with("hello ") {
            // Another computer: the first line is `hello PASSWORD` (this computer may say it too).
            let ok = local || password.is_none() || line.strip_prefix("hello ").is_some_and(|p| Some(p.trim()) == password.as_deref());
            let _ = out.write_all(if ok { b"welcome\n\n" as &[u8] } else { b"wrong password\n\n" });
            if !ok {
                return;
            }
            let_in = true;
            continue;
        }
        if line == "watch" {
            // From now on this connection gets each of the game's notes as it happens.
            let (wtx, wrx) = channel::<String>();
            if let Ok(mut w) = watchers.lock() {
                w.push(wtx);
            }
            let _ = out.write_all(b"watching\n\n");
            for note in wrx {
                if out.write_all(format!("{}\n", note.replace('\n', " ")).as_bytes()).is_err() {
                    return;
                }
            }
            return;
        }
        let (reply_tx, reply_rx) = channel();
        if tx.send((line, reply_tx)).is_err() {
            return;
        }
        // The game answers on its next frame; a paused or stuck game says so instead of hanging the caller.
        let answer = reply_rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| "the game didn't answer (is it stuck or closing?)".into());
        let answer = answer.replace("\n\n", "\n");
        if out.write_all(format!("{}\n\n", answer.trim_end()).as_bytes()).is_err() {
            return;
        }
    }
}

/// Runs the lines that came in since last frame (an update system).
pub fn system(w: &mut World) {
    let mut todo = Vec::new();
    if let Some(r) = w.resource::<RemoteConsole>() {
        while let Ok(x) = r.lines.try_recv() {
            todo.push(x);
        }
    }
    for (line, reply) in todo {
        let answer = crate::console::run(w, &line);
        let _ = reply.send(if answer.is_empty() { "ok".into() } else { answer });
    }
}

/// The games running on this computer that the editor can talk to.
pub fn running() -> Vec<RunningGame> {
    let Ok(dir) = std::fs::read_dir(running_dir()) else { return Vec::new() };
    let mut out: Vec<RunningGame> = dir
        .flatten()
        .filter_map(|e| {
            let g: RunningGame = serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()?;
            // A game that stopped without tidying up: its file goes.
            if !std::path::Path::new(&format!("/proc/{}", g.pid)).exists() {
                let _ = std::fs::remove_file(e.path());
                return None;
            }
            Some(g)
        })
        .collect();
    out.sort_by(|a, b| a.title.cmp(&b.title).then(a.port.cmp(&b.port)));
    out
}

/// Games that said they're there on the network in the last `wait` (each once).
pub fn find_on_network(wait: Duration) -> Vec<RunningGame> {
    let Ok(sock) = UdpSocket::bind(("0.0.0.0", BEACON_PORT)) else { return Vec::new() };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
    let end = std::time::Instant::now() + wait;
    let mut out: Vec<RunningGame> = Vec::new();
    let mut buf = [0u8; 2048];
    while std::time::Instant::now() < end {
        if let Ok((n, from)) = sock.recv_from(&mut buf) {
            if let Ok(mut g) = serde_json::from_slice::<RunningGame>(&buf[..n]) {
                g.host = from.ip().to_string();
                if !out.iter().any(|o| o.host == g.host && o.port == g.port) {
                    out.push(g);
                }
            }
        }
    }
    out
}

/// Sends one line to a game (another computer: `connect` first with its password) and returns its answer.
pub fn send_to(host: &str, port: u16, password: Option<&str>, line: &str) -> Result<String, String> {
    use std::net::ToSocketAddrs;
    let addr = (host, port).to_socket_addrs().map_err(|e| format!("can't find {host}: {e}"))?.next().ok_or_else(|| format!("can't find {host}"))?;
    let s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| format!("no game is listening at {host}:{port}: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(8))).map_err(|e| e.to_string())?;
    let mut w = s.try_clone().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(s);
    if let Some(p) = password {
        w.write_all(format!("hello {}\n", p.trim()).as_bytes()).map_err(|e| e.to_string())?;
        let answer = read_answer(&mut reader)?;
        if answer != "welcome" {
            return Err(format!("the game said: {answer}"));
        }
    }
    w.write_all(format!("{}\n", line.trim()).as_bytes()).map_err(|e| e.to_string())?;
    read_answer(&mut reader)
}

fn read_answer(reader: &mut BufReader<TcpStream>) -> Result<String, String> {
    let mut answer = Vec::new();
    loop {
        let mut l = String::new();
        let n = reader.read_line(&mut l).map_err(|e| format!("the game stopped answering: {e}"))?;
        if n == 0 || l.trim_end_matches(['\r', '\n']).is_empty() {
            break;
        }
        answer.push(l.trim_end_matches(['\r', '\n']).to_string());
    }
    Ok(answer.join("\n"))
}

/// Sends one line to a game on this computer and returns its answer.
pub fn send(port: u16, line: &str) -> Result<String, String> {
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2)).map_err(|e| format!("no game is listening on port {port}: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(8))).map_err(|e| e.to_string())?;
    s.write_all(format!("{}\n", line.trim()).as_bytes()).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(s);
    let mut answer = Vec::new();
    loop {
        let mut l = String::new();
        let n = reader.read_line(&mut l).map_err(|e| format!("the game stopped answering: {e}"))?;
        if n == 0 || l.trim_end_matches(['\r', '\n']).is_empty() {
            break;
        }
        answer.push(l.trim_end_matches(['\r', '\n']).to_string());
    }
    Ok(answer.join("\n"))
}
