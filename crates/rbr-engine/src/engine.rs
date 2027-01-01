//! The mean-value engine: its derived constants ([`Spec`]), its state and one step.
//!
//! The air path is Hendricks and Sorenson's and Eriksson and Nielsen's, as in `andersson-2017`. "EPA's maps" here and in
//! the other modules are the engine test data packages on the EPA's benchmarking page (`epa-ford-2016` is its Ford): 2013
//! Chevrolet 2.5, 2013 Ford 1.6 EcoBoost, 2015 Ford 2.7 EcoBoost, 2016 Honda 1.5 L15B7, 2014 Mazda 2.0, 2018 Mazda 2.5,
//! 2016 Mazda 2.5 turbo, 2018 Toyota 2.5 A25A-FKS. Warm road engines at fixed speeds, with the fuel, the exhaust gas
//! recirculation and the cams of road engines. Guzzella & Onder is their Introduction to Modeling and Control of
//! Internal Combustion Engine Systems, 2nd ed., Springer 2010; Heywood his Internal Combustion Engine Fundamentals,
//! McGraw-Hill 1988.

use crate::class::{Actuation, Class, Idle, Intake};
use crate::curve::Curve;
use crate::ecu::{self, AntiLag, Events, LaunchControl};
use crate::friction::{self, Geometry};
use crate::gas::{self, AFR, LAMBDA, LHV, P_REF, R, T_REF};
use crate::runner;
use crate::turbo;
use libm::{exp, log, pow, sqrt};
use std::f64::consts::PI;

/// rpm per rad/s, by definition.
pub const RPM: f64 = 30.0 / PI;
/// One throttle's discharge coefficient, one number for every opening (inferred: a flow-benched 60 mm throttle runs
/// 0.70 near closed, 0.78 at 30° and about 1.0 open, US 6591667).
const C_D_SINGLE: f64 = 0.80;
/// The discharge coefficient of a throttle per cylinder, one number for every opening (guess: a single 60 mm road
/// throttle runs 0.70 near closed, 0.87 at 50° and about 1.0 open on the flow bench, US 6591667).
const C_D_PER_CYLINDER: f64 = 0.85;
/// The volume between one throttle and the valves over the displacement, without a turbo: a guess for any one engine, near
/// the two best known. A GT86's logged pressure follows its throttle best at 1.6 to 2.8 and misses under 1.3
/// (`libxrk-toyota-86-fuji-2025`, 20 Hz); a 2.8 V6 has 2.1 (Guzzella & Onder). Our cars' inlets, by photo I of their
/// homologation forms, scaled on the spacing of the cylinders and their depth guessed: about 2.0 on the Golf (A-5295), 1.5
/// on the Volvo (A-5115) and 1.6 behind the Lancia 037's slide (B-210), whose blower stands before it. The least we know is
/// 0.5, a 1.275 l engine's 615 cm³ (Hendricks et al., SAE 960037, read in an excerpt only).
const V_IM_SINGLE: f64 = 2.0;
/// A turbo engine's volumes over the displacement (guesses): behind the throttle, where 4G63 race plenums have 2.3 to 2.5,
/// and the boost pipe's before it, where Rally2 allows 20 L, 12.5 times its 1.6 (FIA 261).
const V_IM_TURBO: f64 = 1.0;
pub const V_BOOST: f64 = 2.0;
/// A turbo's volumetric efficiency on the manifold's density over rpm. EPA's road engines at full load give 0.80 to 0.85
/// at 1500, 0.87 to 0.93 at 2500, 0.95 to 1.04 at 4000 and 0.97 to 1.06 at 6000; a rally cam's low speeds may fill less
/// (a guess), and past 6000 the fall is a guess.
const ETA_V_TURBO: [(f64, f64); 6] =
    [(1000.0, 0.82), (1500.0, 0.85), (2500.0, 0.92), (4000.0, 1.0), (6000.0, 1.02), (8000.0, 0.95)];
/// NA exhaust back pressure p_a + 0.15 bar·(W/W_rated)² (guess, between an open pipe and a road system: a 1.6 turbo's
/// catalyst and silencer hold back 0.26 bar at 80 kW, `epa-ford-2016`).
const NA_BACK_PRESSURE: f64 = 0.15e5;
/// The residual gas's ratio of specific heats in the ideal-cycle η_v (guess: burned gas, not air's 1.4; with 1.3 the
/// same factor comes within 0.02 of GM's own filling tables from 20 to 70 kPa, `ecu-lab-pr138`).
const GAMMA_RESIDUAL: f64 = 1.3;
/// Below this speed (rad/s) friction and pumping fade to 0 with the speed's sign (inferred: no stiction).
const FRICTION_FADE: f64 = 5.0;

/// The engine's constants, derived from the car's params by the calibration.
#[derive(Clone, Debug)]
pub struct Spec {
    pub class: Class,
    pub cable_throttle: Option<gas::CableThrottle>,
    /// With a throttle per cylinder, the share of its opening its runner is worth ([`runner::shares`]).
    pub runner: Option<Curve>,
    pub geometry: Geometry,
    pub turbo: Option<turbo::Spec>,
    /// RPMLimit and IdleRPM, rpm.
    pub rpm_limit: f64,
    pub rpm_idle: f64,
    pub torque_cut: f64,
    /// C_D·A of the throttle(s) fully open, m², and the manifold's volume, m³.
    pub cda: f64,
    pub v_im: f64,
    /// η_v over rpm.
    pub eta_v: Curve,
    /// Throttle-closed areas as fractions of the full throttle: the leak, the idle air's feed-forward and ceiling.
    pub leak: f64,
    pub idle_air: f64,
    /// The control unit's overrun air while the overrun cut runs (0 without a control unit's idle).
    pub overrun_air: f64,
    pub idle_air_max: f64,
    /// The idle loops' gains: air (fraction per unit of relative speed error, and per second), spark (degrees).
    pub idle_kp: f64,
    pub idle_ki: f64,
    pub spark_kp: f64,
    /// The friction scale s_f at RPMLimit (see [`Self::friction`]).
    pub friction_scale: f64,
    /// K(n) over rpm, J per kg of air.
    pub k: Curve,
    /// The air flow at rated power, kg/s (NA back pressure).
    pub w_rated: f64,
}

impl Spec {
    /// The turbo and control unit needed for anti-lag and launch control.
    pub(crate) fn has_anti_lag(&self) -> bool {
        self.turbo.is_some() && self.class.anti_lag
    }

    /// The car's geometry and air path before calibration.
    pub fn new(class: Class, turbo: bool, v_d: f64, inlet_area: f64, rpm_limit: f64, rpm_idle: f64) -> Self {
        let geometry = Geometry::new(v_d, class.cylinders, class.compression);
        let (c_d, r_v) = match class.intake {
            Intake::PerCylinder => (C_D_PER_CYLINDER, runner::VOLUME),
            Intake::Single => (C_D_SINGLE, if turbo { V_IM_TURBO } else { V_IM_SINGLE }),
        };
        Self {
            class,
            cable_throttle: None,
            runner: (class.intake == Intake::PerCylinder).then(|| runner::shares(geometry.r_c)),
            geometry,
            turbo: None,
            rpm_limit,
            rpm_idle,
            torque_cut: 1.0,
            cda: c_d * inlet_area,
            v_im: r_v * v_d,
            eta_v: Curve(if turbo { ETA_V_TURBO.to_vec() } else { vec![(0.0, 1.0)] }),
            leak: 0.0,
            idle_air: 0.0,
            overrun_air: 0.0,
            idle_air_max: gas::plate_area(ecu::IDLE_AIR_MAX_LIFT),
            idle_kp: 0.0,
            idle_ki: 0.0,
            spark_kp: 0.0,
            friction_scale: 1.0,
            k: Curve::default(),
            w_rated: 1.0,
        }
    }

    /// C_D·A of the throttles open by `share` of their area at `rpm` and temperature `t`, as a steady flow.
    fn throttle(&self, share: f64, rpm: f64, t: f64) -> f64 {
        let cda = self.cda * share;
        let Some(runner) = &self.runner else { return cda };
        let swept = self.volumetric_efficiency(rpm, t) * self.geometry.v_d * rpm / 120.0;
        cda * runner.at(log(cda * sqrt(R * t) / swept))
    }

    /// Colder air warms more on the way into the cylinders, so at fixed pressures the charge goes with 1/√T: a Plymouth
    /// six and a Ford V8 (C. F. Taylor, The Internal-Combustion Engine in Theory and Practice, vol. 1, fig. 6-19) and
    /// over 1600 tests of aviation engines (NACA Report 190). The brake power correction of directive 80/1269/EEC, §6.4,
    /// asks for 3.09 % from 30 to 15 °C; `model.rs` holds ours to it. It covers 288 to 308 K at full pedal: outside that
    /// and at part pedal this is an estimate, and so it is for an engine whose curve has a blower in it (the Lancia 037's).
    /// The turbo's charge goes through the compressor and the intercooler, outside those tests.
    fn volumetric_efficiency(&self, rpm: f64, t: f64) -> f64 {
        let reference = self.eta_v.at(rpm);
        // Calibration uses f64 and the live air comes in as f32. Keep reference air identical in both.
        if self.turbo.is_some() || t as f32 == T_REF as f32 {
            reference
        } else {
            reference * sqrt(t / T_REF)
        }
    }

    /// The cylinders' air flow at manifold pressure `p` and exhaust pressure `p_em` (Pa), `rpm` and charge
    /// temperature `t`, kg/s.
    pub fn cylinder_flow(&self, p: f64, p_em: f64, rpm: f64, t: f64) -> f64 {
        self.charge(p, p_em, rpm, t) * rpm.max(0.0) / 120.0
    }

    /// The air trapped per cycle (all cylinders), kg.
    pub fn charge(&self, p: f64, p_em: f64, rpm: f64, t: f64) -> f64 {
        self.volumetric_efficiency(rpm, t)
            * residual(self.geometry.r_c, p_em.max(0.0) / p.max(1.0))
            * p
            * self.geometry.v_d
            / (R * t)
    }

    /// Friction, N·m (positive, against rotation), at `rpm`, viscosity scale `phi`, intake over ambient `p_ratio`:
    /// Sandoval's FMEP scaled by 1 + (s_f − 1)·(n/n_lim)², so s_f at the limit and Sandoval's own at low speed, where
    /// it meets road engines' fuel-cut braking (EPA; the share over Sandoval growing with n² is inferred).
    pub fn friction(&self, rpm: f64, phi: f64, p_ratio: f64) -> f64 {
        let x = rpm / self.rpm_limit;
        let scale = 1.0 + (self.friction_scale - 1.0) * x * x;
        scale * self.geometry.per_pa() * self.geometry.fmep(rpm, phi, p_ratio)
    }
}

/// The residual gas's share of η_v at compression ratio `r_c` and exhaust over intake pressure `ratio`, the ideal cycle's
/// (r_c − ratio^(1/γ))/(r_c − 1) (Heywood; the pressure factor of arXiv 2012.02859's η_v): exhaust left in the cylinder
/// at a low manifold pressure displaces fresh charge. 1 at equal pressures, at least 0.
pub(crate) fn residual(r_c: f64, ratio: f64) -> f64 {
    ((r_c - pow(ratio, 1.0 / GAMMA_RESIDUAL)) / (r_c - 1.0)).max(0.0)
}

/// One step's inputs, sanitised, in f64.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub dt: f64,
    pub omega: f64,
    pub pedal: f64,
    pub shift_cut: bool,
    pub damage: f64,
    pub p_a: f64,
    pub t_a: f64,
    pub friction: f64,
    pub stalled: bool,
    pub t_oil: f64,
    /// The wheels' rim speeds (|ωR|), m/s, and the car's speed along its forward direction, m/s; the start mode's
    /// signals.
    pub wheels: [f64; 4],
    pub body: f64,
    /// The rev limiter acts (off only for the calibration's engine, whose table runs to the limit).
    pub limiter: bool,
}

impl Step {
    /// A fixed-speed step at the reference air and oil, for the calibration and the tests.
    pub fn at(omega: f64, pedal: f64, dt: f64) -> Self {
        Self {
            dt,
            omega,
            pedal,
            shift_cut: false,
            damage: 1.0,
            p_a: P_REF,
            t_a: T_REF,
            friction: 0.0,
            stalled: false,
            // A fixed-speed run holds its speed with the wheels turning and the body moving, so no start mode.
            wheels: [100.0; 4],
            body: 100.0,
            limiter: true,
            t_oil: friction::T_OIL_REF,
        }
    }

    /// The interface's inputs made safe: no NaN, infinity or negative step reaches the state.
    pub fn from_inputs(i: &crate::Inputs) -> Self {
        let finite = |v: f32, default: f64| if v.is_finite() { f64::from(v) } else { default };
        let dt = finite(i.dt, 0.0);
        Self {
            dt: if dt > 0.0 { dt.min(0.05) } else { 0.0 },
            omega: finite(i.speed, 0.0).clamp(-4000.0, 4000.0),
            pedal: finite(i.throttle, 0.0).clamp(0.0, 1.0),
            shift_cut: i.shift_cut,
            damage: finite(i.damage, 1.0).clamp(0.0, 1.0),
            p_a: if i.pressure > 0.0 { finite(i.pressure, P_REF).clamp(3e4, 1.2e5) } else { P_REF },
            t_a: finite(i.temperature, T_REF).clamp(200.0, 350.0),
            friction: finite(i.friction, 0.0).clamp(-1e4, 1e4),
            stalled: i.stalled,
            t_oil: f64::from(i.engine_temperature),
            wheels: i.wheels.map(|w| finite(w, 0.0).clamp(-1000.0, 1000.0)),
            body: finite(i.body_speed, 0.0).clamp(-1000.0, 1000.0),
            limiter: true,
        }
    }
}

/// The engine's state between steps.
#[derive(Clone, Copy, Debug)]
pub struct State {
    /// Manifold and boost pipe pressure, Pa; the charge's temperature, K.
    pub p_im: f64,
    pub p_boost: f64,
    pub t_im: f64,
    /// The throttle plate's lift.
    pub plate: f64,
    /// The idle air loop's integral, the overrun air's share above the idle feed-forward (decaying once the overrun
    /// cut ends), the overrun cut and the firing events.
    pub idle_i: f64,
    pub overrun: f64,
    pub dfco: bool,
    pub events: Events,
    pub anti_lag: AntiLag,
    pub launch: LaunchControl,
    /// Turbo: shaft speed (rad/s), wastegate opening and its integral, exhaust temperature (K) and pressure (Pa),
    /// the compressor's last flow (kg/s).
    pub omega_t: f64,
    pub wastegate: f64,
    pub wastegate_i: f64,
    pub t_em: f64,
    pub p_em: f64,
    pub w_c: f64,
}

impl State {
    /// At rest in the reference air.
    pub fn new() -> Self {
        Self {
            p_im: P_REF,
            p_boost: P_REF,
            t_im: T_REF,
            plate: 0.0,
            idle_i: 0.0,
            overrun: 0.0,
            dfco: false,
            events: Events::new(),
            anti_lag: AntiLag::default(),
            launch: LaunchControl::default(),
            omega_t: 0.0,
            wastegate: 0.0,
            wastegate_i: 0.0,
            t_em: 673.15,
            p_em: P_REF,
            w_c: 0.0,
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

/// What a step gives.
#[derive(Clone, Copy, Debug, Default)]
pub struct Out {
    /// Net crank torque and its parts, N·m.
    pub torque: f64,
    pub indicated: f64,
    pub friction: f64,
    pub pumping: f64,
    /// The share of firing events cut, the spark retard (°) and whether anti-lag runs.
    pub cut: f64,
    pub retard: f64,
    pub anti_lag: bool,
    /// The blow-off valve's opening at the step's end, 0..=1 (0 without a turbo), and the air's pressure, Pa.
    pub blow_off: f64,
    pub p_a: f64,
    /// The cylinders' air flow, kg/s, and the charge per cycle, kg.
    pub w_cyl: f64,
    pub charge: f64,
    /// The fuel flow, kg/s (0 under a cut).
    pub w_fuel: f64,
    /// The ECU's idle and overrun air, a share of the full throttle's area.
    pub idle_air: f64,
}

/// One implicit Euler step of dp/dt = f(p): the root of p' = p + h·f(p') between p and p + h·f(p) (stable and
/// monotone for any h when f falls with p, as every flow balance here does).
fn implicit(p: f64, h: f64, f: impl Fn(f64) -> f64) -> f64 {
    // The bracket's first endpoint already has a flow. For the pipe that includes a whole manifold solve.
    let first = h * f(p);
    let explicit = p + first;
    if (explicit - p).abs() < 1e-6 {
        return explicit.max(100.0);
    }
    let residual = |q| if q == p { -first } else { q - p - h * f(q) };
    let x = crate::solve::root(p, explicit.max(100.0), residual, 1e-4, 1e-6 * p.abs());
    x.max(100.0)
}

/// One step of the engine at `x`: the state after it and its torque.
pub fn step(spec: &Spec, s: &mut State, x: &Step) -> Out {
    let dt = x.dt;
    // Turned backwards the engine never fires: it pumps and rubs as a stalled one turned forwards at that speed, against
    // the motion (`fade`), and its exhaust, which draws air in, turns no turbine.
    let backwards = x.omega < 0.0;
    let rpm = x.omega.abs() * RPM;
    let stalled = x.stalled || backwards;
    let pedal = x.pedal;
    let ecu_idle = spec.class.idle == Idle::Ecu;

    // Control unit: anti-lag, overrun cut, idle, spark, cuts.
    let als = if spec.has_anti_lag() {
        s.anti_lag.step(pedal, rpm, spec.rpm_limit, dt)
    } else {
        ecu::AntiLagControl::default()
    };
    let anti_lag = als.air > 0.0;
    let start = s.launch.step(pedal, x.wheels, x.body, dt);
    // The limiter's cap: the start speed in start mode, the rev limit otherwise.
    let cap = if start { ecu::START_RPM * spec.rpm_limit } else { spec.rpm_limit };
    if !ecu_idle || pedal >= ecu::PEDAL_CLOSED || rpm < spec.rpm_idle + ecu::DFCO_OFF {
        s.dfco = false;
    } else if rpm > spec.rpm_idle + ecu::DFCO_ON {
        s.dfco = true;
    }
    let dfco = s.dfco && !anti_lag;
    let error = (spec.rpm_idle - rpm) / spec.rpm_idle;
    // The overrun air at this speed (it holds OVERRUN_P·p_a): it holds the manifold while the fuel is cut, then hands
    // over to the idle loop by decaying.
    let overrun_air =
        spec.overrun_air * spec.eta_v.at(rpm) * rpm / (spec.eta_v.at(ecu::OVERRUN_RPM) * ecu::OVERRUN_RPM);
    if dfco {
        s.overrun = (overrun_air - spec.idle_air).max(0.0);
    } else {
        s.overrun *= exp(-dt / ecu::OVERRUN_TAU);
    }
    let idle_loop = ecu_idle && !dfco && pedal < ecu::PEDAL_CLOSED && rpm < spec.rpm_idle + ecu::IDLE_BAND;
    let idle_air = if idle_loop {
        // Anti-stall: the air above the feed-forward is whole down to idle − 300 rpm, then falls to none at half idle,
        // so an engine the clutch drags down (braking in gear) gets the air to catch a dip, not to push the car.
        let ceiling =
            spec.idle_air + (spec.idle_air_max - spec.idle_air).max(0.0) * ecu::anti_stall(rpm, spec.rpm_idle);
        // Over idle the loop closes the air down to the floor, not shut.
        let floor = (overrun_air * ecu::IDLE_FLOOR_P / ecu::OVERRUN_P).min(spec.idle_air).min(ceiling);
        let low = floor - spec.idle_air;
        let high = ceiling - spec.idle_air;
        // Conditional integration: above idle + 100 rpm (the overrun air still decaying, a fall towards idle) the
        // integral only bleeds what it gained, down to 0, so it neither winds down and undershoots nor holds a wind-up
        // from a clutch's bite above idle (inferred).
        let step = spec.idle_ki * error * dt;
        s.idle_i = if rpm < spec.rpm_idle + ecu::IDLE_INTEGRATE {
            s.idle_i + step
        } else if s.idle_i > 0.0 {
            (s.idle_i + step).max(0.0)
        } else {
            s.idle_i
        }
        .clamp(low, high);
        (spec.idle_air + spec.idle_kp * error + s.idle_i).clamp(floor, ceiling) + s.overrun
    } else {
        s.idle_i = 0.0;
        spec.idle_air + s.overrun
    };
    let limiter = if x.limiter { ((rpm - cap) / ecu::LIMITER_RANGE + 1.0).clamp(0.0, 1.0) } else { 0.0 };
    let mut cut = limiter;
    if x.shift_cut {
        cut = cut.max(1.0 - spec.torque_cut);
    }
    cut = cut.max(ecu::ALS_CUT * als.air);
    let fuel = !(dfco || stalled || (x.limiter && rpm > cap + ecu::LIMITER_FUEL));

    // The car's linkage takes precedence over the class estimate of how the pedal moves the plate.
    let other = spec.leak + idle_air;
    let normal = match (&spec.cable_throttle, spec.class.actuation) {
        (Some(body), _) => body.lift(pedal),
        (_, Actuation::Dbw) => ecu::dbw_plate(pedal),
        (_, Actuation::Cable) => pedal,
    };
    let target = if anti_lag { normal + als.air * (gas::plate_lift(ecu::ALS_AREA) - normal).max(0.0) } else { normal };
    s.plate = match spec.class.actuation {
        Actuation::Cable => target,
        Actuation::Dbw => ecu::etb(s.plate, target, dt),
    };
    let cda = spec.throttle(gas::plate_area(s.plate) + other, rpm, x.t_a);

    let boost_before = s.p_boost;
    // The exhaust pressure of the last step (it follows from this step's flow).
    let p_em = s.p_em;
    // Air path: boost pipe then manifold, sub-stepped when the manifold is fast.
    let eta_v = spec.volumetric_efficiency(rpm, x.t_a);
    let tau = spec.v_im * 120.0 / (eta_v * spec.geometry.v_d * rpm.max(300.0));
    let n = ((3.0 * dt / tau).ceil() as usize).clamp(1, 16);
    let h = dt / n as f64;
    let mut compressor_power = 0.0;
    let mut blow_off = 0.0;
    for _ in 0..n {
        if let Some(t) = &spec.turbo {
            // Estimate the shared charge temperature from the compressor at the start of this substep. That both volumes
            // take it at once is a guess: telling them apart needs pressure, temperature and flow through a pickup.
            // Without incoming air its outlet temperature says nothing about the gas already in the pipe.
            let (flow, _, outlet) = t.compressor(s.omega_t, s.p_boost, x.t_a, x.p_a);
            if flow > 0.0 && h > 0.0 {
                let temperature = turbo::intercooled(spec.class.intercooler(), outlet, x.t_a);
                // At fixed volume p/T tracks stored mass. Heating alone must not change either mass.
                let ratio = temperature / s.t_im;
                s.p_boost *= ratio;
                s.p_im *= ratio;
                s.t_im = temperature;
            }
        } else {
            s.t_im = x.t_a;
        }
        let t_im = s.t_im;
        let p_im = s.p_im;
        // Use the same temperature on both sides so the throttle passes exactly what the pipe loses.
        let manifold = |p_up: f64| {
            implicit(p_im, h, |p: f64| {
                R * t_im / spec.v_im * (gas::orifice(cda, p_up, p, t_im) - spec.cylinder_flow(p, p_em, rpm, t_im))
            })
        };
        if let Some(t) = &spec.turbo {
            let vent = (s.p_boost - p_im - turbo::BOV_OPEN) / (turbo::BOV_FULL - turbo::BOV_OPEN);
            blow_off = (1.0 - als.air) * vent.clamp(0.0, 1.0);
            let bov = t.a_bov * blow_off;
            // The boost pipe and the manifold are one implicit step, the pipe's pressure the root over the manifold's
            // own step: the open throttle couples them in far less than a step, so each solved on the other's old
            // pressure would fill the pair late, the later the longer the step.
            let rate = |p: f64| {
                let w_c = t.compressor(s.omega_t, p, x.t_a, x.p_a).0;
                let w_th = gas::orifice(cda, p, manifold(p), t_im);
                let w_bov = gas::orifice(bov, p, x.p_a, t_im);
                R * t_im / t.v_boost * (w_c - w_th - w_bov)
            };
            s.p_boost = implicit(s.p_boost, h, rate);
            let (w_c, power, _) = t.compressor(s.omega_t, s.p_boost, x.t_a, x.p_a);
            s.w_c = w_c;
            compressor_power += power * h;
            s.p_im = manifold(s.p_boost);
        } else {
            s.p_im = manifold(x.p_a);
        }
    }
    let w_cyl = spec.cylinder_flow(s.p_im, p_em, rpm, s.t_im);
    let charge = spec.charge(s.p_im, p_em, rpm, s.t_im);

    // Firing events and indicated torque.
    let fired = s.events.step(f64::from(spec.class.cylinders) * rpm / 120.0 * dt, cut);
    let combustion = fuel && !stalled && rpm >= ecu::FIRE_RPM;
    // The start limiter retards only while cutting so the engine can still climb to the start speed.
    // With overrun cut pending, keep the spark late until the fuel stops. Restoring it while
    // closing the anti-lag opening would briefly drive the car on a closed pedal.
    let retard = if (start && limiter > 0.0) || (s.dfco && anti_lag) {
        ecu::ALS_RETARD
    } else if idle_loop {
        (ecu::IDLE_RETARD - spec.spark_kp * error)
            .clamp(ecu::IDLE_RETARD - ecu::IDLE_ADVANCE_ROOM, ecu::IDLE_RETARD + ecu::IDLE_RETARD_ROOM)
    } else {
        als.retard(normal, other, spec.cda, x.p_a, x.t_a, w_cyl)
    };
    let spark = ecu::spark_efficiency(retard);
    let indicated = if combustion { spec.k.at(rpm) * charge / (4.0 * PI) * spark * fired * x.damage } else { 0.0 };

    // Exhaust: NA back pressure, or the turbo.
    let trim = 1.0 + ecu::ALS_TRIM * als.air;
    let w_fuel = if fuel { w_cyl * trim / (LAMBDA * AFR) } else { 0.0 };
    let w_exhaust = if backwards { 0.0 } else { w_cyl + w_fuel };
    if let Some(t) = &spec.turbo {
        // The cylinders that fire heat the exhaust by its flow ([`turbo::exhaust`]), and part of the work their retard
        // takes; those that do not leave the air motored, and their fuel partly burns in the manifold (anti-lag,
        // the cuts, the start limiter's).
        let burnt = if combustion { fired } else { 0.0 };
        let heat = |power: f64| if w_exhaust > 0.0 { power / (w_exhaust * crate::gas::CP_EXHAUST) } else { 0.0 };
        let retard_heat = heat(burnt * (1.0 - spark) * spec.k.at(rpm) * w_cyl * turbo::RETARD_EXHAUST);
        let unburnt = heat((1.0 - burnt) * w_fuel * LHV * ecu::ALS_BURN);
        let firing = turbo::exhaust(w_exhaust, spec.geometry.v_d);
        let t_ss =
            (turbo::T_EM_MOTORED + burnt * (firing - turbo::T_EM_MOTORED) + retard_heat + unburnt).min(turbo::T_EM_MAX);
        s.t_em += (t_ss - s.t_em) * (1.0 - exp(-dt / turbo::TAU_EXHAUST));
        // The electronic gate's aim rises linearly with the throttle's aim position to the WOT boost at the position
        // where the plate stops controlling the air (`aim_open`), as race ECUs' boost aim tables over rpm and throttle
        // reach full aim before full throttle (shape inferred; the aim, not the plate, so a re-apply after anti-lag
        // does not dump the boost while the plate opens); a spring gate aims at the WOT boost whatever the pedal.
        let wot = t.pi_wot.at(rpm) * x.p_a;
        let dbw = spec.class.actuation == Actuation::Dbw;
        let electronic = if dbw { 1.0 } else { als.air };
        let command = if electronic > 0.0 {
            let mut aim = x.p_a + ecu::ALS_BOOST;
            let mut base = 0.0;
            if dbw {
                let open = t.aim_open.at(rpm);
                let load = if open > 0.0 { (normal / open).min(1.0) } else { normal };
                let normal_aim = x.p_a + (wot - x.p_a) * load;
                aim = (1.0 - als.air) * normal_aim + als.air * aim;
                base = (1.0 - als.air) * t.gate_base.at(rpm);
            }
            let e = (s.p_boost - aim) / turbo::WASTEGATE_BAND;
            // Conditional integration: the integral holds while the command is saturated the way it would grow.
            // A derivative on the boost (not the error, so no kick from the aim) opens the gate as the boost
            // rises fast, before it overshoots.
            let d = if dt > 0.0 {
                turbo::WASTEGATE_TD * (s.p_boost - boost_before) / (dt * turbo::WASTEGATE_BAND)
            } else {
                0.0
            };
            let raw = base + e + d + s.wastegate_i;
            if !((raw <= 0.0 && e < 0.0) || (raw >= 1.0 && e > 0.0)) {
                s.wastegate_i = (s.wastegate_i + electronic * e * dt / turbo::WASTEGATE_TI).clamp(-1.0, 1.0);
            }
            (base + e + d + s.wastegate_i).clamp(0.0, 1.0)
        } else {
            0.0
        };
        // On a cable car the spring takes over from the anti-lag solenoid as its air request falls.
        let spring = ((s.p_boost - wot) / turbo::SPRING_BAND).clamp(0.0, 1.0);
        let command = electronic * command + (1.0 - electronic) * spring;
        let tau = electronic * turbo::TAU_WASTEGATE + (1.0 - electronic) * turbo::TAU_SPRING;
        s.wastegate += (command - s.wastegate) * (1.0 - exp(-dt / tau));
        let (p_em, power) = t.turbine(w_exhaust, s.t_em, s.wastegate, x.p_a);
        s.p_em = p_em;
        let losses = turbo::losses(s.omega_t * turbo::OMEGA_STAR / t.omega_star);
        let energy = 0.5 * t.inertia * s.omega_t * s.omega_t + (power * dt - compressor_power - losses * dt);
        s.omega_t = sqrt(2.0 * energy.max(0.0) / t.inertia);
    } else {
        let r = w_exhaust / spec.w_rated;
        s.p_em = x.p_a + NA_BACK_PRESSURE * r * r;
        s.p_boost = x.p_a;
    }

    // Friction and pumping.
    let fade = (x.omega / FRICTION_FADE).clamp(-1.0, 1.0);
    let phi = friction::phi(x.t_oil);
    let p_ratio = s.p_im / x.p_a;
    let fric = spec.friction(rpm, phi, p_ratio) * fade;
    let pumping = spec.geometry.per_pa() * spec.geometry.pmep(s.p_em, s.p_im, x.p_a, rpm) * fade;
    // The 1.02 sim's friction opposes the motion, as NGP applies it (`direction * friction_torque`): unsigned, an
    // engine dragged backwards would be pushed on backwards by it.
    let torque = indicated - fric - pumping - x.friction * fade;
    Out {
        torque,
        indicated,
        friction: fric,
        pumping,
        cut: if combustion { 1.0 - fired } else { 1.0 },
        retard,
        anti_lag,
        blow_off,
        p_a: x.p_a,
        w_cyl,
        charge,
        w_fuel,
        idle_air,
    }
}
