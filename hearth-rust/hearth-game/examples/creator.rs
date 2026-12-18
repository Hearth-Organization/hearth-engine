//! The character creator (PlayHome / Honey Select 2 style) on a base character:
//! `cargo run --release -p hearth-game --example creator -- base.vrm`
//! Without a window: `-- base.vrm --shot OUT_FOLDER [SPECS...]` saves screenshots of the creator, one per spec
//! ("body:athletic", "face:elf", "hair:bob", "colors:silver", "tab:face", "close", "random", "spin:1.2"; a spec may
//! join several with '+'), to check the screen and the tools.

use std::path::{Path, PathBuf};

use hearth_game::{creator, Game, Settings};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(base) = args.first().map(PathBuf::from) else {
        eprintln!("usage: creator BASE.vrm [--shot OUT_FOLDER SPECS...]");
        std::process::exit(2);
    };
    let mut game = Game::new("Hearth Engine: Character Creator");
    game.update.add("creator", creator::system);
    game.add_ui("creator", creator::layer);
    if args.get(1).map(String::as_str) == Some("--shot") {
        let out = PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "creator-shots".into()));
        shots(game, &base, &out, &args[3.min(args.len())..]);
        return;
    }
    let settings = Settings::default();
    let result = hearth_game::run(game, settings, move |g, _r, _audio| {
        if let Err(e) = creator::open(&mut g.world, &base) {
            eprintln!("{e}");
        }
    });
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn shots(mut game: Game, base: &Path, out: &Path, specs: &[String]) {
    std::fs::create_dir_all(out).expect("the shots folder");
    let (w, h) = (1600u32, 900u32);
    let mut r = hearth_render::Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    creator::open(&mut game.world, base).expect("the base character");
    let specs: Vec<String> = if specs.is_empty() { vec!["start".into()] } else { specs.to_vec() };
    for (i, spec) in specs.iter().enumerate() {
        if let Some(c) = game.world.resource_mut::<creator::Creator>() {
            for part in spec.split('+') {
                let (k, v) = part.split_once(':').unwrap_or((part, ""));
                match k {
                    "body" => c.body = hearth_charmaker::shape::Body::from_spec(v),
                    "face" => c.face = hearth_charmaker::face::Face::from_spec(v),
                    "hair" => c.hair = v.to_string(),
                    "colors" => c.colors = v.to_string(),
                    "tab" => {
                        c.tab = match v {
                            "face" => creator::Tab::Face,
                            "hair" => creator::Tab::Hair,
                            "colors" => creator::Tab::Colors,
                            "save" => creator::Tab::Save,
                            _ => creator::Tab::Body,
                        }
                    }
                    "close" => c.close_up = true,
                    "far" => c.close_up = false,
                    "random" => c.randomize(),
                    "reset" => c.reset(),
                    "spin" => c.spin = v.parse().unwrap_or(0.0),
                    "name" => c.name = v.to_string(),
                    _ => {}
                }
            }
            c.mark_changed();
        }
        // build, then draw a few frames (the image settles)
        for _ in 0..4 {
            game.update.run(&mut game.world, 1.0 / 30.0);
            hearth_game::RendererJobs::run(&mut game.world, &mut r);
            if !game.world.resource::<creator::Creator>().is_some_and(|c| c.busy()) {
                break;
            }
        }
        game.update.run(&mut game.world, 1.0 / 30.0);
        let rgba = hearth_game::ui::screenshot(&mut game, &mut r, 3).expect("the screenshot");
        let file = out.join(format!("{i:02}-{}.png", spec.replace([':', '+', ',', '='], "_")));
        image::save_buffer(&file, &rgba, w, h, image::ColorType::Rgba8).expect("saving the shot");
        println!("saved {}", file.display());
    }
}
