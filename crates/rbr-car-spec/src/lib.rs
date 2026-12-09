//! ReRBR's own description of a car (experimental, proof of concept): what the car physically **is**, in SI units, with
//! no physics engine's names or limits. A source (an Assetto Corsa car, later a DiRT or a hand-made one) is converted
//! into a [`CarSpec`]; an adapter turns the spec into what a physics runs (today NGP's pack). The spec is readable JSON
//! with a [`VERSION`].
//!
//! **Units**: metres, kilograms, seconds, newtons, newton-metres, watts; rates in N/m, damping in N s/m, inertia in
//! kg m². Angles are in degrees where a field says so. Engine speed is rpm.
//!
//! **Frame** (every position in a version 1 spec; a version 2 car says where the ground is, `car::Car::reference`): right-handed, `x` forward, `y` left, `z` up (ISO 8855 / SAE J670). The origin
//! is on the ground plane (`z = 0` is the plane the tyres stand on), on the car's centre plane (`y = 0`), on the rear
//! axle's centre line (`x = 0`); the front axle is at `x = wheelbase`. A wheel's hardpoints are given for the **left**
//! wheel (`y > 0`); the right wheel is the mirror (`y` negated).
//!
//! This is the first version of the format. [`car`] is the second (`notes/car-model.md`): provenance, curves, a
//! namespace per simulator; it reads this one's files.
//!
//! Optional fields are `None` where the source does not say; an adapter then keeps what its target already has, and
//! says so.
//! The rules that derive a few of the values from others are in [`derive`].
use serde::{Deserialize, Serialize};
use std::path::Path;

pub mod car;
pub mod derive;
pub mod parts;

/// The file format's version. A file with another version is refused.
pub const VERSION: u32 = 1;

/// A point `[x, y, z]` in the spec's frame, metres.
pub type Point = [f64; 3];

/// A car.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarSpec {
    /// [`VERSION`].
    pub version: u32,
    /// The car's name (the source's folder name): an identifier, not a label.
    pub name: String,
    pub body: Body,
    pub front: Axle,
    pub rear: Axle,
    /// The tyre model the car runs on.
    pub tyre_model: TyreModel,
    pub engine: Engine,
    pub driveline: Driveline,
    pub brakes: Brakes,
    pub aero: Aero,
    pub steering: Steering,
}

/// Which tyre model the car's tyres use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TyreModel {
    /// The tyre model of the physics the project ran first (the grip stays that physics' own).
    Ngp,
    /// ReRBR's brush tyre model.
    Brush,
}

/// The body: masses and sizes of the car as a whole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// Total mass with driver and fuel as the source gives it, kg.
    pub mass: f64,
    /// Moments of inertia about the centre of gravity, kg m²: `[roll (about x), pitch (about y), yaw (about z)]`.
    pub inertia: [f64; 3],
    /// Longitudinal position of the centre of gravity, m ahead of the rear axle (`x`; the front weight share is
    /// `cg_x / wheelbase`).
    pub cg_x: f64,
    /// Distance between the axles, m.
    pub wheelbase: f64,
    /// Drag area `Cd x A`, m².
    pub drag_area: f64,
    /// Frontal area `A` (the outline's projection on the plane across the car), m². `None` where unknown.
    pub frontal_area: Option<f64>,
}

/// What kind of suspension an axle has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuspensionKind {
    /// A strut (MacPherson) with a lower arm.
    Strut,
    /// Two arms per wheel.
    DoubleWishbone,
    /// A rigid axle across both wheels.
    LiveAxle,
    /// Anything else (multi-link, a source's own rigid-body linkage): its hardpoints are not recorded.
    Other,
}

/// A fast damping stage: the damper's rate above a wheel speed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FastDamping {
    /// Damping above the threshold, N s/m (at the wheel).
    pub rate: f64,
    /// The wheel's vertical speed above which `rate` replaces the slow damping, m/s.
    pub threshold: f64,
}

/// The two fixed points of a track rod (the steering arm).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackRod {
    /// The end on the body (the rack), m.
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

/// An axle's hardpoints at rest (static ride height, wheels straight), for the left wheel.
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

/// A tyre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tyre {
    /// Section width, m.
    pub width: f64,
    /// Unloaded outer radius, m.
    pub radius: f64,
    /// The rim's radius, m.
    pub rim_radius: f64,
}

/// One axle: its suspension, springs, dampers and tyres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Axle {
    pub kind: SuspensionKind,
    /// The source's own name for the linkage (informational).
    pub kind_name: String,
    /// Hardpoints; `None` for a kind whose linkage is not recorded.
    pub hardpoints: Option<Hardpoints>,
    /// Distance between the two wheels' centres, m.
    pub track: f64,
    /// Spring rate at the wheel, N/m; `None` where the source gives only a spring on a lever of unknown ratio.
    pub spring_rate: Option<f64>,
    /// Slow bump (compression) damping at the wheel, N s/m; `None` as the spring.
    pub bump_damping: Option<f64>,
    /// Slow rebound damping at the wheel, N s/m; `None` as the spring.
    pub rebound_damping: Option<f64>,
    /// Fast bump damping stage.
    pub fast_bump: Option<FastDamping>,
    /// Fast rebound damping stage.
    pub fast_rebound: Option<FastDamping>,
    /// Anti-roll bar rate: the force at the wheels per metre of the two sides' travel difference, N/m. `None` without one.
    pub anti_roll_bar: Option<f64>,
    /// Bump stop (rubber) rate, N/m; `None` where there is none.
    pub bump_stop_rate: Option<f64>,
    /// Static camber at rest, degrees (negative: the top leans in).
    pub static_camber_deg: f64,
    /// Static toe-out, m, as the source states it (the length by which the wheels' rear edges are closer than their
    /// front edges, for a toe-in negative). Recorded, not used by the NGP adapter (the geometry fixes the toe).
    pub toe_out: f64,
    /// Unsprung mass of one wheel with its hub, brake and the arms' share, kg.
    pub hub_mass: f64,
    pub tyre: Tyre,
}

/// The engine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Engine {
    /// Torque at full throttle, with the boost of a turbo: `[rpm, N·m]` knots, ascending rpm, linear between.
    pub torque_curve: Vec<[f64; 2]>,
    /// Idle speed, rpm.
    pub idle_rpm: f64,
    /// The rev limiter, rpm.
    pub rev_limit_rpm: f64,
    /// Rotating inertia of the engine (crank, flywheel), kg m².
    pub inertia: f64,
    /// Swept volume of all cylinders, m³; `None` where unknown.
    pub displacement: Option<f64>,
    /// Engine mass, kg; `None` where unknown.
    pub mass: Option<f64>,
}

/// Which wheels a differential joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffPosition {
    /// Between the two front wheels (an all-wheel-drive car).
    Front,
    /// Between the front and the rear axle.
    Centre,
    /// Between the two rear wheels (an all-wheel-drive car).
    Rear,
    /// The one driven axle's (a front- or rear-wheel-drive car).
    Axle,
}

/// A differential.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diff {
    pub position: DiffPosition,
    /// Locking under power, 0 (open) to 1 (locked): the share of the torque that can be sent to the slower side.
    pub power_lock: f64,
    /// Locking under coast, same scale.
    pub coast_lock: f64,
    /// The locking torque at rest, N·m.
    pub preload: f64,
}

/// Which wheels the engine drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Fwd,
    Rwd,
    Awd,
}

/// The gearbox, final drive and differentials.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Driveline {
    pub layout: Layout,
    /// The forward gears' ratios, engine to the final drive's input, first gear first (more than 1: a reduction).
    pub gear_ratios: Vec<f64>,
    /// Reverse's ratio (its magnitude; 0 where the source gives none).
    pub reverse_ratio: f64,
    /// The final drive's ratio.
    pub final_drive: f64,
    pub diffs: Vec<Diff>,
    /// The share of the torque sent to the front axle of an all-wheel-drive car (0 to 1); `None` where not stated.
    pub awd_front_share: Option<f64>,
}

/// The brakes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brakes {
    /// The most brake torque the car can make at the wheels (all four), N·m.
    pub max_torque: f64,
    /// The front axle's share of it, 0 to 1.
    pub front_share: f64,
    /// The handbrake's torque on the rear axle (both wheels), N·m; 0 where none.
    pub handbrake_torque: f64,
    /// Outer radius of a brake disc, m, per axle `[front, rear]`; `None` where unknown.
    pub disc_radius: Option<[f64; 2]>,
    /// Mass of one brake disc, kg, per axle `[front, rear]`; `None` where unknown.
    pub disc_mass: Option<[f64; 2]>,
}

/// Downforce at a stated speed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Downforce {
    /// The speed the forces are given at, m/s (the force grows with its square).
    pub reference_speed: f64,
    /// Downforce on the front axle at the reference speed, N.
    pub front: f64,
    /// Downforce on the rear axle at the reference speed, N.
    pub rear: f64,
}

/// Aerodynamics beyond the drag area.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aero {
    /// `None` where the source has no aerodynamic data.
    pub downforce: Option<Downforce>,
}

/// The steering.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Steering {
    /// The steering wheel's angle at full lock, one side, degrees; `None` where the source does not say.
    pub lock_deg: Option<f64>,
    /// Steering wheel angle over road wheel angle (a magnitude); `None` where unknown.
    pub ratio: Option<f64>,
}

impl CarSpec {
    /// Peak engine power, W, over the torque curve's own knots and every 100 rpm up to the limiter.
    pub fn peak_power(&self) -> f64 {
        self.engine.peak_power()
    }

    /// Reads a spec from JSON text; refuses another [`VERSION`].
    pub fn from_json(text: &str) -> Result<CarSpec, String> {
        let spec: CarSpec = serde_json::from_str(text).map_err(|e| format!("car spec: {e}"))?;
        if spec.version != VERSION {
            return Err(format!("car spec version {} (this build reads {VERSION})", spec.version));
        }
        Ok(spec)
    }

    /// The spec as readable (indented) JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a spec is plain data") + "\n"
    }

    pub fn read(path: &Path) -> Result<CarSpec, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        CarSpec::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.to_json()).map_err(|e| format!("{}: {e}", path.display()))
    }
}

impl Engine {
    /// Torque (N·m) at `rpm`: the curve's linear interpolation, its ends held.
    pub fn torque_at(&self, rpm: f64) -> f64 {
        let c = &self.torque_curve;
        match c.iter().position(|k| k[0] >= rpm) {
            None => c.last().map_or(0.0, |k| k[1]),
            Some(0) => c[0][1],
            Some(i) => {
                let (a, b) = (c[i - 1], c[i]);
                if b[0] == a[0] {
                    b[1]
                } else {
                    a[1] + (b[1] - a[1]) * (rpm - a[0]) / (b[0] - a[0])
                }
            }
        }
    }

    /// Peak torque, N·m, and its rpm.
    pub fn peak_torque(&self) -> (f64, f64) {
        self.torque_curve.iter().fold((0.0, 0.0), |b, k| if k[1] > b.0 { (k[1], k[0]) } else { b })
    }

    /// Peak power, W, over the curve's knots and every 100 rpm up to the limiter.
    pub fn peak_power(&self) -> f64 {
        let steps = (self.rev_limit_rpm / 100.0).floor() as i64;
        let rpms = self.torque_curve.iter().map(|k| k[0]).chain((0..=steps).map(|k| k as f64 * 100.0));
        rpms.filter(|r| *r <= self.rev_limit_rpm)
            .map(|rpm| self.torque_at(rpm) * rpm * std::f64::consts::TAU / 60.0)
            .fold(0.0, f64::max)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample() -> CarSpec {
        let tyre = Tyre { width: 0.2, radius: 0.31, rim_radius: 0.21 };
        let axle = |k| Axle {
            kind: k,
            kind_name: "STRUT".into(),
            hardpoints: Some(Hardpoints {
                lower_pivots: [[0.2, 0.3, 0.2], [-0.1, 0.3, 0.2]],
                lower_ball_joint: [0.1, 0.7, 0.2],
                upper: None,
                strut: Some(Strut { top: [0.1, 0.5, 0.7], bottom: [0.1, 0.7, 0.4] }),
                track_rod: TrackRod { inner: [0.0, 0.2, 0.3], outer: [0.0, 0.7, 0.3] },
            }),
            track: 1.5,
            spring_rate: Some(30000.0),
            bump_damping: Some(2000.0),
            rebound_damping: Some(3000.0),
            fast_bump: Some(FastDamping { rate: 900.0, threshold: 0.1 }),
            fast_rebound: None,
            anti_roll_bar: Some(8000.0),
            bump_stop_rate: None,
            static_camber_deg: -2.0,
            toe_out: 0.001,
            hub_mass: 30.0,
            tyre,
        };
        CarSpec {
            version: VERSION,
            name: "test".into(),
            body: Body {
                mass: 1100.0,
                inertia: [400.0, 1500.0, 1600.0],
                cg_x: 1.1,
                wheelbase: 2.5,
                drag_area: 0.7,
                frontal_area: Some(2.0),
            },
            front: axle(SuspensionKind::Strut),
            rear: axle(SuspensionKind::LiveAxle),
            tyre_model: TyreModel::Ngp,
            engine: Engine {
                torque_curve: vec![[1000.0, 100.0], [4000.0, 200.0], [7000.0, 150.0]],
                idle_rpm: 1000.0,
                rev_limit_rpm: 7000.0,
                inertia: 0.2,
                displacement: Some(0.002),
                mass: None,
            },
            driveline: Driveline {
                layout: Layout::Fwd,
                gear_ratios: vec![3.5, 2.0, 1.3, 1.0],
                reverse_ratio: 3.3,
                final_drive: 4.1,
                diffs: vec![Diff { position: DiffPosition::Axle, power_lock: 0.4, coast_lock: 0.2, preload: 20.0 }],
                awd_front_share: None,
            },
            brakes: Brakes {
                max_torque: 3000.0,
                front_share: 0.65,
                handbrake_torque: 800.0,
                disc_radius: None,
                disc_mass: None,
            },
            aero: Aero { downforce: Some(Downforce { reference_speed: 41.7, front: 100.0, rear: 200.0 }) },
            steering: Steering { lock_deg: Some(450.0), ratio: None },
        }
    }

    #[test]
    fn a_spec_round_trips_through_json() {
        let spec = sample();
        let text = spec.to_json();
        assert!(text.contains("\"version\": 1") && text.contains("\"tyre_model\": \"ngp\""), "{text}");
        assert_eq!(CarSpec::from_json(&text).unwrap(), spec);
    }

    #[test]
    fn another_version_is_refused() {
        let text = sample().to_json().replace("\"version\": 1", "\"version\": 2");
        assert!(CarSpec::from_json(&text).unwrap_err().contains("version 2"));
    }

    #[test]
    fn torque_is_interpolated_and_power_peaks_between_the_knots() {
        let e = sample().engine;
        assert_eq!(e.torque_at(2500.0), 150.0);
        assert_eq!(e.torque_at(9000.0), 150.0);
        assert_eq!(e.peak_torque(), (200.0, 4000.0));
        // 200 N·m at 4000 rpm is 83.8 kW; 150 N·m at 7000 rpm is 110 kW.
        assert!((e.peak_power() - 150.0 * 7000.0 * std::f64::consts::TAU / 60.0).abs() < 1.0);
    }
}
