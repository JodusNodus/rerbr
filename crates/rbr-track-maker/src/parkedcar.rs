//! A parked car's shape, for [`crate::rally`]'s spectators' cars: a hatchback 4.2 x 1.8 x 1.5 m, its body extruded from
//! a side profile, a narrower glass house on it, and four wheels proud of its sides. Pure: a frame in, triangles out.
use crate::deck::{quad, P};
use crate::lines::tube;
use rbr_btb_writer::geometry::Triangle;

/// A car's faces by colour.
#[derive(Default)]
pub struct Car {
    /// The body's paint.
    pub body: Vec<Triangle>,
    /// The windows and the tyres (dark).
    pub dark: Vec<Triangle>,
    /// The wheels' hubs.
    pub hub: Vec<Triangle>,
    /// The lamps: front (pale) and rear (red).
    pub front_lamps: Vec<Triangle>,
    pub rear_lamps: Vec<Triangle>,
}

/// The body's side profile (along, up), round from the rear's foot: bumpers, bonnet, the waist line.
const BODY: [[f64; 2]; 6] = [[-2.1, 0.3], [2.1, 0.3], [2.1, 0.68], [1.2, 0.92], [-2.05, 0.98], [-2.1, 0.9]];
/// The glass house's profile on the waist line: windscreen foot, roof front, roof rear, tailgate foot.
const CABIN: [[f64; 2]; 4] = [[1.2, 0.92], [0.2, 1.48], [-1.7, 1.48], [-2.05, 0.98]];
/// Half widths of the body and the glass house (m).
const HALF: (f64, f64) = (0.89, 0.74);
/// The wheels: their radius, their axles along the car, their outer face out from the middle (m).
const WHEEL: (f64, [f64; 2], f64) = (0.32, [-1.35, 1.3], 0.92);

/// A car on `foot` (its middle on the ground), its bonnet towards `f`, `r` its right; `tilt` the ground's rise (m per
/// m) along `f` and along `r`, which the car follows.
pub fn car(foot: P, r: [f64; 2], f: [f64; 2], tilt: [f64; 2]) -> Car {
    let mut out = Car::default();
    let at = |x: f64, y: f64, z: f64| -> P {
        [foot[0] + f[0] * x + r[0] * y, foot[1] + f[1] * x + r[1] * y, foot[2] + z + tilt[0] * x + tilt[1] * y]
    };
    let dir = |x: f64, y: f64, z: f64| -> P { [f[0] * x + r[0] * y, f[1] * x + r[1] * y, z] };
    let uv = [[0.; 2]; 4];
    // A profile extruded from -half to half across: its edges as quads (`skin` picks each edge's list), its two sides
    // fanned.
    let extrude =
        |out: &mut Car, profile: &[[f64; 2]], half: f64, skin: &dyn Fn(usize) -> Option<bool>, side_dark: bool| {
            let n = profile.len();
            let middle = profile.iter().fold([0.; 2], |m, p| [m[0] + p[0] / n as f64, m[1] + p[1] / n as f64]);
            for i in 0..n {
                let (a, b) = (profile[i], profile[(i + 1) % n]);
                let Some(dark) = skin(i) else { continue };
                let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
                // The edge's outward normal: away from the profile's middle.
                let mut nrm = [ez, -ex];
                if nrm[0] * ((a[0] + b[0]) / 2. - middle[0]) + nrm[1] * ((a[1] + b[1]) / 2. - middle[1]) < 0. {
                    nrm = [-ez, ex];
                }
                let list = if dark { &mut out.dark } else { &mut out.body };
                let c = [at(a[0], -half, a[1]), at(b[0], -half, b[1]), at(b[0], half, b[1]), at(a[0], half, a[1])];
                list.extend(quad(c, uv, dir(nrm[0], 0., nrm[1]), None));
            }
            for side in [-1., 1.] {
                let list = if side_dark { &mut out.dark } else { &mut out.body };
                for i in 1..n - 1 {
                    let c = [profile[0], profile[i], profile[i + 1]].map(|p| at(p[0], side * half, p[1]));
                    list.push(quad([c[0], c[1], c[2], c[2]], uv, dir(0., side, 0.), None)[0]);
                }
            }
        };
    extrude(&mut out, &BODY, HALF.0, &|_| Some(false), false);
    // The glass house: windscreen and tailgate glass dark, the roof painted, its foot hidden in the body.
    extrude(&mut out, &CABIN, HALF.1, &|i| [Some(true), Some(false), Some(true), None][i], true);
    // The roof's pillars over the side glass: the A and C pillars and the middle one, painted, a little proud.
    for (x0, x1) in [(1.0, 1.2), (-0.32, -0.2), (-2.05, -1.62)] {
        for side in [-1., 1.] {
            let y = side * (HALF.1 + 0.005);
            let z = |x: f64| -> f64 {
                // The glass house's top edge at `x`, from the windscreen's rake over the roof to the tailgate's.
                if x > 0.2 {
                    0.92 + (1.2 - x) / 1.0 * 0.56
                } else if x < -1.7 {
                    0.98 + (x + 2.05) / 0.35 * 0.5
                } else {
                    1.48
                }
            };
            let c = [at(x0, y, 0.95), at(x1, y, 0.95), at(x1, y, z(x1)), at(x0, y, z(x0))];
            out.body.extend(quad(c, uv, dir(0., side, 0.), None));
        }
    }
    // Lamps: pale at the front corners, red at the rear.
    for side in [-1., 1.] {
        let y = side * 0.62;
        let front = [
            at(2.105, y - 0.18, 0.56),
            at(2.105, y + 0.18, 0.56),
            at(2.105, y + 0.18, 0.66),
            at(2.105, y - 0.18, 0.66),
        ];
        out.front_lamps.extend(quad(front, uv, dir(1., 0., 0.), None));
        let rear = [
            at(-2.105, y - 0.14, 0.7),
            at(-2.105, y + 0.14, 0.7),
            at(-2.105, y + 0.14, 0.86),
            at(-2.105, y - 0.14, 0.86),
        ];
        out.rear_lamps.extend(quad(rear, uv, dir(-1., 0., 0.), None));
    }
    // Wheels: a dark tyre and a hub disc on its outer face.
    for x in WHEEL.1 {
        for side in [-1., 1.] {
            let (outer, inner) = (at(x, side * WHEEL.2, WHEEL.0), at(x, side * (WHEEL.2 - 0.2), WHEEL.0));
            tube(&mut out.dark, inner, outer, WHEEL.0, WHEEL.0, 12, true, None);
            let hub = at(x, side * (WHEEL.2 + 0.005), WHEEL.0);
            tube(&mut out.hub, at(x, side * (WHEEL.2 - 0.01), WHEEL.0), hub, 0.2, 0.2, 10, true, None);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_car_is_its_size_on_its_wheels_and_follows_its_heading() {
        // Facing east: its length along e.
        let c = car([100., 200., 10.], [0., -1.], [1., 0.], [0., 0.]);
        let all: Vec<P> = [&c.body, &c.dark, &c.hub, &c.front_lamps, &c.rear_lamps]
            .iter()
            .flat_map(|l| l.iter())
            .flat_map(|t| t.pos)
            .collect();
        let span = |k: usize| {
            (all.iter().map(|p| p[k]).fold(f64::MAX, f64::min), all.iter().map(|p| p[k]).fold(f64::MIN, f64::max))
        };
        let (e, n, z) = (span(0), span(1), span(2));
        assert!((e.1 - e.0 - 4.21).abs() < 0.02, "{e:?}");
        assert!((n.1 - n.0 - 1.85).abs() < 0.03, "{n:?}");
        assert!((z.0 - 10.).abs() < 0.02 && (z.1 - 11.48).abs() < 1e-9, "{z:?}");
        assert!(!c.dark.is_empty() && !c.hub.is_empty() && c.front_lamps.len() == 4 && c.rear_lamps.len() == 4);
        // Every painted face's normal points out of the car's middle (about 0.75 m up).
        for t in &c.body {
            let mid: P = std::array::from_fn(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.);
            let d = [mid[0] - 100., mid[1] - 200., mid[2] - 10.75];
            let dot: f64 = (0..3).map(|k| f64::from(t.normal[0][k]) * d[k]).sum();
            assert!(dot > -0.2, "{t:?}");
        }
    }

    #[test]
    fn a_car_on_a_slope_follows_it() {
        let c = car([0., 0., 0.], [1., 0.], [0., 1.], [0.1, 0.]);
        let nose = c.front_lamps.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MAX, f64::min);
        let tail = c.rear_lamps.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MAX, f64::min);
        assert!((nose - (0.56 + 0.2105)).abs() < 1e-6 && (tail - (0.7 - 0.2105)).abs() < 1e-6, "{nose} {tail}");
    }
}
