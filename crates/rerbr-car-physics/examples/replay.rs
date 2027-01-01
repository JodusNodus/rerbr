//! A recorded drive on the physical car (ours, for `harness/gt86_replay.py`): the log's steering, pedals and gears go in, a
//! controller holds the log's speed, and what the car then does comes out beside it: yaw rate, lateral g, sideslip. The road is a
//! plane with the log's slopes; nothing measured but the speed corrects the car, unless it is held. The recorded pedal is the
//! driver's, so a brake unit stands between it and the wheels: each has an anti-lock of its own, and what it lets off at the rear,
//! less in a turn than straight on, is the real car's distribution of the brake force between the axles and across them.
//!
//! Held: where the log gives the real yaw rate and sideslip, side forces on the ground at the two axles keep the car on
//! them. The tyres then stand as the real ones did, so what these forces have to be is the real axles' side force less ours.
//! The lateral g that comes out leaves them out.
//!
//! Held on the yaw rate alone, where no sideslip is given: a couple at the two axles turns the car as the real one turned, and the
//! car takes the sideslip its own tyres need to go round. Where neither is given any more it drives on by itself from there.
//!
//!   replay SPEC.json IN OUT [tyre=rally-tarmac-dry] [grip=1] [compliance=0] [air=20 road=30 start=75]
//!                           [front_slip=0.1] [rear_slip=0.1] [rear_turn=REAR_SLIP]
//!
//! `tyre` is the catalogue's name, `grip` times the road's. The replay's `compliance` subtracts steering wheel angle
//! per newton of front side force (rad/N). Keep it zero to test suspension bushings from the car spec.
//! The controller trims the pedal the driver is on, so the tyres carry the drive and the braking the real ones did. What that pedal
//! cannot do, and all of it with the driver off both, a force along the path at the centre of gravity does: it turns nothing and asks
//! nothing of a tyre. `kp` and `ki` are the gains, in pedal and in the car's weight, per m/s and per metre.
//! `hold=force` leaves the pedals as logged and lets that force do all of it: what it has to be is the error of our pull.
//! `air`, `road` and the initial tyre temperature `start` are in °C, for the tyres. `outside` (°C) and `altitude` (m over the sea)
//! are the air the engine and the body meet.
//! `front_slip` and `rear_slip` are the slip past which a wheel's brake is let off, `rear_turn` the rear's in a turn.
//!
//! Experimental tyre trials: `inflation=fixed|start|carcass` and `skin=road|trial` (see `harness/gt86_trials.py`).
//! `gas_ref` sets the gas temperature in °C at which the setup pressure is specified. The
//! pressure trial uses the compound reference if this temperature is unknown.
//! With either temperature trial, `fill_fl`, `fill_fr`, `fill_rl` and `fill_rr` specify initial gauge kPa.
//!
//! Both files are rows of little-endian `f32`. `IN`: time, speed, steering wheel (rad to the right), throttle, brake (0-1),
//! gear (0 neutral), the real yaw rate and sideslip at the rear axle to hold the car on (rad/s, rad; NaN leaves each free),
//! and the road: its slope down to the right of the path, its slope up along it, and the weight on the ground over that at
//! rest on the flat (0, 0, 1 on the flat), evenly spaced. The plane stays flat and the weight leans instead, which is the same
//! car on a road whose own turning in pitch and roll is slow.
//!
//! `OUT`, a row for each: speed, yaw rate, lateral g (to the right), sideslip, the two axles' roll to the body (rad), what
//! stopped the car there (0 nothing, 1 standing in the log, 2 spun, 3 off its speed), and the skin's, the tread's and the
//! carcass's temperature of the four tyres (°C), the four gauge pressures (kPa), then front and rear: the holding force, the
//! tyres' side force (N, to the right), their load and their drive force (N), then for how long the car has been held on
//! both (s), the four wheels' rim speeds (m/s), and the force that holds the speed (N, ahead).
//! Nothing cools while the log stands.
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::brakes::{Disc, START_C};
use rerbr_car_physics::support::{placed_pose, FlatPlane, STEP};
use rerbr_car_physics::{build_with, catalogue, BuildOptions};
use rerbr_tyre_model::catalogue::by_name;
use rerbr_tyre_model::tread::{Inflation, Report};
use rerbr_tyre_model::wheel::{Force, Input, Tyre};
use std::cell::Cell;
use std::rc::Rc;

/// The speed hold's gains: pedal, and the car's weight for what the pedal cannot do, per m/s of error and per m/s and second.
const KP: f32 = 0.25;
const KI: f32 = 0.15;
/// The log runs from the first speed over `GO` until it falls under `STOP`, m/s.
const GO: f32 = 9.0;
const STOP: f32 = 6.0;
/// Lost: this much sideslip (rad) or speed error (m/s).
const SPUN: f32 = 1.2;
const OFF_SPEED: f32 = 8.0;
const G: f32 = 9.80665;
/// The anti-lock: past its slip a wheel's brake is let off, a step at a time, and then given back. Unless the car has limits of its
/// own, `LOCKING`: in 757 s over 60 bar the real car's worst wheel is past 0.10 a tenth of the time and past 0.30 for 0.4 %.
const LOCKING: f32 = 0.10;
const LET_OFF: f32 = 0.9;
const GIVE_BACK: f32 = 0.02;
/// The rear's limit goes from the straight's to the turn's between these side g's. At 45 to 60 bar the real rear slips 3.9 % under
/// 0.15 g, 3.5 to 0.35 g, 2.5 to 0.55 g and 2.0 past it.
const TURNING: [f32; 2] = [0.15, 0.5];
/// The hold closes a gap to the real motion in `CLOSE` s and takes over what lasts within `LASTING` s, up to `MOST` N an
/// axle. The log's yaw rate is a mean over 0.1 s, so this follows all of it.
const CLOSE: f32 = 0.03;
const LASTING: f32 = 0.08;
const MOST: f32 = 15e3;

/// A tyre whose wheel the brake unit turns against. A car of ours has one torque for an axle's two wheels, so the torque of each goes
/// in here, as a moment on its spin.
struct Braked {
    tyre: Box<dyn Tyre>,
    /// What the calliper can hold, and what it did hold in the step, N m.
    torque: Rc<[Cell<f32>; 2]>,
    /// Its disc, whose heat reaches the rim: the car's own does no work here.
    disc: Disc,
    ambient: f32,
    /// The step, the wheel's spin and its speed, as the tyre last met them.
    rolled: [f32; 3],
}

impl Tyre for Braked {
    fn contact(&mut self, x: &Input) -> Force {
        let mut f = self.tyre.contact(x);
        // Under 0.3 rad/s it fades, a brake does not turn a wheel backwards.
        let held = self.torque[0].get() * (x.spin / 0.3).clamp(-1.0, 1.0);
        self.torque[1].set(held);
        self.rolled = [x.dt, x.spin, x.v_forward];
        f.rolling_moment -= held;
        f
    }
    fn airborne(&mut self, dt: f32, spin: f32, radius: f32) {
        self.torque[1].set(0.0);
        self.tyre.airborne(dt, spin, radius);
    }
    fn reset(&mut self) {
        self.tyre.reset();
    }
    fn loaded_radius(&self, load: f32, radius: f32) -> f32 {
        self.tyre.loaded_radius(load, radius)
    }
    fn vertical_force(&self, deflection: f32, radius: f32) -> f32 {
        self.tyre.vertical_force(deflection, radius)
    }
    fn set_vertical_spring(&mut self, stiffness: f64) {
        self.tyre.set_vertical_spring(stiffness);
    }
    fn tread_report(&self) -> Option<Report> {
        self.tyre.tread_report()
    }
    fn rim_heat(&mut self, _: f64) {
        let [dt, spin, speed] = self.rolled;
        self.disc.step(dt, self.torque[1].get(), spin, speed, self.ambient);
        self.tyre.rim_heat(f64::from(self.disc.radiated));
    }
    fn renew(&mut self) {
        self.tyre.renew();
    }
    fn pressure(&self) -> Option<f64> {
        self.tyre.pressure()
    }
    fn tick(&mut self, dt: f32) {
        self.tyre.tick(dt);
    }
    fn pinch(&self, deflection: f32, radius: f32, energy: f32) -> f32 {
        self.tyre.pinch(deflection, radius, energy)
    }
    fn rim_force(&self, deflection: f32, radius: f32) -> f32 {
        self.tyre.rim_force(deflection, radius)
    }
    fn rolling_radius(&self, radius: f32) -> f32 {
        self.tyre.rolling_radius(radius)
    }
    fn puncture(&mut self, ratio: f32) {
        self.tyre.puncture(ratio);
    }
    fn deflation(&self) -> f32 {
        self.tyre.deflation()
    }
    fn set_deflation(&mut self, deflation: f32) {
        self.tyre.set_deflation(deflation);
    }
    fn leaking(&self) -> bool {
        self.tyre.leaking()
    }
}

struct Road(f32);

impl WorldQuery for Road {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        FlatPlane.ground(from, dir, len)
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        let plane = FlatPlane.surface(tag);
        let (friction_static, friction_kinetic) = (plane.friction_static * self.0, plane.friction_kinetic * self.0);
        SurfaceRead { friction_static, friction_kinetic, ..plane }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let spec = rbr_car_spec::car::Car::from_json(&std::fs::read_to_string(&args[0]).unwrap()).unwrap();
    let text = |name: &str| args[3..].iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('='));
    let option = |name: &str| text(name).map(|x| x.parse::<f64>().unwrap());
    let most = |name: &str, or: f32| option(name).map_or(or, |x| x as f32);
    let (front_slip, rear_slip) = (most("front_slip", LOCKING), most("rear_slip", LOCKING));
    let rear_turn = most("rear_turn", rear_slip);
    let (torque, share) = (spec.brakes.total_torque.unwrap() as f32, spec.brakes.front_share.unwrap() as f32);
    let brakes: [Rc<[Cell<f32>; 2]>; 4] = Default::default();
    let bytes = std::fs::read(&args[1]).unwrap();
    let values: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let rows: Vec<[f32; 11]> = values.chunks_exact(11).map(|r| r.try_into().unwrap()).collect();
    let tyre = by_name(text("tyre").unwrap_or("rally-tarmac-dry")).unwrap();
    let inflation = text("inflation").unwrap_or("fixed");
    let gas_ref = option("gas_ref");
    if let Some(c) = gas_ref {
        assert!(c.is_finite() && c > -273.15);
        assert_ne!(inflation, "fixed", "gas_ref needs a temperature-dependent inflation trial");
    }
    let conditions = match (option("air"), option("road"), option("start")) {
        (Some(air), Some(road), Some(start)) => Some((air, road, start.max(air))),
        (None, None, None) => None,
        _ => panic!("supply air, road and start together"),
    };
    let fills = ["fill_fl", "fill_fr", "fill_rl", "fill_rr"].map(option);
    let mut tyres = catalogue::historical(&spec, tyre, "tarmac", None).unwrap();
    for (t, fill) in tyres.iter_mut().zip(fills) {
        let p = t.thermal.as_mut().expect("replay needs thermal tyres for its temperature channels");
        if let Some((air, road, start)) = conditions {
            *p = p.on_stage(start, air, road);
        }
        // Keep the car's rated spring at the setup pressure even for a measured charge.
        let (kpa, reference_c) = if let Some(kpa) = fill {
            assert_ne!(inflation, "fixed");
            assert!(gas_ref.is_none(), "fill specifies the charge at start, gas_ref is redundant");
            let upper = t.reference_kpa * (1.0 + rerbr_tyre_model::pressure::DPI_LIMIT);
            assert!(kpa > 0.0 && kpa <= upper, "invalid initial fill {kpa} kPa, maximum {upper} kPa");
            (kpa, conditions.expect("fill needs a starting temperature").2)
        } else {
            (t.pressure_kpa, gas_ref.unwrap_or(p.data.reference_c))
        };
        p.inflation = match inflation {
            "fixed" => Inflation::Fixed,
            "start" => Inflation::AtStart { kpa, reference_c },
            "carcass" => Inflation::Carcass { kpa, reference_c },
            other => panic!("unknown inflation model {other}"),
        };
        if let Some(model) = text("skin") {
            // Estimated effective conduction paths from the earlier GT86 heat study.
            p.road_conduction /= 10.0;
            match model {
                "road" => (),
                "trial" => p.skin_path = p.data.depth / 12.0,
                _ => panic!("unknown skin model {model}"),
            }
        }
    }
    let mut tyres = catalogue::boxes(&tyres).into_iter().zip(&brakes);
    let tyres = std::array::from_fn(|i| {
        let (tyre, torque) = tyres.next().unwrap();
        let (b, axle) = (&spec.brakes, i / 2);
        let radius = b.disc_radius[axle].expect("the replayed cars state their discs") as f32;
        let mass = b.disc_mass[axle].map(|m| m as f32);
        let disc = Disc::new(radius, mass, b.disc_ventilated[axle].unwrap_or(true), START_C);
        let ambient = option("outside").unwrap_or(20.0) as f32;
        Box::new(Braked { tyre, torque: torque.clone(), disc, ambient, rolled: [0.0; 3] }) as Box<dyn Tyre>
    });
    let mut car = build_with(&spec, BuildOptions { tyres, ..Default::default() }).unwrap();
    for (requested, actual) in fills.into_iter().zip(car.tyre_pressures()) {
        if let Some(kpa) = requested {
            assert!((actual / 1000.0 - kpa as f32).abs() < 0.01, "initial fill differs from {kpa} kPa");
        }
    }
    let lock = spec.steering.steering_wheel_lock_rad.unwrap() as f32;
    let mut world = Road(option("grip").unwrap_or(1.0) as f32);
    let kp = option("kp").map_or(KP, |x| x as f32);
    let ki = option("ki").map_or(KI, |x| x as f32);
    let compliance = option("compliance").unwrap_or(0.0) as f32;
    // The pedals stay as logged and a force at the centre of gravity does all the holding: what it has to be is our pull's error.
    let by_force = text("hold") == Some("force");
    if let Some(c) = option("outside") {
        car.set_air(c as f32);
    }
    if let Some(m) = option("altitude") {
        car.set_altitude(m as f32);
    }
    let (mass, inertia) = (spec.mass.unwrap() as f32, spec.inertia.unwrap()[2] as f32);
    let (wheelbase, cg) = (spec.wheelbase.unwrap() as f32, spec.cg.as_ref().unwrap()[0] as f32);
    const CHANNELS: usize = 7 + 4 * 3 + 4 + 4 * 2 + 1 + 4 + 1;
    let mut out: Vec<f32> = Vec::with_capacity(rows.len() * CHANNELS);
    out.extend(std::array::from_fn::<f32, CHANNELS, _>(|i| if i == 6 { 1.0 } else { 0.0 }));
    let (mut running, mut held, mut t) = (false, [1.0f32; 4], rows[0][0]);
    let mut integral = [0.0f32; 3]; // on the brake, on the throttle, on neither: an engine off in its pull says nothing of the brakes
    let (mut lasting, mut on_real) = ([0.0f32; 2], 0.0f32);
    for pair in rows.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if !running && a[1] > GO {
            let rest = placed_pose(&car);
            car.place(rest);
            car.settle(STEP, &mut world, 1.0);
            car.place(CarPose { velocity: [0.0, -a[1], 0.0], position: rest.position, orientation: rest.orientation });
            (running, integral, held) = (true, [0.0; 3], [1.0; 4]);
            (lasting, on_real) = ([0.0; 2], 0.0);
        }
        let mut mean = [0.0f32; 3 + 4 * 2 + 1];
        let steps = ((b[0] - t) / STEP).ceil().max(1.0) as usize;
        for _ in 0..steps {
            if !running {
                break;
            }
            let k = ((t - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
            let [_, v, steer, throttle, brake, _, real_yaw, real_beta, aside, uphill, weight]: [f32; 11] =
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
            let before = car.pose();
            let error = v - before.speed();
            let (on, pedal, range) = match () {
                () if brake > 0.02 => (0, -brake, (-1.0, 0.0)),
                () if throttle > 0.05 => (1, throttle, (0.0, 1.0)),
                () => (2, throttle, (throttle, throttle)),
            };
            let asked = pedal + kp * error + integral[on];
            let pedal = if by_force { pedal } else { asked.clamp(range.0, range.1) };
            if by_force || on == 2 || pedal == asked {
                integral[on] = (integral[on] + ki * error * STEP).clamp(-0.5, 0.5);
            }
            let hold = mass * G * (asked - pedal);
            let wheels = car.wheels();
            let given = compliance * -(wheels[0].lateral_force + wheels[1].lateral_force);
            let side = (car.body().angular_velocity[2] * before.speed() / G).abs();
            let turning = ((side - TURNING[0]) / (TURNING[1] - TURNING[0])).clamp(0.0, 1.0);
            let rear_most = rear_slip + (rear_turn - rear_slip) * turning;
            for (i, (w, held)) in wheels.iter().zip(&mut held).enumerate() {
                let (most, share) = if i < 2 { (front_slip, share) } else { (rear_most, 1.0 - share) };
                let locking = w.on_ground && w.rim_speed < (1.0 - most) * w.contact_forward_speed;
                *held = if locking { *held * LET_OFF } else { (*held + GIVE_BACK).min(1.0) };
                brakes[i][0].set((-pedal).clamp(0.0, 1.0) * *held * torque * share / 2.0);
            }
            let gear = a[5].round();
            let shift = gear >= 1.0 && gear as i32 != car.drive().gear;
            let control = CarControl {
                throttle: pedal.clamp(0.0, 1.0),
                steering: ((steer - given) / lock).clamp(-1.0, 1.0),
                flags: if shift { 0x04 } else { 0 },
                gear: shift.then_some(gear as u32),
                ..Default::default()
            };
            // The weight less what the plane's own gravity gives, and the speed's hold, at the centre of gravity, along the path and
            // across it.
            let path = [before.velocity[0], before.velocity[1]]
                .map(|x| x / before.velocity[0].hypot(before.velocity[1]).max(1.0));
            let (pull, push) = (mass * G * STEP, hold * STEP);
            car.apply_impulse(
                before.to_world(car.body().cg),
                [
                    pull * (aside * path[1] - uphill * path[0]) + push * path[0],
                    pull * (-aside * path[0] - uphill * path[1]) + push * path[1],
                    pull * (1.0 - weight),
                ],
            );
            car.step(STEP, &control, &mut world);
            t += STEP;
            let p = car.pose();
            // The step takes a moment on a wheel's spin for one from outside the car. The calliper's is from inside: a pair of upright
            // impulses at the axles puts it back on the body, nose down.
            let nose_down = brakes.iter().map(|b| b[1].get()).sum::<f32>() * STEP / wheelbase;
            for (x, up) in [(wheelbase, -nose_down), (0.0, nose_down)] {
                let ahead = p.forward();
                let at = [p.position[0] + ahead[0] * x, p.position[1] + ahead[1] * x, p.position[2]];
                car.apply_impulse(at, [0.0, 0.0, up]);
            }
            // The body's right, along the ground (the contract's body x points left).
            let right = p.rotate([-1.0, 0.0, 0.0]);
            let across = |v: [f32; 3]| v[0] * right[0] + v[1] * right[1];
            mean[0] += -car.body().angular_velocity[2];
            mean[1] += (across(p.velocity) - across(before.velocity)) / STEP / G;
            let ahead = p.forward();
            let along = p.velocity[0] * ahead[0] + p.velocity[1] * ahead[1];
            mean[2] += across(p.velocity).atan2(along);
            for (i, w) in car.wheels().iter().enumerate() {
                mean[5 + i / 2] -= w.lateral_force;
                mean[7 + i / 2] += w.load;
                mean[9 + i / 2] += w.longitudinal_force;
            }
            mean[11] += hold;
            let on_both = !real_yaw.is_nan() && !real_beta.is_nan();
            if real_yaw.is_nan() || !on_both && on_real > 0.0 {
                lasting = [0.0; 2]; // what held the sideslip goes with it
            }
            on_real = if on_both { on_real + STEP } else { 0.0 };
            if real_yaw.is_nan() {
                continue;
            }
            // The body's origin, whose sideslip this is, stands over the rear axle.
            let turn = (real_yaw + car.body().angular_velocity[2]) / CLOSE;
            let aside =
                if on_both { mass * ((along * real_beta.tan() - across(p.velocity)) / CLOSE + cg * turn) } else { 0.0 };
            let front = (inertia * turn + aside * cg) / wheelbase;
            for (axle, (need, x)) in [(front, wheelbase), (aside - front, 0.0)].into_iter().enumerate() {
                lasting[axle] = (lasting[axle] + need * STEP / LASTING).clamp(-MOST, MOST);
                let push = lasting[axle] + need;
                mean[3 + axle] += push;
                let at = [p.position[0] + ahead[0] * x, p.position[1] + ahead[1] * x, 0.0];
                car.apply_impulse(at, [right[0] * push * STEP, right[1] * push * STEP, 0.0]);
            }
        }
        let mean = mean.map(|x| x / steps as f32);
        let [yaw, lat, beta] = [mean[0], mean[1], mean[2]];
        let speed = car.pose().speed();
        let w = car.wheels();
        // Wheel centres are already in the body frame. Projecting on world up would mix
        // heading and body attitude into the suspension roll.
        let roll = |l: usize, r: usize| {
            let (left, right) = (w[l].pose.centre(), w[r].pose.centre());
            let [x, y, z]: [f32; 3] = std::array::from_fn(|i| left[i] - right[i]);
            z.atan2(x.hypot(y))
        };
        let stopped = match running {
            false => 1.0,
            true if beta.abs() > SPUN => 2.0,
            true if (speed - b[1]).abs() > OFF_SPEED => 3.0,
            true if b[1] < STOP => 1.0,
            true => 0.0,
        };
        out.extend([speed, yaw, lat, beta, roll(0, 1), roll(2, 3), stopped]);
        out.extend(
            car.tread_reports().iter().flatten().flat_map(|r| [r.surface as f32, r.tread as f32, r.carcass as f32]),
        );
        out.extend(car.tyre_pressures().map(|p| p / 1000.0));
        out.extend_from_slice(&mean[3..11]);
        out.push(on_real);
        out.extend(car.wheels().iter().map(|w| w.rim_speed));
        out.push(mean[11]);
        running = stopped == 0.0;
        if !running {
            t = b[0];
        }
    }
    let bytes: Vec<u8> = out.iter().flat_map(|x| x.to_le_bytes()).collect();
    std::fs::write(&args[2], bytes).unwrap();
}
