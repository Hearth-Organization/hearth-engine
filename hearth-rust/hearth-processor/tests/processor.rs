use std::path::PathBuf;

use hearth_processor::{dds, Kind, Processor};

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hearth-processor-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("textures")).unwrap();
    dir
}

fn png(path: &std::path::Path, w: u32, h: u32, alpha: bool) {
    let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 90, if alpha && x < w / 2 { 0 } else { 255 }]));
    img.save(path).unwrap();
}

#[test]
fn builds_textures_models_and_copies_then_only_what_changed() {
    let dir = project("build");
    png(&dir.join("textures/wall.png"), 64, 32, false);
    png(&dir.join("textures/leaves.png"), 32, 32, true);
    png(&dir.join("textures/wall_n.png"), 32, 32, false);
    std::fs::write(dir.join("crate.glb"), hearth_assets::sample_gltf()).unwrap();
    std::fs::write(dir.join("main.level"), b"{}").unwrap();
    std::fs::write(dir.join("notes.blend1"), b"not for the game").unwrap();
    std::fs::write(dir.join("broken.glb"), b"not a model").unwrap();
    let mut p = Processor::for_project(&dir);
    let plan = p.scan();
    assert_eq!(plan.build.len(), 6, "{plan:?}");
    assert!(plan.build.iter().any(|(f, k)| f == "textures/wall.png" && *k == Kind::Texture));
    let seen = std::sync::Mutex::new(Vec::new());
    let s = p.run(&plan, 3, &|pr| seen.lock().unwrap().push((pr.done, pr.total)));
    assert_eq!(s.built, 5, "{s:?}");
    assert_eq!(s.failed.len(), 1);
    assert_eq!(s.failed[0].0, "broken.glb");
    let mut seen = seen.into_inner().unwrap();
    seen.sort();
    assert_eq!(seen, (1..=6).map(|n| (n, 6)).collect::<Vec<_>>(), "progress counts every file once");

    // The textures: DDS with every mip down to 4x4, the right compression for each kind.
    let cache = dir.join("Cache/linux");
    let wall = std::fs::read(cache.join("textures/wall.png.dds")).unwrap();
    let d = dds::read(&wall).unwrap();
    let data = d.data;
    assert_eq!((d.width, d.height, &d.fourcc, d.mips), (64, 32, b"DXT1", 4), "64x32, 32x16, 16x8, 8x4");
    assert_eq!(data.len(), (16 * 8 + 8 * 4 + 4 * 2 + 2) * 8);
    assert_eq!(&dds::read(&std::fs::read(cache.join("textures/leaves.png.dds")).unwrap()).unwrap().fourcc, b"DXT5");
    assert_eq!(&dds::read(&std::fs::read(cache.join("textures/wall_n.png.dds")).unwrap()).unwrap().fourcc, b"ATI2");
    // The first mip decodes back close to the picture.
    let back = hearth_texture::decompress(&data[..16 * 8 * 8], 64, 32, hearth_texture::Bc::Bc1).unwrap();
    let orig = image::open(dir.join("textures/wall.png")).unwrap().to_rgba8().into_raw();
    assert!(hearth_texture::psnr(&orig, &back, &[0, 1, 2]) > 30.0);
    // The model is copied with its check; the level is copied; the blend file isn't the game's.
    assert!(cache.join("crate.glb").exists());
    let check: serde_json::Value = serde_json::from_slice(&std::fs::read(cache.join("crate.glb.check.json")).unwrap()).unwrap();
    assert_eq!(check["ok"], true);
    assert!(check["triangles"].as_u64().unwrap() > 0);
    assert_eq!(std::fs::read(cache.join("main.level")).unwrap(), b"{}");
    assert!(!cache.join("notes.blend1").exists());
    assert_eq!(p.product("textures/wall.png"), Some(cache.join("textures/wall.png.dds")));
    assert_eq!(p.product("broken.glb"), None);

    // Opened again: nothing to do, except the broken file once it's fixed.
    let mut p = Processor::for_project(&dir);
    let plan = p.scan();
    assert_eq!(plan.build, vec![], "{plan:?}");
    assert_eq!(p.failures().len(), 1);
    std::fs::write(dir.join("broken.glb"), hearth_assets::sample_gltf()).unwrap();
    // The same bytes saved again (a newer time) aren't built again.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(dir.join("main.level"), b"{}").unwrap();
    let plan = p.scan();
    assert_eq!(plan.build, vec![("broken.glb".to_string(), Kind::Model)]);
    let s = p.run(&plan, 2, &|_| {});
    assert_eq!((s.built, s.failed.len()), (1, 0));
    assert!(p.failures().is_empty());

    // A file taken away takes its built copies with it.
    std::fs::remove_file(dir.join("textures/leaves.png")).unwrap();
    let s = p.update(2, &|_| {}).unwrap();
    assert_eq!(s.removed, 1);
    assert!(!cache.join("textures/leaves.png.dds").exists());
    assert!(p.update(2, &|_| {}).is_none(), "then it's all up to date");
    // A product deleted from the cache is made again.
    std::fs::remove_file(cache.join("textures/wall.png.dds")).unwrap();
    assert_eq!(p.scan().build.len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_broken_record_only_means_building_again() {
    let dir = project("record");
    std::fs::write(dir.join("a.level"), b"{}").unwrap();
    std::fs::create_dir_all(dir.join("Cache/linux")).unwrap();
    std::fs::write(dir.join("Cache/linux/assets.json"), b"{ broken").unwrap();
    let mut p = Processor::for_project(&dir);
    let s = p.update(1, &|_| {}).unwrap();
    assert_eq!(s.built, 1);
    assert!(Processor::for_project(&dir).scan().is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn picture_names_pick_the_texture_kind() {
    assert_eq!(hearth_processor::texture_kind("a/brick_n.png"), (true, false));
    assert_eq!(hearth_processor::texture_kind("brick_rough.jpg"), (false, false));
    assert_eq!(hearth_processor::texture_kind("Brick.PNG"), (false, true));
    assert_eq!(Kind::of("x/y.GLB"), Some(Kind::Model));
    assert_eq!(Kind::of("x/y.blend"), None);
}

#[test]
fn masks_go_to_bc4_packed_maps_to_bc7_and_skies_to_bc6h_cube_maps() {
    let dir = project("presets");
    png(&dir.join("textures/floor_rough.png"), 16, 16, false);
    png(&dir.join("textures/floor_orm.png"), 16, 16, false);
    // A small sky panorama (8-bit: made linear, kept as HDR).
    png(&dir.join("textures/outside_sky.png"), 64, 32, false);
    let mut p = Processor::for_project(&dir);
    let plan = p.scan();
    let s = p.run(&plan, 2, &|_| {});
    assert!(s.failed.is_empty(), "{:?}", s.failed);
    let cache = dir.join("Cache/linux/textures");
    let read = |n: &str| std::fs::read(cache.join(n)).unwrap();
    let rough = read("floor_rough.png.dds");
    assert_eq!(&dds::read(&rough).unwrap().fourcc, b"ATI1");
    let orm = read("floor_orm.png.dds");
    let d = dds::read(&orm).unwrap();
    assert_eq!((&d.fourcc, d.dxgi, d.cube), (b"DX10", Some(98), false), "BC7, linear");
    let back = hearth_texture::decompress(&d.data[..16 * 16], 16, 16, hearth_texture::Bc::Bc7).unwrap();
    let orig = image::open(dir.join("textures/floor_orm.png")).unwrap().to_rgba8().into_raw();
    assert!(hearth_texture::psnr(&orig, &back, &[0, 1, 2]) > 24.0, "it reads back as the picture");
    let sky = read("outside_sky.png.dds");
    let d = dds::read(&sky).unwrap();
    assert_eq!((d.dxgi, d.cube, d.width, d.height, d.mips), (Some(dds::BC6H_UF16), true, 16, 16, 3), "16, 8, 4 for each face");
    assert_eq!(d.data.len(), 6 * (16 + 4 + 1) * 16, "six faces of blocks");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failed_files_are_tried_again_and_say_what_they_hold_up() {
    let dir = project("retry");
    std::fs::write(dir.join("broken.glb"), b"not a model").unwrap();
    std::fs::create_dir_all(dir.join("levels")).unwrap();
    std::fs::write(dir.join("levels/first.json"), r#"{"entities": [{"components": {"Model": {"file": "broken.glb"}}}]}"#).unwrap();
    std::fs::write(dir.join("levels/other.json"), r#"{"entities": [{"components": {"Name": "broken.glb is a word here"}}]}"#).unwrap();
    let mut p = Processor::for_project(&dir);
    p.update(2, &|_| {});
    assert_eq!(p.failures().len(), 1);
    assert!(p.update(2, &|_| {}).is_none(), "unchanged: not tried again by itself");
    assert_eq!(p.retry_failed(), 1);
    let again = p.update(2, &|_| {}).expect("tried again");
    assert_eq!(again.failed.len(), 1);
    assert_eq!(p.db.tries.get("broken.glb"), Some(&2), "how many times in a row it failed");
    std::fs::write(dir.join("broken.glb"), hearth_assets::sample_gltf()).unwrap();
    let started = std::sync::Mutex::new(Vec::new());
    let plan = p.scan();
    p.run_watched(&plan, 1, &|f| started.lock().unwrap().push(f.to_string()), &|_| {});
    assert_eq!(started.into_inner().unwrap(), vec!["broken.glb".to_string()], "each file says when it starts");
    assert!(p.failures().is_empty() && p.db.tries.is_empty(), "built: its tries are gone");
    assert_eq!(hearth_processor::needed_by(&dir, "broken.glb"), vec!["levels/first.json".to_string()], "whole names only");
    assert!(hearth_processor::needed_by(&dir, "nothing.png").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_paused_run_leaves_the_rest_for_next_time() {
    let dir = project("pause");
    for k in 0..6 {
        png(&dir.join(format!("textures/t{k}.png")), 16, 16, false);
    }
    let mut p = Processor::for_project(&dir);
    p.pause.store(true, std::sync::atomic::Ordering::SeqCst);
    let s = p.update(2, &|_| {}).expect("there was work");
    assert_eq!(s.built, 0, "paused before starting: nothing built");
    p.pause.store(false, std::sync::atomic::Ordering::SeqCst);
    let s = p.update(2, &|_| {}).expect("the rest, next time");
    assert_eq!(s.built, 6);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pictures_import_settings_keep_it_smaller_or_sharper() {
    let dir = project("texture-settings");
    png(&dir.join("textures/carpet.png"), 64, 64, false);
    png(&dir.join("textures/plain.png"), 64, 64, false);
    std::fs::write(dir.join("textures/carpet.png.import.json"), r#"{"compress": false, "max_size": 16}"#).unwrap();
    let mut p = Processor::for_project(&dir);
    p.update(2, &|_| {});
    assert!(p.failures().is_empty(), "{:?}", p.failures());
    let carpet = std::fs::read(dir.join("Cache/linux/textures/carpet.png.dds")).unwrap();
    let d = hearth_processor::dds::read(&carpet).unwrap();
    assert_eq!((d.width, d.height), (16, 16), "the largest kept is 16");
    assert!(d.dxgi.is_some_and(|f| f == 98 || f == 99), "not compressed the usual way: BC7");
    let plain = std::fs::read(dir.join("Cache/linux/textures/plain.png.dds")).unwrap();
    let d = hearth_processor::dds::read(&plain).unwrap();
    assert_eq!(d.width, 64, "no settings: as big as it is");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_game_can_ask_whether_assets_are_still_building_and_never_sees_half_an_asset() {
    // Iron Horizon: the game waits while the processor builds, and an asset's files go in together.
    let dir = project("building");
    png(&dir.join("textures/rails.png"), 32, 32, false);
    let cache = dir.join("Cache/linux");
    let mut p = Processor::for_project(&dir);
    let plan = p.scan();
    let seen_building = std::sync::Mutex::new(Vec::new());
    p.run_watched(&plan, 1, &|f| seen_building.lock().unwrap().push((f.to_string(), hearth_save::building::read(&cache))), &|_| {});
    let seen = seen_building.into_inner().unwrap();
    assert_eq!(seen.len(), 1);
    let b = seen[0].1.clone().expect("while it built, it said so");
    assert_eq!((b.total, b.pid), (1, std::process::id()));
    assert_eq!(hearth_save::building::read(&cache), None, "done: nothing building");
    assert!(!cache.join(hearth_save::building::MARKER).exists());
    // A set of files goes in together; when one can't be written the old ones all stay.
    std::fs::write(cache.join("thing.glb"), b"old model").unwrap();
    std::fs::write(cache.join("thing.glb.check.json"), b"old check").unwrap();
    hearth_processor::commit(&cache, &[("thing.glb".into(), b"new model".to_vec()), ("thing.glb.check.json".into(), b"new check".to_vec())]).unwrap();
    assert_eq!(std::fs::read(cache.join("thing.glb")).unwrap(), b"new model");
    assert_eq!(std::fs::read(cache.join("thing.glb.check.json")).unwrap(), b"new check");
    std::fs::create_dir_all(cache.join("blocked.hearth-new")).unwrap(); // a folder where a staged file must go
    let r = hearth_processor::commit(&cache, &[("thing.glb".into(), b"newer".to_vec()), ("blocked".into(), b"x".to_vec())]);
    assert!(r.is_err());
    assert_eq!(std::fs::read(cache.join("thing.glb")).unwrap(), b"new model", "the old model stays when its set can't all go in");
    assert!(!cache.join("thing.glb.hearth-new").exists(), "nothing half-done left lying around");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_projects_own_python_builder_builds_its_files_and_checks_them() {
    // The project's PythonAssetBuilder: builders/<extension>.py, run on each file of that kind.
    if std::process::Command::new("python3").arg("--version").output().is_err() {
        return;
    }
    let dir = project("python-builder");
    std::fs::create_dir_all(dir.join("builders")).unwrap();
    std::fs::write(dir.join("builders/csv.py"), r#"
import sys, os, json
src, out = sys.argv[1], sys.argv[2]
rows = [l.strip().split(",") for l in open(src) if l.strip()]
for r in rows:
    if len(r) != len(rows[0]):
        print("problem: row " + ",".join(r) + " has the wrong number of columns")
        sys.exit(0)
name = os.path.splitext(os.path.basename(src))[0]
json.dump({"rows": rows}, open(os.path.join(out, name + ".table.json"), "w"))
print("note: " + str(len(rows)) + " rows")
"#).unwrap();
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("data/stations.csv"), "name,mile\nSpringfield,0\nShelbyville,12\n").unwrap();
    std::fs::write(dir.join("data/broken.csv"), "name,mile\nOops\n").unwrap();
    let mut p = Processor::for_project(&dir);
    let plan = p.scan();
    assert!(plan.build.iter().any(|(f, k)| f == "data/stations.csv" && *k == hearth_processor::Kind::Python), "{:?}", plan.build);
    let s = p.run(&plan, 1, &|_| {});
    let made = std::fs::read_to_string(dir.join("Cache/linux/data/stations.table.json")).expect("the builder's product is in the cache, next to the file");
    assert!(made.contains("Shelbyville"));
    assert!(s.failed.iter().any(|(f, why)| f == "data/broken.csv" && why.contains("wrong number of columns")), "its checks fail it: {:?}", s.failed);
    // Unchanged: kept. The builder changed: built again.
    assert!(p.scan().build.iter().all(|(f, _)| f != "data/stations.csv"), "nothing changed: kept");
    let b = std::fs::read_to_string(dir.join("builders/csv.py")).unwrap();
    std::fs::write(dir.join("builders/csv.py"), b + "\n# changed\n").unwrap();
    assert!(p.scan().build.iter().any(|(f, _)| f == "data/stations.csv"), "its builder changed: built again");
    let _ = std::fs::remove_dir_all(&dir);
}
