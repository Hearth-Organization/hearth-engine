//! Live parts, for real: a part is written, built by cargo (only it), loaded while the game runs, swapped for a
//! newer build without stopping, and a broken or panicking one never takes the game down.

use std::time::{Duration, Instant};

use hearth_game::parts::{self, LiveParts, Status};
use hearth_world::{Transform, World};

fn wait(lp: &mut LiveParts, world: &mut World, name: &str, playing: bool) -> Status {
    let until = Instant::now() + Duration::from_secs(240);
    loop {
        lp.frame(world, 1.0 / 60.0, playing);
        let s = lp.parts.iter().find(|p| p.name == name).map(|p| p.status.clone()).unwrap();
        if s != Status::Building || Instant::now() > until {
            return s;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

const DOOR: &str = r#"#[macro_use]
mod hearth;
use hearth::*;

fn start(w: &mut World) {
    w.log("door ready");
}
fn tick(w: &mut World) {
    if let Some(door) = w.find("Door") {
        let x = json_number(&w.get(door, "Transform").unwrap_or_default(), "translation").unwrap_or(0.0);
        let _ = x;
        w.set(door, "Transform", "{\"translation\":[0.0,3.0,0.0]}");
    }
    let n = w.value("door.ticks");
    w.set_value("door.ticks", n + 1.0);
    w.set_value("door.version", 1.0);
}
fn stop(w: &mut World) {
    w.set_value("door.stopped", 1.0);
}
part!(start, tick, stop);
"#;

#[test]
fn a_part_is_built_loaded_run_and_swapped_while_playing() {
    if parts::cargo().is_none() {
        println!("::notice::no cargo here, so live parts weren't built");
        return;
    }
    let project = std::env::temp_dir().join(format!("hearth-parts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(&project).unwrap();
    let mut world = World::new();
    let door = world.spawn_named("Door", Transform::default());
    let mut lp = LiveParts::new(&project);
    assert!(lp.parts.is_empty(), "a project with no parts folder has none");

    lp.write("door", DOOR).unwrap();
    let s = wait(&mut lp, &mut world, "door", true);
    assert_eq!(s, Status::Ready, "it built: {:?}", lp.parts[0].errors);
    for _ in 0..3 {
        lp.frame(&mut world, 1.0 / 60.0, true);
    }
    assert_eq!(world.get::<Transform>(door).unwrap().translation.y, 3.0, "the part moved the door");
    let values = |w: &World, k: &str| w.resource::<hearth_game::canvas::CanvasValues>().and_then(|v| v.0.get(k).copied()).unwrap_or(0.0);
    assert!(values(&world, "door.ticks") >= 3.0, "it ticks every frame while playing");
    assert!(lp.said.iter().any(|l| l == "door: door ready"), "what it said is in the console: {:?}", lp.said);

    // A newer build takes over without stopping: the old one's stop runs, then the new one's start and tick.
    lp.write("door", &DOOR.replace("\"door.version\", 1.0", "\"door.version\", 2.0")).unwrap();
    assert_eq!(wait(&mut lp, &mut world, "door", true), Status::Ready);
    lp.frame(&mut world, 1.0 / 60.0, true);
    assert_eq!(values(&world, "door.version"), 2.0, "the new code runs");
    assert_eq!(values(&world, "door.stopped"), 1.0, "the old one was stopped first");

    // Code that doesn't build: the errors say where, and the one before keeps running.
    lp.write("door", &DOOR.replace("w.set_value(\"door.version\", 1.0);", "w.set_value(\"door.version\", nope);")).unwrap();
    assert_eq!(wait(&mut lp, &mut world, "door", true), Status::DidNotBuild);
    let errors = lp.parts[0].errors.join("\n");
    assert!(errors.contains("src/lib.rs") && errors.contains("nope"), "the errors say where and what: {errors}");
    lp.frame(&mut world, 1.0 / 60.0, true);
    assert_eq!(values(&world, "door.version"), 2.0, "the last good build still runs");

    // A panic is caught: the part stops, the game goes on.
    // (Built while not playing, so it hasn't run yet when it's ready: it panics on its first tick.)
    lp.write("door", &DOOR.replace("let _ = x;", "if x == 0.0 { panic!(\"the door is stuck\"); }")).unwrap();
    assert_eq!(wait(&mut lp, &mut world, "door", false), Status::Ready);
    world.get_mut::<Transform>(door).unwrap().translation = glam::Vec3::ZERO;
    lp.frame(&mut world, 1.0 / 60.0, true);
    assert!(matches!(lp.parts[0].status, Status::Stopped(_)), "{:?}", lp.parts[0].status);
    assert!(lp.said.iter().any(|l| l.contains("the door is stuck")), "the panic is said: {:?}", lp.said);
    lp.frame(&mut world, 1.0 / 60.0, true);

    // Opened again later (the editor started again): the built part loads without building.
    drop(lp);
    let mut lp = LiveParts::new(&project);
    assert_eq!(wait(&mut lp, &mut world, "door", false), Status::Ready);
    let report = lp.report();
    assert_eq!(report["parts"][0]["name"], "door");
    assert_eq!(report["parts"][0]["status"], "ready");
    let _ = std::fs::remove_dir_all(&project);
}
