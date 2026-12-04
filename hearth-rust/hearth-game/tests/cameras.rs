use glam::{Quat, Vec3};
use hearth_game::cameras::{camera_of, final_camera, shake, showing};
use hearth_game::{Cameras, Follow, Game, Orbit, View};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_world::Transform;

fn near(a: Vec3, b: Vec3, d: f32) -> bool {
    a.distance(b) < d
}

fn eye(g: &Game, cam: hearth_world::Entity) -> Vec3 {
    g.world.get::<Transform>(cam).unwrap().translation
}

#[test]
fn a_follow_camera_sits_behind_turns_with_its_target_catches_up_and_keeps_out_of_walls() {
    let mut g = Game::new("follow");
    let player = g.world.spawn_named("Player", Transform::default());
    let cam = g.world.spawn_named("Camera", Transform::default());
    g.world.insert(cam, View::default());
    g.world.insert(cam, Follow { target: "Player".into(), lag: 0.0, ..Follow::default() });
    g.tick(1.0 / 60.0);
    assert!(near(eye(&g, cam), Vec3::new(0.0, -4.0, 1.8), 0.01), "behind and above: {}", eye(&g, cam));
    let c = final_camera(&g.world).unwrap();
    let look = (c.target - c.eye).normalize();
    assert!(look.y > 0.9 && look.z < 0.0, "looking ahead and a little down at the player: {look}");
    // The player turns left a quarter: the camera swings round behind it.
    g.world.get_mut::<Transform>(player).unwrap().rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    g.tick(1.0 / 60.0);
    assert!(near(eye(&g, cam), Vec3::new(4.0, 0.0, 1.8), 0.01), "{}", eye(&g, cam));
    // With lag it catches up over time instead of jumping.
    g.world.get_mut::<Follow>(cam).unwrap().lag = 0.3;
    g.world.get_mut::<Transform>(player).unwrap().translation = Vec3::new(0.0, 20.0, 0.0);
    g.tick(1.0 / 60.0);
    let wanted = Vec3::new(4.0, 20.0, 1.8);
    assert!(eye(&g, cam).distance(wanted) > 15.0, "one frame later it's still on its way");
    for _ in 0..180 {
        g.tick(1.0 / 60.0);
    }
    assert!(near(eye(&g, cam), wanted, 0.05), "three seconds later it's there: {}", eye(&g, cam));
    // A wall between the player and where the camera wants to be: the camera comes in, in front of it.
    let wall = g.world.spawn_named("Wall", Transform::at(Vec3::new(2.0, 20.0, 1.0)));
    g.world.insert(wall, Body::Fixed);
    g.world.insert(wall, Shape::new(ShapeKind::Box { half: Vec3::new(0.1, 5.0, 3.0) }));
    g.world.get_mut::<Follow>(cam).unwrap().lag = 0.0;
    g.tick(1.0 / 60.0);
    g.tick(1.0 / 60.0);
    assert!(eye(&g, cam).x < 1.9 && eye(&g, cam).x > 1.0, "kept on the player's side of the wall: {}", eye(&g, cam));
    // A target that isn't there is a note, not a crash.
    g.world.get_mut::<Follow>(cam).unwrap().target = "Nobody".into();
    g.tick(1.0 / 60.0);
    assert!(g.notes.iter().any(|n| n.contains("\"Nobody\"")), "{:?}", g.notes);
}

#[test]
fn an_orbit_camera_circles_at_its_distance_and_pitch() {
    let mut g = Game::new("orbit");
    g.world.spawn_named("Statue", Transform::default());
    let cam = g.world.spawn_named("Camera", Transform::default());
    g.world.insert(cam, View::default());
    g.world.insert(cam, Orbit { target: "Statue".into(), distance: 5.0, pitch: 30.0, turn: 0.0, ..Orbit::default() });
    g.tick(1.0 / 60.0);
    let (s, c) = 30f32.to_radians().sin_cos();
    assert!(near(eye(&g, cam), Vec3::new(0.0, -5.0 * c, 1.0 + 5.0 * s), 0.01), "{}", eye(&g, cam));
    g.world.get_mut::<Orbit>(cam).unwrap().yaw = 90.0;
    g.tick(1.0 / 60.0);
    assert!(near(eye(&g, cam), Vec3::new(5.0 * c, 0.0, 1.0 + 5.0 * s), 0.01), "a quarter round: {}", eye(&g, cam));
    let cam_now = final_camera(&g.world).unwrap();
    assert!(near(cam_now.eye + (cam_now.target - cam_now.eye).normalize() * 5.0, Vec3::new(0.0, 0.0, 1.0), 0.01), "it looks at the statue");
}

#[test]
fn shakes_wear_off_can_be_turned_down_and_blends_move_between_cameras() {
    let mut g = Game::new("shake");
    let a = g.world.spawn_named("A", Transform::at(Vec3::new(0.0, 0.0, 2.0)));
    g.world.insert(a, View::default());
    let b = g.world.spawn_named("B", Transform::at(Vec3::new(10.0, 0.0, 2.0)));
    g.world.insert(b, View { fov: 40.0, ..View::default() });
    g.tick(1.0 / 60.0);
    assert_eq!(showing(&g.world), Some(a), "the first camera shows when none is picked");
    // A big knock shakes the picture, then it settles.
    shake(&mut g.world, 1.0);
    g.tick(1.0 / 60.0);
    let still = camera_of(&g.world, a).unwrap();
    let shaken = final_camera(&g.world).unwrap();
    assert!(shaken.eye != still.eye && shaken.target != still.target, "shaking");
    assert_eq!(g.world.get::<Transform>(a).unwrap().translation, Vec3::new(0.0, 0.0, 2.0), "the camera itself isn't moved");
    for _ in 0..90 {
        g.tick(1.0 / 60.0);
    }
    assert_eq!(final_camera(&g.world).unwrap().eye, still.eye, "settled after a second and a half");
    // Shaking turned off in the console: a knock does nothing.
    hearth_game::console::run(&mut g.world, "camera_shake 0");
    shake(&mut g.world, 1.0);
    g.tick(1.0 / 60.0);
    assert_eq!(final_camera(&g.world).unwrap().eye, still.eye);
    // A blend to B over a second: half way after half a second, there after a second.
    g.world.resource_mut::<Cameras>().unwrap().blend_to(b, 1.0);
    g.tick(1.0 / 60.0);
    for _ in 0..30 {
        g.tick(1.0 / 60.0);
    }
    let mid = final_camera(&g.world).unwrap();
    assert!(mid.eye.x > 2.0 && mid.eye.x < 8.0 && mid.fov < 70.0 && mid.fov > 40.0, "part way: {} {}", mid.eye, mid.fov);
    for _ in 0..40 {
        g.tick(1.0 / 60.0);
    }
    let end = final_camera(&g.world).unwrap();
    assert!(near(end.eye, Vec3::new(10.0, 0.0, 2.0), 1e-4) && end.fov == 40.0, "there: {}", end.eye);
    assert_eq!(showing(&g.world), Some(b));
    // A cut is at once.
    g.world.resource_mut::<Cameras>().unwrap().cut_to(a);
    g.tick(1.0 / 60.0);
    assert_eq!(final_camera(&g.world).unwrap().eye, still.eye);
}
