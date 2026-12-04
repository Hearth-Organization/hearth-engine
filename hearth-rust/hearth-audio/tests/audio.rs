use glam::Vec3;
use hearth_audio::acoustics::{walls_between, Settings};
use hearth_audio::{Audio, Emitter, Listener};
use hearth_physics::{Body, Physics, Shape, ShapeKind};
use hearth_world::{Transform, World};
use kira::backend::mock::{MockBackend, MockBackendSettings};
use kira::AudioManagerSettings;

fn wall(w: &mut World, x: f32) {
    let e = w.spawn_named("Wall", Transform::at(Vec3::new(x, 0.0, 1.0)));
    w.insert(e, Body::Fixed);
    w.insert(e, Shape::new(ShapeKind::Box { half: Vec3::new(0.1, 10.0, 3.0) }));
}

#[test]
fn walls_are_counted_and_muffle_more_each() {
    let mut w = World::new();
    wall(&mut w, 3.0);
    wall(&mut w, 6.0);
    let mut p = Physics::new();
    p.step(&mut w, 1.0 / 60.0);
    let ear = Vec3::new(0.0, 0.0, 1.0);
    assert_eq!(walls_between(&p, ear, Vec3::new(2.0, 0.0, 1.0), None, None), 0);
    assert_eq!(walls_between(&p, ear, Vec3::new(4.0, 0.0, 1.0), None, None), 1);
    assert_eq!(walls_between(&p, ear, Vec3::new(9.0, 0.0, 1.0), None, None), 2);
    let s = Settings::default();
    let (c0, d0) = s.muffle(0);
    let (c1, d1) = s.muffle(1);
    let (c2, d2) = s.muffle(2);
    assert_eq!((c0, d0), (20_000.0, 0.0));
    assert!(c1 < c0 && c2 < c1 && d2 < d1 && d1 < 0.0);
    assert_eq!(s.muffle(9), s.muffle(4), "it stops getting quieter after a few walls");
}

#[test]
fn halls_echo_more_than_small_rooms_and_outdoors_not_at_all() {
    let s = Settings::default();
    let outdoors = s.room(|_| None);
    assert_eq!(outdoors.feedback, 0.0);
    let small = s.room(|_| Some(2.0));
    let hall = s.room(|_| Some(25.0));
    assert!(hall.feedback > small.feedback && hall.send_db > small.send_db, "{small:?} {hall:?}");
    let half_open = s.room(|d| (d.x > 0.0).then_some(25.0));
    assert!(half_open.feedback < hall.feedback);
}

#[test]
fn emitters_play_follow_their_entities_and_stop() {
    let Ok(mut audio) = Audio::<MockBackend>::new(AudioManagerSettings { backend_settings: MockBackendSettings::default(), ..Default::default() }) else {
        panic!("the test sound device wouldn't start");
    };
    audio.add_frames("hum", 48_000, vec![kira::Frame { left: 0.1, right: 0.1 }; 4800]);
    assert!(audio.has("hum"));
    let mut w = World::new();
    wall(&mut w, 3.0);
    let ear = w.spawn_named("Ear", Transform::at(Vec3::new(0.0, 0.0, 1.0)));
    w.insert(ear, Listener);
    let hum = w.spawn_named("Hum", Transform::at(Vec3::new(5.0, 0.0, 1.0)));
    w.insert(hum, Emitter { sound: "hum".into(), volume: 0.0, looping: true, range: 30.0, ..Emitter::default() });
    let lost = w.spawn_named("Lost", Transform::at(Vec3::ZERO));
    w.insert(lost, Emitter { sound: "nothing".into(), volume: 0.0, looping: false, range: 10.0, ..Emitter::default() });
    let mut p = Physics::new();
    p.step(&mut w, 1.0 / 60.0);
    w.update_transforms();
    let problems = audio.update(&w, Some(&p), 1.0 / 60.0);
    assert!(problems.iter().any(|m| m.contains("no sound called \"nothing\"")), "{problems:?}");
    assert_eq!(audio.playing(), 1);
    audio.update(&w, Some(&p), 1.0 / 60.0);
    assert_eq!(audio.walls(hum), Some(1), "the hum is behind the wall");
    w.get_mut::<Transform>(hum).unwrap().translation.x = 2.0;
    w.update_transforms();
    audio.update(&w, Some(&p), 1.0 / 60.0);
    assert_eq!(audio.walls(hum), Some(0), "moved in front of the wall");
    w.despawn(hum);
    audio.update(&w, Some(&p), 1.0 / 60.0);
    assert_eq!(audio.playing(), 0);
}

#[test]
fn the_microphone_is_heard_or_its_absence_explained() {
    use hearth_audio::microphone::{mixdown, rms, Microphone};
    assert_eq!(mixdown(&[1.0, 0.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
    assert_eq!(rms(&[]), 0.0);
    assert!((rms(&[1.0, -1.0, 1.0, -1.0]) - 1.0).abs() < 1e-6);
    assert!((rms(&[0.5; 100]) - 0.5).abs() < 1e-6);
    // The build machines have no microphone: that's a plain reason, not a crash.
    match Microphone::open() {
        Ok(m) => {
            std::thread::sleep(std::time::Duration::from_millis(200));
            assert!(m.level() >= 0.0 && m.rate > 0);
            let _ = m.take();
        }
        Err(why) => assert!(why.contains("microphone"), "{why}"),
    }
}

#[test]
fn buses_mix_duck_and_music_fades_from_song_to_song() {
    use hearth_audio::{Mixer, Music};
    // The mixer on its own: levels, muting, ducking.
    let mut m = Mixer::default();
    let quiet = |_: &str| false;
    let talking = |b: &str| b == "voice";
    assert_eq!(m.level("music", &quiet), 0.0);
    assert_eq!(m.level("music", &talking), -9.0, "music dips while someone talks");
    assert_eq!(m.level("ambience", &talking), -4.0);
    assert_eq!(m.level("effects", &talking), 0.0, "effects aren't ducked");
    assert_eq!(m.level("voice", &talking), 0.0, "voice doesn't duck itself");
    m.master = -6.0;
    m.bus_mut("music").volume = -3.0;
    assert_eq!(m.level("music", &quiet), -9.0);
    m.bus_mut("music").muted = true;
    assert_eq!(m.level("music", &quiet), hearth_audio::mixer::SILENT);
    assert_eq!(m.level("footsteps", &quiet), -6.0, "a bus it doesn't list plays at the master level");
    assert!((m.fade("music") - 0.3).abs() < 1e-6 && (m.fade("effects") - 0.12).abs() < 1e-6);
    // Saved and read back, and an old level without new parts still reads.
    let back: Mixer = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
    assert_eq!(back, m);
    let old: Emitter = serde_json::from_value(serde_json::json!({ "sound": "hum", "volume": 0.0, "looping": true, "range": 5.0 })).unwrap();
    assert_eq!(old.bus, "effects");

    // Played: sounds go through their buses; a voice ducks the music; songs change.
    let Ok(mut audio) = Audio::<MockBackend>::new(AudioManagerSettings { backend_settings: MockBackendSettings::default(), ..Default::default() }) else {
        panic!("the test sound device wouldn't start");
    };
    audio.add_frames("hum", 48_000, vec![kira::Frame { left: 0.1, right: 0.1 }; 4800]);
    audio.add_frames("song a", 48_000, vec![kira::Frame { left: 0.1, right: 0.1 }; 4800]);
    audio.add_frames("song b", 48_000, vec![kira::Frame { left: 0.1, right: 0.1 }; 4800]);
    let mut w = World::new();
    w.insert_resource(Mixer::default());
    w.insert_resource(Music { song: "song a".into(), ..Music::default() });
    let ear = w.spawn_named("Ear", Transform::at(Vec3::ZERO));
    w.insert(ear, Listener);
    let hum = w.spawn_named("Hum", Transform::at(Vec3::new(2.0, 0.0, 0.0)));
    w.insert(hum, Emitter { sound: "hum".into(), ..Emitter::default() });
    w.update_transforms();
    let problems = audio.update(&w, None, 1.0 / 60.0);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(audio.music(), Some("song a"));
    assert_eq!(audio.bus_level("effects"), Some(0.0));
    assert_eq!(audio.bus_level("music"), Some(0.0));
    let talk = w.spawn_named("Talk", Transform::at(Vec3::new(0.0, 1.0, 0.0)));
    w.insert(talk, Emitter { sound: "hum".into(), bus: "voice".into(), looping: false, ..Emitter::default() });
    w.update_transforms();
    audio.update(&w, None, 1.0 / 60.0);
    assert_eq!(audio.playing(), 2);
    assert_eq!(audio.bus_level("music"), Some(-9.0), "the music dips under the voice");
    w.despawn(talk);
    audio.update(&w, None, 1.0 / 60.0);
    assert_eq!(audio.bus_level("music"), Some(0.0), "and comes back after");
    w.resource_mut::<Mixer>().unwrap().bus_mut("effects").muted = true;
    audio.update(&w, None, 1.0 / 60.0);
    assert_eq!(audio.bus_level("effects"), Some(hearth_audio::mixer::SILENT));
    w.resource_mut::<Music>().unwrap().song = "song b".into();
    audio.update(&w, None, 1.0 / 60.0);
    assert_eq!(audio.music(), Some("song b"));
    w.resource_mut::<Music>().unwrap().song = "no such song".into();
    let problems = audio.update(&w, None, 1.0 / 60.0);
    assert!(problems.iter().any(|p| p.contains("no song called")), "{problems:?}");
    assert_eq!(audio.music(), None);
    assert!(audio.update(&w, None, 1.0 / 60.0).is_empty(), "a missing song is told once, not every frame");
    w.resource_mut::<Music>().unwrap().song.clear();
    assert!(audio.update(&w, None, 1.0 / 60.0).is_empty(), "no song is quiet");
}
