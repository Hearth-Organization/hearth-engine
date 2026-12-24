//! Any square of Neverdeep's planet as a region file, without building the game.
//!
//! `planet_square <world folder> <heights.bin> <latitude> <longitude> <out.json>`, or a region built by hand and how
//! many squares east and north of it: `planet_square <world folder> <heights.bin> varenhold -1 0 <out.json>`. An
//! `<out.json>` that ends in `/` is a folder: the file is named by its row and column. `SPAN=3x3` writes the squares
//! round it too (into a folder).

use std::path::Path;

#[path = "region_parts/planet.rs"]
#[allow(dead_code)]
mod planet;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 4 {
        eprintln!("planet_square <world folder> <heights.bin> <latitude> <longitude> <out.json>\nplanet_square <world folder> <heights.bin> <region> <squares east> <squares north> <out.json>");
        std::process::exit(2);
    }
    let t = std::time::Instant::now();
    let pl = match planet::Planet::open(Path::new(&a[0]), Path::new(&a[1])) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    println!("the planet opened in {:.1} s", t.elapsed().as_secs_f32());
    let (square, out) = match a[2].parse::<f64>() {
        Ok(lat) => (pl.square_at(lat, a[3].parse().expect("a longitude")), a.get(4)),
        Err(_) => {
            let s = pl.hand_square(&a[2]).expect("a region built by hand");
            let n = |k: usize| a.get(k).and_then(|v| v.parse().ok()).unwrap_or(0);
            (pl.next(s, n(3), n(4)), a.get(5))
        }
    };
    let (w, h) = std::env::var("SPAN").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)))).unwrap_or((1, 1));
    for north in -(h / 2)..=(h - 1) / 2 {
        for east in -(w / 2)..=(w - 1) / 2 {
            let s = pl.next(square, east, north);
            let t = std::time::Instant::now();
            let v = pl.region(s);
            let took = t.elapsed().as_secs_f32();
            let (lat, lon) = pl.middle(s);
            let n = |k: &str| v[k].as_array().map(|a| a.len()).unwrap_or(0);
            let names = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).collect::<Vec<_>>().join(", ");
            println!(
                "{} ({lat:.4}, {lon:.4}; row {}, column {}): {}. {} feet up, {} ridges and {} hills, {} rivers and becks, {} lakes{}, {} woods, {} roads; towns: {}; castles: {}; {} things; lairs: {}; {} hidden things, {} herds. Made in {:.2} s.",
                v["name"].as_str().unwrap_or(""), s.row, s.col, v["band"].as_str().unwrap_or("built by hand"), v["base"], n("ridges"), n("hills"), n("rivers"), n("lakes"), if v["coast"].is_object() { ", the sea" } else { "" }, n("woods"), n("roads"), names("towns"), names("castles"), n("things"), names("lairs"), n("eggs"), n("wilds"), took
            );
            if let Some(o) = out {
                let p = if o.ends_with('/') || w * h > 1 { Path::new(o).join(format!("{}-{}.json", s.row, s.col)) } else { o.into() };
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                std::fs::write(&p, v.to_string()).expect("the region's file");
            }
        }
    }
}
