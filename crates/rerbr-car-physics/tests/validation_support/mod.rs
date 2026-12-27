//! What the validation tests share (`notes/physical-car-validation.md`): the Golf spec, its parameters as the
//! theory needs them (wheel rates, tyre rate, axle loads), read from the spec and the tyre, never from the car's
//! results, and a few drivers on the flat plane.
#![allow(dead_code)]

use glam::Vec3;
use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::{BuildOptions, Car};

pub const G: f64 = 9.80665;
pub const DT: f32 = 0.007;

/// Whether the checks' car is not here: the test skips.
pub fn no_car() -> bool {
    rbr_car_spec::fixture::checks_car().is_none()
}

/// The checks' car, the Golf (`docs/cars.md`, "The checks' car").
pub fn golf_spec() -> SpecCar {
    rbr_car_spec::fixture::checks_spec().expect("the test asks no_car first")
}

/// The tarmac variant resolved, as the build resolves it.
pub fn golf_resolved() -> SpecCar {
    resolve(golf_spec())
}

fn resolve(spec: SpecCar) -> SpecCar {
    let variant = spec.variant_for("tarmac").expect("tarmac variant").to_owned();
    spec.resolve(Some(&variant), Some(&format!("default-{variant}"))).expect("resolves")
}

pub fn golf() -> Car {
    rerbr_car_physics::build(&golf_spec()).expect("builds")
}

/// The Golf spec with every damper scaled (the variant's setup patches are applied by the build, so the scale goes
/// on the resolved corners and the build runs without variants).
pub fn golf_damped(scale: f64) -> (SpecCar, Car) {
    let mut spec = golf_resolved();
    for c in &mut spec.corners {
        for d in [&mut c.bump_damping, &mut c.rebound_damping, &mut c.fast_bump_damping, &mut c.fast_rebound_damping] {
            *d = d.map(|v| v * scale);
        }
    }
    let car =
        rerbr_car_physics::build_with(&spec, BuildOptions { variant: None, setup: None, ..BuildOptions::default() });
    (spec, car.expect("builds"))
}

pub fn golf_with(options: BuildOptions) -> Car {
    rerbr_car_physics::build_with(&golf_spec(), options).expect("builds")
}

/// The theory's inputs for the Golf, from the spec and the tyre's own vertical curve.
pub struct Params {
    pub mass: f64,
    /// Distances from the CG to the front and rear axle, m.
    pub a: f64,
    pub b: f64,
    pub wheelbase: f64,
    pub cg_height: f64,
    /// Tracks, m (front, rear), from the hubs at init.
    pub track: [f64; 2],
    /// Inertias about the CG: roll, pitch, yaw.
    pub inertia: [f64; 3],
    /// Wheel rates (spring seen at the wheel, N/m) per corner, `k / j_z^2`.
    pub wheel_rate: [f64; 4],
    /// Anti-roll bar (and twist beam) rate seen at the wheel, N/m, per axle.
    pub bar_rate: [f64; 2],
    /// Damping seen at the wheel, N s/m, `c / j_z^2`, bump and rebound per corner.
    pub damp_bump: [f64; 4],
    pub damp_rebound: [f64; 4],
    /// The tyre's vertical rate at the static load, N/m.
    pub tyre_rate: [f64; 4],
    /// The front and rear roll centres' heights above the ground at the static ride, m.
    pub roll_centre: [f64; 2],
    /// The hubs' masses, kg, and the body they leave: its mass, its CG's distances to the axles (`a` front, `b` rear,
    /// the hubs taken out of the whole car's centre of gravity) and its pitch inertia.
    pub unsprung: [f64; 4],
    pub sprung_mass: f64,
    pub sprung_a: f64,
    pub sprung_b: f64,
    pub sprung_iy: f64,
    /// The body's CG height at rest, m, and the patch's stiffness at the wheel, N/m.
    pub sprung_h: f64,
    pub patch_rate: [f64; 4],
}

/// A corner's contact-point velocity per metre of element travel at its travel `q` (the knuckle's turn carries the
/// patch under the wheel centre, `suspension.rs` `probe`), for the virtual work of a tyre force: `J + w x (0, 0, -R)`.
pub fn contact_jacobian(car: &Car, i: usize, q: f32, other: f32, radius: f32) -> Vec3 {
    let pose = car.kinematics(i).at(q, other);
    pose.j + pose.spin_axis.cross(pose.spin_rate).cross(Vec3::new(0.0, 0.0, -radius))
}

/// An axle's roll centre height above the ground at the car's rest travel, m: `y J_cy / J_z` of the left wheel (the
/// swing centre of the contact point in the front view, Milliken, RCVD ch. 17).
pub fn roll_centre(car: &Car, axle: usize, radius: f32) -> f64 {
    let (l, r) = (2 * axle, 2 * axle + 1);
    let (ql, qr) = (car.wheels()[l].pose.strut_travel, car.wheels()[r].pose.strut_travel);
    let other = if axle == 0 { 0.0 } else { qr };
    let pose = car.kinematics(l).at(ql, other);
    let jc = contact_jacobian(car, l, ql, other, radius);
    f64::from(pose.centre.y) * f64::from(jc.y) / f64::from(pose.j.z)
}

/// The theory's inputs; the motion ratios are read at the ride height the car settles to (the rear arm's changes with
/// travel), the rest from the spec.
pub fn params(car: &mut Car) -> Params {
    params_of(car, golf_resolved())
}

pub fn params_of(car: &mut Car, spec: SpecCar) -> Params {
    rest(car, 2.0);
    let q: [f32; 4] = std::array::from_fn(|i| car.wheels()[i].pose.strut_travel);
    let cg = spec.cg.unwrap();
    let l = spec.wheelbase.unwrap();
    let jz: [f64; 4] =
        std::array::from_fn(|i| f64::from(car.kinematics(i).at(q[i], if i < 2 { 0.0 } else { q[i ^ 1] }).j.z));
    let k = |i: usize| spec.corners[i].spring_rate.unwrap();
    // The patch holds the wheel to the ground sideways and fore and aft at rest, and the path of the contact point
    // moves it that way as the wheel rises (camber gain, the arm's swing): the brush's carcass spring (`carcass_y`,
    // 180 kN/m, taken for both directions) acts in parallel with the spring, `k (J_cy^2 + J_cx^2) / J_z^2` at the wheel,
    // for the small swings at rest (`patch_rate`; under a sustained force the patch slides and holds nothing).
    let radius_f = spec.tyres[0].radius.unwrap() as f32;
    let patch = |i: usize| {
        let other = if i < 2 { 0.0 } else { q[i ^ 1] };
        let jc = contact_jacobian(car, i, q[i], other, radius_f);
        180_000.0 * f64::from(jc.x * jc.x + jc.y * jc.y) / (jz[i] * jz[i])
    };
    let wheel_rate = std::array::from_fn(|i| k(i) / (jz[i] * jz[i]));
    let patch_rate: [f64; 4] = std::array::from_fn(patch);
    let damp_bump = std::array::from_fn(|i| spec.corners[i].bump_damping.unwrap() / (jz[i] * jz[i]));
    let damp_rebound = std::array::from_fn(|i| spec.corners[i].rebound_damping.unwrap() / (jz[i] * jz[i]));
    let track = |a: usize| {
        let (l, r) =
            (car.kinematics(2 * a).at(q[2 * a], q[2 * a + 1]), car.kinematics(2 * a + 1).at(q[2 * a + 1], q[2 * a]));
        f64::from((l.centre.y - r.centre.y).abs())
    };
    let track = [track(0), track(1)];
    // The bar at the wheel: `r / j^2` for the bar, `K_t / t^2` for a twist beam (build.rs states both).
    let bar_rate = std::array::from_fn(|a| {
        let bar = spec.axles[a].anti_roll_bar.unwrap_or(0.0) / (jz[2 * a] * jz[2 * a]);
        let beam = spec.axle_geometry[a].beam_torsional_stiffness.map_or(0.0, |kt| kt / (track[a] * track[a]));
        bar + beam
    });
    // The tyre's rate: the spec's stated vertical stiffness (the build's linear spring), else at the static wheel
    // load from the default tyre's own loaded-radius curve (central difference).
    let tyres = rerbr_car_physics::default_tyres();
    let radius = spec.tyres[0].radius.unwrap() as f32;
    let weight = spec.mass.unwrap() * G;
    let static_load = [0.3118, 0.3118, 0.1882, 0.1882].map(|s| (s * weight) as f32);
    let tyre_rate = std::array::from_fn(|i| {
        if let Some(k) = spec.tyres[i / 2].vertical_stiffness {
            return k;
        }
        let (lo, hi) = (static_load[i] * 0.9, static_load[i] * 1.1);
        f64::from(hi - lo) / f64::from(tyres[i].loaded_radius(lo, radius) - tyres[i].loaded_radius(hi, radius))
    });
    let unsprung: [f64; 4] = std::array::from_fn(|i| spec.corners[i].unsprung_mass.unwrap_or(45.0));
    let at_init = |i: usize| car.kinematics(i).at(0.0, 0.0).centre;
    let at_rest = |i: usize| car.kinematics(i).at(q[i], if i < 2 { 0.0 } else { q[i ^ 1] }).centre;
    let hub_x: [f64; 4] = std::array::from_fn(|i| f64::from(at_init(i).x));
    let total = spec.mass.unwrap();
    let sprung_mass = total - unsprung.iter().sum::<f64>();
    // The spec's centre of gravity is the whole car's at the init pose; the body's is that less the hubs there.
    let dx = -(0..4).map(|i| unsprung[i] * (hub_x[i] - cg[0])).sum::<f64>() / sprung_mass;
    let hub_z: [f64; 4] = std::array::from_fn(|i| f64::from(at_init(i).z));
    let dz = -(0..4).map(|i| unsprung[i] * (hub_z[i] - cg[2])).sum::<f64>() / sprung_mass;
    let sprung_iy = spec.inertia.unwrap()[1]
        - sprung_mass * (dx * dx + dz * dz)
        - (0..4).map(|i| unsprung[i] * ((hub_x[i] - cg[0]).powi(2) + (hub_z[i] - cg[2]).powi(2))).sum::<f64>();
    // At rest the hubs sit where the springs put them (the struts and arms carry the wheel fore and aft and up as it
    // compresses), so the whole car's centre of gravity, the axles and the wheelbase are the body's with the hubs
    // there: the statics and the load transfer are theirs.
    let rest_x: [f64; 4] = std::array::from_fn(|i| f64::from(at_rest(i).x));
    let rest_z: [f64; 4] = std::array::from_fn(|i| f64::from(at_rest(i).z));
    let x_body = cg[0] + dx;
    let z_body = cg[2] + dz;
    let x_cg = (sprung_mass * x_body + (0..4).map(|i| unsprung[i] * rest_x[i]).sum::<f64>()) / total;
    let z_cg = (sprung_mass * z_body + (0..4).map(|i| unsprung[i] * rest_z[i]).sum::<f64>()) / total;
    let (x_front, x_rear) = (0.5 * (rest_x[0] + rest_x[1]), 0.5 * (rest_x[2] + rest_x[3]));
    let l_rest = x_front - x_rear;
    let _ = l;
    Params {
        unsprung,
        sprung_mass,
        sprung_a: x_front - x_body,
        sprung_b: x_body - x_rear,
        sprung_iy,
        sprung_h: z_body,
        patch_rate,
        mass: spec.mass.unwrap(),
        a: x_front - x_cg,
        b: x_cg - x_rear,
        wheelbase: l_rest,
        cg_height: z_cg,
        track,
        inertia: spec.inertia.unwrap(),
        wheel_rate,
        bar_rate,
        damp_bump,
        damp_rebound,
        tyre_rate,
        roll_centre: [roll_centre(car, 0, radius), roll_centre(car, 1, radius)],
    }
}

/// Place the car on the plane at rest and settle `seconds`.
pub fn rest(car: &mut Car, seconds: f32) {
    car.place(placed_pose(car));
    settle_steps(car, DT, seconds, &mut FlatPlane);
}

/// Steps `seconds` at rest, the tyres' patches let go twice on the way (`Car::settle`'s way): a car lowered onto its
/// wheels keeps the scrub of its wheels' paths as side force in the patches (some 900 N on a Golf front wheel, 0.5 % of
/// the axle loads and 9 % of the roll gradient), which a car rolled to its spot does not.
pub fn settle_steps(car: &mut Car, dt: f32, seconds: f32, world: &mut dyn rerbr_car_contract::WorldQuery) {
    let steps = (seconds / dt) as usize;
    for k in 0..steps {
        if k == steps / 2 || k == 3 * steps / 4 {
            car.relax_tyres();
        }
        car.step(dt, &CarControl::default(), world);
    }
}

/// The car's heading (yaw, rad, positive left) and the world position of the CG.
pub fn cg_world(car: &Car) -> Vec3 {
    Vec3::from_array(car.pose().to_world(car.body().cg))
}

/// The body's pitch (nose-down positive) and roll (right-side-down positive), rad, from the pose's axes.
pub fn attitude(car: &Car) -> (f64, f64) {
    let p = car.pose();
    let fwd = Vec3::from_array(p.forward());
    let left = Vec3::from_array(p.rotate([1.0, 0.0, 0.0]));
    // The nose points along `fwd`: it dips when fwd.z < 0; the left side rises when left.z > 0 (right side down).
    (f64::from(-fwd.z).asin(), f64::from(left.z).asin())
}

/// The ride rate at wheel `i`: the wheel's spring and the tyre in series, N/m.
pub fn ride_rate(p: &Params, i: usize) -> f64 {
    p.wheel_rate[i] * p.tyre_rate[i] / (p.wheel_rate[i] + p.tyre_rate[i])
}

use rerbr_tyre_model::wheel::{Input, Surface, ROLLING_OVER_FREE};

/// The flat plane's dry tarmac as the tyre sees it.
pub fn plane_surface() -> Surface {
    Surface {
        class: [rerbr_car_physics::defaults::PLANE_TAG; 2],
        blend: 0.0,
        friction_static: rerbr_car_physics::defaults::PLANE_FRICTION_STATIC,
        // The car passes the static level as both, in the tyre's own kinetic over static (car.rs `step`: the brush's own
        // sliding friction is fitted to locked-wheel data); `tyre_steady` applies the tyre's ratio.
        friction_kinetic: rerbr_car_physics::defaults::PLANE_FRICTION_STATIC,
        wetness: 0.0,
        soil_depth: 0.0,
        water_depth: None,
        hard: [false; 2],
        resistance: 0.0,
    }
}

/// The steady force of a default tyre rolling at `speed` m/s under `load` N with slip angle `alpha` rad (sliding to the
/// left for positive) and longitudinal slip ratio `kappa` (positive driving), after its carcass has settled:
/// `(forward, left, moment_up)`, the car's signs.
pub fn tyre_steady(speed: f32, load: f32, alpha: f32, kappa: f32) -> (f32, f32, f32) {
    let mut tyre = rerbr_car_physics::default_tyres().into_iter().next().unwrap();
    let radius = 0.2975f32;
    let mut f = Default::default();
    for _ in 0..600 {
        // The tyre's slip reads the rim speed as `spin * radius` (the unloaded radius it is given).
        let x = Input {
            dt: DT,
            load,
            v_forward: speed,
            v_left: speed * alpha.tan(),
            spin: speed * (1.0 + kappa) / (radius * ROLLING_OVER_FREE as f32),
            radius,
            width: 0.21,
            camber_sin: 0.0,
            turn: 0.0,
            surface: Surface {
                friction_kinetic: plane_surface().friction_static * tyre.kinetic_over_static(),
                ..plane_surface()
            },
        };
        f = tyre.contact(&x);
    }
    (f.forward, f.left, f.moment_up)
}

/// The roll stiffness of an axle, N m/rad: spring and bar at the wheel in parallel, the tyre in series, `t^2/2` of
/// the wheel's rate with the bar's differential counted twice (Gillespie 8.x, Milliken 18).
pub fn roll_stiffness(p: &Params, axle: usize) -> f64 {
    let (i, kb) = (2 * axle, p.bar_rate[axle]);
    let kt = p.tyre_rate[i];
    let k = p.wheel_rate[i] + 2.0 * kb;
    let eff = k * kt / (k + kt);
    0.5 * eff * p.track[axle] * p.track[axle]
}

/// A complex number for the theories' characteristic equations.
#[derive(Clone, Copy, Debug)]
pub struct C(pub f64, pub f64);
impl C {
    pub fn add(self, o: C) -> C {
        C(self.0 + o.0, self.1 + o.1)
    }
    pub fn sub(self, o: C) -> C {
        C(self.0 - o.0, self.1 - o.1)
    }
    pub fn mul(self, o: C) -> C {
        C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    pub fn div(self, o: C) -> C {
        let d = o.0 * o.0 + o.1 * o.1;
        C((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
    pub fn re(x: f64) -> C {
        C(x, 0.0)
    }
}
