use glam::{Quat, Vec3};
use hearth_game::trees::{detail_mesh, GrownTree};
use hearth_game::{extract, Environment, Game, SunLight, View};
use hearth_render::{Renderer, Scene};
use hearth_world::Transform;

#[test]
fn trees_grow_toward_the_light_thicken_by_what_they_carry_and_can_be_pruned_and_shaped() {
    let t = GrownTree::default();
    let g = t.grow();
    assert!(g.nodes.len() > 200, "{} nodes", g.nodes.len());
    assert_eq!(t.grow(), g, "the same seed grows the same tree");
    assert_ne!(GrownTree { seed: 2, ..t.clone() }.grow(), g, "another seed, another tree");
    // Every branch at least as thick as each it carries; the trunk's foot the thickest.
    let made = t.make();
    for n in &made.nodes {
        if let Some(p) = n.parent {
            assert!(made.nodes[p].radius + 1e-6 >= n.radius);
        }
    }
    let foot = made.nodes[0].radius;
    assert!(made.nodes.iter().all(|n| n.radius <= foot + 1e-6) && foot > 0.03, "the foot is {foot} m thick");
    // Light from the east (+x): the crown grows toward it.
    let east = GrownTree { light: [1.0, 0.0, 0.4], reach_for_light: 0.8, ..t.clone() }.make();
    let up = GrownTree { light: [0.0, 0.0, 1.0], reach_for_light: 0.8, ..t.clone() }.make();
    assert!(east.leaf_middle().x > up.leaf_middle().x + 0.4, "east {} vs up {}", east.leaf_middle(), up.leaf_middle());
    // Leaning the crown (sculpting) moves it.
    let leaning = GrownTree { lean: [0.0, 2.0], ..t.clone() }.make();
    assert!(leaning.leaf_middle().y > made.leaf_middle().y + 1.0);
    // Pruning a branch by its number takes it and all it carries.
    let full = made.nodes.len();
    let branch = (1..g.nodes.len()).filter(|&i| g.nodes[i].at.z > t.trunk && g.nodes[i].parent.is_some_and(|p| g.nodes[p].at.x == 0.0 && g.nodes[p].at.y == 0.0) && (g.nodes[i].at.x != 0.0 || g.nodes[i].at.y != 0.0)).max_by_key(|&i| (0..g.nodes.len()).filter(|&j| {
        let mut k = Some(j);
        while let Some(x) = k {
            if x == i {
                return true;
            }
            k = g.nodes[x].parent;
        }
        false
    }).count()).expect("a branch off the trunk");
    let pruned = GrownTree { pruned: vec![branch as u32], ..t.clone() }.make();
    assert!(pruned.nodes.len() + 10 < full, "{full} → {}", pruned.nodes.len());
    // Pruning everything below 4 m: nothing leaves the trunk lower.
    let high = GrownTree { prune_below: 4.0, trunk: 1.0, ..t.clone() }.make();
    for n in &high.nodes {
        if let Some(p) = n.parent {
            let par = high.nodes[p].at;
            let off_trunk = (n.at.x != 0.0 || n.at.y != 0.0) && par.x == 0.0 && par.y == 0.0;
            assert!(!off_trunk || par.z >= 4.0, "a branch leaves the trunk at {}", par.z);
        }
    }
    // Twigs in the crown's shade drop off.
    let shady = GrownTree { shade_drop: 0.3, ..t.clone() }.make();
    assert!(shady.nodes.len() < made.nodes.len(), "{} nodes → {}", made.nodes.len(), shady.nodes.len());
    assert!(shady.tips() > 0);

    // Drawn: bark and leaf cards; as a detail model, far fewer triangles far away.
    let (bark, leaves) = t.meshes(&made);
    assert!(bark.indices.len() > 300 && leaves.indices.len() > 300);
    let d = hearth_detail::build(&detail_mesh(&bark)).unwrap();
    let near = d.triangles(&d.cut(0.0)).len();
    let far = d.triangles(&d.cut(f32::MAX)).len();
    // (each branch segment is its own short tube, so the bark can't get much simpler yet: welded tubes are next)
    assert!(far <= near && !d.clusters.is_empty(), "detail: {near} triangles near, {far} far");
    // Saved for the foliage painter: a model with bark and leaves.
    let path = std::env::temp_dir().join(format!("hearth-tree-{}.glb", std::process::id()));
    hearth_game::trees::save_model(&t, &path).unwrap();
    let file = hearth_assets::load(&path).unwrap();
    assert_eq!(file.materials.len(), 2);
    let _ = std::fs::remove_file(&path);
    // Bushes and firs too.
    assert!(GrownTree::bush().make().nodes.len() > 50 && GrownTree::fir().make().nodes.len() > 100);
}

#[test]
fn a_grown_tree_picture_before_and_after_light_pruning_and_lean() {
    let (w, h) = (256u32, 256u32);
    let Ok(mut r) = Renderer::headless(w, h) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let mut shots = Vec::new();
    for (name, tree) in [("trees-before.png", GrownTree::default()), ("trees-after.png", GrownTree { light: [1.0, 0.0, 0.5], reach_for_light: 0.8, prune_below: 4.0, lean: [1.0, 0.0], detail: true, ..GrownTree::default() })] {
        let mut g = Game::new("trees");
        let e = g.world.spawn_named("Tree", Transform::default());
        g.world.insert(e, tree);
        let cam = g.world.spawn_named("Camera", Transform { translation: Vec3::new(0.0, -16.0, 5.0), rotation: Quat::from_rotation_x(0.05), ..Transform::default() });
        g.world.insert(cam, View { fov: 50.0, near: 0.1, far: 200.0 });
        let sun = g.world.spawn_named("Sun", Transform { rotation: Quat::from_rotation_x(0.6) * Quat::from_rotation_z(0.5), ..Transform::default() });
        g.world.insert(sun, SunLight::default());
        if let Some(env) = g.world.resource_mut::<Environment>() {
            env.ambient = [0.35, 0.35, 0.38];
        }
        let notes = hearth_game::resolve(&mut g.world, &mut r, std::path::Path::new("."));
        assert!(!notes.iter().any(|n| n.contains("tree")), "{notes:?}");
        g.world.update_transforms();
        let mut scene = Scene::default();
        extract(&g.world, &mut scene);
        let img = r.render(&scene).unwrap();
        hearth_render::save_png(&dir.join(name), &img, w, h).unwrap();
        shots.push(img);
    }
    let differ = shots[0].iter().zip(&shots[1]).filter(|(a, b)| a.abs_diff(**b) > 20).count();
    assert!(differ > shots[0].len() / 30, "light, pruning and lean change the tree ({differ} values differ)");
}
