//! The temporal upscaler (Post::upscale): the 3D picture drawn at half or two-thirds size and rebuilt to full
//! size over frames. Pictures in target/renders: upscale-*.png (before: full size and a plain stretch; after: the
//! upscaler at each quality).

use glam::{Mat4, Vec3};
use hearth_render::{save_png, shapes, Camera, Material, Object, Post, Renderer, Scene, Upscale};

fn renders() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders")
}

fn headless(w: u32, h: u32) -> Option<Renderer> {
    match Renderer::headless(w, h) {
        Ok(r) => Some(r),
        Err(e) => {
            assert!(std::env::var_os("HEARTH_NEED_GPU").is_none(), "no graphics: {e}");
            None
        }
    }
}

/// Thin glowing bars and a turned block on black: fine detail a small picture can't hold in one frame.
fn detail_scene(r: &mut Renderer) -> Scene {
    let block = r.add_mesh(&shapes::cube()).unwrap();
    let mut scene = Scene { camera: Camera { eye: Vec3::new(0.0, -7.0, 0.3), target: Vec3::new(0.0, 0.0, 0.3), ..Camera::default() }, ambient: [0.0; 3], clear: [0.0, 0.0, 0.0, 1.0], ..Scene::default() };
    scene.post = Post { bloom: 0.0, smooth_edges: false, ao: 0.0, reflections: 0.0, bounce: 0.0, upscale_sharpen: 0.0, ..Post::default() };
    let glow = |c: [f32; 3]| Material { color: [0.0, 0.0, 0.0, 1.0], emissive: c, ..Material::default() };
    scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(-1.2, 0.0, 0.0)) * Mat4::from_rotation_y(0.35) * Mat4::from_scale(Vec3::new(2.2, 1.0, 1.4)), material: glow([1.0, 0.8, 0.5]) });
    // bars a few centimetres wide: under one drawn pixel at half size
    for k in 0..9 {
        let x = 0.6 + k as f32 * 0.32;
        scene.objects.push(Object { mesh: block, transform: Mat4::from_translation(Vec3::new(x, 0.0, 0.3)) * Mat4::from_rotation_y(0.08 * k as f32) * Mat4::from_scale(Vec3::new(0.035, 0.035, 2.4)), material: glow([0.6, 0.9, 1.0]) });
    }
    scene
}

fn error(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (*x as f64 - *y as f64).abs()).sum::<f64>() / a.len() as f64
}

/// A small picture stretched to full size (what a plain resolution scale does), bilinear.
fn stretch(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * sw as f32 / w as f32 - 0.5).clamp(0.0, sw as f32 - 1.0);
            let fy = ((y as f32 + 0.5) * sh as f32 / h as f32 - 0.5).clamp(0.0, sh as f32 - 1.0);
            let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            for c in 0..4 {
                let p = |xx: u32, yy: u32| src[((yy * sw + xx) * 4 + c) as usize] as f32;
                let v = (p(x0, y0) * (1.0 - tx) + p(x1, y0) * tx) * (1.0 - ty) + (p(x0, y1) * (1.0 - tx) + p(x1, y1) * tx) * ty;
                out[((y * w + x) * 4 + c) as usize] = v.round() as u8;
            }
        }
    }
    out
}

#[test]
fn the_upscaler_rebuilds_fine_detail_from_a_smaller_picture() {
    let (w, h) = (320, 192);
    let Some(mut r) = headless(w, h) else { return };
    let mut scene = detail_scene(&mut r);
    // Before: the full-size picture, settled with TAA (what the upscaler aims for).
    scene.post.temporal = true;
    let mut full = Vec::new();
    for _ in 0..16 {
        full = r.render(&scene).unwrap();
    }
    assert_eq!(r.render_size(), (w, h));
    save_png(&renders().join("upscale-before-full-size.png"), &full, w, h).unwrap();
    // Before: half size, stretched (no upscaler).
    let (sw, sh) = Upscale::Performance.render_size(w, h);
    let Some(mut small) = headless(sw, sh) else { return };
    let small_scene = detail_scene(&mut small);
    let little = small.render(&small_scene).unwrap();
    let stretched = stretch(&little, sw, sh, w, h);
    save_png(&renders().join("upscale-before-stretched.png"), &stretched, w, h).unwrap();
    // After: the upscaler at each quality, settled over frames.
    scene.post.temporal = false;
    let mut errs = Vec::new();
    for u in [Upscale::Performance, Upscale::Balanced, Upscale::Quality] {
        scene.post.upscale = u;
        let mut img = Vec::new();
        for _ in 0..32 {
            img = r.render(&scene).unwrap();
        }
        assert_eq!(img.len(), (w * h * 4) as usize, "the finished picture stays full size");
        assert_eq!(r.render_size(), u.render_size(w, h), "{}: drawn smaller", u.name());
        save_png(&renders().join(format!("upscale-after-{}.png", u.name().to_lowercase())), &img, w, h).unwrap();
        errs.push((u, error(&img, &full)));
    }
    let plain = error(&stretched, &full);
    println!("difference from full size: stretched {plain:.2}; {}", errs.iter().map(|(u, e)| format!("{} {e:.2}", u.name())).collect::<Vec<_>>().join(", "));
    for (u, e) in &errs {
        assert!(*e < plain, "{}: the upscaler should be closer to full size than a plain stretch ({e:.2} vs {plain:.2})", u.name());
    }
    // Off again: full size again.
    scene.post.upscale = Upscale::Off;
    r.render(&scene).unwrap();
    assert_eq!(r.render_size(), (w, h));
}

#[test]
fn the_upscaler_follows_movement_without_ghosts() {
    let (w, h) = (256, 160);
    let Some(mut r) = headless(w, h) else { return };
    let mut scene = detail_scene(&mut r);
    scene.post.upscale = Upscale::Performance;
    // The camera slides sideways for a while (the block crossing the picture), then the last frame is compared with
    // a full-size picture from the same place.
    let mut img = Vec::new();
    for f in 0..24 {
        let x = f as f32 * 0.06;
        scene.camera.eye = Vec3::new(x, -7.0, 0.3);
        scene.camera.target = Vec3::new(x, 0.0, 0.3);
        img = r.render(&scene).unwrap();
    }
    save_png(&renders().join("upscale-after-moving.png"), &img, w, h).unwrap();
    let Some(mut fr) = headless(w, h) else { return };
    let mut still = detail_scene(&mut fr);
    still.camera = scene.camera;
    let full = fr.render(&still).unwrap();
    save_png(&renders().join("upscale-before-moving.png"), &full, w, h).unwrap();
    // The block's glow covers the same pixels (no smear trailing behind where it was).
    let lit = |img: &[u8]| img.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 300).count() as i64;
    let (a, b) = (lit(&img), lit(&full));
    assert!((a - b).abs() < b / 6 + 20, "the lit area matches while moving: {a} upscaled, {b} full size");
    // And nothing is left where the block was at the start (its left edge was left of the picture's middle).
    let trail = error(&img, &full);
    assert!(trail < 12.0, "the moving picture stays close to full size: {trail:.2}");
}

#[test]
fn the_upscaler_sharpening_and_resizing_hold_up() {
    let (w, h) = (200, 120);
    let Some(mut r) = headless(w, h) else { return };
    let mut scene = detail_scene(&mut r);
    scene.post.upscale = Upscale::Quality;
    scene.post.upscale_sharpen = 0.0;
    let mut soft = Vec::new();
    for _ in 0..12 {
        soft = r.render(&scene).unwrap();
    }
    scene.post.upscale_sharpen = 0.8;
    let sharp = r.render(&scene).unwrap();
    let contrast = |img: &[u8]| img.chunks(4).collect::<Vec<_>>().windows(2).map(|p| u64::from((p[0][1] as i32 - p[1][1] as i32).unsigned_abs())).sum::<u64>();
    assert!(contrast(&sharp) >= contrast(&soft), "sharpening never softens");
    // A new window size mid-way: the next frame is full size again at the new size, drawn smaller inside.
    r.resize(240, 150);
    let img = r.render(&scene).unwrap();
    assert_eq!(img.len(), 240 * 150 * 4);
    assert_eq!(r.render_size(), Upscale::Quality.render_size(240, 150));
}
