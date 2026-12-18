//! Page streaming for detail models (Nanite's cluster streaming idea, from Epic's public talks, our own build): the
//! pieces are packed into pages of about 64 KB, the coarsest pieces always in memory and the finer ones read from
//! the `.hdetail` file only when the camera comes close enough to want them, and let go again when it goes.
//!
//! Pieces are streamed a group at a time (the neighbours that were simplified together, which share their simpler
//! version), so whatever is in memory, the pieces drawn always fit together: a group that isn't in is drawn as its
//! simpler version, which is always in first (pages are packed coarsest first and only read once what they need is
//! in; the finest are let go first).
//!
//! ```text
//! "HDPG", format (u32 = 1), the table's length in bytes (all of this but the pages), levels, cluster count,
//! group count, page count (u32 each)
//! clusters: page, group, made from, first index (in its page), index count, level (u32), bounds (4 f32), error,
//!           lod bounds (4 f32), parent error, parent bounds (4 f32)          (NONE = 0xffffffff: no group)
//! groups: error, bounds (4 f32), page, level, cluster count, clusters, needs count, needs (u32)
//! pages: pinned, vertex count, index count, offset (low, high), length, group count, groups, cluster count,
//!        clusters (u32)
//! then each page's data at its offset: vertices (position, normal, uv: 8 f32, then its vertex in the whole model:
//! u32), indices (u32, into the page's vertices)
//! ```

use std::collections::HashMap;

use crate::build::{Cluster, Detail};
use crate::math::Sphere;
use crate::mesh::{Tri, Vertex};

/// No group: nothing replaces the piece (always drawn when its parent is), or it's full detail (made from nothing).
pub const NONE: u32 = u32::MAX;
/// About how much a page holds.
pub const PAGE_BYTES: usize = 64 * 1024;
pub const MAGIC: &[u8; 4] = b"HDPG";
pub const FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PagedCluster {
    /// Its `first_index` is in its page's indices.
    pub cluster: Cluster,
    pub page: u32,
    /// The group it's simplified with (NONE: nothing replaces it).
    pub group: u32,
    /// The group whose simpler version it is (NONE: it's full detail).
    pub made_from: u32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Group {
    /// The error and ball of the simpler version that replaces it.
    pub error: f32,
    pub bounds: Sphere,
    pub page: u32,
    pub level: u32,
    pub clusters: Vec<u32>,
    /// Groups holding its simpler version: in memory before it.
    pub needs: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Page {
    pub groups: Vec<u32>,
    pub clusters: Vec<u32>,
    /// Always in memory (the coarsest pieces, and the ones nothing replaces).
    pub pinned: bool,
    pub vertex_count: u32,
    pub index_count: u32,
    /// Where its data is in the file and how long it is.
    pub offset: u64,
    pub length: u32,
}

/// A page's triangles.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PageData {
    pub vertices: Vec<Vertex>,
    /// Into `vertices`.
    pub indices: Vec<u32>,
    /// Each vertex's number in the whole model (for tools and tests).
    pub source: Vec<u32>,
}

/// A detail model whose pieces come and go a page at a time.
#[derive(Clone, Debug)]
pub struct Paged {
    pub clusters: Vec<PagedCluster>,
    pub groups: Vec<Group>,
    pub pages: Vec<Page>,
    pub levels: u32,
    data: Vec<Option<PageData>>,
    /// Pages that must be in before each page.
    page_needs: Vec<Vec<u32>>,
    /// When each page was last drawn from (the oldest go first).
    used: Vec<u64>,
    clock: u64,
}

fn key(error: f32, s: &Sphere) -> [u32; 5] {
    [error.to_bits(), s.center[0].to_bits(), s.center[1].to_bits(), s.center[2].to_bits(), s.radius.to_bits()]
}

/// How big an error looks on screen (pixels) from `camera` (in the model's space).
pub fn looks(error: f32, s: &Sphere, camera: [f32; 3], pixels_per_unit: f32) -> f32 {
    if error.is_infinite() {
        return f32::INFINITY;
    }
    let d = crate::math::dist2(s.center, camera).sqrt() - s.radius;
    error / d.max(1e-3) * pixels_per_unit
}

impl Paged {
    /// Packs a built model into pages of about `page_bytes`, everything in memory.
    pub fn from_detail(d: &Detail, page_bytes: usize) -> Paged {
        let (mut p, data) = paginate(d, page_bytes);
        p.data = data.into_iter().map(Some).collect();
        p
    }

    /// A page is in memory.
    pub fn resident(&self, page: u32) -> bool {
        self.data.get(page as usize).is_some_and(|d| d.is_some())
    }

    pub fn page_data(&self, page: u32) -> Option<&PageData> {
        self.data.get(page as usize).and_then(|d| d.as_ref())
    }

    /// Pages in memory.
    pub fn resident_pages(&self) -> usize {
        self.data.iter().filter(|d| d.is_some()).count()
    }

    /// A group's pieces are in memory (so the model can be drawn finer than its simpler version).
    pub fn group_in(&self, g: u32) -> bool {
        g != NONE && self.groups.get(g as usize).is_some_and(|gr| self.resident(gr.page))
    }

    /// Whether a piece is drawn from `camera` (the model's space): its own error looks small enough (or nothing finer
    /// is in memory) and its simpler version's doesn't (and its group is in memory).
    pub fn draws(&self, c: &PagedCluster, camera: [f32; 3], pixels_per_unit: f32, max_pixels: f32) -> bool {
        let own_ok = c.made_from == NONE || !self.group_in(c.made_from) || looks(c.cluster.error, &c.cluster.lod_bounds, camera, pixels_per_unit) <= max_pixels;
        let parent_ok = c.group != NONE && (!self.group_in(c.group) || looks(c.cluster.parent_error, &c.cluster.parent_bounds, camera, pixels_per_unit) <= max_pixels);
        own_ok && !parent_ok && self.resident(c.page)
    }

    /// The pieces to draw from `camera` (what the graphics card does each frame; this is the same rule, for the
    /// processor fallback, tools and tests).
    pub fn cut(&self, camera: [f32; 3], pixels_per_unit: f32, max_pixels: f32) -> Vec<u32> {
        (0..self.clusters.len() as u32).filter(|&i| self.draws(&self.clusters[i as usize], camera, pixels_per_unit, max_pixels)).collect()
    }

    /// Marks the pages these pieces are in as just used (the ones used longest ago are let go first).
    pub fn touch(&mut self, clusters: &[u32]) {
        self.clock += 1;
        for &c in clusters {
            if let Some(pc) = self.clusters.get(c as usize) {
                self.used[pc.page as usize] = self.clock;
            }
        }
    }

    /// The pages to read next for `camera`, most wanted first: groups not in memory that the camera would draw
    /// finer, whose simpler version is in.
    pub fn wanted(&self, camera: [f32; 3], pixels_per_unit: f32, max_pixels: f32) -> Vec<u32> {
        let mut want: Vec<(f32, u32)> = Vec::new();
        for (g, gr) in self.groups.iter().enumerate() {
            if self.resident(gr.page) || !gr.needs.iter().all(|&n| self.group_in(n)) {
                continue;
            }
            let l = looks(gr.error, &gr.bounds, camera, pixels_per_unit);
            if l > max_pixels {
                want.push((l, g as u32));
            }
        }
        want.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut pages: Vec<u32> = Vec::new();
        for (_, g) in want {
            self.want_page(self.groups[g as usize].page, &mut pages, 0);
        }
        pages
    }

    /// Adds a page after the pages it needs (that aren't in yet).
    fn want_page(&self, p: u32, out: &mut Vec<u32>, depth: u32) {
        if out.contains(&p) || self.resident(p) || depth > 64 {
            return;
        }
        for &n in &self.page_needs[p as usize] {
            self.want_page(n, out, depth + 1);
        }
        out.push(p);
    }

    /// Puts a page that was read into memory. Refused when what it needs isn't in yet, or it doesn't fit its page.
    pub fn insert(&mut self, page: u32, data: PageData) -> Result<(), String> {
        let p = self.pages.get(page as usize).ok_or_else(|| format!("there's no page {page}"))?;
        if data.vertices.len() != p.vertex_count as usize || data.indices.len() != p.index_count as usize {
            return Err(format!("page {page} doesn't match the model's table of pages"));
        }
        if let Some(n) = self.page_needs[page as usize].iter().find(|&&n| !self.resident(n)) {
            return Err(format!("page {page} needs page {n} first"));
        }
        self.clock += 1;
        self.used[page as usize] = self.clock;
        self.data[page as usize] = Some(data);
        Ok(())
    }

    /// A page can be let go: it isn't pinned, it's in, and nothing in memory needs it.
    pub fn evictable(&self, page: u32) -> bool {
        self.pages.get(page as usize).is_some_and(|p| !p.pinned) && self.resident(page) && !self.page_needs.iter().enumerate().any(|(q, needs)| self.resident(q as u32) && q as u32 != page && needs.contains(&page))
    }

    /// Lets the page used longest ago go (one nothing in memory needs). Gives which, or None.
    pub fn evict_oldest(&mut self) -> Option<u32> {
        let p = (0..self.pages.len() as u32).filter(|&p| self.evictable(p)).min_by_key(|&p| self.used[p as usize])?;
        self.data[p as usize] = None;
        Some(p)
    }

    /// Lets a page go (when nothing in memory needs it).
    pub fn evict(&mut self, page: u32) -> bool {
        if !self.evictable(page) {
            return false;
        }
        self.data[page as usize] = None;
        true
    }

    /// The pages that must be in before `page`.
    pub fn needs(&self, page: u32) -> &[u32] {
        self.page_needs.get(page as usize).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// The pieces' triangles in the whole model's vertex numbers (for tests and tools).
    pub fn source_triangles(&self, clusters: &[u32]) -> Vec<Tri> {
        let mut out = Vec::new();
        for &c in clusters {
            let pc = &self.clusters[c as usize];
            let Some(d) = self.page_data(pc.page) else { continue };
            let ix = &d.indices[pc.cluster.first_index as usize..(pc.cluster.first_index + pc.cluster.index_count) as usize];
            out.extend(ix.as_chunks::<3>().0.iter().map(|t| t.map(|i| d.source[i as usize])));
        }
        out
    }

    /// The biggest page (vertices, indices): what one slot of a graphics card's page pool must hold.
    pub fn largest_page(&self) -> (u32, u32) {
        (self.pages.iter().map(|p| p.vertex_count).max().unwrap_or(0), self.pages.iter().map(|p| p.index_count).max().unwrap_or(0))
    }

    /// Triangles drawn by these pieces.
    pub fn triangle_count(&self, clusters: &[u32]) -> usize {
        clusters.iter().map(|&c| self.clusters[c as usize].cluster.index_count as usize / 3).sum()
    }
}

/// Packs a built model into pages (coarsest first, the pinned ones before all), with each page's data.
pub fn paginate(d: &Detail, page_bytes: usize) -> (Paged, Vec<PageData>) {
    // Groups: pieces sharing a simpler version.
    let mut by_key: HashMap<[u32; 5], u32> = HashMap::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut group_of = vec![NONE; d.clusters.len()];
    for (i, c) in d.clusters.iter().enumerate() {
        if c.parent_error.is_infinite() {
            continue;
        }
        let g = *by_key.entry(key(c.parent_error, &c.parent_bounds)).or_insert_with(|| {
            groups.push(Group { error: c.parent_error, bounds: c.parent_bounds, page: 0, level: c.level, clusters: Vec::new(), needs: Vec::new() });
            (groups.len() - 1) as u32
        });
        groups[g as usize].clusters.push(i as u32);
        group_of[i] = g;
    }
    // What each piece was made from, and what each group needs (the groups its simpler version is in).
    let mut made_from = vec![NONE; d.clusters.len()];
    for (i, c) in d.clusters.iter().enumerate() {
        if c.level == 0 {
            continue;
        }
        if let Some(&g) = by_key.get(&key(c.error, &c.lod_bounds)) {
            made_from[i] = g;
            let own = group_of[i];
            if own != NONE && !groups[g as usize].needs.contains(&own) {
                groups[g as usize].needs.push(own);
            }
        }
    }
    let size_of = |c: &Cluster| c.index_count as usize * 4 + c.index_count as usize * 36 / 2;
    let mut pages: Vec<Page> = Vec::new();
    let fill = |list: Vec<u32>, groups_in: Vec<u32>, pinned: bool, pages: &mut Vec<Page>, size: usize| {
        let must_start = pages.last().is_none_or(|p| p.pinned != pinned);
        let start_new = must_start || pages.last().is_some_and(|p| p.vertex_count as usize + size > page_bytes);
        if start_new {
            pages.push(Page { pinned, ..Page::default() });
        }
        let p = pages.last_mut().expect("made above");
        p.clusters.extend(list);
        p.groups.extend(groups_in);
        // vertex_count holds the estimated size while packing
        p.vertex_count += size as u32;
    };
    // Pinned: the pieces nothing replaces.
    for (i, c) in d.clusters.iter().enumerate() {
        if group_of[i] == NONE {
            fill(vec![i as u32], Vec::new(), true, &mut pages, size_of(c));
        }
    }
    // Then the groups, coarsest first (a group needs only coarser ones, so earlier pages).
    let mut order: Vec<u32> = (0..groups.len() as u32).collect();
    order.sort_by_key(|&g| (std::cmp::Reverse(groups[g as usize].level), g));
    for g in order {
        let size: usize = groups[g as usize].clusters.iter().map(|&c| size_of(&d.clusters[c as usize])).sum();
        fill(groups[g as usize].clusters.clone(), vec![g], false, &mut pages, size);
    }
    // Each page's data, with its pieces' indices into its own vertices.
    let mut clusters: Vec<PagedCluster> = d.clusters.iter().enumerate().map(|(i, c)| PagedCluster { cluster: *c, page: 0, group: group_of[i], made_from: made_from[i] }).collect();
    let mut datas = Vec::with_capacity(pages.len());
    for (pi, page) in pages.iter_mut().enumerate() {
        let mut data = PageData::default();
        let mut local: HashMap<u32, u32> = HashMap::new();
        for &c in &page.clusters {
            let src = d.clusters[c as usize];
            let first = data.indices.len() as u32;
            for &v in &d.indices[src.first_index as usize..(src.first_index + src.index_count) as usize] {
                let l = *local.entry(v).or_insert_with(|| {
                    data.vertices.push(d.vertices[v as usize]);
                    data.source.push(v);
                    (data.vertices.len() - 1) as u32
                });
                data.indices.push(l);
            }
            let pc = &mut clusters[c as usize];
            pc.page = pi as u32;
            pc.cluster.first_index = first;
        }
        for &g in &page.groups {
            groups[g as usize].page = pi as u32;
        }
        page.vertex_count = data.vertices.len() as u32;
        page.index_count = data.indices.len() as u32;
        datas.push(data);
    }
    let page_needs = page_needs(&groups, &pages);
    let n = pages.len();
    (Paged { clusters, groups, pages, levels: d.levels, data: vec![None; n], page_needs, used: vec![0; n], clock: 0 }, datas)
}

fn page_needs(groups: &[Group], pages: &[Page]) -> Vec<Vec<u32>> {
    pages
        .iter()
        .enumerate()
        .map(|(pi, p)| {
            let mut needs: Vec<u32> = p.groups.iter().flat_map(|&g| groups[g as usize].needs.iter().map(|&n| groups[n as usize].page)).filter(|&q| q != pi as u32 && !pages[q as usize].pinned).collect();
            needs.sort_unstable();
            needs.dedup();
            needs
        })
        .collect()
}

fn put_u(out: &mut Vec<u8>, x: u32) {
    out.extend_from_slice(&x.to_le_bytes());
}

fn put_f(out: &mut Vec<u8>, x: f32) {
    out.extend_from_slice(&x.to_le_bytes());
}

fn put_sphere(out: &mut Vec<u8>, s: &Sphere) {
    for x in [s.center[0], s.center[1], s.center[2], s.radius] {
        put_f(out, x);
    }
}

fn put_list(out: &mut Vec<u8>, list: &[u32]) {
    put_u(out, list.len() as u32);
    for &x in list {
        put_u(out, x);
    }
}

fn page_bytes(d: &PageData) -> Vec<u8> {
    let mut out = Vec::with_capacity(d.vertices.len() * 36 + d.indices.len() * 4);
    for (v, s) in d.vertices.iter().zip(&d.source) {
        for x in [v.pos[0], v.pos[1], v.pos[2], v.normal[0], v.normal[1], v.normal[2], v.uv[0], v.uv[1]] {
            put_f(&mut out, x);
        }
        put_u(&mut out, *s);
    }
    for &i in &d.indices {
        put_u(&mut out, i);
    }
    out
}

/// A paged `.hdetail` file of a built model (`hearth-detail --pages`).
pub fn write(d: &Detail, page_size: usize) -> Vec<u8> {
    let (mut p, datas) = paginate(d, page_size);
    let blobs: Vec<Vec<u8>> = datas.iter().map(page_bytes).collect();
    // The table first, with the pages' offsets, then the pages.
    let table = |p: &Paged, length: u32| {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        for x in [FORMAT, length, p.levels, p.clusters.len() as u32, p.groups.len() as u32, p.pages.len() as u32] {
            put_u(&mut out, x);
        }
        for c in &p.clusters {
            for x in [c.page, c.group, c.made_from, c.cluster.first_index, c.cluster.index_count, c.cluster.level] {
                put_u(&mut out, x);
            }
            put_sphere(&mut out, &c.cluster.bounds);
            put_f(&mut out, c.cluster.error);
            put_sphere(&mut out, &c.cluster.lod_bounds);
            put_f(&mut out, c.cluster.parent_error);
            put_sphere(&mut out, &c.cluster.parent_bounds);
        }
        for g in &p.groups {
            put_f(&mut out, g.error);
            put_sphere(&mut out, &g.bounds);
            put_u(&mut out, g.page);
            put_u(&mut out, g.level);
            put_list(&mut out, &g.clusters);
            put_list(&mut out, &g.needs);
        }
        for pg in &p.pages {
            for x in [pg.pinned as u32, pg.vertex_count, pg.index_count, pg.offset as u32, (pg.offset >> 32) as u32, pg.length] {
                put_u(&mut out, x);
            }
            put_list(&mut out, &pg.groups);
            put_list(&mut out, &pg.clusters);
        }
        out
    };
    let head = table(&p, 0).len() as u64;
    let mut at = head;
    for (pg, b) in p.pages.iter_mut().zip(&blobs) {
        pg.offset = at;
        pg.length = b.len() as u32;
        at += b.len() as u64;
    }
    let mut out = table(&p, head as u32);
    for b in blobs {
        out.extend_from_slice(&b);
    }
    out
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u(&mut self) -> Result<u32, String> {
        let s = self.b.get(self.at..self.at + 4).ok_or("the file ends too soon")?;
        self.at += 4;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn f(&mut self) -> Result<f32, String> {
        self.u().map(f32::from_bits)
    }

    fn sphere(&mut self) -> Result<Sphere, String> {
        Ok(Sphere { center: [self.f()?, self.f()?, self.f()?], radius: self.f()? })
    }

    fn list(&mut self, below: usize) -> Result<Vec<u32>, String> {
        let n = self.u()? as usize;
        if n > (self.b.len() - self.at.min(self.b.len())) / 4 {
            return Err("a list is longer than the file".into());
        }
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let x = self.u()?;
            if x as usize >= below {
                return Err(format!("{x} is past the end of its table"));
            }
            out.push(x);
        }
        Ok(out)
    }
}

/// Is this a paged detail file?
pub fn is_paged(b: &[u8]) -> bool {
    b.len() >= 4 && &b[..4] == MAGIC
}

/// How long a paged file's table is, from its first 12 bytes (read that much, then `read_table`).
pub fn table_length(head: &[u8]) -> Result<usize, String> {
    if !is_paged(head) || head.len() < 12 {
        return Err("this isn't a paged Hearth detail file".into());
    }
    Ok(u32::from_le_bytes([head[8], head[9], head[10], head[11]]) as usize)
}

/// Reads only a paged file's table from disk (the pages are read when they're wanted).
pub fn open_table(path: &std::path::Path) -> Result<Paged, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| format!("can't open {}: {e}", path.display()))?;
    let mut head = [0u8; 12];
    f.read_exact(&mut head).map_err(|e| format!("{}: {e}", path.display()))?;
    let n = table_length(&head)?;
    if !(12..=1 << 30).contains(&n) {
        return Err(format!("{}: the table's length is broken", path.display()));
    }
    let mut b = head.to_vec();
    b.resize(n, 0);
    f.read_exact(&mut b[12..]).map_err(|e| format!("{}: {e}", path.display()))?;
    read_table(&b)
}

/// Reads a paged file's table (nothing in memory yet: read each page with `read_page` when it's wanted).
pub fn read_table(b: &[u8]) -> Result<Paged, String> {
    if !is_paged(b) {
        return Err("this isn't a paged Hearth detail file".into());
    }
    let mut r = Reader { b, at: 4 };
    let format = r.u()?;
    if format != FORMAT {
        return Err(format!("this paged detail file is format {format}; this reads format {FORMAT}"));
    }
    let (_table_length, levels, nc, ng, np) = (r.u()?, r.u()?, r.u()? as usize, r.u()? as usize, r.u()? as usize);
    if nc > b.len() / 84 || ng > b.len() / 8 || np > b.len() / 24 {
        return Err("the file's tables are bigger than the file".into());
    }
    let mut clusters = Vec::with_capacity(nc);
    let ok = |x: u32, n: usize| x == NONE || (x as usize) < n;
    for _ in 0..nc {
        let (page, group, made_from, first_index, index_count, level) = (r.u()?, r.u()?, r.u()?, r.u()?, r.u()?, r.u()?);
        let cluster = Cluster { first_index, index_count, level, bounds: r.sphere()?, error: r.f()?, lod_bounds: r.sphere()?, parent_error: r.f()?, parent_bounds: r.sphere()? };
        if page as usize >= np || !ok(group, ng) || !ok(made_from, ng) {
            return Err("a piece points past the end of the tables".into());
        }
        clusters.push(PagedCluster { cluster, page, group, made_from });
    }
    let mut groups = Vec::with_capacity(ng);
    for _ in 0..ng {
        let (error, bounds, page, level) = (r.f()?, r.sphere()?, r.u()?, r.u()?);
        let (members, needs) = (r.list(nc)?, r.list(ng)?);
        if page as usize >= np {
            return Err("a group points past the end of the pages".into());
        }
        groups.push(Group { error, bounds, page, level, clusters: members, needs });
    }
    let mut pages = Vec::with_capacity(np);
    for _ in 0..np {
        let (pinned, vertex_count, index_count, lo, hi, length) = (r.u()? != 0, r.u()?, r.u()?, r.u()?, r.u()?, r.u()?);
        let offset = lo as u64 | ((hi as u64) << 32);
        let (pg, cl) = (r.list(ng)?, r.list(nc)?);
        if length as u64 != vertex_count as u64 * 36 + index_count as u64 * 4 {
            return Err("a page's length doesn't match what it holds".into());
        }
        pages.push(Page { groups: pg, clusters: cl, pinned, vertex_count, index_count, offset, length });
    }
    for c in &clusters {
        if c.cluster.first_index as u64 + c.cluster.index_count as u64 > pages[c.page as usize].index_count as u64 {
            return Err("a piece points past the end of its page".into());
        }
    }
    let page_needs = page_needs(&groups, &pages);
    Ok(Paged { clusters, groups, pages, levels, data: vec![None; np], page_needs, used: vec![0; np], clock: 0 })
}

/// Reads one page's data (its bytes, from the page's offset in the file).
pub fn read_page(page: &Page, b: &[u8]) -> Result<PageData, String> {
    if b.len() != page.length as usize {
        return Err("a page's bytes are the wrong length".into());
    }
    let mut r = Reader { b, at: 0 };
    let mut d = PageData { vertices: Vec::with_capacity(page.vertex_count as usize), indices: Vec::with_capacity(page.index_count as usize), source: Vec::with_capacity(page.vertex_count as usize) };
    for _ in 0..page.vertex_count {
        d.vertices.push(Vertex { pos: [r.f()?, r.f()?, r.f()?], normal: [r.f()?, r.f()?, r.f()?], uv: [r.f()?, r.f()?] });
        d.source.push(r.u()?);
    }
    for _ in 0..page.index_count {
        let i = r.u()?;
        if i >= page.vertex_count {
            return Err(format!("a triangle uses vertex {i}, but its page has {}", page.vertex_count));
        }
        d.indices.push(i);
    }
    Ok(d)
}

/// Reads one page from a paged file on disk (only its bytes).
pub fn read_page_from(path: &std::path::Path, page: &Page) -> Result<PageData, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).map_err(|e| format!("can't open {}: {e}", path.display()))?;
    f.seek(SeekFrom::Start(page.offset)).map_err(|e| e.to_string())?;
    let mut b = vec![0u8; page.length as usize];
    f.read_exact(&mut b).map_err(|e| format!("{}: {e}", path.display()))?;
    read_page(page, &b)
}

/// Reads a whole paged file into memory (every page in).
pub fn read(b: &[u8]) -> Result<Paged, String> {
    let mut p = read_table(b)?;
    for i in 0..p.pages.len() {
        let pg = &p.pages[i];
        let bytes = b.get(pg.offset as usize..pg.offset as usize + pg.length as usize).ok_or("a page runs past the end of the file")?;
        let d = read_page(pg, bytes)?;
        p.data[i] = Some(d);
    }
    Ok(p)
}
