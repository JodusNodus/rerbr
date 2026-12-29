//! What the physics gives, locked: every tyre on every ground, how its force builds, and whole cars, measured here and
//! held to `data/physics-outcomes.csv` (`notes/verification.md` "Locked outcomes"). Any difference fails. One that is
//! meant is written by `RERBR_OUTCOMES_BLESS=1 cargo test -p rerbr-car-physics --test all outcomes`, and `rust-check.sh` asks
//! for a new `PHYSICAL_VERSION` with it. A row with bounds is a decision: outside them nothing is written.
use crate::common;

use common::rig::{rig, rig_at};
use rbr_car_spec::car::{Car as SpecCar, Driveline, Source};
use rbr_car_spec::Layout;
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{accelerate, brake_from_100, placed_pose, FlatPlane, STEP};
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
        let mut tags = ground.reference().map(|r| r.id).to_vec();
        tags.dedup();
        for (tag, weather) in tags.iter().zip(if tags.len() > 1 { [" dry", " wet"] } else { [""; 2] }) {
            let r = rig(name, *tag);
            let what = format!("{name} on {ground:?}{weather}: side; braking; driving; locked");
            rows.push(row(what, [r.side(), r.brake(), r.drive(), r.locked()]));
        }
    }
    rows
}

/// How a type's force builds on its own ground, and what load, speed, lean, pressure, heat and wear do to it.
fn shape(name: &str, tag: u32) -> Vec<Row> {
    let r = || rig(name, tag);
    let sides = |of: &dyn Fn(f32) -> f32, at: &[f32]| at.iter().map(|&v| of(v)).collect::<Vec<f32>>();
    let mut lean = r();
    lean.x.camber_sin = libm::sinf(3.0f32.to_radians());
    let mut rows = vec![
        ("side at 1; 2; 4; 8; 15; 30 deg", sides(&|a| r().at(a, 0.0)[0], &[1.0, 2.0, 4.0, 8.0, 15.0, 30.0])),
        ("braking at slip 0.02; 0.05; 0.1; 0.3", sides(&|k| r().at(0.0, -k)[1], &[0.02, 0.05, 0.1, 0.3])),
        ("side peak at 0.5; 1; 2; 6; 8 kN", sides(&|kn| r().load(1000.0 * kn).side(), &[0.5, 1.0, 2.0, 6.0, 8.0])),
        ("braking peak at 0.5; 1; 2; 6; 8 kN", sides(&|kn| r().load(1000.0 * kn).brake(), &[0.5, 1.0, 2.0, 6.0, 8.0])),
        ("side peak at 30; 100; 140 km/h", sides(&|v| r().kmh(v).side(), &[30.0, 100.0, 140.0])),
        ("locked at 30; 100; 140 km/h", sides(&|v| r().kmh(v).locked(), &[30.0, 100.0, 140.0])),
        ("side at 6 deg braking at slip 0.05; 0.1; locked", sides(&|k| r().at(6.0, -k)[0], &[0.05, 0.1, 1.0])),
        ("aligning moment at 1; 3; 8 deg", sides(&|a| r().at(a, 0.0)[2], &[1.0, 3.0, 8.0])),
        ("side at 2 deg and side peak leaning 3 deg", vec![lean.at(2.0, 0.0)[0], lean.side()]),
        (
            "side at 2 deg at 150; 280 kPa",
            sides(&|p| rig_at(name, tag, Some(p.into()), None).at(2.0, 0.0)[0], &[150.0, 280.0]),
        ),
    ];
    // A studded tyre's grip knows no temperature and no wear.
    if by_name(name).unwrap().thermal.is_some() {
        let from = |c: f32, worn: f64| rig_at(name, tag, None, Some((c.into(), worn)));
        rows.extend([
            ("side peak from 10; 35; 130 C", sides(&|c| from(c, 0.0).side(), &[10.0, 35.0, 130.0])),
            ("side peak half worn", vec![from(60.0, 0.5).side()]),
            ("tread in C and wear in 1/1000 after 30 s at 6 deg", from(35.0, 0.0).worked(6.0, 30.0).to_vec()),
        ]);
    }
    rows.into_iter().map(|(what, v)| row(format!("{name}: {what}"), v)).collect()
}

/// A flat road of one of the world's materials.
struct Pad(u32);

impl WorldQuery for Pad {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let m = rbr_formats::world::material(self.0);
        let hit = FlatPlane.ground(from, dir, len)?;
        Some(GroundHit { surface_tags: [self.0; 2], wetness: m.water_factor(), soil_depth: m.soil_thickness(), ..hit })
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        let m = rbr_formats::world::material(tag);
        SurfaceRead {
            class: m.class,
            friction_static: m.friction_static(),
            friction_kinetic: m.friction_kinetic(),
            wetness: m.water_factor(),
            soil_depth: m.soil_thickness(),
            resistance: 0.0,
        }
    }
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

/// The owner's and the evidence's decisions as numbers; the file holds each one's bounds, reason and date.
fn decisions() -> Vec<Row> {
    let [dry, wet, gravel, damp_gravel, snow] = [37, 39, 49, 50, 101];
    let (tarmac, stones, studs) = ("rally-tarmac-dry", "rally-gravel-hard", "rally-snow");
    let t = rig(tarmac, dry);
    let peak = t.side();
    let g = rig(stones, gravel);
    let from = |name, tag, c: f64| rig_at(name, tag, None, Some((c, 0.0))).side();
    let wear = |name| rig_at(name, gravel, None, Some((60.0, 0.0))).worked(6.0, 30.0)[1];
    let s = rig(studs, snow);
    [
        ("a dry tarmac tyre at 30 deg over its side peak", t.at(30.0, 0.0)[0] / peak),
        ("a dry tarmac tyre at 15 deg over its side peak", t.at(15.0, 0.0)[0] / peak),
        ("a dry tarmac tyre's side grip in the wet over the dry", rig(tarmac, wet).side() / peak),
        ("a dry tarmac tyre's side grip at 1 kN over 4 kN", rig(tarmac, dry).load(1000.0).side() / peak),
        ("a dry tarmac tyre's side grip at 280 kPa over 220", rig_at(tarmac, dry, Some(280.0), None).side() / peak),
        ("a gravel tyre's side grip on gravel", g.side()),
        ("a gravel tyre at 45 deg over its side peak", g.at(45.0, 0.0)[0] / g.side()),
        ("a locked gravel wheel's side force at 6 deg over a rolling one's", g.at(6.0, -1.0)[0] / g.at(6.0, 0.0)[0]),
        ("damp gravel's side grip over dry", rig(stones, damp_gravel).side() / g.side()),
        ("a gravel tyre from 10 C over 60 C on gravel", from(stones, gravel, 10.0) / from(stones, gravel, 60.0)),
        ("a soft gravel tyre over a hard one", rig("rally-gravel-soft", gravel).side() / g.side()),
        ("a soft gravel tyre's wear over a hard one's", wear("rally-gravel-soft") / wear(stones)),
        ("a studded tyre's side grip on packed snow", s.side()),
        ("a studded tyre locked over braking on packed snow", s.locked() / s.brake()),
        ("the share of an NGP file's downforce", defaults::NGP_DOWNFORCE_LEVEL),
    ]
    .map(|(what, v)| row(what, [v]))
    .into()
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
