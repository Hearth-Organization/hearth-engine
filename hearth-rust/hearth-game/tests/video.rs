use hearth_game::video::VideoScreen;
use hearth_game::{resolve, BasicShape, Game, Primitive};
use hearth_world::{Time, Transform};

#[test]
fn a_film_plays_on_a_screen() {
    let mut r = match hearth_render::Renderer::headless(64, 64) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "{e}");
            return;
        }
    };
    let dir = std::env::temp_dir().join(format!("hearth-screen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut rec = hearth_video::Recorder::new(32, 32).unwrap();
    for k in 0..10u8 {
        rec.add(&[k * 20, 100, 200, 255].repeat(32 * 32)).unwrap();
    }
    rec.save(&dir.join("advert.h264")).unwrap();
    let mut g = Game::new("screen");
    g.world.resource_mut::<hearth_game::streaming::Streaming>().unwrap().folder = dir.clone();
    let tv = g.world.spawn_named("TV", Transform::default());
    g.world.insert(tv, Primitive::new(BasicShape::Plane));
    g.world.insert(tv, VideoScreen { file: "advert.h264".into(), ..VideoScreen::default() });
    let missing = g.world.spawn_named("Broken TV", Transform::default());
    g.world.insert(missing, VideoScreen { file: "nothing.mp4".into(), ..VideoScreen::default() });
    assert!(resolve(&mut g.world, &mut r, &dir).is_empty());
    g.world.insert_resource(Time { delta: 0.1, elapsed: 0.1, frame: 1 });
    let notes = hearth_game::video::upload(&mut g.world, &mut r);
    assert!(notes.len() == 1 && notes[0].contains("nothing.mp4"), "{notes:?}");
    let m = g.world.get::<hearth_game::Model>(tv).unwrap().material;
    assert!(m.texture.is_some() && m.emissive_map == m.texture && m.emissive == [1.0; 3], "the screen shows the film and glows");
    // Played on: no new problems, the same texture.
    let notes = hearth_game::video::upload(&mut g.world, &mut r);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(g.world.get::<hearth_game::Model>(tv).unwrap().material.texture, m.texture);
    let _ = std::fs::remove_dir_all(&dir);
}
