//! Dry tarmac at the catalogue's reference size, pressure and temperature. See "Sliding level" in
//! notes/tyre-catalogue.md. Run with --nocapture to see the absolute levels and the post-peak ratios.

use rerbr_tyre_model::catalogue;
use rerbr_tyre_model::wheel::{Brush, Force, Input, Surface, Tyre, ROLLING_OVER_FREE};

const PAD: f32 = 1.30; // Tag 37, dry.

/// Positive braking slip, from free rolling (0) to locked (1). Settle each point independently.
fn settled(grip: f32, load: f32, speed: f32, degrees: f32, brake: f32) -> Force {
    settled_on(grip, 0.0, load, speed, degrees, brake)
}

fn settled_on(grip: f32, wetness: f32, load: f32, speed: f32, degrees: f32, brake: f32) -> Force {
    let tyre = catalogue::for_kind(0);
    let size = tyre.reference_size();
    let mut brush = Brush::new(tyre.build(&size).compound);
    let (s, c) = degrees.to_radians().sin_cos();
    let radius = size.radius as f32;
    let class = [2, 2];
    let x = Input {
        dt: 1.0 / 720.0,
        load,
        v_forward: speed * c,
        v_left: speed * s,
        spin: speed * c * (1.0 - brake) / (radius * ROLLING_OVER_FREE as f32),
        radius,
        width: size.tread_width.unwrap() as f32,
        camber_sin: 0.0,
        turn: 0.0,
        surface: Surface {
            class,
            blend: 0.0,
            friction_static: grip,
            // Same mapping as Car::step. The material's raw kinetic coefficient would change the slide loss.
            friction_kinetic: brush.kinetic_level(class, 0.0, grip),
            wetness,
            soil_depth: 0.0,
            water_depth: None,
            hard: [false; 2],
            resistance: 0.0,
        },
    };
    (0..1440).map(|_| brush.contact(&x)).last().unwrap()
}

/// Xia, Lu & Tong (SAE 2020-01-0896), 4.8 kN, 60 km/h, end of the braking sweeps.
/// Measured |Fy/Fx| bands from data/tyre-targets.csv, tarmac-slide-direction-*.
#[test]
fn braking_in_a_turn_opposes_the_slide_in_both_directions() {
    for (degrees, band) in [(2.0, 0.10..=0.13), (5.0, 0.25..=0.31), (8.0, 0.42..=0.48)] {
        for angle in [degrees, -degrees] {
            let f = settled(PAD, 4800.0, 60.0 / 3.6, angle, 0.30);
            assert!(f.forward < 0.0 && f.left * angle < 0.0, "{angle}° {f:?}");
            let ratio = (f.left / f.forward).abs();
            assert!(band.contains(&ratio), "{angle}° |Fy/Fx| = {ratio}");
        }
    }
}

/// Same test tyre at 2°. Find the first crossing on the rising branch, as in the tyre lab scorecard.
/// The percentages refer to braking force relative to the straight-line peak, not to wheel slip.
#[test]
fn light_cornering_retains_side_force_under_braking() {
    let curve = |angle| {
        (0..=60)
            .map(|i| {
                let f = settled(PAD, 4800.0, 60.0 / 3.6, angle, i as f32 / 200.0);
                (-f.forward, -f.left)
            })
            .collect::<Vec<_>>()
    };
    let peak = curve(0.0).into_iter().map(|(fx, _)| fx).fold(0.0, f32::max);
    let turn = curve(2.0);
    for (share, band) in [(0.5, 0.93..=1.0), (0.75, 0.83..=0.96)] {
        let target = peak * share;
        let pair = turn.windows(2).find(|p| p[0].0 < target && p[1].0 >= target).expect("braking force reached");
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        let ratio = (y0 + (y1 - y0) * (target - x0) / (x1 - x0)) / turn[0].1;
        assert!(band.contains(&ratio), "{share} of peak braking leaves {ratio} of the side force");
    }
}

/// TRL PPR496, dry trailer braking. Compare the speed dependence separately from the absolute grip.
#[test]
fn locked_grip_falls_with_speed_on_both_dry_surfaces() {
    for grip in [catalogue::for_kind(0).brush.surface_static as f32, PAD] {
        let locked = [32.0, 64.0, 100.0].map(|kmh| -settled(grip, 4000.0, kmh / 3.6, 0.0, 1.0).forward);
        assert!(locked[0] > locked[1] && locked[1] > locked[2] && locked[2] > 0.0, "{locked:?}");
        // tarmac-trl-locked-64-over-32, all four measured tyres.
        assert!((0.86..=0.98).contains(&(locked[1] / locked[0])), "{locked:?}");
    }
}

/// The side force μ_y of a free-rolling wheel at 4 kN.
fn side(wetness: f32, speed: f32, degrees: f32) -> f32 {
    -settled_on(PAD, wetness, 4000.0, speed, degrees, 0.0).left / 4000.0
}

/// The peak of [`side`] and its angle.
fn side_peak(wetness: f32, speed: f32) -> (f32, f32) {
    (4..=80).map(|i| i as f32 / 4.0).map(|a| (side(wetness, speed, a), a)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
}

/// Past the peak a rolling tyre's side force falls early and then levels out (`notes/tyre-evidence.md`, "The fall past
/// the side peak"). Bands: SAE 2006-01-3607 at 10.5°, Richardson's slick at 14°, a shaved road radial (SAE 2006-01-0559)
/// to WRC crews' whole g at 20° and 30°.
#[test]
fn side_force_falls_past_the_peak_as_measured() {
    let (peak, angle) = side_peak(0.0, 15.0);
    assert!((5.6..=8.5).contains(&angle), "peak at {angle}°");
    for (degrees, band) in [(10.5, 0.88..=0.97), (14.0, 0.86..=0.94), (20.0, 0.75..=0.90), (30.0, 0.71..=0.90)] {
        let ratio = side(0.0, 15.0, degrees) / peak;
        assert!(band.contains(&ratio), "{degrees}°: {ratio}");
    }
}

/// Slid fully sideways a tyre rubs as a locked one does, rolling or not (Bergman, TRR 621, dry and wet).
#[test]
fn a_tyre_slid_sideways_grips_as_a_locked_one() {
    for wetness in [0.0, 1.0] {
        let locked = -settled_on(PAD, wetness, 4000.0, 15.0, 0.0, 1.0).forward / 4000.0;
        // The axes' load exponents and static levels differ, not their friction at 4 kN.
        let ratio = side(wetness, 15.0, 90.0) / locked;
        assert!((ratio - 1.0).abs() < 0.03, "wetness {wetness}: {ratio}");
    }
}

/// SAE 760029 (Pottinger, Marshall & Arnold): dry side force past 4° does not change over 10-121 km/h.
#[test]
fn the_dry_side_peak_does_not_change_with_speed() {
    let peak = side_peak(0.0, 15.0).0;
    for speed in [3.0, 8.0, 25.0, 34.0] {
        let ratio = side_peak(0.0, speed).0 / peak;
        assert!((ratio - 1.0).abs() < 0.02, "{speed} m/s: {ratio}");
    }
}

/// Wet, a rolling tyre keeps more of its peak in a slide than dry and than a locked one (SAE 2006-01-0559 Fig 15: 0.97
/// at 20°; Beauregard & McNall 0.955 at 21°; Bergman 0.87 at 32° and 0.67 at 90°).
#[test]
fn a_wet_slide_keeps_more_than_a_dry_one() {
    let (dry, wet) = (side_peak(0.0, 15.0).0, side_peak(1.0, 15.0).0);
    let at = |degrees| side(1.0, 15.0, degrees) / wet;
    assert!((0.90..=0.99).contains(&at(20.0)) && at(20.0) > side(0.0, 15.0, 20.0) / dry, "{}", at(20.0));
    assert!((0.82..=0.92).contains(&at(30.0)), "{}", at(30.0));
    assert!((0.60..=0.75).contains(&at(90.0)), "{}", at(90.0));
}

#[test]
#[ignore = "prints the sliding level"]
fn sliding_level() {
    for grip in [catalogue::for_kind(0).brush.surface_static as f32, PAD] {
        println!("surface static {grip}");
        println!("km/h  mux_pk mux_lock ratio  muy_pk  muy_10.5  muy_30  muy_90lock  r10.5  r30  r90");
        for kmh in [32.0, 54.0, 64.0, 100.0] {
            let force = |angle, brake| settled(grip, 4000.0, kmh / 3.6, angle, brake);
            let mux = |brake| -force(0.0, brake).forward / 4000.0;
            let muy = |angle| -force(angle, 0.0).left / 4000.0;
            let px = (1..=200).map(|i| mux(i as f32 / 200.0)).fold(0.0, f32::max);
            let py = (1..=160).map(|i| muy(i as f32 / 4.0)).fold(0.0, f32::max);
            let (locked, y10, y30, side) = (mux(1.0), muy(10.5), muy(30.0), -force(90.0, 1.0).left / 4000.0);
            println!(
                "{kmh:4.0} {px:7.3} {locked:8.3} {:5.3} {py:7.3} {y10:9.3} {y30:7.3} {side:11.3} {:6.3} {:5.3} {:5.3}",
                locked / px,
                y10 / py,
                y30 / py,
                side / py
            );
        }
    }
}
