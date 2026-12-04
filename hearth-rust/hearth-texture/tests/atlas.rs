use hearth_texture::atlas::{Atlas, Picture, BORDER};

fn solid(name: &str, w: u32, h: u32, c: [u8; 4]) -> Picture {
    Picture { name: name.into(), width: w, height: h, rgba: c.iter().copied().cycle().take((w * h * 4) as usize).collect() }
}

#[test]
fn pictures_pack_into_one_texture_and_are_found_again() {
    let pics = vec![
        solid("health bar", 120, 16, [200, 30, 30, 255]),
        solid("crosshair", 32, 32, [255, 255, 255, 200]),
        solid("ammo icon", 24, 40, [200, 180, 40, 255]),
        solid("compass", 100, 100, [40, 60, 200, 255]),
        solid("dot", 1, 1, [0, 255, 0, 255]),
    ];
    let a = Atlas::pack(&pics, 1024).unwrap();
    assert!(a.width.is_power_of_two() && a.height.is_power_of_two() && a.width <= 256 && a.height <= 256, "{} x {}", a.width, a.height);
    // Each picture is where its place says, whole; no two places (with their borders) overlap.
    for p in &pics {
        let [x, y, w, h] = a.rect(&p.name).unwrap();
        assert_eq!((w, h), (p.width, p.height));
        for (dx, dy) in [(0, 0), (w - 1, h - 1), (w / 2, h / 2)] {
            let i = (((y + dy) * a.width + x + dx) * 4) as usize;
            assert_eq!(&a.rgba[i..i + 4], &p.rgba[..4], "{} at {dx},{dy}", p.name);
        }
        // Its border copies its edge (no bleeding from a neighbour when filtered).
        let i = (((y - 1) * a.width + x - 1) * 4) as usize;
        assert_eq!(&a.rgba[i..i + 4], &p.rgba[..4], "{}'s border", p.name);
    }
    let grown = |r: [u32; 4]| [r[0] - BORDER, r[1] - BORDER, r[0] + r[2] + BORDER, r[1] + r[3] + BORDER];
    for (i, p) in a.places.iter().enumerate() {
        for q in &a.places[i + 1..] {
            let (r, s) = (grown(p.rect), grown(q.rect));
            assert!(r[2] <= s[0] || s[2] <= r[0] || r[3] <= s[1] || s[3] <= r[1], "{} and {} overlap", p.name, q.name);
        }
    }
    let uv = a.uv("compass").unwrap();
    assert!(uv[0] < uv[2] && uv[1] < uv[3] && uv[2] <= 1.0 && uv[3] <= 1.0);
    assert!(a.uv("missing").is_none());
    // The index text reads back the same.
    assert_eq!(Atlas::read_index(&a.index()).unwrap(), a.places);
    assert!(Atlas::read_index("half a line").is_err());
    // Mistakes are said plainly.
    assert!(Atlas::pack(&[solid("big", 600, 600, [0; 4])], 512).unwrap_err().contains("don't fit"));
    assert!(Atlas::pack(&[solid("a", 2, 2, [0; 4]), solid("a", 3, 3, [0; 4])], 512).unwrap_err().contains("two pictures"));
    let mut broken = solid("short", 4, 4, [0; 4]);
    broken.rgba.pop();
    assert!(Atlas::pack(&[broken], 512).unwrap_err().contains("isn't a whole picture"));
}
