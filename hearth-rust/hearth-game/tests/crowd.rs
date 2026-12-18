//! Animated crowds: baked clips match the characters' own bones, and a crowd of anime characters walks the flow
//! field, drawn full up close, as baked copies further out and as impostors far away (`hearth_game::crowd`).

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use hearth_assets::{AnimationAsset, Channel, Property};
use hearth_game::crowd::{bake, humanoid_walk_and_idle, Crowd, CrowdLod, CrowdQuality, CrowdView, Tier};
use hearth_game::models::{instantiate, upload};
use hearth_game::{extract, spawn_model, Animator, Game, ModelNodes};
use hearth_render::{shapes, Material, Object, Renderer, Scene};
use hearth_world::Transform;

fn renderer(w: u32, h: u32) -> Option<Renderer> {
    match Renderer::headless(w, h) {
        Ok(r) => Some(r),
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            None
        }
    }
}

#[test]
fn baked_bones_are_the_bones_the_character_itself_is_drawn_with() {
    let Some(mut r) = renderer(64, 64) else { return };
    let file = hearth_assets::from_bytes(&hearth_assets::sample_skinned_gltf()).unwrap();
    let q = Quat::from_rotation_z(0.9);
    let bent = AnimationAsset { name: "Bent".into(), length: 1.0, channels: vec![Channel { node: 2, property: Property::Rotation, times: vec![0.0, 1.0], values: vec![q.to_array(), q.to_array()], step: false }] };
    let (node, skin) = file.nodes.iter().enumerate().find_map(|(i, n)| n.skin.map(|s| (i, s))).expect("the sample leg is skinned");
    let frames = bake(&file, skin, node, &[&bent], false).unwrap();
    assert_eq!(frames.clips[0].frames, 30, "a second at 30 frames a second");

    let mut g = Game::new("crowd");
    let (leg, _) = spawn_model(&mut g.world, &mut r, &file, "Leg", Transform::default()).unwrap();
    g.world.get_mut::<ModelNodes>(leg).unwrap().clips = Arc::new(vec![bent]);
    g.world.insert(leg, Animator::play("Bent"));
    for _ in 0..3 {
        g.tick(0.1);
    }
    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    let own = &scene.skinned[0].bones;
    let baked = frames.sample(&frames.clips[0], 0.0, 0.0, 0.3);
    assert_eq!(own.len(), baked.len());
    for (a, b) in own.iter().zip(&baked) {
        assert!(a.abs_diff_eq(*b, 1e-3), "baked {b:?} vs the character's own {a:?}");
    }
}

#[test]
fn a_crowd_of_anime_characters_walks_drawn_full_baked_and_as_impostors_by_distance() {
    let (w, h) = (480, 270);
    let Some(mut r) = renderer(w, h) else { return };
    let ch = hearth_charmaker::make(&hearth_charmaker::Settings::default());
    let mut file = hearth_assets::from_bytes(&hearth_charmaker::vrm::save(&ch, "crowd test")).unwrap();
    let clips = humanoid_walk_and_idle(&file);
    assert!(clips.iter().all(|c| !c.channels.is_empty()), "the character's legs and arms are found by their humanoid names");
    // The full characters play the same clips.
    file.animations.extend(clips.iter().cloned());
    let (model, _) = upload(&mut r, file.clone());
    let lod = CrowdLod::for_quality(CrowdQuality::Low);
    let view = CrowdView::new(&mut r, &model, &clips, &lod, 1.6).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let (atlas, aw, ah) = &view.atlas_picture;
    hearth_render::save_png(&dir.join("crowd-impostor-atlas.png"), atlas, *aw, *ah).unwrap();
    let drawn = atlas.chunks(4).filter(|p| p[3] > 0).count();
    assert!(drawn > atlas.len() / 4 / 40, "the impostors show the character: {drawn} pixels");

    // 400 people on a 60 m square walking to its middle.
    let grid = hearth_rts::Grid::new(60, 60, 1.0);
    let mut crowd = Crowd::scatter(&grid, 400, 3, &view.frames, "Walk", "Idle", lod).unwrap();
    let flow = hearth_rts::flow::FlowField::new(&grid, hearth_rts::Cell { x: 30, y: 40 });
    let mut now = 0.0;
    for _ in 0..90 {
        crowd.step(&grid, &flow, now, 1.0 / 30.0);
        now += 1.0 / 30.0;
    }
    let eye = Vec3::new(30.0, -2.0, 2.2);
    let (full, baked, far) = crowd.assign_tiers(eye);
    assert!(full > 0 && full <= lod.max_full && baked > 20 && far > 20, "full {full}, baked {baked}, impostors {far}");

    let mut g = Game::new("crowd");
    let spawn = |w: &mut hearth_world::World| {
        let root = w.spawn_named("Person", Transform::default());
        instantiate(w, &model, root).ok()?;
        Some(root)
    };
    view.sync_full(&mut g.world, &mut crowd, now, spawn);
    let people: Vec<_> = crowd.agents.iter().filter_map(|a| a.full).collect();
    assert_eq!(people.len(), full, "each full person has their whole character");
    // Picked up where their crowd self was in its clip.
    for a in crowd.agents.iter().filter(|a| a.tier == Tier::Full) {
        let an = g.world.get::<Animator>(a.full.unwrap()).unwrap();
        assert!((an.time - a.phase(now, crowd.lengths[a.clip])).abs() < 1e-4);
        assert_eq!(an.clip, view.clips[a.clip]);
    }
    g.tick(0.0);
    view.update(&mut r, &crowd, eye, now).unwrap();

    let mut scene = Scene::default();
    extract(&g.world, &mut scene);
    assert!(scene.skinned.len() >= full, "full characters are drawn with their own bones");
    let ground = r.add_mesh(&shapes::cube()).unwrap();
    scene.objects.push(Object { mesh: ground, transform: Mat4::from_scale_rotation_translation(Vec3::new(60.0, 60.0, 0.1), Quat::IDENTITY, Vec3::new(30.0, 30.0, -0.05)), material: Material { color: [0.35, 0.42, 0.3, 1.0], roughness: 0.9, ..Material::default() } });
    scene.instanced = view.instanced();
    scene.camera = hearth_render::Camera { eye, target: Vec3::new(30.0, 30.0, 0.0), up: Vec3::Z, fov: 60.0, near: 0.1, far: 300.0 };
    scene.sun = Some(hearth_render::Sun { direction: Vec3::new(0.4, 0.6, -1.0).normalize(), color: [1.0, 0.97, 0.9], intensity: 2.5 });
    scene.ambient = [0.35, 0.38, 0.45];
    scene.clear = [0.55, 0.7, 0.9, 1.0];
    scene.time = now;
    let img = r.render(&scene).unwrap();
    hearth_render::save_png(&dir.join("crowd-lod.png"), &img, w, h).unwrap();
    // The same view with nobody in it: the people make a difference near and far.
    let mut empty = scene.clone();
    empty.instanced.clear();
    empty.skinned.clear();
    let bare = r.render(&empty).unwrap();
    let differs = |rows: std::ops::Range<u32>| rows.flat_map(|y| (0..w).map(move |x| (y * w + x) as usize * 4)).filter(|&k| (0..3).any(|c| img[k + c].abs_diff(bare[k + c]) > 30)).count();
    let (near, far) = (differs(h / 2..h), differs(0..h / 2));
    assert!(near > 300 && far > 100, "people show near ({near} pixels) and far ({far})");

    // Walking away: the full characters hand back to the crowd and are taken away.
    let (full2, _, _) = crowd.assign_tiers(Vec3::new(30.0, -60.0, 20.0));
    assert_eq!(full2, 0);
    view.sync_full(&mut g.world, &mut crowd, now, |_| None);
    assert!(people.iter().all(|e| !g.world.is_alive(*e)), "their characters are gone");
    assert!(crowd.agents.iter().all(|a| a.full.is_none()));
}
