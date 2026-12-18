//! A dedicated server: the host side of co-op with no window, no sound and nobody playing on it, for a game that
//! runs all the time (a spare PC, a rented server). It loads a level, shares it and lets players in; everything
//! the game's systems do (physics, scripts, fighting, destruction) runs as on any host. With no graphics card the
//! level's own shapes are used (models' own collision needs their files read with graphics: software graphics
//! like Mesa's are enough).
//!
//! `hearth-server --level Levels/yard.hlevel --port 47900 --password …` (or `HEARTH_SERVER_PASSWORD`), with
//! `--rate` (updates a second, 20), `--radius` (metres each player is sent, 0: everything) and `--for` (seconds, then
//! stop: for tests).

use std::path::{Path, PathBuf};

use crate::net::{Host, NetEvent};
use crate::{levels, Game};

/// How to run a server.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerSettings {
    pub level: PathBuf,
    pub port: u16,
    pub password: String,
    /// Updates sent a second.
    pub rate: f32,
    /// Interest management: metres from each player's own thing (0: everything).
    pub radius: f32,
}

impl Default for ServerSettings {
    fn default() -> ServerSettings {
        ServerSettings { level: PathBuf::new(), port: 47900, password: String::new(), rate: 20.0, radius: 0.0 }
    }
}

impl ServerSettings {
    /// From the command line's words (`--level`, `--port`, `--password`, `--rate`, `--radius`), and
    /// `HEARTH_SERVER_PASSWORD` when there's no `--password`. Returns the settings and `--for`'s seconds.
    pub fn from_args(args: &[String]) -> Result<(ServerSettings, Option<f64>), String> {
        let mut s = ServerSettings { password: std::env::var("HEARTH_SERVER_PASSWORD").unwrap_or_default(), ..ServerSettings::default() };
        let mut stop = None;
        let mut it = args.iter();
        while let Some(a) = it.next() {
            let mut value = |name: &str| it.next().cloned().ok_or_else(|| format!("{name} needs a value after it"));
            match a.as_str() {
                "--level" => s.level = PathBuf::from(value("--level")?),
                "--port" => s.port = value("--port")?.parse().map_err(|_| "--port needs a number (like 47900)".to_string())?,
                "--password" => s.password = value("--password")?,
                "--rate" => s.rate = value("--rate")?.parse().map_err(|_| "--rate needs a number of updates a second".to_string())?,
                "--radius" => s.radius = value("--radius")?.parse().map_err(|_| "--radius needs metres".to_string())?,
                "--for" => stop = Some(value("--for")?.parse::<f64>().map_err(|_| "--for needs seconds".to_string())?),
                other => return Err(format!("\"{other}\" isn't something the server knows (--level, --port, --password, --rate, --radius, --for)")),
            }
        }
        if s.level.as_os_str().is_empty() {
            return Err("which level? (--level path/to/level.hlevel)".into());
        }
        Ok((s, stop))
    }
}

/// A running server.
pub struct Server {
    pub game: Game,
    /// What loading the level said.
    pub notes: Vec<String>,
    /// Whether the level was loaded with (software) graphics, so models' own collision is there.
    pub graphics: bool,
}

/// Loads a level without a window: with software graphics when there are any, else just its own entities.
fn load_level(game: &mut Game, path: &Path) -> Result<(Vec<String>, bool), String> {
    match hearth_render::Renderer::headless(16, 16) {
        Ok(mut r) => Ok((crate::launch::prepare(game, &mut r, path)?, true)),
        Err(_) => {
            let level = match hearth_save::load(path) {
                hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => v,
                hearth_save::Loaded::Missing => return Err(format!("there's no level at {}", path.display())),
                hearth_save::Loaded::Broken(why) => return Err(why),
            };
            if let (Some(s), Some(dir)) = (game.world.resource_mut::<crate::scripting::Scripts>(), path.parent()) {
                s.folder = dir.to_path_buf();
            }
            let (_, mut notes) = levels::registry().load(&mut game.world, &level)?;
            notes.push("no graphics here: models' own collision isn't built, the level's own shapes are used".into());
            game.world.update_transforms();
            Ok((notes, false))
        }
    }
}

impl Server {
    /// Loads the level, shares it and opens for joining.
    pub fn start(s: &ServerSettings) -> Result<Server, String> {
        if s.password.trim().is_empty() {
            return Err("a server needs a password (--password, or HEARTH_SERVER_PASSWORD), so strangers can't join".into());
        }
        let mut game = Game::new("Hearth server");
        let (notes, graphics) = load_level(&mut game, &s.level)?;
        crate::net::share_level(&mut game.world);
        let mut host = Host::listen(s.port, &s.password, levels::registry())?;
        host.rate = s.rate.clamp(1.0, 120.0);
        host.radius = s.radius.max(0.0);
        game.world.insert_resource(host);
        Ok(Server { game, notes, graphics })
    }

    /// The port players join on.
    pub fn port(&self) -> u16 {
        self.game.world.resource::<Host>().map(|h| h.port()).unwrap_or(0)
    }

    /// One step of the game; what happened, as lines for the log.
    pub fn step(&mut self, dt: f32) -> Vec<String> {
        self.game.tick(dt);
        let events = self.game.world.resource::<crate::net::LastEvents>().map(|e| e.0.clone()).unwrap_or_default();
        events
            .into_iter()
            .filter_map(|e| match e {
                NetEvent::Joined(id, who) => Some(format!("{who} joined (player {id})")),
                NetEvent::Left(id, who) => Some(format!("{who} left (player {id})")),
                NetEvent::RpcRefused { from, why } => Some(format!("player {from}: {why}")),
                NetEvent::Problem(p) => Some(p),
                _ => None,
            })
            .collect()
    }

    /// Runs 60 steps a second (for `seconds`, or until the process is stopped), handing each log line to `out`.
    pub fn run(&mut self, seconds: Option<f64>, mut out: impl FnMut(&str)) {
        let step = std::time::Duration::from_secs_f64(1.0 / 60.0);
        let start = std::time::Instant::now();
        let mut next = start;
        loop {
            for line in self.step(1.0 / 60.0) {
                out(&line);
            }
            if seconds.is_some_and(|s| start.elapsed().as_secs_f64() >= s) {
                break;
            }
            next += step;
            let now = std::time::Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                // Behind (a slow step): carry on from now rather than rushing to catch up.
                next = now;
            }
        }
    }
}
