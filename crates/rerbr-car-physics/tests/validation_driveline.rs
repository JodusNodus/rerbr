//! The driveline against the same shafts as separate turning bodies: crank, gearbox input, centre differential, the axles'
//! shafts and cages and the wheels, joined by gears whose forces are solved with the accelerations, and rubbing on each
//! other in the clutch, the locks and the brakes, in steps too short to matter. The car solves all of it at once, one
//! step's impulses in wheel terms.
//!
//! It checks the mechanics: ratios, splits, which side each lock pushes, what sticks and what slips, the clutch's reaction on
//! the crank. It cannot check the clutch's and locks' sizes, which both share. It fails with the centre's split swapped,
//! the overrun's loss or the drag without torque left out, a lock's share doubled or its ramps swapped, the centre lock
//! held under the handbrake, or a linear viscous law.

use crate::common;

use rbr_car_spec::parts::DiffKind;
use rbr_car_spec::Layout;
use rbr_engine::{Inputs, Model};
use rerbr_car_contract::CarControl;
use rerbr_car_physics::defaults::STUB_INERTIA;
use rerbr_car_physics::driveline::{pedal_for_fraction, BuiltDiff, DriveState, Driveline};

/// An engine with nothing to remember: its torque by throttle, its drag by speed.
struct Plain;

fn engine_torque(throttle: f64, speed: f64) -> f64 {
    380.0 * throttle - 0.12 * (1.0 - throttle) * speed
}

impl Model for Plain {
    fn torque(&mut self, x: &Inputs) -> f32 {
        engine_torque(x.throttle.into(), x.speed.into()) as f32
    }
    fn breakaway(&self) -> f32 {
        0.0
    }
    fn restart(&mut self) {}
}

// The bodies, by their place in the machine.
const CRANK: usize = 0;
const INPUT: usize = 1;
const CENTRE: usize = 2;
/// The shafts to the two final drives.
const SHAFT: usize = 3;
const CAGE: usize = 5;
/// The ends of the driveshafts in the axles' differentials.
const SIDE: usize = 7;
const WHEEL: usize = 11;
const BODIES: usize = 15;
/// What hangs free where a driveshaft broke, kg m2: heavier than a real stub, for the steps here.
const STUB: f64 = 0.1;

/// Every shaft a body, every mesh of gears a row `sum of c * speed = 0`.
struct Machine {
    /// Each body's acceleration by the torque on each, and the torque each axle's gears put on its cage.
    moves: Vec<[f64; BODIES]>,
    cage: [[f64; BODIES]; 2],
    speed: [f64; BODIES],
    ratio: f64,
}

impl Machine {
    /// `gone`: a wheel whose driveshaft is broken off its differential.
    fn new(d: &Driveline, wheels: [f64; 4], ratio: f64, gone: Option<usize>) -> Machine {
        let split = match d.layout {
            Layout::Fwd => 0.0,
            Layout::Rwd => 1.0,
            Layout::Awd => f64::from(d.rear_split),
        };
        let last = f64::from(d.final_drive);
        let mut rows: Vec<Vec<(usize, f64)>> = vec![
            vec![(INPUT, 1.0), (CENTRE, -ratio / last)],
            vec![(CENTRE, 1.0), (SHAFT, split - 1.0), (SHAFT + 1, -split)],
        ];
        for k in 0..2 {
            rows.push(vec![(SHAFT + k, 1.0), (CAGE + k, -last)]);
            rows.push(vec![(CAGE + k, 2.0), (SIDE + 2 * k, -1.0), (SIDE + 2 * k + 1, -1.0)]);
        }
        rows.extend((0..4).filter(|i| gone != Some(*i)).map(|i| vec![(SIDE + i, 1.0), (WHEEL + i, -1.0)]));
        // Next to the crank and the wheels the rest weighs nothing, but for the stub that hangs free.
        let mut inertia = [1e-4; BODIES];
        if let Some(i) = gone {
            inertia[SIDE + i] = STUB;
        }
        inertia[CRANK] = f64::from(d.engine_inertia);
        inertia[WHEEL..].copy_from_slice(&wheels);
        let size = BODIES + rows.len();
        let mut a = vec![vec![0.0; size + BODIES]; size];
        for i in 0..BODIES {
            (a[i][i], a[i][size + i]) = (inertia[i], 1.0);
        }
        for (n, row) in rows.iter().enumerate() {
            for &(i, c) in row {
                (a[BODIES + n][i], a[i][BODIES + n]) = (c, -c);
            }
        }
        for k in 0..size {
            let pivot = (k..size).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs())).unwrap();
            a.swap(k, pivot);
            let top = a[k].clone();
            for (i, row) in a.iter_mut().enumerate() {
                let share = if i == k { 1.0 - 1.0 / top[k] } else { row[k] / top[k] };
                row.iter_mut().zip(&top).for_each(|(x, t)| *x -= share * t);
            }
        }
        let solved = |i: usize| std::array::from_fn(|j| a[i][size + j]);
        // The final drive's mesh turns the cage by its force times the ratio.
        let cage = [0, 1].map(|k| solved(BODIES + 2 + 2 * k).map(|f: f64| -last * f));
        Machine { moves: (0..BODIES).map(solved).collect(), cage, speed: [0.0; BODIES], ratio }
    }

    fn place(&mut self, d: &Driveline, crank: f64, wheels: [f64; 4]) {
        let s = &mut self.speed;
        let last = f64::from(d.final_drive);
        s[CRANK] = crank;
        for i in 0..4 {
            (s[SIDE + i], s[WHEEL + i]) = (wheels[i], wheels[i]);
        }
        for k in 0..2 {
            s[CAGE + k] = 0.5 * (wheels[2 * k] + wheels[2 * k + 1]);
            s[SHAFT + k] = last * s[CAGE + k];
        }
        let split = match d.layout {
            Layout::Fwd => 0.0,
            Layout::Rwd => 1.0,
            Layout::Awd => f64::from(d.rear_split),
        };
        s[CENTRE] = (1.0 - split) * s[SHAFT] + split * s[SHAFT + 1];
        s[INPUT] = self.ratio / last * s[CENTRE];
    }
}

/// Dry friction that holds up to `most`: as good as stuck under it.
fn rubs(slip: f64, most: f64, stiff: f64) -> f64 {
    (stiff * slip).clamp(-most, most)
}

/// What a differential's lock passes from its faster output to its slower one, `carrier` the torque into it.
fn lock(d: &BuiltDiff, slip: f64, carrier: f64, stiff: f64) -> f64 {
    let (preload, share) = (f64::from(d.preload), if carrier >= 0.0 { d.lock_power } else { d.lock_coast });
    match d.kind {
        DiffKind::Open => 0.0,
        DiffKind::Locked => stiff * slip,
        // The share is of the difference between the outputs, and what one loses the other gains.
        DiffKind::TorqueBiasing => rubs(slip, preload.max(0.5 * f64::from(share) * carrier.abs()), stiff),
        DiffKind::Viscous => {
            let sheared = f64::from(d.viscous_coeff) * slip.abs().powf(d.viscous_exponent);
            rubs(slip, preload, stiff) + sheared.copysign(slip)
        }
        DiffKind::Mapped => unreachable!("not driven here"),
    }
}

/// What the driver and the road do at `t`, the road's as torques against the wheels.
struct Now {
    throttle: f64,
    /// The share of the clutch's capacity it is let in to.
    clutch: f64,
    brake: f64,
    hand: f64,
    road: [f64; 4],
}

struct Drive {
    name: &'static str,
    gear: i32,
    crank: f64,
    wheels: [f64; 4],
    /// Of the wheels with what they push along, kg m2.
    inertia: [f64; 4],
    seconds: f64,
    at: fn(f64) -> Now,
}

const BRAKES: [f64; 4] = [1800.0, 1800.0, 900.0, 900.0];
const HANDBRAKE: f64 = 3000.0;

/// What the two made of a drive.
#[derive(Default)]
struct Outcome {
    /// The most the wheels and the crank are apart, and the most a wheel changed, rad/s.
    wheels: f64,
    crank: f64,
    changed: f64,
    /// The wheels' speeds at the end, the car's and the shafts'.
    end: [[f64; 4]; 2],
}

/// Both through `drive` in the game's steps, with the driveshaft of the wheel `gone` broken.
fn compare(d: &Driveline, drive: &Drive, gone: Option<usize>) -> Outcome {
    const DT: f64 = 1.0 / 720.0;
    const FINE: usize = 350;
    let fine = DT / FINE as f64;
    let mut state = DriveState::new(Box::new(Plain), 2e5);
    state.place(drive.crank as f32);
    state.gear = drive.gear;
    let mut spins = drive.wheels.map(|w| w as f32);
    let ratio = f64::from(d.ratio(drive.gear));
    let mut m = Machine::new(d, drive.inertia, ratio, gone);
    m.place(d, drive.crank, drive.wheels);
    let (mut carrier, mut out) = ([0.0; 2], Outcome::default());
    let last = f64::from(d.final_drive);
    let drives = [d.layout != Layout::Rwd, d.layout != Layout::Fwd];
    // A light shaft hanging free takes a softer grip to hold still.
    let (stiff, grip) = if gone.is_some() { (6e3, 200.0) } else { (2e4, 4e3) };
    for step in 0..(drive.seconds / DT) as usize {
        let t = step as f64 * DT;
        let now = (drive.at)(t);
        let control = CarControl {
            throttle: now.throttle as f32,
            clutch: if now.clutch >= 1.0 { 0.0 } else { pedal_for_fraction(now.clutch as f32) },
            brake: now.brake as f32,
            handbrake: now.hand as f32,
            ..Default::default()
        };
        spins = state.step(
            d,
            DT as f32,
            &control,
            &spins,
            &drive.inertia.map(|i| i as f32),
            &now.road.map(|r| r as f32),
            &[0.0; 4],
            &[1.0; 4],
            &BRAKES.map(|b| b as f32),
            HANDBRAKE as f32,
            0.0,
        );
        let released = d.centre_release.is_some_and(|from| now.hand >= f64::from(from));
        for _ in 0..FINE {
            let s = m.speed;
            let mut torque = [0.0; BODIES];
            let clutch = rubs(s[CRANK] - s[INPUT], f64::from(d.clutch_capacity) * now.clutch, grip);
            torque[CRANK] = engine_torque(now.throttle, s[CRANK]) - clutch;
            torque[INPUT] = clutch;
            // The gears' loss rubs against their turning, by the torque through them on the side it comes from, and each
            // part's oil and bearings against its own. The stated loss is all of it at the engine's most torque.
            let drag = |[still, rising]: [f32; 2], s: f64| f64::from(still) + f64::from(rising) * s.abs();
            let gearbox = drag(d.drag.gearbox, s[INPUT]);
            let axles = [0, 1].map(|k| if drives[k] { drag(d.drag.final_drive, s[CAGE + k]) } else { 0.0 });
            torque[INPUT] -= rubs(s[INPUT], gearbox, stiff);
            for k in 0..2 {
                torque[CAGE + k] = -rubs(s[CAGE + k], axles[k], stiff);
            }
            let through = clutch * ratio / last;
            let driven = (0..4).filter(|i| drives[i / 2] && gone != Some(*i)).count() as f64;
            let idle = gearbox * ratio.abs() + axles[0] + axles[1] + driven * f64::from(d.drag.wheel);
            let e = f64::from(d.efficiency) + idle / (f64::from(d.peak_torque) * ratio.abs());
            let lost = if through * s[CENTRE] >= 0.0 { 1.0 - e } else { 1.0 / e - 1.0 };
            torque[CENTRE] = -(through * lost).abs() * (s[CENTRE] / 0.05).tanh();
            if d.layout == Layout::Awd && !released {
                // Rated at the wheels: the difference and the torque each once through the final drive.
                let j = lock(&d.diffs[0], (s[SHAFT] - s[SHAFT + 1]) / last, carrier[0] + carrier[1], stiff) / last;
                (torque[SHAFT], torque[SHAFT + 1]) = (-j, j);
            }
            for (k, &into) in carrier.iter().enumerate() {
                let (a, b) = (SIDE + 2 * k, SIDE + 2 * k + 1);
                let j = lock(&d.diffs[1 + k], s[a] - s[b], into, stiff);
                (torque[a], torque[b]) = (-j, j);
            }
            for i in 0..4 {
                let hand = if i > 1 { 0.5 * now.hand * HANDBRAKE } else { 0.0 };
                let held = (now.brake * BRAKES[i]).max(hand) + f64::from(d.drag.wheel);
                torque[WHEEL + i] = -now.road[i] - rubs(s[WHEEL + i], held, 2e4);
            }
            let dot = |row: &[f64; BODIES]| row.iter().zip(&torque).map(|(a, t)| a * t).sum::<f64>();
            carrier = [0, 1].map(|k| dot(&m.cage[k]));
            for (s, row) in m.speed.iter_mut().zip(&m.moves) {
                *s += dot(row) * fine;
            }
        }
        out.end = [spins.map(f64::from), std::array::from_fn(|i| m.speed[WHEEL + i])];
        // A lock bites within a step, between shafts that rub a little later.
        if t > 0.02 {
            let [ours, theirs] = out.end;
            let most = |x: [f64; 4], y: [f64; 4]| x.iter().zip(y).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
            out.wheels = out.wheels.max(most(ours, theirs));
            out.crank = out.crank.max((f64::from(state.engine_speed) - m.speed[CRANK]).abs());
            out.changed = out.changed.max(most(theirs, drive.wheels));
        }
    }
    out
}

/// 1 from `from` on, over `over` s.
fn ramp(t: f64, from: f64, over: f64) -> f64 {
    ((t - from) / over).clamp(0.0, 1.0)
}

fn drives() -> Vec<Drive> {
    // A wheel that grips carries a quarter of the car, one that spins itself.
    let (grips, spins) = (25.0, 1.3);
    vec![
        Drive {
            name: "launch, a slipping clutch",
            gear: 1,
            crank: 450.0,
            wheels: [0.0; 4],
            inertia: [grips; 4],
            seconds: 1.2,
            at: |t| Now { throttle: 1.0, clutch: 0.6 * ramp(t, 0.05, 0.5), brake: 0.0, hand: 0.0, road: [60.0; 4] },
        },
        Drive {
            name: "the left on ice",
            gear: 2,
            crank: 40.0 * 8.4,
            wheels: [40.0; 4],
            inertia: [spins, grips, spins, grips],
            seconds: 0.8,
            at: |t| Now {
                throttle: ramp(t, 0.1, 0.2),
                clutch: 1.0,
                brake: 0.0,
                hand: 0.0,
                road: [60.0, 300.0, 50.0, 280.0],
            },
        },
        Drive {
            name: "off the throttle in a bend",
            gear: 2,
            crank: 60.0 * 8.4,
            wheels: [58.0, 62.0, 57.0, 61.0],
            inertia: [grips; 4],
            seconds: 1.0,
            at: |t| Now {
                throttle: 0.8 * (1.0 - ramp(t, 0.2, 0.1)),
                clutch: 1.0,
                brake: 0.0,
                hand: 0.0,
                road: [-40.0, 30.0, -60.0, 80.0],
            },
        },
        Drive {
            name: "braking, one wheel light",
            gear: 3,
            crank: 70.0 * 6.4,
            wheels: [70.0; 4],
            inertia: [grips, grips, grips, 3.0],
            seconds: 0.8,
            at: |t| Now {
                throttle: 0.0,
                clutch: 1.0,
                brake: 0.5 * ramp(t, 0.1, 0.1),
                hand: 0.0,
                road: [-300.0, -300.0, -150.0, -100.0],
            },
        },
        Drive {
            name: "handbrake, clutch in",
            gear: 2,
            crank: 45.0 * 8.4,
            wheels: [45.0; 4],
            inertia: [grips, grips, 2.0, 2.0],
            seconds: 0.8,
            at: |t| Now {
                throttle: 0.3,
                clutch: 1.0 - ramp(t, 0.1, 0.02),
                brake: 0.0,
                hand: ramp(t, 0.1, 0.05),
                road: [10.0, 10.0, -400.0, -400.0],
            },
        },
        Drive {
            name: "the clutch dropped at speed",
            gear: 2,
            crank: 650.0,
            wheels: [50.0; 4],
            inertia: [grips; 4],
            seconds: 0.8,
            at: |t| Now { throttle: 0.5, clutch: ramp(t, 0.1, 0.05), brake: 0.0, hand: 0.0, road: [50.0; 4] },
        },
        Drive {
            name: "reverse",
            gear: -1,
            crank: 300.0,
            wheels: [0.0; 4],
            inertia: [grips, spins, grips, spins],
            seconds: 0.6,
            at: |t| Now {
                throttle: 0.7,
                clutch: 0.5 * ramp(t, 0.0, 0.3),
                brake: 0.0,
                hand: 0.0,
                road: [-40.0, -30.0, -40.0, -30.0],
            },
        },
    ]
}

fn diff(kind: DiffKind, preload: f32, power: f32, coast: f32) -> BuiltDiff {
    let (viscous_coeff, viscous_exponent) = if kind == DiffKind::Viscous { (700.0, 0.5) } else { (0.0, 1.0) };
    BuiltDiff {
        kind,
        preload,
        scale_torque: 0.0,
        lock_power: power,
        lock_coast: coast,
        throttle_map: vec![],
        brake_map: vec![],
        speed_map: vec![],
        viscous_coeff,
        viscous_exponent,
    }
}

fn cars() -> Vec<(&'static str, Driveline)> {
    let built = |layout, diffs| {
        let mut d = Driveline::build(&common::synthetic()).unwrap();
        (d.layout, d.diffs, d.centre_release) = (layout, diffs, Some(0.5));
        d
    };
    let open = || diff(DiffKind::Open, 0.0, 0.0, 0.0);
    let locked = || diff(DiffKind::Locked, 0.0, 0.0, 0.0);
    let plates = || diff(DiffKind::TorqueBiasing, 80.0, 0.45, 0.3);
    vec![
        ("front drive, open", built(Layout::Fwd, [open(), open(), open()])),
        ("front drive, plates", built(Layout::Fwd, [open(), plates(), open()])),
        ("rear drive, plates", built(Layout::Rwd, [open(), open(), plates()])),
        ("rear drive, locked", built(Layout::Rwd, [open(), open(), locked()])),
        ("four driven, open", built(Layout::Awd, [open(), open(), open()])),
        (
            "four driven, viscous and plates",
            built(Layout::Awd, [diff(DiffKind::Viscous, 0.0, 0.0, 0.0), plates(), plates()]),
        ),
        ("four driven, locked", built(Layout::Awd, [locked(), plates(), locked()])),
    ]
}

#[test]
fn the_shafts_turn_as_separate_ones() {
    for (car, d) in cars() {
        for drive in drives() {
            let r = compare(&d, &drive, None);
            let name = format!("{car}, {}", drive.name);
            eprintln!(
                "{name}: the wheels {:.3} off, changed {:.0} rad/s, the crank {:.2}",
                r.wheels, r.changed, r.crank
            );
            assert!(r.wheels < 0.05 + 0.005 * r.changed, "{name}: the wheels are {} rad/s off", r.wheels);
            assert!(r.crank < 1.6, "{name}: the crank is {} rad/s off", r.crank);
        }
    }
}

/// With a driveshaft gone the wheels get what the locks hold against its stub: nothing past an open differential, twice
/// their preload through plates, all of it through a locked one, what its slip shears through a viscous one.
#[test]
fn a_broken_driveshaft_leaves_what_the_locks_pass() {
    let pull = Drive {
        name: "",
        gear: 1,
        crank: 300.0,
        wheels: [0.0; 4],
        inertia: [25.0; 4],
        seconds: 0.8,
        at: |t| Now { throttle: 0.4, clutch: 0.5 * ramp(t, 0.0, 0.2), brake: 0.0, hand: 0.0, road: [0.0; 4] },
    };
    for (car, mut d) in cars() {
        let gone = if d.layout == Layout::Fwd { 0 } else { 2 };
        d.fx.shaft_gone[gone] = true;
        // The car's stub as heavy, by its share of the gearbox.
        let driven = if d.layout == Layout::Awd { 4.0 } else { 2.0 };
        d.gearbox_out_inertia = driven * (STUB as f32 - STUB_INERTIA);
        let r = compare(&d, &pull, Some(gone));
        let torque = r.end.map(|w| w.map(|w| w * 25.0 / pull.seconds));
        eprintln!(
            "{car}, wheel {gone} off: the wheels get {:.0?} N m, by the shafts {:.0?}, the crank {:.2} rad/s off",
            torque[0], torque[1], r.crank
        );
        assert!(r.wheels < 0.05 + 0.005 * r.changed, "{car}: the wheels are {} rad/s off", r.wheels);
        assert!(r.crank < 1.6, "{car}: the crank is {} rad/s off", r.crank);
    }
}
