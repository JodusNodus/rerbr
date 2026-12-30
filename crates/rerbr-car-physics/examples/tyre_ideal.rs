//! A car's cornering on a flat road with every tyre at its peak, by speed: g over weight.
//! `--speeds CAR` gives them for harness/tyre_wet.py.
//! `--conditions CAR TYRE:TAG[:W[:GAIN]] ...` compares road assumptions
//! for harness/tyre_conditions.py. W replaces the road with the tarmac blend.
#[allow(dead_code)]
#[path = "common/probe.rs"]
mod probe;
#[allow(dead_code)]
#[path = "../tests/common/rig.rs"]
mod rig;

use glam::{Mat3, Vec3};
use rbr_car_spec::car::Car;
use rerbr_car_physics::{aero, air::Air, catalogue, defaults::GRAVITY};
use rerbr_tyre_model::catalogue::{Built, Type};
use rerbr_tyre_model::rig::capacity;
use rerbr_tyre_model::wheel::{Force, Input, Surface};

// A comparison without a driver, load transfer, alignment, suspension or differential.
// Give each of the car's fitted tyres a quarter of weight plus aero load, all at the
// pure lateral peak. A flat-road estimate, not an upper bound on a banked corner.
fn ideal(spec: &Car, tyres: &[Built; 4], surface: Surface, kmh: f32) -> Result<f32, String> {
    let weight = spec.mass.ok_or("no mass")? as f32 * GRAVITY;
    let v = kmh / 3.6;
    let a = aero::Aero::build(spec);
    let down = -aero::forces(&a, Air::default().density(), v, 0.0, &Mat3::IDENTITY, [Vec3::ZERO; 2]).0.z;
    let mut sum = 0.0;
    for (i, t) in tyres.iter().enumerate() {
        let ax = &spec.tyres[i / 2];
        let x = Input {
            dt: 1.0 / 720.0,
            v_forward: v,
            radius: ax.radius.or(spec.tyre_radius).ok_or("no tyre radius")? as f32,
            width: ax.tread_width.or(ax.width).ok_or("no tyre width")? as f32,
            load: (weight + down) * 0.25,
            surface,
            ..Default::default()
        };
        sum += capacity(&catalogue::brush(t), &x, &Force { left: 1.0, ..Default::default() }).ok_or("no side peak")?;
    }
    Ok(sum / weight)
}

fn family(ty: &Type) -> &'static str {
    match ty.kinds[0] {
        3..=5 => "gravel",
        6 => "snow",
        _ => "tarmac",
    }
}

fn speeds(car: &Car, case: &str, conditions: bool) -> Result<(), String> {
    let mut fields = case.split(':');
    let name = fields.next().unwrap();
    let mut ty = rerbr_tyre_model::catalogue::by_name(name).ok_or_else(|| format!("unknown tyre {name}"))?.clone();
    let tag = fields.next().and_then(|s| s.parse().ok()).ok_or("expected a material tag")?;
    if tag != 0 && rbr_formats::world::material(tag) == rbr_formats::world::material(0) {
        return Err(format!("invalid material {tag}"));
    }
    let family = family(&ty);
    let setup = car.default_setup_for(family);
    let spec = car.resolve(car.variant_for(family), setup)?;
    let mut surface = rig::fitted(&ty, tag, None, None).x.surface;
    if let Some(w) = fields.next() {
        let w = w.parse().ok().filter(|w| (0.0..=1.0).contains(w)).ok_or("expected wetness from 0 to 1")?;
        if !matches!(tag, 37..=39) {
            return Err("only fine clean tarmac has a wetness override".into());
        }
        surface = rig::tarmac(w, 0.0);
        if let Some(gain) = fields.next() {
            ty.grip.tarmac_damp_adhesion_gain =
                gain.parse().ok().filter(|x| (0.0..=1.0).contains(x)).ok_or("invalid gain")?;
        }
    }
    if fields.next().is_some() {
        return Err(format!("extra fields in {case}"));
    }
    let wheels = catalogue::sized_on(car, &ty, family, setup)?;
    let label = if conditions { case.to_owned() } else { format!("{name},{tag}") };
    for kmh in 25..=200 {
        let g = ideal(&spec, &wheels, surface, kmh as f32)?;
        println!("{label},{kmh},{g}");
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let usage = "--speeds CAR, or --conditions CAR TYRE:TAG[:W[:GAIN]] ...";
    let mode = args.next().ok_or(usage)?;
    let car = probe::read(&args.next().ok_or(usage)?)?;
    match mode.as_str() {
        "--conditions" => {
            println!("case,kmh,ideal_g");
            args.try_for_each(|case| speeds(&car, &case, true))
        }
        "--speeds" => {
            println!("tyre,material,kmh,ideal_g");
            speeds(&car, "rally-tarmac-dry:37", false)?;
            speeds(&car, "rally-tarmac-wet:39", false)
        }
        _ => Err(usage.into()),
    }
}
