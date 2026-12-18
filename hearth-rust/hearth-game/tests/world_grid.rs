use std::collections::HashMap;
use std::path::PathBuf;

use glam::{DVec3, Mat4, Quat, Vec3};
use hearth_game::world_grid::{self, AlwaysLoaded, DataLayer, GridSettings, GridState, LayerSettings, WorldGrid};
use hearth_game::{extract, levels, BasicShape, Environment, Game, Primitive, View};
use hearth_render::{Renderer, Scene};
use hearth_world::{Entity, Name, Parent, Transform, World};

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hearth-grid-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn thing(w: &mut World, name: &str, at: Vec3, shape: BasicShape, color: [f32; 4], layer: Option<&str>) -> Entity {
    let e = w.spawn_named(name, Transform::at(at));
    w.insert(e, Primitive { color, ..Primitive::new(shape) });
    if let Some(l) = layer {
        w.insert(e, DataLayer(l.into()));
    }
    e
}

fn named(w: &World, n: &str) -> Option<Entity> {
    w.query::<Name>().find(|(_, x)| x.0 == n).map(|(e, _)| e)
}

/// Where each top-level named thing is in the whole world.
fn places(w: &World) -> HashMap<String, DVec3> {
    w.query::<Name>().filter(|(e, _)| !w.has::<Parent>(*e)).map(|(e, n)| (n.0.clone(), w.global(w.get::<Transform>(e).unwrap().translation))).collect()
}

const GREY: [f32; 4] = [0.6, 0.6, 0.6, 1.0];

#[test]
fn a_big_level_is_cut_into_cells_sized_by_how_busy_it_is_and_comes_back_whole() {
    let d = folder("split");
    let mut w = World::new();
    // A town of 300 houses in 200 m, 64 barns across 8 km of country, and 200 poles along the line in their own
    // data layer.
    for i in 0..300 {
        thing(&mut w, &format!("House {i}"), Vec3::new((i % 20) as f32 * 10.0, (i / 20) as f32 * 13.0, 0.0), BasicShape::Cube, GREY, None);
    }
    for i in 0..64 {
        thing(&mut w, &format!("Barn {i}"), Vec3::new(1000.0 + (i % 8) as f32 * 1000.0, (i / 8) as f32 * 1000.0, 2.0), BasicShape::Cube, GREY, None);
    }
    for i in 0..200 {
        thing(&mut w, &format!("Pole {i}"), Vec3::new(i as f32 * 25.0, -50.0, 0.0), BasicShape::Cylinder, GREY, Some("rail-side"));
    }
    let roof = w.spawn_named("Roof", Transform::at(Vec3::Z));
    let house = named(&w, "House 0").unwrap();
    w.set_parent(roof, Some(house)).unwrap();
    let dome = w.spawn_named("Sky dome", Transform::at(Vec3::new(5000.0, 5000.0, 0.0)));
    w.insert(dome, AlwaysLoaded);
    let cam = w.spawn_named("Camera", Transform::default());
    w.insert(cam, View::default());
    let before = places(&w);
    let reg = levels::registry();

    // A folder outside the project is refused before anything happens.
    assert!(world_grid::split(&mut w, &reg, &d, "../elsewhere", &GridSettings::default()).is_err());
    let settings = GridSettings { per_cell: 16, ..GridSettings::default() };
    let report = world_grid::split(&mut w, &reg, &d, "grid", &settings).unwrap();
    assert_eq!(report.moved, 564, "every house, barn and pole (the roof goes with its house): {report:?}");
    assert_eq!(report.kept, 2, "the camera and the dome stay in the level");
    // Each layer sized by itself: the town decides the main layer's cells (not the empty country), the poles get
    // bigger ones.
    let index = world_grid::read_index(&d, "grid").unwrap();
    let size_of = |name: &str| index.layers.iter().find(|l| l.name == name).unwrap().cell_size;
    assert_eq!(size_of("main"), 64.0, "{report:?}");
    assert_eq!(size_of("rail-side"), 512.0, "{report:?}");
    for l in &index.layers {
        let things: usize = l.cells.iter().map(|c| c.things).sum();
        assert!(l.cells.iter().all(|c| d.join("grid").join(&c.file).exists()));
        assert_eq!(things, if l.name == "main" { 364 } else { 200 });
    }
    // The town's crowding at the chosen size reaches the target, and half the size wouldn't.
    let town: Vec<DVec3> = before.iter().filter(|(n, _)| n.starts_with("House") || n.starts_with("Barn")).map(|(_, p)| *p).collect();
    assert!(world_grid::crowding(&town, 64.0) >= 16.0 && world_grid::crowding(&town, 32.0) < 16.0);
    // The level now holds the camera, the dome and the grid.
    assert!(named(&w, "House 5").is_none() && named(&w, "Roof").is_none());
    assert!(named(&w, "Camera").is_some() && named(&w, "Sky dome").is_some());
    assert_eq!(w.query::<WorldGrid>().count(), 1);
    // A second split is refused (gather first).
    assert!(world_grid::split(&mut w, &reg, &d, "grid", &settings).is_err());
    // Far proxies were made for the cells.
    assert!(report.proxies > 0 && index.layers.iter().flat_map(|l| &l.cells).any(|c| c.proxy.is_some()));

    // Gather: everything back where it was, the roof on its house, the poles still in their layer, the grid gone.
    let back = world_grid::gather(&mut w, &reg, &d).unwrap();
    assert_eq!(back, 564);
    let after = places(&w);
    for (n, p) in &before {
        let q = after.get(n).unwrap_or_else(|| panic!("{n} came back"));
        assert!((*p - *q).length() < 1e-3, "{n}: {p:?} → {q:?}");
    }
    let roof = named(&w, "Roof").unwrap();
    assert_eq!(w.get::<Parent>(roof).map(|p| p.0), named(&w, "House 0"));
    assert_eq!(w.get::<DataLayer>(named(&w, "Pole 7").unwrap()), Some(&DataLayer("rail-side".into())));
    assert!(w.get::<DataLayer>(named(&w, "House 7").unwrap()).is_none());
    assert_eq!(w.query::<WorldGrid>().count(), 0);
    assert!(!d.join("grid").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_far_proxy_is_one_simple_model_a_part_per_colour_without_the_small_things() {
    let d = folder("proxy");
    let mut w = World::new();
    let red = [0.8, 0.1, 0.1, 1.0];
    let blue = [0.1, 0.2, 0.8, 1.0];
    for i in 0..20 {
        let e = thing(&mut w, &format!("Ball {i}"), Vec3::new(4.0 + (i % 5) as f32 * 12.0, 4.0 + (i / 5) as f32 * 12.0, 1.0), BasicShape::Sphere, red, None);
        w.get_mut::<Transform>(e).unwrap().scale = Vec3::splat(4.0);
        thing(&mut w, &format!("Box {i}"), Vec3::new(8.0 + (i % 5) as f32 * 12.0, 8.0 + (i / 5) as f32 * 12.0, 1.0), BasicShape::Cube, blue, None);
    }
    for i in 0..5 {
        let e = thing(&mut w, &format!("Pebble {i}"), Vec3::new(30.0 + i as f32, 30.0, 0.0), BasicShape::Cube, [0.1, 0.8, 0.1, 1.0], None);
        w.get_mut::<Transform>(e).unwrap().scale = Vec3::splat(0.05);
    }
    let reg = levels::registry();
    let settings = GridSettings { per_cell: 1000, smallest_cell: 64.0, largest_cell: 64.0, proxy_triangles: 2000, ..GridSettings::default() };
    world_grid::split(&mut w, &reg, &d, "grid", &settings).unwrap();
    let index = world_grid::read_index(&d, "grid").unwrap();
    assert_eq!(index.layers[0].cells.len(), 1, "one 64 m cell");
    let cell = &index.layers[0].cells[0];
    let ball = hearth_game::models::basic_mesh(BasicShape::Sphere).indices.len() / 3;
    assert_eq!(cell.triangles, 20 * ball + 20 * 12 + 5 * 12);
    assert!(cell.proxy_triangles < cell.triangles / 4 && cell.proxy_triangles <= 2600, "{} → {}", cell.triangles, cell.proxy_triangles);
    let file = hearth_assets::load(&d.join("grid").join(cell.proxy.as_ref().unwrap())).unwrap();
    // Red and blue, no green: the pebbles are too small to see from far away.
    assert_eq!(file.materials.len(), 2, "{:?}", file.materials.iter().map(|m| m.color).collect::<Vec<_>>());
    assert!(file.materials.iter().any(|m| m.color[0] > 0.7 && m.color[2] < 0.2));
    assert!(file.materials.iter().any(|m| m.color[2] > 0.7 && m.color[0] < 0.2));
    // Upright as Hearth places glb models, it covers where the things were (from the cell's middle).
    let up = Mat4::from_quat(hearth_assets::ModelFile::UP_FIX) * Mat4::from_quat(file.nodes[0].rotation);
    let (lo, hi) = file.meshes[0].parts.iter().flat_map(|(m, _)| &m.vertices).map(|v| up.transform_point3(Vec3::from(v.pos))).fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let centre = index.layers[0].centre(cell).as_vec3();
    let (want_lo, want_hi) = (Vec3::new(2.0, 2.0, -1.0) - centre, Vec3::new(56.5, 44.5, 3.0) - centre);
    assert!((lo - want_lo).abs().max_element() < 1.5 && (hi - want_hi).abs().max_element() < 1.5, "{lo:?} {hi:?} want {want_lo:?} {want_hi:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Ticks until `done` or about four seconds.
fn until(g: &mut Game, done: impl Fn(&Game) -> bool) -> bool {
    for _ in 0..400 {
        g.tick(1.0 / 60.0);
        if done(g) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

fn grid(g: &Game) -> &GridState {
    g.world.resource::<GridState>().expect("the grid's state")
}

#[test]
fn the_grid_streams_cells_near_the_camera_far_proxies_beyond_and_layers_switch() {
    let d = folder("stream");
    let mut g = Game::new("grid");
    // A huge world: everything a thousand kilometres out, the origin moved there.
    g.world.insert_resource(hearth_world::Origin(DVec3::new(1.0e6, 2.0e6, 0.0)));
    // 9 x 9 hamlets of four huts, 500 m apart, and snowmen in a winter layer in the middle one.
    for hx in -4..=4 {
        for hy in -4..=4 {
            for k in 0..4 {
                let at = Vec3::new(hx as f32 * 500.0 + 10.0 + (k % 2) as f32 * 6.0, hy as f32 * 500.0 + 10.0 + (k / 2) as f32 * 6.0, 0.0);
                let e = thing(&mut g.world, &format!("Hut {hx} {hy} {k}"), at, BasicShape::Cube, GREY, None);
                g.world.get_mut::<Transform>(e).unwrap().scale = Vec3::splat(5.0);
            }
        }
    }
    for k in 0..3 {
        thing(&mut g.world, &format!("Snowman {k}"), Vec3::new(30.0 + k as f32 * 3.0, 30.0, 1.0), BasicShape::Sphere, [1.0; 4], Some("winter"));
    }
    let reg = levels::registry();
    let main = LayerSettings { name: "main".into(), load_within: 600.0, ..LayerSettings::default() };
    let winter = LayerSettings { name: "winter".into(), load_within: 300.0, priority: 1, ..LayerSettings::default() };
    let settings = GridSettings { per_cell: 4, smallest_cell: 64.0, largest_cell: 512.0, layers: vec![main, winter], proxies_within: 3000.0, ..GridSettings::default() };
    world_grid::split(&mut g.world, &reg, &d, "grid", &settings).unwrap();
    assert!(named(&g.world, "Hut 0 0 0").is_none());
    g.world.resource_mut::<hearth_game::streaming::Streaming>().unwrap().folder = d.clone();
    let cam = g.world.spawn_named("Camera", Transform::default());
    g.world.insert(cam, View::default());

    // Near: the middle hamlets come in where they were, exact a thousand kilometres out; far ones don't.
    assert!(until(&mut g, |g| named(&g.world, "Hut 0 0 0").is_some() && named(&g.world, "Hut 1 0 0").is_some() && named(&g.world, "Snowman 0").is_some()), "{:?}", grid(&g).notes);
    let hut = named(&g.world, "Hut 1 0 0").unwrap();
    g.world.update_transforms();
    let at = g.world.get::<hearth_world::GlobalTransform>(hut).unwrap().0.w_axis.truncate();
    assert!((at - Vec3::new(510.0, 10.0, 0.0)).length() < 1e-3, "{at:?}");
    assert!(named(&g.world, "Hut 3 0 0").is_none(), "1500 m away: not loaded");
    // Beyond them, far proxies (within 3 km), never where a cell is in.
    assert!(until(&mut g, |g| grid(g).proxies_shown() > 20));
    let main_size = grid(&g).index().unwrap().layers.iter().find(|l| l.name == "main").unwrap().cell_size as f32;
    let cell_of = |x: f32, y: f32| (((1.0e6 + x as f64) / main_size as f64).floor() as i64, ((2.0e6 + y as f64) / main_size as f64).floor() as i64);
    let (fx, fy) = cell_of(1510.0, 10.0);
    assert!(grid(&g).proxy("main", fx, fy).is_some(), "the hamlet 1.5 km off shows as its far proxy");
    let (cx, cy) = cell_of(10.0, 10.0);
    assert!(grid(&g).proxy("main", cx, cy).is_none(), "the loaded middle cell has no proxy");
    // Nothing the grid made is saved with the level.
    let saved = serde_json::to_string(&levels::save(&g.world, &reg)).unwrap();
    assert!(!saved.contains("Hut ") && !saved.contains("Cell main") && !saved.contains("Far main"), "streamed things aren't saved");
    assert!(saved.contains("WorldGrid"));

    // The winter layer off: its snowmen go; on again: they're back.
    world_grid::set_layer(&mut g.world, "winter", false);
    assert!(until(&mut g, |g| named(&g.world, "Snowman 0").is_none()));
    assert!(named(&g.world, "Hut 0 0 0").is_some(), "other layers stay");
    world_grid::set_layer(&mut g.world, "winter", true);
    assert!(until(&mut g, |g| named(&g.world, "Snowman 0").is_some()));

    // The laptop's quality: half the distance, fewer cells.
    let full = grid(&g).anchored();
    let ge = g.world.query::<WorldGrid>().next().unwrap().0;
    g.world.get_mut::<WorldGrid>(ge).unwrap().range = 0.5;
    assert!(until(&mut g, |g| grid(g).anchored() < full && named(&g.world, "Hut 1 1 0").is_none()));
    assert!(named(&g.world, "Hut 0 0 0").is_some());
    g.world.get_mut::<WorldGrid>(ge).unwrap().range = 1.0;

    // Off across the country: the middle goes (its proxy comes back), the far corner comes in.
    g.world.get_mut::<Transform>(cam).unwrap().translation = Vec3::new(2000.0, 2000.0, 0.0);
    assert!(until(&mut g, |g| named(&g.world, "Hut 4 4 0").is_some() && named(&g.world, "Hut 0 0 0").is_none() && grid(g).proxy("main", cx, cy).is_some()));
    let _ = std::fs::remove_dir_all(&d);
}

fn gpu() -> Option<Renderer> {
    match Renderer::headless(320, 200) {
        Ok(r) => Some(r),
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            None
        }
    }
}

#[test]
fn models_go_on_the_graphics_card_off_the_window_thread_and_draw_the_same() {
    let Some(mut r) = gpu() else { return };
    let d = folder("upload");
    let path = d.join("crate.glb");
    std::fs::write(&path, hearth_assets::sample_gltf()).unwrap();
    let file = hearth_assets::load(&path).unwrap();
    // Made on another thread with the renderer's uploader, filed here.
    let up = r.uploader();
    let f2 = file.clone();
    let prepared = std::thread::spawn(move || hearth_game::models::prepare(&up, f2)).join().unwrap();
    assert!(prepared.triangles() > 0);
    let (streamed, _) = hearth_game::models::finish(&mut r, prepared);
    let (direct, _) = hearth_game::models::upload(&mut r, file);
    let draw = |r: &mut Renderer, model: &hearth_game::models::Uploaded| {
        let mut g = Game::new("upload");
        let root = g.world.spawn_named("Crate", Transform::default());
        hearth_game::models::instantiate(&mut g.world, model, root).unwrap();
        let cam = g.world.spawn_named("Camera", Transform::at(Vec3::new(1.0, -4.0, 2.0)));
        g.world.insert(cam, View { fov: 50.0, ..View::default() });
        if let Some(env) = g.world.resource_mut::<Environment>() {
            env.sky = None;
            env.ambient = [0.4, 0.4, 0.4];
        }
        g.world.update_transforms();
        let mut scene = Scene::default();
        extract(&g.world, &mut scene);
        r.render(&scene).unwrap()
    };
    let a = draw(&mut r, &streamed);
    let b = draw(&mut r, &direct);
    let differ = a.iter().zip(&b).filter(|(x, y)| x.abs_diff(**y) > 2).count();
    assert!(differ < a.len() / 200, "the streamed model draws like the directly uploaded one ({differ} values differ)");
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/streamed-upload.png");
    hearth_render::save_png(&out, &a, 320, 200).unwrap();

    // Through the model cache: preloaded in the background, then placed without waiting.
    let mut cache = hearth_game::ModelCache::default();
    cache.keep_uploader(&r);
    assert!(cache.streams_to_the_card());
    cache.preload(&path);
    let mut ready = false;
    for _ in 0..400 {
        if cache.ready(&path) {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ready);
    let t = std::time::Instant::now();
    let (_, notes) = cache.get(&mut r, &path).unwrap();
    let took = t.elapsed();
    assert!(!notes.iter().any(|n| n.contains("wouldn't load")), "{notes:?}");
    assert!(took.as_millis() < 250, "filing a prepared model is quick ({took:?})");
    let _ = std::fs::remove_dir_all(&d);
}

/// Which 8 x 8 blocks of a 320 x 200 picture show something (not the black background).
fn covered(img: &[u8]) -> Vec<bool> {
    let mut blocks = vec![false; 40 * 25];
    for (i, p) in img.as_chunks::<4>().0.iter().enumerate() {
        if p[0] as u32 + p[1] as u32 + p[2] as u32 > 30 {
            blocks[(i / 320 / 8) * 40 + (i % 320) / 8] = true;
        }
    }
    blocks
}

#[test]
fn far_proxies_look_like_the_town_with_far_fewer_triangles_and_draws() {
    let Some(mut r) = gpu() else { return };
    let (w, h) = (320u32, 200u32);
    let d = folder("hlod-picture");
    let mut g = Game::new("hlod");
    // Six towns of coloured balls and boxes across two kilometres.
    let colours = [[0.8, 0.2, 0.1, 1.0], [0.1, 0.6, 0.2, 1.0], [0.2, 0.3, 0.9, 1.0], [0.9, 0.8, 0.2, 1.0], [0.7, 0.7, 0.7, 1.0], [0.6, 0.2, 0.7, 1.0]];
    for (t, colour) in colours.iter().enumerate() {
        let (tx, ty) = ((t % 3) as f32 * 700.0, (t / 3) as f32 * 900.0 + 300.0);
        for i in 0..36 {
            let at = Vec3::new(tx + (i % 6) as f32 * 40.0, ty + (i / 6) as f32 * 40.0, 15.0);
            let e = thing(&mut g.world, &format!("Town {t} {i}"), at, if i % 2 == 0 { BasicShape::Sphere } else { BasicShape::Cube }, *colour, None);
            g.world.get_mut::<Transform>(e).unwrap().scale = Vec3::splat(30.0);
        }
    }
    let cam = g.world.spawn_named("Camera", Transform { translation: Vec3::new(700.0, -1400.0, 900.0), rotation: Quat::from_rotation_x(-0.42), ..Transform::default() });
    g.world.insert(cam, View { fov: 55.0, near: 1.0, far: 6000.0 });
    let sun = g.world.spawn_named("Sun", Transform { rotation: Quat::from_rotation_x(0.6) * Quat::from_rotation_z(0.4), ..Transform::default() });
    g.world.insert(sun, hearth_game::SunLight::default());
    if let Some(env) = g.world.resource_mut::<Environment>() {
        env.sky = None;
        env.ambient = [0.35, 0.35, 0.35];
    }
    let shot = |g: &mut Game, r: &mut Renderer| {
        hearth_game::resolve(&mut g.world, r, &d);
        g.world.update_transforms();
        let mut scene = Scene::default();
        extract(&g.world, &mut scene);
        let img = r.render(&scene).unwrap();
        (img, r.last_triangles, r.last_draws)
    };
    // Before: every ball and box drawn.
    let (full, full_tris, full_draws) = shot(&mut g, &mut r);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    hearth_render::save_png(&dir.join("world-grid-before-everything.png"), &full, w, h).unwrap();

    // After: split, nothing near enough to load, each town drawn as its far proxy.
    let reg = levels::registry();
    let near = LayerSettings { name: "main".into(), load_within: 50.0, ..LayerSettings::default() };
    let settings = GridSettings { per_cell: 30, smallest_cell: 128.0, largest_cell: 128.0, layers: vec![near], proxies_within: 5000.0, proxy_triangles: 1500, ..GridSettings::default() };
    let report = world_grid::split(&mut g.world, &reg, &d, "grid", &settings).unwrap();
    assert_eq!(report.moved, 216);
    g.world.resource_mut::<hearth_game::streaming::Streaming>().unwrap().folder = d.clone();
    let all_shown = |g: &Game| grid(g).index().is_some_and(|i| grid(g).proxies_shown() == i.layers[0].cells.iter().filter(|c| c.proxy.is_some()).count());
    assert!(until(&mut g, all_shown), "{:?}", grid(&g).notes);
    assert!(grid(&g).proxies_shown() >= 6);
    let (proxies, proxy_tris, proxy_draws) = shot(&mut g, &mut r);
    hearth_render::save_png(&dir.join("world-grid-after-far-proxies.png"), &proxies, w, h).unwrap();
    assert!(named(&g.world, "Town 0 0").is_none(), "no town is loaded");
    assert!(proxy_tris * 3 < full_tris, "far fewer triangles: {full_tris} → {proxy_tris}");
    assert!(proxy_draws * 3 < full_draws, "far fewer draws: {full_draws} → {proxy_draws}");
    // The towns stand where they did: what was covered is still covered.
    let (a, b) = (covered(&full), covered(&proxies));
    let both = a.iter().zip(&b).filter(|(x, y)| **x && **y).count();
    let either = a.iter().zip(&b).filter(|(x, y)| **x || **y).count();
    assert!(either > 20 && both as f32 > either as f32 * 0.6, "the proxies cover what the towns did ({both} of {either})");
    let _ = std::fs::remove_dir_all(&d);
}
