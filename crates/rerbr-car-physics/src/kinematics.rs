//! A corner's kinematics: where the wheel is for an element travel and a rack travel, `(q, s) -> (wheel centre, spin
//! axis, J = d(centre)/dq, steering axis)`, in the car's ISO frame. `q` is the element's compression from the init pose
//! (m, positive shortening the strut), `s` the rack's travel from centre in the direction that steers right (m, front
//! corners only). The table is built once from the core's geometry ([`Kinematics::strut`] for a MacPherson strut, else
//! [`Kinematics::straight`]); the car's step reads it only ([`Kinematics::at`]).
//!
//! The strut is solved from its points as a linkage, not from any simulator's pose functions: the lower arm turns about
//! its pivot axis, the knuckle carries the lower ball joint, the strut's slide axis (the line through the top mount
//! along it stays in the knuckle), the tie rod's outer joint and the wheel. For a strut length `L` the ball joint's
//! distance from the top mount is fixed (`|p|^2 + L^2`, `p` the top mount's offset from the slide line through the
//! joint), which places the arm; the knuckle then turns the joint-to-top direction into place and rotates about it
//! until the tie rod closes from the rack. Each closure picks the root nearest the neighbouring pose, swept outward from
//! the init pose, so the table follows one assembly branch.
//!
//! Interpolation: cubic Hermite in `q` from each node's centre and `J` (so the `J` read is the exact derivative of the
//! centre read), linear in `s`; the axes linearly, renormalised.

use glam::{DVec3, Vec3};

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
    /// `d(spin_axis)/dq`, per m: the knuckle's turn with travel (camber and bump steer), `spin_axis x spin_rate`
    /// being its rotation per metre about any axis but the spin axis.
    pub spin_rate: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    centre: DVec3,
    j: DVec3,
    spin: DVec3,
    steer: DVec3,
}

/// Where a table came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The core's strut points (`suspension[w]` and its `at_init` knuckle points).
    Strut,
    /// The wheel moving straight up the body at the core's motion ratio, steering about the vertical.
    Straight,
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
}

/// The table's step in element travel, m.
const Q_STEP: f64 = 0.004;
/// Rack nodes on each side of centre.
const RACK_NODES: usize = 8;
/// The central difference's half step for `J`, m.
const J_STEP: f64 = 1e-5;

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
}

/// A rotation by `angle` about the unit `axis`, applied to `v` (Rodrigues).
fn rotate(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    v * c + axis.cross(v) * s + axis * axis.dot(v) * (1.0 - c)
}

/// The smallest rotation taking unit `a` to unit `b`, applied to `v`.
fn swing(v: DVec3, a: DVec3, b: DVec3) -> DVec3 {
    let axis = a.cross(b);
    let s = axis.length();
    if s < 1e-15 {
        return v;
    }
    rotate(v, axis / s, s.atan2(a.dot(b)))
}

/// The angles `x` with `a cos x + b sin x = k`, the one nearest `near`; `None` when there is none.
fn closest_root(a: f64, b: f64, k: f64, near: f64) -> Option<f64> {
    let r = a.hypot(b);
    if r < 1e-15 || k.abs() > r {
        return None;
    }
    let base = b.atan2(a);
    let spread = (k / r).acos();
    let wrap = |x: f64| {
        let d = (x - near + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        near + d
    };
    let (x1, x2) = (wrap(base + spread), wrap(base - spread));
    Some(if (x1 - near).abs() <= (x2 - near).abs() { x1 } else { x2 })
}

/// A solved strut pose and the two angles it was found at (the arm's, the knuckle's turn about its strut line).
#[derive(Clone, Copy, Debug)]
struct Solved {
    centre: DVec3,
    spin: DVec3,
    steer: DVec3,
    arm: f64,
    turn: f64,
}

/// The strut's fixed quantities, derived once from its init points.
struct Strut {
    p: StrutPoints,
    /// The arm: the pivot axis' point level with the ball joint, the arm's radius and its two in-plane directions.
    hub: DVec3,
    radius: f64,
    u: DVec3,
    v: DVec3,
    /// The top mount's offset from the slide line through the ball joint (in the knuckle, init orientation) and the
    /// strut length at init.
    offset: DVec3,
    length0: f64,
    rod_length: f64,
}

impl Strut {
    fn new(p: StrutPoints) -> Result<Strut, String> {
        let a = p.arm_axis.normalize();
        let hub = p.arm_pivot + a * a.dot(p.ball_joint - p.arm_pivot);
        let radial = p.ball_joint - hub;
        let radius = radial.length();
        if radius < 0.05 {
            return Err(format!("the lower arm is {radius:.3} m long"));
        }
        let u = radial / radius;
        let v = a.cross(u);
        let z = p.slide_axis.normalize();
        let d = p.top_mount - p.ball_joint;
        let length0 = d.dot(z);
        let offset = d - z * length0;
        let rod_length = (p.rod_outer - p.rack_end).length();
        if length0 < 0.1 || rod_length < 0.05 {
            return Err(format!("strut length {length0:.3} m, tie rod {rod_length:.3} m"));
        }
        Ok(Strut { p: StrutPoints { arm_axis: a, slide_axis: z, ..p }, hub, radius, u, v, offset, length0, rod_length })
    }

    /// The pose at element compression `q` and rack travel `rack` (along the rack's axis), from the angles `near`.
    fn solve(&self, q: f64, rack: f64, near: (f64, f64)) -> Option<Solved> {
        let p = &self.p;
        let length = self.length0 - q;
        // The arm: the ball joint at the distance from the top mount the strut length makes.
        let reach2 = self.offset.length_squared() + length * length;
        let t = p.top_mount - self.hub;
        let k = t.length_squared() + self.radius * self.radius - reach2;
        let arm = closest_root(2.0 * self.radius * t.dot(self.u), 2.0 * self.radius * t.dot(self.v), k, near.0)?;
        let joint = self.hub + (self.u * arm.cos() + self.v * arm.sin()) * self.radius;
        // The knuckle: its joint-to-top vector (in the init orientation) swung onto the actual one, then turned about
        // that line until the tie rod closes.
        let w = (self.offset + p.slide_axis * length).normalize();
        let line = (p.top_mount - joint).normalize();
        let place = |x: DVec3| swing(x, w, line);
        let rod = place(p.rod_outer - p.ball_joint);
        let rack_end = p.rack_end + p.rack_axis * rack;
        let along = line * line.dot(rod);
        let perp = rod - along;
        let base = joint + along - rack_end;
        let side = line.cross(perp);
        let k = self.rod_length * self.rod_length - base.length_squared() - perp.length_squared();
        let turn = closest_root(2.0 * base.dot(perp), 2.0 * base.dot(side), k, near.1)?;
        let knuckle = |x: DVec3| rotate(place(x), line, turn);
        Some(Solved {
            centre: joint + knuckle(p.centre - p.ball_joint),
            spin: knuckle(p.spin_axis).normalize(),
            steer: line,
            arm,
            turn,
        })
    }
}

impl Kinematics {
    /// The straight-line fallback: the centre rises `motion_ratio` m per m of `q` along the body's vertical, and the
    /// rack turns a steered wheel about the vertical by `rack / steering_arm` (rad, rightward for positive `rack`).
    pub fn straight(
        centre: Vec3,
        spin_axis: Vec3,
        motion_ratio: f32,
        q_range: (f32, f32),
        rack_full: f32,
        steering_arm: f32,
        steered: bool,
    ) -> Kinematics {
        let (q0, dq, nq) = grid(q_range);
        let (s0, ds, ns) = rack_grid(rack_full, steered);
        let mut nodes = Vec::with_capacity(nq * ns);
        let up = DVec3::Z;
        for is in 0..ns {
            let s = s0 + ds * is as f64;
            let yaw = -s / f64::from(steering_arm);
            for iq in 0..nq {
                let q = q0 + dq * iq as f64;
                nodes.push(Node {
                    centre: centre.as_dvec3() + up * (f64::from(motion_ratio) * q),
                    j: up * f64::from(motion_ratio),
                    spin: rotate(spin_axis.as_dvec3(), up, yaw),
                    steer: up,
                });
            }
        }
        Kinematics { source: Source::Straight, q0, dq, nq, s0, ds, ns, nodes, extrapolated: 0 }
    }

    /// The same linkage with its travel counted in another element's metres: `scale` of them per metre of this
    /// table's travel (`J` divided by it). For a source whose rates are along an element the linkage is not.
    pub fn with_travel_scale(mut self, scale: f64) -> Kinematics {
        self.q0 *= scale;
        self.dq *= scale;
        for n in &mut self.nodes {
            n.j /= scale;
        }
        self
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
        let init = strut.solve(0.0, 0.0, (0.0, 0.0)).ok_or("the linkage does not close at init")?;
        let miss = (init.centre - points.centre).length();
        if miss > 1e-6 {
            return Err(format!("the linkage misses the init wheel centre by {miss:.2e} m"));
        }
        // The rack's sign that steers right: a small rack travel turning the wheel's front to the right.
        let mut sign = 1.0;
        if steered {
            let moved = strut.solve(0.0, 1e-3, (init.arm, init.turn)).ok_or("the rack does not move the linkage")?;
            // Rightward steer turns the spin axis clockwise from above: its z cross product is negative.
            let turn = init.spin.cross(moved.spin).z;
            if turn.abs() < 1e-9 {
                return Err("the rack does not steer the wheel".into());
            }
            if turn > 0.0 {
                sign = -1.0;
            }
        }
        let (q0, dq, nq) = grid(q_range);
        let (s0, ds, ns) = rack_grid(rack_full, steered);
        let iq0 = (-q0 / dq).round() as usize;
        let mut nodes = vec![None; nq * ns];
        let mut extrapolated = 0;
        let is0 = ns / 2;
        // Sweep outward from the init pose: along the rack at q = 0, then along q from each rack node.
        let mut along_rack = vec![(init.arm, init.turn); ns];
        for dir in [1isize, -1] {
            let mut near = (init.arm, init.turn);
            let mut is = is0 as isize;
            while is >= 0 && (is as usize) < ns {
                let s = (s0 + ds * is as f64) * sign;
                let at_zero = q0 + dq * iq0 as f64;
                let solved = strut.solve(at_zero, s, near).ok_or("the linkage does not close across the rack")?;
                near = (solved.arm, solved.turn);
                along_rack[is as usize] = near;
                is += dir;
            }
        }
        for is in 0..ns {
            let s = (s0 + ds * is as f64) * sign;
            for dir in [1isize, -1] {
                let mut near = along_rack[is];
                let mut iq = iq0 as isize;
                let mut last: Option<Node> = None;
                while iq >= 0 && (iq as usize) < nq {
                    let q = q0 + dq * iq as f64;
                    let solve = |near| {
                        let solved = strut.solve(q, s, near)?;
                        let near = (solved.arm, solved.turn);
                        let up = strut.solve(q + J_STEP, s, near)?;
                        let down = strut.solve(q - J_STEP, s, near)?;
                        Some((solved, (up.centre - down.centre) / (2.0 * J_STEP)))
                    };
                    let node = match solve(near) {
                        Some((solved, j)) => {
                            near = (solved.arm, solved.turn);
                            Node { centre: solved.centre, j, spin: solved.spin, steer: solved.steer }
                        }
                        None => {
                            // Past the linkage's reach (the arm cannot span the strut): the travel the clamp still
                            // allows continues the last pose's path straight on.
                            let l =
                                last.ok_or_else(|| format!("the linkage does not close at element travel {q:.3} m"))?;
                            extrapolated += 1;
                            Node { centre: l.centre + l.j * (dq * dir as f64), ..l }
                        }
                    };
                    nodes[is * nq + iq as usize] = Some(node);
                    last = Some(node);
                    iq += dir;
                }
            }
        }
        let nodes = nodes.into_iter().map(|n| n.expect("every node solved")).collect();
        Ok(Kinematics { source: Source::Strut, q0, dq, nq, s0, ds, ns, nodes, extrapolated })
    }

    /// The pose at element compression `q` and rightward rack travel `rack` (clamped to the table).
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
                return (a.centre, a.j, a.spin, a.steer, DVec3::ZERO);
            }
            let b = &self.nodes[is * self.nq + iq + 1];
            let h = self.dq;
            let (t, t2, t3) = (tq, tq * tq, tq * tq * tq);
            let centre = a.centre * (2.0 * t3 - 3.0 * t2 + 1.0)
                + a.j * (h * (t3 - 2.0 * t2 + t))
                + b.centre * (-2.0 * t3 + 3.0 * t2)
                + b.j * (h * (t3 - t2));
            let j = (a.centre * (6.0 * t2 - 6.0 * t) + b.centre * (-6.0 * t2 + 6.0 * t)) / h
                + a.j * (3.0 * t2 - 4.0 * t + 1.0)
                + b.j * (3.0 * t2 - 2.0 * t);
            (centre, j, a.spin.lerp(b.spin, t), a.steer.lerp(b.steer, t), (b.spin - a.spin) / h)
        };
        let (c0, j0, sp0, st0, sr0) = row(is);
        let (centre, j, spin, steer, spin_rate) = if self.ns > 1 && ts > 0.0 {
            let (c1, j1, sp1, st1, sr1) = row(is + 1);
            (c0.lerp(c1, ts), j0.lerp(j1, ts), sp0.lerp(sp1, ts), st0.lerp(st1, ts), sr0.lerp(sr1, ts))
        } else {
            (c0, j0, sp0, st0, sr0)
        };
        let len = spin.length();
        let spin_unit = spin / len;
        Pose {
            centre: centre.as_vec3(),
            spin_axis: spin_unit.as_vec3(),
            j: j.as_vec3(),
            steer_axis: steer.normalize().as_vec3(),
            // The unit axis' derivative: the interpolant's, less its part along the axis, over its length.
            spin_rate: ((spin_rate - spin_unit * spin_rate.dot(spin_unit)) / len).as_vec3(),
        }
    }

    /// The road wheel's steer angle at element travel 0 and rack travel `rack` (m, positive rightward), rad: its
    /// heading turned from the centred rack's, positive to the left (a left wheel's rightward lock is its outer).
    pub fn steer_angle(&self, rack: f32) -> f32 {
        let heading = |rack: f32| {
            let s = self.at(0.0, rack).spin_axis;
            s.y.atan2(s.x)
        };
        let d = heading(rack) - heading(0.0);
        (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
    }

    /// The road wheel's turn per metre of rightward rack at init, rad/m (positive), for the steering's reads.
    pub fn steer_gain(&self) -> f32 {
        if self.ns < 2 {
            return 0.0;
        }
        let yaw = |rack: f32| {
            let s = self.at(0.0, rack).spin_axis;
            s.y.atan2(s.x)
        };
        let h = (self.ds as f32).min(1e-3);
        // A rightward turn takes the spin axis clockwise: its heading falls.
        ((yaw(-h) - yaw(h)) / (2.0 * h)).abs()
    }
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
fn rack_grid(rack_full: f32, steered: bool) -> (f64, f64, usize) {
    if !steered || rack_full <= 0.0 {
        return (0.0, 1.0, 1);
    }
    let reach = 1.05 * f64::from(rack_full);
    let ds = reach / RACK_NODES as f64;
    (-reach, ds, 2 * RACK_NODES + 1)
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
        let k = Kinematics::straight(Vec3::new(2.5, 0.75, 0.3), Vec3::Y, 1.1, (-0.1, 0.1), 0.07, 0.08, true);
        let p = k.at(0.05, 0.0);
        assert!((p.centre - Vec3::new(2.5, 0.75, 0.3 + 0.055)).length() < 1e-6);
        assert!((p.j - Vec3::new(0.0, 0.0, 1.1)).length() < 1e-6);
        assert!((k.steer_gain() - 1.0 / 0.08).abs() < 0.05, "{}", k.steer_gain());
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
}
