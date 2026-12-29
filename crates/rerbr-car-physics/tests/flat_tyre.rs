//! A cut tyre on the physical car (`notes/physical-damage.md`, phase 4): it leaks, the wheel sits lower and rolls on the
//! rim's radius, and the car stays a car.

use rbr_car_spec::car::Car as SpecCar;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::FlatPlane;
use rerbr_car_physics::Car;

use crate::common;

const DT: f32 = 1.0 / 720.0;
const FREE: CarControl =
    CarControl { throttle: 0.0, brake: 0.0, handbrake: 0.0, clutch: 0.0, steering: 0.0, flags: 0, gear: None, aux: 0 };

fn build(spec: &SpecCar) -> Car {
    // The catalogue's tyre of kind 0 on its rim, as the game's cars have.
    let tyres =
        rerbr_car_physics::catalogue::boxes(&rerbr_car_physics::catalogue::sized(spec, 0, "tarmac", None).unwrap());
    rerbr_car_physics::build_with(
        spec,
        rerbr_car_physics::BuildOptions { tyres, engine: "curve".into(), ..Default::default() },
    )
    .expect("builds")
}

fn run(car: &mut Car, seconds: f32) {
    for _ in 0..(seconds / DT).round() as usize {
        car.step(DT, &FREE, &mut FlatPlane);
    }
}

#[test]
fn a_whole_car_reports_no_pinch_and_no_leak_and_a_cut_tyre_sinks_to_its_rim() {
    let mut car = build(&common::synthetic());
    car.settle(DT, &mut FlatPlane, 1.5);
    run(&mut car, 1.0);
    assert_eq!((car.tyre_pinch(), car.tyre_deflation(), car.tyre_leaking()), ([0.0; 4], [0.0; 4], [false; 4]));
    let height = |car: &Car| car.pose().position[2];
    let whole_height = height(&car);
    let whole_radius = car.rolling_radius(0);
    assert!(car.rim_reads().iter().all(|r| r.load == 0.0), "a whole tyre's rim carries nothing");

    // The front left is cut: it leaks over seconds and the others do not.
    car.puncture_tyre(0, 1.5);
    assert_eq!(car.tyre_leaking(), [true, false, false, false]);
    run(&mut car, 10.0);
    let half = car.tyre_deflation();
    assert!(half[0] > 0.2 && half[0] < 0.95 && half[1..] == [0.0; 3], "{half:?}");
    run(&mut car, 60.0);
    let flat = car.tyre_deflation();
    assert!(flat[0] > 0.97 && flat[1..] == [0.0; 3], "{flat:?}");
    // Its corner stands lower (the wheel still rolls the belt's length), the car is on its wheels and still.
    let share = car.rolling_radius(0) / whole_radius;
    assert!(share < 0.985 && share > 0.975, "{share}");
    assert_eq!(car.rolling_radius(1), car.rolling_radius(1).max(whole_radius - 1e-6));
    let tilt = car.pose().rotate([0.0, 0.0, 1.0])[2].acos().to_degrees();
    assert!(tilt > 0.3 && tilt < 8.0 && height(&car) < whole_height + 0.01, "tilt {tilt}");
    assert!(car.pose().velocity.iter().all(|v| v.abs() < 0.2));

    // A tyre set deflated starts low and leaks on; set back to 0 it is whole.
    let mut other = build(&common::synthetic());
    other.set_tyre_deflation([0.0, 0.6, 0.0, 0.0]);
    assert!((other.tyre_deflation()[1] - 0.6).abs() < 1e-6 && other.tyre_leaking()[1]);
    other.set_tyre_deflation([0.0; 4]);
    assert_eq!(other.tyre_leaking(), [false; 4]);
}

/// A flat tyre's rim carries load once the corner's weight squeezes the tyre to the crushed layer (the sparks' source,
/// `CarPhysics`'s presentation read [`Car::rim_reads`]): a light corner sags on its sidewall (the rim carries nothing), a
/// heavy one rides on the rim's edge, with the contact on the ground; the whole tyres' rims read 0 on both.
#[test]
fn a_flat_tyre_under_a_heavy_corner_runs_on_its_rim() {
    let rim = |mass: f64| {
        let mut spec = common::synthetic();
        spec.mass = Some(mass);
        let mut car = build(&spec);
        car.settle(DT, &mut FlatPlane, 1.5);
        car.puncture_tyre(0, 1.5);
        run(&mut car, 70.0);
        assert!(car.tyre_deflation()[0] > 0.97);
        (car.rim_reads(), car.wheels()[0].load)
    };
    let (light, _) = rim(700.0);
    assert_eq!(light[0].load, 0.0, "a 0.7 t car's flat corner sags on its sidewall");
    let (heavy, wheel_load) = rim(1200.0);
    assert!(heavy[0].load > 0.0 && heavy[0].load <= wheel_load, "{} of {wheel_load}", heavy[0].load);
    assert!(heavy[0].point[2].abs() < 0.05, "the contact is on the ground: {:?}", heavy[0].point);
    assert!(heavy[1..].iter().all(|r| r.load == 0.0), "the whole tyres' rims carry nothing: {heavy:?}");
}
