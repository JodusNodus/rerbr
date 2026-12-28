//! The world–car contract (ours, `notes/physical-car.md` "The world–car contract", slice 1): a car the world
//! steps and reads, and the world queries the car makes. Plain values, SI, in the game's frame as
//! [`CarPose`] is (z up — body `+Z` is world up, the car drives along body `-Y`, and a pose's position is
//! its body-frame origin, its velocity that point's; see [`crate::pose`] for the proved axes and the
//! quaternion's sense).
//!
//! Only what a car fills or the world reads is here; a field no car fills yet is left out, not stubbed. Contract
//! item 5 (the body against the world): the car states its collision shape in [`BodyRead`], the world finds the
//! contacts and resolves them, and the car takes the result through [`CarPhysics::apply_impulse`].

use crate::control::CarControl;
use crate::pose::{CarPose, WheelPose};

/// One wheel as the world and presentation read it: its pose plus what the step computed for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelRead {
    /// The wheel's pose this step (anchor in the car's frame, axle outward).
    pub pose: WheelPose,
    /// Wheel spin, rad/s: positive rolling forward (the angular-velocity vector along the wheel's leftward
    /// rolling axis).
    pub spin: f32,
    /// Rim speed, m/s: `spin` times the tyre radius, signed as `spin`.
    pub rim_speed: f32,
    /// Normal load at the contact, N; 0 airborne.
    pub load: f32,
    /// Theoretical longitudinal slip (the tyre model's `sx`: positive driving).
    pub longitudinal_slip: f32,
    /// Theoretical lateral slip (the tyre model's `sy`: positive sliding left).
    pub lateral_slip: f32,
    /// The surface material tag under the wheel, where the world named one.
    pub surface: Option<u32>,
    /// Whether the wheel is on the ground.
    pub on_ground: bool,
    /// The tyre's lateral force on the car, N, along the wheel's left (positive leftward); 0 airborne.
    pub lateral_force: f32,
    /// The tyre's longitudinal force on the car, N, along the wheel's rolling direction (positive forward: driving);
    /// 0 airborne.
    pub longitudinal_force: f32,
    /// The tyre's aligning moment about the ground normal through the contact, N·m (positive leftward,
    /// counter-clockwise from above; the pneumatic trail's part included); 0 airborne.
    pub aligning_moment: f32,
    /// The contact point's velocity along the wheel's rolling direction, m/s (positive forward); 0 airborne.
    pub contact_forward_speed: f32,
}

/// The driveline as presentation and tests read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DriveRead {
    /// Selected gear: negative reverse, 0 neutral, positive the forward gear number.
    pub gear: i32,
    /// Engine (crank) speed, rad/s.
    pub engine_speed: f32,
    /// Clutch engagement, 0 (fully disengaged, pedal pressed) to 1 (fully engaged).
    pub clutch: f32,
    /// The rev limit, rad/s.
    pub rev_limit: f32,
    /// Effective throttle, 0..1, after the limiter and any shift cut.
    pub throttle: f32,
    /// The starter is turning a dead engine over (the ignition held in its window); presentation plays the starter.
    pub cranking: bool,
}

/// The steering as force feedback and tests read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteerRead {
    /// Rack displacement from centre, m: positive steers right (the control's positive steering).
    pub rack: f32,
    /// Steering torque in FFB units, positive to the right. The physical car uses rack travel
    /// per steering-wheel turn, so divide by 2π for torque at the rim in N·m.
    pub steering_torque: f32,
}

/// A box in the pose's body frame: the car's collision shape as the world's contacts see it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CollisionBox {
    /// The box's centre, m, in the pose's body frame relative the body origin.
    pub centre: [f32; 3],
    /// Half its extent along body x, y and z, m (all 0: no shape, the world finds no contacts for it).
    pub half: [f32; 3],
}

/// The rigid body as the world reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyRead {
    /// Rigid body mass, kg. Excludes separately simulated hubs.
    pub mass: f32,
    /// Moments of inertia about the centre of gravity, kg m²: `[roll (about the forward axis), pitch (about
    /// the left axis), yaw (about the up axis)]`, the diagonal in those physical axes.
    pub inertia: [f32; 3],
    /// Centre of gravity, m, in the pose's body frame relative the body origin.
    pub cg: [f32; 3],
    /// Angular velocity, rad/s, components in the pose's body frame (`[about body x, body y, body z]`).
    pub angular_velocity: [f32; 3],
    /// The collision shape the world's contacts use: the box, or the bounding box of [`CarPhysics::body_hull`]'s
    /// hull where the car has one (the broad phase, and what a world without hulls falls back to).
    pub shape: CollisionBox,
}

/// One ground hit the car steers its wheels by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundHit {
    /// Hit point, m, world.
    pub point: [f32; 3],
    /// Surface normal at the hit, a unit vector, world.
    pub normal: [f32; 3],
    /// The material tags at the hit (two where the world blends, one repeated where it does not).
    pub surface_tags: [u32; 2],
    /// Blend between the tags, 0..1 (0 the first tag whole).
    pub surface_blend: f32,
    /// Wetness at the hit, 0 dry to 1 wet.
    pub wetness: f32,
    /// Soil depth at the hit, m (0 on a hard surface).
    pub soil_depth: f32,
    /// The water standing above the road texture's tops at the hit, m, where the world has a water map
    /// (`rerbr_water`, on its roads); `None` elsewhere (the wetness's uniform film).
    pub water_depth: Option<f32>,
}

/// The place a tyre covers on the ground, about its hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patch {
    /// The way the wheel points along the ground, a unit vector of the world's x and y.
    pub forward: [f32; 2],
    /// Along and across that way, m.
    pub length: f32,
    pub width: f32,
}

/// The ground's detail finer than its mesh under a tyre, the mean over the tyre's [`Patch`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bump {
    /// How far it lifts the ground over the mesh, m, negative in a dip.
    pub height: f32,
    /// How fast it rises along the world's x and y, m per m.
    pub slope: [f32; 2],
}

/// A wheel as the finder of what stands against it sees it, world: the tyre as a cylinder about its axle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelDisc {
    pub centre: [f32; 3],
    /// The axle's unit direction, out of the car.
    pub axle: [f32; 3],
    pub velocity: [f32; 3],
    pub radius: f32,
    pub half_width: f32,
    /// The ground under the wheel at the last step, the point and the unit normal, where there was any.
    pub ground: Option<([f32; 3], [f32; 3])>,
}

/// Something that stands against a wheel beside the ground under it (a rock, a kerb's edge, a post), world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WheelObstacle {
    /// Against the tread: the line on it nearest the axle, within the tyre's width.
    Tread([[f32; 3]; 2]),
    /// Against the wheel's outer or inner face: as far past that face as its furthest point, at the middle of what is past.
    Side { at: [f32; 3], outer: bool },
    /// The wheel's shoulder against a flat face of it (a wall met at an angle): a point on the face at the middle of what is
    /// past it, the face's unit normal towards the wheel, and how far the shoulder there reaches from the wheel's centre
    /// towards the face, m.
    Face { at: [f32; 3], normal: [f32; 3], reach: f32 },
    /// The tread on a part of the ground that is not one plane there: the point, the unit normal towards the wheel, and how
    /// far the tyre reaches from its centre against it, m. `under` takes the place of the plane under the hub (that plane
    /// itself, or the edge the ground there ends at); the others are faces in front of it, a bank or a kerb's slope.
    Ground { at: [f32; 3], normal: [f32; 3], reach: f32, under: bool },
}

impl WheelObstacle {
    /// How far an obstacle has to stand over the ground under the wheel to count, m: less is the road's own roughness,
    /// and the top of a kerb the wheel already stands on.
    pub const STANDS: f32 = 0.02;

    /// The part `t` 0 to 1 of a line across a tread of `radius` that is inside it: `from`, the line's start from the axle,
    /// and `along`, its way, both seen along the axle.
    pub fn pressed(from: [f32; 2], along: [f32; 2], radius: f32) -> [f32; 2] {
        let dot = |p: [f32; 2], q: [f32; 2]| p[0] * q[0] + p[1] * q[1];
        // A line along the axle is a point here: all of it is inside, or none.
        let (a, b, c) = (dot(along, along).max(1e-9), dot(from, along), dot(from, from) - radius * radius);
        let half = (b * b - a * c).max(0.0).sqrt();
        [-b - half, -b + half].map(|t| (t / a).clamp(0.0, 1.0))
    }
}

/// What the stage's brake wall (the invisible boundary, the `.col` wall quadtree) holds at the car's position: the
/// values NGP's car step reads from its raycast and the velocity clamp's two limits. The wall acts on the car's
/// centre of gravity; its response is the clamp `rbr_physics`' `E46Impulse::Impulse640` runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrakeWallHit {
    /// The wall's unit normal in the ground plane (x, y), pointing back to the stage.
    pub normal: [f32; 2],
    /// The point's signed distance along the normal, m: the factor NGP passes to the clamp.
    pub perpendicular: f32,
    /// The penetration fraction (0 where the along-distance is not positive).
    pub penetration: f32,
    /// The wall's index flag for the contact timer: the contact counts toward the wall contact time.
    pub counts: bool,
    /// The wall only emits the penetration signal: NGP's car gets no impulse and no contact time from it.
    pub emits: bool,
    /// The car's edge crossed the wall since the last query (NGP's latch; the wall's own word, which only NGP's car sets: ours is [`WorldQuery::brake_wall_crossed`]).
    pub crossed: bool,
    /// The velocity clamp's limit, m (the physics definition's, `BrakeWallBuffer`).
    pub clamp_limit: f32,
    /// The velocity clamp's scale (the physics definition's, `BrakeWallFactor`).
    pub clamp_scale: f32,
}

/// A surface material as the world gives it: the class and the friction levels a tyre takes there. The second
/// tag of a blend is the world's to resolve; the tyre blends the reads of both tags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceRead {
    /// The material's class.
    pub class: u32,
    /// Static friction level.
    pub friction_static: f32,
    /// Kinetic (sliding) friction level.
    pub friction_kinetic: f32,
    /// Wetness, 0 dry to 1 wet.
    pub wetness: f32,
    /// The material's own soil depth, m (0 on hard ground).
    pub soil_depth: f32,
    /// What the material's depth costs a rolling wheel past its class, per newton of load (a snowbank's).
    pub resistance: f32,
}

/// A car the world steps. `step` is one physics step at the game's step (`dt` 0.007 s retail); a car may
/// substep internally, but the world sees one state per call.
pub trait CarPhysics {
    /// Advance one step under `control`, querying `world` for the ground and surfaces.
    fn step(&mut self, dt: f32, control: &CarControl, world: &mut dyn WorldQuery);
    /// Put the car at `pose`, at rest on the ground (start, restart, call for help).
    fn place(&mut self, pose: CarPose);
    /// The car's pose and the velocity of its body origin.
    fn pose(&self) -> CarPose;
    /// The four wheels, `[left front, right front, left rear, right rear]`.
    fn wheels(&self) -> [WheelRead; 4];
    /// Mechanical work dissipated at each brake in the last step (J), when measured.
    fn brake_work(&self) -> Option<[f32; 4]> {
        None
    }
    /// The driveline's state.
    fn drive(&self) -> DriveRead;
    /// The steering's state.
    fn steering(&self) -> SteerRead;
    /// The rigid body (mass, inertia, centre of gravity, angular velocity, collision shape).
    fn body(&self) -> BodyRead;
    /// The body receiving impulses and position corrections. Cars with separate wheel masses
    /// turn about the sprung centre of gravity while `body` reports the whole car's centre.
    fn collision_body(&self) -> BodyRead {
        self.body()
    }
    /// The vertices of the convex hull the body collides as, m, in the pose's body frame relative the body origin (as
    /// [`BodyRead::shape`]'s centre), where the car has its own shape: the world's contacts then use the hull in place
    /// of the box. None: the box.
    fn body_hull(&self) -> Option<&[[f32; 3]]> {
        None
    }
    /// The world's contact response: the impulse `impulse` (N s, world) at the world point `at` changes the body's
    /// linear and angular velocity at once (`Δv = J/m`, `Δω = I⁻¹ (r × J)` about the centre of gravity). Nothing
    /// else changes: positions move by the next step's integration.
    fn apply_impulse(&mut self, at: [f32; 3], impulse: [f32; 3]);
    /// The world's position correction for this step: the body's pose moves by `shift` (m, world) and turns by `turn`
    /// (rotation vector about the centre of gravity, rad, world), and no velocity changes: a penetration is worked
    /// off in the pose, not as speed the body would keep (split impulse).
    fn displace(&mut self, shift: [f32; 3], turn: [f32; 3]);
}

/// What the world can be asked by a car: the ground under a ray, and a material's read.
pub trait WorldQuery {
    /// Cast a ray from `from` along the unit `dir` up to `len` m; the hit, if the ground is within it.
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit>;
    /// The material `tag`'s read.
    fn surface(&self, tag: u32) -> SurfaceRead;
    /// The material `tag`'s read at `hit`, one of its tags: a world with a water map gives a road's friction and
    /// wetness at the hit's water (`rerbr_water`); by default the tag's own read.
    fn surface_at(&self, tag: u32, hit: &GroundHit) -> SurfaceRead {
        let _ = hit;
        self.surface(tag)
    }
    /// The bumps of `hit`'s surface under a tyre's `patch` there: detail finer than the mesh, which `hit` leaves out. A
    /// world without them gives none.
    fn bump(&self, hit: &GroundHit, patch: &Patch) -> Bump {
        let _ = (hit, patch);
        Bump::default()
    }
    /// The ground mesh's triangles meeting the box `low..high` (world, m) into `out` (cleared first), each wound so
    /// that `(v2 - v0) × (v1 - v0)` points out of the ground: what the world's own contact finder reads. A world
    /// without a mesh gives none.
    fn ground_triangles(&self, low: [f32; 3], high: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
        let _ = (low, high);
        out.clear();
    }
    /// The brake wall at the ground position `at` (x, y; the car's centre of gravity), if the point is inside one of
    /// its segments. Writes nothing. A world without brake walls gives none.
    fn brake_wall(&self, at: [f32; 2]) -> Option<BrakeWallHit> {
        let _ = at;
        None
    }
    /// Whether a segment from `from` to one of `ends` (world, m: a body's centre to the vertices of its hull) crosses a
    /// brake wall segment's crossing edge, the crossing that sets NGP's latch (`BrakeWallHit::crossed`). Writes
    /// nothing. A world without brake walls says no.
    fn brake_wall_crossed(&self, from: [f32; 3], ends: &[[f32; 3]]) -> bool {
        let _ = (from, ends);
        false
    }
}
