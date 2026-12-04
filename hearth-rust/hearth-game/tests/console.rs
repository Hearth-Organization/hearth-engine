use hearth_game::console::{run, Console, Value};
use hearth_game::input::KeyCode;
use hearth_game::{Control, Game};

fn folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("hearth-console-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn console(g: &Game) -> &Console {
    g.world.resource::<Console>().unwrap()
}

fn file(p: &std::path::Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

#[test]
fn settings_and_keys_are_remembered_only_when_changed_and_put_back_next_time() {
    let dir = folder("remember");
    let path = dir.join("console.json");
    let mut g = Game::new("a");
    g.remember_console(&path).unwrap();
    assert!(!path.exists(), "nothing is written until something changes");
    run(&mut g.world, "physics_view 1");
    run(&mut g.world, "camera_shake 0.5");
    run(&mut g.world, "stats 1");
    run(&mut g.world, "stats 0");
    assert!(run(&mut g.world, "bind f5 stats 1").contains("F5 runs: stats 1"));
    let saved = file(&path);
    assert_eq!(saved["settings"]["physics_view"], "1");
    assert_eq!(saved["settings"]["camera_shake"], "0.5");
    assert!(saved["settings"].get("stats").is_none(), "put back to its default, so it isn't written: {saved}");
    assert_eq!(saved["keys"]["F5"], "stats 1");
    // A setting the game adds later (its own) is kept in the file, and picked up when it's added.
    let mut raw = file(&path);
    raw["settings"]["music_volume"] = "0.3".into();
    std::fs::write(&path, raw.to_string()).unwrap();

    // Next time: everything comes back.
    let mut g = Game::new("a");
    g.remember_console(&path).unwrap();
    assert!(console(&g).switch("physics_view") && console(&g).number("camera_shake") == Some(0.5));
    assert_eq!(console(&g).bound("F5"), Some("stats 1"));
    g.world.resource_mut::<Console>().unwrap().var("music_volume", Value::Number(1.0), "music");
    assert_eq!(console(&g).number("music_volume"), Some(0.3));
    run(&mut g.world, "camera_shake 1");
    let saved = file(&path);
    assert_eq!(saved["settings"]["music_volume"], "0.3", "other settings are never lost when one changes");
    assert!(saved["settings"].get("camera_shake").is_none());
    // The bound key runs its line when pressed, but not while typing in the console.
    g.world.resource_mut::<Console>().unwrap().open = true;
    g.input_mut().set(Control::Key(KeyCode::F5), true);
    g.tick(1.0 / 60.0);
    assert!(!console(&g).switch("stats"), "typing in the console doesn't fire keys");
    g.world.resource_mut::<Console>().unwrap().open = false;
    g.input_mut().set(Control::Key(KeyCode::F5), false);
    g.input_mut().set(Control::Key(KeyCode::F5), true);
    g.tick(1.0 / 60.0);
    assert!(console(&g).switch("stats"), "F5 ran stats 1");
    assert!(run(&mut g.world, "unbind F5").contains("free"));
    assert!(file(&path)["keys"].get("F5").is_none());
    assert!(run(&mut g.world, "bind Q2 stats 1").contains("isn't a key name"));
    assert!(run(&mut g.world, "camera_shake lots").contains("needs a number"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_broken_settings_file_is_never_written_over() {
    let dir = folder("broken");
    let path = dir.join("console.json");
    std::fs::write(&path, "{ \"settings\": { oops").unwrap();
    let mut g = Game::new("b");
    let err = g.remember_console(&path).unwrap_err();
    assert!(err.contains("nothing will be saved over"), "{err}");
    let answer = run(&mut g.world, "stats 1");
    assert!(answer.contains("stats = 1") && answer.contains("not remembered"), "it still works this time, and says it isn't kept: {answer}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ \"settings\": { oops", "the file is untouched");
    let _ = std::fs::remove_dir_all(&dir);
}
