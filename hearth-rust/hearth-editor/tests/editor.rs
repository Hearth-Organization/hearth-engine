use glam::Vec3;
use hearth_editor::{names, screenshot, Command, Editor, Palette};
use hearth_game::{BasicShape, Lamp, Primitive};
use hearth_render::Renderer;
use hearth_world::Transform;

fn renderer() -> Option<Renderer> {
    match Renderer::headless(640, 400) {
        Ok(r) => Some(r),
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            None
        }
    }
}

#[test]
fn building_a_level_with_undo_redo_copy_delete_and_saving() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    let start = names(ed.world()).len();
    assert!(names(ed.world()).contains_key("Floor"));
    ed.add_primitive(BasicShape::Cube, &mut r);
    ed.add_lamp(&mut r);
    assert_eq!(names(ed.world()).len(), start + 2);
    assert_eq!(ed.selected, names(ed.world()).get("Lamp").copied());

    // Undo takes the lamp away, redo brings it back.
    ed.undo(&mut r);
    assert!(!names(ed.world()).contains_key("Lamp"));
    ed.redo(&mut r);
    assert!(names(ed.world()).contains_key("Lamp"));
    assert_eq!(ed.world().query::<Lamp>().count(), 1);

    // Copy the cube: a second one, a metre over.
    ed.selected = Some(names(ed.world())["Cube"]);
    ed.duplicate_selected(&mut r);
    let copy = names(ed.world())["Cube copy"];
    let (a, b) = (ed.world().get::<Transform>(names(ed.world())["Cube"]).unwrap().translation, ed.world().get::<Transform>(copy).unwrap().translation);
    assert!((b - a - Vec3::X).length() < 1e-4, "{a:?} {b:?}");
    assert_eq!(ed.world().query::<Primitive>().count(), 3, "the floor and two cubes");

    // Delete the copy; undo brings it back.
    ed.selected = Some(copy);
    ed.delete_selected();
    assert!(!names(ed.world()).contains_key("Cube copy"));
    ed.undo(&mut r);
    assert!(names(ed.world()).contains_key("Cube copy"));

    // Save, and open it in a fresh editor.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-levels");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("editor.level.json");
    ed.save(&path).unwrap();
    assert!(!ed.unsaved);
    let mut other = Editor::new(&mut r);
    other.open(&path, &mut r).unwrap();
    let mut a: Vec<String> = names(ed.world()).into_keys().collect();
    let mut b: Vec<String> = names(other.world()).into_keys().collect();
    a.sort();
    b.sort();
    assert_eq!(a, b);
    assert!(!other.can_undo(), "a freshly opened level has nothing to undo");
    assert!(other.open(&dir.join("nothing-here.json"), &mut r).is_err());
}

#[test]
fn play_runs_physics_and_stop_puts_it_back() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    let ball = ed.add_primitive(BasicShape::Sphere, &mut r);
    ed.game.world.get_mut::<Transform>(ball).unwrap().translation.z = 5.0;
    ed.changed();
    ed.play();
    assert!(ed.is_playing() && !ed.can_undo());
    for _ in 0..60 {
        ed.frame(&mut r, 1.0 / 60.0);
    }
    let ball_now = names(ed.world())["Ball"];
    let z = ed.world().get::<Transform>(ball_now).unwrap().translation.z;
    assert!(z < 4.0, "the ball should fall while playing (z {z})");
    ed.stop(&mut r);
    let ball_back = names(ed.world())["Ball"];
    let z = ed.world().get::<Transform>(ball_back).unwrap().translation.z;
    assert!((z - 5.0).abs() < 1e-4, "stop puts it back (z {z})");
    assert!(ed.can_undo());
}

#[test]
fn clicking_in_the_view_picks_what_is_there() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    let cube = ed.add_primitive(BasicShape::Cube, &mut r);
    ed.frame(&mut r, 1.0 / 60.0);
    let pos = ed.world().get::<Transform>(cube).unwrap().translation;
    let c = ed.camera.camera().view_proj(r.width as f32 / r.height as f32) * pos.extend(1.0);
    let at = glam::Vec2::new(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
    assert_eq!(ed.pick(&r, at), Some(cube));
    // The sky above it picks nothing.
    assert_eq!(ed.pick(&r, glam::Vec2::new(0.5, 0.02)), None);
}

#[test]
fn the_editor_draws() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    let colours = [[0.8, 0.2, 0.15, 1.0], [0.2, 0.5, 0.85, 1.0], [0.9, 0.75, 0.3, 1.0]];
    for (k, col) in colours.iter().enumerate() {
        let e = ed.add_primitive(if k == 1 { BasicShape::Sphere } else { BasicShape::Cube }, &mut r);
        let w = &mut ed.game.world;
        w.get_mut::<Transform>(e).unwrap().translation = Vec3::new(k as f32 * 1.8 - 1.8, -3.0, 0.5);
        let p = w.get_mut::<Primitive>(e).unwrap();
        p.color = *col;
        if k == 2 {
            p.metallic = 1.0;
            p.roughness = 0.3;
        }
    }
    ed.add_lamp(&mut r);
    let picked = names(ed.world())["Cube"];
    ed.selected = Some(picked);
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/editor.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    // The view in the middle shows the level (not black); the panels are drawn.
    let px = |x: u32, y: u32| {
        let i = ((y * size[0] + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2]]
    };
    let mid = px(640, 300);
    assert!(mid.iter().map(|&c| c as u32).sum::<u32>() > 60, "the level should show in the middle: {mid:?}");
    assert!(r.width > 400 && r.width < 1280, "the 3D view fits its panel: {}x{}", r.width, r.height);
}

fn press(at: egui::Pos2, down: bool) -> egui::Event {
    egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::NONE }
}

#[test]
fn dragging_the_handles_moves_turns_and_sizes() {
    use hearth_editor::{Driver, Tool};
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    let cube = ed.add_primitive(BasicShape::Cube, &mut r);
    let mut d = Driver::new(&r, [1280, 800]);
    for _ in 0..3 {
        d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    }
    let before = *ed.world().get::<Transform>(cube).unwrap();
    let undo_before = ed.can_undo();
    let _ = undo_before;
    // Drag the red (x) arrow's end 60 points along itself.
    let drag = |ed: &mut Editor, r: &mut Renderer, d: &mut Driver, k: usize| {
        let pts = ed.handle_points.expect("the chosen cube shows handles");
        let (from, end) = (pts[0], pts[k]);
        let dir = (end - from).normalized();
        let start = end;
        d.frame(ed, r, vec![egui::Event::PointerMoved(start)]).unwrap();
        d.frame(ed, r, vec![press(start, true)]).unwrap();
        for step in 1..=6 {
            d.frame(ed, r, vec![egui::Event::PointerMoved(start + dir * (10.0 * step as f32))]).unwrap();
        }
        d.frame(ed, r, vec![press(start + dir * 60.0, false)]).unwrap();
        d.frame(ed, r, Vec::new()).unwrap();
    };
    drag(&mut ed, &mut r, &mut d, 1);
    let moved = *ed.world().get::<Transform>(cube).unwrap();
    let by = moved.translation.x - before.translation.x;
    if ed.settings.values.snap {
        assert!((by / ed.settings.values.snap_move - (by / ed.settings.values.snap_move).round()).abs() < 1e-3, "snap on: moved by a whole number of steps ({by})");
    }
    assert!(moved.translation.x > before.translation.x + 0.3, "dragging the x arrow moves it along x: {:?} to {:?}", before.translation, moved.translation);
    assert!((moved.translation.y - before.translation.y).abs() < 1e-3 && (moved.translation.z - before.translation.z).abs() < 1e-3);
    assert_eq!(ed.selected, Some(cube), "dragging a handle doesn't pick something else");
    // One drag is one undo step.
    ed.undo(&mut r);
    let back = names(ed.world())["Cube"];
    assert!((ed.world().get::<Transform>(back).unwrap().translation - before.translation).length() < 1e-4);
    ed.redo(&mut r);
    let cube = names(ed.world())["Cube"];
    ed.selected = Some(cube);

    ed.tool = Tool::Size;
    d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    drag(&mut ed, &mut r, &mut d, 3);
    let sized = *ed.world().get::<Transform>(cube).unwrap();
    assert!(sized.scale.z > 1.2 && (sized.scale.x - 1.0).abs() < 1e-4, "dragging the z handle makes it taller: {:?}", sized.scale);

    ed.tool = Tool::Turn;
    d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    drag(&mut ed, &mut r, &mut d, 3);
    let turned = *ed.world().get::<Transform>(cube).unwrap();
    assert!(turned.rotation.angle_between(sized.rotation) > 0.1, "dragging the z handle turns it");
    let shot = d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/editor-handles.png"), &shot, 1280, 800).unwrap();
}

#[test]
fn the_command_palette_does_what_the_menus_do() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    let start = names(ed.world()).len();
    ed.run(Command::AddSmoke, &mut r);
    assert!(names(ed.world()).contains_key("Smoke"));
    ed.run(Command::Undo, &mut r);
    assert_eq!(names(ed.world()).len(), start);
    // Things that can't be done now are left out: nothing is picked, so nothing to delete.
    ed.selected = None;
    assert!(!ed.can(Command::Delete));
    ed.run(Command::AddSpot, &mut r);
    assert!(names(ed.world()).contains_key("Spot light"));

    // Open, type, Enter.
    ed.palette = Some(Palette { text: "add cub".into(), picked: 0, files: None });
    let size = [1280, 800];
    let mut d = hearth_editor::Driver::new(&r, size);
    let mut img = Vec::new();
    for _ in 0..3 {
        img = d.frame(&mut ed, &mut r, vec![]).unwrap();
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/command-palette.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    assert!(ed.palette.is_some(), "the palette stays open until something is chosen");
    let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    d.frame(&mut ed, &mut r, vec![enter]).unwrap();
    assert!(ed.palette.is_none(), "Enter closes it");
    assert!(names(ed.world()).contains_key("Cube"), "and adds the cube");
}

#[test]
fn the_files_panel_lists_the_level_folder() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("models")).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.folder = dir.clone();
    ed.save(&dir.join("backrooms-level-0.json")).unwrap();
    ed.save(&dir.join("hub.json")).unwrap();
    std::fs::write(dir.join("models/chair.glb"), hearth_assets::sample_gltf()).unwrap();
    std::fs::write(dir.join("wallpaper.png"), [0u8; 4096]).unwrap();
    std::fs::write(dir.join("hum.ogg"), [0u8; 900]).unwrap();
    ed.selected = None;
    let p = dir.join("lamp.prefab.json");
    ed.add_lamp(&mut r);
    ed.save_prefab(&p).unwrap();
    ed.run(Command::ShowFiles, &mut r);
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/asset-browser.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    let files = hearth_editor::files::scan(&dir);
    assert_eq!(files.len(), 6, "{files:?}");
    assert!(hearth_editor::files::summary(&files).starts_with("2 levels, 1 prefabs, 1 models, 1 pictures, 1 sounds"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_settings_window_shows_and_saves_only_what_changed() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::load(&dir.join("editor-settings.json"));
    ed.settings.remember_level(std::path::Path::new("/home/dragon/noclip/levels/level-0.json"));
    ed.settings.remember_level(std::path::Path::new("/home/dragon/noclip/levels/hub.json"));
    ed.run(Command::Settings, &mut r);
    assert!(ed.show_settings);
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/editor-settings.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 4).unwrap();
    hearth_render::save_png(&out.with_file_name("screen-settings.png"), &img, 1600, 1000).unwrap();
    ed.settings.values.fly_speed = 12.0;
    ed.settings.save().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("editor-settings.json")).unwrap()).unwrap();
    assert_eq!(v["fly_speed"], 12.0);
    assert!(v.get("vsync").is_none(), "unchanged settings aren't written: {v}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_welcome_about_and_crash_screens() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let size = [1280, 800];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    ed.run(Command::Welcome, &mut r);
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    hearth_render::save_png(&dir.join("editor-welcome.png"), &img, size[0], size[1]).unwrap();
    // The approved first-run look, at Your laptop.
    ed.setup_step = 2;
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 4).unwrap();
    hearth_render::save_png(&dir.join("screen-first-run.png"), &img, 1600, 1000).unwrap();
    ed.setup_step = 0;
    ed.show_welcome = false;
    ed.run(Command::About, &mut r);
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    hearth_render::save_png(&dir.join("editor-about.png"), &img, size[0], size[1]).unwrap();
    ed.show_about = false;
    let crashes = std::env::temp_dir().join(format!("hearth-editor-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&crashes);
    hearth_editor::crash::set_graphics("Graphics: llvmpipe (test)");
    hearth_editor::crash::doing("entering Play");
    ed.backup_dir = crashes.join("backups");
    hearth_editor::backup::write(&ed.backup_dir, std::path::Path::new("/home/dragon/noclip/Levels/level0.json"), b"{}").unwrap();
    hearth_editor::crash::write_report(&crashes, "index out of bounds: the len is 3 but the index is 7", "hearth-game/src/doors.rs:88", "main", "   0: hearth_game::doors::open\n   1: hearth_game::Game::tick\n   2: hearth_editor::Editor::frame").unwrap();
    ed.crash_report = hearth_editor::crash::unseen(&crashes);
    assert!(ed.crash_report.is_some());
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    hearth_render::save_png(&dir.join("editor-crash.png"), &img, size[0], size[1]).unwrap();
    std::fs::remove_dir_all(&crashes).unwrap();
}

#[test]
fn the_system_order_shows_in_the_bottom_panel() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.game.fixed.add("monster brains", |_| {});
    ed.game.update.add("flashlight flicker", |_| {});
    ed.play();
    for _ in 0..3 {
        ed.frame(&mut r, 1.0 / 30.0);
    }
    ed.run(Command::ShowOrder, &mut r);
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/system-order.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    assert!(ed.game.frame_order().iter().any(|s| s.name == "monster brains" && s.ms.is_some()));
}

#[test]
fn the_project_manager_lists_projects_and_switches_gems_safely() {
    let Some(mut r) = renderer() else { return };
    let root = std::env::temp_dir().join(format!("hearth-editor-projects-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let w = |p: std::path::PathBuf, v: serde_json::Value| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    let engine = root.join("hearth-engine");
    w(engine.join("engine.json"), serde_json::json!({"engine_name": "hearth-engine", "external_subdirectories": ["Gems/HearthRust", "Gems/Atom", "Gems/PhysX", "Gems/Monsters"]}));
    w(engine.join("Gems/HearthRust/gem.json"), serde_json::json!({"gem_name": "HearthRust"}));
    w(engine.join("Gems/Atom/gem.json"), serde_json::json!({"gem_name": "Atom"}));
    w(engine.join("Gems/PhysX/gem.json"), serde_json::json!({"gem_name": "PhysX"}));
    w(engine.join("Gems/Monsters/gem.json"), serde_json::json!({"gem_name": "Monsters", "dependencies": ["PhysX"]}));
    let noclip = root.join("NoclipProtocol");
    w(noclip.join("project.json"), serde_json::json!({"project_name": "Noclip Protocol", "engine": "hearth-engine", "gem_names": ["Atom", "HearthRust"]}));
    w(root.join("o3de/o3de_manifest.json"), serde_json::json!({"engines": [engine.to_str().unwrap()], "projects": [noclip.to_str().unwrap()]}));
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.projects_home = Some(root.join("o3de"));
    ed.run(Command::Projects, &mut r);
    let pm = ed.projects.as_mut().unwrap();
    pm.switch("Monsters", true);
    assert!(hearth_project::enabled(&noclip).unwrap().contains(&"Monsters".to_string()));
    pm.switch("PhysX", false);
    assert!(pm.message.contains("need PhysX"), "{}", pm.message);
    pm.new_name = "Gravesleep".into();
    pm.new_folder = root.join("Gravesleep").to_string_lossy().into_owned();
    pm.create();
    pm.picked = Some(noclip.clone());
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/project-manager.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    assert_eq!(hearth_project::Home::load(Some(root.join("o3de"))).unwrap().projects().len(), 2);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_hub_shows_the_project_its_parts_and_last_crash() {
    let Some(mut r) = renderer() else { return };
    let root = std::env::temp_dir().join(format!("hearth-editor-hub-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let w = |p: std::path::PathBuf, v: serde_json::Value| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    let engine = root.join("hearth-engine");
    w(engine.join("engine.json"), serde_json::json!({"engine_name": "hearth-engine", "external_subdirectories": ["Gems/Atom", "Gems/PhysX5", "Gems/MiniAudio", "Gems/PrefabBuilder", "Gems/Multiplayer"]}));
    for g in ["Atom", "PhysX5", "MiniAudio", "PrefabBuilder", "Multiplayer"] {
        w(engine.join(format!("Gems/{g}/gem.json")), serde_json::json!({"gem_name": g}));
    }
    let noclip = root.join("NoclipProtocol");
    w(noclip.join("project.json"), serde_json::json!({"project_name": "Noclip Protocol", "engine": "hearth-engine", "gem_names": ["Atom", "MiniAudio", "PhysX5", "PrefabBuilder"]}));
    w(root.join("o3de/o3de_manifest.json"), serde_json::json!({"engines": [engine.to_str().unwrap()], "projects": [noclip.to_str().unwrap()]}));
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.projects_home = Some(root.join("o3de"));
    std::fs::create_dir_all(noclip.join("Levels")).unwrap();
    ed.folder = noclip.join("Levels");
    for k in 0..3 {
        let e = ed.add_primitive(BasicShape::Cube, &mut r);
        let t = ed.game.world.get_mut::<Transform>(e).unwrap();
        t.translation = Vec3::new(k as f32 * 2.0 - 2.0, 0.0, 0.5);
    }
    ed.save(&noclip.join("Levels/level-0.json")).unwrap();
    let crashes = root.join("crashes");
    hearth_editor::crash::write_report(&crashes, "a monster walked off the edge of the map", "hearth-game/src/walker.rs:40", "main", "   0: hearth_game::walker::step").unwrap();
    ed.crash_report = hearth_editor::crash::unseen(&crashes);
    ed.run(Command::Hub, &mut r);
    assert!(ed.show_hub);
    let size = [1280, 800];
    let mut d = hearth_editor::Driver::new(&r, size);
    let mut img = Vec::new();
    for _ in 0..4 {
        img = d.frame(&mut ed, &mut r, vec![]).unwrap();
        ed.frame(&mut r, 1.0 / 60.0);
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/hub.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn grey_boxes_are_blocked_out_from_faces() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.run(Command::AddWhiteBox, &mut r);
    let e = ed.selected.unwrap();
    ed.game.world.get_mut::<Transform>(e).unwrap().translation = Vec3::new(0.0, 2.0, 0.0);
    {
        let b = ed.game.world.get_mut::<hearth_game::WhiteBox>(e).unwrap();
        // A corridor out of the room's -y wall, narrower than the wall, then a doorway dent.
        b.extrude(2, 0.01);
        b.scale_face(2, 0.45);
        b.extrude(2, 3.0);
        b.color = [0.62, 0.6, 0.52, 1.0];
    }
    ed.frame(&mut r, 1.0 / 60.0);
    assert!(ed.game.world.query::<hearth_game::whitebox::WhiteBoxSolid>().count() == 1, "it's solid");
    ed.camera.eye = Vec3::new(7.0, -9.0, 6.0);
    ed.camera.yaw = 35.0;
    ed.camera.pitch = -25.0;
    let size = [1280, 800];
    let mut d = hearth_editor::Driver::new(&r, size);
    for _ in 0..3 {
        d.frame(&mut ed, &mut r, vec![]).unwrap();
        ed.frame(&mut r, 1.0 / 60.0);
    }
    // Alt+click on the box's top picks the top face.
    let b = ed.game.world.get::<hearth_game::WhiteBox>(e).unwrap().clone();
    let top = (0..b.faces.len()).find(|&f| b.normal(f).z > 0.9 && b.center(f).y.abs() < 0.5).unwrap();
    ed.picked_face = Some(top);
    let img = d.frame(&mut ed, &mut r, vec![]).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/grey-box.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    // Undo takes the grey box away again, and its solid part with it.
    ed.changed();
    ed.undo(&mut r);
    ed.undo(&mut r);
    ed.frame(&mut r, 1.0 / 60.0);
    assert_eq!(ed.game.world.query::<hearth_game::WhiteBox>().count(), 0);
    assert_eq!(ed.game.world.query::<hearth_game::whitebox::WhiteBoxSolid>().count(), 0);
}

#[test]
fn the_script_editor_checks_as_you_type_and_runs_events() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-scripts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gym-door.hs"), "// The gym door opens with its key.\nkeep let tries = 0\n\nwhen picked_up(item) {\n    tries = tries + 1\n    if item == \"Gym key\" {\n        say(\"the gym door clicks open\")\n    } else {\n        say(\"that doesn't fit (try \" + tries + \")\")\n    }\n}\n").unwrap();
    std::fs::write(dir.join("lights.hs"), "when level_started() {\n    say(\"the lights hum\"\n}\n").unwrap();
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    ed.run(Command::Scripts, &mut r);
    let sc = ed.scripts.as_mut().unwrap();
    assert!(sc.open.as_ref().unwrap().ends_with("gym-door.hs"));
    assert!(sc.mistake.is_none());
    sc.console = "picked_up Mop".into();
    sc.output = hearth_editor::scripts::run("gym-door.hs", &sc.text, "picked_up Mop");
    sc.output.extend(hearth_editor::scripts::run("gym-door.hs", &sc.text, "picked_up Gym key"));
    assert!(sc.output.iter().any(|l| l.contains("clicks open")), "{:?}", sc.output);
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/scripts.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    let sc = ed.scripts.as_mut().unwrap();
    sc.open_file(&dir.join("lights.hs"));
    assert!(sc.mistake.is_some(), "the missing bracket is found");
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    hearth_render::save_png(&out.with_file_name("scripts-mistake.png"), &img, size[0], size[1]).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_animation_editor_shows_a_models_clips_and_moves_through_them() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-anim-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("leg.glb"), hearth_assets::sample_skinned_gltf()).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    let e = ed.add_model("leg.glb", &mut r).unwrap();
    ed.frame(&mut r, 1.0 / 60.0);
    ed.selected = Some(e);
    ed.run(Command::Animation, &mut r);
    assert!(ed.show_animation);
    ed.game.world.insert(e, hearth_game::Animator { playing: false, time: 0.5, ..Default::default() });
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/animation-editor.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    assert!((ed.game.world.get::<hearth_game::Animator>(e).unwrap().time - 0.5).abs() < 1e-4, "paused: the time stays where it was put");
    // The approved Animation screen: drawn by the engine, the skeleton too, an event (a footstep) on the clip.
    assert!(ed.anim_view.picture.is_some(), "the preview is drawn by the engine");
    ed.anim_view.show = hearth_editor::anim_pane::Show::Both;
    let clip = ed.game.world.get::<hearth_game::ModelNodes>(e).unwrap().clips[0].name.clone();
    ed.game.world.insert(e, hearth_game::animation::AnimEvents { events: vec![hearth_game::animation::AnimEvent { clip, at: 0.2, sound: "footstep".into() }] });
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 4).unwrap();
    hearth_render::save_png(&out.with_file_name("screen-animation.png"), &img, 1600, 1000).unwrap();
    // Playing passes the footstep: its sound is asked for.
    ed.play();
    if let Some(a) = ed.game.world.get_mut::<hearth_game::Animator>(e) {
        a.time = 0.1;
        a.playing = true;
        a.speed = 1.0;
    }
    for _ in 0..12 {
        ed.frame(&mut r, 1.0 / 60.0);
    }
    let asked = ed.game.world.resource::<hearth_audio::events::SoundQueue>().map(|q| q.0.iter().any(|(n, _)| n == "footstep")).unwrap_or(false);
    let heard = ed.notes.iter().any(|n| n.contains("footstep"));
    assert!(asked || heard, "the footstep is played as the clip passes it");
    ed.stop(&mut r);
    // Make a clip (the first half, twice as fast) and key a part in it: saved beside the model, and the thing
    // (and the model next time it loads) has it.
    let nodes = ed.game.world.get::<hearth_game::ModelNodes>(e).unwrap().clone();
    let own = nodes.clips[0].clone();
    let model = ed.model_file(e).unwrap();
    use hearth_game::made_clips::{ClipFile, MadeClip, PartKey};
    let made = MadeClip { name: "Quick half".into(), from: own.name.clone(), start: 0.0, end: own.length / 2.0, speed: 2.0, keys: vec![PartKey { node: 1, at: 0.1, turn: glam::Quat::from_rotation_x(0.8).to_array(), base: glam::Quat::IDENTITY.to_array() }] };
    let file = ClipFile { clips: vec![made] };
    ed.set_made_clips(e, &model, &nodes, &ClipFile::default(), &file).unwrap();
    let now = ed.game.world.get::<hearth_game::ModelNodes>(e).unwrap().clips.clone();
    let quick = now.iter().find(|c| c.name == "Quick half").expect("the thing has the made clip");
    assert!((quick.length - own.length / 4.0).abs() < 1e-3);
    assert!(hearth_game::made_clips::path_for(&model).exists(), "kept beside the model");
    let (again, notes) = hearth_game::made_clips::with_made(&hearth_editor::anim_pane::own_clips(&nodes, &ClipFile::default()), &hearth_game::made_clips::load(&model).unwrap());
    assert!(notes.is_empty() && again.iter().any(|c| c.name == "Quick half"), "read back: {notes:?}");
    ed.game.world.get_mut::<hearth_game::Animator>(e).unwrap().clip = "Quick half".into();
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 4).unwrap();
    hearth_render::save_png(&out.with_file_name("screen-animation-made-clip.png"), &img, 1600, 1000).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cinematics_cut_between_cameras_and_move_things_between_keys() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let door = ed.add_primitive(BasicShape::Cube, &mut r);
    ed.game.world.get_mut::<hearth_world::Name>(door).unwrap().0 = "Gym door".into();
    ed.game.world.get_mut::<Primitive>(door).unwrap().color = [0.6, 0.45, 0.25, 1.0];
    let wide = ed.add_camera(&mut r);
    ed.game.world.get_mut::<hearth_world::Name>(wide).unwrap().0 = "Wide".into();
    let close = ed.add_camera(&mut r);
    ed.game.world.get_mut::<hearth_world::Name>(close).unwrap().0 = "Close".into();
    let mut c = hearth_game::Cinematic { length: 6.0, ..Default::default() };
    c.add_shot(0.0, "Wide");
    c.add_shot(3.5, "Close");
    let key = |at: f32, z: f32, turn: f32| hearth_game::cinematics::PlaceKey { at, position: Vec3::new(0.0, 0.0, z), turn: Vec3::new(0.0, 0.0, turn), ease: hearth_game::Ease::InOut };
    c.key("Gym door", key(0.0, 0.5, 0.0));
    c.key("Gym door", key(2.0, 0.5, 90.0));
    c.key("Gym door", key(5.0, 2.5, 90.0));
    c.moments.push(hearth_game::cinematics::Moment { at: 1.0, line: "stats 1".into() });
    let ce = ed.game.world.spawn_named("Gym door opens", Transform::default());
    ed.game.world.insert(ce, c);
    ed.run(Command::Cinematics, &mut r);
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/cinematics.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    // Playing it in the game: the door moves, the moment runs, the picture cuts to the close camera.
    ed.game.world.get_mut::<hearth_game::Cinematic>(ce).unwrap().playing = true;
    ed.play();
    for _ in 0..240 {
        ed.frame(&mut r, 1.0 / 60.0);
    }
    let z = ed.game.world.get::<Transform>(door).unwrap().translation.z;
    assert!(z > 0.8 && z < 2.5, "4 s in, the door is on its way up: {z}");
    assert_eq!(ed.game.world.resource::<hearth_game::cinematics::ActiveCamera>().and_then(|a| a.0), Some(close), "cut to the close camera");
    assert!(ed.game.world.resource::<hearth_game::console::Console>().unwrap().switch("stats"), "the moment ran its console line");
    ed.stop(&mut r);
}

#[test]
fn a_prefab_is_edited_on_its_own_and_every_copy_follows() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-prefab-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    // A lamp post: a pole with a lamp, saved as a prefab, placed twice.
    let post = ed.add_primitive(BasicShape::Cube, &mut r);
    ed.game.world.get_mut::<hearth_world::Name>(post).unwrap().0 = "Lamp post".into();
    ed.game.world.get_mut::<Transform>(post).unwrap().scale = Vec3::new(0.15, 0.15, 3.0);
    ed.selected = Some(post);
    ed.save_prefab(&dir.join("lamp-post.prefab.json")).unwrap();
    ed.delete_selected();
    let a = ed.add_prefab("lamp-post.prefab.json", &mut r).unwrap();
    let b = ed.add_prefab("lamp-post.prefab.json", &mut r).unwrap();
    ed.game.world.get_mut::<Transform>(b).unwrap().translation.x += 3.0;
    ed.frame(&mut r, 1.0 / 60.0);
    ed.save(&dir.join("street.json")).unwrap();
    let names_before = names(ed.world()).len();
    // Open it, make the pole orange, save, go back.
    ed.edit_prefab(std::path::Path::new("lamp-post.prefab.json"), &mut r).unwrap();
    assert!(ed.prefab_edit.is_some());
    let root = ed.selected.unwrap();
    assert_eq!(ed.game.world.get::<Transform>(root).unwrap().scale, Vec3::new(0.15, 0.15, 3.0), "the post keeps its size in the prefab");
    ed.game.world.get_mut::<Primitive>(root).unwrap().color = [0.95, 0.45, 0.1, 1.0];
    ed.changed();
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/prefab-editing.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    ed.save_open_prefab().unwrap();
    ed.leave_prefab(&mut r).unwrap();
    ed.frame(&mut r, 1.0 / 60.0);
    assert!(ed.prefab_edit.is_none());
    assert_eq!(names(ed.world()).len(), names_before, "the level is back as it was");
    assert_eq!(ed.path.as_deref(), Some(dir.join("street.json").as_path()));
    // Both copies are orange now.
    let orange = ed.game.world.query::<Primitive>().filter(|(_, p)| p.color[0] > 0.9).count();
    assert_eq!(orange, 2, "every copy follows the file");
    let _ = (a, b);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn script_blocks_make_and_save_a_script() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-blocks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    ed.run(Command::ScriptBlocks, &mut r);
    let pane = ed.blocks.as_mut().unwrap();
    pane.open = Some(dir.join("gym-door.blocks.json"));
    pane.blocks = hearth_editor::blocks::Blocks::example();
    pane.blocks.stacks.push(hearth_editor::blocks::Stack {
        when: "level_started".into(),
        with: String::new(),
        blocks: vec![hearth_editor::blocks::Block::Repeat { times: "3".into(), body: vec![hearth_editor::blocks::Block::Say { what: "the lights hum".into() }] }],
    });
    pane.save().unwrap();
    pane.output = hearth_editor::scripts::run("blocks", &pane.blocks.script(), "level_started");
    assert_eq!(pane.output.len(), 3, "{:?}", pane.output);
    assert!(std::fs::read_to_string(dir.join("gym-door.hs")).unwrap().contains("when level_started() {"));
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/script-blocks.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_material_file_is_shared_and_previewed() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-mat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    let a = ed.add_primitive(BasicShape::Sphere, &mut r);
    let b = ed.add_primitive(BasicShape::Cube, &mut r);
    ed.game.world.get_mut::<Transform>(b).unwrap().translation.x += 2.0;
    let brass = hearth_game::materials::MaterialFile { color: [0.85, 0.6, 0.2, 1.0], metallic: 1.0, roughness: 0.25, ..Default::default() };
    brass.save(&dir.join("brass.material.json")).unwrap();
    for e in [a, b] {
        ed.game.world.insert(e, hearth_game::materials::UseMaterial { file: "brass.material.json".into() });
    }
    ed.frame(&mut r, 1.0 / 60.0);
    for e in [a, b] {
        let m = ed.game.world.get::<hearth_game::Model>(e).unwrap().material;
        assert_eq!(m.metallic, 1.0, "both use the brass file");
    }
    ed.selected = Some(a);
    ed.run(Command::Materials, &mut r);
    let size = [1280, 800];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/material-editor.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    // Change the file: both follow.
    let mut green = brass.clone();
    green.color = [0.1, 0.7, 0.3, 1.0];
    std::thread::sleep(std::time::Duration::from_millis(1100));
    green.save(&dir.join("brass.material.json")).unwrap();
    ed.frame(&mut r, 1.0 / 60.0);
    for e in [a, b] {
        assert!(ed.game.world.get::<hearth_game::Model>(e).unwrap().material.color[1] > 0.6, "follows the file");
    }
    // The approved Material screen: Live in the level shows a change before it's saved; Revert puts it back.
    assert!((ed.materials.as_ref().unwrap().material.color[1] - 0.7).abs() < 1e-4, "the open material follows its file too");
    let pane = ed.materials.as_mut().unwrap();
    pane.material.roughness = 0.95;
    pane.material.yellowing = 0.45;
    pane.material.damp = 0.2;
    pane.material.texture_scale = 1.5;
    pane.shape = hearth_editor::material_pane::Shape::Wall;
    ed.frame(&mut r, 1.0 / 60.0);
    for e in [a, b] {
        let m = ed.game.world.get::<hearth_game::Model>(e).unwrap().material;
        assert!((m.roughness - 0.95).abs() < 1e-4 && (m.yellowing - 0.45).abs() < 1e-4 && m.uv_scale == 1.5, "live in the level: {m:?}");
    }
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 4).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-material.png"), &img, 1600, 1000).unwrap();
    assert!(ed.materials.as_ref().unwrap().picture.is_some(), "the preview is drawn by the engine");
    ed.materials.as_mut().unwrap().revert();
    ed.frame(&mut r, 1.0 / 60.0);
    assert!((ed.game.world.get::<hearth_game::Model>(a).unwrap().material.roughness - 0.25).abs() < 1e-4, "Revert: the level shows the saved one again");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_asset_processor_builds_the_projects_files_and_shows_what_failed() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-processor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("textures")).unwrap();
    std::fs::write(dir.join("crate.glb"), hearth_assets::sample_gltf()).unwrap();
    std::fs::write(dir.join("leg.glb"), hearth_assets::sample_skinned_gltf()).unwrap();
    std::fs::write(dir.join("half-downloaded.glb"), b"glTF").unwrap();
    std::fs::write(dir.join("gym.level"), b"{}").unwrap();
    std::fs::write(dir.join("door.hs"), b"// opens\n").unwrap();
    // Two pictures (PNG), written by hand so the test needs nothing else.
    for name in ["textures/wall.png", "textures/wall_n.png"] {
        let (w, h) = (32u32, 32u32);
        let mut rows = Vec::new();
        for y in 0..h {
            for x in 0..w {
                rows.extend_from_slice(&[(x * 8) as u8, (y * 8) as u8, 128]);
            }
        }
        let mut png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png, w, h);
            enc.set_color(png::ColorType::Rgb);
            let mut wr = enc.write_header().unwrap();
            wr.write_image_data(&rows).unwrap();
        }
        std::fs::write(dir.join(name), png).unwrap();
    }
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    ed.run(Command::AssetProcessor, &mut r);
    for _ in 0..400 {
        if ed.processor.as_ref().unwrap().runs() > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let pane = ed.processor.as_ref().unwrap();
    assert_eq!(pane.runs(), 1);
    let failed = pane.failures();
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0].0, "half-downloaded.glb");
    assert!(dir.join("Cache/linux/textures/wall.png.dds").exists());
    assert!(dir.join("Cache/linux/door.hs").exists());
    let size = [1600, 1000];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/asset-processor.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_co_op_lobby_hosts_the_playtest_for_others_to_join() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.add_primitive(BasicShape::Cube, &mut r);
    assert!(ed.host_coop(0, "ab").unwrap_err().contains("at least 4"));
    let port = ed.host_coop(0, "back rooms").unwrap();
    assert!(ed.is_playing(), "hosting plays the level");
    // Someone joins (here, from this computer) and gets the level's things.
    let mut jw = hearth_world::World::new();
    let mut join = hearth_game::net::Join::connect(&format!("127.0.0.1:{port}"), "Ally", "back rooms", hearth_game::levels::registry()).unwrap();
    for _ in 0..40 {
        ed.frame(&mut r, 1.0 / 30.0);
        join.update(&mut jw, 1.0 / 30.0);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(jw.query::<hearth_world::Name>().any(|(_, n)| n.0 == "Cube"), "the cube came over");
    assert!(jw.query::<hearth_world::Name>().any(|(_, n)| n.0 == "Floor"));
    ed.stop(&mut r);
    assert!(ed.world().resource::<hearth_game::net::Host>().is_none(), "stopping the playtest stops hosting");
}

#[test]
fn a_cinematic_renders_to_a_film_that_plays_back() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    let dir = std::env::temp_dir().join(format!("hearth-movie-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    ed.folder = dir.clone();
    let cam = ed.game.world.spawn_named("Shot camera", Transform::at(Vec3::new(0.0, -6.0, 2.0)));
    ed.game.world.insert(cam, hearth_game::View::default());
    let c = ed.game.world.spawn_named("Opening", Transform::default());
    let mut cine = hearth_game::Cinematic { length: 0.5, ..Default::default() };
    cine.add_shot(0.0, "Shot camera");
    ed.game.world.insert(c, cine);
    let file = ed.render_movie(c, &mut r).unwrap();
    assert_eq!(file, dir.join("opening.h264"));
    let mut film = hearth_video::Video::open(&file, 30.0).unwrap();
    assert_eq!((film.width, film.height), (1280, 720));
    film.advance(10.0).unwrap();
    assert!((14..=15).contains(&film.frames), "half a second at 30 a second: {}", film.frames);
    // the vertical film from the same render (the owner's rule: every video in both shapes)
    let mut tall = hearth_video::Video::open(&dir.join("opening-vertical.h264"), 30.0).unwrap();
    assert_eq!((tall.width, tall.height), (720, 1280));
    tall.advance(10.0).unwrap();
    assert_eq!(tall.frames, film.frames);
    assert_eq!((r.width, r.height), (640, 400), "the editor's picture size is put back");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pictures of the screens rebuilt to their approved mockups (looked at next to the mockups; Hearth's look on them).
#[test]
fn the_approved_screens_draw() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-screens-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Levels")).unwrap();
    std::fs::write(dir.join("project.json"), r#"{"project_name": "Noclip Protocol"}"#).unwrap();
    std::fs::write(dir.join("Levels/level0.json"), r#"{"format": 1, "entities": []}"#).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.folder = dir.join("Levels");
    let size = [1600, 1000];
    for (name, c) in [("package", Command::Package), ("project", Command::ProjectSettings), ("hub", Command::Hub), ("settings", Command::Settings), ("console", Command::ConsoleAndLogs), ("profiler", Command::ShowProfiler), ("lighting", Command::Lighting), ("physics", Command::PhysicsSettings), ("audio", Command::AudioMixing), ("new-level", Command::NewLevel), ("scripts", Command::ScriptConsole), ("levelgen", Command::LevelGenerator), ("coop", Command::CoopTest)] {
        ed.package = None;
        ed.project_settings = None;
        ed.show_hub = false;
        ed.show_settings = false;
        ed.console_pane = None;
        ed.profiler = None;
        ed.lighting = None;
        ed.physics_pane = None;
        ed.mixer_pane = None;
        ed.level_dialog = None;
        ed.script_console = None;
        ed.levelgen = None;
        ed.run(c, &mut r);
        if let Some(l) = &mut ed.lighting {
            l.compare = true;
            l.want_before = true;
            l.look = hearth_editor::lighting_pane::built_in()[0].clone();
        }
        let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../target/renders/screen-{name}.png"));
        hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    }
    // The other tools' windows, each in an editor of its own (so nothing of one shows behind the next), to look at
    // beside their mockups too.
    for (name, c) in [("about", Command::About), ("import", Command::Import), ("voice-studio", Command::VoiceStudio), ("processing", Command::AssetProcessor), ("tests", Command::RunTests), ("particles", Command::ParticleEditor), ("live-parts", Command::LiveParts), ("python", Command::PythonScripts), ("remote", Command::RemoteConsole)] {
        let mut other = Editor::new(&mut r);
        other.folder = dir.join("Levels");
        if name == "particles" {
            // The Particle editor is for something with particles: a dust emitter, chosen.
            let e = other.game.world.spawn_named("Dust", hearth_world::Transform::default());
            other.game.world.insert(e, hearth_game::ParticleEmitter::default());
            other.selected = Some(e);
        }
        if !other.can(c) {
            println!("::notice::{name} can't be opened in a new level, so it has no picture");
            continue;
        }
        other.run(c, &mut r);
        let img = screenshot(&mut other, &mut r, size, 3).unwrap();
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../target/renders/screen-{name}.png"));
        hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    }
    // Assets, on a material (as approved).
    ed.script_console = None;
    for d in ["Levels/textures", "Levels/materials", "Levels/prefabs", "Player"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let mut wall = image::RgbaImage::new(64, 64);
    for p in wall.pixels_mut() {
        *p = image::Rgba([200, 170, 90, 255]);
    }
    wall.save(dir.join("Levels/textures/wall.png")).unwrap();
    std::fs::write(dir.join("Levels/materials/level0_wallpaper.material.json"), r#"{"color": [0.6, 0.45, 0.15, 1.0], "texture": "../textures/wall.png"}"#).unwrap();
    for n in ["L0_Wall", "L0_Pillar", "L0_Ceiling"] {
        std::fs::write(dir.join(format!("Levels/prefabs/{n}.prefab.json")), format!(r#"{{"entities": [{{"components": {{"Name": "{n}", "MaterialRef": {{"file": "../materials/level0_wallpaper.material.json"}}}}}}]}}"#)).unwrap();
    }
    std::fs::write(dir.join("Player/step.ogg"), b"ogg").unwrap();
    let coop = ed.coop.take();
    ed.run(Command::Assets, &mut r);
    let pane = ed.assets.as_mut().expect("Assets opens");
    pane.picked = Some(dir.join("Levels/materials/level0_wallpaper.material.json"));
    pane.place = hearth_editor::assets_pane::Place::Folder("Levels".into());
    let img = screenshot(&mut ed, &mut r, size, 4).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-assets.png"), &img, size[0], size[1]).unwrap();
    let pane = ed.assets.as_ref().unwrap();
    assert_eq!(hearth_editor::assets_pane::used_in(&pane.assets, &pane.users[&dir.join("Levels/materials/level0_wallpaper.material.json")]), "3 prefabs");
    ed.assets = None;
    ed.coop = coop;
    // Add component on the Sun.
    let sun = ed.world().query::<hearth_world::Name>().find(|(_, n)| n.0 == "Sun").map(|(e, _)| e);
    ed.selected = sun;
    ed.run(Command::AddComponent, &mut r);
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-add-component.png"), &img, size[0], size[1]).unwrap();
    ed.add_component = None;
        // The co-op test hosted while it was open.
    assert!(ed.world().resource::<hearth_game::net::Host>().is_some(), "opening the co-op test hosts the level");
    ed.coop = None;
    ed.stop(&mut r);
    ed.profiler = None;
    // The cards at the top right.
    ed.console_pane = None;
    ed.show_settings = false;
    for (title, text, kind, action) in [("Build failed", "Build stopped at step 2 of 4 (check the levels): level0.json has a broken model", hearth_editor::toasts::Kind::Bad, Some(("Open build log", hearth_editor::toasts::Action::OpenBuildLog))), ("Memory is getting low", hearth_editor::toasts::memory_words(1126, true).as_str(), hearth_editor::toasts::Kind::Careful, None)] {
        ed.toast(hearth_editor::toasts::Toast { title: title.into(), text: text.to_string(), kind, made: std::time::Instant::now(), action, claude: action.is_some() });
    }
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-toasts.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Monster pathing as approved: the top view with the walk area, a monster that heard footsteps and hunts, the
/// monsters in the test and their settings.
#[test]
fn monster_pathing_shows_the_walk_area_and_who_hunts() {
    use glam::Vec3;
    use hearth_physics::{Body, Shape, ShapeKind};
    use hearth_world::Transform;
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    // The new level's floor is 1.6 km across: too big to map finely; this test's own floor instead.
    let big: Vec<_> = ed.game.world.query::<hearth_world::Name>().filter(|(_, n)| n.0 == "Floor").map(|(e, _)| e).collect();
    for e in big {
        ed.game.world.despawn(e);
    }
    let solid = |ed: &mut Editor, name: &str, at: Vec3, half: Vec3| {
        let e = ed.game.world.spawn_named(name, Transform::at(at));
        ed.game.world.insert(e, Body::Fixed);
        ed.game.world.insert(e, Shape::new(ShapeKind::Box { half }));
    };
    solid(&mut ed, "Floor", Vec3::new(0.0, 0.0, -0.05), Vec3::new(12.0, 8.0, 0.05));
    solid(&mut ed, "Wall", Vec3::new(-3.0, 0.0, 1.5), Vec3::new(5.0, 0.15, 1.5));
    solid(&mut ed, "Pillar", Vec3::new(5.0, -3.0, 1.5), Vec3::new(1.0, 1.0, 1.5));
    let smiler = ed.game.world.spawn_named("Smiler", Transform::at(Vec3::new(-9.0, -6.0, 1.0)));
    ed.game.world.insert(smiler, hearth_nav::hunt::Hunter { avoid_lights: true, ..Default::default() });
    ed.game.world.insert(smiler, hearth_nav::Navigator::default());
    let hound = ed.game.world.spawn_named("Hound", Transform::at(Vec3::new(8.0, 5.0, 1.0)));
    ed.game.world.insert(hound, hearth_nav::hunt::Hunter::default());
    let chris = ed.game.world.spawn_named("Chris", Transform::at(Vec3::new(4.0, 3.0, 1.0)));
    ed.game.world.insert(chris, hearth_nav::hunt::Prey);
    ed.game.world.update_transforms();
    ed.run(Command::Pathing, &mut r);
    let size = [1600, 1000];
    let _ = screenshot(&mut ed, &mut r, size, 2).unwrap();
    let map = ed.pathing.as_ref().and_then(|p| p.map.clone()).expect("the walk map is built when it opens");
    ed.game.world.insert_resource(map);
    // Chris walks; the Smiler hears the footsteps and goes to look.
    ed.game.world.insert_resource(hearth_world::Time { delta: 0.1, ..Default::default() });
    hearth_nav::hunt::system(&mut ed.game.world);
    ed.game.world.get_mut::<Transform>(chris).unwrap().translation = Vec3::new(-4.0, 3.0, 1.0);
    ed.game.world.update_transforms();
    hearth_nav::hunt::system(&mut ed.game.world);
    hearth_nav::Navigator::system(&mut ed.game.world);
    let h = ed.game.world.get::<hearth_nav::hunt::Hunter>(smiler).unwrap().clone();
    assert!(h.heard.is_some(), "{:?}", h.state);
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-pathing.png");
    hearth_render::save_png(&out, &img, size[0], size[1]).unwrap();
}

/// The approved Viewport: the tool box, the bar (World or Local, snaps, the kind of view, Lit or Wireframe), the axis
/// gizmo, the status bar and Play here, split into four views, and its options window.
#[test]
fn the_viewport_has_its_tools_split_views_and_options() {
    use hearth_editor::viewport::ViewKind;
    use hearth_editor::{Driver, Tool};
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let cube = ed.add_primitive(BasicShape::Cube, &mut r);
    ed.selected = Some(cube);
    // Keys: Q chooses, W moves, X flips world and local, F focuses.
    let mut d = Driver::new(&r, [1280, 800]);
    d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    let key = |k: egui::Key| vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
    d.frame(&mut ed, &mut r, key(egui::Key::Q)).unwrap();
    assert_eq!(ed.tool, Tool::Select);
    d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    assert!(ed.handle_points.is_none(), "the choose tool has no handles");
    d.frame(&mut ed, &mut r, key(egui::Key::W)).unwrap();
    assert_eq!(ed.tool, Tool::Move);
    let local = ed.settings.values.local_axes;
    d.frame(&mut ed, &mut r, key(egui::Key::X)).unwrap();
    assert_ne!(ed.settings.values.local_axes, local, "X flips world and local");
    ed.camera.eye = glam::Vec3::new(0.0, -200.0, 50.0);
    d.frame(&mut ed, &mut r, key(egui::Key::F)).unwrap();
    assert!(ed.camera.eye.length() < 30.0, "F brings the camera to the chosen thing: {:?}", ed.camera.eye);
    // Settings › Controls and keys: Move gets M (pressed while choosing); W then no longer moves.
    ed.run(Command::Settings, &mut r);
    ed.settings_page = 3;
    ed.key_capture = Some(Command::ToolMove);
    d.frame(&mut ed, &mut r, key(egui::Key::M)).unwrap();
    assert_eq!(ed.settings.values.keys.get("ToolMove").map(String::as_str), Some("M"));
    assert!(ed.key_capture.is_none() && ed.key_of(Command::ToolMove) == "M");
    ed.show_settings = false;
    ed.tool = Tool::Select;
    d.frame(&mut ed, &mut r, key(egui::Key::W)).unwrap();
    assert_eq!(ed.tool, Tool::Select, "W isn't Move's any more");
    d.frame(&mut ed, &mut r, key(egui::Key::M)).unwrap();
    assert_eq!(ed.tool, Tool::Move, "M is");
    ed.settings.values.keys.clear();
    // Looking from the top.
    ed.look_as(ViewKind::Top);
    assert!(ed.camera.pitch < -80.0 && ed.view_kind == ViewKind::Top);
    ed.look_as(ViewKind::Perspective);
    // Wireframe only where it can be drawn (greyed with why otherwise).
    ed.run(Command::Wireframe, &mut r);
    d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    assert_eq!(ed.wireframe, ed.can_wireframe, "wireframe turns on only where this graphics card can draw it");
    if !ed.can_wireframe {
        assert!(ed.why_not(Command::Wireframe).is_some());
    }
    ed.wireframe = false;
    // Settings › Graphics in the view: off only ever takes away.
    ed.scene.ray_tracing = true;
    ed.settings.values.view_ray_tracing = false;
    ed.settings.values.view_air = false;
    d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    assert!(!ed.scene.ray_tracing && ed.scene.god_rays.is_none() && ed.scene.fog.is_none());
    ed.settings.values.view_ray_tracing = true;
    ed.settings.values.view_air = true;
    // Split 4: three more views, each drawn.
    ed.run(Command::SplitFour, &mut r);
    assert_eq!(ed.splits.len(), 3);
    for _ in 0..3 {
        d.frame(&mut ed, &mut r, Vec::new()).unwrap();
    }
    assert!(ed.splits.iter().all(|s| s.texture.is_some()), "each split view has its picture");
    ed.run(Command::ViewportOptions, &mut r);
    let size = [1600, 1000];
    let img = screenshot(&mut ed, &mut r, size, 4).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-viewport-split.png"), &img, size[0], size[1]).unwrap();
    ed.run(Command::SplitOne, &mut r);
    assert!(ed.splits.is_empty());
    ed.viewport_pane = false;
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-viewport.png"), &img, size[0], size[1]).unwrap();
    // Play here: the player starts at the camera.
    ed.camera.eye = glam::Vec3::new(3.0, -4.0, 2.0);
    ed.play_here();
    assert!(ed.is_playing());
    ed.stop(&mut r);
}

/// The splash as approved: the ember's light, the flame tile, the name and version, the real step and how far
/// along, which project, what it's built on.
#[test]
fn the_splash_draws_as_approved() {
    use hearth_editor::{splash, Driver};
    let Some(r) = renderer() else { return };
    let mut d = Driver::new(&r, [1600, 1000]);
    let mut s = splash::Startup::new("Noclip Protocol");
    s.done = 1;
    let img = d.draw(&r, |ui| splash::show(ui, &s)).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-splash.png"), &img, 1600, 1000).unwrap();
    // The middle (the flame tile) is ember; a corner is the dark back.
    let at = |x: usize, y: usize| { let k = (y * 1600 + x) * 4; [img[k], img[k + 1], img[k + 2]] };
    let tile = at(760, 290);
    assert!(tile[0] > 180 && tile[1] > 80 && tile[2] < 120, "the flame tile: {tile:?}");
    let corner = at(5, 5);
    assert!(corner.iter().all(|c| *c < 30), "the back: {corner:?}");
}

/// The approved Cinematics screen: shots with a move and a lens, a voice line's words on screen, lamps flickering
/// for a while and back after, drawn by the engine through the shot's camera.
#[test]
fn cinematics_say_lines_move_cameras_and_flicker_lamps() {
    use hearth_game::cinematics::{LightClip, LightEffect, ShotLook, Subtitles, VoiceClip};
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let _box = ed.add_primitive(BasicShape::Cube, &mut r);
    let lamp = ed.add_lamp(&mut r);
    ed.game.world.get_mut::<hearth_world::Name>(lamp).unwrap().0 = "Hall lamp".into();
    let bright = ed.game.world.get::<Lamp>(lamp).unwrap().intensity;
    let cam = ed.add_camera(&mut r);
    ed.game.world.get_mut::<hearth_world::Name>(cam).unwrap().0 = "BriefingCam_B".into();
    let mut c = hearth_game::Cinematic { length: 6.0, ..Default::default() };
    c.add_shot(0.0, "BriefingCam_B");
    c.shots[0].name = "Briefing room, slow push in".into();
    c.shots[0].push = 2.0;
    c.shots[0].lens = 35.0;
    c.voices.push(VoiceClip { at: 0.5, scene: "Foundation intro".into(), id: "3".into(), name: "Halvorsen 3".into(), text: "We call it Level 0.".into(), file: String::new(), length: 2.0 });
    c.lights.push(LightClip { at: 3.0, length: 1.0, name: "Power flicker".into(), effect: LightEffect::Off, lamps: "hall".into() });
    let ce = ed.game.world.spawn_named("Intro: the briefing", Transform::default());
    ed.game.world.insert(ce, c);
    ed.run(Command::Cinematics, &mut r);
    if let Some(p) = &mut ed.cine {
        p.selected = Some(hearth_editor::cine_pane::Clip::Shot(0));
    }
    ed.game.world.get_mut::<hearth_game::Cinematic>(ce).unwrap().time = 1.0;
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 4).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-cinematics.png"), &img, 1600, 1000).unwrap();
    // Played: the words show while the line is said, the camera pushes in through a 35 mm lens, the lamp goes out
    // for a second and comes back as bright as it was.
    ed.game.world.get_mut::<hearth_game::Cinematic>(ce).unwrap().time = 0.0;
    ed.game.world.get_mut::<hearth_game::Cinematic>(ce).unwrap().playing = true;
    ed.play();
    let mut said = false;
    let mut dark = false;
    let mut pushed = 0.0f32;
    for _ in 0..300 {
        ed.frame(&mut r, 1.0 / 60.0);
        said |= ed.game.world.resource::<Subtitles>().and_then(|s| s.0.clone()).as_deref() == Some("We call it Level 0.");
        dark |= ed.game.world.get::<Lamp>(lamp).unwrap().intensity < bright * 0.01;
        pushed = pushed.max(ed.game.world.get::<ShotLook>(cam).map(|l| l.forward).unwrap_or(0.0));
    }
    assert!(said, "the line's words are shown");
    assert!(dark, "the hall lamp went out");
    assert!(pushed > 1.0, "the camera pushed in: {pushed}");
    assert!((ed.game.world.get::<Lamp>(lamp).unwrap().intensity - bright).abs() < 1e-3, "and the lamp is as bright as it was after");
    assert!((hearth_game::cinematics::lens_fov(35.0) - 37.8).abs() < 0.2);
    ed.stop(&mut r);
}

/// The approved military HUD (Noclip Protocol's Player HUD) on the Game UI editor's canvas, with the approved
/// picture's values: a picture to set beside the mockup.
#[test]
fn the_military_hud_is_drawn_as_approved() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let dir = std::env::temp_dir().join(format!("hearth-hud-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ed.folder = dir.clone();
    ed.run(Command::GameUi, &mut r);
    let pane = ed.ui_editor.as_mut().expect("the Game UI editor opens");
    pane.canvas = hearth_game::military_hud::install(&dir.join("ui")).unwrap();
    pane.samples = hearth_game::military_hud::SAMPLES.into();
    pane.screen = 0;
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-military-hud.png"), &img, 1600, 1000).unwrap();
    assert!(dir.join("ui/military-hud/visor.png").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The approved Game UI editor: layers with groups, a meter bound to a game value that pulses when low, a list, a
/// key prompt that hides on a controller, the canvas on the Steam Deck's screen.
#[test]
fn the_game_ui_editor_shows_layers_and_a_bound_meter() {
    use hearth_game::canvas::{Canvas, Element, Kind};
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.run(Command::GameUi, &mut r);
    let pane = ed.ui_editor.as_mut().expect("the Game UI editor opens");
    pane.canvas = Canvas {
        elements: vec![
            Element { name: "HUD".into(), kind: Kind::Group, anchor: [0.0, 0.0], size: [1920.0, 1080.0], ..Element::default() },
            Element { name: "Health bar".into(), parent: "HUD".into(), kind: Kind::Bar { value: "health".into(), max: 100.0 }, anchor: [0.0, 1.0], pivot: [0.0, 1.0], offset: [24.0, -40.0], size: [240.0, 8.0], color: [0.9, 0.35, 0.15, 1.0], ..Element::default() },
            Element { name: "Sanity meter".into(), parent: "HUD".into(), kind: Kind::Meter { value: "player.sanity".into(), max: 100.0 }, anchor: [0.0, 1.0], pivot: [0.0, 1.0], offset: [280.0, -14.0], size: [52.0, 52.0], color: [0.55, 0.7, 0.95, 1.0], pulse_below: 0.25, ..Element::default() },
            Element { name: "Ammo counter".into(), parent: "HUD".into(), kind: Kind::Text { text: "{ammo} / {ammo.spare}".into(), size: 28.0 }, anchor: [1.0, 1.0], pivot: [1.0, 1.0], offset: [-24.0, -24.0], size: [140.0, 40.0], ..Element::default() },
            Element { name: "Interact prompt".into(), parent: "HUD".into(), kind: Kind::Text { text: "[E] Open hatch".into(), size: 13.0 }, anchor: [0.5, 0.75], pivot: [0.5, 0.5], size: [140.0, 28.0], gamepad: false, backed: true, ..Element::default() },
            Element { name: "Squad list".into(), parent: "HUD".into(), kind: Kind::List { count: "squad".into(), text: "{squad.{i}.name} · {squad.{i}.state}".into(), size: 12.0 }, anchor: [1.0, 0.0], pivot: [1.0, 0.0], offset: [-24.0, 24.0], size: [96.0, 100.0], ..Element::default() },
        ],
        ..Canvas::default()
    };
    pane.samples = "health 72, player.sanity 18, ammo 24, ammo.spare 96, squad 3, squad.0.name Chris, squad.0.state 100, squad.1.name Sam, squad.1.state 64, squad.2.name Alex, squad.2.state down".into();
    pane.picked = Some(2);
    pane.screen = 1;
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-ui-editor.png"), &img, 1600, 1000).unwrap();
    // Preview in game: the canvas is on the screen with the values tried.
    ed.preview_canvas();
    assert!(ed.is_playing());
    assert_eq!(ed.game.world.resource::<hearth_game::canvas::ShownCanvases>().map(|s| s.0.len()), Some(1));
    ed.stop(&mut r);
}

/// The approved Script Canvas: When the player enters → Has the keycard? → Open the door, or Say a line; saved by
/// itself with its script, which goes on its trigger.
#[test]
fn the_script_canvas_builds_the_exit_door() {
    use hearth_editor::graph::{templates, NodeKind};
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-canvas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    let zone = ed.add_empty(&mut r);
    ed.game.world.get_mut::<hearth_world::Name>(zone).unwrap().0 = "ExitDoorZone".into();
    ed.run(Command::ScriptGraph, &mut r);
    let g = ed.graph.as_mut().expect("the Script Canvas opens");
    let t = templates();
    let when = g.add_template(&t[0]);
    if let Some(NodeKind::When { on, .. }) = g.graph.node_mut(when).map(|n| &mut n.kind) {
        *on = "ExitDoorZone".into();
    }
    let check = g.add_template(&t[7]);
    let open = g.add_template(&t[4]);
    g.picked = Some(check);
    let say = g.add_template(&t[9]);
    g.graph.wire(check, open, false).unwrap();
    g.graph.wire(check, say, true).unwrap();
    // Laid out as approved: the check below its When, Yes up and right, No down and right.
    let at = |id: u32| g.graph.node(id).unwrap().at;
    assert!(at(check)[1] > at(when)[1] && at(open)[1] < at(check)[1] && at(say)[1] > at(check)[1], "laid out as approved");
    assert_eq!(hearth_editor::graph::rows_of(g.graph.node(say).unwrap()).len(), 2, "a long line wraps in its box");
    g.picked = None;
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-script-canvas.png"), &img, 1600, 1000).unwrap();
    // Saved by itself: the graph, its script, and the script on the trigger.
    std::thread::sleep(std::time::Duration::from_millis(900));
    let _ = screenshot(&mut ed, &mut r, [1600, 1000], 2).unwrap();
    let hs = dir.join(ed.graph.as_ref().unwrap().script_file());
    assert!(hs.is_file(), "the script was written");
    assert!(std::fs::read_to_string(&hs).unwrap().contains("ran("), "the game's version tells which block ran");
    assert_eq!(ed.game.world.get::<hearth_game::scripting::Script>(zone).map(|s| s.file.clone()), Some(ed.graph.as_ref().unwrap().script_file()), "the script went on its trigger");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_material_canvas_makes_a_damp_wallpaper_type() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-matcanvas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("textures")).unwrap();
    // A wallpaper picture for the Texture block.
    let mut px = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let stripe = if (x / 8) % 2 == 0 { 200 } else { 170 };
            px.extend_from_slice(&[stripe, (stripe as u32 * 9 / 10 + y % 4) as u8, 120, 255]);
        }
    }
    hearth_render::save_png(&dir.join("textures/wallpaper.png"), &px, 64, 64).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    ed.run(Command::MaterialCanvas, &mut r);
    let pane = ed.matcanvas.as_ref().unwrap();
    assert!(pane.canvas.nodes.iter().any(|n| matches!(&n.block, hearth_editor::matcanvas_pane::Block::Texture { file, .. } if file.ends_with("wallpaper.png"))), "starts from the project's wallpaper");
    let size = [1600, 1000];
    let img = screenshot(&mut ed, &mut r, size, 4).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-material-canvas.png"), &img, size[0], size[1]).unwrap();
    assert!(ed.materials.as_ref().is_some_and(|m| m.hidden && m.picture.is_some()), "the engine draws its preview");
    assert!(ed.graphics_api.len() > 1, "says which graphics API it compiles for");
    let path = ed.matcanvas.as_ref().unwrap().save().unwrap();
    let m = hearth_game::materials::MaterialFile::load(&path).unwrap();
    assert!(m.damp > 0.0 && m.damp_height > 0.0 && m.canvas.is_some(), "saved as a material type, blocks kept: {m:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_level_splits_into_a_world_grid_and_comes_back_from_the_level_menu() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-grid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.folder = dir.clone();
    assert!(!ed.can(Command::WorldGridSplit), "an unsaved level can't be split");
    assert!(ed.why_not(Command::WorldGridSplit).unwrap().contains("Save the level first"));
    assert!(ed.why_not(Command::WorldGridGather).unwrap().contains("no world grid"));
    for i in 0..30 {
        let e = ed.add_primitive(BasicShape::Cube, &mut r);
        ed.game.world.get_mut::<Transform>(e).unwrap().translation = Vec3::new(i as f32 * 40.0, 300.0, 0.0);
    }
    let shapes = ed.world().query::<Primitive>().count();
    let level = dir.join("plains.json");
    ed.save(&level).unwrap();
    ed.run(Command::WorldGridSplit, &mut r);
    assert!(dir.join("plains-grid/grid.json").exists(), "{:?}", ed.notes);
    assert!(ed.world().query::<Primitive>().count() < shapes - 29, "the cubes went into cells");
    assert!(ed.can(Command::WorldGridGather) && ed.can(Command::WorldGridProxies) && !ed.can(Command::WorldGridSplit));
    assert!(std::fs::read_to_string(&level).unwrap().contains("WorldGrid"), "saved straight after");
    ed.run(Command::WorldGridProxies, &mut r);
    assert!(ed.notes.iter().any(|n| n.contains("far proxies built")), "{:?}", ed.notes);
    ed.run(Command::WorldGridGather, &mut r);
    assert_eq!(ed.world().query::<Primitive>().count(), shapes);
    assert!(!dir.join("plains-grid").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Sound graphs: the engine hum template, its rpm to try, its waveform; then the laser.
#[test]
fn sound_graphs_show_the_nodes_and_the_waveform() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let dir = std::env::temp_dir().join(format!("hearth-sound-graphs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ed.folder = dir.clone();
    ed.run(Command::SoundGraphs, &mut r);
    let pane = ed.sound_graph.as_mut().expect("Sound graphs opens");
    pane.picked = 6;
    assert!(pane.wave.iter().any(|s| s.abs() > 0.05), "the hum is heard");
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-sound-graph-engine.png"), &img, 1600, 1000).unwrap();
    let pane = ed.sound_graph.as_mut().unwrap();
    pane.graph = hearth_audio::graph::templates().remove(1);
    pane.picked = 0;
    pane.refresh();
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-sound-graph-laser.png"), &img, 1600, 1000).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Claude in the editor, with the button that copies the MCP set-up for any AI app (hearth-mcp).
#[test]
fn the_claude_panel_offers_the_mcp_set_up() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    ed.run(Command::Claude, &mut r);
    assert!(ed.claude.is_some());
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-claude-mcp.png"), &img, 1600, 1000).unwrap();
}

/// Destruction: the picked wall broken by the standard steps (its bottom anchored), drawn pulled apart, then baked
/// next to the level; the wall then breaks into exactly those pieces.
#[test]
fn destruction_breaks_the_picked_wall_and_bakes_its_pieces() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let dir = std::env::temp_dir().join(format!("hearth-destruction-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ed.folder = dir.clone();
    let wall = ed.game.world.spawn_named("Wall", Transform::at(Vec3::new(0.0, 0.0, 1.5)));
    ed.game.world.insert(wall, hearth_physics::Body::Fixed);
    ed.game.world.insert(wall, hearth_physics::Shape::new(hearth_physics::ShapeKind::Box { half: Vec3::new(2.0, 0.15, 1.5) }));
    ed.selected = Some(wall);
    ed.run(Command::Destruction, &mut r);
    let mesh = hearth_game::destruction::own_mesh(&ed.game.world, wall);
    let pane = ed.fracture_pane.as_mut().expect("Destruction opens");
    if let hearth_fracture::Step::Anchor { below } = &mut pane.graph.nodes[4].step {
        *below = -1.45;
    }
    pane.run(&mesh);
    let c = pane.result.clone().unwrap().unwrap();
    assert!(c.parts.len() >= 10 && c.parts.iter().any(|p| p.anchored), "{} pieces", c.parts.len());
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-destruction.png"), &img, 1600, 1000).unwrap();
    let said = ed.bake_destruction().unwrap();
    assert!(said.ends_with("pieces in wall.hfracture"), "{said}");
    assert_eq!(hearth_fracture::Collection::load(&dir.join("wall.hfracture")).unwrap(), c);
    assert_eq!(ed.game.world.get::<hearth_game::destruction::Destructible>(wall).map(|d| d.file.as_str()), Some("wall.hfracture"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Abilities and combat: the example sword combo on its timeline, no problems, and Try it on a training dummy;
/// then an ability's card (the heavy slash: its cost, cooldown, tags and effects).
#[test]
fn abilities_and_combat_show_the_combo_and_try_it_on_a_dummy() {
    use hearth_editor::ability_pane::Section;
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let dir = std::env::temp_dir().join(format!("hearth-abilities-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ed.folder = dir.clone();
    ed.run(Command::Abilities, &mut r);
    let pane = ed.ability_pane.as_mut().expect("Abilities and combat opens");
    assert!(pane.book.problems().is_empty(), "{:?}", pane.book.problems());
    pane.section = Section::Combos;
    pane.try_it();
    let trial = pane.trial.clone().expect("tried");
    assert_eq!(trial.lines.iter().filter(|l| l.contains("hits the dummy")).count(), 4, "{:#?}", trial.lines);
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-abilities-combo.png"), &img, 1600, 1000).unwrap();
    let pane = ed.ability_pane.as_mut().unwrap();
    pane.section = Section::Abilities;
    pane.picked = pane.names().iter().position(|n| n == "Heavy slash").unwrap();
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-abilities-heavy-slash.png"), &img, 1600, 1000).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The effect editor: sparks that leave smoke where they land, as stacks of modules, playing from the side.
#[test]
fn the_effect_editor_shows_the_stack_and_plays_it() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let thing = ed.add_primitive(BasicShape::Cube, &mut r);
    ed.selected = Some(thing);
    ed.run(Command::Effects, &mut r);
    let pane = ed.fx_pane.as_mut().expect("the effect editor opens");
    assert_eq!(pane.fx.emitters.len(), 2, "sparks and smoke");
    assert!(!pane.preview.bits(0).is_empty(), "it's playing");
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-effects.png"), &img, 1600, 1000).unwrap();
}

/// Layered materials: painted steel worn to rust, its slabs, what it works out to (pictures, a lit ball, how much
/// each slab shows).
#[test]
fn layered_materials_show_their_slabs_and_what_they_work_out_to() {
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let dir = std::env::temp_dir().join(format!("hearth-layered-editor-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ed.folder = dir.clone();
    ed.run(Command::LayeredMaterials, &mut r);
    let pane = ed.layered.as_mut().expect("Layered materials opens");
    assert!(matches!(pane.baked, Some(Ok(_))));
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-layered-materials.png"), &img, 1600, 1000).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Sandboxes: changes made in a sandbox don't touch the level; the ticked ones are merged into it and the rest stay
/// to try; Save keeps the sandbox; throwing it away brings the level back.
#[test]
fn a_sandbox_keeps_changes_apart_and_merges_only_the_ticked_ones() {
    use hearth_editor::sandbox::Kind;
    let Some(mut r) = renderer() else { return };
    let mut ed = Editor::new(&mut r);
    ed.settings = hearth_editor::settings::Settings::in_memory();
    let dir = std::env::temp_dir().join(format!("hearth-sandbox-editor-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let level = dir.join("hall.hlevel");
    let crate_ = ed.add_primitive(BasicShape::Cube, &mut r);
    ed.game.world.get_mut::<hearth_world::Name>(crate_).unwrap().0 = "Crate".into();
    let ball = ed.add_primitive(BasicShape::Sphere, &mut r);
    ed.game.world.get_mut::<hearth_world::Name>(ball).unwrap().0 = "Ball".into();
    assert!(ed.start_sandbox("Try it").is_err(), "the level isn't saved yet");
    ed.save(&level).unwrap();
    let saved_before = std::fs::read_to_string(&level).unwrap();
    ed.start_sandbox("Brighter hall").unwrap();
    // In the sandbox: move the crate, take the ball away, add a lamp.
    ed.game.world.get_mut::<Transform>(crate_).unwrap().translation = Vec3::new(3.0, 0.0, 0.5);
    ed.changed();
    ed.game.world.despawn(ball);
    ed.changed();
    ed.add_lamp(&mut r);
    let changes = ed.sandbox_changes();
    let words: Vec<String> = changes.iter().map(|c| c.words()).collect();
    assert_eq!(changes.len(), 3, "{words:?}");
    assert!(changes.iter().any(|c| matches!(c.kind, Kind::Removed) && c.name == "Ball"), "{words:?}");
    // Save keeps the sandbox, not the level.
    ed.save(&level).unwrap();
    assert_eq!(std::fs::read_to_string(&level).unwrap(), saved_before, "the level is untouched");
    assert_eq!(hearth_editor::sandbox::list(&level).len(), 1);
    // The picture: the sandbox and its changes, the crate's move ticked.
    ed.run(Command::Sandbox, &mut r);
    let moved = changes.iter().find(|c| c.name == "Crate").unwrap().key;
    ed.sandbox.as_mut().unwrap().ticked = vec![moved];
    let img = screenshot(&mut ed, &mut r, [1600, 1000], 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-sandbox.png"), &img, 1600, 1000).unwrap();
    // Merge only the crate's move.
    assert_eq!(ed.merge_sandbox().unwrap(), 1);
    let merged: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&level).unwrap()).unwrap();
    let names: Vec<&str> = merged["entities"].as_array().unwrap().iter().filter_map(|e| e["components"]["Name"].as_str()).collect();
    assert!(names.contains(&"Ball"), "the ball's removal wasn't ticked: {names:?}");
    assert!(merged.to_string().contains("3.0") || merged.to_string().contains("[3,"), "the crate moved in the level");
    assert!(!merged.to_string().contains("SandboxTag"), "no sandbox tags in the level's file");
    assert_eq!(ed.sandbox_changes().len(), 2, "the rest are still to try");
    // Throw the rest away: the level as merged comes back.
    ed.leave_sandbox(false, &mut r).unwrap();
    assert!(ed.sandbox.is_none());
    assert!(hearth_editor::names(ed.world()).contains_key("Ball"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn retargeting_has_its_own_tab_where_the_chains_are_set_tried_and_saved() {
    let Some(mut r) = renderer() else { return };
    let dir = std::env::temp_dir().join(format!("hearth-editor-retarget-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["Levels", "Characters", "Motions"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(dir.join("project.json"), r#"{"project_name": "Retarget test"}"#).unwrap();
    std::fs::write(dir.join("Levels/level0.json"), r#"{"format": 1, "entities": []}"#).unwrap();
    let ch = hearth_charmaker::make(&hearth_charmaker::Settings::default());
    let april = dir.join("Characters/april.vrm");
    std::fs::write(&april, hearth_charmaker::vrm::save(&ch, "retarget tab test")).unwrap();
    std::fs::write(dir.join("Motions/stand.bvh"), hearth_game::retarget::STANDING_BVH).unwrap();
    let mut ed = Editor::new(&mut r);
    ed.folder = dir.join("Levels");
    assert!(ed.can(Command::Retargeting));
    ed.run(Command::Retargeting, &mut r);
    {
        let pane = ed.retarget.as_mut().expect("the Retargeting tab opens");
        assert_eq!(pane.character.as_deref(), Some(april.as_path()), "the project's character is picked");
        assert!(pane.ready(), "{:?}", pane.problem);
        assert!(pane.motions.len() == 2, "the project's motion and the standing pose: {:?}", pane.motions);
        assert!(pane.map.chains.len() >= 5, "the standard chains: {:?}", pane.map.chains.iter().map(|c| &c.name).collect::<Vec<_>>());
        assert!(pane.problems().is_empty(), "{:?}", pane.problems());
        // Try it: the motion fits.
        pane.try_fit();
        assert!(matches!(&pane.status, Some(Ok(s)) if s.starts_with("Fits")), "{:?}", pane.status);
        // A change shows as unsaved; Save keeps it with the character's import settings.
        pane.map.chains[0].ik = !pane.map.chains[0].ik;
        assert!(pane.unsaved());
        pane.save().unwrap();
        assert!(!pane.unsaved());
        let (settings, note) = hearth_game::ImportSettings::for_model(&april);
        assert!(note.is_none());
        assert_eq!(settings.retarget.as_ref(), Some(&pane.map), "saved with the import settings");
        // Something that doesn't fit is said, and Try it says so too.
        pane.map.chains[0].target.push("tail".into());
        assert!(!pane.problems().is_empty());
        pane.try_fit();
        assert!(matches!(&pane.status, Some(Err(e)) if e.starts_with("Doesn't fit")), "{:?}", pane.status);
        // Fill the standard chains puts them back.
        pane.fill_standard();
        assert!(pane.problems().is_empty());
    }
    // Opened again: the saved chains come back.
    let saved = hearth_game::ImportSettings::for_model(&april).0.retarget.unwrap();
    ed.retarget = None;
    ed.run(Command::Retargeting, &mut r);
    assert_eq!(ed.retarget.as_ref().unwrap().map, saved);
    // A broken settings file (and backup) is never saved over.
    let file = hearth_game::ImportSettings::file_for(&april);
    std::fs::write(&file, "{ not json").unwrap();
    std::fs::write(hearth_save::backup_path(&file), "{ not json either").unwrap();
    let pane = ed.retarget.as_mut().unwrap();
    assert!(pane.save().is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ not json");
    std::fs::remove_file(&file).unwrap();
    let _ = std::fs::remove_file(hearth_save::backup_path(&file));
    // A model without humanoid bones is said plainly (with what to pick instead); Save and Try it wait.
    let plain = dir.join("Characters/rock.glb");
    std::fs::write(&plain, hearth_game::world_grid::proxy_glb(&[([0.5, 0.5, 0.5], hearth_render::MeshData { vertices: vec![hearth_render::Vertex { pos: [0.0; 3], normal: [0.0, 0.0, 1.0], uv: [0.0; 2] }, hearth_render::Vertex { pos: [1.0, 0.0, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0; 2] }, hearth_render::Vertex { pos: [0.0, 1.0, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0; 2] }], indices: vec![0, 1, 2], ..Default::default() })])).unwrap();
    let pane = ed.retarget.as_mut().unwrap();
    pane.look_again();
    pane.pick_character(&plain);
    assert!(!pane.ready() && pane.problem.as_deref().is_some_and(|p| p.contains("no humanoid bones")), "{:?}", pane.problem);
    pane.try_fit();
    assert!(matches!(pane.status, Some(Err(_))));
    pane.pick_character(&april);
    assert!(pane.ready());
    // Its own tab, beside the level (the Animation and Cinematics screens are as they were).
    let size = [1600, 1000];
    let img = screenshot(&mut ed, &mut r, size, 3).unwrap();
    hearth_render::save_png(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/screen-retargeting.png"), &img, size[0], size[1]).unwrap();
    assert!(!ed.show_animation && ed.cine.is_none());
    // Close closes it.
    ed.retarget = None;
    let _ = std::fs::remove_dir_all(&dir);
}
