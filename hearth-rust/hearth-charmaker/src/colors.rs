//! Colours for a base model: skin, hair, eyes, brows and clothes, repainted into the base's own pictures so their
//! painted shading, highlights and blush stay (a tint keeps each pixel's light and dark, only its colour changes).

use hearth_assets::ModelFile;

/// Colours to give (linear-ish 0..1 RGB); none keeps the base's.
#[derive(Clone, Debug, Default)]
pub struct Colors {
    pub skin: Option<[f32; 3]>,
    pub hair: Option<[f32; 3]>,
    pub eyes: Option<[f32; 3]>,
    pub brows: Option<[f32; 3]>,
    pub top: Option<[f32; 3]>,
    pub bottom: Option<[f32; 3]>,
    pub shoes: Option<[f32; 3]>,
}

/// The presets by name, in the creator's order.
pub const PRESETS: &[&str] = &["silver", "crimson", "midnight", "blonde", "tan", "pink"];

impl Colors {
    pub fn preset(name: &str) -> Colors {
        let c = |r: u8, g: u8, b: u8| Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]);
        match name {
            "silver" => Colors { hair: c(214, 216, 228), eyes: c(200, 40, 60), brows: c(170, 170, 185), top: c(40, 42, 60), bottom: c(30, 30, 40), ..Default::default() },
            "crimson" => Colors { hair: c(170, 30, 45), eyes: c(230, 170, 40), top: c(245, 240, 230), bottom: c(120, 25, 35), ..Default::default() },
            "midnight" => Colors { hair: c(35, 38, 70), eyes: c(70, 140, 230), skin: c(255, 226, 214), top: c(90, 70, 140), ..Default::default() },
            "blonde" => Colors { hair: c(250, 215, 130), eyes: c(60, 170, 120), top: c(70, 120, 200), bottom: c(240, 240, 240), ..Default::default() },
            "tan" => Colors { skin: c(205, 150, 112), hair: c(30, 25, 25), eyes: c(150, 90, 40), top: c(230, 120, 40), ..Default::default() },
            "pink" => Colors { hair: c(250, 150, 190), eyes: c(140, 90, 220), top: c(255, 255, 255), bottom: c(250, 150, 190), ..Default::default() },
            _ => Colors::default(),
        }
    }

    /// Every colour by name, in the creator's order.
    pub fn slots(&mut self) -> [(&'static str, &mut Option<[f32; 3]>); 7] {
        [("hair", &mut self.hair), ("eyes", &mut self.eyes), ("brows", &mut self.brows), ("skin", &mut self.skin), ("top", &mut self.top), ("bottom", &mut self.bottom), ("shoes", &mut self.shoes)]
    }

    /// As the creator saves them: "hair=#d6d8e4,eyes=#c8283c" (only the colours changed).
    pub fn to_spec(&self) -> String {
        let mut me = self.clone();
        me.slots()
            .into_iter()
            .filter_map(|(k, v)| v.map(|c| format!("{k}=#{:02x}{:02x}{:02x}", (c[0].clamp(0.0, 1.0) * 255.0).round() as u8, (c[1].clamp(0.0, 1.0) * 255.0).round() as u8, (c[2].clamp(0.0, 1.0) * 255.0).round() as u8)))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// A preset and any colours: "silver,eyes=#3c8ce6" (a preset's name alone is fine too).
    pub fn from_spec(spec: &str) -> Colors {
        let mut parts = spec.split(',').map(str::trim).filter(|p| !p.is_empty());
        let mut c = match parts.clone().next() {
            Some(first) if !first.contains('=') => {
                parts.next();
                Colors::preset(first)
            }
            _ => Colors::default(),
        };
        for p in parts {
            let Some((k, v)) = p.split_once('=') else { continue };
            let hex = v.trim().trim_start_matches('#');
            if hex.len() != 6 {
                continue;
            }
            let Ok(n) = u32::from_str_radix(hex, 16) else { continue };
            let rgb = [((n >> 16) & 255) as f32 / 255.0, ((n >> 8) & 255) as f32 / 255.0, (n & 255) as f32 / 255.0];
            if let Some((_, slot)) = c.slots().into_iter().find(|(n, _)| *n == k.trim()) {
                *slot = Some(rgb);
            }
        }
        c
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum How {
    /// Keep the picture's light and dark, change its colour (hair, eyes, clothes).
    Tint,
    /// Shift the whole colour by the ratio to the base's average (skin: blush and shading keep their warmth).
    Ratio,
}

/// Repaints the model's pictures by what each material is (by VRoid's material names, or plain words).
pub fn apply(file: &mut ModelFile, c: &Colors) {
    let mut jobs: Vec<(usize, [f32; 3], How)> = Vec::new();
    for m in &file.materials {
        let n = m.name.to_ascii_lowercase();
        let pick = if n.contains("iris") {
            c.eyes.map(|t| (t, How::Tint))
        } else if n.contains("brow") {
            c.brows.or(c.hair).map(|t| (t, How::Tint))
        } else if n.contains("hair") {
            c.hair.map(|t| (t, How::Tint))
        } else if n.contains("skin") {
            c.skin.map(|t| (t, How::Ratio))
        } else if n.contains("top") || n.contains("onepiece") || n.contains("dress") {
            c.top.map(|t| (t, How::Tint))
        } else if n.contains("bottom") {
            c.bottom.map(|t| (t, How::Tint))
        } else if n.contains("shoe") {
            c.shoes.map(|t| (t, How::Tint))
        } else {
            None
        };
        if let (Some((t, how)), Some(tex)) = (pick, m.texture) {
            if !jobs.iter().any(|(i, _, _)| *i == tex) {
                jobs.push((tex, t, how));
            }
        }
    }
    for (tex, target, how) in jobs {
        let Some(img) = file.images.get_mut(tex) else { continue };
        let Some(avg) = repaint(&mut img.rgba, target, how) else { continue };
        // the anime shadow colour follows: a toon material's shade is moved the way its picture was
        let tl = target.map(|v| to_lin((v.clamp(0.0, 1.0) * 255.0) as u8));
        for m in file.materials.iter_mut().filter(|m| m.texture == Some(tex)) {
            let Some(toon) = m.toon.as_mut() else { continue };
            let sl = toon.shade.map(|v| to_lin((v.clamp(0.0, 1.0) * 255.0) as u8));
            let moved: [f32; 3] = match how {
                How::Ratio => [0, 1, 2].map(|k| sl[k] * tl[k] / avg[k].max(1.0e-4)),
                // the shade keeps how much darker it was than the picture, in the new colour
                How::Tint => {
                    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    let r = (luma(sl) / luma(avg).max(1.0e-4)).clamp(0.25, 0.9);
                    tl.map(|t| t * r)
                }
            };
            toon.shade = moved.map(|v| to_srgb(v) as f32 / 255.0);
        }
    }
}

pub(crate) fn to_lin(v: u8) -> f32 {
    let s = v as f32 / 255.0;
    if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
}

pub(crate) fn to_srgb(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let s = if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// Repaints a picture; gives the picture's average colour before (linear), if it had any painted pixels.
pub(crate) fn repaint(px: &mut [u8], target_srgb: [f32; 3], how: How) -> Option<[f32; 3]> {
    let target = target_srgb.map(|v| to_lin((v.clamp(0.0, 1.0) * 255.0) as u8));
    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    // the picture's average colour where it's painted
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for p in px.chunks(4) {
        if p[3] > 128 {
            for k in 0..3 {
                sum[k] += to_lin(p[k]);
            }
            n += 1.0;
        }
    }
    if n < 1.0 {
        return None;
    }
    let avg = sum.map(|s| s / n);
    // skin: matched by its lit colour (the brightest third of the picture), so the colour picked is the skin's
    // colour in the light, not dragged down by painted shading
    let avg = if how == How::Ratio {
        let mut lumas: Vec<f32> = px.chunks(4).filter(|p| p[3] > 128).map(|p| 0.2126 * to_lin(p[0]) + 0.7152 * to_lin(p[1]) + 0.0722 * to_lin(p[2])).collect();
        lumas.sort_by(|a, b| a.total_cmp(b));
        let cut = lumas[(lumas.len() * 2 / 3).min(lumas.len() - 1)];
        let (mut b, mut m) = ([0.0f32; 3], 0.0f32);
        for p in px.chunks(4).filter(|p| p[3] > 128) {
            let c = [to_lin(p[0]), to_lin(p[1]), to_lin(p[2])];
            if 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] >= cut {
                for k in 0..3 {
                    b[k] += c[k];
                }
                m += 1.0;
            }
        }
        if m > 0.0 { b.map(|v| v / m) } else { avg }
    } else {
        avg
    };
    let avg_l = luma(avg).max(1.0e-4);
    let target_l = luma(target).max(1.0e-4);
    for p in px.chunks_mut(4) {
        if p[3] == 0 {
            continue;
        }
        let c = [to_lin(p[0]), to_lin(p[1]), to_lin(p[2])];
        let out = match how {
            How::Ratio => [0, 1, 2].map(|k| c[k] * target[k] / avg[k].max(1.0e-4)),
            How::Tint => {
                // this pixel's light against the picture's average, on the new colour; brighter than the colour
                // reaches toward white (highlights), darker keeps the colour's hue
                let r = luma(c) / avg_l;
                let base = target.map(|t| t * r);
                let over = (target_l * r - 1.0).max(0.0) / target_l.max(0.05);
                base.map(|b| b + (1.0 - b).max(0.0) * over.min(1.0) * 0.8)
            }
        };
        for k in 0..3 {
            p[k] = to_srgb(out[k]);
        }
    }
    Some(avg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_save_and_load() {
        let mut c = Colors::preset("silver");
        c.eyes = Some([60.0 / 255.0, 140.0 / 255.0, 230.0 / 255.0]);
        let back = Colors::from_spec(&c.to_spec());
        assert_eq!(back.to_spec(), c.to_spec());
        assert!(Colors::from_spec("crimson").hair.is_some());
    }
}
