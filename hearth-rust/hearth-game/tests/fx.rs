//! Effects made of modules on entities: sparks that leave smoke where they land, a sword's arc as a ribbon, shell
//! casings as meshes, all drawn (target/renders/fx-effects.png).

use glam::{Quat, Vec3};
use hearth_game::fx::{examples, Fx, FxInstanced, FxState, RibbonOf};
use hearth_game::{extract, resolve, Game, View};
use hearth_render::{Renderer, Scene};
use hearth_world::Transform;

#[test]
fn effects_play_on_entities_and_are_drawn() {
    let (w, h) = (640, 360);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let mut g = Game::new("effects");
    let ex: Vec<(&str, Fx)> = examples();
    let fx_of = |name: &str| ex.iter().find(|(n, _)| *n == name).map(|(_, f)| f.clone()).unwrap();
    let sparks = g.world.spawn_named("Sparks", Transform::at(Vec3::new(-2.2, 0.0, 1.2)));
    g.world.insert(sparks, fx_of("Sparks and smoke"));
    let sword = g.world.spawn_named("Sword", Transform::at(Vec3::new(0.0, 0.0, 1.2)));
    g.world.insert(sword, fx_of("Sword arc"));
    let gun = g.world.spawn_named("Gun", Transform { translation: Vec3::new(2.2, 0.0, 1.2), rotation: Quat::from_rotation_y(0.8), scale: Vec3::ONE });
    g.world.insert(gun, fx_of("Shell casings"));
    let floor = g.world.spawn_named("Floor", Transform { translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::splat(12.0) });
    g.world.insert(floor, hearth_game::Primitive { color: [0.25, 0.27, 0.3, 1.0], ..hearth_game::Primitive::new(hearth_game::BasicShape::Plane) });
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -4.6, 1.4)));
    g.world.insert(cam, View { fov: 55.0, ..View::default() });
    for f in 0..80 {
        // The sword swings round.
        let a = f as f32 * 0.08;
        g.world.get_mut::<Transform>(sword).unwrap().translation = Vec3::new(0.9 * a.cos(), 0.0, 1.2 + 0.9 * a.sin());
        g.tick(1.0 / 60.0);
        resolve(&mut g.world, &mut r, std::path::Path::new("."));
    }
    let st = g.world.get::<FxState>(sparks).expect("the effect runs");
    assert!(!st.bits(0).is_empty(), "sparks");
    assert!(g.world.query::<RibbonOf>().any(|(_, r)| r.0 == sword), "the arc has its ribbon");
    assert_eq!(g.world.resource::<FxInstanced>().map(|i| i.0.len()), Some(1), "the casings are drawn as copies");
    g.world.update_transforms();
    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    assert!(scene.particles.iter().any(|b| !b.particles.is_empty()), "the sprites are in the scene");
    let img = r.render(&scene).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/fx-effects.png");
    hearth_render::save_png(&out, &img, w, h).unwrap();
}
