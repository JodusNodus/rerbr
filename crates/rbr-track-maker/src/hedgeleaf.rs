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
    accent: [24., 23., 11.],
    accent_share: 0.25,
    size: 0.0078,
    stretch: 1.9,
    lean: 3.2,
    wave: 0.03,
    clump: 0.24,
};
pub const PRIVET: Hedge = Hedge {
    leaf: [21., 29., 16.],
    tone: 0.22,
    accent: [28., 35., 17.],
    accent_share: 0.2,
    size: 0.0065,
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
    size: 0.008,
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
    let at = |dx: i64, dy: i64| {
        unit((ix + dx).rem_euclid(cells as i64) as u64, ((iy + dy).rem_euclid(cells as i64) as u64) ^ seed << 32)
    };
    let top = at(0, 0) * (1. - tx) + at(1, 0) * tx;
    let bottom = at(0, 1) * (1. - tx) + at(1, 1) * tx;
    top * (1. - ty) + bottom * ty
}

/// Share of the picture's noise above which the leaf is thin.
const THIN_AT: f32 = 0.66;

/// Shades the picture by its leaf height: hollows (lower than the blurred surroundings) and the layers' depth darker, leaf
/// edges facing the light (up and left) lighter, the outer leaves lightest. Tiles sideways.
fn relief(out: &mut [[u8; 4]], height: &[f32], w: usize, ht: usize, layers: f32) {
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
            let k = (0.72 + 0.4 * h / layers - 0.6 * hollow + 0.4 * lit).clamp(0.4, 1.4);
            for c in &mut px[..3] {
                *c = (f32::from(*c) * k).clamp(1., 255.) as u8;
            }
        }
    }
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
        top0 + if card { h.wave * hf * env } else { 0. }
            * ((std::f32::consts::TAU * t + phase[0]).sin() * 0.6 + (18.8 * t + phase[1]).sin() * 0.4)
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
    // Height of the leaf surface a texel shows (0 = the dark base, up to `layers`), for the relief pass.
    let mut height = vec![0f32; w * ht];
    // Thin spots: patches where the upper layers of leaf are mostly missing and the dark stems show.
    let thin = |x: f32, y: f32| {
        let (u, w) = (x / bigf, y / hf);
        ((blotch(u, w, 9, seed + 31) * 0.6 + blotch(u, w, 23, seed + 37) * 0.4 - THIN_AT) / 0.12).clamp(0., 1.)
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
            // In a thin spot most of the upper leaves are missing.
            if layer >= 1 && unit(seed * 7919 + id, 8) < 0.9 * thin(cx, cy) {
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
                    let k = light
                        * own
                        * shade(x, y as usize)
                        * (1.08 - 0.22 * r - 0.1 * across)
                        * if across.abs() < 0.12 { 0.85 } else { 1. };
                    paint_px(out, x, y as usize, base, k);
                    // A leaf is a shallow dome standing out of the layer under it.
                    height[y as usize * w + x] = layer as f32 + 0.8 * (1. - r) + 0.2;
                }
            }
        }
        // Twigs in the thin spots, between the layers: dark wood the leaves above partly cover.
        if layer == 1 {
            for i in 0..90u64 {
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
    relief(out, &height, w, ht, layers as f32);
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

/// Texels a fringe cell is across: the cell holds a leafy tuft 0.5 m wide and tall (512 texels a metre, as the face).
pub const CELL: usize = 256;

/// A sheet of leafy tufts (`w` x `ht` texels, `CELL` squares, a leaf's size and colours the face's): each cell is a clump
/// of leaves with a ragged top and sides, dense at the foot (which the hedge's face takes over) and clear around it, a few
/// sprigs standing out. Alpha 255 where there is leaf, 0 elsewhere (the colour under it the dark base, so a mip blends
/// to no halo). Quads of this sheet stand out of a hedge's top and faces and make its outline.
pub fn paint_fringe(out: &mut [[u8; 4]], w: usize, ht: usize, v: usize, h: &Hedge) {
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
                let reach = a.ceil() as i32 + 1;
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let (lx, ly) = (dx as f32 * cos + dy as f32 * sin, -(dx as f32) * sin + dy as f32 * cos);
                        let r = (lx / a) * (lx / a) + (ly / b) * (ly / b);
                        if r > 1. {
                            continue;
                        }
                        let across = ly / b;
                        let k = light
                            * own
                            * (1.08 - 0.22 * r - 0.1 * across)
                            * if across.abs() < 0.12 { 0.85 } else { 1. };
                        put(
                            out,
                            &mut height,
                            (cx + dx as f32) as i64,
                            (cy + dy as f32) as i64,
                            base,
                            k,
                            layer as f32 + 0.8 * (1. - r) + 0.2,
                        );
                    }
                }
            }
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
                for dy in -(a as i32)..=(a as i32) {
                    for dx in -(a as i32)..=(a as i32) {
                        let (px, py) = (dx as f32 * lc + dy as f32 * ls, -(dx as f32) * ls + dy as f32 * lc);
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
                    }
                }
            }
        }
    }
    relief(out, &height, w, ht, 4.);
}
