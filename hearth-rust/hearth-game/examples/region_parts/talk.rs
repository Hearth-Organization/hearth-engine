//! What people say when they're spoken to: written lines (`voices/lines.json`: the game's own), picked by who's talking,
//! their trade, their land, their temper, and what's going on. Each has their own handful, in their own order.

use hearth_game::folk::Someone;
use serde_json::Value;

#[derive(Default)]
struct Line {
    text: String,
    trade: Vec<String>,
    people: Vec<String>,
    land: Vec<String>,
    region: String,
    tone: String,
    when: String,
}

#[derive(Default)]
pub struct Talk {
    lines: Vec<Line>,
    tones: Vec<String>,
    continent: String,
    region: String,
}

fn word(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// Which it's for (none: any).
fn those(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(word).collect()).unwrap_or_default()
}

fn number(s: &str, k: usize) -> usize {
    let mut h = s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |a, b| (a ^ b as u64).wrapping_mul(0x100_0000_01b3)) ^ (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h = (h ^ (h >> 31)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    (h ^ (h >> 32)) as usize
}

impl Talk {
    /// `region`: the file's name without its end.
    pub fn read(file: &std::path::Path, continent: &str, region: &str) -> Talk {
        let v: Value = std::fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let lines: Vec<Line> = v["lines"].as_array().into_iter().flatten().filter(|l| l["who"].get("foe").is_none() && l["who"].get("role").is_none() && l.get("about").is_none_or(|a| a.is_null())).map(|l| {
            let w = &l["who"];
            Line { text: word(&l["text"]), trade: those(&w["trade"]), people: those(&w["people"]), land: those(&w["continent"]), region: word(&l["region"]), tone: word(&w["tone"]), when: word(&l["when"]) }
        }).filter(|l| l.region.is_empty() || l.region == region).filter(|l| l.land.is_empty() || l.land.iter().any(|c| c == continent)).collect();
        let mut tones: Vec<String> = lines.iter().map(|l| l.tone.clone()).collect();
        tones.sort_unstable();
        tones.dedup();
        eprintln!("{} things people here say", lines.len());
        Talk { lines, tones, continent: continent.into(), region: region.into() }
    }

    /// The `turn`th thing `who` says since she came up to them (`hurt`: she's badly hurt; `night`: it's dark out).
    pub fn says(&self, who: &Someone, turn: usize, hurt: bool, night: bool) -> String {
        let _ = (&self.continent, &self.region);
        if self.lines.is_empty() || !who.says.is_empty() {
            return who.talk(turn).to_string();
        }
        let own = format!("{}{}", who.name, who.trade);
        let tone = &self.tones[number(&own, 1) % self.tones.len()];
        let when: &[&str] = match turn { 0 if hurt => &["low-health"], 0 if night => &["night", "greet"], 0 => &["greet"], t if t % 3 == 2 => &["work", "gossip"], _ => &["gossip"] };
        // their own trade's, land's and temper's first; anybody's when there's nothing nearer
        for near in (0..4).rev() {
            let of: Vec<&Line> = self.lines.iter().filter(|l| when.contains(&l.when.as_str())).filter(|l| l.people.is_empty() || l.people.iter().any(|p| p == who.people.name())).filter(|l| l.trade.is_empty() || l.trade.contains(&who.trade)).filter(|l| match near { 3 => l.tone == *tone && (!l.trade.is_empty() || !l.region.is_empty() || !l.land.is_empty()), 2 => l.tone == *tone, 1 => !l.region.is_empty() || !l.trade.is_empty(), _ => true }).collect();
            // (too few to choose from and everyone says the same thing)
            if of.len() > if near > 0 { 3 } else { 0 } {
                return of[number(&own, 7 + turn % 6) % of.len()].text.clone();
            }
        }
        who.talk(turn).to_string()
    }
}
