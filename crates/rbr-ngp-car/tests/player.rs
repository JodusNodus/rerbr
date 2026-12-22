//! The player's setup on a spec: each value of a setup file reaches the core field the import maps it to (synthetic pack
//! text, no game files).

use rbr_car_spec::car::Car;
use rbr_formats::lsp::{parse, Node};
use rbr_ngp_car::player::{with_player_setup, PLAYER};
use rbr_ngp_car::{import, PackFile};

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
         BrakeRadiusEff_LF_NGP 0.12 BrakePistonArea_LF_NGP 0.004 Unknown_NGP 5)\n\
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
    let setup = |spring: &str| {
        format!(
            "((\"CarSetup\"\n Car\n (\"Car\"\n  MaxSteeringLock\t0.6\n  FrontRollBarStiffness\t20000\n  )\n Drive\n (\":-D\"\n  MaxBrakePressureFront\t6000000 ; bar\n  GearId0\t1\n  GearId1\t2\n  GearId2\t3\n  GearId3\t4\n  FinalDriveId\t5\n  DropGearId\t6\n  )\n SpringDamperLF\n (\":-D\"\n  SpringStiffness\t{spring}\n  DampingBump\t6000\n  )\n ))"
        )
    };
    vec![
        file("common.lsp", &common),
        file("tarmac.lsp", &surface("0.12")),
        file("gravel.lsp", &surface(gravel_radius)),
        file("r_tarmac.lsp", options),
        file("setups/d_tarmac.lsp", &setup("50000")),
        file("setups/d_gravel.lsp", &setup("42000")),
        file("r_gravel.lsp", options),
        file("notes.txt", "free text"),
    ]
}

fn root(text: &str) -> Vec<Node> {
    rbr_gameplay_root(&parse(text).unwrap())
}

/// The items of the file's one top-level group, `(("Name" ...))`.
fn rbr_gameplay_root(file: &[Node]) -> Vec<Node> {
    match file {
        [Node::List(outer)] => match outer.as_slice() {
            [Node::List(items)] => items.clone(),
            _ => panic!("no root"),
        },
        _ => panic!("no root"),
    }
}

fn driven(car: &Car, surface: &str, setup: &str) -> Car {
    let variant = car.variant_for(surface);
    car.resolve(variant, Some(setup)).unwrap()
}

#[test]
fn a_changed_value_reaches_its_core_field_and_nothing_else() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    let setup = root(
        "((\"CarSetup\" Car (\":-D\" MaxSteeringLock 0.5) Drive (\":-D\" MaxBrakePressureFront 5000000 DropGearId 4) \
         SpringDamperLF (\":-D\" SpringStiffness 61000)))",
    );
    let with = with_player_setup(&car, "tarmac", &setup).unwrap();
    let (before, after) = (driven(&car, "tarmac", "default-tarmac"), driven(&with, "tarmac", PLAYER));
    assert_eq!(after.brakes.max_pressure, [Some(5.0e6), before.brakes.max_pressure[1]]);
    assert_eq!(after.corners[0].spring_rate, Some(61000.0));
    // The setup's steering lock (0.5 turns) reaches the core's, the rack's travel per turn stays.
    assert_eq!(after.steering.steering_wheel_lock_rad, Some(std::f64::consts::PI));
    assert_eq!(after.steering.rack_travel_per_turn, before.steering.rack_travel_per_turn);
    // The drop gear's row 4 (30 / 20) in place of row 6: the final drive is row 5's over the drop gear's ratio.
    assert!((after.driveline.final_drive.unwrap() - 25.0 / 24.0 / 1.5).abs() < 1e-12);
    // Nothing else moved: put the four values back and the cars are the same.
    let mut back = after.clone();
    back.brakes.max_pressure = before.brakes.max_pressure;
    back.corners[0].spring_rate = before.corners[0].spring_rate;
    back.driveline.final_drive = before.driveline.final_drive;
    back.steering = before.steering.clone();
    assert_eq!(back, before);
}

#[test]
fn the_defaults_as_a_setup_are_the_default_setup() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    let setup = root(
        "((\"CarSetup\" Car (\":-D\" MaxSteeringLock 0.6) Drive (\":-D\" MaxBrakePressureFront 6000000) \
         SpringDamperLF (\":-D\" SpringStiffness 50000)))",
    );
    let with = with_player_setup(&car, "tarmac", &setup).unwrap();
    assert_eq!(driven(&with, "tarmac", PLAYER), driven(&car, "tarmac", "default-tarmac"));
}

#[test]
fn a_surface_s_setup_is_read_over_its_own_default() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    assert_eq!(driven(&car, "gravel", "default-gravel").corners[0].spring_rate, Some(42000.0));
    let setup = root("((\"CarSetup\" Drive (\":-D\" MaxBrakePressureFront 5000000)))");
    let with = with_player_setup(&car, "gravel", &setup).unwrap();
    let after = driven(&with, "gravel", PLAYER);
    assert_eq!(after.brakes.max_pressure[0], Some(5.0e6));
    assert_eq!(after.corners[0].spring_rate, Some(42000.0), "the gravel default's spring stays");
    // The setup belongs to the surface's variant: another surface refuses it.
    assert!(with.resolve(with.variant_for("tarmac"), Some(PLAYER)).is_err());
}

#[test]
fn a_key_the_default_lacks_and_a_car_without_files_are_refused() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    let err = with_player_setup(&car, "tarmac", &root("((\"CarSetup\" Drive (\":-D\" NoSuchKey 1)))")).unwrap_err();
    assert!(err.contains("NoSuchKey"), "{err}");
    let plain = Car { namespaces: Default::default(), ..car };
    let err =
        with_player_setup(&plain, "tarmac", &root("((\"CarSetup\" Car (\":-D\" MaxSteeringLock 0.5)))")).unwrap_err();
    assert!(err.contains("no NGP files"), "{err}");
}

/// A car whose own value is not the import's (a filled spec: its core is its own, the pack an approximation of it) moves
/// by the change the key made in the import, not to the import's value; what it did not change stays its own.
#[test]
fn a_key_moves_the_cars_own_value_by_the_change() {
    let mut car = import("t", &pack("1.0", "0.12")).unwrap().car;
    // The namespace as plain text (`ngp-car fill --keep-core`): the core can then differ from it.
    car.namespaces.insert(rbr_ngp_car::NAMESPACE.to_owned(), rbr_ngp_car::frozen_namespace(&car).unwrap());
    car.setups.get_mut("default-gravel").unwrap().patch.insert("corners.LF.spring_rate".into(), 70000.0.into());
    let setup = root("((\"CarSetup\" SpringDamperLF (\":-D\" SpringStiffness 43000)))");
    let with = with_player_setup(&car, "gravel", &setup).unwrap();
    let (before, after) = (driven(&car, "gravel", "default-gravel"), driven(&with, "gravel", PLAYER));
    assert_eq!(before.corners[0].spring_rate, Some(70000.0));
    assert_eq!(after.corners[0].spring_rate, Some(71000.0));
    let mut back = after.clone();
    back.corners[0].spring_rate = before.corners[0].spring_rate;
    assert_eq!(back, before);
}

/// A saved spec setup: the car's default setup for the surface with the given core paths on top.
fn spec_setup(car: &Car, surface: &str, edits: &[(&str, f64)]) -> rbr_car_spec::car::Setup {
    car.setup_over_default(surface, edits.iter().map(|(path, v)| ((*path).to_owned(), serde_json::json!(v))).collect())
}

#[test]
fn a_spec_setup_is_the_same_car_as_the_lsp_setup_for_a_key_both_express() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    let lsp = root("((\"CarSetup\" SpringDamperLF (\":-D\" SpringStiffness 61000)))");
    let by_lsp = with_player_setup(&car, "tarmac", &lsp).unwrap();
    let by_spec = rbr_ngp_car::player::with_spec_setup(
        &car,
        "tarmac",
        &spec_setup(&car, "tarmac", &[("corners.LF.spring_rate", 61000.0)]),
    )
    .unwrap();
    assert_eq!(driven(&by_spec, "tarmac", PLAYER), driven(&by_lsp, "tarmac", PLAYER));
    assert_eq!(by_spec.setups[PLAYER].patch["corners.LF.spring_rate"], 61000.0);
}

#[test]
fn a_spec_setup_reaches_the_ngp_setup_text_and_the_rest_stays_the_default() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    let setup = spec_setup(&car, "tarmac", &[("corners.LF.spring_rate", 61000.0)]);
    let text = rbr_ngp_car::player::ngp_setup_text(&car, "tarmac", &setup).unwrap();
    let file = parse(&text).unwrap();
    let value = |text: &str, key: &str| {
        let lsp = rbr_ngp_car::lsp_patch::Lsp::new(text.to_owned());
        lsp.get(&["SpringDamperLF"], key).unwrap()
    };
    assert_eq!(value(&text, "SpringStiffness"), "61000");
    let default = rbr_ngp_car::player::ngp_setup_text(&car, "tarmac", &spec_setup(&car, "tarmac", &[])).unwrap();
    assert_eq!(value(&default, "SpringStiffness"), "50000");
    assert_eq!(value(&text, "DampingBump"), value(&default, "DampingBump"));
    assert!(!file.is_empty());
}

#[test]
fn a_spec_setup_with_an_unknown_path_is_an_error_not_a_panic() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    let setup = spec_setup(&car, "tarmac", &[("corners.LF.no_such_field", 1.0)]);
    let err = rbr_ngp_car::player::with_spec_setup(&car, "tarmac", &setup).unwrap_err();
    assert!(err.contains("no_such_field"), "{err}");
    assert!(rbr_ngp_car::player::ngp_setup_text(&car, "tarmac", &setup).is_err());
    let other = rbr_car_spec::car::Setup { variant: Some("elsewhere".into()), patch: Default::default() };
    assert!(rbr_ngp_car::player::with_spec_setup(&car, "tarmac", &other).is_err());
}

/// NGP's torque-biasing lock holds half its number, and the core states what a diff holds: a pack's 50 % is 25 %, its range
/// with it, in the import, a setup file and back. Another kind of diff keeps its number, and so does a car of its own core.
#[test]
fn a_torque_biasing_lock_is_half_its_ngp_number() {
    const REAR: &str = "driveline.diffs.rear.lock_power";
    let mut files = pack("1.0", "0.12");
    for f in &mut files {
        // The rear diff is torque-biasing (4), the front viscous (5).
        f.bytes = String::from_utf8(f.bytes.clone())
            .unwrap()
            .replace(
                "Features_NGP 5",
                "Features_NGP 17669 RearDiffMapLockPctMin_NGP 0 RearDiffMapLockPctMax_NGP 75 RearDiffMapLockPctStep_NGP 1",
            )
            .replace(
                " SpringDamperLF\n",
                " VehicleControlUnit\n (\":-D\"\n  FrontDiffThrottle_00\t0.4\n  RearDiffThrottle_00\t0.5\n  \
                 RearDiffBrake_00\t0.3\n  )\n SpringDamperLF\n",
            )
            .into_bytes();
    }
    let car = import("t", &files).unwrap().car;
    let locks = |c: &Car| [c.driveline.diffs.front.lock_power, c.driveline.diffs.rear.lock_power];
    assert_eq!(locks(&car), [Some(0.4), Some(0.25)]);
    assert_eq!(car.driveline.diffs.rear.lock_coast, Some(0.15));
    let range = &car.setup[REAR];
    assert_eq!((range.min, range.max, range.step), (Some(0.0), Some(0.375), Some(0.005)));
    let back = rbr_ngp_car::export(&car).unwrap();
    let text = |name: &str| String::from_utf8_lossy(&back.iter().find(|f| f.name == name).unwrap().bytes).into_owned();
    assert!(text("setups/d_gravel.lsp").contains("RearDiffThrottle_00\t0.5\n  RearDiffBrake_00\t0.3\n"));
    assert!(text("r_gravel.lsp").contains("Min_NGP 0 RearDiffMapLockPctMax_NGP 75 RearDiffMapLockPctStep_NGP 1"));

    let setup = root("((\"CarSetup\" VehicleControlUnit (\":-D\" RearDiffThrottle_00 0.6)))");
    let with = with_player_setup(&car, "gravel", &setup).unwrap();
    assert_eq!(locks(&driven(&with, "gravel", PLAYER)), [Some(0.4), Some(0.3)]);
    let edited = spec_setup(&car, "gravel", &[(REAR, 0.3)]);
    assert!(rbr_ngp_car::player::ngp_setup_text(&car, "gravel", &edited).unwrap().contains("RearDiffThrottle_00\t0.6"));

    // A core of its own beside the pack's plain text: the setup's number is the core's.
    let mut own = car.clone();
    own.namespaces.insert(rbr_ngp_car::NAMESPACE.to_owned(), rbr_ngp_car::frozen_namespace(&car).unwrap());
    own.driveline.diffs.rear.lock_power = Some(0.5);
    let with = with_player_setup(&own, "gravel", &setup).unwrap();
    assert_eq!(locks(&driven(&with, "gravel", PLAYER)), [Some(0.4), Some(0.6)]);
}
