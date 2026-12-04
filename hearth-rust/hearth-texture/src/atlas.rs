//! Texture atlases (O3DE's TextureAtlas gem): many small pictures (icons, HUD parts, particle frames) packed into one
//! texture, so a screen full of them is one texture on the graphics card; each picture is found again by its name
//! as a rectangle (pixels) or a uv box. Each picture gets a border copied from its own edge pixels, so smooth
//! filtering and smaller mipmaps never bleed a neighbour in.

/// A picture to pack: RGBA, 8 bits a channel, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Where a picture went: x, y, width, height in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub rect: [u32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Atlas {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub places: Vec<Place>,
}

/// The border round each picture, in pixels.
pub const BORDER: u32 = 2;

impl Atlas {
    /// Packs the pictures (tallest first, in rows) into the smallest square-ish power-of-two texture they fit, no
    /// bigger than `max` a side.
    pub fn pack(pictures: &[Picture], max: u32) -> Result<Atlas, String> {
        for p in pictures {
            if p.width == 0 || p.height == 0 || p.rgba.len() != (p.width * p.height * 4) as usize {
                return Err(format!("\"{}\" isn't a whole picture ({} x {} with {} bytes)", p.name, p.width, p.height, p.rgba.len()));
            }
        }
        let mut seen = std::collections::HashSet::new();
        if let Some(p) = pictures.iter().find(|p| !seen.insert(p.name.as_str())) {
            return Err(format!("two pictures are called \"{}\"", p.name));
        }
        let mut order: Vec<usize> = (0..pictures.len()).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(pictures[i].height), std::cmp::Reverse(pictures[i].width), i));
        let (mut w, mut h) = (64u32, 64u32);
        loop {
            if let Some(rects) = shelves(pictures, &order, w, h) {
                let mut rgba = vec![0u8; (w * h * 4) as usize];
                let mut places = Vec::with_capacity(pictures.len());
                for (i, p) in pictures.iter().enumerate() {
                    let [x, y] = rects[i];
                    blit(&mut rgba, w, p, x, y);
                    places.push(Place { name: p.name.clone(), rect: [x, y, p.width, p.height] });
                }
                return Ok(Atlas { width: w, height: h, rgba, places });
            }
            if w >= max && h >= max {
                return Err(format!("the pictures don't fit in {max} x {max}"));
            }
            if w <= h {
                w = (w * 2).min(max);
            } else {
                h = (h * 2).min(max);
            }
        }
    }

    /// A picture's place in pixels.
    pub fn rect(&self, name: &str) -> Option<[u32; 4]> {
        self.places.iter().find(|p| p.name == name).map(|p| p.rect)
    }

    /// A picture's uv box (left, top, right, bottom; 0 to 1 across the atlas).
    pub fn uv(&self, name: &str) -> Option<[f32; 4]> {
        let [x, y, w, h] = self.rect(name)?;
        let (aw, ah) = (self.width as f32, self.height as f32);
        Some([x as f32 / aw, y as f32 / ah, (x + w) as f32 / aw, (y + h) as f32 / ah])
    }

    /// The places as text (one line each: `name x y width height`), to keep next to the atlas picture.
    pub fn index(&self) -> String {
        self.places.iter().map(|p| format!("{} {} {} {} {}\n", p.name, p.rect[0], p.rect[1], p.rect[2], p.rect[3])).collect()
    }

    /// Reads `index` text back into places (for an atlas picture loaded from a file).
    pub fn read_index(text: &str) -> Result<Vec<Place>, String> {
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let parts: Vec<&str> = l.rsplitn(5, ' ').collect();
                let [h, w, y, x, name] = parts.as_slice() else { return Err(format!("not a place: \"{l}\"")) };
                let n = |s: &str| s.parse::<u32>().map_err(|_| format!("not a number in \"{l}\""));
                Ok(Place { name: name.to_string(), rect: [n(x)?, n(y)?, n(w)?, n(h)?] })
            })
            .collect()
    }
}

/// Rows of pictures, tallest first; each picture's top-left inside its border. None when they don't fit.
fn shelves(pictures: &[Picture], order: &[usize], w: u32, h: u32) -> Option<Vec<[u32; 2]>> {
    let mut at = vec![[0u32; 2]; pictures.len()];
    let (mut x, mut y, mut row) = (0u32, 0u32, 0u32);
    for &i in order {
        let (pw, ph) = (pictures[i].width + BORDER * 2, pictures[i].height + BORDER * 2);
        if pw > w {
            return None;
        }
        if x + pw > w {
            x = 0;
            y += row;
            row = 0;
        }
        if y + ph > h {
            return None;
        }
        at[i] = [x + BORDER, y + BORDER];
        x += pw;
        row = row.max(ph);
    }
    Some(at)
}

/// Copies a picture in, and its edge pixels out into its border.
fn blit(rgba: &mut [u8], aw: u32, p: &Picture, x: u32, y: u32) {
    let b = BORDER as i64;
    for dy in -b..(p.height as i64 + b) {
        for dx in -b..(p.width as i64 + b) {
            let sx = dx.clamp(0, p.width as i64 - 1) as u32;
            let sy = dy.clamp(0, p.height as i64 - 1) as u32;
            let (tx, ty) = ((x as i64 + dx) as u32, (y as i64 + dy) as u32);
            let s = ((sy * p.width + sx) * 4) as usize;
            let t = ((ty * aw + tx) * 4) as usize;
            rgba[t..t + 4].copy_from_slice(&p.rgba[s..s + 4]);
        }
    }
}
