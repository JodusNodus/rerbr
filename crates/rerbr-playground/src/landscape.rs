//! Low-detail woodland for checking scale and sight lines. The quarry
//! landform continues under the forest beyond the edge of the site.
use super::Mesh;

fn margin(x: f32, y: f32) -> f32 {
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

fn random(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / 16777216.
}

fn pine(mesh: &mut Mesh, x: f32, y: f32, h: f32) {
    let base = height(x, y);
    for (bottom, top, r) in [(-0.15, 0.68, 0.23), (0.29, 1., 0.17)] {
        let ring = |i: i32| {
            let angle = i as f32 * std::f32::consts::TAU / 7. + x;
            [x + h * r * angle.cos(), base + bottom * h, -y + h * r * angle.sin()]
        };
        for i in 0..7 {
            mesh.face([ring(i), [x, base + top * h, -y], ring(i + 1)]);
        }
    }
}

// A narrow trunk and a slightly leaning, faceted crown.
fn broadleaf(mesh: &mut Mesh, x: f32, y: f32, h: f32) {
    let base = height(x, y);
    let point = |i: i32, r: f32, t: f32| {
        let a = i as f32 * std::f32::consts::TAU / 7. + x;
        let radius = h * r * (1. + 0.13 * (3. * a).sin());
        [x + radius * a.cos() + t * h * 0.07, base + h * t, -y + radius * a.sin()]
    };
    for ((r, t), (s, u)) in [
        ((0.035, -0.1), (0.025, 0.42)),
        ((0.025, 0.42), (0.29, 0.52)),
        ((0.29, 0.52), (0.26, 0.79)),
        ((0.26, 0.79), (0.09, 0.98)),
        ((0.09, 0.98), (0., 1.)),
    ] {
        for i in 0..7 {
            let [a, b, c, d] = [point(i, r, t), point(i, s, u), point(i + 1, s, u), point(i + 1, r, t)];
            mesh.face([a, b, c]);
            mesh.face([a, c, d]);
        }
    }
}

pub fn basin(ground: &mut Mesh, mut forest: Option<&mut super::trees::Forest>) -> [Mesh; 3] {
    let mut trees = [Mesh::default(), Mesh::default(), Mesh::default()];
    let mut seed = 451;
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
            let tx = x + 10. * random(&mut seed);
            let ty = y + 10. * random(&mut seed);
            let folds = |scale, salt| super::terrain::field(tx as f64, ty as f64, scale, salt) as f32;
            let stand = 1.7 * folds(64., 23) + folds(25., 24);
            let distance = margin(tx, ty);
            // Vary the forest edge without letting crowns cover the test lanes.
            let setback = (15. - 6. * stand + 5. * folds(18., 25)).max(5.);
            if distance > setback && random(&mut seed) < 0.8 + 0.31 * stand {
                let colour = (random(&mut seed) * 3.) as usize;
                let maturity = super::terrain::ease(((distance - setback) / 22.) as f64) as f32;
                let h = (10. + 14. * random(&mut seed)) * (0.46 + 0.54 * maturity);
                let broad = folds(53., 26) + if colour == 1 { 0.48 } else { -0.26 } > distance / 350.;
                if let Some(forest) = &mut forest {
                    // Anchor to the actual triangle of the 10 m terrain grid.
                    let (u, v) = ((tx - x) / 10., (ty - y) / 10.);
                    let base =
                        a[1] * (1. - u.max(v)) + c[1] * u.min(v) + b[1] * (u - v).max(0.) + d[1] * (v - u).max(0.);
                    forest.place([tx, base, -ty], if broad { h * 0.83 } else { h }, broad);
                    // A younger companion on the opposite half of the same tile.
                    if (stand > 0. || maturity < 0.85) && (u - 0.5).hypot(v - 0.5) > 0.23 {
                        let other =
                            a[1] * u.min(v) + c[1] * (1. - u.max(v)) + b[1] * (v - u).max(0.) + d[1] * (u - v).max(0.);
                        let pos = [x + 10. * (1. - u), other, -y - 10. * (1. - v)];
                        if maturity < 0.85 {
                            forest.sapling(pos, 1.8 + 2.4 * maturity, seed as u64);
                        } else {
                            forest.place(pos, h * 0.69, broad);
                        }
                    }
                } else if broad {
                    broadleaf(&mut trees[colour], tx, ty, h * 0.83);
                } else {
                    pine(&mut trees[colour], tx, ty, h);
                }
            }
        }
    }
    trees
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
