//! The checks' car, our Golf (`docs/cars.md`), filled into NGP's own Golf pack (`RBR_RSF`'s `rsfdata/cars`; skipped
//! without either): the axles stand where the spec says, rested as the fill rests them.

use rbr_car_spec::fixture::checks_spec;
use rbr_ngp_car::export;
use rbr_ngp_car::fill::{default_dirs, fill_ngp, load_peers};
use rbr_ngp_car::geometry::{from_pack, pose, stance, Params};
use rbr_ngp_car::lsp_patch::Lsp;
use std::path::PathBuf;

#[test]
fn generated_bias_locks_read_back_once_on_every_surface() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
    let (peers, _) = load_peers(&default_dirs(Some(&rsf)));
    let Some(mut car) = checks_spec() else { return };
    car.driveline.diffs.front.kind = Some(rbr_car_spec::parts::DiffKind::TorqueBiasing);
    for (surface, power) in [("tarmac", 0.55), ("gravel", 0.35), ("snow", 0.125)] {
        let patch = &mut car.setups.get_mut(&format!("default-{surface}")).unwrap().patch;
        patch.insert("driveline.diffs.front.lock_power".into(), power.into());
        patch.insert("driveline.diffs.front.lock_coast".into(), 0.04.into());
    }
    let own = rbr_ngp_car::own::Own::of(&car, &Default::default(), &peers).unwrap();
    let laid = own.lay_over(&car, &peers).unwrap();
    assert_eq!(laid.setups, car.setups);
    let files = export(&laid).unwrap();
    let read = rbr_ngp_car::import("generated", &files).unwrap().car;
    let garage = rbr_ngp_car::import_like(&laid, &files).unwrap().car;
    assert_eq!(garage.driveline.diffs, read.driveline.diffs);
    for (surface, power) in [("tarmac", 0.495), ("gravel", 0.35), ("snow", 0.125)] {
        let actual = read.resolve(read.variant_for(surface), read.default_setup_for(surface)).unwrap();
        assert_eq!(actual.driveline.diffs.front.lock_power, Some(power), "{surface}");
        assert_eq!(actual.driveline.diffs.front.lock_coast, Some(0.04), "{surface}");
    }
}

#[test]
fn each_surface_uses_the_discs_its_brake_pressures_were_solved_for() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
    let (peers, _) = load_peers(&default_dirs(Some(&rsf)));
    let Some(mut car) = checks_spec() else { return };
    car.brakes.disc_ventilated = [Some(true), Some(false)];
    for (surface, radius, mass) in [
        ("tarmac", [0.1775, 0.15], [7.7, 6.2]),
        ("gravel", [0.15, 0.15], [6.2, 6.2]),
        ("snow", [0.15, 0.14], [6.2, 5.0]),
    ] {
        let patch = &mut car.setups.get_mut(&format!("default-{surface}")).unwrap().patch;
        patch.insert("brakes.disc_radius".into(), radius.into());
        patch.insert("brakes.disc_mass".into(), mass.into());
    }
    let own = rbr_ngp_car::own::Own::of(&car, &Default::default(), &peers).unwrap();
    let files = export(&own.lay_over(&car, &peers).unwrap()).unwrap();
    let read = rbr_ngp_car::import("generated", &files).unwrap().car;
    for s in ["tarmac", "gravel", "snow"] {
        let source = car.resolve(car.variant_for(s), car.default_setup_for(s)).unwrap().brakes;
        let actual = read.resolve(read.variant_for(s), read.default_setup_for(s)).unwrap().brakes;
        assert_eq!(actual.disc_ventilated, source.disc_ventilated, "{s}");
        let bias = source.front_share.unwrap();
        for i in 0..4 {
            let radius = source.disc_radius[i / 2].unwrap() * 0.81;
            let torque = source.total_torque.unwrap() * if i < 2 { bias } else { 1.0 - bias } / 2.0;
            assert!((actual.wheels[i].effective_radius.unwrap() - radius).abs() < 1e-6, "{s} wheel {i}");
            assert!((actual.max_torque(i).unwrap() - torque).abs() < 0.01, "{s} wheel {i}");
        }
    }
}

#[test]
fn the_axles_stand_the_specs_wheelbase_and_track_apart_at_rest() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
    let (mut peers, _) = load_peers(&default_dirs(Some(&rsf)));
    peers.retain(|p| p.name.replace('_', " ").starts_with("VW Golf II GTI 16V GrpA"));
    if peers.is_empty() {
        return;
    }
    let Some(mut car) = checks_spec() else { return };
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
        // The spec's track is the design height's; the linkage moves it a little to where the springs rest.
        assert!((hub(i)[0] - hub(i + 1)[0] - track).abs() < 4e-3, "track {}", hub(i)[0] - hub(i + 1)[0]);
    }
}

#[test]
fn the_axles_rest_at_the_specs_camber_and_toe() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else { return };
    let (mut peers, _) = load_peers(&default_dirs(Some(&rsf)));
    peers.retain(|p| p.name.replace('_', " ").starts_with("VW Golf II GTI 16V GrpA"));
    if peers.is_empty() {
        return;
    }
    let Some(mut car) = checks_spec() else { return };
    // A front toe the baseline does not have, so the solve has to move the rod.
    car.axles[0].static_toe_deg = Some(0.15);
    let own = car.resolve(car.variant_for("tarmac"), car.default_setup_for("tarmac")).unwrap();
    let want = [0, 0, 1, 1].map(|a| (own.axles[a].static_camber_deg.unwrap(), own.axles[a].static_toe_deg.unwrap()));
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
    peers.retain(|p| p.name.replace('_', " ").starts_with("VW Golf II GTI 16V GrpA"));
    if peers.is_empty() {
        return;
    }
    let Some(mut car) = checks_spec() else { return };
    let (tarmac_spring, gravel_spring) = (
        car.resolve(Some("tarmac"), car.default_setup_for("tarmac")).unwrap().corners[0].spring_rate.unwrap(),
        car.resolve(Some("gravel"), car.default_setup_for("gravel")).unwrap().corners[0].spring_rate.unwrap(),
    );
    assert!(tarmac_spring != gravel_spring);
    // A gravel front rebound far past our range (15000): its range must reach it, tarmac's must not.
    car.setups.get_mut("default-gravel").unwrap().patch.insert("corners.LF.rebound_damping".into(), 40000.0.into());
    let stated = car.clone();
    fill_ngp(&mut car, &peers).unwrap();
    let files = export(&car).unwrap();
    let get = |file: &str, group: &str, key: &str| -> f64 {
        pack_text(&files, file).get(&[group], key).unwrap().split_whitespace().next().unwrap().parse().unwrap()
    };
    let spring = |s: &str| get(&format!("setups/d_{s}.lsp"), "SpringDamperLF", "SpringStiffness");
    // The two surfaces' springs stand in the ratio of the spec's, but for each surface's own strut.
    let ratio = spring("gravel") / spring("tarmac");
    assert!((ratio - gravel_spring / tarmac_spring).abs() < 0.05, "gravel/tarmac spring {ratio}");
    // Snow takes the gravel variant; its top mount is its own, so its strut's conversion is too.
    assert!((spring("snow") / spring("gravel") - 1.0).abs() < 0.02, "snow spring {}", spring("snow"));
    let rebound = |s: &str| get(&format!("setups/d_{s}.lsp"), "SpringDamperLF", "DampingRebound");
    let range_end = |s: &str| get(&format!("r_{s}.lsp"), "SpringDamperOptionsLF", "DampReboundMax");
    assert!(rebound("gravel") > 15000.0, "gravel rebound {}", rebound("gravel"));
    for s in ["tarmac", "gravel", "snow"] {
        assert!(range_end(s) >= rebound(s), "{s}: range end {} under the default {}", range_end(s), rebound(s));
    }
    assert!(range_end("tarmac") < rebound("gravel"), "a range is widened only for its own surface's default");
    // Each surface's wheels rest at the height its own springs carry the car at.
    let height = |s: &str, axle: usize| {
        let (keys, setup, opts) = (format!("{s}.lsp"), format!("setups/d_{s}.lsp"), format!("r_{s}.lsp"));
        let g = from_pack(&pack_text(&files, &keys), &pack_text(&files, &setup), &pack_text(&files, &opts), 2 * axle);
        pose(&g.unwrap(), Params::default().static_travel, 0.0).wheel_centre[2] - Params::default().ground_z
    };
    for (s, axle) in [("tarmac", 0), ("tarmac", 1), ("gravel", 0), ("gravel", 1)] {
        let own = stance(&stated.resolve(Some(s), stated.default_setup_for(s)).unwrap(), axle == 1).unwrap().height;
        assert!((height(s, axle) - own).abs() < 1e-3, "{s} axle {axle}: {} against {own}", height(s, axle));
    }
    // Reverse is a negative row: NGP drives backwards by it.
    for s in ["tarmac", "gravel", "snow"] {
        let reverse = get(&format!("r_{s}.lsp"), "DriveOptions", "GearList01Gear");
        assert!(reverse < 0.0, "{s}: reverse row {reverse}");
    }
    // The drop gears to choose among are the car's own final drives, the one it drives on among them.
    for s in ["tarmac", "gravel", "snow"] {
        let own = stated.resolve(stated.variant_for(s), stated.default_setup_for(s)).unwrap();
        let list = own.setup["driveline.final_drive"].values.as_ref().unwrap();
        let option = |key: &str| get(&format!("r_{s}.lsp"), "DriveOptions", key);
        let ratio = |id: u32| option(&format!("GearList{id:02}Pinion")) / option(&format!("GearList{id:02}Gear"));
        let near = |a: f64, b: f64| (a / b - 1.0).abs() < 0.003;
        let ids = option("DropGearOptionsMin") as u32..=option("DropGearOptionsMax") as u32;
        assert_eq!(ids.clone().count(), 3, "{s}");
        assert!(ids.clone().all(|id| list.iter().any(|&f| near(ratio(id), f))), "{s}: {list:?}");
        let id = get(&format!("setups/d_{s}.lsp"), "Drive", "DropGearId") as u32;
        assert!(ids.contains(&id) && near(ratio(id), own.driveline.final_drive.unwrap()), "{s}: {}", ratio(id));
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
