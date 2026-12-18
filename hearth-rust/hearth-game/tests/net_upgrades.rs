//! Networking upgrades: relevance (each player gets what's near them), calls on components (RPCs) both ways with
//! the host's rules, lag-compensated shots, and a dedicated server a player joins.

use glam::Vec3;
use hearth_game::net::{Caller, ControlledBy, Host, Join, NetEvent, NetId, Relevance, Replicate, RpcRule, RpcRules};
use hearth_game::{levels, Input};
use hearth_physics::{Shape, ShapeKind};
use hearth_world::{Entity, Name, Transform, World};

fn frames(host: &mut Host, hw: &World, join: &mut Join, jw: &mut World, n: usize) -> (Vec<NetEvent>, Vec<NetEvent>) {
    let (mut h, mut j) = (Vec::new(), Vec::new());
    for _ in 0..n {
        h.extend(host.update(hw, 0.05));
        j.extend(join.update(jw, 0.05));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    (h, j)
}

fn find(w: &World, name: &str) -> Option<Entity> {
    w.query::<NetId>().map(|(e, _)| e).find(|&e| w.get::<Name>(e).is_some_and(|n| n.0 == name))
}

fn shared(w: &mut World, name: &str, at: Vec3) -> Entity {
    let e = w.spawn_named(name, Transform::at(at));
    w.insert(e, Replicate);
    e
}

fn connect(host: &Host) -> (Join, World) {
    let mut jw = World::new();
    jw.insert_resource(Input::game_defaults());
    let join = Join::connect(&format!("127.0.0.1:{}", host.port()), "Ally", "pw", levels::registry()).unwrap();
    (join, jw)
}

#[test]
fn each_player_gets_only_whats_near_them() {
    let mut hw = World::new();
    let me = shared(&mut hw, "Me", Vec3::ZERO);
    let near = shared(&mut hw, "Near crate", Vec3::new(5.0, 0.0, 0.0));
    let far = shared(&mut hw, "Far crate", Vec3::new(80.0, 0.0, 0.0));
    let secret = shared(&mut hw, "Someone's diary", Vec3::new(1.0, 0.0, 0.0));
    hw.insert(secret, Relevance { radius: 0.0, owner_only: true });
    let beacon = shared(&mut hw, "Beacon", Vec3::new(200.0, 0.0, 0.0));
    hw.insert(beacon, Relevance { radius: 1000.0, owner_only: false });
    let mut host = Host::listen_on("127.0.0.1:0".parse().unwrap(), "pw", levels::registry()).unwrap();
    host.radius = 30.0;
    let (mut join, mut jw) = connect(&host);
    frames(&mut host, &hw, &mut join, &mut jw, 8);
    let player = join.me.expect("let in");
    hw.insert(me, ControlledBy(player));
    frames(&mut host, &hw, &mut join, &mut jw, 12);
    assert!(find(&jw, "Me").is_some());
    assert!(find(&jw, "Near crate").is_some());
    assert!(find(&jw, "Far crate").is_none(), "80 m off: not sent");
    assert!(find(&jw, "Someone's diary").is_none(), "only its owner gets it");
    assert!(find(&jw, "Beacon").is_some(), "its own reach is bigger");
    // The far crate comes near: it arrives; the near one goes far: it leaves.
    hw.get_mut::<Transform>(far).unwrap().translation = Vec3::new(10.0, 0.0, 0.0);
    hw.get_mut::<Transform>(near).unwrap().translation = Vec3::new(0.0, 90.0, 0.0);
    frames(&mut host, &hw, &mut join, &mut jw, 12);
    assert!(find(&jw, "Far crate").is_some());
    assert!(find(&jw, "Near crate").is_none(), "out of reach: it leaves this game");
    // The diary given to this player: now it's theirs to see.
    hw.insert(secret, ControlledBy(player));
    frames(&mut host, &hw, &mut join, &mut jw, 12);
    assert!(find(&jw, "Someone's diary").is_some());
}

#[test]
fn calls_on_components_go_both_ways_by_the_hosts_rules() {
    let mut hw = World::new();
    let lamp = shared(&mut hw, "Tweens", Vec3::ZERO);
    hw.insert(lamp, hearth_game::Tweens::default());
    let mine = shared(&mut hw, "My lamp", Vec3::X);
    hw.insert(mine, hearth_game::Tweens::default());
    hw.insert_resource(RpcRules(vec![
        RpcRule { component: "Tweens".into(), method: "toggle".into(), caller: Caller::Anyone },
        RpcRule { component: "Tweens".into(), method: "*".into(), caller: Caller::Owner },
    ]));
    let mut host = Host::listen_on("127.0.0.1:0".parse().unwrap(), "pw", levels::registry()).unwrap();
    let (mut join, mut jw) = connect(&host);
    frames(&mut host, &hw, &mut join, &mut jw, 10);
    let player = join.me.unwrap();
    hw.insert(mine, ControlledBy(player));
    frames(&mut host, &hw, &mut join, &mut jw, 6);
    let (l, m) = (find(&jw, "Tweens").unwrap(), find(&jw, "My lamp").unwrap());
    join.rpc(l, "Tweens", "toggle", serde_json::json!({ "on": false })).unwrap();
    join.rpc(l, "Tweens", "colour", serde_json::json!("red")).unwrap();
    join.rpc(m, "Tweens", "colour", serde_json::json!("red")).unwrap();
    join.rpc(l, "Door", "open", serde_json::Value::Null).unwrap();
    let (h, _) = frames(&mut host, &hw, &mut join, &mut jw, 6);
    let calls: Vec<(Entity, String)> = h.iter().filter_map(|e| match e { NetEvent::Rpc { from, entity, method, .. } if *from == player => Some((*entity, method.clone())), _ => None }).collect();
    assert_eq!(calls, vec![(lamp, "toggle".to_string()), (mine, "colour".to_string())], "{h:?}");
    let refused: Vec<&String> = h.iter().filter_map(|e| match e { NetEvent::RpcRefused { why, .. } => Some(why), _ => None }).collect();
    assert_eq!(refused, ["Tweens.colour: only the player who controls it may call that", "Door.open: that thing has no Door"]);
    // The host calls everyone who has the lamp.
    host.rpc(None, lamp, "Tweens", "flicker", serde_json::json!(0.5)).unwrap();
    let (_, j) = frames(&mut host, &hw, &mut join, &mut jw, 6);
    assert!(j.iter().any(|e| matches!(e, NetEvent::Rpc { from: 0, entity, method, args, .. } if *entity == l && method == "flicker" && *args == serde_json::json!(0.5))), "{j:?}");
    assert!(host.rpc(Some(99), lamp, "Tweens", "flicker", serde_json::Value::Null).is_err(), "no such player");
}

#[test]
fn a_shot_is_checked_where_the_shooter_saw_its_target() {
    let mut hw = World::new();
    let shooter = shared(&mut hw, "Shooter", Vec3::ZERO);
    hw.insert(shooter, Shape::new(ShapeKind::Capsule { half_height: 0.6, radius: 0.3 }));
    let runner = shared(&mut hw, "Runner", Vec3::new(-5.0, 10.0, 0.0));
    hw.insert(runner, Shape::new(ShapeKind::Capsule { half_height: 0.6, radius: 0.3 }));
    let mut host = Host::listen_on("127.0.0.1:0".parse().unwrap(), "pw", levels::registry()).unwrap();
    let (mut join, mut jw) = connect(&host);
    frames(&mut host, &hw, &mut join, &mut jw, 6);
    hw.insert(shooter, ControlledBy(join.me.unwrap()));
    // The runner crosses at 5 m/s; the joined game sees it a moment late.
    let mut events = Vec::new();
    let mut seen_x = None;
    for k in 0..40 {
        hw.get_mut::<Transform>(runner).unwrap().translation.x = -5.0 + 0.25 * k as f32;
        events.extend(host.update(&hw, 0.05));
        join.update(&mut jw, 0.05);
        std::thread::sleep(std::time::Duration::from_millis(5));
        if k == 30 {
            // Fire straight at where this game shows the runner.
            let r = find(&jw, "Runner").unwrap();
            let at = jw.get::<Transform>(r).unwrap().translation;
            seen_x = Some(at.x);
            join.shoot(Vec3::ZERO, at, 50.0, "rifle");
        }
    }
    let host_x = hw.get::<Transform>(runner).unwrap().translation.x;
    let seen_x = seen_x.unwrap();
    assert!(host_x - seen_x > 0.6, "the shooter saw the runner behind where the host has it now: {seen_x} vs {host_x}");
    let shot = events.iter().find_map(|e| match e { NetEvent::Shot { tag, hit, rewound_ms, .. } if tag == "rifle" => Some((*hit, *rewound_ms)), _ => None }).expect("the host heard the shot");
    assert!(shot.1 > 0.0, "it was rewound: {shot:?}");
    assert_eq!(shot.0.map(|h| h.0), Some(runner), "it hits where the runner was: {shot:?}");
}

#[test]
fn a_dedicated_server_lets_a_player_in_without_a_window() {
    use hearth_game::server::{Server, ServerSettings};
    let dir = std::env::temp_dir().join(format!("hearth-server-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut w = World::new();
    let c = w.spawn_named("Crate", Transform::at(Vec3::new(1.0, 2.0, 0.5)));
    w.insert(c, hearth_physics::Body::Dynamic);
    w.insert(c, Shape::new(ShapeKind::Box { half: Vec3::splat(0.5) }));
    let level = dir.join("yard.hlevel");
    levels::save_file(&w, &levels::registry(), &level).unwrap();
    let args: Vec<String> = ["--level", level.to_str().unwrap(), "--port", "0", "--password", "pw", "--radius", "50"].iter().map(|s| s.to_string()).collect();
    let (settings, stop) = ServerSettings::from_args(&args).unwrap();
    assert_eq!((settings.radius, stop), (50.0, None));
    assert!(ServerSettings::from_args(&["--port".to_string()]).unwrap_err().contains("needs a value"));
    assert!(Server::start(&ServerSettings { password: String::new(), ..settings.clone() }).err().expect("refused").contains("needs a password"));
    let mut server = Server::start(&settings).unwrap();
    let mut jw = World::new();
    jw.insert_resource(Input::game_defaults());
    let mut join = Join::connect(&format!("127.0.0.1:{}", server.port()), "Ally", "pw", levels::registry()).unwrap();
    let mut log = Vec::new();
    for _ in 0..40 {
        log.extend(server.step(1.0 / 60.0));
        join.update(&mut jw, 1.0 / 60.0);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(log.iter().any(|l| l.starts_with("Ally joined")), "{log:?}");
    let crate_here = find(&jw, "Crate").expect("the level came over");
    // The crate fell on the server (its physics runs there).
    let z = jw.get::<Transform>(crate_here).unwrap().translation.z;
    assert!(z < 0.5, "{z}");
    let _ = std::fs::remove_dir_all(&dir);
}
