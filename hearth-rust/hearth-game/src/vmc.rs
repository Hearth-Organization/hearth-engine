//! Live motion from other apps (UE's Live Link, our own way), over the VMC protocol: the open protocol VTuber and
//! motion-capture apps share (VSeeFace, XR Animator's webcam full-body capture, Webcam Motion Capture, VMC4UE...):
//! OSC messages over UDP, by default to port 39539. Bones arrive by Unity's humanoid names ("LeftUpperArm") with
//! places and turns in Unity's left-handed space; face shapes ("Blink_L", "A", "Joy") by strength.
//!
//! `VmcReceiver` listens (never blocks the game), `VmcSender` streams a character's pose out, and `LiveLink` on a
//! character applies what arrives to its bones each frame (`apply_frame`).

use std::collections::HashMap;
use std::net::UdpSocket;

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// The port VMC apps send to by default.
pub const VMC_PORT: u16 = 39539;

/// One OSC argument.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Int(i32),
    Float(f32),
    Str(String),
}

/// One OSC message.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub address: String,
    pub args: Vec<Arg>,
}

fn pad(out: &mut Vec<u8>, s: &[u8]) {
    out.extend(s);
    out.push(0);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// An OSC message as bytes.
pub fn encode(m: &Message) -> Vec<u8> {
    let mut out = Vec::new();
    pad(&mut out, m.address.as_bytes());
    let tags: String = std::iter::once(',').chain(m.args.iter().map(|a| match a {
        Arg::Int(_) => 'i',
        Arg::Float(_) => 'f',
        Arg::Str(_) => 's',
    })).collect();
    pad(&mut out, tags.as_bytes());
    for a in &m.args {
        match a {
            Arg::Int(i) => out.extend(i.to_be_bytes()),
            Arg::Float(f) => out.extend(f.to_be_bytes()),
            Arg::Str(s) => pad(&mut out, s.as_bytes()),
        }
    }
    out
}

/// Several messages in one packet (an OSC bundle, sent immediately).
pub fn bundle(messages: &[Message]) -> Vec<u8> {
    let mut out = Vec::new();
    pad(&mut out, b"#bundle");
    out.extend(1u64.to_be_bytes());
    for m in messages {
        let e = encode(m);
        out.extend((e.len() as u32).to_be_bytes());
        out.extend(e);
    }
    out
}

fn read_str(b: &[u8], at: &mut usize) -> Option<String> {
    let end = b.get(*at..)?.iter().position(|&c| c == 0)? + *at;
    let s = String::from_utf8_lossy(&b[*at..end]).into_owned();
    *at = (end + 4) & !3;
    Some(s)
}

fn read_u32(b: &[u8], at: &mut usize) -> Option<u32> {
    let v = u32::from_be_bytes(b.get(*at..*at + 4)?.try_into().ok()?);
    *at += 4;
    Some(v)
}

/// The messages in a packet (a message or a bundle, bundles inside bundles); what can't be read is left out.
pub fn decode(b: &[u8]) -> Vec<Message> {
    let mut out = Vec::new();
    decode_into(b, &mut out, 0);
    out
}

fn decode_into(b: &[u8], out: &mut Vec<Message>, depth: u32) {
    if depth > 8 {
        return;
    }
    if b.starts_with(b"#bundle\0") {
        let mut at = 16;
        while let Some(n) = read_u32(b, &mut at) {
            let Some(part) = b.get(at..at + n as usize) else { return };
            decode_into(part, out, depth + 1);
            at += n as usize;
        }
        return;
    }
    let mut at = 0;
    let Some(address) = read_str(b, &mut at) else { return };
    let Some(tags) = read_str(b, &mut at) else { return };
    let mut args = Vec::new();
    for t in tags.chars().skip(1) {
        let a = match t {
            'i' => read_u32(b, &mut at).map(|v| Arg::Int(v as i32)),
            'f' => read_u32(b, &mut at).map(|v| Arg::Float(f32::from_bits(v))),
            's' => read_str(b, &mut at).map(Arg::Str),
            _ => None,
        };
        match a {
            Some(a) => args.push(a),
            None => return,
        }
    }
    out.push(Message { address, args });
}

/// What a VMC source has sent so far: the root, each bone (Unity humanoid name: place and turn, converted to
/// glTF's right-handed y-up space), each face shape's strength.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveFrame {
    pub root: Option<(Vec3, Quat)>,
    pub bones: HashMap<String, (Vec3, Quat)>,
    pub blends: HashMap<String, f32>,
    /// Messages read in all.
    pub messages: u64,
}

/// Unity's left-handed space to glTF's right-handed one (x mirrored).
pub fn from_unity(p: Vec3, q: Quat) -> (Vec3, Quat) {
    (Vec3::new(-p.x, p.y, p.z), Quat::from_xyzw(q.x, -q.y, -q.z, q.w))
}

impl LiveFrame {
    /// Takes in one message.
    pub fn read(&mut self, m: &Message) {
        let f = |k: usize| match m.args.get(k) {
            Some(Arg::Float(x)) => Some(*x),
            Some(Arg::Int(i)) => Some(*i as f32),
            _ => None,
        };
        let place = |k: usize| -> Option<(Vec3, Quat)> { Some(from_unity(Vec3::new(f(k)?, f(k + 1)?, f(k + 2)?), Quat::from_xyzw(f(k + 3)?, f(k + 4)?, f(k + 5)?, f(k + 6)?).normalize())) };
        let name = match m.args.first() {
            Some(Arg::Str(s)) => s.clone(),
            _ => String::new(),
        };
        match m.address.as_str() {
            "/VMC/Ext/Root/Pos" => self.root = place(1),
            "/VMC/Ext/Bone/Pos" => {
                if let Some(p) = place(1) {
                    self.bones.insert(name, p);
                }
            }
            "/VMC/Ext/Blend/Val" => {
                if let Some(v) = f(1) {
                    self.blends.insert(name, v);
                }
            }
            _ => return,
        }
        self.messages += 1;
    }
}

/// Listens for a VMC source on a UDP port; `poll` reads whatever has arrived without waiting.
pub struct VmcReceiver {
    socket: UdpSocket,
    pub frame: LiveFrame,
}

impl VmcReceiver {
    /// Listens on `port` (0: any free one) on this computer and the network. Says in plain words when it can't.
    pub fn listen(port: u16) -> Result<VmcReceiver, String> {
        let socket = UdpSocket::bind(("0.0.0.0", port)).map_err(|e| format!("can't listen for live motion on port {port}: {e} (another app may be using it)"))?;
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(VmcReceiver { socket, frame: LiveFrame::default() })
    }

    pub fn port(&self) -> u16 {
        self.socket.local_addr().map(|a| a.port()).unwrap_or(0)
    }

    /// Reads every packet waiting; gives how many messages came.
    pub fn poll(&mut self) -> usize {
        let mut buf = [0u8; 65536];
        let mut n = 0;
        while let Ok((len, _)) = self.socket.recv_from(&mut buf) {
            for m in decode(&buf[..len]) {
                self.frame.read(&m);
                n += 1;
            }
        }
        n
    }
}

/// Sends a pose to a VMC receiver (another app, or another Hearth game).
pub struct VmcSender {
    socket: UdpSocket,
    to: String,
}

impl VmcSender {
    pub fn new(to: &str) -> Result<VmcSender, String> {
        let socket = UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| format!("can't send live motion: {e}"))?;
        Ok(VmcSender { socket, to: to.to_string() })
    }

    /// Sends bones (Unity humanoid names, glTF space: converted here) and face shapes, as one bundle.
    pub fn send(&self, root: (Vec3, Quat), bones: &[(String, Vec3, Quat)], blends: &[(String, f32)]) -> Result<(), String> {
        let pose = |address: &str, name: &str, p: Vec3, q: Quat| {
            // to Unity's space: the mirror is its own undo
            let (p, q) = from_unity(p, q);
            Message { address: address.into(), args: vec![Arg::Str(name.into()), Arg::Float(p.x), Arg::Float(p.y), Arg::Float(p.z), Arg::Float(q.x), Arg::Float(q.y), Arg::Float(q.z), Arg::Float(q.w)] }
        };
        let mut ms = vec![pose("/VMC/Ext/Root/Pos", "root", root.0, root.1)];
        ms.extend(bones.iter().map(|(n, p, q)| pose("/VMC/Ext/Bone/Pos", n, *p, *q)));
        ms.extend(blends.iter().map(|(n, v)| Message { address: "/VMC/Ext/Blend/Val".into(), args: vec![Arg::Str(n.clone()), Arg::Float(*v)] }));
        ms.push(Message { address: "/VMC/Ext/Blend/Apply".into(), args: Vec::new() });
        ms.push(Message { address: "/VMC/Ext/OK".into(), args: vec![Arg::Int(1)] });
        self.socket.send_to(&bundle(&ms), &self.to).map(|_| ()).map_err(|e| format!("can't send live motion to {}: {e}", self.to))
    }
}

/// Unity's humanoid bone name for a VRM one ("leftUpperArm" is "LeftUpperArm").
pub fn unity_name(vrm: &str) -> String {
    let mut c = vrm.chars();
    c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
}

/// Live motion on a character (on the entity with its `ModelNodes`): bones turned as the source's, the face's
/// shapes set by strength. Saved in levels (the port and bones; the socket opens when the game runs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveLink {
    pub port: u16,
    /// The character's humanoid bones (VRM name, node), as `rig::ControlRig::for_humanoid` makes.
    pub bones: Vec<(String, usize)>,
    /// Bones turned (else only the face).
    pub body: bool,
    /// What happened (listening on, nothing heard yet, a port in use): shown, never a crash.
    #[serde(skip)]
    pub status: String,
}

impl Default for LiveLink {
    fn default() -> LiveLink {
        LiveLink { port: VMC_PORT, bones: Vec::new(), body: true, status: String::new() }
    }
}

/// A character's humanoid bones (VRM name, node), for `LiveLink::bones`.
pub fn humanoid_bones(file: &hearth_assets::ModelFile) -> Vec<(String, usize)> {
    file.humanoid.clone()
}

/// Applies a live frame's bone turns to a character's bones (local turns, by humanoid name); gives how many.
pub fn apply_frame(w: &mut hearth_world::World, nodes: &crate::ModelNodes, bones: &[(String, usize)], frame: &LiveFrame) -> usize {
    let mut n = 0;
    for (vrm, node) in bones {
        let Some((_, q)) = frame.bones.get(&unity_name(vrm)) else { continue };
        let Some(Some(e)) = nodes.nodes.get(*node) else { continue };
        if let Some(t) = w.get_mut::<hearth_world::Transform>(*e) {
            t.rotation = *q;
            n += 1;
        }
    }
    n
}

/// Each character's open VMC socket (kept out of `LiveLink`, which is saved).
#[derive(Default)]
pub struct LiveSockets(pub HashMap<hearth_world::Entity, VmcReceiver>);

/// The `live link` system (each frame): reads what's arrived and applies it.
pub fn system(w: &mut hearth_world::World) {
    let links: Vec<(hearth_world::Entity, LiveLink)> = w.query::<LiveLink>().map(|(e, l)| (e, l.clone())).collect();
    if links.is_empty() {
        return;
    }
    let mut sockets = w.remove_resource::<LiveSockets>().unwrap_or_default();
    for (e, link) in links {
        let status = match sockets.0.get_mut(&e) {
            Some(r) => {
                r.poll();
                if r.frame.messages == 0 { format!("listening on port {}: nothing heard yet (start the motion app and point it here)", r.port()) } else { format!("live from port {}", r.port()) }
            }
            None => match VmcReceiver::listen(link.port) {
                Ok(r) => {
                    let s = format!("listening on port {}", r.port());
                    sockets.0.insert(e, r);
                    s
                }
                Err(err) => err,
            },
        };
        if let (Some(r), Some(nodes)) = (sockets.0.get(&e), w.get::<crate::ModelNodes>(e).cloned()) {
            if link.body {
                apply_frame(w, &nodes, &link.bones, &r.frame);
            }
        }
        if let Some(l) = w.get_mut::<LiveLink>(e) {
            l.status = status;
        }
    }
    w.insert_resource(sockets);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc_messages_and_bundles_read_back_as_they_were_sent() {
        let m = Message { address: "/VMC/Ext/Bone/Pos".into(), args: vec![Arg::Str("Head".into()), Arg::Float(0.5), Arg::Int(-3)] };
        assert_eq!(decode(&encode(&m)), vec![m.clone()]);
        assert_eq!(encode(&m).len() % 4, 0);
        let b = bundle(&[m.clone(), Message { address: "/VMC/Ext/OK".into(), args: vec![Arg::Int(1)] }]);
        assert_eq!(decode(&b).len(), 2);
        assert!(decode(b"junk").is_empty(), "junk is left out, not a crash");
        assert_eq!(unity_name("leftUpperArm"), "LeftUpperArm");
        // Unity's space mirrored to glTF's and back.
        let (p, q) = from_unity(Vec3::new(1.0, 2.0, 3.0), Quat::from_rotation_y(0.5));
        assert_eq!(p, Vec3::new(-1.0, 2.0, 3.0));
        assert!(q.abs_diff_eq(Quat::from_rotation_y(-0.5), 1e-6));
    }

    #[test]
    fn a_pose_sent_over_the_network_arrives_as_it_was() {
        let Ok(mut rx) = VmcReceiver::listen(0) else { return };
        let tx = VmcSender::new(&format!("127.0.0.1:{}", rx.port())).unwrap();
        let q = Quat::from_rotation_z(0.7);
        tx.send((Vec3::new(0.0, 0.0, 1.0), Quat::IDENTITY), &[("LeftUpperArm".into(), Vec3::new(0.2, 1.4, 0.0), q)], &[("Blink_L".into(), 0.8)]).unwrap();
        for _ in 0..50 {
            if rx.poll() > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let (p, got) = rx.frame.bones["LeftUpperArm"];
        assert!(got.abs_diff_eq(q, 1e-5) && p.abs_diff_eq(Vec3::new(0.2, 1.4, 0.0), 1e-5), "{p:?} {got:?}");
        assert_eq!(rx.frame.blends["Blink_L"], 0.8);
        assert!(rx.frame.root.is_some());
    }
}
