//! A photo studio to look at characters and clothes in: a plain backdrop, one main light with shadows, big soft
//! panels that show as long highlights on silk and leather, and a rim of light from behind.

use glam::{Mat4, Vec3, vec3};
use hearth_render::{Camera, DataKind, Material, MaterialKind, Object, PointLight, Post, Renderer, Scene, Sky, Sun, shapes};

use crate::fabric::Fabric;

/// A fabric's pictures on the graphics card, and the material that uses them.
pub fn cloth_material(r: &mut Renderer, f: &Fabric, silky: f32, fuzz: [f32; 3], through: f32) -> Result<Material, String> {
    let n = f.n as u32;
    let holes = f.color.chunks(4).any(|c| c[3] < 128);
    Ok(Material {
        color: [1.0; 4],
        roughness: 1.0,
        metallic: 1.0,
        texture: Some(r.add_texture(&f.color, n, n)?),
        normal_map: Some(r.add_data_texture(&f.normal, n, n, DataKind::Normal)?),
        metal_rough_map: Some(r.add_data_texture(&f.orm, n, n, DataKind::Linear)?),
        occlusion_in_red: true,
        kind: MaterialKind::Cloth,
        clear_coat: silky,
        scatter: fuzz,
        through,
        double_sided: true,
        alpha_cutoff: if holes { 0.4 } else { 0.0 },
        ..Material::default()
    })
}

/// The lights and backdrop, everything round `middle` (the engine's Z-up world; the camera looks from -Y).
pub fn scene(r: &mut Renderer, middle: Vec3) -> Result<Scene, String> {
    let mut s = Scene {
        sun: Some(Sun { direction: vec3(0.50, 0.72, -0.52).normalize(), color: [1.0, 0.94, 0.86], intensity: 2.3 }),
        sky: Some(Sky { zenith: [0.13, 0.15, 0.20], horizon: [0.12, 0.12, 0.15], ground: [0.055, 0.045, 0.045], ..Sky::default() }),
        clear: [0.1, 0.1, 0.12, 1.0],
        post: Post { bloom: 0.035, ao: 1.0, ao_radius: 0.05, bounce: 0.6, bounce_reach: 0.3, reflections: 0.0, vignette: 0.15, smooth_edges: true, ..Post::default() },
        ray_tracing: false,
        ..Scene::default()
    };
    let panel = |at: Vec3, w: f32, h: f32, color: [f32; 3], power: f32| {
        let look = (middle - at).normalize();
        let side = look.cross(Vec3::Z).normalize();
        let up = side.cross(look).normalize();
        // shines from the side `across` x `along` points to
        PointLight { position: at, color, intensity: power, range: 12.0, spot: None, shadows: false, size: 0.0, along: up * h * 0.5, across: -side * w * 0.5 }
    };
    s.lights = vec![
        // a small bright window beside the camera: the light seen in her eyes
        panel(middle + vec3(-0.40, -1.7, 0.28), 0.22, 0.28, [1.0, 0.98, 0.95], 0.45),
        panel(middle + vec3(-1.5, -1.6, 0.9), 0.45, 0.9, [1.0, 0.96, 0.92], 1.2),
        panel(middle + vec3(2.4, 0.0, 0.3), 0.5, 1.2, [0.96, 0.95, 1.0], 0.6),
        panel(middle + vec3(1.3, 1.6, 1.0), 0.35, 1.6, [0.75, 0.85, 1.0], 3.0),
        panel(middle + vec3(-1.5, 1.5, 0.8), 0.3, 1.6, [1.0, 0.82, 0.66], 3.2),
        // a pale card held low in front: opens the shade under brow, nose and lip
        panel(middle + vec3(0.15, -1.1, -0.75), 0.9, 0.5, [1.0, 0.95, 0.90], 0.42),
    ];
    let floor = r.add_mesh(&shapes::plane(24.0))?;
    s.objects.push(Object { mesh: floor, transform: Mat4::IDENTITY, material: Material { color: [0.07, 0.07, 0.085, 1.0], roughness: 0.75, ..Material::default() } });
    let wall = r.add_mesh(&shapes::plane(24.0))?;
    s.objects.push(Object { mesh: wall, transform: Mat4::from_translation(vec3(0.0, 4.5, 0.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), material: Material { color: [0.085, 0.085, 0.11, 1.0], roughness: 0.95, ..Material::default() } });
    Ok(s)
}

pub fn look(eye: Vec3, target: Vec3, fov: f32) -> Camera {
    Camera { eye, target, up: Vec3::Z, fov, near: 0.02, far: 60.0 }
}

/// A picture drawn `over` times bigger and averaged down (fine threads and hair without jagged edges), as the game's
/// smoothing over time gives a still picture.
pub fn shoot(r: &mut Renderer, s: &Scene, w: u32, h: u32, over: u32) -> Result<Vec<u8>, String> {
    let k = over.max(1);
    r.resize_picture(w * k, h * k);
    let px = r.render(s)?;
    if k == 1 {
        return Ok(px);
    }
    let to = |b: u8| (b as f32 / 255.0).powf(2.2);
    let table: Vec<f32> = (0..=255u8).map(to).collect();
    let mut out = vec![255u8; (w * h * 4) as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let mut c = [0.0f32; 3];
            for j in 0..k as usize {
                for i in 0..k as usize {
                    let at = ((y * k as usize + j) * (w * k) as usize + x * k as usize + i) * 4;
                    for q in 0..3 {
                        c[q] += table[px[at + q] as usize];
                    }
                }
            }
            for q in 0..3 {
                out[(y * w as usize + x) * 4 + q] = ((c[q] / (k * k) as f32).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
            }
        }
    }
    Ok(out)
}
