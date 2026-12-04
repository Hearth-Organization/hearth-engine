use hearth_video::{Recorder, Video};

/// A white bar moving right across a dark blue picture, one column a frame.
fn frame(w: usize, h: usize, k: usize) -> Vec<u8> {
    let mut px = Vec::with_capacity(w * h * 4);
    for _y in 0..h {
        for x in 0..w {
            let bar = x >= k * 2 && x < k * 2 + 8;
            px.extend(if bar { [240, 240, 240, 255] } else { [20, 30, 90, 255] });
        }
    }
    px
}

fn bright_column(rgba: &[u8], w: usize, h: usize) -> usize {
    let y = h / 2;
    (0..w).max_by_key(|&x| rgba[(y * w + x) * 4] as u32 + rgba[(y * w + x) * 4 + 1] as u32).unwrap()
}

#[test]
fn pictures_make_a_film_and_the_film_plays_back_at_its_speed() {
    let (w, h) = (64, 48);
    let mut rec = Recorder::new(w, h).unwrap();
    for k in 0..24 {
        rec.add(&frame(w, h, k)).unwrap();
    }
    assert_eq!(rec.frames, 24);
    assert!(Recorder::new(63, 48).err().expect("odd sizes are refused").contains("even"));
    let dir = std::env::temp_dir().join(format!("hearth-video-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("bar.h264");
    rec.save(&file).unwrap();

    let mut v = Video::open(&file, 24.0).unwrap();
    assert_eq!((v.width, v.height), (w, h));
    assert_eq!(v.rgba().len(), w * h * 4);
    // The first picture: the bar at the left; the background still dark blue.
    let first = v.rgba().to_vec();
    assert!(bright_column(&first, w, h) < 10, "{}", bright_column(&first, w, h));
    let bg = &first[((h / 2) * w + w - 2) * 4..((h / 2) * w + w - 1) * 4];
    assert!(bg[2] > bg[0] + 30, "dark blue: {bg:?}");
    // Half a second in at 24 a second: about the twelfth picture, the bar about 24 columns along.
    assert!(v.advance(0.5).unwrap());
    let at = bright_column(v.rgba(), w, h);
    assert!((20..34).contains(&at), "the bar moved with the film: column {at}");
    // To the end: finished, the last picture kept.
    v.advance(5.0).unwrap();
    assert!(v.finished());
    assert!(!v.advance(1.0).unwrap(), "nothing changes after the end");
    // Looping: it starts again.
    let mut l = Video::open(&file, 24.0).unwrap();
    l.looping = true;
    l.advance(1.2).unwrap();
    assert!(!l.finished());
    let at = bright_column(l.rgba(), w, h);
    assert!(at < 20, "back near the start the second time round: column {at}");
    assert!(Video::open(&dir.join("x.avi"), 24.0).err().expect(".avi is refused").contains(".avi"));
    let _ = std::fs::remove_dir_all(&dir);
}
