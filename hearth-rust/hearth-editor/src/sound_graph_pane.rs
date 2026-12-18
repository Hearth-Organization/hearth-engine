//! Sound graphs (the MetaSounds idea): sounds built from wired nodes, made while they play. On the left, the
//! project's `.hsound` files and New from a template (engine hum, laser, wind, footstep); in the middle the graph:
//! drag the nodes, pick one; on the right the picked node's settings and wires, the game's parameters to try (the
//! engine's rpm), the waveform, how much work it is for the laptop, Play and Stop, and Save (`.hsound`) or Save as
//! a `.wav`.

use std::path::{Path, PathBuf};

use hearth_audio::graph::{render, templates, write_wav, FilterKind, GraphHandle, In, Node, SoundGraph, Wave};
use kira::backend::cpal::CpalBackend;

use crate::look;
use crate::Editor;

/// New nodes, as they start.
pub fn new_nodes() -> Vec<Node> {
    vec![
        Node::Param { name: "value".into(), default: 0.5, min: 0.0, max: 1.0 },
        Node::Oscillator { wave: Wave::Sine, freq: In::Value(220.0), amp: In::Value(0.5) },
        Node::Noise { amp: In::Value(0.3), pink: false },
        Node::Envelope { attack: 0.01, decay: 0.2, sustain: 0.6, hold: 0.5, release: 0.3 },
        Node::Filter { filter: FilterKind::LowPass, input: In::Value(0.0), cutoff: In::Value(1000.0), q: 0.707 },
        Node::Gain { input: In::Value(0.0), gain: In::Value(1.0) },
        Node::Mix { a: In::Value(0.0), b: In::Value(0.0), c: In::Value(0.0) },
        Node::Delay { input: In::Value(0.0), time: 0.25, feedback: 0.3, mix: 0.3 },
        Node::Drive { input: In::Value(0.0), amount: In::Value(2.0) },
        Node::Range { input: In::Value(0.0), from: [0.0, 1.0], to: [0.0, 1.0] },
    ]
}

/// The Sound graphs tab.
pub struct SoundGraphPane {
    pub folder: PathBuf,
    /// The file open (None: not saved yet).
    pub file: Option<PathBuf>,
    pub graph: SoundGraph,
    pub picked: usize,
    /// Values tried for the parameters.
    pub tries: Vec<(String, f32)>,
    /// The preview's samples (made again after a change).
    pub wave: Vec<f32>,
    pub said: Option<Result<String, String>>,
    player: Option<Result<kira::AudioManager<CpalBackend>, String>>,
    playing: Option<GraphHandle>,
    dragging: Option<usize>,
}

/// The project's sound graphs.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(folder).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "hsound")).collect()).unwrap_or_default();
    out.sort();
    out
}

impl SoundGraphPane {
    pub fn new(project: &Path) -> SoundGraphPane {
        let folder = project.join("Sounds").join("Graphs");
        let mut p = SoundGraphPane { folder, file: None, graph: templates().remove(0), picked: 0, tries: Vec::new(), wave: Vec::new(), said: None, player: None, playing: None, dragging: None };
        p.refresh();
        p
    }

    /// The parameters to try and the preview, after a change.
    pub fn refresh(&mut self) {
        let params = self.graph.params();
        self.tries.retain(|(n, _)| params.iter().any(|(p, _)| p == n));
        for (n, v) in params {
            if !self.tries.iter().any(|(t, _)| *t == n) {
                self.tries.push((n, v));
            }
        }
        // The preview uses the tried values as the parameters' defaults.
        let mut g = self.graph.clone();
        for p in &mut g.nodes {
            if let Node::Param { name, default, .. } = &mut p.node {
                if let Some((_, v)) = self.tries.iter().find(|(n, _)| n == name) {
                    *default = *v;
                }
            }
        }
        self.wave = render(&g, 12_000, 1.5).unwrap_or_default();
        if let Some(h) = &self.playing {
            for (n, v) in &self.tries {
                h.set(n, *v);
            }
        }
    }

    pub fn open(&mut self, path: &Path) {
        match SoundGraph::load(path) {
            Ok(g) => {
                self.graph = g;
                self.file = Some(path.to_path_buf());
                self.picked = 0;
                self.refresh();
            }
            Err(e) => self.said = Some(Err(e)),
        }
    }

    /// Saves the graph (as `<name>.hsound` in the project's Sounds/Graphs the first time).
    pub fn save(&mut self) -> Result<PathBuf, String> {
        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                let stem: String = self.graph.name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
                self.folder.join(format!("{}.hsound", if stem.trim_matches('-').is_empty() { "sound".to_string() } else { stem.trim_matches('-').to_string() }))
            }
        };
        self.graph.save(&path)?;
        self.file = Some(path.clone());
        Ok(path)
    }

    pub fn play(&mut self) -> Result<(), String> {
        let player = self.player.get_or_insert_with(|| kira::AudioManager::<CpalBackend>::new(kira::AudioManagerSettings::default()).map_err(|_| "no sound device here (nothing to play it on)".to_string()));
        let m = player.as_mut().map_err(|e| e.clone())?;
        let h = m.play(hearth_audio::graph::GraphSoundData(self.graph.clone())).map_err(|e| format!("it wouldn't play: {e:?}"))?;
        for (n, v) in &self.tries {
            h.set(n, *v);
        }
        self.playing = Some(h);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(h) = self.playing.take() {
            h.stop();
        }
    }
}

fn input_row(ui: &mut egui::Ui, salt: (usize, &str), name: &str, i: &mut In, names: &[String], me: usize) -> bool {
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.add_sized([70.0, 20.0], egui::Label::new(egui::RichText::new(name).color(look::DIM)));
        let shown = match i {
            In::Value(v) => format!("{v:.3}"),
            In::Node(k) => names.get(*k).cloned().unwrap_or_else(|| "(gone)".into()),
        };
        egui::ComboBox::from_id_salt(salt).selected_text(shown).show_ui(ui, |ui| {
            if ui.selectable_label(matches!(i, In::Value(_)), "A value").clicked() && !matches!(i, In::Value(_)) {
                *i = In::Value(0.0);
                ch = true;
            }
            for (k, n) in names.iter().enumerate() {
                if k != me && ui.selectable_label(*i == In::Node(k), n).clicked() {
                    *i = In::Node(k);
                    ch = true;
                }
            }
        });
        if let In::Value(v) = i {
            ch |= crate::finished(&ui.add(egui::DragValue::new(v).speed(0.01)));
        }
    });
    ch
}

fn node_settings(ui: &mut egui::Ui, node: &mut Node) -> bool {
    let mut ch = false;
    let num = |ui: &mut egui::Ui, label: &str, v: &mut f32, speed: f64| -> bool {
        let mut c = false;
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 20.0], egui::Label::new(egui::RichText::new(label).color(look::DIM)));
            c = crate::finished(&ui.add(egui::DragValue::new(v).speed(speed)));
        });
        c
    };
    match node {
        Node::Param { name, default, min, max } => {
            ch |= ui.text_edit_singleline(name).changed();
            ch |= num(ui, "Starts at", default, 0.01);
            ch |= num(ui, "Lowest", min, 0.01);
            ch |= num(ui, "Highest", max, 0.01);
        }
        Node::Oscillator { wave, .. } => {
            ui.horizontal(|ui| {
                for (w, n) in [(Wave::Sine, "Sine"), (Wave::Saw, "Saw"), (Wave::Square, "Square"), (Wave::Triangle, "Triangle")] {
                    ch |= ui.selectable_value(wave, w, n).changed();
                }
            });
        }
        Node::Noise { pink, .. } => ch |= ui.checkbox(pink, "Pink (rumble) rather than white (hiss)").changed(),
        Node::Envelope { attack, decay, sustain, hold, release } => {
            ch |= num(ui, "Attack (s)", attack, 0.005);
            ch |= num(ui, "Decay (s)", decay, 0.005);
            ch |= num(ui, "Sustain", sustain, 0.01);
            ch |= num(ui, "Held for (s)", hold, 0.01);
            ch |= num(ui, "Release (s)", release, 0.01);
        }
        Node::Filter { filter, q, .. } => {
            ui.horizontal(|ui| {
                for (f, n) in [(FilterKind::LowPass, "Low pass"), (FilterKind::HighPass, "High pass"), (FilterKind::BandPass, "Band pass")] {
                    ch |= ui.selectable_value(filter, f, n).changed();
                }
            });
            ch |= num(ui, "Resonance", q, 0.01);
        }
        Node::Delay { time, feedback, mix, .. } => {
            ch |= num(ui, "Time (s)", time, 0.005);
            ch |= num(ui, "Feedback", feedback, 0.01);
            ch |= num(ui, "Mix", mix, 0.01);
        }
        Node::Range { from, to, .. } => {
            ch |= num(ui, "From low", &mut from[0], 0.1);
            ch |= num(ui, "From high", &mut from[1], 0.1);
            ch |= num(ui, "To low", &mut to[0], 0.1);
            ch |= num(ui, "To high", &mut to[1], 0.1);
        }
        Node::Gain { .. } | Node::Mix { .. } | Node::Drive { .. } => {}
    }
    ch
}

fn waveform(ui: &mut egui::Ui, s: &[f32], size: egui::Vec2) {
    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, egui::CornerRadius::same(8), look::BACK);
    if s.is_empty() {
        p.text(r.center(), egui::Align2::CENTER_CENTER, "Nothing to hear yet", egui::FontId::proportional(13.0), look::DIM);
        return;
    }
    let cols = r.width().max(1.0) as usize;
    let per = (s.len() as f32 / cols as f32).max(1.0);
    for x in 0..cols {
        let a = (x as f32 * per) as usize;
        let b = (((x + 1) as f32 * per) as usize).min(s.len());
        if a >= b {
            continue;
        }
        let (lo, hi) = s[a..b].iter().fold((0.0f32, 0.0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let y = |v: f32| r.center().y - v * r.height() * 0.45;
        let px = r.left() + x as f32;
        p.line_segment([egui::pos2(px, y(hi)), egui::pos2(px, y(lo))], egui::Stroke::new(1.0, look::EMBER));
    }
}

impl Editor {
    pub(crate) fn sound_graph_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.sound_graph.take() else { return };
        let mut close = false;
        let mut changed = false;
        if crate::tabs::shown(ui.ctx(), "Sound graphs") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Sound graphs").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Sound graphs").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Sound graphs").color(look::TEXT).strong());
                        ui.label(egui::RichText::new(format!("{} · {}", pane.graph.name, pane.file.as_ref().map(|f| f.display().to_string()).unwrap_or_else(|| "not saved yet".into()))).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add(look::pill_button("Save as .wav")).on_hover_text("The sound as it is now, 1.5 s if it plays until stopped").clicked() {
                            let path = pane.folder.join(format!("{}.wav", pane.graph.name.to_lowercase().replace(|c: char| !c.is_alphanumeric(), "-")));
                            let s = render(&pane.graph, 48_000, 1.5).unwrap_or_default();
                            pane.said = Some(std::fs::create_dir_all(&pane.folder).map_err(|e| e.to_string()).and_then(|_| write_wav(&path, &s, 48_000)).map(|_| format!("Saved {}", path.display())));
                        }
                        if ui.add(look::ember_button("Save")).clicked() {
                            pane.said = Some(pane.save().map(|p| format!("Saved {}", p.display())));
                        }
                        if pane.playing.is_some() {
                            if ui.add(look::pill_button("Stop")).clicked() {
                                pane.stop();
                            }
                        } else if ui.add_enabled(pane.graph.problem().is_none(), look::pill_button("Play")).on_disabled_hover_text("Fix what's wrong first (below the waveform)").clicked() {
                            if let Err(e) = pane.play() {
                                pane.said = Some(Err(e));
                            }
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
                    // The files and templates.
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
                                let on = pane.file.as_ref() == Some(&f);
                                if ui.selectable_label(on, f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()).clicked() {
                                    pane.stop();
                                    pane.open(&f);
                                }
                            }
                            ui.separator();
                            ui.label(look::heading("New from", 14.0));
                            for t in templates() {
                                if ui.selectable_label(false, &t.name).clicked() {
                                    pane.stop();
                                    pane.graph = t;
                                    pane.file = None;
                                    pane.picked = 0;
                                    changed = true;
                                }
                            }
                        });
                    });
                    // The graph.
                    let wide = (ui.available_width() - 470.0).max(480.0);
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(wide);
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(wide, 560.0), egui::Sense::click_and_drag());
                            let p = ui.painter().with_clip_rect(r);
                            p.rect_filled(r, egui::CornerRadius::same(10), look::BACK);
                            let origin = r.min + egui::vec2(16.0, 24.0);
                            // Shrinks to fit when the graph is wider or taller than the canvas (nothing is cut off).
                            let (far_x, far_y) = pane.graph.nodes.iter().fold((1.0f32, 1.0f32), |(x, y), n| (x.max(n.at[0]), y.max(n.at[1])));
                            let zoom = 0.8f32.min((wide - 32.0 - 150.0).max(60.0) / far_x).min((560.0 - 24.0 - 20.0 - 70.0) / far_y).max(0.2);
                            let rect_of = |at: [f32; 2]| egui::Rect::from_min_size(origin + egui::vec2(at[0] * zoom, at[1] * zoom + 20.0), egui::vec2(150.0, 58.0));
                            for n in pane.graph.nodes.iter() {
                                for (slot, (_, i)) in n.node.inputs().iter().enumerate() {
                                    if let In::Node(j) = i {
                                        if let Some(from) = pane.graph.nodes.get(*j) {
                                            let a = rect_of(from.at).right_center();
                                            let b = rect_of(n.at).left_top() + egui::vec2(0.0, 18.0 + slot as f32 * 14.0);
                                            p.line_segment([a, b], egui::Stroke::new(2.0, look::EMBER));
                                        }
                                    }
                                }
                            }
                            for (k, n) in pane.graph.nodes.iter().enumerate() {
                                let nr = rect_of(n.at);
                                let out = pane.graph.output == Some(k);
                                p.rect(nr, egui::CornerRadius::same(9), if k == pane.picked { look::PICKED } else { look::RAISED }, egui::Stroke::new(if out { 2.0 } else { 1.0 }, if out { look::EMBER } else { look::LINE }), egui::StrokeKind::Inside);
                                p.text(nr.left_top() + egui::vec2(10.0, 8.0), egui::Align2::LEFT_TOP, format!("{}. {}", k + 1, n.node.title()), egui::FontId::proportional(13.0), look::TEXT);
                                let sub = match &n.node {
                                    Node::Param { name, .. } => name.clone(),
                                    Node::Oscillator { wave, .. } => format!("{wave:?}").to_lowercase(),
                                    Node::Filter { filter, .. } => format!("{filter:?}").to_lowercase(),
                                    Node::Noise { pink, .. } => (if *pink { "pink" } else { "white" }).to_string(),
                                    _ => String::new(),
                                };
                                p.text(nr.left_top() + egui::vec2(10.0, 30.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(11.5), look::DIM);
                                if out {
                                    p.text(nr.right_top() + egui::vec2(-8.0, 8.0), egui::Align2::RIGHT_TOP, "heard", egui::FontId::proportional(11.0), look::EMBER_TEXT);
                                }
                            }
                            if let Some(pos) = resp.interact_pointer_pos() {
                                if resp.drag_started() || resp.clicked() {
                                    pane.dragging = pane.graph.nodes.iter().rposition(|n| rect_of(n.at).contains(pos));
                                    if let Some(k) = pane.dragging {
                                        pane.picked = k;
                                    }
                                }
                                if resp.dragged() {
                                    if let Some(k) = pane.dragging {
                                        let d = resp.drag_delta() / zoom;
                                        pane.graph.nodes[k].at[0] += d.x;
                                        pane.graph.nodes[k].at[1] += d.y;
                                    }
                                }
                            }
                            if resp.drag_stopped() {
                                pane.dragging = None;
                            }
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("add sound node").selected_text("Add a node").show_ui(ui, |ui| {
                                    for n in new_nodes() {
                                        if ui.selectable_label(false, n.title()).clicked() {
                                            let at = pane.graph.nodes.get(pane.picked).map(|p| [p.at[0] + 190.0, p.at[1]]).unwrap_or([0.0, 0.0]);
                                            pane.picked = pane.graph.add(n, at);
                                            changed = true;
                                        }
                                    }
                                });
                                if ui.add_enabled(pane.graph.output != Some(pane.picked), look::pill_button("Make it the one heard")).clicked() {
                                    pane.graph.output = Some(pane.picked);
                                    changed = true;
                                }
                                ui.label(egui::RichText::new(format!("Work: {} a sample{}", pane.graph.cost(), if pane.graph.cost() < 40 { " (light)" } else { " (heavy for the laptop)" })).color(look::DIM));
                            });
                        });
                    });
                    // The picked node, the parameters, the waveform.
                    look::card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(420.0);
                            ui.set_min_height(700.0);
                            let names: Vec<String> = pane.graph.nodes.iter().enumerate().map(|(k, n)| format!("{}. {}", k + 1, n.node.title())).collect();
                            let k = pane.picked;
                            if let Some(n) = pane.graph.nodes.get_mut(k) {
                                ui.label(look::heading(n.node.title(), 15.0));
                                changed |= node_settings(ui, &mut n.node);
                                for (slot, i) in n.node.inputs_mut() {
                                    changed |= input_row(ui, (k, slot), slot, i, &names, k);
                                }
                            }
                            ui.separator();
                            ui.label(look::heading("Try the game's values", 14.0));
                            let ranges: Vec<(String, f32, f32)> = pane
                                .graph
                                .nodes
                                .iter()
                                .filter_map(|p| match &p.node {
                                    Node::Param { name, min, max, .. } => Some((name.clone(), *min, *max)),
                                    _ => None,
                                })
                                .collect();
                            if ranges.is_empty() {
                                ui.label(egui::RichText::new("No parameters: add one for the game to set while it plays").color(look::DIM));
                            }
                            for (name, lo, hi) in ranges {
                                if let Some((_, v)) = pane.tries.iter_mut().find(|(n, _)| *n == name) {
                                    changed |= crate::finished(&ui.add(egui::Slider::new(v, lo.min(hi)..=hi.max(lo)).text(name)));
                                }
                            }
                            ui.separator();
                            waveform(ui, &pane.wave, egui::vec2(410.0, 150.0));
                            match pane.graph.problem() {
                                Some(p) => {
                                    ui.colored_label(look::BAD, p);
                                }
                                None => {
                                    let secs = if pane.graph.length > 0.0 { format!("{:.2} s", pane.graph.length) } else { "until stopped".into() };
                                    ui.label(egui::RichText::new(format!("Plays {secs}")).color(look::SOFT));
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Length (0: until stopped)").color(look::DIM));
                                changed |= crate::finished(&ui.add(egui::DragValue::new(&mut pane.graph.length).range(0.0..=60.0).speed(0.01).suffix(" s")));
                            });
                            changed |= crate::finished(&ui.add(egui::Slider::new(&mut pane.graph.volume, 0.0..=1.5).text("Volume")));
                        });
                    });
                });
            });
        }
        if changed {
            pane.refresh();
        }
        if close {
            pane.stop();
        } else {
            self.sound_graph = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_graph_saves_where_the_game_keeps_them_and_opens_again() {
        let dir = std::env::temp_dir().join(format!("hearth-sound-pane-{}", std::process::id()));
        let mut p = SoundGraphPane::new(&dir);
        assert_eq!(p.tries, vec![("rpm".to_string(), 1200.0)], "the engine template's parameter to try");
        assert!(!p.wave.is_empty());
        let saved = p.save().unwrap();
        assert_eq!(saved, dir.join("Sounds/Graphs/engine-hum--rpm.hsound"));
        assert_eq!(list(&p.folder), vec![saved.clone()]);
        let mut q = SoundGraphPane::new(&dir);
        q.open(&saved);
        assert_eq!(q.graph, p.graph);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
