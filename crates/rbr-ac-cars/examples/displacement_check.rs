//! `displacement_check [CARS_DIR]`: for every car whose `ui_car.json` states a displacement, the stated volume against
//! the one `derive::displacement_from_power` gives from the car's own torque curve; prints the ratio's quantiles.
use rbr_ac_cars::source::{CarData, Prefer};
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let cars = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("AC_ROOT").map(|r| PathBuf::from(r).join("content/cars")))
        .ok_or("displacement_check needs CARS_DIR or AC_ROOT")?;
    let (mut ratios, mut stated, mut cars_read) = (Vec::new(), 0, 0);
    let mut turbo: Vec<f64> = Vec::new();
    for e in std::fs::read_dir(&cars).map_err(|e| e.to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(car) = CarData::open(&e.path(), Prefer::Archive).and_then(|d| rbr_ac_cars::car::AcCar::read(&name, &d))
        else {
            continue;
        };
        cars_read += 1;
        let Some(v) = std::fs::read_to_string(e.path().join("ui/ui_car.json"))
            .ok()
            .as_deref()
            .and_then(rbr_ac_cars::spec::ui_displacement)
        else {
            continue;
        };
        stated += 1;
        let mut spec = rbr_ac_cars::spec::to_core(&car);
        rbr_ac_cars::spec::derive_groups(&mut spec, car.turbo.is_some());
        ratios.push((spec.engine.displacement.unwrap_or(0.0) / v, name));
        if car.turbo.is_some() {
            turbo.push(ratios.last().unwrap().0);
        }
    }
    ratios.sort_by(|a, b| a.0.total_cmp(&b.0));
    let q = |p: f64| ratios[((ratios.len() - 1) as f64 * p) as usize].0;
    println!("{cars_read} cars read, {stated} state a displacement");
    println!(
        "rule / stated: p10 {:.2}  p25 {:.2}  median {:.2}  p75 {:.2}  p90 {:.2}",
        q(0.1),
        q(0.25),
        q(0.5),
        q(0.75),
        q(0.9)
    );
    turbo.sort_by(f64::total_cmp);
    let median = |v: &[f64]| v.get(v.len() / 2).copied().unwrap_or(f64::NAN);
    let na: Vec<f64> = {
        let mut all: Vec<f64> = ratios.iter().map(|r| r.0).collect();
        all.retain(|r| !turbo.contains(r));
        all.sort_by(f64::total_cmp);
        all
    };
    println!(
        "turbo: {} cars, median {:.2}; naturally aspirated: {} cars, median {:.2}",
        turbo.len(),
        median(&turbo),
        na.len(),
        median(&na)
    );
    let within = ratios.iter().filter(|r| (0.75..=1.33).contains(&r.0)).count();
    println!("within a third either way: {within} of {}", ratios.len());
    Ok(())
}
