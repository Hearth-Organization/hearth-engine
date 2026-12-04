//! BC6H: HDR colour (brighter than white: skies, lamps, light probes) in 16 bytes per 4x4 block, unsigned. This
//! encoder writes mode 11 (one line of colours, 10-bit endpoints, sixteen steps), fitted along the block's main
//! direction in a log-like space and refined; any BC6H reader decodes it. O3DE's image processor used BC6UH for
//! skyboxes and other HDR pictures.

#![allow(clippy::needless_range_loop)] // small fixed-size channel loops read best with indexes

const W4: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// A float as the unsigned 16-bit half the format stores (negatives and NaN as 0, too big as the largest).
pub fn to_half(f: f32) -> u16 {
    if f.is_nan() || f <= 0.0 {
        return 0;
    }
    let bits = f.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    if exp >= 31 {
        return 0x7bff;
    }
    if exp <= 0 {
        // Too small for a normal half: a subnormal one (or 0).
        let m = (bits & 0x7f_ffff) | 0x80_0000;
        let shift = 14 - exp;
        if shift > 24 {
            return 0;
        }
        return ((m + (1 << (shift - 1))) >> shift) as u16;
    }
    let m = bits & 0x7f_ffff;
    let h = ((exp as u32) << 10) | (m >> 13);
    // Round to nearest.
    (h + ((m >> 12) & 1)).min(0x7bff) as u16
}

fn unquantize(q: i32) -> i32 {
    // Unsigned, 10 bits (BC6H's unquantize for UF16).
    if q == 0 {
        0
    } else if q == 1023 {
        0xffff
    } else {
        ((q << 16) + 0x8000) >> 10
    }
}

/// What the reader makes of an interpolated value: the half's bits.
fn finish(u: i32) -> i32 {
    (u * 31) >> 6
}

/// Each pixel's three halves as unquantized-space numbers (what endpoints and steps are fitted in).
fn space(h: u16) -> f32 {
    h as f32 * 64.0 / 31.0
}

type Px = [f32; 3];

fn err(target: &[u16; 3], got: [i32; 3]) -> f32 {
    // Compared as halves' bits: close to comparing logarithms, so dark and bright parts count alike.
    (0..3).map(|c| ((target[c] as i32 - got[c]) as f32).powi(2)).sum()
}

fn best_q(v: f32) -> i32 {
    let guess = ((v.max(0.0) * 1023.0 / 65535.0).round() as i32).clamp(0, 1023);
    (guess.saturating_sub(2).max(0)..=(guess + 2).min(1023)).min_by_key(|&q| (unquantize(q) - v as i32).abs()).unwrap_or(guess)
}

fn evaluate(px: &[[u16; 3]; 16], q0: [i32; 3], q1: [i32; 3]) -> ([u32; 16], f32) {
    let (u0, u1) = (q0.map(unquantize), q1.map(unquantize));
    let pal: Vec<[i32; 3]> = W4.iter().map(|w| [0, 1, 2].map(|c| finish((u0[c] * (64 - w) + u1[c] * w + 32) >> 6))).collect();
    let mut idx = [0u32; 16];
    let mut total = 0.0;
    for (i, p) in px.iter().enumerate() {
        let (k, e) = pal.iter().enumerate().map(|(k, c)| (k, err(p, *c))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
        idx[i] = k as u32;
        total += e;
    }
    (idx, total)
}

fn refit(px: &[Px; 16], idx: &[u32; 16]) -> Option<(Px, Px)> {
    let (mut aa, mut bb, mut ab) = (0f32, 0f32, 0f32);
    let (mut ax, mut bx) = ([0f32; 3], [0f32; 3]);
    for (p, &i) in px.iter().zip(idx) {
        let w = W4[i as usize] as f32 / 64.0;
        let (a, b) = (1.0 - w, w);
        aa += a * a;
        bb += b * b;
        ab += a * b;
        for c in 0..3 {
            ax[c] += a * p[c];
            bx[c] += b * p[c];
        }
    }
    let det = aa * bb - ab * ab;
    if det.abs() < 1e-6 {
        return None;
    }
    Some(([0, 1, 2].map(|c| (bb * ax[c] - ab * bx[c]) / det), [0, 1, 2].map(|c| (aa * bx[c] - ab * ax[c]) / det)))
}

/// One 4x4 block of RGB floats (row by row, linear light) to 16 bytes.
pub fn encode_block(rgb: &[[f32; 3]; 16]) -> [u8; 16] {
    let halves: [[u16; 3]; 16] = rgb.map(|p| p.map(to_half));
    let px: [Px; 16] = halves.map(|h| h.map(space));
    let mean = [0, 1, 2].map(|c| px.iter().map(|p| p[c]).sum::<f32>() / 16.0);
    // The main direction (power iteration on the spread).
    let mut cov = [[0f32; 3]; 3];
    for p in &px {
        let d = [p[0] - mean[0], p[1] - mean[1], p[2] - mean[2]];
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += d[i] * d[j];
            }
        }
    }
    let mut dir = [1.0f32; 3];
    for _ in 0..8 {
        let n = [0, 1, 2].map(|i| (0..3).map(|j| cov[i][j] * dir[j]).sum::<f32>());
        let len = n.iter().map(|x| x * x).sum::<f32>().sqrt();
        if len < 1e-6 {
            dir = [0.0; 3];
            break;
        }
        dir = n.map(|x| x / len);
    }
    let (mut lo, mut hi) = (0f32, 0f32);
    for p in &px {
        let t: f32 = (0..3).map(|c| (p[c] - mean[c]) * dir[c]).sum();
        lo = lo.min(t);
        hi = hi.max(t);
    }
    let ends = |a: Px, b: Px| ([0, 1, 2].map(|c| best_q(a[c])), [0, 1, 2].map(|c| best_q(b[c])));
    let (mut q0, mut q1) = ends([0, 1, 2].map(|c| mean[c] + dir[c] * lo), [0, 1, 2].map(|c| mean[c] + dir[c] * hi));
    let (mut idx, mut total) = evaluate(&halves, q0, q1);
    for _ in 0..3 {
        let Some((a, b)) = refit(&px, &idx) else { break };
        let (n0, n1) = ends(a, b);
        let (ni, nt) = evaluate(&halves, n0, n1);
        if nt < total {
            (q0, q1, idx, total) = (n0, n1, ni, nt);
        } else {
            break;
        }
    }
    if idx[0] >= 8 {
        std::mem::swap(&mut q0, &mut q1);
        idx = idx.map(|i| 15 - i);
    }
    let mut data = [0u8; 16];
    let mut at = 0usize;
    let mut put = |value: u32, count: usize| {
        for i in 0..count {
            if value >> i & 1 == 1 {
                data[at / 8] |= 1 << (at % 8);
            }
            at += 1;
        }
    };
    put(0b00011, 5);
    for q in [q0, q1] {
        for c in q {
            put(c as u32, 10);
        }
    }
    for (i, &k) in idx.iter().enumerate() {
        put(k, if i == 0 { 3 } else { 4 });
    }
    data
}

/// A whole picture of RGB floats (tightly packed, three a pixel; any size, edges padded).
pub fn compress(rgb: &[f32], width: usize, height: usize) -> Vec<u8> {
    let (bw, bh) = (width.div_ceil(4), height.div_ceil(4));
    let mut out = Vec::with_capacity(bw * bh * 16);
    for by in 0..bh {
        for bx in 0..bw {
            let mut block = [[0f32; 3]; 16];
            for (i, p) in block.iter_mut().enumerate() {
                let (x, y) = ((bx * 4 + i % 4).min(width - 1), (by * 4 + i / 4).min(height - 1));
                let k = (y * width + x) * 3;
                p.copy_from_slice(&rgb[k..k + 3]);
            }
            out.extend_from_slice(&encode_block(&block));
        }
    }
    out
}

/// Decodes unsigned BC6H to RGB floats (three a pixel).
pub fn decompress(data: &[u8], width: usize, height: usize) -> Vec<f32> {
    let (bw, bh) = (width.div_ceil(4), height.div_ceil(4));
    let mut out = vec![0f32; width * height * 3];
    let mut block = [0f32; 48];
    for by in 0..bh {
        for bx in 0..bw {
            let k = (by * bw + bx) * 16;
            let Some(b) = data.get(k..k + 16) else { return out };
            bcdec_rs::bc6h_float(b, &mut block, 12, false);
            for i in 0..16 {
                let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                if x < width && y < height {
                    out[(y * width + x) * 3..(y * width + x) * 3 + 3].copy_from_slice(&block[i * 3..i * 3 + 3]);
                }
            }
        }
    }
    out
}
