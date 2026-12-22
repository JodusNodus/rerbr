//! Dry tarmac at the catalogue's reference size, pressure and temperature. See "Sliding level" in
//! notes/tyre-catalogue.md. Run with --nocapture to see the absolute levels and the post-peak ratios.

use rerbr_tyre_model::catalogue;
use rerbr_tyre_model::wheel::{Brush, Force, Input, Surface, Tyre};

const PAD: f32 = 1.30; // Tag 37, dry.

/// Positive braking slip, from free rolling (0) to locked (1). Settle each point independently.
fn settled(grip: f32, load: f32, speed: f32, degrees: f32, brake: f32) -> Force {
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
        spin: speed * c * (1.0 - brake) / radius,
        radius,
        width: size.tread_width.unwrap() as f32,
        camber_sin: 0.0,
        surface: Surface {
            class,
            blend: 0.0,
            friction_static: grip,
            // Same mapping as Car::step. The material's raw kinetic coefficient would change the slide loss.
            friction_kinetic: brush.kinetic_level(class, 0.0, grip),
            wetness: 0.0,
            soil_depth: 0.0,
            water_depth: None,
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
