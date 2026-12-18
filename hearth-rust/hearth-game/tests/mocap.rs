//! Markerless motion capture and live motion: landmarks to a character's pose and face, and a pose streamed in over
//! VMC (`hearth_game::mocap`, `hearth_game::vmc`).

use glam::{Quat, Vec3};
use hearth_game::mocap::{mp, solve_body, solve_face, FaceLandmarks};
use hearth_game::vmc::{LiveLink, LiveSockets, VmcSender};
use hearth_game::{extract, spawn_model, Game, ModelNodes};
use hearth_world::Transform;

fn girl() -> hearth_assets::ModelFile {
    let ch = hearth_charmaker::make(&hearth_charmaker::Settings::default());
    hearth_assets::from_bytes(&hearth_charmaker::vrm::save(&ch, "mocap test")).unwrap()
}

/// Landmarks where her own joints are at rest (as a tracker would see her standing in a T-pose).
fn landmarks(file: &hearth_assets::ModelFile) -> Vec<Vec3> {
    let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let world = hearth_game::vrm::world_matrices(file, &rest);
    let at = |n: &str| world[file.humanoid.iter().find(|(k, _)| k == n).unwrap().1].w_axis.truncate();
    let mut lm = vec![Vec3::NAN; 33];
    for (i, n) in [(mp::LEFT_SHOULDER, "leftUpperArm"), (mp::RIGHT_SHOULDER, "rightUpperArm"), (mp::LEFT_ELBOW, "leftLowerArm"), (mp::RIGHT_ELBOW, "rightLowerArm"), (mp::LEFT_WRIST, "leftHand"), (mp::RIGHT_WRIST, "rightHand"), (mp::LEFT_HIP, "leftUpperLeg"), (mp::RIGHT_HIP, "rightUpperLeg"), (mp::LEFT_KNEE, "leftLowerLeg"), (mp::RIGHT_KNEE, "rightLowerLeg"), (mp::LEFT_ANKLE, "leftFoot"), (mp::RIGHT_ANKLE, "rightFoot")] {
        lm[i] = at(n);
    }
    lm
}

fn direction(file: &hearth_assets::ModelFile, locals: &[Quat], from: &str, to: &str) -> Vec3 {
    let world = hearth_game::vrm::world_matrices(file, locals);
    let at = |n: &str| world[file.humanoid.iter().find(|(k, _)| k == n).unwrap().1].w_axis.truncate();
    (at(to) - at(from)).normalize()
}

#[test]
fn landmarks_pose_the_body_and_the_face() {
    let file = girl();
    let rest: Vec<Quat> = file.nodes.iter().map(|n| n.rotation).collect();
    let mut lm = landmarks(&file);
    let still = solve_body(&file, &rest, &lm);
    let a = direction(&file, &rest, "leftUpperArm", "leftLowerArm");
    assert!(direction(&file, &still, "leftUpperArm", "leftLowerArm").angle_between(a) < 0.02, "standing as she stands: nothing turns");
    // The left arm down at her side, the right forearm raised (a wave).
    let s = lm[mp::LEFT_SHOULDER];
    lm[mp::LEFT_ELBOW] = s + Vec3::new(0.03, -0.26, 0.0);
    lm[mp::LEFT_WRIST] = s + Vec3::new(0.05, -0.5, 0.02);
    let e = lm[mp::RIGHT_ELBOW];
    lm[mp::RIGHT_WRIST] = e + Vec3::new(0.0, 0.24, 0.03);
    let posed = solve_body(&file, &rest, &lm);
    let want = (lm[mp::LEFT_ELBOW] - s).normalize();
    assert!(direction(&file, &posed, "leftUpperArm", "leftLowerArm").angle_between(want) < 0.05, "the upper arm follows its landmarks");
    let fore = (lm[mp::RIGHT_WRIST] - e).normalize();
    assert!(direction(&file, &posed, "rightLowerArm", "rightHand").angle_between(fore) < 0.05, "the forearm too");
    // Face: the left eye shut, the right open, the mouth open in a smile.
    let eye = |open: f32| [Vec3::new(0.0, open * 0.5, 0.0), Vec3::new(0.0, -open * 0.5, 0.0), Vec3::new(-0.015, 0.0, 0.0), Vec3::new(0.015, 0.0, 0.0)];
    let face = FaceLandmarks { left_eye: eye(0.0005), right_eye: eye(0.009), mouth: [Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, -0.02, 0.0), Vec3::new(-0.025, 0.002, 0.0), Vec3::new(0.025, 0.002, 0.0)] };
    let shapes = solve_face(&face);
    let get = |n: &str| shapes.iter().find(|(k, _)| k == n).unwrap().1;
    assert!(get("blinkLeft") > 0.95 && get("blinkRight") < 0.05, "{shapes:?}");
    assert!(get("aa") > 0.5 && get("happy") > 0.3, "{shapes:?}");

    // Drawn, posed from the landmarks.
    let Ok(mut r) = hearth_render::Renderer::headless(280, 320) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let mut g = Game::new("mocap");
    let (body, _) = spawn_model(&mut g.world, &mut r, &file, "Girl", Transform::default()).unwrap();
    let nodes = g.world.get::<ModelNodes>(body).unwrap().clone();
    for (i, q) in posed.iter().enumerate() {
        if let Some(Some(ent)) = nodes.nodes.get(i) {
            g.world.get_mut::<Transform>(*ent).unwrap().rotation = *q;
        }
    }
    g.tick(0.0);
    let mut scene = hearth_render::Scene::default();
    extract(&g.world, &mut scene);
    scene.camera = hearth_render::Camera { eye: Vec3::new(0.8, -2.6, 1.0), target: Vec3::new(0.0, 0.0, 0.85), up: Vec3::Z, fov: 45.0, near: 0.05, far: 50.0 };
    scene.sun = Some(hearth_render::Sun { direction: Vec3::new(-0.3, 0.6, -1.0).normalize(), color: [1.0, 0.97, 0.92], intensity: 2.4 });
    scene.ambient = [0.35, 0.37, 0.42];
    scene.clear = [0.5, 0.62, 0.8, 1.0];
    let img = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    hearth_render::save_png(&dir.join("mocap-pose.png"), &img, 280, 320).unwrap();
}

#[test]
fn a_pose_streamed_in_over_vmc_turns_her_bones() {
    let Ok(mut r) = hearth_render::Renderer::headless(64, 64) else {
        assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics");
        return;
    };
    let file = girl();
    let mut g = Game::new("live");
    let (body, _) = spawn_model(&mut g.world, &mut r, &file, "Girl", Transform::default()).unwrap();
    let rig = hearth_game::vmc::humanoid_bones(&file);
    g.world.insert(body, LiveLink { port: 0, bones: rig, ..LiveLink::default() });
    g.tick(1.0 / 60.0);
    let status = g.world.get::<LiveLink>(body).unwrap().status.clone();
    assert!(status.contains("listening"), "{status}");
    let port = g.world.resource::<LiveSockets>().unwrap().0[&body].port();
    let q = Quat::from_rotation_z(-1.1);
    let tx = VmcSender::new(&format!("127.0.0.1:{port}")).unwrap();
    tx.send((Vec3::ZERO, Quat::IDENTITY), &[("LeftUpperArm".into(), Vec3::ZERO, q)], &[]).unwrap();
    let arm = g.world.get::<ModelNodes>(body).unwrap().nodes[file.humanoid.iter().find(|(k, _)| k == "leftUpperArm").unwrap().1].unwrap();
    let mut turned = false;
    for _ in 0..50 {
        g.tick(1.0 / 60.0);
        if g.world.get::<Transform>(arm).unwrap().rotation.abs_diff_eq(q, 1e-4) {
            turned = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(turned, "the arm takes the streamed turn");
    assert!(g.world.get::<LiveLink>(body).unwrap().status.starts_with("live"), "and says it's live");
}
