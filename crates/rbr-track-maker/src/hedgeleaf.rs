//! The picture of a trimmed hedge's card (`neat*` tags): small leaves scattered in layers on a dark base, drawn
//! procedurally (the source plant's photo only sizes the card), so every card of a species has the same mean colour and
//! tiles sideways: boxes laid edge to edge show no seam. The top wanders slowly (zero at both ends, so neighbours meet at
//! the same level), the foot is darker with stems showing.

/// One species' look. Colours are atlas texels (0..255, after the renderer's light gain is accounted for by the manifest's grade 1).
#[derive(Clone, Copy, Debug)]
pub struct Hedge {
    /// Leaf colour, and how far a leaf's lightness strays from it (share).
    pub leaf: [f32; 3],
    pub tone: f32,
    /// A second leaf colour a share of the leaves take (new growth, copper patches).
    pub accent: [f32; 3],
    pub accent_share: f32,
    /// Leaf half-length as a share of the card's width, and its length over its width.
    pub size: f32,
    pub stretch: f32,
    /// How far the leaves lean off vertical (radians; 3.2 = any way).
    pub lean: f32,
    /// How far the top wanders (share of the card's height).
    pub wave: f32,
    /// How strongly lighter and darker clumps of leaf vary over the face (share of the lightness).
    pub clump: f32,
    /// 0 for a clipped garden hedge, up to 1 for a field hedge cut once a year or let grow: thinner leaf (more bare patches
    /// showing stems), bare twigs standing out of the tufts, and a rougher shape ([`crate::hedgebox`]).
    pub shag: f32,
    /// How much wood shows (0..1): forking twigs at three depths of the face, the front ones over the leaves (a flail-cut
    /// hedge is cut twig ends and a few leaves in November).
    pub twigs: f32,
    /// How see-through the face is (0..1): in thin patches and toward the foot, where neither leaf nor twig stands, the
    /// picture is clear (a low field hedge shows the field through its stems).
    pub holes: f32,
}

/// A beech hedge keeps its dead leaves all winter: russet (R/G 1.19), dull under November cloud: at [28.5, 20.8, 13] it
/// drew HSV saturation 0.55 against the oaks' 0.31 (Chevron 4.95 km), at R/G 1.5 an orange wall (0.64, Chevron 4.45 km);
/// at most 1.3 times the oaks'. At [28, 23.5, 20.5] it was a grey brown 17 % darker than the lane hedge's picture and drew
/// near-black; the video's November beech rows are a light russet, [151, 129, 89] (R/G 1.17, B/G 0.69) beside a pasture
/// of [125, 143, 83] (Theux 7.93 km R, 7.61 km). Now the lane's lightness, its blue kept at B/G 0.79 by the cap above.
pub const BEECH: Hedge = Hedge {
    leaf: [34., 29., 23.],
    tone: 0.22,
    accent: [35., 29., 22.],
    accent_share: 0.25,
    size: 0.0078,
    stretch: 1.9,
    lean: 3.2,
    wave: 0.03,
    clump: 0.24,
    shag: 0.,
    twigs: 0.,
    holes: 0.,
};
/// The evergreen kinds (privet, laurel, box; conifer below): a November evergreen's dark, dull green, as the lane hedge's
/// lightness, no more saturated than the stage's conifer crowns (0.30): before, fresh leaf ([27, 38, 21]).
pub const PRIVET: Hedge = Hedge {
    leaf: [25., 31., 23.5],
    tone: 0.22,
    accent: [29., 33., 24.],
    accent_share: 0.2,
    size: 0.0065,
    stretch: 1.8,
    lean: 3.2,
    wave: 0.025,
    clump: 0.16,
    shag: 0.,
    twigs: 0.,
    holes: 0.,
};
pub const CONIFER: Hedge = Hedge {
    leaf: [20., 26., 20.],
    tone: 0.2,
    accent: [24., 30., 22.5],
    accent_share: 0.15,
    size: 0.009,
    stretch: 2.6,
    lean: 0.6,
    wave: 0.015,
    clump: 0.16,
    shag: 0.,
    twigs: 0.,
    holes: 0.,
};
/// A clipped hornbeam in November: olive going brown, its leaf kept, as dull and light as the lane hedge (before, fresh
/// leaf [34, 38, 19]).
pub const HORNBEAM: Hedge = Hedge {
    leaf: [30., 31.5, 25.],
    tone: 0.22,
    accent: [33., 30., 23.5],
    accent_share: 0.3,
    size: 0.008,
    stretch: 1.8,
    lean: 3.2,
    wave: 0.03,
    clump: 0.16,
    shag: 0.,
    twigs: 0.,
    holes: 0.,
};

/// A lane hedge the commune flails once a year (hawthorn, hornbeam, hazel, some beech) in November: a dense, dark
/// grey-olive mass with a fifth of its leaf turned dull brown, cut twig ends showing through, deep dark pockets (the
/// video's hedges measure R/G 0.82-1.1, B/G 0.74-0.89 between s 350 and 12900, luma 30-50 in the video match).
pub const LANE: Hedge = Hedge {
    leaf: [30., 36., 25.],
    tone: 0.14,
    accent: [38., 33., 23.],
    accent_share: 0.2,
    size: 0.0095,
    stretch: 1.5,
    lean: 3.2,
    wave: 0.04,
    clump: 0.12,
    shag: 0.8,
    twigs: 0.55,
    holes: 0.,
};

/// A low field hedge flail-cut to a metre or so (hawthorn, blackthorn): grey-brown stems and cut twig ends, a few brown
/// and olive leaves left, the field showing through toward the foot.
pub const TWIG: Hedge = Hedge {
    leaf: [32., 35., 26.],
    tone: 0.16,
    accent: [39., 33., 23.],
    accent_share: 0.3,
    size: 0.008,
    stretch: 1.5,
    lean: 3.2,
    wave: 0.04,
    clump: 0.14,
    shag: 1.,
    twigs: 1.,
    holes: 0.45,
};

pub fn species(tag: &str) -> Option<Hedge> {
    Some(match tag {
        "neatbeech" => BEECH,
        "neatprivet" => PRIVET,
        "neatconifer" => CONIFER,
        "neathornbeam" => HORNBEAM,
        _ => return None,
    })
}

fn unit(a: u64, b: u64) -> f32 {
    let mut z = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.
}

/// Smooth noise in 0..1 over a torus of `cells` x `cells` (so the picture tiles sideways).
fn blotch(x: f32, y: f32, cells: usize, seed: u64) -> f32 {
    let (fx, fy) = (x * cells as f32, y * cells as f32);
    let (ix, iy) = (fx.floor() as i64, fy.floor() as i64);
    let (tx, ty) = (fx - ix as f32, fy - iy as f32);
    let (tx, ty) = (tx * tx * (3. - 2. * tx), ty * ty * (3. - 2. * ty));
    let at = |dx: i64, dy: i64| {
        unit((ix + dx).rem_euclid(cells as i64) as u64, ((iy + dy).rem_euclid(cells as i64) as u64) ^ seed << 32)
    };
    let top = at(0, 0) * (1. - tx) + at(1, 0) * tx;
    let bottom = at(0, 1) * (1. - tx) + at(1, 1) * tx;
    top * (1. - ty) + bottom * ty
}

/// How much of a photographed leaf's own colour a stamped leaf keeps, of the species' share: the photographs' green and
/// tan flecks read as a printed camouflage from 10 m, the video's hedges are one soft olive-brown mass.
const KEEP: f32 = 0.35;

/// Share of the picture's noise above which the leaf is thin.
const THIN_AT: f32 = 0.74;
/// The thin spots' two blotch sizes (cells over the face's width and height), a clipped hedge's and a rough one's.
const THIN_CELLS: (usize, usize) = (9, 23);
const THIN_CELLS_ROUGH: (usize, usize) = (16, 14);

/// How much of the leaf-edge shading and the dark base a rough hedge's face loses (share, at `shag` 1).
const ROUGH_CALM: f32 = 0.4;
/// How much of a stamped leaf's own colour variation (veins, facing) a rough hedge's face loses (share, at `shag` 1).
const LEAF_CALM: f32 = 0.3;

/// Shades the picture by its leaf height: hollows (lower than the blurred surroundings) and the layers' depth darker, leaf
/// edges facing the light (up and left) lighter, the outer leaves lightest. Tiles sideways.
fn relief(out: &mut [[u8; 4]], height: &[f32], w: usize, ht: usize, layers: f32, strength: f32) {
    let at = |x: i64, y: i64| height[y.clamp(0, ht as i64 - 1) as usize * w + x.rem_euclid(w as i64) as usize];
    let radius = (w / 160).max(3) as i64;
    // A separable box blur, a coarse one: the surface a leaf stands on.
    let mut across = vec![0f32; w * ht];
    for y in 0..ht as i64 {
        let mut sum: f32 = (-radius..=radius).map(|d| at(d, y)).sum();
        for x in 0..w as i64 {
            across[y as usize * w + x as usize] = sum / (2 * radius + 1) as f32;
            sum += at(x + radius + 1, y) - at(x - radius, y);
        }
    }
    let blur = |x: i64, y: i64| -> f32 {
        let x = x.rem_euclid(w as i64) as usize;
        let (a, b) = ((y - radius).max(0), (y + radius).min(ht as i64 - 1));
        (a..=b).map(|yy| across[yy as usize * w + x]).sum::<f32>() / (b - a + 1) as f32
    };
    let step = (w / 512).max(1) as i64;
    for y in 0..ht as i64 {
        for x in 0..w as i64 {
            let px = &mut out[y as usize * w + x as usize];
            if px[3] == 0 {
                continue;
            }
            let h = at(x, y);
            let hollow = ((blur(x, y) - h) / layers).clamp(-0.3, 0.5);
            let lit = (at(x + step, y + step) - at(x - step, y - step)) / layers;
            let k = (0.8 + 0.25 * h / layers - 0.4 * hollow + 0.25 * lit).clamp(0.55, 1.25);
            let k = 0.9 + (k - 0.9) * strength;
            for c in &mut px[..3] {
                *c = (f32::from(*c) * k).clamp(1., 255.) as u8;
            }
        }
    }
}

/// Fills `out` (`big` texels square, RGBA) with card `v`'s hedge: opaque from the top line down, clear above.
pub fn paint(out: &mut [[u8; 4]], big: usize, v: usize, h: &Hedge) {
    paint_rect(out, big, big, v, h, true, None);
}

/// A hedge face `w` by `h` texels (4 m across; the foot's band, stems and thin spots are a 2 m face's whatever its
/// height) that tiles sideways, opaque everywhere (`card` false), or a card's picture with the clear sky above the top
/// line (`card` true, square). With `leaves` the leaves are photographed ones, each its own size (0.75-1.25 of the
/// species') and shape.
pub fn paint_rect(out: &mut [[u8; 4]], w: usize, ht: usize, v: usize, h: &Hedge, card: bool, leaves: Option<&Leaves>) {
    let big = w;
    let seed = v as u64 + 11;
    let bigf = w as f32;
    let hf = ht as f32;
    // The picture's height in 2 m faces, and a texel row's share of a 2 m face up from the foot (0 at the foot).
    let deep = if card { 1. } else { hf / (bigf / 2.) };
    let up = |y: f32| (1. - y / hf) * deep;
    // Top line: a card-wide swell with a faster ripple, both zero at the ends.
    let top0 = if card { 0.2 * hf } else { -1e6 };
    let phase = [unit(seed, 1) * std::f32::consts::TAU, unit(seed, 2) * std::f32::consts::TAU];
    let top = |x: f32| {
        let t = x / bigf;
        let env = (std::f32::consts::PI * t).sin();
        top0 + if card { h.wave * hf * env } else { 0. }
            * ((std::f32::consts::TAU * t + phase[0]).sin() * 0.6 + (18.8 * t + phase[1]).sin() * 0.4)
    };
    let shade = |x: usize, y: usize| {
        let (u, w) = (x as f32 / bigf, y as f32 / hf);
        // Clumps of lighter and darker leaf over 6 and 20 cells, and the foot darker.
        let clump = 0.65 * blotch(u, w, 6, seed) + 0.35 * blotch(u, w, 20, seed + 7);
        let foot = ((0.18 - up(y as f32)) / 0.18).clamp(0., 1.);
        ((1. - 0.5 * h.clump) + h.clump * clump) * (1. - 0.55 * foot * foot)
    };
    let paint_px = |out: &mut [[u8; 4]], x: usize, y: usize, rgb: [f32; 3], k: f32| {
        let c = [0, 1, 2].map(|c| (rgb[c] * k).clamp(1., 255.) as u8);
        out[y * big + x] = [c[0], c[1], c[2], 255];
    };
    // Height of the leaf surface a texel shows (0 = the dark base, up to `layers`), for the relief pass.
    let mut height = vec![0f32; w * ht];
    // Thin spots: patches where the upper layers of leaf are mostly missing and the dark stems show. A rough hedge's are
    // pockets of about 25 by 15 cm: its clipped-hedge size, 20-45 cm, read as a camouflage print at 20 m, and 15 by 3 cm
    // as static.
    let cells = if h.shag > 0. { THIN_CELLS_ROUGH } else { THIN_CELLS };
    let cells = (cells.0, (cells.1 as f32 * deep).round() as usize);
    let thin = |x: f32, y: f32| {
        let (u, w) = (x / bigf, y / hf);
        ((blotch(u, w, cells.0, seed + 31) * 0.6 + blotch(u, w, cells.1, seed + 37) * 0.4 - THIN_AT + 0.1 * h.shag)
            / 0.12)
            .clamp(0., 1.)
    };
    // Dark base so nothing shows through between leaves.
    for y in 0..ht {
        for x in 0..w {
            if (y as f32) >= top(x as f32) {
                paint_px(out, x, y, h.leaf, (0.58 + 0.3 * ROUGH_CALM * h.shag) * shade(x, y));
            }
        }
    }
    // The hedge's wood, deepest first: twigs under every leaf layer.
    wood(out, &mut height, w, ht, seed, h, 0);
    // Leaves in layers, back to front, each layer a little lighter. Positions wrap sideways.
    let a = (h.size * bigf).max(2.);
    let b = a / h.stretch;
    let layers = 5usize;
    let per_layer = (1.5 * (bigf * hf * 0.8) / (std::f32::consts::PI * a * b)) as usize;
    for layer in 0..layers {
        let light = (0.8 + 0.05 * layer as f32) * (1. - ROUGH_CALM * 0.5 * h.shag) + 0.9 * ROUGH_CALM * 0.5 * h.shag;
        for i in 0..per_layer {
            let id = (layer * 1_000_003 + i) as u64;
            let cx = unit(seed * 7919 + id, 3) * bigf;
            let cy = top0.max(0.) * 0.5 + unit(seed * 7919 + id, 4) * (hf - top0.max(0.) * 0.5);
            if card && cy < top(cx) - a * 0.6 {
                continue;
            }
            // In a thin spot most of the upper leaves are missing; a see-through hedge has fewer leaves everywhere.
            if layer >= 1 && unit(seed * 7919 + id, 8) < 0.9 * thin(cx, cy) {
                continue;
            }
            if unit(seed * 7919 + id, 9) < 0.7 * h.holes * (0.6 + 0.4 * (1. - up(cy)).max(0.)) {
                continue;
            }
            let angle = if h.lean >= 3. {
                unit(seed * 7919 + id, 5) * std::f32::consts::TAU
            } else {
                std::f32::consts::FRAC_PI_2 + (unit(seed * 7919 + id, 5) - 0.5) * 2. * h.lean
            };
            let (sin, cos) = angle.sin_cos();
            let accent = unit(seed * 7919 + id, 6) < h.accent_share;
            let base = if accent { h.accent } else { h.leaf };
            let own = 1. + h.tone * (unit(seed * 7919 + id, 7) - 0.5) * 2.;
            let (photo, la, lb) = pick_leaf(leaves, seed * 7919 + id, a, b);
            let reach = la.max(lb).ceil() as i32 + 1;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let (px, py) = (cx + dx as f32, cy + dy as f32);
                    let y = py as i64;
                    if y < 0 || y >= ht as i64 {
                        continue;
                    }
                    let x = (px as i64).rem_euclid(big as i64) as usize;
                    let (lx, ly) = (dx as f32 * cos + dy as f32 * sin, -(dx as f32) * sin + dy as f32 * cos);
                    if card && (y as f32) < top(px) - a * 0.6 {
                        continue;
                    }
                    let Some((rgb, r)) = leaf_at(photo, base, lx, ly, la, lb) else { continue };
                    // A rough hedge's leaf keeps less of its own colour variation: it reads as one soft olive-brown mass.
                    let rgb = std::array::from_fn(|c| base[c] + (rgb[c] - base[c]) * (1. - LEAF_CALM * h.shag));
                    paint_px(out, x, y as usize, rgb, light * own * shade(x, y as usize));
                    // A leaf is a shallow dome standing out of the layer under it.
                    height[y as usize * w + x] = layer as f32 + 0.8 * (1. - r) + 0.2;
                }
            }
        }
        // Twigs between the layers, the leaves above partly covering them.
        if layer == 2 {
            wood(out, &mut height, w, ht, seed, h, 1);
        }
        // Twigs in the thin spots, between the layers: dark wood the leaves above partly cover.
        if layer == 1 {
            for i in 0..(90. * (1. + 2. * h.shag)) as u64 {
                let (sx, sy) = (unit(seed, 500 + i) * bigf, unit(seed, 600 + i) * hf);
                if thin(sx, sy) < 0.5 {
                    continue;
                }
                let ang = std::f32::consts::FRAC_PI_2 + (unit(seed, 700 + i) - 0.5) * 2.4;
                let len = hf * (0.04 + 0.07 * unit(seed, 800 + i));
                let (sin, cos) = ang.sin_cos();
                for step in 0..len as i32 {
                    let (px, py) = (sx + cos * step as f32, sy + sin * step as f32);
                    let y = py as i64;
                    if y < 0 || y >= ht as i64 || (card && py < top(px)) {
                        continue;
                    }
                    for t in 0..2i64 {
                        let x = ((px as i64) + t).rem_euclid(big as i64) as usize;
                        paint_px(out, x, y as usize, [38., 29., 19.], 0.55 + 0.25 * unit(seed, 900 + i));
                        height[y as usize * w + x] = 0.3;
                    }
                }
            }
        }
    }
    // Cut twig ends in front of the leaves (a flail-cut hedge).
    wood(out, &mut height, w, ht, seed, h, 2);
    // A rough hedge's leaf-edge shading is calmer: at 5-15 m its fine light and dark read as printed camouflage.
    relief(out, &height, w, ht, layers as f32, 1. - ROUGH_CALM * h.shag);
    // A rough hedge's leaf grows in billows: domes lit on top, dark gaps between them, and the whole face darker down.
    if h.shag > 0. && !card {
        billows(out, w, ht, seed, BILLOW * h.shag, deep);
    }
    // See-through: where only the base or the deep twigs show, in the thin patches and toward the foot, the picture is clear.
    if h.holes > 0. && !card {
        for y in 0..ht {
            for x in 0..w {
                let (u, v) = (x as f32 / bigf, y as f32 / hf);
                let patch = blotch(u, v, 7, seed + 41) * 0.6 + blotch(u, v, 19, seed + 43) * 0.4;
                let want = h.holes * (0.35 + 0.9 * ((0.55 - up(y as f32)) / 0.55).clamp(0., 1.));
                if height[y * w + x] < 0.5 && patch < want {
                    out[y * w + x][3] = 0;
                }
            }
        }
    }
    // Stems at the foot: thin dark verticals, so the base reads as wood under the leaf.
    let stems = 60;
    for i in 0..stems {
        let x = (unit(seed, 100 + i as u64) * bigf) as usize;
        let y0 = (hf - hf / deep * (0.16 - 0.1 * unit(seed, 200 + i as u64))) as usize;
        let wide = 1 + (unit(seed, 300 + i as u64) * 2.) as usize;
        for y in y0..ht {
            for dx in 0..wide {
                let k = 0.5 + 0.2 * unit(seed, 400 + i as u64);
                paint_px(out, (x + dx) % big, y, [34., 26., 18.], k);
            }
        }
    }
}

/// How strongly a rough hedge's billows shade its face (at `shag` 1), how many billows across the face (4 m: about 0.7 m
/// each) and their height over their width. The video's lane hedges read as rounded masses of leaf, light above and dark in
/// the gaps; an even fine texture read as a flat wall of static (v49, s 397, 6698, 12777). At 1 the face's luma spread
/// was 20.5 against the video's 13.8 (Chevron 4.45 km) and 30 against 12.5 (4.72 km).
const BILLOW: f32 = 0.6;
const BILLOWS_ACROSS: usize = 6;
const BILLOW_ASPECT: f32 = 0.65;
/// How much lighter the face's top is than its foot (share): sky light falls on the top, the foot stands in shade.
const BILLOW_FALL: f32 = 0.3;

/// Shades a face picture's opaque texels by billows (a jittered grid of domes, tiling sideways) and a fall over the 2 m up
/// from the foot (the picture `deep` 2 m faces high), at `strength`, the mean lightness kept.
fn billows(out: &mut [[u8; 4]], w: usize, ht: usize, seed: u64, strength: f32, deep: f32) {
    let across = BILLOWS_ACROSS as i64;
    let cw = w as f32 / across as f32;
    let ch = cw * BILLOW_ASPECT;
    let jitter =
        |i: i64, j: i64, k: u64| unit(seed * 7_368_787 + (i.rem_euclid(across) as u64) * 977 + j as u64, k) - 0.5;
    let factor = |x: usize, y: usize| {
        let (px, py) = (x as f32, y as f32);
        let (ix, iy) = ((px / cw).floor() as i64, (py / ch).floor() as i64);
        // The dome the texel lies most inside, and where in it (dy: -1 its top, 1 its foot).
        let (mut best, mut dy) = (0f32, 0f32);
        for i in ix - 1..=ix + 1 {
            for j in (iy - 1).max(0)..=iy + 1 {
                let cx = (i as f32 + 0.5 + 0.7 * jitter(i, j, 1)) * cw;
                let cy = (j as f32 + 0.5 + 0.6 * jitter(i, j, 2)) * ch;
                let r = 0.8 * cw * (0.85 + 0.3 * (jitter(i, j, 3) + 0.5));
                let (dx, d_y) = ((px - cx) / r, (py - cy) / r);
                let f = 1. - dx * dx - d_y * d_y;
                if f > best {
                    (best, dy) = (f, d_y);
                }
            }
        }
        let dome = (0.5 + 0.5 * best.max(0.).powf(0.35)) * (1. - 0.3 * dy.clamp(-1., 1.));
        dome * (1. + BILLOW_FALL * (((1. - py / ht as f32) * deep).min(1.) - 0.5))
    };
    let k: Vec<f32> = (0..w * ht).map(|i| factor(i % w, i / w)).collect();
    let opaque = out.iter().zip(&k).filter(|(t, _)| t[3] > 0);
    let (sum, n) = opaque.fold((0f32, 0f32), |(s, n), (_, &k)| (s + k, n + 1.));
    let mean = if n > 0. { sum / n } else { 1. };
    for (t, &k) in out.iter_mut().zip(&k) {
        let k = 1. + strength * (k / mean - 1.);
        for c in &mut t[..3] {
            *c = (f32::from(*c) * k).clamp(1., 255.) as u8;
        }
    }
}

/// Twigs a square metre of face at [`Hedge::twigs`] 1, per depth (deep, between the leaves, in front).
const WOOD: [f32; 3] = [70., 45., 30.];

/// One depth of a hedge's wood over the face picture (`w` x `ht` texels at 512 a metre, tiling sideways): forking twigs
/// 10-35 cm long rising up and out (cut ends, in a flail-cut hedge), darker the deeper they stand.
fn wood(out: &mut [[u8; 4]], height: &mut [f32], w: usize, ht: usize, seed: u64, h: &Hedge, depth: usize) {
    if h.twigs <= 0. {
        return;
    }
    let per_metre = 512f32;
    let area = w as f32 * ht as f32 / (per_metre * per_metre);
    let count = (WOOD[depth] * h.twigs * area) as u64;
    let (dim, lift) = [(0.45, 0.25), (0.7, 1.6), (0.95, 5.5)][depth];
    let put = |out: &mut [[u8; 4]], height: &mut [f32], x: i64, y: i64, rgb: [f32; 3], k: f32, _: f32| {
        if y < 0 || y >= ht as i64 {
            return;
        }
        let at = y as usize * w + x.rem_euclid(w as i64) as usize;
        let c = [0, 1, 2].map(|i| (rgb[i] * k * dim).clamp(1., 255.) as u8);
        out[at] = [c[0], c[1], c[2], 255];
        height[at] = lift;
    };
    for i in 0..count {
        let id = seed * 104_729 + depth as u64 * 1_000_003 + i;
        let (x, y) = (unit(id, 1) * w as f32, unit(id, 2) * ht as f32);
        // Up and out, a cut stem leaning either way.
        let ang = -std::f32::consts::FRAC_PI_2 + (unit(id, 3) - 0.5) * 2.;
        let len = per_metre * (0.1 + 0.25 * unit(id, 4));
        let width = 3 + (unit(id, 5) * 4.) as i64;
        fork(out, height, &put, [x, y], ang, len, 2, width, id, &mut Vec::new());
    }
}

/// Pulls each opaque texel's hue toward the mean of `out`'s opaque texels, `keep` of its own left, its lightness (luma)
/// kept: the leaves differ in light and dark more than in colour.
pub fn calm_hue(out: &mut [[u8; 4]], keep: f32) {
    let luma = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let (sum, n) = out
        .iter()
        .filter(|t| t[3] > 0)
        .fold(([0f64; 3], 0f64), |(s, n), t| ([0, 1, 2].map(|i| s[i] + f64::from(t[i])), n + 1.));
    if n == 0. {
        return;
    }
    let mean = sum.map(|v| (v / n) as f32);
    let mean_luma = luma(mean).max(1e-3);
    for t in out.iter_mut().filter(|t| t[3] > 0) {
        let own = [0, 1, 2].map(|i| f32::from(t[i]));
        let k = luma(own) / mean_luma;
        for i in 0..3 {
            t[i] = (own[i] * keep + mean[i] * k * (1. - keep)).round().clamp(1., 255.) as u8;
        }
    }
}

/// Pulls each opaque texel's luma toward the mean luma of `out`'s opaque texels, `keep` of its own spread left, its colour
/// kept.
pub fn calm_light(out: &mut [[u8; 4]], keep: f32) {
    let luma = |t: &[u8; 4]| 0.299 * f32::from(t[0]) + 0.587 * f32::from(t[1]) + 0.114 * f32::from(t[2]);
    let (sum, n) = out.iter().filter(|t| t[3] > 0).fold((0f64, 0f64), |(s, n), t| (s + f64::from(luma(t)), n + 1.));
    if n == 0. {
        return;
    }
    let mean = (sum / n) as f32;
    for t in out.iter_mut().filter(|t| t[3] > 0) {
        let l = luma(t).max(1e-3);
        let k = (mean + (l - mean) * keep) / l;
        (0..3).for_each(|i| t[i] = (f32::from(t[i]) * k).round().clamp(1., 255.) as u8);
    }
}

/// Texels a fringe cell is across: the cell holds a leafy tuft 0.5 m wide and tall (512 texels a metre, as the face).
pub const CELL: usize = 256;
/// A rough hedge's ([`Hedge::shag`] over 0) sheet cells from this one on are bare twig crowns, not leafy tufts.
pub const CROWN_FROM: usize = 8;

/// A sheet of leafy tufts (`w` x `ht` texels, `CELL` squares, a leaf's size and colours the face's): each cell is a clump
/// of leaves with a ragged top and sides, dense at the foot (which the hedge's face takes over) and clear around it, a few
/// sprigs standing out. Alpha 255 where there is leaf, 0 elsewhere (the colour under it the dark base, so a mip blends
/// to no halo). Quads of this sheet stand out of a hedge's top and faces and make its outline.
pub fn paint_fringe(out: &mut [[u8; 4]], w: usize, ht: usize, v: usize, h: &Hedge, leaves: Option<&Leaves>) {
    let seed = v as u64 + 101;
    let c = CELL as f32;
    let a = (h.size * 2048.).max(2.);
    let b = a / h.stretch;
    let mut height = vec![0f32; w * ht];
    let dark = |k: f32| [0, 1, 2].map(|i| (h.leaf[i] * k).clamp(1., 255.) as u8);
    for t in out.iter_mut() {
        let d = dark(0.42);
        *t = [d[0], d[1], d[2], 0];
    }
    let cells = (w / CELL) * (ht / CELL);
    for cell in 0..cells {
        let (ox, oy) = ((cell % (w / CELL)) * CELL, (cell / (w / CELL)) * CELL);
        let id = seed * 977 + cell as u64;
        if h.shag > 0. && cell >= CROWN_FROM {
            crown(out, &mut height, w, (ox, oy), id, h, leaves);
            continue;
        }
        // The ragged top line: 3 sine lobes of 30-90 texels, and the sides pulled in by a bell.
        let lobes: Vec<(f32, f32, f32)> = (0..4)
            .map(|i| {
                (
                    unit(id, 10 + i) * 0.045 + 0.02,
                    unit(id, 20 + i) * std::f32::consts::TAU,
                    0.07 + 0.09 * unit(id, 30 + i),
                )
            })
            .collect();
        let top = |x: f32| {
            let base = 0.34 + 0.2 * unit(id, 5);
            base + lobes.iter().map(|&(f, p, amp)| amp * (x * f + p).sin()).sum::<f32>() * 0.6
        };
        let allowed = |x: f32, y: f32, slack: f32| {
            let edge = ((x / c - 0.5) * 2.).powi(4);
            // A ragged foot too: a tuft leaning out of a face must not show a straight bottom edge.
            let foot = 0.86 + 0.05 * (x * 0.09 + lobes[0].1).sin() + 0.04 * (x * 0.21 + lobes[1].1).sin();
            y / c >= top(x) + edge * 0.25 - slack / c && y / c <= foot + slack / c * 0.5 + 0.04
        };
        let put = |out: &mut [[u8; 4]], height: &mut [f32], x: i64, y: i64, rgb: [f32; 3], k: f32, hh: f32| {
            if x < 0 || y < 0 || x >= CELL as i64 || y >= CELL as i64 {
                return;
            }
            let at = (oy + y as usize) * w + ox + x as usize;
            let c = [0, 1, 2].map(|i| (rgb[i] * k).clamp(1., 255.) as u8);
            out[at] = [c[0], c[1], c[2], 255];
            height[at] = hh;
        };
        // Dark base from a leaf under the line down, so the tuft is solid at its foot.
        for y in 0..CELL as i64 {
            for x in 0..CELL as i64 {
                if allowed(x as f32, y as f32, -a * 0.6) {
                    let shade = 0.42 * (1. - 0.25 * (y as f32 / c));
                    put(out, &mut height, x, y, h.leaf, shade, 0.2);
                }
            }
        }
        // Leaves in layers, fanned out from below the cell's middle, on the envelope.
        let layers = 4usize;
        let per_layer = (1.7 * (c * c * 0.62) / (std::f32::consts::PI * a * b)) as usize;
        for layer in 0..layers {
            for i in 0..per_layer {
                let lid = id * 1_000_003 + (layer * 10_007 + i) as u64;
                let (cx, cy) = (unit(lid, 1) * c, unit(lid, 2) * c);
                if !allowed(cx, cy, a * 0.5) {
                    continue;
                }
                // Radial from (c/2, 1.2c) with scatter: a sprig's leaves point out, up and sideways.
                let radial = (cx - c * 0.5).atan2(c * 1.2 - cy);
                let angle = std::f32::consts::FRAC_PI_2 - radial * 0.9 + (unit(lid, 3) - 0.5) * 1.6;
                let accent = unit(lid, 4) < h.accent_share;
                let base = if accent { h.accent } else { h.leaf };
                let own = 1. + h.tone * (unit(lid, 5) - 0.5) * 2.;
                let light = (0.7 + 0.08 * layer as f32) * (1.12 - 0.3 * cy / c);
                let (sin, cos) = angle.sin_cos();
                let (photo, la, lb) = pick_leaf(leaves, lid, a, b);
                let reach = la.max(lb).ceil() as i32 + 1;
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let (lx, ly) = (dx as f32 * cos + dy as f32 * sin, -(dx as f32) * sin + dy as f32 * cos);
                        let Some((rgb, r)) = leaf_at(photo, base, lx, ly, la, lb) else { continue };
                        put(
                            out,
                            &mut height,
                            (cx + dx as f32) as i64,
                            (cy + dy as f32) as i64,
                            rgb,
                            light * own,
                            layer as f32 + 0.8 * (1. - r) + 0.2,
                        );
                    }
                }
            }
        }
        // A field hedge's bare twigs: forking, dark, out of the tuft's top and sides past its outline.
        let twigs = (9. * h.shag) as u64;
        for i in 0..twigs {
            let sx = c * (0.1 + 0.8 * unit(id, 200 + i));
            let sy = top(sx) * c + c * 0.12;
            let ang = -std::f32::consts::FRAC_PI_2 + (sx / c - 0.5) * 1.1 + (unit(id, 210 + i) - 0.5) * 0.8;
            let len = c * (0.16 + 0.2 * unit(id, 220 + i));
            fork(out, &mut height, &put, [sx, sy], ang, len, 3, 2, id * 53 + i, &mut Vec::new());
        }
        // Sprigs standing out of the top: a thin stem and 2-4 leaves along it.
        for i in 0..7u64 {
            let sx = c * (0.15 + 0.7 * unit(id, 100 + i));
            let sy = top(sx) * c + a * 0.8;
            let ang = -std::f32::consts::FRAC_PI_2 + (unit(id, 110 + i) - 0.5) * 1.2;
            let len = c * (0.08 + 0.12 * unit(id, 120 + i));
            let (sin, cos) = ang.sin_cos();
            for s in 0..len as i32 {
                put(
                    out,
                    &mut height,
                    (sx + cos * s as f32) as i64,
                    (sy + sin * s as f32) as i64,
                    [34., 26., 18.],
                    0.9,
                    0.6,
                );
            }
            for j in 0..3u64 {
                let f = 0.45 + 0.27 * j as f32;
                let (lx, ly) = (sx + cos * len * f, sy + sin * len * f);
                let la = ang + (if j % 2 == 0 { 0.9 } else { -0.9 });
                let (ls, lc) = la.sin_cos();
                let (photo, sa, sb) = pick_leaf(leaves, id * 31 + i * 3 + j, a * 0.8, b * 0.8);
                let reach = sa.max(sb).ceil() as i32 + 1;
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let (px, py) = (dx as f32 * lc + dy as f32 * ls, -(dx as f32) * ls + dy as f32 * lc);
                        if photo.is_none() {
                            let r = (px / (a * 0.8)).powi(2) + (py / (b * 0.8)).powi(2);
                            if r <= 1. {
                                put(
                                    out,
                                    &mut height,
                                    (lx + dx as f32) as i64,
                                    (ly + dy as f32) as i64,
                                    h.accent,
                                    0.95 * (1.1 - 0.2 * r),
                                    2.5,
                                );
                            }
                        } else if let Some((rgb, _)) = leaf_at(photo, h.accent, px, py, sa, sb) {
                            put(out, &mut height, (lx + dx as f32) as i64, (ly + dy as f32) as i64, rgb, 0.95, 2.5);
                        }
                    }
                }
            }
        }
    }
    relief(out, &height, w, ht, 4., 1.);
}

/// One photographed leaf cut out of a scan sheet (ambientCG `LeafSet*`, CC0): its texels (colour 0..255 and alpha 0..1) at a
/// quarter of the scan, where it stands, its long axis and its half length and half width along and across that axis
/// (texels), and its mean colour.
pub struct Sprite {
    w: usize,
    h: usize,
    texels: Vec<[f32; 4]>,
    centre: [f32; 2],
    axis: f32,
    half: [f32; 2],
    mean: [f32; 3],
}

impl Sprite {
    /// The leaf's colour and alpha at `along`, `across` (-1..1 over its half length and half width), bilinear; `None` off it.
    fn sample(&self, along: f32, across: f32) -> Option<([f32; 3], f32)> {
        let (s, c) = self.axis.sin_cos();
        let (u, v) = (along * self.half[0], across * self.half[1]);
        let x = self.centre[0] + u * c - v * s - 0.5;
        let y = self.centre[1] + u * s + v * c - 0.5;
        if x < 0. || y < 0. || x >= (self.w - 1) as f32 || y >= (self.h - 1) as f32 {
            return None;
        }
        let (ix, iy) = (x as usize, y as usize);
        let (fx, fy) = (x - ix as f32, y - iy as f32);
        let t = |dx: usize, dy: usize| self.texels[(iy + dy) * self.w + ix + dx];
        let mut out = [0f32; 4];
        for (k, o) in out.iter_mut().enumerate() {
            let top = t(0, 0)[k] * (1. - fx) + t(1, 0)[k] * fx;
            let bottom = t(0, 1)[k] * (1. - fx) + t(1, 1)[k] * fx;
            *o = top * (1. - fy) + bottom * fy;
        }
        Some(([out[0], out[1], out[2]], out[3]))
    }
}

/// A species' photographed leaves and how much of their own colour they keep (0: the species' colour with the photo's
/// light and dark, veins and edges; 1: the photo's colour at the species' lightness).
pub struct Leaves {
    pub sprites: Vec<Sprite>,
    pub own: f32,
}

/// Scan pixels are averaged over squares of this side before the leaves are cut out (a 2K sheet's leaf, 300-700 texels, comes
/// out 75-175: still far above the 16-40 texels a leaf takes on the hedge's picture).
const SCAN_STEP: usize = 4;
/// A cut-out leaf has at least this many texels (at the reduced scale) and fills at least this share of its ellipse; thin
/// arcs and specks (the scan rig's rings, dust) are not leaves.
const LEAF_MIN_AREA: usize = 150;
const LEAF_MIN_FILL: f32 = 0.45;

impl Leaves {
    /// The leaves of the scan sheets `sets` (folders `.../LeafSetNNN` holding `LeafSetNNN_2K-PNG_Color.png` and
    /// `_Opacity.png`).
    pub fn load(sets: &[std::path::PathBuf], own: f32) -> Result<Self, String> {
        let mut sprites = Vec::new();
        for dir in sets {
            let name = dir.file_name().and_then(|n| n.to_str()).ok_or_else(|| format!("{}: no name", dir.display()))?;
            let colour = dir.join(format!("{name}_2K-PNG_Color.png"));
            let bytes = std::fs::read(&colour).map_err(|e| format!("{}: {e}", colour.display()))?;
            let (w, h, rgba) =
                rbr_image::decode(&bytes).ok_or_else(|| format!("{}: not a picture", colour.display()))?;
            let (aw, ah, alpha) = rbr_btb_writer::gltf::decode_alpha(&dir.join(format!("{name}_2K-PNG_Opacity.png")))?;
            if (aw, ah) != (w, h) {
                return Err(format!("{name}: colour and opacity differ in size"));
            }
            sprites.extend(cut_leaves(w as usize, h as usize, &rgba, &alpha));
        }
        if sprites.is_empty() {
            return Err("leaves: no leaf found in the scans".into());
        }
        Ok(Self { sprites, own })
    }
}

/// The leaves of one scan sheet (`rgba` colour, `alpha` opacity in its fourth channel), each a [`Sprite`].
fn cut_leaves(w: usize, h: usize, rgba: &[u8], alpha: &[u8]) -> Vec<Sprite> {
    let (sw, sh) = (w / SCAN_STEP, h / SCAN_STEP);
    // Premultiplied box average.
    let mut small = vec![[0f32; 4]; sw * sh];
    for (i, t) in small.iter_mut().enumerate() {
        let (x0, y0) = ((i % sw) * SCAN_STEP, (i / sw) * SCAN_STEP);
        for y in y0..y0 + SCAN_STEP {
            for x in x0..x0 + SCAN_STEP {
                let at = (y * w + x) * 4;
                let a = f32::from(alpha[at + 3]) / 255.;
                (0..3).for_each(|k| t[k] += f32::from(rgba[at + k]) * a);
                t[3] += a;
            }
        }
        let n = (SCAN_STEP * SCAN_STEP) as f32;
        if t[3] > 0. {
            (0..3).for_each(|k| t[k] /= t[3]);
        }
        t[3] /= n;
    }
    let mut seen = vec![false; sw * sh];
    let mut out = Vec::new();
    for start in 0..sw * sh {
        if seen[start] || small[start][3] < 0.5 {
            continue;
        }
        // The leaf: texels over half opaque joined to it (4-neighbours).
        let mut stack = vec![start];
        let mut members = Vec::new();
        seen[start] = true;
        while let Some(i) = stack.pop() {
            members.push(i);
            let (x, y) = (i % sw, i / sw);
            let mut push = |j: usize| {
                if !seen[j] && small[j][3] >= 0.5 {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < sw {
                push(i + 1);
            }
            if y > 0 {
                push(i - sw);
            }
            if y + 1 < sh {
                push(i + sw);
            }
        }
        if members.len() < LEAF_MIN_AREA {
            continue;
        }
        let n = members.len() as f32;
        let pos = |i: usize| ((i % sw) as f32 + 0.5, (i / sw) as f32 + 0.5);
        let (mx, my) = members.iter().fold((0., 0.), |s, &i| (s.0 + pos(i).0 / n, s.1 + pos(i).1 / n));
        let (mut cxx, mut cyy, mut cxy) = (0f32, 0f32, 0f32);
        for &i in &members {
            let (dx, dy) = (pos(i).0 - mx, pos(i).1 - my);
            cxx += dx * dx;
            cyy += dy * dy;
            cxy += dx * dy;
        }
        let axis = 0.5 * (2. * cxy).atan2(cxx - cyy);
        let (s, c) = axis.sin_cos();
        let mut half = [0f32; 2];
        for &i in &members {
            let (dx, dy) = (pos(i).0 - mx, pos(i).1 - my);
            half[0] = half[0].max((dx * c + dy * s).abs());
            half[1] = half[1].max((-dx * s + dy * c).abs());
        }
        let fill = n / (std::f32::consts::PI * half[0] * half[1]).max(1.);
        if fill < LEAF_MIN_FILL || half[0] > 6. * half[1] {
            continue;
        }
        // The crop: the members' box and a texel round it, so the bilinear edge fades.
        let (x0, x1) = members.iter().fold((sw, 0), |b, &i| (b.0.min(i % sw), b.1.max(i % sw)));
        let (y0, y1) = members.iter().fold((sh, 0), |b, &i| (b.0.min(i / sw), b.1.max(i / sw)));
        let (x0, y0, x1, y1) = (x0.saturating_sub(1), y0.saturating_sub(1), (x1 + 2).min(sw), (y1 + 2).min(sh));
        let (cw, ch) = (x1 - x0, y1 - y0);
        let mut texels = vec![[0f32; 4]; cw * ch];
        let member: std::collections::HashSet<usize> = members.iter().copied().collect();
        let (mut mean, mut weight) = ([0f32; 3], 0f32);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * sw + x;
                // Only this leaf's texels: a neighbour's edge in the box stays clear.
                let mut t = small[i];
                let edge = !member.contains(&i)
                    && [i.wrapping_sub(1), i + 1, i.wrapping_sub(sw), i + sw].iter().all(|j| !member.contains(j));
                if edge {
                    t[3] = 0.;
                }
                if t[3] > 0.5 {
                    (0..3).for_each(|k| mean[k] += t[k]);
                    weight += 1.;
                }
                texels[(y - y0) * cw + x - x0] = t;
            }
        }
        out.push(Sprite {
            w: cw,
            h: ch,
            texels,
            centre: [mx - x0 as f32, my - y0 as f32],
            axis,
            half,
            mean: mean.map(|m| m / weight.max(1.)),
        });
    }
    out
}

/// Rec. 709 luma.
fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The colour a leaf of `base` gives the texel at `lx`, `ly` of its own frame (`lx` along it, `a` and `b` its half length and
/// width), and how far out from its middle the texel is (0..1, for the leaf's dome); `None` off the leaf. Drawn: an ellipse lit
/// on one side, dark at its rim and midrib. Photographed: the sprite's texel, its colour as [`Leaves::own`] says.
fn leaf_at(
    photo: Option<(&Sprite, f32, f32)>,
    base: [f32; 3],
    lx: f32,
    ly: f32,
    a: f32,
    b: f32,
) -> Option<([f32; 3], f32)> {
    let r = (lx / a) * (lx / a) + (ly / b) * (ly / b);
    let Some((sprite, own, facing)) = photo else {
        if r > 1. {
            return None;
        }
        let across = ly / b;
        let k = (1.08 - 0.22 * r - 0.1 * across) * if across.abs() < 0.12 { 0.85 } else { 1. };
        return Some((base.map(|c| c * k), r));
    };
    let (texel, alpha) = sprite.sample(lx / a, ly / b)?;
    if alpha < 0.5 {
        return None;
    }
    let lift = luma(base) / luma(sprite.mean).max(1.);
    let rgb = std::array::from_fn(|k| {
        let tinted = base[k] * (texel[k] / sprite.mean[k].max(1.)).clamp(0.8, 1.25);
        let kept = texel[k] * lift;
        (tinted * (1. - own * KEEP) + kept * own * KEEP) * (1.04 - 0.12 * r.min(1.)) * facing
    });
    Some((rgb, r.min(1.)))
}

/// A leaf to stamp for the hash `id`: the photographed one it picks, how much of its colour it keeps and how lit it is,
/// with its half length and width: 0.75-1.25 of `a` long in its own proportions, narrowed as a leaf turned away from the
/// eye (seen edge-on a sliver, and darker or lighter as it faces the sky); without photographs none, `a` by `b`.
fn pick_leaf(leaves: Option<&Leaves>, id: u64, a: f32, b: f32) -> (Option<(&Sprite, f32, f32)>, f32, f32) {
    let Some(l) = leaves else { return (None, a, b) };
    let sprite = &l.sprites[(unit(id, 9) * l.sprites.len() as f32) as usize % l.sprites.len()];
    let la = a * (0.75 + 0.5 * unit(id, 10));
    let turn = 0.3 + 0.7 * unit(id, 11).sqrt();
    let facing = 0.8 + 0.3 * unit(id, 12) * turn;
    (Some((sprite, l.own, facing)), la, la * turn * sprite.half[1] / sprite.half[0].max(1.))
}

type Put<'a> = dyn Fn(&mut [[u8; 4]], &mut [f32], i64, i64, [f32; 3], f32, f32) + 'a;

/// A bare twig from `at` along `ang` (radians, y down), `len` texels, forking `depth` more times into two thinner, shorter
/// ones (two thirds as thick, at least 2 texels: thinner lines vanish from the picture's smaller mips under the alpha cut);
/// `width` texels thick at its base.
#[allow(clippy::too_many_arguments)]
fn fork(
    out: &mut [[u8; 4]],
    height: &mut [f32],
    put: &Put,
    at: [f32; 2],
    ang: f32,
    len: f32,
    depth: u32,
    width: i64,
    id: u64,
    tips: &mut Vec<[f32; 2]>,
) {
    let (sin, cos) = ang.sin_cos();
    let k = 0.75 + 0.3 * unit(id, 1);
    for step in 0..len as i32 {
        let (x, y) = (at[0] + cos * step as f32, at[1] + sin * step as f32);
        // Thick across the twig, whichever way it runs.
        for t in 0..width {
            let off = t as f32 - (width - 1) as f32 / 2.;
            put(out, height, (x - sin * off).round() as i64, (y + cos * off).round() as i64, [32., 26., 20.], k, 3.);
        }
    }
    let end = [at[0] + cos * len, at[1] + sin * len];
    if depth == 0 || len < 6. {
        tips.push(end);
        return;
    }
    for (j, side) in [-1f32, 1.].into_iter().enumerate() {
        let a = ang + side * (0.25 + 0.35 * unit(id, 2 + j as u64));
        let l = len * (0.55 + 0.2 * unit(id, 4 + j as u64));
        // A fork starts a little way back along its parent, not only at the tip.
        let back = 0.3 * unit(id, 6 + j as u64);
        let from = [end[0] - cos * len * back, end[1] - sin * len * back];
        fork(out, height, put, from, a, l, depth - 1, (width * 2 / 3).max(2), id * 7 + j as u64 + 1, tips);
    }
}

/// One crown cell at `origin` of the sheet `out` (`w` texels wide): three to five bare stems rising from the cell's foot and
/// forking five times (a hawthorn or hazel let grow over a cut hedge), a few of the species' leaves left at the twig tips.
#[allow(clippy::too_many_arguments)]
fn crown(
    out: &mut [[u8; 4]],
    height: &mut [f32],
    w: usize,
    (ox, oy): (usize, usize),
    id: u64,
    h: &Hedge,
    leaves: Option<&Leaves>,
) {
    let c = CELL as f32;
    let put = |out: &mut [[u8; 4]], height: &mut [f32], x: i64, y: i64, rgb: [f32; 3], k: f32, hh: f32| {
        if x < 0 || y < 0 || x >= CELL as i64 || y >= CELL as i64 {
            return;
        }
        let at = (oy + y as usize) * w + ox + x as usize;
        let t = [0, 1, 2].map(|i| (rgb[i] * k).clamp(1., 255.) as u8);
        out[at] = [t[0], t[1], t[2], 255];
        height[at] = hh;
    };
    let mut tips = Vec::new();
    let stems = 3 + (unit(id, 1) * 3.) as u64;
    for i in 0..stems {
        let x = c * (0.35 + 0.3 * unit(id, 10 + i));
        let ang = -std::f32::consts::FRAC_PI_2 + (unit(id, 20 + i) - 0.5) * 0.7;
        fork(out, height, &put, [x, c - 1.], ang, c * (0.28 + 0.15 * unit(id, 30 + i)), 5, 7, id * 31 + i, &mut tips);
    }
    // A leaf on one tip in four: the leaf the autumn left. The crown quads stand 1.1-1.9 m high from a 0.5 m cell, so its
    // leaves are drawn at 0.4 of a tuft's to keep their size.
    let a = (h.size * 2048. * 0.4).max(2.);
    for (k, tip) in tips.iter().enumerate() {
        let lid = id * 7919 + k as u64;
        if unit(lid, 1) > 0.25 {
            continue;
        }
        let base = if unit(lid, 2) < 0.6 { h.accent } else { h.leaf };
        let (photo, la, lb) = pick_leaf(leaves, lid, a, a / h.stretch);
        let ang = unit(lid, 3) * std::f32::consts::TAU;
        let (sin, cos) = ang.sin_cos();
        let reach = la.max(lb).ceil() as i32 + 1;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (lx, ly) = (dx as f32 * cos + dy as f32 * sin, -(dx as f32) * sin + dy as f32 * cos);
                if let Some((rgb, _)) = leaf_at(photo, base, lx, ly, la, lb) {
                    put(out, height, (tip[0] + dx as f32) as i64, (tip[1] + dy as f32) as i64, rgb, 0.9, 3.5);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture's mean colour (`paint_rect`, drawn leaf, the hue calmed as `hedgebox` does): HSV saturation, luma.
    fn mean_look(h: &Hedge) -> (f32, f32) {
        let (w, ht) = (512, 512);
        let mut pic = vec![[0u8; 4]; w * ht];
        paint_rect(&mut pic, w, ht, 3, h, false, None);
        calm_hue(&mut pic, 0.45);
        let n = pic.len() as f32;
        let m = [0, 1, 2].map(|i| pic.iter().map(|t| f32::from(t[i])).sum::<f32>() / n);
        let (hi, lo) = (m.iter().copied().fold(0., f32::max), m.iter().copied().fold(f32::MAX, f32::min));
        ((hi - lo) / hi, luma(m))
    }

    #[test]
    fn the_green_kinds_are_a_dull_evergreen_and_beech_a_dull_russet() {
        // The stage's conifer crowns render at saturation 0.30, its oaks 0.31; a picture renders about 0.03 above its own
        // (the lane hedge: 0.31 in the picture, 0.34 drawn, Chevron 1.46 km).
        let (_, lane) = mean_look(&LANE);
        for (name, h) in [("privet", PRIVET), ("conifer", CONIFER), ("hornbeam", HORNBEAM)] {
            let (sat, l) = mean_look(&h);
            assert!(sat <= 0.27 && (0.75..=1.1).contains(&(l / lane)), "{name}: {sat} {l} against {lane}");
        }
        let (sat, l) = mean_look(&BEECH);
        assert!(sat <= 0.31 * 1.3 - 0.03 && (0.9..=1.1).contains(&(l / lane)), "beech {sat} {l} against {lane}");
    }

    /// A scan sheet of two leaves (ellipses) and a thin arc: the leaves are cut out on their own axes, the arc is not a leaf.
    #[test]
    fn a_calmed_picture_keeps_its_light_and_dark_and_loses_its_camouflage() {
        let mut pic = vec![[60, 40, 20, 255], [20, 50, 20, 255], [30, 30, 30, 0], [10, 25, 10, 255]];
        calm_hue(&mut pic, 0.45);
        // The clear texel is untouched; each opaque one keeps its lightness, its red share nearer the others'.
        assert_eq!(pic[2], [30, 30, 30, 0]);
        let luma = |t: [u8; 4]| 0.299 * f32::from(t[0]) + 0.587 * f32::from(t[1]) + 0.114 * f32::from(t[2]);
        let red = |t: [u8; 4]| f32::from(t[0]) / (f32::from(t[0]) + f32::from(t[1]) + f32::from(t[2]));
        assert!((luma(pic[0]) - 43.8).abs() < 1. && (luma(pic[1]) - 37.6).abs() < 1.);
        assert!(red(pic[0]) - red(pic[1]) < 0.5 * (0.5 - 0.222));
    }

    #[test]
    fn leaves_are_cut_out_of_a_scan_and_thin_arcs_are_not() {
        let (w, h) = (512usize, 256usize);
        let mut rgba = vec![0u8; w * h * 4];
        let mut alpha = vec![0u8; w * h * 4];
        let mut put = |x: usize, y: usize, c: [u8; 3]| {
            let at = (y * w + x) * 4;
            rgba[at..at + 3].copy_from_slice(&c);
            alpha[at + 3] = 255;
        };
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32, y as f32);
                // Upright leaf, 120 x 60; a leaf lying along x, 160 x 64; an arc 4 texels thick.
                if ((fx - 100.) / 30.).powi(2) + ((fy - 128.) / 60.).powi(2) <= 1. {
                    put(x, y, [60, 120, 40]);
                }
                if ((fx - 300.) / 80.).powi(2) + ((fy - 128.) / 32.).powi(2) <= 1. {
                    put(x, y, [140, 90, 40]);
                }
                let r = (fx - 450.).hypot(fy - 128.);
                if (100. ..104.).contains(&r) && fx > 420. {
                    put(x, y, [200, 200, 200]);
                }
            }
        }
        let leaves = cut_leaves(w, h, &rgba, &alpha);
        assert_eq!(leaves.len(), 2);
        let (up, flat) = (&leaves[0], &leaves[1]);
        assert!((up.axis.abs() - std::f32::consts::FRAC_PI_2).abs() < 0.05, "{}", up.axis);
        assert!(flat.axis.abs() < 0.05, "{}", flat.axis);
        assert!((flat.half[0] / flat.half[1] - 2.5).abs() < 0.3);
        assert!(up.mean[1] > up.mean[0] && flat.mean[0] > flat.mean[1]);
        // Its middle is leaf, past its tip is not.
        assert!(flat.sample(0., 0.).is_some_and(|(_, a)| a > 0.9));
        assert!(flat.sample(1.3, 0.).is_none_or(|(_, a)| a < 0.5));
    }
}
