//! Plays a recorded drive back on a car in a stage (`viewer --drive`). The body and the four tyres follow the poses
//! in an `rbr-recording` file, and the chase camera follows the body.
//!
//! Frames: the physics is z-up and the stage y-up, with `stage = (x, z, y)` of the physics (the start check in
//! `rbr-recording`'s drive test). The car model has its front at `-z` and its up at `+y`. [`model_to_body`] maps it to the
//! physics body frame, whose front is `-Y` and up `+Z` (`rbr_recording::pose`), and keeps `+X`. The stage swap is a
//! mirror and the pose a rotation, so `model_to_body` must mirror too: the model to the stage is then a proper
//! rotation, as [`crate::coords::car_to_stage`] is, and the outer faces stay the front faces. A proper `model_to_body`
//! turned the car inside out: back-face culling dropped the outside and showed the black interior (render-m10).
//! So the model's `+X`, its left (the `l` tyres), is body `+X`, where wheels 0 and 2 are mounted.
//!
//! The car's rigid offset to the model is the mean over the four wheels of their tyre centre (`WheelPose::centre`, the
//! car-frame hub moved by the tyre's `HubOffset`) less `model_to_body(node)`, so the body meshes sit where the wheels
//! are; its height is the physics' own (the car's `Body::root`, where the original draws the model) when the drive has it, as the
//! models' wheel nodes are at one ride height and the cars stand 3 to 5 cm higher on gravel. Each wheel sits at its
//! model node at rest, at its tyre centre's height, and moves from there as the centre moves (travel, steering):
//! NGP's track and wheelbase differ from the models' by up to 14 cm (issue #26: the 208 Rally4's tyres 4-5 cm out of
//! their arches, the Escort Mk II's 11-14 cm in), so the model's arches, not the physics, set where a wheel is drawn.
//! The roll turns each wheel about the model's lateral axis, so that a positive roll rolls the top of the
//! tyre forward: the recorded roll grows at about 2.2 rad per metre of forward travel (`rbr-recording` notes).

use crate::camera::{FreeFly, Lens};
use crate::camera_prefs::Cockpit;
use crate::coords::{door_swing, physics_to_stage, HINGE_DEFAULT_ANGLE};
use crate::damage::{self, Cracks, MeshDamage, Zones};
use crate::damage_parts::Detach;
use crate::game_camera::Follow;
use crate::head::Head;
use crate::lights::{self, Inputs, LampPoint, Lamps};
use crate::recovery::{car::Shape, Staged};
use crate::renderer::{mesh_bounds, Renderer};
use crate::stage::{Bounds, Mesh, Stage, Vertex};
use crate::stage_probe::StageProbe;
use crate::views::{CarView, Mount, Mounts};
use glam::{Mat4, Quat, Vec3};
use rbr_formats::data::Data;
use rbr_recording::clock::StepClock;
use rbr_recording::detach::{self, DoorAngle, PartPose};
use rbr_recording::pose::CarPose;
use rbr_recording::WHEELS;
use std::cell::Cell;

mod drive;
mod frames;
mod lead;

pub use drive::{Drive, Sample, CAMERA_SHAKE};
pub(crate) use frames::model_path;
pub use frames::{car_to_stage, root_to_stage};
use frames::{model_to_body, physics_pose, rest_places, tyre_nodes, wheel_to_body, WHEEL_ROLL_AXIS};

/// The fallback chase before the game's has followed a frame, and the viewer's chase view at the start: the eye is
/// this far behind and above the body, and it looks at the body's middle. Ours.
pub const CHASE_DISTANCE: f32 = 6.0;
pub const CHASE_HEIGHT: f32 = 2.5;
pub const CHASE_TARGET_HEIGHT: f32 = 0.5;
/// The chase camera's default horizontal field of view, degrees. Ours; `--chase-fov` sets it ([`Playback::chase_fov`]),
/// and the `--fov` setting (the in-car views') does not change it.
pub const CHASE_FOV_DEGREES: f32 = 65.0;

/// Lowest and highest elevation of the chase eye above the target, radians.
const LOOK_PITCH_MIN: f32 = -0.1;
const LOOK_PITCH_MAX: f32 = 1.4;
/// Nearest and farthest chase eye, as a factor of the default distance.
const LOOK_ZOOM_MIN: f32 = 0.3;
const LOOK_ZOOM_MAX: f32 = 8.0;

/// How the viewer has turned the chase camera around the car: `yaw` about world up (positive towards +x, as
/// [`FreeFly`]), `pitch` up, `zoom` times the default distance. The default is the plain chase view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChaseLook {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for ChaseLook {
    fn default() -> ChaseLook {
        ChaseLook { yaw: 0.0, pitch: 0.0, zoom: 1.0 }
    }
}

impl ChaseLook {
    /// Turns the view by mouse deltas, radians.
    pub fn turn(&mut self, yaw_delta: f32, pitch_delta: f32) {
        self.yaw += yaw_delta;
        self.pitch += pitch_delta;
    }

    /// Multiplies the distance by `factor`, within the limits.
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(LOOK_ZOOM_MIN, LOOK_ZOOM_MAX);
    }

    /// `offset` (the eye from the target) turned by the yaw, raised by the pitch within the elevation limits, and
    /// scaled by the zoom.
    fn apply(&self, offset: Vec3) -> Vec3 {
        let distance = offset.length() * self.zoom;
        let heading = offset.x.atan2(offset.z) + self.yaw;
        let elevation = ((offset.y / offset.length()).asin() + self.pitch).clamp(LOOK_PITCH_MIN, LOOK_PITCH_MAX);
        let (sin_heading, cos_heading) = heading.sin_cos();
        let (sin_elevation, cos_elevation) = elevation.sin_cos();
        Vec3::new(sin_heading * cos_elevation, sin_elevation, cos_heading * cos_elevation) * distance
    }
}

/// A drawn car mesh and what moves it.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    /// Its index in the stage's meshes.
    stage: usize,
    /// The model-space vertices as loaded.
    rest: Vec<Vertex>,
    /// The tyre this mesh is, or whose brake disc it is, with its hub: the tyre's model-space rest place, the pivot of
    /// the roll (a disc does not roll). (The mesh's own box centre is 0.07 m off it, which would give a 0.2 m narrower
    /// track than the anchors.) `None` for the body.
    wheel: Option<(usize, Vec3)>,
    /// In the interior set ([`Playback::add_interior`]), drawn instead of the exterior in the in-car views.
    interior: bool,
    /// What damage does to it.
    effect: MeshDamage,
    /// The detachable part it is ([`detach::PARTS`]), placed by its body once detached ([`Playback::set_detached`]).
    detach: Option<usize>,
    /// Per vertex, its offset and scrape alpha under the current zones; empty when undamaged.
    damage: Vec<(Vec3, u8)>,
    /// A model-space motion before the pose (the wipers, [`Playback::set_motion`]).
    motion: Mat4,
    /// The renderer holds its model-space vertices with the current damage ([`Renderer::set_car_vertices`]; the
    /// playback is drawn by one renderer).
    in_car: Cell<bool>,
    /// The renderer places them by a matrix of their own rather than the body ([`Renderer::set_part_matrix`]).
    own: Cell<bool>,
    /// For a tyre, its box about its hub as it rolls ([`round_bounds`]), with the vertices the renderer holds.
    round: Cell<Option<Bounds>>,
}

impl Part {
    fn new(stage: usize, mesh: &Mesh, effect: &MeshDamage, wheel: Option<(usize, Vec3)>, interior: bool) -> Part {
        let detach = effect.detach.map(|k| k as usize);
        Part {
            stage,
            rest: mesh.vertices.clone(),
            wheel,
            interior,
            effect: effect.clone(),
            detach,
            damage: Vec::new(),
            motion: Mat4::IDENTITY,
            in_car: Cell::new(false),
            own: Cell::new(false),
            round: Cell::new(None),
        }
    }

    /// Its vertices, dented and scraped, placed by `matrix`.
    fn placed(&self, matrix: Mat4) -> Vec<Vertex> {
        placed(&self.rest, &self.damage, matrix)
    }

    /// Gives it to `renderer` in the car's model space, once and again when its damage changes, placed there on the GPU
    /// by the body (`matrix` `None`) or by `matrix`; a car has some 200,000 vertices, which took milliseconds a frame
    /// to place and give. A rolling tyre's `matrix` is its `hub` placement after the roll about it: its box is
    /// [`round_bounds`] placed by `hub`, as tight as its placed vertices' (its rest box rolled grew by up to 40%, and
    /// with it the car's, which fits the car's shadow map). `matrix` back where the renderer has no slot left for one:
    /// the part is placed here.
    fn give(&self, renderer: &mut Renderer, matrix: Option<Mat4>, hub: Option<Mat4>) -> Option<Mat4> {
        if !self.in_car.replace(true) {
            let vertices = self.placed(Mat4::IDENTITY);
            let centre = self.wheel.filter(|_| self.effect.wheel.is_some()).map(|(_, centre)| centre);
            self.round.set(centre.and_then(|centre| round_bounds(&vertices, centre)));
            renderer.set_car_vertices(self.stage, &vertices, mesh_bounds(&vertices));
        }
        if matrix.is_some() || self.own.get() {
            let bounds = hub.zip(self.round.get());
            if !renderer.set_part_matrix(self.stage, matrix, bounds) {
                self.own.set(false);
                self.in_car.set(false);
                return matrix;
            }
            self.own.set(matrix.is_some());
        }
        None
    }
}

/// The box of a tyre's model-space `vertices` that holds them however they roll about the axle through `centre`
/// ([`WHEEL_ROLL_AXIS`], a model axis), in the hub's frame (`centre` at its origin); `None` for no vertices.
fn round_bounds(vertices: &[Vertex], centre: Vec3) -> Option<Bounds> {
    let axis = WHEEL_ROLL_AXIS.abs();
    let (mut low, mut high, mut radius) = (f32::MAX, f32::MIN, 0.0f32);
    for v in vertices {
        let p = Vec3::from(v.position) - centre;
        let along = p.dot(axis);
        (low, high, radius) = (low.min(along), high.max(along), radius.max((p - axis * along).length()));
    }
    (low <= high).then(|| Bounds {
        center: axis * (low + high) * 0.5,
        half_extent: axis * (high - low) * 0.5 + (Vec3::ONE - axis) * radius,
    })
}

/// `rest`, dented and scraped by `damage` (per vertex, none when empty), placed by `matrix` ([`Part::placed`]).
fn placed(rest: &[Vertex], damage: &[(Vec3, u8)], matrix: Mat4) -> Vec<Vertex> {
    rest.iter()
        .enumerate()
        .map(|(i, v)| {
            let (offset, scrape) = damage.get(i).copied().unwrap_or((Vec3::ZERO, v.color[3]));
            Vertex {
                position: matrix.transform_point3(Vec3::from(v.position) + offset).to_array(),
                normal: matrix.transform_vector3(Vec3::from(v.normal)).to_array(),
                color: [v.color[0], v.color[1], v.color[2], scrape],
                ..crate::car::cabin::turned(v, matrix)
            }
        })
        .collect()
}

/// The detachable parts that are side doors: [`detach::PARTS`] 0 and 1, hung by their hinge angles while
/// attached ([`Playback::set_door_angles`]).
const DOORS: usize = 2;

/// The playback clock, the drive and the car's parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Playback {
    drive: Drive,
    parts: Vec<Part>,
    /// Model-to-body offset of the body meshes (see the module docs).
    offset: Vec3,
    /// Per wheel, what moves its physics tyre centre to its drawn place at rest (body frame; see the module docs).
    wheel_shift: [Vec3; WHEELS],
    /// Per wheel, its drawn place at rest less its model node on the body (body frame): the ride height.
    wheel_ride: [Vec3; WHEELS],
    /// Drive time at the viewer's start, seconds from the first frame.
    clock: f64,
    /// Whether the clock stands still.
    pub paused: bool,
    /// Drive seconds per real second.
    pub rate: f64,
    /// The interior set is drawn instead of the exterior (the cockpit view, `crate::views`).
    pub interior: bool,
    /// The damage zones the parts are dented for ([`Playback::set_damage`]).
    zones: Zones,
    /// The window cracks the car has taken ([`Playback::on_damage`]).
    cracks: Cracks,
    /// The lamps' records and points ([`Playback::set_lamp_points`]).
    lamp_points: Vec<LampPoint>,
    /// The gear is reverse. The live mode sets it from the HUD; a recording has no gear, so it stays off there.
    pub reverse: bool,
    /// The game's lamps by the frame they changed at ([`Playback::set_lamps`]); empty for a recording.
    lamps: std::collections::BTreeMap<usize, Lamps>,
    /// The headlight key's setting (ours; the viewer starts it at [`lights::Headlights::at_start`]).
    pub headlights: lights::Headlights,
    /// Per detachable part ([`detach::PARTS`]), its placement once the physics has detached it.
    detached: [Option<Detach>; detach::PARTS.len()],
    /// Per door (detachable parts 0 and 1), its hinge angle while attached (`DOR1`, [`Playback::set_door_angles`]):
    /// the doors hang by this, at the rest angle until the physics unlatches them.
    door_angles: [f32; DOORS],
    /// The interior steering-wheel meshes ([`MeshDamage::steering`]) turn by this matrix, in model space (the
    /// wheel, `characters::incar::Crew::wheel_turn`).
    pub turn: Option<Mat4>,
    /// The steering wheel's meshes ([`MeshDamage::steering`]) are not drawn (ours, `viewer --hide-wheel`).
    pub hide_wheel: bool,
    /// The in-car views' choices ([`Playback::set_cockpit`]).
    cockpit: Cockpit,
    /// The game's chase camera, moved by [`Playback::follow_cameras`].
    game_chase: Follow,
    /// The chase's horizontal field of view, radians (ours: 1.02 fixes it).
    pub chase_fov: f32,
    /// The lock to the horizon of the views fixed to the car, moved by [`Playback::follow_cameras`].
    head: Head,
    /// The stage's collision mesh for the cameras' probes ([`Playback::set_probe`]).
    probe: Option<std::sync::Arc<StageProbe>>,
    /// The cockpit's mirrors' glass ([`Playback::set_mirrors`]).
    mirrors: Vec<crate::mirrors::Glass>,
    /// The car drawn at the physics' newest step ([`Playback::lead_to`]): the frame it moves on, the step and the pose.
    lead: Option<(usize, u32, CarPose)>,
    /// The car as a recovery's scene has it ([`Playback::stage_car`]).
    staged: Option<Staged>,
    /// Where the wheels are in the model, for the body's dirt ([`Renderer::set_car_wheels`]).
    wheels: crate::dirt::Wheels,
}

impl Playback {
    /// Matches the car's model meshes to the recording: the tyre nodes of the car's `.sgc` name the four wheels, and
    /// their drawn meshes, which the loader centres on the wheels' rest places; their brake discs move with them.
    /// `model` must be the car's meshes at the identity placement with what damage does to them (`Car::meshes` and
    /// `Car::damage`), and each must be in `stage` (the viewer adds them with `Car::add_to_stage`).
    pub fn load(
        data: &Data,
        car: &str,
        stage: &Stage,
        model: &[Mesh],
        damage: &[MeshDamage],
        drive: Drive,
    ) -> Result<Playback, String> {
        let rest = tyre_nodes(data, car)?;
        let mut parts: Vec<Part> = Vec::new();
        let mut found = [false; WHEELS];
        for (mesh, effect) in model.iter().zip(damage) {
            let stage_index = stage.meshes.iter().position(|m| m == mesh).ok_or("a car mesh is not in the stage")?;
            if let Some(k) = effect.wheel {
                found[k] = true;
            }
            let wheel = effect.wheel.or(effect.hub).map(|k| (k, rest[k]));
            parts.push(Part::new(stage_index, mesh, effect, wheel, false));
        }
        if found.contains(&false) {
            return Err(format!("the car {car} has no drawn mesh for every tyre"));
        }
        let (offset, places) = rest_places(std::array::from_fn(|k| drive.mean_centre(k)), rest, drive.root);
        let wheel_shift = std::array::from_fn(|k| places[k] - drive.mean_centre(k));
        let wheel_ride = std::array::from_fn(|k| places[k] - offset - model_to_body().transform_point3(rest[k]));
        let radius = parts
            .iter()
            .filter(|part| part.effect.wheel.is_some())
            .filter_map(|part| round_bounds(&part.rest, part.wheel?.1))
            .map(|bounds| bounds.half_extent.y)
            .fold(0.0, f32::max);
        let mut playback = Playback {
            wheels: crate::dirt::Wheels::of(rest, radius),
            drive,
            parts,
            offset,
            wheel_shift,
            wheel_ride,
            clock: 0.0,
            paused: false,
            rate: 1.0,
            interior: false,
            zones: [0.0; damage::ZONES],
            cracks: Cracks::default(),
            lamp_points: Vec::new(),
            reverse: false,
            lamps: Default::default(),
            headlights: lights::Headlights::Main,
            detached: [None; detach::PARTS.len()],
            door_angles: [HINGE_DEFAULT_ANGLE; DOORS],
            turn: None,
            hide_wheel: false,
            cockpit: Cockpit::default(),
            game_chase: Follow::new(crate::game_camera::Settings::default()),
            chase_fov: CHASE_FOV_DEGREES.to_radians(),
            head: Head::new(crate::head::DEFAULT_LOCK),
            probe: None,
            mirrors: Vec::new(),
            lead: None,
            staged: None,
        };
        playback.cracks = Cracks::new(playback.windows());
        Ok(playback)
    }

    /// The interior set's mirrors (`crate::mirrors::find`, marked in its meshes), drawn in the cockpit view.
    pub fn set_mirrors(&mut self, mirrors: Vec<crate::mirrors::Glass>) {
        self.mirrors = mirrors;
    }

    /// Sets the mirrors for the driver's `eye`, in the car's model space (`crate::mirrors::Glass::aim`).
    pub fn aim_mirrors(&mut self, eye: Vec3) {
        self.mirrors.iter_mut().for_each(|glass| glass.aim(eye));
    }

    /// The stage indices of the car's meshes, outside and inside ([`Renderer::set_car`]).
    pub fn car_meshes(&self) -> Vec<usize> {
        self.parts.iter().map(|part| part.stage).collect()
    }

    /// Adds the car's interior set (`car::load` of `Set::Interior` at the identity placement, each mesh in `stage`, with its
    /// deformation) as body parts shown when [`Playback::interior`] is set.
    pub fn add_interior(&mut self, stage: &Stage, interior: &[Mesh], damage: &[MeshDamage]) -> Result<(), String> {
        for (mesh, effect) in interior.iter().zip(damage) {
            let stage_index =
                stage.meshes.iter().position(|m| m == mesh).ok_or("an interior mesh is not in the stage")?;
            self.parts.push(Part::new(stage_index, mesh, effect, None, true));
        }
        self.cracks = Cracks::new(self.windows());
        Ok(())
    }

    /// The textures the interior set draws with ([`Playback::add_interior`]), in `stage`.
    pub fn interior_textures(&self, stage: &Stage) -> std::collections::BTreeSet<crate::stage::TextureRef> {
        let parts = self.parts.iter().filter(|part| part.interior);
        let draws = parts.flat_map(|part| &stage.meshes[part.stage].draws);
        draws.flat_map(|draw| draw.state.textures.into_iter().flatten()).collect()
    }

    /// Sets the car's lamps (`car::Car::lamp_points`), which light the stage as they switch.
    pub fn set_lamp_points(&mut self, points: Vec<LampPoint>) {
        self.lamp_points = points;
    }

    /// The lamps' inputs in frame `index`: its brake pedal value, the gear, and the game's lamps from the live process.
    fn inputs(&self, index: usize) -> Inputs {
        let game = self.lamps.range(..=index).next_back().map(|(_, lamps)| *lamps);
        Inputs { brake: self.drive.samples[index].brake_lamp, reverse: self.reverse, game, headlights: self.headlights }
    }

    /// The game's lamps of a recording, by step (a replay's lights events, [`crate::particles::recorded_lamps`]):
    /// each from the first frame with its step on.
    pub fn set_recorded_lamps(&mut self, lamps: &std::collections::BTreeMap<u32, Lamps>) {
        for (index, sample) in self.drive.samples.iter().enumerate() {
            if let Some(&l) = lamps.range(..=sample.step).next_back().map(|(_, l)| l) {
                if self.lamps.range(..=index).next_back().map(|(_, l)| *l) != Some(l) {
                    self.lamps.insert(index, l);
                }
            }
        }
    }

    /// The game's lamps from the current frame on (the live process's lights event), until the next change.
    pub fn set_lamps(&mut self, lamps: Lamps) {
        let index = self.index();
        self.lamps.split_off(&(index + 1));
        if self.lamps.range(..=index).next_back().map(|(_, l)| *l) != Some(lamps) {
            self.lamps.insert(index, lamps);
        }
    }

    /// The parts of the interior set (or the exterior one) whose rest box centre is within 5 mm of `centre`, model
    /// space (the wipers, `crate::glass`).
    pub fn parts_at(&self, centre: Vec3, interior: bool) -> Vec<usize> {
        let box_centre = |part: &Part| {
            let (lo, hi) = part.rest.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| {
                let p = Vec3::from(v.position);
                (lo.min(p), hi.max(p))
            });
            (lo + hi) * 0.5
        };
        (0..self.parts.len())
            .filter(|&i| self.parts[i].interior == interior && box_centre(&self.parts[i]).distance(centre) < 0.005)
            .collect()
    }

    /// Moves part `part` ([`Playback::parts_at`]) by `motion`, model space, before its pose.
    pub fn set_motion(&mut self, part: usize, motion: Mat4) {
        if let Some(part) = self.parts.get_mut(part) {
            part.motion = motion;
        }
    }

    /// Moves the interior parts of needle `needle` ([`MeshDamage::needle`]) by `motion`, model space, before their pose.
    pub fn set_needle_motion(&mut self, needle: usize, motion: Mat4) {
        for part in self.parts.iter_mut().filter(|p| p.interior && p.effect.needle == Some(needle)) {
            part.motion = motion;
        }
    }

    /// The windows that have crack overlays.
    fn windows(&self) -> [bool; damage::WINDOWS.len()] {
        let mut present = [false; damage::WINDOWS.len()];
        for crack in self.parts.iter().filter_map(|p| p.effect.crack) {
            present[crack.window] = true;
        }
        present
    }

    /// A `CSigCarDamage` event: its code and functor index crack a window ([`Cracks::on_damage`]).
    pub fn on_damage(&mut self, code: u32, index: u32) {
        self.cracks.on_damage(code, index);
    }

    /// Places the detached parts at their bodies' poses in the live step's record (`DET1`, [`detach`]). A part is
    /// detached from the first record that lists it, its mesh at the car's placement there (a door at its hung
    /// placement, [`Playback::door_placement`]), and then follows its body. A part the record leaves out (its body
    /// asleep) keeps its last placement.
    pub fn set_detached(&mut self, poses: &[PartPose]) {
        let attached = self.body();
        let hung = [self.door_placement(0), self.door_placement(1)];
        for pose in poses {
            let Some(slot) = self.detached.get_mut(pose.part as usize) else {
                continue;
            };
            let orientation = Quat::from_array(pose.orientation);
            let body = physics_to_stage() * Mat4::from_rotation_translation(orientation, Vec3::from(pose.position));
            let placed = match pose.part as usize {
                k if k < DOORS => hung[k],
                _ => attached,
            };
            slot.get_or_insert_with(|| Detach::start(body, placed)).follow(body);
        }
    }

    /// Hangs the attached doors by their hinge angles in the live step's record (`DOR1`, [`detach`]): door `part`
    /// turns about its hinge by the angle. A door the record leaves out (detached) keeps its last angle, but the
    /// detached placement draws it once it detaches ([`Playback::set_detached`]).
    pub fn set_door_angles(&mut self, angles: &[DoorAngle]) {
        for angle in angles {
            if let Some(slot) = self.door_angles.get_mut(angle.part as usize) {
                *slot = angle.angle;
            }
        }
    }

    /// A door's placement while attached: the body placement hung by its hinge angle ([`door_swing`]). At the rest
    /// angle this is the body placement, which [`Detach::start`] takes over once the door detaches.
    fn door_placement(&self, door: usize) -> Mat4 {
        let body = self.body();
        let angle = self.door_angles.get(door).copied().unwrap_or(HINGE_DEFAULT_ANGLE);
        self.parts
            .iter()
            .filter(|part| part.detach == Some(door))
            .find_map(|part| part.effect.hinge)
            .map_or(body, |(hinge, side)| body * door_swing(hinge, side, angle))
    }

    /// A door panel's placement while attached and hung open: its swing about the hinge ([`door_swing`]) after
    /// the body placement, or `None` while it hangs at the rest angle (then the body placement draws it, as
    /// before). Detached doors are drawn by their bodies instead ([`Playback::set_detached`]).
    fn door_matrix(&self, body: Mat4, part: &Part) -> Option<Mat4> {
        let (hinge, side) = part.effect.hinge?;
        let door = part.detach.filter(|&k| k < DOORS)?;
        let swing = door_swing(hinge, side, self.door_angles[door]);
        (swing != Mat4::IDENTITY).then(|| body * swing)
    }

    /// Dents the damageable parts for the damage handler's `zones`. As `UpdateDeformation`, nothing is redone while
    /// the zones are unchanged.
    pub fn set_damage(&mut self, zones: &Zones) {
        if *zones == self.zones {
            return;
        }
        self.zones = *zones;
        for part in &mut self.parts {
            if let Some(dents) = &part.effect.dents {
                part.damage = dents.under(zones).into_iter().map(|(o, s)| (o, damage::scrape_byte(s))).collect();
                part.in_car.set(false);
            }
        }
    }

    /// The frame showing at the clock: the first whose end is after it.
    pub fn index(&self) -> usize {
        let i = self.drive.ends.partition_point(|&end| end <= self.clock);
        i.min(self.drive.samples.len() - 1)
    }

    /// Every frame of the drive.
    pub fn samples(&self) -> &[Sample] {
        &self.drive.samples
    }

    /// The current frame.
    pub fn sample(&self) -> &Sample {
        &self.drive.samples[self.index()]
    }

    /// Every frame with the drive time at its end, in order (the characters step through them).
    pub fn frames(&self) -> impl Iterator<Item = (f64, &Sample)> + '_ {
        self.drive.frames()
    }

    /// The frames that ended within `seconds` before the current one's end, and the current one, each with the drive
    /// time at its end (the HUD's trace, `crate::hud::telemetry`).
    pub fn recent(&self, seconds: f64) -> impl Iterator<Item = (f64, &Sample)> + '_ {
        let (ends, last) = (&self.drive.ends, self.index());
        let first = ends[..last].partition_point(|&end| end < ends[last] - seconds);
        ends[first..=last].iter().copied().zip(&self.drive.samples[first..=last])
    }

    /// What a step of the frames' counters is (the ghost's race time, the wipers' clock).
    pub fn step_clock(&self) -> StepClock {
        self.drive.clock
    }

    /// Drive time at the end of the current frame, seconds from the first frame's start.
    pub fn time(&self) -> f64 {
        self.drive.ends[self.index()]
    }

    /// The payload periods frame `index` stands for: its game frame's wall time in [`rbr_recording::STEP_SECONDS`].
    pub fn periods(&self, index: usize) -> u32 {
        self.drive.periods[index]
    }

    /// Drive time of the last frame's end, seconds.
    pub fn duration(&self) -> f64 {
        self.drive.ends.last().copied().unwrap_or(0.0)
    }

    /// Moves the clock on by `seconds` of real time, scaled by `rate`, unless paused.
    pub fn advance(&mut self, seconds: f64) {
        if !self.paused {
            self.clock = (self.clock + seconds * self.rate).clamp(0.0, self.duration());
        }
    }

    /// Pauses and moves `frames` frames on (negative: back).
    pub fn step(&mut self, frames: isize) {
        self.paused = true;
        let i = (self.index() as isize + frames).clamp(0, self.drive.samples.len() as isize - 1);
        self.clock = self.start_of(i as usize);
    }

    /// Pauses at the first frame whose step counter is at least `step`.
    pub fn seek_to_step(&mut self, step: u32) {
        self.paused = true;
        let i = self.drive.samples.partition_point(|s| s.step < step);
        self.clock = self.start_of(i.min(self.drive.samples.len() - 1));
    }

    /// Back to the first frame.
    pub fn restart(&mut self) {
        self.clock = 0.0;
    }

    /// Adds frames after the drive's last and shows the last (the live mode).
    pub fn push(&mut self, more: Drive) {
        self.drive.extend(more);
        self.clock = self.duration();
    }

    /// Starts over on `drive` (the live mode's restart) with the windows whole. The body's offset stays the one
    /// [`Playback::load`] found.
    pub fn reset(&mut self, drive: Drive) {
        self.drive = drive;
        self.clock = 0.0;
        self.cracks = Cracks::new(self.windows());
        self.detached = [None; detach::PARTS.len()];
        self.door_angles = [HINGE_DEFAULT_ANGLE; DOORS];
    }

    /// The drive time when frame `i` starts.
    fn start_of(&self, i: usize) -> f64 {
        if i == 0 {
            0.0
        } else {
            self.drive.ends[i - 1]
        }
    }

    /// Draws the current frame's car at the physics' `newest` step (live play: the step records' newest, see
    /// [`lead`]), or at the frame with `None`. It holds until the frame changes.
    pub fn lead_to(&mut self, newest: Option<u32>) {
        let index = self.index();
        let samples = &self.drive.samples;
        let now = (samples[index].step, samples[index].car);
        self.lead = newest.and_then(|newest| newest.checked_sub(now.0)).filter(|&steps| steps > 0).map(|steps| {
            let before = index.checked_sub(1).map(|i| (samples[i].step, samples[i].car));
            (index, now.0 + steps, lead::lead(before, now, steps, self.drive.clock.step))
        });
    }

    /// The current frame's lead ([`Playback::lead_to`]): its step and pose.
    fn led(&self) -> Option<(u32, CarPose)> {
        self.lead.filter(|&(index, ..)| index == self.index()).map(|(_, step, car)| (step, car))
    }

    /// Draws the car where a recovery's scene has it ([`crate::recovery`]) until the next call, over the physics' pose.
    pub fn stage_car(&mut self, staged: Option<Staged>) {
        self.staged = staged;
    }

    /// Where a recovery's scene has the car.
    pub fn staged(&self) -> Option<CarPose> {
        self.staged.map(|staged| staged.car)
    }

    /// The car's outside standing on its wheels, in the body's frame ([`crate::recovery::car::Shape`]), dented as it is
    /// now; `stage` holds its meshes' triangles.
    pub fn shape(&self, stage: &Stage) -> Shape {
        let body = self.model_to_car();
        let places: [Vec3; WHEELS] = std::array::from_fn(|k| {
            let node = self.parts.iter().find_map(|p| p.wheel.filter(|w| w.0 == k)).map_or(Vec3::ZERO, |w| w.1);
            body.transform_point3(node) + self.wheel_ride[k]
        });
        let shown = self.parts.iter().filter(|part| {
            let gone = part.detach.is_some_and(|k| self.detached[k].is_some());
            !(part.interior || gone || part.effect.crack.is_some())
        });
        let parts: Vec<_> = shown
            .map(|part| {
                let matrix = part.wheel.map_or(body, |(k, centre)| {
                    Mat4::from_translation(places[k]) * model_to_body() * Mat4::from_translation(-centre)
                });
                let tyre = part.wheel.filter(|_| part.effect.wheel.is_some()).map(|(k, _)| places[k].z);
                (&part.rest, &part.damage, &stage.meshes[part.stage].indices, matrix, tyre)
            })
            .collect();
        // Each part's triangles, and a tyre's height over its hub.
        let outside = crate::parallel::in_parallel(&parts, |(rest, damage, indices, matrix, tyre)| {
            let dent = |i: usize| damage.get(i).map_or(Vec3::ZERO, |d| d.0);
            let place = |(i, v): (usize, &Vertex)| matrix.transform_point3(Vec3::from(v.position) + dent(i));
            let points: Vec<Vec3> = rest.iter().enumerate().map(place).collect();
            let radius = tyre.map_or(0.0, |hub| points.iter().map(|p| p.z - hub).fold(0.0, f32::max));
            let at = |i: u32| points.get(i as usize).copied();
            let faces = indices.chunks_exact(3).filter_map(|t| Some([at(t[0])?, at(t[1])?, at(t[2])?]));
            (faces.collect::<Vec<_>>(), radius)
        });
        let radius = outside.iter().map(|part| part.1).fold(0.0, f32::max);
        Shape::new(outside.into_iter().flat_map(|part| part.0).collect(), places, radius)
    }

    /// The car's pose as drawn: a recovery's ([`Playback::stage_car`]), else the current frame's, at the physics'
    /// newest step in live play.
    pub fn car(&self) -> CarPose {
        if let Some(staged) = self.staged {
            return staged.car;
        }
        self.led().map_or(self.sample().car, |(_, car)| car)
    }

    /// The step the car is drawn at.
    pub fn shown_step(&self) -> u32 {
        self.led().map_or(self.sample().step, |(step, _)| step)
    }

    /// The body's position in stage space, m.
    pub fn position(&self) -> Vec3 {
        physics_to_stage().transform_point3(Vec3::from(self.car().position))
    }

    /// A camera `ahead` m in front of the body along its heading, `side` m to its right and `height` m above it,
    /// looking at the body's middle (ours: `--flyby`).
    pub fn flyby(&self, [ahead, side, height]: [f32; 3]) -> FreeFly {
        let position = self.position();
        let forward = physics_to_stage().transform_vector3(Vec3::from(self.car().forward()));
        let flat = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z);
        let eye = position + flat * ahead + flat.cross(Vec3::Y) * side + Vec3::Y * height;
        let target = position + Vec3::Y * CHASE_TARGET_HEIGHT;
        FreeFly::looking_along(eye, target - eye)
    }

    /// The chase camera behind the body, looking at its middle, turned around it by `look`.
    pub fn camera(&self, look: ChaseLook) -> FreeFly {
        self.camera_at(&self.car(), look)
    }

    /// The chase camera behind `car`, as [`Playback::camera`] but at another pose (the school demo's).
    pub fn camera_at(&self, car: &CarPose, look: ChaseLook) -> FreeFly {
        let position = physics_to_stage().transform_point3(Vec3::from(car.position));
        let forward = physics_to_stage().transform_vector3(Vec3::from(car.forward()));
        let target = position + Vec3::Y * CHASE_TARGET_HEIGHT;
        let offset = -forward * CHASE_DISTANCE + Vec3::Y * (CHASE_HEIGHT - CHASE_TARGET_HEIGHT);
        let eye = target + look.apply(offset);
        FreeFly::looking_along(eye, target - eye)
    }

    /// A camera fixed to the body: `mount` placed as the body meshes are, so it follows the pose with no lag and rolls
    /// with the car. `fov` is the horizontal field of view, radians.
    pub fn mounted(&self, mount: &Mount, fov: f32) -> Lens {
        self.mounted_at(mount, &self.car(), fov)
    }

    /// A camera fixed to the body at `car`'s pose, as [`Playback::mounted`] but at another pose (the school demo's).
    pub fn mounted_at(&self, mount: &Mount, car: &CarPose, fov: f32) -> Lens {
        let body = self.model_to_stage(car);
        Lens {
            eye: body.transform_point3(mount.eye),
            forward: body.transform_vector3(mount.target - mount.eye).normalize(),
            up: body.transform_vector3(mount.up),
            fov,
            near: mount.near,
        }
    }

    /// The camera of `view`: the chase (the game's, [`crate::game_camera`]) turned about its look point by `look`, at
    /// [`Playback::chase_fov`], or one of `mounts` at the horizontal field of view `fov`, radians, shaken in the view
    /// that takes the seat shake ([`Playback::shake`]), and turned by the head ([`crate::head`]).
    pub fn lens(&self, mounts: &Mounts, view: CarView, look: ChaseLook, fov: f32) -> Lens {
        // The look-back key turns the views fixed to the car about their eye, as it swings the chase (ours: 1.02 has
        // no such action, `game_camera`). The bonnet and bumper views also move their eye to the back of the car as
        // they turn, to look from behind it rather than at its own body.
        let turn = self.game_chase.look_back();
        let behind = |lens: Lens| Lens { forward: Quat::from_axis_angle(lens.up, turn) * lens.forward, ..lens };
        let aft = |mount: Mount| {
            let back = Vec3::Z * ((mounts.rear - mount.eye.z) * (1.0 - turn.cos()) * 0.5);
            Mount { eye: mount.eye + back, target: mount.target + back, ..mount }
        };
        match mounts.of(view) {
            Some(mount) if view.shakes() => behind(self.head.turned(self.mounted(&mount.shaken(self.shake()), fov))),
            Some(mount) if view == CarView::Bonnet => {
                let mount = aft(mount);
                let mut lens = self.mounted(&mount, fov);
                if let Some(probe) = &self.probe {
                    let swap = |v: Vec3| Vec3::new(v.x, v.z, v.y);
                    lens.eye = swap(crate::game_camera::bonnet_lift(probe, swap(lens.eye), mount.near));
                }
                behind(self.head.turned(lens))
            }
            Some(mount) => behind(self.head.turned(self.mounted(&aft(mount), fov))),
            None => match self.game_chase.lens() {
                Some(lens) => {
                    // The chase follows the frames; it moves on with the car drawn at the newest step.
                    let lead = Vec3::from(self.car().position) - Vec3::from(self.sample().car.position);
                    let lens = Lens { eye: lens.eye + physics_to_stage().transform_vector3(lead), ..lens };
                    let target = lens.eye + lens.forward;
                    let eye = target + look.apply(lens.eye - target);
                    Lens { eye, forward: (target - eye).normalize(), fov: self.chase_fov, ..lens }
                }
                None => self.camera(look).lens(self.chase_fov),
            },
        }
    }

    /// The camera of `view` at `car`'s pose, as [`Playback::lens`] but at another pose (the school demo's
    /// ride): one of `mounts`, shaken by the current frame in the view that takes it (the replay holds no shake
    /// samples) and turned by the head. The chase has no mount: the caller takes [`Playback::camera_at`].
    pub fn lens_at(&self, mounts: &Mounts, view: CarView, car: &CarPose, fov: f32) -> Lens {
        match mounts.of(view) {
            Some(mount) if view.shakes() => self.head.turned(self.mounted_at(&mount.shaken(self.shake()), car, fov)),
            Some(mount) if view == CarView::Bonnet => {
                let mut lens = self.mounted_at(&mount, car, fov);
                if let Some(probe) = &self.probe {
                    let swap = |v: Vec3| Vec3::new(v.x, v.z, v.y);
                    lens.eye = swap(crate::game_camera::bonnet_lift(probe, swap(lens.eye), mount.near));
                }
                self.head.turned(lens)
            }
            Some(mount) => self.head.turned(self.mounted_at(&mount, car, fov)),
            None => self.camera_at(car, ChaseLook::default()).lens(self.chase_fov),
        }
    }

    /// The chase's settings (`crate::game_camera::Settings`: ours, nudged per car).
    pub fn set_chase_settings(&mut self, settings: crate::game_camera::Settings) {
        self.game_chase.set_settings(settings);
    }

    /// The seat shake the cockpit view takes at the current frame, body frame, m: the player's share of it.
    fn shake(&self) -> Vec3 {
        self.sample().shake[CAMERA_SHAKE] * (f32::from(self.cockpit.shake) / 100.0)
    }

    /// Moves the game's chase camera (`crate::game_camera`) and the in-car views' head ([`crate::head`]) to the frame
    /// shown; `swing` is the start orbit's angle while it runs, and `looking_back` the look-back key. The viewer calls
    /// it once per frame drawn.
    pub fn follow_cameras(&mut self, swing: Option<f32>, looking_back: bool) {
        let index = self.index();
        let samples = &self.drive.samples;
        let probe = self.probe.as_deref();
        self.game_chase.follow(&self.drive.ends, |i| samples[i].car, index, swing, looking_back, probe);
        self.head.follow(|i| (samples[i].step, samples[i].car), index, self.drive.clock.step);
    }

    /// Takes the in-car views' choices (`crate::camera_prefs`): the lock to the horizon, the shake, the crew and the
    /// car's wheel.
    pub fn set_cockpit(&mut self, cockpit: Cockpit) {
        self.cockpit = cockpit;
        self.head.set_lock(f32::from(cockpit.lock) / 100.0);
    }

    /// Whether the cockpit view draws the driver's arms and the co-driver (`CarView::crew`).
    pub fn cockpit_crew(&self) -> [bool; 2] {
        [self.cockpit.driver, self.cockpit.codriver]
    }

    /// Gives the cameras the stage's collision mesh: the game chase's probes and the bonnet view's ground probe.
    pub fn set_probe(&mut self, probe: Option<std::sync::Arc<StageProbe>>) {
        self.probe = probe;
    }

    /// Model space to the physics frame for the body meshes of the `car` posed so.
    pub fn model_to_physics(&self, car: &CarPose) -> Mat4 {
        physics_pose(car) * Mat4::from_translation(self.offset) * model_to_body()
    }

    /// Model space to the physics body's frame (z up), for things placed on the car model.
    pub fn model_to_car(&self) -> Mat4 {
        Mat4::from_translation(self.offset) * model_to_body()
    }

    /// Model space to stage space for the body meshes as drawn ([`Playback::car`]).
    pub fn body(&self) -> Mat4 {
        self.model_to_stage(&self.car())
    }

    /// Model space to stage space for the body meshes at `car`'s pose.
    pub fn model_to_stage(&self, car: &CarPose) -> Mat4 {
        physics_to_stage() * physics_pose(car) * Mat4::from_translation(self.offset) * model_to_body()
    }

    /// Moves every car mesh to the current frame's pose in `renderer`, and hides the set not shown
    /// ([`Playback::interior`]), the crack overlays not projected and the lamp parts not in their lamp's state. The
    /// hidden set moves too, so the car's bounds stay the car's whichever set is drawn.
    pub fn apply(&self, renderer: &mut Renderer) {
        let (sample, car) = (self.sample(), self.car());
        let body = self.body();
        let index = self.index();
        let inputs = self.inputs(index);
        let mut moving = Vec::new();
        for part in &self.parts {
            let cracked = part.effect.crack.is_none_or(|crack| self.cracks.shows(crack));
            let lamp = part.effect.lamp.is_none_or(|switch| switch.shown(inputs));
            let steering = part.interior && part.effect.steering;
            let hidden = steering && (self.hide_wheel || !self.cockpit.wheel);
            renderer.set_visible(part.stage, part.interior == self.interior && cracked && lamp && !hidden);
            renderer.set_outside_visible(part.stage, !part.interior && cracked && lamp);
            let turned = self.turn.filter(|_| steering);
            let detached = part.detach.and_then(|k| self.detached[k]);
            let swung = self.door_matrix(body, part);
            // The parts that move only with the body are placed by it, the rest by matrices of their own.
            let own = part.wheel.is_some()
                || detached.is_some()
                || turned.is_some()
                || swung.is_some()
                || part.motion != Mat4::IDENTITY;
            // A wheel's hub: its place before its roll.
            let hub = part.wheel.map(|(k, centre)| {
                let place = match self.staged {
                    Some(staged) => {
                        self.model_to_car().transform_point3(centre) + self.wheel_ride[k] + Vec3::Z * staged.travel[k]
                    }
                    None => Vec3::from(sample.wheels[k].centre()) + self.wheel_shift[k],
                };
                physics_to_stage()
                    * physics_pose(&car)
                    * Mat4::from_translation(place)
                    * wheel_to_body(k, Vec3::from(sample.wheels[k].axle))
            });
            let matrix = own.then(|| match (part.wheel, hub) {
                (Some((k, centre)), Some(hub)) => {
                    let staged = self.staged.map_or(0.0, |staged| staged.roll);
                    let roll = if part.effect.wheel.is_some() { sample.wheels[k].roll - staged } else { 0.0 };
                    hub * Mat4::from_axis_angle(WHEEL_ROLL_AXIS, roll) * Mat4::from_translation(-centre)
                }
                _ => match detached {
                    Some(detach) => detach.placement(),
                    None => match swung {
                        Some(swung) => swung * part.motion,
                        None => turned.map_or(body, |turn| body * turn) * part.motion,
                    },
                },
            });
            if let Some(matrix) = part.give(renderer, matrix, hub) {
                moving.push((part.stage, &part.rest[..], &part.damage[..], matrix));
            }
        }
        // The moving parts past the renderer's slots placed on the CPU, in parallel: the wheels, the steering wheel and
        // the hung doors, some 40,000 vertices, took 0.8 ms of the frame one after the other.
        let mut span = crate::perf_log::span("parts: place");
        use rayon::prelude::*;
        let placed: Vec<_> = moving
            .par_iter()
            .map(|&(stage, rest, damage, matrix)| {
                let vertices = placed(rest, damage, matrix);
                let bounds = mesh_bounds(&vertices);
                (stage, vertices, bounds)
            })
            .collect();
        span.next("parts: give");
        for (stage, vertices, bounds) in placed {
            renderer.set_vertices(stage, &vertices, bounds);
        }
        drop(span);
        let (forward, up) =
            (body.transform_vector3(Vec3::NEG_Z).normalize(), body.transform_vector3(Vec3::Y).normalize());
        let main = self.headlights == lights::Headlights::Main;
        let lamps: Vec<_> = self
            .lamp_points
            .iter()
            .filter_map(|point| {
                let light = &point.light;
                let on_at = |i| lights::on(light, self.inputs(i));
                // A second past the longest fade, so that a lamp steady for a while reads as settled (`since_switch`).
                let horizon = f64::from(light.fade_in.max(light.fade_out)) + 1.0;
                let since = lights::since_switch(self.time(), index, |i| self.start_of(i), on_at, horizon);
                let fade = lights::fade(light, on_at(index), since)?;
                let position = body.transform_point3(point.position);
                let outward = body.transform_vector3(point.normal).normalize_or_zero();
                Some(lights::lamp(light, position, outward, forward, up, fade, main))
            })
            .collect();
        renderer.set_lamps(&lamps);
        renderer.set_car_body(body);
        renderer.set_car_wheels(self.wheels);
        let mirrors: Vec<_> = self.mirrors.iter().filter(|_| self.interior).map(|glass| glass.placed(body)).collect();
        renderer.set_mirrors(&mirrors);
    }
    /// Moves every car mesh to `car`'s pose in `renderer` (the school demo's replay sample): every part rigidly
    /// at the demo body, the wheels at their rest pose (the replay holds no wheel samples, and the renderer never
    /// steers the exterior wheels). `interior` shows the interior set instead of the exterior, as
    /// [`Playback::interior`] does. The hidden set moves too, as in [`Playback::apply`].
    pub fn apply_demo(&self, renderer: &mut Renderer, car: &CarPose, interior: bool) {
        let body = self.model_to_stage(car);
        let index = self.index();
        let inputs = self.inputs(index);
        for part in &self.parts {
            let cracked = part.effect.crack.is_none_or(|crack| self.cracks.shows(crack));
            let lamp = part.effect.lamp.is_none_or(|switch| switch.shown(inputs));
            let steering = part.interior && part.effect.steering;
            let hidden = steering && (self.hide_wheel || !self.cockpit.wheel);
            renderer.set_visible(part.stage, part.interior == interior && cracked && lamp && !hidden);
            renderer.set_outside_visible(part.stage, !part.interior && cracked && lamp);
            let detached = part.detach.and_then(|k| self.detached[k]);
            let swung = self.door_matrix(body, part);
            // As in `apply`. The wheels ride rigidly with the body here, at their rest pose.
            let own = part.wheel.is_some() || detached.is_some() || swung.is_some() || part.motion != Mat4::IDENTITY;
            let matrix = own.then(|| match part.wheel {
                None => match detached {
                    Some(detach) => detach.placement(),
                    None => match swung {
                        Some(swung) => swung * part.motion,
                        None => body * part.motion,
                    },
                },
                Some((k, _)) => {
                    car_to_stage(car)
                        * Mat4::from_translation(self.wheel_ride[k] + self.offset)
                        * model_to_body()
                        * part.motion
                }
            });
            if let Some(matrix) = part.give(renderer, matrix, None) {
                let vertices = part.placed(matrix);
                renderer.set_vertices(part.stage, &vertices, mesh_bounds(&vertices));
            }
        }
        let (forward, up) =
            (body.transform_vector3(Vec3::NEG_Z).normalize(), body.transform_vector3(Vec3::Y).normalize());
        let main = self.headlights == lights::Headlights::Main;
        let lamps: Vec<_> = self
            .lamp_points
            .iter()
            .filter_map(|point| {
                let light = &point.light;
                let on_at = |i| lights::on(light, self.inputs(i));
                let horizon = f64::from(light.fade_in.max(light.fade_out)) + 1.0;
                let since = lights::since_switch(self.time(), index, |i| self.start_of(i), on_at, horizon);
                let fade = lights::fade(light, on_at(index), since)?;
                let position = body.transform_point3(point.position);
                let outward = body.transform_vector3(point.normal).normalize_or_zero();
                Some(lights::lamp(light, position, outward, forward, up, fade, main))
            })
            .collect();
        renderer.set_lamps(&lamps);
        renderer.set_car_body(body);
        renderer.set_car_wheels(self.wheels);
        let mirrors: Vec<_> = self.mirrors.iter().filter(|_| interior).map(|glass| glass.placed(body)).collect();
        renderer.set_mirrors(&mirrors);
    }
}

#[cfg(test)]
mod tests;
