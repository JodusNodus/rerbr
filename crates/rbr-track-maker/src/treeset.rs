//! Real trees for a stage: the LiDAR placements (`trees`) drawn as crossed cards baked from CC0 Poly Haven models
//! (`gltf`) through the writer's shared tree path (`rbr_btb_writer::trees`). The models' meshes are millions of triangles:
//! the cards are baked from them ([`prototype_cards`]) and within the model range a light near model drawn instead
//! (`treemodel`: thinned trunk, foliage as textured quads); both are slow to make and cached on disk.
//!
//! A conifer is one of `fir_tree_01`'s three trees, a broadleaf is `tree_small_02`. Which one, its turn and a little
//! width come from a hash of the placement's position; its height is the LiDAR's and its width the crown's, held within
//! [`WIDTH_RANGE`] of the model's own.
use crate::crown;
use crate::gltf::{Gltf, Primitive};
use crate::treemodel;
use crate::trees::{Cover, Kind, TreePlacement};
use rbr_btb_writer::textures::Image;
use rbr_btb_writer::trees::{self as shared, Placed, Prototype, SourcePart};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The credit the models owe: Poly Haven's CC0 models and the people named in each folder's `SOURCE.json`.
pub const CREDIT: &str =
    "Trees: Poly Haven (CC0): fir_tree_01 and pine_tree_01 by Rico Cilliers and Rob Tuytel, tree_small_02, \
jacaranda_tree and shrub_02 by Rico Cilliers (and Rob Tuytel, guidance)";

/// Models by kind, each `<folder>/<node>` of the assets directory (`<folder>/<folder>_1k.gltf`).
pub const CONIFERS: [&str; 6] = [
    "fir_tree_01/fir_tree_01_a_LOD0",
    "fir_tree_01/fir_tree_01_b_LOD0",
    "fir_tree_01/fir_tree_01_c_LOD0",
    "pine_tree_01/pine_tree_01_a_LOD0",
    "pine_tree_01/pine_tree_01_b_LOD0",
    "pine_tree_01/pine_tree_01_c_LOD0",
];
pub const BROADLEAVES: [&str; 2] = ["tree_small_02/tree_small_02_LOD0", "jacaranda_tree/jacaranda_tree_LOD0"];
/// Shrubs, drawn as cards only (a few hundred to thousands of triangles a model, a stage has thousands of them) made
/// bushy ([`bushy`], [`SHRUB_VIEW`] texels a card); a model folder missing from the assets is skipped, and the shrubs go undrawn.
pub const SHRUBS: [&str; 4] =
    ["shrub_02/shrub_02_a", "shrub_02/shrub_02_b", "shrub_02/shrub_02_c", "shrub_02/shrub_02_d"];

/// The shrub models of a stage and what each is drawn as: the plain understorey and lone shrubs, the low brown ones, the shaggy
/// hedges (model, tag of [`shag`]) and the trimmed ones. `--fab` swaps the set. Each class has its grade ([`lit`]).
pub struct ShrubSet {
    plain: &'static [&'static str],
    bracken: &'static [&'static str],
    shag: &'static [(&'static str, &'static str)],
    neat: &'static [&'static str],
    /// The gain on a model's atlas by its tag (`bracken` and the leaf classes) and its key.
    grade: fn(&str, &str) -> [f32; 3],
}

const POLYHAVEN_SHRUBS: ShrubSet = ShrubSet {
    plain: &SHRUBS,
    bracken: &[SHRUBS[0], SHRUBS[2]],
    shag: &[
        (SHRUBS[0], "shag"),
        (SHRUBS[1], "shag"),
        (SHRUBS[3], "shag"),
        (SHRUBS[1], "shagyellow"),
        (SHRUBS[2], "shagbrown"),
        (SHRUBS[0], "shagbare"),
        (SHRUBS[3], "shagbare"),
    ],
    neat: &[SHRUBS[0], SHRUBS[1], SHRUBS[3]],
    grade: |_, tag| if tag == "bracken" { GRADE_BRACKEN } else { GRADE_SHRUB },
};

/// Quixel Megascans plants (Fab; photoscanned, Fab Standard License, local only) as the shrubs, `<folder>/<node>` in the
/// `--fab` folder: a downy willow (airy leaf, a 1-2 m shrub) for the understorey, the low brown litter and the hedges, a
/// boxwood (dense, small leaf) for the trimmed hedges and some shaggy ones, dead shrubs (bare twigs) for the bare hedges.
pub const FAB_SHRUBS: ShrubSet = ShrubSet {
    plain: &[
        "downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarF",
        "downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarG",
        "downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarI",
        "downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarH",
    ],
    bracken: &["downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarI", "downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarF"],
    shag: &[
        ("downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarF", "shag"),
        ("downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarG", "shag"),
        ("downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarI", "shag"),
        ("boxwood_wfypfa3ha_ue_mid/SM_wfypfa3ha_VarD", "shag"),
        ("boxwood_wfypfa3ha_ue_mid/SM_wfypfa3ha_VarE", "shag"),
        ("downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarG", "shagyellow"),
        ("downy_willow_wknlfiuqx_ue_mid/SM_wknlfiuqx_VarH", "shagbrown"),
        ("dead_shrubs_vdknafgha_ue_mid/SM_vdknafgha_VarG", "shagbare"),
        ("dead_shrubs_vdknafgha_ue_mid/SM_vdknafgha_VarE", "shagbare"),
    ],
    neat: &[
        "boxwood_wfypfa3ha_ue_mid/SM_wfypfa3ha_VarA",
        "boxwood_wfypfa3ha_ue_mid/SM_wfypfa3ha_VarD",
        "boxwood_wfypfa3ha_ue_mid/SM_wfypfa3ha_VarE",
        "boxwood_wfypfa3ha_ue_mid/SM_wfypfa3ha_VarG",
    ],
    grade: |key, tag| match (key.split('_').next(), tag) {
        (Some("boxwood"), _) => GRADE_BOXWOOD,
        (Some("dead"), _) => GRADE_DEAD,
        (_, "bracken") => GRADE_BRACKEN,
        _ => GRADE_WILLOW,
    },
};

/// A tree's width as a multiple of its model's at the same height: the crown's, kept within this.
pub const WIDTH_RANGE: (f64, f64) = (0.5, 1.5);
/// How far up a conifer's and a broadleaf's crown starts, as a share of the tree's height: the video's spruce stands are
/// dark to the ground, its beeches and oaks clear a bole of about a third.
pub const CROWN_START: (f64, f64) = (0.12, 0.3);
/// A broadleaf's, over the card's foliage ([`crown_fill`]): its crown is as wide as the LiDAR's, whatever the model.
pub const BROADLEAF_WIDTH_RANGE: (f64, f64) = (0.5, 2.2);
/// A broadleaf outside the woods (a field or hedgerow tree, not `fill`) is drawn this much wider than the LiDAR's crown:
/// the crown regions of a stand tile the canopy and a solitary tree's is the whole of its spread, where the video's oaks
/// and ashes are 0.7-1 of their height across, ours 0.4 (Chevron 6.5 km: 20 m, radius 4-7).
pub const FIELD_CROWN_GAIN: f64 = 1.25;
/// A tall broadleaf (m) is a mature stand's: a bare bole to about half its height ([`TALL_START`]) in the video, so it takes
/// a model whose own crown starts at [`TALL_BASE`] of its height or more (the broad jacaranda's starts at 0.2).
pub const TALL_BROADLEAF: f64 = 20.;
const TALL_BASE: f64 = 0.4;
const TALL_START: f64 = 0.5;
/// A near model whose trunk triangles' median edge at the tree's size is over this (m) is drawn as cards: the trunk's
/// triangle count does not grow with the tree, so its limbs read as flat slabs.
pub const COARSE_EDGE: f64 = 0.5;
/// Trees this tall (m) take the broadest model (but for one in [`BIG_OTHER`]): a field oak is not a sapling model.
pub const BIG_TREE: f64 = 9.;
const BIG_OTHER: u64 = 5;
/// The forest edge (trees within `EDGE_REACH` of the road drawn as cards): the crowns tile the canopy, so the edge read as one
/// curtain. Each card is narrowed by a share in `EDGE_WIDTH` (its own, from its position) so sky and dark show between
/// crowns, and `EDGE_THIN` of the understorey fill there is left out, so trunks show under the crowns.
pub const EDGE_REACH: f64 = 16.;
pub const EDGE_WIDTH: (f64, f64) = (0.62, 1.);
pub const EDGE_THIN: f64 = 0.35;

/// Whether the edge keeps the understorey fill shrub `t` (anything else is kept).
pub fn edge_keeps(t: &TreePlacement) -> bool {
    !(t.kind == Kind::Shrub && t.fill) || ((hash(t.e + 0.37, t.n) >> 40) as f64 / 16_777_216.) >= EDGE_THIN
}

/// A card tree of the forest edge narrowed ([`EDGE_WIDTH`]).
pub fn edge_narrow(tree: &mut Placed) {
    let share = (hash(tree.position[0], tree.position[1] + 0.61) >> 40) as f64 / 16_777_216.;
    tree.width *= EDGE_WIDTH.0 + (EDGE_WIDTH.1 - EDGE_WIDTH.0) * share;
}

/// A shrub's: bushes are wider than their model.
pub const SHRUB_WIDTH_RANGE: (f64, f64) = (0.8, 2.);
/// A shrub is drawn this much taller than its highest return, at most [`SHRUB_MAX_HEIGHT`]: leaf-off flights miss the twigs
/// of a hedge's top (Chevron route 6.0 km: returns to 1.4-1.8 m, the video's hedge 2.3 m; at 6.25 km the returns reach 2.7-3 m,
/// the video's 2.8).
pub const SHRUB_HEIGHT_GAIN: f64 = 1.3;
pub const SHRUB_MAX_HEIGHT: f64 = 3.2;
/// The most a hash changes a tree's width, either way.
const WIDTH_JITTER: f64 = 0.05;
/// Vertices in a part: indices are 16 bits.
const CHUNK: usize = 65_535;
/// Bump when the bake's inputs change in a way the key does not see (the shared bake's constants are in it).
const BAKE_VERSION: u32 = 4;
/// Bump when the near model's method changes (its constants are in the key).
const NEAR_VERSION: u32 = 2;
/// The cards are baked finer than the shared default and shaded by `relief` ([`shared::CardStyle`]).
pub const CARD_STYLE: shared::CardStyle = shared::CardStyle { view: 512, relief: true, tall: 768 };
/// The textures are photographs: no brightening, as for the writer's gain of 0.3.
const BRIGHTNESS: f32 = 1.;

/// The renderer's light over the video's exposure: the gains below were matched to the video's colours, whose camera exposes for the
/// sky and leaves the woods near black. Under our lighting a converted stage of the same country (AC Crequy 2025, heavy cloud) has
/// its foliage at value 0.34 and saturation 0.26 where the video-matched gains gave 0.16 and 0.50: every gain is times [`LIGHT`],
/// its colour (each channel's offset from their mean) times [`LEAF_SAT`], so the hues stay.
const LIGHT: f32 = 2.6;
const LEAF_SAT: f32 = 0.45;

const fn lit(g: [f32; 3]) -> [f32; 3] {
    let m = (g[0] + g[1] + g[2]) / 3.;
    [LIGHT * (m + (g[0] - m) * LEAF_SAT), LIGHT * (m + (g[1] - m) * LEAF_SAT), LIGHT * (m + (g[2] - m) * LEAF_SAT)]
}

/// The cards' colour per kind, a gain on each channel of the baked atlas (before [`lit`]): the models are photographed in full
/// light and summer leaf, Chevron's stage runs in November under cloud (the organiser's video: spruce near black-green,
/// broadleaf dull olive to brown).
pub const GRADE_CONIFER: [f32; 3] = lit([0.09, 0.11, 0.075]);
pub const GRADE_BROADLEAF: [f32; 3] = lit([0.24, 0.22, 0.11]);
pub const GRADE_SHRUB: [f32; 3] = lit([0.07, 0.085, 0.055]);
/// Brown bracken and bramble litter of a wood's floor in November (the understorey shrubs lower than [`BRACKEN_BELOW`]).
pub const GRADE_BRACKEN: [f32; 3] = lit([0.08, 0.075, 0.045]);
/// Boxwood's leaf is a saturated, dark green photographed in full light: this gain (not [`lit`]'s, which keeps the hue) brings its
/// atlas to the other shrubs' value and saturation (luma 16, saturation 0.45-0.5 of the 8-bit texels).
const GRADE_BOXWOOD: [f32; 3] = [0.28, 0.2, 0.4];
/// The willow's leaf is greener than shrub_02's: red and blue up to its mean colour.
const GRADE_WILLOW: [f32; 3] = [GRADE_SHRUB[0] * 1.2, GRADE_SHRUB[1], GRADE_SHRUB[2] * 1.1];
/// The dead shrubs' twigs are a bright orange brown: darker, so a bare hedge is not a blond tuft.
const GRADE_DEAD: [f32; 3] = [GRADE_SHRUB[0] * 0.5, GRADE_SHRUB[1] * 0.7, GRADE_SHRUB[2] * 0.6];
pub const BRACKEN_BELOW: f64 = 1.5;
/// The shrub models drawn again in [`GRADE_BRACKEN`], and the share of low understorey shrubs (out of 4) that use them
/// (3 of 4 read as an orange mass under the spruce, km 7.4-8.0, where the video's verge is green and grey).
const BRACKEN_SHARE: u64 = 1;
/// The tags' weights of the shaggy hedge atlases: a hedge's colour is its 12 m stretch's, mostly.
const SHAG_WEIGHTS: [(&str, u64); 4] = [("shag", 9), ("shagbrown", 1), ("shagyellow", 2), ("shagbare", 1)];
/// A trimmed hedge (within [`NEAT_REACH`] m of a building) is cut level: its height runs smoothly between these along the
/// hedge (noise over [`NEAT_RUN`] m), never over its returns' own (the video's village hedges are 1.2-1.5 m; each shrub's own
/// LiDAR height gave stepped tops and 2-3 m walls in front of the houses, sweep of 2026-11-27 at s 7000 and 13000).
const NEAT_HEIGHT: (f64, f64) = (1.2, 1.7);
const NEAT_RUN: f64 = 25.;
/// Only hedges this close to a house are trimmed (25 m boxed the roadside hedges on the banks at s 13000, sweep 4: the
/// video has shaggy shrubs there; the trimmed ones at s 7000 stand within 10 m).
pub const NEAT_REACH: f64 = 12.;

/// The extra gain of a tree inside a stand (fill trees, and those with [`SHADED_NEIGHBOURS`] trees or more within about
/// 30 m): under a closed canopy the video's forest is near black-green where the open edge is lit.
pub const SHADE: [f32; 3] = [0.7, 0.7, 0.69];
pub const SHADED_NEIGHBOURS: usize = 14;

/// A broadleaf's autumn: a gain on its leaves (texels at least as green as red in the photo), bark (the rest) set to a grey
/// brown at `bark` of its luminance, and a share `keep` of the leaf texels left (a nearly bare crown keeps few).
pub struct Tint {
    pub name: &'static str,
    pub gain: [f32; 3],
    pub bark: f32,
    pub keep: f32,
    /// How many of the crown's bark texels start a system of twigs on the cards ([`TWIG_SEEDS`] times this).
    pub twigs: f32,
    /// Relative share among the tints.
    pub weight: u32,
}

/// Chevron's November (the organiser's video, 48 frames over the route: of 100 broadleaf crowns about 50 are full, 10 half
/// leafed, 40 bare twigs; of the full ones 40 % olive, 40 % yellow, 20 % orange-brown): dull olive, yellow, orange-brown,
/// half-leafed and bare crowns. Blue is 0.6 of the green gain (the photo's leaf is about half as blue as green, so the
/// leaf keeps B/G 0.3): at 0.016 it was 0.05, and the crowns read twice as saturated and orange as the video's
/// (26 sheets over the stage, tree region: saturation median 0.55 against 0.36, hue under 45 degrees 34 % against 17 %).
pub const TINTS: [Tint; 5] = [
    Tint { name: "olive", gain: lit([0.158, 0.1523, 0.091]), bark: 0.25, keep: 1., twigs: 0., weight: 4 },
    Tint { name: "yellow", gain: lit([0.259, 0.2318, 0.139]), bark: 0.25, keep: 1., twigs: 0., weight: 4 },
    Tint { name: "brown", gain: lit([0.248, 0.1635, 0.098]), bark: 0.25, keep: 1., twigs: 0., weight: 1 },
    Tint { name: "half", gain: lit([0.238, 0.1982, 0.119]), bark: 0.25, keep: 0.45, twigs: 0.6, weight: 2 },
    Tint { name: "bare", gain: lit([0.238, 0.1982, 0.119]), bark: 0.25, keep: 0.04, twigs: 1., weight: 8 },
];

/// The bark's (and twigs') hue as multiples of its luminance: warm, low in blue, since the renderer's overcast in-scatter
/// adds blue (crown B/G +0.11-0.14 over the video) and the grey bark (1.05/0.95/0.85) read lilac in the bare crowns of
/// compare-12; 1.1/0.95/0.7 read tan (piece km 11.2-12.1), this sits between.
const BARK_HUE: [f32; 3] = [1.08, 0.95, 0.75];

/// Share of a crown's bark texels (a view's, above its lowest leaf) that start a system of twigs at a `twigs` of 1.
const TWIG_SEEDS: f32 = 0.028;
/// A twig's first length as a share of a view's side, each fork's as a share of its parent's, and the forks in a system.
const TWIG_FIRST: f32 = 0.09;
const TWIG_TAPER: f32 = 0.72;
const TWIG_DEPTH: u32 = 4;
/// A twig's colour in the photo's own terms: `bark` times it is the grey brown the card shows.
const TWIG_RAW: [u8; 3] = [96, 86, 76];

/// Whether the texel at `(x, y)` of a texture stays: the same hash always gives the same blobs (3 texels across), in tufts
/// (12 texels across) that are fuller or barer than the rest, so a half-leafed crown keeps leaves in clusters.
fn kept(x: usize, y: usize, keep: f32) -> bool {
    let unit = |h: u64| ((h >> 20) & 0xFFFF) as f32 / 65_536.;
    let tuft = 2. * unit(hash((x / 12) as f64 + 0.5, (y / 12) as f64 + 0.5));
    unit(hash((x / 3) as f64, (y / 3) as f64)) < keep * tuft
}

/// Fine twigs grown on the cards of `rgba` (`views` pictures `view` square, side by side, `w` texels across), for a
/// leafless look: from a share of the bark texels in the crown (rows above the view's lowest leaf), forking branches that
/// lean up and out and stay within the leaves' outline (so the crown keeps its shape), drawn in [`TWIG_RAW`].
fn grow_twigs(rgba: &mut [u8], w: usize, view: usize, share: f32) {
    let h = rgba.len() / 4 / w;
    let covered = |rgba: &[u8], x: usize, y: usize| rgba[(y * w + x) * 4 + 3] != 0;
    // The outline: covered within 4 texels (a box).
    let mut near = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            if covered(rgba, x, y) {
                for yy in y.saturating_sub(4)..(y + 5).min(h) {
                    near[yy * w + x.saturating_sub(4)..yy * w + (x + 5).min(w)].fill(true);
                }
            }
        }
    }
    let unit = |a: f64, b: f64| ((hash(a, b) >> 24) & 0xFFFF) as f32 / 65_536.;
    let mut segments = Vec::new();
    for v in 0..w / view {
        let (x0, x1) = (v * view, (v + 1) * view);
        let leaf = |x: usize, y: usize| {
            let t = &rgba[(y * w + x) * 4..][..4];
            t[3] != 0 && t[1] >= t[0]
        };
        let Some(lowest) = (0..view).rev().find(|&y| (x0..x1).any(|x| leaf(x, y))) else { continue };
        for y in 0..lowest {
            for x in x0..x1 {
                let t = &rgba[(y * w + x) * 4..][..4];
                if t[3] == 0 || t[1] >= t[0] || unit(x as f64, y as f64 + 0.5) >= share * TWIG_SEEDS {
                    continue;
                }
                let u = |salt: f64| unit(x as f64 + salt, y as f64 - 0.25);
                segments.push((
                    x0,
                    x1,
                    x as f32,
                    y as f32,
                    (u(0.1) - 0.5) * 2.,
                    TWIG_FIRST * view as f32 * (0.7 + 0.6 * u(0.2)),
                    0,
                    u(0.3),
                ));
            }
        }
    }
    let mut at = 0;
    while at < segments.len() {
        let (x0, x1, mut x, mut y, angle, length, depth, salt) = segments[at];
        at += 1;
        // Up from the angle's vertical: straight as it goes, stopping at the outline.
        let (dx, dy) = (angle.sin(), -angle.cos());
        let mut t = 0.;
        while t < length {
            let (px, py) = (x as usize, y as usize);
            if !(x0..x1).contains(&px) || py >= h || !near[py * w + px] {
                break;
            }
            for (qx, qy) in [(px, py), (px + 1, py)].into_iter().take(if depth == 0 { 2 } else { 1 }) {
                if (x0..x1).contains(&qx) {
                    rgba[(qy * w + qx) * 4..][..4].copy_from_slice(&[TWIG_RAW[0], TWIG_RAW[1], TWIG_RAW[2], 255]);
                }
            }
            x += dx * 0.7;
            y += dy * 0.7;
            t += 0.7;
        }
        if depth + 1 < TWIG_DEPTH {
            for (k, side) in [-1f32, 1.].into_iter().enumerate() {
                let fork = unit(f64::from(x) * 3. + k as f64, f64::from(y) * 3. + f64::from(salt));
                if fork < 0.75 {
                    let turn = side * (0.35 + 0.5 * fork);
                    segments.push((x0, x1, x, y, angle * 0.6 + turn, length * TWIG_TAPER, depth + 1, fork));
                }
            }
        }
    }
}

/// Leaves of a broadleaf's card this many times finer than the model's own ([`crown::finer`]).
const FINER: usize = 2;
/// A crown's light by height (top, bottom) and its darkening inside ([`crown::shade`]).
const CROWN_LIGHT: (f32, f32, f32) = (1.15, 0.8, 0.35);
/// Texels the colour of a card's empty texels is carried out from the leaves ([`crown::bleed`]).
pub const BLEED: usize = 6;

/// `p`'s card with finer leaves (a broadleaf's) and a crown's light and shade, before its grade or tint.
pub fn crowned(mut p: Prototype, fine: bool) -> Prototype {
    let w = p.atlas.0 as usize;
    if fine {
        crown::finer(&mut p.atlas.2, w, FINER);
    }
    crown::shade(&mut p.atlas.2, w, CROWN_LIGHT.0, CROWN_LIGHT.1, CROWN_LIGHT.2);
    p
}

/// `p` in a [`Tint`].
pub fn tinted(mut p: Prototype, tint: &Tint) -> Prototype {
    let (w, h, _) = p.atlas;
    if tint.twigs > 0. && h >= 64 && w % h == 0 {
        grow_twigs(&mut p.atlas.2, w as usize, h as usize, tint.twigs);
    }
    let textures = std::iter::once(&mut p.atlas).chain(p.parts.iter_mut().map(|part| &mut part.texture));
    for (w, _, rgba) in textures {
        // A cut-out picture thins; a solid one (a trunk's flat colour) does not.
        let thin = tint.keep < 1. && rgba.chunks_exact(4).any(|t| t[3] == 0);
        for (i, texel) in rgba.chunks_exact_mut(4).enumerate() {
            let leaf = texel[1] >= texel[0];
            if leaf && thin && texel[3] != 0 && !kept(i % *w as usize, i / *w as usize, tint.keep) {
                texel[3] = 0;
            }
            if leaf {
                (0..3).for_each(|k| texel[k] = (f32::from(texel[k]) * tint.gain[k]).round().min(255.) as u8);
            } else {
                let luma = 0.2126 * f32::from(texel[0]) + 0.7152 * f32::from(texel[1]) + 0.0722 * f32::from(texel[2]);
                let grey = BARK_HUE.map(|m| (luma * tint.bark * m).round().min(255.) as u8);
                texel[..3].copy_from_slice(&grey);
            }
        }
    }
    crown::bleed(&mut p.atlas.2, w as usize, BLEED);
    p
}

/// `atlas` with each colour channel times `gain` (alpha kept).
pub fn graded(mut p: Prototype, gain: [f32; 3]) -> Prototype {
    let textures = std::iter::once(&mut p.atlas).chain(p.parts.iter_mut().map(|part| &mut part.texture));
    for texel in textures.flat_map(|t| t.2.chunks_exact_mut(4)) {
        (0..3).for_each(|k| texel[k] = (f32::from(texel[k]) * gain[k]).round().min(255.) as u8);
    }
    p
}

/// Side (texels) of a shrub card's picture: shrubs stand 2-10 m from the camera at the road, a card 2-3 m wide.
pub const SHRUB_VIEW: u32 = 512;
/// A shrub's views are composed this many times as large across, then averaged down.
const SHRUB_SUPERSAMPLE: u32 = 2;
/// Bump when the shrub atlas' method changes.
const SHRUB_VERSION: u32 = 11;
/// A dome of copies of one view, as (lift of the copy's foot over the card's foot, share of the card's height, centres across
/// the card's half width): small copies, so the leaves are fine against the card, drawn top rows first (behind).
const SHRUB_ROWS: [(f32, f32, &[f32]); 5] = [
    (0.40, 0.4, &[-0.7, -0.25, 0.25, 0.7]),
    (0.30, 0.4, &[-0.8, -0.4, 0., 0.4, 0.8]),
    (0.20, 0.4, &[-0.85, -0.55, -0.25, 0.1, 0.4, 0.7, 0.9]),
    (0.10, 0.4, &[-0.9, -0.7, -0.5, -0.25, 0., 0.25, 0.5, 0.7, 0.9]),
    (0.0, 0.4, &[-0.9, -0.7, -0.5, -0.25, 0., 0.25, 0.5, 0.7, 0.9]),
];
/// Bracken's rows: a low, rounded clump (narrower rows up top) rather than the hedge's flat-topped mass.
type Rows = [(f32, f32, &'static [f32])];
const BRACKEN_ROWS: [(f32, f32, &[f32]); 4] = [
    (0.30, 0.4, &[-0.2, 0.2]),
    (0.20, 0.4, &[-0.5, -0.15, 0.15, 0.5]),
    (0.10, 0.4, &[-0.75, -0.45, -0.15, 0.15, 0.45, 0.75]),
    (0.0, 0.4, &[-0.9, -0.6, -0.3, 0., 0.3, 0.6, 0.9]),
];
/// A trimmed hedge's rows: every row full across, so the block has no holes before it is clipped.
const NEAT_ROWS: [(f32, f32, &[f32]); 5] = [
    (0.40, 0.4, &[-0.9, -0.7, -0.5, -0.25, 0., 0.25, 0.5, 0.7, 0.9]),
    (0.30, 0.4, &[-0.9, -0.7, -0.5, -0.25, 0., 0.25, 0.5, 0.7, 0.9]),
    (0.20, 0.4, &[-0.9, -0.7, -0.5, -0.25, 0., 0.25, 0.5, 0.7, 0.9]),
    (0.10, 0.4, &[-0.9, -0.7, -0.5, -0.25, 0., 0.25, 0.5, 0.7, 0.9]),
    (0.0, 0.4, &[-0.9, -0.7, -0.5, -0.25, 0., 0.25, 0.5, 0.7, 0.9]),
];
/// A trimmed hedge's box in its card: sides and top (shares of the card), the foliage of the rows reaches 0.8 of the height.
const NEAT_BOX: (f32, f32) = (0.04, 0.22);
/// Twigs standing out of the foliage's top (a leaf-off hedge's ragged crown): how many across a card, and their length as a
/// share of the card's height (the foliage fills the lower 0.8 of it), width in texels of the supersampled picture.
const TWIGS: usize = 45;
const TWIG_LENGTH: (f32, f32) = (0.05, 0.15);
const TWIG_WIDTH: i32 = 5;
/// The twigs' colour on the card (a dark grey brown, after the shrub grade).
const TWIG: [f32; 3] = [26., 23., 20.];

/// Draws [`TWIGS`] thin stems on `out` (`big` texels square) from the top of the foliage of the columns a hash picks, up
/// and leaning, each with a fork half way; card `v` of the atlas gives its own set.
fn twigs(out: &mut [[u8; 4]], big: usize, v: usize, gain: [f32; 3], count: usize) {
    let colour = [0, 1, 2].map(|k| (TWIG[k] / gain[k]).min(255.) as u8);
    let unit = |salt: u64, i: usize| (hash(i as f64, (v as u64 * 8 + salt) as f64) >> 24 & 0xFFFF) as f32 / 65_536.;
    for i in 0..count {
        let x0 = ((0.04 + 0.92 * unit(0, i)) * big as f32) as usize;
        let Some(top) = (0..big).find(|&y| out[y * big + x0][3] != 0) else { continue };
        let length = (TWIG_LENGTH.0 + (TWIG_LENGTH.1 - TWIG_LENGTH.0) * unit(1, i)) * big as f32;
        let lean = (unit(2, i) - 0.5) * 0.7;
        let stem = |out: &mut [[u8; 4]], from: (f32, f32), len: f32, lean: f32| {
            for t in 0..len as i32 {
                let (x, y) = (from.0 + lean * t as f32, from.1 - t as f32);
                // Thinner towards the tip.
                let w = 1 + (TWIG_WIDTH - 1) * (len as i32 - t) / len.max(1.) as i32;
                for dx in -(w / 2)..=(w / 2) {
                    let (u, r) = ((x as i32 + dx), y as i32);
                    if (0..big as i32).contains(&u) && (0..big as i32).contains(&r) {
                        out[r as usize * big + u as usize] = [colour[0], colour[1], colour[2], 255];
                    }
                }
            }
        };
        let base = (x0 as f32, top as f32 + 0.02 * big as f32);
        stem(out, base, length + 0.02 * big as f32, lean);
        let mid = (base.0 + lean * length * 0.5, base.1 - length * 0.5);
        stem(out, mid, length * 0.45, lean + (unit(3, i) - 0.5) * 1.2);
    }
}

/// How a hedge atlas differs from the trimmed box: copies of the view lifted unevenly with some missing (a ragged skyline and
/// gaps, all the way down for a bare hedge), more twigs.
#[derive(Clone, Copy)]
struct Look {
    /// The most a copy's lift moves either way (share of the card's height) and how much its size varies.
    jitter: f32,
    size: f32,
    /// The share of the upper rows' copies left out, and of the lower rows' (a bare hedge shows its twigs).
    gaps: f32,
    low_gaps: f32,
    twigs: usize,
    /// The colour of the leaves (the texels at least as green as red) as a gain on each channel; stems keep the grade's.
    tint: [f32; 3],
    /// A trimmed hedge: full rows clipped to a box with a flat top, every texel leaf, no twigs.
    block: bool,
}

const BOX: Look = Look { jitter: 0., size: 0., gaps: 0., low_gaps: 0., twigs: TWIGS, tint: [1.; 3], block: false };

/// The shaggy hedges of November: the look and the colour (gain on each channel, luma kept) of a `#shag*` tag.
fn shag(tag: &str) -> Option<Look> {
    let ragged = Look { jitter: 0.16, size: 0.3, gaps: 0.12, low_gaps: 0., twigs: 45, tint: [1.; 3], block: false };
    let (look, tint) = match tag {
        "shag" => (ragged, [0.9, 1.05, 0.9]),
        "shagyellow" => (ragged, [1.2, 1.15, 0.7]),
        "shagbrown" => (ragged, [1.4, 1.0, 0.75]),
        "shagbare" => (Look { gaps: 0.35, low_gaps: 0.55, twigs: 140, ..ragged }, [1.2, 1.05, 0.75]),
        "neat" => (
            Look { jitter: 0., size: 0., gaps: 0., low_gaps: 0., twigs: 0, tint: [1.; 3], block: true },
            [0.8, 0.9, 0.7],
        ),
        _ => return None,
    };
    // Luma of a typical leaf texel of the photo (R 0.85, G 1, B 0.5 of its green) is kept.
    let luma = |t: [f32; 3]| 0.2126 * 0.85 * t[0] + 0.7152 * t[1] + 0.0722 * 0.5 * t[2];
    let keep = luma([1.; 3]) / luma(tint);
    Some(Look { tint: tint.map(|c| c * keep), ..look })
}

/// The atlas of a bush from `views` ([`shrub_views`]: `CARDS` square pictures of `SHRUB_VIEW * SHRUB_SUPERSAMPLE` texels, RGBA
/// with a cut-out alpha): each card a dome of small mirrored copies of the views, the foliage widened until it is a mass
/// instead of twigs, then averaged down. Empty texels take the mean colour so a mipmapped edge does not darken.
#[cfg(test)]
fn bushy(views: &[Vec<[u8; 4]>], gain: [f32; 3], rows: &Rows) -> Image {
    bushy_with(views, gain, rows, &BOX)
}

fn bushy_with(views: &[Vec<[u8; 4]>], gain: [f32; 3], rows: &Rows, look: &Look) -> Image {
    let (view, cards) = (SHRUB_VIEW as usize, shared::CARDS);
    let big = view * SHRUB_SUPERSAMPLE as usize;
    let mut atlas = vec![0u8; view * cards * view * 4];
    let (mut sum, mut covered) = ([0u64; 3], 0u64);
    for v in 0..cards {
        let mut out = vec![[0u8; 4]; big * big];
        let mut n = 0;
        for &(lift, share, centres) in rows {
            for &centre in centres {
                let from = &views[(v + n) % cards];
                let mirror = n % 2 == 1;
                let copy = (v * 64 + n) as f64;
                let unit = |salt: f64| ((hash(copy, salt) >> 24) & 0xFFFF) as f32 / 65_536.;
                n += 1;
                if unit(1.) < if lift >= 0.2 { look.gaps } else { look.low_gaps } {
                    continue;
                }
                let lift = lift + look.jitter * (unit(2.) - 0.5) * 2.;
                let share = share * (1. + look.size * (unit(3.) - 0.5));
                let y_foot = big as f32 * (1. - lift);
                for y in 0..big {
                    // Scaled about the copy's foot centre.
                    let sy = big as f32 - (y_foot - y as f32) / share;
                    if sy < 0. || sy >= big as f32 {
                        continue;
                    }
                    for x in 0..big {
                        let sx = big as f32 / 2. + (x as f32 - big as f32 / 2. * (1. + centre)) / share;
                        if sx < 0. || sx >= big as f32 {
                            continue;
                        }
                        let sx = if mirror { big - 1 - sx as usize } else { sx as usize };
                        let t = from[sy as usize * big + sx];
                        if t[3] >= 128 {
                            out[y * big + x] = t;
                        }
                    }
                }
            }
        }
        // Dilate the foliage: a clear texel beside foliage takes its colour, a little darker (shade inside the bush).
        let radius = 3i32;
        let copy = out.clone();
        for y in 0..big as i32 {
            for x in 0..big as i32 {
                if copy[y as usize * big + x as usize][3] != 0 {
                    continue;
                }
                let near = (-radius..=radius).flat_map(|dy| (-radius..=radius).map(move |dx| (dy, dx))).find_map(
                    |(dy, dx)| {
                        let (u, t) = (x + dx, y + dy);
                        let in_view = (0..big as i32).contains(&u) && (0..big as i32).contains(&t);
                        in_view.then(|| copy[t as usize * big + u as usize]).filter(|c| c[3] != 0)
                    },
                );
                if let Some(c) = near {
                    out[y as usize * big + x as usize] = [
                        (f32::from(c[0]) * 0.8) as u8,
                        (f32::from(c[1]) * 0.8) as u8,
                        (f32::from(c[2]) * 0.8) as u8,
                        255,
                    ];
                }
            }
        }
        if look.block {
            squarely(&mut out, big);
        }
        twigs(&mut out, big, v, gain, look.twigs);
        for y in 0..view {
            for x in 0..view {
                let (mut rgb, mut count) = ([0u32; 3], 0u32);
                for (dy, dx) in (0..2).flat_map(|dy| (0..2).map(move |dx| (dy, dx))) {
                    let t = out[(y * 2 + dy) * big + x * 2 + dx];
                    if t[3] != 0 {
                        count += 1;
                        (0..3).for_each(|k| rgb[k] += u32::from(t[k]));
                    }
                }
                if count == 0 {
                    continue;
                }
                let at = (y * view * cards + v * view + x) * 4;
                let leaf = look.block || rgb[1] >= rgb[0];
                (0..3).for_each(|k| {
                    let tint = if leaf { look.tint[k] } else { 1. };
                    atlas[at + k] = ((rgb[k] / count) as f32 * gain[k] * tint).round().min(255.) as u8;
                    sum[k] += u64::from(atlas[at + k]);
                });
                atlas[at + 3] = (count * 255 / 4) as u8;
                covered += 1;
            }
        }
    }
    let mean = sum.map(|s| (s / covered.max(1)) as u8);
    for t in atlas.chunks_exact_mut(4).filter(|t| t[3] == 0) {
        t[..3].copy_from_slice(&mean);
    }
    ((view * cards) as u32, SHRUB_VIEW, atlas)
}

/// Trims `out` (`big` texels square) to the hedge's box ([`NEAT_BOX`]): texels outside are cleared and holes inside take the
/// colour of a foliage texel beside them (dimmed, a few passes), so the faces are solid leaf and the top is a straight edge.
fn squarely(out: &mut [[u8; 4]], big: usize) {
    let side = (NEAT_BOX.0 * big as f32) as usize;
    let top = (NEAT_BOX.1 * big as f32) as usize;
    let inside = |x: usize, y: usize| y >= top && x >= side && x < big - side;
    for y in 0..big {
        for x in (0..big).filter(|&x| !inside(x, y)) {
            out[y * big + x] = [0; 4];
        }
    }
    for _ in 0..8 {
        let copy = out.to_vec();
        let mut open = false;
        for y in top..big {
            for x in side..big - side {
                if copy[y * big + x][3] != 0 {
                    continue;
                }
                let near = (y.saturating_sub(3)..(y + 4).min(big))
                    .flat_map(|v| (x.saturating_sub(3)..(x + 4).min(big)).map(move |u| (u, v)))
                    .find(|&(u, v)| copy[v * big + u][3] != 0 && inside(u, v));
                match near {
                    Some((u, v)) => {
                        let c = copy[v * big + u];
                        let dim = |k: usize| (f32::from(c[k]) * 0.85) as u8;
                        out[y * big + x] = [dim(0), dim(1), dim(2), 255];
                    }
                    None => open = true,
                }
            }
        }
        if !open {
            break;
        }
    }
}

/// The `CARDS` views of `parts` the bush is made of, each `SHRUB_VIEW * SHRUB_SUPERSAMPLE` square, in the box of `p`.
fn shrub_views(parts: &[SourcePart], p: &Prototype) -> Vec<Vec<[u8; 4]>> {
    let samplers: Vec<_> = parts.iter().map(|part| (part, shared::Sampler::new(part))).collect();
    let samplers: Vec<_> = samplers.iter().map(|(part, s)| (*part, s)).collect();
    (0..shared::CARDS)
        .map(|v| {
            let azimuth = std::f32::consts::PI * v as f32 / shared::CARDS as f32;
            let size = SHRUB_VIEW * SHRUB_SUPERSAMPLE;
            let (mut view, depth) =
                shared::render_depth(&samplers, azimuth, (p.radius, p.low, p.high), BRIGHTNESS, size);
            shared::relief(&mut view, &depth, size, p.radius);
            view
        })
        .collect()
}

/// Shrub model `key`: its cards' box from [`load`], the picture a [`bushy`] one at [`SHRUB_VIEW`] in the shrub grade, cached.
fn load_shrub(
    assets: &Path,
    cache: &Path,
    key: &str,
    grade: [f32; 3],
    tag: &str,
    log: &dyn Fn(&str),
) -> Result<Prototype, String> {
    let (path, posed) = model_file(assets, key)?;
    let stamp = format!("{} bush{SHRUB_VERSION} view{SHRUB_VIEW} grade{grade:?} {tag}", cache_key(&path)?);
    let bush_key = format!("{key}#bush{tag}");
    if let Some((p, _)) = restore(cache, &bush_key, &stamp) {
        return Ok(p);
    }
    let started = std::time::Instant::now();
    let (mut p, crown) = load(assets, cache, key, false, log)?;
    let (parts, _, _) = source_parts(&Gltf::open(&path)?, node_of(key), posed)?;
    let rows: &Rows = match tag {
        "bracken" => &BRACKEN_ROWS,
        "neat" => &NEAT_ROWS,
        _ => &SHRUB_ROWS,
    };
    let look = shag(tag).unwrap_or(BOX);
    p.atlas = bushy_with(&shrub_views(&parts, &p), grade, rows, &look);
    save(cache, &bush_key, &stamp, &p, crown)?;
    log(&format!("shrub {key}: bush atlas in {:.1} s", started.elapsed().as_secs_f64()));
    Ok(p)
}

/// One model's size and where its cards came from.
#[derive(Debug, Clone)]
struct Entry {
    key: String,
    /// The shaded variant ([`SHADE`]): trees inside a stand.
    dark: bool,
    /// The same cards without the near model: the key of its cards-only twin in `prototypes`.
    cards: String,
    /// The model without its tint: entries of one base differ only in colour.
    base: String,
    /// How far up the model (0..1 of its height) its foliage starts.
    crown_base: f64,
    kind: Kind,
    /// Metres tall and wide at a size of 1.
    height: f64,
    span: f64,
    /// Median edge (m) of the near model's flat trunk triangles at a size of 1: they grow with the size, and a trunk of
    /// edges over [`COARSE_EDGE`] m reads as slabs. Zero without a trunk part.
    coarse: f64,
    /// The share of the card's width its foliage spans ([`crown_fill`]): 1 for a shrub.
    fill: f64,
}

/// The models a stage's trees are drawn from.
pub struct Models {
    entries: Vec<Entry>,
    prototypes: HashMap<String, Prototype>,
    /// [`crown_fill`] of each base model, measured on the first of its entries.
    fills: HashMap<String, f64>,
    /// `--species`: the trees (not the shrubs) are drawn from these instead.
    species: Option<crate::species::Set>,
    /// `crate::hedgeset`'s sections: their prototypes are drawn like any model's (placed by the caller).
    hedges: Option<crate::hedgeset::HedgeSet>,
}

/// The share of a card's width that the foliage of `p`'s views spans (columns with 3 or more covered texels, mean over the
/// views): the card is the model's box, and a slim sapling fills half of it.
fn crown_fill(p: &Prototype) -> f64 {
    let (w, h, rgba) = (p.atlas.0 as usize, p.atlas.1 as usize, &p.atlas.2);
    // Square views side by side, or the four of a tall tree's narrower ones.
    let views = if h > 0 && w % h == 0 { w / h } else { shared::CARDS };
    if h == 0 || w % views != 0 || rgba.len() < w * h * 4 {
        return 1.;
    }
    let side = w / views;
    let mut sum = 0.;
    for v in 0..views {
        let columns: Vec<usize> =
            (0..side).filter(|&x| (0..h).filter(|&y| rgba[(y * w + v * side + x) * 4 + 3] != 0).count() >= 3).collect();
        if let (Some(a), Some(b)) = (columns.first(), columns.last()) {
            sum += (b - a + 1) as f64 / side as f64;
        }
    }
    (sum / views as f64).clamp(0.25, 1.)
}

/// The glTF of model `key` (`<folder>/<node>`) under `assets` and whether its nodes carry the pose ([`Gltf::primitives_posed`]):
/// Poly Haven's `<folder>/<folder>_1k.gltf`, else a Quixel Megascans plant's `<folder>/standard/*_nonUE.gltf` (the export
/// without Unreal's conventions: Y up once its node turns the Z-up centimetre mesh).
fn model_file(assets: &Path, key: &str) -> Result<(PathBuf, bool), String> {
    let (folder, _) = key.split_once('/').ok_or_else(|| format!("model {key}: <folder>/<node>"))?;
    let path = assets.join(folder).join(format!("{folder}_1k.gltf"));
    if path.exists() {
        return Ok((path, false));
    }
    let quixel = std::fs::read_dir(assets.join(folder).join("standard"))
        .into_iter()
        .flatten()
        .filter_map(|f| f.ok().map(|f| f.path()))
        .find(|p| p.to_string_lossy().ends_with("_nonUE.gltf"));
    quixel.map(|p| (p, true)).ok_or_else(|| format!("model {key}: no {}", path.display()))
}

fn node_of(key: &str) -> &str {
    key.split_once('/').map_or(key, |(_, node)| node)
}

/// Fits the unit space to a node: `x, z` over `-1..1` about its axis (the node's origin), `y` over `0..1` from its lowest
/// point. Returns `(parts, width, height)`, the box in metres (its width the mesh's wider side).
pub fn source_parts(gltf: &Gltf, node: &str, posed: bool) -> Result<(Vec<SourcePart>, f64, f64), String> {
    let primitives = if posed { gltf.primitives_posed(node)? } else { gltf.primitives(node)? };
    let points = || primitives.iter().flat_map(|p| p.positions.iter());
    let radius = points().fold(0f32, |r, p| r.max(p[0].abs()).max(p[2].abs()));
    let (low, high) = points().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    if !(radius > 0. && high > low) {
        return Err(format!("{node} has no extent"));
    }
    let (mut x, mut z) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
    for p in points() {
        (x, z) = ([x[0].min(p[0]), x[1].max(p[0])], [z[0].min(p[2]), z[1].max(p[2])]);
    }
    let height = high - low;
    let to_unit = |p: &[f32; 3]| [p[0] / radius, (p[1] - low) / height, p[2] / radius];
    let mut parts = Vec::new();
    for p in &primitives {
        let material = &gltf.materials[p.material];
        for chunk in chunks(p) {
            parts.push(SourcePart {
                positions: chunk.positions.iter().map(to_unit).collect(),
                normals: chunk.normals,
                uvs: chunk.uvs,
                indices: chunk.indices,
                albedo: material.albedo.clone(),
                cut: material.cut.clone(),
            });
        }
    }
    let width = f64::from((x[1] - x[0]).max(z[1] - z[0]));
    Ok((parts, width, f64::from(height)))
}

/// The primitive's triangles in meshes of at most [`CHUNK`] vertices, each with its own vertices and 16-bit indices.
fn chunks(p: &Primitive) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut at = HashMap::<u32, u16>::new();
    let mut current = Chunk::default();
    for tri in p.indices.chunks_exact(3) {
        let new = tri.iter().filter(|i| !at.contains_key(i)).count();
        if current.positions.len() + new > CHUNK {
            out.push(std::mem::take(&mut current));
            at.clear();
        }
        for &i in tri {
            let n = *at.entry(i).or_insert_with(|| {
                current.positions.push(p.positions[i as usize]);
                current.normals.push(p.normals[i as usize]);
                current.uvs.push(p.uvs[i as usize]);
                (current.positions.len() - 1) as u16
            });
            current.indices.push(n);
        }
    }
    if !current.indices.is_empty() {
        out.push(current);
    }
    out
}

#[derive(Default)]
struct Chunk {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

fn stamp(path: &Path) -> Result<String, String> {
    let m = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let modified = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    Ok(format!("{}:{}", m.len(), modified.map_or(0, |d| d.as_nanos())))
}

/// What a cached bake of `key` must match: the glTF and its buffer's size and time and the bake's constants.
fn cache_key(gltf: &Path) -> Result<String, String> {
    // The buffer is `<asset>.bin` beside `<asset>_1k.gltf` (a Quixel plant's one folder up from its `standard/`); any `.bin`
    // there counts.
    let beside = gltf.parent().unwrap_or(Path::new("."));
    let folders = std::iter::once(beside).chain(beside.parent().filter(|_| beside.ends_with("standard")));
    let bins: Vec<String> = folders
        .flat_map(std::fs::read_dir)
        .flatten()
        .filter_map(|f| f.ok().map(|f| f.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "bin"))
        .map(|p| stamp(&p))
        .collect::<Result<_, _>>()?;
    Ok(format!(
        "v{BAKE_VERSION} view{} tall{} ss{} cards{} bright{BRIGHTNESS} gltf{} bin{}",
        CARD_STYLE.view,
        CARD_STYLE.tall,
        shared::SUPERSAMPLE,
        shared::CARDS,
        stamp(gltf)?,
        bins.join(",")
    ))
}

fn cache_paths(cache: &Path, key: &str) -> (PathBuf, PathBuf) {
    let stem = key.replace('/', "__");
    (cache.join(format!("{stem}.png")), cache.join(format!("{stem}.json")))
}

fn save(cache: &Path, key: &str, stamp: &str, p: &Prototype, crown_base: f64) -> Result<(), String> {
    std::fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let (png_path, json_path) = cache_paths(cache, key);
    let (w, h, rgba) = &p.atlas;
    let file = std::fs::File::create(&png_path).map_err(|e| format!("{}: {e}", png_path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), *w, *h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(rgba))
        .map_err(|e| format!("{}: {e}", png_path.display()))?;
    let json = serde_json::json!({ "stamp": stamp, "radius": p.radius, "low": p.low, "high": p.high,
        "width": p.width, "height": p.height, "span": p.span, "crown_base": crown_base });
    std::fs::write(&json_path, json.to_string()).map_err(|e| format!("{}: {e}", json_path.display()))
}

/// The cached cards of `key` if they were baked from the same files and constants.
fn restore(cache: &Path, key: &str, stamp: &str) -> Option<(Prototype, f64)> {
    let (png_path, json_path) = cache_paths(cache, key);
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(json_path).ok()?).ok()?;
    if json["stamp"] != stamp {
        return None;
    }
    let (w, h, rgba) = crate::gltf::decode_rgba_png(&png_path).ok()?;
    let f = |k: &str| json[k].as_f64();
    let prototype = Prototype {
        atlas: (w, h, rgba) as Image,
        radius: f("radius")? as f32,
        low: f("low")? as f32,
        high: f("high")? as f32,
        width: f("width")?,
        height: f("height")?,
        span: f("span")?,
        parts: Vec::new(),
    };
    Some((prototype, f("crown_base")?))
}

/// How far up the unit mesh its foliage starts: the 2nd percentile of the cut-out parts' vertex heights (0 without any).
fn crown_base(parts: &[SourcePart]) -> f64 {
    let mut ys: Vec<f32> =
        parts.iter().filter(|p| p.cut.is_some()).flat_map(|p| p.positions.iter().map(|v| v[1])).collect();
    if ys.is_empty() {
        return 0.;
    }
    let k = ys.len() / 50;
    f64::from(*ys.select_nth_unstable_by(k, f32::total_cmp).1)
}

/// What a cached near model must match: the cards' key and the near model's constants.
fn near_key(cards: &str) -> String {
    format!(
        "near{NEAR_VERSION} clusters{} trunk{} tile{} {cards}",
        treemodel::FOLIAGE_CLUSTERS,
        treemodel::TRUNK_TRIANGLES,
        CARD_STYLE.view
    )
}

fn near_path(cache: &Path, key: &str) -> PathBuf {
    cache.join(format!("{}.near", key.replace('/', "__")))
}

/// Model `key` (`<folder>/<node>`) from `assets`: its cards and its near model, each from `cache` when it is there, else
/// made from the glTF and saved.
pub fn load_prototype(assets: &Path, cache: &Path, key: &str, log: &dyn Fn(&str)) -> Result<(Prototype, f64), String> {
    load(assets, cache, key, true, log)
}

/// The same with `with_near` false: the cards alone (no near model is made or read).
fn load(
    assets: &Path,
    cache: &Path,
    key: &str,
    with_near: bool,
    log: &dyn Fn(&str),
) -> Result<(Prototype, f64), String> {
    let (path, posed) = model_file(assets, key)?;
    let stamp = cache_key(&path)?;
    let near_stamp = near_key(&stamp);
    let cards = restore(cache, key, &stamp);
    let near = if with_near {
        std::fs::read(near_path(cache, key)).ok().and_then(|b| treemodel::from_bytes(&near_stamp, &b))
    } else {
        Some(Vec::new())
    };
    if let (Some((mut p, crown)), Some(near)) = (cards.clone(), near.clone()) {
        log(&format!("tree model {key}: cards{} from the cache", if with_near { " and near model" } else { "" }));
        p.parts = near;
        return Ok((p, crown));
    }
    let started = std::time::Instant::now();
    let gltf = Gltf::open(&path)?;
    let (parts, width, height) = source_parts(&gltf, node_of(key), posed)?;
    let triangles: usize = parts.iter().map(|p| p.indices.len() / 3).sum();
    log(&format!("tree model {key}: {triangles} triangles in {} parts", parts.len()));
    let (mut p, crown) = match cards {
        Some(p) => p,
        None => {
            let p = shared::prototype_styled(&parts, width, height, BRIGHTNESS, false, CARD_STYLE)
                .ok_or_else(|| format!("{key} has no extent"))?;
            let crown = crown_base(&parts);
            save(cache, key, &stamp, &p, crown)?;
            (p, crown)
        }
    };
    p.parts = match near {
        Some(near) => near,
        None => {
            let near = treemodel::reduce(&parts, width, height);
            std::fs::write(near_path(cache, key), treemodel::to_bytes(&near_stamp, &near))
                .map_err(|e| format!("{key}: {e}"))?;
            log(&format!("tree model {key}: near model {} triangles", treemodel::triangles(&near)));
            near
        }
    };
    log(&format!(
        "tree model {key}: made in {:.1} s, foliage from {crown:.2} of its height",
        started.elapsed().as_secs_f64()
    ));
    Ok((p, crown))
}

/// A splitmix64 step: the same position always gives the same bits.
pub(crate) fn hash(e: f64, n: f64) -> u64 {
    let mut z = ((e * 100.).round() as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((n * 100.).round() as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The growth of a shrub's height over its highest return: the whole [`SHRUB_HEIGHT_GAIN`] for the understorey fill (its
/// sizes are set for it) and for hedges of [`GAIN_FULL`] m and over, none under [`GAIN_FROM`] m (low scrub: the video's 1 m
/// banks at route 4.25 and 13.25 km read as 1.0-1.3 m in the LiDAR, a 1.3 gain made them 1.5-1.7 m walls).
fn shrub_gain(t: &TreePlacement) -> f64 {
    if t.fill {
        return SHRUB_HEIGHT_GAIN;
    }
    1. + (SHRUB_HEIGHT_GAIN - 1.) * ((t.height - GAIN_FROM) / (GAIN_FULL - GAIN_FROM)).clamp(0., 1.)
}
const GAIN_FROM: f64 = 0.9;
const GAIN_FULL: f64 = 1.5;

fn grown_shrub(t: &TreePlacement) -> f64 {
    if t.kind == Kind::Shrub { (t.height * shrub_gain(t)).min(SHRUB_MAX_HEIGHT.max(t.height)) } else { t.height }
}

/// A smooth hash noise in 0..1 over the ground: a value at the corners of `cell`-metre squares, blended.
fn noise(e: f64, n: f64, cell: f64, salt: f64) -> f64 {
    let (x, y) = (e / cell, n / cell);
    let (i, j) = (x.floor(), y.floor());
    let smooth = |t: f64| t * t * (3. - 2. * t);
    let (fx, fy) = (smooth(x - i), smooth(y - j));
    let corner = |a: f64, b: f64| (hash((i + a) * 7. + salt, (j + b) * 7. + salt) >> 24 & 0xFFFF) as f64 / 65_536.;
    (corner(0., 0.) * (1. - fx) + corner(1., 0.) * fx) * (1. - fy)
        + (corner(0., 1.) * (1. - fx) + corner(1., 1.) * fx) * fy
}

/// The height factor of a hedge shrub, or `None` for a gap. A trimmed hedge among buildings is even (each shrub within 5 %).
/// Elsewhere it is shaggy: its height swings 0.75-1.25 over 9 m stretches, a third of a stretch sags to 0.7, and each shrub
/// differs by 10 %, so the skyline is uneven; where a 6 m noise is under [`HEDGE_GAP`] the hedge is open.
fn hedge_shape(t: &TreePlacement, neat: bool) -> Option<f64> {
    let own = ((hash(t.n, t.e) >> 20) & 0xFFFF) as f64 / 65_536.;
    if neat {
        return Some(0.95 + 0.1 * own);
    }
    if noise(t.e, t.n, 6., 3.) < HEDGE_GAP {
        return None;
    }
    let swing = 0.75 + 0.5 * noise(t.e, t.n, 9., 1.);
    let sag = if noise(t.e, t.n, 4., 2.) < 0.2 { 0.7 } else { 1. };
    Some(swing * sag * (0.9 + 0.2 * own))
}
/// Hedge noise under this opens a gap (about 9 % of a hedge).
const HEDGE_GAP: f64 = 0.17;

/// The model, size, width and turn of the tree at `t`, from the `(height, span)` of each candidate model: `variant` is
/// the hashed pick among them.
fn choose(t: &TreePlacement, models: &[(f64, f64)]) -> (usize, f64, f64, f64) {
    let h = hash(t.e, t.n);
    let unit = |shift: u32| ((h >> shift) & 0xFFFF) as f64 / 65_536.;
    let variant = (h % models.len() as u64) as usize;
    let (height, span) = models[variant];
    let size = t.height / height;
    let range = match t.kind {
        Kind::Shrub => SHRUB_WIDTH_RANGE,
        Kind::Broadleaf => BROADLEAF_WIDTH_RANGE,
        Kind::Conifer => WIDTH_RANGE,
    };
    let width =
        (2. * t.crown_radius / (span * size)).clamp(range.0, range.1) * (1. + WIDTH_JITTER * (2. * unit(24) - 1.));
    (variant, size, width, unit(8) * std::f64::consts::TAU)
}

impl Models {
    /// Loads (or bakes) every model under `assets`, caching in `cache`. A model whose folder is missing is skipped. With
    /// `fab` (a folder of Quixel Megascans plants, [`FAB_SHRUBS`]) the shrubs come from it instead of `assets`' shrub_02.
    pub fn load(assets: &Path, cache: &Path, fab: Option<&Path>, log: &dyn Fn(&str)) -> Result<Self, String> {
        let (shrub_dir, shrubs) = fab.map_or((assets, &POLYHAVEN_SHRUBS), |dir| (dir, &FAB_SHRUBS));
        let mut models = Self {
            entries: Vec::new(),
            prototypes: HashMap::new(),
            fills: HashMap::new(),
            species: None,
            hedges: None,
        };
        let present = |key: &str| assets.join(key.split('/').next().unwrap_or_default()).is_dir();
        for key in CONIFERS.iter().filter(|k| present(k)) {
            let (p, crown) = load_prototype(assets, cache, key, log)?;
            let mut p = graded(crowned(p, false), GRADE_CONIFER);
            let w = p.atlas.0 as usize;
            crown::bleed(&mut p.atlas.2, w, BLEED);
            models.add_with(Kind::Conifer, key, key, crown, p);
        }
        for key in BROADLEAVES.iter().filter(|k| present(k)) {
            let (p, crown) = load_prototype(assets, cache, key, log)?;
            let p = crowned(p, true);
            for tint in &TINTS {
                models.add_with(Kind::Broadleaf, &format!("{key}#{}", tint.name), key, crown, tinted(p.clone(), tint));
            }
        }
        models.add_shrubs(shrub_dir, shrubs, cache, log)?;
        Ok(models)
    }

    /// The shrubs of `set` from the folders of `dir`; one whose folder is missing is skipped.
    fn add_shrubs(&mut self, dir: &Path, set: &ShrubSet, cache: &Path, log: &dyn Fn(&str)) -> Result<(), String> {
        let present = |key: &str| dir.join(key.split('/').next().unwrap_or_default()).is_dir();
        let classes: [Vec<(&str, &str)>; 4] = [
            set.plain.iter().map(|&k| (k, "")).collect(),
            set.bracken.iter().map(|&k| (k, "bracken")).collect(),
            set.shag.to_vec(),
            set.neat.iter().map(|&k| (k, "neat")).collect(),
        ];
        for (key, tag) in classes.into_iter().flatten().filter(|(k, _)| present(k)) {
            let name = if tag.is_empty() { key.to_owned() } else { format!("{key}#{tag}") };
            self.add(Kind::Shrub, &name, load_shrub(dir, cache, key, (set.grade)(key, tag), tag, log)?);
        }
        Ok(())
    }

    pub fn add(&mut self, kind: Kind, key: &str, p: Prototype) {
        self.add_with(kind, key, key, 0., p);
    }

    /// Adds `p` and, for a tree, its darker twin for trees in the shade of a stand.
    fn add_with(&mut self, kind: Kind, key: &str, base: &str, crown_base: f64, p: Prototype) {
        if kind != Kind::Shrub {
            self.add_one(kind, &format!("{key}!dark"), base, crown_base, graded(p.clone(), SHADE), true);
        }
        self.add_one(kind, key, base, crown_base, p, false);
    }

    fn add_one(&mut self, kind: Kind, key: &str, base: &str, crown_base: f64, p: Prototype, dark: bool) {
        let fill =
            if kind == Kind::Shrub { 1. } else { *self.fills.entry(base.to_owned()).or_insert_with(|| crown_fill(&p)) };
        let cards = format!("{key}~cards");
        self.prototypes.insert(cards.clone(), Prototype { parts: Vec::new(), ..p.clone() });
        self.entries.push(Entry {
            coarse: trunk_edge(&p),
            key: key.to_owned(),
            dark,
            cards,
            base: base.to_owned(),
            crown_base,
            kind,
            height: p.height * f64::from(p.high - p.low),
            span: p.span,
            fill,
        });
        self.prototypes.insert(key.to_owned(), p);
    }

    pub fn prototype(&self, key: &str) -> Option<&Prototype> {
        self.prototypes
            .get(key)
            .or_else(|| self.species.as_ref()?.prototype(key))
            .or_else(|| self.hedges.as_ref()?.prototype(key))
    }

    pub fn use_hedges(&mut self, set: crate::hedgeset::HedgeSet) {
        self.hedges = Some(set);
    }

    pub fn hedges(&self) -> Option<&crate::hedgeset::HedgeSet> {
        self.hedges.as_ref()
    }

    /// Draws the trees (not the shrubs) from `set`.
    pub fn use_species(&mut self, set: crate::species::Set) {
        self.species = Some(set);
    }

    /// `trees` as placed trees on `ground`, in the stage's frame; those it has no height for are dropped. A kind with no
    /// model is dropped too.
    /// `near(tree, position)` says whether a tree (never a shrub, which has none) is drawn as a near model within the
    /// writer's range; where it is not, only as cards. `blocks(vertices)` says whether a near model's vertices (stage frame) reach
    /// into what the road keeps clear: that tree is drawn as cards. `neat(shrub)` says whether a hedge is a trimmed one (among buildings).
    pub fn place(
        &self,
        trees: &[TreePlacement],
        ground: &dyn Fn(f64, f64) -> Option<f64>,
        near: &dyn Fn(&TreePlacement, [f64; 3]) -> bool,
        blocks: &dyn Fn(&[[f64; 3]]) -> bool,
        neat: &dyn Fn(&TreePlacement) -> bool,
    ) -> Vec<Placed<'_>> {
        // Per kind, the models (each a group of entries that differ in tint only).
        let by_kind = |kind, dark| {
            let mut groups: Vec<Vec<&Entry>> = Vec::new();
            for e in self.entries.iter().filter(move |e| e.kind == kind && e.dark == dark) {
                match groups.iter_mut().find(|g| g[0].base == e.base) {
                    Some(g) => g.push(e),
                    None => groups.push(vec![e]),
                }
            }
            groups
        };
        let [conifers, broadleaves, dark_conifers, dark_broadleaves, all_shrubs] = [
            by_kind(Kind::Conifer, false),
            by_kind(Kind::Broadleaf, false),
            by_kind(Kind::Conifer, true),
            by_kind(Kind::Broadleaf, true),
            by_kind(Kind::Shrub, false),
        ];
        let bracken = |g: &Vec<&Entry>| g[0].key.ends_with("#bracken");
        let neat_key = |g: &Vec<&Entry>| g[0].key.ends_with("#neat");
        let shrubs: Vec<_> =
            all_shrubs.iter().filter(|g| !bracken(g) && !g[0].key.contains("#shag") && !neat_key(g)).cloned().collect();
        let neats: Vec<_> = all_shrubs.iter().filter(|g| neat_key(g)).cloned().collect();
        let shags: Vec<(u64, Vec<_>)> = SHAG_WEIGHTS
            .iter()
            .map(|&(tag, weight)| {
                let suffix = format!("#{tag}");
                (weight, all_shrubs.iter().filter(|g| g[0].key.ends_with(&suffix)).cloned().collect::<Vec<_>>())
            })
            .filter(|(_, g)| !g.is_empty())
            .collect();
        // Bramble is bare and brown, scrub olive and yellow: the hedge looks of those tints.
        let tinted = |tags: &[&str]| -> Vec<_> {
            all_shrubs.iter().filter(|g| tags.iter().any(|t| g[0].key.ends_with(&format!("#{t}")))).cloned().collect()
        };
        let (brambles, scrubs) = (tinted(&["shagbrown", "shagbare"]), tinted(&["shag", "shagyellow"]));
        let cover_looks = |c: Cover| if c == Cover::Bramble { &brambles } else { &scrubs };
        let low_shrubs: Vec<_> = all_shrubs.iter().filter(|g| bracken(g)).cloned().collect();
        let density = stand_density(trees);
        trees
            .iter()
            .filter_map(|t| {
                let neat_hedge = t.kind == Kind::Shrub && !t.fill && neat(t);
                let mut grown = TreePlacement { height: grown_shrub(t), ..*t };
                if t.cover != Cover::None {
                    // Hand-placed ground cover is drawn at its own height.
                    grown.height = t.height;
                } else if t.kind == Kind::Shrub && !t.fill {
                    // The swing never takes a hedge over its evidence's own growth: the highest return is already the
                    // top of a thick hedge, and the +25 % stretches stood 3.5-4.4 m against the video's 2-3 m.
                    grown.height = (grown.height * hedge_shape(t, neat_hedge)?).min(t.height * SHRUB_HEIGHT_GAIN);
                    if neat_hedge {
                        let level = NEAT_HEIGHT.0 + (NEAT_HEIGHT.1 - NEAT_HEIGHT.0) * noise(t.e, t.n, NEAT_RUN, 5.);
                        grown.height = level.min(t.height.max(NEAT_HEIGHT.0));
                    }
                } else if t.kind == Kind::Broadleaf && !t.fill {
                    grown.crown_radius *= FIELD_CROWN_GAIN;
                }
                let t = &grown;
                let shaded = t.kind != Kind::Shrub && (t.fill || density(t) >= SHADED_NEIGHBOURS);
                if let Some(set) = self.species.as_ref().filter(|_| t.kind != Kind::Shrub) {
                    return set.place(t, ground(t.e, t.n)?, density(t), shaded, near);
                }
                let candidates = match (t.kind, shaded) {
                    (Kind::Conifer, false) => &conifers,
                    (Kind::Conifer, true) => &dark_conifers,
                    (Kind::Broadleaf, false) => &broadleaves,
                    (Kind::Broadleaf, true) => &dark_broadleaves,
                    // The floor of a wood: low understorey is mostly bracken brown.
                    (Kind::Shrub, _) if t.fill && t.height < BRACKEN_BELOW && !low_shrubs.is_empty() => {
                        if (hash(t.e, t.n) >> 52) % 4 < BRACKEN_SHARE { &low_shrubs } else { &shrubs }
                    }
                    (Kind::Shrub, _) if t.cover == Cover::Bracken && !low_shrubs.is_empty() => &low_shrubs,
                    (Kind::Shrub, _) if t.cover != Cover::None && !cover_looks(t.cover).is_empty() => cover_looks(t.cover),
                    (Kind::Shrub, _) if neat_hedge && !neats.is_empty() => &neats,
                    (Kind::Shrub, _) if !t.fill && !neat_hedge && !shags.is_empty() => {
                        // A stretch of hedge is mostly one look: its 12 m cell's, one in three its own.
                        let own = hash(t.e, t.n);
                        let cell = hash((t.e / 12.).floor() * 12., (t.n / 12.).floor() * 12.);
                        let bits = if (own >> 40).is_multiple_of(3) { own } else { cell };
                        let total: u64 = shags.iter().map(|(w, _)| w).sum();
                        let mut pick = (bits >> 8) % total;
                        shags
                            .iter()
                            .find(|(w, _)| {
                                let hit = pick < *w;
                                pick = pick.saturating_sub(*w);
                                hit
                            })
                            .map_or(&shrubs, |(_, g)| g)
                    }
                    (Kind::Shrub, _) => &shrubs,
                };
                if candidates.is_empty() {
                    return None;
                }
                let z = ground(t.e, t.n)?;
                // The crown's width is over the foliage of the card, not the card ([`crown_fill`]).
                let dims: Vec<_> = candidates.iter().map(|g| (g[0].height, g[0].span * g[0].fill)).collect();
                // A tall broadleaf takes the broadest model ([`BIG_TREE`]), one in [`BIG_OTHER`] any.
                let broad: Vec<usize> =
                    if t.kind == Kind::Broadleaf && t.height >= BIG_TREE && !hash(t.n, t.e).is_multiple_of(BIG_OTHER) {
                        let widest = candidates.iter().map(|g| g[0].span * g[0].fill).fold(0., f64::max);
                        (0..candidates.len()).filter(|&i| dims[i].1 >= 0.8 * widest).collect()
                    } else {
                        Vec::new()
                    };
                let mut allowed = if broad.is_empty() { (0..candidates.len()).collect() } else { broad };
                if t.kind == Kind::Broadleaf && t.height >= TALL_BROADLEAF {
                    let high: Vec<usize> =
                        allowed.iter().copied().filter(|&i| candidates[i][0].crown_base >= TALL_BASE).collect();
                    let high = if high.is_empty() {
                        (0..candidates.len()).filter(|&i| candidates[i][0].crown_base >= TALL_BASE).collect()
                    } else {
                        high
                    };
                    if !high.is_empty() {
                        allowed = high;
                    }
                }
                let pool: Vec<_> = allowed.iter().map(|&i| dims[i]).collect();
                let (variant, size, width, angle) = choose(t, &pool);
                let variant = allowed[variant];
                let group = &candidates[variant];
                let entry = group[tint_index(t, group.len())];
                // The trunk below the crown is as long as the model's, scaled to the LiDAR height: sunk, with the
                // model enlarged to keep its top at that height, the crown starts at the kind's own share of it.
                let (size, sink) = crown_fit(t, entry, size);
                let width = width / (size / (t.height / entry.height)).max(1e-6);
                let position = [t.e, t.n, z - sink];
                let mut placed = Placed { model: &entry.key, position, size, width, angle };
                if !near(t, position)
                    || entry.coarse * size > COARSE_EDGE
                    || self.prototype(&entry.key).is_some_and(|p| blocks(&vertices(&placed, p)))
                {
                    placed.model = &entry.cards;
                }
                Some(placed)
            })
            .collect()
    }
}

/// Median edge (m, at a size of 1) of the flat trunk part's triangles of `proto`'s near model (the part with the 2 x 2
/// texture [`treemodel`] gives its solids); zero where there is none.
fn trunk_edge(proto: &Prototype) -> f64 {
    let Some(part) = proto.parts.iter().find(|p| p.texture.0 == 2) else { return 0. };
    let metres = |i: u16| {
        let p = part.positions[usize::from(i)];
        [f64::from(p[0]) * proto.width, f64::from(p[1]) * proto.height, f64::from(p[2]) * proto.width]
    };
    let mut edges: Vec<f64> = part
        .indices
        .chunks_exact(3)
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .map(|(a, b)| {
            let (a, b) = (metres(a), metres(b));
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        })
        .collect();
    edges.sort_by(f64::total_cmp);
    edges.get(edges.len() / 2).copied().unwrap_or(0.)
}

/// The vertices of `proto`'s near model as `tree` stands, in the stage's frame (`x` east, `y` north, `z` up), as
/// [`shared::tree_placement`] turns and scales them.
pub fn vertices(tree: &Placed, proto: &Prototype) -> Vec<[f64; 3]> {
    let (across, (sin, cos)) = (tree.size * tree.width * proto.width, tree.angle.sin_cos());
    proto
        .parts
        .iter()
        .flat_map(|part| &part.positions)
        .map(|p| {
            let (x, y) = (f64::from(p[0]), -f64::from(p[2]));
            [
                tree.position[0] + across * (cos * x + sin * y),
                tree.position[1] + across * (cos * y - sin * x),
                tree.position[2] + tree.size * proto.height * f64::from(p[1]),
            ]
        })
        .collect()
}

/// Trees (not shrubs) in the 3 x 3 cells of 10 m about a tree, itself included: the stand's density where it stands.
fn stand_density(trees: &[TreePlacement]) -> impl Fn(&TreePlacement) -> usize {
    let cell = |v: f64| (v / 10.).floor() as i64;
    let mut count: HashMap<(i64, i64), usize> = HashMap::new();
    for t in trees.iter().filter(|t| t.kind != Kind::Shrub) {
        *count.entry((cell(t.e), cell(t.n))).or_default() += 1;
    }
    move |t| {
        let (x, y) = (cell(t.e), cell(t.n));
        (x - 1..=x + 1).flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j))).filter_map(|c| count.get(&c)).sum()
    }
}

/// How far up a tree (0..1 of its height) its crown should start: a spruce's reaches near the ground, a broadleaf stands
/// on a bole.
fn crown_start(t: &TreePlacement) -> f64 {
    match t.kind {
        Kind::Conifer => CROWN_START.0,
        Kind::Broadleaf if t.height >= TALL_BROADLEAF => TALL_START,
        Kind::Broadleaf => CROWN_START.1,
        Kind::Shrub => 0.,
    }
}

/// `(size, sink)`: the model's scale to the tree's height `t.height` with its foliage lowered to [`crown_start`]: the
/// model scaled up by `(1 - start) / (1 - base)` and sunk until its top is at the height, so the bole below the foliage
/// is shorter and the crown larger. Unchanged where the model's foliage starts at or under that already.
fn crown_fit(t: &TreePlacement, e: &Entry, size: f64) -> (f64, f64) {
    let (start, base) = (crown_start(t), e.crown_base);
    if base <= start || base >= 1. {
        return (size, 0.);
    }
    let size = size * (1. - start) / (1. - base);
    (size, size * e.height - t.height)
}

/// Which of a group's `n` tints the tree at `t` has: weighted by [`TINTS`], mostly shared with its neighbours (a stand of
/// one colour, 40 m cells) and a few its own. One entry: that one.
fn tint_index(t: &TreePlacement, n: usize) -> usize {
    if n != TINTS.len() {
        return 0;
    }
    let own = hash(t.e, t.n);
    let cell = hash((t.e / 40.).floor() * 40., (t.n / 40.).floor() * 40.);
    let bits = if (own >> 40) & 0xFF < 150 { cell } else { own };
    let total: u32 = TINTS.iter().map(|x| x.weight).sum();
    let mut pick = ((bits >> 8) % u64::from(total)) as u32;
    for (i, tint) in TINTS.iter().enumerate() {
        if pick < tint.weight {
            return i;
        }
        pick -= tint.weight;
    }
    0
}

/// The placements in `rbr-track-maker trees`' JSON.
pub fn read_placements(text: &str) -> Result<Vec<TreePlacement>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    json["trees"]
        .as_array()
        .ok_or("no trees array")?
        .iter()
        .map(|t| {
            let f = |k: &str| t[k].as_f64().ok_or_else(|| format!("tree without {k}: {t}"));
            let kind = match t["kind"].as_str() {
                Some("conifer") => Kind::Conifer,
                Some("broadleaf") => Kind::Broadleaf,
                Some("shrub") => Kind::Shrub,
                other => return Err(format!("tree kind {other:?}")),
            };
            Ok(TreePlacement {
                e: f("e")?,
                n: f("n")?,
                ground_z: f("ground_z")?,
                height: f("height")?,
                crown_radius: f("crown_radius")?,
                kind,
                fill: t["fill"].as_bool().unwrap_or(false),
                cover: Default::default(),
            })
        })
        .collect()
}

#[cfg(test)]
fn quad(x: f32) -> SourcePart {
    SourcePart {
        positions: vec![[-x, 0., 0.], [x, 0., 0.], [x, 1., 0.], [-x, 1., 0.]],
        normals: vec![[0., 0., 1.]; 4],
        uvs: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
        indices: vec![0, 1, 2, 0, 2, 3],
        albedo: Some((1, 1, vec![20, 120, 20, 255])),
        cut: None,
    }
}

/// Two tiny models (a conifer and a broadleaf, 18 m tall, 6 m wide) for tests.
#[cfg(test)]
pub(crate) fn synthetic() -> Models {
    let mut models =
        Models { entries: Vec::new(), prototypes: HashMap::new(), fills: HashMap::new(), species: None, hedges: None };
    let p = shared::prototype_cards(&[quad(1.)], 6., 18., 1.).unwrap();
    models.add(Kind::Conifer, "synthetic/conifer", p.clone());
    models.add(Kind::Broadleaf, "synthetic/broadleaf", p);
    models
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_trimmed_hedge_is_a_solid_box_with_a_flat_top() {
        let big = 64;
        // Scattered foliage, some of it above and beside the box.
        let mut out = vec![[0u8; 4]; big * big];
        for i in (0..big * big).step_by(7) {
            out[i] = [10, 40, 10, 255];
        }
        super::squarely(&mut out, big);
        let (side, top) = ((super::NEAT_BOX.0 * big as f32) as usize, (super::NEAT_BOX.1 * big as f32) as usize);
        for y in 0..big {
            for x in 0..big {
                let inside = y >= top && x >= side && x < big - side;
                if !inside {
                    assert_eq!(out[y * big + x][3], 0, "outside texel {x},{y}");
                } else if y >= top + 4 {
                    assert_ne!(out[y * big + x][3], 0, "hole at {x},{y}");
                }
            }
        }
    }

    use super::*;

    #[test]
    fn low_scrub_keeps_its_height_and_tall_hedges_and_the_fill_grow() {
        let shrub = |height: f64, fill: bool| TreePlacement {
            e: 0.,
            n: 0.,
            ground_z: 0.,
            height,
            crown_radius: 1.,
            kind: Kind::Shrub,
            fill,
            cover: Default::default(),
        };
        assert_eq!(grown_shrub(&shrub(0.8, false)), 0.8);
        assert!((grown_shrub(&shrub(1.5, false)) - 1.5 * SHRUB_HEIGHT_GAIN).abs() < 1e-9);
        assert!(grown_shrub(&shrub(1.2, false)) > 1.2 && grown_shrub(&shrub(1.2, false)) < 1.2 * SHRUB_HEIGHT_GAIN);
        assert!((grown_shrub(&shrub(0.8, true)) - 0.8 * SHRUB_HEIGHT_GAIN).abs() < 1e-9);
    }

    #[test]
    fn a_grade_darkens_the_colour_and_keeps_the_cut_out() {
        let p = Prototype {
            atlas: (1, 1, vec![200, 100, 50, 7]),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 1.,
            height: 1.,
            span: 1.,
            parts: Vec::new(),
        };
        assert_eq!(graded(p, [0.5, 1., 0.]).atlas.2, vec![100, 100, 0, 7]);
    }

    #[test]
    fn a_bushy_card_fills_the_twigs_in_and_keeps_the_background_clear() {
        // Every view a single thin stem, 4 texels wide of the supersampled view.
        let (view, cards) = (SHRUB_VIEW as usize, shared::CARDS);
        let big = view * SHRUB_SUPERSAMPLE as usize;
        let mut one = vec![[0u8; 4]; big * big];
        for y in 0..big {
            for x in big / 2 - 2..big / 2 + 2 {
                one[y * big + x] = [40, 120, 30, 255];
            }
        }
        let views = vec![one.clone(); cards];
        let after = bushy(&views, [1.; 3], &SHRUB_ROWS);
        let stems = one.iter().filter(|t| t[3] != 0).count() / 4;
        let coverage = after.2.chunks_exact(4).filter(|t| t[3] != 0).count() / cards;
        assert!(coverage > 8 * stems, "{stems} -> {coverage}");
        // The top corners stay clear, and the atlas is the views side by side.
        assert_eq!(after.2[3], 0);
        assert_eq!((after.0, after.1), ((view * cards) as u32, view as u32));
    }

    fn proto(rgba: Vec<u8>) -> Prototype {
        Prototype {
            atlas: (rgba.len() as u32 / 4, 1, rgba),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 1.,
            height: 1.,
            span: 1.,
            parts: Vec::new(),
        }
    }

    #[test]
    fn a_tint_colours_leaves_greys_bark_and_a_bare_one_thins_the_leaves_only() {
        // A leaf, a bark texel and a clear one, 400 times over.
        let rgba: Vec<u8> = [[60, 100, 40, 255], [100, 80, 60, 255], [0, 0, 0, 0]].concat().repeat(400);
        let yellow = tinted(proto(rgba.clone()), &TINTS[1]);
        assert!(
            u32::from(yellow.atlas.2[0]) * 10 > u32::from(yellow.atlas.2[1]) * 6 && yellow.atlas.2[2] < 40,
            "{:?}",
            &yellow.atlas.2[..3]
        );
        let bark = &yellow.atlas.2[4..7];
        assert!(bark[0] >= bark[1] && bark[1] >= bark[2] && bark[0] < 100, "{bark:?}");
        assert_eq!(yellow.atlas.2[11], 0);
        let bare = tinted(proto(rgba), &TINTS[4]);
        let leaves = bare.atlas.2.chunks_exact(12).filter(|t| t[3] == 255).count();
        let barks = bare.atlas.2.chunks_exact(12).filter(|t| t[7] == 255).count();
        assert!(leaves > 2 && leaves < 60, "{leaves}");
        assert_eq!(barks, 400);
    }

    #[test]
    fn twigs_grow_inside_the_leaves_outline_from_bark_and_leave_the_clear_texels_clear() {
        // One 128 texel view: a leaf disc with a bark column up its middle.
        let n = 128usize;
        let mut rgba = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let (dx, dy) = (x as f32 - 64., y as f32 - 50.);
                let t = &mut rgba[(y * n + x) * 4..][..4];
                if dx * dx + dy * dy < 40. * 40. {
                    t.copy_from_slice(&[60, 100, 40, 255]);
                }
                if (62..68).contains(&x) && y < 90 {
                    t.copy_from_slice(&[100, 80, 60, 255]);
                }
            }
        }
        let mut twiggy = rgba.clone();
        grow_twigs(&mut twiggy, n, n, 1.);
        let barks = |v: &[u8]| v.chunks_exact(4).filter(|t| t[3] != 0 && t[1] < t[0]).count();
        assert!(barks(&twiggy) > barks(&rgba) + 150, "{} {}", barks(&twiggy), barks(&rgba));
        // Nothing outside the outline (4 texels beyond the leaves) is drawn.
        for y in 0..n {
            for x in 0..n {
                let (dx, dy) = (x as f32 - 64., y as f32 - 50.);
                if dx * dx + dy * dy > 48. * 48. && !(57..73).contains(&x) {
                    assert_eq!(twiggy[(y * n + x) * 4 + 3], 0, "{x} {y}");
                }
            }
        }
        let mut again = rgba.clone();
        grow_twigs(&mut again, n, n, 1.);
        assert_eq!(again, twiggy);
    }

    #[test]
    fn a_slim_models_crown_fill_widens_its_card_and_hedges_vary_with_gaps_and_trimmed_ones_do_not() {
        // Foliage over the middle 100 of 200 texels of a view: half the card.
        let mut rgba = vec![0u8; 200 * 200 * 4];
        for y in 0..200 {
            for x in 50..150 {
                rgba[(y * 200 + x) * 4 + 3] = 255;
            }
        }
        let p = Prototype { atlas: (200, 200, rgba), ..synthetic().prototype("synthetic/conifer").unwrap().clone() };
        assert!((crown_fill(&p) - 0.5).abs() < 0.01);
        let hedge = |i: u32| TreePlacement {
            e: 1000. + f64::from(i) * 0.9,
            n: 2000.,
            ground_z: 0.,
            height: 1.5,
            crown_radius: 1.,
            kind: Kind::Shrub,
            fill: false,
            cover: Default::default(),
        };
        let shapes: Vec<Option<f64>> = (0..400).map(|i| hedge_shape(&hedge(i), false)).collect();
        let gaps = shapes.iter().filter(|s| s.is_none()).count();
        assert!((10..120).contains(&gaps), "{gaps} gaps in 400");
        let (lo, hi) = shapes.iter().flatten().fold((9., 0.), |(l, h): (f64, f64), &s| (l.min(s), h.max(s)));
        assert!(lo < 0.8 && hi > 1.1, "{lo} {hi}");
        assert!((0..400).all(|i| hedge_shape(&hedge(i), true).is_some_and(|f| (0.95..=1.05).contains(&f))));
    }

    #[test]
    fn a_crown_that_starts_too_high_is_lowered_by_sinking_the_enlarged_model() {
        let e = |crown_base| Entry {
            key: "m".into(),
            coarse: 0.,
            dark: false,
            cards: "m~cards".into(),
            base: "m".into(),
            crown_base,
            kind: Kind::Broadleaf,
            height: 10.,
            span: 5.,
            fill: 1.,
        };
        let t = tree(0., 0., 15., 3., Kind::Broadleaf);
        // Foliage from 0.5 of the model; wanted from 0.3: scaled by 0.7/0.5, the top still at 15 m.
        let (size, sink) = crown_fit(&t, &e(0.5), 1.5);
        assert!((size - 2.1).abs() < 1e-9 && (sink - (2.1 * 10. - 15.)).abs() < 1e-9);
        // The foliage then starts at 0.3 of the tree: (0.5 * 21 - 6) / 15.
        assert!(((0.5 * size * 10. - sink) / 15. - 0.3).abs() < 1e-9);
        // Already low: untouched.
        assert_eq!(crown_fit(&t, &e(0.2), 1.5), (1.5, 0.));
        // A tall broadleaf keeps a model whose foliage starts at 0.44: no enlarging to 0.3.
        assert_eq!(crown_fit(&tree(0., 0., 30., 3., Kind::Broadleaf), &e(0.44), 3.), (3., 0.));
    }

    #[test]
    fn tints_follow_their_weights_and_neighbours_share_one() {
        let mut seen = [0; 5];
        for i in 0..4000 {
            seen[tint_index(&tree(f64::from(i) * 13.7, f64::from(i % 31) * 41.3, 20., 3., Kind::Broadleaf), 5)] += 1;
        }
        // The survey's shares: half full, a tenth half-leafed, four tenths bare.
        let share = |n: usize| n as f64 / 4000.;
        assert!((0.4..0.6).contains(&share(seen[0] + seen[1] + seen[2])), "{seen:?}");
        assert!((0.04..0.17).contains(&share(seen[3])) && (0.3..0.5).contains(&share(seen[4])), "{seen:?}");
        assert_eq!(tint_index(&tree(1., 2., 20., 3., Kind::Broadleaf), 1), 0);
        let same = (0..20)
            .filter(|i| {
                tint_index(&tree(405. + f64::from(*i), 805., 20., 3., Kind::Broadleaf), 5)
                    == tint_index(&tree(420., 810., 20., 3., Kind::Broadleaf), 5)
            })
            .count();
        assert!(same >= 10, "{same}");
    }

    fn tree(e: f64, n: f64, height: f64, crown_radius: f64, kind: Kind) -> TreePlacement {
        TreePlacement { e, n, ground_z: 0., height, crown_radius, kind, fill: false, cover: Default::default() }
    }

    #[test]
    fn a_model_is_poly_havens_1k_gltf_or_a_quixel_plants_non_unreal_export() {
        let dir = crate::gltf::tests::temp_dir("model-file");
        let touch = |p: &str| {
            std::fs::create_dir_all(dir.join(p).parent().unwrap()).unwrap();
            std::fs::write(dir.join(p), "{}").unwrap();
        };
        touch("tree/tree_1k.gltf");
        touch("plant/standard/x_tier_2_nonUE.gltf");
        touch("plant/x_tier_2.gltf");
        assert_eq!(model_file(&dir, "tree/node").unwrap(), (dir.join("tree/tree_1k.gltf"), false));
        assert_eq!(model_file(&dir, "plant/node").unwrap(), (dir.join("plant/standard/x_tier_2_nonUE.gltf"), true));
        assert!(model_file(&dir, "none/node").is_err() && model_file(&dir, "plain").is_err());
        assert_eq!(node_of("plant/SM_Var"), "SM_Var");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_fab_shrubs_name_each_class_and_every_model_has_a_grade() {
        for set in [&POLYHAVEN_SHRUBS, &FAB_SHRUBS] {
            assert!(!set.plain.is_empty() && !set.bracken.is_empty() && !set.shag.is_empty() && !set.neat.is_empty());
            let keys = set.plain.iter().chain(set.bracken).chain(set.neat).chain(set.shag.iter().map(|(k, _)| k));
            for key in keys {
                assert!(key.contains('/') && (set.grade)(key, "").iter().all(|g| *g > 0.));
            }
            assert!(set.shag.iter().all(|(_, tag)| shag(tag).is_some()));
        }
    }

    #[test]
    fn a_tree_is_the_lidar_height_and_a_crown_width_within_the_models_range() {
        let models = [(18., 6.)];
        // 24 m tall: size 24/18; the model's width there is 8 m. A crown of 4 m radius (8 m) is the model's own.
        let (_, size, width, _) = choose(&tree(10., 20., 24., 4., Kind::Conifer), &models);
        assert!((size - 24. / 18.).abs() < 1e-12);
        assert!((width - 1.).abs() <= WIDTH_JITTER + 1e-12);
        // A thin crown and a wide one are held to the range, less or plus the jitter.
        let (.., thin, _) = choose(&tree(10., 20., 24., 0.5, Kind::Conifer), &models);
        let (.., wide, _) = choose(&tree(10., 20., 24., 40., Kind::Conifer), &models);
        assert!(
            thin >= WIDTH_RANGE.0 * (1. - WIDTH_JITTER) - 1e-12 && thin <= WIDTH_RANGE.0 * (1. + WIDTH_JITTER) + 1e-12
        );
        assert!(
            wide >= WIDTH_RANGE.1 * (1. - WIDTH_JITTER) - 1e-12 && wide <= WIDTH_RANGE.1 * (1. + WIDTH_JITTER) + 1e-12
        );
    }

    #[test]
    fn the_variant_and_turn_come_from_the_position_alone_and_cover_the_models() {
        let models = [(10., 4.), (12., 5.), (14., 6.)];
        let at = |e: f64, n: f64| choose(&tree(e, n, 15., 3., Kind::Conifer), &models);
        assert_eq!(at(5., 6.), at(5., 6.));
        let mut seen = [0; 3];
        for i in 0..300 {
            let (v, _, _, angle) = at(f64::from(i) * 3.7, f64::from(i % 17) * 5.3);
            seen[v] += 1;
            assert!((0. ..std::f64::consts::TAU).contains(&angle));
        }
        assert!(seen.iter().all(|&n| n > 50), "{seen:?}");
    }

    #[test]
    fn a_model_that_reaches_into_the_clear_zone_is_drawn_as_cards() {
        let mut p = shared::prototype_cards(&[quad(1.)], 6., 18., 1.).unwrap();
        p.parts = vec![shared::ModelPart {
            texture: (1, 1, vec![0; 4]),
            positions: vec![[1., 0.5, 0.]],
            normals: vec![[0., 1., 0.]],
            uvs: vec![[0., 0.]],
            indices: Vec::new(),
        }];
        // A quarter turn takes the unit mesh's east to south (the first card lies along (cos, -sin)).
        let stands =
            Placed { model: "m", position: [10., 20., 100.], size: 2., width: 1., angle: std::f64::consts::FRAC_PI_2 };
        let [e, n, z] = vertices(&stands, &p)[0];
        let across = 2. * p.width;
        assert!((e - 10.).abs() < 1e-9 && (n - (20. - across)).abs() < 1e-9, "{e} {n}");
        assert!((z - (100. + 2. * p.height * 0.5)).abs() < 1e-9);
        let mut models = Models {
            entries: Vec::new(),
            prototypes: HashMap::new(),
            fills: HashMap::new(),
            species: None,
            hedges: None,
        };
        models.add(Kind::Broadleaf, "m/broadleaf", p);
        let trees = [tree(1., 1., 9., 2., Kind::Broadleaf)];
        let model = |blocked: bool| {
            models.place(&trees, &|_, _| Some(100.), &|_, _| true, &|_| blocked, &|_| false)[0].model.to_string()
        };
        assert!(model(false).ends_with("m/broadleaf") || model(false).ends_with("!dark"));
        assert!(model(true).ends_with("~cards"));
    }

    #[test]
    fn a_trunk_of_long_edges_is_coarse_at_size() {
        let part = |x: f32| shared::ModelPart {
            texture: (2, 2, vec![0; 16]),
            positions: vec![[0., 0., 0.], [x, 0., 0.], [0., x, 0.]],
            normals: vec![[0., 1., 0.]; 3],
            uvs: vec![[0., 0.]; 3],
            indices: vec![0, 1, 2],
        };
        let mut p = shared::prototype_cards(&[quad(1.)], 6., 18., 1.).unwrap();
        assert_eq!(trunk_edge(&p), 0.);
        (p.width, p.height) = (2., 4.);
        p.parts = vec![part(0.5)];
        // Edges of 1 m (x), 2 m (y) and the hypotenuse over both: the median is the 2 m one.
        assert!((trunk_edge(&p) - 2.).abs() < 1e-6, "{}", trunk_edge(&p));
    }

    #[test]
    fn placing_takes_the_models_by_kind_and_the_height_from_the_ground_closure() {
        let models = synthetic();
        let trees = [
            tree(0., 0., 18., 3., Kind::Conifer),
            tree(1., 1., 9., 2., Kind::Broadleaf),
            tree(2., 2., 9., 2., Kind::Broadleaf),
        ];
        let placed = models.place(&trees, &|e, _| (e < 1.5).then_some(100. + e), &|_, _| true, &|_| false, &|_| false);
        assert_eq!(placed.len(), 2);
        assert_eq!((placed[0].model, placed[0].position[2], placed[0].size), ("synthetic/conifer", 100., 1.));
        assert_eq!((placed[1].model, placed[1].position[2], placed[1].size), ("synthetic/broadleaf", 101., 0.5));
        assert!(models.prototype("synthetic/conifer").unwrap().cards_only());
    }

    #[test]
    fn a_primitive_splits_into_meshes_of_at_most_65535_vertices_keeping_every_triangle() {
        // 30 000 disjoint triangles: 90 000 vertices.
        let n = 30_000u32;
        let p = Primitive {
            positions: (0..n * 3).map(|i| [i as f32, 0., 0.]).collect(),
            normals: vec![[0., 1., 0.]; (n * 3) as usize],
            uvs: vec![[0.; 2]; (n * 3) as usize],
            indices: (0..n * 3).collect(),
            material: 0,
        };
        let parts = chunks(&p);
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().all(|c| c.positions.len() <= CHUNK));
        assert_eq!(parts.iter().map(|c| c.indices.len() / 3).sum::<usize>(), n as usize);
        // A triangle keeps its vertices: the last triangle's first corner is vertex 89 997 of the source.
        let last = parts.last().unwrap();
        let first = last.indices[last.indices.len() - 3] as usize;
        assert_eq!(last.positions[first][0], (n * 3 - 3) as f32);
    }

    #[test]
    fn placements_read_from_the_trees_command_json() {
        let text = r#"{"crs":"EPSG:3812","trees":[{"e":1.5,"n":2.5,"ground_z":3.0,"height":20.0,"crown_radius":2.5,"kind":"conifer"}]}"#;
        let t = read_placements(text).unwrap();
        assert_eq!((t.len(), t[0].e, t[0].kind), (1, 1.5, Kind::Conifer));
        assert!(read_placements(r#"{"trees":[{"kind":"palm"}]}"#).is_err());
    }
}
