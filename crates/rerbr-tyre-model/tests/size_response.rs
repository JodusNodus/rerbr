//! The brush's response to the tyre's stated size at a fixed compound and load (`notes/tyre-catalogue.md`).
//! Print-only: `cargo test -p rerbr-tyre-model --test size_response -- --ignored --nocapture`.
//! Peak μ_y, μ_x, cornering stiffness (secant at 1°, per rad) and trail (at 0.5°) at 2/4/6 kN for widths
//! 0.16/0.20/0.25 m and radii 0.28/0.31 m, 15 m/s, dry tarmac, default compound.

use rerbr_tyre_model::catalogue::{self, Size};
use rerbr_tyre_model::wheel::{default_compound, Brush, BrushCompound, Force, Input, Surface, Tyre};

fn input(compound: BrushCompound, load: f32, width: f32, radius: f32, alpha_deg: f32, kappa: f32) -> Input {
    let speed = 15.0f32;
    let (s, c) = alpha_deg.to_radians().sin_cos();
    Input {
        dt: 0.007,
        load,
        v_forward: speed * c,
        v_left: speed * s,
        spin: speed * c / (radius * compound.rolling_over_free as f32) * (1.0 + kappa),
        radius,
        width,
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

fn settled(compound: BrushCompound, x: &Input) -> Force {
    let mut t = Brush::new(compound);
    (0..400).map(|_| t.contact(x)).last().unwrap()
}

/// The default compound (size-neutral) or the catalogue's dry tarmac type on each size (rim 0.19 m).
fn sweep(catalogue: bool) {
    println!("load_N width_m radius_m  muy_pk mux_pk  Calpha_N/rad  trail_mm  Calpha/Fz  kz_kN/m");
    let ty = catalogue::for_kind(0);
    for load in [2000.0f32, 4000.0, 6000.0] {
        for width in [0.16f32, 0.20, 0.25] {
            for radius in [0.28f32, 0.31] {
                let compound = if catalogue {
                    let size = Size {
                        width: f64::from(width),
                        radius: f64::from(radius),
                        rim_radius: Some(0.19),
                        tread_width: None,
                        vertical_stiffness: None,
                    };
                    ty.build(&size).compound
                } else {
                    default_compound()
                };
                let at = |a: f32, k: f32| settled(compound, &input(compound, load, width, radius, a, k));
                let muy = (1..=240).map(|i| at(i as f32 * 0.0625, 0.0).left.abs() / load).fold(0.0f32, f32::max);
                let mux = (1..=120).map(|i| at(0.0, i as f32 * 0.005).forward.abs() / load).fold(0.0f32, f32::max);
                let one = at(1.0, 0.0);
                let ca = one.left.abs() / one.lat_slip.abs();
                let small = at(0.5, 0.0);
                let trail = small.moment_up.abs() / small.left.abs() * 1000.0;
                let kz = rerbr_tyre_model::wheel::vertical_force(0.001, f64::from(radius), &compound.vertical) / 0.001;
                println!(
                    "{load:6.0} {width:6.2} {radius:8.2}  {muy:6.3} {mux:6.3}  {ca:12.0}  {trail:8.2}  {:8.2}  {:7.0}",
                    ca / load,
                    kz / 1000.0
                );
            }
        }
    }
}

#[test]
#[ignore = "prints the size response"]
fn size_response() {
    println!("default compound");
    sweep(false);
    println!("catalogue rally-tarmac-dry");
    sweep(true);
}
