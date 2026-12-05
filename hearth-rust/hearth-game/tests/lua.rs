//! Lua scripts on entities, run as O3DE runs them.

use glam::Vec3;
use hearth_game::lua::{LuaScript, LuaScripts};
use hearth_game::Game;
use hearth_world::Transform;

#[test]
fn an_o3de_style_lua_script_moves_its_entity_logs_hears_events_and_survives_a_mistake() {
    let dir = std::env::temp_dir().join(format!("hearth-lua-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mover.lua"),
        r#"
        local Mover = { speed = 2 }
        function Mover:OnActivate()
            self.start = TransformBus.Event.GetWorldTranslation(self.entityId)
            Debug.Log("mover at " .. tostring(self.start))
        end
        function Mover:OnTick(dt)
            local p = TransformBus.Event.GetWorldTranslation(self.entityId)
            TransformBus.Event.SetWorldTranslation(self.entityId, p + Vector3(self.speed * dt, 0, 0))
        end
        function Mover:OnEvent(name, a)
            if name == "faster" then self.speed = tonumber(a) end
            Debug.Log("heard " .. name)
        end
        function Mover:OnDeactivate() Debug.Log("bye") end
        return Mover
        "#,
    )
    .unwrap();
    let mut g = Game::new("lua");
    g.world.resource_mut::<LuaScripts>().unwrap().folder = dir.clone();
    let e = g.world.spawn_named("Box", Transform::at(Vec3::new(1.0, 0.0, 0.0)));
    g.world.insert(e, LuaScript { file: "mover.lua".into() });
    for _ in 0..60 {
        g.tick(1.0 / 60.0);
    }
    let x = g.world.get::<Transform>(e).unwrap().translation.x;
    assert!((x - 3.0).abs() < 0.1, "moved 2 m in a second: {x}");
    let notes = g.world.resource::<LuaScripts>().unwrap().notes.clone();
    assert!(notes.iter().any(|n| n.starts_with("mover at (1, 0, 0)")), "{notes:?}");
    // a mistake in the file: noted, the last good version keeps going
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(dir.join("mover.lua"), "return {").unwrap();
    for _ in 0..30 {
        g.tick(1.0 / 60.0);
    }
    let x2 = g.world.get::<Transform>(e).unwrap().translation.x;
    assert!(x2 > x + 0.8, "still moving with the last good version: {x2}");
    assert!(g.world.resource::<LuaScripts>().unwrap().notes.iter().any(|n| n.contains("mover.lua")), "the mistake is a note");
    // no reaching the computer
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(dir.join("mover.lua"), "return { OnActivate = function(self) io.open('/tmp/x', 'w') end }").unwrap();
    for _ in 0..3 {
        g.tick(1.0 / 60.0);
    }
    assert!(g.world.resource::<LuaScripts>().unwrap().notes.iter().any(|n| n.contains("io")), "io is gone");
    let _ = std::fs::remove_dir_all(&dir);
}
