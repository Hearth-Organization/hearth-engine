//! Generated levels: the Level Generator's place (hearth-levelgen's rooms and halls) built into the world and kept
//! with how it was made (`GeneratedLevel`), dressed for horror: pillars, a clear forward base at the spawn, lights
//! working, flickering, dying or dead (dead in the dark zones), stains. With "new seed every run" the game builds a
//! different place each time it starts.

use glam::Vec3;
use hearth_levelgen::{cell_chance, chunk, wall_box, zone_value, Settings};
use hearth_world::{Entity, Transform, World};
use serde::{Deserialize, Serialize};

use crate::view::{Flicker, Lamp};
use crate::{Stain, WhiteBox};

/// How a generated level is made (saved on its top entity).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneratedLevel {
    pub seed: u64,
    pub chunk_cells: i32,
    pub cell_size: f32,
    /// Openness (inside walls knocked out), extra doorways between chunks, big room chance.
    pub open: f32,
    pub border_open: f32,
    pub room_chance: f32,
    /// Chunks each way from the spawn's.
    pub reach: i32,
    pub wall_height: f32,
    pub pillar_chance: f32,
    /// The forward base round the spawn: a clear square this many metres across.
    pub base_size: f32,
    /// Horror: how much of the place is dark (0 to 1), how big the dark zones are (cells), stains, and whether
    /// lights flicker or are dying.
    pub darkness: f32,
    pub dark_zone: f32,
    pub stains: f32,
    pub flicker: bool,
    pub dying: bool,
    /// A different place every time the game starts.
    pub new_seed_each_run: bool,
    #[serde(skip)]
    pub built_this_run: bool,
}

impl Default for GeneratedLevel {
    fn default() -> GeneratedLevel {
        GeneratedLevel { seed: 1, chunk_cells: 6, cell_size: 4.0, open: 0.2, border_open: 0.15, room_chance: 0.35, reach: 1, wall_height: 3.0, pillar_chance: 0.6, base_size: 20.0, darkness: 0.4, dark_zone: 3.5, stains: 0.3, flicker: true, dying: true, new_seed_each_run: false, built_this_run: false }
    }
}

/// A ceiling light's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightState {
    Working,
    Flickering,
    Dying,
    Dead,
}

/// What's in the place: walls (boxes: centre x, y, size x, y), pillars, lights and stains (cell centres in metres).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub walls: Vec<[f32; 4]>,
    pub pillars: Vec<[f32; 2]>,
    pub lights: Vec<([f32; 2], LightState)>,
    pub stains: Vec<[f32; 2]>,
    /// Cells in the dark zones.
    pub dark: Vec<[f32; 2]>,
    /// The cells (inclusive) from, to.
    pub cells: ([i32; 2], [i32; 2]),
}

impl GeneratedLevel {
    pub fn settings(&self) -> Settings {
        Settings { seed: self.seed, chunk_cells: self.chunk_cells.max(2), cell_size: self.cell_size.max(0.5), open: self.open, border_open: self.border_open, room_chance: self.room_chance }
    }

    /// The forward base's half size in metres, round the middle of the spawn's cell.
    fn in_base(&self, x: f32, y: f32) -> bool {
        let half = self.base_size * 0.5;
        let c = self.cell_size * 0.5;
        (x - c).abs() < half && (y - c).abs() < half
    }

    /// The whole place, worked out (nothing built).
    pub fn plan(&self) -> Plan {
        let s = self.settings();
        let n = s.chunk_cells;
        let r = self.reach.max(0);
        let (lo, hi) = (-r * n, (r + 1) * n - 1);
        let mut p = Plan { cells: ([lo, lo], [hi, hi]), ..Plan::default() };
        for cy in -r..=r {
            for cx in -r..=r {
                for w in chunk(&s, cx, cy).walls {
                    let b = wall_box(&s, &w, 0.2);
                    // The forward base is one clear space.
                    if !self.in_base(b[0], b[1]) {
                        p.walls.push(b);
                    }
                }
            }
        }
        for y in lo..=hi {
            for x in lo..=hi {
                let at = [(x as f32 + 0.5) * s.cell_size, (y as f32 + 0.5) * s.cell_size];
                let base = self.in_base(at[0], at[1]);
                let dark = !base && zone_value(&s, x as f32, y as f32, self.dark_zone.max(0.5), 7) < self.darkness;
                if dark {
                    p.dark.push(at);
                }
                if !base && cell_chance(&s, x, y, "pillar", self.pillar_chance * 0.25) {
                    p.pillars.push([x as f32 * s.cell_size, y as f32 * s.cell_size]);
                }
                if base || cell_chance(&s, x, y, "light", 0.72) {
                    let state = if base {
                        LightState::Working
                    } else if dark {
                        LightState::Dead
                    } else if self.dying && cell_chance(&s, x, y, "dying", 0.08) {
                        LightState::Dying
                    } else if self.flicker && cell_chance(&s, x, y, "flicker", 0.15) {
                        LightState::Flickering
                    } else {
                        LightState::Working
                    };
                    p.lights.push((at, state));
                }
                if !base && cell_chance(&s, x, y, "stain", self.stains * 0.5) {
                    p.stains.push(at);
                }
            }
        }
        p
    }

    /// How many of the place's cells can be walked to from the spawn's, and how many there are.
    pub fn reachable(&self) -> (usize, usize) {
        let s = self.settings();
        let p = self.plan();
        let ([lo_x, lo_y], [hi_x, hi_y]) = p.cells;
        let total = ((hi_x - lo_x + 1) * (hi_y - lo_y + 1)) as usize;
        let mut seen = std::collections::HashSet::new();
        let mut todo = vec![(0, 0)];
        seen.insert((0, 0));
        while let Some((x, y)) = todo.pop() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < lo_x || ny < lo_y || nx > hi_x || ny > hi_y || seen.contains(&(nx, ny)) {
                    continue;
                }
                // A wall between them (unless the forward base took it away).
                let edge = match (dx, dy) {
                    (1, 0) => [(nx as f32) * s.cell_size, (y as f32 + 0.5) * s.cell_size],
                    (-1, 0) => [(x as f32) * s.cell_size, (y as f32 + 0.5) * s.cell_size],
                    (0, 1) => [(x as f32 + 0.5) * s.cell_size, (ny as f32) * s.cell_size],
                    _ => [(x as f32 + 0.5) * s.cell_size, (y as f32) * s.cell_size],
                };
                if hearth_levelgen::blocked(&s, x, y, dx, dy) && !self.in_base(edge[0], edge[1]) {
                    continue;
                }
                seen.insert((nx, ny));
                todo.push((nx, ny));
            }
        }
        (seen.len(), total)
    }

    /// The shortest clear look from the spawn along the four ways (metres): how far you see when you arrive.
    pub fn clear_view(&self) -> f32 {
        let s = self.settings();
        let p = self.plan();
        let ([lo_x, lo_y], [hi_x, hi_y]) = p.cells;
        let mut least = f32::MAX;
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (mut x, mut y) = (0, 0);
            let mut cells = 0;
            loop {
                let (nx, ny) = (x + dx, y + dy);
                let edge = match (dx, dy) {
                    (1, 0) => [(nx as f32) * s.cell_size, (y as f32 + 0.5) * s.cell_size],
                    (-1, 0) => [(x as f32) * s.cell_size, (y as f32 + 0.5) * s.cell_size],
                    (0, 1) => [(x as f32 + 0.5) * s.cell_size, (ny as f32) * s.cell_size],
                    _ => [(x as f32 + 0.5) * s.cell_size, (y as f32) * s.cell_size],
                };
                if nx < lo_x || ny < lo_y || nx > hi_x || ny > hi_y || (hearth_levelgen::blocked(&s, x, y, dx, dy) && !self.in_base(edge[0], edge[1])) || cells > 64 {
                    break;
                }
                x = nx;
                y = ny;
                cells += 1;
            }
            least = least.min((cells as f32 + 0.5) * s.cell_size);
        }
        least
    }

    /// Builds it under `top` (its children, made again): a solid grey box of floor, walls and pillars, the
    /// lights, the stains.
    pub fn build(&self, world: &mut World, top: Entity) {
        let old: Vec<Entity> = world.get::<hearth_world::Children>(top).map(|c| c.0.clone()).unwrap_or_default();
        for c in old {
            world.despawn(c);
        }
        let plan = self.plan();
        let s = self.settings();
        let ([lo_x, lo_y], [hi_x, hi_y]) = plan.cells;
        let (x0, y0) = (lo_x as f32 * s.cell_size, lo_y as f32 * s.cell_size);
        let (w, d) = ((hi_x - lo_x + 1) as f32 * s.cell_size, (hi_y - lo_y + 1) as f32 * s.cell_size);
        let mut shape = WhiteBox::cube(Vec3::new(w, d, 0.2));
        for p in &mut shape.points {
            p[0] += x0 + w * 0.5;
            p[1] += y0 + d * 0.5;
            p[2] -= 0.1;
        }
        let h = self.wall_height.max(1.0);
        for [x, y, ww, dd] in &plan.walls {
            shape.join(&WhiteBox::cube(Vec3::new(*ww, *dd, h)), Vec3::new(*x, *y, 0.0));
        }
        for [x, y] in &plan.pillars {
            shape.join(&WhiteBox::cube(Vec3::new(0.6, 0.6, h)), Vec3::new(*x, *y, 0.0));
        }
        shape.color = [0.78, 0.72, 0.5, 1.0];
        shape.solid = true;
        let rooms = world.spawn_named("Rooms", Transform::default());
        world.insert(rooms, shape);
        let _ = world.set_parent(rooms, Some(top));
        for (k, ([x, y], state)) in plan.lights.iter().enumerate() {
            if *state == LightState::Dead {
                continue;
            }
            let e = world.spawn_named(&format!("Light {}", k + 1), Transform::at(Vec3::new(*x, *y, h - 0.15)));
            world.insert(e, Lamp { color: [1.0, 0.95, 0.78], intensity: 6.0, range: s.cell_size * 2.2, cone: None, shadows: false, size: 0.6, length: 0.0, width: 0.0 });
            match state {
                LightState::Flickering => world.insert(e, Flicker { speed: 2.0, depth: 0.8, base: None }),
                LightState::Dying => world.insert(e, Flicker { speed: 0.6, depth: 0.97, base: None }),
                _ => {}
            }
            let _ = world.set_parent(e, Some(top));
        }
        for (k, [x, y]) in plan.stains.iter().enumerate() {
            let e = world.spawn_named(&format!("Stain {}", k + 1), Transform { translation: Vec3::new(*x, *y, 0.0), scale: Vec3::new(2.0, 2.0, 0.6), ..Transform::default() });
            world.insert(e, Stain { seed: k as f32 + 1.0, ..Stain::default() });
            let _ = world.set_parent(e, Some(top));
        }
    }
}

/// The game's "generated levels" system: a level made to be different every run is built again with a new seed
/// the first time it runs.
pub fn system(w: &mut World) {
    // A script asked the rooms to shift: every generated level is built again with a new seed.
    let shift = w.remove_resource::<crate::scripting::ShiftRooms>().is_some();
    let tops: Vec<(Entity, GeneratedLevel)> = w.query::<GeneratedLevel>().filter(|(_, g)| shift || (g.new_seed_each_run && !g.built_this_run)).map(|(e, g)| (e, g.clone())).collect();
    for (e, mut g) in tops {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        g.seed = t ^ (e.index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        g.built_this_run = true;
        g.build(w, e);
        if let Some(x) = w.get_mut::<GeneratedLevel>(e) {
            *x = g;
        }
        w.update_transforms();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_is_dressed_connected_and_has_a_clear_base() {
        let g = GeneratedLevel::default();
        let p = g.plan();
        assert!(!p.walls.is_empty() && !p.lights.is_empty());
        assert_eq!(p, g.plan(), "the same seed, the same place");
        let (reach, total) = g.reachable();
        assert_eq!(reach, total, "every cell can be walked to");
        assert!(g.clear_view() >= g.base_size * 0.5 - g.cell_size, "the forward base is clear: {}", g.clear_view());
        assert!(p.walls.iter().all(|w| !g.in_base(w[0], w[1])), "no wall in the base");
        let lit = |g: &GeneratedLevel| g.plan().lights.iter().filter(|l| l.1 == LightState::Dead).count();
        assert!(lit(&GeneratedLevel { darkness: 0.9, ..g.clone() }) > lit(&GeneratedLevel { darkness: 0.1, ..g.clone() }), "darker: more dead lights");
        assert!(GeneratedLevel { flicker: false, ..g.clone() }.plan().lights.iter().all(|l| l.1 != LightState::Flickering));
        let mut w = World::new();
        let top = w.spawn_named("Generated level", Transform::default());
        g.build(&mut w, top);
        let n = w.get::<hearth_world::Children>(top).map(|c| c.0.len()).unwrap_or(0);
        g.build(&mut w, top);
        assert_eq!(w.get::<hearth_world::Children>(top).map(|c| c.0.len()).unwrap_or(0), n, "built again, not twice");
        assert!(w.query::<Lamp>().count() > 0 && w.query::<WhiteBox>().count() == 1);
    }
}
