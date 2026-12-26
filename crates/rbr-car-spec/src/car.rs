//! The car description, version 3 (`notes/car-model.md`): what the car physically is, with where each number came from,
//! curves as values, and a namespace per simulator for what only that simulator reads.
//!
//! Version 1 ([`crate::CarSpec`], what the Assetto Corsa converter writes) keeps working beside it: [`Car::from_json`]
//! reads a version 1 file by upgrading it ([`Car::from_v1`]; only `tyre_model` and the body's longitudinal-only
//! `cg_x` have no v3+ place and are dropped, so a v1 file is a source to read, not a thing to write back), a version 2 file by migrating it
//! (`migrate_v2`: the strut terms become lengths along the strut, the bump-stop figures per corner effective,
//! a mapped diff's torque its scale torque), a version 3 file as it is; any other version is refused.
//!
//! **Everything is optional**: a source says what it knows. **Units** and **frame** as v1 (SI; ISO 8855), except that
//! the origin of a car converted from a simulator's files is that simulator's own (an NGP pack's is about 0.2 m above the
//! ground at its init pose, on the rear axle's `x` and the centre plane), and [`crate::parts::Reference`] says where the
//! ground and the rear axle are in it: every position of a v2 car is relative to its source's origin, never silently to
//! the ground. **Provenance** is a map from a field's name (`mass`, `brakes.wheel.LF.effective_radius`)
//! to its [`Source`], not a wrapper on every number: the numbers stay plain, and a field without an entry has the
//! source of the whole file (`Car::source`). **Variants and setups** ([`Variant`], [`Setup`]): the core fields are the car in its base configuration with its
//! base setup; a variant (a hardware kit, e.g. NGP's per-surface files) and then a named setup patch field paths
//! over it ([`Car::resolve`]).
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
/// Version 3: the strut terms as lengths along the strut, the effective bump-stop figures per corner, the
/// mapped diff's scale torque of its own, and the lock curves layered by surface (see [`Car::from_json`]).
pub const VERSION_3: u32 = 3;
/// Version 4: `aero.drag_coefficient` is the true dimensionless Cd (drag `0.5 rho Cd A v^2` at the air's
/// density), where version 3 held an NGP pack's `DragCoefficient` as it stood (NGP's drag is
/// `0.5 (rho / 1.2040719) Cd A v^2`, so its figure is Cd x 1.2040719); `tyres[a].spin_inertia` is new
/// (optional). See [`migrate_v3`].
pub const VERSION_4: u32 = 4;
/// Version 5: the strut rates (`corners[w]` springs, helper, dampers, bump stops; `axles[a].anti_roll_bar`; the
/// garage's ranges of them) are true element rates, whose force reaches the wheel by virtual work through the wheel's
/// path. Version 4 held an NGP pack's figures as they stood: NGP loads its strut travel along the knuckle's slide axis,
/// so its figures are the element's over `MR / c` (`rbr-ngp-car`'s `strut_rates`). Converting them needs the pack's
/// pose, which only the NGP module computes: a version 4 car holding NGP strut rates is refused here
/// ([`Car::from_json`]) and upgraded there (`rbr_ngp_car::upgrade`); any other car's rates were already the
/// element's and read as they are. New optional fields: `tyres[a].hub_offset`, the knuckle points of `at_init`.
pub const VERSION_5: u32 = 5;

/// The namespace holes of NGP's strut rates (the ids `rbr-ngp-car` writes): a car whose namespace carries one holds
/// NGP's figures in those fields.
const NGP_STRUT_RATE_HOLES: [&str; 9] = [
    "{{corner.spring.",
    "{{corner.bump.",
    "{{corner.rebound.",
    "{{corner.fast_bump.",
    "{{corner.helper_rate.",
    "{{axle.roll_bar.",
    "{{strut.bump_stop_rate",
    "{{strut.bump_stop_damping",
    "{{strut.fast_rebound_damping_axle.",
];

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

/// A patch over the core: field paths (the names provenance uses) to the field's JSON value, curves whole.
/// Applied in order: the car, then a variant's patch, then the setup's ([`Car::resolve`]).
pub type Patch = BTreeMap<String, serde_json::Value>;

/// A hardware kit: what it is built for (`surfaces`: surface names; empty = any) and its patch over the car.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    #[serde(default)]
    pub surfaces: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub patch: Patch,
}

/// A named setup: a patch over its variant's car (or the base car where `variant` is `None`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub patch: Patch,
}

impl Setup {
    /// A saved setup (`setups/<car>/<surface>_<name>.json`): the setup's JSON as it is written by [`Setup::to_json`].
    pub fn from_json(text: &str) -> Result<Setup, String> {
        serde_json::from_str(text).map_err(|e| format!("setup: {e}"))
    }

    /// The setup as the launcher saves it: pretty JSON, paths in order, a final newline.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("a setup is JSON");
        text.push('\n');
        text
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
    /// What holds the idle, where it is known; absent, the engine model takes it from the car's year.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_control: Option<IdleControl>,
    /// Engine mass, kg.
    #[serde(default)]
    pub mass: Option<f64>,
}

/// What holds an engine's idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleControl {
    /// A control unit's idle air and spark.
    Ecu,
    /// A fixed throttle stop: carburettors, mechanical injection.
    Stop,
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
    /// The sets of forward gears a setup picks among by `gear_set_choice`, where the car has more than one; `gear_ratios`
    /// is the one it states.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gear_sets: Vec<GearSet>,
    /// The index in `gear_sets` of the set fitted: [`Car::resolve`] puts its ratios in `gear_ratios`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear_set_choice: Option<f64>,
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
    /// How the driver shifts the gearbox. Picks the shift-time fallbacks where the times above are absent
    /// (`notes/vehicle-dynamics-evidence.md` "Driveline", `SHIFT_LATENCY` row).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gearbox_kind: Option<GearboxKind>,
    /// How the gears go in. No effect on the physics: realistic shifting takes it with [`Self::gearbox_kind`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear_engagement: Option<GearEngagement>,
    /// An upshift's and a downshift's time without drive, s: the gear out plus the next gear's engagement
    /// (`gear_disengage_time + gear_engage_time`; the latency before it is `shift_latency`), as a source states a whole
    /// shift (AC's `CHANGE_UP_TIME`/`CHANGE_DN_TIME`). Where stated it sets that direction's length; the split between
    /// out and engage stays the phase times' (stated or fallback).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift_time_up: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift_time_down: Option<f64>,
    /// The clutch's torque capacity fully engaged, N·m (AC's `[CLUTCH] MAX_TORQUE`). Absent: 1.6 × the engine's
    /// peak torque (`notes/vehicle-dynamics-evidence.md` "Driveline", `CLUTCH_CAPACITY_FACTOR` row).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clutch_capacity: Option<f64>,
}

/// A set of forward gears by its name on the setup page, first gear first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GearSet {
    pub name: String,
    pub ratios: Vec<f64>,
}

impl Driveline {
    /// Fits the chosen gear set. A choice the car has no set for is an error.
    fn fit_gear_set(&mut self) -> Result<(), String> {
        let Some(choice) = self.gear_set_choice else { return Ok(()) };
        let set = self.gear_sets.iter().enumerate().find(|(i, _)| *i as f64 == choice);
        let (_, set) =
            set.ok_or_else(|| format!("driveline.gear_set_choice {choice}: the car has no such gear set"))?;
        self.gear_ratios = set.ratios.clone();
        Ok(())
    }
}

/// How the driver shifts the gearbox (the actuator, not the gear's engagement, [`GearEngagement`]: the evidence's
/// shift times differ by actuator only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearboxKind {
    /// A gate and a clutch pedal: about 0.3-0.5 s a shift.
    HPattern,
    /// A sequential box by a lever: about 0.10-0.15 s.
    SequentialManual,
    /// A sequential box by paddles and an actuator: about 0.05 s up, half again down.
    SequentialPaddle,
}

/// How a gear goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearEngagement {
    /// Cones bring the gear to speed.
    Synchro,
    /// Dogs, no synchronisers.
    Dog,
}

/// One wheel's brake.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BrakeWheel {
    /// The radius the pad's force acts at, m.
    pub effective_radius: Option<f64>,
    /// The caliper's piston area, m².
    pub piston_area: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Brakes {
    /// The pad's friction at its working temperature.
    pub pad_friction: Option<f64>,
    /// `[left front, right front, left rear, right rear]`.
    pub wheels: [BrakeWheel; 4],
    /// The line pressure at full pedal, Pa, `[front, rear]`.
    pub max_pressure: [Option<f64>; 2],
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
    pub fn max_torque(&self, wheel: usize) -> Option<f64> {
        let w = &self.wheels[wheel];
        Some(self.pad_friction? * self.max_pressure[wheel / 2]? * w.piston_area? * w.effective_radius?)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aero {
    /// The drag coefficient, dimensionless: drag is `0.5 rho Cd A v^2` at the air's density `rho`.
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
    /// The inner road wheel's steer angle at full lock, radians (the larger of the two; road cars 33-37°,
    /// `notes/vehicle-dynamics-evidence.md` "Wheels, brakes, suspension, steering", `STEERING_ARM` row). Where the
    /// suspension's linkage is known it gives the angle and this is a check; else the steering arm derives from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub road_wheel_lock_rad: Option<f64>,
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
    /// One wheel's spin inertia about its axle, kg·m²: the parts turning with it (tyre, rim, disc, hub), not
    /// the driveline behind them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spin_inertia: Option<f64>,
    /// Where the wheel's centre (the tyre's mid-plane on the axle) is from the hub point the suspension carries,
    /// m along the spin axis pointing out of the car (negative: the wheel sits inboard of the hub point). The
    /// suspension's poses (`suspension[w].at_init.hub`) are the hub point; the wheel centre is
    /// `hub + hub_offset * spin_axis`. `None` reads as 0 (a source that states its geometry at the wheel centre).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_offset: Option<f64>,
    /// The tyre's vertical (radial) stiffness, N/m at its working pressure: the spring between the rim and the
    /// ground (190-260 kN/m for a road tyre at 1.8-2.5 bar, `notes/vehicle-dynamics-evidence.md`, tyre vertical
    /// stiffness row). The physical car's hubs ride on it as a linear spring (`rerbr-car-physics` `build_core`) where it
    /// is stated; where not, the tyre model's own vertical curve applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_stiffness: Option<f64>,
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

/// One wheel's suspension values at its spring and damper, as the car's default setup has them.
///
/// Every rate here is along its element's own line: springs, the helper spring and bump stops in N/m of element
/// length change, dampers (the fast stages included) in N·s/m of element speed. The element relates to the wheel
/// through `suspension[w].motion_ratio_at_init` (wheel rise per metre of element travel at the init pose). A source
/// that knows only wheel rates (AC) states its rates as an equivalent element at the wheel and sets
/// `motion_ratio_at_init = 1.0` explicitly, with provenance; no field here has a source-dependent meaning.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Corner {
    /// Mass of the wheel with its hub and the arms' share, kg.
    pub unsprung_mass: Option<f64>,
    pub spring_rate: Option<f64>,
    pub bump_damping: Option<f64>,
    pub rebound_damping: Option<f64>,
    /// The fast bump stage: rate above the threshold speed.
    pub fast_bump_damping: Option<f64>,
    pub fast_bump_threshold: Option<f64>,
    /// The fast rebound stage: rate above the threshold speed.
    #[serde(default)]
    pub fast_rebound_damping: Option<f64>,
    pub fast_rebound_threshold: Option<f64>,
    /// The main spring's free length along the strut: the strut length at which the main spring's force is
    /// zero (its branch alone), m. Strut lengths here are measured along the strut axis from the strut's foot
    /// on the lower arm (the reference every field below uses), as the setup has it, layered by surface.
    #[serde(default)]
    pub spring_free_strut_length: Option<f64>,
    /// The helper spring's span along the strut: how far it extends beyond its solid (minimum) length, m. The
    /// helper's solid length itself is a simulator's own term and stays in its namespace.
    #[serde(default)]
    pub helper_spring_span: Option<f64>,
    /// The helper spring's rate, N/m along the strut.
    #[serde(default)]
    pub helper_spring_rate: Option<f64>,
    /// The strut length at which the bump stop first touches, m along the strut (from its foot).
    #[serde(default)]
    pub bump_stop_length: Option<f64>,
    /// Spacers under the bump stop, m along the strut: it touches this much sooner (at `bump_stop_length` plus this), the
    /// ride height as it was. `bump_stop_length` itself is part of the rest length the pose at init stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bump_stop_packers: Option<f64>,
    /// The strut length at full extension, where the droop stop engages, m along the strut (from its foot).
    #[serde(default)]
    pub droop_stop_length: Option<f64>,
    /// The bump stop's rate at the strut, N/m: the one rate the car uses (a source's axle setup value that
    /// overrides a corner's own rubber at its init is already resolved into this by the importer).
    #[serde(default)]
    pub bump_stop_rate: Option<f64>,
    /// The bump stop's damping in bump at the strut, N s/m: the effective one, likewise resolved.
    #[serde(default)]
    pub bump_stop_damping: Option<f64>,
    /// The bump stop's damping in rebound (extension) at the strut, N s/m: the effective one, likewise.
    #[serde(default)]
    pub bump_stop_damping_rebound: Option<f64>,
    /// The tyre's running (cold, as set) inflation pressure, Pa: the setup's value, taken as it stands (no gas law, no
    /// rise with temperature). Absent: the tyre model's own reference pressure. Not serialized when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tyre_pressure: Option<f64>,
}

/// What belongs to a whole axle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AxleSetup {
    /// N/m of element travel difference: the force on the bar per metre of difference in the two sides' element
    /// travel. NGP applies it so (its roll-bar force is `-stiffness * (left strut travel - right strut travel)`,
    /// along the strut); AC states it per hub-height difference, its element being the wheel at
    /// `motion_ratio_at_init = 1` (see [`Corner`]).
    pub anti_roll_bar: Option<f64>,
    /// Static camber at rest, degrees (negative: the top leans in), as a source states it.
    #[serde(default)]
    pub static_camber_deg: Option<f64>,
    /// Static toe at rest, degrees per wheel (each wheel of the axle by this much; the axle's total is twice it),
    /// positive toe-in (the wheel's front turned toward the car). A source with no entry leaves the wheel as its
    /// pose states it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub static_toe_deg: Option<f64>,
}

/// One kind of lamp, as far as a source states it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lamp {
    /// A white lamp's colour temperature, K (halogen about 3200, xenon 4300, LED 5700).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kelvin: Option<f64>,
    /// A coloured lamp's red, green and blue, 0 to 255, as a model's lamp record states them; it goes before `kelvin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<[u8; 3]>,
    /// Its luminous intensity on its axis, cd (a headlamp's: the dipped beam's hot spot).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candela: Option<f64>,
}

/// A set of tyres a car can be driven on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TyreSet {
    /// Today's rally tyres.
    Pro,
    /// Like the 1970s' and 80s'.
    Classic,
}

/// The instruments' backlight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backlight {
    /// Red, green and blue of the light behind the faces, 0 to 255: its hue, not its brightness.
    pub colour: [u8; 3],
}

/// The car's lamps as the view shows them: identity, not physics. What is absent stays the view's own (the model's
/// lamp records, each kind's usual intensity, a headlamp type by [`Car::year`], the backlight masks' own colour).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lights {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headlamp: Option<Lamp>,
    /// Its extra headlights (driving, fog, a pod's): the model's lamp records past the car's own pair, `Id` 6 and 7.
    /// Absent, a record's own colour, else as `headlamp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Lamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<Lamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brake: Option<Lamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverse: Option<Lamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<Backlight>,
}

/// A car, version 3.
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
    /// The tyres it is offered on until the player picks others (Pro when absent): identity, not physics, which runs
    /// the set it is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tyre_set: Option<TyreSet>,
    /// Its lamps, where a source states them: identity (the view's lamp colours and intensities), not physics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lights: Option<Lights>,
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
    /// Hardware kits by name (NGP's per-surface files): the base car plus a variant's patch is that kit's car.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: BTreeMap<String, Variant>,
    /// Named setups by name (NGP's `default-<surface>` are a pack's own): patches over car plus variant.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub setups: BTreeMap<String, Setup>,
    /// By simulator name (`ngp`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub namespaces: BTreeMap<String, Namespace>,
}

/// The wheels' names in the order of the arrays.
pub const WHEELS: [&str; 4] = ["LF", "RF", "LR", "RR"];

/// A version 2 layered value as a surface map (its base under `tarmac`): `on(s)` is the entry for `s`, else `tarmac`'s.
fn mig_values(v: Option<&serde_json::Value>) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    let Some(v) = v else { return out };
    if let Some(b) = v.get("base").and_then(|b| b.as_f64()) {
        out.insert("tarmac".into(), b);
    }
    if let Some(o) = v.get("overrides").and_then(|o| o.as_object()) {
        for (s, x) in o {
            if let Some(x) = x.as_f64() {
                out.insert(s.clone(), x);
            }
        }
    }
    out
}

fn mig_on(m: &BTreeMap<String, f64>, s: &str) -> Option<f64> {
    m.get(s).copied().or_else(|| m.get("tarmac").copied())
}

fn mig_plain_of(map: &BTreeMap<String, f64>) -> Option<f64> {
    ["tarmac", "gravel", "snow"].iter().find_map(|s| map.get(*s)).or_else(|| map.get("base")).copied()
}

fn mig_insert_patch(
    patches: &mut BTreeMap<String, serde_json::Map<String, serde_json::Value>>,
    surface: String,
    path: &str,
    value: serde_json::Value,
) {
    patches.entry(surface).or_default().insert(path.to_owned(), value);
}

fn mig_patch_map(
    map: &BTreeMap<String, f64>,
    plain: Option<f64>,
    path: &str,
    var_patches: &mut BTreeMap<String, serde_json::Map<String, serde_json::Value>>,
    setup_patches: &mut BTreeMap<String, serde_json::Map<String, serde_json::Value>>,
    setup_dest: &dyn Fn(&str) -> bool,
) {
    for (s, v) in map {
        if s == "base" || Some(*v) == plain {
            continue;
        }
        if setup_dest(s) {
            mig_insert_patch(setup_patches, s.clone(), path, serde_json::json!(*v));
        } else {
            mig_insert_patch(var_patches, s.clone(), path, serde_json::json!(*v));
        }
    }
}

/// A v2 layered object (`{base, overrides}`) as plain base value and its per-surface overrides; any other
/// value is already plain.
fn mig_plain_parts(value: &serde_json::Value) -> (serde_json::Value, BTreeMap<String, serde_json::Value>) {
    if let Some(obj) = value.as_object() {
        if obj.contains_key("base") || obj.contains_key("overrides") {
            let plain = obj.get("base").cloned().unwrap_or(serde_json::Value::Null);
            let mut overrides = BTreeMap::new();
            if let Some(ov) = obj.get("overrides").and_then(|v| v.as_object()) {
                for (s, v) in ov {
                    overrides.insert(s.clone(), v.clone());
                }
            }
            return (plain, overrides);
        }
    }
    (value.clone(), BTreeMap::new())
}

/// One v2 layered field at `segs` becomes its plain base value in `root`; each override becomes a patch at
/// `path` (the surface's default setup where `setup_dest`, else its variant).
fn mig_convert(
    root: &mut serde_json::Value,
    segs: &[&str],
    path: &str,
    setup_dest: bool,
    var_patches: &mut BTreeMap<String, serde_json::Map<String, serde_json::Value>>,
    setup_patches: &mut BTreeMap<String, serde_json::Map<String, serde_json::Value>>,
) {
    fn get_mut<'a>(mut v: &'a mut serde_json::Value, segs: &[&str]) -> Option<&'a mut serde_json::Value> {
        for seg in segs {
            v = match v {
                serde_json::Value::Array(arr) => arr.get_mut(seg.parse::<usize>().ok()?)?,
                serde_json::Value::Object(map) => map.get_mut(*seg)?,
                _ => return None,
            };
        }
        Some(v)
    }
    let Some(field) = get_mut(root, segs) else { return };
    let (plain, overrides) = mig_plain_parts(field);
    *field = plain;
    for (surface, value) in overrides {
        if setup_dest {
            mig_insert_patch(setup_patches, surface, path, value);
        } else {
            mig_insert_patch(var_patches, surface, path, value);
        }
    }
}

/// `StrutDimZ` of a wheel in a surface file of an `ngp` namespace (the migration's one geometry constant), read
/// from the block that follows the wheel's. `None` where the file or the key is absent (an AC spec): the migrated
/// lengths then stay in the old coordinate, offset from the strut's foot by that constant on every surface alike,
/// so every difference the physics takes is unchanged.
fn mig_dim_z(root: &serde_json::Value, w: usize, surface: &str) -> Option<f64> {
    let block = ["CAR_WHEEL_LF", "CAR_WHEEL_RF", "CAR_WHEEL_LB", "CAR_WHEEL_RB"][w];
    let files = root.get("namespaces")?.get("ngp")?.get("files")?.as_array()?;
    let file = files.iter().find(|f| {
        f.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.eq_ignore_ascii_case(&format!("{surface}.lsp")))
    })?;
    let lines = file.get("lines")?.as_array()?;
    let text: Vec<&str> = lines.iter().filter_map(|l| l.as_str()).collect();
    let joined = text.join(" ");
    let tokens: Vec<&str> = joined.split_whitespace().collect();
    let start = tokens.iter().position(|t| t.contains(block))?;
    // Skip the block's own name token, then stop at the next wheel's.
    for i in (start + 1)..tokens.len() {
        if tokens[i].contains("CAR_WHEEL_") {
            break;
        }
        if tokens[i].trim_matches(|c| c == '"' || c == '(' || c == ')') == "StrutDimZ" {
            return tokens.get(i + 1).and_then(|t| t.trim_matches(|c| c == '(' || c == ')').parse().ok());
        }
    }
    None
}

/// The field path a migrated provenance/setup entry names (or `None` to drop it). Setup ranges the old field
/// carried in a simulator's own units keep that simulator's name for the parameter.
fn mig_field(path: &str, kinds: &BTreeMap<String, String>, setup: bool) -> Option<String> {
    // A range an older build left in its namespace name, which today's mapping names a core field.
    if setup {
        if let Some(rest) = path.strip_prefix("ngp:SpringDamperOptions") {
            if let Some((block, stem)) = rest.split_once('.') {
                if stem == "HelperSpringStiffness" {
                    if let Some(w) = ["LF", "RF", "LB", "RB"].iter().position(|b| *b == block) {
                        return Some(format!("corners.{}.helper_spring_rate", WHEELS[w]));
                    }
                }
            }
        }
    }
    let parts: Vec<&str> = path.split('.').collect();
    let wheel = |name: &str| WHEELS.iter().position(|w| *w == name);
    if parts.len() == 3 && parts[0] == "corners" {
        let w = wheel(parts[1])?;
        let block = ["LF", "RF", "LB", "RB"][w];
        let head = format!("corners.{}", parts[1]);
        return Some(match parts[2] {
            "spring_free_length" if setup => format!("ngp:SpringDamperOptions{block}.SpringLength"),
            "spring_free_length" => format!("{head}.spring_free_strut_length"),
            "helper_spring_min_length" if setup => format!("ngp:SpringDamperOptions{block}.HelperSpringMinLength"),
            "helper_spring_min_length" => return None,
            "helper_spring_length" if setup => format!("ngp:SpringDamperOptions{block}.HelperSpringLength"),
            "helper_spring_length" => format!("{head}.helper_spring_span"),
            "bump_stop_pos" => format!("{head}.bump_stop_length"),
            "droop_stop_pos" => format!("{head}.droop_stop_length"),
            _ => path.to_owned(),
        });
    }
    if parts.len() == 3 && parts[0] == "axles" {
        let first = if parts[1] == "front" { "LF" } else { "LR" };
        let head = format!("corners.{first}");
        return Some(match parts[2] {
            "bump_stop_rate" if setup => "ngp:DriveOptions.BumpStopStiffness".into(),
            "bump_stop_rate" => format!("{head}.bump_stop_rate"),
            "bump_stop_damping" if setup => "ngp:DriveOptions.BumpStopDamping".into(),
            "bump_stop_damping" => format!("{head}.bump_stop_damping"),
            "bump_stop_damping_rebound" if setup => "ngp:DriveOptions.BumpStopDampingRebound".into(),
            "bump_stop_damping_rebound" => format!("{head}.bump_stop_damping_rebound"),
            "fast_rebound_damping" => format!("{head}.fast_rebound_damping"),
            "fast_rebound_threshold" => format!("{head}.fast_rebound_threshold"),
            _ => path.to_owned(),
        });
    }
    if parts.len() == 4 && parts[0] == "driveline" && parts[1] == "diffs" && parts[3] == "preload_torque" {
        let field =
            if kinds.get(parts[2]).map(String::as_str) == Some("mapped") { "scale_torque" } else { "preload_torque" };
        return Some(format!("driveline.diffs.{}.{field}", parts[2]));
    }
    Some(path.to_owned())
}

/// A version 2 car as version 3: the strut terms become lengths along the strut from its foot (the old values
/// plus the wheel's `StrutDimZ` from its namespace, where one is carried), the bump stop's effective figures
/// resolve the axle-over-corner override the old build applied, a mapped diff's torque becomes its scale torque,
/// and each old per-surface override becomes a patch: into that surface's `default-<surface>` setup where the
/// field is a setup field, else into its variant (the base value is the plain field). Provenance and setup
/// names follow.
fn migrate_v2(text: &str) -> Result<Car, String> {
    let mut root: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("car: {e}"))?;
    let kinds: BTreeMap<String, String> = ["centre", "front", "rear"]
        .into_iter()
        .filter_map(|d| {
            let k = root.get("driveline")?.get("diffs")?.get(d)?.get("kind")?.as_str()?;
            Some((d.to_owned(), k.to_owned()))
        })
        .collect();
    let get = |path: &[&str]| -> Option<serde_json::Value> {
        let mut v = &root;
        for p in path {
            v = v.get(p).or_else(|| p.parse::<usize>().ok().and_then(|i| v.get(i)))?;
        }
        Some(v.clone())
    };
    // The old per-corner figures the namespace rewrite below still needs (verbatim values and axle presence).
    struct MigCorner {
        hmin: BTreeMap<String, f64>,
        rate: BTreeMap<String, f64>,
        damp: BTreeMap<String, f64>,
        axle_rate: BTreeMap<String, f64>,
        axle_damp: BTreeMap<String, f64>,
    }
    let mut captured: Vec<MigCorner> = Vec::new();
    let corners = root.get("corners").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let axles = root.get("axles").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let mut var_patches: BTreeMap<String, serde_json::Map<String, serde_json::Value>> = BTreeMap::new();
    let mut setup_patches: BTreeMap<String, serde_json::Map<String, serde_json::Value>> = BTreeMap::new();
    let mut new_corners = Vec::new();
    for (w, old) in corners.iter().enumerate().take(4) {
        let axle = axles.get(w / 2);
        let platform = mig_values(get(&["suspension", &w.to_string(), "platform_height"]).as_ref());
        let free = mig_values(old.get("spring_free_length"));
        let hmin = mig_values(old.get("helper_spring_min_length"));
        let hlen = mig_values(old.get("helper_spring_length"));
        let bump_pos = mig_values(old.get("bump_stop_pos"));
        let droop_pos = mig_values(old.get("droop_stop_pos"));
        let corner_rate = mig_values(old.get("bump_stop_rate"));
        let corner_damp = mig_values(old.get("bump_stop_damping"));
        let axle_rate = mig_values(axle.and_then(|a| a.get("bump_stop_rate")));
        let axle_damp = mig_values(axle.and_then(|a| a.get("bump_stop_damping")));
        let axle_rebound = mig_values(axle.and_then(|a| a.get("bump_stop_damping_rebound")));
        captured.push(MigCorner {
            hmin: hmin.clone(),
            rate: corner_rate.clone(),
            damp: corner_damp.clone(),
            axle_rate: axle_rate.clone(),
            axle_damp: axle_damp.clone(),
        });
        let mut surfaces: Vec<String> = Vec::new();
        for m in [
            &free,
            &hmin,
            &hlen,
            &bump_pos,
            &droop_pos,
            &corner_rate,
            &corner_damp,
            &axle_rate,
            &axle_damp,
            &axle_rebound,
            &platform,
        ] {
            for s in m.keys() {
                if !surfaces.contains(s) {
                    surfaces.push(s.clone());
                }
            }
        }
        let (mut spring, mut span, mut bump, mut droop, mut rate, mut damp, mut rebound) = (
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
        );
        for s in &surfaces {
            let dim = mig_dim_z(&root, w, s).unwrap_or(0.0);
            if let Some(f) = mig_on(&free, s) {
                spring
                    .insert(s.clone(), dim + mig_on(&platform, s).unwrap_or(0.0) + f + mig_on(&hmin, s).unwrap_or(0.0));
            }
            if let (Some(h), Some(m)) = (mig_on(&hlen, s), mig_on(&hmin, s)) {
                span.insert(s.clone(), h - m);
            }
            if let Some(p) = mig_on(&bump_pos, s) {
                bump.insert(s.clone(), dim + p);
            }
            if let Some(p) = mig_on(&droop_pos, s) {
                droop.insert(s.clone(), dim + p);
            }
            if let Some(v) = mig_on(&axle_rate, s).or_else(|| mig_on(&corner_rate, s)) {
                rate.insert(s.clone(), v);
            }
            let d = mig_on(&axle_damp, s).or_else(|| mig_on(&corner_damp, s));
            if let Some(v) = d {
                damp.insert(s.clone(), v);
            }
            if let Some(v) = mig_on(&axle_rebound, s).or(d) {
                rebound.insert(s.clone(), v);
            }
        }
        let mut c = old.clone();
        let Some(obj) = c.as_object_mut() else { continue };
        for key in [
            "spring_free_length",
            "helper_spring_min_length",
            "helper_spring_length",
            "bump_stop_pos",
            "droop_stop_pos",
        ] {
            obj.remove(key);
        }
        let wheel_name = WHEELS[w];
        let plain_value = |v: Option<f64>| v.map_or(serde_json::Value::Null, |x| serde_json::json!(x));
        for (field, map, setup_dest) in [
            ("spring_free_strut_length", &spring, true),
            ("helper_spring_span", &span, true),
            ("bump_stop_length", &bump, false),
            ("droop_stop_length", &droop, false),
        ] {
            let plain = mig_plain_of(map);
            obj.insert(field.into(), plain_value(plain));
            mig_patch_map(
                map,
                plain,
                &format!("corners.{wheel_name}.{field}"),
                &mut var_patches,
                &mut setup_patches,
                &|_| setup_dest,
            );
        }
        for (field, map, axle_map) in [("bump_stop_rate", &rate, &axle_rate), ("bump_stop_damping", &damp, &axle_damp)]
        {
            let plain = mig_plain_of(map);
            obj.insert(field.into(), plain_value(plain));
            mig_patch_map(
                map,
                plain,
                &format!("corners.{wheel_name}.{field}"),
                &mut var_patches,
                &mut setup_patches,
                &|s| mig_on(axle_map, s).is_some(),
            );
        }
        {
            let plain = mig_plain_of(&rebound);
            obj.insert("bump_stop_damping_rebound".into(), plain_value(plain));
            mig_patch_map(
                &rebound,
                plain,
                &format!("corners.{wheel_name}.bump_stop_damping_rebound"),
                &mut var_patches,
                &mut setup_patches,
                &|s| mig_on(&axle_rebound, s).is_some() || mig_on(&axle_damp, s).is_some(),
            );
        }
        if let Some(fr) = axles.get(w / 2).and_then(|a| a.get("fast_rebound_damping")).cloned() {
            obj.insert("fast_rebound_damping".into(), fr);
        }
        if let Some(frt) = axles.get(w / 2).and_then(|a| a.get("fast_rebound_threshold")).cloned() {
            obj.insert("fast_rebound_threshold".into(), frt);
        }
        new_corners.push(c);
    }
    if let Some(arr) = root.get_mut("corners").and_then(|c| c.as_array_mut()) {
        *arr = new_corners;
    }
    if let Some(arr) = root.get_mut("axles").and_then(|c| c.as_array_mut()) {
        for a in arr.iter_mut() {
            if let Some(obj) = a.as_object_mut() {
                for key in [
                    "bump_stop_rate",
                    "bump_stop_damping",
                    "bump_stop_damping_rebound",
                    "fast_rebound_damping",
                    "fast_rebound_threshold",
                ] {
                    obj.remove(key);
                }
            }
        }
    }
    for d in ["centre", "front", "rear"] {
        if let Some(diff) = root.get_mut("driveline").and_then(|v| v.get_mut("diffs")).and_then(|v| v.get_mut(d)) {
            if let Some(obj) = diff.as_object_mut() {
                if kinds.get(d).map(String::as_str) == Some("mapped") {
                    if let Some(pre) = obj.remove("preload_torque") {
                        obj.insert("scale_torque".into(), pre);
                    }
                }
            }
        }
    }
    // Every other layered field of v2 becomes plain (its base value), its per-surface overrides patches:
    // a setup field's into that surface's default setup, else into its variant. The setup parameters'
    // ranges are variant patches (`setup.<parameter>.<min|max|step>`), as the packs state them per surface.
    for (w, name) in WHEELS.iter().enumerate() {
        let wi = w.to_string();
        for f in [
            "spring_rate",
            "bump_damping",
            "rebound_damping",
            "fast_bump_damping",
            "fast_bump_threshold",
            "fast_rebound_damping",
            "fast_rebound_threshold",
            "helper_spring_rate",
        ] {
            mig_convert(
                &mut root,
                &["corners", &wi, f],
                &format!("corners.{name}.{f}"),
                true,
                &mut var_patches,
                &mut setup_patches,
            );
        }
        for f in ["platform_height", "tie_rod_length", "top_mount_choice", "axle_inclination"] {
            mig_convert(
                &mut root,
                &["suspension", &wi, f],
                &format!("suspension.{name}.{f}"),
                true,
                &mut var_patches,
                &mut setup_patches,
            );
        }
        for f in ["effective_radius", "piston_area"] {
            mig_convert(
                &mut root,
                &["brakes", "wheels", &wi, f],
                &format!("brakes.wheel.{name}.{f}"),
                false,
                &mut var_patches,
                &mut setup_patches,
            );
        }
    }
    for a in 0..2 {
        let ai = a.to_string();
        let name = ["front", "rear"][a];
        mig_convert(
            &mut root,
            &["axles", &ai, "anti_roll_bar"],
            &format!("axles.{name}.anti_roll_bar"),
            true,
            &mut var_patches,
            &mut setup_patches,
        );
        mig_convert(
            &mut root,
            &["brakes", "max_pressure", &ai],
            &format!("brakes.max_pressure.{name}"),
            true,
            &mut var_patches,
            &mut setup_patches,
        );
    }
    mig_convert(
        &mut root,
        &["steering", "steering_wheel_lock_rad"],
        "steering.steering_wheel_lock_rad",
        true,
        &mut var_patches,
        &mut setup_patches,
    );
    for d in ["centre", "front", "rear"] {
        for f in ["preload_torque", "scale_torque", "lock_power", "lock_coast"] {
            mig_convert(
                &mut root,
                &["driveline", "diffs", d, f],
                &format!("driveline.diffs.{d}.{f}"),
                true,
                &mut var_patches,
                &mut setup_patches,
            );
        }
    }
    if let Some(setup) = root.get_mut("setup").and_then(|v| v.as_object_mut()) {
        for (param, entry) in setup.iter_mut() {
            let param = param.clone();
            if let Some(obj) = entry.as_object_mut() {
                for which in ["min", "max", "step"] {
                    if let Some(v) = obj.get(which).cloned() {
                        let (plain, overrides) = mig_plain_parts(&v);
                        obj.insert(which.into(), plain);
                        for (surface, value) in overrides {
                            mig_insert_patch(&mut var_patches, surface, &format!("setup.{param}.{which}"), value);
                        }
                    }
                }
            }
        }
    }
    // A surface with either patch gets both entries (a setup names its variant; the variant may itself
    // patch nothing, as the packs' tarmac kits usually do not).
    let patched_surfaces: Vec<String> = {
        let mut v: Vec<String> = var_patches.keys().chain(setup_patches.keys()).cloned().collect();
        v.sort();
        v.dedup();
        v
    };
    if !patched_surfaces.is_empty() {
        let mut variants = serde_json::Map::new();
        let mut setups = serde_json::Map::new();
        for s in &patched_surfaces {
            let patch = var_patches.remove(s).unwrap_or_default();
            variants.insert(s.clone(), serde_json::json!({ "surfaces": [s], "patch": patch }));
            let patch = setup_patches.remove(s).unwrap_or_default();
            setups.insert(format!("default-{s}"), serde_json::json!({ "variant": s, "patch": patch }));
        }
        root["variants"] = serde_json::Value::Object(variants);
        root["setups"] = serde_json::Value::Object(setups);
    }
    for (name, setup) in [("provenance", false), ("setup", true)] {
        if let Some(obj) = root.get(name).and_then(|v| v.as_object()).cloned() {
            let mut out = serde_json::Map::new();
            for (k, v) in obj {
                if let Some(nk) = mig_field(&k, &kinds, setup) {
                    out.entry(nk).or_insert(v);
                }
            }
            root[name] = serde_json::Value::Object(out);
        }
    }
    // The `ngp` namespace's holes name the old fields: rename them to the new holes, and put verbatim the two
    // values that are no longer core-owned (the helper's minimum length, and a corner rubber's figure where
    // the axle's overrides it on that surface).
    if let Some(files) = root
        .get_mut("namespaces")
        .and_then(|n| n.get_mut("ngp"))
        .and_then(|n| n.get_mut("files"))
        .and_then(|f| f.as_array_mut())
    {
        for f in files.iter_mut() {
            let fname = f.get("name").and_then(|n| n.as_str()).unwrap_or("").to_ascii_lowercase();
            let surface = ["tarmac", "gravel", "snow"].into_iter().find(|s| fname.contains(s)).unwrap_or("tarmac");
            if let Some(lines) = f.get_mut("lines").and_then(|l| l.as_array_mut()) {
                for line in lines.iter_mut() {
                    let Some(text) = line.as_str().map(str::to_owned) else { continue };
                    let mut out = text;
                    for (w, c) in captured.iter().enumerate() {
                        let (hmin, crate_, cdamp, arate, adamp) =
                            (&c.hmin, &c.rate, &c.damp, &c.axle_rate, &c.axle_damp);
                        let b = WHEELS[w];
                        let block = ["LF", "RF", "LB", "RB"][w];
                        let hole = |id: &str| format!("{{{{{id}}}}}");
                        out = out.replace(
                            &hole(&format!("corner.spring_length.{b}")),
                            &hole(&format!("strut.spring_free_length.{b}")),
                        );
                        out = out.replace(
                            &hole(&format!("corner.helper_length.{b}")),
                            &hole(&format!("strut.helper_span.{b}")),
                        );
                        out = out.replace(
                            &hole(&format!("corner.bump_pos.{b}")),
                            &hole(&format!("strut.bump_stop_length.{b}")),
                        );
                        out = out.replace(
                            &hole(&format!("corner.droop_pos.{b}")),
                            &hole(&format!("strut.droop_stop_length.{b}")),
                        );
                        if let Some(v) = mig_on(hmin, surface) {
                            out = out.replace(&hole(&format!("corner.helper_min.{b}")), &format!("{v}"));
                        }
                        out = if mig_on(arate, surface).is_some() {
                            match mig_on(crate_, surface) {
                                Some(v) => out.replace(&hole(&format!("corner.bump_rubber_rate.{b}")), &format!("{v}")),
                                None => out,
                            }
                        } else {
                            out.replace(
                                &hole(&format!("corner.bump_rubber_rate.{b}")),
                                &hole(&format!("strut.bump_stop_rate.{b}")),
                            )
                        };
                        out = if mig_on(adamp, surface).is_some() {
                            match mig_on(cdamp, surface) {
                                Some(v) => {
                                    out.replace(&hole(&format!("corner.bump_rubber_damping.{b}")), &format!("{v}"))
                                }
                                None => out,
                            }
                        } else {
                            out.replace(
                                &hole(&format!("corner.bump_rubber_damping.{b}")),
                                &hole(&format!("strut.bump_stop_damping.{b}")),
                            )
                        };
                        let _ = block;
                    }
                    for (a, lower) in [(0usize, "front"), (1usize, "rear")] {
                        let hole = |id: &str| format!("{{{{{id}}}}}");
                        out = out.replace(
                            &hole(&format!("axle.bump_stop.{lower}")),
                            &hole(&format!("strut.bump_stop_rate_axle.{a}")),
                        );
                        out = out.replace(
                            &hole(&format!("axle.bump_stop_damping.{lower}")),
                            &hole(&format!("strut.bump_stop_damping_axle.{a}")),
                        );
                        out = out.replace(
                            &hole(&format!("axle.bump_stop_damping_rebound.{lower}")),
                            &hole(&format!("strut.bump_stop_damping_rebound_axle.{a}")),
                        );
                        out = out.replace(
                            &hole(&format!("axle.fast_rebound.{lower}")),
                            &hole(&format!("strut.fast_rebound_damping_axle.{a}")),
                        );
                        out = out.replace(
                            &hole(&format!("axle.fast_rebound_threshold.{lower}")),
                            &hole(&format!("strut.fast_rebound_threshold_axle.{a}")),
                        );
                    }
                    for g in 0..3 {
                        out =
                            out.replace(&format!("{{{{diff.preload.{g}}}}}"), &format!("{{{{diff.max_torque.{g}}}}}"));
                    }
                    *line = serde_json::Value::String(out);
                }
            }
        }
    }
    root["version"] = serde_json::json!(VERSION_3);
    migrate_v3(&serde_json::to_string(&root).map_err(|e| format!("car: {e}"))?)
}

/// The density NGP's drag divides by (`rbr_physics::car_body::downforce::REFERENCE_DENSITY`, the same
/// figure `rbr-ngp-car` converts `DragCoefficient` by), kg/m³.
const NGP_DRAG_REFERENCE_DENSITY: f64 = 1.204_071_9_f32 as f64;

/// A version 3 car as version 4: a coefficient read from an NGP pack (its source `ngp`, the `ngp` namespace
/// holding the `{{drag_coefficient}}` hole) was NGP's `DragCoefficient` as it stood, which is Cd x
/// [`NGP_DRAG_REFERENCE_DENSITY`]; it becomes the true Cd, so the pack writes back the same. Any other car's
/// coefficient (an AC conversion's, derived from its drag area; a hand-made car's) was already the true one
/// and is kept.
fn migrate_v3(text: &str) -> Result<Car, String> {
    let mut root: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("car: {e}"))?;
    let holds_hole = root.pointer("/namespaces/ngp/files").and_then(|f| f.as_array()).is_some_and(|files| {
        files.iter().any(|f| {
            f.get("lines").and_then(|l| l.as_array()).is_some_and(|lines| {
                lines.iter().any(|l| l.as_str().is_some_and(|l| l.contains("{{drag_coefficient}}")))
            })
        })
    });
    let source = root
        .pointer("/provenance/aero.drag_coefficient")
        .or_else(|| root.get("source"))
        .and_then(|s| s.as_str())
        .map(str::to_owned);
    if holds_hole && source.as_deref() == Some("ngp") {
        if let Some(cd) = root.pointer("/aero/drag_coefficient").and_then(|v| v.as_f64()) {
            root["aero"]["drag_coefficient"] = serde_json::json!(cd / NGP_DRAG_REFERENCE_DENSITY);
        }
    }
    root["version"] = serde_json::json!(VERSION_4);
    serde_json::from_value(root).map_err(|e| format!("car: {e}"))
}

/// Sets one patch entry in the car's JSON: a value at a field path (the names provenance uses). An unknown
/// path is an error; a `setup.<parameter>.<min|max|step|values>` entry may open a parameter the car does not list.
/// Sets `path` in the car's JSON. `Ok(true)` when the path's last key was absent (a field serialized only when set):
/// the caller checks that the field exists ([`Car::resolve`]).
fn set_patch_path(root: &mut serde_json::Value, path: &str, value: serde_json::Value) -> Result<bool, String> {
    use serde_json::Value;
    let unknown = || format!("patch path {path}: unknown");
    let segs: Vec<&str> = path.split('.').collect();
    if segs.first() == Some(&"setup") {
        if segs.len() < 3 || !["min", "max", "step", "values"].contains(segs.last().unwrap()) {
            return Err(unknown());
        }
        let param = segs[1..segs.len() - 1].join(".");
        let entry = root
            .get_mut("setup")
            .and_then(Value::as_object_mut)
            .ok_or_else(unknown)?
            .entry(param)
            .or_insert_with(|| serde_json::json!({ "min": null, "max": null, "step": null }));
        entry.as_object_mut().ok_or_else(unknown)?.insert(segs.last().unwrap().to_string(), value);
        return Ok(false);
    }
    let index_of = |parent: &str, seg: &str| -> Option<usize> {
        match parent {
            "corners" | "suspension" | "wheels" => WHEELS.iter().position(|w| *w == seg),
            "axles" | "tyres" | "axle_geometry" | "max_pressure" => ["front", "rear"].iter().position(|x| *x == seg),
            _ => seg.parse().ok(),
        }
    };
    let mut current = root;
    let mut parent = "";
    for seg in &segs[..segs.len() - 1] {
        if parent == "brakes" && *seg == "wheel" {
            current = current.get_mut("wheels").ok_or_else(unknown)?;
            parent = "wheels";
            continue;
        }
        current = match current {
            Value::Array(arr) => arr.get_mut(index_of(parent, seg).ok_or_else(unknown)?).ok_or_else(unknown)?,
            Value::Object(map) => map.get_mut(*seg).ok_or_else(unknown)?,
            _ => return Err(unknown()),
        };
        parent = seg;
    }
    let last = segs[segs.len() - 1];
    // A final segment may name an array element (`top_mounts[0]`, `gearbox_inertia[1]`).
    if let (Some(open), true) = (last.find('['), last.ends_with(']')) {
        let key = &last[..open];
        let index: usize = last[open + 1..last.len() - 1].parse().map_err(|_| unknown())?;
        let arr = current
            .as_object_mut()
            .and_then(|map| map.get_mut(key))
            .and_then(Value::as_array_mut)
            .ok_or_else(unknown)?;
        *arr.get_mut(index).ok_or_else(unknown)? = value;
        return Ok(false);
    }
    match current {
        Value::Array(arr) => {
            *arr.get_mut(index_of(parent, last).ok_or_else(unknown)?).ok_or_else(unknown)? = value;
        }
        Value::Object(map) => {
            return Ok(map.insert(last.to_string(), value).is_none());
        }
        _ => return Err(unknown()),
    }
    Ok(false)
}

impl Car {
    pub fn new(name: &str) -> Car {
        Car { version: VERSION_5, name: name.into(), ..Car::default() }
    }

    /// Reads version 5 as it is, versions 4, 3 and 2 migrated ([`VERSION_5`], [`migrate_v3`], [`migrate_v2`]),
    /// version 1 upgraded; refuses another version, and a version 4 or older car holding NGP's strut rates (see
    /// [`VERSION_5`]: `rbr_ngp_car::upgrade` reads it).
    pub fn from_json(text: &str) -> Result<Car, String> {
        let (car, ngp_rates) = Car::from_json_keeping_strut_rates(text)?;
        if ngp_rates {
            return Err(format!(
                "car {}: a version 4 or older car with an NGP pack's strut rates (version 5 states element rates); \
                 re-import it from its pack, or read it with rbr_ngp_car::upgrade",
                car.name
            ));
        }
        Ok(car)
    }

    /// [`Car::from_json`] without the version 5 check: the car at version 5, and whether its strut rates are still an
    /// older version's NGP figures (for the NGP module's upgrade, which converts them).
    pub fn from_json_keeping_strut_rates(text: &str) -> Result<(Car, bool), String> {
        #[derive(Deserialize)]
        struct Head {
            version: u32,
        }
        let head: Head = serde_json::from_str(text).map_err(|e| format!("car: {e}"))?;
        let mut car: Car = match head.version {
            VERSION_5 | VERSION_4 => serde_json::from_str(text).map_err(|e| format!("car: {e}"))?,
            VERSION_3 => migrate_v3(text)?,
            VERSION_2 => migrate_v2(text)?,
            crate::VERSION => Car::from_v1(&crate::CarSpec::from_json(text)?),
            v => {
                return Err(format!(
                    "car version {v} (this build reads {}, {VERSION_2}, {VERSION_3}, {VERSION_4} and {VERSION_5})",
                    crate::VERSION
                ))
            }
        };
        car.check_patches()?;
        let ngp_rates = head.version < VERSION_5
            && car.namespaces.get("ngp").is_some_and(|ns| {
                ns.files.iter().any(|f| f.lines.iter().any(|l| NGP_STRUT_RATE_HOLES.iter().any(|h| l.contains(h))))
            });
        car.version = VERSION_5;
        Ok((car, ngp_rates))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a car is plain data") + "\n"
    }

    /// The named variant built for this surface (its `surfaces` list names it), if the car has one.
    pub fn variant_for(&self, surface: &str) -> Option<&str> {
        self.variants.iter().find(|(_, v)| v.surfaces.iter().any(|s| s == surface)).map(|(name, _)| name.as_str())
    }

    /// The setup a car drives with on `surface` when the player picks none: its own `default-<surface>` where it has one,
    /// else its variant's (`default-<variant>`, for a variant built for several surfaces: a gravel variant covers snow
    /// until the car has a `default-snow`), else none.
    pub fn default_setup_for(&self, surface: &str) -> Option<&str> {
        let own = format!("default-{surface}");
        let variant = self.variant_for(surface).map(|v| format!("default-{v}"));
        [Some(own), variant]
            .into_iter()
            .flatten()
            .find_map(|name| self.setups.get_key_value(&name).map(|(k, _)| k.as_str()))
    }

    /// A player's setup for `surface`: the car's default setup there ([`Car::default_setup_for`]) with `edits` on top,
    /// on the surface's variant. This is the full patch a saved setup carries.
    pub fn setup_over_default(&self, surface: &str, edits: Patch) -> Setup {
        let mut patch = self.default_setup_for(surface).map(|name| self.setups[name].patch.clone()).unwrap_or_default();
        patch.extend(edits);
        Setup { variant: self.variant_for(surface).map(str::to_owned), patch }
    }

    /// The plain car: the core with the variant's patch, then the setup's, applied (variants and setups
    /// emptied in the result) and the chosen gear set fitted. An unknown variant or setup, a setup taken with
    /// another variant than its own, an unknown patch path, a patch value that does not fit its field or a gear
    /// set the car lacks is an error.
    pub fn resolve(&self, variant: Option<&str>, setup: Option<&str>) -> Result<Car, String> {
        let mut variant_name = variant.map(str::to_owned);
        if let Some(name) = setup {
            let entry = self.setups.get(name).ok_or_else(|| format!("setup {name}: the car has none"))?;
            if let Some(own) = &entry.variant {
                match &variant_name {
                    Some(v) if v != own => {
                        return Err(format!("setup {name} belongs to variant {own}, not to {v}"));
                    }
                    None => variant_name = Some(own.clone()),
                    _ => {}
                }
            }
        }
        let mut root = serde_json::to_value(self).map_err(|e| format!("car: {e}"))?;
        // Paths whose key the car's JSON lacked: an optional field left out while unset, or an unknown one.
        let mut added = Vec::new();
        if let Some(v) = &variant_name {
            let entry = self.variants.get(v).ok_or_else(|| format!("variant {v}: the car has none"))?;
            for (path, value) in &entry.patch {
                if set_patch_path(&mut root, path, value.clone())? {
                    added.push((path, value));
                }
            }
        }
        if let Some(name) = setup {
            for (path, value) in &self.setups[name].patch {
                if set_patch_path(&mut root, path, value.clone())? {
                    added.push((path, value));
                }
            }
        }
        let mut car: Car = serde_json::from_value(root).map_err(|e| format!("patched car: {e}"))?;
        // A known field set to a value is in the patched car's JSON; an unknown one was dropped by the read.
        if added.iter().any(|(_, v)| !v.is_null()) {
            let mut back = serde_json::to_value(&car).map_err(|e| format!("car: {e}"))?;
            for (path, value) in added.into_iter().filter(|(_, v)| !v.is_null()) {
                if set_patch_path(&mut back, path, value.clone())? {
                    return Err(format!("patch path {path}: unknown"));
                }
            }
        }
        car.driveline.fit_gear_set()?;
        car.variants.clear();
        car.setups.clear();
        Ok(car)
    }

    /// Every variant and setup of this car resolves ([`Car::resolve`]); `from_json` refuses a car that does not.
    fn check_patches(&self) -> Result<(), String> {
        for name in self.variants.keys() {
            self.resolve(Some(name), None).map_err(|e| format!("variant {name}: {e}"))?;
        }
        for (name, entry) in &self.setups {
            self.resolve(entry.variant.as_deref(), Some(name)).map_err(|e| format!("setup {name}: {e}"))?;
        }
        Ok(())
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

    /// A version 1 spec as a version 4 car: the fields both have, every one from AC.
    pub fn from_v1(v1: &crate::CarSpec) -> Car {
        let drag_coefficient = v1.body.frontal_area.map(|a| v1.body.drag_area / a);
        let mut car = Car {
            version: VERSION_5,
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
                idle_control: None,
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
                ..AxleGeometry::default()
            };
        }
        car.steering.steering_wheel_lock_rad = v1.steering.lock_deg.map(f64::to_radians);
        for (i, axle) in [&v1.front, &v1.rear].into_iter().enumerate() {
            for corner in &mut car.corners[2 * i..2 * i + 2] {
                corner.unsprung_mass = Some(axle.hub_mass);
                corner.spring_rate = axle.spring_rate;
                corner.bump_damping = axle.bump_damping;
                corner.rebound_damping = axle.rebound_damping;
                corner.fast_bump_damping = axle.fast_bump.map(|f| f.rate);
                corner.fast_bump_threshold = axle.fast_bump.map(|f| f.threshold);
                corner.fast_rebound_damping = axle.fast_rebound.map(|f| f.rate);
                corner.fast_rebound_threshold = axle.fast_rebound.map(|f| f.threshold);
                corner.bump_stop_rate = axle.bump_stop_rate;
            }
            car.axles[i] = AxleSetup {
                anti_roll_bar: axle.anti_roll_bar,
                static_camber_deg: Some(axle.static_camber_deg),
                ..AxleSetup::default()
            };
        }
        for diff in &v1.driveline.diffs {
            let index = match diff.position {
                crate::DiffPosition::Centre => 0,
                crate::DiffPosition::Front => 1,
                crate::DiffPosition::Rear => 2,
                crate::DiffPosition::Axle => match v1.driveline.layout {
                    crate::Layout::Fwd => 1,
                    crate::Layout::Rwd => 2,
                    crate::Layout::Awd => 0,
                },
            };
            let d = match index {
                0 => &mut car.driveline.diffs.centre,
                1 => &mut car.driveline.diffs.front,
                _ => &mut car.driveline.diffs.rear,
            };
            d.lock_power = Some(diff.power_lock);
            d.lock_coast = Some(diff.coast_lock);
            d.preload_torque = Some(diff.preload);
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

    /// A saved setup is the car's default setup with the player's edits on top, on the surface's variant, and its JSON
    /// round trips.
    #[test]
    fn a_saved_setup_is_the_default_with_the_edits_and_round_trips() {
        let mut car = Car::new("t");
        let variant = Variant { surfaces: vec!["gravel".into()], patch: BTreeMap::new() };
        car.variants.insert("gravel".into(), variant);
        let default = Setup {
            variant: Some("gravel".into()),
            patch: BTreeMap::from([("corners.LF.spring_rate".to_owned(), serde_json::json!(40000.0))]),
        };
        car.setups.insert("default-gravel".into(), default);
        let edits = Patch::from([("axles.front.anti_roll_bar".to_owned(), serde_json::json!(9000.0))]);
        let saved = car.setup_over_default("gravel", edits);
        assert_eq!(saved.variant.as_deref(), Some("gravel"));
        assert_eq!(saved.patch.len(), 2);
        assert_eq!(saved.patch["corners.LF.spring_rate"], 40000.0);
        assert_eq!(Setup::from_json(&saved.to_json()).unwrap(), saved);
        assert!(Setup::from_json("{\"patch\": 3}").is_err());
    }

    #[test]
    fn a_surface_s_default_setup_is_its_own_else_its_variants() {
        let mut car = Car::new("t");
        let variant = |surfaces: &[&str]| Variant {
            surfaces: surfaces.iter().map(|s| (*s).to_owned()).collect(),
            patch: BTreeMap::new(),
        };
        car.variants.insert("tarmac".into(), variant(&["tarmac"]));
        car.variants.insert("gravel".into(), variant(&["gravel", "snow"]));
        let setup = |v: &str| Setup { variant: Some(v.into()), patch: BTreeMap::new() };
        assert_eq!(car.default_setup_for("tarmac"), None);
        car.setups.insert("default-tarmac".into(), setup("tarmac"));
        car.setups.insert("default-gravel".into(), setup("gravel"));
        assert_eq!(car.default_setup_for("tarmac"), Some("default-tarmac"));
        // Snow takes its variant's (gravel's) until the car has a `default-snow`.
        assert_eq!(car.default_setup_for("snow"), Some("default-gravel"));
        car.setups.insert("default-snow".into(), setup("gravel"));
        assert_eq!(car.default_setup_for("snow"), Some("default-snow"));
        assert_eq!(car.default_setup_for("gravel"), Some("default-gravel"));
        assert!(car.resolve(car.variant_for("snow"), car.default_setup_for("snow")).is_ok());
        // A surface with neither: none.
        assert_eq!(car.default_setup_for("ice"), None);
    }

    #[test]
    fn a_variant_then_a_setup_patch_the_car() {
        let mut car = Car::new("t");
        car.corners[0].spring_rate = Some(50000.0);
        car.variants.insert(
            "gravel".into(),
            Variant {
                surfaces: vec!["gravel".into()],
                patch: BTreeMap::from([("corners.LF.spring_rate".into(), serde_json::json!(40000.0))]),
            },
        );
        car.setups.insert(
            "default-gravel".into(),
            Setup {
                variant: Some("gravel".into()),
                patch: BTreeMap::from([("corners.LF.spring_rate".into(), serde_json::json!(42000.0))]),
            },
        );
        assert_eq!(car.variant_for("gravel"), Some("gravel"));
        assert_eq!(car.resolve(None, None).unwrap().corners[0].spring_rate, Some(50000.0));
        assert_eq!(car.resolve(Some("gravel"), None).unwrap().corners[0].spring_rate, Some(40000.0));
        let resolved = car.resolve(None, Some("default-gravel")).unwrap();
        assert_eq!(resolved.corners[0].spring_rate, Some(42000.0));
        assert!(resolved.variants.is_empty() && resolved.setups.is_empty());
        car.suspension[0].top_mounts = vec![[0.0, 0.0, 0.0]];
        car.variants
            .get_mut("gravel")
            .unwrap()
            .patch
            .insert("suspension.LF.top_mounts[0]".into(), serde_json::json!([1.0, 2.0, 3.0]));
        assert_eq!(car.resolve(Some("gravel"), None).unwrap().suspension[0].top_mounts, vec![[1.0, 2.0, 3.0]]);
        assert!(car.resolve(Some("snow"), None).is_err());
        assert!(car.resolve(Some("gravel"), Some("nope")).is_err());
    }

    /// A setup's gear set choice fits that set's ratios; without one the car keeps the ratios it states, and an index
    /// with no set is refused.
    #[test]
    fn a_setup_picks_the_car_s_gear_set() {
        let mut car = Car::new("t");
        car.driveline.gear_ratios = vec![3.0, 2.0];
        let text = car.to_json();
        assert!(!text.contains("gear_set"));
        let set = |name: &str, ratios: &[f64]| GearSet { name: name.into(), ratios: ratios.to_vec() };
        car.driveline.gear_sets = vec![set("short", &[3.0, 2.0]), set("long", &[2.5, 1.5, 1.0])];
        assert_eq!(car.resolve(None, None).unwrap().driveline.gear_ratios, [3.0, 2.0]);
        let pick = |n: f64| Setup {
            variant: None,
            patch: BTreeMap::from([("driveline.gear_set_choice".into(), serde_json::json!(n))]),
        };
        car.setups.insert("long".into(), pick(1.0));
        assert_eq!(car.resolve(None, Some("long")).unwrap().driveline.gear_ratios, [2.5, 1.5, 1.0]);
        assert_eq!(Car::from_json(&car.to_json()).unwrap(), car);
        for wrong in [2.0, -1.0, 0.5] {
            car.setups.insert("wrong".into(), pick(wrong));
            assert!(car.resolve(None, Some("wrong")).is_err_and(|e| e.contains("gear_set_choice")), "{wrong}");
        }
    }

    #[test]
    fn the_optional_driveline_steering_and_tyre_fields_round_trip_and_patch() {
        let mut car = Car::new("t");
        // Absent: not written, so a car without them reads and writes as before.
        let text = car.to_json();
        for key in [
            "gearbox_kind",
            "gear_engagement",
            "shift_time_up",
            "clutch_capacity",
            "road_wheel_lock_rad",
            "vertical_stiffness",
            "tyre_pressure",
        ] {
            assert!(!text.contains(key), "{key}");
        }
        car.driveline.gearbox_kind = Some(GearboxKind::SequentialPaddle);
        car.driveline.gear_engagement = Some(GearEngagement::Dog);
        car.driveline.shift_time_up = Some(0.04);
        car.driveline.shift_time_down = Some(0.06);
        car.driveline.clutch_capacity = Some(650.0);
        car.steering.road_wheel_lock_rad = Some(0.58);
        car.tyres[1].vertical_stiffness = Some(230_000.0);
        car.corners[2].tyre_pressure = Some(230_000.0);
        car.axle_geometry[0].caster = Some(0.06);
        car.axle_geometry[0].kingpin_inclination = Some(0.23);
        car.axle_geometry[0].scrub_radius = Some(0.012);
        car.provenance.insert("driveline.clutch_capacity".into(), Source::Ac);
        let text = car.to_json();
        assert!(text.contains("\"sequential_paddle\""));
        assert_eq!(Car::from_json(&text).unwrap(), car);
        // A variant patches a field the base leaves unset (absent from the base's JSON).
        let mut base = Car::new("t");
        base.variants.insert(
            "gravel".into(),
            Variant {
                surfaces: vec!["gravel".into()],
                patch: BTreeMap::from([
                    ("tyres.front.vertical_stiffness".into(), serde_json::json!(200_000.0)),
                    ("corners.RF.tyre_pressure".into(), serde_json::json!(190_000.0)),
                    ("driveline.clutch_capacity".into(), serde_json::json!(500.0)),
                    ("driveline.gearbox_kind".into(), serde_json::json!("h_pattern")),
                ]),
            },
        );
        let gravel = base.resolve(Some("gravel"), None).unwrap();
        assert_eq!(gravel.tyres[0].vertical_stiffness, Some(200_000.0));
        assert_eq!((gravel.corners[1].tyre_pressure, gravel.corners[0].tyre_pressure), (Some(190_000.0), None));
        assert_eq!(gravel.driveline.clutch_capacity, Some(500.0));
        assert_eq!(gravel.driveline.gearbox_kind, Some(GearboxKind::HPattern));
        assert_eq!(Car::from_json(&base.to_json()).unwrap(), base);
        // An unknown key is still refused, absent or not.
        base.variants.get_mut("gravel").unwrap().patch.insert("driveline.no_such".into(), serde_json::json!(1.0));
        assert!(base.resolve(Some("gravel"), None).unwrap_err().contains("driveline.no_such"));
    }

    #[test]
    fn brake_torque_is_friction_pressure_area_radius() {
        let mut b = Brakes { pad_friction: Some(0.5), ..Brakes::default() };
        b.max_pressure[0] = Some(1.0e6);
        b.wheels[0].piston_area = Some(0.004);
        b.wheels[0].effective_radius = Some(0.1);
        assert_eq!(b.max_torque(0), Some(0.5 * 1.0e6 * 0.004 * 0.1));
        assert_eq!(b.max_torque(2), None);
    }

    #[test]
    fn a_car_round_trips_through_json_with_its_namespace() {
        let mut car = Car::new("t");
        car.mass = Some(1200.0);
        car.provenance.insert("mass".into(), Source::Derived("1/InverseMass".into()));
        car.variants.insert(
            "snow".into(),
            Variant {
                surfaces: vec!["snow".into()],
                patch: BTreeMap::from([("corners.RF.spring_rate".into(), serde_json::json!(1.5))]),
            },
        );
        car.namespaces.insert(
            "ngp".into(),
            Namespace {
                files: vec![NsFile { name: "a.lsp".into(), encoding: None, lines: vec!["k {{mass}}".into()] }],
            },
        );
        let text = car.to_json();
        assert!(text.contains("\"version\": 5"), "{text}");
        assert_eq!(Car::from_json(&text).unwrap(), car);
    }

    /// A discrete setup parameter (`values`) is written and read back, patched by a variant, and absent from a range's
    /// JSON (existing files are unchanged).
    #[test]
    fn a_setup_parameter_may_list_discrete_values() {
        let mut car = Car::new("t");
        car.setup.insert(
            "driveline.final_drive".into(),
            crate::parts::SetupParam { values: Some(vec![3.7, 4.4]), ..Default::default() },
        );
        car.setup.insert(
            "corners.LF.spring_rate".into(),
            crate::parts::SetupParam { min: Some(1.0), max: Some(2.0), step: Some(0.5), values: None },
        );
        car.variants.insert(
            "gravel".into(),
            Variant {
                surfaces: vec!["gravel".into()],
                patch: BTreeMap::from([("setup.driveline.final_drive.values".into(), serde_json::json!([4.4, 5.1]))]),
            },
        );
        let text = car.to_json();
        assert_eq!(text.matches("\"values\"").count(), 1, "{text}");
        assert_eq!(Car::from_json(&text).unwrap(), car);
        let gravel = car.resolve(Some("gravel"), None).unwrap();
        assert_eq!(gravel.setup["driveline.final_drive"].values, Some(vec![4.4, 5.1]));
        assert_eq!(car.resolve(None, None).unwrap().setup["driveline.final_drive"].values, Some(vec![3.7, 4.4]));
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
    fn the_tyre_set_is_optional_identity() {
        let mut car = Car::new("t");
        assert!(!car.to_json().contains("tyre_set"), "an unstated set is not written");
        car.tyre_set = Some(TyreSet::Classic);
        let text = car.to_json();
        assert!(text.contains("\"tyre_set\": \"classic\""), "{text}");
        assert_eq!(Car::from_json(&text).unwrap(), car);
    }

    #[test]
    fn lights_are_optional_identity() {
        let mut car = Car::new("t");
        assert!(!car.to_json().contains("\"lights\""), "unlisted lights are not written");
        let headlamp = Lamp { kelvin: Some(3200.0), ..Lamp::default() };
        let extra = Lamp { colour: Some([255, 204, 0]), ..Lamp::default() };
        let lights = Lights {
            headlamp: Some(headlamp),
            extra: Some(extra),
            dash: Some(Backlight { colour: [0, 255, 0] }),
            ..Lights::default()
        };
        car.lights = Some(lights);
        let text = car.to_json();
        assert!(!text.contains("\"tail\"") && !text.contains("\"candela\""), "only what is stated is written");
        assert_eq!(Car::from_json(&text).unwrap().lights, Some(lights));
        assert_eq!(Car::from_json(&Car::new("t").to_json()).unwrap().lights, None);
    }

    #[test]
    fn version_4_ngp_strut_rates_are_refused_and_other_cars_read() {
        let mut car = Car::new("t");
        car.version = VERSION_4;
        car.corners[0].spring_rate = Some(30000.0);
        // An AC conversion's rates (or a hand-made car's) were element rates: read as they are.
        let back = Car::from_json(&car.to_json()).unwrap();
        assert_eq!((back.version, back.corners[0].spring_rate), (VERSION_5, Some(30000.0)));
        // An NGP import's (its namespace holds the rate's hole) were NGP's figures: refused, kept for the upgrade.
        car.namespaces.insert(
            "ngp".into(),
            Namespace {
                files: vec![NsFile {
                    name: "setups/d_tarmac.lsp".into(),
                    encoding: None,
                    lines: vec!["SpringStiffness {{corner.spring.LF}}".into()],
                }],
            },
        );
        assert!(Car::from_json(&car.to_json()).unwrap_err().contains("strut rates"));
        let (kept, ngp) = Car::from_json_keeping_strut_rates(&car.to_json()).unwrap();
        assert!(ngp && kept.version == VERSION_5 && kept.corners[0].spring_rate == Some(30000.0));
        // A version 5 car with the same hole is the import's own: read.
        car.version = VERSION_5;
        assert!(Car::from_json(&car.to_json()).is_ok());
    }

    #[test]
    fn version_3_takes_an_ngp_drag_coefficient_to_the_true_cd() {
        // An NGP import's coefficient (the hole in its namespace) was NGP's figure: Cd x 1.2040719.
        let mut car = Car::new("t");
        car.version = VERSION_3;
        car.source = Some(Source::Ngp);
        car.aero.drag_coefficient = Some(0.372);
        let ngp = |line: &str| Namespace {
            files: vec![NsFile { name: "common.lsp".into(), encoding: None, lines: vec![line.into()] }],
        };
        car.namespaces.insert("ngp".into(), ngp("DragCoefficient {{drag_coefficient}}"));
        let back = Car::from_json(&car.to_json()).unwrap();
        assert_eq!(back.version, VERSION_5);
        assert_eq!(back.aero.drag_coefficient, Some(0.372 / NGP_DRAG_REFERENCE_DENSITY));
        // Any other car's was already the true Cd: an AC conversion's (derived from its drag area, even with
        // the hole its filled pack's import left) or one whose namespace states the number.
        car.provenance.insert("aero.drag_coefficient".into(), Source::Derived("drag area over frontal area".into()));
        assert_eq!(Car::from_json(&car.to_json()).unwrap().aero.drag_coefficient, Some(0.372));
        car.provenance.clear();
        car.namespaces.insert("ngp".into(), ngp("DragCoefficient 0.45"));
        assert_eq!(Car::from_json(&car.to_json()).unwrap().aero.drag_coefficient, Some(0.372));
    }

    #[test]
    fn version_1_is_upgraded_and_another_refused() {
        let v1 = crate::tests::sample();
        let car = Car::from_json(&v1.to_json()).unwrap();
        assert_eq!((car.version, car.mass, car.source.clone()), (5, Some(1100.0), Some(Source::Ac)));
        assert_eq!(car.aero.drag_coefficient, Some(0.7 / 2.0));
        assert_eq!(car.axles[0].anti_roll_bar, Some(8000.0));
        assert_eq!(car.tyres[0].width, Some(0.2));
        assert_eq!(car.engine.displacement, Some(0.002));
        assert_eq!(car.brakes.total_torque, Some(3000.0));
        assert_eq!(car.axle_geometry[0].track, Some(1.5));
        assert_eq!(car.axles[1].static_camber_deg, Some(-2.0));
        assert_eq!(car.steering.steering_wheel_lock_rad, Some(450.0f64.to_radians()));
        assert_eq!(car.engine.torque.unwrap().at(4000.0), 200.0);
        let err = Car::from_json("{\"version\": 6}").unwrap_err();
        assert!(err.contains("version 6"), "{err}");
    }

    #[test]
    fn version_2_migrates_its_strut_terms_and_diffs() {
        // A version 2 file made from a plain car: corner 0's strut terms in the old terms (no namespace, so no
        // StrutDimZ offset), the front axle's bump-stop override, a mapped centre diff's torque and lock curve.
        let mut v: serde_json::Value = serde_json::to_value(Car::new("old")).unwrap();
        v["version"] = serde_json::json!(2);
        v["mass"] = serde_json::json!(1000.0);
        {
            let c = &mut v["corners"][0];
            c["spring_free_length"] = serde_json::json!({"base": 0.21});
            c["helper_spring_min_length"] = serde_json::json!({"base": 0.044});
            c["helper_spring_length"] = serde_json::json!({"base": 0.11});
            c["helper_spring_rate"] = serde_json::json!({"base": 5000.0});
            c["bump_stop_pos"] = serde_json::json!({"base": 0.15});
            c["droop_stop_pos"] = serde_json::json!({"base": 0.32});
            c["bump_stop_rate"] = serde_json::json!({"base": 100000.0});
            c["bump_stop_damping"] = serde_json::json!({"base": 10000.0});
            c["spring_rate"] = serde_json::json!({"base": 50000.0, "overrides": {"gravel": 40000.0}});
            v["brakes"]["wheels"][0]["effective_radius"] =
                serde_json::json!({"base": 0.12, "overrides": {"gravel": 0.15}});
            v["setup"] =
                serde_json::json!({"corners.LF.spring_rate": {"min": {"base": 1.0, "overrides": {"gravel": 2.0}}}});
            let a = &mut v["axles"][0];
            a["bump_stop_rate"] = serde_json::json!({"base": 200000.0});
            a["bump_stop_damping"] = serde_json::json!({"base": 12000.0});
            a["bump_stop_damping_rebound"] = serde_json::json!({"base": 13000.0});
            v["suspension"][0]["platform_height"] = serde_json::json!({"base": 0.02});
            let centre = &mut v["driveline"]["diffs"]["centre"];
            centre["kind"] = serde_json::json!("mapped");
            centre["preload_torque"] = serde_json::json!({"base": 900.0});
            centre["lock_throttle"] = serde_json::json!({
                "x": {"name": "throttle pedal", "unit": "dimensionless"},
                "y": {"name": "lock", "unit": "dimensionless"}, "points": [[0.0, 0.2], [1.0, 0.9]]});
            let rear = &mut v["driveline"]["diffs"]["rear"];
            rear["kind"] = serde_json::json!("torque_biasing");
            rear["preload_torque"] = serde_json::json!({"base": 40.0});
            v["namespaces"] = serde_json::json!({"ngp": {"files": [
                {"name": "setups/d_tarmac.lsp", "lines": [
                    "SpringLength {{corner.spring_length.LF}} HelperSpringMinLength {{corner.helper_min.LF}} BumpStopStiffnessFront_NGP {{axle.bump_stop.front}}",
                    "CenterDiffMaxTorque {{diff.preload.0}} BumpRubber {{corner.bump_rubber_rate.LF}}"]},
                {"name": "tarmac.lsp", "lines": ["InnerBumpRubberPos {{corner.bump_pos.LF}}"]}
            ]}});
        }
        // An NGP car's strut rates need the NGP module's upgrade (version 5); the structure migrates here.
        assert!(Car::from_json(&v.to_string()).is_err());
        let (car, ngp_rates) = Car::from_json_keeping_strut_rates(&v.to_string()).unwrap();
        assert!(ngp_rates);
        assert_eq!(car.version, 5);
        // Main spring zero travel 0.21 + 0.044, plus the platform, no StrutDimZ carried.
        assert_eq!(car.corners[0].spring_free_strut_length, Some(0.02 + 0.21 + 0.044));
        assert!((car.corners[0].helper_spring_span.unwrap() - (0.11 - 0.044)).abs() < 1e-12);
        assert_eq!(car.corners[0].bump_stop_length, Some(0.15));
        assert_eq!(car.corners[0].droop_stop_length, Some(0.32));
        // The axle's figures override the corner's, per corner.
        assert_eq!(car.corners[0].bump_stop_rate, Some(200000.0));
        assert_eq!(car.corners[1].bump_stop_damping, Some(12000.0));
        assert_eq!(car.corners[0].bump_stop_damping_rebound, Some(13000.0));
        // The mapped diff's torque is its scale torque; the biasing diff's stays its preload.
        assert_eq!(car.driveline.diffs.centre.scale_torque, Some(900.0));
        assert!(car.driveline.diffs.centre.preload_torque.is_none());
        assert_eq!(car.driveline.diffs.rear.preload_torque, Some(40.0));
        // An old override is a patch: a setup field's into the surface's default setup (with its variant),
        // the brake radius's into the variant, a range's into the variant; the plain fields are the bases.
        assert_eq!(car.corners[0].spring_rate, Some(50000.0));
        assert_eq!(car.brakes.wheels[0].effective_radius, Some(0.12));
        assert_eq!(car.setup["corners.LF.spring_rate"].min, Some(1.0));
        assert_eq!(car.variant_for("gravel"), Some("gravel"));
        let gravel = car.resolve(None, Some("default-gravel")).unwrap();
        assert_eq!(gravel.corners[0].spring_rate, Some(40000.0));
        assert_eq!(gravel.brakes.wheels[0].effective_radius, Some(0.15));
        let gravel_variant = car.resolve(Some("gravel"), None).unwrap();
        assert_eq!(gravel_variant.setup["corners.LF.spring_rate"].min, Some(2.0));
        // The lock curve is the plain field now.
        let curve = car.driveline.diffs.centre.lock_throttle.as_ref().unwrap();
        assert_eq!(curve.points, vec![[0.0, 0.2], [1.0, 0.9]]);
        // The namespace's holes follow: renamed, the helper minimum verbatim, the overridden corner rubber
        // verbatim (the front axle's rate is given), the stop position renamed.
        let ns = &car.namespaces["ngp"].files;
        assert!(ns[0].lines[0].contains("{{strut.spring_free_length.LF}}"), "{}", ns[0].lines[0]);
        assert!(ns[0].lines[0].contains("HelperSpringMinLength 0.044"), "{}", ns[0].lines[0]);
        assert!(ns[0].lines[0].contains("{{strut.bump_stop_rate_axle.0}}"), "{}", ns[0].lines[0]);
        assert!(ns[0].lines[1].contains("{{diff.max_torque.0}}"), "{}", ns[0].lines[1]);
        assert!(ns[0].lines[1].contains("BumpRubber 100000"), "{}", ns[0].lines[1]);
        assert!(ns[1].lines[0].contains("{{strut.bump_stop_length.LF}}"), "{}", ns[1].lines[0]);
        // And it round-trips as version 3.
        assert_eq!(Car::from_json(&car.to_json()).unwrap(), car);
    }
}
