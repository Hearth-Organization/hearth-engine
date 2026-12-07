//! One window with tabs (HearthEditorShell, HearthWorkspace): every tool that's open is a tab along the top, beside
//! the level; the picked tab fills the editor's middle, the others wait. A tab pulled out (dragged down off the
//! strip, or "Pull out into a window") floats as its own window and stays open beside the others; "Put back in a
//! tab" docks it again. Tools take part by asking `shown` before they draw and passing their window to `place`.

use std::collections::BTreeSet;

/// The tabs (kept in egui's memory, so every tool can reach them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shell {
    /// The open tools, in the strip's order (the level is always first and isn't listed).
    pub open: Vec<String>,
    /// Tools that asked this frame (the ones not asking any more have closed).
    seen: Vec<String>,
    /// The picked tab (None: the level).
    pub active: Option<String>,
    /// Tabs pulled out into windows of their own.
    pub torn: BTreeSet<String>,
    /// Where a docked tab is drawn (the editor's middle).
    pub area: Option<egui::Rect>,
}

impl Shell {
    /// A new frame: tools that didn't ask last frame have closed; new ones joined at the end (and were picked).
    pub fn begin(&mut self, area: egui::Rect) {
        let seen = std::mem::take(&mut self.seen);
        self.open.retain(|t| seen.contains(t));
        for t in seen {
            if !self.open.contains(&t) {
                self.open.push(t);
            }
        }
        self.torn.retain(|t| self.open.contains(t));
        if self.active.as_ref().is_some_and(|a| !self.open.contains(a) || self.torn.contains(a)) {
            self.active = None;
        }
        self.area = Some(area);
    }

    /// A tool asks before it draws: whether it's on show (picked, or pulled out). A tool opening is picked.
    pub fn ask(&mut self, title: &str) -> bool {
        if !self.seen.iter().any(|t| t == title) {
            self.seen.push(title.to_string());
        }
        if !self.open.iter().any(|t| t == title) && self.active.as_deref() != Some(title) && !self.torn.contains(title) {
            // just opened: it comes to the front
            self.active = Some(title.to_string());
        }
        self.torn.contains(title) || self.active.as_deref() == Some(title)
    }

    pub fn pick(&mut self, title: Option<&str>) {
        self.active = title.map(str::to_string);
    }

    /// Pulled out into a window of its own (the level comes back to the middle if it was picked).
    pub fn pull_out(&mut self, title: &str) {
        self.torn.insert(title.to_string());
        if self.active.as_deref() == Some(title) {
            self.active = None;
        }
    }

    /// Back in the strip, and picked.
    pub fn dock(&mut self, title: &str) {
        self.torn.remove(title);
        self.active = Some(title.to_string());
    }

    /// A tab moved along the strip.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from < self.open.len() && to < self.open.len() {
            let t = self.open.remove(from);
            self.open.insert(to, t);
        }
    }
}

fn id() -> egui::Id {
    egui::Id::NULL.with("hearth editor shell")
}

pub fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut Shell) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Shell>(id())))
}

/// A tool asks before it draws (see `Shell::ask`).
pub fn shown(ctx: &egui::Context, title: impl AsRef<str>) -> bool {
    with(ctx, |s| s.ask(title.as_ref()))
}

/// What's in a tool's window fills it: docked, the whole middle (never a short strip with the level showing under
/// it); floating, the size it was given or dragged to.
pub fn fill(ui: &mut egui::Ui) {
    let size = ui.available_size_before_wrap();
    if size.x.is_finite() && size.y.is_finite() {
        ui.set_min_size(size);
    }
}

/// A tool's window, placed: docked, it fills the editor's middle; pulled out, it floats where it's put.
pub fn place<'a>(ctx: &egui::Context, w: egui::Window<'a>, title: impl AsRef<str>) -> egui::Window<'a> {
    let (torn, area) = with(ctx, |s| (s.torn.contains(title.as_ref()), s.area));
    match (torn, area) {
        (false, Some(r)) => w.title_bar(false).collapsible(false).resizable(false).movable(false).fixed_rect(r),
        _ => w,
    }
}

/// The strip: the level, then each open tool (click to pick; drag one down or use its menu to pull it out; drag
/// along to move it). Pulled-out tabs are marked and their menu puts them back.
pub fn strip(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let shell = with(&ctx, |s| s.clone());
    ui.horizontal(|ui| {
        let tab = |ui: &mut egui::Ui, on: bool, text: &str| {
            let b = egui::Button::new(egui::RichText::new(text).color(if on { crate::look::TEXT } else { crate::look::DIM })).fill(if on { crate::look::RAISED } else { egui::Color32::TRANSPARENT }).corner_radius(egui::CornerRadius::same(8)).sense(egui::Sense::click_and_drag());
            ui.add(b)
        };
        if tab(ui, shell.active.is_none(), "Level").clicked() {
            with(&ctx, |s| s.pick(None));
        }
        for (k, t) in shell.open.iter().enumerate() {
            let torn = shell.torn.contains(t);
            let r = tab(ui, shell.active.as_deref() == Some(t.as_str()), &if torn { format!("{t} ⧉") } else { t.clone() });
            if r.clicked() {
                with(&ctx, |s| if torn { s.dock(t) } else { s.pick(Some(t)) });
            }
            if r.drag_stopped() {
                let d = r.drag_delta();
                let total = ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()).map(|(a, b)| b - a)).unwrap_or(d);
                if total.y > 40.0 && !torn {
                    with(&ctx, |s| s.pull_out(t));
                } else if total.x.abs() > 40.0 {
                    let to = (k as i32 + (total.x / 90.0).round() as i32).clamp(0, shell.open.len() as i32 - 1) as usize;
                    with(&ctx, |s| s.move_tab(k, to));
                }
            }
            r.context_menu(|ui| {
                if torn {
                    if ui.button("Put back in a tab").clicked() {
                        with(&ctx, |s| s.dock(t));
                        ui.close();
                    }
                } else if ui.button("Pull out into a window").clicked() {
                    with(&ctx, |s| s.pull_out(t));
                    ui.close();
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_open_as_tabs_and_pull_out_into_windows() {
        let area = egui::Rect::from_min_size(egui::pos2(0.0, 40.0), egui::vec2(1200.0, 700.0));
        let mut s = Shell::default();
        s.begin(area);
        // Opening a tool: a tab, picked.
        assert!(s.ask("Material"));
        s.begin(area);
        assert_eq!(s.open, vec!["Material".to_string()]);
        assert_eq!(s.active.as_deref(), Some("Material"));
        // A second tool: picked; the first waits (not drawn).
        assert!(s.ask("Cinematics"));
        assert!(!s.ask("Material"), "the first tool waits while the second is picked");
        s.begin(area);
        assert_eq!(s.open, vec!["Material".to_string(), "Cinematics".to_string()]);
        // The level tab: no tool on show.
        s.pick(None);
        assert!(!s.ask("Material") && !s.ask("Cinematics"));
        s.begin(area);
        // Pulled out: on show whatever is picked, floating.
        s.pull_out("Material");
        assert!(s.ask("Material"));
        assert!(!s.ask("Cinematics"));
        s.begin(area);
        s.pick(Some("Cinematics"));
        assert!(s.ask("Material") && s.ask("Cinematics"), "a pulled-out tool stays open beside the picked tab");
        s.begin(area);
        // Put back: docked and picked.
        s.dock("Material");
        assert_eq!(s.active.as_deref(), Some("Material"));
        assert!(s.ask("Material") && !s.ask("Cinematics"));
        s.begin(area);
        // Moving a tab along the strip.
        s.move_tab(0, 1);
        assert_eq!(s.open, vec!["Cinematics".to_string(), "Material".to_string()]);
        // A tool that closed (stopped asking) leaves the strip; the level comes back if it was picked.
        s.ask("Cinematics");
        s.begin(area);
        assert_eq!(s.open, vec!["Cinematics".to_string()]);
        assert_eq!(s.active, None);
        assert_eq!(s.area, Some(area));
    }

    #[test]
    fn a_docked_tool_fills_the_middle_and_a_pulled_out_one_floats() {
        let ctx = egui::Context::default();
        let area = egui::Rect::from_min_size(egui::pos2(10.0, 50.0), egui::vec2(800.0, 500.0));
        with(&ctx, |s| s.begin(area));
        assert!(shown(&ctx, "Physics"));
        with(&ctx, |s| s.begin(area));
        let _docked = place(&ctx, egui::Window::new("Physics"), "Physics");
        with(&ctx, |s| s.pull_out("Physics"));
        assert!(shown(&ctx, "Physics"));
        assert!(with(&ctx, |s| s.torn.contains("Physics")));
    }
}
