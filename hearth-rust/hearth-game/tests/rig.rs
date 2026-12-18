//! A Control Rig on an anime character: the whole body reaching for a point with its feet planted, the head
//! turned to look at it (`hearth_game::rig`).

use glam::Vec3;
use hearth_game::rig::{ControlRig, RigStep, RigValue};
use hearth_game::{extract, spawn_model, Game, ModelNodes};
use hearth_render::{Renderer, Scene};
use hearth_world::{GlobalTransform, Transform};

#[test]
fn a_girl_reaches_down_for_a_point_with_her_whole_body_and_looks_at_it() {
    let (w, h) = (320, 320);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let ch = hearth_charmaker::make(&hearth_charmaker::Settings::default());
    let file = hearth_assets::from_bytes(&hearth_charmaker::vrm::save(&ch, "rig test")).unwrap();
    let mut g = Game::new("rig");
    let (girl, _) = spawn_model(&mut g.world, &mut r, &file, "Girl", Transform::default()).unwrap();
    g.tick(0.0);
    let node = |n: &str| file.humanoid.iter().find(|(k, _)| k == n).map(|(_, i)| *i).unwrap();
    let ent = |g: &Game, n: &str| g.world.get::<ModelNodes>(girl).unwrap().nodes[node(n)].unwrap();
    let at = |g: &Game, n: &str| g.world.get::<GlobalTransform>(ent(g, n)).unwrap().0.w_axis.truncate();
    let (left_foot, right_foot, hips_before) = (at(&g, "leftFoot"), at(&g, "rightFoot"), at(&g, "hips"));
    // A point low and in front, off to her left: further than her arm reaches standing straight.
    let shoulder = at(&g, "leftUpperArm");
    let target = Vec3::new(shoulder.x + 0.25, shoulder.y - 0.35, hips_before.z * 0.55);
    let mut rig = ControlRig::for_humanoid(&file);
    assert!(rig.bones.len() >= 16, "the humanoid's bones: {}", rig.bones.len());
    rig.steps = vec![
        RigStep::Reach { bone: "leftHand".into(), at: RigValue::Value("pick up".into()), weight: 1.0 },
        RigStep::Reach { bone: "leftFoot".into(), at: RigValue::Fixed(left_foot), weight: 1.0 },
        RigStep::Reach { bone: "rightFoot".into(), at: RigValue::Fixed(right_foot), weight: 1.0 },
        RigStep::FullBody { iterations: 16, hips: 0.8 },
        RigStep::LookAt { bone: "head".into(), at: RigValue::Value("pick up".into()), forward: Vec3::Z, limit: 50.0 },
        RigStep::Reach { bone: "tail".into(), at: RigValue::Fixed(Vec3::ZERO), weight: 1.0 },
    ];
    rig.values.insert("pick up".into(), target);
    g.world.insert(girl, rig);
    for _ in 0..3 {
        g.tick(1.0 / 60.0);
    }
    let hand = at(&g, "leftHand");
    assert!(hand.distance(target) < 0.06, "the hand reaches: {} m off ({hand:?} for {target:?})", hand.distance(target));
    assert!(at(&g, "leftFoot").distance(left_foot) < 0.04 && at(&g, "rightFoot").distance(right_foot) < 0.04, "the feet stay planted");
    assert!(at(&g, "hips").z < hips_before.z - 0.03, "the hips come down to reach low");
    let notes = g.world.get::<ControlRig>(girl).unwrap().notes.clone();
    assert!(notes.iter().any(|n| n.contains("tail")), "a bone she doesn't have is said: {notes:?}");
    // The head turned toward it: its glTF forward (+z, the face) points more at the target than before.
    let head = g.world.get::<GlobalTransform>(ent(&g, "head")).unwrap().0;
    let face = head.transform_vector3(Vec3::Z).normalize();
    assert!(face.dot((target - head.w_axis.truncate()).normalize()) > 0.5, "she looks at it: {face:?}");
    // The rig starts from the animation each frame: running again lands in the same place (no drift).
    for _ in 0..10 {
        g.tick(1.0 / 60.0);
    }
    assert!(at(&g, "leftHand").distance(hand) < 0.01, "steady, frame after frame");

    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    let ball = r.add_mesh(&hearth_render::shapes::sphere(8, 12)).unwrap();
    scene.objects.push(hearth_render::Object { mesh: ball, transform: glam::Mat4::from_scale_rotation_translation(Vec3::splat(0.06), glam::Quat::IDENTITY, target), material: hearth_render::Material { color: [0.9, 0.7, 0.1, 1.0], ..Default::default() } });
    scene.camera = hearth_render::Camera { eye: Vec3::new(1.8, -2.2, 1.1), target: Vec3::new(0.1, 0.0, 0.7), up: Vec3::Z, fov: 45.0, near: 0.05, far: 50.0 };
    scene.sun = Some(hearth_render::Sun { direction: Vec3::new(-0.3, 0.6, -1.0).normalize(), color: [1.0, 0.97, 0.92], intensity: 2.4 });
    scene.ambient = [0.35, 0.37, 0.42];
    scene.clear = [0.5, 0.62, 0.8, 1.0];
    let img = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    hearth_render::save_png(&dir.join("rig-reach.png"), &img, w, h).unwrap();
}
