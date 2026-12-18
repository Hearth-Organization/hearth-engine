//! Co-op over the network (O3DE's Multiplayer, AzNetworking and MultiplayerCompression): one copy of the game is
//! the host and decides everything; others join and see its world as it changes, sending what their players press.
//! For games where every computer runs everything from the same inputs (RTS), `hearth-net`'s rollback is lighter.
//!
//! - The host replicates every entity with `Replicate`: its name, place, parent and the components in the
//!   registry it's given (the level registry, usually), as they change, 20 times a second.
//! - A joining game gets those entities (marked `NetId`), places moving things smoothly between updates, and sends
//!   its held actions and moving axes. The host reads them per player (`Host::held`, `Host::axis`).
//! - Either side can send the other a message of its own (`say`: "opened the door", a chat line).
//! - Joining takes the host's password. Messages are length-prefixed JSON, the larger ones deflated, and the link
//!   is encrypted: each side sends a fresh X25519 key, and both derive the keys (HKDF-SHA256 of the shared secret
//!   and the host's password) that seal every message with ChaCha20-Poly1305. Without the password nobody in between
//!   can read or change anything (a wrong password can't read the host's first reply, and is told so).
//! - Relevance (interest management): with `Host::radius` set (or a thing's own `Relevance`), each player is sent
//!   only what's near the thing they control (nearest first; far things less often), and things that go out of
//!   reach leave their game until they come back. `Relevance::owner_only` keeps a thing to its own player.
//! - Calls on a component (RPCs): a joining game asks the host (`Join::rpc`), which takes only the calls its
//!   `RpcRules` allow (on the caller's own things, or from anyone) and hears them as `NetEvent::Rpc`; the host calls
//!   one player or everyone who has the thing (`Host::rpc`).
//! - Lag compensation: `Join::shoot` sends a shot with the moment its player saw; the host checks it against where
//!   things were then (`lagcomp`, up to `Host::max_rewind`) and hears `NetEvent::Shot`.
//! - A dedicated server runs the host without a window (`server`, the `hearth-server` command).

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};

use glam::Vec3;
use hearth_world::scene::Registry;
use hearth_world::{Entity, Parent, Transform, World};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The version of what travels; a host and a joining game must have the same.
pub const PROTOCOL: u32 = 4;
const COMPRESS_OVER: usize = 512;
const MAX_FRAME: usize = 16 << 20;

/// On the host's entities that others should see.
#[derive(Clone, Copy, Debug, Default)]
pub struct Replicate;

/// Which player controls this thing (their host number): sent with it. On that player's own game it's predicted:
/// it moves from their input at once, and the host's word only corrects it when they've drifted apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlledBy(pub u32);

/// On a joining game: this is the player's own (predicted) thing. Games move only these from local input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Predicted;

/// How far a predicted thing may drift from the host before it's eased back (metres), and how far before it's put
/// straight there.
pub const DRIFT: f32 = 0.35;
pub const TOO_FAR: f32 = 2.0;

/// How far from a player a thing is still sent to them (interest management), on the host's things. Saved in
/// levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Relevance {
    /// Metres from the player's own thing (0: the host's `radius`).
    pub radius: f32,
    /// Only the player who controls it gets it (their inventory, their own sounds).
    pub owner_only: bool,
}

/// Who may make a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Caller {
    /// The player who controls the thing.
    Owner,
    Anyone,
}

/// A call the host takes from players: on which component, which method (`*`: any), from whom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpcRule {
    pub component: String,
    pub method: String,
    pub caller: Caller,
}

/// The calls the host takes (a world resource on the host; none by default).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RpcRules(pub Vec<RpcRule>);

/// On a joining game's copies: the host's number for the entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NetId(pub u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct NetEntity {
    id: u64,
    parent: Option<u64>,
    components: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum ToHost {
    Hello { name: String, password: String, protocol: u32 },
    Input { held: Vec<String>, axes: Vec<(String, f32)> },
    Say { kind: String, data: Value },
    Rpc { entity: u64, component: String, method: String, args: Value },
    Shot { time: f64, origin: Vec3, dir: Vec3, range: f32, tag: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum ToJoiner {
    Welcome { you: u32 },
    Refused { why: String },
    /// `total`: how many things the host shares in all (so a joining game knows how far along it is).
    /// `time`: the host's clock when it was sent (for lag compensation).
    Snapshot { tick: u64, time: f64, changed: Vec<NetEntity>, removed: Vec<u64>, total: usize },
    Say { kind: String, data: Value },
    Rpc { entity: u64, component: String, method: String, args: Value },
}

/// What happened on the network since the last update.
#[derive(Clone, Debug, PartialEq)]
pub enum NetEvent {
    /// A player joined (the host's number for them, their name).
    Joined(u32, String),
    Left(u32, String),
    /// A message: from which player (0: the host), its kind and data.
    Said(u32, String, Value),
    /// The host's entity appeared here (a joining game: load its model with `resolve`).
    Spawned(Entity),
    /// The joining game was turned away, or lost the host.
    Refused(String),
    Disconnected(String),
    /// Something the host sent couldn't be used here (a component this game doesn't have).
    Problem(String),
    /// A call on one thing's component: on the host from a player (`from`), on a joining game from the host (0).
    Rpc { from: u32, entity: Entity, component: String, method: String, args: Value },
    /// A player's call the host turned down, and why.
    RpcRefused { from: u32, why: String },
    /// A player's shot, checked against where things were when they saw them (`rewound_ms` back): what it hit
    /// (the thing, where, how far along), or None.
    Shot { from: u32, tag: String, hit: Option<(Entity, Vec3, f32)>, rewound_ms: f32 },
}

/// The link's seal: the keys each way and how many messages have gone each way (the nonces).
struct Seal {
    out: chacha20poly1305::ChaCha20Poly1305,
    inn: chacha20poly1305::ChaCha20Poly1305,
    sent: u64,
    got: u64,
}

fn nonce(dir: u8, n: u64) -> chacha20poly1305::Nonce {
    let mut b = [0u8; 12];
    b[0] = dir;
    b[4..].copy_from_slice(&n.to_le_bytes());
    b.into()
}

/// The two keys (host to joiner, joiner to host) from the shared secret and the password.
fn derive(shared: &[u8; 32], password: &str) -> ([u8; 32], [u8; 32]) {
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(b"hearth co-op v3"), shared);
    let mut okm = [0u8; 64];
    let _ = hk.expand(password.as_bytes(), &mut okm);
    let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
    a.copy_from_slice(&okm[..32]);
    b.copy_from_slice(&okm[32..]);
    (a, b)
}

/// A link to one other computer: whole messages in and out over a non-blocking TCP stream, sealed.
struct Link {
    stream: TcpStream,
    /// What's come, sealed (whole sealed frames are opened into `inbox`).
    raw: Vec<u8>,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
    /// Messages waiting for the keys (before the other side's key has come).
    waiting: Vec<u8>,
    closed: Option<String>,
    /// Close once what's queued has gone (a refusal).
    closing: bool,
    host: bool,
    password: String,
    secret: Option<x25519_dalek::EphemeralSecret>,
    seal: Option<Seal>,
}

impl Link {
    fn new(stream: TcpStream, host: bool, password: &str) -> std::io::Result<Link> {
        stream.set_nonblocking(true)?;
        let _ = stream.set_nodelay(true);
        let secret = x25519_dalek::EphemeralSecret::random();
        let public = x25519_dalek::PublicKey::from(&secret);
        Ok(Link { stream, raw: Vec::new(), inbox: Vec::new(), outbox: public.as_bytes().to_vec(), waiting: Vec::new(), closed: None, closing: false, host, password: password.to_string(), secret: Some(secret), seal: None })
    }

    /// Seals one plain frame onto the outbox (or keeps it until the keys are made).
    fn put(&mut self, plain: &[u8]) {
        use chacha20poly1305::aead::Aead;
        let Some(seal) = self.seal.as_mut() else {
            self.waiting.extend_from_slice(plain);
            return;
        };
        let dir = if self.host { 1 } else { 2 };
        match seal.out.encrypt(&nonce(dir, seal.sent), plain) {
            Ok(sealed) => {
                seal.sent += 1;
                self.outbox.extend_from_slice(&(sealed.len() as u32).to_le_bytes());
                self.outbox.extend_from_slice(&sealed);
            }
            Err(_) => self.closed = Some("couldn't seal a message".into()),
        }
    }

    /// The other side's key has come: make the keys and send what waited.
    fn keys(&mut self) {
        use chacha20poly1305::KeyInit;
        if self.seal.is_some() || self.raw.len() < 32 {
            return;
        }
        let Some(secret) = self.secret.take() else { return };
        let mut theirs = [0u8; 32];
        theirs.copy_from_slice(&self.raw[..32]);
        self.raw.drain(..32);
        let shared = secret.diffie_hellman(&x25519_dalek::PublicKey::from(theirs));
        let (host_to_join, join_to_host) = derive(shared.as_bytes(), &self.password);
        let (out, inn) = if self.host { (host_to_join, join_to_host) } else { (join_to_host, host_to_join) };
        self.seal = Some(Seal { out: chacha20poly1305::ChaCha20Poly1305::new(&out.into()), inn: chacha20poly1305::ChaCha20Poly1305::new(&inn.into()), sent: 0, got: 0 });
        let waiting = std::mem::take(&mut self.waiting);
        if !waiting.is_empty() {
            self.put(&waiting);
        }
    }

    /// Opens the whole sealed frames that have come into the plain inbox.
    fn open(&mut self) {
        use chacha20poly1305::aead::Aead;
        self.keys();
        let Some(seal) = self.seal.as_mut() else { return };
        let dir = if self.host { 2 } else { 1 };
        while self.raw.len() >= 4 {
            let len = u32::from_le_bytes([self.raw[0], self.raw[1], self.raw[2], self.raw[3]]) as usize;
            if len > MAX_FRAME + 64 {
                self.closed = Some("the other side sent something far too big".into());
                return;
            }
            if self.raw.len() < 4 + len {
                return;
            }
            let sealed: Vec<u8> = self.raw.drain(..4 + len).skip(4).collect();
            match seal.inn.decrypt(&nonce(dir, seal.got), sealed.as_slice()) {
                Ok(plain) => {
                    seal.got += 1;
                    self.inbox.extend_from_slice(&plain);
                }
                Err(_) => {
                    self.closed = Some("can't read what the other side sent: the password doesn't match (or something on the way changed it)".into());
                    return;
                }
            }
        }
    }

    fn send<T: Serialize>(&mut self, msg: &T) {
        let Ok(json) = serde_json::to_vec(msg) else { return };
        let (bytes, flag) = if json.len() > COMPRESS_OVER {
            let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            match z.write_all(&json).and_then(|_| z.finish()) {
                Ok(b) if b.len() < json.len() => (b, 1u32 << 31),
                _ => (json, 0),
            }
        } else {
            (json, 0)
        };
        let mut plain = (bytes.len() as u32 | flag).to_le_bytes().to_vec();
        plain.extend_from_slice(&bytes);
        self.put(&plain);
    }

    /// Sends what it can of what's queued (and closes after a refusal has gone).
    fn flush(&mut self) {
        while !self.outbox.is_empty() && self.closed.is_none() {
            match self.stream.write(&self.outbox) {
                Ok(0) => self.closed = Some("the other side stopped".into()),
                Ok(n) => {
                    self.outbox.drain(..n);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => self.closed = Some(format!("the connection broke ({e})")),
            }
        }
        if self.closing && self.outbox.is_empty() && self.closed.is_none() {
            self.closed = Some("refused".into());
        }
    }

    /// Sends what it can and reads what has come; gives back whole messages.
    fn pump<T: for<'de> Deserialize<'de>>(&mut self) -> Vec<T> {
        self.flush();
        let mut buf = [0u8; 64 * 1024];
        while self.closed.is_none() {
            match self.stream.read(&mut buf) {
                Ok(0) => self.closed = Some("the other side closed the connection".into()),
                Ok(n) => self.raw.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => self.closed = Some(format!("the connection broke ({e})")),
            }
        }
        self.open();
        self.flush();
        let mut out = Vec::new();
        while let Some(head) = self.inbox.get(..4) {
            let word = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
            let (len, zipped) = ((word & !(1 << 31)) as usize, word & (1 << 31) != 0);
            if len > MAX_FRAME {
                self.closed = Some("the other side sent something far too big".into());
                break;
            }
            if self.inbox.len() < 4 + len {
                break;
            }
            let body: Vec<u8> = self.inbox.drain(..4 + len).skip(4).collect();
            let json = if zipped {
                let mut text = Vec::new();
                if std::io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(&body[..]).take(MAX_FRAME as u64), &mut text).is_err() {
                    continue;
                }
                text
            } else {
                body
            };
            if let Ok(m) = serde_json::from_slice(&json) {
                out.push(m);
            }
        }
        out
    }
}

struct Player {
    id: u32,
    name: String,
    link: Link,
    joined: bool,
    sent: HashMap<u64, NetEntity>,
    held: HashSet<String>,
    axes: HashMap<String, f32>,
    addr: Option<SocketAddr>,
    /// Their game has the world and is playing.
    ready: bool,
    /// While joining: how much of the world it has (0 to 1).
    loading: Option<f32>,
    ping_ms: Option<f32>,
    ping_at: Option<std::time::Instant>,
    /// Updates held back by the fake lag, and when each goes.
    delayed: std::collections::VecDeque<(std::time::Instant, ToJoiner)>,
}

/// A joined player, for a lobby: their number, name, where from, how quick the link is and whether they're in.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerInfo {
    pub id: u32,
    pub name: String,
    pub address: String,
    /// On this computer (a second game window).
    pub local: bool,
    pub ping_ms: Option<f32>,
    pub ready: bool,
    /// While joining: how much of the world their game has so far (0 to 1).
    pub loading: Option<f32>,
}

/// The same seed for every player (a world resource the host sends; games build their rooms from it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seed(pub u64);

/// Messages the engine itself sends (not shown to the game as `Said`).
const PING: &str = "hearth:ping";
const PONG: &str = "hearth:pong";
const READY: &str = "hearth:ready";
const LOADING: &str = "hearth:loading";
/// What went wrong in a joined game, sent to the host (given to it as `Said(player, LOG, text)`).
pub const LOG: &str = "hearth:log";
/// The most things sent in one update: a big world goes over a few, so a joining game can say how far along it is
/// and the link isn't held up by one huge message.
pub const MOST_PER_UPDATE: usize = 400;
/// The seed every player uses (also given to the game as `Said(0, "seed", n)`).
pub const SEED: &str = "seed";

/// The host: the game everyone else joins.
pub struct Host {
    listener: TcpListener,
    players: Vec<Player>,
    password: String,
    pub registry: Registry,
    /// Updates sent a second.
    pub rate: f32,
    since: f32,
    tick: u64,
    next_player: u32,
    ids: HashMap<Entity, u64>,
    next_id: u64,
    /// Testing: updates arrive this many milliseconds late, and this share of them (0 to 1) is lost (sent with the
    /// next one instead), to try how the game feels online.
    pub fake_lag_ms: f32,
    pub fake_loss: f32,
    rng: u64,
    since_ping: f32,
    /// Interest management: metres from a player's own thing that things are sent to them (0: everything).
    pub radius: f32,
    /// Things beyond half the radius are updated only every this many updates (1: every one).
    pub far_every: u32,
    /// Lag compensation: how far back a shot may be checked (seconds).
    pub max_rewind: f32,
    /// Where shared things with body shapes were, for checking shots.
    pub history: crate::lagcomp::History,
    /// The host's clock (seconds since it started).
    pub time: f64,
}

impl Host {
    /// Opens for joining on `port` (0: any free one; see `port`), every network the computer is on.
    pub fn listen(port: u16, password: &str, registry: Registry) -> Result<Host, String> {
        Host::listen_on(SocketAddr::from(([0, 0, 0, 0], port)), password, registry)
    }

    pub fn listen_on(addr: SocketAddr, password: &str, registry: Registry) -> Result<Host, String> {
        let listener = TcpListener::bind(addr).map_err(|e| format!("can't host on {addr}: {e} (is another game using that port?)"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(Host { listener, players: Vec::new(), password: password.to_string(), registry, rate: 20.0, since: 0.0, tick: 0, next_player: 1, ids: HashMap::new(), next_id: 1, fake_lag_ms: 0.0, fake_loss: 0.0, rng: 0x9E37_79B9_7F4A_7C15, since_ping: 0.0, radius: 0.0, far_every: 3, max_rewind: 0.5, history: crate::lagcomp::History::default(), time: 0.0 })
    }

    pub fn port(&self) -> u16 {
        self.listener.local_addr().map(|a| a.port()).unwrap_or(0)
    }

    /// The players joined: their numbers and names.
    pub fn players(&self) -> Vec<(u32, String)> {
        self.players.iter().filter(|p| p.joined).map(|p| (p.id, p.name.clone())).collect()
    }

    /// The joined players with where they're from, their ping and whether they're in the game yet.
    pub fn player_info(&self) -> Vec<PlayerInfo> {
        self.players
            .iter()
            .filter(|p| p.joined)
            .map(|p| PlayerInfo { id: p.id, name: p.name.clone(), address: p.addr.map(|a| a.ip().to_string()).unwrap_or_default(), local: p.addr.is_some_and(|a| a.ip().is_loopback()), ping_ms: p.ping_ms, ready: p.ready, loading: p.loading.filter(|_| !p.ready) })
            .collect()
    }

    /// Sends the seed to everyone (and to players who join later, as they join).
    pub fn send_seed(&mut self, w: &mut World, seed: u64) {
        w.insert_resource(Seed(seed));
        self.say(SEED, Value::from(seed));
    }

    fn chance(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A joined player holds this action.
    pub fn held(&self, player: u32, action: &str) -> bool {
        self.players.iter().any(|p| p.id == player && p.held.contains(action))
    }

    /// A joined player's axis.
    pub fn axis(&self, player: u32, name: &str) -> f32 {
        self.players.iter().find(|p| p.id == player).and_then(|p| p.axes.get(name)).copied().unwrap_or(0.0)
    }

    /// A message to every joined player.
    pub fn say(&mut self, kind: &str, data: Value) {
        for p in self.players.iter_mut().filter(|p| p.joined) {
            p.link.send(&ToJoiner::Say { kind: kind.to_string(), data: data.clone() });
        }
    }

    /// A call on one thing's component to one player (`Some(player)`) or everyone who has the thing (`None`).
    /// Players who haven't been sent the thing don't get it (they don't have it).
    pub fn rpc(&mut self, player: Option<u32>, e: Entity, component: &str, method: &str, args: Value) -> Result<(), String> {
        let id = *self.ids.get(&e).ok_or("that thing isn't shared (give it Replicate)")?;
        let mut sent = false;
        for p in self.players.iter_mut().filter(|p| p.joined && player.is_none_or(|n| n == p.id) && p.sent.contains_key(&id)) {
            p.link.send(&ToJoiner::Rpc { entity: id, component: component.to_string(), method: method.to_string(), args: args.clone() });
            sent = true;
        }
        if sent || player.is_none() {
            Ok(())
        } else {
            Err("that player doesn't have the thing (it's out of their reach, or they've left)".into())
        }
    }

    /// The thing a shot from `from` would hit at the host's moment `time` (rewound): the thing and how far along.
    pub fn rewound_ray(&self, w: &World, time: f64, origin: Vec3, dir: Vec3, range: f32, ignore: &[Entity]) -> Option<(Entity, f32)> {
        let places = self.history.at(time);
        let shape_of = |e: Entity| w.get::<hearth_physics::Shape>(e).map(|s| (s.kind.clone(), w.get::<Transform>(e).map(|t| t.scale).unwrap_or(Vec3::ONE)));
        crate::lagcomp::first_hit(&places, shape_of, origin, dir, range, ignore)
    }

    fn record(&mut self, w: &World) {
        let places: Vec<(Entity, Vec3, glam::Quat)> = w
            .query::<Replicate>()
            .map(|(e, _)| e)
            .filter(|e| w.get::<hearth_physics::Shape>(*e).is_some_and(|s| matches!(s.kind, hearth_physics::ShapeKind::Ball { .. } | hearth_physics::ShapeKind::Box { .. } | hearth_physics::ShapeKind::Capsule { .. } | hearth_physics::ShapeKind::Cylinder { .. } | hearth_physics::ShapeKind::Cone { .. })))
            .map(|e| {
                let (_, r, t) = crate::view::world_matrix(w, e).to_scale_rotation_translation();
                (e, t, r)
            })
            .collect();
        self.history.record(self.time, places);
    }

    fn id_of(&mut self, e: Entity) -> u64 {
        if let Some(id) = self.ids.get(&e) {
            return *id;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.ids.insert(e, id);
        id
    }

    /// Lets new players in, reads what they sent and, `rate` times a second, sends each what changed.
    pub fn update(&mut self, w: &World, dt: f32) -> Vec<NetEvent> {
        let mut events = Vec::new();
        self.time += dt as f64;
        self.record(w);
        let by_id: HashMap<u64, Entity> = self.ids.iter().map(|(e, id)| (*id, *e)).collect();
        let mut shots: Vec<(u32, f64, Vec3, Vec3, f32, String)> = Vec::new();
        while let Ok((stream, addr)) = self.listener.accept() {
            if let Ok(link) = Link::new(stream, true, &self.password) {
                let id = self.next_player;
                self.next_player += 1;
                self.players.push(Player { id, name: String::new(), link, joined: false, sent: HashMap::new(), held: HashSet::new(), axes: HashMap::new(), addr: Some(addr), ready: false, loading: None, ping_ms: None, ping_at: None, delayed: Default::default() });
            }
        }
        // How quick each link is (every two seconds).
        self.since_ping += dt;
        if self.since_ping >= 2.0 {
            self.since_ping = 0.0;
            for p in self.players.iter_mut().filter(|p| p.joined) {
                p.ping_at = Some(std::time::Instant::now());
                p.link.send(&ToJoiner::Say { kind: PING.into(), data: Value::Null });
            }
        }
        for p in &mut self.players {
            for m in p.link.pump::<ToHost>() {
                match m {
                    ToHost::Hello { name, password, protocol } => {
                        if protocol != PROTOCOL {
                            p.link.send(&ToJoiner::Refused { why: format!("the host runs a different version of this game's co-op ({PROTOCOL}, yours {protocol})") });
                            p.link.closing = true;
                        } else if password != self.password {
                            p.link.send(&ToJoiner::Refused { why: "that isn't the host's password".into() });
                            p.link.closing = true;
                        } else if !p.joined {
                            p.joined = true;
                            p.name = if name.trim().is_empty() { format!("Player {}", p.id) } else { name.trim().chars().take(32).collect() };
                            p.link.send(&ToJoiner::Welcome { you: p.id });
                            events.push(NetEvent::Joined(p.id, p.name.clone()));
                        }
                    }
                    ToHost::Input { held, axes } if p.joined => {
                        p.held = held.into_iter().collect();
                        p.axes = axes.into_iter().filter(|(_, v)| v.is_finite()).collect();
                    }
                    ToHost::Say { kind, .. } if p.joined && kind == PONG => p.ping_ms = p.ping_at.take().map(|t| t.elapsed().as_secs_f32() * 1000.0),
                    ToHost::Say { kind, .. } if p.joined && kind == READY => p.ready = true,
                    ToHost::Say { kind, data } if p.joined && kind == LOADING => p.loading = data.as_f64().map(|f| (f as f32).clamp(0.0, 1.0)),
                    ToHost::Say { kind, data } if p.joined => events.push(NetEvent::Said(p.id, kind, data)),
                    ToHost::Rpc { entity, component, method, args } if p.joined => {
                        let rules = w.resource::<RpcRules>().map(|r| r.0.as_slice()).unwrap_or(&[]);
                        match rpc_allowed(w, &self.registry, rules, by_id.get(&entity).copied(), p.id, &component, &method) {
                            Ok(e) => events.push(NetEvent::Rpc { from: p.id, entity: e, component, method, args }),
                            Err(why) => events.push(NetEvent::RpcRefused { from: p.id, why }),
                        }
                    }
                    ToHost::Shot { time, origin, dir, range, tag } if p.joined => shots.push((p.id, time, origin, dir, range, tag)),
                    _ => {}
                }
            }
        }
        // Shots, each checked against where things were when its player saw them.
        for (from, time, origin, dir, range, tag) in shots {
            let at = time.clamp(self.time - self.max_rewind.max(0.0) as f64, self.time);
            let own: Vec<Entity> = w.query::<ControlledBy>().filter(|(_, c)| c.0 == from).map(|(e, _)| e).collect();
            let hit = if origin.is_finite() && dir.is_finite() && range.is_finite() {
                self.rewound_ray(w, at, origin, dir, range.clamp(0.0, 10_000.0), &own).map(|(e, t)| (e, origin + dir.normalize_or_zero() * t, t))
            } else {
                None
            };
            events.push(NetEvent::Shot { from, tag, hit, rewound_ms: ((self.time - at) * 1000.0) as f32 });
        }
        self.since += dt;
        if self.since >= 1.0 / self.rate.max(1.0) {
            self.since = 0.0;
            self.tick += 1;
            self.send_changes(w);
        }
        // Updates held back by the fake lag go when they're due; then what's queued (a refusal included) is sent
        // before letting go of closed links.
        let now = std::time::Instant::now();
        for p in &mut self.players {
            while p.delayed.front().is_some_and(|(due, _)| *due <= now) {
                if let Some((_, m)) = p.delayed.pop_front() {
                    p.link.send(&m);
                }
            }
            p.link.flush();
        }
        let (gone, kept): (Vec<Player>, Vec<Player>) = std::mem::take(&mut self.players).into_iter().partition(|p| p.link.closed.is_some());
        self.players = kept;
        for p in gone.into_iter().filter(|p| p.joined) {
            events.push(NetEvent::Left(p.id, p.name));
        }
        events
    }

    fn send_changes(&mut self, w: &World) {
        let shared: Vec<Entity> = w.query::<Replicate>().map(|(e, _)| e).collect();
        self.ids.retain(|e, _| w.is_alive(*e) && w.has::<Replicate>(*e));
        let mut now: HashMap<u64, NetEntity> = HashMap::new();
        // For relevance: each thing's top shared parent, where that is, and who controls it.
        let mut reach: HashMap<u64, (Vec3, Option<u32>, Relevance)> = HashMap::new();
        for e in shared {
            let id = self.id_of(e);
            let parent = w.get::<Parent>(e).map(|p| p.0).filter(|p| w.has::<Replicate>(*p)).map(|p| self.id_of(p));
            now.insert(id, NetEntity { id, parent, components: self.registry.save_one(w, e) });
            let mut top = e;
            for _ in 0..64 {
                match w.get::<Parent>(top).map(|p| p.0).filter(|p| w.has::<Replicate>(*p)) {
                    Some(up) => top = up,
                    None => break,
                }
            }
            let at = crate::view::world_matrix(w, top).w_axis.truncate();
            reach.insert(id, (at, w.get::<ControlledBy>(top).map(|c| c.0), w.get::<Relevance>(top).copied().unwrap_or_default()));
        }
        // Each player's own place (the first shared thing they control).
        let views: HashMap<u32, Vec3> = w.query::<ControlledBy>().filter(|(e, _)| w.has::<Replicate>(*e)).map(|(e, c)| (c.0, crate::view::world_matrix(w, e).w_axis.truncate())).collect();
        let (radius, far_every) = (self.radius, self.far_every.max(1) as u64);
        let tick = self.tick;
        let lost: Vec<bool> = (0..self.players.len()).map(|_| self.chance() < self.fake_loss).collect();
        let lag = std::time::Duration::from_secs_f32(self.fake_lag_ms.max(0.0) / 1000.0);
        for (k, p) in self.players.iter_mut().enumerate().filter(|(_, p)| p.joined) {
            // A lost update: what changed goes with the next one instead.
            if lost[k] {
                continue;
            }
            // What this player should have: everything, or what's in reach of their own thing.
            let view = views.get(&p.id).copied();
            let wanted = |id: &u64| -> Option<f32> {
                let Some((at, owner, rel)) = reach.get(id) else { return Some(0.0) };
                if rel.owner_only && *owner != Some(p.id) {
                    return None;
                }
                let r = if rel.radius > 0.0 { rel.radius } else { radius };
                let Some(v) = view else { return Some(0.0) };
                let d = at.distance(v);
                (r <= 0.0 || d <= r || *owner == Some(p.id)).then_some(d)
            };
            let mine: HashMap<u64, f32> = now.keys().filter_map(|id| wanted(id).map(|d| (*id, d))).collect();
            let mut changed: Vec<(f32, NetEntity)> = now
                .values()
                .filter(|n| mine.contains_key(&n.id) && p.sent.get(&n.id) != Some(*n))
                // Far things already there wait for every few updates.
                .filter(|n| radius <= 0.0 || !p.sent.contains_key(&n.id) || mine[&n.id] <= radius * 0.5 || tick.is_multiple_of(far_every))
                .map(|n| (mine[&n.id], n.clone()))
                .collect();
            // Parents before children, so a child always finds its parent (a child whose parent isn't sent yet
            // waits for the next update); then the nearest first.
            changed.sort_by(|a, b| (a.1.parent.is_some(), a.0, a.1.id).partial_cmp(&(b.1.parent.is_some(), b.0, b.1.id)).unwrap_or(std::cmp::Ordering::Equal));
            let changed: Vec<NetEntity> = changed.into_iter().map(|(_, n)| n).collect();
            let mut going: Vec<NetEntity> = Vec::new();
            for n in changed {
                if going.len() >= MOST_PER_UPDATE {
                    break;
                }
                let parent_there = n.parent.is_none_or(|q| p.sent.contains_key(&q) || going.iter().any(|g| g.id == q));
                if parent_there {
                    going.push(n);
                }
            }
            let mut removed: Vec<u64> = p.sent.keys().filter(|id| !mine.contains_key(id)).copied().collect();
            removed.sort();
            if going.is_empty() && removed.is_empty() {
                continue;
            }
            for id in &removed {
                p.sent.remove(id);
            }
            for n in &going {
                p.sent.insert(n.id, n.clone());
            }
            let m = ToJoiner::Snapshot { tick, time: self.time, changed: going, removed, total: mine.len() };
            if lag.is_zero() {
                p.link.send(&m);
            } else {
                p.delayed.push_back((std::time::Instant::now() + lag, m));
            }
        }
    }
}

/// Whether the host takes a player's call: the thing is there and has the component, and a rule lets this player
/// make it. The thing, or why not (in plain words).
fn rpc_allowed(w: &World, registry: &Registry, rules: &[RpcRule], e: Option<Entity>, player: u32, component: &str, method: &str) -> Result<Entity, String> {
    let e = e.filter(|e| w.is_alive(*e)).ok_or_else(|| format!("{component}.{method}: that thing is gone"))?;
    if !registry.save_one(w, e).contains_key(component) {
        return Err(format!("{component}.{method}: that thing has no {component}"));
    }
    let owner = w.get::<ControlledBy>(e).map(|c| c.0);
    let allowed = rules.iter().any(|r| r.component == component && (r.method == "*" || r.method == method) && (r.caller == Caller::Anyone || owner == Some(player)));
    if allowed {
        Ok(e)
    } else if rules.iter().any(|r| r.component == component && (r.method == "*" || r.method == method)) {
        Err(format!("{component}.{method}: only the player who controls it may call that"))
    } else {
        Err(format!("{component}.{method}: the host doesn't take that call from players (add it to RpcRules)"))
    }
}

/// A game joined to a host.
pub struct Join {
    link: Link,
    pub registry: Registry,
    /// The host's number for this player, once let in.
    pub me: Option<u32>,
    map: HashMap<u64, Entity>,
    /// Where moving things are heading (they glide there between updates).
    heading: HashMap<Entity, Transform>,
    /// The player's own things that drifted from the host: eased back there.
    nudge: HashMap<Entity, Vec3>,
    since_input: f32,
    name: String,
    password: String,
    hello: bool,
    /// Told the host it has the world.
    ready_sent: bool,
    /// The host's clock in the last update taken in.
    host_time: f64,
}

impl Join {
    /// Connects to a host (an address like "100.64.0.7:47900" or "pc-name:47900").
    pub fn connect(addr: &str, name: &str, password: &str, registry: Registry) -> Result<Join, String> {
        use std::net::ToSocketAddrs;
        let target = addr.to_socket_addrs().map_err(|e| format!("can't find {addr}: {e}"))?.next().ok_or_else(|| format!("can't find {addr}"))?;
        let stream = TcpStream::connect_timeout(&target, std::time::Duration::from_secs(5)).map_err(|e| format!("can't reach the host at {addr}: {e} (is it hosting, and on the same network or Tailscale?)"))?;
        let link = Link::new(stream, false, password).map_err(|e| e.to_string())?;
        Ok(Join { link, registry, me: None, map: HashMap::new(), heading: HashMap::new(), nudge: HashMap::new(), since_input: 0.0, name: name.to_string(), password: password.to_string(), hello: false, ready_sent: false, host_time: 0.0 })
    }

    /// A message to the host.
    pub fn say(&mut self, kind: &str, data: Value) {
        self.link.send(&ToHost::Say { kind: kind.to_string(), data });
    }

    /// A call on one of the host's things (its copy here), for the host to take if its rules allow.
    pub fn rpc(&mut self, e: Entity, component: &str, method: &str, args: Value) -> Result<(), String> {
        let id = self.map.iter().find(|(_, x)| **x == e).map(|(id, _)| *id).ok_or("that thing isn't one of the host's")?;
        self.link.send(&ToHost::Rpc { entity: id, component: component.to_string(), method: method.to_string(), args });
        Ok(())
    }

    /// The host's moment this player is seeing: things glide towards the host's last update, about a fifteenth of
    /// a second behind it.
    pub fn view_time(&self) -> f64 {
        (self.host_time - 1.0 / 15.0).max(0.0)
    }

    /// A shot from here (`origin`, along `dir`, up to `range` metres), checked by the host against what this player
    /// saw; the host hears it as `NetEvent::Shot` with `tag`.
    pub fn shoot(&mut self, origin: Vec3, dir: Vec3, range: f32, tag: &str) {
        self.link.send(&ToHost::Shot { time: self.view_time(), origin, dir, range, tag: tag.to_string() });
    }

    /// The local copy of one of the host's entities.
    pub fn entity(&self, host_id: u64) -> Option<Entity> {
        self.map.get(&host_id).copied()
    }

    /// Sends this player's input (30 times a second), takes in the host's changes and glides moving things.
    pub fn update(&mut self, w: &mut World, dt: f32) -> Vec<NetEvent> {
        let mut events = Vec::new();
        if !self.hello {
            self.hello = true;
            self.link.send(&ToHost::Hello { name: self.name.clone(), password: self.password.clone(), protocol: PROTOCOL });
        }
        self.since_input += dt;
        if self.me.is_some() && self.since_input >= 1.0 / 30.0 {
            self.since_input = 0.0;
            if let Some(input) = w.resource::<crate::Input>() {
                self.link.send(&ToHost::Input { held: input.held_actions(), axes: input.moving_axes() });
            }
        }
        for m in self.link.pump::<ToJoiner>() {
            match m {
                ToJoiner::Welcome { you } => self.me = Some(you),
                ToJoiner::Refused { why } => events.push(NetEvent::Refused(why)),
                ToJoiner::Say { kind, data } if kind == PING => self.link.send(&ToHost::Say { kind: PONG.into(), data }),
                ToJoiner::Say { kind, data } => {
                    if kind == SEED {
                        if let Some(n) = data.as_u64() {
                            w.insert_resource(Seed(n));
                        }
                    }
                    events.push(NetEvent::Said(0, kind, data));
                }
                ToJoiner::Rpc { entity, component, method, args } => match self.map.get(&entity) {
                    Some(e) => events.push(NetEvent::Rpc { from: 0, entity: *e, component, method, args }),
                    None => events.push(NetEvent::Problem(format!("the host called {component}.{method} on a thing this game doesn't have"))),
                },
                ToJoiner::Snapshot { changed, removed, total, time, .. } => {
                    self.host_time = self.host_time.max(time);
                    // How far along: the things it has of all the host shares; ready once it has them all.
                    let new = changed.iter().filter(|n| !self.map.contains_key(&n.id)).count();
                    let gone = removed.iter().filter(|id| self.map.contains_key(id)).count();
                    let have = (self.map.len() + new).saturating_sub(gone);
                    if !self.ready_sent {
                        if have >= total {
                            self.ready_sent = true;
                            self.link.send(&ToHost::Say { kind: READY.into(), data: Value::Null });
                        } else {
                            let f = have as f64 / total.max(1) as f64;
                            self.link.send(&ToHost::Say { kind: LOADING.into(), data: Value::from((f * 100.0).floor() / 100.0) });
                        }
                    }
                    for id in removed {
                        if let Some(e) = self.map.remove(&id) {
                            self.heading.remove(&e);
                            w.despawn(e);
                        }
                    }
                    for n in changed {
                        let (e, new) = match self.map.get(&n.id).filter(|e| w.is_alive(**e)) {
                            Some(e) => (*e, false),
                            None => {
                                let e = w.spawn();
                                w.insert(e, NetId(n.id));
                                self.map.insert(n.id, e);
                                (e, true)
                            }
                        };
                        let mut comps = n.components.clone();
                        let mine = self.me.is_some() && comps.get("ControlledBy").and_then(|c| serde_json::from_value::<ControlledBy>(c.clone()).ok()).map(|c| c.0) == self.me;
                        // A thing already here glides to its new place instead of jumping.
                        let target = comps.get("Transform").and_then(|t| serde_json::from_value::<Transform>(t.clone()).ok());
                        if let (false, Some(t)) = (new, target) {
                            comps.remove("Transform");
                            if mine {
                                // The player's own: it's where their input put it, unless the host says it's far off.
                                let here = w.get::<Transform>(e).map(|x| x.translation).unwrap_or(t.translation);
                                let off = here.distance(t.translation);
                                if off > TOO_FAR {
                                    if let Some(x) = w.get_mut::<Transform>(e) {
                                        x.translation = t.translation;
                                    }
                                    self.nudge.remove(&e);
                                } else if off > DRIFT {
                                    self.nudge.insert(e, t.translation);
                                }
                            } else {
                                self.heading.insert(e, t);
                            }
                        }
                        if mine && !w.has::<Predicted>(e) {
                            w.insert(e, Predicted);
                        }
                        for note in self.registry.load_some(w, e, &comps) {
                            events.push(NetEvent::Problem(note));
                        }
                        let parent = n.parent.and_then(|p| self.map.get(&p).copied());
                        if w.get::<Parent>(e).map(|p| p.0) != parent {
                            let _ = w.set_parent(e, parent);
                        }
                        if new {
                            events.push(NetEvent::Spawned(e));
                        }
                    }
                }
            }
        }
        // Own things that drifted: eased back towards the host's word, gently (the player keeps moving meanwhile).
        let slow = 1.0 - (-dt * 4.0).exp();
        self.nudge.retain(|e, to| {
            let Some(t) = w.get_mut::<Transform>(*e) else { return false };
            t.translation = t.translation.lerp(*to, slow);
            t.translation.distance(*to) > DRIFT * 0.5
        });
        let k = 1.0 - (-dt * 15.0).exp();
        self.heading.retain(|e, to| {
            let Some(t) = w.get_mut::<Transform>(*e) else { return false };
            t.translation = t.translation.lerp(to.translation, k);
            t.rotation = t.rotation.slerp(to.rotation, k);
            t.scale = t.scale.lerp(to.scale, k);
            t.translation.distance(to.translation) > 1e-4 || t.rotation.angle_between(to.rotation) > 1e-4
        });
        if let Some(why) = self.link.closed.take() {
            // Closed after the keys were made but before anything could be read: the host couldn't open our hello,
            // so the passwords differ (the keys are made from it).
            let unread = self.link.seal.as_ref().is_some_and(|s| s.got == 0);
            if self.me.is_none() && (unread || why.contains("password")) {
                events.push(NetEvent::Refused("that isn't the host's password".into()));
            } else {
                events.push(NetEvent::Disconnected(why));
            }
        }
        events
    }
}

/// What the network did this frame (a world resource the host and join systems fill; the game reads it).
#[derive(Clone, Debug, Default)]
pub struct NetEvents(pub Vec<NetEvent>);

/// What the network did in the last frame the game ran (the editor's co-op test reads it).
#[derive(Clone, Debug, Default)]
pub struct LastEvents(pub Vec<NetEvent>);

/// Marks everything a level holds for sharing (not a model's insides: those come from its file on each computer).
pub fn share_level(w: &mut World) {
    let all: Vec<Entity> = w.entities().into_iter().filter(|&e| !w.has::<crate::models::FromModel>(e) && !w.has::<NetId>(e)).collect();
    for e in all {
        w.insert(e, Replicate);
    }
}

/// The `hosting` system: lets players in and sends them the world (when a `Host` resource is there).
pub fn host_system(w: &mut World) {
    let Some(mut host) = w.remove_resource::<Host>() else { return };
    let dt = w.resource::<hearth_world::Time>().map(|t| t.delta).unwrap_or(0.0);
    let events = host.update(w, dt);
    w.insert_resource(host);
    if let Some(n) = w.resource_mut::<NetEvents>() {
        n.0.extend(events);
    } else {
        w.insert_resource(NetEvents(events));
    }
}

/// The `joined` system: takes in the host's world and sends this player's input (when a `Join` resource is there).
pub fn join_system(w: &mut World) {
    let Some(mut join) = w.remove_resource::<Join>() else { return };
    let dt = w.resource::<hearth_world::Time>().map(|t| t.delta).unwrap_or(0.0);
    let events = join.update(w, dt);
    w.insert_resource(join);
    if let Some(n) = w.resource_mut::<NetEvents>() {
        n.0.extend(events);
    } else {
        w.insert_resource(NetEvents(events));
    }
}
