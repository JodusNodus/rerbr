//! SCRATCH (yaw-overshoot study, not committed): step-steer metrics for a spec at fixed amplitudes.
use rerbr_car_contract::{CarPhysics, GroundHit, SurfaceRead, WorldQuery};
use rerbr_car_tests::manoeuvre::{Kind, Manoeuvre};
use rerbr_car_tests::metrics::analyse_step;
use rerbr_car_tests::schedules::run_pad;
use rerbr_tyre_model::wheel::Tyre;

struct Flat;
impl WorldQuery for Flat {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
        if dir[2] >= 0.0 || len < 0.0 { return None; }
        let t = -from[2] / dir[2];
        if t < 0.0 || t > len { return None; }
        Some(GroundHit { point: [from[0] + dir[0] * t, from[1] + dir[1] * t, 0.0], normal: [0.0, 0.0, 1.0], surface_tags: [37, 37], surface_blend: 0.0, wetness: 0.0, soil_depth: 0.0 })
    }
    fn surface(&self, _tag: u32) -> SurfaceRead { SurfaceRead { class: 37, friction_static: 1.3, friction_kinetic: std::env::var("KIN").ok().map(|x| x.parse().unwrap()).unwrap_or(1.04), wetness: 0.0 } }
}
fn catalogue(spec: &rbr_car_spec::car::Car) -> [Box<dyn Tyre>; 4] {
    let ty = rerbr_tyre_model::catalogue::for_kind(0);
    let reference = ty.reference_size();
    std::array::from_fn(|i| {
        let axle = &spec.tyres[i / 2];
        let tread = axle.tread_width.filter(|w| *w > 0.0);
        let width = axle.width.filter(|w| *w > 0.0).or(tread.map(|t| t / ty.reference.tread_ratio));
        let radius = axle.radius.or(spec.tyre_radius).filter(|r| *r > 0.0);
        let size = rerbr_tyre_model::catalogue::Size { width: width.unwrap_or(reference.width), radius: radius.unwrap_or(reference.radius), rim_radius: axle.rim_radius, tread_width: tread, vertical_stiffness: axle.vertical_stiffness };
        let t = ty.build(&size);
        let brush = rerbr_tyre_model::wheel::Brush::new(t.compound);
        Box::new(match t.thermal { Some(p) if std::env::var("NOTHERM").is_err() => brush.with_thermal(p), _ => brush }) as Box<dyn Tyre>
    })
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let spec = rbr_car_spec::car::Car::from_json(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let dt: f32 = std::env::var("DT").ok().map(|x| x.parse().unwrap()).unwrap_or(rerbr_car_physics::support::STEP);
    // pairs kmh:amp
    for pair in &a[2..] {
        let (k, am) = pair.split_once(':').unwrap();
        let (kmh, amp): (f32, f32) = (k.parse().unwrap(), am.parse().unwrap());
        let mut car = rerbr_car_physics::build_with(&spec, rerbr_car_physics::BuildOptions { tyres: catalogue(&spec), engine: "curve".into(), variant: spec.variant_for("tarmac").map(str::to_owned), ..Default::default() }).unwrap();
        let mut world = Flat;
        car.place(rerbr_car_physics::support::placed_pose(&car));
        car.settle(dt, &mut world, 2.0);
        let man = Manoeuvre { kind: Kind::StepSteer, speed: kmh / 3.6, amp, extra: 1.0 };
        let trace = run_pad(&mut car, &mut world, dt, man, 0.0);
        let s = analyse_step(&trace, f64::from(amp)).unwrap();
        println!("{kmh:>4} km/h amp {amp:.4}: g {:.3} r_ss {:.2} ov {:5.1} % t90 {:.3} t90g {:.3} beta {:.2}", s.g, s.r_ss, s.overshoot, s.t90.unwrap_or(f64::NAN), s.t90g.unwrap_or(f64::NAN), s.beta);
    }
}
