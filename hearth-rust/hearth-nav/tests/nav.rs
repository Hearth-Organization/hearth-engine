use glam::Vec3;
use hearth_game::{Game, Walker};
use hearth_nav::{Agent, NavMap, Navigator};
use hearth_physics::{Body, Shape, ShapeKind};
use hearth_world::Transform;

fn solid(g: &mut Game, name: &str, at: Vec3, half: Vec3) {
    let e = g.world.spawn_named(name, Transform::at(at));
    g.world.insert(e, Body::Fixed);
    g.world.insert(e, Shape::new(ShapeKind::Box { half }));
}

/// A room 20 x 20 split by a wall (a doorway at x 6..8), a raised floor (a second storey) over one corner, and a
/// low ledge too high to step up.
fn level() -> Game {
    let mut g = Game::new("nav");
    solid(&mut g, "Floor", Vec3::new(0.0, 0.0, -0.05), Vec3::new(10.0, 10.0, 0.05));
    solid(&mut g, "Wall left", Vec3::new(-2.0, 0.0, 1.5), Vec3::new(8.0, 0.15, 1.5));
    solid(&mut g, "Wall right", Vec3::new(9.0, 0.0, 1.5), Vec3::new(1.0, 0.15, 1.5));
    solid(&mut g, "Upstairs", Vec3::new(-6.0, -6.0, 3.0), Vec3::new(3.0, 3.0, 0.1));
    solid(&mut g, "Ledge", Vec3::new(5.0, -5.0, 0.4), Vec3::new(1.0, 1.0, 0.4));
    g.tick(1.0 / 60.0);
    g
}

#[test]
fn the_map_finds_floors_keeps_from_walls_and_paths_through_doorways() {
    let g = level();
    let map = NavMap::build(&g.physics, Vec3::new(-10.0, -10.0, -1.0), Vec3::new(10.0, 10.0, 6.0), 0.25, Agent::default());
    assert!(map.open_count() > 3000, "{}", map.open_count());
    // Under the second storey there are two floors (the ground and its top).
    assert_eq!(map.floors_at(Vec3::new(-6.0, -6.0, 0.0)), 2);
    assert!(map.walkable(Vec3::new(-6.0, -6.0, 0.0)), "you can walk under it (3 m of room)");
    // Next to the wall is too close for a walker this wide.
    assert!(!map.walkable(Vec3::new(0.0, 0.3, 0.0)));
    assert!(map.walkable(Vec3::new(0.0, 1.5, 0.0)));
    // From one side of the wall to the other: through the doorway (x 6 to 8).
    let p = map.path(Vec3::new(0.0, -5.0, 0.0), Vec3::new(0.0, 5.0, 0.0)).expect("there's a way round");
    let crossing = p.windows(2).find(|s| (s[0].y < 0.0) != (s[1].y < 0.0)).expect("the path crosses the wall's line");
    let t = -crossing[0].y / (crossing[1].y - crossing[0].y);
    let x = crossing[0].x + (crossing[1].x - crossing[0].x) * t;
    assert!(x > 6.2 && x < 7.8, "crosses through the doorway, at x {x} (path {p:?})");
    assert!(p.len() < 8, "straightened, not cell by cell: {} points", p.len());
    // The ledge is 80 cm: too high to step onto; the top of the second storey can't be reached at all.
    assert!(map.path(Vec3::new(0.0, -5.0, 0.0), Vec3::new(5.0, -5.0, 0.8)).is_none_or(|p| p.last().unwrap().z < 0.5));
    assert!(map.path(Vec3::new(0.0, -5.0, 0.0), Vec3::new(-6.0, -6.0, 3.1)).is_none());
}

#[test]
fn a_monster_walks_itself_through_the_doorway() {
    let mut g = level();
    let map = NavMap::build(&g.physics, Vec3::new(-10.0, -10.0, -1.0), Vec3::new(10.0, 10.0, 6.0), 0.25, Agent::default());
    g.world.insert_resource(map);
    g.update.add("navigate", Navigator::system);
    let m = g.world.spawn_named("Smiler", Transform::at(Vec3::new(0.0, -5.0, 0.95)));
    g.world.insert(m, Body::Moved);
    g.world.insert(m, Shape::new(ShapeKind::Capsule { half_height: 0.6, radius: 0.3 }));
    g.world.insert(m, Walker::default());
    let mut nav = Navigator::default();
    nav.speed = 4.0;
    nav.go_to(Vec3::new(0.0, 5.0, 0.0));
    g.world.insert(m, nav);
    for _ in 0..60 * 15 {
        g.tick(1.0 / 60.0);
        if g.world.get::<Navigator>(m).unwrap().arrived() {
            break;
        }
    }
    let at = g.world.get::<Transform>(m).unwrap().translation;
    assert!(g.world.get::<Navigator>(m).unwrap().arrived(), "should have arrived within 15 s; at {at:?}");
    assert!((at.truncate() - glam::Vec2::new(0.0, 5.0)).length() < 0.6, "arrived at {at:?}");
}

#[test]
fn walkers_coming_at_each_other_steer_round_and_both_arrive() {
    let mut g = level();
    let map = NavMap::build(&g.physics, Vec3::new(-10.0, -10.0, -1.0), Vec3::new(10.0, 10.0, 6.0), 0.25, Agent::default());
    g.world.insert_resource(map);
    g.update.add("navigate", Navigator::system);
    let walker = |g: &mut Game, name: &str, from: f32, to: f32| {
        let m = g.world.spawn_named(name, Transform::at(Vec3::new(from, -7.0, 0.95)));
        g.world.insert(m, Body::Moved);
        g.world.insert(m, Shape::new(ShapeKind::Capsule { half_height: 0.6, radius: 0.3 }));
        g.world.insert(m, Walker::default());
        let mut nav = Navigator::default();
        nav.go_to(Vec3::new(to, -7.0, 0.0));
        g.world.insert(m, nav);
        m
    };
    let a = walker(&mut g, "A", -4.0, 4.0);
    let b = walker(&mut g, "B", 4.0, -4.0);
    let mut closest = f32::MAX;
    for _ in 0..60 * 15 {
        g.tick(1.0 / 60.0);
        let (pa, pb) = (g.world.get::<Transform>(a).unwrap().translation, g.world.get::<Transform>(b).unwrap().translation);
        closest = closest.min((pa - pb).truncate().length());
        if g.world.get::<Navigator>(a).unwrap().arrived() && g.world.get::<Navigator>(b).unwrap().arrived() {
            break;
        }
    }
    assert!(closest > 0.45, "they kept apart: {closest} m at the closest");
    for (m, x) in [(a, 4.0), (b, -4.0)] {
        let at = g.world.get::<Transform>(m).unwrap().translation;
        assert!(g.world.get::<Navigator>(m).unwrap().arrived() && (at.x - x).abs() < 0.7, "both get there: {at:?}");
    }
}

#[test]
fn links_take_walkers_up_ladders_and_across_gaps() {
    use hearth_nav::LinkKind;
    let mut g = level();
    let mut map = NavMap::build(&g.physics, Vec3::new(-10.0, -10.0, -1.0), Vec3::new(10.0, 10.0, 6.0), 0.25, Agent::default());
    let top = Vec3::new(5.0, -5.0, 0.8);
    // The ledge is too high to step onto: no way up without a link.
    assert!(map.path(Vec3::new(0.0, -7.0, 0.0), top).is_none_or(|p| p.last().unwrap().z < 0.5));
    assert!(map.add_link(Vec3::new(5.0, -6.8, 0.0), Vec3::new(30.0, 0.0, 0.0), LinkKind::Ladder, true).unwrap_err().contains("isn't on the map"));
    map.add_link(Vec3::new(5.0, -6.8, 0.0), top, LinkKind::Ladder, true).unwrap();
    assert_eq!(map.link_count(), 2, "a ladder goes both ways");
    let hops = map.hops(Vec3::new(0.0, -7.0, 0.0), top).expect("up the ladder");
    assert_eq!(hops.iter().filter(|h| h.by == Some(LinkKind::Ladder)).count(), 1, "{hops:?}");
    assert!((hops.last().unwrap().to.z - 0.8).abs() < 0.1);
    // A drop goes one way only.
    map.add_link(Vec3::new(5.0, -4.6, 0.8), Vec3::new(5.0, -3.3, 0.0), LinkKind::Drop, true).unwrap();
    assert_eq!(map.link_count(), 3);

    // Walked: across the floor, up the ladder, standing on the top.
    g.world.insert_resource(map);
    g.update.add("navigate", Navigator::system);
    let m = g.world.spawn_named("Climber", Transform::at(Vec3::new(0.0, -7.0, 0.95)));
    g.world.insert(m, Body::Moved);
    g.world.insert(m, Shape::new(ShapeKind::Capsule { half_height: 0.6, radius: 0.3 }));
    g.world.insert(m, Walker::default());
    let mut nav = Navigator::default();
    nav.go_to(top);
    g.world.insert(m, nav);
    let mut climbed = false;
    for _ in 0..60 * 15 {
        g.tick(1.0 / 60.0);
        climbed |= g.world.get::<Navigator>(m).unwrap().crossing.is_some_and(|c| c.kind == LinkKind::Ladder);
        if g.world.get::<Navigator>(m).unwrap().arrived() {
            break;
        }
    }
    // A few frames to settle on the top.
    for _ in 0..10 {
        g.tick(1.0 / 60.0);
    }
    let at = g.world.get::<Transform>(m).unwrap().translation;
    assert!(climbed, "it climbed the ladder");
    assert!(g.world.get::<Navigator>(m).unwrap().arrived(), "arrived: at {at:?}");
    assert!((at.truncate() - top.truncate()).length() < 0.6 && at.z - 0.9 > 0.6, "standing on the top: {at:?}");
}

#[test]
fn part_of_the_map_is_rebuilt_when_a_door_shuts_and_opens() {
    let mut g = level();
    let mut map = NavMap::build(&g.physics, Vec3::new(-10.0, -10.0, -1.0), Vec3::new(10.0, 10.0, 6.0), 0.25, Agent::default());
    let (south, north) = (Vec3::new(0.0, -5.0, 0.0), Vec3::new(0.0, 5.0, 0.0));
    assert!(map.path(south, north).is_some(), "through the doorway");
    let open = map.open_count();
    // The door shuts (the doorway is x 6 to 8): no way through.
    let door = g.world.spawn_named("Door", Transform::at(Vec3::new(7.0, 0.0, 1.5)));
    g.world.insert(door, Body::Fixed);
    g.world.insert(door, Shape::new(ShapeKind::Box { half: Vec3::new(1.0, 0.15, 1.5) }));
    for _ in 0..3 {
        g.tick(1.0 / 60.0);
    }
    let hit = g.physics.ray(Vec3::new(7.0, 0.0, 5.0), -Vec3::Z, 10.0, None).map(|(_, d)| d);
    assert!(hit.is_some_and(|d| (d - 2.0).abs() < 0.05), "physics sees the door's top 2 m below: {hit:?}");
    let changed = map.rebuild(&g.physics, Vec3::new(6.0, -0.2, 0.0), Vec3::new(8.0, 0.2, 3.0));
    assert!(changed > 0, "the cells under the door changed");
    assert!(map.path(south, north).is_none(), "shut: no way through");
    assert!(map.open_count() < open);
    // Far from the door nothing changed (the rest of the map is as it was).
    assert!(map.walkable(Vec3::new(-6.0, -6.0, 0.0)) && map.path(south, Vec3::new(-6.0, -6.0, 0.0)).is_some());
    // Opened again: the way is back, and the map is as it was built.
    g.world.despawn(door);
    for _ in 0..3 {
        g.tick(1.0 / 60.0);
    }
    map.rebuild(&g.physics, Vec3::new(6.0, -0.2, 0.0), Vec3::new(8.0, 0.2, 3.0));
    assert!(map.path(south, north).is_some(), "open again");
    assert_eq!(map.open_count(), open, "the same as built from scratch");
}
