//! One visual circuit from the service cabinet to the woods. Keep the entire
//! run in one distance band so the wires never outlive their supports.
use super::{Batch, Frame, Placement, SIDE, SLOT};
type Point = [f32; 3];

// Crossarms are normal to the run, bisecting the turn at the crossing.
pub(super) const SUPPLY: &[Placement] = &[
    ("line_transformer", 824., 580., -90.),
    ("line_pole", 769., 580., -90.),
    ("line_pole", 715., 580., -90.),
    ("line_pole", 660., 580., -90.),
    ("line_pole", 605., 580., -90.),
    ("line_pole", 550., 580., -65.5),
    ("line_pole", 510., 626., -41.),
    ("line_pole", 470., 672., -41.),
    ("line_pole", 430., 718., -41.),
    ("power_cabinet", 821.8, 580.5, 0.),
];

// A narrow wayleave from the straight into the trees, in plan units.
pub(super) fn corridor(x: f32, y: f32) -> bool {
    if !(420. ..835.).contains(&x) || !(570. ..729.).contains(&y) {
        return false;
    }
    SUPPLY.windows(2).filter(|pair| pair[1].0 == "line_pole").any(|pair| {
        let (_, a, b, _) = pair[0];
        let (dx, dy) = (pair[1].1 - a, pair[1].2 - b);
        let t = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        (x - a - t * dx).hypot(y - b - t * dy) < 8.
    })
}

pub(super) fn swatch(atlas: &mut [u8]) {
    for y in SIDE - SLOT / 2..SIDE {
        for x in SIDE - SLOT..SIDE {
            let i = (y * SIDE + x) * 4;
            let colour = if x < SIDE - SLOT * 3 / 4 { [226, 220, 203, 255] } else { [31, 33, 32, 255] };
            atlas[i..i + 4].copy_from_slice(&colour);
        }
    }
}

// The generator recentres each GLB on its bounds. The transformer shifts
// the trunk, so locate each pin by the centroid of its top ring in the GLB.
fn sockets(model: &Batch, frame: &Frame) -> Result<[Point; 3], String> {
    let mut pins = [[0.; 3]; 3];
    for (i, pin) in pins.iter_mut().enumerate() {
        let x = (i as f32 - 1.) * 0.94;
        let h = if i == 1 { 8.30 } else { 7.90 };
        let mut count = 0;
        for &[a, b, d] in &model.positions {
            if (a - x).abs() < 0.04 && (b - h).abs() < 0.001 {
                pin[0] += a;
                pin[2] += d;
                count += 1;
            }
        }
        if count == 0 {
            return Err(format!("missing pole pin {i}"));
        }
        *pin = frame.point([pin[0] / count as f32, h - 0.022, pin[2] / count as f32]);
    }
    Ok(pins)
}

fn span(a: Point, b: Point) -> [Point; 17] {
    // Shallow parabolic sag increases with the square of horizontal span.
    let sag = 0.00054 * ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2));
    std::array::from_fn(|i| {
        let t = i as f32 / 16.;
        let mut p: Point = std::array::from_fn(|k| a[k] * (1. - t) + b[k] * t);
        p[1] -= 4. * sag * t * (1. - t);
        p
    })
}

// Rings share vertices along each length. Use a horizontal reference for
// the vertical conduit and world up for the overhead wires.
fn cable(batch: &mut Batch, path: &[Point], radius: f32, reference: Point) {
    const SIDES: u32 = 5;
    let cross = |[a, b, c]: Point, [x, y, z]: Point| [b * z - c * y, c * x - a * z, a * y - b * x];
    let unit = |v: Point| {
        let length = v[0].hypot(v[1]).hypot(v[2]);
        v.map(|c| c / length)
    };
    for (i, p) in path.iter().enumerate() {
        let prev = path[i.saturating_sub(1)];
        let next = path[(i + 1).min(path.len() - 1)];
        let tangent = unit(std::array::from_fn(|k| next[k] - prev[k]));
        let u = unit(cross(tangent, reference));
        let v = cross(tangent, u);
        let base = batch.positions.len() as u32;
        for j in 0..SIDES {
            let (s, c) = (std::f32::consts::TAU * j as f32 / SIDES as f32).sin_cos();
            let normal: Point = std::array::from_fn(|k| u[k] * c + v[k] * s);
            batch.positions.push(std::array::from_fn(|k| p[k] + radius * normal[k]));
            batch.normals.push(normal);
            batch.uvs.push([0.94, 0.96]);
            if i > 0 {
                let (a, b) = (base + j, base + (j + 1) % SIDES);
                batch.triangles.extend([[a - SIDES, b - SIDES, b], [a - SIDES, b, a]]);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Line {
    last: Option<[Point; 3]>,
    outlet: Option<Point>,
}

impl Line {
    pub(super) fn attach(&mut self, key: &str, model: &Batch, frame: &Frame, batch: &mut Batch) -> Result<(), String> {
        match key {
            "line_pole" | "line_transformer" => {
                let pins = sockets(model, frame)?;
                if let Some(previous) = self.last.replace(pins) {
                    for (a, b) in previous.into_iter().zip(pins) {
                        cable(batch, &span(a, b), 0.023, [0., 1., 0.]);
                    }
                } else {
                    // The stock transformer has the outer two jumpers. Add the
                    // centre bushing and loop its lead past the crossarm.
                    let up = [1., 0., 0.];
                    let terminal = frame.point([0., 5.89, 0.1055]);
                    let first = batch.uvs.len();
                    cable(batch, &[frame.point([0., 5.65, 0.1055]), terminal], 0.06, up);
                    batch.uvs[first..].fill([0.855, 0.96]);
                    cable(
                        batch,
                        &[pins[1], frame.point([0., 8.10, 0.02]), frame.point([0., 7.53, 0.16]), terminal],
                        0.017,
                        up,
                    );
                    // Run conduit down the post, held against the steel bands.
                    let foot = frame.point([0.14, 0.50, -0.23]);
                    cable(
                        batch,
                        &[
                            frame.point([0.14, 4.76, 0.07]),
                            frame.point([0.14, 4.35, 0.07]),
                            frame.point([0.14, 4.04, -0.23]),
                            foot,
                        ],
                        0.042,
                        up,
                    );
                    for y in [1.87, 2.15, 3.88] {
                        cable(batch, &[frame.point([0.08, y, -0.29]), frame.point([0.14, y, -0.23])], 0.05, up);
                    }
                    self.outlet = Some(foot);
                }
            }
            "power_cabinet" => {
                let a = self.outlet.ok_or("service cabinet without transformer")?;
                let b = frame.point([0.45, 0.32, 0.]);
                cable(
                    batch,
                    &[a, [a[0] - 0.08, b[1] + 0.03, a[2]], [(a[0] + b[0]) * 0.5, b[1], b[2]], b],
                    0.042,
                    [0., 0., 1.],
                );
            }
            _ => {}
        }
        Ok(())
    }
}

#[test]
fn span_meets_both_pins_and_sags_below_the_chord() {
    let a = [0., 8., 1.];
    let b = [40., 12., 1.];
    let points = span(a, b);
    assert_eq!(points[0], a);
    assert_eq!(points[16], b);
    assert!((points[8][1] - 9.136).abs() < 0.001);
    for p in &points[1..16] {
        assert!(p[1] < 8. + p[0] / 10.);
    }
}

#[test]
fn all_three_wires_reach_the_woods_and_clear_the_crossing() {
    use crate::{landscape, verges::Ground, Mesh, M};
    let Some(dir) = super::library() else { return };
    let mut land = Mesh::default();
    land.face([[0., 0., 0.], [1000., 0., 0.], [1000., 0., -650.]]);
    land.face([[0., 0., 0.], [1000., 0., -650.], [0., 0., -650.]]);
    landscape::basin(&mut land);
    let ground = Ground::new(&land);
    let mut atlas = vec![0; SIDE * SIDE * 4];
    let load = |name: &str, atlas: &mut [u8]| {
        super::read(&gltf::Gltf::open(super::path(&dir, name)).unwrap(), 0, atlas).unwrap()
    };
    let transformer = load("line_transformer", &mut atlas);
    let pole = load("line_pole", &mut atlas);
    let cabinet = load("power_cabinet", &mut atlas);
    let mut line = Line::default();
    let mut batch = Batch::default();
    let mut crossings = 0;
    for &site in SUPPLY {
        let frame = Frame::new(&ground, site).unwrap();
        let model = match site.0 {
            "line_transformer" => &transformer,
            "line_pole" => &pole,
            _ => &cabinet,
        };
        let previous = line.last;
        let start = batch.positions.len();
        line.attach(site.0, model, &frame, &mut batch).unwrap();
        if site.0 != "line_pole" {
            continue;
        }
        let mut rings = batch.positions[start..].chunks_exact(17 * 5);
        assert_eq!(rings.len(), 3);
        for (a, b) in previous.unwrap().into_iter().zip(line.last.unwrap()) {
            let wire = rings.next().unwrap();
            for (p, ring) in [(a, &wire[..5]), (b, &wire[80..])] {
                for k in 0..3 {
                    assert!((ring.iter().map(|q| q[k]).sum::<f32>() / 5. - p[k]).abs() < 0.001);
                }
            }
            if -a[2] * M < 603. && -b[2] * M > 603. {
                crossings += 1;
                // The tarmac straight is at zero. Check the entire crossing span.
                assert!(wire.iter().all(|p| p[1] > 6.8));
            }
        }
    }
    assert_eq!(crossings, 3);
    assert!(line.last.unwrap()[1][2] * M < -650.);
    assert!(batch.normals.iter().flatten().all(|v| v.is_finite()));
}
