//! The Tests window (Hearth's HearthTestsPane, O3DE's test runner for game makers): runs the project's test
//! scripts (`*.test.hs`, their `test_…` functions with `expect`) and checks every level loads cleanly, with what
//! passed, what failed and why.

use hearth_game::testing::{run_all, TestResult};

use crate::look;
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
        let mut changed_only = false;
        let level = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "no level open".into());
        // Laid out as the approved screens: the flame and what it's about, its buttons on the right, then cards.
        if crate::tabs::shown(ui.ctx(), "Tests") {
            crate::tabs::place(ui.ctx(), egui::Window::new("Tests").title_bar(false).default_size([720.0, 560.0]).fade_in(false), "Tests").show(ui.ctx(), |ui| {
                crate::tabs::fill(ui);
                ui.horizontal(|ui| {
                    let _ = look::flame_tile(ui, 30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Tests").strong().color(look::TEXT));
                        ui.label(egui::RichText::new(format!("The project's test scripts and every level · {level}")).small().color(look::DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(look::pill_button("Close")).clicked() {
                            open = false;
                        }
                        if ui.add(look::ember_button("Run all")).clicked() {
                            run = true;
                        }
                        if ui.add(look::pill_button("Run what changed")).on_hover_text("Only tests whose scripts, the scripts they test, or the files they name changed (and any that failed)").clicked() {
                            changed_only = true;
                        }
                    });
                });
                ui.add_space(8.0);
                let (passed, failed, ms) = pane.results.as_ref().map(|r| (r.iter().filter(|t| t.passed).count(), r.iter().filter(|t| !t.passed).count(), r.iter().map(|t| t.ms).sum::<f32>())).unwrap_or((0, 0, 0.0));
                // the three numbers, as the approved screens' stat cards
                ui.columns(3, |cols| {
                    let stat = |ui: &mut egui::Ui, n: String, what: &str, colour: egui::Color32| {
                        look::card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(egui::RichText::new(n).size(24.0).strong().color(colour));
                            ui.label(egui::RichText::new(what).small().color(look::DIM));
                        });
                    };
                    stat(&mut cols[0], passed.to_string(), "passed", look::GOOD_TEXT);
                    stat(&mut cols[1], failed.to_string(), "failed", if failed > 0 { look::BAD } else { look::DIM });
                    stat(&mut cols[2], format!("{ms:.0} ms"), "to run them all", look::TEXT);
                });
                ui.add_space(8.0);
                look::card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Results").strong().color(look::TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let _ = crate::package_pane::toggle(ui, &mut pane.only_failed);
                            ui.label(egui::RichText::new("Only what failed").small().color(look::SOFT));
                        });
                    });
                    ui.add_space(4.0);
                    match &pane.results {
                        None => {
                            ui.label(egui::RichText::new("Running…").color(look::DIM));
                        }
                        Some(results) if results.is_empty() => {
                            ui.label(egui::RichText::new("No tests yet. Write a name.test.hs with test_… functions; every level is checked too.").color(look::DIM));
                        }
                        Some(results) => {
                            egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                                for t in results.iter().filter(|t| !pane.only_failed || !t.passed) {
                                    let fill = if t.passed { egui::Color32::TRANSPARENT } else { egui::Color32::from_rgba_unmultiplied(255, 122, 102, 20) };
                                    egui::Frame::new().fill(fill).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            let _ = look::chip(ui, if t.passed { "Passed" } else { "Failed" }, if t.passed { look::GOOD_TEXT } else { look::BAD });
                                            ui.vertical(|ui| {
                                                ui.label(egui::RichText::new(&t.name).monospace().color(look::TEXT));
                                                if !t.passed {
                                                    ui.label(egui::RichText::new(&t.message).small().color(egui::Color32::from_rgb(0xFF, 0xD9, 0xCC)));
                                                }
                                            });
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.label(egui::RichText::new(format!("{:.1} ms", t.ms)).monospace().small().color(look::DIM));
                                            });
                                        });
                                    });
                                }
                            });
                        }
                    }
                });
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Test scripts are name.test.hs files: each fn test_something() { expect(…, \"what should be true\") }.").small().color(look::FAINT));
            });
        }
        if changed_only {
            let (results, ran) = hearth_game::testing::run_changed(&self.folder, &mut pane.impact);
            self.notes.push(format!("ran {ran} again; {} kept from before", results.len().saturating_sub(ran)));
            pane.results = Some(results);
        }
        if run {
            pane.results = Some(self.run_tests());
        }
        if open {
            self.tests = Some(pane);
        }
    }
}
