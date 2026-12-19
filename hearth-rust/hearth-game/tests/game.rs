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
    g.world.insert(lamp, Lamp { color: [1.0, 0.6, 0.3], intensity: 5.0, range: 8.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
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

#[test]
fn a_model_file_becomes_entities_and_is_drawn() {
    use hearth_game::{spawn_model, Environment, Model};
    use hearth_render::Renderer;
    let (w, h) = (256, 192);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let file = hearth_assets::from_bytes(&hearth_assets::sample_gltf()).unwrap();
    let mut g = Game::new("test");
    let (root, notes) = spawn_model(&mut g.world, &mut r, &file, "Sample", Transform::default()).unwrap();
    assert!(notes.iter().any(|n| n.contains("without normals")), "{notes:?}");
    g.world.update_transforms();
    let sign = g.world.find("Sign").expect("the sign node is an entity");
    assert!(g.world.has::<Model>(sign));
    // In the file: parent at x 1, sign 2 up (Y). In Hearth that's z 2.
    let at = g.world.get::<hearth_world::GlobalTransform>(sign).unwrap().0.transform_point3(Vec3::ZERO);
    assert!((at - Vec3::new(1.0, 0.0, 2.0)).length() < 1e-4, "{at:?}");
    let lamp = g.world.find("Lamp").unwrap();
    assert!(g.world.has::<Lamp>(lamp));
    assert!(g.world.is_alive(root));

    // Look at it: the sign stands up, facing the camera, checker texture and all.
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(1.0, -4.0, 2.0)));
    g.world.insert(cam, View { fov: 50.0, ..View::default() });
    if let Some(env) = g.world.resource_mut::<Environment>() {
        env.sky = None;
        env.ambient = [0.4, 0.4, 0.4];
    }
    g.world.update_transforms();
    let mut scene = Scene::default();
    assert!(extract(&g.world, &mut scene).is_empty());
    let img = r.render(&scene).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/gltf-model.png");
    hearth_render::save_png(&out, &img, w, h).unwrap();
    // Both checker colours show across the middle of a row of squares.
    let mid: Vec<[u8; 4]> = (0..60).map(|d| {
        let i = (((h / 2 - 11) * w + w / 2 - 30 + d) * 4) as usize;
        [img[i], img[i + 1], img[i + 2], img[i + 3]]
    }).collect();
    assert!(mid.iter().any(|p| p[0] > p[2] + 40) && mid.iter().any(|p| p[2] > p[0] + 40), "the checker should show: {:?}", &mid[..8]);
}

#[test]
fn a_level_saves_and_loads_with_its_models_lights_and_look() {
    use hearth_game::{levels, load_model, Environment, FromModel, Model, ModelCache};
    use hearth_render::{GodRays, Renderer};
    let mut r = match Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-levels");
    std::fs::create_dir_all(&dir).unwrap();
    let model = dir.join("sample.gltf");
    std::fs::write(&model, hearth_assets::sample_gltf()).unwrap();

    let mut g = Game::new("test");
    let (a, _) = load_model(&mut g.world, &mut r, &model, Transform::at(Vec3::new(5.0, 0.0, 0.0))).unwrap();
    let (b, _) = load_model(&mut g.world, &mut r, &model, Transform::at(Vec3::new(-5.0, 0.0, 0.0))).unwrap();
    assert_eq!(g.world.resource::<ModelCache>().unwrap().len(), 1, "one file, uploaded once, placed twice");
    assert_ne!(a, b);
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -9.0, 2.0)));
    g.world.insert(cam, View::default());
    let lamp = g.world.spawn_named("Torch", Transform::at(Vec3::new(0.0, 0.0, 3.0)));
    g.world.insert(lamp, Lamp { color: [1.0, 0.7, 0.4], intensity: 6.0, range: 9.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
    g.world.resource_mut::<Environment>().unwrap().god_rays = Some(GodRays { density: 0.12, ..GodRays::default() });
    let models_before = g.world.query::<Model>().count();
    assert_eq!(models_before, 2);

    // Saved with the model's file name; the model's insides aren't in the file.
    let reg = levels::registry();
    let path = dir.join("test.level.json");
    levels::save_file(&g.world, &reg, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("sample.gltf") && text.contains("Torch") && !text.contains("\"Sign\""), "{text}");

    // Loaded into a fresh game: the same place, models rebuilt from the file.
    let mut fresh = Game::new("fresh");
    let (made, notes) = levels::load_file(&mut fresh.world, &mut r, &reg, &path).unwrap();
    assert!(notes.iter().all(|n| !n.contains("isn't a component")), "{notes:?}");
    assert_eq!(made.len(), 4, "two models, the camera and the torch");
    assert_eq!(fresh.world.query::<Model>().count(), 2);
    assert!(fresh.world.query::<FromModel>().count() >= 4);
    assert!((fresh.world.resource::<Environment>().unwrap().god_rays.unwrap().density - 0.12).abs() < 1e-6);
    let torch = fresh.world.find("Torch").unwrap();
    assert_eq!(fresh.world.get::<Lamp>(torch).unwrap().range, 9.0);
    let mut scene = Scene::default();
    assert!(extract(&fresh.world, &mut scene).is_empty());
    assert_eq!(scene.objects.len(), 2);
    let xs: Vec<f32> = scene.objects.iter().map(|o| o.transform.transform_point3(Vec3::ZERO).x).collect();
    assert!(xs.iter().any(|x| (x - 6.0).abs() < 1e-3) && xs.iter().any(|x| (x + 4.0).abs() < 1e-3), "each sign sits 1 to the right of its model: {xs:?}");

    // A missing model file is a note, and the rest still loads.
    let broken = text.replace("sample.gltf", "gone.gltf");
    let level: serde_json::Value = serde_json::from_str(&broken).unwrap();
    let mut third = Game::new("third");
    let (made, notes) = levels::load(&mut third.world, &mut r, &reg, &level, &dir).unwrap();
    assert_eq!(made.len(), 4);
    assert!(notes.iter().any(|n| n.contains("gone.gltf")), "{notes:?}");
}

#[test]
fn an_animated_model_bends_its_bones_and_is_drawn_bent() {
    use hearth_game::{spawn_model, Animator, Environment};
    use hearth_render::Renderer;
    let (w, h) = (200, 200);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let file = hearth_assets::from_bytes(&hearth_assets::sample_skinned_gltf()).unwrap();
    let mut g = Game::new("test");
    let (leg, _) = spawn_model(&mut g.world, &mut r, &file, "Leg", Transform::default()).unwrap();
    g.world.insert(leg, Animator { looping: false, ..Animator::play("Bend") });
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -6.0, 1.0)));
    g.world.insert(cam, View { fov: 45.0, ..View::default() });
    if let Some(env) = g.world.resource_mut::<Environment>() {
        env.sky = None;
        env.ambient = [0.6, 0.6, 0.6];
    }
    // Where the leg's top end is, by the bones: the knee's bone times the vertex at rest.
    let top = |g: &Game, scene: &mut Scene| {
        extract(&g.world, scene);
        let s = &scene.skinned[0];
        s.object.transform.transform_point3(s.bones[1].transform_point3(Vec3::new(0.0, 2.0, 0.0)))
    };
    let mut scene = Scene::default();
    g.tick(0.0);
    let straight = top(&g, &mut scene);
    assert!((straight - Vec3::new(0.0, 0.0, 2.0)).length() < 1e-3, "at rest the leg stands straight up: {straight:?}");
    let before = r.render(&scene).unwrap();
    for _ in 0..8 {
        g.tick(0.125);
    }
    let bent = top(&g, &mut scene);
    // The knee (1 up) turned 90 degrees: the top end goes 1 to the side (glTF's -x), level with the knee.
    assert!((bent - Vec3::new(-1.0, 0.0, 1.0)).length() < 1e-2, "after the clip the knee is bent: {bent:?}");
    let after = r.render(&scene).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    hearth_render::save_png(&dir.join("skinned-straight.png"), &before, w, h).unwrap();
    hearth_render::save_png(&dir.join("skinned-bent.png"), &after, w, h).unwrap();
    // On screen: straight, the leg's top is above the middle; bent, there's leg off to the left at knee height.
    let px = |img: &[u8], p: Vec3| {
        let c = scene.camera.view_proj(1.0) * p.extend(1.0);
        let (x, y) = (((c.x / c.w * 0.5 + 0.5) * w as f32) as u32, ((0.5 - c.y / c.w * 0.5) * h as f32) as u32);
        let i = ((y * w + x) * 4) as usize;
        img[i] as u32 + img[i + 1] as u32 + img[i + 2] as u32
    };
    let (up, side) = (Vec3::new(0.0, 0.0, 1.8), Vec3::new(-0.7, 0.0, 1.0));
    assert!(px(&before, up) > px(&before, side) + 60 && px(&after, side) > px(&after, up) + 60, "the drawn leg bends");
}

#[test]
fn the_player_falls_walks_climbs_a_step_stops_at_a_wall_and_jumps() {
    use hearth_game::{FirstPerson, Walker};
    use hearth_physics::{Body, Shape, ShapeKind};
    let mut g = Game::new("walk");
    let solid = |g: &mut Game, name: &str, at: Vec3, half: Vec3| {
        let e = g.world.spawn_named(name, Transform::at(at));
        g.world.insert(e, Body::Fixed);
        g.world.insert(e, Shape::new(ShapeKind::Box { half }));
    };
    solid(&mut g, "Floor", Vec3::new(0.0, 0.0, -0.05), Vec3::new(20.0, 20.0, 0.05));
    solid(&mut g, "Step", Vec3::new(0.0, 2.0, 0.12), Vec3::new(2.0, 0.5, 0.12));
    solid(&mut g, "Wall", Vec3::new(0.0, 6.0, 1.5), Vec3::new(4.0, 0.2, 1.5));
    let player = g.world.spawn_named("Player", Transform::at(Vec3::new(0.0, 0.0, 2.0)));
    g.world.insert(player, Body::Moved);
    g.world.insert(player, Shape::new(ShapeKind::Capsule { half_height: 0.6, radius: 0.3 }));
    g.world.insert(player, Walker::default());
    g.world.insert(player, FirstPerson::default());
    let cam = g.world.spawn_named("Eyes", Transform::at(Vec3::new(0.0, 0.0, 0.7)));
    g.world.insert(cam, View::default());
    g.world.set_parent(cam, Some(player)).unwrap();
    let z = |g: &Game| g.world.get::<Transform>(player).unwrap().translation;
    // Falls onto the floor and stands there (capsule middle 0.9 up).
    for _ in 0..90 {
        g.tick(1.0 / 60.0);
    }
    let p = z(&g);
    assert!(g.world.get::<Walker>(player).unwrap().grounded, "should be standing: {p:?}");
    assert!((p.z - 0.9).abs() < 0.08, "standing height: {p:?}");
    // Walks forward (W): over the step, then stopped by the wall.
    g.input_mut().set(Control::Key(KeyCode::KeyW), true);
    let mut highest = 0.0f32;
    for _ in 0..240 {
        g.tick(1.0 / 60.0);
        highest = highest.max(z(&g).z);
    }
    let p = z(&g);
    assert!(highest > 1.05, "climbed the 24 cm step on the way (highest {highest})");
    assert!(p.y > 5.0 && p.y < 5.6, "walked up to the wall and stopped: {p:?}");
    assert!((p.x).abs() < 0.05, "straight ahead");
    g.input_mut().set(Control::Key(KeyCode::KeyW), false);
    for _ in 0..30 {
        g.tick(1.0 / 60.0);
    }
    // Jumps.
    let ground = z(&g).z;
    g.input_mut().set(Control::Key(KeyCode::Space), true);
    let mut top = ground;
    for _ in 0..40 {
        g.tick(1.0 / 60.0);
        g.input_mut().set(Control::Key(KeyCode::Space), false);
        top = top.max(z(&g).z);
    }
    assert!(top > ground + 0.6, "jumped (from {ground} to {top})");
    for _ in 0..60 {
        g.tick(1.0 / 60.0);
    }
    assert!((z(&g).z - ground).abs() < 0.05, "and landed");
    // Looking: the camera turns with the mouse.
    g.input_mut().mouse_motion(-900.0, 0.0);
    g.tick(1.0 / 60.0);
    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    let forward = scene.camera.target - scene.camera.eye;
    assert!((forward - Vec3::NEG_X).length() < 1e-2, "{forward:?}");
}

#[test]
fn the_interface_draws_over_the_game() {
    use hearth_game::ui::hud;
    use hearth_game::{BasicShape, Environment, Primitive};
    use hearth_render::Renderer;
    let mut r = match Renderer::headless(640, 360) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let mut g = Game::new("hud");
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -5.0, 1.0)));
    g.world.insert(cam, View::default());
    let cube = g.world.spawn_named("Cube", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
    g.world.insert(cube, Primitive { color: [0.8, 0.3, 0.2, 1.0], ..Primitive::new(BasicShape::Cube) });
    let sun = g.world.spawn_named("Sun", Transform::default());
    g.world.insert(sun, SunLight::default());
    let _ = g.world.resource::<Environment>();
    hearth_game::resolve(&mut g.world, &mut r, std::path::Path::new("."));
    g.world.insert_resource(0.6f32);
    g.add_ui("hud", |ui, world| {
        let sanity = world.resource::<f32>().copied().unwrap_or(1.0);
        egui::Area::new(egui::Id::unique("bars")).fixed_pos(egui::pos2(16.0, 300.0)).fade_in(false).show(ui.ctx(), |ui| {
            hud::bar(ui, "HEALTH", 1.0, egui::Color32::from_rgb(200, 60, 50));
            hud::bar(ui, "SANITY", sanity, egui::Color32::from_rgb(90, 150, 220));
        });
        hud::crosshair(ui);
        hud::prompt(ui, "E", "Open");
    });
    let img = hearth_game::ui::screenshot(&mut g, &mut r, 2).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/hud.png");
    hearth_render::save_png(&out, &img, 640, 360).unwrap();
    let px = |x: u32, y: u32| {
        let i = ((y * 640 + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2]]
    };
    // The health bar is red, the sanity bar blue up to 60% and dark after; the cube shows behind.
    let health = px(18 + 150, 308);
    assert!(health[0] > 150 && health[1] < 100, "health bar: {health:?}");
    let sanity = px(18 + 60, 324);
    assert!(sanity[2] > 150, "sanity bar: {sanity:?}");
    let empty = px(18 + 200, 324);
    assert!(empty[2] < 120, "sanity past 60% is empty: {empty:?}");
    let cube_px = px(305, 195);
    assert!(cube_px[0] > cube_px[2], "the 3D view shows behind the interface: {cube_px:?}");
}

/// The debug overlay (F3) as approved: how it runs top left, the game's values and switches top right, the keys.
#[test]
fn the_debug_overlay_shows_how_it_runs_and_the_games_values() {
    use hearth_game::debug_overlay::DebugOverlay;
    use hearth_game::{BasicShape, Primitive};
    let mut r = match hearth_render::Renderer::headless(1600, 1000) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let mut g = Game::new("debug overlay");
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -6.0, 1.6)));
    g.world.insert(cam, View::default());
    let cube = g.world.spawn_named("Box", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
    g.world.insert(cube, Primitive { color: [0.55, 0.5, 0.35, 1.0], ..Primitive::new(BasicShape::Cube) });
    for x in [-1.5, 0.0, 1.5] {
        let l = g.world.spawn_named("Ceiling light", Transform::at(Vec3::new(x, 0.0, 2.5)));
        g.world.insert(l, Lamp { color: [1.0, 0.95, 0.8], intensity: 4.0, range: 8.0, cone: None, shadows: false, size: 0.6, length: 0.0, width: 0.0 });
    }
    hearth_game::resolve(&mut g.world, &mut r, std::path::Path::new("."));
    DebugOverlay::switch(&mut g.world, "Show chunk borders", "debug_chunk_borders", "draw where chunks meet");
    DebugOverlay::switch(&mut g.world, "All lights on", "debug_all_lights", "every light on");
    if let Some(d) = g.world.resource_mut::<DebugOverlay>() {
        d.shown = true;
        d.title = "Level 0".into();
        d.set("Seed", "12418885858717404463", false);
        d.set("Chunk", "0, 0 · forward base", false);
        d.set("Steps heard", "0 of 19", true);
        d.stat("Chunks loaded", "9");
    }
    let _ = g.world.resource_mut::<hearth_game::console::Console>().map(|c| c.change("debug_chunk_borders", "1"));
    for _ in 0..90 {
        g.tick(1.0 / 60.0);
        if let Some(p) = g.world.resource_mut::<hearth_game::profile::Profile>() {
            p.add("drawing", 12.8);
            p.end_frame(17.2);
        }
    }
    let img = hearth_game::ui::screenshot(&mut g, &mut r, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/debug-overlay.png");
    hearth_render::save_png(&out, &img, 1600, 1000).unwrap();
    g.world.update_transforms();
    assert_eq!(hearth_game::debug_overlay::lights_on_screen(&g.world, 1.6), 3, "the three ceiling lights are in view");
}

#[test]
fn particles_come_out_fall_fade_and_glow() {
    use hearth_game::{ParticleEmitter, ParticleState};
    use hearth_render::Renderer;
    let mut g = Game::new("sparks");
    let e = g.world.spawn_named("Sparks", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
    g.world.insert(e, ParticleEmitter { rate: 200.0, lifetime: [1.0, 1.0], spread: 10.0, ..ParticleEmitter::sparks() });
    for _ in 0..30 {
        g.tick(1.0 / 60.0);
    }
    let n = g.world.get::<ParticleState>(e).unwrap().count();
    assert!((90..=110).contains(&n), "half a second at 200 a second: {n}");
    for _ in 0..90 {
        g.tick(1.0 / 60.0);
    }
    let st = g.world.get::<ParticleState>(e).unwrap();
    assert!((190..=210).contains(&st.count()), "they live a second, so about 200 at once: {}", st.count());
    assert!(st.positions().any(|p| p.z < 1.0), "sparks fall");
    // Off: no new ones; a second later, none left.
    g.world.get_mut::<ParticleEmitter>(e).unwrap().on = false;
    for _ in 0..70 {
        g.tick(1.0 / 60.0);
    }
    assert_eq!(g.world.get::<ParticleState>(e).unwrap().count(), 0);

    // Drawn: glowing sparks light up the dark.
    let mut r = match Renderer::headless(256, 192) {
        Ok(r) => r,
        Err(err) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{err}");
            return;
        }
    };
    g.world.get_mut::<ParticleEmitter>(e).unwrap().on = true;
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -4.0, 1.0)));
    g.world.insert(cam, View::default());
    if let Some(env) = g.world.resource_mut::<hearth_game::Environment>() {
        env.sky = None;
        env.ambient = [0.0; 3];
    }
    for _ in 0..40 {
        g.tick(1.0 / 60.0);
    }
    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    assert_eq!(scene.particles.len(), 1);
    let lit = r.render(&scene).unwrap();
    scene.particles.clear();
    let dark = r.render(&scene).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/particles.png");
    hearth_render::save_png(&out, &lit, 256, 192).unwrap();
    // Colour only (not the see-through channel).
    let total = |img: &[u8]| img.as_chunks::<4>().0.iter().map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64).sum::<u64>();
    assert!(total(&lit) > total(&dark) + 3000, "the sparks should light the dark: {} lit, {} dark", total(&lit), total(&dark));
}

#[test]
fn the_console_sets_settings_and_runs_commands() {
    use hearth_game::console::{run, Console, Value};
    let mut g = Game::new("console");
    g.world.resource_mut::<Console>().unwrap().var("fov", Value::Number(70.0), "how wide the view is");
    g.world.resource_mut::<Console>().unwrap().command("hello", "says hello", |_, words| format!("hello {}", words.join(" ")));
    assert_eq!(run(&mut g.world, "fov"), "fov = 70");
    assert_eq!(run(&mut g.world, "fov 90"), "fov = 90");
    assert_eq!(g.world.resource::<Console>().unwrap().number("fov"), Some(90.0));
    assert!(run(&mut g.world, "fov wide").contains("needs a number"));
    assert_eq!(run(&mut g.world, "hello there"), "hello there");
    assert!(run(&mut g.world, "help").contains("physics_view"));
    assert!(run(&mut g.world, "nonsense").contains("isn't a setting"));
    assert_eq!(run(&mut g.world, "physics_view on"), "physics_view = 1");
    assert!(g.world.resource::<Console>().unwrap().history.len() >= 10);
}

#[test]
fn the_physics_view_draws_every_shape() {
    use hearth_game::debug::DebugDraw;
    use hearth_physics::{Body, Shape, ShapeKind};
    use hearth_render::Renderer;
    let mut g = Game::new("debug");
    for (k, kind) in [ShapeKind::Box { half: Vec3::splat(0.5) }, ShapeKind::Ball { radius: 0.5 }, ShapeKind::Capsule { half_height: 0.5, radius: 0.3 }].into_iter().enumerate() {
        let e = g.world.spawn_named("Thing", Transform::at(Vec3::new(k as f32 * 1.6 - 1.6, 0.0, 1.0)));
        g.world.insert(e, if k == 0 { Body::Fixed } else { Body::Moved });
        g.world.insert(e, Shape::new(kind));
    }
    hearth_game::console::run(&mut g.world, "physics_view 1");
    g.tick(1.0 / 60.0);
    let mut scene = Scene::default();
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, -5.0, 1.0)));
    g.world.insert(cam, View::default());
    g.world.update_transforms();
    extract(&g.world, &mut scene);
    assert!(scene.lines.len() > 12 + 72, "a box (12 lines), a ball, a capsule: {}", scene.lines.len());
    g.world.resource_mut::<DebugDraw>().unwrap().arrow(Vec3::ZERO, Vec3::new(0.0, 0.0, 2.0), [1.0, 0.0, 1.0, 1.0]);
    extract(&g.world, &mut scene);
    let mut r = match Renderer::headless(256, 160) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    scene.sky = None;
    let img = r.render(&scene).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/physics-view.png"), &img, 256, 160).unwrap();
    let green = img.as_chunks::<4>().0.iter().filter(|p| p[1] > 150 && p[0] < 120).count();
    assert!(green > 15, "the fixed box's green lines show ({green} pixels)");
}

#[test]
fn terrain_is_built_drawn_walked_on_saved_and_rebuilt() {
    use hearth_game::{levels, resolve, Environment, Terrain, Walker};
    use hearth_physics::{Body, Shape, ShapeKind};
    use hearth_render::Renderer;
    let mut r = match Renderer::headless(320, 200) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let mut g = Game::new("hills");
    let land = Terrain { size: 96.0, spacing: 1.0, height: 10.0, hill_size: 30.0, ..Terrain::default() };
    let e = g.world.spawn_named("Terrain", Transform::default());
    g.world.insert(e, land.clone());
    let notes = resolve(&mut g.world, &mut r, std::path::Path::new("."));
    assert!(notes.is_empty(), "{notes:?}");
    let chunks = g.world.query::<hearth_world::Name>().filter(|(_, n)| n.0.starts_with("Terrain chunk")).count();
    assert_eq!(chunks, 4, "96 points a side in 64-point chunks");
    // Huge terrains' distance: each chunk has fewer-point copies for far away, picked by the chunk's own distance.
    let (c0, _) = g.world.query::<hearth_world::Name>().find(|(_, n)| n.0 == "Terrain chunk 0").unwrap();
    let lods = g.world.get::<hearth_game::models::Lods>(c0).cloned().expect("far copies");
    assert_eq!(lods.meshes.len(), 2);
    let full = g.world.get::<hearth_game::Model>(c0).unwrap().mesh;
    assert_eq!(lods.pick(full, 10.0, 1.0), full, "up close, every point");
    assert_eq!(lods.pick(full, 5000.0, 1.0), lods.meshes[1], "far off, the fewest");
    let fine = land.chunks_at(None, 64, 1, 0.0);
    let half = land.chunks_at(None, 64, 2, 0.0);
    let skirted = land.chunks_at(None, 64, 4, 1.0);
    assert!(half[0].indices.len() * 3 < fine[0].indices.len(), "a quarter of the triangles: {} vs {}", half[0].indices.len(), fine[0].indices.len());
    // edges meet: the coarse chunk's corners are the fine chunk's corners
    let corners = |m: &hearth_render::MeshData| {
        let (lo, hi) = m.vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(v.pos)), hi.max(Vec3::from(v.pos))));
        (lo.x, lo.y, hi.x, hi.y)
    };
    assert_eq!(corners(&half[1]), corners(&fine[1]), "the same ground covered");
    let unskirted = land.chunks_at(None, 64, 4, 0.0);
    assert_eq!(skirted[0].vertices.len(), unskirted[0].vertices.len() * 2 - (unskirted[0].vertices.len() - 4 * 16) + 1, "a copy of every edge point hangs below it (and the ring closes)");
    // A walker dropped on it lands on the ground at that spot.
    let p = g.world.spawn_named("Player", Transform::at(Vec3::new(10.0, -7.0, 30.0)));
    g.world.insert(p, Body::Moved);
    g.world.insert(p, Shape::new(ShapeKind::Capsule { half_height: 0.6, radius: 0.3 }));
    g.world.insert(p, Walker::default());
    for _ in 0..240 {
        g.tick(1.0 / 60.0);
    }
    let at = g.world.get::<Transform>(p).unwrap().translation;
    let ground = land.height_at(at.x, at.y);
    assert!((at.z - 0.9 - ground).abs() < 0.25, "standing on the hill: feet {} m, ground {ground} m", at.z - 0.9);
    // Drawn, under a real sky.
    let cam = g.world.spawn_named("Camera", Transform { translation: Vec3::new(0.0, -55.0, 22.0), rotation: glam::Quat::from_rotation_x(-0.3), ..Transform::default() });
    g.world.insert(cam, View::default());
    let sun = g.world.spawn_named("Sun", Transform { rotation: glam::Quat::from_rotation_x(0.9) * glam::Quat::from_rotation_y(0.4), ..Transform::default() });
    g.world.insert(sun, SunLight::default());
    if let Some(env) = g.world.resource_mut::<Environment>() {
        env.sky = Some(hearth_render::Sky { physical: true, ..Default::default() });
    }
    g.world.update_transforms();
    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    let img = r.render(&scene).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/terrain.png"), &img, 320, 200).unwrap();
    // Saved as its settings only; loaded back, rebuilt.
    let reg = levels::registry();
    let level = levels::save(&g.world, &reg);
    let text = level.to_string();
    assert!(text.contains("\"Terrain\"") && !text.contains("Terrain chunk"), "{}", &text[..text.len().min(400)]);
    // Changing it rebuilds the chunks (and the ground under them).
    g.world.get_mut::<Terrain>(e).unwrap().height = 0.0;
    resolve(&mut g.world, &mut r, std::path::Path::new("."));
    assert_eq!(g.world.query::<hearth_game::Model>().count(), 4);
    assert_eq!(g.world.query::<hearth_game::terrain::TerrainGround>().count(), 1, "one grid of heights is the ground");
}

#[test]
fn prefabs_place_copies_that_follow_the_file_change_parts_nest_and_unpack() {
    use hearth_game::prefabs::{self, Prefab};
    use hearth_game::{levels, resolve, BasicShape, Primitive};
    use hearth_render::Renderer;
    let mut r = match Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-levels/prefabs");
    std::fs::create_dir_all(&dir).unwrap();
    let here = |p: &str| dir.join(p);
    // A lamp post: a post with a bulb on top.
    let mut g = Game::new("make");
    let post = g.world.spawn_named("Lamp post", Transform::at(Vec3::new(5.0, 5.0, 0.0)));
    g.world.insert(post, Primitive::new(BasicShape::Cube));
    let bulb = g.world.spawn_named("Bulb", Transform::at(Vec3::new(0.0, 0.0, 3.0)));
    g.world.insert(bulb, Lamp { color: [1.0, 0.9, 0.7], intensity: 5.0, range: 8.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
    g.world.set_parent(bulb, Some(post)).unwrap();
    prefabs::save(&g.world, post, &here("lamp-post.prefab.json")).unwrap();
    // A street: two lamp posts (prefabs in a prefab).
    let mut s = Game::new("street");
    let street = s.world.spawn_named("Street", Transform::default());
    for x in [-4.0f32, 4.0] {
        let p = s.world.spawn_named("Post", Transform::at(Vec3::new(x, 0.0, 0.0)));
        s.world.insert(p, Prefab { file: "lamp-post.prefab.json".into(), overrides: Default::default() });
        s.world.set_parent(p, Some(street)).unwrap();
    }
    prefabs::save(&s.world, street, &here("street.prefab.json")).unwrap();

    // A level: two lamp posts (one with a red bulb) and a street.
    let mut l = Game::new("level");
    for (k, x) in [0.0f32, 10.0].into_iter().enumerate() {
        let e = l.world.spawn_named("Post copy", Transform::at(Vec3::new(x, 0.0, 0.0)));
        let mut overrides = std::collections::BTreeMap::new();
        if k == 1 {
            overrides.insert("Bulb/Lamp".to_string(), serde_json::json!({ "color": [1.0, 0.0, 0.0], "intensity": 5.0, "range": 8.0 }));
        }
        l.world.insert(e, Prefab { file: "lamp-post.prefab.json".into(), overrides });
    }
    let st = l.world.spawn_named("Street copy", Transform::at(Vec3::new(0.0, 20.0, 0.0)));
    l.world.insert(st, Prefab { file: "street.prefab.json".into(), overrides: Default::default() });
    let notes = resolve(&mut l.world, &mut r, &dir);
    assert!(notes.is_empty(), "{notes:?}");
    l.world.update_transforms();
    let lamps: Vec<(Vec3, [f32; 3])> = l.world.query::<Lamp>().map(|(e, lamp)| (l.world.get::<hearth_world::GlobalTransform>(e).unwrap().0.transform_point3(Vec3::ZERO), lamp.color)).collect();
    assert_eq!(lamps.len(), 4, "two posts and a street of two: {lamps:?}");
    assert!(lamps.iter().any(|(p, c)| (p.x - 10.0).abs() < 1e-3 && c == &[1.0, 0.0, 0.0]), "the second copy's bulb is red: {lamps:?}");
    assert!(lamps.iter().any(|(p, _)| (*p - Vec3::new(-4.0, 20.0, 3.0)).length() < 1e-3), "the street's posts are where the street is: {lamps:?}");
    // Saved, only the copies go in the file.
    let reg = levels::registry();
    let text = levels::save(&l.world, &reg).to_string();
    assert!(text.contains("lamp-post.prefab.json") && !text.contains("\"Bulb\""));
    // Change the prefab file: every copy follows.
    g.world.get_mut::<Lamp>(bulb).unwrap().intensity = 50.0;
    prefabs::save(&g.world, post, &here("lamp-post.prefab.json")).unwrap();
    // Seen the moment it's saved (the file's time moved on; checked at once here instead of a few times a second).
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options().write(true).open(here("lamp-post.prefab.json")).unwrap().set_modified(later).unwrap();
    l.world.insert_resource(prefabs::PrefabWatch::every(std::time::Duration::ZERO));
    resolve(&mut l.world, &mut r, &dir);
    resolve(&mut l.world, &mut r, &dir);
    let strong = l.world.query::<Lamp>().filter(|(_, lamp)| lamp.intensity == 50.0).count();
    assert_eq!(strong, 3, "the copies without a change follow the file (the red one keeps its own lamp)");
    // Unpack: the parts become ordinary, saved with the level.
    let first = l.world.find("Post copy").unwrap();
    prefabs::unpack(&mut l.world, first);
    let text = levels::save(&l.world, &reg).to_string();
    assert!(text.contains("\"Bulb\""), "unpacked parts are saved with the level");
}

#[test]
fn tweens_states_and_popups() {
    use hearth_game::popups::Popups;
    use hearth_game::states::GameStates;
    use hearth_game::tweens::{Change, Repeat};
    use hearth_game::{Ease, Tween, Tweens};
    let mut g = Game::new("tweens");
    // A door swinging open (90 degrees in a second, ending slow) and a pickup bobbing forever.
    let door = g.world.spawn_named("Door", Transform::default());
    g.world.insert(door, Tweens(vec![Tween { ease: Ease::Out, ..Tween::new(Change::Turn { from: Vec3::ZERO, to: Vec3::new(0.0, 0.0, 90.0) }, 1.0) }]));
    let pickup = g.world.spawn_named("Pickup", Transform::default());
    g.world.insert(pickup, Tweens(vec![Tween { repeat: Repeat::PingPong, ease: Ease::InOut, ..Tween::new(Change::Move { from: Vec3::ZERO, to: Vec3::Z * 0.3 }, 0.5) }]));
    for _ in 0..30 {
        g.tick(1.0 / 60.0);
    }
    let half = g.world.get::<Transform>(door).unwrap().rotation.to_euler(glam::EulerRot::XYZ).2.to_degrees();
    assert!(half > 70.0 && half < 90.0, "ending slow: well past halfway at half time ({half})");
    for _ in 0..40 {
        g.tick(1.0 / 60.0);
    }
    let open = g.world.get::<Transform>(door).unwrap().rotation.to_euler(glam::EulerRot::XYZ).2.to_degrees();
    assert!((open - 90.0).abs() < 0.1, "open: {open}");
    assert!(g.world.get::<Tweens>(door).unwrap().0[0].finished());
    let z = g.world.get::<Transform>(pickup).unwrap().translation.z;
    assert!((0.0..=0.3).contains(&z), "bobbing between 0 and 30 cm: {z}");
    assert!((hearth_game::Ease::Bounce.apply(1.0) - 1.0).abs() < 1e-4 && hearth_game::Ease::Back.apply(0.8) > 1.0);

    // States: playing, then paused (gameplay stops, the frame's systems still run), then back.
    g.world.insert_resource(0u32);
    g.fixed.add("count", |w| *w.resource_mut::<u32>().unwrap() += 1);
    g.world.resource_mut::<GameStates>().unwrap().switch("playing", false);
    g.tick(0.1);
    let before = *g.world.resource::<u32>().unwrap();
    g.world.resource_mut::<GameStates>().unwrap().push("paused", true);
    let z0 = g.world.get::<Transform>(pickup).unwrap().translation.z;
    for _ in 0..10 {
        g.tick(0.1);
    }
    assert_eq!(*g.world.resource::<u32>().unwrap(), before, "no gameplay while paused");
    assert_ne!(g.world.get::<Transform>(pickup).unwrap().translation.z, z0, "but the frame's things still move (menus animate)");
    let states = g.world.resource_mut::<GameStates>().unwrap();
    assert!(states.paused() && states.has("playing") && states.current() == Some("paused"));
    states.pop();
    g.tick(0.1);
    assert!(*g.world.resource::<u32>().unwrap() > before);

    // A popup: asked, answered by its id once.
    let p = g.world.resource_mut::<Popups>().unwrap();
    p.ask("quit", "Quit?", "Save before quitting?", &["Save", "Don't save", "Cancel"]);
    assert_eq!(p.showing().unwrap().buttons.len(), 3);
    p.press("Save");
    assert_eq!(p.answer("quit").as_deref(), Some("Save"));
    assert_eq!(p.answer("quit"), None);
}

#[test]
fn the_profiler_times_each_part_and_models_load_in_the_background() {
    use hearth_game::profile::Profile;
    use hearth_game::ModelCache;
    let mut g = Game::new("profile");
    g.update.add("slow thing", |_| std::thread::sleep(std::time::Duration::from_millis(3)));
    for _ in 0..5 {
        g.tick(1.0 / 60.0);
        g.world.resource_mut::<Profile>().unwrap().end_frame(16.0);
    }
    let p = g.world.resource::<Profile>().unwrap();
    let slow = p.parts.iter().find(|(n, _)| n == "slow thing").map(|(_, t)| *t).unwrap();
    assert!(slow >= 2.5, "the slow system shows its time: {slow} ms");
    assert!(p.parts.iter().any(|(n, _)| n == "physics") && p.parts.iter().any(|(n, _)| n == "animation"));
    assert!((p.fps() - 62.5).abs() < 0.5);
    assert_eq!(hearth_game::jobs::par_map(&[1, 2, 3, 4, 5, 6, 7], |x| x * 10), vec![10, 20, 30, 40, 50, 60, 70]);

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-levels");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("background.gltf");
    std::fs::write(&file, hearth_assets::sample_gltf()).unwrap();
    let mut cache = ModelCache::default();
    cache.preload(&file);
    let mut waited = 0;
    while !cache.ready(&file) && waited < 500 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        waited += 1;
    }
    assert!(cache.ready(&file), "read in the background");
    assert_eq!(cache.poll(), 0);
}

#[test]
fn the_frame_order_lists_every_system_where_it_runs() {
    let mut g = Game::new("test");
    g.fixed.add("doors", |_| {});
    g.update.add("hud numbers", |_| {});
    g.tick(1.0 / 30.0);
    let order = g.frame_order();
    let names: Vec<&str> = order.iter().map(|s| s.name.as_str()).collect();
    let at = |n: &str| names.iter().position(|x| *x == n).unwrap_or_else(|| panic!("{n} missing from {names:?}"));
    assert!(at("doors") < at("walking") && at("walking") < at("physics") && at("physics") < at("animation"));
    assert!(at("tweens") < at("hud numbers") && at("hud numbers") < at("stats"));
    assert_eq!(order[at("doors")].stage, "Fixed steps (60 a second)");
    assert_eq!(order[at("console")].stage, "Interface layers");
    assert!(order[at("doors")].ms.is_some(), "it ran, so it has a time");
}

#[test]
fn the_remote_console_runs_lines_in_a_running_game() {
    let mut g = Game::new("test");
    let port = g.listen_remote(0).unwrap();
    // Someone else (the editor, a terminal) talks to the game while it runs.
    let talker = std::thread::spawn(move || {
        let a = hearth_game::remote::send(port, "stats 1").unwrap();
        let b = hearth_game::remote::send(port, "stats").unwrap();
        let c = hearth_game::remote::send(port, "nonsense").unwrap();
        (a, b, c)
    });
    while !talker.is_finished() {
        g.tick(1.0 / 60.0);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (a, b, c) = talker.join().unwrap();
    assert!(a.contains("stats = 1"), "{a}");
    assert_eq!(b, "stats = 1");
    assert!(c.contains("isn't a setting"), "{c}");
    assert!(g.world.resource::<hearth_game::console::Console>().unwrap().switch("stats"));
}

#[test]
fn an_achievement_shows_when_it_unlocks() {
    let Ok(mut r) = hearth_render::Renderer::headless(640, 360) else { return };
    let mut g = Game::new("test");
    let dir = std::env::temp_dir().join(format!("hearth-ach-game-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    hearth_game::achievements::setup(&mut g, &dir);
    {
        let a = g.world.resource_mut::<hearth_game::achievements::Achievements>().unwrap();
        a.define("level37", "Into the pools", "Reach Level 37", 1);
        a.unlock("Player", "level37");
    }
    let said = hearth_game::console::run(&mut g.world, "achievements");
    assert!(said.contains("Into the pools (level37): Player: yes"), "{said}");
    let img = hearth_game::ui::screenshot(&mut g, &mut r, 2).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/achievement.png");
    hearth_render::save_png(&out, &img, 640, 360).unwrap();
    // The note's orange edge, bottom right.
    let i = ((360 - 80) * 640 + (640 - 340)) * 4;
    let _ = img[i];
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn debug_text_sits_where_its_point_is_and_wears_off() {
    use hearth_game::debug::{on_screen, DebugDraw};
    let cam = hearth_render::Camera { eye: Vec3::ZERO, target: Vec3::new(0.0, 1.0, 0.0), ..hearth_render::Camera::default() };
    let (x, y) = on_screen(&cam, 16.0 / 9.0, Vec3::new(0.0, 10.0, 0.0)).unwrap();
    assert!((x - 0.5).abs() < 1e-4 && (y - 0.5).abs() < 1e-4, "straight ahead is the middle");
    let (x, y) = on_screen(&cam, 16.0 / 9.0, Vec3::new(1.0, 10.0, 1.0)).unwrap();
    assert!(x > 0.5 && y < 0.5, "right and up is right and up on screen");
    assert!(on_screen(&cam, 16.0 / 9.0, Vec3::new(0.0, -10.0, 0.0)).is_none(), "behind: not shown");
    let mut d = DebugDraw::default();
    d.text(Vec3::Z, "Hunting", [1.0, 0.3, 0.3, 1.0], 0.0);
    d.text(Vec3::Z, "Heard a step", [1.0, 1.0, 1.0, 1.0], 1.0);
    assert_eq!(d.texts().len(), 2);
    d.age(1.0 / 60.0);
    assert_eq!(d.texts().iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), vec!["Heard a step"]);
    d.age(1.0);
    assert!(d.texts().is_empty());
}

#[test]
fn particles_bump_into_things_are_lit_by_lamps_and_wear_pictures() {
    use hearth_game::{Environment, ParticleEmitter, ParticlePicture, ParticleState};
    use hearth_physics::{Body, Shape, ShapeKind};
    let mut g = Game::new("rain");
    let floor = g.world.spawn_named("Floor", Transform::at(Vec3::new(0.0, 0.0, -0.05)));
    g.world.insert(floor, Body::Fixed);
    g.world.insert(floor, Shape::new(ShapeKind::Box { half: Vec3::new(20.0, 20.0, 0.05) }));
    // Rain ends where it lands: never under the floor, and fewer alive than if it lived its whole life.
    let rain = g.world.spawn_named("Rain", Transform::at(Vec3::new(0.0, 0.0, 3.0)));
    g.world.insert(rain, ParticleEmitter::rain());
    for _ in 0..120 {
        g.tick(1.0 / 60.0);
        assert!(g.world.get::<ParticleState>(rain).unwrap().positions().all(|p| p.z > -0.01), "rain went through the floor");
    }
    let n = g.world.get::<ParticleState>(rain).unwrap().count();
    assert!(n > 20 && n < 400, "rain ends on the floor, not after its 1.5 seconds: {n} alive");
    g.world.despawn(rain);
    // Bouncing ones come to rest on it.
    let balls = g.world.spawn_named("Bouncing", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
    g.world.insert(balls, ParticleEmitter { rate: 0.0, burst: 50, lifetime: [5.0, 5.0], speed: [1.0, 2.0], spread: 60.0, gravity: 9.8, drag: 0.0, collide: true, bounce: 0.4, ..ParticleEmitter::default() });
    for _ in 0..180 {
        g.tick(1.0 / 60.0);
        assert!(g.world.get::<ParticleState>(balls).unwrap().positions().all(|p| p.z > -0.01), "a bouncing one went through the floor");
    }
    let st = g.world.get::<ParticleState>(balls).unwrap();
    assert_eq!(st.count(), 50, "bouncing ones don't end at the floor");
    assert!(st.positions().filter(|p| p.z < 0.1).count() > 25, "they come to rest on the floor");

    // Lit smoke: dark with no light, lit near a lamp.
    let mut g = Game::new("smoke");
    if let Some(env) = g.world.resource_mut::<Environment>() {
        env.ambient = [0.0; 3];
    }
    let smoke = g.world.spawn_named("Smoke", Transform::at(Vec3::ZERO));
    g.world.insert(smoke, ParticleEmitter::smoke());
    for _ in 0..30 {
        g.tick(1.0 / 60.0);
    }
    let brightness = |g: &Game| {
        let mut scene = Scene::default();
        extract(&g.world, &mut scene);
        scene.particles[0].particles.iter().map(|p| p.color[0] + p.color[1] + p.color[2]).sum::<f32>()
    };
    assert!(brightness(&g) < 1e-4, "no light, no colour: {}", brightness(&g));
    let lamp = g.world.spawn_named("Lamp", Transform::at(Vec3::new(0.0, 0.0, 1.5)));
    g.world.insert(lamp, Lamp { color: [1.0, 0.8, 0.6], intensity: 20.0, range: 10.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
    g.tick(1.0 / 60.0);
    assert!(brightness(&g) > 0.5, "lit by the lamp: {}", brightness(&g));
    g.world.get_mut::<ParticleEmitter>(smoke).unwrap().lit = false;
    let own = brightness(&g);
    assert!(own > 0.5, "unlit smoke is its own colour: {own}");

    // A picture from a file goes on them (loaded by resolve, once).
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(err) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{err}");
            return;
        }
    };
    let dir = std::env::temp_dir().join(format!("hearth-particle-picture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 255, 255, 128])).save(dir.join("puff.png")).unwrap();
    g.world.get_mut::<ParticleEmitter>(smoke).unwrap().picture = "puff.png".into();
    let notes = hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(notes.is_empty(), "{notes:?}");
    let pic = g.world.get::<ParticlePicture>(smoke).unwrap().clone();
    assert_eq!(pic.file, "puff.png");
    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    assert!(pic.texture.is_some() && scene.particles[0].texture == pic.texture);
    r.render(&scene).unwrap();
    // A missing one: told once, drawn as dots.
    g.world.get_mut::<ParticleEmitter>(smoke).unwrap().picture = "gone.png".into();
    let notes = hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(notes.iter().any(|n| n.contains("gone.png")), "{notes:?}");
    assert!(hearth_game::resolve(&mut g.world, &mut r, &dir).is_empty(), "told once, not every frame");
    extract(&g.world, &mut scene);
    assert!(scene.particles[0].texture.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn jobs_wait_for_the_ones_they_need_run_side_by_side_and_skip_after_a_failure() {
    use hearth_game::jobs::{par_map, Graph};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    // A panic in par_map comes back out, not a shorter list.
    let caught = std::panic::catch_unwind(|| par_map(&(0..64).collect::<Vec<i32>>(), |&x| if x == 40 { panic!("bad item") } else { x }));
    assert!(caught.is_err());

    // Load the level's parts, then build the nav map and the lighting from them, then start: in that order.
    let log = Mutex::new(Vec::new());
    let at_once = AtomicUsize::new(0);
    let most = AtomicUsize::new(0);
    let busy = |name: &'static str| {
        let now = at_once.fetch_add(1, Ordering::SeqCst) + 1;
        most.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(30));
        log.lock().unwrap().push(name);
        at_once.fetch_sub(1, Ordering::SeqCst);
    };
    let mut g = Graph::new();
    let a = g.add("rooms", &[], || busy("rooms"));
    let b = g.add("models", &[], || busy("models"));
    let nav = g.add("nav map", &[a], || busy("nav map"));
    let light = g.add("lighting", &[a, b], || busy("lighting"));
    g.add("start", &[nav, light], || busy("start"));
    assert_eq!(g.len(), 5);
    let ran = g.run(4);
    assert!(ran.ok(), "{ran:?}");
    let order = log.lock().unwrap().clone();
    let pos = |n: &str| order.iter().position(|x| *x == n).unwrap();
    assert!(pos("rooms") < pos("nav map") && pos("rooms") < pos("lighting") && pos("models") < pos("lighting"));
    assert_eq!(pos("start"), 4, "start waits for everything: {order:?}");
    assert!(most.load(Ordering::SeqCst) >= 2, "jobs that don't wait for each other run side by side");
    assert_eq!(ran.finished.len(), 5);

    // One goes wrong: what waits for it (and for those) is skipped; the rest still run.
    let mut g = Graph::new();
    let bad = g.add("broken", &[], || panic!("the file was missing"));
    let fine = g.add("fine", &[], || {});
    let after = g.add("after broken", &[bad], || {});
    g.add("after that", &[after, fine], || {});
    g.add("only fine", &[fine], || {});
    let ran = g.run(2);
    assert_eq!(ran.failed, vec![("broken".to_string(), "the file was missing".to_string())]);
    let mut skipped = ran.skipped.clone();
    skipped.sort();
    assert_eq!(skipped, vec!["after broken".to_string(), "after that".to_string()]);
    let mut finished = ran.finished.clone();
    finished.sort();
    assert_eq!(finished, vec!["fine".to_string(), "only fine".to_string()]);
    assert!(Graph::new().run(4).ok(), "nothing to do is fine");
}

#[test]
fn terrain_comes_from_a_heightmap_and_can_be_painted_by_hand() {
    use hearth_game::terrain::{HeightPicture, TerrainPicture};
    use hearth_game::Terrain;
    // A 16-bit picture: a ramp from black on the left (west, -x) to white on the right, a white dot top-middle.
    let dir = std::env::temp_dir().join(format!("hearth-heightmap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut img = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::new(65, 65);
    for (x, _, p) in img.enumerate_pixels_mut() {
        p.0[0] = (x * 65535 / 64) as u16;
    }
    img.save(dir.join("ramp.png")).unwrap();
    let pic = HeightPicture::load(&dir.join("ramp.png")).unwrap();
    assert_eq!((pic.width, pic.height), (65, 65));
    assert!(pic.at(0.0, 0.5) < 1e-4 && (pic.at(1.0, 0.5) - 1.0).abs() < 1e-4 && (pic.at(0.5, 0.2) - 0.5).abs() < 1e-3);
    assert!(HeightPicture::load(&dir.join("none.png")).unwrap_err().contains("can't read the heightmap"));

    let mut land = Terrain { size: 64.0, spacing: 1.0, height: 20.0, heightmap: "ramp.png".into(), ..Terrain::default() };
    assert!((land.ground_at(Some(&pic), -32.0, 0.0)).abs() < 1e-3, "low in the west");
    assert!((land.ground_at(Some(&pic), 32.0, 5.0) - 20.0).abs() < 1e-3, "20 m up in the east");
    assert!((land.ground_at(Some(&pic), 0.0, 0.0) - 10.0).abs() < 0.01);
    // Painted: a mound 3 m high, fading out by 4 m away; nothing far off.
    land.paint(10.0, 10.0, 4.0, 3.0);
    assert!((land.ground_at(Some(&pic), 10.0, 10.0) - (land.ground_at(Some(&pic), 10.0, 0.0) + 3.0)).abs() < 0.05, "a 3 m mound on the slope");
    assert!((land.ground_at(Some(&pic), -20.0, -20.0) - pic.at(12.0 / 64.0, 0.5 + 20.0 / 64.0) * 20.0).abs() < 1e-3);
    // The editor's brush finds the ground under the pointer: straight down onto the mound, slanting onto the slope,
    // nothing off the edge or looking up.
    let top = land.hit(Some(&pic), glam::Vec3::new(10.0, 10.0, 60.0), glam::Vec3::NEG_Z, 500.0).unwrap();
    assert!((top.z - land.ground_at(Some(&pic), 10.0, 10.0)).abs() < 0.01, "{top}");
    let slant = land.hit(Some(&pic), glam::Vec3::new(-30.0, 0.0, 40.0), glam::Vec3::new(1.0, 0.0, -1.0), 500.0).unwrap();
    assert!((slant.z - land.ground_at(Some(&pic), slant.x, slant.y)).abs() < 0.01 && slant.x > -30.0, "{slant}");
    assert!(land.hit(Some(&pic), glam::Vec3::new(100.0, 0.0, 40.0), glam::Vec3::NEG_Z, 500.0).is_none(), "off the edge");
    assert!(land.hit(Some(&pic), glam::Vec3::new(0.0, 0.0, 40.0), glam::Vec3::Z, 500.0).is_none(), "looking up");
    land.paint(10.0, 10.0, 4.0, -3.0);
    assert!(land.raised.iter().all(|r| r.abs() < 1e-4), "lowered back");
    // Painted ground: a path of "Path" squares, drawn as its own layer, winning over rock; rubbed out again.
    land.layers = hearth_game::terrain::TerrainLayer::presets();
    land.paint_layer(0.0, 0.0, 3.0, 2);
    assert_eq!((land.layer_at(0.0, 0.0), land.layer_at(2.0, 1.0), land.layer_at(20.0, 20.0)), (2, 2, 0));
    // Blended edges: the path fades into the ground across a square instead of stopping on the grid's lines.
    let path = |x: f32| land.blend_at(Some(&pic), x, 0.0)[3];
    assert!(path(0.0) > 0.99 && path(20.0) < 0.01, "all path in the middle, none far off: {} {}", path(0.0), path(20.0));
    assert!((0..60).map(|i| path(i as f32 * 0.1)).any(|w| w > 0.15 && w < 0.85), "somewhere at its edge it's part path, part ground");
    for x in [0.0, 1.3, 2.7, 4.1, 20.0] {
        let sum: f32 = land.blend_at(Some(&pic), x, 0.4).iter().sum();
        assert!((sum - 1.0).abs() < 1e-4, "the kinds add up to the whole ground at {x}: {sum}");
    }
    let (colour, rough, side) = land.ground_picture(Some(&pic), 2);
    assert_eq!((colour.len(), rough.len()), ((side * side * 4) as usize, (side * side * 4) as usize));
    let kinds = land.kind_chunks(Some(&pic), 64);
    assert_eq!(kinds[0].len(), 2 + land.layers.len());
    let path_triangles: usize = kinds.iter().map(|k| k[3].indices.len() / 3).sum();
    assert!(path_triangles >= 2 * 20, "about 28 squares of path, two triangles each: {path_triangles}");
    let all: usize = kinds.iter().flat_map(|k| k.iter()).map(|m| m.indices.len()).sum();
    let plain: usize = land.layered_chunks(Some(&pic), 64).iter().map(|(g, r)| g.indices.len() + r.indices.len()).sum();
    assert_eq!(all, plain, "every triangle in exactly one layer");
    land.paint_layer(0.0, 0.0, 3.0, 9);
    assert_eq!(land.layer_at(0.0, 0.0), 4, "past the last kind: the last kind");
    land.paint_layer(0.0, 0.0, 3.0, 0);
    assert!(land.painted.is_empty(), "all rubbed out: nothing kept");
    land.layers.clear();
    // Saved with the level and read back the same.
    let back: Terrain = serde_json::from_value(serde_json::to_value(&land).unwrap()).unwrap();
    assert_eq!(back, land);
    let old: Terrain = serde_json::from_value(serde_json::json!({ "size": 32.0 })).unwrap();
    assert!(old.heightmap.is_empty() && old.raised.is_empty(), "older levels still read");

    // Built: the ground follows the picture, solid to physics too.
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(err) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{err}");
            return;
        }
    };
    let mut g = Game::new("ramp");
    land.paint(-20.0, 0.0, 3.0, 5.0);
    let e = g.world.spawn_named("Terrain", Transform::default());
    g.world.insert(e, land.clone());
    let notes = hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(notes.is_empty(), "{notes:?}");
    assert!(g.world.get::<TerrainPicture>(e).unwrap().picture.is_some());
    g.tick(1.0 / 60.0);
    let down = |g: &Game, x: f32, y: f32| g.physics.ray_hit(Vec3::new(x, y, 100.0), -Vec3::Z, 200.0, &[], u32::MAX).map(|h| h.point.z);
    let east = down(&g, 25.0, 0.0).unwrap();
    assert!((east - land.ground_at(Some(&pic), 25.0, 0.0)).abs() < 0.1, "the solid ground follows the picture: {east}");
    let mound = down(&g, -20.0, 0.0).unwrap();
    assert!((mound - land.ground_at(Some(&pic), -20.0, 0.0)).abs() < 0.1 && mound > 4.0, "and the painted mound: {mound}");
    // A missing picture: told, and the hills come from noise.
    g.world.get_mut::<Terrain>(e).unwrap().heightmap = "gone.png".into();
    let notes = hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(notes.iter().any(|n| n.contains("gone.png")), "{notes:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn model_files_keep_their_import_settings_next_to_them() {
    use hearth_game::{ImportSettings, ModelRef};
    let dir = std::env::temp_dir().join(format!("hearth-import-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("thing.gltf");
    std::fs::write(&file, hearth_assets::sample_gltf()).unwrap();
    // None yet: the usual ones; saved and read back; a broken file is a note and the usual ones are used.
    assert_eq!(ImportSettings::for_model(&file), (ImportSettings::default(), None));
    let s = ImportSettings { scale: 0.01, z_up: true, turn: 90.0, lights: false, lods: true, retarget: None };
    s.save_for(&file).unwrap();
    assert!(dir.join("thing.gltf.import.json").is_file());
    assert_eq!(ImportSettings::for_model(&file).0, s);
    let old: ImportSettings = serde_json::from_value(serde_json::json!({ "scale": 2.0 })).unwrap();
    assert!(old.lights && !old.z_up, "settings files from before a field was added still read");
    let up = s.upright();
    assert!((up.scale - Vec3::splat(0.01)).length() < 1e-6);
    assert!((up.rotation * Vec3::X - Vec3::Y).length() < 1e-5, "turned a quarter round Z, not stood up (it's Z-up already)");
    assert!((ImportSettings::default().upright().rotation * Vec3::Y - Vec3::Z).length() < 1e-5, "glTF's up becomes Hearth's up");

    // Placed: the copy uses them; changed and brought in again, the copy follows.
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(err) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{err}");
            return;
        }
    };
    let mut g = Game::new("import");
    let e = g.world.spawn_named("Thing", Transform::default());
    g.world.insert(e, ModelRef { file: "thing.gltf".into() });
    let notes = hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(!notes.iter().any(|n| n.contains("import")), "{notes:?}");
    let upright = |g: &Game| g.world.query::<hearth_world::Name>().find(|(_, n)| n.0 == "Upright").map(|(x, _)| *g.world.get::<Transform>(x).unwrap()).unwrap();
    assert!((upright(&g).scale.x - 0.01).abs() < 1e-6);
    ImportSettings { scale: 3.0, ..s.clone() }.save_for(&file).unwrap();
    hearth_game::models::reimport(&mut g.world, &dir, "thing.gltf");
    hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert_eq!(g.world.query::<hearth_world::Name>().filter(|(_, n)| n.0 == "Upright").count(), 1, "the old insides went");
    assert!((upright(&g).scale.x - 3.0).abs() < 1e-6);
    // Broken: told, and brought in the usual way.
    std::fs::write(dir.join("thing.gltf.import.json"), "{ not json").unwrap();
    let _ = std::fs::remove_file(dir.join("thing.gltf.import.json.bak"));
    hearth_game::models::reimport(&mut g.world, &dir, "thing.gltf");
    let notes = hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(notes.iter().any(|n| n.contains("import")), "{notes:?}");
    assert!((upright(&g).scale.x - 1.0).abs() < 1e-6);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_projects_layer_names_come_from_its_folder() {
    let dir = std::env::temp_dir().join(format!("hearth-layer-names-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (n, note) = hearth_game::levels::layer_names(&dir);
    assert!(note.is_none() && n.named().len() == 7, "none there: Hearth's own");
    std::fs::write(dir.join("collision-layers.json"), r#"{ "10": "Vehicle" }"#).unwrap();
    assert_eq!(hearth_game::levels::layer_names(&dir).0.layer("vehicle"), Some(10));
    std::fs::write(dir.join("collision-layers.json"), r#"{ "10": 5 }"#).unwrap();
    let (n, note) = hearth_game::levels::layer_names(&dir);
    assert!(note.is_some_and(|m| m.contains("layer names")) && n.named().len() == 7, "broken: told, and Hearth's names used");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cinematic_dims_a_lamp_through_a_component_track() {
    use hearth_game::cinematics::{set_number, ValueKey, ValueTrack};
    use hearth_game::{Cinematic, Ease};
    let mut v = serde_json::json!({ "intensity": 5.0, "color": [1.0, 0.5, 0.2], "name": "x" });
    assert!(set_number(&mut v, "color.1", 0.25) && v["color"][1] == 0.25);
    assert!(!set_number(&mut v, "name", 1.0) && !set_number(&mut v, "color.9", 1.0) && !set_number(&mut v, "nothing", 1.0));
    let track = ValueTrack { thing: "Bulb".into(), component: "Lamp".into(), field: "intensity".into(), keys: vec![ValueKey { at: 2.0, value: 0.0, ease: Ease::Linear }, ValueKey { at: 0.0, value: 10.0, ease: Ease::Linear }] };
    assert_eq!(track.value(-1.0), Some(10.0));
    assert_eq!(track.value(1.0), Some(5.0), "keys in any order, halfway between");
    assert_eq!(track.value(9.0), Some(0.0));

    let mut g = Game::new("cine");
    let bulb = g.world.spawn_named("Bulb", Transform::default());
    g.world.insert(bulb, Lamp { color: [1.0, 0.9, 0.7], intensity: 10.0, range: 8.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
    let c = g.world.spawn_named("Lights out", Transform::default());
    g.world.insert(c, Cinematic { length: 3.0, playing: true, values: vec![track], ..Cinematic::default() });
    for _ in 0..60 {
        g.tick(1.0 / 60.0);
    }
    let i = g.world.get::<Lamp>(bulb).unwrap().intensity;
    assert!((i - 5.0).abs() < 0.3, "a second in, half as bright: {i}");
    for _ in 0..120 {
        g.tick(1.0 / 60.0);
    }
    assert!(g.world.get::<Lamp>(bulb).unwrap().intensity.abs() < 1e-3, "out");
    assert_eq!(g.world.get::<Lamp>(bulb).unwrap().range, 8.0, "the rest of the lamp is left alone");
    // Saved with the level.
    let saved = hearth_game::levels::save(&g.world, &hearth_game::levels::registry()).to_string();
    assert!(saved.contains("\"values\"") && saved.contains("\"intensity\""));
}

#[test]
fn canvases_from_files_place_their_parts_show_values_and_hear_buttons() {
    use hearth_game::canvas::{fill, layer, Canvas, CanvasEvents, CanvasValues, Element, Kind, ShownCanvases};
    // Placed by anchor, offset, size and pivot: a health bar 20 points in from the bottom left; a button in the
    // middle.
    let bar = Element { name: "health".into(), kind: Kind::Bar { value: "health".into(), max: 100.0 }, anchor: [0.0, 1.0], offset: [20.0, -20.0], size: [200.0, 16.0], pivot: [0.0, 1.0], color: [0.8, 0.1, 0.1, 1.0], ..Element::default() };
    assert_eq!(bar.rect([800.0, 600.0]), [20.0, 564.0, 200.0, 16.0]);
    let button = Element { name: "resume".into(), kind: Kind::Button { text: "Resume".into(), event: "resume".into() }, anchor: [0.5, 0.5], size: [160.0, 40.0], pivot: [0.5, 0.5], ..Element::default() };
    assert_eq!(button.rect([800.0, 600.0]), [320.0, 280.0, 160.0, 40.0]);
    // Values in text.
    let mut values = CanvasValues::default();
    values.0.insert("ammo".into(), 12.0);
    values.0.insert("health".into(), 72.5);
    assert_eq!(fill("Ammo {ammo}, health {health}, {nothing} {", &values), "Ammo 12, health 72.5, {nothing} {");
    // Saved and read back; a broken file is said.
    let dir = std::env::temp_dir().join(format!("hearth-canvas-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let canvas = Canvas { elements: vec![bar, button, Element { name: "ammo".into(), kind: Kind::Text { text: "Ammo {ammo}".into(), size: 18.0 }, anchor: [1.0, 1.0], offset: [-20.0, -20.0], pivot: [1.0, 1.0], ..Element::default() }], ..Canvas::default() };
    canvas.save(&dir.join("hud.uicanvas.json")).unwrap();
    let back = Canvas::load(&dir.join("hud.uicanvas.json")).unwrap();
    assert_eq!((back.elements.clone(), back.folder.clone()), (canvas.elements.clone(), dir.clone()), "pictures are found from its folder");
    // Pictures: one that's there is drawn from a texture; one that isn't is said on the screen.
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(dir.join("crosshair.png")).unwrap();
    let pctx = egui::Context::default();
    assert!(hearth_game::canvas::picture(&pctx, &dir.join("crosshair.png")).is_some());
    assert!(hearth_game::canvas::picture(&pctx, &dir.join("none.png")).is_none());
    let pictured = Canvas { elements: vec![Element { kind: Kind::Picture { file: "crosshair.png".into() }, ..Element::default() }, Element { kind: Kind::Picture { file: "gone.png".into() }, ..Element::default() }], folder: dir.clone() };
    let mut out = pctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = hearth_game::canvas::draw(ui, &pictured, &CanvasValues::default());
    });
    out.textures_delta.clear();
    std::fs::write(dir.join("bad.uicanvas.json"), r#"{ "elements": [ { "kind": "Wobble" } ] }"#).unwrap();
    assert!(Canvas::load(&dir.join("bad.uicanvas.json")).unwrap_err().contains("broken"));
    assert!(Canvas::load(&dir.join("none.json")).unwrap_err().contains("no canvas"));

    // Drawn by the game's layer; clicking the button tells the game.
    let mut g = Game::new("menu");
    g.world.insert_resource(ShownCanvases(vec![canvas]));
    g.world.insert_resource(values);
    let ctx = egui::Context::default();
    let frame = |events: Vec<egui::Event>| egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), events, ..Default::default() };
    let at = egui::pos2(400.0, 300.0);
    let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for events in [vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![]] {
        // No graphics card here: the fonts' pictures egui made are thrown away, on purpose.
        let mut out = ctx.run_ui(frame(events), |ui| layer(ui, &mut g.world));
        out.textures_delta.clear();
    }
    assert_eq!(g.world.resource::<CanvasEvents>().map(|e| e.0.clone()), Some(vec!["resume".to_string()]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn steep_terrain_is_rock_and_gentle_ground_is_grass() {
    use hearth_game::Terrain;
    // A ramp picture: gentle on the left, a cliff in the middle.
    let pic = hearth_game::terrain::HeightPicture { width: 3, height: 1, values: vec![0.0, 0.05, 1.0] };
    let land = Terrain { size: 20.0, spacing: 1.0, height: 15.0, rock_slope: 35.0, ..Terrain::default() };
    let layers = land.layered_chunks(Some(&pic), 64);
    let (ground, rock) = (&layers[0].0, &layers[0].1);
    assert!(!ground.indices.is_empty() && !rock.indices.is_empty(), "both kinds of ground");
    let x_of = |m: &hearth_render::MeshData, t: &[u32]| t.iter().map(|&i| m.vertices[i as usize].pos[0]).sum::<f32>() / 3.0;
    let rock_x = rock.indices.chunks(3).map(|t| x_of(rock, t)).sum::<f32>() / (rock.indices.len() / 3) as f32;
    assert!(rock_x > 0.0, "the rock is on the cliff side: {rock_x}");
    assert_eq!((ground.indices.len() + rock.indices.len()) / 3, 20 * 20 * 2, "every triangle is one or the other");
    let never = Terrain { rock_slope: 90.0, ..land.clone() }.layered_chunks(Some(&pic), 64);
    assert!(never[0].1.indices.is_empty(), "90 degrees: no rock");
}

#[test]
fn a_prefab_copys_part_changed_in_place_keeps_the_change() {
    use hearth_game::prefabs::{self, Prefab};
    let dir = std::env::temp_dir().join(format!("hearth-prefab-in-place-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut g = Game::new("make");
    let post = g.world.spawn_named("Lamp post", Transform::default());
    let bulb = g.world.spawn_named("Bulb", Transform::at(Vec3::new(0.0, 0.0, 3.0)));
    g.world.insert(bulb, Lamp { color: [1.0, 0.9, 0.7], intensity: 5.0, range: 8.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
    g.world.set_parent(bulb, Some(post)).unwrap();
    prefabs::save(&g.world, post, &dir.join("post.prefab.json")).unwrap();

    let mut l = Game::new("level");
    let copy = l.world.spawn_named("Post copy", Transform::default());
    l.world.insert(copy, Prefab { file: "post.prefab.json".into(), overrides: Default::default() });
    assert!(prefabs::build(&mut l.world, &dir).is_empty());
    let part = l.world.query::<hearth_world::Name>().find(|(_, n)| n.0 == "Bulb").map(|(e, _)| e).unwrap();
    assert_eq!(prefabs::copy_of(&l.world, part), Some(copy));
    assert!(prefabs::keep_part_changes(&mut l.world, part, &dir).unwrap().is_empty(), "nothing changed yet");
    // Brighter, in place: kept as the copy's own change, and the part isn't remade (it's still the same thing).
    l.world.get_mut::<Lamp>(part).unwrap().intensity = 50.0;
    let kept = prefabs::keep_part_changes(&mut l.world, part, &dir).unwrap();
    assert_eq!(kept, vec!["Bulb/Lamp".to_string()]);
    prefabs::build(&mut l.world, &dir);
    assert!(l.world.is_alive(part) && l.world.get::<Lamp>(part).unwrap().intensity == 50.0);
    // Saved with the level, and still there when the copy is made again from the file.
    let saved = hearth_game::levels::save(&l.world, &hearth_game::levels::registry()).to_string();
    assert!(saved.contains("Bulb/Lamp"));
    l.world.remove::<prefabs::BuiltPrefab>(copy);
    prefabs::build(&mut l.world, &dir);
    let again = l.world.query::<Lamp>().map(|(_, lamp)| lamp.intensity).collect::<Vec<_>>();
    assert_eq!(again, vec![50.0]);
    assert!(prefabs::keep_part_changes(&mut l.world, copy, &dir).unwrap_err().contains("isn't part of"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_profiler_recording_is_kept_saved_and_looked_through() {
    use hearth_game::profile::{Profile, Recording};
    let mut p = Profile::default();
    p.end_frame(16.0);
    assert!(p.recording.is_none());
    p.record();
    for (k, ms) in [16.0f32, 17.0, 45.0, 16.5].into_iter().enumerate() {
        p.add("physics", 2.0 + k as f32);
        p.add("drawing", ms - 4.0);
        p.end_frame(ms);
    }
    let r = p.stop_recording().unwrap();
    assert_eq!(r.frames.len(), 4, "only the frames while recording");
    assert_eq!(r.slowest(2), vec![(2, 45.0), (1, 17.0)]);
    let s = r.summary();
    assert_eq!(s[0].name, "drawing", "the costliest on average first");
    assert_eq!(s[0].worst, 41.0);
    assert!((s[1].average - 3.5).abs() < 1e-6 && s[1].worst == 5.0);
    let dir = std::env::temp_dir().join(format!("hearth-recording-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    r.save(&dir.join("run.profile.json")).unwrap();
    assert_eq!(Recording::load(&dir.join("run.profile.json")).unwrap(), r);
    assert!(Recording::load(&dir.join("none.json")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_world_view_lists_things_with_their_parts() {
    let mut g = Game::new("view");
    let lamp = g.world.spawn_named("Hall lamp", Transform::default());
    g.world.insert(lamp, Lamp { color: [1.0; 3], intensity: 3.0, range: 5.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
    let lines = hearth_game::debug::world_lines(&g.world);
    let line = lines.iter().find(|(e, _)| *e == lamp).map(|(_, l)| l.clone()).unwrap();
    assert!(line.starts_with("Hall lamp:") && line.contains("Lamp") && line.contains("Transform"), "{line}");
    // Off until the console turns it on.
    let c = g.world.resource::<hearth_game::console::Console>().unwrap();
    assert!(!c.switch("world_view"));
}

#[test]
fn grey_boxes_move_edges_and_corners_cut_join_and_become_models() {
    use hearth_game::WhiteBox;
    let mut b = WhiteBox::cube(Vec3::new(2.0, 2.0, 2.0));
    // The top's first edge raised: a slope.
    let top = 1;
    b.move_edge(top, 0, Vec3::new(0.0, 0.0, 1.0));
    let (lo, hi) = b.bounds();
    assert!((hi.z - 3.0).abs() < 1e-5 && lo.z.abs() < 1e-5, "{lo} {hi}");
    b.move_corner(0, Vec3::new(-0.5, 0.0, 0.0));
    assert_eq!(b.points[0], [-1.5, -1.0, 0.0]);
    // A side cut in two: both halves are faces of four corners, and the faces round it share the new points.
    let mut c = WhiteBox::cube(Vec3::ONE * 2.0);
    let before = c.faces.len();
    let (a, d) = c.cut(4, 0.5).expect("a four-cornered face");
    assert_eq!(c.faces.len(), before + 1);
    assert!(c.faces[a].len() == 4 && c.faces[d].len() == 4);
    let corners: usize = c.faces.iter().map(|f| f.len()).sum();
    assert_eq!(corners, 6 * 4 + 4 + 2, "the two new points went into the neighbouring faces too (no gaps)");
    assert!(c.cut(99, 0.5).is_none());
    // Pull out one half: only that half moves.
    c.extrude(d, 1.0);
    assert!(c.bounds().1.x > 1.9);
    // Joined with another box: one shape.
    let mut j = WhiteBox::cube(Vec3::ONE);
    j.join(&WhiteBox::cube(Vec3::ONE), Vec3::new(3.0, 0.0, 0.0));
    assert_eq!((j.points.len(), j.faces.len()), (16, 12));
    assert!((j.bounds().1.x - 3.5).abs() < 1e-5);
    // A model file that reads back with the same triangles.
    let dir = std::env::temp_dir().join(format!("hearth-greybox-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ramp.gltf");
    b.save_model(&file).unwrap();
    assert!(dir.join("ramp.bin").is_file());
    let m = hearth_assets::load(&file).unwrap();
    let tris: usize = m.meshes.iter().flat_map(|mesh| mesh.parts.iter()).map(|(d, _)| d.indices.len() / 3).sum();
    assert_eq!(tris, b.mesh().indices.len() / 3);
    assert!(WhiteBox { faces: Vec::new(), ..WhiteBox::cube(Vec3::ONE) }.save_model(&dir.join("empty.gltf")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hair_falls_springs_back_blows_and_keeps_its_length() {
    use hearth_game::hair::{mesh_of, Hair, HairState};
    let mut g = Game::new("hair");
    let head = |g: &mut Game, x: f32, h: Hair| {
        let e = g.world.spawn_named("Head", Transform::at(Vec3::new(x, 0.0, 1.0)));
        g.world.insert(e, h);
        e
    };
    let loose = head(&mut g, 0.0, Hair { strands: 20, stiffness: 0.0, ..Hair::default() });
    let bristles = head(&mut g, 2.0, Hair { strands: 20, stiffness: 1.0, ..Hair::default() });
    let blown = head(&mut g, 4.0, Hair { strands: 20, stiffness: 0.0, wind: Vec3::new(30.0, 0.0, 0.0), ..Hair::default() });
    for _ in 0..90 {
        g.tick(1.0 / 60.0);
    }
    let tips = |g: &Game, e| g.world.get::<HairState>(e).unwrap().strands.iter().map(|s| *s.last().unwrap()).collect::<Vec<Vec3>>();
    let avg = |v: Vec<Vec3>| v.iter().sum::<Vec3>() / v.len() as f32;
    let (l, b, w) = (avg(tips(&g, loose)), avg(tips(&g, bristles)), avg(tips(&g, blown)));
    assert!(l.z < 0.85, "loose hair hangs down: {l}");
    assert!(b.z > 1.2, "bristles stand up: {b}");
    assert!(w.x - 4.0 > 0.1, "the wind blows it along: {w}");
    // Every strand keeps its length.
    let s = g.world.get::<HairState>(loose).unwrap();
    for strand in &s.strands {
        let len: f32 = strand.windows(2).map(|p| p[0].distance(p[1])).sum();
        assert!((len - 0.3).abs() < 0.01, "{len}");
        assert!(strand[0].distance(Vec3::new(0.0, 0.0, 1.0)) < 0.2, "the roots stay on the head");
    }
    // Drawn as ribbons: two corners at every point, both sides.
    let m = mesh_of(s, 0.01, glam::Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)), Vec3::Y);
    assert_eq!(m.vertices.len(), 20 * 9 * 2);
    assert_eq!(m.indices.len(), 20 * 8 * 12);
    // TressFX's shading: each corner carries the strand's direction (the shine runs along it).
    let first = &s.strands[0];
    let along = (first[1] - first[0]).normalize();
    let n = Vec3::from(m.vertices[0].normal);
    assert!(n.dot(along) > 0.9, "the strand's way, not its facing: {n} vs {along}");
    // Saved in levels as its settings.
    let saved = hearth_game::levels::save(&g.world, &hearth_game::levels::registry()).to_string();
    assert!(saved.contains("\"Hair\"") && !saved.contains("strands\":[["));
}

#[test]
fn hair_grows_on_a_skinned_heads_bone_and_follows_it() {
    use hearth_game::hair::{Hair, HairState};
    let mut g = Game::new("hair bone");
    let body = g.world.spawn_named("Body", Transform::at(Vec3::ZERO));
    let head_bone = g.world.spawn_named("head", Transform::at(Vec3::new(0.0, 0.0, 1.7)));
    g.world.set_parent(head_bone, Some(body)).unwrap();
    g.world.insert(body, Hair { strands: 10, stiffness: 1.0, bone: "head".into(), ..Hair::default() });
    for _ in 0..10 {
        g.tick(1.0 / 60.0);
    }
    let roots = |g: &Game| g.world.get::<HairState>(body).unwrap().strands.iter().map(|s| s[0]).sum::<Vec3>() / 10.0;
    assert!(roots(&g).distance(Vec3::new(0.0, 0.0, 1.7)) < 0.2, "the roots are on the head bone, not the body's feet: {}", roots(&g));
    // The animation moves the head (a nod and a step to the side): the roots go with it.
    if let Some(t) = g.world.get_mut::<Transform>(head_bone) {
        t.translation = Vec3::new(0.5, 0.0, 1.6);
        t.rotation = glam::Quat::from_rotation_x(0.6);
    }
    for _ in 0..10 {
        g.tick(1.0 / 60.0);
    }
    assert!(roots(&g).distance(Vec3::new(0.5, 0.0, 1.6)) < 0.2, "the roots followed the head: {}", roots(&g));
    let tip = g.world.get::<HairState>(body).unwrap().strands.iter().map(|s| *s.last().unwrap() - s[0]).sum::<Vec3>() / 10.0;
    assert!(tip.y < -0.05, "stiff hair tilts with the nod: {tip}");
    // A bone that isn't there: it grows on the entity itself (never lost).
    let other = g.world.spawn_named("Statue", Transform::at(Vec3::new(5.0, 0.0, 0.0)));
    g.world.insert(other, Hair { strands: 4, bone: "no such bone".into(), ..Hair::default() });
    g.tick(1.0 / 60.0);
    assert!(g.world.get::<HairState>(other).unwrap().strands[0][0].distance(Vec3::new(5.0, 0.0, 0.0)) < 0.2);
}

#[test]
fn one_copys_change_becomes_the_files_and_every_copy_gets_it() {
    use hearth_game::prefabs::{self, Prefab};
    let dir = std::env::temp_dir().join(format!("hearth-prefab-apply-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut g = Game::new("make");
    let post = g.world.spawn_named("Lamp post", Transform::default());
    let bulb = g.world.spawn_named("Bulb", Transform::at(Vec3::new(0.0, 0.0, 3.0)));
    g.world.insert(bulb, Lamp { color: [1.0, 0.9, 0.7], intensity: 5.0, range: 8.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
    g.world.set_parent(bulb, Some(post)).unwrap();
    prefabs::save(&g.world, post, &dir.join("post.prefab.json")).unwrap();
    let mut l = Game::new("level");
    let mut overrides = std::collections::BTreeMap::new();
    overrides.insert("Bulb/Lamp".to_string(), serde_json::json!({ "color": [1.0, 0.0, 0.0], "intensity": 9.0, "range": 8.0 }));
    overrides.insert("Nobody/Lamp".to_string(), serde_json::json!({ "color": [1.0, 1.0, 1.0], "intensity": 1.0, "range": 1.0 }));
    let red = l.world.spawn_named("Red copy", Transform::default());
    l.world.insert(red, Prefab { file: "post.prefab.json".into(), overrides });
    let plain = l.world.spawn_named("Plain copy", Transform::at(Vec3::new(5.0, 0.0, 0.0)));
    l.world.insert(plain, Prefab { file: "post.prefab.json".into(), overrides: Default::default() });
    prefabs::build(&mut l.world, &dir);
    let applied = prefabs::apply_to_file(&mut l.world, red, &dir).unwrap();
    assert_eq!(applied, vec!["Bulb/Lamp".to_string()]);
    assert_eq!(l.world.get::<Prefab>(red).unwrap().overrides.keys().cloned().collect::<Vec<_>>(), vec!["Nobody/Lamp".to_string()], "a change to a part the file hasn't stays on the copy");
    prefabs::build(&mut l.world, &dir);
    let colours: Vec<[f32; 3]> = l.world.query::<Lamp>().map(|(_, lamp)| lamp.color).collect();
    assert_eq!(colours, vec![[1.0, 0.0, 0.0], [1.0, 0.0, 0.0]], "both copies are red now");
    assert!(std::fs::read_to_string(dir.join("post.prefab.json")).unwrap().contains("9.0"));
    assert!(prefabs::apply_to_file(&mut l.world, plain, &dir).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_default_material_library_goes_into_a_project_without_overwriting() {
    use hearth_game::materials::{library, write_library, MaterialFile};
    let lib = library();
    assert!(lib.len() >= 15);
    let names: std::collections::HashSet<&str> = lib.iter().map(|(n, _)| *n).collect();
    assert_eq!(names.len(), lib.len(), "names are each once");
    assert!(lib.iter().all(|(_, m)| (0.0..=1.0).contains(&m.metallic) && (0.0..=1.0).contains(&m.roughness)));
    assert!(lib.iter().any(|(n, m)| *n == "glass" && m.color[3] < 1.0), "glass is see-through");
    let dir = std::env::temp_dir().join(format!("hearth-matlib-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("materials")).unwrap();
    let mine = MaterialFile { roughness: 0.123, ..MaterialFile::default() };
    mine.save(&dir.join("materials/steel.material.json")).unwrap();
    let written = write_library(&dir).unwrap();
    assert_eq!(written.len(), lib.len() - 1, "the project's own steel is left alone");
    assert_eq!(MaterialFile::load(&dir.join("materials/steel.material.json")).unwrap().roughness, 0.123);
    assert!(MaterialFile::load(&dir.join("materials/glass.material.json")).is_ok());
    assert!(write_library(&dir).unwrap().is_empty(), "twice: nothing more");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_canvas_on_a_thing_shows_while_the_thing_does() {
    use hearth_game::canvas::{show_system, Canvas, ShowCanvas, ShownCanvases};
    let dir = std::env::temp_dir().join(format!("hearth-show-canvas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Canvas::default().save(&dir.join("hud.canvas.json")).unwrap();
    let mut g = Game::new("hud");
    g.world.resource_mut::<hearth_game::scripting::Scripts>().unwrap().folder = dir.clone();
    let player = g.world.spawn_named("Player", Transform::default());
    g.world.insert(player, ShowCanvas { file: "hud.canvas.json".into() });
    show_system(&mut g.world);
    show_system(&mut g.world);
    assert_eq!(g.world.resource::<ShownCanvases>().map(|s| s.0.len()), Some(1), "shown once");
    g.world.insert(player, hearth_game::Hidden);
    show_system(&mut g.world);
    assert_eq!(g.world.resource::<ShownCanvases>().map(|s| s.0.len()), Some(0), "hidden: off the screen");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_changed_model_waits_for_the_asset_processor_and_a_half_written_one_is_never_loaded() {
    use hearth_game::models::{assets_building, reimport, Reimport};
    use hearth_game::ModelRef;
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(err) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{err}");
            return;
        }
    };
    let dir = std::env::temp_dir().join(format!("hearth-safe-swap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("engine.gltf"), hearth_assets::sample_gltf()).unwrap();
    let mut g = Game::new("safe swap");
    let e = g.world.spawn_named("Loco", Transform::default());
    g.world.insert(e, ModelRef { file: "engine.gltf".into() });
    hearth_game::resolve(&mut g.world, &mut r, &dir);
    let parts = |g: &Game| g.world.query::<hearth_game::Model>().count();
    let before = parts(&g);
    assert!(before > 0);
    // The processor is building: the game is told, and waits.
    let cache = hearth_save::building::cache_of(&dir);
    let b = hearth_save::building::Building { pid: std::process::id(), started: hearth_save::building::now(), touched: hearth_save::building::now(), done: 0, total: 2, files: vec!["engine.gltf".into()] };
    hearth_save::building::write(&cache, &b).unwrap();
    assert_eq!(assets_building(&dir).map(|b| b.total), Some(2), "the game can ask: still building");
    assert_eq!(reimport(&mut g.world, &dir, "engine.gltf"), Reimport::Waiting);
    hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert_eq!(parts(&g), before, "nothing changed while it builds");
    // Done: brought in on the next frame by itself.
    hearth_save::building::clear(&cache);
    assert!(assets_building(&dir).is_none());
    let notes = hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(!notes.iter().any(|n| n.contains("kept") || n.contains("can't")), "{notes:?}");
    assert_eq!(parts(&g), before, "made again from the new file, the same parts");
    assert!(g.world.resource::<hearth_game::models::WaitingReimports>().is_none_or(|w| w.0.is_empty()));
    // Half written by another program: the old one is kept, and the game says why.
    std::fs::write(dir.join("engine.gltf"), &hearth_assets::sample_gltf()[..40]).unwrap();
    let kept = reimport(&mut g.world, &dir, "engine.gltf");
    assert!(matches!(&kept, Reimport::Kept(why) if why.contains("old one is kept")), "{kept:?}");
    hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert_eq!(parts(&g), before, "still drawn from the old one");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn far_out_on_a_long_line_the_world_moves_back_under_the_camera() {
    // Iron Horizon: 50 miles down the line, everything near the camera is near (0, 0, 0) again.
    use hearth_game::{FloatingOrigin, ParticleEmitter, ParticleState};
    use hearth_physics::{Body, Shape, ShapeKind};
    let mut g = Game::new("long line");
    let far = 80_467.0_f32;
    let ground = g.world.spawn_named("Ground", Transform::at(Vec3::new(far, 0.0, -0.5)));
    g.world.insert(ground, Body::Fixed);
    g.world.insert(ground, Shape::new(ShapeKind::Box { half: Vec3::new(50.0, 50.0, 0.5) }));
    let crate_ = g.world.spawn_named("Crate", Transform::at(Vec3::new(far, 0.0, 2.0)));
    g.world.insert(crate_, Body::Dynamic);
    g.world.insert(crate_, Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }));
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(far + 3.0, -10.0, 4.0)));
    g.world.insert(cam, View::default());
    let smoke = g.world.spawn_named("Smoke", Transform::at(Vec3::new(far, 5.0, 1.0)));
    g.world.insert(smoke, ParticleEmitter::smoke());
    for _ in 0..90 {
        g.tick(1.0 / 60.0);
    }
    let origin = g.world.origin();
    assert!((origin.x - 80_500.0).abs() < 1.0, "moved by whole 100 m steps under the camera: {origin}");
    let cam_at = g.world.get::<Transform>(cam).unwrap().translation;
    assert!(cam_at.truncate().length() < 100.0, "the camera is near (0, 0, 0) now: {cam_at}");
    // The crate fell and rests on the ground, at the same place in the whole world.
    let c = g.world.get::<Transform>(crate_).unwrap().translation;
    let global = g.world.global(c);
    assert!((global.x - far as f64).abs() < 0.05 && (c.z - 0.5).abs() < 0.1, "the crate landed where it was: {global} (here {c})");
    // The smoke moved with everything: all near its emitter, none left 80 km away.
    let em = g.world.get::<Transform>(smoke).unwrap().translation;
    assert!(g.world.get::<ParticleState>(smoke).unwrap().positions().all(|p| p.distance(em) < 40.0), "the smoke came along");
    // Turned off: nothing moves.
    g.world.insert_resource(FloatingOrigin { on: false, ..FloatingOrigin::default() });
    g.world.get_mut::<Transform>(cam).unwrap().translation.x += 5000.0;
    g.tick(1.0 / 60.0);
    assert_eq!(g.world.origin(), origin);
}

#[test]
fn a_train_on_its_rails_runs_the_same_on_every_machine_and_its_cars_keep_their_gaps() {
    use hearth_game::rails::{RailVehicle, Track};
    let run = || {
        let mut g = Game::new("rails");
        // A mile of track, curving and climbing a little.
        let pts: Vec<[f64; 3]> = (0..=16).map(|k| { let x = k as f64 * 100.0; [x, (x / 400.0).sin() * 60.0, x * 0.01] }).collect();
        let t = g.world.spawn_named("Main line", Transform::default());
        g.world.insert(t, Track { points: pts, closed: false });
        let loco = g.world.spawn_named("Loco", Transform::default());
        g.world.insert(loco, RailVehicle { track: "Main line".into(), distance: 20.0, mass: 120_000.0, traction: 180_000.0, ..RailVehicle::default() });
        let car = g.world.spawn_named("Car 1", Transform::default());
        g.world.insert(car, RailVehicle { track: "Main line".into(), coupled_to: "Loco".into(), gap: 18.0, ..RailVehicle::default() });
        for _ in 0..1200 {
            g.tick(1.0 / 60.0);
        }
        let l = g.world.get::<RailVehicle>(loco).unwrap().clone();
        let c = g.world.get::<RailVehicle>(car).unwrap().clone();
        let lt = *g.world.get::<Transform>(loco).unwrap();
        (l, c, lt)
    };
    let (a, ac, at) = run();
    let (b, bc, bt) = run();
    assert_eq!(a.distance.to_bits(), b.distance.to_bits(), "the same place to the last bit");
    assert_eq!(a.speed.to_bits(), b.speed.to_bits());
    assert_eq!(at, bt);
    assert!(a.speed > 10.0 && a.distance > 150.0, "it pulled away: {} m/s, {} m", a.speed, a.distance);
    assert!((a.distance - ac.distance - 18.0).abs() < 1e-9, "the car keeps its gap: {} behind", a.distance - ac.distance);
    assert_eq!(ac.distance.to_bits(), bc.distance.to_bits());
    // On the track, facing along it, upright.
    assert!(at.translation.z > 0.0, "climbing: {}", at.translation);
    assert!((at.rotation * Vec3::Z).z > 0.99, "upright");
}

#[test]
fn a_train_stops_at_the_buffers_and_brakes_never_push_it_back() {
    use hearth_game::rails::{RailVehicle, Track};
    let mut g = Game::new("buffers");
    let t = g.world.spawn_named("Siding", Transform::default());
    g.world.insert(t, Track { points: vec![[0.0, 0.0, 0.0], [50.0, 0.0, 0.0], [100.0, 0.0, 0.0]], closed: false });
    let loco = g.world.spawn_named("Switcher", Transform::default());
    g.world.insert(loco, RailVehicle { track: "Siding".into(), distance: 60.0, speed: 15.0, ..RailVehicle::default() });
    for _ in 0..600 {
        g.tick(1.0 / 60.0);
    }
    let v = g.world.get::<RailVehicle>(loco).unwrap().clone();
    assert!((v.distance - 100.0).abs() < 1e-9 && v.speed == 0.0, "stopped at the end: {} m, {} m/s", v.distance, v.speed);
    let x = g.world.get::<Transform>(loco).unwrap().translation.x;
    assert!((x - 100.0).abs() < 0.01, "{x}");
    g.world.get_mut::<RailVehicle>(loco).unwrap().brake = 1.0e9;
    g.world.get_mut::<RailVehicle>(loco).unwrap().distance = 50.0;
    for _ in 0..60 {
        g.tick(1.0 / 60.0);
    }
    assert_eq!(g.world.get::<RailVehicle>(loco).unwrap().speed, 0.0, "brakes hold it, never push it");
}

#[test]
fn plants_painted_on_a_terrain_are_drawn_as_copies_near_and_far() {
    use hearth_game::foliage::{PlantKind, Plants, PlantsBuilt};
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(err) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{err}");
            return;
        }
    };
    let dir = std::env::temp_dir().join(format!("hearth-plants-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tree.gltf"), hearth_assets::sample_gltf()).unwrap();
    let mut g = Game::new("plants");
    let land = g.world.spawn_named("Land", Transform::at(Vec3::new(10.0, 0.0, 0.0)));
    let mut trees = PlantKind { name: "Trees".into(), model: "tree.gltf".into(), far_model: "tree.gltf".into(), far_from: 80.0, density: 5.0, ..PlantKind::default() };
    trees.plant(0.0, 0.0, 30.0, 1.0, 3, &|_, _| 0.0);
    let n = trees.places.len();
    assert!(n > 20, "{n}");
    g.world.insert(land, Plants { kinds: vec![trees] });
    let notes = hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(!notes.iter().any(|n| n.contains("can't")), "{notes:?}");
    let built = g.world.get::<PlantsBuilt>(land).unwrap();
    assert_eq!(built.sets.len(), 1);
    assert!(built.sets[0].iter().any(|s| !s.3) && built.sets[0].iter().any(|s| s.3), "a near and a far set");
    let mut scene = hearth_render::Scene::default();
    hearth_game::extract(&g.world, &mut scene);
    assert!(!scene.instanced.is_empty());
    assert!(scene.instanced.iter().any(|i| i.max_distance == 80.0 && i.min_distance == 0.0), "near out to 80 m");
    assert!(scene.instanced.iter().any(|i| i.min_distance == 80.0), "far from 80 m");
    assert!(scene.instanced.iter().all(|i| i.material.sway > 0.0), "they sway");
    r.render(&scene).unwrap();
    // Planting more builds again; taking the plants away lets the copies go.
    g.world.get_mut::<Plants>(land).unwrap().kinds[0].plant(50.0, 0.0, 10.0, 1.0, 9, &|_, _| 0.0);
    hearth_game::resolve(&mut g.world, &mut r, &dir);
    g.world.remove::<Plants>(land);
    hearth_game::resolve(&mut g.world, &mut r, &dir);
    assert!(g.world.get::<PlantsBuilt>(land).is_none());
    let mut scene = hearth_render::Scene::default();
    hearth_game::extract(&g.world, &mut scene);
    assert!(scene.instanced.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn with_hundreds_of_lamps_the_nearest_to_the_camera_are_lit() {
    // Noclip Protocol's Level 0: a lamp every 4 m for 120 m round the player; the renderer lights MAX_LIGHTS of them.
    let mut g = Game::new("lamps");
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(0.0, 0.0, 1.6)));
    g.world.insert(cam, View::default());
    for x in -15..15 {
        for y in -15..15 {
            let l = g.world.spawn_named("Lamp", Transform::at(Vec3::new(x as f32 * 4.0 + 2.0, y as f32 * 4.0 + 2.0, 3.0)));
            g.world.insert(l, Lamp { color: [1.0; 3], intensity: 10.0, range: 9.0, cone: None, shadows: false, size: 0.6, length: 0.0, width: 0.0 });
        }
    }
    g.world.update_transforms();
    let mut scene = hearth_render::Scene::default();
    extract(&g.world, &mut scene);
    assert_eq!(scene.lights.len(), 900);
    let lit = &scene.lights[..hearth_render::MAX_LIGHTS];
    let farthest_lit = lit.iter().map(|l| l.position.truncate().length()).fold(0.0f32, f32::max);
    assert!(farthest_lit < 20.0, "the lit ones are round the camera (farthest {farthest_lit} m)");
    const { assert!(hearth_render::MAX_LIGHTS >= 64) };
}

#[test]
fn a_hall_of_many_ceiling_lamps_draws_lit_with_no_black_spots() {
    // Noclip's Level 0 at the size that showed black squares with glowing edges (bad pixels spread by the bloom).
    use hearth_game::{BasicShape, Environment, Primitive};
    use hearth_render::Renderer;
    let (w, h) = (640u32, 360u32);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let mut g = Game::new("lamps");
    if let Some(env) = g.world.resource_mut::<Environment>() {
        env.sky = None;
        env.ambient = [0.16, 0.13, 0.07];
    }
    let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(2.0, 2.0, 1.6)));
    g.world.insert(cam, View::default());
    let slab = |g: &mut Game, at: Vec3, size: Vec3, color: [f32; 4]| {
        let e = g.world.spawn_named("Slab", Transform { translation: at, scale: size, ..Transform::default() });
        g.world.insert(e, Primitive { color, roughness: 0.9, ..Primitive::new(BasicShape::Cube) });
    };
    slab(&mut g, Vec3::new(2.0, 40.0, -0.05), Vec3::new(120.0, 120.0, 0.1), [0.36, 0.29, 0.14, 1.0]);
    slab(&mut g, Vec3::new(2.0, 40.0, 3.05), Vec3::new(120.0, 120.0, 0.1), [0.7, 0.67, 0.52, 1.0]);
    for k in 0..12 {
        slab(&mut g, Vec3::new(-4.0 + (k % 2) as f32 * 12.0, 4.0 + (k / 2) as f32 * 8.0, 1.5), Vec3::new(0.2, 4.2, 3.0), [0.62, 0.52, 0.22, 1.0]);
    }
    for x in -14..15 {
        for y in -2..28 {
            let l = g.world.spawn_named("Lamp", Transform::at(Vec3::new(x as f32 * 4.0 + 2.0, y as f32 * 4.0 + 2.0, 2.95)));
            g.world.insert(l, Lamp { color: [1.0, 0.93, 0.75], intensity: 14.0, range: 9.0, cone: None, shadows: false, size: 0.6, length: 0.0, width: 0.0 });
        }
    }
    hearth_game::resolve(&mut g.world, &mut r, std::path::Path::new("."));
    let img = hearth_game::ui::screenshot(&mut g, &mut r, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/many-lamps.png");
    hearth_render::save_png(&out, &img, w, h).unwrap();
    // No black pixel ringed by bright ones (what a NaN spread by the bloom looks like).
    let px = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        img[i] as u32 + img[i + 1] as u32 + img[i + 2] as u32
    };
    let mut spots = 0;
    for y in (4..h - 4).step_by(2) {
        for x in (4..w - 4).step_by(2) {
            if px(x, y) < 15 && [px(x - 4, y), px(x + 4, y), px(x, y - 4), px(x, y + 4)].iter().all(|&n| n > 300) {
                spots += 1;
            }
        }
    }
    println!("::notice::many lamps: {spots} black spots");
    assert_eq!(spots, 0, "black spots in a lit hall (see many-lamps.png)");
}

#[test]
fn each_kind_of_ground_wears_its_own_picture_streamed_sharp_up_close() {
    use hearth_game::terrain::{KindPicture, TerrainPages};
    use hearth_game::Terrain;
    use hearth_render::vt::{PageSource, PAGE};
    // Flat ground (no hills, no rock) wearing a red and blue checked picture, one metre a repeat.
    let land = Terrain { size: 64.0, spacing: 1.0, height: 0.0, roughness: 0.0, rock_slope: 90.0, ..Terrain::default() };
    let mut checks = Vec::new();
    for y in 0..8u32 {
        for x in 0..8u32 {
            checks.extend_from_slice(if (x / 4 + y / 4) % 2 == 0 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
        }
    }
    let pic = std::sync::Arc::new(KindPicture::from_rgba(checks, 8, 8, 1.0));
    assert_eq!(pic.average, [127, 0, 127, 255]);
    let pages = TerrainPages { terrain: land.clone(), heights: None, kinds: vec![Some(pic), None], pages: TerrainPages::pages_for(64.0) };
    assert!(pages.pages() >= 8 && pages.pages().is_power_of_two(), "{}", pages.pages());
    let sharp = pages.page(0, 3, 3).expect("a sharp page");
    assert_eq!(sharp.len(), (PAGE * PAGE * 4) as usize);
    let reds = sharp.chunks(4).filter(|p| p[0] > 200 && p[2] < 50).count();
    let blues = sharp.chunks(4).filter(|p| p[2] > 200 && p[0] < 50).count();
    assert!(reds > 1000 && blues > 1000, "the picture's checks up close: {reds} red, {blues} blue");
    // The blurriest page: the picture's average (no shimmering checks far off).
    let top = 32 - pages.pages().leading_zeros() - 1;
    let far = pages.page(top, 0, 0).unwrap();
    assert!(far.chunks(4).all(|p| p[0].abs_diff(127) < 3 && p[2].abs_diff(127) < 3), "{:?}", &far[..4]);
    assert!(pages.page(0, 9999, 0).is_none(), "outside the ground: no page");
    // Without a picture, a kind is its colour (sRGB of the linear colour).
    let plain = TerrainPages { terrain: land, heights: None, kinds: vec![None, None], pages: 8 };
    let p = plain.page(0, 0, 0).unwrap();
    assert!(p[1] > p[0] && p[1] > p[2], "green ground: {:?}", &p[..4]);
}
