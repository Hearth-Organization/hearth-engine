//! From one square of the planet to the next: where she is on it, what a square's file is made from, the picture shown while a
//! square loads, and going over the edge into the one beside.

use crate::planet::{Planet, Square, HALF};
use glam::{Mat4, Vec3};
use hearth_render::{Camera, Material, MeshData, Object, Post, Renderer, Scene, Vertex};
use std::path::{Path, PathBuf};

/// How she comes into a square.
pub struct Arrives {
    /// Feet from its middle.
    pub at: [f64; 2],
    /// Radians.
    pub yaw: f32,
    /// On her own horse (its coat).
    pub rides: Option<usize>,
    pub health: f32,
}

/// What she sets out with (crowns).
const FIRST: f64 = 50.0;

pub struct Journey {
    pub file: PathBuf,
    pub from: Option<Arrives>,
    /// The square this is, and which of those round it (south to north, west to east) have land in them. None: the region
    /// alone, with nothing past its edges.
    pub square: Option<(Square, [[bool; 3]; 3])>,
    /// The place she came from by a door or a stair (a file's name).
    pub came: Option<String>,
    /// The crowns she has with her.
    pub purse: u32,
    /// The Fortress Colossus, if it's here.
    pub colossus: Option<crate::colossus::Colossus>,
    /// Where ships and airships can be had here, and the passage she's on.
    /// The square's middle (degrees north and east).
    pub place: Option<(f64, f64)>,
    pub docks: Vec<crate::voyage::Dock>,
    pub passage: Option<crate::voyage::Passage>,
    /// Her own boat, wherever it lies.
    pub boat: Option<crate::skiff::Skiff>,
    /// The time of day here (hours).
    pub hour: f32,
    /// Whether her crowns came with her (from the square before), and aren't what was kept.
    pub paid: bool,
}

impl Journey {
    /// `what`: a region's file; `at:36.2,-36.4` (degrees north and east); or `go:row,col,x,y` (over a square's edge, feet from
    /// its middle). The planet's plan and heights are in PLANET (or `planet` beside where it's run); without them, only files.
    pub fn open(what: &str) -> Journey {
        let dir = PathBuf::from(std::env::var("PLANET").unwrap_or("planet".into()));
        let regions = PathBuf::from(std::env::var("REGIONS").unwrap_or("all".into()));
        let planet = dir.join("heights.bin").exists().then(|| Planet::open(&dir.join("world"), &dir.join("heights.bin"))).and_then(|p| p.map_err(|e| eprintln!("no planet: {e}")).ok());
        let numbers = |s: &str| -> Vec<f64> { s.split(',').filter_map(|n| n.trim().parse().ok()).collect() };
        // JOURNEY=yaw,mount,health,crowns (mount -1: on foot)
        let how = std::env::var("JOURNEY").ok().map(|j| numbers(&j)).unwrap_or_default();
        let arrives = |x: f64, y: f64| {
            let inside = HALF - 95.0;
            Arrives { at: [x.clamp(-inside, inside), y.clamp(-inside, inside)], yaw: how.first().copied().unwrap_or(0.0) as f32, rides: how.get(1).filter(|c| **c >= 0.0).map(|c| *c as usize), health: how.get(2).copied().unwrap_or(100.0) as f32 }
        };
        let (square, from) = match (&planet, what.split_once(':')) {
            (Some(p), Some(("at", at))) => {
                let n = numbers(at);
                let s = p.square_at(n[0], n[1]);
                let (x, y) = p.feet(s, n[0], n[1]);
                (Some(s), Some(arrives(x, y)))
            }
            (Some(p), Some(("go", at))) => {
                let n = numbers(at);
                let (s, x, y) = p.over_edge(Square { continent: 0, row: n[0] as i32, col: n[1] as i32 }, n[2], n[3]);
                (Some(s), Some(arrives(x, y)))
            }
            (Some(p), _) => (Path::new(what).file_stem().and_then(|n| p.hand_square(&n.to_string_lossy())), None),
            _ => (None, None),
        };
        let file = match (&planet, square) {
            (Some(p), Some(s)) if what.contains(':') => match p.by_hand(s) {
                Some(f) => regions.join(if f.ends_with(".json") { f.to_string() } else { format!("{f}.json") }),
                None => {
                    let f = regions.join("a-square.json");
                    std::fs::write(&f, p.region(s).to_string()).expect("the square's file");
                    f
                }
            },
            _ => PathBuf::from(what),
        };
        let place = planet.as_ref().zip(square).map(|(p, s)| p.middle(s));
        let square = planet.zip(square).map(|(p, s)| (s, [-1, 0, 1].map(|n| [-1, 0, 1].map(|e| p.is_land(p.next(s, e, n))))));
        if let Some((s, _)) = &square {
            eprintln!("square {} north, {} east{}: {}", s.row, s.col, if square.as_ref().is_some_and(|(_, l)| l[1][1]) { "" } else { " (open sea)" }, file.display());
        }
        let came = std::env::var("CAME").ok().filter(|c| !c.is_empty());
        // (through a door she keeps how she was, wherever that door is)
        let from = from.or_else(|| (came.is_some() && !how.is_empty()).then(|| Arrives { at: [f64::NAN; 2], yaw: 0.0, rides: None, health: how.get(2).copied().unwrap_or(100.0) as f32 }));
        Journey { boat: None, hour: 13.0, paid: how.len() > 3, colossus: None, place, docks: Vec::new(), passage: crate::voyage::Passage::kept(), file, from, square, came, purse: how.get(3).copied().unwrap_or(FIRST).max(0.0) as u32 }
    }

    /// Whether she can go on over the edge she's at (feet): on foot where there's land, `afloat` out over the open sea too.
    pub fn goes_on(&self, x: f64, y: f64, afloat: bool) -> bool {
        let side = |v: f64| if v > HALF - 60.0 { 2 } else if v < -HALF + 60.0 { 0 } else { 1 };
        self.square.as_ref().is_some_and(|(s, land)| land[side(y)][side(x)] || afloat && (1..crate::planet::ROWS - 1).contains(&s.row))
    }

    /// Through a door to another place: a floor's or a region's name, or a spot (`at:...`). `here`: where she goes in from
    /// (feet), so she comes up there again however deep she's been (SURFACE).
    pub fn through(&self, to: &str, health: f32, purse: u32, here: [f64; 2]) {
        use std::os::unix::process::CommandExt;
        let surface = match &self.square {
            Some((s, _)) => format!("go:{},{},{:.1},{:.1}", s.row, s.col, here[0], here[1]),
            None => std::env::var("SURFACE").unwrap_or_default(),
        };
        let to = if !to.contains("-floor-") && !surface.is_empty() && self.square.is_none() { &surface } else { to };
        let dir = self.file.parent().unwrap_or(Path::new("."));
        let regions = PathBuf::from(std::env::var("REGIONS").unwrap_or("all".into()));
        let what = if to.contains(':') { to.to_string() } else {
            let name = format!("{}.json", to.trim_end_matches(".json"));
            match [dir.join(&name), regions.join(&name), regions.join("labyrinths").join(&name)].into_iter().find(|p| p.exists()) {
                Some(p) => p.to_string_lossy().into_owned(),
                None => return eprintln!("no way to {to} yet"),
            }
        };
        let mut args: Vec<String> = std::env::args().skip(1).collect();
        args[0] = what;
        if let Some(a) = args.get_mut(2) {
            *a = "walk".into();
        }
        let me = self.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let e = std::env::current_exe().map(|exe| std::process::Command::new(exe).args(&args).env("SURFACE", &surface).env("CAME", me).env("JOURNEY", format!("0,-1,{health},{purse}")).exec());
        eprintln!("couldn't go on: {e:?}");
    }

    /// Over the edge at `x`, `y` (feet): the game starts itself again on the square beside. Only comes back if that fails.
    pub fn go(&self, x: f64, y: f64, yaw: f32, rides: Option<usize>, health: f32, purse: u32) {
        use std::os::unix::process::CommandExt;
        let Some((s, _)) = &self.square else { return };
        let mut args: Vec<String> = std::env::args().skip(1).collect();
        args[0] = format!("go:{},{},{x:.1},{y:.1}", s.row, s.col);
        if let Some(a) = args.get_mut(2) {
            *a = "walk".into();
        }
        let e = std::env::current_exe().map(|me| std::process::Command::new(me).args(&args).env("CAME", "").env("JOURNEY", format!("{yaw},{},{health},{purse}", rides.map_or(-1, |c| c as i32))).exec());
        eprintln!("couldn't go on: {e:?}");
    }
}

/// The picture up while a square loads, and how far it's got.
pub struct Cover {
    scene: Scene,
}

impl Cover {
    /// `loading/<continent>.jpg` beside the regions, or `loading/any.jpg`.
    pub fn new(r: &mut Renderer, region: &Path) -> Option<Cover> {
        let near = region.parent()?.join("loading");
        let name = region.file_stem()?.to_string_lossy().split('-').next()?.to_string();
        let land = if name == "a" { serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(region).ok()?).ok()?["continent"].as_str()?.to_lowercase() } else { name };
        let img = [format!("{land}.jpg"), "any.jpg".into()].iter().find_map(|f| image::open(near.join(f)).ok())?.to_rgba8();
        let texture = r.add_texture(&img, img.width(), img.height()).ok()?;
        let wide = img.width() as f32 / img.height() as f32;
        let mut card = |x0: f32, x1: f32, z0: f32, z1: f32, y: f32| {
            let v = |x: f32, z: f32, u: f32, w: f32| Vertex { pos: [x, y, z], normal: [0.0, -1.0, 0.0], uv: [u, w] };
            r.add_mesh(&MeshData { vertices: vec![v(x0, z0, 0.0, 1.0), v(x1, z0, 1.0, 1.0), v(x1, z1, 1.0, 0.0), v(x0, z1, 0.0, 0.0)], indices: vec![0, 1, 2, 0, 2, 3], ..Default::default() })
        };
        // (a yard off, a yard high)
        let sheet = card(-wide / 2.0, wide / 2.0, -0.5, 0.5, 1.0).ok()?;
        let bar = card(0.0, 1.0, 0.0, 1.0, 0.99).ok()?;
        let glow = |c: [f32; 3], t| Material { color: [0.0, 0.0, 0.0, 1.0], roughness: 1.0, emissive: c, emissive_map: t, double_sided: true, no_shadow: true, ink: false, ..Material::default() };
        let place = |x: f32, z: f32, w: f32, h: f32| Mat4::from_scale_rotation_translation(Vec3::new(w, 1.0, h), glam::Quat::IDENTITY, Vec3::new(x, 0.0, z));
        let objects = vec![
            Object { mesh: sheet, transform: Mat4::IDENTITY, material: glow([1.0; 3], Some(texture)) },
            Object { mesh: bar, transform: place(-0.302, -0.442, 0.604, 0.012), material: glow([0.02, 0.02, 0.05], None) },
            Object { mesh: bar, transform: place(-0.3, -0.440, 0.001, 0.008) * Mat4::from_translation(Vec3::NEG_Y * 0.005), material: glow([1.0, 0.86, 0.55], None) },
        ];
        let scene = Scene { camera: Camera { eye: Vec3::ZERO, target: Vec3::Y, fov: 53.13, near: 0.01, far: 10.0, ..Camera::default() }, sun: None, ambient: [0.0; 3], objects, clear: [0.0, 0.0, 0.0, 1.0], shadows: false, post: Post { ink: 0.0, flat_tone: true, bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, vignette: 0.0, ..Post::default() }, ..Scene::default() };
        let mut c = Cover { scene };
        c.show(r, 0.02);
        c.show(r, 0.04);
        Some(c)
    }

    pub fn show(&mut self, r: &mut Renderer, done: f32) {
        self.scene.objects[2].transform = Mat4::from_scale_rotation_translation(Vec3::new(0.6 * done, 1.0, 0.008), glam::Quat::IDENTITY, Vec3::new(-0.3, -0.005, -0.440));
        let _ = r.present(&self.scene);
    }
}
