//! Validation of the tyre against the brush theory (`notes/physical-car-validation.md`, experiments T1-T4):
//! Pacejka, Tyre and Vehicle Dynamics ch. 3 (the brush model with parabolic pressure: the cubic force curve, the
//! pneumatic trail `a/3`, the contact length from the deflection) and Svendenius' combined brush. The tyre is the
//! library's default compound, steady state, on the flat plane's dry tarmac. The theory takes only the tyre's own
//! small-slip stiffness and peak from the run (the brush model's two free parameters), nothing else.

use crate::validation_support;
use validation_support::*;

const V: f32 = 20.0;

/// Pacejka's pure-slip brush curve: `F / (mu Fz) = 3 x - 3 x^2 + x^3` for `x = theta sigma < 1`, 1 beyond.
fn cubic(x: f64) -> f64 {
    if x >= 1.0 {
        1.0
    } else {
        3.0 * x - 3.0 * x * x + x * x * x
    }
}

/// T1: lateral force over slip follows the brush's cubic. The stiffness `C` from a quarter of a degree and the peak
/// `F_pk` from a sweep fix `theta = C / (3 F_pk)`; the curve below the peak then follows within 4 % of the peak force.
#[test]
fn t1_lateral_force_follows_the_brush_cubic() {
    for fz in [2000.0f32, 4000.0, 6000.0] {
        let c = -f64::from(tyre_steady(V, fz, 0.25f32.to_radians(), 0.0).1) / 0.25f64.to_radians();
        let peak = (1..=300)
            .map(|i| -f64::from(tyre_steady(V, fz, (i as f32 * 0.05).to_radians(), 0.0).1))
            .fold(0.0, f64::max);
        let theta = c / (3.0 * peak);
        for alpha in [0.5f64, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0] {
            let sigma = alpha.to_radians().tan();
            let got = -f64::from(tyre_steady(V, fz, alpha.to_radians() as f32, 0.0).1);
            let want = peak * cubic(theta * sigma);
            eprintln!(
                "T1 Fz {fz}: alpha {alpha} deg: {got:.0} N, brush {want:.0} N ({:+.1} % of the peak)",
                100.0 * (got - want) / peak
            );
            assert!((got - want).abs() < 0.04 * peak, "Fz {fz}, {alpha} deg: {got} against {want}");
        }
    }
}

/// T2: the cornering stiffness grows with load by a power below 1 (Pacejka ch. 1 and the sets it quotes: 0.47 to 0.69),
/// and the peak friction falls with load (load sensitivity, the Goodyear sweep: exponent 0.87 for the force).
#[test]
fn t2_load_sensitivity() {
    let c = |fz: f32| -f64::from(tyre_steady(V, fz, 0.25f32.to_radians(), 0.0).1) / 0.25f64.to_radians();
    let peak = |fz: f32| {
        (1..=300).map(|i| -f64::from(tyre_steady(V, fz, (i as f32 * 0.05).to_radians(), 0.0).1)).fold(0.0, f64::max)
    };
    let m_c = (c(6000.0) / c(2000.0)).ln() / 3.0f64.ln();
    let n_f = (peak(6000.0) / peak(2000.0)).ln() / 3.0f64.ln();
    eprintln!("T2 C ~ Fz^{m_c:.2}, peak force ~ Fz^{n_f:.2}");
    assert!((0.45..=0.70).contains(&m_c), "cornering stiffness exponent {m_c}");
    assert!((0.80..0.97).contains(&n_f), "peak force exponent {n_f}");
}

/// T3: the pneumatic trail at small slip is a third of the contact half length, `a = sqrt(2 R delta)` from the
/// deflection under the load (Pacejka 3.3, 2.2), within 15 % at 4 kN; it grows with the load as measured tyres' does
/// (`tarmac-mz-trail0-load-exponent`, 0.90-1.05), faster than the brush theory's 0.5; and it is gone where the patch
/// slides whole.
#[test]
fn t3_pneumatic_trail() {
    let tyre = rerbr_car_physics::default_tyres().into_iter().next().unwrap();
    let r = 0.2975f64;
    let mut trails = Vec::new();
    for fz in [2000.0f32, 4000.0, 6000.0] {
        let delta = r - f64::from(tyre.loaded_radius(fz, r as f32));
        let a = (2.0 * r * delta).sqrt();
        let (_, fy, mz) = tyre_steady(V, fz, 0.25f32.to_radians(), 0.0);
        let trail = f64::from(mz / fy).abs();
        eprintln!("T3 Fz {fz}: trail {trail:.4} m, a/3 {:.4} m (a {a:.4} m)", a / 3.0);
        assert!(fz != 4000.0 || (trail - a / 3.0).abs() < 0.15 * a / 3.0, "trail {trail} against {}", a / 3.0);
        trails.push(trail);
        let (_, _, mz_slide) = tyre_steady(V, fz, 25.0f32.to_radians(), 0.0);
        assert!(mz_slide.abs() < 0.01 * mz.abs(), "Fz {fz}: sliding moment {mz_slide}");
    }
    let exponent = (trails[2] / trails[0]).ln() / 3.0f64.ln();
    assert!((0.90..=1.05).contains(&exponent), "trail ~ Fz^{exponent}");
}

/// T4: combined slip. The longitudinal curve follows the same cubic; at saturation the force vector opposes the
/// sliding velocity (direction within 5 degrees of the slip vector's) and its length stays on the friction ellipse
/// of the pure-slip peaks (Pacejka 3.4, Svendenius): `(Fx/Fx_pk)^2 + (Fy/Fy_pk)^2` between 0.85 and 1.1.
#[test]
fn t4_longitudinal_curve_and_combined_slip() {
    let fz = 4000.0f32;
    let c = f64::from(tyre_steady(V, fz, 0.0, 0.005).0) / 0.005;
    let peak_x = (1..=200).map(|i| f64::from(tyre_steady(V, fz, 0.0, i as f32 * 0.002).0)).fold(0.0, f64::max);
    let theta = c / (3.0 * peak_x);
    for k in [0.01f64, 0.02, 0.04, 0.06] {
        let got = f64::from(tyre_steady(V, fz, 0.0, k as f32).0);
        let want = peak_x * cubic(theta * k);
        eprintln!("T4 kappa {k}: {got:.0} N, brush {want:.0} N");
        assert!((got - want).abs() < 0.05 * peak_x, "kappa {k}: {got} against {want}");
    }
    let peak_y =
        (1..=300).map(|i| -f64::from(tyre_steady(V, fz, (i as f32 * 0.05).to_radians(), 0.0).1)).fold(0.0, f64::max);
    for (kappa, alpha) in [(0.15f32, 6.0f32), (0.10, 10.0), (0.2, 4.0)] {
        let (fx, fy, _) = tyre_steady(V, fz, alpha.to_radians(), kappa);
        let (fx, fy) = (f64::from(fx), -f64::from(fy));
        let ellipse = (fx / peak_x).powi(2) + (fy / peak_y).powi(2);
        // The slip vector: longitudinal slip kappa along x, tan(alpha) along y.
        let slip_dir = f64::from(alpha).to_radians().tan().atan2(f64::from(kappa));
        let force_dir = fy.atan2(fx);
        eprintln!(
            "T4 kappa {kappa} alpha {alpha}: ellipse {ellipse:.3}, force {:.1} deg, slip {:.1} deg",
            force_dir.to_degrees(),
            slip_dir.to_degrees()
        );
        assert!((force_dir - slip_dir).abs().to_degrees() < 5.0, "kappa {kappa}, alpha {alpha}");
        assert!((0.85..=1.10).contains(&ellipse), "ellipse {ellipse}");
    }
}
