//! The remote console (RemoteConsole, RemoteTools): a running game listens on this computer only (127.0.0.1), so the
//! editor or a terminal can type console lines into it and read the answers, while it runs full screen.
//! One line in, the answer back, then an empty line. `Game::listen_remote(port)` turns it on.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use hearth_world::World;

/// The default port (Hearth Link is 47860).
pub const PORT: u16 = 47870;

pub struct RemoteConsole {
    pub port: u16,
    lines: Receiver<(String, Sender<String>)>,
}

/// Starts listening (port 0: any free one). Returns the port.
pub fn listen(world: &mut World, port: u16) -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("the remote console can't listen on port {port}: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (tx, rx) = channel::<(String, Sender<String>)>();
    std::thread::Builder::new()
        .name("remote console".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx = tx.clone();
                let _ = std::thread::Builder::new().name("remote console client".into()).spawn(move || serve(stream, tx));
            }
        })
        .map_err(|e| e.to_string())?;
    world.insert_resource(RemoteConsole { port, lines: rx });
    Ok(port)
}

fn serve(stream: TcpStream, tx: Sender<(String, Sender<String>)>) {
    let Ok(mut out) = stream.try_clone() else { return };
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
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
