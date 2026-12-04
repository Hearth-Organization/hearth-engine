use std::sync::Arc;

use glam::{Quat, Vec3};
use hearth_assets::{AnimationAsset, Channel, Property};
use hearth_game::animation::{BlendSpace, TwoBoneIk};
use hearth_game::ragdoll::bones;
use hearth_game::{spawn_model, Animator, Game, ModelNodes};
use hearth_world::{GlobalTransform, Transform};

/// The sample leg (a hip and a knee one up), with clips made here: the knee straight, the knee bent a quarter
/// (glTF's z, so the leg's top goes to -x), and the hip walking 2 along glTF's z each second.
fn leg() -> Option<(Game, hearth_world::Entity)> {
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return None;
        }
    };
    let file = hearth_assets::from_bytes(&hearth_assets::sample_skinned_gltf()).unwrap();
    let mut g = Game::new("anim");
    let (leg, _) = spawn_model(&mut g.world, &mut r, &file, "Leg", Transform::default()).unwrap();
    let turn = |q: Quat| Channel { node: 2, property: Property::Rotation, times: vec![0.0, 1.0], values: vec![q.to_array(), q.to_array()], step: false };
    let clips = vec![
        AnimationAsset { name: "Straight".into(), length: 1.0, channels: vec![turn(Quat::IDENTITY)] },
        AnimationAsset { name: "Bent".into(), length: 1.0, channels: vec![turn(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))] },
        AnimationAsset { name: "Walk".into(), length: 1.0, channels: vec![Channel { node: 1, property: Property::Translation, times: vec![0.0, 1.0], values: vec![[0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0]], step: false }] },
    ];
    g.world.get_mut::<ModelNodes>(leg).unwrap().clips = Arc::new(clips);
    Some((g, leg))
}

/// How far the knee is bent, in degrees: the angle between the hip-to-knee line and the knee-to-top line.
fn bend(g: &Game, leg: hearth_world::Entity) -> f32 {
    let b = bones(&g.world, leg);
    let m = |e| g.world.get::<GlobalTransform>(e).unwrap().0;
    let (hip, knee) = (m(b[0]).w_axis.truncate(), m(b[1]));
    let top = knee.transform_point3(Vec3::Y);
    (knee.w_axis.truncate() - hip).angle_between(top - knee.w_axis.truncate()).to_degrees()
}

#[test]
fn crossfades_and_blend_spaces_mix_clips_on_the_bones() {
    let Some((mut g, leg)) = leg() else { return };
    g.world.insert(leg, Animator::play("Straight"));
    g.tick(1.0 / 60.0);
    assert!(bend(&g, leg) < 0.5);
    g.world.get_mut::<Animator>(leg).unwrap().crossfade("Bent", 1.0);
    for _ in 0..30 {
        g.tick(1.0 / 60.0);
    }
    let mid = bend(&g, leg);
    assert!(mid > 30.0 && mid < 60.0, "half way through the fade: {mid}");
    for _ in 0..40 {
        g.tick(1.0 / 60.0);
    }
    assert!((bend(&g, leg) - 90.0).abs() < 0.5, "faded in: {}", bend(&g, leg));
    assert!(g.world.get::<Animator>(leg).unwrap().fading.is_none());
    // A blend space between straight (0) and bent (1) at a quarter: a quarter bent.
    let a = g.world.get_mut::<Animator>(leg).unwrap();
    a.blend = Some(BlendSpace { value: 0.25, clips: vec![(1.0, "Bent".into()), (0.0, "Straight".into())] });
    g.tick(1.0 / 60.0);
    assert!((bend(&g, leg) - 22.5).abs() < 0.5, "{}", bend(&g, leg));
    g.world.get_mut::<Animator>(leg).unwrap().blend.as_mut().unwrap().value = 5.0;
    g.tick(1.0 / 60.0);
    assert!((bend(&g, leg) - 90.0).abs() < 0.5, "past the last clip: the last clip");
}

#[test]
fn root_motion_moves_the_model_and_keeps_the_hip_over_it() {
    let Some((mut g, leg)) = leg() else { return };
    g.world.insert(leg, Animator { root_motion: true, ..Animator::play("Walk") });
    for _ in 0..90 {
        g.tick(1.0 / 60.0);
    }
    let moved = g.world.get::<Transform>(leg).unwrap().translation;
    let flat = Vec3::new(moved.x, moved.y, 0.0).length();
    assert!((flat - 3.0).abs() < 0.1, "a second and a half of 2 m a second, across a loop: {moved}");
    let hip = g.world.get::<GlobalTransform>(bones(&g.world, leg)[0]).unwrap().0.w_axis.truncate();
    assert!(Vec3::new(hip.x - moved.x, hip.y - moved.y, 0.0).length() < 0.05, "the hip stays over the model: {hip} vs {moved}");
}

#[test]
fn two_bone_ik_reaches_a_point() {
    let Some((mut g, leg)) = leg() else { return };
    g.world.insert(leg, Animator::play("Straight"));
    g.tick(1.0 / 60.0);
    let b = bones(&g.world, leg);
    let name = |e| g.world.get::<hearth_world::Name>(e).unwrap().0.clone();
    let target = Vec3::new(0.8, 0.0, 1.2);
    g.world.insert(leg, TwoBoneIk { upper: name(b[0]), lower: name(b[1]), end: Vec3::Y, target, pole: Vec3::new(5.0, 0.0, 1.0), weight: 1.0 });
    g.tick(1.0 / 60.0);
    let m = |e| g.world.get::<GlobalTransform>(e).unwrap().0;
    let tip = m(b[1]).transform_point3(Vec3::Y);
    assert!(tip.distance(target) < 0.02, "the leg's end reaches the point: {tip}");
    assert!((m(b[1]).w_axis.truncate().distance(m(b[0]).w_axis.truncate()) - 1.0).abs() < 1e-3, "bones keep their length");
    assert!(m(b[1]).w_axis.x > 0.0, "the knee bends towards the pole");
}
