//! Real rally drives on the physical car (ours, for `harness/rally_replay.py`): our car is steered along the path a real crew took,
//! at its speed and in its gears, and what it needs for that comes out: its sideslip, its wheels' slip, its pedals, and where it
//! cannot follow. The telemetry has neither steering nor yaw rate, so the steering here is a driver's: it turns the front tyres to
//! the slip angle that brings the car's course onto the path's. In a turn held for a while the sideslip does not hang on that
//! driver: the path asks for a side force, and the rear tyres stand at the angle where they give their share of it.
//!
//!   rally_replay CAR SURFACE TYRE TAG IN OUT [grip=1] [c_alpha=1] [air=20 road=30 start=60] [lock=0.3] [kr= kc= ke= ki= ahead= most=]
//!
//! CAR: a car.json or the folder of an installed pack. SURFACE: tarmac, gravel or snow (the car's variant and default setup).
//! TAG: the game's material. IN: rows of little-endian `f32`, evenly spaced: time (s), the path's speed (m/s; negative marks a place
//! not to start from), its course (rad, + left, unwrapped), the pedals (0-1), gear, engine speed (rad/s), the slope up along the
//! path and the slope down to its left (a banked left turn is positive).
//!
//! OUT, a row for each: what stopped the car there (0 nothing, 1 not driving, 2 off the path, 3 spun, 4 off its speed), its distance
//! to the left of the path, its course's error, speed, sideslip (at the centre of gravity, rad, + = nose left of the course), yaw
//! rate (+ left), the specific force on the body's forward and left axes (g; the road's slope and the body's lean in it, as an
//! accelerometer there reads), the mean rim speed, the front wheels' angle (+ left), the front and rear axle's slip angle (+ gives a
//! force to the left), throttle, brake, engine speed, gear, then front and rear: side force, load and drive force (N), the front and
//! the rear rims' speed, the help to the left and ahead (g), then as the row ends the heading (rad, + left) and the centre of
//! gravity's place (m, from where the car was last set down).
use rbr_car_spec::car::Car as Spec;
use rerbr_car_contract::{CarControl, CarPhysics, CarPose, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_physics::support::{placed_pose, STEP};
use rerbr_car_physics::{build_with, catalogue, BuildOptions};
use rerbr_car_tests::Road;
use rerbr_tyre_model::catalogue::by_name;
use std::path::Path;

const G: f32 = 9.80665;
const IN: usize = 9;
const OUT: usize = 29;
/// Off the path by this (m), spun past this sideslip (rad), off the speed by this (m/s).
const AWAY: f32 = 8.0;
const SPUN: f32 = 1.05;
const OFF_SPEED: f32 = 8.0;
/// Past this far from the path (m) and off the speed (m/s) a force through the centre of gravity, which turns the car neither way,
/// brings it back: what the tyres and the engine could not do. It is written out, so that nothing is scored where it acts.
const ROOM: f32 = 1.0;
const SLACK: f32 = 0.7;
/// The road wheels turn no faster than this, rad/s: 1000 deg/s of a steering wheel at 13:1.
const HANDS: f32 = 1.35;

struct Ground(Road, f32);

impl WorldQuery for Ground {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        self.0.ground(from, dir, len)
    }

    fn surface(&self, tag: u32) -> SurfaceRead {
        let s = self.0.surface(tag);
        SurfaceRead { friction_static: s.friction_static * self.1, friction_kinetic: s.friction_kinetic * self.1, ..s }
    }
}

fn wrap(x: f32) -> f32 {
    (x + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let option = |name: &str| {
        args[6..].iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('=')).map(|x| x.parse::<f32>().unwrap())
    };
    let path = Path::new(&args[0]);
    let spec = if path.is_dir() {
        rbr_ngp_car::import(&args[0], &rbr_ngp_car::read_dir(path).unwrap()).unwrap().car
    } else {
        Spec::read(path).unwrap()
    };
    let (surface, tag) = (args[1].as_str(), args[3].parse().unwrap());
    let mut ty = by_name(&args[2]).unwrap().clone();
    if let Some(x) = option("c_alpha") {
        ty.brush.c_alpha *= f64::from(x);
    }
    if let Some(dir) = std::env::var_os("RBR_ENGINE_CACHE") {
        rbr_engine::set_calibration_cache(dir);
    }
    let variant = spec.variant_for(surface).map(str::to_owned);
    let setup = spec.default_setup_for(surface).map(str::to_owned);
    let mut tyres = catalogue::sized_on(&spec, &ty, surface, setup.as_deref()).unwrap();
    let (air, road, start) =
        (option("air").unwrap_or(20.0), option("road").unwrap_or(30.0), option("start").unwrap_or(60.0));
    for t in &mut tyres {
        if let Some(p) = t.thermal.as_mut() {
            *p = p.on_stage(start.into(), air.into(), road.into());
        }
    }
    let options = BuildOptions { tyres: catalogue::boxes(&tyres), variant, setup, ..Default::default() };
    let mut car = build_with(&spec, options).unwrap();
    car.set_air(air);
    let mut world = Ground(Road(tag), option("grip").unwrap_or(1.0));
    let locking = option("lock").unwrap_or(0.3);
    let (kr, kc, ke, ki) = (
        option("kr").unwrap_or(0.25),
        option("kc").unwrap_or(3.0),
        option("ke").unwrap_or(2.0),
        option("ki").unwrap_or(1.5),
    );
    let (ahead, most) = (option("ahead").unwrap_or(0.1), option("most").unwrap_or(0.30));
    let mass = car.total_mass();

    let bytes = std::fs::read(&args[4]).unwrap();
    let rows: Vec<[f32; IN]> = bytes
        .chunks_exact(4 * IN)
        .map(|r| std::array::from_fn(|i| f32::from_le_bytes(r[4 * i..4 * i + 4].try_into().unwrap())))
        .collect();
    let dt = rows[1][0] - rows[0][0];
    let at = |t: f32, i: usize| {
        let x = ((t - rows[0][0]) / dt).clamp(0.0, rows.len() as f32 - 1.001);
        let (k, f) = (x as usize, x.fract());
        rows[k][i].abs().copysign(if i == 1 { 1.0 } else { rows[k][i] }) * (1.0 - f)
            + rows[k + 1][i].abs().copysign(if i == 1 { 1.0 } else { rows[k + 1][i] }) * f
    };
    let mut out: Vec<f32> = Vec::with_capacity(rows.len() * OUT);
    let blank: [f32; OUT] = std::array::from_fn(|i| if i == 0 { 1.0 } else { 0.0 });
    out.extend(blank);
    let (mut running, mut wait) = (false, 0usize);
    // Along and across from the path, the speed hold's and the steering's integrals, the brakes let off, the wheel,
    // the gear asked for.
    let (mut behind, mut left, mut integral, mut turned, mut held) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 1.0f32);
    let (mut hands, mut gear, mut logged, mut ratio) = (0.0f32, 1i32, 0i32, 0.3f32);
    // The game's step, stretched so that a whole number of them fills a row: 7.14 ms for 50.
    let steps = (dt / STEP).round() as usize;
    let step = dt / steps as f32;
    let top = car.top_gear();
    for (k, row) in rows.iter().enumerate().skip(1) {
        let before = rows[k - 1];
        let pick = |car: &rerbr_car_physics::Car, row: &[f32; IN]| {
            (1..=top)
                .min_by(|a, b| {
                    let off = |g: i32| (car.gearbox_input_at(g, row[1].abs()) / row[6].max(50.0)).ln().abs();
                    off(*a).total_cmp(&off(*b))
                })
                .unwrap()
        };
        if !running {
            wait = wait.saturating_sub(1);
            // Starts on a straight: the path turns less than 0.02 rad over the next 0.5 s.
            let next = &rows[k..(k + 10).min(rows.len())];
            if wait == 0
                && next.len() == 10
                && next.iter().all(|r| r[1] > 10.0)
                && (next[9][2] - row[2]).abs() < 0.02
                && row[5] >= 1.0
            {
                let rest = placed_pose(&car);
                car.place(rest);
                car.settle(STEP, &mut world, 0.5);
                let (sin, cos) = ((row[2] + std::f32::consts::FRAC_PI_2) / 2.0).sin_cos();
                car.place(CarPose {
                    velocity: [row[1] * row[2].cos(), row[1] * row[2].sin(), 0.0],
                    position: [0.0, 0.0, rest.position[2]],
                    orientation: [0.0, 0.0, sin, cos],
                });
                (running, behind, left, integral, turned, held, hands, logged) =
                    (true, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0);
                gear = pick(&car, row);
            }
            out.extend(blank);
            continue;
        }
        if row[5].round() as i32 != logged && row[5] >= 1.0 {
            logged = row[5].round() as i32;
            gear = pick(&car, row);
        }
        let mut mean = [0.0f32; OUT];
        let mut last = [0.0f32; 3];
        for i in 0..steps {
            let t = before[0] + dt * i as f32 / steps as f32;
            let p = car.pose();
            let b = car.body();
            let omega = b.angular_velocity;
            let course = p.velocity[1].atan2(p.velocity[0]);
            let speed = p.velocity[0].hypot(p.velocity[1]);
            let v = at(t, 1);
            // The path where the car is along it.
            let here = t - behind / v.max(5.0);
            let want = at(here, 2);
            let turn = (at(here + ahead + 0.05, 2) - at(here + ahead - 0.05, 2)) / 0.1;
            let error = wrap(course - want);
            behind += (v - speed * error.cos()) * step;
            left += speed * error.sin() * step;
            // The speed hold.
            let off = v - speed;
            integral = (integral + 0.25 * off * step).clamp(-0.5, 0.5);
            let push = 0.8 * off + integral + 0.1 * behind.clamp(-2.0, 2.0);
            let (mut throttle, mut brake) = (at(t, 3), at(t, 4));
            if push > 0.0 {
                let free = push.min(brake);
                brake -= free;
                throttle += push - free;
            } else {
                let free = (-push).min(throttle);
                throttle -= free;
                brake += -push - free;
            }
            let wheels = car.wheels();
            let slipping =
                wheels.iter().any(|w| w.on_ground && w.rim_speed < (1.0 - locking) * w.contact_forward_speed);
            held = if slipping { held * 0.9 } else { (held + 0.02).min(1.0) };
            // The front axle's way over the ground against the body, and the wheels' angle.
            let forward = p.forward();
            let heading = forward[1].atan2(forward[0]);
            let hub = |i: usize| wheels[i].pose.centre();
            let middle = |a: usize| [(hub(a)[0] + hub(a + 1)[0]) / 2.0, (hub(a)[1] + hub(a + 1)[1]) / 2.0];
            let (front, rear) = (-middle(0)[1], -middle(2)[1]);
            let beside = -speed * wrap(heading - course).sin(); // the origin's speed to the left
            let on = speed * wrap(heading - course).cos();
            let way = |x: f32| (beside + omega[2] * x).atan2(on.max(1.0));
            let angle = |i: usize| {
                let a = wheels[i].pose.axle;
                let s = if i == 0 { 1.0 } else { -1.0 };
                (s * a[1]).atan2(s * a[0])
            };
            let steer = (angle(0) + angle(1)) / 2.0;
            // The driver: the yaw rate that brings the course back onto the path, by the front tyres' slip angle.
            let asked = turn - kc * error - ke * (left / speed.max(5.0)).clamp(-0.3, 0.3);
            let miss = asked - omega[2];
            turned = (turned + ki * miss * kr * step * 4.0).clamp(-most, most);
            let slip = (turned + kr * miss).clamp(-most, most);
            let goal = (way(front) + slip).clamp(-0.6, 0.6);
            let moved = (goal - steer).clamp(-HANDS * 0.02, HANDS * 0.02) / 0.02;
            if hands.abs() > 0.05 && steer.abs() > 0.01 {
                ratio = (ratio + 0.01 * ((steer / -hands).clamp(0.2, 0.9) - ratio)).clamp(0.2, 0.9);
            }
            hands = (hands - moved * step / ratio).clamp(-1.0, 1.0);
            let shift = gear != car.drive().gear;
            let control = CarControl {
                throttle: throttle.clamp(0.0, 1.0),
                brake: brake.clamp(0.0, 1.0) * held,
                steering: hands,
                flags: if shift { 0x04 } else { 0 },
                gear: shift.then_some(gear as u32),
                ..Default::default()
            };
            let uphill = at(t, 7);
            // The help, in g: to the left and ahead.
            let out = left - left.clamp(-ROOM, ROOM);
            let aside = if out == 0.0 { 0.0 } else { (-(6.0 * out + 4.0 * speed * error.sin()) / G).clamp(-1.0, 1.0) };
            let aside = if aside * out > 0.0 { 0.0 } else { aside };
            let on_ahead = ((off - off.clamp(-SLACK, SLACK)) * 4.0 / G).clamp(-1.0, 1.0);
            let down = at(t, 8);
            let (pull, side) = (mass * G * step * (on_ahead - uphill), mass * G * step * (aside + down));
            let (sin, cos) = course.sin_cos();
            car.apply_impulse(p.to_world(b.cg), [pull * cos - side * sin, pull * sin + side * cos, 0.0]);
            let cg = b.cg;
            let speed_at_cg = |p: &CarPose, w: [f32; 3]| {
                let r =
                    p.rotate([w[1] * cg[2] - w[2] * cg[1], w[2] * cg[0] - w[0] * cg[2], w[0] * cg[1] - w[1] * cg[0]]);
                [p.velocity[0] + r[0], p.velocity[1] + r[1], p.velocity[2] + r[2]]
            };
            let v0 = speed_at_cg(&p, omega);
            car.step(step, &control, &mut world);
            let q = car.pose();
            let w1 = car.body().angular_velocity;
            let v1 = speed_at_cg(&q, w1);
            // What the tyres and the air did: the change less the slope's pull and the help.
            let force = [
                (v1[0] - v0[0]) / step - G * ((on_ahead - uphill) * cos - (aside + down) * sin),
                (v1[1] - v0[1]) / step - G * ((on_ahead - uphill) * sin + (aside + down) * cos),
                (v1[2] - v0[2]) / step + G,
            ];
            let (f, l) = (q.forward(), q.rotate([1.0, 0.0, 0.0]));
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let wheels = car.wheels();
            let heading = f[1].atan2(f[0]);
            let add = [
                0.0,
                left,
                error,
                v1[0].hypot(v1[1]),
                wrap(heading - v1[1].atan2(v1[0])),
                w1[2],
                dot(force, f) / G,
                dot(force, l) / G,
                wheels.iter().map(|w| w.rim_speed).sum::<f32>() / 4.0,
                steer,
                steer - way(front),
                -way(rear),
                control.throttle,
                control.brake,
                car.drive().engine_speed,
                car.drive().gear as f32,
                wheels[0].lateral_force + wheels[1].lateral_force,
                wheels[2].lateral_force + wheels[3].lateral_force,
                wheels[0].load + wheels[1].load,
                wheels[2].load + wheels[3].load,
                wheels[0].longitudinal_force + wheels[1].longitudinal_force,
                wheels[2].longitudinal_force + wheels[3].longitudinal_force,
                (wheels[0].rim_speed + wheels[1].rim_speed) / 2.0,
                (wheels[2].rim_speed + wheels[3].rim_speed) / 2.0,
                aside,
                on_ahead,
                0.0,
                0.0,
                0.0,
            ];
            last = [heading, q.to_world(b.cg)[0], q.to_world(b.cg)[1]];
            for (m, a) in mean.iter_mut().zip(add) {
                *m += a / steps as f32;
            }
        }
        mean[OUT - 3..].copy_from_slice(&last);
        mean[0] = match () {
            () if row[1].abs() < 5.0 => 1.0,
            () if mean[1].abs() > AWAY => 2.0,
            () if mean[4].abs() > SPUN => 3.0,
            () if (mean[3] - row[1].abs()).abs() > OFF_SPEED || behind.abs() > 15.0 => 4.0,
            () => 0.0,
        };
        if mean.iter().any(|x| !x.is_finite()) {
            mean = blank;
            mean[0] = 3.0;
        }
        out.extend(mean);
        if mean[0] != 0.0 {
            (running, wait) = (false, (1.0 / dt) as usize);
        }
    }
    let bytes: Vec<u8> = out.iter().flat_map(|x| x.to_le_bytes()).collect();
    std::fs::write(&args[5], bytes).unwrap();
}
