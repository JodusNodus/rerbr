//! Per-wheel utilisation on a real road material through the handling probe's pad manoeuvres.
//!
//!   tyre_use [--summary] CAR.json|PACK_DIR FAMILY TYRE TAG KIND,KMH,AMP[,EXTRA] [SETUP]
//!
//! FAMILY selects the car variant, independently of the tyre and ground. SETUP is a named
//! setup in the spec. CSV on stdout. Force signs are the wheel's, positive forward and left.
//! `--summary` gives one row for the strongest half second of cornering. For repeated runs,
//! set RBR_ENGINE_CACHE to a folder to reuse engine calibrations.
#[path = "../tests/common/pad.rs"]
mod pad;
#[path = "common/spy.rs"]
mod spy;

use rbr_car_spec::car::Car;
use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::support::{placed_pose, STEP};
use rerbr_car_physics::{build_with, catalogue, BuildOptions};
use rerbr_car_tests::manoeuvre::Manoeuvre;
use rerbr_car_tests::schedules::run_pad;
use rerbr_car_tests::trace::{Sample, Trace};
use rerbr_tyre_model::{catalogue::by_name, rig::capacity, wheel::Tyre};
use std::{cell::RefCell, path::Path, rc::Rc};

const STRIDE: usize = 14; // 98 ms between rig comparisons

#[derive(Default)]
struct Log {
    steps: usize,
    samples: Vec<Option<spy::Contact>>,
}

impl Log {
    fn push(&mut self, contact: Option<spy::Contact>) {
        if self.steps.is_multiple_of(STRIDE) {
            self.samples.push(contact);
        }
        self.steps += 1;
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    let summary = args.next_if(|s| s == "--summary").is_some();
    let a: Vec<_> = args.collect();
    if !(5..=6).contains(&a.len()) {
        return Err("tyre_use [--summary] CAR.json|PACK_DIR FAMILY TYRE TAG KIND,KMH,AMP[,EXTRA] [SETUP]".into());
    }
    let path = Path::new(&a[0]);
    let spec =
        if path.is_dir() { rbr_ngp_car::import(&a[0], &rbr_ngp_car::read_dir(path)?)?.car } else { Car::read(path)? };
    let family = &a[1];
    let variant = spec.variant_for(family).map(str::to_owned);
    if variant.is_none() && !spec.variants.is_empty() {
        return Err(format!("no variant for {family}"));
    }
    let setup = a.get(5).cloned().or_else(|| spec.default_setup_for(family).map(str::to_owned));
    let ty = by_name(&a[2]).ok_or_else(|| format!("unknown tyre {}", a[2]))?;
    let tag = a[3].parse().map_err(|_| "expected a material number")?;
    if tag != 0 && rbr_formats::world::material(tag) == rbr_formats::world::material(0) {
        return Err(format!("unknown material {tag}"));
    }
    let man: Manoeuvre = a[4].parse()?;
    let built = catalogue::sized_on(&spec, ty, family, setup.as_deref())?;
    let logs: Rc<RefCell<[Log; 4]>> = Default::default();
    let log = logs.clone();
    let tyres = spy::observe(&built, move |i, contact| log.borrow_mut()[i].push(contact));
    if let Some(dir) = std::env::var_os("RBR_ENGINE_CACHE") {
        rbr_engine::set_calibration_cache(dir);
    }
    let mut car = build_with(&spec, BuildOptions { tyres, variant, setup, ..Default::default() })?;
    let mut world = pad::Pad(tag);
    car.place(placed_pose(&car));
    car.settle(STEP, &mut world, 2.0);
    *logs.borrow_mut() = Default::default();
    let trace = run_pad(&mut car, &mut world, STEP, man, 0.0);
    if !trace.all.iter().any(|s| s.since.is_some_and(|t| t >= 0.0)) {
        return Err("driver never settled at the requested speed".into());
    }
    let logs = logs.borrow();
    assert!(logs.iter().all(|l| l.steps == trace.all.len()));
    let steps: Vec<_> = (0..trace.all.len()).step_by(STRIDE).filter(|i| *i >= trace.start).collect();
    if summary {
        return corner(&ty.name, tag, &trace, &steps, &logs);
    }
    println!("time_s,kmh,lateral_g,beta_deg,steer,throttle,brake,wheel,load_n,camber_deg,slip_deg,kappa,slide,fx_n,fy_n,force_n,peak_n,use_pct,pressure_kpa,tread_c,worn");
    for i in steps {
        let s = &trace.all[i];
        let time = trace.t_run(i - trace.start);
        for (log, wheel) in logs.iter().zip(["FL", "FR", "RL", "RR"]) {
            print!(
                "{time:.3},{:.3},{:.5},{:.3},{:.4},{:.4},{:.4},{wheel},",
                s.v * 3.6,
                s.g,
                s.beta,
                s.steer,
                s.thr,
                s.brk
            );
            match &log.samples[i / STRIDE] {
                Some(contact) => report(contact),
                None => println!("0,,,,,,,,,,,,"),
            }
        }
    }
    Ok(())
}

// A ratio of total forces weights each wheel by its capacity. An unloaded inside
// wheel then has no say, even when it lifts for only part of the window.
fn corner(name: &str, tag: u32, trace: &Trace, steps: &[usize], logs: &[Log; 4]) -> Result<(), String> {
    let lateral = |w: &[usize]| w.iter().map(|&i| trace.all[i].g).sum::<f64>().abs();
    let w = steps.windows(6).max_by(|a, b| lateral(a).total_cmp(&lateral(b))).ok_or("shorter than half a second")?;
    let mean = |read: fn(&Sample) -> f64| w.iter().map(|&i| read(&trace.all[i])).sum::<f64>() / w.len() as f64;
    let mut used = [0.0; 4];
    let mut available = [0.0; 4];
    let mut load = 0.0;
    for &i in w {
        for (j, log) in logs.iter().enumerate() {
            let Some((tyre, x, f)) = &log.samples[i / STRIDE] else { continue };
            if x.load <= 1.0 {
                continue;
            }
            used[j] += f.forward.hypot(f.left);
            available[j] += capacity(tyre, x, f).ok_or("no directional peak for a loaded wheel")?;
            load += x.load;
        }
    }
    if load == 0.0 {
        return Err("airborne throughout the window".into());
    }
    let time = mean(|s| s.t) - trace.run()[0].t;
    let ratio = |a, b| if b > 0.0 { format!("{:.2}", 100.0 * a / b) } else { String::new() };
    let total = |v: [f32; 4]| v.iter().sum::<f32>();
    println!("tyre,material,time_s,kmh,lateral_g,beta_deg,steer,force_per_load,peak_per_load,fl_pct,fr_pct,rl_pct,rr_pct,front_pct,rear_pct,all_pct");
    print!(
        "{name},{tag},{time:.3},{:.3},{:.5},{:.3},{:.4},{:.5},{:.5}",
        mean(|s| s.v) * 3.6,
        mean(|s| s.g),
        mean(|s| s.beta),
        mean(|s| s.steer),
        total(used) / load,
        total(available) / load
    );
    for j in 0..4 {
        print!(",{}", ratio(used[j], available[j]));
    }
    for j in [0, 2] {
        print!(",{}", ratio(used[j] + used[j + 1], available[j] + available[j + 1]));
    }
    println!(",{}", ratio(total(used), total(available)));
    Ok(())
}

fn report((tyre, x, f): &spy::Contact) {
    let camber = x.camber_sin.asin().to_degrees();
    let angle = x.v_left.atan2(x.v_forward).to_degrees();
    let spin = x.spin * tyre.rolling_radius(x.radius);
    let kappa = (x.v_forward > 0.0).then(|| spin / x.v_forward - 1.0);
    let force = f.forward.hypot(f.left);
    let peak = capacity(tyre, x, f);
    let tread = tyre.tread_report();
    let number = |x: Option<f32>| x.map_or_else(String::new, |v| format!("{v:.5}"));
    println!(
        "{:.2},{camber:.3},{angle:.3},{},{:.4},{:.2},{:.2},{force:.2},{},{},{},{},{}",
        x.load,
        number(kappa),
        f.slide,
        f.forward,
        f.left,
        number(peak),
        number(peak.map(|p| 100.0 * force / p)),
        number(tyre.pressure().map(|p| (p * 0.001) as f32)),
        number(tread.as_ref().map(|t| t.tread as f32)),
        number(tread.map(|t| t.worn as f32))
    );
}
