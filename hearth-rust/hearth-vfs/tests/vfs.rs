//! A pak made from a folder, mounted, read back; loose files win; later paks win; local() copies a .gltf's
//! neighbours out; list() sees both.
use std::path::Path;

#[test]
fn paks_read_like_a_folder() {
    let d = std::env::temp_dir().join(format!("hearth-vfs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let src = d.join("src");
    std::fs::create_dir_all(src.join("models/knight")).unwrap();
    std::fs::write(src.join("models/knight/knight.gltf"), b"{\"asset\":{\"version\":\"2.0\"}}").unwrap();
    std::fs::write(src.join("models/knight/knight.bin"), [1u8, 2, 3]).unwrap();
    std::fs::write(src.join("levels/level0.json").parent().map(|p| { std::fs::create_dir_all(p).unwrap(); src.join("levels/level0.json") }).unwrap(), b"{\"name\":\"Level 0\"}").unwrap();
    std::fs::write(src.join("ui.png"), [0x89u8, b'P', b'N', b'G']).unwrap();
    let game = d.join("game");
    std::fs::create_dir_all(&game).unwrap();
    assert_eq!(hearth_vfs::make_pak(&src, &game.join("game.pak")).unwrap(), 4);

    hearth_vfs::unmount_all();
    assert_eq!(hearth_vfs::mount_game_paks(&game).unwrap().len(), 1);
    // relative and absolute (under the game's folder) paths, any case
    assert_eq!(hearth_vfs::read_to_string(Path::new("levels/level0.json")).unwrap(), "{\"name\":\"Level 0\"}");
    assert_eq!(hearth_vfs::read(&game.join("Models/Knight/knight.BIN")).unwrap(), vec![1, 2, 3]);
    assert!(hearth_vfs::exists(Path::new("ui.png")));
    assert!(!hearth_vfs::exists(Path::new("nope.txt")));
    assert!(hearth_vfs::read(Path::new("../outside")).is_err());

    // a loose file next to the game wins over the pak
    std::fs::create_dir_all(game.join("levels")).unwrap();
    std::fs::write(game.join("levels/level0.json"), b"{\"name\":\"fixed\"}").unwrap();
    assert_eq!(hearth_vfs::read_to_string(&game.join("levels/level0.json")).unwrap(), "{\"name\":\"fixed\"}");
    assert_eq!(hearth_vfs::source(&game.join("levels/level0.json")).as_deref(), Some("disk"));

    // a later pak wins over an earlier one
    let patch = d.join("patch");
    std::fs::create_dir_all(&patch).unwrap();
    std::fs::write(patch.join("ui.png"), [9u8]).unwrap();
    hearth_vfs::make_pak(&patch, &game.join("patch-2.pak")).unwrap();
    hearth_vfs::unmount_all();
    hearth_vfs::mount_game_paks(&game).unwrap();
    assert_eq!(hearth_vfs::read(Path::new("ui.png")).unwrap(), vec![9]);

    // local(): the .gltf and the files beside it, copied out once
    let cache = d.join("cache");
    let p = hearth_vfs::local(Path::new("models/knight/knight.gltf"), Some(&cache)).unwrap();
    assert!(p.is_file());
    assert_eq!(std::fs::read(p.with_file_name("knight.bin")).unwrap(), vec![1, 2, 3]);

    // list(): disk and paks, each once
    let l = hearth_vfs::list(Path::new("levels"), &game);
    assert_eq!(l, vec!["levels/level0.json".to_string()]);
    hearth_vfs::unmount_all();
    let _ = std::fs::remove_dir_all(&d);
}
