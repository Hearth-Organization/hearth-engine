//! The material editor (HearthMaterialPane): material files (`name.material.json`) with a preview ball, their colour,
//! metal, roughness, glow and pictures; used by the picked thing with one click, and everything using a file changes
//! with it.

use hearth_game::materials::{preview, MaterialFile, UseMaterial};
use hearth_game::Primitive;

use crate::Editor;

pub struct MaterialPane {
    pub open: Option<std::path::PathBuf>,
    pub material: MaterialFile,
    saved: MaterialFile,
    pub new_name: String,
    preview: Option<(egui::TextureHandle, MaterialFile)>,
    pub message: String,
}

pub fn list(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".material.json")).collect();
    v.sort();
    v
}

impl MaterialPane {
    pub fn new(folder: &std::path::Path) -> MaterialPane {
        let mut p = MaterialPane { open: None, material: MaterialFile::default(), saved: MaterialFile::default(), new_name: "wallpaper".into(), preview: None, message: String::new() };
        if let Some(f) = list(folder).into_iter().next() {
            p.load(&f);
        }
        p
    }

    pub fn load(&mut self, f: &std::path::Path) {
        match MaterialFile::load(f) {
            Ok(m) => {
                self.saved = m.clone();
                self.material = m;
                self.open = Some(f.to_path_buf());
            }
            Err(e) => self.message = format!("{e} (it's left as it is)"),
        }
    }

    pub fn unsaved(&self) -> bool {
        self.material != self.saved
    }

    pub fn save(&mut self) -> Result<(), String> {
        let f = self.open.clone().ok_or("no material is open")?;
        self.material.save(&f)?;
        self.saved = self.material.clone();
        Ok(())
    }
}

impl Editor {
    pub(crate) fn material_box(&mut self, ui: &mut egui::Ui) {
        if self.materials.is_none() {
            return;
        }
        let mut open = true;
        egui::Window::new("Materials").open(&mut open).default_width(640.0).fade_in(false).show(ui.ctx(), |ui| self.material_ui(ui));
        if !open {
            if let Some(m) = &mut self.materials {
                if m.unsaved() {
                    if let Err(e) = m.save() {
                        self.note(e);
                        return;
                    }
                }
            }
            self.materials = None;
        }
    }

    fn material_ui(&mut self, ui: &mut egui::Ui) {
        let folder = self.folder.clone();
        let picked = self.selected.filter(|&e| self.game.world.has::<hearth_game::Model>(e));
        let picked_prim = picked.and_then(|e| self.game.world.get::<Primitive>(e).copied());
        let Some(pane) = &mut self.materials else { return };
        let files = list(&folder);
        let mut pick = None;
        let mut use_it = false;
        let mut stop_using = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.0);
                ui.strong("Material files");
                for f in &files {
                    let name = f.file_name().map(|n| n.to_string_lossy().trim_end_matches(".material.json").to_string()).unwrap_or_default();
                    if ui.selectable_label(pane.open.as_deref() == Some(f.as_path()), name).clicked() {
                        pick = Some(f.clone());
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut pane.new_name).desired_width(160.0));
                let from = if picked_prim.is_some() { "New, like the picked thing" } else { "New material" };
                if ui.button(from).clicked() {
                    let f = folder.join(format!("{}.material.json", pane.new_name.trim()));
                    if f.exists() {
                        pane.message = format!("{} is already there", f.display());
                    } else {
                        let m = match picked_prim {
                            Some(p) => MaterialFile { color: p.color, metallic: p.metallic, roughness: p.roughness, emissive: p.emissive, ..Default::default() },
                            None => MaterialFile::default(),
                        };
                        match m.save(&f) {
                            Ok(()) => pick = Some(f),
                            Err(e) => pane.message = e,
                        }
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                if pane.open.is_none() {
                    ui.weak("Pick or make a material.");
                    return;
                }
                ui.horizontal_top(|ui| {
                    // The preview ball, drawn again when the material changes.
                    if pane.preview.as_ref().is_none_or(|(_, m)| *m != pane.material) {
                        let px = preview(&pane.material, 160);
                        let img = egui::ColorImage::from_rgba_unmultiplied([160, 160], &px);
                        let tex = ui.ctx().load_texture("material preview", img, egui::TextureOptions::LINEAR);
                        pane.preview = Some((tex, pane.material.clone()));
                    }
                    if let Some((t, _)) = &pane.preview {
                        ui.image((t.id(), egui::vec2(160.0, 160.0)));
                    }
                    ui.vertical(|ui| {
                        let m = &mut pane.material;
                        ui.horizontal(|ui| {
                            ui.label("Colour");
                            ui.color_edit_button_rgba_unmultiplied(&mut m.color);
                            ui.label("Glow");
                            ui.color_edit_button_rgb(&mut m.emissive);
                        });
                        ui.add(egui::Slider::new(&mut m.metallic, 0.0..=1.0).text("Metal"));
                        ui.add(egui::Slider::new(&mut m.roughness, 0.0..=1.0).text("Rough"));
                        ui.add(egui::Slider::new(&mut m.color[3], 0.0..=1.0).text("See-through (alpha)"));
                        for (label, slot) in [("Colour picture", &mut m.texture), ("Bumps (normal map)", &mut m.normal_map), ("Rough/metal picture", &mut m.metal_rough_map), ("Glow picture", &mut m.emissive_map)] {
                            ui.horizontal(|ui| {
                                ui.label(label);
                                let mut s = slot.clone().unwrap_or_default();
                                if ui.add(egui::TextEdit::singleline(&mut s).hint_text("a .png or .jpg here").desired_width(160.0)).changed() {
                                    *slot = (!s.trim().is_empty()).then(|| s.trim().to_string());
                                }
                            });
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(pane.unsaved(), egui::Button::new("Save")).on_hover_text("Everything using it changes").clicked() {
                        if let Err(e) = pane.save() {
                            pane.message = e;
                        }
                    }
                    if ui.add_enabled(picked.is_some(), egui::Button::new("Use on the picked thing")).clicked() {
                        use_it = true;
                    }
                    if ui.add_enabled(picked.is_some(), egui::Button::new("Its own colours again")).clicked() {
                        stop_using = true;
                    }
                });
                if !pane.message.is_empty() {
                    ui.label(&pane.message);
                }
            });
        });
        if let Some(f) = pick {
            if pane.unsaved() {
                if let Err(e) = pane.save() {
                    pane.message = e;
                    return;
                }
            }
            pane.load(&f);
        }
        let file = pane.open.clone();
        if let (true, Some(e), Some(f)) = (use_it, picked, file) {
            if let Err(err) = self.materials.as_mut().map(|p| p.save()).unwrap_or(Ok(())) {
                self.note(err);
            }
            let rel = f.strip_prefix(&folder).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| f.to_string_lossy().into_owned());
            self.game.world.insert(e, UseMaterial { file: rel });
            self.changed();
        }
        if let (true, Some(e)) = (stop_using, picked) {
            self.game.world.remove::<UseMaterial>(e);
            if let Some(p) = self.game.world.get::<Primitive>(e).copied() {
                if let Some(m) = self.game.world.get_mut::<hearth_game::Model>(e) {
                    m.material = p.material();
                }
            }
            self.changed();
        }
    }
}
