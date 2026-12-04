//! A patch holds only what changed since the shipped pak, and takes away what's gone (its own test binary: the
//! mounted paks are shared by the whole process).
use std::path::Path;

#[test]
fn patches_hold_only_what_changed_and_take_away_what_went() {
    let d = std::env::temp_dir().join(format!("hearth-vfs-patch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let src = d.join("src");
    std::fs::create_dir_all(src.join("levels")).unwrap();
    std::fs::write(src.join("levels/level0.json"), b"{\"name\":\"Level 0\"}").unwrap();
    std::fs::write(src.join("levels/level1.json"), b"{\"name\":\"Level 1\"}").unwrap();
    std::fs::write(src.join("old-intro.txt"), b"hello").unwrap();
    std::fs::write(src.join("ui.png"), [0x89u8, b'P', b'N', b'G']).unwrap();
    let game = d.join("game");
    std::fs::create_dir_all(&game).unwrap();
    hearth_vfs::make_pak(&src, &game.join("game.pak")).unwrap();
    // Nothing changed: no patch.
    let none = hearth_vfs::make_patch(&[&game.join("game.pak")], &src, &d.join("empty.pak")).unwrap();
    assert_eq!(none, hearth_vfs::Patch::default());
    assert!(!d.join("empty.pak").exists());

    // Level 1 fixed, a new level, the old intro gone.
    std::fs::write(src.join("levels/level1.json"), b"{\"name\":\"Level 1, fixed\"}").unwrap();
    std::fs::write(src.join("levels/level2.json"), b"{\"name\":\"Level 2\"}").unwrap();
    std::fs::remove_file(src.join("old-intro.txt")).unwrap();
    let patch = hearth_vfs::make_patch(&[&game.join("game.pak")], &src, &game.join("patch-1.pak")).unwrap();
    assert_eq!(patch.changed, vec!["levels/level1.json"]);
    assert_eq!(patch.added, vec!["levels/level2.json"]);
    assert_eq!(patch.removed, vec!["old-intro.txt"]);
    let size = |p: &Path| std::fs::metadata(p).unwrap().len();
    assert!(size(&game.join("patch-1.pak")) < size(&game.join("game.pak")), "only what changed");

    hearth_vfs::unmount_all();
    assert_eq!(hearth_vfs::mount_game_paks(&game).unwrap().len(), 2);
    let read = |p: &str| hearth_vfs::read_to_string(Path::new(p)).unwrap();
    assert_eq!(read("levels/level0.json"), "{\"name\":\"Level 0\"}", "unchanged, from the shipped pak");
    assert_eq!(read("levels/level1.json"), "{\"name\":\"Level 1, fixed\"}", "the patch wins");
    assert_eq!(read("levels/level2.json"), "{\"name\":\"Level 2\"}");
    assert!(!hearth_vfs::exists(Path::new("old-intro.txt")), "taken away by the patch");
    assert!(!hearth_vfs::exists(Path::new(hearth_vfs::REMOVED_LIST)), "the list itself isn't a game file");
    let levels = hearth_vfs::list(Path::new("levels"), &game);
    assert_eq!(levels, vec!["levels/level0.json", "levels/level1.json", "levels/level2.json"]);

    // A second patch on top of both: the intro comes back, level 2 goes.
    std::fs::write(src.join("old-intro.txt"), b"hello again").unwrap();
    std::fs::remove_file(src.join("levels/level2.json")).unwrap();
    let second = hearth_vfs::make_patch(&[&game.join("game.pak"), &game.join("patch-1.pak")], &src, &game.join("patch-2.pak")).unwrap();
    assert_eq!((second.changed.len(), second.added.len(), second.removed.len()), (0, 1, 1), "{second:?}");
    hearth_vfs::unmount_all();
    hearth_vfs::mount_game_paks(&game).unwrap();
    assert_eq!(read("old-intro.txt"), "hello again");
    assert!(!hearth_vfs::exists(Path::new("levels/level2.json")));
    assert_eq!(hearth_vfs::list(Path::new("levels"), &game), vec!["levels/level0.json", "levels/level1.json"], "a taken-away file isn't listed");
    assert_eq!(read("levels/level1.json"), "{\"name\":\"Level 1, fixed\"}");
    hearth_vfs::unmount_all();
    let _ = std::fs::remove_dir_all(&d);
}
