use hearth_game::crash::{game_dir, install, mark_seen, set_about, set_program, unseen, write_report};

fn folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("hearth-crash-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn a_report_is_shown_once_and_kept() {
    let d = folder("shown");
    assert!(unseen(&d).is_none());
    set_about("Graphics: test card");
    let p = write_report(&d, "the door had no hinge", "src/door.rs:12", "main", "  0: door::open").unwrap();
    let (q, text) = unseen(&d).unwrap();
    assert_eq!(p, q);
    assert!(text.contains("the door had no hinge") && text.contains("src/door.rs:12") && text.contains("test card"));
    mark_seen(&q);
    assert!(unseen(&d).is_none());
    assert!(p.exists(), "the report is kept");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_panic_writes_a_report() {
    let d = folder("panic");
    install(&d);
    let r = std::thread::Builder::new().name("worker".into()).spawn(|| panic!("a test crash")).unwrap().join();
    assert!(r.is_err());
    let (_, text) = unseen(&d).expect("a report was written");
    assert!(text.contains("a test crash") && text.contains("worker"), "{text}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn games_keep_their_reports_in_their_own_folder() {
    if std::env::var_os("HEARTH_CRASH_DIR").is_some() {
        return;
    }
    let d = game_dir("Noclip Protocol");
    assert!(d.ends_with("noclip-protocol/crashes"), "{}", d.display());
}

/// A crash outside Rust's checks (here a real memory fault made on purpose, in a copy of this test run on its own):
/// the report is written, and the program still stops the way it would have.
#[cfg(unix)]
#[test]
fn a_crash_outside_rust_writes_a_report_too() {
    if let Some(d) = std::env::var_os("HEARTH_CRASH_CHILD") {
        set_program("Crash test game");
        install(std::path::Path::new(&d));
        set_about("Graphics: pretend card");
        // A real memory fault: writing to a page nothing may touch.
        // SAFETY: on purpose; the test is about what happens next.
        unsafe {
            let page = libc::mmap(std::ptr::null_mut(), 4096, libc::PROT_NONE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0);
            assert_ne!(page, libc::MAP_FAILED);
            std::ptr::write_volatile(page.cast::<u8>(), 1);
        }
        unreachable!("the crash stops the program");
    }
    let d = folder("native");
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_crash_outside_rust_writes_a_report_too", "--test-threads=1", "--nocapture"])
        .env("HEARTH_CRASH_CHILD", &d)
        .output()
        .unwrap();
    assert!(!out.status.success(), "the crash still stopped it");
    let (_, text) = unseen(&d).unwrap_or_else(|| panic!("no report; it said: {}", String::from_utf8_lossy(&out.stderr)));
    assert!(text.contains("Crash test game stopped unexpectedly") && text.contains("SIGSEGV") && text.contains("pretend card"), "{text}");
    std::fs::remove_dir_all(&d).unwrap();
}
