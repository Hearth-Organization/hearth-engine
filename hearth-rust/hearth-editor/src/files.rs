//! The asset browser and summary (HearthAssetBrowser, HearthAssetsSummary): the files in the level's folder,
//! by kind, with a search box. Click a level to open it, a model or prefab to add it.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Kind {
    Level,
    Prefab,
    /// `.material.json` (the material editor's).
    Material,
    Model,
    Picture,
    Sound,
    Script,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Kind> {
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        // Settings files beside the game's files aren't levels (a model's import settings, sound banks, canvases,
        // the project's own settings).
        let not_levels = [".import.json", ".bank.json", ".uicanvas.json", "project.json", "physics.json", "uses.json", "assets.json", "settings.json"];
        Some(if name.ends_with(".prefab.json") {
            Kind::Prefab
        } else if name.ends_with(".material.json") {
            Kind::Material
        } else if not_levels.iter().any(|n| name.ends_with(n)) {
            return None;
        } else {
            match ext.as_str() {
                "json" | "level" => Kind::Level,
                "glb" | "gltf" | "fbx" | "obj" => Kind::Model,
                "png" | "jpg" | "jpeg" | "ktx2" | "dds" => Kind::Picture,
                "ogg" | "wav" | "mp3" | "flac" => Kind::Sound,
                "hs" | "hscript" | "lua" | "detail" => Kind::Script,
                _ => return None,
            }
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Level => "Levels",
            Kind::Prefab => "Prefabs",
            Kind::Material => "Materials",
            Kind::Model => "Models",
            Kind::Picture => "Pictures",
            Kind::Sound => "Sounds",
            Kind::Script => "Scripts",
        }
    }

    pub const ALL: [Kind; 7] = [Kind::Level, Kind::Prefab, Kind::Material, Kind::Model, Kind::Picture, Kind::Sound, Kind::Script];
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// From the folder, with forward slashes.
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub bytes: u64,
}

/// Everything the game can use under `folder`, a few folders deep, skipping hidden folders and build output.
pub fn scan(folder: &Path) -> Vec<File> {
    let mut out = Vec::new();
    walk(folder, folder, 0, &mut out);
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<File>) {
    if depth > 4 || out.len() > 5000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "target" || name == "node_modules" || name == "build" || (depth == 0 && (name == "Cache" || name == "user")) {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            walk(root, &path, depth + 1, out);
        } else if let Some(kind) = Kind::of(&path) {
            let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            out.push(File { name: rel, path, kind, bytes: meta.len() });
        }
    }
}

/// The summary line: how many of each kind and how big they are.
pub fn summary(files: &[File]) -> String {
    let mut parts = Vec::new();
    for k in Kind::ALL {
        let n = files.iter().filter(|f| f.kind == k).count();
        if n > 0 {
            parts.push(format!("{n} {}", k.label().to_lowercase()));
        }
    }
    let total: u64 = files.iter().map(|f| f.bytes).sum();
    if parts.is_empty() {
        "Nothing here yet.".into()
    } else {
        format!("{} · {}", parts.join(", "), size(total))
    }
}

pub fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{:.0} KB", b as f64 / 1024.0),
        b => format!("{b} bytes"),
    }
}

/// The files whose name has every word typed.
pub fn filter<'a>(files: &'a [File], text: &str) -> Vec<&'a File> {
    let words: Vec<String> = text.split_whitespace().map(|w| w.to_lowercase()).collect();
    files.iter().filter(|f| words.iter().all(|w| f.name.to_lowercase().contains(w))).collect()
}

/// Renames or moves a file inside the folder (`to` is its new name from the folder, with forward slashes; folders
/// are made as needed), with its import settings beside it, and changes every level and prefab that names it to the
/// new name (written safely; a file that can't be read is left alone). Returns the new path and how many level
/// and prefab files were changed. Nothing is moved over another file.
pub fn rename(folder: &Path, file: &File, to: &str) -> Result<(PathBuf, usize), String> {
    let to = to.trim().replace('\\', "/");
    let to = to.trim_start_matches("./");
    if to.is_empty() || to.ends_with('/') {
        return Err("give it a name".into());
    }
    if Path::new(to).is_absolute() || to.split('/').any(|p| p == ".." || p.is_empty()) {
        return Err("it has to stay in the project's folder".into());
    }
    if to == file.name {
        return Err("that's its name already".into());
    }
    let dest = folder.join(to);
    if dest.exists() {
        return Err(format!("there's already a file called {to}: nothing was moved"));
    }
    if Kind::of(&dest) != Some(file.kind) {
        return Err(format!("{to} wouldn't be a {} any more: keep its ending", file.kind.label().trim_end_matches('s').to_lowercase()));
    }
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("can't make the folder: {e}"))?;
    }
    std::fs::rename(&file.path, &dest).map_err(|e| format!("can't move {}: {e}", file.name))?;
    let side = |p: &Path| {
        let mut s = p.as_os_str().to_owned();
        s.push(".import.json");
        PathBuf::from(s)
    };
    if side(&file.path).is_file() && !side(&dest).exists() {
        let _ = std::fs::rename(side(&file.path), side(&dest));
    }
    // Levels and prefabs that name it, by its name from the folder or its full path.
    let old_full = file.path.to_string_lossy().into_owned();
    let new_full = dest.to_string_lossy().into_owned();
    let mut changed = 0;
    for f in scan(folder).into_iter().filter(|f| matches!(f.kind, Kind::Level | Kind::Prefab | Kind::Material)) {
        let Ok(text) = std::fs::read_to_string(&f.path) else { continue };
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        if swap_names(&mut v, &[(&file.name, to), (&old_full, &new_full)]) {
            let out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
            hearth_save::write_atomic(&f.path, out.as_bytes())?;
            changed += 1;
        }
    }
    Ok((dest, changed))
}

/// Swaps whole string values (never parts of one). True when anything changed.
fn swap_names(v: &mut serde_json::Value, pairs: &[(&str, &str)]) -> bool {
    match v {
        serde_json::Value::String(s) => match pairs.iter().find(|(a, _)| s == a) {
            Some((_, b)) => {
                *s = b.to_string();
                true
            }
            None => false,
        },
        serde_json::Value::Array(a) => a.iter_mut().fold(false, |c, x| swap_names(x, pairs) | c),
        serde_json::Value::Object(o) => o.values_mut().fold(false, |c, x| swap_names(x, pairs) | c),
        _ => false,
    }
}

/// A small picture of a picture file (at most `size` pixels across), for the Files tab.
pub fn thumbnail(path: &Path, size: u32) -> Option<egui::ColorImage> {
    let img = image::open(path).ok()?.thumbnail(size, size).to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_listed_by_kind_with_a_summary() {
        let dir = std::env::temp_dir().join(format!("hearth-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("models/props")).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        for (f, n) in [("level.json", 10), ("door.prefab.json", 20), ("models/props/chair.glb", 3000), ("wall.png", 2048), ("hum.ogg", 5), ("notes.txt", 1), (".git/x.json", 1), ("target/y.glb", 1)] {
            std::fs::write(dir.join(f), vec![0u8; n]).unwrap();
        }
        let files = scan(&dir);
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["level.json", "door.prefab.json", "models/props/chair.glb", "wall.png", "hum.ogg"]);
        assert_eq!(summary(&files), "1 levels, 1 prefabs, 1 models, 1 pictures, 1 sounds · 5 KB");
        assert_eq!(filter(&files, "CHAIR").len(), 1);
        assert_eq!(filter(&files, "props glb").len(), 1);
        assert_eq!(filter(&files, "").len(), 5);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn renaming_a_file_moves_its_settings_and_changes_the_levels_that_use_it() {
        let dir = std::env::temp_dir().join(format!("hearth-files-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("models")).unwrap();
        std::fs::write(dir.join("models/chair.glb"), b"glb").unwrap();
        std::fs::write(dir.join("models/chair.glb.import.json"), b"{}").unwrap();
        std::fs::write(dir.join("models/table.glb"), b"glb").unwrap();
        std::fs::write(dir.join("level.json"), r#"{"entities": [{"components": {"ModelRef": {"file": "models/chair.glb"}, "Name": "models/chair.glb is here"}}]}"#).unwrap();
        std::fs::write(dir.join("broken.json"), "{ models/chair.glb").unwrap();
        let chair = scan(&dir).into_iter().find(|f| f.name == "models/chair.glb").unwrap();
        assert!(rename(&dir, &chair, "models/table.glb").is_err(), "never over another file");
        assert!(rename(&dir, &chair, "../chair.glb").is_err(), "stays in the folder");
        assert!(rename(&dir, &chair, "props/chair.png").is_err(), "keeps its kind");
        let (to, changed) = rename(&dir, &chair, "props/wooden chair.glb").unwrap();
        assert_eq!((to.is_file(), changed), (true, 1));
        assert!(dir.join("props/wooden chair.glb.import.json").is_file() && !dir.join("models/chair.glb").exists());
        let level = std::fs::read_to_string(dir.join("level.json")).unwrap();
        assert!(level.contains("\"props/wooden chair.glb\"") && level.contains("models/chair.glb is here"), "whole names only: {level}");
        assert_eq!(std::fs::read_to_string(dir.join("broken.json")).unwrap(), "{ models/chair.glb", "a broken file is left alone");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
