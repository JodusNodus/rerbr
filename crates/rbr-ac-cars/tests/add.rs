//! Adding the Fiesta R2 of the player's own Assetto Corsa install (`AC_ROOT`) to a temporary added cars folder, over
//! the NGP packs of `RBR_RSF` and the launcher's cars folder (a template needs one of its models); skipped without them.
use rbr_ac_cars::add;
use rbr_formats::ini;
use std::path::PathBuf;

#[test]
fn the_r2_is_added_with_a_pack_a_model_and_a_section_and_added_again_keeping_its_id() {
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
    // A throwaway cars folder: the player's list and models linked in, never written.
    let cars = std::env::temp_dir().join(format!("rbr-ac-cars-add-{}", std::process::id()));
    std::fs::create_dir_all(cars.join("Cars")).unwrap();
    std::fs::copy(player.join("cars.ini"), cars.join("cars.ini")).unwrap();
    for e in std::fs::read_dir(player.join("Cars")).unwrap().flatten() {
        std::os::unix::fs::symlink(e.path(), cars.join("Cars").join(e.file_name())).unwrap();
    }
    let dirs = vec![PathBuf::from(rsf).join("rsfdata/cars")];
    let added = add::add(&car, &cars, &dirs, None).unwrap();
    assert_eq!(added.name, "R2 Ford Fiesta '20 (Assetto Corsa)");

    let pack = cars.join("rsfdata/cars").join(&added.name);
    for file in ["common.lsp", "tarmac.lsp", "r_gravel.lsp", "setups/d_snow.lsp"] {
        assert!(pack.join(file).is_file(), "{file}");
    }
    assert!(cars.join("Cars/AC_R2_ford_fiesta_2020/AC_R2_ford_fiesta_2020.sgc").is_file());
    let section = |cars: &std::path::Path| {
        let list = ini::parse(&std::fs::read_to_string(cars.join("cars.ini")).unwrap()).unwrap();
        list.into_iter().find(|s| s.name == added.name).unwrap()
    };
    let first = section(&cars);
    assert_eq!(first.get("drive"), Some("FWD"));
    assert_eq!(first.get("model"), Some("AC_R2_ford_fiesta_2020/AC_R2_ford_fiesta_2020"));
    assert_eq!(first.get("name"), Some(added.name.as_str()));
    // The car's own sound: its bank and GUIDs under AudioFMOD/, named by the section.
    assert_eq!(first.get("bank"), Some("AC_R2_ford_fiesta_2020"));
    assert!(added.notes.iter().any(|n| n.starts_with("sound: the car's own")), "{:?}", added.notes);
    let audio = cars.join("AudioFMOD");
    let names = std::fs::read(audio.join("AC_R2_ford_fiesta_2020.strings.bank")).unwrap();
    let bank =
        rbr_formats::fmod::parse(std::fs::read(audio.join("AC_R2_ford_fiesta_2020.bank")).unwrap(), &names).unwrap();
    assert_eq!(bank.playable(), Ok(()));

    add::add(&car, &cars, &dirs, None).unwrap();
    let again = section(&cars);
    assert_eq!(again.get("id"), first.get("id"));
    assert_eq!(std::fs::read_to_string(cars.join("cars.ini")).unwrap().matches("[R2 Ford Fiesta").count(), 1);
    std::fs::remove_dir_all(cars).ok();
}
