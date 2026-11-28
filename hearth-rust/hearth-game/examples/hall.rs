//! The god rays hall, to walk around in: WASD or a controller's left stick to move, the mouse or the right
//! stick to look, Space and C to go up and down. `cargo run -p hearth-game --example hall --release`

use glam::Vec3;
use hearth_game::{Environment, Fly, Game, Model, Settings, SunLight, View};
use hearth_render::{shapes, GodRays, Material};
use hearth_world::Transform;

fn main() {
    let mut game = Game::new("Hearth Engine: the hall");
    game.update.add("fly", Fly::system);
    let settings = Settings { capture_mouse: true, ..Settings::default() };
    let result = hearth_game::run(game, settings, |g, r, _audio| {
        let w = &mut g.world;
        if let Some(env) = w.resource_mut::<Environment>() {
            env.sky = None;
            env.ambient = [0.015, 0.015, 0.02];
            env.god_rays = Some(GodRays { density: 0.08, ..GodRays::default() });
        }
        let (Ok(floor), Ok(block), Ok(ball)) = (r.add_mesh(&shapes::plane(30.0)), r.add_mesh(&shapes::cube()), r.add_mesh(&shapes::sphere(24, 32))) else { return };
        let grey = Material { color: [0.45, 0.43, 0.4, 1.0], roughness: 0.9, ..Material::default() };
        let mut put = |mesh, at: Vec3, size: Vec3, material: Material| {
            let e = w.spawn_named("Block", Transform { translation: at, scale: size, ..Transform::default() });
            w.insert(e, Model { mesh, material });
        };
        put(floor, Vec3::ZERO, Vec3::ONE, grey);
        put(block, Vec3::new(0.0, 6.2, 2.5), Vec3::new(30.0, 0.4, 5.0), grey);
        put(block, Vec3::new(0.0, 6.25, 4.1), Vec3::new(30.0, 11.5, 0.2), grey);
        put(block, Vec3::new(0.0, -6.25, 4.1), Vec3::new(30.0, 11.5, 0.2), grey);
        for (a, b) in [(-15.0f32, -4.5f32), (-3.5, -2.5), (-1.5, -0.5), (0.5, 1.5), (2.5, 3.5), (4.5, 15.0)] {
            put(block, Vec3::new((a + b) / 2.0, 0.0, 4.1), Vec3::new(b - a, 1.0, 0.2), grey);
        }
        put(ball, Vec3::new(0.0, -1.2, 0.6), Vec3::splat(0.6), Material { color: [0.8, 0.15, 0.1, 1.0], roughness: 0.4, ..Material::default() });
        let sun = w.spawn_named("Sun", Transform { rotation: glam::Quat::from_rotation_x(-0.34), ..Transform::default() });
        w.insert(sun, SunLight { intensity: 4.0, ..SunLight::default() });
        let cam = w.spawn_named("Camera", Transform::at(Vec3::new(0.0, -8.0, 1.6)));
        w.insert(cam, View::default());
        w.insert(cam, Fly::default());
    });
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
