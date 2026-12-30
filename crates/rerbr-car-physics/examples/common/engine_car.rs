//! Engine probes need the car's identity as well as its torque curve. An unlisted pack
//! silently becomes a cable throttle without a restrictor or anti-lag in the model.
use rbr_car_spec::car::Car;
use rbr_formats::{car_pack::Pack, rsf::Install};
use std::path::Path;

pub fn read(path: &Path) -> Result<Car, String> {
    if let Some(dir) = std::env::var_os("RBR_ENGINE_CACHE") {
        rbr_engine::set_calibration_cache(dir);
    }
    if path.extension().is_some_and(|ext| ext == "json") {
        return rbr_ngp_car::read_car(path);
    }
    let pack = Pack::open(path)?;
    let filename = path.file_name().and_then(|n| n.to_str()).ok_or("invalid car filename")?;
    let name = match pack {
        Pack::Zip(_) => filename.strip_suffix(".zip").unwrap_or(filename),
        Pack::Dir(_) => filename,
    };
    let env = std::env::var_os("RBR_RSF");
    let listed = [path.ancestors().nth(3), env.as_deref().map(Path::new)]
        .into_iter()
        .flatten()
        .find_map(|root| {
            let install = Install::open(root).ok()?;
            install.find_pack(path).map(|c| (c.group.clone(), c.year))
        })
        .ok_or_else(|| format!("{}: no RSF metadata, set RBR_RSF or supply a car.json", path.display()))?;
    let files =
        pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect::<Vec<_>>();
    let mut car = rbr_ngp_car::import(name, &files)?.car;
    (car.group, car.year) = listed;
    if car.group.is_none() {
        return Err(format!("{}: no car group in the RSF list", path.display()));
    }
    Ok(car)
}
