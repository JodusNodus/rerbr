//! Validation of the steering torque (`notes/physical-car-validation.md`, experiment K2): the front tyres' force about
//! each wheel's own steering line, the force feedback's source (`Car::steering`). Weight centring against the virtual
//! work of the load (independent of the axis and lever code), the scrub radius's pull under split-grip braking, and the
//! pneumatic trail's collapse past the peak slip.

mod validation_support;
use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;
use validation_support::*;

/// The Golf spec with its front a plain table (no hardpoints) and the stated steering axis.
fn straight_spec(caster: f64, kingpin: f64, scrub: f64) -> rbr_car_spec::car::Car {
    let mut spec = golf_resolved();
    for s in &mut spec.suspension[..2] {
        s.lower_arm_pivot = None;
    }
    let g = &mut spec.axle_geometry[0];
    (g.caster, g.kingpin_inclination, g.scrub_radius) = (Some(caster), Some(kingpin), Some(scrub));
    spec
}

fn build_plain(spec: &rbr_car_spec::car::Car) -> Car {
    rerbr_car_physics::build_with(
        spec,
        rerbr_car_physics::BuildOptions { variant: None, setup: None, ..Default::default() },
    )
    .expect("builds")
}

fn per_turn(spec: &rbr_car_spec::car::Car) -> f32 {
    spec.steering.rack_travel_per_turn.unwrap().abs() as f32
}

/// Steers the standing car to `rack` metres of rack, settled; the control for it.
fn stand_steered(car: &mut Car, rack: f32) -> f32 {
    rest(car, 1.0);
    let full = {
        car.step(DT, &CarControl { steering: 0.1, ..Default::default() }, &mut FlatPlane);
        car.steering().rack / 0.1
    };
    let control = rack / full;
    for _ in 0..40 {
        car.step(DT, &CarControl { steering: control, ..Default::default() }, &mut FlatPlane);
    }
    control
}

/// The steering moment's patch (`car::steer_patch`): the thin disc's lowest point, the centre less the radius along the
/// ground's vertical projected into the wheel plane (a cambered wheel's is a few millimetres off the point under the
/// centre; the body's sphere contact is not what the steering moment uses).
fn disc_patch(pose: &rerbr_car_physics::kinematics::Pose, radius: f32) -> glam::Vec3 {
    let s = pose.spin_axis;
    let down = (glam::Vec3::Z - s * s.z).normalize();
    pose.centre - down * radius
}

/// The torque the virtual work of the front loads asks: `per_turn * sum(N_i * d z_i / d rack)`, the disc's lowest
/// point's rise over the rack at the wheel's travel (the lowest point is the envelope of the rim's points, so its
/// height's derivative is the work of the load on the material point at the patch).
fn weight_centring(car: &Car, per_turn: f32, rack: f32) -> f32 {
    let wheels = car.wheels();
    let h = 1e-4;
    per_turn
        * (0..2)
            .map(|i| {
                let k = car.kinematics(i);
                let q = wheels[i].pose.strut_travel;
                let radius = car.corner(i).radius;
                let dz =
                    (disc_patch(&k.at(q, rack + h), radius).z - disc_patch(&k.at(q, rack - h), radius).z) / (2.0 * h);
                wheels[i].load * dz
            })
            .sum::<f32>()
}

/// The rack table's node spacing, m: `1.05 * full lock / 8`.
fn node_spacing(spec: &rbr_car_spec::car::Car) -> f32 {
    1.05 * spec.steering.rack_travel_at_full_lock().unwrap().abs() as f32 / 8.0
}

/// The table interpolates the wheel's path linearly in the rack between its nodes, and the load's lever is a few
/// millimetres, so the figure is read at nodes (`node` of them from the centre), where the path is the linkage's own.
fn weight_centring_case(name: &str, car: &mut Car, spec: &rbr_car_spec::car::Car, node: f32) {
    let per_turn = per_turn(spec);
    let rack = node * node_spacing(spec);
    eprintln!("{name}: rack {:.1} mm, wheel {:.0} deg", rack * 1e3, rack / per_turn * 360.0);
    let mut got = [0.0f32; 2];
    for (k, sign) in [1.0f32, -1.0].into_iter().enumerate() {
        stand_steered(car, sign * rack);
        let theory = weight_centring(car, per_turn, sign * rack);
        // The load's own part: the tyres twisted on the spot pull at the column too as the car creeps.
        got[k] = car.steer_parts().iter().map(|p| p[3]).sum();
        eprintln!("{name}: wheel 90 deg {}: torque {:.4}, virtual work {theory:.4}", ["right", "left"][k], got[k]);
        assert!((got[k] - theory).abs() <= 0.06 * theory.abs() + 1e-3, "{name}: {} against {theory}", got[k]);
        // Centring: a right lock needs the wheel pulled back left, a negative torque (positive acts to steer right).
        assert!(got[k] * sign < 0.0, "{name}: the weight must return the wheel");
    }
    assert!((got[0] + got[1]).abs() < 0.05 * got[0].abs(), "{name}: not symmetric {got:?}");
}

/// K2a: the Golf (its strut points' steering line) and the plain table with stated caster and KPI: the load's moment
/// about the steering line is the centre's rise over the rack times the load.
#[test]
fn k2a_the_weight_centres_the_steering_by_the_virtual_work() {
    if no_car() {
        return;
    }
    let plain = straight_spec(0.02618, 0.21642, 0.005);
    for node in [1.0, 2.0] {
        weight_centring_case("golf strut", &mut golf(), &golf_spec(), node);
        weight_centring_case("golf plain table", &mut build_plain(&plain), &plain, node);
    }
}

fn kin_gain(car: &Car) -> f32 {
    car.kinematics(0).steer_gain_at(car.steering().rack)
}

/// A flat plane whose right half (x < 0, the car faces -y) has `mu` grip.
struct SplitMu(f32);

impl WorldQuery for SplitMu {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let mut hit = FlatPlane.ground(from, dir, len)?;
        if hit.point[0] < 0.0 {
            hit.surface_tags = [7, 7];
        }
        Some(hit)
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        let mut s = FlatPlane.surface(tag);
        if tag == 7 {
            s.friction_static *= self.0;
            s.friction_kinetic *= self.0;
        }
        s
    }
}

/// K2b: braking in a straight line on split grip: the pull is each front wheel's longitudinal force times the scrub
/// radius (a variant with a 100 mm scrub, no caster and no KPI, so the other levers vanish).
#[test]
fn k2b_braking_pulls_by_the_longitudinal_force_times_the_scrub_radius() {
    if no_car() {
        return;
    }
    let scrub = 0.10f32;
    let spec = straight_spec(0.0, 0.0, f64::from(scrub));
    let mut car = build_plain(&spec);
    let mut world = SplitMu(0.4);
    rest(&mut car, 1.0);
    let mut pose = placed_pose(&car);
    pose.velocity = pose.forward().map(|f| 20.0 * f);
    car.place(pose);
    // The wheels spin up to the road's speed first.
    for _ in 0..150 {
        car.step(DT, &CarControl::default(), &mut world);
    }
    let mut checked = 0;
    for step in 0..45 {
        car.step(DT, &CarControl { brake: 0.5, ..Default::default() }, &mut world);
        let w = car.wheels();
        if step % 10 == 0 {
            eprintln!(
                "K2b step {step}: Fx L {:.0} R {:.0} spin {:.1}",
                w[0].longitudinal_force, w[1].longitudinal_force, w[0].spin
            );
        }
        if step < 15 {
            continue;
        }
        let gain = kin_gain(&car) * per_turn(&spec);
        // The vertical axis: a force at the patch's offset `(x, y)` from it has the moment `x Fy - y Fx` (left wheel
        // counter-clockwise positive), plus the tyre's aligning moment. The offset is the table's, the patch the disc's
        // lowest point (the Golf's static camber shifts it a few millimetres inboard of the stated scrub radius).
        let moment: f32 = (0..2)
            .map(|i| {
                let pose = car.kinematics(i).at(w[i].pose.strut_travel, 0.0);
                let patch = disc_patch(&pose, car.corner(i).radius);
                let (x, y) = (patch.x - pose.steer_point.x, patch.y - pose.steer_point.y);
                x * w[i].lateral_force - y * w[i].longitudinal_force + w[i].aligning_moment
            })
            .sum();
        let theory = -moment * gain;
        let got = car.steering().steering_torque;
        if step % 10 == 0 {
            eprintln!(
                "K2b step {step}: Fx L {:.0} R {:.0}, torque {got:.3}, theory {theory:.3}",
                w[0].longitudinal_force, w[1].longitudinal_force
            );
        }
        assert!((got - theory).abs() < 0.05 * theory.abs() + 0.05, "{got} against {theory}");
        assert!(
            (w[0].longitudinal_force - w[1].longitudinal_force).abs() > 500.0,
            "the grip is split: {} {}",
            w[0].longitudinal_force,
            w[1].longitudinal_force
        );
        checked += 1;
    }
    assert!(checked > 25);
}

/// K2c: a ramped steering at speed: the torque rises with slip to a peak and has fallen to under half of it at two and
/// a half times the peak's slip (the pneumatic trail's collapse at the grip limit). Printed against the force the
/// fixed 25 mm trail on the body-up moment gave (the previous source).
#[test]
fn k2c_the_torque_falls_past_the_peak_slip() {
    if no_car() {
        return;
    }
    let spec = golf_spec();
    let old_gain = per_turn(&spec) / rerbr_car_physics::defaults::STEERING_ARM;
    let mut car = golf();
    rest(&mut car, 1.0);
    let mut pose = placed_pose(&car);
    pose.velocity = pose.forward().map(|f| 18.0 * f);
    car.place(pose);
    // The wheels spin up to the road's speed first.
    for _ in 0..150 {
        car.step(DT, &CarControl { throttle: 0.15, ..Default::default() }, &mut FlatPlane);
    }
    let (mut peak, mut peak_slip, mut old_peak) = (0.0f32, 0.0f32, 0.0f32);
    for step in 0..900 {
        let steering = (step as f32 * 0.0012).min(1.0);
        car.step(DT, &CarControl { steering, throttle: 0.15, ..Default::default() }, &mut FlatPlane);
        let w = car.wheels();
        let slip = (w[0].lateral_slip.abs() + w[1].lateral_slip.abs()) / 2.0;
        let t = car.steering().steering_torque.abs();
        let old = old_gain * (0..2).map(|i| w[i].aligning_moment - 0.025 * w[i].lateral_force).sum::<f32>().abs();
        if t > peak {
            (peak, peak_slip, old_peak) = (t, slip, old);
        }
        if step % 60 == 0 {
            eprintln!("K2c step {step}: slip {:.1} deg, torque {t:.2} (before {old:.2})", slip.to_degrees());
        }
        if slip > 2.5 * peak_slip && peak_slip > 0.0 {
            eprintln!(
                "K2c peak {peak:.2} at {:.1} deg (before {old_peak:.2}, ratio {:.2}); at {:.1} deg {t:.2} (before {old:.2})",
                peak_slip.to_degrees(),
                peak / old_peak,
                slip.to_degrees()
            );
            assert!(t < 0.5 * peak, "the torque must fall past the peak: {t} against {peak}");
            return;
        }
    }
    panic!("the ramp did not carry the slip past two and a half times the peak's ({peak_slip})");
}

/// Only the last step moves on the map. A translated corner must keep the millimetre-scale
/// steering levers even where the body's world positions round to a millimetre.
#[test]
fn steering_keeps_its_levers_far_from_the_origin() {
    if no_car() {
        return;
    }
    let corner = |distance| {
        let mut car = golf();
        let mut pose = placed_pose(&car);
        pose.velocity = pose.forward().map(|v| 18.0 * v);
        car.place(pose);
        for i in 0..300 {
            let steering = (i as f32 - 150.0).max(0.0) * 0.0012;
            car.step(DT, &CarControl { steering, ..Default::default() }, &mut FlatPlane);
        }
        car.displace([distance, distance, 0.0], [0.0; 3]);
        car.step(DT, &CarControl { steering: 0.18, ..Default::default() }, &mut FlatPlane);
        let wheels = car.wheels();
        for (i, gain) in car.steer_load_gains().into_iter().enumerate() {
            assert_ne!(gain, 0.0);
            assert_eq!(gain * wheels[i].load, car.steer_parts()[i][3]);
        }
        car.steering().steering_torque
    };
    let near = corner(0.0);
    let far = corner(10_000.0);
    assert!(near < -10.0 && (near - far).abs() < 0.02, "{near} vs {far}");
}

/// Compare the linkage against the change in spindle azimuth in a plane normal
/// to the steering line. The strut's ratio changes as the suspension compresses.
#[test]
fn the_strut_ratio_follows_suspension_travel() {
    if no_car() {
        return;
    }
    let car = golf();
    let kin = car.kinematics(1);
    let rack = 0.055;
    for q in [-0.04, 0.08] {
        let axis = kin.at(q, rack).steer_axis;
        let x = axis.cross(glam::Vec3::X).normalize();
        let y = axis.cross(x);
        let angle = |s| {
            let spindle = kin.at(q, s).spin_axis;
            spindle.dot(y).atan2(spindle.dot(x))
        };
        let h = 0.0001;
        let expected = (angle(rack - h) - angle(rack + h)) / (2.0 * h);
        let got = kin.steer_gain_at_travel(q, rack);
        assert!((got - expected).abs() < 0.01, "{q}: {got} vs {expected}");
    }
}
