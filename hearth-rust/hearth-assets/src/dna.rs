//! MetaHuman DNA files (`.dna`): a face (or body) rig's description: its joints, their hierarchy and neutral pose,
//! its face controls and blend-shape channels, its meshes and levels of detail. Read so a DNA head's skeleton and
//! controls can drive a Hearth character's face.
//!
//! The file layout follows Epic Games' OpenRigLogic DNA library (MIT License, Copyright (c) 2026 Epic Games, Inc.;
//! its notice is kept in `hearth-assets/OPENRIGLOGIC-LICENSE.txt`). This is our own Rust reader of that layout:
//! big-endian numbers, sizes as 32-bit counts; "DNA", a version, then (from version 2.2) an index of layers by
//! four-letter id with their offsets, or (2.1) a table of section offsets. The descriptor ("desc") and definition
//! ("defn") layers are read; behaviour and geometry are left for later.

use glam::Vec3;

/// A DNA file's rig description.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DnaRig {
    pub generation: u16,
    pub version: u16,
    pub name: String,
    pub archetype: u16,
    pub gender: u16,
    pub age: u16,
    pub metadata: Vec<(String, String)>,
    /// 0 centimetres, 1 metres; 0 degrees, 1 radians.
    pub translation_unit: u16,
    pub rotation_unit: u16,
    /// Which way each axis points (OpenRigLogic's numbering).
    pub coordinate_system: [u16; 3],
    pub lod_count: u16,
    pub max_lod: u16,
    pub complexity: String,
    pub db_name: String,
    pub gui_controls: Vec<String>,
    pub raw_controls: Vec<String>,
    pub joints: Vec<DnaJoint>,
    pub blend_shapes: Vec<String>,
    pub animated_maps: Vec<String>,
    pub meshes: Vec<String>,
}

/// A joint: its name, parent, and neutral place and turn (Euler angles in `rotation_unit`), relative to its parent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DnaJoint {
    pub name: String,
    pub parent: Option<usize>,
    pub translation: Vec3,
    pub rotation: Vec3,
}

struct In<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.b.len()).ok_or("the DNA file ends early (it may be cut short)")?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().map_err(|_| "bad number")?))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().map_err(|_| "bad number")?))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn count(&mut self) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n > self.b.len() {
            return Err(format!("the DNA file says {n} items follow, more than it holds: it's damaged"));
        }
        Ok(n)
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.count()?;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn strings(&mut self) -> Result<Vec<String>, String> {
        (0..self.count()?).map(|_| self.string()).collect()
    }
    fn u16s(&mut self) -> Result<Vec<u16>, String> {
        (0..self.count()?).map(|_| self.u16()).collect()
    }
    fn f32s(&mut self) -> Result<Vec<f32>, String> {
        (0..self.count()?).map(|_| self.f32()).collect()
    }
    /// A level-of-detail mapping (which rows each level uses): skipped.
    fn lod_mapping(&mut self) -> Result<(), String> {
        self.u16s()?;
        for _ in 0..self.count()? {
            self.u16s()?;
        }
        Ok(())
    }
    fn vec3s(&mut self) -> Result<Vec<Vec3>, String> {
        let (x, y, z) = (self.f32s()?, self.f32s()?, self.f32s()?);
        if x.len() != y.len() || y.len() != z.len() {
            return Err("the DNA file's joint places don't line up: it's damaged".into());
        }
        Ok((0..x.len()).map(|i| Vec3::new(x[i], y[i], z[i])).collect())
    }
}

const DESC: u32 = u32::from_be_bytes(*b"desc");
const DEFN: u32 = u32::from_be_bytes(*b"defn");

/// Reads a DNA file's descriptor and definition. Says in plain words what's wrong with one it can't read.
pub fn read(bytes: &[u8]) -> Result<DnaRig, String> {
    let mut r = In { b: bytes, at: 0 };
    if r.take(3).ok() != Some(b"DNA".as_slice()) {
        return Err("this isn't a DNA file (it doesn't start with \"DNA\")".into());
    }
    let (generation, version) = (r.u16()?, r.u16()?);
    if generation != 2 {
        return Err(format!("DNA version {generation}.{version} isn't one this reader knows (2.1 to 2.x)"));
    }
    let (desc, defn) = if version <= 1 {
        let offsets: Vec<u32> = (0..8).map(|_| r.u32()).collect::<Result<_, _>>()?;
        (offsets[0] as usize, offsets[1] as usize)
    } else {
        let mut desc = None;
        let mut defn = None;
        for _ in 0..r.count()? {
            let (id, _ver, offset, _size) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
            match id {
                DESC => desc = Some(offset as usize),
                DEFN => defn = Some(offset as usize),
                _ => {}
            }
        }
        (desc.ok_or("the DNA file has no descriptor layer")?, defn.ok_or("the DNA file has no definition layer (no joints or controls)")?)
    };
    let mut d = In { b: bytes, at: desc };
    let mut rig = DnaRig { generation, version, ..DnaRig::default() };
    rig.name = d.string()?;
    rig.archetype = d.u16()?;
    rig.gender = d.u16()?;
    rig.age = d.u16()?;
    rig.metadata = (0..d.count()?).map(|_| Ok((d.string()?, d.string()?))).collect::<Result<_, String>>()?;
    rig.translation_unit = d.u16()?;
    rig.rotation_unit = d.u16()?;
    rig.coordinate_system = [d.u16()?, d.u16()?, d.u16()?];
    rig.lod_count = d.u16()?;
    rig.max_lod = d.u16()?;
    rig.complexity = d.string()?;
    rig.db_name = d.string()?;
    let mut f = In { b: bytes, at: defn };
    for _ in 0..4 {
        f.lod_mapping()?;
    }
    rig.gui_controls = f.strings()?;
    rig.raw_controls = f.strings()?;
    let names = f.strings()?;
    rig.blend_shapes = f.strings()?;
    rig.animated_maps = f.strings()?;
    rig.meshes = f.strings()?;
    // which blend-shape channels each mesh has (from, to): skipped
    f.u16s()?;
    f.u16s()?;
    let hierarchy = f.u16s()?;
    let translations = f.vec3s()?;
    let rotations = f.vec3s()?;
    if hierarchy.len() != names.len() || translations.len() != names.len() || rotations.len() != names.len() {
        return Err(format!("the DNA file names {} joints but gives {} parents and {} places: it's damaged", names.len(), hierarchy.len(), translations.len()));
    }
    rig.joints = names
        .into_iter()
        .enumerate()
        .map(|(i, name)| DnaJoint { name, parent: (hierarchy[i] as usize != i).then_some(hierarchy[i] as usize), translation: translations[i], rotation: rotations[i] })
        .collect();
    Ok(rig)
}

/// Writes a rig's descriptor and definition as a DNA 2.7 file (other layers empty): for tests and for saving a
/// rig made or changed here.
pub fn write(rig: &DnaRig) -> Vec<u8> {
    let mut desc = Vec::new();
    let s = |o: &mut Vec<u8>, t: &str| {
        o.extend((t.len() as u32).to_be_bytes());
        o.extend(t.as_bytes());
    };
    let u16v = |o: &mut Vec<u8>, v: &[u16]| {
        o.extend((v.len() as u32).to_be_bytes());
        for x in v {
            o.extend(x.to_be_bytes());
        }
    };
    let f32v = |o: &mut Vec<u8>, v: &[f32]| {
        o.extend((v.len() as u32).to_be_bytes());
        for x in v {
            o.extend(x.to_bits().to_be_bytes());
        }
    };
    let strs = |o: &mut Vec<u8>, v: &[String]| {
        o.extend((v.len() as u32).to_be_bytes());
        for t in v {
            o.extend((t.len() as u32).to_be_bytes());
            o.extend(t.as_bytes());
        }
    };
    s(&mut desc, &rig.name);
    for x in [rig.archetype, rig.gender, rig.age] {
        desc.extend(x.to_be_bytes());
    }
    desc.extend((rig.metadata.len() as u32).to_be_bytes());
    for (k, v) in &rig.metadata {
        s(&mut desc, k);
        s(&mut desc, v);
    }
    for x in [rig.translation_unit, rig.rotation_unit, rig.coordinate_system[0], rig.coordinate_system[1], rig.coordinate_system[2], rig.lod_count, rig.max_lod] {
        desc.extend(x.to_be_bytes());
    }
    s(&mut desc, &rig.complexity);
    s(&mut desc, &rig.db_name);
    let mut defn = Vec::new();
    for _ in 0..4 {
        u16v(&mut defn, &[]);
        defn.extend(0u32.to_be_bytes());
    }
    strs(&mut defn, &rig.gui_controls);
    strs(&mut defn, &rig.raw_controls);
    strs(&mut defn, &rig.joints.iter().map(|j| j.name.clone()).collect::<Vec<_>>());
    strs(&mut defn, &rig.blend_shapes);
    strs(&mut defn, &rig.animated_maps);
    strs(&mut defn, &rig.meshes);
    u16v(&mut defn, &[]);
    u16v(&mut defn, &[]);
    u16v(&mut defn, &rig.joints.iter().enumerate().map(|(i, j)| j.parent.unwrap_or(i) as u16).collect::<Vec<_>>());
    for v in [&rig.joints.iter().map(|j| j.translation).collect::<Vec<_>>(), &rig.joints.iter().map(|j| j.rotation).collect::<Vec<_>>()] {
        f32v(&mut defn, &v.iter().map(|p| p.x).collect::<Vec<_>>());
        f32v(&mut defn, &v.iter().map(|p| p.y).collect::<Vec<_>>());
        f32v(&mut defn, &v.iter().map(|p| p.z).collect::<Vec<_>>());
    }
    let mut out = b"DNA".to_vec();
    out.extend(2u16.to_be_bytes());
    out.extend(7u16.to_be_bytes());
    out.extend(2u32.to_be_bytes());
    let head = out.len() + 2 * 16;
    for (id, body, at) in [(DESC, &desc, head), (DEFN, &defn, head + desc.len())] {
        out.extend(id.to_be_bytes());
        out.extend(0x0001_0001u32.to_be_bytes());
        out.extend((at as u32).to_be_bytes());
        out.extend((body.len() as u32).to_be_bytes());
    }
    out.extend(&desc);
    out.extend(&defn);
    out
}

impl DnaRig {
    /// Each joint's place in the rig (its parents' places and turns added up), in metres.
    pub fn joint_places(&self) -> Vec<Vec3> {
        let unit = if self.translation_unit == 0 { 0.01 } else { 1.0 };
        let to_rad = if self.rotation_unit == 0 { std::f32::consts::PI / 180.0 } else { 1.0 };
        let mut world: Vec<glam::Mat4> = Vec::with_capacity(self.joints.len());
        for j in &self.joints {
            let r = glam::Quat::from_euler(glam::EulerRot::XYZ, j.rotation.x * to_rad, j.rotation.y * to_rad, j.rotation.z * to_rad);
            let local = glam::Mat4::from_rotation_translation(r, j.translation * unit);
            let parent = j.parent.and_then(|p| world.get(p).copied()).unwrap_or(glam::Mat4::IDENTITY);
            world.push(parent * local);
        }
        world.iter().map(|m| m.w_axis.truncate()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> DnaRig {
        let j = |name: &str, parent: Option<usize>, t: [f32; 3], r: [f32; 3]| DnaJoint { name: name.into(), parent, translation: Vec3::from(t), rotation: Vec3::from(r) };
        DnaRig {
            generation: 2,
            version: 7,
            name: "Ada".into(),
            archetype: 1,
            gender: 1,
            age: 25,
            metadata: vec![("made by".into(), "Hearth test".into())],
            translation_unit: 0,
            rotation_unit: 0,
            coordinate_system: [0, 2, 4],
            lod_count: 1,
            max_lod: 0,
            complexity: "Base".into(),
            db_name: "MH.4".into(),
            gui_controls: vec!["CTRL_L_brow_raiseIn.ty".into()],
            raw_controls: vec!["CTRL_expressions.browRaiseInL".into(), "CTRL_expressions.jawOpen".into()],
            joints: vec![j("spine_04", None, [0.0, 140.0, 0.0], [0.0, 0.0, 0.0]), j("neck_01", Some(0), [0.0, 12.0, 0.0], [0.0, 0.0, 90.0]), j("FACIAL_C_Jaw", Some(1), [10.0, 0.0, 2.0], [0.0, 0.0, 0.0])],
            blend_shapes: vec!["head_lod0_mesh__jaw_open".into()],
            animated_maps: vec![],
            meshes: vec!["head_lod0_mesh".into()],
        }
    }

    #[test]
    fn a_dna_rig_reads_back_as_it_was_written() {
        let rig = face();
        let bytes = write(&rig);
        assert_eq!(&bytes[..3], b"DNA");
        assert_eq!(read(&bytes).unwrap(), rig);
        // Places: the jaw hangs off the neck, which is turned a quarter: its 10 cm to the side goes up.
        let p = rig.joint_places();
        assert!((p[2] - Vec3::new(0.0, 1.52 + 0.1, 0.02)).length() < 1e-4, "{:?}", p[2]);
    }

    #[test]
    fn a_damaged_or_wrong_file_is_said_in_plain_words() {
        assert!(read(b"PNG....").unwrap_err().contains("isn't a DNA file"));
        let bytes = write(&face());
        assert!(read(&bytes[..bytes.len() - 7]).unwrap_err().contains("ends early"));
        let mut old = bytes.clone();
        old[3..5].copy_from_slice(&9u16.to_be_bytes());
        assert!(read(&old).unwrap_err().contains("isn't one this reader knows"));
    }
}
