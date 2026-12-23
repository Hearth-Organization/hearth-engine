//! Monsters in rows, to look at: `bestiary_view monsters.json out.png "Slime" "Wolf Pup" ...` (each drawn at one size;
//! REAL=1: at their real sizes; WALK=0.3: that far through their walk; TURN=degrees; FINE=90; SIZE=1920x1080; COLS=6).
//! MONSTER_ART=folder: those made from their pictures (`<id>.glb`) where there is one; POSES=5: each one standing, then
//! through its walk.
//! `family:goblin-kin` or `track:beasts/Tails` gives every form of a family or a line, `EVERY=2` every second one.

use glam::{Mat4, Vec3, vec3};
use hearth_game::bestiary::{self, Form};
use hearth_render::{Camera, Material, MaterialKind, Object, Post, Renderer, Scene, SkinnedObject, Sky, Sun, shapes};

#[derive(serde::Deserialize)]
struct List {
    forms: Vec<Form>,
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    // (`folk`: the forms the character maker makes instead)
    let list: List = serde_json::from_str(&std::fs::read_to_string(&a[1]).expect("the monsters")).expect("the monsters");
    if a[2] == "folk" {
        for f in list.forms.iter().filter(|f| bestiary::person(f).is_some()) {
            println!("{}", f.name);
        }
        return;
    }
    let poses = num("POSES", 0.0) as usize;
    let every = num("EVERY", 1.0).max(1.0) as usize;
    let mut want: Vec<&Form> = Vec::new();
    for n in &a[3..] {
        if let Some(fam) = n.strip_prefix("family:") {
            want.extend(list.forms.iter().filter(|f| f.family == fam).step_by(every));
        } else if let Some((fam, track)) = n.strip_prefix("track:").and_then(|t| t.split_once('/')) {
            want.extend(list.forms.iter().filter(|f| f.family == fam && f.track == track).step_by(every));
        } else if let Some(f) = list.forms.iter().find(|f| f.name == *n) {
            want.push(f);
        } else {
            eprintln!("no {n}");
        }
    }
    let (w, h) = std::env::var("SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let mut r = Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    let mut scene = Scene { post: Post { ink: 1.0, flat_tone: true, bloom: 0.08, bloom_threshold: 0.9, saturation: 1.08, contrast: 1.05, ao: 0.5, smooth_edges: true, reflections: 0.0, bounce: 0.0, ..Post::default() }, shadows: true, ..Default::default() };
    let want: Vec<&Form> = want.into_iter().flat_map(|f| std::iter::repeat_n(f, poses.max(1))).collect();
    let cols = (num("COLS", if poses > 0 { poses as f32 } else { 6.0 }) as usize).min(want.len().max(1));
    let rows = want.len().div_ceil(cols);
    let real = std::env::var("REAL").is_ok();
    let t0 = std::time::Instant::now();
    let made: Vec<bestiary::Monster> = want.iter().map(|f| {
        let art = std::env::var("MONSTER_ART").ok().map(|d| std::path::PathBuf::from(d).join(format!("{}.glb", f.id))).filter(|p| p.exists());
        art.and_then(|p| bestiary::art::load(&p, &p.with_file_name(format!("{}-far.glb", f.id)), f.size_ft).map_err(|e| eprintln!("{}: {e}", f.name)).ok()).map(|m| if std::env::var("FAR").is_ok() { bestiary::Monster { moves: m.0.moves, ..m.1 } } else { m.0 }).unwrap_or_else(|| bestiary::make(f, num("FINE", 90.0) as u32))
    }).collect();
    println!("made {} in {:.1} s", made.len(), t0.elapsed().as_secs_f32());
    let (gap, deep) = (1.30, num("DEEP", 1.75));
    for (k, m) in made.iter().enumerate() {
        println!("{:2} {}: {} triangles, {} bones", k + 1, want[k].name, m.mesh.indices.len() / 3, m.moves.bones);
        let big = if real { 0.12 } else { 1.0 / (want[k].size_ft * 0.3048) };
        let row = k / cols;
        let c = (k % cols) as f32 - (cols.min(want.len() - row * cols) as f32 - 1.0) / 2.0;
        let skin = r.add_texture(&m.skin, m.side, m.side).unwrap();
        let glow = (!m.glow.is_empty()).then(|| r.add_texture(&m.glow, m.side, m.side).unwrap());
        let mesh = r.add_mesh(&m.mesh).unwrap();
        let walk = if poses > 0 { (k % poses) as f32 / (poses - 1).max(1) as f32 - if k % poses == 0 { 1.0 } else { 0.99 / (poses - 1).max(1) as f32 } } else { num("WALK", -1.0) };
        let clip = &m.moves.clips[(walk >= 0.0) as usize];
        let frame = (clip.first + ((walk.max(0.0) * clip.frames as f32) as u32).min(clip.frames - 1)) as usize;
        let bones = m.moves.matrices[(frame * m.moves.bones)..((frame + 1) * m.moves.bones)].to_vec();
        // the first row at the back
        let place = Mat4::from_translation(vec3(c * gap, (rows - 1 - row) as f32 * deep, 0.0)) * Mat4::from_rotation_z(num("TURN", 32.0).to_radians()) * Mat4::from_scale(Vec3::splat(big));
        scene.skinned.push(SkinnedObject { object: Object { mesh, transform: place, material: Material { color: [1.0; 4], texture: Some(skin), emissive: if glow.is_some() { [0.9; 3] } else { [0.0; 3] }, emissive_map: glow, kind: MaterialKind::Toon, roughness: 0.8, double_sided: true, shade: Some([0.62, 0.58, 0.74]), ..Default::default() } }, bones });
    }
    let floor = r.add_mesh(&shapes::cube()).unwrap();
    scene.objects.push(Object { mesh: floor, transform: Mat4::from_scale_rotation_translation(vec3(90.0, 90.0, 0.1), Default::default(), vec3(0.0, 0.0, -0.05)), material: Material { color: [0.36, 0.42, 0.34, 1.0], kind: MaterialKind::Toon, roughness: 0.9, ink: false, shade: Some([0.7, 0.66, 0.8]), ..Default::default() } });
    let (wide, far) = (cols as f32 * gap, (rows as f32 - 1.0) * deep);
    let fov: f32 = 22.0;
    let up = if rows > 1 { 0.62f32 } else { 0.20 };
    let need = (wide / 2.0 * h as f32 / w as f32).max(0.60 + far * 0.5 * up.sin()) * 1.02;
    let dist = need / (fov.to_radians() / 2.0).tan() + far * 0.5 * up.cos();
    let look = vec3(0.0, far / 2.0, 0.42);
    scene.camera = Camera { eye: look + vec3(0.0, -up.cos(), up.sin()) * dist, target: look, fov, ..Default::default() };
    scene.sun = Some(Sun { direction: vec3(0.45, 0.75, -0.72).normalize(), color: [1.0, 0.95, 0.88], intensity: 1.45 });
    scene.sky = Some(Sky { zenith: [0.30, 0.42, 0.62], horizon: [0.62, 0.70, 0.78], ground: [0.30, 0.32, 0.28], physical: false, stars: 0.0, clouds: 0.0, moon: 0.0 });
    scene.ambient = [0.28, 0.28, 0.34];
    for _ in 0..4 {
        let _ = r.render(&scene);
    }
    let img = r.render(&scene).expect("a picture");
    // (cut to where they stand)
    let back = [img[0], img[1], img[2]];
    let far_off = |x: u32, y: u32| { let o = ((y * w + x) * 4) as usize; (0..3).map(|c| (img[o + c] as i32 - back[c] as i32).abs()).max().unwrap_or(0) > 24 };
    let (mut lo, mut hi) = ((w, h), (0, 0));
    for y in 0..h { for x in 0..w { if far_off(x, y) { lo = (lo.0.min(x), lo.1.min(y)); hi = (hi.0.max(x), hi.1.max(y)); } } }
    if std::env::var("CUT").is_ok() && hi.0 > lo.0 {
        let (lo, hi) = ((lo.0.saturating_sub(12), lo.1.saturating_sub(12)), ((hi.0 + 12).min(w - 1), (hi.1 + 12).min(h - 1)));
        let all = image::RgbaImage::from_raw(w, h, img).unwrap();
        image::imageops::crop_imm(&all, lo.0, lo.1, hi.0 - lo.0, hi.1 - lo.1).to_image().save(&a[2]).expect("saving");
        return;
    }
    image::save_buffer(&a[2], &img, w, h, image::ColorType::Rgba8).expect("saving");
}
