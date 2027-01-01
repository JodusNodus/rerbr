//! Open-loop proxy for Velenis, Tsiotras & Lu (MED 2007), Fig 3. The controls are normalized
//! and the test car and surface are proxies. Keep the whole sensitivity grid for every model.
//!
//! The paper's manoeuvre, read closely (`velenis-2007-med`): a Group A 2004 Impreza WRX STI prepared
//! by ProDrive on track gravel (µ 0.5-0.6), an 80-90 deg corner marked by cones. The driver holds
//! 75-80 km/h straight, brakes progressively (the pressure channel reaches ~0.95 at 1.9 s), steers in
//! while releasing the brake, then counter-steers with throttle from ~3.6 s. No handbrake channel is
//! recorded and no throttle overlaps the brake, so neither is in the base schedule; [`Variant`]
//! carries them as measured sensitivities, not as claims about the paper.
//!
//! [`Sample`] also carries the per-wheel reads and the yaw-moment split about the CG
//! ([`yaw_moments`]) so a run's rotation budget can be audited without a second run.

use super::{cg_pose, pedal, CarControl, CarPhysics, Pad, PadSense, WorldQuery};
use rerbr_car_contract::WheelRead;

// Approximate readings from panels a and b. Paper clock (s), left steer, brake, throttle.
const INPUT: &[[f32; 4]] = &[
    [1.05, 0., 0.14, 0.],
    [1.4, 0.01, 0.30, 0.],
    [1.65, 0.03, 0.44, 0.],
    [1.78, 0.09, 0.32, 0.],
    [1.95, 0.12, 0.95, 0.],
    [2.08, 0.14, 0.95, 0.],
    [2.2, 0.15, 0.78, 0.],
    [2.6, 0.16, 0.77, 0.],
    [2.85, 0.32, 0.54, 0.],
    [3.1, 0.55, 0.49, 0.],
    [3.3, 0.73, 0.47, 0.],
    [3.45, 0.82, 0.34, 0.],
    [3.65, 0.81, 0.19, 0.23],
    [3.85, 0.76, 0., 0.26],
    [4.05, 0.44, 0., 0.29],
    [4.28, 0.07, 0., 0.35],
    [4.55, -0.34, 0., 0.5],
    [4.7, -0.54, 0., 0.48],
    [5., -0.23, 0., 0.],
];

// Approximate readings from panel c (paper clock, km/h): the speed the closed-loop variant tracks.
const PAPER_SPEED: &[[f32; 2]] =
    &[[1.05, 79.], [1.5, 76.], [1.95, 70.], [2.5, 57.], [3., 44.], [3.5, 32.], [4.05, 23.], [4.5, 20.], [5., 19.]];

/// Approximate readings from panel d (paper clock, deg): the rear slip the closed-loop variant tracks.
const PAPER_BETA: &[[f32; 2]] =
    &[[1.05, 0.], [1.5, 1.], [2., 3.], [2.5, 6.], [3., 14.], [3.5, 34.], [4.05, 42.], [4.5, 25.], [5., 0.]];

fn paper_beta(t: f32) -> f32 {
    let i = PAPER_BETA.partition_point(|p| p[0] < t).clamp(1, PAPER_BETA.len() - 1);
    let (a, b) = (PAPER_BETA[i - 1], PAPER_BETA[i]);
    a[1] + (b[1] - a[1]) * ((t - a[0]) / (b[0] - a[0])).clamp(0., 1.)
}

fn paper_speed(t: f32) -> f32 {
    let i = PAPER_SPEED.partition_point(|p| p[0] < t).clamp(1, PAPER_SPEED.len() - 1);
    let (a, b) = (PAPER_SPEED[i - 1], PAPER_SPEED[i]);
    a[1] + (b[1] - a[1]) * ((t - a[0]) / (b[0] - a[0])).clamp(0., 1.)
}

pub fn scales() -> impl Iterator<Item = (f32, f32)> {
    [0.5, 0.75, 1.].into_iter().flat_map(|b| [0.5, 0.75, 1.].into_iter().map(move |s| (b, s)))
}

fn controls(t: f32, brake: f32, steer: f32) -> CarControl {
    let i = INPUT.partition_point(|p| p[0] < t).clamp(1, INPUT.len() - 1);
    let (a, b) = (INPUT[i - 1], INPUT[i]);
    let u = ((t - a[0]) / (b[0] - a[0])).clamp(0., 1.);
    let at = |j: usize| a[j] + (b[j] - a[j]) * u;
    CarControl { steering: -at(1) * steer, brake: pedal(at(2) * brake), throttle: pedal(at(3)), ..Default::default() }
}

/// One-factor deviations from the base replay, measured as sensitivities (`--ct-tests trail-hb` and
/// kin in `rbr-standalone`'s car tests). Times are paper-clock seconds.
#[derive(Clone, Copy, Debug)]
pub struct Variant {
    pub brake_scale: f32,
    pub steer_scale: f32,
    /// Handbrake amount and its paper-clock span (t0, t1, amount): a diagnostic, not the paper's inputs.
    pub handbrake: Option<(f32, f32, f32)>,
    /// Clutch pedal held through the braking phase (no engine braking) until the throttle phase.
    pub clutch_down: bool,
    /// One gear-down pulse at the replay start (more engine braking; the approach leaves the car in third).
    pub downshift: bool,
    /// Close the speed loop on the paper's Fig 3c speed with the brake (the schedule's steering stays open loop).
    pub speed_track: bool,
    /// Close the steering loop on the paper's Fig 3d rear slip (PD on the rear slip error, around the
    /// schedule's steering): can the car hold the paper's sideslip at all, and with what steering?
    pub beta_track: bool,
    pub throttle_scale: f32,
}

impl Default for Variant {
    fn default() -> Self {
        Variant {
            brake_scale: 1.,
            steer_scale: 1.,
            handbrake: None,
            clutch_down: false,
            downshift: false,
            speed_track: false,
            beta_track: false,
            throttle_scale: 1.,
        }
    }
}

/// The yaw moment about the CG, N·m positive counter-clockwise from above (into a left turn), split
/// front/rear and lateral/longitudinal force, plus the aligning moments' sum: `[front lateral,
/// front longitudinal, rear lateral, rear longitudinal, aligning]`. The force at a wheel acts at its
/// tyre centre (the contract's anchor moved by the hub offset); a wheel's rolling direction follows
/// its axle, its lateral force along the wheel's left. Returns also each wheel's steer angle in
/// degrees, positive left.
pub fn yaw_moments(wheels: &[WheelRead; 4], cg: [f32; 3]) -> ([f32; 5], [f32; 4]) {
    let mut moments = [0f32; 5];
    let mut steer = [0f32; 4];
    for (i, w) in wheels.iter().enumerate() {
        let centre = w.pose.centre();
        let r = [centre[0] - cg[0], centre[1] - cg[1]];
        // Rolling direction: the axle turned into the body plane, flipped to point forward (-Y).
        let mut u = [w.pose.axle[1], -w.pose.axle[0]];
        let n = libm::hypotf(u[0], u[1]);
        if n < 1e-6 {
            continue;
        }
        u = [u[0] / n, u[1] / n];
        if u[1] > 0. {
            u = [-u[0], -u[1]];
        }
        let left = [-u[1], u[0]];
        steer[i] = libm::atan2f(u[0], -u[1]).to_degrees();
        let base = if i < 2 { 0 } else { 2 };
        let lat = [w.lateral_force * left[0], w.lateral_force * left[1]];
        let lon = [w.longitudinal_force * u[0], w.longitudinal_force * u[1]];
        moments[base] += r[0] * lat[1] - r[1] * lat[0];
        moments[base + 1] += r[0] * lon[1] - r[1] * lon[0];
        moments[4] += w.aligning_moment;
    }
    (moments, steer)
}

#[derive(Clone)]
pub struct Sample {
    pub brake_scale: f32,
    pub steer_scale: f32,
    pub t: f32,
    pub control: CarControl,
    pub speed_kmh: f32,
    pub rear_deg: Option<f32>,
    pub yaw_deg_s: f32,
    pub locked: usize,
    /// Body slip at the CG (deg, the rear slip's sense), gear, engine speed (rad/s), CG position (m).
    pub cg_deg: Option<f32>,
    pub gear: i32,
    pub engine: f32,
    pub pos: [f32; 2],
    /// Per wheel [LF, RF, LR, RR]: load (N), Fx along rolling (N), Fy left (N), aligning moment (N·m),
    /// rim speed (m/s), contact forward speed (m/s), theoretical slips, steer angle (deg, left +).
    pub load: [f32; 4],
    pub fx: [f32; 4],
    pub fy: [f32; 4],
    pub align: [f32; 4],
    pub rim: [f32; 4],
    pub vfwd: [f32; 4],
    pub sx: [f32; 4],
    pub sy: [f32; 4],
    pub steer_deg: [f32; 4],
    /// [`yaw_moments`] at this sample.
    pub yaw_mom: [f32; 5],
    /// Wheels below 10 % rolling speed with load over 50 N (per wheel, for the pedal sweep's lock order).
    pub locked_wheel: [bool; 4],
}

fn slip_deg(pose: rerbr_car_contract::CarPose, at: [f32; 3], omega: [f32; 3], f: [f32; 3]) -> Option<f32> {
    let [vx, vy, _] = pose.at_point(at, omega).velocity;
    (libm::hypotf(vx, vy) > 3.).then(|| libm::atan2f(f[1] * vx - f[0] * vy, f[0] * vx + f[1] * vy).to_degrees())
}

fn take_sample(
    car: &dyn CarPhysics,
    t: f32,
    brake_scale: f32,
    steer_scale: f32,
    control: CarControl,
    pose: rerbr_car_contract::CarPose,
) -> Sample {
    let w = car.wheels();
    let drive = car.drive();
    let omega = car.body().angular_velocity;
    let f = pose.forward();
    let rear = std::array::from_fn(|i| (w[2].pose.anchor[i] + w[3].pose.anchor[i]) * 0.5);
    let locked_wheel = w.map(|x| {
        x.on_ground
            && x.load > 50.
            && x.contact_forward_speed.abs() > 3.
            && x.rim_speed.abs() < 0.1 * x.contact_forward_speed.abs()
    });
    let (yaw_mom, steer_deg) = yaw_moments(&w, car.body().cg);
    Sample {
        brake_scale,
        steer_scale,
        t,
        control,
        speed_kmh: pose.speed() * 3.6,
        // Rear moving outwards in a left turn is positive in Fig 3d.
        rear_deg: slip_deg(car.pose(), rear, omega, f),
        yaw_deg_s: omega[2].to_degrees(),
        locked: locked_wheel.iter().filter(|x| **x).count(),
        cg_deg: slip_deg(car.pose(), car.body().cg, omega, f),
        gear: drive.gear,
        engine: drive.engine_speed,
        pos: [pose.position[0], pose.position[1]],
        load: w.map(|x| x.load),
        fx: w.map(|x| x.longitudinal_force),
        fy: w.map(|x| x.lateral_force),
        align: w.map(|x| x.aligning_moment),
        rim: w.map(|x| x.rim_speed),
        vfwd: w.map(|x| x.contact_forward_speed),
        sx: w.map(|x| x.longitudinal_slip),
        sy: w.map(|x| x.lateral_slip),
        steer_deg,
        yaw_mom,
        locked_wheel,
    }
}

pub fn run(
    car: &mut dyn CarPhysics,
    world: &mut dyn WorldQuery,
    dt: f32,
    brake_scale: f32,
    steer_scale: f32,
) -> Vec<Sample> {
    run_variant(car, world, dt, Variant { brake_scale, steer_scale, ..Default::default() })
}

/// The trail replay under a [`Variant`]: the same 77 km/h pad approach, then the paper's inputs
/// (scaled, with the variant's one-factor changes) to 5 s on the paper clock.
pub fn run_variant(car: &mut dyn CarPhysics, world: &mut dyn WorldQuery, dt: f32, variant: Variant) -> Vec<Sample> {
    let mut pad = Pad::new("ramp-steer,77,0.015".parse().unwrap());
    let mut samples = Vec::new();
    let mut start = None;
    let mut next = 1.05;
    let mut integral = 0f32;
    let mut shifted_down = false;
    let mut prev_beta: Option<f32> = None;
    for step in (100_000u32..).take((45. / dt) as usize) {
        let drive = car.drive();
        let pose = cg_pose(car);
        let control = if let Some(first) = start {
            let t = 1.05 + (step - first) as f32 * dt;
            let mut control = controls(t, variant.brake_scale, variant.steer_scale);
            control.throttle = pedal(control.throttle * variant.throttle_scale);
            if let Some((t0, t1, amount)) = variant.handbrake {
                let ramp = 0.1f32;
                let up = ((t - t0) / ramp).clamp(0., 1.);
                let down = ((t1 - t) / ramp).clamp(0., 1.);
                control.handbrake = pedal(amount * up.min(down));
            }
            if variant.clutch_down && t < 3.6 {
                control.clutch = 1.;
            }
            if variant.downshift && !shifted_down && drive.gear > 1 {
                control.flags |= 0x02;
                shifted_down = true;
            }
            if variant.beta_track {
                let w = car.wheels();
                let rear = std::array::from_fn(|i| (w[2].pose.anchor[i] + w[3].pose.anchor[i]) * 0.5);
                let f = pose.forward();
                if let Some(beta) = slip_deg(car.pose(), rear, car.body().angular_velocity, f) {
                    let dot = prev_beta.map_or(0., |p| (beta - p) / dt);
                    prev_beta = Some(beta);
                    let error = paper_beta(t) - beta;
                    control.steering = (control.steering - 0.02 * error + 0.002 * dot).clamp(-1., 1.);
                }
            }
            if variant.speed_track && t < 3.85 {
                let error = pose.speed() * 3.6 - paper_speed(t);
                integral = (integral + 0.01 * error * dt).clamp(-0.2, 0.9);
                control.brake = pedal((control.brake + 0.03 * error + integral).clamp(0., 1.));
            }
            if t >= next {
                samples.push(take_sample(car, t, variant.brake_scale, variant.steer_scale, control, pose));
                next += 0.01;
                if t >= 5. {
                    break;
                }
            }
            control
        } else {
            let sense = PadSense { pose, gear: drive.gear, engine: drive.engine_speed };
            let c = pad.control_dt(step, dt, drive.rev_limit, &sense);
            if pad.since().is_some() {
                start = Some(step + 1);
            }
            CarControl {
                throttle: pedal(c.throttle),
                brake: pedal(c.brake),
                flags: c.flags,
                steering: c.steering,
                ..Default::default()
            }
        };
        car.step(dt, &control, world);
    }
    samples
}

/// A held pedal at a held steer (positive steer is left, as the paper's) from the pad approach at
/// `kmh`, 2 s long: the brake-in-turn pedal sweep's schedule (which wheel locks first, and how much
/// path the car makes, against pedal). `brake_scale`/`steer_scale` in the samples carry pedal/steer.
pub fn run_fixed(
    car: &mut dyn CarPhysics,
    world: &mut dyn WorldQuery,
    dt: f32,
    kmh: f32,
    pedal_op: f32,
    steer: f32,
) -> Vec<Sample> {
    let mut pad = Pad::new(format!("ramp-steer,{kmh},0.015").parse().unwrap());
    let mut samples = Vec::new();
    let mut start = None;
    let mut next = 0.0f32;
    for step in (100_000u32..).take((45. / dt) as usize) {
        let drive = car.drive();
        let pose = cg_pose(car);
        let control = if let Some(first) = start {
            let t = (step - first) as f32 * dt;
            let control = CarControl { steering: -steer, brake: pedal(pedal_op), ..Default::default() };
            if t >= next {
                samples.push(take_sample(car, t, pedal_op, steer, control, pose));
                next += 0.01;
                if t >= 2. {
                    break;
                }
            }
            control
        } else {
            let sense = PadSense { pose, gear: drive.gear, engine: drive.engine_speed };
            let c = pad.control_dt(step, dt, drive.rev_limit, &sense);
            if pad.since().is_some() {
                start = Some(step + 1);
            }
            CarControl {
                throttle: pedal(c.throttle),
                brake: pedal(c.brake),
                flags: c.flags,
                steering: c.steering,
                ..Default::default()
            }
        };
        car.step(dt, &control, world);
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;
    use rerbr_car_contract::{CarPose, WheelPose};

    #[test]
    fn release_then_countersteer() {
        assert_eq!(scales().count(), 9);
        let apex = controls(3.45, 0.5, 1.);
        assert_eq!(apex.brake, pedal(0.17));
        assert_eq!(apex.steering, -0.82);
        let exit = controls(4.6, 1., 1.);
        assert_eq!(exit.brake, 0.);
        assert!(exit.throttle > 0.4 && exit.steering > 0.34);
    }

    fn wheel(anchor: [f32; 3], axle: [f32; 3], fx: f32, fy: f32) -> WheelRead {
        WheelRead {
            pose: WheelPose { anchor, orientation: [0.; 4], axle, hub_offset: 0., roll: 0., strut_travel: 0. },
            spin: 0.,
            rim_speed: 0.,
            load: 3000.,
            longitudinal_slip: 0.,
            lateral_slip: 0.,
            surface: None,
            on_ground: true,
            lateral_force: fy,
            longitudinal_force: fx,
            aligning_moment: 0.,
            contact_forward_speed: 0.,
        }
    }

    #[test]
    fn yaw_moments_put_front_lateral_into_a_left_turn() {
        // CG at the origin, fronts 1.3 m ahead (-Y), rears 1.2 m behind: 1 kN left at each front
        // wheel yaws left (+2600), at each rear wheel right (-2400); unsteered braking (fx) does not yaw.
        let wheels = [
            wheel([-0.75, -1.3, 0.3], [1., 0., 0.], -500., 1000.),
            wheel([0.75, -1.3, 0.3], [-1., 0., 0.], -500., 1000.),
            wheel([-0.75, 1.2, 0.3], [1., 0., 0.], -500., 1000.),
            wheel([0.75, 1.2, 0.3], [-1., 0., 0.], -500., 1000.),
        ];
        let (moments, steer) = yaw_moments(&wheels, [0.; 3]);
        assert_eq!(moments, [2600., 0., -2400., 0., 0.]);
        assert!(steer.iter().all(|s| s.abs() < 1e-4));
        // A left-steered front wheel (axle turned left) reads positive steer on both sides.
        let turned = [30f32.to_radians().sin(), 30f32.to_radians().cos(), 0.];
        let wheels = [
            wheel([-0.75, -1.3, 0.3], [turned[1], turned[0], 0.], 0., 0.),
            wheel([0.75, -1.3, 0.3], [-turned[1], -turned[0], 0.], 0., 0.),
            wheels[2],
            wheels[3],
        ];
        let (_, steer) = yaw_moments(&wheels, [0.; 3]);
        assert!((steer[0] - 30.).abs() < 0.01 && (steer[1] - 30.).abs() < 0.01, "{steer:?}");
    }

    #[test]
    fn paper_speed_reads_the_figure() {
        assert!((paper_speed(1.05) - 79.).abs() < 0.01);
        assert!((paper_speed(3.5) - 32.).abs() < 0.01);
        assert!((paper_speed(9.) - 19.).abs() < 0.01);
    }

    #[test]
    fn dummy_pose_keeps_slip_helper_alive() {
        let pose = CarPose { position: [0.; 3], orientation: [0., 0., 0., 1.], velocity: [0., -10., 0.] };
        assert_eq!(slip_deg(pose, [0.; 3], [0.; 3], pose.forward()), Some(0.));
    }
}
