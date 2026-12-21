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
