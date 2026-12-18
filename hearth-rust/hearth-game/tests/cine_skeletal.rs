//! Cinematics' skeletal animation track: clips placed on the timeline for a character, blended where they overlap.

use std::sync::Arc;

use glam::{Quat, Vec3};
use hearth_assets::{AnimationAsset, Channel, Property};
use hearth_game::cinematics::{apply, AnimSection, AnimTrack};
use hearth_game::ragdoll::bones;
use hearth_game::{extract, spawn_model, Cinematic, Game, ModelNodes};
use hearth_world::{GlobalTransform, Transform};

#[test]
fn a_cinematic_plays_clips_on_a_character_and_blends_from_one_to_the_next() {
    let (w, h) = (160, 200);
    let mut r = match hearth_render::Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let file = hearth_assets::from_bytes(&hearth_assets::sample_skinned_gltf()).unwrap();
    let mut g = Game::new("cinematic animation");
    let (leg, _) = spawn_model(&mut g.world, &mut r, &file, "Dancer", Transform::default()).unwrap();
    let turn = |q: Quat| Channel { node: 2, property: Property::Rotation, times: vec![0.0, 1.0], values: vec![q.to_array(), q.to_array()], step: false };
    g.world.get_mut::<ModelNodes>(leg).unwrap().clips = Arc::new(vec![
        AnimationAsset { name: "Straight".into(), length: 1.0, channels: vec![turn(Quat::IDENTITY)] },
        AnimationAsset { name: "Bent".into(), length: 1.0, channels: vec![turn(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))] },
    ]);
    let track = AnimTrack {
        thing: "Dancer".into(),
        sections: vec![
            AnimSection { clip: "Straight".into(), at: 0.0, length: 1.2, ..AnimSection::default() },
            AnimSection { clip: "Bent".into(), at: 0.8, length: 2.0, blend: 0.4, ..AnimSection::default() },
        ],
    };
    // Shares: all the first, half and half at 1 s, all the second after.
    let len = |_: &str| 1.0;
    assert_eq!(track.weights(0.5, len).len(), 1);
    let mid = track.weights(1.0, len);
    assert!(mid.len() == 2 && (mid[0].1 - 0.5).abs() < 1e-4 && (mid[1].1 - 0.5).abs() < 1e-4, "{mid:?}");
    assert_eq!(track.weights(1.5, len)[0].0, 1);
    let c = Cinematic { length: 3.0, animations: vec![track], ..Cinematic::default() };
    let bend = |g: &mut Game, t: f32| {
        apply(&mut g.world, &c, t);
        g.world.update_transforms();
        let b = bones(&g.world, leg);
        let m = |e| g.world.get::<GlobalTransform>(e).unwrap().0;
        let (hip, knee) = (m(b[0]).w_axis.truncate(), m(b[1]));
        let top = knee.transform_point3(Vec3::Y);
        (knee.w_axis.truncate() - hip).angle_between(top - knee.w_axis.truncate()).to_degrees()
    };
    let mut pictures = Vec::new();
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -6.0, 1.0)));
    g.world.insert(cam, hearth_game::View { fov: 45.0, ..hearth_game::View::default() });
    for (t, want) in [(0.5, 0.0), (1.0, 45.0), (1.5, 90.0)] {
        let got = bend(&mut g, t);
        assert!((got - want).abs() < 2.0, "at {t} s the knee is bent {got} degrees, not {want}");
        let mut scene = hearth_render::Scene::default();
        extract(&g.world, &mut scene);
        scene.ambient = [0.6; 3];
        pictures.push(r.render(&scene).unwrap());
    }
    // A missing clip or character is said, not crashed on.
    let broken = Cinematic { animations: vec![AnimTrack { thing: "Nobody".into(), sections: vec![AnimSection { clip: "Spin".into(), ..AnimSection::default() }] }], ..Cinematic::default() };
    let notes = hearth_game::cinematics::apply_animations(&mut g.world, &broken, 0.5);
    assert!(notes.iter().any(|n| n.contains("Nobody")), "{notes:?}");
    // The three moments side by side.
    let mut strip = vec![0u8; (w * 3 * h * 4) as usize];
    for (k, p) in pictures.iter().enumerate() {
        for y in 0..h {
            let row = (y * w * 4) as usize;
            let to = ((y * w * 3 + k as u32 * w) * 4) as usize;
            strip[to..to + (w * 4) as usize].copy_from_slice(&p[row..row + (w * 4) as usize]);
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    hearth_render::save_png(&dir.join("cine-skeletal-track.png"), &strip, w * 3, h).unwrap();
}
