//! The in-car driver and co-driver (ours, 2026-12-03): our two figures (`assets/crew/`, Microsoft Rocketbox bodies,
//! MIT, with our race suits, helmets, HANS and pacenote book; `CREDITS.md`, built by `scripts/crew/build.sh`) in every
//! car, with or without an install. They do what the 1.02 crew did, from the car's own data and the simulation:
//!
//! - **Seat.** Each figure's rest pose is seated, its origin at the car `.sgc`'s `D_driver_use` / `D_codriver_use`
//!   (the 1.02 crew's seats), in the car model's axes. The driver slides (up to [`SLIDE`]) towards where the car's
//!   wheel puts his hands, as the 1.02 driver was moved onto the wheel.
//! - **Steering.** The car's `i_steeringwheel` turns by the steering times the lock ([`Crew::wheel_turn`]); the
//!   driver's hands hold the rim where the figure was posed on a nominal wheel ([`WHEEL_CENTRE`]), carried round with
//!   the car's wheel up to [`GRIP_LIMIT`] (past it the rim slides under them), the arms by two-bone IK
//!   ([`crew::solve`]) with the elbows bending as at rest.
//! - **Moves.** Gear changes and the handbrake from the frames' control words through the 1.02 move ring
//!   ([`crew::Ring`]): the hand on the stick's side leaves the wheel along a Hermite curve to the car's `D_hand R_gear`,
//!   `_gear p`, `_handbrake`, `_handbrake p` nodes and back, turning palm down; cars without the nodes change gear at
//!   the wheel.
//! - **Shake.** The frame's `CSigIncarShake` vectors (`Sample::shake`) lean the spine, the head and the upper arms as
//!   the 1.02 driver's ([`lean`]); ours: the co-driver leans with them too.
//! - **Head.** Ours: the driver looks a little into the turn; the co-driver reads his book and looks up at the road
//!   now and then ([`glance`]).
//!
//! Inputs: the frame's control payload (`Sample::control`): word 4 the steering, word 2 the handbrake, word 5 bits 0
//! and 1 a gear change; while the start hold `CCar+0x1670` is positive the driver ignores them, as in the game.
//!
//! The game draws them in the chase views only ([`crate::views::CarView::crew`]). Ours: in the cockpit too, the driver
//! as his arms alone ([`Drawn::Arms`], the eye being in his head) and the co-driver whole, both in the cabin's light,
//! each as the player's camera choices say (`crate::camera_prefs`).

use super::anim::Skeleton;
use super::crew::{self, Entry, Move, Ring, Settings};
use super::figures;
use super::load::{Assets, Model};
use crate::car::cabin;
use crate::coords::affine;
use crate::playback::Sample;
use crate::renderer::Renderer;
use crate::stage::{Draw, Lod, Mesh, Stage};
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
/// How far round the hands go with the wheel each way, radians (50 degrees); past it the rim slides under them. At
/// 100 the top arm crossed the wheel's face and hid the dials from the cockpit eye.
pub const GRIP_LIMIT: f32 = 0.87;
/// How far the driver slides from his seat node towards the car's wheel at most, m.
pub const SLIDE: f32 = 0.12;
/// Seconds per recorded substep.
const SUBSTEP: f32 = rbr_recording::STEP_SECONDS;
/// The crew in the cabin's light (`cabin.wgsl`): the share of the sky their faces see and where, in the car's model
/// space (up through the windscreen).
const CABIN_SKY: f32 = 0.12;
const CABIN_SEEN: Vec3 = Vec3::new(0.0, 0.5, -0.86);
/// The driver's look into the turn at full lock, radians (ours).
const LOOK: f32 = 0.22;

/// How much of a crew member is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Drawn {
    #[default]
    Hidden,
    Whole,
    /// From the elbows to the fingers.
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
    /// `(node, from, to)`: the five nodes the shake leans (as the 1.02 `B_spine01`, `B_spine02`, `B_head`, both upper
    /// arms), each by the direction from `from` to `to` at rest.
    leaning: [(usize, usize, usize); 5],
    neck: usize,
    head: usize,
    /// Left, right.
    arms: [Arm; 2],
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
        let [left, right] = [arm("L")?, arm("R")?];
        let (spine1, spine2, neck, head) =
            (node("Bip01 Spine1")?, node("Bip01 Spine2")?, node("Bip01 Neck")?, node("Bip01 Head")?);
        Ok(Bones {
            leaning: [
                (spine1, spine1, spine2),
                (spine2, spine2, neck),
                (head, neck, head),
                (left.upper, left.upper, left.lower),
                (right.upper, right.upper, right.lower),
            ],
            neck,
            head,
            arms: [left, right],
        })
    }
}

/// One of the two.
struct Person {
    model: usize,
    /// Figure space to car model space: the seat (and the driver's slide).
    placement: Mat4,
    bones: Bones,
    parents: Vec<Option<usize>>,
    /// Every node at rest, figure space.
    rest: Vec<Mat4>,
    /// What is drawn of each model mesh: the arms and the rest.
    parts: Vec<Part>,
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
    /// The stage mesh ([`Crew::locate`]).
    slot: Option<usize>,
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
    /// The nominal wheel's frame to the car's (figure space): a rest hand on the nominal wheel times this is on the
    /// car's.
    to_wheel: Mat4,
    /// The car's `i_steeringwheel` node in figure space: the wheel turns by `wheel_axis * rotation_z(a) *
    /// wheel_axis⁻¹`, as its meshes do ([`Crew::wheel_turn`]).
    wheel_axis: Mat4,
    spots: Spots,
    /// The arm (0 left, 1 right) on the stick's side.
    stick_arm: usize,
    /// That hand's turn from its wheel grip to palm down on a knob, figure space.
    knob: Quat,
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
    /// The driver's `CSigIncarShake` vectors now.
    shake: [Vec3; 5],
    /// What is drawn of the driver and of the co-driver; `None` before the first [`Crew::apply`].
    shown: [Option<Drawn>; 2],
    time: f64,
    frames: usize,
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
        let nodes = car_nodes(data, car)?;
        let seat = |name: &str| nodes.get(name).map(|m| m.w_axis.truncate()).ok_or_else(|| format!("{car}: no {name}"));
        let seats = [seat("D_driver_use")?, seat("D_codriver_use")?];
        let wheel = nodes.get("i_steeringwheel").copied();
        let mut assets = Assets::new(data, stage);
        let mut models = Vec::new();
        let mut people = Vec::new();
        for (&(label, bytes), seat) in FIGURES.iter().zip(seats) {
            let glb = figures::read(label, bytes, &mut models, &mut assets, |_| Some(Lod::Always))?;
            for vertex in models[glb.model].meshes.iter_mut().flat_map(|mesh| &mut mesh.template.vertices) {
                vertex.specular = [0.0, cabin::INTERIOR, 1.0 - CABIN_SKY];
            }
            let rest = glb.rest_world();
            let bones = Bones::find(&glb.skeleton, &rest).map_err(|e| format!("{label}: {e}"))?;
            let parents: Vec<Option<usize>> = glb.skeleton.nodes.iter().map(|n| n.parent).collect();
            // The arms' nodes: the forearms and what hangs from them (a parent comes before its children).
            let mut arms = vec![false; parents.len()];
            for node in 0..parents.len() {
                arms[node] = bones.arms.iter().any(|arm| arm.lower == node) || parents[node].is_some_and(|p| arms[p]);
            }
            let mut parts = Vec::new();
            for (k, mesh) in models[glb.model].meshes.iter().enumerate() {
                for kept in [false, true] {
                    if let Some((vertices, indices, draws)) = faces(mesh, &arms, kept) {
                        parts.push(Part { mesh: k, arms: kept, vertices, indices, draws, slot: None });
                    }
                }
            }
            people.push(Person {
                model: glb.model,
                placement: Mat4::from_translation(seat),
                bones,
                parents,
                rest,
                parts,
            });
        }
        let rig = rig(&mut people[0], &nodes, wheel);
        let crew = Crew {
            models,
            people,
            ring: Ring::new(rig.spots.gear.is_some()),
            rig,
            wheel,
            steer: 0.0,
            shake: [Vec3::ZERO; 5],
            shown: [None; 2],
            time: 0.0,
            frames: 0,
        };
        let meshes: Vec<Mesh> =
            (0..crew.people.len()).flat_map(|i| crew.meshes(i, Mat4::IDENTITY, |_| true)).flatten().collect();
        stage.meshes.extend(meshes);
        stage.meshes.sort_by_key(|mesh| mesh.layer);
        stage.textures.extend(std::mem::take(&mut assets.textures));
        Ok(crew)
    }

    /// Finds the crew's meshes in `stage` by their first-frame vertices.
    pub fn locate(&mut self, stage: &Stage) {
        let mut taken = vec![false; stage.meshes.len()];
        for i in 0..self.people.len() {
            let meshes = self.meshes(i, Mat4::IDENTITY, |_| true);
            for (part, mesh) in self.people[i].parts.iter_mut().zip(meshes) {
                part.slot = stage.meshes.iter().enumerate().position(|(k, m)| !taken[k] && Some(m) == mesh.as_ref());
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
        self.shake = [Vec3::ZERO; 5];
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
        let hands = self.grips(0.0);
        let r = [0, 1].map(|k| {
            let arm = person.bones.arms[k];
            let shoulder = at(&person.rest[arm.upper]);
            (shoulder.distance(at(&person.rest[arm.hand])), shoulder.distance(at(&hands[k])))
        });
        let arm = person.bones.arms[0];
        (r, arm.upper_length + arm.lower_length)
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

    /// One frame ending at `end` seconds.
    pub fn step(&mut self, end: f64, sample: &Sample) {
        let dt = ((end - self.time) as f32).max(SUBSTEP);
        self.time = end;
        if sample.hold <= 0.0 {
            let [_, _, handbrake, _, steer, ..] = sample.control;
            let flags = sample.control[5].to_bits();
            self.steer = steer;
            self.ring.on_control(handbrake, flags & 3 != 0);
        }
        self.ring.advance(dt, |m| self.rig.settings.length(m));
        self.shake = sample.shake;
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
        for (i, person) in self.people.iter().enumerate() {
            if Some(shown[i]) != self.shown[i] {
                for part in &person.parts {
                    if let Some(slot) = part.slot {
                        renderer.set_visible(slot, part.shown(shown[i]));
                    }
                }
            }
            if shown[i] == Drawn::Hidden {
                continue;
            }
            for (mesh, part) in self.meshes(i, body, |part| part.shown(shown[i])).iter().zip(&person.parts) {
                if let (Some(mesh), Some(slot)) = (mesh, part.slot) {
                    renderer.set_vertices(slot, &mesh.vertices, mesh.bounds);
                }
            }
        }
        self.shown = shown.map(Some);
    }

    /// Person `i`'s parts that are `shown`, posed now and placed by `body`; `None` for the others. Only the shown
    /// parts' vertices are skinned.
    fn meshes(&self, i: usize, body: Mat4, shown: impl Fn(&Part) -> bool) -> Vec<Option<Mesh>> {
        let person = &self.people[i];
        let model = &self.models[person.model];
        let world = self.pose(i);
        let placement = body * person.placement;
        let seen = body.transform_vector3(CABIN_SEEN).normalize_or_zero() * CABIN_SKY;
        let mut skins: Vec<Option<(Vec<Mat4>, Mat4)>> = model.meshes.iter().map(|_| None).collect();
        let parts = person.parts.iter().map(|part| {
            shown(part).then(|| {
                let mesh = &model.meshes[part.mesh];
                let (palette, rigid) = skins[part.mesh].get_or_insert_with(|| {
                    (mesh.skin.palette(&world, placement), super::anim::rigid(mesh.node, &world, placement))
                });
                let vertices: Vec<_> = part
                    .vertices
                    .iter()
                    .map(|&k| {
                        let k = k as usize;
                        let mut vertex = mesh.template.vertices[k];
                        if let (Some(&p), Some(&n), Some(w)) =
                            (mesh.positions.get(k), mesh.normals.get(k), mesh.weights.get(k))
                        {
                            let (p, n) = super::anim::skin_vertex(palette, *rigid, w, p, n);
                            vertex.position = p.to_array();
                            vertex.normal = n.to_array();
                        }
                        cabin::with_seen(vertex, seen)
                    })
                    .collect();
                let t = &mesh.template;
                Mesh {
                    layer: t.layer,
                    anchor: t.anchor,
                    bounds: crate::renderer::mesh_bounds(&vertices),
                    cell: t.cell,
                    indices: part.indices.clone(),
                    draws: part.draws.clone(),
                    vertices,
                    sun_cascades: t.sun_cascades,
                }
            })
        });
        parts.collect()
    }

    /// The driver's hands on the car's wheel turned by `angle` (clamped to [`GRIP_LIMIT`]), figure space.
    fn grips(&self, angle: f32) -> [Mat4; 2] {
        let person = &self.people[0];
        let turn = self.rig.wheel_axis
            * Mat4::from_rotation_z(angle.clamp(-GRIP_LIMIT, GRIP_LIMIT))
            * self.rig.wheel_axis.inverse();
        person.bones.arms.map(|arm| turn * self.rig.to_wheel * person.rest[arm.hand])
    }

    /// Person `i`'s node matrices now, figure space: the rest, the shake's lean, the head, the hands and the arm IK.
    fn pose(&self, i: usize) -> Vec<Mat4> {
        let person = &self.people[i];
        let bones = person.bones;
        let mut world = person.rest.clone();
        for (&(node, from, to), &by) in bones.leaning.iter().zip(&self.shake) {
            let dir = person.rest[to].w_axis.truncate() - person.rest[from].w_axis.truncate();
            let turned = lean(dir, by);
            turn_about(&person.parents, &mut world, node, turned);
        }
        if i == 1 {
            let up = glance(self.time);
            turn_about(&person.parents, &mut world, bones.neck, Quat::from_rotation_x(up * 0.35));
            turn_about(&person.parents, &mut world, bones.head, Quat::from_rotation_x(up * 0.65));
            return world;
        }
        let look = LOOK * self.steer.clamp(-1.0, 1.0);
        turn_about(&person.parents, &mut world, bones.head, Quat::from_rotation_y(look));
        let angle = crew::wheel_angle(self.steer, self.rig.settings.max_steer);
        let mut hands = self.grips(angle);
        if let Some((entry, t)) = self.ring.playing() {
            let k = self.rig.stick_arm;
            if let Some(hand) = self.moving_hand(entry, t, hands[k]) {
                hands[k] = hand;
            }
        }
        for (arm, hand) in bones.arms.iter().zip(hands) {
            let pole = world[arm.lower].w_axis.truncate();
            reach(&person.parents, &mut world, arm, hand, pole);
        }
        world
    }

    /// The stick hand during `entry` at curve parameter `t`, from `grip` (its place on the wheel now).
    fn moving_hand(&self, entry: Entry, t: f32, grip: Mat4) -> Option<Mat4> {
        let spots = self.rig.spots;
        let wheel = grip.w_axis.truncate();
        let knob_turn = |w: f32| {
            let (_, rotation, _) = grip.to_scale_rotation_translation();
            Quat::slerp(rotation, self.rig.knob * rotation, w)
        };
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
        let at = crew::hermite(from, m0, to, m1, t);
        Some(Mat4::from_rotation_translation(knob_turn(w0 + (w1 - w0) * t), at))
    }
}

/// The co-driver's look up from the book, 0 (reading) to 1 (at the road): up for about 1.3 s in every 5 to 9 s, as a
/// smooth bump (ours; seeded by nothing, the same every run).
pub fn glance(time: f64) -> f32 {
    const CYCLE: [f64; 4] = [6.1, 8.7, 5.2, 7.4];
    let total: f64 = CYCLE.iter().sum();
    let mut t = time.rem_euclid(total);
    let mut k = 0;
    while t >= CYCLE[k] {
        t -= CYCLE[k];
        k += 1;
    }
    let up = if k % 2 == 1 { 1.8 } else { 1.2 };
    let (start, rise) = (CYCLE[k] - up - 0.6, 0.35);
    let s = ((t - start) / rise).min((start + up - t) / rise).clamp(0.0, 1.0);
    (s * s * (3.0 - 2.0 * s)) as f32
}

/// The turn that leans a bone pointing along `dir` by the shake vector `shake` as the 1.02 driver's (`Unk23000`): the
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

/// Turns node `node` by `q` about its own place, its descendants with it.
fn turn_about(parents: &[Option<usize>], world: &mut [Mat4], node: usize, q: Quat) {
    let at = world[node].w_axis.truncate();
    let turned = Mat4::from_translation(at) * Mat4::from_quat(q) * Mat4::from_translation(-at) * world[node];
    crew::edit(parents, world, &[(node, turned)]);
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
    let (_, rotation, _) = hand.to_scale_rotation_translation();
    let placed = Mat4::from_rotation_translation(rotation, shoulder + to);
    crew::edit(parents, world, &[(arm.hand, placed)]);
}

/// The driver's rig from the car's nodes (`nodes`, model space) and wheel: his slide onto the wheel (which moves his
/// placement), the move spots, the stick's hand and its knob turn.
fn rig(driver: &mut Person, nodes: &HashMap<String, Mat4>, wheel: Option<Mat4>) -> Rig {
    let seat = driver.placement.w_axis.truncate();
    let nominal = nominal_wheel();
    // The car's wheel in the driver's frame before he slides; without one, the nominal wheel.
    let car_wheel = wheel.map_or(nominal, |w| Mat4::from_translation(-seat) * upright(w));
    let at = |m: &Mat4| m.w_axis.truncate();
    // His hands where the car's wheel puts them, against where they are at rest: he slides part of the way.
    let to_wheel = car_wheel * nominal.inverse();
    let gap = driver.bones.arms.iter().map(|arm| at(&(to_wheel * driver.rest[arm.hand])) - at(&driver.rest[arm.hand]));
    let gap = gap.sum::<Vec3>() / 2.0;
    let slide = (gap * Vec3::new(0.5, 0.8, 0.8)).clamp_length_max(SLIDE);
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
    let palm = palm_of(driver, arm.hand).unwrap_or(Vec3::NEG_Y);
    let fingers = (at(&driver.rest[arm.lower]) - hand).normalize_or(Vec3::Z) * -1.0;
    let down = Quat::from_rotation_arc(palm, Vec3::NEG_Y);
    let f = down * fingers;
    let ahead = Quat::from_rotation_arc(Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z), Vec3::NEG_Z);
    Rig {
        settings: Settings::ours(),
        to_wheel: shift * to_wheel,
        wheel_axis: Mat4::from_translation(-seat - slide) * wheel.unwrap_or(Mat4::from_translation(seat) * nominal),
        spots,
        stick_arm,
        knob: ahead * down,
    }
}

/// The palm's direction of the hand node `hand` at rest: from the hand towards its fingers' last joints, across the
/// fingers' line (the fingers are curled round the rim).
fn palm_of(person: &Person, hand: usize) -> Option<Vec3> {
    let at = |i: usize| person.rest[i].w_axis.truncate();
    let children: Vec<usize> = (0..person.parents.len()).filter(|&i| person.parents[i] == Some(hand)).collect();
    let base = at(hand);
    let tips: Vec<Vec3> = (0..person.parents.len())
        .filter(|&i| person.parents[i].is_some_and(|p| person.parents[p].is_some_and(|q| children.contains(&q))))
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

/// The car `.sgc`'s nodes and meshes by name, as model-space matrices (`sgc::chained_worlds`).
fn car_nodes(data: &Data, car: &str) -> Result<HashMap<String, Mat4>, String> {
    let path = crate::playback::model_path(data, car)?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let model = sgc::parse(&bytes).map_err(|e| format!("{}: {e:?}", path.display()))?;
    let chained = sgc::chained_worlds(&model);
    Ok(model
        .iter()
        .filter_map(|e| match e {
            sgc::Element::Mesh(m) => Some(&m.node),
            sgc::Element::Node(n) => Some(n),
            _ => None,
        })
        .map(|n| (n.name.clone(), affine(chained.get(&n.id).copied().unwrap_or(n.world))))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn the_codriver_reads_most_of_the_time_and_looks_up_now_and_then() {
        let samples: Vec<f32> = (0..2740).map(|k| glance(k as f64 * 0.01)).collect();
        let up = samples.iter().filter(|&&s| s > 0.5).count() as f32 / samples.len() as f32;
        assert!((0.12..0.35).contains(&up), "{up}");
        assert!(samples.windows(2).all(|w| (w[0] - w[1]).abs() < 0.1), "smooth");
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
