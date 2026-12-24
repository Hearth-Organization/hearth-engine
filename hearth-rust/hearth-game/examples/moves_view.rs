//! A character's moves on plain ground, filmed: `moves_view hero.json out.mp4 ual1.glb ual2.glb`. She stands, walks, runs,
//! sprints, strikes three times, rolls, strikes again, is hit twice and falls. TALL=1: upright. FROM=degrees: seen from there.

use glam::{Mat4, Vec3, vec3};
use hearth_render::{Camera, Material, MaterialKind, Object, Post, Renderer, Scene, Sky, Sun, shapes};
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h) = if std::env::var("TALL").is_ok() { (1080u32, 1920u32) } else { (1920u32, 1080u32) };
    let from: f32 = std::env::var("FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(60.0);
    let mut r = Renderer::headless(w, h).expect("a graphics card");
    let c: hearth_game::creator::Character = serde_json::from_str(&std::fs::read_to_string(&a[1]).expect("the hero")).expect("the hero");
    let mut hero = hearth_game::creator::Hero::new(&mut r, &c).expect("the hero");
    hero.learn(&a[3..]).expect("the moves");
    print!("{}", hero.acting.as_ref().unwrap().check());
    let mut scene = Scene { post: Post { ink: 1.0, flat_tone: true, bloom: 0.08, bloom_threshold: 0.9, saturation: 1.05, ao: 0.5, smooth_edges: true, reflections: 0.0, bounce: 0.0, ..Post::default() }, shadows: true, ..Default::default() };
    let cube = r.add_mesh(&shapes::cube()).unwrap();
    // tiles of a metre, to see feet hold by
    for i in -14..15 {
        for j in -40..14 {
            let k = if (i + j) % 2 == 0 { 0.40 } else { 0.33 };
            scene.objects.push(Object { mesh: cube, transform: Mat4::from_scale_rotation_translation(vec3(1.0, 1.0, 0.1), Default::default(), vec3(i as f32, -j as f32, -0.05)), material: Material { color: [k, k * 1.06, k, 1.0], kind: MaterialKind::Toon, roughness: 0.9, ink: false, ..Default::default() } });
        }
    }
    scene.sun = Some(Sun { direction: vec3(0.45, 0.75, -0.95).normalize(), color: [1.0, 0.95, 0.88], intensity: 1.45 });
    scene.sky = Some(Sky::default());
    let size = format!("{w}x{h}");
    let mut c = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", "60", "-i", "-", "-c:v", "libx264", "-crf", "18", "-preset", "fast", "-pix_fmt", "yuv420p", &a[2]]).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
    let mut into = c.stdin.take().unwrap();
    let (walk, jog) = hero.speeds();
    let (mut at, dt) = (Vec3::ZERO, 1.0 / 60.0);
    let mut look = at;
    let yaw = std::f32::consts::FRAC_PI_2;
    let still = scene.objects.len();
    let mut t = 0.0f32;
    let on = |t: f32, m: f32| t >= m && t < m + dt;
    while t < 21.0 {
        let act = hero.acting.as_mut().unwrap();
        act.ready = t > 7.6;
        let speed = if t < 1.5 { 0.0 } else if t < 3.2 { walk } else if t < 5.2 { jog } else if t < 7.0 { jog * 1.6 } else { 0.0 };
        if t > 9.0 && t < 11.4 && ((t * 60.0) as u32).is_multiple_of(8) || on(t, 14.6) {
            act.strike();
        }
        if on(t, 13.4) { act.dodge(); }
        if on(t, 16.2) { act.hit(false); }
        if on(t, 17.2) { act.hit(true); }
        if on(t, 18.8) { act.fall(); }
        let d = act.drive;
        at.y += (speed + d.z) * dt;
        at.x -= d.x * dt;
        hero.step(dt, speed, 0.0);
        look = look.lerp(at, 1.0 - (-dt * 6.0f32).exp());
        let (skinned, parts) = hero.parts(at, yaw);
        scene.skinned = skinned;
        scene.objects.truncate(still);
        scene.objects.extend(parts);
        let a = from.to_radians();
        let far = if h > w { 5.6 } else { 4.6 };
        let target = look + vec3(0.0, 0.0, 0.85);
        scene.camera = Camera { eye: target + vec3(a.sin() * far, a.cos() * far, 0.55), target, fov: 32.0, ..Default::default() };
        into.write_all(&r.render(&scene).expect("a frame")).expect("the film");
        t += dt;
    }
    drop(into);
    c.wait().expect("ffmpeg");
}
