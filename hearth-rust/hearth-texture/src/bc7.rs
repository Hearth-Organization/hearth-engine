//! BC7: colour and alpha in 16 bytes per 4x4 block, much closer to the picture than BC1 or BC3 (O3DE's image
//! processor used it for albedo with opacity and for packed masks). This encoder writes BC7's mode 6 (one line
//! of colours through RGBA space, 7-bit endpoints with a shared low bit each, sixteen steps along the line),
//! fitted by the block's main direction of change and then refined by least squares. Any BC7 reader decodes it.

#![allow(clippy::needless_range_loop)] // small fixed-size channel loops read best with indexes

/// BC7's sixteen-step interpolation weights (out of 64).
const W4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

struct Bits {
    data: [u8; 16],
    at: usize,
}

impl Bits {
    fn put(&mut self, value: u32, count: usize) {
        for i in 0..count {
            if value >> i & 1 == 1 {
                self.data[self.at / 8] |= 1 << (self.at % 8);
            }
            self.at += 1;
        }
    }
}

type Px = [f32; 4];

fn dist(a: &Px, b: &Px) -> f32 {
    (0..4).map(|c| (a[c] - b[c]) * (a[c] - b[c])).sum()
}

/// An endpoint as stored: 7 bits a channel and a shared low bit, the closest to `v` of the two low bits.
fn quantize(v: &Px) -> ([u32; 4], u32) {
    let mut best = ([0u32; 4], 0u32, f32::MAX);
    for p in 0..2u32 {
        let q = v.map(|x| (((x - p as f32) / 2.0).round()).clamp(0.0, 127.0) as u32);
        let e: f32 = (0..4).map(|c| ((q[c] << 1 | p) as f32 - v[c]).powi(2)).sum();
        if e < best.2 {
            best = (q, p, e);
        }
    }
    (best.0, best.1)
}

fn expand(q: &[u32; 4], p: u32) -> [u32; 4] {
    q.map(|c| c << 1 | p)
}

fn palette(e0: &[u32; 4], e1: &[u32; 4]) -> [Px; 16] {
    let mut out = [[0.0; 4]; 16];
    for (i, w) in W4.iter().enumerate() {
        for c in 0..4 {
            out[i][c] = (((64 - w) * e0[c] + w * e1[c] + 32) >> 6) as f32;
        }
    }
    out
}

/// The best step for each pixel, and the block's total error.
fn fit(px: &[Px; 16], pal: &[Px; 16]) -> ([u32; 16], f32) {
    let mut idx = [0u32; 16];
    let mut total = 0.0;
    for (i, p) in px.iter().enumerate() {
        let (k, e) = pal.iter().enumerate().map(|(k, c)| (k, dist(p, c))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
        idx[i] = k as u32;
        total += e;
    }
    (idx, total)
}

/// The block's main direction of change through RGBA (power iteration on its spread).
fn axis(px: &[Px; 16], mean: &Px) -> Px {
    let mut cov = [[0f32; 4]; 4];
    for p in px {
        let d = [p[0] - mean[0], p[1] - mean[1], p[2] - mean[2], p[3] - mean[3]];
        for i in 0..4 {
            for j in 0..4 {
                cov[i][j] += d[i] * d[j];
            }
        }
    }
    let mut v = [1.0f32, 1.0, 1.0, 1.0];
    for _ in 0..8 {
        let n = [0, 1, 2, 3].map(|i| (0..4).map(|j| cov[i][j] * v[j]).sum::<f32>());
        let len = n.iter().map(|x| x * x).sum::<f32>().sqrt();
        if len < 1e-6 {
            return [0.0; 4];
        }
        v = n.map(|x| x / len);
    }
    v
}

/// Endpoints fitted to the pixels' steps by least squares.
fn refit(px: &[Px; 16], idx: &[u32; 16]) -> Option<(Px, Px)> {
    let (mut aa, mut bb, mut ab) = (0f32, 0f32, 0f32);
    let (mut ax, mut bx) = ([0f32; 4], [0f32; 4]);
    for (p, &i) in px.iter().zip(idx) {
        let w = W4[i as usize] as f32 / 64.0;
        let (a, b) = (1.0 - w, w);
        aa += a * a;
        bb += b * b;
        ab += a * b;
        for c in 0..4 {
            ax[c] += a * p[c];
            bx[c] += b * p[c];
        }
    }
    let det = aa * bb - ab * ab;
    if det.abs() < 1e-6 {
        return None;
    }
    let e0 = [0, 1, 2, 3].map(|c| ((bb * ax[c] - ab * bx[c]) / det).clamp(0.0, 255.0));
    let e1 = [0, 1, 2, 3].map(|c| ((aa * bx[c] - ab * ax[c]) / det).clamp(0.0, 255.0));
    Some((e0, e1))
}

fn try_endpoints(px: &[Px; 16], a: &Px, b: &Px) -> ([u32; 4], u32, [u32; 4], u32, [u32; 16], f32) {
    let (q0, p0) = quantize(a);
    let (q1, p1) = quantize(b);
    let pal = palette(&expand(&q0, p0), &expand(&q1, p1));
    let (idx, err) = fit(px, &pal);
    (q0, p0, q1, p1, idx, err)
}

/// One 4x4 block of RGBA8 (row by row) to 16 bytes.
pub fn encode_block(rgba: &[[u8; 4]; 16]) -> [u8; 16] {
    let px: [Px; 16] = rgba.map(|p| p.map(|c| c as f32));
    let mean = [0, 1, 2, 3].map(|c| px.iter().map(|p| p[c]).sum::<f32>() / 16.0);
    let dir = axis(&px, &mean);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in &px {
        let t: f32 = (0..4).map(|c| (p[c] - mean[c]) * dir[c]).sum();
        lo = lo.min(t);
        hi = hi.max(t);
    }
    if lo > hi {
        (lo, hi) = (0.0, 0.0);
    }
    let a = [0, 1, 2, 3].map(|c| (mean[c] + dir[c] * lo).clamp(0.0, 255.0));
    let b = [0, 1, 2, 3].map(|c| (mean[c] + dir[c] * hi).clamp(0.0, 255.0));
    let mut best = try_endpoints(&px, &a, &b);
    // A few rounds of fitting the endpoints to the steps the pixels chose.
    for _ in 0..3 {
        let Some((a, b)) = refit(&px, &best.4) else { break };
        let t = try_endpoints(&px, &a, &b);
        if t.5 < best.5 {
            best = t;
        } else {
            break;
        }
    }
    let (mut q0, mut p0, mut q1, mut p1, mut idx, _) = best;
    // The first pixel's step must have its top bit clear: swap the ends (and flip every step) if not.
    if idx[0] >= 8 {
        std::mem::swap(&mut q0, &mut q1);
        std::mem::swap(&mut p0, &mut p1);
        idx = idx.map(|i| 15 - i);
    }
    let mut bits = Bits { data: [0; 16], at: 0 };
    bits.put(1 << 6, 7);
    for c in 0..4 {
        bits.put(q0[c], 7);
        bits.put(q1[c], 7);
    }
    bits.put(p0, 1);
    bits.put(p1, 1);
    for (i, &k) in idx.iter().enumerate() {
        bits.put(k, if i == 0 { 3 } else { 4 });
    }
    debug_assert_eq!(bits.at, 128);
    bits.data
}

/// A whole picture (tightly packed RGBA8, any size: the edges are padded by repeating the last pixels).
pub fn compress(rgba8: &[u8], width: usize, height: usize) -> Vec<u8> {
    let (bw, bh) = (width.div_ceil(4), height.div_ceil(4));
    let mut out = Vec::with_capacity(bw * bh * 16);
    for by in 0..bh {
        for bx in 0..bw {
            let mut block = [[0u8; 4]; 16];
            for (i, p) in block.iter_mut().enumerate() {
                let (x, y) = ((bx * 4 + i % 4).min(width - 1), (by * 4 + i / 4).min(height - 1));
                let k = (y * width + x) * 4;
                p.copy_from_slice(&rgba8[k..k + 4]);
            }
            out.extend_from_slice(&encode_block(&block));
        }
    }
    out
}

/// Decodes BC7 (any mode) to tightly packed RGBA8.
pub fn decompress(data: &[u8], width: usize, height: usize) -> Vec<u8> {
    let (bw, bh) = (width.div_ceil(4), height.div_ceil(4));
    let mut out = vec![0u8; width * height * 4];
    let mut block = [0u8; 64];
    for by in 0..bh {
        for bx in 0..bw {
            let k = (by * bw + bx) * 16;
            let Some(b) = data.get(k..k + 16) else { return out };
            bcdec_rs::bc7(b, &mut block, 16);
            for i in 0..16 {
                let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                if x < width && y < height {
                    out[(y * width + x) * 4..(y * width + x) * 4 + 4].copy_from_slice(&block[i * 4..i * 4 + 4]);
                }
            }
        }
    }
    out
}
