//! The military HUD (Noclip Protocol's approved Player HUD, Nov 26: visor corners, the compass tape, the level and
//! the way to the forward base, pickups, the Foundation order and the radio, the squad, the crosshair and an
//! interact prompt, the wrist unit with heart rate, health, stamina and sanity, the weapon with its rounds, and the
//! quick slots) as a game UI canvas, every part bound to a game value or words so the game drives it. Laid out on
//! the approved 1280 × 720 picture (its blocks drawn at 85 %, each from its own corner) at 1.5 × for 1920 × 1080;
//! the pictures (the visor's frame, the icons) are the mockup's own, written beside the canvas file.

use std::path::{Path, PathBuf};

use crate::canvas::{Canvas, Element, Kind};

/// The pictures the HUD uses (file name, PNG), written beside its canvas.
pub const PICTURES: [(&str, &[u8]); 16] = [
    ("visor.png", include_bytes!("../assets/military-hud/visor.png")),
    ("vignette.png", include_bytes!("../assets/military-hud/vignette.png")),
    ("level.png", include_bytes!("../assets/military-hud/level.png")),
    ("base.png", include_bytes!("../assets/military-hud/base.png")),
    ("base-marker.png", include_bytes!("../assets/military-hud/base-marker.png")),
    ("squad-marker.png", include_bytes!("../assets/military-hud/squad-marker.png")),
    ("radio.png", include_bytes!("../assets/military-hud/radio.png")),
    ("crosshair.png", include_bytes!("../assets/military-hud/crosshair.png")),
    ("field-unit.png", include_bytes!("../assets/military-hud/field-unit.png")),
    ("heartbeat.png", include_bytes!("../assets/military-hud/heartbeat.png")),
    ("pistol.png", include_bytes!("../assets/military-hud/pistol.png")),
    ("ammo.png", include_bytes!("../assets/military-hud/ammo.png")),
    ("slot-q.png", include_bytes!("../assets/military-hud/slot-q.png")),
    ("slot-b.png", include_bytes!("../assets/military-hud/slot-b.png")),
    ("slot-g.png", include_bytes!("../assets/military-hud/slot-g.png")),
    ("slot-h.png", include_bytes!("../assets/military-hud/slot-h.png")),
];

/// The folder its pictures go in (beside the canvas file).
pub const FOLDER: &str = "military-hud";

/// Sample values and words for trying it (the approved picture's): "name value, name words".
pub const SAMPLES: &str = "hud.level LEVEL 0, hud.place THE LOBBY · UNSTABLE · DEPTH 1, hud.base FORWARD BASE · 34 m · NW, hud.pickup.0 +3 SCRAP · BACKPACK 14 / 20, hud.pickup.1 FOUNDATION DOCUMENT · 1 / 3, player.heading 354, order.title Recover 3 Foundation documents, order.reward +60 RP, order.done 1, order.of 3, order.count 1 / 3, radio.channel CH 3 · EPSILON-6, radio.when 0:04 AGO, radio.who HOLLIS:, radio.words Lights are dying past the east hall. Stay together., squad.0.name Agt. Hollis, squad.0.state 12 m · 94, squad.1.name Dr. ████, squad.1.state 41 m · 60, squad.2.name Agt. Reyes, squad.2.state NO SIGNAL, prompt.key E, prompt.do Pick up, prompt.what Almond Water · backpack 14 / 20, unit.name FIELD UNIT · AGT. 4417, unit.time 21:42, player.bpm 88, player.health 82, player.stamina 64, player.sanity 71, player.sanity.words STEADY · 71, unit.backpack BACKPACK 14 / 20, unit.light LIGHT 3:00, unit.rad RAD 0.1, weapon.mode SEMI, weapon.name SERVICE PISTOL, weapon.rounds 9, weapon.magazine 12, weapon.spare / 36, slot.q 5, slot.b 2, slot.g 3, slot.h 1";

/// 1.5 × the approved picture, its blocks at 85 %.
const K: f32 = 1.275;

/// A colour from its sRGB hex (as the mockup writes it) into the canvas's linear colour.
fn hex(rgb: u32, alpha: f32) -> [f32; 4] {
    let c = |v: u32| ((v & 0xFF) as f32 / 255.0).powf(2.2);
    [c(rgb >> 16), c(rgb >> 8), c(rgb), alpha]
}

const INK: u32 = 0xF3EAD0;
const BRIGHT: u32 = 0xFFF3C0;
const SOFT: u32 = 0xC9BF9A;
const OLIVE: u32 = 0x9AA36A;
const GREEN: u32 = 0x7FE0A0;
const YELLOW: u32 = 0xF0CF5A;
const RED: u32 = 0xFF8A78;

struct Hud {
    els: Vec<Element>,
}

impl Hud {
    fn push(&mut self, e: Element) {
        self.els.push(e);
    }

    /// A group hanging from a point of the screen (`anchor`, which is also the point of the group placed there),
    /// `at` how far from it in the approved picture's points, `size` in those points.
    fn group(&mut self, name: &str, anchor: [f32; 2], at: [f32; 2], size: [f32; 2]) {
        let off = [at[0] * K, at[1] * K];
        self.push(Element { name: name.into(), kind: Kind::Group, anchor, pivot: anchor, offset: off, size: [size[0] * K, size[1] * K], ..Element::default() });
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, parent: &str, name: &str, words: &str, at: [f32; 2], size: [f32; 2], pt: f32, rgb: u32, align: f32) {
        self.push(Element {
            name: name.into(),
            parent: parent.into(),
            kind: Kind::Text { text: words.into(), size: pt * K },
            offset: [at[0] * K, at[1] * K],
            size: [size[0] * K, size[1] * K],
            color: hex(rgb, 1.0),
            align,
            mono: true,
            ..Element::default()
        });
    }

    fn panel(&mut self, parent: &str, name: &str, at: [f32; 2], size: [f32; 2], color: [f32; 4]) {
        self.push(Element { name: name.into(), parent: parent.into(), kind: Kind::Panel, offset: [at[0] * K, at[1] * K], size: [size[0] * K, size[1] * K], color, ..Element::default() });
    }

    fn picture(&mut self, parent: &str, name: &str, file: &str, at: [f32; 2], size: [f32; 2]) {
        self.push(Element { name: name.into(), parent: parent.into(), kind: Kind::Picture { file: format!("{FOLDER}/{file}") }, offset: [at[0] * K, at[1] * K], size: [size[0] * K, size[1] * K], ..Element::default() });
    }

    /// A thin edge round a box (each side `w` points), in one colour.
    fn frame(&mut self, parent: &str, name: &str, at: [f32; 2], size: [f32; 2], w: f32, color: [f32; 4]) {
        let [x, y] = at;
        let [bw, bh] = size;
        self.panel(parent, &format!("{name} top"), [x, y], [bw, w], color);
        self.panel(parent, &format!("{name} bottom"), [x, y + bh - w], [bw, w], color);
        self.panel(parent, &format!("{name} left"), [x, y], [w, bh], color);
        self.panel(parent, &format!("{name} right"), [x + bw - w, y], [w, bh], color);
    }
}

/// The approved military HUD as a canvas (its pictures in `military-hud/`, see `install`).
pub fn canvas() -> Canvas {
    let mut h = Hud { els: Vec::new() };
    let dark = |a: f32| hex(0x0A0906, a);
    // The look over everything: the edges darkened, the visor's frame.
    h.push(Element { name: "Edges darkened".into(), kind: Kind::Picture { file: format!("{FOLDER}/vignette.png") }, anchor: [0.5, 0.5], pivot: [0.5, 0.5], size: [1920.0, 1080.0], ..Element::default() });
    h.push(Element { name: "Visor corners".into(), kind: Kind::Picture { file: format!("{FOLDER}/visor.png") }, anchor: [0.5, 0.5], pivot: [0.5, 0.5], size: [1920.0, 1080.0], ..Element::default() });

    // Top left: where you are, and what you just picked up.
    h.group("Where you are", [0.0, 0.0], [40.0, 32.0], [300.0, 170.0]);
    h.picture("Where you are", "Level icon", "level.png", [0.0, 2.0], [22.0, 22.0]);
    h.text("Where you are", "Level", "{hud.level}", [32.0, 0.0], [260.0, 26.0], 22.0, BRIGHT, 0.0);
    h.text("Where you are", "Place", "{hud.place}", [0.0, 30.0], [300.0, 16.0], 12.0, 0xE3D9B4, 0.0);
    h.picture("Where you are", "Base icon", "base.png", [0.0, 58.0], [14.0, 14.0]);
    h.text("Where you are", "Way to the base", "{hud.base}", [22.0, 56.0], [280.0, 18.0], 13.0, BRIGHT, 0.0);
    h.panel("Where you are", "Pickup backing", [0.0, 118.0], [250.0, 24.0], dark(0.55));
    h.panel("Where you are", "Pickup edge", [0.0, 118.0], [2.0, 24.0], hex(GREEN, 1.0));
    h.text("Where you are", "Pickup", "{hud.pickup.0}", [10.0, 118.0], [240.0, 24.0], 12.0, INK, 0.0);
    h.panel("Where you are", "Earlier pickup backing", [0.0, 148.0], [250.0, 24.0], dark(0.4 * 0.7));
    h.panel("Where you are", "Earlier pickup edge", [0.0, 148.0], [2.0, 24.0], hex(YELLOW, 0.7));
    h.text("Where you are", "Earlier pickup", "{hud.pickup.1}", [10.0, 148.0], [240.0, 24.0], 12.0, INK, 0.0);
    if let Some(e) = h.els.last_mut() {
        e.color[3] = 0.7;
    }

    // Top middle: the compass tape, with the base and a squad mate on it.
    h.push(Element {
        name: "Compass".into(),
        kind: Kind::Compass { heading: "player.heading".into(), size: 12.0 * K },
        anchor: [0.5, 0.0],
        pivot: [0.5, 0.0],
        offset: [0.0, 26.0 * K],
        size: [500.0 * K, 44.0 * K + 12.0 * K * 1.8],
        color: hex(INK, 1.0),
        ..Element::default()
    });
    h.push(Element { name: "Base on the compass".into(), kind: Kind::Picture { file: format!("{FOLDER}/base-marker.png") }, anchor: [0.5, 0.0], pivot: [0.5, 0.0], offset: [(169.0 + 6.0 - 250.0) * K, (26.0 + 30.0) * K], size: [12.0 * K, 12.0 * K], ..Element::default() });
    h.push(Element { name: "Squad mate on the compass".into(), kind: Kind::Picture { file: format!("{FOLDER}/squad-marker.png") }, anchor: [0.5, 0.0], pivot: [0.5, 0.0], offset: [(356.5 + 6.0 - 250.0) * K, (26.0 + 30.0) * K], size: [12.0 * K, 12.0 * K], ..Element::default() });

    // Top right: the Foundation order, the radio, the squad.
    h.group("Orders and radio", [1.0, 0.0], [-40.0, 32.0], [320.0, 250.0]);
    h.panel("Orders and radio", "Order backing", [0.0, 0.0], [320.0, 84.0], dark(0.62));
    h.panel("Orders and radio", "Order edge", [0.0, 0.0], [3.0, 84.0], hex(YELLOW, 1.0));
    h.text("Orders and radio", "Order heading", "FOUNDATION ORDER", [14.0, 10.0], [200.0, 14.0], 10.0, SOFT, 0.0);
    h.text("Orders and radio", "Order reward", "{order.reward}", [200.0, 10.0], [106.0, 14.0], 10.0, SOFT, 1.0);
    h.text("Orders and radio", "Order", "{order.title}", [14.0, 30.0], [292.0, 22.0], 14.0, BRIGHT, 0.0);
    h.push(Element { name: "Order progress".into(), parent: "Orders and radio".into(), kind: Kind::Bar { value: "order.done".into(), max: 3.0 }, offset: [14.0 * K, 64.0 * K], size: [250.0 * K, 4.0 * K], color: hex(YELLOW, 1.0), ..Element::default() });
    h.text("Orders and radio", "Order count", "{order.count}", [266.0, 58.0], [40.0, 16.0], 11.0, SOFT, 1.0);
    h.panel("Orders and radio", "Radio backing", [0.0, 92.0], [320.0, 62.0], dark(0.5));
    h.picture("Orders and radio", "Radio icon", "radio.png", [14.0, 100.0], [12.0, 12.0]);
    h.text("Orders and radio", "Radio channel", "{radio.channel}", [30.0, 99.0], [200.0, 14.0], 10.0, OLIVE, 0.0);
    h.text("Orders and radio", "Radio when", "{radio.when}", [220.0, 99.0], [86.0, 14.0], 10.0, OLIVE, 1.0);
    h.text("Orders and radio", "Radio speaker", "{radio.who}", [14.0, 118.0], [70.0, 16.0], 12.0, GREEN, 0.0);
    h.text("Orders and radio", "Radio words", "{radio.words}", [72.0, 118.0], [244.0, 32.0], 12.0, INK, 0.0);
    for (k, y) in [(0, 164.0), (1, 184.0), (2, 204.0)] {
        let lost = k == 2;
        h.text("Orders and radio", &format!("Squad {k} marker"), "▲", [4.0, y], [14.0, 16.0], 12.0, if lost { RED } else { GREEN }, 0.0);
        h.text("Orders and radio", &format!("Squad {k}"), &format!("{{squad.{k}.name}}"), [20.0, y], [180.0, 16.0], 12.0, if lost { RED } else { INK }, 0.0);
        h.text("Orders and radio", &format!("Squad {k} where"), &format!("{{squad.{k}.state}}"), [200.0, y], [116.0, 16.0], 12.0, if lost { RED } else { SOFT }, 1.0);
    }

    // The middle: the crosshair and what you can do here.
    h.push(Element { name: "Crosshair".into(), kind: Kind::Picture { file: format!("{FOLDER}/crosshair.png") }, anchor: [0.5, 0.5], pivot: [0.5, 0.5], size: [26.0 * K, 26.0 * K], ..Element::default() });
    h.group("Prompt", [0.5, 0.5], [0.0, 61.0], [300.0, 50.0]);
    h.frame("Prompt", "Prompt key box", [102.0, 0.0], [24.0, 24.0], 1.5, hex(INK, 1.0));
    h.text("Prompt", "Prompt key", "{prompt.key}", [102.0, 0.0], [24.0, 24.0], 11.0, INK, 0.5);
    h.text("Prompt", "Prompt does", "{prompt.do}", [134.0, 0.0], [160.0, 24.0], 13.0, INK, 0.0);
    h.text("Prompt", "Prompt what", "{prompt.what}", [0.0, 30.0], [300.0, 18.0], 12.0, SOFT, 0.5);

    // Bottom left: the wrist unit.
    h.group("Wrist unit", [0.0, 1.0], [40.0, -36.0], [330.0, 207.0]);
    h.push(Element { name: "Wrist unit backing".into(), parent: "Wrist unit".into(), kind: Kind::Panel, size: [330.0 * K, 207.0 * K], color: hex(0x1C1E14, 0.86), fade_to: Some(hex(0x0E0F0A, 0.86)), ..Element::default() });
    h.frame("Wrist unit", "Wrist unit edge", [0.0, 0.0], [330.0, 207.0], 1.0, hex(OLIVE, 0.55));
    h.panel("Wrist unit", "Corner top", [-1.0, -1.0], [14.0, 2.0], hex(YELLOW, 1.0));
    h.panel("Wrist unit", "Corner left", [-1.0, -1.0], [2.0, 14.0], hex(YELLOW, 1.0));
    h.panel("Wrist unit", "Corner bottom", [317.0, 206.0], [14.0, 2.0], hex(YELLOW, 1.0));
    h.panel("Wrist unit", "Corner right", [329.0, 194.0], [2.0, 14.0], hex(YELLOW, 1.0));
    h.picture("Wrist unit", "Unit icon", "field-unit.png", [14.0, 12.0], [14.0, 14.0]);
    h.text("Wrist unit", "Unit", "{unit.name}", [34.0, 12.0], [220.0, 14.0], 10.0, OLIVE, 0.0);
    h.text("Wrist unit", "Unit time", "{unit.time}", [250.0, 12.0], [66.0, 14.0], 10.0, OLIVE, 1.0);
    h.picture("Wrist unit", "Heart line", "heartbeat.png", [14.0, 34.0], [236.0, 32.0]);
    h.text("Wrist unit", "Heart rate", "{player.bpm}", [256.0, 34.0], [60.0, 20.0], 18.0, GREEN, 1.0);
    h.text("Wrist unit", "Heart rate unit", "BPM", [256.0, 54.0], [60.0, 12.0], 9.0, SOFT, 1.0);
    h.text("Wrist unit", "Health label", "HEALTH", [14.0, 76.0], [150.0, 14.0], 11.0, INK, 0.0);
    h.text("Wrist unit", "Health", "{player.health}", [166.0, 76.0], [150.0, 14.0], 11.0, INK, 1.0);
    h.push(Element { name: "Health blocks".into(), parent: "Wrist unit".into(), kind: Kind::Segments { value: "player.health".into(), max: 100.0, count: 10, gap: 3.0 * K }, offset: [14.0 * K, 95.0 * K], size: [302.0 * K, 10.0 * K], color: hex(INK, 1.0), pulse_below: 0.25, ..Element::default() });
    h.text("Wrist unit", "Stamina label", "STAMINA", [14.0, 115.0], [150.0, 14.0], 11.0, INK, 0.0);
    h.text("Wrist unit", "Stamina", "{player.stamina}", [166.0, 115.0], [150.0, 14.0], 11.0, INK, 1.0);
    h.panel("Wrist unit", "Stamina track", [14.0, 134.0], [302.0, 5.0], hex(INK, 0.15));
    h.push(Element { name: "Stamina bar".into(), parent: "Wrist unit".into(), kind: Kind::Bar { value: "player.stamina".into(), max: 100.0 }, offset: [14.0 * K, 134.0 * K], size: [302.0 * K, 5.0 * K], color: hex(YELLOW, 1.0), ..Element::default() });
    h.text("Wrist unit", "Sanity label", "SANITY", [14.0, 149.0], [150.0, 14.0], 11.0, INK, 0.0);
    h.text("Wrist unit", "Sanity", "{player.sanity.words}", [146.0, 149.0], [170.0, 14.0], 11.0, GREEN, 1.0);
    h.panel("Wrist unit", "Sanity track", [14.0, 168.0], [302.0, 5.0], hex(INK, 0.15));
    h.push(Element { name: "Sanity bar".into(), parent: "Wrist unit".into(), kind: Kind::Bar { value: "player.sanity".into(), max: 100.0 }, offset: [14.0 * K, 168.0 * K], size: [302.0 * K, 5.0 * K], color: hex(GREEN, 1.0), pulse_below: 0.25, ..Element::default() });
    h.panel("Wrist unit", "Sanity halfway", [165.0, 165.0], [1.0, 11.0], hex(INK, 0.6));
    h.text("Wrist unit", "Backpack", "{unit.backpack}", [14.0, 183.0], [110.0, 12.0], 10.0, SOFT, 0.0);
    h.text("Wrist unit", "Light", "{unit.light}", [120.0, 183.0], [90.0, 12.0], 10.0, SOFT, 0.5);
    h.text("Wrist unit", "Radiation", "{unit.rad}", [206.0, 183.0], [110.0, 12.0], 10.0, SOFT, 1.0);

    // Bottom right: the weapon and its rounds.
    h.group("Weapon", [1.0, 1.0], [-40.0, -104.0], [300.0, 126.0]);
    h.push(Element { name: "Weapon backing".into(), parent: "Weapon".into(), kind: Kind::Panel, size: [300.0 * K, 126.0 * K], color: dark(0.2), fade_to: Some(dark(0.72)), fade_across: true, ..Element::default() });
    h.panel("Weapon", "Weapon edge", [297.0, 0.0], [3.0, 126.0], hex(YELLOW, 1.0));
    h.text("Weapon", "Fire mode", "{weapon.mode}", [100.0, 12.0], [160.0, 14.0], 11.0, SOFT, 1.0);
    h.picture("Weapon", "Pistol icon", "pistol.png", [262.0, 6.0], [30.0, 30.0]);
    h.text("Weapon", "Weapon", "{weapon.name}", [14.0, 30.0], [272.0, 22.0], 16.0, INK, 1.0);
    h.text("Weapon", "Rounds", "{weapon.rounds}", [120.0, 54.0], [80.0, 42.0], 40.0, BRIGHT, 1.0);
    h.text("Weapon", "Spare rounds", "{weapon.spare}", [204.0, 66.0], [54.0, 24.0], 16.0, SOFT, 0.0);
    h.picture("Weapon", "Rounds icon", "ammo.png", [262.0, 70.0], [18.0, 18.0]);
    h.push(Element { name: "Rounds left".into(), parent: "Weapon".into(), kind: Kind::Segments { value: "weapon.rounds".into(), max: 12.0, count: 12, gap: 3.0 * K }, offset: [(286.0 - 105.0) * K, 100.0 * K], size: [105.0 * K, 16.0 * K], color: hex(INK, 1.0), ..Element::default() });

    // Bottom right, under it: the quick slots.
    h.group("Quick slots", [1.0, 1.0], [-40.0, -36.0], [226.0, 52.0]);
    for (k, (key, value, icon)) in [("Q", "slot.q", "slot-q.png"), ("B", "slot.b", "slot-b.png"), ("G", "slot.g", "slot-g.png"), ("H", "slot.h", "slot-h.png")].into_iter().enumerate() {
        let x = k as f32 * 58.0;
        h.panel("Quick slots", &format!("Slot {key}"), [x, 0.0], [52.0, 52.0], dark(0.62));
        h.frame("Quick slots", &format!("Slot {key} edge"), [x, 0.0], [52.0, 52.0], 1.0, hex(INK, 0.25));
        h.picture("Quick slots", &format!("Slot {key} item"), icon, [x + 14.0, 14.0], [24.0, 24.0]);
        h.text("Quick slots", &format!("Slot {key} count"), &format!("{{{value}}}"), [x + 26.0, 36.0], [22.0, 14.0], 11.0, INK, 1.0);
        h.panel("Quick slots", &format!("Slot {key} key backing"), [x - 1.0, -1.0], [14.0, 14.0], hex(YELLOW, 1.0));
        h.text("Quick slots", &format!("Slot {key} key"), key, [x - 1.0, -1.0], [14.0, 14.0], 10.0, 0x0B0A07, 0.5);
    }
    Canvas { elements: h.els, ..Canvas::default() }
}

/// Writes the HUD's pictures into `folder/military-hud/` (a picture already there is left as it is: it may be the
/// game's own) and gives the canvas, its pictures found from `folder`.
pub fn install(folder: &Path) -> Result<Canvas, String> {
    let dir = folder.join(FOLDER);
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    for (name, bytes) in PICTURES {
        let path = dir.join(name);
        if !path.exists() {
            hearth_save::write_atomic(&path, bytes)?;
        }
    }
    Ok(Canvas { folder: PathBuf::from(folder), ..canvas() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{fill_all, fullness, CanvasTexts, CanvasValues};

    fn samples() -> (CanvasValues, CanvasTexts) {
        let (mut v, mut t) = (CanvasValues::default(), CanvasTexts::default());
        for part in SAMPLES.split(", ") {
            let (name, rest) = part.split_once(' ').unwrap();
            match rest.parse::<f32>() {
                Ok(n) => {
                    v.0.insert(name.into(), n);
                }
                Err(_) => {
                    t.0.insert(name.into(), rest.into());
                }
            }
        }
        (v, t)
    }

    #[test]
    fn the_military_hud_has_every_part_of_the_approved_picture_and_fits_the_screen() {
        let c = canvas();
        let names: Vec<&str> = c.elements.iter().map(|e| e.name.as_str()).collect();
        for part in [
            "Visor corners", "Edges darkened", "Level", "Place", "Way to the base", "Pickup", "Earlier pickup", "Compass", "Base on the compass",
            "Squad mate on the compass", "Order heading", "Order reward", "Order", "Order progress", "Order count", "Radio channel", "Radio when",
            "Radio speaker", "Radio words", "Squad 0", "Squad 1", "Squad 2", "Crosshair", "Prompt key", "Prompt does", "Prompt what", "Unit",
            "Unit time", "Heart line", "Heart rate", "Health", "Health blocks", "Stamina", "Stamina bar", "Sanity", "Sanity bar", "Backpack",
            "Light", "Radiation", "Fire mode", "Weapon", "Rounds", "Spare rounds", "Rounds left", "Slot Q", "Slot B", "Slot G", "Slot H",
        ] {
            assert!(names.contains(&part), "the HUD has its {part}");
        }
        // every part on a 1920 × 1080 screen and on a Steam Deck's
        for screen in [[1920.0, 1080.0], [1280.0, 800.0]] {
            for (e, r) in c.elements.iter().zip(c.rects(screen, false)) {
                let [x, y, w, h] = r.expect("all shown");
                if e.name == "Visor corners" || e.name == "Edges darkened" {
                    continue;
                }
                assert!(x >= -2.0 && y >= -2.0 && x + w <= screen[0] + 2.0 && y + h <= screen[1] + 2.0, "{} fits {screen:?}: {x} {y} {w} {h}", e.name);
            }
        }
        // every picture it names is one it brings
        for e in &c.elements {
            if let Kind::Picture { file } = &e.kind {
                let f = file.strip_prefix("military-hud/").unwrap();
                assert!(PICTURES.iter().any(|(n, _)| *n == f), "{f} comes with it");
            }
        }
    }

    #[test]
    fn the_military_hud_shows_the_games_values() {
        let c = canvas();
        let (v, t) = samples();
        let el = |n: &str| c.elements.iter().find(|e| e.name == n).unwrap();
        let words = |n: &str| match &el(n).kind {
            Kind::Text { text, .. } => fill_all(text, &v, &t),
            _ => panic!("{n} is words"),
        };
        assert_eq!(words("Level"), "LEVEL 0");
        assert_eq!(words("Order"), "Recover 3 Foundation documents");
        assert_eq!(words("Rounds"), "9");
        assert_eq!(words("Squad 2 where"), "NO SIGNAL");
        assert_eq!(fullness(el("Health blocks"), &v), Some(0.82), "eight of ten blocks lit at 82");
        assert_eq!(fullness(el("Rounds left"), &v), Some(0.75), "nine of twelve rounds");
    }

    #[test]
    fn installing_it_writes_its_pictures_once() {
        let dir = std::env::temp_dir().join(format!("hearth-military-hud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let c = install(&dir).unwrap();
        assert_eq!(c.folder, dir);
        assert!(dir.join("military-hud/visor.png").is_file());
        std::fs::write(dir.join("military-hud/crosshair.png"), b"the game's own").unwrap();
        install(&dir).unwrap();
        assert_eq!(std::fs::read(dir.join("military-hud/crosshair.png")).unwrap(), b"the game's own", "a picture there stays");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
