//! The plants up close, painted by brush strokes: grass, wheat with its ears and beards, leafy crops, wild flowers, dry
//! grass. Each is a card cut out by its alpha.

struct Canvas {
    n: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    /// A round dab, soft at its very edge (everything in parts of the picture: 0 to 1, up from the bottom).
    fn dab(&mut self, x: f32, y: f32, r: f32, c: [f32; 3]) {
        let n = self.n as f32;
        let (cx, cy, r) = (x * n, (1.0 - y) * n, (r * n).max(0.35));
        for j in ((cy - r - 1.0).floor().max(0.0) as usize)..((cy + r + 2.0).max(0.0) as usize).min(self.n) {
            for i in ((cx - r - 1.0).floor().max(0.0) as usize)..((cx + r + 2.0).max(0.0) as usize).min(self.n) {
                let d = ((i as f32 + 0.5 - cx).powi(2) + (j as f32 + 0.5 - cy).powi(2)).sqrt();
                let k = (r - d + 0.5).clamp(0.0, 1.0);
                if k > 0.0 {
                    let p = &mut self.px[j * self.n + i];
                    for ch in 0..3 {
                        p[ch] += (c[ch] - p[ch]) * if p[3] < 0.02 { 1.0 } else { k };
                    }
                    p[3] = p[3].max(k);
                }
            }
        }
    }

    /// A stroke along a bend from `a` past `b` to `c`, as wide as `wide` says (0 at its root, 1 at its tip).
    fn stroke(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], wide: impl Fn(f32) -> f32, color: impl Fn(f32) -> [f32; 3]) {
        let long = ((c[0] - a[0]).hypot(c[1] - a[1]) * self.n as f32 * 1.6).max(4.0) as usize;
        for s in 0..=long {
            let t = s as f32 / long as f32;
            let q = |k: usize| (1.0 - t) * (1.0 - t) * a[k] + 2.0 * t * (1.0 - t) * b[k] + t * t * c[k];
            self.dab(q(0), q(1), wide(t), color(t));
        }
    }

    /// Bytes, the clear parts filled with the plants' own colour (so nothing dark creeps in at their edges from afar).
    fn bytes(self) -> Vec<u8> {
        let (mut sum, mut many) = ([0f32; 3], 0f32);
        for p in self.px.iter().filter(|p| p[3] > 0.5) {
            for ch in 0..3 {
                sum[ch] += p[ch];
            }
            many += 1.0;
        }
        let mean = sum.map(|s| s / many.max(1.0));
        self.px.iter().flat_map(|p| { let c = if p[3] < 0.02 { mean } else { [p[0], p[1], p[2]] }; [c[0], c[1], c[2], p[3]].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8) }).collect()
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// 0 grass blades, 1 wheat, 2 a leafy crop, 3 grass with flowers, 4 dry golden grass; `colours`: root and tip.
pub fn picture(kind: usize, n: usize, colours: ([f32; 3], [f32; 3])) -> Vec<u8> {
    let mut c = Canvas { n, px: vec![[0.0; 4]; n * n] };
    let mut seed = 0xA11CEu64 + kind as u64 * 977;
    let mut rnd = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as f32) / (1u64 << 31) as f32 };
    let (dark, lite) = colours;
    let light = |k: f32| lite.map(|v| v * k);
    let grass = |c: &mut Canvas, rnd: &mut dyn FnMut() -> f32, many: usize, low: f32, high: f32, thick: f32| {
        for b in 0..many {
            // (the back ones first, darker; the front ones lit)
            let front = b as f32 / many as f32;
            let x = 0.06 + rnd() * 0.88;
            let tall = low + rnd() * (high - low);
            let lean = (rnd() - 0.5) * 0.34;
            let shade = 0.72 + 0.34 * front + (rnd() - 0.5) * 0.10;
            let w = thick * (0.75 + rnd() * 0.5);
            c.stroke([x, -0.01], [x + lean * 0.12, tall * 0.55], [(x + lean).clamp(0.02, 0.98), tall], |t| w * (1.0 - t * t * 0.94), |t| mix(dark, lite, t * 1.1).map(|v| v * shade));
        }
    };
    match kind {
        1 => {
            for b in 0..26 {
                let front = b as f32 / 26.0;
                let x = 0.07 + rnd() * 0.86;
                let tall = 0.55 + rnd() * 0.17;
                let lean = (rnd() - 0.5) * 0.16;
                let shade = 0.74 + 0.30 * front;
                let straw = |t: f32| mix(dark, mix(dark, lite, 0.72), t).map(|v| v * shade);
                let top = [(x + lean).clamp(0.05, 0.95), tall];
                c.stroke([x, -0.01], [x + lean * 0.2, tall * 0.6], top, |t| 0.0070 - 0.0022 * t, straw);
                // a long leaf or two, bending over
                for _ in 0..(rnd() * 2.4) as usize {
                    let (at, side, long) = (0.18 + rnd() * 0.36, if rnd() < 0.5 { -1.0 } else { 1.0 }, 0.09 + rnd() * 0.10);
                    let q = [x + lean * at * at, tall * at];
                    c.stroke(q, [q[0] + side * long * 0.5, q[1] + long * 1.1], [q[0] + side * long, q[1] + long * 0.45], |t| 0.0072 * (1.0 - t * 0.92) * (0.5 + t * 1.4).min(1.0), |t| mix(dark, lite, 0.25 + t * 0.4).map(|v| v * shade * 0.95));
                }
                // the ear nods over: kernels in pairs up its stem, each with its beard
                let nod = lean.signum() * (0.02 + rnd() * 0.05);
                let long = 0.150 + rnd() * 0.045;
                let ear = |t: f32| [top[0] + nod * t * t, top[1] + long * t * (1.0 - 0.12 * t)];
                const PAIRS: usize = 8;
                for k in 0..PAIRS {
                    let t = k as f32 / PAIRS as f32;
                    let q = ear(t);
                    let fat = 0.0098 * (1.0 - (t - 0.38).abs() * 0.95);
                    for s in [-1.0f32, 1.0] {
                        let tip = [q[0] + s * 0.030 + nod * 0.4, q[1] + 0.115 + 0.03 * (1.0 - t)];
                        c.stroke([q[0] + s * fat, q[1] + 0.012], [q[0] + s * 0.018, q[1] + 0.06], tip, |t| 0.0024 * (1.0 - t * 0.5), |_| light(1.06 * shade));
                    }
                    for s in [-1.0f32, 1.0] {
                        let warm = [lite[0] * 1.04, lite[1] * 0.93, lite[2] * 0.72];
                        c.stroke([q[0] + s * fat * 0.35, q[1]], [q[0] + s * fat * 1.35, q[1] + 0.012], [q[0] + s * fat * 0.9, q[1] + 0.028], |t| fat * (1.0 - (t - 0.4).abs() * 1.25), |t| mix(warm.map(|v| v * 0.74), warm, 0.2 + t * 1.2 + if s < 0.0 { 0.2 } else { -0.15 }).map(|v| v * shade));
                    }
                }
            }
        }
        2 => {
            // broad leaves out from the plants' middles, a light rib down each
            for b in 0..34 {
                let front = b as f32 / 34.0;
                let x = [0.22, 0.52, 0.80][b % 3] + (rnd() - 0.5) * 0.10;
                let side = (rnd() - 0.5) * 0.62;
                let tall = (0.34 + rnd() * 0.42) * (1.0 - side.abs() * 0.7);
                let (mid, tip) = ([x + side * 0.35, tall * 0.95], [(x + side).clamp(0.03, 0.97), tall * (0.70 + rnd() * 0.3)]);
                let w = 0.034 + rnd() * 0.018;
                let shade = 0.70 + 0.36 * front;
                let leaf = |t: f32| w * (t * 3.0).min(1.0).powf(0.7) * (1.0 - t).max(0.0).powf(0.55) + 0.004;
                c.stroke([x, -0.01], mid, tip, leaf, |t| mix(dark, lite, 0.25 + t * 0.8).map(|v| v * shade));
                c.stroke([x, -0.01], mid, tip, |t| 0.0042 * (1.0 - t * 0.8), |t| mix(dark, lite, 0.75 + t * 0.5).map(|v| v * shade * 1.12));
            }
        }
        3 => {
            grass(&mut c, &mut rnd, 62, 0.34, 0.74, 0.0085);
            for b in 0..15 {
                let (x, tall, lean) = (0.09 + rnd() * 0.82, 0.60 + rnd() * 0.30, (rnd() - 0.5) * 0.12);
                let at = [(x + lean).clamp(0.08, 0.92), tall];
                c.stroke([x, 0.1], [x + lean * 0.2, tall * 0.6], at, |_| 0.0042, |t| mix(dark, lite, 0.3 + t * 0.5));
                let col = [[0.98, 0.97, 0.94], [0.98, 0.84, 0.34], [0.72, 0.58, 0.96], [0.98, 0.56, 0.70], [0.55, 0.70, 0.98]][b % 5];
                let (r, turn, flat) = (0.030 + rnd() * 0.012, rnd() * 6.28, 0.62 + rnd() * 0.38);
                for p in 0..5 {
                    let a = turn + p as f32 * std::f32::consts::TAU / 5.0;
                    let (dx, dy) = (a.cos(), a.sin() * flat);
                    c.stroke(at, [at[0] + dx * r * 0.6, at[1] + dy * r * 0.6], [at[0] + dx * r, at[1] + dy * r], |t| r * (0.16 + 0.34 * (t * 3.1).sin().max(0.0)), |t| mix(col.map(|v| v * 0.80), col, 0.25 + t * 1.2));
                }
                c.dab(at[0], at[1], r * 0.24, if b % 5 == 1 { [0.72, 0.42, 0.12] } else { [0.99, 0.80, 0.26] });
            }
        }
        4 => {
            grass(&mut c, &mut rnd, 46, 0.40, 0.80, 0.0070);
            // seed heads, thin and feathery
            for _ in 0..16 {
                let (x, tall, lean) = (0.08 + rnd() * 0.84, 0.70 + rnd() * 0.16, (rnd() - 0.5) * 0.20);
                let at = [(x + lean).clamp(0.06, 0.94), tall];
                c.stroke([x, 0.0], [x + lean * 0.2, tall * 0.6], at, |_| 0.0034, |t| mix(dark, lite, t));
                for k in 0..6 {
                    let y = tall + k as f32 * 0.017;
                    for s in [-1.0f32, 1.0] {
                        c.stroke([at[0] + lean * 0.05 * k as f32, y], [at[0] + s * 0.010, y + 0.012], [at[0] + s * 0.013 * (1.0 - k as f32 * 0.1), y + 0.026], |t| 0.0042 * (1.0 - t * 0.7), |_| light(1.05));
                    }
                }
            }
        }
        _ => grass(&mut c, &mut rnd, 74, 0.42, 0.94, 0.0092),
    }
    c.bytes()
}
