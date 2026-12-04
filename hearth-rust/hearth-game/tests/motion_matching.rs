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
