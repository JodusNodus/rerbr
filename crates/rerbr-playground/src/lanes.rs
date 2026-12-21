//! Provisional longitudinal profiles. Replace a rectangle of the gravel
//! mesh per lane so drawing and tyre contact use the same triangles.
use super::Mesh;
use geo::{BooleanOps, MultiPolygon, Rect};

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn jumps(x: f32) -> f32 {
    let ramp =
        |start, crest, end, foot| smooth((x - start) / (crest - start)) * (1. - smooth((x - end) / (foot - end)));
    0.6 * ramp(320., 330., 330., 342.) + 1.5 * ramp(450., 465., 475., 495.) + 3. * ramp(610., 635., 665., 700.)
}

fn ribs(x: f32) -> f32 {
    // 2 m wavelength, feather the ends to avoid a step.
    0.025 * (std::f32::consts::PI * x).sin() * smooth((x - 420.) / 6.) * smooth((580. - x) / 6.)
}

pub fn gravel(area: &MultiPolygon) -> Mesh {
    let mut flat = area.clone();
    let mut mesh = Mesh::default();
    for (start, end, y, samples, profile) in [(310, 710, 470, 2, jumps as fn(f32) -> f32), (420, 580, 515, 8, ribs)] {
        let patch = Rect::new((start as f64, (y - 6) as f64), (end as f64, (y + 6) as f64)).to_polygon();
        flat = flat.difference(&patch);
        for i in start * samples..end * samples {
            let point = |i, dy: f32| {
                let x = i as f32 / samples as f32;
                [x, profile(x) * smooth((6. - dy.abs()) / 3.), -(y as f32 + dy)]
            };
            for dy in -6..6 {
                let t = dy as f32;
                let [a, b, c, d] = [point(i, t), point(i + 1, t), point(i + 1, t + 1.), point(i, t + 1.)];
                mesh.face([a, b, c]);
                mesh.face([a, c, d]);
            }
        }
    }
    let rest = Mesh::flat(&flat);
    mesh.positions.extend(rest.positions);
    mesh.normals.extend(rest.normals);
    mesh
}

#[test]
fn profiles_return_to_grade() {
    for x in [310., 350., 510., 700., 710.] {
        assert_eq!(jumps(x), 0.);
    }
    assert_eq!(jumps(635.), 3.);
    assert_eq!(ribs(420.), 0.);
    assert_eq!(ribs(580.), 0.);
    assert!(ribs(500.5) > 0.024);
}

// Visual only. Leave the grip of the underlying material unchanged.
pub fn paint() -> Mesh {
    let mut mesh = Mesh::default();
    let mut quad = |[a, b, c, d]: [[f32; 2]; 4]| {
        for face in [[a, b, c], [a, c, d]] {
            mesh.face(face.map(|[x, y]| [x, 0.015, -y]));
        }
    };
    for centre in [130., 340.] {
        for r in [30., 60.] {
            for i in 0..240 {
                if r == 60. && i % 8 >= 5 {
                    continue;
                }
                let p = |i: i32, r: f32| {
                    let a = std::f32::consts::TAU * i as f32 / 240.;
                    [140. + r * a.cos(), centre + r * a.sin()]
                };
                quad([p(i, r), p(i, r + 0.35), p(i + 1, r + 0.35), p(i + 1, r)]);
            }
        }
    }
    for y in [559., 603.] {
        for x in (100..=900).step_by(50) {
            let t = x as f32;
            let half = if matches!(x, 100 | 600 | 800) { 8.5 } else { 2. };
            quad([[t, y - half], [t + 0.55, y - half], [t + 0.55, y + half], [t, y + half]]);
        }
    }
    mesh
}
