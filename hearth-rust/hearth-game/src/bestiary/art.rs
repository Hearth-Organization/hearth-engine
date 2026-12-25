//! Monsters made from their pictures (Hearth Forge's models of the game's own art): the fine one and the one for far
//! off, to their real size, with the moves Forge gave them ("Idle", "Walk"). One without bones yet breathes and bobs.

use super::Monster;
use glam::{Mat4, Vec3};
use hearth_assets::ModelFile;
use hearth_render::crowd::BAKE_FPS;
use hearth_render::{BakedFrames, MeshData};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::path::Path;

struct Read {
    mesh: MeshData,
    skin: Vec<u8>,
    glow: Vec<u8>,
    side: u32,
    node: usize,
    bones: Option<usize>,
    /// From the mesh to the model.
    place: Mat4,
}

fn read(file: &ModelFile) -> Result<Read, String> {
    let rest: Vec<_> = file.nodes.iter().map(|n| n.rotation).collect();
    let world = crate::vrm::world_matrices(file, &rest);
    let (node, n) = file.nodes.iter().enumerate().find(|(_, n)| n.mesh.is_some()).ok_or("no model in it")?;
    let mesh = file.meshes.get(n.mesh.unwrap_or(0)).ok_or("no model in it")?;
    let mut out = MeshData::default();
    let (mut picture, mut shining) = (None, None);
    for (part, material) in &mesh.parts {
        let from = out.vertices.len() as u32;
        out.vertices.extend_from_slice(&part.vertices);
        out.joints.extend_from_slice(&part.joints);
        out.weights.extend_from_slice(&part.weights);
        out.indices.extend(part.indices.iter().map(|i| i + from));
        picture = picture.or(material.and_then(|m| file.materials.get(m)).and_then(|m| m.texture).and_then(|t| file.images.get(t)));
        shining = shining.or(material.and_then(|m| file.materials.get(m)).filter(|m| m.emissive != [0.0; 3]).and_then(|m| m.emissive_map).and_then(|t| file.images.get(t)));
    }
    let p = picture.ok_or("no picture on it")?;
    if p.width != p.height || out.vertices.is_empty() {
        return Err("its picture isn't square, or it's empty".into());
    }
    Ok(Read { mesh: out, skin: p.rgba.clone(), glow: shining.filter(|g| (g.width, g.height) == (p.width, p.height)).map(|g| g.rgba.clone()).unwrap_or_default(), side: p.width, node, bones: n.skin, place: world[node] })
}

/// How fast its walk goes (the model's own lengths a second), as Forge wrote it beside the move.
fn speed(bytes: &[u8], clip: &str) -> Option<f32> {
    let long = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    let js: serde_json::Value = serde_json::from_slice(bytes.get(20..20 + long)?).ok()?;
    let a = js["animations"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(clip)))?;
    a["extras"]["hearthForge"]["speed"].as_f64().map(|v| v as f32)
}

#[derive(serde::Deserialize)]
struct Ahead {
    forward: [f32; 2],
}

fn halved(rgba: &[u8], side: u32) -> Vec<u8> {
    let s = side as usize;
    (0..s / 2).flat_map(|y| (0..s / 2).flat_map(move |x| (0..4).map(move |c| {
        let at = |x: usize, y: usize| rgba[(y * s + x) * 4 + c] as u32;
        ((at(x * 2, y * 2) + at(x * 2 + 1, y * 2) + at(x * 2, y * 2 + 1) + at(x * 2 + 1, y * 2 + 1) + 2) / 4) as u8
    }))).collect()
}

/// Where a person sits on the animal half of one of the half-people: the bone that carries them, where their hips' middle goes
/// (once the model stands to its size), how far they lean forward (radians), and how big they are against a person of 1.67 m.
#[derive(Clone, Copy, Debug)]
pub struct Seat {
    pub bone: usize,
    pub at: Vec3,
    pub lean: f32,
    pub person: f32,
}

/// The seat marked in a half's file (`extras`: `seat`, `lean`, `person`; the bone called "seat").
pub fn seat(near: &Path, size_ft: f32) -> Option<Seat> {
    let at = mark(near, size_ft, "seat")?;
    let bytes = std::fs::read(near).ok()?;
    let long = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    let js: serde_json::Value = serde_json::from_slice(bytes.get(20..20 + long)?).ok()?;
    let number = |k: &str| [&js, &js["asset"], &js["scenes"][0]].into_iter().find_map(|v| v["extras"][k].as_f64()).map(|v| v as f32);
    let file = hearth_assets::from_bytes(&bytes).ok()?;
    let a = read(&file).ok()?;
    let bone = file.skins.get(a.bones?)?.joints.iter().position(|j| file.nodes[*j].name.eq_ignore_ascii_case("seat"))?;
    let up = Mat4::from_rotation_x(FRAC_PI_2) * a.place;
    let (lo, hi) = a.mesh.vertices.iter().map(|v| up.transform_point3(v.pos.into())).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let scale = size_ft.max(0.5) * 0.3048 / (hi - lo).max_element().max(1e-4);
    Some(Seat { bone, at, lean: number("lean").unwrap_or(0.0).to_radians(), person: number("person").unwrap_or(1.0) * scale })
}

/// A place marked in a model's file (`extras`: `{"gate": [x, y, z]}`, in its own units), where it is once the model stands to
/// its size as `load` stands it.
pub fn mark(near: &Path, size_ft: f32, name: &str) -> Option<Vec3> {
    let bytes = std::fs::read(near).ok()?;
    let long = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    let js: serde_json::Value = serde_json::from_slice(bytes.get(20..20 + long)?).ok()?;
    let spot = |v: &serde_json::Value| -> Option<Vec3> { let v = &v["extras"]; let v = if v[name].is_array() { &v[name] } else { &v["hearthForge"][name] }; Some(Vec3::new(v[0].as_f64()? as f32, v[1].as_f64()? as f32, v[2].as_f64()? as f32)) };
    let p = spot(&js).or_else(|| spot(&js["asset"])).or_else(|| js["scenes"].as_array()?.iter().find_map(&spot)).or_else(|| js["nodes"].as_array()?.iter().find_map(&spot))?;
    let a = read(&hearth_assets::from_bytes(&bytes).ok()?).ok()?;
    let up = Mat4::from_rotation_x(FRAC_PI_2);
    let (lo, hi) = a.mesh.vertices.iter().map(|v| (up * a.place).transform_point3(v.pos.into())).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let scale = size_ft.max(0.5) * 0.3048 / (hi - lo).max_element().max(1e-4);
    Some((up.transform_point3(p) - Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z)) * scale)
}

/// The monster in `near` (and the small one in `far`, for far off), `size_ft` along its longest side.
pub fn load(near: &Path, far: &Path, size_ft: f32) -> Result<(Monster, Monster), String> {
    let bytes = std::fs::read(near).map_err(|e| format!("{}: {e}", near.display()))?;
    let file = hearth_assets::from_bytes(&bytes)?;
    let mut a = read(&file)?;
    let mut b = read(&hearth_assets::load(far)?)?;
    // y up, looking along +z (or the way `<name>.json` says, `{"forward": [x, z]}`: some were drawn from the side): to
    // z up, looking along -y, on the ground, to its real size
    let ahead = std::fs::read(near.with_extension("json")).ok().and_then(|j| serde_json::from_slice::<Ahead>(&j).ok()).map_or([0.0, 1.0], |a| a.forward);
    let up = Mat4::from_rotation_x(FRAC_PI_2) * Mat4::from_rotation_y(-ahead[0].atan2(ahead[1]));
    let (lo, hi) = a.mesh.vertices.iter().map(|v| (up * a.place).transform_point3(v.pos.into())).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let scale = size_ft.max(0.5) * 0.3048 / (hi - lo).max_element().max(1e-4);
    let mid = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
    let real = Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(-mid) * up;
    let into = [real * a.place, real * b.place];
    // the far one follows the bones the nearest bit of the fine one follows
    let bone = |n: &str| file.animations.iter().find(|c| c.name.eq_ignore_ascii_case(n));
    let rigged = a.bones.filter(|_| a.mesh.joints.len() == a.mesh.vertices.len()).zip(bone("Idle").zip(bone("Walk")));
    let at: Vec<Vec3> = a.mesh.vertices.iter().map(|v| into[0].transform_point3(v.pos.into())).collect();
    if rigged.is_some() {
        (b.mesh.joints, b.mesh.weights) = b.mesh.vertices.iter().map(|v| {
            let p = into[1].transform_point3(v.pos.into());
            let k = (0..at.len()).min_by(|x, y| at[*x].distance_squared(p).total_cmp(&at[*y].distance_squared(p))).unwrap_or(0);
            (a.mesh.joints[k], a.mesh.weights[k])
        }).unzip();
    } else {
        for m in [&mut a.mesh, &mut b.mesh] {
            m.joints = vec![[0; 4]; m.vertices.len()];
            m.weights = vec![[1.0, 0.0, 0.0, 0.0]; m.vertices.len()];
        }
    }
    let mut acts = Vec::new();
    let (moves, stride, pace) = match rigged {
        Some((skin, (idle, walk))) => {
            // (with its fighting moves, from beast_moves.py: those carry the body about over its paws, so it's left where they put it)
            let more: Vec<&hearth_assets::AnimationAsset> = ["Gallop", "Prowl", "Bite", "Claw", "Flinch", "Fall"].iter().filter_map(|n| bone(n)).collect();
            let all: Vec<&hearth_assets::AnimationAsset> = [idle, walk].into_iter().chain(more.iter().copied()).collect();
            let mut m = crate::crowd::bake(&file, skin, a.node, &all, more.is_empty())?;
            acts = more.iter().enumerate().map(|(k, c)| (c.name.to_lowercase(), k + 2, speed(&bytes, &c.name).unwrap_or(0.0) * scale)).collect();
            let back = into[0].inverse();
            m.matrices.iter_mut().for_each(|k| *k = into[0] * *k * back);
            let pace = speed(&bytes, "Walk").unwrap_or(0.6) * scale;
            (m, pace * walk.length, pace)
        }
        None => {
            let (tall, long) = ((hi.z - lo.z) * scale, (hi - lo).max_element() * scale);
            let round = |s: f32, f: &dyn Fn(f32) -> Mat4| -> Vec<Vec<Mat4>> { let n = (s * BAKE_FPS).round().max(8.0) as usize; (0..n).map(|k| vec![f(k as f32 / n as f32 * TAU)]).collect() };
            let mut m = BakedFrames::new(1);
            let slow = long.sqrt().clamp(0.5, 2.5);
            m.push_clip("stand", round(2.8 * slow, &|t| Mat4::from_scale(Vec3::new(1.0 + 0.006 * t.sin(), 1.0 + 0.006 * t.sin(), 1.0 + 0.014 * t.sin()))))?;
            m.push_clip("walk", round(0.8 * slow, &|t| Mat4::from_translation(Vec3::Z * tall * 0.03 * t.sin().abs()) * Mat4::from_rotation_y(0.035 * t.sin()) * Mat4::from_rotation_x(0.025 * (t * 2.0).sin())))?;
            (m, long * 0.8, long / slow)
        }
    };
    if size_ft < 5.0 && a.side >= 2048 {
        if !a.glow.is_empty() {
            a.glow = halved(&a.glow, a.side);
        }
        (a.skin, a.side) = (halved(&a.skin, a.side), a.side / 2);
    }
    let done = |mut r: Read, into: Mat4, moves: BakedFrames, acts: Vec<(String, usize, f32)>| -> Monster {
        for v in &mut r.mesh.vertices {
            v.pos = into.transform_point3(v.pos.into()).into();
            v.normal = into.transform_vector3(v.normal.into()).normalize_or(Vec3::Z).into();
        }
        let round = r.mesh.vertices.iter().map(|v| v.pos[0].abs().max(v.pos[1].abs())).fold(0.0, f32::max);
        Monster { mesh: r.mesh, skin: r.skin, glow: r.glow, side: r.side, moves, stride, pace, tall: (hi.z - lo.z) * scale, round, acts }
    };
    Ok((done(a, into[0], moves, acts), done(b, into[1], BakedFrames::default(), Vec::new())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model with no bones: to its size, on the ground, looking along -y, and still breathing.
    #[test]
    fn one_without_bones_stands_and_walks() {
        // a wedge in glTF: 2 long (z), 1 high (y), its nose at +z
        let pos: [[f32; 3]; 4] = [[-0.25, 0.0, -1.0], [0.25, 0.0, -1.0], [0.0, 1.0, -1.0], [0.0, 0.0, 1.0]];
        let idx: [u16; 12] = [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3];
        let uv = [[0.0f32, 0.0]; 4];
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(4, 4).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut bin: Vec<u8> = pos.iter().flatten().chain(uv.iter().flatten()).flat_map(|f| f.to_le_bytes()).collect();
        bin.extend(idx.iter().flat_map(|i| i.to_le_bytes()));
        let from = bin.len();
        bin.extend(&png);
        while bin.len() % 4 != 0 { bin.push(0) }
        let js = serde_json::json!({"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}], "buffers": [{"byteLength": bin.len()}],
            "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 48}, {"buffer": 0, "byteOffset": 48, "byteLength": 32}, {"buffer": 0, "byteOffset": 80, "byteLength": 24}, {"buffer": 0, "byteOffset": from, "byteLength": png.len()}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-0.25, 0.0, -1.0], "max": [0.25, 1.0, 1.0]}, {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2"}, {"bufferView": 2, "componentType": 5123, "count": 12, "type": "SCALAR"}],
            "images": [{"bufferView": 3, "mimeType": "image/png"}], "textures": [{"source": 0}], "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "indices": 2, "material": 0}]}]}).to_string();
        let mut js = js.into_bytes();
        while js.len() % 4 != 0 { js.push(b' ') }
        let mut glb = b"glTF".to_vec();
        for n in [2u32, (28 + js.len() + bin.len()) as u32, js.len() as u32, 0x4E4F534A] { glb.extend(n.to_le_bytes()) }
        glb.extend(&js);
        for n in [bin.len() as u32, 0x004E4942] { glb.extend(n.to_le_bytes()) }
        glb.extend(&bin);
        let dir = std::env::temp_dir().join(format!("nd-art-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.glb");
        std::fs::write(&p, &glb).unwrap();
        let (near, far) = load(&p, &p, 10.0).unwrap();
        // drawn from the side: its file says which way it looks
        std::fs::write(dir.join("a.json"), "{\"forward\": [1.0, 0.0]}").unwrap();
        let side = load(&p, &p, 10.0).unwrap().0;
        let nose = side.mesh.vertices.iter().map(|v| Vec3::from(v.pos)).max_by(|a, b| a.x.abs().total_cmp(&b.x.abs())).unwrap();
        assert!(nose.x.abs() > 1.4 && side.mesh.vertices.iter().all(|v| v.pos[1] > -0.5), "its +x side goes to -y: {nose}");
        std::fs::remove_dir_all(&dir).ok();
        let nose = near.mesh.vertices.iter().map(|v| Vec3::from(v.pos)).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        assert!((nose - Vec3::new(0.0, -1.524, 0.0)).length() < 1e-3, "10 feet long, its nose along -y: {nose}");
        assert!((near.tall - 1.524).abs() < 1e-3 && near.mesh.vertices.iter().all(|v| v.pos[2] > -1e-4));
        assert_eq!((near.moves.clips.len(), near.moves.bones, far.mesh.joints.len()), (2, 1, far.mesh.vertices.len()));
        assert!(near.stride > 0.5 && near.pace > 0.3);
    }
}
