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

/// What anybody knows about the Neverdeep.
pub fn of_the_deep(who: &str) -> &'static str {
    const KNOWN: [&str; 9] = [
        "It goes down. That's all anyone agrees on. My uncle says it goes down and then sideways.",
        "Seven lands on top and one dark underneath joining the lot. You could walk from here to the ice and never see the sun.",
        "People go in for gold. The ones who come out don't talk about gold.",
        "They say the first floor is safe. They say that about most first floors.",
        "Take a torch. Then take another one. It's the second one everybody forgets.",
        "Things are born down there. Not hatched, not raised. One day the dark just has eyes in it.",
        "There's folk living in it, you know. Shops and all. I wouldn't ask what's in the soup.",
        "My gran heard it breathing once, through a well. We drink from the river now.",
        "Nobody's found the bottom. Nobody who came back to say so, anyway.",
    ];
    KNOWN[who.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % KNOWN.len()]
}
