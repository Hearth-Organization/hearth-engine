//! The co-op test lobby (Hearth's HearthCoopPane): host the level being played so other computers (or a second
//! copy on this one) can join it, see who's in, and start a joined game window to try it.

use crate::Editor;

pub struct CoopPane {
    pub port: u16,
    pub password: String,
    pub said: Vec<String>,
}

impl Default for CoopPane {
    fn default() -> CoopPane {
        CoopPane { port: 47900, password: String::new(), said: Vec::new() }
    }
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

    pub(crate) fn coop_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.coop.take() else { return };
        let mut open = true;
        let mut host: Option<(u16, String)> = None;
        let mut stop = false;
        let mut launch: Option<u16> = None;
        let hosting = self.game.world.resource::<hearth_game::net::Host>().map(|h| (h.port(), h.players()));
        egui::Window::new("Co-op test").open(&mut open).default_width(420.0).fade_in(false).show(ui.ctx(), |ui| {
            match &hosting {
                None => {
                    ui.label("Host the level while it plays, so others can join it.");
                    ui.horizontal(|ui| {
                        ui.label("Port");
                        ui.add(egui::DragValue::new(&mut pane.port).range(1024..=65535));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Password");
                        ui.add(egui::TextEdit::singleline(&mut pane.password).password(true).hint_text("at least 4 letters"));
                    });
                    if ui.button("Host it").clicked() {
                        host = Some((pane.port, pane.password.clone()));
                    }
                }
                Some((port, players)) => {
                    ui.label(format!("Hosting on port {port}. Others join with: hearth-engine-rust LEVEL --join this-pc:{port} --password …"));
                    ui.label(if players.is_empty() { "Nobody has joined yet.".to_string() } else { format!("In the game: {}", players.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", ")) });
                    ui.horizontal(|ui| {
                        if ui.button("Open a joined window here").on_hover_text("A second copy of the game on this computer, joined to this one").clicked() {
                            launch = Some(*port);
                        }
                        if ui.button("Stop hosting").clicked() {
                            stop = true;
                        }
                    });
                }
            }
            for s in pane.said.iter().rev().take(5) {
                ui.weak(s);
            }
        });
        if let Some((port, pw)) = host {
            match self.host_coop(port, &pw) {
                Ok(p) => pane.said.push(format!("hosting on port {p}")),
                Err(e) => pane.said.push(e),
            }
        }
        if stop {
            self.stop_coop();
            pane.said.push("stopped hosting".into());
        }
        if let Some(port) = launch {
            // The game launcher sits next to the editor.
            let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("hearth-launcher")));
            let level = self.path.clone();
            match (exe, level) {
                (Some(exe), Some(level)) => match std::process::Command::new(&exe).arg(&level).args(["--join", &format!("127.0.0.1:{port}"), "--password", pane.password.trim(), "--name", "Tester"]).spawn() {
                    Ok(_) => pane.said.push("opened a joined window".into()),
                    Err(e) => pane.said.push(format!("couldn't start {}: {e}", exe.display())),
                },
                (_, None) => pane.said.push("save the level first (the joined window opens it)".into()),
                (None, _) => pane.said.push("can't find the game launcher next to the editor".into()),
            }
        }
        if open {
            self.coop = Some(pane);
        }
    }
}
