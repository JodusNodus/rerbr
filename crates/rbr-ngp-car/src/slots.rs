//! The mapping table: each core field, the NGP keys (sites) that carry it, and the conversion between them.
//!
//! NGP frame to the spec's (ISO 8855, x forward, y left, z up): NGP's `x` is to the left, `y` is backwards (the front axle
//! is at negative `y`), `z` up, origin on the ground under the rear axle: `[x, y, z]` -> `[-y, x, z]`.
//!
//! Wheels: the core's `[LF, RF, LR, RR]`; NGP names the rear ones `LR`/`RR` in the brake keys and `LB`/`RB` in the wheel
//! blocks and the setup's.

use rbr_car_spec::car::{Car, Layered};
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
}

impl Conv {
    pub fn forward(self, v: &[f64]) -> Vec<f64> {
        match self {
            Conv::Id => v.to_vec(),
            Conv::Recip => v.iter().map(|x| 1.0 / x).collect(),
            Conv::Inertia => vec![1.0 / v[1], 1.0 / v[0], 1.0 / v[2]],
            Conv::Position => vec![-v[1], v[0], v[2]],
            Conv::Efficiency => vec![1.0 - v[0] / 100.0],
        }
    }

    pub fn inverse(self, v: &[f64]) -> Vec<f64> {
        match self {
            Conv::Id => v.to_vec(),
            Conv::Recip => v.iter().map(|x| 1.0 / x).collect(),
            Conv::Inertia => vec![1.0 / v[1], 1.0 / v[0], 1.0 / v[2]],
            Conv::Position => vec![v[1], -v[0], v[2]],
            Conv::Efficiency => vec![(1.0 - v[0]) * 100.0],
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
    SteerLock,
    RackTravel,
    IdleRpm,
    RevLimit,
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
    RollBar(usize),
    BumpStop(usize),
    FastRebound(usize),
    FastReboundThreshold(usize),
}

/// A core value as a slot holds it: a number, a vector, or one with per-surface overrides.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    N(f64),
    V(Vec<f64>),
    L(Layered),
}

const SPEED_150_KMH: f64 = 150.0 / 3.6;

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
                | RollBar(_)
                | BumpStop(_)
                | FastRebound(_)
                | FastReboundThreshold(_)
        )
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
            SteerLock => car.steering.road_wheel_lock_rad.map(Val::N),
            RackTravel => car.steering.rack_travel_per_turn.map(Val::N),
            IdleRpm => car.engine.idle_rpm.map(Val::N),
            RevLimit => car.engine.rev_limit_rpm.map(Val::N),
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
            RollBar(a) => l(&car.axles[a].anti_roll_bar),
            BumpStop(a) => l(&car.axles[a].bump_stop_rate),
            FastRebound(a) => l(&car.axles[a].fast_rebound_damping),
            FastReboundThreshold(a) => l(&car.axles[a].fast_rebound_threshold),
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
        let force = |car: &mut Car| {
            car.aero
                .downforce
                .get_or_insert(Downforce { reference_speed: SPEED_150_KMH, front: 0.0, rear: 0.0 })
                .clone()
        };
        match self {
            Mass => car.mass = Some(n(&v)),
            Inertia => car.inertia = Some(v3(&v)),
            Cg => car.cg = Some(v3(&v)),
            FrontalArea => car.aero.frontal_area = Some(n(&v)),
            DragCoefficient => car.aero.drag_coefficient = Some(n(&v)),
            DownforceFront => {
                force(car);
                car.aero.downforce.as_mut().unwrap().front = n(&v);
            }
            DownforceRear => {
                force(car);
                car.aero.downforce.as_mut().unwrap().rear = n(&v);
            }
            TyreRadius => car.tyre_radius = Some(n(&v)),
            SteerLock => car.steering.road_wheel_lock_rad = Some(n(&v)),
            RackTravel => car.steering.rack_travel_per_turn = Some(n(&v)),
            IdleRpm => car.engine.idle_rpm = Some(n(&v)),
            RevLimit => car.engine.rev_limit_rpm = Some(n(&v)),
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
            RollBar(a) => car.axles[a].anti_roll_bar = l(v),
            BumpStop(a) => car.axles[a].bump_stop_rate = l(v),
            FastRebound(a) => car.axles[a].fast_rebound_damping = l(v),
            FastReboundThreshold(a) => car.axles[a].fast_rebound_threshold = l(v),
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
const AXLE: [&str; 2] = ["Front", "Rear"];

const BODY: &[&str] = &["CAR_ROOT"];
const SETUP_CAR: &[&str] = &["CarSetup", "Car"];
const SETUP_DRIVE: &[&str] = &["CarSetup", "Drive"];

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
    add(
        "steering.lock".into(),
        SteerLock,
        Conv::Id,
        vec![site(Common, BODY, "MaxSteeringLock"), site(Setup, SETUP_CAR, "MaxSteeringLock")],
    );
    add("engine.idle".into(), IdleRpm, Conv::Id, vec![site(Options, &["EngineOptions"], "IdleRPM_NGP")]);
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
        ] {
            add(format!("corner.{what}.{b}"), bind, Conv::Id, vec![site(Setup, &damper, key)]);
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
    out
}
