//! The model conversion over the player's own Assetto Corsa install (`AC_ROOT`) and an installed NGP car model as the
//! template (`AC_TEMPLATE_MODEL`, an `.sgc`; default the Fiesta R2 2019 of the launcher's cars folder); skipped without them.
use rbr_ac_cars::{
    car::AcCar,
    model,
    source::{CarData, Prefer},
};
use rbr_formats::sgc;
use std::path::PathBuf;

#[test]
fn the_r2_model_has_a_body_four_wheels_of_each_class_and_windows() {
    let Some(root) = std::env::var_os("AC_ROOT") else { return };
    let car_dir = PathBuf::from(root).join("content/cars/R2_ford_fiesta_2020");
    let template = std::env::var_os("AC_TEMPLATE_MODEL").map(PathBuf::from).or_else(|| {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".local/share/rerbr/cars/Cars/Fiesta_R2_2019/Fiesta_R2_2019.sgc"))
    });
    let Some(template) = template.filter(|t| car_dir.is_dir() && t.is_file()) else { return };
    let car = AcCar::read("R2", &CarData::open(&car_dir, Prefer::Archive).unwrap()).unwrap();
    let out = std::env::temp_dir().join(format!("rbr-ac-cars-model-{}", std::process::id()));
    let options = model::Options { car: car_dir, template, skin: None, name: Some("R2_test".into()), cancel: None };
    let report = model::convert(&car, &options, &out).unwrap();
    let elements = sgc::parse(&std::fs::read(&report.model).unwrap()).unwrap();
    let meshes: Vec<String> = elements
        .iter()
        .filter_map(|e| match e {
            sgc::Element::Mesh(m) => Some(m.node.name.clone()),
            _ => None,
        })
        .collect();
    assert!(meshes.iter().any(|n| n == "e_body"));
    for class in ["tarmac", "gravel", "snow"] {
        for side in ["lf", "rf", "lb", "rb"] {
            assert!(meshes.contains(&format!("e_wheel_{class}_{side}")), "{class} {side}");
        }
    }
    assert!(meshes.iter().any(|n| n.starts_with("e_window_")));
    // The cockpit: the cabin for both sets, the exterior parts over the dash, the wheel in both.
    for part in ["i_internal", "e_internal", "i_body", "i_steeringwheel", "e_steeringwheel"] {
        assert!(meshes.iter().any(|n| n == part), "{part}");
    }
    let wheel = elements
        .iter()
        .find_map(|e| match e {
            sgc::Element::Mesh(m) if m.node.name == "i_steeringwheel" => Some(m),
            _ => None,
        })
        .unwrap();
    // The hub is in the cabin: on the driver's side, above the floor, forward of the rear axle.
    let hub = [wheel.node.world[0][3], wheel.node.world[1][3], wheel.node.world[2][3]];
    assert!(hub[0].abs() > 0.15 && hub[1] > 0.5 && hub[2] < -1.0 && hub[2] > -1.9, "{hub:?}");
    let folder = out.join("Cars/R2_test");
    let ini = std::fs::read_to_string(folder.join("R2_test.ini")).unwrap();
    assert!(ini.contains("[Cam_internal]") && ini.contains("[i_internal]"));
    // The finishes: every one has its three Fresnel levels and a Phong of five numbers, on a texture with a normal map (the
    // renderer reads the alpha as the specular only with one).
    let shaders = std::fs::read_to_string(folder.join("R2_test_shaders.ini")).unwrap();
    assert!(shaders.contains("Finish = exterior"), "the chrome and the lamps take a finish");
    let numbers = |prefix: &str| -> Vec<usize> {
        shaders.lines().filter_map(|l| l.strip_prefix(prefix)).map(|v| v.split_whitespace().count()).collect()
    };
    assert!(numbers("FinishFresnel = ").iter().all(|&n| n == 3));
    assert!(numbers("FinishPhong = ").iter().all(|&n| n == 5));
    assert!(numbers("FinishFresnel = ").len() == numbers("FinishPhong = ").len());
    assert!(shaders.matches("Finish = ").count() <= shaders.matches("_bump_bitmap]").count());
    assert!(folder.join("R2_test.ini").is_file() && folder.join("R2_test_shaders.ini").is_file());
    assert!(std::fs::read_dir(folder.join("textures")).unwrap().count() > 3);
    std::fs::remove_dir_all(out).ok();
}
