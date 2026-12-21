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
    assert!(indices.len() > 3000 && indices.len().is_multiple_of(3), "{} indices", indices.len());

    // Solid as the game makes it: the height grid and the voxels' mesh.
    let mut w = World::new();
    let ground = w.spawn_named("Ground", Transform::default());
    w.insert(ground, Body::Fixed);
    w.insert(ground, Shape::new(t.heights()));
    let cut = w.spawn_named("Cut", Transform::default());
    w.insert(cut, Body::Fixed);
    w.insert(cut, Shape::new(ShapeKind::Mesh { vertices: positions, triangles: indices.as_chunks::<3>().0.to_vec() }));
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
    assert!(differ > 1000, "the cuts change the picture ({differ} values)");
}

#[test]
fn where_the_voxels_meet_the_height_terrain_no_seam_shows() {
    // Not drawn twice: the grid leaves a hole exactly where it drops, and the cut part is drawn over just that.
    let mut t = hill();
    terrain_cuts::rail_tunnel(&mut t, None, Vec2::new(-60.0, 0.0), Vec2::new(60.0, 0.0), 0.0);
    let hole = t.cut_hole().expect("the grid drops under the cut part");
    let b = t.cut_box.unwrap();
    assert!(hole[0] >= b[0] && hole[2] <= b[3] && hole[0] < -60.0 && hole[2] > 60.0, "{hole:?} inside {b:?}");
    for chunk in t.chunks_with(None, 64) {
        for tri in chunk.indices.chunks(3) {
            for &i in tri {
                let p = chunk.vertices[i as usize].pos;
                assert!(p[2] > b[2], "a square of the grid that drops under the cut part is still drawn (at {p:?})");
            }
        }
    }
    let (positions, indices) = t.cut_mesh(None);
    let drawn = terrain_cuts::drawn_triangles(&t, &positions, &indices);
    assert!(drawn.len() < indices.len() && drawn.len() > indices.len() / 4, "{} of {} drawn", drawn.len(), indices.len());
    // The rim's normals are the ground's own (on the flat plain: straight up), not tilted by the drop.
    for chunk in t.chunks_with(None, 64) {
        for v in &chunk.vertices {
            if v.pos[2].abs() < 1e-3 && v.pos[0] < -66.0 && v.pos[0] > -75.0 && v.pos[1].abs() < 8.0 {
                assert!(v.normal[2] > 0.999, "a plain point beside the cut at {:?} faces {:?}", v.pos, v.normal);
            }
        }
    }

    // Drawn: from above, the plain round the cut box's corner looks just as it did before the tunnel (the seam was
    // a faint bright line along the box's edges), and so does the hillside along its edge.
    let (w, h) = (320u32, 200u32);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let shot = |t: Terrain, r: &mut Renderer, eye: Vec3| {
        let mut g = Game::new("tunnel seam");
        let e = g.world.spawn_named("Terrain", Transform::default());
        g.world.insert(e, t);
        // straight down, the top of the picture toward +y
        let cam = g.world.spawn_named("Camera", Transform { translation: eye, rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), ..Transform::default() });
        g.world.insert(cam, View { fov: 50.0, near: 0.1, far: 400.0 });
        let sun = g.world.spawn_named("Sun", Transform { rotation: Quat::from_rotation_x(0.7) * Quat::from_rotation_z(0.5), ..Transform::default() });
        g.world.insert(sun, SunLight::default());
        if let Some(env) = g.world.resource_mut::<Environment>() {
            env.ambient = [0.3, 0.3, 0.32];
        }
        let notes = hearth_game::resolve(&mut g.world, r, std::path::Path::new("."));
        assert!(notes.iter().all(|n| !n.contains("cut") && !n.contains("terrain")), "{notes:?}");
        g.world.update_transforms();
        let mut scene = Scene::default();
        extract(&g.world, &mut scene);
        r.render(&scene).unwrap()
    };
    let mut cut = hill();
    terrain_cuts::rail_tunnel(&mut cut, None, Vec2::new(-60.0, 0.0), Vec2::new(60.0, 0.0), 0.0);
    for (name, eye, most) in [("plain", Vec3::new(-66.0, 8.0, 26.0), 0.002f32), ("hillside", Vec3::new(-15.0, 14.0, 32.0), 0.06)] {
        let before = shot(hill(), &mut r, eye);
        let after = shot(cut.clone(), &mut r, eye);
        hearth_render::save_png(&dir.join(format!("terrain-tunnel-seam-{name}-before.png")), &before, w, h).unwrap();
        hearth_render::save_png(&dir.join(format!("terrain-tunnel-seam-{name}-after.png")), &after, w, h).unwrap();
        let differ = before.chunks(4).zip(after.chunks(4)).filter(|(a, b)| a.iter().zip(b.iter()).take(3).any(|(x, y)| x.abs_diff(*y) > 12)).count();
        let share = differ as f32 / (w * h) as f32;
        println!("::notice title=Tunnel seam ({name})::{differ} of {} pixels differ from the terrain without the tunnel ({:.2}%)", w * h, share * 100.0);
        assert!(share < most, "{name}: {differ} pixels differ where the cut part meets the height terrain ({:.2}%): a seam shows", share * 100.0);
    }
}

/// Neverdeep's ground: a crater dug into any ground (a height function), its hole made of whole squares of the
/// ground's grid, the pit deep in the middle and the surface meeting the ground at the hole's edge.
#[test]
fn a_crater_is_dug_into_any_ground_and_meets_it_at_the_hole_edge() {
    use hearth_game::terrain_cuts::{CutEdit, GroundCuts};
    let ground = |x: f32, y: f32| 100.0 + x * 0.05 + y * 0.02;
    let mut g = GroundCuts::new(0.5);
    g.cut(CutEdit::Dig { at: [3.0, -2.0, 100.0], radius: 5.0 });
    let s = g.surface(&ground, 20.0).expect("a surface");
    assert_eq!(s.hole, [-20.0, -20.0, 20.0, 20.0], "whole 20 m squares round the crater");
    assert!(!s.indices.is_empty());
    let low = s.positions.iter().map(|p| p.z - ground(p.x, p.y)).fold(f32::MAX, f32::min);
    assert!(low < -4.0, "the pit goes down: {low}");
    // where the hole meets the ground, the surface lies on the ground
    for p in s.positions.iter().filter(|p| (p.x - s.hole[0]).abs() < 0.6) {
        assert!((p.z - ground(p.x, p.y)).abs() < 0.3, "at the edge {p:?}");
    }
    assert!(g.field_at(&ground, glam::Vec3::new(3.0, -2.0, 98.0)) > 0.0, "air in the crater");
    assert!(g.field_at(&ground, glam::Vec3::new(15.0, 10.0, 99.0)) < 0.0, "solid ground beside it");
}

/// The dug ground is solid: something falling into the crater lands on its floor, a wall stops you sideways, and a
/// cave dug into a slope is open inside with rock over it. Fast enough to dig while playing.
#[test]
fn dug_ground_is_solid_and_quick_to_rebuild() {
    use hearth_game::terrain_cuts::{CutEdit, GroundCuts};
    use hearth_physics::{Body, Physics, Shape};
    use hearth_world::{Transform, World};
    let ground = |x: f32, _y: f32| 100.0 + (x * 0.4).max(0.0); // flat, then a slope rising east of x = 0
    let mut g = GroundCuts::new(0.5);
    g.cut(CutEdit::Dig { at: [-20.0, 0.0, 99.0], radius: 6.0 });
    g.cut(CutEdit::Tunnel { from: [6.0, 0.0, 101.0], to: [22.0, 0.0, 101.0], radius: 2.5, floor: 1.5 });
    let t0 = std::time::Instant::now();
    let s = g.surface(&ground, 20.0).expect("a surface");
    let took = t0.elapsed();
    let mut w = World::new();
    let e = w.spawn_named("Dug ground", Transform::default());
    w.insert(e, Body::Fixed);
    w.insert(e, Shape::new(s.shape()));
    let mut p = Physics::new();
    let _ = p.sync(&w);
    p.step(&mut w, 1.0 / 60.0);
    let all = hearth_physics::layers::ALL;
    let floor = p.ray_hit(glam::Vec3::new(-20.0, 0.0, 110.0), glam::Vec3::NEG_Z, 30.0, &[], all).expect("the crater floor");
    assert!(floor.point.z < 94.5 && floor.point.z > 92.0, "the crater floor at {}", floor.point.z);
    let wall = p.ray_hit(glam::Vec3::new(-20.0, 0.0, 96.0), glam::Vec3::X, 20.0, &[], all).expect("the crater wall");
    assert!(wall.point.x > -16.0 && wall.point.x < -13.0, "the wall at {}", wall.point.x);
    // the cave: open along its bore, rock above it
    assert!(p.ray_hit(glam::Vec3::new(7.0, 0.0, 101.0), glam::Vec3::X, 13.0, &[], all).is_none(), "the cave is open");
    let roof = p.ray_hit(glam::Vec3::new(15.0, 0.0, 101.0), glam::Vec3::Z, 20.0, &[], all).expect("the cave roof");
    assert!(roof.point.z < 104.0, "the roof at {}", roof.point.z);
    assert!(s.solid.len() >= s.indices.len());
    assert!(took.as_secs_f32() < 3.0, "rebuilt in {took:?}");
    eprintln!("dug ground rebuilt in {took:?}");
}

/// Carved rooms and chasms: a box dug out has flat walls and floor; a deep narrow box is a chasm; a box filled back in
/// over it is a bridge.
#[test]
fn a_carved_hall_a_chasm_and_a_bridge_over_it() {
    use hearth_game::terrain_cuts::{CutEdit, GroundCuts};
    let ground = |_x: f32, _y: f32| 0.0f32;
    let mut g = GroundCuts::new(0.5);
    g.cut(CutEdit::DigBox { min: [-10.0, -10.0, -20.0], max: [10.0, 10.0, -8.0] });
    g.cut(CutEdit::DigBox { min: [-2.0, -12.0, -60.0], max: [2.0, 12.0, -19.0] });
    g.cut(CutEdit::FillBox { min: [-2.5, -1.5, -21.0], max: [2.5, 1.5, -20.0] });
    let at = |x: f32, y: f32, z: f32| g.field_at(&ground, glam::Vec3::new(x, y, z));
    assert!(at(5.0, 5.0, -15.0) > 0.0 && at(9.9, 5.0, -15.0) > 0.0, "the hall is open to its flat wall");
    assert!(at(10.5, 5.0, -15.0) < 0.0 && at(5.0, 5.0, -20.5) < 0.0, "rock past the wall and under the floor");
    assert!(at(0.0, 5.0, -50.0) > 0.0, "the chasm goes down");
    assert!(at(0.0, 0.0, -20.5) < 0.0 && at(0.0, 0.0, -19.5) > 0.0, "the bridge is solid, with air above it");
    let s = g.surface(&ground, 20.0).expect("a surface");
    assert!(!s.indices.is_empty());
}

/// A natural cavern: open in the middle, rock well past it, and its wall lumpy (not one round ball).
#[test]
fn a_natural_cavern_has_rough_walls() {
    use hearth_game::terrain_cuts::{CutEdit, GroundCuts};
    let ground = |_x: f32, _y: f32| 0.0f32;
    let mut g = GroundCuts::new(0.5);
    g.cut(CutEdit::Cave { at: [0.0, 0.0, -40.0], radius: 20.0, rough: 0.25 });
    let at = |p: [f32; 3]| g.field_at(&ground, glam::Vec3::from(p));
    assert!(at([0.0, 0.0, -40.0]) > 10.0 && at([0.0, 30.0, -40.0]) < 0.0);
    // how far the wall is from the middle, round the cavern: not all the same
    let reach: Vec<f32> = (0..24).map(|k| {
        let a = k as f32 / 24.0 * std::f32::consts::TAU;
        (0..300).map(|s| s as f32 * 0.1).find(|r| at([a.cos() * r, a.sin() * r, -40.0]) < 0.0).unwrap_or(30.0)
    }).collect();
    let (lo, hi) = reach.iter().fold((f32::MAX, f32::MIN), |(a, b), &r| (a.min(r), b.max(r)));
    assert!(hi - lo > 2.0 && lo > 12.0 && hi < 26.0, "the wall from {lo} to {hi} out");
    // a boulder on its floor is solid in the middle, air well beside it
    let mut g2 = g.clone();
    g2.cut(CutEdit::Boulder { at: [5.0, 0.0, -55.0], radius: 3.0, rough: 0.3 });
    let at2 = |p: [f32; 3]| g2.field_at(&ground, glam::Vec3::from(p));
    assert!(at2([5.0, 0.0, -55.0]) < -1.0 && at2([5.0, 6.0, -55.0]) > 0.0);
}
