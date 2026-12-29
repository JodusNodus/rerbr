//! The stall rule on the synthetic car (`tests/common`), bare (no aids): the engine dies when the clutch drags it under
//! 0.4 of idle ([`rerbr_car_physics::defaults::STALL_SPEED_FRACTION`]), stays dead under any throttle, and starts again
//! when the wheels turn it over half of idle (a push start, forwards only) or on the player's ignition (the control's aux bit), held as
//! NGP's starter takes it: more than 0.5 s and at most 2.5 s from the ignition last clear.

use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;

use crate::common;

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

/// The ignition held, the rest of the control as `base`.
fn ignition(base: CarControl) -> CarControl {
    CarControl { aux: 1, ..base }
}

/// A stalled rig: first in, the wheels held until the engine dies, then released in neutral's place: the clutch pedal
/// pressed, the brakes on (so the car stays at rest and the engine is free of the wheels).
fn stalled(engine: &str) -> Rig {
    let mut rig = Rig::new(engine);
    rig.first();
    rig.run(1.0, HOLD);
    assert!(rig.engine() < 1.0, "the engine runs against held wheels: {} rad/s", rig.engine());
    rig
}

fn a_stalled_engine_stays_dead_without_the_ignition_under_throttle_and_with_the_clutch_pressed(engine: &str) {
    // First in, the clutch up, the wheels held (the countdown's start hold): the clutch drags the engine down and it
    // dies; with the throttle open it does not run again, nor does it crawl to life from the wheels' creep.
    let mut rig = stalled(engine);
    rig.run(2.0, CarControl { throttle: 1.0, ..HOLD });
    assert!(rig.engine() < 1.0, "the dead engine ran under throttle: {} rad/s", rig.engine());
    // The brakes off, the throttle still open: a dead engine does not pull the car away either.
    rig.run(1.0, CarControl { throttle: 1.0, ..FREE });
    assert!(rig.kmh() < 1.0, "a dead engine pulled the car to {} km/h", rig.kmh());
    // Free of the wheels (the pedal pressed), the throttle shut: no ignition, no restart.
    rig.run(3.0, CarControl { clutch: 1.0, ..FREE });
    assert!(rig.engine() < 1.0, "it started without the ignition: {} rad/s", rig.engine());
}

fn a_stalled_engine_in_neutral_stays_dead_without_the_ignition(engine: &str) {
    let mut rig = stalled(engine);
    // Neutral frees the engine from the wheels (the shift's gear-out and the neutral is the player's key).
    rig.run(DT, CarControl { flags: 0x02, ..HOLD });
    rig.run(3.0, HOLD);
    assert!(rig.engine() < 1.0, "it started in neutral without the ignition: {} rad/s", rig.engine());
}

fn the_held_ignition_cranks_the_engine_from_half_a_second_and_it_then_idles(engine: &str) {
    let mut rig = stalled(engine);
    let idle = rig.car.idle_speed();
    let pressed = CarControl { clutch: 1.0, ..FREE };
    // The first half second of the hold turns nothing over (NGP's starter waits 0.5 s).
    rig.run(0.45, ignition(pressed));
    assert!(rig.engine() < 1.0, "cranked inside the first 0.5 s: {} rad/s", rig.engine());
    assert!(!rig.car.drive().cranking, "the read says cranking inside the first 0.5 s");
    // Then it cranks (the read says so, for the sound) and the engine catches within a second.
    let mut caught = None;
    let mut cranked = 0;
    for k in 0..(1.5 / DT) as usize {
        rig.run(DT, ignition(pressed));
        cranked += usize::from(rig.car.drive().cranking);
        if caught.is_none() && rig.engine() > 0.8 * idle {
            caught = Some(0.45 + (k + 1) as f32 * DT);
        }
    }
    let caught = caught.unwrap_or_else(|| panic!("no start: {} rpm, idle {}", rig.engine() * RPM, idle * RPM));
    assert!((0.5..1.5).contains(&caught), "caught after {caught} s of ignition");
    // The read holds while the starter turns a dead engine and lets go at the catch, with the ignition still held.
    assert!(cranked > 0 && !rig.car.drive().cranking, "{cranked} steps cranking, then {}", rig.car.drive().cranking);
    // The ignition let go: the engine keeps idling.
    rig.run(2.0, pressed);
    assert!((rig.engine() - idle).abs() < 0.1 * idle, "idles at {} rpm, idle {}", rig.engine() * RPM, idle * RPM);
}

fn an_ignition_let_go_inside_the_first_half_second_starts_nothing(engine: &str) {
    let mut rig = stalled(engine);
    let pressed = CarControl { clutch: 1.0, ..FREE };
    for _ in 0..3 {
        rig.run(0.45, ignition(pressed));
        rig.run(0.2, pressed);
    }
    rig.run(2.0, pressed);
    assert!(rig.engine() < 1.0, "a tap started the engine: {} rad/s", rig.engine());
}

fn an_ignition_held_past_two_and_a_half_seconds_stops_cranking_until_it_is_pressed_again(engine: &str) {
    // The clutch up on held wheels: the starter cannot turn the engine over, and the window runs out.
    let mut rig = stalled(engine);
    rig.run(2.6, ignition(HOLD));
    assert!(rig.engine() < 1.0, "held wheels let it start: {} rad/s", rig.engine());
    // Free of the wheels now, the same hold is past the window: nothing cranks.
    let pressed = CarControl { clutch: 1.0, ..FREE };
    rig.run(2.0, ignition(pressed));
    assert!(rig.engine() < 1.0, "cranked past the window: {} rad/s", rig.engine());
    // Let go and press again: a new window.
    rig.run(0.1, pressed);
    rig.run(2.0, ignition(pressed));
    assert!(rig.engine() > 0.5 * rig.car.idle_speed(), "a new press did not start it");
}

fn a_running_engine_is_not_disturbed_by_the_ignition(engine: &str) {
    let mut rig = Rig::new(engine);
    let idle = rig.car.idle_speed();
    rig.run(2.0, FREE);
    let before = rig.engine();
    rig.run(3.0, ignition(FREE));
    assert!((rig.engine() - before).abs() < 0.02 * idle, "{} rpm against {}", rig.engine() * RPM, before * RPM);
    rig.run(1.0, FREE);
    assert!((rig.engine() - idle).abs() < 0.1 * idle);
}

fn rolling_wheels_push_start_a_stalled_engine_and_it_pulls_again(engine: &str) {
    // Rolling at 40 km/h in fourth, the clutch up, braked until the engine dies.
    let mut rig = Rig::new(engine);
    let idle = rig.car.idle_speed();
    let take = |gear| CarControl { flags: 0x04, gear: Some(gear), ..FREE };
    let mut pose = placed_pose(&rig.car);
    pose.velocity = [0.0, -40.0 / 3.6, 0.0];
    rig.car.place(pose);
    rig.run(DT, take(4));
    rig.run(1.0, FREE);
    assert_eq!(rig.car.drive().gear, 4);
    let mut braked = 0.0;
    while rig.engine() > 0.39 * idle {
        rig.run(DT, CarControl { brake: 0.3, ..FREE });
        braked += DT;
        assert!(braked < 10.0, "fourth does not stall it: {} rpm at {} km/h", rig.engine() * RPM, rig.kmh());
    }
    // The clutch in and second, the throttle open: free of the wheels it does not start by itself.
    let pressed = CarControl { throttle: 1.0, clutch: 1.0, ..FREE };
    rig.run(DT, CarControl { clutch: 1.0, ..take(2) });
    rig.run(0.5, pressed);
    assert_eq!(rig.car.drive().gear, 2);
    assert!(rig.engine() < 0.4 * idle, "free of the wheels it started: {} rpm", rig.engine() * RPM);
    let rolling = rig.kmh();
    // The clutch up: second turns the engine over fast enough, it fires and pulls the car away.
    rig.run(2.0, CarControl { throttle: 1.0, ..FREE });
    assert!(rig.engine() > idle, "second did not start it: {} rpm from {rolling} km/h", rig.engine() * RPM);
    assert!(rig.kmh() > rolling + 10.0, "it does not pull: {} km/h from {rolling}", rig.kmh());
}

fn a_car_rolling_backwards_in_gear_turns_the_dead_engine_over_and_keeps_its_wheels_rolling(engine: &str) {
    // At 30 km/h in second with the clutch dropped: the clutch stalls the engine and the wheels turn it over against its
    // friction and pumping, the same brake whichever way the car rolls and however long the step.
    let run = |forward: f32, dt: f32| {
        let mut car = common::build(engine);
        let mut world = FlatPlane;
        car.settle(dt, &mut world, 2.0);
        let mut pose = placed_pose(&car);
        pose.velocity = [0.0, -forward * 30.0 / 3.6, 0.0];
        car.place(pose);
        car.step(dt, &CarControl { flags: 0x04, gear: Some(2), ..FREE }, &mut world);
        let mut roll = |car: &mut Car, seconds: f32| {
            for _ in 0..(seconds / dt) as usize {
                car.step(dt, &FREE, &mut world);
            }
        };
        roll(&mut car, 0.5);
        let from = car.pose().speed();
        roll(&mut car, 1.0);
        let least = car.wheels().iter().map(|w| w.rim_speed / (forward * car.pose().speed())).fold(9.0, f32::min);
        ((from - car.pose().speed()) / 9.81, least, car.drive().engine_speed)
    };
    let (ahead, _, turning) = run(1.0, DT);
    assert!(turning > 0.0);
    for dt in [DT, 0.007] {
        let (back, least, turning) = run(-1.0, dt);
        assert!(least > 0.98, "{engine} at {dt}: a wheel at {least} of the road's speed");
        assert!(back < ahead + 0.06, "{engine} at {dt}: {back} g rolling back, {ahead} g forward");
        assert!(back > 0.02, "{engine} at {dt}: the engine does not brake it: {back} g");
        assert_eq!(turning, 0.0, "the read shows a backwards engine");
    }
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
    a_stalled_engine_stays_dead_without_the_ignition_under_throttle_and_with_the_clutch_pressed,
    a_stalled_engine_in_neutral_stays_dead_without_the_ignition,
    the_held_ignition_cranks_the_engine_from_half_a_second_and_it_then_idles,
    an_ignition_let_go_inside_the_first_half_second_starts_nothing,
    an_ignition_held_past_two_and_a_half_seconds_stops_cranking_until_it_is_pressed_again,
    a_running_engine_is_not_disturbed_by_the_ignition,
    rolling_wheels_push_start_a_stalled_engine_and_it_pulls_again,
    a_car_rolling_backwards_in_gear_turns_the_dead_engine_over_and_keeps_its_wheels_rolling
);
