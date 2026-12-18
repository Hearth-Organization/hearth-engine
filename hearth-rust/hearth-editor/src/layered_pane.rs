//! Layered materials (Substrate's idea of slabs): a material made of whole materials stacked and mixed. On the left
//! the project's `.layered.json` files and New from an example; in the middle the slabs, base first (each a material
//! of its own: its kind, colour, metal, rough, picture) with where it goes (everywhere, as a clear coat, where a
//! picture says, in patches, along the surface); on the right what it works out to (its colour and rough/metal
//! pictures, a lit ball, how much each slab shows) and the pictures' size (the laptop's cheap path), and Save.

use std::path::{Path, PathBuf};

use hearth_game::layered::{Baked, LayeredMaterial, Mix, Slab};
use hearth_game::materials::MaterialFile;

use crate::look;
use crate::Editor;

/// The Layered materials tab.
pub struct LayeredPane {
    pub folder: PathBuf,
    pub file: Option<PathBuf>,
    pub name: String,
    pub layered: LayeredMaterial,
    pub baked: Option<Result<Baked, String>>,
    pub said: Option<Result<String, String>>,
    textures: Option<(egui::TextureHandle, egui::TextureHandle, egui::TextureHandle)>,
}

/// The project's layered materials.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(folder).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".layered.json")).collect()).unwrap_or_default();
    out.sort();
    out
}

/// A ball lit from the top left with the baked pictures wrapped round it (size × size, RGBA).
pub fn ball(b: &Baked, size: usize) -> Vec<u8> {
    let mut px = vec![0u8; size * size * 4];
    let light = glam::Vec3::new(-0.5, 0.6, 0.65).normalize();
    let half = (light + glam::Vec3::Z).normalize();
    let n_px = b.size as usize;
    for y in 0..size {
        for x in 0..size {
            let i = (y * size + x) * 4;
            let u = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let v = 1.0 - (y as f32 + 0.5) / size as f32 * 2.0;
            let rr = u * u + v * v;
            let mut c = glam::Vec3::splat(0.18);
            if rr <= 1.0 {
                let n = glam::Vec3::new(u, v, (1.0 - rr).sqrt());
                // Round the ball: longitude and latitude into the pictures.
                let tu = (n.x.atan2(n.z) / std::f32::consts::TAU + 0.5).fract();
                let tv = 0.5 - n.y.asin() / std::f32::consts::PI;
                let (sx, sy) = (((tu * n_px as f32) as usize).min(n_px - 1), ((tv * n_px as f32) as usize).min(n_px - 1));
                let k = (sy * n_px + sx) * 4;
                let lin = |c: u8| (c as f32 / 255.0).powf(2.2);
                let base = glam::Vec3::new(lin(b.color[k]), lin(b.color[k + 1]), lin(b.color[k + 2]));
                let rough = (b.metal_rough[k + 1] as f32 / 255.0).clamp(0.04, 1.0);
                let metal = b.metal_rough[k + 2] as f32 / 255.0;
                let shine = 2.0 / (rough * rough) - 2.0;
                let diffuse = n.dot(light).max(0.0);
                let spec = n.dot(half).max(0.0).powf(shine) * (shine + 8.0) / 8.0 * (0.04 + 0.96 * metal);
                let coat = b.file.clear_coat * n.dot(half).max(0.0).powf(120.0) * 2.0;
                let tint = base.lerp(glam::Vec3::ONE, 1.0 - metal);
                c = base * (1.0 - metal) * (diffuse + 0.15) + tint * spec + glam::Vec3::splat(coat) + base * metal * 0.35;
            }
            let g = c.clamp(glam::Vec3::ZERO, glam::Vec3::ONE).powf(1.0 / 2.2);
            px[i..i + 4].copy_from_slice(&[(g.x * 255.0) as u8, (g.y * 255.0) as u8, (g.z * 255.0) as u8, 255]);
        }
    }
    px
}

impl LayeredPane {
    pub fn new(project: &Path) -> LayeredPane {
        let (name, layered) = LayeredMaterial::examples().remove(0);
        let mut p = LayeredPane { folder: project.join("Materials"), file: None, name: name.to_string(), layered, baked: None, said: None, textures: None };
        p.bake();
        p
    }

    pub fn bake(&mut self) {
        let mut notes = Vec::new();
        let r = self.layered.bake(&self.folder, &mut notes);
        self.baked = Some(match (r, notes.first()) {
            (Ok(b), None) => Ok(b),
            (Ok(_), Some(n)) => Err(n.clone()),
            (Err(e), _) => Err(e),
        });
        self.textures = None;
    }

    pub fn save(&mut self) -> Result<PathBuf, String> {
        let path = self.file.clone().unwrap_or_else(|| {
            let stem: String = self.name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
            self.folder.join(format!("{}.layered.json", stem.trim_matches('-')))
        });
        self.layered.save(&path)?;
        self.file = Some(path.clone());
        Ok(path)
    }
}

fn slab_card(ui: &mut egui::Ui, k: usize, s: &mut Slab) -> (bool, Option<&'static str>) {
    let mut ch = false;
    let mut action = None;
    look::card().show(ui, |ui| {
        ui.set_width(ui.available_width().max(1.0));
        ui.horizontal(|ui| {
            ch |= ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(160.0)).changed();
            ui.label(egui::RichText::new(if k == 0 { "the base" } else { "on top" }).color(look::DIM));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if k > 0 && ui.small_button("Remove").clicked() {
                    action = Some("remove");
                }
                if k > 1 && ui.small_button("Lower").on_hover_text("Under the slab before it (nearer the base)").clicked() {
                    action = Some("up");
                }
            });
        });
        let m: &mut MaterialFile = &mut s.material;
        ui.horizontal(|ui| {
            ch |= ui.color_edit_button_rgba_unmultiplied(&mut m.color).changed();
            ch |= crate::finished(&ui.add(egui::Slider::new(&mut m.metallic, 0.0..=1.0).text("Metal")));
            ch |= crate::finished(&ui.add(egui::Slider::new(&mut m.roughness, 0.0..=1.0).text("Rough")));
        });
        if k == 0 {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Kind").color(look::DIM));
                egui::ComboBox::from_id_salt("layered kind").selected_text(m.kind.clone()).show_ui(ui, |ui| {
                    for kind in hearth_render::MaterialKind::ALL {
                        if ui.selectable_label(m.kind == kind.name(), kind.name()).clicked() {
                            m.kind = kind.name().to_string();
                            ch = true;
                        }
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Picture").color(look::DIM));
            let mut text = m.texture.clone().unwrap_or_default();
            if ui.add(egui::TextEdit::singleline(&mut text).hint_text("colour picture (optional)").desired_width(220.0)).lost_focus() {
                m.texture = (!text.trim().is_empty()).then(|| text.trim().to_string());
                ch = true;
            }
        });
        if k > 0 {
            let which = match s.mix {
                Mix::Coat { clear: false, .. } => 0,
                Mix::Coat { clear: true, .. } => 1,
                Mix::Picture { .. } => 2,
                Mix::Patches { .. } => 3,
                Mix::Along { .. } => 4,
            };
            let mut pick = which;
            ui.horizontal(|ui| {
                for (n, label) in ["Everywhere", "Clear coat", "Where a picture says", "In patches", "Along the surface"].iter().enumerate() {
                    ui.selectable_value(&mut pick, n, *label);
                }
            });
            if pick != which {
                s.mix = match pick {
                    0 => Mix::Coat { cover: 0.5, clear: false },
                    1 => Mix::Coat { cover: 0.8, clear: true },
                    2 => Mix::Picture { file: String::new(), invert: false },
                    3 => Mix::Patches { scale: 4.0, amount: 0.3, softness: 0.15, seed: k as u32 * 17 },
                    _ => Mix::Along { from: 0.7, to: 1.0 },
                };
                ch = true;
            }
            match &mut s.mix {
                Mix::Coat { cover, .. } => ch |= crate::finished(&ui.add(egui::Slider::new(cover, 0.0..=1.0).text("Covers"))),
                Mix::Picture { file, invert } => {
                    ui.horizontal(|ui| {
                        ch |= ui.add(egui::TextEdit::singleline(file).hint_text("mask picture (white: this slab)").desired_width(220.0)).lost_focus();
                        ch |= ui.checkbox(invert, "Black instead").changed();
                    });
                }
                Mix::Patches { scale, amount, softness, seed } => {
                    ch |= crate::finished(&ui.add(egui::Slider::new(amount, 0.0..=1.0).text("How much")));
                    ch |= crate::finished(&ui.add(egui::Slider::new(scale, 1.0..=16.0).step_by(1.0).text("Patches across")));
                    ch |= crate::finished(&ui.add(egui::Slider::new(softness, 0.01..=1.0).text("Soft edges")));
                    if ui.small_button("Other patches").clicked() {
                        *seed = seed.wrapping_add(1);
                        ch = true;
                    }
                }
                Mix::Along { from, to } => {
                    ch |= crate::finished(&ui.add(egui::Slider::new(from, 0.0..=1.0).text("Starts")));
                    ch |= crate::finished(&ui.add(egui::Slider::new(to, 0.0..=1.0).text("Full by")));
                }
            }
        }
    });
    (ch, action)
}

impl Editor {
    pub(crate) fn layered_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.layered.take() else { return };
        let mut close = false;
        let mut changed = false;
        if crate::tabs::shown(ui.ctx(), "Layered materials") {
            if pane.textures.is_none() {
                if let Some(Ok(b)) = &pane.baked {
                    let s = b.size as usize;
                    let ctx = ui.ctx();
                    let c = ctx.load_texture("layered colour", egui::ColorImage::from_rgba_unmultiplied([s, s], &b.color), egui::TextureOptions::LINEAR);
                    let m = ctx.load_texture("layered rough metal", egui::ColorImage::from_rgba_unmultiplied([s, s], &b.metal_rough), egui::TextureOptions::LINEAR);
                    let lit = ctx.load_texture("layered ball", egui::ColorImage::from_rgba_unmultiplied([220, 220], &ball(b, 220)), egui::TextureOptions::LINEAR);
                    pane.textures = Some((c, m, lit));
                }
            }
            crate::tabs::place(ui.ctx(), egui::Window::new("Layered materials").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Layered materials").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Layered materials").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("{} · {}", pane.name, pane.file.as_ref().map(|f| f.display().to_string()).unwrap_or_else(|| "not saved yet".into()))).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add(look::ember_button("Save")).on_hover_text("Things use it like any material file").clicked() {
                            pane.said = Some(pane.save().map(|p| format!("Saved {}", p.display())));
                        }
                    });
                });
                match &pane.said {
                    Some(Ok(s)) => {
                        let _ = look::chip(ui, s, look::GOOD);
                    }
                    Some(Err(e)) => {
                        ui.colored_label(look::BAD, e);
                    }
                    None => {}
                }
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(220.0);
                            ui.set_min_height(700.0);
                            ui.label(look::heading("This game's", 14.0));
                            let files = list(&pane.folder);
                            if files.is_empty() {
                                ui.label(egui::RichText::new("None saved yet").color(look::DIM));
                            }
                            for f in files {
                                let n = f.file_name().map(|n| n.to_string_lossy().trim_end_matches(".layered.json").to_string()).unwrap_or_default();
                                if ui.selectable_label(pane.file.as_ref() == Some(&f), &n).clicked() {
                                    match LayeredMaterial::load(&f) {
                                        Ok(l) => {
                                            pane.layered = l;
                                            pane.name = n;
                                            pane.file = Some(f);
                                            changed = true;
                                        }
                                        Err(e) => pane.said = Some(Err(e)),
                                    }
                                }
                            }
                            ui.separator();
                            ui.label(look::heading("New from", 14.0));
                            for (n, l) in LayeredMaterial::examples() {
                                if ui.selectable_label(false, n).clicked() {
                                    pane.layered = l;
                                    pane.name = n.to_string();
                                    pane.file = None;
                                    changed = true;
                                }
                            }
                        });
                    });
                    let wide = (ui.available_width() - 520.0).max(460.0);
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(wide);
                            ui.label(look::heading("Slabs (the base first; each after goes on top)", 15.0));
                            egui::ScrollArea::vertical().id_salt("slabs").max_height(700.0).show(ui, |ui| {
                                let mut act: Option<(usize, &'static str)> = None;
                                for (k, s) in pane.layered.slabs.iter_mut().enumerate() {
                                    ui.push_id(("slab", k), |ui| {
                                        let (ch, a) = slab_card(ui, k, s);
                                        changed |= ch;
                                        if let Some(a) = a {
                                            act = Some((k, a));
                                        }
                                    });
                                    ui.add_space(6.0);
                                }
                                match act {
                                    Some((k, "remove")) => {
                                        pane.layered.slabs.remove(k);
                                        changed = true;
                                    }
                                    Some((k, "up")) => {
                                        pane.layered.slabs.swap(k, k - 1);
                                        changed = true;
                                    }
                                    _ => {}
                                }
                                if ui.add(look::pill_button("Add a slab")).clicked() {
                                    let n = pane.layered.slabs.len();
                                    pane.layered.slabs.push(Slab { name: format!("Slab {}", n + 1), material: MaterialFile::default(), mix: Mix::Patches { scale: 4.0, amount: 0.3, softness: 0.15, seed: n as u32 * 17 } });
                                    changed = true;
                                }
                            });
                        });
                    });
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(470.0);
                            ui.set_min_height(700.0);
                            ui.label(look::heading("What it works out to", 15.0));
                            match (&pane.baked, &pane.textures) {
                                (Some(Ok(b)), Some((c, m, lit))) => {
                                    ui.horizontal(|ui| {
                                        ui.add(egui::Image::new(egui::load::SizedTexture::new(lit.id(), egui::vec2(220.0, 220.0))));
                                        ui.vertical(|ui| {
                                            ui.add(egui::Image::new(egui::load::SizedTexture::new(c.id(), egui::vec2(105.0, 105.0))));
                                            ui.label(egui::RichText::new("colour").color(look::DIM).small());
                                            ui.add(egui::Image::new(egui::load::SizedTexture::new(m.id(), egui::vec2(105.0, 105.0))));
                                            ui.label(egui::RichText::new("rough (green), metal (blue)").color(look::DIM).small());
                                        });
                                    });
                                    for (k, s) in pane.layered.slabs.iter().enumerate() {
                                        let share = b.shares.get(k).copied().unwrap_or(0.0);
                                        ui.horizontal(|ui| {
                                            ui.add_sized([140.0, 18.0], egui::Label::new(egui::RichText::new(&s.name).color(look::SOFT)));
                                            ui.add(egui::ProgressBar::new(share).desired_width(220.0).text(format!("{:.0}% shows", share * 100.0)));
                                        });
                                    }
                                    if b.file.clear_coat > 0.0 {
                                        ui.label(egui::RichText::new(format!("Clear coat {:.0}%", b.file.clear_coat * 100.0)).color(look::SOFT));
                                    }
                                    ui.label(egui::RichText::new(format!("Drawn as one {} material: no slower than any other", b.file.kind)).color(look::DIM));
                                }
                                (Some(Err(e)), _) => {
                                    ui.colored_label(look::BAD, e);
                                }
                                _ => {}
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Pictures' size").color(look::DIM));
                                for s in [128u32, 256, 512, 1024] {
                                    if ui.selectable_label(pane.layered.size == s, s.to_string()).clicked() && pane.layered.size != s {
                                        pane.layered.size = s;
                                        changed = true;
                                    }
                                }
                            });
                            ui.label(egui::RichText::new("128 for the laptop's Low, 1024 for the 5070's High").color(look::FAINT).small());
                        });
                    });
                });
            });
        }
        if changed {
            pane.bake();
        }
        if !close {
            self.layered = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layered_material_saves_into_the_projects_materials_and_the_ball_is_drawn() {
        let dir = std::env::temp_dir().join(format!("hearth-layered-pane-{}", std::process::id()));
        let mut p = LayeredPane::new(&dir);
        assert!(matches!(p.baked, Some(Ok(_))));
        let saved = p.save().unwrap();
        assert_eq!(saved, dir.join("Materials/rusty-paint.layered.json"));
        assert_eq!(list(&p.folder), vec![saved]);
        let Some(Ok(b)) = &p.baked else { unreachable!() };
        let px = ball(b, 64);
        assert_eq!(px.len(), 64 * 64 * 4);
        assert_ne!(&px[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 3], &px[0..3], "the ball shows over the backdrop");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
