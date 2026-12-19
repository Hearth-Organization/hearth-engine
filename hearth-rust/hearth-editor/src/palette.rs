//! The command palette (HearthCommandPalette): Ctrl+P, Ctrl+Shift+P or F1, type a few letters, Enter.
//! Every menu item is a [`Command`], so the menus and the palette do the same thing.

/// Everything the editor's menus can do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Hub,
    AddComponent,
    ScriptConsole,
    AudioMixing,
    Effects,
    SoundGraphs,
    PhysicsSettings,
    Sandbox,
    LayeredMaterials,
    Destruction,
    Abilities,
    Lighting,
    ConsoleAndLogs,
    RemoteConsole,
    Scripts,
    Animation,
    AssetProcessor,
    CoopTest,
    RunTests,
    LiveParts,
    GameUi,
    Import,
    LevelGenerator,
    Package,
    ProjectSettings,
    Pathing,
    ParticleEditor,
    AnimGraph,
    Retargeting,
    PlayFullScreen,
    AudioControls,
    Build,
    PlayStandalone,
    ScriptGraph,
    ScriptBlocks,
    Materials,
    MaterialCanvas,
    MaterialLibrary,
    Cinematics,
    CheckFiles,
    Projects,
    NewLevel,
    Open,
    Save,
    SaveAs,
    Undo,
    Redo,
    Duplicate,
    Delete,
    SavePrefab,
    Unpack,
    AddCube,
    AddBall,
    AddPlane,
    AddLamp,
    AddSpot,
    AddSun,
    AddCamera,
    AddEmpty,
    AddTerrain,
    AddWhiteBox,
    WorldGridSplit,
    AddScatter,
    AddTree,
    WorldGridGather,
    WorldGridProxies,
    AddBlood,
    AddMould,
    AddWetSpot,
    AddSparks,
    AddDust,
    AddSmoke,
    AddRain,
    AddModel,
    AddPrefab,
    ToolSelect,
    WorldLocal,
    Snap,
    Wireframe,
    FocusSelection,
    PlayHere,
    SplitOne,
    SplitTwo,
    SplitFour,
    ViewportOptions,
    Assets,
    VoiceStudio,
    Claude,
    PythonScripts,
    ToolMove,
    ToolTurn,
    ToolSize,
    Play,
    Stop,
    ShowNotes,
    ShowProfiler,
    ShowOrder,
    ShowFiles,
    ShowLevel,
    Settings,
    About,
    Welcome,
    RayTracing,
}

/// Every command with its name in the palette, the menu it lives in and its keys.
pub const COMMANDS: &[(Command, &str, &str, &str)] = &[
    (Command::AssetProcessor, "Asset Processor (build the project's files for the game)", "File", ""),
    (Command::CoopTest, "Co-op test (host the level for others to join)", "Game", ""),
    (Command::RunTests, "Tests (run the project's test scripts and check its levels)", "File", ""),
    (Command::LiveParts, "Live parts (Rust game code built in seconds and swapped in while playing)", "File", ""),
    (Command::GameUi, "Game UI (make a HUD or menu canvas)", "File", ""),
    (Command::Import, "Import a model (check it and set how it's brought in)", "File", ""),
    (Command::LevelGenerator, "Level Generator (endless rooms and halls, built into the level)", "Level", "Ctrl+Shift+L"),
    (Command::ProjectSettings, "Project settings (name, picture, first level)", "File", ""),
    (Command::AudioControls, "Audio controls (sound banks and their events)", "Game", ""),
    (Command::AnimGraph, "Animation graph (states and rules for the chosen model's clips)", "Game", ""),
    (Command::Retargeting, "Retargeting (how motions fit a character: chains, reaching, planted feet)", "Game", ""),
    (Command::ParticleEditor, "Particle editor (size and colour over life, for the chosen particles)", "Edit", ""),
    (Command::Pathing, "Monster pathing (where walkers can go, and a way between two things)", "Game", ""),
    (Command::Package, "Package the game (Hearth Store, Steam or to try)", "File", ""),
    (Command::ScriptGraph, "Script Canvas (blocks and wires that become a script)", "File", ""),
    (Command::CheckFiles, "Check every level and prefab file here", "File", ""),
    (Command::Cinematics, "Cinematics (cutscenes)", "Game", ""),
    (Command::Materials, "Materials (material editor)", "Edit", ""),
    (Command::MaterialCanvas, "Material canvas (a new surface type from blocks)", "Edit", ""),
    (Command::MaterialLibrary, "Add the default material library to the project", "Edit", ""),
    (Command::ScriptBlocks, "Script blocks (scripts without typing code)", "Game", ""),
    (Command::Animation, "Animation editor", "Game", ""),
    (Command::Scripts, "Scripts (edit, check and try them)", "Game", ""),
    (Command::RemoteConsole, "Remote console (a running game)", "Game", ""),
    (Command::Hub, "The Hub (start page)", "File", ""),
    (Command::Projects, "Projects (Project Manager)", "File", ""),
    (Command::NewLevel, "New level…", "Level", "Ctrl+N"),
    (Command::Open, "Open level…", "Level", "Ctrl+O"),
    (Command::Save, "Save", "File", "Ctrl+S"),
    (Command::SaveAs, "Save as…", "File", ""),
    (Command::Undo, "Undo", "Edit", "Ctrl+Z"),
    (Command::Redo, "Redo", "Edit", "Ctrl+Y"),
    (Command::Duplicate, "Duplicate", "Edit", "Ctrl+D"),
    (Command::Delete, "Delete", "Edit", "Del"),
    (Command::SavePrefab, "Save as a prefab…", "Edit", ""),
    (Command::Unpack, "Unpack the prefab", "Edit", ""),
    (Command::AddCube, "Add a cube", "Add", ""),
    (Command::AddBall, "Add a ball", "Add", ""),
    (Command::AddPlane, "Add a plane", "Add", ""),
    (Command::AddLamp, "Add a lamp", "Add", ""),
    (Command::AddSpot, "Add a spot light", "Add", ""),
    (Command::AddSun, "Add a sun", "Add", ""),
    (Command::AddCamera, "Add a camera (from this view)", "Add", ""),
    (Command::AddEmpty, "Add an empty", "Add", ""),
    (Command::AddTerrain, "Add terrain (hills)", "Add", ""),
    (Command::AddWhiteBox, "Add a grey box (block out rooms)", "Add", ""),
    (Command::AddTree, "Add a grown tree (grows toward the light; prune and shape it)", "Add", ""),
    (Command::AddScatter, "Add scatter rules (PCG: trees, fences, poles placed by rules)", "Add", ""),
    (Command::WorldGridSplit, "World grid: split the level into streamed cells (huge worlds)", "Level", ""),
    (Command::WorldGridGather, "World grid: bring the cells back into the level to edit", "Level", ""),
    (Command::WorldGridProxies, "World grid: build the far proxies again (HLOD)", "Level", ""),
    (Command::AddBlood, "Add a stain: blood", "Add", ""),
    (Command::AddMould, "Add a stain: mould", "Add", ""),
    (Command::AddWetSpot, "Add a stain: wet spot", "Add", ""),
    (Command::AddSparks, "Add particles: sparks", "Add", ""),
    (Command::AddDust, "Add particles: dust in the air", "Add", ""),
    (Command::AddSmoke, "Add particles: smoke", "Add", ""),
    (Command::AddRain, "Add particles: rain", "Add", ""),
    (Command::AddModel, "Add a model file (.glb, .gltf)…", "Add", ""),
    (Command::AddPrefab, "Add a prefab…", "Add", ""),
    (Command::ToolSelect, "Choose tool (click things, no handles)", "Tools", "Q"),
    (Command::ToolMove, "Move tool", "Tools", "W"),
    (Command::ToolTurn, "Turn tool", "Tools", "E"),
    (Command::ToolSize, "Size tool", "Tools", "R"),
    (Command::WorldLocal, "World or local handles", "Tools", "X"),
    (Command::Snap, "Snap on or off", "Tools", ""),
    (Command::FocusSelection, "Focus the chosen thing", "View", "F"),
    (Command::PlayHere, "Play here (from the camera)", "Game", ""),
    (Command::Wireframe, "Wireframe on or off", "View", ""),
    (Command::SplitOne, "One view", "View", ""),
    (Command::SplitTwo, "Split 2 (a top view beside it)", "View", ""),
    (Command::SplitFour, "Split 4 (top, front and side views)", "View", ""),
    (Command::VoiceStudio, "Voice Studio (the lines, voices, takes; made on your Hearth server)", "View", ""),
    (Command::Claude, "Claude (describe a change; Claude works the editor)", "View", ""),
    (Command::PythonScripts, "Python scripts (run a script that drives the editor)", "View", ""),
    (Command::Assets, "Assets (every file in the project: folders, what uses each, problems)", "View", ""),
    (Command::ViewportOptions, "Viewport options (shortcuts, gizmo size, grid, light icons)", "View", ""),
    (Command::Play, "Play in viewport", "Game", "Ctrl+G"),
    (Command::PlayStandalone, "Standalone game window (the saved level, as the finished game runs)", "Build", "Ctrl+F11"),
    (Command::Build, "Build (check the project, its levels, build its files)", "Build", "Ctrl+B"),
    (Command::PlayFullScreen, "Play full screen (its own window, with the playtest keys)", "Game", "F11"),
    (Command::Stop, "Stop", "Game", ""),
    (Command::ShowNotes, "Show the notes", "View", ""),
    (Command::ShowProfiler, "Show the profiler", "View", ""),
    (Command::ShowOrder, "Show the system order", "View", ""),
    (Command::ShowFiles, "Show the files (asset browser)", "View", ""),
    (Command::ShowLevel, "Show what's in the level", "View", ""),
    (Command::Settings, "Settings", "Edit", ""),
    (Command::PhysicsSettings, "Physics (what collides with what, gravity, the player's body)", "Level", ""),
    (Command::Sandbox, "Sandbox: try out changes, keep the good ones", "Level", ""),
    (Command::LayeredMaterials, "Layered materials (whole materials stacked: paint over metal, moss on stone, varnish)", "View", ""),
    (Command::Destruction, "Destruction (how the picked thing breaks: fracture steps, pieces, Bake)", "Level", ""),
    (Command::Abilities, "Abilities and combat (attributes, effects, abilities, combos; try them on a dummy)", "Level", ""),
    (Command::AddComponent, "Add component (give the picked thing a part)", "Level", ""),
    (Command::ScriptConsole, "Script console (Hearth Script on the open level)", "View", ""),
    (Command::AudioMixing, "Audio and mixing (every sound, the mixer, why one can't be heard)", "View", ""),
    (Command::Effects, "Effects (emitters made of modules: events, ribbons, meshes)", "View", ""),
    (Command::SoundGraphs, "Sound graphs (sounds made from wired nodes: engines, lasers, wind)", "View", ""),
    (Command::Lighting, "Lighting and look (exposure, colour, fog, grain, looks)", "View", ""),
    (Command::ConsoleAndLogs, "Console and logs (every message, earlier runs, console commands)", "View", ""),
    (Command::About, "About the editor", "Edit", ""),
    (Command::Welcome, "Show the welcome again", "Help", ""),
    (Command::RayTracing, "Ray tracing on or off", "Level", ""),
];

pub fn label(c: Command) -> &'static str {
    COMMANDS.iter().find(|x| x.0 == c).map(|x| x.1).unwrap_or("")
}

/// How well `query` fits `name`: None if its letters aren't all in it, in order. Higher is better: words
/// that start with what was typed, letters next to each other, and short names win.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let mut s = 0;
    let mut qi = 0;
    let mut last: Option<usize> = None;
    for (i, &c) in n.iter().enumerate() {
        if qi < q.len() && c == q[qi] {
            let word_start = i == 0 || !n[i - 1].is_alphanumeric();
            s += 1 + if word_start { 8 } else { 0 } + if last == Some(i.wrapping_sub(1)) { 5 } else { 0 };
            last = Some(i);
            qi += 1;
        }
    }
    (qi == q.len()).then(|| s * 4 - n.len() as i32)
}

/// The commands that fit `query`, best first (all of them, in menu order, when nothing is typed).
pub fn find(query: &str) -> Vec<Command> {
    let mut hits: Vec<(i32, usize, Command)> = COMMANDS
        .iter()
        .enumerate()
        .filter_map(|(k, (c, name, menu, _))| score(query, name).or_else(|| score(query, &format!("{menu} {name}")).map(|s| s - 20)).map(|s| (s, k, *c)))
        .collect();
    if !query.trim().is_empty() {
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }
    hits.into_iter().map(|h| h.2).collect()
}

/// Like `find`, with the commands used lately first (most recent first) when nothing is typed, and ahead of
/// others that fit as well when something is.
pub fn find_recent(query: &str, recent: &[Command]) -> Vec<Command> {
    let hits = find(query);
    let rank = |c: &Command| recent.iter().position(|r| r == c);
    if query.trim().is_empty() {
        let mut first: Vec<Command> = recent.iter().copied().filter(|c| hits.contains(c)).collect();
        first.dedup();
        first.extend(hits.into_iter().filter(|c| rank(c).is_none()));
        return first;
    }
    // Typed: a recent one moves up past others that fit about as well (within a few points).
    let mut scored: Vec<(i32, usize, Command)> = hits
        .into_iter()
        .enumerate()
        .map(|(k, c)| {
            let name = label(c);
            let s = score(query, name).unwrap_or(-20);
            (s + if rank(&c).is_some() { 12 } else { 0 }, k, c)
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|x| x.2).collect()
}

/// Remembers a command as just used (most recent first, ten kept).
pub fn used(recent: &mut Vec<Command>, c: Command) {
    recent.retain(|r| *r != c);
    recent.insert(0, c);
    recent.truncate(10);
}

/// The palette while it's open: what's typed and which line is picked.
#[derive(Clone, Default, Debug)]
pub struct Palette {
    pub text: String,
    pub picked: usize,
    /// The project's files, read once when it opens.
    pub files: Option<Vec<crate::files::File>>,
}

/// The editor's settings, found by name in the palette (each opens the Settings window).
pub const SETTINGS: &[&str] = &[
    "Flying speed (moving around the view)",
    "Turning speed (moving around the view)",
    "Text and control size",
    "Wait for the screen (vsync)",
    "Open the last level when the editor starts",
    "Recent levels",
];

/// One line in the palette.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Command(Command),
    /// A level to open, or a prefab or model to add.
    File(crate::files::File),
    /// A setting: opens the Settings window.
    Setting(&'static str),
    /// A thing in the level (# finds them): picked and looked at.
    Thing(String),
    /// What a starting letter does (? lists them): (the letter, what it finds).
    Help(&'static str, &'static str),
}

/// The starting letters and what they find (the approved palette's footer).
pub const MODES: [(&str, &str); 4] = [(">", "commands"), ("@", "assets"), ("#", "things in the level"), ("?", "help")];

/// What fits, by the first letter: `>` commands only, `@` the project's files, `#` the level's things, `?` these
/// letters; anything else as `find_all`.
pub fn find_mode(query: &str, recent: &[Command], files: &[crate::files::File], things: &[String], can: impl Fn(Command) -> bool) -> Vec<Hit> {
    let q = query.trim_start();
    if let Some(rest) = q.strip_prefix('>') {
        return find_recent(rest.trim(), recent).into_iter().filter(|c| can(*c)).map(Hit::Command).collect();
    }
    if let Some(rest) = q.strip_prefix('@') {
        let rest = rest.trim();
        let mut hits: Vec<(i32, Hit)> = files.iter().filter_map(|f| {
            let base = f.name.rsplit('/').next().unwrap_or(&f.name);
            if rest.is_empty() {
                Some((0, Hit::File(f.clone())))
            } else {
                score(rest, base).or_else(|| score(rest, &f.name).map(|s| s - 10)).map(|s| (s, Hit::File(f.clone())))
            }
        }).collect();
        hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        return hits.into_iter().map(|h| h.1).collect();
    }
    if let Some(rest) = q.strip_prefix('#') {
        let rest = rest.trim();
        let mut hits: Vec<(i32, Hit)> = things.iter().filter_map(|t| if rest.is_empty() { Some((0, Hit::Thing(t.clone()))) } else { score(rest, t).map(|s| (s, Hit::Thing(t.clone()))) }).collect();
        hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        return hits.into_iter().map(|h| h.1).collect();
    }
    if q.starts_with('?') {
        return MODES.iter().map(|(k, w)| Hit::Help(k, w)).collect();
    }
    find_all(query, recent, files, can)
}

impl Hit {
    /// What the line says, and what's on its right.
    pub fn words(&self) -> (String, String) {
        use crate::files::Kind;
        match self {
            Hit::Command(c) => {
                let (_, name, menu, keys) = COMMANDS.iter().find(|x| x.0 == *c).copied().unwrap_or((*c, "", "", ""));
                (name.to_string(), if keys.is_empty() { menu.to_string() } else { format!("{menu} · {keys}") })
            }
            Hit::File(f) => (f.name.clone(), if f.kind == Kind::Level { "Open the level".into() } else { "Add it to the level".into() }),
            Hit::Setting(s) => (s.to_string(), "Settings".into()),
            Hit::Thing(t) => (t.clone(), "In the level".into()),
            Hit::Help(k, w) => (format!("Type {k} for {w}"), "Help".into()),
        }
    }
}

/// Everything that fits: commands (recent ones first, as `find_recent`), and once something is typed, the
/// project's levels, prefabs and models and the editor's settings, best fits first.
pub fn find_all(query: &str, recent: &[Command], files: &[crate::files::File], can: impl Fn(Command) -> bool) -> Vec<Hit> {
    use crate::files::Kind;
    let commands: Vec<Command> = find_recent(query, recent).into_iter().filter(|c| can(*c)).collect();
    if query.trim().is_empty() {
        return commands.into_iter().map(Hit::Command).collect();
    }
    let mut hits: Vec<(i32, usize, Hit)> = Vec::new();
    for (k, c) in commands.into_iter().enumerate() {
        let s = score(query, label(c)).unwrap_or(-20) + if recent.contains(&c) { 12 } else { 0 };
        hits.push((s, k, Hit::Command(c)));
    }
    for f in files.iter().filter(|f| matches!(f.kind, Kind::Level | Kind::Prefab | Kind::Model)) {
        // The file's own name counts most; its folders only a little.
        let base = f.name.rsplit('/').next().unwrap_or(&f.name);
        if let Some(s) = score(query, base).or_else(|| score(query, &f.name).map(|s| s - 10)) {
            hits.push((s, 1000 + hits.len(), Hit::File(f.clone())));
        }
    }
    for s in SETTINGS {
        if let Some(sc) = score(query, s) {
            hits.push((sc - 4, 2000 + hits.len(), Hit::Setting(s)));
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hits.into_iter().map(|h| h.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_letters_find_the_command() {
        assert_eq!(find("add cube")[0], Command::AddCube);
        assert_eq!(find("cube")[0], Command::AddCube);
        assert_eq!(find("spot")[0], Command::AddSpot);
        assert_eq!(find("sav")[0], Command::Save);
        assert_eq!(find("prof")[0], Command::ShowProfiler);
        assert_eq!(find("smoke")[0], Command::AddSmoke);
        assert_eq!(find("ray")[0], Command::RayTracing);
        assert!(find("zzqx").is_empty());
        assert_eq!(find("").len(), COMMANDS.len());
    }

    #[test]
    fn recent_commands_come_first() {
        let mut recent = Vec::new();
        used(&mut recent, Command::AddSpot);
        used(&mut recent, Command::Save);
        used(&mut recent, Command::AddSpot);
        assert_eq!(recent, vec![Command::AddSpot, Command::Save]);
        let all = find_recent("", &recent);
        assert_eq!(&all[..2], &[Command::AddSpot, Command::Save]);
        assert_eq!(all.len(), COMMANDS.len(), "each once");
        // Typed: still the best fit first, a recent one ahead of equally good ones.
        assert_eq!(find_recent("cube", &recent)[0], Command::AddCube);
        let add = find_recent("add", &recent);
        assert_eq!(add[0], Command::AddSpot, "{add:?}");
        for _ in 0..20 {
            used(&mut recent, Command::About);
            used(&mut recent, Command::Settings);
        }
        assert!(recent.len() <= 10);
    }

    #[test]
    fn levels_files_and_settings_are_found_too() {
        use crate::files::{File, Kind};
        let file = |name: &str, kind| File { name: name.into(), path: name.into(), kind, bytes: 1 };
        let files = vec![file("levels/the-pools.json", Kind::Level), file("models/chair.glb", Kind::Model), file("wall.png", Kind::Picture), file("door.prefab.json", Kind::Prefab)];
        let all = find_all("", &[], &files, |_| true);
        assert!(all.iter().all(|h| matches!(h, Hit::Command(_))), "nothing typed: just the commands");
        assert_eq!(find_all("pools", &[], &files, |_| true)[0], Hit::File(files[0].clone()));
        assert_eq!(find_all("chair", &[], &files, |_| true)[0], Hit::File(files[1].clone()));
        assert!(!find_all("wall", &[], &files, |_| true).contains(&Hit::File(files[2].clone())), "pictures aren't opened from here");
        assert!(find_all("door", &[], &files, |_| true).contains(&Hit::File(files[3].clone())));
        assert_eq!(find_all("vsync", &[], &files, |_| true)[0], Hit::Setting(SETTINGS[3]));
        assert_eq!(find_all("add cube", &[], &files, |_| true)[0], Hit::Command(Command::AddCube));
        assert!(!find_all("save", &[], &files, |c| c != Command::Save).contains(&Hit::Command(Command::Save)), "what can't be used now is left out");
    }

    #[test]
    fn every_command_is_listed_once() {
        for (c, ..) in COMMANDS {
            assert_eq!(COMMANDS.iter().filter(|x| x.0 == *c).count(), 1, "{c:?}");
            assert!(!label(*c).is_empty());
        }
    }

    #[test]
    fn a_starting_letter_finds_one_kind() {
        let files = vec![crate::files::File { name: "props/L0_Light_Flicker.prefab.json".into(), path: "props/L0_Light_Flicker.prefab.json".into(), kind: crate::files::Kind::Prefab, bytes: 1 }];
        let things = vec!["Ceiling light 04".to_string(), "Player".to_string()];
        assert!(matches!(find_mode("@flicker", &[], &files, &things, |_| true).first(), Some(Hit::File(_))));
        assert_eq!(find_mode("#play", &[], &files, &things, |_| true).first(), Some(&Hit::Thing("Player".into())));
        assert!(find_mode(">sav", &[], &files, &things, |_| true).iter().all(|h| matches!(h, Hit::Command(_))));
        assert_eq!(find_mode("?", &[], &files, &things, |_| true).len(), 4);
    }
}
