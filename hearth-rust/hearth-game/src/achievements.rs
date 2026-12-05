//! Achievements, local players and presence (Achievements, LocalUser, Presence).
//!
//! - **Achievements**: each with a goal (1 for "do it once", more for "find 3 keys"), progress kept per player in
//!   `achievements.json` in that player's folder (atomic, a backup, never saved over a file that couldn't be read);
//!   unlocking one shows "Achievement unlocked" for a few seconds.
//! - **Local players**: up to four people on one machine (couch co-op), each with a name, a controller and their own
//!   folder for saves and achievements.
//! - **Presence**: what the game is doing now ("In Level 37: the pools"), written for Hearth OS to show (Hearth
//!   Link, friends) to `$XDG_RUNTIME_DIR/hearth-presence.json`.
//!
//! `achievements::setup(&mut game, folder)` turns it on; games then call `unlock` and `add`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hearth_world::World;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Achievement {
    pub id: String,
    pub name: String,
    pub about: String,
    /// 1: once. More: a count to reach.
    pub goal: u32,
    /// Not shown until unlocked.
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub name: String,
    /// Which controller (0 is the keyboard and mouse, or the first pad).
    pub pad: usize,
    pub folder: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct Achievements {
    pub list: Vec<Achievement>,
    /// For each player (by name): progress, and when each was unlocked (seconds since 1970).
    progress: BTreeMap<String, BTreeMap<String, u32>>,
    unlocked: BTreeMap<String, BTreeMap<String, u64>>,
    pub players: Vec<Player>,
    /// Why a player's file couldn't be read (nothing is saved over it).
    pub problems: BTreeMap<String, String>,
    /// "Achievement unlocked" notes being shown: (player, achievement, seconds left).
    pub showing: Vec<(String, String, f32)>,
    pub presence: String,
    /// The list screen is open (the pause menu or the `achievements_screen` command opens it).
    pub screen_open: bool,
    /// The first player's progress since the store last took it (id, now, goal), for Steam (store_link.rs).
    changes: Vec<(String, u32, u32)>,
}

/// One line of the list screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: String,
    pub about: String,
    pub done: bool,
    pub progress: u32,
    pub goal: u32,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Achievements {
    /// What the list screen shows for a player: unlocked ones first, then the rest by how near they are; hidden
    /// ones stay "???" until they're unlocked.
    pub fn lines(&self, player: &str) -> Vec<Line> {
        let mut out: Vec<Line> = self
            .list
            .iter()
            .map(|x| {
                let done = self.is_unlocked(player, &x.id);
                let secret = x.hidden && !done;
                Line {
                    name: if secret { "???".into() } else { x.name.clone() },
                    about: if secret { "A secret: keep playing.".into() } else { x.about.clone() },
                    done,
                    progress: if done { x.goal } else { self.progress(player, &x.id) },
                    goal: x.goal,
                }
            })
            .collect();
        out.sort_by(|a, b| b.done.cmp(&a.done).then((b.progress as f32 / b.goal.max(1) as f32).total_cmp(&(a.progress as f32 / a.goal.max(1) as f32))));
        out
    }

    pub fn define(&mut self, id: &str, name: &str, about: &str, goal: u32) {
        self.list.retain(|a| a.id != id);
        self.list.push(Achievement { id: id.into(), name: name.into(), about: about.into(), goal: goal.max(1), hidden: false });
    }

    /// Adds a player (a folder of their own under `folder`), reading what they've unlocked so far.
    pub fn join(&mut self, name: &str, pad: usize, folder: &Path) -> &Player {
        let dir = folder.join(name.to_lowercase().replace(' ', "-"));
        self.players.retain(|p| p.name != name);
        self.players.push(Player { name: name.into(), pad, folder: dir.clone() });
        match hearth_save::load(&dir.join("achievements.json")) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => {
                let progress = serde_json::from_value(v["progress"].clone()).unwrap_or_default();
                let unlocked = serde_json::from_value(v["unlocked"].clone()).unwrap_or_default();
                self.progress.insert(name.into(), progress);
                self.unlocked.insert(name.into(), unlocked);
                self.problems.remove(name);
            }
            hearth_save::Loaded::Missing => {
                self.progress.entry(name.into()).or_default();
                self.unlocked.entry(name.into()).or_default();
            }
            hearth_save::Loaded::Broken(why) => {
                self.problems.insert(name.into(), why);
            }
        }
        self.players.last().expect("just added")
    }

    pub fn leave(&mut self, name: &str) {
        self.players.retain(|p| p.name != name);
    }

    fn first_player(&self) -> String {
        self.players.first().map(|p| p.name.clone()).unwrap_or_else(|| "Player".into())
    }

    pub fn is_unlocked(&self, player: &str, id: &str) -> bool {
        self.unlocked.get(player).is_some_and(|u| u.contains_key(id))
    }

    pub fn progress(&self, player: &str, id: &str) -> u32 {
        self.progress.get(player).and_then(|p| p.get(id)).copied().unwrap_or(0)
    }

    /// Moves an achievement on by `n` for a player (unlocking it at its goal). Returns whether it unlocked now.
    pub fn add(&mut self, player: &str, id: &str, n: u32) -> bool {
        let Some(goal) = self.list.iter().find(|a| a.id == id).map(|a| a.goal) else { return false };
        if self.is_unlocked(player, id) {
            return false;
        }
        let p = self.progress.entry(player.into()).or_default().entry(id.into()).or_insert(0);
        *p = (*p + n).min(goal);
        let done = *p >= goal;
        let now_at = *p;
        if self.players.first().is_none_or(|f| f.name == player) {
            self.changes.push((id.to_string(), now_at, goal));
        }
        if done {
            self.unlocked.entry(player.into()).or_default().insert(id.into(), now());
            self.showing.push((player.into(), id.into(), 4.0));
        }
        self.save(player);
        done
    }

    pub fn unlock(&mut self, player: &str, id: &str) -> bool {
        let goal = self.list.iter().find(|a| a.id == id).map(|a| a.goal).unwrap_or(1);
        self.add(player, id, goal)
    }

    fn save(&mut self, player: &str) {
        if self.problems.contains_key(player) {
            return;
        }
        let Some(dir) = self.players.iter().find(|p| p.name == player).map(|p| p.folder.clone()) else { return };
        let v = serde_json::json!({ "progress": self.progress.get(player), "unlocked": self.unlocked.get(player) });
        if let Err(e) = hearth_save::save_changes(&dir.join("achievements.json"), &v) {
            self.problems.insert(player.into(), e);
        }
    }

    /// The first player's progress since last asked (for the store the game runs from).
    pub fn take_changes(&mut self) -> Vec<(String, u32, u32)> {
        std::mem::take(&mut self.changes)
    }

    /// What the game is doing now, for Hearth OS to show.
    pub fn set_presence(&mut self, text: &str) {
        self.presence = text.to_string();
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let players: Vec<&str> = self.players.iter().map(|p| p.name.as_str()).collect();
        let v = serde_json::json!({ "status": text, "players": players, "since": now() });
        let _ = hearth_save::write_atomic(&dir.join("hearth-presence.json"), v.to_string().as_bytes());
    }
}

/// Turns achievements on for a game: players' folders under `folder`, the "Achievement unlocked" notes, and the
/// console's `achievements` and `unlock` commands.
pub fn setup(game: &mut crate::Game, folder: &Path) {
    let mut a = Achievements::default();
    a.join("Player", 0, folder);
    game.world.insert_resource(a);
    if let Some(c) = game.world.resource_mut::<crate::console::Console>() {
        c.command("achievements", "lists the achievements and who has them", list);
        c.command("unlock", "unlock ID: unlocks an achievement for the first player", unlock_cmd);
        c.command("achievements_screen", "opens or closes the achievements screen", |w: &mut World, _: &[&str]| {
            let Some(a) = w.resource_mut::<Achievements>() else { return "achievements are off".into() };
            a.screen_open = !a.screen_open;
            if a.screen_open { "achievements screen open".into() } else { "achievements screen closed".into() }
        });
    }
    game.add_ui("achievements", layer);
    // Steam too, when the game runs from it (store_link.rs).
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
    game.world.insert_resource(crate::store_link::StoreLink::find(&dir));
    game.update.add("store link", crate::store_link::system);
    if let Some(c) = game.world.resource_mut::<crate::console::Console>() {
        c.command("store", "where achievements go (Steam when the game runs from it)", crate::store_link::console_command);
    }
}

fn list(w: &mut World, _: &[&str]) -> String {
    let Some(a) = w.resource::<Achievements>() else { return "achievements are off".into() };
    let mut out = String::new();
    for x in &a.list {
        let who: Vec<String> = a.players.iter().map(|p| if a.is_unlocked(&p.name, &x.id) { format!("{}: yes", p.name) } else { format!("{}: {}/{}", p.name, a.progress(&p.name, &x.id), x.goal) }).collect();
        out.push_str(&format!("{} ({}): {}\n", x.name, x.id, who.join(", ")));
    }
    out.trim_end().to_string()
}

fn unlock_cmd(w: &mut World, args: &[&str]) -> String {
    let Some(a) = w.resource_mut::<Achievements>() else { return "achievements are off".into() };
    let Some(id) = args.first() else { return "unlock ID".into() };
    let p = a.first_player();
    if a.unlock(&p, id) { format!("unlocked {id} for {p}") } else { format!("{id} isn't an achievement, or {p} has it already") }
}

/// The "Achievement unlocked" notes, bottom right, a few seconds each; and the list screen when it's open.
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let Some(a) = w.resource_mut::<Achievements>() else { return };
    if a.screen_open {
        let player = a.first_player();
        let lines = a.lines(&player);
        let got = lines.iter().filter(|l| l.done).count();
        let mut open = true;
        egui::Window::new(format!("Achievements: {got} of {}", lines.len())).open(&mut open).collapsible(false).default_width(420.0).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for l in &lines {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(if l.done { "★" } else { "☆" }).size(20.0).color(if l.done { egui::Color32::from_rgb(0xF0, 0x8C, 0x3C) } else { egui::Color32::from_gray(110) }));
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&l.name).strong());
                            ui.label(egui::RichText::new(&l.about).color(egui::Color32::from_gray(180)));
                            if !l.done && l.goal > 1 {
                                ui.add(egui::ProgressBar::new(l.progress as f32 / l.goal as f32).text(format!("{} / {}", l.progress, l.goal)).desired_width(260.0));
                            }
                        });
                    });
                    ui.separator();
                }
            });
        });
        a.screen_open = open;
    }
    for s in &mut a.showing {
        s.2 -= dt;
    }
    a.showing.retain(|s| s.2 > 0.0);
    let notes: Vec<(String, Achievement)> = a.showing.iter().filter_map(|(p, id, _)| a.list.iter().find(|x| &x.id == id).map(|x| (p.clone(), x.clone()))).collect();
    let several = a.players.len() > 1;
    let screen = ui.ctx().content_rect();
    for (k, (player, x)) in notes.iter().enumerate() {
        egui::Area::new(egui::Id::unique(("achievement", k))).fixed_pos(egui::pos2(screen.right() - 340.0, screen.bottom() - 90.0 - k as f32 * 76.0)).fade_in(false).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(egui::Color32::from_rgba_unmultiplied(20, 16, 12, 235)).stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(0xF0, 0x8C, 0x3C))).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
                ui.set_width(300.0);
                ui.label(egui::RichText::new(if several { format!("Achievement unlocked · {player}") } else { "Achievement unlocked".to_string() }).small().color(egui::Color32::from_rgb(0xF0, 0x8C, 0x3C)));
                ui.label(egui::RichText::new(&x.name).strong().size(16.0).color(egui::Color32::WHITE));
                ui.label(egui::RichText::new(&x.about).color(egui::Color32::from_gray(190)));
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hearth-ach-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn achievements_are_kept_per_player() {
        let d = dir("keep");
        let mut a = Achievements::default();
        a.define("keys", "Key ring", "Find three keys", 3);
        a.define("noclip", "Out of bounds", "Fall through the world", 1);
        a.join("Dragon", 0, &d);
        a.join("Guest", 1, &d);
        assert!(!a.add("Dragon", "keys", 2));
        assert!(a.add("Dragon", "keys", 5), "the goal is reached");
        assert!(!a.add("Dragon", "keys", 1), "only once");
        assert!(a.unlock("Guest", "noclip"));
        assert!(!a.is_unlocked("Guest", "keys"));
        assert_eq!(a.showing.len(), 2);
        // Read back by a fresh game.
        let mut b = Achievements::default();
        b.define("keys", "Key ring", "Find three keys", 3);
        b.join("Dragon", 0, &d);
        b.join("Guest", 1, &d);
        assert!(b.is_unlocked("Dragon", "keys") && b.is_unlocked("Guest", "noclip") && !b.is_unlocked("Dragon", "noclip"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_list_screen_shows_done_first_and_keeps_secrets() {
        let d = dir("list");
        let mut a = Achievements::default();
        a.define("keys", "Key ring", "Find three keys", 3);
        a.define("door", "Doorman", "Open a door", 1);
        a.define("noclip", "Out of bounds", "Fall through the world", 1);
        a.list[2].hidden = true;
        a.join("Dragon", 0, &d);
        a.unlock("Dragon", "door");
        a.add("Dragon", "keys", 2);
        let l = a.lines("Dragon");
        assert_eq!(l.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Doorman", "Key ring", "???"]);
        assert!(l[0].done && (l[1].progress, l[1].goal) == (2, 3));
        a.unlock("Dragon", "noclip");
        assert!(a.lines("Dragon").iter().any(|x| x.name == "Out of bounds" && x.done), "shown once it's unlocked");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_broken_file_is_never_saved_over() {
        let d = dir("broken");
        std::fs::create_dir_all(d.join("dragon")).unwrap();
        std::fs::write(d.join("dragon/achievements.json"), "{ nope").unwrap();
        let mut a = Achievements::default();
        a.define("keys", "Key ring", "Find three keys", 1);
        a.join("Dragon", 0, &d);
        assert!(a.problems.contains_key("Dragon"));
        a.unlock("Dragon", "keys");
        assert_eq!(std::fs::read_to_string(d.join("dragon/achievements.json")).unwrap(), "{ nope");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn presence_is_written_for_hearth_os() {
        let d = dir("presence");
        std::fs::create_dir_all(&d).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &d);
        let mut a = Achievements::default();
        a.join("Dragon", 0, &d);
        a.set_presence("In Level 37: the pools");
        let v: Value = serde_json::from_slice(&std::fs::read(d.join("hearth-presence.json")).unwrap()).unwrap();
        assert_eq!(v["status"], "In Level 37: the pools");
        assert_eq!(v["players"][0], "Dragon");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
