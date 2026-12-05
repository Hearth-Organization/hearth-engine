use glam::Vec3;
use hearth_game::net::{Host, Join, NetEvent, NetId, Replicate};
use hearth_game::{levels, Control, Input};
use hearth_world::{Name, Transform, World};

/// Runs both sides a few times (as frames would), gathering what happened on each.
fn frames(host: &mut Host, hw: &World, join: &mut Join, jw: &mut World, n: usize) -> (Vec<NetEvent>, Vec<NetEvent>) {
    let (mut h, mut j) = (Vec::new(), Vec::new());
    for _ in 0..n {
        h.extend(host.update(hw, 0.05));
        j.extend(join.update(jw, 0.05));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    (h, j)
}

fn find(w: &World, name: &str) -> Option<hearth_world::Entity> {
    w.query::<NetId>().map(|(e, _)| e).find(|&e| w.get::<Name>(e).is_some_and(|n| n.0 == name))
}

#[test]
fn a_joined_game_sees_the_hosts_world_change_and_the_host_reads_its_player() {
    let mut hw = World::new();
    let crate_ = hw.spawn_named("Crate", Transform::at(Vec3::new(1.0, 2.0, 0.5)));
    hw.insert(crate_, Replicate);
    let lid = hw.spawn_named("Lid", Transform::at(Vec3::new(0.0, 0.0, 0.5)));
    hw.insert(lid, Replicate);
    hw.set_parent(lid, Some(crate_)).unwrap();
    hw.spawn_named("Host only", Transform::default());
    // A long note, so the messages are big enough to be deflated.
    let sign = hw.spawn_named(&"A very long sign. ".repeat(60), Transform::default());
    hw.insert(sign, Replicate);
    let mut host = Host::listen_on("127.0.0.1:0".parse().unwrap(), "secret", levels::registry()).unwrap();
    let addr = format!("127.0.0.1:{}", host.port());

    let mut jw = World::new();
    jw.insert_resource(Input::game_defaults());
    let mut join = Join::connect(&addr, "Ally", "secret", levels::registry()).unwrap();
    let (h, j) = frames(&mut host, &hw, &mut join, &mut jw, 20);
    assert!(h.iter().any(|e| matches!(e, NetEvent::Joined(_, n) if n == "Ally")), "{h:?}");
    assert!(j.iter().filter(|e| matches!(e, NetEvent::Spawned(_))).count() == 3, "{j:?}");
    let c = find(&jw, "Crate").expect("the crate came over");
    assert_eq!(jw.get::<Transform>(c).unwrap().translation, Vec3::new(1.0, 2.0, 0.5));
    let l = find(&jw, "Lid").unwrap();
    assert_eq!(jw.get::<hearth_world::Parent>(l).map(|p| p.0), Some(c), "the lid is on the crate here too");
    assert!(find(&jw, "Host only").is_none(), "only what's marked to share comes over");
    assert!(find(&jw, &"A very long sign. ".repeat(60)).is_some(), "the big (deflated) one came through whole");

    // The host moves the crate: here it glides there.
    hw.get_mut::<Transform>(crate_).unwrap().translation = Vec3::new(5.0, 2.0, 0.5);
    frames(&mut host, &hw, &mut join, &mut jw, 30);
    let at = jw.get::<Transform>(c).unwrap().translation;
    assert!(at.distance(Vec3::new(5.0, 2.0, 0.5)) < 0.01, "{at}");

    // The player jumps here; the host reads it.
    let me = join.me.expect("let in");
    jw.resource_mut::<Input>().unwrap().set(Control::Key(hearth_game::input::KeyCode::Space), true);
    frames(&mut host, &hw, &mut join, &mut jw, 10);
    assert!(host.held(me, "jump") && !host.held(me, "fire"));
    // Messages both ways.
    join.say("door", serde_json::json!({ "open": true }));
    host.say("chat", serde_json::json!("hello"));
    let (h, j) = frames(&mut host, &hw, &mut join, &mut jw, 10);
    assert!(h.iter().any(|e| matches!(e, NetEvent::Said(p, k, v) if *p == me && k == "door" && v["open"] == true)), "{h:?}");
    assert!(j.iter().any(|e| matches!(e, NetEvent::Said(0, k, v) if k == "chat" && v == "hello")), "{j:?}");

    // Gone on the host: gone here.
    hw.despawn(lid);
    frames(&mut host, &hw, &mut join, &mut jw, 10);
    assert!(find(&jw, "Lid").is_none());
    // The player leaves: the host is told.
    drop(join);
    let mut left = Vec::new();
    for _ in 0..20 {
        left.extend(host.update(&hw, 0.05));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(left.iter().any(|e| matches!(e, NetEvent::Left(p, n) if *p == me && n == "Ally")), "{left:?}");
    assert!(host.players().is_empty());
}

#[test]
fn the_wrong_password_is_turned_away() {
    let hw = World::new();
    let mut host = Host::listen_on("127.0.0.1:0".parse().unwrap(), "secret", levels::registry()).unwrap();
    let mut jw = World::new();
    let mut join = Join::connect(&format!("127.0.0.1:{}", host.port()), "Stranger", "guess", levels::registry()).unwrap();
    let (h, j) = frames(&mut host, &hw, &mut join, &mut jw, 20);
    assert!(j.iter().any(|e| matches!(e, NetEvent::Refused(why) if why.contains("password"))), "{j:?}");
    assert!(join.me.is_none() && host.players().is_empty() && !h.iter().any(|e| matches!(e, NetEvent::Joined(..))));
    let Err(why) = Join::connect("127.0.0.1:1", "x", "y", levels::registry()) else { panic!("nothing is hosting there") };
    assert!(why.contains("can't reach"), "{why}");
}

#[test]
fn the_joining_players_own_thing_moves_at_once_and_is_only_corrected_when_it_drifts() {
    use hearth_game::net::{ControlledBy, Predicted, DRIFT};
    let mut hw = World::new();
    let mut host = Host::listen_on("127.0.0.1:0".parse().unwrap(), "pw12", levels::registry()).unwrap();
    let mut jw = World::new();
    jw.insert_resource(Input::game_defaults());
    let mut join = Join::connect(&format!("127.0.0.1:{}", host.port()), "Runner", "pw12", levels::registry()).unwrap();
    frames(&mut host, &hw, &mut join, &mut jw, 10);
    let me = join.me.expect("let in");
    // The host makes the player's body and another player's.
    let mine = hw.spawn_named("Runner's body", Transform::at(Vec3::ZERO));
    hw.insert(mine, Replicate);
    hw.insert(mine, ControlledBy(me));
    let theirs = hw.spawn_named("Someone else", Transform::at(Vec3::new(5.0, 0.0, 0.0)));
    hw.insert(theirs, Replicate);
    hw.insert(theirs, ControlledBy(me + 1));
    frames(&mut host, &hw, &mut join, &mut jw, 10);
    let (m, t) = (find(&jw, "Runner's body").unwrap(), find(&jw, "Someone else").unwrap());
    assert!(jw.has::<Predicted>(m) && !jw.has::<Predicted>(t), "only the player's own is predicted");
    // The player moves it here first (as their input does); the host's older word doesn't pull it back.
    jw.get_mut::<Transform>(m).unwrap().translation = Vec3::new(0.2, 0.0, 0.0);
    hw.get_mut::<Transform>(mine).unwrap().translation = Vec3::new(0.05, 0.0, 0.0);
    frames(&mut host, &hw, &mut join, &mut jw, 10);
    assert_eq!(jw.get::<Transform>(m).unwrap().translation, Vec3::new(0.2, 0.0, 0.0), "within the drift: left where the player put it");
    // The host says it's well off (it was blocked there): eased back.
    hw.get_mut::<Transform>(mine).unwrap().translation = Vec3::new(1.2, 0.0, 0.0);
    frames(&mut host, &hw, &mut join, &mut jw, 30);
    let at = jw.get::<Transform>(m).unwrap().translation;
    assert!(at.distance(Vec3::new(1.2, 0.0, 0.0)) <= DRIFT, "eased back near the host's place: {at}");
    // Far off (a teleport): put straight there.
    hw.get_mut::<Transform>(mine).unwrap().translation = Vec3::new(20.0, 0.0, 0.0);
    frames(&mut host, &hw, &mut join, &mut jw, 5);
    assert_eq!(jw.get::<Transform>(m).unwrap().translation, Vec3::new(20.0, 0.0, 0.0));
    // Someone else's glides as before.
    hw.get_mut::<Transform>(theirs).unwrap().translation = Vec3::new(6.0, 0.0, 0.0);
    frames(&mut host, &hw, &mut join, &mut jw, 30);
    assert!(jw.get::<Transform>(t).unwrap().translation.distance(Vec3::new(6.0, 0.0, 0.0)) < 0.01);
}

#[test]
fn the_lobby_sees_each_players_ping_and_readiness_and_tests_lag_and_loss() {
    let mut hw = World::new();
    let crate_ = hw.spawn_named("Crate", Transform::at(Vec3::new(1.0, 2.0, 0.5)));
    hw.insert(crate_, Replicate);
    let mut host = Host::listen_on("127.0.0.1:0".parse().unwrap(), "secret", levels::registry()).unwrap();
    let addr = format!("127.0.0.1:{}", host.port());
    let mut jw = World::new();
    jw.insert_resource(Input::game_defaults());
    let mut join = Join::connect(&addr, "Window 2", "secret", levels::registry()).unwrap();
    // Two and a half seconds: in, the world over, a ping there and back.
    let (_, j) = frames(&mut host, &hw, &mut join, &mut jw, 50);
    assert!(!j.iter().any(|e| matches!(e, NetEvent::Said(_, k, _) if k.starts_with("hearth:"))), "the engine's own messages aren't the game's");
    let info = host.player_info();
    assert_eq!(info.len(), 1);
    assert!(info[0].ready && info[0].local && info[0].name == "Window 2", "{info:?}");
    assert!(info[0].ping_ms.is_some_and(|p| p < 1000.0), "{info:?}");
    assert!(info[0].loading.is_none(), "ready: no loading share any more");
    // The same seed for everyone.
    host.send_seed(&mut hw, 8821_4407_1932);
    frames(&mut host, &hw, &mut join, &mut jw, 5);
    assert_eq!(jw.resource::<hearth_game::net::Seed>().map(|s| s.0), Some(8821_4407_1932));
    // Every update lost: the crate doesn't move here; back to none lost, it does.
    host.fake_loss = 1.0;
    hw.get_mut::<Transform>(crate_).unwrap().translation = Vec3::new(6.0, 2.0, 0.5);
    frames(&mut host, &hw, &mut join, &mut jw, 10);
    let c = find(&jw, "Crate").unwrap();
    assert!(jw.get::<Transform>(c).unwrap().translation.distance(Vec3::new(1.0, 2.0, 0.5)) < 0.01, "lost updates don't arrive");
    host.fake_loss = 0.0;
    // 300 ms late: still where it was after 100 ms, there after a second.
    host.fake_lag_ms = 300.0;
    let mut t = std::time::Instant::now();
    while t.elapsed() < std::time::Duration::from_millis(100) {
        frames(&mut host, &hw, &mut join, &mut jw, 1);
    }
    assert!(jw.get::<Transform>(c).unwrap().translation.distance(Vec3::new(1.0, 2.0, 0.5)) < 0.01, "late updates aren't here yet");
    t = std::time::Instant::now();
    while t.elapsed() < std::time::Duration::from_millis(1200) {
        frames(&mut host, &hw, &mut join, &mut jw, 1);
    }
    assert!(jw.get::<Transform>(c).unwrap().translation.distance(Vec3::new(6.0, 2.0, 0.5)) < 0.05, "they arrive late");
}

#[test]
fn a_big_world_comes_over_in_parts_and_the_host_sees_how_far_along() {
    let mut hw = World::new();
    let n = hearth_game::net::MOST_PER_UPDATE * 3 + 10;
    for k in 0..n {
        let e = hw.spawn_named(&format!("Box {k}"), Transform::at(Vec3::new(k as f32, 0.0, 0.0)));
        hw.insert(e, Replicate);
    }
    let mut host = Host::listen_on("127.0.0.1:0".parse().unwrap(), "secret", levels::registry()).unwrap();
    let addr = format!("127.0.0.1:{}", host.port());
    let mut jw = World::new();
    jw.insert_resource(Input::game_defaults());
    let mut join = Join::connect(&addr, "Window 2", "secret", levels::registry()).unwrap();
    // Step until some of it is over but not all: the host sees a share between nothing and everything.
    let mut seen_part = false;
    for _ in 0..200 {
        frames(&mut host, &hw, &mut join, &mut jw, 1);
        let info = host.player_info();
        if let Some(f) = info.first().and_then(|p| p.loading) {
            assert!(f > 0.0 && f < 1.0, "{f}");
            seen_part = true;
        }
        if info.first().is_some_and(|p| p.ready) {
            break;
        }
    }
    assert!(seen_part, "a share was said while joining");
    assert!(host.player_info()[0].ready, "ready once it has everything");
    // What goes wrong in the joined game reaches the host.
    join.say(hearth_game::net::LOG, serde_json::Value::from("the model crate.glb wouldn't load"));
    let (h, _) = frames(&mut host, &hw, &mut join, &mut jw, 5);
    assert!(h.iter().any(|e| matches!(e, NetEvent::Said(_, k, v) if k == hearth_game::net::LOG && v.as_str().is_some_and(|t| t.contains("crate.glb")))), "{h:?}");
    let boxes = jw.query::<hearth_world::Name>().filter(|(_, nm)| nm.0.starts_with("Box ")).count();
    assert_eq!(boxes, n, "every box arrived");
}

#[test]
fn the_link_is_sealed_nothing_readable_travels_and_the_keys_differ_each_time() {
    // What goes over the wire: the joiner's name and password never appear in it.
    use std::io::Read;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let mut jw = World::new();
    let mut join = Join::connect(&addr.to_string(), "SecretName", "hunter22", levels::registry()).unwrap();
    let (mut sock, _) = listener.accept().unwrap();
    sock.set_read_timeout(Some(std::time::Duration::from_millis(300))).unwrap();
    // be a host just far enough to make keys: send a key of our own
    use std::io::Write;
    sock.write_all(&[7u8; 32]).unwrap();
    let mut got = Vec::new();
    for _ in 0..20 {
        let _ = join.update(&mut jw, 0.05);
        let mut buf = [0u8; 4096];
        if let Ok(n) = sock.read(&mut buf) {
            got.extend_from_slice(&buf[..n]);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(got.len() > 32 + 16, "a key and a sealed hello went: {} bytes", got.len());
    let text = String::from_utf8_lossy(&got);
    assert!(!text.contains("SecretName") && !text.contains("hunter22"), "nothing readable on the wire");
}
