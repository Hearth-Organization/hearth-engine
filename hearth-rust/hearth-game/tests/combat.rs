//! Fighting on entities: a Hearth Script starts the hero's combo and hears the hits, a Lua script on the dummy
//! hears them too and asks for a tag, and the dummy going down reaches the scripts.

use glam::Vec3;
use hearth_ability::{examples, Order, Tag};
use hearth_game::combat::{Combat, CombatOrders, Combatant};
use hearth_game::lua::{LuaScript, LuaScripts};
use hearth_game::scripting::{Script, Scripts};
use hearth_game::Game;
use hearth_script::Value;
use hearth_world::Transform;

const REFEREE: &str = r#"
let hits = 0
let last_part = ""
let fallen = ""
let stamina = 0
when start() {
    press("Hero", "light")
}
when hit(attacker, target, ability, part) {
    hits += 1
    last_part = part
    stamina = attribute("Hero", "stamina")
    if hits == 1 {
        apply_effect(target, "Burn")
    }
}
when died(who, by) {
    fallen = who
}
"#;

const DUMMY: &str = r#"
local Dummy = { heard = 0 }
function Dummy:OnEvent(name, attacker, target)
    if name == "hit" and tonumber(target) == self.entityId then
        self.heard = self.heard + 1
        Ability.AddTag(self.entityId, "State.Marked")
        Debug.Log("dummy hit, health " .. tostring(Ability.Attribute(self.entityId, "health")))
    end
end
return Dummy
"#;

fn run(g: &mut Game, seconds: f32) {
    for _ in 0..(seconds * 60.0) as usize {
        g.tick(1.0 / 60.0);
    }
}

#[test]
fn scripts_start_combos_hear_hits_and_add_effects() {
    let dir = std::env::temp_dir().join(format!("hearth-combat-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("referee.hs"), REFEREE).unwrap();
    std::fs::write(dir.join("dummy.lua"), DUMMY).unwrap();
    let mut g = Game::new("combat");
    g.world.resource_mut::<Combat>().unwrap().use_book(examples::book());
    g.world.resource_mut::<Scripts>().unwrap().folder = dir.clone();
    g.world.resource_mut::<LuaScripts>().unwrap().folder = dir.clone();
    let hero = g.world.spawn_named("Hero", Transform::at(Vec3::ZERO));
    g.world.insert(hero, Combatant { abilities: vec!["Light slash".into(), "Heavy slash".into()], combo: "Sword".into(), weapon: examples::sword(), ..Combatant::default() });
    let dummy = g.world.spawn_named("Dummy", Transform::at(Vec3::new(0.0, 1.0, 0.0)));
    g.world.insert(dummy, Combatant { team: 2, ..Combatant::default() });
    g.world.insert(dummy, LuaScript { file: "dummy.lua".into() });
    let referee = g.world.spawn_named("Referee", Transform::default());
    g.world.insert(referee, Script { file: "referee.hs".into() });
    run(&mut g, 1.5);
    let scripts = g.world.resource::<Scripts>().unwrap();
    assert!(matches!(scripts.value(referee, "hits"), Some(Value::Num(n)) if n == 1.0), "notes: {:?}", scripts.notes);
    assert!(matches!(scripts.value(referee, "last_part"), Some(Value::Text(t)) if &*t == "body"));
    assert!(matches!(scripts.value(referee, "stamina"), Some(Value::Num(n)) if n == 92.0), "the slash cost 8 stamina");
    let c = g.world.resource::<Combat>().unwrap();
    let d = &c.fighter(dummy).expect("the dummy is a fighter").system;
    assert!(d.tags.has(&Tag::new("State.Burning")), "the script set it alight: {:?}", c.notes);
    assert!(d.tags.has(&Tag::new("State.Marked")), "the Lua script's tag");
    assert!(d.attributes.get("health") < 88.0, "the slash and the burn: {}", d.attributes.get("health"));
    let lua_notes = g.world.resource::<LuaScripts>().unwrap().notes.clone();
    assert!(lua_notes.iter().any(|n| n.starts_with("dummy hit, health 88")), "{lua_notes:?}");
    // Down: the scripts hear who fell.
    g.world.insert_resource(CombatOrders(vec![("Dummy".into(), Order::SetBase("health".into(), 0.0))]));
    g.tick(1.0 / 60.0);
    assert!(g.world.resource::<Combat>().unwrap().fighter(dummy).is_some_and(|f| f.system.is_down()));
    g.tick(1.0 / 60.0);
    assert!(matches!(g.world.resource::<Scripts>().unwrap().value(referee, "fallen"), Some(Value::Text(t)) if &*t == "Dummy"));
    // Someone who isn't a fighter: a note, not a crash.
    g.world.insert_resource(CombatOrders(vec![("Referee".into(), Order::Start("Light slash".into()))]));
    g.tick(1.0 / 60.0);
    assert!(g.world.resource::<Combat>().unwrap().notes.iter().any(|n| n == "Referee isn't a fighter (give it a Combatant)"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_broken_abilities_file_keeps_the_last_good_one() {
    let dir = std::env::temp_dir().join(format!("hearth-combat-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("abilities.json");
    examples::book().save(&file).unwrap();
    let mut g = Game::new("combat file");
    g.world.resource_mut::<Combat>().unwrap().file = file.clone();
    let hero = g.world.spawn_named("Hero", Transform::default());
    g.world.insert(hero, Combatant { abilities: vec!["Dodge".into()], ..Combatant::default() });
    run(&mut g, 0.1);
    assert!(g.world.resource::<Combat>().unwrap().fighter(hero).is_some_and(|f| f.system.attributes.get("stamina") == 100.0));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(&file, "{ not json").unwrap();
    std::fs::remove_file(hearth_save::backup_path(&file)).ok();
    run(&mut g, 0.1);
    let c = g.world.resource::<Combat>().unwrap();
    assert!(c.notes.iter().any(|n| n.contains("the last abilities that worked are kept")), "{:?}", c.notes);
    assert!(c.arena.book.ability("Dodge").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}
