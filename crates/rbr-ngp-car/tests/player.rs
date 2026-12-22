//! The player's setup on a spec, over a synthetic pack's import (no game files).

use rbr_car_spec::car::Car;
use rbr_ngp_car::player::{with_spec_setup, PLAYER};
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

fn driven(car: &Car, surface: &str, setup: &str) -> Car {
    let variant = car.variant_for(surface);
    car.resolve(variant, Some(setup)).unwrap()
}

/// A saved spec setup: the car's default setup for the surface with the given core paths on top.
fn spec_setup(car: &Car, surface: &str, edits: &[(&str, f64)]) -> rbr_car_spec::car::Setup {
    car.setup_over_default(surface, edits.iter().map(|(path, v)| ((*path).to_owned(), serde_json::json!(v))).collect())
}

#[test]
fn a_spec_setup_moves_its_paths_over_the_surface_s_default_and_nothing_else() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    for (surface, spring) in [("tarmac", 50000.0), ("gravel", 42000.0)] {
        let default = driven(&car, surface, &format!("default-{surface}"));
        assert_eq!(default.corners[0].spring_rate, Some(spring));
        let with = with_spec_setup(&car, surface, &spec_setup(&car, surface, &[])).unwrap();
        assert_eq!(driven(&with, surface, PLAYER), default);
        let edited = spec_setup(&car, surface, &[("corners.LF.spring_rate", 61000.0)]);
        let mut after = driven(&with_spec_setup(&car, surface, &edited).unwrap(), surface, PLAYER);
        assert_eq!(after.corners[0].spring_rate, Some(61000.0));
        after.corners[0].spring_rate = Some(spring);
        assert_eq!(after, default);
    }
}

#[test]
fn a_spec_setup_with_an_unknown_path_is_an_error_not_a_panic() {
    let car = import("t", &pack("1.0", "0.12")).unwrap().car;
    let setup = spec_setup(&car, "tarmac", &[("corners.LF.no_such_field", 1.0)]);
    let err = with_spec_setup(&car, "tarmac", &setup).unwrap_err();
    assert!(err.contains("no_such_field"), "{err}");
    let other = rbr_car_spec::car::Setup { variant: Some("elsewhere".into()), patch: Default::default() };
    assert!(with_spec_setup(&car, "tarmac", &other).is_err());
}

/// NGP's torque-biasing lock holds half its number, and the core states what a diff holds: a pack's 50 % is 25 %, its range
/// with it, in the import and back. Another kind of diff keeps its number.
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
}
