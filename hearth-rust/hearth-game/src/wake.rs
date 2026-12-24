//! Water stirred by who's in it: a patch of real waves that follows somebody. Everything that moves through it or drops in
//! pushes it; the push spreads out as rings at the speed waves travel, rings pass through each other, and it all dies down.
//! Where the water is broken, white water drifts and fades. Its two pictures go on any `hearth_render::Water`
//! (`normal_map`, `foam_map`) over `center` and `size`. Metres, seconds, Z up.

use glam::Vec2;

/// Cells across.
pub const N: usize = 256;

pub struct Wake {
    /// A cell's side (metres).
    cell: f32,
    /// The whole cell its middle stands on.
    at: [i32; 2],
    height: Vec<f32>,
    speed: Vec<f32>,
    foam: Vec<f32>,
    spare: Vec<f32>,
    left: f32,
    /// How long since anything pushed it.
    calm: f32,
}

impl Wake {
    /// A patch this wide (metres).
    pub fn new(wide: f32) -> Wake {
        Wake { cell: wide / N as f32, at: [0, 0], height: vec![0.0; N * N], speed: vec![0.0; N * N], foam: vec![0.0; N * N], spare: vec![0.0; N * N], left: 0.0, calm: 99.0 }
    }

    pub fn center(&self) -> Vec2 {
        Vec2::new(self.at[0] as f32, self.at[1] as f32) * self.cell
    }

    pub fn size(&self) -> f32 {
        self.cell * N as f32
    }

    /// Whether the water in it is flat again.
    pub fn still(&self) -> bool {
        self.calm > 14.0
    }

    /// Goes along with somebody, by whole cells: the waves stay where they are in the world.
    pub fn follow(&mut self, p: Vec2) {
        let to = [(p.x / self.cell).round() as i32, (p.y / self.cell).round() as i32];
        let d = [to[0] - self.at[0], to[1] - self.at[1]];
        if d[0].abs() < 8 && d[1].abs() < 8 {
            return;
        }
        self.at = to;
        for f in [&mut self.height, &mut self.speed, &mut self.foam] {
            let was = f.clone();
            for y in 0..N as i32 {
                for x in 0..N as i32 {
                    let (sx, sy) = (x + d[0], y + d[1]);
                    f[(y * N as i32 + x) as usize] = if sx >= 0 && sy >= 0 && sx < N as i32 && sy < N as i32 { was[(sy * N as i32 + sx) as usize] } else { 0.0 };
                }
            }
        }
    }

    fn round(&mut self, p: Vec2, r: f32, mut each: impl FnMut(&mut f32, &mut f32, &mut f32, Vec2)) {
        let q = (p - self.center()) / self.cell + Vec2::splat(N as f32 / 2.0);
        let k = r * 1.6 / self.cell;
        let lo = (q - k).floor().max(Vec2::ONE);
        let hi = (q + k).ceil().min(Vec2::splat(N as f32 - 2.0));
        for y in lo.y as usize..=(hi.y.max(0.0) as usize) {
            for x in lo.x as usize..=(hi.x.max(0.0) as usize) {
                if y < N && x < N {
                    let i = y * N + x;
                    each(&mut self.height[i], &mut self.speed[i], &mut self.foam[i], (Vec2::new(x as f32, y as f32) - q) * self.cell / r);
                }
            }
        }
    }

    /// Something `r` across half ways drops in at `p`, or comes up out of it (`down` below 0): metres a second.
    pub fn drop_in(&mut self, p: Vec2, r: f32, down: f32) {
        self.calm = 0.0;
        self.round(p, r, |_, v, f, d| {
            // (pressed down in the middle, heaped up round it: as much goes up as goes down)
            let k = d.length_squared();
            *v -= down * (1.0 - k) * (-k).exp() * 1.4;
            *f = (*f + (down.abs() - 0.5).max(0.0) * 0.24 * (-k * 1.4).exp()).min(1.2);
        });
    }

    /// Something `r` across half ways goes through it at `p`, `by` metres a second, for `dt`: heaped up ahead, hollowed out behind.
    pub fn push(&mut self, p: Vec2, r: f32, by: Vec2, dt: f32) {
        let fast = by.length();
        if fast < 0.05 {
            return;
        }
        self.calm = 0.0;
        let way = by / fast;
        self.round(p, r, |_, v, f, d| {
            let k = (-d.length_squared() * 1.3).exp();
            *v += d.dot(way) * k * fast.min(5.0) * dt * 9.0;
            *f = (*f + (fast - 0.7).max(0.0) * k * dt * 1.3 * if d.dot(way) < 0.3 { 1.0 } else { 0.35 }).min(1.3);
        });
    }

    /// On by `dt`.
    pub fn step(&mut self, dt: f32) {
        self.calm += dt;
        // waves this short go about five feet a second; small even steps, or they'd run away
        const WAY: f32 = 1.55;
        const H: f32 = 1.0 / 60.0;
        self.left = (self.left + dt).min(H * 4.0);
        while self.left >= H {
            self.left -= H;
            let c = (WAY * H / self.cell).powi(2).min(0.45) / H;
            for y in 1..N - 1 {
                for x in 1..N - 1 {
                    let i = y * N + x;
                    let h = self.height[i];
                    let lap = (self.height[i - 1] + self.height[i + 1] + self.height[i - N] + self.height[i + N] - 4.0 * h) * 0.8 + (self.height[i - N - 1] + self.height[i - N + 1] + self.height[i + N - 1] + self.height[i + N + 1] - 4.0 * h) * 0.1;
                    self.speed[i] += lap * c;
                }
            }
            for y in 0..N {
                for x in 0..N {
                    let i = y * N + x;
                    // the patch's rim soaks waves up instead of throwing them back
                    let rim = x.min(y).min(N - 1 - x).min(N - 1 - y) as f32 / 20.0;
                    let keep = 0.992 - 0.10 * (1.0 - rim.min(1.0)).powi(2);
                    self.speed[i] *= keep;
                    self.height[i] = (self.height[i] + self.speed[i] * H) * (0.9985 - 0.08 * (1.0 - rim.min(1.0)).powi(2));
                }
            }
            // white water spreads a little and breaks up
            for y in 1..N - 1 {
                for x in 1..N - 1 {
                    let i = y * N + x;
                    let round = (self.foam[i - 1] + self.foam[i + 1] + self.foam[i - N] + self.foam[i + N]) * 0.25;
                    self.spare[i] = ((self.foam[i] * 0.95 + round * 0.05) * 0.984 - 0.0009).max(0.0);
                }
            }
            std::mem::swap(&mut self.foam, &mut self.spare);
        }
    }

    pub fn height_at(&self, p: Vec2) -> f32 {
        let q = (p - self.center()) / self.cell + Vec2::splat(N as f32 / 2.0);
        if q.min_element() < 0.0 || q.max_element() >= N as f32 - 1.0 { 0.0 } else { self.height[q.y as usize * N + q.x as usize] }
    }

    /// The surface's tilt, and the white water, as pictures (RGBA, N x N).
    pub fn pictures(&self, tilt: &mut Vec<u8>, foam: &mut Vec<u8>) {
        tilt.clear();
        foam.clear();
        for y in 0..N {
            for x in 0..N {
                let i = y * N + x;
                let inside = x > 0 && y > 0 && x < N - 1 && y < N - 1;
                let (sx, sy) = if inside { ((self.height[i + 1] - self.height[i - 1]) / (2.0 * self.cell), (self.height[i + N] - self.height[i - N]) / (2.0 * self.cell)) } else { (0.0, 0.0) };
                let n = glam::Vec3::new(sx.clamp(-1.2, 1.2), sy.clamp(-1.2, 1.2), 1.0).normalize();
                // (128 is level: a picture's half way can't be, and still water must be still)
                tilt.extend([(n.x * 127.0 + 127.5).round() as u8, (n.y * 127.0 + 127.5).round() as u8, (n.z * 127.0 + 127.5).round() as u8, 255]);
                let f = (self.foam[i].clamp(0.0, 1.0) * 255.0) as u8;
                foam.extend([f, f, f, 255]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_splash_spreads_in_rings_and_dies_down() {
        let mut w = Wake::new(24.0);
        w.drop_in(Vec2::ZERO, 0.5, 2.0);
        let far = |w: &Wake| (0..100).map(|k| k as f32 * 0.1).filter(|r| w.height_at(Vec2::new(*r, 0.0)).abs() > 0.004).fold(0.0, f32::max);
        for _ in 0..30 { w.step(1.0 / 60.0) }
        let soon = far(&w);
        for _ in 0..90 { w.step(1.0 / 60.0) }
        let later = far(&w);
        assert!(soon > 0.4 && later > soon + 1.0 && later < 5.5, "{soon} then {later}");
        assert!(w.height.iter().all(|h| h.abs() < 0.6));
        for _ in 0..1500 { w.step(1.0 / 60.0) }
        assert!(w.height.iter().all(|h| h.abs() < 0.004) && w.foam.iter().all(|f| *f < 0.02) && w.still(), "flat again");
    }

    #[test]
    fn a_swimmer_leaves_a_wake_behind_and_the_waves_stay_put_as_the_patch_follows() {
        let mut w = Wake::new(24.0);
        let dt = 1.0 / 60.0;
        for k in 0..180 {
            let p = Vec2::new(k as f32 * dt * 1.6, 0.0);
            w.follow(p);
            w.push(p, 0.4, Vec2::new(1.6, 0.0), dt);
            w.step(dt);
        }
        let stir = |x: f32| (0..20).map(|k| w.height_at(Vec2::new(x, (k as f32 - 10.0) * 0.15)).abs()).fold(0.0, f32::max);
        assert!(w.center().x > 3.5 && stir(3.0) > 0.004 && stir(3.0) > stir(8.0) * 3.0, "behind {} ahead {}", stir(3.0), stir(8.0));
        let mut one = Wake::new(24.0);
        one.drop_in(Vec2::new(1.0, 0.0), 0.5, 2.0);
        for _ in 0..20 { one.step(dt) }
        let was = one.height_at(Vec2::new(1.4, 0.3));
        one.follow(Vec2::new(3.0, 1.0));
        assert!((one.height_at(Vec2::new(1.4, 0.3)) - was).abs() < 1e-6 && was != 0.0);
    }
}
