//! Achievements on the store the game was started from (Steam), and in-app purchases (InAppPurchases).
//!
//! **Steam achievements**: when the game runs from Steam (Steam sets `SteamAppId`), the first player's achievements
//! go to Steam too, through Steam's own library (`libsteam_api.so`, opened while the game runs; the game never
//! ships, signs in to or reads a Steam account: the Steam client the player is signed in to does). Each unlock and
//! progress step is sent as it happens and stored. Without Steam (or its library), achievements stay the game's own,
//! as before, and the game says why once (console `store`).
//!
//! **In-app purchases**: O3DE's gem's calls: the products (`products`), buying one (`buy`), what's been bought
//! (`restore`), and using up a consumable (`consume`), against a store backend. The built-in backend is the test
//! store (purchases kept in the player's folder, atomic and never saved over a broken file) for making and trying a
//! game's shop; a real store's backend plugs in behind the same trait (O3DE's gem has only phone stores; a Steam
//! shop needs the game maker's own server, so it's theirs to add).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hearth_world::World;
use serde::{Deserialize, Serialize};

/// A store achievements can be sent to.
pub trait AchievementStore {
    fn name(&self) -> &str;
    /// Unlocked.
    fn unlock(&mut self, id: &str) -> Result<(), String>;
    /// Part way (the store shows "3 / 5").
    fn progress(&mut self, id: &str, now: u32, goal: u32) -> Result<(), String>;
    /// Every frame (the store's own messages).
    fn tick(&mut self) {}
}

/// Steam, through its library opened at run time.
pub struct Steam {
    lib: libloading::Library,
    stats: *mut std::ffi::c_void,
}

// The library's pointers are used from the game's thread only.
unsafe impl Send for Steam {}

type FnInitFlat = unsafe extern "C" fn(*mut [std::ffi::c_char; 1024]) -> i32;
type FnInit = unsafe extern "C" fn() -> bool;
type FnPtr = unsafe extern "C" fn() -> *mut std::ffi::c_void;
type FnSet = unsafe extern "C" fn(*mut std::ffi::c_void, *const std::ffi::c_char) -> bool;
type FnProgress = unsafe extern "C" fn(*mut std::ffi::c_void, *const std::ffi::c_char, u32, u32) -> bool;
type FnStore = unsafe extern "C" fn(*mut std::ffi::c_void) -> bool;
type FnVoid = unsafe extern "C" fn();

/// Where Steam's library may be: beside the game, then the Steam runtime's.
pub fn steam_library_places(game_dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![game_dir.join("libsteam_api.so"), game_dir.join("lib/libsteam_api.so")];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        v.push(home.join(".steam/sdk64/libsteam_api.so"));
        v.push(home.join(".local/share/Steam/linux64/libsteam_api.so"));
    }
    v
}

impl Steam {
    /// Steam, when the game was started from it (None and why not, otherwise).
    pub fn open(game_dir: &Path) -> Result<Steam, String> {
        if std::env::var_os("SteamAppId").is_none() && !game_dir.join("steam_appid.txt").exists() {
            return Err("not started from Steam".into());
        }
        let place = steam_library_places(game_dir).into_iter().find(|p| p.exists()).ok_or("Steam's library (libsteam_api.so) isn't beside the game")?;
        // Opening Steam's own library: it's Valve's, from the game's folder or Steam's.
        let lib = unsafe { libloading::Library::new(&place) }.map_err(|e| format!("Steam's library couldn't be opened ({e})"))?;
        unsafe {
            let started = if let Ok(init) = lib.get::<FnInitFlat>(b"SteamAPI_InitFlat\0") {
                let mut why = [0 as std::ffi::c_char; 1024];
                init(&mut why) == 0
            } else if let Ok(init) = lib.get::<FnInit>(b"SteamAPI_Init\0") {
                init()
            } else {
                false
            };
            if !started {
                return Err("Steam isn't running, or doesn't know this game".into());
            }
            let mut stats = std::ptr::null_mut();
            for v in [&b"SteamAPI_SteamUserStats_v013\0"[..], b"SteamAPI_SteamUserStats_v012\0", b"SteamAPI_SteamUserStats_v011\0"] {
                if let Ok(f) = lib.get::<FnPtr>(v) {
                    stats = f();
                    if !stats.is_null() {
                        break;
                    }
                }
            }
            if stats.is_null() {
                return Err("this Steam library has no achievements".into());
            }
            Ok(Steam { lib, stats })
        }
    }

    fn call_store(&self) -> Result<(), String> {
        unsafe {
            let f = self.lib.get::<FnStore>(b"SteamAPI_ISteamUserStats_StoreStats\0").map_err(|e| e.to_string())?;
            if f(self.stats) { Ok(()) } else { Err("Steam didn't keep it".into()) }
        }
    }
}

impl AchievementStore for Steam {
    fn name(&self) -> &str {
        "Steam"
    }

    fn unlock(&mut self, id: &str) -> Result<(), String> {
        let c = std::ffi::CString::new(id).map_err(|_| "a bad achievement id".to_string())?;
        unsafe {
            let f = self.lib.get::<FnSet>(b"SteamAPI_ISteamUserStats_SetAchievement\0").map_err(|e| e.to_string())?;
            if !f(self.stats, c.as_ptr()) {
                return Err(format!("Steam doesn't know the achievement {id} (add it in the game's Steamworks page)"));
            }
        }
        self.call_store()
    }

    fn progress(&mut self, id: &str, now: u32, goal: u32) -> Result<(), String> {
        let c = std::ffi::CString::new(id).map_err(|_| "a bad achievement id".to_string())?;
        unsafe {
            let f = self.lib.get::<FnProgress>(b"SteamAPI_ISteamUserStats_IndicateAchievementProgress\0").map_err(|e| e.to_string())?;
            f(self.stats, c.as_ptr(), now, goal);
        }
        Ok(())
    }

    fn tick(&mut self) {
        unsafe {
            if let Ok(f) = self.lib.get::<FnVoid>(b"SteamAPI_RunCallbacks\0") {
                f();
            }
        }
    }
}

impl Drop for Steam {
    fn drop(&mut self) {
        unsafe {
            if let Ok(f) = self.lib.get::<FnVoid>(b"SteamAPI_Shutdown\0") {
                f();
            }
        }
    }
}

/// The store achievements go to (a world resource), and why there's none.
pub struct StoreLink {
    pub store: Option<Box<dyn AchievementStore + Send>>,
    pub why_not: String,
    /// What it said back (the last few), for the console.
    pub said: Vec<String>,
}

impl StoreLink {
    /// Steam if the game runs from it, else none (and why).
    pub fn find(game_dir: &Path) -> StoreLink {
        match Steam::open(game_dir) {
            Ok(s) => StoreLink { store: Some(Box::new(s)), why_not: String::new(), said: Vec::new() },
            Err(why) => StoreLink { store: None, why_not: why, said: Vec::new() },
        }
    }
}

/// The system: the first player's new unlocks and progress go to the store.
pub fn system(w: &mut World) {
    let Some(mut link) = w.remove_resource::<StoreLink>() else { return };
    let changes = w.resource_mut::<crate::achievements::Achievements>().map(|a| a.take_changes()).unwrap_or_default();
    if let Some(store) = link.store.as_mut() {
        store.tick();
        for (id, now, goal) in changes {
            let r = if now >= goal { store.unlock(&id) } else { store.progress(&id, now, goal) };
            if let Err(e) = r {
                link.said.push(e);
            }
        }
        let n = link.said.len();
        if n > 20 {
            link.said.drain(..n - 20);
        }
    }
    w.insert_resource(link);
}

/// The console's `store`: where achievements go.
pub fn console_command(w: &mut World, _: &[&str]) -> String {
    match w.resource::<StoreLink>() {
        Some(l) => match &l.store {
            Some(s) => format!("achievements also go to {}{}", s.name(), if l.said.is_empty() { String::new() } else { format!(" (it said: {})", l.said.join("; ")) }),
            None => format!("achievements stay the game's own: {}", l.why_not),
        },
        None => "no store link".into(),
    }
}

// ------------------------------------------------------------------ in-app purchases

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductKind {
    /// Bought once, kept (a level pack).
    Owned,
    /// Used up (coins); bought again.
    Consumable,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Product {
    pub id: String,
    pub name: String,
    /// As the store shows it ("$1.99").
    pub price: String,
    pub kind: ProductKind,
}

/// A purchase the store has made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Purchase {
    pub product: String,
    /// The store's receipt (an id to check with it).
    pub receipt: String,
    pub when: u64,
    pub consumed: bool,
}

/// A store to buy from (O3DE's InAppPurchasesInterface).
pub trait PurchaseStore {
    fn name(&self) -> &str;
    fn products(&mut self) -> Result<Vec<Product>, String>;
    fn buy(&mut self, product: &str) -> Result<Purchase, String>;
    /// What's been bought before (restoring on a new machine).
    fn restore(&mut self) -> Result<Vec<Purchase>, String>;
    fn consume(&mut self, receipt: &str) -> Result<(), String>;
}

/// The test store: the game's own product list, purchases kept in the player's folder (`purchases.json`).
pub struct TestStore {
    pub list: Vec<Product>,
    file: PathBuf,
    bought: Vec<Purchase>,
    /// The file couldn't be read: nothing is saved over it.
    pub problem: Option<String>,
}

impl TestStore {
    pub fn new(list: Vec<Product>, folder: &Path) -> TestStore {
        let file = folder.join("purchases.json");
        let (bought, problem) = match std::fs::read_to_string(&file) {
            Ok(t) => match serde_json::from_str::<Vec<Purchase>>(&t) {
                Ok(b) => (b, None),
                Err(e) => (Vec::new(), Some(format!("{} couldn't be read ({e}); it's left as it is", file.display()))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
            Err(e) => (Vec::new(), Some(format!("{} couldn't be read ({e})", file.display()))),
        };
        TestStore { list, file, bought, problem }
    }

    fn save(&self) -> Result<(), String> {
        if let Some(p) = &self.problem {
            return Err(p.clone());
        }
        let text = serde_json::to_string_pretty(&self.bought).map_err(|e| e.to_string())?;
        hearth_save::write_atomic(&self.file, text.as_bytes())
    }
}

impl PurchaseStore for TestStore {
    fn name(&self) -> &str {
        "test store"
    }

    fn products(&mut self) -> Result<Vec<Product>, String> {
        Ok(self.list.clone())
    }

    fn buy(&mut self, product: &str) -> Result<Purchase, String> {
        let p = self.list.iter().find(|p| p.id == product).ok_or_else(|| format!("the shop has no {product}"))?;
        if p.kind == ProductKind::Owned && self.bought.iter().any(|b| b.product == product) {
            return Err(format!("{} is bought already", p.name));
        }
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let purchase = Purchase { product: product.into(), receipt: format!("test-{}-{}", product, self.bought.len() + 1), when, consumed: false };
        self.bought.push(purchase.clone());
        self.save()?;
        Ok(purchase)
    }

    fn restore(&mut self) -> Result<Vec<Purchase>, String> {
        Ok(self.bought.iter().filter(|b| !b.consumed).cloned().collect())
    }

    fn consume(&mut self, receipt: &str) -> Result<(), String> {
        let b = self.bought.iter_mut().find(|b| b.receipt == receipt && !b.consumed).ok_or("that purchase is used up already, or wasn't made")?;
        b.consumed = true;
        self.save()
    }
}

/// The shop (a world resource): its store, what it sells, and what the player owns now.
pub struct Purchases {
    pub store: Box<dyn PurchaseStore + Send>,
    pub products: Vec<Product>,
    /// Owned products and unused consumables, by product id (how many).
    pub owned: BTreeMap<String, u32>,
    pub last_error: Option<String>,
}

impl Purchases {
    pub fn new(mut store: Box<dyn PurchaseStore + Send>) -> Purchases {
        let products = store.products().unwrap_or_default();
        let mut p = Purchases { store, products, owned: BTreeMap::new(), last_error: None };
        p.restore();
        p
    }

    pub fn restore(&mut self) {
        match self.store.restore() {
            Ok(list) => {
                self.owned.clear();
                for b in list {
                    *self.owned.entry(b.product).or_insert(0) += 1;
                }
            }
            Err(e) => self.last_error = Some(e),
        }
    }

    pub fn owns(&self, product: &str) -> bool {
        self.owned.get(product).copied().unwrap_or(0) > 0
    }

    pub fn buy(&mut self, product: &str) -> Result<Purchase, String> {
        let r = self.store.buy(product);
        match &r {
            Ok(_) => self.restore(),
            Err(e) => self.last_error = Some(e.clone()),
        }
        r
    }

    /// Uses one of a consumable up (true if there was one).
    pub fn use_one(&mut self, product: &str) -> bool {
        let Ok(list) = self.store.restore() else { return false };
        let Some(b) = list.into_iter().find(|b| b.product == product) else { return false };
        let ok = self.store.consume(&b.receipt).map_err(|e| self.last_error = Some(e)).is_ok();
        self.restore();
        ok
    }
}
