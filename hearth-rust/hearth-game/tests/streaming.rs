use glam::Vec3;
use hearth_game::streaming::{Pending, StreamedFrom, StreamedLevel, Streaming};
use hearth_game::{levels, Game, View};
use hearth_world::{Name, Transform, World};

fn named(w: &World, n: &str) -> Option<hearth_world::Entity> {
    w.query::<Name>().find(|(_, x)| x.0 == n).map(|(e, _)| e)
}

/// Ticks until `done` or two seconds.
fn until(g: &mut Game, done: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        g.tick(1.0 / 60.0);
        if done(g) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn parts_of_the_world_come_in_near_the_camera_and_go_far_from_it() {
    let dir = std::env::temp_dir().join(format!("hearth-streaming-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut part = World::new();
    part.spawn_named("Chair", Transform::at(Vec3::new(1.0, 0.0, 0.0)));
    levels::save_file(&part, &levels::registry(), &dir.join("room.json")).unwrap();

    let mut g = Game::new("streaming");
    g.world.resource_mut::<Streaming>().unwrap().folder = dir.clone();
    let cam = g.world.spawn_named("Camera", Transform::default());
    g.world.insert(cam, View::default());
    let room = g.world.spawn_named("Room anchor", Transform::at(Vec3::new(100.0, 0.0, 0.0)));
    g.world.insert(room, StreamedLevel { file: "room.json".into(), load_within: 50.0, unload_beyond: 70.0, priority: 0 });
    g.tick(1.0 / 60.0);
    assert!(named(&g.world, "Chair").is_none(), "far away: not read");

    // Walk near: it's read in the background and comes in, placed from its anchor.
    g.world.get_mut::<Transform>(cam).unwrap().translation = Vec3::new(60.0, 0.0, 0.0);
    until(&mut g, |g| named(&g.world, "Chair").is_some());
    let chair = named(&g.world, "Chair").expect("the room came in");
    assert_eq!(g.world.get::<Transform>(chair).unwrap().translation, Vec3::new(101.0, 0.0, 0.0));
    assert_eq!(g.world.get::<StreamedFrom>(chair), Some(&StreamedFrom(room)));
    assert!(g.world.resource::<Pending>().and_then(|p| p.0.clone()).is_some(), "the window is asked to load its models");
    // Between the two distances it stays.
    g.world.get_mut::<Transform>(cam).unwrap().translation = Vec3::new(40.0, 0.0, 0.0);
    g.tick(1.0 / 60.0);
    assert!(named(&g.world, "Chair").is_some());
    // Far: it goes.
    g.world.get_mut::<Transform>(cam).unwrap().translation = Vec3::new(-20.0, 0.0, 0.0);
    g.tick(1.0 / 60.0);
    assert!(named(&g.world, "Chair").is_none() && g.world.resource::<Streaming>().unwrap().entities(room).is_empty());

    // The most important near part is read first; a missing file is a note, not a crash.
    g.world.resource_mut::<Streaming>().unwrap().at_once = 1;
    let low = g.world.spawn_named("Low", Transform::at(Vec3::new(-10.0, 0.0, 0.0)));
    g.world.insert(low, StreamedLevel { file: "room.json".into(), priority: 0, ..StreamedLevel::default() });
    let high = g.world.spawn_named("High", Transform::at(Vec3::new(-30.0, 0.0, 0.0)));
    g.world.insert(high, StreamedLevel { file: "nowhere.json".into(), priority: 5, ..StreamedLevel::default() });
    g.tick(1.0 / 60.0);
    {
        let s = g.world.resource::<Streaming>().unwrap();
        assert!(s.reading(high) && !s.reading(low), "priority first, one at a time");
    }
    until(&mut g, |g| !g.world.resource::<Streaming>().unwrap().entities(low).is_empty());
    let s = g.world.resource::<Streaming>().unwrap();
    assert!(s.notes.iter().any(|n| n.contains("nowhere.json")), "{:?}", s.notes);
    assert_eq!(s.entities(low).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
