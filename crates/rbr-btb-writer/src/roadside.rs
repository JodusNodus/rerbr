//! Bake-only roadside detail. The same field can colour a road photo or
//! supply a translucent strip over an existing pavement. No grip changes.

/// Metres along a repeating stretch and maximum reach in from the verge.
pub const PERIOD: f64 = 40.;
pub const WIDTH: f64 = 1.25;

fn random(x: i64, y: i64, seed: u64) -> f64 {
    let a = (x as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ (y as u64).wrapping_mul(0xd1b54a32d192ed03) ^ seed;
    let b = (a ^ (a >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    let c = (b ^ (b >> 27)).wrapping_mul(0x94d049bb133111eb);
    (c >> 32) as f64 / 4294967296.
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Periodic in u, free across the strip.
fn noise(u: f64, v: f64, n: i64, seed: u64) -> f64 {
    let x = u * n as f64;
    let (a, b) = (x.floor() as i64, v.floor() as i64);
    let mix = |l: f64, r: f64, t: f64| l + (r - l) * smooth(t);
    let row = |j| mix(random(a.rem_euclid(n), j, seed), random((a + 1).rem_euclid(n), j, seed), x - a as f64);
    mix(row(b), row(b + 1), v - b as f64)
}

/// Straight-alpha sRGB over dry asphalt. Distances are metres. Litter is
/// local deciduous cover and repairs permits occasional edge reinstatement.
pub fn edge(along: f64, inward: f64, seed: u64, litter: f64, repairs: bool) -> [u8; 4] {
    if !(0. ..WIDTH).contains(&inward) {
        return [0; 4];
    }
    let u = along.rem_euclid(PERIOD) / PERIOD;
    let d = inward;
    let n = |count, tag| noise(u, d * count as f64 / PERIOD, count, seed ^ tag);
    let drift = n(13, 1);
    let crumbs = n(540, 2);
    let grain = n(1920, 3);
    let reach = 0.035 + 0.29 * drift * drift + 0.10 * n(76, 4) + 0.085 * (crumbs - 0.5);
    let bank = smooth((reach - d + 0.095) / 0.19);
    let stone = grain > 0.76 && crumbs > 0.34;
    let (mut rgb, mut alpha) =
        if stone { ([151., 143., 124.], 0.78 * bank) } else { ([74., 62., 47.], bank * (0.46 + 0.48 * grain)) };
    // Short saw cuts with a dark seal, a slightly skewed lip and chipped edges.
    if repairs {
        let cell = (u * 5.).floor() as i64;
        let r = |tag| random(cell, tag, seed ^ 72);
        let x = (u * 5.).fract() * 8.;
        let end = (x - 4. + (r(1) - 0.5) * 2. + d * (r(2) - 0.5) * 0.45).abs() - (0.64 + 1.4 * r(3));
        let lip = d - (0.45 + 0.59 * r(4)) + (x - 4.) * 0.037;
        let cut = lip.max(end) + 0.068 * (crumbs - 0.5) + 0.039 * (grain - 0.5);
        if r(5) < 0.54 && cut < 0.035 {
            let l = if cut.abs() < 0.022 { 32. } else { 45. + 33. * grain + 10. * n(113, 6) };
            rgb = [l, l, l * 0.96];
            alpha = 0.72 * smooth((0.035 - cut) / 0.026) * smooth(d / 0.1);
        }
    }
    // Individual curled leaves in windrows, with clear stretches between.
    if litter > 0. && d < 0.85 {
        let (x, y) = (u * 400., d * 10.);
        let r = |tag| random(x.floor() as i64, y.floor() as i64, seed ^ tag);
        let density = litter * (0.12 + 0.88 * drift) * smooth((0.85 - d) / 0.65);
        if r(7) < density {
            let a = x.fract() - 0.5 + 0.17 * (r(8) - 0.5);
            let b = y.fract() - 0.5 + 0.17 * (r(9) - 0.5);
            let (s, c) = (r(10) * std::f64::consts::PI).sin_cos();
            let (p, q) = (a * c + b * s, b * c - a * s);
            if p.abs() + 1.44 * q.abs() + 0.1 * grain < 0.34 + 0.2 * r(11) {
                let l = 0.56 + 0.62 * r(12) + 0.23 * q;
                rgb = [151. * l, 91. * l, 42. * l];
                alpha = 0.93;
            }
        }
    }
    [rgb[0] as u8, rgb[1] as u8, rgb[2] as u8, (alpha * 255.) as u8]
}

/// Uneven copper leaves and grey wood in a winter hedge. Preserve the
/// original silhouette, photographed lighting and every alpha value.
pub fn hedge(pixels: &mut [u8], width: usize, seed: u64) {
    let height = pixels.len() / (4 * width);
    let cells = (height * 18 / width).max(3) as f64;
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        if p[3] == 0 {
            continue;
        }
        let u = (i % width) as f64 / width as f64;
        let v = (i / width) as f64 / height as f64;
        let wood = smooth((noise(u, v * cells, 18, seed) + 0.34 * noise(u, v * cells * 4., 72, seed ^ 23) - 0.55) * 3.);
        let l =
            (0.30 * p[0] as f64 + 0.59 * p[1] as f64 + 0.11 * p[2] as f64) * (1. - 0.28 * smooth((v - 0.58) / 0.42));
        for (c, target) in p[..3].iter_mut().zip([1.37 - 0.49 * wood, 0.87 - 0.09 * wood, 0.49 + 0.17 * wood]) {
            *c = (0.42 * *c as f64 + 0.58 * l * target) as u8;
        }
    }
}

#[test]
fn edge_tiles_and_the_open_road_stays_clean() {
    for i in 0..400 {
        let x = i as f64 / 16.;
        assert_eq!(edge(x, 0.12, 5, 0.8, true), edge(x - PERIOD, 0.12, 5, 0.8, true));
        assert_eq!(edge(x, WIDTH, 5, 1., true)[3], 0);
        assert_eq!(edge(x, 0.95, 5, 0., false)[3], 0);
    }
}

#[test]
fn canopy_and_repair_masks_are_independent() {
    let strip =
        |litter, repairs| (0..2000).map(|i| edge(i as f64 * 0.02, 0.22, 5, litter, repairs)).collect::<Vec<_>>();
    let bare = strip(0., false);
    assert_ne!(bare, strip(1., false));
    assert_ne!(bare, strip(0., true));
    let mut leaves = [125, 96, 59, 255, 90, 81, 65, 0].repeat(64);
    hedge(&mut leaves, 16, 2);
    assert!(leaves.chunks_exact(8).all(|p| p[3] == 255 && p[4..] == [90, 81, 65, 0]));
}
