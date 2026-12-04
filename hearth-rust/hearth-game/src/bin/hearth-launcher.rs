//! hearth-launcher: plays a level on its own, the way the finished game runs (no editor).
//! `hearth-launcher LEVEL.json [--title NAME] [--fullscreen | --windowed] [--size 1920x1080] [--no-sound]`

use hearth_game::launch::{prepare, start_coop, Options};
use hearth_game::{run, Game, Settings};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match Options::parse(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if !options.level.is_file() {
        eprintln!("there's no level at {}", options.level.display());
        std::process::exit(2);
    }
    let (settings, problem) = options.settings(&Settings::path(&options.title));
    let mut game = Game::new(&options.title);
    if let Some(p) = problem {
        game.note(vec![p]);
    }
    let console_file = Settings::path(&options.title).with_file_name("console.json");
    if let Err(e) = game.remember_console(&console_file) {
        game.note(vec![e]);
    }
    let level = options.level.clone();
    if options.playtest {
        game.world.insert_resource(hearth_game::playtest::Playtest::new(&level));
        // Someone else can drive it through the remote console (drive, press, release, undrive).
        hearth_game::playtest::register(&mut game.world);
        game.add_ui("playtest", hearth_game::playtest::layer);
        game.update.add("free camera", hearth_game::view::Fly::system);
    }
    // Joining: the host's world comes over the network, so the level file isn't loaded here.
    let joining = options.join.is_some();
    let coop = options.clone();
    let result = run(game, settings, move |g, r, audio| {
        // The project's sound banks: their sounds and events, for every Emitter and sound event in the game.
        if let (Some(a), Some(project)) = (audio, level.ancestors().find(|p| p.join("project.json").is_file()).or(level.parent())) {
            for note in a.load_project_banks(project) {
                eprintln!("{note}");
            }
        }
        if !joining {
            match prepare(g, r, &level) {
                Ok(notes) => {
                    for n in &notes {
                        eprintln!("{n}");
                    }
                    g.note(notes);
                }
                Err(e) => {
                    eprintln!("{e}");
                    g.note(vec![e]);
                }
            }
        }
        match start_coop(g, &coop) {
            Ok(Some(said)) => eprintln!("{said}"),
            Ok(None) => {}
            Err(e) => {
                eprintln!("{e}");
                g.note(vec![e]);
            }
        }
    });
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
