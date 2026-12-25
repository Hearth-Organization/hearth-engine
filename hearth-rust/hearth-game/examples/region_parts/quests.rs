//! What people ask of her: written by hand (`quests.json`, by region), given and thanked for by people of the place. How far she
//! is with each is kept with her life (`hud::Life`).

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Quest {
    pub id: String,
    pub name: String,
    pub giver: String,
    /// Any monster with one of these in its name counts; how many of them; what to do, in a few words; and where (feet).
    pub beat: Vec<String>,
    pub many: u32,
    pub what: String,
    pub at: [f64; 2],
    /// The lair it's about, by name (its place in the land comes before `at`).
    #[serde(default)]
    pub lair: String,
    pub crowns: u32,
    pub learn: u32,
    pub potions: u32,
    pub torches: u32,
    pub asks: String,
    pub still: String,
    pub thanks: String,
}

impl Quest {
    pub fn counts(&self, monster: &str) -> bool {
        let m = monster.to_lowercase();
        self.beat.iter().any(|b| m.contains(b.as_str()))
    }

    pub fn reward(&self) -> String {
        let mut out = vec![format!("{} crowns", self.crowns)];
        let some = |n: u32, one: &str| match n { 0 => None, 1 => Some(format!("a {one}")), n => Some(format!("{n} {one}{}", if one.ends_with('h') { "es" } else { "s" })) };
        out.extend(some(self.potions, "potion"));
        out.extend(some(self.torches, "torch"));
        out.join(", ")
    }
}

/// How far she is with one: how many so far, and whether it's been thanked for.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, Deserialize)]
pub struct Taken { pub count: u32, #[serde(default)] pub done: bool }

/// Every quest there is, wherever its giver lives.
pub fn all() -> Vec<Quest> {
    let all: std::collections::BTreeMap<String, Vec<Quest>> = serde_json::from_str(include_str!("quests.json")).expect("quests.json");
    all.into_values().flatten().collect()
}

/// What anybody might say when she asks for work or about the Neverdeep (`sayings.json`; every voice has them recorded).
#[derive(Deserialize)]
pub struct Sayings { pub deep: Vec<String>, pub marked: String, pub fair: String, pub done: String, pub nothing: String, pub other: String, pub roads: String }

pub fn sayings() -> &'static Sayings {
    static S: std::sync::OnceLock<Sayings> = std::sync::OnceLock::new();
    S.get_or_init(|| serde_json::from_str(include_str!("sayings.json")).expect("sayings.json"))
}

/// What somebody knows about the Neverdeep: always the same for the same person.
pub fn of_the_deep(who: &str) -> &'static str {
    let d = &sayings().deep;
    &d[who.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % d.len()]
}

/// Every line of the quests and sayings, and what its take is called.
pub fn spoken() -> Vec<(String, String)> {
    let s = sayings();
    let mut out: Vec<(String, String)> = s.deep.iter().enumerate().map(|(k, t)| (format!("say-deep-{}", k + 1), t.clone())).collect();
    out.extend([("marked", &s.marked), ("fair", &s.fair), ("done", &s.done), ("nothing", &s.nothing), ("other", &s.other), ("roads", &s.roads)].map(|(k, t)| (format!("say-{k}"), t.clone())));
    for q in all() { out.extend([("asks", q.asks), ("still", q.still), ("thanks", q.thanks)].map(|(k, t)| (format!("quest-{}-{k}", q.id), t))) }
    out
}
