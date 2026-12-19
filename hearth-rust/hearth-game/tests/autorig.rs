//! Mesh to rigged character: a model with no skeleton gets the humanoid one and its skin weights
//! (`hearth_game::autorig`).

use glam::{Quat, Vec3};
use hearth_game::autorig::{auto_rig, find_joints, legs_hidden};
use hearth_game::{extract, spawn_model, Game, ModelNodes};
use hearth_render::{Renderer, Scene};
use hearth_world::Transform;

/// The character maker's girl with her skeleton taken away (as a Tripo model comes), and where her joints really are.
fn unrigged() -> (hearth_assets::ModelFile, Vec<(String, Vec3)>, f32) {
    let ch = hearth_charmaker::make(&hearth_charmaker::Settings::default());
    let mut file = hearth_assets::from_bytes(&hearth_charmaker::vrm::save(&ch, "autorig test")).unwrap();
    let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let world = hearth_game::vrm::world_matrices(&file, &rest);
    let truth: Vec<(String, Vec3)> = file.humanoid.iter().map(|(n, i)| (n.clone(), world[*i].w_axis.truncate())).collect();
    let tall = truth.iter().map(|(_, p)| p.y).fold(0.0f32, f32::max);
    // Her body and shoes only: a skirt hides where the legs meet (rigging clothed models finds the crotch at the
    // hem; see the module's notes).
    let keep: Vec<bool> = file.materials.iter().map(|m| m.name == "Skin" || m.name == "Shoes").collect();
    for mesh in &mut file.meshes {
        let parts = std::mem::take(&mut mesh.parts);
        mesh.morphs.clear();
        for (p, mat) in parts {
            if mat.is_none_or(|i| keep.get(i).copied().unwrap_or(true)) {
                mesh.parts.push((p, mat));
                mesh.morphs.push(Vec::new());
            }
        }
    }
    file.skins.clear();
    file.humanoid.clear();
    for n in &mut file.nodes {
        n.skin = None;
    }
    (file, truth, tall)
}

/// The same body in a long skirt down to near her ankles (a cone of cloth from just above the hips to 12% of her
/// height), as a dressed Tripo or Forge model comes: the skirt hides where her legs meet.
fn in_a_long_skirt() -> (hearth_assets::ModelFile, Vec<(String, Vec3)>, f32) {
    let (mut file, truth, tall) = unrigged();
    let hips = truth.iter().find(|(n, _)| n == "hips").unwrap().1;
    let (top, hem) = (hips.y + tall * 0.04, tall * 0.12);
    let (sides, rings) = (24u32, 24u32);
    let mut skirt = hearth_render::MeshData::default();
    for r in 0..rings {
        let f = r as f32 / (rings - 1) as f32;
        let y = top + (hem - top) * f;
        let radius = tall * (0.11 + 0.09 * f);
        for k in 0..sides {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            skirt.vertices.push(hearth_render::Vertex { pos: (Vec3::new(hips.x, y, hips.z) + dir * radius).to_array(), normal: dir.to_array(), uv: [k as f32 / sides as f32, f] });
        }
    }
    for r in 0..rings - 1 {
        for k in 0..sides {
            let (a, b) = (r * sides + k, r * sides + (k + 1) % sides);
            skirt.indices.extend_from_slice(&[a, b, a + sides, b, b + sides, a + sides]);
        }
    }
    file.meshes.push(hearth_assets::MeshAsset { name: "Skirt".into(), parts: vec![(skirt, None)], morphs: vec![Vec::new()] });
    file.nodes.push(hearth_assets::NodeAsset { name: "Skirt".into(), translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(file.meshes.len() - 1), skin: None, light: None, children: Vec::new() });
    file.roots.push(file.nodes.len() - 1);
    (file, truth, tall)
}

#[test]
fn a_long_skirt_hiding_the_legs_puts_the_hips_by_proportion_not_at_its_hem() {
    let (bare, _, _) = unrigged();
    let (dressed, truth, tall) = in_a_long_skirt();
    let points = |f: &hearth_assets::ModelFile| {
        let rest: Vec<Quat> = f.nodes.iter().map(|n| n.rotation).collect();
        let world = hearth_game::vrm::world_matrices(f, &rest);
        let mut out = Vec::new();
        for (n, node) in f.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh.and_then(|m| f.meshes.get(m)) else { continue };
            for (part, _) in &mesh.parts {
                out.extend(part.vertices.iter().map(|v| world[n].transform_point3(Vec3::from(v.pos))));
            }
        }
        out
    };
    assert!(!legs_hidden(&points(&bare)), "bare legs aren't hidden");
    assert!(legs_hidden(&points(&dressed)), "the long skirt hides where the legs meet");
    let (rigged, joints) = auto_rig(&dressed).unwrap();
    let found = |n: &str| joints.iter().find(|(k, _)| *k == n).unwrap().1;
    let real = |n: &str| truth.iter().find(|(k, _)| k == n).unwrap().1;
    // The hips where they really are (within 4% of her height), nowhere near the hem; the legs from them.
    let hips = found("hips");
    assert!((hips.y - real("hips").y).abs() < tall * 0.04, "hips at {:.2} m, really {:.2} m (the hem is at {:.2} m)", hips.y, real("hips").y, tall * 0.12);
    for leg in ["leftUpperLeg", "rightUpperLeg", "leftLowerLeg", "leftFoot", "rightFoot"] {
        assert!(found(leg).distance(real(leg)) < tall * 0.08, "{leg}: found {:?}, really {:?}", found(leg), real(leg));
    }
    assert!(found("leftUpperLeg").x > hips.x && found("rightUpperLeg").x < hips.x, "each leg on its own side");
    // Said in the rigged model's notes.
    assert!(rigged.notes.iter().any(|n| n.contains("clothing hides")), "{:?}", rigged.notes);
}

#[test]
fn a_model_without_a_skeleton_gets_one_where_its_joints_really_are() {
    let (file, truth, tall) = unrigged();
    let (rigged, joints) = auto_rig(&file).unwrap();
    for name in ["hips", "neck", "leftUpperArm", "leftLowerArm", "leftHand", "rightHand", "leftUpperLeg", "leftLowerLeg", "leftFoot", "rightLowerLeg"] {
        let found = joints.iter().find(|(n, _)| *n == name).unwrap().1;
        let real = truth.iter().find(|(n, _)| n == name).unwrap().1;
        assert!(found.distance(real) < tall * 0.09, "{name}: found {found:?}, really {real:?} ({:.0}% of her height off)", found.distance(real) / tall * 100.0);
    }
    // A skin, the humanoid map, and every vertex bound, its weights adding up, never to the other side's limbs.
    assert_eq!(rigged.skins.len(), 1);
    assert!(rigged.humanoid.iter().any(|(n, _)| n == "leftHand"));
    let cx = joints[0].1.x;
    let names: Vec<&str> = rigged.humanoid.iter().map(|(n, _)| n.as_str()).collect();
    for (part, _) in &rigged.meshes[0].parts {
        assert_eq!(part.joints.len(), part.vertices.len());
        for ((v, j), w) in part.vertices.iter().zip(&part.joints).zip(&part.weights) {
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-3);
            if v.pos[0] - cx > tall * 0.05 {
                for (k, wk) in j.iter().zip(w) {
                    assert!(*wk < 1e-6 || !names[*k as usize].starts_with("right"), "a left-side vertex bound to {}", names[*k as usize]);
                }
            }
        }
    }
    // Already rigged: said, not redone.
    let Err(again) = auto_rig(&rigged) else { panic!("a rigged model is refused") };
    assert!(again.contains("already has a skeleton"));
    assert!(find_joints(&[Vec3::ZERO; 10]).is_err(), "too few points is said");
}

#[test]
fn the_rigged_model_bends_with_its_new_bones_and_is_drawn() {
    let (w, h) = (320, 320);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let (file, _, tall) = unrigged();
    let (rigged, _) = auto_rig(&file).unwrap();
    let mut g = Game::new("autorig");
    let (body, _) = spawn_model(&mut g.world, &mut r, &rigged, "Rigged", Transform::default()).unwrap();
    let node = |n: &str| rigged.humanoid.iter().find(|(k, _)| k == n).unwrap().1;
    let ent = |g: &Game, n: &str| g.world.get::<ModelNodes>(body).unwrap().nodes[node(n)].unwrap();
    g.tick(0.0);
    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    // The left hand's farthest corner, bent by its bones: arms down turns it from out at the side to low.
    let tip = |scene: &Scene| {
        let s = &scene.skinned[0];
        rigged.meshes[0]
            .parts
            .iter()
            .flat_map(|(part, _)| part.vertices.iter().zip(&part.joints).zip(&part.weights))
            .map(|((v, j), wt)| {
                let p = Vec3::from(v.pos);
                let moved: Vec3 = j.iter().zip(wt).map(|(k, x)| s.bones[*k as usize].transform_point3(p) * *x).sum();
                s.object.transform.transform_point3(moved)
            })
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap()
    };
    let before = tip(&scene);
    for (arm, turn) in [("leftUpperArm", -1.2f32), ("rightUpperArm", 1.2)] {
        let e = ent(&g, arm);
        g.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_z(turn);
    }
    let knee = ent(&g, "rightUpperLeg");
    g.world.get_mut::<Transform>(knee).unwrap().rotation = Quat::from_rotation_x(-0.9);
    g.tick(0.0);
    extract(&g.world, &mut scene);
    let after = tip(&scene);
    assert!(after.x < before.x - tall * 0.15, "the arm came down: the farthest point out moved in from {} to {}", before.x, after.x);
    scene.camera = hearth_render::Camera { eye: Vec3::new(1.4, -2.6, 1.1), target: Vec3::new(0.0, 0.0, 0.8), up: Vec3::Z, fov: 45.0, near: 0.05, far: 50.0 };
    scene.sun = Some(hearth_render::Sun { direction: Vec3::new(-0.3, 0.6, -1.0).normalize(), color: [1.0, 0.97, 0.92], intensity: 2.4 });
    scene.ambient = [0.35, 0.37, 0.42];
    scene.clear = [0.5, 0.62, 0.8, 1.0];
    let img = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    hearth_render::save_png(&dir.join("autorig-posed.png"), &img, w, h).unwrap();
}
