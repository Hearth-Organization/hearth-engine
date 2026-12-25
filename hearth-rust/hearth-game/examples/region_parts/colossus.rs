//! The Fortress Colossus: 400 feet of walking castle with a small town in its chest. It keeps near a city, pacing slowly, and
//! stands still when somebody comes close; the gate in its heel leads in. At the helm inside, a course can be set for any of the
//! world's cities: it walks there at 25 miles an hour, day and night, along the bottom of the sea where there's sea between,
//! while six hours go by for every minute lived in the town (the owner, Dec 24, 2026).

use glam::{Mat4, Vec2, Vec3};
use hearth_game::bestiary::{self, Monster};
use hearth_render::{Material, MaterialKind, MeshId, Object, Renderer, SkinnedObject};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::{Path, PathBuf};

pub const TALL_FT: f32 = 400.0;
/// Miles an hour, and how many hours go by in a minute of play.
const PACE: f64 = 25.0;
const HOURS_A_MINUTE: f64 = 6.0;
/// The door number that means its gate, not one of the houses'.
pub const GATE: usize = usize::MAX;

/// Somewhere a course can be set for.
#[derive(Clone)]
pub struct Port {
    pub name: String,
    pub land: String,
    pub region: String,
    pub at: [f64; 2],
}

/// On the way to one.
pub struct Voyage {
    pub to: Port,
    pub miles: f64,
    pub done: f64,
    /// For each hundredth of the way: over land or under the sea.
    sea: Vec<bool>,
}

impl Voyage {
    pub fn under_the_sea(&self) -> bool {
        let k = (self.done / self.miles.max(1.0) * self.sea.len() as f64) as usize;
        self.sea.get(k).copied().unwrap_or(false)
    }
    pub fn minutes_left(&self) -> f64 {
        (self.miles - self.done).max(0.0) / (PACE * HOURS_A_MINUTE)
    }
}

pub struct Colossus {
    made: Monster,
    mesh: MeshId,
    material: Material,
    /// Its gate's step, from its middle (it looking along -y).
    gate: Vec3,
    pub at: Vec3,
    pub yaw: f32,
    walk: [Vec2; 2],
    to: usize,
    speed: f32,
    through: f32,
    breath: f32,
    rest: f32,
    pub voyage: Option<Voyage>,
    here: String,
    /// What goes by its windows, and where its beasts are kept.
    pub outside: Option<crate::deep::Deep>,
    pub kept: PathBuf,
}

pub fn regions() -> PathBuf {
    PathBuf::from(std::env::var("REGIONS").unwrap_or("all".into()))
}

/// Which region it's in: kept beside the regions, Varenhold's to begin with.
fn whereabouts() -> String {
    std::fs::read_to_string(regions().join("colossus.json")).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v| v["region"].as_str().map(str::to_string)).unwrap_or("valdmere-varenhold".into())
}

/// Every city of the world built so far.
pub fn ports() -> Vec<Port> {
    let dir = PathBuf::from(std::env::var("PLANET").unwrap_or("planet".into()));
    let Some(v) = std::fs::read_to_string(dir.join("world/great-roads.json")).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else { return Vec::new() };
    v["cities"].as_array().into_iter().flatten().filter_map(|c| {
        Some(Port { name: c["name"].as_str()?.into(), land: { let l = c["continent"].as_str()?; l[..1].to_uppercase() + &l[1..] }, region: c["region"].as_str()?.trim_end_matches(".json").into(), at: [c["at"][0].as_f64()?, c["at"][1].as_f64()?] })
    }).filter(|p: &Port| regions().join(format!("{}.json", p.region)).exists()).collect()
}

fn ball(at: [f64; 2]) -> [f64; 3] {
    let (a, o) = (at[0].to_radians(), at[1].to_radians());
    [a.cos() * o.cos(), a.cos() * o.sin(), a.sin()]
}

/// The way over the ball of the world from one to the other.
pub fn miles_between(a: &Port, b: &Port) -> f64 {
    miles(a.at, b.at)
}

pub fn miles(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (a, b) = (ball(a), ball(b));
    (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0).acos() * 3959.0
}

/// Which land lies under each two-hundredth of the straight way there (none: the sea).
pub fn over(from: &Port, to: &Port) -> Vec<Option<usize>> {
    let (a, b) = (ball(from.at), ball(to.at));
    let turn = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0).acos();
    let dir = PathBuf::from(std::env::var("PLANET").unwrap_or("planet".into()));
    let planet = crate::planet::Planet::open(&dir.join("world"), &dir.join("heights.bin")).ok();
    (0..200).map(|i| {
        let t = (i as f64 + 0.5) / 200.0;
        let (p, q) = (((1.0 - t) * turn).sin() / turn.sin().max(1e-9), (t * turn).sin() / turn.sin().max(1e-9));
        let v = [0, 1, 2].map(|k| a[k] * p + b[k] * q);
        let w = planet.as_ref()?;
        let s = w.square_at(v[2].asin().to_degrees(), v[1].atan2(v[0]).to_degrees());
        w.is_land(s).then_some(s.continent as usize)
    }).collect()
}

impl Colossus {
    /// It, if this is where it is. `spot`: a clear flat place for it, and another to pace to.
    pub fn gather(r: &mut Renderer, region: &Path, spot: impl FnOnce() -> Option<[Vec3; 2]>) -> Option<Colossus> {
        let here = region.file_stem()?.to_string_lossy().into_owned();
        if here != whereabouts() {
            return None;
        }
        let near = region.parent()?;
        let dir = [near.join("monsters"), regions().join("monsters"), near.join("../monsters")].into_iter().find(|d| d.join("fortress-colossus.glb").exists())?;
        let (file, far) = (dir.join("fortress-colossus.glb"), dir.join("fortress-colossus-far.glb"));
        let (made, _) = bestiary::art::load(&file, &far, TALL_FT).map_err(|e| eprintln!("the Colossus: {e}")).ok()?;
        let gate = bestiary::art::mark(&file, TALL_FT, "gate").unwrap_or(Vec3::new(made.round * 0.25, -made.round * 0.2, 0.0));
        let [at, on] = spot()?;
        let skin = r.add_texture(&made.skin, made.side, made.side).ok()?;
        let glow = if made.glow.is_empty() { None } else { r.add_texture(&made.glow, made.side, made.side).ok() };
        let material = Material { color: [1.0; 4], texture: Some(skin), emissive: if glow.is_some() { [1.4; 3] } else { [0.0; 3] }, emissive_map: glow, kind: MaterialKind::Toon, roughness: 0.9, double_sided: true, shade: Some([0.62, 0.62, 0.78]), ..Default::default() };
        let mesh = r.add_mesh(&made.mesh).ok()?;
        let way = (on - at).truncate();
        eprintln!("the Fortress Colossus stands at {:.0},{:.0} ft; its gate {:.0} ft from its middle", at.x / 0.3048, at.y / 0.3048, gate.truncate().length() / 0.3048);
        let c = Colossus { made, mesh, material, gate, at, yaw: way.y.atan2(way.x), walk: [at.truncate(), on.truncate()], to: 1, speed: 0.0, through: 0.0, breath: 0.0, rest: 25.0, voyage: None, here, outside: None, kept: dir };
        let g = c.place().transform_point3(gate) / 0.3048;
        eprintln!("its gate is at {:.1},{:.1} ft", g.x, g.y);
        Some(c)
    }

    fn place(&self) -> Mat4 {
        Mat4::from_translation(self.at) * Mat4::from_rotation_z(self.yaw + FRAC_PI_2)
    }

    /// The ground before its gate, and which way one goes in.
    pub fn gate(&self, ground: &dyn Fn(Vec3) -> f32) -> (Vec3, f32) {
        let p = self.place().transform_point3(self.gate);
        let inward = (self.at - p).truncate().normalize_or(Vec2::X);
        (Vec3::new(p.x, p.y, ground(p)), inward.y.atan2(inward.x))
    }

    /// Paces between its two places, and stands while somebody's near.
    pub fn step(&mut self, dt: f32, player: Vec3, inside: bool, ground: &dyn Fn(Vec3) -> f32) {
        let near = inside || (player - self.at).truncate().length() < 105.0;
        let goal = self.walk[self.to];
        let way = goal - self.at.truncate();
        let mut want = 0.0;
        self.rest = (self.rest - dt).max(0.0);
        if !near && self.rest == 0.0 {
            if way.length() < 12.0 {
                (self.to, self.rest) = (1 - self.to, 35.0);
            } else {
                let off = (way.y.atan2(way.x) - self.yaw + PI).rem_euclid(TAU) - PI;
                self.yaw += off.clamp(-0.10 * dt, 0.10 * dt);
                want = self.made.pace * if off.abs() > 0.6 { 0.25 } else { 1.0 };
            }
        }
        // (so much stone takes a while to get going, and to stop)
        self.speed += (want - self.speed).clamp(-3.0 * dt, 2.0 * dt);
        let go = self.speed * dt;
        self.at += Vec3::new(self.yaw.cos(), self.yaw.sin(), 0.0) * go;
        self.through = (self.through + go / self.made.stride.max(1.0)).fract();
        let c = &self.made.moves.clips[0];
        self.breath = (self.breath + dt * hearth_render::crowd::BAKE_FPS / c.frames.max(1) as f32).fract();
        let z = ground(self.at);
        self.at.z += (z - self.at.z) * (1.0 - (-dt * 0.8).exp());
    }

    pub fn draw(&self, out: &mut Vec<SkinnedObject>) {
        let f = &self.made.moves;
        let row = |clip: usize, t: f32| -> Vec<Mat4> {
            let c = &f.clips[clip];
            let n = c.frames.max(1) as usize;
            let x = t * n as f32;
            let (a, k) = (x as usize % n, x.fract());
            let at = |i: usize| &f.matrices[(c.first as usize + i) * f.bones..(c.first as usize + i + 1) * f.bones];
            at(a).iter().zip(at((a + 1) % n)).map(|(p, q)| *p * (1.0 - k) + *q * k).collect()
        };
        let k = (self.speed / self.made.pace.max(0.1)).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let bones = row(0, self.breath).into_iter().zip(row(1, self.through)).map(|(a, b)| a * (1.0 - k) + b * k).collect();
        out.push(SkinnedObject { object: Object { mesh: self.mesh, transform: self.place(), material: self.material }, bones });
    }

    /// What's seen from inside: how fast it's going, and whether that's under the sea.
    pub fn going(&self) -> (f32, bool) {
        self.voyage.as_ref().map_or((0.0, false), |v| (11.2, v.under_the_sea()))
    }

    /// Off to a city.
    pub fn set_course(&mut self, to: Port) {
        let all = ports();
        let Some(from) = all.iter().find(|p| p.region == self.here).map(|p| p.at).filter(|_| !self.is_here(&to)) else { return };
        let from = Port { at: from, ..to.clone() };
        let miles = miles_between(&from, &to);
        let sea = over(&from, &to).into_iter().map(|l| l.is_none()).collect();
        self.voyage = Some(Voyage { to, miles, done: 0.0, sea });
    }

    /// Further on its way. Gives the region it has come to, once it's there.
    pub fn travel(&mut self, dt: f32) -> Option<String> {
        let v = self.voyage.as_mut()?;
        // (VOYAGE=times as fast, for trying it)
        let quick = std::env::var("VOYAGE").ok().and_then(|q| q.parse::<f64>().ok()).unwrap_or(1.0);
        v.done += dt as f64 / 60.0 * PACE * HOURS_A_MINUTE * quick;
        if v.done < v.miles {
            return None;
        }
        let to = v.to.region.clone();
        let (file, new) = (regions().join("colossus.json"), regions().join("colossus.json.new"));
        if let Err(e) = std::fs::write(&new, serde_json::json!({ "region": to }).to_string()).and_then(|()| std::fs::rename(&new, &file)) {
            eprintln!("where the Colossus is couldn't be kept: {e}");
        }
        self.voyage = None;
        Some(to)
    }

    pub fn is_here(&self, p: &Port) -> bool {
        p.region == self.here
    }

    /// How far a city is, and how long the walk would take (minutes of play).
    pub fn far(&self, all: &[Port], to: &Port) -> Option<(f64, f64)> {
        let (a, b) = (ball(all.iter().find(|p| p.region == self.here)?.at), ball(to.at));
        let miles = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0).acos() * 3959.0;
        Some((miles, miles / (PACE * HOURS_A_MINUTE)))
    }
}
