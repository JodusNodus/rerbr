//! What the physics gives, locked: every tyre on every ground, how its force builds, and whole cars, measured here and
//! held to `data/physics-outcomes.csv` (`notes/verification.md` "Locked outcomes"). Any difference fails. One that is
//! meant is written by `RERBR_OUTCOMES_BLESS=1 cargo test -p rerbr-car-physics --test all outcomes`, and `rust-check.sh` asks
//! for a new `PHYSICAL_VERSION` with it. A row with bounds is a decision: outside them nothing is written.
use crate::common;

use common::pad::Pad;
use common::rig::{self, rig};
use rbr_car_spec::car::{Car as SpecCar, Driveline, Source};
use rbr_car_spec::Layout;
use rerbr_car_contract::{CarControl, CarPhysics, CarPose};
use rerbr_car_physics::support::{accelerate, brake_from_100, placed_pose, STEP};
use rerbr_car_physics::{build_with, catalogue, defaults, BuildOptions, Car};
use rerbr_tyre_model::catalogue::{by_name, of, types, Set};
use rerbr_tyre_model::grip::Ground;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/physics-outcomes.csv");
const HEAD: &str = "outcome,value,low,high,decided";
/// The physics gives the same bits everywhere; the file holds four decimals.
const ROUNDING: f64 = 1.0e-4;

type Row = (String, Vec<f32>);

fn row(name: impl Into<String>, values: impl Into<Vec<f32>>) -> Row {
    (name.into(), values.into())
}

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

/// A car on the Pro tyres of `kind` on a pad: what it does at its limits.
fn car(name: &str, spec: &SpecCar, surface: &str, kind: u32, tag: u32) -> Vec<Row> {
    let new = || {
        let tyres = catalogue::boxes(&catalogue::sized(spec, kind, surface, None).expect("tyres"));
        let variant = spec.variant_for(surface).map(str::to_owned);
        build_with(spec, BuildOptions { tyres, variant, ..Default::default() }).expect("builds")
    };
    let mut pad = Pad(tag);
    let drive = |car: &mut Car, pad: &mut Pad, seconds: f32, control: CarControl| {
        for _ in 0..(seconds / STEP) as usize {
            car.step(STEP, &control, pad);
        }
    };
    // At rest on the pad, then moving at `speed`, m/s, and half a second for its wheels, placed still, to turn with it.
    let moving = |speed: f32, pad: &mut Pad| {
        let mut car = new();
        car.place(placed_pose(&car));
        car.settle(STEP, pad, 1.0);
        car.place(CarPose { velocity: [0.0, -speed, 0.0], ..car.pose() });
        drive(&mut car, pad, 0.5, CarControl { clutch: 1.0, ..Default::default() });
        car
    };
    // The steering wound on from straight in 12 s with the clutch down from 80 km/h: the most g to the side over 0.25 s.
    let mut turning = moving(80.0 / 3.6, &mut pad);
    let (mut most, mut mean) = (0.0f32, 0.0f32);
    for i in 0..(12.0 / STEP) as usize {
        let was = turning.pose();
        let steering = i as f32 * STEP / 12.0;
        turning.step(STEP, &CarControl { steering, clutch: 1.0, ..Default::default() }, &mut pad);
        let (now, left) = (turning.pose(), was.rotate([1.0, 0.0, 0.0]));
        let push: f32 = (0..3).map(|k| (now.velocity[k] - was.velocity[k]) * left[k]).sum();
        mean += (push / STEP / defaults::GRAVITY - mean) * STEP / 0.25;
        most = most.max(mean.abs());
    }
    let mut pulled = moving(50.0 / 3.6, &mut pad);
    drive(&mut pulled, &mut pad, 1.0, CarControl { steering: 0.3, handbrake: 1.0, clutch: 1.0, ..Default::default() });
    let mut coasting = moving(100.0 / 3.6, &mut pad);
    drive(&mut coasting, &mut pad, 5.0, CarControl { clutch: 1.0, ..Default::default() });
    let rows = [
        ("cornering g", most),
        ("0-100 km/h in s", accelerate(&mut new(), &mut pad, 30.0).t100.unwrap_or(f32::NAN)),
        ("100-0 km/h in m", brake_from_100(&mut new(), &mut pad).distance.unwrap_or(f32::NAN)),
        ("yaw after 1 s of handbrake in rad/s", pulled.body().angular_velocity[2].abs()),
        ("km/h after 5 s rolling from 100", 3.6 * coasting.pose().speed()),
    ];
    rows.map(|(what, v)| row(format!("{name} on {surface}: {what}"), [v])).into()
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
        let mut runs = vec![s.spawn(decisions)];
        runs.extend(types().iter().map(|ty| s.spawn(|| grip(&ty.name))));
        for (set, kind, tag) in
            [(Set::Pro, 0, 37), (Set::Pro, 2, 39), (Set::Pro, 3, 49), (Set::Pro, 6, 101), (Set::Classic, 0, 37)]
        {
            runs.push(s.spawn(move || shape(own(set, kind), tag)));
        }
        for (surface, kind, tag) in [("tarmac", 0, 37), ("gravel", 3, 49), ("snow", 6, 101)] {
            runs.push(s.spawn({
                let golf = &golf;
                move || car("the Golf", golf, surface, kind, tag)
            }));
        }
        runs.push(s.spawn(|| car("a made four-wheel-drive car", &made, "tarmac", 0, 37)));
        runs.extend(bare.iter().map(|(name, spec)| s.spawn(|| car(name, spec, "tarmac", 0, 37))));
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    })
}

/// A line of the file: its outcome, its values, and what is held of it: `low,high,decided`, or empty.
fn parse(line: &str) -> (&str, Vec<f64>, &str) {
    let mut parts = line.splitn(3, ',');
    let mut next = || parts.next().unwrap_or_else(|| panic!("not `{HEAD}`: {line}"));
    let (name, values, held) = (next(), next(), next());
    (name, values.split("; ").map(|v| v.parse().expect(line)).collect(), held)
}

#[test]
fn the_physics_gives_what_it_gave() {
    if rbr_car_spec::fixture::checks_car().is_none() {
        eprintln!("skipped: no checks' car (scripts/checks-car.sh)");
        return;
    }
    let file = std::fs::read_to_string(FILE).unwrap_or_default();
    let locked: Vec<_> = file.lines().skip(1).map(parse).collect();
    let print = |v: &[f32]| v.iter().map(|v| format!("{v:.4}")).collect::<Vec<_>>().join("; ");
    let (mut moved, mut broken, mut text) = (Vec::new(), Vec::new(), format!("{HEAD}\n"));
    let measured = measure();
    for (name, values) in &measured {
        let was = locked.iter().find(|(n, ..)| n == name);
        let held = was.map_or(",,", |w| w.2);
        text += &format!("{name},{},{held}\n", print(values));
        let same = was.is_some_and(|w| {
            w.1.len() == values.len() && w.1.iter().zip(values).all(|(a, b)| (a - f64::from(*b)).abs() <= ROUNDING)
        });
        if !same {
            let was = was.map_or("new".to_owned(), |w| print(&w.1.iter().map(|v| *v as f32).collect::<Vec<_>>()));
            moved.push(format!("{name}: {was} -> {}", print(values)));
        }
        if held != ",," {
            let bounds: Vec<&str> = held.splitn(3, ',').collect();
            let [low, high] = [0, 1].map(|i| bounds[i].parse::<f32>().expect(held));
            if !(low..=high).contains(&values[0]) {
                broken.push(format!("{name}: {:.4}, held to {low}-{high}: {}", values[0], bounds[2]));
            }
        }
    }
    for (name, _, held) in locked.iter().filter(|(n, ..)| !measured.iter().any(|(m, _)| m == n)) {
        moved.push(format!("{name}: gone"));
        if *held != ",," {
            broken.push(format!("{name}: no longer measured, held to {held}"));
        }
    }
    assert!(
        broken.is_empty(),
        "DECIDED, and no longer so. Ask who decided it; only then change its bounds in data/physics-outcomes.csv:\n{}",
        broken.join("\n")
    );
    if std::env::var_os("RERBR_OUTCOMES_BLESS").is_some() {
        std::fs::write(FILE, text).unwrap();
        eprintln!("{} outcomes written:\n{}", moved.len(), moved.join("\n"));
        return;
    }
    assert!(
        moved.is_empty(),
        "{} of {} physics outcomes moved. If that is meant, raise PHYSICAL_VERSION and write them \
         (RERBR_OUTCOMES_BLESS=1 cargo test -p rerbr-car-physics --test all outcomes); if not, something changed the physics:\n{}",
        moved.len(),
        measured.len(),
        moved.join("\n")
    );
}
