use glam::Vec3;
use hearth_game::input::{KeyCode, MouseButton};
use hearth_game::{extract, AxisSource, Control, Fly, Game, Hidden, Input, Lamp, PadAxis, PadButton, SunLight, View};
use hearth_render::Scene;
use hearth_world::{Time, Transform};

#[test]
fn actions_read_keys_mouse_and_controllers() {
    let mut i = Input::game_defaults();
    assert!(!i.held("jump"));
    i.set(Control::Key(KeyCode::Space), true);
    assert!(i.held("jump") && i.pressed("jump"));
    i.end_frame();
    assert!(i.held("jump") && !i.pressed("jump"), "pressed lasts one frame, held lasts");
    i.set(Control::Key(KeyCode::Space), false);
    assert!(!i.held("jump") && i.released("jump"));
    i.set(Control::Pad(PadButton::South), true);
    assert!(i.held("jump"), "the controller's A jumps too");
    i.set(Control::Mouse(MouseButton::Left), true);
    assert!(i.held("fire"));

    // Keys: W is forward, both W and S cancel out.
    i.set(Control::Key(KeyCode::KeyW), true);
    assert_eq!(i.axis("move_y"), 1.0);
    i.set(Control::Key(KeyCode::KeyS), true);
    assert_eq!(i.axis("move_y"), 0.0);
    // A worn stick's drift is ignored; a full push is 1.
    i.set_pad_axis(PadAxis::LeftX, 0.1);
    assert_eq!(i.axis("move_x"), 0.0);
    i.set_pad_axis(PadAxis::LeftX, -1.0);
    assert!((i.axis("move_x") + 1.0).abs() < 1e-5);
    // The mouse adds its movement for the frame.
    i.mouse_motion(30.0, 0.0);
    assert!((i.axis("look_x") - 3.0).abs() < 1e-5);
    i.end_frame();
    assert_eq!(i.axis("look_x"), 0.0);

    // Rebinding.
    i.unbind("jump");
    i.bind("jump", Control::Key(KeyCode::KeyJ));
    i.set(Control::Key(KeyCode::KeyJ), true);
    assert!(i.held("jump") && i.bindings("jump") == [Control::Key(KeyCode::KeyJ)]);
    i.bind_axis("zoom", AxisSource::Keys { minus: Control::Key(KeyCode::Minus), plus: Control::Key(KeyCode::Equal) });
    i.set(Control::Key(KeyCode::Equal), true);
    assert_eq!(i.axis("zoom"), 1.0);
    // Losing focus lets go of everything.
    i.release_all();
    assert!(!i.held("fire") && !i.held("jump"));
}

#[test]
fn gameplay_steps_sixty_times_a_second_whatever_the_frame_rate() {
    let mut g = Game::new("test");
    g.world.insert_resource(0u32);
    g.fixed.add("count", |w| *w.resource_mut::<u32>().unwrap() += 1);
    for _ in 0..30 {
        g.tick(1.0 / 30.0);
    }
    let n = *g.world.resource::<u32>().unwrap();
    assert!((59..=61).contains(&n), "a second at 30 frames a second is 60 steps, got {n}");
    // A huge stall doesn't snowball.
    g.tick(5.0);
    let m = *g.world.resource::<u32>().unwrap();
    assert!(m - n <= 8, "{} steps after a stall", m - n);
}

#[test]
fn the_world_becomes_the_scene_and_flying_moves_the_camera() {
    let mut g = Game::new("test");
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -5.0, 1.7)));
    g.world.insert(cam, View::default());
    g.world.insert(cam, Fly::default());
    let sun = g.world.spawn_named("Sun", Transform::default());
    g.world.insert(sun, SunLight::default());
    let lamp = g.world.spawn_named("Lamp", Transform::at(Vec3::new(1.0, 2.0, 3.0)));
    g.world.insert(lamp, Lamp { color: [1.0, 0.6, 0.3], intensity: 5.0, range: 8.0 });
    g.update.add("fly", Fly::system);
    let mut scene = Scene::default();
    g.tick(1.0 / 60.0);
    assert!(extract(&g.world, &mut scene).is_empty());
    assert!((scene.camera.eye - Vec3::new(0.0, -5.0, 1.7)).length() < 1e-4);
    assert!((scene.camera.target - scene.camera.eye - Vec3::Y).length() < 1e-4, "an unturned camera looks along +Y");
    assert!((scene.sun.unwrap().direction - Vec3::NEG_Z).length() < 1e-4);
    assert_eq!(scene.lights.len(), 1);
    assert!((scene.lights[0].position - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-4);

    // Hold W for a second: the camera flies forward 5 metres.
    g.input_mut().set(Control::Key(KeyCode::KeyW), true);
    for _ in 0..60 {
        g.tick(1.0 / 60.0);
    }
    extract(&g.world, &mut scene);
    assert!((scene.camera.eye.y - 0.0).abs() < 0.2, "{:?}", scene.camera.eye);
    // Turn with the mouse: 90 degrees to the left, then forward is -X.
    g.input_mut().set(Control::Key(KeyCode::KeyW), false);
    g.input_mut().mouse_motion(-900.0, 0.0);
    g.tick(1.0 / 60.0);
    extract(&g.world, &mut scene);
    let forward = scene.camera.target - scene.camera.eye;
    assert!((forward - Vec3::NEG_X).length() < 1e-3, "{forward:?}");
    assert!(g.world.resource::<Time>().unwrap().frame > 60);

    // Hidden models aren't drawn; no camera is reported.
    let mut none = Game::new("empty");
    let e = none.world.spawn_named("Ghost", Transform::default());
    none.world.insert(e, Hidden);
    assert!(extract(&none.world, &mut scene).iter().any(|p| p.contains("no camera")));
}
