//! Animated crowds on the card: baked clips played per copy, and far impostor cards (crowd.rs).

use glam::{Mat4, Quat, Vec3};
use hearth_render::crowd::{crowd_place, impostor_place, BakedFrames};
use hearth_render::{save_png, shapes, Camera, CrowdDraw, Instanced, Material, MeshData, Renderer, Scene, Sun};

fn renders() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders")
}

fn pixel(img: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [img[i], img[i + 1], img[i + 2], img[i + 3]]
}

/// A post two high, in eight blocks: the lower four on bone 0, the upper four on bone 1 (its joint 1 up).
fn post() -> MeshData {
    let mut m = MeshData::default();
    for seg in 0..8 {
        let cube = shapes::cube();
        let base = m.vertices.len() as u32;
        let z = seg as f32 * 0.25 + 0.125;
        for v in cube.vertices {
            let mut v = v;
            v.pos = [v.pos[0] * 0.3, v.pos[1] * 0.3, v.pos[2] * 0.25 + z];
            m.vertices.push(v);
            m.joints.push([if z < 1.0 { 0 } else { 1 }, 0, 0, 0]);
            m.weights.push([1.0, 0.0, 0.0, 0.0]);
        }
        m.indices.extend(cube.indices.iter().map(|i| i + base));
    }
    m
}

/// The post's clips: "Bow" (the top half tips over to +x and back, once a second) and "Stand" (still).
fn baked() -> BakedFrames {
    let mut b = BakedFrames::new(2);
    let joint = Vec3::new(0.0, 0.0, 1.0);
    let bow: Vec<Vec<Mat4>> = (0..30)
        .map(|f| {
            let a = (f as f32 / 30.0 * std::f32::consts::TAU).sin().abs() * std::f32::consts::FRAC_PI_2;
            vec![Mat4::IDENTITY, Mat4::from_translation(joint) * Mat4::from_rotation_y(a) * Mat4::from_translation(-joint)]
        })
        .collect();
    b.push_clip("Bow", bow).unwrap();
    b.push_clip("Stand", vec![vec![Mat4::IDENTITY, Mat4::IDENTITY]]).unwrap();
    b
}

fn scene(eye: Vec3, target: Vec3) -> Scene {
    let mut s = Scene { camera: Camera { eye, target, up: Vec3::Z, ..Camera::default() }, ambient: [0.45; 3], shadows: false, clear: [0.0, 0.0, 0.01, 1.0], ..Scene::default() };
    s.sun = Some(Sun { direction: Vec3::new(0.3, 0.6, -1.0).normalize(), color: [1.0; 3], intensity: 1.6 });
    s.post = hearth_render::Post { bloom: 0.0, ao: 0.0, reflections: 0.0, bounce: 0.0, ..hearth_render::Post::default() };
    s
}

fn on_screen(s: &Scene, p: Vec3, w: u32, h: u32) -> (u32, u32) {
    let c = s.camera.view_proj(w as f32 / h as f32) * p.extend(1.0);
    let (x, y) = (c.x / c.w, c.y / c.w);
    ((((x + 1.0) * 0.5) * w as f32) as u32, (((1.0 - y) * 0.5) * h as f32) as u32)
}

#[test]
fn crowd_copies_play_their_baked_clips_on_the_card() {
    let (w, h) = (160, 120);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let mesh = r.add_mesh(&post()).unwrap();
    let frames = baked();
    let anim = r.add_baked_animation(&frames).unwrap();
    let bow = frames.clip("Bow").unwrap().clone();
    let orange = Material { color: [0.9, 0.45, 0.15, 1.0], roughness: 0.7, ..Material::default() };
    // One copy, held (speed 0) at the start of its bow: standing straight.
    let set = r.add_instances(&[crowd_place(Mat4::IDENTITY, &bow, 0.0, 0.0)]).unwrap();
    let mut s = scene(Vec3::new(0.0, -6.0, 1.0), Vec3::new(0.0, 0.0, 1.0));
    s.instanced = vec![Instanced { mesh, material: orange, set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Baked(anim)) }];
    let up = r.render(&s).unwrap();
    // Held a quarter of a second in: fully bowed, the top half lying over to +x at the joint's height.
    r.update_instances(set, &[crowd_place(Mat4::IDENTITY, &bow, 0.0, 0.25)]).unwrap();
    let bowed = r.render(&s).unwrap();
    save_png(&renders().join("crowd-post-standing.png"), &up, w, h).unwrap();
    save_png(&renders().join("crowd-post-bowed.png"), &bowed, w, h).unwrap();
    let top = on_screen(&s, Vec3::new(0.0, 0.0, 1.85), w, h);
    let side = on_screen(&s, Vec3::new(0.85, 0.0, 1.0), w, h);
    let lit = |p: [u8; 4]| p[0] as u32 > 60;
    assert!(lit(pixel(&up, w, top.0, top.1)) && !lit(pixel(&up, w, side.0, side.1)), "standing: the top is up, nothing to the side");
    assert!(!lit(pixel(&bowed, w, top.0, top.1)) && lit(pixel(&bowed, w, side.0, side.1)), "bowed: the top lies over to the side");
    // Playing (speed 1): the card moves it with the scene's time, no new places sent.
    r.update_instances(set, &[crowd_place(Mat4::IDENTITY, &bow, 1.0, 0.0)]).unwrap();
    s.time = 0.0;
    let at0 = r.render(&s).unwrap();
    s.time = 0.25;
    let at25 = r.render(&s).unwrap();
    assert!(!lit(pixel(&at0, w, side.0, side.1)), "at time 0 it stands");
    assert!(lit(pixel(&at25, w, side.0, side.1)), "a quarter second later it has bowed");
    // A baked skeleton too big for the card is said.
    assert!(r.add_baked_animation(&BakedFrames::new(5000)).is_err());
}

#[test]
fn a_crowd_of_copies_each_in_its_own_time_and_far_impostor_cards() {
    let (w, h) = (320, 200);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let mesh = r.add_mesh(&post()).unwrap();
    let frames = baked();
    let anim = r.add_baked_animation(&frames).unwrap();
    let bow = frames.clip("Bow").unwrap().clone();
    let stand = frames.clip("Stand").unwrap().clone();
    // 24 x 12 copies, each starting its bow at its own moment (a few just standing), turned their own way.
    let places: Vec<Mat4> = (0..24)
        .flat_map(|i| (0..12).map(move |j| (i, j)))
        .map(|(i, j)| {
            let at = Mat4::from_rotation_translation(Quat::from_rotation_z((i * 3 + j * 5) as f32 * 0.4), Vec3::new(i as f32 * 1.2 - 14.0, j as f32 * 1.2, 0.0));
            if (i + j) % 7 == 0 {
                crowd_place(at, &stand, 1.0, 0.0)
            } else {
                crowd_place(at, &bow, 0.6 + (i % 5) as f32 * 0.2, (i * 13 + j * 7) as f32 * 0.037)
            }
        })
        .collect();
    let set = r.add_instances(&places).unwrap();
    let material = Material { color: [0.85, 0.5, 0.2, 1.0], roughness: 0.7, ..Material::default() };
    // Impostor cards beyond: a two-cell atlas (left cell red, right cell blue); each card shows the cell it's told.
    let atlas: Vec<u8> = (0..64 * 32).flat_map(|k| if k % 64 < 32 { [220, 40, 40, 255] } else { [40, 80, 220, 255] }).collect();
    let tex = r.add_texture(&atlas, 64, 32).unwrap();
    let card = r.add_mesh(&quad()).unwrap();
    let cards: Vec<Mat4> = (0..20).map(|i| impostor_place(Mat4::from_translation(Vec3::new(i as f32 * 1.4 - 14.0, 18.0, 0.0)), (i % 2) as u32, 2, 1)).collect();
    let card_set = r.add_instances(&cards).unwrap();
    let card_material = Material { texture: Some(tex), roughness: 1.0, ..Material::default() };
    let mut s = scene(Vec3::new(0.0, -10.0, 6.0), Vec3::new(0.0, 8.0, 0.5));
    s.instanced = vec![
        Instanced { mesh, material, set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Baked(anim)) },
        Instanced { mesh: card, material: card_material, set: card_set, max_distance: 0.0, min_distance: 0.0, crowd: Some(CrowdDraw::Impostor) },
    ];
    s.time = 0.4;
    let img = r.render(&s).unwrap();
    save_png(&renders().join("crowd-baked.png"), &img, w, h).unwrap();
    s.time = 0.65;
    let later = r.render(&s).unwrap();
    let changed = img.chunks(4).zip(later.chunks(4)).filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 20)).count();
    assert!(changed > 400, "the crowd moves with time: {changed} pixels changed");
    // Both cells of the atlas show on the far cards.
    let red = (0..w * h).filter(|k| { let p = &img[*k as usize * 4..]; p[0] > 120 && p[2] < 90 }).count();
    let blue = (0..w * h).filter(|k| { let p = &img[*k as usize * 4..]; p[2] > 120 && p[0] < 90 }).count();
    assert!(red > 20 && blue > 20, "impostor cards show their own cells: red {red}, blue {blue}");
}

/// A card one wide and two high standing on the ground, facing -y (the camera), its picture the right way up.
fn quad() -> MeshData {
    use hearth_render::Vertex;
    let n = [0.0, -1.0, 0.0];
    MeshData {
        vertices: vec![
            Vertex { pos: [-0.5, 0.0, 0.0], normal: n, uv: [0.0, 1.0] },
            Vertex { pos: [0.5, 0.0, 0.0], normal: n, uv: [1.0, 1.0] },
            Vertex { pos: [0.5, 0.0, 2.0], normal: n, uv: [1.0, 0.0] },
            Vertex { pos: [-0.5, 0.0, 2.0], normal: n, uv: [0.0, 0.0] },
        ],
        indices: vec![0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2],
        ..MeshData::default()
    }
}
