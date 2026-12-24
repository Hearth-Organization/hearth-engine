//! The character creator (PlayHome / Honey Select 2 style) on a base character:
//! `cargo run --release -p hearth-game --example creator -- base.vrm`
//! Without a window: `-- base.vrm --shot OUT_FOLDER [SPECS...]` saves screenshots of the creator, one per spec
//! ("body:athletic", "face:elf", "hair:bob", "colors:silver", "tab:face", "close", "random", "spin:1.2"; a spec may
//! join several with '+'), to check the screen and the tools.
//! `-- base.vrm --thumbs [--force]` makes the creator's pictures: each pack hairstyle's and outfit's (`<name>.png`
//! beside its `.vrm`) and this base's body and face presets (`creator-thumbs/<base>/`). Missing ones only, unless
//! `--force`.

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
    if args.get(1).map(String::as_str) == Some("--video") {
        let out = PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "creator-video".into()));
        video(game, &base, &out, &args[3.min(args.len())..]);
        return;
    }
    if args.get(1).map(String::as_str) == Some("--thumbs") {
        thumbs(game, &base, args.iter().any(|a| a == "--force"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--turn") {
        // --turn OUT FRAMES SPEC: a full turn of her as pictures (Hearth Forge's drawn characters)
        let out = PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "turn".into()));
        let frames = args.get(3).and_then(|x| x.parse().ok()).unwrap_or(36);
        turn(game, &base, &out, frames, args.get(4).map(String::as_str).unwrap_or(""));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--wear") {
        // a garment Hearth Forge's AI made, fitted on this base as a piece (top, bottom, legs, feet, neck, head) and
        // written out as a .vrm the creator wears as that piece of an outfit
        let (out, garment, piece) = (args.get(2).cloned().unwrap_or_default(), args.get(3).cloned().unwrap_or_default(), args.get(4).cloned().unwrap_or_else(|| "top".into()));
        let run = || -> Result<(), String> {
            let mut file = hearth_assets::load(&base)?;
            let g = hearth_assets::load(Path::new(&garment))?;
            if !hearth_charmaker::wear::wear(&mut file, &g, &piece) {
                return Err("it couldn't be fitted on her".into());
            }
            let bytes = hearth_assets::vrm_write::to_vrm(&file, "Forge garment")?;
            std::fs::write(&out, bytes).map_err(|e| e.to_string())
        };
        if let Err(e) = run() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        println!("{out}");
        return;
    }
    if args.get(1).map(String::as_str) == Some("--fit") {
        // the fit check of a spec's outfit (Hearth Forge's Clothing), as JSON
        let mut c = creator::Creator::new(&base).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1)
        });
        if let Some(spec) = args.get(2) {
            set(&mut c, spec);
        }
        match c.fit_report() {
            Ok(v) => println!("{v}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--export") {
        // the character a spec makes, written out as a .vrm (Hearth Forge's Save as… .vrm)
        let out = PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "character.vrm".into()));
        let mut c = match creator::Creator::new(&base) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        };
        if let Some(spec) = args.get(3) {
            set(&mut c, spec);
        }
        if let Err(e) = c.export(&out) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        println!("{}", out.display());
        return;
    }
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
    // CREATOR_SHOT_SIZE=3840x2160 for big pictures (the panels are laid out for 1600x900: use with noui)
    let (w, h) = std::env::var("CREATOR_SHOT_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((1600u32, 900u32));
    let mut r = hearth_render::Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    creator::open(&mut game.world, base).expect("the base character");
    let specs: Vec<String> = if specs.is_empty() { vec!["start".into()] } else { specs.to_vec() };
    for (i, spec) in specs.iter().enumerate() {
        if let Some(c) = game.world.resource_mut::<creator::Creator>() {
            apply(c, spec);
        }
        scene_keys(&mut game.world, spec);
        // build, then draw a few frames (the model on screen, a card made if one was asked for)
        let mut shooter = hearth_game::ui::Shooter::new(&mut r);
        for _ in 0..4 {
            game.update.run(&mut game.world, 1.0 / 30.0);
            hearth_game::RendererJobs::run(&mut game.world, &mut r);
            if !game.world.resource::<creator::Creator>().is_some_and(|c| c.busy()) {
                break;
            }
        }
        let mut rgba = Vec::new();
        for _ in 0..4 {
            game.update.run(&mut game.world, 1.0 / 30.0);
            rgba = shooter.shoot(&mut game, &mut r, 1).expect("the screenshot");
        }
        let file = out.join(format!("{i:02}-{}.png", {
            let name: String = spec.chars().map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' { ch } else { '_' }).collect();
            name.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect::<String>()
        }));
        image::save_buffer(&file, &rgba, w, h, image::ColorType::Rgba8).expect("saving the shot");
        println!("saved {}", file.display());
    }
}

/// Applies one shot's spec to the creator (every key --shot and --turn know).
fn apply(c: &mut creator::Creator, spec: &str) {
    for part in spec.split('+') {
        let (k, v) = part.split_once(':').unwrap_or((part, ""));
        match k {
            "body" => c.body = hearth_charmaker::shape::Body::from_spec(v),
            "face" => c.face = hearth_charmaker::face::Face::from_spec(v),
            "hair" => c.hair = v.to_string(),
            "outfit" => c.outfit = v.to_string(),
            "hold" => c.held = v.to_string(),
            "extras" => c.extras = hearth_charmaker::extras::Extras::from_spec(v),
    "makeup" => c.makeup = hearth_charmaker::makeup::Makeup::from_spec(&v.replace(';', ",")),
            "race" => {
                let p = c.packs.folk.iter().find(|p| p.file_stem().is_some_and(|s| s == v)).cloned();
                c.become_race(p.as_deref());
            }
            "colors" => c.colors = hearth_charmaker::colors::Colors::from_spec(v),
            "tab" => {
                c.tab = match v {
                    "race" => creator::Tab::Race,
                    "face" => creator::Tab::Face,
                    "hair" => creator::Tab::Hair,
                    "colors" => creator::Tab::Colors,
                    "save" | "cards" => creator::Tab::Save,
                    "mods" => creator::Tab::Mods,
            "outfit" => creator::Tab::Outfit,
                    _ => creator::Tab::Body,
                }
            }
            "close" => c.close_up = true,
            "far" => {
        c.zoom = 0.0;
        c.zoom_to = 0.0;
    }
            "random" => c.randomize(),
            "off" => {
                let pieces = c.optional_pieces();
                for (l, m) in pieces {
                    if l.to_ascii_lowercase().starts_with(&v.to_ascii_lowercase()) {
                        c.hidden.insert(m);
                    }
                }
            }
            "on" => c.hidden.clear(),
            "save" => {
                let _ = c.save();
            }
            "reset" => c.reset(),
            "spin" => {
                c.spin = v.parse().unwrap_or(0.0);
                c.spin_to = c.spin;
            }
            "name" => c.name = v.to_string(),
            "noui" => c.hide_ui = true,
            "portrait" => {
                c.hide_ui = true;
                c.centred = true;
            }
    "look" => c.look = if v.starts_with("real") { creator::Look::Realistic } else if v.starts_with("mix") { creator::Look::Mix } else { creator::Look::Anime },
            "bounce" => c.bounce = v.parse().unwrap_or(0.0),
            "clay" => c.clay = true,
            "still" => c.still = true,
            "zoom" => {
                c.zoom_to = v.parse().unwrap_or(0.0);
                c.zoom = c.zoom_to;
            }
            "sub" => c.open_sub(v.parse().unwrap_or(0)),
            "undo" => creator::undo_step(c),
            "redo" => creator::redo_step(c),
            _ => {}
        }
    }
    c.mark_changed();
}

/// The keys that change the scene rather than her: "wire" (everything as its wires) and "light:NAME" (Hearth
/// Forge's lights: workshop, daylight, studio, candle, stage).
fn scene_keys(world: &mut hearth_world::World, spec: &str) {
    let wire = spec.split('+').any(|p| p == "wire");
    let light = spec.split('+').find_map(|p| p.strip_prefix("light:")).map(str::to_string);
    if let Some(env) = world.resource_mut::<hearth_game::Environment>() {
        env.wireframe = wire;
    }
    let Some(light) = light else { return };
    // (key light, fill, how bright): the key is the sun, the fill the light from everywhere
    let (key, fill, k): ([f32; 3], [f32; 3], f32) = match light.as_str() {
        "workshop" => ([1.0, 0.84, 0.63], [0.36, 0.26, 0.2], 1.0),
        "daylight" => ([1.0, 1.0, 0.98], [0.34, 0.37, 0.42], 1.05),
        "studio" => ([0.92, 0.94, 1.0], [0.3, 0.32, 0.4], 1.1),
        "candle" => ([1.0, 0.67, 0.35], [0.26, 0.15, 0.1], 0.75),
        _ => ([0.92, 0.93, 1.0], [0.4, 0.3, 0.28], 1.05),
    };
    if let Some(env) = world.resource_mut::<hearth_game::Environment>() {
        env.ambient = fill;
    }
    let suns: Vec<_> = world.query::<hearth_game::SunLight>().map(|(e, _)| e).collect();
    for e in suns {
        if let Some(sl) = world.get_mut::<hearth_game::SunLight>(e) {
            sl.color = key;
            sl.intensity = 3.0 * k;
        }
    }
}

/// A full turn of her, drawn by the creator into OUT/turn-00.png … (FRAMES of them, evenly round), turning all the
/// while so her hair, clothes and body swing as they would ("still" holds them). Hearth Forge plays these for a
/// drawn character's Turn it, dragging, Real/Clay/Wire and Light.
fn turn(mut game: Game, base: &Path, out: &Path, frames: u32, spec: &str) {
    std::fs::create_dir_all(out).expect("the turn folder");
    let (w, h) = std::env::var("CREATOR_SHOT_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((600u32, 900u32));
    let mut r = hearth_render::Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    creator::open(&mut game.world, base).expect("the base character");
    let spec = format!("{spec}+portrait");
    if let Some(c) = game.world.resource_mut::<creator::Creator>() {
        apply(c, &spec);
    }
    let mut shooter = hearth_game::ui::Shooter::new(&mut r);
    for _ in 0..6 {
        game.update.run(&mut game.world, 1.0 / 30.0);
        hearth_game::RendererJobs::run(&mut game.world, &mut r);
        if !game.world.resource::<creator::Creator>().is_some_and(|c| c.busy()) {
            break;
        }
    }
    // the scene keys after open (it sets its own sun and light)
    scene_keys(&mut game.world, &spec);
    let frames = frames.clamp(4, 120);
    let per = (180 / frames).max(1);
    let total = per * frames;
    let spin_at = |i: u32| i as f32 / total as f32 * std::f32::consts::TAU;
    // a run-up (a quarter turn) so the swing has started by the first picture
    let run_up = total / 4;
    for i in 0..run_up {
        if let Some(c) = game.world.resource_mut::<creator::Creator>() {
            c.spin = spin_at(i) - spin_at(run_up);
            c.spin_to = c.spin;
        }
        game.update.run(&mut game.world, 1.0 / 30.0);
    }
    for i in 0..total {
        if let Some(c) = game.world.resource_mut::<creator::Creator>() {
            c.spin = spin_at(i);
            c.spin_to = c.spin;
        }
        game.update.run(&mut game.world, 1.0 / 30.0);
        if i % per == 0 {
            let rgba = shooter.shoot(&mut game, &mut r, 1).expect("a frame");
            let (part, file) = (out.join(format!(".turn-{:02}.part.png", i / per)), out.join(format!("turn-{:02}.png", i / per)));
            image::save_buffer(&part, &rgba, w, h, image::ColorType::Rgba8).expect("saving a frame");
            std::fs::rename(&part, &file).expect("saving a frame");
        }
    }
    println!("saved {} frames in {}", frames, out.display());
}

/// Applies one spec ("body:athletic+hair:bob+close") to the creator.
fn set(c: &mut creator::Creator, spec: &str) {
    for part in spec.split('+') {
        let (k, v) = part.split_once(':').unwrap_or((part, ""));
        match k {
            "body" => c.body = hearth_charmaker::shape::Body::from_spec(v),
            "face" => c.face = hearth_charmaker::face::Face::from_spec(v),
            "hair" => c.hair = v.to_string(),
            "outfit" => c.outfit = v.to_string(),
            "hold" => c.held = v.to_string(),
            "extras" => c.extras = hearth_charmaker::extras::Extras::from_spec(v),
            "makeup" => c.makeup = hearth_charmaker::makeup::Makeup::from_spec(v),
            "bounce" => c.bounce = v.parse().unwrap_or(0.0),
            "spin" => {
                c.spin = v.parse().unwrap_or(0.0);
                c.spin_to = c.spin;
            }
            "noui" => c.hide_ui = true,
            "portrait" => {
                c.hide_ui = true;
                c.centred = true;
            }
            "look" => c.look = if v.starts_with("real") { creator::Look::Realistic } else if v.starts_with("mix") { creator::Look::Mix } else { creator::Look::Anime },
            "ui" => c.hide_ui = false,
            "sub" => c.open_sub(v.parse().unwrap_or(0)),
            "zoom" => {
                c.zoom_to = v.parse().unwrap_or(0.0);
                c.zoom = c.zoom_to;
            }
            "race" => {
                let p = c.packs.folk.iter().find(|p| p.file_stem().is_some_and(|s| s == v)).cloned();
                c.become_race(p.as_deref());
            }
            "colors" => c.colors = hearth_charmaker::colors::Colors::from_spec(v),
            "tab" => {
                c.tab = match v {
                    "race" => creator::Tab::Race,
                    "face" => creator::Tab::Face,
                    "hair" => creator::Tab::Hair,
                    "colors" => creator::Tab::Colors,
                    "save" | "cards" => creator::Tab::Save,
                            "mods" => creator::Tab::Mods,
                    "outfit" => creator::Tab::Outfit,
                    _ => creator::Tab::Body,
                }
            }
            "close" => c.close_up = true,
            "far" => {
                c.zoom = 0.0;
                c.zoom_to = 0.0;
            }
            "reset" => c.reset(),
            "name" => c.name = v.to_string(),
            _ => {}
        }
    }
    c.mark_changed();
}

/// A short film of the creator: a script of choices, the turntable turning all the while; landscape (16:9) and
/// vertical (9:16: the view above, the panel's top below).
fn video(mut game: Game, base: &Path, out: &Path, custom: &[String]) {
    std::fs::create_dir_all(out).expect("the video folder");
    // CREATOR_VIDEO=1080x1920: only that size, the picture filling it (for a clip without the panels: one run each)
    let only = std::env::var("CREATOR_VIDEO").ok().and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))));
    let (w, h) = only.unwrap_or((1600u32, 900u32));
    let (vw, vh) = (1080u32, 1920u32);
    let mut r = hearth_render::Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    creator::open(&mut game.world, base).expect("the base character");
    let script: &[(&str, f32)] = &[
        ("name:Molly+tab:body", 3.0),
        ("body:athletic", 2.0),
        ("body:curvy", 2.0),
        ("body:warrior+tab:body", 2.0),
        ("body:slender+tab:face+close", 2.0),
        ("face:sharp", 2.0),
        ("face:elf+hair:ponytail+tab:hair", 2.5),
        ("colors:silver+tab:colors", 2.5),
        ("hair:twintails+colors:midnight", 2.5),
        ("far+face:cute+hair:bob+colors:crimson+body:petite+tab:body", 3.0),
    ];
    // a script from the command line: "spec@seconds" or "spec@seconds@turn speed"
    let owned: Vec<(String, f32, f32)> = custom
        .iter()
        .map(|a| {
            let mut bits = a.split('@');
            let spec = bits.next().unwrap_or("").to_string();
            let secs = bits.next().and_then(|x| x.parse().ok()).unwrap_or(3.0);
            let speed = bits.next().and_then(|x| x.parse().ok()).unwrap_or(0.55);
            (spec, secs, speed)
        })
        .collect();
    let script: Vec<(String, f32, f32)> = if owned.is_empty() { script.iter().map(|(s, t)| (s.to_string(), *t, 0.55)).collect() } else { owned };
    let fps = 30u32;
    let pipe = |file: &Path, size: (u32, u32)| {
        std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", size.0, size.1), "-r", &fps.to_string(), "-i", "-"])
            .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p", "-f", "mp4"])
            .arg(file)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg")
    };
    let (land_tmp, vert_tmp) = (out.join(".creator.part.mp4"), out.join(".creator-vertical.part.mp4"));
    let mut land = pipe(&land_tmp, (w, h));
    let mut vert = only.is_none().then(|| pipe(&vert_tmp, (vw, vh)));
    let mut spin = 0.0f32;
    let mut facing = 0.0f32;
    let mut shooter = hearth_game::ui::Shooter::new(&mut r);
    use std::io::Write;
    for (spec, seconds, speed) in &script {
        let (spec, seconds) = (spec.as_str(), *seconds);
        if let Some(c) = game.world.resource_mut::<creator::Creator>() {
            set(c, spec);
            // "spin:x" in a step: the way she faces from then on (the sway goes round it)
            if spec.split('+').any(|p| p.starts_with("spin:")) {
                facing = c.spin;
                spin = 0.0;
            }
        }
        // the rebuild happens before the first frame of each step
        game.update.run(&mut game.world, 1.0 / fps as f32);
        hearth_game::RendererJobs::run(&mut game.world, &mut r);
        let frames = (seconds * fps as f32) as u32;
        for _ in 0..frames {
            spin += speed / fps as f32;
            if let Some(c) = game.world.resource_mut::<creator::Creator>() {
                c.spin = facing + (spin * 1.0).sin() * 0.9;
                c.spin_to = c.spin;
            }
            game.update.run(&mut game.world, 1.0 / fps as f32);
            let rgba = shooter.shoot(&mut game, &mut r, 1).expect("a frame");
            land.stdin.as_mut().unwrap().write_all(&rgba).expect("the landscape video");
            if let Some(v) = &mut vert {
                v.stdin.as_mut().unwrap().write_all(&vertical(&rgba, w, h, vw, vh)).expect("the vertical video");
            }
        }
        println!("{spec}: {frames} frames");
    }
    drop(land.stdin.take());
    if let Some(v) = &mut vert {
        drop(v.stdin.take());
    }
    let ok = land.wait().map(|s| s.success()).unwrap_or(false) && vert.as_mut().is_none_or(|v| v.wait().map(|s| s.success()).unwrap_or(false));
    if ok {
        std::fs::rename(&land_tmp, out.join("creator.mp4")).expect("the landscape video");
        if vert.is_some() {
            std::fs::rename(&vert_tmp, out.join("creator-vertical.mp4")).expect("the vertical video");
        }
        println!("saved {}", out.display());
    }
}

/// The vertical frame: the view (right of the panel) above, the panel below, on the creator's backdrop colour.
fn vertical(src: &[u8], w: u32, h: u32, vw: u32, vh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (vw * vh * 4) as usize];
    for p in out.chunks_mut(4) {
        p.copy_from_slice(&[44, 42, 66, 255]);
    }
    // copy a region scaled (nearest, sampled at 2x2 for smoothness) into a box
    let mut blit = |sx: u32, sy: u32, sw: u32, sh: u32, dx: u32, dy: u32, dw: u32, dh: u32| {
        for y in 0..dh {
            for x in 0..dw {
                let mut acc = [0u32; 4];
                for (ox, oy) in [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let fx = sx as f32 + (x as f32 + ox) * sw as f32 / dw as f32;
                    let fy = sy as f32 + (y as f32 + oy) * sh as f32 / dh as f32;
                    let i = ((fy as u32).min(h - 1) * w + (fx as u32).min(w - 1)) as usize * 4;
                    for k in 0..4 {
                        acc[k] += src[i + k] as u32;
                    }
                }
                let o = (((dy + y) * vw + dx + x) * 4) as usize;
                for k in 0..4 {
                    out[o + k] = (acc[k] / 4) as u8;
                }
            }
        }
    };
    // the view: right of the panel (x 530..1600), scaled to 1080 wide
    blit(530, 0, 1070, 900, 0, 0, 1080, 908);
    // the panel's top (title, tabs, presets, the first sliders), large enough to read
    blit(104, 16, 410, 430, 75, 935, 930, 975);
    out
}

/// One picture to make: how to set the creator, where it goes, what part of the screen, and its size.
struct Thumb {
    set: Box<dyn Fn(&mut creator::Creator)>,
    out: PathBuf,
    crop: (u32, u32, u32, u32),
    size: (u32, u32),
}

fn thumbs(mut game: Game, base: &Path, force: bool) {
    let (w, h) = (1600u32, 900u32);
    let mut r = hearth_render::Renderer::headless(w, h).expect("a graphics card (or lavapipe)");
    creator::open(&mut game.world, base).expect("the base character");
    let Some(c) = game.world.resource_mut::<creator::Creator>() else { return };
    c.hide_ui = true;
    // where she is on a 1600x900 screen: the whole body, and the face close up
    let face = (880, 140, 1280, 640);
    let hair = (840, 140, 1320, 620);
    let body = (885, 50, 1175, 812);
    let outfit = (850, 60, 1210, 780);
    let mut list: Vec<Thumb> = Vec::new();
    for p in c.packs.hair.clone() {
        let key = format!("file:{}", p.display());
        list.push(Thumb { set: Box::new(move |c| c.hair = key.clone()), out: p.with_extension("png"), crop: hair, size: (240, 240) });
    }
    for p in c.packs.folk.clone() {
        let q = p.clone();
        list.push(Thumb { set: Box::new(move |c| c.become_race(Some(&q))), out: p.with_extension("png"), crop: hair, size: (240, 240) });
    }
    for p in c.packs.outfits.clone() {
        let key = format!("file:{}", p.display());
        list.push(Thumb { set: Box::new(move |c| c.outfit = key.clone()), out: p.with_extension("png"), crop: outfit, size: (180, 360) });
    }
    let close = |c: &mut creator::Creator, near: bool| {
        c.zoom = if near { 1.0 } else { 0.0 };
        c.zoom_to = c.zoom;
    };
    list.push(Thumb { set: Box::new(|_| {}), out: creator::picture_path("base", "as-made", base), crop: outfit, size: (180, 360) });
    list.push(Thumb { set: Box::new(|_| {}), out: creator::picture_path("body", "as-made", base), crop: body, size: (160, 420) });
    for p in hearth_charmaker::shape::PRESETS {
        list.push(Thumb { set: Box::new(move |c| c.body = hearth_charmaker::shape::Body::preset(p)), out: creator::picture_path("body", p, base), crop: body, size: (160, 420) });
    }
    list.push(Thumb { set: Box::new(|_| {}), out: creator::picture_path("face", "as-made", base), crop: face, size: (160, 200) });
    for p in hearth_charmaker::face::PRESETS {
        list.push(Thumb { set: Box::new(move |c| c.face = hearth_charmaker::face::Face::preset(p)), out: creator::picture_path("face", p, base), crop: face, size: (160, 200) });
    }
    let mut shooter = hearth_game::ui::Shooter::new(&mut r);
    for t in list {
        if t.out.exists() && !force {
            continue;
        }
        let near = t.crop == face || t.crop == hair;
        if let Some(c) = game.world.resource_mut::<creator::Creator>() {
            c.reset();
            (t.set)(c);
            close(c, near);
            c.spin = 0.0;
            c.spinning = false;
            c.mark_changed();
        }
        for _ in 0..4 {
            game.update.run(&mut game.world, 1.0 / 30.0);
            hearth_game::RendererJobs::run(&mut game.world, &mut r);
            if !game.world.resource::<creator::Creator>().is_some_and(|c| c.busy()) {
                break;
            }
        }
        let mut rgba = Vec::new();
        for _ in 0..4 {
            game.update.run(&mut game.world, 1.0 / 30.0);
            rgba = shooter.shoot(&mut game, &mut r, 1).expect("the screenshot");
        }
        let Some(full) = image::RgbaImage::from_raw(w, h, rgba) else { continue };
        let (x0, y0, x1, y1) = t.crop;
        let part = image::imageops::crop_imm(&full, x0, y0, x1 - x0, y1 - y0).to_image();
        let small = image::imageops::resize(&part, t.size.0, t.size.1, image::imageops::FilterType::Lanczos3);
        if let Some(dir) = t.out.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match small.save(&t.out) {
            Ok(()) => println!("made {}", t.out.display()),
            Err(e) => eprintln!("couldn't save {}: {e}", t.out.display()),
        }
    }
}
