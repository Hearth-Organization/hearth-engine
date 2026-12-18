//! The movie render's accumulated depth of field and both shapes from one render. Pictures in target/renders:
//! movie-dof-before.png (one picture, all sharp), movie-dof-after.png (32 pictures through a wide-open lens, focused
//! on the middle post), movie-landscape.png and movie-vertical.png (both cut from one open-gate square).

use glam::{Mat4, Vec3};
use hearth_render::accum::{both_shapes, disc_sample, lens_camera, open_gate, Accumulator};
use hearth_render::{save_png, shapes, Camera, Material, MovieLens, Object, Renderer, Scene, Sun};

fn edge(img: &[u8], w: u32, x0: u32, x1: u32, y: u32) -> u32 {
    // the biggest step in brightness between neighbours along a row
    (x0..x1).map(|x| {
        let a = ((y * w + x) * 4) as usize;
        let b = a + 4;
        (img[a] as i32 + img[a + 1] as i32 + img[a + 2] as i32 - img[b] as i32 - img[b + 1] as i32 - img[b + 2] as i32).unsigned_abs()
    }).max().unwrap_or(0)
}

fn on_screen(c: &Camera, w: u32, h: u32, p: Vec3) -> (u32, u32) {
    let q = c.view_proj(w as f32 / h as f32) * p.extend(1.0);
    (((q.x / q.w * 0.5 + 0.5) * w as f32) as u32, ((0.5 - q.y / q.w * 0.5) * h as f32) as u32)
}

#[test]
fn the_movie_lens_blurs_what_is_out_of_focus_and_one_render_gives_both_shapes() {
    let (w, h) = (256, 144);
    let mut r = match Renderer::headless(w, h) {
        Ok(r) => r,
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics: {e}");
            return;
        }
    };
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    let floor = r.add_mesh(&shapes::plane(40.0)).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -6.0, 1.2), target: Vec3::new(0.0, 0.0, 1.0), ..Camera::default() }, sun: Some(Sun { direction: Vec3::new(-0.4, 0.6, -1.0), color: [1.0; 3], intensity: 3.0 }), ambient: [0.2; 3], clear: [0.05, 0.05, 0.08, 1.0], ..Scene::default() };
    scene.post.bloom = 0.0;
    scene.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.4, 0.4, 0.4, 1.0], ..Material::default() } });
    // three white posts: near (3 m), in focus (6 m), far (14 m)
    let posts = [Vec3::new(-0.9, -3.0, 1.0), Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.4, 8.0, 1.0)];
    for p in posts {
        scene.objects.push(Object { mesh: cube, transform: Mat4::from_translation(p) * Mat4::from_scale(Vec3::new(0.2, 0.2, 2.0)), material: Material { color: [0.95, 0.95, 0.95, 1.0], ..Material::default() } });
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders");
    let sharp = r.render(&scene).unwrap();
    save_png(&dir.join("movie-dof-before.png"), &sharp, w, h).unwrap();
    // a very wide-open lens (50 mm at f/0.25: a strong look, so the test can measure it) focused on the middle post
    let lens = MovieLens { focal_mm: 50.0, f_stop: 0.25, focus_distance: 6.0, samples: 32, shutter: 0.0 };
    let mut sum = Accumulator::new((w * h) as usize);
    let base = scene.camera;
    for s in 0..lens.samples {
        scene.camera = lens_camera(&base, disc_sample(s, lens.samples), lens.aperture(), lens.focus_distance);
        sum.add(&r.render(&scene).unwrap());
    }
    scene.camera = base;
    let soft = sum.finish();
    save_png(&dir.join("movie-dof-after.png"), &soft, w, h).unwrap();
    let side_edge = |img: &[u8], p: Vec3| {
        let (x, y) = on_screen(&base, w, h, p + Vec3::new(0.0, 0.0, 0.3));
        edge(img, w, x.saturating_sub(14), (x + 14).min(w - 2), y)
    };
    let (near_sharp, near_soft) = (side_edge(&sharp, posts[0]), side_edge(&soft, posts[0]));
    let (mid_sharp, mid_soft) = (side_edge(&sharp, posts[1]), side_edge(&soft, posts[1]));
    let (far_sharp, far_soft) = (side_edge(&sharp, posts[2]), side_edge(&soft, posts[2]));
    println!("edges sharp/soft: near {near_sharp}/{near_soft}, focus {mid_sharp}/{mid_soft}, far {far_sharp}/{far_soft}");
    assert!(near_soft * 10 < near_sharp * 6, "the near post blurs: {near_soft} vs {near_sharp}");
    assert!(far_soft <= far_sharp, "the far post never gets sharper: {far_soft} vs {far_sharp}");
    assert!(mid_soft * 10 > mid_sharp * 6, "the post in focus stays sharp: {mid_soft} vs {mid_sharp}");
    // Both shapes from one render: a square holding the landscape and vertical frames.
    let (side, fov) = open_gate(320, 180, base.fov);
    r.resize(side, side);
    scene.camera.fov = fov;
    let square = r.render(&scene).unwrap();
    let (land, vert) = both_shapes(&square, side, 320, 180);
    save_png(&dir.join("movie-landscape.png"), &land, 320, 180).unwrap();
    save_png(&dir.join("movie-vertical.png"), &vert, 180, 320).unwrap();
    // the landscape frame shows what a plain 320 x 180 render does (same framing)
    r.resize(320, 180);
    scene.camera.fov = base.fov;
    let plain = r.render(&scene).unwrap();
    let diff = land.iter().zip(&plain).map(|(a, b)| (*a as i64 - *b as i64).unsigned_abs()).sum::<u64>() as f64 / land.len() as f64;
    assert!(diff < 6.0, "the landscape cut matches a landscape render: {diff:.2}");
    // the vertical frame keeps the middle post in its middle
    let (mx, _) = on_screen(&Camera { fov, ..base }, side, side, posts[1]);
    assert!((mx as i64 - side as i64 / 2).abs() < 8, "the middle post is in the middle of both");
}
