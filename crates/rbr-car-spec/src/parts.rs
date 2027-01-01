//! The suspension geometry, the differentials and the setup parameters of a car (`notes/car-model.md`).
//!
//! Positions and directions are in the frame of [`crate::car`] (ISO 8855 axes, the source's origin: see [`Reference`]),
//! metres and radians. What a source holds as a plain number is a field here; what it holds as a fit or an encoding is a derived
//! view (`Source::Derived` in the car's provenance) that models can read: [`InitPose`], [`Diff::kind`].
use crate::car::Curve;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A point `[x, y, z]`, m.
pub type Point = [f64; 3];

/// The two joints of a suspension link, including a steering or toe rod.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackRod {
    /// The end on the body (on the rack for a steering rod), m.
    pub inner: Point,
    /// The end on the hub, m.
    pub outer: Point,
}

/// An upper wishbone.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct UpperArm {
    /// Body pivots: `[front, rear]`, m.
    pub pivots: [Point; 2],
    /// The ball joint on the hub, m.
    pub ball_joint: Point,
}

/// A strut: the damper and spring unit fixed to the hub.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Strut {
    /// The top mount on the body, m.
    pub top: Point,
    /// The bottom end on the hub, m.
    pub bottom: Point,
}

/// An axle's hardpoints at rest (static ride height, wheels straight), for the left wheel (`y > 0`; the right is the
/// mirror). Their origin is on the ground under the rear axle, on the centre plane:
/// [`AxleGeometry::hardpoints_origin`] places it in the car's frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hardpoints {
    /// The lower arm's body pivots: `[front, rear]`, m.
    pub lower_pivots: [Point; 2],
    /// The lower arm's ball joint on the hub, m.
    pub lower_ball_joint: Point,
    /// The upper wishbone of a double-wishbone axle.
    pub upper: Option<UpperArm>,
    /// The strut of a strut axle.
    pub strut: Option<Strut>,
    pub track_rod: TrackRod,
}

/// How a wheel is located.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuspensionKind {
    /// A strut (damper and spring) held at its top by the body and at its foot by a lower arm.
    Strut,
    /// Two arms per wheel.
    DoubleWishbone,
    /// Five independent rods per wheel ([`AxleGeometry::wheel_links`]).
    MultiLink,
    /// A rigid axle across both wheels, held by its links (`AxleGeometry::axle_links`) and sprung at two seats on it
    /// (`AxleGeometry::spring_base`). The final drive is in it, where the axle is driven.
    LiveAxle,
    /// Trailing arms joined by a torsion beam (a twist-beam axle): the body holds each arm at its bush
    /// (`Suspension::lower_arm_pivot`), the beam between them twists in roll (`AxleGeometry::beam_shear_centre`,
    /// `beam_torsional_stiffness`). The points give the lines the wheels turn about: `lower_arm_axis` is read only for
    /// NGP, which has no such axle.
    TwistBeam,
    /// A swing axle: each wheel is fixed square to its own half axle, which turns about the line through its joint at the
    /// final drive and the radius arm's mount on the body (`Suspension::lower_arm_pivot` and `lower_arm_axis`). The camber
    /// is the half axle's lean, so the ride height sets it (`at_init`), not `Axle::static_camber_deg`.
    SwingAxle,
    /// A semi-trailing arm: each wheel is fixed to one arm, which turns about the line through its two bushes on the body
    /// (`Suspension::lower_arm_pivot` and `lower_arm_axis`), askew to the car. The hub sits on it at `Axle::static_camber_deg`
    /// and `static_toe_deg`; both change with travel as the line's direction has it.
    SemiTrailingArm,
    /// Anything else (a source's own rigid-body linkage).
    Other,
}

/// One spring coordinate of a suspension, expressed by the motion of the hub per metre
/// of spring displacement. The same directions project hub forces and moments onto the spring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BushMode {
    /// Hub translation (m/m) and rotation (rad/m) in the car's ISO frame.
    pub translation: Point,
    pub rotation: Point,
    /// N/m, positive.
    pub stiffness: f64,
}

/// Experimental elastic suspension at design height. The damping coefficient of each spring is
/// its stiffness times `time_constant` in seconds. Absent on an axle with rigid mounts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "model", rename_all = "snake_case", deny_unknown_fields)]
pub enum Bushings {
    /// Equivalent motion of the left hub. Mirrored on the right, independently loaded.
    Wheel { time_constant: f64, modes: Vec<BushMode> },
    /// Common motion of both wheels about the axle midpoint. Give each mode once, for the pair.
    Axle { time_constant: f64, modes: Vec<BushMode> },
    /// Five-link inner bush rates, N/m on ISO x,y,z in wheel_links order. Zero means rigid on that axis.
    Links { time_constant: f64, stiffness: [Point; 5] },
    /// Lower then upper wishbone's two identical pivot bushes [axial, radial], N/m. Ball joint rate
    /// (N/m) also applies at both tie rod ends. Bearing tilt compliance around x and z, rad/(N m).
    Wishbone {
        time_constant: f64,
        arms: [[f64; 2]; 2],
        #[serde(default)]
        ball_stiffness: f64,
        #[serde(default)]
        bearing_compliance: f64,
    },
}

/// One axle's suspension as a source describes it: its kind and, where the source gives them, the hardpoints of the
/// left wheel (the right is the mirror) and the track. An NGP pack does not say these (its per-wheel strut figures are
/// in [`Suspension`]); a source like an Assetto Corsa car does.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AxleGeometry {
    pub kind: Option<SuspensionKind>,
    /// The source's own name for the linkage (informational).
    pub kind_name: Option<String>,
    /// Distance between the two wheels' centres, m.
    pub track: Option<f64>,
    /// The left wheel's hardpoints at rest (`None` for a kind whose linkage is not recorded).
    pub hardpoints: Option<Hardpoints>,
    /// A multilink's left wheel at rest, in the hardpoints' frame: two lower links, two upper links, then
    /// the steering rod (front) or toe link (rear). The first outer joint carries the spring in the model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wheel_links: Option<[TrackRod; 5]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bushings: Option<Bushings>,
    /// Where the hardpoints' origin (on the ground under the rear axle, the car at rest) is in the car's frame, the one
    /// [`Suspension`]'s points are in: a hardpoint plus this is the car's (mirrored in `y` for the right wheel).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hardpoints_origin: Option<Point>,
    /// A twist-beam axle: how much the beam's twist holds the car against roll, the moment per radian the line through the
    /// wheel centres leans on the body, N m/rad. The beam alone, a separate bar's rate is `axles[].anti_roll_bar`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beam_torsional_stiffness: Option<f64>,
    /// A twist-beam axle: the shear centre of the beam's section on the car's centre plane, m, ISO frame. The beam twists
    /// about it, and it lies past the closed edge of an open section: over a beam open downwards. Over the bushes
    /// (`Suspension::lower_arm_pivot`) the axle steers into the turn as the body rolls, under them out of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beam_shear_centre: Option<Point>,
    /// A live axle: every link that holds it, both sides', at rest, from the origin the hardpoints have
    /// (`hardpoints_origin`; not mirrored). Four hold it: two lower and two angled upper ones, or three along the car
    /// and a Panhard rod across it. More are taken as on soft bushes. A leaf spring is a rod from its front eye to its
    /// seat, with one across the car for its stiffness sideways; a Watt's linkage a very long Panhard rod.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub axle_links: Vec<AxleLink>,
    /// A live axle: the distance between its two springs' seats, m (the track where the springs stood at the wheels). The
    /// springs, dampers and stops of `corners` work there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spring_base: Option<f64>,
    /// The steering axis at rest, wheels straight: the line from the lower ball joint to the upper one, or to the
    /// strut's top mount. Caster, rad, positive with the axis's top behind its foot: 2.3-3.3° on a Peugeot 206
    /// (`peugeot-206-front-axle-geometry-values`), 4.4° on a Lancer Evo X
    /// (`mitsubishi-2008-lancer-evo-x-front-suspension`), 6.4° on an Impreza STI
    /// (`subaru-2008-impreza-sti-front-suspension`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caster: Option<f64>,
    /// Kingpin inclination, rad, positive with the axis's top inboard: 9.7°, 13.8° and 15.1° on the same three.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kingpin_inclination: Option<f64>,
    /// Scrub radius, m: from where the steering axis meets the ground to the contact patch's centre, across the
    /// car, positive with the axis meeting the ground inboard of the patch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scrub_radius: Option<f64>,
}

impl AxleGeometry {
    /// The two legs of each wishbone as rods with a shared outer joint, then the tie rod.
    pub fn wishbone_links(&self) -> Option<[TrackRod; 5]> {
        let (h, upper, _) = self.wishbone()?;
        let [a, b] = h.lower_pivots.map(|inner| TrackRod { inner, outer: h.lower_ball_joint });
        let [c, d] = upper.pivots.map(|inner| TrackRod { inner, outer: upper.ball_joint });
        Some([a, b, c, d, h.track_rod])
    }

    /// The double wishbone a model can build the axle from: its hardpoints, the upper arm among them, and their origin in
    /// the car's frame. `None` for another kind, or one that does not state them all.
    pub fn wishbone(&self) -> Option<(&Hardpoints, &UpperArm, Point)> {
        let points = self.hardpoints.as_ref().filter(|_| self.kind == Some(SuspensionKind::DoubleWishbone))?;
        Some((points, points.upper.as_ref()?, self.hardpoints_origin?))
    }
}

/// One of a live axle's links: a rod between two joints, m.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxleLink {
    pub body: Point,
    pub axle: Point,
}

/// One wheel's suspension geometry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Suspension {
    pub kind: Option<SuspensionKind>,
    /// A point on the lower arm's pivot axis.
    pub lower_arm_pivot: Option<Point>,
    /// The lower arm's pivot axis, a unit direction.
    pub lower_arm_axis: Option<Point>,
    /// The lower arm's length from the pivot axis to the strut's foot, m.
    pub lower_arm_length: Option<f64>,
    /// The inner end of the tie rod on the steering rack (where it is with the rack centred).
    pub rack_end: Option<Point>,
    /// The direction the rack moves the rack end along.
    pub rack_axis: Option<Point>,
    /// The tie rod's length as the setup has it, m.
    pub tie_rod_length: Option<f64>,
    /// The positions the strut's top mount can be put at (the camber adjustment), in the order of the setup's choice.
    pub top_mounts: Vec<Point>,
    /// Which of `top_mounts` the setup uses (an index, as a number).
    pub top_mount_choice: Option<f64>,
    /// The height of the strut's platform as the setup has it, m.
    pub platform_height: Option<f64>,
    /// The wheel axle's inclination in the car's cross plane as the setup has it, rad.
    pub axle_inclination: Option<f64>,
    /// Derived view: the pose with the struts at the travel the physics starts them at, on the default tarmac setup.
    pub at_init: Option<InitPose>,
    /// Derived view: at `at_init`, how far the wheel centre rises (m) per metre the strut travel falls (m):
    /// `-dhub_z/dtravel`, positive. A model that works in wheel travel converts strut terms by it.
    #[serde(default)]
    pub motion_ratio_at_init: Option<f64>,
}

/// A wheel's pose at the physics' init (the strut at its rest travel, which is near full extension: the car settles about
/// 0.07 to 0.13 m lower loaded, with camber and track following), steering centred, no damage, as the physics' own pose
/// function leaves it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InitPose {
    /// The wheel's hub point as the physics stores it (the tyre's `HubOffset` already applied). The wheel's centre is
    /// `hub + hub_offset * spin_axis` ([`crate::car::TyreAxle::hub_offset`]).
    pub hub: Point,
    /// The point one tyre radius straight below the hub: the contact point's height; its lateral place is unverified.
    pub contact: Point,
    /// The wheel's spin axis, a unit vector pointing out of the car.
    pub spin_axis: Point,
    /// The strut's direction from its foot to its top mount, a unit vector.
    pub strut_axis: Point,
    /// Positive with the wheel's top leaning out of the car, rad.
    pub camber: f64,
    /// Positive with the wheel's front turned in, rad.
    pub toe: f64,
    /// The knuckle at this pose, for a strut (MacPherson) corner: what, with the body's points (`lower_arm_*`, the
    /// chosen top mount, `rack_end`, `rack_axis`, `tie_rod_length`), closes the linkage. The lower arm's ball joint on
    /// the knuckle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lower_ball_joint: Option<Point>,
    /// The strut's sliding axis, fixed in the knuckle, a unit vector pointing up the strut: the strut's length (the
    /// `corners[w]` strut lengths) is the top mount's distance from `lower_ball_joint` along it, and the line through
    /// the top mount along it stays fixed in the knuckle (the top mount may sit off the ball joint's line).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strut_slide_axis: Option<Point>,
    /// The tie rod's outer joint on the knuckle (its inner end is `rack_end`, `tie_rod_length` away).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie_rod_outer: Option<Point>,
}

/// What a differential does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// Splits the torque evenly, locks nothing.
    Open,
    /// Both sides turn together.
    Locked,
    /// Locks in proportion to the torque it carries (a bias ratio from its lock values).
    TorqueBiasing,
    /// Locks in proportion to the speed difference of its sides.
    Viscous,
    /// Its lock follows the control unit's maps (throttle, brake and speed), as the base game's.
    Mapped,
}

/// One differential.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Diff {
    /// Derived view.
    pub kind: Option<DiffKind>,
    /// The torque below which it stays locked (its preload), N·m, as the setup has it. A preload for every kind: the
    /// torque a torque-biasing diff floors its transfer at, a viscous diff's static term. A centre's is taken as at the
    /// wheels, though `viscous_torque` goes through the final drive. Plate diffs are sold with 29 to 147 N·m
    /// (`cusco-lsd-guide`); a racing saloon's measured 175 to 200, its source's 350 to 400
    /// being the difference of the two wheels' torques (`rouelle-kloppenborg-2010-optimumg-differential-behavior`, and as read
    /// off its plot by `gadola-chindamo-lenzo-2021-revisiting-mechanical-lsd`).
    pub preload_torque: Option<f64>,
    /// A mapped diff's scale torque, N·m: its lock fraction (from the maps below) times this torque is the locking
    /// torque it can pass. Its own field, not the preload read differently by kind. No rally car's active centre is
    /// known; a road car's Haldex clutch holds about 2000 N·m (`maki-2005-wet-clutch-lsd-friction`).
    #[serde(default)]
    pub scale_torque: Option<f64>,
    /// Its lock under power, 0 to 1, as the setup has it. A torque-biasing diff's: the most its outputs' torques can
    /// differ, as a share of their sum, `(bias ratio - 1) / (bias ratio + 1)`: about 0.55 on the saloon of
    /// [`Diff::preload_torque`].
    pub lock_power: Option<f64>,
    /// Its lock under braking (coast), 0 to 1, as [`Diff::lock_power`]. That saloon's coast ramps did nothing.
    pub lock_coast: Option<f64>,
    /// A viscous coupling's torque at 100 rpm between the shafts it joins, N·m, as couplings are rated. A centre coupling's
    /// shafts drive the axles' final drives. Absent: from `lock_power` and the engine's peak torque. A Golf Syncro's is set
    /// to about 400 at 10 rpm already, and jumps to 670 at 42 °C (`vw-kern-visco-kupplung`): the jump is not modelled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viscous_torque: Option<f64>,
    /// For a mapped diff: its lock fraction (0 to 1) against the throttle pedal position (0 to 1), as the
    /// base setup has it (a surface's own map is a setup patch over it).
    #[serde(default)]
    pub lock_throttle: Option<Curve>,
    /// For a mapped diff: its lock fraction against the brake pedal position, as [`Diff::lock_throttle`].
    #[serde(default)]
    pub lock_brake: Option<Curve>,
    /// For a mapped diff: its lock fraction against the car's forward speed, m/s, likewise.
    #[serde(default)]
    pub lock_speed: Option<Curve>,
    /// For the centre diff: the handbrake pull (0 to 1) from which the diff is released (open), as the setup has it
    /// (NGP's `CenterDiffHandbrakeRelease`, the VCU's centre lock is 0 from there; 1 releases it at a full pull
    /// only). Absent: the handbrake does not release it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handbrake_release: Option<f64>,
}

/// The differentials: between the axles, and across each axle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Diffs {
    pub centre: Diff,
    pub front: Diff,
    pub rear: Diff,
}

impl Diffs {
    /// By index: 0 the centre, 1 the front, 2 the rear.
    pub fn get(&self, i: usize) -> &Diff {
        [&self.centre, &self.front, &self.rear][i]
    }

    pub fn get_mut(&mut self, i: usize) -> &mut Diff {
        [&mut self.centre, &mut self.front, &mut self.rear].into_iter().nth(i).expect("a diff index is 0 to 2")
    }
}

/// One adjustable value of the garage: the field of the car it adjusts and its range (per surface).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetupParam {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    /// The discrete values the field chooses among (a car's crown-wheel-and-pinion sets), ascending, where it is not a
    /// range: absent for a continuous one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<f64>>,
}

/// The setup parameters by the field they adjust: a path in the car (`corners.LF.spring_rate`), or `<namespace>:<key>`
/// where the field is not in the core yet. The unit is the field's.
pub type SetupParams = BTreeMap<String, SetupParam>;

/// Where the ground and the rear axle are in the car's frame, so that positions can be moved to the ground-origin frame
/// (`x` from the rear axle, `z` from the ground): derived views.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reference {
    /// The `x` of the rear wheel centres in the frame, m.
    pub rear_axle_x: Option<f64>,
    /// The height of the frame's origin above the ground with the struts at their init travel ([`InitPose`]), m. Loaded the
    /// car stands lower by the springs' compression, which this does not include.
    pub origin_height_at_init: Option<f64>,
}
