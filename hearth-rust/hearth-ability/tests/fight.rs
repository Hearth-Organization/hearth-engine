//! Whole fights: the anime RPG's sword combo against a training dummy, Noclip Protocol's rifle, burning, dodging.
//! The combo's timeline is drawn to target/renders/ability-combo.png.

use glam::Vec3;
use hearth_ability::{examples, Arena, Event, Tag};

const DT: f32 = 1.0 / 60.0;

fn sword_fight() -> (Arena, u64, u64) {
    let mut a = Arena::new(examples::book());
    let hero = a.add("Hero", 1, &["Light slash", "Heavy slash", "Dodge", "Fireball"], "Sword");
    let dummy = a.add("Dummy", 2, &["Dodge"], "");
    a.fighter_mut(hero).unwrap().weapon = examples::sword();
    a.fighter_mut(hero).unwrap().hurtboxes = examples::body();
    let d = a.fighter_mut(dummy).unwrap();
    d.hurtboxes = examples::body();
    d.position = Vec3::new(0.0, 1.0, 0.0);
    (a, hero, dummy)
}

/// One row of the timeline: time, the dummy's health, the hero's stamina, which windows were open, whether a hit
/// landed.
struct Frame {
    health: f32,
    stamina: f32,
    hit_open: bool,
    combo_open: bool,
    landed: bool,
    step: usize,
}

#[test]
fn a_three_hit_combo_and_a_finisher() {
    let (mut a, hero, dummy) = sword_fight();
    let presses = [(0usize, "light"), (21, "light"), (42, "light"), (63, "heavy")];
    let mut frames = Vec::new();
    let mut events = Vec::new();
    for f in 0..140 {
        for (at, input) in presses {
            if at == f {
                a.press(hero, input);
            }
        }
        a.step(DT);
        let h = a.fighter(hero).unwrap();
        frames.push(Frame {
            health: a.fighter(dummy).unwrap().system.attributes.get("health"),
            stamina: h.system.attributes.get("stamina"),
            hit_open: h.runner.is_open("hit"),
            combo_open: h.runner.is_open("combo"),
            landed: !a.hits.is_empty(),
            step: h.runner.step.map(|s| s + 1).unwrap_or(0),
        });
        events.extend(a.take_events());
        if f == 90 {
            assert!(a.fighter(dummy).unwrap().system.tags.has(&Tag::new("State.Staggered")), "the finisher staggers");
        }
    }
    let steps: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            Event::Combo { step, .. } => Some(step.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(steps, ["Slash 1", "Slash 2", "Slash 3", "Finisher"]);
    let hits = events.iter().filter(|e| matches!(e, Event::Hit { .. })).count();
    assert_eq!(hits, 4, "each swing hits once");
    assert_eq!(a.fighter(dummy).unwrap().system.attributes.get("health"), 100.0 - 12.0 * 3.0 - 30.0);
    assert_eq!(a.fighter(hero).unwrap().system.attributes.get("stamina"), 100.0 - 8.0 * 3.0 - 20.0);
    assert!(!a.fighter(dummy).unwrap().system.tags.has(&Tag::new("State.Staggered")), "the stagger wore off");
    assert_eq!(a.fighter(hero).unwrap().runner.step, None, "back to standing");
    draw(&frames);
}

#[test]
fn a_dodge_makes_the_hit_miss_and_a_spell_waits_for_the_attack() {
    let (mut a, hero, dummy) = sword_fight();
    a.press(hero, "light");
    for f in 0..40 {
        if f == 5 {
            a.start(dummy, "Dodge").unwrap();
        }
        a.step(DT);
    }
    let d = &a.fighter(dummy).unwrap().system;
    assert_eq!(d.attributes.get("health"), 100.0, "dodged");
    assert_eq!(d.attributes.get("stamina"), 85.0);
    // A spell can't start while the attack runs.
    a.press(hero, "light");
    a.step(DT);
    let why = a.start(hero, "Fireball").unwrap_err();
    assert_eq!(why, "Fireball can't start while Light slash is going");
    // Too little stamina: the combo doesn't start, and the fighter is told why.
    a.fighter_mut(hero).unwrap().system.attributes.set_base("stamina", 3.0, &[]);
    for _ in 0..40 {
        a.step(DT);
    }
    a.take_events();
    a.press(hero, "light");
    a.step(DT);
    let refused: Vec<String> = a
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Refused { why, .. } => Some(why),
            _ => None,
        })
        .collect();
    assert_eq!(refused, ["not enough stamina for Light slash (3 of 8)"]);
    assert_eq!(a.fighter(hero).unwrap().runner.step, None);
}

#[test]
fn burning_stacks_and_ticks() {
    let (mut a, hero, dummy) = sword_fight();
    a.apply(dummy, "Burn", Some(hero)).unwrap();
    a.apply(dummy, "Burn", Some(hero)).unwrap();
    assert!(a.fighter(dummy).unwrap().system.tags.has(&Tag::new("State.Burning")));
    for _ in 0..183 {
        a.step(DT);
    }
    let d = &a.fighter(dummy).unwrap().system;
    assert_eq!(d.attributes.get("health"), 100.0 - 3.0 * 8.0, "two stacks, three seconds");
    assert!(!d.tags.has(&Tag::new("State.Burning")));
    assert!(d.effects.is_empty());
}

#[test]
fn a_rifle_runs_dry_reloads_and_rewards_head_shots() {
    let mut a = Arena::new(examples::book());
    let me = a.add("Soldier", 1, &["Rifle shot", "Reload"], "");
    let them = a.add("Hound", 2, &[], "");
    a.fighter_mut(them).unwrap().hurtboxes = examples::body();
    a.fighter_mut(them).unwrap().position = Vec3::new(0.0, 10.0, 0.0);
    // A head shot: twice the damage.
    let hit = a.shoot(me, "Rifle shot", Vec3::new(0.0, 0.0, 1.74), Vec3::Y, 50.0).unwrap().expect("it hits");
    assert_eq!(hit.part, "head");
    assert_eq!(a.fighter(them).unwrap().system.attributes.get("health"), 100.0 - 36.0);
    // The fire rate.
    let why = a.shoot(me, "Rifle shot", Vec3::new(0.0, 0.0, 1.0), Vec3::Y, 50.0).unwrap_err();
    assert!(why.starts_with("Rifle shot is cooling down"), "{why}");
    for _ in 0..7 {
        a.step(DT);
    }
    let hit = a.shoot(me, "Rifle shot", Vec3::new(0.0, 0.0, 1.0), Vec3::Y, 50.0).unwrap().unwrap();
    assert_eq!(hit.part, "body");
    assert_eq!(a.fighter(them).unwrap().system.attributes.get("health"), 100.0 - 36.0 - 18.0);
    // Empty the magazine into the sky.
    for _ in 0..28 {
        for _ in 0..7 {
            a.step(DT);
        }
        assert_eq!(a.shoot(me, "Rifle shot", Vec3::ZERO, Vec3::Z, 50.0), Ok(None));
    }
    for _ in 0..7 {
        a.step(DT);
    }
    assert_eq!(a.shoot(me, "Rifle shot", Vec3::ZERO, Vec3::Z, 50.0), Err("not enough ammo for Rifle shot (0 of 1)".to_string()));
    a.start(me, "Reload").unwrap();
    assert_eq!(a.shoot(me, "Rifle shot", Vec3::ZERO, Vec3::Z, 50.0), Err("Rifle shot blocked by State.Reloading".to_string()));
    for _ in 0..100 {
        a.step(DT);
    }
    assert_eq!(a.fighter(me).unwrap().system.attributes.get("ammo"), 30.0, "reloaded at the end of the reload");
    assert!(a.shoot(me, "Rifle shot", Vec3::ZERO, Vec3::Z, 50.0).is_ok());
}

#[test]
fn the_book_saves_and_loads() {
    let dir = std::env::temp_dir().join(format!("hearth-ability-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("abilities.json");
    assert_eq!(hearth_ability::Book::load(&file).unwrap(), hearth_ability::Book::default(), "no file: an empty book");
    let b = examples::book();
    b.save(&file).unwrap();
    // Saved again: the first save is kept as the backup.
    b.save(&file).unwrap();
    assert_eq!(hearth_ability::Book::load(&file).unwrap(), b);
    std::fs::write(&file, "{ broken").unwrap();
    assert_eq!(hearth_ability::Book::load(&file).unwrap(), b, "a broken file: its backup");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The timeline: the move under way (bands), the hit window (red) and combo window (blue), the dummy's health
/// (green) and the hero's stamina (yellow), and each landed hit (white).
fn draw(frames: &[Frame]) {
    let (w, h) = (1200u32, 420u32);
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([22, 20, 26, 255]));
    let col_w = w as f32 / frames.len() as f32;
    let rect = |img: &mut image::RgbaImage, x0: f32, y0: u32, x1: f32, y1: u32, c: [u8; 4]| {
        for y in y0..y1.min(h) {
            for x in (x0.max(0.0) as u32)..(x1.ceil() as u32).min(w) {
                img.put_pixel(x, y, image::Rgba(c));
            }
        }
    };
    let bands = [[60, 50, 70, 255], [80, 60, 90, 255], [60, 70, 100, 255], [110, 60, 60, 255]];
    for (k, f) in frames.iter().enumerate() {
        let x0 = k as f32 * col_w;
        let x1 = x0 + col_w;
        if f.step > 0 {
            rect(&mut img, x0, 20, x1, 60, bands[(f.step - 1) % bands.len()]);
        }
        if f.hit_open {
            rect(&mut img, x0, 70, x1, 95, [230, 70, 60, 255]);
        }
        if f.combo_open {
            rect(&mut img, x0, 100, x1, 125, [70, 130, 240, 255]);
        }
        if f.landed {
            rect(&mut img, x0, 20, x1 + 2.0, 400, [250, 250, 250, 255]);
        }
        let hy = 400 - (f.health / 100.0 * 250.0) as u32;
        rect(&mut img, x0, hy, x1, hy + 4, [90, 220, 110, 255]);
        let sy = 400 - (f.stamina / 100.0 * 250.0) as u32;
        rect(&mut img, x0, sy, x1, sy + 4, [240, 200, 60, 255]);
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/renders/ability-combo.png");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    img.save(&out).unwrap();
}
