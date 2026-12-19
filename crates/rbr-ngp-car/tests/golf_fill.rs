//! Our Golf (`data/cars/vw-golf-ii-gti-16v-gra`) filled into NGP's own Golf pack (`RBR_RSF`'s `rsfdata/cars`, skipped
//! without it): the kept axles stand where the spec says, rested as the fill rests them.

use rbr_ngp_car::fill::{default_dirs, fill_ngp, load_peers};
use rbr_ngp_car::geometry::{from_pack, pose, Params};
use rbr_ngp_car::lsp_patch::Lsp;
use rbr_ngp_car::{export, read_car};
use std::path::{Path, PathBuf};

#[test]
fn the_kept_axles_stand_the_specs_wheelbase_and_track_apart_at_rest() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
    let (mut peers, _) = load_peers(&default_dirs(Some(&rsf)));
    peers.retain(|p| p.name == "VW Golf II GTI 16V GrpA");
    if peers.is_empty() {
        return;
    }
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
    let mut car = read_car(&spec).unwrap();
    let (wheelbase, tracks) =
        (car.wheelbase.unwrap(), [car.axle_geometry[0].track.unwrap(), car.axle_geometry[1].track.unwrap()]);
    fill_ngp(&mut car, &peers).unwrap();
    let files = export(&car).unwrap();
    let lsp =
        |name: &str| Lsp::new(String::from_utf8(files.iter().find(|f| f.name == name).unwrap().bytes.clone()).unwrap());
    let (tarmac, setup, opts) = (lsp("tarmac.lsp"), lsp("setups/d_tarmac.lsp"), lsp("r_tarmac.lsp"));
    let travel = Params::default().static_travel;
    let hub = |i: usize| {
        let g = from_pack(&tarmac, &setup, &opts, i).unwrap();
        pose(&g, travel, 0.0).wheel_centre
    };
    assert!((hub(2)[1] - hub(0)[1] - wheelbase).abs() < 1e-3, "wheelbase {}", hub(2)[1] - hub(0)[1]);
    for (i, track) in [(0, tracks[0]), (2, tracks[1])] {
        assert!((hub(i)[0] - hub(i + 1)[0] - track).abs() < 1e-3, "track {}", hub(i)[0] - hub(i + 1)[0]);
    }
}

#[test]
fn the_kept_axles_rest_at_the_specs_camber_and_toe() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
    let (mut peers, _) = load_peers(&default_dirs(Some(&rsf)));
    peers.retain(|p| p.name == "VW Golf II GTI 16V GrpA");
    if peers.is_empty() {
        return;
    }
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
    let mut car = read_car(&spec).unwrap();
    // A front toe the baseline does not have, so the solve has to move the rod.
    car.axles[0].static_toe_deg = Some(0.15);
    let want = [(-2.0, 0.15), (-2.0, 0.15), (-1.5, 0.10), (-1.5, 0.10)];
    fill_ngp(&mut car, &peers).unwrap();
    let files = export(&car).unwrap();
    let lsp =
        |name: &str| Lsp::new(String::from_utf8(files.iter().find(|f| f.name == name).unwrap().bytes.clone()).unwrap());
    let (tarmac, setup, opts) = (lsp("tarmac.lsp"), lsp("setups/d_tarmac.lsp"), lsp("r_tarmac.lsp"));
    let travel = Params::default().static_travel;
    for (i, (camber, toe_in)) in want.into_iter().enumerate() {
        let p = pose(&from_pack(&tarmac, &setup, &opts, i).unwrap(), travel, 0.0);
        assert!((p.camber_deg() - camber).abs() < 0.02, "wheel {i}: camber {}", p.camber_deg());
        assert!((-p.toe_out_deg() - toe_in).abs() < 0.01, "wheel {i}: toe-in {}", -p.toe_out_deg());
    }
}

fn pack_text(files: &[rbr_ngp_car::PackFile], name: &str) -> Lsp {
    Lsp::new(String::from_utf8(files.iter().find(|f| f.name == name).unwrap().bytes.clone()).unwrap())
}

#[test]
fn each_surface_is_filled_with_its_own_car_and_its_ranges_hold_the_defaults() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
    let (mut peers, _) = load_peers(&default_dirs(Some(&rsf)));
    peers.retain(|p| p.name == "VW Golf II GTI 16V GrpA");
    if peers.is_empty() {
        return;
    }
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars/vw-golf-ii-gti-16v-gra/car.json");
    let mut car = read_car(&spec).unwrap();
    let (tarmac_spring, gravel_spring) = (
        car.resolve(Some("tarmac"), car.default_setup_for("tarmac")).unwrap().corners[0].spring_rate.unwrap(),
        car.resolve(Some("gravel"), car.default_setup_for("gravel")).unwrap().corners[0].spring_rate.unwrap(),
    );
    assert!(tarmac_spring != gravel_spring);
    // A gravel front rebound far past the reference's range (10000): its range must reach it, tarmac's must not.
    car.setups.get_mut("default-gravel").unwrap().patch.insert("corners.LF.rebound_damping".into(), 15000.0.into());
    fill_ngp(&mut car, &peers).unwrap();
    let files = export(&car).unwrap();
    let get = |file: &str, group: &str, key: &str| -> f64 {
        pack_text(&files, file).get(&[group], key).unwrap().split_whitespace().next().unwrap().parse().unwrap()
    };
    let spring = |s: &str| get(&format!("setups/d_{s}.lsp"), "SpringDamperLF", "SpringStiffness");
    // The two surfaces' springs stand in the ratio of the spec's (the strut's conversion is the same for both).
    let ratio = spring("gravel") / spring("tarmac");
    assert!((ratio - gravel_spring / tarmac_spring).abs() < 0.02, "gravel/tarmac spring {ratio}");
    assert_eq!(spring("gravel"), spring("snow"), "snow takes the gravel variant");
    let rebound = |s: &str| get(&format!("setups/d_{s}.lsp"), "SpringDamperLF", "DampingRebound");
    let range_end = |s: &str| get(&format!("r_{s}.lsp"), "SpringDamperOptionsLF", "DampReboundMax");
    assert!((rebound("gravel") - 15000.0).abs() < 1.0, "gravel rebound {}", rebound("gravel"));
    for s in ["tarmac", "gravel", "snow"] {
        assert!(range_end(s) >= rebound(s), "{s}: range end {} under the default {}", range_end(s), rebound(s));
    }
    assert!(range_end("tarmac") < 15000.0, "a range is widened only for its own surface's default");
    // Reverse is a negative row: NGP drives backwards by it.
    for s in ["tarmac", "gravel", "snow"] {
        let reverse = get(&format!("r_{s}.lsp"), "DriveOptions", "GearList01Gear");
        assert!(reverse < 0.0, "{s}: reverse row {reverse}");
    }
    // Each surface's running pressures are the spec's own (its default setups state them), so the page shows what the
    // car runs.
    let pressure = |s: &str, tyre: &str| get(&format!("setups/d_{s}.lsp"), tyre, "Pressure");
    for s in ["tarmac", "gravel", "snow"] {
        let own = car.resolve(car.variant_for(s), car.default_setup_for(s)).unwrap();
        assert_eq!(pressure(s, "TyreLF"), own.corners[0].tyre_pressure.unwrap(), "{s}");
        assert_eq!(pressure(s, "TyreLB"), own.corners[2].tyre_pressure.unwrap(), "{s}");
    }
}
