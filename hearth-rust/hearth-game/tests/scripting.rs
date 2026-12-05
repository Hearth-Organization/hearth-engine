use glam::Vec3;
use hearth_game::input::KeyCode;
use hearth_game::scripting::{evaluate, Script, Scripts};
use hearth_game::{Control, Game, Hidden};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_script::Value;
use hearth_world::Transform;

const DOOR: &str = r#"
keep let opened = 0
when start() {
    say("ready")
}
when touched(other) {
    if other == "Player" {
        move_by(me(), 0, 0, 3)
        opened += 1
        send("door_opened", me())
        after(0.5, "close")
    }
}
when close() {
    move_by(me(), 0, 0, -3)
}
when pressed(action) {
    if action == "interact" {
        hide("Lamp")
    }
}
"#;

const LAMP: &str = r#"
let heard = ""
when door_opened(which) {
    heard = which
}
"#;

fn run(g: &mut Game, seconds: f32) {
    for _ in 0..(seconds * 60.0) as usize {
        g.tick(1.0 / 60.0);
    }
}

#[test]
fn scripts_hear_the_game_change_it_talk_to_each_other_and_reload() {
    let dir = std::env::temp_dir().join(format!("hearth-scripting-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("door.hs"), DOOR).unwrap();
    std::fs::write(dir.join("lamp.hs"), LAMP).unwrap();
    let mut g = Game::new("scripts");
    g.world.resource_mut::<Scripts>().unwrap().folder = dir.clone();
    let door = g.world.spawn_named("Door", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
    g.world.insert(door, Body::Fixed);
    g.world.insert(door, Shape { sensor: true, ..Shape::new(ShapeKind::Box { half: Vec3::splat(1.0) }) });
    g.world.insert(door, Script { file: "door.hs".into() });
    let lamp = g.world.spawn_named("Lamp", Transform::default());
    g.world.insert(lamp, Script { file: "lamp.hs".into() });
    // The player walks into the doorway (starts inside it).
    let player = g.world.spawn_named("Player", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
    g.world.insert(player, Body::Dynamic);
    g.world.insert(player, Shape::new(ShapeKind::Ball { radius: 0.3 }));
    run(&mut g, 0.1);
    assert!(g.notes.iter().any(|n| n == "door.hs: ready"), "{:?}", g.notes);
    assert!((g.world.get::<Transform>(door).unwrap().translation.z - 4.0).abs() < 1e-4, "the door opened");
    let scripts = g.world.resource::<Scripts>().unwrap();
    assert!(matches!(scripts.value(lamp, "heard"), Some(Value::Text(t)) if &*t == "Door"), "the lamp heard the door's event");
    assert!(matches!(scripts.value(door, "opened"), Some(Value::Num(n)) if n == 1.0));
    // Half a second later the door closes again by itself.
    run(&mut g, 0.6);
    assert!((g.world.get::<Transform>(door).unwrap().translation.z - 1.0).abs() < 1e-4, "it closed");
    // A key press.
    g.input_mut().set(Control::Key(KeyCode::KeyE), true);
    g.tick(1.0 / 60.0);
    assert!(g.world.has::<Hidden>(lamp), "interact hid the lamp");
    // A mistake while the game runs: noted, and the last good version keeps going.
    std::fs::write(dir.join("lamp.hs"), "let heard = \n when door_opened(").unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    std::fs::File::options().write(true).open(dir.join("lamp.hs")).unwrap().set_modified(later).unwrap();
    g.tick(1.0 / 60.0);
    assert!(g.notes.iter().any(|n| n.contains("lamp.hs") && n.contains("keeps running")), "{:?}", g.notes);
    assert!(matches!(g.world.resource::<Scripts>().unwrap().value(lamp, "heard"), Some(Value::Text(t)) if &*t == "Door"));
    // A script that isn't there is a note, once.
    let ghost = g.world.spawn_named("Ghost", Transform::default());
    g.world.insert(ghost, Script { file: "nowhere.hs".into() });
    run(&mut g, 0.1);
    assert_eq!(g.notes.iter().filter(|n| n.contains("nowhere.hs")).count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sums_are_worked_out_with_their_names() {
    assert_eq!(evaluate("2 * (x + 1)", &[("x", 3.0)]).unwrap(), 8.0);
    assert_eq!(evaluate("speed / 2 + 0.5", &[("speed", 5.0)]).unwrap(), 3.0);
    assert!(evaluate("1 +", &[]).is_err());
    assert!(evaluate("\"text\"", &[]).unwrap_err().contains("not a number"));
}

#[test]
fn the_projects_tests_run_and_say_what_failed() {
    let dir = std::env::temp_dir().join(format!("hearth-tests-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Levels")).unwrap();
    std::fs::create_dir_all(dir.join("Cache")).unwrap();
    std::fs::write(
        dir.join("maths.test.hs"),
        r#"
fn double(x) { return x * 2 }
fn test_doubles() { expect(double(2) == 4, "2 doubled is 4") }
fn test_wrong() { expect(double(2) == 5, "2 doubled is 5") }
fn helper() { return 1 }
"#,
    )
    .unwrap();
    std::fs::write(dir.join("Cache/ignored.test.hs"), "fn test_x() { expect(false, \"never run\") }").unwrap();
    let mut good = hearth_world::World::new();
    good.spawn_named("Crate", Transform::default());
    hearth_game::levels::save_file(&good, &hearth_game::levels::registry(), &dir.join("Levels/room.json")).unwrap();
    std::fs::write(dir.join("Levels/broken.json"), r#"{"format": 1, "entities": [{"id": 1, "components": {"Teleporter": {}}}]}"#).unwrap();
    std::fs::write(dir.join("settings.json"), r#"{"volume": 1}"#).unwrap();
    let r = hearth_game::testing::run_all(&dir);
    let names: Vec<&str> = r.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["maths.test.hs: test_doubles", "maths.test.hs: test_wrong", "Levels/broken.json", "Levels/room.json"], "helpers, built files and non-levels left out");
    assert!(r[0].passed && !r[1].passed && r[1].message.contains("2 doubled is 5"));
    assert!(!r[2].passed && r[2].message.contains("Teleporter"), "{}", r[2].message);
    assert!(r[3].passed);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_the_tests_a_change_touches_run_again() {
    use hearth_game::testing::{depends_on, run_changed, Impact};
    let dir = std::env::temp_dir().join(format!("hearth-impact-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Levels")).unwrap();
    let touch = |p: &std::path::Path, secs: u64| std::fs::File::options().write(true).open(p).unwrap().set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + secs)).unwrap();
    std::fs::write(dir.join("door.hs"), "fn opens() { return true }").unwrap();
    std::fs::write(dir.join("door.test.hs"), "fn test_door() { expect(true, \"opens\") }").unwrap();
    std::fs::write(dir.join("maths.test.hs"), "fn test_sum() { expect(1 + 1 == 2, \"Levels/room.json\") }").unwrap();
    let mut room = hearth_world::World::new();
    room.spawn_named("Crate", Transform::default());
    hearth_game::levels::save_file(&room, &hearth_game::levels::registry(), &dir.join("Levels/room.json")).unwrap();
    for f in ["door.hs", "door.test.hs", "maths.test.hs", "Levels/room.json"] {
        touch(&dir.join(f), 0);
    }
    let deps = depends_on(&dir, &dir.join("door.test.hs"));
    assert_eq!(deps, vec![dir.join("door.test.hs"), dir.join("door.hs")], "a test depends on the script it's named after");
    assert!(depends_on(&dir, &dir.join("maths.test.hs")).contains(&dir.join("Levels/room.json")), "and the files it names");
    let mut impact = Impact::default();
    let (all, ran) = run_changed(&dir, &mut impact);
    assert_eq!((all.len(), ran), (3, 3), "the first time, everything");
    let (_, ran) = run_changed(&dir, &mut impact);
    assert_eq!(ran, 0, "nothing changed: nothing runs");
    // The door script changes: only its test runs.
    touch(&dir.join("door.hs"), 10);
    let (all, ran) = run_changed(&dir, &mut impact);
    assert_eq!((all.len(), ran), (3, 1));
    // The level changes: it's checked again, and the maths test that names it runs.
    touch(&dir.join("Levels/room.json"), 20);
    let (_, ran) = run_changed(&dir, &mut impact);
    assert_eq!(ran, 2);
    // A failing test runs every time until it passes.
    std::fs::write(dir.join("door.test.hs"), "fn test_door() { expect(false, \"opens\") }").unwrap();
    touch(&dir.join("door.test.hs"), 30);
    let (all, ran) = run_changed(&dir, &mut impact);
    assert!(ran == 1 && all.iter().any(|t| !t.passed));
    let (_, ran) = run_changed(&dir, &mut impact);
    assert_eq!(ran, 1, "the failure is tried again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_script_pushes_a_crate() {
    let dir = std::env::temp_dir().join(format!("hearth-push-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kick.hs"), "when start() {\n    push(\"Crate\", 0, 0, 3)\n    push(\"Nobody\", 1, 0, 0)\n}\n").unwrap();
    let mut g = Game::new("push");
    g.world.resource_mut::<Scripts>().unwrap().folder = dir.clone();
    let floor = g.world.spawn_named("Floor", Transform::at(Vec3::new(0.0, 0.0, -0.5)));
    g.world.insert(floor, Body::Fixed);
    g.world.insert(floor, Shape::new(ShapeKind::Box { half: Vec3::new(10.0, 10.0, 0.5) }));
    let crate_ = g.world.spawn_named("Crate", Transform::at(Vec3::new(0.0, 0.0, 0.5)));
    g.world.insert(crate_, Body::Dynamic);
    g.world.insert(crate_, Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }));
    let kicker = g.world.spawn_named("Kicker", Transform::default());
    g.world.insert(kicker, Script { file: "kick.hs".into() });
    let mut highest = 0.5f32;
    for _ in 0..30 {
        g.tick(1.0 / 60.0);
        highest = highest.max(g.world.get::<Transform>(crate_).unwrap().translation.z);
    }
    assert!(highest > 0.7, "the crate was shoved up: {highest}");
    assert!(g.notes.iter().any(|n| n.contains("nothing called \"Nobody\"")), "{:?}", g.notes);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Script Canvas's blocks in the game: a keycard (has, give), a heavy door that opens over time with its sound,
/// a light going out heard by every script, a line said shown as subtitles, another level asked for, the rooms
/// shifted, and which block ran.
#[test]
fn keycards_doors_dying_lights_and_lines_work_in_scripts() {
    let dir = std::env::temp_dir().join(format!("hearth-scripting-canvas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("exit.hs"),
        r#"
let dark = ""
when start() {
    ran(1)
    if has("Level 2 keycard") {
        open("Exit door", "door_heavy_open", 1.0)
    } else {
        say("Reyes: Locked. There has to be a card somewhere.")
        give("Level 2 keycard")
    }
}
when light_died(which) {
    dark = which
    go_to("Level 1")
    shift_rooms()
}
"#,
    )
    .unwrap();
    let mut g = Game::new("canvas");
    g.world.resource_mut::<Scripts>().unwrap().folder = dir.clone();
    let door = g.world.spawn_named("Exit door", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
    let zone = g.world.spawn_named("ExitDoorZone", Transform::default());
    g.world.insert(zone, Script { file: "exit.hs".into() });
    let lamp = g.world.spawn_named("Hall lamp", Transform::default());
    g.world.insert(lamp, hearth_game::Lamp { color: [1.0; 3], intensity: 5.0, range: 8.0, cone: None, shadows: false, size: 0.0, length: 0.0, width: 0.0 });
    run(&mut g, 0.1);
    assert_eq!(g.world.resource::<hearth_game::scripting::Spoken>().map(|s| s.text.clone()).as_deref(), Some("Reyes: Locked. There has to be a card somewhere."));
    assert_eq!(g.world.resource::<hearth_game::scripting::Inventory>().and_then(|i| i.0.get("Level 2 keycard").copied()), Some(1), "the card was given");
    assert_eq!(g.world.resource::<hearth_game::scripting::ScriptTrace>().map(|t| (t.file.clone(), t.block)), Some(("exit.hs".to_string(), 1)));
    // With the card the door opens, over a second.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    std::fs::File::options().write(true).open(dir.join("exit.hs")).unwrap().set_modified(later).unwrap();
    let again = g.world.spawn_named("Second zone", Transform::default());
    g.world.insert(again, Script { file: "exit.hs".into() });
    run(&mut g, 0.5);
    let half = g.world.get::<Transform>(door).unwrap().translation.z;
    run(&mut g, 1.0);
    let open = g.world.get::<Transform>(door).unwrap().translation.z;
    assert!(half > 1.1 && half < 3.4 && (open - 3.5).abs() < 1e-3, "the door slid up over time: {half} then {open}");
    // The light goes out: every script hears it.
    g.world.get_mut::<hearth_game::Lamp>(lamp).unwrap().intensity = 0.0;
    run(&mut g, 0.1);
    assert!(matches!(g.world.resource::<Scripts>().unwrap().value(zone, "dark"), Some(Value::Text(t)) if &*t == "Hall lamp"));
    assert_eq!(g.world.resource::<hearth_game::scripting::NextLevel>().map(|n| n.0.clone()).as_deref(), Some("Level 1"));
    let _ = std::fs::remove_dir_all(&dir);
}
