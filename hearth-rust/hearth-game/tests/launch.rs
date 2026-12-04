use std::path::{Path, PathBuf};

use hearth_game::launch::{default_title, prepare, Options};
use hearth_game::{levels, Fly, Game, Mode, Monitor, Screen, Settings, View};
use hearth_world::Transform;

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hearth-launch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn the_launcher_reads_its_command_line() {
    let o = Options::parse(&args(&["/games/NoclipProtocol/Levels/level0.json", "--fullscreen", "--size", "1920x1080", "--no-sound"])).unwrap();
    assert_eq!(o.title, "NoclipProtocol", "named after the project above Levels");
    assert_eq!((o.fullscreen, o.size, o.sound), (Some(true), Some((1920, 1080)), Some(false)));
    assert_eq!(Options::parse(&args(&["hall.json", "--title", "The hall"])).unwrap().title, "The hall");
    assert_eq!(default_title(Path::new("/tmp/hall.json")), "hall");
    for (bad, says) in [(vec![], "which level"), (vec!["a.json", "b.json"], "only one level"), (vec!["a.json", "--size", "big"], "WIDTHxHEIGHT"), (vec!["a.json", "--size", "100x100"], "too small"), (vec!["a.json", "--turbo"], "isn't something")] {
        let e = Options::parse(&args(&bad)).unwrap_err();
        assert!(e.contains(says), "{bad:?}: {e}");
    }
}

#[test]
fn screen_settings_are_remembered_as_changes_and_never_over_a_broken_file() {
    let dir = folder("screen");
    let path = dir.join("settings.json");
    let start = Settings { capture_mouse: true, ..Settings::default() };
    let (s, problem) = Settings::load(&path, start.clone());
    assert_eq!((s.clone(), problem), (start.clone(), None), "nothing remembered yet: the game's own defaults");
    std::fs::write(&path, r#"{"volume": 0.4}"#).unwrap();
    let chosen = Settings { fullscreen: true, exclusive: true, width: 2560, height: 1440, refresh_mhz: 144_000, ..start.clone() };
    chosen.save(&path, &start).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(file["volume"], 0.4, "the game's other settings are kept");
    assert_eq!(file["screen"]["width"], 2560);
    assert!(file["screen"].get("vsync").is_none() && file["screen"].get("capture_mouse").is_none(), "defaults aren't written: {file}");
    assert_eq!(Settings::load(&path, start.clone()).0, chosen);
    // Back to windowed: that key comes out of the file.
    Settings { fullscreen: false, ..chosen.clone() }.save(&path, &start).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(file["screen"].get("fullscreen").is_none());
    // A broken file: the defaults this time, the reason said, and the file left alone.
    std::fs::write(&path, "{ broken").unwrap();
    let _ = std::fs::remove_file(path.with_extension("json.bak"));
    let (s, problem) = Settings::load(&path, start.clone());
    assert_eq!(s, start);
    assert!(problem.unwrap().contains("left alone"));
    assert!(chosen.save(&path, &start).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");
    // The launcher's overrides win for one run.
    std::fs::remove_file(&path).unwrap();
    let o = Options::parse(&args(&["l.json", "--windowed", "--size", "800x600"])).unwrap();
    let (s, _) = o.settings(&path);
    assert!(!s.fullscreen && (s.width, s.height) == (800, 600) && s.capture_mouse);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_resolution_list_is_biggest_first_each_once() {
    let m = |w, h, r| Mode { width: w, height: h, refresh_mhz: r };
    let screen = Screen {
        monitors: vec![Monitor { name: "TV".into(), width: 3840, height: 2160, scale: 2.0, modes: vec![m(1920, 1080, 60_000), m(3840, 2160, 60_000), m(1920, 1080, 120_000), m(1280, 720, 60_000), m(2560, 1440, 60_000)] }],
        ..Screen::default()
    };
    assert_eq!(screen.resolutions("TV"), vec![(3840, 2160), (2560, 1440), (1920, 1080), (1280, 720)]);
    assert_eq!(screen.refresh_rates("TV", 1920, 1080), vec![120_000, 60_000]);
    assert_eq!(screen.resolutions("not there"), screen.resolutions("TV"), "an unknown screen falls back to the first");
}

#[test]
fn a_level_is_made_playable_with_a_camera() {
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let dir = folder("level");
    let reg = levels::registry();
    let mut maker = Game::new("maker");
    maker.world.spawn_named("Crate", Transform::default());
    levels::save_file(&maker.world, &reg, &dir.join("bare.json")).unwrap();
    let cam = maker.world.spawn_named("Eyes", Transform::default());
    maker.world.insert(cam, View::default());
    levels::save_file(&maker.world, &reg, &dir.join("seen.json")).unwrap();

    let mut g = Game::new("bare");
    let notes = prepare(&mut g, &mut r, &dir.join("bare.json")).unwrap();
    assert!(notes.iter().any(|n| n.contains("flying one was added")), "{notes:?}");
    assert!(g.world.query::<Fly>().next().is_some() && g.update.names().contains(&"fly"));
    let mut g = Game::new("seen");
    assert!(prepare(&mut g, &mut r, &dir.join("seen.json")).unwrap().is_empty());
    assert_eq!(g.world.query::<View>().count(), 1, "its own camera, nothing added");
    let mut g = Game::new("missing");
    assert!(prepare(&mut g, &mut r, &dir.join("nope.json")).unwrap_err().contains("couldn't be opened"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_launcher_hosts_and_joins_co_op() {
    let o = Options::parse(&args(&["l.json", "--host", "0", "--password", "back rooms"])).unwrap();
    assert_eq!((o.host, o.password.as_str()), (Some(0), "back rooms"));
    let j = Options::parse(&args(&["l.json", "--join", "pc:47900", "--password", "back rooms", "--name", "Ally"])).unwrap();
    assert_eq!((j.join.as_deref(), j.name.as_str()), (Some("pc:47900"), "Ally"));
    assert!(Options::parse(&args(&["l.json", "--host", "1", "--join", "x:1", "--password", "abcd"])).unwrap_err().contains("not both"));
    assert!(Options::parse(&args(&["l.json", "--host", "1", "--password", "ab"])).unwrap_err().contains("at least 4"));
    // Hosting shares the level's things (not a model's insides).
    let mut g = Game::new("host");
    let a = g.world.spawn_named("Crate", Transform::default());
    let said = hearth_game::launch::start_coop(&mut g, &o).unwrap().unwrap();
    assert!(said.starts_with("hosting on port"), "{said}");
    assert!(g.world.has::<hearth_game::net::Replicate>(a));
    assert!(g.world.resource::<hearth_game::net::Host>().is_some());
    assert!(hearth_game::launch::start_coop(&mut Game::new("solo"), &Options::parse(&args(&["l.json"])).unwrap()).unwrap().is_none());
}
