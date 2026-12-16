//! The catalogue's dry tarmac tyre's sliding level at 4 kN, dry tarmac (`notes/tyre-catalogue.md`, "Sliding level").
//! Print-only: `cargo test -p rerbr-tyre-model --test sliding_level -- --ignored --nocapture`.
//! Per speed: peak μ_x (braking sweep), locked μ_x (spin 0), peak μ_y (slip sweep), μ_y at 30° rolling and at 90°
//! locked (sideways, spin 0), and each sliding value over its peak.

use rerbr_tyre_model::catalogue;
use rerbr_tyre_model::wheel::{Brush, Force, Input, Surface, Tyre};

const LOAD: f32 = 4000.0;

thread_local! {
    static SURFACE: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((1.15, 0.95)) };
}

fn input(speed: f32, alpha_deg: f32, kappa: f32, locked: bool) -> Input {
    let (fs, fk) = SURFACE.with(|c| c.get());
    let (s, c) = alpha_deg.to_radians().sin_cos();
    let radius = 0.3226f32;
    Input {
        dt: 0.007,
        load: LOAD,
        v_forward: speed * c,
        v_left: speed * s,
        spin: if locked { 0.0 } else { speed * c / radius * (1.0 + kappa) },
        radius,
        width: 0.235,
        camber_sin: 0.0,
        surface: Surface {
            class: [2, 2],
            blend: 0.0,
            friction_static: fs,
            friction_kinetic: fk,
            wetness: 0.0,
            soil_depth: 0.0,
        },
    }
}

fn settled(brush: &mut Brush, x: &Input) -> Force {
    *brush = Brush::new(catalogue::for_kind(0).build(&catalogue::for_kind(0).reference_size()).compound);
    (0..600).map(|_| brush.contact(x)).last().unwrap()
}

#[test]
#[ignore = "prints the sliding level"]
fn sliding_level() {
    let mut b = Brush::new(catalogue::for_kind(0).build(&catalogue::for_kind(0).reference_size()).compound);
    // The catalogue's own levels (1.15 / 0.95) and the pad's tag 37 (1.30 / 1.04, what the closeness tests run on).
    for surface in [(1.15f32, 0.95f32), (1.30, 1.04)] {
        SURFACE.with(|c| c.set(surface));
        println!("surface {surface:?}");
        println!("v_m/s  mux_pk  mux_lock  ratio  muy_pk  muy_30  muy_90lock  r30  r90");
        for v in [10.0f32, 20.0, 30.0] {
            let mux_pk = (1..=120)
                .map(|i| settled(&mut b, &input(v, 0.0, -(i as f32) * 0.005, false)).forward.abs() / LOAD)
                .fold(0.0f32, f32::max);
            let mux_l = settled(&mut b, &input(v, 0.0, 0.0, true)).forward.abs() / LOAD;
            let muy_pk = (1..=240)
                .map(|i| settled(&mut b, &input(v, i as f32 * 0.0625, 0.0, false)).left.abs() / LOAD)
                .fold(0.0f32, f32::max);
            let muy_30 = settled(&mut b, &input(v, 30.0, 0.0, false)).left.abs() / LOAD;
            let muy_90 = settled(&mut b, &input(v, 90.0, 0.0, true)).left.abs() / LOAD;
            println!(
                "{v:5.0}  {mux_pk:6.3}  {mux_l:8.3}  {:5.3}  {muy_pk:6.3}  {muy_30:6.3}  {muy_90:10.3}  {:4.3} {:4.3}",
                mux_l / mux_pk,
                muy_30 / muy_pk,
                muy_90 / muy_pk
            );
        }
    }
}
