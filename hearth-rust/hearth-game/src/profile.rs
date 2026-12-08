//! The profiler: how long each part of a frame took (each system, physics, drawing), and the last few seconds of
//! frame times. A world resource; the editor's Profiler tab and the game's `stats 1` show it. A recording keeps
//! every frame's parts while it's on (`record`), saved to a file to look through later: the slowest frames, and
//! what each part took on average and at worst.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use hearth_world::World;

/// A piece of work on a thread during a frame (milliseconds from the frame's start).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ThreadSpan {
    /// "main", or the worker's name ("worker 3").
    pub thread: String,
    pub label: String,
    pub start_ms: f32,
    pub end_ms: f32,
}

/// Whether work on other threads is being timed (the Profiler turns it on while it's open; off it costs nothing).
static TIMELINE: AtomicBool = AtomicBool::new(false);
static SPANS: Mutex<Vec<(String, String, Instant, Instant)>> = Mutex::new(Vec::new());

/// Turns timing of each thread's work on or off.
pub fn set_timeline(on: bool) {
    TIMELINE.store(on, Ordering::Relaxed);
    if !on {
        if let Ok(mut s) = SPANS.lock() {
            s.clear();
        }
    }
}

pub fn timeline_on() -> bool {
    TIMELINE.load(Ordering::Relaxed)
}

/// This thread's name for the timeline: its own, or "worker N".
fn thread_name() -> String {
    let t = std::thread::current();
    match t.name() {
        Some("main") => "main".into(),
        Some(n) => n.to_string(),
        None => {
            let id = format!("{:?}", t.id());
            format!("worker {}", id.chars().filter(|c| c.is_ascii_digit()).collect::<String>())
        }
    }
}

/// Runs `f`, and while the timeline is on, keeps when it ran and on which thread.
pub fn timed<R>(label: &str, f: impl FnOnce() -> R) -> R {
    if !timeline_on() {
        return f();
    }
    let start = Instant::now();
    let r = f();
    let end = Instant::now();
    if let Ok(mut s) = SPANS.lock() {
        // Never more than a few frames' worth if nobody collects them.
        if s.len() < 20_000 {
            s.push((thread_name(), label.to_string(), start, end));
        }
    }
    r
}

/// The frame's timeline: the main thread's parts in the order they ran (laid end to end from the frame's start),
/// and the other threads' work timed as it happened since `frame_start` (taken, so the next frame starts afresh).
pub fn frame_timeline(frame_start: Instant, parts: &[(String, f32)]) -> Vec<ThreadSpan> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for (name, ms) in parts {
        out.push(ThreadSpan { thread: "main".into(), label: name.clone(), start_ms: at, end_ms: at + ms });
        at += ms;
    }
    let taken: Vec<(String, String, Instant, Instant)> = SPANS.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
    for (thread, label, a, b) in taken {
        if b < frame_start {
            continue;
        }
        let ms = |t: Instant| t.saturating_duration_since(frame_start).as_secs_f32() * 1000.0;
        out.push(ThreadSpan { thread, label, start_ms: ms(a), end_ms: ms(b) });
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Profile {
    /// This frame's parts and how long each took (milliseconds), in order.
    pub parts: Vec<(String, f32)>,
    building: Vec<(String, f32)>,
    /// Whole frames (milliseconds), oldest first, the last 300.
    pub frames: VecDeque<f32>,
    /// Triangles drawn last frame.
    pub triangles: u64,
    /// Draw calls sent last frame (every pass).
    pub draw_calls: u64,
    /// How the window shows frames (vsync or not, and the ways it could).
    pub present: String,
    /// Kept frame by frame while recording.
    pub recording: Option<Recording>,
    /// Frames finished so far.
    pub count: u64,
    /// The last frame's work on each thread (while the timeline is on).
    pub threads: Vec<ThreadSpan>,
}

/// Frames as they were recorded: each frame's length and parts (milliseconds).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Recording {
    pub frames: Vec<RecordedFrame>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RecordedFrame {
    pub ms: f32,
    pub parts: Vec<(String, f32)>,
}

/// One part across a recording.
#[derive(Clone, Debug, PartialEq)]
pub struct PartSummary {
    pub name: String,
    pub average: f32,
    pub worst: f32,
}

/// The most frames a recording keeps (about ten minutes at 60 a second).
pub const MAX_RECORDED: usize = 36_000;

impl Recording {
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        hearth_save::write_atomic(path, text.as_bytes())
    }

    pub fn load(path: &std::path::Path) -> Result<Recording, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("can't read the recording {}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("the recording {} is broken: {e}", path.display()))
    }

    /// The slowest frames, slowest first: (which frame, how long).
    pub fn slowest(&self, n: usize) -> Vec<(usize, f32)> {
        let mut all: Vec<(usize, f32)> = self.frames.iter().enumerate().map(|(i, f)| (i, f.ms)).collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        all.truncate(n);
        all
    }

    /// Each part's average and worst, the costliest on average first.
    pub fn summary(&self) -> Vec<PartSummary> {
        let mut by: Vec<(String, f32, f32, usize)> = Vec::new();
        for f in &self.frames {
            for (name, ms) in &f.parts {
                match by.iter_mut().find(|b| &b.0 == name) {
                    Some(b) => {
                        b.1 += ms;
                        b.2 = b.2.max(*ms);
                        b.3 += 1;
                    }
                    None => by.push((name.clone(), *ms, *ms, 1)),
                }
            }
        }
        let n = self.frames.len().max(1) as f32;
        let mut out: Vec<PartSummary> = by.into_iter().map(|(name, sum, worst, _)| PartSummary { name, average: sum / n, worst }).collect();
        out.sort_by(|a, b| b.average.total_cmp(&a.average));
        out
    }
}

impl Profile {
    /// Adds time to a part of this frame (added up if it comes more than once).
    pub fn add(&mut self, name: &str, ms: f32) {
        match self.building.iter_mut().find(|(n, _)| n == name) {
            Some((_, t)) => *t += ms,
            None => self.building.push((name.to_string(), ms)),
        }
    }

    /// How long a part took in the last finished frame (or this one, before any frame has finished).
    pub fn took(&self, name: &str) -> Option<f32> {
        let find = |v: &[(String, f32)]| v.iter().find(|(n, _)| n == name).map(|(_, ms)| *ms);
        find(&self.parts).or_else(|| find(&self.building))
    }

    /// Ends the frame: its parts become `parts`, its length goes on the graph.
    pub fn end_frame(&mut self, frame_ms: f32) {
        self.parts = std::mem::take(&mut self.building);
        if let Some(r) = &mut self.recording {
            if r.frames.len() < MAX_RECORDED {
                r.frames.push(RecordedFrame { ms: frame_ms, parts: self.parts.clone() });
            }
        }
        self.count += 1;
        self.frames.push_back(frame_ms);
        while self.frames.len() > 300 {
            self.frames.pop_front();
        }
    }

    /// Starts keeping every frame (a fresh recording).
    pub fn record(&mut self) {
        self.recording = Some(Recording::default());
    }

    /// Stops keeping frames, and gives what was kept.
    pub fn stop_recording(&mut self) -> Option<Recording> {
        self.recording.take()
    }

    /// Frames a second, over the last second or so.
    pub fn fps(&self) -> f32 {
        let recent: Vec<f32> = self.frames.iter().rev().take(60).copied().collect();
        if recent.is_empty() {
            return 0.0;
        }
        1000.0 / (recent.iter().sum::<f32>() / recent.len() as f32).max(0.01)
    }

    /// The slowest frame lately (milliseconds): hitches show here.
    pub fn worst(&self) -> f32 {
        self.frames.iter().copied().fold(0.0, f32::max)
    }

    /// Bars for each part and a graph of frame times.
    pub fn show(&self, ui: &mut egui::Ui) {
        ui.label(format!("{:.0} frames a second · slowest lately {:.1} ms · {} triangles", self.fps(), self.worst(), self.triangles));
        let total: f32 = self.parts.iter().map(|(_, t)| t).sum::<f32>().max(0.001);
        for (name, ms) in &self.parts {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(160.0, 12.0), egui::Sense::hover());
                let mut bar = rect;
                bar.set_width(rect.width() * (ms / total).clamp(0.0, 1.0));
                ui.painter().rect_filled(rect, 2.0, egui::Color32::from_gray(45));
                ui.painter().rect_filled(bar, 2.0, egui::Color32::from_rgb(240, 140, 60));
                ui.label(format!("{ms:6.2} ms  {name}"));
            });
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(600.0), 60.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 2.0, egui::Color32::from_gray(25));
        let top = self.worst().max(33.4);
        // 60 and 30 frames a second.
        for (ms, c) in [(16.7, egui::Color32::from_rgb(60, 160, 80)), (33.3, egui::Color32::from_rgb(170, 90, 50))] {
            let y = rect.bottom() - rect.height() * ms / top;
            p.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], egui::Stroke::new(1.0, c));
        }
        let n = self.frames.len().max(2);
        let pts: Vec<egui::Pos2> = self.frames.iter().enumerate().map(|(i, &ms)| egui::pos2(rect.left() + rect.width() * i as f32 / (n - 1) as f32, rect.bottom() - rect.height() * (ms / top).min(1.0))).collect();
        p.add(egui::Shape::line(pts, egui::Stroke::new(1.5, egui::Color32::WHITE)));
    }
}

/// The in-game stats (console `stats 1`): frames a second and the parts, in the top right.
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    if !w.resource::<crate::console::Console>().is_some_and(|c| c.switch("stats")) {
        return;
    }
    let Some(p) = w.resource::<Profile>() else { return };
    let rect = ui.max_rect();
    egui::Area::new(egui::Id::unique("stats")).fixed_pos(egui::pos2(rect.right() - 330.0, rect.top() + 10.0)).fade_in(false).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(egui::Color32::from_black_alpha(170)).inner_margin(8.0).corner_radius(6.0).show(ui, |ui| {
            ui.set_width(310.0);
            p.show(ui);
        });
    });
}

#[cfg(test)]
mod timeline_tests {
    use super::*;

    #[test]
    fn each_threads_work_is_timed_only_while_the_timeline_is_on() {
        let start = Instant::now();
        timed("off", || ());
        set_timeline(true);
        let names: Vec<String> = crate::jobs::par_map(&[1, 2, 3, 4, 5, 6, 7, 8], |n| {
            std::thread::sleep(std::time::Duration::from_millis(2));
            n.to_string()
        });
        assert_eq!(names.len(), 8);
        let spans = frame_timeline(start, &[("physics".into(), 1.5), ("drawing".into(), 2.0)]);
        set_timeline(false);
        let main: Vec<&ThreadSpan> = spans.iter().filter(|s| s.thread == "main").collect();
        assert_eq!(main.len(), 2);
        assert!((main[1].start_ms - 1.5).abs() < 1e-4, "the main thread's parts in order, end to end");
        assert!(!spans.iter().any(|s| s.label == "off"), "nothing kept while it's off");
        if crate::jobs::cores() > 1 {
            let workers: std::collections::HashSet<&str> = spans.iter().filter(|s| s.thread != "main").map(|s| s.thread.as_str()).collect();
            assert!(!workers.is_empty(), "the spread-out work shows on its threads: {spans:?}");
            assert!(spans.iter().filter(|s| s.thread != "main").all(|s| s.end_ms >= s.start_ms && s.start_ms >= 0.0));
        }
    }
}
