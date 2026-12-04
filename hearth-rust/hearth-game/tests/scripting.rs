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
