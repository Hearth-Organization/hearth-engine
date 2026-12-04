//! The Import window (HearthImportPane): picks a model file in the project, checks it (`hearth-import`: units,
//! up axis, triangle count, holes, what to fix, in plain words), sets how it's brought in (its import settings,
//! kept beside it), and places it in the level.

use std::path::{Path, PathBuf};

use hearth_game::ImportSettings;
use hearth_import::{check, Level, Limits, Report};

use crate::Editor;

#[derive(Default)]
pub struct ImportPane {
    pub file: String,
    pub report: Option<Result<Report, String>>,
    pub settings: ImportSettings,
    /// Place the file in the level after this frame.
    pub place: bool,
}

/// Checks a model file as the Import window does.
pub fn check_file(path: &Path) -> Result<Report, String> {
    let gltf = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("gltf"));
    let mesh = if gltf {
        // glTF with its files beside it: read as the game reads it, every part joined into one mesh to check.
        let file = hearth_assets::load(path)?;
        let mut m = hearth_detail::Mesh { vertices: Vec::new(), indices: Vec::new() };
        for (part, _) in file.meshes.iter().flat_map(|mesh| mesh.parts.iter()) {
            let base = m.vertices.len() as u32;
            m.vertices.extend(part.vertices.iter().map(|v| hearth_detail::Vertex { pos: v.pos, normal: v.normal, uv: v.uv }));
            m.indices.extend(part.indices.iter().map(|i| i + base));
        }
        m
    } else {
        hearth_detail::load::load(path).map_err(|e| format!("{}: {e}", path.display()))?
    };
    Ok(check(&mesh, &Limits::default()))
}

/// The model files in a project (glTF, GLB, OBJ), relative to it.
pub fn model_files(folder: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else { continue };
        for e in list.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if p.is_dir() {
                if !name.starts_with('.') && !matches!(name.as_str(), "Cache" | "target") {
                    stack.push(p);
                }
            } else if matches!(p.extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("gltf" | "glb" | "obj")) {
                if let Ok(rel) = p.strip_prefix(folder) {
                    out.push(rel.to_string_lossy().into_owned());
                }
            }
        }
    }
    out.sort();
    out
}

impl Editor {
    pub(crate) fn import_box(&mut self, ui: &mut egui::Ui, renderer: &mut hearth_render::Renderer) {
        let Some(mut pane) = self.import.take() else { return };
        let mut open = true;
        let folder = self.folder.clone();
        egui::Window::new("Import").open(&mut open).default_width(560.0).fade_in(false).show(ui.ctx(), |ui| {
            let files = model_files(&folder);
            egui::ComboBox::from_id_salt("import file").selected_text(if pane.file.is_empty() { "Pick a model file".to_string() } else { pane.file.clone() }).width(380.0).show_ui(ui, |ui| {
                for f in &files {
                    if ui.selectable_label(pane.file == *f, f).clicked() && pane.file != *f {
                        pane.file = f.clone();
                        let path = folder.join(f);
                        pane.report = Some(check_file(&path));
                        pane.settings = ImportSettings::for_model(&path).0;
                    }
                }
            });
            if files.is_empty() {
                ui.weak("No model files in the project yet: put .glb, .gltf or .obj files in its folder.");
            }
            match &pane.report {
                Some(Ok(r)) => {
                    ui.label(format!("{} triangles, {} corners, {:.2} × {:.2} × {:.2} m", r.triangles, r.vertices, r.size[0], r.size[1], r.size[2]));
                    if r.findings.is_empty() {
                        ui.colored_label(egui::Color32::from_rgb(0x6E, 0xBE, 0x78), "Nothing to fix.");
                    }
                    for f in &r.findings {
                        let c = match f.level {
                            Level::Stop => egui::Color32::from_rgb(0xFF, 0x8F, 0x7F),
                            Level::Note => egui::Color32::from_gray(170),
                            _ => egui::Color32::from_rgb(0xF0, 0xC0, 0x6A),
                        };
                        ui.colored_label(c, &f.what);
                        ui.weak(format!("    {}", f.fix));
                    }
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(0xFF, 0x8F, 0x7F), e);
                }
                None => {}
            }
            if !pane.file.is_empty() {
                ui.separator();
                ui.label("How it's brought in (kept beside the file, for every level)");
                ui.add(egui::DragValue::new(&mut pane.settings.scale).range(0.0001..=1000.0).speed(0.01).prefix("Size ×"));
                ui.add(egui::DragValue::new(&mut pane.settings.turn).range(-360.0..=360.0).suffix("°").prefix("Turned "));
                ui.checkbox(&mut pane.settings.z_up, "Already Z-up");
                ui.checkbox(&mut pane.settings.lights, "Bring in its lights");
                ui.horizontal(|ui| {
                    let path = folder.join(&pane.file);
                    if ui.button("Save the settings").clicked() {
                        let said = match pane.settings.save_for(&path) {
                            Ok(()) => {
                                hearth_game::models::reimport(&mut self.game.world, &folder, &pane.file);
                                format!("saved how {} is brought in", pane.file)
                            }
                            Err(e) => e,
                        };
                        self.notes.push(said);
                    }
                    let usable = !matches!(&pane.report, Some(Ok(r)) if r.worst() == Level::Stop) && !matches!(&pane.report, Some(Err(_)));
                    if ui.add_enabled(usable, egui::Button::new("Place it in the level")).clicked() {
                        pane.place = true;
                    }
                });
            }
        });
        if pane.place {
            pane.place = false;
            let file = pane.file.clone();
            let path: PathBuf = folder.join(&file);
            if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("obj")) {
                self.note("OBJ files are checked here; to place one, export it as .glb");
            } else if let Err(e) = self.add_model(&file, renderer) {
                self.note(e);
            }
        }
        if open {
            self.import = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_import_window_finds_and_checks_model_files() {
        let dir = std::env::temp_dir().join(format!("hearth-import-pane-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("models")).unwrap();
        std::fs::create_dir_all(dir.join("Cache")).unwrap();
        std::fs::write(dir.join("models/square.gltf"), hearth_assets::sample_gltf()).unwrap();
        std::fs::write(dir.join("Cache/built.glb"), b"x").unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        assert_eq!(super::model_files(&dir), vec![std::path::Path::new("models").join("square.gltf").to_string_lossy().into_owned()]);
        let r = super::check_file(&dir.join("models/square.gltf")).unwrap();
        assert!(r.triangles > 0);
        assert!(super::check_file(&dir.join("models/none.glb")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
