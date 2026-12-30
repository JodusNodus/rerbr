//! Independent simulation references, not measured cars. RACE Software double wishbone demos,
//! §3 for hardpoints and stiffnesses, §4.2 for compliance slopes, §6 for signs.
//! https://race.software/wp-content/uploads/2023/08/RACE-Software-Demo-Simulation-Double-Wishbone-Suspension-STANDARD.pdf
//! https://race.software/wp-content/uploads/2023/08/RACE-Software-Demo-Simulation-Double-Wishbone-Suspension-ADVANCED.pdf

use crate::common;
use glam::Vec3;
use rbr_car_spec::parts::{AxleGeometry, Bushings, SuspensionKind};
use rbr_car_spec::{Hardpoints, TrackRod, UpperArm};
use rerbr_car_physics::compliance::{Deflection, Load};
use rerbr_car_physics::{build, Car};

/// Put the left wheel at the report's design height. The report's x and y point back and right.
/// The test holds travel fixed and uses the linear stiffnesses at the centre of each curve.
fn wishbone(arms: [[f64; 2]; 2]) -> Car {
    let mut spec = common::synthetic();
    let wheelbase = 2.2;
    spec.wheelbase = Some(wheelbase);
    spec.tyres[0].radius = Some(0.30);
    for (s, side) in spec.suspension[..2].iter_mut().zip([1.0, -1.0]) {
        s.kind = Some(SuspensionKind::DoubleWishbone);
        let init = s.at_init.as_mut().unwrap();
        init.hub = [wheelbase, side * 0.75, 0.30];
        init.contact = [wheelbase, side * 0.75, 0.0];
    }
    // p9 is the hub at (1350, −750, 1100) mm with a loaded radius of 300 mm.
    let point = |x: f64, y: f64, z: f64| [wheelbase + (1350.0 - x) / 1000.0, -y / 1000.0, (z - 800.0) / 1000.0];
    spec.axle_geometry[0] = AxleGeometry {
        kind: Some(SuspensionKind::DoubleWishbone),
        track: Some(1.5),
        hardpoints_origin: Some([0.0; 3]),
        hardpoints: Some(Hardpoints {
            lower_pivots: [point(1200.0, -400.0, 1000.0), point(1500.0, -400.0, 1000.0)],
            lower_ball_joint: point(1350.0, -700.0, 1000.0),
            upper: Some(UpperArm {
                pivots: [point(1200.0, -400.0, 1303.0), point(1500.0, -400.0, 1297.0)],
                ball_joint: point(1380.0, -650.0, 1330.0),
            }),
            strut: None,
            track_rod: TrackRod { inner: point(1200.0, -430.0, 1050.0), outer: point(1200.0, -720.0, 1053.0) },
        }),
        bushings: Some(Bushings::Wishbone {
            time_constant: 0.02, // Guessed, unused in a static check.
            arms,
            ball_stiffness: 50e6,
            bearing_compliance: 1.0_f64.to_radians() / 10000.0,
        }),
        ..Default::default()
    };
    build(&spec).unwrap()
}

/// Treating a wishbone's two legs as independent compliant rods gives plausible braking recession
/// but several times too much lateral steer. Check both stiffness sets through the same load cases.
#[test]
fn rigid_wishbones_reproduce_brake_and_lateral_steer_on_compliant_mounts() {
    let standard = wishbone([[0.5e6, 10e6], [0.5e6, 8e6]]);
    let advanced = wishbone([[0.75e6, 16e6], [0.75e6, 10e6]]);
    let patch = -0.30 * Vec3::Z;
    for (index, car) in [&standard, &advanced].into_iter().enumerate() {
        let case = ["Standard", "Advanced"][index];
        let apply = |force: Vec3, moment: Vec3| car.bushing_response(0, [Load { force, moment }; 2])[0];
        let at_patch = |d: Deflection| (d.translation + d.rotation.cross(patch)) * 1000.0;
        // The reports give rounded slopes with spring preload and a compliant damper assembly.
        // Allow small differences from holding the lower joint at its design height.
        let compare = |quantity: &str, value: f32, targets: [f32; 2], tolerance: f32| {
            let target = targets[index];
            eprintln!("{case} {quantity} {value:.5}, reference {target}");
            assert!((value - target).abs() < tolerance, "{case} {quantity} {value} vs {target}");
        };
        // Both wheels loaded in phase, reading the left. Positive toe-in is negative yaw.
        let rearward = -1000.0 * Vec3::X;
        let brake = apply(rearward, patch.cross(rearward));
        compare("brake steer deg/kN", -brake.rotation.z.to_degrees(), [-0.010, -0.007], 0.002);
        compare("brake caster deg/kN", -brake.rotation.y.to_degrees(), [-0.464, -0.312], 0.01);
        compare("brake patch recession mm/kN", -at_patch(brake).x, [3.60, 2.41], 0.05);

        let drive = apply(-rearward, Vec3::ZERO);
        compare("traction steer deg/kN", -drive.rotation.z.to_degrees(), [0.016, 0.013], 0.002);
        compare("hub travel mm/kN", drive.translation.x * 1000.0, [0.74, 0.50], 0.03);

        let inward = -1000.0 * Vec3::Y;
        let lateral = apply(inward, patch.cross(inward));
        compare("lateral patch travel mm/kN", -at_patch(lateral).y, [0.393, 0.336], 0.02);
        compare("lateral camber deg/kN", -lateral.rotation.x.to_degrees(), [0.061, 0.054], 0.003);
        compare("lateral steer deg/kN", -lateral.rotation.z.to_degrees(), [-0.036, -0.026], 0.002);
        let trailed = apply(inward, (patch - 0.03 * Vec3::X).cross(inward));
        compare("steer at 30 mm trail deg/kN", -trailed.rotation.z.to_degrees(), [-0.045, -0.035], 0.002);
        let align = apply(Vec3::ZERO, 100.0 * Vec3::Z);
        compare("aligning steer deg/kNm", 10.0 * align.rotation.z.to_degrees(), [0.320, 0.288], 0.005);
    }
}
