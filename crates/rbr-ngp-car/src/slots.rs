//! The mapping table: each core field, the NGP keys (sites) that carry it, and the conversion between them.
//!
//! NGP frame to the spec's axes (ISO 8855, x forward, y left, z up): NGP's `x` is to the left, `y` is backwards (the front
//! axle is at negative `y`), `z` up: `[x, y, z]` -> `[-y, x, z]`. The origin stays the pack's (on the rear axle's x and the
//! centre plane, about 0.2 m above the ground at the init pose); `Car::reference` says where the ground is.
//!
//! Wheels: the core's `[LF, RF, LR, RR]`; NGP names the rear ones `LR`/`RR` in the brake keys and `LB`/`RB` in the wheel
//! blocks and the setup's.

use rbr_car_spec::car::{Axis, Car, Curve};
use rbr_car_spec::parts::{DiffKind, SuspensionKind};
use rbr_car_spec::Downforce;

/// What a file of the pack is, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// `common.lsp`.
    Common,
    /// `<surface>.lsp`.
    Surface,
    /// `r_<surface>.lsp`: the options the garage offers, and the car's own values the garage shows.
    Options,
    /// `setups/d_<surface>.lsp`: the car's default setup on a surface.
    Setup,
}

/// The role and surface of a file by its path in the pack; `None` for any other file.
pub fn file_role(name: &str) -> Option<(Role, Option<&'static str>)> {
    let name = name.to_ascii_lowercase();
    let surface = |s: &str| ["tarmac", "gravel", "snow"].into_iter().find(|k| *k == s);
    if name == "common.lsp" {
        return Some((Role::Common, None));
    }
    if let Some(s) = name.strip_prefix("setups/d_").and_then(|n| n.strip_suffix(".lsp")) {
        return surface(s).map(|s| (Role::Setup, Some(s)));
    }
    if let Some(s) = name.strip_prefix("r_").and_then(|n| n.strip_suffix(".lsp")) {
        return surface(s).map(|s| (Role::Options, Some(s)));
    }
    name.strip_suffix(".lsp").and_then(surface).map(|s| (Role::Surface, Some(s)))
}

/// The order the files' values are taken in: the common file, then the surfaces, tarmac first.
pub fn file_rank(name: &str) -> (usize, usize) {
    let (role, surface) = file_role(name).unzip();
    let role = match role {
        Some(Role::Common) => 0,
        Some(Role::Surface) => 1,
        Some(Role::Options) => 2,
        Some(Role::Setup) => 3,
        None => 4,
    };
    (role, ["tarmac", "gravel", "snow"].iter().position(|s| Some(*s) == surface.flatten()).unwrap_or(0))
}

/// One key that carries a core value.
#[derive(Clone, Debug)]
pub struct Site {
    pub role: Role,
    /// The group labels the key sits under (the end of its path).
    pub under: Vec<String>,
    pub key: String,
}

fn site(role: Role, under: &[&str], key: &str) -> Site {
    Site { role, under: under.iter().map(|s| s.to_string()).collect(), key: key.to_owned() }
}

/// How a site's numbers become the core value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv {
    Id,
    /// `1 / x` (an inverse mass).
    Recip,
    /// An inverse inertia diagonal `[x, y, z]` in NGP's frame to `[roll, pitch, yaw]`: `[1/y, 1/x, 1/z]`.
    Inertia,
    /// A position in NGP's frame to the spec's.
    Position,
    /// A loss in percent to an efficiency: `1 - x / 100`.
    Efficiency,
    /// A percentage to a fraction: `x / 100`.
    Percent,
    /// A torque-biasing diff's lock in NGP to the share of the axle's torque it holds between its outputs: `x / 2`.
    /// NGP takes the lock torque from what the last step's transfer left of the limit, so it settles at half of it
    /// (`notes/ngp.md`, "Differential locks").
    Lock,
    /// [`Conv::Lock`] of a percentage: `x / 200`.
    LockPercent,
    /// A quarter of the value (one cylinder's volume of the whole): forward `x4`, back `/4` (exact in binary).
    Quarter,
    /// Steering-wheel turns (centre to full lock, one side) to that angle in radians: `x * 2π`.
    Turns,
    /// NGP's drag coefficient to the true Cd: `x / ρ_ref`. NGP's drag is `0.5 (ρ / ρ_ref) x A v²`
    /// ([`NGP_DRAG_REFERENCE_DENSITY`]), the physical `0.5 ρ Cd A v²` with Cd = x / ρ_ref.
    DragDensity,
}

/// The air density NGP's drag divides by, kg/m³ (`rbr_physics::car_body::downforce::REFERENCE_DENSITY`, the
/// same `f32`): its `DragCoefficient` is the true Cd times this.
pub const NGP_DRAG_REFERENCE_DENSITY: f64 = 1.204_071_9_f32 as f64;

impl Conv {
    pub fn forward(self, v: &[f64]) -> Vec<f64> {
        match self {
            Conv::Id => v.to_vec(),
            Conv::Recip => v.iter().map(|x| 1.0 / x).collect(),
            Conv::Inertia => vec![1.0 / v[1], 1.0 / v[0], 1.0 / v[2]],
            Conv::Position => vec![-v[1], v[0], v[2]],
            Conv::Efficiency => vec![1.0 - v[0] / 100.0],
            Conv::Percent => vec![v[0] / 100.0],
            Conv::Lock => vec![v[0] / 2.0],
            Conv::LockPercent => vec![v[0] / 200.0],
            Conv::Quarter => vec![v[0] * 4.0],
            Conv::Turns => vec![v[0] * std::f64::consts::TAU],
            Conv::DragDensity => vec![v[0] / NGP_DRAG_REFERENCE_DENSITY],
        }
    }

    pub fn inverse(self, v: &[f64]) -> Vec<f64> {
        match self {
            Conv::Id => v.to_vec(),
            Conv::Recip => v.iter().map(|x| 1.0 / x).collect(),
            Conv::Inertia => vec![1.0 / v[1], 1.0 / v[0], 1.0 / v[2]],
            Conv::Position => vec![v[1], -v[0], v[2]],
            Conv::Efficiency => vec![(1.0 - v[0]) * 100.0],
            Conv::Percent => vec![v[0] * 100.0],
            Conv::Lock => vec![v[0] * 2.0],
            Conv::LockPercent => vec![v[0] * 200.0],
            Conv::Quarter => vec![v[0] / 4.0],
            Conv::Turns => vec![v[0] / std::f64::consts::TAU],
            Conv::DragDensity => vec![v[0] * NGP_DRAG_REFERENCE_DENSITY],
        }
    }
}

/// The end of a hole's id whose number is a torque-biasing diff's lock as NGP reads it ([`Conv::Lock`]). A hole without
/// it writes the core's number as it stands: the cars `fill` makes, whose core is their source's.
pub const NGP_LOCK: &str = ".ngp_lock";

impl Conv {
    /// The conversion of a hole with [`NGP_LOCK`], from the one of its slot or range.
    pub fn of_ngp_lock(self) -> Conv {
        if self == Conv::Percent {
            Conv::LockPercent
        } else {
            Conv::Lock
        }
    }
}

/// A place in the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bind {
    Mass,
    Inertia,
    Cg,
    FrontalArea,
    DragCoefficient,
    DownforceFront,
    DownforceRear,
    TyreRadius,
    TyreCarcass(usize),
    TreadDepth(usize),
    TreadWidth(usize),
    HubOffset(usize),
    TyreVertical(usize),
    SteerLock,
    RackTravel,
    IdleRpm,
    RevLimit,
    EngineDisplacement,
    BrakeCoefficient,
    InletArea,
    TorqueCut,
    EngineInertia,
    GearboxIn,
    GearboxOut,
    Efficiency,
    PadFriction,
    BrakeRadius(usize),
    BrakePiston(usize),
    BrakePressure(usize),
    CornerMass(usize),
    Spring(usize),
    Bump(usize),
    Rebound(usize),
    FastBump(usize),
    FastBumpThreshold(usize),
    HelperRate(usize),
    TyrePressure(usize),
    RollBar(usize),
    LowerPivot(usize),
    LowerAxis(usize),
    LowerLength(usize),
    RackEnd(usize),
    RackAxis(usize),
    TieRod(usize),
    TopMount(usize, usize),
    TopChoice(usize),
    Platform(usize),
    Inclination(usize),
    LockPower(usize),
    LockCoast(usize),
    CentreHandbrakeRelease,
    EngageTime,
    DisengageTime,
    ShiftLatency,
}

/// A core value as a slot holds it: a number or a vector. (A surface's or a setup's own value for the field
/// is not this: it is a patch entry, see `crate`'s claims.)
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    N(f64),
    V(Vec<f64>),
}

const SPEED_150_KMH: f64 = 150.0 / 3.6;

fn force(car: &mut Car) -> &mut Downforce {
    car.aero.downforce.get_or_insert(Downforce { reference_speed: SPEED_150_KMH, front: 0.0, rear: 0.0 })
}

impl Bind {
    /// Whether a differing hit patches (a variant's or a setup's) rather than staying verbatim in the
    /// namespace: the binds that always carried per-surface values (springs, dampers, brakes, bars, the
    /// setup's geometry choices, the diffs' locks, the fitted tyres), and the body values a surface file restates (mass,
    /// centre of gravity, inertia, each corner's unsprung mass): the boot loads the surface file after
    /// the common file, so what runs on a surface is the surface file's value where it states one
    /// (`notes/car-model.md`). Every other bind claims only the base value's hits, as the format did
    /// before variants: the resolved car is the car every surface always built from the base.
    pub fn patches(self) -> bool {
        use Bind::*;
        matches!(
            self,
            Mass | Inertia
                | Cg
                | CornerMass(_)
                | TyreCarcass(_)
                | TreadDepth(_)
                | TreadWidth(_)
                | HubOffset(_)
                | TyreVertical(_)
                | BrakeRadius(_)
                | BrakePiston(_)
                | BrakePressure(_)
                | Spring(_)
                | Bump(_)
                | Rebound(_)
                | FastBump(_)
                | FastBumpThreshold(_)
                | HelperRate(_)
                | TyrePressure(_)
                | RollBar(_)
                | TieRod(_)
                | TopChoice(_)
                | Platform(_)
                | Inclination(_)
                | LockPower(_)
                | LockCoast(_)
                | CentreHandbrakeRelease
                | SteerLock
        )
    }

    /// The core field's path, for errors that name what is missing (e.g. a spec written before the field existed).
    pub fn field(self) -> String {
        use Bind::*;
        let wheel = |w: usize| BRAKE_WHEEL[w];
        let axle = |a: usize| ["front", "rear"][a];
        let diff = |g: usize| ["centre", "front", "rear"][g];
        match self {
            Mass => "mass".into(),
            Inertia => "inertia".into(),
            Cg => "cg".into(),
            FrontalArea => "aero.frontal_area".into(),
            DragCoefficient => "aero.drag_coefficient".into(),
            DownforceFront => "aero.downforce.front".into(),
            DownforceRear => "aero.downforce.rear".into(),
            TyreRadius => "tyre_radius".into(),
            TyreCarcass(a) => format!("tyres.{}.carcass_radius", axle(a)),
            TreadDepth(a) => format!("tyres.{}.tread_depth", axle(a)),
            TreadWidth(a) => format!("tyres.{}.tread_width", axle(a)),
            HubOffset(a) => format!("tyres.{}.hub_offset", axle(a)),
            TyreVertical(a) => format!("tyres.{}.vertical_stiffness", axle(a)),
            SteerLock => "steering.steering_wheel_lock_rad".into(),
            RackTravel => "steering.rack_travel_per_turn".into(),
            IdleRpm => "engine.idle_rpm".into(),
            RevLimit => "engine.rev_limit_rpm".into(),
            EngineInertia => "engine.inertia".into(),
            EngineDisplacement => "engine.displacement".into(),
            BrakeCoefficient => "engine.brake_coefficient".into(),
            InletArea => "engine.inlet_area".into(),
            TorqueCut => "engine.torque_cut".into(),
            GearboxIn => "driveline.gearbox_inertia[0]".into(),
            GearboxOut => "driveline.gearbox_inertia[1]".into(),
            Efficiency => "driveline.efficiency".into(),
            PadFriction => "brakes.pad_friction".into(),
            BrakeRadius(w) => format!("brakes.wheel.{}.effective_radius", wheel(w)),
            BrakePiston(w) => format!("brakes.wheel.{}.piston_area", wheel(w)),
            BrakePressure(a) => format!("brakes.max_pressure.{}", axle(a)),
            CornerMass(w) => format!("corners.{}.unsprung_mass", wheel(w)),
            Spring(w) => format!("corners.{}.spring_rate", wheel(w)),
            Bump(w) => format!("corners.{}.bump_damping", wheel(w)),
            Rebound(w) => format!("corners.{}.rebound_damping", wheel(w)),
            FastBump(w) => format!("corners.{}.fast_bump_damping", wheel(w)),
            FastBumpThreshold(w) => format!("corners.{}.fast_bump_threshold", wheel(w)),
            HelperRate(w) => format!("corners.{}.helper_spring_rate", wheel(w)),
            TyrePressure(w) => format!("corners.{}.tyre_pressure", wheel(w)),
            RollBar(a) => format!("axles.{}.anti_roll_bar", axle(a)),
            LowerPivot(w) => format!("suspension.{}.lower_arm_pivot", wheel(w)),
            LowerAxis(w) => format!("suspension.{}.lower_arm_axis", wheel(w)),
            LowerLength(w) => format!("suspension.{}.lower_arm_length", wheel(w)),
            RackEnd(w) => format!("suspension.{}.rack_end", wheel(w)),
            RackAxis(w) => format!("suspension.{}.rack_axis", wheel(w)),
            TieRod(w) => format!("suspension.{}.tie_rod_length", wheel(w)),
            TopMount(w, k) => format!("suspension.{}.top_mounts[{k}]", wheel(w)),
            TopChoice(w) => format!("suspension.{}.top_mount_choice", wheel(w)),
            Platform(w) => format!("suspension.{}.platform_height", wheel(w)),
            Inclination(w) => format!("suspension.{}.axle_inclination", wheel(w)),
            LockPower(g) => format!("driveline.diffs.{}.lock_power", diff(g)),
            LockCoast(g) => format!("driveline.diffs.{}.lock_coast", diff(g)),
            CentreHandbrakeRelease => "driveline.diffs.centre.handbrake_release".into(),
            EngageTime => "driveline.gear_engage_time".into(),
            DisengageTime => "driveline.gear_disengage_time".into(),
            ShiftLatency => "driveline.shift_latency".into(),
        }
    }

    pub fn get(self, car: &Car) -> Option<Val> {
        use Bind::*;
        match self {
            Mass => car.mass.map(Val::N),
            Inertia => car.inertia.map(|v| Val::V(v.to_vec())),
            Cg => car.cg.map(|v| Val::V(v.to_vec())),
            FrontalArea => car.aero.frontal_area.map(Val::N),
            DragCoefficient => car.aero.drag_coefficient.map(Val::N),
            DownforceFront => car.aero.downforce.map(|d| Val::N(d.front)),
            DownforceRear => car.aero.downforce.map(|d| Val::N(d.rear)),
            TyreRadius => car.tyre_radius.map(Val::N),
            TyreCarcass(a) => car.tyres[a].carcass_radius.map(Val::N),
            TreadDepth(a) => car.tyres[a].tread_depth.map(Val::N),
            TreadWidth(a) => car.tyres[a].tread_width.map(Val::N),
            HubOffset(a) => car.tyres[a].hub_offset.map(Val::N),
            TyreVertical(a) => car.tyres[a].vertical_stiffness.map(Val::N),
            SteerLock => car.steering.steering_wheel_lock_rad.map(Val::N),
            RackTravel => car.steering.rack_travel_per_turn.map(Val::N),
            IdleRpm => car.engine.idle_rpm.map(Val::N),
            RevLimit => car.engine.rev_limit_rpm.map(Val::N),
            EngineDisplacement => car.engine.displacement.map(Val::N),
            BrakeCoefficient => car.engine.brake_coefficient.map(Val::N),
            InletArea => car.engine.inlet_area.map(Val::N),
            TorqueCut => car.engine.torque_cut.map(Val::N),
            EngineInertia => car.engine.inertia.map(Val::N),
            GearboxIn => car.driveline.gearbox_inertia.map(|g| Val::N(g[0])),
            GearboxOut => car.driveline.gearbox_inertia.map(|g| Val::N(g[1])),
            Efficiency => car.driveline.efficiency.map(Val::N),
            PadFriction => car.brakes.pad_friction.map(Val::N),
            BrakeRadius(w) => car.brakes.wheels[w].effective_radius.map(Val::N),
            BrakePiston(w) => car.brakes.wheels[w].piston_area.map(Val::N),
            BrakePressure(a) => car.brakes.max_pressure[a].map(Val::N),
            CornerMass(w) => car.corners[w].unsprung_mass.map(Val::N),
            Spring(w) => car.corners[w].spring_rate.map(Val::N),
            Bump(w) => car.corners[w].bump_damping.map(Val::N),
            Rebound(w) => car.corners[w].rebound_damping.map(Val::N),
            FastBump(w) => car.corners[w].fast_bump_damping.map(Val::N),
            FastBumpThreshold(w) => car.corners[w].fast_bump_threshold.map(Val::N),
            HelperRate(w) => car.corners[w].helper_spring_rate.map(Val::N),
            TyrePressure(w) => car.corners[w].tyre_pressure.map(Val::N),
            RollBar(a) => car.axles[a].anti_roll_bar.map(Val::N),
            LowerPivot(w) => car.suspension[w].lower_arm_pivot.map(|v| Val::V(v.to_vec())),
            LowerAxis(w) => car.suspension[w].lower_arm_axis.map(|v| Val::V(v.to_vec())),
            LowerLength(w) => car.suspension[w].lower_arm_length.map(Val::N),
            RackEnd(w) => car.suspension[w].rack_end.map(|v| Val::V(v.to_vec())),
            RackAxis(w) => car.suspension[w].rack_axis.map(|v| Val::V(v.to_vec())),
            TieRod(w) => car.suspension[w].tie_rod_length.map(Val::N),
            TopMount(w, k) => car.suspension[w].top_mounts.get(k).map(|v| Val::V(v.to_vec())),
            TopChoice(w) => car.suspension[w].top_mount_choice.map(Val::N),
            Platform(w) => car.suspension[w].platform_height.map(Val::N),
            Inclination(w) => car.suspension[w].axle_inclination.map(Val::N),
            LockPower(g) => car.driveline.diffs.get(g).lock_power.map(Val::N),
            LockCoast(g) => car.driveline.diffs.get(g).lock_coast.map(Val::N),
            CentreHandbrakeRelease => car.driveline.diffs.centre.handbrake_release.map(Val::N),
            EngageTime => car.driveline.gear_engage_time.map(Val::N),
            DisengageTime => car.driveline.gear_disengage_time.map(Val::N),
            ShiftLatency => car.driveline.shift_latency.map(Val::N),
        }
    }

    pub fn set(self, car: &mut Car, v: Val) {
        use Bind::*;
        let n = |v: &Val| match v {
            Val::N(x) => *x,
            _ => unreachable!("a scalar slot"),
        };
        let v3 = |v: &Val| match v {
            Val::V(x) => [x[0], x[1], x[2]],
            _ => unreachable!("a vector slot"),
        };
        match self {
            Mass => car.mass = Some(n(&v)),
            Inertia => car.inertia = Some(v3(&v)),
            Cg => car.cg = Some(v3(&v)),
            FrontalArea => car.aero.frontal_area = Some(n(&v)),
            DragCoefficient => car.aero.drag_coefficient = Some(n(&v)),
            DownforceFront => {
                force(car).front = n(&v);
            }
            DownforceRear => {
                force(car).rear = n(&v);
            }
            TyreRadius => car.tyre_radius = Some(n(&v)),
            TyreCarcass(a) => car.tyres[a].carcass_radius = Some(n(&v)),
            TreadDepth(a) => car.tyres[a].tread_depth = Some(n(&v)),
            TreadWidth(a) => car.tyres[a].tread_width = Some(n(&v)),
            HubOffset(a) => car.tyres[a].hub_offset = Some(n(&v)),
            TyreVertical(a) => car.tyres[a].vertical_stiffness = Some(n(&v)),
            SteerLock => car.steering.steering_wheel_lock_rad = Some(n(&v)),
            RackTravel => car.steering.rack_travel_per_turn = Some(n(&v)),
            IdleRpm => car.engine.idle_rpm = Some(n(&v)),
            RevLimit => car.engine.rev_limit_rpm = Some(n(&v)),
            EngineDisplacement => car.engine.displacement = Some(n(&v)),
            BrakeCoefficient => car.engine.brake_coefficient = Some(n(&v)),
            InletArea => car.engine.inlet_area = Some(n(&v)),
            TorqueCut => car.engine.torque_cut = Some(n(&v)),
            EngineInertia => car.engine.inertia = Some(n(&v)),
            GearboxIn => car.driveline.gearbox_inertia.get_or_insert([0.0; 2])[0] = n(&v),
            GearboxOut => car.driveline.gearbox_inertia.get_or_insert([0.0; 2])[1] = n(&v),
            Efficiency => car.driveline.efficiency = Some(n(&v)),
            PadFriction => car.brakes.pad_friction = Some(n(&v)),
            BrakeRadius(w) => car.brakes.wheels[w].effective_radius = Some(n(&v)),
            BrakePiston(w) => car.brakes.wheels[w].piston_area = Some(n(&v)),
            BrakePressure(a) => car.brakes.max_pressure[a] = Some(n(&v)),
            CornerMass(w) => car.corners[w].unsprung_mass = Some(n(&v)),
            Spring(w) => car.corners[w].spring_rate = Some(n(&v)),
            Bump(w) => car.corners[w].bump_damping = Some(n(&v)),
            Rebound(w) => car.corners[w].rebound_damping = Some(n(&v)),
            FastBump(w) => car.corners[w].fast_bump_damping = Some(n(&v)),
            FastBumpThreshold(w) => car.corners[w].fast_bump_threshold = Some(n(&v)),
            HelperRate(w) => car.corners[w].helper_spring_rate = Some(n(&v)),
            TyrePressure(w) => car.corners[w].tyre_pressure = Some(n(&v)),
            RollBar(a) => car.axles[a].anti_roll_bar = Some(n(&v)),
            LowerPivot(w) => {
                car.suspension[w].kind = Some(SuspensionKind::Strut);
                car.suspension[w].lower_arm_pivot = Some(v3(&v));
            }
            LowerAxis(w) => car.suspension[w].lower_arm_axis = Some(v3(&v)),
            LowerLength(w) => car.suspension[w].lower_arm_length = Some(n(&v)),
            RackEnd(w) => car.suspension[w].rack_end = Some(v3(&v)),
            RackAxis(w) => car.suspension[w].rack_axis = Some(v3(&v)),
            TieRod(w) => car.suspension[w].tie_rod_length = Some(n(&v)),
            TopMount(w, k) => {
                let mounts = &mut car.suspension[w].top_mounts;
                debug_assert_eq!(mounts.len(), k, "top mounts are claimed in order");
                mounts.push(v3(&v));
            }
            TopChoice(w) => car.suspension[w].top_mount_choice = Some(n(&v)),
            Platform(w) => car.suspension[w].platform_height = Some(n(&v)),
            Inclination(w) => car.suspension[w].axle_inclination = Some(n(&v)),
            LockPower(g) => {
                let d = car.driveline.diffs.get_mut(g);
                d.lock_power = Some(n(&v));
                // Knot 0 of the mapped lock's throttle map is this same key (see the map slots).
                lock_knot(&mut d.lock_throttle, LockMap::Throttle, 0)[1] = n(&v);
            }
            LockCoast(g) => {
                let d = car.driveline.diffs.get_mut(g);
                d.lock_coast = Some(n(&v));
                lock_knot(&mut d.lock_brake, LockMap::Brake, 0)[1] = n(&v);
            }
            CentreHandbrakeRelease => car.driveline.diffs.centre.handbrake_release = Some(n(&v)),
            EngageTime => car.driveline.gear_engage_time = Some(n(&v)),
            DisengageTime => car.driveline.gear_disengage_time = Some(n(&v)),
            ShiftLatency => car.driveline.shift_latency = Some(n(&v)),
        }
    }
}

/// A core field with the keys that carry it.
#[derive(Clone, Debug)]
pub struct Slot {
    /// The hole's name in the namespace text.
    pub id: String,
    pub bind: Bind,
    pub conv: Conv,
    pub sites: Vec<Site>,
}

/// The wheel names: the brake keys' `LR`/`RR` and the wheel blocks' and setups' `LB`/`RB`.
const BRAKE_WHEEL: [&str; 4] = ["LF", "RF", "LR", "RR"];
const BLOCK_WHEEL: [&str; 4] = ["LF", "RF", "LB", "RB"];
/// The top mount positions a wheel's options list (`vecTopMount00` to `07`).
const TOP_MOUNTS: usize = 8;
const AXLE: [&str; 2] = ["Front", "Rear"];

const BODY: &[&str] = &["CAR_ROOT"];
const SETUP_CAR: &[&str] = &["CarSetup", "Car"];
const SETUP_DRIVE: &[&str] = &["CarSetup", "Drive"];

impl Bind {
    /// The diff (centre, front, rear) whose lock this is.
    pub fn lock_of(self) -> Option<usize> {
        match self {
            Bind::LockPower(g) | Bind::LockCoast(g) => Some(g),
            _ => None,
        }
    }
}

/// The diff whose lock range the options key `stem` states.
pub fn lock_range_of(stem: &str) -> Option<usize> {
    let name = stem.strip_suffix("DiffMapLockPct")?;
    ["Center", "Front", "Rear"].iter().position(|n| *n == name)
}

/// A mapped diff's lock maps: the pedal maps are 11 knots evenly over 0..1, the speed map's knots are
/// at its velocity keys.
#[derive(Clone, Copy)]
enum LockMap {
    Throttle,
    Brake,
}

/// Knot `k` of a lock map's base curve, the curve made (with its axes) and padded up to it as needed,
/// whatever order the keys arrive in. (The full maps and their per-surface setups are claimed in `crate`.)
fn lock_knot(curve: &mut Option<Curve>, map: LockMap, k: usize) -> &mut [f64; 2] {
    let (input, unit) = match map {
        LockMap::Throttle => ("throttle pedal", "dimensionless"),
        LockMap::Brake => ("brake pedal", "dimensionless"),
    };
    let c = curve.get_or_insert_with(|| Curve {
        x: Axis::new(input, unit),
        y: Axis::new("lock", "dimensionless"),
        points: Vec::new(),
    });
    while c.points.len() <= k {
        let i = c.points.len();
        c.points.push([i as f64 / 10.0, 0.0]);
    }
    &mut c.points[k]
}

/// Every slot except the torque curve, the strut terms, the bump stops' effective figures and the diffs'
/// maximum torques and lock maps (those are claimed in `crate`, where their conversions need context).
pub fn slots() -> Vec<Slot> {
    let mut out = Vec::new();
    let mut add = |id: String, bind: Bind, conv: Conv, sites: Vec<Site>| out.push(Slot { id, bind, conv, sites });
    use Bind::*;
    use Role::*;
    add(
        "mass".into(),
        Mass,
        Conv::Recip,
        vec![
            site(Common, BODY, "InverseMass"),
            site(Surface, BODY, "InverseMass"),
            site(Options, &["CarOptions"], "InverseMass"),
        ],
    );
    add(
        "inertia".into(),
        Inertia,
        Conv::Inertia,
        vec![
            site(Common, BODY, "vecLocalInverseInertiaDiagonal"),
            site(Surface, BODY, "vecLocalInverseInertiaDiagonal"),
            site(Options, &["CarOptions"], "vecLocalInverseInertiaDiagonal"),
        ],
    );
    add(
        "cg".into(),
        Cg,
        Conv::Position,
        vec![
            site(Common, &["CAR_BODY"], "vecCenterOfGravity"),
            site(Surface, &["CAR_BODY"], "vecCenterOfGravity"),
            site(Options, &["CarOptions"], "vecCenterOfGravity"),
        ],
    );
    let plain =
        |id: &str, bind, role, under: &[&str], key: &str| (id.to_owned(), bind, Conv::Id, vec![site(role, under, key)]);
    let mut singles = vec![
        plain("frontal_area", FrontalArea, Common, BODY, "FrontArea"),
        (
            "drag_coefficient".to_owned(),
            DragCoefficient,
            Conv::DragDensity,
            vec![site(Common, BODY, "DragCoefficient")],
        ),
        plain("downforce.front", DownforceFront, Common, BODY, "FrontDownforce_NGP"),
        plain("downforce.rear", DownforceRear, Common, BODY, "RearDownforce_NGP"),
        plain("tyre_radius", TyreRadius, Common, BODY, "EffWheelRadius"),
        plain("steering.rack", RackTravel, Common, BODY, "SteeringRackRatio"),
        plain("engine.limit", RevLimit, Common, &["ControlUnit"], "RPMLimit"),
        plain("engine.inertia", EngineInertia, Common, &["Drive"], "EngineInertia"),
        plain("gearbox.in", GearboxIn, Common, &["Drive"], "GearBoxInertiaIn"),
        plain("gearbox.out", GearboxOut, Common, &["Drive"], "GearBoxInertiaOut"),
        plain("pad_friction", PadFriction, Common, &["Drive"], "MidBrakeTempCOF_NGP"),
    ];
    for (id, bind, conv, sites) in singles.drain(..) {
        add(id, bind, conv, sites);
    }
    // The fitted wheel's size, per axle: the carcass radius and tread depth whose sum is the tyre's outer
    // radius (derived at import, `derive::fill_parts`), and the tread width, from each wheel's Tyre block
    // in the surface files. The base is tarmac. Each other fit belongs to its surface variant.
    for a in 0..2 {
        let lower = ["front", "rear"][a];
        let sites = |key: &str| -> Vec<Site> {
            (0..2)
                .map(|s| {
                    let k = BLOCK_WHEEL[2 * a + s];
                    site(Surface, &["Wheel", &format!("CAR_WHEEL_{k}"), "Tyre"], key)
                })
                .collect()
        };
        add(format!("tyres.{lower}.carcass_radius"), TyreCarcass(a), Conv::Id, sites("CarcassRadius_NGP"));
        add(format!("tyres.{lower}.tread_depth"), TreadDepth(a), Conv::Id, sites("TreadDepth_NGP"));
        add(format!("tyres.{lower}.tread_width"), TreadWidth(a), Conv::Id, sites("TreadWidth_NGP"));
        add(format!("tyres.{lower}.hub_offset"), HubOffset(a), Conv::Id, sites("HubOffset_NGP"));
        // The tyre's vertical stiffness, N/m (the wheel state's spring NGP's car init takes over the preset's,
        // the retired `rbr_tyre::pack`); no RSF pack states it.
        add(
            format!("tyres.{lower}.vertical_stiffness"),
            TyreVertical(a),
            Conv::Id,
            sites("CarcassStiffnessVertical_NGP"),
        );
    }
    add(
        "steering.lock".into(),
        SteerLock,
        Conv::Turns,
        vec![site(Common, BODY, "MaxSteeringLock"), site(Setup, SETUP_CAR, "MaxSteeringLock")],
    );
    add("engine.idle".into(), IdleRpm, Conv::Id, vec![site(Options, &["EngineOptions"], "IdleRPM_NGP")]);
    add(
        "engine.displacement".into(),
        EngineDisplacement,
        Conv::Quarter,
        vec![site(Common, &["Engine"], "CylinderVolume_NGP")],
    );
    // The brake coefficient is a percent of peak torque in the options (the same key on every surface, or the
    // differing surfaces keep their text); the inlet area and the shift torque cut are the engine group's own.
    add(
        "engine.brake_coefficient".into(),
        BrakeCoefficient,
        Conv::Percent,
        vec![site(Options, &["EngineOptions"], "BrakeCoefficient_NGP")],
    );
    add("engine.inlet_area".into(), InletArea, Conv::Id, vec![site(Common, &["Engine"], "InletPipeArea_NGP")]);
    add("engine.torque_cut".into(), TorqueCut, Conv::Id, vec![site(Common, &["Engine"], "TorqueCut_NGP")]);
    add(
        "efficiency".into(),
        Efficiency,
        Conv::Efficiency,
        vec![site(Options, &["DriveOptions"], "DriveTrainLoss_NGP")],
    );
    for w in 0..4 {
        let (b, k) = (BRAKE_WHEEL[w], BLOCK_WHEEL[w]);
        let drive = ["CAR_ROOT", "Drive"];
        add(
            format!("brake.radius.{b}"),
            BrakeRadius(w),
            Conv::Id,
            vec![
                site(Common, &drive, &format!("BrakeRadiusEff_{b}_NGP")),
                site(Surface, &drive, &format!("BrakeRadiusEff_{b}_NGP")),
            ],
        );
        add(
            format!("brake.piston.{b}"),
            BrakePiston(w),
            Conv::Id,
            vec![
                site(Common, &drive, &format!("BrakePistonArea_{b}_NGP")),
                site(Surface, &drive, &format!("BrakePistonArea_{b}_NGP")),
            ],
        );
        let wheel = ["Wheel", &format!("CAR_WHEEL_{k}")];
        add(format!("corner.mass.{b}"), CornerMass(w), Conv::Recip, vec![site(Surface, &wheel, "InverseMass")]);
        let damper = ["CarSetup", &format!("SpringDamper{k}")];
        for (what, bind, key) in [
            ("spring", Spring(w), "SpringStiffness"),
            ("bump", Bump(w), "DampingBump"),
            ("rebound", Rebound(w), "DampingRebound"),
            ("fast_bump", FastBump(w), "DampingBumpHighSpeed"),
            ("fast_bump_threshold", FastBumpThreshold(w), "BumpHighSpeedBreak"),
            ("helper_rate", HelperRate(w), "HelperSpringStiffness"),
        ] {
            add(format!("corner.{what}.{b}"), bind, Conv::Id, vec![site(Setup, &damper, key)]);
        }
        // The tyre's running pressure, Pa (the setup's own value, as NGP reads it: no gas law).
        add(
            format!("corner.pressure.{b}"),
            TyrePressure(w),
            Conv::Id,
            vec![site(Setup, &["CarSetup", &format!("Tyre{k}")], "Pressure")],
        );
        // The spring's free length, the helper spring's lengths and the bump rubber's terms are claimed in
        // `crate` (their conversion needs the wheel's strut geometry and the setup's own values beside each key).
    }
    for (a, name) in AXLE.iter().enumerate() {
        let lower = name.to_lowercase();
        add(
            format!("brake.pressure.{lower}"),
            BrakePressure(a),
            Conv::Id,
            vec![site(Setup, SETUP_DRIVE, &format!("MaxBrakePressure{name}"))],
        );
        add(
            format!("axle.roll_bar.{lower}"),
            RollBar(a),
            Conv::Id,
            vec![site(Setup, SETUP_CAR, &format!("{name}RollBarStiffness"))],
        );
        // The axle bump-stop stiffness and damping setup values are claimed in `crate` together with the
        // corner rubber's (the effective per-corner figures); the roll bar stays here and the fast rebound
        // stages are claimed in `crate` (the axle value fills both corners).
    }
    for w in 0..4 {
        let (b, k) = (BRAKE_WHEEL[w], BLOCK_WHEEL[w]);
        let wheel = ["Wheel", &format!("CAR_WHEEL_{k}")];
        let options = [format!("WheelOptions{k}")];
        let both = |key: &str| vec![site(Surface, &wheel, key), site(Options, &[options[0].as_str()], key)];
        for (what, bind, conv, key) in [
            ("lower_pivot", LowerPivot(w), Conv::Position, "vecJointMount_VF"),
            ("lower_axis", LowerAxis(w), Conv::Position, "vecJointAxis_VF"),
            ("lower_length", LowerLength(w), Conv::Id, "WishboneLength"),
            ("rack_end", RackEnd(w), Conv::Position, "vecSteeringMount_VF"),
        ] {
            add(format!("susp.{what}.{b}"), bind, conv, both(key));
        }
        add(
            format!("susp.rack_axis.{b}"),
            RackAxis(w),
            Conv::Position,
            vec![site(Surface, &wheel, "vecSteeringAxis_VF")],
        );
        for k_mount in 0..TOP_MOUNTS {
            add(
                format!("susp.top_mount{k_mount}.{b}"),
                TopMount(w, k_mount),
                Conv::Position,
                vec![site(Options, &[options[0].as_str()], &format!("vecTopMount{k_mount:02}"))],
            );
        }
        let setup = ["CarSetup", &format!("Wheel{k}")];
        for (what, bind, key) in [
            ("tie_rod", TieRod(w), "SteeringRodLength"),
            ("top_choice", TopChoice(w), "TopMountSlot"),
            ("platform", Platform(w), "StrutPlatformHeight"),
            ("inclination", Inclination(w), "WheelAxisInclination"),
        ] {
            add(format!("susp.{what}.{b}"), bind, Conv::Id, vec![site(Setup, &setup, key)]);
        }
    }
    for (g, name) in ["Center", "Front", "Rear"].into_iter().enumerate() {
        // The diff's maximum torque and the mapped lock's maps are claimed in `crate` (by kind, layered by surface).
        let vcu = ["CarSetup", "VehicleControlUnit"];
        add(
            format!("diff.lock_power.{g}"),
            LockPower(g),
            Conv::Id,
            vec![site(Setup, &vcu, &format!("{name}DiffThrottle_00"))],
        );
        add(
            format!("diff.lock_coast.{g}"),
            LockCoast(g),
            Conv::Id,
            vec![site(Setup, &vcu, &format!("{name}DiffBrake_00"))],
        );
    }
    // The centre diff opens from this handbrake pull (a setup value, 1 or 0.5 in the installed packs).
    add(
        "diff.handbrake_release".into(),
        CentreHandbrakeRelease,
        Conv::Id,
        vec![site(Setup, &["CarSetup", "VehicleControlUnit"], "CenterDiffHandbrakeRelease")],
    );
    for (id, bind, key) in [
        ("gear.engage", EngageTime, "GearActuatorEngageTime_NGP"),
        ("gear.disengage", DisengageTime, "GearActuatorDisengageTime_NGP"),
        ("gear.latency", ShiftLatency, "ShiftLatency_NGP"),
    ] {
        add(id.into(), bind, Conv::Id, vec![site(Common, &["Drive"], key)]);
    }
    out
}

/// An options key as a range: its stem and which end it is (`SpringStiffnessMin` -> `SpringStiffness`, `min`;
/// `CenterDiffMapLockPctMax_NGP` -> `CenterDiffMapLockPct`, `max`).
pub fn param_split(key: &str) -> Option<(&str, &'static str)> {
    let key = key.strip_suffix("_NGP").unwrap_or(key);
    [("Min", "min"), ("Max", "max"), ("Step", "step")]
        .into_iter()
        .find_map(|(suffix, part)| key.strip_suffix(suffix).filter(|s| !s.is_empty()).map(|s| (s, part)))
}

/// The core field a range adjusts, with the conversion of its numbers: a path in the car, else `ngp:<group>.<stem>`.
/// `kinds` are the diffs' kinds (for a diff torque range: its field is the scale torque of a mapped diff, the
/// preload of any other). The spring-free-length and helper-length ranges stay in NGP's own names: their core
/// fields are strut lengths whose conversion needs the wheel's geometry, which a range value alone does not carry.
pub fn param_field(group: &str, stem: &str, kinds: &[Option<DiffKind>; 3]) -> (String, Conv) {
    let wheel = |prefix: &str| group.strip_prefix(prefix).and_then(|k| BLOCK_WHEEL.iter().position(|b| *b == k));
    let corner = |w: usize| BRAKE_WHEEL[w];
    let field = if let Some(w) = wheel("SpringDamperOptions") {
        match stem {
            "SpringStiffness" => Some(format!("corners.{}.spring_rate", corner(w))),
            "HelperSpringStiffness" => Some(format!("corners.{}.helper_spring_rate", corner(w))),
            "DampBump" => Some(format!("corners.{}.bump_damping", corner(w))),
            "DampRebound" => Some(format!("corners.{}.rebound_damping", corner(w))),
            "DampBumpHiSpeed" => Some(format!("corners.{}.fast_bump_damping", corner(w))),
            "DampSpeedBrake" => Some(format!("corners.{}.fast_bump_threshold", corner(w))),
            _ => None,
        }
    } else if let Some(w) = wheel("TyreOptions") {
        (stem == "Pressure").then(|| format!("corners.{}.tyre_pressure", corner(w)))
    } else if let Some(w) = wheel("WheelOptions") {
        match stem {
            "WheelAxisIncl" => Some(format!("suspension.{}.axle_inclination", corner(w))),
            "PlatformHeight" => Some(format!("suspension.{}.platform_height", corner(w))),
            "SteeringRod" => Some(format!("suspension.{}.tie_rod_length", corner(w))),
            _ => None,
        }
    } else {
        let diff = |d: &str| {
            if d.starts_with("Center") {
                (0, "centre")
            } else if d.starts_with("Front") {
                (1, "front")
            } else {
                (2, "rear")
            }
        };
        match (group, stem) {
            ("CarOptions", "FrontRollBarStiffness") => Some("axles.front.anti_roll_bar".into()),
            ("CarOptions", "RearRollBarStiffness") => Some("axles.rear.anti_roll_bar".into()),
            ("CarOptions", "MaxSteeringLockRange") => Some("steering.steering_wheel_lock_rad".into()),
            ("DriveOptions", "FrontBrakePressure") => Some("brakes.max_pressure.front".into()),
            ("DriveOptions", "RearBrakePressure") => Some("brakes.max_pressure.rear".into()),
            ("DriveOptions", s) if s.ends_with("DiffTorque") => {
                let (g, name) = diff(s);
                let field = if kinds[g] == Some(DiffKind::Mapped) { "scale_torque" } else { "preload_torque" };
                Some(format!("driveline.diffs.{name}.{field}"))
            }
            ("DriveOptions", s) if s.ends_with("DiffMapLockPct") => {
                Some(format!("driveline.diffs.{}.lock_power", diff(s).1))
            }
            _ => None,
        }
    };
    let conv = if stem.ends_with("MapLockPct") {
        Conv::Percent
    } else if group == "CarOptions" && stem == "MaxSteeringLockRange" {
        Conv::Turns
    } else {
        Conv::Id
    };
    (field.unwrap_or_else(|| format!("ngp:{group}.{stem}")), conv)
}
