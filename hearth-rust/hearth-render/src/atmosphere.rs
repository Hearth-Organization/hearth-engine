//! The physical sky: sunlight scattered by the air (Rayleigh: the blue) and by haze (Mie: the white glow round the
//! sun), worked out along each view ray. The same maths as `atmosphere()` in shader.wgsl; this copy gives the colours
//! that light the scene.

use glam::Vec3;

const EARTH: f32 = 6_360_000.0;
const TOP: f32 = 6_420_000.0;
const RAYLEIGH: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
const MIE: f32 = 21e-6;
const RAYLEIGH_HEIGHT: f32 = 7994.0;
const MIE_HEIGHT: f32 = 1200.0;
const G: f32 = 0.76;
pub const SUN: f32 = 22.0;

fn ray_sphere(o: Vec3, d: Vec3, r: f32) -> Option<f32> {
    let b = o.dot(d);
    let c = o.dot(o) - r * r;
    let h = b * b - c;
    if h < 0.0 {
        return None;
    }
    let t = -b + h.sqrt();
    (t > 0.0).then_some(t)
}

/// The light coming from direction `d` (Z up) with the sun toward `to_sun`.
pub fn atmosphere(d: Vec3, to_sun: Vec3) -> Vec3 {
    let o = Vec3::new(0.0, 0.0, EARTH + 2.0);
    let d = Vec3::new(d.x, d.y, d.z.max(0.0)).normalize_or(Vec3::Z);
    let Some(len) = ray_sphere(o, d, TOP) else { return Vec3::ZERO };
    let steps = 16;
    let ds = len / steps as f32;
    let mu = d.dot(to_sun);
    let phase_r = 3.0 / (16.0 * std::f32::consts::PI) * (1.0 + mu * mu);
    let phase_m = 3.0 / (8.0 * std::f32::consts::PI) * ((1.0 - G * G) * (1.0 + mu * mu)) / ((2.0 + G * G) * (1.0 + G * G - 2.0 * G * mu).powf(1.5));
    let (mut sum_r, mut sum_m) = (Vec3::ZERO, Vec3::ZERO);
    let (mut od_r, mut od_m) = (0.0f32, 0.0f32);
    for i in 0..steps {
        let p = o + d * (ds * (i as f32 + 0.5));
        let h = p.length() - EARTH;
        let (hr, hm) = ((-h / RAYLEIGH_HEIGHT).exp() * ds, (-h / MIE_HEIGHT).exp() * ds);
        od_r += hr;
        od_m += hm;
        // Toward the sun from here: how much air the sunlight came through (none if the earth is in the way).
        let Some(l_len) = ray_sphere(p, to_sun, TOP) else { continue };
        if ray_sphere(p, to_sun, EARTH).is_some() && p.normalize().dot(to_sun) < -0.0 {
            continue;
        }
        let ls = 8;
        let lds = l_len / ls as f32;
        let (mut lr, mut lm) = (0.0f32, 0.0f32);
        let mut blocked = false;
        for j in 0..ls {
            let q = p + to_sun * (lds * (j as f32 + 0.5));
            let qh = q.length() - EARTH;
            if qh < 0.0 {
                blocked = true;
                break;
            }
            lr += (-qh / RAYLEIGH_HEIGHT).exp() * lds;
            lm += (-qh / MIE_HEIGHT).exp() * lds;
        }
        if blocked {
            continue;
        }
        let tau = RAYLEIGH * (od_r + lr) + Vec3::splat(MIE * 1.1 * (od_m + lm));
        let att = Vec3::new((-tau.x).exp(), (-tau.y).exp(), (-tau.z).exp());
        sum_r += att * hr;
        sum_m += att * hm;
    }
    (sum_r * RAYLEIGH * phase_r + sum_m * MIE * phase_m) * SUN
}
