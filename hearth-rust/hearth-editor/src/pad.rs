//! Game controllers in the editor's panels: the D-pad moves the focus (as the arrow keys do), the bumpers step
//! through every control (as Tab and Shift+Tab do), A presses the control in focus (Enter) and B backs out
//! (Escape). So a panel can be used with a controller alone, on a handheld or the TV. Not while playing: the game
//! has the controller then.

/// The key a controller button stands for (with Shift for the left bumper).
pub fn key_for(button: gilrs::Button) -> Option<(egui::Key, egui::Modifiers)> {
    use gilrs::Button as B;
    let plain = egui::Modifiers::NONE;
    Some(match button {
        B::DPadUp => (egui::Key::ArrowUp, plain),
        B::DPadDown => (egui::Key::ArrowDown, plain),
        B::DPadLeft => (egui::Key::ArrowLeft, plain),
        B::DPadRight => (egui::Key::ArrowRight, plain),
        B::RightTrigger => (egui::Key::Tab, plain),
        B::LeftTrigger => (egui::Key::Tab, egui::Modifiers::SHIFT),
        B::South => (egui::Key::Enter, plain),
        B::East => (egui::Key::Escape, plain),
        _ => return None,
    })
}

/// The key events for a button pressed (true) or let go (false).
pub fn events_for(button: gilrs::Button, pressed: bool) -> Vec<egui::Event> {
    key_for(button).map(|(key, modifiers)| vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]).unwrap_or_default()
}

/// The controllers plugged in (none when they can't be read here: the mouse, keyboard and touch still work).
pub struct Pads(Option<gilrs::Gilrs>);

impl Pads {
    pub fn new() -> Pads {
        Pads(gilrs::Gilrs::new().ok())
    }

    /// Everything the controllers did since the last frame, as key events for the panels.
    pub fn events(&mut self) -> Vec<egui::Event> {
        let mut out = Vec::new();
        let Some(g) = &mut self.0 else { return out };
        while let Some(gilrs::Event { event, .. }) = g.next_event() {
            match event {
                gilrs::EventType::ButtonPressed(b, _) => out.extend(events_for(b, true)),
                gilrs::EventType::ButtonReleased(b, _) => out.extend(events_for(b, false)),
                _ => {}
            }
        }
        out
    }
}

impl Default for Pads {
    fn default() -> Pads {
        Pads::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_buttons_move_the_focus_and_press_what_is_in_it() {
        assert_eq!(key_for(gilrs::Button::DPadDown), Some((egui::Key::ArrowDown, egui::Modifiers::NONE)));
        assert_eq!(key_for(gilrs::Button::RightTrigger), Some((egui::Key::Tab, egui::Modifiers::NONE)));
        assert_eq!(key_for(gilrs::Button::LeftTrigger), Some((egui::Key::Tab, egui::Modifiers::SHIFT)));
        assert_eq!(key_for(gilrs::Button::South), Some((egui::Key::Enter, egui::Modifiers::NONE)));
        assert_eq!(key_for(gilrs::Button::East), Some((egui::Key::Escape, egui::Modifiers::NONE)));
        assert_eq!(key_for(gilrs::Button::Mode), None);
        assert_eq!(events_for(gilrs::Button::South, true).len(), 1);
        assert!(events_for(gilrs::Button::Mode, true).is_empty());
    }
}
