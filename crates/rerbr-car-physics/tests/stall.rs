//! The stall rule on the synthetic car (`tests/common`), bare (no aids): the engine dies when the clutch drags it under
//! 0.4 of idle ([`rerbr_car_physics::defaults::STALL_SPEED_FRACTION`]), stays dead under any throttle, and starts again
//! only while it is free of the wheels (the clutch pedal pressed, or neutral).

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::FlatPlane;
use rerbr_car_physics::Car;

mod common;

/// The live game's step, 1/720 s.
const DT: f32 = 1.0 / 720.0;
const RPM: f32 = 30.0 / std::f32::consts::PI;

struct Rig {
    car: Car,
    world: FlatPlane,
}

impl Rig {
    fn new(engine: &str) -> Rig {
        let mut car = common::build(engine);
        let mut world = FlatPlane;
        car.settle(DT, &mut world, 2.0);
        Rig { car, world }
    }

    fn run(&mut self, seconds: f32, control: CarControl) {
        for _ in 0..(seconds / DT).round() as usize {
            self.car.step(DT, &control, &mut self.world);
        }
    }

    fn engine(&self) -> f32 {
        self.car.drive().engine_speed
    }

    fn kmh(&self) -> f32 {
        self.car.pose().speed() * 3.6
    }

    /// First gear in, by a press of the gear key.
    fn first(&mut self) {
        self.run(DT, CarControl { flags: 0x01, ..Default::default() });
        self.run(0.5, CarControl::default());
        assert_eq!(self.car.drive().gear, 1, "first is in");
    }
}

const HOLD: CarControl =
    CarControl { throttle: 0.0, brake: 1.0, handbrake: 1.0, clutch: 0.0, steering: 0.0, flags: 0, gear: None, aux: 0 };
const FREE: CarControl =
    CarControl { throttle: 0.0, brake: 0.0, handbrake: 0.0, clutch: 0.0, steering: 0.0, flags: 0, gear: None, aux: 0 };

fn a_stalled_engine_stays_dead_under_throttle_and_the_clutch_pedal_restarts_it(engine: &str) {
    // First in, the clutch up, the wheels held (the countdown's start hold): the clutch drags the engine down and it
    // dies; with the throttle open it does not run again, nor does it crawl to life from the wheels' creep.
    let mut rig = Rig::new(engine);
    let idle = rig.car.idle_speed();
    rig.first();
    rig.run(1.0, HOLD);
    assert!(rig.engine() < 1.0, "the engine runs against held wheels: {} rad/s", rig.engine());
    rig.run(2.0, CarControl { throttle: 1.0, ..HOLD });
    assert!(rig.engine() < 1.0, "the dead engine ran under throttle: {} rad/s", rig.engine());
    // The brakes off, the throttle still open: a dead engine does not pull the car away either.
    rig.run(1.0, CarControl { throttle: 1.0, ..FREE });
    assert!(rig.kmh() < 1.0, "a dead engine pulled the car to {} km/h", rig.kmh());
    // The pedal pressed, the throttle shut: the engine is free of the wheels, starts and settles at idle.
    rig.run(1.0, CarControl { clutch: 1.0, ..FREE });
    assert!((rig.engine() - idle).abs() < 0.1 * idle, "restarted at {} rpm, idle {}", rig.engine() * RPM, idle * RPM);
}

fn a_stalled_engine_in_neutral_starts_again_at_once(engine: &str) {
    let mut rig = Rig::new(engine);
    let idle = rig.car.idle_speed();
    rig.first();
    rig.run(1.0, HOLD);
    assert!(rig.engine() < 1.0);
    // Neutral frees the engine from the wheels (the shift's gear-out and the neutral is the player's key).
    rig.run(DT, CarControl { flags: 0x02, ..HOLD });
    rig.run(1.0, HOLD);
    assert!((rig.engine() - idle).abs() < 0.1 * idle, "{} rpm", rig.engine() * RPM);
}

/// Every test below on each engine model: the aids and the stall rule are the driveline's, whatever the engine.
macro_rules! on_both_engines {
    ($($name:ident),* $(,)?) => {
        mod curve {
            $(#[test]
            fn $name() {
                super::$name("curve");
            })*
        }
        mod realistic {
            $(#[test]
            fn $name() {
                super::$name("realistic");
            })*
        }
    };
}

on_both_engines!(
    a_stalled_engine_stays_dead_under_throttle_and_the_clutch_pedal_restarts_it,
    a_stalled_engine_in_neutral_starts_again_at_once
);
