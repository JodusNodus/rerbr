//! Each mapping and its inverse on synthetic pack text (no game files).

use rbr_ngp_car::{export, import, PackFile};

fn file(name: &str, text: &str) -> PackFile {
    PackFile { name: name.into(), bytes: text.as_bytes().to_vec() }
}

fn tq(shape_peak: &str) -> String {
    let mut s = String::new();
    for k in 0..16 {
        s += &format!("Tq_{k:02}_RPM_NGP {}\n", k * 500);
    }
    for k in 0..16 {
        let v = if k == 5 { shape_peak.to_owned() } else { format!("0.{}", 3 + k % 5) };
        s += &format!("Tq_{k:02}_NGP {v}\n");
    }
    s
}

fn pack(shape_peak: &str, gravel_radius: &str) -> Vec<PackFile> {
    let common = format!(
        "((\"PhysicsEngine\" DefManager (\n(\"CarBody\" (\"CAR_BODY\" vecCenterOfGravity 0 -1.3 0.32))\n\
         (\"Car\" (\"CAR_ROOT\" InverseMass 0.001 ; a comment 7\n vecLocalInverseInertiaDiagonal 0.001 0.004 0.0005\n\
         FrontArea 2.0 DragCoefficient 0.4 EffWheelRadius 0.3 MaxSteeringLock 0.6 SteeringRackRatio 0.05\n\
         FrontDownforce_NGP 1000 RearDownforce_NGP 1500\n Engine (\"Engine\" {} )\n\
         Drive (\"Drive\" EngineInertia 0.1 GearBoxInertiaIn 0.02 GearBoxInertiaOut 0.01 MidBrakeTempCOF_NGP 0.6\n\
         BrakeRadiusEff_LF_NGP 0.12 BrakePistonArea_LF_NGP 0.004 BrakeVentArea_LF_NGP 0.07 BrakeVentArea_LR_NGP 0.0 \
         Unknown_NGP 5)\n\
         ControlUnit (\"ControlUnit\" RPMLimit 7000)))))\n",
        tq(shape_peak)
    );
    let surface = |r: &str| {
        format!(
            "((\"PhysicsEngine\" DefManager ((\"Car\" (\"CAR_ROOT\" Drive (\"Drive\" BrakeRadiusEff_LF_NGP {r}))) \
             (\"Wheel\" (\"CAR_WHEEL_LF\" InverseMass 0.02 vecDriveAxleJointPos_VF 0.3 -2.5 0.2)) \
             (\"Wheel\" (\"CAR_WHEEL_LB\" InverseMass 0.025 vecDriveAxleJointPos_VF 0.3 0 0.2)))))"
        )
    };
    let options = "((\"(null)\" CarOptions (\"(null)\" InverseMass 0.001 MaxSteeringLockRangeMin 0.3 MaxSteeringLockRangeMax 1.2 MaxSteeringLockRangeStep 0.05)\nEngineOptions (\"(null)\" IdleRPM_NGP 1000 MaxTorque_NGP 400)\n\
                    DriveOptions (\"(null)\" DriveTrainLoss_NGP 12 Features_NGP 5 GearList00Pinion 0 GearList00Gear 0 \
                    GearList01Pinion 10 GearList01Gear -32 GearList02Pinion 0 GearList02Gear 0 GearList03Pinion 12 GearList03Gear 36 \
                    GearList04Pinion 20 GearList04Gear 30 GearList05Pinion 24 GearList05Gear 25 GearList06Pinion 50 GearList06Gear 12)))";
    let setup = "((\"CarSetup\" Car (\"Car\" MaxSteeringLock 0.6 FrontRollBarStiffness 20000)\n\
                  Drive (\":-D\" MaxBrakePressureFront 6000000 GearId0 1 GearId1 2 GearId2 3 GearId3 4 FinalDriveId 5 DropGearId 6)\n\
                  SpringDamperLF (\":-D\" SpringStiffness 50000 DampingBump 6000)))";
    vec![
        file("common.lsp", &common),
        file("tarmac.lsp", &surface("0.12")),
        file("gravel.lsp", &surface(gravel_radius)),
        file("r_tarmac.lsp", options),
        file("setups/d_tarmac.lsp", setup),
        file("notes.txt", "free text"),
    ]
}

#[test]
fn each_mapping_converts_and_inverts() {
    let done = import("t", &pack("1.0", "0.12")).unwrap();
    assert!(done.report.unclaimed.is_empty(), "{:?}", done.report.unclaimed);
    let c = &done.car;
    assert!((c.mass.unwrap() - 1000.0).abs() < 1e-9);
    let i = c.inertia.unwrap(); // roll, pitch, yaw from NGP's [x, y, z] diagonal
    assert!((i[0] - 250.0).abs() < 1e-9 && (i[1] - 1000.0).abs() < 1e-9 && (i[2] - 2000.0).abs() < 1e-9);
    assert_eq!(c.cg, Some([1.3, 0.0, 0.32]));
    assert_eq!((c.aero.frontal_area, c.tyre_radius), (Some(2.0), Some(0.3)));
    // Unread, a pack's solid discs would cool as if they had vanes.
    assert_eq!(c.brakes.disc_ventilated, [Some(true), Some(false)]);
    // NGP's DragCoefficient 0.4 is the true Cd times its reference density (its drag `0.5 (rho / rho_ref) x A v^2`).
    assert_eq!(c.aero.drag_coefficient, Some(0.4 / rbr_ngp_car::slots::NGP_DRAG_REFERENCE_DENSITY));
    let d = c.aero.downforce.unwrap();
    assert_eq!((d.front, d.rear), (1000.0, 1500.0));
    // MaxSteeringLock 0.6 is the steering wheel's turns to full lock: 0.6 turns of angle, one side.
    assert_eq!(c.steering.rack_travel_per_turn, Some(0.05));
    assert!((c.steering.steering_wheel_lock_rad.unwrap() - 0.6 * std::f64::consts::TAU).abs() < 1e-12);
    assert!((c.steering.turns_to_full_lock().unwrap() - 0.6).abs() < 1e-12);
    assert!((c.steering.rack_travel_at_full_lock().unwrap() - 0.03).abs() < 1e-12);
    // The lock range parameter names the same field, its turns read as radians too.
    let range = &c.setup["steering.steering_wheel_lock_rad"];
    assert!((range.min.unwrap() - 0.3 * std::f64::consts::TAU).abs() < 1e-12);
    assert!((range.max.unwrap() - 1.2 * std::f64::consts::TAU).abs() < 1e-12);
    assert!((range.step.unwrap() - 0.05 * std::f64::consts::TAU).abs() < 1e-12);
    let t = c.engine.torque.as_ref().unwrap();
    assert_eq!((t.points.len(), t.peak()), (16, Some((400.0, 2500.0))));
    assert_eq!((c.engine.idle_rpm, c.engine.rev_limit_rpm, c.engine.inertia), (Some(1000.0), Some(7000.0), Some(0.1)));
    assert!((c.driveline.efficiency.unwrap() - 0.88).abs() < 1e-12);
    assert_eq!(c.driveline.gearbox_inertia, Some([0.02, 0.01]));
    assert_eq!(c.brakes.pad_friction, Some(0.6));
    assert_eq!(c.brakes.max_pressure[0], Some(6.0e6));
    assert_eq!(c.axles[0].anti_roll_bar, Some(20000.0));
    assert_eq!((c.corners[0].spring_rate, c.corners[0].bump_damping), (Some(50000.0), Some(6000.0)));
    assert!((c.corners[2].unsprung_mass.unwrap() - 40.0).abs() < 1e-9);
    // Derived views.
    assert_eq!(c.wheelbase, Some(2.5));
    assert_eq!(c.driveline.layout, Some(rbr_car_spec::Layout::Rwd));
    assert_eq!(c.driveline.gear_ratios, vec![3.0, 1.5]);
    assert_eq!(c.driveline.reverse_ratio, Some(3.2));
    assert!((c.driveline.final_drive.unwrap() - 25.0 / 24.0 * 50.0 / 12.0).abs() < 1e-12);
    // Back: the same readings, and the free text file untouched.
    let back = export(c).unwrap();
    assert_eq!(back[5].bytes, b"free text");
    let again = import("t", &back).unwrap().car;
    assert_eq!(again, done.car);
}

#[test]
fn a_spec_without_the_lock_fails_naming_the_field() {
    let mut car = import("t", &pack("1.0", "0.12")).unwrap().car;
    car.steering.steering_wheel_lock_rad = None;
    let err = export(&car).unwrap_err();
    assert!(err.contains("steering.steering_wheel_lock_rad"), "{err}");
}

#[test]
fn an_edit_of_the_core_reaches_exactly_its_keys() {
    let mut car = import("t", &pack("1.0", "0.12")).unwrap().car;
    car.mass = Some(1250.0);
    car.cg = Some([1.0, 0.1, 0.3]);
    let back = String::from_utf8(export(&car).unwrap()[0].bytes.clone()).unwrap();
    assert!(back.contains("InverseMass 0.0008 "), "{back}");
    assert!(back.contains("vecCenterOfGravity 0.1 -1 0.3"), "{back}");
    assert!(back.contains("; a comment 7") && back.contains("Unknown_NGP 5"));
}

#[test]
fn a_surface_that_differs_is_a_variant_patch() {
    let done = import("t", &pack("1.0", "0.15")).unwrap();
    let plain = done.car.brakes.wheels[0].effective_radius;
    let gravel = done.car.resolve(Some("gravel"), None).unwrap().brakes.wheels[0].effective_radius;
    let tarmac = done.car.resolve(Some("tarmac"), None).unwrap().brakes.wheels[0].effective_radius;
    assert_eq!((plain, gravel, tarmac), (Some(0.12), Some(0.15), Some(0.12)));
    let back = export(&done.car).unwrap();
    assert!(String::from_utf8_lossy(&back[2].bytes).contains("BrakeRadiusEff_LF_NGP 0.15"));
}

#[test]
fn a_surface_body_value_is_the_variant_patch() {
    // The boot loads the surface file after the common file, so a surface's restated body values
    // (mass, centre of gravity, inertia, a corner's unsprung mass) are what runs on that surface:
    // they are the variant's patch, the common file's the base car's.
    let mut files = pack("1.0", "0.12");
    let gravel = String::from_utf8(files[2].bytes.clone()).unwrap();
    let gravel = gravel.replace(
        "(\"Car\" (\"CAR_ROOT\" Drive",
        "(\"CarBody\" (\"CAR_BODY\" vecCenterOfGravity 0 -1.3 0.35)) (\"Car\" (\"CAR_ROOT\" InverseMass 0.0008 \
         vecLocalInverseInertiaDiagonal 0.00125 0.005 0.000625 Drive",
    );
    let gravel = gravel.replace("\"CAR_WHEEL_LF\" InverseMass 0.02", "\"CAR_WHEEL_LF\" InverseMass 0.025");
    assert!(gravel.contains("InverseMass 0.0008") && gravel.contains("InverseMass 0.025"), "{gravel}");
    files[2].bytes = gravel.into_bytes();
    let done = import("t", &files).unwrap();
    assert!(done.report.unclaimed.is_empty(), "{:?}", done.report.unclaimed);
    let c = &done.car;
    assert!((c.mass.unwrap() - 1000.0).abs() < 1e-9 && c.cg.unwrap()[2] == 0.32);
    assert_eq!(c.inertia.unwrap(), [250.0, 1000.0, 2000.0]);
    assert!((c.corners[0].unsprung_mass.unwrap() - 50.0).abs() < 1e-9);
    let gravel = done.car.resolve(Some("gravel"), None).unwrap();
    assert!((gravel.mass.unwrap() - 1250.0).abs() < 1e-9 && gravel.cg.unwrap() == [1.3, 0.0, 0.35]);
    assert_eq!(gravel.inertia.unwrap(), [200.0, 800.0, 1600.0]);
    assert!((gravel.corners[0].unsprung_mass.unwrap() - 40.0).abs() < 1e-9);
    let tarmac = done.car.resolve(Some("tarmac"), None).unwrap();
    assert_eq!((tarmac.mass, tarmac.cg, tarmac.inertia), (c.mass, c.cg, c.inertia));
    let back = export(&done.car).unwrap();
    let gravel_text = String::from_utf8_lossy(&back[2].bytes);
    assert!(
        gravel_text.contains("InverseMass 0.0008") && gravel_text.contains("vecCenterOfGravity 0 -1.3 0.35"),
        "{gravel_text}"
    );
}

#[test]
fn a_torque_table_that_cannot_come_back_stays_in_the_namespace() {
    let done = import("t", &pack("0.9", "0.12")).unwrap();
    assert!(done.car.engine.torque.is_none());
    assert!(done.report.unclaimed.iter().any(|(id, _)| id == "engine.torque"));
    let back = export(&done.car).unwrap();
    assert!(String::from_utf8_lossy(&back[0].bytes).contains("Tq_05_NGP 0.9"));
}

#[test]
fn a_tyre_s_vertical_stiffness_maps_where_the_pack_states_it() {
    // No RSF pack states `CarcassStiffnessVertical_NGP`; a pack that does gives the core's field, N/m as it stands.
    let mut files = pack("1.0", "0.12");
    for f in &mut files[1..3] {
        let text = String::from_utf8(f.bytes.clone()).unwrap().replace(
            "InverseMass 0.02 ",
            "InverseMass 0.02 Tyre (\"Tyre\" CarcassRadius_NGP 0.3 CarcassStiffnessVertical_NGP 250000) ",
        );
        f.bytes = text.into_bytes();
    }
    let done = import("t", &files).unwrap();
    assert!(done.report.unclaimed.is_empty(), "{:?}", done.report.unclaimed);
    assert_eq!((done.car.tyres[0].vertical_stiffness, done.car.tyres[1].vertical_stiffness), (Some(250000.0), None));
    let mut car = done.car.clone();
    car.tyres[0].vertical_stiffness = Some(230000.0);
    let back = export(&car).unwrap();
    let tarmac = String::from_utf8(back[1].bytes.clone()).unwrap();
    assert!(tarmac.contains("CarcassStiffnessVertical_NGP 230000"), "{tarmac}");
    assert_eq!(import("t", &back).unwrap().car, car);
    // A pack without the key leaves the field absent.
    assert_eq!(import("t", &pack("1.0", "0.12")).unwrap().car.tyres[0].vertical_stiffness, None);
}

#[test]
fn a_surface_default_setup_resolves_its_own_gearing_and_handbrake() {
    let mut files = pack("1.0", "0.12");
    let get = |files: &[PackFile], name: &str| {
        String::from_utf8(files.iter().find(|f| f.name == name).unwrap().bytes.clone()).unwrap()
    };
    let options = get(&files, "r_tarmac.lsp");
    let setup = get(&files, "setups/d_tarmac.lsp");
    // Gravel: another third gear and final drive, a smaller handbrake share; tarmac keeps the default's.
    let gravel =
        setup.replace("GearId3 4", "GearId3 6").replace("FinalDriveId 5", "FinalDriveId 4 HandbrakePercentage_NGP 0.5");
    let common = get(&files, "common.lsp")
        .replace("BrakeRadiusEff_LF_NGP 0.12", "MaxHandbrakePressure 1000000 BrakeRadiusEff_LF_NGP 0.12");
    files.retain(|f| f.name != "common.lsp");
    files.push(file("common.lsp", &common));
    files.push(file("r_gravel.lsp", &options));
    files.push(file("setups/d_gravel.lsp", &gravel));
    let done = import("t", &files).unwrap();
    let at = |s: &str| done.car.resolve(Some(s), Some(&format!("default-{s}"))).unwrap();
    let (tarmac, g) = (at("tarmac"), at("gravel"));
    assert_ne!(tarmac.driveline.gear_ratios, g.driveline.gear_ratios);
    assert_eq!(tarmac.driveline.gear_ratios, done.car.driveline.gear_ratios);
    assert_eq!(g.driveline.gear_ratios.len(), tarmac.driveline.gear_ratios.len());
    assert!((tarmac.driveline.final_drive.unwrap() - 25.0 / 24.0 * 50.0 / 12.0).abs() < 1e-12);
    assert!((g.driveline.final_drive.unwrap() - 30.0 / 20.0 * 50.0 / 12.0).abs() < 1e-12);
    assert_eq!(g.driveline.reverse_ratio, tarmac.driveline.reverse_ratio);
    // The views are ignored on export: without the patches the pack comes back the same.
    let mut bare = done.car.clone();
    bare.setups.get_mut("default-gravel").unwrap().patch.clear();
    let bytes = |car: &rbr_car_spec::car::Car| export(car).unwrap().into_iter().map(|f| f.bytes).collect::<Vec<_>>();
    assert_eq!(bytes(&done.car), bytes(&bare));
}

#[test]
fn a_tyre_s_running_pressure_maps_per_wheel_with_the_surface_s_setup_and_range() {
    let mut files = pack("1.0", "0.12");
    let get = |files: &[PackFile], name: &str| {
        String::from_utf8(files.iter().find(|f| f.name == name).unwrap().bytes.clone()).unwrap()
    };
    let with_tyres = |text: &str, front: u32, rear: u32| {
        let head = text.trim_end().strip_suffix("))").unwrap();
        format!(
            "{head}\nTyreLF (\":-D\" Pressure {front})\nTyreRF (\":-D\" Pressure {front})\n\
             TyreLB (\":-D\" Pressure {rear})\nTyreRB (\":-D\" Pressure {rear})))"
        )
    };
    let setup = get(&files, "setups/d_tarmac.lsp");
    files.retain(|f| f.name != "setups/d_tarmac.lsp" && f.name != "r_tarmac.lsp");
    let range = |w: &str| {
        format!("TyreOptions{w} (\"(null)\" PressureMax 350000.0 PressureMin 150000.0 PressureStep 1000.0)\n")
    };
    let options = format!(
        "((\"(null)\" CarOptions (\"(null)\" InverseMass 0.001)\n{}{}{}{}))",
        range("LF"),
        range("RF"),
        range("LB"),
        range("RB")
    );
    files.push(file("r_tarmac.lsp", &options));
    files.push(file("setups/d_tarmac.lsp", &with_tyres(&setup, 200_000, 230_000)));
    files.push(file("r_gravel.lsp", &options));
    files.push(file("setups/d_gravel.lsp", &with_tyres(&setup, 220_000, 240_000)));
    let done = import("t", &files).unwrap();
    let pressures = |car: &rbr_car_spec::car::Car| car.corners.each_ref().map(|c| c.tyre_pressure);
    assert_eq!(pressures(&done.car), [Some(200_000.0), Some(200_000.0), Some(230_000.0), Some(230_000.0)]);
    let at = |s: &str| done.car.resolve(Some(s), Some(&format!("default-{s}"))).unwrap();
    assert_eq!(pressures(&at("gravel")), [Some(220_000.0), Some(220_000.0), Some(240_000.0), Some(240_000.0)]);
    assert_eq!(pressures(&at("tarmac")), pressures(&done.car));
    let range = &done.car.setup["corners.RR.tyre_pressure"];
    assert_eq!((range.min, range.max, range.step), (Some(150_000.0), Some(350_000.0), Some(1000.0)));
    // Back: the keys carry the core's values, and the pack imports to the same car.
    let mut car = done.car.clone();
    car.corners[1].tyre_pressure = Some(205_000.0);
    let back = export(&car).unwrap();
    assert!(get(&back, "setups/d_tarmac.lsp").contains("Pressure 205000"));
    assert!(get(&back, "setups/d_gravel.lsp").contains("Pressure 220000"));
    assert_eq!(import("t", &back).unwrap().car, car);
    assert_eq!(import("t", &export(&done.car).unwrap()).unwrap().car, done.car);
    // A car written before the pressure had its field keeps the range in NGP's name, on a variant too: it reads as the
    // field's, and the pack's holes for it fill.
    let mut now = done.car.clone();
    let patch = |name: &str| (format!("setup.{name}.max"), serde_json::json!(300_000.0));
    now.variants.get_mut("gravel").unwrap().patch.extend([patch("corners.RR.tyre_pressure")]);
    let mut old = now.clone();
    let gravel = &mut old.variants.get_mut("gravel").unwrap().patch;
    gravel.remove("setup.corners.RR.tyre_pressure.max").unwrap();
    gravel.extend([patch("ngp:TyreOptionsRB.Pressure")]);
    for (w, block) in [("LF", "LF"), ("RF", "RF"), ("LR", "LB"), ("RR", "RB")] {
        let range = old.setup.remove(&format!("corners.{w}.tyre_pressure")).unwrap();
        old.setup.insert(format!("ngp:TyreOptions{block}.Pressure"), range);
    }
    // A field's own range wins over the old name's.
    let lock = |max| rbr_car_spec::parts::SetupParam { max: Some(max), ..Default::default() };
    now.setup.insert("steering.steering_wheel_lock_rad".into(), lock(9.0));
    old.setup.insert("steering.steering_wheel_lock_rad".into(), lock(9.0));
    old.setup.insert("ngp:CarOptions.MaxSteeringLockRange".into(), lock(7.0));
    assert!(export(&old).is_err());
    assert_eq!(rbr_ngp_car::upgrade(&old.to_json()).unwrap(), now);
    // A pack without the keys leaves the fields absent.
    assert_eq!(pressures(&import("t", &pack("1.0", "0.12")).unwrap().car), [None; 4]);
}

#[test]
fn the_fitted_wheel_follows_the_surface_on_both_sides_of_the_axle() {
    fn wheels(surface: &str, carcass: f64, depth: f64, width: f64, offset: f64) -> PackFile {
        let wheels: String = ["LF", "RF", "LB", "RB"].map(|w| format!(
            r#"("CAR_WHEEL_{w}" Tyre ("Tyre" CarcassRadius_NGP {carcass} TreadDepth_NGP {depth} TreadWidth_NGP {width} HubOffset_NGP {offset}))"#
        )).join(" ");
        file(surface, &format!(r#"(( "Wheel" {wheels} ))"#))
    }
    let files = [
        wheels("gravel.lsp", 0.30, 0.015, 0.164, -0.044),
        wheels("snow.lsp", 0.29, 0.010, 0.11, -0.042),
        wheels("tarmac.lsp", 0.30, 0.010, 0.20, -0.05),
    ];
    let mut car = import("test", &files).unwrap().car;
    for (surface, radius, width, offset) in
        [("tarmac", 0.31, 0.20, -0.05), ("gravel", 0.315, 0.164, -0.044), ("snow", 0.30, 0.11, -0.042)]
    {
        let spec = car.resolve(None, car.default_setup_for(surface)).unwrap();
        for axle in &spec.tyres {
            assert!((axle.radius.unwrap() - radius).abs() < 1e-10);
            assert_eq!((axle.tread_width, axle.hub_offset), (Some(width), Some(offset)));
        }
    }
    let back = export(&car).unwrap();
    assert_eq!(import("test", &back).unwrap().car, car);
    car.variants.get_mut("gravel").unwrap().patch.insert("tyres.front.tread_width".into(), serde_json::json!(0.175));
    let back = export(&car).unwrap();
    let gravel = String::from_utf8_lossy(&back[0].bytes);
    assert_eq!(gravel.matches("TreadWidth_NGP 0.175").count(), 2);
    assert_eq!(gravel.matches("TreadWidth_NGP 0.164").count(), 2);
    assert_eq!(back[1..], files[1..]);

    // A right-only departure from the base cannot be expressed as an axle
    // override. Keep that value verbatim, including after a round trip.
    let mut asymmetric = files.clone();
    let text = String::from_utf8_lossy(&asymmetric[0].bytes);
    asymmetric[0].bytes = text.replacen("TreadWidth_NGP 0.164", "TreadWidth_NGP 0.2", 1).into_bytes();
    let spec = import("test", &asymmetric).unwrap().car;
    assert_eq!(spec.resolve(Some("gravel"), None).unwrap().tyres[0].tread_width, Some(0.2));
    assert_eq!(export(&spec).unwrap(), asymmetric);
}
