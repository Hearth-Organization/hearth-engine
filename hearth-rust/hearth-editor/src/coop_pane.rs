//! The co-op test (HearthCoopPane), as approved: opening it plays the level and hosts it, so other computers (or a
//! second game window on this one) can join. Players: you, everyone joined (this computer or where from, their
//! ping, Ready or Joining) and the empty seats up to four; the join log; Test settings: the level, the seed every
//! player uses, starting together in the spawn room, fake network lag and packet loss, monsters on or off, and a
//! second window on this computer; Copy invite and Start for everyone.

use crate::look;
use crate::Editor;

/// Seats in a co-op test.
pub const SEATS: usize = 4;

pub struct CoopPane {
    pub port: u16,
    pub password: String,
    /// The join log: (clock time, what happened, worth a look).
    pub log: Vec<(String, String, bool)>,
    pub seed: u64,
    pub together: bool,
    pub lag_ms: f32,
    pub loss: f32,
    /// Interest management: metres each player is sent around their own thing (0: everything).
    pub radius: f32,
    pub monsters: bool,
    pub second_window: bool,
    /// The second window, while it runs.
    pub window: Option<std::process::Child>,
    /// Players last seen (to log who joined and who's ready).
    seen: Vec<(u32, bool)>,
    pub started: bool,
}

/// A fresh seed and password (from the clock: no two tests alike).
fn fresh() -> (u64, String) {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let mut x = n ^ 0x2545_F491_4F6C_DD1D;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    (x % 1_000_000_000_000, format!("{:06}", (x >> 20) % 1_000_000))
}

impl Default for CoopPane {
    fn default() -> CoopPane {
        let (seed, password) = fresh();
        CoopPane { port: 47900, password, log: Vec::new(), seed, together: true, lag_ms: 0.0, loss: 0.0, radius: 0.0, monsters: true, second_window: false, window: None, seen: Vec::new(), started: false }
    }
}

/// "882144071932" → "8821 4407 1932".
pub fn grouped(seed: u64) -> String {
    let s = seed.to_string();
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(4) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// This computer's address on the local network (no message is sent to find it), or None.
pub fn local_address() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    s.local_addr().ok().map(|a| a.ip().to_string()).filter(|ip| ip != "0.0.0.0")
}

/// What someone types to join: the launcher, the level, where and the password.
pub fn invite(level: &str, address: &str, port: u16, password: &str) -> String {
    format!("hearth-launcher \"{level}\" --join {address}:{port} --password {password}")
}

impl Editor {
    /// Starts hosting the level being played (it plays first if it isn't). Gives back what happened.
    pub fn host_coop(&mut self, port: u16, password: &str) -> Result<u16, String> {
        if password.trim().len() < 4 {
            return Err("pick a password of at least 4 letters (whoever joins types the same)".into());
        }
        if !self.is_playing() {
            self.play();
        }
        let host = hearth_game::net::Host::listen(port, password.trim(), hearth_game::levels::registry())?;
        let port = host.port();
        hearth_game::net::share_level(&mut self.game.world);
        self.game.world.insert_resource(host);
        Ok(port)
    }

    pub fn stop_coop(&mut self) {
        self.game.world.remove_resource::<hearth_game::net::Host>();
    }

    fn coop_log(pane: &mut CoopPane, offset: i64, text: String, notice: bool) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        pane.log.push((crate::console_pane::clock(now, offset), text, notice));
    }

    /// Opens a game window on this computer, joined to the test.
    fn open_second_window(&mut self, pane: &mut CoopPane, port: u16) {
        let exe = crate::package_pane::launcher();
        let offset = self.log_offset();
        match &self.path {
            None => Editor::coop_log(pane, offset, "save the level first (the second window opens it)".into(), true),
            Some(_) if !exe.is_file() => Editor::coop_log(pane, offset, format!("the game launcher isn't next to the editor ({})", exe.display()), true),
            Some(level) => match std::process::Command::new(&exe).arg(level).args(["--join", &format!("127.0.0.1:{port}"), "--password", pane.password.trim(), "--name", "Window 2"]).spawn() {
                Ok(c) => {
                    pane.window = Some(c);
                    Editor::coop_log(pane, offset, "opened a second game window".into(), false);
                }
                Err(e) => Editor::coop_log(pane, offset, format!("couldn't start the game launcher: {e}"), true),
            },
        }
    }

    pub(crate) fn coop_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.coop.take() else { return };
        let offset = self.log_offset();
        let mut close = false;
        // Opening it hosts the level (playing it).
        if self.game.world.resource::<hearth_game::net::Host>().is_none() && !pane.started {
            pane.started = true;
            match self.host_coop(pane.port, &pane.password.clone()).or_else(|_| self.host_coop(0, &pane.password.clone())) {
                Ok(p) => {
                    pane.port = p;
                    Editor::coop_log(&mut pane, offset, format!("host started on port {p}"), false);
                    if let Some(c) = self.game.world.resource_mut::<hearth_game::console::Console>() {
                        c.var("monsters", hearth_game::console::Value::Switch(true), "monsters hunt (off: they stand still)");
                    }
                }
                Err(e) => Editor::coop_log(&mut pane, offset, e, true),
            }
        }
        // What changed among the players, for the log.
        let players = self.game.world.resource::<hearth_game::net::Host>().map(|h| h.player_info()).unwrap_or_default();
        for p in &players {
            match pane.seen.iter().position(|(id, _)| *id == p.id) {
                None => {
                    pane.seen.push((p.id, p.ready));
                    Editor::coop_log(&mut pane, offset, format!("{} joined", p.name), false);
                    if p.ready {
                        Editor::coop_log(&mut pane, offset, format!("{}: in the game", p.name), false);
                    }
                }
                Some(k) if p.ready && !pane.seen[k].1 => {
                    pane.seen[k].1 = true;
                    Editor::coop_log(&mut pane, offset, format!("{}: in the game", p.name), false);
                }
                _ => {}
            }
        }
        let gone: Vec<u32> = pane.seen.iter().map(|s| s.0).filter(|id| !players.iter().any(|p| p.id == *id)).collect();
        for id in gone {
            pane.seen.retain(|s| s.0 != id);
            Editor::coop_log(&mut pane, offset, format!("player {id} left"), true);
        }
        if let Some(c) = &mut pane.window {
            if !matches!(c.try_wait(), Ok(None)) {
                pane.window = None;
                pane.second_window = false;
                Editor::coop_log(&mut pane, offset, "the second window closed".into(), false);
            }
        }
        let hosting = self.game.world.resource::<hearth_game::net::Host>().map(|h| h.port());
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "This level".into());
        let title = Some(crate::splash::project_of(self.path.as_deref())).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "the game".into());
        let mut copy = false;
        let mut start = false;
        let mut window_change: Option<bool> = None;
        let mut changed = false;
        if crate::tabs::shown(ui.ctx(), "Co-op test") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Co-op test").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Co-op test").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Co-op test").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("Play {title} with more than one player")).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).on_hover_text("Stops hosting (the test keeps playing until Stop)").clicked() {
                            close = true;
                        }
                        if ui.add_enabled(hosting.is_some(), look::ember_button("Start for everyone")).on_disabled_hover_text("It isn't hosting: see the join log").on_hover_text("Sends the seed and the start to every player").clicked() {
                            start = true;
                        }
                        if ui.add_enabled(hosting.is_some(), look::pill_button("Copy invite")).on_disabled_hover_text("It isn't hosting: see the join log").on_hover_text("What a friend types to join (on the same network or Tailscale)").clicked() {
                            copy = true;
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let wide = look::beside(ui.available_width(), 440.0, ui.spacing().item_spacing.x).max(480.0);
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(wide);
                        ui.set_min_height(760.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Players").color(look::TEXT).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(format!("{} of {SEATS}", 1 + players.len())).color(look::DIM));
                            });
                        });
                        let seat = |ui: &mut egui::Ui, initial: &str, colour: egui::Color32, name: &str, about: &str, state: &str, state_colour: egui::Color32| {
                            look::card().fill(look::CARD).show(ui, |ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
                                    ui.painter().circle_filled(r.center(), 19.0, colour);
                                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, initial, egui::FontId::proportional(14.0), look::ON_EMBER);
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(name).color(look::TEXT));
                                        ui.label(egui::RichText::new(about).color(look::DIM).small());
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let _ = look::chip(ui, state, state_colour);
                                    });
                                });
                            });
                            ui.add_space(6.0);
                        };
                        let me = std::env::var("USER").ok().filter(|u| !u.is_empty()).map(|u| { let mut c = u.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or(u) }).unwrap_or_else(|| "You".into());
                        let host_state = if hosting.is_some() { ("Ready", look::GOOD_TEXT) } else { ("Not hosting", look::BAD) };
                        seat(ui, &me.chars().next().map(|c| c.to_string()).unwrap_or_default(), look::EMBER, &format!("{me} (you)"), "This computer · host · editor", host_state.0, host_state.1);
                        let colours = [egui::Color32::from_rgb(0x8F, 0xB5, 0xE8), egui::Color32::from_rgb(0xA6, 0xDD, 0x97), egui::Color32::from_rgb(0xE8, 0xC8, 0x8F)];
                        for (k, p) in players.iter().enumerate() {
                            let about = if p.local { "This computer · second game window".to_string() } else { format!("{} · {}", p.address, p.ping_ms.map(|ms| format!("ping {ms:.0} ms")).unwrap_or_else(|| "ping …".into())) };
                            let joining = match p.loading {
                                Some(f) => format!("Joining {:.0}%", f * 100.0),
                                None => "Joining".to_string(),
                            };
                            let (state, c) = if p.ready { ("Ready", look::GOOD_TEXT) } else { (joining.as_str(), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A)) };
                            seat(ui, &p.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(), colours[k % 3], &p.name, &about, state, c);
                        }
                        for _ in (1 + players.len())..SEATS {
                            seat(ui, "E", look::RAISED, "Empty seat", "Invite a friend (Copy invite) or open a second window", "Open", look::DIM);
                        }
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Join log").color(look::TEXT).strong());
                        egui::Frame::new().fill(look::BACK).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            if pane.log.is_empty() {
                                ui.label(egui::RichText::new("Nothing yet.").color(look::DIM).monospace());
                            }
                            egui::ScrollArea::vertical().max_height(260.0).stick_to_bottom(true).show(ui, |ui| {
                                for (t, what, notice) in &pane.log {
                                    ui.label(egui::RichText::new(format!("{t} {what}")).monospace().size(11.5).color(if *notice { egui::Color32::from_rgb(0xF0, 0xC0, 0x6A) } else { look::SOFT }));
                                }
                            });
                        });
                    }));
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(440.0);
                        ui.set_min_height(760.0);
                        ui.label(egui::RichText::new("Test settings").color(look::TEXT).strong());
                        let row = |ui: &mut egui::Ui, name: &str, about: &str, control: &mut dyn FnMut(&mut egui::Ui) -> bool| -> bool {
                            let mut c = false;
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.set_min_height(40.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new(name).color(look::TEXT));
                                    if !about.is_empty() {
                                        ui.label(egui::RichText::new(about).color(look::DIM).small());
                                    }
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| c = control(ui));
                            });
                            c
                        };
                        row(ui, "Level", "", &mut |ui| {
                            ui.label(egui::RichText::new(&level).monospace().color(look::TEXT));
                            false
                        });
                        row(ui, "Seed", "Same rooms for everyone", &mut |ui| {
                            let new = ui.add(egui::Button::new(egui::RichText::new("New").color(look::DIM).small()).frame(false)).on_hover_text("A new seed (sent with Start for everyone)").clicked();
                            if new {
                                pane.seed = fresh().0;
                            }
                            ui.label(egui::RichText::new(grouped(pane.seed)).monospace().color(look::EMBER_TEXT));
                            new
                        });
                        changed |= row(ui, "Start together in the spawn room", "", &mut |ui| crate::package_pane::toggle(ui, &mut pane.together).changed());
                        changed |= row(ui, "Fake network lag", "Test how it feels online", &mut |ui| ui.add(egui::Slider::new(&mut pane.lag_ms, 0.0..=300.0).suffix(" ms").fixed_decimals(0)).changed());
                        changed |= row(ui, "Each player gets", "What's this near them (0: everything)", &mut |ui| ui.add(egui::Slider::new(&mut pane.radius, 0.0..=500.0).suffix(" m").fixed_decimals(0)).changed());
                        let mut loss = pane.loss * 100.0;
                        if row(ui, "Packet loss", "Updates lost on the way", &mut |ui| ui.add(egui::Slider::new(&mut loss, 0.0..=20.0).suffix("%").fixed_decimals(0)).changed()) {
                            pane.loss = loss / 100.0;
                            changed = true;
                        }
                        changed |= row(ui, "Monsters", "", &mut |ui| crate::package_pane::toggle(ui, &mut pane.monsters).changed());
                        let more = self.game_mb.map(|m| format!("Uses about {:.1} GB more memory", m as f32 / 1024.0)).unwrap_or_else(|| "Uses about as much memory again as the game".into());
                        let mut second = pane.second_window;
                        if row(ui, "Second window on this computer", &more, &mut |ui| crate::package_pane::toggle(ui, &mut second).changed()) {
                            window_change = Some(second);
                        }
                        ui.add_space(12.0);
                        egui::Frame::new().fill(look::PICKED).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.label(egui::RichText::new("The join log and every player's messages are kept in Console and logs with this test, so Claude can read them.").color(look::EMBER_TEXT));
                        });
                    }));
                });
            });
        }
        if changed {
            if let Some(h) = self.game.world.resource_mut::<hearth_game::net::Host>() {
                h.fake_lag_ms = pane.lag_ms;
                h.fake_loss = pane.loss;
                h.radius = pane.radius;
            }
            if let Some(c) = self.game.world.resource_mut::<hearth_game::console::Console>() {
                let _ = c.change("monsters", if pane.monsters { "1" } else { "0" });
            }
        }
        if let Some(on) = window_change {
            pane.second_window = on;
            match (on, hosting) {
                (true, Some(port)) => self.open_second_window(&mut pane, port),
                (true, None) => {
                    pane.second_window = false;
                    Editor::coop_log(&mut pane, offset, "it isn't hosting, so there's nothing to join".into(), true);
                }
                (false, _) => {
                    if let Some(mut c) = pane.window.take() {
                        let _ = c.kill();
                        Editor::coop_log(&mut pane, offset, "closed the second window".into(), false);
                    }
                }
            }
        }
        if copy {
            let port = hosting.unwrap_or(pane.port);
            let at = local_address().unwrap_or_else(|| "this-computer".into());
            let path = self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| level.clone());
            ui.ctx().copy_text(invite(&path, &at, port, &pane.password));
            Editor::coop_log(&mut pane, offset, format!("invite copied ({at}:{port})"), false);
        }
        if start {
            let seed = pane.seed;
            let together = pane.together;
            let mut host = self.game.world.remove_resource::<hearth_game::net::Host>();
            if let Some(h) = &mut host {
                h.send_seed(&mut self.game.world, seed);
                h.say("start", serde_json::json!({ "together": together, "seed": seed }));
            }
            if let Some(h) = host {
                self.game.world.insert_resource(h);
            }
            Editor::coop_log(&mut pane, offset, format!("seed sent to all players ({})", grouped(seed)), true);
            Editor::coop_log(&mut pane, offset, if together { "started for everyone, together in the spawn room".into() } else { "started for everyone".into() }, true);
        }
        // The log goes in Console and logs too.
        let logged = self.coop_logged.min(pane.log.len());
        for (_, what, _) in &pane.log[logged..] {
            self.log.push("Game", &format!("co-op: {what}"));
        }
        self.coop_logged = pane.log.len();
        // Messages players sent.
        let said: Vec<(u32, String, serde_json::Value)> = self.game.world.resource::<hearth_game::net::LastEvents>().map(|n| n.0.iter().filter_map(|e| match e {
            hearth_game::net::NetEvent::Said(p, k, v) => Some((*p, k.clone(), v.clone())),
            _ => None,
        }).collect()).unwrap_or_default();
        for (p, k, v) in said {
            let who = players.iter().find(|x| x.id == p).map(|x| x.name.clone()).unwrap_or_else(|| format!("player {p}"));
            if k == hearth_game::net::LOG {
                // A player's game told us what went wrong there.
                let text = v.as_str().unwrap_or_default().to_string();
                self.log.push("Game", &format!("{who}'s game: {text}"));
                Editor::coop_log(&mut pane, offset, format!("{who}'s game: {text}"), true);
            } else {
                self.log.push("Game", &format!("{who} said {k}: {v}"));
            }
        }
        if close {
            if let Some(mut c) = pane.window.take() {
                let _ = c.kill();
            }
            self.stop_coop();
            self.coop_logged = 0;
        } else {
            self.coop = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn seeds_and_invites_read_easily() {
        assert_eq!(super::grouped(882_144_071_932), "8821 4407 1932");
        assert_eq!(super::grouped(42), "42");
        assert_eq!(super::invite("/home/dragon/Level0.json", "192.168.1.40", 47900, "123456"), "hearth-launcher \"/home/dragon/Level0.json\" --join 192.168.1.40:47900 --password 123456");
        let a = super::CoopPane::default();
        assert!(a.password.len() == 6 && a.password.chars().all(|c| c.is_ascii_digit()));
    }
}
