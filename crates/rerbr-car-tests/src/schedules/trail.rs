//! Open-loop proxy for Velenis, Tsiotras & Lu (MED 2007), Fig 3. The controls are normalized
//! and the test car and surface are proxies. Keep the whole sensitivity grid for every model.

use super::{cg_pose, pedal, CarControl, CarPhysics, Pad, PadSense, WorldQuery};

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
}

pub fn run(
    car: &mut dyn CarPhysics,
    world: &mut dyn WorldQuery,
    dt: f32,
    brake_scale: f32,
    steer_scale: f32,
) -> Vec<Sample> {
    let mut pad = Pad::new("ramp-steer,77,0.015".parse().unwrap());
    let mut samples = Vec::new();
    let mut start = None;
    let mut next = 1.05;
    for step in (100_000u32..).take((45. / dt) as usize) {
        let drive = car.drive();
        let pose = cg_pose(car);
        let control = if let Some(first) = start {
            let t = 1.05 + (step - first) as f32 * dt;
            let control = controls(t, brake_scale, steer_scale);
            if t >= next {
                let w = car.wheels();
                let rear = std::array::from_fn(|i| (w[2].pose.anchor[i] + w[3].pose.anchor[i]) * 0.5);
                let omega = car.body().angular_velocity;
                let [vx, vy, _] = car.pose().at_point(rear, omega).velocity;
                let f = pose.forward();
                // Rear moving outwards in a left turn is positive in Fig 3d.
                let rear_deg =
                    (vx.hypot(vy) > 3.).then(|| (f[1] * vx - f[0] * vy).atan2(f[0] * vx + f[1] * vy).to_degrees());
                let locked = w
                    .iter()
                    .filter(|w| {
                        w.on_ground
                            && w.contact_forward_speed.abs() > 3.
                            && w.rim_speed.abs() < 0.1 * w.contact_forward_speed.abs()
                    })
                    .count();
                samples.push(Sample {
                    brake_scale,
                    steer_scale,
                    t,
                    control,
                    speed_kmh: pose.speed() * 3.6,
                    rear_deg,
                    yaw_deg_s: omega[2].to_degrees(),
                    locked,
                });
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

#[cfg(test)]
mod tests {
    use super::*;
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
}
