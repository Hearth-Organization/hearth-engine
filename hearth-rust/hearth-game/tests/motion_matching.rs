use std::sync::Arc;

use glam::Vec3;
use hearth_assets::{AnimationAsset, Channel, Property};
use hearth_game::motion_matching::{MotionMatching, Moments};
use hearth_game::{spawn_model, Animator, Game, ModelNodes};
use hearth_world::Transform;

#[test]
fn the_moment_that_matches_how_the_player_moves_is_played() {
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let file = hearth_assets::from_bytes(&hearth_assets::sample_skinned_gltf()).unwrap();
    let mut g = Game::new("matching");
    let (leg, _) = spawn_model(&mut g.world, &mut r, &file, "Leg", Transform::default()).unwrap();
    // The hip travelling along the file's z at 0, 2 and 4 metres a second.
    let travel = |name: &str, speed: f32| AnimationAsset {
        name: name.into(),
        length: 1.0,
        channels: vec![Channel { node: 1, property: Property::Translation, times: vec![0.0, 1.0], values: vec![[0.0; 4], [0.0, 0.0, speed, 0.0]], step: false }],
    };
    g.world.get_mut::<ModelNodes>(leg).unwrap().clips = Arc::new(vec![travel("Idle", 0.0), travel("Walk", 2.0), travel("Run", 4.0)]);
    g.world.insert(leg, Animator::play("Idle"));
    g.world.insert(leg, MotionMatching::default());
    g.tick(1.0 / 60.0);
    // Every moment described: the walk's speed is 2, the run's 4, standing 0.
    let moments = g.world.get::<Moments>(leg).expect("described").0.clone();
    let speed = |clip: &str| moments.iter().filter(|m| m.clip == clip).map(|m| m.velocity.length()).sum::<f32>() / moments.iter().filter(|m| m.clip == clip).count() as f32;
    assert!((speed("Walk") - 2.0).abs() < 0.05 && (speed("Run") - 4.0).abs() < 0.05 && speed("Idle") < 0.01, "{} {} {}", speed("Walk"), speed("Run"), speed("Idle"));
    let forward = moments.iter().find(|m| m.clip == "Walk").unwrap().velocity.normalize();
    assert!(forward.z.abs() < 1e-3, "matched across the ground");
    // The player pushes forward gently, then hard, then lets go.
    for (want, clip) in [(forward * 2.0, "Walk"), (forward * 4.0, "Run"), (Vec3::ZERO, "Idle"), (forward * 1.8, "Walk")] {
        g.world.get_mut::<MotionMatching>(leg).unwrap().want = want;
        for _ in 0..12 {
            g.tick(1.0 / 60.0);
        }
        assert_eq!(g.world.get::<Animator>(leg).unwrap().clip, clip, "wanting {want}");
    }
}

#[test]
fn turning_and_strafing_are_picked_by_where_the_body_will_go_and_face() {
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let file = hearth_assets::from_bytes(&hearth_assets::sample_skinned_gltf()).unwrap();
    let mut g = Game::new("matching turns");
    let (leg, _) = spawn_model(&mut g.world, &mut r, &file, "Leg", Transform::default()).unwrap();
    let travel = |x: f32, z: f32| Channel { node: 1, property: Property::Translation, times: vec![0.0, 1.0], values: vec![[0.0; 4], [x, 0.0, z, 0.0]], step: false };
    let turn = |deg: f32| Channel { node: 1, property: Property::Rotation, times: vec![0.0, 1.0], values: vec![glam::Quat::IDENTITY.to_array(), glam::Quat::from_rotation_y(deg.to_radians()).to_array()], step: false };
    let clips = vec![
        AnimationAsset { name: "Idle".into(), length: 1.0, channels: vec![travel(0.0, 0.0)] },
        AnimationAsset { name: "Walk".into(), length: 1.0, channels: vec![travel(0.0, 2.0)] },
        // Walking off to the side while turning to face it, and strafing to the side still facing ahead.
        AnimationAsset { name: "Turn".into(), length: 1.0, channels: vec![travel(2.0, 0.0), turn(90.0)] },
        AnimationAsset { name: "Strafe".into(), length: 1.0, channels: vec![travel(2.0, 0.0)] },
    ];
    g.world.get_mut::<ModelNodes>(leg).unwrap().clips = Arc::new(clips);
    g.world.insert(leg, Animator::play("Idle"));
    g.world.insert(leg, MotionMatching::default());
    g.tick(1.0 / 60.0);
    let moments = g.world.get::<Moments>(leg).unwrap().0.clone();
    let side = moments.iter().find(|m| m.clip == "Turn").unwrap().velocity.normalize();
    let ahead = moments.iter().find(|m| m.clip == "Walk").unwrap().velocity.normalize();
    assert!(side.dot(ahead).abs() < 1e-3, "the turn goes off square to the walk");
    let turned = moments.iter().filter(|m| m.clip == "Turn").map(|m| m.facing_ahead[2]).next().unwrap();
    assert!(turned.dot(side) > 0.2, "and turns to face where it goes: {turned:?}");
    let feet_found = moments[0].feet.len();
    assert_eq!(feet_found, 0, "the sample leg has no feet: matched without them");
    // To the side, facing that way: the turn. To the side, facing ahead (strafing): the strafe. Ahead: the walk.
    for (want, facing, clip) in [(side * 2.0, None, "Turn"), (Vec3::ZERO, None, "Idle"), (side * 2.0, Some(ahead), "Strafe"), (ahead * 2.0, None, "Walk")] {
        {
            let mm = g.world.get_mut::<MotionMatching>(leg).unwrap();
            mm.want = want;
            mm.facing = facing;
        }
        for _ in 0..30 {
            g.tick(1.0 / 60.0);
        }
        assert_eq!(g.world.get::<Animator>(leg).unwrap().clip, clip, "wanting {want} facing {facing:?}");
        let predicted = g.world.get::<MotionMatching>(leg).unwrap().predicted;
        if want.length() > 0.0 {
            assert!(predicted[2].dot(want) > 0.0, "the predicted path heads where it's wanted");
        }
    }
}
