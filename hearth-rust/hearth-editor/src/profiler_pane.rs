//! The Profiler (HearthProfilerPane), as approved: frames a second, the worst frame, memory, how busy the graphics
//! card is and how many things are drawn; the last 60 frames as bars against the 30 frames a second line (click one
//! to pick it); where the picked frame's time went (the frame, then game logic, drawing, the editor and waiting,
//! then each system and graphics card part, then a system's own parts named "system/part"); What to fix, worked out
//! from the frames; Show (CPU, GPU, Memory, Network, Asset loads); Pause, Save capture.

use std::collections::VecDeque;

use crate::look;
use crate::Editor;

/// One frame as the profiler keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub ms: f32,
    pub parts: Vec<(String, f32)>,
    /// The editor's memory then (MB).
    pub memory: f32,
    /// Each thread's work in it.
    pub threads: Vec<hearth_game::profile::ThreadSpan>,
}

/// How many frames are kept and shown.
pub const KEEP: usize = 60;
/// The line on the chart: a frame at 30 a second.
pub const TARGET_MS: f32 = 33.3;

/// What kind of time a part is (for Show).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cpu,
    Gpu,
    Network,
    AssetLoads,
}

pub fn kind_of(name: &str) -> Kind {
    let n = name.to_lowercase();
    if n.starts_with("graphics card") || n == "drawing" {
        Kind::Gpu
    } else if ["hosting", "joined", "remote console", "co-op"].iter().any(|w| n.contains(w)) {
        Kind::Network
    } else if ["streaming", "model", "asset", "load"].iter().any(|w| n.contains(w)) {
        Kind::AssetLoads
    } else {
        Kind::Cpu
    }
}

/// A block in the breakdown: its name, its time, and how deep it sits (0: the frame).
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    pub ms: f32,
    pub depth: usize,
    /// Where it starts along its row (milliseconds from the frame's start).
    pub start: f32,
}

/// Where a frame's time went, as rows: the frame; game logic, drawing, the editor and waiting; each system and
/// graphics card part under its group; a system's own parts ("system/part") under it.
pub fn breakdown(f: &Frame, show: &[Kind]) -> Vec<Block> {
    let get = |n: &str| f.parts.iter().find(|(p, _)| p == n).map(|(_, ms)| *ms).unwrap_or(0.0);
    let game = get("game");
    let drawing = get("drawing");
    let editor = get("editor");
    let mut out = vec![Block { name: "Frame".into(), ms: f.ms, depth: 0, start: 0.0 }];
    let wait = (f.ms - game - drawing - editor).max(0.0);
    let groups = [("Game logic", game), ("Render", drawing), ("Editor", editor), ("Wait", wait)];
    let mut start = 0.0;
    for (name, ms) in groups {
        if ms > 0.0 {
            out.push(Block { name: name.into(), ms, depth: 1, start });
        }
        // Under game logic, its systems; under drawing, the graphics card's parts.
        if name == "Game logic" {
            let mut kids: Vec<&(String, f32)> = f.parts.iter().filter(|(n, _)| !matches!(n.as_str(), "game" | "drawing" | "editor") && !n.starts_with("graphics card") && !n.contains('/')).filter(|(n, _)| show.contains(&kind_of(n))).collect();
            kids.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut at = start;
            for (n, ms) in kids.into_iter().filter(|(_, ms)| *ms >= 0.05) {
                out.push(Block { name: n.clone(), ms: *ms, depth: 2, start: at });
                // Its own parts.
                let mut sub_at = at;
                for (sn, sms) in f.parts.iter().filter(|(p, _)| p.starts_with(&format!("{n}/"))) {
                    out.push(Block { name: sn[n.len() + 1..].to_string(), ms: *sms, depth: 3, start: sub_at });
                    sub_at += sms;
                }
                at += ms;
            }
        }
        if name == "Render" && show.contains(&Kind::Gpu) {
            let mut at = start;
            for (n, ms) in f.parts.iter().filter(|(n, _)| n.starts_with("graphics card:")) {
                out.push(Block { name: n.trim_start_matches("graphics card:").trim().to_string(), ms: *ms, depth: 2, start: at });
                at += ms;
            }
        }
        start += ms;
    }
    out
}

/// A thing to fix (or that's fine): how bad (0 fine, 1 worth a look, 2 fix it), what, and what to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub how_bad: u8,
    pub title: String,
    pub text: String,
}

/// What "Ask Claude to explain" sends: the picked frame's time by part (slowest first), its memory, and the
/// profiler's own advice over the frames shown.
pub fn explain_text(f: &Frame, frames: &[Frame], level: &str) -> (String, String) {
    let mut parts = f.parts.clone();
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut d = format!("A frame in {level} took {:.1} ms ({:.0} frames a second; the aim is {TARGET_MS} ms). The editor used {:.0} MB.\nWhere the time went:", f.ms, 1000.0 / f.ms.max(0.01), f.memory);
    for (name, ms) in parts.iter().take(12) {
        d.push_str(&format!("\n- {name}: {ms:.2} ms"));
    }
    let tips = advice(frames);
    if !tips.is_empty() {
        d.push_str("\nThe profiler says:");
        for a in tips.iter().take(5) {
            d.push_str(&format!("\n- {}: {}", a.title, a.text));
        }
    }
    (format!("Profiler: why does a frame in {level} take {:.1} ms?", f.ms), d)
}

/// A frame's thread work grouped into lanes: main first, then the workers by name.
pub fn thread_lanes(spans: &[hearth_game::profile::ThreadSpan]) -> Vec<(String, Vec<hearth_game::profile::ThreadSpan>)> {
    let mut lanes: Vec<(String, Vec<hearth_game::profile::ThreadSpan>)> = Vec::new();
    for sp in spans {
        match lanes.iter_mut().find(|l| l.0 == sp.thread) {
            Some(l) => l.1.push(sp.clone()),
            None => lanes.push((sp.thread.clone(), vec![sp.clone()])),
        }
    }
    lanes.sort_by(|a, b| (a.0 != "main", &a.0).cmp(&(b.0 != "main", &b.0)));
    lanes
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// What to fix, worked out from the frames: jumps (and the part that jumped), the biggest part, a busy graphics card;
/// or that it runs steadily.
pub fn advice(frames: &[Frame]) -> Vec<Advice> {
    let mut out = Vec::new();
    if frames.is_empty() {
        return out;
    }
    let usual = median(frames.iter().map(|f| f.ms).collect());
    let jump = (usual * 2.0).max(TARGET_MS);
    // Jumps: the worst run of slow frames, and the part that grew most in it.
    if let Some((worst_k, worst)) = frames.iter().enumerate().max_by(|a, b| a.1.ms.total_cmp(&b.1.ms)) {
        if worst.ms > jump {
            let mut a = worst_k;
            while a > 0 && frames[a - 1].ms > jump {
                a -= 1;
            }
            let mut b = worst_k;
            while b + 1 < frames.len() && frames[b + 1].ms > jump {
                b += 1;
            }
            let grew = worst.parts.iter().filter(|(n, _)| !matches!(n.as_str(), "game" | "drawing" | "editor")).map(|(n, ms)| {
                let usual_part = median(frames.iter().filter_map(|f| f.parts.iter().find(|(p, _)| p == n).map(|(_, m)| *m)).collect());
                (n.clone(), *ms, ms - usual_part, usual_part)
            }).max_by(|x, y| x.2.total_cmp(&y.2));
            let which = if a == b { format!("Frame {}", a + 1) } else { format!("Frames {}–{}", a + 1, b + 1) };
            let (title, text) = match grew {
                Some((n, ms, _, usual_part)) => (format!("{n} jumped in {}", which.to_lowercase()), format!("{which} jumped to {:.0} ms; {n} took {ms:.1} ms there (usually {usual_part:.1}). Spread its work over several frames.", worst.ms)),
                None => (format!("{which} jumped"), format!("{which} jumped to {:.0} ms.", worst.ms)),
            };
            out.push(Advice { how_bad: 2, title, text });
        }
    }
    // The biggest part, on average.
    let mut totals: Vec<(String, f32)> = Vec::new();
    for f in frames {
        for (n, ms) in &f.parts {
            if matches!(n.as_str(), "game" | "drawing" | "editor") {
                continue;
            }
            match totals.iter_mut().find(|(t, _)| t == n) {
                Some((_, t)) => *t += ms,
                None => totals.push((n.clone(), *ms)),
            }
        }
    }
    totals.sort_by(|a, b| b.1.total_cmp(&a.1));
    if let Some((n, total)) = totals.first() {
        let avg = total / frames.len() as f32;
        if avg > 8.0 {
            out.push(Advice { how_bad: 1, title: format!("{n} takes {avg:.1} ms a frame"), text: "The biggest part of most frames: see if it can do less each frame, or less often.".into() });
        }
    }
    // The graphics card.
    let gpu: f32 = frames.iter().map(|f| f.parts.iter().filter(|(n, _)| n.starts_with("graphics card:")).map(|(_, m)| m).sum::<f32>()).sum::<f32>() / frames.len() as f32;
    if usual > 0.0 && gpu / usual > 0.7 {
        out.push(Advice { how_bad: 1, title: "The graphics card is busy most of the frame".into(), text: format!("{gpu:.1} ms of {usual:.1}. Lower Settings › Performance › Render scale, or use fewer lights with shadows.") });
    }
    let fps = 1000.0 / (frames.iter().map(|f| f.ms).sum::<f32>() / frames.len() as f32).max(0.01);
    if out.is_empty() {
        out.push(Advice { how_bad: 0, title: "It runs steadily".into(), text: format!("{fps:.0} frames a second, no frame over {:.0} ms.", frames.iter().map(|f| f.ms).fold(0.0, f32::max)) });
    }
    if let Some(ms) = frames.last().and_then(|f| f.parts.iter().find(|(n, _)| n == "physics").map(|(_, m)| *m)).filter(|ms| *ms < 2.0) {
        out.push(Advice { how_bad: 0, title: "Physics is fine".into(), text: format!("{ms:.1} ms a frame.") });
    }
    out
}

/// The editor's memory now and the computer's (MB).
pub fn memory_now() -> Option<(f32, f32)> {
    let kb = |text: &str, key: &str| text.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f32>().ok());
    let used = kb(&std::fs::read_to_string("/proc/self/status").ok()?, "VmRSS:")?;
    let total = kb(&std::fs::read_to_string("/proc/meminfo").ok()?, "MemTotal:")?;
    Some((used / 1024.0, total / 1024.0))
}

pub struct ProfilerPane {
    pub frames: VecDeque<Frame>,
    /// The profile's frame count last read.
    seen: u64,
    /// Stopped taking new frames (to look at these).
    pub paused: bool,
    /// The frame picked (its place in `frames`).
    pub picked: Option<usize>,
    pub show: Vec<Kind>,
    pub memory: bool,
    pub said: Option<String>,
    /// The frames kept since Record, once it's stopped (for Save capture).
    pub recorded: Option<hearth_game::profile::Recording>,
}

impl Default for ProfilerPane {
    fn default() -> ProfilerPane {
        ProfilerPane { frames: VecDeque::new(), seen: 0, paused: false, picked: None, show: vec![Kind::Cpu, Kind::Gpu], memory: true, said: None, recorded: None }
    }
}

impl ProfilerPane {
    /// Takes the frames that finished since last time.
    pub fn take(&mut self, p: &hearth_game::profile::Profile) {
        if self.paused || p.count == self.seen {
            return;
        }
        self.seen = p.count;
        let memory = memory_now().map(|m| m.0).unwrap_or(0.0);
        self.frames.push_back(Frame { ms: p.frames.back().copied().unwrap_or(0.0), parts: p.parts.clone(), memory, threads: p.threads.clone() });
        while self.frames.len() > KEEP {
            self.frames.pop_front();
            self.picked = self.picked.and_then(|k| k.checked_sub(1));
        }
    }
}

impl Editor {
    pub(crate) fn profiler_window(&mut self, ui: &mut egui::Ui, renderer: &hearth_render::Renderer) {
        let Some(mut pane) = self.profiler.take() else {
            if hearth_game::profile::timeline_on() {
                hearth_game::profile::set_timeline(false);
            }
            return;
        };
        // Each thread's work is timed only while the Profiler is open.
        if !hearth_game::profile::timeline_on() {
            hearth_game::profile::set_timeline(true);
        }
        let mut close = false;
        let mut save = false;
        let mut explain = false;
        let mut record: Option<bool> = None;
        let recording = self.game.world.resource::<hearth_game::profile::Profile>().is_some_and(|p| p.recording.is_some());
        if let Some(p) = self.game.world.resource::<hearth_game::profile::Profile>() {
            pane.take(p);
        }
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "this level".into());
        let players = 1 + self.game.world.resource::<hearth_game::net::Host>().map(|h| h.players().len()).unwrap_or(0);
        let frames: Vec<Frame> = pane.frames.iter().cloned().collect();
        let picked = pane.picked.filter(|k| *k < frames.len()).unwrap_or(frames.len().saturating_sub(1));
        if crate::tabs::shown(ui.ctx(), "Profiler") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Profiler").title_bar(false).default_size([1500.0, 860.0]).fade_in(false), "Profiler").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Profiler").color(look::TEXT).strong());
                        let what = if self.playing.is_some() { "the game" } else { "the editor" };
                        ui.label(egui::RichText::new(format!("{} {what} · {level} · {players} player{}", if recording { "Recording" } else { "Watching" }, if players == 1 { "" } else { "s" })).color(look::DIM).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            close = true;
                        }
                        if ui.add_enabled(!frames.is_empty(), look::ember_button("Ask Claude to explain")).on_hover_text("Sends the picked frame's breakdown and what to fix to Claude").on_disabled_hover_text("No frames yet: play the level or wait a moment").clicked() {
                            explain = true;
                        }
                        if ui.add(look::pill_button("Save capture")).on_hover_text("Saves the frames (every one since Record, else these 60) next to the level").clicked() {
                            save = true;
                        }
                        if ui.add(look::pill_button(if pane.paused { "Carry on" } else { "Pause" })).on_hover_text("Stops taking new frames, to look at these").clicked() {
                            pane.paused = !pane.paused;
                        }
                        if ui.add(look::pill_button(if recording { "Stop recording" } else { "Record" })).on_hover_text("Keeps every frame from now on, for Save capture").clicked() {
                            record = Some(!recording);
                        }
                        if recording {
                            let _ = look::chip(ui, "Recording", look::BAD);
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let wide = look::beside(ui.available_width(), 380.0, ui.spacing().item_spacing.x).max(500.0);
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(wide);
                        ui.set_min_height(760.0);
                        // The tiles.
                        let fps = if frames.is_empty() { 0.0 } else { 1000.0 / (frames.iter().map(|f| f.ms).sum::<f32>() / frames.len() as f32).max(0.01) };
                        let worst = frames.iter().map(|f| f.ms).fold(0.0, f32::max);
                        let mem = memory_now();
                        let f = frames.get(picked).cloned().unwrap_or_default();
                        let gpu: f32 = f.parts.iter().filter(|(n, _)| n.starts_with("graphics card:")).map(|(_, m)| m).sum();
                        let gpu_text = if !renderer.gpu_timed() { "can't time".to_string() } else if f.ms > 0.0 { format!("{:.0}%", (gpu / f.ms * 100.0).min(100.0)) } else { "—".into() };
                        let warn = egui::Color32::from_rgb(0xF0, 0xC0, 0x6A);
                        ui.columns(5, |c| {
                            let tile = |ui: &mut egui::Ui, label: &str, big: String, colour: egui::Color32| {
                                look::card().fill(look::CARD).show(ui, |ui| {
                                    ui.set_width(ui.available_width().max(1.0));
                                    ui.label(egui::RichText::new(label).color(look::DIM).small());
                                    ui.label(egui::RichText::new(big).color(colour).monospace().size(19.0).strong());
                                });
                            };
                            tile(&mut c[0], "Frame rate", format!("{fps:.0} fps"), look::TEXT);
                            tile(&mut c[1], "Worst frame", format!("{worst:.0} ms"), if worst > TARGET_MS { look::BAD } else { look::TEXT });
                            tile(&mut c[2], "RAM", mem.map(|(u, t)| format!("{:.1} / {:.1} GB", u / 1024.0, t / 1024.0)).unwrap_or_else(|| "can't tell".into()), if mem.is_some_and(|(u, t)| u / t > 0.6) { warn } else { look::TEXT });
                            tile(&mut c[3], "GPU", gpu_text, look::TEXT);
                            tile(&mut c[4], "Draw calls", crate::processor_pane::thousands(renderer.last_draws as usize), look::TEXT);
                        });
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Frames").color(look::TEXT).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(format!("last {} · frame {} picked", frames.len(), picked + 1)).color(look::DIM).small());
                            });
                        });
                        // The frames as bars.
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 150.0), egui::Sense::click());
                        let p = ui.painter_at(r);
                        let top = worst.max(TARGET_MS * 1.6);
                        let bar_w = r.width() / KEEP as f32;
                        for (k, fr) in frames.iter().enumerate() {
                            let h = (fr.ms / top).min(1.0) * r.height();
                            let x = r.left() + k as f32 * bar_w;
                            let colour = if k == picked { look::EMBER } else if fr.ms > TARGET_MS { egui::Color32::from_rgb(0x8A, 0x45, 0x2C) } else { egui::Color32::from_rgb(0x6A, 0x3A, 0x26) };
                            p.rect_filled(egui::Rect::from_min_max(egui::pos2(x + 1.5, r.bottom() - h), egui::pos2(x + bar_w - 1.5, r.bottom())), egui::CornerRadius::same(2), colour);
                        }
                        let y = r.bottom() - TARGET_MS / top * r.height();
                        p.add(egui::Shape::dashed_line(&[egui::pos2(r.left(), y), egui::pos2(r.right(), y)], egui::Stroke::new(1.0, look::GOOD.gamma_multiply(0.7)), 4.0, 3.0));
                        p.text(egui::pos2(r.right() - 4.0, y - 4.0), egui::Align2::RIGHT_BOTTOM, "33 ms · 30 fps target", egui::FontId::monospace(10.5), look::GOOD_TEXT);
                        if pane.memory && !frames.is_empty() {
                            let most = mem.map(|m| m.1).unwrap_or_else(|| frames.iter().map(|f| f.memory).fold(1.0, f32::max));
                            let pts: Vec<egui::Pos2> = frames.iter().enumerate().map(|(k, fr)| egui::pos2(r.left() + (k as f32 + 0.5) * bar_w, r.bottom() - (fr.memory / most).min(1.0) * r.height())).collect();
                            p.add(egui::Shape::line(pts, egui::Stroke::new(1.5, warn)));
                        }
                        if resp.clicked() {
                            if let Some(at) = resp.interact_pointer_pos() {
                                let k = ((at.x - r.left()) / bar_w) as usize;
                                if k < frames.len() {
                                    pane.picked = Some(k);
                                }
                            }
                        }
                        if frames.is_empty() {
                            p.text(r.center(), egui::Align2::CENTER_CENTER, "No frames yet: they come as the editor or the game runs.", egui::FontId::proportional(13.0), look::DIM);
                        }
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(format!("Frame {}, where the time went", picked + 1)).color(look::TEXT).strong());
                        ui.add_space(4.0);
                        let blocks = breakdown(&f, &pane.show);
                        let row_w = ui.available_width();
                        let scale = if f.ms > 0.0 { row_w / f.ms } else { 0.0 };
                        let depth = blocks.iter().map(|b| b.depth).max().unwrap_or(0);
                        let (area, _) = ui.allocate_exact_size(egui::vec2(row_w, (depth + 1) as f32 * 36.0), egui::Sense::hover());
                        let p = ui.painter_at(area);
                        for b in &blocks {
                            let x0 = area.left() + b.start * scale;
                            let x1 = (x0 + b.ms * scale).min(area.right());
                            if x1 - x0 < 2.0 {
                                continue;
                            }
                            let y0 = area.top() + b.depth as f32 * 36.0;
                            let rect = egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1 - 2.0, y0 + 24.0));
                            let fill = match b.depth {
                                0 => egui::Color32::from_rgb(0x45, 0x38, 0x2E),
                                1 if b.name == "Wait" => egui::Color32::from_rgb(0x2C, 0x28, 0x24),
                                1 => egui::Color32::from_rgb(0x5E, 0x3E, 0x2A),
                                2 if b.ms > 5.0 => look::EMBER,
                                2 => egui::Color32::from_rgb(0x8A, 0x55, 0x35),
                                _ => egui::Color32::from_rgb(0xF0, 0x9A, 0x60),
                            };
                            p.rect_filled(rect, egui::CornerRadius::same(3), fill);
                            let text_colour = if fill == look::EMBER || b.depth >= 3 { look::ON_EMBER } else { look::TEXT };
                            let words = format!("{} {:.1}{}", b.name, b.ms, if b.depth == 0 { " ms" } else { "" });
                            let g = p.layout_no_wrap(words, egui::FontId::monospace(11.5), text_colour);
                            if g.size().x + 10.0 < rect.width() {
                                p.galley(rect.left_center() + egui::vec2(6.0, -g.size().y / 2.0), g, text_colour);
                            }
                        }
                        // Each thread's work in the frame: a lane each, main first.
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("Each thread").color(look::TEXT).strong());
                        let lanes = thread_lanes(&f.threads);
                        if lanes.is_empty() {
                            ui.label(egui::RichText::new("No thread timings for this frame yet: they're taken while the Profiler is open.").color(look::DIM));
                        } else {
                            let end = f.threads.iter().map(|t| t.end_ms).fold(f.ms, f32::max).max(0.01);
                            let name_w = 90.0;
                            let (area, _) = ui.allocate_exact_size(egui::vec2(row_w, lanes.len() as f32 * 22.0), egui::Sense::hover());
                            let p = ui.painter_at(area);
                            let scale = (area.width() - name_w) / end;
                            for (k, (thread, spans)) in lanes.iter().enumerate() {
                                let y = area.top() + k as f32 * 22.0;
                                p.text(egui::pos2(area.left(), y + 9.0), egui::Align2::LEFT_CENTER, thread, egui::FontId::monospace(11.0), look::DIM);
                                for sp in spans {
                                    let x0 = area.left() + name_w + sp.start_ms * scale;
                                    let x1 = (area.left() + name_w + sp.end_ms * scale).max(x0 + 2.0);
                                    let rect = egui::Rect::from_min_max(egui::pos2(x0, y + 2.0), egui::pos2(x1 - 1.0, y + 17.0));
                                    let fill = if thread == "main" { egui::Color32::from_rgb(0x5E, 0x3E, 0x2A) } else { egui::Color32::from_rgb(0x3E, 0x52, 0x6A) };
                                    p.rect_filled(rect, egui::CornerRadius::same(3), fill);
                                    let g = p.layout_no_wrap(format!("{} {:.1}", sp.label, sp.end_ms - sp.start_ms), egui::FontId::monospace(10.5), look::TEXT);
                                    if g.size().x + 8.0 < rect.width() {
                                        p.galley(rect.left_center() + egui::vec2(4.0, -g.size().y / 2.0), g, look::TEXT);
                                    }
                                }
                            }
                        }
                    }));
                    // What to fix, and Show.
                    look::card().show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(380.0);
                        ui.set_min_height(760.0);
                        ui.label(egui::RichText::new("What to fix").color(look::TEXT).strong());
                        let list = advice(&frames);
                        if list.is_empty() {
                            ui.label(egui::RichText::new("Nothing to go on yet: a few frames first.").color(look::DIM));
                        }
                        for a in list {
                            look::card().fill(look::CARD).show(ui, |ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                    ui.painter().circle_filled(r.center(), 4.5, match a.how_bad {
                                        2 => egui::Color32::from_rgb(0xF0, 0x7A, 0x6A),
                                        1 => egui::Color32::from_rgb(0xF0, 0xC0, 0x6A),
                                        _ => look::GOOD,
                                    });
                                    ui.add(egui::Label::new(egui::RichText::new(&a.title).color(look::TEXT)).wrap());
                                });
                                ui.add(egui::Label::new(egui::RichText::new(&a.text).color(look::DIM).small()).wrap());
                            });
                            ui.add_space(6.0);
                        }
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Show").color(look::TEXT).strong());
                        ui.horizontal_wrapped(|ui| {
                            for (words, kind) in [("CPU", Some(Kind::Cpu)), ("GPU", Some(Kind::Gpu)), ("Memory", None), ("Network", Some(Kind::Network)), ("Asset loads", Some(Kind::AssetLoads))] {
                                let on = match kind {
                                    Some(k) => pane.show.contains(&k),
                                    None => pane.memory,
                                };
                                let b = egui::Button::new(egui::RichText::new(words).color(if on { look::EMBER_TEXT } else { look::DIM })).fill(if on { look::PICKED } else { egui::Color32::TRANSPARENT }).stroke(egui::Stroke::new(1.0, if on { look::PICKED } else { look::LINE })).corner_radius(egui::CornerRadius::same(14));
                                if ui.add(b).clicked() {
                                    match kind {
                                        Some(k) if on => pane.show.retain(|x| *x != k),
                                        Some(k) => pane.show.push(k),
                                        None => pane.memory = !pane.memory,
                                    }
                                }
                            }
                        });
                        if let Some(s) = &pane.said {
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new(s).color(look::DIM).small());
                        }
                    }));
                });
            });
        }
        if let Some(on) = record {
            if let Some(p) = self.game.world.resource_mut::<hearth_game::profile::Profile>() {
                if on {
                    p.record();
                } else {
                    pane.recorded = p.stop_recording();
                }
            }
        }
        if explain {
            if let Some(f) = frames.get(picked) {
                let (title, details) = explain_text(f, &frames, &level);
                self.let_claude_fix(ui.ctx(), &title, &details);
            }
        }
        if save {
            let folder = self.path.as_ref().and_then(|p| p.parent().map(std::path::Path::to_path_buf)).unwrap_or_else(|| self.folder.clone());
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let file = folder.join(format!("profiler-capture-{stamp}.json"));
            let rec = self.game.world.resource::<hearth_game::profile::Profile>().and_then(|p| p.recording.clone()).or_else(|| pane.recorded.clone()).unwrap_or_else(|| hearth_game::profile::Recording { frames: pane.frames.iter().map(|f| hearth_game::profile::RecordedFrame { ms: f.ms, parts: f.parts.clone() }).collect() });
            pane.said = Some(match rec.save(&file) {
                Ok(()) => format!("Saved {} frames to {}", rec.frames.len(), file.display()),
                Err(e) => format!("Couldn't save the capture: {e}"),
            });
        }
        if !close {
            self.profiler = Some(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_go_in_lanes_main_first() {
        let sp = |t: &str, l: &str| hearth_game::profile::ThreadSpan { thread: t.into(), label: l.into(), start_ms: 0.0, end_ms: 1.0 };
        let lanes = thread_lanes(&[sp("worker 4", "navigation"), sp("main", "physics"), sp("worker 2", "a"), sp("main", "drawing")]);
        assert_eq!(lanes.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["main", "worker 2", "worker 4"]);
        assert_eq!(lanes[0].1.len(), 2);
    }

    fn frame(ms: f32, parts: &[(&str, f32)]) -> Frame {
        Frame { ms, parts: parts.iter().map(|(n, m)| (n.to_string(), *m)).collect(), memory: 800.0, threads: Vec::new() }
    }

    #[test]
    fn the_time_is_broken_down_and_what_to_fix_is_found() {
        let f = frame(31.4, &[("game", 9.2), ("Endless level", 6.8), ("Endless level/Spawn rooms", 5.1), ("AI", 1.9), ("drawing", 18.6), ("graphics card: shadows", 7.1), ("graphics card: lights", 5.4)]);
        let b = breakdown(&f, &[Kind::Cpu, Kind::Gpu]);
        let names: Vec<(&str, usize)> = b.iter().map(|b| (b.name.as_str(), b.depth)).collect();
        assert_eq!(names, vec![("Frame", 0), ("Game logic", 1), ("Endless level", 2), ("Spawn rooms", 3), ("AI", 2), ("Render", 1), ("shadows", 2), ("lights", 2), ("Wait", 1)]);
        let render = b.iter().find(|b| b.name == "Render").unwrap();
        assert!((render.start - 9.2).abs() < 1e-4, "after game logic");
        assert_eq!(breakdown(&f, &[Kind::Cpu]).iter().filter(|b| b.depth == 2).count(), 2, "GPU off: no graphics card parts");

        let mut frames: Vec<Frame> = (0..60).map(|_| frame(17.0, &[("game", 6.0), ("Endless level", 1.0), ("physics", 1.0)])).collect();
        frames[30] = frame(71.0, &[("game", 60.0), ("Endless level", 52.0), ("physics", 1.0)]);
        frames[31] = frame(68.0, &[("game", 58.0), ("Endless level", 50.0), ("physics", 1.0)]);
        let a = advice(&frames);
        assert_eq!(a[0].how_bad, 2);
        assert_eq!(a[0].title, "Endless level jumped in frames 31–32");
        assert!(a.iter().any(|x| x.title == "Physics is fine"));
        let steady: Vec<Frame> = (0..60).map(|_| frame(16.0, &[("game", 5.0)])).collect();
        assert_eq!(advice(&steady)[0].title, "It runs steadily");
    }
}

#[cfg(test)]
mod explain_tests {
    use super::*;

    #[test]
    fn ask_claude_to_explain_sends_the_slowest_parts_first() {
        let f = Frame { ms: 50.0, parts: vec![("physics".into(), 4.0), ("render".into(), 30.0), ("scripts".into(), 9.0)], memory: 812.0, threads: Vec::new() };
        let (title, d) = explain_text(&f, std::slice::from_ref(&f), "Level0");
        assert!(title.contains("Level0") && title.contains("50.0 ms"), "{title}");
        let (r, s, p) = (d.find("render").unwrap(), d.find("scripts").unwrap(), d.find("physics").unwrap());
        assert!(r < s && s < p, "slowest first: {d}");
        assert!(d.contains("812 MB"));
    }
}
