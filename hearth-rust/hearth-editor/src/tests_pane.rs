//! The Tests window (Hearth's HearthTestsPane, O3DE's test runner for game makers): runs the project's test
//! scripts (`*.test.hs`, their `test_…` functions with `expect`) and checks every level loads cleanly, with what
//! passed, what failed and why.

use hearth_game::testing::{run_all, TestResult};

use crate::Editor;

#[derive(Default)]
pub struct TestsPane {
    pub results: Option<Vec<TestResult>>,
    pub only_failed: bool,
    /// What the last runs saw (for Run what changed).
    pub impact: hearth_game::testing::Impact,
}

impl Editor {
    /// Runs every test in the project folder (the Tests window's Run all).
    pub fn run_tests(&mut self) -> Vec<TestResult> {
        let r = run_all(&self.folder);
        let failed = r.iter().filter(|t| !t.passed).count();
        self.note(if r.is_empty() { "no tests found (write a name.test.hs with test_… functions)".to_string() } else { format!("tests: {} passed, {failed} failed", r.len() - failed) });
        r
    }

    pub(crate) fn tests_box(&mut self, ui: &mut egui::Ui) {
        let Some(mut pane) = self.tests.take() else { return };
        let mut open = true;
        let mut run = pane.results.is_none();
        if crate::tabs::shown(ui.ctx(), "Tests") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Tests").open(&mut open).default_width(560.0).fade_in(false), "Tests").show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Run all").clicked() {
                        run = true;
                    }
                    if ui.button("Run what changed").on_hover_text("Only tests whose scripts, the scripts they test, or the files they name changed (and any that failed)").clicked() {
                        let (results, ran) = hearth_game::testing::run_changed(&self.folder, &mut pane.impact);
                        self.notes.push(format!("ran {ran} again; {} kept from before", results.len().saturating_sub(ran)));
                        pane.results = Some(results);
                    }
                    ui.checkbox(&mut pane.only_failed, "Only what failed");
                });
                ui.weak("Test scripts are name.test.hs files: each fn test_something() { expect(…, \"what should be true\") }. Every level is checked too.");
                if let Some(results) = &pane.results {
                    let failed = results.iter().filter(|t| !t.passed).count();
                    ui.label(format!("{} passed, {failed} failed", results.len() - failed));
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        egui::Grid::new("tests").striped(true).num_columns(3).show(ui, |ui| {
                            for t in results.iter().filter(|t| !pane.only_failed || !t.passed) {
                                if t.passed {
                                    ui.colored_label(egui::Color32::from_rgb(0x8C, 0xD8, 0x8C), "passed");
                                } else {
                                    ui.colored_label(egui::Color32::from_rgb(0xF0, 0x7A, 0x6A), "failed");
                                }
                                ui.monospace(&t.name);
                                ui.weak(if t.passed { format!("{:.1} ms", t.ms) } else { t.message.clone() });
                                ui.end_row();
                            }
                        });
                    });
                }
            });
        }
        if run {
            pane.results = Some(self.run_tests());
        }
        if open {
            self.tests = Some(pane);
        }
    }
}
