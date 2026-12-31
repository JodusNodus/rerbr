//! Experimental linearised suspension compliance. At fixed spring travel and rack, a hub force and
//! moment do work on each elastic coordinate. Its extension moves and turns the upright. Summing
//! the outer products gives a reciprocal compliance matrix, including the coupling between forces
//! and rotations. All directions are in ISO car axes at design height. The slopes stay those of the
//! design height through travel, steer, damage and heat, and bush torsion and flex of the arms and
//! the column are left out.

mod links;

use crate::kinematics::{Pose, Source};
use crate::suspension::Corner;
use crate::turn;
use glam::{DVec3, Mat3, Vec3};
use rbr_car_spec::{
    linkage::eliminate,
    parts::{AxleGeometry, Bushings},
};

/// Incremental force (N) and moment (N m) about the wheel centre in car axes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Load {
    pub force: Vec3,
    pub moment: Vec3,
}

/// Wheel centre motion in car axes, m and rad, relative to the rigid linkage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Deflection {
    pub translation: Vec3,
    pub rotation: Vec3,
}

impl Deflection {
    fn from_components(v: [f64; 6]) -> Self {
        let [x, y, z, a, b, c] = v.map(|x| x as f32);
        Self { translation: Vec3::new(x, y, z), rotation: Vec3::new(a, b, c) }
    }
}

// Reflection in the car's mid plane reverses the axial vectors' other two signs.
const MIRROR: Vec3 = Vec3::new(1.0, -1.0, 1.0);

#[derive(Clone, Copy, Default)]
struct Mode {
    motion: [f64; 6],
    compliance: f64,
}

struct Compliance([[f64; 6]; 6]);

impl Compliance {
    fn new(modes: &[Mode]) -> Result<Self, String> {
        let mut matrix = [[0.0; 6]; 6];
        for mode in modes {
            for (row, a) in matrix.iter_mut().zip(mode.motion) {
                for (cell, b) in row.iter_mut().zip(mode.motion) {
                    *cell += a * b * mode.compliance;
                }
            }
        }
        // Even a unit force or torque must stay within the small-displacement regime.
        // This also rejects ill-conditioned data before a time step can lose the damping term.
        for (i, row) in matrix.iter().enumerate() {
            let limit = if i < 3 { MAX_SHIFT } else { MAX_TURN };
            if !row[i].is_finite() || row[i] > limit {
                return Err("wheel compliance outside the small-motion range".into());
            }
        }
        Ok(Self(matrix))
    }

    fn response(&self, load: Load) -> [f64; 6] {
        let [x, y, z] = load.force.to_array();
        let [a, b, c] = load.moment.to_array();
        let w = [x, y, z, a, b, c].map(f64::from);
        self.0.map(|row| row.iter().zip(w).map(|(k, f)| k * f).sum())
    }
}

/// The motion applied to a corner this step. Both ends of the step enter the wheel momentum balance.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    pub displacement: Deflection,
    pub velocity: Deflection,
    pub(crate) opening: Vec3,
    pub(crate) previous_turn: Mat3,
    turn: Mat3,
}

impl Motion {
    pub(crate) fn apply(&self, mut pose: Pose) -> Pose {
        // At fixed deflection, moving the rack still moves the centre by the rigid linkage's
        // derivative, but the axis of its rotation turns with the upright. Express both as
        // one steering screw so the torque at the rack still follows virtual work.
        let velocity = pose.steer_axis.cross(pose.centre - pose.steer_point) + pose.steer_axis * pose.steer_pitch;
        pose.centre += self.displacement.translation;
        pose.steer_axis = self.turn * pose.steer_axis;
        pose.steer_pitch = pose.steer_axis.dot(velocity);
        pose.steer_point = pose.centre + pose.steer_axis.cross(velocity);
        pose.spin_axis = self.turn * pose.spin_axis;
        pose.spin_rate = self.turn * pose.spin_rate;
        pose.other.spin_rate = self.turn * pose.other.spin_rate;
        pose
    }

    /// The bearing frees spin. Only the perpendicular components swing the patch about the hub.
    pub(crate) fn wheel_turn(&self, axis: Vec3) -> Vec3 {
        let w = self.velocity.rotation;
        w - axis * axis.dot(w)
    }

    fn update(&mut self, displacement: Deflection, velocity: Deflection) {
        self.previous_turn = self.turn;
        self.opening = self.velocity.translation;
        self.displacement = displacement;
        self.velocity = velocity;
        self.turn = crate::car::matrix(turn::by(displacement.rotation.as_dvec3()));
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct State {
    displacement: [f64; 6],
    velocity: [f64; 6],
}

/// A wheel model acts on the two sides separately. A common axle model takes both loads at the
/// midpoint and returns the motion of the same rigid member at each hub.
pub(crate) struct Axle {
    compliance: Compliance,
    time_constant: f64,
    half_track: Option<f32>,
    inertia: [[[f64; 6]; 6]; 2],
    pub(crate) preload: [f32; 2],
    state: [State; 2],
    pub(crate) loads: [Load; 2],
}

// Settings of ours: the most the bushes may move a hub, m and rad, before the whole response is scaled back. A driven
// car stays far inside (a WRC car's rear toe gives under 0.1 degrees); a crash can exceed the loads for which a linear
// slope is useful. The static rig stays linear so its slopes stay testable.
const MAX_SHIFT: f64 = 0.02;
const MAX_TURN: f64 = 0.08;

impl Axle {
    pub(crate) fn build(
        g: &AxleGeometry,
        centre: Option<DVec3>,
        corners: [&Corner; 2],
        preload: [f32; 2],
    ) -> Result<Option<Box<Self>>, String> {
        let Some(input) = &g.bushings else { return Ok(None) };
        let both = |source| corners.iter().all(|c| c.kin.source == source);
        let mut half_track = None;
        let (time_constant, modes) = match input {
            Bushings::Wheel { time_constant, modes } | Bushings::Axle { time_constant, modes } => {
                if matches!(input, Bushings::Axle { .. }) {
                    let track = g.track.ok_or("common bushings need the axle track")? as f32;
                    if !track.is_finite() || track <= 0.0 {
                        return Err("bushing track must be positive".into());
                    }
                    half_track = Some(0.5 * track);
                } else if both(Source::LiveAxle) {
                    return Err("a live axle needs common axle bushings".into());
                }
                let mut built = Vec::new();
                for m in modes {
                    let [x, y, z] = m.translation;
                    let [a, b, c] = m.rotation;
                    let motion = [x, y, z, a, b, c];
                    if m.stiffness <= 0.0 || !m.stiffness.is_finite() || motion == [0.0; 6] {
                        return Err("a bushing mode needs a direction and positive stiffness".into());
                    }
                    built.push(Mode { motion, compliance: m.stiffness.recip() });
                }
                (*time_constant, built)
            }
            Bushings::Links { time_constant, stiffness } => {
                if !both(Source::MultiLink) {
                    return Err("link bushes require two working multilink corners".into());
                }
                let rods = g.wheel_links.ok_or("missing wheel links")?;
                (*time_constant, links::modes(rods, centre.ok_or("missing wheel centre")?, *stiffness)?.to_vec())
            }
            Bushings::Wishbone { time_constant, arms, ball_stiffness, bearing_compliance } => {
                if !both(Source::Wishbone) {
                    return Err("wishbone bushes require two working wishbone corners".into());
                }
                let rods = g.wishbone_links().ok_or("missing wishbone points")?;
                let mut built =
                    links::wishbone_modes(rods, centre.ok_or("missing wheel centre")?, *arms, *ball_stiffness)?
                        .to_vec();
                if !bearing_compliance.is_finite() || *bearing_compliance < 0.0 {
                    return Err("bearing compliance must be finite and nonnegative".into());
                }
                for i in [3, 5] {
                    let mut motion = [0.0; 6];
                    motion[i] = 1.0;
                    built.push(Mode { motion, compliance: *bearing_compliance });
                }
                (*time_constant, built)
            }
        };
        if !time_constant.is_finite() || time_constant <= 0.0 || modes.is_empty() {
            return Err("bushings need a positive time constant and at least one mode".into());
        }
        let compliance = Compliance::new(&modes)?;
        if compliance.0 == [[0.0; 6]; 6] {
            return Ok(None);
        }
        if !preload.iter().all(|f| f.is_finite()) {
            return Err("bushings need finite static wheel loads".into());
        }
        let mass = corners.map(|c| f64::from(c.unsprung_mass));
        // C M for the implicit solve. The hubs are point masses. A shared axle also has
        // yaw and roll inertia, coupled to translation when the two hub masses differ.
        let inertia = mass.map(|m| {
            compliance.0.map(|row| {
                let [x, y, z, a, _, c] = row;
                if let Some(half) = half_track {
                    let t = f64::from(half);
                    let total = mass[0] + mass[1];
                    let first = t * (mass[0] - mass[1]);
                    let second = t * t * total;
                    [
                        x * total - c * first,
                        y * total,
                        z * total + a * first,
                        a * second + z * first,
                        0.0,
                        c * second - x * first,
                    ]
                } else {
                    [m * x, m * y, m * z, 0.0, 0.0, 0.0]
                }
            })
        });
        Ok(Some(Box::new(Self {
            compliance,
            time_constant,
            half_track,
            inertia,
            preload,
            state: Default::default(),
            loads: Default::default(),
        })))
    }

    pub(crate) fn reset(&mut self) {
        self.state = Default::default();
        self.loads = Default::default();
    }

    fn targets(&self, [left, right]: [Load; 2]) -> [[f64; 6]; 2] {
        if let Some(y) = self.half_track {
            let at_centre = Load {
                force: left.force + right.force,
                moment: left.moment + right.moment + (Vec3::Y * y).cross(left.force - right.force),
            };
            [self.compliance.response(at_centre), [0.0; 6]]
        } else {
            // Integrate both sides in the left wheel's coordinates.
            let reflected = Load { force: MIRROR * right.force, moment: -MIRROR * right.moment };
            [left, reflected].map(|load| self.compliance.response(load))
        }
    }

    fn ends(&self, pair: [[f64; 6]; 2]) -> [Deflection; 2] {
        let [left, right] = pair.map(Deflection::from_components);
        if let Some(y) = self.half_track {
            let offset = left.rotation.cross(Vec3::Y * y);
            [offset, -offset].map(|v| Deflection { translation: left.translation + v, ..left })
        } else {
            [left, Deflection { translation: MIRROR * right.translation, rotation: -MIRROR * right.rotation }]
        }
    }

    pub(crate) fn static_response(&self, loads: [Load; 2]) -> [Deflection; 2] {
        self.ends(self.targets(loads))
    }

    pub(crate) fn advance(&mut self, dt: f32, corners: &mut [Corner], resets: &mut u32) {
        let targets = self.targets(self.loads);
        // Scale the whole response together, including both ends of a shared member.
        let limits = self
            .ends(targets)
            .map(|d| (d.translation.length() as f64 / MAX_SHIFT).max(d.rotation.length() as f64 / MAX_TURN).max(1.0));
        let dt = f64::from(dt);
        for (i, state) in self.state.iter_mut().enumerate() {
            // Backward Euler for Kelvin-Voigt mounts with hub inertia:
            // x + (dt + damping/stiffness) v = C (load - M (v - v_old) / dt).
            let scale = if self.half_track.is_some() {
                if i == 1 {
                    break;
                }
                limits[0].max(limits[1])
            } else {
                limits[i]
            };
            let old = state.velocity;
            let x = state.displacement;
            let target = targets[i];
            let mut rows = [[0.0; 7]; 6];
            for (j, row) in rows.iter_mut().enumerate() {
                row[6] = target[j] / scale - x[j];
                for (k, &inertia) in self.inertia[i][j].iter().enumerate() {
                    row[k] = inertia / dt;
                    row[6] += row[k] * old[k];
                }
                row[j] += dt + self.time_constant;
            }
            if let Some(v) = eliminate(&mut rows).filter(|v| v.iter().all(|n| n.is_finite())) {
                state.velocity = v;
                state.displacement = std::array::from_fn(|j| x[j] + dt * v[j]);
            } else {
                *resets += 1;
                *state = State::default();
            }
        }
        let x = self.ends(self.state.map(|s| s.displacement));
        let v = self.ends(self.state.map(|s| s.velocity));
        for (i, c) in corners.iter_mut().enumerate() {
            c.bushing.get_or_insert_default().update(x[i], v[i]);
        }
    }
}
