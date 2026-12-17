//! SCRATCH (yaw-overshoot study, not committed).
use rerbr_tyre_model::wheel::{Input, Surface, Tyre};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let spec = rbr_car_spec::car::Car::from_json(&text).unwrap();
    let ty = rerbr_tyre_model::catalogue::for_kind(0);
    let reference = ty.reference_size();
    let ax = &spec.tyres[0];
    let size = rerbr_tyre_model::catalogue::Size {
        width: ax.width.unwrap_or(reference.width),
        radius: ax.radius.unwrap_or(reference.radius),
        rim_radius: ax.rim_radius,
        tread_width: ax.tread_width,
        vertical_stiffness: ax.vertical_stiffness,
    };
    let t = ty.build(&size);
    println!("carcass_y {:.0} N/m, cy0 {:.0}", t.compound.carcass_y, t.compound.calibration.cy0);
    let surf = Surface { class: [37, 37], blend: 0.0, friction_static: 1.3, friction_kinetic: 1.04, wetness: 0.0, soil_depth: 0.0 };
    let dt = 1.0f32 / 720.0;
    let mut out = String::from("load,deg,fy\n");
    for k in 0..=24 {
        let load = 400.0 + 300.0 * k as f32;
        for d in 0..=60 {
            let deg = 0.25 * d as f32;
            let mut b = rerbr_tyre_model::wheel::Brush::new(t.compound.clone());
            let r = b.loaded_radius(load, size.radius as f32);
            let al = deg.to_radians();
            let v = 27.8f32;
            let mut f = 0.0;
            for _ in 0..(2.0 / dt) as usize {
                f = -b.contact(&Input { dt, load, v_forward: v, v_left: v * al.tan(), spin: v / r, radius: size.radius as f32, width: size.width as f32, camber_sin: 0.0, surface: surf }).left;
            }
            out += &format!("{load},{deg},{f}\n");
        }
    }
    std::fs::write("/tmp/phys-yaw-overshoot-tyre.csv", out).unwrap();
}
