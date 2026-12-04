use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

use hearth_game::remote::{running, send_to};
use hearth_game::Game;

#[test]
fn the_editor_finds_running_games_and_watches_their_notes() {
    let dir = std::env::temp_dir().join(format!("hearth-running-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("HEARTH_RUNNING_DIR", &dir);
    let mut g = Game::new("Noclip test");
    let port = g.listen_remote_open(0, "letmein").unwrap();
    assert!(Game::new("x").listen_remote_open(0, "no").unwrap_err().contains("at least 4"));
    let found = running();
    assert!(found.iter().any(|r| r.title == "Noclip test" && r.port == port && r.open), "{found:?}");

    // This computer needs no password; with one it's let in too; a wrong one is turned away.
    let worker = std::thread::spawn(move || {
        let a = send_to("127.0.0.1", port, None, "stats 1").unwrap();
        let b = send_to("127.0.0.1", port, Some("letmein"), "stats").unwrap();
        (a, b)
    });
    for _ in 0..200 {
        g.tick(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(5));
        if worker.is_finished() {
            break;
        }
    }
    let (a, b) = worker.join().unwrap();
    assert_eq!((a.as_str(), b.as_str()), ("stats = 1", "stats = 1"));

    // Watching: the game's notes come down the line as they happen.
    let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut w = s.try_clone().unwrap();
    w.write_all(b"watch\n").unwrap();
    let mut r = BufReader::new(s);
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "watching");
    let mut blank = String::new();
    r.read_line(&mut blank).unwrap();
    g.note(vec!["the door's sound is missing".into()]);
    line.clear();
    r.read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "the door's sound is missing");
    // Gone when the game is.
    drop(g);
    assert!(running().iter().all(|r| r.port != port), "the listing goes with the game");
    let _ = std::fs::remove_dir_all(&dir);
}
