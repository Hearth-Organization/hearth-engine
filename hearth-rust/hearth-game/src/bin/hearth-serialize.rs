//! `hearth-serialize types | check FOLDER | dump FILE | resave FILE`: the serialize tools.

use std::path::Path;

use hearth_game::serialize;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["types"] => {
            for n in hearth_game::levels::registry().names() {
                println!("{n}");
            }
            0
        }
        ["check", folder] => {
            let reports = serialize::check_folder(Path::new(folder));
            for r in &reports {
                println!("{}", r.line());
            }
            let bad = reports.iter().filter(|r| !r.ok()).count();
            println!("{} files, {bad} broken", reports.len());
            (bad > 0) as i32
        }
        ["dump", file] => match serialize::dump(Path::new(file)) {
            Ok(t) => {
                print!("{t}");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        ["resave", file] => match serialize::resave(Path::new(file)) {
            Ok(t) => {
                println!("{t}");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        _ => {
            eprintln!("hearth-serialize types | check FOLDER | dump FILE | resave FILE");
            2
        }
    };
    std::process::exit(code);
}
