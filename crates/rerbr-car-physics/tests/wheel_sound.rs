//! What the sound hears of the wheels ([`Car::wheel_sounds`]) on the synthetic car on the flat plane: rolling is no
//! slide, a locked braking slides every patch, the surface and the contact are the plane's.

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane, STEP};
use rerbr_car_physics::{Car, WheelSound};

use crate::common;

/// The car placed at `speed` m/s along its forward axis (body -Y) and stepped `seconds` under `control`.
fn run(car: &mut Car, world: &mut FlatPlane, seconds: f32, control: &CarControl) {
    for _ in 0..(seconds / STEP).round() as usize {
        car.step(STEP, control, world);
    }
}

fn at_speed(speed: f32) -> (Car, FlatPlane) {
    let mut car = common::build("curve");
    let mut world = FlatPlane;
    car.settle(STEP, &mut world, 2.0);
    let mut pose = placed_pose(&car);
    pose.velocity = [0.0, -speed, 0.0];
    car.place(pose);
    (car, world)
}

#[test]
fn rolling_is_no_slide_and_locked_braking_slides_every_patch() {
    let (mut car, mut world) = at_speed(20.0);
    // Free rolling in neutral: the wheels catch up with the ground, nothing slides.
    run(&mut car, &mut world, 1.5, &CarControl::default());
    let rolling: [WheelSound; 4] = car.wheel_sounds();
    for (k, w) in rolling.iter().enumerate() {
        assert!(w.slide < 0.5, "wheel {k} rolling slides {}", w.slide);
        assert!(w.ground_speed > 15.0, "wheel {k} ground speed {}", w.ground_speed);
        assert!(w.spin_slip < 5.0, "wheel {k} spin slip {}", w.spin_slip);
        assert_eq!(w.tags, [rerbr_car_contract::worlds::Flat::TARMAC.tag; 2]);
        assert!(w.strut_velocity.abs() < 1.0);
    }
    // The discs start at a liaison's temperature and the pad holds less there (`brakes::pad_mu_scale`): hard stops from
    // speed bring them to their working range first (250 C: the pad's full share, the front discs), the car put back at speed each time.
    for _ in 0..4 {
        run(&mut car, &mut world, 1.5, &CarControl { brake: 0.8, ..CarControl::default() });
        let mut pose = placed_pose(&car);
        pose.velocity = [0.0, -20.0, 0.0];
        car.place(pose);
        // Placement resets wheel spin. Let the road spin the wheels up before the next stop.
        run(&mut car, &mut world, 1.5, &CarControl::default());
    }
    assert!(car.disc_temperatures()[0] > 250.0, "{:?}", car.disc_temperatures());
    // Brakes and handbrake on: the wheels lock, the patches slide whole and the spin is far from the ground's.
    let lock = CarControl { brake: 1.0, handbrake: 1.0, ..CarControl::default() };
    run(&mut car, &mut world, 0.5, &lock);
    for (k, (w, read)) in car.wheel_sounds().iter().zip(car.wheels()).enumerate() {
        assert_eq!(read.spin, 0.0, "wheel {k} did not lock");
        assert!(read.on_ground && read.load > 0.0);
        assert!(w.slide >= 1.0, "wheel {k} locked slides {}", w.slide);
        assert!(w.spin_slip > 20.0, "wheel {k} locked spin slip {}", w.spin_slip);
    }
}
