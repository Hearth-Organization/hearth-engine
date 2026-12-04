use hearth_texture::*;

/// A smooth, colourful test picture with a gradient alpha.
fn picture(w: usize, h: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            v.extend([(fx * 255.0) as u8, (fy * 255.0) as u8, (((fx + fy) * 3.0).sin() * 127.0 + 128.0) as u8, (fx * 255.0) as u8]);
        }
    }
    v
}

#[test]
fn every_format_round_trips_with_good_quality() {
    let (w, h) = (64, 48);
    let src = picture(w, h);
    for (bc, channels, at_least) in [(Bc::Bc1, vec![0, 1, 2], 32.0), (Bc::Bc3, vec![0, 1, 2, 3], 32.0), (Bc::Bc4, vec![0], 40.0), (Bc::Bc5, vec![0, 1], 40.0)] {
        let rgba = to_rgba8(&src, Source::Rgba8, w, h, w * 4, bc).unwrap();
        let data = compress(&rgba, w, h, bc, 2, [1.0, 1.0, 1.0]);
        assert_eq!(data.len(), bc.compressed_size(w, h));
        let back = decompress(&data, w, h, bc).unwrap();
        let q = psnr(&rgba, &back, &channels);
        assert!(q >= at_least, "{bc:?}: {q:.1} dB");
    }
}

#[test]
fn slower_is_at_least_as_good_and_odd_sizes_work() {
    let (w, h) = (37, 13); // not a multiple of 4
    let rgba = to_rgba8(&picture(w, h), Source::Rgba8, w, h, w * 4, Bc::Bc1).unwrap();
    let fast = decompress(&compress(&rgba, w, h, Bc::Bc1, 0, [1.0; 3]), w, h, Bc::Bc1).unwrap();
    let slow = decompress(&compress(&rgba, w, h, Bc::Bc1, 3, [1.0; 3]), w, h, Bc::Bc1).unwrap();
    assert!(psnr(&rgba, &slow, &[0, 1, 2]) >= psnr(&rgba, &fast, &[0, 1, 2]) - 0.01);
    for (w, h) in [(1, 1), (2, 2), (3, 5)] {
        let rgba = to_rgba8(&picture(w, h), Source::Rgba8, w, h, w * 4, Bc::Bc5).unwrap();
        let d = compress(&rgba, w, h, Bc::Bc5, 2, [1.0; 3]);
        assert_eq!(d.len(), w.div_ceil(4) * h.div_ceil(4) * 16, "whole blocks, even for tiny mips");
        decompress(&d, w, h, Bc::Bc5).unwrap();
    }
}

#[test]
fn bc1_ignores_alpha_and_bc1a_cuts_it_out() {
    let (w, h) = (8, 8);
    let mut src = picture(w, h);
    for p in src.as_chunks_mut::<4>().0.iter_mut() {
        p[3] = if p[0] > 128 { 255 } else { 0 };
    }
    let solid = decompress(&compress(&to_rgba8(&src, Source::Rgba8, w, h, w * 4, Bc::Bc1).unwrap(), w, h, Bc::Bc1, 2, [1.0; 3]), w, h, Bc::Bc1).unwrap();
    assert!(solid.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    let cut = decompress(&compress(&to_rgba8(&src, Source::Rgba8, w, h, w * 4, Bc::Bc1a).unwrap(), w, h, Bc::Bc1a, 2, [1.0; 3]), w, h, Bc::Bc1a).unwrap();
    for (a, b) in src.as_chunks::<4>().0.iter().zip(cut.as_chunks::<4>().0.iter()) {
        assert_eq!(a[3] == 0, b[3] == 0, "see-through pixels stay see-through");
    }
}

#[test]
fn sources_with_pitch_floats_and_one_channel() {
    let (w, h) = (4, 4);
    // Float RGBA with padding at the end of each row.
    let pitch = w * 16 + 8;
    let mut f = vec![0u8; pitch * h];
    for y in 0..h {
        for x in 0..w {
            for (k, v) in [0.5f32, 1.0, -1.0, 2.0].iter().enumerate() {
                f[y * pitch + x * 16 + k * 4..y * pitch + x * 16 + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
        }
    }
    let rgba = to_rgba8(&f, Source::Rgba32F, w, h, pitch, Bc::Bc5).unwrap();
    assert_eq!(&rgba[..4], &[128, 255, 0, 255], "floats are clamped to 0..1");
    let r8 = to_rgba8(&[7u8; 16], Source::R8, w, h, w, Bc::Bc4).unwrap();
    assert_eq!(&r8[..4], &[7, 7, 7, 255]);
    assert!(to_rgba8(&[0u8; 10], Source::Rgba8, w, h, w * 4, Bc::Bc1).is_err());
    assert!(decompress(&[0u8; 4], 4, 4, Bc::Bc1).is_err());
}

#[test]
fn bc7_keeps_colour_and_alpha_closer_than_bc3() {
    // A fade across (colour and see-through together, as a decal or a smoke sheet): BC7's sixteen steps keep it
    // smooth where BC3's four colour steps band.
    let (w, h) = (64, 48);
    let fade: Vec<u8> = (0..w * h).flat_map(|i| {
        let x = (i % w) as f32 / w as f32;
        [(40.0 + x * 180.0) as u8, (90.0 + x * 60.0) as u8, (200.0 - x * 150.0) as u8, (x * 255.0) as u8]
    }).collect();
    let bc7 = compress(&fade, w, h, Bc::Bc7, 2, [1.0; 3]);
    assert_eq!(bc7.len(), Bc::Bc7.compressed_size(w, h));
    assert_eq!(bc7.len(), 16 * 12 * 16);
    // Read back by an independent BC7 reader (bcdec).
    let back = decompress(&bc7, w, h, Bc::Bc7).unwrap();
    let q7 = psnr(&fade, &back, &[0, 1, 2, 3]);
    let bc3 = decompress(&compress(&fade, w, h, Bc::Bc3, 2, [1.0; 3]), w, h, Bc::Bc3).unwrap();
    let q3 = psnr(&fade, &bc3, &[0, 1, 2, 3]);
    assert!(q7 > 42.0 && q7 > q3, "BC7 {q7:.1} dB, BC3 {q3:.1} dB");
    // A busier picture still comes back well.
    let src = picture(w, h);
    let q = psnr(&src, &decompress(&compress(&src, w, h, Bc::Bc7, 2, [1.0; 3]), w, h, Bc::Bc7).unwrap(), &[0, 1, 2, 3]);
    assert!(q > 30.0, "{q:.1} dB");
    // Flat colour comes back almost exactly; odd sizes work.
    let flat: Vec<u8> = [200u8, 30, 90, 128].repeat(5 * 7);
    let back = decompress(&compress(&flat, 5, 7, Bc::Bc7, 2, [1.0; 3]), 5, 7, Bc::Bc7).unwrap();
    assert!(back.as_chunks::<4>().0.iter().all(|p| p.iter().zip([200u8, 30, 90, 128]).all(|(a, b)| a.abs_diff(b) <= 1)), "{:?}", &back[..8]);
}

#[test]
fn bc6h_keeps_light_brighter_than_white() {
    // A sky-like HDR picture: dim blue up to a sun many times brighter than white.
    let (w, h) = (32, 32);
    let mut rgb = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f32 - 20.0).powi(2) + (y as f32 - 10.0).powi(2)).sqrt();
            let sun = 60.0 * (-d * 0.4).exp();
            rgb.extend([0.2 + sun, 0.35 + sun * 0.9, 0.8 + sun * 0.7]);
        }
    }
    let packed = bc6h::compress(&rgb, w, h);
    assert_eq!(packed.len(), 8 * 8 * 16);
    let back = bc6h::decompress(&packed, w, h);
    let mut worst = 0.0f32;
    for (a, b) in rgb.iter().zip(&back) {
        worst = worst.max(((a + 0.01).ln() - (b + 0.01).ln()).abs());
    }
    assert!(worst < 0.12, "every value within about 12%: worst {worst}");
    let brightest = back.iter().copied().fold(0.0f32, f32::max);
    assert!(brightest > 40.0, "the sun stays far brighter than white: {brightest}");
    assert_eq!(bc6h::to_half(1.0), 0x3c00);
    assert_eq!(bc6h::to_half(-3.0), 0);
    assert_eq!(bc6h::to_half(1.0e9), 0x7bff);
}

#[test]
fn a_panorama_becomes_six_faces_looking_the_right_way() {
    // Bright straight up, dark straight down, red towards +X: a panorama made from directions.
    let (w, h) = (64, 32);
    let mut pano = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let lon = (x as f32 + 0.5) / w as f32 * std::f32::consts::TAU - std::f32::consts::PI;
            let lat = (y as f32 + 0.5) / h as f32 * std::f32::consts::PI;
            let dir = [lat.sin() * lon.sin(), lat.cos(), -lat.sin() * lon.cos()];
            pano.extend([dir[0].max(0.0), (dir[1] + 1.0) * 0.5, 0.0]);
        }
    }
    let faces = cube::from_panorama(&pano, w, h, 8);
    assert_eq!(faces.len(), 6);
    let middle = |f: &Vec<f32>| [f[(4 * 8 + 4) * 3], f[(4 * 8 + 4) * 3 + 1]];
    assert!(middle(&faces[0])[0] > 0.9, "+X is the red side: {:?}", middle(&faces[0]));
    assert!(middle(&faces[1])[0] < 0.05);
    assert!(middle(&faces[2])[1] > 0.95 && middle(&faces[3])[1] < 0.05, "+Y up is bright, -Y down is dark");
    let half = cube::half(&faces[2], 8);
    assert_eq!(half.len(), 4 * 4 * 3);
}

#[test]
fn presets_pick_the_format_from_the_name() {
    for (name, preset, bc) in [
        ("Textures/brick.png", Preset::Albedo, Bc::Bc1),
        ("brick_n.png", Preset::Normals, Bc::Bc5),
        ("brick_rough.png", Preset::Greyscale, Bc::Bc4),
        ("brick_orm.png", Preset::Packed, Bc::Bc7),
        ("lamp_emissive.png", Preset::Emissive, Bc::Bc7),
    ] {
        assert_eq!(Preset::for_file(name), preset, "{name}");
        assert_eq!(preset.bc(false), bc, "{name}");
    }
    assert_eq!(Preset::Albedo.bc(true), Bc::Bc3);
    assert_eq!(Preset::for_file("level0_sky.hdr"), Preset::Skybox);
    assert_eq!(Preset::for_file("outside_skybox.png"), Preset::Skybox);
    assert!(Preset::Albedo.srgb() && !Preset::Packed.srgb());
}
