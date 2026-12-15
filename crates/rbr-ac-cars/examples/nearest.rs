//! `nearest CAR.json [--exclude NAME]`: the installed packs nearest a core car, nearest first, with the distance
//! `fill::nearest_to` ranks by (squared, in log mass and log power).
use rbr_ngp_car::fill::{nearest_to, Want};
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let file = std::env::args().nth(1).ok_or("nearest needs CAR.json")?;
    let car = rbr_car_spec::car::Car::read(&PathBuf::from(file))?;
    let rsf = std::env::var_os("RBR_RSF").map(PathBuf::from);
    let (mut peers, _) = rbr_ngp_car::fill::load_peers(&rbr_ngp_car::fill::default_dirs(rsf.as_deref()));
    let argv: Vec<String> = std::env::args().collect();
    for w in argv.windows(2).filter(|w| w[0] == "--exclude") {
        peers.retain(|p| !p.name.to_lowercase().contains(&w[1].to_lowercase()));
    }
    let want = Want::from_core(&car)?;
    println!("wants {:?}: {:.0} kg, {:.0} kW", want.drive, want.mass, want.power / 1000.0);
    for p in nearest_to(&peers, &want, 7)? {
        println!("{:40} {:5} kg {:6.0} kW", p.name, p.specs.mass, p.specs.power as f64 / 1000.0);
    }
    Ok(())
}
