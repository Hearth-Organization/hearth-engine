//! Lighting and look (HearthLightingPane), as approved: the level's look, changed live in the view (Live), with a
//! before and after split; exposure, colour temperature, fog (how far you can see), film grain, vignette, bloom,
//! ambient occlusion and shadows; the lights in the level (working, flickering, dead); looks to start from (four
//! built in, and any saved with Save as preset). Apply keeps the changes; closing without it puts the look back.

use std::path::{Path, PathBuf};

use hearth_game::{Environment, Lamp};
use serde::{Deserialize, Serialize};

use crate::look;
use crate::Editor;

/// A look: the settings this window changes, kept as a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub name: String,
    pub about: String,
    /// Exposure in stops (0: as lit).
    pub exposure: f32,
    /// Colour temperature in kelvin (6500: neutral).
    pub kelvin: f32,
    /// How far you can see through the fog in metres (0: no fog).
    pub fog: f32,
    pub fog_color: [f32; 3],
    pub grain: f32,
    pub vignette: f32,
    pub bloom: f32,
    pub ao: bool,
    pub shadows: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look { name: String::new(), about: String::new(), exposure: 0.0, kelvin: 6500.0, fog: 0.0, fog_color: [0.5, 0.5, 0.5], grain: 0.0, vignette: 0.0, bloom: 0.06, ao: true, shadows: true }
    }
}

/// Kelvin to the renderer's warmth (-1 cool .. 1 warm) and back.
pub fn warmth_of(kelvin: f32) -> f32 {
    ((6500.0 - kelvin) / 4500.0).clamp(-1.0, 1.0)
}

pub fn kelvin_of(warmth: f32) -> f32 {
    6500.0 - warmth.clamp(-1.0, 1.0) * 4500.0
}

/// Fog you can see this far through (metres) as the renderer's thickness: nearly everything hidden at that distance.
pub fn fog_density(see: f32) -> f32 {
    3.0 / see.max(1.0)
}

impl Look {
    /// The look of an environment.
    pub fn of(env: &Environment) -> Look {
        Look {
            name: String::new(),
            about: String::new(),
            exposure: env.exposure.max(1e-4).log2(),
            kelvin: kelvin_of(env.post.warmth),
            fog: env.fog.map(|f| 3.0 / f.density.max(1e-4)).unwrap_or(0.0),
            fog_color: env.fog.map(|f| f.color).unwrap_or([0.5; 3]),
            grain: env.post.grain,
            vignette: env.post.vignette,
            bloom: env.post.bloom,
            ao: env.post.ao > 0.0,
            shadows: env.shadows,
        }
    }

    /// Puts the look on an environment (the rest of it is kept).
    pub fn apply(&self, env: &mut Environment) {
        env.exposure = 2f32.powf(self.exposure);
        env.post.warmth = warmth_of(self.kelvin);
        env.post.grain = self.grain;
        env.post.vignette = self.vignette;
        env.post.bloom = self.bloom;
        env.post.ao = if self.ao { env.post.ao.max(1.0) } else { 0.0 };
        env.shadows = self.shadows;
        env.fog = if self.fog > 0.0 {
            let mut f = env.fog.unwrap_or(hearth_render::Fog { color: self.fog_color, density: 0.02, height_falloff: 0.0, base_height: 0.0, max: 1.0, sun_glow: 0.0 });
            f.density = fog_density(self.fog);
            f.color = self.fog_color;
            Some(f)
        } else {
            None
        };
    }

    /// The colour of its card's picture (top, bottom).
    pub fn swatch(&self) -> (egui::Color32, egui::Color32) {
        let w = warmth_of(self.kelvin);
        let light = (2f32.powf(self.exposure) * 0.5).clamp(0.05, 1.0);
        let (r, g, b) = (0.55 + 0.3 * w, 0.5 + 0.05 * w, 0.5 - 0.3 * w);
        let c = |v: f32| (v * light * 255.0).clamp(0.0, 255.0) as u8;
        (egui::Color32::from_rgb(c(r), c(g), c(b)), egui::Color32::from_rgb(c(r * 0.4), c(g * 0.4), c(b * 0.4)))
    }
}

/// The looks it comes with.
pub fn built_in() -> Vec<Look> {
    vec![
        Look { name: "Level 0".into(), about: "Humming yellow".into(), exposure: -0.4, kelvin: 3600.0, fog: 38.0, fog_color: [0.45, 0.4, 0.25], grain: 0.35, vignette: 0.4, bloom: 0.55, ao: true, shadows: false },
        Look { name: "Blackout".into(), about: "Lights dying".into(), exposure: -2.5, kelvin: 4200.0, fog: 14.0, fog_color: [0.05, 0.05, 0.05], grain: 0.6, vignette: 0.7, bloom: 0.3, ao: true, shadows: true },
        Look { name: "Foundation site".into(), about: "Cold white".into(), exposure: 0.2, kelvin: 7800.0, fog: 80.0, fog_color: [0.6, 0.65, 0.7], grain: 0.1, vignette: 0.2, bloom: 0.2, ao: true, shadows: true },
        Look { name: "Containment breach".into(), about: "Red alarm".into(), exposure: -1.0, kelvin: 2400.0, fog: 30.0, fog_color: [0.4, 0.05, 0.03], grain: 0.3, vignette: 0.5, bloom: 0.8, ao: true, shadows: true },
    ]
}

/// Where a project's own looks are kept.
pub fn looks_folder(project: &Path) -> PathBuf {
    project.join("looks")
}

/// The project's own looks (Save as preset).
pub fn saved_looks(project: &Path) -> Vec<Look> {
    let mut out: Vec<Look> = std::fs::read_dir(looks_folder(project))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".look.json"))
        .filter_map(|e| match hearth_save::load(&e.path()) {
            hearth_save::Loaded::Good(v) | hearth_save::Loaded::FromBackup(v) => serde_json::from_value(v).ok(),
            _ => None,
        })
        .collect();
    out.sort_by(|a: &Look, b| a.name.cmp(&b.name));
    out
}

pub fn save_look(project: &Path, look: &Look) -> Result<PathBuf, String> {
    let name: String = look.name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let path = looks_folder(project).join(format!("{}.look.json", name.trim_matches('-')));
    std::fs::create_dir_all(looks_folder(project)).map_err(|e| e.to_string())?;
    hearth_save::write_atomic(&path, serde_json::to_string_pretty(look).map_err(|e| e.to_string())?.as_bytes())?;
    Ok(path)
}

/// The level's lights: (working, flickering, dead).
pub fn lights(w: &hearth_world::World) -> (usize, usize, usize) {
    let (mut working, mut flickering, mut dead) = (0, 0, 0);
    for (e, l) in w.query::<Lamp>() {
        if l.intensity <= 0.0 {
            dead += 1;
        } else if w.has::<hearth_game::view::Flicker>(e) {
            flickering += 1;
        } else {
            working += 1;
        }
    }
    (working, flickering, dead)
}

pub struct LightingPane {
    /// The look when the window opened (put back unless Apply).
    pub original: Environment,
    pub look: Look,
    pub compare: bool,
    /// A picture of the view with the original look is wanted (taken in the next frame).
    pub want_before: bool,
    pub before: Option<egui::ColorImage>,
    pub before_tex: Option<egui::TextureHandle>,
    /// Where the before and after meet (0 to 1 across).
    pub split: f32,
    pub naming: Option<String>,
    pub said: Option<String>,
    pub applied: bool,
}

impl LightingPane {
    pub fn new(env: &Environment) -> LightingPane {
        LightingPane { original: *env, look: Look::of(env), compare: false, want_before: false, before: None, before_tex: None, split: 0.5, naming: None, said: None, applied: false }
    }
}

impl Editor {
    /// Takes the "before" picture for Lighting and look's before and after (the view with the look it opened with).
    pub(crate) fn lighting_before(&mut self, renderer: &mut hearth_render::Renderer) {
        let Some(original) = self.lighting.as_ref().filter(|p| p.want_before).map(|p| p.original) else { return };
        let now = self.game.world.resource::<Environment>().copied().unwrap_or_default();
        self.game.world.insert_resource(original);
        let _ = hearth_game::extract(&self.game.world, &mut self.scene);
        let shot = renderer.draw_offscreen(&self.scene).and_then(|_| renderer.read_rgba(renderer.picture()));
        self.game.world.insert_resource(now);
        if let Some(p) = &mut self.lighting {
            p.want_before = false;
            match shot {
                Ok(rgba) => p.before = Some(egui::ColorImage::from_rgba_unmultiplied([renderer.width as usize, renderer.height as usize], &rgba)),
                Err(e) => {
                    p.compare = false;
                    p.said = Some(format!("Couldn't take the before picture: {e}"));
                }
            }
        }
    }

    pub(crate) fn lighting_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.lighting.take() else { return };
        let mut close = false;
        let mut apply = false;
        let mut chosen: Option<Look> = None;
        let mut save_as: Option<String> = None;
        let project = crate::hub::project_of(&self.folder).unwrap_or_else(|| self.folder.clone());
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "This level".into());
        let (working, flickering, dead) = lights(&self.game.world);
        let preset = match self.settings.values.power.as_str() {
            "battery" => "Battery preset",
            "full" => "Full power preset",
            _ => "Balanced preset",
        };
        let looks: Vec<Look> = built_in().into_iter().chain(saved_looks(&project)).collect();
        if let Some(img) = pane.before.take() {
            pane.before_tex = Some(ui.ctx().load_texture("lighting before", img, egui::TextureOptions::LINEAR));
        }
        let view = self.view_texture.map(|(id, _)| id);
        let before_look = pane.look.clone();
        if crate::tabs::shown(ui.ctx(), "Lighting and look") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Lighting and look").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Lighting and look").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Lighting and look").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("{level} · applies to the whole level")).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).on_hover_text(if pane.applied { "Closes it" } else { "Puts the look back as it was (Apply keeps it)" }).clicked() {
                            close = true;
                        }
                        if ui.add(look::ember_button("Apply")).on_hover_text("Keeps this look for the level (Save keeps it in the file)").clicked() {
                            apply = true;
                        }
                        if ui.add(look::pill_button("Save as preset")).clicked() {
                            pane.naming = Some(String::new());
                        }
                        let b = if pane.compare { look::pill_button("Before / after").fill(look::PICKED) } else { look::pill_button("Before / after") };
                        if ui.add(b).clicked() {
                            pane.compare = !pane.compare;
                            pane.want_before = pane.compare;
                        }
                    });
                });
                if let Some(name) = &mut pane.naming {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("The preset's name").color(look::SOFT));
                        let r = ui.add(egui::TextEdit::singleline(name).hint_text("Basement, Night shift…").desired_width(240.0));
                        let ok = ui.add_enabled(!name.trim().is_empty(), look::pill_button("Save")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty());
                        if ok {
                            save_as = Some(name.trim().to_string());
                        }
                        if ui.add(look::pill_button("Cancel")).clicked() {
                            save_as = Some(String::new());
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let wide = look::beside(ui.available_width(), 380.0, ui.spacing().item_spacing.x).max(480.0);
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(wide);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Viewport").color(look::TEXT).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let _ = look::chip(ui, "Live", look::GOOD_TEXT);
                            });
                        });
                        let h = wide * 0.54;
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(wide, h), egui::Sense::click_and_drag());
                        let p = ui.painter_at(r);
                        p.rect_filled(r, egui::CornerRadius::same(8), look::BACK);
                        let full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        match view {
                            Some(id) => {
                                p.image(id, r, full, egui::Color32::WHITE);
                            }
                            None => {
                                p.text(r.center(), egui::Align2::CENTER_CENTER, "Starting the view…", egui::FontId::proportional(14.0), look::DIM);
                            }
                        }
                        if pane.compare {
                            let x = r.left() + r.width() * pane.split;
                            if let Some(t) = &pane.before_tex {
                                let left = egui::Rect::from_min_max(r.min, egui::pos2(x, r.bottom()));
                                p.image(t.id(), left, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(pane.split, 1.0)), egui::Color32::WHITE);
                            }
                            p.line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom())], egui::Stroke::new(2.0, look::EMBER));
                            let tag = |at: egui::Pos2, words: &str, fill: egui::Color32, text: egui::Color32| {
                                let g = p.layout_no_wrap(words.to_string(), egui::FontId::proportional(12.0), text);
                                let back = egui::Rect::from_center_size(at, g.size() + egui::vec2(18.0, 8.0));
                                p.rect_filled(back, egui::CornerRadius::same(10), fill);
                                p.galley(back.min + egui::vec2(9.0, 4.0), g, text);
                            };
                            tag(egui::pos2(x - 34.0, r.top() + 22.0), "Before", egui::Color32::from_rgba_unmultiplied(0x12, 0x10, 0x0E, 220), look::TEXT);
                            tag(egui::pos2(x + 32.0, r.top() + 22.0), "After", look::EMBER, look::ON_EMBER);
                            if resp.dragged() {
                                if let Some(at) = resp.interact_pointer_pos() {
                                    pane.split = ((at.x - r.left()) / r.width()).clamp(0.02, 0.98);
                                }
                            }
                        }
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("Looks").color(look::TEXT).strong());
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            let w = ((wide - 3.0 * 10.0) / 4.0).max(120.0);
                            for l in &looks {
                                let on = l.name == pane.look.name;
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 120.0), egui::Sense::click());
                                let p = ui.painter();
                                p.rect_filled(r, egui::CornerRadius::same(12), look::CARD);
                                let (top, bottom) = l.swatch();
                                let pic = egui::Rect::from_min_size(r.min, egui::vec2(r.width(), 70.0));
                                let mut mesh = egui::Mesh::default();
                                mesh.colored_vertex(pic.left_top(), top);
                                mesh.colored_vertex(pic.right_top(), top);
                                mesh.colored_vertex(pic.right_bottom(), bottom);
                                mesh.colored_vertex(pic.left_bottom(), bottom);
                                mesh.add_triangle(0, 1, 2);
                                mesh.add_triangle(0, 2, 3);
                                p.add(mesh);
                                p.text(egui::pos2(r.left() + 12.0, r.top() + 86.0), egui::Align2::LEFT_CENTER, &l.name, egui::FontId::proportional(14.0), look::TEXT);
                                p.text(egui::pos2(r.left() + 12.0, r.top() + 104.0), egui::Align2::LEFT_CENTER, &l.about, egui::FontId::proportional(11.5), look::DIM);
                                p.rect_stroke(r, egui::CornerRadius::same(12), egui::Stroke::new(1.0, if on { look::EMBER } else { look::LINE }), egui::StrokeKind::Inside);
                                if resp.on_hover_text("Start from this look").clicked() {
                                    chosen = Some(l.clone());
                                }
                            }
                        });
                    }));
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(380.0);
                        ui.set_min_height(760.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Look settings").color(look::TEXT).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(preset).color(look::DIM));
                            });
                        });
                        let row = |ui: &mut egui::Ui, name: &str, about: &str, control: &mut dyn FnMut(&mut egui::Ui)| {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.set_min_height(40.0);
                                ui.vertical(|ui| {
                                    ui.set_width(150.0);
                                    ui.label(egui::RichText::new(name).color(look::TEXT));
                                    if !about.is_empty() {
                                        ui.label(egui::RichText::new(about).color(look::DIM).small());
                                    }
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| control(ui));
                            });
                        };
                        let l = &mut pane.look;
                        row(ui, "Exposure", "Overall brightness", &mut |ui| {
                            ui.add(egui::Slider::new(&mut l.exposure, -4.0..=4.0).fixed_decimals(1));
                        });
                        let warm = if l.kelvin < 4500.0 { "Warm, yellow" } else if l.kelvin > 7500.0 { "Cold, blue" } else { "Neutral" };
                        row(ui, "Colour temperature", warm, &mut |ui| {
                            ui.add(egui::Slider::new(&mut l.kelvin, 2000.0..=11000.0).step_by(100.0).suffix("K").fixed_decimals(0));
                        });
                        row(ui, "Fog", "How far you can see (0: no fog)", &mut |ui| {
                            ui.add(egui::Slider::new(&mut l.fog, 0.0..=200.0).suffix(" m").fixed_decimals(0));
                        });
                        row(ui, "Film grain", "", &mut |ui| {
                            ui.add(egui::Slider::new(&mut l.grain, 0.0..=1.0).fixed_decimals(2));
                        });
                        row(ui, "Vignette", "", &mut |ui| {
                            ui.add(egui::Slider::new(&mut l.vignette, 0.0..=1.0).fixed_decimals(2));
                        });
                        row(ui, "Bloom on lights", "", &mut |ui| {
                            ui.add(egui::Slider::new(&mut l.bloom, 0.0..=1.5).fixed_decimals(2));
                        });
                        row(ui, "Ambient occlusion", "Dark corners", &mut |ui| {
                            let _ = crate::package_pane::toggle(ui, &mut l.ao);
                        });
                        row(ui, "Shadows", "Sharp shadows from the sun and nearby lights", &mut |ui| {
                            let _ = crate::package_pane::toggle(ui, &mut l.shadows);
                        });
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new("Lights in this level").color(look::TEXT).strong());
                        ui.horizontal(|ui| {
                            let _ = look::chip(ui, &format!("{working} working"), look::GOOD_TEXT);
                            let _ = look::chip(ui, &format!("{flickering} flickering"), egui::Color32::from_rgb(0xF0, 0xC0, 0x6A));
                            let _ = look::chip(ui, &format!("{dead} dead"), look::BAD);
                        });
                        ui.label(egui::RichText::new("Dead and flickering lights follow the Level Generator settings.").color(look::DIM));
                        if let Some(s) = &pane.said {
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new(s).color(look::DIM).small());
                        }
                    }));
                });
            });
        }
        if let Some(l) = chosen {
            pane.look = l;
        }
        if let Some(name) = save_as {
            pane.naming = None;
            if !name.is_empty() {
                let mut l = pane.look.clone();
                l.name = name;
                l.about = "Saved look".into();
                pane.said = Some(match save_look(&project, &l) {
                    Ok(p) => {
                        pane.look.name = l.name.clone();
                        format!("Saved {}", p.display())
                    }
                    Err(e) => format!("Couldn't save the preset: {e}"),
                });
            }
        }
        // Live: the view shows the look as it's changed.
        if pane.look != before_look {
            let mut env = self.game.world.resource::<Environment>().copied().unwrap_or_default();
            pane.look.apply(&mut env);
            self.game.world.insert_resource(env);
        }
        if apply {
            if let Some(env) = self.game.world.resource::<Environment>().copied() {
                pane.original = env;
            }
            pane.applied = true;
            self.unsaved = true;
            self.note(format!("the {} look is the level's now (Save keeps it)", if pane.look.name.is_empty() { "new" } else { pane.look.name.as_str() }));
        }
        if close {
            if !pane.applied || pane.look != Look::of(&pane.original) {
                let original = pane.original;
                self.game.world.insert_resource(original);
            }
        } else {
            self.lighting = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_goes_on_the_level_and_comes_back_the_same() {
        assert_eq!(warmth_of(6500.0), 0.0);
        assert!((kelvin_of(warmth_of(3600.0)) - 3600.0).abs() < 0.5);
        let level0 = built_in()[0].clone();
        let mut env = Environment::default();
        level0.apply(&mut env);
        assert!(env.post.warmth > 0.5 && !env.shadows && env.fog.is_some());
        let back = Look::of(&env);
        assert!((back.exposure - level0.exposure).abs() < 1e-3 && (back.kelvin - level0.kelvin).abs() < 1.0 && (back.fog - level0.fog).abs() < 0.1);
        assert_eq!((back.grain, back.vignette, back.bloom, back.ao, back.shadows), (level0.grain, level0.vignette, level0.bloom, level0.ao, level0.shadows));
        let dir = std::env::temp_dir().join(format!("hearth-looks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mine = Look { name: "Night shift".into(), ..level0 };
        save_look(&dir, &mine).unwrap();
        assert_eq!(saved_looks(&dir), vec![mine]);
        let _ = std::fs::remove_dir_all(&dir);
        // A flickering lamp: mostly on, with dips, the same every time.
        let k: Vec<f32> = (0..400).map(|i| hearth_game::view::flicker_at(7, 2.0, 0.8, i as f64 * 0.05)).collect();
        assert!(k.iter().filter(|v| **v < 1.0).count() > 10 && k.iter().filter(|v| **v == 1.0).count() > 200);
        assert_eq!(k, (0..400).map(|i| hearth_game::view::flicker_at(7, 2.0, 0.8, i as f64 * 0.05)).collect::<Vec<f32>>());
    }
}
