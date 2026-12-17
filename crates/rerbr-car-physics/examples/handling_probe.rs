//! Handling probe (ours): a spec car on the catalogue's tyre on the flat plane through the closeness tests'
//! manoeuvres, reporting what the pad metrics leave out: roll, the wheels' loads and the lateral g at which the inner
//! wheels unload, wheel lock order, sideslip and heading change, the tread temperatures and grip factors.
//!
//!   handling_probe SPEC.json KIND KMH AMP [EXTRA]       (`--manoeuvre`'s KIND,KMH,AMP,EXTRA; `brake-in-turn` with
//!                                                        a tiny AMP is a straight stop, EXTRA the pedal)
//!   handling_probe SPEC.json tilt DEGREES MU            (the car parked sideways on a slope, friction x MU: the
//!                                                        angle it tips over at, a tilt table)
//!   handling_probe SPEC.json figures                    (the engineering figures of the car at rest: loads, ride
//!                                                        frequencies, roll stiffness, CG, brake split, gears;
//!                                                        `rerbr_car_physics::figures`)
//!   handling_probe SPEC.json lfb KMH AMP BIASES PEDALS   (left-foot braking: a steady circle at a held throttle,
//!                                                        then the brake at each pedal with the throttle kept, at
//!                                                        each brake bias; comma lists)
//!
//! `SURFACE=gravel` picks the gravel variant and the catalogue's gravel tyre; the plane is hard (no soil) at the
//! pad's tarmac friction.
use rerbr_car_contract::{CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_tests::manoeuvre::Manoeuvre;
use rerbr_car_tests::schedules::run_pad;
use rerbr_tyre_model::wheel::{Force, Input, Tyre};
use std::{cell::RefCell, rc::Rc};

/// A tyre that logs the inclination's sine of each contact it is given (the physical car's, to the ground normal),
/// to read the outer front wheel's camber at the peak.
struct Spy {
    inner: Box<dyn Tyre>,
    log: Rc<RefCell<Vec<f32>>>,
}
impl Tyre for Spy {
    fn reset(&mut self) {
        self.inner.reset();
    }
    fn contact(&mut self, x: &Input) -> Force {
        self.log.borrow_mut().push(x.camber_sin);
        self.inner.contact(x)
    }
    fn loaded_radius(&self, load: f32, radius: f32) -> f32 {
        self.inner.loaded_radius(load, radius)
    }
    fn vertical_force(&self, deflection: f32, radius: f32) -> f32 {
        self.inner.vertical_force(deflection, radius)
    }
    fn set_vertical_spring(&mut self, stiffness: f64) {
        self.inner.set_vertical_spring(stiffness);
    }
    fn tread_report(&self) -> Option<rerbr_tyre_model::tread::Report> {
        self.inner.tread_report()
    }
    fn rim_heat(&mut self, watts: f64) {
        self.inner.rim_heat(watts);
    }
    fn renew(&mut self) {
        self.inner.renew();
    }
}

/// A plane through the origin tilted `angle` about the world y axis (the car's roll axis when it faces -y):
/// the slope falls towards +x, `mu` the friction level scale.
struct Plane {
    angle: f32,
    mu: f32,
}
impl WorldQuery for Plane {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        let n = [self.angle.sin(), 0.0, self.angle.cos()];
        let denom = dir[0] * n[0] + dir[2] * n[2];
        if denom >= 0.0 || len < 0.0 {
            return None;
        }
        let t = -(from[0] * n[0] + from[2] * n[2]) / denom;
        if t < 0.0 || t > len {
            return None;
        }
        Some(GroundHit {
            point: [from[0] + dir[0] * t, from[1] + dir[1] * t, from[2] + dir[2] * t],
            normal: n,
            surface_tags: [37, 37],
            surface_blend: 0.0,
            wetness: 0.0,
            soil_depth: 0.0,
        })
    }
    fn surface(&self, _tag: u32) -> SurfaceRead {
        SurfaceRead { class: 37, friction_static: 1.3 * self.mu, friction_kinetic: 1.04 * self.mu, wetness: 0.0 }
    }
}

fn catalogue(spec: &rbr_car_spec::car::Car, kind: u32, surface: &str) -> [Box<dyn Tyre>; 4] {
    let variant = spec.variant_for(surface).map(str::to_owned);
    let setup =
        variant.as_ref().filter(|v| spec.setups.contains_key(&format!("default-{v}"))).map(|v| format!("default-{v}"));
    let spec = spec.resolve(variant.as_deref(), setup.as_deref()).unwrap();
    let ty = rerbr_tyre_model::catalogue::for_kind(kind);
    let reference = ty.reference_size();
    std::array::from_fn(|i| {
        let axle = &spec.tyres[i / 2];
        let tread = axle.tread_width.filter(|w| *w > 0.0);
        let width = axle.width.filter(|w| *w > 0.0).or(tread.map(|t| t / ty.reference.tread_ratio));
        let radius = axle.radius.or(spec.tyre_radius).filter(|r| *r > 0.0);
        let size = match (width, radius) {
            (None, None) => reference,
            _ => rerbr_tyre_model::catalogue::Size {
                width: width.unwrap_or(reference.width),
                radius: radius.unwrap_or(reference.radius),
                rim_radius: axle.rim_radius,
                tread_width: tread,
                vertical_stiffness: axle.vertical_stiffness,
            },
        };
        let t = ty.build(&size);
        let brush = match &t.loose {
            Some(loose) => rerbr_tyre_model::wheel::Brush::with_loose(t.compound, loose.clone()),
            None => rerbr_tyre_model::wheel::Brush::new(t.compound),
        };
        Box::new(match t.thermal {
            Some(params) => brush.with_thermal(params),
            None => brush,
        }) as Box<dyn Tyre>
    })
}

fn surface() -> String {
    std::env::var("SURFACE").unwrap_or_else(|_| "tarmac".into())
}
fn kind_of() -> u32 {
    if surface() == "gravel" {
        4
    } else {
        0
    }
}

/// The car's figures at rest (`figures`): every field, the axles side by side.
fn print_figures(spec: &rbr_car_spec::car::Car) {
    let mut car = rerbr_car_physics::build_with(
        spec,
        rerbr_car_physics::BuildOptions {
            tyres: catalogue(spec, kind_of(), &surface()),
            engine: "curve".into(),
            variant: spec.variant_for(&surface()).map(str::to_owned),
            ..Default::default()
        },
    )
    .unwrap();
    let f = rerbr_car_physics::figures::figures(&mut car);
    let [fl, fr, rl, rr] = f.static_load;
    println!("static load N           LF {fl:.0}  RF {fr:.0}  LR {rl:.0}  RR {rr:.0}");
    println!("front weight share      {:.4}", f.front_weight_share);
    println!("CG height m             {:.4}", f.cg_height);
    println!("wheelbase m             {:.4}", f.wheelbase);
    println!("static stability factor {:.3}", f.static_stability_factor);
    let [a, b] = &f.axles;
    println!("{:<24}{:>12}{:>12}", "", "front", "rear");
    let row = |name: &str, x: f32, y: f32| println!("{name:<24}{x:>12.3}{y:>12.3}");
    row("track m", a.track, b.track);
    row("wheel rate N/m", a.wheel_rate, b.wheel_rate);
    row("sprung mass kg", a.sprung_mass, b.sprung_mass);
    row("tyre rate N/m", a.tyre_rate, b.tyre_rate);
    row("ride rate N/m", a.ride_rate, b.ride_rate);
    row("ride frequency Hz", a.ride_frequency, b.ride_frequency);
    row("roll springs N.m/rad", a.roll_stiffness_springs, b.roll_stiffness_springs);
    row("roll bar N.m/rad", a.roll_stiffness_bar, b.roll_stiffness_bar);
    row("roll total N.m/rad", a.roll_stiffness, b.roll_stiffness);
    row("brake torque N.m", a.brake_torque, b.brake_torque);
    println!(
        "helper engaged          front {} rear {};  bump stop on: front {} rear {};  twist beam: front {} rear {}",
        a.helper_engaged, b.helper_engaged, a.bump_stop_engaged, b.bump_stop_engaged, a.twist_beam, b.twist_beam
    );
    println!("front roll share        {:.4}", f.front_roll_share);
    println!("brake front share (set) {:.4}", f.brake_front_share);
    for (g, share) in rerbr_car_physics::figures::BRAKE_DECELERATIONS_G.iter().zip(f.ideal_brake_front_share) {
        println!("brake front share ideal {share:.4} at {g} g");
    }
    let speeds: Vec<String> = f.gear_speed_at_limit_kmh.iter().map(|v| format!("{v:.1}")).collect();
    println!("km/h at the limiter     {}", speeds.join(" "));
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let spec = rbr_car_spec::car::Car::from_json(&text).unwrap();
    if a[2] == "figures" {
        return print_figures(&spec);
    }
    if a[2] == "tilt" {
        return tilt(&spec, a[3].parse().unwrap(), a[4].parse().unwrap());
    }
    if a[2] == "lfb" {
        let list = |s: &str| s.split(',').map(|x| x.parse().unwrap()).collect::<Vec<f32>>();
        return lfb(&spec, a[3].parse().unwrap(), a[4].parse().unwrap(), &list(&a[5]), &list(&a[6]));
    }
    let man: Manoeuvre = a[2..].join(",").parse().unwrap();
    let logs: [Rc<RefCell<Vec<f32>>>; 4] = std::array::from_fn(|_| Rc::default());
    let mut spied = catalogue(&spec, kind_of(), &surface()).into_iter().zip(&logs);
    let tyres: [Box<dyn Tyre>; 4] = std::array::from_fn(|_| {
        spied.next().map(|(inner, log)| Box::new(Spy { inner, log: log.clone() }) as _).unwrap()
    });
    let mut car = rerbr_car_physics::build_with(
        &spec,
        rerbr_car_physics::BuildOptions {
            tyres,
            engine: "curve".into(),
            variant: spec.variant_for(&surface()).map(str::to_owned),
            ..Default::default()
        },
    )
    .unwrap();
    let dt = rerbr_car_physics::support::STEP;
    let mut world = Plane { angle: 0.0, mu: 1.0 };
    car.place(rerbr_car_physics::support::placed_pose(&car));
    car.settle(dt, &mut world, 2.0);
    let trace = run_pad(&mut car, &mut world, dt, man, 0.0);
    let run = trace.run();
    let (mut gmax, mut roll_max, mut lift_steps, mut beta_max, mut wheels_up) =
        (0.0f64, 0.0f64, 0usize, 0.0f64, [0usize; 4]);
    let mut min_load = [f64::MAX; 4];
    // The first run-time (s) each wheel's rim speed fell under 15 % of the car's speed (locked), and the lowest ratio.
    let (mut locked, mut low_ratio) = ([None::<f64>; 4], [f64::MAX; 4]);
    let mut yaw_dev = 0.0f64;
    // The lateral g at which the lighter rear wheel first falls under 50 N, and the front's, and the loads at 1 g.
    let (mut lift_rear_g, mut lift_front_g, mut at_one_g) = (None::<f64>, None::<f64>, None::<[f64; 4]>);
    // The wheels' inclination to the road at the peak lateral g, deg (the tyre's sign: negative leans in), front outer
    // and inner, rear outer and inner; the run's samples are the last contacts logged.
    let mut at_peak = (0.0f64, None::<[f64; 4]>);
    for (i, s) in run.iter().enumerate() {
        let log = |w: usize| {
            let l = logs[w].borrow();
            l.get((l.len() + i).wrapping_sub(run.len())).map(|c| f64::from(*c).asin().to_degrees())
        };
        if s.g.abs() > at_peak.0 {
            // Left turn: the right wheels are the outer ones.
            let side = if s.g > 0.0 { [1, 0, 3, 2] } else { [0, 1, 2, 3] };
            let c: Vec<Option<f64>> = side.iter().map(|&w| log(w)).collect();
            at_peak = (s.g.abs(), c.iter().all(Option::is_some).then(|| std::array::from_fn(|k| c[k].unwrap())));
        }
        let gl = s.g.abs();
        if lift_rear_g.is_none() && s.v > 5.0 && s.load[2].min(s.load[3]) < 50.0 {
            lift_rear_g = Some(gl);
        }
        if lift_front_g.is_none() && s.v > 5.0 && s.load[0].min(s.load[1]) < 50.0 {
            lift_front_g = Some(gl);
        }
        if at_one_g.is_none() && gl >= 1.0 {
            at_one_g = Some(s.load);
        }
        for w in 0..4 {
            if s.v > 8.0 {
                let ratio = s.rim[w] / s.v;
                low_ratio[w] = low_ratio[w].min(ratio);
                if ratio < 0.15 && locked[w].is_none() {
                    locked[w] = Some(s.since.unwrap_or(0.0));
                }
            }
        }
        yaw_dev = yaw_dev.max((s.yaw - run[0].yaw).abs());
        gmax = gmax.max(s.g.abs());
        beta_max = beta_max.max(s.beta.abs());
        let left = s.pose.rotate([1.0, 0.0, 0.0]);
        roll_max = roll_max.max(f64::from(left[2]).asin().abs().to_degrees());
        let mut any = false;
        for w in 0..4 {
            min_load[w] = min_load[w].min(s.load[w]);
            if s.load[w] < 1.0 && s.v > 5.0 {
                wheels_up[w] += 1;
                any = true;
            }
        }
        lift_steps += usize::from(any);
    }
    println!(
        "{:?} {:.0} km/h amp {}: steps {} peak |g| {:.4}  max roll {:.2} deg  max |beta| {:.1} deg  steps with a wheel unloaded {} (fl fr rl rr {:?})  min loads {:.0} {:.0} {:.0} {:.0}",
        man.kind, man.speed * 3.6, man.amp, run.len(), gmax, roll_max, beta_max, lift_steps, wheels_up,
        min_load[0], min_load[1], min_load[2], min_load[3]
    );
    println!(
        "rim/v lowest fl fr rl rr {:.2} {:.2} {:.2} {:.2}; locked (<0.15) at s {:?}  max heading change {:.1} deg",
        low_ratio[0],
        low_ratio[1],
        low_ratio[2],
        low_ratio[3],
        locked.map(|l| l.map(|t| (t * 100.0).round() / 100.0)),
        yaw_dev.to_degrees()
    );
    println!(
        "inner rear unloaded (<50 N) from {:?} g, inner front from {:?} g; loads when 1 g first reached {:?}",
        lift_rear_g.map(|g| (g * 100.0).round() / 100.0),
        lift_front_g.map(|g| (g * 100.0).round() / 100.0),
        at_one_g.map(|l| l.map(|x| x.round()))
    );
    if let Some([fo, fi, ro, ri]) = at_peak.1 {
        println!(
            "camber to the road at the peak |g| {:.3}: front outer {fo:.2} inner {fi:.2} deg, rear outer {ro:.2} inner {ri:.2} deg",
            at_peak.0
        );
    }
    // The braking: from the first step the pedal is past half to the speed under 1 m/s (or the run's end).
    let braking = run.iter().enumerate().skip_while(|(_, s)| s.brk <= 0.5).map(|(i, _)| i).next();
    if let Some(i0) = braking {
        let stop = run[i0..].iter().position(|s| s.v < 1.0).map_or(run.len() - 1, |p| i0 + p);
        let distance: f64 = (i0..stop).map(|i| run[i].v * (run[i + 1].t - run[i].t)).sum();
        println!(
            "braking from {:.1} m/s: {:.2} s, {:.1} m to {:.1} m/s, peak |g long| {:.3}",
            run[i0].v,
            run[stop].t - run[i0].t,
            distance,
            run[stop].v,
            run[i0..=stop].iter().map(|s| s.gl.abs()).fold(0.0, f64::max)
        );
    }
    let t = car.tread_reports();
    println!(
        "tread C / grip: {}",
        t.iter()
            .map(|r| r.map_or("-".into(), |r| format!("{:.0}/{:.3}", r.tread, r.grip)))
            .collect::<Vec<_>>()
            .join("  ")
    );
}

/// The car parked sideways on a slope of `deg` degrees (brakes and handbrake on, friction scaled by `mu`): the roll
/// angle against the slope after 4 s and whether the uphill wheels carry load.
fn tilt(spec: &rbr_car_spec::car::Car, deg: f32, mu: f32) {
    let tyres = catalogue(spec, kind_of(), &surface());
    let mut car = rerbr_car_physics::build_with(
        spec,
        rerbr_car_physics::BuildOptions {
            tyres,
            engine: "curve".into(),
            variant: spec.variant_for(&surface()).map(str::to_owned),
            ..Default::default()
        },
    )
    .unwrap();
    let angle = deg.to_radians();
    let mut world = Plane { angle, mu };
    let h = car.origin_height_at_init();
    let q = [0.0, (angle / 2.0).sin(), 0.0, (angle / 2.0).cos()];
    let n = [angle.sin(), 0.0, angle.cos()];
    car.place(rerbr_car_contract::CarPose { position: [n[0] * h, 0.0, n[2] * h], orientation: q, velocity: [0.0; 3] });
    let hold = rerbr_car_contract::CarControl { brake: 1.0, handbrake: 1.0, ..Default::default() };
    let dt = rerbr_car_physics::support::STEP;
    let mut peak_uphill_loss = 0.0f32;
    for k in 0..(6.0 / dt) as usize {
        car.step(dt, &hold, &mut world);
        if k as f32 * dt > 2.0 {
            let w = car.wheels();
            peak_uphill_loss = peak_uphill_loss
                .max(1.0 - (w[1].load + w[3].load) / (w[0].load + w[1].load + w[2].load + w[3].load).max(1.0));
        }
    }
    let p = car.pose();
    let left = p.rotate([1.0, 0.0, 0.0]);
    let up = p.rotate([0.0, 0.0, 1.0]);
    let w = car.wheels();
    println!(
        "slope {deg:.0} deg mu x{mu}: body up vector vs slope normal {:.1} deg; speed {:.2} m/s; loads (downhill side first, left wheels are downhill... fl fr rl rr) {:.0} {:.0} {:.0} {:.0}; left axis z {:.2}",
        (up[0] * n[0] + up[2] * n[2]).clamp(-1.0, 1.0).acos().to_degrees(),
        p.speed(),
        w[0].load, w[1].load, w[2].load, w[3].load, left[2]
    );
}

/// Left-foot braking: `lift-in-turn`'s steady circle at `kmh` and steering `amp`, then from the run's start the brake
/// ramped to each pedal over 0.1 s with the circle's throttle held, at each brake bias (front share). Prints the yaw
/// rate, sideslip, path curvature, lateral g and speed through the run against the same run with no brake.
fn lfb(spec: &rbr_car_spec::car::Car, kmh: f32, amp: f32, biases: &[f32], pedals: &[f32]) {
    use rerbr_car_tests::schedules::pedal;
    use rerbr_car_tests::{Kind, Manoeuvre, Pad, PadSense};
    let dt = rerbr_car_physics::support::STEP;
    let per = (0.007 / dt).round().max(1.0) as u32;
    let marks = [0.0f32, 0.25, 0.5, 1.0, 1.5, 2.0];
    // `THROTTLE=x`: the throttle goes to x with the brake (0 a plain brake in the turn), else the circle's is kept.
    let throttle = std::env::var("THROTTLE").ok().map(|x| x.parse::<f32>().unwrap());
    for &bias in biases {
        let mut spec = spec.clone();
        spec.brakes.front_share = Some(f64::from(bias));
        for &brake in std::iter::once(&0.0).chain(pedals) {
            let tyres = catalogue(&spec, kind_of(), &surface());
            let mut car = rerbr_car_physics::build_with(
                &spec,
                rerbr_car_physics::BuildOptions {
                    tyres,
                    engine: "realistic".into(),
                    variant: spec.variant_for(&surface()).map(str::to_owned),
                    ..Default::default()
                },
            )
            .unwrap();
            let mut world = Plane { angle: 0.0, mu: 1.0 };
            car.place(rerbr_car_physics::support::placed_pose(&car));
            car.settle(dt, &mut world, 2.0);
            let mut pad = Pad::new(Manoeuvre { kind: Kind::LiftInTurn, speed: kmh / 3.6, amp, extra: 1.0 });
            let (mut held, mut prev) = (None::<f32>, None::<(f32, f32)>);
            let mut rows = Vec::new();
            let (mut beta_max, mut r_max, mut rear_ratio) = (0.0f32, 0.0f32, f32::MAX);
            // The heading turned and the distance run since the run's start.
            let (mut turned, mut run) = (0.0f32, 0.0f32);
            for step in (100_000u32..).take((120.0 / dt) as usize) {
                let drive = car.drive();
                let sense = PadSense { pose: car.pose(), gear: drive.gear, engine: drive.engine_speed };
                let limit = if drive.rev_limit > 0.0 { drive.rev_limit } else { f32::INFINITY };
                let c = pad.control(step, per, limit, &sense);
                let mut control = rerbr_car_contract::CarControl {
                    throttle: pedal(c.throttle),
                    brake: pedal(c.brake),
                    steering: c.steering,
                    flags: c.flags,
                    ..Default::default()
                };
                let since = pad.since();
                if let Some(t) = since {
                    let h = *held.get_or_insert(c.throttle);
                    let ramp = (t / 0.1).min(1.0);
                    control.throttle = pedal(throttle.map_or(h, |x| h + (x - h) * ramp));
                    control.brake = pedal(brake * ramp);
                }
                car.step(dt, &control, &mut world);
                let p = car.pose();
                let f = p.forward();
                let (yaw, course) = (f[1].atan2(f[0]), p.velocity[1].atan2(p.velocity[0]));
                let wrap = |x: f32| (x + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                if let (Some(t), Some((y0, c0))) = (since, prev) {
                    let v = p.speed();
                    let r = wrap(yaw - y0) / dt;
                    let k = wrap(course - c0) / dt / v.max(0.1);
                    let beta = wrap(yaw - course).to_degrees();
                    turned += wrap(yaw - y0).abs();
                    run += v * dt;
                    beta_max = beta_max.max(beta.abs());
                    r_max = r_max.max(r.abs().to_degrees());
                    if v > 5.0 {
                        let w = car.wheels();
                        rear_ratio = rear_ratio.min(w[2].rim_speed.abs().min(w[3].rim_speed.abs()) / v);
                    }
                    if marks.iter().any(|m| (t - m).abs() < dt / 2.0) {
                        rows.push(format!(
                            "{t:.2}s r {:5.1} beta {:5.1} R {:5.1} m g {:.2} v {:4.1}  turned {:5.1} deg in {:4.1} m ({:.2} deg/m)",
                            r.to_degrees(),
                            beta,
                            1.0 / k.abs().max(1e-4),
                            v * v * k.abs() / 9.81,
                            v * 3.6,
                            turned.to_degrees(),
                            run,
                            turned.to_degrees() / run.max(0.1)
                        ));
                    }
                }
                prev = Some((yaw, course));
                if since.is_some_and(|t| t > 2.05) {
                    break;
                }
            }
            println!(
                "bias {bias:.2} brake {brake:.2} throttle {:.2}: peak r {r_max:.1} deg/s peak |beta| {beta_max:.1} deg, rear rim/v low {rear_ratio:.2}",
                held.unwrap_or(0.0)
            );
            for row in rows {
                println!("    {row}");
            }
        }
    }
}
