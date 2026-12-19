//! Retargeting (the editor's Retargeting tab; UE's IK Retargeter chain mapping, our own way): pick a character (a
//! model with humanoid bones) and a motion (a .bvh in the project, or the standing pose that comes with the engine),
//! and set how the motion fits the character chain by chain: each chain of the motion's joints beside the
//! character's bones it drives, every joint picked from a drop-down of the ones that exist, whether the chain
//! reaches (IK) and keeps planted feet, chains added and taken away, and what doesn't fit said in plain words.
//! "Try it" fits the motion to check; Save keeps the chains with the character's import settings
//! (`<model>.import.json`, written safely, never over a broken one).

use std::path::{Path, PathBuf};

use hearth_assets::ModelFile;
use hearth_game::retarget::{Bvh, Motion};
use hearth_game::retarget_chains::{Chain, ChainMap, ChainRetarget};
use hearth_game::ImportSettings;

use crate::look;
use crate::Editor;

/// Where a motion comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum MotionPick {
    /// A .bvh file in the project.
    File(PathBuf),
    /// The standing pose that comes with the engine.
    Standing,
}

impl MotionPick {
    pub fn label(&self, project: &Path) -> String {
        match self {
            MotionPick::File(p) => p.strip_prefix(project).unwrap_or(p).to_string_lossy().replace('\\', "/"),
            MotionPick::Standing => "Standing (comes with the engine)".into(),
        }
    }

    fn read(&self) -> Result<Motion, String> {
        let text = match self {
            MotionPick::File(p) => std::fs::read_to_string(p).map_err(|e| format!("can't read {}: {e}", p.display()))?,
            MotionPick::Standing => hearth_game::retarget::STANDING_BVH.to_string(),
        };
        Bvh::parse(&text).map(Motion::from_bvh).map_err(|e| format!("the motion can't be read: {e}"))
    }
}

/// The Retargeting tab.
pub struct RetargetPane {
    pub project: PathBuf,
    /// The project's models (characters to pick from) and motions, found when the tab opens (and on Look again).
    pub models: Vec<PathBuf>,
    pub motions: Vec<MotionPick>,
    pub character: Option<PathBuf>,
    pub motion: MotionPick,
    pub map: ChainMap,
    /// The chains as last saved (or read): unsaved changes show.
    pub saved_map: Option<ChainMap>,
    /// What the last action did (a line in green, or in red with what to do).
    pub status: Option<Result<String, String>>,
    file: Option<ModelFile>,
    loaded_motion: Option<Motion>,
    /// Why the character or motion couldn't be used.
    pub problem: Option<String>,
}

/// Model and motion files under a folder (a few folders deep, skipping hidden ones and build output).
fn find_files(root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    fn walk(dir: &Path, depth: usize, models: &mut Vec<PathBuf>, motions: &mut Vec<PathBuf>) {
        if depth > 4 || models.len() + motions.len() > 2000 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') || name == "target" || name == "node_modules" || name == "build" || name == "cache" {
                continue;
            }
            if path.is_dir() {
                walk(&path, depth + 1, models, motions);
            } else if [".vrm", ".glb", ".gltf", ".fbx"].iter().any(|x| name.ends_with(x)) {
                models.push(path);
            } else if name.ends_with(".bvh") {
                motions.push(path);
            }
        }
    }
    let (mut models, mut motions) = (Vec::new(), Vec::new());
    walk(root, 0, &mut models, &mut motions);
    (models, motions)
}

impl RetargetPane {
    /// Opens on a project: its models and motions listed, the first character with humanoid bones picked (and its
    /// saved chains, or the standard ones).
    pub fn open(project: &Path) -> RetargetPane {
        let mut pane = RetargetPane { project: project.to_path_buf(), models: Vec::new(), motions: Vec::new(), character: None, motion: MotionPick::Standing, map: ChainMap::default(), saved_map: None, status: None, file: None, loaded_motion: None, problem: None };
        pane.look_again();
        let first_motion = pane.motions.first().cloned().unwrap_or(MotionPick::Standing);
        pane.pick_motion(first_motion);
        let humanoid = pane.models.iter().find(|m| hearth_assets::load(m).is_ok_and(|f| !f.humanoid.is_empty())).cloned();
        if let Some(m) = humanoid.or_else(|| pane.models.first().cloned()) {
            pane.pick_character(&m);
        }
        pane
    }

    /// Finds the project's models and motions again (after importing one).
    pub fn look_again(&mut self) {
        let (models, motions) = find_files(&self.project);
        self.models = models;
        self.motions = motions.into_iter().map(MotionPick::File).chain([MotionPick::Standing]).collect();
    }

    /// The character's humanoid bone names (empty without one).
    pub fn bones(&self) -> Vec<String> {
        self.file.as_ref().map(|f| f.humanoid.iter().map(|(n, _)| n.clone()).collect()).unwrap_or_default()
    }

    /// The motion's joint names (empty when it couldn't be read).
    pub fn joints(&self) -> Vec<String> {
        self.loaded_motion.as_ref().map(|m| m.names.clone()).unwrap_or_default()
    }

    /// Picks the character: read, its saved chains (or the standard ones for the motion).
    pub fn pick_character(&mut self, path: &Path) {
        self.character = Some(path.to_path_buf());
        self.status = None;
        self.problem = None;
        self.file = None;
        match hearth_assets::load(path) {
            Ok(f) if f.humanoid.is_empty() => self.problem = Some(format!("{} has no humanoid bones, so motions can't be fitted to it: pick a character (a .vrm from the character maker or VRoid, or a rigged .glb or .fbx)", self.name_of(path))),
            Ok(f) => self.file = Some(f),
            Err(e) => self.problem = Some(e),
        }
        let (settings, note) = ImportSettings::for_model(path);
        if let Some(note) = note {
            self.status = Some(Err(note));
        }
        match settings.retarget {
            Some(map) => {
                self.map = map.clone();
                self.saved_map = Some(map);
            }
            None => {
                self.saved_map = None;
                self.fill_standard();
            }
        }
    }

    /// Picks the motion (read now; what doesn't fit is said under the chains).
    pub fn pick_motion(&mut self, m: MotionPick) {
        self.motion = m;
        match self.motion.read() {
            Ok(motion) => {
                self.loaded_motion = Some(motion);
                if self.problem.as_ref().is_some_and(|p| p.starts_with("the motion")) {
                    self.problem = None;
                }
            }
            Err(e) => {
                self.loaded_motion = None;
                self.problem = Some(e);
            }
        }
    }

    /// Whether the standard chains can be filled in (both a character with bones and a readable motion).
    pub fn ready(&self) -> bool {
        self.file.is_some() && self.loaded_motion.is_some()
    }

    /// The standard chains (spine, head, arms, legs) for this motion and character.
    pub fn fill_standard(&mut self) {
        if let (Some(f), Some(m)) = (&self.file, &self.loaded_motion) {
            self.map = ChainMap::standard(m, f, hearth_game::retarget::names_for(m));
        }
    }

    /// What doesn't fit, in plain words.
    pub fn problems(&self) -> Vec<String> {
        match (&self.file, &self.loaded_motion) {
            (Some(f), Some(m)) => self.map.check(m, f),
            _ => Vec::new(),
        }
    }

    /// Fits the motion to the character with these chains: says how, or what's wrong.
    pub fn try_fit(&mut self) {
        let (Some(f), Some(m)) = (&self.file, &self.loaded_motion) else {
            self.status = Some(Err("pick a character with humanoid bones and a motion first".into()));
            return;
        };
        let rest: Vec<glam::Quat> = f.nodes.iter().map(|n| n.rotation).collect();
        self.status = Some(match ChainRetarget::new(m, f, &rest, self.map.clone()) {
            Ok(r) => {
                let reach = r.map.chains.iter().filter(|c| c.ik).count();
                let feet = r.map.chains.iter().filter(|c| c.contacts).count();
                Ok(format!("Fits: {} chains, {reach} reaching, {feet} keeping planted feet", r.map.chains.len()))
            }
            Err(e) => Err(format!("Doesn't fit yet: {e}")),
        });
    }

    /// Keeps the chains with the character's import settings (the rest of them as they were). Never over a
    /// settings file that couldn't be read.
    pub fn save(&mut self) -> Result<String, String> {
        let path = self.character.clone().ok_or("pick a character first")?;
        let file = ImportSettings::file_for(&path);
        let (mut settings, note) = ImportSettings::for_model(&path);
        if let Some(note) = note {
            return Err(format!("{note}; it's left as it is, so nothing was saved (fix or remove {})", file.display()));
        }
        settings.retarget = Some(self.map.clone());
        settings.save_for(&path)?;
        self.saved_map = Some(self.map.clone());
        Ok(format!("Saved with {}", self.name_of(&file)))
    }

    /// Whether the chains changed since they were saved (or read).
    pub fn unsaved(&self) -> bool {
        self.character.is_some() && self.saved_map.as_ref() != Some(&self.map)
    }

    fn name_of(&self, p: &Path) -> String {
        p.strip_prefix(&self.project).unwrap_or(p).to_string_lossy().replace('\\', "/")
    }
}

impl Editor {
    /// Opens the Retargeting tab on the project.
    pub fn open_retargeting(&mut self) {
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        self.retarget = Some(RetargetPane::open(&project));
    }

    pub(crate) fn retarget_box(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        let Some(mut pane) = self.retarget.take() else { return };
        let mut close = false;
        let mut import = false;
        if crate::tabs::shown(ui.ctx(), "Retargeting") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Retargeting").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Retargeting").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                retarget_ui(ui, &mut pane, &mut close, &mut import);
            });
        }
        if import {
            self.run(crate::Command::Import, renderer);
        }
        if !close {
            self.retarget = Some(pane);
        }
    }
}

/// The tab's insides: the header (Close, Save, Try it), the character and motion on the left, the chains on the
/// right. Every control does something; one that can't yet is greyed out and says why.
pub fn retarget_ui(ui: &mut egui::Ui, pane: &mut RetargetPane, close: &mut bool, import: &mut bool) {
    ui.horizontal(|ui| {
        let _ = look::flame_tile(ui, 30.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new("Retargeting").color(look::TEXT).strong());
            let what = match &pane.character {
                Some(c) => format!("How motions fit {}", pane.name_of(c)),
                None => "Pick a character to fit motions to".into(),
            };
            ui.label(egui::RichText::new(what).color(look::DIM).small());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(look::pill_button("Close")).on_hover_text("Close the tab (saved chains stay saved)").clicked() {
                *close = true;
            }
            let can_save = pane.character.is_some() && pane.file.is_some();
            let label = if pane.unsaved() { "Save*" } else { "Save" };
            if ui.add_enabled(can_save, look::ember_button(label)).on_hover_text("Keep these chains with the character's import settings").on_disabled_hover_text("Pick a character with humanoid bones first").clicked() {
                pane.status = Some(pane.save());
            }
            if ui.add_enabled(pane.ready(), look::pill_button("Try it")).on_hover_text("Fit the motion to the character with these chains").on_disabled_hover_text("Pick a character with humanoid bones and a motion first").clicked() {
                pane.try_fit();
            }
            match &pane.status {
                Some(Ok(s)) => {
                    let _ = look::chip(ui, s, look::GOOD);
                }
                Some(Err(e)) => {
                    ui.colored_label(look::BAD, e);
                }
                None => {}
            }
        });
    });
    ui.add_space(8.0);
    ui.horizontal_top(|ui| {
        // The character and the motion.
        look::card().show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(420.0);
                ui.label(look::heading("Character", 15.0));
                if pane.models.is_empty() {
                    ui.label(egui::RichText::new("No models in this project yet.").color(look::DIM));
                } else {
                    let shown = pane.character.as_ref().map(|c| pane.name_of(c)).unwrap_or_else(|| "pick a character".into());
                    let mut picked: Option<PathBuf> = None;
                    egui::ComboBox::from_id_salt("retarget character").width(380.0).selected_text(shown).show_ui(ui, |ui| {
                        for m in &pane.models {
                            let on = pane.character.as_ref() == Some(m);
                            if ui.selectable_label(on, pane.name_of(m)).clicked() && !on {
                                picked = Some(m.clone());
                            }
                        }
                    });
                    if let Some(m) = picked {
                        pane.pick_character(&m);
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add(look::pill_button("Import a model…")).on_hover_text("Bring a character into the project").clicked() {
                        *import = true;
                    }
                    if ui.add(look::pill_button("Look again")).on_hover_text("Find the project's models and motions again").clicked() {
                        pane.look_again();
                    }
                });
                let bones = pane.bones();
                if !bones.is_empty() {
                    ui.label(egui::RichText::new(format!("{} humanoid bones", bones.len())).color(look::DIM).small());
                }
                ui.add_space(10.0);
                ui.label(look::heading("Motion", 15.0));
                let mut picked: Option<MotionPick> = None;
                egui::ComboBox::from_id_salt("retarget motion").width(380.0).selected_text(pane.motion.label(&pane.project)).show_ui(ui, |ui| {
                    for m in &pane.motions {
                        let on = &pane.motion == m;
                        if ui.selectable_label(on, m.label(&pane.project)).clicked() && !on {
                            picked = Some(m.clone());
                        }
                    }
                });
                if let Some(m) = picked {
                    pane.pick_motion(m);
                }
                let joints = pane.joints();
                if !joints.is_empty() {
                    ui.label(egui::RichText::new(format!("{} joints", joints.len())).color(look::DIM).small());
                }
                ui.add_space(10.0);
                if ui.add_enabled(pane.ready(), look::pill_button("Fill the standard chains")).on_hover_text("Spine, head, each arm and each leg, from the joints both have (replaces the chains below)").on_disabled_hover_text("Pick a character with humanoid bones and a motion first").clicked() {
                    pane.fill_standard();
                    pane.status = None;
                }
                if let Some(p) = &pane.problem {
                    ui.add_space(6.0);
                    ui.colored_label(look::BAD, p);
                }
            });
        });
        // The chains.
        look::card().show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 8.0).max(420.0));
                if !pane.ready() {
                    ui.label(look::heading("Retarget chains", 15.0));
                    ui.label(egui::RichText::new("Pick a character with humanoid bones and a motion: their chains show here.").color(look::DIM));
                    return;
                }
                let (source, target, problems) = (pane.joints(), pane.bones(), pane.problems());
                egui::ScrollArea::vertical().id_salt("retarget chains").auto_shrink([false, false]).max_height(ui.available_height().max(300.0)).show(ui, |ui| {
                    if chain_map_ui(ui, &mut pane.map, &source, &target, &problems) {
                        pane.status = None;
                    }
                });
            });
        });
    });
}

/// Draws the chain map; gives whether anything changed. `source`: the motion's joint names; `target`: the
/// character's humanoid bone names; `problems`: what `ChainMap::check` said (shown under the table).
pub fn chain_map_ui(ui: &mut egui::Ui, map: &mut ChainMap, source: &[String], target: &[String], problems: &[String]) -> bool {
    let mut changed = false;
    let mut remove = None;
    ui.heading("Retarget chains");
    for (k, chain) in map.chains.iter_mut().enumerate() {
        ui.push_id(k, |ui| {
            ui.horizontal(|ui| {
                changed |= ui.text_edit_singleline(&mut chain.name).changed();
                changed |= ui.checkbox(&mut chain.ik, "Reach (IK)").on_hover_text("The hand or foot goes where the motion's did, scaled to this character").changed();
                changed |= ui.checkbox(&mut chain.contacts, "Planted feet").on_hover_text("While the motion's foot is planted, this character's stays exactly there").changed();
                if ui.button("Take away").clicked() {
                    remove = Some(k);
                }
            });
            let rows = chain.source.len().max(chain.target.len());
            egui::Grid::new("joints").num_columns(3).show(ui, |ui| {
                for r in 0..rows {
                    // A side that's shorter shows an empty pick (nothing is added until one is picked).
                    changed |= pick_at(ui, ("src", r), &mut chain.source, r, source, "the motion's joint");
                    ui.label("drives");
                    changed |= pick_at(ui, ("tgt", r), &mut chain.target, r, target, "the character's bone");
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Add a joint").clicked() {
                    chain.source.push(String::new());
                    chain.target.push(String::new());
                    changed = true;
                }
                let can_remove = rows > 1;
                if ui.add_enabled(can_remove, egui::Button::new("Take the last joint off")).on_disabled_hover_text("A chain needs at least one joint").clicked() {
                    chain.source.pop();
                    chain.target.pop();
                    changed = true;
                }
            });
            ui.separator();
        });
    }
    if let Some(k) = remove {
        map.chains.remove(k);
        changed = true;
    }
    if ui.button("Add a chain").clicked() {
        map.chains.push(Chain { name: format!("Chain {}", map.chains.len() + 1), source: vec![String::new()], target: vec![String::new()], ik: false, contacts: false });
        changed = true;
    }
    if problems.is_empty() {
        ui.label("Every chain fits.");
    } else {
        for p in problems {
            ui.colored_label(egui::Color32::from_rgb(230, 120, 90), p);
        }
    }
    changed
}

fn pick_at(ui: &mut egui::Ui, id: (&str, usize), list: &mut Vec<String>, r: usize, options: &[String], what: &str) -> bool {
    let mut value = list.get(r).cloned().unwrap_or_default();
    if !pick(ui, id, &mut value, options, what) {
        return false;
    }
    while list.len() <= r {
        list.push(String::new());
    }
    list[r] = value;
    true
}

fn pick(ui: &mut egui::Ui, id: (&str, usize), value: &mut String, options: &[String], what: &str) -> bool {
    let mut changed = false;
    let shown = if value.is_empty() { format!("pick {what}") } else { value.clone() };
    egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
        for o in options {
            changed |= ui.selectable_value(value, o.clone(), o.as_str()).changed();
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chain_editor_shows_every_chain_and_says_what_doesnt_fit() {
        let mut map = ChainMap { chains: vec![Chain { name: "Left leg".into(), source: vec!["LeftUpLeg".into(), "LeftLeg".into()], target: vec!["leftUpperLeg".into()], ik: true, contacts: true }] };
        let ctx = egui::Context::default();
        let mut changed = true;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            changed = chain_map_ui(ui, &mut map, &["LeftUpLeg".into(), "LeftLeg".into()], &["leftUpperLeg".into(), "leftLowerLeg".into()], &["Left leg: 2 of the motion's joints for 1 of the character's bones".into()]);
        });
        out.textures_delta.clear();
        assert!(!changed, "nothing changes by itself");
        // The shorter side shows an empty pick and isn't padded by itself.
        assert_eq!(map.chains[0].target.len(), 1);
    }
}
