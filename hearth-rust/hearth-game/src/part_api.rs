//! Hearth Engine live part API (version 1). This file is written into every live part as `src/hearth.rs`; a part's
//! `src/lib.rs` starts with `#[macro_use] mod hearth; use hearth::*;` and the `part!` line names its three functions:
//!
//! ```ignore
//! #[macro_use]
//! mod hearth;
//! use hearth::*;
//!
//! fn start(w: &mut World) { w.log("door part started"); }
//! fn tick(w: &mut World) {
//!     if let Some(door) = w.find("Door") {
//!         let open = w.value("door.open") > 0.5;
//!         w.set(door, "Transform", &format!("{{\"translation\":[0,0,{}]}}", if open { 2.0 } else { 0.0 }));
//!     }
//! }
//! fn stop(_w: &mut World) {}
//! part!(start, tick, stop);
//! ```
//!
//! The engine loads the part while the editor or game runs and calls `tick` every frame while playing; saving the
//! part's code builds it again (in seconds: only the part) and swaps the new one in without stopping the game.
//! Components are read and written as JSON, the same JSON as in level files.

#![allow(dead_code)]

use std::ffi::c_void;

/// The engine's side, handed to the part each call (a C table: it never changes shape within version 1).
#[repr(C)]
pub struct Host {
    pub ctx: *mut c_void,
    /// A thing by its name: its number + 1, or 0 when there's none.
    pub find: extern "C" fn(*mut c_void, *const u8, usize) -> u64,
    /// A thing's component as JSON (valid until the next call), or a null pointer when it hasn't one.
    pub get: extern "C" fn(*mut c_void, u64, *const u8, usize, *mut usize) -> *const u8,
    /// Sets (adds or changes) a thing's component from JSON; false when the JSON doesn't fit it.
    pub set: extern "C" fn(*mut c_void, u64, *const u8, usize, *const u8, usize) -> bool,
    /// A new thing with this name: its number + 1.
    pub spawn: extern "C" fn(*mut c_void, *const u8, usize) -> u64,
    pub despawn: extern "C" fn(*mut c_void, u64),
    /// The game's named values (the ones game UI and scripts use).
    pub value: extern "C" fn(*mut c_void, *const u8, usize) -> f64,
    pub set_value: extern "C" fn(*mut c_void, *const u8, usize, f64),
    pub log: extern "C" fn(*mut c_void, *const u8, usize),
    /// Seconds since the last frame, and since the game started.
    pub dt: f32,
    pub time: f64,
}

/// A thing in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Thing(pub u64);

/// The world, as a part sees it.
pub struct World<'a> {
    host: &'a Host,
}

impl<'a> World<'a> {
    pub fn new(host: &'a Host) -> World<'a> {
        World { host }
    }

    pub fn dt(&self) -> f32 {
        self.host.dt
    }

    pub fn time(&self) -> f64 {
        self.host.time
    }

    pub fn find(&self, name: &str) -> Option<Thing> {
        let n = (self.host.find)(self.host.ctx, name.as_ptr(), name.len());
        (n > 0).then_some(Thing(n - 1))
    }

    /// A component as JSON ("Transform", "Lamp", "Name"...).
    pub fn get(&self, t: Thing, component: &str) -> Option<String> {
        let mut len = 0usize;
        let p = (self.host.get)(self.host.ctx, t.0, component.as_ptr(), component.len(), &mut len);
        if p.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(p, len) };
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    /// Sets a component from JSON; a JSON object changes only the fields it names. False when it doesn't fit.
    pub fn set(&mut self, t: Thing, component: &str, json: &str) -> bool {
        (self.host.set)(self.host.ctx, t.0, component.as_ptr(), component.len(), json.as_ptr(), json.len())
    }

    pub fn spawn(&mut self, name: &str) -> Thing {
        Thing((self.host.spawn)(self.host.ctx, name.as_ptr(), name.len()).saturating_sub(1))
    }

    pub fn despawn(&mut self, t: Thing) {
        (self.host.despawn)(self.host.ctx, t.0)
    }

    pub fn value(&self, name: &str) -> f64 {
        (self.host.value)(self.host.ctx, name.as_ptr(), name.len())
    }

    pub fn set_value(&mut self, name: &str, v: f64) {
        (self.host.set_value)(self.host.ctx, name.as_ptr(), name.len(), v)
    }

    /// A line in the editor's console (and Claude's view of it).
    pub fn log(&self, line: &str) {
        (self.host.log)(self.host.ctx, line.as_ptr(), line.len())
    }
}

/// A number in a JSON text by its key (the first `"key": number`), for parts that don't bring a JSON library.
pub fn json_number(json: &str, key: &str) -> Option<f64> {
    let at = json.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.' || c == 'e' || c == 'E' || c == '+')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Names the part's start, tick and stop functions (each `fn(&mut World)`), and says which API it was made for.
/// A panic in the part is caught here and said in the console: it never takes the editor or the game down.
macro_rules! part {
    ($start:path, $tick:path, $stop:path) => {
        #[no_mangle]
        pub extern "C" fn hearth_part_api() -> u32 {
            1
        }
        #[no_mangle]
        pub extern "C" fn hearth_part_start(h: *const $crate::hearth::Host) -> bool {
            $crate::hearth::call(h, $start)
        }
        #[no_mangle]
        pub extern "C" fn hearth_part_tick(h: *const $crate::hearth::Host) -> bool {
            $crate::hearth::call(h, $tick)
        }
        #[no_mangle]
        pub extern "C" fn hearth_part_stop(h: *const $crate::hearth::Host) -> bool {
            $crate::hearth::call(h, $stop)
        }
    };
}

/// Runs one of the part's functions with the world, catching a panic (false, and said in the console).
pub fn call(h: *const Host, f: fn(&mut World)) -> bool {
    let Some(host) = (unsafe { h.as_ref() }) else { return false };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut w = World::new(host);
        f(&mut w);
    }));
    match r {
        Ok(()) => true,
        Err(e) => {
            let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "it stopped".into());
            let line = format!("the part stopped: {why}");
            (host.log)(host.ctx, line.as_ptr(), line.len());
            false
        }
    }
}
