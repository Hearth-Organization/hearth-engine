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

/// A short mono 16-bit WAV file.
fn wav(path: &std::path::Path, samples: usize) {
    let data: Vec<u8> = (0..samples).flat_map(|i| (((i as f32 * 0.1).sin() * 8000.0) as i16).to_le_bytes()).collect();
    let mut f = Vec::new();
    f.extend_from_slice(b"RIFF");
    f.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    f.extend_from_slice(b"WAVEfmt ");
    f.extend_from_slice(&16u32.to_le_bytes());
    f.extend_from_slice(&1u16.to_le_bytes());
    f.extend_from_slice(&1u16.to_le_bytes());
    f.extend_from_slice(&22_050u32.to_le_bytes());
    f.extend_from_slice(&44_100u32.to_le_bytes());
    f.extend_from_slice(&2u16.to_le_bytes());
    f.extend_from_slice(&16u16.to_le_bytes());
    f.extend_from_slice(b"data");
    f.extend_from_slice(&(data.len() as u32).to_le_bytes());
    f.extend_from_slice(&data);
    std::fs::write(path, f).unwrap();
}

#[test]
fn events_pick_a_different_sound_each_time_and_banks_load_them() {
    use hearth_audio::events::choose;
    use hearth_audio::{Mixer, SoundEvent};
    let step = SoundEvent { name: "footstep".into(), sounds: vec!["step 1".into(), "step 2".into(), "step 3".into()], volume: [-6.0, -2.0], pitch: [0.9, 1.1], ..SoundEvent::default() };
    let mut roll = 7u64;
    let mut last = None;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..50 {
        let (k, db, pitch) = choose(&step, &mut roll, last).unwrap();
        assert!(Some(k) != last, "never the same one twice in a row");
        assert!((-6.0..=-2.0).contains(&db) && (0.9..=1.1).contains(&pitch), "{db} {pitch}");
        seen.insert(k);
        last = Some(k);
    }
    assert_eq!(seen.len(), 3, "each gets its turn");
    assert!(choose(&SoundEvent::default(), &mut roll, None).is_none());

    let Ok(mut audio) = Audio::<MockBackend>::new(AudioManagerSettings { backend_settings: MockBackendSettings::default(), ..Default::default() }) else {
        panic!("the test sound device wouldn't start");
    };
    // A bank: two sound files (one missing) and two events.
    let dir = std::env::temp_dir().join(format!("hearth-bank-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    wav(&dir.join("creak.wav"), 2205);
    std::fs::write(dir.join("house.bank.json"), r#"{
        "sounds": { "creak": "creak.wav", "slam": "slam.wav" },
        "events": [
            { "name": "door creak", "sounds": ["creak"], "volume": [-3, 0], "bus": "effects" },
            { "name": "door slam", "sounds": ["slam"] }
        ]
    }"#).unwrap();
    let notes = audio.load_bank(&dir.join("house.bank.json")).unwrap();
    assert!(notes.iter().any(|n| n.contains("slam.wav")), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("door slam")), "the event using it is told too: {notes:?}");
    assert!(audio.has("creak") && audio.event("door creak").is_some());
    let mixer = Mixer::default();
    assert_eq!(audio.play_event("door creak", Vec3::new(2.0, 0.0, 1.0), &mixer).unwrap(), "creak");
    assert_eq!(audio.one_shots(), 1);
    assert!(audio.play_event("door slam", Vec3::ZERO, &mixer).err().expect("refused").contains("slam"));
    assert!(audio.play_event("nothing", Vec3::ZERO, &mixer).err().expect("refused").contains("no sound event"));
    // From game code: asked for, then played by the window.
    let mut w = World::new();
    hearth_audio::events::play_later(&mut w, "door creak", Vec3::ZERO);
    hearth_audio::events::play_later(&mut w, "missing", Vec3::ZERO);
    let problems = audio.play_queued(&mut w);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(w.resource::<hearth_audio::events::SoundQueue>().unwrap().0.is_empty());
    std::fs::write(dir.join("broken.bank.json"), "{ nope").unwrap();
    assert!(audio.load_bank(&dir.join("broken.bank.json")).unwrap_err().contains("broken"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sound_that_cant_be_heard_is_told_apart_and_a_projects_banks_are_found() {
    use hearth_audio::audible;
    assert!(audible(0.0, false, -6.0, 5.0, 30.0));
    assert!(!audible(0.0, true, 0.0, 1.0, 30.0), "a muted bus");
    assert!(!audible(-80.0, false, 0.0, 1.0, 30.0), "a bus turned right down");
    assert!(!audible(0.0, false, 0.0, 50.0, 30.0), "out of range");
    let dir = std::env::temp_dir().join(format!("hearth-banks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::create_dir_all(dir.join("Cache")).unwrap();
    std::fs::write(dir.join("sounds/steps.bank.json"), "{}").unwrap();
    std::fs::write(dir.join("Cache/old.bank.json"), "{}").unwrap();
    assert_eq!(hearth_audio::project_banks(&dir), vec![dir.join("sounds/steps.bank.json")]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sound_graphs_play_through_kira_and_are_drawn() {
    use hearth_audio::graph::{render, templates, write_wav, SoundGraph};
    let Ok(mut audio) = Audio::<MockBackend>::new(AudioManagerSettings { backend_settings: MockBackendSettings::default(), ..Default::default() }) else {
        panic!("the test sound device wouldn't start");
    };
    let mixer = hearth_audio::Mixer::default();
    let all = templates();
    let engine = audio.play_graph(&all[0], "", &mixer).expect("the engine hum plays");
    assert!(engine.set("rpm", 4000.0));
    assert_eq!(engine.get("rpm"), Some(4000.0));
    assert!(audio.play_graph(&SoundGraph::default(), "", &mixer).err().expect("refused").contains("nothing is heard"));
    drop(engine);
    // Each template's waveform (top) and how its loudness moves (below), one row each.
    let (w, row) = (1200u32, 150u32);
    let mut img = image::RgbaImage::from_pixel(w, row * all.len() as u32, image::Rgba([20, 18, 24, 255]));
    let dir = std::env::temp_dir().join(format!("hearth-sound-graph-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (k, g) in all.iter().enumerate() {
        let s = render(g, 24_000, 1.5).unwrap();
        write_wav(&dir.join(format!("{k}.wav")), &s, 24_000).unwrap();
        assert!(std::fs::metadata(dir.join(format!("{k}.wav"))).unwrap().len() as usize == 44 + s.len() * 2);
        let top = k as u32 * row;
        let per = (s.len() as f32 / w as f32).max(1.0);
        for x in 0..w {
            let a = (x as f32 * per) as usize;
            let b = (((x + 1) as f32 * per) as usize).min(s.len());
            if a >= b {
                continue;
            }
            let (lo, hi) = s[a..b].iter().fold((0.0f32, 0.0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            let y = |v: f32| ((top + row / 2) as f32 - v * row as f32 * 0.45) as u32;
            for yy in y(hi)..=y(lo) {
                img.put_pixel(x, yy.min(top + row - 1), image::Rgba([232, 116, 59, 255]));
            }
        }
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/sound-graph-templates.png");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    img.save(&out).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
