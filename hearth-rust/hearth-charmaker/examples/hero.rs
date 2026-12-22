//! The detail test: one adult hero in a full adventurer's outfit. `hero MAKEHUMAN_DATA OUT_FOLDER [views,...] [WxH]`
use std::path::Path;

use glam::{Quat, vec3};
use hearth_charmaker::{fabric, human::*, portrait, strands, studio, tailor, wardrobe};
use hearth_render::{Material, MaterialKind, Object, Renderer};

/// Her body and face: a grown woman, tall and athletic.
fn body(data: &Path) -> Result<Human, String> {
    let plain = std::env::var("PLAIN").is_ok();
    let mut h = Human::load(data)?;
    let m = "macrodetails";
    h.shape(&format!("{m}/universal-female-young-averagemuscle-averageweight"), 0.75)?;
    h.shape(&format!("{m}/universal-female-young-averagemuscle-minweight"), 0.25)?;
    h.shape(&format!("{m}/caucasian-female-young"), 0.45)?;
    h.shape(&format!("{m}/asian-female-young"), 0.55)?;
    h.shape(&format!("{m}/proportions/female-young-averagemuscle-averageweight-idealproportions"), 0.8)?;
    h.shape(&format!("{m}/height/female-young-averagemuscle-averageweight-maxheight"), 0.25)?;
    for (n, w) in FACE.iter().filter(|_| !plain) {
        if let Some(both) = n.strip_prefix("*") {
            let (f, s) = both.split_once('/').unwrap();
            h.shape_both(f, s, *w)?;
        } else {
            h.shape(n, *w)?;
        }
    }
    for (n, w) in BUILD {
        h.shape(n, *w)?;
    }
    h.stand();
    Ok(h)
}

/// Her build: shoulders a little broader than her hips, a natural waist.
const BUILD: &[(&str, f32)] = &[
    ("measure/measure-waist-circ-decr", 0.0),
];

const FACE: &[(&str, f32)] = &[
    ("*eyes/eye-scale-incr", 0.22),
    ("*eyes/eye-corner2-up", 0.25),
    ("expression/units/caucasian/eye-left-slit", 0.30),
    ("expression/units/caucasian/eye-right-slit", 0.30),
    ("*eyes/eye-bag-decr", 0.6),
    ("nose/nose-scale-horiz-decr", 0.30),
    ("nose/nose-point-up", 0.25),
    ("nose/nose-width2-decr", 0.2),
    ("nose/nose-volume-decr", 0.15),
    ("mouth/mouth-lowerlip-volume-incr", 0.15),
    ("mouth/mouth-scale-horiz-decr", 0.10),
    ("mouth/mouth-angles-up", 0.15),
    ("mouth/mouth-upperlip-volume-incr", 0.15),
    ("mouth/mouth-upperlip-height-incr", 0.30),
    ("mouth/mouth-cupidsbow-incr", 0.45),
    ("*ears/ear-trans-up", 0.45),
    ("*ears/ear-wing-decr", 0.60),
    ("*ears/ear-scale-decr", 0.15),
    ("chin/chin-prominent-incr", 0.15),
    ("chin/chin-height-incr", 0.10),
    ("chin/chin-bones-incr", 0.20),
    ("chin/chin-width-decr", 0.15),
    ("chin/chin-jaw-drop-decr", 0.25),
    ("head/head-oval", 0.35),
    ("forehead/forehead-scale-vert-decr", 0.10),
    ("*cheek/cheek-bones-incr", 0.15),
];

/// The fabrics the outfit is made of, and each piece of it put in the scene.
fn dress(scene: &mut hearth_render::Scene, r: &mut Renderer, pieces: Vec<wardrobe::Piece>, world: &[glam::Affine3A], rig: &[Vec<tailor::Weights>]) {
    use wardrobe::Cloth;
    let mut made: std::collections::HashMap<Cloth, (Material, glam::Vec2)> = std::collections::HashMap::new();
    let black = [0.0; 3];
    for (p, rig) in pieces.into_iter().zip(rig) {
        let (mat, tile) = *made
            .entry(p.cloth)
            .or_insert_with(|| {
                let (f, silky, fuzz, through) = match p.cloth {
                    Cloth::Linen => (fabric::linen(), 0.0, [0.05; 3], 0.30),
                    Cloth::Wool => (fabric::cloth(1024, fabric::Weave::Twill, 48, 0.000_95, fabric::Yarn { warp: vec3(0.022, 0.085, 0.095), weft: vec3(0.016, 0.055, 0.07), full: 1.0, uneven: 0.25, twist: 1.0, rough: 0.86 }), 0.0, [0.02, 0.04, 0.04], 0.0),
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
            });
        let mut mesh = p.mesh;
        bend_mesh(world, &mut mesh, rig);
        for v in &mut mesh.vertices {
            v.uv = [v.uv[0] / tile.x, v.uv[1] / tile.y];
        }
        let mesh = r.add_mesh(&mesh).unwrap();
        scene.objects.push(Object { mesh, transform: to_world(), material: mat });
    }
}

const NAMES: [&str; 24] = ["leggings", "boots", "soles", "shirt", "trim", "bodice", "vest", "sleeve", "cuff", "bracer", "buckles", "collar", "cravat", "jabot", "skirt", "skirt trim", "waist", "cape", "cape trim", "stitches", "strap", "", "", ""];
const CLOTHS: [wardrobe::Cloth; 11] = {
    use wardrobe::Cloth::*;
    [Linen, Wool, Satin, Knit, Leather, DarkLeather, Sole, LaceEdge, Trim, Brass, Thread]
};

fn put_away(pieces: &[wardrobe::Piece], solid: &tailor::Field) -> Vec<u8> {
    let mut b = Vec::new();
    let mut n = |b: &mut Vec<u8>, x: u32| b.extend(x.to_le_bytes());
    n(&mut b, solid.d.len() as u32);
    solid.d.iter().for_each(|x| b.extend(x.to_le_bytes()));
    n(&mut b, pieces.len() as u32);
    for p in pieces {
        n(&mut b, NAMES.iter().position(|x| *x == p.name).expect(p.name) as u32);
        n(&mut b, CLOTHS.iter().position(|x| *x == p.cloth).unwrap() as u32);
        n(&mut b, p.mesh.vertices.len() as u32);
        n(&mut b, p.mesh.indices.len() as u32);
        p.mesh.vertices.iter().for_each(|v| v.pos.iter().chain(&v.normal).chain(&v.uv).for_each(|x| b.extend(x.to_le_bytes())));
        p.mesh.indices.iter().for_each(|x| b.extend(x.to_le_bytes()));
    }
    b
}

fn take_out(b: &[u8], solid: &mut tailor::Field) -> Vec<wardrobe::Piece> {
    let mut at = b.chunks_exact(4).map(|c| <[u8; 4]>::try_from(c).unwrap());
    let mut next = || at.next().unwrap();
    let n = u32::from_le_bytes(next()) as usize;
    assert_eq!(n, solid.d.len(), "made for another body");
    solid.d.iter_mut().for_each(|x| *x = f32::from_le_bytes(next()));
    (0..u32::from_le_bytes(next()))
        .map(|_| {
            let [name, cloth, v, i] = std::array::from_fn(|_| u32::from_le_bytes(next()) as usize);
            let vertices = (0..v).map(|_| { let a: [f32; 8] = std::array::from_fn(|_| f32::from_le_bytes(next())); hearth_render::Vertex { pos: [a[0], a[1], a[2]], normal: [a[3], a[4], a[5]], uv: [a[6], a[7]] } }).collect();
            let indices = (0..i).map(|_| u32::from_le_bytes(next())).collect();
            wardrobe::Piece { name: NAMES[name], cloth: CLOTHS[cloth], mesh: hearth_render::MeshData { vertices, indices, ..Default::default() } }
        })
        .collect()
}

/// How she stands: her weight on her right leg, the other knee loose, arms hanging, her head turned a little our way.
fn stance(her: &Human) -> Vec<glam::Affine3A> {
    let (x, y, z) = (|d: f32| Quat::from_rotation_x(d.to_radians()), |d: f32| Quat::from_rotation_y(d.to_radians()), |d: f32| Quat::from_rotation_z(d.to_radians()));
    let mut t: Vec<(String, Quat)> = [
        ("root", z(-3.6) * y(3.0)),
        ("spine04", z(2.2)), ("spine03", z(2.4)), ("spine02", z(1.4) * y(-3.0)), ("spine01", z(0.8)),
        ("neck01", z(-1.2) * y(-2.5)), ("neck02", y(-2.5)), ("head", z(-2.2) * y(-4.0) * x(1.0)),
        ("clavicle.L", z(-1.5)), ("clavicle.R", z(-1.0)),
        ("upperarm01.L", z(0.5) * x(4.0)), ("upperarm01.R", z(2.0) * x(9.0)),
        ("lowerarm01.L", x(6.0) * z(2.0)), ("lowerarm01.R", x(14.0) * z(-2.0)),
        ("wrist.L", x(8.0)), ("wrist.R", x(12.0)),
        ("upperleg01.R", z(1.6) * y(-3.0)), ("upperleg01.L", z(5.4) * x(-7.0) * y(6.0)),
        ("lowerleg01.L", x(9.0)), ("foot.L", x(-2.0) * y(7.0)),
    ]
    .into_iter()
    .map(|(n, q)| (n.to_string(), q))
    .collect();
    // fingers: curled softly, the little one most, and drawn together
    for (s, side) in [("L", 1.0f32), ("R", -1.0)] {
        let way = |f: usize, k: usize| { let b = &her.bones[her.bone(&format!("finger{f}-{k}.{s}"))]; (b.tail - b.head).normalize_or(-glam::Vec3::Y) };
        let across = her.bones[her.bone(&format!("finger5-1.{s}"))].head - her.bones[her.bone(&format!("finger2-1.{s}"))].head;
        let mut palm = across.cross(way(3, 1)).normalize();
        if palm.x * side > 0.0 {
            palm = -palm;
        }
        for (f, curl) in [(2usize, [9.0f32, 15.0, 8.0]), (3, [15.0, 20.0, 10.0]), (4, [20.0, 24.0, 12.0]), (5, [24.0, 24.0, 14.0])] {
            for (k, c) in curl.into_iter().enumerate() {
                let d = way(f, k + 1);
                let mut q = Quat::from_axis_angle(d.cross(palm).normalize(), c.to_radians());
                if k == 0 {
                    q *= Quat::from_rotation_arc(d, d.lerp(way(3, 1), 0.45).normalize());
                }
                t.push((format!("finger{f}-{}.{s}", k + 1), q));
            }
        }
        for (k, c) in [6.0f32, 10.0, 12.0].into_iter().enumerate() {
            let d = way(1, k + 1);
            t.push((format!("finger1-{}.{s}", k + 1), Quat::from_rotation_arc(d, d.lerp(way(2, 1), c / 57.0).normalize())));
        }
    }
    let turns: Vec<(&str, Quat)> = t.iter().map(|(n, q)| (n.as_str(), *q)).collect();
    let mut world = her.turned(&turns);
    // over the foot she stands on, both soles on the ground
    let sole = |w: &[glam::Affine3A], s: &str| { let i = her.bone(&format!("toe1-1.{s}")); w[i].transform_point3(her.bones[i].head) - her.bones[i].head };
    let (r, l) = (sole(&world, "R"), sole(&world, "L"));
    println!("soles moved: right {r:.3}, left {l:.3}");
    let foot = her.bone("foot.R");
    let stand = world[foot].transform_point3(her.bones[foot].head);
    let shift = glam::Vec3A::from(vec3(-0.045 - stand.x, -r.y, 0.0));
    world.iter_mut().for_each(|w| w.translation += shift);
    world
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
        let arm: Vec<bool> = her.bones.iter().map(|b| ["upperarm", "lowerarm", "wrist", "finger", "metacarpal", "shoulder"].iter().any(|k| b.name.starts_with(k))).collect();
        let body = her.quads(|g, _| g == "body");
        for k in 0..42 {
            let y = 0.80 + k as f32 * 0.02;
            let l: Vec<_> = body.points.iter().zip(&body.weights).filter(|(p, (j, w))| (p.y - y).abs() < 0.012 && (0..4).all(|k| w[k] < 0.2 || !arm[j[k] as usize])).map(|x| *x.0).collect();
            let (x, a, b) = l.iter().fold((0.0f32, 9.0f32, -9.0f32), |m, p| (m.0.max(p.x), m.1.min(p.z), m.2.max(p.z)));
            println!("GIRTH {y:.2}: wide {:.0} mm deep {:.0} mm", x * 2000.0, (b - a) * 1000.0);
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
    println!("mouth before: {:?} {:?}", m0.mouth, plain.mouth);
    let sculpt = portrait::ideal(&m0, std::env::var("IDEAL").ok().and_then(|x| x.parse().ok()).unwrap_or(0.35));
    for p in &mut her.points {
        *p = sculpt.on(*p);
    }
    portrait::round_skull(&mut her.points, vec3(0.0, m0.eyes[0].y + 0.012, m0.eyes[0].z - 0.080));
    let mut m = portrait::marks(&her);
    m.eyes = [sculpt.on(m0.eyes[0]), sculpt.on(m0.eyes[1])];
    if std::env::var("MEASURE").is_ok() {
        let c = vec3(0.0, m.eyes[0].y + 0.012, m.eyes[0].z - 0.080);
        println!("{m:?}");
        let body = her.quads(|g, f| g == "body" && f.iter().all(|&v| her.points[v as usize].y > m.chin.y - 0.03)).smooth();
        for (name, off) in [("profile", 0.0f32), ("across", 1.0)] {
            for k in 0..19 {
                let a = (k as f32 * 10.0).to_radians();
                let d = if off == 0.0 { vec3(0.0, a.sin(), a.cos()) } else { vec3(a.cos(), a.sin(), 0.0) };
                let far = body.points.iter().filter(|p| (**p - c).normalize().dot(d) > 0.9985).map(|p| p.distance(c)).fold(0.0, f32::max);
                print!("{name} {}: {:.1}  ", k * 10, far * 1000.0);
            }
            println!();
        }
        for x in [0.0f32, 0.01, 0.02, 0.03, 0.04, 0.05, 0.055, 0.06, 0.065, 0.07] {
            let l = body.points.iter().filter(|p| (p.x - x).abs() < 0.004 && p.y < m.mouth.y + 0.02 && p.z > -0.06).copied().min_by(|a, b| a.y.total_cmp(&b.y));
            println!("jaw at x {:.0}: {:?}", x * 1000.0, l);
        }
        return;
    }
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
    let mut skin = her.quads(on_head).smooth().smooth().smooth();
    let rest = before.quads(on_head).smooth().smooth().smooth().points;
    portrait::wrap_head(&mut skin, &m);
    let inner = portrait::mouth_inside(&mut skin, &rest, &plain);
    let mut hands = her.quads(on_hand).smooth().smooth();
    let hands_rest = hands.points.clone();
    // the hands' corner of MakeHuman's picture, spread over the whole of ours
    for t in hands.uvs.iter_mut().flatten() {
        *t = (*t - glam::vec2(0.35, 0.83)) / glam::vec2(0.43, 0.17);
    }
    let mut lids = portrait::lid_lines(&her, &m);
    let (_, dark) = if std::env::var("NOCARVE").is_ok() { (vec![vec3(9.0, 9.0, 9.0); 2], vec![0.0; skin.points.len()]) } else { portrait::carve(&mut skin, &rest, &plain, &m, &lids[0]) };
    // the outer corners of the lids run out softly
    let outer: Vec<_> = lids[0].iter().map(|l| (l[39], 0.0100, 0.9)).collect();
    portrait::ease(&mut skin, &outer, 60);
    let corners = [1.0f32, -1.0].map(|s| (m.mouth + vec3(s * 0.0232, -0.0072, -0.0125), 0.0065, 0.9));
    portrait::ease(&mut skin, &corners, 50);
    portrait::ease(&mut skin, &[(m.mouth + vec3(0.0, -0.0190, -0.004), 0.014, 0.8), (m.mouth + vec3(0.010, -0.0180, -0.007), 0.012, 0.8), (m.mouth + vec3(-0.010, -0.0180, -0.007), 0.012, 0.8)], 40);
    let t = std::time::Instant::now();
    let mut open = portrait::openness(&skin, 0.016);
    open.iter_mut().zip(&dark).for_each(|(o, d)| *o *= 1.0 - 0.93 * d);
    println!("openness in {:.1} s, {} points, least {:.2}", t.elapsed().as_secs_f32(), open.len(), open.iter().copied().fold(1.0, f32::min));
    // the anime face: a head from an anime model, over the same neck and clothes
    let mut anime = (std::env::var("STYLE").as_deref() == Ok("anime")).then(|| {
        let file = hearth_assets::load(Path::new(&std::env::var("ANIME").expect("ANIME: an anime model (.vrm)"))).unwrap();
        let top = skin.points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let head = portrait::anime_head(&file, &m, top, 1.02).expect("a VRoid head");
        println!("anime {:?} {:?}", head.marks, head.parts.iter().map(|p| p.0.as_str()).collect::<Vec<_>>());
        (file, head)
    });
    if let Some((_, a)) = &anime {
        // skull, ears and neck are ours; our own face sinks away behind the drawn one
        let chin = m.chin.y;
        for p in &mut skin.points {
            let t = strands::smooth(0.030, 0.075, p.z) * strands::smooth(chin - 0.035, chin - 0.005, p.y) * strands::smooth(chin + 0.185, chin + 0.160, p.y);
            let q = vec3(p.x * 0.80, p.y + 0.004, 0.030 + (p.z - 0.030) * 0.62);
            *p = p.lerp(q, t);
            // (and the jaw into the neck)
            let j = strands::smooth(chin - 0.030, chin - 0.004, p.y) * strands::smooth(chin + 0.075, chin + 0.050, p.y) * strands::smooth(-0.020, 0.012, p.z);
            let v = glam::vec2(p.x, p.z - 0.022);
            let r = v.length().max(1e-6);
            let to = v * (1.0 + (r.min(0.046) / r - 1.0) * j);
            (p.x, p.z) = (to.x, to.y + 0.022);
        }
        m = a.marks;
        lids = Default::default();
    }
    let crown = strands::Crown { middle: vec3(0.0, m.eyes[0].y + 0.028, m.eyes[0].z - 0.082), eyes: m.eyes[0].y, part: 0.010 };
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
    // (WORN: the outfit as it was last made, when nothing about it changed)
    let worn = store.join("worn.bin");
    let pieces = if std::env::var("FACE").is_ok() {
        Vec::new()
    } else if std::env::var("WORN").is_ok() {
        take_out(&std::fs::read(&worn).unwrap(), &mut solid)
    } else {
        let p = wardrobe::adventurer(&her, &mut solid, &mut keep);
        std::fs::write(&worn, put_away(&p, &solid)).unwrap();
        p
    };
    println!("dressed in {:.1} s, {} triangles", t0.elapsed().as_secs_f32(), pieces.iter().map(|p| p.mesh.indices.len() / 3).sum::<usize>());
    if let Some((_, a)) = &mut anime {
        // the drawn face runs into her own skull at its edges, under the hair
        let eye = a.marks.eyes[0].y;
        for (n, s, _) in &mut a.parts {
            if n.contains("Face_00_SKIN") {
                for p in &mut s.points {
                    let t = strands::smooth(eye + 0.050, eye + 0.090, p.y).max(strands::smooth(0.070, 0.038, p.z));
                    *p = p.lerp(solid.onto(*p, 0.0006), t);
                }
            }
        }
    }
    if let Some((_, a)) = &anime {
        // the hair lies on this head, not ours
        let cut = a.marks.chin.y + 0.004;
        let brow = a.marks.eyes[0].y + 0.066;
        solid = solid.cut(|p| (p.y - cut).min(p.z - 0.055).min(brow - p.y));
        for (n, s, _) in &a.parts {
            if n.contains("Face_00_SKIN") {
                // (its eyes, mouth and neck are holes: what's inside is told by looking from the side, where there are none)
                solid.add(&tailor::Field::new(&s.points, &s.tris, solid.cell, solid.band, 0.05).eased(1));
            }
        }
    }
    if anime.is_some() {
        // two heads joined: one smooth skull for the hair to lie on
        let round = solid.eased(8);
        let (chin, eye) = (m.chin.y, m.eyes[0].y);
        let [nx, ny, _] = solid.dims;
        for i in 0..solid.d.len() {
            let y = solid.low.y + (i / nx % ny) as f32 * solid.cell;
            let t = strands::smooth(chin + 0.02, eye, y);
            if t > 0.0 {
                // (only ever filled, never cut)
                solid.d[i] = solid.d[i].min(solid.d[i] + (round.d[i] - solid.d[i]) * t);
            }
        }
    }
    let style = strands::Style::default();
    let clay = std::env::var("CLAY").is_ok();
    let mane = strands::mane(&style, &crown, &solid, if clay { 0.002 } else if quick { 0.35 } else { 1.0 }, 5);
    println!("hair: {} triangles, {:.1} s", mane.indices.len() / 3, t0.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let skin_size: usize = std::env::var("SKIN").ok().and_then(|x| x.parse().ok()).unwrap_or(if quick { 2048 } else { 4096 });
    let painted = portrait::paint_skin(&her, &skin, &rest, &plain, &m, &lids[0], &paint, if anime.is_none() { &open } else { &[] }, if anime.is_none() { skin_size } else { skin_size / 4 });
    let hands_open = portrait::openness(&hands, 0.010);
    let painted_hands = portrait::paint_skin(&her, &hands, &hands_rest, &m0, &m, &lids[0], &paint, &hands_open, if quick { 1024 } else { skin_size.max(4096) });
    println!("skin painted in {:.1} s; {:?}", t.elapsed().as_secs_f32(), m);
    if std::env::var("FLAT").is_ok() {
        for (k, px) in [("color", &painted.color), ("normal", &painted.normal), ("orm", &painted.orm)] {
            image::save_buffer(format!("{out}/skin-{k}.png"), px, painted.n as u32, painted.n as u32, image::ColorType::Rgba8).unwrap();
        }
    }
    // she's dressed standing straight; now she takes her pose
    let world = if std::env::var("STRAIGHT").is_ok() || clay { vec![glam::Affine3A::IDENTITY; her.bones.len()] } else { stance(&her) };
    let head_by = glam::Mat4::from(world[her.bone("head")]);
    let hand_by = glam::Mat4::from(world[her.bone("wrist.R")]);
    let by_head = to_world() * head_by * to_world().inverse();
    let by_hand = to_world() * hand_by * to_world().inverse();
    let bare = skin.clone();
    bend(&world, &mut skin.points, &skin.weights);
    bend(&world, &mut hands.points, &hands.weights);
    let mut mane = mane;
    {
        // hair goes with the head, its ends with the chest they lie on
        let (a, b) = (her.bone("head") as u8, her.bone("spine01") as u8);
        let neck = her.bones[her.bone("neck01")].head.y;
        let w: Vec<tailor::Weights> = mane.vertices.iter().map(|v| { let t = strands::smooth(m.chin.y + 0.03, neck - 0.07, v.pos[1]); ([a, b, 0, 0], [1.0 - t, t, 0.0, 0.0]) }).collect();
        bend_mesh(&world, &mut mane, &w);
    }
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let mut scene = studio::scene(&mut r, vec3(0.0, 0.0, 1.5)).unwrap();
    let grey = Material { color: [0.36, 0.35, 0.34, 1.0], roughness: 0.62, ..Material::default() };
    let mat = if clay { grey } else { portrait::skin_material(&mut r, &painted).unwrap() };
    if let Ok(t) = std::env::var("TRY") {
        // (which light or effect a mark comes from)
        if t.contains("ao") { scene.post.ao = 0.0; }
        if t.contains("bounce") { scene.post.bounce = 0.0; }
        if t.contains("sun") { scene.sun = None; }
        if t.contains("panels") { scene.lights.clear(); }
    }
    // (what moves with its own bones is already in place; the rest goes with the head)
    let place = |scene: &mut hearth_render::Scene, r: &mut Renderer, mesh: &hearth_render::MeshData, material: Material| {
        let mesh = r.add_mesh(mesh).unwrap();
        scene.objects.push(Object { mesh, transform: to_world(), material });
    };
    let put = |scene: &mut hearth_render::Scene, r: &mut Renderer, mesh: &hearth_render::MeshData, material: Material| {
        let mesh = r.add_mesh(mesh).unwrap();
        scene.objects.push(Object { mesh, transform: to_world() * head_by, material });
    };
    if clay {
        // (how open each place is, as a shade of grey)
        let ramp: Vec<u8> = (0..256).flat_map(|i| { let v = if std::env::var("OPEN").is_ok() { i as f32 / 255.0 } else { strands::smooth(0.18, 0.85, i as f32 / 255.0) }; let w = ((0.03 + 0.97 * v).powf(1.0 / 2.2) * 255.0) as u8; if std::env::var("OPEN").is_ok() { [w, 255 - w, 0, 255] } else { [w, w, w, 255] } }).collect();
        let ramp = r.add_texture(&ramp, 256, 1).unwrap();
        let mut q = Quads { points: skin.points.clone(), weights: skin.weights.clone(), from: skin.from.clone(), faces: skin.faces.clone(), uvs: Vec::new() };
        q.uvs = q.faces.iter().map(|f| f.map(|v| glam::vec2(0.02 + 0.96 * open[v as usize], 0.5))).collect();
        place(&mut scene, &mut r, &q.mesh(), Material { texture: Some(ramp), ..mat });
    } else {
        place(&mut scene, &mut r, &skin.mesh(), mat);
    }
    if let Some((file, a)) = &anime {
        for (n, s, tex) in &a.parts {
            if n.contains("Face_00_SKIN") {
                let s = s.finer().finer();
                let q = Quads::of_sheet(&s);
                // her lips drawn with the same outline, sized to this mouth
                let rest: Vec<glam::Vec3> = s.points.iter().map(|p| { let d = *p - m.mouth; plain.mouth + vec3(d.x * 2.05, (d.y - 0.0030 * strands::smooth(0.002, 0.013, d.x.abs())) * 2.35 + 0.0020, if d.length() < 0.03 { -0.004 } else { -0.05 }) }).collect();
                let paint = portrait::Paint { brows: 0.0, lips: vec3(0.66, 0.235, 0.205), makeup: 0.8, ..paint };
                let painted = portrait::paint_skin(&her, &q, &rest, &plain, &m, &lids[0], &paint, &[], skin_size);
                let mat = portrait::skin_material(&mut r, &painted).unwrap();
                put(&mut scene, &mut r, &s.mesh(glam::Vec2::ONE), mat);
            } else {
                let image = tex.map(|t| &file.images[t]);
                let texture = image.map(|i| {
                    let mut px = i.rgba.to_vec();
                    if n.contains("Eyeline") || n.contains("Eyelash") {
                        // (its own colours taken out: dark brown lines and a warm shade on the lid)
                        for c in px.chunks_exact_mut(4) {
                            let l = (c[0] as f32 * 0.3 + c[1] as f32 * 0.6 + c[2] as f32 * 0.1) / 255.0;
                            let pink = strands::smooth(0.35, 0.65, l);
                            let to = [30.0 + 150.0 * pink, 18.0 + 90.0 * pink, 16.0 + 74.0 * pink];
                            (0..3).for_each(|k| c[k] = to[k] as u8);
                            c[3] = (c[3] as f32 * (1.0 - 0.55 * pink)) as u8;
                        }
                    }
                    r.add_texture(&px, i.width, i.height).unwrap()
                });
                let wet = n.contains("_EYE");
                let tint = if n.contains("EyeIris") { [0.22, 0.62, 0.62] } else if n.contains("EyeWhite") { [0.62, 0.61, 0.63] } else if n.contains("Brow") { [0.30, 0.27, 0.27] } else if n.contains("FaceMouth") { [0.30, 0.085, 0.075] } else { [1.0; 3] };
                put(&mut scene, &mut r, &s.finer().mesh(glam::Vec2::ONE), Material { color: [tint[0], tint[1], tint[2], if n.contains("EyeWhite") || n.contains("Mouth") { 1.0 } else { 0.99 }], texture, roughness: if wet { 0.85 } else { 0.9 }, no_shadow: true, double_sided: true, ..Material::default() });
            }
        }
    } else {
        {
            let dark = &inner;
            put(&mut scene, &mut r, &dark.mesh(), Material { color: if clay { [0.02, 0.02, 0.02, 1.0] } else { [0.030, 0.006, 0.005, 1.0] }, roughness: 1.0, ..Material::default() });
        }
    }
    let mat = portrait::skin_material(&mut r, &painted_hands).unwrap();
    place(&mut scene, &mut r, &hands.mesh(), mat);
    let rig = wardrobe::rig(&her, &pieces);
    dress(&mut scene, &mut r, pieces, &world, &rig);
    let iris = portrait::iris_picture(1024, vec3(0.05, 0.16, 0.20), vec3(0.30, 0.42, 0.30));
    let iris = r.add_texture(&iris, 1024, 1024).unwrap();
    let hair = |root: [f32; 3], tip: [f32; 3], rough: f32| Material { color: [root[0], root[1], root[2], 1.0], scatter: tip, roughness: rough, kind: MaterialKind::Strands, clear_coat: 1.0, through: 0.5, double_sided: true, ..Material::default() };
    if anime.is_none() && !clay {
    put(&mut scene, &mut r, &portrait::lashes(&lids, &m, 7), hair([0.010, 0.006, 0.005], [0.006, 0.004, 0.004], 0.7));
        let (pink, water) = portrait::eye_corners(&lids, &m);
        put(&mut scene, &mut r, &pink, Material { color: [0.62, 0.36, 0.31, 1.0], roughness: 0.30, scatter: [1.0, 0.3, 0.2], kind: MaterialKind::Skin, clear_coat: 0.6, ..Material::default() });
        // the upper lid's soft shade on the ball
        let dim: Vec<u8> = (0..64).flat_map(|j| (0..32).flat_map(move |i| { let (u, v) = (i as f32 / 31.0, j as f32 / 63.0); let a = 0.62 * (1.0 - strands::smooth(0.0, 1.0, v)).powf(1.3) * strands::smooth(0.0, 0.08, u) * strands::smooth(1.0, 0.92, u) * if j == 0 { 0.0 } else { 1.0 }; [26, 14, 14, (a * 255.0) as u8] })).collect();
        let dim = r.add_texture(&dim, 32, 64).unwrap();
        put(&mut scene, &mut r, &water, Material { color: [1.0, 1.0, 1.0, 0.99], texture: Some(dim), roughness: 1.0, no_shadow: true, double_sided: true, ..Material::default() });
    }
    if std::env::var("BALD").is_err() && !clay {
        put(&mut scene, &mut r, &strands::downy(&crown, &solid, 900, 5), hair([0.11, 0.050, 0.030], [0.20, 0.095, 0.055], 0.5));
        place(&mut scene, &mut r, &mane, hair([0.088, 0.034, 0.018], [0.22, 0.088, 0.040], 0.32));
    }
    let tris = bare.triangles();
    let near = tailor::Near::new(&bare.points, &tris, 0.006);
    if anime.is_none() && !clay {
    put(&mut scene, &mut r, &portrait::brows(&near, &m, 9), hair([0.085, 0.040, 0.026], [0.12, 0.058, 0.038], 0.6));
    }
    let face = vec3(head.head.x, -head.head.z, head.head.y + 0.07);
    for (name, eye, to, fov) in [
        
        ("face", face + vec3(0.0, -1.3, 0.0), face, 15.0),
        ("three", face + vec3(-0.75, -1.0, 0.02), face, 15.0),
        ("eye", vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y) + vec3(-0.12, -0.55, 0.02), vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y), 8.0),
        ("mouth", vec3(m.mouth.x, -m.mouth.z, m.mouth.y) + vec3(-0.10, -0.5, 0.01), vec3(m.mouth.x, -m.mouth.z, m.mouth.y - 0.004), if quick { 5.0 } else { 9.0 }),
        ("whole", vec3(-0.7, -4.6, 1.15), vec3(0.0, 0.0, 0.87), 22.5),
        ("back", vec3(0.5, 2.2, 1.6), vec3(0.0, 0.0, 1.25), 21.0),
        ("behind", vec3(1.4, 4.0, 1.25), vec3(0.0, 0.0, 0.86), 26.0),
        ("chest", vec3(-0.35, -1.6, 1.42), vec3(0.0, 0.0, 1.27), 21.0),
        ("arm", vec3(-1.1, -1.4, 1.2), vec3(-0.22, -0.12, 1.08), 17.0),
        ("skin", vec3(-0.30, -0.95, m.mouth.y + 0.04), vec3(-0.006, -0.12, m.mouth.y + 0.026), 8.6),
        ("pores", vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y) + vec3(-0.16, -0.42, -0.02), vec3(-0.026, -m.eyes[1].z - 0.01, m.eyes[1].y - 0.030), 8.0),
        ("hand", vec3(-0.75, -1.0, 1.0), vec3(-0.272, -0.225, 0.885), 9.0),
        ("bust", vec3(-0.55, -1.9, 1.62), vec3(0.0, 0.0, 1.43), 19.5),
        ("lace", vec3(-0.15, -0.95, 1.50), vec3(0.0, -0.05, 1.38), 14.0),
        ("hem", vec3(-0.35, -1.5, 0.95), vec3(0.0, -0.1, 0.72), 17.0),
        ("satin", vec3(0.7, 1.4, 1.3), vec3(0.05, 0.15, 1.05), 20.0),
        ("boot", vec3(-0.8, -1.7, 0.6), vec3(-0.12, -0.03, 0.26), 21.0),
        ("side", face + vec3(-1.3, 0.0, 0.0), face, 15.0),
        ("p1", face + vec3(0.0, -2.0, 0.0), face + vec3(0.0, 0.0, -0.026), 8.8),
        ("p2", face + vec3(-1.30, -1.52, 0.03), face + vec3(0.0, 0.0, -0.026), 8.8),
        ("p3", face + vec3(-2.0, 0.0, 0.0), face + vec3(0.0, -0.012, -0.026), 8.8),
        ("p5", vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y) + vec3(-0.25, -1.95, 0.0), vec3(m.eyes[1].x, -m.eyes[1].z, m.eyes[1].y), 1.7),
        ("top", face + vec3(-0.75, -1.5, 0.75), face + vec3(0.02, -0.02, 0.10), 5.5),
        ("sh1", vec3(-0.45, -1.5, 1.75), vec3(-0.10, -0.03, m.chin.y - 0.075), 8.0),
        ("e2", vec3(m.eyes[0].x + 0.25, -1.9, m.eyes[0].y), vec3(m.eyes[0].x + 0.004, -m.eyes[0].z, m.eyes[0].y), 1.5),
        ("m1", vec3(-0.35, -1.9, m.mouth.y), vec3(0.0, -m.mouth.z, m.mouth.y - 0.004), 1.9),
        ("n1", vec3(-0.12, -0.6, m.nose.y - 0.25), vec3(0.0, -m.nose.z + 0.014, m.nose.y - 0.006), 4.0),
        ("n2", vec3(-0.12, -1.0, m.nose.y), vec3(0.0, -m.nose.z + 0.014, m.nose.y - 0.006), 2.6),
        ("p4", face + vec3(-0.45, -1.95, -0.02), vec3(0.0, -m.nose.z, m.nose.y - 0.004), 3.6),
    ] {
        if !want.is_empty() && !want.iter().any(|x| x == name) {
            continue;
        }
        // close views go with the head (or the hand)
        let by = match name {
            "whole" | "back" | "behind" | "chest" | "arm" | "bust" | "lace" | "hem" | "satin" | "boot" | "sh1" => glam::Mat4::IDENTITY,
            "hand" => by_hand,
            _ => by_head,
        };
        let (eye, to) = (by.transform_point3(eye), by.transform_point3(to));
        scene.camera = studio::look(eye, to, fov);
        // she looks at whoever is looking, as far as eyes turn
        let seen = vec3(eye.x, eye.z, -eye.y);
        let seen = head_by.inverse().transform_point3(seen);
        let worn = scene.objects.len();
        // (seen whole, she's lit from head to foot)
        let lamps = scene.lights.len();
        if ["whole", "behind", "hem", "boot"].contains(&name) {
            let side = vec3(-1.0, 0.45, 0.0).normalize();
            scene.lights.push(hearth_render::PointLight { position: vec3(-2.3, -2.2, 0.8) * if name == "behind" { vec3(-1.0, -1.0, 1.0) } else { glam::Vec3::ONE }, color: [1.0, 0.97, 0.94], intensity: 3.2, range: 12.0, spot: None, shadows: false, size: 0.0, along: glam::Vec3::Z * 0.8, across: side * if name == "behind" { -0.5 } else { 0.5 } });
        }
        for (e, s) in [(m0.eyes[0], 1.0f32), (m0.eyes[1], -1.0)].into_iter().filter(|_| anime.is_none()) {
            let at = (seen - e).normalize();
            let gaze = if at.z > 0.2 { vec3(at.x.clamp(-0.42, 0.42) + s * 0.02, at.y.clamp(-0.2, 0.2), at.z.max(0.3)) } else { vec3(s * 0.035, -0.02, 1.0) };
            let eye = portrait::eye(e, m0.eye_radius, gaze, &sculpt);
            if clay {
                for part in [&eye.ball, &eye.dome] {
                    put(&mut scene, &mut r, part, Material { color: [0.42, 0.41, 0.40, 1.0], roughness: 0.4, ..Material::default() });
                }
                continue;
            }
            put(&mut scene, &mut r, &eye.ball, Material { color: [1.0; 4], texture: Some(iris), roughness: 0.45, kind: MaterialKind::Eye, ..Material::default() });
            put(&mut scene, &mut r, &eye.dome, Material { color: [0.0, 0.0, 0.0, 0.01], roughness: 0.13, kind: MaterialKind::Glass, clear_coat: 1.0, no_shadow: true, ..Material::default() });
            put(&mut scene, &mut r, &eye.film, Material { color: [0.0, 0.0, 0.0, 0.01], roughness: 0.42, kind: MaterialKind::Glass, clear_coat: 0.04, no_shadow: true, ..Material::default() });
        }
        let px = studio::shoot(&mut r, &scene, w, h, 2).unwrap();
        scene.objects.truncate(worn);
        scene.lights.truncate(lamps);
        image::save_buffer(format!("{out}/{name}.png"), &px, w, h, image::ColorType::Rgba8).unwrap();
    }
}
