//! Remains of the pit along the outside of selected bends. Like the
//! chevrons these are visual scenery, rooted on the triangulated verge.
use super::{banks::hash, terrain::field, verges::Ground, Mesh, M};

type Vertex = [f32; 3];

fn quad(mesh: &mut Mesh, [a, b, c, d]: [Vertex; 4]) {
    mesh.face([a, b, c]);
    mesh.face([a, c, d]);
}

// Road grime, rain streaks and a chipped diagonal band of old safety paint.
pub fn concrete() -> Vec<u8> {
    let mut tile = Vec::with_capacity(512 * 128 * 4);
    for j in 0..128 {
        for i in 0..512 {
            let (x, y) = (i as f64, j as f64);
            let grit = hash(i, j, 212);
            let stain = field(x, y, 28., 213) + 0.6 * field(x, y * 0.12, 5., 214);
            let band = (x + 0.64 * y) % 512.;
            let rgb = if (106.0..161.).contains(&band) && grit + 0.4 * field(x, y, 4., 215) > 0.16 {
                [208., 158., 57.]
            } else {
                [156., 151., 136.]
            };
            let gain = 0.83 + 0.31 * grit + 0.14 * stain - 0.42 * (y / 128.).powi(3);
            tile.extend(rgb.map(|c| (c * gain) as u8));
            tile.push(255);
        }
    }
    tile
}

fn block(mesh: &mut Mesh, terrain: &Ground, x: f32, y: f32, dx: f32, dy: f32) {
    let at = |s: f32| terrain.at(x + s * dx, -y - s * dy).expect("block on verge");
    let (a, b) = (at(-1.6), at(1.6));
    let point = |s: f32, [d, h]: [f32; 2]| {
        [x + s * dx + d * dy, (a + b) * 0.5 + s * (b - a) / 3.2 + h * M, -y - s * dy + d * dx]
    };
    let section = [
        [-0.37, -0.24],
        [-0.37, 0.17],
        [-0.16, 0.43],
        [-0.11, 0.91],
        [0.11, 0.91],
        [0.16, 0.43],
        [0.37, 0.17],
        [0.37, -0.24],
    ];
    for pair in section.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        quad(mesh, [point(-1.6, p), point(-1.6, q), point(1.6, q), point(1.6, p)]);
        let uv = |u, h| [u, (0.94 - h) * 0.83];
        let (l, r, t, b) = (0.01, 0.99, p[1], q[1]);
        mesh.uvs.extend([uv(l, t), uv(l, b), uv(r, b), uv(l, t), uv(r, b), uv(r, t)]);
    }
    for s in [-1.6, 1.6] {
        for i in 0..3 {
            let mut corners = [section[i], section[i + 1], section[6 - i], section[7 - i]];
            if s > 0. {
                corners.reverse();
            }
            quad(mesh, corners.map(|p| point(s, p)));
            mesh.uvs.extend([0, 1, 2, 0, 2, 3].map(|j| [0.6 + corners[j][0] * 0.26, (0.94 - corners[j][1]) * 0.83]));
        }
    }
}

pub(super) fn tyre(mesh: &mut Mesh, [x, h, z]: Vertex) {
    let profile = [[0.19, 0.], [0.32, 0.], [0.36, 0.04], [0.36, 0.18], [0.32, 0.22], [0.19, 0.22], [0.19, 0.]];
    let at = |i: usize, [r, t]: [f32; 2]| {
        let theta = i as f32 * std::f32::consts::TAU / 20.;
        [x + r * M * theta.cos(), h + t * M, z + r * M * theta.sin()]
    };
    for i in 0..20 {
        for pair in profile.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            quad(mesh, [at(i, p), at(i, q), at(i + 1, q), at(i + 1, p)]);
        }
    }
}

// Square steel tube in the vertical plane of the open gate.
fn rail(mesh: &mut Mesh, z: f32, [x, h]: [f32; 2], [u, v]: [f32; 2], r: f32) {
    let r = r * M;
    let angle = (v - h).atan2(u - x);
    let loop_at =
        |x, h| [[-r, -r], [r, -r], [r, r], [-r, r]].map(|[a, b]| [x - a * angle.sin(), h + a * angle.cos(), z + b]);
    let (a, b) = (loop_at(x, h), loop_at(u, v));
    quad(mesh, [a[3], a[2], a[1], a[0]]);
    quad(mesh, b);
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad(mesh, [a[i], a[j], b[j], b[i]]);
    }
}

pub fn draw(grass: &Mesh) -> [Mesh; 5] {
    let terrain = Ground::new(grass);
    let [mut cement, mut rubber, mut chalk, mut iron, mut yellow] = std::array::from_fn(|_| Mesh::default());
    for (x, y, dx, dy) in [
        (317.9, 59.3, 0.43, -0.90),
        (319.5, 56.2, 0.48, -0.88),
        (328., 44.2, 0.68, -0.73),
        (723.4, 339.7, -0.53, -0.85),
        (721.7, 336.5, -0.43, -0.90),
        (719., 317.8, 0.2, -0.98),
    ] {
        block(&mut cement, &terrain, x, y, dx, dy);
    }
    for (x, y, count) in
        [(316.8, 61.5, 4), (316.35, 62.7, 3), (321., 54., 3), (724.9, 341.8, 4), (725.7, 342.7, 2), (719., 315.3, 3)]
    {
        let h = terrain.at(x, -y).expect("tyres on verge");
        for i in 0..count {
            let mesh = if i == 2 && count == 4 { &mut chalk } else { &mut rubber };
            tyre(mesh, [x + 0.05 * (i as f32).sin(), h + M * (-0.055 + 0.22 * i as f32), -y]);
        }
    }
    let z = -118.;
    let h = terrain.at(650., z).expect("gate on verge").max(terrain.at(656., z).unwrap());
    for x in [650., 656.] {
        rail(&mut iron, z, [x, terrain.at(x, z).unwrap() - 0.15], [x, h + M * 1.48], 0.095);
        rail(&mut yellow, z, [x, h + M * 1.31], [x, h + M * 1.5], 0.1);
    }
    for t in [0.46, 1.29] {
        rail(&mut yellow, z, [650.08, h + t * M], [655.92, h + t * M], 0.049);
    }
    for x in [650.25, 653., 655.75] {
        rail(&mut iron, z, [x, h + M * 0.49], [x, h + M * 1.26], 0.038);
    }
    rail(&mut yellow, z, [650.25, h + M * 0.5], [655.75, h + M * 1.25], 0.034);
    [cement, rubber, chalk, iron, yellow]
}

#[test]
fn landmarks_are_set_back_from_the_road() {
    use geo::{Buffer, Contains, Point};
    let plan = super::plan::build();
    let safe = plan.grass.buffer(-0.75 * super::UNITS_PER_METRE);
    for mesh in draw(&Mesh::flat(&plan.grass)) {
        assert!(mesh.uvs.is_empty() || mesh.uvs.len() == mesh.positions.len());
        for [x, _, z] in mesh.positions {
            assert!(safe.contains(&Point::new(x as f64, -z as f64)), "prop at {x},{z}");
        }
    }
}
