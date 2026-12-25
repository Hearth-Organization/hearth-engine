//! The monsters of a region: those living in the lairs (standing about their fires, on watch, wandering their yards) and
//! those out in the wild (herds and packs roaming a stretch of country). Everyone is kept track of all the time and
//! drawn as a crowd, simpler the further off.

use super::people::{rnd, turn_to};
use glam::{Mat4, Quat, Vec2, Vec3};
use hearth_game::bestiary::{self, Form, kin};
use hearth_game::creator::{Character, Hero, Shoots};
use hearth_render::crowd::{BakedClip, CrowdOf, Crowds, crowd_place};
use hearth_render::{BakedFrames, CrowdDraw, Material, MaterialKind, Object, Renderer, SkinnedObject};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

/// The fine ones reach this far (metres, for one 6 feet tall), and the last of them this far.
const FINE: f32 = 26.0;
const FAR: f32 = 380.0;

/// One to place: which form (its name), where, looking which way, and how far from there it wanders (0: it stays).
pub struct Place {
    pub form: String,
    pub at: Vec3,
    pub yaw: f32,
    pub range: f32,
    /// On something's floor: its height kept.
    pub floor: bool,
    /// Only its wings (a person wears them).
    pub wings: Option<u32>,
    pub grown: Option<f32>,
}

impl Place {
    pub fn new(form: &str, at: Vec3, yaw: f32) -> Place {
        Place { form: form.to_string(), at, yaw, range: 0.0, floor: false, wings: None, grown: None }
    }
    fn key(&self) -> (String, Option<u32>) {
        (self.form.clone(), self.wings)
    }
}

/// The game's list of forms.
pub fn forms(file: &std::path::Path) -> Result<Vec<Form>, String> {
    let list: List = serde_json::from_str(&std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(list.forms)
}

/// The folder of the monster people's parts, by the regions' folder.
pub fn folk_dir(near: &std::path::Path) -> Option<std::path::PathBuf> {
    [near.join("folk"), near.join("../folk"), std::path::PathBuf::from("folk")].into_iter().find(|p| p.join("weapons").is_dir())
}

/// Takes those with a person's shape out of the list, to be made as people; their wings, where they have them, stay. (Those in
/// `folk.json` stay whole: they're made on the shared body with wings and all of their own.)
pub fn people_among(forms: &[Form], shaped: &HashMap<String, kin::Shaped>, all: &mut Vec<Place>) -> Vec<(Place, Form, bestiary::Like)> {
    let mut out = Vec::new();
    for p in std::mem::take(all) {
        let Some((f, like)) = forms.iter().find(|f| f.name == p.form && !shaped.contains_key(&f.id)).and_then(|f| Some((f.clone(), bestiary::person(f)?))) else {
            all.push(p);
            continue;
        };
        if like.wings.is_some() {
            all.push(Place { wings: like.wings, grown: Some(1.0), range: 0.0, ..Place { form: p.form.clone(), ..p } });
        }
        out.push((p, f, like));
    }
    out
}

/// One of the monster people (`bestiary::kin`): their own body, clothes and weapon, moving and fighting as the hero does.
struct Folk {
    hero: Hero,
    colors: [[f32; 3]; hearth_render::crowd::COLORS],
    /// Its size against how it was made.
    scale: f32,
    /// How tall it stood when it was made (metres).
    stands: f32,
    /// Those near enough to be whole: whose they are.
    twins: Vec<(Option<usize>, Hero)>,
}

/// Whole within this (metres), and how many of each look at most.
const WHOLE: f32 = 24.0;
const EACH: usize = 6;
/// How many looks a form has where there are many of it.
const LOOKS: usize = 3;

/// Where monster people are made from: the wardrobe's bodies (its file), the folder of their parts and weapons, and the
/// moves.
pub struct Maker {
    pub wardrobe: std::path::PathBuf,
    pub parts: std::path::PathBuf,
    pub motion: std::path::PathBuf,
    /// Everyone else with a person's shape, by form (`folk.json`, by the parts).
    pub shaped: HashMap<String, kin::Shaped>,
}

/// Who's in `folk.json` in the parts' folder.
pub fn shaped(parts: &std::path::Path) -> HashMap<String, kin::Shaped> {
    kin::shaped(&parts.join("folk.json")).unwrap_or_else(|e| {
        eprintln!("{e}");
        HashMap::new()
    })
}

#[derive(serde::Deserialize)]
struct Bodies {
    kinds: Vec<Body>,
}
#[derive(serde::Deserialize)]
struct Body {
    man: bool,
    base: String,
    skins: Vec<String>,
    #[serde(default)]
    fronts: Vec<String>,
}

/// The person on one of the half-people's animal half: which kinds they are (looks of the monster people), where each has its
/// hips when it stands, and where on the animal they sit.
struct Rider {
    looks: Vec<(usize, Vec3)>,
    seat: bestiary::art::Seat,
}

impl Rider {
    /// Where a person stands to have their hips (`hips`, as they stand by themselves) on the seat, the animal's bones as `bone`.
    fn place(&self, animal: Mat4, bone: Mat4, scale: f32, hips: Vec3, back: Quat) -> Mat4 {
        animal * bone * Mat4::from_translation(self.seat.at) * Mat4::from_rotation_x(self.seat.lean) * Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_quat(back) * Mat4::from_translation(-hips)
    }
}

/// Leaves out what's below the hips: whatever goes mostly with the legs.
fn from_the_hips_up(file: &mut hearth_assets::ModelFile) {
    let mut legs = vec![false; file.nodes.len()];
    let mut todo: Vec<usize> = file.humanoid.iter().filter(|(b, _)| b == "leftUpperLeg" || b == "rightUpperLeg").map(|b| b.1).collect();
    while let Some(n) = todo.pop() {
        if !std::mem::replace(&mut legs[n], true) {
            todo.extend(file.nodes[n].children.iter().copied());
        }
    }
    let worn: Vec<(usize, usize)> = file.nodes.iter().filter_map(|n| Some((n.mesh?, n.skin?))).collect();
    for (m, s) in worn {
        let leg: Vec<bool> = file.skins[s].joints.iter().map(|j| legs[*j]).collect();
        for (part, _) in &mut file.meshes[m].parts {
            if part.joints.len() != part.vertices.len() {
                continue;
            }
            let on: Vec<f32> = part.joints.iter().zip(&part.weights).map(|(j, w)| (0..4).filter(|k| leg.get(j[*k] as usize).copied().unwrap_or(false)).map(|k| w[k]).sum()).collect();
            part.indices = part.indices.chunks_exact(3).filter(|t| t.iter().map(|i| on[*i as usize]).sum::<f32>() < 1.35).flatten().copied().collect();
        }
    }
}

/// One of them made, before it goes on the graphics card.
struct MadeFolk {
    file: hearth_assets::ModelFile,
    far: hearth_game::figure::Figure,
    colors: [[f32; 3]; hearth_render::crowd::COLORS],
    stands: f32,
    shoots: Option<Shoots>,
    /// A whole body of its own, thick at the shoulder.
    bulky: bool,
}

/// Whether it goes about as an ordinary person until it fights: werewolves and the other skin-changers.
fn changes_skin(f: &Form) -> bool {
    f.track == "Fang" && f.stage > 2 || f.track == "Pelt" && f.stage > 1 && f.stage < 12
}

impl Maker {
    /// Who a skin-changer is by day: the same clothes and hair, nothing of the beast.
    fn by_day(&self, f: &Form, which: usize) -> Result<MadeFolk, String> {
        let mut s = self.shaped.get(&f.id).ok_or("it has no person's shape")?.clone();
        let l = |c: &[&str]| c.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        (s.parts, s.parts_woman) = (String::new(), String::new());
        (s.man, s.woman) = ("height=1.02,shoulders=1.10,waist=0.96,bust=0.6".into(), "height=1.00,head=0.94".into());
        (s.skin, s.hair, s.eyes) = (l(&["#f0cfae", "#d8a47c", "#a8744c", "#e8c4a0"]), l(&["#2a1c14", "#6a4426", "#c89a58", "#1a1a1e", "#8a3a20"]), l(&["#c89030", "#8a6a2a"]));
        s.weapons = Vec::new();
        let near = Maker { shaped: HashMap::from([(f.id.clone(), s)]), parts: self.parts.clone(), motion: self.motion.clone(), wardrobe: self.wardrobe.clone() };
        near.make(f, which)
    }

    fn make(&self, f: &Form, which: usize) -> Result<MadeFolk, String> {
        if let Some(h) = kin::half(f, which) {
            let bodies: Bodies = serde_json::from_str(&std::fs::read_to_string(&self.wardrobe).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let b = bodies.kinds.iter().find(|b| b.man == h.man).ok_or("no body for it in the wardrobe")?;
            let hair = if b.fronts.is_empty() { String::new() } else { format!("file:{}", b.fronts[h.hair % b.fronts.len()]) };
            let c = Character { base: b.base.clone(), body: h.build.into(), hair, outfit: format!("skin:{}", b.skins.join("|")), ..Default::default() };
            let names: Vec<&str> = h.gear.wears.iter().map(String::as_str).collect();
            let mut file = Hero::with_wardrobe(&c, h.man, &names)?;
            from_the_hips_up(&mut file);
            return self.finish(file, &names, h.gear.weapon, &h.gear.colors);
        }
        if let Some(s) = self.shaped.get(&f.id) {
            let one = s.one(&f.id, which);
            let bodies: Bodies = serde_json::from_str(&std::fs::read_to_string(&self.wardrobe).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let b = bodies.kinds.iter().find(|b| b.man == one.man).ok_or("no body for it in the wardrobe")?;
            // (heads of hair with cat ears of their own would give a fox four)
            let fronts: Vec<&String> = b.fronts.iter().filter(|f| !f.contains("AvatarSample_D")).collect();
            let hair = if fronts.is_empty() { String::new() } else { format!("file:{}", fronts[one.hair % fronts.len()]) };
            let parts = s.parts(one.man);
            let beast = if parts.is_empty() { String::new() } else { self.parts.join(format!("{parts}.glb")).display().to_string() };
            let c = Character { base: b.base.clone(), body: if one.man { s.man.clone() } else { s.woman.clone() }, beast, hair, outfit: format!("skin:{}", b.skins.join("|")), ..Default::default() };
            let names: Vec<&str> = one.wears.iter().map(String::as_str).collect();
            let file = Hero::with_wardrobe(&c, one.man, &names)?;
            return self.finish(file, &names, &one.weapon, &one.colors).map(|m| MadeFolk { bulky: s.whole, ..m });
        }
        let k = kin::kin(f).ok_or("not one of the monster people")?;
        let g = kin::gear(f, &k, which);
        let bodies: Bodies = serde_json::from_str(&std::fs::read_to_string(&self.wardrobe).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let man = !(k.women && which % 3 == 1);
        let b = bodies.kinds.iter().find(|b| b.man == man).ok_or("no body for it in the wardrobe")?;
        let c = Character { base: b.base.clone(), body: if man { k.man } else { k.woman }.into(), beast: self.parts.join(format!("{}.glb", k.parts)).display().to_string(), outfit: format!("skin:{}", b.skins.join("|")), ..Default::default() };
        let names: Vec<&str> = g.wears.iter().map(String::as_str).collect();
        let file = Hero::with_wardrobe(&c, man, &names)?;
        self.finish(file, &names, g.weapon, &g.colors)
    }

    /// The covered skin left out, the weapon in hand, the colours, and the one for far off.
    fn finish(&self, mut file: hearth_assets::ModelFile, names: &[&str], weapon: &str, dyes: &[(u8, u32)]) -> Result<MadeFolk, String> {
        // (what the clothes cover isn't there: a skeleton's or an orc's skin never shows through)
        let covers: Vec<&str> = names.iter().filter_map(|n| hearth_charmaker::garments::item(n)).flat_map(|i| i.covers).collect();
        let hidden: Vec<bool> = file.materials.iter().map(|m| m.name.to_ascii_lowercase().split_once("_zone_").is_some_and(|(_, z)| covers.contains(&z))).collect();
        for m in &mut file.meshes {
            let keep: Vec<bool> = m.parts.iter().map(|(_, x)| !x.is_some_and(|x| hidden[x])).collect();
            if m.morphs.len() == keep.len() {
                let mut k = keep.iter();
                m.morphs.retain(|_| *k.next().unwrap());
            }
            let mut k = keep.iter();
            m.parts.retain(|_| *k.next().unwrap());
        }
        if !weapon.is_empty() {
            let arm = self.parts.join("weapons").join(format!("{weapon}.glb"));
            hearth_charmaker::held::hold(&mut file, &hearth_assets::load(&arm).map_err(|e| format!("{}: {e}", arm.display()))?, Vec3::ZERO);
        }
        let mut colors = [[0.4; 3]; hearth_render::crowd::COLORS];
        for (s, hex) in dyes {
            colors[*s as usize] = [16, 8, 0].map(|v| (((hex >> v) & 255) as f32 / 255.0).powf(2.2));
        }
        let far = hearth_game::figure::figure(&file, 0.034, &|_| false).ok_or("nothing of it can be seen")?;
        let stands = Hero::stands(&file);
        let shoots = match weapon { "bow" => Some(Shoots::Bow), "staff" => Some(Shoots::Staff), _ => None };
        Ok(MadeFolk { file, far, colors, stands, shoots, bulky: false })
    }
}

/// What stands in the way in the camps (walls, tents, posts, graves), between knee and head height, in little squares.
#[derive(Default)]
pub struct Walls {
    cells: std::collections::HashSet<(i32, i32)>,
}

/// A square's side (metres).
const CELL: f32 = 0.25;

impl Walls {
    /// Adds a mesh already in its place, over the `ground`.
    pub fn add(&mut self, m: &hearth_render::MeshData, at: Mat4, ground: &dyn Fn(f32, f32) -> f32) {
        for t in m.indices.chunks_exact(3) {
            let p = [0, 1, 2].map(|i| at.transform_point3(Vec3::from(m.vertices[t[i] as usize].pos)));
            let long = p[0].distance(p[1]).max(p[1].distance(p[2])).max(p[2].distance(p[0]));
            let n = (long / (CELL * 0.5)).ceil().clamp(1.0, 400.0) as usize;
            for i in 0..=n {
                for j in 0..=n - i {
                    let (a, b) = (i as f32 / n as f32, j as f32 / n as f32);
                    let q = p[0] + (p[1] - p[0]) * a + (p[2] - p[0]) * b;
                    let c = ((q.x / CELL).floor() as i32, (q.y / CELL).floor() as i32);
                    if !self.cells.contains(&c) && (0.40..1.75).contains(&(q.z - ground(q.x, q.y))) {
                        self.cells.insert(c);
                    }
                }
            }
        }
    }

    /// How far to move somebody `r` round so they stand clear.
    pub fn out(&self, at: Vec2, r: f32) -> Vec2 {
        if self.cells.is_empty() {
            return Vec2::ZERO;
        }
        let n = (r / CELL).ceil() as i32 + 1;
        let (cx, cy) = ((at.x / CELL).floor() as i32, (at.y / CELL).floor() as i32);
        let mut off = Vec2::ZERO;
        let mut deepest = 0.0f32;
        for i in -n..=n {
            for j in -n..=n {
                if self.cells.contains(&(cx + i, cy + j)) {
                    let c = Vec2::new((cx + i) as f32 + 0.5, (cy + j) as f32 + 0.5) * CELL;
                    let d = (r + CELL * 0.5 - at.distance(c)).max(0.0);
                    off += (at - c).normalize_or(Vec2::X) * d;
                    deepest = deepest.max(d);
                }
            }
        }
        off.normalize_or_zero() * deepest
    }
}

#[cfg(test)]
#[test]
fn nobody_walks_through_a_wall() {
    // a wall 4 m long and 2 m high along x, walked at from the south, square on and slantwise
    let mut m = hearth_render::MeshData::default();
    for (x, z) in [(-2.0, 0.0), (2.0, 0.0), (2.0, 2.0), (-2.0, 2.0)] {
        m.vertices.push(hearth_render::Vertex { pos: [x, 0.0, z], normal: [0.0, -1.0, 0.0], uv: [0.0; 2] });
    }
    m.indices = vec![0, 1, 2, 0, 2, 3];
    let mut w = Walls::default();
    w.add(&m, Mat4::IDENTITY, &|_, _| 0.0);
    for way in [Vec2::new(0.0, 1.0), Vec2::new(0.4, 0.9)] {
        let mut at = Vec2::new(0.1, -3.0);
        for _ in 0..60 {
            at += way * 6.0 / 60.0;
            at += w.out(at, 0.4);
        }
        assert!(at.y < -0.2 || at.x.abs() > 2.0, "through it at {at}");
    }
    // (well away from it nothing happens, and something lying low is stepped over)
    assert_eq!(w.out(Vec2::new(0.0, -2.0), 0.4), Vec2::ZERO);
    let mut low = Walls::default();
    low.add(&m, Mat4::from_scale(Vec3::new(1.0, 1.0, 0.15)), &|_, _| 0.0);
    assert_eq!(low.out(Vec2::ZERO, 0.4), Vec2::ZERO);
}

struct Kind {
    /// Near and far, a draw for each part.
    draws: [Vec<CrowdOf>; 2],
    folk: Option<Folk>,
    rider: Option<Rider>,
    clips: [BakedClip; 2],
    stride: f32,
    pace: f32,
    tall: f32,
    round: f32,
    /// Keeps off the ground, turning wide.
    name: String,
    stage: u32,
    size_ft: f32,
    /// Every clip's poses, for those drawn one by one (near, blending from move to move), and its fighting moves' clips.
    frames: BakedFrames,
    gallop: Option<(usize, f32)>,
    prowl: Option<usize>,
    blows: Vec<usize>,
    flinch: Option<usize>,
    fall: Option<usize>,
}

struct Beast {
    kind: usize,
    home: Vec2,
    range: f32,
    at: Vec3,
    yaw: f32,
    to: Option<Vec2>,
    wait: f32,
    speed: f32,
    step: f32,
    breath: f32,
    size: f32,
    floor: bool,
    turns: u64,
    health: f32,
    whole: f32,
    /// Fighting the player; how far into a blow of its own (seconds; below 0: catching its breath).
    angry: bool,
    blow: f32,
    /// Since it was last hit (seconds), being knocked back (metres a second), and since it fell.
    hurt: f32,
    push: Vec2,
    fallen: Option<f32>,
    /// The clip playing and how far into it (seconds), what it's blending from, and since when.
    clip: usize,
    into: f32,
    from: Vec<Mat4>,
    since: f32,
    flinched: f32,
    /// Which of its kind's whole ones it has (monster people, near).
    twin: Option<usize>,
    /// The half-people: which look its person has, and (near) the kind and number of the whole one it's drawn with.
    look: usize,
    mate: Option<(usize, usize)>,
    shoots: Option<Shoots>,
    aims: f32,
    /// A skin-changer's: the person they are by day and the beast they fight as (kinds).
    skins: Option<(usize, usize)>,
}

/// Blending from one move to the next takes this long (seconds).
const BLEND: f32 = 0.16;

/// An arrow or a mage's bolt on its way; an arrow stays a while where it struck.
struct Shot {
    at: Vec3,
    go: Vec3,
    harm: f32,
    bolt: Option<[f32; 3]>,
    brings: Option<crate::arms::Ill>,
    age: f32,
    stuck: Option<f32>,
}

/// They shoot from between so near and so far (metres).
const SHOOTS: (f32, f32) = (3.4, 15.0);

/// What a mage's bolt looks like.
fn bolt_color(name: &str, k: usize) -> [f32; 3] {
    let has = |l: &[&str]| l.iter().any(|w| name.contains(w));
    if has(&["fire", "flame", "ember", "ash", "lava", "magma", "cinder", "furnace"]) { [6.0, 2.2, 0.5] }
    else if has(&["ice", "frost", "rime", "snow", "yeti", "winter"]) { [1.6, 4.2, 6.0] }
    else if has(&["lich", "grave", "bone", "ghoul", "plague", "demon", "witch", "dark", "shadow", "vampire", "curse"]) { [3.6, 1.0, 6.0] }
    else if has(&["tomb", "pharaoh", "scarab", "sphinx", "sun", "angel", "light", "holy", "seraph"]) { [6.0, 4.4, 1.4] }
    else { [[1.2, 5.6, 2.2], [1.4, 3.0, 6.0], [5.4, 1.6, 4.4]][k % 3] }
}

/// What a monster's blow does and where it came from.
pub struct Bite {
    pub harm: f32,
    pub from: Vec3,
    /// What it may leave behind.
    pub brings: Option<crate::arms::Ill>,
}

/// One the player struck: where, how hard, and whether it fell.
pub struct Struck {
    pub at: Vec3,
    pub harm: f32,
    pub fell: bool,
    /// What stage of its kind it was, and whether it was struck with what it takes worst.
    pub stage: u32,
    pub worst: bool,
    /// What it's called.
    pub name: String,
}

/// How long its blow takes to come (its warning), when it lands, and when it's over (seconds).
const WIND: f32 = 0.50;
const LAND: f32 = 0.62;
const OVER: f32 = 1.05;
/// It lies this long, sinks away, and another is there after a while (seconds).
const LIES: f32 = 5.0;
const BACK: f32 = 90.0;

#[derive(Default)]
pub struct Horde {
    all: Vec<Beast>,
    kinds: Vec<Kind>,
    places: Vec<[Vec<Mat4>; 2]>,
    pub walls: Walls,
    /// Whether they fight (only when somebody plays), and the blows that reached the player since last asked.
    pub fights: bool,
    pub bites: Vec<Bite>,
    shots: Vec<Shot>,
    /// The dark whirl round somebody changing their skin: where, how tall, and since when.
    whirls: Vec<(Vec3, f32, f32)>,
    /// An arrow's shaft, head and feathers.
    arrow: Option<[hearth_render::MeshId; 2]>,
}

#[derive(serde::Deserialize)]
struct List {
    forms: Vec<Form>,
}

impl Beast {
    /// Drawn by itself with its moves blended (near, one with fighting moves), not in the crowd.
    fn whole_drawn(&self, kind: &Kind, off: f32) -> bool {
        kind.prowl.is_some() && off < FINE * 1.6 * (kind.tall.max(kind.round) * self.size / 1.8).max(0.6)
    }

    /// Picks the move for what it's doing and goes on in it.
    fn play(&mut self, kind: &Kind, dt: f32, turning: f32) {
        let Some(prowl) = kind.prowl else { return };
        let long = |c: usize| kind.frames.clips[c].frames.max(1) as f32 / hearth_render::crowd::BAKE_FPS;
        let (clip, rate) = if self.fallen.is_some() {
            (kind.fall.unwrap_or(0), 1.0)
        } else if kind.flinch.is_some() && self.flinched < 0.44 && self.blow <= WIND * 0.7 {
            (kind.flinch.unwrap(), if kind.size_ft < 9.0 { 1.0 } else { 0.8 })
        } else if self.blow > 0.0 && !kind.blows.is_empty() {
            (kind.blows[(self.turns as usize) % kind.blows.len()], 1.0)
        } else {
            let stride = kind.stride * self.size;
            match kind.gallop.filter(|g| g.1 > 0.1 && self.speed > (kind.pace * self.size * 1.35).max(1.5)) {
                // (its legs go as fast as the ground goes by)
                Some((g, pace)) => (g, self.speed / (pace * self.size)),
                None if self.speed > 0.10 || turning.abs() > 0.55 => (1, (self.speed.max(turning.abs() * kind.round * self.size * 0.45) / stride.max(0.05) * long(1)).clamp(0.35, 2.4)),
                None if self.angry => (prowl, 1.0),
                None => (0, 1.0),
            }
        };
        let once = Some(clip) == kind.fall || Some(clip) == kind.flinch || kind.blows.contains(&clip);
        let again = once && clip != kind.fall.unwrap_or(usize::MAX) && (Some(clip) == kind.flinch && self.flinched <= dt * 1.5);
        if clip != self.clip || again {
            self.from = self.pose(kind);
            // (from walk to gallop the legs carry on where they were)
            let through = self.into / long(self.clip).max(0.01);
            self.into = if clip == 1 && self.clip == kind.gallop.map_or(usize::MAX, |g| g.0) || Some(clip) == kind.gallop.map(|g| g.0) && self.clip == 1 { through * long(clip) } else { 0.0 };
            (self.clip, self.since) = (clip, 0.0);
        }
        self.since += dt;
        self.into += dt * rate;
        let end = long(clip);
        if once { self.into = self.into.min(end - 0.001) } else { self.into %= end }
    }

    fn pose(&self, kind: &Kind) -> Vec<Mat4> {
        let f = &kind.frames;
        let c = &f.clips[self.clip];
        let at = self.into * hearth_render::crowd::BAKE_FPS;
        let n = c.frames.max(1) as usize;
        let wrap = !(Some(self.clip) == kind.fall || Some(self.clip) == kind.flinch || kind.blows.contains(&self.clip));
        let (a, k) = ((at as usize).min(n - 1), at.fract());
        let b = if a + 1 < n { a + 1 } else if wrap { 0 } else { a };
        let row = |i: usize| &f.matrices[(c.first as usize + i) * f.bones..(c.first as usize + i + 1) * f.bones];
        let mut now: Vec<Mat4> = row(a).iter().zip(row(b)).map(|(x, y)| *x * (1.0 - k) + *y * k).collect();
        if self.since < BLEND && self.from.len() == now.len() {
            let k = self.since / BLEND;
            let k = k * k * (3.0 - 2.0 * k);
            now.iter_mut().zip(&self.from).for_each(|(m, w)| *m = *w * (1.0 - k) + *m * k);
        }
        now
    }
}

impl Horde {
    /// Those near enough to be drawn one by one, their moves blending into each other.
    pub fn draw(&self, eye: Vec3, target: Vec3, out: &mut Vec<SkinnedObject>) {
        let ahead = (target - eye).truncate().normalize_or_zero();
        for b in &self.all {
            let kind = &self.kinds[b.kind];
            let d = (b.at - eye).truncate();
            let off = d.length();
            if let (Some(f), Some(t)) = (&kind.folk, b.twin) {
                if off > 6.0 && d.dot(ahead) < off * 0.35 {
                    continue;
                }
                let sink = b.fallen.map_or(0.0, |t| (t - LIES).max(0.0) * 0.5);
                let h = &f.twins[t].1;
                let own: Vec<_> = h.part_names().map(|(m, _)| m).collect();
                let size = b.size * f.scale;
                out.extend(h.parts_worn(b.at - Vec3::Z * sink, b.yaw, off, [size, size], &f.colors, &|k, _| own.get(k).copied()));
                continue;
            }
            // the person on it
            if let (Some(r), Some((l, t))) = (&kind.rider, b.mate) {
                if off < 8.0 || d.dot(ahead) > off * 0.35 {
                    let f = self.kinds[l].folk.as_ref().unwrap();
                    let h = &f.twins[t].1;
                    let sink = b.fallen.map_or(0.0, |t| (t - LIES).max(0.0) * kind.tall * b.size * 0.35);
                    let animal = Mat4::from_translation(b.at - Vec3::Z * sink) * Mat4::from_rotation_z(b.yaw + FRAC_PI_2) * Mat4::from_scale(Vec3::splat(b.size));
                    let bone = b.pose(kind).get(r.seat.bone).copied().unwrap_or(Mat4::IDENTITY);
                    // (a fighter's crouch is for legs: on the animal they sit straighter)
                    let back = if b.fallen.is_some() { Quat::IDENTITY } else { Quat::IDENTITY.slerp(h.unbow(), 0.5) };
                    let place = r.place(animal, bone, r.seat.person * 1.67 / f.stands, h.hips(), back);
                    let own: Vec<_> = h.part_names().map(|(m, _)| m).collect();
                    out.extend(h.parts_worn(Vec3::ZERO, -FRAC_PI_2, off, [1.0, 1.0], &f.colors, &|k, _| own.get(k).copied()).into_iter().map(|mut o| {
                        o.object.transform = place * o.object.transform;
                        o
                    }));
                }
            }
            // (never seen from inside)
            if off < kind.round * b.size * 0.62 && eye.z < b.at.z + kind.tall * b.size {
                continue;
            }
            if !b.whole_drawn(kind, off) || off > 6.0 + kind.round * b.size * 2.0 && d.dot(ahead) < off * 0.35 {
                continue;
            }
            let sink = match b.fallen {
                Some(t) if t > LIES + 2.0 => continue,
                Some(t) => (t - LIES).max(0.0) * kind.tall * b.size * 0.35,
                None => 0.0,
            };
            let place = Mat4::from_translation(b.at - Vec3::Z * sink) * Mat4::from_rotation_z(b.yaw + FRAC_PI_2) * Mat4::from_scale(Vec3::splat(b.size));
            out.push(SkinnedObject { object: Object { mesh: kind.draws[0][0].mesh, transform: place, material: kind.draws[0][0].material }, bones: b.pose(kind) });
        }
    }

    /// `art`: the folder of those made from their pictures (`<id>.glb`, `<id>-far.glb`); the rest are made here.
    pub fn gather(r: &mut Renderer, forms: &[Form], art: Option<&std::path::Path>, maker: Option<&Maker>, want: Vec<Place>) -> Result<Horde, String> {
        let mut names: Vec<(String, Option<u32>)> = want.iter().map(Place::key).collect();
        names.sort_unstable();
        names.dedup();
        let by: HashMap<&str, &Form> = forms.iter().map(|f| (f.name.as_str(), f)).collect();
        for n in names.iter().filter(|n| !by.contains_key(n.0.as_str())) {
            eprintln!("no monster called {}", n.0);
        }
        names.retain(|n| by.contains_key(n.0.as_str()));
        // the monster people: a few looks of each, dressed and armed
        let mut h = Horde::default();
        let mut people: HashMap<String, Vec<usize>> = HashMap::new();
        let mut days: HashMap<String, Vec<usize>> = HashMap::new();
        if let Some(maker) = maker {
            let mut jobs: Vec<(&str, usize, bool)> = Vec::new();
            let halved = |n: &(String, Option<u32>)| n.1.is_none() && kin::half(by[n.0.as_str()], 0).is_some() && art.is_some_and(|d| d.join(format!("{}-half.glb", by[n.0.as_str()].id)).exists());
            for n in names.iter().filter(|n| halved(n) || n.1.is_none() && maker.shaped.contains_key(&by[n.0.as_str()].id) || n.1.is_none() && kin::kin(by[n.0.as_str()]).is_some_and(|k| maker.parts.join(format!("{}.glb", k.parts)).exists())) {
                let many = want.iter().filter(|p| p.form == n.0).count();
                jobs.extend((0..many.min(LOOKS)).map(|i| (n.0.as_str(), i, false)));
                if changes_skin(by[n.0.as_str()]) {
                    jobs.extend((0..many.min(LOOKS)).map(|i| (n.0.as_str(), i, true)));
                }
            }
            let next = std::sync::atomic::AtomicUsize::new(0);
            let made: Vec<std::sync::Mutex<Option<Result<MadeFolk, String>>>> = jobs.iter().map(|_| Default::default()).collect();
            std::thread::scope(|s| {
                for _ in 0..std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4) {
                    s.spawn(|| {
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some((n, k, day)) = jobs.get(i) else { break };
                            *made[i].lock().unwrap() = Some(if *day { maker.by_day(by[n], *k) } else { maker.make(by[n], *k) });
                        }
                    });
                }
            });
            let mut shared = Default::default();
            for ((n, _, day), m) in jobs.iter().zip(made) {
                // (one that can't be made is made the old way instead)
                match m.into_inner().unwrap().unwrap_or_else(|| Err("it wasn't made".into())).and_then(|m| {
                    let f = if *day { Form { name: "Stranger".into(), size_ft: 5.7, ..by[n].clone() } } else { by[n].clone() };
                    h.dressed(r, &f, m, &maker.motion, &mut shared)
                }) {
                    Ok(k) if *day => days.entry(n.to_string()).or_default().push(k),
                    Ok(k) => people.entry(n.to_string()).or_default().push(k),
                    Err(e) => eprintln!("{n}: {e}"),
                }
            }
            // (the half-people's own animal halves are still to come)
            names.retain(|n| n.1.is_some() || !people.contains_key(&n.0) || halved(n));
        }
        let before = h.kinds.len();
        // each form made twice, near and far, as many at once as there are threads
        let next = std::sync::atomic::AtomicUsize::new(0);
        let made: Vec<std::sync::Mutex<Option<(bestiary::Monster, bestiary::Monster)>>> = names.iter().map(|_| Default::default()).collect();
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(n) = names.get(i) else { break };
                        let f = by[n.0.as_str()];
                        let half = if people.contains_key(&n.0) && kin::half(f, 0).is_some() { "-half" } else { "" };
                        let drawn = art.filter(|d| n.1.is_none() && d.join(format!("{}{half}.glb", f.id)).exists()).and_then(|d| bestiary::art::load(&d.join(format!("{}{half}.glb", f.id)), &d.join(format!("{}{half}-far.glb", f.id)), f.size_ft).map_err(|e| eprintln!("{}: {e}", f.name)).ok());
                        *made[i].lock().unwrap() = Some(match n.1 {
                            _ if drawn.is_some() => drawn.unwrap(),
                            Some(w) => (bestiary::wings(by[n.0.as_str()], w, 60), bestiary::wings(by[n.0.as_str()], w, 24)),
                            None => (bestiary::make(by[n.0.as_str()], 84), bestiary::make(by[n.0.as_str()], 26)),
                        });
                    }
                });
            }
        });
        for (n, m) in names.iter().zip(made) {
            let (near, far) = m.into_inner().unwrap().ok_or("a monster wasn't made")?;
            let moves = CrowdDraw::Baked(r.add_baked_animation(&near.moves)?);
            let mut draw = |m: &bestiary::Monster, far: bool| -> Result<CrowdOf, String> {
                let skin = r.add_texture(&m.skin, m.side, m.side)?;
                let glow = if m.glow.is_empty() { None } else { Some(r.add_texture(&m.glow, m.side, m.side)?) };
                let material = Material { color: [1.0; 4], texture: Some(skin), emissive: if glow.is_some() { [0.9; 3] } else { [0.0; 3] }, emissive_map: glow, kind: MaterialKind::Toon, roughness: 0.85, double_sided: true, shade: Some([0.62, 0.58, 0.74]), ..Default::default() };
                Ok(CrowdOf { mesh: r.add_mesh(&m.mesh)?, material, first: 0, count: 0, moves, far })
            };
            let draws = [vec![draw(&near, false)?], vec![draw(&far, true)?]];
            let f = by[n.0.as_str()];
            let rider = people.get(&n.0).filter(|_| n.1.is_none() && kin::half(f, 0).is_some()).and_then(|l| {
                let seat = bestiary::art::seat(&art?.join(format!("{}-half.glb", f.id)), f.size_ft)?;
                Some(Rider { looks: l.iter().filter_map(|k| Some((*k, h.kinds[*k].folk.as_ref()?.hero.hips()))).collect(), seat })
            });
            h.kinds.push(Kind { folk: None, rider, draws, clips: [near.moves.clips[0].clone(), near.moves.clips[1].clone()], stride: near.stride, pace: near.pace.clamp(0.25, 4.5), tall: near.tall, round: near.round, name: n.0.clone(), stage: by[n.0.as_str()].stage, size_ft: by[n.0.as_str()].size_ft, frames: near.moves.clone(), gallop: near.act("gallop"), prowl: near.act("prowl").map(|a| a.0), blows: ["bite", "claw"].iter().filter_map(|n| near.act(n)).map(|a| a.0).collect(), flinch: near.act("flinch").map(|a| a.0), fall: near.act("fall").map(|a| a.0) });
            h.places.push(Default::default());
        }
        for (k, p) in want.into_iter().enumerate() {
            let looks = people.get(&p.form).filter(|_| p.wings.is_none() && kin::half(by[p.form.as_str()], 0).is_none());
            let Some(kind) = looks.map(|l| l[k % l.len()]).or_else(|| names.iter().position(|n| *n == p.key()).map(|i| before + i)) else { continue };
            h.all.push(Beast { kind, twin: None, look: k, mate: None, shoots: None, aims: 0.0, skins: days.get(&p.form).filter(|l| looks.is_some() && !l.is_empty()).map(|l| (l[k % l.len()], kind)), home: p.at.truncate(), range: p.range, at: p.at, yaw: p.yaw, to: None, wait: rnd(k, 41) * 9.0, speed: 0.0, step: rnd(k, 42), breath: rnd(k, 43), // (the smallest a little bigger than life: a spider you'd run from)
                size: p.grown.unwrap_or_else(|| (0.88 + 0.26 * rnd(k, 44)) * (0.80 / h.kinds[kind].tall.max(h.kinds[kind].round * 1.3)).clamp(1.0, 2.3)), floor: p.floor, turns: 0, health: 1.0, whole: 1.0, angry: false, blow: 0.0, hurt: 9.0, push: Vec2::ZERO, fallen: None, clip: 0, into: 0.0, from: Vec::new(), since: 9.0, flinched: 9.0 });
        }
        h.arrow = Some([r.add_mesh(&hearth_render::shapes::cube())?, r.add_mesh(&hearth_render::shapes::cone(6))?]);
        for b in &mut h.all {
            let k = &h.kinds[b.kind];
            b.shoots = match (&k.folk, &k.rider) {
                (Some(f), _) => f.hero.shoots,
                (_, Some(r)) if !r.looks.is_empty() => h.kinds[r.looks[b.look % r.looks.len()].0].folk.as_ref().and_then(|f| f.hero.shoots),
                _ => None,
            };
            b.whole = (16.0 + k.stage as f32 * 13.0 + k.size_ft * 2.0) * b.size.max(0.8);
            b.health = b.whole;
            if let Some((day, _)) = b.skins {
                b.kind = day;
            }
        }
        Ok(h)
    }

    /// Puts one of the monster people on the graphics card: a new kind, all its own.
    fn dressed(&mut self, r: &mut Renderer, f: &Form, m: MadeFolk, motion: &std::path::Path, shared: &mut hearth_game::models::KeptPictures) -> Result<usize, String> {
        let mut hero = Hero::for_wardrobe(r, m.file, shared)?;
        // (the dead and the mummies shamble)
        hero.shambles = match f.track.as_str() { "Rot" => 1.0, "Wrap" => 0.75, "Hunger" if f.stage < 6 => 0.6, _ => 0.0 };
        hero.shoots = m.shoots;
        hero.bulky = m.bulky;
        let look = hero.for_crowds()?;
        hero.learn(&[motion.join("ual1.glb"), motion.join("ual2.glb")])?;
        let colors = vec![m.colors];
        let moves = look.moves.iter().map(|f| {
            let mut f = f.clone();
            f.colors = colors.iter().flatten().copied().collect();
            r.add_baked_animation(&f)
        }).collect::<Result<Vec<_>, _>>()?;
        let near = look.parts.iter().filter(|q| !q.small).map(|q| CrowdOf { mesh: q.simpler.first().copied().unwrap_or(q.mesh), material: q.material, first: 0, count: 0, moves: CrowdDraw::Baked(moves[q.moves]), far: false }).collect();
        let mut bend = m.far.moves(&look.skins, &look.moves)?;
        bend.colors = colors.iter().flatten().copied().collect();
        let bend = r.add_baked_animation(&bend)?;
        let p = &m.far.picture;
        let dye = Some(hearth_render::Dye { how: hearth_render::DyeHow::Figure, from: [1.0; 3], to: hearth_render::DyeTo::Person(0) });
        let material = Material { color: [1.0; 4], texture: Some(r.add_texture(&p.rgba, p.width, p.height)?), kind: MaterialKind::Toon, roughness: 0.9, double_sided: true, shade: Some([0.72, 0.66, 0.76]), dye, ..Material::default() };
        let far = vec![CrowdOf { mesh: r.add_mesh(&m.far.mesh)?, material, first: 0, count: 0, moves: CrowdDraw::Baked(bend), far: true }];
        let hero_shambles = hero.shambles;
        let tall = f.size_ft * 0.3048;
        let scale = tall / m.stands.max(0.3);
        let twins = (0..EACH).map(|_| hero.twin(0.0).map(|h| (None, h))).collect::<Result<_, _>>()?;
        self.kinds.push(Kind { draws: [near, far], folk: Some(Folk { hero, colors: m.colors, scale, stands: m.stands.max(0.3), twins }), rider: None, clips: [look.moves[0].clips[0].clone(), look.moves[0].clips[1].clone()], stride: look.length * scale, pace: look.walk * scale * (1.0 - 0.38 * hero_shambles), tall, round: 0.26 * tall, name: f.name.clone(), stage: f.stage, size_ft: f.size_ft, frames: BakedFrames::new(0), gallop: None, prowl: None, blows: Vec::new(), flinch: None, fall: None });
        self.places.push(Default::default());
        Ok(self.kinds.len() - 1)
    }

    /// The half-people's persons near the eye are whole: each given one of its look's, told what it's doing.
    fn mates(&mut self, dt: f32, eye: Vec3, was: &[(f32, bool)]) {
        for k in 0..self.all.len() {
            let b = &self.all[k];
            let Some(rider) = &self.kinds[b.kind].rider else { continue };
            if rider.looks.is_empty() {
                continue;
            }
            let look = rider.looks[b.look % rider.looks.len()].0;
            let off = b.at.distance(eye);
            if off > WHOLE * 1.6 || b.fallen.is_some_and(|t| t > LIES + 3.0) {
                if let Some((l, t)) = self.all[k].mate.take() {
                    self.kinds[l].folk.as_mut().unwrap().twins[t].0 = None;
                }
                continue;
            }
            let b = &mut self.all[k];
            let f = self.kinds[look].folk.as_mut().unwrap();
            if b.mate.is_none() && off < WHOLE * 1.6 - 3.0 && b.fallen.is_none() {
                if let Some(i) = f.twins.iter().position(|t| t.0.is_none()) {
                    if let Ok(mut h) = f.hero.twin(b.step) {
                        h.take_over(b.step, false);
                        f.twins[i] = (Some(k), h);
                        b.mate = Some((look, i));
                    }
                }
            }
            let Some(rider) = b.mate.map(|m| &mut f.twins[m.1].1) else { continue };
            rider.sits_up = true;
            (rider.aims, rider.drawn) = (b.aims, Self::drawing(b.blow));
            let Some(act) = rider.acting.as_mut() else { continue };
            let (blow, up) = was[k];
            act.ready = b.angry;
            let begin = (LAND - act.lands()).max(0.01);
            if b.fallen.is_some() {
                if up {
                    act.fall();
                }
            } else if b.flinched <= dt * 1.5 {
                act.hit(false);
            } else if blow < begin && b.blow >= begin && b.aims < 0.5 {
                act.strike();
            }
        }
    }

    /// The monster people near the eye are whole: each given a body of their kind's, told what they're doing, and moved.
    fn whole(&mut self, dt: f32, eye: Vec3, was: &[(f32, bool)]) {
        self.mates(dt, eye, was);
        let mut near: Vec<(f32, usize)> = self.all.iter().enumerate().filter(|(_, b)| self.kinds[b.kind].folk.is_some()).map(|(k, b)| (b.at.distance(eye) - if b.twin.is_some() { 3.0 } else { 0.0 }, k)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut taken = vec![0usize; self.kinds.len()];
        for (off, k) in near {
            let b = &mut self.all[k];
            let f = self.kinds[b.kind].folk.as_mut().unwrap();
            let gone = b.fallen.is_some_and(|t| t > LIES + 3.0);
            if off > WHOLE || taken[b.kind] >= EACH || gone {
                if let Some(t) = b.twin.take() {
                    f.twins[t].0 = None;
                }
                continue;
            }
            taken[b.kind] += 1;
        }
        for (k, b) in self.all.iter_mut().enumerate() {
            let kind = &mut self.kinds[b.kind];
            let Some(f) = kind.folk.as_mut() else { continue };
            let wants = b.at.distance(eye) < WHOLE - 3.0 && b.fallen.is_none();
            if b.twin.is_none() && wants {
                if let Some(i) = f.twins.iter().position(|t| t.0.is_none()) {
                    f.twins[i].0 = Some(k);
                    f.twins[i].1.sits_up = false;
                    if let Ok(mut h) = f.hero.twin(b.step) {
                        h.take_over(b.step, b.speed > 0.2);
                        f.twins[i].1 = h;
                        b.twin = Some(i);
                    } else {
                        f.twins[i].0 = None;
                    }
                }
            }
            if let Some(h) = b.twin.map(|t| &mut f.twins[t].1) {
                (h.aims, h.drawn) = (if b.fallen.is_some() { 0.0 } else { b.aims }, Self::drawing(b.blow));
            }
            let Some(act) = b.twin.and_then(|t| f.twins[t].1.acting.as_mut()) else { continue };
            let (blow, up) = was[k];
            act.ready = b.angry;
            // (the blow begun so that it lands when the harm does)
            let begin = (LAND - act.lands()).max(0.01);
            if b.fallen.is_some() {
                if up {
                    act.fall();
                }
                continue;
            }
            if b.flinched <= dt * 1.5 {
                act.hit(false);
            } else if blow < begin && b.blow >= begin && b.aims < 0.5 {
                act.strike();
            }
            // its own steps carry it, but not into whoever it's striking
            if act.striking() {
                let d = act.drive * f.scale * b.size;
                let ahead = Vec3::new(b.yaw.cos(), b.yaw.sin(), 0.0);
                b.at += ahead * d.z.max(0.0) * dt * 0.5;
            }
        }
        // (dead ones that rise again elsewhere give theirs up above; the rest move, a few to a thread)
        let speeds: Vec<(f32, f32)> = self.all.iter().map(|b| (if b.fallen.is_some() || b.mate.is_some() { 0.0 } else { b.speed }, b.size)).collect();
        let mut moving: Vec<(&mut Hero, f32)> = Vec::new();
        for f in self.kinds.iter_mut().filter_map(|k| k.folk.as_mut()) {
            let scale = f.scale;
            moving.extend(f.twins.iter_mut().filter_map(|(who, h)| who.map(|k| (h, speeds[k].0 / scale))));
        }
        if !moving.is_empty() {
            let each = moving.len().div_ceil(std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4)).max(1);
            std::thread::scope(|s| {
                for group in moving.chunks_mut(each) {
                    s.spawn(move || group.iter_mut().for_each(|(h, speed)| h.step(dt, *speed, 0.0)));
                }
            });
        }
    }

    pub fn count(&self) -> (usize, usize) {
        (self.all.len(), self.kinds.len())
    }

    /// Everyone moves on by `dt`: those who wander pick a spot, walk to it, and stand a while.
    pub fn step(&mut self, dt: f32, player: Option<Vec3>, eye: Vec3, ground: &dyn Fn(Vec3) -> f32) {
        self.whirls.retain_mut(|w| { w.2 += dt; w.2 < 0.9 });
        for k in 0..self.all.len() {
            let b = &mut self.all[k];
            let Some((day, beast)) = b.skins.filter(|_| b.fallen.is_none()) else { continue };
            let to = if b.angry { beast } else { day };
            if b.kind != to {
                if let (Some(t), Some(f)) = (b.twin.take(), self.kinds[b.kind].folk.as_mut()) {
                    f.twins[t].0 = None;
                }
                b.kind = to;
                b.blow = b.blow.min(-0.9);
                self.whirls.push((b.at, self.kinds[beast].tall * b.size, 0.0));
            }
        }
        let mut roused: Vec<Vec3> = Vec::new();
        let was: Vec<(f32, bool)> = self.all.iter().map(|b| (b.blow, b.fallen.is_none_or(|t| t <= 0.0))).collect();
        let crowding: Vec<(Vec2, f32)> = if self.fights { self.all.iter().map(|b| if b.angry && b.fallen.is_none() { (b.at.truncate(), self.kinds[b.kind].round * b.size) } else { (Vec2::splat(1e9), 0.0) }).collect() } else { Vec::new() };
        // two go for the player at a time (one of them already at it, first), the rest wait their turn round about
        let mut turn: Vec<(f32, usize)> = player.filter(|_| self.fights).map(|p| self.all.iter().enumerate().filter(|(_, b)| b.angry && b.fallen.is_none()).map(|(k, b)| (b.at.truncate().distance(p.truncate()) - self.kinds[b.kind].round * b.size - if b.blow > 0.0 { 6.0 } else { 0.0 }, k)).collect()).unwrap_or_default();
        turn.sort_by(|a, b| a.0.total_cmp(&b.0));
        turn.truncate(2);
        let mut shooting = self.all.iter().filter(|b| b.shoots.is_some() && b.aims > 0.5 && b.blow > 0.0 && b.fallen.is_none()).count().min(1);
        for (k, b) in self.all.iter_mut().enumerate() {
            let kind = &self.kinds[b.kind];
            let off = b.at.truncate().distance(eye.truncate());
            let mut want = 0.0;
            let yaw0 = b.yaw;
            b.hurt += dt;
            if let Some(t) = &mut b.fallen {
                *t += dt;
                if *t > BACK {
                    (b.fallen, b.health, b.angry, b.blow, b.at) = (None, b.whole, false, 0.0, b.home.extend(b.at.z));
                }
                b.at += (b.push * dt).extend(0.0);
                b.push *= (-dt * 5.0).exp();
                b.play(kind, dt, 0.0);
                continue;
            }
            b.at += (b.push * dt).extend(0.0);
            b.push *= (-dt * 6.0).exp();
            let near = player.filter(|p| self.fights && p.truncate().distance(b.at.truncate()) < 70.0);
            if let Some(p) = near {
                let way = (p - b.at).truncate();
                let d = way.length();
                let ahead = Vec2::new(b.yaw.cos(), b.yaw.sin()).dot(way) > d * 0.2;
                // (the small and young leave people alone until they're hit)
                // (monster people guard their own from the first; those high on a watchtower stay at their post)
                let post = b.floor && b.at.z - ground(b.at) > 1.6;
                if !b.angry && !post && (kind.stage > 2 || kind.folk.is_some()) && d < if b.skins.is_some_and(|s| s.0 == b.kind) { 5.0 } else if b.shoots.is_some() && ahead { 17.0 } else if ahead { 13.0 } else { 6.0 } + kind.round && (p.z - b.at.z).abs() < 6.0 {
                    b.angry = true;
                    b.blow = -0.6 - rnd(k, 47);
                    roused.push(b.at);
                }
            }
            if b.angry && (near.is_none() || b.at.truncate().distance(b.home) > b.range + 60.0) {
                // given up: home, and well again
                b.angry = false;
                b.health = b.whole;
                b.to = Some(b.home);
            }
            if b.angry && b.floor {
                b.floor = false;
            }
            let away = near.map_or(0.0, |p| p.truncate().distance(b.at.truncate()));
            let far = b.shoots.is_some() && b.angry && (away > SHOOTS.0 + kind.round * b.size || b.blow > 0.0 && b.aims > 0.5);
            b.aims += (if far && away < SHOOTS.1 + 3.0 { 1.0 } else { 0.0 } - b.aims) * (1.0 - (-dt * 7.0).exp());
            if let Some(p) = near.filter(|_| far) {
                let way = (p - b.at).truncate();
                if b.hurt > 0.25 && b.blow < LAND {
                    b.yaw = turn_to(b.yaw, way.y.atan2(way.x), 1.0 - (-dt * 7.0).exp());
                }
                let was = b.blow;
                if was < 0.0 {
                    b.blow = (was + dt).min(0.0);
                } else if was > 0.0 || away < SHOOTS.1 && b.aims > 0.8 && shooting < 2 {
                    shooting += 1;
                    b.blow += dt;
                    if was < LAND && b.blow >= LAND {
                        let tall = if kind.rider.is_some() { kind.size_ft * 0.3048 } else { kind.tall } * b.size;
                        let ahead = Vec3::new(b.yaw.cos(), b.yaw.sin(), 0.0);
                        let from = b.at + Vec3::Z * tall * 0.76 + ahead * (kind.round * b.size * 0.5 + 0.4);
                        let bolt = (b.shoots == Some(Shoots::Staff)).then(|| bolt_color(&kind.name, k));
                        let to = p + Vec3::Z * 1.05 + Vec3::new(rnd(k, 71 + b.turns) - 0.5, rnd(k, 72 + b.turns) - 0.5, 0.3 * (rnd(k, 73 + b.turns) - 0.5)) * 0.5;
                        self.shots.push(Shot { at: from, go: (to - from).normalize_or(ahead) * if bolt.is_some() { 13.0 } else { 26.0 }, harm: 3.0 + kind.stage as f32 * 1.1, bolt, brings: crate::arms::Ill::from(&kind.name), age: 0.0, stuck: None });
                    }
                    if b.blow > OVER {
                        b.blow = -(1.3 + 1.6 * rnd(k, 48 + b.turns));
                        b.turns += 1;
                    }
                }
                if away > SHOOTS.1 - 2.0 && b.blow <= 0.0 && b.hurt > 0.3 {
                    want = (kind.pace * 2.0).clamp(2.2, 5.0);
                }
                for (_, q) in crowding.iter().enumerate().filter(|(j, _)| *j != k) {
                    let apart = b.at.truncate() - q.0;
                    let least = (kind.round * b.size + q.1) * 1.05;
                    if apart.length_squared() > 1e-4 && apart.length() < least {
                        b.at += (apart.normalize() * (least - apart.length()) * (dt * 4.0).min(1.0)).extend(0.0);
                    }
                }
            } else if let Some(p) = near.filter(|_| b.angry) {
                let mut way = (p - b.at).truncate();
                let mine = turn.iter().any(|t| t.1 == k);
                let wide = kind.round * b.size;
                // (waiting: a place on a ring round the player, slowly going round it)
                let mut stroll = false;
                if !mine {
                    let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                    let out = (-way).normalize_or(Vec2::X);
                    // (never between the camera and the player: round to the nearer side of it)
                    let seen = (eye - p).truncate().normalize_or(-out);
                    let off = seen.angle_to(out);
                    let hides = off.abs() < 1.15;
                    let by = if hides { off.signum() * 1.1 } else if (off + side * 0.45).abs() < 1.15 { 0.0 } else { side * 0.45 };
                    if hides {
                        b.wait = b.wait.max(0.3);
                    }
                    let to = p.truncate() + Vec2::from_angle(by).rotate(out) * (3.4 + wide + (k % 3) as f32 * 0.8);
                    let go = to - b.at.truncate();
                    if way.length() > wide + 7.0 || b.wait > 0.0 {
                        way = if b.wait > 0.0 && way.length() < wide + 9.0 { go } else { way };
                        stroll = b.wait > 0.0 && way == go;
                    }
                    b.wait -= dt;
                    if b.wait < -1.6 - 1.5 * rnd(k, 51 + b.turns) {
                        b.wait = 1.0 + 1.2 * rnd(k, 52 + b.turns);
                        b.turns += 1;
                    }
                }
                let reach = 0.9 + kind.round * b.size * 0.8;
                if b.hurt > 0.25 {
                    b.yaw = turn_to(b.yaw, way.y.atan2(way.x), 1.0 - (-dt * if b.blow > WIND { 1.0 } else { 7.0f32 }).exp());
                }
                let was = b.blow;
                if was < 0.0 {
                    b.blow = (was + dt).min(0.0);
                } else if was > 0.0 || mine && way.length() < reach + 0.35 {
                    b.blow += dt;
                    if was < LAND && b.blow >= LAND && way.length() < reach + 1.0 && (p.z - b.at.z).abs() < 2.0 + kind.tall {
                        self.bites.push(Bite { harm: 4.0 + kind.stage as f32 * 1.2, from: b.at, brings: crate::arms::Ill::from(&kind.name) });
                    }
                    if b.blow > OVER {
                        b.blow = -(0.5 + 1.1 * rnd(k, 48 + b.turns));
                        b.turns += 1;
                    }
                }
                if stroll {
                    want = if way.length() > 0.5 { (kind.pace * 1.5).clamp(1.2, 4.2) } else { 0.0 };
                } else if way.length() > if mine { reach } else { wide + 6.5 } && b.blow <= 0.0 && b.hurt > 0.3 {
                    want = (kind.pace * 2.3).clamp(2.6, 6.2);
                }
                // (they come from all sides, not through each other)
                for (_, q) in crowding.iter().enumerate().filter(|(j, _)| *j != k) {
                    let apart = b.at.truncate() - q.0;
                    let least = (kind.round * b.size + q.1) * 0.95;
                    if apart.length_squared() > 1e-4 && apart.length() < least {
                        b.at += (apart.normalize() * (least - apart.length()) * (dt * 4.0).min(1.0)).extend(0.0);
                    }
                }
            } else if b.range > 0.0 || b.to.is_some() {
                match b.to {
                    None => {
                        b.wait -= dt;
                        if b.wait <= 0.0 {
                            b.turns += 1;
                            let (a, d) = (rnd(k, 100 + b.turns * 2) * TAU, rnd(k, 101 + b.turns * 2).sqrt() * b.range);
                            b.to = Some(b.home + Vec2::new(a.cos(), a.sin()) * d);
                            b.wait = 2.5 + rnd(k, 102 + b.turns * 2) * 11.0;
                        }
                    }
                    Some(to) => {
                        let way = to - b.at.truncate();
                        // (nobody walks through the player)
                        let blocked = player.is_some_and(|p| (p - b.at).truncate().length() < kind.round * 0.7 + 0.9 && (p - b.at).truncate().dot(way) > 0.0);
                        if way.length() < 0.4 + kind.round * 0.3 || blocked {
                            b.to = None;
                        } else {
                            want = kind.pace;
                            b.yaw = turn_to(b.yaw, way.y.atan2(way.x), 1.0 - (-dt * 2.2).exp());
                        }
                    }
                }
            }
            // (thrown at the player as the blow comes)
            if let Some(p) = near.filter(|_| b.angry && !far && !kind.blows.is_empty() && b.blow > WIND - 0.03 && b.blow < LAND) {
                let way = (p - b.at).truncate();
                let gap = way.length() - (0.36 + kind.round * b.size * 0.74);
                b.at += (way.normalize_or_zero() * (gap.max(0.0) * 9.0).min(4.5) * dt).extend(0.0);
            }
            b.speed += (want - b.speed) * (1.0 - (-dt * if b.blow > 0.0 || b.hurt < 0.3 { 14.0f32 } else { 4.5 }).exp());
            b.flinched += dt;
            let go = b.speed * dt * b.size;
            b.at += Vec3::new(b.yaw.cos(), b.yaw.sin(), 0.0) * go;
            b.step = (b.step + go / (kind.stride * b.size).max(0.05)).fract();
            b.breath = (b.breath + dt * hearth_render::crowd::BAKE_FPS / kind.clips[0].frames.max(1) as f32).fract();
            // (somebody on two legs is never stood inside of)
            if let Some(p) = player.filter(|p| kind.folk.is_some() && (p.z - b.at.z).abs() < 2.0) {
                let apart = (b.at - p).truncate();
                let least = kind.round * b.size + 0.34;
                if apart.length() < least {
                    b.at += (apart.normalize_or(Vec2::X) * (least - apart.length()) * (dt * 12.0).min(1.0)).extend(0.0);
                }
            }
            let turned = (b.yaw - yaw0 + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
            b.play(kind, dt, turned / dt.max(1e-4));
            if !b.floor && off < FAR * 1.5 {
                // round what stands in its way: put back outside it, and on along it the way it leans
                let r = (kind.round * b.size * 0.6).clamp(0.25, 0.9);
                let out = self.walls.out(b.at.truncate(), r);
                if out != Vec2::ZERO {
                    b.at += out.clamp_length_max(0.35).extend(0.0);
                    if b.speed > 0.3 {
                        let on = Vec2::new(b.yaw.cos(), b.yaw.sin());
                        let n = out.normalize();
                        let side = n.perp() * if n.perp().dot(on).abs() > 0.15 { n.perp().dot(on).signum() } else if k % 2 == 0 { 1.0 } else { -1.0 };
                        b.at += (side * b.speed * b.size * dt * (1.0 - n.perp().dot(on).abs()).max(0.0)).extend(0.0);
                        // (somewhere it can't get to while wandering: somewhere else then)
                        if !b.angry && on.dot(n) < -0.8 {
                            b.to = None;
                        }
                    }
                }
            }
            if !b.floor && (off < FAR * 1.5 || b.at.z == 0.0) {
                let z = ground(b.at);
                // (down off a step, not through it at once)
                b.at.z = if b.at.z > z + 0.06 && b.at.z != 0.0 { z + (b.at.z - z) * (-dt * 12.0).exp() } else { z };
            }
        }
        // one that notices calls the rest of its pack
        for at in roused {
            for b in self.all.iter_mut().filter(|b| b.fallen.is_none() && !b.angry && b.at.distance(at) < 12.0 && (self.kinds[b.kind].stage > 2 || self.kinds[b.kind].folk.is_some()) && !(b.floor && b.at.z - ground(b.at) > 1.6)) {
                b.angry = true;
                b.blow = -1.0;
            }
        }
        self.fly(dt, player, ground);
        self.whole(dt, eye, &was);
    }

    /// The arrows and bolts on their way, past the player or into them, into the ground, a wall or a post.
    fn fly(&mut self, dt: f32, player: Option<Vec3>, ground: &dyn Fn(Vec3) -> f32) {
        let walls = &self.walls;
        let bites = &mut self.bites;
        self.shots.retain_mut(|s| {
            s.age += dt;
            if let Some(t) = &mut s.stuck {
                *t += dt;
                return *t < if s.bolt.is_some() { 0.25 } else { 9.0 };
            }
            if s.bolt.is_none() {
                s.go.z -= 3.0 * dt;
            }
            let to = s.at + s.go * dt;
            if let Some(p) = player {
                // (the nearest it comes to somebody standing there)
                let on = ((p - s.at).truncate().dot(s.go.truncate()) / s.go.truncate().length_squared().max(0.01)).clamp(0.0, dt);
                let q = s.at + s.go * on;
                if q.truncate().distance(p.truncate()) < if s.bolt.is_some() { 0.42 } else { 0.32 } && q.z > p.z && q.z < p.z + 1.75 {
                    bites.push(Bite { harm: s.harm, from: q - s.go.normalize_or_zero(), brings: s.brings });
                    s.at = q;
                    s.stuck = Some(if s.bolt.is_some() { 0.0 } else { 99.0 });
                    return s.bolt.is_some();
                }
            }
            s.at = to;
            if s.at.z < ground(s.at) + 0.02 || walls.out(s.at.truncate(), 0.05) != Vec2::ZERO && s.at.z < ground(s.at) + 2.2 {
                s.stuck = Some(0.0);
            }
            s.age < 5.0
        });
    }

    /// The arrows to draw, and the bolts' light.
    pub fn shots(&self, still: &mut Vec<Object>, light: &mut Vec<hearth_render::Particle>) {
        for (at, tall, t) in &self.whirls {
            let k = t / 0.9;
            for i in 0..46 {
                let (a, u) = (i as f32 * 2.4 + t * 9.0, (i as f32 * 0.618).fract());
                let out = tall * (0.16 + 0.22 * (i as f32 * 0.37).fract()) * (1.0 + 0.8 * k);
                let p = *at + Vec3::new(a.cos() * out, a.sin() * out, tall * (u * 0.95 + 0.25 * k));
                light.push(hearth_render::Particle { position: p, size: tall * 0.17 * (1.0 + k), color: [0.07, 0.05, 0.10, 0.85 * (1.0 - k).powf(0.7)], rotation: a });
            }
        }
        let Some([cube, cone]) = self.arrow else { return };
        let mat = |c: [f32; 3]| Material { color: [c[0], c[1], c[2], 1.0], kind: MaterialKind::Toon, roughness: 0.9, shade: Some([0.62, 0.58, 0.74]), ..Default::default() };
        for s in &self.shots {
            let way = s.go.normalize_or(Vec3::X);
            if let Some(c) = s.bolt {
                let puff = s.stuck.map_or(0.0, |t| t / 0.25);
                for i in 0..12 {
                    let t = i as f32 / 12.0;
                    let a = s.age * 21.0 + i as f32 * 2.4;
                    let side = way.any_orthonormal_vector();
                    let off = (side * a.cos() + way.cross(side) * a.sin()) * (0.05 + 0.07 * t + puff * 0.6);
                    let k = (1.0 - t).powf(1.4) * (1.0 - puff);
                    light.push(hearth_render::Particle { position: s.at - way * t * 0.95 * (1.0 - puff) + off, size: 0.26 * (1.0 - t * 0.75) * (1.0 + puff), color: [c[0] * k, c[1] * k, c[2] * k, k.min(1.0)], rotation: a });
                }
                continue;
            }
            let turn = Quat::from_rotation_arc(Vec3::Z, way);
            // (its head is at `at`; stuck, it's in by a hand)
            let at = Mat4::from_rotation_translation(turn, s.at + way * if s.stuck.is_some() { 0.08 } else { 0.0 });
            let mut part = |mesh, x: Vec3, z: f32, c: [f32; 3], a: f32| still.push(Object { mesh, transform: at * Mat4::from_rotation_z(a) * Mat4::from_translation(Vec3::Z * z) * Mat4::from_scale(x), material: mat(c) });
            part(cube, Vec3::new(0.014, 0.014, 0.74), -0.42, [0.42, 0.28, 0.16], 0.0);
            part(cone, Vec3::new(0.034, 0.034, 0.10), -0.03, [0.40, 0.42, 0.48], 0.0);
            part(cube, Vec3::new(0.085, 0.006, 0.15), -0.70, [0.92, 0.90, 0.86], 0.0);
            part(cube, Vec3::new(0.085, 0.006, 0.15), -0.70, [0.72, 0.16, 0.14], FRAC_PI_2);
        }
    }

    /// How far drawn a bow is, `blow` seconds into its shot, and let go.
    fn drawing(blow: f32) -> f32 {
        if blow <= 0.0 { 0.0 } else if blow < LAND { (blow / (LAND * 0.8)).min(1.0) } else { (1.0 - (blow - LAND) / 0.10).max(0.0) }
    }

    /// Everything in front of `at` (looking `yaw`) within `reach` is struck, `half` radians either side.
    pub fn strike(&mut self, at: Vec3, yaw: f32, reach: f32, half: f32, harm: f32, edge: crate::arms::Edge) -> Vec<Struck> {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        let mut out = Vec::new();
        for (k, b) in self.all.iter_mut().enumerate().filter(|(_, b)| b.fallen.is_none()) {
            let kind = &self.kinds[b.kind];
            let way = (b.at - at).truncate();
            let body = kind.round * b.size * 0.6;
            if way.length() > reach + body || (b.at.z - at.z).abs() > 2.2 + kind.tall || way.length() > body + 0.4 && way.angle_to(ahead).abs() > half {
                continue;
            }
            let worst = crate::arms::Edge::worst(&kind.name) == edge;
            let harm = (harm * if worst { crate::arms::WORST } else { 1.0 } * (0.85 + 0.3 * rnd(k, 60 + (b.health * 10.0) as u64))).round();
            b.health -= harm;
            (b.hurt, b.angry) = (0.0, true);
            // (the big shrug off all but one blow in a while)
            if b.flinched > if kind.size_ft < 9.0 { 0.12 } else { 1.1 } && !(b.blow > WIND * 0.7 && b.blow < LAND) {
                b.flinched = 0.0;
            }
            // (the big hardly budge)
            b.push = way.normalize_or(ahead) * if kind.flinch.is_some() { 3.2 } else { 5.5 } / (0.7 + kind.round * b.size);
            if b.blow > 0.0 && b.blow < WIND && kind.size_ft < 7.0 {
                b.blow = -0.5;
            }
            let fell = b.health <= 0.0;
            if fell {
                b.fallen = Some(0.0);
                b.push *= 1.6;
            }
            out.push(Struck { at: b.at + Vec3::Z * kind.tall * b.size * 0.6, harm, fell, stage: kind.stage, worst, name: kind.name.clone() });
        }
        out
    }

    /// The nearest one in front to turn to when striking.
    pub fn nearest(&self, at: Vec3, yaw: f32, within: f32) -> Option<Vec3> {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        self.all.iter().filter(|b| b.fallen.is_none()).map(|b| (b, (b.at - at).truncate())).filter(|(b, d)| d.length() < within + self.kinds[b.kind].round * b.size * 0.6 && d.normalize_or_zero().dot(ahead) > -0.2)
            .min_by(|a, b| a.1.length().total_cmp(&b.1.length())).map(|(b, _)| b.at)
    }

    /// How far to move somebody at `at` so they stand outside every monster's body (longer than it's wide).
    pub fn push_out(&self, at: Vec3) -> Vec3 {
        let mut out = Vec2::ZERO;
        for b in self.all.iter().filter(|b| b.fallen.is_none() && (b.at.z - at.z).abs() < 2.5) {
            let r = self.kinds[b.kind].round * b.size;
            let d = (at - b.at).truncate();
            if d.length() > r + 0.5 {
                continue;
            }
            let (f, s) = (Vec2::new(b.yaw.cos(), b.yaw.sin()), Vec2::new(-b.yaw.sin(), b.yaw.cos()));
            // (one on two legs is as wide as it's long)
            let (long, wide) = if self.kinds[b.kind].folk.is_some() { (r + 0.30, r + 0.30) } else { (r * 0.72 + 0.28, r * 0.30 + 0.32) };
            let q = Vec2::new(d.dot(f) / long, d.dot(s) / wide);
            let l = q.length();
            if l < 1.0 {
                let q = if l < 0.05 { Vec2::X } else { q / l } * (1.0 - l);
                out += f * q.x * long + s * q.y * wide;
            }
        }
        out.extend(0.0)
    }

    /// How much of the view from `eye` to somebody at `at` monsters take up (0: clear).
    pub fn blocks(&self, eye: Vec3, at: Vec3) -> f32 {
        let to = at + Vec3::Z * 1.0;
        let way = to - eye;
        let long = way.length().max(0.1);
        self.all.iter().filter(|b| b.fallen.is_none_or(|t| t < LIES)).map(|b| {
            let k = &self.kinds[b.kind];
            let r = (k.round * 0.75).min(k.tall) * b.size;
            let mid = b.at + Vec3::Z * k.tall * b.size * if b.fallen.is_some() { 0.15 } else { 0.55 };
            let t = ((mid - eye).dot(way) / (long * long)).clamp(0.0, 1.0);
            // (one beside or behind her isn't in the way)
            if t > 0.86 { return 0.0 }
            let off = (eye + way * t).distance(mid);
            ((r + 0.35 - off) / r.max(0.2)).clamp(0.0, 1.0) * (1.3 - t)
        }).sum()
    }

    /// Whether one is right in front of `at`, close enough to touch.
    pub fn touching(&self, at: Vec3, yaw: f32) -> bool {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        self.all.iter().filter(|b| b.fallen.is_none()).any(|b| {
            let d = (b.at - at).truncate();
            d.dot(ahead) > 0.0 && d.length() < 0.62 + self.kinds[b.kind].round * b.size * 0.72
        })
    }

    /// Whether a blow is about to land on somebody at `at` (a moment to dodge).
    pub fn landing(&self, at: Vec3) -> bool {
        self.all.iter().any(|b| b.fallen.is_none() && b.aims < 0.5 && b.blow > LAND - 0.17 && b.blow < LAND && b.at.distance(at) < 2.2 + self.kinds[b.kind].round * b.size)
    }

    /// Those fighting her near `at`: which, what it's called, and where its mouth is.
    pub fn fighting(&self, at: Vec3, within: f32) -> Vec<(usize, &str, Vec3)> {
        self.all.iter().enumerate().filter(|(_, b)| b.angry && b.fallen.is_none() && b.at.distance(at) < within).map(|(k, b)| (k, self.kinds[b.kind].name.as_str(), self.mouth(k))).collect()
    }

    pub fn mouth(&self, k: usize) -> Vec3 {
        let b = &self.all[k];
        b.at + Vec3::Z * self.kinds[b.kind].tall * b.size * 0.9
    }

    /// Those in a fight: over whose head, how much is left (0 to 1), its name, and whether its blow is coming.
    pub fn bars(&self) -> impl Iterator<Item = (Vec3, f32, &str, bool)> {
        self.all.iter().filter(|b| b.fallen.is_none() && (b.angry || b.health < b.whole)).map(|b| {
            let k = &self.kinds[b.kind];
            (b.at + Vec3::Z * (k.tall * b.size + 0.35), (b.health / b.whole).clamp(0.0, 1.0), k.name.as_str(), b.blow > 0.0 && b.blow < LAND)
        })
    }

    /// Those near enough to mark on a map, and the greatest of those she's fighting (its name, how much is left, its level): only one
    /// that stands well over the rest.
    pub fn spots(&self, at: Vec3, within: f32) -> (Vec<Vec3>, Option<(&str, f32, u32)>) {
        let near = || self.all.iter().filter(move |b| b.fallen.is_none() && b.at.distance(at) < within);
        let great = near().filter(|b| b.angry && (self.kinds[b.kind].stage >= 8 || self.kinds[b.kind].size_ft >= 9.0)).max_by(|a, b| a.whole.total_cmp(&b.whole));
        (near().map(|b| b.at).collect(), great.map(|b| (self.kinds[b.kind].name.as_str(), (b.health / b.whole).clamp(0.0, 1.0), self.kinds[b.kind].stage.max(1) * 5 - 4)))
    }

    /// Adds everyone in view to the crowd.
    pub fn crowd(&mut self, eye: Vec3, target: Vec3, out: &mut Crowds) {
        let ahead = (target - eye).truncate().normalize_or_zero();
        self.places.iter_mut().flatten().for_each(Vec::clear);
        for b in &self.all {
            let kind = &self.kinds[b.kind];
            let big = (kind.tall.max(kind.round) * b.size / 1.8).max(0.45);
            let d = (b.at - eye).truncate();
            let off = d.length();
            if off > FAR * big || off > 8.0 + kind.round * 2.0 && d.dot(ahead) < off * 0.40 {
                continue;
            }
            if b.twin.is_some() || b.whole_drawn(kind, off) {
                continue;
            }
            let (clip, through) = if b.speed > 0.12 { (&kind.clips[1], b.step) } else { (&kind.clips[0], b.breath) };
            let mut place = Mat4::from_translation(b.at) * Mat4::from_rotation_z(b.yaw + FRAC_PI_2);
            // its own blow: drawn back low, then thrown forward (it faces -y here)
            if b.blow > 0.0 {
                let ease = |a: f32, c: f32| { let t = ((b.blow - a) / (c - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
                let (back, out, home) = (ease(0.0, WIND * 0.8), ease(WIND, LAND + 0.03), ease(LAND + 0.10, OVER));
                let far = -0.35 * back * (1.0 - out) + 0.85 * out * (1.0 - home);
                let tip = -0.16 * back * (1.0 - out) + 0.24 * out * (1.0 - home);
                place = place * Mat4::from_translation(Vec3::new(0.0, -far * (0.6 + kind.round * b.size * 0.4), 0.0)) * Mat4::from_rotation_x(tip);
            }
            if b.hurt < 0.28 {
                place = place * Mat4::from_rotation_x(-0.22 * (b.hurt / 0.28 * std::f32::consts::PI).sin() * (1.0 / (0.6 + kind.round * b.size * 0.4)).min(1.0));
            }
            if let Some(t) = b.fallen {
                if t > LIES + 2.0 {
                    continue;
                }
                let k = (t / 0.55).min(1.0);
                let over = k * k * 1.5;
                place = Mat4::from_translation(Vec3::Z * (kind.tall * b.size * 0.16 * over.sin() - (t - LIES).max(0.0) * kind.tall * b.size * 0.6)) * place * Mat4::from_rotation_y(over);
            }
            let mut place = place * Mat4::from_scale(Vec3::splat(b.size));
            // (the person on it, from farther off)
            if let Some(((l, hips), r)) = kind.rider.as_ref().filter(|r| !r.looks.is_empty() && b.mate.is_none()).map(|r| (r.looks[b.look % r.looks.len()], r)) {
                let c = usize::from(b.speed > 0.12);
                let own = &kind.frames.clips[c];
                let row = own.first as usize + (through * own.frames as f32) as usize % own.frames.max(1) as usize;
                let bone = kind.frames.matrices.get(row * kind.frames.bones + r.seat.bone).copied().unwrap_or(Mat4::IDENTITY);
                let k = &self.kinds[l];
                let f = k.folk.as_ref().unwrap();
                let at = r.place(place, bone, r.seat.person * 1.67 / f.stands, hips, Quat::IDENTITY) * f.hero.upright();
                self.places[l][usize::from(off > FINE * big)].push(hearth_render::crowd::of_person(crowd_place(at, &k.clips[0], 0.0, b.breath * k.clips[0].frames as f32 / hearth_render::crowd::BAKE_FPS), 0));
            }
            if let Some(f) = &kind.folk {
                place = place * Mat4::from_scale(Vec3::splat(f.scale)) * f.hero.upright();
            }
            self.places[b.kind][usize::from(off > FINE * big)].push({
                let m = crowd_place(place, clip, 0.0, through * clip.frames as f32 / hearth_render::crowd::BAKE_FPS);
                if kind.folk.is_some() { hearth_render::crowd::of_person(m, 0) } else { m }
            });
        }
        for (k, p) in self.kinds.iter().zip(&self.places) {
            for (draws, places) in k.draws.iter().zip(p).filter(|(_, p)| !p.is_empty()) {
                let first = out.places.len() as u32;
                out.places.extend_from_slice(places);
                out.draws.extend(draws.iter().map(|d| CrowdOf { first, count: places.len() as u32, ..*d }));
            }
        }
    }

    /// The monster `at` is facing (`yaw`) from close by.
    pub fn facing(&self, at: Vec3, yaw: f32) -> Option<&str> {
        let ahead = Vec2::new(yaw.cos(), yaw.sin());
        self.all.iter().filter(|b| b.fallen.is_none()).map(|b| (b, (b.at - at).truncate())).filter(|(b, d)| d.length() < 3.0 + self.kinds[b.kind].round && d.normalize_or_zero().dot(ahead) > 0.6).min_by(|a, b| a.1.length().total_cmp(&b.1.length())).map(|(b, _)| self.kinds[b.kind].name.as_str())
    }
}
