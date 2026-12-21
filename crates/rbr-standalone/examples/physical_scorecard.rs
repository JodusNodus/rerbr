//! Research benches for an installed car's Physical driveline and front catalogue tyre.
//! See harness/{engine,tyre}_scorecard.py for the arguments and measurement definitions.
#[path = "../../rbr-engine/examples/engine_scorecard/bench.rs"]
mod bench;
#[path = "../../rbr-tyre-lab/examples/scorecard/metrics.rs"]
mod metrics;

use rbr_formats::{car_pack::Pack, rsf::Install, world::material};
use rerbr_car_physics::{catalogue, driveline::Driveline};
use rerbr_tyre_model::{
    brush,
    catalogue::Built,
    wheel::{Force, Input, Surface, Tyre},
};
use std::path::PathBuf;

const DT: f32 = 1. / 720.;
const STEPS: usize = 1440;

struct Rig {
    tyres: [Built; 4],
    speed: f32,
    radius: f32,
    width: f32,
    surface: Surface,
}

impl Rig {
    fn fresh(&self) -> Box<dyn Tyre> {
        let [front, ..] = catalogue::boxes(&self.tyres);
        front
    }

    fn input(&self, w: &dyn Tyre, load: f32, deg: f32, k: f32, camber_sin: f32) -> Input {
        let a = deg.to_radians();
        let v_forward = self.speed * a.cos();
        Input {
            dt: DT,
            load,
            v_forward,
            v_left: self.speed * a.sin(),
            spin: (1. + k) * v_forward / w.rolling_radius(self.radius),
            radius: self.radius,
            width: self.width,
            camber_sin,
            surface: self.surface,
        }
    }

    fn settle(&self, load: f32, deg: f32, k: f32, camber: f32) -> Force {
        let mut w = self.fresh();
        let x = self.input(&*w, load, deg, k, camber);
        for _ in 1..STEPS {
            w.contact(&x);
        }
        w.contact(&x)
    }

    // Same 4 kN slip histories as ngp_transient::thermal_keys, starting from the catalogue temperature.
    fn thermal(mut self) {
        let mut w = self.fresh();
        let start = w.tread_report().expect("thermal tyre");
        self.speed = 20.;
        let slide = self.input(&*w, 4000., 30., 0., 0.);
        for _ in 0..720 {
            w.contact(&slide);
        }
        println!("surface_rise_30_1s {}", w.tread_report().unwrap().surface - start.surface);
        for _ in 0..720 {
            w.contact(&slide);
        }
        let end = w.tread_report().unwrap();
        let roll = self.input(&*w, 4000., 0., 0., 0.);
        let tau = (1..=7200).find(|_| {
            w.contact(&roll);
            let r = w.tread_report().unwrap();
            r.surface - r.tread < (end.surface - end.tread) / std::f64::consts::E
        });
        println!("surface_tau_after_slide {}", tau.map_or(f32::NAN, |n| n as f32 * DT));
        let mut run = |speed, deg, seconds, water| {
            let mut w = self.fresh();
            self.speed = speed;
            let mut x = self.input(&*w, 4000., deg, 0., 0.);
            x.surface.wetness = water;
            for _ in 0..720 * seconds {
                w.contact(&x);
            }
            w.tread_report().unwrap().tread
        };
        println!("tread_rise_6deg_20s {}", run(20., 6., 20, 0.) - start.tread);
        // Tread::report gives Celsius. Only this absolute temperature needs kelvin.
        println!("tread_limit_600s {}", run(21.7, 7., 600, 0.) + 273.15);
        // 1800 s, not 600: Ejsmont's 6-7 K is an equilibrium difference; at 600 s from the preheated start the
        // wet tyre is still cooling faster than the dry, reading 8.3 K here (0.1.21 review).
        println!("wet_cooling_80 {}", run(80. / 3.6, 0., 1800, 0.) - run(80. / 3.6, 0., 1800, 1.));
    }
}

impl metrics::Wheel for Rig {
    fn speed(&mut self, v: f32) {
        self.speed = v;
    }
    fn half(&self, load: f32) -> f32 {
        let c = &self.tyres[0].compound;
        // Catalogue compounds already carry the fitted length.
        brush::trail_half_length(c.half_length, load.into(), c.calibration.fz0) as f32
    }
    fn at_slip(&mut self, fz: f32, a: f32, k: f32) -> (f32, f32) {
        let f = self.settle(fz, a, k, 0.);
        (f.forward.abs(), f.left.abs())
    }
    fn mz(&mut self, fz: f32, a: f32, k: f32) -> f32 {
        self.settle(fz, a, k, 0.).moment_up
    }
    fn camber_per_fz(&mut self, fz: f32) -> f32 {
        let s = 1f32.to_radians().sin();
        (self.settle(fz, 1., 0., s).left - self.settle(fz, 1., 0., -s).left) / (2. * s * fz)
    }
    fn x63_y(&mut self, fz: f32, a: f32) -> f32 {
        let mut w = self.fresh();
        let x = self.input(&*w, fz, a, 0., 0.);
        let end = 0.63 * self.settle(fz, a, 0., 0.).left.abs();
        let mut before = 0.;
        for i in 0..STEPS {
            let fy = w.contact(&x).left.abs();
            if fy >= end {
                return (i as f32 + (end - before) / (fy - before)) * DT * self.speed;
            }
            before = fy;
        }
        f32::NAN
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let name = args.next().expect("RSF pack");
    let mode = args.next().expect("surface or engine");
    let (surface, kind, mut tag) = match mode.as_str() {
        "tarmac" | "thermal" => ("tarmac", 0, 37),
        "ice" => ("tarmac", 0, 116),
        "snow" => ("snow", 6, 101),
        "gravel" | "engine" => ("gravel", 4, 17),
        _ => return Err(mode),
    };
    let root = PathBuf::from(std::env::var_os("RBR_RSF").expect("RBR_RSF"));
    let mut path = root.join("rsfdata/cars").join(&name);
    if !path.is_dir() {
        path.set_extension("zip");
    }
    let pack = Pack::open(&path)?;
    let files =
        pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect::<Vec<_>>();
    let mut spec = rbr_ngp_car::import(&name, &files)?.car;
    let install = Install::open(&root)?;
    if let Some(car) = install.find_pack(&path) {
        spec.group = car.group.clone();
        spec.year = car.year;
    }
    if let Some(setup) = rbr_ngp_car::physical_setup::pack_default(&spec, surface) {
        spec.setups.insert(format!("default-{surface}"), setup);
    }
    let core = spec.resolve(spec.variant_for(surface), spec.default_setup_for(surface))?;
    if mode == "engine" {
        for (key, value) in bench::measure(&Driveline::build(&core)?.engine_params) {
            println!("{name}:{key} {value}");
        }
        return Ok(());
    }
    let (mut speed, mut wetness, mut depth) = (15., 0., None);
    while let Some(key) = args.next() {
        let value = args.next().expect("argument").parse::<f32>().map_err(|e| e.to_string())?;
        match key.as_str() {
            "--speed" => speed = value,
            "--water" => wetness = value,
            "--soil" => depth = Some(value),
            "--tag" => tag = value as u32,
            _ => return Err(key),
        }
    }
    let m = material(tag);
    let class = [m.class; 2];
    let friction_static = m.friction_static();
    let tyres = catalogue::sized(&spec, kind, surface, None)?;
    let friction_kinetic = catalogue::boxes(&tyres)[0].kinetic_level(class, 0., friction_static);
    let road = Surface {
        class,
        soil_depth: depth.unwrap_or(m.soil_thickness()),
        friction_static,
        friction_kinetic,
        wetness,
        ..Default::default()
    };
    let pressure = tyres[0].pressure_kpa;
    let radius = core.tyres[0].radius.or(core.tyre_radius).ok_or("radius")? as f32;
    let width = core.tyres[0].tread_width.ok_or("width")? as f32;
    let t = Rig { tyres, speed, radius, width, surface: road };
    if mode == "thermal" {
        t.thermal();
        return Ok(());
    }
    let edits = [("corners.LF.tyre_pressure".into(), serde_json::json!((pressure + 50.) * 1000.))].into();
    spec.setups.insert("raised".into(), spec.setup_over_default(surface, edits));
    let raised = catalogue::sized(&spec, kind, surface, Some("raised"))?;
    assert!((raised[0].pressure_kpa - pressure - 50.).abs() < 0.01);
    let tq = Rig { tyres: raised, ..t };
    println!(
        "# physical {name} kind {kind} pressure_kpa {pressure} speed {speed} tag {tag} soil {} water {wetness}",
        road.soil_depth
    );
    metrics::measure(t, tq, speed, wetness);
    Ok(())
}
