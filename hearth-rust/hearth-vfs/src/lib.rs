//! A game's files at run time, from loose files and .pak archives as if they were one folder (O3DE's Archive:
//! `AZ::IO::Archive`, `.pak` files that are zip archives).
//!
//! - A shipped game puts its files in one or more .pak files next to it; [`mount_game_paks`] mounts every `*.pak` in a
//!   folder, in name order, so `patch-2.pak` (mounted after `game.pak`) wins over it, as O3DE's later paks do.
//! - A loose file on disk always wins over the same file in a pak, so a fix can be dropped in next to the game (O3DE's
//!   default, `sys_PakPriority` 0).
//! - Paths can be relative to the game ("models/knight.glb") or absolute under the folder a pak was mounted for
//!   (`/games/noclip/models/knight.glb` when `game.pak` was mounted at `/games/noclip`).
//! - [`local`] gives a real file path for code that needs one (a .gltf whose buffers and pictures are files next to
//!   it): a pak's file is copied out with the files beside it into a cache folder, once.
//! - [`make_pak`] packs a folder into a .pak: already-compressed files (pictures, sound) stored as they are, the rest
//!   compressed (O3DE's Compression gem: deflate).
//! - [`make_patch`] makes a patch pak from the paks a game shipped and its folder now (the Delta Cataloger): only
//!   the files that changed or are new, and a list of the ones taken away, which hides them in the earlier paks once
//!   the patch is mounted after them.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, RwLock};

struct Pak {
    file: PathBuf,
    root: PathBuf,
    /// "models/knight.glb" (lower case, forward slashes) → the name as it is in the archive
    names: BTreeMap<String, String>,
    /// Files this pak (a patch) takes away from the paks mounted before it.
    removed: std::collections::BTreeSet<String>,
    zip: Mutex<zip::ZipArchive<File>>,
}

/// The list of files a patch takes away, inside the patch.
pub const REMOVED_LIST: &str = ".hearth-removed";

static PAKS: RwLock<Vec<Pak>> = RwLock::new(Vec::new());

/// A path inside a pak: forward slashes, no "." or "..", lower case (O3DE's paths aren't case-sensitive).
pub fn key(p: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for c in p.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().to_lowercase()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Mounts a .pak whose files belong under `root` (the game's folder). Later mounts win. Gives how many files it has.
pub fn mount_pak(file: &Path, root: &Path) -> Result<usize, String> {
    let f = File::open(file).map_err(|e| format!("can't open {}: {e}", file.display()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("{} isn't a pak (zip) file: {e}", file.display()))?;
    let mut removed = std::collections::BTreeSet::new();
    if let Ok(mut list) = zip.by_name(REMOVED_LIST) {
        let mut text = String::new();
        list.read_to_string(&mut text).map_err(|e| format!("{}: its list of taken-away files is broken: {e}", file.display()))?;
        removed.extend(text.lines().filter_map(|l| key(Path::new(l.trim()))));
    }
    let mut names = BTreeMap::new();
    for n in zip.file_names() {
        if n.ends_with('/') || n == REMOVED_LIST {
            continue;
        }
        if let Some(k) = key(Path::new(n)) {
            names.insert(k, n.to_string());
        }
    }
    let count = names.len();
    let mut paks = PAKS.write().map_err(|_| "the pak list is broken".to_string())?;
    paks.retain(|p| p.file != file);
    paks.push(Pak { file: file.to_path_buf(), root: root.to_path_buf(), names, removed, zip: Mutex::new(zip) });
    Ok(count)
}

/// Mounts every `*.pak` in `folder` (name order), for files under `folder`. Gives the paks mounted.
pub fn mount_game_paks(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|e| format!("can't look in {}: {e}", folder.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pak")))
        .collect();
    found.sort();
    for p in &found {
        mount_pak(p, folder)?;
    }
    Ok(found)
}

/// Takes every pak away (tests; a game going back to its menu to load other content).
pub fn unmount_all() {
    if let Ok(mut p) = PAKS.write() {
        p.clear();
    }
}

/// The paks mounted, in the order they win last to first.
pub fn mounted() -> Vec<PathBuf> {
    PAKS.read().map(|p| p.iter().map(|x| x.file.clone()).collect()).unwrap_or_default()
}

/// Which pak (its index) and the name inside it, for a path not on disk. The last pak mounted wins.
fn find(paks: &[Pak], p: &Path) -> Option<(usize, String)> {
    for (i, pak) in paks.iter().enumerate().rev() {
        let rel = if p.is_absolute() {
            match p.strip_prefix(&pak.root) {
                Ok(r) => r,
                Err(_) => continue,
            }
        } else {
            p
        };
        let Some(k) = key(rel) else { continue };
        if let Some(n) = pak.names.get(&k) {
            return Some((i, n.clone()));
        }
        // A patch took it away: the earlier paks' copies don't count.
        if pak.removed.contains(&k) {
            return None;
        }
    }
    None
}

fn read_from(pak: &Pak, name: &str) -> io::Result<Vec<u8>> {
    let mut z = pak.zip.lock().map_err(|_| io::Error::other("the pak is broken"))?;
    let mut f = z.by_name(name).map_err(|e| io::Error::new(io::ErrorKind::NotFound, format!("{name} in {}: {e}", pak.file.display())))?;
    let mut out = Vec::with_capacity(f.size() as usize);
    f.read_to_end(&mut out)?;
    Ok(out)
}

/// Whether the file is on disk or in a mounted pak.
pub fn exists(p: &Path) -> bool {
    p.is_file() || PAKS.read().map(|paks| find(&paks, p).is_some()).unwrap_or(false)
}

/// Where a file comes from: "disk", or the pak's file name.
pub fn source(p: &Path) -> Option<String> {
    if p.is_file() {
        return Some("disk".into());
    }
    let paks = PAKS.read().ok()?;
    find(&paks, p).map(|(i, _)| paks[i].file.display().to_string())
}

/// Reads a file: from disk when it's there, else from the last pak mounted that has it.
pub fn read(p: &Path) -> io::Result<Vec<u8>> {
    if p.is_file() {
        return std::fs::read(p);
    }
    let paks = PAKS.read().map_err(|_| io::Error::other("the pak list is broken"))?;
    match find(&paks, p) {
        Some((i, name)) => read_from(&paks[i], &name),
        None => Err(io::Error::new(io::ErrorKind::NotFound, format!("{} isn't on disk or in a pak", p.display()))),
    }
}

pub fn read_to_string(p: &Path) -> io::Result<String> {
    String::from_utf8(read(p)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", p.display())))
}

/// Every file under a folder ("levels/"), from disk and the paks, each once, sorted. Relative to the game.
pub fn list(folder: &Path, root: &Path) -> Vec<String> {
    let mut out = std::collections::BTreeSet::new();
    let pre = key(folder).map(|k| format!("{k}/")).unwrap_or_default();
    let disk = if folder.is_absolute() { folder.to_path_buf() } else { root.join(folder) };
    let mut stack = vec![disk];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Some(k) = p.strip_prefix(root).ok().and_then(key) {
                    out.insert(k);
                }
            }
        }
    }
    if let Ok(paks) = PAKS.read() {
        let mut in_paks = std::collections::BTreeSet::new();
        for pak in paks.iter() {
            for k in &pak.removed {
                in_paks.remove(k);
            }
            in_paks.extend(pak.names.keys().filter(|k| k.starts_with(&pre)).cloned());
        }
        out.extend(in_paks);
    }
    out.into_iter().collect()
}

/// A real file for code that needs a path: the file itself when it's on disk, else the pak's copy of it, with the
/// files in the same folder of that pak (a .gltf's buffers and pictures), copied once into
/// `$XDG_CACHE_HOME/hearth-engine/paks/` (or `cache` when given).
pub fn local(p: &Path, cache: Option<&Path>) -> io::Result<PathBuf> {
    if p.is_file() {
        return Ok(p.to_path_buf());
    }
    let paks = PAKS.read().map_err(|_| io::Error::other("the pak list is broken"))?;
    let Some((i, name)) = find(&paks, p) else {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} isn't on disk or in a pak", p.display())));
    };
    let pak = &paks[i];
    let base = match cache {
        Some(c) => c.to_path_buf(),
        None => std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .unwrap_or_else(std::env::temp_dir)
            .join("hearth-engine/paks"),
    };
    // one folder per pak and its size and time, so a new pak never uses an old copy
    let stamp = std::fs::metadata(&pak.file).map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0))).unwrap_or((0, 0));
    let stem = pak.file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "pak".into());
    let dir = base.join(format!("{stem}-{}-{}", stamp.0, stamp.1));
    let folder = name.rsplit_once('/').map(|(d, _)| format!("{d}/")).unwrap_or_default();
    let want = dir.join(&name);
    if !want.is_file() {
        for (k, n) in &pak.names {
            let in_folder = n.strip_prefix(folder.as_str()).is_some_and(|rest| !rest.contains('/'));
            if (in_folder || k == &key(Path::new(&name)).unwrap_or_default()) && n.starts_with(folder.as_str()) {
                let to = dir.join(n);
                if to.is_file() {
                    continue;
                }
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let bytes = read_from(pak, n)?;
                // written to a side name and moved into place, so a half-copied file is never used
                let tmp = to.with_extension(format!("{}.part", to.extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()));
                std::fs::write(&tmp, bytes)?;
                std::fs::rename(&tmp, &to)?;
            }
        }
    }
    Ok(want)
}

/// Files that are already compressed: stored in a pak as they are.
fn stored(name: &str) -> bool {
    let n = name.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".ogg", ".mp3", ".opus", ".flac", ".ktx2", ".basis", ".zip", ".pak", ".gz", ".zst", ".mp4", ".webm"]
        .iter()
        .any(|x| n.ends_with(x))
}

fn files_under(folder: &Path, out: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("can't look in {}: {e}", d.display()))?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p != out {
                files.push(p);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn name_in_pak(folder: &Path, p: &Path) -> Result<String, String> {
    let rel = p.strip_prefix(folder).map_err(|e| e.to_string())?;
    Ok(rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/"))
}

/// Packs every file under `folder` into the .pak `out` (paths relative to the folder). Gives how many files.
pub fn make_pak(folder: &Path, out: &Path) -> Result<usize, String> {
    let files = files_under(folder, out)?;
    write_pak(folder, &files, &[], out)?;
    Ok(files.len())
}

/// Writes the files (from `folder`) and a list of taken-away ones into a pak, atomically.
fn write_pak(folder: &Path, files: &[PathBuf], removed: &[String], out: &Path) -> Result<(), String> {
    let tmp = out.with_extension("pak.part");
    let f = File::create(&tmp).map_err(|e| format!("can't write {}: {e}", tmp.display()))?;
    let mut z = zip::ZipWriter::new(f);
    for p in files {
        let name = name_in_pak(folder, p)?;
        let how = if stored(&name) { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
        let opts = zip::write::SimpleFileOptions::default().compression_method(how).large_file(std::fs::metadata(p).map(|m| m.len() > u32::MAX as u64).unwrap_or(false));
        z.start_file(name.as_str(), opts).map_err(|e| format!("{name}: {e}"))?;
        let bytes = std::fs::read(p).map_err(|e| format!("can't read {}: {e}", p.display()))?;
        z.write_all(&bytes).map_err(|e| format!("{name}: {e}"))?;
    }
    if !removed.is_empty() {
        z.start_file(REMOVED_LIST, zip::write::SimpleFileOptions::default()).map_err(|e| format!("{REMOVED_LIST}: {e}"))?;
        z.write_all(removed.join("\n").as_bytes()).map_err(|e| format!("{REMOVED_LIST}: {e}"))?;
    }
    z.finish().map_err(|e| format!("can't finish {}: {e}", out.display()))?;
    std::fs::rename(&tmp, out).map_err(|e| format!("can't put {} in place: {e}", out.display()))?;
    Ok(())
}

/// What a patch holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patch {
    /// Files that are different now (in the patch).
    pub changed: Vec<String>,
    /// Files that are new (in the patch).
    pub added: Vec<String>,
    /// Files gone from the folder (taken away by the patch).
    pub removed: Vec<String>,
}

/// A patch pak (`out`) taking the game from what its shipped paks hold (`shipped`, in mount order: an earlier
/// patch counts too) to what `folder` holds now. Mounted after them, the game reads the folder's files. Nothing is
/// written when nothing changed (an empty `Patch`).
pub fn make_patch(shipped: &[&Path], folder: &Path, out: &Path) -> Result<Patch, String> {
    // What the game reads now: each file's last pak, minus what later paks take away.
    let mut now: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut zips = Vec::new();
    for (i, file) in shipped.iter().enumerate() {
        let f = File::open(file).map_err(|e| format!("can't open {}: {e}", file.display()))?;
        let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("{} isn't a pak (zip) file: {e}", file.display()))?;
        if let Ok(mut list) = zip.by_name(REMOVED_LIST) {
            let mut text = String::new();
            list.read_to_string(&mut text).map_err(|e| e.to_string())?;
            for k in text.lines().filter_map(|l| key(Path::new(l.trim()))) {
                now.remove(&k);
            }
        }
        for n in zip.file_names().filter(|n| !n.ends_with('/') && *n != REMOVED_LIST).map(str::to_string).collect::<Vec<_>>() {
            if let Some(k) = key(Path::new(&n)) {
                now.insert(k, (i, n));
            }
        }
        zips.push(zip);
    }
    let files = files_under(folder, out)?;
    let mut patch = Patch::default();
    let mut put = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for p in &files {
        let name = name_in_pak(folder, p)?;
        let Some(k) = key(Path::new(&name)) else { continue };
        seen.insert(k.clone());
        match now.get(&k) {
            None => {
                patch.added.push(name);
                put.push(p.clone());
            }
            Some((i, inside)) => {
                let mut old = Vec::new();
                zips[*i].by_name(inside).map_err(|e| format!("{inside}: {e}"))?.read_to_end(&mut old).map_err(|e| format!("{inside}: {e}"))?;
                let new = std::fs::read(p).map_err(|e| format!("can't read {}: {e}", p.display()))?;
                if old != new {
                    patch.changed.push(name);
                    put.push(p.clone());
                }
            }
        }
    }
    patch.removed = now.keys().filter(|k| !seen.contains(*k)).cloned().collect();
    if patch != Patch::default() {
        write_pak(folder, &put, &patch.removed, out)?;
    }
    Ok(patch)
}
