//! Outfits: one VRoid character's whole outfit put on another in place of theirs. VRoid characters share a skeleton
//! (J_Bip_* bones), so the clothes bend with the base's own body bones; their swinging bones (skirts, ribbons, coat
//! tails: J_Sec_*) come across with their spring settings. Clothes are moved bone by bone onto the base's body, so a
//! taller or shorter base still fills them.
//!
//! An outfit always replaces the whole outfit: a character is never left without clothes (if the donor has none,
//! nothing changes).

use std::collections::HashMap;

use glam::{Mat4, Vec3};
use hearth_assets::{MeshAsset, ModelFile, NodeAsset, SkinAsset, SpringChain};

use crate::hair_parts::rest_world;

/// A piece of clothing (VRoid: "..._CLOTH ...", shoes and accessories included).
pub fn is_clothing(material: &str) -> bool {
    material.to_ascii_lowercase().contains("cloth")
}

/// A swinging bone that belongs to clothes, not hair or the body (bust).
fn is_clothing_bone(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("j_sec") && !n.contains("hair") && !n.contains("bust")
}

fn parents(file: &ModelFile) -> Vec<Option<usize>> {
    let mut p = vec![None; file.nodes.len()];
    for (i, n) in file.nodes.iter().enumerate() {
        for &c in &n.children {
            if let Some(slot) = p.get_mut(c) {
                *slot = Some(i);
            }
        }
    }
    p
}

/// Whether the model has an outfit this can swap (any clothing part).
pub fn has_outfit(file: &ModelFile) -> bool {
    file.meshes.iter().flat_map(|m| m.parts.iter()).any(|(_, m)| m.and_then(|m| file.materials.get(m)).is_some_and(|m| is_clothing(&m.name)))
}

/// Puts the donor's outfit on the base in place of the base's own: gives how many pieces were moved.
pub fn transplant(base: &mut ModelFile, donor: &ModelFile) -> Result<usize, String> {
    transplant_with(base, donor, &|_| true, true)
}

/// Which piece of an outfit a VRoid clothing material is: "top" (Tops, Onepiece), "bottom", "legs" (legwear, socks,
/// tights), "feet" (Shoes), "neck" (ties, chokers, ribbons at the neck), "head" (ears, hats, glasses, hair pieces), or
/// "top" for any other accessory (a tail, a bag).
pub fn piece_of(material: &str) -> &'static str {
    let m = material.to_ascii_lowercase();
    if m.contains("shoe") || m.contains("boot") {
        "feet"
    } else if m.contains("bottom") || m.contains("skirt") || m.contains("pants") {
        "bottom"
    } else if m.contains("legwear") || m.contains("sock") || m.contains("tights") || m.contains("stocking") {
        "legs"
    } else if m.contains("accessory") && (m.contains("tie") || m.contains("choker") || m.contains("neck") || m.contains("collar")) {
        "neck"
    } else if m.contains("accessory") && (m.contains("ear") || m.contains("hat") || m.contains("glasses") || m.contains("hair") || m.contains("head") || m.contains("crown")) {
        "head"
    } else {
        "top"
    }
}

/// An outfit made of pieces from several outfits (Hearth Forge's Clothing): each donor with the piece taken from it
/// ("top", "bottom", "legs", "feet", "neck", "head"; "all" for every piece no other donor gives). The base's own
/// outfit goes first, so the result is always one whole outfit. Gives how many parts were moved.
pub fn transplant_pieces(base: &mut ModelFile, pieces: &[(&str, &ModelFile)]) -> Result<usize, String> {
    let given: Vec<&str> = pieces.iter().map(|(p, _)| *p).filter(|p| *p != "all").collect();
    let mut n = 0;
    for (i, (which, donor)) in pieces.iter().enumerate() {
        let which = *which;
        let take = |mat: &str| if which == "all" { !given.contains(&piece_of(mat)) } else { piece_of(mat) == which };
        n += transplant_with(base, donor, &take, i == 0).or_else(|e| if i == 0 { Err(e) } else { Ok(0) })?;
    }
    Ok(n)
}

/// The donor's clothing whose material `take` picks put on the base; `replace` takes the base's own outfit off first
/// (a later piece joins what's already on, with its swing).
pub fn transplant_with(base: &mut ModelFile, donor: &ModelFile, take: &dyn Fn(&str) -> bool, replace: bool) -> Result<usize, String> {
    // the donor's clothing: (mesh, part, the node that draws it)
    let mut pieces = Vec::new();
    for (ni, node) in donor.nodes.iter().enumerate() {
        let (Some(k), Some(_)) = (node.mesh, node.skin) else { continue };
        for (pi, (_, mat)) in donor.meshes[k].parts.iter().enumerate() {
            if mat.and_then(|m| donor.materials.get(m)).is_some_and(|m| is_clothing(&m.name) && take(&m.name)) {
                pieces.push((k, pi, ni));
            }
        }
    }
    if pieces.is_empty() {
        return Err("the donor has no outfit".into());
    }
    let base_world = rest_world(base);
    let donor_world = rest_world(donor);
    let donor_parent = parents(donor);
    let base_by_name: HashMap<String, usize> = base.nodes.iter().enumerate().map(|(i, n)| (n.name.clone(), i)).collect();

    // how far each donor bone has to move to sit on the base's body: a body bone onto the base's bone of the same
    // name, a swinging bone with the nearest body bone above it
    let mut shift = vec![Vec3::ZERO; donor.nodes.len()];
    let mut order: Vec<usize> = (0..donor.nodes.len()).collect();
    let depth = |i: usize| {
        let mut d = 0;
        let mut at = donor_parent[i];
        while let Some(p) = at {
            d += 1;
            at = donor_parent[p];
        }
        d
    };
    order.sort_by_key(|&i| depth(i));
    for &d in &order {
        let name = &donor.nodes[d].name;
        shift[d] = match base_by_name.get(name) {
            Some(&b) if !is_clothing_bone(name) => base_world[b].w_axis.truncate() - donor_world[d].w_axis.truncate(),
            _ => donor_parent[d].map(|p| shift[p]).unwrap_or(Vec3::ZERO),
        };
    }

    let fit = crate::fit::BodyFit::between(base, donor, &shift);

    // the base's own outfit goes
    let cloth_mats: Vec<bool> = base.materials.iter().map(|m| replace && is_clothing(&m.name)).collect();
    for mesh in base.meshes.iter_mut() {
        let keep: Vec<bool> = mesh.parts.iter().map(|(_, m)| !m.is_some_and(|m| cloth_mats.get(m).copied().unwrap_or(false))).collect();
        let mut k = keep.iter();
        mesh.parts.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        if mesh.morphs.len() == keep.len() {
            mesh.morphs.retain(|_| *k.next().unwrap());
        }
    }

    // the clothes' own swinging bones come across, each where its donor bone was, moved with the body
    let mut moved: HashMap<usize, usize> = HashMap::new();
    let mut world_of_new: HashMap<usize, Mat4> = HashMap::new();
    for &d in order.iter().filter(|&&d| is_clothing_bone(&donor.nodes[d].name)) {
        let parent = match donor_parent[d] {
            Some(p) if moved.contains_key(&p) => moved[&p],
            Some(p) => match base_by_name.get(&donor.nodes[p].name) {
                Some(&b) => b,
                None => continue,
            },
            None => continue,
        };
        let parent_world = world_of_new.get(&parent).copied().unwrap_or(base_world.get(parent).copied().unwrap_or(Mat4::IDENTITY));
        let want = Mat4::from_translation(shift[d]) * donor_world[d];
        let (scale, rotation, translation) = (parent_world.inverse() * want).to_scale_rotation_translation();
        let src = &donor.nodes[d];
        base.nodes.push(NodeAsset { name: src.name.clone(), translation, rotation, scale, mesh: None, skin: None, light: None, children: Vec::new() });
        let n = base.nodes.len() - 1;
        base.nodes[parent].children.push(n);
        moved.insert(d, n);
        world_of_new.insert(n, want);
    }
    let world_now = rest_world(base);

    // the outfit's skin
    let mut joints: Vec<usize> = Vec::new();
    let mut joint_of: HashMap<usize, u8> = HashMap::new();
    let hips = base.humanoid.iter().find(|(b, _)| b == "hips").map(|(_, n)| *n).unwrap_or(0);
    let mut map_joint = |donor_node: usize, joints: &mut Vec<usize>| -> u8 {
        if let Some(&j) = joint_of.get(&donor_node) {
            return j;
        }
        // a bone the base doesn't have bends with the nearest one above it that it does
        let mut at = Some(donor_node);
        let mut base_node = hips;
        while let Some(d) = at {
            if let Some(&n) = moved.get(&d).or_else(|| base_by_name.get(&donor.nodes[d].name)) {
                base_node = n;
                break;
            }
            at = donor_parent[d];
        }
        let j = joints.iter().position(|&x| x == base_node).unwrap_or_else(|| {
            joints.push(base_node);
            joints.len() - 1
        }) as u8;
        joint_of.insert(donor_node, j);
        j
    };

    let mut image_of: HashMap<usize, usize> = HashMap::new();
    let mut material_of: HashMap<usize, usize> = HashMap::new();
    let mut new_parts = Vec::new();
    let mut fitted = Vec::new();
    for &(k, pi, ni) in &pieces {
        let (data, mat) = &donor.meshes[k].parts[pi];
        let skin = &donor.skins[donor.nodes[ni].skin.unwrap_or(0)];
        let mut data = data.clone();
        crate::hair_parts::compact(&mut data);
        if data.joints.len() != data.vertices.len() || data.weights.len() != data.vertices.len() {
            continue;
        }
        for i in 0..data.vertices.len() {
            let (j, w) = (data.joints[i], data.weights[i]);
            let mut offset = Vec3::ZERO;
            let mut mapped = [0u8; 4];
            for c in 0..4 {
                let donor_node = skin.joints.get(j[c] as usize).copied().unwrap_or(0);
                offset += shift.get(donor_node).copied().unwrap_or(Vec3::ZERO) * w[c];
                mapped[c] = map_joint(donor_node, &mut joints);
            }
            let v = &mut data.vertices[i];
            v.pos = (Vec3::from(v.pos) + offset).into();
            data.joints[i] = mapped;
        }
        // (shoes keep their own shape: the foot is fitted to them, `tuck_feet`; ears and hats sit on the head)
        let fits = !matches!(mat.and_then(|m| donor.materials.get(m)).map(|m| piece_of(&m.name)), Some("feet" | "head"));
        if fits {
            for v in &mut data.vertices {
                v.pos = (Vec3::from(v.pos) + fit.at(v.pos.into())).into();
            }
        }
        fitted.push(fits);
        let new_mat = mat.map(|m| {
            *material_of.entry(m).or_insert_with(|| {
                let mut copy = donor.materials[m].clone();
                let mut img = |t: Option<usize>| {
                    t.map(|t| {
                        *image_of.entry(t).or_insert_with(|| {
                            base.images.push(donor.images[t].clone());
                            base.images.len() - 1
                        })
                    })
                };
                copy.texture = img(copy.texture);
                copy.normal_map = img(copy.normal_map);
                copy.metal_rough_map = img(copy.metal_rough_map);
                copy.emissive_map = img(copy.emissive_map);
                base.materials.push(copy);
                base.materials.len() - 1
            })
        });
        new_parts.push((data, new_mat));
    }
    let mut cloth: Vec<&mut hearth_render::MeshData> = new_parts.iter_mut().zip(&fitted).filter(|(_, fits)| **fits).map(|((d, _), _)| d).collect();
    fit.ease_out(&mut cloth);
    if joints.len() > 255 {
        return Err(format!("the outfit bends with {} bones, more than 255", joints.len()));
    }
    let inverse_bind = joints.iter().map(|&n| world_now[n].inverse()).collect();
    base.skins.push(SkinAsset { joints, inverse_bind });
    let skin = base.skins.len() - 1;
    let count = new_parts.len();
    base.meshes.push(MeshAsset { name: "Outfit (part)".into(), parts: new_parts, morphs: vec![Vec::new(); count] });
    base.nodes.push(NodeAsset { name: "Outfit part".into(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(base.meshes.len() - 1), skin: Some(skin), light: None, children: Vec::new() });
    base.roots.push(base.nodes.len() - 1);

    // the base's own clothes' swing chains go with its clothes; the donor's come across
    if replace {
        base.springs.retain(|c| !c.joints.iter().any(|j| base.nodes.get(j.node).is_some_and(|n| is_clothing_bone(&n.name))));
    }
    let mut collider_of: HashMap<usize, usize> = HashMap::new();
    for chain in &donor.springs {
        if !chain.joints.iter().all(|j| moved.contains_key(&j.node)) {
            continue;
        }
        let mut joints = chain.joints.clone();
        for j in &mut joints {
            j.node = moved[&j.node];
        }
        let mut colliders = Vec::new();
        for &c in &chain.colliders {
            let Some(src) = donor.spring_colliders.get(c) else { continue };
            let Some(&node) = base_by_name.get(&donor.nodes[src.node].name) else { continue };
            let id = *collider_of.entry(c).or_insert_with(|| {
                let mut copy = *src;
                copy.node = node;
                base.spring_colliders.push(copy);
                base.spring_colliders.len() - 1
            });
            colliders.push(id);
        }
        base.springs.push(SpringChain { joints, colliders });
    }
    Ok(count)
}

/// A garment's triangles where the cloth itself is all over: an outfit's sheet often goes on, painted see-through, across
/// a neckline, a cut-out, bare arms, or between a shoe's ribbons, and skin there must stay.
fn solid_triangles(data: &hearth_render::MeshData, picture: Option<&hearth_assets::Image>) -> Vec<bool> {
    let alpha = |u: f32, v: f32| match picture {
        Some(i) if i.width > 0 && i.height > 0 => {
            let at = |t: f32, n: u32| ((t.rem_euclid(1.0) * n as f32) as u32).min(n - 1) as usize;
            i.rgba[(at(v, i.height) * i.width as usize + at(u, i.width)) * 4 + 3]
        }
        _ => 255,
    };
    data.indices
        .chunks_exact(3)
        .map(|t| {
            let uv = [0, 1, 2].map(|k| data.vertices[t[k] as usize].uv);
            (0..=4).all(|a| (0..=4 - a).all(|b| {
                let w = [a as f32 / 4.0, b as f32 / 4.0, (4 - a - b) as f32 / 4.0];
                let of = |k: usize| uv[0][k] * w[0] + uv[1][k] * w[1] + uv[2][k] * w[2];
                alpha(of(0), of(1)) >= 200
            }))
        })
        .collect()
}

/// The points of a garment with solid cloth all round them.
fn solid_points(data: &hearth_render::MeshData, picture: Option<&hearth_assets::Image>) -> Vec<usize> {
    let mut state = vec![0u8; data.vertices.len()]; // 1: used, 2: next to a see-through place
    for (t, solid) in data.indices.chunks_exact(3).zip(solid_triangles(data, picture)) {
        for &i in t {
            state[i as usize] |= if solid { 1 } else { 3 };
        }
    }
    (0..state.len()).filter(|&k| state[k] == 1).collect()
}

/// The colour picture a part is painted with.
fn picture_of(file: &ModelFile, material: Option<usize>) -> Option<&hearth_assets::Image> {
    file.images.get(file.materials.get(material?)?.texture?)
}

/// Hides the body's skin where clothes cover it (the way games do), so it can't poke through tight clothes when the
/// body sliders or the physics move it: a skin triangle goes when all its corners have clothing just outside them.
/// Gives how many triangles were hidden.
pub fn hide_covered_skin(file: &mut ModelFile) -> usize {
    let lower = |m: Option<usize>, file: &ModelFile| m.and_then(|m| file.materials.get(m)).map(|m| m.name.to_ascii_lowercase()).unwrap_or_default();
    // clothing points (and their outward way), in a grid of 0.8-inch cells
    let cell = 0.02f32;
    let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<Vec3>> = HashMap::new();
    let mut sheet: HashMap<(i32, i32, i32), Vec<Vec3>> = HashMap::new(); // all over the cloth, not just its points
    for mesh in &file.meshes {
        for (data, mat) in &mesh.parts {
            let n = lower(*mat, file);
            // shoes and accessories don't hide skin (they're small, or come off)
            if !is_clothing(&n) || n.contains("shoe") || n.contains("accessory") {
                continue;
            }
            for k in solid_points(data, picture_of(file, *mat)) {
                let p = Vec3::from(data.vertices[k].pos);
                grid.entry(key(p)).or_default().push(p);
            }
            for (t, _) in data.indices.chunks_exact(3).zip(solid_triangles(data, picture_of(file, *mat))).filter(|(_, solid)| *solid) {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(data.vertices[t[k] as usize].pos));
                let n = ((a.distance(b).max(b.distance(c)).max(c.distance(a)) / 0.006).ceil() as usize).clamp(1, 32);
                for i in 0..=n {
                    for j in 0..=n - i {
                        let p = a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32);
                        sheet.entry(key(p)).or_default().push(p);
                    }
                }
            }
        }
    }
    // cloth lying right on the skin (or the skin a little through it): nothing can be seen under there
    let tight = |p: Vec3, normal: Vec3| {
        let (cx, cy, cz) = key(p);
        (0..27).filter_map(|k| sheet.get(&(cx + k % 3 - 1, cy + k / 3 % 3 - 1, cz + k / 9 - 1))).flatten().any(|q| {
            let up = (*q - p).dot(normal);
            (-0.015..0.008).contains(&up) && (*q - p - normal * up).length_squared() < 0.006 * 0.006
        })
    };
    if grid.is_empty() {
        return 0;
    }
    let covered = |p: Vec3, normal: Vec3| -> bool {
        let (cx, cy, cz) = key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = grid.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
                    for q in list {
                        let d = *q - p;
                        // clothing within 0.8 inch: outside the skin, or just inside it (the body a little fuller than
                        // the one the outfit was made on)
                        if d.length_squared() < 0.02 * 0.02 && d.dot(normal) > -0.015 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    };
    let mut hidden = 0;
    for mi in 0..file.meshes.len() {
        for pi in 0..file.meshes[mi].parts.len() {
            let n = lower(file.meshes[mi].parts[pi].1, file);
            if !(n.contains("body") && n.contains("skin")) {
                continue;
            }
            let data = &file.meshes[mi].parts[pi].0;
            let used = crate::drawn(data);
            let spots: Vec<(Vec3, bool)> = data.vertices.iter().zip(&used).map(|(v, used)| (v.pos.into(), *used && covered(v.pos.into(), v.normal.into()))).collect();
            // skin stays a way in from a loose cuff, hem or neckline: one can look in there
            const IN: f32 = 0.03;
            let cell = |p: Vec3| (p / IN).floor().as_ivec3();
            let mut bare: HashMap<glam::IVec3, Vec<Vec3>> = HashMap::new();
            for ((p, _), _) in spots.iter().zip(&used).filter(|((_, covered), used)| **used && !covered) {
                bare.entry(cell(*p)).or_default().push(*p);
            }
            // a spot or two with cloth nearly all round (a gap at a seam) is no opening: covered as what's round it
            let near = |of: &HashMap<glam::IVec3, Vec<Vec3>>, p: Vec3, reach: f32| {
                let c = cell(p);
                (0..27).filter_map(|k| of.get(&(c + glam::ivec3(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1)))).flatten().filter(|q| q.distance_squared(p) < reach * reach).count()
            };
            let mut under: HashMap<glam::IVec3, Vec<Vec3>> = HashMap::new();
            for (p, _) in spots.iter().filter(|(_, covered)| *covered) {
                under.entry(cell(*p)).or_default().push(*p);
            }
            let open: HashMap<glam::IVec3, Vec<Vec3>> = bare.iter().map(|(c, l)| (*c, l.iter().copied().filter(|p| near(&bare, *p, IN) * 3 > near(&under, *p, IN)).collect())).collect();
            let hide: Vec<bool> = spots.iter().zip(&data.vertices).map(|((p, _), v)| near(&open, *p, IN) == 0 || tight(*p, v.normal.into())).collect();
            let was = data.indices.len();
            let keep: Vec<u32> = data.indices.chunks_exact(3).filter(|t| !t.iter().all(|i| hide[*i as usize])).flatten().copied().collect();
            hidden += (was - keep.len()) / 3;
            file.meshes[mi].parts[pi].0.indices = keep;
        }
    }
    hidden
}

/// Tucks the feet into borrowed shoes: they were made round another foot (flat, or on another heel), so heels, toes and
/// shins came through them. Skin goes where the shoe is close by and reaches higher, so the instep over a low shoe and
/// the leg over a boot stay. `worn` says which materials are on (shoes can be taken off, and then the foot is whole).
/// The base's own shoes fit it, open toes and all: left alone. Gives how many triangles were tucked away.
pub fn tuck_feet(file: &mut ModelFile, worn: &dyn Fn(&str) -> bool) -> usize {
    const NEAR: f32 = 0.03;
    let key = |p: Vec3| (p / NEAR).floor().as_ivec3();
    let mut shoe: HashMap<glam::IVec3, Vec<Vec3>> = HashMap::new();
    for mesh in file.meshes.iter().filter(|m| m.name == "Outfit (part)") {
        for (data, mat) in &mesh.parts {
            let Some(name) = mat.and_then(|m| file.materials.get(m)).map(|m| m.name.as_str()) else { continue };
            if piece_of(name) != "feet" || !worn(name) {
                continue;
            }
            // (all over each triangle: a shoe's are often bigger than the skin's)
            // (and only where it's solid: ribbons up a bare shin cover nothing)
            for (t, _) in data.indices.chunks_exact(3).zip(solid_triangles(data, picture_of(file, *mat))).filter(|(_, solid)| *solid) {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(data.vertices[t[k] as usize].pos));
                let n = ((a.distance(b).max(b.distance(c)).max(c.distance(a)) / 0.008).ceil() as usize).clamp(1, 24);
                for i in 0..=n {
                    for j in 0..=n - i {
                        let p = a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32);
                        shoe.entry(key(p)).or_default().push(p);
                    }
                }
            }
        }
    }
    if shoe.is_empty() {
        return 0;
    }
    let inside = |p: Vec3| {
        let c = key(p);
        (0..27).any(|k| shoe.get(&(c + glam::ivec3(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1))).is_some_and(|l| l.iter().any(|q| q.y > p.y + 0.006 && q.distance_squared(p) < NEAR * NEAR)))
    };
    let mut gone = 0;
    let is_skin: Vec<bool> = file.materials.iter().map(|m| { let n = m.name.to_ascii_lowercase(); n.contains("body") && n.contains("skin") }).collect();
    for (data, _) in file.meshes.iter_mut().flat_map(|m| &mut m.parts).filter(|p| p.1.is_some_and(|m| is_skin.get(m) == Some(&true))) {
        let hide: Vec<bool> = data.vertices.iter().map(|v| inside(Vec3::from(v.pos))).collect();
        let was = data.indices.len();
        data.indices = data.indices.chunks_exact(3).filter(|t| !t.iter().all(|i| hide[*i as usize])).flatten().copied().collect();
        gone += (was - data.indices.len()) / 3;
    }
    gone
}

/// Puts a costume from any VRM (not only VRoid: its bones are matched by their humanoid role, like hips or left upper
/// leg) on the base in place of the base's own outfit. `wanted(mesh name, material name)` picks the costume's parts.
/// The costume's own bones (wings, a tail, ribbons) come with it, with their swing. Gives how many parts were moved.
pub fn transplant_costume(base: &mut ModelFile, donor: &ModelFile, wanted: &dyn Fn(&str, &str) -> bool) -> Result<usize, String> {
    let role_of: HashMap<usize, &str> = donor.humanoid.iter().map(|(r, n)| (*n, r.as_str())).collect();
    let base_role: HashMap<&str, usize> = base.humanoid.iter().map(|(r, n)| (r.as_str(), *n)).collect();
    if base_role.is_empty() || role_of.is_empty() {
        return Err("both need humanoid bones".into());
    }
    let mapped = |d: usize| role_of.get(&d).and_then(|r| base_role.get(r)).copied();
    let mut pieces = Vec::new();
    for (ni, node) in donor.nodes.iter().enumerate() {
        let (Some(k), Some(_)) = (node.mesh, node.skin) else { continue };
        let mesh = &donor.meshes[k];
        for (pi, (_, mat)) in mesh.parts.iter().enumerate() {
            let mname = mat.and_then(|m| donor.materials.get(m)).map(|m| m.name.clone()).unwrap_or_default();
            if wanted(&mesh.name, &mname) {
                pieces.push((k, pi, ni));
            }
        }
    }
    if pieces.is_empty() {
        return Err("the costume has no parts".into());
    }
    let base_world = rest_world(base);
    let donor_world = rest_world(donor);
    let donor_parent = parents(donor);
    let depth = |i: usize| {
        let mut d = 0;
        let mut at = donor_parent[i];
        while let Some(p) = at {
            d += 1;
            at = donor_parent[p];
        }
        d
    };
    let mut order: Vec<usize> = (0..donor.nodes.len()).collect();
    order.sort_by_key(|&i| depth(i));
    // how far each donor bone moves to sit on the base's body
    let mut shift = vec![Vec3::ZERO; donor.nodes.len()];
    for &d in &order {
        shift[d] = match mapped(d) {
            Some(b) => base_world[b].w_axis.truncate() - donor_world[d].w_axis.truncate(),
            None => donor_parent[d].map(|p| shift[p]).unwrap_or(Vec3::ZERO),
        };
    }
    // the costume's own bones: those its parts bend with that aren't body bones, the swing chains they're in, and
    // the bones between them and the body
    let mut own: std::collections::BTreeSet<usize> = Default::default();
    for &(k, pi, ni) in &pieces {
        let skin = &donor.skins[donor.nodes[ni].skin.unwrap_or(0)];
        let data = &donor.meshes[k].parts[pi].0;
        for (j, w) in data.joints.iter().zip(&data.weights) {
            for c in 0..4 {
                if w[c] > 0.0 {
                    if let Some(&n) = skin.joints.get(j[c] as usize) {
                        if mapped(n).is_none() {
                            own.insert(n);
                        }
                    }
                }
            }
        }
    }
    for chain in &donor.springs {
        if chain.joints.iter().any(|j| own.contains(&j.node)) {
            own.extend(chain.joints.iter().map(|j| j.node).filter(|&n| mapped(n).is_none()));
        }
    }
    let mut more = Vec::new();
    for &n in &own {
        let mut at = donor_parent[n];
        while let Some(p) = at {
            if mapped(p).is_some() || own.contains(&p) || donor.nodes[p].mesh.is_some() {
                break;
            }
            more.push(p);
            at = donor_parent[p];
        }
    }
    own.extend(more);

    // the base's own outfit goes
    let cloth_mats: Vec<bool> = base.materials.iter().map(|m| is_clothing(&m.name)).collect();
    for mesh in base.meshes.iter_mut() {
        let keep: Vec<bool> = mesh.parts.iter().map(|(_, m)| !m.is_some_and(|m| cloth_mats.get(m).copied().unwrap_or(false))).collect();
        let mut k = keep.iter();
        mesh.parts.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        if mesh.morphs.len() == keep.len() {
            mesh.morphs.retain(|_| *k.next().unwrap());
        }
    }
    let hips = base_role.get("hips").copied().unwrap_or(0);
    let mut moved: HashMap<usize, usize> = HashMap::new();
    let mut world_of_new: HashMap<usize, Mat4> = HashMap::new();
    for &d in order.iter().filter(|d| own.contains(d)) {
        let parent = match donor_parent[d] {
            Some(p) if moved.contains_key(&p) => moved[&p],
            Some(p) => mapped(p).unwrap_or(hips),
            None => hips,
        };
        let parent_world = world_of_new.get(&parent).copied().unwrap_or(base_world.get(parent).copied().unwrap_or(Mat4::IDENTITY));
        let want = Mat4::from_translation(shift[d]) * donor_world[d];
        let (scale, rotation, translation) = (parent_world.inverse() * want).to_scale_rotation_translation();
        base.nodes.push(NodeAsset { name: format!("Costume_{}", donor.nodes[d].name), translation, rotation, scale, mesh: None, skin: None, light: None, children: Vec::new() });
        let n = base.nodes.len() - 1;
        base.nodes[parent].children.push(n);
        moved.insert(d, n);
        world_of_new.insert(n, want);
    }
    let world_now = rest_world(base);
    let mut joints: Vec<usize> = Vec::new();
    let mut joint_of: HashMap<usize, u8> = HashMap::new();
    let mut map_joint = |d: usize, joints: &mut Vec<usize>| -> u8 {
        if let Some(&j) = joint_of.get(&d) {
            return j;
        }
        let mut at = Some(d);
        let mut node = hips;
        while let Some(x) = at {
            if let Some(n) = moved.get(&x).copied().or_else(|| mapped(x)) {
                node = n;
                break;
            }
            at = donor_parent[x];
        }
        let j = joints.iter().position(|&x| x == node).unwrap_or_else(|| {
            joints.push(node);
            joints.len() - 1
        }) as u8;
        joint_of.insert(d, j);
        j
    };
    let mut image_of: HashMap<usize, usize> = HashMap::new();
    let mut material_of: HashMap<usize, usize> = HashMap::new();
    let mut new_parts = Vec::new();
    for &(k, pi, ni) in &pieces {
        let (data, mat) = &donor.meshes[k].parts[pi];
        let skin = &donor.skins[donor.nodes[ni].skin.unwrap_or(0)];
        let mut data = data.clone();
        crate::hair_parts::compact(&mut data);
        if data.joints.len() != data.vertices.len() || data.weights.len() != data.vertices.len() {
            continue;
        }
        for i in 0..data.vertices.len() {
            let (j, w) = (data.joints[i], data.weights[i]);
            let mut offset = Vec3::ZERO;
            let mut out = [0u8; 4];
            for c in 0..4 {
                let d = skin.joints.get(j[c] as usize).copied().unwrap_or(0);
                offset += shift.get(d).copied().unwrap_or(Vec3::ZERO) * w[c];
                out[c] = map_joint(d, &mut joints);
            }
            let v = &mut data.vertices[i];
            v.pos = (Vec3::from(v.pos) + offset).into();
            data.joints[i] = out;
        }
        // its materials are named for the costume (so the creator treats them as clothing)
        let new_mat = mat.map(|m| {
            *material_of.entry(m).or_insert_with(|| {
                let mut copy = donor.materials[m].clone();
                copy.name = format!("Costume_{}_CLOTH", copy.name);
                let mut img = |t: Option<usize>| {
                    t.map(|t| {
                        *image_of.entry(t).or_insert_with(|| {
                            base.images.push(donor.images[t].clone());
                            base.images.len() - 1
                        })
                    })
                };
                copy.texture = img(copy.texture);
                copy.normal_map = img(copy.normal_map);
                copy.metal_rough_map = img(copy.metal_rough_map);
                copy.emissive_map = img(copy.emissive_map);
                base.materials.push(copy);
                base.materials.len() - 1
            })
        });
        new_parts.push((data, new_mat));
    }
    if joints.len() > 255 {
        return Err(format!("the costume bends with {} bones, more than 255", joints.len()));
    }
    let inverse_bind = joints.iter().map(|&n| world_now[n].inverse()).collect();
    base.skins.push(SkinAsset { joints, inverse_bind });
    let skin = base.skins.len() - 1;
    let count = new_parts.len();
    base.meshes.push(MeshAsset { name: "Costume (part)".into(), parts: new_parts, morphs: vec![Vec::new(); count] });
    base.nodes.push(NodeAsset { name: "Costume part".into(), translation: Vec3::ZERO, rotation: glam::Quat::IDENTITY, scale: Vec3::ONE, mesh: Some(base.meshes.len() - 1), skin: Some(skin), light: None, children: Vec::new() });
    base.roots.push(base.nodes.len() - 1);
    base.springs.retain(|c| !c.joints.iter().any(|j| base.nodes.get(j.node).is_some_and(|n| is_clothing_bone(&n.name))));
    for chain in &donor.springs {
        if !chain.joints.iter().all(|j| moved.contains_key(&j.node)) {
            continue;
        }
        let mut joints = chain.joints.clone();
        for j in &mut joints {
            j.node = moved[&j.node];
        }
        base.springs.push(SpringChain { joints, colliders: Vec::new() });
    }
    Ok(count)
}

/// Whether a model's outfit is a VRoid one (its clothing named "..._CLOTH").
pub fn is_vroid_outfit(file: &ModelFile) -> bool {
    has_outfit(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_are_known_by_name() {
        assert_eq!(piece_of("N00_005_01_Tops_01_CLOTH (Instance)"), "top");
        assert_eq!(piece_of("N00_000_00_Onepiece_00_CLOTH (Instance)"), "top");
        assert_eq!(piece_of("N00_001_02_Bottoms_01_CLOTH (Instance)"), "bottom");
        assert_eq!(piece_of("N00_008_01_Shoes_01_CLOTH_01 (Instance)"), "feet");
        assert_eq!(piece_of("N00_000_00_Accessory_Tie_00_CLOTH (Instance)"), "neck");
        assert_eq!(piece_of("N00_000_00_Accessory_CatEar_00_CLOTH (Instance)"), "head");
        assert_eq!(piece_of("N00_000_00_Legwear_00_CLOTH (Instance)"), "legs");
    }

    #[test]
    fn a_borrowed_shoe_covers_the_foot_only_while_it_is_worn() {
        use hearth_assets::MaterialAsset;
        // a wall of skin a foot tall, and a shoe 4 inches tall just behind it (the skin pokes through)
        let wall = |tall: f32, z: f32| {
            let n = 20u32;
            let vertices = (0..=n).flat_map(|k| [0.0f32, 0.02].map(|x| hearth_render::Vertex { pos: [x, tall * k as f32 / n as f32, z], normal: [0.0, 0.0, 1.0], uv: [0.0; 2] })).collect();
            hearth_render::MeshData { vertices, indices: (0..n).flat_map(|k| [k * 2, k * 2 + 1, k * 2 + 2, k * 2 + 1, k * 2 + 3, k * 2 + 2]).collect(), ..Default::default() }
        };
        let named = |n: &str| MaterialAsset { name: n.into(), ..Default::default() };
        let make = |mesh: &str| ModelFile {
            meshes: vec![MeshAsset { name: "Body".into(), parts: vec![(wall(0.3, 0.0), Some(0))], morphs: vec![] }, MeshAsset { name: mesh.into(), parts: vec![(wall(0.1, -0.01), Some(1))], morphs: vec![] }],
            materials: vec![named("Body_00_SKIN"), named("Shoes_01_CLOTH")],
            ..Default::default()
        };
        let mut f = make("Outfit (part)");
        assert!(tuck_feet(&mut f, &|_| true) > 0);
        let skin = &f.meshes[0].parts[0].0;
        let lowest = skin.indices.iter().map(|i| skin.vertices[*i as usize].pos[1]).fold(f32::MAX, f32::min);
        assert!((0.05..0.1).contains(&lowest), "skin starts at {lowest}, the shoe ends at 0.1");
        assert_eq!(tuck_feet(&mut make("Outfit (part)"), &|_| false), 0, "shoes off: the whole foot");
        assert_eq!(tuck_feet(&mut make("Body"), &|_| true), 0, "her own shoes fit");
    }

    #[test]
    fn see_through_cloth_does_not_hide_skin() {
        // a strip of cloth, its right half painted see-through
        let at = |x: f32, y: f32| hearth_render::Vertex { pos: [x, y, 0.0], normal: [0.0, 0.0, 1.0], uv: [x, y] };
        let data = hearth_render::MeshData { vertices: (0..=8).flat_map(|k| [at(k as f32 / 8.0, 0.1), at(k as f32 / 8.0, 0.9)]).collect(), indices: (0..8u32).flat_map(|k| [k * 2, k * 2 + 2, k * 2 + 1, k * 2 + 1, k * 2 + 2, k * 2 + 3]).collect(), ..Default::default() };
        let picture = hearth_assets::Image { rgba: (0..64).flat_map(|k| [255, 255, 255, if k % 8 < 4 { 255 } else { 0 }]).collect(), width: 8, height: 8 };
        let solid: Vec<f32> = solid_points(&data, Some(&picture)).into_iter().map(|k| data.vertices[k].pos[0]).collect();
        assert!(!solid.is_empty() && solid.iter().all(|x| *x < 0.5), "{solid:?}");
        assert_eq!(solid_points(&data, None).len(), data.vertices.len());
    }

    #[test]
    fn clothing_is_known_by_name() {
        assert!(is_clothing("N00_010_01_Onepiece_00_CLOTH_01 (Instance)"));
        assert!(is_clothing("N00_008_01_Shoes_01_CLOTH (Instance)"));
        assert!(!is_clothing("N00_000_00_Body_00_SKIN (Instance)"));
        assert!(is_clothing_bone("J_Sec_L_SkirtSide0_01"));
        assert!(!is_clothing_bone("J_Sec_Hair1_01"));
        assert!(!is_clothing_bone("J_Sec_L_Bust1"));
        assert!(!is_clothing_bone("J_Bip_C_Hips"));
    }
}
