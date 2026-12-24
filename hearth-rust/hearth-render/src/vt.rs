//! Virtual texturing (streaming huge ground pictures, Atom's virtual texturing for terrain): a ground picture far too
//! big for the graphics card (a 65,536 x 65,536 survey of a 50-mile line) is cut into 128 x 128 pages at every size
//! (mip). Only the pages the camera needs right now (sharp ones close by, blurry ones far off) are on the card, in a
//! cache of page slots; a page table says, for every page of the full picture, which slot holds it or the best
//! blurrier page there is so far. Pages load on other threads and come in a few a frame; the ground never waits.
//!
//! The pages come from a `PageSource`: a folder of page files (`<mip>/<x>_<y>.png`, made from a huge picture by
//! `cut_into_pages`), or anything else that can make them (a procedural ground).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use glam::Vec2;

/// A page's size (texels), and the cache's size in pages across (32 x 32 = 1,024 pages, a 4096 x 4096 texture).
pub const PAGE: u32 = 128;
pub const CACHE_PAGES: u32 = 32;
/// Pages loaded in at most per frame.
pub const UPLOADS_PER_FRAME: usize = 24;

/// A page that has loaded (or couldn't): its place and texels.
type Loaded = ((u32, u32, u32), Option<Vec<u8>>);

/// Where pages come from.
pub trait PageSource: Send + Sync {
    /// The full picture's size in pages across and down at the sharpest size (a power of two).
    fn pages(&self) -> u32;
    /// One page (PAGE x PAGE RGBA) at a size (0 sharpest) and place (in pages at that size).
    fn page(&self, mip: u32, x: u32, y: u32) -> Option<Vec<u8>>;
}

/// The number of sizes for a picture `pages` pages across (down to one page).
pub fn mips(pages: u32) -> u32 {
    32 - pages.max(1).leading_zeros()
}

/// A folder of page files.
pub struct PageFolder {
    pub dir: PathBuf,
    pub pages: u32,
}

impl PageSource for PageFolder {
    fn pages(&self) -> u32 {
        self.pages
    }
    fn page(&self, mip: u32, x: u32, y: u32) -> Option<Vec<u8>> {
        let img = image::open(self.dir.join(format!("{mip}/{x}_{y}.png"))).ok()?.to_rgba8();
        (img.width() == PAGE && img.height() == PAGE).then(|| img.into_raw())
    }
}

/// Cuts a big picture (RGBA, `size` x `size`, a power of two at least PAGE) into a page folder, every size down to
/// one page. Gives how many pages across the sharpest size is.
pub fn cut_into_pages(rgba: &[u8], size: u32, dir: &Path) -> Result<u32, String> {
    if !size.is_power_of_two() || size < PAGE || rgba.len() != (size * size * 4) as usize {
        return Err(format!("a picture to cut into pages must be square, a power of two and at least {PAGE} across"));
    }
    let mut level: Vec<u8> = rgba.to_vec();
    let mut s = size;
    let mut mip = 0;
    loop {
        let n = s / PAGE;
        std::fs::create_dir_all(dir.join(mip.to_string())).map_err(|e| e.to_string())?;
        for py in 0..n {
            for px in 0..n {
                let mut page = Vec::with_capacity((PAGE * PAGE * 4) as usize);
                for y in 0..PAGE {
                    let row = ((py * PAGE + y) * s + px * PAGE) as usize * 4;
                    page.extend_from_slice(&level[row..row + (PAGE * 4) as usize]);
                }
                image::save_buffer(dir.join(format!("{mip}/{px}_{py}.png")), &page, PAGE, PAGE, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
            }
        }
        if n == 1 {
            break;
        }
        // half size: each texel the average of four
        let h = s / 2;
        let mut next = vec![0u8; (h * h * 4) as usize];
        for y in 0..h {
            for x in 0..h {
                for c in 0..4 {
                    let at = |xx: u32, yy: u32| level[((yy * s + xx) * 4 + c) as usize] as u32;
                    next[((y * h + x) * 4 + c) as usize] = ((at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1)) / 4) as u8;
                }
            }
        }
        level = next;
        s = h;
        mip += 1;
    }
    Ok(size / PAGE)
}

/// The ground area a virtual texture covers (world metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VtArea {
    pub min: Vec2,
    pub size: Vec2,
}

/// What pages are on the card and the page table (CPU side; the renderer uploads what changed).
pub struct VtCache {
    pub source: Arc<dyn PageSource>,
    pub area: VtArea,
    pub pages: u32,
    pub mips: u32,
    /// (mip, x, y) -> slot, and the slots' last use (frame), for throwing out the least used.
    pub resident: HashMap<(u32, u32, u32), u32>,
    slot_used: Vec<u64>,
    slot_page: Vec<Option<(u32, u32, u32)>>,
    ready: Vec<bool>,
    pub frame: u64,
    asked: HashSet<(u32, u32, u32)>,
    to_load: Sender<(u32, u32, u32)>,
    loaded: Receiver<Loaded>,
    /// Pages ready to go to the card this frame: slot and texels.
    pub uploads: VecDeque<(u32, Vec<u8>)>,
    /// The page table, every size: for each page, its slot x, slot y, the size it really is, 255 (RGBA8).
    pub table: Vec<Vec<[u8; 4]>>,
    pub table_dirty: bool,
    /// Counts the page table's rebuilds (the renderer sends it to the card when this changes).
    pub table_version: u64,
    /// Pages that came or went since the table was last made, and what of it changed since it was last sent.
    changed: Vec<(u32, u32, u32)>,
    boxes: Vec<Option<[u32; 4]>>,
    /// The cache's size in pages across.
    pub cache_pages: u32,
}

impl VtCache {
    pub fn new(source: Arc<dyn PageSource>, area: VtArea) -> VtCache {
        VtCache::with_cache(source, area, CACHE_PAGES)
    }

    /// The same with a cache `cache_pages` pages across (fewer on graphics cards whose biggest picture is smaller).
    pub fn with_cache(source: Arc<dyn PageSource>, area: VtArea, cache_pages: u32) -> VtCache {
        let cache_pages = cache_pages.clamp(2, CACHE_PAGES);
        let pages = source.pages().next_power_of_two();
        let mips = mips(pages);
        let (to_load, rx) = channel::<(u32, u32, u32)>();
        let (tx, loaded) = channel();
        let src = source.clone();
        let rx = std::sync::Mutex::new(rx);
        let rx = Arc::new(rx);
        for _ in 0..std::thread::available_parallelism().map(|n| (n.get() / 3).clamp(2, 7)).unwrap_or(2) {
            let (rx, tx, src) = (rx.clone(), tx.clone(), src.clone());
            std::thread::spawn(move || loop {
                let job = match rx.lock() {
                    Ok(r) => r.recv(),
                    Err(_) => return,
                };
                let Ok(key) = job else { return };
                let page = src.page(key.0, key.1, key.2);
                if tx.send((key, page)).is_err() {
                    return;
                }
            });
        }
        let slots = (cache_pages * cache_pages) as usize;
        let table = (0..mips).map(|m| vec![[0, 0, 255, 0]; ((pages >> m).max(1) * (pages >> m).max(1)) as usize]).collect();
        let mut c = VtCache { source, area, pages, mips, resident: HashMap::new(), slot_used: vec![0; slots], slot_page: vec![None; slots], ready: vec![false; slots], frame: 0, asked: HashSet::new(), to_load, loaded, uploads: VecDeque::new(), table, table_dirty: true, table_version: 0, changed: Vec::new(), boxes: vec![None; mips as usize], cache_pages };
        // the blurriest page, always there
        c.ask((mips - 1, 0, 0));
        c
    }

    fn ask(&mut self, key: (u32, u32, u32)) {
        if self.resident.contains_key(&key) || !self.asked.insert(key) {
            return;
        }
        let _ = self.to_load.send(key);
    }

    /// The size (mip) wanted at a distance: about one texel per screen pixel for a camera `pixels_per_radian` sharp.
    pub fn mip_for(&self, distance: f32, pixels_per_radian: f32) -> u32 {
        let texel = self.area.size.x / (self.pages * PAGE) as f32; // metres per texel at the sharpest size
        let wanted = distance.max(0.01) / pixels_per_radian.max(1.0); // metres one pixel covers there
        ((wanted / texel).max(1.0).log2().floor() as u32).min(self.mips - 1)
    }

    /// Works out what the camera needs (a grid of points over the area, near ones sharp), asks for what's missing,
    /// takes in what has loaded, and updates the page table.
    pub fn update(&mut self, eye: glam::Vec3, pixels_per_radian: f32) {
        self.update_view(eye, None, pixels_per_radian);
    }

    /// Like `update`, knowing which way the camera looks: every page in view is asked for at the size it's seen at
    /// (rings out from the camera, sharp near and blurrier far), the blurry ones first, within what the cache holds.
    pub fn update_view(&mut self, eye: glam::Vec3, forward: Option<glam::Vec3>, pixels_per_radian: f32) {
        self.frame += 1;
        if let Some(fwd) = forward {
            self.want_in_view(eye, fwd, pixels_per_radian);
        }
        // without a view direction: a grid of points over the area (with one, the rings above already cover what's
        // seen, and the grid's extra pages would push them out of the cache)
        let grid = if forward.is_some() { 0 } else { 24 };
        for gy in 0..grid {
            for gx in 0..grid {
                let p = self.area.min + self.area.size * Vec2::new((gx as f32 + 0.5) / grid as f32, (gy as f32 + 0.5) / grid as f32);
                let d = (glam::Vec3::new(p.x, p.y, 0.0) - glam::Vec3::new(eye.x, eye.y, 0.0)).length().max((eye.z).abs());
                let mip = self.mip_for(d, pixels_per_radian);
                self.want_at(p, mip);
            }
        }
        // the camera's own spot, sharpest
        let under = Vec2::new(eye.x, eye.y);
        if (under - self.area.min).cmpge(Vec2::ZERO).all() && (under - self.area.min - self.area.size).cmple(Vec2::ZERO).all() {
            let mip = self.mip_for(eye.z.abs().max(1.0), pixels_per_radian);
            for dx in [-1.0f32, 0.0, 1.0] {
                for dy in [-1.0f32, 0.0, 1.0] {
                    self.want_at(under + Vec2::new(dx, dy) * self.area.size.x / (self.pages >> mip).max(1) as f32, mip);
                }
            }
        }
        while let Ok((key, page)) = self.loaded.try_recv() {
            self.asked.remove(&key);
            let Some(texels) = page else { continue };
            // a full cache of pages all in use this frame: drop this one rather than throw out one that's on screen
            // (and never pile up loads faster than they go to the card)
            let Some(slot) = self.free_slot() else { continue };
            if let Some(old) = self.slot_page[slot as usize].take() {
                self.resident.remove(&old);
                self.changed.push(old);
            }
            // (a picture still waiting to go to this slot is the last page's: left in, it would go up as this one's and
            // a square of ground would show the wrong ground for a moment)
            self.uploads.retain(|u| u.0 != slot);
            self.slot_page[slot as usize] = Some(key);
            self.ready[slot as usize] = false;
            self.slot_used[slot as usize] = self.frame;
            self.resident.insert(key, slot);
            self.uploads.push_back((slot, texels));
            self.table_dirty = true;
        }
        if self.table_dirty {
            self.rebuild_table();
        }
    }

    fn want_in_view(&mut self, eye: glam::Vec3, fwd: glam::Vec3, pixels_per_radian: f32) {
        // about a texel every three pixels: soft painted ground needs no more, and it keeps the rings in the cache
        let ppr = pixels_per_radian * 0.35;
        let texel = self.area.size.x / (self.pages * PAGE) as f32;
        let e = Vec2::new(eye.x, eye.y);
        let f = Vec2::new(fwd.x, fwd.y);
        let level = f.length() / fwd.length().max(1e-6);
        let f = f.normalize_or_zero();
        let budget = (self.cache_pages * self.cache_pages) as usize * 3 / 4;
        let mut wanted = 0usize;
        for m in (0..self.mips).rev() {
            let n = (self.pages >> m).max(1);
            let page = self.area.size.x / n as f32;
            // mip m is wanted out to this far (beyond it the next blurrier one is enough)
            let reach = texel * ppr * 2f32.powi(m as i32 + 1);
            let inner = if m == 0 { 0.0 } else { reach * 0.5 };
            let r = reach + page;
            let lo = ((e - self.area.min - Vec2::splat(r)) / page).floor().max(Vec2::ZERO);
            let hi = ((e - self.area.min + Vec2::splat(r)) / page).ceil().min(Vec2::splat(n as f32));
            let mut keys = Vec::new();
            for y in lo.y as u32..hi.y as u32 {
                for x in lo.x as u32..hi.x as u32 {
                    let c = self.area.min + (Vec2::new(x as f32, y as f32) + 0.5) * page;
                    let rel = c - e;
                    let flat = rel.length();
                    // (by distance across the ground: the camera's height above it isn't known here, and eye.z is
                    // above sea level, so counting it would make every page look far away up in the hills)
                    let d = flat;
                    let diag = page * 0.75;
                    if d - diag > reach || d + diag < inner {
                        continue;
                    }
                    // in front (a wide wedge), unless the camera looks mostly down or the page is right here
                    if level > 0.3 && flat > diag * 2.0 && rel.dot(f) < 0.3 * flat - diag {
                        continue;
                    }
                    keys.push((flat, (m, x, y)));
                }
            }
            // (more than there's room for: the nearest of them, never all or none, or the ground round the camera would go
            // sharp and soft again as the count goes over and under)
            if wanted + keys.len() > budget {
                keys.sort_by(|a, b| a.0.total_cmp(&b.0));
                keys.truncate(budget - wanted);
            }
            wanted += keys.len();
            for (_, key) in keys {
                if let Some(&slot) = self.resident.get(&key) {
                    self.slot_used[slot as usize] = self.frame;
                } else {
                    self.ask(key);
                }
            }
        }
    }

    fn want_at(&mut self, p: Vec2, mip: u32) {
        let uv = ((p - self.area.min) / self.area.size).clamp(Vec2::ZERO, Vec2::splat(0.9999));
        // this page and every blurrier one under it (so there's always something to show)
        for m in mip..self.mips {
            let n = (self.pages >> m).max(1);
            let key = (m, (uv.x * n as f32) as u32, (uv.y * n as f32) as u32);
            if let Some(&slot) = self.resident.get(&key) {
                self.slot_used[slot as usize] = self.frame;
            } else {
                self.ask(key);
            }
        }
    }

    /// The renderer has put this slot's page on the card: the table may point at it now (never before, or the ground
    /// would show an empty slot while the page is still on its way up).
    pub fn mark_uploaded(&mut self, slot: u32) {
        if let Some(r) = self.ready.get_mut(slot as usize) {
            *r = true;
            self.changed.extend(self.slot_page[slot as usize]);
            self.table_dirty = true;
        }
    }

    /// Updates the page table if pages came or went since it was last made.
    pub fn refresh_table(&mut self) {
        if self.table_dirty {
            self.rebuild_table();
        }
    }

    /// Pages loaded but not yet on the card.
    pub fn pending_uploads(&self) -> usize {
        self.uploads.len()
    }

    fn free_slot(&self) -> Option<u32> {
        // an empty slot, else the least recently used one that isn't the blurriest page nor wanted this frame
        if let Some(k) = self.slot_page.iter().position(|p| p.is_none()) {
            return Some(k as u32);
        }
        let top = self.mips - 1;
        (0..self.slot_page.len()).filter(|&k| self.slot_page[k].is_some_and(|p| p.0 != top) && self.slot_used[k] < self.frame).min_by_key(|&k| self.slot_used[k]).map(|k| k as u32)
    }

    /// The page table: each page points at its own slot, or the best blurrier page loaded so far. All of it the first
    /// time; after that only what the pages that came and went touch (a million entries every frame that ground
    /// sharpened cost 20 ms).
    fn rebuild_table(&mut self) {
        if self.table_version == 0 {
            for m in (0..self.mips).rev() {
                let n = (self.pages >> m).max(1);
                for y in 0..n {
                    for x in 0..n {
                        self.table[m as usize][(y * n + x) as usize] = self.entry(m, x, y);
                    }
                }
                self.boxes[m as usize] = Some([0, 0, n, n]);
            }
            self.changed.clear();
        }
        // the blurriest first: a finer page's stand-in is already right when it's looked at
        let mut todo = std::mem::take(&mut self.changed);
        todo.sort_unstable();
        todo.dedup();
        while let Some((m, x, y)) = todo.pop() {
            let n = (self.pages >> m).max(1);
            let entry = self.entry(m, x, y);
            let slot = &mut self.table[m as usize][(y * n + x) as usize];
            if *slot == entry {
                continue;
            }
            *slot = entry;
            let b = self.boxes[m as usize].get_or_insert([x, y, x + 1, y + 1]);
            *b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            // the four finer pages under it that lean on it
            if m > 0 {
                let below = (self.pages >> (m - 1)).max(1);
                for (cx, cy) in [(x * 2, y * 2), (x * 2 + 1, y * 2), (x * 2, y * 2 + 1), (x * 2 + 1, y * 2 + 1)] {
                    if cx < below && cy < below {
                        todo.push((m - 1, cx, cy));
                    }
                }
            }
        }
        self.table_dirty = false;
        self.table_version += 1;
    }

    fn entry(&self, m: u32, x: u32, y: u32) -> [u8; 4] {
        match self.resident.get(&(m, x, y)).filter(|&&slot| self.ready[slot as usize]) {
            Some(&slot) => [(slot % self.cache_pages) as u8, (slot / self.cache_pages) as u8, m as u8, 255],
            None if m + 1 < self.mips => self.table[(m + 1) as usize][((y / 2) * ((self.pages >> m).max(1) / 2).max(1) + x / 2) as usize],
            None => [0, 0, 255, 0],
        }
    }

    /// The parts of the table that changed since this was last asked, one box a size: (size, [x0, y0, x1, y1]).
    pub fn take_changed(&mut self) -> Vec<(u32, [u32; 4])> {
        self.boxes.iter_mut().enumerate().filter_map(|(m, b)| b.take().map(|b| (m as u32, b))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ground whose every size is its own colour: red at the sharpest, then green, blue...
    struct Sizes(u32);
    impl PageSource for Sizes {
        fn pages(&self) -> u32 {
            self.0
        }
        fn page(&self, mip: u32, _x: u32, _y: u32) -> Option<Vec<u8>> {
            let c = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 0, 255], [255, 0, 255, 255], [0, 255, 255, 255], [128, 128, 128, 255]][mip.min(6) as usize];
            Some((0..PAGE * PAGE).flat_map(|_| c).collect())
        }
    }

    #[test]
    fn the_table_kept_up_piece_by_piece_is_the_same_as_one_made_afresh() {
        // a small cache, so pages are thrown out as the camera moves and turns
        let mut c = VtCache::with_cache(Arc::new(Sizes(64)), VtArea { min: Vec2::ZERO, size: Vec2::splat(1600.0) }, 6);
        for step in 0..60 {
            let a = step as f32 * 0.7;
            let eye = glam::Vec3::new(300.0 + step as f32 * 17.0, 800.0 + (a * 0.3).sin() * 400.0, 2.0);
            for _ in 0..3 {
                c.update_view(eye, Some(glam::Vec3::new(a.cos(), a.sin(), -0.1)), 1000.0);
                while let Some((slot, _)) = c.uploads.pop_front() {
                    c.mark_uploaded(slot);
                }
                c.refresh_table();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            for m in (0..c.mips).rev() {
                let n = (c.pages >> m).max(1);
                for y in 0..n {
                    for x in 0..n {
                        assert_eq!(c.table[m as usize][(y * n + x) as usize], c.entry(m, x, y), "step {step}: size {m} at {x}, {y}");
                    }
                }
            }
        }
        assert!(c.resident.len() > 20);
    }

    /// The owner, Dec 24: the ground flickered. A slot given away before its picture went up kept the old picture waiting,
    /// and it was shown as the new page's.
    #[test]
    fn a_slot_given_away_never_shows_its_last_pages_picture() {
        let mut c = VtCache::with_cache(Arc::new(Sizes(64)), VtArea { min: Vec2::ZERO, size: Vec2::splat(1600.0) }, 4);
        let mut card: HashMap<u32, u8> = HashMap::new();
        let colour = |mip: u32| c_of(mip);
        for step in 0..150 {
            let a = step as f32 * 1.3;
            c.update_view(glam::Vec3::new(200.0 + step as f32 * 8.0, 800.0, 2.0), Some(glam::Vec3::new(a.cos(), a.sin(), -0.1)), 1000.0);
            // (the card takes only one a frame, so they wait)
            if let Some((slot, texels)) = c.uploads.pop_front() {
                card.insert(slot, texels[0] / 2 + texels[1] / 4 + texels[2] / 8);
                c.mark_uploaded(slot);
            }
            c.refresh_table();
            std::thread::sleep(std::time::Duration::from_millis(1));
            for (&(m, _, _), &slot) in c.resident.iter().filter(|(_, s)| c.ready[**s as usize]) {
                assert_eq!(card[&slot], colour(m), "step {step}: slot {slot}");
            }
        }
    }

    fn c_of(mip: u32) -> u8 {
        let t = Sizes(64).page(mip, 0, 0).unwrap();
        t[0] / 2 + t[1] / 4 + t[2] / 8
    }

    #[test]
    fn pages_near_the_camera_come_in_sharp_far_ones_blurry_and_the_table_always_points_somewhere() {
        let area = VtArea { min: Vec2::ZERO, size: Vec2::splat(1024.0) };
        let mut c = VtCache::new(Arc::new(Sizes(64)), area);
        assert_eq!(c.mips, 7);
        let eye = glam::Vec3::new(100.0, 100.0, 2.0);
        for _ in 0..200 {
            c.update(eye, 900.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
            if c.resident.keys().any(|k| k.0 == 0) && c.uploads.len() > 10 {
                break;
            }
        }
        assert!(c.resident.contains_key(&(6, 0, 0)), "the blurriest page is always there");
        let near_mip = c.mip_for(2.0, 900.0);
        let far_mip = c.mip_for(900.0, 900.0);
        assert!(near_mip < far_mip, "sharper near: {near_mip} vs {far_mip}");
        assert!(c.resident.keys().any(|k| k.0 <= near_mip + 1), "sharp pages came in near the camera");
        // nothing is on the card yet, so the table points at nothing (never at a slot still waiting for its page)
        assert!(c.table[0].iter().all(|e| e[3] == 0), "points only at uploaded pages");
        while let Some((slot, _)) = c.uploads.pop_front() {
            c.mark_uploaded(slot);
        }
        c.refresh_table();
        // every entry of the sharpest size's table points at a loaded page
        assert!(c.table[0].iter().all(|e| e[3] == 255 && c.resident.contains_key(&(e[2] as u32, 0, 0)) || e[3] == 255), "table filled");
        assert_eq!(mips(1), 1);
        assert_eq!(mips(512), 10);
    }

    #[test]
    fn a_big_picture_is_cut_into_pages_at_every_size() {
        let size = 512;
        let rgba: Vec<u8> = (0..size * size).flat_map(|i| [(i % 251) as u8, 0, 0, 255]).collect();
        let dir = std::env::temp_dir().join(format!("hearth-vt-{}", std::process::id()));
        let n = cut_into_pages(&rgba, size, &dir).unwrap();
        assert_eq!(n, 4);
        let f = PageFolder { dir: dir.clone(), pages: n };
        assert!(f.page(0, 3, 3).is_some() && f.page(2, 0, 0).is_some() && f.page(3, 0, 0).is_none());
        assert_eq!(f.page(0, 0, 0).unwrap()[0], 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
