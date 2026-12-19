//! A heavy model's detail levels: a 1.2-million-triangle lumpy ball built, and what's drawn from near to far.
//! Slow, so not run by default: `cargo test --release -p hearth-detail --test levels_probe -- --ignored --nocapture`.

#[test]
#[ignore]
fn a_heavy_model_draws_a_few_thousand_triangles_far_away() {
    let (rings, segs) = (600u32, 1000u32);
    let mut vertices = Vec::new();
    for r in 0..=rings {
        let th = std::f32::consts::PI * r as f32 / rings as f32;
        for sgi in 0..=segs {
            let ph = std::f32::consts::TAU * sgi as f32 / segs as f32;
            let p = [th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin()];
            let b = 1.0 + 0.12 * (p[0] * 7.0).sin() * (p[1] * 5.0).cos();
            vertices.push(hearth_detail::Vertex { pos: [p[0] * b, p[1] * b, p[2] * b], normal: p, uv: [sgi as f32 / segs as f32, r as f32 / rings as f32] });
        }
    }
    let mut indices = Vec::new();
    for r in 0..rings {
        for sgi in 0..segs {
            let a = r * (segs + 1) + sgi;
            let b = a + segs + 1;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    let d = hearth_detail::build(&hearth_detail::Mesh { vertices, indices }).unwrap();
    let mut per = std::collections::BTreeMap::new();
    let mut errs = std::collections::BTreeMap::new();
    for c in &d.clusters {
        let e = per.entry(c.level).or_insert((0u32, 0u32));
        e.0 += 1;
        e.1 += c.index_count / 3;
        let x = errs.entry(c.level).or_insert(0f32); *x = x.max(c.error);
    }
    eprintln!("levels {}: {:?}\nerrors {:?}", d.levels, per, errs);
    let paged = hearth_detail::pages::Paged::from_detail(&d, hearth_detail::pages::PAGE_BYTES);
    for dist in [4.0f32, 12.0, 40.0, 120.0] {
        let cut = paged.cut([0.0, 0.0, dist], 470.0, 1.0);
        let tris = paged.triangle_count(&cut);
        eprintln!("at {dist} m: {} pieces, {tris} triangles", cut.len());
        if dist >= 120.0 {
            assert!(tris < 10_000, "far away it's a few thousand triangles, not {tris}");
        }
    }
    for l in 0..d.levels {
        let mut e: Vec<f32> = d.clusters.iter().filter(|c| c.level == l).map(|c| c.error).collect();
        e.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if !e.is_empty() { eprintln!("level {l}: median {:.4} 90% {:.4} max {:.4}", e[e.len() / 2], e[e.len() * 9 / 10], e[e.len() - 1]); }
    }
}
