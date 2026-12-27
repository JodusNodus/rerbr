//! The catalogue's slip stiffnesses and lateral relaxation at the reference size (`notes/tyre-catalogue.md`, "Slip
//! stiffness and relaxation"). Print-only: `cargo test -p rerbr-tyre-model --test slip_stiffness -- --ignored
//! --nocapture`. Per type and load 2/4/6 kN, dry tarmac, 15 m/s: Cα (secant at 1°, per rad) and Cx (secant at
//! κ 0.01), the peak slip angle, and the lateral force's rise to 63 % of its settled value after a 2° step at 15 and
//! 30 m/s (time, and the distance it makes: the relaxation length).

use rerbr_tyre_model::catalogue;
use rerbr_tyre_model::wheel::{Brush, BrushCompound, Force, Input, Surface, Tyre};

const DT: f32 = 0.001;

fn input(compound: BrushCompound, load: f32, radius: f32, speed: f32, alpha_deg: f32, kappa: f32) -> Input {
    let (s, c) = alpha_deg.to_radians().sin_cos();
    Input {
        dt: DT,
        load,
        v_forward: speed * c,
        v_left: speed * s,
        spin: speed * c / (radius * compound.rolling_over_free as f32) * (1.0 + kappa),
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

fn settled(compound: BrushCompound, x: &Input) -> Force {
    let mut t = Brush::new(compound);
    (0..3000).map(|_| t.contact(x)).last().unwrap()
}

/// Seconds for the lateral force to reach 63.2 % of its settled value after a step from 0 to 2°.
fn rise_time(compound: BrushCompound, load: f32, radius: f32, speed: f32) -> f32 {
    let end = settled(compound, &input(compound, load, radius, speed, 2.0, 0.0)).left;
    let mut t = Brush::new(compound);
    let before = input(compound, load, radius, speed, 0.0, 0.0);
    for _ in 0..200 {
        t.contact(&before);
    }
    let after = input(compound, load, radius, speed, 2.0, 0.0);
    let mut last = 0.0;
    for i in 1..4000 {
        let f = t.contact(&after).left;
        if f.abs() >= 0.632 * end.abs() {
            let frac = (0.632 * end.abs() - last) / (f.abs() - last);
            return (i as f32 - 1.0 + frac) * DT;
        }
        last = f.abs();
    }
    f32::NAN
}

#[test]
#[ignore = "prints the slip stiffnesses and the relaxation"]
fn slip_stiffness() {
    println!("type  load_N  Calpha/Fz  Cx/Fz  Cx/Ca  peak_deg  t63@15_ms  sigma@15_m  t63@30_ms  sigma@30_m");
    for ty in catalogue::types() {
        let size = ty.reference_size();
        let compound = ty.build(&size).compound;
        let radius = size.radius as f32;
        for load in [2000.0f32, 4000.0, 6000.0] {
            let at = |a: f32, k: f32| settled(compound, &input(compound, load, radius, 15.0, a, k));
            let one = at(1.0, 0.0);
            let ca = one.left.abs() / one.lat_slip.abs();
            let kx = at(0.0, 0.01).forward.abs() / 0.01;
            let (peak, _) = (1..=240)
                .map(|i| (i as f32 * 0.0625, at(i as f32 * 0.0625, 0.0).left.abs()))
                .fold((0.0f32, 0.0f32), |m, p| if p.1 > m.1 { p } else { m });
            let t15 = rise_time(compound, load, radius, 15.0);
            let t30 = rise_time(compound, load, radius, 30.0);
            println!(
                "{:18} {load:6.0}  {:8.2}  {:6.2}  {:5.2}  {peak:6.2}  {:8.1}  {:9.3}  {:8.1}  {:9.3}",
                ty.name,
                ca / load,
                kx / load,
                kx / ca,
                t15 * 1000.0,
                t15 * 15.0,
                t30 * 1000.0,
                t30 * 30.0
            );
        }
    }
}

/// The relaxation length of a 0.5 degree increment on top of a settled slip angle (the way Higuchi's flat-plank
/// tests measured it, Pacejka Fig 7.6-7.8): time for the lateral force's increment to reach 63.2 % of its settled
/// value, times the speed. `soil`: the gravel type on 9 mm gravel (loose-v1), else dry tarmac.
fn increment_length(type_name: &str, soil: bool, load: f32, speed: f32, from_deg: f32) -> f32 {
    let ty = catalogue::by_name(type_name).unwrap();
    let size = ty.reference_size();
    let built = ty.build(&size);
    let radius = size.radius as f32;
    let make = || match (&built.loose, soil) {
        (Some(l), true) => Brush::with_loose(built.compound, l.clone()),
        _ => Brush::new(built.compound),
    };
    let surface = |i: Input| Input {
        surface: if soil {
            Surface { class: [1, 1], friction_static: 0.9, friction_kinetic: 0.756, soil_depth: 0.009, ..i.surface }
        } else {
            i.surface
        },
        ..i
    };
    let (a0, a1) = (from_deg, from_deg + 0.5);
    let (before, after) = (
        surface(input(built.compound, load, radius, speed, a0, 0.0)),
        surface(input(built.compound, load, radius, speed, a1, 0.0)),
    );
    let mut t = make();
    let start = (0..3000).map(|_| t.contact(&before)).last().unwrap().left;
    let end = (0..3000).map(|_| t.contact(&after)).last().unwrap().left;
    let mut t = make();
    for _ in 0..3000 {
        t.contact(&before);
    }
    for i in 1..4000 {
        let f = t.contact(&after).left;
        if (f - start).abs() >= 0.632 * (end - start).abs() {
            return i as f32 * DT * speed;
        }
    }
    f32::NAN
}

#[test]
#[ignore = "prints the relaxation length of small slip increments against the slip level"]
fn increment_relaxation() {
    // Higuchi's 205/60R15 at 4 kN (Pacejka Fig 7.8, read off the figure): 0.62 / 0.55 / 0.34 / 0.20 / 0.12 / 0.07 /
    // 0.02 m at a final slip of 0.5 / 1 / 1.5 / 2 / 3 / 4 / 5 degrees.
    println!("type  final_deg  sigma_m@22 (4 kN, 0.5 deg increment)");
    for (name, soil) in [("rally-tarmac-dry", false), ("rally-gravel-hard", true)] {
        for final_deg in [0.5f32, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0] {
            let l = increment_length(name, soil, 4000.0, 22.0, final_deg - 0.5);
            println!("{name:18} {final_deg:5.1}  {l:7.3}");
        }
    }
}
