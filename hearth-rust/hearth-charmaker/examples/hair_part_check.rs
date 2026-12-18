//! Prints what a hair part brings: `cargo run --example hair_part_check -- BASE.vrm DONOR.vrm`
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut base = hearth_assets::load(std::path::Path::new(&a[1])).expect("base");
    let donor = hearth_assets::load(std::path::Path::new(&a[2])).expect("donor");
    for (k, m) in donor.meshes.iter().enumerate() {
        for (data, mat) in &m.parts {
            let name = mat.map(|i| donor.materials[i].name.clone()).unwrap_or_default();
            let mat = mat.map(|i| &donor.materials[i]);
            println!("donor mesh {k} {name}: {} verts {} idx cutoff {:?} tex {:?}", data.vertices.len(), data.indices.len(), mat.map(|m| m.alpha_cutoff), mat.map(|m| m.texture));
        }
    }
    println!("{:?}", hearth_charmaker::hair_parts::transplant(&mut base, &donor));
    let m = base.meshes.last().unwrap();
    let drawn_mask = |d: &hearth_render::MeshData| { let mut v = vec![false; d.vertices.len()]; for &i in &d.indices { v[i as usize] = true; } v };
    for (data, mat) in &m.parts {
        let used = drawn_mask(data);
        let (mut lo, mut hi) = ([9e9f32; 3], [-9e9f32; 3]);
        let mut js = std::collections::BTreeSet::new();
        for (i, v) in data.vertices.iter().enumerate() { if !used[i] { continue } for c in 0..3 { lo[c] = lo[c].min(v.pos[c]); hi[c] = hi[c].max(v.pos[c]); } js.insert(data.joints[i][0]); }
        let mm = &base.materials[mat.unwrap()];
        println!("part {}: {:?}..{:?} joints {:?} cutoff {} tex {:?} img {:?}", mm.name, lo, hi, js.len(), mm.alpha_cutoff, mm.texture, mm.texture.map(|t| (base.images[t].width, base.images[t].height)));
    }
}
