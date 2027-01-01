//! The hard-ground tyre ([`Brush`]) against the thing its formulas stand for: a contact patch of bristles, each one
//! entering at the front, stretched by the ground, sliding once friction no longer holds its share of the load and leaving
//! at the back, on a patch that a spring and a damper tie to the rim. The bristles have the tyre's own numbers (stiffnesses,
//! friction law, half length, carcass) and none of its solutions: no cubic, no combined slip, no relaxation length.
//!
//! It checks the mechanics, not the numbers, which both share. The friction is one level for the patch at the wheel's
//! sliding speed, as the law was fitted: a bristle without mass whose friction falls with its own speed has no single answer.
//!
//! What the tyre leaves out is known and measured here: a tip slides against its own force, where the tyre has the whole
//! patch slide along the tread's slip; the patch builds its force over its own length too; and a turning patch also pushes
//! sideways, out of the bend, 444 N at 4 kN on a 5 m bend without slip. Tried in the tyre, that push changed no circle of
//! the Golf's by more than 0.05 m of radius, so it stays out.

use rerbr_tyre_model::brush;
use rerbr_tyre_model::catalogue;
use rerbr_tyre_model::rig::settle;
use rerbr_tyre_model::wheel::{default_compound, Brush, BrushCompound, Force, Input, Surface, Tyre};

const RADIUS: f64 = 0.31;
const WIDTH: f64 = 0.2;
const DT: f64 = 1.0 / 720.0;

/// How the hub moves over the ground and the tread through the patch, m/s: ahead, left, and rolling.
#[derive(Clone, Copy)]
struct Slip {
    ahead: f64,
    left: f64,
    rolling: f64,
}

impl Slip {
    /// At `speed` m/s and `angle` degrees to the left, the wheel turning `kappa` faster than it rolls.
    fn of(speed: f64, angle: f64, kappa: f64) -> Slip {
        let (left, ahead) = angle.to_radians().sin_cos();
        Slip { ahead: speed * ahead, left: speed * left, rolling: speed * ahead * (1.0 + kappa) }
    }
    /// The tread's base over the ground.
    fn sliding(&self) -> [f64; 2] {
        [self.ahead - self.rolling, self.left]
    }
}

/// A tyre under a load.
#[derive(Clone, Copy)]
struct Wheel {
    compound: BrushCompound,
    load: f64,
}

impl Wheel {
    fn input(&self, s: Slip, turn: f64, camber_sin: f64) -> Input {
        Input {
            dt: DT as f32,
            load: self.load as f32,
            v_forward: s.ahead as f32,
            v_left: s.left as f32,
            spin: (s.rolling / (RADIUS * self.compound.rolling_over_free)) as f32,
            radius: RADIUS as f32,
            width: WIDTH as f32,
            camber_sin: camber_sin as f32,
            turn: turn as f32,
            surface: tarmac(),
        }
    }

    fn settled(&self, s: Slip, turn: f64, camber_sin: f64) -> Force {
        settle(&mut Brush::new(self.compound), &self.input(s, turn, camber_sin), 3000)
    }

    /// The tyre's friction law ahead and across: its levels on the ground, less with load and sliding.
    fn friction(&self, s: Slip) -> [f64; 2] {
        let (cal, grip) = (&self.compound.calibration, self.compound.grip_on(&tarmac(), 0));
        let slid = grip.brake * grip.locked;
        let [x, y] = s.sliding();
        let sliding = x.hypot(y);
        let speed = brush::friction_sliding_speed(sliding, s.rolling.abs());
        let shares = [
            brush::longitudinal_static_share(speed),
            brush::lateral_static_share(sliding, s.ahead.hypot(s.left), 0.0, cal),
        ];
        let loaded = |n: f64| brush::load_factor(self.load / cal.fz0, n);
        [
            brush::friction_at(grip.brake, slid, shares[0], speed) * loaded(brush::N_MU_X),
            brush::friction_at(grip.side, slid, shares[1], speed) * loaded(brush::N_MU_Y),
        ]
    }

    /// Its bristles, `rows` along the patch and `strips` across.
    fn bristles(&self, rows: usize, strips: usize) -> Bristles {
        let (c, cal) = (&self.compound, &self.compound.calibration);
        let over = self.load / cal.fz0;
        let reference = if c.half_length_width > 0.0 { WIDTH / c.half_length_width } else { 1.0 };
        let half = c.half_length * reference * over.powf(brush::M_HALF_LENGTH);
        let slip_stiffness = [cal.cx0 * over.powf(brush::M_CX), cal.cy0 * over.powf(brush::M_CY)];
        Bristles {
            half,
            load: self.load,
            slip_stiffness,
            stiffness: slip_stiffness.map(|c| c / (half * (rows * strips) as f64)),
            back: (0..rows).map(|i| 2.0 * half * (i as f64 + 0.5) / rows as f64).collect(),
            strips: (0..strips).map(|j| WIDTH * ((j as f64 + 0.5) / strips as f64 - 0.5)).collect(),
            stretch: vec![[0.0; 2]; rows * strips],
            carcass: None,
            give: [0.0; 2],
            force: [0.0; 2],
            bend: 0.0,
            tips: Tips::OwnWay,
        }
    }

    /// Its bristles' forces once every one has entered at this slip, on a belt that the slip angle turns: as far as the
    /// bristles that hold say, whose share the trail goes as, and nearly the side force over the slip.
    fn on_a_belt(&self, rows: usize, s: Slip) -> Patch {
        let [cx, cy] = self.bristles(1, 1).slip_stiffness;
        let held = self.bed(rows, Tips::TheTreads(1.0), s).holding;
        self.bed(rows, Tips::TheTreads(1.0 - brush::belt_turn(cx, cy) * held * held), s)
    }

    /// Its bristles' forces once every one has entered at this slip.
    fn bed(&self, rows: usize, tips: Tips, s: Slip) -> Patch {
        let (mut bed, friction) = (Bristles { tips, ..self.bristles(rows, 1) }, self.friction(s));
        let dt = 2.0 * bed.half / rows as f64 / s.rolling.abs();
        (0..rows + 2).map(|_| bed.step(s, 0.0, friction, dt)).last().unwrap()
    }
}

fn tarmac() -> Surface {
    Surface::hard(2, 1.3)
}

/// The built-in tyre and a catalogue one.
fn tyres() -> [(&'static str, BrushCompound); 2] {
    let dry = catalogue::by_name("rally-tarmac-dry").unwrap();
    [("built-in", default_compound()), (&dry.name, dry.build(&dry.reference_size()).compound)]
}

/// Which way a tip slides: against its own force, or with the whole patch along the tread's slip (the tyre's), which has
/// this share of the wheel's slip across.
#[derive(Clone, Copy, PartialEq)]
enum Tips {
    OwnWay,
    TheTreads(f64),
}

struct Bristles {
    half: f64,
    load: f64,
    /// Of the whole patch, N per unit slip.
    slip_stiffness: [f64; 2],
    /// Of one bristle, N/m.
    stiffness: [f64; 2],
    /// How far each row is behind the patch's front, m, and where each strip is across it.
    back: Vec<f64>,
    strips: Vec<f64>,
    stretch: Vec<[f64; 2]>,
    /// The carcass's springs, N/m, and dampers, N/(m/s); none holds the patch to the rim.
    carcass: Option<[[f64; 2]; 2]>,
    give: [f64; 2],
    force: [f64; 2],
    /// The bend of the patch's middle line on a leaning wheel, 1/m.
    bend: f64,
    tips: Tips,
}

/// What the ground does to the patch: the force ahead and left, N, the moment about its middle, N m, and the share of the
/// bristles that hold.
#[derive(Clone, Copy, Default)]
struct Patch {
    force: [f64; 2],
    moment: f64,
    holding: f64,
}

impl Bristles {
    fn step(&mut self, s: Slip, turn: f64, friction: [f64; 2], dt: f64) -> Patch {
        let mut base = s.sliding();
        if let Some([spring, damper]) = self.carcass {
            for k in 0..2 {
                let rate = (self.force[k] - spring[k] * self.give[k]) / damper[k];
                self.give[k] += rate * dt;
                base[k] += rate;
            }
        }
        let along = s.sliding();
        let (length, count) = (2.0 * self.half, self.stretch.len() as f64);
        let mut out = Patch::default();
        for (back, row) in self.back.iter_mut().zip(self.stretch.chunks_mut(self.strips.len())) {
            *back += s.rolling * dt;
            let mut lived = dt;
            if !(0.0..length).contains(back) {
                *back -= length * s.rolling.signum();
                lived = if s.rolling > 0.0 { *back } else { length - *back } / s.rolling.abs();
                row.fill([0.0; 2]);
            }
            let x = self.half - *back;
            // The load's parabola along the patch, even across it; a row on the edge itself has hardly any.
            let load = 1.5 * self.load / count * (1.0 - (x / self.half).powi(2)).max(1e-9);
            let hold = friction.map(|mu| mu * load);
            for (u, y) in row.iter_mut().zip(&self.strips) {
                let v = [base[0] - turn * y, base[1] + turn * x + s.rolling * self.bend * x];
                let pulled = [0, 1].map(|k| u[k] + v[k] * lived);
                let slid = match self.tips {
                    Tips::OwnWay => own_way(pulled, self.stiffness, hold),
                    Tips::TheTreads(left) => the_treads_way(pulled, self.stiffness, hold, along, left),
                };
                *u = slid.unwrap_or(pulled);
                out.holding += f64::from(slid.is_none()) / count;
                let f = [0, 1].map(|k| -self.stiffness[k] * u[k]);
                out.force = [out.force[0] + f[0], out.force[1] + f[1]];
                out.moment += x * f[1] - y * f[0];
            }
        }
        self.force = out.force;
        out
    }
}

/// The friction along the unit vector `e`, N, of a bristle that holds `hold` ahead and across.
fn towards(e: [f64; 2], hold: [f64; 2]) -> f64 {
    1.0 / (e[0] / hold[0]).hypot(e[1] / hold[1])
}

fn unit([x, y]: [f64; 2]) -> [f64; 2] {
    let length = x.hypot(y);
    [x / length, y / length]
}

/// The stretch, m, of a bristle pulled to `pulled` whose tip slides: friction holds it (its spring's force `f = c u`) and
/// the tip gives way `l` along that same force. None for one that holds.
fn own_way(pulled: [f64; 2], c: [f64; 2], hold: [f64; 2]) -> Option<[f64; 2]> {
    let f = [pulled[0] * c[0], pulled[1] * c[1]];
    if (f[0] / hold[0]).hypot(f[1] / hold[1]) <= 1.0 {
        return None;
    }
    let (mut e, mut l) = (unit(f), 0.0f64);
    for _ in 0..40 {
        // `pulled = (m / c + l) e`, by Newton on the length of `e`.
        let m = towards(e, hold);
        let at = |l: f64| [0, 1].map(|k| pulled[k] / (m / c[k] + l));
        let g = at(l);
        let slope = -2.0 * (0..2).map(|k| g[k] * g[k] / (m / c[k] + l)).sum::<f64>();
        let next = (l + (1.0 - g[0] * g[0] - g[1] * g[1]) / slope).max(0.0);
        let turned = unit(at(next));
        let moved = (turned[0] - e[0]).abs() + (turned[1] - e[1]).abs() + (next - l).abs() / (1e-6 + l);
        (e, l) = (turned, next);
        if moved < 1e-7 {
            break;
        }
    }
    let m = towards(e, hold);
    Some([m * e[0] / c[0], m * e[1] / c[1]])
}

/// A tip lets go at the friction along the wheel's slip `along`, and slides along the tread's, with `left` of it across.
fn the_treads_way(pulled: [f64; 2], c: [f64; 2], hold: [f64; 2], along: [f64; 2], left: f64) -> Option<[f64; 2]> {
    let e = unit([along[0], left * along[1]]);
    let m = towards(e, hold);
    ((pulled[0] * c[0]).hypot(pulled[1] * c[1]) > towards(unit(along), hold))
        .then(|| [m * e[0] / c[0], m * e[1] / c[1]])
}

/// Slip angles in degrees with the wheel's slip along: steering, braking, driving and both at once, to a sliding wheel.
const SLIPS: [(f64, f64); 18] = [
    (0.5, 0.0),
    (2.0, 0.0),
    (4.0, 0.0),
    (-6.0, 0.0),
    (10.0, 0.0),
    (20.0, 0.0),
    (0.0, -0.01),
    (0.0, -0.05),
    (0.0, 0.05),
    (0.0, -0.15),
    (0.0, -0.5),
    (1.0, -0.02),
    (3.0, -0.05),
    (-3.0, 0.08),
    (6.0, -0.03),
    (6.0, -0.15),
    (10.0, -0.5),
    (12.0, -0.03),
];

/// The forces at any slip, load and speed, forwards and in reverse, are the bristles' to a thousandth of the load; the
/// moment is the patch's own in `brush::patch`, and in the tyre Hsu & Gerdes' straight line, from the bristles' trail at no
/// slip to 0 where none of them holds.
#[test]
fn the_forces_and_the_moment_are_the_bristles() {
    const ROWS: usize = 400;
    let mut worst = [0.0f64; 5];
    for (name, compound) in tyres() {
        for load in [1000.0, 2000.0, 4000.0, 7000.0] {
            let wheel = Wheel { compound, load };
            let first = wheel.bed(ROWS, Tips::TheTreads(1.0), Slip::of(8.0, 0.002, 0.0));
            // The bristles stand on a carcass that does not bend, which the tyre's does.
            let bend = 3.0 * brush::TRAIL_OVER_HALF_LENGTH * (load / compound.calibration.fz0).powf(brush::M_TRAIL);
            let trail = -first.moment / first.force[1] * bend;
            for (speed, (angle, kappa)) in [8.0, 25.0, -8.0].iter().flat_map(|v| SLIPS.map(|s| (*v, s))) {
                let s = Slip::of(speed, angle, kappa);
                let (ours, bed) = (wheel.settled(s, 0.0, 0.0), wheel.on_a_belt(ROWS, s));
                let line = -trail * bed.holding * bed.force[1] * speed.signum();
                let b = wheel.bristles(1, 1);
                let ([cx, cy], [mx, my], [x, y]) = (b.slip_stiffness, wheel.friction(s), s.sliding());
                let roll = s.rolling.abs();
                let own = brush::patch(load, b.half, cx, cy, mx, my, x / roll, y / roll).mz * speed.signum();
                let alone = wheel.bed(ROWS, Tips::TheTreads(1.0), s).moment;
                let off = [
                    (f64::from(ours.forward) - bed.force[0]) / load,
                    (f64::from(ours.left) - bed.force[1]) / load,
                    (own - alone) / (load * b.half),
                    (f64::from(ours.moment_up) - line) / (load * b.half),
                    f64::from(ours.slide.min(1.0)) - (1.0 - bed.holding),
                ];
                worst = std::array::from_fn(|k| worst[k].max(off[k].abs()));
                assert!(
                    off.iter().zip([1e-3, 1e-3, 1e-3, 3e-3, 5e-3]).all(|(off, limit)| off.abs() < limit),
                    "{name}, {load} N, {speed} m/s, {angle} deg, {kappa}: {off:?}"
                );
            }
        }
    }
    eprintln!("of the load: ahead {:.1e}, left {:.1e}; of the load's half length: the patch's moment {:.1e}, the tyre's {:.1e}; sliding {:.1e}", worst[0], worst[1], worst[2], worst[3], worst[4]);
}

/// Bristles whose tips slide against their own force: alike where the tyre is as stiff ahead as across, and where it is
/// not, some of the force across goes along the wheel while part of the patch slides, less than a twelfth of the load.
#[test]
fn a_tip_that_slides_its_own_way_turns_the_combined_force_a_little() {
    for (name, compound) in tyres() {
        let mut even = compound;
        even.calibration.cx0 = even.calibration.cy0;
        for (what, compound, limit) in [("as stiff both ways", even, 0.003), ("as it is", compound, 0.08)] {
            let wheel = Wheel { compound, load: 4000.0 };
            for (angle, kappa) in SLIPS {
                let s = Slip::of(15.0, angle, kappa);
                let (ours, bed) = (wheel.settled(s, 0.0, 0.0), wheel.bed(200, Tips::OwnWay, s));
                let off = [f64::from(ours.forward) - bed.force[0], f64::from(ours.left) - bed.force[1]];
                if off[0].hypot(off[1]) > 50.0 {
                    let [x, y] = bed.force;
                    eprintln!(
                        "{name} {what}, {angle} deg, {kappa}: {:.0} and {:.0} N off {x:.0} and {y:.0}",
                        off[0], off[1]
                    );
                }
                assert!(off.iter().all(|o| o.abs() < limit * 4000.0), "{name} {what}, {angle} deg, {kappa}: {off:?}");
            }
        }
    }
}

/// Steps of the bristles in one of the car's.
const FINE: usize = 20;

/// The tyre and its bristles on the carcass through the same `steps` car steps of the slips `at` a time, s.
fn drive(wheel: &Wheel, steps: usize, carcass: bool, at: impl Fn(f64) -> Slip) -> Vec<(Force, Patch)> {
    let mut tyre = Brush::new(wheel.compound);
    let mut bed = wheel.bristles(60, 1);
    let (springs, dampers) = ([brush::CARCASS_X, wheel.compound.carcass_y], [brush::DAMPING_X, brush::DAMPING_Y]);
    bed.carcass = carcass.then_some([springs, dampers]);
    let step = |n: usize| {
        let s = at(n as f64 * DT);
        let friction = wheel.friction(s);
        let patch = (0..FINE).map(|_| bed.step(s, 0.0, friction, DT / FINE as f64)).last().unwrap();
        (tyre.contact(&wheel.input(s, 0.0, 0.0)), patch)
    };
    (0..steps).map(step).collect()
}

/// After a small step of slip the tyre's force lags by the way rolled the carcass takes, and the bristles' by that and
/// the way they take themselves on a carcass that does not give.
#[test]
fn the_force_builds_over_the_carcass_length() {
    for (name, compound) in tyres() {
        for (load, speed) in [(2000.0, 5.0), (4000.0, 5.0), (6000.0, 5.0), (4000.0, 20.0)] {
            let wheel = Wheel { compound, load };
            for (axis, s) in [Slip::of(speed, 0.0, -0.002), Slip::of(speed, 0.2, 0.0)].into_iter().enumerate() {
                let steps = (3.0 / speed / DT) as usize;
                // The way rolled that the force is short of its end by, m: the mean over each step.
                let lag = |f: &dyn Fn(&(Force, Patch)) -> f64, run: &[(Force, Patch)]| {
                    let end = f(&run[steps - 1]);
                    (run.iter().map(|r| 1.0 - f(r) / end).sum::<f64>() + 0.5) * DT * speed
                };
                let bed = |r: &(Force, Patch)| r.1.force[axis];
                let (run, held) = (drive(&wheel, steps, true, |_| s), drive(&wheel, steps, false, |_| s));
                let ours = lag(&|r| f64::from([r.0.forward, r.0.left][axis]), &run);
                let (whole, own) = (lag(&bed, &run), lag(&bed, &held));
                eprintln!("{name} {load} N {speed} m/s axis {axis}: ours {ours:.3} m, bristles {whole:.3}, {own:.3} their own");
                assert!(
                    (ours + own - whole).abs() < 0.03 * whole,
                    "{name} {load} N {speed} m/s: {ours} + {own}, {whole}"
                );
            }
        }
    }
}

/// Turned half a degree further from a slip it has settled at, the tyre's force follows over the way its bristles' takes on
/// the carcass, less their own. It shortens as the patch slides, as measured (Higuchi in Pacejka's Figs. 7.7 and 7.8).
#[test]
fn the_way_to_the_next_force_shortens_with_the_slip() {
    const TURN: usize = 360;
    for (name, compound) in tyres() {
        let wheel = Wheel { compound, load: 4000.0 };
        // One of the 60 rows enters in each of the bristles' steps, so that their force is smooth.
        let speed = 2.0 * wheel.bristles(60, 1).half / 60.0 * FINE as f64 / DT;
        for from in [0.0, 2.0, 4.0] {
            let turn = |t: f64| Slip::of(speed, if t < TURN as f64 * DT { from } else { from + 0.5 }, 0.0);
            let lag = |f: &dyn Fn(&(Force, Patch)) -> f64, run: &[(Force, Patch)]| {
                let (was, end) = (f(&run[TURN - 1]), f(&run[run.len() - 1]));
                (run[TURN..].iter().map(|r| 1.0 - (f(r) - was) / (end - was)).sum::<f64>() + 0.5) * DT * speed
            };
            let bed = |r: &(Force, Patch)| r.1.force[1];
            let (run, held) = (drive(&wheel, 2 * TURN, true, turn), drive(&wheel, 2 * TURN, false, turn));
            let (ours, whole, own) = (lag(&|r| f64::from(r.0.left), &run), lag(&bed, &run), lag(&bed, &held));
            eprintln!("{name} from {from} deg: ours {ours:.3} m, bristles {whole:.3}, {own:.3} their own");
            assert!((ours + own - whole).abs() < 0.03, "{name} from {from} deg: {ours} + {own}, {whole}");
        }
    }
}

/// Slip that swings through 0 either way, and a car that stops with its wheels held askew, on the brakes, sliding or
/// locked: through the last metres and at rest the tyre holds what its bristles hold.
#[test]
fn the_force_follows_a_slip_that_turns_and_a_wheel_that_stops() {
    let swing = |hz: f64, t: f64| (std::f64::consts::TAU * hz * t).sin();
    for (name, compound) in tyres() {
        let wheel = Wheel { compound, load: 4000.0 };
        for (hz, angle, kappa) in
            [(1.0, 2.0, 0.0), (4.0, 2.0, 0.0), (4.0, 0.0, 0.02), (4.0, 8.0, 0.0), (15.0, 2.0, 0.0)]
        {
            let run = drive(&wheel, 900, true, |t| Slip::of(20.0, angle * swing(hz, t), kappa * swing(hz, t)));
            let sum = |f: &dyn Fn(&(Force, Patch)) -> f64| run[180..].iter().map(f).sum::<f64>().sqrt();
            let off = |(f, p): &(Force, Patch)| {
                (f64::from(f.forward) - p.force[0]).powi(2) + (f64::from(f.left) - p.force[1]).powi(2)
            };
            let off = sum(&off) / sum(&|(_, p)| p.force[0].powi(2) + p.force[1].powi(2));
            eprintln!("{name} swinging {hz} Hz, {angle} deg, {kappa}: {off:.3} off");
            // The bristles' own 5 cm of lag, which the tyre leaves out.
            assert!(off < std::f64::consts::TAU * hz * 0.05 / 20.0, "{name} {hz} Hz, {angle} deg, {kappa}: {off} off");
        }
        for (angle, kappa, limit) in [(2.0, 0.0, 0.01), (0.0, -0.02, 0.01), (8.0, 0.0, 0.025), (20.0, -1.0, 0.01)] {
            // From 4 m/s to rest in a second. A locked wheel only to 0.1 m/s: the tyre takes its slip over `V_MIN`, so at
            // the last creep it no longer slides whole and what it then holds turns to its stiffer way, up to 9 deg.
            let run = drive(&wheel, 860, true, |t| Slip::of(4.0 * (1.0 - t).max(0.0), angle, kappa));
            let end = if kappa == -1.0 { 700 } else { 860 };
            for (n, (f, p)) in run.iter().enumerate().take(end).skip(360) {
                let off = [f64::from(f.forward) - p.force[0], f64::from(f.left) - p.force[1]];
                assert!(off.iter().all(|o| o.abs() < limit * 4000.0), "{name} {angle} deg, {kappa}, step {n}: {off:?}");
            }
        }
    }
}

/// The moment of a patch turned on the spot until it slides and on a bend, and a leaning wheel's push. The tyre has these
/// from Rill's ring and a camber stiffness, not from bristles, so they agree to those: the slide to an eighth (the ring is
/// small for a patch wider than long, a light load's), the bend's moment to 40 % (and none of its push, printed), the
/// camber to a tenth of the share of the lean that measured car tyres take ([`brush::CAMBER_OVER_CORNERING`]).
#[test]
fn a_turning_patch_and_a_leaning_wheel_push_about_as_the_bristles() {
    for (name, compound) in tyres() {
        for load in [2000.0, 4000.0, 6000.0] {
            let wheel = Wheel { compound, load };
            let (parked, mut bed) = (Slip::of(0.0, 0.0, 0.0), wheel.bristles(40, 10));
            let mut tyre = Brush::new(compound);
            let ours = settle(&mut tyre, &wheel.input(parked, 0.5, 0.0), 360).moment_up;
            let level = wheel.friction(parked);
            let slides = (0..500).map(|_| bed.step(parked, 0.5, level, 1e-3).moment).last().unwrap();
            eprintln!("{name} {load} N on the spot: {ours:.0} N m, bristles {slides:.0}");
            assert!((f64::from(ours) / slides - 1.0).abs() < 0.125, "{name} {load} N: {ours}, {slides}");
            for bend in [20.0, 5.0] {
                let s = Slip::of(5.0, 0.0, 0.0);
                let ours = wheel.settled(s, 5.0 / bend, 0.0).moment_up;
                let (mut bed, level) = (wheel.bristles(100, 10), wheel.friction(s));
                let dt = 2.0 * bed.half / 100.0 / 5.0;
                let p = (0..102).map(|_| bed.step(s, 5.0 / bend, level, dt)).last().unwrap();
                eprintln!(
                    "  on a {bend} m bend: {ours:.0} N m, bristles {:.0} and {:.0} N across",
                    p.moment, p.force[1]
                );
                assert!((f64::from(ours) / p.moment - 1.0).abs() < 0.4, "{name} {load} N, {bend} m: {ours}");
            }
        }
        let (wheel, s) = (Wheel { compound, load: 4000.0 }, Slip::of(20.0, 0.0, 0.0));
        let lean = 3f64.to_radians().sin();
        let ours = wheel.settled(s, 0.0, lean);
        let mut bed = Bristles { bend: -lean / (RADIUS * compound.rolling_over_free), ..wheel.bristles(200, 1) };
        let dt = 2.0 * bed.half / 200.0 / 20.0;
        let p = (0..202).map(|_| bed.step(s, 0.0, wheel.friction(s), dt)).last().unwrap();
        let share = f64::from(ours.left) / p.force[1];
        eprintln!("{name} leaning 3 deg: {:.0} N, {share:.2} of the whole bend's", ours.left);
        assert!((0.6..1.4).contains(&share), "{name} camber share {share}");
    }
}
