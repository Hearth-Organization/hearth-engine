//! What people say when they're spoken to: written lines (`voices/lines.json`: the game's own), picked by who's talking,
//! their trade, their land, their temper, and what's going on. Each has their own handful, in their own order.

use hearth_game::folk::Someone;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Default)]
struct Line {
    id: String,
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
    voices: Vec<Voice>,
    /// Those known by name, and their voice.
    known: HashMap<String, String>,
    /// Where the takes are: `<voice>/<line>.ogg` (`tools/record_voices.py` in Neverdeep's own repo makes them).
    sound: PathBuf,
    /// What's been worked out: who and which turn, to what they say and its take.
    said: RefCell<HashMap<(String, usize), (String, Option<Take>)>>,
}

/// A voice there is (`voices/voices.json`), and whom it suits.
struct Voice {
    id: String,
    man: bool,
    old: bool,
    child: bool,
    pitch: f32,
    peoples: Vec<String>,
    trades: Vec<String>,
    tones: Vec<String>,
}

/// A line recorded: its file, and how high it's played.
#[derive(Clone, Debug)]
pub struct Take {
    pub file: PathBuf,
    pub pitch: f32,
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
            Line { id: word(&l["id"]), text: word(&l["text"]), trade: those(&w["trade"]), people: those(&w["people"]), land: those(&w["continent"]), region: word(&l["region"]), tone: word(&w["tone"]), when: word(&l["when"]) }
        }).filter(|l| l.region.is_empty() || l.region == region).filter(|l| l.land.is_empty() || l.land.iter().any(|c| c == continent)).collect();
        let mut tones: Vec<String> = lines.iter().map(|l| l.tone.clone()).collect();
        tones.sort_unstable();
        tones.dedup();
        eprintln!("{} things people here say", lines.len());
        let dir = file.parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
        let read = |n: &str| -> Value { std::fs::read_to_string(dir.join(n)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() };
        let voices = read("voices.json")["voices"].as_array().into_iter().flatten().map(|v| {
            let (sex, age, f) = (word(&v["sex"]), word(&v["age"]), &v["fits"]);
            Voice { id: word(&v["id"]), man: matches!(sex.as_str(), "man" | "boy"), old: age == "old", child: age == "child", pitch: v["pitch"].as_f64().unwrap_or(0.0) as f32, peoples: those(&f["peoples"]), trades: those(&f["trades"]), tones: those(&f["tones"]) }
        }).filter(|v| !v.child).collect();
        let known = read("known.json")["people"].as_array().into_iter().flatten().map(|k| (word(&k["name"]), word(&k["voice"]))).collect();
        Talk { lines, tones, voices, known, sound: dir.join("sound"), said: RefCell::default() }
    }

    /// The voice they've had all their life.
    fn voice(&self, who: &Someone) -> Option<&Voice> {
        if let Some(v) = self.known.get(&who.name) {
            return self.voices.iter().find(|x| x.id == *v);
        }
        let mut fit: Vec<&Voice> = self.voices.iter().filter(|v| v.man == who.man && v.old == who.old && (v.peoples.is_empty() || v.peoples.iter().any(|p| p == who.people.name()))).collect();
        let own: Vec<&Voice> = fit.iter().copied().filter(|v| v.trades.contains(&who.trade)).collect();
        if !own.is_empty() {
            fit = own;
        }
        (!fit.is_empty()).then(|| fit[number(&who.name, 91) % fit.len()])
    }

    /// The `turn`th thing `who` says since she came up to them, and its take when there's one.
    pub fn line(&self, who: &Someone, turn: usize, hurt: bool, night: bool) -> (String, Option<Take>) {
        let key = (who.name.clone(), turn);
        if let Some(s) = self.said.borrow().get(&key) {
            return s.clone();
        }
        let done = self.choose(who, turn, hurt, night);
        self.said.borrow_mut().insert(key, done.clone());
        done
    }

    /// Something for a moment of its own (`farewell`, `thanks`), as they'd say it.
    pub fn moment(&self, who: &Someone, when: &str) -> Option<(String, Option<Take>)> {
        let of: Vec<&Line> = self.lines.iter().filter(|l| l.when == when).filter(|l| l.people.is_empty() || l.people.iter().any(|p| p == who.people.name())).filter(|l| l.trade.is_empty() || l.trade.contains(&who.trade)).collect();
        if of.is_empty() { return None }
        let voice = self.voice(who);
        let first = number(&who.name, 17) % of.len();
        let take = |l: &Line| { let v = voice?; let file = self.sound.join(&v.id).join(format!("{}.ogg", l.id)); file.exists().then(|| Take { file, pitch: 1.0 + (v.pitch + (number(&who.name, 5) % 61) as f32 / 10.0 - 3.0).clamp(-12.0, 12.0) / 100.0 }) };
        Some((0..of.len()).map(|k| of[(first + k) % of.len()]).find_map(|l| take(l).map(|t| (l.text.clone(), Some(t)))).unwrap_or_else(|| (of[first].text.clone(), None)))
    }

    /// (`hurt`: she's badly hurt; `night`: it's dark out.)
    fn choose(&self, who: &Someone, turn: usize, hurt: bool, night: bool) -> (String, Option<Take>) {
        if self.lines.is_empty() || !who.says.is_empty() {
            return (who.talk(turn).to_string(), None);
        }
        let voice = self.voice(who);
        let take = |l: &Line| {
            let v = voice?;
            let file = self.sound.join(&v.id).join(format!("{}.ogg", l.id));
            // (each their own shade of it, up to 3 % either way)
            file.exists().then(|| Take { file, pitch: 1.0 + (v.pitch + (number(&who.name, 5) % 61) as f32 / 10.0 - 3.0).clamp(-12.0, 12.0) / 100.0 })
        };
        let own = format!("{}{}", who.name, who.trade);
        let tones = voice.map(|v| &v.tones).filter(|t| !t.is_empty()).unwrap_or(&self.tones);
        let tone = &tones[number(&own, 1) % tones.len()];
        let when: &[&str] = match turn { 0 if hurt => &["low-health"], 0 if night => &["night", "greet"], 0 => &["greet"], t if t % 3 == 2 => &["work", "gossip"], _ => &["gossip"] };
        // their own trade's, land's and temper's first; anybody's when there's nothing nearer
        for near in (0..4).rev() {
            let of: Vec<&Line> = self.lines.iter().filter(|l| when.contains(&l.when.as_str())).filter(|l| l.people.is_empty() || l.people.iter().any(|p| p == who.people.name())).filter(|l| l.trade.is_empty() || l.trade.contains(&who.trade)).filter(|l| match near { 3 => l.tone == *tone && (!l.trade.is_empty() || !l.region.is_empty() || !l.land.is_empty()), 2 => l.tone == *tone, 1 => !l.region.is_empty() || !l.trade.is_empty(), _ => true }).collect();
            // (too few to choose from and everyone says the same thing)
            if of.len() > if near > 0 { 3 } else { 0 } {
                let first = number(&own, 7 + turn % 6) % of.len();
                // (one that's been recorded, when any has)
                return (0..of.len()).map(|k| of[(first + k) % of.len()]).find_map(|l| take(l).map(|t| (l.text.clone(), Some(t)))).unwrap_or_else(|| (of[first].text.clone(), None));
            }
        }
        (who.talk(turn).to_string(), None)
    }
}
