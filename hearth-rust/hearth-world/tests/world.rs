use std::cell::RefCell;
use std::rc::Rc;

use glam::{Quat, Vec3};
use hearth_world::scene::Registry;
use hearth_world::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Health(f32);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Door {
    locked: bool,
}

#[test]
fn entities_components_and_ids_that_never_lie() {
    let mut w = World::new();
    let a = w.spawn_named("Player", Transform::default());
    let b = w.spawn();
    w.insert(a, Health(100.0));
    w.insert(b, Health(20.0));
    w.insert(b, Door { locked: true });
    assert_eq!(w.get::<Health>(a), Some(&Health(100.0)));
    assert_eq!(w.count::<Health>(), 2);
    assert_eq!(w.with_both::<Health, Door>(), vec![b]);
    w.for_each_mut::<Health>(|_, h| h.0 -= 5.0);
    assert_eq!(w.get::<Health>(b), Some(&Health(15.0)));
    assert_eq!(w.find("Player"), Some(a));
    w.despawn(b);
    assert!(!w.is_alive(b));
    assert_eq!(w.get::<Health>(b), None);
    let c = w.spawn();
    assert_eq!(c.index, b.index, "the slot is used again");
    assert!(!w.is_alive(b) && w.is_alive(c), "but the old id doesn't point at the new entity");
    w.insert(b, Health(1.0));
    assert_eq!(w.count::<Health>(), 1, "giving a removed entity a component does nothing");
    assert_eq!(w.remove::<Health>(a), Some(Health(95.0)));
    assert!(!w.has::<Health>(a));
}

#[test]
fn children_move_with_their_parents_and_go_with_them() {
    let mut w = World::new();
    let car = w.spawn_named("Car", Transform::at(Vec3::new(10.0, 0.0, 0.0)));
    let wheel = w.spawn_named("Wheel", Transform::at(Vec3::new(1.0, 0.0, 0.0)));
    let bolt = w.spawn_named("Bolt", Transform::at(Vec3::new(0.0, 0.5, 0.0)));
    w.set_parent(wheel, Some(car)).unwrap();
    w.set_parent(bolt, Some(wheel)).unwrap();
    assert!(w.set_parent(car, Some(bolt)).unwrap_err().contains("its own parent"));
    w.get_mut::<Transform>(car).unwrap().rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    w.update_transforms();
    let at = w.get::<GlobalTransform>(bolt).unwrap().0.transform_point3(Vec3::ZERO);
    assert!((at - Vec3::new(9.5, 1.0, 0.0)).length() < 1e-4, "the bolt follows the turned car: {at}");
    w.despawn(car);
    assert!(!w.is_alive(wheel) && !w.is_alive(bolt), "children go with their parent");
    assert!(w.entities().is_empty());
}

#[test]
fn systems_run_in_order_each_frame_with_time() {
    let mut w = World::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut s = Schedule::default();
    let (l1, l2) = (log.clone(), log.clone());
    s.add("move", move |w| {
        let dt = w.resource::<Time>().unwrap().delta;
        w.for_each_mut::<Transform>(|_, t| t.translation.x += 2.0 * dt);
        l1.borrow_mut().push("move");
    })
    .add("report", move |_| l2.borrow_mut().push("report"));
    let e = w.spawn_named("Ball", Transform::default());
    for _ in 0..10 {
        s.run(&mut w, 0.1);
    }
    assert_eq!(s.names(), ["move", "report"]);
    assert_eq!(log.borrow()[..2], ["move", "report"]);
    assert_eq!(w.resource::<Time>().unwrap().frame, 10);
    assert!((w.get::<GlobalTransform>(e).unwrap().0.w_axis.x - 2.0).abs() < 1e-4);
}

#[test]
fn levels_save_and_load_with_their_parents_and_components() {
    let mut w = World::new();
    let room = w.spawn_named("Room", Transform::at(Vec3::new(5.0, 0.0, 0.0)));
    let door = w.spawn_named("Door", Transform::at(Vec3::new(0.0, 2.0, 0.0)));
    w.insert(door, Door { locked: true });
    w.set_parent(door, Some(room)).unwrap();
    let mut reg = Registry::new();
    reg.add::<Door>("Door");
    let dir = std::env::temp_dir().join(format!("hearth-world-{}", std::process::id()));
    let path = dir.join("level.json");
    reg.save_file(&w, &path).unwrap();

    let mut back = World::new();
    let (ids, notes) = reg.load_file(&mut back, &path).unwrap();
    assert!(notes.is_empty());
    assert_eq!(ids.len(), 2);
    let d = back.find("Door").unwrap();
    assert_eq!(back.get::<Door>(d), Some(&Door { locked: true }));
    assert_eq!(back.get::<Parent>(d).map(|p| p.0), back.find("Room"));
    let at = back.get::<GlobalTransform>(d).unwrap().0.transform_point3(Vec3::ZERO);
    assert!((at - Vec3::new(5.0, 2.0, 0.0)).length() < 1e-5);

    // A game without the Door component still loads the level, and says what it left out.
    let plain = Registry::new();
    let mut other = World::new();
    let (_, notes) = plain.load_file(&mut other, &path).unwrap();
    assert!(notes[0].contains("\"Door\" isn't a component this game has"));
    assert!(plain.load(&mut World::new(), &serde_json::json!({"format": 9})).unwrap_err().contains("isn't a Hearth level"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn older_levels_are_brought_up_to_date_and_newer_ones_refused() {
    // Version 0 of the game saved a lamp's brightness in "watts"; version 1 calls it "brightness"; version 2 adds a
    // colour.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Bulb {
        brightness: f32,
        color: [f32; 3],
    }
    let old_level = serde_json::json!({ "format": 1, "entities": [
        { "id": 0, "components": { "Name": "Hall lamp", "Bulb": { "watts": 60.0 } } },
        { "id": 1, "components": { "Name": "Porch lamp", "Bulb": { "watts": 40.0 } } }
    ] });
    let mut reg = Registry::new();
    reg.add::<Bulb>("Bulb");
    assert_eq!(reg.version("Bulb"), Some(0));
    assert!(reg.upgrade("Bulb", 1, |v| {
        let watts = v.get("watts").and_then(|w| w.as_f64()).ok_or("no watts")?;
        *v = serde_json::json!({ "brightness": watts / 10.0 });
        Ok(())
    }));
    assert!(reg.upgrade("Bulb", 2, |v| {
        v["color"] = serde_json::json!([1.0, 0.9, 0.7]);
        Ok(())
    }));
    assert!(!reg.upgrade("Bulb", 2, |_| Ok(())), "a step must go past the last one");
    assert!(!reg.upgrade("Nothing", 3, |_| Ok(())), "there's no component saved as Nothing");
    assert_eq!(reg.version("Bulb"), Some(2));

    let mut w = World::new();
    let (_, notes) = reg.load(&mut w, &old_level).unwrap();
    assert_eq!(notes, vec!["Bulb brought up from version 0 to 2".to_string()], "said once for the level");
    let hall = w.find("Hall lamp").unwrap();
    assert_eq!(w.get::<Bulb>(hall), Some(&Bulb { brightness: 6.0, color: [1.0, 0.9, 0.7] }));

    // Saved now: it says its versions, and reads back without steps.
    let saved = reg.save(&w);
    assert_eq!(saved["versions"]["Bulb"], 2);
    let mut again = World::new();
    let (_, notes) = reg.load(&mut again, &saved).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(again.get::<Bulb>(again.find("Porch lamp").unwrap()), Some(&Bulb { brightness: 4.0, color: [1.0, 0.9, 0.7] }));

    // Saved by a newer game: refused before anything is added, rather than read wrong.
    let mut newer = saved.clone();
    newer["versions"]["Bulb"] = serde_json::json!(3);
    let mut fresh = World::new();
    let err = reg.load(&mut fresh, &newer).unwrap_err();
    assert!(err.contains("newer version of the game"), "{err}");
    assert_eq!(fresh.entities().len(), 0);
    // A step that can't do it says why.
    let broken = serde_json::json!({ "format": 1, "entities": [{ "id": 0, "components": { "Bulb": { "volts": 1 } } }] });
    assert!(reg.load(&mut World::new(), &broken).unwrap_err().contains("couldn't be brought up to version 1: no watts"));
    // One entity onto another (prefab copies) is brought up too.
    let one = serde_json::json!({ "format": 1, "entities": [{ "id": 0, "components": { "Bulb": { "watts": 100.0 } } }] });
    let target = w.spawn();
    reg.load_onto(&mut w, &one, target).unwrap();
    assert_eq!(w.get::<Bulb>(target).map(|b| b.brightness), Some(10.0));
}

#[test]
fn components_talk_through_events_need_each_other_and_start_in_order() {
    #[derive(Debug, PartialEq)]
    struct Opened {
        by: &'static str,
    }
    #[derive(Default)]
    struct Collider;
    #[derive(Default)]
    struct Hinge;
    #[derive(Default)]
    struct DoorPart;

    let mut w = World::new();
    // Queued events: read this frame and the next, then gone; some for one entity only.
    let a = w.spawn();
    let b = w.spawn();
    w.send(Opened { by: "everyone" });
    w.send_to(a, Opened { by: "a" });
    assert_eq!(w.read::<Opened>().count(), 2);
    assert_eq!(w.read_for::<Opened>(a).map(|o| o.by).collect::<Vec<_>>(), vec!["everyone", "a"]);
    assert_eq!(w.read_for::<Opened>(b).map(|o| o.by).collect::<Vec<_>>(), vec!["everyone"]);
    assert_eq!(w.read::<Health>().count(), 0, "a type never sent reads as none");
    let mut s = Schedule::default();
    let seen = Rc::new(RefCell::new(0));
    let seen2 = seen.clone();
    s.add("reader", move |w: &mut World| *seen2.borrow_mut() += w.read::<Opened>().count());
    s.run(&mut w, 0.016);
    assert_eq!(*seen.borrow(), 2, "a system reads last frame's events");
    s.run(&mut w, 0.016);
    assert_eq!(*seen.borrow(), 2, "and they're gone the frame after");
    // A fixed-step schedule (run several times a frame) keeps them.
    w.send(Opened { by: "fixed" });
    let mut fixed = Schedule::fixed_step();
    fixed.run(&mut w, 0.01);
    fixed.run(&mut w, 0.01);
    fixed.run(&mut w, 0.01);
    assert_eq!(w.read::<Opened>().count(), 1);

    // Handlers hear at once, and can change the world.
    let heard = Rc::new(RefCell::new(Vec::new()));
    let h = heard.clone();
    w.listen::<Opened>(move |w, to, ev| {
        h.borrow_mut().push((to, ev.by));
        if let Some(e) = to {
            w.insert(e, Health(1.0));
        }
    });
    assert_eq!(w.notify(&Opened { by: "all" }), 1);
    assert_eq!(w.notify_to(b, &Opened { by: "b" }), 1);
    assert_eq!(*heard.borrow(), vec![(None, "all"), (Some(b), "b")]);
    assert_eq!(w.get::<Health>(b), Some(&Health(1.0)));
    assert_eq!(w.notify(&Door { locked: false }), 0, "nobody listens for doors");

    // Needs: a door part needs a hinge, a hinge needs a collider; they start needed-first, once.
    w.require::<DoorPart, Hinge>();
    w.require::<Hinge, Collider>();
    let order = Rc::new(RefCell::new(Vec::new()));
    for (name, o) in [("collider", order.clone()), ("hinge", order.clone()), ("door part", order.clone())] {
        let push = move |_: &mut World, _: Entity| o.borrow_mut().push(name);
        match name {
            "collider" => w.on_add::<Collider>(push),
            "hinge" => w.on_add::<Hinge>(push),
            _ => w.on_add::<DoorPart>(push),
        }
    }
    let door = w.spawn();
    w.insert(door, DoorPart);
    assert!(w.has::<Hinge>(door) && w.has::<Collider>(door));
    assert_eq!(*order.borrow(), vec!["collider", "hinge", "door part"]);
    w.insert(door, DoorPart);
    assert_eq!(order.borrow().len(), 3, "replacing one doesn't start it again");
    // Taken off: the hook runs with it still on; despawning runs them too.
    let gone = Rc::new(RefCell::new(Vec::new()));
    let g1 = gone.clone();
    w.on_remove::<Hinge>(move |w, e| g1.borrow_mut().push(("hinge", w.has::<Hinge>(e))));
    let g2 = gone.clone();
    w.on_remove::<Collider>(move |w, e| g2.borrow_mut().push(("collider", w.has::<Collider>(e))));
    w.remove::<Hinge>(door);
    assert_eq!(*gone.borrow(), vec![("hinge", true)]);
    assert!(w.remove::<Hinge>(door).is_none());
    assert_eq!(gone.borrow().len(), 1, "taking off what isn't there runs nothing");
    w.despawn(door);
    assert_eq!(*gone.borrow(), vec![("hinge", true), ("collider", true)]);
}

#[test]
fn blanks_and_fields_of_saved_types() {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Torch {
        lit: bool,
        fuel: f32,
        name: String,
    }
    impl Default for Torch {
        fn default() -> Torch {
            Torch { lit: true, fuel: 60.0, name: "torch".into() }
        }
    }
    let mut reg = Registry::new();
    reg.add::<Torch>("Torch");
    reg.add::<Door>("Door");
    assert_eq!(reg.blank("Torch"), Some(serde_json::json!({ "lit": true, "fuel": 60.0, "name": "torch" })));
    let mut f = reg.fields("Torch").unwrap();
    f.sort();
    assert_eq!(f, vec![("fuel".to_string(), "number"), ("lit".to_string(), "switch"), ("name".to_string(), "text")]);
    assert!(reg.blank("Door").is_none(), "a door must be told whether it's locked");
    assert!(reg.blank("Nothing").is_none());
}

#[test]
fn a_huge_world_keeps_what_is_near_exact_by_moving_its_origin() {
    // Iron Horizon: 50 miles out (80 km), a 32-bit position is only good to about 8 mm; moved back, it's exact.
    use glam::{DVec3, Vec3};
    use hearth_world::{Parent, Transform, World};
    let mut w = World::new();
    let far = 80_467.0_f64; // 50 miles
    let loco = w.spawn_named("Loco", Transform::at(Vec3::new(far as f32, 12.0, 3.0)));
    let wheel = w.spawn_named("Wheel", Transform::at(Vec3::new(1.0, 0.0, -1.0)));
    w.insert(wheel, Parent(loco));
    w.update_transforms();
    w.shift_origin(Vec3::new(80_000.0, 0.0, 0.0));
    assert_eq!(w.origin(), DVec3::new(80_000.0, 0.0, 0.0));
    let t = *w.get::<Transform>(loco).unwrap();
    assert!((t.translation - Vec3::new(far as f32 - 80_000.0, 12.0, 3.0)).length() < 0.01, "moved back: {:?}", t.translation);
    assert_eq!(w.get::<Transform>(wheel).unwrap().translation, Vec3::new(1.0, 0.0, -1.0), "children stay on their parents");
    // Its true place is the same as before, and small steps near it are exact again.
    assert!((w.global(t.translation) - DVec3::new(far, 12.0, 3.0)).length() < 0.01);
    let step = Vec3::new(0.0005, 0.0, 0.0);
    assert!(((t.translation + step).x - t.translation.x - step.x).abs() < 1e-4, "half a millimetre still counts here");
    let unmoved = far as f32;
    assert!(((unmoved + step.x) - unmoved - step.x).abs() > 1e-4, "where it was, it didn't");
    assert!(w.local(DVec3::new(far + 0.0005, 12.0, 3.0)).x > t.translation.x);
    w.shift_origin(Vec3::ZERO);
    assert_eq!(w.origin().x, 80_000.0, "no move: nothing changes");
}

#[test]
fn components_are_worked_on_every_core_at_once_and_each_gets_its_own() {
    use hearth_world::{Transform, World};
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Speed(f32);
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Pos(f32, u32);
    let mut w = World::new();
    let mut ids = Vec::new();
    for k in 0..5000u32 {
        let e = w.spawn_named("thing", Transform::default());
        w.insert(e, Pos(0.0, k));
        if k % 2 == 0 {
            w.insert(e, Speed(k as f32));
        }
        ids.push(e);
    }
    w.par_for_each_mut::<Pos>(|e, p| {
        p.0 += 1.0;
        assert_eq!(p.1, e.index, "each value with its own entity");
    });
    assert!(w.query::<Pos>().all(|(_, p)| p.0 == 1.0));
    w.par_join::<Pos, Speed>(|_, p, s| p.0 += s.0);
    for (k, e) in ids.iter().enumerate() {
        let p = w.get::<Pos>(*e).unwrap();
        let want = 1.0 + if k % 2 == 0 { k as f32 } else { 0.0 };
        assert_eq!(p.0, want, "entity {k}");
    }
}
