//! Touch screens (O3DE's touch input, Gestures and VirtualGamepad): fingers on the screen, the gestures they make,
//! and an on-screen controller for handhelds and tablets. Kept in `Input::touch`; the window reports touches.
//!
//! Distances are a share of the screen's shorter side, so a swipe is the same swipe on a phone and a TV.

use std::collections::{BTreeMap, HashMap};

use glam::Vec2;
use hearth_world::World;

use crate::input::PadButton;

/// A finger on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchPoint {
    pub at: Vec2,
    pub start: Vec2,
    /// When it went down (Input's clock).
    pub since: f32,
    /// The furthest it has been from where it started (pixels).
    pub wandered: f32,
}

/// What fingers did this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    /// A quick touch that didn't move.
    Tap { at: Vec2 },
    /// Two taps close together.
    DoubleTap { at: Vec2 },
    /// Held still for half a second (fires once, while still held).
    LongPress { at: Vec2 },
    /// A quick stroke: where it went (`dir` is one of up, down, left, right as a unit vector; y down like the screen).
    Swipe { from: Vec2, to: Vec2, dir: Vec2 },
    /// Two fingers moving apart (`scale` above 1) or together, about `center`, this frame.
    Pinch { center: Vec2, scale: f32 },
    /// Two fingers moving together the same way this frame (pixels).
    TwoFingerDrag { delta: Vec2 },
}

/// The on-screen controller: a stick wherever the left thumb lands on the left part of the screen, and buttons on
/// the right. Positions are shares of the screen (0,0 top left, 1,1 bottom right); sizes are shares of its height.
#[derive(Clone, Debug, PartialEq)]
pub struct VirtualPad {
    pub enabled: bool,
    /// The stick takes touches that start left of this (share of the width).
    pub stick_area: f32,
    /// How far the thumb moves for a full push.
    pub stick_radius: f32,
    pub buttons: Vec<(PadButton, Vec2, f32, &'static str)>,
}

impl Default for VirtualPad {
    fn default() -> VirtualPad {
        VirtualPad {
            enabled: false,
            stick_area: 0.45,
            stick_radius: 0.12,
            buttons: vec![
                (PadButton::South, Vec2::new(0.86, 0.82), 0.07, "A"),
                (PadButton::East, Vec2::new(0.94, 0.68), 0.07, "B"),
                (PadButton::West, Vec2::new(0.78, 0.68), 0.07, "X"),
                (PadButton::North, Vec2::new(0.86, 0.54), 0.07, "Y"),
                (PadButton::Start, Vec2::new(0.95, 0.08), 0.05, "≡"),
            ],
        }
    }
}

/// What the on-screen controller changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadChange {
    /// The stick, -1 to 1 each way (up is +y, as a real stick).
    Stick(Vec2),
    Button(PadButton, bool),
}

#[derive(Clone, Debug, Default)]
pub struct Touches {
    pub points: BTreeMap<u64, TouchPoint>,
    gestures: Vec<Gesture>,
    last_tap: Option<(Vec2, f32)>,
    two: Option<(f32, Vec2)>,
    long_done: Vec<u64>,
    pub pad: VirtualPad,
    stick: Option<u64>,
    held_buttons: HashMap<u64, PadButton>,
}

const TAP_TIME: f32 = 0.3;
const LONG_TIME: f32 = 0.5;
const DOUBLE_TIME: f32 = 0.35;
const STILL: f32 = 0.025;
const SWIPE: f32 = 0.08;
const SWIPE_TIME: f32 = 0.5;

impl Touches {
    pub fn gestures(&self) -> &[Gesture] {
        &self.gestures
    }

    /// Where the on-screen stick started and where the thumb is (pixels), while it's held.
    pub fn stick_touch(&self) -> Option<(Vec2, Vec2)> {
        self.stick.and_then(|id| self.points.get(&id)).map(|p| (p.start, p.at))
    }

    /// The on-screen buttons held now.
    pub fn buttons_held(&self) -> Vec<PadButton> {
        self.held_buttons.values().copied().collect()
    }

    fn unit(screen: Vec2) -> f32 {
        screen.x.min(screen.y).max(1.0)
    }

    pub(crate) fn down(&mut self, id: u64, at: Vec2, now: f32, screen: Vec2) -> Option<PadChange> {
        self.points.insert(id, TouchPoint { at, start: at, since: now, wandered: 0.0 });
        self.two = None;
        if self.pad.enabled {
            let rel = at / screen;
            if let Some((b, _, _, _)) = self.pad.buttons.iter().find(|(_, c, r, _)| ((rel - *c) * Vec2::new(screen.x / screen.y, 1.0)).length() <= *r) {
                self.held_buttons.insert(id, *b);
                return Some(PadChange::Button(*b, true));
            }
            if rel.x < self.pad.stick_area && self.stick.is_none() {
                self.stick = Some(id);
                return Some(PadChange::Stick(Vec2::ZERO));
            }
        }
        None
    }

    pub(crate) fn moved(&mut self, id: u64, at: Vec2, screen: Vec2) -> Option<PadChange> {
        let before: Vec<(u64, Vec2)> = self.free_points().map(|(i, p)| (i, p.at)).collect();
        let p = self.points.get_mut(&id)?;
        p.at = at;
        p.wandered = p.wandered.max(at.distance(p.start));
        if self.stick == Some(id) {
            let v = (at - p.start) / (self.pad.stick_radius * screen.y).max(1.0);
            let v = v.clamp_length_max(1.0);
            return Some(PadChange::Stick(Vec2::new(v.x, -v.y)));
        }
        // Two free fingers: pinch and drag.
        let now: Vec<Vec2> = self.free_points().map(|(_, p)| p.at).collect();
        if now.len() == 2 && before.len() == 2 {
            let (d, c) = (now[0].distance(now[1]), (now[0] + now[1]) * 0.5);
            if let Some((d0, c0)) = self.two {
                if d0 > 1.0 && (d / d0 - 1.0).abs() > 1e-4 {
                    self.gestures.push(Gesture::Pinch { center: c, scale: d / d0 });
                }
                if c.distance(c0) > 0.0 {
                    self.gestures.push(Gesture::TwoFingerDrag { delta: c - c0 });
                }
            }
            self.two = Some((d, c));
        }
        None
    }

    fn free_points(&self) -> impl Iterator<Item = (u64, &TouchPoint)> {
        self.points.iter().filter(|(i, _)| self.stick != Some(**i) && !self.held_buttons.contains_key(i)).map(|(i, p)| (*i, p))
    }

    pub(crate) fn up(&mut self, id: u64, at: Vec2, now: f32, screen: Vec2) -> Option<PadChange> {
        let p = self.points.remove(&id)?;
        self.long_done.retain(|&i| i != id);
        self.two = None;
        if self.stick == Some(id) {
            self.stick = None;
            return Some(PadChange::Stick(Vec2::ZERO));
        }
        if let Some(b) = self.held_buttons.remove(&id) {
            return Some(PadChange::Button(b, false));
        }
        let u = Self::unit(screen);
        let wandered = p.wandered.max(at.distance(p.start));
        let took = now - p.since;
        // Only single-finger strokes make taps and swipes.
        if !self.points.is_empty() {
            return None;
        }
        if wandered <= STILL * u && took <= TAP_TIME {
            match self.last_tap {
                Some((where_, when)) if now - when <= DOUBLE_TIME && where_.distance(at) <= STILL * 2.0 * u => {
                    self.gestures.push(Gesture::DoubleTap { at });
                    self.last_tap = None;
                }
                _ => {
                    self.gestures.push(Gesture::Tap { at });
                    self.last_tap = Some((at, now));
                }
            }
        } else if took <= SWIPE_TIME && at.distance(p.start) >= SWIPE * u {
            let d = at - p.start;
            let dir = if d.x.abs() >= d.y.abs() { Vec2::new(d.x.signum(), 0.0) } else { Vec2::new(0.0, d.y.signum()) };
            self.gestures.push(Gesture::Swipe { from: p.start, to: at, dir });
        }
        None
    }

    pub(crate) fn advance(&mut self, now: f32, screen: Vec2) {
        let u = Self::unit(screen);
        let long: Vec<(u64, Vec2)> = self.free_points().filter(|(i, p)| now - p.since >= LONG_TIME && p.wandered <= STILL * u && !self.long_done.contains(i)).map(|(i, p)| (i, p.at)).collect();
        for (id, at) in long {
            self.long_done.push(id);
            self.gestures.push(Gesture::LongPress { at });
        }
    }

    pub(crate) fn end_frame(&mut self) {
        self.gestures.clear();
    }

    pub(crate) fn cancel_all(&mut self) {
        self.points.clear();
        self.stick = None;
        self.held_buttons.clear();
        self.two = None;
        self.long_done.clear();
    }
}

/// Draws the on-screen controller when it's on (an interface layer Game::new adds).
pub fn layer(ui: &mut egui::Ui, w: &mut World) {
    let Some(input) = w.resource::<crate::Input>() else { return };
    let t = &input.touch;
    if !t.pad.enabled {
        return;
    }
    let screen = ui.ctx().content_rect();
    let (sw, sh) = (screen.width(), screen.height());
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("virtual pad")));
    let faint = egui::Color32::from_white_alpha(40);
    let line = egui::Stroke::new(2.0, egui::Color32::from_white_alpha(110));
    // Pixels from the window are physical; egui's are points.
    let ppp = ui.ctx().pixels_per_point().max(0.1);
    let to_pt = |p: Vec2| egui::pos2(p.x / ppp, p.y / ppp);
    let r = t.pad.stick_radius * sh;
    match t.stick_touch() {
        Some((start, at)) => {
            painter.circle(to_pt(start), r, faint, line);
            let knob = start + (at - start).clamp_length_max(r * ppp);
            painter.circle_filled(to_pt(knob), r * 0.45, egui::Color32::from_white_alpha(120));
        }
        None => {
            let c = egui::pos2(sw * 0.16, sh * 0.72);
            painter.circle(c, r, faint, line);
            painter.circle_filled(c, r * 0.45, egui::Color32::from_white_alpha(60));
        }
    }
    let held = t.buttons_held();
    for (b, at, size, label) in &t.pad.buttons {
        let c = egui::pos2(at.x * sw, at.y * sh);
        let fill = if held.contains(b) { egui::Color32::from_white_alpha(140) } else { faint };
        painter.circle(c, size * sh, fill, line);
        painter.text(c, egui::Align2::CENTER_CENTER, *label, egui::FontId::proportional(size * sh * 0.8), egui::Color32::WHITE);
    }
}
