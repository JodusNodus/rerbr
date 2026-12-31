//! Published five-link suspensions against `Kinematics::multi_link`, the left wheel in mm from the design wheel centre.
//! The tolerances are engineering checks of a comparison read off graphs, not confidence intervals.
//!
//! - A front suspension on a bounce rig, measured: Knapczyk & Maniowski 2010, Table A1, Figs. 5 to 7
//!   (<https://journals.pan.pl/Content/104295/PDF/02_paper.pdf>). Fig. 5a is without spring and damper.
//! - Two rear designs, computed: Simionescu 2004, ch. 6, Tables 6.4 and 6.5, Fig. 6.8
//!   (<https://faculty.tamucc.edu/psimionescu/PDFs/Simionescu-Dissertation-2004.pdf>). Body points less (705, 0, 302) mm,
//!   upright points as they are, both turned to (-y, x, z).
//! - An Audi A4 front, measured parts on synthesised mounts: Knapczyk & Maniowski 2003, section 5
//!   (<https://journals.pan.pl/Content/125021/PDF/7_MECHANICAL_50_2003_1_Knapczyk_Dimensional.pdf>), the final values of
//!   p. 112: lower mounts 75 mm higher, rod 3 239 mm long, B3 at 291.3 mm. The five lengths are solved with the knuckle's
//!   origin 270 mm up, the wheel centre at (42.475, 747.806, 269.531) mm, B6 40 mm inboard of it along the axle. Rods 1, 2,
//!   4, 5, 3 put the spring on rod 1 (p. 94). The paper prescribes the knuckle's travel and the spring's length, the table
//!   the wheel's rise.

use crate::joints::{Frame, Hub, Joint, Part};
use crate::validation_support::roll_centre_at;
use glam::{DVec3, Vec3};
use rbr_car_spec::parts::{Bushings, SuspensionKind};
use rbr_car_spec::{car::Car as SpecCar, TrackRod};
use rerbr_car_physics::compliance::Load;
use rerbr_car_physics::kinematics::{Kinematics, MultiLinkPoints, Pose};

/// Rod ends in mm relative to the design wheel centre, ISO. Absolute position cancels from the linkage.
fn points(ends: [[[f64; 3]; 2]; 5]) -> MultiLinkPoints {
    MultiLinkPoints {
        links: ends.map(|link| link.map(|point| DVec3::from_array(point) / 1000.0)),
        centre: DVec3::ZERO,
        spin_axis: DVec3::Y,
        init_rise: 0.0,
    }
}

/// Knapczyk & Maniowski, Table A1, rods 1, 2, 4, 5, 3.
fn rig() -> MultiLinkPoints {
    points([
        [[-103.2, -490.6, -65.6], [-47.8, -50.1, -87.9]],
        [[309.3, -204.6, -49.6], [34.9, -77.3, -133.8]],
        [[205.8, -269.6, 95.4], [76.9, -59.7, 85.9]],
        [[-1.7, -349.6, 118.4], [6.3, -52.2, 119.9]],
        [[200.8, -283.6, -11.6], [139.1, -47.4, -42.1]],
    ])
}

/// Figure 5a plots inward travel positive by our reading. Take the midpoint of the two measurement
/// traces, including their spread in the tolerance.
#[test]
fn the_unloaded_wheel_follows_the_bounce_rig_through_droop_and_bump() {
    let p = rig();
    let k = Kinematics::multi_link(p, (-0.08, 0.12), 0.0, false).unwrap();
    assert_eq!(k.extrapolated, 0);
    let mut peak = 0.0f32;
    for (i, measured) in [13.0, 7.0, 3.0, 0.5, 0.0, 0.5, 1.5, 3.5, 6.0, 10.5, 15.5].into_iter().enumerate() {
        let q = (i as f32 - 4.0) * 0.02;
        let inward = -1000.0 * k.at(q, 0.0).centre.y;
        eprintln!("bounce {q:.3} m: inward {inward:.2} mm, rig approximately {measured} mm");
        peak = peak.max((inward - measured).abs());
    }
    assert!(peak < 2.0, "largest bounce-curve error {peak} mm");
}

/// At fixed travel the five rods and one vertical support must balance a braking wrench.
/// Fig. 5b measures hub x with the assembled rig loaded at the patch. Its travel constraint
/// is unspecified, so report the discrepancy separately from the equilibrium check.
/// <https://journals.pan.pl/Content/104295/PDF/02_paper.pdf#page=9>
#[test]
fn five_bushings_balance_the_braking_load_at_fixed_travel() {
    let p = rig();
    let mut spec = crate::common::synthetic();
    fit_links(&mut spec, 0, p);
    // Fig. 7 baseline C0, read from the bars in kN/mm and reordered as in rig(). Each rate
    // represents the whole rod in extension. Isotropic inner springs give that axial rate.
    let rates = [3.3e6, 1.0e6, 1.75e6, 1.75e6, 2.5e6];
    spec.axle_geometry[0].bushings = Some(Bushings::Links {
        time_constant: 0.02, // Guessed, unused for a static load.
        stiffness: rates.map(|k| [k; 3]),
    });
    let car = rerbr_car_physics::build(&spec).unwrap();
    // Table 1, M1. Use both signs at the patch to cancel the rig's unknown zero offset.
    let patch = -0.31 * Vec3::Z;
    let [back, forward] = [-1000.0, 1000.0].map(|fx| {
        let force = Vec3::X * fx;
        let load = Load { force, moment: patch.cross(force) };
        car.bushing_response(0, [load, Load::default()])[0]
    });
    let slope = (forward.translation.x - back.translation.x) * 1000.0 / 2.0;
    // The dotted measurement traces read roughly −5 and +2 mm at ±1 kN. The circles
    // show the paper's simulation. Only wheel-centre displacement is plotted.
    let patch_x = (back.translation + back.rotation.cross(patch)).x;
    // How much could allowing spring travel account for? Add the rigid travel direction
    // under the same wrench by virtual work. Estimate wheel rate from the paper's 1.3 Hz
    // ride mode and 450 kg sprung quarter mass (Fig. 6 and Table A2). The rig rate is unknown.
    let pose = Kinematics::multi_link(p, (-0.08, 0.12), 0.0, false).unwrap().at(0.0, 0.0);
    let wheel_rate = 450.0 * (1.3 * std::f32::consts::TAU).powi(2);
    let travel = (-1000.0 * pose.j.x + 310.0 * pose.spin_turn) / wheel_rate;
    let released = slope - 1000.0 * pose.j.x * travel;
    eprintln!(
        "Fig. 5b hub x secant over ±1 kN, measured roughly +3 to +4 mm/kN, fixed travel {slope:+.3} mm/kN, \
         estimated free travel {released:+.3} mm/kN. At −1 kN hub {:+.3} mm, patch {:+.3} mm.",
        back.translation.x * 1000.0,
        patch_x * 1000.0
    );
    assert!(patch_x < 0.0, "the loaded point must yield in the direction of the applied force");

    // Recover rod tensions from the displaced ends. Only a vertical reaction at the first lower
    // joint can remain, so the net moment about that joint must vanish.
    let seat = p.links[0][1];
    let brake = Load { force: -1000.0 * Vec3::X, moment: 310.0 * Vec3::Y };
    let combined = Load { force: Vec3::new(3200.0, -1350.0, 742.0), moment: Vec3::new(-300.0, 75.0, 52.3) };
    for load in [brake, combined] {
        let d = car.bushing_response(0, [load, Load::default()])[0];
        let moved = |end: DVec3| d.translation.as_dvec3() + d.rotation.as_dvec3().cross(end);
        assert!(moved(seat).z.abs() < 1e-8);
        let mut force = load.force.as_dvec3();
        let mut moment = load.moment.as_dvec3() - seat.cross(force);
        for ([inner, outer], k) in p.links.into_iter().zip(rates) {
            let n = (outer - inner).normalize();
            let pull = -n * (k * moved(outer).dot(n));
            force += pull;
            moment += (outer - seat).cross(pull);
        }
        assert!(force.truncate().length() < 0.01, "unbalanced force {force} N");
        assert!(moment.length() < 0.001, "unbalanced moment {moment} Nm");
    }
}

fn rear() -> MultiLinkPoints {
    points([
        [[-87.591, -514.564, -63.184], [-43.949, -33.737, -90.997]],
        [[317.292, -222.395, -65.964], [36.344, -63.0, -129.034]],
        [[198.545, -283.0, 108.077], [78.843, -46.577, 87.0]],
        [[3.447, -360.69, 128.258], [3.353, -67.136, 115.002]],
        [[210.635, -303.932, -12.702], [135.524, -31.195, -43.0]],
    ])
}

/// Simionescu, Tables 6.4 and 6.5, Fig. 6.8. Roll centre from the contact path, including
/// the camber rate. The reference wheel is 705 mm off centre and has a 314 mm rolling radius.
#[test]
fn both_rear_designs_recover_the_published_roll_centres() {
    let second = points([
        [[-111.186, -501.24, -58.441], [-37.798, -33.0, -100.101]],
        [[330.546, -211.962, -40.004], [34.0, -69.814, -148.828]],
        [[211.1, -282.934, 90.424], [82.386, -35.783, 87.057]],
        [[-20.0, -356.551, 124.3], [-15.0, -72.934, 115.226]],
        [[197.256, -314.403, 6.938], [133.477, -29.608, -30.041]],
    ]);
    for (p, target) in [(rear(), 73.2), (second, 150.4)] {
        let k = Kinematics::multi_link(p, (-0.15, 0.15), 0.0, false).unwrap();
        assert_eq!(k.extrapolated, 0);
        let height = 1000.0 * roll_centre_at(k.at(0.0, 0.0), 0.705, 0.314);
        eprintln!("rear roll centre {height:.2} mm, reference {target} mm");
        assert!((height - target).abs() < 0.6);
    }
}

/// Audi A4, Knapczyk & Maniowski section 5, final mount positions and rod lengths.
/// Design pose solved independently in the paper's knuckle frame, then translated to the wheel centre.
fn audi() -> MultiLinkPoints {
    let mut p = points([
        [[144.525063, -396.305735, -100.530546], [30.726120, -50.554926, -99.054557]],
        [[-228.974937, -377.805735, -118.530546], [-21.591046, -53.842214, -134.795818]],
        [[-79.474937, -349.805735, 359.469454], [-31.630286, -107.311434, 385.153166]],
        [[130.525063, -314.305735, 368.469454], [2.251863, -74.060192, 387.365612]],
        [[-96.474937, -362.305735, 257.469454], [-145.387776, -128.875128, 272.918900]],
    ]);
    p.spin_axis = DVec3::new(0.00369839, 0.99992429, 0.01173634).normalize();
    p
}

fn toe(p: Pose) -> f32 {
    p.spin_axis.x.atan2(p.spin_axis.y).to_degrees()
}

#[test]
fn audi_alignment_and_lock_against_the_study() {
    let k = Kinematics::multi_link(audi(), (-0.08, 0.08), 0.08, true).unwrap();
    assert_eq!(k.extrapolated, 0);
    // Fig. 8a. Negative camber for the top in, positive toe-in per wheel. The study's
    // synthesised linkage misses its toe target. Check its bump steer separately from that target.
    let mut camber_error = 0.0f32;
    let mut toe_error = 0.0f32;
    let mut bump_steer_error = 0.0f32;
    let static_toe = toe(k.at(0.0, 0.0));
    for (mm, camber, desired_toe, stage_two_toe) in [
        (-80, 0.0, 0.4, -0.25),
        (-40, -0.2, 0.3, 0.0),
        (-20, -0.4, 0.2, 0.03),
        (0, -0.6, 0.1, 0.06),
        (40, -1.3, -0.03, 0.06),
        (80, -2.3, -0.1, 0.01),
    ] {
        let p = k.at(mm as f32 / 1000.0, 0.0);
        let lean = -p.spin_axis.z.asin().to_degrees();
        camber_error = camber_error.max((lean - camber).abs());
        toe_error = toe_error.max((toe(p) - desired_toe).abs());
        bump_steer_error = bump_steer_error.max(((toe(p) - static_toe) - (stage_two_toe - 0.06)).abs());
    }
    eprintln!("Audi peak errors (degrees): target camber {camber_error:.3}, target toe {toe_error:.3}, stage II toe change {bump_steer_error:.3}");
    assert!(camber_error < 0.25 && bump_steer_error < 0.1);
    // Table 1 at curb weight, 20 mm below design. Compare to the assembled car's figures.
    let p = k.at(-0.02, 0.0);
    let track = 2.0 * (747.805735 + f64::from(p.centre.y) * 1000.0);
    let caster = (-p.steer_axis.x).atan2(p.steer_axis.z).to_degrees();
    let inclination = (-p.steer_axis.y).atan2(p.steer_axis.z).to_degrees();
    let total_toe = 2.0 * toe(p);
    let camber = -p.spin_axis.z.asin().to_degrees();
    eprintln!("Audi curb: track {track:.1} mm, total toe {total_toe:.3}, camber {camber:.3}, caster {caster:.3}, inclination {inclination:.3} deg");
    assert!((track - 1495.0).abs() < 1.0 && (total_toe - 0.3).abs() < 0.1 && (camber + 0.7).abs() < 0.3);
    assert!((caster - 3.1).abs() < 0.5 && (inclination - 3.6).abs() < 0.8);
    // Estimate from the hub path as on the rear designs. Table 1 also reports a design roll centre.
    let height = 1000.0 * roll_centre_at(k.at(0.0, 0.0), 0.747805735, 0.270);
    eprintln!("Audi design roll centre {height:.2} mm, study 43.0 mm, target 44.9 mm");
    // Fig. 10a and b. Opposite rack on this wheel gives the mirrored wheel's lock.
    let inner = k.steer_angle(-0.08).to_degrees();
    let outer = -k.steer_angle(0.08).to_degrees();
    let mut low = 0.0;
    let mut high = 0.08;
    for _ in 0..20 {
        let r = (low + high) * 0.5;
        let mean = (k.steer_angle(-r) - k.steer_angle(r)) * 0.5;
        if mean.to_degrees() < 20.0 {
            low = r;
        } else {
            high = r;
        }
    }
    let split = (k.steer_angle(-high) + k.steer_angle(high)).to_degrees();
    eprintln!("Audi lock {inner:.2}/{outer:.2} deg, split at 20 deg mean {split:.2} deg");
    assert!((inner - 38.0).abs() < 1.0 && (outer - 30.0).abs() < 1.0 && (split - 1.9).abs() < 0.5);
}

/// Compare the interpolated table between its nodes to a rigid body pulled directly by the rack.
/// The extreme inner wheel is where a difference in rack ratio most affects feedback.
#[test]
fn audi_steering_leverage_through_travel_and_lock() {
    let p = audi();
    let k = Kinematics::multi_link(p, (-0.08, 0.08), 0.08, true).unwrap();
    let body = Frame::design(DVec3::ZERO);
    let free = Part {
        hubs: vec![Hub { centre: p.centre, spin: p.spin_axis, mass: 1.0 }],
        joints: p.links.map(|[body, part]| Joint::Rod { body, part }).into(),
        tie_rod: Some((4, DVec3::Y)),
        gauges: vec![Joint::Height { part: p.centre }],
    };
    let seat = p.links[0][1];
    let held = Part { gauges: vec![Joint::Height { part: seat }], ..free.clone() };
    let (mut gain, mut angle, mut offset) = (0f64, 0f64, 0f64);
    let mut work = 0f64;
    for mm in [-80, -53, -22, 0, 23, 51, 80] {
        let q = mm as f64 / 1000.0;
        let level = free.place(&body, &[q], 0.0).at(seat).z;
        for i in -80..=80 {
            let r = i as f64 / 1000.0;
            let at = held.place(&body, &[level], r);
            let motion = held.steered(r).motion(&body, &at, &[0.0], 1.0);
            let pose = k.at(q as f32, r as f32);
            let rate = k.steer_gain_at_travel(q as f32, r as f32) as f64;
            let v = -rate
                * (pose.steer_axis.cross(pose.centre - pose.steer_point) + pose.steer_axis * pose.steer_pitch)
                    .as_dvec3();
            assert!(rate.is_finite() && v.is_finite() && pose.spin_axis.is_finite());
            work = work.max((v - motion.v).length());
            gain = gain.max((rate / motion.w.length() - 1.0).abs());
            offset = offset.max((at.x - pose.centre.as_dvec3()).length() * 1000.0);
            angle = angle.max((at.r * p.spin_axis).angle_between(pose.spin_axis.as_dvec3()).to_degrees());
        }
    }
    eprintln!(
        "Audi: max gain error {:.2}%, angle {angle:.3} deg, centre {offset:.3} mm, work {work:.5} m/m",
        100.0 * gain
    );
    assert!(gain < 0.0075 && angle < 0.01 && offset < 0.01 && work < 0.01);
}

/// Translate hub-relative measurements onto a synthetic axle.
fn fit_links(spec: &mut SpecCar, axle: usize, p: MultiLinkPoints) {
    let g = &mut spec.axle_geometry[axle];
    g.kind = Some(SuspensionKind::MultiLink);
    let half_track = spec.suspension[2 * axle].at_init.as_ref().unwrap().hub[1];
    g.track = Some(2.0 * half_track);
    g.hardpoints_origin = Some([0.0, 0.0, -0.12]);
    let x = if axle == 0 { spec.wheelbase.unwrap() } else { 0.0 };
    let centre = DVec3::new(x, half_track, spec.tyre_radius.unwrap());
    g.wheel_links =
        Some(p.links.map(|[a, b]| TrackRod { inner: (centre + a).to_array(), outer: (centre + b).to_array() }));
}

/// Exercise a rack behind the axle and the published joint offsets through the car builder and the
/// force calculation. Only the links are from the studies. Both sides use the test car's neutral alignment.
pub(crate) fn with_published_links() -> SpecCar {
    let mut spec = crate::common::synthetic();
    for (axle, p) in [audi(), rear()].into_iter().enumerate() {
        fit_links(&mut spec, axle, p);
    }
    spec
}
