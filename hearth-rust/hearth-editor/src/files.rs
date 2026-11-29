//! The asset browser and summary (HearthAssetBrowser, HearthAssetsSummary): the files in the level's folder,
//! by kind, with a search box. Click a level to open it, a model or prefab to add it.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Kind {
    Level,
    Prefab,
    Model,
    Picture,
    Sound,
    Script,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Kind> {
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        Some(if name.ends_with(".prefab.json") {
            Kind::Prefab
        } else {
            match ext.as_str() {
                "json" | "level" => Kind::Level,
                "glb" | "gltf" => Kind::Model,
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
            Kind::Model => "Models",
            Kind::Picture => "Pictures",
            Kind::Sound => "Sounds",
            Kind::Script => "Scripts",
        }
    }

    pub const ALL: [Kind; 6] = [Kind::Level, Kind::Prefab, Kind::Model, Kind::Picture, Kind::Sound, Kind::Script];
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
        if name.starts_with('.') || name == "target" || name == "node_modules" || name == "build" {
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
}
