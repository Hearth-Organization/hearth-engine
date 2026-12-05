//! Steam achievements and in-app purchases (store_link.rs).

use hearth_game::achievements::Achievements;
use hearth_game::store_link::{AchievementStore, Product, ProductKind, PurchaseStore, Purchases, StoreLink, TestStore};
use hearth_world::World;

struct Pretend(std::sync::Arc<std::sync::Mutex<Vec<String>>>);
impl AchievementStore for Pretend {
    fn name(&self) -> &str {
        "pretend Steam"
    }
    fn unlock(&mut self, id: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(format!("unlock {id}"));
        Ok(())
    }
    fn progress(&mut self, id: &str, now: u32, goal: u32) -> Result<(), String> {
        self.0.lock().unwrap().push(format!("{id} {now}/{goal}"));
        Ok(())
    }
}

#[test]
fn the_first_players_achievements_go_to_the_store_the_game_runs_from() {
    let dir = std::env::temp_dir().join(format!("hearth-store-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Not started from Steam: the game's own achievements only, and it says why.
    std::env::remove_var("SteamAppId");
    let none = StoreLink::find(&dir);
    assert!(none.store.is_none() && none.why_not.contains("Steam"), "{}", none.why_not);
    let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut w = World::new();
    let mut a = Achievements::default();
    a.define("keys", "Key ring", "find 3 keys", 3);
    a.define("out", "Out", "leave", 1);
    a.join("Chris", 0, &dir.join("chris"));
    a.join("Dad", 1, &dir.join("dad"));
    w.insert_resource(a);
    w.insert_resource(StoreLink { store: Some(Box::new(Pretend(sent.clone()))), why_not: String::new(), said: Vec::new() });
    if let Some(a) = w.resource_mut::<Achievements>() {
        a.add("Chris", "keys", 1);
        a.add("Dad", "keys", 3); // a second player's: the game's own only (Steam is one account)
        a.unlock("Chris", "out");
    }
    hearth_game::store_link::system(&mut w);
    assert_eq!(*sent.lock().unwrap(), vec!["keys 1/3".to_string(), "unlock out".to_string()]);
    hearth_game::store_link::system(&mut w);
    assert_eq!(sent.lock().unwrap().len(), 2, "each change sent once");
    assert!(hearth_game::store_link::console_command(&mut w, &[]).contains("pretend Steam"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_shop_sells_keeps_and_uses_up_purchases_and_never_overwrites_a_broken_file() {
    let dir = std::env::temp_dir().join(format!("hearth-shop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let list = vec![
        Product { id: "level-pack".into(), name: "The Pools".into(), price: "$2.99".into(), kind: ProductKind::Owned },
        Product { id: "coins".into(), name: "100 coins".into(), price: "$0.99".into(), kind: ProductKind::Consumable },
    ];
    let mut shop = Purchases::new(Box::new(TestStore::new(list.clone(), &dir)));
    assert_eq!(shop.products.len(), 2);
    assert!(!shop.owns("level-pack"));
    shop.buy("level-pack").unwrap();
    assert!(shop.owns("level-pack"));
    assert!(shop.buy("level-pack").is_err(), "owned things are bought once");
    shop.buy("coins").unwrap();
    shop.buy("coins").unwrap();
    assert_eq!(shop.owned.get("coins"), Some(&2));
    assert!(shop.use_one("coins"));
    assert_eq!(shop.owned.get("coins"), Some(&1));
    assert!(shop.buy("nothing").is_err());
    // Restored on the next run from the player's folder.
    let again = Purchases::new(Box::new(TestStore::new(list.clone(), &dir)));
    assert!(again.owns("level-pack") && again.owned.get("coins") == Some(&1));
    // A broken file is left as it is: nothing bought is saved over it.
    std::fs::write(dir.join("purchases.json"), "{ broken").unwrap();
    let mut broken = TestStore::new(list, &dir);
    assert!(broken.problem.is_some());
    assert!(broken.buy("coins").is_err());
    assert_eq!(std::fs::read_to_string(dir.join("purchases.json")).unwrap(), "{ broken");
    assert_eq!(broken.name(), "test store");
    let _ = std::fs::remove_dir_all(&dir);
}
