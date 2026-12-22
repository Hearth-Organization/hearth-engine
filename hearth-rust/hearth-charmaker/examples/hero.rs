//! The detail test: one adult hero in a full adventurer's outfit. `hero MAKEHUMAN_DATA OUT_FOLDER [views,...] [WxH]`
use std::path::Path;

use glam::{Quat, vec3};
use hearth_charmaker::{fabric, human::*, portrait, strands, studio, tailor, wardrobe};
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
    ("*eyes/eye-scale-incr", 0.55),
    ("forehead/forehead-scale-vert-decr", 0.5),
    ("*eyes/eye-height2-incr", 0.15),
    ("*eyes/eye-corner2-up", 0.35),
    ("nose/nose-scale-horiz-decr", 0.35),
    ("nose/nose-scale-vert-decr", 0.25),
    ("nose/nose-volume-decr", 0.45),
    ("nose/nose-nostrils-width-decr", 0.75),
        ("mouth/mouth-angles-up", 0.35),
    ("mouth/mouth-upperlip-volume-incr", 0.35),
    ("mouth/mouth-lowerlip-volume-incr", 0.25),
    ("nose/nose-point-up", 0.35),
    ("nose/nose-point-width-decr", 0.45),
    ("chin/chin-jaw-drop-decr", 0.5),
    ("chin/chin-width-decr", 0.10),
    ("chin/chin-triangle", 0.10),
    ("*cheek/cheek-volume-incr", 0.22),
    ("*cheek/cheek-inner-incr", 0.35),
    ("nose/nose-width1-decr", 0.4),
    ("nose/nose-width2-decr", 0.4),
    ("head/head-oval", 0.30),
    ("head/head-scale-horiz-decr", 0.50),
    ("head/head-age-decr", 0.10),
    ("*eyes/eye-bag-decr", 0.9),
    ("mouth/mouth-laugh-lines-out", 0.5),
    ("expression/units/caucasian/eye-left-slit", 0.40),
    ("expression/units/caucasian/eye-right-slit", 0.40),
    ("expression/units/caucasian/mouth-corner-puller", 0.18),
    ("*cheek/cheek-bones-decr", 0.3),
];

/// The fabrics the outfit is made of, and each piece of it put in the scene.
fn dress(scene: &mut hearth_render::Scene, r: &mut Renderer, pieces: Vec<wardrobe::Piece>) {
    use wardrobe::Cloth;
    let mut made: std::collections::HashMap<Cloth, (Material, glam::Vec2)> = std::collections::HashMap::new();
    let black = [0.0; 3];
    for p in pieces {
        let (mat, tile) = made
            .entry(p.cloth)
            .or_insert_with(|| {
                let (f, silky, fuzz, through) = match p.cloth {
                    Cloth::Linen => (fabric::linen(), 0.0, [0.05; 3], 0.30),
                    Cloth::Wool => (fabric::cloth(1024, fabric::Weave::Twill, 24, 0.000_95, fabric::Yarn { warp: vec3(0.022, 0.085, 0.095), weft: vec3(0.016, 0.055, 0.07), full: 1.0, uneven: 0.55, twist: 1.0, rough: 0.86 }), 0.0, [0.02, 0.04, 0.04], 0.0),
                    Cloth::Satin => (fabric::satin(512, vec3(0.115, 0.006, 0.014), vec3(0.07, 0.004, 0.012), 0.50), 0.9, black, 0.05),
                    Cloth::Knit => (fabric::knit(512, 8, 0, 0.0032, fabric::Yarn { warp: vec3(0.10, 0.085, 0.075), weft: vec3(0.075, 0.062, 0.055), full: 1.0, uneven: 0.6, twist: 1.0, rough: 0.9 }), 0.0, [0.03; 3], 0.0),
                    Cloth::Leather => (fabric::leather(1024, 0.08, 0.0012, vec3(0.13, 0.052, 0.022), 0.6, 0.46), 0.0, black, 0.0),
                    Cloth::DarkLeather => (fabric::leather(1024, 0.08, 0.0011, vec3(0.060, 0.026, 0.014), 0.6, 0.42), 0.0, black, 0.0),
                    Cloth::Sole => (fabric::leather(512, 0.06, 0.0022, vec3(0.022, 0.015, 0.011), 0.3, 0.7), 0.0, black, 0.0),
                    Cloth::LaceEdge => (fabric::lace_edge(1024, vec3(0.62, 0.58, 0.50), 0.046), 0.0, [0.04; 3], 0.4),
                    Cloth::Trim => (fabric::trim(1024, 0.024, vec3(0.05, 0.012, 0.014), vec3(0.60, 0.40, 0.14), vec3(0.62, 0.56, 0.46), 0.8), 0.0, black, 0.0),
                    Cloth::Brass | Cloth::Thread => {
                        let m = if p.cloth == Cloth::Brass { Material { color: [0.62, 0.40, 0.16, 1.0], metallic: 1.0, roughness: 0.28, ..Material::default() } } else { Material { color: [0.50, 0.38, 0.22, 1.0], roughness: 0.75, ..Material::default() } };
                        return (m, glam::Vec2::ONE);
                    }
                };
                (studio::cloth_material(r, &f, silky, fuzz, through).unwrap(), f.tile)
            })
            .clone();
        let mut mesh = p.mesh;
        for v in &mut mesh.vertices {
            v.uv = [v.uv[0] / tile.x, v.uv[1] / tile.y];
        }
        let mesh = r.add_mesh(&mesh).unwrap();
        scene.objects.push(Object { mesh, transform: to_world(), material: mat });
    }
}

fn pack(s: &tailor::Sheet) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend((s.points.len() as u32).to_le_bytes());
    b.extend((s.tris.len() as u32).to_le_bytes());
    s.points.iter().for_each(|p| p.to_array().iter().for_each(|x| b.extend(x.to_le_bytes())));
    s.flat.iter().for_each(|p| p.to_array().iter().for_each(|x| b.extend(x.to_le_bytes())));
    s.tris.iter().flatten().for_each(|x| b.extend(x.to_le_bytes()));
    b
}

fn unpack(b: &[u8]) -> tailor::Sheet {
    let w: Vec<[u8; 4]> = b.chunks_exact(4).map(|c| c.try_into().unwrap()).collect();
    let (n, t) = (u32::from_le_bytes(w[0]) as usize, u32::from_le_bytes(w[1]) as usize);
    let f = |i: usize| f32::from_le_bytes(w[i]);
    let at = 2 + n * 3;
    tailor::Sheet {
        points: (0..n).map(|i| vec3(f(2 + i * 3), f(3 + i * 3), f(4 + i * 3))).collect(),
        flat: (0..n).map(|i| glam::vec2(f(at + i * 2), f(at + 1 + i * 2))).collect(),
        tris: (0..t).map(|i| std::array::from_fn(|k| u32::from_le_bytes(w[at + n * 2 + i * 3 + k]))).collect(),
    }
}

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
    her.pose(&[("upperarm01.L", z(-28.0)), ("upperarm01.R", z(28.0)), ("upperleg01.L", z(-3.5)), ("upperleg01.R", z(3.5))]);
    if std::env::var("BONES").is_ok() {
        for b in &her.bones {
            println!("{} {:.3} -> {:.3}", b.name, b.head, b.tail);
        }
        return;
    }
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
    // ... and the hard lines round the sockets and beside the bridge of the nose
    let spots: Vec<_> = spots.into_iter().chain(m0.eyes.iter().flat_map(|e| { let s = e.x.signum(); [(*e + vec3(-s * 0.020, 0.008, 0.014), 0.018, 0.6), (*e + vec3(s * 0.004, 0.024, 0.012), 0.020, 0.45), (*e + vec3(s * 0.030, 0.004, -0.004), 0.018, 0.45)] })).chain([(m0.nose, 0.011, 0.35)]).collect();
    portrait::soften(&mut her, &spots, 8);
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
    let hand_bone: Vec<bool> = her.bones.iter().map(|b| ["wrist", "finger", "metacarpal"].iter().any(|k| b.name.starts_with(k))).collect();
    let weights = her.weights.clone();
    let by_wrist = |p: glam::Vec3| glam::vec3(p.x.abs(), p.y, p.z).distance(wrist) < 0.05;
    let on_hand = |g: &str, f: &[u32; 4]| {
        g == "body" && f.iter().all(|&v| { let (j, w) = weights[v as usize]; by_wrist(points[v as usize]) || (0..4).map(|k| if hand_bone[j[k] as usize] { w[k] } else { 0.0 }).sum::<f32>() > 0.5 })
    };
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
    let mut lids = portrait::lid_lines(&her, &m);
    // the anime face: a head from an anime model, over the same neck and clothes
    let anime = (std::env::var("STYLE").as_deref() == Ok("anime")).then(|| {
        let file = hearth_assets::load(Path::new(&std::env::var("ANIME").expect("ANIME: an anime model (.vrm)"))).unwrap();
        let top = skin.points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let head = portrait::anime_head(&file, &m, top, 1.06).expect("a VRoid head");
        println!("anime {:?}", head.marks);
        (file, head)
    });
    if let Some((_, a)) = &anime {
        // only the neck is ours
        let cut = m.chin.y - 0.004;
        let keep: Vec<bool> = skin.faces.iter().map(|f| f.iter().all(|&v| skin.points[v as usize].y < cut)).collect();
        let mut k = keep.iter();
        skin.faces.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        skin.uvs.retain(|_| *k.next().unwrap());
        m = a.marks.clone();
        lids = Default::default();
    }
    let crown = strands::Crown { middle: vec3(0.0, m.eyes[0].y + 0.028, m.eyes[0].z - 0.082), eyes: m.eyes[0].y, part: 0.016 };
    let paint = portrait::Paint { crown: Some(crown), ..portrait::Paint::default() };
    // everything the hair and clothes lie on
    let t0 = std::time::Instant::now();
    let whole = her.quads(|g, _| g == "body").smooth();
    let mut solid = tailor::Field::new(&whole.points, &whole.triangles(), 0.006, 0.05, 0.10);
    let redo: Vec<String> = std::env::var("RECUT").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default();
    let store = std::path::PathBuf::from(std::env::var("CUTS").unwrap_or("/tmp/cuts".into()));
    std::fs::create_dir_all(&store).unwrap();
    let mut keep = |name: &str, make: &mut dyn FnMut() -> tailor::Sheet| -> tailor::Sheet {
        let file = store.join(name);
        if let (false, Ok(b)) = (redo.iter().any(|r| r == name || r == "all"), std::fs::read(&file)) {
            return unpack(&b);
        }
        let t = std::time::Instant::now();
        let s = make();
        println!("  cut {name}: {} triangles, {:.1} s", s.tris.len(), t.elapsed().as_secs_f32());
        std::fs::write(&file, pack(&s)).unwrap();
        s
    };
    // (FACE: only head and hands, for quick looks at the face)
    let pieces = if std::env::var("FACE").is_ok() { Vec::new() } else { wardrobe::adventurer(&her, &mut solid, &mut keep) };
    println!("dressed in {:.1} s, {} triangles", t0.elapsed().as_secs_f32(), pieces.iter().map(|p| p.mesh.indices.len() / 3).sum::<usize>());
    if let Some((_, a)) = &anime {
        // the hair lies on this head, not ours
        let cut = a.marks.chin.y + 0.004;
        solid = solid.cut(|p| p.y - cut);
        for (n, s, _) in &a.parts {
            if n.contains("Face_00_SKIN") {
                solid.wear(&s.points, &s.tris, 0.0005);
            }
        }
    }
    let style = strands::Style::default();
    let locks = strands::grow(&style, &crown, &solid, 5);
    let mut locks = locks;
    locks.extend(strands::fringe(&style, &crown, &solid, 30, 21));
    let mane = strands::comb(&locks, if quick { 0.4 } else { 1.0 }, if quick { 0.000_55 } else { 0.000_30 }, 26, &solid, crown.middle, 11);
    println!("hair: {} locks, {} triangles, {:.1} s", locks.len(), mane.indices.len() / 3, t0.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let skin_size: usize = std::env::var("SKIN").ok().and_then(|x| x.parse().ok()).unwrap_or(if quick { 2048 } else { 4096 });
    let painted = portrait::paint_skin(&her, &skin, &rest, &plain, &m, &lids[0], &paint, skin_size);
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
    if let Some((file, a)) = &anime {
        for (n, s, tex) in &a.parts {
            if n.contains("Face_00_SKIN") {
                let s = s.finer().finer();
                let q = Quads::of_sheet(&s);
                // her lips drawn with the same outline, sized to this mouth
                let rest: Vec<glam::Vec3> = s.points.iter().map(|p| { let d = *p - m.mouth; plain.mouth + vec3(d.x * 1.25, d.y * 1.5 - 0.0072, if d.length() < 0.03 { -0.004 } else { -0.05 }) }).collect();
                let painted = portrait::paint_skin(&her, &q, &rest, &plain, &m, &lids[0], &paint, skin_size);
                let mat = portrait::skin_material(&mut r, &painted).unwrap();
                put(&mut scene, &mut r, &s.mesh(glam::Vec2::ONE), mat);
            } else {
                let image = tex.map(|t| &file.images[t]);
                let texture = image.map(|i| r.add_texture(&i.rgba, i.width, i.height).unwrap());
                let wet = n.contains("_EYE");
                put(&mut scene, &mut r, &s.finer().mesh(glam::Vec2::ONE), Material { color: [1.0, 1.0, 1.0, if n.contains("EyeWhite") || n.contains("Mouth") { 1.0 } else { 0.99 }], texture, roughness: if wet { 0.35 } else { 0.8 }, no_shadow: true, double_sided: true, ..Material::default() });
            }
        }
    } else {
    put(&mut scene, &mut r, &inner.mesh(), Material { color: [0.10, 0.018, 0.016, 1.0], roughness: 0.45, ..Material::default() });
    }
    let mat = portrait::skin_material(&mut r, &painted_hands).unwrap();
    put(&mut scene, &mut r, &hands.mesh(), mat);
    dress(&mut scene, &mut r, pieces);
    let iris = portrait::iris_picture(1024, vec3(0.05, 0.16, 0.20), vec3(0.30, 0.42, 0.30));
    let iris = r.add_texture(&iris, 1024, 1024).unwrap();
    let hair = |root: [f32; 3], tip: [f32; 3], rough: f32| Material { color: [root[0], root[1], root[2], 1.0], scatter: tip, roughness: rough, kind: MaterialKind::Strands, clear_coat: 1.0, through: 0.5, double_sided: true, ..Material::default() };
    if anime.is_none() {
    put(&mut scene, &mut r, &portrait::lashes(&lids, &m, 7), hair([0.010, 0.006, 0.005], [0.006, 0.004, 0.004], 0.7));
    if std::env::var("BALD").is_err() {
        put(&mut scene, &mut r, &mane, hair([0.115, 0.038, 0.017], [0.245, 0.088, 0.036], 0.30));
    }
    }
    let tris = skin.triangles();
    let near = tailor::Near::new(&skin.points, &tris, 0.006);
    if anime.is_none() {
    put(&mut scene, &mut r, &portrait::brows(&near, &m, 9), hair([0.10, 0.045, 0.028], [0.13, 0.06, 0.04], 0.45));
    }
    let face = vec3(head.head.x, -head.head.z, head.head.y + 0.07);
    for (name, eye, to, fov) in [
        
        ("face", face + vec3(0.0, -1.3, 0.0), face, 15.0),
        ("three", face + vec3(-0.75, -1.0, 0.02), face, 15.0),
        ("eye", vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y) + vec3(-0.12, -0.55, 0.02), vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y), 8.0),
        ("mouth", vec3(m.mouth.x, -m.mouth.z, m.mouth.y) + vec3(-0.10, -0.5, 0.01), vec3(m.mouth.x, -m.mouth.z, m.mouth.y - 0.004), if quick { 5.0 } else { 9.0 }),
        ("whole", vec3(-0.7, -4.6, 1.15), vec3(0.0, 0.0, 0.86), 26.0),
        ("back", vec3(0.5, 2.2, 1.6), vec3(0.0, 0.0, 1.25), 21.0),
        ("behind", vec3(1.4, 4.0, 1.25), vec3(0.0, 0.0, 0.86), 26.0),
        ("chest", vec3(-0.35, -1.6, 1.42), vec3(0.0, 0.0, 1.27), 21.0),
        ("arm", vec3(-1.1, -1.4, 1.2), vec3(-0.22, -0.12, 1.08), 17.0),
        ("skin", vec3(-0.30, -0.95, m.mouth.y + 0.04), vec3(-0.006, -0.12, m.mouth.y + 0.026), 8.6),
        ("pores", vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y) + vec3(-0.16, -0.42, -0.02), vec3(-0.026, -m.eyes[1].z - 0.01, m.eyes[1].y - 0.030), 8.0),
        ("hand", vec3(-0.75, -1.0, 1.0), vec3(-0.272, -0.225, 0.885), 9.0),
        ("bust", vec3(-0.55, -1.9, 1.62), vec3(0.0, 0.0, 1.46), 21.0),
        ("lace", vec3(-0.15, -0.95, 1.50), vec3(0.0, -0.05, 1.38), 14.0),
        ("hem", vec3(-0.35, -1.5, 0.95), vec3(0.0, -0.1, 0.72), 17.0),
        ("satin", vec3(0.7, 1.4, 1.3), vec3(0.05, 0.15, 1.05), 20.0),
        ("boot", vec3(-0.8, -1.7, 0.6), vec3(-0.12, -0.03, 0.26), 21.0),
        ("side", face + vec3(-1.3, 0.0, 0.0), face, 15.0),
    ] {
        if !want.is_empty() && !want.iter().any(|x| x == name) {
            continue;
        }
        scene.camera = studio::look(eye, to, fov);
        // she looks at whoever is looking, as far as eyes turn
        let seen = vec3(eye.x, eye.z, -eye.y);
        let worn = scene.objects.len();
        for (e, s) in [(m0.eyes[0], 1.0f32), (m0.eyes[1], -1.0)].into_iter().filter(|_| anime.is_none()) {
            let at = (seen - e).normalize();
            let gaze = if at.z > 0.2 { vec3(at.x.clamp(-0.42, 0.42) + s * 0.02, at.y.clamp(-0.2, 0.2), at.z.max(0.3)) } else { vec3(s * 0.035, -0.02, 1.0) };
            let eye = portrait::eye(e, m0.eye_radius, gaze, &sculpt);
            put(&mut scene, &mut r, &eye.ball, Material { color: [1.0; 4], texture: Some(iris), roughness: 0.45, kind: MaterialKind::Eye, ..Material::default() });
            put(&mut scene, &mut r, &eye.dome, Material { color: [0.0, 0.0, 0.0, 0.01], roughness: 0.13, kind: MaterialKind::Glass, clear_coat: 1.0, no_shadow: true, ..Material::default() });
        }
        let px = studio::shoot(&mut r, &scene, w, h, 2).unwrap();
        scene.objects.truncate(worn);
        image::save_buffer(format!("{out}/{name}.png"), &px, w, h, image::ColorType::Rgba8).unwrap();
    }
}
