//! hearth-processor: builds a project's files for the game (the Asset Processor), once or while watching.
//!
//!   hearth-processor [--watch] [--threads N] PROJECT_FOLDER
//!
//! The built files go to PROJECT_FOLDER/Cache/linux. It prints each file as it's built, what failed and why, and
//! ends with 1 when something failed (once) so a build script can stop.

use std::time::Duration;

use hearth_processor::{Processor, Progress, Summary};

fn main() {
    let mut watch = false;
    let mut threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let mut folder = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--watch" => watch = true,
            "--threads" => threads = args.next().and_then(|n| n.parse().ok()).unwrap_or(threads),
            "-h" | "--help" => {
                println!("usage: hearth-processor [--watch] [--threads N] PROJECT_FOLDER");
                return;
            }
            other => folder = Some(std::path::PathBuf::from(other)),
        }
    }
    let Some(folder) = folder else {
        eprintln!("usage: hearth-processor [--watch] [--threads N] PROJECT_FOLDER");
        std::process::exit(2);
    };
    let mut p = Processor::for_project(&folder);
    let show = |pr: Progress| match &pr.error {
        Some(e) => println!("[{}/{}] {} FAILED: {e}", pr.done, pr.total, pr.file),
        None => println!("[{}/{}] {}", pr.done, pr.total, pr.file),
    };
    let report = |s: &Summary| {
        println!("built {}, failed {}, kept {}, removed {}", s.built, s.failed.len(), s.kept, s.removed);
        for (f, why) in &s.failed {
            println!("  {f}: {why}");
        }
    };
    match p.update(threads, &show) {
        Some(s) => {
            report(&s);
            if !watch && !s.failed.is_empty() {
                std::process::exit(1);
            }
        }
        None => println!("everything is up to date ({} files)", p.db.files.len()),
    }
    if !watch {
        return;
    }
    println!("watching {} (Ctrl+C to stop)", folder.display());
    loop {
        std::thread::sleep(Duration::from_millis(700));
        if let Some(s) = p.update(threads, &show) {
            report(&s);
        }
    }
}
