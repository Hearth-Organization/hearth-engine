use glam::{Quat, Vec3};
use hearth_physics::{Body, Physics, Shape, ShapeKind, Touch};
use hearth_world::{Transform, World};

fn floor(w: &mut World) -> hearth_world::Entity {
    let f = w.spawn_named("Floor", Transform::at(Vec3::new(0.0, 0.0, -0.5)));
    w.insert(f, Body::Fixed);
    w.insert(f, Shape::new(ShapeKind::Box { half: Vec3::new(20.0, 20.0, 0.5) }));
    f
}

#[test]
fn a_ball_falls_lands_and_the_touch_is_reported() {
    let mut w = World::new();
    let f = floor(&mut w);
    let ball = w.spawn_named("Ball", Transform::at(Vec3::new(0.0, 0.0, 5.0)));
    w.insert(ball, Body::Dynamic);
    w.insert(ball, Shape::new(ShapeKind::Ball { radius: 0.5 }));
    let mut p = Physics::new();
    let mut touches = Vec::new();
    for _ in 0..180 {
        assert!(p.step(&mut w, 1.0 / 60.0).is_empty());
        touches.extend(p.take_touches());
    }
    let z = w.get::<Transform>(ball).unwrap().translation.z;
    assert!((z - 0.5).abs() < 0.05, "the ball rests on the floor: z = {z}");
    assert!(touches.contains(&Touch::Started(f.min(ball), f.max(ball))), "{touches:?}");
    assert!(p.velocity(ball).unwrap().length() < 0.1);
}

#[test]
fn a_stack_of_boxes_stays_up_and_a_push_knocks_one_off() {
    let mut w = World::new();
    floor(&mut w);
    let mut boxes = Vec::new();
    for k in 0..4 {
        let b = w.spawn_named("Box", Transform::at(Vec3::new(0.0, 0.0, 0.5 + k as f32 * 1.0)));
        w.insert(b, Body::Dynamic);
        w.insert(b, Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }));
        boxes.push(b);
    }
    let mut p = Physics::new();
    for _ in 0..120 {
        p.step(&mut w, 1.0 / 60.0);
    }
    for (k, b) in boxes.iter().enumerate() {
        let t = w.get::<Transform>(*b).unwrap().translation;
        assert!((t.z - (0.5 + k as f32)).abs() < 0.1 && t.x.abs() < 0.1, "box {k} should still be stacked: {t}");
    }
    p.push(boxes[3], Vec3::new(8.0, 0.0, 0.0));
    for _ in 0..120 {
        p.step(&mut w, 1.0 / 60.0);
    }
    assert!(w.get::<Transform>(boxes[3]).unwrap().translation.x > 1.0, "the pushed box went off");
}

#[test]
fn rays_moved_bodies_and_problems() {
    let mut w = World::new();
    let f = floor(&mut w);
    let wall = w.spawn_named("Wall", Transform::at(Vec3::new(5.0, 0.0, 1.0)));
    w.insert(wall, Body::Fixed);
    w.insert(wall, Shape::new(ShapeKind::Box { half: Vec3::new(0.1, 3.0, 1.0) }));
    let mut p = Physics::new();
    p.step(&mut w, 1.0 / 60.0);
    let (hit, d) = p.ray(Vec3::new(0.0, 0.0, 1.0), Vec3::X, 100.0, None).unwrap();
    assert_eq!(hit, wall);
    assert!((d - 4.9).abs() < 0.01, "{d}");
    assert_eq!(p.ray(Vec3::new(0.0, 0.0, 1.0), Vec3::NEG_Z, 100.0, None).map(|h| h.0), Some(f));
    assert!(p.ray(Vec3::new(0.0, 0.0, 1.0), Vec3::NEG_X, 100.0, None).is_none());

    // A door the game moves: physics follows its transform.
    w.insert(wall, Body::Moved);
    let mut p2 = Physics::new();
    p2.step(&mut w, 1.0 / 60.0);
    w.get_mut::<Transform>(wall).unwrap().translation.x = 8.0;
    for _ in 0..3 {
        p2.step(&mut w, 1.0 / 60.0);
    }
    let (_, d) = p2.ray(Vec3::new(0.0, 0.0, 1.0), Vec3::X, 100.0, None).unwrap();
    assert!((d - 7.9).abs() < 0.05, "the moved wall is where the game put it: {d}");

    // Things physics can't do are explained.
    let child = w.spawn_named("Child", Transform::default());
    w.insert(child, Body::Dynamic);
    w.insert(child, Shape::new(ShapeKind::Ball { radius: 0.2 }));
    w.set_parent(child, Some(f)).unwrap();
    let bad = w.spawn_named("BadMesh", Transform::default());
    w.insert(bad, Body::Dynamic);
    w.insert(bad, Shape::new(ShapeKind::Mesh { vertices: vec![Vec3::ZERO, Vec3::X, Vec3::Y], triangles: vec![[0, 1, 2]] }));
    let problems = p2.step(&mut w, 1.0 / 60.0);
    assert!(problems.iter().any(|m| m.contains("can't have a parent")), "{problems:?}");
    assert!(problems.iter().any(|m| m.contains("fixed body")), "{problems:?}");
}

fn ball(w: &mut World, name: &str, at: Vec3, shape: Shape) -> hearth_world::Entity {
    let b = w.spawn_named(name, Transform::at(at));
    w.insert(b, Body::Dynamic);
    w.insert(b, shape);
    b
}

fn run(p: &mut Physics, w: &mut World, steps: usize) {
    for _ in 0..steps {
        let problems = p.step(w, 1.0 / 60.0);
        assert!(problems.is_empty(), "{problems:?}");
    }
}

#[test]
fn layers_say_what_bumps_into_what_and_what_rays_hit() {
    use hearth_physics::layers;
    let mut w = World::new();
    let f = floor(&mut w);
    let prop = ball(&mut w, "Prop", Vec3::new(0.0, 0.0, 3.0), Shape::new(ShapeKind::Ball { radius: 0.5 }).on(layers::PROP));
    // Debris that passes through the floor (it would never do that, but it shows the rule works both ways).
    let ghost = ball(&mut w, "Ghost", Vec3::new(3.0, 0.0, 3.0), Shape::new(ShapeKind::Ball { radius: 0.5 }).on(layers::DEBRIS).ignoring(layers::WORLD));
    let mut p = Physics::new();
    run(&mut p, &mut w, 120);
    assert!((w.get::<Transform>(prop).unwrap().translation.z - 0.5).abs() < 0.05, "the prop rests on the floor");
    assert!(w.get::<Transform>(ghost).unwrap().translation.z < -2.0, "the debris that ignores the world fell through it");
    // A ray that hits only the world goes through the prop; one that hits everything stops at it.
    let down = Vec3::new(0.0, 0.0, 5.0);
    let hit = p.ray_hit(down, Vec3::NEG_Z, 20.0, &[], layers::bit(layers::WORLD)).unwrap();
    assert_eq!(hit.entity, f);
    assert!((hit.point.z - 0.0).abs() < 0.01 && hit.normal.z > 0.99, "{hit:?}");
    assert_eq!(p.ray_hit(down, Vec3::NEG_Z, 20.0, &[], layers::ALL).unwrap().entity, prop);
    // Changing a layer later is followed: the floor stops holding things on the prop layer.
    w.get_mut::<Shape>(prop).unwrap().bumps = !layers::bit(layers::WORLD);
    run(&mut p, &mut w, 90);
    assert!(w.get::<Transform>(prop).unwrap().translation.z < -1.0, "the prop now falls through");
    // Old level files (no layer saved) still load, on the world layer, bumping into everything.
    let old: Shape = serde_json::from_str(r#"{"kind":{"Ball":{"radius":0.5}},"friction":0.6,"bounciness":0.0,"sensor":false}"#).unwrap();
    assert_eq!((old.layer, old.bumps), (0, layers::ALL));
    assert!(!serde_json::to_string(&old).unwrap().contains("layer"), "the usual layer isn't written");
}

#[test]
fn sweeps_and_overlaps_find_what_a_shape_would_hit() {
    use hearth_physics::layers;
    let mut w = World::new();
    floor(&mut w);
    let wall = w.spawn_named("Wall", Transform::at(Vec3::new(5.0, 0.0, 1.0)));
    w.insert(wall, Body::Fixed);
    w.insert(wall, Shape::new(ShapeKind::Box { half: Vec3::new(0.1, 3.0, 1.0) }));
    let trigger = w.spawn_named("Trigger", Transform::at(Vec3::new(2.0, 0.0, 1.0)));
    w.insert(trigger, Body::Fixed);
    w.insert(trigger, Shape { sensor: true, ..Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }) });
    let mut p = Physics::new();
    run(&mut p, &mut w, 1);
    let ball = ShapeKind::Ball { radius: 0.5 };
    let hit = p.sweep(&ball, Vec3::new(0.0, 0.0, 1.0), Quat::IDENTITY, Vec3::X, 20.0, &[], layers::ALL).unwrap();
    assert_eq!(hit.entity, wall, "trigger areas are passed through");
    assert!((hit.distance - 4.4).abs() < 0.02, "a 0.5 m ball touches the wall's face at 4.9 m: {}", hit.distance);
    assert!(hit.normal.x < -0.99 && (hit.point.x - 4.9).abs() < 0.02, "{hit:?}");
    assert!(p.sweep(&ball, Vec3::new(0.0, 0.0, 1.0), Quat::IDENTITY, Vec3::X, 3.0, &[], layers::ALL).is_none(), "out of reach");
    // A capsule-sized monster: no room inside the wall, room in the open (the floor it stands on not counted).
    let monster = ShapeKind::Capsule { half_height: 0.6, radius: 0.3 };
    assert_eq!(p.overlapping(&monster, Vec3::new(5.0, 0.0, 1.0), Quat::IDENTITY, &[], layers::ALL), vec![wall]);
    assert!(p.overlapping(&monster, Vec3::new(0.0, 0.0, 1.0), Quat::IDENTITY, &[], layers::ALL).is_empty());
    assert!(p.overlapping(&monster, Vec3::new(5.0, 0.0, 1.0), Quat::IDENTITY, &[wall], layers::ALL).is_empty(), "ignored");
}

#[test]
fn joints_hinge_hang_weld_and_break() {
    use hearth_physics::{Joint, JointKind};
    let mut w = World::new();
    floor(&mut w);
    // A door 1 m wide, hinged to the world along its left edge, kicked open.
    let door = w.spawn_named("Door", Transform::at(Vec3::new(0.0, 0.0, 1.2)));
    w.insert(door, Body::Dynamic);
    w.insert(door, Shape::new(ShapeKind::Box { half: Vec3::new(0.5, 0.05, 1.0) }));
    w.insert(door, Joint { kind: JointKind::Hinge { axis: Vec3::Z, limits: Some([-90.0, 90.0]), motor: 0.0 }, at: Vec3::new(-0.5, 0.0, 0.0), ..Default::default() });
    // A lamp hanging 1 m below a point on a ball joint, knocked sideways.
    let lamp = ball(&mut w, "Lamp", Vec3::new(4.0, 0.0, 3.0), Shape::new(ShapeKind::Ball { radius: 0.2 }));
    w.insert(lamp, Joint { kind: JointKind::Ball, at: Vec3::new(0.0, 0.0, 1.0), ..Default::default() });
    // Two crates welded together (by name), and a shelf welded to the world that breaks under weight.
    let a = ball(&mut w, "Crate A", Vec3::new(-4.0, 0.0, 0.5), Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }));
    let b = ball(&mut w, "Crate B", Vec3::new(-4.0, 0.0, 1.5), Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }));
    w.insert(b, Joint { to: "Crate A".into(), ..Default::default() });
    let shelf = ball(&mut w, "Shelf", Vec3::new(8.0, 0.0, 3.0), Shape::new(ShapeKind::Box { half: Vec3::new(0.5, 0.2, 0.05) }));
    w.insert(shelf, Joint { breaks_at: 5.0, ..Default::default() });
    let mut p = Physics::new();
    run(&mut p, &mut w, 2);
    p.push(door, Vec3::new(0.0, 0.1, 0.0));
    p.push(lamp, Vec3::new(0.02, 0.0, 0.0));
    p.push(a, Vec3::new(4.0, 0.0, 0.0));
    run(&mut p, &mut w, 120);
    let t = *w.get::<Transform>(door).unwrap();
    let hinge = t.translation + t.rotation * Vec3::new(-0.5, 0.0, 0.0);
    assert!(hinge.distance(Vec3::new(-0.5, 0.0, 1.2)) < 0.05, "the hinge stays where it was: {hinge}");
    let (axis, angle) = t.rotation.to_axis_angle();
    assert!(angle.to_degrees() > 20.0 && angle.to_degrees() < 92.0 && axis.z.abs() > 0.95, "the door swung about its hinge, no further than its stop: {} degrees", angle.to_degrees());
    let l = w.get::<Transform>(lamp).unwrap().translation;
    assert!((l.distance(Vec3::new(4.0, 0.0, 4.0)) - 1.0).abs() < 0.05 && l.z < 4.0, "the lamp hangs 1 m from its point: {l}");
    let (pa, pb) = (w.get::<Transform>(a).unwrap().translation, w.get::<Transform>(b).unwrap().translation);
    assert!(pa.x > -3.8 && ((pb - pa).length() - 1.0).abs() < 0.05, "the welded crates moved together: {pa} {pb}");
    assert!(p.take_broken().is_empty() && w.has::<Joint>(shelf), "the shelf holds itself");
    // A heavy box dropped on the shelf breaks it off.
    ball(&mut w, "Anvil", Vec3::new(8.0, 0.0, 4.0), Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }));
    let mut broke = Vec::new();
    for _ in 0..120 {
        p.step(&mut w, 1.0 / 60.0);
        broke.extend(p.take_broken());
    }
    assert_eq!(broke, vec![shelf]);
    assert!(!w.has::<Joint>(shelf), "a broken joint comes off, so it's still broken when the level is saved");
    assert!(w.get::<Transform>(shelf).unwrap().translation.z < 1.0, "the shelf fell");
    // A joint to a name that isn't there says so.
    let lost = ball(&mut w, "Lost", Vec3::new(0.0, 6.0, 1.0), Shape::new(ShapeKind::Ball { radius: 0.2 }));
    w.insert(lost, Joint { to: "Nobody".into(), ..Default::default() });
    let problems = p.step(&mut w, 1.0 / 60.0);
    assert!(problems.iter().any(|m| m.contains("\"Nobody\"")), "{problems:?}");
}

#[test]
fn a_grid_of_heights_is_solid_ground_the_right_way_round() {
    // A ramp: 11 by 11 points over 10 m, rising 1 m for every metre north (+y).
    let (c, r) = (11u32, 11u32);
    let heights: Vec<f32> = (0..r).flat_map(|row| (0..c).map(move |_| row as f32 - 5.0)).collect();
    let mut w = World::new();
    let g = w.spawn_named("Ground", Transform::default());
    w.insert(g, Body::Fixed);
    w.insert(g, Shape::new(ShapeKind::Heights { columns: c, rows: r, heights, size: glam::Vec2::new(10.0, 10.0) }));
    let mut p = Physics::new();
    run(&mut p, &mut w, 1);
    for (x, y) in [(0.0, 0.0), (3.0, 4.0), (-4.0, -3.0), (2.5, -2.5)] {
        let hit = p.ray_hit(Vec3::new(x, y, 20.0), Vec3::NEG_Z, 50.0, &[], hearth_physics::layers::ALL).unwrap();
        assert_eq!(hit.entity, g);
        assert!((hit.point.z - y).abs() < 0.02, "the ground at ({x}, {y}) is {y} m high: {}", hit.point.z);
        assert!(hit.normal.y < -0.6 && hit.normal.z > 0.6, "the slope faces down the hill (south) and up: {}", hit.normal);
    }
    // A ball dropped on it lands on it and rolls downhill.
    let b = ball(&mut w, "Ball", Vec3::new(0.0, 2.0, 5.0), Shape::new(ShapeKind::Ball { radius: 0.3 }));
    run(&mut p, &mut w, 30);
    let at = w.get::<Transform>(b).unwrap().translation;
    assert!(at.z > at.y - 0.1, "it didn't fall through: {at}");
    run(&mut p, &mut w, 60);
    assert!(w.get::<Transform>(b).unwrap().translation.y < at.y, "it rolled downhill");
    // A broken grid is explained, not a crash.
    let bad = w.spawn_named("Bad", Transform::default());
    w.insert(bad, Body::Fixed);
    w.insert(bad, Shape::new(ShapeKind::Heights { columns: 3, rows: 3, heights: vec![0.0; 4], size: glam::Vec2::ONE }));
    let problems = p.step(&mut w, 1.0 / 60.0);
    assert!(problems.iter().any(|m| m.contains("needs 9 heights, it has 4")), "{problems:?}");
}

#[test]
fn force_regions_blow_push_out_and_slow_things() {
    use hearth_physics::{ForceKind, ForceRegion};
    let mut w = World::new();
    let region = |w: &mut World, at: Vec3, kind: ForceKind, strength: f32| {
        let r = w.spawn_named("Region", Transform::at(at));
        w.insert(r, Body::Fixed);
        w.insert(r, Shape { sensor: true, ..Shape::new(ShapeKind::Box { half: Vec3::splat(3.0) }) });
        w.insert(r, ForceRegion { kind, strength });
        r
    };
    // Wind blowing east, at 10 m/s each second, on a ball with no gravity.
    region(&mut w, Vec3::ZERO, ForceKind::Wind { direction: Vec3::X }, 10.0);
    let blown = ball(&mut w, "Blown", Vec3::ZERO, Shape::new(ShapeKind::Ball { radius: 0.2 }));
    // Pushed out from a middle.
    region(&mut w, Vec3::new(20.0, 0.0, 0.0), ForceKind::Point, 10.0);
    let pushed = ball(&mut w, "Pushed", Vec3::new(20.0, 1.0, 0.0), Shape::new(ShapeKind::Ball { radius: 0.2 }));
    // Water: something thrown in slows right down; the same thrown outside keeps going.
    region(&mut w, Vec3::new(40.0, 0.0, 0.0), ForceKind::Drag, 4.0);
    let wet = ball(&mut w, "Wet", Vec3::new(40.0, 0.0, 0.0), Shape::new(ShapeKind::Ball { radius: 0.2 }));
    let dry = ball(&mut w, "Dry", Vec3::new(60.0, 0.0, 0.0), Shape::new(ShapeKind::Ball { radius: 0.2 }));
    let mut p = Physics::new();
    p.set_gravity(Vec3::ZERO);
    run(&mut p, &mut w, 1);
    p.push(wet, Vec3::new(0.0, 0.0, 0.0335 * 2.0));
    p.push(dry, Vec3::new(0.0, 0.0, 0.0335 * 2.0));
    run(&mut p, &mut w, 30);
    let v = p.velocity(blown).unwrap();
    assert!((v.x - 5.0).abs() < 0.3 && v.y.abs() < 0.01, "half a second of 10 m/s each second: {v}");
    assert!(p.velocity(pushed).unwrap().y > 3.0, "pushed away from the middle");
    let (vw, vd) = (p.velocity(wet).unwrap().z, p.velocity(dry).unwrap().z);
    assert!(vw < vd * 0.3 && vw >= 0.0, "the water slowed it: {vw} against {vd}");
}

#[test]
fn ball_joints_swing_only_as_far_as_their_limit() {
    use hearth_physics::{Joint, JointKind};
    let mut w = World::new();
    // Two rods hanging from points on ball joints, one free and one held within 20 degrees (an elbow, a neck); each
    // weighs 10 g (Rapier's density of 1), so a 0.03 push sets it going at 3 m/s.
    let rod = |w: &mut World, name: &str, x: f32, swing: f32| {
        let r = ball(w, name, Vec3::new(x, 0.0, 4.0), Shape::new(ShapeKind::Box { half: Vec3::new(0.05, 0.05, 0.5) }));
        w.insert(r, Joint { kind: JointKind::Ball, at: Vec3::new(0.0, 0.0, 0.5), swing, ..Default::default() });
        r
    };
    let free = rod(&mut w, "Free", 0.0, 0.0);
    let held = rod(&mut w, "Held", 3.0, 20.0);
    let mut p = Physics::new();
    run(&mut p, &mut w, 2);
    p.push(free, Vec3::new(0.03, 0.0, 0.0));
    p.push(held, Vec3::new(0.03, 0.0, 0.0));
    let tilt = |w: &World, e| (w.get::<Transform>(e).unwrap().rotation * Vec3::Z).angle_between(Vec3::Z).to_degrees();
    let (mut most_free, mut most_held) = (0.0f32, 0.0f32);
    for _ in 0..90 {
        run(&mut p, &mut w, 1);
        most_free = most_free.max(tilt(&w, free));
        most_held = most_held.max(tilt(&w, held));
    }
    assert!(most_free > 40.0, "the free one swings well out: {most_free}");
    assert!(most_held < 26.0 && most_held > 10.0, "the held one stops at its limit: {most_held}");
    // Saved levels from before the limit still read (free).
    let old: Joint = serde_json::from_value(serde_json::json!({ "kind": "Ball" })).unwrap();
    assert_eq!(old.swing, 0.0);
}

#[test]
fn projects_name_their_own_collision_layers() {
    use hearth_physics::layers::{self, Names};
    let n: Names = serde_json::from_value(serde_json::json!({ "8": "Water", "9": " ", "2": "Not a monster" })).unwrap();
    assert_eq!(n.name(8), "Water");
    assert_eq!(n.name(2), "Monster", "Hearth's own seven keep their names");
    assert_eq!(n.name(9), "Layer 9", "a blank name is no name");
    assert_eq!(n.name(20), "Layer 20");
    let named: Vec<u8> = n.named().into_iter().map(|(l, _)| l).collect();
    assert_eq!(named, vec![0, 1, 2, 3, 4, 5, 6, 8]);
    assert_eq!(n.layer("water"), Some(8));
    assert_eq!(n.layer("Player"), Some(layers::PLAYER));
    assert_eq!(n.layer("Lava"), None);
    assert_eq!(Names::default().named().len(), 7);
}

#[test]
fn the_projects_collision_matrix_and_gravity_are_used_and_kept() {
    use hearth_physics::{layers, Settings};
    let dir = std::env::temp_dir().join(format!("hearth-physics-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("physics.json"), r#"{"note": "kept"}"#).unwrap();
    let mut s = Settings::load(&dir).0;
    assert!(s.bumps(layers::WORLD, layers::PLAYER));
    s.set(layers::PROP, layers::PROP, false);
    s.gravity = 3.7;
    s.save(&dir).unwrap();
    let text = std::fs::read_to_string(dir.join("physics.json")).unwrap();
    assert!(text.contains("\"note\": \"kept\""), "the rest of the file stays: {text}");
    let back = Settings::load(&dir).0;
    assert_eq!(back, s);
    assert!(!back.bumps(layers::PROP, layers::PROP) && back.bumps(layers::PROP, layers::WORLD));
    // Two props: with props passing through each other, the top one falls through the bottom one onto the floor.
    let mut w = World::new();
    floor(&mut w);
    let low = w.spawn_named("Low crate", Transform::at(Vec3::new(0.0, 0.0, 0.5)));
    w.insert(low, Body::Fixed);
    w.insert(low, Shape { layer: layers::PROP, ..Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }) });
    let high = w.spawn_named("High crate", Transform::at(Vec3::new(0.0, 0.0, 2.0)));
    w.insert(high, Body::Dynamic);
    w.insert(high, Shape { layer: layers::PROP, ..Shape::new(ShapeKind::Box { half: Vec3::splat(0.4) }) });
    let mut p = Physics::new();
    p.use_settings(&back);
    for _ in 0..240 {
        p.step(&mut w, 1.0 / 60.0);
    }
    let z = w.get::<Transform>(high).unwrap().translation.z;
    assert!(z < 0.6, "fell through the other crate to the floor: {z}");
    let (broken, problem) = {
        std::fs::write(dir.join("physics.json"), b"{ broken").unwrap();
        let _ = std::fs::remove_file(hearth_save::backup_path(&dir.join("physics.json")));
        Settings::load(&dir)
    };
    assert!(problem.is_some() && broken == Settings::default());
    assert!(Settings::default().save(&dir).is_err(), "never written over a file it can't read");
    let _ = std::fs::remove_dir_all(&dir);
}
