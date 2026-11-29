//! The picture of a trimmed hedge's card (`neat*` tags): small leaves scattered in layers on a dark base, drawn
//! procedurally (the source plant's photo only sizes the card), so every card of a species has the same mean colour and
//! tiles sideways: boxes laid edge to edge show no seam. The top wanders slowly (zero at both ends, so neighbours meet at
//! the same level), the foot is darker with stems showing.

/// One species' look. Colours are atlas texels (0..255, after the renderer's light gain is accounted for by the manifest's grade 1).
#[derive(Clone, Copy)]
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
}

pub const BEECH: Hedge = Hedge {
    leaf: [26., 21., 12.],
    tone: 0.22,
    accent: [22., 25., 11.],
    accent_share: 0.4,
    size: 0.011,
    stretch: 1.9,
    lean: 3.2,
    wave: 0.03,
    clump: 0.34,
};
pub const PRIVET: Hedge = Hedge {
    leaf: [21., 29., 16.],
    tone: 0.22,
    accent: [28., 35., 17.],
    accent_share: 0.2,
    size: 0.008,
    stretch: 1.8,
    lean: 3.2,
    wave: 0.025,
    clump: 0.16,
};
pub const CONIFER: Hedge = Hedge {
    leaf: [14., 21., 14.],
    tone: 0.2,
    accent: [20., 28., 17.],
    accent_share: 0.15,
    size: 0.009,
    stretch: 2.6,
    lean: 0.6,
    wave: 0.015,
    clump: 0.16,
};
pub const HORNBEAM: Hedge = Hedge {
    leaf: [30., 29., 15.],
    tone: 0.22,
    accent: [40., 33., 15.],
    accent_share: 0.3,
    size: 0.011,
    stretch: 1.8,
    lean: 3.2,
    wave: 0.03,
    clump: 0.16,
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
    let at = |dx: i64, dy: i64| unit((ix + dx).rem_euclid(cells as i64) as u64, ((iy + dy).rem_euclid(cells as i64) as u64) ^ seed << 32);
    let top = at(0, 0) * (1. - tx) + at(1, 0) * tx;
    let bottom = at(0, 1) * (1. - tx) + at(1, 1) * tx;
    top * (1. - ty) + bottom * ty
}

/// Fills `out` (`big` texels square, RGBA) with card `v`'s hedge: opaque from the top line down, clear above.
pub fn paint(out: &mut [[u8; 4]], big: usize, v: usize, h: &Hedge) {
    paint_rect(out, big, big, v, h, true);
}

/// A hedge face `w` by `h` texels (4 m by 2 m of it, say) that tiles sideways, opaque everywhere (`card` false), or a card's
/// picture with the clear sky above the top line (`card` true, square).
pub fn paint_rect(out: &mut [[u8; 4]], w: usize, ht: usize, v: usize, h: &Hedge, card: bool) {
    let big = w;
    let seed = v as u64 + 11;
    let bigf = w as f32;
    let hf = ht as f32;
    // Top line: a card-wide swell with a faster ripple, both zero at the ends.
    let top0 = if card { 0.2 * hf } else { -1e6 };
    let phase = [unit(seed, 1) * std::f32::consts::TAU, unit(seed, 2) * std::f32::consts::TAU];
    let top = |x: f32| {
        let t = x / bigf;
        let env = (std::f32::consts::PI * t).sin();
        top0 + if card { h.wave * hf * env } else { 0. } * ((std::f32::consts::TAU * t + phase[0]).sin() * 0.6 + (18.8 * t + phase[1]).sin() * 0.4)
    };
    let shade = |x: usize, y: usize| {
        let (u, w) = (x as f32 / bigf, y as f32 / hf);
        // Clumps of lighter and darker leaf over 6 and 20 cells, and the foot darker.
        let clump = 0.65 * blotch(u, w, 6, seed) + 0.35 * blotch(u, w, 20, seed + 7);
        let foot = ((w - 0.82) / 0.18).clamp(0., 1.);
        ((1. - 0.5 * h.clump) + h.clump * clump) * (1. - 0.55 * foot * foot)
    };
    let paint_px = |out: &mut [[u8; 4]], x: usize, y: usize, rgb: [f32; 3], k: f32| {
        let c = [0, 1, 2].map(|c| (rgb[c] * k).clamp(1., 255.) as u8);
        out[y * big + x] = [c[0], c[1], c[2], 255];
    };
    // Dark base so nothing shows through between leaves.
    for y in 0..ht {
        for x in 0..w {
            if (y as f32) >= top(x as f32) {
                paint_px(out, x, y, h.leaf, 0.42 * shade(x, y));
            }
        }
    }
    // Leaves in layers, back to front, each layer a little lighter. Positions wrap sideways.
    let a = (h.size * bigf).max(2.);
    let b = a / h.stretch;
    let layers = 5usize;
    let per_layer = (1.5 * (bigf * hf * 0.8) / (std::f32::consts::PI * a * b)) as usize;
    for layer in 0..layers {
        let light = 0.7 + 0.08 * layer as f32;
        for i in 0..per_layer {
            let id = (layer * 1_000_003 + i) as u64;
            let cx = unit(seed * 7919 + id, 3) * bigf;
            let cy = top0.max(0.) * 0.5 + unit(seed * 7919 + id, 4) * (hf - top0.max(0.) * 0.5);
            if card && cy < top(cx) - a * 0.6 {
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
            let reach = a.ceil() as i32 + 1;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let (px, py) = (cx + dx as f32, cy + dy as f32);
                    let y = py as i64;
                    if y < 0 || y >= ht as i64 {
                        continue;
                    }
                    let x = (px as i64).rem_euclid(big as i64) as usize;
                    let (lx, ly) = (dx as f32 * cos + dy as f32 * sin, -(dx as f32) * sin + dy as f32 * cos);
                    let r = (lx / a) * (lx / a) + (ly / b) * (ly / b);
                    if r > 1. || (card && (y as f32) < top(px) - a * 0.6) {
                        continue;
                    }
                    // Lit on one side of the leaf, dark at its rim and along its midrib.
                    let across = ly / b;
                    let k = light * own * shade(x, y as usize) * (1.08 - 0.22 * r - 0.1 * across) * if across.abs() < 0.12 { 0.85 } else { 1. };
                    paint_px(out, x, y as usize, base, k);
                }
            }
        }
    }
    // Stems at the foot: thin dark verticals, so the base reads as wood under the leaf.
    let stems = 60;
    for i in 0..stems {
        let x = (unit(seed, 100 + i as u64) * bigf) as usize;
        let y0 = (hf * (0.84 + 0.1 * unit(seed, 200 + i as u64))) as usize;
        let wide = 1 + (unit(seed, 300 + i as u64) * 2.) as usize;
        for y in y0..ht {
            for dx in 0..wide {
                let k = 0.5 + 0.2 * unit(seed, 400 + i as u64);
                paint_px(out, (x + dx) % big, y, [34., 26., 18.], k);
            }
        }
    }
}
