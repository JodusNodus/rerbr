//! The handbrake on the physical car: at 60 km/h on a flat plane the full handbrake locks the rear wheels and the
//! fronts keep rolling (a rally hydraulic handbrake does, in gear or out), and a steered car yaws. On the Golf (which
//! states no handbrake torque: the build's multiple of the rear service brakes) and, where `RBR_CAR_PACKS` or
//! `RBR_RSF` name the installed packs, on the pack cars (rear, front and all-wheel drive) (which state it: NGP's pressure).

use crate::validation_support;
use validation_support::*;

use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;

fn run(car: &mut Car, seconds: f32, control: CarControl) {
    for _ in 0..(seconds / DT) as usize {
        car.step(DT, &control, &mut FlatPlane);
    }
}

fn spins(car: &Car) -> [f32; 4] {
    let w = car.wheels();
    std::array::from_fn(|i| w[i].spin)
}

/// The car rolling at 60 km/h with its wheels up to speed: in second with the clutch up, or in neutral.
fn rolling(car: &mut Car, in_gear: bool) {
    rest(car, 2.0);
    let mut pose = placed_pose(car);
    pose.velocity = [0.0, -60.0 / 3.6, 0.0];
    car.place(pose);
    if in_gear {
        run(car, DT, CarControl { flags: 0x04, gear: Some(2), ..Default::default() });
    } else {
        run(car, DT, CarControl { flags: 0x04, gear: Some(0), ..Default::default() });
    }
    run(car, 1.5, CarControl::default());
}

/// A full pull for half a second from 60 km/h: the rears lock (a tenth of their spin or less), the fronts roll on;
/// steered after it the car yaws. The yaw rate peak is returned.
fn pull(name: &str, mut car: Car, in_gear: bool) -> f32 {
    rolling(&mut car, in_gear);
    let before = spins(&car);
    let hand = CarControl { handbrake: 1.0, ..Default::default() };
    run(&mut car, 0.5, hand);
    let after = spins(&car);
    eprintln!("{name} gear {in_gear}: spins {before:?} -> {after:?}, {:.0} km/h", car.pose().speed() * 3.6);
    for w in [2, 3] {
        assert!(after[w].abs() < 0.1 * before[w], "{name} gear {in_gear}: rear {w} does not lock: {after:?}");
    }
    assert!(after[0] > 0.6 * before[0] && after[1] > 0.6 * before[1], "{name}: fronts stop: {after:?}");
    let mut yaw = 0.0f32;
    for _ in 0..(1.0 / DT) as usize {
        car.step(DT, &CarControl { steering: 0.3, ..hand }, &mut FlatPlane);
        yaw = yaw.max(car.body().angular_velocity[2].abs());
    }
    eprintln!("{name} gear {in_gear}: peak yaw rate {yaw:.2} rad/s");
    yaw
}

#[test]
fn the_golf_handbrake_locks_the_rears_out_of_gear() {
    if no_car() {
        return;
    }
    assert!(pull("Golf", golf(), false) > 0.3);
}

#[test]
fn the_golf_handbrake_locks_the_rears_in_gear() {
    if no_car() {
        return;
    }
    assert!(pull("Golf", golf(), true) > 0.3);
}

/// A light pull slows the car as much whatever a setup does to the pedal's balance: the lever has its own cylinder.
#[test]
fn the_brake_balance_does_not_move_the_handbrake() {
    if no_car() {
        return;
    }
    let lost = |front_share: f64| {
        let mut spec = golf_spec();
        let setup = spec.setups.get_mut("default-tarmac").expect("the car has one");
        setup.patch.insert("brakes.front_share".into(), front_share.into());
        let mut car = rerbr_car_physics::build(&spec).expect("builds");
        rolling(&mut car, false);
        let before = car.pose().speed();
        run(&mut car, 1.0, CarControl { handbrake: 0.1, ..Default::default() });
        before - car.pose().speed()
    };
    let (rear, front) = (lost(0.6), lost(0.9));
    eprintln!("speed lost in 1 s: {rear:.3} m/s at 60 % front, {front:.3} at 90 %");
    assert!(rear > 0.5 && (rear - front).abs() < 0.01 * rear, "{rear} and {front} m/s");
}

/// The installed packs by folder name.
fn pack(name: &str) -> Option<SpecCar> {
    let mut roots = Vec::new();
    if let Some(v) = std::env::var_os("RBR_CAR_PACKS") {
        roots.extend(std::env::split_paths(&v));
    }
    if let Some(rsf) = std::env::var_os("RBR_RSF") {
        roots.push(std::path::PathBuf::from(rsf).join("rsfdata/cars"));
    }
    let path = roots.into_iter().map(|r| r.join(name)).find(|p| p.is_dir())?;
    let files = rbr_ngp_car::read_dir(&path).ok()?;
    Some(rbr_ngp_car::import(name, &files).ok()?.car)
}

#[test]
fn the_pack_cars_state_a_handbrake_and_it_locks_their_rears() {
    // The Lancer is all-wheel drive: its centre diff opens at the handbrake (`CenterDiffHandbrakeRelease`).
    for name in ["Porsche_911_SC_RS_GrpB_ngp6", "Fiat_131_Abarth_Grp4_ngp6", "Mitsubishi_Lancer_Evo_II_GrpA_ngp6"] {
        let Some(spec) = pack(name) else {
            eprintln!("{name}: pack not installed, skipped");
            continue;
        };
        assert!(spec.brakes.handbrake_torque.is_some_and(|t| t > 0.0), "{name}: the import states no handbrake");
        for in_gear in [false, true] {
            let car = rerbr_car_physics::build(&spec).expect("builds");
            pull(name, car, in_gear);
        }
    }
}
