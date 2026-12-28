//! The boots the tests share: a quick race and a rally school lesson on the retail stages, and the race a command line
//! starts with a car installed for RSF. A test whose files are not installed says so and is skipped.

use std::path::{Path, PathBuf};

use rbr_car_spec::car::Car as SpecCar;
use rbr_formats::car_pack;
use rbr_formats::data::Data;
use rbr_gameplay::weather::{self, Draws, Preset, Season};
use rbr_school::Lesson;

use crate::boot::Race;
use crate::live::Live;
use crate::physics::{on_big_stack, physical};
use crate::stage::{stage_data, StageData};

/// The Ford Fiesta Rally2, the car most tests drive.
pub const FIESTA: &str = "Ford_Fiesta_Rally2_ngp7";

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// Runs `f` on the big stack with the retail data and NGP's `physics.rbz`.
pub fn on_data<T: Send>(f: impl FnOnce(Data, PathBuf) -> T + Send) -> Option<T> {
    let (Some(install), Some(patch), Some(ngp)) = (var("RBR_DATA"), var("RBR_PATCH"), var("RBR_NGP_PHYSICS")) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return None;
    };
    Some(on_big_stack(move || f(Data::new(install, Some(patch)), ngp)).unwrap())
}

/// RSF's folder, where the rest a race on it needs is installed too.
pub fn rsf_root() -> Option<PathBuf> {
    let root = var("RBR_RSF").filter(|_| ["RBR_DATA", "RBR_PATCH", "RBR_NGP_PHYSICS"].iter().all(|v| var(v).is_some()));
    if root.is_none() {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
    }
    root
}

/// The cars installed under RSF's folder `root`, by name.
pub fn rsf_cars(root: &Path) -> Vec<String> {
    let files = std::fs::read_dir(root.join("rsfdata/cars")).unwrap();
    let mut names: Vec<_> =
        files.filter_map(|e| Some(e.ok()?.path().file_stem()?.to_string_lossy().into_owned())).collect();
    names.sort();
    names
}

/// Whether `car` is installed under RSF's folder `root`, as its folder or its zip.
pub fn installed(root: &Path, car: &str) -> bool {
    let cars = root.join("rsfdata/cars");
    let found = cars.join(car).is_dir() || cars.join(format!("{car}.zip")).is_file();
    if !found {
        eprintln!("{car} not installed; skipped");
    }
    found
}

/// Runs `f` on the big stack with the race the command line `args` starts in the RSF car `car`.
pub fn on_rsf<T: Send>(car: &str, args: &str, f: impl FnOnce(Ready) -> T + Send) -> Option<T> {
    rsf_root().filter(|root| installed(root, car))?;
    Some(on_big_stack(|| f(Ready::of(&format!("{args} --rsf-car {car}")).unwrap())).unwrap())
}

/// A race to boot: its data, its stage by name, and what the boot takes of both.
pub struct Ready {
    pub data: Data,
    pub name: String,
    pub stage: StageData,
    pub race: Race,
}

impl Ready {
    /// The race the command line `args` starts on NGP's `physics.rbz`, made as `main` makes it.
    pub fn of(args: &str) -> Result<Ready, String> {
        let ngp = var("RBR_NGP_PHYSICS").unwrap().display().to_string();
        let argv = args.split(' ').map(str::to_owned).chain(["--ngp-physics".to_owned(), ngp]);
        let mut args = crate::args::parse(argv, var("RBR_DATA"), var("RBR_RSF"))?;
        let data = Data::new(args.data.clone(), var("RBR_PATCH"));
        if let (Some(rsf), true) = (&args.rsf, args.stage.is_empty()) {
            let (_, weather) = crate::race::race_weather(&args, rsf.id)?;
            args.stage = rsf.stage(weather.letter_char());
        }
        let stage = StageData { btb: args.btb.is_some(), ..stage_data(&data, &args.stage, car_pack::SLOT)? };
        let (data, race) = crate::race::race(&args, data, &stage, car_pack::SLOT)?;
        Ok(Ready { data, name: args.stage, stage, race })
    }

    /// A quick race in good weather on the retail stage `name`, in car 5 on tyre 3.
    pub fn retail(data: &Data, ngp: &Path, name: &str) -> Ready {
        let stage = stage_data(data, name, 5).unwrap();
        let weather = weather::quick_race(&Season::load(), stage.number, Preset::Good, Draws::default()).unwrap();
        let race = Race::quick_race(stage.number, 5, 3, weather, ngp.to_owned());
        Ready { data: data.clone(), name: name.to_owned(), stage, race }
    }

    /// The rally school's lesson `index`, in [`Ready::retail`]'s car.
    pub fn lesson(data: &Data, ngp: &Path, index: u32) -> Ready {
        let lesson = Lesson::new(index).unwrap();
        let ready = Ready::retail(data, ngp, &format!("track-{}_M", lesson.map()));
        Ready { race: ready.race.in_school(lesson), ..ready }
    }

    /// The race booted with NGP's car; with `camera_go` the start waits for the camera, as in a live run.
    pub fn live(&self, camera_go: bool) -> Live<'_> {
        Live::boot(&self.data, &self.name, &self.race, &self.stage, Default::default(), camera_go).unwrap()
    }

    /// Our car for the race, on the players' engine model, and its spec.
    pub fn car(&self) -> Result<(SpecCar, rerbr_car_physics::Car), String> {
        let chosen = physical::race_car(&self.race, None)?;
        let car = physical::build(&self.race, &chosen, crate::profile::Profile::PHYSICAL.engine)?;
        Ok((chosen.spec, car))
    }
}
