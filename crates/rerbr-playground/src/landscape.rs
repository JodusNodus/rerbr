//! Terrain around the compound. The quarry
//! landform continues under the forest beyond the edge of the site.
use super::Mesh;

pub(super) fn margin(x: f32, y: f32) -> f32 {
    (x - x.clamp(0., 1000.)).hypot(y - y.clamp(0., 650.))
}

fn height(x: f32, y: f32) -> f32 {
    let d = margin(x, y);
    let wave = |x_scale: f32, y_scale: f32| (x / x_scale + y / y_scale).sin();
    let folds = |scale, salt| super::terrain::field(x as f64, y as f64, scale, salt) as f32;
    let ridge = 13. * folds(77., 21)
        + 5. * folds(32., 22)
        + 85.
        + 32. * wave(123., -142.)
        + 18. * wave(64., 83.)
        + 6. * wave(28., -37.);
    let t = (d / (235. + 45. * wave(107., 70.))).min(1.);
    ridge * t * t * (3. - 2. * t) + super::terrain::land(x as f64, y as f64) as f32
}

pub fn basin(ground: &mut Mesh) {
    for i in -30..130 {
        for j in -30..95 {
            if (0..100).contains(&i) && (0..65).contains(&j) {
                continue;
            }
            let x = (i * 10) as f32;
            let y = (j * 10) as f32;
            let p = |x, y| [x, height(x, y), -y];
            let [a, b, c, d] = [p(x, y), p(x + 10., y), p(x + 10., y + 10.), p(x, y + 10.)];
            ground.face([a, b, c]);
            ground.face([a, c, d]);
        }
    }
}

#[test]
fn flat_floor_and_uneven_skyline() {
    for x in 0..=1000 {
        if x <= 610 {
            assert_eq!(height(x as f32, 0.), 0.);
        }
        assert_eq!(height(x as f32, 650.), 0.);
    }
    assert!(height(-250., 200.) > 20.);
    assert_ne!(height(150., -250.), height(450., -250.));
}

// Continue every boundary vertex into a folded, non-colliding vista. A
// clockwise walk around the basin shares corners and exactly matches its
// ten-unit grid. Sample more sparsely across the distant valley floors.
const STEPS: [f32; 15] = [0., 45., 110., 195., 290., 400., 530., 680., 855., 1050., 1250., 1480., 1740., 2040., 2400.];
const EXTENT: f32 = 3250.;

fn vista_point(i: usize, depth: f32) -> [f32; 3] {
    let (a, b) = match i % 570 {
        n @ 0..160 => (n as f32 * 10. - 800., -625.),
        n @ 160..285 => (800., (n - 160) as f32 * 10. - 625.),
        n @ 285..445 => (800. - (n - 285) as f32 * 10., 625.),
        n => (-800., 625. - (n - 445) as f32 * 10.),
    };
    let x = 500. + a;
    let y = 325. + b;
    if depth == 0. {
        return [x, height(x, y), -y];
    }
    let r = a.hypot(b);
    let u = x + depth * a / r;
    let v = y + depth * b / r;
    let fold = |scale, salt| super::terrain::field(u as f64, v as f64, scale, salt) as f32;
    let d = depth + 140. * fold(420., 805);
    let swell = |centre: f32, width: f32| (-((d - centre) / width).powi(2)).exp();
    let ridge = 55.
        + 0.065 * depth
        + 84. * swell(520., 290.)
        + 198. * swell(1580., 520.)
        + 73. * fold(375., 806)
        + 23. * fold(118., 807)
        + 7. * fold(36., 808)
        + 3. * fold(13., 809);
    let t = (depth / 195.).min(1.);
    [u, height(x, y) * (1. - t) + ridge * t, -v]
}

// Follow the radial edges of the actual triangles. Stagger the trees
// across each slope so the rows of the mesh do not show through the woods.
pub(super) fn stands(mut add: impl FnMut([[f32; 3]; 5], usize, f64, bool)) {
    for (row, pair) in STEPS.windows(2).enumerate() {
        for i in (0..568).step_by(2) {
            let r = |salt| super::banks::hash(i as i64, row as i64, salt);
            let [x, h, z] = vista_point(i + 2, pair[0]);
            let crest = row > 0 && h >= vista_point(i + 2, STEPS[row - 1])[1] && h >= vista_point(i + 2, pair[1])[1];
            let grove = super::terrain::field(x as f64, z as f64, 165., 850);
            if grove + r(851) < if crest { 0.05 } else { 0.51 } {
                continue;
            }
            let offset = if crest && i % 4 == 0 { 0.02 } else { 0.07 + 0.78 * r(852) };
            let roots = std::array::from_fn(|j| {
                let a = vista_point(i + j, pair[0]);
                let b = vista_point(i + j, pair[1]);
                let mix = (offset + 0.12 * r(861 + j as u64)) as f32;
                std::array::from_fn(|axis| a[axis] + mix * (b[axis] - a[axis]))
            });
            let kind = if r(855) < 0.42 {
                0
            } else if r(856) < 0.66 {
                1
            } else if r(857) < 0.5 {
                2
            } else {
                3
            };
            add(roots, kind, 9. + 7. * r(853), r(854) < 0.5);
        }
    }
}

pub fn vista() -> Mesh {
    let mut m = Mesh::default();
    for pair in STEPS.windows(2) {
        for i in 0..570 {
            let [a, b] = [i, i + 1].map(|j| vista_point(j, pair[0]));
            let [d, c] = [i, i + 1].map(|j| vista_point(j, pair[1]));
            m.face([a, d, c]);
            m.face([a, c, b]);
        }
    }
    super::banks::smooth(&mut m);
    m.uvs = m
        .positions
        .iter()
        .map(|[x, _, z]| [0.5 + (x - 500.) / (2. * EXTENT), 0.5 + (-z - 325.) / (2. * EXTENT)])
        .collect();
    m
}

// One world-space map for both ranges. Keep the higher spruce stands
// dark, with more open pasture on the shoulders and cooler distant woods.
pub fn vista_map() -> Vec<u8> {
    let mut pixels = Vec::with_capacity(1024 * 1024 * 4);
    for j in 0..1024 {
        for i in 0..1024 {
            let x = (i as f32 - 511.5) * EXTENT / 512.;
            let y = (j as f32 - 511.5) * EXTENT / 512.;
            let noise = |scale, salt| super::terrain::field(x as f64, y as f64, scale, salt) as f32;
            let pasture = (0.5 + 4. * (noise(193., 820) + 0.21 * noise(58., 821) - 0.37)).clamp(0., 1.);
            let fir = (0.5 + 1.6 * noise(94., 822)).clamp(0., 1.);
            let light = 1. + 0.12 * noise(33., 823) + 0.34 * noise(7., 824);
            let haze = ((x.hypot(y) - 800.) / 2600.).clamp(0., 0.74);
            for (wood, meadow, sky) in
                [(84. - 31. * fir, 103., 99.), (73. - 10. * fir, 103., 112.), (59. - 4. * fir, 74., 127.)]
            {
                let colour = (wood + (meadow - wood) * pasture) * light;
                pixels.push((colour + (sky - colour) * haze) as u8);
            }
            pixels.push(255);
        }
    }
    pixels
}

#[test]
fn vista_meets_basin_and_fits_one_object() {
    let m = vista();
    assert!(m.positions.len() < 60_000);
    assert!(m.normals.iter().all(|n| n[1] > 0.));
    assert!(m.uvs.iter().flatten().all(|t| (0. ..=1.).contains(t)));
    let mut basin_mesh = Mesh::default();
    basin(&mut basin_mesh);
    let vertices: std::collections::HashSet<_> = basin_mesh.positions.iter().map(|p| p.map(f32::to_bits)).collect();
    for i in 0..570 {
        assert!(vertices.contains(&vista_point(i, 0.).map(f32::to_bits)));
    }
}
