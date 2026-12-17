//! Real trees for a stage: the LiDAR placements (`trees`) drawn as crossed cards baked from CC0 Poly Haven models
//! (`gltf`) through the writer's shared tree path (`rbr_btb_writer::trees`). The models' meshes are millions of triangles:
//! the cards are baked from them ([`prototype_cards`]) and within the model range a light near model drawn instead
//! (`treemodel`: thinned trunk, foliage as textured quads); both are slow to make and cached on disk.
//!
//! A conifer is one of `fir_tree_01`'s three trees, a broadleaf is `tree_small_02`. Which one, its turn and a little
//! width come from a hash of the placement's position; its height is the LiDAR's and its width the crown's, held within
//! [`WIDTH_RANGE`] of the model's own.
use crate::crown;
use crate::treemodel;
use crate::trees::{Cover, Kind, Source, TreePlacement};
use rbr_btb_writer::gltf::{Gltf, Material, Primitive, ScenePrimitive};
use rbr_btb_writer::trees::{self as shared, Placed, Prototype, SourcePart};
use rbr_image::Image;
use rbr_stage_edits::{Overgrown, Trim};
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
/// hedges (model, tag of [`shag`]) and the trimmed ones. `--tree-set` swaps its named classes.
#[derive(Clone)]
pub struct ShrubSet {
    plain: Vec<String>,
    bracken: Vec<String>,
    shag: Vec<(String, String)>,
    /// The shaggy hedge looks' weights, tag first (a tree-set manifest may reweight them).
    pub shag_weights: Vec<(String, u64)>,
    neat: Vec<String>,
    /// Low green understorey (ferns): the other share of the low fill beside the brown `bracken` ones.
    fern: Vec<String>,
    /// Ground-cover looks named outright (tree-set `bramble`/`scrub` roles): prototype names (`key` or `key#tag`);
    /// empty keeps the shag-tag mapping (bramble the bare/brown ones, scrub the olive/yellow ones).
    pub cover_bramble: Vec<String>,
    pub cover_scrub: Vec<String>,
    /// The grade of the `key` shrub in `tag`.
    grade: fn(&str, &str) -> [f32; 3],
}

fn polyhaven_shrubs() -> ShrubSet {
    let plain = SHRUBS.iter().map(|s| s.to_string()).collect();
    ShrubSet {
        plain,
        bracken: [SHRUBS[0], SHRUBS[2]].iter().map(|s| s.to_string()).collect(),
        shag: [
            (SHRUBS[0], "shag"),
            (SHRUBS[1], "shag"),
            (SHRUBS[3], "shag"),
            (SHRUBS[1], "shagyellow"),
            (SHRUBS[2], "shagbrown"),
            (SHRUBS[0], "shagbare"),
            (SHRUBS[3], "shagbare"),
        ]
        .iter()
        .map(|(k, t)| (k.to_string(), t.to_string()))
        .collect(),
        shag_weights: SHAG_WEIGHTS.iter().map(|(t, w)| (t.to_string(), *w)).collect(),
        neat: [SHRUBS[0], SHRUBS[1], SHRUBS[3]].iter().map(|s| s.to_string()).collect(),
        fern: Vec::new(),
        cover_bramble: Vec::new(),
        cover_scrub: Vec::new(),
        grade: |_, tag| match tag {
            "bracken" => GRADE_BRACKEN,
            "neat" => GRADE_NEAT,
            _ => GRADE_SHRUB,
        },
    }
}

/// The base shrubs' grade for November under cloud: [`GRADE_SHRUB`] at 0.4: at 1 and 0.6 the plain bushes read pale and
/// pink-speckled on banks (the renderer lifts a dark atlas); bracken and trimmed hedges keep their own.
fn dark_grade(_: &str, tag: &str) -> [f32; 3] {
    match tag {
        "bracken" => GRADE_BRACKEN,
        "neat" => GRADE_NEAT,
        _ => GRADE_SHRUB.map(|g| g * 0.7),
    }
}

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
/// A closed wood's broadleaf in the first row by the road ([`FIRST_ROW`]), this tall (m) or more, is drawn this much wider
/// again: the LiDAR's crown regions tile the canopy up to the lane's edge and leave the lane itself open to the sky,
/// where the onboard's forest lanes run under a closed roof (Theux 0.9-1.4 km, 2.0-2.2 km).
const TUNNEL_GAIN: f64 = 1.35;
const TUNNEL_FROM: f64 = 12.;
/// A filler broadleaf's crown gain: the woods' canopy closes over the slopes.
const FILL_CROWN_GAIN: f64 = 1.3;
/// A tall broadleaf (m) is a mature stand's: a bare bole to about half its height ([`TALL_START`]) in the video, so it takes
/// a model whose own crown starts at [`TALL_BASE`] of its height or more (the broad jacaranda's starts at 0.2).
pub const TALL_BROADLEAF: f64 = 20.;
/// A filler broadleaf under the woods' canopy is a stand's from this height (m): the video's beech stands are straight grey
/// stems with small high crowns from about 15 m, where a forked low-crowned model reads as a hedgerow tree.
pub const TALL_FILL: f64 = 14.;
/// Whether `t` is tall enough to be a stand's stem ([`TALL_BROADLEAF`], [`TALL_FILL`] for a filler); a lone field giant
/// ([`crate::solitary`]) is an oak on a short bole however tall.
fn is_tall(t: &TreePlacement) -> bool {
    t.kind == Kind::Broadleaf
        && t.source != crate::trees::Source::Solitary
        && t.height >= if t.fill { TALL_FILL } else { TALL_BROADLEAF }
}
const TALL_BASE: f64 = 0.4;
const TALL_START: f64 = 0.5;
/// The widest a long-bole model ([`TALL_BASE`]) is drawn against its own proportions: the width scales its trunk and its
/// lean with the crown, and a forest photo scan widened 1.9-2.2 times to a broad LiDAR crown stood as thick grey trunks
/// leaning over the lane (Theux s3076 right: birch 2.2, ash 1.9), where the video has straight slim stems.
const STEM_WIDTH: f64 = 1.3;
/// The widest a long-bole model is drawn across against its own size at 1 (size times width; its height is the LiDAR's):
/// its own lean grows with it. The forest photo models' tops stand 1.6-3.5 m off their foot at 26-34 m, and a 40 m LiDAR
/// crown drew the forest ash 1.9 times across, its top 5-6 m out over the lane (Theux s3076-3110, conifers re-kinded
/// broadleaf).
const TALL_SPREAD: f64 = 1.3;
/// A near model whose trunk triangles' median edge at the tree's size is over this (m) is drawn as cards: the trunk's
/// triangle count does not grow with the tree, so its limbs read as flat slabs.
pub const COARSE_EDGE: f64 = 0.5;
/// Tree-set prototypes whose bark-textured trunk keeps its near model past [`COARSE_EDGE`], with the trunk edge (m)
/// it still reads to: the petiolate oak's trunk clusters to 0.68 m edges at size 1, so its tall trees drew holey
/// close-up cards; its bark texture carries coarser limbs. A flat (untextured) trunk still cards at [`COARSE_EDGE`].
const COARSE_TEXTURING: [(&str, f64); 1] = [("ts:petiolate_oak_tree:scene", 1.5)];
/// Trees this tall (m) take the broadest model (but for one in [`BIG_OTHER`]): a field oak is not a sapling model.
pub const BIG_TREE: f64 = 9.;
const BIG_OTHER: u64 = 5;
/// The forest edge (trees within `EDGE_REACH` of the road drawn as cards): the crowns tile the canopy, so the edge read as one
/// curtain. Each card is narrowed by a share in `EDGE_WIDTH` (its own, from its position) so sky and dark show between
/// crowns, and `EDGE_THIN` of the understorey fill there is left out, so trunks show under the crowns.
pub const EDGE_REACH: f64 = 16.;
/// The first row by the road: trees within this of the road's line (the paved edge plus about 12 m) take no `"row": "back"`
/// tree-set entries (our generated species models stand behind the photoscanned ones).
pub const FIRST_ROW: f64 = EDGE_REACH;
/// Within this of the road a wood stand takes the open ground's leaf states (full / half / bare 4 / 3 / 2; in the first
/// row a tall tree never bare): a giant bare tree beside the road reads as dead timber (s 6100, 11882); deeper in the woods
/// keep 4 / 2 / 4.
pub const ROADSIDE_OPEN: f64 = 30.;
/// Beyond this (m) of the road a broadleaf is a crossed card seen across a slope: its crown starts at [`DISTANT_START`] of its
/// height and spreads [`DISTANT_GAIN`] wider, so the crowns tile a canopy instead of standing as pale flat caps on bare poles.
pub const DISTANT_REACH: f64 = 32.;
const DISTANT_START: f64 = 0.08;
const DISTANT_GAIN: f64 = 1.25;
/// The distant canopy's twin leans ochre: the video's far woods are brown-orange, the haze's grey-blue lifts a neutral one to cream.
const DISTANT_WARM: [f32; 3] = [1.05, 1., 0.88];

/// How far from the road a tree stands, for the manifest's rows and leaf states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    /// Beyond [`DISTANT_REACH`]: always cards, a slope's canopy.
    Distant,
    /// Beyond [`ROADSIDE_OPEN`].
    Far,
    /// Within [`ROADSIDE_OPEN`].
    Roadside,
    /// Within [`FIRST_ROW`].
    First,
}
pub const EDGE_WIDTH: (f64, f64) = (0.62, 1.);
pub const EDGE_THIN: f64 = 0.1;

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
/// How trees are drawn by distance with `--near-mesh` (every distance below is metres): a tree whose trunk stands within
/// [`ROADSIDE_BAND`] of the paved edge is its whole mesh to [`MESH_FULL`], a reduced mesh to [`MESH_REDUCED`] and two crossed
/// cards beyond; every other tree is two crossed cards at every distance. From [`MESH_PACKED`] every tree's cards come from
/// one packed atlas, one object a tile (`Bands::packed`). Without the flag the writer's own range stands.
/// The reduced meshes end before the packed cards start: a packed tile starts its padding (up to ~180 m) early, so a reduced
/// mesh to 300 m was drawn under the packed cards from about 300 to 450 m (the renderer's 1.5x): in the woods at s 7100-7300
/// that doubled foliage cost 2.9 ms of the scene's 14.1 (GPU, the user's drive replayed), with no visible difference at 200.
pub const ROADSIDE_BAND: f64 = 40.;
pub const MESH_FULL: f64 = 100.;
pub const MESH_REDUCED: f64 = 200.;
pub const MESH_PACKED: f64 = 300.;
/// Screened trees ([`Models::screen`]): a near-band tree whose crown stays over [`FRONT_ROW`] m from the paved edge with
/// [`SCREENS`] or more crowns of [`SCREEN_RADIUS`] m or wider between its trunk and the road is drawn as its reduced mesh from
/// the first metre: the road sees it only through the front rows, and it never swaps meshes in view. The whole meshes were
/// 9-10 ms of a 25 ms GPU frame in Chevron's woods (3440x1440 Ultra, s 8400-13000, hidden against shown). Measured by the
/// trunk (8 m) a screened crown hung over the road at the driver's eye with the reduced mesh's grown leaf quads (s 8400).
pub const FRONT_ROW: f64 = 15.;
pub const SCREENS: usize = 2;
pub const SCREEN_RADIUS: f64 = 1.;
const INNER_KEY: &str = "~inner";
/// A meshed broadleaf placed under [`SMALL_TREE`] m is drawn as its cards from 0 m, all [`shared::CARDS`] views
/// ([`starred`]): its mesh costs a big tree's triangles for a small share of the screen, and its card has the most texels a
/// metre (768 over 8 m: 96, as fine as 3440 x 1440 shows at 20 m). Its cards never swap in view.
const STAR_KEY: &str = "~star";
pub const SMALL_TREE: f64 = 8.;
/// The distances as the writer takes them.
pub const MESH_BANDS: shared::Bands = shared::Bands { full: MESH_FULL, reduced: MESH_REDUCED, packed: MESH_PACKED };
/// Vertices in a part: indices are 16 bits.
const CHUNK: usize = 65_535;
/// Bump when the bake's inputs change in a way the key does not see (the shared bake's constants are in it).
const BAKE_VERSION: u32 = 4;
/// Bump when the near model's method changes (its constants are in the key).
const NEAR_VERSION: u32 = 2;
/// The detailed near model's version (`--near-detail`): its own key, the default path's cache untouched.
const NEAR_DETAIL_VERSION: u32 = 3;
/// The mesh near model's version (`--near-mesh`): its own key, the other paths' caches untouched.
const NEAR_MESH_VERSION: u32 = 7;
/// The cards are baked finer than the shared default and shaded by `relief` ([`shared::CardStyle`]).
pub const CARD_STYLE: shared::CardStyle = shared::CardStyle { view: 512, relief: true, tall: 768 };
/// The textures are photographs: no brightening, as for the writer's gain of 0.3.
const BRIGHTNESS: f32 = 1.;

/// The renderer's light over the video's exposure: the gains below were matched to the video's colours, whose camera exposes for the
/// sky and leaves the woods near black. Under our lighting a converted stage of the same country (AC Crequy 2025, heavy cloud) has
/// its foliage at value 0.34 and saturation 0.26 where the video-matched gains gave 0.16 and 0.50: every gain is times [`LIGHT`],
/// its colour (each channel's offset from their mean) times [`LEAF_SAT`], so the hues stay.
const LIGHT: f32 = 3.4;
const LEAF_SAT: f32 = 0.45;

const fn lit(g: [f32; 3]) -> [f32; 3] {
    let m = (g[0] + g[1] + g[2]) / 3.;
    [LIGHT * (m + (g[0] - m) * LEAF_SAT), LIGHT * (m + (g[1] - m) * LEAF_SAT), LIGHT * (m + (g[2] - m) * LEAF_SAT)]
}

/// The cards' colour per kind, a gain on each channel of the baked atlas (before [`lit`]): the models are photographed in full
/// light and summer leaf, Chevron's stage runs in November under cloud (the organiser's video: spruce near black-green,
/// broadleaf dull olive to brown).
pub const GRADE_CONIFER: [f32; 3] = lit([0.14, 0.17, 0.115]);
pub const GRADE_BROADLEAF: [f32; 3] = lit([0.24, 0.22, 0.11]);
pub const GRADE_SHRUB: [f32; 3] = lit([0.11, 0.13, 0.085]);
/// Trimmed village hedges: darker and warmer than the shrub grade: at that gain the boxes render pale teal-grey (the dark atlas is lifted by the renderer), the video's are dark olive.
pub const GRADE_NEAT: [f32; 3] = lit([0.12, 0.12, 0.06]);
/// The chroma a painted trimmed hedge's card box keeps and the gain on its texels ([`crate::hedgeleaf`]'s colours are the
/// meshes', the cards light darker): the same colours on cards drew a box of one bright green, saturation 0.44-0.57 and
/// luma 37-64 against the hedge meshes' 0.31 and 77, the conifer crowns' 0.30 (Chevron 1.46 and 4.9 km).
const NEAT_CARD: (f32, f32) = (0.42, 1.35);
/// Brown bracken and bramble litter of a wood's floor in November (the understorey shrubs lower than [`BRACKEN_BELOW`]).
pub const GRADE_BRACKEN: [f32; 3] = lit([0.1, 0.095, 0.058]);
pub const BRACKEN_BELOW: f64 = 1.5;
/// The most a plain shrub model is drawn over its own height ([`Models::place_rows`]).
const PLAIN_STRETCH: f64 = 1.6;
/// Trees with at least this many neighbours (`stand_density`) stand in a wood: the tall narrow forms.
pub(crate) const WOOD_NEIGHBOURS: usize = 6;
/// A tree with at least this many trees in the 5 x 5 cells of 30 m about it (about 125 a hectare) stands in a closed wood,
/// the tree set's `"wood": true` entries: the video's big woods hold gold crowns (P22 315-670), wood strips and edges
/// along the fields are dull (s 1250-1341: 120-260; a farm's group 30-40).
pub(crate) const CLOSED_WOOD: usize = 280;
/// The shrub models drawn again in [`GRADE_BRACKEN`], and the share of low understorey shrubs (out of 4) that use them
/// (3 of 4 read as an orange mass under the spruce, km 7.4-8.0, where the video's verge is green and grey).
const BRACKEN_SHARE: u64 = 1;
/// The tags' weights of the shaggy hedge atlases: a hedge's colour is its 12 m stretch's, mostly. November's roadside bushes
/// are mostly bare twigs with a few russet or olive leaves left, so the bare look carries most of the weight.
const SHAG_WEIGHTS: [(&str, u64); 4] = [("shag", 4), ("shagbrown", 2), ("shagyellow", 1), ("shagbare", 6)];
/// A trimmed hedge (within [`NEAT_REACH`] m of a building) is cut level: its height runs smoothly between these along the
/// hedge (noise over [`NEAT_RUN`] m), never over its returns' own (the video's village hedges are 1.2-1.5 m; each shrub's own
/// LiDAR height gave stepped tops and 2-3 m walls in front of the houses, sweep of 2026-11-27 at s 7000 and 13000).
const NEAT_HEIGHT: (f64, f64) = (1.2, 1.7);
const NEAT_RUN: f64 = 25.;
/// A trimmed stub of this many shrubs or fewer is dropped ([`Models::hedge_rows`]).
const NEAT_STUB_MIN: usize = 2;
/// A trimmed hedge's boxes are drawn this much wider than their shrub's crown.
const NEAT_WIDEN: f64 = 1.4;
/// A trimmed hedge keeps one species over a cell of this many metres.
const NEAT_CELL: f64 = 24.;
/// Only hedges this close to a house are trimmed (25 m boxed the roadside hedges on the banks at s 13000, sweep 4: the
/// video has shaggy shrubs there; the trimmed ones at s 7000 stand within 10 m).
pub const NEAT_REACH: f64 = 12.;

/// The extra gain of a tree inside a stand (fill trees, and those with [`SHADED_NEIGHBOURS`] trees or more within about
/// 30 m): under a closed canopy the video's forest is near black-green where the open edge is lit.
pub const SHADE: [f32; 3] = [0.85, 0.85, 0.84];
/// The gain of a bare Winter crown (twigs and bark only): neutral, near the broadleaf gain's value.
pub const GRADE_BARE_TREE: [f32; 3] = lit([0.25, 0.23, 0.19]);
/// A conifer this tall (m) is mature: it takes the broadest tree-set family (an open broad tree, not a
/// plantation column). Shorter ones keep the narrow nursery spruces (young plantations read right).
pub const MATURE_CONIFER: f64 = 12.;
/// The share of fill conifers a tree-set build draws as broadleaves.
pub const FILL_CONIFER_BROAD: f64 = 0.6;
/// A tree among at least `.0` detected crowns (3 x 3 cells of 10 m), at least `.1` of them conifers, stands in a spruce
/// plantation: its conifers stay conifers, fill or not (P16 7500-8000: 465 fill conifers, 245 among 80 % detected
/// conifers, drew as lime broadleaves where the video has near-black walls).
const SPRUCE_STAND: (usize, f64) = (4, 0.7);
/// A survey conifer is one only in a conifer stand: `.0` or more detected (not fill) conifer crowns in its 3 x 3 cells of
/// 10 m, at least `.1` of the detected crowns there. Elsewhere (lone trees, rows by the road, hedge lines, broadleaf
/// woods) the leaf-off ground share calls tall narrow broadleaves conifers: of the 51 the section designers re-kinded by
/// hand (Chevron 5.5-5.9 and 7.0-7.1 km, Theux 5.6-6.0 km) 45 turn; of 40 trees checked in spruce stands on the video and
/// Street View (Theux 2.65-2.8 km left, Chevron 14.3-14.4 km) 38 stay.
pub const CONIFER_STAND: (usize, f64) = (3, 0.5);
/// A conifer this tall (m) among woods neighbours is a spruce stand's, the dark wall of the video: it keeps its conifer draw.
pub const WALL_CONIFER: f64 = 15.;
/// Where a stand's conifer crown starts, as a share of its height: dark to the ground, no bare trunk or roots standing.
const WALL_START: f64 = 0.02;
/// The share of the other conifer placements drawn as broadleaves (the video's mixed woods and lines have fewer spruce than
/// the LiDAR's leaf-off ground share says).
pub const OPEN_CONIFER_BROAD: f64 = 0.2;
/// A conifer with fewer than 3 conifers in its 3x3 10 m cells (itself included) is drawn as a broadleaf: a hedgerow or
/// lane spruce among broadleaves. A clump of 3+ keeps its needles (the video's field clumps are 3-6 spruces).
pub const CONIFER_GROUP: usize = 3;
/// A tree-set conifer's crown radius is at least this share of its height (a Norway spruce is 0.25-0.4 as wide as tall).
pub const CONIFER_ASPECT: f64 = 0.2;
/// The tree-set conifers' width range, in multiples of the model's own: wider than [`WIDTH_RANGE`], so a narrow column model
/// can fill the crown it stands for.
const TS_CONIFER_WIDTH: (f64, f64) = (0.7, 2.6);
/// An open broadleaf placement (not fill, outside a wood) is a poplar's where its crown is this slender or slimmer
/// (crown radius over height): the Lombardy and black poplar columns along the fields.
pub const POPLAR_ASPECT: f64 = 0.22;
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
    Tint { name: "bare", gain: lit([0.238, 0.1982, 0.119]), bark: 0.25, keep: 0.07, twigs: 1., weight: 8 },
];

/// The bark's (and twigs') hue as multiples of its luminance: warm, low in blue, since the renderer's overcast in-scatter
/// adds blue (crown B/G +0.11-0.14 over the video) and the grey bark (1.05/0.95/0.85) read lilac in the bare crowns of
/// compare-12; 1.1/0.95/0.7 read tan (piece km 11.2-12.1), this sits between.
const BARK_HUE: [f32; 3] = [1.08, 0.95, 0.75];

/// Share of a crown's bark texels (a view's, above its lowest leaf) that start a system of twigs at a `twigs` of 1.
const TWIG_SEEDS: f32 = 0.05;
/// A twig's first length as a share of a view's side, each fork's as a share of its parent's, and the forks in a system.
const TWIG_FIRST: f32 = 0.11;
const TWIG_TAPER: f32 = 0.72;
const TWIG_DEPTH: u32 = 5;
/// A twig's colour in the photo's own terms: `bark` times it is the grey brown the card shows.
const TWIG_RAW: [u8; 3] = [96, 86, 76];

/// Whether the texel at `(x, y)` of a texture stays: the same hash always gives the same blobs (3 texels across), in tufts
/// (12 texels across) that are fuller or barer than the rest, so a half-leafed crown keeps leaves in clusters.
fn kept(x: usize, y: usize, keep: f32) -> bool {
    let unit = |h: u64| ((h >> 20) & 0xFFFF) as f32 / 65_536.;
    // Leaves cluster: a share of the 14-texel tufts holds them (dense inside), the rest of the crown is bare twigs, so a
    // thinned crown reads as branches with clustered leaves, not specks.
    let tufts = (keep * 3.).min(1.);
    let tuft = unit(hash((x / 14) as f64 + 0.5, (y / 14) as f64 + 0.5));
    let inside = (keep / tufts) * (0.6 + 0.8 * unit(hash((x / 14) as f64 + 0.25, (y / 14) as f64 + 0.75)));
    tuft < tufts && unit(hash((x / 3) as f64, (y / 3) as f64)) < inside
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
            // The first two forks are wide enough to survive the mips at crown distance (a 1-texel twig vanished: leaf specks in the air).
            for (qx, qy) in (0..3 - depth.min(2) as usize).map(|k| (px + k, py)) {
                if (x0..x1).contains(&qx) && near[qy * w + qx] {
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
pub fn crowned(p: Prototype, fine: bool) -> Prototype {
    crowned_lit(p, fine, CROWN_LIGHT)
}

/// A conifer's light: a dark interior and lit needle tips (the video's spruce walls), deeper than a broadleaf's.
const CONIFER_LIGHT: (f32, f32, f32) = (1.3, 0.65, 0.7);

/// [`crowned`] with the crown's `light` (top, bottom, inner).
fn crowned_lit(mut p: Prototype, fine: bool, light: (f32, f32, f32)) -> Prototype {
    let w = p.atlas.0 as usize;
    if fine {
        crown::finer(&mut p.atlas.2, w, FINER);
    }
    crown::shade(&mut p.atlas.2, w, light.0, light.1, light.2);
    p
}

/// `p` in a [`Tint`].
pub fn tinted(p: Prototype, tint: &Tint) -> Prototype {
    let mut p = thinned(p, tint.keep, tint.twigs);
    let w = p.atlas.0;
    let textures = std::iter::once(&mut p.atlas)
        .chain(p.parts.iter_mut().chain(p.lod.reduced.iter_mut()).map(|part| &mut part.texture));
    for (_, _, rgba) in textures {
        for texel in rgba.chunks_exact_mut(4) {
            let leaf = texel[1] >= texel[0];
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

/// `p` with a leaf-off crown's leaves and twigs: `twigs` grown on its cards, `keep` of the leaves left, in clumps. The
/// cards thin by texel (tufts), the near and reduced meshes by triangle ([`cull_clumps`]): thinning a leaf quad's own
/// picture left leaf specks floating in the air.
pub fn thinned(mut p: Prototype, keep: f32, twigs: f32) -> Prototype {
    let (w, h, _) = p.atlas;
    if twigs > 0. && h >= 64 && w % h == 0 {
        grow_twigs(&mut p.atlas.2, w as usize, h as usize, twigs);
    }
    if keep >= 1. {
        return p;
    }
    for part in p.parts.iter_mut().chain(p.lod.reduced.iter_mut()) {
        let texels = part.texture.2.chunks_exact(4);
        let leaves = texels.clone().filter(|t| t[3] != 0 && leafy(t)).count();
        let opaque = texels.clone().filter(|t| t[3] != 0).count();
        if texels.clone().any(|t| t[3] == 0) && leaves * 2 > opaque {
            cull_clumps(part, keep);
        }
    }
    let w = w as usize;
    if p.atlas.2.chunks_exact(4).any(|t| t[3] == 0) {
        for (i, texel) in p.atlas.2.chunks_exact_mut(4).enumerate() {
            if leafy(texel) && texel[3] != 0 && !kept(i % w, i / w, keep) {
                texel[3] = 0;
            }
        }
    }
    p
}

/// A bare scan's card is a solid silhouette of its branches (a crown seen from afar reads as a dark wall, pale beige under the
/// bare grade and the haze): where a view's covered texels fill over [`AIRY_FILL`] of their bounding box, the crown above the
/// trunk's lower [`AIRY_TRUNK`] keeps `keep` of its texels in tufts ([`kept`]) and the middle column (trunk and limbs) stays.
fn airy(rgba: &mut [u8], w: usize, view: usize, keep: f32) {
    if view == 0 || !w.is_multiple_of(view) {
        return;
    }
    for v in 0..w / view {
        let x0 = v * view;
        let covered: Vec<(usize, usize)> = (0..view)
            .flat_map(|y| (0..view).map(move |x| (x, y)))
            .filter(|&(x, y)| rgba[(y * w + x0 + x) * 4 + 3] != 0)
            .collect();
        let (Some(lo_x), Some(hi_x), Some(lo_y), Some(hi_y)) = (
            covered.iter().map(|c| c.0).min(),
            covered.iter().map(|c| c.0).max(),
            covered.iter().map(|c| c.1).min(),
            covered.iter().map(|c| c.1).max(),
        ) else {
            continue;
        };
        let area = ((hi_x - lo_x + 1) * (hi_y - lo_y + 1)) as f32;
        if covered.len() as f32 / area < AIRY_FILL {
            continue;
        }
        let (middle, trunk) = ((lo_x + hi_x) as f32 / 2., hi_y as f32 - AIRY_TRUNK * (hi_y - lo_y) as f32);
        for (x, y) in covered {
            let on_trunk = (x as f32 - middle).abs() < AIRY_CORE * view as f32 || y as f32 >= trunk;
            if !on_trunk && !kept(x0 + x, y, keep) {
                rgba[(y * w + x0 + x) * 4 + 3] = 0;
            }
        }
    }
}
const AIRY_FILL: f32 = 0.45;
const AIRY_TRUNK: f32 = 0.3;
const AIRY_CORE: f32 = 0.025;
/// The share of a solid bare card's crown texels that stay ([`airy`]).
const AIRY_KEEP: f32 = 0.4;

/// A cut-out texel is a leaf, not bark: green, or saturated (an autumn leaf's orange; bark is grey brown).
pub(crate) fn leafy(t: &[u8]) -> bool {
    let (max, min) = (t[0].max(t[1]).max(t[2]), t[0].min(t[1]).min(t[2]));
    t[1] >= t[0] || f32::from(max - min) > 0.4 * f32::from(max)
}

/// Open broadleaves lower than this (m) are small crowns: hedgerow trees and bushes, mostly bare in November.
const SMALL_CROWN: f64 = 8.;
/// The leaves a tree-set half-leafed and bare entry keep, and the twigs the cards grow ([`thinned`]): the scans' own leaves
/// hung in the air as specks around thin branches.
const TS_HALF_KEEP: f32 = 0.55;
const TS_BARE_KEEP: f32 = 0.12;
/// A bare crown's twig haze density against a half-leafed one's 0.6: November's bare crowns read as dense fine twigs.
const BARE_TWIGS: f32 = 1.5;
/// A near crown's twigs: more of them, finer (the reduced model keeps its own, from further).
const NEAR_TWIGS: f32 = 1.2;
const NEAR_THICK: f32 = 0.7;
/// A reduced (mid-distance) crown's twigs: wide ribbons read straight and spiky at 10-30 m, so more and finer than 0.4 x 3.
const REDUCED_TWIGS: f32 = 0.8;
const REDUCED_THICK: f32 = 2.0;
/// The twig haze's triangles, at most, near and reduced: uncapped a bare crown's haze was 12-17 k near and 7-16 k reduced,
/// more than its trunk and leaves (full Theux, task 8); 10 k near reads the same at 10 m, 3-6 k as fewer, coarser sticks.
const NEAR_HAZE: usize = 10000;
const REDUCED_HAZE: usize = 400;
/// ... in a tone a little above the near crown's (a pale one read as a snag at 25 m).
const REDUCED_TWIG_TONE: [u8; 3] = [40, 36, 32];
/// ... and their colour, after the grade: lit as a flank, at 52/47/42 they rendered a pale grey-lilac mesh where the video's
/// twig mass is dark grey-brown (s 10734).
const NEAR_TWIG_TONE: [u8; 3] = [28, 25, 22];

/// Cell (unit-mesh space) a leaf triangle's clump is by: about a metre on a 8 m crown.
const CLUMP: f32 = 0.25;

/// Drops the cut-out `part`'s triangles outside the clumps that hold the share `keep` of them: a share (3 x `keep`) of the
/// [`CLUMP`] cells keeps its triangles at random (denser inside), so the leaves that stay hang together on their branches.
fn cull_clumps(part: &mut shared::ModelPart, keep: f32) {
    let unit = |h: u64| ((h >> 20) & 0xFFFF) as f32 / 65_536.;
    let cells = (keep * 3.).min(1.);
    let inside = keep / cells;
    let at = |i: u16| part.positions[usize::from(i)];
    let kept_triangle = |t: &[u16]| {
        let c = [0, 1, 2].map(|k| (at(t[0])[k] + at(t[1])[k] + at(t[2])[k]) / 3.);
        let cell = [(c[0] / CLUMP).floor(), (c[1] / CLUMP).floor(), (c[2] / CLUMP).floor()];
        let h = hash(f64::from(cell[0]) * 7. + f64::from(cell[2]) * 131., f64::from(cell[1]) + 0.37);
        let own = hash(f64::from(c[0]) * 997., f64::from(c[1]) * 331. + f64::from(c[2]));
        unit(h) < cells && unit(own) < inside
    };
    let indices: Vec<u16> = part.indices.chunks_exact(3).filter(|t| kept_triangle(t)).flatten().copied().collect();
    part.indices = indices;
}

/// `atlas` with each colour channel times `gain` (alpha kept).
pub fn graded(mut p: Prototype, gain: [f32; 3]) -> Prototype {
    let textures = std::iter::once(&mut p.atlas)
        .chain(p.parts.iter_mut().chain(p.lod.reduced.iter_mut()).map(|part| &mut part.texture));
    for texel in textures.flat_map(|t| t.2.chunks_exact_mut(4)) {
        (0..3).for_each(|k| texel[k] = (f32::from(texel[k]) * gain[k]).round().min(255.) as u8);
    }
    p
}

/// The gain a bark texel takes of a leaf grade `gain`: its red-green mean, a little less blue. A leaf grade cuts blue hard
/// (olive and yellow leaves), and on bark it left a yellow trunk (poplar, s 9430, 10185).
fn bark_gain(gain: [f32; 3]) -> [f32; 3] {
    let m = (gain[0] + gain[1]) / 2.;
    [m, m, m * BARK_BLUE]
}

/// How much blue a graded bark keeps against its red and green.
const BARK_BLUE: f32 = 0.8;

/// [`graded`] with the bark (the texels that are not [`leafy`]) on [`bark_gain`] instead of the leaf grade.
#[cfg(test)]
pub fn graded_leaves(p: Prototype, gain: [f32; 3]) -> Prototype {
    graded_leaves_bark(p, gain, 1.)
}

/// [`graded_leaves`] with the bark's gain times `bark_scale` (a manifest entry's `"bark"`: white birch boles read grey).
pub fn graded_leaves_bark(mut p: Prototype, gain: [f32; 3], bark_scale: f32) -> Prototype {
    let bark = bark_gain(gain).map(|g| g * bark_scale);
    let textures = std::iter::once(&mut p.atlas)
        .chain(p.parts.iter_mut().chain(p.lod.reduced.iter_mut()).map(|part| &mut part.texture));
    for texel in textures.flat_map(|t| t.2.chunks_exact_mut(4)) {
        let g = if leafy(texel) { gain } else { bark };
        (0..3).for_each(|k| texel[k] = (f32::from(texel[k]) * g[k]).round().min(255.) as u8);
    }
    p
}

/// Pulls every opaque texel's luma toward its texture's mean by `1 - keep` (hue kept): a clipped hedge's leaf photo has
/// pale and dark leaves that, magnified on a wall, read as camouflage tiles.
pub fn flattened(mut p: Prototype, keep: f32) -> Prototype {
    let textures = std::iter::once(&mut p.atlas)
        .chain(p.parts.iter_mut().chain(p.lod.reduced.iter_mut()).map(|part| &mut part.texture));
    for (_, _, rgba) in textures {
        let luma = |t: &[u8]| 0.2126 * f32::from(t[0]) + 0.7152 * f32::from(t[1]) + 0.0722 * f32::from(t[2]);
        let (sum, n) = rgba.chunks_exact(4).filter(|t| t[3] != 0).fold((0., 0.), |(s, n), t| (s + luma(t), n + 1.));
        if n == 0. {
            continue;
        }
        let mean = sum / n;
        for texel in rgba.chunks_exact_mut(4).filter(|t| t[3] != 0) {
            let l = luma(texel).max(1.);
            let f = (mean + (l - mean) * keep) / l;
            (0..3).for_each(|k| texel[k] = (f32::from(texel[k]) * f).round().clamp(0., 255.) as u8);
        }
    }
    p
}

/// Side (texels) of a shrub card's picture: shrubs stand 2-10 m from the camera at the road, a card 2-3 m wide.
pub const SHRUB_VIEW: u32 = 512;
/// A shrub's views are composed this many times as large across, then averaged down.
const SHRUB_SUPERSAMPLE: u32 = 2;
/// Bump when the shrub atlas' method changes.
const SHRUB_VERSION: u32 = 17;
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
/// The tree-set's rows: the same domes and clumps in smaller copies pulled toward the middle, so the showcase
/// bushes' dense views leave transparent margins instead of filling the card edge to edge (a box silhouette).
/// Only the tree-set path uses these.
fn ts_rows(rows: &Rows) -> Vec<(f32, f32, Vec<f32>)> {
    rows.iter().map(|&(lift, _, centres)| (lift, 0.32, centres.iter().map(|c| c * 0.8).collect())).collect()
}
/// The tree-set's bush composition version, in the bush cache stamp: rows and looks are not graded, so a composition
/// change alone would restore the old bake.
const TS_COMPOSE: u32 = 18;
/// A tree-set shrub's colour maps always take its mean `COLOR_0` (glTF's multiplier of the map) times this: the gravel pack's
/// hazel keeps its autumn colour there over a white leaf map (228, 228, 226) and drew a grey-white bush, [99, 102, 87] beside
/// the ivy hedge's [54, 60, 40] (Chevron s12420 R, Theux s9229 R); at 1 it drew [31, 31, 24], at 1.8 [64, 60, 46].
const SHRUB_COLOUR_GAIN: f32 = 1.8;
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
    /// A procedural trimmed hedge ([`hedgeleaf`]): the card's picture is drawn, not composed from the views.
    trimmed: Option<crate::hedgeleaf::Hedge>,
    /// Organic clump ([`organic`]): the most a copy leans (radians) and shifts across the card (share of the half width),
    /// how deep the silhouette's bites go (share of the card) and the share of holes; 0 keeps the dome's clean outline.
    lean: f32,
    spread: f32,
    ragged: f32,
    holes: f32,
}

const BOX: Look = Look {
    jitter: 0.,
    size: 0.,
    gaps: 0.,
    low_gaps: 0.,
    twigs: TWIGS,
    tint: [1.; 3],
    block: false,
    trimmed: None,
    lean: 0.,
    spread: 0.,
    ragged: 0.,
    holes: 0.,
};
/// A fern clump: the hedge box's shape without its bare twigs.
const FERN_LOOK: Look = Look { twigs: 0, ..BOX };
/// The tree-set's fern clump: ragged and gappy like the shaggy hedges (the showcase fern's dense views otherwise bake
/// a flat-topped wall), still without twigs. Only the tree-set path uses it.
const TS_FERN_LOOK: Look = Look { jitter: 0.16, size: 0.3, gaps: 0.15, twigs: 0, ..BOX };
/// The tree-set's bracken litter: the same ragged clump with the hedge's bare twigs. Only the tree-set path uses it.
const TS_BRACKEN_LOOK: Look = Look { twigs: 45, ..TS_FERN_LOOK };

/// The shaggy hedges of November: the look and the colour (gain on each channel, luma kept) of a `#shag*` tag.
fn shag(tag: &str) -> Option<Look> {
    let ragged = Look {
        jitter: 0.16,
        size: 0.3,
        gaps: 0.12,
        twigs: 9,
        lean: SHRUB_LEAN,
        spread: SHRUB_SPREAD,
        ragged: SHRUB_RAGGED,
        holes: SHRUB_HOLES,
        ..BOX
    };
    let (look, tint) = match tag {
        "shag" => (ragged, [1.05, 1.0, 0.78]),
        "shagyellow" => (ragged, [1.2, 1.15, 0.7]),
        "shagbrown" => (ragged, [1.4, 1.0, 0.75]),
        "shagbare" => (Look { gaps: 0.35, low_gaps: 0.55, twigs: 70, holes: 0.12, ..ragged }, [1.1, 1.0, 0.85]),
        "neat" => (Look { twigs: 0, block: true, ..BOX }, [0.8, 0.9, 0.7]),
        _ => {
            let species = crate::hedgeleaf::species(tag)?;
            return Some(Look {
                trimmed: Some(species),
                block: true,
                twigs: 0,
                lean: 0.,
                spread: 0.,
                ragged: 0.,
                holes: 0.,
                ..ragged
            });
        }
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

fn bushy_with(views: &[Vec<[u8; 4]>], gain: [f32; 3], rows: &[(f32, f32, &[f32])], look: &Look) -> Image {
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
                // A shoot leans: the copy turns about its foot and slides across the card.
                let (turn_sin, turn_cos) = (look.lean * (unit(4.) - 0.5) * 2.).sin_cos();
                let x_foot = big as f32 / 2. * (1. + centre + look.spread * (unit(5.) - 0.5) * 2.);
                for y in 0..big {
                    for x in 0..big {
                        // Scaled about the copy's foot centre.
                        let (dx, dy) = (x as f32 - x_foot, y as f32 - y_foot);
                        let sy = big as f32 + (dy * turn_cos - dx * turn_sin) / share;
                        let sx = big as f32 / 2. + (dx * turn_cos + dy * turn_sin) / share;
                        if sx < 0. || sx >= big as f32 || sy < 0. || sy >= big as f32 {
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
        if look.ragged > 0. {
            organic(&mut out, big, v, look);
        }
        if let Some(species) = &look.trimmed {
            crate::hedgeleaf::paint(&mut out, big, v, species);
        } else if look.block {
            squarely(&mut out, big);
            rounded(&mut out, big);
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
                    // A drawn hedge's card is lit brighter and bluer than its mesh: pulled toward the mesh's look.
                    let card = if look.trimmed.is_some() { [0.7, 0.7, 0.5][k] } else { 1. };
                    atlas[at + k] = ((rgb[k] / count) as f32 * gain[k] * tint * card).round().min(255.) as u8;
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

/// Leaning copies of a shrub (radians), their shift across the card, the silhouette's bites (share of the card) and holes.
const SHRUB_LEAN: f32 = 0.35;
const SHRUB_SPREAD: f32 = 0.18;
const SHRUB_RAGGED: f32 = 0.05;
const SHRUB_HOLES: f32 = 0.08;

/// Smooth noise in 0..1 over `(x, y)` in cells of `cell` texels (bilinear value noise, `seed` and `v` pick the pattern).
pub(crate) fn blob(x: f32, y: f32, cell: f32, seed: u64) -> f32 {
    let (u, w) = (x / cell, y / cell);
    let (iu, iw) = (u.floor(), w.floor());
    let (fu, fw) = (u - iu, w - iw);
    let at = |a: f32, b: f32| {
        let mut z = (a as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (b as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ seed.wrapping_mul(0x1656_67B1_9E37_79F9);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.
    };
    let (s, t) = (fu * fu * (3. - 2. * fu), fw * fw * (3. - 2. * fw));
    let top = at(iu, iw) * (1. - s) + at(iu + 1., iw) * s;
    let bottom = at(iu, iw + 1.) * (1. - s) + at(iu + 1., iw + 1.) * s;
    top * (1. - t) + bottom * t
}

/// Fills the clear texels of `out` that no clear path from the card's border reaches (the views' pin holes, rectangles
/// the size of a copy's leaf gaps) with the colour of the foliage to their left, dimmed: gaps are cut by [`organic`] instead.
fn fill_enclosed(out: &mut [[u8; 4]], big: usize) {
    let mut reached = vec![false; big * big];
    let mut stack: Vec<usize> = (0..big)
        .flat_map(|i| [i, (big - 1) * big + i, i * big, i * big + big - 1])
        .filter(|&i| out[i][3] == 0)
        .collect();
    while let Some(i) = stack.pop() {
        if reached[i] {
            continue;
        }
        reached[i] = true;
        let (x, y) = (i % big, i / big);
        let near = [
            (x > 0).then(|| i - 1),
            (x + 1 < big).then(|| i + 1),
            (y > 0).then(|| i - big),
            (y + 1 < big).then(|| i + big),
        ];
        stack.extend(near.into_iter().flatten().filter(|&j| out[j][3] == 0 && !reached[j]));
    }
    for y in 0..big {
        let mut last = None;
        for x in 0..big {
            let i = y * big + x;
            if out[i][3] != 0 {
                last = Some(out[i]);
            } else if !reached[i] {
                if let Some(c) = last {
                    out[i] = [
                        (f32::from(c[0]) * 0.8) as u8,
                        (f32::from(c[1]) * 0.8) as u8,
                        (f32::from(c[2]) * 0.8) as u8,
                        255,
                    ];
                }
            }
        }
    }
}

/// Clears every texel of `out` outside a clump of overlapping lobes (`seed` picks them): a few tall and short main masses of
/// mixed height and lean, small satellites low at the sides and tufts on the tops, their outlines wandering with noise of
/// two scales. The dome the views were composed in filled the card edge to edge; this is what shapes the silhouette.
fn clump(out: &mut [[u8; 4]], big: usize, seed: u64) {
    let b = big as f32;
    let unit = |salt: u64, i: usize| (hash(i as f64 + seed as f64 * 17., salt as f64) >> 24 & 0xFFFF) as f32 / 65_536.;
    // (centre x, centre y, radius x, radius y, lean: x shift per unit of height above the centre) in texels.
    let mut lobes: Vec<(f32, f32, f32, f32, f32)> = Vec::new();
    let main = 3 + (unit(1, 0) * 3.) as usize;
    for i in 0..main {
        let slot = (i as f32 + 0.5 + (unit(2, i) - 0.5) * 0.8) / main as f32;
        let tall = unit(3, i);
        let (rx, ry) = (b * (0.11 + 0.14 * (1. - tall * 0.6) * unit(4, i).max(0.4)), b * (0.2 + 0.32 * tall));
        let cx = b * (0.14 + 0.72 * slot);
        lobes.push((cx, b * 0.97 - ry * (0.75 + 0.2 * unit(5, i)), rx, ry, (unit(6, i) - 0.5) * 0.5));
    }
    let sides = 3 + (unit(7, 0) * 4.) as usize;
    for i in 0..sides {
        let r = b * (0.05 + 0.06 * unit(8, i));
        lobes.push((b * (0.1 + 0.8 * unit(9, i)), b * 0.97 - r * (0.6 + unit(10, i)), r * 1.3, r, 0.));
    }
    for i in 0..main {
        let top = lobes[i];
        if unit(11, i) < 0.7 {
            let r = b * (0.03 + 0.03 * unit(12, i));
            let up = top.3 * (0.8 + 0.3 * unit(13, i));
            lobes.push((top.0 + (unit(14, i) - 0.5) * top.2 * 1.2 + top.4 * up, top.1 - up, r, r * 1.5, top.4));
        }
    }
    for y in 0..big {
        for x in 0..big {
            let t = &mut out[y * big + x];
            if t[3] == 0 {
                continue;
            }
            let (fx, fy) = (x as f32, y as f32);
            let wander = 1.
                + 0.34 * (blob(fx, fy, b * 0.045, seed + 21) - 0.5)
                + 0.16 * (blob(fx, fy, b * 0.014, seed + 22) - 0.5);
            let inside = lobes.iter().any(|&(cx, cy, rx, ry, lean)| {
                let dx = fx - cx - lean * (cy - fy);
                let dy = fy - cy;
                (dx / rx).powi(2) + (dy / ry).powi(2) < wander * wander
            });
            if !inside {
                *t = [0; 4];
            }
        }
    }
}

/// Roughens a bush's composed card `out` (`big` texels square): the outline is bitten in by noise of two scales (the bite
/// depth is the look's `ragged` share of the card), blotches inside are cut out as gaps (`holes`), and the foliage is shaded
/// from lit tips on top to a dark foot with soft blotches, so the clump reads as shoots and leaf masses, not one smooth ball.
fn organic(out: &mut [[u8; 4]], big: usize, v: usize, look: &Look) {
    let seed = v as u64 + 1;
    fill_enclosed(out, big);
    clump(out, big, seed);
    let copy = out.to_vec();
    let depth = look.ragged * big as f32;
    let opaque = |x: i32, y: i32| {
        // Beyond the sides and the foot is the card's own edge (kept), beyond the top is clear.
        if x < 0 || x >= big as i32 || y >= big as i32 {
            return true;
        }
        y >= 0 && copy[y as usize * big + x as usize][3] != 0
    };
    let top = (0..big).find(|&y| copy[y * big..(y + 1) * big].iter().any(|t| t[3] != 0)).unwrap_or(0);
    let height = (big - top).max(1) as f32;
    for y in top..big {
        for x in 0..big {
            let i = y * big + x;
            if copy[i][3] == 0 {
                continue;
            }
            let (fx, fy) = (x as f32, y as f32);
            let rel = (fy - top as f32) / height;
            // Bites: radius from two noises (big lobes, small notches); any clear texel that near takes this one.
            let r = depth
                * (0.15 + 1.1 * blob(fx, fy, big as f32 * 0.09, seed) * blob(fx, fy, big as f32 * 0.03, seed + 7));
            let bitten = (0..8).any(|k| {
                let a = k as f32 * std::f32::consts::FRAC_PI_4 + 0.4;
                !opaque((fx + r * a.cos()) as i32, (fy + r * a.sin()) as i32)
            });
            // The lower fifth stays solid (a foot hidden in the grass), the holes are mostly in the upper two thirds.
            let hole = look.holes > 0.
                && rel < 0.8
                && 0.5
                    * (blob(fx, fy, big as f32 * 0.05, seed + 13)
                        + blob(0.8 * fy + 0.6 * fx, 0.8 * fx - 0.6 * fy, big as f32 * 0.03, seed + 14))
                    < look.holes * 2.4 * (0.4 + rel);
            if (bitten && rel < 0.97) || hole {
                out[i] = [0; 4];
                continue;
            }
            // Shade: lit tips (the top rows of each lobe) down to a dark foot, blotched.
            let k = (1.14 - 0.46 * rel.powf(1.3)) * (0.88 + 0.24 * blob(fx, fy, big as f32 * 0.06, seed + 3));
            for c in &mut out[i][..3] {
                *c = (f32::from(*c) * k).min(255.) as u8;
            }
        }
    }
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

/// Softens the trimmed hedge's box after [`squarely`]: the top corners round off, the top edge wanders a few texels
/// (the video's hedges are cut by hand, not a flat plank) and the faces get blotches of light and dark, so a row of boxes
/// reads as foliage, not as one flat colour.
fn rounded(out: &mut [[u8; 4]], big: usize) {
    let side = (NEAT_BOX.0 * big as f32) as usize;
    let top = (NEAT_BOX.1 * big as f32) as usize;
    let radius = 0.16 * big as f32;
    let hash = |a: usize, b: usize| {
        let mut z = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        ((z ^ (z >> 27)) >> 20 & 0xFFFF) as f32 / 65_536.
    };
    let block = (big / 40).max(2);
    for y in top..big {
        for x in side..big - side {
            let p = &mut out[y * big + x];
            if p[3] == 0 {
                continue;
            }
            // Distance into the corner circle (centre `radius` in from the side and the top).
            let dx = (side as f32 + radius - x as f32).max(x as f32 - (big - side) as f32 + radius + 1.).max(0.);
            let dy = (top as f32 + radius - y as f32).max(0.);
            let wander = (hash(x / (2 * block), 7) - 0.5) * 0.05 * big as f32;
            if dx * dx + dy * dy > radius * radius || (y as f32) < top as f32 + wander {
                *p = [0; 4];
                continue;
            }
            // Mild: the renderer lifts a dark atlas, and blocks of 0.9-1.1 still read as camouflage tiles (Chevron s 3960).
            let k = 0.92 + 0.16 * hash(x / block, y / block);
            for c in &mut p[..3] {
                *c = (f32::from(*c) * k).min(255.) as u8;
            }
        }
    }
    flatten(out);
}

/// How much of the leaf photo's light-and-dark contrast a trimmed hedge keeps: the ivy photo's pale and dark leaves,
/// magnified on a box face, read as camouflage tiles; a clipped hedge is a dense, evenly green mass.
const NEAT_CONTRAST: f32 = 0.8;

/// Pulls the box's texels toward the box's mean colour by [`NEAT_CONTRAST`] (per channel, so the hue stays).
fn flatten(out: &mut [[u8; 4]]) {
    let (mut sum, mut n) = ([0f64; 3], 0f64);
    for t in out.iter().filter(|t| t[3] != 0) {
        (0..3).for_each(|k| sum[k] += f64::from(t[k]));
        n += 1.;
    }
    if n == 0. {
        return;
    }
    let mean = sum.map(|s| (s / n) as f32);
    for t in out.iter_mut().filter(|t| t[3] != 0) {
        (0..3)
            .for_each(|k| t[k] = (mean[k] + (f32::from(t[k]) - mean[k]) * NEAT_CONTRAST).round().clamp(0., 255.) as u8);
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
/// Ferns are low clumps ([`BRACKEN_ROWS`]) without the hedge's twigs ([`FERN_LOOK`]).
fn load_shrub_cards(
    assets: &Path,
    cache: &Path,
    key: &str,
    grade: [f32; 3],
    tag: &str,
    log: &dyn Fn(&str),
) -> Result<Prototype, String> {
    let rows: &[(f32, f32, &[f32])] = match tag {
        "bracken" | "fern" => &BRACKEN_ROWS,
        "neat" => &NEAT_ROWS,
        _ => &SHRUB_ROWS,
    };
    let look = if tag == "fern" { &FERN_LOOK } else { &shag(tag).unwrap_or(BOX) };
    let (path, posed) = model_file(assets, key)?;
    let stamp =
        format!("{} bush{SHRUB_VERSION} view{SHRUB_VIEW} grade{grade:?} {tag} {:?}", cache_key(&path)?, look.trimmed);
    let bush_key = format!("{key}#bush{tag}");
    if let Some((p, _)) = restore(cache, &bush_key, &stamp) {
        return Ok(p);
    }
    let started = std::time::Instant::now();
    let (p, crown) = load(assets, cache, key, false, false, false, log)?;
    let (parts, _, _) = source_parts(&Gltf::open(&path)?, node_of(key), posed)?;
    finish_shrub(cache, &bush_key, &stamp, started, key, p, &parts, crown, grade, rows, look, log)
}

/// [`load_shrub_cards`] and, with `mesh` (`--near-mesh`), the plant's own light mesh for the near band ([`shrub_mesh`]); a trimmed
/// hedge box (`neat`) stays cards.
#[allow(clippy::too_many_arguments)]
fn load_shrub(
    assets: &Path,
    cache: &Path,
    key: &str,
    grade: [f32; 3],
    tag: &str,
    mesh: bool,
    log: &dyn Fn(&str),
) -> Result<Prototype, String> {
    let mut p = load_shrub_cards(assets, cache, key, grade, tag, log)?;
    if mesh && tag != "neat" {
        let (path, posed) = model_file(assets, key)?;
        let look = if tag == "fern" { FERN_LOOK } else { shag(tag).unwrap_or(BOX) };
        let stamp = format!("{} shrub{tag}", cache_key(&path)?);
        let source = || source_parts(&Gltf::open(&path)?, node_of(key), posed);
        shrub_mesh(&mut p, cache, &format!("{key}#bush{tag}"), &stamp, grade, look.tint, source, log)?;
    }
    Ok(p)
}

/// The mesh version of a shrub's near model (`--near-mesh`): its own cache file beside the bush atlas's.
const SHRUB_MESH_VERSION: u32 = 4;
/// A shrub, fern or bramble is its mesh out to this many metres, cards beyond.
pub const SHRUB_MESH_RANGE: f64 = 60.;
/// Shrubs are meshes only within this many metres of the paved edge (stand clear of it: the cards stand elsewhere).
pub const SHRUB_BAND: f64 = 15.;

/// Gives `p` the plant's own geometry ([`treemodel::Method::SHRUB`], decimated by dropping leaf cards) as its near model
/// within [`SHRUB_MESH_RANGE`]: the source `source()` (the unit-fit parts and their box in metres) cached under `key` and
/// `stamp`, its textures lit as the bush atlas is (`grade` on every texel, the look's leaf `tint` on the leaves).
#[allow(clippy::too_many_arguments)]
fn shrub_mesh(
    p: &mut Prototype,
    cache: &Path,
    key: &str,
    stamp: &str,
    grade: [f32; 3],
    tint: [f32; 3],
    source: impl FnOnce() -> Result<(Vec<SourcePart>, f64, f64), String>,
    log: &dyn Fn(&str),
) -> Result<(), String> {
    let stamp = format!(
        "shrubmesh{SHRUB_MESH_VERSION} trunk{} foliage{} grade{grade:?} tint{tint:?} {stamp}",
        treemodel::SHRUB_TRUNK,
        treemodel::SHRUB_FOLIAGE
    );
    let path = cache.join(format!("{}.shrubmesh", key.replace('/', "__")));
    p.lod.mesh_range = SHRUB_MESH_RANGE;
    if let Some(parts) = std::fs::read(&path).ok().and_then(|b| treemodel::from_bytes(&stamp, &b)) {
        p.parts = parts;
        return Ok(());
    }
    let (parts, width, height) = source()?;
    let mut model = treemodel::reduce_with(&parts, width, height, treemodel::Method::SHRUB);
    for part in &mut model {
        for t in part.texture.2.chunks_exact_mut(4) {
            let leaf = t[1] >= t[0];
            (0..3).for_each(|k| {
                let tint = if leaf { tint[k] } else { 1. };
                t[k] = (f32::from(t[k]) * grade[k] * tint).round().min(255.) as u8;
            });
        }
    }
    write_atomic(&path, &treemodel::to_bytes(&stamp, &model)).map_err(|e| format!("{key}: {e}"))?;
    log(&format!("shrub {key}: mesh {} triangles", treemodel::triangles(&model)));
    p.parts = model;
    Ok(())
}

/// Composes `p`'s bush atlas (`parts`, graded, in `rows` with `look`), caching it under `bush_key` and `stamp`.
#[allow(clippy::too_many_arguments)]
fn finish_shrub(
    cache: &Path,
    bush_key: &str,
    stamp: &str,
    started: std::time::Instant,
    key_src: &str,
    mut p: Prototype,
    parts: &[SourcePart],
    crown: f64,
    grade: [f32; 3],
    rows: &[(f32, f32, &[f32])],
    look: &Look,
    log: &dyn Fn(&str),
) -> Result<Prototype, String> {
    p.atlas = bushy_with(&shrub_views(parts, &p), grade, rows, look);
    save(cache, bush_key, stamp, &p, crown)?;
    log(&format!("shrub {key_src}: bush atlas in {:.1} s", started.elapsed().as_secs_f64()));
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
    /// A tree-set model too heavy for a near model (a multi-million-triangle photoscans): always its cards twin.
    cards_only: bool,
    /// The keys of its cut twins ([`cut`]) at levels 1 to [`CUT_MOST`], in order; none for a shrub.
    cuts: Vec<String>,
    /// The key of its screened twin ([`Models::screen`]): its reduced mesh from the first metre; empty for a shrub.
    inner: String,
    /// The key of its cards twin as a small tree ([`STAR_KEY`]); empty but for a meshed broadleaf.
    star: String,
}

/// The placed tree of `entry` (one of a candidate pool's groups) at `t` on ground height `z`: the model scaled to the
/// LiDAR height with its crown at the kind's share of it ([`crown_fit`]), drawn as cards where it is out of the near
/// range, too coarse, reaching into the road's clear zone, or flagged cards-only. Shared by the default pool picks and
/// the tree-set's.
#[allow(clippy::too_many_arguments)]
fn finish<'a>(
    t: &TreePlacement,
    z: f64,
    entry: &'a Entry,
    size: f64,
    width: f64,
    angle: f64,
    near: &dyn Fn(&TreePlacement, [f64; 3]) -> bool,
    blocks: &dyn Fn(&[[f64; 3]]) -> bool,
    models: &'a Models,
    distant: bool,
    wall: bool,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
) -> Placed<'a> {
    // The trunk below the crown is as long as the model's, scaled to the LiDAR height: sunk, with the
    // model enlarged to keep its top at that height, the crown starts at the kind's own share of it.
    let (size, sink) = crown_fit(t, entry, size, distant, wall);
    let width = width / (size / (t.height / entry.height)).max(1e-6);
    let width =
        if t.kind == Kind::Broadleaf && entry.crown_base >= TALL_BASE { width.min(TALL_SPREAD / size) } else { width };
    let position = [t.e, t.n, z - sink];
    let mut placed = Placed { model: &entry.key, position, size, width, angle };
    if entry.cards_only
        || !near(t, position)
        || models.prototype(&entry.key).is_some_and(|p| coarse_cards(entry, size, p) || blocks(&vertices(&placed, p)))
    {
        placed.model = &entry.cards;
    } else if let Some(p) = models.prototype(placed.model).filter(|_| t.kind != Kind::Shrub) {
        // The model's lowest vertices (roots, the foot of a trunk) hang over the drawn ground on a slope: the tree sinks until
        // they are in it, so no root stands above the ground on any side.
        let exposed = root_exposure(&placed, p, ground);
        if exposed > ROOT_EXPOSED {
            placed.position[2] -= (exposed + ROOT_BURY).min(ROOT_EXTRA_MAX);
        }
    }
    placed
}

/// How far the roots of `placed`'s model stand over the lowest ground drawn under each: its vertices within [`ROOT_BAND`] of
/// the lowest and past [`ROOT_OUT`] trunk radii from the axis (the buttresses and roots; the trunk itself rises from the ground).
fn root_exposure(placed: &Placed, proto: &Prototype, ground: &dyn Fn(f64, f64) -> Option<f64>) -> f64 {
    let ground = &once(ground);
    let v = vertices(placed, proto);
    let lowest = v.iter().map(|q| q[2]).fold(f64::MAX, f64::min);
    let (ce, cn, base) = (placed.position[0], placed.position[1], placed.position[2]);
    let across = |q: &[f64; 3]| (q[0] - ce).hypot(q[1] - cn);
    // The trunk's radius: the median distance from the axis of the vertices 1.5-2.5 m over the base.
    let mut rs: Vec<f64> = v.iter().filter(|q| (base + 1.5..=base + 2.5).contains(&q[2])).map(across).collect();
    rs.sort_by(f64::total_cmp);
    let trunk = rs.get(rs.len() / 2).copied().unwrap_or(0.);
    v.iter()
        .filter(|q| q[2] <= lowest + ROOT_BAND && across(q) >= ROOT_OUT * trunk)
        .filter_map(|q| {
            let low = DRAWN_CELLS.iter().filter_map(|&c| drawn_height(ground, q[0], q[1], c)).fold(f64::MAX, f64::min);
            (low < f64::MAX).then(|| q[2] - low)
        })
        .fold(0., f64::max)
}
/// Roots are the vertices within this far (m) of the model's lowest, ...
const ROOT_BAND: f64 = 1.0;
/// ... and at least this many trunk radii from its axis.
const ROOT_OUT: f64 = 1.3;
/// A tree whose roots stand over the drawn ground by more than this (m) sinks by that much plus [`ROOT_BURY`], at most
/// [`ROOT_EXTRA_MAX`] (a trunk sunk further reads as cut off).
const ROOT_EXPOSED: f64 = 0.02;
const ROOT_BURY: f64 = 0.03;
const ROOT_EXTRA_MAX: f64 = 0.8;

/// Whether `entry`'s tree at `size` is drawn as cards for its trunk: a trunk whose median edge at the tree's size
/// is over [`COARSE_EDGE`] reads as flat slabs. A prototype in [`COARSE_TEXTURING`] keeps its bark-textured near
/// model to its own edge; a flat trunk always cards at [`COARSE_EDGE`].
fn coarse_cards(entry: &Entry, size: f64, p: &Prototype) -> bool {
    let limit = COARSE_TEXTURING.iter().find(|(key, _)| *key == entry.base).map_or(COARSE_EDGE, |(_, edge)| {
        if trunk_part(p).is_some_and(|t| t.texture.0 == 2) {
            COARSE_EDGE
        } else {
            *edge
        }
    });
    entry.coarse * size > limit
}

/// `p` with its atlas cut to the views at 0 and 90 degrees (of the four 45 degrees apart), drawn as two crossed cards
/// (4 triangles); its meshes stay. An atlas that is not four views side by side is kept as it is.
pub fn crossed_pair(p: &Prototype) -> Prototype {
    let (w, h, rgba) = &p.atlas;
    let (w, h) = (*w as usize, *h as usize);
    let square = w == h || w == 2 * h;
    if p.lod.cards != 0 || square || w % shared::CARDS != 0 || rgba.len() != w * h * 4 {
        return p.clone();
    }
    let side = w / shared::CARDS;
    let mut out = Vec::with_capacity(2 * side * h * 4);
    for y in 0..h {
        for view in [0, 2] {
            out.extend_from_slice(&rgba[(y * w + view * side) * 4..][..side * 4]);
        }
    }
    let mut p = p.clone();
    p.atlas = ((2 * side) as u32, h as u32, out);
    p.lod.cards = 2;
    p
}

/// A screened tree's drawing ([`Models::screen`]): its reduced mesh to [`MESH_REDUCED`] (the band's reach scales it as a
/// shrub's range), its cards beyond; a tree without a reduced mesh is unchanged.
fn screened(mut p: Prototype) -> Prototype {
    if !p.lod.reduced.is_empty() {
        p.parts = std::mem::take(&mut p.lod.reduced);
        p.lod.mesh_range = MESH_REDUCED;
    }
    p
}

/// A small broadleaf ([`STAR_KEY`]): its cards alone, every view of its atlas, from 0 m.
fn starred(p: &Prototype) -> Prototype {
    Prototype { parts: Vec::new(), lod: shared::Lod { cards: shared::CARDS, ..shared::Lod::default() }, ..p.clone() }
}

/// Why a tree that has a near model is drawn as its cards twin ([`Models::cards_because`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardsBecause {
    /// Its model is flagged cards-only (a scan too heavy for a near model).
    CardsOnly,
    /// Its trunk's triangles are coarse at its size ([`coarse_cards`]).
    Coarse,
    /// Its model reaches into what the road keeps clear ([`crate::clearing::blocks`]).
    Blocked,
}
/// A blocked mesh tree moves away from the road in steps of [`UNBLOCK_STEP`] m, at most [`UNBLOCK_STEPS`] of them.
const UNBLOCK_STEP: f64 = 0.5;
const UNBLOCK_STEPS: usize = 4;
/// Headings a blocked mesh tree on a lane tries at each place ([`Models::unblock`]).
const UNBLOCK_TURNS: usize = 8;
/// Metres over the asphalt a lane under closed crowns is clear to: the onboard video at Chevron s730 has the tunnel's
/// opening top 55 px over the horizon where the lane's 4 m edges are 25 px a metre, 2.2 m over a 1.1 m camera (the road
/// 45 px under the horizon at 40 px a metre). A rally car is 1.4 m.
pub const LANE_CLEAR: f64 = 3.5;
/// Metres a cut ([`cut`]) keeps clear over [`LANE_CLEAR`].
const CUT_MARGIN: f64 = 0.3;
/// A cut lands on a whole share 1 / `CUT_LEVELS` of the model's height (0.4-1.3 m on the lanes' 7-20 m trees), so a
/// stage holds few cut twins (each is a model of its own). It takes at most `CUT_MOST` of them, half the tree: a smaller
/// one is moved. Cut to its whole height on the road side, a 6.7 m maple on the bank at Theux s1785 L kept its bank side's
/// limbs and leaves only, a felled tree lying on the bank (run 68).
const CUT_LEVELS: usize = 16;
const CUT_MOST: usize = 8;
/// A cut keeps everything within this many trunk radii of the axis ([`trunk_radius`]).
const CUT_TRUNK: f32 = 1.5;
/// What a cut twin's key adds to its tree's, before the level.
const CUT_KEY: &str = "^cut";

/// The trunk's radius in the unit mesh's `x, z` (0 without a trunk part): the tenth percentile of the distances from the
/// axis of [`trunk_part`]'s vertices 3-12 % up the model, so its branches and root flare do not count (the median there was
/// the tree set's large maple's low boughs, 0.17 of its half width; 12-25 % up, 0.32).
fn trunk_radius(p: &Prototype) -> f32 {
    let Some(trunk) = trunk_part(p) else { return 0. };
    let mut r: Vec<f32> =
        trunk.positions.iter().filter(|v| (0.03..0.12).contains(&v[1])).map(|v| v[0].hypot(v[2])).collect();
    r.sort_by(f32::total_cmp);
    r.get(r.len() / 10).copied().unwrap_or(0.)
}

/// `parts` without their triangles in the zone `x > keep`, `y < below` (unit mesh): a cut-out (foliage) triangle with any
/// corner in it, an opaque (bark) one with its middle in it, so the trunk stays whole where a bough leaves it. Unused
/// vertices go too (the road's test reads every vertex, [`vertices`]).
fn cut_parts(parts: &[shared::ModelPart], keep: f32, below: f32) -> Vec<shared::ModelPart> {
    let zone = |v: [f32; 3]| v[0] > keep && v[1] < below;
    parts
        .iter()
        .map(|m| {
            let opaque = m.texture.2.chunks_exact(4).all(|t| t[3] == 255);
            let at = |i: u16| m.positions[usize::from(i)];
            let mut new = vec![u16::MAX; m.positions.len()];
            let mut out = shared::ModelPart {
                texture: m.texture.clone(),
                positions: Vec::new(),
                normals: Vec::new(),
                uvs: Vec::new(),
                indices: Vec::new(),
            };
            for t in m.indices.chunks_exact(3) {
                let cut = if opaque {
                    let c = |k: usize| (at(t[0])[k] + at(t[1])[k] + at(t[2])[k]) / 3.;
                    zone([c(0), c(1), c(2)])
                } else {
                    t.iter().any(|&i| zone(at(i)))
                };
                if cut {
                    continue;
                }
                for &i in t {
                    let i = usize::from(i);
                    if new[i] == u16::MAX {
                        new[i] = out.positions.len() as u16;
                        out.positions.push(m.positions[i]);
                        out.normals.push(m.normals[i]);
                        out.uvs.push(m.uvs[i]);
                    }
                    out.indices.push(new[i]);
                }
            }
            out
        })
        .filter(|m| !m.indices.is_empty())
        .collect()
}

/// `p` as a lane's tree under closed crowns stands (Chevron s730-1217, s13394-13881: trunks at the bank, crowns meeting
/// over the lane, the lane clear to about [`LANE_CLEAR`]): what of it lies on its `+x` side past [`CUT_TRUNK`] trunk radii
/// and under `level` / [`CUT_LEVELS`] of its height is cut away, from the near and the reduced mesh ([`cut_parts`]) and,
/// with the same zone, from its cards' pictures (each card's texels whose place along it lies in the zone, made clear), so
/// every distance draws the same tree. Placed with `+x` toward the road ([`Models::unblock`]).
pub fn cut(p: &Prototype, level: usize) -> Prototype {
    let below = level as f32 / CUT_LEVELS as f32;
    let keep = trunk_radius(p) * CUT_TRUNK;
    let mut out = Prototype {
        parts: cut_parts(&p.parts, keep, below),
        lod: shared::Lod { reduced: cut_parts(&p.lod.reduced, keep, below), ..p.lod.clone() },
        ..p.clone()
    };
    let cards = shared::card_count(p);
    let (w, h, rgba) = &mut out.atlas;
    let (w, h) = (*w as usize, *h as usize);
    if rgba.len() != w * h * 4 || cards == 0 || w % cards != 0 {
        return out;
    }
    let view = w / cards;
    for card in 0..cards {
        // A card lies along the model's `x` turned by half a turn over the cards ([`shared::card_triangles`]).
        let along = (std::f32::consts::PI * card as f32 / cards as f32).cos();
        for y in 0..h {
            let up = p.low + (1. - (y as f32 + 0.5) / h as f32) * (p.high - p.low);
            if up >= below {
                continue;
            }
            for x in 0..view {
                let t = (2. * (x as f32 + 0.5) / view as f32 - 1.) * p.radius;
                if t * along > keep {
                    rgba[(y * w + card * view + x) * 4 + 3] = 0;
                }
            }
        }
    }
    out
}

/// What [`Models::unblock`] did to a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unblocked {
    /// Nothing: it was not over the road, or nothing cleared it.
    No,
    /// Turned, moved back or narrowed.
    Moved,
    /// Left where it stands, its low boughs over the lane cut ([`cut`]).
    Cut,
}

/// The models a stage's trees are drawn from.
pub struct Models {
    entries: Vec<Entry>,
    prototypes: HashMap<String, Prototype>,
    /// [`crown_fill`] of each base model, measured on the first of its entries.
    fills: HashMap<String, f64>,
    /// `crate::hedgeset`'s sections: their prototypes are drawn like any model's (placed by the caller).
    hedges: Option<crate::hedgeset::HedgeSet>,
    /// `--tree-set`: the manifest's roles, replacing the corresponding default models.
    treeset: Option<TreeSet>,
    /// The shrub classes as loaded (for the hedge looks, cover pools and fern share in [`Models::place`]).
    shrub_set: ShrubSet,
    /// Whether any placed tree came from the tree-set (for the stage's credits).
    used_treeset: std::sync::atomic::AtomicBool,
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
    let primitives = if posed { gltf.primitives_posed(node)? } else { gltf.primitives(node)? }
        .into_iter()
        .map(scene_primitive)
        .collect::<Vec<_>>();
    source_parts_prims(&primitives, &gltf.materials).map_err(|e| format!("{node}: {e}"))
}

/// [`source_parts`] of already-loaded primitives (a tree pack's subtree, in its own space): the same unit fit, the same
/// chunks, the same material lookup.
fn source_parts_prims(prims: &[ScenePrimitive], materials: &[Material]) -> Result<(Vec<SourcePart>, f64, f64), String> {
    let points = || prims.iter().flat_map(|p| p.positions.iter());
    let radius = points().fold(0f32, |r, p| r.max(p[0].abs()).max(p[2].abs()));
    let (low, high) = points().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    if !(radius > 0. && high > low) {
        return Err("no extent".into());
    }
    let (mut x, mut z) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
    for p in points() {
        (x, z) = ([x[0].min(p[0]), x[1].max(p[0])], [z[0].min(p[2]), z[1].max(p[2])]);
    }
    let height = high - low;
    let to_unit = |p: &[f32; 3]| [p[0] / radius, (p[1] - low) / height, p[2] / radius];
    let mut parts: Vec<SourcePart> = Vec::new();
    for p in prims {
        let (albedo, cut) = p.material.map_or((None, None), |m| {
            let material = &materials[m];
            (material.albedo.clone(), material.cut.clone())
        });
        for chunk in chunks(&p.positions, &p.normals, &p.uvs, &p.indices) {
            parts.push(SourcePart {
                positions: chunk.positions.iter().map(to_unit).collect(),
                normals: chunk.normals,
                uvs: chunk.uvs,
                indices: chunk.indices,
                albedo: albedo.clone(),
                cut: cut.clone(),
            });
        }
    }
    let width = f64::from((x[1] - x[0]).max(z[1] - z[0]));
    Ok((parts, width, f64::from(height)))
}

/// The primitive's triangles in meshes of at most [`CHUNK`] vertices, each with its own vertices and 16-bit indices.
fn chunks(positions: &[[f32; 3]], normals: &[[f32; 3]], uvs: &[[f32; 2]], indices: &[u32]) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut at = HashMap::<u32, u16>::new();
    let mut current = Chunk::default();
    for tri in indices.chunks_exact(3) {
        let new = tri.iter().filter(|i| !at.contains_key(i)).count();
        if current.positions.len() + new > CHUNK {
            out.push(std::mem::take(&mut current));
            at.clear();
        }
        for &i in tri {
            let n = *at.entry(i).or_insert_with(|| {
                current.positions.push(positions[i as usize]);
                current.normals.push(normals.get(i as usize).copied().unwrap_or([0., 0., 1.]));
                current.uvs.push(uvs.get(i as usize).copied().unwrap_or([0., 0.]));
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
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, *w, *h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(rgba))
        .map_err(|e| format!("{}: {e}", png_path.display()))?;
    write_atomic(&png_path, &bytes).map_err(|e| format!("{}: {e}", png_path.display()))?;
    let json = serde_json::json!({ "stamp": stamp, "radius": p.radius, "low": p.low, "high": p.high,
        "width": p.width, "height": p.height, "span": p.span, "crown_base": crown_base });
    write_atomic(&json_path, json.to_string().as_bytes()).map_err(|e| format!("{}: {e}", json_path.display()))
}

/// Writes `bytes` to `path` through a temporary file and a rename, so a model baked by two threads at once (or read while
/// it is written) never shows half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}-{:?}", std::process::id(), std::thread::current().id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// The cached cards of `key` if they were baked from the same files and constants.
fn restore(cache: &Path, key: &str, stamp: &str) -> Option<(Prototype, f64)> {
    let (png_path, json_path) = cache_paths(cache, key);
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(json_path).ok()?).ok()?;
    if json["stamp"] != stamp {
        return None;
    }
    let (w, h, rgba) = rbr_btb_writer::gltf::decode_rgba_png(&png_path).ok()?;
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
        lod: Default::default(),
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

/// What a cached near model must match: the cards' key and the near model's constants. The detailed (`--near-detail`)
/// and mesh (`--near-mesh`) methods have their own versions, so the default path's cache is untouched.
fn near_key(cards: &str, detail: bool, mesh: bool) -> String {
    if mesh {
        format!(
            "near{} trunk{} foliage{} tile{} {cards}",
            NEAR_MESH_VERSION,
            treemodel::MESH_TRUNK,
            treemodel::MESH_FOLIAGE,
            CARD_STYLE.view,
        )
    } else if detail {
        format!(
            "near{} clusters{} trunk{} tile{} reach{} shade{} {cards}",
            NEAR_DETAIL_VERSION,
            treemodel::DETAIL_CLUSTERS,
            treemodel::DETAIL_TRUNK,
            CARD_STYLE.view,
            treemodel::DETAIL_REACH,
            treemodel::Method::DETAILED.shade,
        )
    } else {
        format!(
            "near{NEAR_VERSION} clusters{} trunk{} tile{} {cards}",
            treemodel::FOLIAGE_CLUSTERS,
            treemodel::TRUNK_TRIANGLES,
            CARD_STYLE.view
        )
    }
}

fn near_path(cache: &Path, key: &str, detail: bool, mesh: bool) -> PathBuf {
    let stem = key.replace('/', "__");
    cache.join(if mesh {
        format!("{stem}.mesh.near")
    } else if detail {
        format!("{stem}.detail.near")
    } else {
        format!("{stem}.near")
    })
}

/// The reduced mesh's version (`--near-mesh`): its own file beside the mesh near model's, so that one is never rewritten.
const REDUCED_VERSION: u32 = 2;

fn reduced_stamp(near_stamp: &str) -> String {
    format!("reduced{REDUCED_VERSION} share{} {near_stamp}", treemodel::REDUCED_SHARE)
}

fn reduced_path(cache: &Path, key: &str) -> PathBuf {
    cache.join(format!("{}.mesh.reduced", key.replace('/', "__")))
}

/// The cached reduced mesh of `key` for the mesh near model stamped `near_stamp`.
fn read_reduced(cache: &Path, key: &str, near_stamp: &str) -> Option<Vec<shared::ModelPart>> {
    treemodel::from_bytes(&reduced_stamp(near_stamp), &std::fs::read(reduced_path(cache, key)).ok()?)
}

/// Model `key` (`<folder>/<node>`) from `assets`: its cards and its near model, each from `cache` when it is there, else
/// made from the glTF and saved. `detail` (`--near-detail`) bakes the bark-textured near model under its own key, `mesh`
/// (`--near-mesh`) the mesh near model.
fn load_prototype_detail(
    assets: &Path,
    cache: &Path,
    key: &str,
    detail: bool,
    mesh: bool,
    log: &dyn Fn(&str),
) -> Result<(Prototype, f64), String> {
    load(assets, cache, key, true, detail, mesh, log)
}

/// The same with `with_near` false: the cards alone (no near model is made or read).
fn load(
    assets: &Path,
    cache: &Path,
    key: &str,
    with_near: bool,
    detail: bool,
    mesh: bool,
    log: &dyn Fn(&str),
) -> Result<(Prototype, f64), String> {
    let (path, posed) = model_file(assets, key)?;
    let stamp = cache_key(&path)?;
    let near_stamp = near_key(&stamp, detail, mesh);
    let cards = restore(cache, key, &stamp);
    let near = if with_near {
        std::fs::read(near_path(cache, key, detail, mesh)).ok().and_then(|b| treemodel::from_bytes(&near_stamp, &b))
    } else {
        Some(Vec::new())
    };
    let reduced = if with_near && mesh { read_reduced(cache, key, &near_stamp) } else { Some(Vec::new()) };
    if let (Some((mut p, crown)), Some(near), Some(reduced)) = (cards.clone(), near.clone(), reduced.clone()) {
        log(&format!("tree model {key}: cards{} from the cache", if with_near { " and near model" } else { "" }));
        p.parts = near;
        p.lod.reduced = reduced;
        return Ok((p, crown));
    }
    let started = std::time::Instant::now();
    let gltf = Gltf::open(&path)?;
    let (parts, width, height) = source_parts(&gltf, node_of(key), posed)?;
    bake(key, &stamp, &near_stamp, cache, &parts, width, height, cards, near, reduced, started, detail, mesh, log)
}

/// Bakes a tree model from its unit-fit `parts` (a `source_parts` box `width` by `height` metres): its cards, and its
/// near model where `near` is none (kept in the cache under `key` and `stamp`). Shared by the tree bake and the
/// tree-set's, whose parts come from a subtree or a whole scene rather than one node.
#[allow(clippy::too_many_arguments)]
fn bake(
    key: &str,
    stamp: &str,
    near_stamp: &str,
    cache: &Path,
    parts: &[SourcePart],
    width: f64,
    height: f64,
    cards: Option<(Prototype, f64)>,
    near: Option<Vec<rbr_btb_writer::trees::ModelPart>>,
    reduced: Option<Vec<rbr_btb_writer::trees::ModelPart>>,
    started: std::time::Instant,
    detail: bool,
    mesh: bool,
    log: &dyn Fn(&str),
) -> Result<(Prototype, f64), String> {
    let triangles: usize = parts.iter().map(|p| p.indices.len() / 3).sum();
    log(&format!("tree model {key}: {triangles} triangles in {} parts", parts.len()));
    let (mut p, crown) = match cards {
        Some(p) => p,
        None => {
            let p = shared::prototype_styled(parts, width, height, BRIGHTNESS, false, CARD_STYLE)
                .ok_or_else(|| format!("{key} has no extent"))?;
            let crown = crown_base(parts);
            save(cache, key, stamp, &p, crown)?;
            (p, crown)
        }
    };
    p.parts = match near {
        Some(near) => near,
        None => {
            let near = if mesh {
                treemodel::reduce_with(parts, width, height, treemodel::Method::MESH)
            } else if detail {
                treemodel::reduce_with(parts, width, height, treemodel::Method::DETAILED)
            } else {
                treemodel::reduce(parts, width, height)
            };
            write_atomic(&near_path(cache, key, detail, mesh), &treemodel::to_bytes(near_stamp, &near))
                .map_err(|e| format!("{key}: {e}"))?;
            log(&format!("tree model {key}: near model {} triangles", treemodel::triangles(&near)));
            near
        }
    };
    // The reduced mesh (`--near-mesh`, for the middle distance) is cached beside the near model; a cards-only entry has none.
    p.lod.reduced = match reduced {
        Some(reduced) => reduced,
        None if p.parts.is_empty() => Vec::new(),
        None => {
            let reduced = treemodel::reduce_with(parts, width, height, treemodel::Method::REDUCED);
            write_atomic(&reduced_path(cache, key), &treemodel::to_bytes(&reduced_stamp(near_stamp), &reduced))
                .map_err(|e| format!("{key}: {e}"))?;
            log(&format!("tree model {key}: reduced model {} triangles", treemodel::triangles(&reduced)));
            reduced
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
    if t.kind == Kind::Shrub {
        (t.height * shrub_gain(t)).min(SHRUB_MAX_HEIGHT.max(t.height))
    } else {
        t.height
    }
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
/// The drawn height of the hedge shrub `t` (`shape`: [`hedge_shape`]'s factor), a trimmed one (`neat`) with no hand trim cut level.
fn hedge_height(t: &TreePlacement, neat: bool, untrimmed: bool, shape: f64) -> f64 {
    let h = (grown_shrub(t) * shape).min(t.height * SHRUB_HEIGHT_GAIN).min(HEDGE_MAX);
    if neat && untrimmed {
        let level = NEAT_HEIGHT.0 + (NEAT_HEIGHT.1 - NEAT_HEIGHT.0) * noise(t.e, t.n, NEAT_RUN, 5.);
        return (level * shape).min(t.height.max(NEAT_HEIGHT.0));
    }
    h
}
/// What [`Models::hedge_rows`] drew: the sections and crowns, the indices of the shrubs they replace, the standards
/// promoted from shrub points, and the trimmed rows inside an `overgrown` entry (left alone).
#[derive(Default)]
pub struct HedgeRows<'a> {
    pub placed: Vec<Placed<'a>>,
    pub replaced: Vec<usize>,
    pub standards: Vec<TreePlacement>,
    pub neat_overgrown: usize,
    /// The clipped rows no entry types (their kind by the hash), and how many of them changed kind when copper beech,
    /// privet and conifer were left to typed rows.
    pub untyped: [usize; 2],
}

/// The clipped foot kept under an overgrown row's crowns (m), a standard's spacing along the row (m), the lowest point that can
/// stand as one (m) and its highest (m).
const WILD_FOOT: f64 = 0.9;
const WILD_STANDARD: (f64, f64) = (20., 60.);
const WILD_STANDARD_FROM: f64 = 3.;
const WILD_STANDARD_HEIGHT: f64 = 4.5;
const WILD_STANDARD_MAX: f64 = 7.;
/// The small trees' spacing along the row (m) and height range (m).
const WILD_SMALL: (f64, f64) = (9., 17.);
const WILD_SMALL_HEIGHT: (f64, f64) = (3., 5.);
/// The same for a row within the lane's reach (m): its body's height (a share of the LiDAR's, clamped: the video's lane
/// hedges are a solid leafy 3-4 m), the small trees' spacing (m) and height range (m), over the body.
pub const LANE_REACH: f64 = 8.;
const LANE_BODY: f64 = 2.;
const LANE_BODY_MIN: f64 = 2.2;
const LANE_BODY_MAX: f64 = 3.8;
const LANE_SMALL: (f64, f64) = (9., 16.);
const LANE_SMALL_HEIGHT: (f64, f64) = (4.5, 6.5);
/// The shoots over a row whose height is said (a hand hedge let grow, a trim's row) reach this share of it.
const SAID_SHOOTS: f64 = 1.3;
/// The small trees' spacing (m) in a row whose `overgrown` entry gives heights: the body takes the lower height, up to
/// [`READ_BODY_MAX`], the crowns stand closer and take heights all over the entry's range. A 5-8.5 m entry drew a 3.8 m wall
/// with its crowns at its lower height (Chevron 5.7-5.86 km, where the video has a tree hedge to 8-10 m over a 3 m mass).
const READ_SMALL: (f64, f64) = (5., 9.);
const READ_BODY_MAX: f64 = 3.;
/// A read row's spread: a wild hedgerow that high is 4 m and more through (Chevron 1.2 km: stems 5.5 m from the lane's
/// middle, growth to 2 m from its edge), so its body is laid again this far (m) either side, at this share of the height.
const READ_SPREAD: (f64, f64) = (1.4, 0.8);
/// A spread row is laid only where it keeps this far (m) from the paved edge (a whole line dropped for one near vertex
/// took the gain away again at Chevron 1.21 km).
const READ_CLEAR: f64 = 1.2;

/// `line` moved `by` metres to its left (negative: right), vertex by vertex along the mean of its neighbours' normals.
fn beside(line: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    (0..line.len())
        .map(|i| {
            let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let d = dx.hypot(dy).max(1e-9);
            [line[i][0] - dy / d * by, line[i][1] + dx / d * by]
        })
        .collect()
}
/// A hedgerow tree's leaf states (full, half, bare): the video's trees over the hedges are mostly bare in November, and a
/// full tree-set crown that low reads as a mass of tan leaf cards (s 12875).
const HEDGEROW_STATES: [u64; 3] = [1, 2, 6];
/// A hedge is drawn at most this high (m) (the video's field and lane hedges are 1.5-2.8 m;
/// the LiDAR's 3-4 m 'shrubs' are small trees on banks, drawn as tall walls of cards).
pub(crate) const HEDGE_MAX: f64 = 2.8;
/// Hedge noise under this opens a gap (about 9 % of a hedge).
const HEDGE_GAP: f64 = 0.17;
/// Shrubs this high (m) can be a hedge's: lower ones stay points.
const HEDGE_FROM: f64 = 1.;
/// ... trimmed hedges (among houses) from this height.
const NEAT_FROM: f64 = 0.5;
/// A shrub on ground steeper than this (rise over run, 45 degrees) is not a hedge's (0.7 took the bank-top hedge at s 12777).
const HEDGE_STEEP: f64 = 1.;

/// A shrub's ground slope (rise over run, 0 for trees): its card's flat base spans the crown's width, so on a bank the
/// downhill end floated by the drop across half of it and low cards stacked into the horizontal "slabs" seen on
/// cuttings (hand `covers` on the 8.5 km bank, d08750). Cards sink by the drop across [`SLOPE_SINK`] of the radius (at
/// most [`SINK_SHARE`] of the height) and narrow by `1 + SLOPE_NARROW * slope`.
fn ground_slope(t: &TreePlacement, ground: &dyn Fn(f64, f64) -> Option<f64>) -> f64 {
    if t.kind != Kind::Shrub {
        return 0.;
    }
    gradient(t, ground)
}

/// The ground's slope (rise over run) at `t`, over 1.4 m.
fn gradient(t: &TreePlacement, ground: &dyn Fn(f64, f64) -> Option<f64>) -> f64 {
    let d = 0.7;
    let z = |e: f64, n: f64| ground(e, n).unwrap_or(t.ground_z);
    let (gx, gn) = ((z(t.e + d, t.n) - z(t.e - d, t.n)) / (2. * d), (z(t.e, t.n + d) - z(t.e, t.n - d)) / (2. * d));
    gx.hypot(gn)
}
/// `ground` asked once a point: a model's vertices stand over a few cells of the drawn ground's lattice, whose corners
/// [`drawn_height`] asks for each of them (the terrain is most of a build's time).
fn once<'a>(ground: &'a dyn Fn(f64, f64) -> Option<f64>) -> impl Fn(f64, f64) -> Option<f64> + 'a {
    let asked = std::cell::RefCell::new(HashMap::new());
    move |e, n| *asked.borrow_mut().entry((e.to_bits(), n.to_bits())).or_insert_with(|| ground(e, n))
}

/// The ground as drawn at `(e, n)`: the terrain's heights at the corners of the `cell` m lattice cell, as the two triangles
/// the ground mesh splits it into (diagonal from the cell's lower-right to its upper-left corner).
fn drawn_height(ground: &dyn Fn(f64, f64) -> Option<f64>, e: f64, n: f64, cell: f64) -> Option<f64> {
    let (i, j) = ((e / cell).floor(), (n / cell).floor());
    let (u, v) = (e / cell - i, n / cell - j);
    let h = |a: f64, b: f64| ground((i + a) * cell, (j + b) * cell);
    let (h00, h11) = (h(0., 0.)?, h(1., 1.)?);
    Some(if u + v <= 1. {
        h00 + u * (h(1., 0.)? - h00) + v * (h(0., 1.)? - h00)
    } else {
        h11 + (1. - u) * (h(0., 1.)? - h11) + (1. - v) * (h(1., 0.)? - h11)
    })
}

/// How far the terrain at `t`'s centre stands over the lowest ground drawn under its trunk's footprint (both cell sizes of
/// the mesh), plus [`FOOT_BURY`]: the sink that keeps a trunk's foot in the drawn ground instead of over it.
fn foot_sink(t: &TreePlacement, ground: &dyn Fn(f64, f64) -> Option<f64>) -> f64 {
    let ground = &once(ground);
    let r = FOOT_BASE + FOOT_SHARE * t.height;
    let centre = ground(t.e, t.n).unwrap_or(t.ground_z);
    let rim = (0..8).map(|k| {
        let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
        (t.e + r * a.cos(), t.n + r * a.sin())
    });
    let low = std::iter::once((t.e, t.n))
        .chain(rim)
        .flat_map(|(e, n)| DRAWN_CELLS.iter().filter_map(move |&c| drawn_height(ground, e, n, c)))
        .fold(centre, f64::min);
    let most = if t.kind == Kind::Shrub { SHRUB_MOST } else { FOOT_MOST };
    (centre - low + (FOOT_BURY_SHARE * t.height).min(FOOT_BURY)).min(FOOT_MAX).min(most * t.height)
}

/// A tree that cannot move clear of the road is narrowed by this share up to this many times.
const UNBLOCK_NARROW: f64 = 0.8;
const UNBLOCK_NARROW_STEPS: i32 = 3;
const SLOPE_SINK: f64 = 1.0;
/// A tree-set broadleaf is sunk by this share of its height (its root flare) and by the slope times
/// [`ROOT_REACH`] m, at most [`ROOT_MAX`] of its height: on a bank the oak's roots stood in the air (s 10185, 13014).
const ROOT_SINK: f64 = 0.04;
const ROOT_REACH: f64 = 1.2;
const ROOT_MAX: f64 = 0.1;
const SINK_SHARE: f64 = 0.6;
/// The ground is drawn as flat triangles of 1 m cells within the fine corridor and of [`DRAWN_CELLS`]' coarse ones beyond, over
/// terrain heights at the cell corners: on a bank or crest the drawn surface lies under the terrain a tree is placed on. A
/// trunk of `FOOT_BASE` m plus [`FOOT_SHARE`] of its height in radius sinks by how far the terrain at its centre stands over the
/// lowest drawn ground under that footprint, plus [`FOOT_BURY_SHARE`] of its height (at most [`FOOT_BURY`] m), at most [`FOOT_MAX`] m
/// and [`FOOT_MOST`] of its height (every kind, conifers and shrubs included).
const DRAWN_CELLS: [f64; 2] = [1., 4.];
const FOOT_BASE: f64 = 0.25;
const FOOT_SHARE: f64 = 0.025;
const FOOT_BURY: f64 = 0.3;
const FOOT_BURY_SHARE: f64 = 0.04;
const FOOT_MOST: f64 = 0.12;
/// A shrub or hedge sinks at most this share of its height (a hedge on a bank read too low at 12 %).
const SHRUB_MOST: f64 = 0.06;
const FOOT_MAX: f64 = 0.9;
const SLOPE_NARROW: f64 = 0.5;
const SLOPE_LOW: f64 = 1.5;

/// The broadleaf models' root flares splay a metre or two out on flat ground (the "mangrove" look, s 7355 and s 9560): the
/// vertices below [`FLARE_TOP`] m (at most [`FLARE_SHARE`] of the height) are pulled in towards the trunk, their distance past
/// the trunk's own radius there kept by [`FLARE_KEEP`] at the ground up to all of it at the top of the zone.
const FLARE_TOP: f64 = 4.;
const FLARE_SHARE: f64 = 0.2;
const FLARE_KEEP: f64 = 0.12;
/// Bump when [`pinch_flare`] changes (the cached models carry it in their stamp).
const FLARE_VERSION: u32 = 3;

/// Pulls the root flare of the unit-fit `parts` (a `width` by `height` m tree, its axis at x = z = 0) in towards the trunk.
fn pinch_flare(parts: &mut [SourcePart], width: f64, height: f64) {
    let points = || parts.iter().flat_map(|p| p.positions.iter());
    let across = points().fold(1e-6f32, |r, p| r.max(p[0].abs()).max(p[2].abs()));
    let (y0, y1) = points().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    // Metres per unit across, and up.
    let side = width as f32 / (2. * across);
    let h = height as f32 / (y1 - y0).max(1e-6);
    let zone = FLARE_TOP.min(FLARE_SHARE * height);
    let at = |p: &[f32; 3]| f64::from((p[1] - y0) * h);
    // The trunk's radius just above the flare zone: the median distance from the axis of the solid vertices there.
    let mut ring: Vec<f32> = parts
        .iter()
        .filter(|p| p.cut.is_none())
        .flat_map(|p| p.positions.iter())
        .filter(|p| (zone..zone * 1.5).contains(&at(p)))
        .map(|p| p[0].hypot(p[2]) * side)
        .collect();
    if ring.len() < 8 {
        return;
    }
    let mid = ring.len() / 2;
    let trunk = *ring.select_nth_unstable_by(mid, f32::total_cmp).1;
    for p in parts.iter_mut().flat_map(|p| p.positions.iter_mut()) {
        let y = at(p);
        let r = p[0].hypot(p[2]) * side;
        if y >= zone || r <= trunk {
            continue;
        }
        let t = (y / zone).clamp(0., 1.);
        let keep = FLARE_KEEP + (1. - FLARE_KEEP) * t * t * (3. - 2. * t);
        let pulled = trunk + (r - trunk) * keep as f32;
        let k = pulled / r;
        p[0] *= k;
        p[2] *= k;
    }
}

/// The model, size, width and turn of the tree at `t`, from the `(height, span)` of each candidate model: `variant` is
/// the hashed pick among them.
fn choose(t: &TreePlacement, models: &[(f64, f64)]) -> (usize, f64, f64, f64) {
    choose_within(t, models, WIDTH_RANGE)
}

/// [`choose`] with the conifers' width held within `conifer` instead of [`WIDTH_RANGE`].
fn choose_within(t: &TreePlacement, models: &[(f64, f64)], conifer: (f64, f64)) -> (usize, f64, f64, f64) {
    let h = hash(t.e, t.n);
    let unit = |shift: u32| ((h >> shift) & 0xFFFF) as f64 / 65_536.;
    let variant = (h % models.len() as u64) as usize;
    let (height, span) = models[variant];
    let size = t.height / height;
    let range = match t.kind {
        Kind::Shrub => SHRUB_WIDTH_RANGE,
        Kind::Broadleaf => BROADLEAF_WIDTH_RANGE,
        Kind::Conifer => conifer,
    };
    let width =
        (2. * t.crown_radius / (span * size)).clamp(range.0, range.1) * (1. + WIDTH_JITTER * (2. * unit(24) - 1.));
    (variant, size, width, unit(8) * std::f64::consts::TAU)
}

impl Models {
    /// Loads (or bakes) every model under `assets`, caching in `cache`. A model whose folder is missing is skipped. With
    /// `tree_set` (a [`TreeSet`] manifest) its named shrub classes and tree roles replace the corresponding models.
    /// `near_detail` (`--near-detail`) bakes bark-textured near models under their own cache key, `near_mesh`
    /// (`--near-mesh`) the source's own decimated geometry; without either the build is unchanged.
    #[allow(clippy::too_many_arguments)]
    pub fn load(
        assets: &Path,
        cache: &Path,
        tree_set: Option<TreeSet>,
        near_detail: bool,
        near_mesh: bool,
        log: &dyn Fn(&str),
    ) -> Result<Self, String> {
        let mut base = polyhaven_shrubs();
        if tree_set.as_ref().is_some_and(|ts| ts.dark_base) {
            base.grade = dark_grade;
        }
        let shrubs = tree_set.as_ref().map_or_else(|| base.clone(), |ts| ts.shrubs(&base));
        // The manifest's shrub classes load from its asset folder, the rest from the shrub folder.
        let over = tree_set.as_ref().map_or_else(Vec::new, TreeSet::overridden);
        let rest: Vec<ShrubClass> =
            [ShrubClass::Plain, ShrubClass::Bracken, ShrubClass::Shag, ShrubClass::Neat, ShrubClass::Fern]
                .into_iter()
                .filter(|c| !over.contains(c))
                .collect();
        let mut models = Self {
            entries: Vec::new(),
            prototypes: HashMap::new(),
            fills: HashMap::new(),
            hedges: None,
            treeset: None,
            shrub_set: shrubs.clone(),
            used_treeset: std::sync::atomic::AtomicBool::new(false),
        };
        let present = |key: &str| assets.join(key.split('/').next().unwrap_or_default()).is_dir();
        for key in CONIFERS.iter().filter(|k| present(k)) {
            let (p, crown) = load_prototype_detail(assets, cache, key, near_detail, near_mesh, log)?;
            let mut p = graded(crowned(p, false), GRADE_CONIFER);
            let w = p.atlas.0 as usize;
            crown::bleed(&mut p.atlas.2, w, BLEED);
            models.add_with(Kind::Conifer, key, key, crown, p);
        }
        for key in BROADLEAVES.iter().filter(|k| present(k)) {
            let (p, crown) = load_prototype_detail(assets, cache, key, near_detail, near_mesh, log)?;
            let p = crowned(p, true);
            for tint in &TINTS {
                models.add_with(Kind::Broadleaf, &format!("{key}#{}", tint.name), key, crown, tinted(p.clone(), tint));
            }
        }
        if let Some(ts) = &tree_set {
            ts.load_into(&mut models, cache, near_detail, near_mesh, log)?;
            log("tree-set: trees loaded");
            ts.load_shrubs_into(&mut models, &shrubs, cache, near_mesh, log)?;
            log("tree-set: shrubs loaded");
        }
        models.treeset = tree_set;
        // `add_shrubs` reads an empty class list as every class: a manifest naming all of them left the default shrubs
        // loaded and drawn beside its own (grey sage cones, pale camouflage boxes: Chevron s 3960, 5100).
        if !rest.is_empty() {
            models.add_shrubs(assets, &base, &rest, cache, near_mesh, log)?;
        }
        Ok(models)
    }

    /// The shrubs of `set`'s `classes` from the folders of `dir` (empty loads every class); one whose folder is missing
    /// is skipped. Ferns are low clumps for the low-fill fern pool, not the plain pool.
    fn add_shrubs(
        &mut self,
        dir: &Path,
        set: &ShrubSet,
        classes: &[ShrubClass],
        cache: &Path,
        mesh: bool,
        log: &dyn Fn(&str),
    ) -> Result<(), String> {
        let present = |key: &str| dir.join(key.split('/').next().unwrap_or_default()).is_dir();
        let wanted = |c: ShrubClass| classes.is_empty() || classes.contains(&c);
        let plain: Vec<(String, String)> = if wanted(ShrubClass::Plain) {
            set.plain.iter().map(|k| (k.clone(), String::new())).collect()
        } else {
            Vec::new()
        };
        let bracken: Vec<(String, String)> = if wanted(ShrubClass::Bracken) {
            set.bracken.iter().map(|k| (k.clone(), "bracken".to_owned())).collect()
        } else {
            Vec::new()
        };
        let shag = if wanted(ShrubClass::Shag) { set.shag.clone() } else { Vec::new() };
        let neat: Vec<(String, String)> = if wanted(ShrubClass::Neat) {
            set.neat.iter().map(|k| (k.clone(), "neat".to_owned())).collect()
        } else {
            Vec::new()
        };
        for (key, tag) in plain.into_iter().chain(bracken).chain(shag).chain(neat).filter(|(k, _)| present(k)) {
            let name = bush_name(&key, &tag);
            self.add(Kind::Shrub, &name, load_shrub(dir, cache, &key, (set.grade)(&key, &tag), &tag, mesh, log)?);
        }
        for key in set.fern.iter().filter(|k| wanted(ShrubClass::Fern) && present(k)) {
            self.add(Kind::Shrub, key, load_shrub(dir, cache, key, (set.grade)(key, "fern"), "fern", mesh, log)?);
        }
        Ok(())
    }

    /// The shrub models' names and card atlases (width, height, RGBA), for inspection (`examples/shrubsheet.rs`).
    pub fn shrub_atlases(&self) -> Vec<(String, Image)> {
        let mut out: Vec<(String, Image)> = self
            .entries
            .iter()
            .filter(|e| e.kind == Kind::Shrub)
            .filter_map(|e| self.prototypes.get(&e.cards).map(|p| (e.key.clone(), p.atlas.clone())))
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.dedup_by(|a, b| a.0 == b.0);
        out
    }

    pub fn add(&mut self, kind: Kind, key: &str, p: Prototype) {
        self.add_with(kind, key, key, 0., p);
    }

    /// Adds `p` and, for a tree, its darker twin for trees in the shade of a stand.
    #[allow(clippy::too_many_arguments)]
    fn add_treeset(
        &mut self,
        kind: Kind,
        key: &str,
        base: &str,
        crown_base: f64,
        p: Prototype,
        cards_only: bool,
        shade: f32,
    ) {
        // A model is one family; its colourings (manifest variants) share the base.
        let gain = DISTANT_WARM.map(|w| shade * w);
        self.add_one_cards(kind, &format!("{key}!dark"), base, crown_base, graded(p.clone(), gain), true, cards_only);
        self.add_one_cards(kind, key, base, crown_base, p, false, cards_only);
    }
    fn add_with(&mut self, kind: Kind, key: &str, base: &str, crown_base: f64, p: Prototype) {
        if kind != Kind::Shrub {
            self.add_one(kind, &format!("{key}!dark"), base, crown_base, graded(p.clone(), SHADE), true);
        }
        self.add_one(kind, key, base, crown_base, p, false);
    }

    fn add_one(&mut self, kind: Kind, key: &str, base: &str, crown_base: f64, p: Prototype, dark: bool) {
        self.add_one_cards(kind, key, base, crown_base, p, dark, false);
    }

    /// [`add_one`], drawing `key` always as its cards twin where `cards_only` (a tree-set scan too heavy for a near model).
    #[allow(clippy::too_many_arguments)]
    fn add_one_cards(
        &mut self,
        kind: Kind,
        key: &str,
        base: &str,
        crown_base: f64,
        p: Prototype,
        dark: bool,
        cards_only: bool,
    ) {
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
            cards_only,
            cuts: if kind == Kind::Shrub {
                Vec::new()
            } else {
                (1..=CUT_MOST).map(|level| format!("{key}{CUT_KEY}{level}")).collect()
            },
            inner: if kind == Kind::Shrub { String::new() } else { format!("{key}{INNER_KEY}") },
            star: if kind == Kind::Broadleaf && !p.parts.is_empty() {
                format!("{key}{STAR_KEY}")
            } else {
                String::new()
            },
        });
        self.prototypes.insert(key.to_owned(), p);
    }

    /// [`Models::prototype`] as the banded writer draws it (`--near-mesh`): a tree (not a shrub or a hedge) keeps two of its
    /// four baked views, the first and the one a quarter turn on, as its crossed pair of cards ([`crossed_pair`]).
    /// A cut twin ([`cut`]) is its tree's crossed pair, cut.
    pub fn banded_prototype(&self, key: &str) -> Option<Prototype> {
        if let Some(base) = key.strip_suffix(INNER_KEY) {
            return self.banded_prototype(base).map(screened);
        }
        if let Some(base) = key.strip_suffix(STAR_KEY) {
            return self.prototype(base).map(starred);
        }
        if let Some((entry, level)) = self.cut_of(key) {
            return self.prototype(&entry.key).map(|p| cut(&crossed_pair(p), level));
        }
        let p = self.prototype(key)?;
        let tree = self.entries.iter().any(|e| (e.key == key || e.cards == key) && e.kind != Kind::Shrub);
        if tree {
            Some(crossed_pair(p))
        } else {
            self.drawn(key)
        }
    }

    /// Swaps each meshed broadleaf of `placed` under [`SMALL_TREE`] m for its cards twin ([`starred`]), and each other meshed
    /// tree whose crown stays deeper than [`FRONT_ROW`] from the paved edge (`clearance`) behind [`SCREENS`] or more crowns
    /// on its way to the road (`toward`: the unit direction to the road from a point) for its screened twin ([`screened`]);
    /// every placement's crown screens. Returns the small trees and the screened ones swapped.
    pub fn screen<'a>(
        &'a self,
        placed: &mut [Placed<'a>],
        clearance: &(dyn Fn(f64, f64) -> f64 + Sync),
        toward: &(dyn Fn([f64; 2]) -> Option<[f64; 2]> + Sync),
    ) -> (usize, usize) {
        use rayon::prelude::*;
        const CELL: f64 = 10.;
        let stars: HashMap<&str, (&'a str, f64)> = self
            .entries
            .iter()
            .filter(|e| !e.star.is_empty())
            .map(|e| (e.key.as_str(), (e.star.as_str(), e.height)))
            .collect();
        let twins: HashMap<&str, &'a str> = self
            .entries
            .iter()
            .filter(|e| !e.inner.is_empty() && self.prototype(&e.key).is_some_and(|p| !p.lod.reduced.is_empty()))
            .map(|e| (e.key.as_str(), e.inner.as_str()))
            .collect();
        let radius: Vec<f64> =
            placed.iter().map(|p| self.prototype(p.model).map_or(0., |q| q.span * p.size * p.width / 2.)).collect();
        let cell = |x: f64, y: f64| ((x / CELL).floor() as i64, (y / CELL).floor() as i64);
        let mut grid = HashMap::<(i64, i64), Vec<usize>>::new();
        for (i, p) in placed.iter().enumerate().filter(|(i, _)| radius[*i] >= SCREEN_RADIUS) {
            grid.entry(cell(p.position[0], p.position[1])).or_default().push(i);
        }
        let swap: Vec<Option<&'a str>> = placed
            .par_iter()
            .enumerate()
            .map(|(i, p)| {
                if let Some(&(star, _)) = stars.get(p.model).filter(|(_, height)| height * p.size < SMALL_TREE) {
                    return Some(star);
                }
                let twin = twins.get(p.model)?;
                let [x, y] = [p.position[0], p.position[1]];
                let depth = clearance(x, y);
                if depth - radius[i] <= FRONT_ROW {
                    return None;
                }
                let d = toward([x, y])?;
                // The crowns whose centre lies within their radius of the way from the trunk to the edge.
                let mut seen = std::collections::HashSet::new();
                let steps = (depth / (CELL / 2.)).ceil() as usize;
                let mut screens = 0;
                for k in 0..=steps {
                    let t = depth * k as f64 / steps.max(1) as f64;
                    let (cx, cy) = cell(x + d[0] * t, y + d[1] * t);
                    for j in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (cx + a, cy + b))).filter_map(|c| grid.get(&c))
                    {
                        for &j in j {
                            if j == i || !seen.insert(j) {
                                continue;
                            }
                            let v = [placed[j].position[0] - x, placed[j].position[1] - y];
                            let along = v[0] * d[0] + v[1] * d[1];
                            let off = (v[0] * d[1] - v[1] * d[0]).abs();
                            if along > 0. && along < depth && off < radius[j] {
                                screens += 1;
                            }
                        }
                    }
                }
                (screens >= SCREENS).then_some(*twin)
            })
            .collect();
        let mut swapped = (0, 0);
        for (p, twin) in placed.iter_mut().zip(swap) {
            if let Some(twin) = twin {
                p.model = twin;
                if twin.ends_with(STAR_KEY) {
                    swapped.0 += 1;
                } else {
                    swapped.1 += 1;
                }
            }
        }
        swapped
    }

    /// The tree and the level of a cut twin's key ([`Entry::cuts`]).
    fn cut_of(&self, key: &str) -> Option<(&Entry, usize)> {
        let (base, level) = key.rsplit_once(CUT_KEY)?;
        Some((self.entries.iter().find(|e| e.key == base)?, level.parse().ok()?))
    }

    /// [`Models::prototype`] as the writer draws it, owned: a hedge section with its species' picture on
    /// ([`crate::hedgeset::HedgeSet::drawn`]).
    pub fn drawn(&self, key: &str) -> Option<Prototype> {
        self.prototypes.get(key).cloned().or_else(|| self.hedges.as_ref()?.drawn(key))
    }

    /// The rule that draws the placed tree `p` as its cards twin although it stands where it could be a mesh (`None`: it
    /// is not a tree's twin, or none of the three rules holds, i.e. it was out of the near range).
    pub fn cards_because(&self, p: &Placed, blocks: &(dyn Fn(&[[f64; 3]]) -> bool + Sync)) -> Option<CardsBecause> {
        let entry = self.entries.iter().find(|e| e.cards == p.model && e.kind != Kind::Shrub)?;
        let proto = self.prototype(&entry.key)?;
        if entry.cards_only || proto.cards_only() {
            Some(CardsBecause::CardsOnly)
        } else if coarse_cards(entry, p.size, proto) {
            Some(CardsBecause::Coarse)
        } else {
            blocks(&vertices(&Placed { model: &entry.key, ..*p }, proto)).then_some(CardsBecause::Blocked)
        }
    }

    /// A tree drawn as cards because its model reached over the road stands as its mesh again if moving its trunk away from
    /// the road (`away(x, y)`: the plan's unit vector from the road, its ground `ground`) by up to
    /// [`UNBLOCK_STEPS`] x [`UNBLOCK_STEP`] m clears it. With `turn` (a lane, `clearing::LANE`) it first turns about its
    /// trunk where it stands, in [`UNBLOCK_TURNS`] headings: a model's low boughs lie on one side, so a turn keeps the trunk
    /// at the bank and the high boughs over the lane. Still over the road, a lane's tree with the road's height `road` by it
    /// stays where the LiDAR has it, turned with its `+x` toward the road and cut ([`cut`]) to [`LANE_CLEAR`] plus
    /// [`CUT_MARGIN`] over the road: moved back, the woods stood off the lane (Chevron 0.5-1.5 km, with the rebaked crowns:
    /// 64 trees started within 2 m of the edge, 15 stayed). Only then does it move, turning at each step.
    pub fn unblock<'a>(
        &'a self,
        p: &mut Placed<'a>,
        away: &(dyn Fn([f64; 2]) -> Option<[f64; 2]> + Sync),
        ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
        blocks: &(dyn Fn(&[[f64; 3]]) -> bool + Sync),
        turn: bool,
        road: Option<f64>,
    ) -> Unblocked {
        if self.cards_because(p, blocks) != Some(CardsBecause::Blocked) {
            return Unblocked::No;
        }
        let Some(entry) = self.entries.iter().find(|e| e.cards == p.model) else { return Unblocked::No };
        let Some(proto) = self.prototype(&entry.key) else { return Unblocked::No };
        let [x, y, z] = p.position;
        let (Some(dir), Some(base)) = (away([x, y]), ground(x, y)) else { return Unblocked::No };
        let turns = if turn { UNBLOCK_TURNS } else { 1 };
        for step in usize::from(!turn)..=UNBLOCK_STEPS {
            let d = step as f64 * UNBLOCK_STEP;
            let (x, y) = (x + dir[0] * d, y + dir[1] * d);
            let Some(g) = ground(x, y) else { continue };
            for k in usize::from(step == 0)..turns {
                let angle = p.angle + std::f64::consts::TAU * k as f64 / turns as f64;
                let moved = Placed { model: &entry.key, position: [x, y, g - (base - z)], angle, ..*p };
                if !blocks(&vertices(&moved, proto)) {
                    *p = moved;
                    return Unblocked::Moved;
                }
            }
            if let Some(road) = road.filter(|_| turn && step == 0) {
                let over = (road + LANE_CLEAR + CUT_MARGIN - z) / (p.size * proto.height);
                let level = ((over * CUT_LEVELS as f64).ceil().max(1.) as usize).min(CUT_MOST + 1);
                if let Some(key) = entry.cuts.get(level - 1) {
                    // The model's `+x` lies along `(cos, -sin)` of the angle ([`vertices`]): toward the road.
                    let angle = dir[1].atan2(-dir[0]);
                    let keep = trunk_radius(proto) * CUT_TRUNK;
                    let parts = cut_parts(&proto.parts, keep, level as f32 / CUT_LEVELS as f32);
                    let bare = Prototype { atlas: (0, 0, Vec::new()), parts, lod: shared::Lod::default(), ..*proto };
                    let at = Placed { model: key, angle, ..*p };
                    if !blocks(&vertices(&at, &bare)) {
                        *p = at;
                        return Unblocked::Cut;
                    }
                }
            }
        }
        // Still over the road: the crown is narrowed where it stands (a tree at the verge with a broad crown was a flat
        // card of its whole view beside the driver, Chevron s 10750) rather than drawn as cards.
        for step in 1..=UNBLOCK_NARROW_STEPS {
            let narrowed = Placed { model: &entry.key, width: p.width * UNBLOCK_NARROW.powi(step), ..*p };
            if !blocks(&vertices(&narrowed, proto)) {
                *p = narrowed;
                return Unblocked::Moved;
            }
        }
        Unblocked::No
    }

    pub fn prototype(&self, key: &str) -> Option<&Prototype> {
        self.prototypes.get(key).or_else(|| self.hedges.as_ref()?.prototype(key))
    }

    pub fn use_hedges(&mut self, set: crate::hedgeset::HedgeSet) {
        self.hedges = Some(set);
    }

    /// The tree-set's CC-BY credit lines, where its models were drawn into the stage.
    pub fn tree_credit(&self) -> Option<String> {
        self.used_treeset
            .load(std::sync::atomic::Ordering::Relaxed)
            .then(|| self.treeset.as_ref().map(|ts| ts.credits().join("; ")))
            .flatten()
    }

    pub fn hedges(&self) -> Option<&crate::hedgeset::HedgeSet> {
        self.hedges.as_ref()
    }

    /// `trees` as placed trees on `ground`, in the stage's frame; those it has no height for are dropped. A kind with no
    /// model is dropped too.
    /// `near(tree, position)` says whether a tree (never a shrub, which has none) is drawn as a near model within the
    /// writer's range; where it is not, only as cards. `blocks(vertices)` says whether a near model's vertices (stage frame) reach
    /// into what the road keeps clear: that tree is drawn as cards. `neat(shrub)` says whether a hedge is a trimmed one (among buildings).
    /// `trims` (the edits' height trims) clamp every placed shrub's drawn height to the last trim over it, and a trimmed
    /// one reads as a trimmed hedge; empty trims draw everything as before.
    pub fn place(
        &self,
        trees: &[TreePlacement],
        ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
        near: &(dyn Fn(&TreePlacement, [f64; 3]) -> bool + Sync),
        blocks: &(dyn Fn(&[[f64; 3]]) -> bool + Sync),
        neat: &(dyn Fn(&TreePlacement) -> bool + Sync),
        trims: &[Trim],
    ) -> Vec<Placed<'_>> {
        self.place_rows(trees, ground, near, blocks, neat, trims, &|_| Reach::Far)
    }

    /// The hedges among `trees` as rows of sections along their lines ([`crate::hedgeset::rows`]): what is drawn, and the
    /// indices of the shrubs the rows replace (empty without hedge sections). `near(position)` says near model or card.
    #[allow(clippy::too_many_arguments)]
    pub fn hedge_rows(
        &self,
        trees: &[TreePlacement],
        ground: &dyn Fn(f64, f64) -> Option<f64>,
        near: &dyn Fn([f64; 3]) -> bool,
        neat: &dyn Fn(&TreePlacement) -> bool,
        clear: &dyn Fn(f64, f64) -> f64,
        trims: &[Trim],
        overgrown: &[Overgrown],
    ) -> HedgeRows<'_> {
        use crate::hedgeset::{self, Point, Spec};
        let Some(set) = self.hedges.as_ref() else { return HedgeRows::default() };
        let (mut at, mut points, mut named, mut hand) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (i, t) in trees.iter().enumerate() {
            if t.kind != Kind::Shrub || t.fill || t.cover != Cover::None {
                continue;
            }
            let trim = trims.iter().rfind(|x| x.polygon.len() >= 3 && x.contains(t.e, t.n));
            let is_neat = neat(t) || trim.is_some_and(|x| x.trimmed);
            // A trimmed hedge is drawn at its own level whatever its low returns say. A shrub on a steep bank stays a bush:
            // the video's cuttings carry loose scrub, and a box there stands on one edge.
            if t.height < if is_neat { NEAT_FROM } else { HEDGE_FROM } || gradient(t, ground) > HEDGE_STEEP {
                continue;
            }
            // A gap of the shaggy shape is a low stretch here: a row is continuous.
            let shape = hedge_shape(t, is_neat).unwrap_or(0.75);
            let mut height = hedge_height(t, is_neat, trim.is_none(), shape);
            if let Some(x) = trim {
                let [lo, hi] = x.range();
                height = height.clamp(lo, hi);
            }
            at.push(i);
            // The hand hedge or trim the shrub stands in: the first trim that says the same (a hedge's trims are one a
            // segment).
            let own = trim.map_or(0, |x| {
                let same = |y: &Trim| {
                    (y.max_height, y.min_height, y.trimmed) == (x.max_height, x.min_height, x.trimmed)
                        && y.kind == x.kind
                };
                1 + trims.iter().position(same).unwrap_or(0) as u32
            });
            points.push(Point { e: t.e, n: t.n, height, neat: is_neat, own });
            named.push(trim.filter(|x| x.trimmed).and_then(|x| hedgeset::Species::clipped(&x.kind)));
            hand.push(trim.is_some_and(|x| x.trimmed));
        }
        let (mut placed, mut used, mut promoted, mut neat_overgrown) = (Vec::new(), Vec::new(), Vec::new(), 0);
        let mut untyped = [0; 2];
        let found = hedgeset::rows(&points);
        let stubs = hedgeset::stubs(&points, &found);
        let kins: Vec<_> = stubs.iter().map(|s| Some(hedgeset::stub_species(s, &found, set.field_photo()))).collect();
        let rows = found.len();
        for (n, row) in found.into_iter().chain(stubs).enumerate() {
            // Most of the row's shrubs inside an `overgrown` entry make it overgrown whatever its mean height. The last
            // such entry (the latest edits file, as with trims): a later file overrides an earlier one's heights.
            let entry = (n < rows)
                .then(|| {
                    overgrown.iter().rfind(|o| {
                        let inside = row.used.iter().filter(|&&k| o.contains(trees[at[k]].e, trees[at[k]].n)).count();
                        inside * 2 > row.used.len()
                    })
                })
                .flatten();
            // An entry overrides the trimmed look the build gave shrubs by a house; a hand trim saying `trimmed` stays. A
            // 5-9 m entry by a yard drew as a 3 m clipped wall (Chevron 5.7-5.86 km, chevron11 finding 1).
            let neat = row.neat && (entry.is_none() || row.used.iter().any(|&k| hand[k]));
            if entry.is_some() && neat {
                neat_overgrown += 1;
            }
            // The species a trimmed hand hedge names, else a stub's kin, else by the row's hash.
            let species = row.used.first().and_then(|&k| named[k]).or(if n >= rows { kins[n - rows] } else { None });
            let whole = row.used.first().is_some_and(|&k| points[k].own != 0);
            let spec = Spec { species, trimmed: Some(neat), whole };
            if n < rows && species.is_none() && neat {
                untyped[0] += 1;
                untyped[1] += usize::from(!hedgeset::kept_kind(hash(row.line[0][0], row.line[0][1])));
            }
            // One or two lone shrubs of a trimmed look stand as a box in a pasture or a yard, not as a hedge: the video shows
            // such places as open fence line, so they are not drawn.
            if n >= rows && neat && row.used.len() <= NEAT_STUB_MIN {
                used.extend(row.used.iter().map(|&k| at[k]));
                continue;
            }
            let mean = row.heights.iter().sum::<f64>() / row.heights.len().max(1) as f64;
            // A hedge by the lane grows out: the video's lanes are lined by 3-5 m loose hedgerows whatever the leaf-off LiDAR's
            // 1.2-1.7 m says, so a lane row wears the crowns from a lower height, and denser.
            let from_road =
                row.used.get(row.used.len() / 2).map_or(f64::MAX, |&k| clear(trees[at[k]].e, trees[at[k]].n));
            let by_lane = n < rows && from_road <= LANE_REACH;
            // A hand hedge let grow, or a trim's row, says its height: under the lane's tall rows it grows out at that
            // height, a loose body under shoots, whatever its hash (by the hash a 1.3-2.2 m entry drew flailed, low, or a
            // 3 m body under 5 m crowns: Theux 7.3 km).
            let said = n < rows
                && !neat
                && entry.is_none()
                && mean < hedgeset::LANE_TALL
                && row.used.first().is_some_and(|&k| points[k].own != 0);
            // How the row is kept (a stub keeps its neighbour's species and the old rule).
            let upkeep = (n < rows).then(|| {
                let first = row.line[0];
                hedgeset::upkeep(neat, by_lane, mean, entry.is_some() || said, hash(first[0], first[1]))
            });
            if upkeep == Some(hedgeset::Upkeep::Overgrown) {
                let small_height = match entry.and_then(|o| o.height) {
                    Some([a, b]) => (a.min(b), a.max(b)),
                    None if said => (mean, mean * SAID_SHOOTS),
                    None if by_lane => LANE_SMALL_HEIGHT,
                    None => WILD_SMALL_HEIGHT,
                };
                // An overgrown row is small trees and bushes, not a box: a low clipped foot under a line of small
                // broadleaf crowns every 9-17 m (the tree set's twiggy half and bare states), a taller standard every
                // 20-60 m where the LiDAR is high enough. Its own shrubs are not drawn.
                // A lane row keeps a body of its own (1.6 x the LiDAR's height, 1.8-3.2 m): the video's lane hedges are a solid
                // leafy 3-4 m under the crowns, not a clipped foot.
                let read = entry.and_then(|o| o.height).map(|[a, b]| a.min(b).clamp(LANE_BODY_MIN, READ_BODY_MAX));
                let foot: Vec<f64> = row
                    .heights
                    .iter()
                    .map(|h| {
                        if let Some(body) = read {
                            body
                        } else if said {
                            *h
                        } else if by_lane {
                            (h * LANE_BODY).clamp(LANE_BODY_MIN, LANE_BODY_MAX)
                        } else {
                            h.min(WILD_FOOT)
                        }
                    })
                    .collect();
                let spec = Spec { species: Some(hedgeset::Species::ClipWild), ..spec };
                placed.extend(set.place_line(&row.line, &foot, &spec, ground, near));
                if read.is_some() {
                    let skirt: Vec<f64> = foot.iter().map(|h| h * READ_SPREAD.1).collect();
                    for by in [-READ_SPREAD.0, READ_SPREAD.0] {
                        let line = beside(&row.line, by);
                        let free: Vec<bool> = line.iter().map(|p| clear(p[0], p[1]) >= READ_CLEAR).collect();
                        let mut from = 0;
                        while from < line.len() {
                            let to = (from..line.len()).find(|&i| !free[i]).unwrap_or(line.len());
                            if to - from >= 2 {
                                placed.extend(set.place_line(&line[from..to], &skirt[from..to], &spec, ground, near));
                            }
                            from = to + 1;
                        }
                    }
                }
                let gap =
                    |t: &TreePlacement, salt: f64, (lo, hi): (f64, f64)| lo + (hi - lo) * noise(t.e, t.n, 5., salt);
                let first = &trees[at[row.used[0]]];
                let spacing = match read {
                    Some(_) => READ_SMALL,
                    None if by_lane => LANE_SMALL,
                    None => WILD_SMALL,
                };
                let (mut small, mut big) = (gap(first, 9., spacing) / 2., gap(first, 11., WILD_STANDARD));
                let mut last: Option<[f64; 2]> = None;
                for &k in &row.used {
                    let t = &trees[at[k]];
                    if let Some(l) = last {
                        let d = (t.e - l[0]).hypot(t.n - l[1]);
                        (small, big) = (small - d, big - d);
                    }
                    last = Some([t.e, t.n]);
                    let standard = big <= 0. && t.height >= WILD_STANDARD_FROM && !said;
                    if standard || small <= 0. {
                        if standard {
                            big = gap(t, 11., WILD_STANDARD);
                        }
                        let height = match (read, standard) {
                            (Some(_), _) => gap(t, 13., small_height),
                            (None, true) => (t.height * 1.5).clamp(WILD_STANDARD_HEIGHT, WILD_STANDARD_MAX),
                            (None, false) => (t.height * 1.3).clamp(small_height.0, small_height.1),
                        };
                        small = gap(t, 9., spacing);
                        promoted.push(TreePlacement {
                            kind: Kind::Broadleaf,
                            height,
                            crown_radius: t.crown_radius.max(height * if by_lane { 0.42 } else { 0.3 }),
                            source: crate::trees::Source::Hedge,
                            ..*t
                        });
                    }
                }
                used.extend(row.used.iter().map(|&k| at[k]));
                continue;
            }
            // A flailed or low row: its own species, at its kept height.
            let (spec, heights) = match upkeep {
                Some(u @ (hedgeset::Upkeep::Flailed | hedgeset::Upkeep::Low)) => {
                    let species = match u {
                        hedgeset::Upkeep::Low => hedgeset::Species::ClipTwig,
                        _ => hedgeset::Species::ClipLane,
                    };
                    let heights = row.heights.iter().map(|&h| hedgeset::kept_height(u, by_lane, h)).collect();
                    (Spec { species: Some(species), ..spec }, heights)
                }
                _ => (spec, row.heights.clone()),
            };
            placed.extend(set.place_line(&row.line, &heights, &spec, ground, near));
            used.extend(row.used.iter().map(|&k| at[k]));
        }
        HedgeRows { placed, replaced: used, standards: promoted, neat_overgrown, untyped }
    }

    /// Whether a tree-set manifest drives the models.
    pub fn has_tree_set(&self) -> bool {
        self.treeset.is_some()
    }

    /// [`Models::place`] with `first_row`: the trees standing in the first row by the road (within [`FIRST_ROW`]), where
    /// a tree-set's `"row": "back"` entries are not drawn.
    #[allow(clippy::too_many_arguments)]
    pub fn place_rows(
        &self,
        trees: &[TreePlacement],
        ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
        near: &(dyn Fn(&TreePlacement, [f64; 3]) -> bool + Sync),
        blocks: &(dyn Fn(&[[f64; 3]]) -> bool + Sync),
        neat: &(dyn Fn(&TreePlacement) -> bool + Sync),
        trims: &[Trim],
        first_row: &(dyn Fn(&TreePlacement) -> Reach + Sync),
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
        let bracken = |g: &Vec<&Entry>| g[0].key.ends_with("#bracken") || g[0].key.ends_with("#tsbracken");
        let neat_key = |g: &Vec<&Entry>| g[0].key.contains("#neat") || g[0].key.contains("#tsneat");
        let fern = |g: &Vec<&Entry>| self.shrub_set.fern.iter().any(|k| k == &g[0].base);
        let shrubs: Vec<_> = all_shrubs
            .iter()
            // Ferns are low clumps for the wood floor, not plain shrubs: kept out so a tall fill shrub never draws
            // one yards tall (Chevron s1222 R: a 3.4 m scattered shrub drew the 0.95 m male fern scaled 3.5 times, a
            // torn stripe). The set's own ferns keep their plain key, the tree-set's end in `#tsfern`.
            .filter(|g| {
                !bracken(g) && !g[0].key.contains("#shag") && !neat_key(g) && !g[0].key.ends_with("#tsfern") && !fern(g)
            })
            .cloned()
            .collect();
        let neats: Vec<_> = all_shrubs.iter().filter(|g| neat_key(g)).cloned().collect();
        // One species a run: each trimmed look as its own one-entry list, picked by the hedge's 24 m cell below.
        let neat_runs: Vec<Vec<Vec<&Entry>>> = neats.iter().map(|g| vec![g.clone()]).collect();
        let ferns: Vec<_> = all_shrubs.iter().filter(|g| fern(g)).cloned().collect();
        let by_name: HashMap<&str, &Vec<&Entry>> = all_shrubs.iter().map(|g| (g[0].key.as_str(), g)).collect();
        let named = |names: &[String]| -> Vec<Vec<&Entry>> {
            names.iter().filter_map(|n| by_name.get(n.as_str())).map(|g| (*g).clone()).collect()
        };
        // Ground-cover looks named outright by the tree-set; empty keeps the shag-tag mapping below.
        let named_bramble = named(&self.shrub_set.cover_bramble);
        let named_scrub = named(&self.shrub_set.cover_scrub);
        let shags: Vec<(u64, Vec<_>)> = self
            .shrub_set
            .shag_weights
            .iter()
            .map(|(tag, weight)| {
                let suffix = format!("#{tag}");
                (*weight, all_shrubs.iter().filter(|g| g[0].key.ends_with(&suffix)).cloned().collect::<Vec<_>>())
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
        let woods = neighbours_in(trees, 30., 2, |t| t.kind != Kind::Shrub);
        let conifer_group = neighbours(trees, |t| t.kind == Kind::Conifer);
        // The detected crowns about a tree (not the fill), and the conifers among them: a spruce plantation's.
        let crowns_about = neighbours(trees, |t| !t.fill && t.kind != Kind::Shrub);
        let spruce_about = neighbours(trees, |t| !t.fill && t.kind == Kind::Conifer);
        let spruce_stand = |t: &TreePlacement| {
            let all = crowns_about(t);
            all >= SPRUCE_STAND.0 && spruce_about(t) as f64 >= SPRUCE_STAND.1 * all as f64
        };
        use rayon::prelude::*;
        trees
            .par_iter()
            .filter_map(|t| {
                // The last trim over the shrub wins; an empty list trims nothing.
                let trim = trims.iter().rfind(|x| x.polygon.len() >= 3 && x.contains(t.e, t.n));
                let trim_neat = trim.is_some_and(|x| x.trimmed);
                let neat_hedge = t.kind == Kind::Shrub && !t.fill && (neat(t) || trim_neat);
                let mut grown = TreePlacement { height: grown_shrub(t), ..*t };
                if t.cover != Cover::None {
                    // Hand-placed ground cover is drawn at its own height.
                    grown.height = t.height;
                } else if t.kind == Kind::Shrub && !t.fill {
                    // The swing never takes a hedge over its evidence's own growth: the highest return is already the
                    // top of a thick hedge, and the +25 % stretches stood 3.5-4.4 m against the video's 2-3 m.
                    grown.height = hedge_height(t, neat_hedge, trim.is_none(), hedge_shape(t, neat_hedge)?);
                } else if t.kind == Kind::Broadleaf && !t.fill {
                    grown.crown_radius *= FIELD_CROWN_GAIN;
                } else if t.kind == Kind::Broadleaf {
                    // Canopy filler stands 1.9 radii from the next: the crowns touch, closing the canopy the video shows.
                    grown.crown_radius *= FILL_CROWN_GAIN;
                }
                if t.kind == Kind::Broadleaf && first_row(t) == Reach::Distant {
                    grown.crown_radius *= DISTANT_GAIN;
                }
                // A closed wood's first row reaches over the lane: the crowns of both sides meet overhead.
                if t.kind == Kind::Broadleaf
                    && first_row(t) == Reach::First
                    && t.height >= TUNNEL_FROM
                    && woods(t) >= CLOSED_WOOD
                {
                    grown.crown_radius *= TUNNEL_GAIN;
                }
                // A trim clamps the drawn height after every other edit, whatever the shrub's source; trees stand as placed.
                if let Some(x) = trim {
                    if t.kind == Kind::Shrub {
                        let [lo, hi] = x.range();
                        grown.height = grown.height.clamp(lo, hi);
                    }
                }
                let t = &grown;
                // With a tree set the dark twin is the distant canopy's (the haze lifts far crowns to cream: the manifest's `shade`
                // darkens them); the near stands take the lit entries. Without one, the stand's trees take it.
                let shaded = t.kind != Kind::Shrub
                    && if self.treeset.is_some() {
                        first_row(t) == Reach::Distant
                    } else {
                        t.fill || density(t) >= SHADED_NEIGHBOURS
                    };
                if t.kind != Kind::Shrub {
                    if let Some(ts) = self.treeset.as_ref() {
                        // A conifer with few conifer neighbours (a hedgerow's or a lane's single spruces among broadleaves, not a
                        // stand or a clump) is a broadleaf: the video's hedgerows are oaks and birches. A hand kind stays.
                        let lone;
                        let t = if t.kind == Kind::Conifer && !t.hand_kind && conifer_group(t) < CONIFER_GROUP {
                            lone = TreePlacement {
                                kind: Kind::Broadleaf,
                                crown_radius: t.crown_radius.clamp(2., 5.),
                                ..*t
                            };
                            &lone
                        } else {
                            t
                        };
                        let stand = (density(t), spruce_stand(t), woods(t) >= CLOSED_WOOD);
                        if let Some(placed) = ts.place(t, self, stand, shaded, first_row(t), near, blocks, ground) {
                            self.used_treeset.store(true, std::sync::atomic::Ordering::Relaxed);
                            return Some(placed);
                        }
                    }
                }
                let candidates = match (t.kind, shaded) {
                    (Kind::Conifer, false) => &conifers,
                    (Kind::Conifer, true) => &dark_conifers,
                    (Kind::Broadleaf, false) => &broadleaves,
                    (Kind::Broadleaf, true) => &dark_broadleaves,
                    // The floor of a wood: low understorey is mostly bracken brown, the rest ferns where named.
                    (Kind::Shrub, _) if t.fill && t.height < BRACKEN_BELOW && !low_shrubs.is_empty() => {
                        if (hash(t.e, t.n) >> 52) % 4 < BRACKEN_SHARE {
                            &low_shrubs
                        } else if !ferns.is_empty() {
                            &ferns
                        } else {
                            &shrubs
                        }
                    }
                    (Kind::Shrub, _) if t.cover == Cover::Bracken && !low_shrubs.is_empty() => &low_shrubs,
                    (Kind::Shrub, _) if t.cover == Cover::Bramble && !named_bramble.is_empty() => &named_bramble,
                    (Kind::Shrub, _) if t.cover == Cover::Scrub && !named_scrub.is_empty() => &named_scrub,
                    (Kind::Shrub, _) if t.cover != Cover::None && !cover_looks(t.cover).is_empty() => {
                        cover_looks(t.cover)
                    }
                    (Kind::Shrub, _) if neat_hedge && !neats.is_empty() => {
                        let cell = hash((t.e / NEAT_CELL).floor() * NEAT_CELL, (t.n / NEAT_CELL).floor() * NEAT_CELL);
                        let weight = |g: &Vec<&Entry>| -> u64 {
                            match () {
                                _ if g[0].key.contains("neatbeech") => 3,
                                _ if g[0].key.contains("neatconifer") => 1,
                                _ => 6,
                            }
                        };
                        let total: u64 = neats.iter().map(weight).sum();
                        let mut pick = (cell >> 12) % total;
                        let at = neats.iter().position(|g| {
                            let hit = pick < weight(g);
                            pick = pick.saturating_sub(weight(g));
                            hit
                        });
                        &neat_runs[at.unwrap_or(0)]
                    }
                    // A plain shrub model is a knee-high plant: a fill shrub over [`PLAIN_STRETCH`] times every plain model's
                    // height takes a hedge look too. The 0.9 m shrub drawn 2.3 m high stood as a star of leaf blades over a
                    // metre long with its 256 px picture in streaks (Chevron route 11640 m left).
                    (Kind::Shrub, _)
                        if !neat_hedge
                            && !shags.is_empty()
                            && (!t.fill || shrubs.iter().all(|g| t.height > PLAIN_STRETCH * g[0].height)) =>
                    {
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
                let allowed = narrow(t, candidates, &dims, first_row(t) == Reach::Distant);
                let pool: Vec<_> = allowed.iter().map(|&i| dims[i]).collect();
                let (variant, size, width, angle) = choose(t, &pool);
                let group = &candidates[allowed[variant]];
                let entry = group[tint_index(t, group.len())];
                let steep = ground_slope(t, ground);
                let z = z - (steep * t.crown_radius * SLOPE_SINK).min(t.height * SINK_SHARE) - foot_sink(t, ground);
                // Only low cover narrows: a hedge or tall shrub on a bank read as vertical slats when narrowed.
                let width = if t.height < SLOPE_LOW { width / (1. + SLOPE_NARROW * steep) } else { width };
                // A trimmed hedge's boxes overlap, so no dark gap shows between neighbours.
                let width = if neat_hedge { width * NEAT_WIDEN } else { width };
                Some(finish(
                    t,
                    z,
                    entry,
                    size,
                    width,
                    angle,
                    near,
                    blocks,
                    self,
                    first_row(t) == Reach::Distant,
                    false,
                    ground,
                ))
            })
            .collect()
    }
}

/// A poplar entry fits `t`: an open slender broadleaf with two neighbours at most — never in a stand or wood.
fn poplar_for(t: &TreePlacement, open: bool, density: usize) -> bool {
    t.kind == Kind::Broadleaf && open && density <= 2 && t.crown_radius / t.height.max(1e-6) < POPLAR_ASPECT
}

/// A leaf state of a November crown. A tree-set broadleaf or poplar entry is drawn only for its state.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeState {
    Full,
    Half,
    Bare,
}

impl TreeState {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "full" => Self::Full,
            "half" => Self::Half,
            "bare" => Self::Bare,
            _ => return None,
        })
    }
}

/// One manifest entry's shared fields: its folder and node, grade and Z-up flag.
type EntryHead = (String, Option<String>, Option<[f32; 3]>, bool);

/// A shrub class of [`ShrubSet`]: which build list a `--tree-set` manifest role fills.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ShrubClass {
    Plain,
    Bracken,
    Shag,
    Neat,
    Fern,
}

impl TsTree {
    /// Whether the entry's folder or node carries the species `word` as a word of its own ("petiolate_oak_tree" is an
    /// oak, "ash_forest_full1" an ash).
    fn named(&self, word: &str) -> bool {
        let text = format!("{} {}", self.folder, self.node.as_deref().unwrap_or("")).to_lowercase();
        text.split(|c: char| !c.is_alphabetic()).any(|w| w == word)
    }
}

/// One tree of a `--tree-set` manifest: a glTF model for one role.
#[derive(Clone)]
struct TsTree {
    folder: String,
    node: Option<String>,
    kind: Kind,
    state: TreeState,
    /// A poplar entry: open slender placements prefer it. A larch entry: a share of conifer placements.
    poplar: bool,
    larch: bool,
    weight: u64,
    grade: Option<[f32; 3]>,
    /// The mesh is authored Z-up: rotate `(x, y, z) -> (x, z, -y)` at load.
    up_z: bool,
    cards_only: bool,
    /// How much of its colour the texels keep after the grade (default [`TS_DESAT`]); November leaves are saturated.
    sat: f32,
    /// Not drawn in the first row (within [`FIRST_ROW`] of the road): the manifest's `"row": "back"`.
    back: bool,
    /// Multiply the colour maps by each primitive's mean `COLOR_0` (the gravel pack's autumn colours).
    vertex_colour: bool,
    /// Names another colouring of the same model (`"variant": "a"`): the entry's prototype key gets `#a`, so a model can
    /// stand in several grades. The cache keeps one bake of the model.
    variant: String,
    /// The stand mixes the entry belongs to (`"stand": "yellow"` or `"yellow,green"`, see [`crate::stands::MIXES`]); empty: any stand.
    stand: String,
    /// The bark's gain against the leaf grade's (default 1): `"bark": 0.6` darkens white boles.
    bark: f32,
    /// Only for placements in a closed wood (`"wood": true`, [`CLOSED_WOOD`]) or only outside one (`false`); absent: both.
    /// The woods' crowns and the open country's can take their own colouring of a model.
    wood: Option<bool>,
}

/// The gain and hue of each copy of a `"jitter": true` entry: neighbouring trees of one palette differ by a few percent.
const JITTER: [(f32, [f32; 3]); 3] = [(0.9, [1.03, 1., 0.96]), (1., [1., 1., 1.]), (1.1, [0.97, 1., 1.04])];

/// One shrub of a manifest: composed like the set's own shrubs, in `class`.
struct TsShrub {
    folder: String,
    node: Option<String>,
    tag: String,
    class: ShrubClass,
    grade: Option<[f32; 3]>,
    up_z: bool,
    /// The colour kept after the grade (default [`TS_DESAT`]), as a tree entry's `sat`.
    sat: f32,
}

/// An opt-in model set (`--tree-set FILE`): a JSON manifest of role -> models, replacing the fixed lists for the
/// roles it names. Without the flag the build is unchanged.
pub struct TreeSet {
    /// The folder manifest entries resolve under (`asset_dir`, else the tree-models folder).
    base: PathBuf,
    trees: Vec<TsTree>,
    plain: Vec<TsShrub>,
    bracken: Vec<TsShrub>,
    /// Hedge, bramble and scrub entries, composed in their shag tag.
    hedge: Vec<TsShrub>,
    neat: Vec<TsShrub>,
    fern: Vec<TsShrub>,
    bramble: Vec<TsShrub>,
    scrub: Vec<TsShrub>,
    /// `"base_grade": "dark"`: the base set's shrubs (the ones the manifest does not name) take [`dark_grade`].
    dark_base: bool,
    /// The share of conifer placements drawn as larch.
    larch_share: f64,
    /// The gain of a tree inside a stand ([`SHADE`] by default): the manifest's `shade`, one number.
    shade: f32,
    /// One CC-BY credit line per model folder, in manifest order.
    credits: Vec<String>,
}

/// A tree-set manifest: role -> models. See [`TreeSet::load`].
impl TreeSet {
    /// Reads a `--tree-set FILE` manifest (role -> models): trees resolve under `asset_dir` (beside the manifest) or
    /// `tree_models`; every named folder must exist and carry its `license.txt` credit.
    pub fn load(manifest: &Path, tree_models: &Path) -> Result<Self, String> {
        let name = manifest.display().to_string();
        let text = std::fs::read_to_string(manifest).map_err(|e| format!("{name}: {e}"))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))?;
        let obj = json.as_object().ok_or_else(|| format!("{name}: not an object"))?;
        let dir = manifest.parent().ok_or_else(|| format!("{name}: no parent folder"))?;
        let mut base = tree_models.to_path_buf();
        if let Some(a) = obj.get("asset_dir") {
            base = dir.join(a.as_str().ok_or_else(|| format!("{name}: asset_dir is not a string"))?);
        }
        if !base.is_dir() {
            return Err(format!("{}: no such asset folder", base.display()));
        }
        let mut set = Self {
            base,
            trees: Vec::new(),
            plain: Vec::new(),
            bracken: Vec::new(),
            hedge: Vec::new(),
            neat: Vec::new(),
            fern: Vec::new(),
            bramble: Vec::new(),
            scrub: Vec::new(),
            dark_base: obj.get("base_grade").and_then(|v| v.as_str()) == Some("dark"),
            larch_share: 0.15,
            shade: SHADE[0],
            credits: Vec::new(),
        };
        // (role, kind, default state, poplar, larch)
        let tree_roles: [(&str, Kind, TreeState, bool, bool); 6] = [
            ("conifer", Kind::Conifer, TreeState::Full, false, false),
            ("larch", Kind::Conifer, TreeState::Full, false, true),
            ("broadleaf", Kind::Broadleaf, TreeState::Full, false, false),
            ("bare", Kind::Broadleaf, TreeState::Bare, false, false),
            ("half", Kind::Broadleaf, TreeState::Half, false, false),
            ("poplar", Kind::Broadleaf, TreeState::Full, true, false),
        ];
        for (role, kind, state, poplar, larch) in tree_roles {
            if let Some(list) = obj.get(role) {
                let entries = list.as_array().ok_or_else(|| format!("{name}: {role} is not a list"))?;
                // A jittered entry stands in `JITTER.len()` gain-shifted copies; every entry's weight scales so shares hold.
                let jittered = |e: &serde_json::Value| e.get("jitter").and_then(|j| j.as_bool()) == Some(true);
                let spread = if entries.iter().any(jittered) { JITTER.len() as u64 } else { 1 };
                for e in entries {
                    let mut tree = set.parse_tree(&name, role, e, kind, state, poplar, larch)?;
                    if !jittered(e) {
                        tree.weight *= spread;
                        set.trees.push(tree);
                        continue;
                    }
                    let base = tree.grade.unwrap_or(match (kind, state) {
                        (Kind::Conifer, _) => GRADE_CONIFER,
                        (_, TreeState::Bare) => GRADE_BARE_TREE,
                        _ => GRADE_BROADLEAF,
                    });
                    for (i, (gain, hue)) in JITTER.iter().enumerate() {
                        let mut copy = tree.clone();
                        copy.grade = Some([0, 1, 2].map(|k| base[k] * gain * hue[k]));
                        copy.variant = format!("{}j{i}", tree.variant);
                        set.trees.push(copy);
                    }
                }
            }
        }
        // (role, class, default shag tag)
        let shrub_roles: [(&str, ShrubClass, &str); 7] = [
            ("shrub", ShrubClass::Plain, ""),
            ("bracken", ShrubClass::Bracken, "bracken"),
            ("hedge", ShrubClass::Shag, "shag"),
            ("neat", ShrubClass::Neat, "neat"),
            ("fern", ShrubClass::Fern, ""),
            ("bramble", ShrubClass::Shag, "shagbare"),
            ("scrub", ShrubClass::Shag, "shag"),
        ];
        for (role, class, tag) in shrub_roles {
            if let Some(list) = obj.get(role) {
                for e in list.as_array().ok_or_else(|| format!("{name}: {role} is not a list"))? {
                    let shrub = set.parse_shrub(&name, role, e, class, tag)?;
                    match class {
                        ShrubClass::Plain => &mut set.plain,
                        ShrubClass::Bracken => &mut set.bracken,
                        ShrubClass::Shag if role == "bramble" => &mut set.bramble,
                        ShrubClass::Shag if role == "scrub" => &mut set.scrub,
                        ShrubClass::Shag => &mut set.hedge,
                        ShrubClass::Neat => &mut set.neat,
                        ShrubClass::Fern => &mut set.fern,
                    }
                    .push(shrub);
                }
            }
        }
        if let Some(share) = obj.get("larch_share") {
            set.larch_share =
                share.as_f64().ok_or_else(|| format!("{name}: larch_share is not a number"))?.clamp(0., 1.);
        }
        if let Some(shade) = obj.get("shade") {
            set.shade = shade
                .as_f64()
                .filter(|s| (0.2..=1.5).contains(s))
                .ok_or_else(|| format!("{name}: shade is not a number from 0.2 to 1.5"))?
                as f32;
        }
        let mut known = vec!["asset_dir", "larch_share", "base_grade", "shade"];
        known.extend(tree_roles.iter().map(|r| r.0));
        known.extend(shrub_roles.iter().map(|r| r.0));
        for key in obj.keys() {
            if !known.contains(&key.as_str()) {
                return Err(format!("{name}: unknown role {key}"));
            }
        }
        // The plain shrubs tagged `yst` (an older manifest's yellow understorey, drawn by the dropped `--yellow-floor`) stay out.
        set.plain.retain(|s| s.tag != "yst");
        Ok(set)
    }

    /// One entry's shared fields (`path`, `node`, `grade`, `up`). Records the folder's credit.
    fn entry_head(
        &mut self,
        name: &str,
        role: &str,
        o: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<EntryHead, String> {
        let folder =
            o.get("path").and_then(|v| v.as_str()).ok_or_else(|| format!("{name}: {role} entry without path"))?;
        let grade = o
            .get("grade")
            .map(|v| {
                let g = v.as_array().ok_or_else(|| format!("{name}: {role} {folder}: grade is not a triple"))?;
                if g.len() != 3 || g.iter().any(|c| c.as_f64().is_none()) {
                    return Err(format!("{name}: {role} {folder}: grade is not a triple"));
                }
                Ok([
                    g[0].as_f64().unwrap_or(0.) as f32,
                    g[1].as_f64().unwrap_or(0.) as f32,
                    g[2].as_f64().unwrap_or(0.) as f32,
                ])
            })
            .transpose()?;
        let node = o
            .get("node")
            .map(|v| v.as_str().ok_or_else(|| format!("{name}: {role} {folder}: node is not a string")))
            .transpose()?
            .map(str::to_owned);
        let up_z = o.get("up").map(|v| v.as_str()).unwrap_or(Some("y"));
        if !matches!(up_z, Some("y") | Some("z")) {
            return Err(format!("{name}: {role} {folder}: up is neither y nor z"));
        }
        self.credit(name, role, folder)?;
        Ok((folder.to_owned(), node, grade, up_z == Some("z")))
    }

    /// One tree of a manifest role: [`entry_head`], plus `state`.
    #[allow(clippy::too_many_arguments)]
    fn parse_tree(
        &mut self,
        name: &str,
        role: &str,
        e: &serde_json::Value,
        kind: Kind,
        default: TreeState,
        poplar: bool,
        larch: bool,
    ) -> Result<TsTree, String> {
        let o = e.as_object().ok_or_else(|| format!("{name}: {role} entry is not an object"))?;
        let (folder, node, grade, up_z) = self.entry_head(name, role, o)?;
        let state = o
            .get("state")
            .map(|v| {
                v.as_str().and_then(TreeState::parse).ok_or_else(|| format!("{name}: {role} {folder}: unknown state"))
            })
            .transpose()?
            .unwrap_or(default);
        for key in o.keys() {
            if ![
                "path",
                "node",
                "weight",
                "state",
                "grade",
                "up",
                "cards_only",
                "sat",
                "row",
                "vertex_colour",
                "variant",
                "jitter",
                "stand",
                "bark",
                "wood",
            ]
            .contains(&key.as_str())
            {
                return Err(format!("{name}: {role} {folder}: unknown field {key}"));
            }
        }
        let weight = o
            .get("weight")
            .map(|v| v.as_u64())
            .unwrap_or(Some(1))
            .filter(|w| *w > 0)
            .ok_or_else(|| format!("{name}: {role} {folder}: weight is not a positive integer"))?;
        let cards_only = o
            .get("cards_only")
            .map(|v| v.as_bool())
            .unwrap_or(Some(false))
            .ok_or_else(|| format!("{name}: {role} {folder}: cards_only is not a bool"))?;
        let sat = match o.get("sat") {
            None => TS_DESAT,
            Some(v) => v
                .as_f64()
                .filter(|s| (0. ..=1.).contains(s))
                .ok_or_else(|| format!("{name}: {role} {folder}: sat is not a number from 0 to 1"))?
                as f32,
        };
        let back = match o.get("row").map(|v| v.as_str()) {
            None | Some(Some("any")) => false,
            Some(Some("back")) => true,
            _ => return Err(format!("{name}: {role} {folder}: row is neither any nor back")),
        };
        let vertex_colour = o
            .get("vertex_colour")
            .map(|v| v.as_bool())
            .unwrap_or(Some(false))
            .ok_or_else(|| format!("{name}: {role} {folder}: vertex_colour is not a bool"))?;
        let variant = o
            .get("variant")
            .map(|v| v.as_str().ok_or_else(|| format!("{name}: {role} {folder}: variant is not a string")))
            .transpose()?
            .unwrap_or_default()
            .to_owned();
        let stand = match o.get("stand").map(|v| v.as_str()) {
            None => String::new(),
            Some(Some(m)) if m.split(',').all(|m| crate::stands::MIXES.iter().any(|x| x.0 == m)) => m.to_owned(),
            _ => return Err(format!("{name}: {role} {folder}: stand is not one of the stand mixes")),
        };
        let bark = match o.get("bark") {
            None => 1.,
            Some(v) => v
                .as_f64()
                .filter(|b| (0.2..=1.5).contains(b))
                .ok_or_else(|| format!("{name}: {role} {folder}: bark is not a number from 0.2 to 1.5"))?
                as f32,
        };
        let wood = o
            .get("wood")
            .map(|v| v.as_bool().ok_or_else(|| format!("{name}: {role} {folder}: wood is not a bool")))
            .transpose()?;
        Ok(TsTree {
            folder,
            node,
            kind,
            state,
            poplar,
            larch,
            weight,
            grade,
            up_z,
            cards_only,
            sat,
            back,
            vertex_colour,
            variant,
            stand,
            bark,
            wood,
        })
    }

    fn parse_shrub(
        &mut self,
        name: &str,
        role: &str,
        e: &serde_json::Value,
        class: ShrubClass,
        default_tag: &str,
    ) -> Result<TsShrub, String> {
        let o = e.as_object().ok_or_else(|| format!("{name}: {role} entry is not an object"))?;
        let (folder, node, grade, up_z) = self.entry_head(name, role, o)?;
        for key in o.keys() {
            if !["path", "node", "tag", "grade", "up", "sat"].contains(&key.as_str()) {
                return Err(format!("{name}: {role} {folder}: unknown field {key}"));
            }
        }
        let sat = match o.get("sat") {
            None => TS_DESAT,
            Some(v) => v
                .as_f64()
                .filter(|s| (0. ..=1.).contains(s))
                .ok_or_else(|| format!("{name}: {role} {folder}: sat is not a number from 0 to 1"))?
                as f32,
        };
        let tag = o
            .get("tag")
            .map(|v| v.as_str().ok_or_else(|| format!("{name}: {role} {folder}: tag is not a string")))
            .transpose()?
            .unwrap_or(default_tag)
            .to_owned();
        Ok(TsShrub { folder, node, tag, class, grade, up_z, sat })
    }

    /// The `folder`'s CC-BY credit line from its `license.txt`.
    fn credit(&mut self, name: &str, role: &str, folder: &str) -> Result<String, String> {
        let dir = self.base.join(folder);
        if !dir.is_dir() {
            return Err(format!("{name}: {role} {folder}: no such folder under {}", self.base.display()));
        }
        // Our generated species models (Poly Haven CC0 bark, drawn leaves) carry `SOURCE.json` and need no credit line.
        if !dir.join("license.txt").is_file() && dir.join("SOURCE.json").is_file() {
            return Ok(String::new());
        }
        let path = dir.join("license.txt");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{name}: {role} {folder}: {}: {e}", path.display()))?;
        let line = text
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("This work is based on"))
            .ok_or_else(|| format!("{name}: {role} {folder}: license.txt names no work"))?;
        if !self.credits.iter().any(|c| c == line) {
            self.credits.push(line.to_owned());
        }
        Ok(line.to_owned())
    }

    /// The shrub classes with the manifest's roles filled in over `base` (unnamed roles keep `base`'s models).
    fn shrubs(&self, base: &ShrubSet) -> ShrubSet {
        let key = |e: &TsShrub| match &e.node {
            Some(node) => format!("{}/{}", e.folder, node),
            None => format!("{}/__scene__", e.folder),
        };
        let mut set = base.clone();
        if !self.plain.is_empty() {
            set.plain = self.plain.iter().map(key).collect();
        }
        if !self.bracken.is_empty() {
            set.bracken = self.bracken.iter().map(key).collect();
        }
        if !self.neat.is_empty() {
            set.neat = self.neat.iter().map(key).collect();
        }
        if !self.fern.is_empty() {
            set.fern = self.fern.iter().map(key).collect();
        }
        let hedge: Vec<(String, String)> = self.hedge.iter().map(|e| (key(e), e.tag.clone())).collect();
        let bramble: Vec<(String, String)> = self.bramble.iter().map(|e| (key(e), e.tag.clone())).collect();
        let scrub: Vec<(String, String)> = self.scrub.iter().map(|e| (key(e), e.tag.clone())).collect();
        if !hedge.is_empty() || !bramble.is_empty() || !scrub.is_empty() {
            set.shag = hedge.iter().chain(&bramble).chain(&scrub).cloned().collect();
        }
        if !self.bramble.is_empty() {
            set.cover_bramble = self.bramble.iter().map(|e| bush_name(&key(e), &e.tag)).collect();
        }
        if !self.scrub.is_empty() {
            set.cover_scrub = self.scrub.iter().map(|e| bush_name(&key(e), &e.tag)).collect();
        }
        set
    }

    /// The shrub classes the manifest names (loaded from its asset folder, not the shrub folder).
    fn overridden(&self) -> Vec<ShrubClass> {
        let mut classes = Vec::new();
        if !self.plain.is_empty() {
            classes.push(ShrubClass::Plain);
        }
        if !self.bracken.is_empty() {
            classes.push(ShrubClass::Bracken);
        }
        if !self.hedge.is_empty() || !self.bramble.is_empty() || !self.scrub.is_empty() {
            classes.push(ShrubClass::Shag);
        }
        if !self.neat.is_empty() {
            classes.push(ShrubClass::Neat);
        }
        if !self.fern.is_empty() {
            classes.push(ShrubClass::Fern);
        }
        classes
    }

    /// One CC-BY credit line per model folder, in manifest order.
    pub fn credits(&self) -> &[String] {
        &self.credits
    }

    /// The unit-fit parts of the manifest's `folder`/`node` (the whole scene where `node` is none). A named mesh loads
    /// as one, else its subtree; `up_z` meshes are authored Z-up. With `vertex_colour` the colour maps take the primitives'
    /// mean `COLOR_0` times that gain ([`vertex_coloured`]).
    fn ts_prims(
        &self,
        folder: &str,
        node: &Option<String>,
        up_z: bool,
        vertex_colour: Option<f32>,
    ) -> Result<(PathBuf, Vec<SourcePart>, f64, f64), String> {
        let path = manifest_gltf(&self.base, folder)?;
        let gltf = Gltf::open(&path)?;
        let mut prims = match node {
            Some(n) => match gltf.primitives(n) {
                Ok(p) => p.into_iter().map(scene_primitive).collect(),
                Err(_) => gltf.subtree(n)?,
            },
            None => gltf.scene()?,
        };
        recenter(&mut prims);
        if up_z {
            for p in &mut prims {
                for v in &mut p.positions {
                    *v = [v[0], v[2], -v[1]];
                }
                for n in &mut p.normals {
                    *n = [n[0], n[2], -n[1]];
                }
            }
        }
        let mut materials = gltf.materials.clone();
        if let Some(gain) = vertex_colour {
            for p in &mut prims {
                p.material = vertex_coloured(p, &mut materials, gain);
            }
        }
        let (parts, width, height) =
            source_parts_prims(&prims, &materials).map_err(|err| format!("{}: {err}", path.display()))?;
        Ok((path, parts, width, height))
    }

    /// Loads (or bakes) every tree entry into `models`: its cards twin always, its near model unless `cards_only`.
    fn load_into(
        &self,
        models: &mut Models,
        cache: &Path,
        detail: bool,
        mesh: bool,
        log: &dyn Fn(&str),
    ) -> Result<(), String> {
        // The entries are independent (their cache files are written atomically), so they are made in parallel; their log
        // lines are kept per entry and printed in list order, and the models are added in list order.
        let made: Vec<_> = {
            use rayon::prelude::*;
            self.trees
                .par_iter()
                .map(|e| {
                    let lines = std::sync::Mutex::new(Vec::<String>::new());
                    let log = |m: &str| lines.lock().unwrap_or_else(|x| x.into_inner()).push(m.to_owned());
                    let made = (|| -> Result<_, String> {
                        let key = match &e.node {
                            Some(node) => format!("ts:{}:{node}", e.folder),
                            None => format!("ts:{}:scene", e.folder),
                        };
                        let started = std::time::Instant::now();
                        let (path, mut parts, width, height) =
                            self.ts_prims(&e.folder, &e.node, e.up_z, e.vertex_colour.then_some(1.))?;
                        let vc = if e.vertex_colour { " vcol" } else { "" };
                        // The broadleaves' root flares are drawn pulled in towards the trunk (see [`pinch_flare`]): its own cache key.
                        // A base on stilt roots is pulled in instead (`rootflare::pull_stilts`): its own cache key.
                        let stilts = e.kind == Kind::Broadleaf
                            && crate::rootflare::pull_stilts(&mut parts, width, height, &|p| {
                                shared::Sampler::new(p).cut_out()
                            });
                        let flare = if e.kind == Kind::Broadleaf {
                            let stilts = if stilts { " stilts1" } else { "" };
                            format!(" flare{FLARE_VERSION}.{}{stilts}", crate::rootflare::VERSION)
                        } else {
                            String::new()
                        };
                        if e.kind == Kind::Broadleaf && !stilts {
                            pinch_flare(&mut parts, width, height);
                            crate::rootflare::root_flare(&mut parts, width, height, &|p| {
                                shared::Sampler::new(p).cut_out()
                            });
                        }
                        let stamp = format!(
                            "{} {:?} near{} upz{}{vc}{flare}",
                            cache_key(&path)?,
                            e.kind,
                            !e.cards_only,
                            e.up_z
                        );
                        let near_stamp = near_key(&stamp, detail, mesh);
                        // A cards-only entry keeps no near model: its parts stay empty, as a shrub's.
                        let near = e.cards_only.then(Vec::new).or_else(|| {
                            std::fs::read(near_path(cache, &key, detail, mesh))
                                .ok()
                                .and_then(|b| treemodel::from_bytes(&near_stamp, &b))
                        });
                        let reduced = if e.cards_only || !mesh {
                            Some(Vec::new())
                        } else {
                            read_reduced(cache, &key, &near_stamp)
                        };
                        let (p, crown) = bake(
                            &key,
                            &stamp,
                            &near_stamp,
                            cache,
                            &parts,
                            width,
                            height,
                            restore(cache, &key, &stamp),
                            near,
                            reduced,
                            started,
                            detail,
                            mesh,
                            &log,
                        )?;
                        let grade = e.grade.unwrap_or(match (e.kind, e.state) {
                            (Kind::Conifer, _) => GRADE_CONIFER,
                            (_, TreeState::Bare) => GRADE_BARE_TREE,
                            _ => GRADE_BROADLEAF,
                        });
                        let (keep, twigs) = match e.state {
                            TreeState::Full => (1., 0.),
                            TreeState::Half => (TS_HALF_KEEP, 0.6),
                            TreeState::Bare => (TS_BARE_KEEP, BARE_TWIGS),
                        };
                        let light = if e.kind == Kind::Conifer { CONIFER_LIGHT } else { CROWN_LIGHT };
                        let mut lit = crowned_lit(p, e.kind == Kind::Broadleaf, light);
                        if e.kind == Kind::Broadleaf {
                            let w = lit.atlas.0 as usize;
                            let seed = hash(key.bytes().chain(e.variant.bytes()).map(f64::from).sum(), 2.) % 100_000;
                            crown::clumped(&mut lit.atlas.2, w, seed, &leafy);
                        }
                        let full = (e.state != TreeState::Full && !e.cards_only)
                            .then(|| (lit.parts.clone(), lit.lod.reduced.clone()));
                        let mut p = thinned(lit, keep, twigs);
                        if e.state == TreeState::Bare {
                            let (w, h) = (p.atlas.0 as usize, p.atlas.1 as usize);
                            airy(&mut p.atlas.2, w, h, AIRY_KEEP);
                        }
                        let p = if e.kind == Kind::Broadleaf && !e.cards_only {
                            let salt = hash(key.bytes().chain(e.variant.bytes()).map(f64::from).sum(), 1.) % 100_000;
                            crate::crownmesh::toned(p, salt, e.state == TreeState::Full)
                        } else {
                            p
                        };
                        let mut p = graded_leaves_bark(p, grade, e.bark);
                        let w = p.atlas.0 as usize;
                        crown::bleed(&mut p.atlas.2, w, BLEED);
                        let mut p = desaturated(p, e.sat, 1.);
                        if e.state == TreeState::Bare && !e.cards_only {
                            p = halved(p);
                        }
                        // A full crown hides the twigs well inside it; half and bare crowns keep every twig.
                        if e.state == TreeState::Full && !e.cards_only {
                            let (w, h) = (p.width, p.height);
                            let dropped = treemodel::drop_inner_twigs(&mut p.parts, w, h, treemodel::MESH_TRUNK);
                            if dropped > 0 {
                                log(&format!(
                                    "tree-set {} {:?}: {dropped} inner twig triangles dropped",
                                    e.folder, e.variant
                                ));
                            }
                        }
                        if let Some((near, reduced)) = full {
                            log(&format!(
                                "haze {} {:?} near {} parts, reduced {}",
                                e.folder,
                                e.variant,
                                near.len(),
                                reduced.len()
                            ));
                            let salt = hash(key.bytes().chain(e.variant.bytes()).map(f64::from).sum(), 0.) % 1000;
                            crate::twighaze::add(
                                &mut p.parts,
                                &near,
                                p.width,
                                p.height,
                                twigs * NEAR_TWIGS,
                                NEAR_THICK,
                                NEAR_TWIG_TONE,
                                salt as f64,
                                NEAR_HAZE,
                            );
                            crate::twighaze::add(
                                &mut p.lod.reduced,
                                &reduced,
                                p.width,
                                p.height,
                                twigs * REDUCED_TWIGS,
                                REDUCED_THICK,
                                REDUCED_TWIG_TONE,
                                salt as f64,
                                REDUCED_HAZE,
                            );
                        }
                        log(&format!("tree-set {}: graded in {:.1} s", e.folder, started.elapsed().as_secs_f64()));
                        let name = if e.variant.is_empty() { key.clone() } else { format!("{key}#{}", e.variant) };
                        Ok((name, key, crown, p))
                    })();
                    (made, lines.into_inner().unwrap_or_else(|x| x.into_inner()))
                })
                .collect()
        };
        for (e, (made, lines)) in self.trees.iter().zip(made) {
            lines.iter().for_each(|l| log(l));
            let (name, key, crown, p) = made?;
            models.add_treeset(e.kind, &name, &key, crown, p, e.cards_only, self.shade);
        }
        let (short, median) = treemodel::short_trunks();
        log(&format!(
            "tree-set: {short} trunks baked so far stopped short of {} triangles, median {median}",
            treemodel::MESH_TRUNK
        ));
        Ok(())
    }

    /// Loads (or bakes) every shrub entry into `models`: composed like the set's own shrubs, in the manifest's grades.
    fn load_shrubs_into(
        &self,
        models: &mut Models,
        set: &ShrubSet,
        cache: &Path,
        mesh: bool,
        log: &dyn Fn(&str),
    ) -> Result<(), String> {
        let classes = [
            (&self.plain, ShrubClass::Plain, "plain"),
            (&self.bracken, ShrubClass::Bracken, "bracken"),
            (&self.hedge, ShrubClass::Shag, "hedge"),
            (&self.neat, ShrubClass::Neat, "neat"),
            (&self.fern, ShrubClass::Fern, "fern"),
            (&self.bramble, ShrubClass::Shag, "bramble"),
            (&self.scrub, ShrubClass::Shag, "scrub"),
        ];
        // The shaggy hedges' ragged composition for the showcase bushes' dense views (plain entries are leafy
        // bushes, not sparse twigs); base entries keep their own looks.
        let plain_look = Look { twigs: 40, ..shag("shag").unwrap_or(BOX) };
        for (entries, class, cls) in classes {
            for e in entries {
                debug_assert_eq!(e.class, class);
                let key = match &e.node {
                    Some(node) => format!("{}/{node}", e.folder),
                    None => format!("{}/__scene__", e.folder),
                };
                let rows: &[(f32, f32, &[f32])] = match class {
                    ShrubClass::Plain | ShrubClass::Shag => &SHRUB_ROWS,
                    ShrubClass::Bracken | ShrubClass::Fern => &BRACKEN_ROWS,
                    ShrubClass::Neat => &NEAT_ROWS,
                };
                let scaled = ts_rows(rows);
                let rows: Vec<(f32, f32, &[f32])> =
                    scaled.iter().map(|(lift, share, c)| (*lift, *share, c.as_slice())).collect();
                // Showcase views are dense enough to refill small holes (the bleed fills them): gappy compositions
                // leave copy-sized holes, like the set's own sparse views do. Trimmed boxes stay solid.
                let mut look = match class {
                    // Showcase bushes bake dense walls: leafy entries take the shaggy hedges' ragged composition.
                    ShrubClass::Plain => plain_look,
                    ShrubClass::Fern => TS_FERN_LOOK,
                    ShrubClass::Bracken => TS_BRACKEN_LOOK,
                    _ => shag(&e.tag).unwrap_or(BOX),
                };
                if !look.block {
                    look.gaps = look.gaps.max(0.3);
                }
                let name = bush_name(&key, &e.tag);
                let bush_key = format!("{name}#ts{cls}");
                let (chroma, gain) = if look.trimmed.is_some() { NEAT_CARD } else { (1., 1.) };
                let started = std::time::Instant::now();
                let (path, parts, width, height) =
                    self.ts_prims(&e.folder, &e.node, e.up_z, Some(SHRUB_COLOUR_GAIN))?;
                let grade = e.grade.unwrap_or_else(|| (set.grade)(&key, &e.tag));
                // A painted trimmed hedge's picture follows its species' colours, so they are part of the stamp.
                let stamp = format!(
                    "{} shrub{cls}{} upz{} grade{grade:?} ts{TS_COMPOSE} vcol{SHRUB_COLOUR_GAIN} {:?}",
                    cache_key(&path)?,
                    e.tag,
                    e.up_z,
                    look.trimmed
                );
                // The mesh (`--near-mesh`) of a trimmed box stays cards; the rest is the source plant, lit as the atlas is.
                let attach = |p: &mut Prototype| -> Result<(), String> {
                    if class == ShrubClass::Neat {
                        // Cards only: the prototype's own near model is the source plant ungraded (the manifest's grade
                        // reaches the atlas alone), which drew pale camouflage boxes beside the road (Chevron s 3960).
                        p.parts.clear();
                    } else if mesh {
                        let source = || Ok((parts.clone(), width, height));
                        shrub_mesh(p, cache, &bush_key, &stamp, grade, look.tint, source, log)?;
                    }
                    Ok(())
                };
                if let Some((mut p, _)) = restore(cache, &bush_key, &stamp) {
                    attach(&mut p)?;
                    models.add(Kind::Shrub, &name, desaturated(p, e.sat * chroma, gain));
                    continue;
                }
                let p = shared::prototype_styled(&parts, width, height, BRIGHTNESS, false, CARD_STYLE)
                    .ok_or_else(|| format!("{} has no extent", path.display()))?;
                let name = bush_name(&key, &e.tag);
                let mut p =
                    finish_shrub(cache, &bush_key, &stamp, started, &name, p, &parts, 0., grade, &rows, &look, log)?;
                attach(&mut p)?;
                models.add(Kind::Shrub, &name, desaturated(p, e.sat * chroma, gain));
            }
        }
        Ok(())
    }

    /// The placed tree of `t` from the manifest's entries (`None`: no entry covers it). Conifers take a larch entry for
    /// `larch_share`; broadleaves take their leaf state's entries, poplars preferring the poplar ones.
    #[allow(clippy::too_many_arguments)]
    fn place<'a>(
        &self,
        t: &TreePlacement,
        models: &'a Models,
        (density, spruce, closed): (usize, bool, bool),
        shaded: bool,
        reach: Reach,
        near: &dyn Fn(&TreePlacement, [f64; 3]) -> bool,
        blocks: &dyn Fn(&[[f64; 3]]) -> bool,
        ground: &dyn Fn(f64, f64) -> Option<f64>,
    ) -> Option<Placed<'a>> {
        let first = reach == Reach::First;
        if t.kind == Kind::Shrub || self.trees.is_empty() {
            return None;
        }
        // A fill conifer (canopy no crown reaches) is a guess from leaf-off returns under a closed canopy; the video's
        // woods are mostly broadleaves among the spruce, so a hashed share of them is drawn as broadleaves; a hand kind stays.
        let reclassed;
        let stand_wall = t.height >= WALL_CONIFER && density >= WOOD_NEIGHBOURS;
        let broad = if stand_wall || spruce {
            0.
        } else if t.fill {
            FILL_CONIFER_BROAD
        } else {
            OPEN_CONIFER_BROAD
        };
        let t = if t.kind == Kind::Conifer && !t.hand_kind && (hash(t.n, t.e) >> 32) % 100 < (broad * 100.) as u64 {
            let radius = if t.fill { (0.2 * t.height).clamp(2., 4.) } else { t.crown_radius.clamp(2., 5.) };
            reclassed = TreePlacement { kind: Kind::Broadleaf, crown_radius: radius, ..*t };
            &reclassed
        } else {
            t
        };
        let wood = t.fill || density >= WOOD_NEIGHBOURS;
        let stand = crate::stands::at(t.e, t.n, wood);
        // A hand broadleaf of `BIG_TREE` m or more outside a wood is a field giant the designer saw in leaf: it draws by the
        // survey's solitary rule below. By the position's roll the 20 m hand oak at Theux 4.49 km drew bare, its
        // species' broadest bare model a claw-rooted scan, where the video has a full oak over the lane.
        let giant;
        let t = if t.source == crate::trees::Source::Added && t.kind == Kind::Broadleaf && t.height >= BIG_TREE && !wood
        {
            giant = TreePlacement { source: crate::trees::Source::Solitary, ..*t };
            &giant
        } else {
            t
        };
        // A lone field giant ([`crate::solitary`]) is the video's dark full oak, whatever its stand.
        let solitary = t.source == crate::trees::Source::Solitary;
        let follows = !solitary && (hash(t.n, t.e) >> 50) % 100 < crate::stands::FOLLOW;
        // Conifers keep their needles: every conifer placement takes the full families. A broadleaf takes its leaf state's:
        // the video's November is about half full crowns, the rest half-leafed and bare twigs, in the open and in the
        // woods alike (sweep-7 drew woods 70 % full, and dense orange at that).
        let state = if t.kind == Kind::Conifer {
            TreeState::Full
        } else if let Some(leaves) = t.leaves {
            match leaves {
                rbr_stage_edits::Leaves::Full => TreeState::Full,
                rbr_stage_edits::Leaves::Half => TreeState::Half,
                rbr_stage_edits::Leaves::Bare => TreeState::Bare,
            }
        } else if solitary {
            TreeState::Full
        } else {
            // The video survey's shares: about 48 % full, 10 % half, 42 % bare, the small crowns of hedgerows and
            // roadsides barer; a tall tree beside the road may be bare (the video's giants are).
            let mut weights: [u64; 3] = match () {
                _ if t.source == crate::trees::Source::Hedge => HEDGEROW_STATES,
                _ if t.height < SMALL_CROWN => [4, 1, 4],
                _ => [5, 1, 4],
            };
            let woods = |w: [u64; 3]| if wood { [w[0] * 2, w[1], w[2].div_ceil(2)] } else { w };
            // A stand shares its leaf state: its trees take the stand's weighting.
            if follows && t.height >= SMALL_CROWN {
                weights = crate::stands::MIXES[stand.mix].2;
            }
            // The woods are in leaf: the video's stands are full crowns with a bare birch group now and then.
            weights = woods(weights);
            // A crown of the first row is the near view of the road: in leaf or half, never bare twigs on a grey trunk
            // where the video has green crowns (Chevron s8523 left, a 27.5 m oak 10 m off; s10472 right; Theux s2785-2828
            // both sides, 15 of the 22 broadleaves within 14 m bare). A hedgerow's trees and small crowns keep their share.
            if reach == Reach::First && t.height >= SMALL_CROWN && t.source != crate::trees::Source::Hedge {
                weights[2] = 0;
            }
            [TreeState::Full, TreeState::Half, TreeState::Bare][pick_by(hash(t.n, t.e) >> 8, &weights)]
        };
        let open = !t.fill && density < WOOD_NEIGHBOURS;
        let poplar = poplar_for(t, open, density) && self.trees.iter().any(|e| e.poplar && e.state == state);
        let larch = t.kind == Kind::Conifer
            && !stand_wall
            && self.trees.iter().any(|e| e.larch)
            && stand.larch_roll < 2. * self.larch_share
            && (hash(t.e, t.n) >> 40) % 100 < 50;
        let of = |state: TreeState, named: Option<&str>| -> Vec<&TsTree> {
            self.trees
                .iter()
                .filter(|e| {
                    e.kind == t.kind
                        && e.state == state
                        && e.larch == larch
                        && e.poplar == poplar
                        && !(first && e.back)
                        && e.wood.is_none_or(|w| w == closed)
                        && named.is_none_or(|word| e.named(word))
                })
                .collect()
        };
        // A tree a hand entry names takes the manifest's models of that species: in its leaf state where one is, else
        // in one with less leaf, never more (an ash the manifest has in leaf only stood in summer leaf in November,
        // Theux 8.1 km); a species the manifest lacks so takes any, as an unnamed tree.
        let barer: &[TreeState] = match state {
            TreeState::Full => &[TreeState::Full, TreeState::Half, TreeState::Bare],
            TreeState::Half => &[TreeState::Half, TreeState::Bare],
            TreeState::Bare => &[TreeState::Bare],
        };
        let named = t.species.word().and_then(|word| barer.iter().map(|&s| of(s, Some(word))).find(|f| !f.is_empty()));
        let families = named.unwrap_or_else(|| of(state, None));
        if families.is_empty() {
            return None;
        }
        // One entry per family (the shaded twin in a stand): the manifest's models share each placement's 40 m
        // cell, like the default tints.
        let mut groups: Vec<Vec<&Entry>> = Vec::new();
        let mut picked: Vec<&TsTree> = Vec::new();
        for fam in &families {
            let stem = match &fam.node {
                Some(node) => format!("ts:{}:{node}", fam.folder),
                None => format!("ts:{}:scene", fam.folder),
            };
            let stem = if fam.variant.is_empty() { stem } else { format!("{stem}#{}", fam.variant) };
            let group: Vec<&Entry> = models
                .entries
                .iter()
                .filter(|e| e.dark == shaded && e.key.strip_suffix("!dark").unwrap_or(&e.key) == stem)
                .collect();
            if !group.is_empty() {
                groups.push(group);
                picked.push(fam);
            }
        }
        if groups.is_empty() {
            return None;
        }
        // A tree of its stand takes the entries of the stand's mix (the untagged ones too), the rest any. Done before the
        // size narrowing below, which would otherwise hand every tall tree the broadest model (a dome oak) in any stand.
        let mix = crate::stands::MIXES[stand.mix].0;
        let of_stand: Vec<usize> = (0..picked.len())
            .filter(|&i| picked[i].stand.is_empty() || picked[i].stand.split(',').any(|m| m == mix))
            .collect();
        if follows && !of_stand.is_empty() {
            groups = of_stand.iter().map(|&i| groups[i].clone()).collect();
            picked = of_stand.iter().map(|&i| picked[i]).collect();
        }
        // A conifer of `MATURE_CONIFER` m or more outside a young plantation is a mature broad tree, not a
        // plantation column: it takes the broadest family (sweep-7 drew the narrow nursery spruces as cypress
        // columns at d08000/d10500 and d01000; sweep-6's broad fir had no such spikes). Shorter ones keep the
        // narrow nursery spruces (young plantations read right).
        if t.kind == Kind::Conifer && t.height >= MATURE_CONIFER && !larch && groups.len() > 1 {
            let widest = groups.iter().map(|g| g[0].span * g[0].fill).fold(0., f64::max);
            let keep: Vec<usize> =
                (0..groups.len()).filter(|&i| groups[i][0].span * groups[i][0].fill >= 0.8 * widest).collect();
            if !keep.is_empty() {
                groups = keep.iter().map(|&i| groups[i].clone()).collect();
                picked = keep.iter().map(|&i| picked[i]).collect();
            }
        }
        let z = ground(t.e, t.n)?;
        let z = if t.kind == Kind::Broadleaf {
            z - (t.height * ROOT_SINK + gradient(t, ground) * ROOT_REACH).min(t.height * ROOT_MAX)
        } else {
            z
        };
        let z = z - foot_sink(t, ground);
        // The LiDAR crown of a conifer under a closed canopy is a sliver of the real crown (a 25 m spruce comes out
        // 5 m across and draws as a cypress column): the drawn crown is at least `CONIFER_ASPECT` of the height.
        let widened;
        let t = if t.kind == Kind::Conifer && t.crown_radius < CONIFER_ASPECT * t.height {
            widened = TreePlacement { crown_radius: CONIFER_ASPECT * t.height, ..*t };
            &widened
        } else {
            t
        };
        let dims: Vec<_> = groups.iter().map(|g| (g[0].height, g[0].span * g[0].fill)).collect();
        let allowed = narrow(t, &groups, &dims, reach == Reach::Distant);
        let weights: Vec<u64> = allowed.iter().map(|&i| picked[i].weight).collect();
        let variant = allowed[pick_by(hash(t.e, t.n) >> 8, &weights)];
        let (_, size, width, angle) = choose_within(t, &[dims[variant]], TS_CONIFER_WIDTH);
        let width = if t.kind == Kind::Broadleaf && groups[variant][0].crown_base >= TALL_BASE {
            width.min(STEM_WIDTH)
        } else {
            width
        };
        Some(finish(
            t,
            z,
            groups[variant][0],
            size,
            width,
            angle,
            near,
            blocks,
            models,
            reach == Reach::Distant,
            stand_wall,
            ground,
        ))
    }
}

/// The prototype's name of the shrub model `key` composed with `tag` (the plain name untagged).
fn bush_name(key: &str, tag: &str) -> String {
    if tag.is_empty() {
        key.to_owned()
    } else {
        format!("{key}#{tag}")
    }
}

/// A [`Primitive`] as a [`ScenePrimitive`] (no vertex colours, its own material).
/// A new material for `p`: its own colour map times the mean of the primitive's `COLOR_0` (the pack's autumn leaf and bark
/// colours; the map itself is white or grey), times `gain`. The primitive's material where it has no vertex colours.
fn vertex_coloured(p: &ScenePrimitive, materials: &mut Vec<Material>, gain: f32) -> Option<usize> {
    let (Some(m), false) = (p.material, p.colours.is_empty()) else { return p.material };
    let n = p.colours.len() as f32;
    let mean: [f32; 3] = std::array::from_fn(|k| gain * p.colours.iter().map(|c| c[k]).sum::<f32>() / n);
    let mut material = materials[m].clone();
    if let Some((_, _, rgba)) = &mut material.albedo {
        for texel in rgba.chunks_exact_mut(4) {
            (0..3).for_each(|k| texel[k] = (f32::from(texel[k]) * mean[k]).round().min(255.) as u8);
        }
    }
    materials.push(material);
    Some(materials.len() - 1)
}

fn scene_primitive(p: Primitive) -> ScenePrimitive {
    ScenePrimitive {
        positions: p.positions,
        normals: p.normals,
        uvs: p.uvs,
        colours: Vec::new(),
        indices: p.indices,
        material: Some(p.material),
    }
}

/// The candidate pool narrowed for a tall broadleaf: it takes the broadest model ([`BIG_TREE`]), one in [`BIG_OTHER`]
/// any, and over [`TALL_BROADLEAF`] m the models whose crown starts over [`TALL_BASE`]. Indices into `candidates`.
fn narrow(t: &TreePlacement, candidates: &[Vec<&Entry>], dims: &[(f64, f64)], distant: bool) -> Vec<usize> {
    // A tall broadleaf takes the broadest model ([`BIG_TREE`]), one in [`BIG_OTHER`] any.
    let solitary = t.source == crate::trees::Source::Solitary;
    let broad: Vec<usize> =
        if t.kind == Kind::Broadleaf && t.height >= BIG_TREE && (solitary || !hash(t.n, t.e).is_multiple_of(BIG_OTHER))
        {
            // A lone giant takes the broadest model alone.
            let widest = candidates.iter().map(|g| g[0].span * g[0].fill).fold(0., f64::max);
            let share = if solitary { 0.95 } else { 0.8 };
            (0..candidates.len()).filter(|&i| dims[i].1 >= share * widest).collect()
        } else {
            Vec::new()
        };
    let mut allowed = if broad.is_empty() { (0..candidates.len()).collect() } else { broad };
    if t.kind == Kind::Broadleaf && distant {
        // A slope's canopy is crowns that meet: the models with a long bare bole (the forest photo cards, a pole and a small cap)
        // read as pale lollipops across a valley.
        let low: Vec<usize> = allowed.iter().copied().filter(|&i| candidates[i][0].crown_base < TALL_BASE).collect();
        if !low.is_empty() {
            allowed = low;
        }
    } else if is_tall(t) {
        let high: Vec<usize> = allowed.iter().copied().filter(|&i| candidates[i][0].crown_base >= TALL_BASE).collect();
        let high = if high.is_empty() {
            (0..candidates.len()).filter(|&i| candidates[i][0].crown_base >= TALL_BASE).collect()
        } else {
            high
        };
        if !high.is_empty() {
            allowed = high;
        }
    }
    allowed
}

/// The tree-set's November desaturation: the showcase photos are shot in vivid summer colour, and a gain keeps
/// their hue; this pulls each texel toward its luma, keeping `keep` of its colour. Only the tree-set path uses it.
pub const TS_DESAT: f32 = 0.3;

/// Pulls the texels of `p`'s atlas and near-model textures toward grey. Only the tree-set path uses it.
/// `p`'s card atlas at half the side (2 x 2 boxes, colours weighted by coverage): a bare crown's cards are mostly clear, so
/// a quarter of the texels carry them, and the atlas is a quarter of the size.
fn halved(mut p: Prototype) -> Prototype {
    let (w, h, rgba) = &p.atlas;
    let (w, h) = (*w as usize, *h as usize);
    if w < 2 || h < 2 || w % 2 != 0 || h % 2 != 0 {
        return p;
    }
    let mut out = Vec::with_capacity(rgba.len() / 4);
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            let (mut sum, mut alpha) = ([0u32; 3], 0u32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let t = &rgba[((2 * y + dy) * w + 2 * x + dx) * 4..][..4];
                (0..3).for_each(|k| sum[k] += u32::from(t[k]) * u32::from(t[3]));
                alpha += u32::from(t[3]);
            }
            let a = alpha.max(1);
            out.extend([sum[0] / a, sum[1] / a, sum[2] / a].map(|v| v as u8));
            out.push((alpha / 4) as u8);
        }
    }
    p.atlas = ((w / 2) as u32, (h / 2) as u32, out);
    p
}

/// `p`'s textures with `keep` of their chroma, times `gain`.
fn desaturated(mut p: Prototype, keep: f32, gain: f32) -> Prototype {
    let textures = std::iter::once(&mut p.atlas)
        .chain(p.parts.iter_mut().chain(p.lod.reduced.iter_mut()).map(|part| &mut part.texture));
    for (_, _, rgba) in textures {
        for texel in rgba.chunks_exact_mut(4) {
            if texel[3] == 0 {
                continue;
            }
            let m = 0.2126 * f32::from(texel[0]) + 0.7152 * f32::from(texel[1]) + 0.0722 * f32::from(texel[2]);
            (0..3).for_each(|k| {
                texel[k] = (gain * (m + (f32::from(texel[k]) - m) * keep)).round().clamp(0., 255.) as u8;
            });
        }
    }
    p
}

/// The index `bits` picks from `weights`; an empty total picks the first.
fn pick_by(bits: u64, weights: &[u64]) -> usize {
    let mut pick = bits % weights.iter().sum::<u64>().max(1);
    for (i, w) in weights.iter().enumerate() {
        if pick < *w {
            return i;
        }
        pick -= *w;
    }
    0
}

/// The glTF file of `folder` under `base`: `folder_1k.gltf` (Poly Haven), `standard/*_nonUE.gltf` (Quixel) or
/// `scene.gltf`/`scene.glb` (a plain folder, as the showcase packs ship).
fn manifest_gltf(base: &Path, folder: &str) -> Result<PathBuf, String> {
    let dir = base.join(folder);
    let leaf = Path::new(folder).file_name().map_or(folder.to_owned(), |n| n.to_string_lossy().into_owned());
    let first = dir.join(format!("{leaf}_1k.gltf"));
    if first.is_file() {
        return Ok(first);
    }
    let standard = dir.join("standard");
    if let Ok(files) = std::fs::read_dir(&standard) {
        let mut files: Vec<PathBuf> = files
            .filter_map(|f| f.ok().map(|f| f.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "gltf"))
            .collect();
        files.sort();
        files.retain(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with("_nonUE.gltf")));
        if let Some(path) = files.into_iter().next() {
            return Ok(path);
        }
    }
    let scene = dir.join("scene.gltf");
    if scene.is_file() {
        return Ok(scene);
    }
    let binary = dir.join("scene.glb");
    if binary.is_file() {
        return Ok(binary);
    }
    Err(format!("{}: no glTF file", dir.display()))
}

/// Recentres `prims` on its bounding box in x and z, keeping y. True where it moved.
fn recenter(prims: &mut [ScenePrimitive]) -> bool {
    let (mut x, mut z) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
    for p in prims.iter() {
        for v in &p.positions {
            (x, z) = ([x[0].min(v[0]), x[1].max(v[0])], [z[0].min(v[2]), z[1].max(v[2])]);
        }
    }
    let (cx, cz) = ((x[0] + x[1]) / 2., (z[0] + z[1]) / 2.);
    if cx.abs().max(cz.abs()) < 1e-6 {
        return false;
    }
    for p in prims.iter_mut() {
        for v in &mut p.positions {
            v[0] -= cx;
            v[2] -= cz;
        }
    }
    true
}

/// The near model's trunk part: the classic 2 x 2 flat colour or the detailed bark atlas (all opaque; the foliage
/// atlas always has cut-out texels). `None` where it has no trunk.
fn trunk_part(proto: &Prototype) -> Option<&shared::ModelPart> {
    proto.parts.iter().find(|p| {
        p.texture.0 != crate::twighaze::TILE && (p.texture.0 == 2 || p.texture.2.chunks_exact(4).all(|t| t[3] == 255))
    })
}

/// The trunk's median triangle edge (m) at a size of 1: [`trunk_part`], scaled by the prototype's width and height.
fn trunk_edge(proto: &Prototype) -> f64 {
    let Some(part) = trunk_part(proto) else {
        return 0.;
    };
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

/// Trees (not shrubs) in the 3 x 3 cells of 10 m about a tree, itself included: the stand's density where it stands. A
/// hedgerow's own trees ([`crate::trees::Source::Hedge`]) count for one another only: a row grown out beside a field oak
/// is no wood (Chevron s 11054: a 31.7 m oak beside a hazel row drew as a stand's thin leaning stem).
fn stand_density(trees: &[TreePlacement]) -> impl Fn(&TreePlacement) -> usize {
    let all = neighbours(trees, |t| t.kind != Kind::Shrub);
    let grown = neighbours(trees, |t| t.kind != Kind::Shrub && t.source != crate::trees::Source::Hedge);
    move |t| if t.source == crate::trees::Source::Hedge { all(t) } else { grown(t) }
}

/// The survey's placements with every conifer outside a conifer stand ([`CONIFER_STAND`]) a broadleaf, and how many
/// turned. A turned crown is at least a fill broadleaf's (0.2 of the height, 2-4 m): a conifer's crown is narrow (the fill
/// gives it 0.12 h), and the hand re-kinds of 19-29 m trees drew 4.5-6 m crowns. Run on the survey's trees before the
/// hand edits (`cli`), so a hand kind still wins; a placement with a hand kind already is left as it is.
pub fn conifers_in_stands(trees: Vec<TreePlacement>) -> (Vec<TreePlacement>, usize) {
    let crowns = neighbours(&trees, |t| !t.fill && t.kind != Kind::Shrub);
    let conifers = neighbours(&trees, |t| !t.fill && t.kind == Kind::Conifer);
    let stand = |t: &TreePlacement| {
        let c = conifers(t);
        c >= CONIFER_STAND.0 && c as f64 >= CONIFER_STAND.1 * crowns(t) as f64
    };
    let turn: Vec<bool> = trees.iter().map(|t| t.kind == Kind::Conifer && !t.hand_kind && !stand(t)).collect();
    let turned = turn.iter().filter(|&&b| b).count();
    let broadleaf = |t: TreePlacement| TreePlacement {
        kind: Kind::Broadleaf,
        crown_radius: t.crown_radius.max((0.2 * t.height).clamp(2., 4.)),
        ..t
    };
    let trees = trees.into_iter().zip(turn).map(|(t, turn)| if turn { broadleaf(t) } else { t }).collect();
    (trees, turned)
}

/// [`stand_density`] over the trees that pass `keep`.
fn neighbours(trees: &[TreePlacement], keep: fn(&TreePlacement) -> bool) -> impl Fn(&TreePlacement) -> usize {
    neighbours_in(trees, 10., 1, keep)
}

/// The trees that pass `keep` in the cells of `size` m within `span` cells of a tree (itself included).
fn neighbours_in(
    trees: &[TreePlacement],
    size: f64,
    span: i64,
    keep: fn(&TreePlacement) -> bool,
) -> impl Fn(&TreePlacement) -> usize {
    let cell = move |v: f64| (v / size).floor() as i64;
    let mut count: HashMap<(i64, i64), usize> = HashMap::new();
    for t in trees.iter().filter(|t| keep(t)) {
        *count.entry((cell(t.e), cell(t.n))).or_default() += 1;
    }
    move |t| {
        let (x, y) = (cell(t.e), cell(t.n));
        (x - span..=x + span)
            .flat_map(|i| (y - span..=y + span).map(move |j| (i, j)))
            .filter_map(|c| count.get(&c))
            .sum()
    }
}

/// How far up a tree (0..1 of its height) its crown should start: a spruce's reaches near the ground, a broadleaf stands
/// on a bole.
fn crown_start(t: &TreePlacement, distant: bool, wall: bool) -> f64 {
    match t.kind {
        Kind::Conifer if wall => WALL_START,
        Kind::Conifer => CROWN_START.0,
        Kind::Broadleaf if distant => DISTANT_START,
        Kind::Broadleaf if is_tall(t) => TALL_START,
        Kind::Broadleaf => CROWN_START.1,
        Kind::Shrub => 0.,
    }
}

/// `(size, sink)`: the model's scale to the tree's height `t.height` with its foliage lowered to [`crown_start`]: the
/// model scaled up by `(1 - start) / (1 - base)` and sunk until its top is at the height, so the bole below the foliage
/// is shorter and the crown larger. Unchanged where the model's foliage starts at or under that already.
fn crown_fit(t: &TreePlacement, e: &Entry, size: f64, distant: bool, wall: bool) -> (f64, f64) {
    let (start, base) = (crown_start(t, distant, wall), e.crown_base);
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
                species: Default::default(),
                source: Source::Lidar,
                hand_kind: false,
                leaves: None,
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
    let mut models = Models {
        entries: Vec::new(),
        prototypes: HashMap::new(),
        fills: HashMap::new(),
        hedges: None,
        treeset: None,
        shrub_set: polyhaven_shrubs(),
        used_treeset: std::sync::atomic::AtomicBool::new(false),
    };
    let p = shared::prototype_cards(&[quad(1.)], 6., 18., 1.).unwrap();
    models.add(Kind::Conifer, "synthetic/conifer", p.clone());
    models.add(Kind::Broadleaf, "synthetic/broadleaf", p);
    models
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_white_map_takes_its_mean_vertex_colour_times_the_gain() {
        let white = rbr_btb_writer::gltf::Material {
            name: "leaves".into(),
            albedo: Some((1, 1, vec![228, 228, 226, 255])),
            cut: None,
            factor: [1.; 4],
            masked: true,
        };
        let prim = |colours: Vec<[f32; 4]>| rbr_btb_writer::gltf::ScenePrimitive {
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            colours,
            indices: Vec::new(),
            material: Some(0),
        };
        let mut materials = vec![white];
        let autumn = prim(vec![[0.4, 0.3, 0.1, 1.], [0.5, 0.35, 0.14, 1.]]);
        let at = super::vertex_coloured(&autumn, &mut materials, super::SHRUB_COLOUR_GAIN).unwrap();
        let texel = |m: &[rbr_btb_writer::gltf::Material], i: usize| m[i].albedo.as_ref().unwrap().2[..4].to_vec();
        let g = super::SHRUB_COLOUR_GAIN;
        let want = [0.45, 0.325, 0.12].map(|c: f32| (228. * c * g).round() as u8);
        assert_eq!(texel(&materials, at), vec![want[0], want[1], want[2], 255]);
        // No vertex colours: the material as it is.
        assert_eq!(super::vertex_coloured(&prim(Vec::new()), &mut materials, g), Some(0));
        assert_eq!(texel(&materials, 0), vec![228, 228, 226, 255]);
    }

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
            species: Default::default(),
            source: Source::Lidar,
            hand_kind: false,
            leaves: None,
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
            lod: Default::default(),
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
            lod: Default::default(),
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
            species: Default::default(),
            source: Source::Lidar,
            hand_kind: false,
            leaves: None,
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
            cards_only: false,
            cuts: Vec::new(),
            inner: String::new(),
            star: String::new(),
        };
        let t = tree(0., 0., 15., 3., Kind::Broadleaf);
        // Foliage from 0.5 of the model; wanted from 0.3: scaled by 0.7/0.5, the top still at 15 m.
        let (size, sink) = crown_fit(&t, &e(0.5), 1.5, false, false);
        assert!((size - 2.1).abs() < 1e-9 && (sink - (2.1 * 10. - 15.)).abs() < 1e-9);
        // The foliage then starts at 0.3 of the tree: (0.5 * 21 - 6) / 15.
        assert!(((0.5 * size * 10. - sink) / 15. - 0.3).abs() < 1e-9);
        // Already low: untouched.
        assert_eq!(crown_fit(&t, &e(0.2), 1.5, false, false), (1.5, 0.));
        // A tall broadleaf keeps a model whose foliage starts at 0.44: no enlarging to 0.3.
        assert_eq!(crown_fit(&tree(0., 0., 30., 3., Kind::Broadleaf), &e(0.44), 3., false, false), (3., 0.));
        // A stand's conifer is dark to the ground: its foliage starts at `WALL_START` of the tree, not the lone tree's 0.12.
        let c = tree(0., 0., 30., 4., Kind::Conifer);
        for (wall, start) in [(true, WALL_START), (false, CROWN_START.0)] {
            let (size, sink) = crown_fit(&c, &e(0.3), 3., false, wall);
            assert!(((0.3 * size * 10. - sink) / 30. - start).abs() < 1e-9);
        }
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
        TreePlacement {
            e,
            n,
            ground_z: 0.,
            height,
            crown_radius,
            kind,
            fill: false,
            cover: Default::default(),
            species: Default::default(),
            source: Source::Lidar,
            hand_kind: false,
            leaves: None,
        }
    }

    #[test]
    fn poplars_stand_alone_or_in_pairs_never_in_a_stand() {
        let slender = tree(0., 0., 18., 2., Kind::Broadleaf);
        assert!(poplar_for(&slender, true, 1));
        assert!(poplar_for(&slender, true, 2));
        assert!(!poplar_for(&slender, true, 3));
        assert!(!poplar_for(&slender, true, 10));
        assert!(!poplar_for(&slender, false, 1));
        assert!(!poplar_for(&tree(0., 0., 18., 6., Kind::Broadleaf), true, 1));
        assert!(!poplar_for(&tree(0., 0., 18., 2., Kind::Conifer), true, 1));
    }

    #[test]
    fn a_model_is_poly_havens_1k_gltf_or_a_quixel_plants_non_unreal_export() {
        let dir = rbr_btb_writer::gltf::tests::temp_dir("model-file");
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
    fn the_static_shrub_set_names_each_class_and_every_model_has_a_grade() {
        let set = polyhaven_shrubs();
        assert!(!set.plain.is_empty() && !set.bracken.is_empty() && !set.shag.is_empty() && !set.neat.is_empty());
        let keys =
            set.plain.iter().chain(set.bracken.iter()).chain(set.neat.iter()).chain(set.shag.iter().map(|(k, _)| k));
        for key in keys {
            assert!(key.contains('/') && (set.grade)(key, "").iter().all(|g| *g > 0.));
        }
        assert!(set.shag.iter().all(|(_, tag)| shag(tag).is_some()));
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
    fn a_lane_tree_keeps_its_place_and_crown_and_loses_its_low_boughs_over_the_lane() {
        // An 18 m tree, 6 m wide: a trunk on the axis, low boughs (2.7 m up) on all four sides, a crown over them.
        let bough =
            |x: f32, z: f32, y: f32| [[x, y - 0.05, z], [x + 0.02, y + 0.05, z], [x - 0.02, y + 0.05, z + 0.02]];
        let mut leaves = Vec::new();
        for (x, z, y) in [(0.6, 0., 0.15), (-0.6, 0., 0.15), (0., 0.6, 0.15), (0., -0.6, 0.15), (0.6, 0., 0.8)] {
            leaves.extend(bough(x, z, y));
        }
        let part = |texture: Image, positions: Vec<[f32; 3]>| shared::ModelPart {
            texture,
            normals: vec![[0., 1., 0.]; positions.len()],
            uvs: vec![[0., 0.]; positions.len()],
            indices: (0..positions.len() as u16).collect(),
            positions,
        };
        let trunk = vec![[0.03, 0.05, 0.], [-0.03, 0.05, 0.], [0., 0.07, 0.03]];
        let mut p = shared::prototype_cards(&[quad(1.)], 6., 18., 1.).unwrap();
        p.parts = vec![part((2, 2, vec![255; 16]), trunk), part((1, 1, vec![0; 4]), leaves)];
        // Its cards: a crossed pair of opaque pictures 32 texels square, the unit mesh's width and height.
        (p.atlas, p.lod.cards, p.radius, p.low, p.high) = ((64, 32, vec![255; 64 * 32 * 4]), 2, 1., 0., 1.);
        let mut models = synthetic();
        models.add(Kind::Broadleaf, "m/broadleaf", p.clone());
        // The road east of the trunk from 0.5 m, at the trunk's height: nothing of it under 3 m over the asphalt.
        let blocks = |v: &[[f64; 3]]| v.iter().any(|v| v[0] > 0.5 && v[2] < 103.);
        let stands = Placed { model: "m/broadleaf~cards", position: [0., 0., 100.], size: 1., width: 1., angle: 1. };
        let east = |_: [f64; 2]| Some([-1., 0.]);
        let mut placed = stands;
        assert_eq!(models.unblock(&mut placed, &east, &|_, _| Some(100.), &blocks, true, Some(100.)), Unblocked::Cut);
        // It stands where it stood, turned with its `+x` east, cut to 3.8 m: level 4 of 16 (4.5 m).
        assert_eq!((placed.position, placed.size, placed.width), (stands.position, 1., 1.));
        assert_eq!((placed.model, placed.angle), ("m/broadleaf^cut4", 0.));
        let drawn = models.banded_prototype(placed.model).unwrap();
        let v = vertices(&placed, &drawn);
        assert!(!blocks(&v));
        // The trunk, the crown over the lane and the low boughs west, north and south stay; only the east bough goes.
        assert_eq!(drawn.parts.len(), 2);
        assert_eq!(drawn.parts[1].indices.len(), 12);
        assert!(v.iter().any(|v| v[0] > 1.5 && v[2] > 110.) && v.iter().any(|v| v[0] < -1.5 && v[2] < 103.));
        assert!([1., -1.].iter().all(|side| v.iter().any(|v| v[1] * side > 1.5 && v[2] < 103.)));
        // Its cards agree: the first card's east half is clear under the cut, its west half and the crossed card are not.
        let full = crossed_pair(&p);
        let (w, h, rgba) = &drawn.atlas;
        let (view, h) = (*w as usize / 2, *h as usize);
        let alpha = |atlas: &[u8], x: usize, y: usize| atlas[(y * 2 * view + x) * 4 + 3];
        let low = h - 1 - h / 16;
        let texels = [(view * 7 / 8, low), (view / 8, low), (view * 7 / 8, h / 8), (view + view * 7 / 8, low)];
        assert!(texels.iter().all(|&(x, y)| alpha(&full.atlas.2, x, y) > 0));
        assert_eq!(texels.map(|(x, y)| alpha(rgba, x, y) > 0), [false, true, true, true]);
        // A main road's tree (no turn) is never cut, nor a tree that would lose more than half its height (7.2 m tall).
        for (size, turn) in [(1., false), (0.4, true)] {
            let mut other = Placed { size, ..stands };
            let done = models.unblock(&mut other, &east, &|_, _| Some(100.), &blocks, turn, Some(100.));
            assert!(done != Unblocked::Cut && !other.model.contains(CUT_KEY));
        }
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
            hedges: None,
            treeset: None,
            shrub_set: polyhaven_shrubs(),
            used_treeset: std::sync::atomic::AtomicBool::new(false),
        };
        models.add(Kind::Broadleaf, "m/broadleaf", p);
        let trees = [tree(1., 1., 9., 2., Kind::Broadleaf)];
        let model = |blocked: bool| {
            models.place(&trees, &|_, _| Some(100.), &|_, _| true, &|_| blocked, &|_| false, &[])[0].model.to_string()
        };
        assert!(model(false).ends_with("m/broadleaf") || model(false).ends_with("!dark"));
        assert!(model(true).ends_with("~cards"));
        // A blocked tree that cannot move clear (here: north, along the reach) is narrowed until its model fits.
        let proto = models.prototype("m/broadleaf").unwrap();
        let reach = |placed: &Placed| (vertices(placed, proto)[0][0] - placed.position[0]).abs();
        let mut placed = models.place(&trees, &|_, _| Some(100.), &|_, _| true, &|_| true, &|_| false, &[])[0];
        let limit = 0.7 * reach(&Placed { model: "m/broadleaf", ..placed });
        let blocks = |v: &[[f64; 3]]| v.iter().any(|v| (v[0] - 1.).abs() > limit);
        assert!(placed.model.ends_with("~cards"));
        assert_eq!(
            models.unblock(&mut placed, &|_| Some([0., 1.]), &|_, _| Some(100.), &blocks, false, None),
            Unblocked::Moved
        );
        assert!(!placed.model.ends_with("~cards") && reach(&placed) <= limit, "{placed:?}");
        // On a lane it first turns where it stands: the bough toward the road (here the side it reaches to as placed) turns
        // away, the trunk and the width stay.
        let mut turned = models.place(&trees, &|_, _| Some(100.), &|_, _| true, &|_| true, &|_| false, &[])[0];
        let mesh = Placed { model: "m/broadleaf", ..turned };
        let [x, y, _] = mesh.position;
        let toward = vertices(&mesh, proto)[0];
        let (dx, dy) = (toward[0] - x, toward[1] - y);
        let roadward = |v: &[[f64; 3]]| v.iter().any(|v| (v[0] - x) * dx + (v[1] - y) * dy > 0.);
        assert_eq!(
            models.unblock(&mut turned, &|_| Some([0., 1.]), &|_, _| Some(100.), &roadward, true, None),
            Unblocked::Moved
        );
        assert!(!turned.model.ends_with("~cards") && turned.position == mesh.position && turned.width == mesh.width);
        assert!(!roadward(&vertices(&turned, proto)) && turned.angle != mesh.angle);
    }

    #[test]
    fn a_tall_fill_shrub_never_draws_a_fern() {
        let mut models = synthetic();
        let p = shared::prototype_cards(&[quad(1.)], 1., 1., 1.).unwrap();
        models.add(Kind::Shrub, "plain", p.clone());
        models.add(Kind::Shrub, "fern", p);
        models.shrub_set.fern = vec!["fern".to_owned()];
        let shrubs: Vec<_> = (0..60)
            .map(|i| TreePlacement { fill: true, ..tree(f64::from(i) * 7.3, 11., 3.4, 1.35, Kind::Shrub) })
            .collect();
        let placed = models.place(&shrubs, &|_, _| Some(100.), &|_, _| true, &|_| false, &|_| false, &[]);
        assert_eq!(placed.len(), 60);
        assert!(placed.iter().all(|p| p.model.starts_with("plain")), "{placed:?}");
    }

    #[test]
    fn roots_never_stand_over_the_drawn_ground_on_a_slope() {
        let models = synthetic();
        let trees = [tree(1., 1., 9., 2., Kind::Broadleaf)];
        let on = |ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync)| {
            let placed = models.place(&trees, ground, &|_, _| true, &|_| false, &|_| false, &[])[0];
            let proto = models.prototype(placed.model).unwrap();
            (placed.position[2], root_exposure(&placed, proto, ground))
        };
        let (flat_z, flat_exposed) = on(&|_, _| Some(100.));
        let (slope_z, slope_exposed) = on(&|e: f64, _| Some(100. + 0.6 * e));
        assert!(flat_exposed <= ROOT_EXPOSED + 1e-9, "{flat_exposed}");
        assert!(slope_exposed <= ROOT_EXPOSED + 1e-9 || flat_z - slope_z >= ROOT_EXTRA_MAX - 1e-9, "{slope_exposed}");
        assert!(slope_z < flat_z + 0.6, "it stands on higher ground and sinks into it");
    }

    #[test]
    fn a_trunk_sinks_below_the_lowest_drawn_ground_of_its_foot() {
        let t = tree(10.3, 20.2, 20., 3., Kind::Conifer);
        let flat = |_: f64, _: f64| Some(100.);
        assert!((foot_sink(&t, &flat) - FOOT_BURY).abs() < 1e-9);
        // A 2 m shrub sinks a few cm, not a share of its height.
        assert!(foot_sink(&tree(10.3, 20.2, 2., 1., Kind::Shrub), &flat) <= SHRUB_MOST * 2.);
        // A 45 degree bank: the foot's downhill side is the radius lower.
        let bank = |e: f64, _: f64| Some(100. + e);
        let r = FOOT_BASE + FOOT_SHARE * t.height;
        assert!((foot_sink(&t, &bank) - (FOOT_BURY + r)).abs() < 0.2, "{}", foot_sink(&t, &bank));
        // A crest between 4 m lattice corners is drawn under the terrain.
        let crest = |e: f64, n: f64| Some(100. - 0.05 * ((e - 12.).powi(2) + (n - 20.).powi(2)));
        let at = tree(14., 22., 20., 3., Kind::Conifer);
        assert!(crest(14., 22.).unwrap() - drawn_height(&crest, 14., 22., 4.).unwrap() > 0.1);
        assert!(foot_sink(&at, &crest) > FOOT_BURY + 0.1);
        assert!(foot_sink(&at, &|e: f64, _: f64| Some(100. + 9. * e)) <= FOOT_MAX);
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
        let placed =
            models.place(&trees, &|e, _| (e < 1.5).then_some(100. + e), &|_, _| true, &|_| false, &|_| false, &[]);
        assert_eq!(placed.len(), 2);
        // Every trunk sinks past the drawn ground under its foot (here on a bank).
        let sunk = |t: &TreePlacement| 100. + t.e - foot_sink(t, &|e, _| Some(100. + e));
        assert_eq!(
            (placed[0].model, placed[0].position[2], placed[0].size),
            ("synthetic/conifer", sunk(&trees[0]), 1.)
        );
        assert_eq!(
            (placed[1].model, placed[1].position[2], placed[1].size),
            ("synthetic/broadleaf", sunk(&trees[1]), 0.5)
        );
        assert!(models.prototype("synthetic/conifer").unwrap().cards_only());
    }

    #[test]
    fn trims_clamp_a_shrubs_drawn_height_and_trimmed_ones_read_neat() {
        let mut models = synthetic();
        let p = shared::prototype_cards(&[quad(1.)], 6., 18., 1.).unwrap();
        models.add(Kind::Shrub, "synthetic/shrub", p.clone());
        models.add(Kind::Shrub, "synthetic/shrub#neat", p);
        let drawn = |placed: &Placed<'_>| placed.size * models.prototype(placed.model).unwrap().height;
        let ground = &|_, _| Some(100.);
        let square = |e: f64, n: f64, r: f64| vec![[e - r, n - r], [e + r, n - r], [e + r, n + r], [e - r, n + r]];
        // Shrub spots without a hedge gap (the untrimmed baseline keeps them).
        let mut spots = (0..).map(|k| 3. + f64::from(k) * 11.).filter(|e| noise(*e, 0., 6., 3.) >= 0.3);
        let (a, b, c) = (spots.next().unwrap(), spots.next().unwrap(), spots.next().unwrap());
        // Two 3 m shrubs, a 12 m tree, a fill shrub and a cover shrub in the trim; one shrub and one tree out.
        // The low shrub stands past them, in its own trim.
        let (tree_in, tree_out, low) = ((a + b) / 2. + 1., c + 1., c + 5.);
        let trees = vec![
            tree(a, 0., 3., 1., Kind::Shrub),
            tree(b, 0., 3., 1., Kind::Shrub),
            tree(c, 0., 3., 1., Kind::Shrub),
            tree(tree_in, 0., 12., 3., Kind::Broadleaf),
            tree(tree_out, 0., 12., 3., Kind::Broadleaf),
            TreePlacement { fill: true, ..tree(a + 2., 0., 3., 1., Kind::Shrub) },
            TreePlacement { cover: Cover::Scrub, ..tree(a + 3., 0., 2., 1., Kind::Shrub) },
            TreePlacement { ..tree(low, 0., 0.8, 1., Kind::Shrub) },
        ];
        let plain = models.place(&trees, ground, &|_, _| true, &|_| false, &|_| false, &[]);
        fn at<'a>(placed: &'a [Placed<'a>], e: f64) -> &'a Placed<'a> {
            placed.iter().find(|p| (p.position[0] - e).abs() < 1e-9).unwrap_or_else(|| panic!("no shrub at {e}"))
        }
        // Without trims the 3 m shrubs stand over a metre tall (their grown height, no gaps at these spots).
        for e in [a, b, c] {
            let q = at(&plain, e);
            assert_eq!(q.model, "synthetic/shrub");
            assert!(drawn(q) > 1.0, "{q:?}");
        }
        let mid = (a + b) / 2.;
        let trim = |polygon, max_height, min_height| Trim {
            polygon,
            max_height,
            min_height,
            trimmed: true,
            kind: String::new(),
        };
        let trims = vec![
            trim(square(mid, 0., (b - a) / 2. + 3.), 1., None),
            // The last trim over a shrub wins.
            trim(square(b, 0., 2.), 2., None),
            trim(square(low, 0., 2.), 3., Some(1.2)),
        ];
        let placed = models.place(&trees, ground, &|_, _| true, &|_| false, &|_| false, &trims);
        // The trimmed shrubs draw exactly at the clamp, as neat boxes; the second takes the later trim's 2 m.
        assert_eq!(at(&placed, a).model, "synthetic/shrub#neat");
        assert!((drawn(at(&placed, a)) - 1.).abs() < 1e-9, "{:?}", at(&placed, a));
        assert_eq!(at(&placed, b).model, "synthetic/shrub#neat");
        assert!((drawn(at(&placed, b)) - 2.).abs() < 1e-9, "{:?}", at(&placed, b));
        // Outside every trim the shrub stands as before.
        assert_eq!((at(&placed, c).model, drawn(at(&placed, c))), ("synthetic/shrub", drawn(at(&plain, c))));
        // Trees stand as placed, in or out of a trim.
        assert_eq!(
            (at(&placed, tree_in).model, at(&placed, tree_in).size),
            (at(&plain, tree_in).model, at(&plain, tree_in).size)
        );
        assert_eq!(
            (at(&placed, tree_out).model, at(&placed, tree_out).size),
            (at(&plain, tree_out).model, at(&plain, tree_out).size)
        );
        // The fill and the cover shrubs are clamped too (the fill keeps its plain look).
        assert!((drawn(at(&placed, a + 2.)) - 1.).abs() < 1e-9, "{:?}", at(&placed, a + 2.));
        assert_eq!(at(&placed, a + 2.).model, "synthetic/shrub");
        assert!((drawn(at(&placed, a + 3.)) - 1.).abs() < 1e-9, "{:?}", at(&placed, a + 3.));
        // A low shrub is lifted to the minimum.
        assert!((drawn(at(&placed, low)) - 1.2).abs() < 1e-9, "{:?}", at(&placed, low));
        // An untrimmed trim only caps the height: every shrub still standing there stays under it.
        let loose = vec![Trim {
            polygon: square(mid, 0., (b - a) / 2. + 3.),
            max_height: 1.5,
            min_height: None,
            trimmed: false,
            kind: String::new(),
        }];
        let capped = models.place(&trees, ground, &|_, _| true, &|_| false, &|_| false, &loose);
        assert!(capped.iter().any(|q| q.model.starts_with("synthetic/shrub")));
        for q in capped
            .iter()
            .filter(|q| q.model.starts_with("synthetic/shrub") && loose[0].contains(q.position[0], q.position[1]))
        {
            assert!(drawn(q) <= 1.5 + 1e-9, "{q:?}");
        }
    }

    #[test]
    fn a_tree_the_road_sees_only_through_two_crowns_is_drawn_as_its_reduced_mesh() {
        let mut models = synthetic();
        let part = |n: usize| shared::ModelPart {
            texture: (1, 1, vec![255; 4]),
            positions: vec![[0., 0., 0.]; n],
            normals: vec![[0., 1., 0.]; n],
            uvs: vec![[0., 0.]; n],
            indices: vec![0; n],
        };
        let key = "synthetic/broadleaf";
        let p = models.prototypes.get_mut(key).unwrap();
        (p.parts, p.lod.reduced) = (vec![part(30)], vec![part(3)]);
        let span = p.span;
        // The road runs along x; the paved edge is y = 0, the trees stand north of it.
        let tree = |x: f64, y: f64| Placed { model: key, position: [x, y, 100.], size: 1., width: 1., angle: 0. };
        let mut placed = vec![
            tree(0., 30.), // behind the two below
            tree(0., 12.),
            tree(0., 18.),
            tree(60., 25.), // nothing in front
            tree(120., 25.),
            tree(120., 15.), // one crown only
            tree(180., 6.),  // the front row
            tree(180., 3.),
            tree(180., 1.),
            tree(240., 16.), // behind two, its crown reaching the front rows
            tree(240., 4.),
            tree(240., 9.),
        ];
        assert!(span / 2. >= SCREEN_RADIUS && 30. - span / 2. > FRONT_ROW && 16. - span / 2. <= FRONT_ROW, "{span}");
        let swapped = models.screen(&mut placed, &|_, y| y, &|_| Some([0., -1.]));
        let inner: Vec<_> = placed.iter().map(|p| p.model.ends_with(INNER_KEY)).collect();
        assert_eq!(inner, [true, false, false, false, false, false, false, false, false, false, false, false]);
        assert_eq!(swapped, (0, 1));
        // The twin draws the reduced mesh from the first metre to the reduced band's end, its cards beyond.
        let twin = models.banded_prototype(placed[0].model).unwrap();
        assert_eq!((twin.parts[0].indices.len(), twin.lod.reduced.len()), (3, 0));
        assert_eq!(twin.lod.mesh_range, MESH_REDUCED);
    }

    #[test]
    fn a_small_meshed_broadleaf_is_drawn_as_all_its_cards() {
        let mut models = synthetic();
        let key = "synthetic/broadleaf";
        let p = models.prototypes.get_mut(key).unwrap();
        p.parts = vec![shared::ModelPart {
            texture: (1, 1, vec![255; 4]),
            positions: vec![[0., 0., 0.]; 3],
            normals: vec![[0., 1., 0.]; 3],
            uvs: vec![[0., 0.]; 3],
            indices: vec![0, 1, 2],
        }];
        let atlas = p.atlas.clone();
        let mut height = 0.;
        for e in models.entries.iter_mut().filter(|e| e.key == key) {
            e.star = format!("{key}{STAR_KEY}");
            height = e.height;
        }
        // At the road's edge (the front row) and alone: only the size decides.
        let tree = |size: f64| Placed { model: key, position: [0., 2., 100.], size, width: 1., angle: 0. };
        let mut placed = vec![tree(0.9 * SMALL_TREE / height), tree(1.1 * SMALL_TREE / height)];
        assert_eq!(models.screen(&mut placed, &|_, y| y, &|_| Some([0., -1.])), (1, 0));
        assert!(placed[0].model.ends_with(STAR_KEY) && placed[1].model == key);
        let star = models.banded_prototype(placed[0].model).unwrap();
        assert!(star.cards_only() && star.lod.reduced.is_empty());
        assert_eq!((star.lod.cards, star.atlas), (shared::CARDS, atlas));
    }

    #[test]
    fn a_bark_textured_trunk_in_the_coarse_table_keeps_its_near_model() {
        let trunk = |w: u32| shared::ModelPart {
            texture: (w, w, vec![255; (w * w * 4) as usize]),
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            normals: vec![[0., 1., 0.]; 3],
            uvs: vec![[0., 0.]; 3],
            indices: vec![0, 1, 2],
        };
        let entry = |key: &str| Entry {
            key: key.to_owned(),
            dark: false,
            cards: format!("{key}~cards"),
            base: key.to_owned(),
            crown_base: 0.5,
            kind: Kind::Broadleaf,
            height: 24.,
            span: 23.,
            coarse: 0.677,
            fill: 1.,
            cards_only: false,
            cuts: Vec::new(),
            inner: String::new(),
            star: String::new(),
        };
        let proto = |w: u32| Prototype {
            atlas: (2, 2, vec![0; 16]),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 1.,
            height: 1.,
            span: 1.,
            parts: vec![trunk(w)],
            lod: Default::default(),
        };
        // The petiolate at size 0.9 (edge 0.61): past the slab edge, inside its textured limit.
        let petiolate = entry("ts:petiolate_oak_tree:scene");
        assert!(!coarse_cards(&petiolate, 0.9, &proto(256)));
        // ...but its flat-shaded trunk still cards there.
        assert!(coarse_cards(&petiolate, 0.9, &proto(2)));
        // Another prototype's textured trunk still cards past the slab edge...
        assert!(coarse_cards(&entry("ts:other:scene"), 0.9, &proto(256)));
        // ...as does the petiolate past its own limit.
        assert!(coarse_cards(&petiolate, 2.5, &proto(256)));
    }

    #[test]
    fn a_primitive_splits_into_meshes_of_at_most_65535_vertices_keeping_every_triangle() {
        // 30 000 disjoint triangles: 90 000 vertices.
        let n = 30_000u32;
        let positions: Vec<[f32; 3]> = (0..n * 3).map(|i| [i as f32, 0., 0.]).collect();
        let normals = vec![[0., 1., 0.]; (n * 3) as usize];
        let uvs = vec![[0.; 2]; (n * 3) as usize];
        let indices: Vec<u32> = (0..n * 3).collect();
        let parts = super::chunks(&positions, &normals, &uvs, &indices);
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

    /// A manifest with a broad and a narrow conifer, a larch and one broadleaf per leaf state, in folders
    /// of `dir` (each with its credit line): the tree-set's picks underneath, without baking anything.
    fn treeset_models(dir: &std::path::Path) -> (TreeSet, Models) {
        treeset_models_with(dir, "")
    }

    /// [`treeset_models`] with one more full broadleaf folder (`more`, none when empty).
    fn treeset_models_with(dir: &std::path::Path, more: &str) -> (TreeSet, Models) {
        for folder in
            ["broad", "narrow", "larch", "bfull", "bbare", "bhalf", more].into_iter().filter(|f| !f.is_empty())
        {
            let d = dir.join(folder);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("license.txt"), "This work is based on \"x\" (https://example.com)\n").unwrap();
        }
        let manifest = dir.join("tree-set.json");
        let extra = if more.is_empty() { String::new() } else { format!(r#", {{"path": "{more}"}}"#) };
        std::fs::write(
            &manifest,
            format!(
                r#"{{"asset_dir": ".", "larch_share": 0.2,
                "conifer": [{{"path": "broad"}}, {{"path": "narrow"}}], "larch": [{{"path": "larch"}}],
                "broadleaf": [{{"path": "bfull"}}{extra}], "bare": [{{"path": "bbare"}}], "half": [{{"path": "bhalf"}}]}}"#
            ),
        )
        .unwrap();
        let set = TreeSet::load(&manifest, Path::new("/nonexistent")).unwrap();
        let mut models = Models {
            entries: Vec::new(),
            prototypes: HashMap::new(),
            fills: HashMap::new(),
            hedges: None,
            treeset: None,
            shrub_set: polyhaven_shrubs(),
            used_treeset: std::sync::atomic::AtomicBool::new(false),
        };
        let proto = |height: f64, span: f64| Prototype {
            atlas: (8, 2, vec![0; 8 * 2 * 4]),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 1.,
            height,
            span,
            parts: Vec::new(),
            lod: Default::default(),
        };
        models.add(Kind::Conifer, "ts:broad:scene", proto(17.4, 8.4));
        models.add(Kind::Conifer, "ts:narrow:scene", proto(19.1, 5.8));
        models.add(Kind::Conifer, "ts:larch:scene", proto(19.2, 10.6));
        models.add(Kind::Broadleaf, "ts:bfull:scene", proto(15., 11.));
        models.add(Kind::Broadleaf, "ts:bbare:scene", proto(13., 6.));
        models.add(Kind::Broadleaf, "ts:bhalf:scene", proto(14., 7.));
        if !more.is_empty() {
            models.add(Kind::Broadleaf, &format!("ts:{more}:scene"), proto(15., 6.));
        }
        // Every crown fills its card alike, so the broad family wins on its span.
        for base in models.fills.keys().cloned().collect::<Vec<_>>() {
            models.fills.insert(base, 1.);
        }
        (set, models)
    }

    #[test]
    fn a_tree_a_hand_entry_names_takes_the_manifests_models_of_that_species() {
        let dir = std::env::temp_dir().join("rbr-treeset-species");
        let _ = std::fs::remove_dir_all(&dir);
        let (set, models) = treeset_models_with(&dir, "five_birch_trees");
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        let model = |t: &TreePlacement| {
            set.place(t, &models, (1, false, false), false, Reach::Far, &near, &blocks, &ground).unwrap().model
        };
        let trees: Vec<_> = (0..40).map(|i| tree(500. + f64::from(i) * 7.3, 900., 14., 4., Kind::Broadleaf)).collect();
        // Unnamed trees take every leaf state's models; a birch the birch where it rolled full leaf (the manifest has
        // it in leaf only) and never with more leaf than it rolled; a species the manifest lacks draws as an unnamed tree.
        let plain: Vec<_> = trees.iter().map(model).collect();
        assert!(plain.contains(&"ts:bbare:scene") && plain.contains(&"ts:bfull:scene"), "{plain:?}");
        for (t, plain) in trees.iter().zip(&plain) {
            let birch = TreePlacement { species: crate::trees::Species::Birch, ..*t };
            let full = ["ts:bfull:scene", "ts:five_birch_trees:scene"].contains(plain);
            assert_eq!(model(&birch), if full { "ts:five_birch_trees:scene" } else { *plain });
            let beech = TreePlacement { species: crate::trees::Species::Beech, ..*t };
            assert_eq!(model(&beech), *plain);
        }
        use crate::trees::Species;
        assert_eq!(Species::parse("birch/willow sapling"), Species::Birch);
        assert_eq!(Species::parse("oak / ash"), Species::Oak);
        assert_eq!(Species::parse("Hazel"), Species::Maple);
        assert_eq!(Species::parse("young spruce"), Species::Any);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_big_hand_broadleaf_outside_a_wood_draws_full_as_a_field_giant() {
        let dir = std::env::temp_dir().join("rbr-treeset-hand");
        let _ = std::fs::remove_dir_all(&dir);
        let (set, models) = treeset_models(&dir);
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        let models_of = |height: f64, density: usize, leaves| -> Vec<&str> {
            (0..60)
                .map(|i| {
                    let t = TreePlacement {
                        source: Source::Added,
                        leaves,
                        ..tree(700. + f64::from(i) * 7.3, 900., height, 6., Kind::Broadleaf)
                    };
                    set.place(&t, &models, (density, false, false), false, Reach::Roadside, &near, &blocks, &ground)
                        .unwrap()
                        .model
                })
                .collect()
        };
        // Open: every 18 m hand tree is full; in a wood, or under `BIG_TREE`, the position's roll stays (past the first
        // row, where a tall crown is never bare) for a tree no entry gives a leaf state.
        assert!(models_of(18., 1, None).iter().all(|m| *m == "ts:bfull:scene"));
        assert!(models_of(18., 18, None).contains(&"ts:bbare:scene"));
        assert!(models_of(8., 1, None).contains(&"ts:bbare:scene"));
        // A hand leaf state holds wherever the tree stands.
        use rbr_stage_edits::Leaves;
        assert!(models_of(8., 18, Some(Leaves::Full)).iter().all(|m| *m == "ts:bfull:scene"));
        assert!(models_of(18., 1, Some(Leaves::Bare)).iter().all(|m| *m == "ts:bbare:scene"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hand_kind_wins_over_the_draws_re_kinding() {
        let dir = std::env::temp_dir().join("rbr-treeset-handkind");
        let _ = std::fs::remove_dir_all(&dir);
        let (set, mut models) = treeset_models(&dir);
        // Lone 12 m conifers 100 m apart, in the open: the lone-conifer rule (`CONIFER_GROUP`) and the open roll
        // (`OPEN_CONIFER_BROAD`) draw the survey's as broadleaves, a hand kind's as conifers.
        let lone: Vec<_> = (0..20).map(|i| tree(1000. + f64::from(i) * 100., 900., 12., 2., Kind::Conifer)).collect();
        let hand: Vec<_> = lone.iter().map(|t| TreePlacement { hand_kind: true, ..*t }).collect();
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        let conifer = |m: &str| ["ts:broad:scene", "ts:narrow:scene", "ts:larch:scene"].contains(&m);
        let rolled: Vec<_> = lone
            .iter()
            .map(|t| {
                set.place(t, &models, (1, false, false), false, Reach::Far, &near, &blocks, &ground).unwrap().model
            })
            .collect();
        assert!(rolled.iter().any(|m| !conifer(m)), "{rolled:?}");
        for t in &hand {
            let placed = set.place(t, &models, (1, false, false), false, Reach::Far, &near, &blocks, &ground).unwrap();
            assert!(conifer(placed.model), "{}", placed.model);
        }
        models.treeset = Some(set);
        let drawn = |trees: &[TreePlacement]| -> Vec<String> {
            models.place(trees, &ground, &near, &blocks, &|_| false, &[]).iter().map(|p| p.model.to_string()).collect()
        };
        assert!(drawn(&lone).iter().all(|m| !conifer(m)));
        assert!(drawn(&hand).iter().all(|m| conifer(m)));
        // The survey's re-kinding before the edits leaves a hand kind too.
        let (kinded, turned) = conifers_in_stands(vec![lone[0], hand[0]]);
        assert_eq!((kinded[0].kind, kinded[1].kind, turned), (Kind::Broadleaf, Kind::Conifer, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mature_conifer_takes_the_broad_family_and_a_larch_roll_the_larch() {
        let dir = std::env::temp_dir().join("rbr-treeset-picks");
        let _ = std::fs::remove_dir_all(&dir);
        let (set, models) = treeset_models(&dir);
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        // A placement whose larch roll misses: mature, open or in a stand, it takes the broad family.
        let mut e = 100.;
        // (the manifest's larch_share is 0.2: a stand rolls larch under 0.4, and half of its conifers take it)
        let larch = |e: f64, n: f64| crate::stands::at(e, n, true).larch_roll < 0.4 && (hash(e, n) >> 40) % 100 < 50;
        while larch(e, 200.) || (hash(200., e) >> 32) % 100 < 40 {
            e += 0.37;
        }
        for (height, fill, density) in [(24., false, 11), (24., false, 1), (24., true, 18), (13., false, 3)] {
            let mut t = tree(e, 200., height, 6., Kind::Conifer);
            t.fill = fill;
            let placed =
                set.place(&t, &models, (density, false, false), false, Reach::Far, &near, &blocks, &ground).unwrap();
            assert_eq!(placed.model, "ts:broad:scene", "{height} m fill={fill} density={density}");
        }
        // A placement whose larch roll hits takes the larch.
        while !larch(e, 300.) || (hash(300., e) >> 32) % 100 < 40 {
            e += 0.37;
        }
        let t = tree(e, 300., 24., 6., Kind::Conifer);
        let placed = set.place(&t, &models, (3, false, false), false, Reach::Far, &near, &blocks, &ground).unwrap();
        assert_eq!(placed.model, "ts:larch:scene");
        // A stand's wall takes no larch.
        let placed = set.place(&t, &models, (11, false, false), false, Reach::Far, &near, &blocks, &ground).unwrap();
        assert_ne!(placed.model, "ts:larch:scene");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn conifer_neighbours_count_only_conifers_within_the_3x3_cells() {
        let mut trees: Vec<_> =
            (0..5).map(|i| tree(1000. + f64::from(i) * 4., 2000., 12., 2., Kind::Conifer)).collect();
        trees.push(tree(1002., 2003., 12., 2., Kind::Broadleaf));
        trees.push(tree(1500., 2000., 12., 2., Kind::Conifer));
        let group = neighbours(&trees, |t| t.kind == Kind::Conifer);
        assert_eq!(group(&trees[0]), 5);
        assert_eq!(group(&trees[6]), 1);
    }

    #[test]
    fn a_conifer_outside_a_conifer_stand_is_a_broadleaf() {
        // A spruce stand: four detected conifers and a fill one among a broadleaf, in one 10 m cell's neighbours.
        let mut trees: Vec<_> =
            (0..4).map(|i| tree(1000. + f64::from(i) * 4., 2005., 30., 3., Kind::Conifer)).collect();
        trees.push(TreePlacement { fill: true, ..tree(1006., 2001., 28., 2.8, Kind::Conifer) });
        trees.push(tree(1010., 2009., 20., 4., Kind::Broadleaf));
        // A lane's row: a narrow 25 m "conifer" with two conifers among five broadleaves, and a fill one beside them.
        trees.extend((0..5).map(|i| tree(3000. + f64::from(i) * 5., 2005., 20., 5., Kind::Broadleaf)));
        trees.extend((0..2).map(|i| tree(3002. + f64::from(i) * 5., 2002., 25., 2.5, Kind::Conifer)));
        trees.push(TreePlacement { fill: true, ..tree(3012., 2008., 22., 2.6, Kind::Conifer) });
        // A lone conifer and a shrub.
        trees.push(tree(5000., 2005., 18., 2., Kind::Conifer));
        trees.push(tree(5003., 2005., 2., 1., Kind::Shrub));
        let (kinded, turned) = conifers_in_stands(trees.clone());
        let kinds: Vec<Kind> = kinded.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds[..6],
            [Kind::Conifer, Kind::Conifer, Kind::Conifer, Kind::Conifer, Kind::Conifer, Kind::Broadleaf]
        );
        assert!(kinded[6..14].iter().all(|t| t.kind == Kind::Broadleaf), "{kinds:?}");
        assert_eq!((kinds[14], kinds[15], turned), (Kind::Broadleaf, Kind::Shrub, 4));
        // A turned crown is a broadleaf's: a 25 m tree's 2.5 m crown is 4 m; a wide one keeps its own.
        assert_eq!((kinded[11].crown_radius, kinded[13].crown_radius, kinded[4].crown_radius), (4., 4., 2.8));
        let wide = conifers_in_stands(vec![tree(0., 0., 23., 8.4, Kind::Conifer)]).0;
        assert_eq!((wide[0].kind, wide[0].crown_radius), (Kind::Broadleaf, 8.4));
    }

    #[test]
    fn a_hedgerows_trees_count_for_one_another_and_not_for_the_field_tree_beside_them() {
        let mut trees = vec![tree(1000., 2000., 30., 10., Kind::Broadleaf)];
        trees.extend((0..6).map(|i| TreePlacement {
            source: Source::Hedge,
            ..tree(1003., 1990. + f64::from(i) * 3., 6., 2., Kind::Broadleaf)
        }));
        let density = stand_density(&trees);
        assert_eq!((density(&trees[0]), density(&trees[1])), (1, 7));
    }

    #[test]
    fn an_overgrown_entry_draws_its_height_over_a_rough_mass_by_a_house_too() {
        use crate::hedgeset::Species;
        let dir = std::env::temp_dir().join("rbr-treeset-overgrown");
        let _ = std::fs::remove_dir_all(&dir);
        let (_, mut models) = treeset_models(&dir);
        models.use_hedges(crate::hedgeset::plain_set(&[
            (Species::ClipWild, 0.8, false),
            (Species::ClipWild, 0.8, true),
            (Species::ClipHornbeam, 0., false),
            (Species::ClipHornbeam, 0., true),
        ]));
        // A 60 m line of 3 m shrubs a metre apart, the build's trimmed look on them (by a house), inside a 5-8.5 m entry.
        let trees: Vec<TreePlacement> = (0..60).map(|i| tree(f64::from(i), 0., 3., 1., Kind::Shrub)).collect();
        let entry = Overgrown { polygon: vec![[-5., -5.], [65., -5.], [65., 5.], [-5., 5.]], height: Some([5., 8.5]) };
        let ground = |_: f64, _: f64| Some(0.);
        let rows = models.hedge_rows(&trees, &ground, &|_| true, &|_| true, &|_, _| 6., &[], &[entry]);
        assert!(!rows.placed.is_empty() && rows.neat_overgrown == 0);
        // The mass is the wild hedge's (no clipped hornbeam), to about 3 m, its shoots a few decimetres over (it was 3.8 m).
        for p in &rows.placed {
            assert!(p.model.starts_with("clip_t0") || p.model.starts_with("clip_t1"), "{}", p.model);
            let proto = models.prototype(p.model).unwrap();
            let top = p.position[2] + p.size * proto.height * f64::from(proto.high);
            assert!(top < 3.6, "{}: {top:.2}", p.model);
        }
        // Over it the crowns take heights over the whole entry.
        let heights: Vec<f64> = rows.standards.iter().map(|t| t.height).collect();
        let (lo, hi) = heights.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(heights.len() >= 5 && lo >= 5. && hi <= 8.5 && hi - lo > 1.5, "{heights:?}");
    }

    #[test]
    fn a_share_of_conifers_are_drawn_as_broadleaves_more_of_the_fill() {
        let dir = std::env::temp_dir().join("rbr-treeset-reclass");
        let _ = std::fs::remove_dir_all(&dir);
        let (set, models) = treeset_models(&dir);
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        let mut broad = [0; 2];
        for i in 0..200 {
            for (k, fill) in [false, true].into_iter().enumerate() {
                let mut t = tree(1000. + f64::from(i) * 3.7, 5000. + f64::from(i % 13) * 5.3, 12., 1.5, Kind::Conifer);
                t.fill = fill;
                let placed =
                    set.place(&t, &models, (18, false, false), false, Reach::Far, &near, &blocks, &ground).unwrap();
                // The synthetic set's broadleaves are `bfull`, `bbare` and `bhalf`.
                broad[k] += usize::from(placed.model.starts_with("ts:b") && placed.model != "ts:broad:scene");
            }
        }
        // Placed (non-fill) conifers: about 20 %; fill: about 60 %.
        assert!(broad[0] > 15 && broad[0] < 70, "{broad:?}");
        assert!(broad[1] > 100 && broad[1] < 150, "{broad:?}");
        // A tall conifer among woods neighbours keeps its needles: the stand's dark wall.
        for i in 0..100 {
            let t = tree(1000. + f64::from(i) * 3.7, 5000., 24., 1.5, Kind::Conifer);
            let placed =
                set.place(&t, &models, (18, false, false), false, Reach::Far, &near, &blocks, &ground).unwrap();
            assert!(!placed.model.starts_with("ts:b") || placed.model == "ts:broad:scene", "{}", placed.model);
        }
        // In a spruce plantation the fill keeps its needles too.
        for i in 0..100 {
            let mut t = tree(1000. + f64::from(i) * 3.7, 5000., 12., 1.5, Kind::Conifer);
            t.fill = true;
            let placed = set.place(&t, &models, (18, true, false), false, Reach::Far, &near, &blocks, &ground).unwrap();
            assert!(!placed.model.starts_with("ts:b") || placed.model == "ts:broad:scene", "{}", placed.model);
        }
    }

    #[test]
    fn back_row_entries_are_drawn_only_beyond_the_first_row() {
        let dir = std::env::temp_dir().join("rbr-treeset-rows");
        let _ = std::fs::remove_dir_all(&dir);
        let (_, mut models) = treeset_models(&dir);
        // A species folder has a SOURCE.json and no license.txt: no credit line, still loads.
        let back = dir.join("sback");
        std::fs::create_dir_all(&back).unwrap();
        std::fs::write(back.join("SOURCE.json"), "{}").unwrap();
        let manifest = dir.join("rows.json");
        std::fs::write(
            &manifest,
            r#"{"asset_dir": ".", "conifer": [{"path": "broad"}],
                "broadleaf": [{"path": "bfull"}, {"path": "sback", "row": "back"}]}"#,
        )
        .unwrap();
        let set = TreeSet::load(&manifest, Path::new("/nonexistent")).unwrap();
        assert_eq!(set.credits().len(), 1);
        let proto = models.prototype("ts:bfull:scene").unwrap().clone();
        models.add(Kind::Broadleaf, "ts:sback:scene", proto);
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        let mut back_picks = [0; 2];
        for i in 0..200 {
            let t = tree(1000. + f64::from(i) * 3.7, 5000. + f64::from(i % 13) * 5.3, 12., 3., Kind::Broadleaf);
            for (k, first) in [Reach::First, Reach::Far].into_iter().enumerate() {
                let state_full = set.place(&t, &models, (1, false, false), false, first, &near, &blocks, &ground);
                back_picks[k] += usize::from(state_full.is_some_and(|p| p.model == "ts:sback:scene"));
            }
        }
        assert_eq!(back_picks[0], 0);
        assert!(back_picks[1] > 0, "{back_picks:?}");
    }

    #[test]
    fn wood_entries_are_drawn_only_in_or_out_of_a_wood() {
        let dir = std::env::temp_dir().join("rbr-treeset-wood");
        let _ = std::fs::remove_dir_all(&dir);
        let (_, mut models) = treeset_models(&dir);
        let manifest = dir.join("wood.json");
        std::fs::write(
            &manifest,
            r#"{"asset_dir": ".", "conifer": [{"path": "broad"}],
                "broadleaf": [{"path": "bfull", "wood": false}, {"path": "bhalf", "wood": true, "state": "full"}]}"#,
        )
        .unwrap();
        let set = TreeSet::load(&manifest, Path::new("/nonexistent")).unwrap();
        let proto = models.prototype("ts:bfull:scene").unwrap().clone();
        models.add(Kind::Broadleaf, "ts:bhalf:scene", proto);
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        let mut picks = [[0; 2]; 2];
        for i in 0..200 {
            let t = tree(1000. + f64::from(i) * 3.7, 5000. + f64::from(i % 13) * 5.3, 12., 3., Kind::Broadleaf);
            for (k, closed) in [false, true].into_iter().enumerate() {
                if let Some(p) = set.place(&t, &models, (1, false, closed), false, Reach::Far, &near, &blocks, &ground)
                {
                    picks[k][usize::from(p.model == "ts:bhalf:scene")] += 1;
                }
            }
        }
        assert!(picks[0][0] > 0 && picks[0][1] == 0, "{picks:?}");
        assert!(picks[1][1] > 0 && picks[1][0] == 0, "{picks:?}");
    }

    #[test]
    fn woods_keep_fewer_full_crowns_but_near_the_road_take_the_open_weights() {
        let dir = std::env::temp_dir().join("rbr-treeset-states");
        let _ = std::fs::remove_dir_all(&dir);
        let (set, models) = treeset_models(&dir);
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        let count = |reach: Reach, height: f64| {
            let mut counts = [0; 3];
            for i in 0..300 {
                let mut t =
                    tree(1000. + f64::from(i) * 37., 5000. + f64::from(i % 17) * 5.3, height, 5., Kind::Broadleaf);
                t.fill = true;
                let placed = set.place(&t, &models, (18, false, false), false, reach, &near, &blocks, &ground).unwrap();
                counts[["ts:bfull:scene", "ts:bhalf:scene", "ts:bbare:scene"]
                    .iter()
                    .position(|b| *b == placed.model)
                    .unwrap()] += 1;
            }
            counts
        };
        // In the woods: mostly full crowns (the video's woods are in leaf), a bare stand now and then.
        let deep = count(Reach::Far, 18.);
        assert!(deep[0] > 170 && deep[2] > 10 && deep[2] < 90, "{deep:?}");
        // Within the roadside reach: the same woods' weights, tall trees included; in the first row none bare but the small
        // crowns.
        let tall = count(Reach::Roadside, 18.);
        assert!(tall[2] > 10 && tall[2] <= deep[2] + 25, "{tall:?} {deep:?}");
        let first = count(Reach::First, 18.);
        assert!(first[2] == 0 && first[0] > 170, "{first:?}");
        assert!(count(Reach::First, 6.)[2] > 10);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_bole_model_is_not_widened_past_its_stem_width_nor_its_tall_spread() {
        let dir = std::env::temp_dir().join("rbr-treeset-stem");
        let _ = std::fs::remove_dir_all(&dir);
        let (set, mut models) = treeset_models(&dir);
        let near = |_: &TreePlacement, _: [f64; 3]| true;
        let blocks = |_: &[[f64; 3]]| false;
        let ground = |_: f64, _: f64| Some(100.);
        // A 25 m broadleaf under a 20 m crown: the full model (11 m across at 15 m) would take the widest range.
        let placed = |models: &Models| -> Vec<(f64, f64)> {
            (0..40)
                .filter_map(|i| {
                    let t = tree(1000. + f64::from(i) * 37., 5000., 25., 20., Kind::Broadleaf);
                    set.place(&t, models, (1, false, false), false, Reach::First, &near, &blocks, &ground)
                })
                .map(|p| (p.width, p.size))
                .collect()
        };
        let any = placed(&models);
        assert!(any.iter().any(|&(w, _)| w > 2.) && any.iter().any(|&(w, s)| w * s > TALL_SPREAD), "{any:?}");
        for e in models.entries.iter_mut().filter(|e| e.kind == Kind::Broadleaf) {
            e.crown_base = TALL_BASE;
        }
        let long = placed(&models);
        assert!(
            !long.is_empty() && long.iter().all(|&(w, s)| w <= STEM_WIDTH && w * s <= TALL_SPREAD + 1e-9),
            "{long:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_leaf_grade_keeps_bark_grey_brown_not_yellow() {
        // A leaf (green), a bark texel (grey brown) and a clear one.
        let p = Prototype {
            atlas: (3, 1, vec![60, 120, 30, 255, 146, 139, 127, 255, 0, 0, 0, 0]),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 1.,
            height: 1.,
            span: 1.,
            parts: Vec::new(),
            lod: Default::default(),
        };
        let g = graded_leaves(p, [0.4, 0.37, 0.07]);
        let t = &g.atlas.2;
        assert_eq!(t[..3], [24, 44, 2]);
        assert!(f32::from(t[6]) > 0.6 * f32::from(t[5]) && t[4] >= t[5], "{:?}", &t[4..7]);
        assert_eq!(t[11], 0);
    }

    #[test]
    fn a_solid_bare_card_thins_its_crown_and_keeps_its_trunk() {
        let (view, w) = (64usize, 64usize);
        let mut rgba = vec![0u8; w * view * 4];
        for y in 0..view {
            for x in 8..56 {
                rgba[(y * w + x) * 4 + 3] = 255;
            }
        }
        let opaque = |rgba: &[u8], range: std::ops::Range<usize>| {
            range.map(|y| (0..w).filter(|&x| rgba[(y * w + x) * 4 + 3] != 0).count()).sum::<usize>()
        };
        airy(&mut rgba, w, view, AIRY_KEEP);
        let top = opaque(&rgba, 0..32);
        assert!(top < 32 * 48 * 3 / 4, "{top}");
        assert!(top > 32 * 3, "{top}");
        assert_eq!(opaque(&rgba, 56..64), 8 * 48);
        // A sparse card is left alone.
        let mut sparse = vec![0u8; w * view * 4];
        (0..view).for_each(|y| sparse[(y * w + 32) * 4 + 3] = 255);
        let before = sparse.clone();
        airy(&mut sparse, w, view, AIRY_KEEP);
        assert_eq!(sparse, before);
    }

    #[test]
    fn a_crossed_pair_keeps_the_views_at_0_and_90_degrees_of_four() {
        // Four views of 3 texels by 2, each a different red; one the pair's atlas keeps are the first and third.
        let rgba: Vec<u8> = (0..2)
            .flat_map(|_| (0..4).flat_map(|v| (0..3).flat_map(move |_| [10 * (v + 1) as u8, 0, 0, 255])))
            .collect();
        let p = Prototype {
            atlas: (12, 2, rgba),
            radius: 1.,
            low: 0.,
            high: 1.,
            width: 1.,
            height: 1.,
            span: 1.,
            parts: Vec::new(),
            lod: Default::default(),
        };
        let pair = super::crossed_pair(&p);
        assert_eq!((pair.atlas.0, pair.atlas.1, pair.lod.cards), (6, 2, 2));
        let reds: Vec<u8> = pair.atlas.2.chunks_exact(4).take(6).map(|t| t[0]).collect();
        assert_eq!(reds, [10, 10, 10, 30, 30, 30]);
        // A square or pair atlas (a shrub) and an already cut one stay as they are.
        let shrub = Prototype { atlas: (4, 2, vec![0; 32]), ..p.clone() };
        assert_eq!(super::crossed_pair(&shrub).atlas, shrub.atlas);
        assert_eq!(super::crossed_pair(&pair).atlas, pair.atlas);
    }
}
