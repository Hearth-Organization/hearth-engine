//! Prints a VRoid character's hair materials: colour, toon shade, double-sided, cutoff.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = hearth_assets::load(std::path::Path::new(&a[1])).expect("model");
    for m in f.materials.iter().filter(|m| m.name.to_ascii_lowercase().contains("hair")) {
        println!("{}: color {:?} shade {:?} double {} cutoff {} tex {:?}", m.name, m.color, m.toon.as_ref().map(|t| t.shade), m.double_sided, m.alpha_cutoff, m.texture);
    }
}
