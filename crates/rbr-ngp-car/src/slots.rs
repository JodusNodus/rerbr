//! The mapping table: each core field, the NGP keys (sites) that carry it, and the conversion between them.
//!
//! NGP frame to the spec's axes (ISO 8855, x forward, y left, z up): NGP's `x` is to the left, `y` is backwards (the front
//! axle is at negative `y`), `z` up: `[x, y, z]` -> `[-y, x, z]`. The origin stays the pack's (on the rear axle's x and the
//! centre plane, about 0.2 m above the ground at the init pose); `Car::reference` says where the ground is.
//!
//! Wheels: the core's `[LF, RF, LR, RR]`; NGP names the rear ones `LR`/`RR` in the brake keys and `LB`/`RB` in the wheel
//! blocks and the setup's.

use rbr_car_spec::car::{Axis, Car, Curve, Layered};
use rbr_car_spec::parts::SuspensionKind;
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
    /// A quarter of the value (one cylinder's volume of the whole): forward `x4`, back `/4` (exact in binary).
    Quarter,
    /// Steering-wheel turns (centre to full lock, one side) to that angle in radians: `x * 2π`.
    Turns,
}

impl Conv {
    pub fn forward(self, v: &[f64]) -> Vec<f64> {
        match self {
            Conv::Id => v.to_vec(),
            Conv::Recip => v.iter().map(|x| 1.0 / x).collect(),
            Conv::Inertia => vec![1.0 / v[1], 1.0 / v[0], 1.0 / v[2]],
            Conv::Position => vec![-v[1], v[0], v[2]],
            Conv::Efficiency => vec![1.0 - v[0] / 100.0],
            Conv::Percent => vec![v[0] / 100.0],
            Conv::Quarter => vec![v[0] * 4.0],
            Conv::Turns => vec![v[0] * std::f64::consts::TAU],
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
            Conv::Quarter => vec![v[0] / 4.0],
            Conv::Turns => vec![v[0] / std::f64::consts::TAU],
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
    SpringFree(usize),
    HelperMin(usize),
    HelperLen(usize),
    HelperRate(usize),
    BumpPos(usize),
    DroopPos(usize),
    BumpRubberRate(usize),
    BumpRubberDamping(usize),
    RollBar(usize),
    BumpStop(usize),
    BumpStopDamping(usize),
    BumpStopDampingRebound(usize),
    FastRebound(usize),
    FastReboundThreshold(usize),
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
    DiffPreload(usize),
    LockPower(usize),
    LockCoast(usize),
    DiffLockThrottle(usize, usize),
    DiffLockBrake(usize, usize),
    DiffLockSpeedVel(usize, usize),
    DiffLockSpeedFactor(usize, usize),
    EngageTime,
    DisengageTime,
    ShiftLatency,
}

/// A core value as a slot holds it: a number, a vector, or one with per-surface overrides.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    N(f64),
    V(Vec<f64>),
    L(Layered),
}

const SPEED_150_KMH: f64 = 150.0 / 3.6;

fn force(car: &mut Car) -> &mut Downforce {
    car.aero.downforce.get_or_insert(Downforce { reference_speed: SPEED_150_KMH, front: 0.0, rear: 0.0 })
}

impl Bind {
    pub fn layered(self) -> bool {
        use Bind::*;
        matches!(
            self,
            BrakeRadius(_)
                | BrakePiston(_)
                | BrakePressure(_)
                | Spring(_)
                | Bump(_)
                | Rebound(_)
                | FastBump(_)
                | FastBumpThreshold(_)
                | SpringFree(_)
                | HelperMin(_)
                | HelperLen(_)
                | HelperRate(_)
                | BumpPos(_)
                | DroopPos(_)
                | BumpRubberRate(_)
                | BumpRubberDamping(_)
                | BumpStopDamping(_)
                | BumpStopDampingRebound(_)
                | RollBar(_)
                | BumpStop(_)
                | FastRebound(_)
                | FastReboundThreshold(_)
                | TieRod(_)
                | TopChoice(_)
                | Platform(_)
                | Inclination(_)
                | DiffPreload(_)
                | LockPower(_)
                | LockCoast(_)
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
            SpringFree(w) => format!("corners.{}.spring_free_length", wheel(w)),
            HelperMin(w) => format!("corners.{}.helper_spring_min_length", wheel(w)),
            HelperLen(w) => format!("corners.{}.helper_spring_length", wheel(w)),
            HelperRate(w) => format!("corners.{}.helper_spring_rate", wheel(w)),
            BumpPos(w) => format!("corners.{}.bump_stop_pos", wheel(w)),
            DroopPos(w) => format!("corners.{}.droop_stop_pos", wheel(w)),
            BumpRubberRate(w) => format!("corners.{}.bump_stop_rate", wheel(w)),
            BumpRubberDamping(w) => format!("corners.{}.bump_stop_damping", wheel(w)),
            RollBar(a) => format!("axles.{}.anti_roll_bar", axle(a)),
            BumpStop(a) => format!("axles.{}.bump_stop_rate", axle(a)),
            BumpStopDamping(a) => format!("axles.{}.bump_stop_damping", axle(a)),
            BumpStopDampingRebound(a) => format!("axles.{}.bump_stop_damping_rebound", axle(a)),
            FastRebound(a) => format!("axles.{}.fast_rebound_damping", axle(a)),
            FastReboundThreshold(a) => format!("axles.{}.fast_rebound_threshold", axle(a)),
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
            DiffPreload(g) => format!("driveline.diffs.{}.preload_torque", diff(g)),
            LockPower(g) => format!("driveline.diffs.{}.lock_power", diff(g)),
            LockCoast(g) => format!("driveline.diffs.{}.lock_coast", diff(g)),
            DiffLockThrottle(g, k) => format!("driveline.diffs.{}.lock_throttle[{k}]", diff(g)),
            DiffLockBrake(g, k) => format!("driveline.diffs.{}.lock_brake[{k}]", diff(g)),
            DiffLockSpeedVel(g, k) => format!("driveline.diffs.{}.lock_speed[{k}].speed", diff(g)),
            DiffLockSpeedFactor(g, k) => format!("driveline.diffs.{}.lock_speed[{k}].lock", diff(g)),
            EngageTime => "driveline.gear_engage_time".into(),
            DisengageTime => "driveline.gear_disengage_time".into(),
            ShiftLatency => "driveline.shift_latency".into(),
        }
    }

    pub fn get(self, car: &Car) -> Option<Val> {
        use Bind::*;
        let l = |x: &Layered| (!x.is_empty()).then(|| Val::L(x.clone()));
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
            BrakeRadius(w) => l(&car.brakes.wheels[w].effective_radius),
            BrakePiston(w) => l(&car.brakes.wheels[w].piston_area),
            BrakePressure(a) => l(&car.brakes.max_pressure[a]),
            CornerMass(w) => car.corners[w].unsprung_mass.map(Val::N),
            Spring(w) => l(&car.corners[w].spring_rate),
            Bump(w) => l(&car.corners[w].bump_damping),
            Rebound(w) => l(&car.corners[w].rebound_damping),
            FastBump(w) => l(&car.corners[w].fast_bump_damping),
            FastBumpThreshold(w) => l(&car.corners[w].fast_bump_threshold),
            SpringFree(w) => l(&car.corners[w].spring_free_length),
            HelperMin(w) => l(&car.corners[w].helper_spring_min_length),
            HelperLen(w) => l(&car.corners[w].helper_spring_length),
            HelperRate(w) => l(&car.corners[w].helper_spring_rate),
            BumpPos(w) => l(&car.corners[w].bump_stop_pos),
            DroopPos(w) => l(&car.corners[w].droop_stop_pos),
            BumpRubberRate(w) => l(&car.corners[w].bump_stop_rate),
            BumpRubberDamping(w) => l(&car.corners[w].bump_stop_damping),
            RollBar(a) => l(&car.axles[a].anti_roll_bar),
            BumpStop(a) => l(&car.axles[a].bump_stop_rate),
            BumpStopDamping(a) => l(&car.axles[a].bump_stop_damping),
            BumpStopDampingRebound(a) => l(&car.axles[a].bump_stop_damping_rebound),
            FastRebound(a) => l(&car.axles[a].fast_rebound_damping),
            FastReboundThreshold(a) => l(&car.axles[a].fast_rebound_threshold),
            LowerPivot(w) => car.suspension[w].lower_arm_pivot.map(|v| Val::V(v.to_vec())),
            LowerAxis(w) => car.suspension[w].lower_arm_axis.map(|v| Val::V(v.to_vec())),
            LowerLength(w) => car.suspension[w].lower_arm_length.map(Val::N),
            RackEnd(w) => car.suspension[w].rack_end.map(|v| Val::V(v.to_vec())),
            RackAxis(w) => car.suspension[w].rack_axis.map(|v| Val::V(v.to_vec())),
            TieRod(w) => l(&car.suspension[w].tie_rod_length),
            TopMount(w, k) => car.suspension[w].top_mounts.get(k).map(|v| Val::V(v.to_vec())),
            TopChoice(w) => l(&car.suspension[w].top_mount_choice),
            Platform(w) => l(&car.suspension[w].platform_height),
            Inclination(w) => l(&car.suspension[w].axle_inclination),
            DiffPreload(g) => l(&car.driveline.diffs.get(g).preload_torque),
            LockPower(g) => l(&car.driveline.diffs.get(g).lock_power),
            LockCoast(g) => l(&car.driveline.diffs.get(g).lock_coast),
            DiffLockThrottle(g, k) => {
                car.driveline.diffs.get(g).lock_throttle.as_ref().and_then(|c| c.points.get(k)).map(|p| Val::N(p[1]))
            }
            DiffLockBrake(g, k) => {
                car.driveline.diffs.get(g).lock_brake.as_ref().and_then(|c| c.points.get(k)).map(|p| Val::N(p[1]))
            }
            DiffLockSpeedVel(g, k) => {
                car.driveline.diffs.get(g).lock_speed.as_ref().and_then(|c| c.points.get(k)).map(|p| Val::N(p[0]))
            }
            DiffLockSpeedFactor(g, k) => {
                car.driveline.diffs.get(g).lock_speed.as_ref().and_then(|c| c.points.get(k)).map(|p| Val::N(p[1]))
            }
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
        let l = |v: Val| match v {
            Val::L(l) => l,
            _ => unreachable!("a layered slot"),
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
            BrakeRadius(w) => car.brakes.wheels[w].effective_radius = l(v),
            BrakePiston(w) => car.brakes.wheels[w].piston_area = l(v),
            BrakePressure(a) => car.brakes.max_pressure[a] = l(v),
            CornerMass(w) => car.corners[w].unsprung_mass = Some(n(&v)),
            Spring(w) => car.corners[w].spring_rate = l(v),
            Bump(w) => car.corners[w].bump_damping = l(v),
            Rebound(w) => car.corners[w].rebound_damping = l(v),
            FastBump(w) => car.corners[w].fast_bump_damping = l(v),
            FastBumpThreshold(w) => car.corners[w].fast_bump_threshold = l(v),
            SpringFree(w) => car.corners[w].spring_free_length = l(v),
            HelperMin(w) => car.corners[w].helper_spring_min_length = l(v),
            HelperLen(w) => car.corners[w].helper_spring_length = l(v),
            HelperRate(w) => car.corners[w].helper_spring_rate = l(v),
            BumpPos(w) => car.corners[w].bump_stop_pos = l(v),
            DroopPos(w) => car.corners[w].droop_stop_pos = l(v),
            BumpRubberRate(w) => car.corners[w].bump_stop_rate = l(v),
            BumpRubberDamping(w) => car.corners[w].bump_stop_damping = l(v),
            RollBar(a) => car.axles[a].anti_roll_bar = l(v),
            BumpStop(a) => car.axles[a].bump_stop_rate = l(v),
            BumpStopDamping(a) => car.axles[a].bump_stop_damping = l(v),
            BumpStopDampingRebound(a) => car.axles[a].bump_stop_damping_rebound = l(v),
            FastRebound(a) => car.axles[a].fast_rebound_damping = l(v),
            FastReboundThreshold(a) => car.axles[a].fast_rebound_threshold = l(v),
            LowerPivot(w) => {
                car.suspension[w].kind = Some(SuspensionKind::Strut);
                car.suspension[w].lower_arm_pivot = Some(v3(&v));
            }
            LowerAxis(w) => car.suspension[w].lower_arm_axis = Some(v3(&v)),
            LowerLength(w) => car.suspension[w].lower_arm_length = Some(n(&v)),
            RackEnd(w) => car.suspension[w].rack_end = Some(v3(&v)),
            RackAxis(w) => car.suspension[w].rack_axis = Some(v3(&v)),
            TieRod(w) => car.suspension[w].tie_rod_length = l(v),
            TopMount(w, k) => {
                let mounts = &mut car.suspension[w].top_mounts;
                debug_assert_eq!(mounts.len(), k, "top mounts are claimed in order");
                mounts.push(v3(&v));
            }
            TopChoice(w) => car.suspension[w].top_mount_choice = l(v),
            Platform(w) => car.suspension[w].platform_height = l(v),
            Inclination(w) => car.suspension[w].axle_inclination = l(v),
            DiffPreload(g) => car.driveline.diffs.get_mut(g).preload_torque = l(v),
            LockPower(g) => {
                let d = car.driveline.diffs.get_mut(g);
                d.lock_power = l(v);
                // Knot 0 of the mapped lock's throttle map is this same key (see the map slots).
                if let Some(y) = d.lock_power.on("tarmac") {
                    lock_knot(&mut d.lock_throttle, LockMap::Throttle, 0)[1] = y;
                }
            }
            LockCoast(g) => {
                let d = car.driveline.diffs.get_mut(g);
                d.lock_coast = l(v);
                if let Some(y) = d.lock_coast.on("tarmac") {
                    lock_knot(&mut d.lock_brake, LockMap::Brake, 0)[1] = y;
                }
            }
            DiffLockThrottle(g, k) => {
                lock_knot(&mut car.driveline.diffs.get_mut(g).lock_throttle, LockMap::Throttle, k)[1] = n(&v)
            }
            DiffLockBrake(g, k) => {
                lock_knot(&mut car.driveline.diffs.get_mut(g).lock_brake, LockMap::Brake, k)[1] = n(&v)
            }
            DiffLockSpeedVel(g, k) => {
                lock_knot(&mut car.driveline.diffs.get_mut(g).lock_speed, LockMap::Speed, k)[0] = n(&v)
            }
            DiffLockSpeedFactor(g, k) => {
                lock_knot(&mut car.driveline.diffs.get_mut(g).lock_speed, LockMap::Speed, k)[1] = n(&v)
            }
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

/// A mapped diff's lock maps: the pedal maps are 11 knots evenly over 0..1, the speed map's knots are
/// at its velocity keys.
#[derive(Clone, Copy)]
enum LockMap {
    Throttle,
    Brake,
    Speed,
}

/// Knot `k` of a lock map, the curve made (with its axes) and padded up to it as needed, whatever order
/// the keys arrive in.
fn lock_knot(curve: &mut Option<Curve>, map: LockMap, k: usize) -> &mut [f64; 2] {
    let (input, unit) = match map {
        LockMap::Throttle => ("throttle pedal", "dimensionless"),
        LockMap::Brake => ("brake pedal", "dimensionless"),
        LockMap::Speed => ("forward speed", "m/s"),
    };
    let c = curve.get_or_insert_with(|| Curve {
        x: Axis::new(input, unit),
        y: Axis::new("lock", "dimensionless"),
        points: Vec::new(),
    });
    while c.points.len() <= k {
        let i = c.points.len();
        c.points.push([if matches!(map, LockMap::Speed) { 0.0 } else { i as f64 / 10.0 }, 0.0]);
    }
    &mut c.points[k]
}

/// Every slot except the torque curve (`crate::torque`).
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
        plain("drag_coefficient", DragCoefficient, Common, BODY, "DragCoefficient"),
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
    // in the surface files. Claimed at the tarmac values (these binds are not layered): a surface whose
    // wheel block differs keeps its text in the namespace, so the round trip stays lossless.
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
            ("spring_length", SpringFree(w), "SpringLength"),
            ("helper_min", HelperMin(w), "HelperSpringMinLength"),
            ("helper_length", HelperLen(w), "HelperSpringLength"),
            ("helper_rate", HelperRate(w), "HelperSpringStiffness"),
        ] {
            add(format!("corner.{what}.{b}"), bind, Conv::Id, vec![site(Setup, &damper, key)]);
        }
        // The strut definition's own group in the surface file: where the stops engage and the bump
        // rubber's rate and damping (the options files' repeated wheel keys are not this definition).
        let rubber = [format!("CAR_WHEEL_{k}"), "SpringDamper".to_owned()];
        for (what, bind, key) in [
            ("bump_pos", BumpPos(w), "InnerBumpRubberPos"),
            ("droop_pos", DroopPos(w), "OuterBumpRubberPos"),
            ("bump_rubber_rate", BumpRubberRate(w), "BumpRubberStiffness"),
            ("bump_rubber_damping", BumpRubberDamping(w), "DampingBumpRubber"),
        ] {
            add(
                format!("corner.{what}.{b}"),
                bind,
                Conv::Id,
                vec![site(Surface, &[rubber[0].as_str(), rubber[1].as_str()], key)],
            );
        }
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
        add(
            format!("axle.bump_stop.{lower}"),
            BumpStop(a),
            Conv::Id,
            vec![site(Setup, SETUP_DRIVE, &format!("BumpStopStiffness{name}_NGP"))],
        );
        add(
            format!("axle.bump_stop_damping.{lower}"),
            BumpStopDamping(a),
            Conv::Id,
            vec![site(Setup, SETUP_DRIVE, &format!("BumpStopDampingBump{name}_NGP"))],
        );
        add(
            format!("axle.bump_stop_damping_rebound.{lower}"),
            BumpStopDampingRebound(a),
            Conv::Id,
            vec![site(Setup, SETUP_DRIVE, &format!("BumpStopDampingRebound{name}_NGP"))],
        );
        add(
            format!("axle.fast_rebound.{lower}"),
            FastRebound(a),
            Conv::Id,
            vec![site(Setup, SETUP_DRIVE, &format!("HighSpeedDampingRebound{name}_NGP"))],
        );
        add(
            format!("axle.fast_rebound_threshold.{lower}"),
            FastReboundThreshold(a),
            Conv::Id,
            vec![site(Setup, SETUP_DRIVE, &format!("HighSpeedBreakRebound{name}_NGP"))],
        );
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
        add(
            format!("diff.preload.{g}"),
            DiffPreload(g),
            Conv::Id,
            vec![site(Setup, SETUP_DRIVE, &format!("{name}DiffMaxTorque"))],
        );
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
        // The mapped diffs' maps: 11 knots each (the control unit interpolates the pedal maps evenly over
        // 0..1 and the speed map over its velocity keys). Claimed at the tarmac setup's values alone (the
        // binds are not layered): a surface whose knot differs keeps its text in the namespace. Knot 0 of
        // each pedal map is the lock_power/lock_coast slot above (the same key), so it seeds the curve
        // there and is not claimed twice.
        for k in 1..11usize {
            add(
                format!("diff.lock_throttle.{g}.{k:02}"),
                DiffLockThrottle(g, k),
                Conv::Id,
                vec![site(Setup, &vcu, &format!("{name}DiffThrottle_{k:02}"))],
            );
            add(
                format!("diff.lock_brake.{g}.{k:02}"),
                DiffLockBrake(g, k),
                Conv::Id,
                vec![site(Setup, &vcu, &format!("{name}DiffBrake_{k:02}"))],
            );
        }
        for k in 0..11usize {
            add(
                format!("diff.lock_speed_vel.{g}.{k:02}"),
                DiffLockSpeedVel(g, k),
                Conv::Id,
                vec![site(Setup, &vcu, &format!("{name}SpeedMapVelocity_{k:02}"))],
            );
            add(
                format!("diff.lock_speed_factor.{g}.{k:02}"),
                DiffLockSpeedFactor(g, k),
                Conv::Id,
                vec![site(Setup, &vcu, &format!("{name}SpeedMapFactor_{k:02}"))],
            );
        }
    }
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
pub fn param_field(group: &str, stem: &str) -> (String, Conv) {
    let wheel = |prefix: &str| group.strip_prefix(prefix).and_then(|k| BLOCK_WHEEL.iter().position(|b| *b == k));
    let corner = |w: usize| BRAKE_WHEEL[w];
    let field = if let Some(w) = wheel("SpringDamperOptions") {
        match stem {
            "SpringStiffness" => Some(format!("corners.{}.spring_rate", corner(w))),
            "SpringLength" => Some(format!("corners.{}.spring_free_length", corner(w))),
            "HelperSpringLength" => Some(format!("corners.{}.helper_spring_length", corner(w))),
            "HelperSpringStiffness" => Some(format!("corners.{}.helper_spring_rate", corner(w))),
            "DampBump" => Some(format!("corners.{}.bump_damping", corner(w))),
            "DampRebound" => Some(format!("corners.{}.rebound_damping", corner(w))),
            "DampBumpHiSpeed" => Some(format!("corners.{}.fast_bump_damping", corner(w))),
            "DampSpeedBrake" => Some(format!("corners.{}.fast_bump_threshold", corner(w))),
            _ => None,
        }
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
                "centre"
            } else if d.starts_with("Front") {
                "front"
            } else {
                "rear"
            }
        };
        match (group, stem) {
            ("CarOptions", "FrontRollBarStiffness") => Some("axles.front.anti_roll_bar".into()),
            ("CarOptions", "RearRollBarStiffness") => Some("axles.rear.anti_roll_bar".into()),
            ("CarOptions", "MaxSteeringLockRange") => Some("steering.steering_wheel_lock_rad".into()),
            ("DriveOptions", "FrontBrakePressure") => Some("brakes.max_pressure.front".into()),
            ("DriveOptions", "RearBrakePressure") => Some("brakes.max_pressure.rear".into()),
            ("DriveOptions", s) if s.ends_with("DiffTorque") => {
                Some(format!("driveline.diffs.{}.preload_torque", diff(s)))
            }
            ("DriveOptions", s) if s.ends_with("DiffMapLockPct") => {
                Some(format!("driveline.diffs.{}.lock_power", diff(s)))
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
