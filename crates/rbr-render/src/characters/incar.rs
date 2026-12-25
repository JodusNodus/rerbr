//! The in-car driver and co-driver (ours, 2026-12-03): our two figures (`assets/crew/`, Microsoft Rocketbox bodies,
//! MIT, with our race suits, helmets, HANS and pacenote book; `CREDITS.md`, built by `scripts/crew/build.sh`) in every
//! car, with or without an install. They do what the 1.02 crew did, from the car's own data and the simulation:
//!
//! - **Seat.** Each figure's rest pose is seated, its origin at the car `.sgc`'s `D_driver_use` / `D_codriver_use`
//!   (the 1.02 crew's seats), in the car model's axes. The driver slides (up to [`SLIDE`]) towards where the car's
//!   wheel puts his hands, as the 1.02 driver was moved onto the wheel. A node turned back about its x axis is a
//!   reclined seat (ours, for low cars): the figure leans back with it from the hips, his head level ([`recline`]),
//!   and the driver sits where the node says, without the slide.
//! - **Steering.** The car's `i_steeringwheel` turns by the steering times the lock ([`Crew::wheel_turn`]); the
//!   driver's hands hold the car's rim (its plane and radius measured from the wheel mesh, [`Rim`]) as the figure was
//!   posed on a nominal wheel ([`WHEEL_CENTRE`]), a little higher ([`GRIP_RAISE`]), carried round with the car's
//!   wheel and taking new holds past [`super::alive::GRIP_LIMIT`] ([`Hands`]), the arms by two-bone IK
//!   ([`crew::solve`]) with the elbows bending as at rest.
//! - **Moves.** Gear changes and the handbrake from the frames' control words through the 1.02 move ring
//!   ([`crew::Ring`]): the hand on the stick's side leaves the wheel along a Hermite curve to the car's `D_hand R_gear`,
//!   `_gear p`, `_handbrake`, `_handbrake p` nodes and back, turning palm down; cars without the nodes change gear at
//!   the wheel. A hand off the rim opens ([`Bones::open_hand`]).
//! - **Alive.** Ours ([`Alive`]): both sway with the car ([`lean`]), look about, blink; the co-driver reads his book,
//!   looks up at the road now and then, says the calls ([`Crew::hear`]) and turns the page.
//! - **Colours.** Ours: the suits and helmets in the car's team colours, one of [`LIVERIES`] by its name ([`paint`]).
//!
//! Inputs: the frame's control payload (`Sample::control`): word 4 the steering, word 2 the handbrake, word 5 bits 0
//! and 1 a gear change; while the start hold `CCar+0x1670` is positive the driver ignores them, as in the game.
//!
//! The game draws them in the chase views only ([`crate::views::CarView::crew`]). Ours: in the cockpit too, the driver
//! as his arms alone ([`Drawn::Arms`], the eye being in his head) and the co-driver whole, both in the cabin's light,
//! each as the player's camera choices say (`crate::camera_prefs`).

use super::alive::{blink, smooth, Alive, Hands};
use super::anim::Skeleton;
use super::crew::{self, Entry, Move, Ring, Settings};
use super::figures;
use super::load::{Assets, Model};
use crate::car::cabin;
use crate::coords::affine;
use crate::playback::Sample;
use crate::renderer::{Renderer, SkinVertex, NO_BONE};
use crate::stage::{Bounds, Draw, Lod, Mesh, Stage, Vertex};
use glam::{Mat4, Quat, Vec3};
use rbr_formats::data::Data;
use rbr_formats::sgc;
use std::collections::HashMap;

/// The figures, the driver then the co-driver.
static FIGURES: [(&str, &[u8]); 2] = [
    ("crew driver", include_bytes!("../../assets/crew/driver.glb")),
    ("crew codriver", include_bytes!("../../assets/crew/codriver.glb")),
];
/// The wheel the driver was posed on (`scripts/crew/crew.py` `WHEEL`, `WHEEL_LEAN`), in his frame: its centre, and
/// its plane leant back from upright by this, top away from him (the 1.02 cars' are 10 to 25 degrees).
pub const WHEEL_CENTRE: Vec3 = Vec3::new(0.0, 0.70, -0.40);
const WHEEL_LEAN_DEGREES: f32 = 20.0;
/// The nominal wheel's rim radius and the hands' grip above the horizontal (`crew.py` `RIM`, `GRIP`).
const RIM: f32 = 0.18;
const GRIP_DEGREES: f32 = 15.0;
/// How far up the rim from the pose's grip the hands hold every car's wheel, radians (ours: at the pose's grip the
/// cockpit eye saw the hands at the bottom of the view, below the dials).
const GRIP_RAISE: f32 = 0.14;
/// How far off the rim, towards him, a hand is that takes a new hold, m.
const HAND_OFF: f32 = 0.035;
/// How far each finger joint opens from its curl round the rim, radians, the driver's and the co-driver's.
const FINGERS_OPEN: [f32; 2] = [0.75, 0.3];
/// How far the hand on the gear or handbrake lever is open.
const KNOB_OPEN: f32 = 0.25;
/// The upper and the lower lids' way to a closed eye, about the eyeball, radians.
const LIDS: [f32; 2] = [-0.5, 0.12];
/// The jaw's turn at the widest a word opens it, radians.
const JAW: f32 = 0.11;
/// The co-driver's eyes down on his book from where his head points, radians, and his lids with them.
const READING: (f32, f32) = (0.3, 0.35);
/// The share of his forearm's swing his hand turns by as it carries the page.
const WRIST_FOLLOWS: f32 = 0.75;
/// The corner of the loose page the co-driver turns it by, from its binding, figure space (`crew.py` `book`), m.
const PAGE_CORNER: Vec3 = Vec3::new(-0.055, -0.067, 0.178);
/// How far the driver slides from his seat node towards the car's wheel at most, m.
pub const SLIDE: f32 = 0.12;
/// A seat node turned back by less than this is upright, radians (2 degrees; the 1.02 and RSF cars' are within 0.6).
const UPRIGHT: f32 = 0.035;
/// The share of a reclined seat's angle the legs rise by: the hips are nearer the floor and the feet stay on it.
const LEGS_RISE: f32 = 0.35;
/// Vertices skinned per parallel task.
const CHUNK: usize = 512;
/// Seconds per recorded substep.
const SUBSTEP: f32 = rbr_recording::STEP_SECONDS;
/// The crew in the cabin's light (`cabin.wgsl`): the share of the sky their faces see and where, in the car's model
/// space (up through the windscreen).
const CABIN_SKY: f32 = 0.12;
const CABIN_SEEN: Vec3 = Vec3::new(0.0, 0.5, -0.86);

/// A skin's bone matrices and the placement of its unskinned vertices ([`super::anim::skin_vertex`]).
type Palette = (Vec<Mat4>, Mat4);

/// How much of a crew member is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Drawn {
    #[default]
    Hidden,
    Whole,
    /// From the shoulders to the fingers.
    Arms,
}

/// One arm: the shoulder, elbow and wrist nodes, the bone lengths at rest.
#[derive(Debug, Clone, Copy)]
struct Arm {
    upper: usize,
    lower: usize,
    hand: usize,
    upper_length: f32,
    lower_length: f32,
}

/// The nodes the pose moves.
#[derive(Debug, Clone, Copy)]
struct Bones {
    /// `(node, from, to)`: the nodes that lean, both of the trunk and the head, each by the direction from `from` to
    /// `to` at rest.
    leaning: [(usize, usize, usize); 3],
    hips: usize,
    thighs: [usize; 2],
    neck: usize,
    head: usize,
    /// Left, right.
    arms: [Arm; 2],
    fingers: [Fingers; 2],
    face: Face,
    /// The co-driver's loose page: its node, and in that node's frame its hinge and the corner it is turned by.
    page: Option<(usize, Vec3, Vec3)>,
}

/// A hand's finger joints (not the thumb's), from the hand out.
#[derive(Debug, Clone, Copy, Default)]
struct Fingers {
    joints: [usize; 12],
    /// The axis they close about, the hand node's frame.
    axis: Vec3,
}

#[derive(Debug, Clone, Copy, Default)]
struct Face {
    eyes: [usize; 2],
    /// By eye the upper and the lower.
    lids: [[usize; 2]; 2],
    jaw: usize,
}

impl Bones {
    fn find(skeleton: &Skeleton, rest: &[Mat4]) -> Result<Bones, String> {
        let node = |name: &str| skeleton.find(name).ok_or_else(|| format!("no node {name}"));
        let at = |i: usize| rest[i].w_axis.truncate();
        let arm = |side: &str| -> Result<Arm, String> {
            let (upper, lower, hand) = (
                node(&format!("Bip01 {side} UpperArm"))?,
                node(&format!("Bip01 {side} Forearm"))?,
                node(&format!("Bip01 {side} Hand"))?,
            );
            Ok(Arm {
                upper,
                lower,
                hand,
                upper_length: at(upper).distance(at(lower)),
                lower_length: at(lower).distance(at(hand)),
            })
        };
        let arms = [arm("L")?, arm("R")?];
        let parents: Vec<Option<usize>> = skeleton.nodes.iter().map(|n| n.parent).collect();
        let fingers = |k: usize| -> Result<Fingers, String> {
            let mut joints = [0; 12];
            for (n, joint) in joints.iter_mut().enumerate() {
                let (finger, segment) = (n / 3 + 1, ["", "1", "2"][n % 3]);
                *joint = node(&format!("Bip01 {} Finger{finger}{segment}", ["L", "R"][k]))?;
            }
            let Arm { lower, hand, .. } = arms[k];
            let along = (at(hand) - at(lower)).normalize_or(Vec3::NEG_Z);
            let palm = palm_of(&parents, rest, hand).unwrap_or(Vec3::NEG_Y);
            Ok(Fingers {
                joints,
                axis: rest[hand].inverse().transform_vector3(along.cross(palm)).normalize_or(Vec3::X),
            })
        };
        let lids = |side: &str| -> Result<[usize; 2], String> {
            Ok([node(&format!("Bip01 {side}EyeBlinkTop"))?, node(&format!("Bip01 {side}EyeBlinkBottom"))?])
        };
        let page = skeleton.find("Page").map(|page| {
            let local = rest[page].inverse();
            (page, local.transform_vector3(Vec3::X), local.transform_vector3(PAGE_CORNER))
        });
        let (spine1, spine2, neck, head) =
            (node("Bip01 Spine1")?, node("Bip01 Spine2")?, node("Bip01 Neck")?, node("Bip01 Head")?);
        Ok(Bones {
            leaning: [(spine1, spine1, spine2), (spine2, spine2, neck), (head, neck, head)],
            hips: node("Bip01 Pelvis")?,
            thighs: [node("Bip01 L Thigh")?, node("Bip01 R Thigh")?],
            neck,
            head,
            fingers: [fingers(0)?, fingers(1)?],
            face: Face {
                eyes: [node("Bip01 LEye")?, node("Bip01 REye")?],
                lids: [lids("L")?, lids("R")?],
                jaw: node("Bip01 MJaw")?,
            },
            page,
            arms,
        })
    }

    /// Opens hand `k`'s fingers by `angle` a joint from their curl at rest.
    fn open_hand(&self, parents: &[Option<usize>], world: &mut [Mat4], k: usize, angle: f32) {
        if angle <= 0.0 {
            return;
        }
        let axis = world[self.arms[k].hand].transform_vector3(self.fingers[k].axis).normalize_or(Vec3::X);
        for joint in self.fingers[k].joints {
            turn_about(parents, world, joint, Quat::from_axis_angle(axis, -angle));
        }
    }
}

/// One of the two.
struct Person {
    model: usize,
    /// Figure space to car model space: the seat (and the driver's slide).
    placement: Mat4,
    /// How far his seat leans back, radians; 0 upright.
    reclined: f32,
    bones: Bones,
    parents: Vec<Option<usize>>,
    /// Every node at rest, figure space.
    rest: Vec<Mat4>,
    /// What is drawn of each model mesh: the arms and the rest.
    parts: Vec<Part>,
    /// Per model mesh, the first model mesh with the same skin (whose palette it shares).
    skin_of: Vec<usize>,
}

/// Some of a model mesh's faces, a stage mesh of their own with only the vertices they use.
struct Part {
    mesh: usize,
    arms: bool,
    /// The model mesh's vertices the faces use, in the part's order.
    vertices: Vec<u32>,
    /// Triangle list indices into `vertices`.
    indices: Vec<u32>,
    draws: Vec<Draw>,
    /// Its vertices as last posed ([`Crew::skin`]; what does not move is kept from the model's) and their box.
    posed: Vec<Vertex>,
    bounds: Option<Bounds>,
    /// The stage mesh ([`Crew::locate`]).
    slot: Option<usize>,
    /// Its vertices at rest as the GPU skins them ([`Renderer::set_skin`]), and their boxes by what places them
    /// ([`placer_boxes`]).
    rest: Vec<SkinVertex>,
    reach: Vec<(Placer, Bounds)>,
}

/// What places some of a skinned mesh's vertices: a matrix of its palette (the last the rigid one), or nothing (kept
/// where they are, without skin data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Placer {
    Matrix(usize),
    Kept,
}

/// `mesh`'s model `vertices` as the GPU skins them by a palette of `bones` matrices and the rigid one.
fn skin_vertices(mesh: &super::load::ModelMesh, vertices: &[u32], bones: usize) -> Vec<SkinVertex> {
    vertices
        .iter()
        .map(|&v| {
            let v = v as usize;
            let (Some(&p), Some(&n), Some(w)) = (mesh.positions.get(v), mesh.normals.get(v), mesh.weights.get(v))
            else {
                let t = &mesh.template.vertices[v];
                return SkinVertex {
                    position: t.position,
                    bones: u32::MAX,
                    normal: t.normal,
                    keep: 1,
                    weights: [0.0; 4],
                };
            };
            let (mut bytes, mut weights) = ([NO_BONE; 4], [0.0; 4]);
            for (k, (bone, weight)) in w.bones().enumerate() {
                if let Some(bone) = bone.filter(|&b| b < bones.min(usize::from(NO_BONE))) {
                    (bytes[k], weights[k]) = (bone as u8, weight);
                }
            }
            SkinVertex {
                position: p.to_array(),
                bones: u32::from_le_bytes(bytes),
                normal: n.to_array(),
                keep: 0,
                weights,
            }
        })
        .collect()
}

/// The boxes of the `rest` positions by what places them ([`Placer`]; the rigid matrix is `bones`): a skinned vertex
/// is its bones' placements of it weighted to one, inside the box of their placed boxes.
fn placer_boxes(rest: &[SkinVertex], bones: usize) -> Vec<(Placer, Bounds)> {
    let mut boxes: std::collections::BTreeMap<Placer, (Vec3, Vec3)> = Default::default();
    for v in rest {
        let p = Vec3::from(v.position);
        let mut add = |placer| {
            let b = boxes.entry(placer).or_insert((p, p));
            *b = (b.0.min(p), b.1.max(p));
        };
        if v.keep != 0 {
            add(Placer::Kept);
            continue;
        }
        let weighted = v.bones.to_le_bytes().into_iter().zip(v.weights).filter(|&(b, w)| b != NO_BONE && w != 0.0);
        let mut any = false;
        for (bone, _) in weighted {
            add(Placer::Matrix(usize::from(bone)));
            any = true;
        }
        if !any {
            add(Placer::Matrix(bones));
        }
    }
    let bounds = |(low, high): (Vec3, Vec3)| Bounds { center: (low + high) * 0.5, half_extent: (high - low) * 0.5 };
    boxes.into_iter().map(|(placer, b)| (placer, bounds(b))).collect()
}

/// The box of the vertices of [`placer_boxes`]' `boxes` skinned by `palette`.
fn skinned_bounds(boxes: &[(Placer, Bounds)], palette: &[Mat4]) -> Option<Bounds> {
    let placed = boxes.iter().filter_map(|&(placer, b)| {
        let matrix = match placer {
            Placer::Matrix(k) => *palette.get(k)?,
            Placer::Kept => Mat4::IDENTITY,
        };
        let (centre, half) = crate::renderer::placed_box(matrix, (b.center, b.half_extent));
        Some((centre - half, centre + half))
    });
    let (low, high) = placed.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    Some(Bounds { center: (low + high) * 0.5, half_extent: (high - low) * 0.5 })
}

impl Part {
    fn shown(&self, shown: Drawn) -> bool {
        match shown {
            Drawn::Hidden => false,
            Drawn::Whole => true,
            Drawn::Arms => self.arms,
        }
    }
}

/// The faces of `mesh` with a vertex that follows an arm node most (`arms`) when `kept`, else the others (whole
/// sleeves to the cut, not a sleeve's inner faces alone),
/// draw by draw, on the vertices they use: those vertices (model mesh indices), the faces on them and the draws;
/// `None` without any.
fn faces(mesh: &super::load::ModelMesh, arms: &[bool], kept: bool) -> Option<(Vec<u32>, Vec<u32>, Vec<Draw>)> {
    let on_arm = |i: &u32| {
        let heaviest = mesh
            .weights
            .get(*i as usize)
            .and_then(|w| w.bones().filter_map(|(bone, w)| Some((bone?, w))).max_by(|a, b| a.1.total_cmp(&b.1)));
        heaviest.and_then(|(bone, _)| *mesh.skin.nodes.get(bone)?).is_some_and(|node| arms[node])
    };
    let (mut indices, mut draws) = (Vec::new(), Vec::new());
    for draw in &mesh.template.draws {
        let start = indices.len();
        let triangles = mesh.template.indices[draw.indices.clone()].chunks_exact(3);
        indices.extend(triangles.filter(|t| t.iter().any(on_arm) == kept).flatten());
        if indices.len() > start {
            draws.push(Draw { indices: start..indices.len(), ..draw.clone() });
        }
    }
    if draws.is_empty() {
        return None;
    }
    let mut local = vec![u32::MAX; mesh.template.vertices.len()];
    let mut vertices = Vec::new();
    for index in &mut indices {
        let k = *index as usize;
        if local[k] == u32::MAX {
            local[k] = vertices.len() as u32;
            vertices.push(*index);
        }
        *index = local[k];
    }
    Some((vertices, indices, draws))
}

/// Where the hand goes in a move: the car's nodes in the driver's frame.
#[derive(Debug, Clone, Copy, Default)]
struct Spots {
    gear: Option<(Vec3, Vec3)>,
    handbrake: Option<(Vec3, Vec3)>,
}

/// The driver's rig: the wheel, the move spots and the hand that makes them.
struct Rig {
    settings: Settings,
    /// The hands on the car's rim at rest (left, right), figure space.
    grips: [Mat4; 2],
    /// The rim's circle, figure space: its centre, axis and radius.
    rim: (Vec3, Vec3, f32),
    /// The car's `i_steeringwheel` node in figure space: the wheel turns by `wheel_axis * rotation_z(a) *
    /// wheel_axis⁻¹`, as its meshes do ([`Crew::wheel_turn`]).
    wheel_axis: Mat4,
    spots: Spots,
    /// The arm (0 left, 1 right) on the stick's side.
    stick_arm: usize,
    /// That hand's turn from its wheel grip to palm down on a knob, figure space.
    knob: Quat,
    /// The hand a positive turn of the wheel takes down.
    sinks: usize,
}

/// The crew in the car.
pub struct Crew {
    models: Vec<Model>,
    people: Vec<Person>,
    rig: Rig,
    ring: Ring,
    /// `i_steeringwheel`'s model-space matrix.
    wheel: Option<Mat4>,
    steer: f32,
    hands: Hands,
    alive: Alive,
    /// What is drawn of the driver and of the co-driver; `None` before the first [`Crew::apply`].
    shown: [Option<Drawn>; 2],
    /// What the last [`Crew::apply`] drew: the car's placement, the steering, the time and what was shown.
    applied: Option<(Mat4, f32, f64, [Drawn; 2])>,
    time: f64,
    frames: usize,
    /// The renderer holds the parts' rest vertices ([`Renderer::set_skin`]; the crew is drawn by one renderer).
    given: bool,
}

/// The nominal wheel's frame: `x` across, `y` up its face, `z = x × y`.
fn nominal_wheel() -> Mat4 {
    let lean = WHEEL_LEAN_DEGREES.to_radians();
    let y = Vec3::new(0.0, lean.cos(), -lean.sin());
    Mat4::from_cols(Vec3::X.extend(0.0), y.extend(0.0), Vec3::X.cross(y).extend(0.0), WHEEL_CENTRE.extend(1.0))
}

/// The wheel node `m`'s frame upright in the car, as [`nominal_wheel`]'s: `z` its turning axis towards the driver,
/// `y` the car's up in the wheel's plane, `x = y × z`. A node rolled about its axis (the rim's own zero) leaves the
/// grips level, either side of the wheel's top.
fn upright(m: Mat4) -> Mat4 {
    let axis = m.z_axis.truncate().normalize_or(Vec3::Z);
    // Towards the driver (+z, the car's back) and up, as the nominal wheel's.
    let z = if axis.dot(Vec3::new(0.0, 0.34, 0.94)) < 0.0 { -axis } else { axis };
    let y = (Vec3::Y - z * z.y).normalize_or(Vec3::Y);
    Mat4::from_cols(y.cross(z).extend(0.0), y.extend(0.0), z.extend(0.0), m.w_axis)
}

impl Crew {
    /// Loads the crew of car `car` and adds their meshes and textures to `stage` (before the playback looks up its
    /// meshes: adding sorts the stage). Call [`Crew::locate`] once every mesh is in.
    pub fn load(data: &Data, car: &str, stage: &mut Stage) -> Result<Crew, String> {
        let (nodes, rim) = car_nodes(data, car)?;
        let seat = |name: &str| nodes.get(name).copied().ok_or_else(|| format!("{car}: no {name}"));
        let seats = [seat("D_driver_use")?, seat("D_codriver_use")?];
        let wheel = nodes.get("i_steeringwheel").copied();
        let mut assets = Assets::new(data, stage);
        let mut models = Vec::new();
        let mut people = Vec::new();
        let colours = livery(car);
        let k = LIVERIES.iter().position(|&l| l == colours).unwrap_or(0);
        for (&(label, bytes), seat) in FIGURES.iter().zip(seats) {
            let paint = |material: &str, rgba: &mut [u8]| {
                if material.ends_with("_suit") || material.ends_with("_helmet") {
                    paint(colours, rgba);
                }
            };
            let named = format!("{label} (livery {k})");
            let glb = figures::read(&named, bytes, &mut models, &mut assets, |_| Some(Lod::Always), &paint)?;
            for vertex in models[glb.model].meshes.iter_mut().flat_map(|mesh| &mut mesh.template.vertices) {
                vertex.specular = [0.0, cabin::INTERIOR, 1.0 - CABIN_SKY];
            }
            let rest = glb.rest_world();
            let bones = Bones::find(&glb.skeleton, &rest).map_err(|e| format!("{label}: {e}"))?;
            let parents: Vec<Option<usize>> = glb.skeleton.nodes.iter().map(|n| n.parent).collect();
            // The arms' nodes: from the shoulder out (a parent comes before its children).
            let mut arms = vec![false; parents.len()];
            for node in 0..parents.len() {
                arms[node] = bones.arms.iter().any(|arm| arm.upper == node) || parents[node].is_some_and(|p| arms[p]);
            }
            let mut parts = Vec::new();
            for (k, mesh) in models[glb.model].meshes.iter().enumerate() {
                for kept in [false, true] {
                    if let Some((vertices, indices, draws)) = faces(mesh, &arms, kept) {
                        let posed = vertices.iter().map(|&v| mesh.template.vertices[v as usize]).collect();
                        let bones = mesh.skin.inverse_bind.len();
                        let rest = skin_vertices(mesh, &vertices, bones);
                        let reach = placer_boxes(&rest, bones);
                        parts.push(Part {
                            mesh: k,
                            arms: kept,
                            vertices,
                            indices,
                            draws,
                            posed,
                            bounds: None,
                            slot: None,
                            rest,
                            reach,
                        });
                    }
                }
            }
            let meshes = &models[glb.model].meshes;
            let skin_of = meshes.iter().map(|m| meshes.iter().position(|o| o.skin == m.skin).unwrap_or(0)).collect();
            people.push(Person {
                skin_of,
                model: glb.model,
                placement: Mat4::from_translation(seat.w_axis.truncate()),
                reclined: leans_back(seat),
                bones,
                parents,
                rest,
                parts,
            });
        }
        // The rig reads the hands as they were posed, upright.
        let rig = rig(&mut people[0], &nodes, wheel, rim);
        for person in &mut people {
            recline(&person.parents, &mut person.rest, &person.bones, person.reclined);
        }
        let mut crew = Crew {
            models,
            people,
            ring: Ring::new(rig.spots.gear.is_some()),
            rig,
            wheel,
            steer: 0.0,
            hands: Hands::default(),
            alive: Alive::default(),
            shown: [None; 2],
            applied: None,
            time: 0.0,
            frames: 0,
            given: false,
        };
        let meshes: Vec<Mesh> = (0..crew.people.len()).flat_map(|i| crew.meshes(i, Mat4::IDENTITY)).collect();
        stage.meshes.extend(meshes);
        stage.meshes.sort_by_key(|mesh| mesh.layer);
        stage.textures.extend(std::mem::take(&mut assets.textures));
        Ok(crew)
    }

    /// Finds the crew's meshes in `stage` by their first-frame vertices.
    pub fn locate(&mut self, stage: &Stage) {
        let mut taken = vec![false; stage.meshes.len()];
        for i in 0..self.people.len() {
            let meshes = self.meshes(i, Mat4::IDENTITY);
            for (part, mesh) in self.people[i].parts.iter_mut().zip(meshes) {
                part.slot = stage.meshes.iter().enumerate().position(|(k, m)| !taken[k] && *m == mesh);
                if let Some(k) = part.slot {
                    taken[k] = true;
                }
            }
        }
    }

    /// The crew's meshes in the stage ([`Crew::locate`]).
    pub fn slots(&self) -> impl Iterator<Item = usize> + '_ {
        self.people.iter().flat_map(|p| p.parts.iter().filter_map(|part| part.slot))
    }

    /// How many triangles `drawn` draws of the driver and of the co-driver, for reports and tests.
    pub fn triangles(&self, drawn: [Drawn; 2]) -> [usize; 2] {
        [0, 1].map(|i| {
            let parts = self.people[i].parts.iter().filter(|part| part.shown(drawn[i]));
            parts.map(|part| part.indices.len() / 3).sum()
        })
    }

    /// Starts over at the first frame.
    pub fn reset(&mut self) {
        self.ring = Ring::new(self.has_stick());
        self.hands = Hands::default();
        self.alive = Alive::default();
        self.time = 0.0;
        self.frames = 0;
        self.steer = 0.0;
    }

    /// The driver's move timings and the wheel's lock.
    pub fn settings(&self) -> &Settings {
        &self.rig.settings
    }

    /// Whether the car has the gear-stick nodes (else gear changes are made at the wheel).
    pub fn has_stick(&self) -> bool {
        self.rig.spots.gear.is_some()
    }

    /// The hand (0 left, 1 right) that changes gear: the one on the stick's side.
    pub fn stick_hand(&self) -> usize {
        self.rig.stick_arm
    }

    /// How far each of the driver's hands is from the shoulder at rest and from where the car's wheel wants it, m,
    /// and his arm's reach: `[(rest, wanted)]` and the reach. For reports and tests (a car whose wheel he cannot
    /// reach).
    pub fn reach(&self) -> ([(f32, f32); 2], f32) {
        let person = &self.people[0];
        let at = |m: &Mat4| m.w_axis.truncate();
        let hands = self.grips(0.0).map(|(hand, _)| hand);
        let r = [0, 1].map(|k| {
            let arm = person.bones.arms[k];
            let shoulder = at(&person.rest[arm.upper]);
            (shoulder.distance(at(&person.rest[arm.hand])), shoulder.distance(at(&hands[k])))
        });
        let arm = person.bones.arms[0];
        (r, arm.upper_length + arm.lower_length)
    }

    /// How near the driver's arms come to the rim's circle with the wheel turned by `steer` (-1 to 1), m: the least
    /// distance of a point on either arm, shoulder to wrist, short of the last `grip` m before the wrist (the forearm's
    /// end, round the rim). For tests.
    pub fn rim_clearance(&mut self, steer: f32, grip: f32) -> f32 {
        let saved = self.steer;
        self.steer = steer;
        let world = self.pose(0);
        self.steer = saved;
        let (centre, axis, radius) = self.rig.rim;
        let to_circle = |p: Vec3| {
            let d = p - centre;
            let h = d.dot(axis);
            ((d - axis * h).length() - radius).hypot(h)
        };
        let at = |i: usize| world[i].w_axis.truncate();
        let arms = self.people[0].bones.arms;
        let mut least = f32::MAX;
        for arm in arms {
            let (s, e, w) = (at(arm.upper), at(arm.lower), at(arm.hand));
            let end = 1.0 - grip / arm.lower_length;
            for k in 0..=40 {
                let t = k as f32 / 40.0;
                least = least.min(to_circle(s.lerp(e, t))).min(to_circle(e.lerp(w, t * end)));
            }
        }
        least
    }

    /// Steps through the playback frames up to the one showing. A drive shown from an earlier frame starts over.
    pub fn follow<'a>(&mut self, frames: impl Iterator<Item = (f64, &'a Sample)>, shown: usize) {
        if shown + 1 < self.frames {
            self.reset();
        }
        for (end, sample) in frames.skip(self.frames).take((shown + 1).saturating_sub(self.frames)) {
            self.step(end, sample);
            self.frames += 1;
        }
    }

    /// One frame ending at `end` seconds. The drive's clock stands still in the countdown's frames: they pass as a
    /// substep each, so the crew wait for the go alive.
    pub fn step(&mut self, end: f64, sample: &Sample) {
        let moved = end > self.time;
        let dt = if moved { (end - self.time) as f32 } else { SUBSTEP };
        self.time = end;
        if sample.hold <= 0.0 {
            let [_, _, handbrake, _, steer, ..] = sample.control;
            let flags = sample.control[5].to_bits();
            self.steer = steer;
            self.ring.on_control(handbrake, flags & 3 != 0);
        }
        self.ring.advance(dt, |m| self.rig.settings.length(m));
        let away = self.ring.playing().filter(|(entry, _)| entry.mv != Move::WheelGear).map(|_| self.rig.stick_arm);
        let wheel = crew::wheel_angle(self.steer, self.rig.settings.max_steer);
        self.hands.step(wheel, dt, away, self.rig.sinks);
        self.alive.step(dt, moved, sample.step, &sample.car);
    }

    /// The co-driver says a call that fired at step `step` and takes `seconds`. Before the frames that show it.
    pub fn hear(&mut self, step: u32, seconds: f32) {
        self.alive.hear(step, seconds);
    }

    /// Turns the wheel `degrees` lock to lock, as the player's wheel does, in place of the default.
    pub fn set_wheel_lock(&mut self, degrees: u16) {
        self.rig.settings.max_steer = (f32::from(degrees) / 2.0).to_radians();
    }

    /// Turns the wheel to `steer` (-1 left to 1 right), a control newer than the last frame followed.
    pub fn steer_to(&mut self, steer: f32) {
        self.steer = steer;
    }

    /// The move playing, for reports and tests.
    pub fn playing(&self) -> Option<(Entry, f32)> {
        self.ring.playing()
    }

    /// The steering wheel's turn in car model space, for [`crate::playback::Playback::turn`]: the interior
    /// `i_steeringwheel` meshes turn by the matrix. `None` without the node.
    pub fn wheel_turn(&self) -> Option<Mat4> {
        let node = self.wheel?;
        let angle = crew::wheel_angle(self.steer, self.rig.settings.max_steer);
        Some(node * Mat4::from_rotation_z(angle) * node.inverse())
    }

    /// Poses and skins what is `shown` of the driver and of the co-driver in the car whose model space goes to stage
    /// space by `body`, and hides the rest.
    pub fn apply(&mut self, renderer: &mut Renderer, body: Mat4, shown: [Drawn; 2]) {
        // Nothing to do when nothing has moved (a paused or still frame).
        let now = (body, self.steer, self.alive.clock, shown);
        if self.applied == Some(now) {
            return;
        }
        for (i, person) in self.people.iter().enumerate() {
            if Some(shown[i]) != self.shown[i] {
                for part in &person.parts {
                    if let Some(slot) = part.slot {
                        renderer.set_visible(slot, part.shown(shown[i]));
                    }
                }
            }
        }
        if !std::mem::replace(&mut self.given, true) {
            for person in &self.people {
                let meshes = &self.models[person.model].meshes;
                for part in &person.parts {
                    if let Some(slot) = part.slot {
                        renderer.set_skin(slot, &part.rest, meshes[part.mesh].skin.inverse_bind.len());
                    }
                }
            }
        }
        // Skinned on the GPU: here only the palettes and the boxes.
        let _span = crate::perf_log::span("crew: skin");
        let seen = body.transform_vector3(CABIN_SEEN).normalize_or_zero() * CABIN_SKY;
        let palettes = self.palettes(body, |i, part| part.shown(shown[i]));
        for (i, person) in self.people.iter().enumerate() {
            for part in person.parts.iter().filter(|part| part.shown(shown[i])) {
                let skin = &palettes[i][person.skin_of[part.mesh]];
                if let (Some(slot), Some((palette, rigid))) = (part.slot, skin) {
                    let palette: Vec<Mat4> = palette.iter().copied().chain([*rigid]).collect();
                    renderer.skin(slot, &palette, seen, skinned_bounds(&part.reach, &palette));
                }
            }
        }
        self.shown = shown.map(Some);
        self.applied = Some(now);
    }

    /// Poses the parts that are `shown` (by person and part) now, placed by `body`, into their [`Part::posed`]
    /// vertices, skinned in parallel.
    fn skin(&mut self, body: Mat4, shown: impl Fn(usize, &Part) -> bool) {
        use rayon::prelude::*;
        let seen = body.transform_vector3(CABIN_SEEN).normalize_or_zero() * CABIN_SKY;
        let palettes = self.palettes(body, &shown);
        let models = &self.models;
        let mut work = Vec::new();
        for (i, person) in self.people.iter_mut().enumerate() {
            let meshes = &models[person.model].meshes;
            for part in person.parts.iter_mut().filter(|part| shown(i, part)) {
                if let Some(skin) = &palettes[i][person.skin_of[part.mesh]] {
                    work.push((&meshes[part.mesh], skin, part));
                }
            }
        }
        work.into_par_iter().for_each(|(mesh, (palette, rigid), part)| {
            // Skinned a chunk at a time, each chunk's box with it.
            let chunks = part.posed.par_chunks_mut(CHUNK).zip(part.vertices.par_chunks(CHUNK));
            let boxes = chunks.map(|(posed, vertices)| {
                let mut bounds = (Vec3::MAX, Vec3::MIN);
                for (vertex, &v) in posed.iter_mut().zip(vertices) {
                    let v = v as usize;
                    if let (Some(&p), Some(&n), Some(w)) =
                        (mesh.positions.get(v), mesh.normals.get(v), mesh.weights.get(v))
                    {
                        let (p, n) = super::anim::skin_vertex(palette, *rigid, w, p, n);
                        vertex.position = p.to_array();
                        vertex.normal = n.to_array();
                    }
                    *vertex = cabin::with_seen(*vertex, seen);
                    let p = Vec3::from(vertex.position);
                    bounds = (bounds.0.min(p), bounds.1.max(p));
                }
                bounds
            });
            let (low, high) = boxes.reduce(|| (Vec3::MAX, Vec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
            part.bounds = (!part.posed.is_empty())
                .then(|| Bounds { center: (low + high) * 0.5, half_extent: (high - low) * 0.5 });
        });
    }

    /// Each person's palette and rigid placement per skin of the parts `shown` (the meshes of a figure share theirs),
    /// by the model mesh, placed by `body`.
    fn palettes(&self, body: Mat4, shown: impl Fn(usize, &Part) -> bool) -> Vec<Vec<Option<Palette>>> {
        (0..self.people.len())
            .map(|i| {
                let person = &self.people[i];
                let meshes = &self.models[person.model].meshes;
                let mut palettes = vec![None; meshes.len()];
                if person.parts.iter().any(|part| shown(i, part)) {
                    let world = self.pose(i);
                    let placement = body * person.placement;
                    for part in person.parts.iter().filter(|part| shown(i, part)) {
                        let mesh = &meshes[person.skin_of[part.mesh]];
                        palettes[person.skin_of[part.mesh]].get_or_insert_with(|| {
                            (mesh.skin.palette(&world, placement), super::anim::rigid(mesh.node, &world, placement))
                        });
                    }
                }
                palettes
            })
            .collect()
    }

    /// Person `i`'s parts posed now and placed by `body`, as stage meshes.
    fn meshes(&mut self, i: usize, body: Mat4) -> Vec<Mesh> {
        self.skin(body, |j, _| j == i);
        let person = &self.people[i];
        let model = &self.models[person.model];
        person
            .parts
            .iter()
            .map(|part| {
                let t = &model.meshes[part.mesh].template;
                Mesh {
                    layer: t.layer,
                    bounds: part.bounds,
                    cell: t.cell,
                    indices: part.indices.clone(),
                    draws: part.draws.clone(),
                    vertices: part.posed.clone(),
                    sun_cascades: t.sun_cascades,
                }
            })
            .collect()
    }

    /// The driver's hands with the car's wheel turned by `angle`, figure space, and how far off the rim each is.
    fn grips(&self, angle: f32) -> [(Mat4, f32); 2] {
        let rig = &self.rig;
        [0, 1].map(|k| {
            let (round, off) = self.hands.at(k, angle);
            let turn = rig.wheel_axis * Mat4::from_rotation_z(round) * rig.wheel_axis.inverse();
            (Mat4::from_translation(rig.rim.1 * HAND_OFF * off) * turn * rig.grips[k], off)
        })
    }

    /// Person `i`'s node matrices now, figure space: the rest, the lean, the head and the face, the hands and the arm IK.
    fn pose(&self, i: usize) -> Vec<Mat4> {
        let person = &self.people[i];
        let (bones, parents) = (&person.bones, &person.parents);
        let mut world = person.rest.clone();
        let (torso, head) = (self.alive.torso(), self.alive.head());
        for (&(node, from, to), by) in bones.leaning.iter().zip([torso, torso, head]) {
            let dir = person.rest[to].w_axis.truncate() - person.rest[from].w_axis.truncate();
            turn_about(parents, &mut world, node, lean(dir, by));
        }
        if i == 1 {
            let up = self.alive.glance();
            turn_about(parents, &mut world, bones.neck, Quat::from_rotation_x(up * 0.35));
            turn_about(parents, &mut world, bones.head, Quat::from_rotation_x(up * 0.65));
            // Down on the lines, along them and back.
            let down = 1.0 - up;
            let eyes = Quat::from_rotation_x(-READING.0 * down)
                * Quat::from_rotation_y(0.12 * down * (self.alive.clock * 2.3).sin() as f32);
            let lids = blink(self.alive.clock, i).max(READING.1 * down);
            self.face(person, &mut world, eyes, lids, self.alive.mouth());
            self.turn_page(person, &mut world);
            return world;
        }
        let (look, eyes) = self.alive.look();
        turn_about(parents, &mut world, bones.neck, Quat::from_rotation_y(look * 0.35));
        turn_about(parents, &mut world, bones.head, Quat::from_rotation_y(look * 0.65));
        self.face(person, &mut world, Quat::from_rotation_y(eyes), blink(self.alive.clock, i), 0.0);
        let mut hands = self.grips(crew::wheel_angle(self.steer, self.rig.settings.max_steer));
        if let Some((entry, t)) = self.ring.playing() {
            let k = self.rig.stick_arm;
            match self.moving_hand(entry, t, hands[k].0) {
                Some(hand) => hands[k] = hand,
                // A paddle or a button on the wheel: the fingers leave the rim for it.
                None => hands[k].1 = hands[k].1.max(0.6 * smooth(t)),
            }
        }
        for (k, (hand, open)) in hands.into_iter().enumerate() {
            let arm = &bones.arms[k];
            let pole = world[arm.lower].w_axis.truncate();
            reach(parents, &mut world, arm, hand, pole);
            bones.open_hand(parents, &mut world, k, open * FINGERS_OPEN[i]);
        }
        world
    }

    /// The eyes turned by `eyes` from where the head points, the lids `closed` and the mouth `open` (0 to 1).
    fn face(&self, person: &Person, world: &mut [Mat4], eyes: Quat, closed: f32, open: f32) {
        let (head, face, parents) = (person.bones.head, person.bones.face, &person.parents);
        let turned = Quat::from_mat4(&(world[head] * person.rest[head].inverse()));
        let in_head = |q: Quat| turned * q * turned.inverse();
        for (eye, lids) in face.eyes.into_iter().zip(face.lids) {
            let centre = world[eye].w_axis.truncate();
            turn_about(parents, world, eye, in_head(eyes));
            for (lid, way) in lids.into_iter().zip(LIDS) {
                turn_round(parents, world, lid, centre, in_head(Quat::from_rotation_x(way * closed)));
            }
        }
        turn_about(parents, world, face.jaw, in_head(Quat::from_rotation_x(-JAW * open)));
    }

    /// The co-driver's page turning ([`Alive::page`]): the page over its binding, his right hand at its corner.
    fn turn_page(&self, person: &Person, world: &mut [Mat4]) {
        let (Some((node, hinge, corner)), Some(page)) = (person.bones.page, self.alive.page()) else { return };
        let (binding, parents, arm) = (world[node].w_axis.truncate(), &person.parents, &person.bones.arms[1]);
        let axis = world[node].transform_vector3(hinge).normalize_or(Vec3::X);
        let corner = world[node].transform_vector3(corner);
        turn_round(parents, world, node, binding, Quat::from_axis_angle(axis, -page.angle));
        let carried = (Quat::from_axis_angle(axis, -page.hand) * corner - corner) * page.holding;
        let pole = world[arm.lower].w_axis.truncate();
        let hand = Mat4::from_translation(carried) * world[arm.hand];
        let forearm = world[arm.lower].inverse();
        reach(parents, world, arm, hand, pole);
        // The hand swings with the forearm, or the wrist would bend further than one does.
        let swung = Quat::from_mat4(&(world[arm.lower] * forearm)).normalize();
        turn_about(parents, world, arm.hand, Quat::IDENTITY.slerp(swung, WRIST_FOLLOWS));
        let let_go = (page.holding * std::f32::consts::PI).sin();
        person.bones.open_hand(parents, world, 1, let_go * FINGERS_OPEN[1]);
    }

    /// The stick hand during `entry` at curve parameter `t`, from `grip` (its place on the wheel now), and how far it
    /// is open.
    fn moving_hand(&self, entry: Entry, t: f32, grip: Mat4) -> Option<(Mat4, f32)> {
        let spots = self.rig.spots;
        let wheel = grip.w_axis.truncate();
        // Leaving the wheel the hand draws back towards the body before it goes; onto a knob it comes from above.
        let off_wheel = Vec3::new(0.0, -0.05, 0.25);
        let onto = Vec3::new(0.0, -0.20, 0.0);
        let (from, m0, to, m1, w0, w1) = match entry.mv {
            Move::WheelToGear => {
                let (gear, _) = spots.gear?;
                (wheel, off_wheel, gear, onto, 0.0, 1.0)
            }
            Move::GearPush => {
                let (gear, pushed) = spots.gear?;
                (gear, pushed - gear, pushed, pushed - gear, 1.0, 1.0)
            }
            Move::WheelToHandbrake => {
                let (brake, _) = spots.handbrake?;
                (wheel, off_wheel, brake, onto, 0.0, 1.0)
            }
            Move::HandbrakePull => {
                let (brake, pulled) = spots.handbrake?;
                (brake, pulled - brake, pulled, pulled - brake, 1.0, 1.0)
            }
            Move::GearToHandbrake => {
                let ((gear, _), (brake, _)) = (spots.gear?, spots.handbrake?);
                (gear, Vec3::new(0.0, 0.1, 0.0), brake, onto, 1.0, 1.0)
            }
            Move::WheelGear => return None,
        };
        let t = smooth(t);
        let on_knob = w0 + (w1 - w0) * t;
        let travelling = if from.distance(to) > 0.12 { (t * std::f32::consts::PI).sin() } else { 0.0 };
        let turn = Mat4::from_quat(Quat::IDENTITY.slerp(self.rig.knob, on_knob));
        Some((placed(turn * grip, crew::hermite(from, m0, to, m1, t)), travelling.max(KNOB_OPEN * on_knob)))
    }
}

/// The team colours (ours): the suits' and helmets' navy and orange are drawn in one of these pairs, the car's by its
/// name, so cars differ and a car keeps its crew's; the first is as built.
const LIVERIES: [([u8; 3], [u8; 3]); 8] = [
    ([24, 32, 66], [238, 110, 20]),
    ([150, 16, 22], [246, 200, 20]),
    ([22, 22, 24], [222, 30, 34]),
    ([18, 86, 44], [240, 204, 40]),
    ([226, 226, 230], [24, 84, 200]),
    ([36, 104, 196], [244, 244, 246]),
    ([96, 98, 104], [20, 170, 206]),
    ([84, 24, 108], [236, 236, 238]),
];

/// The team colours of car `car` ([`LIVERIES`]).
pub fn livery(car: &str) -> ([u8; 3], [u8; 3]) {
    let hash =
        car.to_ascii_lowercase().bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    LIVERIES[hash as usize % LIVERIES.len()]
}

/// Repaints a suit or helmet texture (RGBA) in `colours`: its navy (blue, saturated) as the first, its orange as the
/// second, each kept as light or dark as the texel against the colour's own in the built texture (the folds and the
/// shading stay); white, grey and black stay.
pub fn paint((main, accent): ([u8; 3], [u8; 3]), rgba: &mut [u8]) {
    if (main, accent) == LIVERIES[0] {
        return;
    }
    // The built texture's navy and orange, as value (0 to 1).
    const NAVY: f32 = 0.2;
    const ORANGE: f32 = 0.95;
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    for texel in rgba.chunks_exact_mut(4) {
        let c = Vec3::new(f32::from(texel[0]), f32::from(texel[1]), f32::from(texel[2])) / 255.0;
        let (high, low) = (c.max_element(), c.min_element());
        if high <= 0.0 {
            continue;
        }
        let saturation = (high - low) / high;
        let hue = if high == low {
            0.0
        } else if high == c.x {
            60.0 * ((c.y - c.z) / (high - low)).rem_euclid(6.0)
        } else if high == c.y {
            60.0 * ((c.z - c.x) / (high - low) + 2.0)
        } else {
            60.0 * ((c.x - c.y) / (high - low) + 4.0)
        };
        let (colour, share, reference) = if (190.0..260.0).contains(&hue) {
            (main, smooth(0.2, 0.4, saturation), NAVY)
        } else if (5.0..45.0).contains(&hue) {
            (accent, smooth(0.45, 0.7, saturation), ORANGE)
        } else {
            continue;
        };
        let target = Vec3::from(colour.map(f32::from)) / 255.0 * (high / reference);
        let out = c.lerp(target.min(Vec3::ONE), share);
        for (k, v) in out.to_array().into_iter().enumerate() {
            texel[k] = (v * 255.0).round() as u8;
        }
    }
}

/// The turn that leans a bone pointing along `dir` by the vector `shake` as 1.02 leant its driver (`Unk23000`): the
/// body frame's `(x, z, y)`, each term clamped to [`crew::SHAKE_LIMIT`], added to the unit direction.
pub fn lean(dir: Vec3, shake: Vec3) -> Quat {
    let shake =
        Vec3::new(shake.x, shake.z, shake.y).clamp(Vec3::splat(-crew::SHAKE_LIMIT), Vec3::splat(crew::SHAKE_LIMIT));
    let from = dir.normalize_or_zero();
    let to = (from + shake).normalize_or_zero();
    if from == Vec3::ZERO || to == Vec3::ZERO {
        return Quat::IDENTITY;
    }
    Quat::from_rotation_arc(from, to)
}

/// How far the seat node `seat` leans back (its up towards the car's back, +z), radians; 0 within [`UPRIGHT`].
fn leans_back(seat: Mat4) -> f32 {
    let angle = seat.y_axis.z.atan2(seat.y_axis.y);
    if angle > UPRIGHT {
        angle
    } else {
        0.0
    }
}

/// Leans the seated figure `rest` back by `angle` about his hips: the legs rise by [`LEGS_RISE`] of it, the neck and
/// the head bend forward by as much as he leans, so he looks ahead.
fn recline(parents: &[Option<usize>], rest: &mut [Mat4], bones: &Bones, angle: f32) {
    if angle == 0.0 {
        return;
    }
    let hips = rest[bones.hips].w_axis.truncate();
    let back = Mat4::from_translation(hips) * Mat4::from_rotation_x(angle) * Mat4::from_translation(-hips);
    rest.iter_mut().for_each(|node| *node = back * *node);
    for thigh in bones.thighs {
        turn_about(parents, rest, thigh, Quat::from_rotation_x(angle * (LEGS_RISE - 1.0)));
    }
    turn_about(parents, rest, bones.neck, Quat::from_rotation_x(angle * -0.35));
    turn_about(parents, rest, bones.head, Quat::from_rotation_x(angle * -0.65));
}

/// Turns node `node` by `q` about its own place, its descendants with it.
fn turn_about(parents: &[Option<usize>], world: &mut [Mat4], node: usize, q: Quat) {
    turn_round(parents, world, node, world[node].w_axis.truncate(), q);
}

/// [`turn_about`] about the point `centre`.
fn turn_round(parents: &[Option<usize>], world: &mut [Mat4], node: usize, centre: Vec3, q: Quat) {
    let turn = Mat4::from_translation(centre) * Mat4::from_quat(q) * Mat4::from_translation(-centre);
    crew::edit(parents, world, &[(node, turn * world[node])]);
}

/// The node matrix `m` put at `at`, turned as it is. (A figure's matrices are mirrored, [`figures`]: rebuilt from
/// their rotation alone they turn the mesh inside out.)
fn placed(mut m: Mat4, at: Vec3) -> Mat4 {
    m.w_axis = at.extend(1.0);
    m
}

/// Puts the arm's hand at `hand` (place and turn): the elbow by [`crew::solve`] bending towards `pole` (a target out
/// of reach is brought in to it), the upper arm and the forearm each turned the least way onto their new direction.
fn reach(parents: &[Option<usize>], world: &mut [Mat4], arm: &Arm, hand: Mat4, pole: Vec3) {
    let at = |world: &[Mat4], i: usize| world[i].w_axis.truncate();
    let shoulder = at(world, arm.upper);
    let (l1, l2) = (arm.upper_length, arm.lower_length);
    let to = hand.w_axis.truncate() - shoulder;
    let d = to.length().clamp((l1 - l2).abs() + 1e-3, (l1 + l2) * 0.999);
    let to = to.normalize_or(Vec3::NEG_Z) * d;
    let Some(elbow) = crew::solve(to, pole - shoulder, l1, l2) else { return };
    let q = Quat::from_rotation_arc((at(world, arm.lower) - shoulder).normalize_or_zero(), elbow.normalize_or_zero());
    turn_about(parents, world, arm.upper, q);
    let e = at(world, arm.lower);
    let q =
        Quat::from_rotation_arc((at(world, arm.hand) - e).normalize_or_zero(), (shoulder + to - e).normalize_or_zero());
    turn_about(parents, world, arm.lower, q);
    crew::edit(parents, world, &[(arm.hand, placed(hand, shoulder + to))]);
}

/// The driver's rig from the car's nodes (`nodes`, model space), wheel and rim ([`Rim`]): his slide onto the wheel
/// (which moves his placement), his grips, the move spots, the stick's hand and its knob turn.
fn rig(driver: &mut Person, nodes: &HashMap<String, Mat4>, wheel: Option<Mat4>, rim: Option<Rim>) -> Rig {
    let seat = driver.placement.w_axis.truncate();
    let nominal = nominal_wheel();
    let at = |m: &Mat4| m.w_axis.truncate();
    // The car's rim in the driver's frame before he slides, its centre on the rim's plane; without a wheel, the
    // nominal one.
    let (car_wheel, radius) = match (wheel, rim) {
        (Some(w), rim) => {
            let mut frame = Mat4::from_translation(-seat) * upright(w);
            let rim = rim.unwrap_or(Rim { centre: Vec3::ZERO, radius: RIM });
            frame.w_axis = (w.transform_point3(rim.centre) - seat).extend(1.0);
            (frame, rim.radius)
        }
        (None, _) => (nominal, RIM),
    };
    // Each rest hand in the nominal wheel's frame, turned up the rim by GRIP_RAISE and moved along its radius onto this
    // rim, then on the car's.
    let on_car = |k: usize, raise: f32| {
        let side = if k == 0 { 1.0 } else { -1.0 };
        let grip = GRIP_DEGREES.to_radians() + raise;
        let out = Vec3::new(side * grip.cos(), grip.sin(), 0.0) * (radius - RIM);
        let on_rim = Mat4::from_translation(out) * Mat4::from_rotation_z(side * raise);
        car_wheel * on_rim * nominal.inverse() * driver.rest[driver.bones.arms[k].hand]
    };
    let hands = [0, 1].map(|k| on_car(k, GRIP_RAISE));
    // His hands where the car's wheel puts them at the pose's grip, against where they are at rest: he slides part of
    // the way. In a reclined seat he sits where the node says and his arms make up the gap.
    let gap = (0..2).map(|k| at(&on_car(k, 0.0)) - at(&driver.rest[driver.bones.arms[k].hand])).sum::<Vec3>() / 2.0;
    let slide = (gap * Vec3::new(0.5, 0.8, 0.8)).clamp_length_max(if driver.reclined > 0.0 { 0.0 } else { SLIDE });
    driver.placement = Mat4::from_translation(seat + slide);
    let shift = Mat4::from_translation(-slide);
    let in_figure = |name: &str| nodes.get(name).map(|m| at(m) - seat - slide);
    let pair = |a: &str, b: &str| in_figure(a).zip(in_figure(b));
    let spots = Spots {
        gear: pair("D_hand R_gear", "D_hand R_gear p"),
        handbrake: pair("D_hand R_handbrake", "D_hand R_handbrake p"),
    };
    // The stick's side: the driver's left is +x.
    let stick_arm = match spots.gear.or(spots.handbrake) {
        Some((spot, _)) if spot.x > 0.0 => 0,
        _ => 1,
    };
    // The knob's turn: the palm (the side the curled fingers close on) down, the fingers ahead.
    let arm = driver.bones.arms[stick_arm];
    let hand = at(&driver.rest[arm.hand]);
    let palm = palm_of(&driver.parents, &driver.rest, arm.hand).unwrap_or(Vec3::NEG_Y);
    let fingers = (at(&driver.rest[arm.lower]) - hand).normalize_or(Vec3::Z) * -1.0;
    let down = Quat::from_rotation_arc(palm, Vec3::NEG_Y);
    let f = down * fingers;
    let ahead = Quat::from_rotation_arc(Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z), Vec3::NEG_Z);
    let grips = hands.map(|hand| shift * hand);
    let wheel_axis = Mat4::from_translation(-seat - slide) * wheel.unwrap_or(Mat4::from_translation(seat) * nominal);
    let turned = wheel_axis * Mat4::from_rotation_z(0.1) * wheel_axis.inverse();
    let drop = grips.map(|grip| at(&grip).y - at(&(turned * grip)).y);
    Rig {
        settings: Settings::ours(),
        grips,
        rim: (at(&car_wheel) - slide, car_wheel.z_axis.truncate(), radius),
        wheel_axis,
        spots,
        stick_arm,
        knob: ahead * down,
        sinks: usize::from(drop[1] > drop[0]),
    }
}

/// The palm's direction of the hand node `hand` at rest: from the hand towards its fingers' last joints, across the
/// fingers' line (the fingers are curled round the rim).
fn palm_of(parents: &[Option<usize>], rest: &[Mat4], hand: usize) -> Option<Vec3> {
    let at = |i: usize| rest[i].w_axis.truncate();
    let children: Vec<usize> = (0..parents.len()).filter(|&i| parents[i] == Some(hand)).collect();
    let base = at(hand);
    let tips: Vec<Vec3> = (0..parents.len())
        .filter(|&i| parents[i].is_some_and(|p| parents[p].is_some_and(|q| children.contains(&q))))
        .map(at)
        .collect();
    let roots: Vec<Vec3> = children.iter().map(|&i| at(i)).collect();
    if tips.is_empty() || roots.is_empty() {
        return None;
    }
    let root = roots.iter().sum::<Vec3>() / roots.len() as f32;
    let tip = tips.iter().sum::<Vec3>() / tips.len() as f32;
    let along = (root - base).normalize_or_zero();
    let across = tip - root;
    (across - along * across.dot(along)).try_normalize()
}

/// The steering wheel's rim in its `i_steeringwheel` node's frame: the ring's centre (on its plane) and radius.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rim {
    centre: Vec3,
    radius: f32,
}

/// The rim of a wheel mesh whose vertices are `points` in its node's frame (turning about `z`): the vertices beyond
/// 80 % of the farthest from the axis: their mean distance from the axis (the tube's middle) and their mean height
/// along it, the centre on the axis (the wheel turns about it).
fn rim(points: impl Iterator<Item = Vec3>) -> Option<Rim> {
    let points: Vec<Vec3> = points.collect();
    let far = points.iter().map(|p| p.truncate().length()).fold(0.0, f32::max);
    let ring: Vec<Vec3> = points.into_iter().filter(|p| p.truncate().length() > far * 0.8).collect();
    if far < 0.05 || ring.len() < 8 {
        return None;
    }
    let n = ring.len() as f32;
    let centre = Vec3::Z * ring.iter().map(|p| p.z).sum::<f32>() / n;
    let radius = ring.iter().map(|p| p.truncate().length()).sum::<f32>() / n;
    Some(Rim { centre, radius })
}

/// The car `.sgc`'s nodes and meshes by name, as model-space matrices (`sgc::chained_worlds`), and the rim of its
/// `i_steeringwheel` mesh.
fn car_nodes(data: &Data, car: &str) -> Result<(HashMap<String, Mat4>, Option<Rim>), String> {
    let path = crate::playback::model_path(data, car)?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let model = sgc::parse(&bytes).map_err(|e| format!("{}: {e:?}", path.display()))?;
    let chained = sgc::chained_worlds(&model);
    let world = |n: &sgc::Node| chained.get(&n.id).copied().unwrap_or(n.world);
    let rim = model.iter().find_map(|e| match e {
        sgc::Element::Mesh(m) if m.node.name.eq_ignore_ascii_case("i_steeringwheel") => {
            // The vertices as drawn (`car::load`), in the node's frame.
            let to_node =
                affine(world(&m.node)).inverse() * crate::coords::part_to_car(world(&m.node), m.node.transform.words());
            rim(m.vertices.iter().map(|v| to_node.transform_point3(Vec3::from(v.position))))
        }
        _ => None,
    });
    let nodes = model
        .iter()
        .filter_map(|e| match e {
            sgc::Element::Mesh(m) => Some(&m.node),
            sgc::Element::Node(n) => Some(n),
            _ => None,
        })
        .map(|n| (n.name.clone(), affine(world(n))))
        .collect();
    Ok((nodes, rim))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vertex as `skinning.wgsl` skins it.
    fn gpu_skinned(v: &SkinVertex, palette: &[Mat4]) -> (Vec3, Vec3) {
        if v.keep != 0 {
            return (Vec3::from(v.position), Vec3::from(v.normal));
        }
        let (mut m, mut total) = (Mat4::ZERO, 0.0);
        for (bone, w) in v.bones.to_le_bytes().into_iter().zip(v.weights).filter(|&(b, _)| b != NO_BONE) {
            m += palette[usize::from(bone)] * w;
            total += w;
        }
        if total == 0.0 {
            m = palette[palette.len() - 1];
        }
        (m.transform_point3(Vec3::from(v.position)), m.transform_vector3(Vec3::from(v.normal)).normalize_or_zero())
    }

    /// `RBR_DATA`: the crew's vertices as the GPU is given them skin to where the CPU skins them, inside the boxes the
    /// GPU's draws are culled by, at the wheel turned each way in a car turned and moved.
    #[test]
    fn the_crew_skinned_on_the_gpu_is_where_the_cpu_skins_it_and_inside_its_box() {
        let Some(data) = Data::from_env() else { return };
        let mut stage = crate::stage::load(&data.install().join("Maps"), "track-54_E", Default::default()).unwrap();
        let mut crew = Crew::load(&data, "COROLLA", &mut stage).expect("crew");
        let body = Mat4::from_rotation_translation(Quat::from_rotation_y(2.3), Vec3::new(1200.0, 40.0, -800.0));
        let mut checked = 0;
        for steer in [-1.0, -0.3, 0.0, 0.5, 1.0] {
            crew.steer_to(steer);
            crew.skin(body, |_, _| true);
            let palettes = crew.palettes(body, |_, _| true);
            for (i, person) in crew.people.iter().enumerate() {
                for part in &person.parts {
                    let (palette, rigid) = palettes[i][person.skin_of[part.mesh]].as_ref().expect("a palette");
                    let palette: Vec<Mat4> = palette.iter().copied().chain([*rigid]).collect();
                    let bounds = skinned_bounds(&part.reach, &palette).expect("a box");
                    for (rest, posed) in part.rest.iter().zip(&part.posed) {
                        assert_eq!(rest.keep, 0, "every crew vertex has its skin");
                        let (p, n) = gpu_skinned(rest, &palette);
                        assert!((p - Vec3::from(posed.position)).length() < 1e-3, "{p} {:?}", posed.position);
                        assert!((n - Vec3::from(posed.normal)).length() < 1e-3, "{n} {:?}", posed.normal);
                        let off = (p - bounds.center).abs() - bounds.half_extent;
                        assert!(off.max_element() < 1e-3, "{steer}: {p} outside {bounds:?}");
                        checked += 1;
                    }
                    // The box is not much larger than the vertices'.
                    let tight = part.bounds.expect("posed");
                    let grown = bounds.half_extent - tight.half_extent;
                    assert!(grown.max_element() < 0.15, "{steer}: {bounds:?} about {tight:?}");
                }
            }
        }
        eprintln!("{checked} vertices skinned");
        assert!(checked > 10_000);
    }

    /// Both shipped figures parse and have every node the pose moves, and the co-driver his book.
    #[test]
    fn both_figures_have_their_bones() {
        for (label, bytes) in FIGURES {
            let gltf = gltf::Gltf::from_slice(bytes).unwrap_or_else(|e| panic!("{label}: {e}"));
            let names: Vec<&str> = gltf.document.nodes().filter_map(|n| n.name()).collect();
            for side in ["L", "R"] {
                for bone in ["UpperArm", "Forearm", "Hand", "Finger2", "Finger0"] {
                    assert!(names.contains(&format!("Bip01 {side} {bone}").as_str()), "{label}: no {side} {bone}");
                }
            }
            for bone in ["Bip01 Spine1", "Bip01 Spine2", "Bip01 Neck", "Bip01 Head"] {
                assert!(names.contains(&bone), "{label}: no {bone}");
            }
            let meshes: Vec<&str> =
                gltf.document.nodes().filter(|n| n.mesh().is_some()).filter_map(|n| n.name()).collect();
            assert!(meshes.iter().any(|m| m.ends_with("_helmet")), "{label}: {meshes:?}");
            assert_eq!(meshes.iter().any(|m| m.ends_with("_book")), label.ends_with("codriver"), "{label}: {meshes:?}");
        }
    }

    /// `RBR_DATA`: every node of the posed driver is his at rest turned and moved, never mirrored: a mirrored hand shows
    /// its inside.
    #[test]
    fn the_drivers_hands_are_not_turned_inside_out() {
        let Some(data) = Data::from_env() else { return };
        let mut stage = crate::stage::load(&data.install().join("Maps"), "track-54_E", Default::default()).unwrap();
        let crew = Crew::load(&data, "COROLLA", &mut stage).expect("crew");
        for (rest, posed) in crew.people[0].rest.iter().zip(crew.pose(0)) {
            assert!((rest.determinant() - posed.determinant()).abs() < 1e-3, "{rest} {posed}");
        }
    }

    #[test]
    fn a_livery_repaints_the_navy_and_the_orange_and_keeps_the_white() {
        let built = [20u8, 27, 51, 255, 242, 112, 20, 255, 235, 235, 235, 255, 10, 10, 10, 255];
        let mut texels = built;
        paint(LIVERIES[0], &mut texels);
        assert_eq!(texels, built, "the first livery is the texture as built");
        paint(LIVERIES[1], &mut texels);
        let near = |a: &[u8], b: [u8; 3]| a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) < 40);
        assert!(near(&texels[0..3], LIVERIES[1].0), "{texels:?}");
        assert!(near(&texels[4..7], LIVERIES[1].1), "{texels:?}");
        assert_eq!(texels[8..16], built[8..16]);
        // Each car keeps its colours, and the retail cars do not all share one.
        assert_eq!(livery("COROLLA"), livery("corolla"));
        let cars = ["ACCENT", "COROLLA", "IMPREZA00", "IMPREZA03", "LANCER_EVO_VII", "PEUGEOT_206", "XSARA", "ZR"];
        let mut seen: Vec<_> = cars.iter().map(|car| livery(car)).collect();
        seen.sort();
        seen.dedup();
        assert!(seen.len() >= 6, "{seen:?}");
    }

    /// A figure of single joints: hips, spine, neck, head, and a thigh with its foot each side.
    #[test]
    fn a_reclined_seat_lowers_the_head_and_keeps_it_level_the_hips_in_place() {
        let at = [
            [0.0, 0.2, 0.0],
            [0.0, 0.3, 0.0],
            [0.0, 0.8, 0.0],
            [0.0, 0.9, 0.0],
            [0.1, 0.2, 0.0],
            [0.1, 0.1, -0.7],
            [-0.1, 0.2, 0.0],
            [-0.1, 0.1, -0.7],
        ];
        let parents = [None, Some(0), Some(1), Some(2), Some(1), Some(4), Some(1), Some(6)];
        let upright: Vec<Mat4> = at.iter().map(|&p| Mat4::from_translation(Vec3::from(p))).collect();
        let arm = Arm { upper: 1, lower: 1, hand: 1, upper_length: 0.0, lower_length: 0.0 };
        let bones = Bones {
            leaning: [(1, 1, 2); 3],
            hips: 0,
            thighs: [4, 6],
            neck: 2,
            head: 3,
            arms: [arm; 2],
            fingers: Default::default(),
            face: Face::default(),
            page: None,
        };
        let place = |rest: &[Mat4], k: usize| rest[k].w_axis.truncate();

        let mut rest = upright.clone();
        recline(&parents, &mut rest, &bones, leans_back(Mat4::from_rotation_x(0.01)));
        assert_eq!(rest, upright, "a node within 2 degrees is upright");

        let angle = leans_back(Mat4::from_translation(Vec3::new(0.3, 0.1, -1.2)) * Mat4::from_rotation_x(0.5));
        assert!((angle - 0.5).abs() < 1e-5, "{angle}");
        recline(&parents, &mut rest, &bones, angle);
        assert!((place(&rest, 0) - place(&upright, 0)).length() < 1e-5, "the hips stay");
        let neck = Vec3::new(0.0, 0.2 + 0.6 * angle.cos(), 0.6 * angle.sin());
        assert!((place(&rest, 2) - neck).length() < 1e-5, "the back leans: {}", place(&rest, 2));
        assert!((rest[3].transform_vector3(Vec3::NEG_Z) - Vec3::NEG_Z).length() < 1e-5, "the head is level");
        assert!(place(&rest, 3).y < 0.85, "lower: {}", place(&rest, 3));
        for foot in [5, 7] {
            let rise = place(&rest, foot).y - 0.1;
            assert!((0.05..0.15).contains(&rise), "the feet rise by {rise}");
        }
    }

    #[test]
    fn lean_tilts_by_the_clamped_shake() {
        let q = lean(Vec3::Y, Vec3::new(0.1, 0.0, 0.0));
        assert!((q * Vec3::Y - Vec3::new(0.1, 1.0, 0.0).normalize()).length() < 1e-5);
        // Body (x, y, z) is the model's (x, z, y), each term clamped to 0.2.
        let far = lean(Vec3::Y, Vec3::new(0.0, 9.0, 0.0)) * Vec3::Y;
        assert!((far - Vec3::new(0.0, 1.0, 0.2).normalize()).length() < 1e-5, "{far}");
    }
}
