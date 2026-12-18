use glam::{Quat, Vec2, Vec3};
use hearth_game::terrain_cuts::{self, CutEdit};
use hearth_game::{extract, Environment, Game, SunLight, Terrain, View};
use hearth_physics::{Body, Physics, Shape, ShapeKind};
use hearth_render::{Renderer, Scene};
use hearth_world::{Transform, World};

/// A flat plain with one round hill about 20 m high in the middle (painted heights).
fn hill() -> Terrain {
    let mut t = Terrain { size: 256.0, spacing: 1.0, height: 0.0, ..Terrain::default() };
    t.paint(0.0, 0.0, 34.0, 21.0);
    t
}

#[test]
fn a_rail_tunnel_runs_through_a_hill_open_from_portal_to_portal_and_solid_round_it() {
    let mut t = hill();
    let top = t.ground_raw(None, 0.0, 0.0);
    assert!(top > 18.0, "the hill is {top} m high");
    // A rail tunnel at ground level straight through, its approaches cut into the plain at each end.
    terrain_cuts::rail_tunnel(&mut t, None, Vec2::new(-60.0, 0.0), Vec2::new(60.0, 0.0), 0.0);
    assert_eq!(t.cuts.len(), 1);
    let b = t.cut_box.expect("a box for the voxels");
    assert!(b[0] < -64.0 && b[3] > 64.0 && b[5] > top, "the box holds the tunnel and the hill: {b:?}");
    // Inside the box the height grid drops under it; outside it's the plain.
    assert!(t.ground_at(None, 0.0, 0.0) < b[2], "the height grid is under the voxels there");
    assert!((t.ground_at(None, 0.0, 90.0) - t.ground_raw(None, 0.0, 90.0)).abs() < 1e-6);
    let (positions, indices) = t.cut_mesh(None);
    assert!(indices.len() > 3000 && indices.len() % 3 == 0, "{} indices", indices.len());

    // Solid as the game makes it: the height grid and the voxels' mesh.
    let mut w = World::new();
    let ground = w.spawn_named("Ground", Transform::default());
    w.insert(ground, Body::Fixed);
    w.insert(ground, Shape::new(t.heights()));
    let cut = w.spawn_named("Cut", Transform::default());
    w.insert(cut, Body::Fixed);
    w.insert(cut, Shape::new(ShapeKind::Mesh { vertices: positions, triangles: indices.chunks_exact(3).map(|x| [x[0], x[1], x[2]]).collect() }));
    let mut p = Physics::new();
    let _ = p.sync(&w);
    p.step(&mut w, 1.0 / 60.0);
    let all = hearth_physics::layers::ALL;
    // From above, the hilltop is where it was.
    let roof = p.ray_hit(Vec3::new(0.0, 0.0, 60.0), Vec3::NEG_Z, 100.0, &[], all).expect("the hill");
    assert!((roof.point.z - top).abs() < 1.2, "the hilltop at {} (was {top})", roof.point.z);
    assert!(roof.point.z > 10.0);
    // Inside: a flat floor at the rails and a roof over the bore.
    let floor = p.ray_hit(Vec3::new(5.0, 0.0, 3.0), Vec3::NEG_Z, 20.0, &[], all).expect("the tunnel floor");
    assert!(floor.point.z.abs() < 0.6 && floor.normal.z.abs() > 0.9, "the floor at {} facing {}", floor.point.z, floor.normal);
    let up = p.ray_hit(Vec3::new(5.0, 0.0, 2.0), Vec3::Z, 30.0, &[], all).expect("the tunnel's roof");
    assert!((up.point.z - 6.0).abs() < 0.8, "the roof at {} (the bore's top is 6 m up)", up.point.z);
    let side = p.ray_hit(Vec3::new(5.0, 0.0, 1.5), Vec3::Y, 30.0, &[], all).expect("the tunnel's wall");
    assert!((side.point.y - 4.5).abs() < 0.8, "the wall at {}", side.point.y);
    // A train's height above the rails, end to end: nothing in the way.
    for y in [-1.5f32, 0.0, 1.5] {
        let through = p.ray_hit(Vec3::new(-75.0, y, 2.5), Vec3::X, 150.0, &[], all);
        assert!(through.is_none(), "the bore is open at y {y}: hit at {:?}", through.map(|h| h.point));
    }
    // Beside the tunnel the hill is still solid.
    assert!(p.ray_hit(Vec3::new(-75.0, 12.0, 2.5), Vec3::X, 150.0, &[], all).is_some());

    // Caves and overhangs: a ball dug out of the hillside, rock added over a cliff.
    t.cut(CutEdit::Dig { at: [0.0, 20.0, 12.0], radius: 5.0 }, None);
    t.cut(CutEdit::Fill { at: [40.0, -40.0, 3.0], radius: 3.0 }, None);
    assert!(t.cut_field_at(None, Vec3::new(0.0, 20.0, 12.0)) > 4.0, "the cave is air");
    assert!(t.cut_field_at(None, Vec3::new(40.0, -40.0, 3.0)) < -2.0, "the new rock is solid");
    t.clear_cuts();
    assert!(t.cut_box.is_none() && (t.ground_at(None, 0.0, 0.0) - top).abs() < 1e-5, "filled in again");
}

#[test]
fn a_tunnel_is_drawn_into_the_hillside() {
    let (w, h) = (320u32, 200u32);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let shot = |t: Terrain, r: &mut Renderer| {
        let mut g = Game::new("tunnel");
        let e = g.world.spawn_named("Terrain", Transform::default());
        g.world.insert(e, t);
        let cam = g.world.spawn_named("Camera", Transform { translation: Vec3::new(-95.0, -20.0, 9.0), rotation: Quat::from_rotation_z(-1.36) * Quat::from_rotation_x(-0.05), ..Transform::default() });
        g.world.insert(cam, View { fov: 50.0, near: 0.1, far: 800.0 });
        let sun = g.world.spawn_named("Sun", Transform { rotation: Quat::from_rotation_x(0.7) * Quat::from_rotation_z(0.5), ..Transform::default() });
        g.world.insert(sun, SunLight::default());
        if let Some(env) = g.world.resource_mut::<Environment>() {
            env.ambient = [0.3, 0.3, 0.32];
        }
        let notes = hearth_game::resolve(&mut g.world, r, std::path::Path::new("."));
        assert!(notes.iter().all(|n| !n.contains("cut")), "{notes:?}");
        g.world.update_transforms();
        let mut scene = Scene::default();
        extract(&g.world, &mut scene);
        r.render(&scene).unwrap()
    };
    let before = shot(hill(), &mut r);
    hearth_render::save_png(&dir.join("terrain-tunnel-before.png"), &before, w, h).unwrap();
    let mut t = hill();
    terrain_cuts::rail_tunnel(&mut t, None, Vec2::new(-60.0, 0.0), Vec2::new(60.0, 0.0), 0.0);
    t.cut(CutEdit::Dig { at: [-14.0, -16.0, 9.0], radius: 4.0 }, None);
    let after = shot(t, &mut r);
    hearth_render::save_png(&dir.join("terrain-tunnel-after.png"), &after, w, h).unwrap();
    // The portal and the cave show.
    let differ = before.iter().zip(&after).filter(|(a, b)| a.abs_diff(**b) > 20).count();
    assert!(differ > before.len() / 50, "the cuts change the picture ({differ} values)");
}
