//! The project's own tests (O3DE's AzTestRunner and the editor's test tools, for game makers): every `*.test.hs`
//! script's `test_…` functions run with `expect(yes, "what should be true")`, and every level file is checked to
//! load without problems. The editor's Tests window runs them; `run_all` is the same from code.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use hearth_script::{Engine, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct TestResult {
    /// "door.test.hs: test_opens" or "Levels/level0.json".
    pub name: String,
    pub passed: bool,
    /// Why it failed (empty when it passed).
    pub message: String,
    pub ms: f32,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, keep: &dyn Fn(&Path) -> bool) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let mut list: Vec<PathBuf> = list.flatten().map(|e| e.path()).collect();
    list.sort();
    for p in list {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if p.is_dir() {
            // Built files and tools' own folders hold no tests.
            if !matches!(name.as_str(), "Cache" | "target" | ".git" | "node_modules") && !name.starts_with('.') {
                walk(&p, out, keep);
            }
        } else if keep(&p) {
            out.push(p);
        }
    }
}

fn rel(folder: &Path, p: &Path) -> String {
    p.strip_prefix(folder).unwrap_or(p).to_string_lossy().into_owned()
}

/// Runs one test script's `test_…` functions.
pub fn run_script(folder: &Path, path: &Path) -> Vec<TestResult> {
    let name = rel(folder, path);
    let started = Instant::now();
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => return vec![TestResult { name, passed: false, message: format!("can't read it: {e}"), ms: 0.0 }],
    };
    let failures: Rc<RefCell<Vec<String>>> = Rc::default();
    let mut engine = Engine::new(&name).with_seed(1);
    let f = failures.clone();
    engine.register("expect", move |a| {
        if !a.first().is_some_and(Value::truthy) {
            let what = a.get(1).map(|v| v.to_string()).unwrap_or_else(|| "something expected wasn't so".into());
            f.borrow_mut().push(what);
        }
        Ok(Value::Nil)
    });
    if let Err(e) = engine.load(&src) {
        return vec![TestResult { name, passed: false, message: e.to_string(), ms: started.elapsed().as_secs_f32() * 1000.0 }];
    }
    let tests: Vec<String> = engine.names().into_iter().filter(|n| n.starts_with("test_") && matches!(engine.get(n), Some(Value::Func(..)))).collect();
    if tests.is_empty() {
        return vec![TestResult { name, passed: false, message: "it has no test_… functions".into(), ms: 0.0 }];
    }
    tests
        .into_iter()
        .map(|t| {
            let at = Instant::now();
            failures.borrow_mut().clear();
            let ran = engine.call(&t, &[]);
            let mut why: Vec<String> = failures.borrow().clone();
            if let Err(e) = ran {
                why.push(e.to_string());
            }
            TestResult { name: format!("{name}: {t}"), passed: why.is_empty(), message: why.join("; "), ms: at.elapsed().as_secs_f32() * 1000.0 }
        })
        .collect()
}

/// Checks a level file loads with every component known and nothing broken.
pub fn check_level(folder: &Path, path: &Path) -> TestResult {
    let at = Instant::now();
    let mut w = hearth_world::World::new();
    let (passed, message) = match crate::levels::registry().load_file(&mut w, path) {
        Ok((_, notes)) if notes.is_empty() => (true, String::new()),
        Ok((_, notes)) => (false, notes.join("; ")),
        Err(e) => (false, e),
    };
    TestResult { name: rel(folder, path), passed, message, ms: at.elapsed().as_secs_f32() * 1000.0 }
}

/// Every test in the project: its test scripts, then its levels.
pub fn run_all(folder: &Path) -> Vec<TestResult> {
    let mut scripts = Vec::new();
    walk(folder, &mut scripts, &|p| p.to_string_lossy().ends_with(".test.hs"));
    let mut levels = Vec::new();
    walk(folder, &mut levels, &|p| {
        p.extension().is_some_and(|e| e == "json") && std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).is_some_and(|v| v["format"] == 1 && v["entities"].is_array())
    });
    let mut out: Vec<TestResult> = scripts.iter().flat_map(|p| run_script(folder, p)).collect();
    out.extend(levels.iter().map(|p| check_level(folder, p)));
    out
}

/// What the last runs saw, for running only the tests a change touches (TestImpactFramework): each file's time
/// when its tests last ran, and those tests' results.
#[derive(Clone, Debug, Default)]
pub struct Impact {
    seen: std::collections::HashMap<PathBuf, (Option<std::time::SystemTime>, Vec<TestResult>)>,
}

fn changed_at(p: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// The files a test script depends on: itself, the script it's named after (`door.test.hs` tests `door.hs`), and
/// any project file its text names ("levels/level0.json").
pub fn depends_on(folder: &Path, script: &Path) -> Vec<PathBuf> {
    let mut out = vec![script.to_path_buf()];
    let name = script.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(stem) = name.strip_suffix(".test.hs") {
        let under_test = script.with_file_name(format!("{stem}.hs"));
        if under_test.is_file() {
            out.push(under_test);
        }
    }
    if let Ok(src) = std::fs::read_to_string(script) {
        for quoted in src.split('"').skip(1).step_by(2) {
            let p = folder.join(quoted);
            if quoted.contains('.') && p.is_file() && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Runs only what a change touched since the last run: test scripts whose files (`depends_on`) changed, levels
/// that changed, and anything that failed last time. The rest keep their last results. Gives every result and how
/// many were run again.
pub fn run_changed(folder: &Path, impact: &mut Impact) -> (Vec<TestResult>, usize) {
    let mut scripts = Vec::new();
    walk(folder, &mut scripts, &|p| p.to_string_lossy().ends_with(".test.hs"));
    let mut levels = Vec::new();
    walk(folder, &mut levels, &|p| {
        p.extension().is_some_and(|e| e == "json") && std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).is_some_and(|v| v["format"] == 1 && v["entities"].is_array())
    });
    let mut out = Vec::new();
    let mut ran = 0;
    let mut keep = std::collections::HashMap::new();
    let latest = |files: &[PathBuf]| files.iter().filter_map(|f| changed_at(f)).max();
    for s in &scripts {
        let when = latest(&depends_on(folder, s));
        let results = match impact.seen.get(s) {
            Some((t, r)) if *t == when && r.iter().all(|x| x.passed) => r.clone(),
            _ => {
                ran += 1;
                run_script(folder, s)
            }
        };
        out.extend(results.iter().cloned());
        keep.insert(s.clone(), (when, results));
    }
    for l in &levels {
        let when = changed_at(l);
        let results = match impact.seen.get(l) {
            Some((t, r)) if *t == when && r.iter().all(|x| x.passed) => r.clone(),
            _ => {
                ran += 1;
                vec![check_level(folder, l)]
            }
        };
        out.extend(results.iter().cloned());
        keep.insert(l.clone(), (when, results));
    }
    impact.seen = keep;
    (out, ran)
}
