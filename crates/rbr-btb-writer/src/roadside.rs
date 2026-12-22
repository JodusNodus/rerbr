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
    let reach = 0.028 + 0.42 * drift * drift + 0.13 * n(76, 4) + 0.14 * (crumbs - 0.5);
    let bank = smooth((reach - d + 0.14) / 0.28);
    let stone = grain > 0.76 && crumbs > 0.34;
    let (mut rgb, mut alpha) =
        if stone { ([137., 129., 111.], 0.69 * bank) } else { ([83., 72., 58.], bank * (0.39 + 0.46 * grain)) };
    // Short saw cuts with a dark seal, a slightly skewed lip and chipped edges.
    if repairs {
        let cell = (u * 5.).floor() as i64;
        let r = |tag| random(cell, tag, seed ^ 72);
        let x = (u * 5.).fract() * 8.;
        let end = (x - 4. + (r(1) - 0.5) * 2. + d * (r(2) - 0.5) * 0.45).abs() - (0.64 + 1.4 * r(3));
        let lip = d - (0.45 + 0.59 * r(4)) + (x - 4.) * 0.037;
        // A rounded corner with eroded sealant and aggregate showing through.
        let corner = (end.min(0.) + 0.18).max(0.) * (lip.min(0.) + 0.18).max(0.) * 2.8;
        let cut = lip.max(end) + corner + 0.17 * (n(93, 25) - 0.5) + 0.11 * (crumbs - 0.5) + 0.045 * (grain - 0.5);
        if r(5) < 0.54 && cut < 0.065 {
            let seal = smooth((0.045 - cut.abs()) / 0.035) * n(165, 26);
            let l = 52. + 36. * grain + 17. * n(113, 6) - 36. * seal;
            let coat = (0.32 + 0.35 * n(72, 27) + 0.23 * seal) * smooth((0.065 - cut) / 0.095) * smooth(d / 0.17);
            let opacity = coat + alpha * (1. - coat);
            if opacity > 0. {
                for (v, patch) in rgb.iter_mut().zip([l, l, l * 0.96]) {
                    *v += (patch - *v) * coat / opacity;
                }
                alpha = opacity;
            }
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
            let radius = 0.22 + 0.18 * r(11);
            if leaf(p / radius, q / radius, grain) {
                let l = 0.56 + 0.62 * r(12) + 0.13 * q.signum();
                rgb = [151. * l, 91. * l, 42. * l];
                alpha = 0.93;
            }
        }
    }
    [rgb[0] as u8, rgb[1] as u8, rgb[2] as u8, (alpha * 255.) as u8]
}

/// Curled, tapered blade in local coordinates aligned with its midrib.
pub fn leaf(x: f64, y: f64, grain: f64) -> bool {
    let bend = y + 0.15 * x * x;
    let width = (1. - x * x) * (0.43 + 0.12 * x - 0.08 * (x * 10.).cos() + 0.09 * grain);
    bend.abs() < width || (x > -1.28 && x < -0.75 && bend.abs() < 0.035)
}

/// Subdue summer greens in a tiling grass scan. Use the scan's own highlights
/// for dry blades and preserve alpha (terrain height in Spa).
pub fn november_grass(pixels: &mut [u8], width: usize, strength: f64) {
    let height = pixels.len() / (4 * width);
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        let u = (i % width) as f64 / width as f64;
        let v = (i / width) as f64 / height as f64;
        // Blend shifted samples across the vertical repeat.
        let tuft = |n, seed| {
            let a = noise(u, v * n as f64, n, seed);
            let b = noise(u, (v - 1.) * n as f64, n, seed);
            a + (b - a) * smooth(v)
        };
        let l = (p[0] as f64 + 2. * p[1] as f64 + p[2] as f64) / 4.;
        let straw = smooth(0.82 * tuft(5, 321) + 0.44 * tuft(26, 42) + (l - 130.) / 220. - 0.13);
        let shade = 0.82 + 0.19 * straw;
        let mix = strength * (0.62 + 0.24 * straw);
        for (c, hue) in p[..3].iter_mut().zip([0.96 + 0.21 * straw, 1.02 - 0.04 * straw, 0.75 - 0.07 * straw]) {
            *c = (f64::from(*c) * (1. - mix) + l * hue * shade * mix).round() as u8;
        }
    }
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
            (0.30 * p[0] as f64 + 0.59 * p[1] as f64 + 0.11 * p[2] as f64) * (1. - 0.16 * smooth((v - 0.65) / 0.35));
        let spray = noise(u, v * cells * 0.5, 8, seed ^ 71);
        let l = l * (1.04 + 0.19 * spray) + 7. * (1. - smooth(l / 85.));
        for (c, target) in p[..3].iter_mut().zip([1.23 - 0.32 * wood, 0.95 + 0.06 * wood, 0.61 + 0.19 * wood]) {
            *c = (0.32 * *c as f64 + 0.68 * l * target) as u8;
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

#[test]
fn grass_keeps_height_and_breaks_up_lime_green() {
    let mut tile = [89, 143, 59, 87].repeat(64 * 64);
    november_grass(&mut tile, 64, 1.);
    assert!(tile.chunks_exact(4).all(|p| p[3] == 87 && p[1] < 143 && i16::from(p[1]) - i16::from(p[0]) < 40));
    assert!(tile.chunks_exact(4).any(|p| p[0] != tile[0]));
}

/// Local vigour of standing grass, from 0 (close cropped) to 1 (rank).
/// Sample in ground metres so nearby rows share breaks across road bends.
pub fn growth(east: f64, north: f64) -> f64 {
    let patch = |size, seed| {
        let x: f64 = east / size;
        let y: f64 = north / size;
        let (i, j) = (x.floor() as i64, y.floor() as i64);
        let row = |k| {
            let a = random(i, k, seed);
            a + (random(i + 1, k, seed) - a) * smooth(x - x.floor())
        };
        row(j) + (row(j + 1) - row(j)) * smooth(y - y.floor())
    };
    smooth((0.72 * patch(8.7, 1201) + 0.28 * patch(2.4, 1202) - 0.25) * 2.)
}

#[test]
fn neighbouring_rows_share_growth_and_leave_breaks() {
    let samples: Vec<_> = (-100..100).map(|i| growth(i as f64, -64.3)).collect();
    assert!(samples.iter().any(|&v| v < 0.1) && samples.iter().any(|&v| v > 0.9));
    for (i, a) in (-100..100).zip(samples) {
        assert!((a - growth(i as f64 + 0.01, -64.3)).abs() < 0.01);
    }
}
