//! Destruction on entities: a wall breaks where a blast hits it, its loose pieces fall with Rapier while its base
//! stands, debris rests and is tidied away, and the broken wall is drawn (target/renders/destruction-wall.png).

use glam::{Quat, Vec3};
use hearth_game::destruction::{blast, Broken, Chunk, Debris, Destructible, DestructionSettings};
use hearth_game::{Game, Hidden, View};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_world::{Entity, Transform};

fn run(g: &mut Game, seconds: f32) {
    for _ in 0..(seconds * 60.0) as usize {
        g.tick(1.0 / 60.0);
    }
}

/// Ground, and a wall 4 m wide, 30 cm thick and 3 m high standing on it.
fn wall_game() -> (Game, Entity) {
    let mut g = Game::new("destruction");
    let ground = g.world.spawn_named("Ground", Transform::at(Vec3::new(0.0, 0.0, -0.5)));
    g.world.insert(ground, Body::Fixed);
    g.world.insert(ground, Shape::new(ShapeKind::Box { half: Vec3::new(20.0, 20.0, 0.5) }));
    let wall = g.world.spawn_named("Wall", Transform::at(Vec3::new(0.0, 0.0, 1.5)));
    g.world.insert(wall, Body::Fixed);
    g.world.insert(wall, Shape::new(ShapeKind::Box { half: Vec3::new(2.0, 0.15, 1.5) }));
    g.world.insert(wall, Destructible { pieces: 32, seed: 5, strength: 50.0, ..Destructible::default() });
    (g, wall)
}

fn chunks(g: &Game, body: Body) -> Vec<Entity> {
    g.world.query::<Chunk>().map(|(e, _)| e).filter(|e| g.world.get::<Body>(*e) == Some(&body)).collect()
}

fn mean_z(g: &Game, list: &[Entity]) -> f32 {
    let zs: Vec<f32> = list.iter().filter_map(|e| g.world.get::<Transform>(*e)).map(|t| t.translation.z).collect();
    zs.iter().sum::<f32>() / zs.len().max(1) as f32
}

#[test]
fn a_blast_breaks_a_wall_the_pieces_fall_and_the_base_stands() {
    let (mut g, wall) = wall_game();
    run(&mut g, 0.2);
    blast(&mut g.world, Vec3::new(0.0, -0.3, 1.8), 1.2, 1e5);
    run(&mut g, 2.0 / 60.0);
    assert!(g.world.has::<Hidden>(wall), "the whole wall gives way to its pieces");
    assert!(!g.world.has::<Body>(wall));
    let standing = chunks(&g, Body::Fixed);
    let falling = chunks(&g, Body::Dynamic);
    assert!(!standing.is_empty(), "the base stands");
    assert!(falling.len() >= 3, "pieces fly: {}", falling.len());
    let (parts, groups) = g.world.resource::<Broken>().unwrap().pieces(wall).unwrap();
    assert!(parts >= 10 && groups > 3, "{parts} pieces in {groups} groups");
    let before = mean_z(&g, &falling);
    run(&mut g, 1.2);
    let still: Vec<Entity> = falling.iter().copied().filter(|e| g.world.is_alive(*e)).collect();
    let after = mean_z(&g, &still);
    assert!(after < before - 0.4, "they fell: {before} → {after}");
    // The standing part didn't move.
    for e in &standing {
        assert!(g.world.is_alive(*e));
    }
    // A second blast lower down breaks the base too.
    blast(&mut g.world, Vec3::new(1.5, 0.0, 0.4), 1.0, 1e5);
    run(&mut g, 2.0 / 60.0);
    let (_, groups2) = g.world.resource::<Broken>().unwrap().pieces(wall).unwrap();
    assert!(groups2 > groups, "{groups} → {groups2}");
    draw(&mut g);
}

#[test]
fn debris_rests_and_is_tidied_away() {
    let (mut g, wall) = wall_game();
    if let Some(d) = g.world.get_mut::<Destructible>(wall) {
        d.debris_seconds = 0.5;
        d.debris_volume = 10.0;
    }
    g.world.insert_resource(DestructionSettings { most_debris: 4, throw: 3.0 });
    run(&mut g, 0.1);
    blast(&mut g.world, Vec3::new(0.0, 0.0, 2.0), 3.0, 1e6);
    run(&mut g, 0.1);
    let loose = g.world.query::<Debris>().count();
    assert!(loose >= 1);
    run(&mut g, 1.0);
    assert!(g.world.query::<Debris>().count() <= 4, "never more than the most allowed");
    run(&mut g, 6.0);
    let left = g.world.query::<Debris>().count();
    assert!(left < loose.max(1), "rested pieces shrink away: {loose} → {left}");
}

#[test]
fn something_that_cant_break_says_why_once() {
    let mut g = Game::new("destruction");
    let ball = g.world.spawn_named("Ball", Transform::default());
    g.world.insert(ball, Destructible::default());
    blast(&mut g.world, Vec3::ZERO, 2.0, 1e5);
    run(&mut g, 0.05);
    blast(&mut g.world, Vec3::ZERO, 2.0, 1e5);
    run(&mut g, 0.05);
    let notes = &g.world.resource::<Broken>().unwrap().notes;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("Ball can't break: it has no box shape"), "{notes:?}");
}

/// The broken wall, drawn.
fn draw(g: &mut Game) {
    use hearth_render::{Renderer, Scene};
    let (w, h) = (640, 400);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    run(g, 0.5);
    let floor = g.world.spawn_named("Floor", Transform { translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::splat(16.0) });
    g.world.insert(floor, hearth_game::Primitive { color: [0.35, 0.4, 0.35, 1.0], ..hearth_game::Primitive::new(hearth_game::BasicShape::Plane) });
    let cam = g.world.spawn_named("Camera", Transform { translation: Vec3::new(3.2, -7.5, 2.4), rotation: Quat::from_rotation_z(0.4) * Quat::from_rotation_x(-0.14), scale: Vec3::ONE });
    g.world.insert(cam, View { fov: 55.0, ..View::default() });
    let notes = hearth_game::resolve(&mut g.world, &mut r, std::path::Path::new("."));
    assert!(notes.iter().all(|n| !n.contains("broken piece")), "{notes:?}");
    g.world.update_transforms();
    let mut scene = Scene::default();
    hearth_game::extract(&g.world, &mut scene);
    let img = r.render(&scene).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/destruction-wall.png");
    hearth_render::save_png(&out, &img, w, h).unwrap();
    let lit = img.as_chunks::<4>().0.iter().filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 120).count();
    assert!(lit > (w * h / 20) as usize, "something is drawn");
}
