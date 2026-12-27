//! The catalogue tyre against its running pressure (`notes/tyre-catalogue.md`, "Pressure"): the reference pressure
//! changes nothing, the factors go the published way and size, the input is safe. `lab_sweep` prints the sweep
//! (`cargo test -p rerbr-tyre-model --test pressure -- --ignored --nocapture`).

use rerbr_tyre_model::catalogue::{self, Size, Type, CX_OVER_CY, PATCH_FILL, SIGMA_OVER_RADIUS};
use rerbr_tyre_model::wheel::{Brush, Force, Input, Surface, Tyre, ROLLING_OVER_FREE};

fn near(value: f64, expected: f64, tolerance: f64, what: &str) {
    assert!((value - expected).abs() <= tolerance, "{what}: {value} against {expected} ± {tolerance}");
}

fn tarmac() -> &'static Type {
    catalogue::by_name("rally-tarmac-dry").unwrap()
}

#[test]
fn the_reference_pressure_is_bit_identical_to_the_unpressured_build() {
    for t in catalogue::types() {
        for size in [
            t.reference_size(),
            Size {
                width: 0.235,
                radius: 0.325,
                rim_radius: Some(0.2),
                tread_width: None,
                vertical_stiffness: Some(2.5e5),
            },
        ] {
            let plain = format!("{:?}", t.build(&size));
            assert_eq!(plain, format!("{:?}", t.build_at(&size, None)), "{}", t.name);
            assert_eq!(plain, format!("{:?}", t.build_at(&size, Some(t.pressure_kpa))), "{}", t.name);
            // And the closed forms of before pressure was an input.
            let c = t.build_at(&size, Some(t.pressure_kpa)).compound;
            let fz0 = t.fz0(&size);
            let cy0 = t.brush.c_alpha * fz0;
            assert_eq!(c.calibration.cy0, cy0);
            assert_eq!(c.calibration.cx0, CX_OVER_CY * cy0);
            assert_eq!(c.carcass_y, cy0 / (SIGMA_OVER_RADIUS * size.radius));
            let tread = size.tread_width.unwrap_or(size.width * t.reference.tread_ratio);
            assert_eq!(c.half_length, fz0 / (2.0 * tread * PATCH_FILL * t.pressure_kpa * 1000.0));
            assert_eq!(c.calibration.mu_ys, t.brush.mu_ys);
            assert_eq!(c.calibration.mu_xk, t.brush.mu_xk);
            if let Some(k) = size.vertical_stiffness {
                assert_eq!(c.vertical.stiffness, k);
            }
        }
    }
}

#[test]
fn half_a_bar_more_moves_the_tarmac_tyre_the_published_way() {
    let t = tarmac();
    let size = t.reference_size();
    let (a, b) = (t.build(&size).compound, t.build_at(&size, Some(t.pressure_kpa + 50.0)).compound);
    let ratio = |x: f64, y: f64| y / x - 1.0;
    // MF 6.1 at 4 kN, +0.5 bar from 2.0-2.6 bar (`notes/physical-realism.md`): Kyα -11 to -14 %, Kx -14 to -17 %,
    // c_y +13-16 %; the pressure balance, half length ∝ 1/p; k_z +0.71 kN/m per kPa (+15 %).
    let cy = ratio(a.calibration.cy0, b.calibration.cy0);
    assert!((-0.14..=-0.08).contains(&cy), "Kyα {cy}");
    let cx = ratio(a.calibration.cx0, b.calibration.cx0);
    assert!((-0.18..=-0.12).contains(&cx), "Kx {cx}");
    let carcass = ratio(a.carcass_y, b.carcass_y);
    assert!((0.10..=0.18).contains(&carcass), "carcass {carcass}");
    near(b.half_length / a.half_length, t.pressure_kpa / (t.pressure_kpa + 50.0), 1e-12, "half length");
    // The peak frictions are held (the sets disagree in sign).
    assert_eq!((a.calibration.mu_ys, a.calibration.mu_yk), (b.calibration.mu_ys, b.calibration.mu_yk));
    assert_eq!((a.calibration.mu_xs, a.calibration.mu_xk), (b.calibration.mu_xs, b.calibration.mu_xk));
    let kz = ratio(a.vertical.stiffness, b.vertical.stiffness);
    assert!((0.12..=0.22).contains(&kz), "k_z {kz}");
    // Relaxation length C_y / c_y shortens: MF 6.1 -21 to -26 %, op het Veld -12 %.
    let sigma = ratio(a.calibration.cy0 / a.carcass_y, b.calibration.cy0 / b.carcass_y);
    assert!((-0.28..=-0.12).contains(&sigma), "σ_y {sigma}");
    // The same pressure moves neither fz0 nor the thermal parameters.
    assert_eq!(a.calibration.fz0, b.calibration.fz0);
}

#[test]
fn a_low_pressure_softens_the_tyre_and_lengthens_the_patch() {
    let t = tarmac();
    let size = t.reference_size();
    let (a, b) = (t.build(&size).compound, t.build_at(&size, Some(t.pressure_kpa - 50.0)).compound);
    assert!(b.vertical.stiffness < 0.85 * a.vertical.stiffness);
    assert!(b.half_length > 1.25 * a.half_length);
    assert!(b.calibration.cy0 > a.calibration.cy0 && b.calibration.cx0 > a.calibration.cx0);
    assert!(b.carcass_y < a.carcass_y);
    // A stated vertical stiffness is at the reference pressure and moves the same.
    let stated = Size { vertical_stiffness: Some(250_000.0), ..size };
    let low = t.build_at(&stated, Some(t.pressure_kpa - 50.0)).compound.vertical.stiffness;
    near(low / 250_000.0, b.vertical.stiffness / a.vertical.stiffness, 1e-12, "stated k_z");
}

#[test]
fn the_loose_tyre_keeps_its_slip_stiffnesses_and_levels() {
    for t in catalogue::types().iter().filter(|t| t.loose.is_some()) {
        let size = t.reference_size();
        let (a, b) = (t.build(&size), t.build_at(&size, Some(t.pressure_kpa * 1.2)));
        let (la, lb) = (a.loose.unwrap(), b.loose.unwrap());
        assert_eq!(format!("{la:?}"), format!("{lb:?}"), "{}", t.name);
        assert!(b.compound.vertical.stiffness > a.compound.vertical.stiffness);
        assert!(b.compound.carcass_y > a.compound.carcass_y);
    }
}

#[test]
fn a_heavier_load_always_holds_more_on_loose_ground() {
    // The soil's shear strength rises with the load on it: the grip per load falls, the force does not.
    for t in catalogue::types().iter().filter(|t| t.loose.is_some()) {
        let levels = t.build(&t.reference_size()).loose.unwrap().levels;
        let rated = levels.load[levels.load.len() - 1] / 5.0;
        let mut last = (0.0, 0.0);
        for k in 1..=60 {
            let load = f64::from(k) * 0.1 * rated;
            let (side, along) = levels.at(load);
            assert!(side * load > last.0 && along * load > last.1, "{} at {load} N: {side} {along}", t.name);
            last = (side * load, along * load);
        }
        // Past 1.5 times the reference load at the exponent the table has up to there.
        let slope = |a: f64, b: f64| (levels.at(b * rated).0 / levels.at(a * rated).0).ln() / (b / a).ln();
        near(slope(1.5, 5.0), slope(0.5, 1.5), 0.005, t.name.as_str());
    }
}

#[test]
fn any_pressure_is_safe_and_held_to_a_sane_range() {
    let t = tarmac();
    let size = t.reference_size();
    let held = |p: f64| t.build_at(&size, Some(p)).compound;
    let (lowest, highest) = (held(0.5 * t.pressure_kpa), held(1.5 * t.pressure_kpa));
    for p in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(format!("{:?}", t.build_at(&size, Some(p))), format!("{:?}", t.build(&size)));
    }
    for p in [-1e9, -1.0, 0.0, 1e-9, 0.3 * t.pressure_kpa, 1.0, 1e9] {
        let c = held(p);
        let in_range = |x: f64| x.is_finite() && x > 0.0;
        assert!(in_range(c.calibration.cy0) && in_range(c.calibration.cx0) && in_range(c.carcass_y), "{p}");
        assert!(in_range(c.half_length) && in_range(c.vertical.stiffness), "{p}");
        assert!(in_range(c.calibration.mu_ys) && in_range(c.calibration.mu_xs), "{p}");
    }
    assert_eq!(format!("{:?}", held(-1.0)), format!("{:?}", lowest));
    assert_eq!(format!("{:?}", held(1e9)), format!("{:?}", highest));
}

fn input(load: f32, radius: f32, alpha_deg: f32, kappa: f32) -> Input {
    let (s, c) = alpha_deg.to_radians().sin_cos();
    let speed = 15.0;
    Input {
        dt: 0.001,
        load,
        v_forward: speed * c,
        v_left: speed * s,
        spin: speed * c / (radius * ROLLING_OVER_FREE as f32) * (1.0 + kappa),
        radius,
        width: 0.235,
        camber_sin: 0.0,
        turn: 0.0,
        surface: Surface {
            class: [2, 2],
            blend: 0.0,
            friction_static: 1.15,
            friction_kinetic: 0.95,
            wetness: 0.0,
            soil_depth: 0.0,
            water_depth: None,
            hard: [false; 2],
            resistance: 0.0,
        },
    }
}

fn settled(t: &Type, p: f64, x: &Input) -> Force {
    let mut brush = Brush::new(t.build_at(&t.reference_size(), Some(p)).compound);
    (0..3000).map(|_| brush.contact(x)).last().unwrap()
}

#[test]
#[ignore = "prints the pressure sweep"]
fn lab_sweep() {
    let t = tarmac();
    let size = t.reference_size();
    let radius = size.radius as f32;
    let load = 4000.0f32;
    println!("tarmac dry, 4 kN, 15 m/s, reference {:.0} kPa", t.pressure_kpa);
    println!("p_bar  Calpha/Fz  Kx/Fz  peak_mu_y  half_len_mm  k_z_kN/m  c_y_kN/m  sigma_m");
    for bar in [1.6, 1.8, 2.0, 2.2, 2.4, 2.6, 2.8] {
        let p = bar * 100.0;
        let one = settled(t, p, &input(load, radius, 1.0, 0.0));
        let ca = (one.left.abs() / one.lat_slip.abs()) as f64;
        let kx = (settled(t, p, &input(load, radius, 0.0, 0.01)).forward.abs() / 0.01) as f64;
        let peak = (1..=160)
            .map(|i| settled(t, p, &input(load, radius, i as f32 * 0.1, 0.0)).left.abs())
            .fold(0.0f32, f32::max) as f64
            / load as f64;
        let c = t.build_at(&size, Some(p)).compound;
        let sigma = c.calibration.cy0 / c.carcass_y;
        println!(
            "{bar:5.1}  {:9.2}  {:5.2}  {peak:9.3}  {:11.1}  {:8.0}  {:8.0}  {:7.3}",
            ca / load as f64,
            kx / load as f64,
            c.half_length * 1000.0,
            c.vertical.stiffness / 1000.0,
            c.carcass_y / 1000.0,
            sigma
        );
    }
}
