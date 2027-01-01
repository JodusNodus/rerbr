//! The car description (`notes/car-model.md`): what the car physically is, with where each number came from, curves as
//! values, and a namespace per simulator for what only that simulator reads.
//!
//! **Everything is optional**: a source says what it knows. **Units**: SI; rates along the element's own line
//! ([`Corner`]). **Frame**: ISO 8855 (`x` forward, `y` left, `z` up). The origin of a car converted from a simulator's
//! files is that simulator's own (an NGP pack's is about 0.2 m above the ground at its init pose, on the rear axle's `x`
//! and the centre plane), and [`crate::parts::Reference`] says where the ground and the rear axle are in it: every
//! position is relative to its source's origin, never silently to the ground. **Provenance** is a map from a field's name
//! (`mass`, `brakes.wheel.LF.effective_radius`) to its [`Source`], not a wrapper on every number: the numbers stay plain,
//! and a field without an entry has the source of the whole file (`Car::source`). **Variants and setups** ([`Variant`],
//! [`Setup`]): the core fields are the car in its base configuration with its base setup; a variant (a hardware kit, e.g.
//! NGP's per-surface files) and then a named setup patch field paths over it ([`Car::resolve`]).
//!
//! A **namespace** ([`Namespace`]) holds what a core field cannot: a simulator's own files, verbatim, with a hole
//! (`{{field}}`) where the core owns a value. Core plus namespace write that simulator's car back exactly; the core alone
//! is what every other model reads.
use crate::parts::{AxleGeometry, Diffs, Point, Reference, SetupParams, Suspension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The version of the format. [`Car::from_json`] refuses a file of another.
pub const VERSION: u32 = 5;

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

/// One butterfly in a cable-operated throttle body feeding a common plenum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Butterfly {
    /// Bore diameter in metres, measured at the plate.
    pub bore: f64,
    /// Fraction of shaft travel from closed to fully open against pedal fraction.
    pub travel: Curve,
}

/// The engine.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Engine {
    /// Torque at full throttle against rpm, N·m. Peaks the makers state: 420 at 4000 rpm for a Rally2
    /// (`citroen-racing-c3-rally2-tech-sheet`), 425 at 5000 for a 1.6 WRC (`volkswagen-2012-polo-r-wrc-press-kit`), 459 at
    /// 4000 for a Group A Celica (`toyota-uk-celica-st185-group-a`).
    pub torque: Option<Curve>,
    pub idle_rpm: Option<f64>,
    pub rev_limit_rpm: Option<f64>,
    /// Rotating inertia of the engine, kg m²: 0.131 for a road 1.4 by its drawings and 0.133 in a test, 0.074 of it the
    /// flywheel (`mrda-2018-engine-inertia-estimation`). No rally engine's is held.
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
    /// The plates of a mechanical throttle body, in parallel. When present these describe the
    /// throttle independently of the inlet area imported from a simulator.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cable_throttle: Vec<Butterfly>,
    /// Bore diameter in metres of the cable-operated butterfly on each cylinder's own runner, where no plenum lies between
    /// the throttles and the inlet valves. In place of `cable_throttle`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_throttle_bore: Option<f64>,
    /// Bore diameter in metres of a motor-driven butterfly before a common plenum, which a control unit moves by its own
    /// pedal map. In place of `cable_throttle` and `runner_throttle_bore`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub electronic_throttle_bore: Option<f64>,
    /// The share of full torque kept while a shift cut runs, dimensionless (0..1): the cut drops the rest.
    #[serde(default)]
    pub torque_cut: Option<f64>,
    /// The engine is turbocharged. For an NGP pack a derived view over its engine-type word (the key itself
    /// stays in the namespace, packed with bits that are not this engine's meaning).
    #[serde(default)]
    pub turbo: Option<bool>,
    /// What the turbocharger is fitted with. Absent, the engine model takes it from the car's group and year.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turbocharger: Option<Turbocharger>,
    /// Absent, the engine model takes it from the car's name, else 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cylinders: Option<u32>,
    /// The geometric compression ratio. Absent, the engine model takes it from the car's group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compression_ratio: Option<f64>,
    /// What holds the idle, where it is known; absent, the engine model takes it from the car's year.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_control: Option<IdleControl>,
    /// How the crank lies in the car and which way it turns: the body turns against it as the engine speeds up. Absent, it
    /// lies across the car, or along it with rear wheel drive. State it where that is wrong: four wheel drive with the
    /// engine along the car, an engine behind the rear axle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crank: Option<Crank>,
    /// Engine mass, kg.
    #[serde(default)]
    pub mass: Option<f64>,
}

impl Engine {
    /// The hardware this engine leaves to the engine model's rules by group and year, by field name.
    pub fn left_to_the_class(&self) -> Vec<&'static str> {
        let throttle = !self.cable_throttle.is_empty()
            || self.runner_throttle_bore.is_some()
            || self.electronic_throttle_bore.is_some();
        [
            ("cable_throttle, runner_throttle_bore or electronic_throttle_bore", throttle),
            ("turbo", self.turbo.is_some()),
            ("turbocharger", self.turbocharger.is_some() || self.turbo != Some(true)),
            ("cylinders", self.cylinders.is_some()),
            ("compression_ratio", self.compression_ratio.is_some()),
            ("idle_control", self.idle_control.is_some()),
        ]
        .into_iter()
        .filter_map(|(field, stated)| (!stated).then_some(field))
        .collect()
    }
}

/// A turbocharger's fittings. Stated as a whole: what is absent here is not fitted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Turbocharger {
    /// Bore diameter in metres of the restrictor before the compressor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restrictor_bore: Option<f64>,
    /// The highest boost a relief valve or the control unit allows, Pa absolute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boost_limit: Option<f64>,
    /// The engine keeps the turbocharger turning with the pedal lifted.
    pub anti_lag: bool,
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

/// How an engine's crank lies in the car and which way it turns, the car driving forward. Nearly every engine turns
/// clockwise seen from the end away from its clutch (the standard rotation of SAE J824), so where the clutch is tells the
/// way. One that turns the other way takes the opposite variant: Honda's B and D engines, clutch on the right, are
/// [`Crank::Across`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Crank {
    /// Across the car, clutch on the left: it turns as the wheels do.
    Across,
    /// Across the car, clutch on the right: it turns against the wheels, and the gearbox has a shaft more to turn the drive
    /// round.
    AcrossReversed,
    /// Along the car, clutch behind the engine.
    Along,
    /// Along the car, clutch ahead of the engine: one behind the rear axle.
    AlongReversed,
}

/// Which wheels the engine drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Fwd,
    Rwd,
    Awd,
}

/// The gearbox, final drive and what the engine's power loses on the way.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Driveline {
    pub layout: Option<Layout>,
    /// Share of the engine's power reaching the wheels at its most torque, 0 to 1. What oil and bearings drag is in it.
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
    /// (`rerbr-car-physics`' `defaults::shift_phases`).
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
    /// peak torque (`rerbr-car-physics`' `defaults::CLUTCH_CAPACITY_FACTOR`).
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
    /// The area of all the caliper's pistons, m²: 0.0046 on an R5's front (`apracing-cp6840-rally-caliper`), 0.0051 to
    /// 0.0053 on a WRC's (`brembo-2009-racing-catalogue`).
    pub piston_area: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Brakes {
    /// The pad's friction at its working temperature: 0.40 to 0.61 on the makers' charts of rally pads
    /// (`pagid-2019-racing-catalogue`, `ferodo-2021-car-racing-catalogue`, `clbrakes-2024-motorsport-catalogue`).
    pub pad_friction: Option<f64>,
    /// `[left front, right front, left rear, right rear]`.
    pub wheels: [BrakeWheel; 4],
    /// The line pressure at full pedal, Pa, `[front, rear]`.
    pub max_pressure: [Option<f64>; 2],
    /// The most brake torque the car can make at the wheels (all four), N·m, as a source states it.
    #[serde(default)]
    pub total_torque: Option<f64>,
    /// The front axle's share of `total_torque`, 0 to 1: 0.65 of 5500 N·m on a WRC car (`croft-white-2006-cranfield`).
    #[serde(default)]
    pub front_share: Option<f64>,
    /// The handbrake's torque on the rear axle (both wheels), N·m.
    #[serde(default)]
    pub handbrake_torque: Option<f64>,
    /// Outer radius of a brake disc, m, per axle `[front, rear]`: a Rally2's are 0.15, in front on tarmac 0.178
    /// (`skoda-2022-fabia-rs-rally2-specs`).
    #[serde(default)]
    pub disc_radius: [Option<f64>; 2],
    /// Mass of one brake disc, kg, per axle `[front, rear]`.
    #[serde(default)]
    pub disc_mass: [Option<f64>; 2],
    /// Whether a brake disc has cooling vanes between its faces, per axle `[front, rear]`; unstated it has.
    #[serde(default)]
    pub disc_ventilated: [Option<bool>; 2],
}

impl Brakes {
    /// A wheel's most brake torque on `surface`: friction × pressure × piston area × effective radius, N·m; `None` where a
    /// factor is missing.
    pub fn max_torque(&self, wheel: usize) -> Option<f64> {
        let w = &self.wheels[wheel];
        Some(self.pad_friction? * self.max_pressure[wheel / 2]? * w.piston_area? * w.effective_radius?)
    }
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aero {
    /// The drag coefficient, dimensionless: drag is `0.5 rho Cd A v^2` at the air's density `rho`.
    pub drag_coefficient: Option<f64>,
    /// The frontal area `drag_coefficient` is taken over, m².
    pub frontal_area: Option<f64>,
    /// The drag area (Cd x A), m², when a source states it without a frontal area (AC's `[AERO]` drag with no
    /// outline measured): a coarser level of the same description, unset when the coefficient and area are known. Road cars
    /// coasting down have 0.65 (Fiesta) and 0.71 to 0.74 (Lancer Evolution) at most (`epa-2012-test-car-list-road-load`), a
    /// winged WRC model 0.85 in the tunnel (`dominy-richardson-2004`).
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
    /// Steering wheel angle over road wheel angle (a magnitude), as a source states it: 13 for the rack homologated for
    /// the Impreza 555 (`fia-1993-homologation-a5480-impreza-555`), 12 on a Focus WRC
    /// (`crashnet-2006-focus-rs-wrc-06-specs`).
    #[serde(default)]
    pub ratio: Option<f64>,
    /// The inner road wheel's steer angle at full lock, radians (the larger of the two): 33° on a Lancer Evo IV and an
    /// Evo X, 38° on a 2008 Impreza WRX (`mitsubishi-1998-lancer-evo-iv-v-technical-information`,
    /// `mitsubishi-2008-lancer-evo-x-front-suspension`, `subaru-2008-impreza-wrx-front-suspension`). Where the
    /// suspension's linkage is known it gives the angle and this is a check; else the steering arm derives from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub road_wheel_lock_rad: Option<f64>,
    /// The share of the road's torque the power steering takes off the steering wheel, 0 to under 1. It changes the
    /// force feedback alone ([`Steering::force_sensitivity`]), never how the car moves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assist: Option<f64>,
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
    /// The tyre's vertical (radial) stiffness, N/m at catalogue reference pressure: the spring between the rim and the
    /// ground. Road tyres measure 194 kN/m at 1.86 bar and 272 at 2.97 (225/45 R17,
    /// `lee-yoon-kim-2021-tire-stiffness-pressure`), 163-262 over 0-8 kN at 2.2 bar, about a tenth less rolling
    /// (205/60 R15, `zegelaar-1998-tyre-dynamic-response`); no rally tyre's is held. The physical car's hubs ride on it
    /// as a linear spring (`rerbr-car-physics` `build_core`) where it is stated; where not, the tyre model's own vertical
    /// curve applies.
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

    /// The wheel force curve's sensitivity (NGP's `ForceFeedbackSensitivity_NGP`; the force goes with one over it): 100
    /// without power steering, 200 with one that takes half the torque off.
    pub fn force_sensitivity(&self) -> f64 {
        100.0 / (1.0 - self.assist.unwrap_or(0.0).clamp(0.0, 0.9))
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
    /// The main spring's free length along the strut: the strut length at which the main spring's force is zero (its
    /// branch alone), m. Strut lengths here are measured along the strut axis from the strut's foot on the lower arm
    /// (the reference every field below uses), as the setup has it, layered by surface. It sets the ride height: on
    /// tarmac makers stand an i20 R5 69 mm lower in front and 88 behind than on gravel, a Fabia R5 75 at both ends
    /// (`scribd-hyundai-i20-r5-user-manual`, `scribd-skoda-fabia-r5-user-manual-2017`), an old Escort 25
    /// (`ford-rs-escort-rally-preparation-manual`).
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
    /// The strut length at full extension, where the droop stop engages, m along the strut (from its foot). Between the
    /// stops a Lancer Evo V had 0.16 m for tarmac (`rallycars-com-lancer-evo-v-specs`), a GR Yaris Rally1 has 0.27
    /// (`toyota-gazoo-2025-gr-yaris-rally1-specs`).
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
    /// Running gauge pressure in Pa for NGP and for reading older setups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tyre_pressure: Option<f64>,
    /// Gauge pressure in Pa at the stage's initial tyre temperature, after the warmers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tyre_start_pressure: Option<f64>,
}

/// What belongs to a whole axle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AxleSetup {
    /// N/m of element travel difference: the force on the bar per metre of difference in the two sides' element
    /// travel. NGP applies it so (its roll-bar force is `-stiffness * (left strut travel - right strut travel)`,
    /// along the strut); AC states it per hub-height difference, its element being the wheel at
    /// `motion_ratio_at_init = 1` (see [`Corner`]).
    pub anti_roll_bar: Option<f64>,
    /// Static camber at rest, degrees (negative: the top leans in), as a source states it: -2.0 in front and -1.3
    /// behind on a Clio Rally4 for tarmac (`autotecnica-2024-clio-rally4-tecnica`), about -1 to -1.5 in front and none
    /// behind for gravel (`focusrs-forum-rally-alignment-specs`).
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

/// A car.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Car {
    /// [`VERSION`].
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
    /// About the centre of gravity, kg m²: `[roll (x), pitch (y), yaw (z)]`. For a car nobody measured, a regression on
    /// 407 cars by wheelbase, track, roof height and weight (`allen-2003-passenger-vehicle-inertia-estimation`) gives
    /// the 52 small cars of `heydinger-1999-nhtsa-inertial-parameters` within about a tenth.
    pub inertia: Option<[f64; 3]>,
    /// The centre of gravity in the frame of this module, m. Small road cars have it at 0.388 of their roof's height,
    /// give or take 0.016 (the same 52 cars). Rally cars weighed: 0.51 m high on a 208 R2
    /// (`vut-race-car-suspension-kinematics`), 0.52 on a Group 2 Starlet (`feup-2009-rio-competition-car-dynamics`),
    /// 0.54 on a Group A Favorit (`vsb-2015-favorit-gra-front-suspension`), the last two within a few centimetres.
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

/// Sets one patch entry in the car's JSON: a value at a field path (the names provenance uses). An unknown path is an
/// error; a `setup.<parameter>.<min|max|step|values>` entry may open a parameter the car does not list. `Ok(true)` when
/// the path's last key was absent (a field serialized only when set): the caller checks that the field exists
/// ([`Car::resolve`]).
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
        Car { version: VERSION, name: name.into(), ..Car::default() }
    }

    /// Reads a car of this [`VERSION`]; refuses another, and a variant or setup that does not resolve.
    pub fn from_json(text: &str) -> Result<Car, String> {
        #[derive(Deserialize)]
        struct Head {
            version: u32,
        }
        let head: Head = serde_json::from_str(text).map_err(|e| format!("car: {e}"))?;
        if head.version != VERSION {
            return Err(format!(
                "the car's format is version {}, this ReRBR reads version {VERSION}: install or convert the car again",
                head.version
            ));
        }
        let car: Car = serde_json::from_str(text).map_err(|e| format!("car: {e}"))?;
        car.check_patches()?;
        Ok(car)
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
            "assist",
            "vertical_stiffness",
            "tyre_pressure",
            "tyre_start_pressure",
            "crank",
        ] {
            assert!(!text.contains(key), "{key}");
        }
        car.driveline.gearbox_kind = Some(GearboxKind::SequentialPaddle);
        car.driveline.gear_engagement = Some(GearEngagement::Dog);
        car.driveline.shift_time_up = Some(0.04);
        car.driveline.shift_time_down = Some(0.06);
        car.driveline.clutch_capacity = Some(650.0);
        car.engine.crank = Some(Crank::AlongReversed);
        car.steering.road_wheel_lock_rad = Some(0.58);
        car.steering.assist = Some(0.5);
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
    fn another_version_is_refused() {
        for version in [1, 4, 6] {
            let text = Car { version, ..Car::new("t") }.to_json();
            let err = Car::from_json(&text).unwrap_err();
            assert!(err.contains(&format!("version {version}, this ReRBR reads version 5")), "{err}");
        }
    }
}
