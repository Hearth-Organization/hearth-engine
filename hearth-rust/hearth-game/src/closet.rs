//! What a town wears. Each town's shops have designs of their own, picked by its number out of all the tailors and
//! smiths can make (`hearth_charmaker::garments`), to suit its weather; each person picks their own things from them.

use crate::folk::Dice;
use hearth_charmaker::garments::{how_long, item, sleeve_room};

/// One town's clothes for women or for men, by the names of their designs.
#[derive(Clone, Debug, Default)]
pub struct Closet {
    pub man: bool,
    /// Coats and cloaks when it's cold, hardly any when it's hot (-1 to 1).
    warm: f32,
    tops: Vec<String>,
    /// Tops for tucking into a skirt.
    tucked: Vec<String>,
    gowns: Vec<String>,
    /// Trousers, and the same tucked into high boots.
    pants: Vec<String>,
    skirts: Vec<String>,
    vests: Vec<String>,
    coats: Vec<String>,
    cloaks: Vec<String>,
    aprons: Vec<String>,
    low: Vec<String>,
    high: Vec<String>,
    hats: Vec<String>,
    arms: Vec<String>,
    /// The watch: whole suits, plain, better and their captain's.
    suits: Vec<Vec<String>>,
    /// Ways of wearing the whole head, and things to add to one.
    pub heads: Vec<String>,
    adds: Vec<String>,
}

fn some(d: &mut Dice, kind: &str, n: usize) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    while v.len() < n {
        let name = format!("{kind}{}", (d.unit() * 5000.0) as u32);
        if !v.contains(&name) {
            v.push(name);
        }
    }
    v
}

fn that(d: &mut Dice, kind: &str, n: usize, fits: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for _ in 0..n * 40 {
        if v.len() == n {
            break;
        }
        let name = format!("{kind}{}", (d.unit() * 5000.0) as u32);
        if fits(&name) && !v.contains(&name) {
            v.push(name);
        }
    }
    v
}

impl Closet {
    /// `size`: 1 for a city's choice of clothes, less for a village's.
    pub fn for_town(man: bool, continent: &str, seed: u64, size: f32) -> Closet {
        let d = &mut Dice::new(seed ^ if man { 0x3A17_0001 } else { 0x5E0E_0002 });
        let warm: f32 = match continent { "Sahrun" => 1.0, "Kaelthos" => 0.8, "Hrimgard" => -1.0, "Mordessa" => -0.5, _ => 0.0 };
        let n = |k: f32| (k * size).ceil() as usize;
        let snug = |s: &str| sleeve_room(s) < 0.020;
        let mut c = Closet { man, warm, ..Default::default() };
        c.tops = some(d, "tunics", n(if man { 12.0 } else { 7.0 }));
        c.tops.extend(that(d, "tunics", n(3.0), &snug));
        c.tops.extend(some(d, "shirt", n(if man { 6.0 } else { 3.0 })));
        c.tops.extend(that(d, "shirt", n(3.0), &snug));
        c.tops.extend(some(d, "jackets", n(if warm > 0.5 { 2.0 } else { 6.0 })));
        c.tops.extend(some(d, "wraps", n(4.0)));
        c.pants = some(d, "pants", n(if man { 9.0 } else { 6.0 }));
        if !man {
            c.tucked = some(d, "blouses", n(8.0));
            c.tucked.extend(some(d, "bodices", n(8.0)));
            c.tucked.extend(that(d, "shirt", n(2.0), &snug));
            c.skirts = some(d, "skirts", n(14.0));
            c.gowns = some(d, "dresses", n(16.0));
        }
        c.gowns.extend(some(d, "robes", n(if warm > 0.5 { 8.0 } else { 4.0 })));
        c.vests = some(d, "vests", n(5.0));
        c.coats = some(d, "coats", n(if warm > 0.5 { 1.0 } else { 5.0 }));
        c.cloaks = some(d, "cloaks", n(if warm > 0.5 { 2.0 } else { 6.0 }));
        c.aprons = some(d, "aprons", n(3.0));
        let tall = |s: &str| item(s).is_some_and(|i| i.covers.contains(&"shin"));
        c.low = that(d, "boots", n(4.0), &|s| !tall(s));
        c.high = that(d, "boots", n(5.0), &tall);
        c.hats = some(d, "hats", n(10.0));
        for (kind, k) in [("swords", 3.0), ("sabres", 1.0), ("daggers", 2.0), ("greatswords", 1.0), ("axes", 1.0), ("staffs", 3.0), ("bows", 1.0), ("maces", 1.0)] {
            c.arms.extend(some(d, kind, n(k)));
        }
        // the watch wears one town's armour, better the higher they've risen
        let hose = c.pants[0].clone() + "t";
        let boots = c.high[0].clone();
        for rank in 0..3 {
            let set = (d.unit() * 5000.0) as u32;
            let mut suit: Vec<String> = ["mail", "cuirass", "vambraces", "greaves", "helms"].iter().map(|k| format!("{k}{set}")).collect();
            if rank > 0 {
                suit.push(format!("pauldrons{set}"));
            }
            if rank == 2 {
                suit.push(c.cloaks[0].clone());
            }
            suit.extend([hose.clone(), boots.clone()]);
            c.suits.push(suit);
        }
        for kind in ["halberds", "spears", "swords", "shields"] {
            c.arms.extend(some(d, kind, 1).into_iter().map(|s| format!("watch {s}")));
        }
        for (kind, k) in if man { vec![("slick", 5.0), ("locs", 2.0), ("curls", 2.0), ("rows", 1.0), ("crest", 1.0), ("afro", 1.0)] } else { vec![("slick", 9.0), ("locs", 2.0), ("curls", 3.0), ("rows", 2.0), ("afro", 2.0)] } {
            c.heads.extend(some(d, kind, n(k)));
        }
        for (kind, k) in if man { vec![("ahoges", 2.0), ("tails", 2.0)] } else { vec![("twinbuns", 4.0), ("twintails", 3.0), ("twinbraids", 4.0), ("braids", 3.0), ("drills", 3.0), ("crowns", 3.0), ("ahoges", 2.0), ("sidelocks", 3.0)] } {
            c.adds.extend(some(d, kind, n(k)));
        }
        c
    }

    /// Every design there is in it, to be cut.
    pub fn all(&self) -> Vec<String> {
        let mut v: Vec<String> = [&self.tops, &self.gowns, &self.pants, &self.skirts, &self.vests, &self.coats, &self.cloaks, &self.aprons, &self.low, &self.high, &self.hats, &self.heads, &self.adds].into_iter().flatten().cloned().collect();
        v.extend(self.tucked.iter().cloned());
        v.extend(self.pants.iter().map(|p| format!("{p}t")));
        v.extend(self.arms.iter().map(|a| a.trim_start_matches("watch ").to_string()));
        v.extend(self.suits.iter().flatten().cloned());
        let mut had = std::collections::HashSet::new();
        v.retain(|n| had.insert(n.clone()));
        v
    }

    /// What one of the watch wears.
    fn watch(&self, d: &mut Dice) -> Vec<String> {
        let r = d.unit();
        let mut v = self.suits[if r < 0.62 { 0 } else if r < 0.92 { 1 } else { 2 }].clone();
        let mine = |k: &str| self.arms.iter().find_map(|a| a.strip_prefix("watch ").filter(|a| a.starts_with(k))).unwrap_or("swords1").to_string();
        match (d.unit() * 3.0) as u32 {
            0 => v.extend([mine("halberds"), mine("swords")]),
            1 => v.extend([mine("spears"), mine("shields")]),
            _ => v.extend([mine("swords"), mine("shields")]),
        }
        v
    }

    /// One person's clothes: always whole (a top and something below, or a gown; and shoes).
    pub fn dress(&self, d: &mut Dice, role: &str, old: bool) -> Vec<String> {
        if role == "guard" {
            return self.watch(d);
        }
        let court = role == "court";
        let mut v: Vec<String> = Vec::new();
        let r = d.unit();
        let gown = if self.man { if court { 0.35 } else if old || self.warm > 0.5 { 0.30 } else { 0.08 } } else if court { 0.75 } else { 0.38 };
        let mut coat = d.unit() < 0.16 - 0.45 * self.warm;
        let low;
        if r < gown {
            let g = d.pick(&self.gowns).clone();
            low = how_long(&g) > 0.7 || d.unit() < 0.5;
            v.push(g);
        } else if !self.man && r < gown + (1.0 - gown) * 0.58 {
            let s = d.pick(&self.skirts).clone();
            low = how_long(&s) > 0.7 || d.unit() < 0.45;
            v.extend([d.pick(&self.tucked).clone(), s]);
        } else {
            // (under a coat: something with close sleeves)
            let close: Vec<&String> = self.tops.iter().filter(|t| sleeve_room(t) < 0.020 && !t.starts_with("jackets")).collect();
            if coat && !close.is_empty() && !self.coats.is_empty() {
                v.push((*d.pick(&close)).clone());
                v.push(d.pick(&self.coats).clone());
                coat = false;
            } else {
                v.push(d.pick(&self.tops).clone());
            }
            low = d.unit() < 0.42;
            let p = d.pick(&self.pants);
            v.push(if low { p.clone() } else { format!("{p}t") });
        }
        v.push(d.pick(if low { &self.low } else { &self.high }).clone());
        let plain = v[0].starts_with("shirt") || v[0].starts_with("blouses");
        if coat && !self.cloaks.is_empty() {
            v.push(d.pick(&self.cloaks).clone());
        } else if plain && v.len() == 3 && d.unit() < 0.4 {
            v.push(d.pick(&self.vests).clone());
        } else if !court && v.len() == 3 && d.unit() < 0.14 {
            v.push(d.pick(&self.aprons).clone());
        }
        if !court && !old && d.unit() < 0.09 {
            // off to the guild
            let own: Vec<&String> = self.arms.iter().filter(|a| !a.starts_with("watch ")).collect();
            v.push((*d.pick(&own)).clone());
        }
        v
    }

    /// Their hair: one of our own heads (over a cut one's place), or None for one of the hand-made; and what's added, or
    /// a hat.
    pub fn hair(&self, d: &mut Dice, dark: bool, helmet: bool) -> (Option<String>, Vec<String>) {
        let textured = |h: &str| ["locs", "curls", "rows", "afro"].iter().any(|k| h.starts_with(k));
        let own = d.unit() < if dark { 0.62 } else { 0.30 };
        let head = own.then(|| {
            let of: Vec<&String> = self.heads.iter().filter(|h| if dark { textured(h) || d_half(h) } else { !textured(h) || h.starts_with("curls") }).collect();
            if of.is_empty() { self.heads[0].clone() } else { (*d.pick(&of)).clone() }
        });
        let mut more = Vec::new();
        if helmet {
            return (head, more);
        }
        if d.unit() < if self.warm.abs() > 0.5 { 0.30 } else { 0.15 } && !head.as_deref().is_some_and(|h| h.starts_with("afro") || h.starts_with("crest")) {
            more.push(d.pick(&self.hats).clone());
        } else if d.unit() < if self.man { 0.10 } else { 0.55 } {
            let lies = |a: &str| ["crowns", "ahoges", "sidelocks"].iter().any(|k| a.starts_with(k));
            let of: Vec<&String> = self.adds.iter().filter(|a| head.is_none() || head.as_deref().is_some_and(|h| h.starts_with("slick")) && lies(a)).collect();
            if !of.is_empty() {
                more.push((*d.pick(&of)).clone());
            }
        }
        (head, more)
    }
}

/// Some of the combed-back heads suit anyone.
fn d_half(h: &str) -> bool {
    h.bytes().last().is_some_and(|b| b % 3 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_charmaker::garments::Slot;

    #[test]
    fn everyone_is_dressed_and_hardly_two_alike() {
        for (man, land) in [(false, "Valdmere"), (true, "Valdmere"), (false, "Sahrun"), (true, "Hrimgard")] {
            let c = Closet::for_town(man, land, 42, 1.0);
            let all = c.all();
            assert!(all.iter().all(|n| item(n).is_some_and(|i| i.by.contains(&if man { "m" } else { "w" }))), "{all:?}");
            let mut seen = std::collections::HashSet::new();
            for k in 0..2000u64 {
                let mut d = Dice::new(k * 7 + 1);
                let role = ["folk", "folk", "folk", "court", "guard"][k as usize % 5];
                let v = c.dress(&mut d, role, k % 9 == 0);
                let has = |s: Slot| v.iter().any(|n| item(n).unwrap().slot == s);
                assert!(has(Slot::Gown) || has(Slot::Top) && has(Slot::Bottom), "{v:?}");
                assert!(has(Slot::Feet), "{v:?}");
                assert!(v.iter().all(|n| all.contains(n)), "{v:?}");
                let (h, more) = c.hair(&mut d, k % 2 == 0, false);
                assert!(h.iter().chain(&more).all(|n| all.contains(n)));
                if role == "folk" {
                    seen.insert((v, h, more));
                }
            }
            assert!(seen.len() > 1050, "{land}: only {} different of 1200", seen.len());
        }
        let (a, b) = (Closet::for_town(false, "Valdmere", 1, 1.0), Closet::for_town(false, "Valdmere", 2, 1.0));
        assert!(a.gowns.iter().filter(|g| b.gowns.contains(g)).count() < 3, "two towns, two tailors");
        assert_eq!(a.all(), Closet::for_town(false, "Valdmere", 1, 1.0).all());
    }
}
