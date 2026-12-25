//! What a character holds and puts on while the game's running: a weapon or shield drawn at the hand it's in, changed at a
//! moment's notice; and clothes cut for them (`hearth_charmaker::garments`), over their own outfit or instead of it.

use crate::creator::{dyes_of, slot, Character, Hero};
use glam::{Mat3, Mat4, Quat, Vec3};
use hearth_assets::ModelFile;
use hearth_charmaker::garments::{item, Slot};
use hearth_render::{crowd::COLORS, DyeTo, Material, MaterialKind, MeshId, Object, Renderer};
use std::path::Path;

/// A thing held: its parts on the graphics card, where it's held (in its own space, its business end up +Y), and how far it reaches past that.
#[derive(Clone)]
pub struct Held {
    pub parts: Vec<(MeshId, Material, Mat4)>,
    pub grip: Vec3,
    pub top: f32,
    pub low: f32,
}

/// The colours a design comes in, always the same for the same one: cloth, second colour, leather.
pub fn colors_of(design: &str) -> [[f32; 3]; COLORS] {
    let hex = |h: u32| [16, 8, 0].map(|s| (((h >> s) & 255) as f32 / 255.0).powf(2.2));
    const CLOTH: [u32; 14] = [0x2f5288, 0x9a2f2a, 0x3a6a48, 0x5a3a7a, 0xd8cdb4, 0x7a5230, 0x26324e, 0xb4803a, 0x4c7a86, 0x8a3a5a, 0x5c6a3a, 0x3a3640, 0xa85a34, 0x6a7ea8];
    const SECOND: [u32; 8] = [0xd8c8a0, 0x2a2c3a, 0xb8923c, 0x6a2a2c, 0x35506a, 0xe4ddd0, 0x4a5a34, 0x583a28];
    const LEATHER: [u32; 5] = [0x5a3820, 0x3a2820, 0x7a4e2a, 0x2a2226, 0x8a6238];
    let n = design.bytes().fold(0xcbf2_9ce4u32, |a, b| (a ^ u32::from(b)).wrapping_mul(0x0100_0193)) as usize;
    let mut c = [hex(0x808080); COLORS];
    c[slot::CLOTH as usize] = hex(CLOTH[n % CLOTH.len()]);
    c[slot::SECOND as usize] = hex(SECOND[n / 17 % SECOND.len()]);
    c[slot::BOTTOM as usize] = hex(CLOTH[(n / 5 + 3) % CLOTH.len()]);
    c[slot::SHOES as usize] = hex(LEATHER[n / 29 % LEATHER.len()]);
    c
}

/// Puts a weapon's dyes in its own colours.
fn dyed(material: &mut Material, design: &str) {
    if let Some(d) = material.dye.as_mut() {
        if let DyeTo::Person(k) = d.to { d.to = DyeTo::Color(colors_of(design)[k as usize]) }
    }
}

impl Held {
    /// A weapon or shield by its design (`swords412`), or a model Hearth Forge made (`file:<path>@x,y,z`).
    pub fn new(r: &mut Renderer, design: &str) -> Result<Held, String> {
        let (file, grip) = match crate::creator::held_parts(design) {
            Some((p, grip)) => (hearth_assets::load(&p).map_err(|e| format!("{}: {e}", p.display()))?, grip),
            None => (hearth_charmaker::garments::model(&hearth_charmaker::weapons::weapon(design, false), design), Vec3::ZERO),
        };
        let world = hearth_charmaker::hair_parts::rest_world(&file);
        let (mut top, mut low) = (0.0f32, 0.0f32);
        for (n, node) in file.nodes.iter().enumerate() {
            let Some(k) = node.mesh else { continue };
            for v in file.meshes[k].parts.iter().flat_map(|p| &p.0.vertices) {
                let y = world[n].transform_point3(v.pos.into()).y - grip.y;
                (top, low) = (top.max(y), low.min(y));
            }
        }
        let dyes = dyes_of(&file);
        let mut names = Vec::new();
        let mut places = Vec::new();
        let mut walk = file.roots.clone();
        while let Some(n) = walk.pop() {
            if let Some(k) = file.nodes[n].mesh {
                for (_, m) in &file.meshes[k].parts {
                    names.push(m.map(|m| file.materials[m].name.to_ascii_lowercase()).unwrap_or_default());
                    places.push(world[n]);
                }
            }
            walk.extend(file.nodes[n].children.iter().copied());
        }
        let made = file.nodes.len() == 1 && grip == Vec3::ZERO;
        let (up, _) = crate::models::upload(r, file);
        let mut parts = Vec::new();
        for ((m, _), (name, at)) in up.flat_parts().into_iter().zip(names.iter().zip(places)) {
            let mut mat = m.material;
            mat.kind = MaterialKind::Toon;
            mat.metallic = 0.0;
            mat.roughness = if made { 1.0 } else { mat.roughness.max(0.35) };
            mat.double_sided = true;
            mat.shade = mat.shade.or(Some([0.7, 0.68, 0.8]));
            mat.dye = dyes.get(name).copied();
            dyed(&mut mat, design);
            parts.push((m.mesh, mat, at));
        }
        if parts.is_empty() { return Err(format!("nothing to draw of {design}")) }
        Ok(Held { parts, grip, top, low })
    }

    pub fn draw(&self, at: Mat4, out: &mut Vec<Object>) {
        out.extend(self.parts.iter().map(|(mesh, material, own)| Object { mesh: *mesh, transform: at * *own, material: *material }));
    }

    pub fn leave(&self, r: &mut Renderer) {
        for p in &self.parts { r.remove_mesh(p.0) }
    }
}

impl Hero {
    /// Where a thing held in her right hand is (from its own space, its grip in her palm).
    pub fn in_hand(&self, at: Vec3, yaw: f32, grip: Vec3) -> Option<Mat4> {
        let (rest, now) = self.right_hand()?;
        let palm = rest.w_axis.truncate() + rest.x_axis.truncate().normalize_or_zero() * -0.045 + Vec3::new(0.0, -0.01, 0.0);
        Some(self.standing(at, yaw) * now * rest.inverse() * Mat4::from_translation(palm) * Mat4::from_quat(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)) * Mat4::from_translation(-grip))
    }

    /// And on her left forearm, its face outward, its top to the elbow.
    pub fn on_arm(&self, at: Vec3, yaw: f32) -> Option<Mat4> {
        let (elbow, wrist, now) = self.left_forearm()?;
        let (a, b) = (elbow.w_axis.truncate(), wrist.w_axis.truncate());
        let out = (b - a).normalize_or(Vec3::X);
        let face = Vec3::Y;
        let c = a.lerp(b, 0.45) + face * 0.075;
        let turn = Mat3::from_cols((-out).cross(face), -out, face);
        Some(self.standing(at, yaw) * now * elbow.inverse() * Mat4::from_translation(c) * Mat4::from_mat3(turn))
    }

    /// `c` in clothes cut for them (`names`; colours from `colors_of`): over their own outfit (`over`), or instead of it, on the whole
    /// skin of `skins` (characters on the same body). Made off the graphics card, so on any thread.
    pub fn fitted(c: &Character, names: &[&str], over: bool, skins: &[String], man: bool) -> Result<ModelFile, String> {
        let read = |p: &Path| hearth_assets::load(p).map_err(|e| format!("{}: {e}", p.display()));
        let mut file;
        if over {
            file = Hero::dressed(c, true)?;
            if !names.is_empty() { hearth_charmaker::garments::put_over(&mut file, man, names); }
        } else {
            file = read(Path::new(&c.base))?;
            hearth_charmaker::face::apply(&mut file, &hearth_charmaker::face::Face::from_spec(&c.face));
            if let Some(h) = c.hair.strip_prefix("file:") { hearth_charmaker::hair_parts::transplant(&mut file, &read(Path::new(h))?)?; }
            for p in skins {
                let donor = read(Path::new(p))?;
                hearth_charmaker::garments::whole_skin(&mut file, &donor);
                hearth_charmaker::garments::skin_picture(&mut file, &donor);
            }
            hearth_charmaker::colors::apply(&mut file, &hearth_charmaker::colors::Colors::from_spec(&c.colors));
            hearth_charmaker::makeup::apply(&mut file, &hearth_charmaker::makeup::Makeup::from_spec(&c.makeup));
            hearth_charmaker::extras::apply(&mut file, &hearth_charmaker::extras::Extras::from_spec(&c.extras));
            let body = hearth_charmaker::shape::Body::from_spec(&c.body);
            hearth_charmaker::jiggle::add(&mut file, body.bust_soft, body.butt_soft);
            file = hearth_charmaker::shape::reshape(&file, &body);
            if hearth_charmaker::garments::put_on(&mut file, man, names).is_empty() { return Err("no clothes could be cut for this body".into()) }
        }
        // what a thing covers isn't seen: the skin under it, the hair in a closed helmet
        let covers: Vec<&str> = names.iter().filter_map(|n| item(n)).flat_map(|i| i.covers).collect();
        let gone: Vec<bool> = file.materials.iter().map(|m| {
            let n = m.name.to_ascii_lowercase();
            covers.iter().any(|z| if *z == "hair" { n.contains("hair") && !n.starts_with("cut_") } else { n.ends_with(&format!("_zone_{z}")) })
        }).collect();
        for m in &mut file.meshes {
            let keep: Vec<bool> = m.parts.iter().map(|(_, k)| !k.is_some_and(|k| gone[k])).collect();
            if m.morphs.len() == keep.len() { let mut k = keep.iter(); m.morphs.retain(|_| *k.next().unwrap()) }
            let mut k = keep.iter();
            m.parts.retain(|_| *k.next().unwrap());
        }
        Ok(file)
    }

    /// One of those onto the graphics card, each garment in its own colours.
    pub fn from_fitted(r: &mut Renderer, file: ModelFile, c: &Character) -> Result<Hero, String> {
        let dyes = dyes_of(&file);
        let mut h = Hero::from_model(r, file, c)?;
        h.each_part(|name, m| {
            let Some(cut) = name.strip_prefix("cut_") else { return };
            m.dye = dyes.get(name).copied();
            dyed(m, cut.split('_').next().unwrap_or(cut));
        });
        Ok(h)
    }
}

/// The names a piece of armour or clothing is cut under: a suit's breastplate comes with its mail and shoulders.
pub fn cut_as(design: &str) -> Vec<String> {
    match design.strip_prefix("cuirass") {
        Some(n) => vec![format!("mail{n}"), design.into(), format!("pauldrons{n}")],
        None => vec![design.into()],
    }
}

/// Whether a design leaves no room for something else below (a gown, a robe).
pub fn is_gown(design: &str) -> bool { item(design).is_some_and(|i| i.slot == Slot::Gown) }
