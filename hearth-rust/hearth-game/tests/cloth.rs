use glam::Vec3;
use hearth_game::cloth::{Cloth, ClothState, Pin};
use hearth_game::Game;
use hearth_physics::{Body, ForceKind, ForceRegion, Shape, ShapeKind};
use hearth_world::Transform;

fn run(g: &mut Game, seconds: f32) {
    for _ in 0..(seconds * 60.0) as usize {
        g.tick(1.0 / 60.0);
    }
}

fn points(g: &Game, e: hearth_world::Entity) -> Vec<Vec3> {
    g.world.get::<ClothState>(e).unwrap().points.clone()
}

#[test]
fn a_curtain_hangs_blows_in_the_wind_and_drapes_over_things() {
    let mut g = Game::new("cloth");
    // A curtain 2 m wide and 2 m long, hung from 3 m up, edge on to us.
    let c = g.world.spawn_named("Curtain", Transform::at(Vec3::new(0.0, 0.0, 3.0)));
    let cloth = Cloth { columns: 12, rows: 12, ..Cloth::default() };
    g.world.insert(c, cloth.clone());
    run(&mut g, 2.0);
    let p = points(&g, c);
    let (top, bottom) = (&p[..12], &p[132..]);
    assert!(top.iter().all(|q| (q.z - 3.0).abs() < 1e-3), "the top edge stays pinned");
    let low = bottom.iter().map(|q| q.z).sum::<f32>() / 12.0;
    assert!((low - 1.0).abs() < 0.1, "it hangs its length: the bottom at {low} m");
    assert!(bottom.iter().all(|q| q.y.abs() < 0.05), "still air: it hangs straight");
    // A wind region blowing along +y: the bottom swings out.
    let fan = g.world.spawn_named("Fan", Transform::at(Vec3::new(0.0, 0.0, 2.0)));
    g.world.insert(fan, Body::Fixed);
    g.world.insert(fan, Shape { sensor: true, ..Shape::new(ShapeKind::Box { half: Vec3::new(3.0, 3.0, 3.0) }) });
    g.world.insert(fan, ForceRegion { kind: ForceKind::Wind { direction: Vec3::Y }, strength: 15.0 });
    run(&mut g, 2.0);
    let p = points(&g, c);
    let out = p[132..].iter().map(|q| q.y).sum::<f32>() / 12.0;
    assert!(out > 0.3, "blown out: the bottom is {out} m along");
    // Links keep their length (no stretching like rubber).
    let step = 2.0 / 11.0;
    let longest = p.windows(2).enumerate().filter(|(k, _)| !(k + 1).is_multiple_of(12)).map(|(_, w)| w[0].distance(w[1])).fold(0.0f32, f32::max);
    assert!(longest < step * 1.15, "stretched at most 15%: {longest} against {step}");
    g.world.despawn(fan);

    // A sheet dropped onto a ball drapes over it, never through it.
    let mut g = Game::new("drape");
    let ball = g.world.spawn_named("Ball", Transform::at(Vec3::new(0.0, -1.0, 0.0)));
    g.world.insert(ball, Body::Fixed);
    g.world.insert(ball, Shape::new(ShapeKind::Ball { radius: 0.6 }));
    // Lying flat a metre up (the cloth's "down" turned to point along +y), centred over the ball.
    let flat = Transform { translation: Vec3::new(0.0, -2.0, 1.0), rotation: glam::Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), ..Transform::default() };
    let sheet = g.world.spawn_named("Sheet", flat);
    g.world.insert(sheet, Cloth { pin: Pin::None, columns: 10, rows: 10, ..Cloth::default() });
    run(&mut g, 1.5);
    let p = points(&g, sheet);
    assert!(p.iter().all(|q| q.distance(Vec3::new(0.0, -1.0, 0.0)) > 0.6), "nothing inside the ball");
    assert!(p.iter().any(|q| q.z > 0.5) && p.iter().any(|q| q.z < -0.2), "it's caught on the ball and hangs over it");
}

#[test]
fn cloth_is_drawn_and_its_mesh_follows_it() {
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let mut g = Game::new("cloth draw");
    let c = g.world.spawn_named("Flag", Transform::at(Vec3::new(0.0, 0.0, 2.0)));
    g.world.insert(c, Cloth { pin: Pin::LeftEdge, columns: 8, rows: 6, ..Cloth::default() });
    g.tick(1.0 / 60.0);
    assert!(hearth_game::cloth::upload(&mut g.world, &mut r).is_empty());
    let mesh = g.world.get::<hearth_game::Model>(c).expect("a model for the cloth").mesh;
    g.tick(1.0 / 60.0);
    assert!(hearth_game::cloth::upload(&mut g.world, &mut r).is_empty());
    assert_eq!(g.world.get::<hearth_game::Model>(c).unwrap().mesh, mesh, "the same mesh, moved, not a new one each frame");
}
