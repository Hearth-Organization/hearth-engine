//! `hearth-server --level LEVEL --password … [--port 47900] [--rate 20] [--radius 0] [--for SECONDS]`: a dedicated
//! co-op server (no window, no sound).

use hearth_game::server::{Server, ServerSettings};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (settings, stop) = match ServerSettings::from_args(&args) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(2);
        }
    };
    let mut server = match Server::start(&settings) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("the server couldn't start: {why}");
            std::process::exit(1);
        }
    };
    for n in &server.notes {
        println!("{n}");
    }
    println!("Serving {} on port {} ({} updates a second{})", settings.level.display(), server.port(), settings.rate, if settings.radius > 0.0 { format!(", {} m around each player", settings.radius) } else { String::new() });
    server.run(stop, |line| println!("{line}"));
}
