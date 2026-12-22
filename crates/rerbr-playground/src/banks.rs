//! Quarry bank dressing. The position hash and irregular icosahedra
//! follow rbr-track-maker's bankprops (a8e4a2972). All props are visual.
use super::Mesh;
use geo::{BooleanOps, Buffer, Contains, MultiPolygon, Point};
use std::collections::HashMap;

// Average the adjoining grass normals only. Keep the hard edge between
// the verge and the gravel and leave the underlying triangles alone.
pub fn smooth(grass: &mut Mesh) {
    let mut sums = HashMap::new();
    for (&p, n) in grass.positions.iter().zip(&grass.normals) {
        let sum = sums.entry(p.map(f32::to_bits)).or_insert([0_f32; 3]);
        for i in 0..3 {
            sum[i] += n[i];
        }
    }
    for (&p, n) in grass.positions.iter().zip(&mut grass.normals) {
        let sum = sums[&p.map(f32::to_bits)];
        let length = sum[0].hypot(sum[1]).hypot(sum[2]);
        if length > 0. {
            *n = sum.map(|v| v / length);
        }
    }
}

pub(super) fn hash(i: i64, j: i64, salt: u64) -> f64 {
    let mut z = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ salt.wrapping_mul(0x1656_67B1_9E37_79F9);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

fn clump(mesh: &mut Mesh, [x, h, z]: [f32; 3], radius: f32, squash: f32, seed: u64) {
    let phi = (1. + 5f32.sqrt()) / 2.;
    let base: [[f32; 3]; 12] = [
        [-1., phi, 0.],
        [1., phi, 0.],
        [-1., -phi, 0.],
        [1., -phi, 0.],
        [0., -1., phi],
        [0., 1., phi],
        [0., -1., -phi],
        [0., 1., -phi],
        [phi, 0., -1.],
        [phi, 0., 1.],
        [-phi, 0., -1.],
        [-phi, 0., 1.],
    ];
    const FACES: [[usize; 3]; 20] = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    let points: [_; 12] = std::array::from_fn(|i| {
        let [a, b, c] = base[i];
        let r = radius * (0.72 + 0.5 * hash(i as i64, 0, seed) as f32) / (1. + phi * phi).sqrt();
        [x + a * r, h + b * r * squash, z + c * r]
    });
    for face in FACES {
        mesh.face(face.map(|i| points[i]));
    }
}

// Fractured shelves run across the slope. Sink the lower ring into the
// bank, leaving a broken downhill face and a gently tilted top.
fn shelf(mesh: &mut Mesh, [x, h, z]: [f32; 3], normal: [f32; 3], size: f32, seed: u64) {
    let r = |i, salt| hash(i, salt, seed) as f32;
    let angle = normal[2].atan2(normal[0]) + (r(0, 0) - 0.5) * 0.42;
    let (sin, cos) = angle.sin_cos();
    let rise = 0.22 + 0.31 * r(0, 1);
    let point = |i: i64, top: bool| {
        let i = i % 8;
        let a = (i as f32 + 0.5 + 0.26 * (r(i, 2) - 0.5)) * std::f32::consts::FRAC_PI_4;
        let down = a.cos() * (0.32 + 0.16 * r(i, 3)) - if top { 0.15 } else { 0. };
        let along = a.sin() * (0.76 + 0.33 * r(i, 4)) * if top { 0.91 } else { 1. };
        let level = if top { rise * (0.55 + 0.35 * r(i, 5)) } else { -0.84 };
        [
            x + size * (down * cos - along * sin),
            h + size * (level - down * 0.31 + along * 0.09),
            z + size * (down * sin + along * cos),
        ]
    };
    for i in 0..8 {
        let [a, b, c, d] = [point(i, false), point(i, true), point(i + 1, true), point(i + 1, false)];
        mesh.face([a, b, c]);
        mesh.face([a, c, d]);
        mesh.face([b, [x, h + size * rise, z], c]);
    }
}

// Use the dominant face plane so the strata stay horizontal on the cuts.
fn rock_uv(p: [f32; 3], n: [f32; 3]) -> [f32; 2] {
    let [x, y, z] = n.map(f32::abs);
    let uv = if y > x.max(z) {
        [p[0], p[2]]
    } else if x > z {
        [p[2], -p[1]]
    } else {
        [p[0], -p[1]]
    };
    uv.map(|v| v / 3.8)
}

fn trunk(bark: &mut Mesh, [x, h, z]: [f32; 3], height: f32) {
    let point = |i: i32, t: f32| {
        let a = i as f32 * std::f32::consts::TAU / 6.;
        let r = height * (0.023 - 0.015 * t);
        [x + r * a.cos(), h + t * height, z + r * a.sin()]
    };
    for i in 0..6 {
        let [a, b, c, d] = [point(i, -0.1), point(i, 0.65), point(i + 1, 0.65), point(i + 1, -0.1)];
        bark.face([a, b, c]);
        bark.face([a, c, d]);
    }
}

fn conifer(pine: &mut Mesh, [x, h, z]: [f32; 3], height: f32, seed: u64) {
    for layer in 0..5 {
        let t = layer as f32 / 5.;
        let point = |i: i64| {
            let a = i as f32 * std::f32::consts::TAU / 9. + t * 3.;
            let noise = hash(i % 9, layer, seed) as f32;
            let r = height * (0.22 - 0.16 * t) * (0.65 + 0.6 * noise);
            [x + r * a.cos(), h + height * (0.2 + 0.68 * t - 0.09 * noise), z + r * a.sin()]
        };
        let tip = [x, h + height * (0.54 + 0.575 * t), z];
        for i in 0..9 {
            pine.face([point(i), tip, point(i + 1)]);
        }
    }
}

// Sample the surface by projected area. The west has 20 m tiles, the
// quarry 2 m and the jump shoulders 1 m. All three get the same density.
fn sites(tri: &[[f32; 3]]) -> impl Iterator<Item = [f32; 3]> {
    let (a, b, c) = (tri[0], tri[1], tri[2]);
    let area = ((b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2])).abs() * 0.5;
    let seed =
        move |salt| hash(((a[0] + b[0] + c[0]) * 100.) as i64, ((a[2] + b[2] + c[2]) * 100.) as i64, salt) as f32;
    let count = (area / 5. + seed(40)) as u64;
    (0..count).map(move |i| {
        let r = seed(41 + 2 * i).sqrt();
        let t = seed(42 + 2 * i);
        [0, 1, 2].map(|j| a[j] * (1. - r) + r * (b[j] * (1. - t) + c[j] * t))
    })
}

fn outcrops(stone: &mut Mesh, ground: &Mesh, verge: &MultiPolygon) {
    for (tri, normals) in ground.positions.chunks_exact(3).zip(ground.normals.chunks_exact(3)) {
        let centre = |v: &[[f32; 3]]| [0, 1, 2].map(|i| (v[0][i] + v[1][i] + v[2][i]) / 3.);
        let [x, h, z] = centre(tri);
        if !(610. ..1000.).contains(&x) || !(-450. ..0.).contains(&z) {
            continue;
        }
        let n = centre(normals);
        let slope = n[0].hypot(n[2]);
        if slope < 0.26 {
            continue;
        }
        let at = Point::new(x as f64, -z as f64);
        let exposure = super::terrain::field(at.x(), at.y(), 12., 146) as f32;
        let rand = |salt| hash((x * 100.) as i64, (z * 100.) as i64, salt) as f32;
        if rand(147) >= 0.3 + 0.65 * exposure + (slope - 0.45) || !verge.contains(&at) {
            continue;
        }
        let seed = (rand(149) * 1e7) as u64;
        if slope >= 0.44 {
            shelf(stone, [x, h, z], n, 0.58 + 1.57 * rand(148), seed);
        } else {
            // Smaller loose fragments on the gentler foot of a cut.
            clump(stone, [x, h, z], 0.12 + 0.39 * rand(148), 0.54, seed);
        }
    }
}

// Short, staggered groups of narrow spruces on the fast approaches.
// Roots stay at least 4 m off the surface. Keep the wide gaps between
// groups for views across the median, especially beside the brake boards.
fn straight_grove(x: f32, y: f32) -> bool {
    if !(115. ..800.).contains(&x) {
        return false;
    }
    let distance = (y - 559.).abs().min((y - 603.).abs());
    let beside_strip = (12. ..18.).contains(&distance);
    let approach = (280. ..550.).contains(&x) && (452. ..457.).contains(&y);
    if !beside_strip && !approach {
        return false;
    }
    let band = (y / 22.).floor() as i64;
    let station = x + 37. * hash(band, 0, 703) as f32;
    let cell = (station / 78.).floor() as i64;
    station % 78. < 18. + 33. * hash(cell, band, 704) as f32
}

pub fn plant(
    plan: &super::plan::Plan,
    ground: &Mesh,
    mut forest: Option<&mut super::trees::Forest>,
    mut deciduous: Option<&mut super::woodland::Woodland>,
    props: bool,
    floor: &mut super::surface::Floor,
) -> [Mesh; 5] {
    let [mut stone, mut scrub, mut leaf, mut bark, mut pine] = std::array::from_fn(|_| Mesh::default());
    // The grass polygon stops at the plan boundary, but the terrain
    // continues into the hills. Measure setbacks from the roads themselves.
    let roads = plan.tarmac.union(&plan.gravel);
    let edge = roads.buffer(2.);
    let verge = roads.buffer(5.);
    let woodland = roads.buffer(12.);
    let roadside = deciduous.as_ref().map(|_| roads.buffer(26.));
    let mut occupied = std::collections::HashSet::new();
    outcrops(&mut stone, ground, &plan.grass.buffer(-5.));
    for [x, h, z] in ground.positions.chunks_exact(3).flat_map(sites) {
        if super::service::clearing(x, -z) || (props && super::props::clearing(x, -z)) {
            continue;
        }
        let rand = |salt| hash((x * 100.) as i64, (z * 100.) as i64, salt) as f32;
        let p = Point::new(x as f64, -z as f64);
        let seed = (rand(2) * 1e7) as u64;
        let field = |scale, salt| super::terrain::field(x as f64, -z as f64, scale, salt) as f32;
        let patch = field(24., 11) + 0.62 * field(8., 12) + 0.32 * field(3., 13);
        let grove = field(42., 14) + 0.48 * patch;
        // The same noise fields span both meshes. Thin out the understorey
        // and favour taller conifers gradually on the distant slopes.
        let distance = super::landscape::margin(x, -z);
        let hills = super::terrain::ease(distance as f64 / 125.) as f32;
        let density = (0.14 + 0.29 * grove) * (1. - hills) + (0.068 + 0.055 * grove) * hills;
        let size = rand(3);
        // Keep the distance boards visible even looking down the strips.
        let braking = (480. ..850.).contains(&x) && (-618. ..-544.).contains(&z);
        // Leave a clear side view across the big jump and landing.
        let landing = (560. ..720.).contains(&x) && (-510. ..-475.).contains(&z);
        let close = straight_grove(x, -z);
        let grow = if close {
            rand(4) < 0.19 + 0.12 * grove && !verge.contains(&p)
        } else {
            !braking && rand(4) < density && !woodland.contains(&p)
        };
        if grow && !landing && occupied.insert(((x / 4.).floor() as i32, (-z / 4.).floor() as i32)) {
            let broad = !close && rand(5) < 0.46 + 0.37 * field(36., 150) - 0.26 * hills;
            let height = (if broad { 6. + size * 8. } else { 8. + size * 10. }) * (1. + 0.32 * hills);
            let height = if close { 6. + size * 4. } else { height };
            floor.tree(x, z, height, broad);
            if broad {
                if let (Some(trees), Some(band)) = (&mut deciduous, &roadside) {
                    trees.place([x, h, z], height, band.contains(&p));
                    continue;
                }
            }
            if forest.as_mut().is_some_and(|trees| trees.place([x, h, z], height, broad)) {
                continue;
            }
            if !broad {
                let height = 6. + size * 9.;
                trunk(&mut bark, [x, h, z], height);
                conifer(&mut pine, [x, h, z], height, seed);
            } else {
                let height = 4. + size * 6.;
                trunk(&mut bark, [x, h, z], height);
                clump(&mut scrub, [x, h + height * 0.64, z], height * 0.29, 1.1, seed);
                for i in 0..4 {
                    let a = x + i as f32 * 2.4;
                    let r = height * 0.16;
                    let centre = [x + r * a.cos(), h + height * (0.6 + i as f32 * 0.07), z + r * a.sin()];
                    let colour = if i == 3 { &mut leaf } else { &mut scrub };
                    clump(colour, centre, height * 0.2, 1.1, seed + i + 1);
                }
            }
            continue;
        }
        if rand(152) < hills {
            continue;
        }
        if rand(7) < 0.31 + 0.42 * patch
            && !edge.contains(&p)
            && forest.as_mut().is_some_and(|trees| {
                let tall = (!braking || (-586. ..-576.).contains(&z)) && !landing && !verge.contains(&p);
                let height = if tall { 0.7 + size * 1.65 } else { 0.25 + size * 0.36 };
                trees.shrub([x, h, z], height, seed)
            })
        {
            continue;
        }
        if braking || landing || rand(1) > 0.14 + 0.18 * grove || verge.contains(&p) {
            continue;
        } else if rand(6) < 0.16 {
            let r = 0.18 + size * 0.72;
            clump(&mut stone, [x, h + r * 0.12, z], r, 0.65, seed);
        } else {
            if forest.as_mut().is_some_and(|trees| trees.sapling([x, h, z], 1.15 + size * 2.85, seed)) {
                continue;
            }
            let r = 0.32 + size * 0.95;
            clump(&mut scrub, [x, h + r * 0.24, z], r, 0.95, seed);
            clump(&mut leaf, [x + r * 0.37, h + r * 0.56, z - r * 0.23], r * 0.72, 0.83, seed + 1);
        }
    }
    stone.uvs = stone.positions.iter().zip(&stone.normals).map(|(&p, &n)| rock_uv(p, n)).collect();
    [stone, scrub, leaf, bark, pine]
}

#[test]
fn shading_preserves_positions_and_shares_normals() {
    let mut grass = Mesh::default();
    grass.face([[0., 0., 0.], [1., 0., 0.], [0., 0., -1.]]);
    grass.face([[1., 0., 0.], [1., 1., -1.], [0., 0., -1.]]);
    let original = grass.positions.clone();
    smooth(&mut grass);
    assert_eq!(grass.positions, original);
    assert_eq!(grass.normals[1], grass.normals[3]);
    assert_eq!(grass.normals[2], grass.normals[5]);
    assert_ne!(grass.normals[0], grass.normals[1]);
}

#[test]
fn planting_scales_with_area_and_follows_the_bank() {
    // One 200 square metre face and a quarter-sized one on h = x/2 - z.
    for (length, count) in [(20., 40), (10., 10)] {
        let face = [[0., 0., 0.], [length, length * 0.5, 0.], [0., length, -length]];
        let points = sites(&face).collect::<Vec<_>>();
        assert_eq!(points.len(), count);
        assert!(sites(&face).eq(points.iter().copied()));
        for [x, h, z] in points {
            assert!(x >= 0. && z <= 0. && x - z <= length);
            assert!((h - x * 0.5 + z).abs() < 0.00001);
        }
    }
}

#[test]
fn dressing_stays_on_grass_clear_of_roads() {
    let plan = super::plan::build();
    // Sample the layout without rebuilding the quarry for this check.
    let mut ground = Mesh::default();
    for x in (-12..1012).step_by(6) {
        for y in (-12..662).step_by(6) {
            let (x, z) = (x as f32, -(y as f32));
            ground.face([[x, 0., z], [x + 2., 0., z], [x, 0., z - 2.]]);
        }
    }
    let [stone, scrub, leaf, bark, pine] =
        plant(&plan, &ground, None, None, false, &mut super::surface::Floor::default());
    for (west, south) in [(true, false), (false, false), (true, true), (false, true)] {
        assert!(bark.positions.iter().any(|&[x, _, z]| (x < 610.) == west && (z < -450.) == south));
    }
    // Every former boundary must have trunks on both sides within 8 m.
    // Count each trunk once using the midpoint of opposite base vertices.
    let mut counts = [[0; 2]; 4];
    for trunk in bark.positions.chunks_exact(36) {
        let x = (trunk[0][0] + trunk[18][0]) * 0.5;
        let y = -(trunk[0][2] + trunk[18][2]) * 0.5;
        for (pair, d) in counts.iter_mut().zip([x, 1000. - x, y, 650. - y]) {
            if d.abs() < 12. {
                pair[usize::from(d > 0.)] += 1;
            }
        }
    }
    assert!(counts.iter().flatten().all(|n| *n >= 5), "{counts:?}");
    let keep_clear = plan.tarmac.union(&plan.gravel).buffer(1.);
    for mesh in [pine, stone, scrub, leaf, bark] {
        assert!(!mesh.positions.is_empty());
        for [x, _, z] in mesh.positions {
            assert!(!keep_clear.contains(&Point::new(x as f64, -z as f64)), "prop at {x}, {z}");
        }
    }
}

#[test]
fn outcrops_follow_the_cut_and_leave_the_road_and_lane_corridor_clear() {
    let plan = super::plan::build();
    let (mut grass, _) = plan.quarry.meshes(&plan.grass, &plan.gravel, &plan.tarmac).unwrap();
    smooth(&mut grass);
    let mut stone = Mesh::default();
    outcrops(&mut stone, &grass, &plan.grass.buffer(-5.));
    assert!(!stone.positions.is_empty());
    let clear = plan.grass.buffer(-2.);
    for (&p, &n) in stone.positions.iter().zip(&stone.normals) {
        assert!(p[2] > -450.);
        assert!(clear.contains(&Point::new(p[0] as f64, -p[2] as f64)));
        assert!(rock_uv(p, n).into_iter().all(f32::is_finite));
    }
}

#[test]
fn shelves_have_upward_caps_and_a_buried_base() {
    let mut mesh = Mesh::default();
    shelf(&mut mesh, [0.; 3], [0.6, 0.8, 0.], 2., 12);
    assert_eq!(mesh.positions.len(), 8 * 9);
    for (p, n) in mesh.positions.chunks_exact(9).zip(mesh.normals.chunks_exact(9)) {
        assert!(p[0][1] < 0.);
        assert!(n[6][1] > 0.);
    }
}

#[test]
fn straight_groups_leave_sight_lines_and_runoff() {
    for y in [545., 573., 589., 617.] {
        let n = (115..800).filter(|&x| straight_grove(x as f32, y)).count();
        assert!((120..520).contains(&n));
    }
    for x in 0..1000 {
        for y in [470., 515., 559., 603.] {
            for offset in -11..=11 {
                assert!(!straight_grove(x as f32, y + offset as f32));
            }
        }
        assert!(!straight_grove(x as f32, 581.));
    }
}
