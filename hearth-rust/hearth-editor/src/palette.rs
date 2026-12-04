//! The command palette (HearthCommandPalette): Ctrl+P, Ctrl+Shift+P or F1, type a few letters, Enter.
//! Every menu item is a [`Command`], so the menus and the palette do the same thing.

/// Everything the editor's menus can do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Hub,
    RemoteConsole,
    Scripts,
    Animation,
    AssetProcessor,
    CoopTest,
    RunTests,
    GameUi,
    ScriptBlocks,
    Materials,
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
    AddBlood,
    AddMould,
    AddWetSpot,
    AddSparks,
    AddDust,
    AddSmoke,
    AddRain,
    AddModel,
    AddPrefab,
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
    (Command::GameUi, "Game UI (make a HUD or menu canvas)", "File", ""),
    (Command::CheckFiles, "Check every level and prefab file here", "File", ""),
    (Command::Cinematics, "Cinematics (cutscenes)", "Game", ""),
    (Command::Materials, "Materials (material editor)", "Edit", ""),
    (Command::ScriptBlocks, "Script blocks (scripts without typing code)", "Game", ""),
    (Command::Animation, "Animation editor", "Game", ""),
    (Command::Scripts, "Scripts (edit, check and try them)", "Game", ""),
    (Command::RemoteConsole, "Remote console (a running game)", "Game", ""),
    (Command::Hub, "The Hub (start page)", "File", ""),
    (Command::Projects, "Projects (Project Manager)", "File", ""),
    (Command::NewLevel, "New level", "File", ""),
    (Command::Open, "Open a level…", "File", ""),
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
    (Command::AddBlood, "Add a stain: blood", "Add", ""),
    (Command::AddMould, "Add a stain: mould", "Add", ""),
    (Command::AddWetSpot, "Add a stain: wet spot", "Add", ""),
    (Command::AddSparks, "Add particles: sparks", "Add", ""),
    (Command::AddDust, "Add particles: dust in the air", "Add", ""),
    (Command::AddSmoke, "Add particles: smoke", "Add", ""),
    (Command::AddRain, "Add particles: rain", "Add", ""),
    (Command::AddModel, "Add a model file (.glb, .gltf)…", "Add", ""),
    (Command::AddPrefab, "Add a prefab…", "Add", ""),
    (Command::ToolMove, "Move tool", "Tools", "1"),
    (Command::ToolTurn, "Turn tool", "Tools", "2"),
    (Command::ToolSize, "Size tool", "Tools", "3"),
    (Command::Play, "Play", "Game", ""),
    (Command::Stop, "Stop", "Game", ""),
    (Command::ShowNotes, "Show the notes", "View", ""),
    (Command::ShowProfiler, "Show the profiler", "View", ""),
    (Command::ShowOrder, "Show the system order", "View", ""),
    (Command::ShowFiles, "Show the files (asset browser)", "View", ""),
    (Command::ShowLevel, "Show what's in the level", "View", ""),
    (Command::Settings, "Settings", "Edit", ""),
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

/// The palette while it's open: what's typed and which line is picked.
#[derive(Clone, Default, Debug)]
pub struct Palette {
    pub text: String,
    pub picked: usize,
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
    fn every_command_is_listed_once() {
        for (c, ..) in COMMANDS {
            assert_eq!(COMMANDS.iter().filter(|x| x.0 == *c).count(), 1, "{c:?}");
            assert!(!label(*c).is_empty());
        }
    }
}
