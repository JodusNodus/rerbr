//! What the physics gives, locked: every tyre on every ground, how its force builds, the engines, and whole cars, measured
//! here and held to `data/physics-outcomes.csv` (`notes/verification.md` "Locked outcomes").
use crate::common;

use common::rig::{self, rig};
use rbr_car_spec::car::{Car as SpecCar, Driveline, Source};
use rbr_car_spec::Layout;
use rerbr_car_physics::support::{limits, STEP};
use rerbr_car_physics::{build_with, catalogue, BuildOptions, Car};
use rerbr_car_tests::metrics::analyse_coast;
use rerbr_car_tests::outcomes::{hold, landing, load_swing, row, yaw_gained, Row};
use rerbr_car_tests::schedules::{run_straight, StraightMode};
use rerbr_car_tests::{Bumpy, Kind, Road};
use rerbr_tyre_model::catalogue::{by_name, of, types, Set};
use rerbr_tyre_model::grip::Ground;

mod engines;
mod tyres;

/// Each type's grip on the materials its table is stated on ([`Ground::reference`]).
fn grip(name: &str) -> Vec<Row> {
    use Ground::*;
    let mut rows = Vec::new();
    for ground in [Tarmac, Gravel, Dirt, Grass, Rough, OtherHard, Snow, Ice] {
        let [dry, wet] = ground.reference().map(|r| r.id);
        let samples: &[_] = if dry == wet {
            &[(dry, "")]
        } else if ground == Tarmac {
            &[(dry, " dry"), (38, " damp"), (wet, " wet")]
        } else {
            &[(dry, " dry"), (wet, " wet")]
        };
        for &(tag, weather) in samples {
            let r = rig(name, tag);
            let what = format!("{name} on {ground:?}{weather}: side; braking; driving; locked");
            rows.push(row(what, [r.side(), r.brake(), r.drive(), r.locked()]));
        }
    }
    rows
}

fn shape(name: &str, tag: u32) -> Vec<Row> {
    rig::shape(by_name(name).unwrap(), tag).into_iter().map(|(what, v)| row(format!("{name}: {what}"), v)).collect()
}

/// The car on the Pro tyres of `kind`.
fn build(spec: &SpecCar, surface: &str, kind: u32) -> Car {
    let tyres = catalogue::boxes(&catalogue::sized(spec, kind, surface, None).expect("tyres"));
    let variant = spec.variant_for(surface).map(str::to_owned);
    build_with(spec, BuildOptions { tyres, variant, ..Default::default() }).expect("builds")
}

/// What holds a car back coasting from 60 km/h, over its weight, without the part that grows with the speed squared.
fn rolling(spec: &SpecCar, surface: &str, kind: u32, tag: u32) -> f32 {
    let mut car = build(spec, surface, kind);
    let coast = run_straight(&mut car, &mut Road(tag), STEP, StraightMode::Coast { kmh: 60.0 }, 0.0);
    analyse_coast(&coast, 60.0, 0.0).expect("a coast").crr_free as f32
}

/// A car on a flat road: what it does at its limits, and when its driver lifts off or brakes in a turn that asks for 70 %
/// of its grip.
fn car(name: &str, spec: &SpecCar, surface: &str, kind: u32, tag: u32) -> Vec<Row> {
    let new = || build(spec, surface, kind);
    let l = limits(new, &mut Road(tag));
    let turn = |kind| {
        let mut car = new();
        car.settle(STEP, &mut Road(tag), 1.0);
        yaw_gained(&mut car, &mut Road(tag), STEP, kind, l.steering)
            .unwrap_or_else(|e| panic!("{name} on {surface}: {e}"))
    };
    let rows = [
        ("cornering g", l.cornering),
        ("0-100 km/h in s", l.t100),
        ("100-0 km/h in m", l.stop),
        ("yaw after 1 s of handbrake in rad/s", l.handbrake_yaw),
        ("km/h after 5 s rolling from 100", l.rolling),
        ("yaw gained 1 s after lifting off in a turn in deg/s", turn(Kind::LiftInTurn)),
        ("yaw gained 1 s after braking in a turn in deg/s", turn(Kind::BrakeInTurn)),
    ];
    rows.map(|(what, v)| row(format!("{name} on {surface}: {what}"), [v])).into()
}

/// What a car's springs, dampers, travel stops, hubs and tyres' stiffness do that no flat road shows.
fn bumps(name: &str, spec: &SpecCar, surface: &str, kind: u32, tag: u32) -> Vec<Row> {
    let settled = || {
        let mut car = build(spec, surface, kind);
        car.settle(STEP, &mut Road(tag), 1.0);
        car
    };
    let swing = load_swing(&mut settled(), &mut Bumpy(Road(tag)), STEP);
    let landed = landing(&mut settled(), &mut Road(tag), STEP);
    vec![
        row(
            format!("{name} on {surface}: swing of a front; rear wheel's load over the road's bumps by its mean"),
            swing,
        ),
        row(format!("{name} on {surface}: landing from 0.4 m in g; and springing back in m"), landed),
    ]
}

fn decisions() -> Vec<Row> {
    rig::decisions(types()).into_iter().map(|(what, v)| row(what, [v])).collect()
}

fn measure() -> Vec<Row> {
    let golf = rbr_car_spec::fixture::checks_spec().expect("the checks' car: scripts/checks-car.sh");
    let mut made = common::synthetic();
    made.driveline.efficiency = None;
    // Cars that leave out what a car may, one per layout, for what stands in then; the four-wheel-drive one's loss is an
    // NGP file's, which has a rule of its own.
    let bare = [(Layout::Fwd, "front"), (Layout::Rwd, "rear"), (Layout::Awd, "four")].map(|(layout, wheels)| {
        let mut car = common::synthetic();
        car.corners = Default::default();
        car.source = (layout == Layout::Awd).then_some(Source::Ngp);
        let stated = car.driveline.efficiency.filter(|_| layout == Layout::Awd);
        car.driveline = Driveline {
            layout: Some(layout),
            efficiency: stated,
            gear_engage_time: None,
            gear_disengage_time: None,
            shift_latency: None,
            ..car.driveline
        };
        (format!("a {wheels}-wheel-drive car that states little"), car)
    });
    let own = |set, kind: u32| of(set, kind).name.as_str();
    std::thread::scope(|s| {
        let mut runs = vec![s.spawn(decisions), s.spawn(tyres::measure), s.spawn(engines::measure)];
        runs.extend(types().iter().map(|ty| s.spawn(|| grip(&ty.name))));
        for (set, kind, tag) in
            [(Set::Pro, 0, 37), (Set::Pro, 2, 39), (Set::Pro, 3, 49), (Set::Pro, 6, 101), (Set::Classic, 0, 37)]
        {
            runs.push(s.spawn(move || shape(own(set, kind), tag)));
        }
        let (golf, grounds) = (&golf, [("tarmac", 0, 37), ("gravel", 3, 49), ("snow", 6, 101)]);
        for (surface, kind, tag) in grounds {
            runs.push(s.spawn(move || car("the Golf", golf, surface, kind, tag)));
            // Snow's bumps are a tenth of gravel's.
            if surface != "snow" {
                runs.push(s.spawn(move || bumps("the Golf", golf, surface, kind, tag)));
            }
        }
        runs.push(s.spawn(move || {
            let held = grounds.map(|(surface, kind, tag)| rolling(golf, surface, kind, tag));
            vec![row("the Golf rolling from 60 km/h on tarmac; gravel; snow: resistance over its weight", held)]
        }));
        for (surface, kind, tag) in [("tarmac", 0, 37), ("gravel", 3, 49)] {
            runs.push(s.spawn({
                let made = &made;
                move || car("a made four-wheel-drive car", made, surface, kind, tag)
            }));
        }
        runs.extend(bare.iter().map(|(name, spec)| s.spawn(|| car(name, spec, "tarmac", 0, 37))));
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    })
}

#[test]
fn the_physics_gives_what_it_gave() {
    if rbr_car_spec::fixture::checks_car().is_none() {
        eprintln!("skipped: no checks' car (scripts/checks-car.sh)");
        return;
    }
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/physics-outcomes.csv");
    hold(file.as_ref(), &measure(), "cargo test -p rerbr-car-physics --test all outcomes");
}
