use std::collections::HashMap;

use glam::{Quat, Vec3};
use hearth_game::pcg::{self, PcgEdit, PcgGraph, PcgMade, PcgRule};
use hearth_game::rails::Track;
use hearth_game::{extract, levels, BasicShape, Environment, Game, Primitive, SunLight, Terrain, View};
use hearth_render::{Renderer, Scene};
use hearth_world::{Entity, Transform, World};

/// Rolling ground and a straight main line along x through the middle.
fn country() -> (Game, Entity) {
    let mut g = Game::new("pcg");
    let t = g.world.spawn_named("Terrain", Transform::default());
    g.world.insert(t, Terrain { size: 300.0, spacing: 2.0, height: 6.0, hill_size: 60.0, ..Terrain::default() });
    let line = g.world.spawn_named("Main line", Transform::default());
    g.world.insert(line, Track { points: vec![[-100.0, 0.0, 0.0], [0.0, 0.0, 0.0], [100.0, 0.0, 0.0]], closed: false });
    let rules = g.world.spawn_named("Scatter", Transform::default());
    g.world.insert(rules, PcgGraph { area: [100.0, 100.0], ..PcgGraph::rail_side("Main line") });
    g.world.update_transforms();
    (g, rules)
}

/// Each placed thing's point id, shape and place.
fn placed(w: &World) -> HashMap<u64, (BasicShape, Vec3)> {
    w.query::<PcgMade>().map(|(e, m)| (m.point, (w.get::<Primitive>(e).map(|p| p.shape).unwrap_or(BasicShape::Cube), w.get::<Transform>(e).unwrap().translation))).collect()
}

#[test]
fn scatter_rules_place_rail_side_trees_fences_and_poles_the_same_every_time_and_keep_hand_edits() {
    let (mut g, rules) = country();
    pcg::build(&mut g.world);
    let first = placed(&g.world);
    let of = |p: &HashMap<u64, (BasicShape, Vec3)>, s: BasicShape| p.values().filter(|(k, _)| *k == s).map(|(_, at)| *at).collect::<Vec<Vec3>>();
    let trees = of(&first, BasicShape::Cone);
    let fence = of(&first, BasicShape::Cube);
    let poles = of(&first, BasicShape::Cylinder);
    assert!(trees.len() > 100, "{} trees", trees.len());
    // Trees: off the line (8 to 60 m), spaced 3 m apart, inside the area.
    for t in &trees {
        assert!(t.y.abs() >= 7.4 && t.y.abs() <= 60.6, "a tree {} m from the line", t.y.abs());
        assert!(t.x.abs() <= 101.0 && t.y.abs() <= 101.0);
    }
    for (i, a) in trees.iter().enumerate() {
        for b in &trees[i + 1..] {
            assert!(a.truncate().distance(b.truncate()) >= 1.5, "trees too close: {a} {b}");
        }
    }
    // A fence post every 3 m on both sides, 4 m out; a pole every 50 m on one side.
    assert!((fence.len() as i32 - 2 * 67).abs() <= 4, "{} fence posts", fence.len());
    assert!(fence.iter().all(|f| (f.y.abs() - 4.0).abs() < 0.1));
    assert_eq!(poles.len(), 5, "{poles:?}");
    // On the ground.
    let ground = |x: f32, y: f32| g.world.query::<Terrain>().next().unwrap().1.ground_at(None, x, y);
    for t in trees.iter().take(20) {
        assert!((t.z - ground(t.x, t.y)).abs() < 0.05);
    }
    // Placed things aren't saved with the level; the rules are.
    let saved = serde_json::to_string(&levels::save(&g.world, &levels::registry())).unwrap();
    assert!(!saved.contains("\"Placed\"") && saved.contains("PcgGraph"));

    // The same rules and seed: the same things in the same places, with the same ids.
    g.world.get_mut::<PcgGraph>(rules).unwrap().seed = 2;
    pcg::build(&mut g.world);
    let other = placed(&g.world);
    assert_ne!(of(&other, BasicShape::Cone), trees, "another seed, other trees");
    g.world.get_mut::<PcgGraph>(rules).unwrap().seed = 1;
    pcg::build(&mut g.world);
    assert_eq!(placed(&g.world), first, "the same seed again: exactly the same");

    // Hand edits: one tree moved, one deleted; they stay that way when a rule changes.
    let mut made: Vec<(Entity, PcgMade)> = g.world.query::<PcgMade>().filter(|(e, _)| g.world.get::<Primitive>(*e).is_some_and(|p| p.shape == BasicShape::Cone)).map(|(e, m)| (e, *m)).collect();
    made.sort_by_key(|(_, m)| m.point);
    let (moved, moved_id) = (made[0].0, made[0].1.point);
    let (deleted, deleted_id) = (made[1].0, made[1].1.point);
    g.world.get_mut::<Transform>(moved).unwrap().translation = Vec3::new(1.0, 70.0, 9.0);
    g.world.despawn(deleted);
    pcg::build(&mut g.world);
    assert_eq!(g.world.get::<PcgGraph>(rules).unwrap().edits.len(), 2);
    // (the poles every 40 m instead of 50: the trees' rules don't change)
    if let Some(PcgRule::AlongTrack { spacing, .. }) = g.world.get_mut::<PcgGraph>(rules).unwrap().nodes.iter_mut().map(|n| &mut n.rule).find(|r| matches!(r, PcgRule::AlongTrack { spacing, .. } if *spacing > 40.0)) {
        *spacing = 40.0;
    }
    pcg::build(&mut g.world);
    let after = placed(&g.world);
    assert_eq!(after.get(&moved_id).map(|p| p.1), Some(Vec3::new(1.0, 70.0, 9.0)), "the moved tree stays where it was put");
    assert!(!after.contains_key(&deleted_id), "the deleted tree stays deleted");
    assert!(matches!(g.world.get::<PcgGraph>(rules).unwrap().edits[0], PcgEdit::Moved { .. } | PcgEdit::Removed { .. }));
    assert_eq!(of(&after, BasicShape::Cylinder).len(), 6, "the poles every 40 m now");
    // Half the density (the laptop's quality): about half the trees.
    g.world.get_mut::<PcgGraph>(rules).unwrap().density = 0.5;
    pcg::build(&mut g.world);
    let fewer = of(&placed(&g.world), BasicShape::Cone).len();
    assert!(fewer * 3 < trees.len() * 2 && fewer * 4 > trees.len(), "{} → {fewer}", trees.len());
    // A rule fed by a missing one, and a missing track: notes, not a crash.
    {
        let gr = g.world.get_mut::<PcgGraph>(rules).unwrap();
        gr.add(PcgRule::Spacing { spacing: 1.0 }, &[999]);
        gr.add(PcgRule::AlongTrack { track: "Branch".into(), spacing: 5.0, side: 2.0, both_sides: false }, &[]);
        let last = gr.nodes.last().unwrap().id;
        gr.add(PcgRule::Place { model: String::new(), shape: None, color: [1.0; 4] }, &[last]);
    }
    let notes = pcg::build(&mut g.world);
    assert!(notes.iter().any(|n| n.contains("Branch")), "{notes:?}");
}

#[test]
fn scatter_rules_picture_before_and_after() {
    let (w, h) = (320u32, 200u32);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    // At eye height a few metres from the thickest clump of the scattered trees (found the same way every run),
    // looking at it: the trees stand up against the ground and sky instead of being specks seen from high up.
    let (eye, look) = {
        let (mut g, _) = country();
        pcg::build(&mut g.world);
        let mut trees: Vec<Vec3> = placed(&g.world).values().filter(|(k, at)| *k == BasicShape::Cone && at.y < 0.0).map(|(_, at)| *at).collect();
        trees.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        let near = |p: Vec3, r: f32| trees.iter().filter(|b| p.truncate().distance(b.truncate()) < r).count();
        let target = trees.iter().copied().max_by_key(|a| near(*a, 8.0)).expect("scattered trees");
        let ground = |x: f32, y: f32| g.world.query::<Terrain>().next().unwrap().1.ground_at(None, x, y);
        // back from it toward the area's edge, somewhere no tree stands
        let from = [(0.0, -11.0), (-8.0, -8.0), (8.0, -8.0), (0.0, -15.0), (-11.0, 0.0), (11.0, 0.0)]
            .iter()
            .map(|(dx, dy)| Vec3::new(target.x + dx, target.y + dy, 0.0))
            .find(|p| near(*p, 2.5) == 0)
            .unwrap_or(Vec3::new(target.x, target.y - 11.0, 0.0));
        let eye = Vec3::new(from.x, from.y, ground(from.x, from.y) + 2.2);
        let to = Vec3::new(target.x, target.y, target.z + 0.6) - eye;
        let yaw = (-to.x).atan2(to.y);
        let pitch = to.z.atan2(to.truncate().length());
        (eye, Quat::from_rotation_z(yaw) * Quat::from_rotation_x(pitch))
    };
    let mut shots = Vec::new();
    for with_rules in [false, true] {
        let (mut g, rules) = country();
        if !with_rules {
            g.world.remove::<PcgGraph>(rules);
        }
        let cam = g.world.spawn_named("Camera", Transform { translation: eye, rotation: look, ..Transform::default() });
        g.world.insert(cam, View { fov: 55.0, near: 0.1, far: 1000.0 });
        let sun = g.world.spawn_named("Sun", Transform { rotation: Quat::from_rotation_x(0.6) * Quat::from_rotation_z(0.4), ..Transform::default() });
        g.world.insert(sun, SunLight::default());
        if let Some(env) = g.world.resource_mut::<Environment>() {
            env.ambient = [0.3, 0.3, 0.32];
        }
        hearth_game::resolve(&mut g.world, &mut r, std::path::Path::new("."));
        g.world.update_transforms();
        let mut scene = Scene::default();
        extract(&g.world, &mut scene);
        let img = r.render(&scene).unwrap();
        hearth_render::save_png(&dir.join(if with_rules { "pcg-after.png" } else { "pcg-before.png" }), &img, w, h).unwrap();
        shots.push(img);
    }
    let differ = shots[0].iter().zip(&shots[1]).filter(|(a, b)| a.abs_diff(**b) > 20).count();
    assert!(differ > 400, "the rules put things in the picture ({differ} values differ)");
}
