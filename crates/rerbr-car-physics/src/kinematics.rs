//! A corner's kinematics: where the wheel is for an element travel and a rack travel, `(q, s) -> (wheel centre, spin
//! axis, J = d(centre)/dq, steering axis)`, in the car's ISO frame. `q` is the element's compression from the init pose
//! (m, positive shortening the strut), `s` the rack's travel from centre in the direction that steers right (m, front
//! corners only). The table is built once from the core's geometry ([`Kinematics::strut`] for a MacPherson strut,
//! [`Kinematics::wishbone`] for a double wishbone, [`Kinematics::multi_link`], [`Kinematics::twist_beam`], [`Kinematics::swing_axle`],
//! [`Kinematics::semi_trailing_arm`], [`Kinematics::live_axle`], else [`Kinematics::straight`]); the car's step reads it only ([`Kinematics::at`]).
//!
//! The strut is solved from its points as a linkage, not from any simulator's pose functions: the lower arm turns about
//! its pivot axis, the knuckle carries the lower ball joint, the strut's slide axis (the line through the top mount
//! along it stays in the knuckle), the tie rod's outer joint and the wheel. For a strut length `L` the ball joint's
//! distance from the top mount is fixed (`|p|^2 + L^2`, `p` the top mount's offset from the slide line through the
//! joint), which places the arm; the knuckle then turns the joint-to-top direction into place and rotates about it
//! until the tie rod closes from the rack. Each closure picks the root nearest the neighbouring pose, swept outward from
//! the init pose, so the table follows one assembly branch.
//!
//! The double wishbone is solved the same way from its points at rest: the lower arm's angle places the lower ball joint,
//! the upper arm meets it at the knuckle's fixed distance between the two joints, and the knuckle turns about the line
//! through them until the tie rod closes. Its element works on the lower arm: `q` is the wheel centre's rise with the
//! rack centred and fixes the arm's angle, so steering at a held element lifts or drops the wheel as the kingpin leans.
//!
//! Interpolation: cubic Hermite in `q` from each node's centre and `J` (so the `J` read is the exact derivative of the
//! centre read). Linear in rack and axis direction except on multilinks, where the moving steering axis
//! needs cubic rack interpolation and the camber rate uses Hermite in travel. Axes are renormalised.

mod multilink;
pub(crate) use multilink::constraint_row;
pub use multilink::MultiLinkPoints;

use crate::turn::about;
use glam::{DMat3, DMat4, DVec3, DVec4, Vec3};

/// One read of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// The wheel centre, m, ISO car frame (relative the spec origin).
    pub centre: Vec3,
    /// The wheel's spin axis, unit, pointing out of the car.
    pub spin_axis: Vec3,
    /// `d(centre)/dq`, m per m of element compression.
    pub j: Vec3,
    /// The steering (kingpin) axis, unit, upward: the line the knuckle turns about as the rack moves.
    pub steer_axis: Vec3,
    /// A point on the steering line (ISO car frame, with the wheel's travel and steer).
    pub steer_point: Vec3,
    /// Translation along the steering axis per radian about it, m/rad. Zero for a fixed kingpin.
    pub steer_pitch: f32,
    /// `d(spin_axis)/dq`, per m: the knuckle's turn with travel (camber and bump steer), `spin_axis x spin_rate`
    /// being its rotation per metre about any axis but the spin axis.
    pub spin_rate: Vec3,
    /// The knuckle's rotation about the spin axis with travel, rad per m: what a caliper's torque on it works through
    /// (the wheel itself turns freely about that axis).
    pub spin_turn: f32,
    /// The same three as the axle's other wheel travels, this one's own travel held: zero but on a live axle.
    pub other: Drag,
}

/// How a wheel moves with a travel: `J`, `spin_rate` and `spin_turn` of a [`Pose`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drag {
    pub j: Vec3,
    pub spin_rate: Vec3,
    pub spin_turn: f32,
}

impl Pose {
    /// This pose with its derivatives those over the other wheel's travel.
    pub fn over_other(&self) -> Pose {
        let Drag { j, spin_rate, spin_turn } = self.other;
        Pose { j, spin_rate, spin_turn, ..*self }
    }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    centre: DVec3,
    j: DVec3,
    spin: DVec3,
    /// The knuckle's rotation about `spin`, rad per m of travel.
    turn: f64,
    steer: DVec3,
    /// A point on the steering line.
    steer_point: DVec3,
    pitch: f64,
}

/// Where a table came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The core's strut points (`suspension[w]` and its `at_init` knuckle points).
    Strut,
    /// The wheel moving straight up the body at the core's motion ratio, steering about the vertical.
    Straight,
    /// A trailing arm turning about its pivot axis, on a twist-beam axle ([`Kinematics::twist_beam`]).
    TwistBeam,
    /// Two arms from the axle's hardpoints ([`Kinematics::wishbone`]).
    Wishbone,
    /// A wheel held by five rods ([`Kinematics::multi_link`]).
    MultiLink,
    /// A half axle turning about its joint at the final drive ([`Kinematics::swing_axle`]).
    SwingAxle,
    /// An arm turning about its two bushes on the body ([`Kinematics::semi_trailing_arm`]).
    SemiTrailingArm,
    /// A rigid axle on its links ([`Kinematics::live_axle`]).
    LiveAxle,
}

/// A corner's kinematics table.
#[derive(Clone, Debug)]
pub struct Kinematics {
    pub source: Source,
    q0: f64,
    dq: f64,
    nq: usize,
    s0: f64,
    ds: f64,
    ns: usize,
    /// `nodes[is * nq + iq]`.
    nodes: Vec<Node>,
    /// How many nodes lie past the linkage's reach (continued straight from the last one it reaches).
    pub extrapolated: usize,
    /// A twist-beam corner's roll steer: the axle's yaw (rad) per metre its own element travel exceeds the other
    /// wheel's. Its table's second argument is then the other wheel's travel, not a rack.
    roll_steer: Option<f64>,
    /// A live axle's [`Pose::other`] at each of `nodes` (none for the other kinds). Its table's second argument is the
    /// other wheel's travel too.
    other: Vec<Drag>,
    /// What a linkage's table was built from, to build it again with a part moved ([`Kinematics::damaged`]).
    recipe: Option<Recipe>,
}

/// A linkage's points as given.
#[derive(Clone, Copy, Debug)]
enum Points {
    Strut(StrutPoints),
    Wishbone(WishbonePoints),
    MultiLink(MultiLinkPoints),
    /// A wheel on one arm (its axis unit), and which kind of axle the arm is.
    Arm(ArmPoints, Source),
}

impl Points {
    fn source(&self) -> Source {
        match *self {
            Points::Strut(_) => Source::Strut,
            Points::Wishbone(_) => Source::Wishbone,
            Points::MultiLink(_) => Source::MultiLink,
            Points::Arm(_, source) => source,
        }
    }
}

/// The arguments a linkage's table was built with: its points as given, the travel range and rack it was tabulated over,
/// and the travel scale applied after ([`Kinematics::with_travel_scale`]).
#[derive(Clone, Copy, Debug)]
struct Recipe {
    points: Points,
    q_range: (f32, f32),
    rack_full: f32,
    steered: bool,
    scale: Option<f64>,
}

/// What damage did to a corner's parts, m: the top mount's move on the body (ISO frame), the tie rod's shortening and
/// the lower arm's bend, with the wheel's fold once that broke ([`Kinematics::damaged`], which says what these are on an
/// axle without a strut).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct StrutDamage {
    pub top_mount_move: [f64; 3],
    pub rod_shorter: f64,
    /// The lower ball joint's move with its arm (ISO frame).
    pub ball_joint_move: [f64; 3],
    /// The wheel's turn on the knuckle, rad: its front out, and its top in.
    pub fold: [f64; 2],
}

/// The table's step in element travel, m (a setting).
const Q_STEP: f64 = 0.004;
/// Rack nodes on each side of centre.
const RACK_NODES: usize = 8;
/// The central difference's half step for `J`, m (a setting).
const J_STEP: f64 = 1e-5;
/// How high a strut's top mount stands over its lower ball joint, m (0.5 to 0.7 on the installed cars): the height the
/// game's top mount damage is stated at ([`Kinematics::damaged`]).
const TOP_MOUNT_HEIGHT: f64 = 0.6;
/// The steepest path of a double wishbone's wheel (m of path per m of travel) that is a pose of the axle and not its
/// arms or its tie rod nearly in line, where the path's slope grows without end just before the linkage binds. A
/// setting of ours: a sound axle stays near 1, so any limit well over it does.
const STEEPEST_PATH: f64 = 1.6;

/// A MacPherson strut corner's points at its init pose (ISO car frame), and its body points.
#[derive(Clone, Copy, Debug)]
pub struct StrutPoints {
    /// A point on the lower arm's pivot axis and the axis' direction.
    pub arm_pivot: DVec3,
    pub arm_axis: DVec3,
    /// The strut's top mount on the body.
    pub top_mount: DVec3,
    /// The rack end (the tie rod's inner joint) with the rack centred, and the rack's direction.
    pub rack_end: DVec3,
    pub rack_axis: DVec3,
    /// The knuckle at init: the lower ball joint, the strut's slide axis (unit, up), the tie rod's outer joint, the
    /// wheel centre and its spin axis (unit, out).
    pub ball_joint: DVec3,
    pub slide_axis: DVec3,
    pub rod_outer: DVec3,
    pub centre: DVec3,
    pub spin_axis: DVec3,
    /// The tie rod's length change from the one the points make, m (the static toe's adjustment).
    pub rod_trim: f64,
}

/// A double wishbone corner's points at rest (ISO car frame): the static ride height, the rack centred.
#[derive(Clone, Copy, Debug)]
pub struct WishbonePoints {
    /// Each arm's two pivots on the body and its ball joint on the knuckle.
    pub lower_pivots: [DVec3; 2],
    pub lower_joint: DVec3,
    pub upper_pivots: [DVec3; 2],
    pub upper_joint: DVec3,
    /// The rack end (the tie rod's inner joint; on the body where the axle is not steered), the rack's direction and the
    /// tie rod's outer joint on the knuckle.
    pub rack_end: DVec3,
    pub rack_axis: DVec3,
    pub rod_outer: DVec3,
    /// The wheel centre and its spin axis (unit, out of the car).
    pub centre: DVec3,
    pub spin_axis: DVec3,
    /// The wheel centre's rise from these points to where the table's travel is 0, m (negative: hanging lower).
    pub init_rise: f64,
}

/// A front strut's steering axis as published figures (no hardpoints): caster, kingpin inclination and scrub radius at
/// rest, wheels straight (the fields of `AxleGeometry`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteerAxis {
    /// Rad, positive with the axis's top behind its foot.
    pub caster: f64,
    /// Rad, positive with the axis's top inboard.
    pub kingpin: f64,
    /// m, positive with the axis meeting the ground inboard of the contact patch.
    pub scrub: f64,
}

/// A twist-beam corner's points at its init pose (ISO car frame), for the left wheel; the right is the mirror.
#[derive(Clone, Copy, Debug)]
pub struct BeamPoints {
    /// A point on the trailing arm's pivot axis (the bush) and the axis' direction.
    pub arm_pivot: DVec3,
    pub arm_axis: DVec3,
    /// A point on the beam's shear-centre line, which runs parallel to the arm's pivot axis.
    pub shear_centre: DVec3,
    /// The wheel centre and spin axis (out of the car) at init.
    pub centre: DVec3,
    pub spin_axis: DVec3,
}

/// A wheel that turns with one arm about an axis fixed in the body, at its init pose (ISO car frame): a swing axle's half
/// axle, a twist beam's trailing arm.
#[derive(Clone, Copy, Debug)]
pub struct ArmPoints {
    /// A point on the pivot axis and the axis' direction.
    pub pivot: DVec3,
    pub axis: DVec3,
    /// The wheel centre and its spin axis (unit, out of the car).
    pub centre: DVec3,
    pub spin_axis: DVec3,
}

/// A live axle at rest (ISO car frame), as one of its wheels has it.
#[derive(Clone, Debug)]
pub struct AxlePoints {
    /// The rods that hold the axle, both sides': each one's joint on the body and on the axle.
    pub links: Vec<[DVec3; 2]>,
    /// The wheel's centre (the other's is its mirror) and its spin axis (unit, out of the car).
    pub centre: DVec3,
    pub spin_axis: DVec3,
    /// The wheel centre's rise from these points to where the table's travel is 0, m (negative: hanging lower).
    pub init_rise: f64,
    /// The wheels' rise per metre of travel, both travelling alike.
    pub ratio: f64,
}

/// The most a live axle's links may miss their joints by anywhere in its travel, m, before the build refuses the axle.
/// A setting of ours: a few mm for the bushes, the rest for joints read off drawings.
const LINK_GIVE: f64 = 0.015;

impl AxlePoints {
    /// The axle's turn and its middle's place for this wheel's and the other's rise from rest, and how far the worst link
    /// misses its joint. The two rises set the axle's height and its lean; where it goes along and across the car, its yaw
    /// and its pitch are what the links' lengths ask, in the least squares where there are more than four.
    fn place(&self, own: f64, other: f64) -> Result<(DMat3, DVec3, f64), String> {
        let (half, rest) = (self.centre.y, self.centre.with_y(0.0));
        let lean = libm::asin(((own - other) / (2.0 * half)).clamp(-1.0, 1.0));
        let height = rest.z + 0.5 * (own + other);
        // Along, across, yaw, pitch.
        let mut at = DVec4::ZERO;
        for _ in 0..50 {
            let turn = DMat3::from_quat(about(DVec3::Z, at.z) * about(DVec3::X, lean) * about(DVec3::Y, at.w));
            let middle = DVec3::new(rest.x + at.x, at.y, height);
            let (mut normal, mut slope, mut worst) = (DMat4::ZERO, DVec4::ZERO, 0.0f64);
            for &[body, axle] in &self.links {
                let arm = turn * (axle - rest);
                let rod = middle + arm - body;
                let along = rod.normalize();
                let miss = rod.length() - (axle - body).length();
                let row = DVec4::new(
                    along.x,
                    along.y,
                    along.dot(DVec3::Z.cross(arm)),
                    along.dot((turn * DVec3::Y).cross(arm)),
                );
                normal += DMat4::from_cols(row * row.x, row * row.y, row * row.z, row * row.w);
                slope += row * miss;
                worst = worst.max(miss.abs());
            }
            let free = normal.x_axis.x * normal.y_axis.y * normal.z_axis.z * normal.w_axis.w;
            if normal.determinant() <= 1e-6 * free {
                return Err("its links leave it free to move".into());
            }
            let step = normal.inverse() * slope;
            at -= step;
            if step.length() < 1e-10 {
                return Ok((turn, middle, worst));
            }
        }
        Err("its links bind over its travel".into())
    }
}

/// A rotation by `angle` about the unit `axis`, applied to `v` (Rodrigues).
fn rotate(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (s, c) = libm::sincos(angle);
    v * c + axis.cross(v) * s + axis * axis.dot(v) * (1.0 - c)
}

/// The smallest rotation taking unit `a` to unit `b`, applied to `v`.
fn swing(v: DVec3, a: DVec3, b: DVec3) -> DVec3 {
    let axis = a.cross(b);
    let s = axis.length();
    if s < 1e-15 {
        return v;
    }
    rotate(v, axis / s, libm::atan2(s, a.dot(b)))
}

/// The angles `x` with `a cos x + b sin x = k`, the one nearest `near`; `None` when there is none.
fn closest_root(a: f64, b: f64, k: f64, near: f64) -> Option<f64> {
    let r = libm::hypot(a, b);
    if r < 1e-15 || k.abs() > r {
        return None;
    }
    let base = libm::atan2(b, a);
    let spread = libm::acos(k / r);
    let wrap = |x: f64| {
        let d = (x - near + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        near + d
    };
    let (x1, x2) = (wrap(base + spread), wrap(base - spread));
    Some(if (x1 - near).abs() <= (x2 - near).abs() { x1 } else { x2 })
}

/// The angles a pose was found at, where the next one's roots are looked for: a strut's arm and its knuckle's turn; a
/// double wishbone's lower and upper arm, its knuckle's turn, and that turn with the rack centred.
type Angles = [f64; 4];

/// A solved linkage pose.
#[derive(Clone, Copy, Debug)]
struct Solved<T = Angles> {
    centre: DVec3,
    spin: DVec3,
    /// A direction fixed in the knuckle, square to `spin`.
    across: DVec3,
    steer: DVec3,
    joint: DVec3,
    pitch: f64,
    seed: T,
}

/// An arm on the body: the pivot axis' point level with its ball joint, its radius and its two in-plane directions (the
/// joint is at angle 0 where it was given).
struct Arm {
    hub: DVec3,
    radius: f64,
    u: DVec3,
    v: DVec3,
}

impl Arm {
    /// From a point on the pivot axis, the axis' unit direction and the ball joint.
    fn new(pivot: DVec3, axis: DVec3, joint: DVec3) -> Result<Arm, String> {
        let hub = pivot + axis * axis.dot(joint - pivot);
        let radial = joint - hub;
        let radius = radial.length();
        if radius < 0.05 {
            return Err(format!("the arm is {radius:.3} m long"));
        }
        let u = radial / radius;
        Ok(Arm { hub, radius, u, v: axis.cross(u) })
    }

    /// The ball joint with the arm at `angle`.
    fn joint(&self, angle: f64) -> DVec3 {
        self.hub + (self.u * libm::cos(angle) + self.v * libm::sin(angle)) * self.radius
    }

    /// The angle nearest `near` that puts the ball joint `distance2` (squared) from `point`.
    fn meet(&self, point: DVec3, distance2: f64, near: f64) -> Option<f64> {
        let t = point - self.hub;
        let k = t.length_squared() + self.radius * self.radius - distance2;
        closest_root(2.0 * self.radius * t.dot(self.u), 2.0 * self.radius * t.dot(self.v), k, near)
    }
}

/// The knuckle's turn about `line` through its lower `joint` that closes the tie rod: `rod` the outer joint from the lower
/// one before the turn, `rack_end` the inner joint, `length` the rod's.
fn close_rod(joint: DVec3, line: DVec3, rod: DVec3, rack_end: DVec3, length: f64, near: f64) -> Option<f64> {
    let along = line * line.dot(rod);
    let perp = rod - along;
    let base = joint + along - rack_end;
    let side = line.cross(perp);
    let k = length * length - base.length_squared() - perp.length_squared();
    closest_root(2.0 * base.dot(perp), 2.0 * base.dot(side), k, near)
}

/// The strut's fixed quantities, derived once from its init points.
struct Strut {
    p: StrutPoints,
    arm: Arm,
    /// The top mount's offset from the slide line through the ball joint (in the knuckle, init orientation) and the
    /// strut length at init.
    offset: DVec3,
    length0: f64,
    rod_length: f64,
}

impl Strut {
    fn new(p: StrutPoints) -> Result<Strut, String> {
        let a = p.arm_axis.normalize();
        let arm = Arm::new(p.arm_pivot, a, p.ball_joint)?;
        let z = p.slide_axis.normalize();
        let d = p.top_mount - p.ball_joint;
        let length0 = d.dot(z);
        let offset = d - z * length0;
        let rod_length = (p.rod_outer - p.rack_end).length() + p.rod_trim;
        if length0 < 0.1 || rod_length < 0.05 {
            return Err(format!("strut length {length0:.3} m, tie rod {rod_length:.3} m"));
        }
        Ok(Strut { p: StrutPoints { arm_axis: a, slide_axis: z, ..p }, arm, offset, length0, rod_length })
    }

    /// The pose at element compression `q` and rack travel `rack` (along the rack's axis), from the angles `near`.
    fn solve(&self, q: f64, rack: f64, near: Angles) -> Option<Solved> {
        let p = &self.p;
        let length = self.length0 - q;
        // The arm: the ball joint at the distance from the top mount the strut length makes.
        let arm = self.arm.meet(p.top_mount, self.offset.length_squared() + length * length, near[0])?;
        let joint = self.arm.joint(arm);
        // The knuckle: its joint-to-top vector (in the init orientation) swung onto the actual one, then turned about
        // that line until the tie rod closes.
        let w = (self.offset + p.slide_axis * length).normalize();
        let line = (p.top_mount - joint).normalize();
        let place = |x: DVec3| swing(x, w, line);
        let rack_end = p.rack_end + p.rack_axis * rack;
        let turn = close_rod(joint, line, place(p.rod_outer - p.ball_joint), rack_end, self.rod_length, near[1])?;
        let knuckle = |x: DVec3| rotate(place(x), line, turn);
        Some(Solved {
            centre: joint + knuckle(p.centre - p.ball_joint),
            spin: knuckle(p.spin_axis).normalize(),
            across: knuckle(p.spin_axis.cross(DVec3::Z)).normalize(),
            steer: line,
            joint,
            pitch: 0.0,
            seed: [arm, turn, 0.0, 0.0],
        })
    }
}

/// The double wishbone's fixed quantities, derived once from its points at rest.
struct Wishbone {
    p: WishbonePoints,
    lower: Arm,
    upper: Arm,
    /// The knuckle: the distance between its two ball joints and their direction at rest.
    height: f64,
    line0: DVec3,
    rod_length: f64,
}

impl Wishbone {
    fn new(p: WishbonePoints) -> Result<Wishbone, String> {
        let arm = |name: &str, [a, b]: [DVec3; 2], joint: DVec3| {
            let axis = (a - b).try_normalize().ok_or(format!("the {name} arm's pivots are one point"))?;
            Arm::new(b, axis, joint).map_err(|e| format!("{name}: {e}"))
        };
        let knuckle = p.upper_joint - p.lower_joint;
        let rod_length = (p.rod_outer - p.rack_end).length();
        if knuckle.z < 0.02 || rod_length < 0.05 {
            return Err(format!("the upper ball joint is {:.3} m up, tie rod {rod_length:.3} m", knuckle.z));
        }
        Ok(Wishbone {
            lower: arm("lower", p.lower_pivots, p.lower_joint)?,
            upper: arm("upper", p.upper_pivots, p.upper_joint)?,
            height: knuckle.length(),
            line0: knuckle.normalize(),
            rod_length,
            p,
        })
    }

    /// The pose with the lower arm at `arm`, from the upper arm's angle and the knuckle's turn `near`.
    fn pose(&self, arm: f64, rack: f64, near: (f64, f64)) -> Option<Solved> {
        let p = &self.p;
        let joint = self.lower.joint(arm);
        let upper = self.upper.meet(joint, self.height * self.height, near.0)?;
        let line = (self.upper.joint(upper) - joint).normalize();
        let place = |x: DVec3| swing(x, self.line0, line);
        let rack_end = p.rack_end + p.rack_axis * rack;
        let turn = close_rod(joint, line, place(p.rod_outer - p.lower_joint), rack_end, self.rod_length, near.1)?;
        let knuckle = |x: DVec3| rotate(place(x), line, turn);
        Some(Solved {
            centre: joint + knuckle(p.centre - p.lower_joint),
            spin: knuckle(p.spin_axis).normalize(),
            across: knuckle(p.spin_axis.cross(DVec3::Z)).normalize(),
            steer: line,
            joint,
            pitch: 0.0,
            seed: [arm, upper, turn, turn],
        })
    }

    /// The pose at travel `q` and rack travel `rack`: the lower arm's angle is the one that puts the wheel centre `q` over
    /// the init height with the rack centred (Newton's method from `near`).
    fn solve(&self, q: f64, rack: f64, near: Angles) -> Option<Solved> {
        let height = self.p.centre.z + self.p.init_rise + q;
        let mut arm = near[0];
        let mut centred = self.pose(arm, 0.0, (near[1], near[3]))?;
        for _ in 0..30 {
            let miss = centred.centre.z - height;
            if miss.abs() < 1e-13 {
                break;
            }
            let [_, upper, turn, _] = centred.seed;
            let z = |arm: f64| self.pose(arm, 0.0, (upper, turn)).map(|s| s.centre.z);
            let slope = (z(arm + 1e-6)? - z(arm - 1e-6)?) / 2e-6;
            arm -= miss / slope;
            centred = self.pose(arm, 0.0, (upper, turn))?;
        }
        if (centred.centre.z - height).abs() > 1e-10 {
            return None;
        }
        let [_, upper, turn, _] = centred.seed;
        let mut solved = self.pose(arm, rack, (upper, near[2]))?;
        solved.seed[3] = turn;
        Some(solved)
    }

    /// The travel and the pose with the wheel at its rest height and the rack centred, where the table starts: every
    /// axle closes there over its whole rack, which some do not hanging at travel 0.
    fn rest(&self) -> Result<(f64, Solved), String> {
        let start = -self.p.init_rise;
        Ok((start, self.solve(start, 0.0, [0.0; 4]).ok_or("the arms do not close at rest")?))
    }
}

impl Kinematics {
    /// The straight-line fallback: the centre rises `motion_ratio` m per m of `q` along the body's vertical, and the
    /// rack turns a steered wheel by `rack / steering_arm` (rad, rightward for positive `rack`) about the vertical, or
    /// about the steering axis `axis` states (caster, kingpin inclination and scrub radius as published figures, for
    /// a strut with no hardpoints): the spin axis and the wheel centre turn about that line, so the mechanical trail,
    /// the camber change with steer and the scrub's lever follow it.
    #[allow(clippy::too_many_arguments)]
    pub fn straight(
        centre: Vec3,
        spin_axis: Vec3,
        motion_ratio: f32,
        q_range: (f32, f32),
        rack_full: f32,
        steering_arm: f32,
        steered: bool,
        axis: Option<SteerAxis>,
    ) -> Kinematics {
        let (q0, dq, nq) = grid(q_range);
        let (s0, ds, ns) = rack_grid(rack_full, steered, RACK_NODES);
        let mut nodes = Vec::with_capacity(nq * ns);
        let up = DVec3::Z;
        let (centre, spin0) = (centre.as_dvec3(), spin_axis.as_dvec3());
        // The steering line: its direction and the point where it meets the ground.
        let (dir, foot) = match axis.filter(|_| steered) {
            Some(a) => {
                let side = if centre.y >= 0.0 { 1.0 } else { -1.0 };
                let dir = DVec3::new(-libm::tan(a.caster), -side * libm::tan(a.kingpin), 1.0).normalize();
                // The contact patch: the wheel's lowest point under the centre, the loaded radius being the centre's
                // height; the line meets the ground a trail ahead of it and a scrub radius inboard.
                let v = up - spin0 * up.dot(spin0);
                let contact = centre - v * (centre.z / v.z);
                let foot = DVec3::new(contact.x + centre.z * libm::tan(a.caster), contact.y - side * a.scrub, 0.0);
                (dir, foot)
            }
            None => (up, centre),
        };
        for is in 0..ns {
            let s = s0 + ds * is as f64;
            let yaw = -s / f64::from(steering_arm);
            for iq in 0..nq {
                let q = q0 + dq * iq as f64;
                let rise = up * (f64::from(motion_ratio) * q);
                let (centre, j) = if axis.is_some() && steered {
                    (foot + rotate(centre + rise - foot, dir, yaw), rotate(up * f64::from(motion_ratio), dir, yaw))
                } else {
                    (centre + rise, up * f64::from(motion_ratio))
                };
                // The stated line is fixed in the car (the wheel turns about it whatever its travel); the plain one is the
                // vertical through the wheel centre.
                let steer_point = if axis.is_some() && steered { foot } else { centre };
                nodes.push(Node {
                    centre,
                    j,
                    spin: rotate(spin0, dir, yaw),
                    turn: 0.0,
                    steer: dir,
                    steer_point,
                    pitch: 0.0,
                });
            }
        }
        Kinematics {
            source: Source::Straight,
            q0,
            dq,
            nq,
            s0,
            ds,
            ns,
            nodes,
            extrapolated: 0,
            roll_steer: None,
            other: Vec::new(),
            recipe: None,
        }
    }

    /// The same linkage with its travel counted in another element's metres: `scale` of them per metre of this
    /// table's travel (`J` divided by it). For a source whose rates are along an element the linkage is not.
    pub fn with_travel_scale(mut self, scale: f64) -> Kinematics {
        if let Some(recipe) = self.recipe.as_mut() {
            recipe.scale = Some(scale);
        }
        self.q0 *= scale;
        self.dq *= scale;
        // The yaw per metre of travel difference: a metre of the new travel is `1 / scale` of the old.
        self.roll_steer = self.roll_steer.map(|k| k / scale);
        for n in &mut self.nodes {
            n.j /= scale;
            n.turn /= scale;
        }
        self
    }

    /// A twist-beam axle's trailing arm: the wheel centre and spin axis turn about the arm's pivot axis, a wheel's rise
    /// `w` (m, in the table's travel: `q`) fixing the angle; a travel scale (`with_travel_scale`) counts it in the
    /// element's metres. Parallel bump turns both arms alike and twists nothing. In roll the beam twists about its
    /// shear-centre line, the arms' ends turning by half the angle difference each way about it; the wheel centres then
    /// shift along the car, opposite on the two sides, and the rigid beam yaws by
    /// `-(shift_left - shift_right) / track`: the roll steer, which vanishes with the shear-centre line at the wheel
    /// centres' height. The wheel's spin axis takes that yaw (read with the other wheel's travel as
    /// [`Kinematics::at`]'s second argument); the centre's small shift is not applied (Heißing and Ersoy, *Chassis
    /// Handbook*, the twist-beam axle; Milliken and Milliken, *Race Car Vehicle Dynamics*, ch. 19, on the beam's shear
    /// centre). In doubt: the bushes hold the axle on the car, so in roll each wheel should turn about the line from
    /// its bush to the shear centre. A shear centre under the bushes then steers the axle out of the turn, where one
    /// under the wheel centres steers it in here. SAE 810420, known by a summary only, goes by the height over the
    /// bushes, and patent US20100301579A1 calls steering out what such axles do by nature.
    pub fn twist_beam(points: BeamPoints, q_range: (f32, f32), left: bool) -> Result<Kinematics, String> {
        let axis = if points.arm_axis.y < 0.0 { -points.arm_axis } else { points.arm_axis }.normalize();
        let arm = ArmPoints { pivot: points.arm_pivot, axis, centre: points.centre, spin_axis: points.spin_axis };
        let (arc, turn) = Kinematics::arc(arm, q_range, Source::TwistBeam, 0.0)?;
        // The end sections' shift along the car for the arms' angle difference `dtheta = turn * (w_left - w_right)`: the
        // left end turns by +dtheta/2 about the shear-centre line, the right end by -dtheta/2 (taken on the left wheel's
        // points, the right is their mirror).
        let left_centre = DVec3::new(points.centre.x, points.centre.y.abs(), points.centre.z);
        let shift = turn * 0.5 * (axis.cross(left_centre - points.shear_centre).x);
        // a_left = shift per unit rise difference; a_right = -a_left; yaw = -(a_left - a_right) / track.
        let track = 2.0 * left_centre.y;
        let per_difference = -2.0 * shift / track;
        // Per metre of the table's own travel; `with_travel_scale` rescales it.
        Ok(Kinematics { roll_steer: Some(if left { per_difference } else { -per_difference }), ..arc })
    }

    /// A swing axle's half axle: the wheel is fixed to it, square to its shaft, and both turn about the line through the
    /// joint at the final drive and the radius arm's mount on the body (straight ahead where nothing else holds it). The
    /// camber follows the wheel's own travel, whatever the other side does, and the contact point swings about a joint
    /// well above the ground: a high roll centre, whose side forces lift the car (jacking). Travel as
    /// [`Kinematics::twist_beam`]'s.
    pub fn swing_axle(points: ArmPoints, q_range: (f32, f32)) -> Result<Kinematics, String> {
        let points = ArmPoints { axis: points.axis.normalize(), ..points };
        Ok(Kinematics::arc(points, q_range, Source::SwingAxle, 0.0)?.0)
    }

    /// A semi-trailing arm: the wheel is fixed to it, and both turn about the line through its two bushes on the body. The
    /// line's sweep in plan and its fall towards the car's middle set the camber and toe gained per metre of rise and the
    /// roll centre. Travel as [`Kinematics::twist_beam`]'s.
    pub fn semi_trailing_arm(points: ArmPoints, q_range: (f32, f32)) -> Result<Kinematics, String> {
        let points = ArmPoints { axis: points.axis.normalize(), ..points };
        Ok(Kinematics::arc(points, q_range, Source::SemiTrailingArm, 0.0)?.0)
    }

    /// A live axle: the wheel is fixed to a rigid axle with the other one, and moves as both travel. The table's second
    /// argument is the other wheel's travel ([`Kinematics::reads_other_wheel`]), and [`Pose::other`] what that one's
    /// travel does here. A wheel's travel is its own centre's rise in the body, whatever the other does; the lean between
    /// the two is the axle's camber on both, and the links' geometry its roll centre, its roll steer and its pitch.
    pub fn live_axle(points: &AxlePoints, q_range: (f32, f32)) -> Result<Kinematics, String> {
        let (q0, dq, nq) = grid(q_range);
        let ns = 2 * RACK_NODES + 1;
        let ds = dq * (nq - 1) as f64 / (ns - 1) as f64;
        let arm = DVec3::Y * points.centre.y;
        let place = |q: f64, s: f64| {
            let rise = |travel: f64| points.init_rise + points.ratio * travel;
            points.place(rise(q), rise(s))
        };
        let (mut nodes, mut other) = (Vec::with_capacity(nq * ns), Vec::with_capacity(nq * ns));
        let mut worst = 0.0f64;
        for is in 0..ns {
            let s = q0 + ds * is as f64;
            for iq in 0..nq {
                let q = q0 + dq * iq as f64;
                let (turn, middle, miss) = place(q, s)?;
                worst = worst.max(miss);
                let (centre, spin) = (middle + turn * arm, turn * points.spin_axis);
                // The centre's path and the axle's rotation vector per metre of a travel.
                let over = |up: (DMat3, DVec3, f64), down: (DMat3, DVec3, f64)| {
                    let d = (up.0 - down.0) * turn.transpose() * (0.5 / J_STEP);
                    let rotation = DVec3::new(d.y_axis.z, d.z_axis.x, d.x_axis.y);
                    ((up.1 + up.0 * arm - down.1 - down.0 * arm) * (0.5 / J_STEP), rotation)
                };
                let (j, own) = over(place(q + J_STEP, s)?, place(q - J_STEP, s)?);
                nodes.push(Node {
                    centre,
                    j,
                    spin,
                    turn: own.dot(spin),
                    steer: DVec3::Z,
                    steer_point: centre,
                    pitch: 0.0,
                });
                let (j, dragged) = over(place(q, s + J_STEP)?, place(q, s - J_STEP)?);
                other.push(Drag {
                    j: j.as_vec3(),
                    spin_rate: dragged.cross(spin).as_vec3(),
                    spin_turn: dragged.dot(spin) as f32,
                });
            }
        }
        if worst > LINK_GIVE {
            return Err(format!("its links bind over its travel, {:.0} mm short", worst * 1000.0));
        }
        Ok(Kinematics {
            source: Source::LiveAxle,
            q0,
            dq,
            nq,
            s0: q0,
            ds,
            ns,
            nodes,
            extrapolated: 0,
            roll_steer: None,
            other,
            recipe: None,
        })
    }

    /// The table of a wheel on one arm (its axis unit): centre and spin axis turn about the pivot axis, the wheel's rise
    /// fixing the angle; at travel 0 the wheel stands `raised` over its points, m. With it the arm's turn per metre of rise at init, rad.
    fn arc(points: ArmPoints, q_range: (f32, f32), source: Source, raised: f64) -> Result<(Kinematics, f64), String> {
        let axis = points.axis;
        let d = points.centre - points.pivot;
        let reach = (d - axis * axis.dot(d)).length();
        if reach < 0.05 {
            return Err(format!("the arm is {reach:.3} m long"));
        }
        // z(theta) - z0 = a (cos - 1) + b sin: the angle for a rise w, nearest the last.
        let a = d.z - axis.z * axis.dot(d);
        let b = axis.cross(d).z;
        let place = |w: f64, near: f64| -> Option<(f64, DVec3)> {
            let theta = closest_root(a, b, w + raised + a, near)?;
            Some((theta, points.pivot + rotate(d, axis, theta)))
        };
        let (q0, dq, nq) = grid(q_range);
        let iq0 = (-q0 / dq).round() as usize;
        let mut nodes = vec![None; nq];
        let mut extrapolated = 0;
        for dir in [1isize, -1] {
            let (mut near, mut iq) = (0.0, iq0 as isize);
            let mut last: Option<Node> = None;
            while iq >= 0 && (iq as usize) < nq {
                let w = q0 + dq * iq as f64;
                let node = (|| {
                    let (theta, centre) = place(w, near)?;
                    let (theta_up, up) = place(w + J_STEP, theta)?;
                    let (theta_down, down) = place(w - J_STEP, theta)?;
                    near = theta;
                    let spin = rotate(points.spin_axis, axis, theta);
                    Some(Node {
                        centre,
                        j: (up - down) / (2.0 * J_STEP),
                        spin,
                        turn: (theta_up - theta_down) / (2.0 * J_STEP) * axis.dot(spin),
                        steer: DVec3::Z,
                        steer_point: centre,
                        pitch: 0.0,
                    })
                })();
                let node = match node {
                    Some(n) => n,
                    None => {
                        let l = last.ok_or_else(|| format!("the arm does not reach a rise of {w:.3} m"))?;
                        extrapolated += 1;
                        Node {
                            centre: l.centre + l.j * (dq * dir as f64),
                            steer_point: l.steer_point + l.j * (dq * dir as f64),
                            ..l
                        }
                    }
                };
                nodes[iq as usize] = Some(node);
                last = Some(node);
                iq += dir;
            }
        }
        let nodes: Vec<Node> = nodes.into_iter().map(|n| n.expect("every node solved")).collect();
        let turn = place(1e-4, 0.0).ok_or("the arm does not rise")?.0 / 1e-4;
        let table = Kinematics {
            source,
            q0,
            dq,
            nq,
            s0: 0.0,
            ds: 1.0,
            ns: 1,
            nodes,
            extrapolated,
            roll_steer: None,
            other: Vec::new(),
            recipe: Some(Recipe {
                points: Points::Arm(points, source),
                q_range,
                rack_full: 0.0,
                steered: false,
                scale: None,
            }),
        };
        Ok((table, turn))
    }

    /// The MacPherson strut from its points. `rack_full` is the rack's travel at full lock, m (a steered corner's
    /// table spans it either side; the rack's direction that steers right is found from the linkage itself).
    pub fn strut(
        points: StrutPoints,
        q_range: (f32, f32),
        rack_full: f32,
        steered: bool,
    ) -> Result<Kinematics, String> {
        let strut = Strut::new(points)?;
        let init = strut.solve(0.0, 0.0, [0.0; 4]).ok_or("the linkage does not close at init")?;
        let miss = (init.centre - points.centre).length();
        // A trimmed rod turns the knuckle about its steering axis, the centre swinging with it (a toe's fraction of the
        // scrub: sub-millimetre); only an untrimmed linkage must close on the stated pose.
        if miss > if points.rod_trim == 0.0 { 1e-6 } else { 5e-3 } {
            return Err(format!("the linkage misses the init wheel centre by {miss:.2e} m"));
        }
        let recipe = Recipe { points: Points::Strut(points), q_range, rack_full, steered, scale: None };
        Self::tabulate(&|q, s, near| strut.solve(q, s, near), (0.0, init), recipe, false)
    }

    /// The double wishbone from its points at rest. The table's travel is the wheel centre's rise with the rack centred
    /// (`J`'s vertical part is 1 there): a source with an element of its own scales it ([`Kinematics::with_travel_scale`]).
    pub fn wishbone(
        points: WishbonePoints,
        q_range: (f32, f32),
        rack_full: f32,
        steered: bool,
    ) -> Result<Kinematics, String> {
        let wishbone = Wishbone::new(points)?;
        let recipe = Recipe { points: Points::Wishbone(points), q_range, rack_full, steered, scale: None };
        Self::tabulate(&|q, s, near| wishbone.solve(q, s, near), wishbone.rest()?, recipe, false)
    }

    /// This linkage's table built again with its parts as damage left them: the top mount moved on the body and the tie rod
    /// shortened, the knuckle's own geometry (its strut offset and free length, the rod's length) as it was built. The
    /// table of a linkage that has no damage is the one built first; a table without a linkage, or one that no longer
    /// closes with the parts moved, is an error. The change is from the undamaged parts, whatever damage the table has now.
    ///
    /// A double wishbone has no top mount: its spring's and its upper arm's mounts stand on the same part of the body. That
    /// part's rise lifts the wheel in the body as the raised spring does; its lean moves the upper arm's pivots by their
    /// share of a strut's height ([`TOP_MOUNT_HEIGHT`]), so the wheel tilts as a strut's would.
    ///
    /// A wheel on one arm (a twist beam's, a swing axle's, a semi-trailing one) is fixed to it: where the arm's end is bent
    /// to, the wheel turns with it, toeing out as it is pushed back. The arm has no tie rod: the side load that would shorten
    /// one bends the arm in by as much. Its spring stands on the body: the mount's rise lifts the wheel, its lean moves nothing.
    pub fn damaged(&self, damage: &StrutDamage) -> Result<Kinematics, String> {
        let recipe =
            self.recipe.ok_or("a live axle or a wheel without its suspension's points has no parts to damage")?;
        let moved = DVec3::from_array(damage.top_mount_move);
        let bent = DVec3::from_array(damage.ball_joint_move);
        let mut table = match recipe.points {
            Points::Strut(points) => {
                let mut strut = Strut::new(points)?;
                strut.p.top_mount += moved;
                strut.arm.hub += bent;
                strut.rod_length -= damage.rod_shorter;
                let init = strut.solve(0.0, 0.0, [0.0; 4]).ok_or("the damaged linkage does not close at init")?;
                Self::tabulate(&|q, s, near| strut.solve(q, s, near), (0.0, init), recipe, true)?
            }
            Points::Wishbone(points) => {
                let mut wishbone = Wishbone::new(points)?;
                wishbone.p.init_rise += moved.z;
                wishbone.upper.hub += moved.with_z(0.0) * (wishbone.height / TOP_MOUNT_HEIGHT);
                wishbone.lower.hub += bent;
                wishbone.rod_length -= damage.rod_shorter;
                Self::tabulate(&|q, s, near| wishbone.solve(q, s, near), wishbone.rest()?, recipe, true)?
            }
            Points::MultiLink(points) => Self::from_links(points, recipe, Some(damage))?,
            Points::Arm(points, source) => {
                let inboard = DVec3::NEG_Y * points.centre.y.signum() * damage.rod_shorter;
                let centre = points.centre + bent + inboard;
                let (was, now) = (points.centre - points.pivot, centre - points.pivot);
                let spin_axis = swing(points.spin_axis, was.normalize(), now.normalize());
                Self::arc(ArmPoints { centre, spin_axis, ..points }, recipe.q_range, source, moved.z)?.0
            }
        };
        if damage.fold != [0.0; 2] {
            table.fold(damage.fold);
        }
        let table = match recipe.scale {
            Some(scale) => table.with_travel_scale(scale),
            None => table,
        };
        // The beam between a twist-beam axle's arms still steers it as it did.
        Ok(Kinematics { roll_steer: self.roll_steer, ..table })
    }

    /// Every pose's wheel turned on its knuckle by `front_out` and `top_in`, rad.
    fn fold(&mut self, [front_out, top_in]: [f64; 2]) {
        for node in &mut self.nodes {
            // The axle out of the car swings back for a front turned out, and up for a top leaning in.
            let back = DVec3::NEG_X * front_out;
            node.spin = (node.spin + back + DVec3::Z * top_in).normalize();
        }
    }

    /// The table over the travel range and the rack, swept from the linkage's pose at the travel `start`.
    fn tabulate<T: Copy>(
        linkage: &dyn Fn(f64, f64, T) -> Option<Solved<T>>,
        (start, init): (f64, Solved<T>),
        recipe: Recipe,
        lenient: bool,
    ) -> Result<Kinematics, String> {
        let Recipe { q_range, rack_full, steered, .. } = recipe;
        // The rack's sign that steers right: a small rack travel turning the wheel's front to the right.
        let mut sign = 1.0;
        if steered {
            let moved = linkage(start, 1e-3, init.seed).ok_or("the rack does not move the linkage")?;
            // Rightward steer turns the spin axis clockwise from above: its z cross product is negative.
            let turn = init.spin.cross(moved.spin).z;
            if turn.abs() < 1e-9 {
                return Err("the rack does not steer the wheel".into());
            }
            if turn > 0.0 {
                sign = -1.0;
            }
        }
        let steepest = match recipe.points {
            Points::Wishbone(_) | Points::MultiLink(_) => STEEPEST_PATH,
            _ => f64::INFINITY,
        };
        let (q0, dq, nq) = grid(q_range);
        // A moving steering axis can change the inner wheel's leverage sharply near lock.
        let steps = if matches!(recipe.points, Points::MultiLink(_)) { 3 * RACK_NODES } else { RACK_NODES };
        let (s0, ds, ns) = rack_grid(rack_full, steered, steps);
        let iq0 = (((start - q0) / dq).round() as usize).min(nq - 1);
        let mut nodes = vec![None; nq * ns];
        let mut extrapolated = 0;
        let is0 = ns / 2;
        // Sweep outward from that pose: along the rack at its travel, then along q from each rack node.
        let mut along_rack = vec![init.seed; ns];
        // The rack nodes the linkage reaches (a damaged one may not reach the rack's ends: the tie rod binds there and the
        // wheel stays where it stopped).
        let mut reach = (0usize, ns - 1);
        for dir in [1isize, -1] {
            let mut near = init.seed;
            let mut is = is0 as isize;
            while is >= 0 && (is as usize) < ns {
                let s = (s0 + ds * is as f64) * sign;
                let at_start = q0 + dq * iq0 as f64;
                let Some(solved) = linkage(at_start, s, near) else {
                    if !lenient || is == is0 as isize {
                        return Err("the linkage does not close across the rack".into());
                    }
                    match dir {
                        1 => reach.1 = (is - 1) as usize,
                        _ => reach.0 = (is + 1) as usize,
                    }
                    break;
                };
                near = solved.seed;
                along_rack[is as usize] = near;
                is += dir;
            }
        }
        for is in reach.0..=reach.1 {
            let s = (s0 + ds * is as f64) * sign;
            for dir in [1isize, -1] {
                let mut near = along_rack[is];
                let mut iq = iq0 as isize;
                let mut last: Option<Node> = None;
                while iq >= 0 && (iq as usize) < nq {
                    let q = q0 + dq * iq as f64;
                    let solve = |near| {
                        let solved = linkage(q, s, near)?;
                        let up = linkage(q + J_STEP, s, solved.seed)?;
                        let down = linkage(q - J_STEP, s, solved.seed)?;
                        let j = (up.centre - down.centre) / (2.0 * J_STEP);
                        let turn = (up.across - down.across).dot(solved.spin.cross(solved.across)) / (2.0 * J_STEP);
                        (j.length() <= steepest).then_some((solved, j, turn))
                    };
                    let node = match solve(near) {
                        Some((solved, j, turn)) => {
                            near = solved.seed;
                            Node {
                                centre: solved.centre,
                                j,
                                spin: solved.spin,
                                turn,
                                steer: solved.steer,
                                steer_point: solved.joint,
                                pitch: solved.pitch,
                            }
                        }
                        None => {
                            // Past the linkage's reach (the arm cannot span the strut): the travel the clamp still
                            // allows continues the last pose's path straight on.
                            let l =
                                last.ok_or_else(|| format!("the linkage does not close at element travel {q:.3} m"))?;
                            extrapolated += 1;
                            Node {
                                centre: l.centre + l.j * (dq * dir as f64),
                                steer_point: l.steer_point + l.j * (dq * dir as f64),
                                ..l
                            }
                        }
                    };
                    nodes[is * nq + iq as usize] = Some(node);
                    last = Some(node);
                    iq += dir;
                }
            }
        }
        // Past the reach the wheel is where the last rack node left it.
        for is in (0..reach.0).chain(reach.1 + 1..ns) {
            let edge = is.clamp(reach.0, reach.1);
            for iq in 0..nq {
                nodes[is * nq + iq] = nodes[edge * nq + iq];
            }
        }
        let nodes = nodes.into_iter().map(|n| n.expect("every node solved")).collect();
        Ok(Kinematics {
            source: recipe.points.source(),
            q0,
            dq,
            nq,
            s0,
            ds,
            ns,
            nodes,
            extrapolated,
            roll_steer: None,
            other: Vec::new(),
            recipe: Some(recipe),
        })
    }

    /// The first and last travel of the table: past them a pose is the end's.
    pub fn travel(&self) -> [f32; 2] {
        [self.q0 as f32, (self.q0 + self.dq * (self.nq - 1) as f64) as f32]
    }

    /// The pose at element compression `q` and rightward rack travel `rack` (clamped to the table). A twist beam's and a
    /// live axle's table read `rack` as the other wheel's travel ([`Kinematics::reads_other_wheel`]).
    pub fn at(&self, q: f32, rack: f32) -> Pose {
        let (q, rack) = (f64::from(q), f64::from(rack));
        let xq = ((q - self.q0) / self.dq).clamp(0.0, (self.nq - 1) as f64);
        let iq = (xq.floor() as usize).min(self.nq.saturating_sub(2));
        let tq = xq - iq as f64;
        let (is, ts) = if self.ns > 1 {
            let xs = ((rack - self.s0) / self.ds).clamp(0.0, (self.ns - 1) as f64);
            let is = (xs.floor() as usize).min(self.ns - 2);
            (is, xs - is as f64)
        } else {
            (0, 0.0)
        };
        // Hermite in q along one rack row: the centre and its derivative.
        let row = |is: usize| {
            let a = &self.nodes[is * self.nq + iq];
            if self.nq < 2 {
                return (*a, DVec3::ZERO);
            }
            let b = &self.nodes[is * self.nq + iq + 1];
            let h = self.dq;
            let t = tq;
            let (centre, j) = hermite(a.centre, a.j, b.centre, b.j, h, t);
            let (spin, rate) = if self.source == Source::MultiLink {
                // A centred camber rate at each node keeps the roll centre continuous across travel cells.
                let spins = &self.nodes[is * self.nq..(is + 1) * self.nq];
                let slope = |i: usize| {
                    let lo = i.saturating_sub(1);
                    let hi = (i + 1).min(self.nq - 1);
                    (spins[hi].spin - spins[lo].spin) / ((hi - lo) as f64 * h)
                };
                hermite(a.spin, slope(iq), b.spin, slope(iq + 1), h, t)
            } else {
                (a.spin.lerp(b.spin, t), (b.spin - a.spin) / h)
            };
            let node = Node {
                centre,
                j,
                spin,
                steer: a.steer.lerp(b.steer, t),
                steer_point: a.steer_point.lerp(b.steer_point, t),
                pitch: a.pitch + t * (b.pitch - a.pitch),
                turn: a.turn + (b.turn - a.turn) * t,
            };
            (node, rate)
        };
        let (a, da) = row(is);
        let (node, spin_rate) = if self.ns > 1 && ts > 0.0 {
            let (b, db) = row(is + 1);
            // Four neighbouring rows resolve the curvature near lock. A stuck rack must stay stuck.
            if self.source == Source::MultiLink && a.spin != b.spin {
                let start = is.saturating_sub(1).min(self.ns - 4);
                let rows: [_; 4] = std::array::from_fn(|i| match start + i {
                    n if n == is => (a, da),
                    n if n == is + 1 => (b, db),
                    n => row(n),
                });
                let nodes = rows.map(|(node, _)| node);
                let t = (is - start) as f64 + ts;
                let node = Node {
                    centre: cubic(nodes.map(|n| n.centre), t),
                    j: cubic(nodes.map(|n| n.j), t),
                    spin: cubic(nodes.map(|n| n.spin), t),
                    steer: cubic(nodes.map(|n| n.steer), t),
                    steer_point: cubic(nodes.map(|n| n.steer_point), t),
                    pitch: cubic(nodes.map(|n| n.pitch), t),
                    turn: cubic(nodes.map(|n| n.turn), t),
                };
                (node, cubic(rows.map(|(_, rate)| rate), t))
            } else {
                let node = Node {
                    centre: a.centre.lerp(b.centre, ts),
                    j: a.j.lerp(b.j, ts),
                    spin: a.spin.lerp(b.spin, ts),
                    steer: a.steer.lerp(b.steer, ts),
                    steer_point: a.steer_point.lerp(b.steer_point, ts),
                    pitch: a.pitch + ts * (b.pitch - a.pitch),
                    turn: a.turn + (b.turn - a.turn) * ts,
                };
                (node, da.lerp(db, ts))
            }
        } else {
            (a, da)
        };
        let Node { centre, j, spin, steer, steer_point, pitch, turn: spin_turn } = node;
        let len = spin.length();
        let mut spin_unit = spin / len;
        if let Some(k) = self.roll_steer {
            // A twist-beam corner: `rack` is the other wheel's travel; the beam's yaw turns the axle about the vertical.
            spin_unit = rotate(spin_unit, DVec3::Z, k * (q - rack));
        }
        Pose {
            centre: centre.as_vec3(),
            spin_axis: spin_unit.as_vec3(),
            j: j.as_vec3(),
            steer_axis: steer.normalize().as_vec3(),
            steer_point: steer_point.as_vec3(),
            steer_pitch: pitch as f32,
            // The unit axis' derivative: the interpolant's, less its part along the axis, over its length.
            spin_rate: ((spin_rate - spin_unit * spin_rate.dot(spin_unit)) / len).as_vec3(),
            spin_turn: spin_turn as f32,
            other: self.dragged(iq, tq as f32, is, ts as f32),
        }
    }

    /// [`Pose::other`] between the nodes `(iq, is)` and the next by the shares `tq` and `ts`.
    fn dragged(&self, iq: usize, tq: f32, is: usize, ts: f32) -> Drag {
        if self.other.is_empty() {
            return Drag::default();
        }
        let between = |a: Drag, b: Drag, t: f32| Drag {
            j: a.j.lerp(b.j, t),
            spin_rate: a.spin_rate.lerp(b.spin_rate, t),
            spin_turn: a.spin_turn + (b.spin_turn - a.spin_turn) * t,
        };
        let row = |is: usize| between(self.other[is * self.nq + iq], self.other[is * self.nq + iq + 1], tq);
        between(row(is), row(is + 1), ts)
    }

    /// Whether this is a twist-beam arm.
    pub fn is_twist_beam(&self) -> bool {
        self.roll_steer.is_some()
    }

    /// Whether the table's second argument is the other wheel's travel, not a rack's: a twist beam's, a live axle's.
    pub fn reads_other_wheel(&self) -> bool {
        self.is_twist_beam() || self.source == Source::LiveAxle
    }

    /// The road wheel's steer angle at element travel 0 and rack travel `rack` (m, positive rightward), rad: its
    /// heading turned from the centred rack's, positive to the left (a left wheel's rightward lock is its outer).
    pub fn steer_angle(&self, rack: f32) -> f32 {
        let heading = |rack: f32| {
            let s = self.at(0.0, rack).spin_axis;
            libm::atan2f(s.y, s.x)
        };
        let d = heading(rack) - heading(0.0);
        (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
    }

    /// The road wheel's turn per metre of rightward rack at init, rad/m (positive), for the steering's reads.
    pub fn steer_gain(&self) -> f32 {
        self.steer_gain_at(0.0)
    }

    /// Steering ratio at the reference travel, rad/m.
    pub fn steer_gain_at(&self, rack: f32) -> f32 {
        self.steer_gain_at_travel(0.0, rack)
    }

    /// Rightward knuckle rotation per metre of rack at the current suspension compression.
    /// For unit steering axis k and spindle s, ds/d(angle) = k × s. Project onto that
    /// tangent to measure the rotation about the inclined line that carries the moment.
    pub fn steer_gain_at_travel(&self, q: f32, rack: f32) -> f32 {
        if self.ns < 2 {
            return 0.0;
        }
        let pose = self.at(q, rack);
        let tangent = pose.steer_axis.cross(pose.spin_axis);
        let norm = tangent.length_squared();
        if norm < 1e-6 {
            return 0.0;
        }
        let h = (self.ds as f32).min(1e-3);
        let delta = self.at(q, rack - h).spin_axis - self.at(q, rack + h).spin_axis;
        delta.dot(tangent) / (2.0 * h * norm)
    }
}

/// Value and slope of a cubic with the given end values and slopes, a distance h apart.
fn hermite(a: DVec3, da: DVec3, b: DVec3, db: DVec3, h: f64, t: f64) -> (DVec3, DVec3) {
    let (t2, t3) = (t * t, t * t * t);
    let centre = a * (2.0 * t3 - 3.0 * t2 + 1.0)
        + da * (h * (t3 - 2.0 * t2 + t))
        + b * (-2.0 * t3 + 3.0 * t2)
        + db * (h * (t3 - t2));
    let j = (a * (6.0 * t2 - 6.0 * t) + b * (-6.0 * t2 + 6.0 * t)) / h
        + da * (3.0 * t2 - 4.0 * t + 1.0)
        + db * (3.0 * t2 - 2.0 * t);
    (centre, j)
}

/// Lagrange interpolation through four equally spaced samples at 0, 1, 2 and 3.
fn cubic<T: std::ops::Mul<f64, Output = T> + std::ops::Add<Output = T>>([a, b, c, d]: [T; 4], t: f64) -> T {
    a * (-(t - 1.0) * (t - 2.0) * (t - 3.0) / 6.0)
        + b * (t * (t - 2.0) * (t - 3.0) / 2.0)
        + c * (-t * (t - 1.0) * (t - 3.0) / 2.0)
        + d * (t * (t - 1.0) * (t - 2.0) / 6.0)
}

/// The element-travel grid over `range` with a node at `q = 0`: first node, step, count.
fn grid(range: (f32, f32)) -> (f64, f64, usize) {
    let lo = (f64::from(range.0) / Q_STEP).floor() as isize - 1;
    let hi = (f64::from(range.1) / Q_STEP).ceil() as isize + 1;
    let lo = lo.min(-1);
    let hi = hi.max(1);
    (lo as f64 * Q_STEP, Q_STEP, (hi - lo + 1) as usize)
}

/// The rack grid: symmetric about centre over 1.05 x full lock for a steered corner, one node otherwise.
fn rack_grid(rack_full: f32, steered: bool, steps: usize) -> (f64, f64, usize) {
    if !steered || rack_full <= 0.0 {
        return (0.0, 1.0, 1);
    }
    let reach = 1.05 * f64::from(rack_full);
    let ds = reach / steps as f64;
    (-reach, ds, 2 * steps + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A left front strut with round made-up numbers (ISO frame: x forward, y left, z up): the arm pivots along the
    /// car inboard, the strut leans in at the top, the rack ahead of the axle, the tie rod's outer joint ahead of the
    /// knuckle.
    pub(crate) fn left_front() -> StrutPoints {
        let ball = DVec3::new(2.5, 0.69, 0.12);
        let top = DVec3::new(2.45, 0.56, 0.72);
        let slide = (top - DVec3::new(2.52, 0.68, 0.17)).normalize();
        StrutPoints {
            arm_pivot: DVec3::new(2.5, 0.36, 0.13),
            arm_axis: DVec3::new(1.0, 0.0, 0.02).normalize(),
            top_mount: top,
            rack_end: DVec3::new(2.62, 0.38, 0.17),
            rack_axis: DVec3::Y,
            ball_joint: ball,
            slide_axis: slide,
            rod_outer: DVec3::new(2.63, 0.66, 0.16),
            centre: DVec3::new(2.5, 0.74, 0.30),
            spin_axis: DVec3::new(0.0, (-0.03f64).cos(), (-0.03f64).sin()),
            rod_trim: 0.0,
        }
    }

    fn table() -> Kinematics {
        let k = Kinematics::strut(left_front(), (-0.06, 0.10), 0.07, true).unwrap();
        assert_eq!(k.extrapolated, 0);
        k
    }

    #[test]
    fn the_strut_passes_through_its_init_pose() {
        let k = table();
        assert_eq!(k.source, Source::Strut);
        let p = k.at(0.0, 0.0);
        assert!((p.centre.as_dvec3() - left_front().centre).length() < 1e-6, "{:?}", p.centre);
        assert!((p.spin_axis.as_dvec3() - left_front().spin_axis).length() < 1e-6);
    }

    #[test]
    fn a_rod_trim_toes_the_wheel_in_at_the_centred_rack() {
        let heading = |trim: f64| {
            let p = StrutPoints { rod_trim: trim, ..left_front() };
            let s = Kinematics::strut(p, (-0.06, 0.10), 0.07, true).unwrap().at(0.0, 0.0).spin_axis;
            f64::from(s.x).atan2(f64::from(s.y))
        };
        // A millimetre of rod turns the wheel by a fraction of a degree, linearly, and the other way for the other sign.
        let (a, b) = (heading(1e-3) - heading(0.0), heading(-1e-3) - heading(0.0));
        assert!(a.abs() > 1e-3 && (a + b).abs() < 0.05 * a.abs(), "{a} {b}");
    }

    #[test]
    fn j_matches_a_finite_difference_of_the_centre_read() {
        let k = table();
        for rack in [-0.05f32, 0.0, 0.031] {
            let mut q = -0.055f32;
            while q < 0.09 {
                let h = 1e-3;
                let fd = (k.at(q + h, rack).centre - k.at(q - h, rack).centre) / (2.0 * h);
                let j = k.at(q, rack).j;
                assert!((fd - j).length() < 2e-3 * j.length(), "q {q} rack {rack}: {fd:?} against {j:?}");
                q += 0.0037;
            }
        }
    }

    #[test]
    fn the_travel_sweep_is_smooth_and_rises_with_compression() {
        let k = table();
        let mut last: Option<Pose> = None;
        let mut q = -0.055f32;
        while q < 0.09 {
            let p = k.at(q, 0.0);
            assert!(p.j.z > 0.8 && p.j.z < 1.5, "q {q}: J {:?}", p.j);
            if let Some(l) = last {
                assert!(p.centre.z > l.centre.z);
                assert!((p.j - l.j).length() < 0.02, "q {q}: J jumps {:?} -> {:?}", l.j, p.j);
                assert!(p.spin_axis.angle_between(l.spin_axis) < 0.003, "q {q}: the axle jumps");
            }
            last = Some(p);
            q += 0.002;
        }
        // A strut gains negative camber in bump: the spin axis' outward end falls as the top leans in.
        assert!(k.at(0.08, 0.0).spin_axis.z > k.at(0.0, 0.0).spin_axis.z);
    }

    #[test]
    fn positive_rack_steers_right() {
        let k = table();
        let heading = |p: Pose| p.spin_axis.y.atan2(p.spin_axis.x);
        assert!(heading(k.at(0.0, 0.03)) < heading(k.at(0.0, 0.0)));
        assert!(heading(k.at(0.0, -0.03)) > heading(k.at(0.0, 0.0)));
        let gain = k.steer_gain();
        assert!(gain > 2.0 && gain < 20.0, "{gain} rad/m");
    }

    #[test]
    fn the_straight_table_is_the_old_vertical_motion() {
        let k = Kinematics::straight(Vec3::new(2.5, 0.75, 0.3), Vec3::Y, 1.1, (-0.1, 0.1), 0.07, 0.08, true, None);
        let p = k.at(0.05, 0.0);
        assert!((p.centre - Vec3::new(2.5, 0.75, 0.3 + 0.055)).length() < 1e-6);
        assert!((p.j - Vec3::new(0.0, 0.0, 1.1)).length() < 1e-6);
        assert!((k.steer_gain() - 1.0 / 0.08).abs() < 0.05, "{}", k.steer_gain());
    }

    /// A left front straight table on a published steering axis: caster 6 deg, kingpin 12 deg, scrub 10 mm.
    fn published_axis() -> (Kinematics, SteerAxis) {
        let axis = SteerAxis { caster: 6f64.to_radians(), kingpin: 12f64.to_radians(), scrub: 0.010 };
        let k =
            Kinematics::straight(Vec3::new(2.5, 0.75, 0.3), Vec3::Y, 1.1, (-0.1, 0.1), 0.07, 0.08, true, Some(axis));
        (k, axis)
    }

    #[test]
    fn inclined_axis_gain_is_the_inverse_arm_through_travel_and_lock() {
        let (k, _) = published_axis();
        for q in [-0.04, 0.0, 0.08] {
            for rack in [-0.065, 0.0, 0.035] {
                let gain = k.steer_gain_at_travel(q, rack);
                assert!((gain - 1.0 / 0.08).abs() < 0.04, "{q} {rack}: {gain}");
            }
        }
    }

    #[test]
    fn a_published_steering_axis_leans_back_and_in_at_the_top() {
        let (k, a) = published_axis();
        let d = k.at(0.0, 0.0).steer_axis;
        // Caster is the lean back in side view, kingpin inclination the lean in (toward -y on a left wheel) in front view.
        assert!(((-f64::from(d.x)).atan2(f64::from(d.z)) - a.caster).abs() < 1e-6, "{d}");
        assert!(((-f64::from(d.y)).atan2(f64::from(d.z)) - a.kingpin).abs() < 1e-6, "{d}");
        // The rest pose is the stated one.
        assert!((k.at(0.0, 0.0).centre - Vec3::new(2.5, 0.75, 0.3)).length() < 1e-6);
    }

    #[test]
    fn the_wheel_turns_about_the_axis_with_the_trail_and_scrub_the_figures_state() {
        let (k, a) = published_axis();
        // The axis meets the ground a trail R tan(caster) ahead of the patch and a scrub radius inboard of it (R the
        // centre's height); the centre keeps its distance from that line and its height along it as the rack moves.
        let foot = DVec3::new(2.5 + 0.3 * a.caster.tan(), 0.75 - 0.010, 0.0);
        let rest = k.at(0.0, 0.0);
        let d = rest.steer_axis.as_dvec3();
        let (rest_c, rest_along) = (rest.centre.as_dvec3() - foot, (rest.centre.as_dvec3() - foot).dot(d));
        // (At the table's rack nodes, 1.05 x 0.07 / 8 m apart: between them the table is linear.)
        for rack in [-5.0f32, 3.0, 7.0].map(|n| n * 1.05 * 0.07 / 8.0) {
            let p = k.at(0.0, rack);
            let c = p.centre.as_dvec3() - foot;
            assert!(((c.dot(d)) - rest_along).abs() < 1e-5, "{rack}");
            assert!(((c - d * c.dot(d)).length() - (rest_c - d * rest_along).length()).abs() < 1e-5, "{rack}");
        }
        // A rightward rack steers a left wheel to the right, whose centre then moves toward the patch's inside.
        assert!(k.at(0.0, 0.05).spin_axis.x > 0.0);
    }

    #[test]
    fn positive_caster_gives_the_outside_wheel_negative_camber_with_steer() {
        let (k, _) = published_axis();
        // The left wheel steered right is the outer one; its spin axis rises (the top leans further in).
        let (rest, outer, inner) = (k.at(0.0, 0.0), k.at(0.0, 0.05), k.at(0.0, -0.05));
        assert!(outer.spin_axis.z > rest.spin_axis.z, "{outer:?}");
        assert!(inner.spin_axis.z < rest.spin_axis.z, "{inner:?}");
        // Without the axis the vertical turn leaves the camber alone.
        let plain = Kinematics::straight(Vec3::new(2.5, 0.75, 0.3), Vec3::Y, 1.1, (-0.1, 0.1), 0.07, 0.08, true, None);
        assert!(plain.at(0.0, 0.05).spin_axis.z.abs() < 1e-7);
    }

    #[test]
    fn a_travel_scale_keeps_the_path_and_divides_j() {
        let k = table();
        let scaled = table().with_travel_scale(0.8);
        for q in [-0.04f32, 0.0, 0.03] {
            let (a, b) = (k.at(q, 0.01), scaled.at(q * 0.8, 0.01));
            assert!((a.centre - b.centre).length() < 1e-6, "{q}");
            assert!((a.j / 0.8 - b.j).length() < 1e-5, "{q}");
        }
    }

    #[test]
    fn the_spin_rate_matches_a_finite_difference_of_the_axis() {
        let k = table();
        // Mid-way between nodes (4 mm apart, one at 0): the rate is the segment's.
        for q in [-0.026f32, 0.002, 0.05] {
            let h = 1e-3;
            let fd = (k.at(q + h, 0.0).spin_axis - k.at(q - h, 0.0).spin_axis) / (2.0 * h);
            let rate = k.at(q, 0.0).spin_rate;
            assert!((fd - rate).length() < 5e-3 * rate.length().max(0.1), "{q}: {fd} against {rate}");
        }
    }

    /// A trailing arm's knuckle is the arm: raising the wheel turns it about the axle by the rise over the arm's length,
    /// the way the wheel rolls forward (a pivot ahead of the axle), on both sides.
    #[test]
    fn a_trailing_arm_turns_its_knuckle_about_the_axle() {
        for left in [true, false] {
            let side = if left { 1.0 } else { -1.0 };
            let points = BeamPoints {
                arm_pivot: DVec3::new(0.42, side * 0.4, 0.28),
                arm_axis: DVec3::Y,
                shear_centre: DVec3::new(0.1, 0.0, 0.22),
                centre: DVec3::new(0.0, side * 0.725, 0.28),
                spin_axis: DVec3::new(0.0, side, 0.0),
            };
            let k = Kinematics::twist_beam(points, (-0.06, 0.06), left).unwrap();
            let turn = f64::from(k.at(0.0, 0.0).spin_turn) * side;
            assert!((turn - 1.0 / 0.42).abs() < 1e-3, "left {left}: {turn}");
            // Counted in an element's travel, it scales as the path does.
            let scaled = f64::from(k.with_travel_scale(1.0 / 1.2).at(0.0, 0.0).spin_turn) * side;
            assert!((scaled - 1.2 / 0.42).abs() < 1e-3, "left {left}: {scaled}");
        }
    }

    /// A strut's knuckle holds its spin axis and, where the strut slides along the line through its ball joint, its
    /// steering line: what the line turns by about the spin axis between two travels is the knuckle's turn, with the rack
    /// centred and steered.
    #[test]
    fn a_struts_knuckle_turns_about_the_axle_with_its_steering_line() {
        let p = left_front();
        let p = StrutPoints { slide_axis: (p.top_mount - p.ball_joint).normalize(), ..p };
        let k = Kinematics::strut(p, (-0.06, 0.10), 0.07, true).unwrap();
        for (q, rack) in [(-0.03f32, 0.0f32), (0.0, 0.0), (0.04, 0.0), (0.0, 0.03)] {
            let mid = k.at(q, rack);
            let spin = mid.spin_axis.as_dvec3();
            let around = |q: f32| {
                let line = k.at(q, rack).steer_axis.as_dvec3();
                let up = (DVec3::Z - spin * spin.z).normalize();
                line.dot(spin.cross(up)).atan2(line.dot(up))
            };
            let h = 0.004;
            // The spin axis' own swing carries the line round with it as well: taken off through its change.
            let axis = (k.at(q + h, rack).spin_axis - k.at(q - h, rack).spin_axis).as_dvec3();
            let line = mid.steer_axis.as_dvec3();
            let flat = line - spin * line.dot(spin);
            let swing = -line.dot(spin) * axis.dot(spin.cross(flat)) / flat.length_squared();
            let want = (around(q + h) - around(q - h) + swing) / f64::from(2.0 * h);
            let got = f64::from(mid.spin_turn);
            assert!((got - want).abs() < 0.02, "q {q} rack {rack}: {got} against {want}");
        }
    }

    fn beam_points(shear_z: f64, left: bool) -> BeamPoints {
        let m = if left { 1.0 } else { -1.0 };
        BeamPoints {
            arm_pivot: DVec3::new(0.42, 0.37 * m, 0.27),
            arm_axis: DVec3::Y,
            shear_centre: DVec3::new(0.10, 0.0, shear_z),
            centre: DVec3::new(0.0, 0.711 * m, 0.2646),
            spin_axis: DVec3::new(0.0, (0.02f64).cos() * m, (0.02f64).sin()),
        }
    }

    fn beam(left: bool, shear_z: f64) -> Kinematics {
        Kinematics::twist_beam(beam_points(shear_z, left), (-0.06, 0.06), left).unwrap()
    }

    /// The axle's yaw at `q` with the other wheel at `other`, less what the arc alone gives (the beam at the wheel
    /// centres' height does not steer).
    fn roll_steer(shear_z: f64, left: bool, q: f32, other: f32) -> f64 {
        let yaw = |k: &Kinematics| {
            let s = k.at(q, other).spin_axis;
            (-f64::from(s.x) * f64::from(s.y.signum())).atan2(f64::from(s.y.abs()))
        };
        yaw(&beam(left, shear_z)) - yaw(&beam(left, 0.2646))
    }

    #[test]
    fn the_arm_moves_on_an_arc_about_its_pivot() {
        let k = beam(true, 0.22);
        assert_eq!(k.source, Source::TwistBeam);
        let p0 = k.at(0.0, 0.0);
        assert!((p0.centre.as_dvec3() - beam_points(0.22, true).centre).length() < 1e-6);
        let pivot = beam_points(0.22, true).arm_pivot;
        let r0 = (p0.centre.as_dvec3() - pivot).length();
        for q in [-0.05f32, -0.02, 0.03, 0.05] {
            let p = k.at(q, q);
            assert!((p.centre.z - (0.2646 + q)).abs() < 2e-5, "rise {q}");
            let r = (p.centre.as_dvec3() - pivot).length();
            assert!((r - r0).abs() < 1e-5, "radius {q}: {r} against {r0}");
            assert!((p.centre.y - 0.711).abs() < 1e-6, "an arm about a lateral axis stays in its plane");
        }
    }

    #[test]
    fn parallel_bump_does_not_twist_the_beam() {
        for q in [-0.04f32, 0.03, 0.05] {
            for left in [true, false] {
                assert_eq!(roll_steer(0.22, left, q, q), 0.0, "{q}");
            }
            // The two sides move as mirrors.
            let (pl, pr) = (beam(true, 0.22).at(q, q), beam(false, 0.22).at(q, q));
            assert!((pl.centre - pr.centre * Vec3::new(1.0, -1.0, 1.0)).length() < 1e-6);
        }
    }

    #[test]
    fn roll_twists_the_beam_and_steers_the_axle_by_the_shear_centre() {
        // Left up 30 mm, right down 30 mm: the two ends' yaw is one axle yaw.
        let (yl, yr) = (roll_steer(0.22, true, 0.03, -0.03), roll_steer(0.22, false, -0.03, 0.03));
        assert!((yl - yr).abs() < 1e-9, "one axle yaw: {yl} against {yr}");
        assert!(yl.abs() > 1e-4 && yl.abs() < 0.02, "a shear centre below the wheel centres steers the axle: {yl}");
        // Rolled the other way: the yaw flips.
        assert!((yl + roll_steer(0.22, true, -0.03, 0.03)).abs() < 1e-9);
        // The line at the wheel centres' height: none. On the other side of them: the opposite steer, equal for equal offsets.
        assert!(roll_steer(0.2646, true, 0.03, -0.03).abs() < 1e-12);
        let above = roll_steer(0.2646 + (0.2646 - 0.22), true, 0.03, -0.03);
        assert!((above + yl).abs() < 1e-6, "{above} against {yl}");
    }

    #[test]
    fn a_single_wheel_bump_twists_by_the_travel_difference_alone() {
        // The beam's yaw follows the travel difference: one wheel up 60 mm is a roll of 30 mm each way on top of a
        // parallel 30 mm, which yaws nothing.
        let a = roll_steer(0.22, true, 0.06, 0.0);
        let b = roll_steer(0.22, true, 0.03, -0.03);
        assert!((a - b).abs() < 1e-4 * a.abs().max(1e-3) + 1e-6, "{a} against {b}");
        assert!((roll_steer(0.22, true, 0.04, 0.0) * 1.5 - a).abs() < 1e-6);
    }

    /// A swing axle's left half axle: joint 0.10 m off the centre plane and 0.02 m above the wheel centre, square to the
    /// wheel, turning about a line straight ahead.
    fn half_axle(left: bool) -> ArmPoints {
        let m = if left { 1.0 } else { -1.0 };
        let (pivot, centre) = (DVec3::new(0.0, 0.10 * m, 0.30), DVec3::new(0.0, 0.67 * m, 0.28));
        ArmPoints { pivot, axis: DVec3::X, centre, spin_axis: (centre - pivot).normalize() }
    }

    #[test]
    fn a_swing_axles_wheel_stays_square_to_its_half_axle() {
        for left in [true, false] {
            let points = half_axle(left);
            let k = Kinematics::swing_axle(points, (-0.10, 0.10)).unwrap();
            assert_eq!((k.source, k.is_twist_beam()), (Source::SwingAxle, false));
            for q in [-0.08f32, -0.03, 0.0, 0.04, 0.09] {
                let pose = k.at(q, 0.0);
                let shaft = pose.centre.as_dvec3() - points.pivot;
                assert!((pose.centre.z - (0.28 + q)).abs() < 2e-5, "rise {q}");
                assert!((shaft.length() - (points.centre - points.pivot).length()).abs() < 1e-5, "{q}");
                assert!((shaft.normalize() - pose.spin_axis.as_dvec3()).length() < 1e-5, "{q}");
                // The other wheel's travel is nothing to it.
                assert_eq!(pose, k.at(q, 0.05), "{q}");
            }
            // Hanging, the wheel's top leans out (the shaft points down); compressed it leans in.
            assert!(k.at(-0.08, 0.0).spin_axis.z < -0.15 && k.at(0.08, 0.0).spin_axis.z > 0.09, "left {left}");
        }
    }

    /// A level bush line swept 18 degrees, 0.45 m ahead of the wheel in its plane: the wheel gains the camber of a swing arm
    /// `0.45 / tan 18` long, keeps its toe at rest and moves with neither the other wheel nor the rack.
    #[test]
    fn a_semi_trailing_arm_gains_the_camber_its_sweep_gives() {
        for left in [true, false] {
            let m = if left { 1.0 } else { -1.0 };
            let sweep = 18.0f64.to_radians();
            let points = ArmPoints {
                pivot: DVec3::new(0.45 - 0.2 * sweep.tan(), 0.53 * m, 0.30),
                axis: DVec3::new(sweep.sin(), sweep.cos() * m, 0.0) * 3.0,
                centre: DVec3::new(0.0, 0.73 * m, 0.30),
                spin_axis: DVec3::Y * m,
            };
            let k = Kinematics::semi_trailing_arm(points, (-0.10, 0.10)).unwrap();
            assert_eq!((k.source, k.is_twist_beam(), k.reads_other_wheel()), (Source::SemiTrailingArm, false, false));
            let (low, high) = (k.at(-0.01, 0.0).spin_axis, k.at(0.01, 0.0).spin_axis);
            let camber = f64::from(high.z - low.z) / 0.02;
            assert!((camber - sweep.tan() / 0.45).abs() < 0.01, "left {left}: {camber} rad/m");
            assert!((high.x - low.x).abs() < 1e-4, "left {left}: toe {} {}", low.x, high.x);
            // Rising, the wheel swings forward over the bushes' height or back: here from level, back off neither way first.
            assert!(k.at(0.0, 0.0).j.x.abs() < 1e-3 && k.at(0.08, 0.0).centre.x > 0.0, "left {left}");
        }
    }

    /// Degrees the wheel's front stands out, and its top.
    fn leans(k: &Kinematics) -> [f64; 2] {
        let s = k.at(0.0, 0.0).spin_axis.as_dvec3();
        [-s.x.atan2(s.y.abs()), -s.z.asin()].map(f64::to_degrees)
    }

    #[test]
    fn an_arm_bent_back_takes_its_wheel_with_it_on_every_one_arm_axle() {
        for left in [true, false] {
            let m = if left { 1.0 } else { -1.0 };
            let trailing = ArmPoints {
                pivot: DVec3::new(0.45, 0.53 * m, 0.30),
                axis: DVec3::new(0.3, m, 0.0),
                centre: DVec3::new(0.0, 0.73 * m, 0.30),
                spin_axis: DVec3::Y * m,
            };
            let range = (-0.08, 0.08);
            for whole in [
                beam(left, 0.22),
                Kinematics::swing_axle(half_axle(left), range).unwrap(),
                Kinematics::semi_trailing_arm(trailing, range).unwrap().with_travel_scale(0.8),
            ] {
                let bend = StrutDamage { ball_joint_move: [-0.06, -0.02 * m, 0.0], ..StrutDamage::default() };
                let bent = whole.damaged(&bend).unwrap();
                assert_eq!((bent.source, bent.travel()), (whole.source, whole.travel()));
                let moved = (bent.at(0.0, 0.0).centre - whole.at(0.0, 0.0).centre).as_dvec3();
                assert!((moved - DVec3::new(-0.06, -0.02 * m, 0.0)).length() < 1e-5, "{:?} {moved}", whole.source);
                let out = leans(&bent)[0] - leans(&whole)[0];
                assert!(out > 2.0 && out < 9.0, "{:?} left {left}: {out} deg out", whole.source);
                // A side load bends it in, a little.
                let side = whole.damaged(&StrutDamage { rod_shorter: 0.015, ..StrutDamage::default() }).unwrap();
                let moved = (side.at(0.0, 0.0).centre - whole.at(0.0, 0.0).centre).as_dvec3();
                assert!((moved - DVec3::NEG_Y * 0.015 * m).length() < 1e-5, "{:?} {moved}", whole.source);
                // The spring's mount up: the wheel stands higher on the same path, its lean moves nothing.
                let mount = StrutDamage { top_mount_move: [0.0, -0.05 * m, 0.03], ..StrutDamage::default() };
                let up = whole.damaged(&mount).unwrap();
                let (rise, j) = (up.at(0.0, 0.0).centre.z - whole.at(0.0, 0.0).centre.z, whole.at(0.0, 0.0).j.z);
                assert!((rise - 0.03).abs() < 1e-4, "{:?} {rise}", whole.source);
                let there = whole.at(0.03 / j, 0.03 / j);
                assert!((up.at(0.0, 0.0).centre - there.centre).length() < 1e-4, "{:?}", whole.source);
                // Broken, it folds out and in at the top as the others do.
                let broken = whole.damaged(&StrutDamage { fold: [0.25, 0.2], ..bend }).unwrap();
                let [front, top] = [0, 1].map(|k| leans(&broken)[k] - leans(&bent)[k]);
                assert!(front > 10.0 && top < -8.0, "{:?}: {front} {top}", whole.source);
                // Nothing moved is the table as built.
                assert_eq!(whole.damaged(&StrutDamage::default()).unwrap().at(0.02, 0.01), whole.at(0.02, 0.01));
            }
        }
    }

    #[test]
    fn the_beams_j_matches_a_finite_difference() {
        let k = beam(true, 0.22);
        for q in [-0.05f32, 0.0, 0.041] {
            let h = 1e-3;
            let fd = (k.at(q + h, 0.0).centre - k.at(q - h, 0.0).centre) / (2.0 * h);
            let j = k.at(q, 0.0).j;
            assert!((fd - j).length() < 2e-3 * j.length(), "{q}: {fd:?} against {j:?}");
        }
    }
}
