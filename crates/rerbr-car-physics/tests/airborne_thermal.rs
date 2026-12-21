//! Airborne tyre thermal time on the physical car (`notes/tyre-catalogue.md` "Tyre temperature"): a tyre off
//! the ground steps no contact, so its thermal state must go on stepping through `Tyre::airborne` — the
//! budget's seconds run and the tread cools in the air at the wheel's own speed — instead of freezing at
//! take-off until touchdown.

use rerbr_car_contract::{CarControl, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{placed_pose, FlatPlane};
use rerbr_car_physics::Car;

mod common;

const DT: f32 = 0.007;

/// A plane at height `h`, which a test moves between steps (the ground falling away is the jump).
struct Plane {
    h: f32,
}

impl WorldQuery for Plane {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let shifted = [from[0], from[1], from[2] - self.h];
        let hit = FlatPlane.ground(shifted, dir, len)?;
        Some(GroundHit { point: [hit.point[0], hit.point[1], hit.point[2] + self.h], ..hit })
    }
    fn surface(&self, tag: u32) -> SurfaceRead {
        FlatPlane.surface(tag)
    }
}

fn catalogue_car() -> Car {
    // The catalogue's tarmac type on the synthetic car, as the game's cars run it.
    let spec = common::synthetic();
    let tyres =
        rerbr_car_physics::catalogue::boxes(&rerbr_car_physics::catalogue::sized(&spec, 0, "tarmac", None).unwrap());
    rerbr_car_physics::build_with(
        &spec,
        rerbr_car_physics::BuildOptions { tyres, engine: "curve".into(), ..Default::default() },
    )
    .expect("builds")
}

#[test]
fn a_jump_runs_the_tyres_thermal_time_and_cools_them_in_the_air() {
    let mut car = catalogue_car();
    let mut plane = Plane { h: 0.0 };
    // Rolling at 25 m/s on the plane: placed at that velocity, the wheels spin up to the ground speed
    // through their patches (the spin a jump takes off with).
    let mut pose = placed_pose(&car);
    pose.velocity = [0.0, -25.0, 0.0];
    car.place(pose);
    for _ in 0..(1.5 / DT) as usize {
        car.step(DT, &CarControl::default(), &mut plane);
    }
    let wheels = car.wheels();
    assert!(wheels.iter().all(|w| w.on_ground), "on the ground before the jump");
    assert!(
        wheels.iter().all(|w| (w.rim_speed - car.pose().speed()).abs() < 0.5),
        "the wheels spun up to the ground speed: rim {:?} against {:.2}",
        wheels.map(|w| w.rim_speed),
        car.pose().speed()
    );
    let before = car.tread_reports().map(Option::unwrap);
    assert!(before.iter().all(|r| r.budget.seconds > 1.4), "thermal time ran on the ground: {before:?}");

    // The ground falls 2 m away: the car jumps, all four wheels off it for the fall.
    plane.h = -2.0;
    let mut airborne_steps = [0usize; 4];
    let mut last_airborne = before;
    let mut last_rim_speed = [0.0f32; 4];
    let mut landed = false;
    for _ in 0..(3.0 / DT) as usize {
        car.step(DT, &CarControl::default(), &mut plane);
        let wheels = car.wheels();
        for i in 0..4 {
            if !wheels[i].on_ground {
                airborne_steps[i] += 1;
                last_airborne[i] = car.tread_reports()[i].unwrap();
                last_rim_speed[i] = wheels[i].rim_speed;
            }
        }
        if airborne_steps.iter().all(|n| *n > 0) && wheels.iter().all(|w| w.on_ground) {
            landed = true;
            break;
        }
    }
    assert!(landed, "the jump landed within 3 s (airborne {airborne_steps:?})");
    assert!(airborne_steps.iter().all(|n| *n >= 60), "a real time in the air: {airborne_steps:?}");
    for i in 0..4 {
        let (b, a) = (before[i], last_airborne[i]);
        eprintln!(
            "wheel {i}: airborne {:.3} s at {:.1} m/s rim, surface {:.2} -> {:.2} °C, tread {:.2} -> {:.2} °C",
            airborne_steps[i] as f32 * DT,
            last_rim_speed[i],
            b.surface,
            a.surface,
            b.tread,
            a.tread,
        );
        // Thermal time: the budget's seconds run through the airborne steps (a step's tolerance for the
        // take-off and touchdown boundaries), where a frozen thermal state would gain nothing in the air.
        let ran = a.budget.seconds - b.budget.seconds;
        let in_air = f64::from(airborne_steps[i] as f32 * DT);
        assert!((ran - in_air).abs() < f64::from(DT), "wheel {i}: thermal time {ran} s for {in_air} s airborne");
        // Cooling in the air at the wheel's own speed: every node falls, the air takes heat and the road
        // takes none (no patch), against the take-off state.
        assert!(last_rim_speed[i] > 20.0, "wheel {i}: rim speed in the air {}", last_rim_speed[i]);
        assert!(b.surface - a.surface > 0.4, "wheel {i}: skin {:.2} -> {:.2}", b.surface, a.surface);
        assert!(b.tread - a.tread > 0.02, "wheel {i}: tread {:.2} -> {:.2}", b.tread, a.tread);
        assert!(b.carcass - a.carcass > 0.02, "wheel {i}: carcass {:.2} -> {:.2}", b.carcass, a.carcass);
        assert!(
            a.budget.air - b.budget.air > 100.0 && a.budget.road == b.budget.road,
            "wheel {i}: air {:.1} -> {:.1} J, road {:.1} -> {:.1} J",
            b.budget.air,
            a.budget.air,
            b.budget.road,
            a.budget.road
        );
    }
}
