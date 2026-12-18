//! Makes a character from the default settings and saves it as a VRM.
//!
//! cargo run --release -p hearth-charmaker --example make -- out.vrm

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "character.vrm".into());
    let settings = hearth_charmaker::Settings::default();
    let t = std::time::Instant::now();
    let ch = hearth_charmaker::make(&settings);
    let verts: usize = ch.parts.iter().map(|(_, m)| m.positions.len()).sum();
    let tris: usize = ch.parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
    println!("made in {:.1} s: {} vertices, {} triangles, {} parts", t.elapsed().as_secs_f32(), verts, tris, ch.parts.len());
    std::fs::write(&out, hearth_charmaker::vrm::save(&ch, "Dragongamer9")).unwrap();
    println!("saved {out}");
}
