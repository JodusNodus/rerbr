//! Adding the Fiesta R2 of the player's own Assetto Corsa install (`AC_ROOT`) to a temporary spec cars folder, over
//! the NGP packs of `RBR_RSF` and a temporary added cars folder (the player's list and models linked in, never
//! written: a template needs one of its models); skipped without them.
use rbr_ac_cars::add;
use std::path::PathBuf;

#[test]
fn the_r2_is_added_as_a_spec_car_with_its_model_and_bank_and_added_again() {
    let (Some(root), Some(rsf)) = (std::env::var_os("AC_ROOT"), std::env::var_os("RBR_RSF")) else {
        eprintln!("skipped: AC_ROOT or RBR_RSF is not set");
        return;
    };
    let car = PathBuf::from(root).join("content/cars/R2_ford_fiesta_2020");
    let Some(player) =
        rbr_btb::player::player_folder().map(|p| p.join("cars")).filter(|p| p.join("cars.ini").is_file())
    else {
        eprintln!("skipped: no added cars with a model to use as the template");
        return;
    };
    if !car.is_dir() {
        return;
    }
    // A throwaway added cars folder: the player's list and models linked in, never written.
    let cars = std::env::temp_dir().join(format!("rbr-ac-cars-add-{}", std::process::id()));
    std::fs::create_dir_all(cars.join("Cars")).unwrap();
    std::fs::copy(player.join("cars.ini"), cars.join("cars.ini")).unwrap();
    for e in std::fs::read_dir(player.join("Cars")).unwrap().flatten() {
        std::os::unix::fs::symlink(e.path(), cars.join("Cars").join(e.file_name())).unwrap();
    }
    let before = std::fs::read_to_string(cars.join("cars.ini")).unwrap();
    let vehicles = std::env::temp_dir().join(format!("rbr-ac-cars-vehicles-{}", std::process::id()));
    std::fs::create_dir_all(&vehicles).ok();
    let dirs = vec![PathBuf::from(rsf).join("rsfdata/cars")];
    let added = add::add(&car, &cars, &vehicles, &dirs, None).unwrap();
    assert_eq!(added.id, "ac-r2_ford_fiesta_2020");
    assert_eq!(added.name, "R2 Ford Fiesta '20");

    let vehicle = vehicles.join(&added.id);
    let spec = rbr_car_spec::car::Car::read(&vehicle.join("car.json")).unwrap();
    assert_eq!(spec.name, added.name);
    assert!(spec.namespaces.contains_key("ngp"), "the filled spec carries its ngp namespace");
    // The template's group and year, from its cars.ini section.
    let sections = rbr_formats::ini::parse(&before).unwrap();
    let template = sections.iter().find(|s| s.name == added.template).unwrap();
    assert_eq!(spec.group.as_deref(), template.get("group"));
    assert_eq!(spec.year.map(|y| y.to_string()).as_deref(), template.get("year"));
    assert!(vehicle.join("Cars/AC_R2_ford_fiesta_2020/AC_R2_ford_fiesta_2020.sgc").is_file());
    assert!(added.notes.iter().any(|n| n.starts_with("sound: the car's own")), "{:?}", added.notes);
    let audio = vehicle.join("AudioFMOD");
    let names = std::fs::read(audio.join("AC_R2_ford_fiesta_2020.strings.bank")).unwrap();
    let bank =
        rbr_formats::fmod::parse(std::fs::read(audio.join("AC_R2_ford_fiesta_2020.bank")).unwrap(), &names).unwrap();
    assert_eq!(bank.playable(), Ok(()));
    // Nothing written in the added cars: no pack, no section, no model or bank there.
    assert_eq!(std::fs::read_to_string(cars.join("cars.ini")).unwrap(), before);
    assert!(!cars.join("rsfdata/cars").join(&added.name).exists());
    assert!(!cars.join("Cars/AC_R2_ford_fiesta_2020").exists());
    assert!(!cars.join("AudioFMOD/AC_R2_ford_fiesta_2020.bank").exists());

    let again = add::add(&car, &cars, &vehicles, &dirs, None).unwrap();
    assert_eq!(again.id, added.id);
    assert_eq!(std::fs::read_dir(&vehicles).unwrap().count(), 1, "re-adding replaces the one folder");
    assert_eq!(std::fs::read_to_string(cars.join("cars.ini")).unwrap(), before);
    std::fs::remove_dir_all(&cars).ok();
    std::fs::remove_dir_all(&vehicles).ok();
}
