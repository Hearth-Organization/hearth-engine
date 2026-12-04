//! Ragdolls (O3DE's PhysX ragdoll and EMotionFX's ragdoll link): a character's bones handed over to physics, so
//! a soldier that dies falls the way a body does. Switch `Ragdoll::active` on for a model with a skeleton: a
//! capsule is made for each bone, joined to its parent bone's with a ball joint, and every frame the bones follow
//! their capsules (the animation stops driving them). Switched off, the capsules go and the animation takes over.

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};
use hearth_physics::{Body, Joint, JointKind, Shape, ShapeKind};
use hearth_world::{Entity, GlobalTransform, Parent, Transform, World};
use serde::{Deserialize, Serialize};

use crate::models::{FromModel, ModelNodes, Skinned};

/// On a model's top entity (the one with the Animator).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ragdoll {
    pub active: bool,
    /// How thick each bone's capsule is, as a share of its length.
    pub thickness: f32,
    /// How far each joint bends from the pose it fell from (degrees; 0 = loose as a puppet).
    pub bend: f32,
}

impl Default for Ragdoll {
    fn default() -> Ragdoll {
        Ragdoll { active: false, thickness: 0.15, bend: 70.0 }
    }
}

/// On a ragdoll's capsule: which bone it carries, and where the bone sits on it.
#[derive(Clone, Copy, Debug)]
pub struct RagdollPart {
    pub owner: Entity,
    pub bone: Entity,
    offset: Mat4,
}

/// On the model while ragdolled: its capsules.
#[derive(Clone, Debug)]
pub struct RagdollParts(pub Vec<Entity>);

fn world_of(w: &World, e: Entity) -> Mat4 {
    w.get::<GlobalTransform>(e).map(|g| g.0).or_else(|| w.get::<Transform>(e).map(|t| t.matrix())).unwrap_or(Mat4::IDENTITY)
}

/// The skeleton's bones under a model's top entity.
pub fn bones(w: &World, model: Entity) -> Vec<Entity> {
    let Some(nodes) = w.get::<ModelNodes>(model) else { return Vec::new() };
    nodes.nodes.iter().flatten().find_map(|&n| w.get::<Skinned>(n)).map(|s| s.bones.clone()).unwrap_or_default()
}

/// The capsules of a ragdolled model (to push one: a shot, a kick).
pub fn parts(w: &World, model: Entity) -> Vec<Entity> {
    w.get::<RagdollParts>(model).map(|p| p.0.clone()).unwrap_or_default()
}

fn build(w: &mut World, model: Entity, thickness: f32, bend: f32) -> Vec<String> {
    let bones = bones(w, model);
    if bones.is_empty() {
        w.insert(model, RagdollParts(Vec::new()));
        return vec![format!("{model:?}: a ragdoll needs a model with a skeleton (this one has no bones)")];
    }
    w.update_transforms();
    let at: Vec<Vec3> = bones.iter().map(|&b| world_of(w, b).w_axis.truncate()).collect();
    let parent_bone: Vec<Option<usize>> = bones.iter().map(|&b| w.get::<Parent>(b).and_then(|p| bones.iter().position(|&x| x == p.0))).collect();
    let mut made = Vec::new();
    let mut lengths = vec![0.0f32; bones.len()];
    for i in 0..bones.len() {
        let child = (0..bones.len()).find(|&c| parent_bone[c] == Some(i));
        let (dir, len) = match (child, parent_bone[i]) {
            (Some(c), _) if at[c].distance(at[i]) > 1e-3 => ((at[c] - at[i]).normalize(), at[c].distance(at[i])),
            // An end bone (a hand, a foot, the head): along its parent, half as long.
            (_, Some(p)) => ((at[i] - at[p]).normalize_or(Vec3::Z), (lengths[p] * 0.5).max(0.1)),
            _ => (Vec3::Z, 0.2),
        };
        lengths[i] = len;
        let radius = (len * thickness).clamp(0.02, 0.3);
        let rot = Quat::from_rotation_arc(Vec3::Z, dir);
        let center = at[i] + dir * len * 0.5;
        let name = format!("Ragdoll {}-{} {}", model.index, i, w.get::<hearth_world::Name>(bones[i]).map(|n| n.0.clone()).unwrap_or_default());
        let part = w.spawn_named(&name, Transform { translation: center, rotation: rot, ..Transform::default() });
        w.insert(part, FromModel);
        w.insert(part, Body::Dynamic);
        w.insert(part, Shape::new(ShapeKind::Capsule { half_height: (len * 0.5 - radius).max(0.01), radius }));
        let offset = Transform { translation: center, rotation: rot, ..Transform::default() }.matrix().inverse() * world_of(w, bones[i]);
        w.insert(part, RagdollPart { owner: model, bone: bones[i], offset });
        made.push((part, name, len));
    }
    // Each capsule hangs from its parent bone's at the joint (the bone's own start).
    for i in 0..bones.len() {
        if let Some(p) = parent_bone[i] {
            let (part, _, len) = &made[i];
            w.insert(*part, Joint { to: made[p].1.clone(), kind: JointKind::Ball, at: Vec3::new(0.0, 0.0, -len * 0.5), swing: bend, ..Joint::default() });
        }
    }
    w.insert(model, RagdollParts(made.into_iter().map(|(p, _, _)| p).collect()));
    Vec::new()
}

/// The `ragdolls` system (after physics, each frame): starts and stops ragdolls, and puts each ragdolled bone
/// where its capsule is.
pub fn system(w: &mut World) {
    let models: Vec<(Entity, Ragdoll)> = w.query::<Ragdoll>().map(|(e, r)| (e, r.clone())).collect();
    for (model, r) in &models {
        match (r.active, w.has::<RagdollParts>(*model)) {
            (true, false) => {
                for note in build(w, *model, r.thickness, r.bend) {
                    eprintln!("{note}");
                }
            }
            (false, true) => {
                for p in parts(w, *model) {
                    w.despawn(p);
                }
                w.remove::<RagdollParts>(*model);
            }
            _ => {}
        }
    }
    // Capsules whose model went away go too.
    let orphans: Vec<Entity> = w.query::<RagdollPart>().filter(|(_, p)| !w.is_alive(p.owner) || !w.get::<Ragdoll>(p.owner).is_some_and(|r| r.active)).map(|(e, _)| e).collect();
    for o in orphans {
        w.despawn(o);
    }
    // Where each bone should be in the world, then as a place under its parent (parents first not needed: the
    // parent's place comes from this same list when it's a ragdolled bone too).
    let wanted: HashMap<Entity, Mat4> = w.query::<RagdollPart>().map(|(e, p)| (p.bone, world_of(w, e).mul_mat4(&p.offset))).collect();
    for (&bone, &world) in &wanted {
        let parent = w.get::<Parent>(bone).map(|p| p.0);
        let parent_world = parent.map(|p| wanted.get(&p).copied().unwrap_or_else(|| world_of(w, p))).unwrap_or(Mat4::IDENTITY);
        let (scale, rotation, translation) = (parent_world.inverse() * world).to_scale_rotation_translation();
        if let Some(t) = w.get_mut::<Transform>(bone) {
            *t = Transform { translation, rotation, scale };
        }
    }
}
