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
    // Pruning below 2.5 m: every fork lower than that keeps only its main way on (the crown starts higher), and the
    // tree is still there.
    let high = GrownTree { prune_below: 2.5, trunk: 1.0, ..t.clone() }.make();
    let tall = GrownTree { trunk: 1.0, ..t.clone() }.make();
    let mut kids = vec![0u32; high.nodes.len()];
    for n in &high.nodes {
        if let Some(p) = n.parent {
            kids[p] += 1;
        }
    }
    for (i, n) in high.nodes.iter().enumerate() {
        assert!(n.at.z >= 2.5 || kids[i] <= 1, "a side branch forks off at {} m", n.at.z);
    }
    assert!(high.nodes.len() < tall.nodes.len() && high.nodes.len() > 30, "{} → {} nodes", tall.nodes.len(), high.nodes.len());
    assert!(high.leaf_middle().z > tall.leaf_middle().z, "the crown is raised: leaves at {} m, were {} m", high.leaf_middle().z, tall.leaf_middle().z);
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
    // The bark is welded (one tube a branch, rings shared at the joints, tips closed): no open edges but the
    // branches' bases, so far away it simplifies.
    println!("::notice title=Tree bark detail::{near} triangles near, {far} far");
    assert!(!d.clusters.is_empty() && far * 4 < near * 3, "detail: {near} triangles near, {far} far (should be at least a quarter fewer)");
    let open_edges = {
        let mut uses: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
        for tri in bark.indices.chunks(3) {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                *uses.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        uses.values().filter(|n| **n == 1).count()
    };
    // Open edges only round each branch's base ring (a tube of separate segments had two rings a segment).
    let segments = made.nodes.len() - 1;
    assert!(open_edges * 2 < segments * 3, "{open_edges} open edges for {segments} segments: the tubes aren't welded");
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
    for (name, tree) in [("trees-before.png", GrownTree::default()), ("trees-after.png", GrownTree { light: [1.0, 0.0, 0.5], reach_for_light: 0.8, prune_below: GrownTree::default().trunk + 1.0, lean: [1.0, 0.0], detail: true, ..GrownTree::default() })] {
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
    // The pruned tree still has its crown: plenty of leaf-green in the picture (the old 4 m cut took all of it).
    let green = |img: &[u8]| img.chunks(4).filter(|p| p[1] as i32 > p[0] as i32 + 25 && p[1] as i32 > p[2] as i32 + 10).count();
    assert!(green(&shots[1]) * 3 > green(&shots[0]), "the pruned tree keeps its crown ({} green pixels, {} unpruned)", green(&shots[1]), green(&shots[0]));
    let differ = shots[0].iter().zip(&shots[1]).filter(|(a, b)| a.abs_diff(**b) > 20).count();
    assert!(differ > shots[0].len() / 30, "light, pruning and lean change the tree ({differ} values differ)");
}
