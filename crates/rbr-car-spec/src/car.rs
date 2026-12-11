//! The car description, version 2 (`notes/car-model.md`): what the car physically is, with where each number came from,
//! curves as values, and a namespace per simulator for what only that simulator reads.
//!
//! Version 1 ([`crate::CarSpec`], what the Assetto Corsa converter writes) keeps working beside it: [`Car::from_json`]
//! reads a version 1 file by upgrading it ([`Car::from_v1`]; the hardpoints and the other fields v2 has no place for yet
//! are dropped, so a v1 file is a source to read, not a thing to write back), a version 2 file as it is; any other
//! version is refused.
//!
//! **Everything is optional**: a source says what it knows. **Units** and **frame** as v1 (SI; ISO 8855), except that
//! the origin of a car converted from a simulator's files is that simulator's own (an NGP pack's is about 0.2 m above the
//! ground at its init pose, on the rear axle's `x` and the centre plane), and [`crate::parts::Reference`] says where the
//! ground and the rear axle are in it: every position of a v2 car is relative to its source's origin, never silently to
//! the ground. **Provenance** is a map from a field's name (`mass`, `brakes.wheel.LF.effective_radius`)
//! to its [`Source`], not a wrapper on every number: the numbers stay plain, and a field without an entry has the
//! source of the whole file (`Car::source`). A **layered** value ([`Layered`]) is one value with per-surface overrides,
//! for what a car sets differently on tarmac, gravel and snow (brakes, a default setup's springs).
//!
//! A **namespace** ([`Namespace`]) holds what a core field cannot: a simulator's own files, verbatim, with a hole
//! (`{{field}}`) where the core owns a value. Core plus namespace write that simulator's car back exactly; the core alone
//! is what every other model reads.
use crate::parts::{AxleGeometry, Diffs, Reference, SetupParams, Suspension};
use crate::{Downforce, Layout, Point};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The version of this format; [`crate::VERSION`] is the first one's.
pub const VERSION_2: u32 = 2;

/// Where a number came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Measured on the real car or a rig.
    Measured,
    /// A published figure (a homologation form, a manufacturer's data sheet).
    Published,
    /// Computed from other fields by a named rule.
    Derived(String),
    /// Read from an Assetto Corsa car.
    Ac,
    /// Read from an NGP pack.
    Ngp,
    /// An estimate with no source.
    Guess,
}

/// An axis of a curve: what it is and its unit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Axis {
    pub name: String,
    pub unit: String,
}

impl Axis {
    pub fn new(name: &str, unit: &str) -> Axis {
        Axis { name: name.into(), unit: unit.into() }
    }
}

/// A one-dimensional table: `y` against `x`, linear between the knots, ends held. `x` ascends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub x: Axis,
    pub y: Axis,
    pub points: Vec<[f64; 2]>,
}

impl Curve {
    pub fn at(&self, x: f64) -> f64 {
        let p = &self.points;
        match p.iter().position(|k| k[0] >= x) {
            None => p.last().map_or(0.0, |k| k[1]),
            Some(0) => p[0][1],
            Some(i) if p[i][0] == p[i - 1][0] => p[i][1],
            Some(i) => p[i - 1][1] + (p[i][1] - p[i - 1][1]) * (x - p[i - 1][0]) / (p[i][0] - p[i - 1][0]),
        }
    }

    /// The largest `y` and its `x`.
    pub fn peak(&self) -> Option<(f64, f64)> {
        self.points.iter().fold(None, |b: Option<(f64, f64)>, k| match b {
            Some(b) if b.0 >= k[1] => Some(b),
            _ => Some((k[1], k[0])),
        })
    }
}

/// A two-dimensional table: `z` over a grid of `x` (columns) and `y` (rows), bilinear, edges held.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve2 {
    pub x: Axis,
    pub y: Axis,
    pub z: Axis,
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    /// `values[row][column]`, `ys.len()` rows of `xs.len()`.
    pub values: Vec<Vec<f64>>,
}

impl Curve2 {
    /// The cell (index, fraction) of `v` on an ascending grid.
    fn cell(grid: &[f64], v: f64) -> (usize, f64) {
        match grid.iter().position(|g| *g >= v) {
            None => (grid.len().saturating_sub(1), 0.0),
            Some(0) => (0, 0.0),
            Some(i) if grid[i] == grid[i - 1] => (i, 0.0),
            Some(i) => (i - 1, (v - grid[i - 1]) / (grid[i] - grid[i - 1])),
        }
    }

    pub fn at(&self, x: f64, y: f64) -> f64 {
        let ((c, fx), (r, fy)) = (Self::cell(&self.xs, x), Self::cell(&self.ys, y));
        let v = |r: usize, c: usize| self.values[r.min(self.ys.len() - 1)][c.min(self.xs.len() - 1)];
        let top = v(r, c) + (v(r, c + 1) - v(r, c)) * fx;
        let bottom = v(r + 1, c) + (v(r + 1, c + 1) - v(r + 1, c)) * fx;
        top + (bottom - top) * fy
    }
}

/// A value with per-surface overrides: the value the car has on a surface is its override, else the base.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layered {
    pub base: Option<f64>,
    /// By surface name (`tarmac`, `gravel`, `snow`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, f64>,
}

impl Layered {
    pub fn on(&self, surface: &str) -> Option<f64> {
        self.overrides.get(surface).copied().or(self.base)
    }

    pub fn is_empty(&self) -> bool {
        self.base.is_none() && self.overrides.is_empty()
    }
}

/// One simulator's own files: verbatim text with a hole where the core owns a value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Namespace {
    pub files: Vec<NsFile>,
}

/// A file of a namespace. `lines` joined by `\n` is the text, with each `{{field}}` standing for the value of the core's
/// field of that name as the simulator writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NsFile {
    /// The path inside the car's folder, `/` separated.
    pub name: String,
    /// `latin1` where the file's bytes are not UTF-8 (each byte one character), else absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    pub lines: Vec<String>,
}

/// The engine.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Engine {
    /// Torque at full throttle against rpm, N·m.
    pub torque: Option<Curve>,
    pub idle_rpm: Option<f64>,
    pub rev_limit_rpm: Option<f64>,
    /// Rotating inertia of the engine, kg m².
    pub inertia: Option<f64>,
    /// Swept volume of all cylinders, m³.
    #[serde(default)]
    pub displacement: Option<f64>,
    /// Closed-throttle braking torque at the rev limit, as a share of the peak torque, dimensionless: with the
    /// throttle shut the engine brakes by this share at the limit, tapering with speed (the curve model's shape).
    #[serde(default)]
    pub brake_coefficient: Option<f64>,
    /// The throttle's total inlet area, m².
    #[serde(default)]
    pub inlet_area: Option<f64>,
    /// The share of full torque kept while a shift cut runs, dimensionless (0..1): the cut drops the rest.
    #[serde(default)]
    pub torque_cut: Option<f64>,
    /// The engine is turbocharged. For an NGP pack a derived view over its engine-type word (the key itself
    /// stays in the namespace, packed with bits that are not this engine's meaning).
    #[serde(default)]
    pub turbo: Option<bool>,
    /// Engine mass, kg.
    #[serde(default)]
    pub mass: Option<f64>,
}

/// The gearbox, final drive and what the engine's power loses on the way.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Driveline {
    pub layout: Option<Layout>,
    /// Share of the engine's power reaching the wheels, 0 to 1.
    pub efficiency: Option<f64>,
    /// Inertia of the gearbox's input and output side, kg m².
    pub gearbox_inertia: Option<[f64; 2]>,
    /// The forward gears, first first (a reduction above 1).
    pub gear_ratios: Vec<f64>,
    pub reverse_ratio: Option<f64>,
    /// The final drive's ratio, the drop gear's included.
    pub final_drive: Option<f64>,
    /// The share of the engine's torque the rear axle gets at the centre coupling, 0 to 1: a derived view, set for the
    /// all-wheel drives that split by a fixed share.
    pub rear_torque_split: Option<f64>,
    /// The centre, front and rear differentials.
    #[serde(default)]
    pub diffs: Diffs,
    /// How long the gear actuator takes to engage and to disengage a gear, s.
    pub gear_engage_time: Option<f64>,
    pub gear_disengage_time: Option<f64>,
    /// The delay between a shift request and the actuator starting, s.
    pub shift_latency: Option<f64>,
}

/// One wheel's brake.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BrakeWheel {
    /// The radius the pad's force acts at, m.
    pub effective_radius: Layered,
    /// The caliper's piston area, m².
    pub piston_area: Layered,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Brakes {
    /// The pad's friction at its working temperature.
    pub pad_friction: Option<f64>,
    /// `[left front, right front, left rear, right rear]`.
    pub wheels: [BrakeWheel; 4],
    /// The line pressure at full pedal, Pa, `[front, rear]`.
    pub max_pressure: [Layered; 2],
    /// The most brake torque the car can make at the wheels (all four), N·m, as a source states it.
    #[serde(default)]
    pub total_torque: Option<f64>,
    /// The front axle's share of `total_torque`, 0 to 1.
    #[serde(default)]
    pub front_share: Option<f64>,
    /// The handbrake's torque on the rear axle (both wheels), N·m.
    #[serde(default)]
    pub handbrake_torque: Option<f64>,
    /// Outer radius of a brake disc, m, per axle `[front, rear]`.
    #[serde(default)]
    pub disc_radius: [Option<f64>; 2],
    /// Mass of one brake disc, kg, per axle `[front, rear]`.
    #[serde(default)]
    pub disc_mass: [Option<f64>; 2],
}

impl Brakes {
    /// A wheel's most brake torque on `surface`: friction × pressure × piston area × effective radius, N·m; `None` where a
    /// factor is missing.
    pub fn max_torque(&self, wheel: usize, surface: &str) -> Option<f64> {
        let w = &self.wheels[wheel];
        Some(
            self.pad_friction?
                * self.max_pressure[wheel / 2].on(surface)?
                * w.piston_area.on(surface)?
                * w.effective_radius.on(surface)?,
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aero {
    pub drag_coefficient: Option<f64>,
    /// The frontal area `drag_coefficient` is taken over, m².
    pub frontal_area: Option<f64>,
    /// The drag area (Cd x A), m², when a source states it without a frontal area (AC's `[AERO]` drag with no
    /// outline measured): a coarser level of the same description, unset when the coefficient and area are known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drag_area: Option<f64>,
    pub downforce: Option<Downforce>,
}

impl Aero {
    /// The drag area, m²: the coefficient times the area where both are known, else the stated drag area.
    pub fn cd_a(&self) -> Option<f64> {
        match (self.drag_coefficient, self.frontal_area) {
            (Some(cd), Some(a)) => Some(cd * a),
            _ => self.drag_area,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Steering {
    /// The steering wheel's angle from centre to full lock, one side, radians. (The road wheels' lock is not
    /// this: it follows from the rack travel at full lock through the linkage, per wheel.)
    pub steering_wheel_lock_rad: Option<f64>,
    /// The rack's travel for one turn of the steering wheel, m.
    pub rack_travel_per_turn: Option<f64>,
    /// Steering wheel angle over road wheel angle (a magnitude), as a source states it.
    #[serde(default)]
    pub ratio: Option<f64>,
}

/// One axle's tyre size (radius included, where a source gives different tyres front and rear): the wheel
/// the car fits. Its outer radius is the unloaded radius (carcass plus tread where a source states both);
/// deflection under load is the tyre model's, not stated here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TyreAxle {
    /// Section width, m.
    pub width: Option<f64>,
    /// Unloaded outer radius, m.
    pub radius: Option<f64>,
    /// The rim's radius, m.
    pub rim_radius: Option<f64>,
    /// Carcass radius, m (the outer radius less the tread depth, where a source states both).
    pub carcass_radius: Option<f64>,
    /// Tread depth, m, new.
    pub tread_depth: Option<f64>,
    /// Tread width, m (the contact tread's width, where a source states it apart from the section width).
    pub tread_width: Option<f64>,
}

impl Steering {
    /// The steering wheel's turns from centre to full lock (one side): the lock angle over 2π.
    pub fn turns_to_full_lock(&self) -> Option<f64> {
        self.steering_wheel_lock_rad.map(|r| r / std::f64::consts::TAU)
    }

    /// The rack's travel from centre at full lock, m: turns to full lock times the travel per turn. This is
    /// the steering target's magnitude at full input; the road-wheel angle it gives is the linkage's to solve.
    pub fn rack_travel_at_full_lock(&self) -> Option<f64> {
        Some(self.turns_to_full_lock()? * self.rack_travel_per_turn?)
    }
}

/// One wheel's suspension values at its spring and damper, as the car's default setup has them. Rates are at the element
/// the source gives (the wheel for AC), in N/m and N s/m.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Corner {
    /// Mass of the wheel with its hub and the arms' share, kg.
    pub unsprung_mass: Option<f64>,
    pub spring_rate: Layered,
    pub bump_damping: Layered,
    pub rebound_damping: Layered,
    /// The fast bump stage: rate above the threshold speed.
    pub fast_bump_damping: Layered,
    pub fast_bump_threshold: Layered,
    /// The main spring's free length along the strut as the setup has it, m (the strut travel at which its
    /// force is zero in the main branch, offset by `helper_spring_min_length`).
    #[serde(default)]
    pub spring_free_length: Layered,
    /// The helper spring's minimum length along the strut as the setup has it, m.
    #[serde(default)]
    pub helper_spring_min_length: Layered,
    /// The helper spring's length along the strut as the source has it, m.
    #[serde(default)]
    pub helper_spring_length: Layered,
    /// The helper spring's rate, N/m.
    #[serde(default)]
    pub helper_spring_rate: Layered,
    /// Where the bump rubber engages, in the strut coordinate (`platform_height` + strut travel), m.
    #[serde(default)]
    pub bump_stop_pos: Layered,
    /// Where the droop stop engages, in the same strut coordinate, m.
    #[serde(default)]
    pub droop_stop_pos: Layered,
    /// The bump rubber's rate at the strut element, N/m, as the source's definition has it (an axle setup
    /// value may override it in a simulator's own init).
    #[serde(default)]
    pub bump_stop_rate: Layered,
    /// The bump rubber's damping at the strut element, N s/m, as the source's definition has it.
    #[serde(default)]
    pub bump_stop_damping: Layered,
}

/// What belongs to a whole axle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AxleSetup {
    /// N/m: the force on the bar per metre of the two sides' travel difference.
    pub anti_roll_bar: Layered,
    pub bump_stop_rate: Layered,
    /// The bump stop's damping in bump, N s/m, as the setup has it (overrides the corner's rubber damping
    /// in a simulator's own init, where it gives one).
    #[serde(default)]
    pub bump_stop_damping: Layered,
    /// The bump stop's damping in rebound, N s/m, as the setup has it.
    #[serde(default)]
    pub bump_stop_damping_rebound: Layered,
    pub fast_rebound_damping: Layered,
    pub fast_rebound_threshold: Layered,
    /// Static camber at rest, degrees (negative: the top leans in), as a source states it.
    #[serde(default)]
    pub static_camber_deg: Option<f64>,
}

/// A car, version 2.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Car {
    pub version: u32,
    pub name: String,
    /// Its class or group as the source names it (`Rally 2`, `Group B`), when listed: identity, not physics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Its model year, when listed: identity (it picks a headlamp type in the view), not physics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    /// The source of the file as a whole (what a field without an entry in `provenance` has).
    pub source: Option<Source>,
    /// By field name (`mass`, `engine.torque`, `corner.LF.spring_rate`).
    #[serde(default)]
    pub provenance: BTreeMap<String, Source>,
    pub mass: Option<f64>,
    /// About the centre of gravity, kg m²: `[roll (x), pitch (y), yaw (z)]`.
    pub inertia: Option<[f64; 3]>,
    /// The centre of gravity in the frame of [`crate`], m.
    pub cg: Option<Point>,
    pub wheelbase: Option<f64>,
    /// Where the ground and the rear axle are in this car's frame (derived view).
    #[serde(default)]
    pub reference: Reference,
    /// The tyres' unloaded rolling radius, m.
    pub tyre_radius: Option<f64>,
    pub aero: Aero,
    pub engine: Engine,
    pub driveline: Driveline,
    pub brakes: Brakes,
    pub steering: Steering,
    /// `[left front, right front, left rear, right rear]`.
    pub corners: [Corner; 4],
    /// `[front, rear]`.
    pub axles: [AxleSetup; 2],
    /// The suspension geometry, `[left front, right front, left rear, right rear]`.
    #[serde(default)]
    pub suspension: [Suspension; 4],
    /// Per-axle tyre sizes, `[front, rear]`.
    #[serde(default)]
    pub tyres: [TyreAxle; 2],
    /// Per-axle suspension as a source describes it, `[front, rear]`.
    #[serde(default)]
    pub axle_geometry: [AxleGeometry; 2],
    /// The garage's adjustable values.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub setup: SetupParams,
    /// By simulator name (`ngp`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub namespaces: BTreeMap<String, Namespace>,
}

/// The wheels' names in the order of the arrays.
pub const WHEELS: [&str; 4] = ["LF", "RF", "LR", "RR"];

impl Car {
    pub fn new(name: &str) -> Car {
        Car { version: VERSION_2, name: name.into(), ..Car::default() }
    }

    /// Reads version 2 as it is, version 1 upgraded; refuses another version.
    pub fn from_json(text: &str) -> Result<Car, String> {
        #[derive(Deserialize)]
        struct Head {
            version: u32,
        }
        let head: Head = serde_json::from_str(text).map_err(|e| format!("car: {e}"))?;
        match head.version {
            VERSION_2 => serde_json::from_str(text).map_err(|e| format!("car: {e}")),
            crate::VERSION => Ok(Car::from_v1(&crate::CarSpec::from_json(text)?)),
            v => Err(format!("car version {v} (this build reads {} and {VERSION_2})", crate::VERSION)),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a car is plain data") + "\n"
    }

    pub fn read(path: &Path) -> Result<Car, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Car::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.to_json()).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The source of a field: its entry, else the file's.
    pub fn source_of(&self, field: &str) -> Option<&Source> {
        self.provenance.get(field).or(self.source.as_ref())
    }

    /// A version 1 spec as a version 2 car: the fields both have, every one from AC.
    pub fn from_v1(v1: &crate::CarSpec) -> Car {
        let drag_coefficient = v1.body.frontal_area.map(|a| v1.body.drag_area / a);
        let mut car = Car {
            version: VERSION_2,
            name: v1.name.clone(),
            source: Some(Source::Ac),
            mass: Some(v1.body.mass),
            inertia: Some(v1.body.inertia),
            cg: None,
            wheelbase: Some(v1.body.wheelbase),
            tyre_radius: Some(v1.front.tyre.radius),
            aero: Aero {
                drag_coefficient,
                frontal_area: v1.body.frontal_area,
                drag_area: v1.body.frontal_area.is_none().then_some(v1.body.drag_area).filter(|d| *d > 0.0),
                downforce: v1.aero.downforce,
            },
            engine: Engine {
                torque: Some(Curve {
                    x: Axis::new("engine speed", "rpm"),
                    y: Axis::new("torque", "N·m"),
                    points: v1.engine.torque_curve.clone(),
                }),
                idle_rpm: Some(v1.engine.idle_rpm),
                rev_limit_rpm: Some(v1.engine.rev_limit_rpm),
                inertia: Some(v1.engine.inertia),
                displacement: v1.engine.displacement,
                brake_coefficient: None,
                inlet_area: None,
                torque_cut: None,
                turbo: None,
                mass: v1.engine.mass,
            },
            driveline: Driveline {
                layout: Some(v1.driveline.layout),
                gear_ratios: v1.driveline.gear_ratios.clone(),
                reverse_ratio: Some(v1.driveline.reverse_ratio),
                final_drive: Some(v1.driveline.final_drive),
                rear_torque_split: (v1.driveline.layout == crate::Layout::Awd)
                    .then_some(v1.driveline.awd_front_share.map(|s| 1.0 - s))
                    .flatten(),
                ..Driveline::default()
            },
            ..Car::default()
        };
        car.brakes.total_torque = Some(v1.brakes.max_torque);
        car.brakes.front_share = Some(v1.brakes.front_share);
        car.brakes.handbrake_torque = Some(v1.brakes.handbrake_torque);
        car.brakes.disc_radius = match v1.brakes.disc_radius {
            Some([f, r]) => [Some(f), Some(r)],
            None => [None, None],
        };
        car.brakes.disc_mass = match v1.brakes.disc_mass {
            Some([f, r]) => [Some(f), Some(r)],
            None => [None, None],
        };
        car.steering.ratio = v1.steering.ratio;
        for (i, axle) in [&v1.front, &v1.rear].into_iter().enumerate() {
            car.tyres[i] = TyreAxle {
                width: Some(axle.tyre.width),
                radius: Some(axle.tyre.radius),
                rim_radius: Some(axle.tyre.rim_radius),
                ..TyreAxle::default()
            };
            car.axle_geometry[i] = AxleGeometry {
                kind: Some(match axle.kind {
                    crate::SuspensionKind::Strut => crate::parts::SuspensionKind::Strut,
                    crate::SuspensionKind::DoubleWishbone => crate::parts::SuspensionKind::DoubleWishbone,
                    crate::SuspensionKind::LiveAxle => crate::parts::SuspensionKind::LiveAxle,
                    crate::SuspensionKind::Other => crate::parts::SuspensionKind::Other,
                }),
                kind_name: Some(axle.kind_name.clone()),
                track: Some(axle.track),
                hardpoints: axle.hardpoints,
            };
        }
        car.steering.steering_wheel_lock_rad = v1.steering.lock_deg.map(f64::to_radians);
        let layer = |v: Option<f64>| Layered { base: v, ..Layered::default() };
        for (i, axle) in [&v1.front, &v1.rear].into_iter().enumerate() {
            for corner in &mut car.corners[2 * i..2 * i + 2] {
                corner.unsprung_mass = Some(axle.hub_mass);
                corner.spring_rate = layer(axle.spring_rate);
                corner.bump_damping = layer(axle.bump_damping);
                corner.rebound_damping = layer(axle.rebound_damping);
                corner.fast_bump_damping = layer(axle.fast_bump.map(|f| f.rate));
                corner.fast_bump_threshold = layer(axle.fast_bump.map(|f| f.threshold));
            }
            car.axles[i] = AxleSetup {
                anti_roll_bar: layer(axle.anti_roll_bar),
                bump_stop_rate: layer(axle.bump_stop_rate),
                fast_rebound_damping: layer(axle.fast_rebound.map(|f| f.rate)),
                fast_rebound_threshold: layer(axle.fast_rebound.map(|f| f.threshold)),
                static_camber_deg: Some(axle.static_camber_deg),
                ..Default::default()
            };
        }
        car
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_interpolates_and_holds_its_ends() {
        let c = Curve {
            x: Axis::new("rpm", "rpm"),
            y: Axis::new("torque", "N·m"),
            points: vec![[1000.0, 100.0], [3000.0, 200.0]],
        };
        assert_eq!((c.at(0.0), c.at(2000.0), c.at(9000.0)), (100.0, 150.0, 200.0));
        assert_eq!(c.peak(), Some((200.0, 3000.0)));
    }

    #[test]
    fn a_2d_curve_is_bilinear() {
        let c = Curve2 {
            x: Axis::new("ride height", "m"),
            y: Axis::new("pitch", "deg"),
            z: Axis::new("lift", "N"),
            xs: vec![0.0, 1.0],
            ys: vec![0.0, 2.0],
            values: vec![vec![0.0, 10.0], vec![20.0, 30.0]],
        };
        assert_eq!((c.at(0.5, 1.0), c.at(1.0, 0.0), c.at(5.0, 5.0), c.at(-1.0, 0.0)), (15.0, 10.0, 30.0, 0.0));
    }

    #[test]
    fn a_layered_value_takes_its_override() {
        let mut l = Layered { base: Some(1.0), ..Layered::default() };
        l.overrides.insert("tarmac".into(), 2.0);
        assert_eq!((l.on("tarmac"), l.on("snow")), (Some(2.0), Some(1.0)));
        assert!(Layered::default().on("snow").is_none());
    }

    #[test]
    fn brake_torque_is_friction_pressure_area_radius() {
        let mut b = Brakes { pad_friction: Some(0.5), ..Brakes::default() };
        b.max_pressure[0].base = Some(1.0e6);
        b.wheels[0].piston_area.base = Some(0.004);
        b.wheels[0].effective_radius.base = Some(0.1);
        assert_eq!(b.max_torque(0, "tarmac"), Some(0.5 * 1.0e6 * 0.004 * 0.1));
        assert_eq!(b.max_torque(2, "tarmac"), None);
    }

    #[test]
    fn a_car_round_trips_through_json_with_its_namespace() {
        let mut car = Car::new("t");
        car.mass = Some(1200.0);
        car.provenance.insert("mass".into(), Source::Derived("1/InverseMass".into()));
        car.corners[1].spring_rate.overrides.insert("snow".into(), 1.5);
        car.namespaces.insert(
            "ngp".into(),
            Namespace {
                files: vec![NsFile { name: "a.lsp".into(), encoding: None, lines: vec!["k {{mass}}".into()] }],
            },
        );
        let text = car.to_json();
        assert!(text.contains("\"version\": 2"), "{text}");
        assert_eq!(Car::from_json(&text).unwrap(), car);
    }

    #[test]
    fn group_and_year_are_optional_identity() {
        let mut car = Car::new("t");
        assert!(!car.to_json().contains("\"group\""), "an unlisted group is not written");
        car.group = Some("Rally 2".into());
        car.year = Some(2019);
        let back = Car::from_json(&car.to_json()).unwrap();
        assert_eq!((back.group.as_deref(), back.year), (Some("Rally 2"), Some(2019)));
        // A file without them (every spec written before) still reads.
        let bare = Car::from_json(&Car::new("t").to_json()).unwrap();
        assert_eq!((bare.group, bare.year), (None, None));
    }

    #[test]
    fn version_1_is_upgraded_and_another_refused() {
        let v1 = crate::tests::sample();
        let car = Car::from_json(&v1.to_json()).unwrap();
        assert_eq!((car.version, car.mass, car.source.clone()), (2, Some(1100.0), Some(Source::Ac)));
        assert_eq!(car.aero.drag_coefficient, Some(0.7 / 2.0));
        assert_eq!(car.axles[0].anti_roll_bar.base, Some(8000.0));
        assert_eq!(car.tyres[0].width, Some(0.2));
        assert_eq!(car.engine.displacement, Some(0.002));
        assert_eq!(car.brakes.total_torque, Some(3000.0));
        assert_eq!(car.axle_geometry[0].track, Some(1.5));
        assert_eq!(car.axles[1].static_camber_deg, Some(-2.0));
        assert_eq!(car.steering.steering_wheel_lock_rad, Some(450.0f64.to_radians()));
        assert_eq!(car.engine.torque.unwrap().at(4000.0), 200.0);
        let err = Car::from_json("{\"version\": 3}").unwrap_err();
        assert!(err.contains("version 3"), "{err}");
    }
}
