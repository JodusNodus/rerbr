use std::path::Path;

use super::*;

fn record(x: f32, value: f32) -> DriveLineRecord {
    DriveLineRecord {
        vectors: [Vec3 { x, y: 0.0, z: 0.0 }, Vec3 { x: 10.0, y: 0.0, z: 0.0 }],
        value,
        unknown_u16: [0; 2],
    }
}

/// The controller on `track`, with its values as a stage gives them.
fn driver(track: &[DriveLineRecord], top: f32) -> Driver<'_> {
    Driver::new(track, track.iter().map(|r| r.value).collect(), top, None)
}

#[test]
fn the_spline_passes_its_records_and_the_parameter_inverts_the_distance() {
    let track = [record(0.0, 0.0), record(10.0, 10.0), record(20.0, 20.0)];
    let values = [0.0, 10.0, 20.0];
    assert_eq!(point(&track, 1.0), [10.0, 0.0, 0.0]);
    assert_eq!(point(&track, 1.5), [15.0, 0.0, 0.0]);
    assert_eq!(parameter(&values, 15.0), 1.5);
    assert_eq!(distance(&values, parameter(&values, 4.0)), 4.0);
    assert_eq!(parameter(&values, 25.0), 2.0);
}

#[test]
fn aim_takes_a_point_and_an_optional_coast() {
    assert_eq!("1.5,-2,30".parse(), Ok(Aim { at: [1.5, -2.0], coast: 30 }));
    assert_eq!("1.5,-2".parse(), Ok(Aim { at: [1.5, -2.0], coast: 0 }));
    assert!("1.5".parse::<Aim>().is_err());
}

#[test]
fn a_straight_plans_the_top_speed_and_steers_ahead() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let mut driver = driver(&track, TOP_SPEED);
    assert_eq!(driver.target_speed(0.0), TOP_SPEED);
    // Facing +x (body -Y is forward: the identity quaternion faces -y, so turn 90 degrees about z).
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [10.0, 0.0, 0.0] },
        parameter: 0.5,
        gear: FIRST,
        engine: 500.0,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let q = driver.control(1000, &sense, false);
    assert_eq!(q.steering, 0);
    assert_eq!((q.throttle, q.brake, q.flags), (255, 0, 0));
}

#[test]
fn a_chicane_is_passed_prop_by_prop_and_slowly() {
    // Along +x (left is +y): a box right of the line at 50 m, one left of it at 61 m (RSF 468's at 722 and 733 m).
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let square = |x: f32, y: f32| Obstacle { footprint: vec![[x, y], [x + 1.0, y], [x + 1.0, y + 1.0], [x, y + 1.0]] };
    let driver = driver(&track, TOP_SPEED).with_obstacles(&[square(50.0, -1.0), square(61.0, 0.3)]);
    assert_eq!(driver.props.len(), 2);
    assert_eq!(driver.dodge(30.0, 45.0), 0.0);
    // Both boxes fit around at once, so the target swings past both (not between them).
    assert!((driver.dodge(40.0, 65.0) - (-1.0 - CLEAR)).abs() < 1e-4);
    assert!((driver.dodge(54.0, 70.0) - (0.3 - CLEAR)).abs() < 1e-4);
    assert_eq!(driver.target_speed(45.0), DODGE_TOP);
    assert_eq!(driver.target_speed(70.0), TOP_SPEED);
}

#[test]
fn a_slow_car_leaning_to_its_right_steers_right_but_a_fast_one_tracks_the_line() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let mut driver = driver(&track, TOP_SPEED);
    // Facing +x and rolled 0.4 rad about it: the up axis leans towards -y, the car's right.
    let (half, (s, c)) = (std::f32::consts::FRAC_1_SQRT_2, 0.2f32.sin_cos());
    let pose = CarPose {
        position: [5.0, 0.0, 0.0],
        orientation: [half * s, -half * s, half * c, half * c],
        velocity: [10.0, 0.0, 0.0],
    };
    assert!((lean(&pose) - 0.4f32.sin()).abs() < 1e-5, "{}", lean(&pose));
    let sense = Sense { pose, parameter: 0.5, gear: FIRST, engine: 500.0, held: false, wheels: [0.0; 4], geared: 0.0 };
    assert_eq!(driver.control(1000, &sense, false).steering, 127);

    // Same bank at speed, facing straight down the driveline. The old recovery
    // overrode a straight steering command with full lock on either bank.
    for sign in [-1.0, 1.0] {
        let mut fast = sense.clone();
        fast.pose.velocity = [20.0, 0.0, 0.0];
        fast.pose.orientation = [sign * half * s, -sign * half * s, half * c, half * c];
        let q = driver.control(1001, &fast, false);
        assert_eq!(q.steering, 0);
        // Below the straight's 30 m/s target, ease off without braking.
        assert_eq!((q.throttle, q.brake), (38, 0));
    }
}

#[test]
fn under_ngp_a_standing_start_revs_in_neutral_and_a_bogged_car_starts_again() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let mut driver = driver(&track, TOP_SPEED).with_step(1.0 / 720.0).with_limit(8500.0);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = |speed: f32, gear: u32, engine: f32| Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [speed, 0.0, 0.0] },
        parameter: 0.5,
        gear,
        engine,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let gap = driver.steps(SHIFT_GAP);
    let q = driver.control(gap, &sense(0.0, FIRST - 1, 105.0), false);
    assert_eq!((q.flags, q.throttle), (0, 255));
    assert_eq!(driver.control(gap + 1, &sense(0.0, FIRST - 1, 600.0), false).flags, 0x01);
    let mut step = gap + 2;
    let pulse = (0..2 * gap).find_map(|_| {
        step += 1;
        let flags = driver.control(step, &sense(1.5, FIRST, 89.0), false).flags;
        (flags != 0).then_some(flags)
    });
    assert_eq!(pulse, Some(0x02));
}

#[test]
fn a_stuck_car_backs_up_shifts_back_to_first_and_gives_up_after_the_attempts() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let mut driver = driver(&track, TOP_SPEED);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = |speed: f32, gear: u32| Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [speed, 0.0, 0.0] },
        parameter: 0.5,
        gear,
        engine: 800.0,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    driver.control(1, &sense(10.0, 4), false);
    let mut step = 2;
    let mut drive = |driver: &mut Driver, steps: u32, speed: f32, gear: u32| {
        let mut last = QuantizedControl::default();
        for _ in 0..steps {
            last = driver.control(step, &sense(speed, gear), false);
            step += 1;
        }
        last
    };
    for attempt in 0..ATTEMPTS {
        drive(&mut driver, RECOVER_AFTER - 1, 0.0, 4);
        assert_eq!(driver.mode, Mode::Drive, "attempt {attempt}");
        // Braking and shifting down to reverse.
        let q = drive(&mut driver, 1, 0.0, 4);
        assert!(matches!(driver.mode, Mode::Reverse(_)));
        assert_eq!((q.throttle, q.brake), (0, 255));
        assert_eq!(drive(&mut driver, RECOVER_GAP, 0.0, 4).flags, 0x02);
        let q = drive(&mut driver, 1, 0.5, REVERSE);
        assert!(q.throttle > 0 && q.brake == 0);
        drive(&mut driver, REVERSE_MAX, 0.5, REVERSE);
        assert_eq!(driver.mode, Mode::Forward);
        assert_eq!(drive(&mut driver, RECOVER_GAP, 0.0, REVERSE).flags, 0x01);
        drive(&mut driver, 1, 0.0, FIRST);
        assert_eq!(driver.mode, Mode::Drive);
    }
    assert_eq!(driver.gave_up, None);
    drive(&mut driver, RECOVER_AFTER, 0.0, 4);
    assert!(driver.gave_up.as_deref().is_some_and(|w| w.starts_with("stuck at step")));
}

#[test]
fn flat_out_holds_the_top_speed_and_never_brakes() {
    // A hairpin 30 m ahead: the plain driver brakes for it, the flat-out one drives through at the top speed.
    let hairpin = |x: f32| DriveLineRecord {
        vectors: [Vec3 { x, y: 0.0, z: 0.0 }, Vec3 { x: 10.0, y: 0.0, z: 0.0 }],
        value: x,
        unknown_u16: [0; 2],
    };
    let mut track: Vec<_> = (0..10).map(|i| hairpin(10.0 * i as f32)).collect();
    track[4].vectors[0].y = 30.0;
    track[5].vectors[0].y = 60.0;
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [20.0, 0.0, 0.0] },
        parameter: 0.5,
        gear: FIRST,
        engine: 500.0,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let mut plain = driver(&track, TOP_SPEED);
    assert!(plain.target_speed(0.0) < TOP_SPEED);
    assert!(plain.control(1000, &sense, false).brake > 0);
    let mut flat = driver(&track, TOP_SPEED).with_flat_out(true);
    assert_eq!(flat.target_speed(0.0), TOP_SPEED);
    let q = flat.control(1000, &sense, false);
    assert_eq!((q.throttle, q.brake), (255, 0));
}

#[test]
fn plan_takes_two_positive_rates() {
    assert_eq!("8.5,6".parse(), Ok(Plan { lateral: 8.5, braking: 6.0 }));
    assert!("8.5".parse::<Plan>().is_err());
    assert!("8.5,-1".parse::<Plan>().is_err());
    assert_eq!(Plan::DEFAULT, Plan { lateral: LATERAL, braking: BRAKING });
}

#[test]
fn the_plan_scales_the_curve_limit_and_the_braking_and_the_grip_still_scales_it() {
    // A hairpin at 40-50 m on a straight: its limit and the braking ramp before it set the target ahead of it.
    let mut track: Vec<_> = (0..20).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    track[5].vectors[0].y = 30.0;
    let base = driver(&track, 60.0);
    let doubled = driver(&track, 60.0).with_plan(Plan { lateral: 2.0 * LATERAL, braking: 2.0 * BRAKING });
    // Doubling both rates doubles v² everywhere on the plan (the cap at the top aside).
    let (v0, v1) = (base.target_speed(0.0), doubled.target_speed(0.0));
    assert!(v0 < 30.0, "{v0}");
    assert!((v1 * v1 / (v0 * v0) - 2.0).abs() < 1e-3, "{v0} {v1}");
    // Half the grip on the doubled plan is the default plan.
    assert_eq!(doubled.with_grip(0.5).target_speed(0.0), v0);
    // The default plan is the constants'.
    assert_eq!(driver(&track, 60.0).with_plan(Plan::DEFAULT).target_speed(0.0), v0);
}

#[test]
fn a_speed_zone_holds_its_speed_over_its_curves_and_is_braked_for() {
    assert_eq!("100,180.5,25".parse(), Ok(SpeedZone { from: 100.0, to: 180.5, speed: 25.0 }));
    assert!("180,100,25".parse::<SpeedZone>().is_err());
    assert!("100,180,0".parse::<SpeedZone>().is_err());
    // The hairpin at 40-50 m again, inside a zone of 20 m/s from 20 to 80 m.
    let mut track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    track[5].vectors[0].y = 30.0;
    let zone = SpeedZone { from: 20.0, to: 80.0, speed: 20.0 };
    let driver = driver(&track, 60.0).with_zones(vec![zone]);
    assert_eq!(driver.target_speed(30.0), 20.0);
    assert_eq!(driver.target_speed(60.0), 20.0);
    // Before it the plan brakes for the zone's speed; past it the straight plans the top.
    let before = driver.target_speed(0.0);
    assert!(((before * before - 400.0) / (2.0 * BRAKING) - 20.0).abs() < 1.0, "{before}");
    assert_eq!(driver.target_speed(200.0), 60.0);
}

#[test]
fn circle_takes_a_centre_and_a_positive_radius() {
    assert_eq!("-260,120,40".parse(), Ok(Circle { center: [-260.0, 120.0], radius: 40.0 }));
    assert!("1,2".parse::<Circle>().is_err());
    assert!("1,2,-3".parse::<Circle>().is_err());
}

#[test]
fn the_circle_ramps_the_target_speed_and_steers_its_pursuit() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    // On a 40 m circle about the origin at (40, 0), heading along the counter-clockwise tangent (+y).
    let sense = Sense {
        pose: CarPose { position: [40.0, 0.0, 0.0], orientation: [0.0, 0.0, 1.0, 0.0], velocity: [0.0, 8.0, 0.0] },
        parameter: 0.5,
        gear: FIRST,
        engine: 500.0,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let mut driver = driver(&track, 60.0).with_circle(Circle { center: [0.0, 0.0], radius: 40.0 });
    assert_eq!(driver.target_speed(0.0), 8.0);
    let q = driver.control(1000, &sense, false);
    assert_eq!(q.brake, 0);
    assert!(q.steering.abs() < 40, "steering {}", q.steering);
    assert!(driver.circle_t > 0.0);
    assert!(driver.target_speed(0.0) > 8.0);
}

#[test]
fn circle_ramp_overrides_the_targets_rise() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let mut driver =
        driver(&track, 60.0).with_circle(Circle { center: [0.0, 0.0], radius: 40.0 }).with_circle_ramp(0.4);
    driver.circle_t = 10.0;
    assert_eq!(driver.target_speed(0.0), 8.0 + 0.4 * 10.0);
}

#[test]
fn lugging_downshifts_in_the_measurement_modes_only() {
    // Loose ground lugs the engine down in too tall a gear (a gravel circle stalls in second at 500
    // rad/s): with full throttle on, below torque and barely moving, the measurement driver (`free`)
    // takes a gear down to keep pulling, while the plain driver keeps the cruising floor.
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let lug = |gear: u32, speed: f32, engine: f32| Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, 1.0, 0.0], velocity: [speed, 0.0, 0.0] },
        parameter: 0.5,
        gear,
        engine,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let mut flat = driver(&track, TOP_SPEED).with_flat_out(true);
    flat.control(1000, &lug(FIRST, 20.0, 700.0), false);
    assert!(flat.pulling);
    let q = flat.control(1200, &lug(FIRST + 2, 10.0, 500.0), false);
    assert_eq!(q.flags, 0x02);
    // At circle speed the same engine lug is fine: no pulse.
    let q = flat.control(1400, &lug(FIRST + 1, 19.0, 500.0), false);
    assert_eq!(q.flags, 0x00);
    let mut plain = driver(&track, TOP_SPEED);
    plain.control(1000, &lug(FIRST, 20.0, 700.0), false);
    let q = plain.control(1200, &lug(FIRST + 2, 10.0, 500.0), false);
    assert_eq!(q.flags, 0x00);
}

#[test]
fn the_brake_test_brakes_fully_from_its_speed_to_a_standstill() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = |speed: f32| Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [speed, 0.0, 0.0] },
        parameter: 0.5,
        gear: FIRST,
        engine: 500.0,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let mut driver = driver(&track, 80.0).with_flat_out(true).with_brake_from(20.0);
    let q = driver.control(1000, &sense(10.0), false);
    assert!(!driver.braking);
    assert_eq!((q.throttle, q.brake), (255, 0));
    let q = driver.control(1001, &sense(25.0), false);
    assert!(driver.braking);
    assert_eq!((q.throttle, q.brake), (0, 255));
}

#[test]
fn the_brake_test_holds_its_partial_pedal() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [25.0, 0.0, 0.0] },
        parameter: 0.5,
        gear: FIRST,
        engine: 500.0,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let mut driver = driver(&track, 80.0).with_brake_from(20.0).with_brake(Brake::Pedal(0.5));
    let q = driver.control(1000, &sense, false);
    assert_eq!((q.throttle, q.brake), (0, 128));
}

/// `--brake-declutch`: braking in third with the engine near idle, the plain brake test downshifts with the clutch
/// out; declutched it holds the clutch in and shifts nothing, before and while braking only the latter.
#[test]
fn the_declutched_brake_test_holds_the_clutch_in_and_shifts_no_gear() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = |speed: f32| Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [speed, 0.0, 0.0] },
        parameter: 0.5,
        gear: FIRST + 2,
        engine: 100.0,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let mut plain = driver(&track, 80.0).with_flat_out(true).with_brake_from(20.0);
    let q = plain.control(1000, &sense(25.0), false);
    assert_eq!((q.brake, q.clutch, q.flags), (255, 0, 0x02));
    let mut declutched = driver(&track, 80.0).with_flat_out(true).with_brake_from(20.0).with_declutch(true);
    let q = declutched.control(1000, &sense(10.0), false);
    assert_eq!((q.brake, q.clutch), (0, 0));
    let q = declutched.control(1001, &sense(25.0), false);
    assert_eq!((q.brake, q.clutch, q.flags), (255, 255, 0));
    let q = declutched.control(3000, &sense(5.0), false);
    assert_eq!((q.brake, q.clutch, q.flags), (255, 255, 0));
    // `--brake-throttle`: the throttle held under the brake test's pedal, and none before it.
    let mut overlapped = driver(&track, 80.0).with_brake_from(20.0).with_brake_throttle(0.4);
    assert_eq!(overlapped.control(1000, &sense(10.0), false).brake, 0);
    let q = overlapped.control(1001, &sense(25.0), false);
    assert_eq!((q.brake, q.throttle), (255, 102));
    assert_eq!(plain.control(1001, &sense(25.0), false).throttle, 0);
}

/// Threshold braking on a toy wheel at 720 Hz: a 1 kg·m² wheel of 0.3 m on 3000 N, a friction curve peaking at 1.0
/// at a slip of 0.15 and falling to 0.8 locked, brakes of 3000 N·m at full pedal (four times what locks it), the car
/// at 20 m/s. From a released pedal the slip settles within 0.01 of the target in 0.3 s, at the curve's peak and on
/// its falling side, with the pedal off its stops; past the peak the full pedal would lock the wheel.
#[test]
fn threshold_braking_holds_the_slip_target() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let (v, radius, inertia, load, torque, dt) = (20.0f32, 0.3f32, 1.0f32, 3000.0f32, 3000.0f32, 1.0f32 / 720.0);
    let mu = |s: f32| if s < 0.15 { s / 0.15 * (2.0 - s / 0.15) } else { 1.0 - 0.2 * (s - 0.15) / 0.85 };
    for target in [0.1, 0.15, 0.3] {
        let mut driver = driver(&track, 80.0).with_step(dt).with_brake_from(10.0).with_brake(Brake::slip(target));
        let mut omega = v / radius;
        let mut worst: f32 = 0.0;
        for k in 0..720 {
            let sense = Sense {
                pose: CarPose {
                    position: [5.0, 0.0, 0.0],
                    orientation: [0.0, 0.0, half, half],
                    velocity: [v, 0.0, 0.0],
                },
                parameter: 0.5,
                gear: FIRST,
                engine: 500.0,
                held: false,
                wheels: [omega * radius; 4],
                geared: 0.0,
            };
            let q = driver.control(1000 + k, &sense, false);
            let slip = 1.0 - omega * radius / v;
            if k >= 216 {
                worst = worst.max((slip - target).abs());
                assert!((1..255).contains(&q.brake), "K {target}: the pedal {} at step {k}", q.brake);
            }
            let fx = mu(slip.clamp(0.0, 1.0)) * load;
            omega = (omega + (fx * radius - torque * f32::from(q.brake) / 255.0) / inertia * dt).max(0.0);
        }
        assert!(worst < 0.01, "K {target}: off by {worst}");
    }
}

/// A wheel standing still through the ABS's lift (rim speed 0) keeps the raw reference: its slip stays finite.
#[test]
fn the_abs_takes_the_raw_reference_for_a_wheel_still_in_the_lift() {
    let slips = abs_slips([9.5, 9.5, 5.0, 0.0], 10.0, [9.5, 9.5, 0.0, 0.0], 10.0);
    assert_eq!(slips, [0.0, 0.0, 0.5, 1.0]);
}

/// The per-wheel ABS on threshold braking's toy wheel, its rim speed read 6 % low (as NGP's free wheels read on gravel,
/// `ABS_LIFT`): the lift releases the brake and learns the reading; then the pedal is full and the wheel's pressure
/// scale holds its true slip within the band of the target, on the curve's rising side and at its peak (past it, the
/// wheel cycles about the target as a real ABS does).
#[test]
fn the_abs_holds_each_wheels_slip_from_free_rolling() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let (v, radius, inertia, load, torque, dt) = (20.0f32, 0.3f32, 1.0f32, 3000.0f32, 3000.0f32, 1.0f32 / 720.0);
    let mu = |s: f32| if s < 0.15 { s / 0.15 * (2.0 - s / 0.15) } else { 1.0 - 0.2 * (s - 0.15) / 0.85 };
    for target in [0.1, 0.15] {
        let mut driver = driver(&track, 80.0).with_step(dt).with_brake_from(10.0).with_brake(Brake::abs(target));
        // The lift's steps on the controller's clock (1.02's step over the physics steps per one).
        let lift = (ABS_LIFT / (rbr_recording::STEP_SECONDS / driver.per as f32)).round() as u32;
        let mut omega = v / radius;
        let mut worst: f32 = 0.0;
        for k in 0..lift + 720 {
            let sense = Sense {
                pose: CarPose {
                    position: [5.0, 0.0, 0.0],
                    orientation: [0.0, 0.0, half, half],
                    velocity: [v, 0.0, 0.0],
                },
                parameter: 0.5,
                gear: FIRST,
                engine: 500.0,
                held: false,
                wheels: [0.94 * omega * radius; 4],
                geared: 0.0,
            };
            let q = driver.control(1000 + k, &sense, false);
            let scale = driver.brake_scale().expect("braking with the ABS")[0];
            assert_eq!(q.brake, if k < lift { 0 } else { 255 }, "K {target}: the pedal at step {k}");
            let slip = 1.0 - omega * radius / v;
            if k >= lift + 216 {
                worst = worst.max((slip - target).abs());
                assert!(scale > 0.0 && scale < 1.0, "K {target}: the scale {scale} at step {k}");
            }
            let fx = mu(slip.clamp(0.0, 1.0)) * load;
            let brake = torque * f32::from(q.brake) / 255.0 * scale;
            omega = (omega + (fx * radius - brake) / inertia * dt).max(0.0);
        }
        assert!(worst < ABS_BAND + 0.01, "K {target}: off by {worst}");
    }
}

#[test]
fn a_tangent_far_longer_than_its_chord_does_not_loop() {
    // RSF 302's start: a 10 m segment ending on a 160 m tangent (the next segment's chord).
    let mut track = vec![record(0.0, 0.0), record(10.0, 10.0), record(170.0, 170.0)];
    track[1].vectors[1].x = 160.0;
    track[2].vectors[1].x = 160.0;
    let xs: Vec<f32> = (0..=10).map(|k| point(&track, k as f32 / 10.0)[0]).collect();
    assert!(xs.windows(2).all(|w| w[0] <= w[1] && w[1] <= 10.0), "{xs:?}");
    assert_eq!(point(&track, 1.5)[0], 90.0);
}

#[test]
fn a_segment_that_runs_back_along_its_chord_does_not_bulge() {
    // RSF 370 at 454 m: a 13 m segment ending on a tangent 6.9 times as long, at an angle to it (unfitted, it
    // bulges 4.4 m to the side and runs back 3.2 m).
    let mut track = vec![record(0.0, 0.0), record(13.0, 13.0), record(90.0, 90.0)];
    track[0].vectors[1].x = 13.0;
    track[1].vectors[1] = Vec3 { x: 84.0, y: 30.0, z: 0.0 };
    let p = |u: f32| point(&track, u);
    assert!((0..=10).all(|k| p(k as f32 / 10.0)[1].abs() < 1.5), "{:?}", p(0.5));
    assert!((0..10).all(|k| p(k as f32 / 10.0)[0] <= p((k + 1) as f32 / 10.0)[0]));
}

/// The retail drivelines (`RBR_DATA`) keep every tangent: their autopilot drives are unchanged by the fit.
#[test]
fn no_retail_segment_is_fitted() {
    let Some(data) = std::env::var_os("RBR_DATA") else {
        eprintln!("skipping: RBR_DATA not set");
        return;
    };
    let maps = Path::new(&data).join("Maps");
    let mut checked = 0;
    for entry in std::fs::read_dir(&maps).expect("Maps") {
        let path = entry.expect("entry").path();
        if path.extension().is_none_or(|e| e != "trk") {
            continue;
        }
        let trk = rbr_formats::trk::parse(&std::fs::read(&path).expect("read")).expect("parse");
        let Some(track) = trk.chunks.iter().find_map(|c| match &c.payload {
            rbr_formats::trk::ChunkPayload::DriveLine(d) => Some(&d.records),
            _ => None,
        }) else {
            continue;
        };
        let v = |v: Vec3| [v.x, v.y, v.z];
        for (i, w) in track.windows(2).enumerate() {
            let (p0, m0, p1, m1) = (v(w[0].vectors[0]), v(w[0].vectors[1]), v(w[1].vectors[0]), v(w[1].vectors[1]));
            let chord = dot(sub(p1, p0), sub(p1, p0)).sqrt();
            let long = |m: [f32; 3]| dot(m, m).sqrt() > LOOP * chord;
            assert!(!(runs_back(p0, m0, p1, m1) > BACK || long(m0) || long(m1)), "{} segment {i}", path.display());
        }
        checked += 1;
    }
    assert!(checked >= 80, "{checked} drivelines");
}

#[test]
fn an_outside_assistance_hold_brakes_and_ends_the_recovery() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let mut driver = driver(&track, TOP_SPEED);
    driver.mode = Mode::Reverse(0);
    driver.slow = 100;
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [0.0; 3] },
        parameter: 0.5,
        gear: FIRST - 1,
        engine: 100.0,
        held: true,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let q = driver.control(1000, &sense, false);
    assert_eq!((q.flags, q.throttle, q.brake), (0, 0, 255));
    assert_eq!((driver.mode, driver.slow), (Mode::Drive, 0));
    assert_eq!(driver.control(1001, &Sense { held: false, ..sense }, false).flags, 0x01);
}

/// Under NGP, braking from 12 m/s in third on a locked wheel: an engine the wheels drag under `DECLUTCH` for
/// `DRAG_STEPS` takes neutral,
/// held with no other shift while the brake stays on, then the learnt gear for the speed once it comes off. An engine
/// already off the wheels (the gear's speed far from it), the plain 1.02 step and the brake test take none.
#[test]
fn under_ngp_braking_on_a_dragged_engine_holds_neutral_until_the_brake_comes_off() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = |speed: f32, gear: u32, engine: f32, geared: f32| Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [speed, 0.0, 0.0] },
        parameter: 0.5,
        gear,
        engine,
        held: false,
        wheels: [1.0, 1.0, speed, speed],
        geared,
    };
    let ngp = |top: f32| driver(&track, top).with_step(1.0 / 720.0).with_limit(7000.0);
    let mut d = ngp(5.0);
    d.ratio[FIRST as usize + 1] = 40.0;
    let drag = d.steps(DRAG_STEPS);
    for k in 1..drag {
        assert_eq!(d.control(10_000 - drag + k, &sense(12.0, FIRST + 2, 80.0, 79.0), false).flags & SELECT, 0);
    }
    let q = d.control(10_000, &sense(12.0, FIRST + 2, 80.0, 79.0), false);
    assert!(q.brake > 0);
    assert_eq!((q.flags, q.gear, q.aux), (SELECT, NEUTRAL as u8, 0));
    // Held while braking: no pulse while the gear reads neutral, the select again if it has not taken.
    assert_eq!(d.control(10_001, &sense(11.0, NEUTRAL, 85.0, 0.0), false).flags, 0);
    let q = d.control(10_001 + d.steps(RECOVER_GAP), &sense(10.0, FIRST + 2, 85.0, 120.0), false);
    assert_eq!((q.flags, q.gear), (SELECT, NEUTRAL as u8));
    // The brake off at 10 m/s: second keeps the engine over `SHIFT_DOWN` (40 rad/s per m/s).
    d.top = 30.0;
    let q = d.control(20_000, &sense(10.0, NEUTRAL, 85.0, 0.0), false);
    assert_eq!((q.brake, q.flags, q.gear), (0, SELECT, FIRST as u8 + 1));
    assert!(!d.neutral);

    let none =
        |mut d: Driver, sense: &Sense| (0..2 * drag).all(|k| d.control(10_000 + k, sense, false).flags & SELECT == 0);
    assert!(none(ngp(5.0), &sense(12.0, FIRST + 2, 80.0, 20.0)));
    let dragged = sense(12.0, FIRST + 2, 80.0, 79.0);
    assert!(none(driver(&track, 5.0), &dragged));
    assert!(none(ngp(80.0).with_flat_out(true).with_brake_from(10.0), &dragged));
}

/// Under NGP the gear's ratio is learnt only while the wheels roll with the car: a slide (the rims slower than the body)
/// teaches nothing, so it reads no wheelspin afterwards and the upshift comes on the rev point.
#[test]
fn under_ngp_a_slide_teaches_no_gear_ratio() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = |engine: f32, rim: f32| Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [10.0, 0.0, 0.0] },
        parameter: 0.5,
        gear: FIRST + 1,
        engine,
        held: false,
        wheels: [rim; 4],
        geared: engine,
    };
    let mut d = driver(&track, 30.0).with_step(1.0 / 720.0).with_limit(7000.0);
    let second = FIRST as usize + 1;
    for k in 0..400 {
        d.control(10_000 + k, &sense(400.0, 7.0), false);
    }
    assert!(d.pulling);
    assert_eq!(d.ratio[second], f32::INFINITY);
    for k in 400..800 {
        d.control(10_000 + k, &sense(550.0, 10.0), false);
    }
    assert_eq!(d.ratio[second], 55.0);
    assert_eq!(d.control(11_000, &sense(700.0, 10.0), false).flags, 0x01);
}

/// Under NGP a stalled engine is restarted: brake, neutral, the ignition held `CRANK_HOLD` of every `CRANK_CYCLE`
/// steps, until the engine runs; a stuck count does not build meanwhile. After the finish it stays off.
#[test]
fn under_ngp_a_stalled_engine_is_restarted_on_the_ignition() {
    let track: Vec<_> = (0..40).map(|i| record(10.0 * i as f32, 10.0 * i as f32)).collect();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let sense = |gear: u32, engine: f32| Sense {
        pose: CarPose { position: [5.0, 0.0, 0.0], orientation: [0.0, 0.0, half, half], velocity: [0.0; 3] },
        parameter: 0.5,
        gear,
        engine,
        held: false,
        wheels: [0.0; 4],
        geared: 0.0,
    };
    let mut d = driver(&track, TOP_SPEED).with_step(1.0 / 720.0).with_limit(7000.0);
    d.moved = true;
    let q = d.control(10_000, &sense(FIRST + 1, 0.0), false);
    assert_eq!((q.throttle, q.brake, q.aux, q.flags, q.gear), (0, 255, 1, SELECT, NEUTRAL as u8));
    let (hold, cycle) = (d.steps(CRANK_HOLD), d.steps(CRANK_CYCLE));
    let ignition: Vec<u8> = (1..=cycle).map(|k| d.control(10_000 + k, &sense(NEUTRAL, 0.0), false).aux).collect();
    assert_eq!(ignition.iter().filter(|&&a| a == 1).count() as u32, hold);
    assert_eq!((ignition[hold as usize - 2], ignition[hold as usize - 1], ignition[cycle as usize - 1]), (1, 0, 1));
    assert_eq!(d.slow, 0);
    // Cranking under `STARTED` goes on; over it the drive takes over (the standing start revs in neutral).
    assert_eq!(d.control(20_000, &sense(NEUTRAL, 50.0), false).aux, 1);
    let q = d.control(20_001, &sense(NEUTRAL, 100.0), false);
    assert_eq!((q.aux, q.brake, q.throttle), (0, 0, 255));
    assert_eq!(d.crank, None);

    let mut done = driver(&track, TOP_SPEED).with_step(1.0 / 720.0).with_limit(7000.0);
    assert_eq!(done.control(10_000, &sense(FIRST + 1, 0.0), true).aux, 0);
}
