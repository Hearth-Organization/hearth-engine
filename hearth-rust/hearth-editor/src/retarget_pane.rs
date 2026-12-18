//! The retarget chains editor (UE's IK Retargeter chain mapping, our own way): each chain of a motion's joints
//! beside the character's bones it drives, every joint picked from a drop-down of the ones that exist, whether the
//! chain reaches (IK) and keeps planted feet, chains added and taken away, and what doesn't fit said in plain words.

use hearth_game::retarget_chains::{Chain, ChainMap};

/// Draws the chain map; gives whether anything changed. `source`: the motion's joint names; `target`: the
/// character's humanoid bone names; `problems`: what `ChainMap::check` said (shown under the table).
pub fn chain_map_ui(ui: &mut egui::Ui, map: &mut ChainMap, source: &[String], target: &[String], problems: &[String]) -> bool {
    let mut changed = false;
    let mut remove = None;
    ui.heading("Retarget chains");
    for (k, chain) in map.chains.iter_mut().enumerate() {
        ui.push_id(k, |ui| {
            ui.horizontal(|ui| {
                changed |= ui.text_edit_singleline(&mut chain.name).changed();
                changed |= ui.checkbox(&mut chain.ik, "Reach (IK)").on_hover_text("The hand or foot goes where the motion's did, scaled to this character").changed();
                changed |= ui.checkbox(&mut chain.contacts, "Planted feet").on_hover_text("While the motion's foot is planted, this character's stays exactly there").changed();
                if ui.button("Take away").clicked() {
                    remove = Some(k);
                }
            });
            let rows = chain.source.len().max(chain.target.len());
            egui::Grid::new("joints").num_columns(3).show(ui, |ui| {
                for r in 0..rows {
                    // A side that's shorter shows an empty pick (nothing is added until one is picked).
                    changed |= pick_at(ui, ("src", r), &mut chain.source, r, source, "the motion's joint");
                    ui.label("drives");
                    changed |= pick_at(ui, ("tgt", r), &mut chain.target, r, target, "the character's bone");
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Add a joint").clicked() {
                    chain.source.push(String::new());
                    chain.target.push(String::new());
                    changed = true;
                }
                let can_remove = rows > 1;
                if ui.add_enabled(can_remove, egui::Button::new("Take the last joint off")).on_disabled_hover_text("A chain needs at least one joint").clicked() {
                    chain.source.pop();
                    chain.target.pop();
                    changed = true;
                }
            });
            ui.separator();
        });
    }
    if let Some(k) = remove {
        map.chains.remove(k);
        changed = true;
    }
    if ui.button("Add a chain").clicked() {
        map.chains.push(Chain { name: format!("Chain {}", map.chains.len() + 1), source: vec![String::new()], target: vec![String::new()], ik: false, contacts: false });
        changed = true;
    }
    if problems.is_empty() {
        ui.label("Every chain fits.");
    } else {
        for p in problems {
            ui.colored_label(egui::Color32::from_rgb(230, 120, 90), p);
        }
    }
    changed
}

fn pick_at(ui: &mut egui::Ui, id: (&str, usize), list: &mut Vec<String>, r: usize, options: &[String], what: &str) -> bool {
    let mut value = list.get(r).cloned().unwrap_or_default();
    if !pick(ui, id, &mut value, options, what) {
        return false;
    }
    while list.len() <= r {
        list.push(String::new());
    }
    list[r] = value;
    true
}

fn pick(ui: &mut egui::Ui, id: (&str, usize), value: &mut String, options: &[String], what: &str) -> bool {
    let mut changed = false;
    let shown = if value.is_empty() { format!("pick {what}") } else { value.clone() };
    egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
        for o in options {
            changed |= ui.selectable_value(value, o.clone(), o.as_str()).changed();
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chain_editor_shows_every_chain_and_says_what_doesnt_fit() {
        let mut map = ChainMap { chains: vec![Chain { name: "Left leg".into(), source: vec!["LeftUpLeg".into(), "LeftLeg".into()], target: vec!["leftUpperLeg".into()], ik: true, contacts: true }] };
        let ctx = egui::Context::default();
        let mut changed = true;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            changed = chain_map_ui(ui, &mut map, &["LeftUpLeg".into(), "LeftLeg".into()], &["leftUpperLeg".into(), "leftLowerLeg".into()], &["Left leg: 2 of the motion's joints for 1 of the character's bones".into()]);
        });
        out.textures_delta.clear();
        assert!(!changed, "nothing changes by itself");
        // The shorter side shows an empty pick and isn't padded by itself.
        assert_eq!(map.chains[0].target.len(), 1);
    }
}
