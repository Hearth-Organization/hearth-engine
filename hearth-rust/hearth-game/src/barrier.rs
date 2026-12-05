//! Barrier remote input (O3DE's BarrierInput gem): the game joins a Barrier (or Synergy) server as a screen, and the
//! keyboard and mouse of the computer running the server drive the game when the pointer crosses onto it. Handy
//! for playing a game on a TV computer from the desk's keyboard.
//!
//! It speaks Barrier's protocol (version 1.6): length-prefixed messages over TCP (port 24800). The screen says
//! hello with its name and size, answers keep-alives, and turns the server's key, button, move and wheel messages
//! into the game's `Input` (keys by Barrier's key ids: letters and digits as themselves, the rest from X11's codes).

use std::io::{Read, Write};
use std::net::TcpStream;

use hearth_world::World;
use winit::keyboard::KeyCode;

use crate::input::MouseButton;
use crate::{Control, Input};

/// A connection to a Barrier server (a world resource while connected).
pub struct Barrier {
    stream: TcpStream,
    name: String,
    size: (i16, i16),
    inbox: Vec<u8>,
    hello_done: bool,
    /// The pointer is on this screen (the server's keyboard and mouse are the game's).
    pub inside: bool,
    last_mouse: Option<(i16, i16)>,
    /// Why it stopped (the server went away, a bad message).
    pub closed: Option<String>,
}

fn message(body: &[u8]) -> Vec<u8> {
    let mut m = (body.len() as u32).to_be_bytes().to_vec();
    m.extend_from_slice(body);
    m
}

/// Barrier's key ids to the game's keys.
pub fn key_from_barrier(id: u16) -> Option<KeyCode> {
    use KeyCode::*;
    let c = id as u8 as char;
    if id < 0x80 {
        return match c.to_ascii_lowercase() {
            'a' => Some(KeyA), 'b' => Some(KeyB), 'c' => Some(KeyC), 'd' => Some(KeyD), 'e' => Some(KeyE), 'f' => Some(KeyF), 'g' => Some(KeyG), 'h' => Some(KeyH), 'i' => Some(KeyI),
            'j' => Some(KeyJ), 'k' => Some(KeyK), 'l' => Some(KeyL), 'm' => Some(KeyM), 'n' => Some(KeyN), 'o' => Some(KeyO), 'p' => Some(KeyP), 'q' => Some(KeyQ), 'r' => Some(KeyR),
            's' => Some(KeyS), 't' => Some(KeyT), 'u' => Some(KeyU), 'v' => Some(KeyV), 'w' => Some(KeyW), 'x' => Some(KeyX), 'y' => Some(KeyY), 'z' => Some(KeyZ),
            '0' => Some(Digit0), '1' => Some(Digit1), '2' => Some(Digit2), '3' => Some(Digit3), '4' => Some(Digit4), '5' => Some(Digit5), '6' => Some(Digit6), '7' => Some(Digit7),
            '8' => Some(Digit8), '9' => Some(Digit9), ' ' => Some(Space), '-' => Some(Minus), '=' => Some(Equal), ',' => Some(Comma), '.' => Some(Period), '/' => Some(Slash),
            ';' => Some(Semicolon), '\'' => Some(Quote), '[' => Some(BracketLeft), ']' => Some(BracketRight), '\\' => Some(Backslash), '`' => Some(Backquote),
            _ => None,
        };
    }
    match id {
        0xEF08 => Some(Backspace),
        0xEF09 => Some(Tab),
        0xEF0D => Some(Enter),
        0xEF1B => Some(Escape),
        0xEF50 => Some(Home),
        0xEF51 => Some(ArrowLeft),
        0xEF52 => Some(ArrowUp),
        0xEF53 => Some(ArrowRight),
        0xEF54 => Some(ArrowDown),
        0xEF55 => Some(PageUp),
        0xEF56 => Some(PageDown),
        0xEF57 => Some(End),
        0xEFFF => Some(Delete),
        0xEFE1 => Some(ShiftLeft),
        0xEFE2 => Some(ShiftRight),
        0xEFE3 => Some(ControlLeft),
        0xEFE4 => Some(ControlRight),
        0xEFE9 => Some(AltLeft),
        0xEFEA => Some(AltRight),
        0xEFBE..=0xEFC9 => [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12].get((id - 0xEFBE) as usize).copied(),
        _ => None,
    }
}

fn button(b: u8) -> Option<MouseButton> {
    match b {
        1 => Some(MouseButton::Left),
        2 => Some(MouseButton::Middle),
        3 => Some(MouseButton::Right),
        _ => None,
    }
}

impl Barrier {
    /// Connects to a Barrier server (`host:24800`) as the screen `name`, `size` pixels.
    pub fn connect(addr: &str, name: &str, size: (i16, i16)) -> Result<Barrier, String> {
        let target = std::net::ToSocketAddrs::to_socket_addrs(addr).map_err(|e| format!("{addr}: {e}"))?.next().ok_or(format!("{addr}: no address"))?;
        let stream = TcpStream::connect_timeout(&target, std::time::Duration::from_secs(5)).map_err(|e| format!("can't reach the Barrier server at {addr}: {e}"))?;
        stream.set_nonblocking(true).map_err(|e| e.to_string())?;
        let _ = stream.set_nodelay(true);
        Ok(Barrier { stream, name: name.into(), size, inbox: Vec::new(), hello_done: false, inside: false, last_mouse: None, closed: None })
    }

    fn send(&mut self, body: &[u8]) {
        if self.stream.write_all(&message(body)).is_err() {
            self.closed = Some("the Barrier server stopped answering".into());
        }
    }

    /// Reads what the server sent and turns it into the game's input.
    pub fn pump(&mut self, input: &mut Input) {
        let mut buf = [0u8; 8192];
        loop {
            match self.stream.read(&mut buf) {
                Ok(0) => {
                    self.closed = Some("the Barrier server closed the connection".into());
                    break;
                }
                Ok(n) => self.inbox.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    self.closed = Some(format!("the Barrier connection broke ({e})"));
                    break;
                }
            }
        }
        while self.inbox.len() >= 4 {
            let len = u32::from_be_bytes([self.inbox[0], self.inbox[1], self.inbox[2], self.inbox[3]]) as usize;
            if len > 1 << 20 {
                self.closed = Some("the Barrier server sent something far too big".into());
                return;
            }
            if self.inbox.len() < 4 + len {
                break;
            }
            let body: Vec<u8> = self.inbox.drain(..4 + len).skip(4).collect();
            self.handle(&body, input);
        }
    }

    fn handle(&mut self, m: &[u8], input: &mut Input) {
        let i16_at = |k: usize| m.get(k..k + 2).map(|b| i16::from_be_bytes([b[0], b[1]])).unwrap_or(0);
        let u16_at = |k: usize| m.get(k..k + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).unwrap_or(0);
        if !self.hello_done {
            if m.starts_with(b"Barrier") || m.starts_with(b"Synergy") {
                let mut reply = m[..7].to_vec();
                reply.extend_from_slice(&1u16.to_be_bytes());
                reply.extend_from_slice(&6u16.to_be_bytes());
                reply.extend_from_slice(&(self.name.len() as u32).to_be_bytes());
                reply.extend_from_slice(self.name.as_bytes());
                self.send(&reply);
                self.hello_done = true;
            }
            return;
        }
        let code = &m[..m.len().min(4)];
        match code {
            b"QINF" => {
                let mut r = b"DINF".to_vec();
                for v in [0i16, 0, self.size.0, self.size.1, 0, self.size.0 / 2, self.size.1 / 2] {
                    r.extend_from_slice(&v.to_be_bytes());
                }
                self.send(&r);
            }
            b"CALV" => self.send(b"CALV"),
            b"CINN" => {
                self.inside = true;
                self.last_mouse = Some((i16_at(4), i16_at(6)));
            }
            b"COUT" => {
                self.inside = false;
                input.release_all();
            }
            b"CBYE" => self.closed = Some("the Barrier server said goodbye".into()),
            b"DMMV" => {
                let (x, y) = (i16_at(4), i16_at(6));
                if let Some((lx, ly)) = self.last_mouse {
                    input.mouse_motion((x - lx) as f32, (y - ly) as f32);
                }
                self.last_mouse = Some((x, y));
            }
            b"DMRM" => input.mouse_motion(i16_at(4) as f32, i16_at(6) as f32),
            b"DMDN" | b"DMUP" => {
                if let Some(b) = m.get(4).and_then(|b| button(*b)) {
                    input.set(Control::Mouse(b), code == b"DMDN");
                }
            }
            b"DKDN" | b"DKUP" => {
                if let Some(k) = key_from_barrier(u16_at(4)) {
                    input.set(Control::Key(k), code == b"DKDN");
                }
            }
            // DKRP (a held key repeating), DSOP/CROP (options), CIAK (info noted), DMWM (wheel): nothing to do
            _ => {}
        }
    }
}

/// The `barrier` system: the server's keyboard and mouse into the game's input while connected.
pub fn system(w: &mut World) {
    let Some(mut b) = w.remove_resource::<Barrier>() else { return };
    if let Some(input) = w.resource_mut::<Input>() {
        b.pump(input);
    }
    match b.closed.take() {
        None => w.insert_resource(b),
        Some(why) => w.insert_resource(BarrierClosed(why)),
    }
}

/// Why the last Barrier connection ended (the game can show it).
#[derive(Clone, Debug, PartialEq)]
pub struct BarrierClosed(pub String);

/// The console's `barrier host[:port] [name]`: joins a Barrier server as this screen (`barrier off` leaves).
pub fn console_command(w: &mut World, args: &[&str]) -> String {
    match args.first().copied() {
        None => "barrier host[:port] [screen name] · barrier off".into(),
        Some("off") => {
            w.remove_resource::<Barrier>();
            "left the Barrier server".into()
        }
        Some(host) => {
            let addr = if host.contains(':') { host.to_string() } else { format!("{host}:24800") };
            let name = args.get(1).copied().unwrap_or("hearth-game");
            let size = w.resource::<Input>().map(|i| i.screen_size()).map(|s| (s.x as i16, s.y as i16)).filter(|s| s.0 > 0).unwrap_or((1920, 1080));
            match Barrier::connect(&addr, name, size) {
                Ok(b) => {
                    w.insert_resource(b);
                    format!("joined the Barrier server at {addr} as {name}")
                }
                Err(e) => e,
            }
        }
    }
}
