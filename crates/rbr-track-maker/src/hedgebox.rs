//! A clipped hedge's section as a real mesh: a long box with a rounded top, one tileable leaf picture
//! ([`crate::hedgeleaf`]) wrapped over its faces. Laid end to end by `hedgeset`, a village's trimmed hedge is one continuous
//! surface (no cards crossing, no seams); the top swells a little along each section and ends at the same height.

use crate::hedgeleaf::{self, Hedge};
use rbr_btb_writer::trees::SourcePart;

/// The face's picture, texels: 4 m of a face across (512 texels a metre), 4 m of the profile down (a tall section's
/// whole profile: no seam).
const FACE: (usize, usize) = (2048, 2048);
const FACE_METRES: f32 = 4.;
/// The leafy tufts below it: 8 x 2 cells of [`hedgeleaf::CELL`] texels, alpha-cut; the last cell is the swatches' (no tuft).
const FRINGE: (usize, usize) = (2048, 512);
/// The whole picture: the face over the tufts.
pub const PICTURE: (usize, usize) = (FACE.0, FACE.1 + FRINGE.1);
/// The face's share of the picture down: a texel under it is a tuft's or a swatch's, not the hull's.
#[cfg(test)]
pub const FACE_V: f32 = FACE.1 as f32 / PICTURE.1 as f32;
/// Half-depth of the box at the foot and the profile (share of the height at 1, share of the depth): the sides go up
/// straight, then round over into the top.
const PROFILE: [(f32, f32); 6] = [(1.0, 0.0), (1.0, 0.45), (1.0, 0.86), (0.88, 0.95), (0.55, 0.995), (0.0, 1.0)];
/// How far the body reaches below its base (m at a size of 1; a placement's size is 0.75 at the least, so 0.6 m): a
/// section's base runs straight between the ground at its two joints (`hedgesets`'s chain), and its foot floated over the
/// ground's bumps between them and over the lower side of a bank without it.
pub const SKIRT: f32 = 0.8;
const NORMALS: [(f32, f32); 6] = [(1., 0.), (1., 0.05), (1., 0.1), (0.7, 0.7), (0.3, 0.95), (0., 1.)];
/// A clipped hedge's profile and normals: its shoulders round over from 0.72 of the height, not 0.86. At 0.86 a trimmed
/// row drew a hard flat-topped box; the video's clipped rows have a rounded top (Theux 9.35 km s6638 left, finding 304).
const CLIP_PROFILE: [(f32, f32); 6] = [(1.0, 0.0), (1.0, 0.45), (1.0, 0.72), (0.9, 0.88), (0.6, 0.97), (0.0, 1.0)];
const CLIP_NORMALS: [(f32, f32); 6] = [(1., 0.), (1., 0.05), (1., 0.15), (0.8, 0.6), (0.4, 0.92), (0., 1.)];
/// Body stations a metre (with the tips', as many a section as the 4 a metre it had without them).
const PER_METRE: f32 = 3.8;
/// Share of a section's length at an open end that reaches into its neighbour (`hedgeset` lays the rest end to end), drawn
/// in to [`TIP_DRAW`] of the depth and height at the very end so the neighbour's face covers it. Sections overlapping by 30 %
/// with a 0.8 waist at each end drew a crease down the face and a sack between creases every 4 m (Theux 8.58 km,
/// /tmp/spa26/sheet-theux-4.jpg).
pub const TIP: f32 = 0.04;
const TIP_DRAW: f32 = 0.85;
/// A closed end is a flat face of the sides' picture, its edges rounded over this share of the height (the profile's top
/// rounds over 14 %), at most [`EDGE_DEPTH`] of the half depth, in [`EDGE_STEPS`] stations. A cap of 0.9 m on an ellipse
/// with the face's picture squeezed onto it drew a tall drum with a fan on its face (Chevron 4.95 km).
const EDGE: f32 = 0.14;
const EDGE_DEPTH: f32 = 0.6;
const EDGE_STEPS: usize = 4;
/// A rounded section (a row shorter than 1.5 times its height: a shrub, not a column) rounds off over half its length
/// either way, its depth on an ellipse at these shares of the half length, its top falling by [`DOME_FALL`] of the height.
const DOME_STEPS: [f32; 5] = [0.3, 0.6, 0.82, 0.94, 1.];
const DOME_FALL: f32 = 0.45;
/// A rough row's closed end (shag from [`ROUGH_END_SHAG`]) rounds off as a shrub does, over this share of its height and
/// at most [`ROUGH_END_LENGTH`] of the section: with a clipped row's flat face it stood as a cut column seen end on, a
/// wall of leaf with square corners where the row stops (Theux 1.84 and 8.56 km).
const ROUGH_END: f32 = 0.6;
const ROUGH_END_LENGTH: f32 = 0.35;
const ROUGH_END_SHAG: f32 = 0.5;
/// Share of the section's height a rough hedge's hull reaches: the tufts standing on it make the rest of the crown. A
/// clipped hedge's hull is its whole height ([`CLIP_TOP`]) and nothing stands over it: its tufts, shoots and face cards
/// stood as ragged spikes and flat cards over a cut top (Chevron 4.95 km, /tmp/spa26/sec/chevron09/07/change-2.jpg).
const HULL_TOP: f32 = 0.9;
const CLIP_TOP: f32 = 0.98;
/// A rough section this high (m at size 1) or more is a row of shrubs, not a wall: its hull stops at [`OPEN_HULL`] of the
/// height and leaf tufts and twig crowns ([`OPEN_TUFTS`] a metre) make the upper third, open against the sky (the video's
/// 4-5 m hazel rows, Chevron 4.4 and 4.7 km).
pub const OPEN_FROM: f32 = 2.6;
const OPEN_HULL: f32 = 0.68;
const OPEN_TUFTS: f32 = 14.;
/// The share of a rough top's swing such a row keeps (its tufts make the rest).
const OPEN_SWING: f32 = 0.45;
/// How far the face bulges and dents (m), and how much more a rough hedge's (at `shag` 1: billows of leaf, not a cut face);
/// a clipped face's, a few centimetres: its edges round off by about 0.1 m, its top stays flat.
const LUMP: f32 = 0.07;
const ROUGH_LUMP: f32 = 1.5;
/// A clipped face's: 0.025 m drew a ruler-straight top; the video's trimmed tops wobble by about a hand (Theux s6638 left).
const CLIP_LUMP: f32 = 0.06;
/// The lumps' waves: (radians a metre along, radians a unit up, share).
const LUMPS: [(f32, f32, f32); 3] = [(7.3, 5., 0.5), (13.1, -9., 0.3), (23., 17., 0.2)];
/// Bare sprigs and crowns a metre over a rough hedge's top, at least (at `shag` 1).
const SPRIGS: f32 = 1.2;
/// The levels a section's top ends at, [`LEVEL_SWING`] of the height apart on a rough hedge (at `shag` 1; a clipped one's
/// are one level): `hedgeset` lays each section from the level its neighbour ends at, by smooth noise along the row, so the
/// top wanders over the whole row with no step and no node at the joints. The video's lane rows wander by a few decimetres
/// over several metres (Theux 8.58 and 8.9 km, Chevron 4.72 km).
pub const LEVELS: usize = 3;
const LEVEL_SWING: f32 = 0.22;
/// Inside a section the top, the depth, the lean and each face's bulge vary by sines of 3, 4, 5 and 7 half waves over it
/// (1.1-2.7 m on a 4 m section), zero at the joints only: one half wave, a dome a section, read as a sack every 4 m.
const HARMONICS: [f32; 4] = [3., 4., 5., 7.];
const WEIGHTS: [f32; 4] = [0.4, 0.3, 0.2, 0.1];
/// The sines' reach: the top's share of the height (a rough top at `shag` 1, a clipped one), the depth's share, the lean (m),
/// and a rough face's bulge out of its middle height (m at `shag` 1). At 0.06 of the height, 0.06 m of lean and no bulge a
/// rough row read as a painted wall with a ruler-straight top and vertical faces (Theux 8.26 and 8.58 km, round 2); the
/// video's grown-out rows wander by a few decimetres, lean and billow out (Theux 8.58 km, Chevron 4.72 km).
const TOP_ROUGH: f32 = 0.1;
const TOP_CLIP: f32 = 0.03;
const DEPTH_SWAY: f32 = 0.08;
const LEAN: f32 = 0.06;
const LEAN_ROUGH: f32 = 0.2;
const BULGE: f32 = 0.16;

/// How a section's height, depth and lean wander along it: from the level at one joint to the level at the other, with
/// sines over its core (the part between the open ends' tips) zero at both joints.
struct Shape {
    /// The top's level (share of the height off 1) at either end.
    levels: [f32; 2],
    amp: [[f32; 4]; 5],
    /// The core's ends (t).
    core: [f32; 2],
    /// The share of the height's sines.
    top: f32,
    /// The species' [`Hedge::shag`]: how much rougher than a clipped hedge.
    shag: f32,
    /// The share of the height's swing kept.
    swing: f32,
}

impl Shape {
    fn new(seed: usize, levels: [usize; 2], ends: Ends, shag: f32, swing: f32) -> Self {
        let level = |l: usize| (l as f32 - 1.) * if shag > 0. { LEVEL_SWING * shag } else { 0. };
        let (closed0, closed1) = ends.closed();
        Self {
            levels: levels.map(level),
            amp: std::array::from_fn(|o| {
                std::array::from_fn(|i| (unit(seed as u64 * 31 + 5, (o * 4 + i) as u64) * 2. - 1.) * WEIGHTS[i])
            }),
            core: [if closed0 { 0. } else { TIP }, if closed1 { 1. } else { 1. - TIP }],
            top: if shag > 0. { TOP_ROUGH * (0.5 + 0.5 * shag) } else { TOP_CLIP },
            shag,
            swing,
        }
    }

    /// Where `t` lies in the core (0..1, held at the ends).
    fn core(&self, t: f32) -> f32 {
        ((t - self.core[0]) / (self.core[1] - self.core[0])).clamp(0., 1.)
    }

    fn wave(&self, o: usize, c: f32) -> f32 {
        HARMONICS.iter().zip(&self.amp[o]).map(|(k, a)| a * (k * std::f32::consts::PI * c).sin()).sum()
    }

    /// Height factor, depth factor and the top's lean across (m) at `t` (0..1 along the section).
    fn at(&self, t: f32) -> (f32, f32, f32) {
        let c = self.core(t);
        let ramp = c * c * (3. - 2. * c);
        let level = self.levels[0] + (self.levels[1] - self.levels[0]) * ramp;
        let lean = LEAN + (LEAN_ROUGH - LEAN) * self.shag;
        (
            1. + self.swing * (level + self.top * self.wave(0, c)),
            1. + DEPTH_SWAY * self.wave(1, c),
            lean * self.wave(2, c),
        )
    }

    /// How far a rough face (`side` 0 at -z, 1 at +z) bulges out (m) at `t` along and `y` up (unit): most at mid height,
    /// none at the foot or on the top.
    fn bulge(&self, t: f32, y: f32, side: usize) -> f32 {
        BULGE * self.shag * self.wave(3 + side, self.core(t)) * (std::f32::consts::PI * y.clamp(0., 1.)).sin()
    }
}

/// Where a shoot, a leaf tip or a blade takes its colour: a plain block of the picture's lowest rows (the foot of the face,
/// hidden by the grass), [`SWATCH`] texels each.
#[derive(Clone, Copy)]
enum Swatch {
    Stem,
    Leaf,
    Grass,
    Dry,
}

fn swatch_uv(s: Swatch) -> [f32; 2] {
    let i = s as usize;
    let (x, y) = swatch_origin();
    [(x as f32 + SWATCH * i as f32 + SWATCH / 2.) / PICTURE.0 as f32, (y as f32 + SWATCH / 2.) / PICTURE.1 as f32]
}

const SWATCH: f32 = 48.;

/// How much of a texel's own hue (against the picture's mean, its lightness kept) the picture keeps: the photographed
/// leaves' green, tan and brown read as a camouflage print at 10-40 m (red share's spread over 4 px blocks 2.5-2.8 x100 in
/// our hedges against 1.5-2.0 in the video's, Chevron 4.45 and 4.97 km).
const HUE_KEEP: f32 = 0.45;
/// The share of the leaves' light and dark a clipped face keeps: in full the face's luma spread in driver's-eye shots was
/// 26-29 against the video's 12.3 (Chevron 4.72 km) and 20.5 against 13.8 (4.45 km).
pub const LIGHT_KEEP: f32 = 0.35;
/// A rough (untrimmed) face's: at [`LIGHT_KEEP`] its leaves read as paint at 5-20 m (Theux 8.26-8.9 km, round 2).
pub const ROUGH_LIGHT_KEEP: f32 = 0.7;

/// Top left texel of the swatch row: the middle of the tuft sheet's last cell.
fn swatch_origin() -> (usize, usize) {
    let c = hedgeleaf::CELL;
    (FRINGE.0 - c + (c - 4 * SWATCH as usize) / 2, PICTURE.1 - c + (c - SWATCH as usize) / 2)
}

/// Which ends of a section are closed: none (a section inside a row), the one at +x (a row's end; the row's first is laid
/// turned round), both (a row of one section), or both and rounded off over the whole length (a shrub).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    Open,
    Last,
    Both,
    Round,
}

impl Ends {
    /// Whether the end at -x and the one at +x are closed.
    fn closed(self) -> (bool, bool) {
        match self {
            Self::Open => (false, false),
            Self::Last => (false, true),
            Self::Both | Self::Round => (true, true),
        }
    }
}

/// A section's hull top at the middle level and how far a level raises it, shares of the section's `height` (m at size 1)
/// as rough as `shag`: what `hedgeset` levels neighbours by.
pub fn top_line(shag: f32, height: f32) -> [f32; 2] {
    let top = hull_top(shag, height);
    let swing = if top < HULL_TOP { OPEN_SWING } else { 1. };
    [top, if shag > 0. { top * swing * LEVEL_SWING * shag } else { 0. }]
}

/// Share of the section's height its hull reaches: clipped, rough, or a rough row's closed lower two thirds.
fn hull_top(shag: f32, height: f32) -> f32 {
    match () {
        _ if shag <= 0. => CLIP_TOP,
        _ if height >= OPEN_FROM => OPEN_HULL,
        _ => HULL_TOP,
    }
}

fn unit(a: u64, b: u64) -> f32 {
    let mut z = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.
}

/// A species' picture: the face (opaque, tiles sideways) over the sheet of alpha-cut tufts, of photographed `leaves` if given,
/// keeping `light` of the leaves' light and dark ([`LIGHT_KEEP`], [`ROUGH_LIGHT_KEEP`]).
pub fn picture(species: &Hedge, seed: usize, leaves: Option<&hedgeleaf::Leaves>, light: f32) -> Vec<[u8; 4]> {
    let mut rgba = vec![[0u8; 4]; PICTURE.0 * PICTURE.1];
    hedgeleaf::paint_rect(&mut rgba[..FACE.0 * FACE.1], FACE.0, FACE.1, seed, species, false, leaves);
    hedgeleaf::paint_fringe(&mut rgba[FACE.0 * FACE.1..], FRINGE.0, FRINGE.1, seed, species, leaves);
    hedgeleaf::calm_hue(&mut rgba, HUE_KEEP);
    hedgeleaf::calm_light(&mut rgba, light);
    // The swatches: stem, leaf tip, grass, dry grass (atlas texels, as the leaves').
    let colours = [
        [52., 40., 25.],
        [species.accent[0] * 1.25, species.accent[1] * 1.25, species.accent[2] * 1.2],
        [30., 38., 15.],
        [46., 43., 21.],
    ];
    let (x0, y0) = swatch_origin();
    for (i, c) in colours.iter().enumerate() {
        for y in y0..y0 + SWATCH as usize {
            for x in x0 + i * SWATCH as usize..x0 + (i + 1) * SWATCH as usize {
                rgba[y * PICTURE.0 + x] = [c[0] as u8, c[1] as u8, c[2] as u8, 255];
            }
        }
    }
    rgba
}

/// The section of `length` x `height` x `depth` metres in the unit space ([`SourcePart`]: x along in -1..1, y up 0..1, z across)
/// wearing `pic` ([`picture`]), of the form `shape` (its own lumps, bulges and tufts), closed as `ends` says, its top
/// from the level `levels.0` at -x to `levels.1` at +x ([`LEVELS`]), as rough as `shag` ([`Hedge::shag`]: a field hedge's
/// tufts are more, bigger and lean further out), with `crowns` bare twig crowns a metre standing out of the top (a rough
/// hedge's picture only: [`hedgeleaf::CROWN_FROM`]).
#[allow(clippy::too_many_arguments)]
pub fn part(
    pic: &[[u8; 4]],
    shape: usize,
    length: f32,
    height: f32,
    depth: f32,
    ends: Ends,
    levels: [usize; 2],
    shag: f32,
    crowns: f32,
) -> SourcePart {
    let seed = shape;
    let texture = (PICTURE.0 as u32, PICTURE.1 as u32, pic.iter().flatten().copied().collect::<Vec<u8>>());
    // The game reads v down the picture from its first row (the card renderer and the viewer alike). The face is laid from
    // the foot up (its last rows are the dark foot) by the metres walked up the profile: a 3.4 m section is one surface,
    // where courses of a 1.6 m one stacked a foot band and a seam every course (Chevron 4.45 km).
    let face = FACE.1 as f32 / PICTURE.1 as f32;
    let walked = |up: f32| (1. - up / FACE_METRES).clamp(0., 1.) * face;
    // The profile as (z, y) in the unit space, both sides, base to base over the top.
    let half_unit = depth / length;
    let mut ring: Vec<(f32, f32, f32, f32)> = Vec::new(); // z, y (unit), nz, ny
                                                          // The foot is the skirt's, below the base.
    let below = |y: f32| if y > 0. { y } else { -SKIRT / height };
    let (profile, normals) = if shag <= 0. { (&CLIP_PROFILE, &CLIP_NORMALS) } else { (&PROFILE, &NORMALS) };
    for (&(d, y), &(nz, ny)) in profile.iter().zip(normals) {
        ring.push((-d * half_unit, below(y), -nz, ny));
    }
    for (&(d, y), &(nz, ny)) in profile.iter().zip(normals).rev().skip(1) {
        ring.push((d * half_unit, below(y), nz, ny));
    }
    let middle = PROFILE.len() - 1;
    let mut p = SourcePart {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        albedo: Some(texture),
        cut: None,
    };
    let (closed0, closed1) = ends.closed();
    let half = depth / 2.;
    // A closed end's rounding from where it starts: metres along, depth and top drawn in (m), metres walked round the side.
    let rounding: Vec<[f32; 4]> = {
        let dome = |reach: f32| -> Vec<[f32; 3]> {
            std::iter::once(0.)
                .chain(DOME_STEPS)
                .map(|u| {
                    let f = (1. - u * u).max(0.).sqrt().max(0.05);
                    [reach * u, half * (1. - f), height * DOME_FALL * (1. - f)]
                })
                .collect()
        };
        let drawn: Vec<[f32; 3]> = if ends == Ends::Round {
            dome(length / 2.)
        } else if shag >= ROUGH_END_SHAG {
            dome((ROUGH_END * height).min(ROUGH_END_LENGTH * length))
        } else {
            let edge = (EDGE * height).min(EDGE_DEPTH * half);
            (0..=EDGE_STEPS)
                .map(|j| {
                    let a = j as f32 / EDGE_STEPS as f32 * std::f32::consts::FRAC_PI_2;
                    [edge * a.sin(), edge * (1. - a.cos()), edge * (1. - a.cos())]
                })
                .collect()
        };
        let mut round = 0.;
        drawn
            .iter()
            .enumerate()
            .map(|(j, d)| {
                if j > 0 {
                    round += (d[0] - drawn[j - 1][0]).hypot(d[1] - drawn[j - 1][1]);
                }
                [d[0], d[1], d[2], round]
            })
            .collect()
    };
    let reach = rounding.last().map_or(0., |r| r[0]) / length;
    // The picture across: the core's ends at its edges (the picture tiles sideways, so neighbours meet without a seam),
    // `metres` a unit of it. Round a closed end it runs back from where the rounding starts, by the metres walked round
    // (the top's middle by the metres along): the end's face wears the sides' leaf at their size.
    let metres = length * (1. - 2. * TIP);
    let u_at = |t: f32| (t - TIP) / (1. - 2. * TIP);
    // Past the picture's edges (an open end's tip, mostly inside its neighbour) it is mirrored back, not smeared: a clamped
    // edge drew a streaked collar at every joint where a tip showed (Theux 8.58 km).
    let inside = |u: f32| {
        (if u < 0. {
            -u
        } else if u > 1. {
            2. - u
        } else {
            u
        })
        .clamp(0., 1.)
    };
    // Stations: t, shares of the depth and the height, and round a closed end where its picture starts, which way it runs
    // and the metres along and round.
    type Station = (f32, f32, f32, Option<[f32; 4]>);
    let mut stations: Vec<Station> = Vec::new();
    let (lo, hi) = (if closed0 { reach } else { TIP }, if closed1 { 1. - reach } else { 1. - TIP });
    // Where the picture round the end at -x (`true`) or +x starts and which way it runs: back from where the rounding
    // starts; a shrub's halves from the picture's edges, which meet in its middle (either way from there it is longer than
    // the picture's half).
    let start = |minus: bool| match (ends == Ends::Round, minus) {
        (true, true) => (1., -1.),
        (true, false) => (0., 1.),
        (false, true) => (u_at(lo), 1.),
        (false, false) => (u_at(hi), -1.),
    };
    if closed0 {
        for r in rounding.iter().skip(1).rev() {
            stations.push((
                lo - r[0] / length,
                1. - r[1] / half,
                1. - r[2] / height,
                Some([start(true).0, start(true).1, r[0], r[3]]),
            ));
        }
    } else {
        stations.push((0., TIP_DRAW, TIP_DRAW, None));
    }
    let body = ((hi - lo) * length * PER_METRE).round() as usize;
    if body == 0 {
        stations.push((lo, 1., 1., None));
    }
    stations.extend((0..=body).filter(|_| body > 0).map(|i| (lo + (hi - lo) * i as f32 / body as f32, 1., 1., None)));
    if closed1 {
        for r in rounding.iter().skip(1) {
            stations.push((
                hi + r[0] / length,
                1. - r[1] / half,
                1. - r[2] / height,
                Some([start(false).0, start(false).1, r[0], r[3]]),
            ));
        }
    } else {
        stations.push((1., TIP_DRAW, TIP_DRAW, None));
    }
    let top = hull_top(shag, height);
    let shape = Shape::new(seed, levels, ends, shag, if top < HULL_TOP { OPEN_SWING } else { 1. });
    // An open row's hull is its closed core, lumped as a field hedge's half: whole it read as smooth sacks (Chevron 4.72 km).
    let lump_m = match () {
        _ if shag <= 0. => CLIP_LUMP,
        _ if top < HULL_TOP => LUMP * (1. + 0.5 * ROUGH_LUMP * shag),
        _ => LUMP * (1. + ROUGH_LUMP * shag),
    };
    // The lumps: standing waves zero at the joints, two to a band so their nodes do not line up.
    let core_m = length * (shape.core[1] - shape.core[0]);
    let phase: Vec<f32> = (0..6).map(|i| unit(seed as u64 * 31 + 5, 20 + i) * std::f32::consts::TAU).collect();
    let lumps = |c: f32, y: f32, side: usize| -> f32 {
        LUMPS
            .iter()
            .enumerate()
            .map(|(j, &(along, up, share))| {
                let k = (along * core_m / std::f32::consts::PI).round().max(1.);
                let ph = phase[side + j] + y * up;
                let pi = std::f32::consts::PI;
                share * ((k * pi * c).sin() * ph.cos() + ((k + 1.) * pi * c).sin() * ph.sin()) * 0.7
            })
            .sum()
    };
    // Every other shape wears the picture mirrored: the sections of a row do not repeat one 4 m picture.
    let flip = seed % 2 == 1;
    let to_metres = |q: [f32; 3]| [q[0] * length / 2., q[1] * height, q[2] * length / 2.];
    for &(t, f_depth, f_height, fold) in &stations {
        let (h_mul, d_mul, lean) = shape.at(t);
        let x = -1. + 2. * t;
        let c = shape.core(t);
        let first = p.positions.len();
        for (k, &(z, y, nz, ny)) in ring.iter().enumerate() {
            // Lumps: the face bulges and dents a few centimetres (more on the top), the foot stays put.
            let side = if k < PROFILE.len() { 0 } else { 3 };
            let lump = lump_m * lumps(c, y, side) * y.clamp(0., 0.3) / 0.3 * (0.6 + 0.4 * ny);
            let yy = y * (1. + (h_mul * f_height * top - 1.) * ((y - 0.3) / 0.4).clamp(0., 1.));
            let bulge = if shape.shag > 0. { nz * shape.bulge(t, y, usize::from(k >= PROFILE.len())) } else { 0. };
            p.positions.push([
                x,
                yy + ny * lump / height,
                z * f_depth * d_mul + (nz * (lump + bulge) + lean * y * y) * 2. / length,
            ]);
            // Half true, half up: foliage is lit as a mass, not as a plank. A clipped face's normal also leans with its
            // lumps' slope, along and up, so the sun lights it in patches: with the profile's alone its face was one flat
            // tone (Theux s6638, finding 304).
            let n = [0., 0.5 * ny + 0.5, 0.5 * nz];
            let n = if shape.shag > 0. {
                n
            } else {
                let (e, ramp) = (0.01, y.clamp(0., 0.3) / 0.3 * (0.6 + 0.4 * ny) * lump_m);
                let along = ramp * (lumps(c + e, y, side) - lumps(c - e, y, side)) / (2. * e * core_m.max(1e-3));
                let up = ramp * (lumps(c, y + e, side) - lumps(c, y - e, side)) / (2. * e * height);
                // Up the face: the profile's tangent on this side.
                let (tz, ty) = if nz < 0. { (ny, -nz) } else { (-ny, nz) };
                [-along, n[1] - up * ty, n[2] - up * tz]
            };
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            p.normals.push([n[0] / l, n[1] / l, n[2] / l]);
            let u = match fold {
                None => u_at(t),
                Some([from, way, along, round]) => {
                    let w = (z.abs() / half_unit).min(1.);
                    from + way * (along * (1. - w) + round * w) / metres
                }
            };
            let u = inside(u);
            p.uvs.push([if flip { 1. - u } else { u }, 0.]);
        }
        // v: the metres walked up each side from its foot (the top's middle from the left).
        let ring_m: Vec<[f32; 3]> = p.positions[first..].iter().map(|&q| to_metres(q)).collect();
        let step = |a: [f32; 3], b: [f32; 3]| (a[1] - b[1]).hypot(a[2] - b[2]);
        // From the base: the skirt below it wears the foot's rows.
        let mut up = -SKIRT;
        for k in 0..=middle {
            if k > 0 {
                up += step(ring_m[k], ring_m[k - 1]);
            }
            p.uvs[first + k][1] = walked(up);
        }
        up = -SKIRT;
        for k in (middle + 1..ring.len()).rev() {
            if k + 1 < ring.len() {
                up += step(ring_m[k], ring_m[k + 1]);
            }
            p.uvs[first + k][1] = walked(up);
        }
    }
    let r = ring.len() as u16;
    for s in 0..stations.len() as u16 - 1 {
        for k in 0..r - 1 {
            let (a, b, c, d) = (s * r + k, s * r + k + 1, (s + 1) * r + k + 1, (s + 1) * r + k);
            p.indices.extend([a, b, c, a, c, d]);
        }
    }
    // A closed end's face: a fan from the foot's middle over its last ring, the sides' picture laid flat on it, running on
    // from where the rounding left it.
    for (closed, s, way) in [(closed0, 0, -1f32), (closed1, stations.len() - 1, 1.)] {
        let Some([from, back, _, round]) = stations[s].3.filter(|_| closed) else { continue };
        let tip: Vec<[f32; 3]> = p.positions[s * r as usize..(s + 1) * r as usize].to_vec();
        let wide = tip.iter().map(|q| q[2].abs()).fold(0., f32::max) * length / 2.;
        let base = p.positions.len() as u16;
        let n = std::f32::consts::FRAC_1_SQRT_2;
        for q in std::iter::once([tip[0][0], tip[0][1], 0.]).chain(tip.iter().copied()) {
            let m = to_metres(q);
            let u = inside(from + back * (round + wide - m[2].abs()) / metres);
            p.positions.push(q);
            p.normals.push([way * n, n, 0.]);
            p.uvs.push([if flip { 1. - u } else { u }, walked(m[1])]);
        }
        for k in 0..r - 1 {
            let (a, b) = (base + 1 + k, base + 2 + k);
            p.indices.extend(if way > 0. { [base, a, b] } else { [base, b, a] });
        }
    }
    let stations: Vec<(f32, f32, f32)> = stations.iter().map(|s| (s.0, s.1, s.2)).collect();
    life(&mut p, seed as u64, [length, height, depth], &stations, &shape, top);
    fringe(&mut p, seed as u64, [length, height, depth], &stations, &shape, crowns, top);
    p
}

/// Shoots standing out of the top and the faces (10-30 cm, a few a metre) and grass blades at the foot: thin triangles
/// coloured from spots of the face picture ([`Swatch`]).
fn life(
    p: &mut SourcePart,
    seed: u64,
    [length, height, depth]: [f32; 3],
    stations: &[(f32, f32, f32)],
    shape: &Shape,
    top: f32,
) {
    // Metres -> unit space (x and z span half the length either way).
    let to_unit = |m: [f32; 3]| [m[0] * 2. / length, m[1] / height, m[2] * 2. / length];
    let (first, last) = (stations[0].0, stations[stations.len() - 1].0);
    // A thin triangle's normal is straight up: with the face's own (level) normal the sun, low in November, leaves one side black.
    let tri = |p: &mut SourcePart, pts: [[f32; 3]; 3], sw: Swatch| {
        let base = p.positions.len() as u16;
        for q in pts {
            p.positions.push(to_unit(q));
            p.normals.push([0., 1., 0.]);
            p.uvs.push(swatch_uv(sw));
        }
        p.indices.extend([base, base + 1, base + 2]);
    };
    let along_m = |t: f32| (t - 0.5) * length;
    let top_at = |t: f32| -> (f32, f32) {
        // Depth and height shares at t from the stations (nearest).
        let (_, fd, fh) = nearest(stations, t);
        let (hm, dm, _) = shape.at(t);
        (fd * dm, fh * hm * top)
    };
    // Shoots: ~3.5 a metre (none on a clipped hedge: its faces and top are cut).
    // Each a tapered stem (two crossed triangles) and a tuft of three leaves at its tip.
    let count = if shape.shag > 0. { (length * 3.5) as u64 } else { 0 };
    for i in 0..count {
        let t = first + (last - first) * unit(seed + 1, i);
        let (fd, fh) = top_at(t);
        // Where on the profile: half on the top, a quarter each on the faces (higher up).
        let pick = unit(seed + 2, i);
        let (side, up) =
            if pick < 0.5 { (0., 1.) } else { (if pick < 0.75 { -1. } else { 1. }, 0.45 + 0.5 * unit(seed + 3, i)) };
        let (z, y) = if side == 0. {
            ((unit(seed + 4, i) - 0.5) * 0.7 * depth * fd, height * fh)
        } else {
            (side * 0.5 * depth * fd, height * up * fh)
        };
        let x = along_m(t);
        let len = 0.10 + 0.20 * unit(seed + 5, i);
        // Out along the face's normal, leaning up and a little along the row.
        let out_z = side * 0.8;
        let dir =
            [(unit(seed + 6, i) - 0.5) * 0.5, (if side == 0. { 1. } else { 0.5 }) + 0.2 * unit(seed + 7, i), out_z];
        let l = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        let d = [dir[0] / l, dir[1] / l, dir[2] / l];
        let base = [x, y - 0.03, z];
        let tip = [x + d[0] * len, y - 0.03 + d[1] * len, z + d[2] * len];
        let w = 0.012;
        tri(p, [[x - w, base[1], z], [x + w, base[1], z], tip], Swatch::Stem);
        tri(p, [[x, base[1], z - w], [x, base[1], z + w], tip], Swatch::Stem);
        // The tuft: three small leaves around the tip.
        for j in 0..3u64 {
            let a = (j as f32 + unit(seed + 8, i)) * std::f32::consts::TAU / 3.;
            let r = 0.022 + 0.02 * unit(seed + 9, i * 3 + j);
            let c = [tip[0] + a.cos() * r, tip[1] + 0.02 + a.sin() * r * 0.8, tip[2] + a.sin() * r * 0.6];
            tri(p, [[tip[0] - 0.012, tip[1] - 0.02, tip[2]], [tip[0] + 0.012, tip[1] - 0.02, tip[2]], c], Swatch::Leaf);
        }
    }
    // Grass at the foot: tufts of two blades, both faces, every 0.5 m or so.
    let tufts = (length * 2.) as u64;
    for side in [-1f32, 1.] {
        for i in 0..tufts {
            let t = first + (last - first) * (i as f32 + unit(seed + 10 + side as u64, i)) / tufts as f32;
            let (fd, _) = top_at(t);
            let (x, z) = (along_m(t), side * (0.5 * depth * fd + 0.04 * unit(seed + 12, i)));
            let sw = if unit(seed + 13, i) < 0.35 { Swatch::Dry } else { Swatch::Grass };
            for j in 0..2u64 {
                let h = 0.08 + 0.17 * unit(seed + 14, i * 3 + j);
                let lean = (unit(seed + 15, i * 3 + j) - 0.5) * 0.12;
                let (dx, dz) = ((j as f32 - 0.5) * 0.04, side * (0.03 + 0.06 * unit(seed + 16, i * 3 + j)));
                tri(p, [[x + dx - 0.008, 0., z], [x + dx + 0.008, 0., z], [x + dx + lean, h, z + dz]], sw);
            }
        }
    }
}

/// Quads with ids from this on take a crown cell of the sheet.
const CROWN_ID: u64 = 1 << 40;

fn nearest(stations: &[(f32, f32, f32)], t: f32) -> (f32, f32, f32) {
    stations.iter().copied().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).unwrap_or((t, 1., 1.))
}

/// Quads of the picture's alpha-cut tufts ([`hedgeleaf::paint_fringe`]) standing out of the top and the faces and at the
/// foot: the silhouette's leafy edge. Some across the row (seen along the road), some along it, some leaning out of the
/// faces; sized and spaced by hash, bigger where the row grows taller, smaller towards a capped end.
fn fringe(
    p: &mut SourcePart,
    seed: u64,
    [length, height, depth]: [f32; 3],
    stations: &[(f32, f32, f32)],
    shape: &Shape,
    crowns: f32,
    top: f32,
) {
    let to_unit = |m: [f32; 3]| [m[0] * 2. / length, m[1] / height, m[2] * 2. / length];
    let (first, last) = (stations[0].0, stations[stations.len() - 1].0);
    let cells_across = FRINGE.0 / hedgeleaf::CELL;
    let cells = cells_across * (FRINGE.1 / hedgeleaf::CELL) - 1;
    // A rough hedge's sheet: leafy tufts first, bare crowns after.
    let tufts = if shape.shag > 0. { hedgeleaf::CROWN_FROM } else { cells };
    let inset = 3.;
    let quad = |p: &mut SourcePart,
                id: u64,
                base: [f32; 3],
                dir: [f32; 3],
                out: [f32; 2],
                tilt: f32,
                w: f32,
                h: f32,
                lift: f32| {
        let (from, to) = if id >= CROWN_ID { (tufts, cells) } else { (0, tufts) };
        let cell = from + (unit(id, 90) * (to - from) as f32) as usize % (to - from).max(1);
        let (cx, cy) = ((cell % cells_across) as f32, (cell / cells_across) as f32);
        let c = hedgeleaf::CELL as f32;
        let (u0, u1) = ((cx * c + inset) / PICTURE.0 as f32, ((cx + 1.) * c - inset) / PICTURE.0 as f32);
        let y0 = FACE.1 as f32 + cy * c;
        let (v_top, v_bottom) = ((y0 + inset) / PICTURE.1 as f32, (y0 + c - inset) / PICTURE.1 as f32);
        let flip = unit(id, 91) < 0.5;
        let up = [out[0] * tilt.sin(), tilt.cos(), out[1] * tilt.sin()];
        let corner = |side: f32, rise: f32| {
            [
                base[0] + dir[0] * side * w / 2. + up[0] * rise * h,
                base[1] + dir[1] * side * w / 2. + up[1] * rise * h,
                base[2] + dir[2] * side * w / 2. + up[2] * rise * h,
            ]
        };
        let first_index = p.positions.len() as u16;
        for (side, rise, u, v) in
            [(-1., 0., u0, v_bottom), (1., 0., u1, v_bottom), (1., 1., u1, v_top), (-1., 1., u0, v_top)]
        {
            let u = if flip { u0 + u1 - u } else { u };
            p.positions.push(to_unit(corner(side, rise)));
            // Lit as the face it leans out of (`lift` how much of it is up), the colour's own shading kept.
            let n = [out[0] * (1. - lift), lift, out[1] * (1. - lift)];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            p.normals.push([n[0] / l, n[1] / l, n[2] / l]);
            p.uvs.push([u, v]);
        }
        let i = first_index;
        p.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    };
    let along_m = |t: f32| (t - 0.5) * length;
    let place = |t: f32| {
        let (_, fd, fh) = nearest(stations, t);
        let (hm, dm, lean) = shape.at(t);
        (fd * dm, fh * hm * top, lean)
    };
    let rough = 1. + shape.shag;
    // A clipped hedge has only its foot's tufts: no leaf cards over its top or out of its faces.
    let cut = shape.shag <= 0.;
    let per = |rate: f32| if cut { 0 } else { (length * rate * rough) as u64 };
    let jit = |t: u64, n: u64, k: u64| unit(seed * 1000 + t, n * 131 + k);
    // 1: on the top, along the row, leaning out to either side.
    for i in 0..per(9.) {
        let t = first + (last - first) * (i as f32 + jit(1, i, 0)) / per(9.) as f32;
        let (fd, fh, lean) = place(t);
        let big = if jit(1, i, 1) < 0.15 { 1.3 } else { 1. };
        let size = (0.8 + 0.7 * jit(1, i, 2)) * big * (1. + 0.6 * shape.shag);
        let side = if jit(1, i, 3) < 0.5 { -1. } else { 1. };
        let yaw = (jit(1, i, 7) - 0.5) * 1.4;
        let z = (jit(1, i, 4) - 0.5) * 0.6 * depth * fd + lean;
        quad(
            p,
            i * 7 + 1,
            [along_m(t), height * fh - 0.07 * size, z],
            [yaw.cos(), 0.3 * (jit(1, i, 5) - 0.5), yaw.sin()],
            [-yaw.sin() * side, yaw.cos() * side],
            0.1 + 0.45 * jit(1, i, 6),
            0.45 * size,
            0.42 * size,
            0.8,
        );
    }
    // 2: on the top, across the row, leaning out along it.
    for i in 0..per(2.5) {
        let t = first + (last - first) * (i as f32 + jit(2, i, 0)) / per(2.5) as f32;
        let (fd, fh, lean) = place(t);
        let size = 0.8 + 0.7 * jit(2, i, 2);
        let along = if jit(2, i, 3) < 0.5 { -1. } else { 1. };
        let z = (jit(2, i, 4) - 0.5) * 0.4 * depth * fd + lean;
        quad(
            p,
            i * 7 + 2,
            [along_m(t), height * fh - 0.07 * size, z],
            [0., 0.2 * (jit(2, i, 5) - 0.5), 1.],
            [along, 0.],
            0.2 + 0.35 * jit(2, i, 6),
            0.4 * size,
            0.38 * size,
            0.8,
        );
    }
    // 3: out of the upper faces, leaning over: the bulges, and a rough face's shoulder (more and bigger at `shag` 1: at a
    // fifth fewer and smaller its top edge drew as one smooth rounded line, Theux 8.58 km).
    for side in [-1f32, 1.] {
        let n = per(0.35 * (1. + 8. * shape.shag));
        for i in 0..n {
            let t = first + (last - first) * (i as f32 + jit(3, i, side as u64 + 1)) / n as f32;
            let (fd, fh, lean) = place(t);
            let up = 0.6 + (0.4 + 0.05 * shape.shag) * jit(3, i, 12);
            let size = (0.6 + 0.6 * jit(3, i, 13)) * (1. + 0.4 * shape.shag);
            let bulge = shape.bulge(t, fh * up, usize::from(side > 0.));
            let z = side * (0.5 * depth * fd * 0.97 - 0.05 + bulge) + lean * up * up;
            quad(
                p,
                i * 7 + 3 + side as u64,
                [along_m(t), height * fh * up, z],
                [1., 0.3 * (jit(3, i, 14) - 0.5), 0.],
                [0., side],
                0.25 + 0.25 * jit(3, i, 15),
                (0.34 + 0.12 * shape.shag) * size,
                (0.28 + 0.1 * shape.shag) * size,
                0.55,
            );
        }
    }
    // 5: bare crowns over the top, standing up and leaning a little out: a field hedge let grow.
    // A rough hedge always has some bare sprigs and crowns standing over its top.
    let n = (length * crowns.max(SPRIGS * shape.shag)) as u64;
    for i in 0..n {
        let t = first + (last - first) * (i as f32 + jit(5, i, 0)) / n.max(1) as f32;
        let (fd, fh, lean) = place(t);
        let size = 1.1 + 0.8 * jit(5, i, 1);
        let yaw = (jit(5, i, 2) - 0.5) * 1.2;
        let side = if jit(5, i, 3) < 0.5 { -1. } else { 1. };
        quad(
            p,
            CROWN_ID + i,
            [along_m(t), height * fh - 0.12 * size, (jit(5, i, 4) - 0.5) * 0.5 * depth * fd + lean],
            [yaw.cos(), 0., yaw.sin()],
            [-yaw.sin() * side, yaw.cos() * side],
            0.05 + 0.25 * jit(5, i, 5),
            size,
            size,
            0.7,
        );
    }
    // 6: a tall rough row's open upper third: leaf tufts standing at every depth from the hull's top up to the row's
    // height, turned every way, the sky between them.
    if top < HULL_TOP {
        let n = (length * OPEN_TUFTS) as u64;
        for i in 0..n {
            let t = first + (last - first) * (i as f32 + jit(6, i, 0)) / n as f32;
            let (fd, fh, lean) = place(t);
            let full = fh / top;
            let size = 1.2 + jit(6, i, 1);
            let yaw = jit(6, i, 2) * std::f32::consts::PI;
            let side = if jit(6, i, 3) < 0.5 { -1. } else { 1. };
            let rise = top - 0.15 + 0.6 * (1. - top) * jit(6, i, 4);
            quad(
                p,
                i * 7,
                [along_m(t), height * full * rise, (jit(6, i, 5) - 0.5) * 0.8 * depth * fd + lean],
                [yaw.cos(), 0.2 * (jit(6, i, 6) - 0.5), yaw.sin()],
                [-yaw.sin() * side, yaw.cos() * side],
                0.4 * jit(6, i, 7),
                0.45 * size,
                0.42 * size,
                0.75,
            );
        }
    }
    // 4: at the foot, small, standing up: breaks the straight line of the bottom and the dark gap under the face.
    for side in [-1f32, 1.] {
        let n = (length * 1.2 * rough) as u64;
        for i in 0..n {
            let t = first + (last - first) * (i as f32 + jit(4, i, side as u64 + 1)) / n as f32;
            let (fd, _, _) = place(t);
            let size = 0.5 + 0.5 * jit(4, i, 23);
            let z = side * (0.5 * depth * fd * 0.95 + 0.04 * jit(4, i, 24));
            quad(
                p,
                i * 7 + 5 + side as u64,
                [along_m(t), 0.02 + 0.2 * jit(4, i, 25), z],
                [1., 0., 0.],
                [0., side],
                0.1 + 0.3 * jit(4, i, 26),
                0.4 * size,
                0.28 * size,
                0.5,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain_picture() -> Vec<[u8; 4]> {
        vec![[40, 50, 30, 255]; PICTURE.0 * PICTURE.1]
    }

    /// Metres of a section's vertices: along, up, across.
    fn metres(p: &SourcePart, [length, height]: [f32; 2]) -> Vec<[f32; 3]> {
        p.positions.iter().map(|q| [q[0] * length / 2., q[1] * height, q[2] * length / 2.]).collect()
    }

    #[test]
    fn a_clipped_section_has_nothing_over_its_cut_top() {
        let pic = plain_picture();
        for (height, depth) in [(1.6, 0.8), (3.4, 1.5)] {
            for ends in [Ends::Open, Ends::Last, Ends::Both] {
                for seed in 0..6 {
                    let p = part(&pic, seed, 4., height, depth, ends, [1, 1], 0., 0.);
                    let top = metres(&p, [4., height]).iter().map(|v| v[1]).fold(f32::MIN, f32::max);
                    assert!(top <= height + 0.1 && top >= height * 0.95, "{height} {seed}: {top}");
                }
            }
        }
    }

    #[test]
    fn a_clipped_top_rounds_over_and_its_face_leans_with_its_lumps() {
        let pic = plain_picture();
        let face = FACE.1 as f32 / PICTURE.1 as f32;
        for (height, depth) in [(1.4, 1.2), (3.4, 1.5)] {
            let p = part(&pic, 2, 4., height, depth, Ends::Open, [1, 1], 0., 0.);
            let m = metres(&p, [4., height]);
            let hull: Vec<usize> = (0..m.len()).filter(|&i| p.uvs[i][1] <= face && m[i][0].abs() < 1.8).collect();
            let wide =
                |lo: f32| hull.iter().filter(|&&i| m[i][1] > lo * height).map(|&i| m[i][2].abs()).fold(0., f32::max);
            // Above 0.8 of the height the shoulders have drawn in (at 0.86 the old profile was still the full depth).
            assert!(wide(0.8) < 0.95 * wide(0.), "{height}: {} of {}", wide(0.8), wide(0.));
            // The face's normals lean along the row with its lumps: lit in patches, not one tone.
            let along: Vec<f32> = hull.iter().map(|&i| p.normals[i][0].abs()).collect();
            let leaning = along.iter().filter(|&&x| x > 0.05).count() as f32 / along.len() as f32;
            assert!(leaning > 0.3, "{height}: {leaning}");
            // A rough section's are the profile's alone.
            let rough = part(&pic, 2, 4., height, depth, Ends::Open, [1, 1], 0.5, 0.);
            assert!(rough.normals.iter().zip(&rough.uvs).filter(|(_, uv)| uv[1] <= face).all(|(n, _)| n[0] == 0.));
        }
    }

    #[test]
    fn a_tall_section_is_one_surface_with_one_foot() {
        let face = FACE.1 as f32 / PICTURE.1 as f32;
        let p = part(&plain_picture(), 3, 4., 3.4, 1.5, Ends::Open, [1, 1], 0., 0.);
        let hull: Vec<_> = p.positions.iter().zip(&p.uvs).filter(|(_, uv)| uv[1] <= face).collect();
        // The face's picture lies on the hull from the foot up, its foot rows at the foot only (courses repeated them
        // every 1.6 m).
        for (q, uv) in &hull {
            assert!(uv[1] >= 0.);
            let foot = (uv[1] - face).abs() < 1e-4;
            assert_eq!(foot, q[1] < 1e-3, "{q:?} {uv:?}");
        }
        assert!(hull.iter().any(|(q, _)| q[1] * 3.4 > 3.2));
    }

    /// A triangle's corners in metres and texels.
    type Tri = ([[f32; 3]; 3], [[f32; 2]; 3]);

    /// The hull's triangles (the face picture's, not the tufts' or the swatches'), as metres and texels.
    fn hull_triangles(p: &SourcePart, dims: [f32; 2]) -> Vec<Tri> {
        let face = FACE.1 as f32 / PICTURE.1 as f32;
        let m = metres(p, dims);
        p.indices
            .chunks_exact(3)
            .map(|t| t.iter().map(|&i| i as usize))
            .map(|mut t| {
                let i = [t.next().unwrap(), t.next().unwrap(), t.next().unwrap()];
                (i.map(|i| m[i]), i.map(|i| [p.uvs[i][0] * PICTURE.0 as f32, p.uvs[i][1] * PICTURE.1 as f32]))
            })
            .filter(|(_, uv)| uv.iter().all(|t| t[1] <= face * PICTURE.1 as f32 + 0.5))
            .collect()
    }

    #[test]
    fn a_rows_end_is_closed_by_a_flat_face() {
        for (height, depth) in [(1.6, 0.8), (3.4, 1.5)] {
            let p = part(&plain_picture(), 1, 4., height, depth, Ends::Both, [1, 1], 0., 0.);
            let tris = hull_triangles(&p, [4., height]);
            // The triangles standing in the end's plane cover its last ring: nothing open to look into.
            let at_tip = |v: &[f32; 3]| (v[0] + 2.).abs() < 1e-4;
            let face: f32 = tris
                .iter()
                .filter(|(q, _)| q.iter().all(at_tip))
                .map(|(q, _)| {
                    0.5 * ((q[1][1] - q[0][1]) * (q[2][2] - q[0][2]) - (q[2][1] - q[0][1]) * (q[1][2] - q[0][2])).abs()
                })
                .sum();
            assert!(face > 0.25 * height * depth, "{height}: {face}");
        }
    }

    #[test]
    fn a_rough_rows_end_rounds_off_and_a_clipped_ones_stands() {
        // The hull's top at the closed end over the row's (m; tufts and shoots aside): a clipped row's corner is rounded
        // over 14 % of its height only.
        let end_over_top = |shag: f32| {
            let p = part(&plain_picture(), 1, 4., 2., 1., Ends::Last, [1, 1], shag, 0.);
            let hull: Vec<[f32; 3]> = hull_triangles(&p, [4., 2.]).into_iter().flat_map(|(q, _)| q).collect();
            let top = hull.iter().map(|v| v[1]).fold(0f32, f32::max);
            let end = hull.iter().filter(|v| v[0] > 1.98).map(|v| v[1]).fold(0f32, f32::max);
            end / top
        };
        let (clipped, rough) = (end_over_top(0.), end_over_top(0.8));
        assert!(clipped > 0.8 && rough < 0.7, "{clipped:.2} {rough:.2}");
    }

    #[test]
    fn a_clipped_faces_light_and_dark_is_calm_and_a_rough_ones_leafy() {
        let spread = |species: &Hedge, light: f32| {
            let pic = picture(species, 3, None, light);
            let face: Vec<f32> = pic[..FACE.0 * FACE.1]
                .iter()
                .filter(|t| t[3] > 0)
                .map(|t| 0.299 * f32::from(t[0]) + 0.587 * f32::from(t[1]) + 0.114 * f32::from(t[2]))
                .collect();
            let mean = face.iter().sum::<f32>() / face.len() as f32;
            (face.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / face.len() as f32).sqrt() / mean
        };
        for (name, species) in [("lane", hedgeleaf::LANE), ("privet", hedgeleaf::PRIVET), ("beech", hedgeleaf::BEECH)] {
            // 0.076-0.087 at LIGHT_KEEP 0.35.
            let calm = spread(&species, LIGHT_KEEP);
            assert!(calm < 0.12, "{name}: luma spread {calm:.3} of the mean");
        }
        // A rough face keeps twice its clipped twin's spread: leaves, not paint.
        let (calm, leafy) = (spread(&hedgeleaf::LANE, LIGHT_KEEP), spread(&hedgeleaf::LANE, ROUGH_LIGHT_KEEP));
        assert!(leafy > 1.8 * calm, "{calm:.3} {leafy:.3}");
    }

    #[test]
    fn an_ends_face_wears_the_sides_leaf_at_their_size() {
        // The sides' picture: 2048 texels over the core's 3.68 m across, 512 a metre up.
        let side = PICTURE.0 as f32 / (4. * (1. - 2. * TIP)) * 512.;
        for (height, depth) in [(1.6, 0.8), (3.4, 1.5)] {
            for ends in [Ends::Both, Ends::Round] {
                let p = part(&plain_picture(), 2, 4., height, depth, ends, [1, 1], 0., 0.);
                // The end's face and the rounded edges below the top: the top's corner is curved both ways, as a shrub's
                // dome is over its upper half and at its tips.
                let (pole, below) = if ends == Ends::Round { (1.9, 0.5) } else { (2.1, 0.8) };
                let end = |v: &[f32; 3]| (1.4..pole).contains(&v[0].abs()) && v[1] < below * height;
                let face = |v: &[f32; 3]| (v[0].abs() - 2.).abs() < 1e-4;
                let tris = hull_triangles(&p, [4., height]);
                let tris = tris.into_iter().filter(|(q, _)| q.iter().all(end) || q.iter().all(face));
                for (q, uv) in tris {
                    let cross = |a: [f32; 3], b: [f32; 3]| {
                        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
                    };
                    let d = |a: [f32; 3], b: [f32; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let n = cross(d(q[0], q[1]), d(q[0], q[2]));
                    let area = 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if area < 2e-3 {
                        continue;
                    }
                    let texels = 0.5
                        * ((uv[1][0] - uv[0][0]) * (uv[2][1] - uv[0][1])
                            - (uv[2][0] - uv[0][0]) * (uv[1][1] - uv[0][1]))
                            .abs();
                    // Neither fanned (squeezed) nor smeared: within about half and twice the sides' texels a square metre.
                    let ratio = texels / area / side;
                    assert!((0.3..=2.5).contains(&ratio), "{height} {ends:?}: {ratio} at {q:?} {uv:?}");
                }
            }
        }
    }

    #[test]
    fn neighbours_meet_at_the_level_they_share() {
        let pic = plain_picture();
        for shag in [0., 0.8] {
            let (a, b) = (
                part(&pic, 4, 4., 1.6, 0.8, Ends::Open, [0, 2], shag, 0.),
                part(&pic, 7, 4., 1.6, 0.8, Ends::Open, [2, 1], shag, 0.),
            );
            // The ring where each one's core ends: A's last before its tip, B's first after its tip.
            let ring = |p: &SourcePart, x: f32| -> Vec<[f32; 3]> {
                let face = FACE.1 as f32 / PICTURE.1 as f32;
                metres(p, [4., 1.6])
                    .into_iter()
                    .zip(&p.uvs)
                    .filter(|(v, uv)| (v[0] - x).abs() < 1e-3 && uv[1] <= face)
                    .map(|(v, _)| v)
                    .collect()
            };
            let (end, start) = (ring(&a, 2. - 4. * TIP), ring(&b, -2. + 4. * TIP));
            assert_eq!(end.len(), start.len());
            for (p, q) in end.iter().zip(&start) {
                assert!((p[1] - q[1]).abs() < 2e-3 && (p[2] - q[2]).abs() < 2e-3, "{shag}: {p:?} {q:?}");
            }
            // ... and the higher level stands higher: the top wanders.
            let top = |r: &[[f32; 3]]| r.iter().map(|v| v[1]).fold(f32::MIN, f32::max);
            let low = top(&ring(&a, -2. + 4. * TIP));
            assert!(shag == 0. || top(&end) > low + 0.15, "{low} {:?}", top(&end));
        }
    }

    #[test]
    fn a_tall_rough_section_is_open_above_its_closed_two_thirds() {
        let face = FACE.1 as f32 / PICTURE.1 as f32;
        let p = part(&plain_picture(), 2, 4., 3.4, 1.5, Ends::Open, [1, 1], 0.8, 0.9);
        let (hull, tufts): (Vec<_>, Vec<_>) = p.positions.iter().zip(&p.uvs).partition(|(_, uv)| uv[1] <= face);
        let hull_top = hull.iter().map(|(q, _)| q[1]).fold(f32::MIN, f32::max);
        assert!(hull_top < 0.9, "{hull_top}");
        // Leaf tufts and crowns stand through the upper third.
        let over = tufts.iter().filter(|(q, _)| q[1] > hull_top).count();
        assert!(over > 100, "{over}");
    }

    /// `HEDGE_PICS=dir cargo test -p rbr-track-maker --release dump_pictures -- --ignored`: each species' picture (the face
    /// cropped to its left half) as `dir/NAME.png`, for looking at.
    #[test]
    #[ignore]
    fn dump_pictures() {
        let Some(dir) = std::env::var_os("HEDGE_PICS") else { return };
        // `HEDGE_LEAVES=path/leaves.json` paints them with its photographed leaves.
        let leaves = std::env::var_os("HEDGE_LEAVES")
            .map(|f| crate::hedgeset::load_leaves(std::path::Path::new(&f)).unwrap())
            .unwrap_or_default();
        for (name, look) in [
            ("beech", hedgeleaf::BEECH),
            ("privet", hedgeleaf::PRIVET),
            ("conifer", hedgeleaf::CONIFER),
            ("hornbeam", hedgeleaf::HORNBEAM),
            ("lane", hedgeleaf::LANE),
            ("twig", hedgeleaf::TWIG),
        ] {
            let photo = if matches!(name, "lane" | "twig") { "field" } else { name };
            let light = if matches!(name, "lane" | "twig") { ROUGH_LIGHT_KEEP } else { LIGHT_KEEP };
            let pic = picture(&look, 0, leaves.get(photo).map(|(l, _)| l), light);
            // The tufts over a sky grey, brightened as the renderer's gain brightens them, under the face's left half.
            let (cw, ch) = (1024usize, FACE.1 + FRINGE.1);
            let mut crop = Vec::new();
            for y in 0..ch {
                for x in 0..cw {
                    let t = pic[y * PICTURE.0 + if y >= FACE.1 { x * 2 } else { x }];
                    let a = f32::from(t[3]) / 255.;
                    crop.extend(
                        (0..3).map(|i| (f32::from(t[i]) * 5. * a + [190., 195., 205.][i] * (1. - a)).min(255.) as u8),
                    );
                    crop.push(255);
                }
            }
            let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
            let mut enc = png::Encoder::new(file, cw as u32, ch as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&crop).unwrap();
        }
    }
}
