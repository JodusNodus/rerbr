//! The driver aids and the stall rule on the synthetic car (`tests/common`), on the flat plane at the live game's step:
//! the clutch help and the automatic gears are a control layer ([`rerbr_car_physics::aids`]); the stall and its restart
//! are the driveline's ([`rerbr_car_physics::driveline::DriveState`]).

use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::aids::{Aids, Settings};
use rerbr_car_physics::support::FlatPlane;
use rerbr_car_physics::Car;

mod common;

/// The live game's step, 1/720 s.
const DT: f32 = 1.0 / 720.0;
const RPM: f32 = 30.0 / std::f32::consts::PI;

/// The synthetic car settled on the plane, the aids in front of it.
struct Rig {
    car: Car,
    world: FlatPlane,
    aids: Aids,
    time: f32,
}

impl Rig {
    fn new(engine: &str, settings: Settings) -> Rig {
        let mut car = common::build(engine);
        let mut world = FlatPlane;
        car.settle(DT, &mut world, 2.0);
        Rig { car, world, aids: Aids::new(settings), time: 0.0 }
    }

    fn step(&mut self, control: CarControl) {
        let control = self.aids.control(DT, control, &self.car);
        self.car.step(DT, &control, &mut self.world);
        self.time += DT;
    }

    fn run(&mut self, seconds: f32, control: CarControl) {
        for _ in 0..(seconds / DT).round() as usize {
            self.step(control);
        }
    }

    fn engine(&self) -> f32 {
        self.car.drive().engine_speed
    }

    fn kmh(&self) -> f32 {
        self.car.pose().speed() * 3.6
    }

    fn gear(&self) -> i32 {
        self.car.drive().gear
    }

    /// First gear in, by a press of the gear key.
    fn first(&mut self) {
        self.step(CarControl { flags: 0x01, ..Default::default() });
        self.run(0.5, CarControl::default());
        assert_eq!(self.gear(), 1, "first is in");
    }
}

const HOLD: CarControl = CarControl { brake: 1.0, handbrake: 1.0, ..zero() };

const fn zero() -> CarControl {
    CarControl { throttle: 0.0, brake: 0.0, handbrake: 0.0, clutch: 0.0, steering: 0.0, flags: 0, gear: None, aux: 0 }
}

fn the_clutch_help_keeps_first_gear_at_idle_against_held_wheels_and_launches_at_the_go(engine: &str) {
    let mut rig = Rig::new(engine, Settings { clutch_help: true, auto_gears: false });
    let idle = rig.car.idle_speed();
    rig.first();
    rig.run(2.0, HOLD);
    assert!(
        (rig.engine() - idle).abs() < 0.1 * idle,
        "first at idle against held wheels: {} rpm, idle {}",
        rig.engine() * RPM,
        idle * RPM
    );
    // The go: full throttle, the brakes off. The engine climbs to where it pulls and the car goes, never near a stall.
    let mut lowest = f32::INFINITY;
    let mut t60 = None;
    for _ in 0..(8.0 / DT) as usize {
        rig.step(CarControl { throttle: 1.0, ..zero() });
        lowest = lowest.min(rig.engine());
        if t60.is_none() && rig.kmh() >= 60.0 && rig.gear() > 0 {
            t60 = Some(rig.time);
        }
        // Third gear by hand, as a manual driver would at the limit.
        if rig.engine() > 0.95 * rig.car.drive().rev_limit && rig.gear() < 3 {
            rig.step(CarControl { throttle: 1.0, flags: 0x01, ..zero() });
        }
    }
    eprintln!("clutch help launch: 0-60 {t60:?} s, lowest engine {:.0} rpm, idle {:.0}", lowest * RPM, idle * RPM);
    assert!(lowest > 0.8 * idle, "the engine fell to {} rpm, idle {}", lowest * RPM, idle * RPM);
    assert!(rig.kmh() > 60.0, "the launch reached {} km/h in 8 s", rig.kmh());
}

fn the_clutch_help_does_not_let_a_clutch_dump_stall_the_engine_where_the_bare_car_does(engine: &str) {
    // First at idle, the foot off the throttle, full throttle with the wheels still held for half a second, then the
    // brakes off: without the aid the dump killed the engine before the go.
    let go = |settings: Settings| {
        let mut rig = Rig::new(engine, settings);
        rig.first();
        rig.run(1.0, HOLD);
        rig.run(0.5, CarControl { throttle: 1.0, ..HOLD });
        rig.run(0.2, CarControl { throttle: 1.0, ..zero() });
        (rig.engine(), rig.kmh(), rig.car.drive().engine_speed)
    };
    let (bare, bare_kmh, _) = go(Settings::default());
    let (aided, aided_kmh, _) = go(Settings { clutch_help: true, auto_gears: false });
    assert!(bare < 1.0 && bare_kmh < 1.0, "the bare car should be dead: {bare} rad/s, {bare_kmh} km/h");
    assert!(aided > 100.0 && aided_kmh > 1.0, "the aided car should be running: {aided} rad/s, {aided_kmh} km/h");
}

fn the_clutch_help_opens_in_a_hard_stop_in_gear_and_the_engine_keeps_running(engine: &str) {
    let mut rig = Rig::new(engine, Settings { clutch_help: true, auto_gears: false });
    let idle = rig.car.idle_speed();
    rig.first();
    for _ in 0..(6.0 / DT) as usize {
        rig.step(CarControl { throttle: 1.0, ..zero() });
        if rig.engine() > 0.9 * rig.car.drive().rev_limit {
            break;
        }
    }
    let speed = rig.kmh();
    assert!(speed > 20.0, "{speed} km/h in first");
    // Brake hard to a stop with first still in and the throttle shut.
    let mut lowest = f32::INFINITY;
    for _ in 0..(6.0 / DT) as usize {
        rig.step(CarControl { brake: 1.0, ..zero() });
        lowest = lowest.min(rig.engine());
    }
    assert!(rig.kmh() < 0.5, "stopped: {} km/h", rig.kmh());
    assert!(lowest > 0.6 * idle, "the engine fell to {} rpm against idle {}", lowest * RPM, idle * RPM);
    assert!((rig.engine() - idle).abs() < 0.15 * idle, "{} rpm at rest", rig.engine() * RPM);
}

fn the_players_clutch_pedal_still_presses_over_the_aid(engine: &str) {
    let mut rig = Rig::new(engine, Settings { clutch_help: true, auto_gears: false });
    rig.first();
    rig.run(0.5, CarControl { throttle: 1.0, ..zero() });
    let kmh = rig.kmh();
    assert!(kmh > 5.0, "{kmh} km/h");
    // The pedal in: the engine is free of the wheels and runs away to the limiter's control, no matter the aid.
    rig.run(0.3, CarControl { throttle: 1.0, clutch: 1.0, ..zero() });
    assert!(rig.car.drive().clutch < 0.01, "the clutch is {} in", rig.car.drive().clutch);
}

fn the_automatic_gears_launch_from_neutral_and_shift_themselves_through_the_gears(engine: &str) {
    let mut rig = Rig::new(engine, Settings { clutch_help: false, auto_gears: true });
    let idle = rig.car.idle_speed();
    let mut lowest = f32::INFINITY;
    let (mut t100, mut gears) = (None, vec![]);
    for _ in 0..(15.0 / DT) as usize {
        rig.step(CarControl { throttle: 1.0, ..zero() });
        if rig.time > 0.5 {
            lowest = lowest.min(rig.engine());
        }
        if gears.last() != Some(&rig.gear()) {
            gears.push(rig.gear());
        }
        if t100.is_none() && rig.kmh() >= 100.0 {
            t100 = Some(rig.time);
        }
    }
    eprintln!("auto gears: 0-100 {t100:?} s, gears {gears:?}, lowest engine {:.0} rpm", lowest * RPM);
    let t100 =
        t100.unwrap_or_else(|| panic!("no 100 km/h in 15 s: {} km/h in gear {} ({gears:?})", rig.kmh(), rig.gear()));
    assert!(t100 < 12.0, "0-100 in {t100} s");
    assert!(gears.windows(2).all(|w| w[1] > w[0]), "gears went {gears:?}");
    assert!(gears.last().is_some_and(|g| *g >= 4), "gears {gears:?}");
    assert!(lowest > 0.8 * idle, "the engine fell to {} rpm, idle {}", lowest * RPM, idle * RPM);
}

fn the_automatic_gears_downshift_to_first_in_a_stop_and_pull_away_again(engine: &str) {
    let mut rig = Rig::new(engine, Settings { clutch_help: false, auto_gears: true });
    let idle = rig.car.idle_speed();
    for _ in 0..(10.0 / DT) as usize {
        rig.step(CarControl { throttle: 1.0, ..zero() });
        if rig.kmh() > 100.0 {
            break;
        }
    }
    assert!(rig.gear() >= 3, "gear {} at {} km/h", rig.gear(), rig.kmh());
    let mut lowest = f32::INFINITY;
    for _ in 0..(14.0 / DT) as usize {
        rig.step(CarControl { brake: 0.7, ..zero() });
        lowest = lowest.min(rig.engine());
        if rig.kmh() < 0.2 {
            break;
        }
    }
    assert!(rig.kmh() < 0.5, "{} km/h", rig.kmh());
    assert!(lowest > 0.6 * idle, "the engine fell to {} rpm", lowest * RPM);
    rig.run(1.5, zero());
    assert_eq!(rig.gear(), 1, "first at a standstill");
    // Away again.
    rig.run(4.0, CarControl { throttle: 1.0, ..zero() });
    assert!(rig.kmh() > 30.0, "{} km/h four seconds from the stop", rig.kmh());
}

fn a_gear_key_the_player_presses_goes_through_the_automatic_gears(engine: &str) {
    let mut rig = Rig::new(engine, Settings { clutch_help: false, auto_gears: true });
    rig.run(1.0, zero());
    assert_eq!(rig.gear(), 1, "the aid takes first at a standstill");
    // The player asks for reverse: down through neutral at the standstill, and the aid does not fight it.
    rig.step(CarControl { flags: 0x02, ..zero() });
    rig.run(0.3, zero());
    assert_eq!(rig.gear(), 0, "neutral");
    rig.step(CarControl { flags: 0x02, ..zero() });
    rig.run(0.3, zero());
    assert_eq!(rig.gear(), -1, "reverse, not first again");
}

/// The flat plane at half its grip, where the brakes lock every wheel.
struct Slippery;

impl WorldQuery for Slippery {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        FlatPlane.ground(from, dir, len)
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        let s = FlatPlane.surface(tag);
        SurfaceRead { friction_static: 0.5 * s.friction_static, friction_kinetic: 0.5 * s.friction_kinetic, ..s }
    }
}

fn wheels_that_lock_at_speed_keep_the_automatic_gears_in_a_gear_the_road_takes(engine: &str) {
    let mut rig = Rig::new(engine, Settings { clutch_help: true, auto_gears: true });
    while rig.kmh() < 130.0 {
        rig.step(CarControl { throttle: 1.0, ..zero() });
        assert!(rig.time < 40.0, "{} km/h", rig.kmh());
    }
    // The wheels locked for a second and let go: at no moment is a gear in that the road would turn past the limit.
    let limit = rig.car.drive().rev_limit;
    let mut locked = false;
    for k in 0..(2.0 / DT) as usize {
        let control = if k as f32 * DT < 1.0 { HOLD } else { CarControl { throttle: 1.0, ..zero() } };
        let control = rig.aids.control(DT, control, &rig.car);
        rig.car.step(DT, &control, &mut Slippery);
        locked |= rig.car.wheels().iter().all(|w| w.rim_speed.abs() < 1.0);
        let turned = rig.car.gearbox_input_at(rig.gear(), rig.car.pose().speed());
        assert!(
            turned < limit,
            "gear {} at {} km/h turns the engine at {turned}, limit {limit}",
            rig.gear(),
            rig.kmh()
        );
    }
    assert!(locked, "the wheels never locked");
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
    the_clutch_help_keeps_first_gear_at_idle_against_held_wheels_and_launches_at_the_go,
    the_clutch_help_does_not_let_a_clutch_dump_stall_the_engine_where_the_bare_car_does,
    the_clutch_help_opens_in_a_hard_stop_in_gear_and_the_engine_keeps_running,
    the_players_clutch_pedal_still_presses_over_the_aid,
    the_automatic_gears_launch_from_neutral_and_shift_themselves_through_the_gears,
    the_automatic_gears_downshift_to_first_in_a_stop_and_pull_away_again,
    a_gear_key_the_player_presses_goes_through_the_automatic_gears,
    wheels_that_lock_at_speed_keep_the_automatic_gears_in_a_gear_the_road_takes
);
