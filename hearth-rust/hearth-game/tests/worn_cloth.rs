//! Cloth worn on characters: a cape and a skirt on an anime character, swinging as it walks and turns, never
//! inside its body (`hearth_game::worn_cloth`).

use glam::{Mat4, Quat, Vec3};
use hearth_game::worn_cloth::{depth_inside, humanoid_node, ClothQuality, Garment, WornCloth, WornState};
use hearth_game::{extract, spawn_model, Game, ModelNodes};
use hearth_render::{Renderer, Scene};
use hearth_world::{Entity, Transform};

struct Girl {
    g: Game,
    root: Entity,
    file: hearth_assets::ModelFile,
    r: Option<Renderer>,
}

fn girl(w: u32, h: u32) -> Option<Girl> {
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return None;
        }
    };
    let ch = hearth_charmaker::make(&hearth_charmaker::Settings::default());
    let file = hearth_assets::from_bytes(&hearth_charmaker::vrm::save(&ch, "cloth test")).unwrap();
    let mut g = Game::new("worn cloth");
    let (root, _) = spawn_model(&mut g.world, &mut r, &file, "Girl", Transform::default()).unwrap();
    Some(Girl { g, root, file, r: Some(r) })
}

fn bone(g: &Game, root: Entity, node: usize) -> Entity {
    g.world.get::<ModelNodes>(root).unwrap().nodes[node].expect("the bone has an entity")
}

/// Swings the legs (a walk's stride) and sets the character's place for time `t`.
fn pose(gl: &mut Girl, t: f32, at: Transform) {
    for (name, side) in [("leftUpperLeg", 1.0f32), ("rightUpperLeg", -1.0)] {
        let n = humanoid_node(&gl.file, name).unwrap();
        let rest = gl.file.nodes[n].rotation;
        let e = bone(&gl.g, gl.root, n);
        gl.g.world.get_mut::<Transform>(e).unwrap().rotation = rest * Quat::from_rotation_x(side * 0.6 * (t * std::f32::consts::TAU).sin());
    }
    *gl.g.world.get_mut::<Transform>(gl.root).unwrap() = at;
}

fn capsules(gl: &Girl, c: &WornCloth) -> Vec<(Vec3, Vec3, f32)> {
    let p = |n: usize| gl.g.world.get::<hearth_world::GlobalTransform>(bone(&gl.g, gl.root, n)).unwrap().0.w_axis.truncate();
    c.colliders.iter().map(|k| (p(k.from), p(k.to), k.radius)).collect()
}

#[test]
fn a_skirt_and_a_cape_swing_with_the_body_and_never_go_inside_it() {
    let Some(mut gl) = girl(64, 64) else { return };
    let skirt = WornCloth { quality: ClothQuality::Low, ..WornCloth::for_humanoid(&gl.file, Garment::Skirt).unwrap() };
    let cape = WornCloth::for_humanoid(&gl.file, Garment::Cape).unwrap();
    assert!(skirt.colliders.len() >= 8, "legs, arms and body: {}", skirt.colliders.len());
    gl.g.world.insert(gl.root, skirt.clone());
    // Two seconds walking on the spot (legs swinging), then a turn and a run forward.
    let mut worst: f32 = 0.0;
    for k in 0..240 {
        let t = k as f32 / 60.0;
        let at = if k < 120 { Transform::default() } else { Transform { translation: Vec3::new(0.0, -(t - 2.0) * 3.0, 0.0), rotation: Quat::from_rotation_z((t - 2.0).min(0.5) * 2.0), ..Transform::default() } };
        pose(&mut gl, t, at);
        gl.g.tick(1.0 / 60.0);
        let s = gl.g.world.get::<WornState>(gl.root).expect("the skirt is made");
        let caps = capsules(&gl, &skirt);
        // The hem is free to swing; everything stays out of the legs (a hair's breadth of slack for the step).
        for p in &s.points[s.cols..] {
            worst = worst.max(depth_inside(*p, &caps));
        }
    }
    assert!(worst < 0.02, "the skirt stays out of the legs: {worst} m inside at worst");
    let s = gl.g.world.get::<WornState>(gl.root).unwrap();
    let hips = humanoid_node(&gl.file, "hips").unwrap();
    let hip_at = gl.g.world.get::<hearth_world::GlobalTransform>(bone(&gl.g, gl.root, hips)).unwrap().0;
    let top_ok = s.points[..s.cols].iter().all(|p| (p.z - hip_at.w_axis.z).abs() < 0.05);
    assert!(top_ok, "its waist stays on the hips");
    assert!(s.points[s.cols * (s.rows - 1)..].iter().all(|p| p.z < hip_at.w_axis.z - 0.15), "the hem hangs below the hips");

    // The cape: on a second character, behind the back; running forward it streams back further.
    let Some(mut other) = girl(64, 64) else { return };
    other.g.world.insert(other.root, cape.clone());
    for k in 0..90 {
        pose(&mut other, k as f32 / 60.0, Transform::default());
        other.g.tick(1.0 / 60.0);
    }
    let chest = cape.anchors[2];
    let chest_at = |gl: &Girl| gl.g.world.get::<hearth_world::GlobalTransform>(bone(&gl.g, gl.root, chest)).unwrap().0.w_axis.truncate();
    let behind = |gl: &Girl| {
        let s = gl.g.world.get::<WornState>(gl.root).unwrap();
        let c = chest_at(gl);
        // The character faces -y: behind is +y.
        s.points.iter().map(|p| p.y - c.y).sum::<f32>() / s.points.len() as f32
    };
    let standing = behind(&other);
    assert!(standing > 0.03, "the cape hangs behind: {standing}");
    let caps = capsules(&other, &cape);
    let s = other.g.world.get::<WornState>(other.root).unwrap();
    assert!(s.points[s.cols..].iter().all(|p| depth_inside(*p, &caps) < 0.02), "and, below its pinned top, outside the body");
    for k in 0..30 {
        let t = 1.5 + k as f32 / 60.0;
        pose(&mut other, t, Transform::at(Vec3::new(0.0, -(k as f32) / 60.0 * 5.0, 0.0)));
        other.g.tick(1.0 / 60.0);
    }
    let running = behind(&other);
    assert!(running > standing + 0.05, "running forward it streams back: {running} vs {standing}");

    // Off: stiff on its bones, nothing simulated.
    let mut stiff = WornState::new(&WornCloth { quality: ClothQuality::Off, ..skirt.clone() }, &|_| Some(Mat4::IDENTITY)).unwrap();
    let before = stiff.points.clone();
    stiff.step(&WornCloth { quality: ClothQuality::Off, ..skirt }, &|_| Some(Mat4::from_translation(Vec3::X)), 1.0 / 60.0);
    assert!(stiff.points.iter().zip(&before).all(|(a, b)| (*a - *b - Vec3::X).length() < 1e-4), "it just follows its bones");
}

#[test]
fn a_caped_girl_in_a_skirt_and_one_in_a_coat_are_drawn() {
    let (w, h) = (360, 300);
    let Some(mut gl) = girl(w, h) else { return };
    let mut skirt = WornCloth::for_humanoid(&gl.file, Garment::Skirt).unwrap();
    skirt.color = [0.12, 0.16, 0.45, 1.0];
    skirt.quality = ClothQuality::High;
    gl.g.world.insert(gl.root, skirt);
    let mut r = gl.r.take().unwrap();
    // The cape on a second copy of her beside, the coat on a third.
    let (caped, _) = spawn_model(&mut gl.g.world, &mut r, &gl.file, "Caped", Transform::at(Vec3::new(-0.9, 0.0, 0.0))).unwrap();
    gl.g.world.insert(caped, WornCloth { quality: ClothQuality::High, ..WornCloth::for_humanoid(&gl.file, Garment::Cape).unwrap() });
    let (coated, _) = spawn_model(&mut gl.g.world, &mut r, &gl.file, "Coated", Transform::at(Vec3::new(0.9, 0.0, 0.0))).unwrap();
    gl.g.world.insert(coated, WornCloth { quality: ClothQuality::High, color: [0.3, 0.22, 0.14, 1.0], ..WornCloth::for_humanoid(&gl.file, Garment::Coat).unwrap() });
    for k in 0..90 {
        pose(&mut gl, k as f32 / 60.0, Transform::default());
        gl.g.tick(1.0 / 60.0);
    }
    assert!(hearth_game::worn_cloth::upload(&mut gl.g.world, &mut r).is_empty());
    let mut scene = Scene::default();
    extract(&gl.g.world, &mut scene);
    scene.camera = hearth_render::Camera { eye: Vec3::new(2.2, -3.2, 1.4), target: Vec3::new(0.0, 0.0, 0.85), up: Vec3::Z, fov: 45.0, near: 0.05, far: 50.0 };
    scene.sun = Some(hearth_render::Sun { direction: Vec3::new(-0.3, 0.6, -1.0).normalize(), color: [1.0, 0.97, 0.92], intensity: 2.4 });
    scene.ambient = [0.35, 0.37, 0.42];
    scene.clear = [0.5, 0.62, 0.8, 1.0];
    let with = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    hearth_render::save_png(&dir.join("worn-cloth.png"), &with, w, h).unwrap();
    // Three garments drawn.
    let holders = gl.g.world.query::<WornState>().filter_map(|(_, s)| s.holder).count();
    assert_eq!(holders, 3);
    // Taken away with their characters.
    gl.g.world.despawn(caped);
    hearth_game::worn_cloth::upload(&mut gl.g.world, &mut r);
    let left = gl.g.world.query::<hearth_world::Name>().filter(|(_, n)| n.0 == "Worn cloth").count();
    assert_eq!(left, 2, "the cape went with its wearer");
}
