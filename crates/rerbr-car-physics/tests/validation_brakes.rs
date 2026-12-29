//! Validation of the brakes' heat and fade (`notes/physical-car-validation.md`, experiment B1): a series of stops
//! from 100 km/h with 30 s between, the pedal held where no wheel locks, the discs heating and the pad fading
//! along the published curve (`rerbr_car_physics::brakes`: the rally pads' charts, Limpert's convection).

use crate::validation_support;
use validation_support::*;

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};

/// One stop from 100 km/h at `pedal`: the distance, m, and the car's peak speed lost.
fn stop(car: &mut rerbr_car_physics::Car, pedal: f32) -> f32 {
    let mut pose = placed_pose(car);
    pose.velocity = [0.0, -100.0 / 3.6, 0.0];
    car.place(pose);
    // The wheels roll up to the ground speed first.
    for _ in 0..(1.5 / DT) as usize {
        car.step(DT, &CarControl { clutch: 1.0, ..Default::default() }, &mut FlatPlane);
    }
    let mut d = 0.0;
    while car.pose().speed() > 0.3 {
        car.step(DT, &CarControl { brake: pedal, clutch: 1.0, ..Default::default() }, &mut FlatPlane);
        d += car.pose().speed() * DT;
    }
    d
}

/// B1: ten stops, 30 s apart (standing in the gap, the least cooling): the distance of each, the discs' peak
/// temperature, the cold first stop and the flat window after it.
#[test]
fn b1_repeated_stops_heat_the_discs_and_the_cold_first_stop_is_longer() {
    if no_car() {
        return;
    }
    let mut car = golf();
    rest(&mut car, 2.0);
    let pedal = std::env::var("B1_PEDAL").ok().and_then(|s| s.parse().ok()).unwrap_or(0.5);
    let mut dist = Vec::new();
    let mut peak = 0.0f32;
    for k in 0..10 {
        dist.push(stop(&mut car, pedal));
        let t = car.disc_temperatures();
        peak = peak.max(t[0]);
        eprintln!("B1 stop {k}: {:.1} m, discs {t:?}", dist[k]);
        for _ in 0..(30.0 / DT) as usize {
            car.step(DT, &CarControl { brake: 0.0, clutch: 1.0, ..Default::default() }, &mut FlatPlane);
        }
    }
    let (cold, warm) = (dist[0] / dist[9] - 1.0, dist[9] / dist[5] - 1.0);
    eprintln!(
        "B1 first {:.1} m, last {:.1} m, cold +{:.1} %, peak front disc {peak:.0} C",
        dist[0],
        dist[9],
        cold * 100.0
    );
    assert!(peak > 450.0, "ten stops heat the discs: {peak}");
    // The first stop is on the pad's cold side (0.90 at 150 C, 1.0 from 250: Ferodo and Pagid rally charts): longer by
    // a few per cent, never by the 35 % a flat-zero cold curve would give.
    assert!((0.02..0.12).contains(&cold), "the cold first stop lengthens by the pad's cold loss: {cold}");
    // Inside the working window (to 700 C) the stop no longer changes.
    assert!(warm.abs() < 0.01, "no fade inside the window: {warm}");
}

/// B2: a mountain descent, 30 stops 6 s apart: past the pad's working window (650 C) the stop lengthens by about the
/// curve's loss at the front discs' temperature (a torque-limited stop: the distance goes as one over the friction
/// share, the rear's share and the drag moving it a little).
#[test]
fn b2_a_long_descent_fades_the_pad_by_the_curve() {
    if no_car() {
        return;
    }
    let mut car = golf();
    rest(&mut car, 2.0);
    let first = stop(&mut car, 0.5);
    let mut last = first;
    for _ in 0..30 {
        for _ in 0..(6.0 / DT) as usize {
            car.step(DT, &CarControl { clutch: 1.0, ..Default::default() }, &mut FlatPlane);
        }
        last = stop(&mut car, 0.5);
    }
    let t = car.disc_temperatures();
    let share = |c: f32| rerbr_car_physics::brakes::pad_mu_scale(c);
    eprintln!("B2 first {first:.1} m, last {last:.1} m, +{:.1} %, discs {t:?}", (last / first - 1.0) * 100.0);
    assert!(t[0] > 700.0, "the front discs pass the window: {}", t[0]);
    // The fronts take most of the braking: the distance ratio lies between the rear's and the front's loss.
    let (lo, hi) = (1.0 / share(t[2].min(t[0])).min(1.0), 1.0 / share(t[0].max(t[2])));
    let ratio = last / first;
    assert!(ratio > 1.0 + 0.5 * (lo - 1.0).max(0.0) && ratio < hi * 1.08, "ratio {ratio} against {lo}..{hi}");
}
