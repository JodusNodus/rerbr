//! The checks' car (docs/cars.md, "The checks' car"): the published car rerbr's own tests drive, where
//! `scripts/checks-car.sh` put it. The feature `fixture` is for tests only.
use crate::car::Car;
use std::path::PathBuf;

const PIN: &str = include_str!("../../../data/checks-car.txt");

fn pinned(field: &str) -> &'static str {
    PIN.lines().find_map(|l| l.strip_prefix(field)?.strip_prefix('=')).expect("data/checks-car.txt states it")
}

/// The car's folder: `$RERBR_CHECKS_CAR`, else the fetched one. `None`, said on stderr, when it is not there: the test
/// skips.
pub fn checks_car() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("RERBR_CHECKS_CAR").filter(|v| !v.is_empty()).map(PathBuf::from) {
        assert!(folder.join("car.json").is_file(), "RERBR_CHECKS_CAR: {} holds no car.json", folder.display());
        return Some(folder);
    }
    let cache = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let cache = cache.or_else(|| Some(std::env::home_dir()?.join(".cache")))?.join("rerbr/checks-car");
    let folder = cache.join(format!("{}-{}", pinned("id"), pinned("version"))).join(pinned("id"));
    if !folder.join("car.json").is_file() {
        eprintln!("the checks' car is not here (scripts/checks-car.sh fetches it); skipped");
        return None;
    }
    Some(folder)
}

/// Its `car.json`, which has no simulator's namespace.
pub fn checks_spec() -> Option<Car> {
    Some(Car::read(&checks_car()?.join("car.json")).expect("the checks' car's car.json reads"))
}

/// Its model, the folder's one `Cars/<name>/<name>.sgc`.
pub fn checks_model() -> Option<PathBuf> {
    let cars = checks_car()?.join("Cars");
    let name = std::fs::read_dir(&cars).ok()?.next()?.ok()?.file_name().into_string().ok()?;
    let model = cars.join(format!("{name}/{name}.sgc"));
    model.is_file().then_some(model)
}
