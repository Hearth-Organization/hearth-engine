use glam::Vec3;
use hearth_editor::{names, screenshot, Editor};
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
    let cube = ed.add_primitive(BasicShape::Cube, &mut r);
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
    let cube = names(ed.world())["Cube"];
    let _ = cube;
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
