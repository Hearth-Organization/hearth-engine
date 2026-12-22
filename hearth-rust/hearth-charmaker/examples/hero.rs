//! The detail test: one adult hero in a full adventurer's outfit. `hero MAKEHUMAN_DATA OUT_FOLDER [views,...] [WxH]`
use std::path::Path;

use glam::{Quat, vec3};
use hearth_charmaker::{human::*, portrait, strands, studio, tailor};
use hearth_render::{Material, MaterialKind, Object, Renderer};

/// Her body and face: a grown woman, tall and athletic.
fn body(data: &Path) -> Result<Human, String> {
    let mut h = Human::load(data)?;
    let m = "macrodetails";
    h.shape(&format!("{m}/universal-female-young-averagemuscle-averageweight"), 0.75)?;
    h.shape(&format!("{m}/universal-female-young-averagemuscle-minweight"), 0.25)?;
    h.shape(&format!("{m}/caucasian-female-young"), 0.45)?;
    h.shape(&format!("{m}/asian-female-young"), 0.55)?;
    h.shape(&format!("{m}/proportions/female-young-averagemuscle-averageweight-idealproportions"), 0.8)?;
    h.shape(&format!("{m}/height/female-young-averagemuscle-averageweight-maxheight"), 0.25)?;
    for (n, w) in FACE {
        if let Some(both) = n.strip_prefix("*") {
            let (f, s) = both.split_once('/').unwrap();
            h.shape_both(f, s, *w)?;
        } else {
            h.shape(n, *w)?;
        }
    }
    h.stand();
    Ok(h)
}

const FACE: &[(&str, f32)] = &[
    ("*eyes/eye-scale-incr", 0.40),
    ("*eyes/eye-height2-incr", 0.15),
    ("*eyes/eye-corner2-up", 0.35),
    ("nose/nose-scale-horiz-decr", 0.35),
    ("nose/nose-scale-vert-decr", 0.25),
    ("nose/nose-volume-decr", 0.45),
    ("nose/nose-nostrils-width-decr", 0.45),
    ("mouth/mouth-scale-horiz-decr", 0.10),
    ("mouth/mouth-angles-up", 0.55),
    ("mouth/mouth-upperlip-volume-incr", 0.35),
    ("mouth/mouth-lowerlip-volume-incr", 0.25),
    ("nose/nose-point-up", 0.35),
    ("chin/chin-jaw-drop-decr", 0.5),
    ("chin/chin-width-decr", 0.45),
    ("chin/chin-triangle", 0.35),
    ("head/head-oval", 0.45),
    ("head/head-scale-horiz-decr", 0.50),
    ("head/head-age-decr", 0.35),
    ("*eyes/eye-bag-decr", 0.9),
    ("mouth/mouth-laugh-lines-out", 0.5),
    ("expression/units/caucasian/eye-left-slit", 0.42),
    ("expression/units/caucasian/eye-right-slit", 0.42),
    ("expression/units/caucasian/mouth-corner-puller", 0.35),
    ("*cheek/cheek-bones-decr", 0.3),
];

fn main() {
    let arg = |k: usize| std::env::args().nth(k);
    let data = arg(1).expect("MakeHuman's data folder");
    let out = arg(2).unwrap_or("hero".into());
    let want: Vec<String> = arg(3).map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default();
    let (w, h) = arg(4).and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((900u32, 1200u32));
    std::fs::create_dir_all(&out).unwrap();
    let quick = std::env::var("QUICK").is_ok();
    let mut her = body(Path::new(&data)).unwrap();
    let z = |d: f32| Quat::from_rotation_z(d.to_radians());
    her.pose(&[("upperarm01.L", z(-28.0)), ("upperarm01.R", z(28.0))]);
    let head = her.bones[her.bone("head")].clone();
    // the face drawn toward an ideal; eyes, lashes and lids move with it
    let m0 = portrait::marks(&her);
    let before = {
        // the plain base face, lips closed: what the lips are drawn on
        let mut h = Human::load(Path::new(&data)).unwrap();
        h.stand();
        h
    };
    let plain = portrait::marks(&before);
    let spots: Vec<(glam::Vec3, f32, f32)> = m0.eyes.iter().flat_map(|e| { let s = e.x.signum(); [(*e + vec3(s * 0.004, -0.030, 0.012), 0.024, 0.55), (*e + vec3(-s * 0.012, -0.024, 0.012), 0.016, 0.5), (m0.mouth + vec3(s * 0.036, 0.010, -0.012), 0.020, 0.5), (m0.mouth + vec3(s * 0.034, -0.012, -0.014), 0.018, 0.5)] }).collect();
    portrait::soften(&mut her, &spots, 6);
    println!("mouth before: {:?} {:?}", m0.mouth, plain.mouth);
    let sculpt = portrait::ideal(&m0, 1.0);
    for p in &mut her.points {
        *p = sculpt.on(*p);
    }
    let mut m = portrait::marks(&her);
    m.eyes = [sculpt.on(m0.eyes[0]), sculpt.on(m0.eyes[1])];
    // only skin that shows is ever built: head and neck, and hands
    let (chest, wrist) = (her.bones[her.bone("neck01")].head.y - 0.02, her.bones[her.bone("wrist.L")].head);
    let points = her.points.clone();
    let on_head = |g: &str, f: &[u32; 4]| g == "body" && f.iter().all(|&v| points[v as usize].y > chest);
    let on_hand = |g: &str, f: &[u32; 4]| g == "body" && f.iter().all(|&v| { let p = points[v as usize]; p.x.abs() > wrist.x - 0.03 && p.y < chest });
    let mut skin = her.quads(on_head).smooth().smooth();
    let rest = before.quads(on_head).smooth().smooth().points;
    portrait::wrap_head(&mut skin, &m);
    let inner = portrait::mouth_inside(&mut skin, &rest, &plain);
    let mut hands = her.quads(on_hand).smooth();
    let hands_rest = hands.points.clone();
    // the hands' corner of MakeHuman's picture, spread over the whole of ours
    for t in hands.uvs.iter_mut().flatten() {
        *t = (*t - glam::vec2(0.35, 0.83)) / glam::vec2(0.43, 0.17);
    }
    let lids = portrait::lid_lines(&her, &m);
    let crown = strands::Crown { middle: vec3(0.0, m.eyes[0].y + 0.028, m.eyes[0].z - 0.082), eyes: m.eyes[0].y, part: 0.024 };
    let paint = portrait::Paint { crown: Some(crown), ..portrait::Paint::default() };
    // everything the hair and clothes lie on
    let t0 = std::time::Instant::now();
    let whole = her.quads(|g, _| g == "body").smooth();
    let solid = tailor::Field::new(&whole.points, &whole.triangles(), 0.006, 0.05, 0.10);
    let style = strands::Style::default();
    let locks = strands::grow(&style, &crown, &solid, 5);
    let mane = strands::comb(&locks, if quick { 0.4 } else { 1.0 }, if quick { 0.000_55 } else { 0.000_30 }, 26, &solid, crown.middle, 11);
    println!("hair: {} locks, {} triangles, {:.1} s", locks.len(), mane.indices.len() / 3, t0.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let painted = portrait::paint_skin(&her, &skin, &rest, &plain, &m, &lids[0], &paint, if quick { 2048 } else { 4096 });
    let painted_hands = portrait::paint_skin(&her, &hands, &hands_rest, &m0, &m, &lids[0], &paint, if quick { 512 } else { 2048 });
    println!("skin painted in {:.1} s; {:?}", t.elapsed().as_secs_f32(), m);
    if std::env::var("FLAT").is_ok() {
        for (k, px) in [("color", &painted.color), ("normal", &painted.normal), ("orm", &painted.orm)] {
            image::save_buffer(format!("{out}/skin-{k}.png"), px, painted.n as u32, painted.n as u32, image::ColorType::Rgba8).unwrap();
        }
    }
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let mut scene = studio::scene(&mut r, vec3(0.0, 0.0, 1.5)).unwrap();
    let mat = portrait::skin_material(&mut r, &painted).unwrap();
    let put = |scene: &mut hearth_render::Scene, r: &mut Renderer, mesh: &hearth_render::MeshData, material: Material| {
        let mesh = r.add_mesh(mesh).unwrap();
        scene.objects.push(Object { mesh, transform: to_world(), material });
    };
    put(&mut scene, &mut r, &skin.mesh(), mat);
    put(&mut scene, &mut r, &inner.mesh(), Material { color: [0.10, 0.018, 0.016, 1.0], roughness: 0.45, ..Material::default() });
    let mat = portrait::skin_material(&mut r, &painted_hands).unwrap();
    put(&mut scene, &mut r, &hands.mesh(), mat);
    let iris = portrait::iris_picture(1024, vec3(0.05, 0.16, 0.20), vec3(0.30, 0.42, 0.30));
    let iris = r.add_texture(&iris, 1024, 1024).unwrap();
    for (e, s) in [(m0.eyes[0], 1.0f32), (m0.eyes[1], -1.0)] {
        let eye = portrait::eye(e, m0.eye_radius, vec3(s * 0.035, -0.02, 1.0), &sculpt);
        put(&mut scene, &mut r, &eye.ball, Material { color: [1.0; 4], texture: Some(iris), roughness: 0.45, kind: MaterialKind::Eye, ..Material::default() });
        put(&mut scene, &mut r, &eye.dome, Material { color: [0.0, 0.0, 0.0, 0.01], roughness: std::env::var("WET").ok().and_then(|x| x.parse().ok()).unwrap_or(0.13), kind: MaterialKind::Glass, clear_coat: 1.0, no_shadow: true, ..Material::default() });
    }
    let hair = |root: [f32; 3], tip: [f32; 3], rough: f32| Material { color: [root[0], root[1], root[2], 1.0], scatter: tip, roughness: rough, kind: MaterialKind::Strands, clear_coat: 1.0, through: 0.5, double_sided: true, ..Material::default() };
    put(&mut scene, &mut r, &portrait::lashes(&lids, &m, 7), hair([0.010, 0.006, 0.005], [0.006, 0.004, 0.004], 0.7));
    if std::env::var("BALD").is_err() {
        put(&mut scene, &mut r, &mane, hair([0.115, 0.038, 0.017], [0.330, 0.125, 0.048], 0.30));
    }
    let tris = skin.triangles();
    let near = tailor::Near::new(&skin.points, &tris, 0.006);
    put(&mut scene, &mut r, &portrait::brows(&near, &m, 9), hair([0.10, 0.045, 0.028], [0.13, 0.06, 0.04], 0.45));
    let face = vec3(head.head.x, -head.head.z, head.head.y + 0.07);
    for (name, eye, to, fov) in [
        ("face", face + vec3(0.0, -1.3, 0.0), face, 15.0),
        ("three", face + vec3(-0.75, -1.0, 0.02), face, 15.0),
        ("eye", vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y) + vec3(-0.12, -0.55, 0.02), vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y), 8.0),
        ("mouth", vec3(m.mouth.x, -m.mouth.z, m.mouth.y) + vec3(-0.10, -0.5, 0.01), vec3(m.mouth.x, -m.mouth.z, m.mouth.y - 0.004), if quick { 5.0 } else { 9.0 }),
        ("side", face + vec3(-1.3, 0.0, 0.0), face, 15.0),
        ("back", face + vec3(0.4, 1.9, 0.1), face - vec3(0.0, 0.0, 0.15), 22.0),
    ] {
        if !want.is_empty() && !want.iter().any(|x| x == name) {
            continue;
        }
        scene.camera = studio::look(eye, to, fov);
        let px = studio::shoot(&mut r, &scene, w, h, 2).unwrap();
        image::save_buffer(format!("{out}/{name}.png"), &px, w, h, image::ColorType::Rgba8).unwrap();
    }
}
