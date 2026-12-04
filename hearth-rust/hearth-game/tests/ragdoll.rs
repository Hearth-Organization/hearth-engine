use glam::Vec3;
use hearth_game::ragdoll::{bones, parts, Ragdoll};
use hearth_game::{spawn_model, Animator, Game};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_world::{GlobalTransform, Transform};

#[test]
fn a_ragdolled_leg_falls_over_in_one_piece_and_the_animation_takes_back_over() {
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let file = hearth_assets::from_bytes(&hearth_assets::sample_skinned_gltf()).unwrap();
    let mut g = Game::new("ragdoll");
    let floor = g.world.spawn_named("Floor", Transform::at(Vec3::new(0.0, 0.0, -0.5)));
    g.world.insert(floor, Body::Fixed);
    g.world.insert(floor, Shape::new(ShapeKind::Box { half: Vec3::new(10.0, 10.0, 0.5) }));
    let (leg, _) = spawn_model(&mut g.world, &mut r, &file, "Leg", Transform::default()).unwrap();
    g.world.insert(leg, Animator { looping: true, ..Animator::play("Bend") });
    g.tick(1.0 / 60.0);
    let bone = bones(&g.world, leg);
    assert_eq!(bone.len(), 2, "hip and knee");
    let at = |g: &Game, e| g.world.get::<GlobalTransform>(e).unwrap().0.w_axis.truncate();

    g.world.insert(leg, Ragdoll { active: true, ..Ragdoll::default() });
    g.world.get_mut::<Animator>(leg).unwrap().time = 0.0;
    g.tick(1.0 / 60.0);
    let capsules = parts(&g.world, leg);
    assert_eq!(capsules.len(), 2, "a capsule for each bone");
    g.tick(1.0 / 60.0);
    g.physics.push(capsules[1], Vec3::new(0.02, 0.0, 0.0));
    for _ in 0..240 {
        g.tick(1.0 / 60.0);
    }
    let (hip, knee) = (at(&g, bone[0]), at(&g, bone[1]));
    assert!(knee.z < 0.5, "the leg fell over: the knee is {knee}");
    assert!((knee.distance(hip) - 1.0).abs() < 0.1, "still in one piece: the knee is a bone's length from the hip ({})", knee.distance(hip));
    let held = g.world.get::<Animator>(leg).unwrap().time;
    assert_eq!(held, 0.0, "the animation waited while physics had the body");

    // Switched off: the capsules go and the animation drives the bones again.
    g.world.get_mut::<Ragdoll>(leg).unwrap().active = false;
    g.tick(1.0 / 60.0);
    assert!(parts(&g.world, leg).is_empty() && g.world.query::<hearth_game::ragdoll::RagdollPart>().next().is_none());
    let t0 = g.world.get::<Animator>(leg).unwrap().time;
    g.tick(0.1);
    assert!(g.world.get::<Animator>(leg).unwrap().time > t0, "the animation plays again");
}
