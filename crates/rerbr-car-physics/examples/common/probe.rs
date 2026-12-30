//! The same pad drive, sampling and peak window for tyre_use and tyre_score.
#[path = "../../tests/common/pad.rs"]
pub mod pad;
pub mod spy;

use rbr_car_spec::car::Car;
use rerbr_car_contract::CarPhysics;
use rerbr_car_physics::support::{placed_pose, STEP};
use rerbr_car_physics::{build_with, catalogue, BuildOptions};
use rerbr_car_tests::manoeuvre::Manoeuvre;
use rerbr_car_tests::schedules::run_pad;
use rerbr_car_tests::trace::{Sample, Trace};
use rerbr_tyre_model::{catalogue::Type, rig::capacity};
use std::{cell::RefCell, path::Path, rc::Rc};

pub const STRIDE: usize = 14; // 98 ms between rig comparisons

#[derive(Default)]
pub struct Log {
    steps: usize,
    pub samples: Vec<Option<spy::Contact>>,
}

impl Log {
    fn push(&mut self, contact: Option<spy::Contact>) {
        if self.steps.is_multiple_of(STRIDE) {
            self.samples.push(contact);
        }
        self.steps += 1;
    }
}

pub fn read(path: &str) -> Result<Car, String> {
    let file = Path::new(path);
    if file.is_dir() {
        Ok(rbr_ngp_car::import(path, &rbr_ngp_car::read_dir(file)?)?.car)
    } else {
        Car::read(file)
    }
}

pub struct Drive {
    pub logs: [Log; 4],
    pub trace: Trace,
    pub steps: Vec<usize>,
}

pub fn run(
    spec: &Car,
    family: &str,
    setup: Option<String>,
    ty: &Type,
    tag: u32,
    man: Manoeuvre,
) -> Result<Drive, String> {
    let variant = spec.variant_for(family).map(str::to_owned);
    if variant.is_none() && !spec.variants.is_empty() {
        return Err(format!("no variant for {family}"));
    }
    let setup = setup.or_else(|| spec.default_setup_for(family).map(str::to_owned));
    let built = catalogue::sized_on(spec, ty, family, setup.as_deref())?;
    let logs: Rc<RefCell<[Log; 4]>> = Default::default();
    let log = logs.clone();
    let tyres = spy::observe(&built, move |i, contact| log.borrow_mut()[i].push(contact));
    if let Some(dir) = std::env::var_os("RBR_ENGINE_CACHE") {
        rbr_engine::set_calibration_cache(dir);
    }
    let mut car = build_with(spec, BuildOptions { tyres, variant, setup, ..Default::default() })?;
    let mut world = pad::Pad(tag);
    car.place(placed_pose(&car));
    car.settle(STEP, &mut world, 2.0);
    car.set_launch_armed(true);
    *logs.borrow_mut() = Default::default();
    let trace = run_pad(&mut car, &mut world, STEP, man, 0.0);
    if !trace.all.iter().any(|s| s.since.is_some_and(|t| t >= 0.0)) {
        return Err("driver never settled at the requested speed".into());
    }
    let logs = logs.take();
    assert!(logs.iter().all(|l| l.steps == trace.all.len()));
    let steps: Vec<_> = (0..trace.all.len()).step_by(STRIDE).filter(|i| *i >= trace.start).collect();

    Ok(Drive { logs, trace, steps })
}

pub struct Corner {
    pub time: f64,
    pub kmh: f64,
    pub lateral_g: f64,
    pub beta: f64,
    pub steer: f64,
    pub force_per_load: f32,
    pub peak_per_load: f32,
    pub usage: [Option<f32>; 7],
}

// A ratio of total forces weights each wheel by its capacity. An unloaded inside
// wheel then has no say, even when it lifts for only part of the window.
pub fn corner(Drive { trace, steps, logs }: &Drive) -> Result<Corner, String> {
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

    let ratio = |a, b| (b > 0.0).then(|| 100.0 * a / b);
    let total = |v: [f32; 4]| v.iter().sum::<f32>();
    let usage = std::array::from_fn(|i| match i {
        0..=3 => ratio(used[i], available[i]),
        4 | 5 => {
            let j = 2 * (i - 4);
            ratio(used[j] + used[j + 1], available[j] + available[j + 1])
        }
        _ => ratio(total(used), total(available)),
    });
    Ok(Corner {
        time,
        kmh: mean(|s| s.v) * 3.6,
        lateral_g: mean(|s| s.g),
        beta: mean(|s| s.beta),
        steer: mean(|s| s.steer),
        force_per_load: total(used) / load,
        peak_per_load: total(available) / load,
        usage,
    })
}
