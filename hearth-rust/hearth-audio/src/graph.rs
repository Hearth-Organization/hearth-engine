//! Sound graphs (the MetaSounds idea, our own build): a sound made while it plays from a graph of nodes, not a
//! recording. Oscillators, noise, envelopes, filters, gain, mixing, delay, drive and value ranges, wired together,
//! with parameters the game sets while it plays (an engine's rpm, the wind's strength, a laser's charge). Played
//! through Kira like any other sound (`Audio::play_graph`, the handle sets parameters and stops it), rendered
//! offline for the editor's preview and for saving as a `.wav`, saved as `.hsound` files.
//!
//! Cheap by design (the i3 laptop): one number per node per sample, no allocation while playing; the editor shows
//! each graph's cost.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// An oscillator's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wave {
    Sine,
    Saw,
    Square,
    Triangle,
}

/// A filter's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterKind {
    LowPass,
    HighPass,
    BandPass,
}

/// Where an input comes from: a fixed value or another node's output.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum In {
    Value(f32),
    Node(usize),
}

impl In {
    fn node(&self) -> Option<usize> {
        match self {
            In::Node(k) => Some(*k),
            In::Value(_) => None,
        }
    }
}

/// What a node does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Node {
    /// A value the game sets while it plays, kept between `min` and `max`.
    Param { name: String, default: f32, min: f32, max: f32 },
    /// A tone: `freq` in hertz, `amp` its loudness (0 to 1).
    Oscillator { wave: Wave, freq: In, amp: In },
    /// Hiss (white) or rumble (pink).
    Noise { amp: In, pink: bool },
    /// Rises over `attack`, falls to `sustain` over `decay`, holds until `hold` seconds after the start, then fades
    /// over `release` (0 to 1).
    Envelope { attack: f32, decay: f32, sustain: f32, hold: f32, release: f32 },
    /// Keeps the low, high or middle sounds (`cutoff` in hertz).
    Filter { filter: FilterKind, input: In, cutoff: In, q: f32 },
    /// `input` × `gain`.
    Gain { input: In, gain: In },
    /// `a` + `b` + `c`.
    Mix { a: In, b: In, c: In },
    /// An echo: `time` seconds later, fed back by `feedback`, mixed in by `mix`.
    Delay { input: In, time: f32, feedback: f32, mix: f32 },
    /// Soft clipping (`amount` 1: gentle, 10: fuzz).
    Drive { input: In, amount: In },
    /// Maps a value from one range to another (rpm 800–6000 to 40–180 Hz).
    Range { input: In, from: [f32; 2], to: [f32; 2] },
}

impl Node {
    pub fn title(&self) -> &'static str {
        match self {
            Node::Param { .. } => "Parameter",
            Node::Oscillator { .. } => "Oscillator",
            Node::Noise { .. } => "Noise",
            Node::Envelope { .. } => "Envelope",
            Node::Filter { .. } => "Filter",
            Node::Gain { .. } => "Gain",
            Node::Mix { .. } => "Mix",
            Node::Delay { .. } => "Delay",
            Node::Drive { .. } => "Drive",
            Node::Range { .. } => "Range",
        }
    }

    /// Its inputs, by name.
    pub fn inputs(&self) -> Vec<(&'static str, In)> {
        match self {
            Node::Param { .. } | Node::Envelope { .. } => Vec::new(),
            Node::Oscillator { freq, amp, .. } => vec![("freq", *freq), ("amp", *amp)],
            Node::Noise { amp, .. } => vec![("amp", *amp)],
            Node::Filter { input, cutoff, .. } => vec![("input", *input), ("cutoff", *cutoff)],
            Node::Gain { input, gain } => vec![("input", *input), ("gain", *gain)],
            Node::Mix { a, b, c } => vec![("a", *a), ("b", *b), ("c", *c)],
            Node::Delay { input, .. } => vec![("input", *input)],
            Node::Drive { input, amount } => vec![("input", *input), ("amount", *amount)],
            Node::Range { input, .. } => vec![("input", *input)],
        }
    }

    /// Its inputs to change, by name.
    pub fn inputs_mut(&mut self) -> Vec<(&'static str, &mut In)> {
        match self {
            Node::Param { .. } | Node::Envelope { .. } => Vec::new(),
            Node::Oscillator { freq, amp, .. } => vec![("freq", freq), ("amp", amp)],
            Node::Noise { amp, .. } => vec![("amp", amp)],
            Node::Filter { input, cutoff, .. } => vec![("input", input), ("cutoff", cutoff)],
            Node::Gain { input, gain } => vec![("input", input), ("gain", gain)],
            Node::Mix { a, b, c } => vec![("a", a), ("b", b), ("c", c)],
            Node::Delay { input, .. } => vec![("input", input)],
            Node::Drive { input, amount } => vec![("input", input), ("amount", amount)],
            Node::Range { input, .. } => vec![("input", input)],
        }
    }
}

/// A node and where the editor draws it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub node: Node,
    #[serde(default)]
    pub at: [f32; 2],
}

/// A sound graph (a `.hsound` file).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundGraph {
    pub name: String,
    pub nodes: Vec<Placed>,
    /// The node that is heard.
    pub output: Option<usize>,
    /// Loudness at the end (0 to 1).
    pub volume: f32,
    /// Seconds it plays (0: until it's stopped).
    pub length: f32,
}

impl Default for SoundGraph {
    fn default() -> SoundGraph {
        SoundGraph { name: String::new(), nodes: Vec::new(), output: None, volume: 0.8, length: 1.0 }
    }
}

/// A parameter's value (an f32 kept as bits, so the game and the sound can share it without locks).
#[derive(Debug)]
pub struct Params {
    names: Vec<String>,
    values: Vec<AtomicU32>,
    stop: AtomicBool,
}

impl Params {
    fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }
}

impl SoundGraph {
    pub fn add(&mut self, node: Node, at: [f32; 2]) -> usize {
        self.nodes.push(Placed { node, at });
        self.nodes.len() - 1
    }

    /// The order to work the nodes out in (every node after the nodes it listens to), or why there's none.
    pub fn order(&self) -> Result<Vec<usize>, String> {
        let n = self.nodes.len();
        let mut needs: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (k, p) in self.nodes.iter().enumerate() {
            for (name, i) in p.node.inputs() {
                if let Some(j) = i.node() {
                    if j >= n {
                        return Err(format!("{} {}'s {name} is wired to a node that isn't there", p.node.title(), k + 1));
                    }
                    needs[k].push(j);
                }
            }
        }
        let mut order = Vec::with_capacity(n);
        let mut state = vec![0u8; n];
        fn visit(k: usize, needs: &[Vec<usize>], state: &mut [u8], order: &mut Vec<usize>) -> bool {
            match state[k] {
                1 => return false,
                2 => return true,
                _ => {}
            }
            state[k] = 1;
            for &j in &needs[k] {
                if !visit(j, needs, state, order) {
                    return false;
                }
            }
            state[k] = 2;
            order.push(k);
            true
        }
        for (k, p) in self.nodes.iter().enumerate() {
            if !visit(k, &needs, &mut state, &mut order) {
                return Err(format!("{} {} is wired back into itself (a loop): sounds can only flow one way", p.node.title(), k + 1));
            }
        }
        Ok(order)
    }

    /// What's wrong with it, in plain words (None: it plays).
    pub fn problem(&self) -> Option<String> {
        match self.output {
            None => return Some("nothing is heard yet: pick the node to hear (Make it the output)".into()),
            Some(o) if o >= self.nodes.len() => return Some("the output is a node that isn't there".into()),
            _ => {}
        }
        self.order().err()
    }

    /// The parameters the game can set, with their defaults.
    pub fn params(&self) -> Vec<(String, f32)> {
        self.nodes
            .iter()
            .filter_map(|p| match &p.node {
                Node::Param { name, default, .. } => Some((name.clone(), *default)),
                _ => None,
            })
            .collect()
    }

    /// How much work it is: nodes worked out each sample (the editor shows it; under 40 is light on the laptop).
    pub fn cost(&self) -> usize {
        self.nodes.iter().map(|p| if matches!(p.node, Node::Filter { .. } | Node::Delay { .. }) { 2 } else { 1 }).sum()
    }

    pub fn load(path: &Path) -> Result<SoundGraph, String> {
        match hearth_save::load(path) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).map_err(|e| format!("{}: {e}", path.display())),
            hearth_save::Loaded::Missing => Err(format!("there's no sound graph at {}", path.display())),
            hearth_save::Loaded::Broken(why) => Err(why),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        hearth_save::save_whole(path, &v, false)
    }
}

#[derive(Clone, Debug, Default)]
struct State {
    phase: f32,
    ic1: f32,
    ic2: f32,
    pink: [f32; 3],
    buf: Vec<f32>,
    pos: usize,
}

/// The longest echo (seconds at 48 kHz; at higher rates it's shorter).
const MOST_DELAY: f32 = 2.0;

/// A graph playing: worked out one sample at a time.
pub struct Voice {
    nodes: Vec<Node>,
    order: Vec<usize>,
    state: Vec<State>,
    values: Vec<f32>,
    param_slot: Vec<Option<usize>>,
    params: Arc<Params>,
    out: usize,
    volume: f32,
    length: f32,
    time: f32,
    rng: u32,
}

impl Voice {
    /// Ready to play (everything allocated now, nothing while playing). Also the shared parameters.
    pub fn new(graph: &SoundGraph) -> Result<(Voice, Arc<Params>), String> {
        if let Some(p) = graph.problem() {
            return Err(p);
        }
        let order = graph.order()?;
        let nodes: Vec<Node> = graph.nodes.iter().map(|p| p.node.clone()).collect();
        let names: Vec<String> = graph.params().into_iter().map(|(n, _)| n).collect();
        let values = graph.params().into_iter().map(|(_, v)| AtomicU32::new(v.to_bits())).collect();
        let params = Arc::new(Params { names: names.clone(), values, stop: AtomicBool::new(false) });
        let state = nodes
            .iter()
            .map(|n| match n {
                Node::Delay { .. } => State { buf: vec![0.0; (MOST_DELAY * 48_000.0) as usize + 1], ..State::default() },
                _ => State::default(),
            })
            .collect();
        let param_slot = nodes
            .iter()
            .map(|n| match n {
                Node::Param { name, .. } => names.iter().position(|x| x == name),
                _ => None,
            })
            .collect();
        let n = nodes.len();
        Ok((
            Voice { nodes, order, state, values: vec![0.0; n], param_slot, params: params.clone(), out: graph.output.unwrap_or(0), volume: graph.volume.clamp(0.0, 2.0), length: graph.length.max(0.0), time: 0.0, rng: 0x1234_5679 },
            params,
        ))
    }

    /// Done: stopped, or played its length (and its last echo).
    pub fn finished(&self) -> bool {
        self.params.stop.load(Ordering::Relaxed) || (self.length > 0.0 && self.time >= self.length)
    }

    /// The next sample, `dt` seconds after the last.
    pub fn next(&mut self, dt: f32) -> f32 {
        let rate = 1.0 / dt.max(1e-6);
        let order = std::mem::take(&mut self.order);
        for &k in &order {
            let get = |i: &In, values: &[f32]| match i {
                In::Value(v) => *v,
                In::Node(j) => values.get(*j).copied().unwrap_or(0.0),
            };
            let v = match &self.nodes[k] {
                Node::Param { default, min, max, .. } => {
                    let raw = self.param_slot[k].and_then(|s| self.params.values.get(s)).map(|a| f32::from_bits(a.load(Ordering::Relaxed))).unwrap_or(*default);
                    if raw.is_finite() {
                        raw.clamp(min.min(*max), max.max(*min))
                    } else {
                        *default
                    }
                }
                Node::Oscillator { wave, freq, amp } => {
                    let (f, a, wave) = (get(freq, &self.values), get(amp, &self.values), *wave);
                    let s = &mut self.state[k];
                    let p = s.phase;
                    s.phase = (p + f.clamp(0.0, rate * 0.5) / rate).fract();
                    let y = match wave {
                        Wave::Sine => (p * std::f32::consts::TAU).sin(),
                        Wave::Saw => 2.0 * p - 1.0,
                        Wave::Square => {
                            if p < 0.5 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        Wave::Triangle => 4.0 * (p - 0.5).abs() - 1.0,
                    };
                    y * a
                }
                Node::Noise { amp, pink } => {
                    let (a, pink) = (get(amp, &self.values), *pink);
                    self.rng ^= self.rng << 13;
                    self.rng ^= self.rng >> 17;
                    self.rng ^= self.rng << 5;
                    let w = (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
                    if pink {
                        // Paul Kellet's economy pink filter.
                        let s = &mut self.state[k];
                        s.pink[0] = 0.99765 * s.pink[0] + w * 0.099_046;
                        s.pink[1] = 0.963 * s.pink[1] + w * 0.296_516_4;
                        s.pink[2] = 0.57 * s.pink[2] + w * 1.052_691_3;
                        (s.pink[0] + s.pink[1] + s.pink[2] + w * 0.1848) * 0.2 * a
                    } else {
                        w * a
                    }
                }
                Node::Envelope { attack, decay, sustain, hold, release } => {
                    let t = self.time;
                    let level = |t: f32| {
                        if t < *attack {
                            t / attack.max(1e-4)
                        } else if t < attack + decay {
                            1.0 - (1.0 - sustain) * (t - attack) / decay.max(1e-4)
                        } else {
                            *sustain
                        }
                    };
                    if t < *hold {
                        level(t)
                    } else {
                        (level(*hold) * (1.0 - (t - hold) / release.max(1e-4))).max(0.0)
                    }
                }
                Node::Filter { filter, input, cutoff, q } => {
                    let (x, fc, kind, q) = (get(input, &self.values), get(cutoff, &self.values), *filter, *q);
                    // A state-variable filter (Zavalishin's topology-preserving form): stable while it's swept.
                    let g = (std::f32::consts::PI * fc.clamp(10.0, rate * 0.45) / rate).tan();
                    let damp = 1.0 / q.max(0.05);
                    let a1 = 1.0 / (1.0 + g * (g + damp));
                    let (a2, a3) = (g * a1, g * g * a1);
                    let s = &mut self.state[k];
                    let v3 = x - s.ic2;
                    let v1 = a1 * s.ic1 + a2 * v3;
                    let v2 = s.ic2 + a2 * s.ic1 + a3 * v3;
                    s.ic1 = 2.0 * v1 - s.ic1;
                    s.ic2 = 2.0 * v2 - s.ic2;
                    match kind {
                        FilterKind::LowPass => v2,
                        FilterKind::BandPass => v1,
                        FilterKind::HighPass => x - damp * v1 - v2,
                    }
                }
                Node::Gain { input, gain } => get(input, &self.values) * get(gain, &self.values),
                Node::Mix { a, b, c } => get(a, &self.values) + get(b, &self.values) + get(c, &self.values),
                Node::Delay { input, time, feedback, mix } => {
                    let (x, time, fb, mix) = (get(input, &self.values), *time, feedback.clamp(0.0, 0.95), mix.clamp(0.0, 1.0));
                    let s = &mut self.state[k];
                    let len = s.buf.len();
                    let back = ((time * rate) as usize).clamp(1, len - 1);
                    let y = s.buf[(s.pos + len - back) % len];
                    s.buf[s.pos] = x + y * fb;
                    s.pos = (s.pos + 1) % len;
                    x * (1.0 - mix) + y * mix
                }
                Node::Drive { input, amount } => (get(input, &self.values) * get(amount, &self.values).max(0.0)).tanh(),
                Node::Range { input, from, to } => {
                    let x = get(input, &self.values);
                    let span = from[1] - from[0];
                    let t = if span.abs() < 1e-9 { 0.0 } else { ((x - from[0]) / span).clamp(0.0, 1.0) };
                    to[0] + (to[1] - to[0]) * t
                }
            };
            self.values[k] = if v.is_finite() { v } else { 0.0 };
        }
        self.order = order;
        self.time += dt;
        (self.values.get(self.out).copied().unwrap_or(0.0) * self.volume).clamp(-1.0, 1.0)
    }
}

/// Plays a graph to the end (or for `seconds` when it plays until stopped): mono samples at `rate`.
pub fn render(graph: &SoundGraph, rate: u32, seconds: f32) -> Result<Vec<f32>, String> {
    let (mut v, _) = Voice::new(graph)?;
    let secs = if graph.length > 0.0 { graph.length } else { seconds };
    let n = (secs * rate as f32) as usize;
    let dt = 1.0 / rate as f32;
    Ok((0..n).map(|_| v.next(dt)).collect())
}

/// Writes mono samples as a 16-bit `.wav`.
pub fn write_wav(path: &Path, samples: &[f32], rate: u32) -> Result<(), String> {
    let data = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    hearth_save::write_atomic(path, &b)
}

/// Controls a playing graph: its parameters, and stopping it. A graph that plays until stopped stops when its
/// handle is dropped.
pub struct GraphHandle {
    params: Arc<Params>,
    endless: bool,
}

impl GraphHandle {
    /// Sets a parameter (false: it has none by that name).
    pub fn set(&self, name: &str, value: f32) -> bool {
        match self.params.index(name) {
            Some(k) => {
                self.params.values[k].store(value.to_bits(), Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    pub fn get(&self, name: &str) -> Option<f32> {
        self.params.index(name).map(|k| f32::from_bits(self.params.values[k].load(Ordering::Relaxed)))
    }

    pub fn stop(&self) {
        self.params.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for GraphHandle {
    fn drop(&mut self) {
        if self.endless {
            self.stop();
        }
    }
}

/// A graph for Kira to play.
pub struct GraphSoundData(pub SoundGraph);

struct GraphSound(Voice);

impl kira::sound::Sound for GraphSound {
    fn process(&mut self, out: &mut [kira::Frame], dt: f64, _info: &kira::info::Info) {
        for f in out.iter_mut() {
            let v = if self.0.finished() { 0.0 } else { self.0.next(dt as f32) };
            *f = kira::Frame { left: v, right: v };
        }
    }

    fn finished(&self) -> bool {
        self.0.finished()
    }
}

impl kira::sound::SoundData for GraphSoundData {
    type Error = String;
    type Handle = GraphHandle;

    fn into_sound(self) -> Result<(Box<dyn kira::sound::Sound>, GraphHandle), String> {
        let (voice, params) = Voice::new(&self.0)?;
        Ok((Box::new(GraphSound(voice)), GraphHandle { params, endless: self.0.length <= 0.0 }))
    }
}

/// Ready-made graphs to start from (the editor's New).
pub fn templates() -> Vec<SoundGraph> {
    let mut engine = SoundGraph { name: "Engine hum (rpm)".into(), length: 0.0, ..SoundGraph::default() };
    let rpm = engine.add(Node::Param { name: "rpm".into(), default: 1200.0, min: 600.0, max: 6000.0 }, [0.0, 0.0]);
    let pitch = engine.add(Node::Range { input: In::Node(rpm), from: [600.0, 6000.0], to: [35.0, 190.0] }, [200.0, 0.0]);
    let saw = engine.add(Node::Oscillator { wave: Wave::Saw, freq: In::Node(pitch), amp: In::Value(0.6) }, [400.0, 0.0]);
    let rumble = engine.add(Node::Noise { amp: In::Value(0.25), pink: true }, [400.0, 120.0]);
    let mix = engine.add(Node::Mix { a: In::Node(saw), b: In::Node(rumble), c: In::Value(0.0) }, [600.0, 60.0]);
    let open = engine.add(Node::Range { input: In::Node(rpm), from: [600.0, 6000.0], to: [400.0, 2400.0] }, [600.0, 180.0]);
    let filt = engine.add(Node::Filter { filter: FilterKind::LowPass, input: In::Node(mix), cutoff: In::Node(open), q: 1.2 }, [800.0, 60.0]);
    let out = engine.add(Node::Drive { input: In::Node(filt), amount: In::Value(1.8) }, [1000.0, 60.0]);
    engine.output = Some(out);

    let mut laser = SoundGraph { name: "Laser shot".into(), length: 0.45, ..SoundGraph::default() };
    let env = laser.add(Node::Envelope { attack: 0.005, decay: 0.25, sustain: 0.0, hold: 0.3, release: 0.1 }, [0.0, 0.0]);
    let sweep = laser.add(Node::Range { input: In::Node(env), from: [0.0, 1.0], to: [220.0, 1800.0] }, [200.0, 0.0]);
    let sq = laser.add(Node::Oscillator { wave: Wave::Square, freq: In::Node(sweep), amp: In::Value(0.5) }, [400.0, 0.0]);
    let shaped = laser.add(Node::Gain { input: In::Node(sq), gain: In::Node(env) }, [600.0, 0.0]);
    let echo = laser.add(Node::Delay { input: In::Node(shaped), time: 0.09, feedback: 0.35, mix: 0.3 }, [800.0, 0.0]);
    laser.output = Some(echo);

    let mut wind = SoundGraph { name: "Wind (strength)".into(), length: 0.0, ..SoundGraph::default() };
    let strength = wind.add(Node::Param { name: "strength".into(), default: 0.5, min: 0.0, max: 1.0 }, [0.0, 0.0]);
    let gust = wind.add(Node::Oscillator { wave: Wave::Sine, freq: In::Value(0.15), amp: In::Value(300.0) }, [0.0, 120.0]);
    let base = wind.add(Node::Range { input: In::Node(strength), from: [0.0, 1.0], to: [300.0, 1400.0] }, [200.0, 0.0]);
    let cutoff = wind.add(Node::Mix { a: In::Node(base), b: In::Node(gust), c: In::Value(0.0) }, [400.0, 60.0]);
    let hiss = wind.add(Node::Noise { amp: In::Value(0.8), pink: false }, [400.0, 180.0]);
    let band = wind.add(Node::Filter { filter: FilterKind::BandPass, input: In::Node(hiss), cutoff: In::Node(cutoff), q: 2.5 }, [600.0, 100.0]);
    let level = wind.add(Node::Gain { input: In::Node(band), gain: In::Node(strength) }, [800.0, 60.0]);
    wind.output = Some(level);

    let mut thud = SoundGraph { name: "Footstep thud".into(), length: 0.25, ..SoundGraph::default() };
    let env = thud.add(Node::Envelope { attack: 0.002, decay: 0.12, sustain: 0.0, hold: 0.15, release: 0.05 }, [0.0, 0.0]);
    let body = thud.add(Node::Oscillator { wave: Wave::Sine, freq: In::Value(70.0), amp: In::Value(0.9) }, [0.0, 120.0]);
    let grit = thud.add(Node::Noise { amp: In::Value(0.3), pink: true }, [0.0, 240.0]);
    let both = thud.add(Node::Mix { a: In::Node(body), b: In::Node(grit), c: In::Value(0.0) }, [200.0, 120.0]);
    let low = thud.add(Node::Filter { filter: FilterKind::LowPass, input: In::Node(both), cutoff: In::Value(500.0), q: 0.7 }, [400.0, 120.0]);
    let out = thud.add(Node::Gain { input: In::Node(low), gain: In::Node(env) }, [600.0, 60.0]);
    thud.output = Some(out);
    vec![engine, laser, wind, thud]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    /// The frequency with the most energy (zero crossings, for a clean tone).
    fn crossings_hz(s: &[f32], rate: f32) -> f32 {
        let n = s.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        n as f32 * rate / s.len() as f32
    }

    #[test]
    fn a_tone_plays_at_its_pitch_and_loudness() {
        let mut g = SoundGraph { length: 1.0, volume: 1.0, ..SoundGraph::default() };
        let o = g.add(Node::Oscillator { wave: Wave::Sine, freq: In::Value(440.0), amp: In::Value(0.5) }, [0.0, 0.0]);
        g.output = Some(o);
        let s = render(&g, 48_000, 1.0).unwrap();
        assert_eq!(s.len(), 48_000);
        assert!((crossings_hz(&s, 48_000.0) - 440.0).abs() < 2.0);
        assert!((rms(&s) - 0.5 / 2f32.sqrt()).abs() < 0.01, "{}", rms(&s));
    }

    #[test]
    fn a_low_pass_quiets_the_highs_and_a_parameter_moves_the_pitch() {
        let mut g = SoundGraph { length: 0.5, volume: 1.0, ..SoundGraph::default() };
        let tone = g.add(Node::Oscillator { wave: Wave::Sine, freq: In::Value(5000.0), amp: In::Value(1.0) }, [0.0, 0.0]);
        let lp = g.add(Node::Filter { filter: FilterKind::LowPass, input: In::Node(tone), cutoff: In::Value(300.0), q: 0.707 }, [0.0, 0.0]);
        g.output = Some(lp);
        let low = rms(&render(&g, 48_000, 0.5).unwrap()[4800..]);
        g.output = Some(tone);
        let open = rms(&render(&g, 48_000, 0.5).unwrap()[4800..]);
        assert!(low < open * 0.05, "{low} vs {open}");
        // A parameter sets the pitch while it plays: more rpm, higher.
        let mut engine = SoundGraph { length: 0.0, volume: 1.0, ..SoundGraph::default() };
        let rpm = engine.add(Node::Param { name: "rpm".into(), default: 1200.0, min: 600.0, max: 6000.0 }, [0.0, 0.0]);
        let pitch = engine.add(Node::Range { input: In::Node(rpm), from: [600.0, 6000.0], to: [40.0, 400.0] }, [0.0, 0.0]);
        let tone = engine.add(Node::Oscillator { wave: Wave::Sine, freq: In::Node(pitch), amp: In::Value(0.5) }, [0.0, 0.0]);
        engine.output = Some(tone);
        let (mut v, params) = Voice::new(&engine).unwrap();
        let handle = GraphHandle { params, endless: false };
        assert!(handle.set("rpm", 800.0));
        assert!(!handle.set("speed", 1.0));
        let slow: Vec<f32> = (0..24_000).map(|_| v.next(1.0 / 48_000.0)).collect();
        handle.set("rpm", 5000.0);
        let fast: Vec<f32> = (0..24_000).map(|_| v.next(1.0 / 48_000.0)).collect();
        assert!(crossings_hz(&fast, 48_000.0) > crossings_hz(&slow, 48_000.0) * 1.5);
        handle.set("rpm", f32::NAN);
        assert!(v.next(1.0 / 48_000.0).is_finite(), "a broken value is never heard");
        assert!(!v.finished());
        handle.stop();
        assert!(v.finished());
    }

    #[test]
    fn mistakes_are_explained_and_every_template_plays() {
        let mut g = SoundGraph::default();
        assert!(g.problem().unwrap().contains("nothing is heard"));
        let a = g.add(Node::Gain { input: In::Value(0.0), gain: In::Value(1.0) }, [0.0, 0.0]);
        let b = g.add(Node::Gain { input: In::Node(a), gain: In::Value(1.0) }, [0.0, 0.0]);
        g.nodes[a].node = Node::Gain { input: In::Node(b), gain: In::Value(1.0) };
        g.output = Some(b);
        assert!(g.problem().unwrap().contains("loop"));
        g.nodes[a].node = Node::Gain { input: In::Node(9), gain: In::Value(1.0) };
        assert!(g.problem().unwrap().contains("isn't there"));
        for t in templates() {
            assert_eq!(t.problem(), None, "{}", t.name);
            let s = render(&t, 24_000, 1.0).unwrap();
            assert!(rms(&s) > 0.01, "{} is heard", t.name);
            assert!(s.iter().all(|x| x.abs() <= 1.0));
            assert!(t.cost() < 40, "{} is light", t.name);
        }
        let json = serde_json::to_string(&templates()[1]).unwrap();
        assert_eq!(serde_json::from_str::<SoundGraph>(&json).unwrap(), templates()[1]);
    }
}
