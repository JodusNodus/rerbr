//! Portable equipment on the practice ground. Locations use the plan's
//! east/south axes, dimensions are in metres about a sampled ground point.
use super::{quarry::tyre, verges::Ground, Mesh, M};
use std::f32::consts::TAU;

type P = [f32; 3];
const PIT: [f32; 2] = [845., 582.];
const WATCH: [f32; 2] = [582., 494.];

pub fn clearing(x: f32, y: f32) -> bool {
    [(PIT, 21., 8.), (WATCH, 10., 7.)].iter().any(|&([a, b], w, d)| ((x - a) / w).powi(2) + ((y - b) / d).powi(2) < 1.)
}

#[derive(Default)]
pub struct Kit {
    pub navy: Mesh,
    pub orange: Mesh,
    pub white: Mesh,
    pub steel: Mesh,
    pub rubber: Mesh,
}

fn quad(m: &mut Mesh, [a, b, c, d]: [P; 4]) {
    m.face([a, b, c]);
    m.face([a, c, d]);
}

fn cloth(m: &mut Mesh, [a, b, c, d]: [P; 4]) {
    quad(m, [a, b, c, d]);
    quad(m, [d, c, b, a]);
}

// Join successive rectangular sections. The top and bottom have opposite winding.
pub(super) fn box_at(m: &mut Mesh, [x, y, z]: P, [w, h, d]: P) {
    let rim = |v| {
        [[-1., -1.], [-1., 1.], [1., 1.], [1., -1.]].map(|[a, b]| [x + a * w * M * 0.5, y + v, z + b * d * M * 0.5])
    };
    let (a, b) = (rim(0.), rim(h * M));
    quad(m, b);
    quad(m, [a[3], a[2], a[1], a[0]]);
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad(m, [a[i], a[j], b[j], b[i]]);
    }
}

fn base(ground: &Ground, [x, y]: [f32; 2]) -> P {
    [x, ground.at(x, -y).expect("equipment on turf"), -y]
}
fn shift([x, h, z]: P, a: f32, b: f32, c: f32) -> P {
    [x + M * a, h + M * b, z + M * c]
}

fn canopy(k: &mut Kit, p: P, light: bool) {
    // Radial fabric panels sag between the peak and each corner rib.
    for side in 0..4 {
        let [dx, dz] = [[1., 0.], [0., 1.], [-1., 0.], [0., -1.]][side];
        let at = |u: f32, h: f32, r: f32| shift(p, dx * r - dz * u, h, dz * r + dx * u);
        let roof = |u: f32, t: f32| {
            let bow = (1. - u * u) * (t * TAU * 0.5).sin();
            at(2. * u * t, 3.54 - 1.13 * t - 0.16 * bow, 2. * t)
        };
        for i in 0..12 {
            let u = i as f32 / 6. - 1.;
            let v = u + 1. / 6.;
            for j in 0..5 {
                let (s, t) = (j as f32 / 5., (j + 1) as f32 / 5.);
                let colour = if (i == 1 || i == 10) && !light {
                    &mut k.orange
                } else if light {
                    &mut k.white
                } else {
                    &mut k.navy
                };
                cloth(colour, [roof(u, s), roof(u, t), roof(v, t), roof(v, s)]);
            }
        }
        for (lo, hi, colour) in [(2.13, 2.2, &mut k.orange), (2.2, 2.41, &mut k.navy)] {
            cloth(colour, [at(-2., lo, 2.), at(-2., hi, 2.), at(2., hi, 2.), at(2., lo, 2.)]);
        }
        let leg = at(1.94, -0.15, 1.94);
        box_at(&mut k.steel, leg, [0.055, 2.54, 0.055]);
        box_at(&mut k.rubber, shift(leg, 0., 0.13, 0.), [0.29, 0.18, 0.29]);
        for i in 0..8 {
            let a = i as f32 * 0.485 - 1.94;
            let b = a + 0.485;
            for (u, v) in [(a, b), (b, a)] {
                let c = at(u, 2.38, 1.94);
                let d = at(v, 2.02, 1.94);
                cloth(&mut k.steel, [c, d, shift(d, 0., 0.025, 0.), shift(c, 0., 0.025, 0.)]);
            }
        }
    }
}

fn cone(k: &mut Kit, p: P) {
    box_at(&mut k.rubber, shift(p, 0., -0.03, 0.), [0.42, 0.085, 0.42]);
    for i in 0..12 {
        let ring = |j: f32, h: f32| {
            let a = j * TAU / 12.;
            let r = 0.18 - 0.22 * h;
            shift(p, r * a.cos(), h, r * a.sin())
        };
        for (a, b) in [(0.055, 0.25), (0.25, 0.39), (0.39, 0.62)] {
            let mesh = if a == 0.25 { &mut k.white } else { &mut k.orange };
            let t = i as f32;
            quad(mesh, [ring(t, a), ring(t, b), ring(t + 1., b), ring(t + 1., a)]);
        }
    }
}

fn bench(k: &mut Kit, p: P) {
    for x in [-0.76, 0.76] {
        for z in [-0.29, 0.29] {
            box_at(&mut k.steel, shift(p, x, -0.08, z), [0.045, 0.84, 0.045]);
        }
    }
    box_at(&mut k.white, shift(p, 0., 0.76, 0.), [1.85, 0.055, 0.72]);
    box_at(&mut k.rubber, shift(p, 0.17, 0.815, 0.), [0.42, 0.028, 0.28]);
    box_at(&mut k.rubber, shift(p, 0.17, 0.84, 0.13), [0.42, 0.27, 0.026]);
    box_at(&mut k.navy, shift(p, -0.51, 0.815, 0.), [0.39, 0.24, 0.31]);
    box_at(&mut k.orange, shift(p, -0.51, 1.055, 0.), [0.4, 0.05, 0.32]);
}

// A pair of crossed legs on either side of the folding seat.
fn chair(k: &mut Kit, p: P, angle: f32) {
    let (s, c) = angle.sin_cos();
    let at = |x: f32, y: f32, z: f32| shift(p, c * x - s * z, y, s * x + c * z);
    for x in [-0.26, 0.26] {
        for d in [-1., 1.] {
            let frame = |h: f32| {
                let z = d * (0.25 - h.min(0.48) - 0.25 * (h - 0.48).max(0.));
                [[-0.014, -0.014], [0.014, -0.014], [0.014, 0.014], [-0.014, 0.014]]
                    .map(|[a, b]| at(x + d * 0.016 + a, h, z + b))
            };
            let (bottom, top) = (frame(-0.02), frame(if d > 0. { 0.48 } else { 1. }));
            for i in 0..4 {
                let j = (i + 1) % 4;
                quad(&mut k.steel, [bottom[i], top[i], top[j], bottom[j]]);
            }
        }
    }
    let row = |h: f32, z: f32| [-0.28, 0.28].map(|x| at(x, h, z));
    for (a, b) in [(row(0.47, -0.23), row(0.47, 0.23)), (row(0.70, 0.285), row(0.94, 0.345))] {
        cloth(&mut k.navy, [a[0], a[1], b[1], b[0]]);
    }
    let (a, b) = (row(0.94, 0.345), row(1., 0.36));
    cloth(&mut k.orange, [a[0], a[1], b[1], b[0]]);
}

fn toolbox(k: &mut Kit, p: P) {
    box_at(&mut k.rubber, p, [0.83, 0.14, 0.5]);
    box_at(&mut k.orange, shift(p, 0., 0.14, 0.), [0.87, 0.78, 0.54]);
    box_at(&mut k.rubber, shift(p, 0., 0.92, 0.), [0.91, 0.065, 0.57]);
    for i in 0..5 {
        box_at(&mut k.steel, shift(p, 0., 0.33 + i as f32 * 0.13, -0.283), [0.76, 0.032, 0.04]);
    }
}

fn windsock(k: &mut Kit, p: P) {
    box_at(&mut k.steel, shift(p, 0., -0.12, 0.), [0.08, 6.45, 0.08]);
    let ring = |i: f32, j: f32| {
        let a = i * TAU / 16.;
        let t = j / 15.;
        let r = 0.43 - 0.26 * t;
        shift(p, 0.52 + 3.1 * t, 6.1 + r * a.cos() - 1.15 * t * t, 0.31 * t + r * a.sin() + 0.1 * (t * TAU).sin())
    };
    for i in 0..16 {
        let s = i as f32;
        for j in 0..15 {
            let t = j as f32;
            let fabric = if j / 3 % 2 == 0 { &mut k.orange } else { &mut k.white };
            quad(fabric, [ring(s, t), ring(s + 1., t), ring(s + 1., t + 1.), ring(s, t + 1.)]);
        }
        if i % 4 == 0 {
            let a = shift(p, 0., 6.1, 0.);
            cloth(&mut k.steel, [a, ring(s, 0.), ring(s + 0.15, 0.), shift(a, 0., 0.014, 0.)]);
        }
    }
}

fn banner(k: &mut Kit, p: P, angle: f32) {
    box_at(&mut k.steel, shift(p, 0., -0.1, 0.), [0.047, 4.35, 0.047]);
    let at = |t: f32, u: f32| {
        let width = 0.88 * (1. - t.powi(10)).sqrt();
        let (s, c) = angle.sin_cos();
        let wave = 0.11 * (t * 9.).sin();
        shift(p, u * width * (c - s * wave), 0.77 + t * 3.48 + u * (1. - t) * 0.32, u * width * (s + c * wave))
    };
    for i in 0..24 {
        let s = i as f32 / 24.;
        let t = (i + 1) as f32 / 24.;
        let colour = match i {
            0..=3 | 19..=23 => &mut k.orange,
            6 | 8 | 10 => &mut k.white,
            _ => &mut k.navy,
        };
        cloth(colour, [at(s, 0.), at(s, 1.), at(t, 1.), at(t, 0.)]);
    }
}

pub fn draw(ground: &Ground) -> Kit {
    let mut k = Kit::default();
    let pit = base(ground, PIT);
    canopy(&mut k, pit, false);
    canopy(&mut k, shift(pit, 4.2, 0., 0.), true);
    bench(&mut k, shift(pit, 4.2, 0., 0.6));
    chair(&mut k, shift(pit, 4.4, 0., 1.32), -0.35);
    toolbox(&mut k, shift(pit, -0.9, 0., 0.3));
    toolbox(&mut k, shift(pit, 2.9, 0., -1.2));
    for (x, z, count) in
        [(-2.8, -1., 4), (-2.65, -0.14, 3), (-3.55, -0.5, 2), (1.2, 0.9, 4), (1.18, 0., 3), (6.9, -1., 3)]
    {
        for i in 0..count {
            tyre(&mut k.rubber, shift(pit, x, 0.22 * i as f32, z));
        }
    }
    let watch = base(ground, WATCH);
    canopy(&mut k, watch, true);
    bench(&mut k, shift(watch, 0., 0., 0.9));
    chair(&mut k, shift(watch, -0.4, 0., 0.14), 3.22);
    chair(&mut k, shift(watch, 1.3, 0., -0.66), 2.6);
    windsock(&mut k, base(ground, [831., 581.]));
    for xy in [[837., 586.], [854., 587.], [856., 586.7], [575., 498.], [577., 498.4]] {
        cone(&mut k, base(ground, xy));
    }
    for xy in [[835., 580.], [858., 581.], [589., 494.], [610., 99.], [620., 121.], [203., 118.], [212., 142.]] {
        banner(&mut k, base(ground, xy), if xy[1] < 200. { 1.12 } else { 0.25 });
    }
    k
}

#[test]
fn equipment_keeps_clear_of_road_edges() {
    use geo::{Buffer, Contains, Point};
    let plan = super::plan::build();
    let grass = Mesh::flat(&plan.grass);
    let kit = draw(&Ground::new(&grass));
    let safe = plan.grass.buffer(-2.5 * super::UNITS_PER_METRE);
    for mesh in [kit.navy, kit.orange, kit.steel, kit.white, kit.rubber] {
        assert!(!mesh.positions.is_empty());
        for [x, _, z] in mesh.positions {
            assert!(safe.contains(&Point::new(x as f64, -z as f64)), "equipment at {x},{z}");
        }
    }
}
