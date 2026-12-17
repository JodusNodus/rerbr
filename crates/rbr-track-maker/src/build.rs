//! One stretch of real-world road and the ground around it as a BTB stage folder, through `rbr_btb_writer`. The input is
//! a centre line and a terrain height function in the stage's metric frame (x east, y north, z up; Belgian Lambert 2008
//! in practice, so coordinates are large: heights and positions stay `f64` until a mesh is written about the course's
//! origin).
//!
//! The ground is a regular lattice sampled from the terrain: 1 m cells within the collision corridor, 4 m cells out to
//! the ground's half width; a coarse cell beside fine ones is a fan on the fine lattice, so the two meet without a
//! crack. Beyond, an optional draw-only vista of coarser cells runs out to `vista_half_width`. Collision is the fine
//! cells alone. The road is `remesh::build` over the fine ground: its faces replace
//! the ground faces they cover (`Surface::replaces`) and the ground faces they only touch have their corners settled
//! onto it (`Surface::settled`), so no step is left at the band's edge. The terrain is natural, so every kept face is
//! settled, not only road-material ones as for a converted level. The collision keeps the band's road and ground ids;
//! the picture is drawn apart: every band and ground face in the ground material and, over them, the road as a ribbon
//! of its own (sections every metre, heights from the collision surface), so its edge is straight.
use crate::bank;
use crate::bankprops;
use crate::barriers;
use crate::bridge::Bridge;
use crate::buildings;
use crate::deck;
use crate::detail;
use crate::landclass;
use crate::leaffall;
use crate::lines;
use crate::litter;
use crate::look;
use crate::network;
use crate::osm;
use crate::osmroads::SideRoad;
use crate::poles;
use crate::propmodel;
use crate::props;
use crate::road;
use crate::rock;
use crate::shoulder;
use crate::sideroads;
use crate::soil;
use crate::trees::TreePlacement;
use crate::treeset::{self, Models};
use crate::verge;
use crate::wear;
use crate::yards;
use rbr_btb_writer::assembly::{collision_meshes, mesh, snap_to_ground, Builder, Corners, Course};
use rbr_btb_writer::bank::TextureZip;
use rbr_btb_writer::control::Control;
use rbr_btb_writer::corridor::{ground_near, Corridor};
use rbr_btb_writer::geometry::{Grid, Triangle, FAR_REACH, SCENERY_CELL};
use rbr_btb_writer::objects::Objects;
use rbr_btb_writer::road::Line;
use rbr_btb_writer::stage::{check_cells, check_distances, publish, Destination};
use rbr_btb_writer::{ini, materials, pacenotes, remesh, surfaces, textures, trees as shared_trees};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The provenance marker a build leaves in its stage's folder: what it was made from. `--replace` needs it.
pub const BUILD_FILE: &str = "tm-build.json";

/// Where the car stands: the start grid's first slot, 3.7 m behind the start line.
const GRID_BEHIND: f64 = 3.7;
/// The lattice's coarse cell, metres; a fine cell is 1 m (the lattice itself).
const COARSE: i64 = 4;
/// Metres to which a tree's cards are drawn.
const TREE_LOD: f64 = 1500.;
/// Metres a texture repeats: the drawn UVs are the world's metres over this.
const UV_PERIOD: f64 = 4.;
/// Flat colours of the road and the ground, until textures come.
const ROAD_COLOUR: [f32; 4] = [0.32, 0.32, 0.33, 1.];
const GROUND_COLOUR: [f32; 4] = [0.30, 0.38, 0.20, 1.];
/// A bridge's slab and parapets: weathered stone, a roadside wall's tone (`wear::STONE_TONES`). At 0.42 the parapets
/// drew white in the light, where the bridges' sides are dark stone and green railings (Street View, Chevron route 12390).
const DECK_COLOUR: [f32; 4] = [0.20, 0.195, 0.18, 1.];
/// A drawn ground corner this far over the open ground (`Input::bare`) is under a bridge's causeway: it is opened.
const CAUSEWAY: f64 = 0.02;

/// A tree whose model reaches over the road and cannot be moved or narrowed clear of it is left out within this many metres of the paved edge.
const BLOCKED_DROP: f64 = 8.;

/// Metres the woods' litter reaches out from the crowns with `--ground-material` (else [`bank::GROW`]).
const WOODS_REACH: f64 = 6.5;
/// The woods' litter starts `VERGE_LITTER`.0 m outside the paved edge and is whole at .1 m: the first metres are the verge's
/// grass (the video's strip beside the asphalt in the woods is green with a few leaves).
const VERGE_LITTER: (f64, f64) = (0.8, 2.5);
/// With the verge look the litter comes in further out and in patches ([`VERGE_JITTER`], [`woods_verge_patch`]): Street View's
/// lanes under trees and along hedges (Chevron 0.35-1.05 km, every 100 m) have a green grass verge of 1-2 m to the asphalt.
const VERGE_LITTER_LOOK: (f64, f64) = (1.2, 3.0);
const VERGE_JITTER: f64 = 1.2;
/// The GPU grass's cover under the woods comes in over these metres from the paved edge (the strip is grassed to about 2.5).
const VERGE_GRASS: (f64, f64) = (1.5, 3.5);
/// With the verge look the grass comes in nearer the edge under the woods (sparse clumps reach it in patches).
const VERGE_GRASS_NEAR: (f64, f64) = (0.9, 2.8);
/// The roadside verge (`detail::VERGE`) is whole within `VERGE_BAND`.0 m of the paved edge and gone at .1 m, in patches of
/// `VERGE_PATCH` m (noise), so the meadow's lime shows between them.
const VERGE_BAND: (f64, f64) = (2.5, 5.);
const VERGE_PATCH: f64 = 2.5;
/// The share of the road's width its texture is taken inside the rim at a mouth or a gutter: past the edge's soil where
/// it lies wide (`roadwear::edge`: its reach and the wash, about 0.19). Every column outside it takes it, the asphalt's
/// edge as well as the chamfer's foot: with the foot alone at 0.14 the soil stayed on the strip, a tan line 0.3 m wide
/// between the road and a junction's asphalt (Theux route 3837 m). Not past the ribbon's half-edge column (about 0.25):
/// at 0.36, the soil's whole reach, those columns took one u too and drew the texture as bars along the road (Theux
/// route 4790-4805 m). Mirrored about it instead, the triangles across it folded the texture into streaks across the
/// road (route 4796 m).
const FLUSH: f32 = 0.2;
/// Metres either side of a side road its mouth's hand dirt reaches over a junction's paved ground.
const PAD_MUD: f64 = 4.;
/// Metres inside the stage road's paved edge it reaches, under the ribbon's fading edge.
const MUD_UNDER: f64 = 0.3;
/// A chamfer's foot takes this much more, less towards the asphalt's edge (none from [`FLUSH_EDGE`] of the width in).
const FLUSH_FOOT: f32 = 0.03;
const FLUSH_EDGE: f32 = 0.05;
/// The ground's soil along the paved edge reaches [`verge::soil_reach`] times this (the ground's corners stand further
/// apart than the picture's pixels, and the materials mix by height: the band draws narrower than its ramp).
const EDGE_SOIL: f64 = 1.6;
const EDGE_SOIL_WOODS: f64 = 1.3;
/// The crown cover over about 20 m from which a roadside is a wood's.
const EDGE_SOIL_COVER: f32 = 0.45;
/// A ground triangle with a side over this takes no edge soil, metres.
const EDGE_SOIL_SPAN: f64 = 3.5;
/// Shrubs within a 6 m square about a side's point that make its sward rank (`crate::sward`'s default): a row, not a bush.
const SHRUB_ROW: usize = 2;
/// The near picture's class tint and soil variation feather over [`CLASS_FEATHER`] metres once this far from the paved
/// edge (none within .0 m, whole at .1 m): near the road every pixel keeps its class, further out neighbouring parcels
/// of field read as one with soft variation instead of jumping in ground colour at their borders. The woods' litter
/// fades out over the same metres where the crown cover is low (scattered trees read as pasture again); closed woods
/// keep their floor at any distance.
const CLASS_NEAR: (f64, f64) = (40., 65.);
const CLASS_FEATHER: f64 = 16.;

/// Patch noise (0..1) at a ground point: two lumpy fields stretched across each other (1.6 x 4.1 m and 4.7 x 1.9 m)
/// and a slow one (11 m), so the patches are neither round nor one size.
fn patches(seed: u64, p: [f64; 3]) -> f64 {
    let n = |s: u64, a: f64, b: f64| road::noise(seed + s, p[0] / a, p[1] / b, 1 << 24, 1 << 24);
    0.4 * n(0, VERGE_PATCH * 0.64, VERGE_PATCH * 1.64)
        + 0.4 * n(100, VERGE_PATCH * 1.88, VERGE_PATCH * 0.76)
        + 0.2 * n(200, 11., 11.)
}
/// Open ground within `WOOD_GRASS_REACH` m of a wood's crowns (coverage over the ramp's ends) draws the woods' grass.
const WOOD_GRASS_REACH: f64 = 36.;
const WOOD_GRASS_RAMP: (f64, f64) = (0.2, 0.8);
/// Or with trunks (any size) within `.0` m, as many as `.1` for the whole ramped from `.2` to `.3` of it: a clearing among
/// scattered trees.
const WOOD_STAND: (f64, f64, f64, f64) = (50., 12., 0.05, 0.2);
/// The woods' grass only grows within `.0` m of the paved edge, fading out to `.1` m.
const WOOD_VERGE: (f64, f64) = (14., 22.);

fn ramp(x: f64, a: f64, b: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The woods' litter's weight `edge` m off the paved edge, before its patches: on the forest floor past its short grass
/// strip (`sward::Side::floor`, the strip's width; whole [`crate::sward::FLOOR_RAMP`] m further), else from
/// [`VERGE_LITTER`], or with the verge look from [`VERGE_LITTER_LOOK`] moved by `look`'s jitter (m).
fn verge_litter(edge: f64, floor: Option<f64>, look: Option<f64>) -> f64 {
    match (floor, look) {
        (Some(strip), _) => ramp(edge, strip, strip + crate::sward::FLOOR_RAMP),
        (None, Some(jitter)) => ramp(edge + jitter, VERGE_LITTER_LOOK.0, VERGE_LITTER_LOOK.1),
        (None, None) => ramp(edge, VERGE_LITTER.0, VERGE_LITTER.1),
    }
}

/// A ground value where the forest floor holds `share` of it (`sward::Map::floor`): `floor` where whole, `grass` where
/// none, linear between, each asked only where it counts (a side off the floor's ends reads as before).
fn mix(share: f64, floor: impl Fn() -> f64, grass: impl Fn() -> f64) -> f64 {
    match share {
        s if s >= 1. => floor(),
        s if s <= 0. => grass(),
        s => floor() * s + grass() * (1. - s),
    }
}

/// Whether the woods' litter patches ([`woods_verge_patch`]) may cut a side's verge: not a forest floor's continuous
/// short strip beside lighter crowns (Chevron s1275 left: a green edge under the tree in the video; the patches cut the
/// strip into blobs), under dense crowns ([`crate::sward::FLOOR_STRIP`].0) and elsewhere yes.
fn litter_patches(floor: Option<f64>) -> bool {
    floor.is_none_or(|strip| strip <= crate::sward::FLOOR_STRIP.0)
}

/// Where a wooded verge is leaf litter rather than grass, 0 to 1 (lumpy patches): the ground's litter and the GPU sward's
/// gaps share it.
fn woods_verge_patch(p: [f64; 3]) -> f64 {
    ramp(patches(79, p), 0.62, 0.85)
}

/// How wooded the ground beside the road is at `(e, n)`: crowns within [`WOOD_GRASS_REACH`] or a stand of trunks,
/// fading out across [`WOOD_VERGE`] so far hillsides and open fields keep their own grass.
fn woods_beside_road(crowns: &litter::Crowns, along: &detail::Along, e: f64, n: f64) -> f64 {
    let edge = along.clearance(e, n).unwrap_or(f64::MAX);
    let beside = 1. - ramp(edge, WOOD_VERGE.0, WOOD_VERGE.1);
    let stand = f64::from(crowns.stand(e, n, WOOD_STAND.0, WOOD_STAND.1));
    let coverage = f64::from(crowns.coverage(e, n, WOOD_GRASS_REACH));
    beside * ramp(coverage, WOOD_GRASS_RAMP.0, WOOD_GRASS_RAMP.1).max(ramp(stand, WOOD_STAND.2, WOOD_STAND.3))
}

/// The ground's colour by ring (near ground, vista, far ring): the tile's side and the metres per pixel.
pub(crate) fn rings(near: f64) -> [(f64, f64); 3] {
    [(SCENERY_CELL, near), (SCENERY_CELL * 4., 4.), (SCENERY_CELL * 16., 16.)]
}
const RING_LETTER: [char; 3] = ['n', 'v', 'f'];
/// Pixels of each ground image beyond its tile on every side, so faces that straddle a tile's edge and the filtering
/// at it still find the picture.
const IMAGE_MARGIN: u32 = 8;
/// Metres after which the detail layers' coordinates repeat together (grass 2.5 m, rock 1.5 m).
pub(crate) const DETAIL_PERIOD: f64 = 15.;

/// The ground picture the near ring holds for the point `(e, n)`: its south-west corner, side in metres and pixels.
pub fn near_tile(near: f64, e: f64, n: f64) -> ([f64; 2], f64, u32) {
    let size = SCENERY_CELL;
    let (side, margin) = image_rect(0, near);
    let corner = [(e / size).floor() * size - margin, (n / size).floor() * size - margin];
    (corner, side, (side / near) as u32)
}

/// The picture of a square of ground: `(E0, N0)` its south-west corner, its side in metres and its pixels per side;
/// width, height and RGBA rows from the north, `None` for none.
pub type GroundImage<'a> = &'a (dyn Fn([f64; 2], f64, u32) -> Option<(u32, u32, Vec<u8>)> + Sync);

/// A converted stage's colour grade (`[ReRbrAir]` of `settings.ini`): `saturation` and `exposure` scale the
/// post pass's own, `sun_tint` tints the sun's direct light at unit luminance, and `grade` is a 32 x 256 RGBA PNG
/// (x green, y blue * 16 + red) the composite samples as its 3D look-up table. `sun_stops` is how many stops down a
/// fully sunlit view is exposed (the renderer's 1.5 when absent), `sky_tint` how much of its colour the sky's light on the
/// stage keeps (1, the renderer's, when absent; 0 grey); `clouds` (a `viewer --clouds` word), `clock`
/// (`HH:MM`, local solar) and `day` (of the year) are the sky, hour and date the stage is driven at when the player
/// names none. Absent keys leave the frame as it was; without the option the stage's files are byte-identical.
#[derive(Default)]
pub struct Air {
    pub saturation: Option<f32>,
    pub exposure: Option<f32>,
    pub sun_tint: Option<[f32; 3]>,
    pub sun_stops: Option<f32>,
    pub sky_tint: Option<f32>,
    pub clouds: Option<String>,
    pub clock: Option<String>,
    pub day: Option<u32>,
    pub grade: Option<Vec<u8>>,
}

impl Air {
    /// The `[ReRbrAir]` section's grade lines, each absent key left out (`grade` the file's name in
    /// `Textures.zip`). Without the option the settings stay the fixed string.
    fn settings(&self, grade: Option<&str>) -> String {
        let mut ini = SETTINGS_INI.to_string();
        if let Some(saturation) = self.saturation {
            ini += &format!("saturation={saturation}\n");
        }
        if let Some(exposure) = self.exposure {
            ini += &format!("exposure={exposure}\n");
        }
        if let Some([r, g, b]) = self.sun_tint {
            ini += &format!("sun_tint={r}, {g}, {b}\n");
        }
        if let Some(stops) = self.sun_stops {
            ini += &format!("sun_stops={stops}\n");
        }
        if let Some(tint) = self.sky_tint {
            ini += &format!("sky_tint={tint}\n");
        }
        if let Some(clouds) = &self.clouds {
            ini += &format!("clouds={clouds}\n");
        }
        if let Some(clock) = &self.clock {
            ini += &format!("clock={clock}\n");
        }
        if let Some(day) = self.day {
            ini += &format!("day={day}\n");
        }
        if let Some(grade) = grade {
            ini += &format!("grade={grade}\n");
        }
        ini
    }
}

/// The look-up table's PNG checked (32 x 256 RGBA8, what the composite reads) and stored in the texture bank:
/// the file's name for `settings.ini`.
fn grade_texture(bank: &mut TextureZip, bytes: &[u8]) -> Result<String, String> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().map_err(|e| format!("grade: {e}"))?;
    let (w, h) = (reader.info().width, reader.info().height);
    if (w, h) != (32, 256) {
        return Err(format!("grade: {w} x {h}, need 32 x 256"));
    }
    if reader.info().color_type != png::ColorType::Rgba || reader.info().bit_depth != png::BitDepth::Eight {
        return Err("grade: need an 8-bit RGBA PNG".into());
    }
    let mut check = vec![0u8; 32 * 256 * 4];
    reader.next_frame(&mut check).map_err(|e| format!("grade: {e}"))?;
    bank.put(bytes.to_vec(), "png")
}

pub struct Paved {
    pub width: Vec<f64>,
    pub shift: Vec<f64>,
}

/// What a stage is made from.
pub struct Input<'a> {
    /// The road's centre line in the stage frame with its width per point; z is ignored (taken from `ground`).
    pub line: Line,
    /// The paved strip where the drawn road and the road surface of the collision lie, per point of `line`: its width
    /// and the offset of its middle from the line (left of travel positive); `None` for `line`'s width, centred.
    pub paved: Option<Paved>,
    /// Arc lengths on `line` of the start and finish (the stage keeps `Options::margins` before and after, [`Course`]).
    pub start: f64,
    pub finish: f64,
    /// Terrain height at (x, y), `None` outside the data.
    pub ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync),
    /// The bridges: `ground` holds each as a causeway (the collision), drawn instead as a slab with parapets over
    /// `bare`, the ground without them (the valley under the deck), which is also what trees stand on. Both or neither.
    /// The two agree outside each bridge's `bounds` grown by `profile::reach(line)` (the ground is opened only inside).
    pub bridges: &'a [Bridge],
    pub bare: Option<&'a (dyn Fn(f64, f64) -> Option<f64> + Sync)>,
    /// Coarser terrain over a wider box for the vista, `None` for none.
    pub far_ground: Option<&'a (dyn Fn(f64, f64) -> Option<f64> + Sync)>,
    /// The ground's colour from imagery, `None` for flat green; and the credit line it owes.
    pub ground_image: Option<(GroundImage<'a>, &'a str)>,
    /// A grade over each ground tile's picture, after the road's colour was read from the plain imagery.
    pub ground_grade: Option<fn(&mut [u8])>,
    /// The grade for the vista and far ring (`ground_grade` when `None`).
    pub far_grade: Option<fn(&mut [u8])>,
    /// A converted stage's colour grade, written into `settings.ini`'s `[ReRbrAir]` (`Air::settings`).
    /// Without it the stage's files are byte-identical.
    pub air: Option<Air>,
    /// `[ReRbrGrass]` keys overriding the defaults (`key=value;...`; empty for none): the near and vista ground tiles are marked
    /// `ReRbrGrass=1`, a cover map and a November atlas go in the textures ([`crate::meadow`]) and the renderer's GPU grass
    /// grows on them. Without it the stage's files are byte-identical.
    pub grass_fx: Option<&'a str>,
    /// The land-class photo pack (`--ground-class DIR`: `meadow`, `crop`, `plough`, `lawn`, `yard`; needs `ground_detail`) and
    /// the OSM land use that names the classes where it speaks ([`crate::landclass`]). Without the pack nothing changes.
    pub ground_class: Option<&'a Path>,
    pub landuse: Option<&'a crate::osm::Landuse>,
    /// LiDAR trees and the models they are drawn from (cards only), `None` for none.
    pub trees: Option<(&'a [TreePlacement], &'a Models)>,
    /// The trees the hand edits took away (`edits::felled`): not drawn, but where they stood in a wood the ground stays
    /// the wood's floor (a clear-fell is brash and stumps on litter, not meadow).
    pub felled: &'a [TreePlacement],
    /// Utility poles, pylons and their wires from the LiDAR, `None` for none.
    pub poles: Option<&'a poles::Set>,
    /// Buildings (walls and roofs) beside the road, `None` for none.
    pub buildings: Option<&'a buildings::Set>,
    /// The buildings' dump rows (`authoring::building_objects`), for `--objects`.
    pub building_dump: Option<&'a [serde_json::Value]>,
    /// OSM walls, fences and guard rails beside the road, `None` for none.
    pub barriers: Option<&'a [osm::Way]>,
    /// Guard rails of the hand list, as arcs of the cut's fitted line (converted from route metres in `cli`).
    pub rails: &'a [barriers::Rail],
    /// Pasture fences of the hand list, as arcs of the cut's fitted line (converted from route metres in `cli`).
    pub fences: &'a [barriers::Fence],
    /// Signs, furniture and chevron boards, `None` for none.
    pub props: Option<&'a props::Input>,
    /// Hand edits: props placed, and generated trees, shrubs, grass and props dropped (`edits`), `None` for none.
    pub edits: Option<&'a crate::edits::Applied<'a>>,
    /// The full stage's driveline s of this piece's driveline s 0 (`--full-stage`), `None` for a stage that is its own.
    pub s_offset: Option<f64>,
    /// Library models to place (`propmodel`, the edits' model props): the library and where each stands.
    pub model_props: Option<(&'a propmodel::Models, &'a [propmodel::Placed])>,
    /// Belgian sign faces (`signfaces`, `--sign-faces`), `None` for flat plates.
    pub sign_faces: Option<&'a crate::signfaces::SignFaces>,
    /// The stage's own rally pictures (`--rally-art DIR`), `None` for the drawn ones.
    pub rally_art: Option<&'a std::path::Path>,
    /// Stubs of the side roads at junctions (`osmroads`): drawn as road ribbons, road surface in the collision.
    pub side_roads: &'a [SideRoad],
    /// The survey's borders of paved ground (`picc::paved_borders`), for the junctions.
    pub borders: &'a [Vec<[f64; 2]>],
    /// Gravel yards, farm drives and dirt tracks (`yards`): their ground triangles take a loose surface id.
    pub yards: Option<&'a crate::yards::Yards>,
    /// Unpaved ways drawn as ribbons (`tracks`; needs `ground_detail` for its photos).
    pub tracks: &'a [crate::tracks::Track],
    /// Tufts of long grass, dead stalks and weeds on the verge (`grass`): cards, no collision.
    pub verge_grass: bool,
    /// With `verge_grass`, the long strips of blades between the tufts; without them the tufts are denser
    /// ([`crate::grass::Context::dense`]).
    pub verge_strips: bool,
    /// Marshals, photographers and crowds of up to 5 go to `crowd.json` for the renderer's figures instead of being
    /// drawn (`--rally-people figures`; [`props::Context::rally_figures`]).
    pub rally_figures: bool,
    /// A folder with an asphalt photo (`*diff*.jpg`) for the road, tinted to the imagery's road colour (needs
    /// `ground_image`; else a grey); `None` for the flat colour.
    pub road_texture: Option<&'a Path>,
    /// The road's look from the video (needs `road_texture`) with the offset that maps its ranges onto the course
    /// (`input.start`, which `cli` also passes as the look's origin after converting its route metres to fitted arcs):
    /// a long texture of wear and leaves, a light gain per section, paint over the marked stretches.
    pub road_look: Option<(&'a crate::look::Look, f64)>,
    /// Concrete gutters beside the paved edge (as `road_look`'s ranges and origin): flush on the ground or raised kerbs,
    /// road surface in the collision, no verge paint beside them.
    pub gutters: Option<(&'a [crate::gutters::Run], f64)>,
    /// The asphalt's raised edge and unevenness (`pavement`); `None` leaves the road as the terrain gives it.
    pub pavement: Option<&'a crate::pavement::Spec>,
    /// A folder with `grass_ground` and `rock_ground_02` (Poly Haven, CC0): their detail is drawn over the near
    /// ground's picture, the rock on steep faces (needs `ground_image`); `None` for the picture alone.
    pub ground_detail: Option<&'a Path>,
    /// A folder with `forest_leaves_02` and `rock_face_04` (Poly Haven, CC0): leaf litter under the woods and a rock face
    /// texture on the LiDAR's rock faces, over `ground_detail`'s layers.
    pub woods_detail: Option<&'a Path>,
    /// The surf pack's November photos (`mud_grass`, `stone_rubble`, `slate_roof`, `render_plaster`,
    /// `timber_boards`, `gravel`; needs `ground_detail`): overrides its photos slot by slot, rendered houses and
    /// boarded sheds on a second material; `None` for the base pack alone.
    pub surf_ground: Option<&'a Path>,
    /// The surf pack's woods photos (`leaf_litter`, `rock_schist`; needs `woods_detail`).
    pub surf_woods: Option<&'a Path>,
    /// `--ground-material BAND,TINT` ([`detail::Pack::height`]): the near ground's layers as materials mixed by height.
    pub ground_material: Option<[f32; 2]>,
    /// `--tuft-cards DIR`: the verge tufts drawn from photographed clumps ([`crate::grass::prototype`]), square cards.
    pub tuft_cards: Option<&'a Path>,
    /// `--mud-detail DIR`: the road dirt from photo layers ([`crate::muddetail::MudDetail`]); without it the
    /// procedural aprons are built, unchanged byte for byte.
    pub mud_detail: Option<&'a Path>,
    /// Rock faces in the cuttings (`rock`): painted slate and moss in the near ground's picture, the rock detail over them.
    pub rock: Option<&'a crate::rock::Rock<'a>>,
    pub title: String,
    /// What it was made from, for the provenance file.
    pub source: String,
    pub country: Option<&'static str>,
    /// Latitude and longitude of the venue, degrees.
    pub place: Option<[f64; 2]>,
    /// Draw trees by distance ([`crate::treeset`]'s `ROADSIDE_BAND`, `MESH_FULL`, `MESH_REDUCED`; `--near-mesh`); else the writer's
    /// default range.
    pub near_mesh: bool,
    /// What the distances at which things change their drawing are multiplied by (`--lod-reach`, 1: as built before):
    /// the trees' mesh bands or model range, the shrubs' mesh range, the verge tufts' and strips' reach.
    pub lod_reach: f64,
    /// Far woods and tree lines over the vista and far ring ([`crate::fartrees`]; `--far-trees`, needs `trees`, `ground_image`
    /// and a vista): drawn only, written after the collision, so nothing else changes.
    pub far_trees: bool,
    /// The yellow and green stands' mid layer of shrubs ([`crate::stands::understorey`]; `--tree-scatter`, needs `trees` and a tree-set): drawn only.
    pub tree_scatter: bool,
    /// Roots, stones and fallen branches on the woods' banks ([`crate::bankprops`]; `--bank-props`, needs `trees`): drawn only.
    pub bank_props: bool,
}

impl<'a> Input<'a> {
    /// The woods' crowns over the ground: the standing trees' and the felled ones' ([`Input::felled`]).
    fn crowns(&self) -> Option<litter::Crowns> {
        let (placements, _) = self.trees?;
        Some(if self.felled.is_empty() {
            litter::Crowns::new(placements)
        } else {
            litter::Crowns::new(&[placements, self.felled].concat())
        })
    }

    /// The photo folders the build reads: the base packs (`ground_detail`, `woods_detail`) overridden slot by
    /// slot by the surf packs (`surf_ground`, `surf_woods`); `None` without `ground_detail`.
    pub fn photo_pack(&self) -> Option<detail::Pack<'a>> {
        Some(detail::Pack {
            ground: self.ground_detail?,
            woods: self.woods_detail,
            surf_ground: self.surf_ground,
            surf_woods: self.surf_woods,
            height: self.ground_material,
        })
    }
}

pub struct Options {
    pub out: PathBuf,
    pub name: String,
    pub replace: bool,
    pub control: Control,
    /// Road kept before the start and past the finish, metres (default 50 and 40).
    pub margins: [f64; 2],
    /// Half width of the modelled ground either side of the line, metres.
    pub ground_half_width: f64,
    /// Half width of the 1 m ground that is also collision, metres.
    pub collision_half_width: f64,
    /// Half width of the 1 m ground (the rest is 4 m), metres; the road band needs it under itself (default 15).
    pub fine_half_width: f64,
    /// Half width of the ground whose 1 m cells split in four where the terrain bends (a ditch); 0 for never.
    pub detail_half_width: f64,
    /// Reach of the draw-only vista around the line, metres; 0 for none. Past [`VISTA_REACH`] a coarser far ring.
    pub vista_half_width: f64,
    /// RBR surface ids of the road and of the ground.
    pub road_surface: u8,
    pub ground_surface: u8,
    /// Metres per pixel of the near ground's pictures (0.5; the ortho's own is 0.25).
    pub near_per_pixel: f64,
    /// Also collect the full placement dump for `--objects` (`Report::objects`): pure observation, the stage's files
    /// are identical with and without it.
    pub dump_objects: bool,
}

impl Options {
    /// Defaults: no replacing, messages discarded and never cancelled, 150 m of ground either side, 60 m of it collision, tarmac (37) road on grass (113).
    pub fn new(out: PathBuf, name: String) -> Self {
        Self {
            out,
            name,
            replace: false,
            control: Control::new(|_| {}, std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))),
            margins: [50., 40.],
            ground_half_width: 150.,
            collision_half_width: 60.,
            fine_half_width: 15.,
            detail_half_width: 0.,
            vista_half_width: 0.,
            road_surface: 37,
            ground_surface: 113,
            near_per_pixel: 0.5,
            dump_objects: false,
        }
    }
}

#[derive(Debug)]
pub struct Report {
    pub folder: PathBuf,
    pub length: f64,
    pub physics: &'static str,
    pub drawn_triangles: usize,
    /// Of the drawn triangles, those of the vista and of the far ring.
    pub vista_triangles: usize,
    pub far_triangles: usize,
    pub collision_triangles: usize,
    pub max_cell_vertices: usize,
    /// Ground tiles that got an image of their own.
    pub ground_images: usize,
    /// Trees drawn (within the draw corridor, on terrain) and the triangles of their cards.
    pub trees: usize,
    pub tree_triangles: usize,
    /// Buildings drawn and their triangles.
    pub buildings: usize,
    pub building_triangles: usize,
    /// The full placement dump (`Options::dump_objects`), for `--objects`.
    pub objects: Option<serde_json::Value>,
}

/// Writes the stage to `options.out/options.name` through a staging folder: a failed or cancelled build leaves nothing,
/// a replaced one is swapped in whole.
pub fn build(input: &Input, options: &Options) -> Result<Report, String> {
    let name = Path::new(&options.name);
    if options.name.is_empty() || name.components().count() != 1 || name.file_name().is_none() {
        return Err("the stage name must be one folder name".into());
    }
    check_distances(options.ground_half_width, options.collision_half_width, 1000.)?;
    if options.collision_half_width > options.ground_half_width {
        return Err("the collision half width is over the ground's".into());
    }
    let (n, length) = (input.line.points.len(), input.line.length());
    if n < 2 || input.line.width.len() != n {
        return Err("the line needs two points and a width per point".into());
    }
    if !(0. ..=length).contains(&input.start) || !(input.start < input.finish && input.finish <= length) {
        return Err(format!("start {} and finish {} must lie on the line (0..{length})", input.start, input.finish));
    }
    let to = Destination {
        out: &options.out,
        name: &options.name,
        replace: options.replace,
        marker: BUILD_FILE,
        prefix: "tm",
        replaces: "this builder made",
    };
    let (report, folder) = publish(&to, |staging| write(input, options, staging))?;
    Ok(Report { folder, ..report })
}

/// The lattice cells of `size` metres whose centre lies within `radius` of `line`, in order.
fn cells(line: &Line, radius: f64, size: i64) -> Vec<(i64, i64)> {
    let reach = (radius / size as f64).ceil() as i64;
    let mut set = HashSet::new();
    let mut s = 0.0_f64;
    loop {
        let p = line.sample(s.min(line.length())).0;
        let (ci, cj) = ((p[0] / size as f64).floor() as i64, (p[1] / size as f64).floor() as i64);
        for i in ci - reach..=ci + reach {
            for j in cj - reach..=cj + reach {
                let centre = |c: i64| (c as f64 + 0.5) * size as f64;
                if (centre(i) - p[0]).hypot(centre(j) - p[1]) <= radius {
                    set.insert((i, j));
                }
            }
        }
        if s >= line.length() {
            break;
        }
        s += size as f64 * 0.5;
    }
    let mut cells: Vec<_> = set.into_iter().collect();
    cells.sort_unstable();
    cells
}

/// The terrain sampled at whole and half metres, each point once; the points are named in half metres.
struct Lattice<'a> {
    ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync),
    heights: HashMap<(i64, i64), Option<f64>>,
}

impl Lattice<'_> {
    /// The height at `(x2 / 2, y2 / 2)` metres.
    fn height2(&mut self, x2: i64, y2: i64) -> Option<f64> {
        *self.heights.entry((x2, y2)).or_insert_with(|| (self.ground)(x2 as f64 / 2., y2 as f64 / 2.))
    }

    fn height(&mut self, i: i64, j: i64) -> Option<f64> {
        self.height2(2 * i, 2 * j)
    }

    fn normal(&mut self, i: i64, j: i64, step: i64) -> [f32; 3] {
        self.normal2(2 * i, 2 * j, 2 * step)
    }

    /// The upward unit normal at `(x2, y2)` from the heights `step2` half metres either side (one-sided at a missing one).
    fn normal2(&mut self, x2: i64, y2: i64, step2: i64) -> [f32; 3] {
        let centre = self.height2(x2, y2);
        let step = step2 as f64 / 2.;
        let mut slope =
            |di: i64, dj: i64| match (self.height2(x2 - di, y2 - dj), centre, self.height2(x2 + di, y2 + dj)) {
                (Some(a), _, Some(b)) => (b - a) / (2. * step),
                (Some(a), Some(c), None) => (c - a) / step,
                (None, Some(c), Some(b)) => (b - c) / step,
                _ => 0.,
            };
        let (dx, dy) = (slope(step2, 0), slope(0, step2));
        let l = (dx * dx + dy * dy + 1.).sqrt();
        [(-dx / l) as f32, (-dy / l) as f32, (1. / l) as f32]
    }
}

/// Metres beside a side road's or a track's strip whose ground is meshed in 1 m cells (a bed's feather, `roadbed`, and a
/// metre).
const WAY_FINE: f64 = 3.5;

/// A fine cell is split into 0.5 m ones where the terrain at its edges' middles and its centre lies this far (metres)
/// off the flat faces of the 1 m cell.
const SPLIT: f64 = 0.05;

/// The ground's triangles, clockwise seen from above (the BTB mesh's winding): `(collision, drawn only)`, each cell
/// left out where a corner has no terrain. Cells are 1 m within `fine_half_width` of the line, [`COARSE`] beyond;
/// those within `collision_half_width` are collision. (1 m cells out to 60 m put 21 k faces in one BTB collision cell
/// at the Chevron hairpins, near the 65 536-corner limit.) A coarse cell beside a fine one is a fan from its middle over a boundary that has the
/// fine lattice's points on that side, so the two meet without a crack. Planar UVs in world metres over [`UV_PERIOD`]
/// about `anchor`. Within `detail_half_width` of the line a fine cell whose terrain bends off its flat faces by over
/// [`SPLIT`] is four cells of 0.5 m (a ditch the 1 m lattice would step over); an edge it shares with a cell that is not
/// split stays straight, so no crack opens.
#[allow(clippy::too_many_arguments)]
fn ground_triangles(
    line: &Line,
    ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    half_width: f64,
    collision_half_width: f64,
    fine_half_width: f64,
    detail_half_width: f64,
    surface: u8,
    anchor: [f64; 2],
    ways: &[Line],
) -> (Vec<Triangle>, Vec<Triangle>) {
    let collides: HashSet<_> = cells(line, collision_half_width, COARSE).into_iter().collect();
    let mut fine: HashSet<_> = cells(line, fine_half_width.min(collision_half_width), COARSE).into_iter().collect();
    // Every way's ground too: on the 4 m cells a side road's bed and the banks beside it were folded into flat facets,
    // humps of 15-25 cm across and along the lane (Theux route 1866 m, 14-20 m out; the user's note 16).
    for way in ways {
        let reach = way.width.iter().copied().fold(0., f64::max) / 2. + WAY_FINE;
        fine.extend(cells(way, reach, COARSE).into_iter().filter(|c| collides.contains(c)));
    }
    let all = cells(line, half_width, COARSE);
    let detail: Vec<(i64, i64)> = if detail_half_width > 0. {
        let near = cells(line, detail_half_width, 1);
        near.into_iter().filter(|(i, j)| fine.contains(&(i.div_euclid(COARSE), j.div_euclid(COARSE)))).collect()
    } else {
        Vec::new()
    };
    // The terrain is nearly all of this function's time, and a point's height is its own: the points the cells below
    // ask for (their corners and the normals' neighbours, the split cells' half metres) are sampled first, on every
    // thread. One missed here is sampled when asked.
    let mut wanted: HashSet<(i64, i64)> = HashSet::new();
    for &(ci, cj) in &all {
        let (step, last) = if fine.contains(&(ci, cj)) { (1, COARSE + 1) } else { (COARSE, 2) };
        for (a, b) in (-1..=last).flat_map(|a| (-1..=last).map(move |b| (a, b))) {
            wanted.insert((2 * (ci * COARSE + a * step), 2 * (cj * COARSE + b * step)));
        }
        wanted.insert((2 * ci * COARSE + COARSE, 2 * cj * COARSE + COARSE));
    }
    for &(i, j) in &detail {
        wanted.extend((0..3).flat_map(|dx| (0..3).map(move |dy| (2 * i + dx, 2 * j + dy))));
    }
    let heights = {
        use rayon::prelude::*;
        wanted.into_par_iter().map(|(x2, y2)| ((x2, y2), ground(x2 as f64 / 2., y2 as f64 / 2.))).collect()
    };
    let mut lattice = Lattice { ground, heights };
    // The cells to split (1 m cells by their lower corner), found before any is drawn so a split cell knows its neighbours.
    let mut split: HashSet<(i64, i64)> = HashSet::new();
    for (i, j) in detail {
        let (x, y) = (2 * i, 2 * j);
        let mut h = |dx: i64, dy: i64| lattice.height2(x + dx, y + dy);
        let [Some(h00), Some(h01), Some(h10), Some(h11)] = [(0, 0), (0, 2), (2, 0), (2, 2)].map(|(a, b)| h(a, b))
        else {
            continue;
        };
        // Flat faces: the diagonal runs from (1, 0) to (0, 1) as drawn below.
        let flat = [
            (1, 0, (h00 + h10) / 2.),
            (0, 1, (h00 + h01) / 2.),
            (2, 1, (h10 + h11) / 2.),
            (1, 2, (h01 + h11) / 2.),
            (1, 1, (h10 + h01) / 2.),
        ];
        if flat.iter().any(|&(dx, dy, z)| h(dx, dy).is_some_and(|v| (v - z).abs() > SPLIT)) {
            split.insert((i, j));
        }
    }
    let (mut near, mut far) = (Vec::new(), Vec::new());
    for (ci, cj) in all {
        let corner = |lattice: &mut Lattice, i: i64, j: i64, step: i64| {
            let z = lattice.height(i, j)?;
            let uv = [((i as f64 - anchor[0]) / UV_PERIOD) as f32, ((j as f64 - anchor[1]) / UV_PERIOD) as f32];
            Some(([i as f64, j as f64, z], uv, lattice.normal(i, j, step)))
        };
        // The same at half metres, on an edge of a split cell: straight where the neighbour is not split.
        let half = |lattice: &mut Lattice, x2: i64, y2: i64, straight: Option<[(i64, i64); 2]>| {
            let z = match straight {
                Some([a, b]) => (lattice.height2(a.0, a.1)? + lattice.height2(b.0, b.1)?) / 2.,
                None => lattice.height2(x2, y2)?,
            };
            let (x, y) = (x2 as f64 / 2., y2 as f64 / 2.);
            let uv = [((x - anchor[0]) / UV_PERIOD) as f32, ((y - anchor[1]) / UV_PERIOD) as f32];
            Some(([x, y, z], uv, lattice.normal2(x2, y2, 1)))
        };
        let triangle = |c: [([f64; 3], [f32; 2], [f32; 3]); 3]| Triangle {
            pos: c.map(|v| v.0),
            uv: c.map(|v| v.1),
            normal: c.map(|v| v.2),
            material: Some(u32::from(surface)),
        };
        let (i0, j0) = (ci * COARSE, cj * COARSE);
        // The sides (bottom, right, top, left) that meet a fine cell, as points ccw from the cell's corners.
        let sides = [
            ((0, -1), (0, 0), (1, 0)),
            ((1, 0), (COARSE, 0), (0, 1)),
            ((0, 1), (COARSE, COARSE), (-1, 0)),
            ((-1, 0), (0, COARSE), (0, -1)),
        ];
        let touching = |(d, ..): &((i64, i64), _, _)| fine.contains(&(ci + d.0, cj + d.1));
        let out = if collides.contains(&(ci, cj)) { &mut near } else { &mut far };
        if fine.contains(&(ci, cj)) {
            for a in 0..COARSE {
                for b in 0..COARSE {
                    let (i, j) = (i0 + a, j0 + b);
                    if split.contains(&(i, j)) {
                        // Nine points, a middle on each edge straight where the neighbour across it is whole.
                        let whole = |d: (i64, i64)| !split.contains(&(i + d.0, j + d.1));
                        let mut points = Vec::with_capacity(9);
                        for (dy, dx) in (0..3).flat_map(|dy| (0..3).map(move |dx| (dy, dx))) {
                            let (x2, y2) = (2 * i + dx, 2 * j + dy);
                            let straight = match (dx, dy) {
                                (1, 0) if whole((0, -1)) => Some([(x2 - 1, y2), (x2 + 1, y2)]),
                                (1, 2) if whole((0, 1)) => Some([(x2 - 1, y2), (x2 + 1, y2)]),
                                (0, 1) if whole((-1, 0)) => Some([(x2, y2 - 1), (x2, y2 + 1)]),
                                (2, 1) if whole((1, 0)) => Some([(x2, y2 - 1), (x2, y2 + 1)]),
                                _ => None,
                            };
                            points.push(if dx % 2 == 0 && dy % 2 == 0 {
                                corner(&mut lattice, i + dx / 2, j + dy / 2, 1)
                            } else {
                                half(&mut lattice, x2, y2, straight)
                            });
                        }
                        let at = |dx: usize, dy: usize| points[dy * 3 + dx];
                        for (sx, sy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            let [Some(p00), Some(p01), Some(p10), Some(p11)] =
                                [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(dx, dy)| at(sx + dx, sy + dy))
                            else {
                                continue;
                            };
                            out.extend([triangle([p00, p01, p10]), triangle([p10, p01, p11])]);
                        }
                        continue;
                    }
                    let [Some(p00), Some(p01), Some(p10), Some(p11)] = [(0, 0), (0, 1), (1, 0), (1, 1)]
                        .map(|(di, dj)| corner(&mut lattice, i0 + a + di, j0 + b + dj, 1))
                    else {
                        continue;
                    };
                    out.extend([triangle([p00, p01, p10]), triangle([p10, p01, p11])]);
                }
            }
        } else if !sides.iter().any(touching) {
            let [Some(p00), Some(p01), Some(p10), Some(p11)] = [(0, 0), (0, 1), (1, 0), (1, 1)]
                .map(|(di, dj)| corner(&mut lattice, i0 + di * COARSE, j0 + dj * COARSE, COARSE))
            else {
                continue;
            };
            out.extend([triangle([p00, p01, p10]), triangle([p10, p01, p11])]);
        } else {
            let mut ring = Vec::new();
            for side in &sides {
                let (_, (si, sj), (di, dj)) = *side;
                let stride = if touching(side) { 1 } else { COARSE };
                ring.extend((0..COARSE).step_by(stride as usize).map(|t| (i0 + si + t * di, j0 + sj + t * dj)));
            }
            let step = |&(i, j): &(i64, i64)| if i % COARSE == 0 && j % COARSE == 0 { COARSE } else { 1 };
            let points: Option<Vec<_>> = ring.iter().map(|p| corner(&mut lattice, p.0, p.1, step(p))).collect();
            let (Some(points), Some(middle)) = (points, corner(&mut lattice, i0 + COARSE / 2, j0 + COARSE / 2, COARSE))
            else {
                continue;
            };
            out.extend((0..points.len()).map(|k| triangle([middle, points[(k + 1) % points.len()], points[k]])));
        }
    }
    (near, far)
}

/// Segments of a line binned in plan, to ask how far a point is from the road and how wide the road is there.
struct Roadside<'a> {
    line: &'a Line,
    /// The road's middle's offset from the line, left positive, as a line's `width`.
    shift: &'a Line,
    bins: HashMap<(i64, i64), Vec<usize>>,
}

impl<'a> Roadside<'a> {
    const BIN: f64 = 8.;

    fn new(line: &'a Line, shift: &'a Line) -> Self {
        let bin = |v: f64| (v / Self::BIN).floor() as i64;
        let mut bins: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, w) in line.points.windows(2).enumerate() {
            for x in bin(w[0][0].min(w[1][0]))..=bin(w[0][0].max(w[1][0])) {
                for y in bin(w[0][1].min(w[1][1]))..=bin(w[0][1].max(w[1][1])) {
                    bins.entry((x, y)).or_default().push(i);
                }
            }
        }
        Self { line, shift, bins }
    }

    /// Whether `p` lies on the road: within half the width of the segment nearest to it, plus `margin`.
    fn on_road(&self, p: [f64; 2], margin: f64) -> bool {
        self.probe(p).map_or(margin >= 0., |(clearance, _)| clearance <= margin)
    }

    /// How far `p` lies outside the paved strip of the segment nearest to it (negative inside) and the road's height
    /// there; `None` where no segment is within a bin.
    fn probe(&self, p: [f64; 2]) -> Option<(f64, f64)> {
        self.locate(p).map(|(clearance, z, _)| (clearance, z))
    }

    /// The cells a point with a [`Self::probe`] clearance under `reach` lies in: the clearance is the distance to a
    /// segment less the road's half width and the middle's offset there, so such a point is within `reach` and the
    /// largest of those of a segment, in its box grown by that much.
    fn within(&self, reach: f64) -> Within {
        let widest = self.line.width.iter().fold(0f64, |m, w| m.max(*w)) / 2.;
        let offset = self.shift.width.iter().fold(0f64, |m, w| m.max(w.abs()));
        let reach = reach + widest + offset + 1e-6;
        let mut cells = HashSet::new();
        for w in self.line.points.windows(2) {
            for x in Within::cell(w[0][0].min(w[1][0]) - reach)..=Within::cell(w[0][0].max(w[1][0]) + reach) {
                for y in Within::cell(w[0][1].min(w[1][1]) - reach)..=Within::cell(w[0][1].max(w[1][1]) + reach) {
                    cells.insert((x, y));
                }
            }
        }
        Within(cells)
    }

    /// [`Self::probe`] with the arc length of the nearest point of the line.
    fn locate(&self, p: [f64; 2]) -> Option<(f64, f64, f64)> {
        self.nearest(p).map(|(across, width, z, arc)| (across.abs() - width * 0.5, z, arc))
    }

    /// The segment nearest to `p`: how far left of the paved strip's middle `p` lies (negative: right), the strip's
    /// width, the road's height and the arc length there.
    fn nearest(&self, p: [f64; 2]) -> Option<(f64, f64, f64, f64)> {
        let bin = |v: f64| (v / Self::BIN).floor() as i64;
        let (bx, by) = (bin(p[0]), bin(p[1]));
        let mut best = (f64::MAX, 0., 0., 0., 0.);
        for x in bx - 1..=bx + 1 {
            for y in by - 1..=by + 1 {
                for &i in self.bins.get(&(x, y)).into_iter().flatten() {
                    let (a, b) = (self.line.points[i], self.line.points[i + 1]);
                    let v = [b[0] - a[0], b[1] - a[1]];
                    let den = v[0] * v[0] + v[1] * v[1];
                    let t = if den > 1e-9 {
                        (((p[0] - a[0]) * v[0] + (p[1] - a[1]) * v[1]) / den).clamp(0., 1.)
                    } else {
                        0.
                    };
                    let r = [p[0] - a[0] - t * v[0], p[1] - a[1] - t * v[1]];
                    let d = r[0].hypot(r[1]);
                    if d < best.0 {
                        let side = if v[0] * r[1] - v[1] * r[0] >= 0. { d } else { -d };
                        let lerp = |w: &[f64]| w[i] * (1. - t) + w[i + 1] * t;
                        let z = self.line.points[i][2] * (1. - t) + self.line.points[i + 1][2] * t;
                        best = (d, lerp(&self.line.width), side - lerp(&self.shift.width), z, lerp(&self.line.at));
                    }
                }
            }
        }
        (best.0 < f64::MAX).then_some((best.2, best.1, best.3, best.4))
    }
}

/// [`Roadside::within`]'s cells.
struct Within(HashSet<(i64, i64)>);

impl Within {
    fn cell(v: f64) -> i64 {
        (v / 2.).floor() as i64
    }

    fn has(&self, p: [f64; 2]) -> bool {
        self.0.contains(&(Self::cell(p[0]), Self::cell(p[1])))
    }
}

/// Columns across the road ribbon (four intervals) and the metres between its sections.
/// Material numbers (before they get names) of a road look's variants and its paint. Each kind's numbers run up from
/// its own base, the bases far enough apart that no count reaches the next: at 100 apart Chevron's 161 road variants ran
/// into the gutters' numbers and drew as their flat concrete.
const ROAD_VARIANT: usize = 10;
/// The road's albedo on top of [`road::DAMP`]: the darker near ground (`ortho` near grade) raised the exposure and the road
/// read 1.46x the video's luma (1.26 before). Road luma ratio over compare-10 (49 frames): median 1.04, IQR 0.94-1.16 (0.7: 1.14).
const ROAD_GAIN: f32 = 0.97;
/// The colour the road's tint keeps (its luminance stays): Crequy's road reads chroma 12.6 at luma 109, ours 19 at 107.
const ROAD_KEEP: f32 = 0.65;
const ROAD_PAINT: usize = 9;
/// The dirt aprons' materials, one per mouth (its own baked fan), and the damp patches' (one per strength and gain).
const DIRT_VARIANT: usize = 300_000;
const DAMP_VARIANT: usize = 400_000;
/// The shoulders' materials, one per light gain and leaf level of the road variants.
const SHOULDER_VARIANT: usize = 500_000;
/// Material ids of the junctions' paved ground: the side road's material without its repairs (`road::Tune::repairs`).
const PAD_VARIANT: usize = 600_000;
/// The gutters' materials, one per light gain.
const GUTTER_VARIANT: usize = 100_000;
/// Metres either way the chamfer's flush reaches past where the edge meets another surface (it fades in over the edge's
/// own length, `pavement`).
const FLUSH_PAD: f64 = 1.;

/// The network's ways besides the roads (`network`): the tracks and the survey's drives, and the tracks' mouths'
/// corners (`tracks::corners`) as outlines.
fn minor_ways(input: &Input, road: &Line, shift: &Line) -> (Vec<Vec<verge::Station>>, Vec<Vec<[f64; 2]>>) {
    let clear = |e: f64, n: f64| clearance(road, shift, e, n);
    let tracks = input.tracks.iter().filter_map(|t| network::strip(&t.points, t.width));
    let drives = input.yards.map_or(&[][..], |y| &y.drives).iter().filter_map(|(l, half)| network::strip(l, 2. * half));
    let corners = input.tracks.iter().flat_map(|t| crate::tracks::corners(t, &clear));
    (tracks.chain(drives).collect(), corners.map(|(c, arc)| [vec![c], arc].concat()).collect())
}

/// The unpaved tracks' materials: wheel ruts and gravel.
const TRACK_RUTS: usize = 200_000;
const TRACK_GRAVEL: usize = 200_001;
/// The gutters' concrete (its texture's mean colour) against the road's colour: Street View's strips are about 1.4 times
/// the asphalt beside them in sun (Chevron 2.55 km), the overcast onboard's barely lighter; at 1.1 they drew 1.24 times
/// it from the seat (lab Chevron s3075), at 1.2 flat 1.75, near white.
const CONCRETE: f32 = 1.02;
/// Metres about a gutter's faces kept clear of the GPU grass.
const GUTTER_GRASS: f64 = 0.05;
const RIBBON_COLUMNS: usize = 5;
const RIBBON_STEP: f64 = 1.;
/// Metres the ribbon floats over the collision surface, so it never z-fights with the faces under it.
pub(crate) const RIBBON_LIFT: f64 = 0.02;
/// Points between two ribbon columns at which the surface is probed, and the most a column is lifted to clear it, metres.
const RIBBON_PROBES: usize = 6;
const RIBBON_MAX_LIFT: f64 = 0.1;
/// How much of the local radius the inner half width may take, as `remesh` has it.
const INSIDE: f64 = 0.75;

/// The road drawn as a strip of its own: a section every metre along `line` (z on the collision surface), its width
/// the line's about a middle `shift` (a line's `width`) from it, each vertex on the surface `grid` under it plus
/// [`RIBBON_LIFT`]. UVs: u over the width, v along over
/// `period` metres, wrapped every 64 periods per triangle so `f32` stays precise. Clockwise, normals up.
pub(crate) fn ribbon(line: &Line, shift: &Line, grid: &Grid, period: f64) -> Vec<Triangle> {
    ribbon_with(line, shift, grid, period, None)
}

/// Columns of a ribbon with the asphalt's edge: the chamfer's foot, the edge, a quarter in, the middle, and the same.
const EDGED_COLUMNS: usize = 7;

/// [`ribbon`], with `pavement`'s chamfer drawn: the outer columns lie at its foot and the next on the edge, so the
/// ragged alpha edge runs over the chamfer's geometry, and u runs over the strip and its two chamfers.
pub(crate) fn ribbon_with(
    line: &Line,
    shift: &Line,
    grid: &Grid,
    period: f64,
    pavement: Option<&crate::pavement::Pavement>,
) -> Vec<Triangle> {
    ribbon_rows(line, shift, grid, period, pavement, &|_| [0.; 2]).0
}

/// [`ribbon_with`] and, for each section row, its two outer edges (right, left) for [`crate::shoulder`], and each
/// triangle's section (the whole metre it starts in); `inset` takes `[right, left]` metres off the ribbon's sides at
/// an arc (a gutter lies there, [`crate::gutters::Inset`]). Where the pavement ties relief to the wear the ribbon
/// takes the band's closer rows and its columns there (`relief::Tied::windows`), so a dip in the collision is drawn.
pub(crate) fn ribbon_rows(
    line: &Line,
    shift: &Line,
    grid: &Grid,
    period: f64,
    pavement: Option<&crate::pavement::Pavement>,
    inset: &dyn Fn(f64) -> [f64; 2],
) -> (Vec<Triangle>, Vec<crate::shoulder::Row>, Vec<u32>) {
    let columns = if pavement.is_some() { EDGED_COLUMNS } else { RIBBON_COLUMNS };
    let length = line.length();
    let n = (length / RIBBON_STEP).floor() as usize + 1;
    let at = |i: usize| (i as f64 * RIBBON_STEP).min(length);
    let heading: Vec<f64> = (0..n)
        .map(|i| {
            let (a, b) = (line.sample((at(i) - 1.).max(0.)).0, line.sample((at(i) + 1.).min(length)).0);
            (b[1] - a[1]).atan2(b[0] - a[0])
        })
        .collect();
    // Curvature, positive turning left, so an inner side stays within its radius over the next few sections.
    let curvature: Vec<f64> = (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
            let turn = (heading[b] - heading[a] + std::f64::consts::PI).rem_euclid(2. * std::f64::consts::PI)
                - std::f64::consts::PI;
            turn / (at(b) - at(a)).max(1e-9)
        })
        .collect();
    // The ribbon's rows: one a metre, and the wear's relief's own; the band's columns where it moves them.
    let (own, spans) = pavement.and_then(|p| p.wear()).map_or_else(|| (&[][..], Vec::new()), |t| t.windows());
    let inside = |s: f64| spans.iter().any(|w| s >= w[0] && s <= w[1]);
    let mut stations: Vec<(f64, Option<usize>)> = (0..n).map(|i| (at(i), Some(i))).collect();
    stations.extend(own.iter().filter(|s| (0. ..length).contains(*s) && s.fract() != 0.).map(|&s| (s, None)));
    stations.sort_by(|a, b| a.0.total_cmp(&b.0));
    stations.dedup_by(|b, a| b.0 == a.0);
    let mut rows = Vec::with_capacity(stations.len());
    let mut edges = Vec::with_capacity(n);
    for &(s, regular) in &stations {
        let i = regular.unwrap_or((s / RIBBON_STEP).floor() as usize).min(n - 1);
        let heading = regular.map_or_else(
            || {
                let (a, b) = (line.sample((s - 1.).max(0.)).0, line.sample((s + 1.).min(length)).0);
                (b[1] - a[1]).atan2(b[0] - a[0])
            },
            |i| heading[i],
        );
        let (centre, half, shifted) = (line.sample(s).0, line.width_along(s) / 2., shift.width_along(s));
        let normal = [-heading.sin(), heading.cos()];
        let (mut left, mut right) = (half + shifted, half - shifted);
        // The band's own edges (the same line, interpolated, not the step of `width_at`) so the ribbon meets its chamfer.
        if let Some(p) = pavement {
            let (lo, hi) = p.edges(s);
            (left, right) = (hi, -lo);
        }
        let [inner_right, inner_left] = inset(s);
        (left, right) = (left - inner_left, right - inner_right);
        for &c in &curvature[i.saturating_sub(4)..=(i + 4).min(n - 1)] {
            if c > 0. {
                left = left.min(INSIDE / c);
            } else if c < 0. {
                right = right.min(INSIDE / -c);
            }
        }
        // Each column's offset from the line and its u: in a window the band's columns from the chamfer's foot to the
        // other's, u over the pavement's frame.
        let middle = columns / 2;
        let band = pavement.filter(|_| inside(s)).map(|p| {
            use rbr_btb_writer::remesh::{Layout, SIDE};
            let (mut l, mut r) = (7f64, 7f64);
            for &c in &curvature[i.saturating_sub(4)..=(i + 4).min(n - 1)] {
                if c > 0. {
                    l = l.min(INSIDE / c);
                } else if c < 0. {
                    r = r.min(INSIDE / -c);
                }
            }
            let base = p.offsets(s, l, r);
            let places = p.feature(s, s, &base).map_or(base, |f| f.1);
            let frame = p.frame(s);
            let offsets: Vec<f64> = places[SIDE - 3..=SIDE + 3].to_vec();
            let us = offsets.iter().map(|o| ((o - frame[0]) / frame[1]) as f32).collect();
            (offsets, us)
        });
        let (offsets, us): (Vec<f64>, Vec<f32>) = match (band, pavement) {
            (Some(band), _) => band,
            (None, None) => (0..columns)
                .map(|c| {
                    // Columns are evenly spread each side of the road's middle (the line's where there is no shift).
                    let reach = (c as f64 - middle as f64).abs() / middle as f64;
                    let offset = shifted
                        + if c < middle {
                            -(right + shifted).max(0.) * reach
                        } else {
                            (left - shifted).max(0.) * reach
                        };
                    (offset, c as f32 / (columns - 1) as f32)
                })
                .unzip(),
            (None, Some(pavement)) => {
                let [wr, wl] = pavement.widths(s);
                let (lo, hi) = (-right, left);
                // Beside a gutter the chamfer reaches only the strip's joint under it, and u keeps the paved edges, so
                // the texture's dark frayed edge lies under the strip: beside it, it read as a kerb's shadow (Chevron
                // s3575, lab before/after).
                let (cr, cl) =
                    ((wr - inner_right).max(crate::gutters::JOINT), (wl - inner_left).max(crate::gutters::JOINT));
                let offsets =
                    vec![lo - cr, lo, lo + (shifted - lo) / 2., shifted, shifted + (hi - shifted) / 2., hi, hi + cl];
                let (u0, u1) = (lo - inner_right - wr, hi + inner_left + wl);
                let total = (u1 - u0).max(1e-9);
                let us = offsets.iter().map(|o| ((o - u0) / total) as f32).collect();
                (offsets, us)
            }
        };
        // Heights outward from the centre, each within reach of the one before; a gap keeps the last height.
        let mut row = vec![([0.; 3], [0.; 3]); columns];
        let mut at_column = |c: usize, z: f64| {
            let offset = offsets[c];
            let p = [centre[0] + normal[0] * offset, centre[1] + normal[1] * offset];
            let found = grid.ground(p[0], p[1], z).filter(|(h, _)| (h - z).abs() < 0.6);
            let up = found.map_or([0., 0., 1.], |(_, t)| {
                let v = t.normal().map(|v| v as f32);
                if v[2] < 0. {
                    v.map(|c| -c)
                } else {
                    v
                }
            });
            let z = found.map_or(z, |(h, _)| h);
            row[c] = ([p[0], p[1], z], up);
            z
        };
        let z = at_column(middle, centre[2]);
        (middle + 1..columns).fold(z, |z, c| at_column(c, z));
        (0..middle).rev().fold(z, |z, c| at_column(c, z));
        // The collision band's columns lie closer than these, so its crown or a crease between two of them can rise over
        // their chord and show through as a stripe (Chevron km 3.0, the line at the lane's edge): both are lifted by
        // the most the surface rises over it.
        let mut lift = vec![0f64; columns];
        for c in 0..columns - 1 {
            let (a, b) = (row[c].0, row[c + 1].0);
            for k in 1..RIBBON_PROBES {
                let t = k as f64 / RIBBON_PROBES as f64;
                let chord = a[2] + (b[2] - a[2]) * t;
                let above = grid
                    .ground(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, chord)
                    .filter(|(h, _)| (h - chord).abs() < 0.6)
                    .map_or(0., |(h, _)| (h - chord).clamp(0., RIBBON_MAX_LIFT));
                (lift[c], lift[c + 1]) = (lift[c].max(above), lift[c + 1].max(above));
            }
        }
        for (v, lift) in row.iter_mut().zip(lift) {
            v.0[2] += RIBBON_LIFT + lift;
        }
        if regular.is_some() {
            edges.push(crate::shoulder::Row {
                s,
                normal,
                curvature: curvature[i],
                chamfer: pavement.map_or([0.; 2], |p| p.widths(s)),
                outer: [(row[0].0, row[0].1), (row[columns - 1].0, row[columns - 1].1)],
            });
        }
        rows.push((s, row, us));
    }
    let mut out = Vec::with_capacity((n - 1) * (columns - 1) * 2);
    let mut sections = Vec::with_capacity(out.capacity());
    for pair in rows.windows(2) {
        for j in 0..columns - 1 {
            let vertex = |k: usize, c: usize| {
                let (s, row, us) = &pair[k];
                (row[c].0, [us[c], (s / period) as f32], row[c].1)
            };
            let (p00, p01, p10, p11) = (vertex(0, j), vertex(0, j + 1), vertex(1, j), vertex(1, j + 1));
            for c in [[p00, p01, p10], [p10, p01, p11]] {
                let wrap = (c.iter().map(|v| v.1[1]).fold(f32::MAX, f32::min) / 64.).floor() * 64.;
                out.push(Triangle {
                    pos: c.map(|v| v.0),
                    uv: c.map(|v| [v.1[0], v.1[1] - wrap]),
                    normal: c.map(|v| v.2),
                    material: None,
                });
                sections.push(((pair[0].0 / RIBBON_STEP).floor() as u32).min(n.saturating_sub(2) as u32));
            }
        }
    }
    (out, edges, sections)
}

/// Metres from the line to which the vista runs; the far ring takes over, overlapping it by [`FAR_OVERLAP`].
pub const VISTA_REACH: f64 = 3000.;
/// Triangle budgets and cell sizes of the vista and of the far ring, finest first.
const VISTA_BUDGET: usize = 150_000;
const VISTA_CELLS: [i64; 4] = [16, 20, 24, 32];
const FAR_BUDGET: usize = 100_000;
const FAR_CELLS: [i64; 6] = [64, 80, 96, 128, 160, 256];
/// Metres the vista lies under the near ground where they overlap, and the width over which it blends onto it.
const VISTA_SINK: f64 = 0.6;
const VISTA_BLEND: f64 = 50.;
/// The far ring starts this far inside the vista's edge and lies [`FAR_SINK`] metres under the terrain there, rising
/// to it over [`FAR_RISE`] metres: the coarse cells, which can lie well above the fine ones, stay under the vista and
/// the vista's edge hides no gap.
const FAR_OVERLAP: f64 = 150.;
const FAR_SINK: f64 = 12.;
const FAR_RISE: f64 = 200.;
/// The earth's radius, metres: the ground falls away by d^2 / 2R at distance d (draw-only, the horizon's curve).
const EARTH_RADIUS: f64 = 6_371_000.;

/// Metres the earth's surface lies under the tangent plane at `d` metres.
pub(crate) fn curvature(d: f64) -> f64 {
    d * d / (2. * EARTH_RADIUS)
}

/// Points along `line` every 16 m, for distances to it.
pub(crate) fn line_samples(line: &Line) -> Vec<[f64; 2]> {
    (0..=(line.length() / 16.).ceil() as usize)
        .map(|k| {
            let p = line.sample((k as f64 * 16.).min(line.length())).0;
            [p[0], p[1]]
        })
        .collect()
}

/// The distance to the nearest of a line's samples, asked many times (the far rings and far trees: tens of millions
/// of times): the least over them all, found without asking each.
pub(crate) struct Samples {
    points: Vec<[f64; 2]>,
    runs: crate::trees::Runs,
}

impl Samples {
    pub(crate) fn new(line: &Line) -> Samples {
        let points = line_samples(line);
        let runs = crate::trees::Runs::new(points.len(), |i| [points[i], points[i]]);
        Samples { points, runs }
    }

    pub(crate) fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    pub(crate) fn distance(&self, x: f64, y: f64) -> f64 {
        let at = |i: usize| (self.points[i][0] - x).hypot(self.points[i][1] - y);
        self.runs.least([x, y], self.points.len(), f64::MAX, at)
    }
}

/// A drawn-only ring of coarse terrain from `inner` to `outer` metres about `line`: cells of the finest of `sizes`
/// within `budget` triangles (the coarsest if none is), each two triangles on `ground`'s lattice, left out where a
/// corner has no terrain. The ring starts one cell inside `inner`. Returns the triangles and the cell size.
fn ring_triangles(
    line: &Line,
    ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    inner: f64,
    outer: f64,
    (sizes, budget): (&[i64], usize),
    surface: u8,
    anchor: [f64; 2],
) -> (Vec<Triangle>, i64) {
    let ring = |size: i64| {
        let inside: HashSet<_> = cells(line, (inner - size as f64).max(0.), size).into_iter().collect();
        let mut all = cells(line, outer, size);
        all.retain(|c| !inside.contains(c));
        all
    };
    let mut chosen = (ring(sizes[0]), sizes[0]);
    for &size in &sizes[1..] {
        if chosen.0.len() * 2 <= budget {
            break;
        }
        chosen = (ring(size), size);
    }
    let (cells, size) = chosen;
    let mut lattice = Lattice { ground, heights: HashMap::new() };
    let mut out = Vec::new();
    for (ci, cj) in cells {
        let corner = |lattice: &mut Lattice, di: i64, dj: i64| {
            let (i, j) = ((ci + di) * size, (cj + dj) * size);
            let z = lattice.height(i, j)?;
            let uv = [((i as f64 - anchor[0]) / UV_PERIOD) as f32, ((j as f64 - anchor[1]) / UV_PERIOD) as f32];
            Some(([i as f64, j as f64, z], uv, lattice.normal(i, j, size)))
        };
        let [Some(p00), Some(p01), Some(p10), Some(p11)] =
            [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(di, dj)| corner(&mut lattice, di, dj))
        else {
            continue;
        };
        for c in [[p00, p01, p10], [p10, p01, p11]] {
            out.push(Triangle {
                pos: c.map(|v| v.0),
                uv: c.map(|v| v.1),
                normal: c.map(|v| v.2),
                material: Some(u32::from(surface)),
            });
        }
    }
    (out, size)
}

/// The vista: coarse terrain from `half_width` out to `vista_half_width` about `line`, drawn only, fallen by the
/// earth's curve. Within [`VISTA_BLEND`] of the near ground the heights take the near ground's, less [`VISTA_SINK`],
/// and the ring starts one cell inside it, so no gap shows.
fn vista_triangles(
    line: &Line,
    near: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    far: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    half_width: f64,
    vista_half_width: f64,
    surface: u8,
    anchor: [f64; 2],
) -> (Vec<Triangle>, i64) {
    let samples = Samples::new(line);
    let blended = |x: f64, y: f64| {
        let z = far(x, y)?;
        let d = samples.distance(x, y);
        let w = ((half_width + VISTA_BLEND - d) / VISTA_BLEND).clamp(0., 1.);
        Some(match near(x, y) {
            Some(n) if w > 0. => z + w * (n - z - VISTA_SINK),
            _ => z - curvature(d),
        })
    };
    ring_triangles(line, &blended, half_width, vista_half_width, (&VISTA_CELLS, VISTA_BUDGET), surface, anchor)
}

/// The far ring: from [`VISTA_REACH`] (less [`FAR_OVERLAP`]) out to `outer` metres, coarse cells, fallen by the earth's
/// curve and, under the vista's edge, sunk by up to [`FAR_SINK`].
fn far_triangles(
    line: &Line,
    far: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    outer: f64,
    surface: u8,
    anchor: [f64; 2],
) -> (Vec<Triangle>, i64) {
    let samples = Samples::new(line);
    let dropped = |x: f64, y: f64| {
        let d = samples.distance(x, y);
        let sink = FAR_SINK * ((VISTA_REACH + FAR_RISE - d) / FAR_RISE).clamp(0., 1.);
        Some(far(x, y)? - curvature(d) - sink)
    };
    ring_triangles(line, &dropped, VISTA_REACH - FAR_OVERLAP, outer, (&FAR_CELLS, FAR_BUDGET), surface, anchor)
}

/// The side in metres of the picture of a ground tile of `ring` and its margin: the tile grown by [`IMAGE_MARGIN`]
/// pixels.
/// A ground tile's own square (`xmin, ymin, xmax, ymax`, world metres), without its picture's margin.
fn tile_square(ring: usize, near: f64, cell: (i64, i64)) -> [f64; 4] {
    let size = rings(near)[ring].0;
    [cell.0 as f64 * size, cell.1 as f64 * size, (cell.0 + 1) as f64 * size, (cell.1 + 1) as f64 * size]
}

pub(crate) fn image_rect(ring: usize, near: f64) -> (f64, f64) {
    let (tile, per_pixel) = rings(near)[ring];
    let margin = f64::from(IMAGE_MARGIN) * per_pixel;
    (tile + 2. * margin, margin)
}

/// The road's colour in the imagery: along `line` every 10 m the mean of the 2 m square on the centre (the pixels
/// under the road, rows from the north), the median per 100 m, then the median of those; `None` without pictures.
fn road_colour(line: &Line, image: GroundImage, near: f64) -> Option<[f32; 3]> {
    let (size, (side, margin)) = (SCENERY_CELL, image_rect(0, near));
    let mut tiles = HashMap::<(i64, i64), Option<(u32, u32, Vec<u8>)>>::new();
    let mut chunks: Vec<Vec<[f32; 3]>> = Vec::new();
    let mut s = 0.;
    while s < line.length() {
        let p = line.sample(s).0;
        let cell = [0, 1].map(|k| (p[k] / size).floor() as i64);
        let (corner, top) =
            ([cell[0] as f64 * size - margin, cell[1] as f64 * size - margin], (cell[1] + 1) as f64 * size + margin);
        let picture = tiles.entry((cell[0], cell[1])).or_insert_with(|| image(corner, side, (side / near) as u32));
        if let Some((w, h, rgba)) = picture {
            let (px, py) = ((p[0] - corner[0]) / side * f64::from(*w), (top - p[1]) / side * f64::from(*h));
            let r = (1. / near) as i64;
            let mut sum = [0f32; 3];
            let mut n = 0;
            for y in py as i64 - r..py as i64 + r {
                for x in px as i64 - r..px as i64 + r {
                    if (0..i64::from(*w)).contains(&x) && (0..i64::from(*h)).contains(&y) {
                        let at = ((y as u32 * *w + x as u32) * 4) as usize;
                        for k in 0..3 {
                            sum[k] += f32::from(rgba[at + k]) / 255.;
                        }
                        n += 1;
                    }
                }
            }
            let mean = sum.map(|c| c / n.max(1) as f32);
            // Only bare, grey road counts: under the canopy or on the verge the pixels are green or dark.
            let (hi, lo) = (mean.iter().copied().fold(0., f32::max), mean.iter().copied().fold(1., f32::min));
            if n > 0 && hi - lo < 0.07 && mean[1] - mean[0].max(mean[2]) < 0.02 && hi > 0.2 {
                let chunk = (s / 100.) as usize;
                chunks.resize(chunks.len().max(chunk + 1), Vec::new());
                chunks[chunk].push(mean);
            }
        }
        s += 10.;
    }
    road::median(&chunks.iter().filter_map(|c| road::median(c)).collect::<Vec<_>>())
}

/// The settings: the sun and the renderer's own air, north the stage's +z.
/// The Good weather's row of map 41's `TrackSettings.ini`: the grey, cool, cloud-covered one (Belgian autumn), where the
/// default row is a clear blue day. A dry row under heavy cloud does not exist; the launcher's Custom Overcast is it.
const GOOD_WEATHER: &str = "41O_M_norain_lightcloud";
const SETTINGS_INI: &str =
    "[SETTINGS]\nsunDirection=-0.843359,-0.503774,0.186968\n\n[ReRbrAir]\nmist=0\nnorth=0, 0, 1\n";

/// Test points on a ground face's side, per side.
const UNDER: usize = 12;

/// A ground face the band only touches has its corners on the band settled and the others on the terrain, so where
/// the terrain climbs from the band's edge (a bank beside a narrow road) its plane rises over the band's side, and
/// settled corners alone can leave a few mm over a band that bends between them: 1-2 cm of face stands above the
/// road, in the wheel tracks. The face's unsettled corners (all of them where most weight is on settled ones) come down
/// until no point of it is above the band.
fn keep_under_band(t: &mut Triangle, settled: [bool; 3], band: &Grid) {
    for i in 0..=UNDER {
        for j in 0..=UNDER - i {
            let w = [(UNDER - i - j) as f64, i as f64, j as f64].map(|v| v / UNDER as f64);
            let at = |k: usize| (0..3).map(|c| w[c] * t.pos[c][k]).sum::<f64>();
            let Some((height, _)) = band.ground(at(0), at(1), at(2)).filter(|(h, _)| (h - at(2)).abs() <= 0.25) else {
                continue;
            };
            let above = at(2) - height;
            let free: f64 = (0..3).filter(|&c| !settled[c]).map(|c| w[c]).sum();
            if above > 0. {
                for (p, &on) in t.pos.iter_mut().zip(&settled) {
                    if free < 0.5 {
                        p[2] -= above;
                    } else if !on {
                        p[2] -= above / free;
                    }
                }
            }
        }
    }
}

const POLE_COLOUR: [f32; 4] = [0.40, 0.36, 0.32, 1.];
/// Utility poles: dark weathered wood (the video's read about luma 95 under overcast; POLE_COLOUR rendered pale beige).
const UTILITY_POLE_COLOUR: [f32; 4] = [0.20, 0.18, 0.16, 1.];
/// Pasture fence posts: weathered grey-brown wood (the video's are dark, the poles' colour read as new timber).
const FENCE_POST_COLOUR: [f32; 4] = [0.15, 0.135, 0.12, 1.];
/// Concrete poles: weathered grey (the video's read luma 90 at 12.75 km).
const CONCRETE_POLE_COLOUR: [f32; 4] = [0.34, 0.34, 0.32, 1.];
const STEEL_COLOUR: [f32; 4] = [0.52, 0.54, 0.55, 1.];
/// Guard rails the video shows painted yellow (a dull, weathered yellow).
const YELLOW_RAIL_COLOUR: [f32; 4] = [0.72, 0.62, 0.30, 1.];
/// Walls: the buildings' grey-brown schist.
/// The stone walls' colours: [`wear::STONE_TONES`], the first being the old flat colour.
fn stone_texture() -> Vec<u8> {
    let (w, h, rgba) = wear::strip(&wear::STONE_TONES);
    rbr_image::encode(false, w, h, rgba)
}
/// Walls, fences and guard rails are drawn within this distance (m) of the driveline.
const BARRIER_DRAW: f64 = 150.;
/// Concrete fence posts, light grey.
const CONCRETE_POST_COLOUR: [f32; 4] = [0.66, 0.66, 0.64, 1.];
/// A hand-drawn concrete wall, weathered mid-grey (the posts' light grey drew a wall near white, Chevron 8.63 km).
const CONCRETE_WALL_COLOUR: [f32; 4] = [0.43, 0.43, 0.41, 1.];
const WIRE_COLOUR: [f32; 4] = [0.05, 0.05, 0.06, 1.];
/// Trees are drawn as near models only within this many metres of the line, fill trees (`trees::detect`) within the second.
const NEAR_REACH: f64 = 20.;
const NEAR_FILL_REACH: f64 = 6.;
/// Poles, pylons and wires are drawn out to this distance (m).
const OVERHEAD_REACH: f64 = 600.;

/// The distance from `(e, n)` to the nearest point of `road` and that point's index.
pub(crate) fn nearest(road: &Line, e: f64, n: f64) -> (f64, usize) {
    road.points.iter().enumerate().map(|(i, p)| ((p[0] - e).hypot(p[1] - n), i)).fold((f64::MAX, 0), |a, b| {
        if b.0 < a.0 {
            b
        } else {
            a
        }
    })
}

/// Metres a verge tuft or strip keeps off an OSM wall or fence (a wall 1 m off took half the verge's strips along a fenced road).
const WALL_GAP: f64 = 0.35;

/// How far `(e, n)` lies outside the paved strip (`road`'s widths about `shift`'s middles), negative inside.
fn clearance(road: &Line, shift: &Line, e: f64, n: f64) -> f64 {
    let (d, i) = nearest(road, e, n);
    d - road.width[i] / 2. - shift.width[i].abs()
}

const PROP_WHITE: [f32; 4] = [0.9, 0.9, 0.87, 1.];
const PROP_BLUE: [f32; 4] = [0.05, 0.22, 0.6, 1.];
const PROP_YELLOW: [f32; 4] = [0.92, 0.72, 0.08, 1.];
const LOG_COLOUR: [f32; 4] = [0.26, 0.17, 0.1, 1.];
/// A stage road marking that ends within this many metres of the mouth of the road it was painted for stops at the
/// mouth; that road's own stub is painted this far.
const TURN_PAINT: f64 = 60.;
const STUB_PAINT: f64 = 150.;
/// Bales stand at least this far (m) off the paved strip (their centres, half a bale more).
const BALE_CLEARANCE: f64 = 2.6;
const BALE_COLOURS: [([f32; 4], [f32; 4]); 4] = [
    ([0.82, 0.85, 0.82, 1.], [0.66, 0.69, 0.66, 1.]),
    ([0.55, 0.68, 0.5, 1.], [0.42, 0.53, 0.38, 1.]),
    ([0.07, 0.07, 0.08, 1.], [0.04, 0.04, 0.05, 1.]),
    ([0.66, 0.55, 0.28, 1.], [0.5, 0.4, 0.2, 1.]),
];
const LOG_END_COLOUR: [f32; 4] = [0.62, 0.47, 0.28, 1.];
const PROP_RED: [f32; 4] = [0.72, 0.08, 0.08, 1.];
const PROP_ORANGE: [f32; 4] = [0.95, 0.42, 0.06, 1.];
/// Signs, furniture and chevron boards are drawn within this distance (m).
const PROP_DRAW: f64 = 400.;

/// The signs, furniture, chevron boards and lamps (`props`) of the stretch: chevrons stand on the outside of the bend at their
/// route distance, facing the driver 20 m back along the line. Listed log stacks and marker posts become the fit
/// library models when the props index has them (the opt-in); the returned placements join the edits' model props.
fn street_props(
    pi: &props::Input,
    input: &Input,
    line: &Line,
    from: f64,
    road: &Line,
    shift: &Line,
    wall: u32,
    // The drawn props, the library models standing in for listed ones, and a warning for each hand-listed one dropped
    // (no line point, no room off the paved strip, no ground): the caller logs them, so a hand-listed sign never fails silently.
) -> (props::Drawn, Vec<propmodel::Placed>, Vec<String>) {
    let library = input.model_props.map(|(models, _)| models);
    let mut substituted: Vec<propmodel::Placed> = Vec::new();
    let clear = |e: f64, n: f64| clearance(road, shift, e, n);
    let ground = input.bare.unwrap_or(input.ground);
    let mut warnings = Vec::new();
    let tangent = |i: usize| {
        let (a, b) = (line.points[i.saturating_sub(1)], line.points[(i + 1).min(line.points.len() - 1)]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    };
    let mut specs = props::specs(&pi.nodes);
    specs.retain(|s| nearest(road, s.e, s.n).0 <= BARRIER_DRAW);
    for s in &mut specs {
        [s.e, s.n] = crate::osmroads::beside(input.side_roads, [s.e, s.n], props::CLEARANCE);
    }
    for &(s, right) in &pi.chevrons {
        let Some(i) = (0..line.points.len())
            .filter(|&i| (line.at[i] + from - s).abs() < 2.5)
            .min_by(|&a, &b| (line.at[a] + from - s).abs().total_cmp(&(line.at[b] + from - s).abs()))
        else {
            if (from - 2.5..=line.at[line.at.len() - 1] + from + 2.5).contains(&s) {
                warnings.push(format!("props: chevron at s {s:.0} dropped: no line point within 2.5 m"));
            }
            continue;
        };
        let t = tangent(i);
        // The outside of a right-hand bend is the left.
        let out = if right { [-t[1], t[0]] } else { [t[1], -t[0]] };
        let p = line.points[i];
        let Some(k) = (0..48)
            .map(|k| f64::from(k) * 0.25)
            .find(|k| clear(p[0] + out[0] * k, p[1] + out[1] * k) >= props::CLEARANCE + 0.3)
        else {
            warnings.push(format!("props: chevron at s {s:.0} dropped: no room off the paved strip"));
            continue;
        };
        let (e, n) = (p[0] + out[0] * k, p[1] + out[1] * k);
        if ground(e, n).is_none() {
            warnings.push(format!("props: chevron at s {s:.0} dropped: no ground under {e:.1}, {n:.1}"));
            continue;
        }
        let back = line.points[(0..=i).rev().find(|&j| (line.at[i] - line.at[j]) >= 20.).unwrap_or(0)];
        let d = [back[0] - e, back[1] - n];
        let l = d[0].hypot(d[1]).max(1e-9);
        specs.push(props::Spec {
            kind: props::Kind::Chevron(right),
            e,
            n,
            face: Some([d[0] / l, d[1] / l]),
            exact: false,
        });
    }
    for l in &pi.listed {
        let what = format!(
            "{} at s {:.0} ({} {} m off)",
            props::name(l.kind),
            l.s,
            if l.right { "right" } else { "left" },
            l.off
        );
        let Some(i) = (0..line.points.len())
            .filter(|&i| (line.at[i] + from - l.s).abs() < 2.5)
            .min_by(|&a, &b| (line.at[a] + from - l.s).abs().total_cmp(&(line.at[b] + from - l.s).abs()))
        else {
            if (from - 2.5..=line.at[line.at.len() - 1] + from + 2.5).contains(&l.s) {
                warnings.push(format!("props: {what} dropped: no line point within 2.5 m"));
            }
            continue;
        };
        let t = tangent(i);
        let out = if l.right { [t[1], -t[0]] } else { [-t[1], t[0]] };
        // A log stack is 2.5 m deep and stands wholly off the strip.
        let want = match l.kind {
            props::Kind::Logs(_) => l.off.max(props::CLEARANCE + 1.55),
            props::Kind::Bales(_) => l.off.max(BALE_CLEARANCE),
            _ => l.off,
        };
        let p = line.points[i];
        let Some(k) =
            (0..80).map(|k| f64::from(k) * 0.25).find(|k| clear(p[0] + out[0] * k, p[1] + out[1] * k) >= want)
        else {
            warnings.push(format!("props: {what} dropped: no room {want:.1} m off the paved strip"));
            continue;
        };
        let face = match l.kind {
            props::Kind::Logs(_) | props::Kind::Bales(_) | props::Kind::LampPost => Some([-out[0], -out[1]]),
            _ => None,
        };
        let (e, n) = (p[0] + out[0] * k, p[1] + out[1] * k);
        if ground(e, n).is_none() {
            warnings.push(format!("props: {what} dropped: no ground under {e:.1}, {n:.1}"));
            continue;
        }
        // The fit library model stands in for a listed log stack or marker post when the index has it.
        let yaw = face.or_else(|| Some([-t[0], -t[1]])).map(|f| f[0].atan2(f[1]).to_degrees());
        let model = match l.kind {
            props::Kind::Logs(len) => {
                Some((props::library::LOGS, (f64::from(len) / props::library::LOGS_LEN).clamp(1., 2.)))
            }
            props::Kind::Marker => Some((props::library::MARKER, props::library::MARKER_SCALE)),
            _ => None,
        };
        if let (Some((id, scale)), Some(yaw), Some(models)) = (model, yaw, library) {
            if models.index().get(id).is_some() {
                substituted.push(propmodel::Placed::new(id, e, n, yaw, scale));
                continue;
            }
        }
        specs.push(props::Spec { kind: l.kind, e, n, face, exact: false });
    }
    let near = |e: f64, n: f64| nearest(road, e, n).0 <= BARRIER_DRAW;
    let mut lamp_poles: Vec<poles::Pole> = input
        .poles
        .filter(|_| input.props.is_some())
        .map_or_else(Vec::new, |s| s.poles.iter().filter(|p| near(p.e, p.n)).copied().collect());
    // The edits' discs drop generated props (not the ones placed below), and a pole's lamp head with the pole's place.
    let mut dropped = 0;
    if let Some(applied) = input.edits {
        let gone = |e: f64, n: f64| applied.edits.drops(rbr_stage_edits::Class::Props, e, n);
        let before = specs.len() + lamp_poles.len();
        specs.retain(|s| !gone(s.e, s.n));
        lamp_poles.retain(|p| !gone(p.e, p.n));
        dropped = before - specs.len() - lamp_poles.len();
        specs.extend(crate::edits::specs(applied.edits));
    }
    let footprints = input.buildings.map_or(&[][..], |b| &b.footprints[..]);
    let tapes: Vec<Vec<[f64; 2]>> = input.edits.map_or_else(Vec::new, |a| {
        let rally = |f: &&rbr_stage_edits::Fence| {
            matches!(f.kind, rbr_stage_edits::FenceType::RallyTape | rbr_stage_edits::FenceType::Net)
        };
        a.edits.fences.iter().filter(rally).map(|f| f.line.clone()).collect()
    });
    let reach = |e: f64, n: f64| nearest(road, e, n).0;
    let travel = |e: f64, n: f64| tangent(nearest(road, e, n).1);
    // The plants a figure cannot stand in, by 4 m cell: a shrub or hedge over knee height to its crown, a tree's trunk.
    let mut plants: std::collections::HashMap<[i64; 2], Vec<[f64; 3]>> = Default::default();
    let cell = |e: f64, n: f64| [(e / 4.).floor() as i64, (n / 4.).floor() as i64];
    for t in input.trees.map_or(&[][..], |(placements, _)| placements) {
        let radius = match t.kind {
            crate::trees::Kind::Shrub if t.height < 0.6 => continue,
            crate::trees::Kind::Shrub => t.crown_radius.clamp(0.5, 1.5) + 0.3,
            _ => 0.6,
        };
        plants.entry(cell(t.e, t.n)).or_default().push([t.e, t.n, radius]);
    }
    let blocked = |e: f64, n: f64| {
        let c = cell(e, n);
        let plant = (-1..=1)
            .flat_map(|i| (-1..=1).map(move |j| [c[0] + i, c[1] + j]))
            .any(|c| plants.get(&c).is_some_and(|l| l.iter().any(|p| (p[0] - e).hypot(p[1] - n) < p[2])));
        plant || buildings::covers(footprints, e, n, 0.4)
    };
    let ctx = props::Context {
        ground: input.bare.unwrap_or(input.ground),
        clear: &clear,
        reach: &reach,
        travel: &travel,
        wall,
        faces: input.sign_faces,
        tapes: &tapes,
        blocked: &blocked,
        rally_art: input.rally_art,
        rally_figures: input.rally_figures,
        wrapped_bales: library
            .is_some_and(|m| props::library::WRAPPED_BALES.iter().all(|id| m.index().get(id).is_some())),
    };
    let mut drawn = props::build(&specs, &lamp_poles, footprints, &ctx);
    // The edits' poles with a lamp carry its head wherever they stand.
    let hand_lamps: Vec<poles::Pole> = input.edits.map_or_else(Vec::new, |a| {
        let lit = a.edits.poles.iter().filter(|p| p.lamp && p.kind != rbr_stage_edits::PoleType::Remove);
        lit.flat_map(|p| p.line.iter().map(|q| poles::Pole::new(q[0], q[1], p.height))).collect()
    });
    props::hand_lamps(&mut drawn, &hand_lamps, &ctx);
    drawn.dropped = dropped;
    substituted.append(&mut drawn.models);
    (drawn, substituted, warnings)
}

/// The building footprints of the stage, none without buildings.
fn footprints_of<'a>(input: &'a Input) -> &'a [Vec<[f64; 2]>] {
    input.buildings.map_or(&[][..], |b| &b.footprints[..])
}

/// The houses' footprints: the trimmed hedges' reach (a farm's barns and sheds do not make a neat hedge).
fn dwellings_of<'a>(input: &'a Input) -> &'a [Vec<[f64; 2]>] {
    input.buildings.map_or(&[][..], |b| &b.dwellings[..])
}

/// The poles and pylons on the stage's ground, off the paved strip. With `textured_poles` the wooden poles' shafts
/// and cross-arms carry UVs into the pole atlas instead of a flat colour.
fn overhead(
    set: &poles::Set,
    input: &Input,
    road: &Line,
    shift: &Line,
    wall: u32,
    textured_poles: bool,
) -> lines::Drawn {
    // Only what stands within `OVERHEAD_REACH` of the stretch built (a poles file may cover more).
    let near = |e: f64, n: f64| nearest(road, e, n).0 <= OVERHEAD_REACH;
    let mut kept = vec![None; set.poles.len()];
    let mut kept_poles = Vec::new();
    for (k, p) in set.poles.iter().enumerate() {
        if near(p.e, p.n) {
            kept[k] = Some(kept_poles.len());
            kept_poles.push(*p);
        }
    }
    let set = poles::Set {
        poles: kept_poles,
        pylons: set.pylons.iter().filter(|p| near(p.e, p.n)).cloned().collect(),
        wires: set.wires.iter().filter(|w| w.iter().any(|p| near(p[0], p[1]))).cloned().collect(),
        credit: None,
        spans: set.spans.as_ref().map(|s| poles::remap(s, &kept)),
    };
    lines::build(
        &set,
        input.bare.unwrap_or(input.ground),
        &|e, n| clearance(road, shift, e, n),
        &|e, n| nearest(road, e, n).0,
        wall,
        textured_poles,
    )
}

/// One mesh per near-ground cell for each of `pieces` (name, flat colour, triangles, shadow caster): the triangles written.
#[allow(clippy::too_many_arguments)]
fn write_flat(
    pieces: &[(&str, [f32; 4], &[Triangle], u8)],
    reach: f64,
    size: f64,
    aligned: [f64; 2],
    origin: [f64; 2],
    objects: &mut Objects,
    bank: &mut TextureZip,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<usize, String> {
    let mut written = 0;
    for &(name, colour, triangles, shadow) in pieces {
        // Wooden posts, poles and the like take a row of tones, the triangle's UV choosing one (zero UV: the first).
        let tones = wear::tones_of(name, colour);
        let mut cells = BTreeMap::<(i64, i64), Builder>::new();
        for t in triangles {
            let cell = |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - aligned[k]) / size).floor() as i64;
            let mut t = *t;
            if let Some(tones) = tones.as_ref().filter(|_| t.uv == [[0.; 2]; 3]) {
                t.uv = [wear::strip_uv(0, tones.len()); 3];
            }
            cells.entry((cell(0), cell(1))).or_default().add(&t, None, origin, true);
        }
        if cells.is_empty() {
            continue;
        }
        let name = format!("tm\\{name}");
        let picture = match tones {
            Some(tones) => {
                let (w, h, rgba) = wear::strip(&tones);
                rbr_image::encode(false, w, h, rgba)
            }
            None => textures::flat(colour),
        };
        let texture = bank.put(picture, "dds")?;
        materials::section(sections, &name, &texture, false);
        names.push(name.clone());
        let entries = format!("LODIn=0\nLODOut={reach}\nVisible=1\nShadowCaster={shadow}\nCollisionModel=-1\n");
        for builder in cells.values() {
            mesh(objects, builder, &name, "identity", &entries)?;
            written += builder.triangles.len();
        }
    }
    Ok(written)
}

/// A hand patch kind's name, flat colour, triangles, pool photo and whether grass grows on it.
type ClassPatch<'a> = (&'a str, [f32; 4], &'a [Triangle], usize, bool);

/// One hand ground patch kind on its land class's photo: the flat `colour` under the pool's photo `class`, tiled on the
/// world's metres, with GPU grass where it grows.
#[allow(clippy::too_many_arguments)]
fn write_class_patch(
    pool: &detail::Pool,
    (label, colour, triangles, class, grass): ClassPatch,
    reach: f64,
    (size, aligned, origin, detail_origin): (f64, [f64; 2], [f64; 2], [f64; 2]),
    objects: &mut Objects,
    bank: &mut TextureZip,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<usize, String> {
    if triangles.is_empty() {
        return Ok(0);
    }
    let texture = bank.put(textures::flat(colour), "dds")?;
    let name = format!("tm\\{label}");
    let extras = materials::Extras {
        layers: Some(pool.layers(&texture, [class; 4])),
        grass: if grass { rbr_btb::scene::Grass::Grows(0) } else { rbr_btb::scene::Grass::None },
        ..Default::default()
    };
    materials::section_with(sections, &name, &texture, false, &extras);
    names.push(name.clone());
    let mut cells = BTreeMap::<(i64, i64), Builder>::new();
    for t in triangles {
        let cell = |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - aligned[k]) / size).floor() as i64;
        let uv = t.pos.map(|p| [(p[0] - detail_origin[0]) as f32, (p[1] - detail_origin[1]) as f32]);
        let corners = Corners { uv, weights: [[0; 3]; 3] };
        cells.entry((cell(0), cell(1))).or_insert_with(|| Builder::shaded(DETAIL_PERIOD as f32)).add(
            t,
            Some(&corners),
            origin,
            true,
        );
    }
    let entries = format!("LODIn=0\nLODOut={reach}\nVisible=1\nShadowCaster=0\nCollisionModel=-1\n");
    let mut written = 0;
    for builder in cells.values() {
        mesh(objects, builder, &name, "identity", &entries)?;
        written += builder.triangles.len();
    }
    Ok(written)
}

fn write(input: &Input, options: &Options, folder: &Path) -> Result<Report, String> {
    let control = &options.control;
    let Course { mut line, start, finish, from, origin } =
        Course::with_margins(&input.line, input.start, input.finish, false, options.margins);
    for (i, p) in line.points.iter_mut().enumerate() {
        p[2] = (input.ground)(p[0], p[1])
            .ok_or_else(|| format!("no terrain under the line at {:.0} m", line.at[i] + from))?;
    }
    let anchor = origin.map(|v| (v / UV_PERIOD).round() * UV_PERIOD);
    // The paved strip's width and middle at the course's points (the same resampling as the line's own).
    let (paved_width, paved_shift) = match &input.paved {
        Some(p) => {
            let resample = |v: &[f64]| {
                let values = Line::new(input.line.points.clone(), v.to_vec());
                Course::with_margins(&values, input.start, input.finish, false, options.margins).line.width
            };
            (resample(&p.width), resample(&p.shift))
        }
        None => (line.width.clone(), vec![0.; line.points.len()]),
    };
    let (road_id, ground_id) = (u32::from(options.road_surface), u32::from(options.ground_surface));

    let (mut fine, coarse) = ground_triangles(
        &line,
        input.ground,
        options.ground_half_width,
        options.collision_half_width,
        options.fine_half_width,
        options.detail_half_width,
        options.ground_surface,
        anchor,
        &input
            .side_roads
            .iter()
            .map(|r| (&r.points, r.width))
            .chain(input.tracks.iter().map(|t| (&t.points, t.width)))
            .filter(|(p, _)| p.len() >= 2)
            .map(|(p, w)| Line::new(p.iter().map(|q| [q[0], q[1], 0.]).collect(), vec![w; p.len()]))
            .collect::<Vec<_>>(),
    );
    if fine.is_empty() {
        return Err("no terrain near the line".into());
    }
    control.check()?;

    // The road: the band over the fine ground, its faces on the road where the line's width reaches and on the ground
    // beyond; the ground faces it covers go and those it touches settle onto it.
    control.say(&format!(
        "{} collision and {} drawn-only ground triangles; re-meshing the road",
        fine.len(),
        coarse.len()
    ));
    let (road_line, shift_line) =
        (Line { width: paved_width.clone(), ..line.clone() }, Line { width: paved_shift.clone(), ..line.clone() });
    // The road's texture repeats once per its median width, so the photo keeps its proportions.
    let road_period = match input.road_texture {
        Some(_) => {
            let mut widths = paved_width.clone();
            widths.sort_by(f64::total_cmp);
            widths.get(widths.len() / 2).copied().unwrap_or(UV_PERIOD).clamp(3., 7.)
        }
        None => UV_PERIOD,
    };
    let pavement = input.pavement.filter(|p| p.edge || p.rough.is_some()).map(|spec| {
        let drop = spec.drop.as_ref().map(|d| {
            let resample = |v: &[f64]| {
                let values = Line::new(input.line.points.clone(), v.to_vec());
                Course::with_margins(&values, input.start, input.finish, false, options.margins).line.width
            };
            [resample(&d[0]), resample(&d[1])]
        });
        // No edge and no unevenness on a bridge's deck, at a side road's mouth; none at a gutter's side.
        let mut quiet: Vec<[f64; 2]> = input
            .bridges
            .iter()
            .map(|b| {
                let (a, z) = b.along(&line);
                [a.min(z) - 3., a.max(z) + 3.]
            })
            .collect();
        quiet.extend(input.side_roads.iter().filter(|r| !r.branch).map(|r| {
            // The mouth along the stage road: the first stretch's feet on the line (an oblique road covers more of it), a
            // half width and the flare either side.
            let feet = r.points.iter().take(12).map(|p| rbr_btb_writer::road::project(&line, [p[0], p[1], 0.]).0);
            let (lo, hi) = feet.fold((f64::MAX, f64::MIN), |(lo, hi), s| (lo.min(s), hi.max(s)));
            [lo - r.width / 2. - 2., hi + r.width / 2. + 2.]
        }));
        // Flush where the edge meets another surface (`network`), as the inputs give the ways before they are drawn:
        // along a junction's paved ground the chamfer stood as a kerb between the two asphalts (Theux route 4800 m).
        let mut stations = verge::stations(&road_line, &shift_line);
        let pads: Vec<sideroads::Paved> = input
            .side_roads
            .iter()
            .filter(|r| !r.branch)
            .filter_map(|r| sideroads::Paved::new(r.points[0], &r.points, input.borders, &road_line))
            .filter(|g| g.on >= sideroads::ON_ROAD)
            .collect();
        let (minor, areas) = minor_ways(input, &road_line, &shift_line);
        let side = input.side_roads.iter().filter_map(|r| network::strip(&r.points, r.width));
        let early = network::Network::new(
            std::iter::once(stations.clone()).chain(side).chain(minor).collect(),
            pads.iter().collect(),
            areas,
        );
        early.open(&mut stations, 0);
        let mut flush = network::muted(&stations, FLUSH_PAD);
        let metres = |side: &[[f64; 2]]| side.iter().map(|r| r[1] - r[0]).sum::<f64>();
        control.say(&format!(
            "network: the edge flush where it meets another surface over {:.0} m left, {:.0} m right",
            metres(&flush[0]),
            metres(&flush[1])
        ));
        for run in input.gutters.map(|g| g.0).unwrap_or_default() {
            let arc = |route: f64| route - input.gutters.map_or(0., |g| g.1) + input.start - from;
            flush[usize::from(!run.left)].push([arc(run.from), arc(run.to)]);
        }
        crate::pavement::Pavement::new(
            spec,
            &line.at,
            line.points.iter().map(|p| [p[0], p[1]]).collect(),
            &paved_width,
            &paved_shift,
            drop,
            quiet,
            flush,
        )
        .tied(
            // The wear the ribbon draws on each of its sections (a metre), with the look's relief there.
            input.road_look.filter(|(l, _)| input.road_texture.is_some() && l.surface.wear > 0.).map_or_else(
                Vec::new,
                |(l, origin)| {
                    (0..=(line.length() / RIBBON_STEP).floor() as usize)
                        .map(|i| {
                            let route = i as f64 * RIBBON_STEP + origin - input.start + from;
                            Some((look::Look::wear_variant(l.variant(route)), l.relief(route)))
                        })
                        .collect()
                },
            ),
            road_period,
        )
        .uneven(input.road_look.map_or_else(Vec::new, |(l, origin)| {
            // As uneven as the road look draws the asphalt there, the mean over the look's ramp either way.
            let raw: Vec<f64> = line.at.iter().map(|arc| l.uneven(arc + origin - input.start + from)).collect();
            let before = |arc: f64| line.at.partition_point(|&a| a < arc);
            let mean = |arc: &f64| {
                let near = &raw[before(arc - look::RAMP)..before(arc + look::RAMP)];
                near.iter().sum::<f64>() / near.len() as f64
            };
            line.at.iter().map(mean).collect()
        }))
    });
    let margin = pavement.as_ref().map_or(0., |p| p.margin());
    // The road texture's broken edge goes with the raised edge.
    let edged = input.pavement.is_some_and(|p| p.edge);
    let surface = remesh::build_with(
        &line,
        &Grid::new(fine.iter().collect(), 4.),
        pavement.as_ref().map(|p| p as &dyn remesh::Layout),
    );
    let side = Roadside::new(&road_line, &shift_line);
    let kerb = side.within(crate::clearing::BLOCK_SIDE);
    let band = Grid::new(surface.triangles.iter().collect(), 4.);
    let mut ground: Vec<Triangle> = Vec::with_capacity(fine.len());
    // A corner comes down by the most any face on it needs, in every face on it, so the ground keeps no cracks.
    let corner = |p: &[f64; 3]| [p[0], p[1]].map(|v| (v * 1000.).round() as i64);
    let mut drops: HashMap<[i64; 2], f64> = HashMap::new();
    for mut t in fine.drain(..) {
        if surface.replaces(&t) {
            continue;
        }
        let mut settled = [false; 3];
        for (p, on) in t.pos.iter_mut().zip(&mut settled) {
            if let Some(z) = surface.settled(*p) {
                p[2] = z;
                *on = true;
            }
        }
        let mut under = t;
        keep_under_band(&mut under, settled, &band);
        for (p, q) in t.pos.iter().zip(&under.pos) {
            if q[2] < p[2] {
                let d = drops.entry(corner(p)).or_insert(0.);
                *d = d.max(p[2] - q[2]);
            }
        }
        ground.push(t);
    }
    drop(band);
    for p in ground.iter_mut().flat_map(|t| t.pos.iter_mut()) {
        if let Some(d) = drops.get(&corner(p)) {
            p[2] -= d;
        }
    }
    let mut road: Vec<Triangle> = surface
        .triangles
        .iter()
        .map(|t| {
            let mut t = *t;
            let c = [0, 1].map(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.);
            t.material = Some(if side.on_road(c, margin) { road_id } else { ground_id });
            let n = t.normal().map(|v| v as f32);
            t.normal = [if n[2] < 0. { n.map(|v| -v) } else { n }; 3];
            t.uv = t.pos.map(|p| [0, 1].map(|k| ((p[k] - anchor[k]) / UV_PERIOD) as f32));
            t
        })
        .collect();
    drop(surface);
    if let Some(yards) = input.yards {
        // Only the material changes, by the centroid: the ground's faces and seams stay as they were.
        let (mut count, mut area) = ([0usize; 2], [0.; 2]);
        for t in ground.iter_mut().chain(road.iter_mut()).filter(|t| t.material == Some(ground_id)) {
            let c = [0, 1].map(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.);
            if let Some(id) = yards.surface(c) {
                t.material = Some(u32::from(id));
                let k = usize::from(id == crate::yards::DIRT);
                count[k] += 1;
                area[k] += ((t.pos[1][0] - t.pos[0][0]) * (t.pos[2][1] - t.pos[0][1])
                    - (t.pos[2][0] - t.pos[0][0]) * (t.pos[1][1] - t.pos[0][1]))
                    .abs()
                    / 2.;
            }
        }
        control.say(&format!(
            "yards: {} gravel triangles ({:.0} m2), {} dirt ({:.0} m2)",
            count[0], area[0], count[1], area[1]
        ));
    }
    if let Some(a) = input.edits.filter(|a| a.edits.patches.iter().any(|p| p.ground.loose())) {
        // A loose patch gives the ground triangles under it (within the yards' reach of the road) its surface id.
        let mut count = 0;
        for t in ground.iter_mut().chain(road.iter_mut()).filter(|t| t.material == Some(ground_id)) {
            let c = [0, 1].map(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.);
            if let Some(id) =
                crate::edits::patch_surface(a.edits, c).filter(|_| nearest(&road_line, c[0], c[1]).0 <= yards::REACH)
            {
                t.material = Some(u32::from(id));
                count += 1;
            }
        }
        control.say(&format!("edits: {count} ground triangles take a patch's gravel or dirt surface"));
    }
    let look = input.road_look.filter(|_| input.road_texture.is_some());
    // The look's ranges on the course: its origin, the build's start and the course's start.
    let to_arc = |route: f64| route - look.map_or(0., |l| l.1) + input.start - from;
    // Dirt aprons where the side roads (not branches) and the unpaved tracks meet the road: their starts on the
    // road line and the side they leave to, found from the geometry (drawn only, under the paint).
    let mouths: Vec<look::Mouth> = match look {
        Some((l, _)) if l.mouths > 0. => {
            let side_of = |s: f64, points: &[[f64; 2]]| -> Option<f64> {
                let k = 4.min(points.len() - 1);
                let d = [points[k][0] - points[0][0], points[k][1] - points[0][1]];
                if d[0].hypot(d[1]) < 1e-6 {
                    return None;
                }
                let (p, q) =
                    (road_line.sample((s - 1.).max(0.)).0, road_line.sample((s + 1.).min(road_line.length())).0);
                let h = [q[0] - p[0], q[1] - p[1]];
                let len = h[0].hypot(h[1]).max(1e-9);
                let dot = d[0] * -h[1] / len + d[1] * h[0] / len;
                Some(dot.signum())
            };
            let mut mouths: Vec<look::Mouth> = input
                .side_roads
                .iter()
                .filter(|r| !r.branch)
                .filter_map(|r| {
                    let (s, _) = rbr_btb_writer::road::project(&road_line, [r.points[0][0], r.points[0][1], 0.]);
                    side_of(s, &r.points).map(|side| (s, side, false))
                })
                .chain(input.tracks.iter().filter_map(|t| {
                    let (s, _) = rbr_btb_writer::road::project(&road_line, [t.points[0][0], t.points[0][1], 0.]);
                    side_of(s, &t.points).map(|side| (s, side, t.kind == crate::tracks::Kind::Gravel))
                }))
                .map(|(s, side, gravel)| look::Mouth { arc: s, side, gravel, cover: None })
                .collect();
            mouths.sort_by(|a, b| a.arc.total_cmp(&b.arc));
            // One apron per mouth: neighbours within 3 m share one's dirt, gravel winning over mud.
            let mut kept: Vec<look::Mouth> = Vec::with_capacity(mouths.len());
            for m in mouths {
                match kept.last() {
                    Some(k) if m.arc - k.arc <= 3. => {
                        if m.gravel && !k.gravel {
                            *kept.last_mut().expect("last") = m;
                        }
                    }
                    _ => kept.push(m),
                }
            }
            kept
        }
        _ => Vec::new(),
    };
    if input.road_texture.is_some() {
        // Grip across and along the road: the ids of the paved edge, dirty stretches and the verge (`grip`), by centroid,
        // only the material changes. Mouths: the side roads', the tracks' and the yards' (loose ground by the road).
        let crowns = input.crowns();
        let centre = |t: &Triangle| [0, 1].map(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.);
        let mut arcs: Vec<f64> = mouths.iter().map(|m| m.arc).collect();
        if input.yards.is_some() || input.edits.is_some() {
            let mut yard_arcs: Vec<f64> = ground
                .iter()
                .chain(&road)
                .filter(|t| matches!(t.material, Some(17 | 133)))
                .filter_map(|t| side.locate(centre(t)).filter(|l| l.0 > 0. && l.0 < 4.).map(|l| l.2))
                .collect();
            yard_arcs.sort_by(f64::total_cmp);
            // One mouth per run of loose ground (a gap over 6 m starts another), at its middle.
            let mut run: Vec<f64> = Vec::new();
            for a in yard_arcs {
                if run.last().is_some_and(|l| a - l > 6.) {
                    arcs.push((run[0] + run[run.len() - 1]) / 2.);
                    run.clear();
                }
                run.push(a);
            }
            if !run.is_empty() {
                arcs.push((run[0] + run[run.len() - 1]) / 2.);
            }
        }
        let route = |arc: f64| arc + look.map_or(0., |l| l.1) - input.start + from;
        let leafy = |arc: f64| look.is_some_and(|(l, _)| l.leafy(route(arc)));
        let cover = |e: f64, n: f64| crowns.as_ref().map_or(0., |c| c.coverage(e, n, bank::GROW));
        let plan = crate::grip::Grip {
            mouths: arcs,
            damps: look.map_or_else(Vec::new, |(l, _)| l.damp.iter().map(|d| (to_arc(d.from), to_arc(d.to))).collect()),
            leafy: &leafy,
            cover: &cover,
            wear: look.map_or(0., |(l, _)| l.surface.wear),
            hand: look.map_or_else(Vec::new, |(l, _)| {
                let mut hand: Vec<(f64, f64, u32)> = l
                    .sections
                    .iter()
                    .filter_map(|s| {
                        let id = match s.grip? {
                            look::GripKind::Clean => road_id,
                            look::GripKind::Edge => crate::grip::EDGE,
                            look::GripKind::Damp => crate::grip::DAMP,
                            look::GripKind::Dirty => crate::grip::DIRTY,
                            look::GripKind::Gravel => crate::grip::GRAVEL,
                            look::GripKind::Dirt => crate::grip::DIRT,
                        };
                        Some((to_arc(s.runs[look::GRIP].0), to_arc(s.runs[look::GRIP].1), id))
                    })
                    .collect();
                hand.dedup();
                hand
            }),
            worn: look.map_or_else(Vec::new, |(l, _)| {
                let id = |s: &look::Section| crate::grip::WORN[look::Look::wear_variant(l.variant(s.from))];
                l.sections.iter().filter_map(|s| Some((to_arc(s.from), to_arc(s.to), id(s)?))).collect()
            }),
            dirt: look.map_or_else(Vec::new, |(l, _)| {
                let loose = |s: &look::Section| s.dirt.filter(|d| s.grip.is_none() && d.kind != look::DirtKind::Leaves);
                let lies = |s: &look::Section, d: look::Dirt| crate::grip::Dirt {
                    arcs: (to_arc(s.from), to_arc(s.to)),
                    side: d.side,
                    amount: d.amount,
                    mud: d.kind == look::DirtKind::Mud,
                };
                l.sections.iter().filter_map(|s| loose(s).map(|d| lies(s, d))).collect()
            }),
        };
        let mut tally = std::collections::BTreeMap::<u32, (usize, f64)>::new();
        for t in ground.iter_mut().chain(road.iter_mut()) {
            let c = centre(t);
            let Some((across, width, _, arc)) = side.nearest(c) else { continue };
            let clearance = across.abs() - width * 0.5;
            // How far across the paved strip the triangle reaches (0 its left edge), for what lies at one side of it.
            let reach = || {
                let u = |p: [f64; 2]| side.nearest(p).map_or(0.5, |(across, width, ..)| 0.5 - across / width.max(0.1));
                let us = if plan.dirt.is_empty() { [u(c); 3] } else { t.pos.map(|p| u([p[0], p[1]])) };
                [us.iter().fold(f64::MAX, |m, v| m.min(*v)), us.iter().fold(f64::MIN, |m, v| m.max(*v))]
            };
            let id = match t.material {
                Some(m) if m == road_id => plan.road(c[0], c[1], arc, -clearance, reach()),
                Some(m) if m == ground_id && clearance > 0. => plan.verge(c[0], c[1], clearance),
                _ => None,
            };
            if let Some(id) = id {
                t.material = Some(id);
                let area = ((t.pos[1][0] - t.pos[0][0]) * (t.pos[2][1] - t.pos[0][1])
                    - (t.pos[2][0] - t.pos[0][0]) * (t.pos[1][1] - t.pos[0][1]))
                    .abs()
                    / 2.;
                let e = tally.entry(id).or_default();
                *e = (e.0 + 1, e.1 + area);
            }
        }
        let list: Vec<String> = tally.iter().map(|(id, (n, a))| format!("{id}: {n} ({a:.0} m2)")).collect();
        control.say(&format!("grip: {} ({} mouths)", list.join(", "), plan.mouths.len()));
    }
    if road.is_empty() {
        return Err("the road band found no ground to follow".into());
    }
    control.say(&format!("{} road triangles replace {} ground triangles", road.len(), ground.len()));
    if let Some((p, tied)) = pavement.as_ref().and_then(|p| p.wear().map(|t| (p, t))) {
        // The relief tied to the drawn wear: its features by driveline s, offset (left +) and stage position, `*` those
        // the lane's columns are moved onto.
        let list: Vec<String> = tied
            .centres(&|s| p.frame(s))
            .iter()
            .map(|(s, o, _, kind, columns)| {
                let (c, t) = line.sample(*s);
                let l = t[0].hypot(t[1]).max(1e-9);
                let (x, y) = (c[0] - t[1] / l * o - origin[0], c[1] + t[0] / l * o - origin[1]);
                format!("{kind}{columns}@{:.2}:{o:+.2}:{x:.2}:{y:.2}", s - start)
            })
            .collect();
        let counts: Vec<String> = tied.counts().iter().map(|(k, with, all)| format!("{k} {with}/{all}")).collect();
        control.say(&format!("relief: features with vertices of their own: {}", counts.join(", ")));
        control.say(&format!("relief features (kind@s:offset:x:y): {}", list.join(" ")));
    }
    control.check()?;

    // Collision: the fine ground and the road. The driveline's heights, the physics and the spawn come from it.
    let collision: Vec<&Triangle> = ground.iter().chain(&road).collect();
    let grid = Grid::new(collision.clone(), 4.);
    let (missing, along) = snap_to_ground(&mut line, &grid);
    if missing > line.points.len() / 100 {
        return Err(format!("{missing}/{} driveline points have no collision within 3 m", line.points.len()));
    }
    let physics = surfaces::physics(along);
    let (spawn, heading) = {
        let (p, tangent) = line.sample((start - GRID_BEHIND).max(0.));
        let (z, _) = ground_near(&grid, p).ok_or("no ground under the start position")?;
        ([p[0], p[1], z], tangent)
    };
    let (road_line, shift_line) =
        (Line { width: paved_width, ..line.clone() }, Line { width: paved_shift, ..line.clone() });
    // The look's road texture spans road::LONG periods; the stubs share it.
    let road_period = road_period * if look.is_some() { f64::from(road::LONG) } else { 1. };
    // The asphalt ends at a gutter's inner edge: the strip lies over the outer part of the paved surface.
    let gutter_arc = |route: f64| route - input.gutters.map_or(0., |g| g.1) + input.start - from;
    let inset = input.gutters.map(|(runs, _)| crate::gutters::Inset::new(runs, &gutter_arc, road_line.length()));
    let (ribbon, ribbon_edges, ribbon_sections) =
        ribbon_rows(&road_line, &shift_line, &grid, road_period, pavement.as_ref(), &|s| {
            inset.as_ref().map_or([0.; 2], |i| i.at(s))
        });
    control.say(&format!("road ribbon: {} drawn triangles", ribbon.len()));
    // Each ribbon section's material: (light gain step, leaf level), a section being RIBBON_STEP long.
    let keys: Vec<(i32, usize)> = match look {
        Some((l, route_from)) => (0..ribbon_sections.last().map_or(0, |k| *k as usize + 1))
            .map(|i| l.variant(i as f64 * RIBBON_STEP + route_from - input.start + from))
            .collect(),
        None => Vec::new(),
    };
    // The shoulder outside the chamfer's foot (drawn only), by the material key of the section it lies beside. With the
    // ground's materials the GPU grass meets the road: the shoulder's soil rim read as a dark band, the shadowed side of a
    // slab floating on the verge (user, 2026-11-30).
    let mut shoulders = BTreeMap::<(i32, usize), Vec<Triangle>>::new();
    if look.is_some() && pavement.is_some() && input.road_texture.is_some() && input.ground_material.is_none() {
        let crowns = input.crowns();
        let wood =
            |e: f64, n: f64| crowns.as_ref().map_or(0., |c| f64::from(c.coverage(e, n, bank::GROW)).clamp(0., 1.));
        for (i, triangles) in shoulder::build(&ribbon_edges, &grid, &wood).into_iter().enumerate() {
            shoulders.entry(keys[i.min(keys.len() - 1)]).or_default().extend(triangles);
        }
        control.say(&format!("shoulder: {} drawn-only triangles", shoulders.values().map(Vec::len).sum::<usize>()));
    }
    let marks = look
        .map(|(l, _)| {
            look::paint(l, &to_arc, &road_line, &shift_line, &grid, &|s| inset.as_ref().map_or([0.; 2], |i| i.at(s)))
        })
        .unwrap_or_default();
    // The side roads' and tracks' aprons and the sections' hand-set dirt (which the grip does not see).
    let drawn_mouths: Vec<look::Mouth> = mouths
        .iter()
        .cloned()
        .chain(look.map_or_else(Vec::new, |(l, _)| l.hand_dirt(&to_arc, road_line.length())))
        .collect();
    // Dirt and damp lie on the drawn road (the ribbon), which floats over the collision surface to clear its bumps.
    let on_ribbon = Grid::new(ribbon.iter().collect(), 4.);
    let mut aprons = if drawn_mouths.is_empty() {
        Vec::new()
    } else {
        look::dirt(&drawn_mouths, &road_line, &shift_line, &on_ribbon)
    };
    // Damp patches darkening the road under trees and in hollows (drawn only, under the paint).
    let damps = match look {
        Some((l, _)) if !l.damp.is_empty() => look::damp(l, &to_arc, &road_line, &shift_line, &on_ribbon),
        _ => Vec::new(),
    };
    if !aprons.is_empty() {
        control.say(&format!(
            "road dirt: {} aprons ({} gravel) at side-road and track mouths",
            aprons.len(),
            aprons.iter().filter(|(m, _)| m.gravel).count()
        ));
    }
    if !damps.is_empty() {
        control.say(&format!(
            "road damp: {} patches, {} triangles",
            damps.len(),
            damps.iter().map(|(_, t)| t.len()).sum::<usize>()
        ));
    }
    // The drawn-only ground carries the far part of the side roads and the unpaved tracks.
    let draw_tracks = input.ground_detail.is_some() && !input.tracks.is_empty();
    let far_grid = (!input.side_roads.is_empty() || draw_tracks)
        .then(|| Grid::new(collision.iter().copied().chain(&coarse).collect(), 4.));
    // Side-road stubs: drawn apart from the ribbon (the look keys the ribbon by section index), with the road's material.
    let stubs = match &far_grid {
        Some(g) if !input.side_roads.is_empty() => {
            // (the drawn stage road, which a through road the line turns off is laid over)
            let over = Grid::new(ribbon.iter().collect(), 4.);
            sideroads::build(input.side_roads, input.borders, &road_line, g, &over, &shift_line, road_period, road_id)
        }
        _ => sideroads::Drawn::default(),
    };
    // A section's hand-set dirt lies over a side road's mouth as over the road: an apron of the nearest one's kind along
    // the side road's first metres (the user, 8 Dec 2026, Theux 4.0 km: "the dirtyness should cover the whole joint part").
    if let Some((l, _)) = look {
        let hand = l.hand_dirt(&to_arc, road_line.length());
        let on_stubs = Grid::new(stubs.drawn.iter().collect(), 4.);
        for r in &stubs.by_road {
            let s = rbr_btb_writer::road::project(&road_line, [r.start[0], r.start[1], 0.]).0;
            let near = hand.iter().filter(|m| (m.arc - s).abs() <= look::DIRT_STEP);
            let Some(m) = near.min_by(|a, b| (a.arc - s).abs().total_cmp(&(b.arc - s).abs())) else { continue };
            // (on every side road's ground: a junction's paved ground is drawn with the first of its roads)
            let on_stub = &on_stubs;
            // (whole from the stage road's edge: its texture fades in over its first two metres)
            let lead = look::MOUTH_LENGTH - look::DIRT_STEP;
            let on = look::Mouth { arc: r.from + look::MOUTH_LENGTH / 2. - lead, ..m.clone() };
            // It keeps the stage's arc: its texture's light is that section's (with the side road's own arc, a few
            // metres, it took the stage's first section's: mud as dark as the asphalt under it, Theux route 4019 m).
            // Over a junction's paved ground it lies across the whole of it, its flanks too, as far as that ground goes
            // (the user, 8-9 Dec 2026, Theux 4.0 km: "the dirtyness should cover the whole joint part").
            let wide = match &r.ground {
                Some(_) => {
                    Line { width: r.centre.width.iter().map(|w| w + 2. * PAD_MUD).collect(), ..r.centre.clone() }
                }
                None => r.centre.clone(),
            };
            // (not under the stage road's ribbon, which lies a few millimetres over it: the two cut each other in
            // steps; the stage road's section has its own dirt)
            // Each corner on the side roads' ground under it (the apron's drape looks within 0.6 m of the line's
            // height: a junction on a slope is further off), else the triangle is not laid.
            let laid = |t: &Triangle| {
                let mut t = *t;
                for p in &mut t.pos {
                    let h = on_stub.ground(p[0], p[1], p[2]).map(|(h, _)| h).filter(|h| (h - p[2]).abs() < 3.)?;
                    if clearance(&road_line, &shift_line, p[0], p[1]) <= -MUD_UNDER {
                        return None;
                    }
                    p[2] = h + look::DIRT_LIFT;
                }
                Some(t)
            };
            for (_, t) in look::dirt(&[on], &wide, &r.shift, on_stub) {
                aprons.push((m.clone(), t.iter().filter_map(laid).collect()));
            }
        }
    }
    // A side road that goes on from the road the line was on is that road: its markings go on along it, and the stage
    // road's stop where the line turns off it (they bent into the lane with the route, and the road went on unpainted).
    let marks = match look {
        Some((l, _)) => {
            let mut marks = marks;
            let arc = |p: [f64; 2]| rbr_btb_writer::road::project(&road_line, [p[0], p[1], 0.]).0;
            for r in &stubs.by_road {
                let Some(on) = r.follows.map(arc) else { continue };
                let mouth = arc(r.start);
                let over: Vec<&look::Marking> =
                    l.markings.iter().filter(|m| (to_arc(m.from)..=to_arc(m.to)).contains(&on)).collect();
                if over.is_empty() {
                    continue;
                }
                // The stage road's paint from the mouth to the markings' end, where they end within TURN_PAINT of it.
                let ahead = mouth >= on;
                let ends = |m: &&look::Marking| if ahead { to_arc(m.to) - mouth } else { mouth - to_arc(m.from) };
                if over.iter().all(|m| ends(m) <= TURN_PAINT) {
                    // (from where the through road's own ribbon and paint take over: `on`)
                    let (lo, hi) = if ahead { (on, mouth + TURN_PAINT) } else { (mouth - TURN_PAINT, on) };
                    marks.retain(|t| {
                        let c = [0, 1].map(|k| t.pos.iter().map(|p| p[k]).sum::<f64>() / 3.);
                        !(lo..=hi).contains(&arc(c))
                    });
                }
                let to = r.centre.length().min(r.from + STUB_PAINT);
                let own = look::Look {
                    markings: over.iter().map(|m| look::Marking { from: r.from, to, ..(*m).clone() }).collect(),
                    ..l.clone()
                };
                let g = Grid::new(r.triangles.iter().chain(&r.pad).collect(), 4.);
                marks.extend(look::paint(&own, &|s| s, &r.centre, &r.shift, &g, &|_| [0.; 2]));
            }
            marks
        }
        None => marks,
    };
    if stubs.filled > 0 {
        control.say(&format!("junctions: {} of {} side roads' mouths paved to the survey's borders, {} ways the survey has no road under left out", stubs.filled, stubs.by_road.len(), stubs.off_survey));
    }
    // Unpaved tracks: drawn only, on the same ground. With a road look a gravel track or drive is the unpaved lane's own
    // stone (its material and its texture's length): the tracks' own strip of the same photo drew darker and coarser, a
    // slab beside the stage's gravel lane where a drive forks off it (Theux route 1239 m).
    let lane_stone = look.filter(|(l, _)| l.surface.wear > 0.).map(|_| look::Look::unpaved_key());
    let (track_ruts, track_gravel) = match &far_grid {
        Some(g) if draw_tracks => crate::tracks::build(
            input.tracks,
            g,
            input.bare.unwrap_or(input.ground),
            &|e, n| clearance(&road_line, &shift_line, e, n),
            lane_stone.map(|_| road_period),
        ),
        _ => (Vec::new(), Vec::new()),
    };
    if !input.tracks.is_empty() {
        control.say(&format!(
            "tracks: {} drawn, {} rut and {} gravel triangles",
            input.tracks.len(),
            track_ruts.len(),
            track_gravel.len()
        ));
    }
    // Gutters: weathered concrete over the outer part of the paved surface, the road's surface id in the collision.
    let gutters = input
        .gutters
        .map(|(runs, _)| crate::gutters::build(runs, &gutter_arc, &road_line, &shift_line, &grid, road_id))
        .unwrap_or_default();
    let mut gutter_variants = BTreeMap::<i32, Vec<Triangle>>::new();
    for (route, triangles) in &gutters.pieces {
        let gain = look.map_or(0, |(l, _)| l.variant(*route).0);
        gutter_variants.entry(gain).or_default().extend_from_slice(triangles);
    }
    // Bridges: slabs and parapets; the parapets join the collision.
    // The edits' `parapets` change a bridge's sides (railing, open); the others keep their stone parapets.
    let parapets = input.edits.map_or(&[][..], |a| &a.edits.parapets[..]);
    let (sides, unmatched) = deck::sides(input.bridges, parapets);
    for &k in &unmatched {
        let p = &parapets[k];
        control.say(&format!("edits: parapets at {:.1}, {:.1} matched nothing (no bridge within 30 m)", p.e, p.n));
    }
    if !parapets.is_empty() {
        let changed: Vec<String> = input
            .bridges
            .iter()
            .zip(&sides)
            .filter(|(_, s)| **s != deck::Sides::default())
            .map(|(b, s)| {
                let p = b.deck.points[b.deck.points.len() / 2];
                format!("{:.0}, {:.0} left {:?} right {:?}", p[0], p[1], s.kinds[0], s.kinds[1]).to_lowercase()
            })
            .collect();
        control.say(&format!("edits: parapets changed on {} bridges: {}", changed.len(), changed.join("; ")));
    }
    let decks: Vec<deck::Deck> =
        input.bridges.iter().zip(&sides).map(|(b, s)| deck::build(b, ground_id, UV_PERIOD, s)).collect();
    // The props library, when open, textures the listed guard rails and the wooden poles (the opt-in): without it
    // (or without the asset) the lines stay flat and the build is byte-identical.
    let has_model = |id: &str| input.model_props.map(|(models, _)| models.index().get(id).is_some()).unwrap_or(false);
    // The edits' hand poles join the surveyed ones; those on the paved strip are dropped as any pole is.
    let hand = input.edits.map(|a| &a.edits.poles[..]).filter(|h| !h.is_empty());
    let hand_set = hand.map(|hand| {
        let (set, c) = poles::with_hand(input.poles.cloned().unwrap_or_default(), hand);
        let dropped = hand
            .iter()
            .filter(|h| h.kind != rbr_stage_edits::PoleType::Remove)
            .flat_map(|h| &h.line)
            .filter(|q| clearance(&road_line, &shift_line, q[0], q[1]) < lines::ROAD_CLEARANCE)
            .count();
        control.say(&format!(
            "edits: hand poles {} added, {} replaced, {} removed, {dropped} on the road dropped",
            c.added, c.replaced, c.removed
        ));
        set
    });
    let pole_set = hand_set.as_ref().or(input.poles);
    let overhead =
        pole_set.map(|set| overhead(set, input, &road_line, &shift_line, ground_id, has_model(lines::POLE_MODEL)));
    // The full placement dump (`--objects`): collected as the build places things, written to `Report::objects`.
    let mut dump = crate::authoring::Dump::default();
    // The drawn OSM and PICC barrier ways (their lines after the edits' discs cut them): the dump reads them too.
    let barrier_ways: Vec<osm::Way> = input
        .barriers
        .map(|ways| {
            let near = |e: f64, n: f64| nearest(&road_line, e, n).0 <= BARRIER_DRAW;
            let ways: Vec<osm::Way> =
                ways.iter().filter(|w| w.line.iter().any(|p| near(p[0], p[1]))).cloned().collect();
            match input.edits {
                Some(a) => crate::edits::clip_ways(ways, a.edits),
                None => ways,
            }
        })
        .unwrap_or_default();
    // (deduped below, after the hand fence lines are stepped out: `fences` is drawn from the deduped ways).
    // Hand-listed rails: one `barriers::build` for the yellow ones and one for the grey.
    let listed = barriers::rail_ways(
        input.rails,
        &line.points.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>(),
        &line.at,
        from,
        &|e, n| clearance(&road_line, &shift_line, e, n),
    );
    // Each rail with its way after the edits' discs cut it (the dump reads them; the groups below draw them).
    let listed_empty = listed.is_empty();
    let (listed_count, listed_yellow) = (listed.len(), listed.iter().filter(|(r, _)| r.yellow).count());
    let listed_clipped: Vec<(barriers::Rail, osm::Way)> = listed
        .into_iter()
        .flat_map(|(r, w)| {
            match input.edits {
                Some(a) => crate::edits::clip_ways(vec![w], a.edits),
                None => vec![w],
            }
            .into_iter()
            .map(move |w| (r, w))
        })
        .collect();
    let listed_rails: Vec<barriers::Drawn> = [false, true]
        .into_iter()
        .map(|yellow| {
            let ways: Vec<osm::Way> =
                listed_clipped.iter().filter(|(r, _)| r.yellow == yellow).map(|(_, w)| w.clone()).collect();
            // Only the grey rails take the galvanised texture; yellow paint stays flat.
            barriers::build(
                &ways,
                input.bare.unwrap_or(input.ground),
                &|e, n| clearance(&road_line, &shift_line, e, n),
                &|e, n| nearest(&road_line, e, n).0,
                ground_id,
                !yellow && has_model(barriers::RAIL_MODEL),
            )
        })
        .collect();
    // Hand-listed pasture fences: wood posts and concrete posts apart; no post within a side road stub's reach.
    let fence_lines = barriers::fence_lines(
        input.fences,
        &line.points.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>(),
        &line.at,
        from,
        &|e, n| clearance(&road_line, &shift_line, e, n),
    );
    let fence_lines: Vec<_> = fence_lines
        .into_iter()
        .flat_map(|(f, l)| match input.edits {
            Some(a) => crate::edits::clip_line(&l, a.edits, rbr_stage_edits::Class::Fences)
                .into_iter()
                .map(|l| (f, l))
                .collect(),
            None => vec![(f, l)],
        })
        .collect();
    // Parallel duplicate fence rows (hand list, OSM and PICC surveying one fence): one row kept per stretch.
    let (fence_lines, barrier_ways, dropped) =
        barriers::dedupe_fence_rows(fence_lines, barrier_ways, &|e, n| nearest(&road_line, e, n).0);
    if dropped.iter().sum::<f64>() >= 1. {
        control.say(&format!(
            "fences: duplicate rows dropped: hand {:.0} m, OSM {:.0} m, PICC {:.0} m",
            dropped[0], dropped[1], dropped[2]
        ));
    }
    let fences = input.barriers.map(|_| {
        barriers::build(
            &barrier_ways,
            input.bare.unwrap_or(input.ground),
            &|e, n| clearance(&road_line, &shift_line, e, n),
            &|e, n| nearest(&road_line, e, n).0,
            ground_id,
            false,
        )
    });
    // No post on a way: a side road's stub, a track or a surveyed drive (a hand fence along the lane ran on across the
    // track's mouth as rails, Theux route 1240 m; the user's note 44).
    let minor: Vec<(&[[f64; 2]], f64)> = input
        .tracks
        .iter()
        .map(|t| (t.points.as_slice(), t.width / 2. + 1.))
        .chain(input.yards.into_iter().flat_map(|y| y.drives.iter().map(|(l, half)| (l.as_slice(), half + 1.))))
        .collect();
    let at_stub = |p: [f64; 2]| {
        input
            .side_roads
            .iter()
            .any(|r| r.points.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < barriers::SIDE_ROAD_GAP))
            || minor.iter().any(|(line, reach)| {
                let b = crate::trees::bounds(line);
                !crate::trees::outside(b, p[0], p[1], *reach) && crate::trees::distance_to(line, p[0], p[1]) < *reach
            })
    };
    let pasture: Vec<barriers::Drawn> = [false, true]
        .into_iter()
        .map(|concrete| {
            let lines: Vec<Vec<[f64; 2]>> =
                fence_lines.iter().filter(|(f, _)| f.concrete == concrete).map(|(_, l)| l.clone()).collect();
            barriers::pasture(
                &lines,
                concrete,
                input.bare.unwrap_or(input.ground),
                &|e, n| nearest(&road_line, e, n).0,
                &at_stub,
                ground_id,
            )
        })
        .collect();
    // The edits' fences and walls, and the drawn cover of their ground patches.
    let hand = input.edits.map_or_else(crate::edits::Hand::default, |a| {
        crate::edits::hand_barriers(
            a.edits,
            input.bare.unwrap_or(input.ground),
            &|e, n| clearance(&road_line, &shift_line, e, n),
            &|e, n| nearest(&road_line, e, n).0,
            &at_stub,
            ground_id,
        )
    });
    let cover = input.edits.map_or_else(Default::default, |a| {
        // On the drawn surface: the band by the road is remeshed, and a cover on the bare ground sank under it there
        // (a gravel apron drew as the ground's own picture with green wedges, Chevron 3.45 km).
        let bare = input.bare.unwrap_or(input.ground);
        let surface = |e: f64, n: f64| bare(e, n).map(|z| grid.ground(e, n, z).map_or(z, |(h, _)| h));
        // Its edge along the road by the segments: the distance to the line's nearest point scallops it between them.
        let side = Roadside::new(&road_line, &shift_line);
        crate::edits::patch_cover(a.edits, &surface, &|e, n| side.probe([e, n]).map_or(1e3, |(c, _)| c))
    });
    let no_props = props::Input::default();
    let hand_placed = input.edits.is_some_and(|e| !e.edits.props.is_empty() || e.edits.poles.iter().any(|p| p.lamp));
    let (street, substituted): (Option<props::Drawn>, Vec<propmodel::Placed>) = input
        .props
        .or(hand_placed.then_some(&no_props))
        .map(|pi| street_props(pi, input, &line, from, &road_line, &shift_line, ground_id))
        .map_or_else(
            || (None, Vec::new()),
            |(d, s, warnings)| {
                for w in &warnings {
                    control.say(w);
                }
                (Some(d), s)
            },
        );
    let (mut grass_dropped, mut edit_props) = (0, 0);
    if let (Some(applied), Some(p)) = (input.edits, &street) {
        let placed = crate::edits::specs(applied.edits);
        for w in crate::edits::warnings(&placed, &|e, n| clearance(&road_line, &shift_line, e, n)) {
            control.say(&w);
        }
        edit_props = p.placed_exact.len();
    }
    let model_props = input.model_props.map(|(models, placed)| {
        let mut all: Vec<propmodel::Placed> = placed.to_vec();
        all.extend(substituted.clone());
        let near: Vec<propmodel::Placed> =
            all.iter().filter(|p| nearest(&road_line, p.e, p.n).0 <= propmodel::DRAW_REACH).cloned().collect();
        let mut drawn = propmodel::draw(
            models,
            &near,
            &propmodel::Context {
                ground: input.bare.unwrap_or(input.ground),
                clear: &|e, n| clearance(&road_line, &shift_line, e, n),
                reach: &|e, n| nearest(&road_line, e, n).0,
                wall: ground_id,
            },
        );
        // The edits' model tints recolour every instance of their model (they share its textures).
        for t in input.edits.map_or(&[][..], |a| &a.edits.model_tints[..]) {
            let f = t.factors();
            if propmodel::tint(&mut drawn.pieces, &t.id, f) {
                control.say(&format!("edits: model tint {} x {:.2}, {:.2}, {:.2}", t.id, f[0], f[1], f[2]));
            } else {
                control.say(&format!("edits: model tint {} matched nothing (no such model drawn)", t.id));
            }
        }
        drawn
    });
    let bank_props = input.bank_props.then_some(input.trees).flatten().map(|(placements, _)| {
        let crowns = input.crowns().unwrap_or_else(|| litter::Crowns::new(placements));
        bankprops::build(
            &road_line.points,
            &bankprops::Context {
                ground: input.bare.unwrap_or(input.ground),
                clear: &|e, n| clearance(&road_line, &shift_line, e, n),
                crowns: &crowns,
                trees: placements,
            },
        )
    });
    let mut walls: Vec<Triangle> = decks
        .iter()
        .flat_map(|d| d.collision.iter().copied())
        .chain(overhead.iter().flat_map(|o| o.collision.iter().copied()))
        .chain(fences.iter().flat_map(|f| f.collision.iter().copied()))
        .chain(listed_rails.iter().flat_map(|f| f.collision.iter().copied()))
        .chain(pasture.iter().flat_map(|f| f.collision.iter().copied()))
        .chain(hand.collision.iter().copied())
        .chain(street.iter().flat_map(|p| p.collision.iter().copied()))
        .chain(model_props.iter().flat_map(|p| p.collision.iter().copied()))
        .chain(stubs.collision.iter().copied())
        .chain(gutters.collision.iter().copied())
        .collect();
    if let Some(set) = input.buildings {
        walls.extend(set.collision.iter().map(|t| Triangle { material: Some(ground_id), ..*t }));
    }
    // The slab's top beside the road is drawn as ground (its picture: a dark verge edge) rather than as the parapets'
    // pale stone, which lit from above read as white flat patches (s 9430).
    let (deck_top, deck_drawn): (Vec<Triangle>, Vec<Triangle>) =
        decks.iter().flat_map(|d| d.drawn.iter().copied()).partition(|t| deck::is_slab_top(t, UV_PERIOD));
    drop(grid);
    let collision: Vec<&Triangle> = collision.into_iter().chain(&walls).collect();
    let (vista, far_ring) = match input.far_ground {
        Some(far) if options.vista_half_width > options.ground_half_width => {
            let reach = options.vista_half_width;
            let (triangles, size) = vista_triangles(
                &line,
                input.ground,
                far,
                options.ground_half_width,
                reach.min(VISTA_REACH),
                options.ground_surface,
                anchor,
            );
            control.say(&format!("{} vista triangles on {size} m cells", triangles.len()));
            let ring = if reach > VISTA_REACH {
                let (ring, size) = far_triangles(&line, far, reach, options.ground_surface, anchor);
                control.say(&format!("{} far triangles on {size} m cells", ring.len()));
                ring
            } else {
                Vec::new()
            };
            (triangles, ring)
        }
        _ => (Vec::new(), Vec::new()),
    };
    control.check()?;

    control.say("ground: far rings done");
    let mut objects = Objects::new(&folder.join("Objects.zip"), "tm")?;
    let mut bank = TextureZip::new(&folder.join("Textures.zip"))?;
    let (mut sections, mut names) = (String::new(), Vec::new());

    // Drawn: the road ribbon (material 0), every band and ground face and the vista (material 1; the vista in tiles
    // of its own, as big), by scenery cell. Collision keeps the band's road ids.
    // With ground images the tiles lie on world multiples of their side, so neighbouring pictures meet.
    let aligned = if input.ground_image.is_some() { [0., 0.] } else { origin };
    let mut tiles = BTreeMap::<(usize, usize, (i64, i64)), Builder>::new();
    // Leaf litter under the woods' crowns (the photo shows their canopy, not the floor).
    let crowns = input.crowns();
    // Crown cover averaged over about 20 m for the litter's distance fade (closed woods keep their floor).
    let cover_grid = crowns.as_ref().map(|c| c.cover_grid());
    let detail = match (input.photo_pack(), input.ground_image) {
        (Some(pack), Some(_)) => Some(detail::load_pack(&pack)?),
        _ => None,
    };
    control.say("ground: detail packs loaded");
    // The roadside verge look (olive patches, litter patches, leaning tufts) needs the pack's `verge` folder: without it the
    // ground and the tufts are as they were.
    let verge_look = input.ground_class.is_some_and(|d| d.join("verge").is_dir());
    let detail_origin = origin.map(|o| (o / DETAIL_PERIOD).floor() * DETAIL_PERIOD);
    let along = detail::Along::new(&road_line).with_shift(&shift_line);
    // Every way as one network of surfaces (`network`): the stage road, the side roads, the junctions' paved ground, the
    // tracks with their mouths' corners and the survey's drives. Where an edge meets another surface it is no edge.
    // Every street the course shows is a road as the stage road is: the side roads' edges take the land classes' strip,
    // the verge's paint and the edge's soil (the user, 9 Dec 2026, Theux 1.85 km: "it's clear that we are modelling
    // around our own track, but actually every street that we see on the course should be modelled properly").
    let network = {
        let side = stubs.by_road.iter().map(|r| verge::stations(&r.centre, &r.shift));
        let pads = stubs.by_road.iter().filter_map(|r| r.ground.as_ref()).collect();
        let (minor, areas) = minor_ways(input, &road_line, &shift_line);
        let ways = std::iter::once(verge::stations(&road_line, &shift_line)).chain(side).chain(minor);
        network::Network::new(ways.collect(), pads, areas)
    };
    let side_stations: Vec<verge::Station> = stubs
        .by_road
        .iter()
        .enumerate()
        .flat_map(|(i, r)| {
            let mut stations = network.own(verge::stations(&r.centre, &r.shift), i + 1);
            network.open(&mut stations, i + 1);
            stations
        })
        .collect();
    let painted_sides = side_stations.iter().map(|st| st.paint.iter().filter(|p| **p).count()).sum::<usize>();
    control.say(&format!("side roads: {} verge stations, {painted_sides} edges painted", side_stations.len()));
    let side_edges = verge::Edges::new(&side_stations);
    let all_stations = |stage: &[verge::Station]| [stage, &side_stations[..]].concat();
    // An unpaved lane under the woods has no grass verge: the video's forest lanes (Theux 0.35-1.3 km) run on earth and
    // leaf litter to the wheel tracks. `lanes` are the look's unpaved stretches as road arcs.
    let lanes: Vec<(f64, f64)> =
        look.map_or_else(Vec::new, |(l, _)| l.loose().into_iter().map(|(a, b)| (to_arc(a), to_arc(b))).collect());
    let on_lane = |e: f64, n: f64| {
        !lanes.is_empty() && along.at(e, n).is_some_and(|s| lanes.iter().any(|l| (l.0..l.1).contains(&s)))
    };
    // The land classes (`--ground-class`): the paved strip's neighbourhood, the class map and the pool of photos.
    let class_strip = input.ground_class.filter(|_| detail.is_some() && input.ground_image.is_some()).map(|_| {
        let mut stage = verge::stations(&road_line, &shift_line);
        network.open(&mut stage, 0);
        landclass::Strip::new(&all_stations(&stage))
    });
    // Under a bridge the drawn ground is the valley, not the causeway the collision holds. The two grounds differ only
    // where the levelling (`profile::reach`) reads a ground the bridge raised: the rest is not looked up (it took
    // five minutes of the full stage's build).
    let boxes: Vec<[f64; 4]> = input.bridges.iter().map(|b| b.bounds(crate::profile::reach(&input.line))).collect();
    let near_bridge =
        |p: &[f64; 3]| boxes.iter().any(|b| (b[0]..=b[2]).contains(&p[0]) && (b[1]..=b[3]).contains(&p[1]));
    let open = |triangles: &[Triangle]| -> Option<Vec<Triangle>> {
        let bare = input.bare.filter(|_| !input.bridges.is_empty())?;
        let mut out = triangles.to_vec();
        for t in &mut out {
            let mut opened = false;
            for p in t.pos.iter_mut().filter(|p| near_bridge(p)) {
                if let (Some(g), Some(b)) = ((input.ground)(p[0], p[1]), bare(p[0], p[1])) {
                    if g - b > CAUSEWAY {
                        p[2] = b;
                        opened = true;
                    }
                }
            }
            if opened {
                let n = t.normal().map(|v| v as f32);
                t.normal = [if n[2] < 0. { n.map(|v| -v) } else { n }; 3];
            }
        }
        Some(out)
    };
    control.say("ground: land classes done");
    let (road_open, ground_open, coarse_open) = (open(&road), open(&ground), open(&coarse));
    control.say("ground: bridge openings done");
    let cracks = crate::cracks::fill(ground_open.as_deref().unwrap_or(&ground));
    control.say(&format!("ground cracks: {} drawn-only filler triangles", cracks.len()));
    // The verge along the drawn road's edges: painted into the near ring's photos, and where the edge's soil lies.
    let mut verge_stations = input.road_texture.map(|_| verge::stations(&road_line, &shift_line)).unwrap_or_default();
    for run in input.gutters.map_or(&[][..], |g| g.0) {
        verge::mute(&mut verge_stations, run.left, gutter_arc(run.from), gutter_arc(run.to));
    }
    // No verge where the edge meets another surface: across a side road's, a track's or a drive's mouth, along a
    // junction's paved ground (the dark band cut the junction's asphalt from the stage road's).
    network.open(&mut verge_stations, 0);
    let open = verge_stations.iter().map(|st| st.paint.iter().filter(|p| !**p).count()).sum::<usize>();
    control.say(&format!(
        "network: {open} of the stage road's {} edge stations meet another surface",
        2 * verge_stations.len()
    ));
    // Across a mouth or beside a gutter the asphalt meets asphalt or concrete: its edge takes the texture [`FLUSH`] of the
    // width inside the rim, with no soil and no fade (a brown seam lay between the stage road and every junction).
    let flush = |t: &Triangle| {
        let mut c = *t;
        for k in 0..3 {
            let (p, u) = (c.pos[k], c.uv[k][0]);
            let rim = !(FLUSH..=1. - FLUSH).contains(&u);
            let arc = || rbr_btb_writer::road::project(&road_line, [p[0], p[1], 0.]).0;
            if rim && !verge_stations.is_empty() && !verge::painted(&verge_stations, arc(), [p[0], p[1]]) {
                // (a chamfer's foot a little further in than the asphalt's edge: with both on one u the chamfer drew
                // the texture's single column, a comb of bars along the edge)
                let out = 1. - (u.min(1. - u) / FLUSH_EDGE).min(1.);
                let inside = FLUSH + if pavement.is_some() { FLUSH_FOOT * out } else { 0. };
                c.uv[k][0] = if u < 0.5 { inside } else { 1. - inside };
            }
        }
        c
    };
    // The ribbon of a road look is split by section into its variants' materials (ROAD_VARIANT + index), the paint apart.
    let mut variants = BTreeMap::<(i32, usize), Vec<Triangle>>::new();
    for (t, i) in ribbon.iter().zip(&ribbon_sections).filter(|_| look.is_some()) {
        variants.entry(keys[(*i as usize).min(keys.len() - 1)]).or_default().push(flush(t));
    }
    // With a road look the side roads take the material of the stage road's section beside them (the base material
    // has no light gain: it shows pale); a junction's paved ground that material's plain twin (PAD_VARIANT + index).
    let mut pads = BTreeMap::<(i32, usize), Vec<Triangle>>::new();
    if let Some((l, route_from)) = look {
        for r in &stubs.by_road {
            // (the road the line was on: that road's section, not the one at the mouth, where the look changes)
            let (start, triangles) = (r.follows.unwrap_or(r.start), &r.triangles);
            let s = rbr_btb_writer::road::project(&line, [start[0], start[1], 0.]).0;
            let key = l.variant(s + route_from - input.start + from);
            // The road the line came along keeps its look; another road has its own class's ([`look::Look::side_key`]).
            let own = r.follows.is_none() && l.surface.wear > 0.;
            let key = if own { look::Look::side_key(key, &r.class) } else { key };
            variants.entry(key).or_default().extend_from_slice(triangles);
            pads.entry(key).or_default().extend_from_slice(&r.pad);
        }
    }
    if let Some(key) = lane_stone.filter(|_| !track_gravel.is_empty()) {
        variants.entry(key).or_default().extend_from_slice(&track_gravel);
    }
    let mut drawn = vec![
        (0, 0, if look.is_some() { [].iter() } else { ribbon.iter() }),
        (0, 0, if look.is_some() { [].iter() } else { stubs.drawn.iter() }),
        (TRACK_RUTS, 0, track_ruts.iter()),
        (TRACK_GRAVEL, 0, if lane_stone.is_some() { [].iter() } else { track_gravel.iter() }),
    ];
    drawn.extend(variants.values().enumerate().map(|(k, t)| (ROAD_VARIANT + k, 0, t.iter())));
    drawn.extend(pads.values().enumerate().map(|(k, t)| (PAD_VARIANT + k, 0, t.iter())));
    drawn.extend(shoulders.values().enumerate().map(|(k, t)| (SHOULDER_VARIANT + k, 0, t.iter())));
    drawn.extend(gutter_variants.values().enumerate().map(|(k, t)| (GUTTER_VARIANT + k, 0, t.iter())));
    drawn.extend(aprons.iter().enumerate().map(|(k, (_, t))| (DIRT_VARIANT + k, 0, t.iter())));
    // Damp patches share three strength levels' textures; each gain of the look has its own material.
    let mut damp_groups: Vec<((usize, f64), Vec<Triangle>)> = Vec::new();
    if let Some((l, _)) = look {
        for (route, triangles) in &damps {
            let strength = l.damp.iter().find(|d| d.from == *route).map_or(0.5, |d| d.strength);
            let level = if strength < 0.45 {
                0
            } else if strength < 0.7 {
                1
            } else {
                2
            };
            let gain = look::Look::values(l.variant(*route)).0;
            match damp_groups.iter_mut().find(|((lv, g), _)| *lv == level && *g == gain) {
                Some((_, t)) => t.extend_from_slice(triangles),
                None => damp_groups.push(((level, gain), triangles.clone())),
            }
        }
    }
    drawn.extend(damp_groups.iter().enumerate().map(|(k, (_, t))| (DAMP_VARIANT + k, 0, t.iter())));
    drawn.extend([
        (ROAD_PAINT, 0, marks.iter()),
        (1, 0, road_open.as_deref().unwrap_or(&road).iter()),
        (1, 0, ground_open.as_deref().unwrap_or(&ground).iter()),
        (1, 0, cracks.iter()),
        (1, 0, deck_top.iter()),
        (1, 0, coarse_open.as_deref().unwrap_or(&coarse).iter()),
        (2, 0, deck_drawn.iter()),
        (1, 1, vista.iter()),
        (1, 2, far_ring.iter()),
    ]);
    let mut classes: Option<landclass::Map> = None;
    let mut class_slots = HashMap::<(i64, i64), [usize; 4]>::new();
    // The near ground triangles' corner shares, in the drawn order.
    let mut class_shares: Vec<detail::ClassCorners> = Vec::new();
    // With the ground's materials the woods' floor reaches further out from the crowns ([`WOODS_REACH`]): its litter, not
    // the meadow's grass, runs to the road's edge under the trees (the photo-coloured ground hid the gap in its own shade).
    let litter_reach = if input.ground_material.is_some() { WOODS_REACH } else { bank::GROW };
    // (only the field the shares need: `Input` as a whole is not `Sync`)
    let in_rock = input.rock;
    // The roadside's sward (`crate::sward`), read by the ground's verge band, the GPU grass's cover and the tufts. By
    // what stands there (`sward::default_side`): none (litter) under a closed wood's crowns, the forest floor under or
    // beside lighter woods, rank at the foot of a row of shrubs, a hedge, a wall or a guard rail, mown by a building, else
    // grazed or cut to the asphalt: the video's pasture lanes have short grass to the edge and to the fence's posts (Theux
    // 7.6-7.9 km), where every open verge drew rank. The road look's `verges` set a stretch by hand.
    let sward = {
        let barrier_cells = crate::grass::cells(
            input
                .barriers
                .into_iter()
                .flatten()
                .filter(|w| w.kind != osm::Barrier::Fence)
                .flat_map(|w| w.line.iter().copied()),
            2.,
        );
        // Shrubs a 2 m cell: a row of them (two or more about the point) is a hedge or scrub; one bush beside a crop or a
        // pasture is not (Theux 7.2-7.3 km right).
        // (the understorey's `fill` shrubs apart: a wood's floor, not a scrub row, `sward::Around`)
        let mut shrubs = HashMap::<(i64, i64), [usize; 2]>::new();
        for t in input.trees.into_iter().flat_map(|(t, _)| t.iter().filter(|t| t.kind == crate::trees::Kind::Shrub)) {
            shrubs.entry(((t.e / 2.).floor() as i64, (t.n / 2.).floor() as i64)).or_default()[usize::from(t.fill)] += 1;
        }
        // The shrubs about a point: [rows of no understorey, all].
        let shrub_rows = |e: f64, n: f64| {
            let (x, y) = ((e / 2.).floor() as i64, (n / 2.).floor() as i64);
            let [own, fill] = (x - 1..=x + 1)
                .flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j)))
                .filter_map(|c| shrubs.get(&c))
                .fold([0, 0], |a, c| [a[0] + c[0], a[1] + c[1]]);
            [own >= SHRUB_ROW, own + fill >= SHRUB_ROW]
        };
        let built = crate::grass::cells(footprints_of(input).iter().flatten().copied(), 8.);
        // (the side's own crowns: a wood across the road does not make a pasture's verge the woods')
        let wooded = |e: f64, n: f64| crowns.as_ref().is_some_and(|c| c.coverage(e, n, litter_reach) > 0.5);
        // The share of the side's first 8 m under the woods' crowns (the discs, not grown).
        let covered = |e: f64, n: f64| crowns.as_ref().is_some_and(|c| c.coverage(e, n, 0.) > 0.5);
        let default = |_: usize, at: &dyn Fn(f64) -> [f64; 2]| {
            let [e, n] = at(1.5);
            let [scrub_row, shrub_row] = shrub_rows(e, n);
            let barrier = crate::grass::near(&barrier_cells, 2., [e, n], 1);
            let built = crate::grass::near(&built, 8., [e, n], 1);
            let crown_share = crate::sward::crown_share(at, &covered, crate::sward::REACH);
            let verge_share = crate::sward::crown_share(at, &covered, crate::sward::VERGE_CROWNS);
            crate::sward::Around {
                barrier,
                scrub_row,
                shrub_row,
                built,
                crown_share,
                verge_share,
                wooded: wooded(e, n),
            }
        };
        let stretches: Vec<crate::sward::Stretch> = look.map_or_else(Vec::new, |(l, _)| {
            let stretch = |v: &look::Verge| crate::sward::Stretch {
                from: to_arc(v.from),
                to: to_arc(v.to),
                sides: v.sides,
                kind: v.kind,
                height: v.height,
            };
            l.verges.iter().map(stretch).collect()
        });
        let stations = verge::stations(&road_line, &shift_line);
        // The fences the build draws (surveyed, OSM and hand): the verge runs uncut to them, the field beyond is its own
        // (Chevron 5.6-6.45 km: tall straw grass between the asphalt and the pasture fence, short pasture behind it).
        let fences = crate::grass::cells(
            barrier_ways
                .iter()
                .filter(|w| w.kind == osm::Barrier::Fence)
                .map(|w| w.line.as_slice())
                .chain(fence_lines.iter().map(|(_, l)| l.as_slice()))
                .chain(input.edits.into_iter().flat_map(|a| a.edits.fences.iter().map(|f| f.line.as_slice())))
                .flat_map(|l| barriers::stations(l, crate::sward::FENCE_STEP)),
            crate::sward::FENCE_STEP,
        );
        let fence = |e: f64, n: f64| crate::grass::near(&fences, crate::sward::FENCE_STEP, [e, n], 1);
        // What a rank side's band grows up: a hedge, wall or rail's line, or the crown of a shrub that is no understorey.
        let lines = crate::grass::cells(
            input
                .barriers
                .into_iter()
                .flatten()
                .filter(|w| w.kind != osm::Barrier::Fence)
                .flat_map(|w| barriers::stations(&w.line, crate::sward::FENCE_STEP)),
            crate::sward::FENCE_STEP,
        );
        let mut scrub = HashMap::<(i64, i64), Vec<[f64; 3]>>::new();
        for t in input
            .trees
            .into_iter()
            .flat_map(|(t, _)| t.iter().filter(|t| t.kind == crate::trees::Kind::Shrub && !t.fill))
        {
            scrub.entry(((t.e / 2.).floor() as i64, (t.n / 2.).floor() as i64)).or_default().push([
                t.e,
                t.n,
                t.crown_radius,
            ]);
        }
        let rank = |e: f64, n: f64| {
            crate::grass::near(&lines, crate::sward::FENCE_STEP, [e, n], 1) || {
                let (x, y) = ((e / 2.).floor() as i64, (n / 2.).floor() as i64);
                (x - 1..=x + 1)
                    .flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j)))
                    .filter_map(|c| scrub.get(&c))
                    .flatten()
                    .any(|s| (s[0] - e).hypot(s[1] - n) <= s[2])
            }
        };
        let map = crate::sward::Map::new(&stations, verge::STEP, &stretches, &default, &fence, &rank);
        let ([none, mown, grazed, left, rank], floor) = map.tally(&stations);
        control.say(&format!(
            "sward: station sides none {none}, mown {mown}, grazed {grazed}, verge {left} (forest floor {floor}), rank {rank}; \
             {} hand stretches",
            stretches.len()
        ));
        map
    };
    // A hand lawn or pasture patch names its ground: the land class it set (`Map::zones` below) shows as it is, without
    // the woods' litter and grass or the verge's look over it. With their bounds: every near triangle asks.
    let hand_grass: Vec<([f64; 4], &rbr_stage_edits::Patch)> = input.edits.map_or_else(Vec::new, |a| {
        let grass = a.edits.patches.iter().filter(|p| p.polygon.len() >= 3 && !p.ground.loose());
        grass.map(|p| (crate::trees::bounds(&p.polygon), p)).collect()
    });
    let on_hand_grass = |p: [f64; 3]| {
        hand_grass
            .iter()
            .any(|(b, q)| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3] && q.contains(p[0], p[1]))
    };
    let face_ground = input.bare.unwrap_or(input.ground);
    let class_corners = |t: &Triangle, map: &landclass::Map| {
        let at = |k: usize| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.;
        let rock = in_rock.and_then(|r| r.at(at(0), at(1))).map_or(0., |(_, w)| f64::from(w));
        // A steep face takes the woods' floor further from the crowns ([`bank::on_face`]). A face is steep over
        // [`bank::FACE_SPAN`] m down its fall line, not in one triangle: the rise under a garden hedge and a drive's edge
        // have single triangles of 20 degrees and more, which drew as dark teeth of the woods' floor in the lawn and of
        // soil in the gravel (Theux route 6905-6925 m right).
        let steep = {
            let [a, b, c] = t.pos;
            let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let up = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let (run, own) = (up[0].hypot(up[1]), up[0].hypot(up[1]).atan2(up[2].abs()).to_degrees());
            let half = bank::FACE_SPAN / 2.;
            let end = |way: f64| face_ground(at(0) + way * half * up[0] / run, at(1) + way * half * up[1] / run);
            let wide = match (end(-1.), end(1.)) {
                (Some(low), Some(high)) if run > 0. => ((high - low).abs() / bank::FACE_SPAN).atan().to_degrees(),
                _ => own,
            };
            own.min(wide) + bank::CLASS_LEAD
        };
        let litter = t.pos.map(|p| match &crowns {
            Some(c) if detail.as_ref().is_some_and(|d| d.has_litter()) => {
                let near = c.coverage(p[0], p[1], litter_reach);
                let wide = if steep > bank::FACE.0 { c.coverage(p[0], p[1], bank::FACE_GROW) } else { 0. };
                f64::from(bank::on_face(near, wide, steep))
            }
            _ => 0.,
        });
        // The open classes crisp near the road, the blurred grid past it (see `CLASS_NEAR`): far parcels blend over
        // a wide band instead of flipping at their borders. Crisp within `CLASS_NEAR`.0, so the roadside is untouched.
        let open: [[f32; landclass::OPEN]; 3] = t.pos.map(|p| {
            let f = ramp(along.clearance(p[0], p[1]).unwrap_or(f64::MAX), CLASS_NEAR.0, CLASS_NEAR.1) as f32;
            let (crisp, soft) = (map.shares(p[0], p[1]), map.soft_open(p[0], p[1]));
            std::array::from_fn(|c| crisp[c] * (1. - f) + soft[c] * f)
        });
        let open = landclass::level_yards(open, steep - bank::CLASS_LEAD);
        // The litter reaches the road in patches and leaves grass between them (`VERGE_JITTER` m either way, 2.2 m patches);
        // on the forest floor it comes in past the short grass strip (`sward::FLOOR_STRIP`), its patches to the asphalt.
        // Where a floor ends along the road the two blend by its share (`sward::Map::floor`).
        let verge = t.pos.map(|p| {
            if on_lane(p[0], p[1]) {
                return 1.;
            }
            let edge = along.clearance(p[0], p[1]).unwrap_or(f64::MAX);
            let (strip, share) = sward.floor(p[0], p[1]).unwrap_or_default();
            let look = verge_look.then(|| VERGE_JITTER * (2. * patches(78, p) - 1.));
            mix(share, || verge_litter(edge, Some(strip), look), || verge_litter(edge, None, look))
        });
        // With the verge look a wooded verge is leaf litter to the edge on the patches ([`woods_verge_patch`]), the same
        // patches where the GPU sward gives way below. Past the roadside the litter fades out (see `CLASS_NEAR`), but
        // only where the crown cover is low: closed woods keep their floor at any distance, and the roadside keeps its
        // litter everywhere. `fade` is the cover fade's weight. A hand stretch's kind owns its ground (`Side::owns_ground`). The forest floor is whole wherever the crowns' litter
        // reaches (as a bare side's below): at the crowns' partial cover a lawn showed through it (Theux s2150 right).
        let litter: [f64; 3] = std::array::from_fn(|k| {
            let side = sward.side(t.pos[k][0], t.pos[k][1]);
            // (up to a cut's face: a stretch is the verge at its foot, the face above it under the crowns is the woods'
            // floor; a grazed strip at the foot of the rock cut drew the whole face as grass, Chevron route 11.56-11.75 km left)
            if side.is_some_and(crate::sward::Side::owns_ground) {
                return litter[k] * f64::from(bank::face_share(steep));
            }
            let (strip, share) = sward.floor(t.pos[k][0], t.pos[k][1]).unwrap_or_default();
            let patch_of = |floor| if verge_look && litter_patches(floor) { woods_verge_patch(t.pos[k]) } else { 0. };
            let patch = mix(share, || patch_of(Some(strip)), || patch_of(None));
            let far = ramp(along.clearance(t.pos[k][0], t.pos[k][1]).unwrap_or(f64::MAX), CLASS_NEAR.0, CLASS_NEAR.1);
            // A garden's trees stand on its lawn at the roadside too (the lawn class is OSM's residential ground): the
            // woods' floor under them drew a village's gardens brown (Theux route 4870 m from above, beside the aerial
            // photo's lawns).
            let far = far.max(f64::from(open[k][landclass::Class::Lawn as usize]));
            let fade =
                1. - ramp(f64::from(cover_grid.as_ref().map_or(0., |g| g.at(t.pos[k][0], t.pos[k][1]))), 0.3, 0.6);
            let base = if litter[k] > 0. { mix(share, || 1., || litter[k]) } else { litter[k] };
            base * verge[k].max(patch) * (1. - far * fade)
        });
        // Only beside the road: the far hillsides keep the meadow (and the picture's own colour).
        let wood_grass = t.pos.map(|p| match &crowns {
            Some(c) if detail.as_ref().is_some_and(|d| d.has_litter()) => woods_beside_road(c, &along, p[0], p[1]),
            _ => 0.,
        });
        // The roadside verge: olive-straw patches beside the paved edge instead of the meadow's lime (see `VERGE_BAND`).
        let verge_band = t.pos.map(|p| {
            let edge = along.clearance(p[0], p[1]).unwrap_or(f64::MAX);
            if !verge_look || !sward.side(p[0], p[1]).is_some_and(|s| !s.kind.short()) {
                return 0.;
            }
            let share = sward.floor(p[0], p[1]).map_or(0., |f| f.1);
            mix(share, || 0., || (1. - ramp(edge, VERGE_BAND.0, VERGE_BAND.1)) * ramp(patches(77, p), 0.2, 0.55))
        });
        let bank = detail.as_ref().is_some_and(|d| d.has_bank());
        let hand = t.pos.map(on_hand_grass);
        // A bare roadside (sward `none`) has no grass on the ground either: the woods' litter under and beside the
        // crowns, else the soil of a dirt edge (the plough class, as a hand soil patch). The meadow's grass there read
        // as a flat bright-green strip under the woods (Chevron 11.69-11.85 km left).
        let bare = std::array::from_fn::<_, 3, _>(|k| {
            !hand[k] && sward.at(t.pos[k][0], t.pos[k][1]) == Some(crate::sward::Kind::None)
        });
        let woods = std::array::from_fn::<_, 3, _>(|k| {
            let crowned = crowns.as_ref().is_some_and(|c| c.coverage(t.pos[k][0], t.pos[k][1], litter_reach) > 0.);
            detail.as_ref().is_some_and(|d| d.has_litter()) && (crowned || wood_grass[k] > 0.)
        });
        let litter: [f64; 3] = std::array::from_fn(|k| if bare[k] && woods[k] { 1. } else { litter[k] });
        // The soil along the paved edge ([`verge::soil_reach`]) under whatever grows beside it: the
        // plough class's share, whole at the edge, broken by clumps of the side's own ground.
        // (a wide triangle, as on a junction's levelled ground, would draw the band as a slab of soil)
        let wide = (0..3).any(|k| {
            let (p, q) = (t.pos[k], t.pos[(k + 1) % 3]);
            (p[0] - q[0]).hypot(p[1] - q[1]) > EDGE_SOIL_SPAN
        });
        let edge_soil: [f64; 3] = std::array::from_fn(|k| {
            let p = t.pos[k];
            let mown = sward.at(p[0], p[1]) == Some(crate::sward::Kind::Mown);
            if hand[k] || wide || on_lane(p[0], p[1]) {
                return 0.;
            }
            // (not across a gutter or a mouth, as the verge; a side road's edge as the stage road's)
            let arc = |p: [f64; 3]| rbr_btb_writer::road::project(&road_line, [p[0], p[1], 0.]).0;
            let stage = along
                .clearance(p[0], p[1])
                .filter(|&c| c <= 2.5 && verge::painted(&verge_stations, arc(p), [p[0], p[1]]));
            let edge = stage.into_iter().chain(side_edges.clearance([p[0], p[1]])).fold(f64::MAX, f64::min);
            if edge > 2.5 {
                return 0.;
            }
            // Under crowns the band is wide throughout (a lane in a wood has mud along both edges: Street View, Theux
            // route 2025 m; the woods' grass at the edge drew as lime blots on the litter), beside a mown side narrow.
            // A wood is closed cover ([`litter::CoverGrid`]): under a garden's tree or beside a hedge the band is the
            // open's (a brown stripe a metre wide ran along both edges through a village, Theux route 4880 m).
            let wood = woods[k] && cover_grid.as_ref().is_some_and(|g| g.at(p[0], p[1]) >= EDGE_SOIL_COVER);
            let reach = match (wood, mown) {
                (true, _) => EDGE_SOIL_WOODS,
                (_, true) => 0.6 * EDGE_SOIL * verge::soil_reach(p[0], p[1]),
                _ => EDGE_SOIL * verge::soil_reach(p[0], p[1]),
            };
            let clumps = if wood { 0.4 } else { 0.8 };
            (1. - ramp(edge, 0.1, reach.max(0.2))) * (1. - clumps * ramp(patches(81, p), 0.5, 0.7))
        });
        // A yard that reaches the road (`landclass::Map::settle`) has no soil band and no verge on it.
        let yard: [f64; 3] = std::array::from_fn(|k| f64::from(open[k][landclass::Class::Yard as usize]));
        let edge_soil: [f64; 3] = std::array::from_fn(|k| edge_soil[k] * (1. - yard[k]));
        let wood_grass =
            std::array::from_fn(|k| if bare[k] { 0. } else { wood_grass[k] * (1. - edge_soil[k]) * (1. - yard[k]) });
        let verge_band = std::array::from_fn(|k| verge_band[k] * (1. - edge_soil[k]) * (1. - yard[k]));
        let open = std::array::from_fn(|k| {
            let mut soil = [0f32; landclass::OPEN];
            soil[landclass::Class::Plough as usize] = 1.;
            if bare[k] && !woods[k] {
                soil
            } else {
                let s = edge_soil[k] as f32;
                std::array::from_fn(|c| open[k][c] * (1. - s) + soil[c] * s)
            }
        });
        let off = |v: [f64; 3]| std::array::from_fn(|k| if hand[k] { 0. } else { v[k] });
        // (nor the woods' floor: a drive under the trees beside it drew as leaf litter)
        let litter: [f64; 3] = std::array::from_fn(|k| litter[k] * (1. - yard[k]));
        let (litter, wood_grass, verge_band) = (off(litter), off(wood_grass), off(verge_band));
        detail::class_corners(t, detail_origin, rock, litter, open, wood_grass, verge_band, bank, Some(&along))
    };
    if let (Some(strip), Some((image, _))) = (&class_strip, input.ground_image) {
        use rayon::prelude::*;
        let size = rings(options.near_per_pixel)[0].0;
        let (side, margin) = image_rect(0, options.near_per_pixel);
        let pixels = (side / rings(options.near_per_pixel)[0].1) as u32;
        let mut cells = std::collections::BTreeSet::new();
        for (material, ring, triangles) in drawn.iter().map(|(m, r, it)| (*m, *r, it.clone())) {
            if material == 1 && ring == 0 {
                for t in triangles {
                    let cell = |k: usize| {
                        (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - aligned[k]) / size).floor() as i64
                    };
                    cells.insert((cell(0), cell(1)));
                }
            }
        }
        let mut map = landclass::Map::new();
        let cells: Vec<(i64, i64)> = cells.into_iter().collect();
        let corner = |cell: &(i64, i64)| [cell.0 as f64 * size - margin, cell.1 as f64 * size - margin];
        // The tiles' pictures are read on every thread, a chunk at a time, and added in order.
        for chunk in cells.chunks(64) {
            let pictures: Vec<_> = chunk.par_iter().map(|cell| image(corner(cell), side, pixels)).collect();
            for (cell, picture) in chunk.iter().zip(pictures) {
                if let Some((w, _, rgba)) = picture {
                    map.add(*cell, &rgba, w, corner(cell), side, &|x, y| strip.level(x, y) >= 1);
                }
            }
        }
        control.say(&format!("ground: {} class tiles read", cells.len()));
        if let Some(land) = input.landuse {
            map.zones(land.rings());
        }
        // The tracks, drives and yards are their ground in the picture too: bare soil under a dirt track, a yard under
        // gravel (with the surface id alone the painted meadow showed flat where the grass keeps off them).
        if let Some(yards) = input.yards {
            let zones = yards.zones();
            map.zones(zones.iter().map(|(ring, zone)| (ring.as_slice(), *zone)));
        }
        // The hand ground patches name their ground: gravel is a yard, dirt bare soil, lawn and pasture grass.
        if let Some(a) = input.edits {
            let rings: Vec<(&[[f64; 2]], u8)> = a
                .edits
                .patches
                .iter()
                .filter(|p| p.polygon.len() >= 3)
                .map(|p| {
                    let zone = match p.ground {
                        rbr_stage_edits::Ground::Gravel => 4,
                        rbr_stage_edits::Ground::Dirt => 5,
                        rbr_stage_edits::Ground::Lawn => 1,
                        rbr_stage_edits::Ground::Pasture => 2,
                    };
                    (p.polygon.as_slice(), zone)
                })
                .collect();
            map.zones(rings.into_iter());
        }
        map.housing(dwellings_of(input), footprints_of(input));
        map.settle(&|x, y| strip.level(x, y));
        control.say(&format!("ground: {} drives read off the picture, {} m2", map.drives.0, map.drives.1));
        map.soften();
        if let Ok(dir) = std::env::var("RBR_CLASS_DUMP") {
            for cell in &cells {
                if let Some(rgb) = map.picture(*cell) {
                    let _ = std::fs::write(format!("{dir}/class_{}_{}.rgb", cell.0, cell.1), rgb);
                }
            }
        }
        control.say("ground: classes settled");
        // Each triangle's shares are its own: on every thread, once, for the tiles' photos here and their meshes below.
        let near: Vec<&Triangle> =
            drawn.iter().filter(|(m, r, _)| (*m, *r) == (1, 0)).flat_map(|(_, _, it)| it.clone()).collect();
        class_shares = near.par_iter().map(|t| class_corners(t, &map)).collect();
        // Each tile's four photos from the sum of its corners' shares.
        let mut tallies = HashMap::<(i64, i64), [f32; detail::POOL]>::new();
        for (t, c) in near.iter().zip(&class_shares) {
            let cell = |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - aligned[k]) / size).floor() as i64;
            let tally = tallies.entry((cell(0), cell(1))).or_insert([0.; detail::POOL]);
            for corner in &c.shares {
                for (v, s) in tally.iter_mut().zip(corner) {
                    *v += s;
                }
            }
        }
        class_slots = tallies.into_iter().map(|(cell, tally)| (cell, detail::slots(&tally))).collect();
        classes = Some(map);
        control.say(&format!("ground: {} triangles' classes", class_shares.len()));
    }
    let mut shares = class_shares.iter();
    for (material, ring, triangles) in drawn {
        let size = rings(options.near_per_pixel)[ring].0;
        for t in triangles {
            let cell = |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - aligned[k]) / size).floor() as i64;
            let cell = (cell(0), cell(1));
            let mut t = *t;
            let mut corners = None;
            let share = if (material, ring) == (1, 0) { shares.next() } else { None };
            if material == 1 && ring == 0 && detail.is_some() {
                corners = Some(match (share, class_slots.get(&cell)) {
                    (Some(c), Some(slots)) => {
                        Corners { uv: c.uv, weights: c.shares.map(|s| detail::class_weights(&s, *slots)) }
                    }
                    _ => {
                        let at = |k: usize| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.;
                        let rock = input.rock.and_then(|r| r.at(at(0), at(1))).map_or(0., |(_, w)| f64::from(w));
                        let litter = if detail.as_ref().is_some_and(|d| d.has_litter()) {
                            // As in `class_corners`: litter fades past the roadside except in closed woods.
                            let far =
                                ramp(along.clearance(at(0), at(1)).unwrap_or(f64::MAX), CLASS_NEAR.0, CLASS_NEAR.1);
                            let cover = cover_grid.as_ref().map_or(0., |g| g.at(at(0), at(1)));
                            let fade = 1. - ramp(f64::from(cover), 0.3, 0.6);
                            crowns.as_ref().map_or(0., |c| f64::from(c.coverage(at(0), at(1), bank::GROW)))
                                * (1. - far * fade)
                        } else {
                            0.
                        };
                        detail::corners(&t, detail_origin, rock, litter, Some(&along))
                    }
                });
            }
            // A bridge deck's stone tiles over its own faces' metres.
            if material == 2 && input.ground_detail.is_some() {
                corners = Some(Corners { uv: t.uv.map(|uv| uv.map(|v| v * UV_PERIOD as f32)), weights: [[0; 3]; 3] });
            }
            if material == 1 && input.ground_image.is_some() {
                // Planar over the tile's picture, row 0 north.
                let (side, margin) = image_rect(ring, options.near_per_pixel);
                let (e0, n1) = (cell.0 as f64 * size - margin, (cell.1 + 1) as f64 * size + margin);
                t.uv = t.pos.map(|p| [((p[0] - e0) / side) as f32, ((n1 - p[1]) / side) as f32]);
            }
            tiles
                .entry((ring, material, cell))
                .or_insert_with(|| {
                    if corners.is_some() {
                        Builder::shaded(DETAIL_PERIOD as f32)
                    } else {
                        Builder::default()
                    }
                })
                .add(&t, corners.as_ref(), origin, true);
        }
    }
    let mut drawn_triangles = 0;
    let mut road_tint = None;
    let colours = [ROAD_COLOUR, GROUND_COLOUR, DECK_COLOUR];
    let mut deck_layers = None;
    for (m, colour) in colours.into_iter().enumerate().take(if deck_drawn.is_empty() { 2 } else { 3 }) {
        let (file, transparent) = match (m, input.road_texture) {
            (0, Some(dir)) => {
                let seen = look
                    .and_then(|(l, _)| l.albedo)
                    .or_else(|| {
                        input.ground_image.and_then(|(image, _)| road_colour(&line, image, options.near_per_pixel))
                    })
                    .unwrap_or([ROAD_COLOUR[0], ROAD_COLOUR[1], ROAD_COLOUR[2]]);
                let tint = look.map_or([1.; 3], |l| l.0.tint);
                let target = [0, 1, 2].map(|k| seen[k] * road::DAMP * ROAD_GAIN * tint[k]);
                let grey = 0.2126 * target[0] + 0.7152 * target[1] + 0.0722 * target[2];
                let target = target.map(|v| grey + (v - grey) * ROAD_KEEP);
                control.say(&format!("road colour in the imagery {seen:.3?}, x{} damp: {target:.3?}", road::DAMP));
                road_tint = Some(target);
                match look {
                    Some((l, _)) => {
                        let tune = road::Tune {
                            tracks: l.surface.tracks,
                            leaves: l.surface.leaves,
                            grain: l.surface.grain,
                            contrast: l.surface.contrast,
                            wear: l.surface.wear,
                            variant: 0,
                            store: 1.,
                            crown: 0.,
                            repairs: true,
                        };
                        (
                            road::texture_long_tuned(dir, target, look::Look::values((0, 0)).1 as f32, edged, &tune)?,
                            true,
                        )
                    }
                    None => (road::texture(dir, target, edged)?, true),
                }
            }
            _ => (textures::flat(colour), false),
        };
        let texture = bank.put(file, "dds")?;
        let name = format!("tm\\{m}");
        if m == 2 {
            if let Some(pack) = input.photo_pack() {
                let houses = pack.houses();
                deck_layers = Some(detail::surfaces_at(&mut bank, &texture, &houses)?);
            }
        }
        let extras = materials::Extras { layers: deck_layers.take(), ..Default::default() };
        materials::section_with(&mut sections, &name, &texture, transparent, &extras);
        names.push(name);
    }
    // The look's materials: the road's variants (a light gain over one of two leaf levels' textures) and the paint.
    let mut extra_names = HashMap::<usize, String>::new();
    if let (Some((l, route_from)), Some(dir), Some(target)) = (look, input.road_texture, road_tint) {
        let tune = road::Tune {
            tracks: l.surface.tracks,
            leaves: l.surface.leaves,
            grain: l.surface.grain,
            contrast: l.surface.contrast,
            wear: l.surface.wear,
            variant: 0,
            store: 1.,
            crown: 0.,
            repairs: true,
        };
        // With wear the road's diffuse is stored `STORE` times brighter (DXT's 5:6:5 grid is coarse against a dark
        // grey's hue) and the material's light takes it back.
        let stored = if l.surface.wear > 0. { road::STORE } else { 1. };
        // The normal maps (one per wear variant) and the dry sheen, both absent by default.
        let mut normals = HashMap::<usize, Option<String>>::new();
        let sheen = l.finish.sheen.map(|s| s as f32);
        let mut by_level = HashMap::<usize, String>::new();
        // The long textures and the normal maps are made first, side by side: each is a pure function of its inputs and
        // seconds of work where the memo has none (a new tint or condition; every one after a change to the wear). The
        // bank then takes them in the keys' order, as before.
        let (mut long, mut normal_maps) = {
            use rayon::prelude::*;
            let mut seen = HashSet::new();
            let levels: Vec<(i32, usize)> = variants.keys().copied().filter(|key| seen.insert(key.1)).collect();
            let mut seen = HashSet::new();
            let wears: Vec<usize> =
                variants.keys().map(|key| look::Look::wear_variant(*key)).filter(|w| seen.insert(*w)).collect();
            // An unpaved lane's stones are the surf pack's gravel photo's (the asphalt photo without one).
            let gravel = input.photo_pack().and_then(|pack| pack.gravel_photo());
            let long: HashMap<usize, Result<Vec<u8>, String>> = levels
                .par_iter()
                .map(|key| {
                    let (_, litter) = look::Look::values(*key);
                    let tune = road::Tune {
                        variant: look::Look::wear_variant(*key),
                        store: f64::from(stored),
                        crown: look::Look::crown_of(*key),
                        ..tune
                    };
                    let tint = std::array::from_fn(|c| target[c] * stored * l.tint_of(*key)[c]);
                    let photo = gravel.as_deref().filter(|_| tune.variant == crate::roadwear::UNPAVED).unwrap_or(dir);
                    (key.1, road::texture_long_tuned(photo, tint, litter as f32, edged, &tune))
                })
                .collect();
            let made = |w: &usize| (*w, road::normal_texture(l.finish.normal, l.surface.wear, *w));
            let maps: HashMap<usize, Vec<u8>> =
                if l.finish.normal > 0. { wears.par_iter().map(made).collect() } else { HashMap::new() };
            (long, maps)
        };
        for (k, key) in variants.keys().enumerate() {
            let (gain, _) = look::Look::values(*key);
            let wear = look::Look::wear_variant(*key);
            if let std::collections::hash_map::Entry::Vacant(slot) = by_level.entry(key.1) {
                slot.insert(bank.put(long.remove(&key.1).expect("made above")?, "dds")?);
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = normals.entry(wear) {
                slot.insert(match normal_maps.remove(&wear) {
                    Some(map) => Some(bank.put(map, "dds")?),
                    None => None,
                });
            }
            let normal_tex = normals[&wear].clone();
            let name = format!("tm\\r{k}");
            let light = materials::Extras {
                light: Some([gain as f32 / stored.powf(road::STORE_GAMMA); 2]),
                normal: normal_tex.clone(),
                sheen,
                ..Default::default()
            };
            materials::section_with(&mut sections, &name, &by_level[&key.1], true, &light);
            names.push(name.clone());
            extra_names.insert(ROAD_VARIANT + k, name);
        }
        // The shoulder strips: one texture per leaf level, the light gain of the road beside them.
        control.say("textures: road variants and normal maps done");
        // The junctions' paved ground: its road's material, plain (no wheel tracks, repairs or cracks, no normal map).
        // It folds the texture's middle fifth there and back (`sideroads::ACROSS`), and every repair, pothole and wheel
        // path's edge there stood as rows of mirrored ovals over the junction (Theux route 1850-1858 m).
        let mut plain = {
            use rayon::prelude::*;
            let mut seen = HashSet::new();
            let levels: Vec<(i32, usize)> = pads.keys().copied().filter(|key| seen.insert(key.1)).collect();
            let gravel = input.photo_pack().and_then(|pack| pack.gravel_photo());
            levels
                .par_iter()
                .map(|key| {
                    let (_, litter) = look::Look::values(*key);
                    let variant = look::Look::wear_variant(*key);
                    let tune = road::Tune { variant, store: f64::from(stored), tracks: 0., repairs: false, ..tune };
                    let tint = std::array::from_fn(|c| target[c] * stored * l.tint_of(*key)[c]);
                    let photo = gravel.as_deref().filter(|_| variant == crate::roadwear::UNPAVED).unwrap_or(dir);
                    (key.1, road::texture_long_tuned(photo, tint, litter as f32, edged, &tune))
                })
                .collect::<HashMap<usize, Result<Vec<u8>, String>>>()
        };
        let mut plain_level = HashMap::<usize, String>::new();
        for (k, key) in pads.keys().enumerate() {
            let (gain, _) = look::Look::values(*key);
            if let std::collections::hash_map::Entry::Vacant(slot) = plain_level.entry(key.1) {
                slot.insert(bank.put(plain.remove(&key.1).expect("made above")?, "dds")?);
            }
            let name = format!("tm\\p{k}");
            let light = materials::Extras {
                light: Some([gain as f32 / stored.powf(road::STORE_GAMMA); 2]),
                sheen,
                ..Default::default()
            };
            materials::section_with(&mut sections, &name, &plain_level[&key.1], true, &light);
            names.push(name.clone());
            extra_names.insert(PAD_VARIANT + k, name);
        }
        let mut shoulder_tex = HashMap::<usize, String>::new();
        for (k, key) in shoulders.keys().enumerate() {
            let (gain, litter) = look::Look::values(*key);
            if let std::collections::hash_map::Entry::Vacant(slot) = shoulder_tex.entry(key.1) {
                slot.insert(bank.put(road::shoulder_texture(litter as f32, f64::from(stored)), "dds")?);
            }
            let name = format!("tm\\h{k}");
            let light = materials::Extras {
                light: Some([gain as f32 / stored.powf(road::STORE_GAMMA); 2]),
                ..Default::default()
            };
            materials::section_with(&mut sections, &name, &shoulder_tex[&key.1], true, &light);
            names.push(name.clone());
            extra_names.insert(SHOULDER_VARIANT + k, name);
        }
        control.say("textures: shoulder strips done");
        if !marks.is_empty() {
            let texture = bank.put(road::paint(l.finish.paint_fresh), "dds")?;
            let light = materials::Extras { light: l.finish.paint.map(|g| [g as f32; 2]), ..Default::default() };
            materials::section_with(&mut sections, "tm\\paint", &texture, true, &light);
            names.push("tm\\paint".to_owned());
            extra_names.insert(ROAD_PAINT, "tm\\paint".to_owned());
        }
        // The dirt aprons (one baked fan per mouth) and the damp patches (one texture per strength level).
        // With --mud-detail the mud aprons are layered from the photos; gravel and leaves keep the procedural
        // texture, and without the flag every apron does (byte for byte).
        let mud_detail = input.mud_detail.map(crate::muddetail::MudDetail::load).transpose()?;
        if let Some(dir) = input.mud_detail {
            control.say(&format!("road dirt: photo layers from {}", dir.display()));
        }
        let mouth_strength = l.mouths;
        for (k, (mouth, _)) in aprons.iter().enumerate() {
            let seed = (mouth.arc * 2.).round() as u64 * 7919 + k as u64 * 131;
            let texture = match mouth.cover {
                Some((kind, strength)) => match (&mud_detail, kind) {
                    (Some(detail), crate::look::DirtKind::Mud) => {
                        bank.put(detail.hand(mouth.side, strength, mouth.arc), "dds")?
                    }
                    _ => bank.put(crate::roaddirt::texture(kind, mouth.side, strength, seed % 3), "dds")?,
                },
                None => match (&mud_detail, mouth.gravel) {
                    (Some(detail), false) => bank.put(detail.mouth(mouth.side, mouth_strength, mouth.arc), "dds")?,
                    _ => bank.put(road::dirt_texture(mouth.gravel, mouth.side, mouth_strength, seed), "dds")?,
                },
            };
            let route = mouth.arc + route_from - input.start + from;
            let name = format!("tm\\d{k}");
            let gain = look::Look::values(l.variant(route)).0 as f32;
            let light = materials::Extras { light: Some([gain; 2]), ..Default::default() };
            materials::section_with(&mut sections, &name, &texture, true, &light);
            names.push(name.clone());
            extra_names.insert(DIRT_VARIANT + k, name);
        }
        control.say("textures: dirt aprons done");
        let mut damp_tex = HashMap::<usize, String>::new();
        for (k, ((level, gain), _)) in damp_groups.iter().enumerate() {
            if let std::collections::hash_map::Entry::Vacant(slot) = damp_tex.entry(*level) {
                slot.insert(bank.put(road::damp_texture(*level), "dds")?);
            }
            let name = format!("tm\\w{k}");
            let light = materials::Extras { light: Some([*gain as f32; 2]), ..Default::default() };
            materials::section_with(&mut sections, &name, &damp_tex[level], true, &light);
            names.push(name.clone());
            extra_names.insert(DAMP_VARIANT + k, name);
        }
    }
    control.say("textures: road looks done");
    if let (Some(pack), false) = (input.photo_pack(), track_ruts.is_empty() && track_gravel.is_empty()) {
        let (ruts, gravel) = match pack.surf_ground {
            Some(_) => {
                crate::tracks::textures_in(&pack.grass_photo(), &pack.rock_photo(), pack.gravel_photo().as_deref())?
            }
            None => crate::tracks::textures(pack.ground)?,
        };
        for (id, name, file) in [(TRACK_RUTS, "tm\\ruts", ruts), (TRACK_GRAVEL, "tm\\gravel", gravel)] {
            let texture = bank.put(file, "dds")?;
            materials::section_with(&mut sections, name, &texture, true, &materials::Extras::default());
            names.push(name.to_owned());
            extra_names.insert(id, name.to_owned());
        }
    }
    if !gutter_variants.is_empty() {
        let base = road_tint.unwrap_or([ROAD_COLOUR[0], ROAD_COLOUR[1], ROAD_COLOUR[2]]);
        let luma = (0.2126 * base[0] + 0.7152 * base[1] + 0.0722 * base[2]) * CONCRETE;
        let texture = bank.put(crate::gutters::texture([luma, luma * 0.98, luma * 0.93]), "dds")?;
        for (k, gain) in gutter_variants.keys().enumerate() {
            let name = format!("tm\\g{k}");
            let light = materials::Extras {
                light: look.map(|_| [look::Look::values((*gain, 0)).0 as f32; 2]),
                ..Default::default()
            };
            materials::section_with(&mut sections, &name, &texture, false, &light);
            names.push(name.clone());
            extra_names.insert(GUTTER_VARIANT + k, name);
        }
    }
    control.say("textures: tracks and gutters done");
    let detail_names = match &detail {
        Some(d) => Some(d.put(&mut bank)?),
        None => None,
    };
    control.say("textures: ground detail layers done");
    let pool = match (input.ground_class, &detail_names, &classes) {
        (Some(dir), Some(names), Some(_)) => Some(detail::Pool::put(dir, names, &mut bank)?),
        _ => None,
    };
    control.say("textures: ground class pool done");
    let mut ground_images = 0;
    // The GPU grass's cover map (`--grass-fx`) over the near tiles, painted as their pictures are.
    let mut meadow = None;
    if input.grass_fx.is_some() && input.ground_image.is_some() {
        let size = rings(options.near_per_pixel)[0].0;
        let near = tiles.keys().filter(|(ring, material, _)| *ring == 0 && *material == 1);
        let bounds = near.fold(None, |b: Option<[i64; 4]>, (_, _, c)| {
            Some(b.map_or([c.0, c.1, c.0, c.1], |b| [b[0].min(c.0), b[1].min(c.1), b[2].max(c.0), b[3].max(c.1)]))
        });
        meadow = bounds.map(|b| {
            crate::meadow::Cover::new([
                b[0] as f64 * size,
                b[1] as f64 * size,
                (b[2] + 1) as f64 * size,
                (b[3] + 1) as f64 * size,
            ])
        });
        if let Some(meadow) = meadow.as_mut() {
            if input.ground_material.is_some() {
                meadow.close_sward();
            }
            meadow.block(&all_stations(&verge_stations), 0.3);
            meadow.block_faces(&stubs.drawn, 0.3);
            // Nor on a gutter's concrete (the sward stood over the strips in clumps, white blocks from the seat), but up to
            // its outer edge or a kerb's back: at 0.5 m about them a bare band beside the strip read as a kerb.
            for (_, faces) in &gutters.pieces {
                meadow.block_faces(faces, GUTTER_GRASS);
            }
            // Nor on a hand patch of gravel or dirt.
            meadow.block_faces(&cover[0], 0.3);
            meadow.block_faces(&cover[1], 0.3);
            // Nor where a crowd stands: the people trod it down (they stood knee-deep in it).
            for crowd in input.edits.map_or(&[][..], |a| &a.edits.props[..]) {
                if let Some(rect) = crate::rallyauto::trodden_box(crowd) {
                    meadow.block_where(rect, &|e, n| crate::rallyauto::trodden_by(crowd, [e, n]));
                }
            }
            // Rank grass along the hedges and walls, and under a fence's wire.
            let (fences, others): (Vec<_>, Vec<_>) = barrier_ways
                .iter()
                .filter(|w| w.kind != osm::Barrier::GuardRail)
                .partition(|w| w.kind == osm::Barrier::Fence);
            // The roadside's sward first: a mown or hand-grazed side's line takes no band (`rank_along`).
            meadow.sward_cells(sward.cells());
            // (the side kinds' measure of the woods: the crowns grown by the litter's reach, `sward::Around::wooded`)
            // A garden's trees are no wood: a lawn under them keeps its sward and a yard stays bare, neither grows the
            // woods' herbs (ferns stood on a gravel yard and a lawn under its trees, Theux route 4800 m).
            let garden = |e: f64, n: f64| {
                use landclass::Class::{Lawn, Yard};
                classes.as_ref().is_some_and(|m| matches!(m.class(e, n), Some(Lawn | Yard)))
            };
            meadow.shade_roadside(&|e, n| {
                crowns.as_ref().filter(|_| !garden(e, n)).map_or(0., |c| c.coverage(e, n, litter_reach))
            });
            meadow.rank_along(others.iter().map(|w| w.line.as_slice()), crate::meadow::MARGIN);
            meadow.rank_along(
                fences.iter().map(|w| w.line.as_slice()).chain(fence_lines.iter().map(|(_, l)| l.as_slice())),
                crate::meadow::WIRE_MARGIN,
            );
        }
    }
    control.say(&format!("ground pictures: {} tiles", tiles.len()));
    // The near tiles' pictures (the ortho graded, then painted with the classes, soil, crowns, banks, rock, verge and leaf fall) are
    // each a function of the tile alone: they are made in parallel, a chunk at a time, and taken in order below, where the meadow's
    // cover map and the texture bank are filled in the tiles' order.
    let near_per_pixel = options.near_per_pixel;
    type Picture = (u32, u32, Vec<u8>, Option<Vec<crate::meadow::Counted>>);
    // (only the fields the pictures need: `Input` as a whole is not `Sync`)
    let in_far_grade = input.far_grade;
    // With the ground's materials the grass takes the meadow material's colours: the far rings' pastures its mean
    // (`ortho::far_meadow`), the verge's cards and the meadow's tufts its range (`grass`, `meadow`).
    let meadow_greens = match (input.ground_material, input.ground_class) {
        (Some(_), Some(dir)) => Some(detail::material_samples(&dir.join("meadow"))?),
        _ => None,
    };
    let far_meadow: Option<[f32; 3]> = meadow_greens.as_deref().map(|samples| {
        let n = samples.len().max(1) as f32;
        [0, 1, 2].map(|k| samples.iter().map(|c| c[k]).sum::<f32>() / n)
    });
    let in_ground = input.ground;
    let in_ground_grade = input.ground_grade;
    let in_ground_image = input.ground_image;
    let in_rock = input.rock;
    // A yard that reaches the road (`landclass::Map::settle`) takes no verge either.
    let mut yard_open = verge_stations.clone();
    if let Some(m) = classes.as_ref() {
        network::open_yards(&mut yard_open, &|e, n| m.class(e, n) == Some(landclass::Class::Yard));
    }
    #[allow(clippy::type_complexity)]
    let painted_stations = all_stations(&yard_open);
    let prepare = |ring: usize,
                   material: usize,
                   cell: (i64, i64),
                   cover: Option<&crate::meadow::Cover>|
     -> Option<Picture> {
        let (1, Some((image, _))) = (material, in_ground_image) else { return None };
        let size = rings(options.near_per_pixel)[ring].0;
        let (side, margin) = image_rect(ring, options.near_per_pixel);
        let pixels = (side / rings(options.near_per_pixel)[ring].1) as u32;
        let corner = [cell.0 as f64 * size - margin, cell.1 as f64 * size - margin];
        let (w, h, mut rgba) = image(corner, side, pixels)?;
        let grade = if ring > 0 { in_far_grade.or(in_ground_grade) } else { in_ground_grade };
        if let Some(grade) = grade {
            grade(&mut rgba);
        }
        if let (true, Some(meadow)) = (ring > 0, far_meadow) {
            let per_pixel = rings(options.near_per_pixel)[ring].1;
            crate::ortho::far_meadow(&mut rgba, w, h, meadow, per_pixel);
        }
        let mut counted = None;
        if ring == 0 {
            if let Some(strip) = class_strip.as_ref().filter(|_| classes.is_some()) {
                // The picture keeps its broad colour (a low pass of 22 m over a coarser copy of the picture, so
                // the tile's edge does not clip it); the class photos and `soil` carry the detail.
                let pad = landclass::BROAD_PAD;
                let cside = side + 2. * pad;
                let ccorner = [corner[0] - pad, corner[1] - pad];
                let cpixels = (cside / landclass::BROAD_PIXEL) as u32;
                if let Some((cw, _, mut coarse)) = image(ccorner, cside, cpixels) {
                    if let Some(grade) = grade {
                        grade(&mut coarse);
                    }
                    landclass::broad(
                        &mut rgba,
                        w as usize,
                        corner,
                        side,
                        &coarse,
                        cw as usize,
                        ccorner,
                        cside,
                        &|e, n| strip.level(e, n),
                    );
                }
            }
            if let Some(map) = &classes {
                let per_pixel = side / f64::from(w);
                let (ww, hh) = (w as usize, rgba.len() / 4 / w as usize);
                let soil = soil::factors(ww, hh, corner, side, map, &|x, y| (in_ground)(x, y));
                let mut sharp = Vec::with_capacity(ww * hh);
                let mut feather = Vec::with_capacity(ww * hh);
                for (i, s) in soil.iter().enumerate() {
                    let e = corner[0] + ((i % ww) as f64 + 0.5) * per_pixel;
                    let n = corner[1] + side - ((i / ww) as f64 + 0.5) * per_pixel;
                    let t = map.tint(e, n);
                    sharp.push([t[0] * s[0].max(0.5), t[1] * s[1].max(0.5), t[2] * s[2].max(0.5)]);
                    feather.push(ramp(along.clearance(e, n).unwrap_or(f64::MAX), CLASS_NEAR.0, CLASS_NEAR.1) as f32);
                }
                let r = ((CLASS_FEATHER / 2. / per_pixel).round() as usize).max(1);
                let blurred: [Vec<f32>; 3] = [0, 1, 2]
                    .map(|k| crate::ortho::box_blur(&sharp.iter().map(|f| f[k]).collect::<Vec<_>>(), ww, hh, r));
                for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
                    for k in 0..3 {
                        let f = sharp[i][k] + (blurred[k][i] - sharp[i][k]) * feather[i];
                        p[k] = (f32::from(p[k]) * f).round().min(255.) as u8;
                    }
                }
            }
            if let Some(crowns) = &crowns {
                crowns.paint(&mut rgba, w, h, corner, side);
            }
            // The woods' weights with the crowns `grow` m wider, steep faces under them further out ([`bank::on_faces`]).
            let steep = bank::slopes(w, rgba.len() / 4, corner, side, in_ground);
            let wide = crowns.as_ref().and_then(|c| c.weights(w, h, corner, side, bank::FACE_GROW));
            let woods = |grow: f64| {
                let near = crowns.as_ref().and_then(|c| c.weights(w, h, corner, side, grow));
                bank::on_faces(near, wide.as_deref(), &steep)
            };
            let wood = woods(bank::GROW);
            bank::paint(&mut rgba, w, corner, side, in_ground, wood.as_deref());
            if let Some(rock) = in_rock {
                rock::paint(&mut rgba, w, corner, side, rock, in_ground);
            }
            verge::paint(&mut rgba, w, h, corner, side, &painted_stations, wood.as_deref());
            leaffall::paint(&mut rgba, w, h, corner, side, &painted_stations, wood.as_deref(), in_ground);
            // The GPU grass's cover: this picture's votes, added to the map in the tiles' order below. With the
            // ground's materials no grass grows where the woods' litter reaches (the photo's verge under the trees
            // is green, and the tufts would draw the meadow's green there).
            let cover_wood = match litter_reach > bank::GROW {
                true => woods(litter_reach),
                false => None,
            };
            let wood = cover_wood.as_deref().or(wood.as_deref());
            // The verge strip's first metres in the woods carry grass: the woods' weight comes in from `VERGE_GRASS`.0
            // to .1 m outside the paved edge (grass where it stays under [`meadow::WOODS`]: out to about 2.5 m). With
            // the verge look the woods' weight reaches the edge on the ground's litter patches ([`woods_verge_patch`]):
            // the sward ran as a lime band along the woods' verges, over the litter.
            let verge_wood = wood.filter(|_| litter_reach > bank::GROW).map(|wood| {
                let per_pixel = side / f64::from(w);
                let top = corner[1] + side;
                wood.iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        if v <= 0. {
                            return v;
                        }
                        let e = corner[0] + ((i % w as usize) as f64 + 0.5) * per_pixel;
                        let n = top - ((i / w as usize) as f64 + 0.5) * per_pixel;
                        let edge = along.clearance(e, n).unwrap_or(f64::MAX);
                        let patch = if verge_look { woods_verge_patch([e, n, 0.]) } else { 0. };
                        let from = if verge_look { VERGE_GRASS_NEAR } else { VERGE_GRASS };
                        if on_lane(e, n) {
                            return v;
                        }
                        v * ramp(edge, from.0, from.1).max(patch) as f32
                    })
                    .collect::<Vec<_>>()
            });
            let wood = verge_wood.as_deref().or(wood);
            // A hand lawn or pasture patch grows its grass under the crowns too.
            let hand_wood = wood.filter(|_| !hand_grass.is_empty()).map(|wood| {
                let per_pixel = side / f64::from(w);
                let top = corner[1] + side;
                let at = |i: usize| {
                    [
                        corner[0] + ((i % w as usize) as f64 + 0.5) * per_pixel,
                        top - ((i / w as usize) as f64 + 0.5) * per_pixel,
                        0.,
                    ]
                };
                wood.iter()
                    .enumerate()
                    .map(|(i, &v)| if v > 0. && on_hand_grass(at(i)) { 0. } else { v })
                    .collect::<Vec<_>>()
            });
            let wood = hand_wood.as_deref().or(wood);
            // ...and a garden's lawn under its trees, by the crowns' cover as the ground's litter there.
            let lawn_wood = match (wood, &classes, &cover_grid) {
                (Some(wood), Some(map), Some(cover)) => {
                    let per_pixel = side / f64::from(w);
                    let top = corner[1] + side;
                    let weights = wood.iter().enumerate().map(|(i, &v)| {
                        let e = corner[0] + ((i % w as usize) as f64 + 0.5) * per_pixel;
                        let n = top - ((i / w as usize) as f64 + 0.5) * per_pixel;
                        match v > 0. && map.class(e, n) == Some(landclass::Class::Lawn) {
                            true => v * ramp(f64::from(cover.at(e, n)), 0.3, 0.6) as f32,
                            false => v,
                        }
                    });
                    Some(weights.collect::<Vec<_>>())
                }
                _ => None,
            };
            let wood = lawn_wood.as_deref().or(wood);
            counted = cover.map(|cover| {
                cover.count(
                    &rgba,
                    w,
                    h,
                    corner,
                    side,
                    tile_square(ring, near_per_pixel, cell),
                    wood,
                    classes.as_ref().zip(class_strip.as_ref()),
                    &|e, n| {
                        // Grass thins on slopes from 25 to 45 degrees, on rock, and grows half as thick on stubble.
                        // A road's cut bank keeps its grass however steep (`detail::CUT_BANK`: the slope counts
                        // from .0 m of the paved edge, in full from .1).
                        let from_edge = along.clearance(e, n).unwrap_or(f64::MAX);
                        let counts = ((from_edge - detail::CUT_BANK.0) / (detail::CUT_BANK.1 - detail::CUT_BANK.0))
                            .clamp(0., 1.) as f32;
                        let h = |x: f64, y: f64| (in_ground)(x, y);
                        let slope = || match (h(e + 0.5, n), h(e - 0.5, n), h(e, n + 0.5), h(e, n - 0.5)) {
                            (Some(a), Some(b), Some(c), Some(d)) => ((a - b).hypot(c - d)).atan().to_degrees(),
                            _ => 0.,
                        };
                        let slope = if counts > 0. { slope() } else { 0. };
                        let steep = 1. - counts * ((slope - 25.) / 20.).clamp(0., 1.) as f32;
                        let rock =
                            in_rock.and_then(|r| r.at(e, n)).map_or(1., |(_, w)| 1. - ((w - 0.4) / 0.4).clamp(0., 1.));
                        let stubble = classes.as_ref().is_some_and(|m| m.class(e, n) == Some(landclass::Class::Crop));
                        steep * rock * if stubble { 0.6 } else { 1. }
                    },
                )
            });
        }
        Some((w, h, rgba, counted))
    };
    // Four entries a thread (some are no picture): fewer leave threads idle at a chunk's end.
    let chunk = (4 * rayon::current_num_threads()).max(32);
    let mut spent = [0f64; 4];
    let entries: Vec<_> = tiles.iter().collect();
    let mut ready = Vec::new().into_iter();
    for (n, ((ring, material, cell), builder)) in entries.iter().map(|e| (e.0, e.1)).enumerate() {
        control.check()?;
        if n % chunk == 0 {
            use rayon::prelude::*;
            let started = std::time::Instant::now();
            ready = entries[n..(n + chunk).min(entries.len())]
                .par_iter()
                .map(|(k, _)| prepare(k.0, k.1, k.2, meadow.as_ref()))
                .collect::<Vec<_>>()
                .into_iter();
            spent[0] += started.elapsed().as_secs_f64();
        }
        let prepared = ready.next().flatten();
        let mut name = extra_names.get(material).unwrap_or_else(|| &names[*material]);
        let own;
        if let Some((w, h, rgba, counted)) = prepared {
            if let (Some(meadow), Some(counted)) = (meadow.as_mut(), &counted) {
                let started = std::time::Instant::now();
                meadow.add(counted);
                spent[1] += started.elapsed().as_secs_f64();
            }
            let started = std::time::Instant::now();
            let texture = bank.put(rbr_image::encode(false, w, h, rgba), "dds")?;
            spent[2] += started.elapsed().as_secs_f64();
            let started = std::time::Instant::now();
            own = format!("tm\\g{}_{}_{}", RING_LETTER[*ring], cell.0, cell.1);
            let layers = match (&detail_names, *ring) {
                (Some(_), 0) if pool.is_some() && class_slots.contains_key(cell) => {
                    pool.as_ref().map(|p| p.layers(&texture, class_slots[cell]))
                }
                (Some(names), 0) => Some(detail::layers(&texture, names)),
                _ => None,
            };
            spent[3] += started.elapsed().as_secs_f64();
            materials::section_with(
                &mut sections,
                &own,
                &texture,
                false,
                &materials::Extras {
                    layers,
                    grass: if input.grass_fx.is_some() && *ring < 2 {
                        rbr_btb::scene::Grass::Grows(0)
                    } else {
                        rbr_btb::scene::Grass::None
                    },
                    ..Default::default()
                },
            );
            names.push(own.clone());
            name = &own;
            ground_images += 1;
        }
        // The far ring's tiles are 2 km: they reach past the far plane (the renderer clips them there), so their range,
        // counted from the tile's centre, must too; and they cast no shadow.
        let (reach, shadow) = if *ring == 2 { (FAR_REACH + SCENERY_CELL * 16., 0) } else { (FAR_REACH, 1) };
        let entries = format!("LODIn=0\nLODOut={reach}\nVisible=1\nShadowCaster={shadow}\nCollisionModel=-1\n");
        mesh(&mut objects, builder, name, "identity", &entries)?;
        drawn_triangles += builder.triangles.len();
    }
    drop(tiles);
    control.say(&format!(
        "ground pictures: {ground_images} drawn ({:.1} s painting, {:.1} s grass cover, {:.1} s encoding, {:.1} s detail layers)",
        spent[0], spent[1], spent[2], spent[3]
    ));
    // Trees stand on the stage's ground (bridges and the fit included): light near models and cards beyond.
    let (mut trees, mut tree_triangles) = (0, 0);
    if let Some((placements, models)) = input.trees {
        let draw = Corridor::new(&line, options.ground_half_width, 100.);
        // Near models only close to the road: beyond [`NEAR_REACH`] (fill trees: [`NEAR_FILL_REACH`]) no camera comes within
        // their range, and the renderer counts every instance of a visible cell.
        let (near, near_fill) = (Corridor::new(&line, NEAR_REACH, 5.), Corridor::new(&line, NEAR_FILL_REACH, 5.));
        let bare_near = std::sync::atomic::AtomicUsize::new(0);
        let edge = Corridor::new(&line, treeset::EDGE_REACH, 5.);
        let roadside = Corridor::new(&line, treeset::ROADSIDE_OPEN, 5.);
        let distant = Corridor::new(&line, treeset::DISTANT_REACH, 5.);
        let thinned: Vec<TreePlacement> = placements
            .iter()
            .filter(|t| !edge.contains(&[[t.e, t.n, t.ground_z]]) || treeset::edge_keeps(t))
            // Nothing stands on another road's surface (`network`; the scatter below neither).
            .filter(|t| !network.on([t.e, t.n], Some(0)))
            .copied()
            .collect();
        control.say(&format!("trees: {} placements thinned at the edge", thinned.len()));
        // (counted here: the hedge rows' standards and the scattered understorey join `thinned` below, and the difference
        // after them underflowed, Chevron run 69: 18446744073709551109)
        let edge_left = placements.len() - thinned.len();
        // The trees a hand `overhang` entry lets stand with their boughs over the road.
        let overhang = input.edits.map_or(&[][..], |a| a.edits.overhang.as_slice());
        // The edits' height trims, after the ones every hand hedge implies: the last over a shrub wins.
        let trims: Vec<rbr_stage_edits::Trim> = input.edits.map_or_else(Vec::new, |a| {
            crate::edits::hedge_trims(a.edits).into_iter().chain(a.edits.trims.iter().cloned()).collect()
        });
        // Hedges laid as rows of sections along their lines (`--hedge-sections`); their shrubs are not drawn as points.
        let rows = models.hedge_rows(
            &thinned,
            input.bare.unwrap_or(input.ground),
            &|p| {
                if input.near_mesh {
                    clearance(&road_line, &shift_line, p[0], p[1]) <= treeset::ROADSIDE_BAND
                } else {
                    near.contains(&[p])
                }
            },
            &|t| crate::buildings::covers(dwellings_of(input), t.e, t.n, treeset::NEAT_REACH),
            &|e, n| clearance(&road_line, &shift_line, e, n),
            &trims,
            input.edits.map_or(&[], |a| a.edits.overgrown.as_slice()),
        );
        let treeset::HedgeRows { placed: hedge_rows, replaced, standards, neat_overgrown, untyped } = rows;
        control.say(&format!(
            "hedge rows: {} clipped rows untyped (hornbeam or cut thorn by the hash), {} of them were copper beech, privet or conifer",
            untyped[0], untyped[1]
        ));
        if neat_overgrown > 0 {
            control.say(&format!(
                "warning: {neat_overgrown} trimmed hedge rows inside `overgrown` entries left as trimmed (a hand trim says so)"
            ));
        }
        let thinned: Vec<TreePlacement> = if replaced.is_empty() {
            thinned
        } else {
            let gone: std::collections::HashSet<usize> = replaced.iter().copied().collect();
            thinned
                .into_iter()
                .enumerate()
                .filter(|(i, _)| !gone.contains(i))
                .map(|(_, t)| t)
                .chain(standards)
                .collect()
        };
        control.say(&format!("hedge rows: {} sections replace {} hedge shrubs", hedge_rows.len(), replaced.len()));
        // The yellow and green stands' mid layer of shrubs and young trees (drawn only, like every placement).
        let thinned: Vec<TreePlacement> = if input.tree_scatter && models.has_tree_set() {
            let ground = input.bare.unwrap_or(input.ground);
            let scatter =
                crate::stands::understorey(&thinned, &|e, n| clearance(&road_line, &shift_line, e, n), &|e, n| {
                    ground(e, n)
                });
            control.say(&format!("understorey: {} shrubs scattered under yellow and green stands", scatter.len()));
            let twins =
                crate::stands::infill(&thinned, &|e, n| clearance(&road_line, &shift_line, e, n), &|e, n| ground(e, n));
            control.say(&format!("infill: {} canopy twins on the slopes past the near band", twins.len()));
            // The edits' `remove` discs take them too (`shrubs`, `trees`), and the placement dump lists them: a giant
            // fern at Chevron s1222 R could not be taken off (finding 292).
            // Made up, they keep their crowns off every other road's surface too, as off the stage road's (a 5 m shrub
            // of the scatter stood in a track's mouth, Theux route 3996 m).
            let clear_of_ways = |t: &TreePlacement| {
                let rim = (0..8).map(|k| f64::from(k) * std::f64::consts::FRAC_PI_4);
                let rim = rim.map(|a| [t.e + t.crown_radius * a.cos(), t.n + t.crown_radius * a.sin()]);
                std::iter::once([t.e, t.n]).chain(rim).all(|p| !network.on(p, Some(0)))
            };
            let mut grown: Vec<TreePlacement> = scatter.into_iter().chain(twins).filter(clear_of_ways).collect();
            if let Some(a) = input.edits {
                let (trees, shrubs) = crate::edits::drop_trees(&mut grown, a.edits, &mut Vec::new());
                control.say(&format!("edits: remove discs take {trees} trees and {shrubs} shrubs of the understorey"));
            }
            if options.dump_objects {
                dump.trees.extend(grown.iter().map(crate::authoring::tree_row));
            }
            thinned.into_iter().chain(grown).collect()
        } else {
            thinned
        };
        let (near_mesh, footprints) = (input.near_mesh, dwellings_of(input));
        let mut placed = models.place_rows(
            &thinned,
            input.bare.unwrap_or(input.ground),
            &|t, p| {
                if near_mesh {
                    // `--near-mesh`: a mesh for every tree whose trunk is within the band of the paved edge, cards for the rest.
                    let band =
                        if t.kind == crate::trees::Kind::Shrub { treeset::SHRUB_BAND } else { treeset::ROADSIDE_BAND };
                    clearance(&road_line, &shift_line, p[0], p[1]) <= band
                } else if t.fill {
                    near_fill.contains(&[p])
                } else {
                    near.contains(&[p])
                }
            },
            &|vertices| {
                let blocked = !crate::clearing::overhangs(vertices, overhang)
                    && crate::clearing::blocks(vertices, |p| kerb.has(p).then(|| side.probe(p)).flatten());
                bare_near.fetch_add(usize::from(blocked), std::sync::atomic::Ordering::Relaxed);
                blocked
            },
            &|t| crate::buildings::covers(footprints, t.e, t.n, treeset::NEAT_REACH),
            &trims,
            &|t| {
                let at = [[t.e, t.n, t.ground_z]];
                if edge.contains(&at) {
                    treeset::Reach::First
                } else if roadside.contains(&at) {
                    treeset::Reach::Roadside
                } else if distant.contains(&at) {
                    treeset::Reach::Far
                } else {
                    treeset::Reach::Distant
                }
            },
        );
        if let Some(a) = input.edits.filter(|a| !a.edits.trims.is_empty()) {
            let trimmed = thinned
                .iter()
                .filter(|t| {
                    t.kind == crate::trees::Kind::Shrub
                        && a.edits.trims.iter().any(|x| x.polygon.len() >= 3 && x.contains(t.e, t.n))
                })
                .count();
            control.say(&format!("edits: {trimmed} shrubs trimmed by {} entries", a.edits.trims.len()));
        }
        if input.near_mesh {
            // A real mesh over the road is moved back, not swapped for cards; what stays cards in the near band is counted by rule.
            let ground = input.bare.unwrap_or(input.ground);
            let blocked = |vertices: &[[f64; 3]]| {
                !crate::clearing::overhangs(vertices, overhang)
                    && crate::clearing::blocks(vertices, |p| kerb.has(p).then(|| side.probe(p)).flatten())
            };
            let away = |p: [f64; 2]| {
                let (d, i) = nearest(&road_line, p[0], p[1]);
                let q = road_line.points[i];
                (d > 1e-6).then(|| [(p[0] - q[0]) / d, (p[1] - q[1]) / d])
            };
            // On a lane (`clearing::LANE`) a blocked tree turns before it moves.
            let lane = |p: &shared_trees::Placed| {
                road_line.width[nearest(&road_line, p.position[0], p.position[1]).1] < crate::clearing::LANE
            };
            // Each tree's rule and move are its own: worked out in parallel, counted and applied in order.
            use rayon::prelude::*;
            let tally = |placed: &[shared_trees::Placed]| {
                let rules: Vec<_> = placed
                    .par_iter()
                    .map(|p| {
                        let in_band =
                            clearance(&road_line, &shift_line, p.position[0], p.position[1]) <= treeset::ROADSIDE_BAND;
                        models.cards_because(p, &blocked).filter(|_| in_band)
                    })
                    .collect();
                let mut by = [0usize; 3];
                for rule in rules {
                    match rule {
                        Some(treeset::CardsBecause::CardsOnly) => by[0] += 1,
                        Some(treeset::CardsBecause::Coarse) => by[1] += 1,
                        Some(treeset::CardsBecause::Blocked) => by[2] += 1,
                        None => {}
                    }
                }
                by
            };
            let before = tally(&placed);
            // A lane's blocked tree is cut where it stands at the road's height by it (`treeset::cut`).
            let road = |p: &shared_trees::Placed| side.probe([p.position[0], p.position[1]]).map(|(_, z)| z);
            let done: Vec<_> =
                placed.par_iter_mut().map(|p| models.unblock(p, &away, ground, &blocked, lane(p), road(p))).collect();
            let moved = done.iter().filter(|d| **d == treeset::Unblocked::Moved).count();
            let cut = done.iter().filter(|d| **d == treeset::Unblocked::Cut).count();
            // Cards of a tree whose mesh reaches over the road were a flat blob of the tree's whole view at the driver's shoulder
            // (Chevron s 10750): within [`BLOCKED_DROP`] m of the paved edge such a tree is left out.
            let before_drop = placed.len();
            let kept: Vec<bool> = placed
                .par_iter()
                .map(|p| {
                    let close = clearance(&road_line, &shift_line, p.position[0], p.position[1]) <= BLOCKED_DROP;
                    !(close && models.cards_because(p, &blocked) == Some(treeset::CardsBecause::Blocked))
                })
                .collect();
            let mut kept = kept.into_iter();
            placed.retain(|_| kept.next().unwrap_or(true));
            control.say(&format!(
                "near band: {} trees still over the road within {BLOCKED_DROP} m of the edge left out",
                before_drop - placed.len()
            ));
            let (small, screened) =
                models.screen(&mut placed, &|e, n| clearance(&road_line, &shift_line, e, n), &|p| {
                    away(p).map(|a| [-a[0], -a[1]])
                });
            control.say(&format!(
                "near band: {small} broadleaves under {} m drawn as their cards; {screened} trees, crowns deeper than {} m and \
                 behind {} crowns or more, drawn as their reduced mesh",
                treeset::SMALL_TREE,
                treeset::FRONT_ROW,
                treeset::SCREENS
            ));
            let after = tally(&placed);
            control.say(&format!(
                "near band ({} m): cards by rule [cards-only, coarse trunk, over the road] {before:?} -> {after:?}; {moved} trees moved back to keep their mesh",
                treeset::ROADSIDE_BAND
            ));
            if cut > 0 {
                control.say(&format!(
                    "lanes under closed crowns: {cut} trees stand where they are, their boughs under {} m over the lane cut",
                    treeset::LANE_CLEAR
                ));
            }
        }
        if input.near_mesh {
            let capable = |p: &shared_trees::Placed| {
                models.prototype(p.model.trim_end_matches("~cards")).is_some_and(|q| q.lod.mesh_range > 0.)
            };
            let shrubs = placed.iter().filter(|p| capable(p)).count();
            let meshes = placed.iter().filter(|p| capable(p) && !p.model.ends_with("~cards")).count();
            control.say(&format!(
                "near shrubs (band {} m, mesh to {} m): {meshes} of {shrubs} mesh-capable shrubs are meshes, the rest cards",
                treeset::SHRUB_BAND,
                treeset::SHRUB_MESH_RANGE
            ));
        }
        let mut edge_cards = 0;
        for p in placed.iter_mut().filter(|p| p.model.ends_with("~cards") && edge.contains(&[p.position])) {
            treeset::edge_narrow(p);
            edge_cards += 1;
        }
        placed.extend(hedge_rows);
        control.say(&format!("forest edge: {edge_cards} card trees narrowed, {edge_left} understorey shrubs left out"));
        control.say(&format!(
            "near models: {} of {} placed trees; {} more drawn as cards, their model reaching into the road's clear zone",
            placed.iter().filter(|p| !p.model.ends_with("~cards")).count(),
            placed.len(),
            bare_near.load(std::sync::atomic::Ordering::Relaxed)
        ));
        let reach = input.lod_reach;
        let load = |key: &str| {
            let p = if input.near_mesh { models.banded_prototype(key) } else { models.drawn(key) };
            // A shrub's own mesh range (the trees' is the bands' below).
            p.map(|mut p| {
                p.lod.mesh_range *= reach;
                p
            })
            .ok_or_else(|| format!("no model {key}"))
        };
        let output = shared_trees::Output {
            objects: &mut objects,
            textures: &mut bank,
            materials: &mut sections,
            names: &mut names,
        };
        let written = if input.near_mesh {
            let b = treeset::MESH_BANDS;
            let bands =
                shared_trees::Bands { full: b.full * reach, reduced: b.reduced * reach, packed: b.packed * reach };
            shared_trees::write_banded(&placed, &draw, origin, TREE_LOD, "tm", control, load, output, bands)?
        } else {
            let range = (shared_trees::TREE_MODEL_RANGE.0 * reach, shared_trees::TREE_MODEL_RANGE.1 * reach);
            shared_trees::write_with_range(&placed, &draw, origin, TREE_LOD, "tm", control, load, output, range)?
        };
        (trees, tree_triangles) = (written.placed, written.card_triangles);
        drawn_triangles += tree_triangles;
        control.say(&format!("{trees} of {} trees drawn as cards ({tree_triangles} triangles) and, near, as models ({} triangles stored, {} reduced)",
            placements.len(),
            written.model_triangles,
            written.reduced_triangles
        ));
        if let Some((made, possible, pictures)) = models.hedges().map(|h| h.shared()) {
            control.say(&format!("hedges: {made} of {possible} sheared twins drawn, on {pictures} shared pictures"));
        }
    }
    if input.verge_grass {
        let stub_near = |e: f64, n: f64| {
            input.side_roads.iter().any(|r| {
                (r.points.iter().map(|q| (q[0] - e).hypot(q[1] - n)).fold(f64::MAX, f64::min)) < r.width + 8.
                    && yards::distance(&r.points, [e, n]) < r.width / 2. + 2.
            })
        };
        let walls: Vec<&Vec<[f64; 2]>> = input
            .barriers
            .into_iter()
            .flatten()
            .filter(|w| !matches!(w.kind, osm::Barrier::Hedge))
            .map(|w| &w.line)
            .collect();
        // (nor on any other road's surface, `network`: a weed stood on a junction's asphalt, Theux route 3998 m)
        let blocked = |e: f64, n: f64| {
            input.yards.is_some_and(|y| y.surface([e, n]).is_some())
                || footprints_of(input).iter().any(|f| yards::inside(f, [e, n]))
                || stub_near(e, n)
                || walls.iter().any(|l| yards::distance(l, [e, n]) < WALL_GAP)
                || network.on([e, n], Some(0))
        };
        let ground = input.bare.unwrap_or(input.ground);
        let mut grass_stations = verge::stations(&road_line, &shift_line);
        for run in input.gutters.map_or(&[][..], |g| g.0) {
            verge::mute(&mut grass_stations, run.left, gutter_arc(run.from), gutter_arc(run.to));
        }
        network.open(&mut grass_stations, 0);
        let bridge_lines: Vec<(Vec<[f64; 2]>, f64)> =
            input.bridges.iter().map(|b| (b.deck.points.iter().map(|p| [p[0], p[1]]).collect(), b.half)).collect();
        let cx = crate::grass::Context {
            ground,
            blocked: &blocked,
            clear: &|e, n| clearance(&road_line, &shift_line, e, n),
            // (none set: the field beyond a fence near the edge)
            sward: &|e, n| sward.side(e, n).unwrap_or(crate::sward::Side::of(crate::sward::Kind::Grazed)),
            shaded: &|e, n| {
                input.ground_material.is_some()
                    && crowns.as_ref().is_some_and(|c| {
                        c.coverage(e, n, litter_reach) > 0.5 || woods_beside_road(c, &along, e, n) > 0.5
                    })
            },
            photo: input.tuft_cards.is_some(),
            dense: !input.verge_strips,
            lean: verge_look,
            bridge: &|e, n| bridge_lines.iter().any(|(line, half)| yards::distance(line, [e, n]) < half + 3.),
        };
        let mut tufts = crate::grass::place(&grass_stations, &cx);
        // The edits' discs, and the ground the crowds trod down.
        let gone = |e: f64, n: f64| {
            input.edits.is_some_and(|a| {
                a.edits.drops(rbr_stage_edits::Class::Grass, e, n) || crate::rallyauto::trodden(&a.edits.props, [e, n])
            })
        };
        let before = tufts.len();
        tufts.retain(|t| !gone(t.position[0], t.position[1]));
        grass_dropped += before - tufts.len();
        if options.dump_objects {
            dump.tufts.extend(
                tufts
                    .iter()
                    .map(|t| crate::authoring::grass_row(crate::grass::KEYS[t.model], t.position, t.height, t.width)),
            );
        }
        let placed: Vec<_> = tufts.iter().map(crate::grass::placed).collect();
        let written = shared_trees::write(
            &placed,
            &Corridor::new(&line, 10., 5.),
            origin,
            crate::grass::LOD * input.lod_reach,
            "tmg",
            control,
            |key| crate::grass::prototype(key, meadow_greens.as_deref(), input.tuft_cards),
            shared_trees::Output {
                objects: &mut objects,
                textures: &mut bank,
                materials: &mut sections,
                names: &mut names,
            },
        )?;
        drawn_triangles += written.card_triangles;
        control.say(&format!(
            "verge grass: {} tufts drawn as cards out to {} m ({} triangles)",
            written.placed,
            crate::grass::LOD * input.lod_reach,
            written.card_triangles
        ));
        let mut strips = crate::grass::strips(&grass_stations, &cx);
        if !input.verge_strips {
            strips.clear();
        }
        let before = strips.len();
        strips.retain(|t| !gone(t.position[0], t.position[1]));
        grass_dropped += before - strips.len();
        if options.dump_objects {
            dump.strips.extend(strips.iter().map(|s| {
                crate::authoring::grass_row(crate::grass::STRIP_KEYS[s.model], s.position, s.height, s.length)
            }));
        }
        let placed: Vec<_> = strips.iter().map(crate::grass::strip_placed).collect();
        let written = shared_trees::write(
            &placed,
            &Corridor::new(&line, 10., 5.),
            origin,
            crate::grass::STRIP_LOD * input.lod_reach,
            "tms",
            control,
            |key| Ok(crate::grass::strip_prototype(key, meadow_greens.as_deref())),
            shared_trees::Output {
                objects: &mut objects,
                textures: &mut bank,
                materials: &mut sections,
                names: &mut names,
            },
        )?;
        drawn_triangles += written.card_triangles;
        control.say(&format!(
            "verge strips: {} drawn as cards out to {} m ({} triangles)",
            written.placed,
            crate::grass::STRIP_LOD * input.lod_reach,
            written.card_triangles
        ));
    }
    let size = rings(options.near_per_pixel)[0].0;
    if let Some(o) = &overhead {
        let pieces = [
            ("pole", UTILITY_POLE_COLOUR, &o.pole[..], 1),
            ("cpole", CONCRETE_POLE_COLOUR, &o.concrete[..], 1),
            ("steel", STEEL_COLOUR, &o.steel[..], 1),
            ("msteel", lines::MV_STEEL, &o.mv_steel[..], 1),
            ("porc", lines::PORCELAIN, &o.porcelain[..], 1),
            ("wire", WIRE_COLOUR, &o.wire[..], 0),
        ];
        drawn_triangles += write_flat(
            &pieces,
            OVERHEAD_REACH,
            size,
            aligned,
            origin,
            &mut objects,
            &mut bank,
            &mut sections,
            &mut names,
        )?;
        control.say(&format!(
            "{} poles, {} pylons, {} high-voltage wires: {} triangles, {} collision",
            pole_set.map_or(0, |s| s.poles.len()),
            pole_set.map_or(0, |s| s.pylons.len()),
            pole_set.map_or(0, |s| s.wires.len()),
            o.pole.len() + o.concrete.len() + o.steel.len() + o.mv_steel.len() + o.porcelain.len() + o.wire.len(),
            o.collision.len()
        ));
    }
    if let Some(f) = &fences {
        let pieces = [
            ("bpost", FENCE_POST_COLOUR, &f.post[..], 1),
            ("bsteel", STEEL_COLOUR, &f.steel[..], 0),
            ("bwire", WIRE_COLOUR, &f.wire[..], 0),
        ];
        let mut n = write_flat(
            &pieces,
            BARRIER_DRAW + 100.,
            size,
            aligned,
            origin,
            &mut objects,
            &mut bank,
            &mut sections,
            &mut names,
        )?;
        let walls;
        let walls = match input.photo_pack() {
            Some(pack) => {
                walls = pack.walls();
                Some(&walls[..])
            }
            None => None,
        };
        n += write_photo_layers_at(
            "bwalls",
            stone_texture(),
            &f.stone,
            &f.stone_layers,
            walls,
            BARRIER_DRAW + 100.,
            origin,
            &mut objects,
            &mut bank,
            &mut sections,
            &mut names,
        )?;
        drawn_triangles += n;
        control.say(&format!(
            "{} walls, fences and guard rails: {n} triangles, {} collision",
            input.barriers.map_or(0, <[osm::Way]>::len),
            f.collision.len()
        ));
    }
    if !listed_empty {
        let (grey, yellow) = (&listed_rails[0], &listed_rails[1]);
        let pieces = [
            ("rpost", POLE_COLOUR, &[&grey.post[..], &yellow.post[..]].concat()[..], 1),
            ("rgrey", STEEL_COLOUR, &grey.steel[..], 0),
            ("ryellow", YELLOW_RAIL_COLOUR, &yellow.steel[..], 0),
        ];
        let n = write_flat(
            &pieces,
            BARRIER_DRAW + 100.,
            size,
            aligned,
            origin,
            &mut objects,
            &mut bank,
            &mut sections,
            &mut names,
        )?;
        drawn_triangles += n;
        control.say(&format!(
            "{} listed guard rails ({} yellow): {} triangles, {} collision",
            listed_count,
            listed_yellow,
            n + grey.beam_uv.len() + grey.post_uv.len(),
            grey.collision.len() + yellow.collision.len()
        ));
    }
    if !fence_lines.is_empty() {
        let pieces = [
            ("fwood", FENCE_POST_COLOUR, &pasture[0].post[..], 1),
            ("fconcrete", CONCRETE_POST_COLOUR, &pasture[1].post[..], 1),
            ("fwire", WIRE_COLOUR, &[&pasture[0].steel[..], &pasture[1].steel[..]].concat()[..], 0),
        ];
        let n = write_flat(
            &pieces,
            BARRIER_DRAW + 100.,
            size,
            aligned,
            origin,
            &mut objects,
            &mut bank,
            &mut sections,
            &mut names,
        )?;
        drawn_triangles += n;
        let metres: f64 = fence_lines
            .iter()
            .map(|(_, l)| l.windows(2).map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1])).sum::<f64>())
            .sum();
        control.say(&format!(
            "{} listed pasture fences ({metres:.0} m): {n} triangles, {} collision",
            fence_lines.len(),
            pasture[0].collision.len() + pasture[1].collision.len()
        ));
    }
    // The bridges' railings (the edits' `parapets`), a flat material per colour.
    let mut railings = BTreeMap::<[u8; 3], Vec<Triangle>>::new();
    for d in decks.iter().filter(|d| !d.railing.is_empty()) {
        railings.entry(d.colour).or_default().extend_from_slice(&d.railing);
    }
    if !railings.is_empty() {
        let names_of: Vec<String> =
            railings.keys().map(|c| format!("railing{:02x}{:02x}{:02x}", c[0], c[1], c[2])).collect();
        let pieces: Vec<(&str, [f32; 4], &[Triangle], u8)> = names_of
            .iter()
            .zip(&railings)
            .map(|(name, (c, t))| (name.as_str(), [c[0], c[1], c[2], 255].map(|v| f32::from(v) / 255.), &t[..], 1))
            .collect();
        let n = write_flat(
            &pieces,
            BARRIER_DRAW + 100.,
            size,
            aligned,
            origin,
            &mut objects,
            &mut bank,
            &mut sections,
            &mut names,
        )?;
        drawn_triangles += n;
        control.say(&format!("bridge railings: {n} triangles"));
    }
    if !hand.is_empty() || cover.iter().any(|c| !c.is_empty()) {
        let [gravel, dirt, lawn, pasture_cover] = &cover;
        let pieces = [
            ("hwood", FENCE_POST_COLOUR, &hand.wood[..], 1),
            ("hcpost", CONCRETE_POST_COLOUR, &hand.concrete_posts[..], 1),
            ("hwire", WIRE_COLOUR, &hand.wire[..], 0),
            ("htape", PROP_WHITE, &hand.tape[..], 0),
            ("hbars", STEEL_COLOUR, &hand.bars[..], 1),
            ("hconcrete", CONCRETE_WALL_COLOUR, &hand.concrete[..], 1),
            ("hrender", [0.62, 0.58, 0.5, 1.], &hand.render[..], 1),
            ("hgravel", crate::edits::patch_colour(rbr_stage_edits::Ground::Gravel), &gravel[..], 0),
            ("hdirt", crate::edits::patch_colour(rbr_stage_edits::Ground::Dirt), &dirt[..], 0),
            ("hlawn", crate::edits::patch_colour(rbr_stage_edits::Ground::Lawn), &lawn[..], 0),
            ("hpasture", crate::edits::patch_colour(rbr_stage_edits::Ground::Pasture), &pasture_cover[..], 0),
        ];
        // With the land-class photos the loose patches take their class's photo; the grass ones are the ground itself
        // (its class, set by the patch: blended edges, the ground's own colour and sward), not a cover over it.
        let class_patches: [ClassPatch; 2] = [
            ("hgravel", [0.14, 0.13, 0.115, 1.], &gravel[..], 4, false),
            ("hdirt", [0.075, 0.055, 0.04, 1.], &dirt[..], 2, false),
        ];
        let pieces: Vec<_> = pieces
            .into_iter()
            .filter(|p| pool.is_none() || !matches!(p.0, "hgravel" | "hdirt" | "hlawn" | "hpasture"))
            .collect();
        let mut n = write_flat(
            &pieces,
            BARRIER_DRAW + 100.,
            size,
            aligned,
            origin,
            &mut objects,
            &mut bank,
            &mut sections,
            &mut names,
        )?;
        if let Some(pool) = &pool {
            for (name, colour, triangles, class, grass) in class_patches {
                n += write_class_patch(
                    pool,
                    (name, colour, triangles, class, grass),
                    BARRIER_DRAW + 100.,
                    (size, aligned, origin, detail_origin),
                    &mut objects,
                    &mut bank,
                    &mut sections,
                    &mut names,
                )?;
            }
        }
        if !hand.stone.is_empty() {
            let hwalls;
            let hwalls = match input.photo_pack() {
                Some(pack) => {
                    hwalls = pack.walls();
                    Some(&hwalls[..])
                }
                None => None,
            };
            n += write_photo_layers_at(
                "hstone",
                stone_texture(),
                &hand.stone,
                &hand.stone_layers,
                hwalls,
                BARRIER_DRAW + 100.,
                origin,
                &mut objects,
                &mut bank,
                &mut sections,
                &mut names,
            )?;
        }
        drawn_triangles += n;
        control.say(&format!(
            "edits: {} fences, {} walls, {} ground patches: {n} triangles, {} collision",
            hand.fences,
            hand.walls,
            input.edits.map_or(0, |a| a.edits.patches.len()),
            hand.collision.len()
        ));
    }
    if let Some(m) = &model_props {
        let n = propmodel::write(&m.pieces, origin, &mut objects, &mut bank, &mut sections, &mut names)?;
        drawn_triangles += n;
        for (id, why) in &m.skipped {
            control.say(&format!("library model {id} left out: {why}"));
        }
        control.say(&format!("library models: {} placed: {n} triangles, {} collision", m.placed, m.collision.len()));
    }
    if let Some(m) = &bank_props {
        let n = propmodel::write(&m.pieces, origin, &mut objects, &mut bank, &mut sections, &mut names)?;
        drawn_triangles += n;
        control.say(&format!("bank props: {} placed: {n} triangles", m.placed));
        for kind in 0..4 {
            let at: Vec<String> = m
                .marks
                .iter()
                .filter(|k| k.0 == kind)
                .take(6)
                .map(|k| format!("{:.1},{:.1},{:.1}", k.1[0] - origin[0], k.1[1] - origin[1], k.1[2]))
                .collect();
            control.say(&format!(
                "bank props kind {kind} ({} of them) at {}",
                m.marks.iter().filter(|k| k.0 == kind).count(),
                at.join(" ")
            ));
        }
    }
    // The listed rails' and wooden poles' textures from the Sketchfab models, and the sign faces (`--sign-faces`):
    // textured pieces beside the library models (the geometry is unchanged, so without them nothing changes).
    let mut tex_pieces: Vec<propmodel::Piece> = Vec::new();
    let mut tex_credits: Vec<propmodel::Credit> = Vec::new();
    if let Some((models, _)) = input.model_props {
        // A subrect of a baked atlas texture (v = 0 at the top) as its own image.
        let crop = |id: &str, rect: [f32; 4]| -> Option<rbr_image::Image> {
            let (w, h, rgba) = models.get(id).ok()?.parts.first()?.texture.clone();
            let (x0, x1) = ((rect[0] * w as f32) as usize, ((rect[2] * w as f32).ceil() as usize).min(w as usize));
            let (y0, y1) = ((rect[1] * h as f32) as usize, ((rect[3] * h as f32).ceil() as usize).min(h as usize));
            if x1 <= x0 || y1 <= y0 {
                return None;
            }
            let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
            for y in y0..y1 {
                out.extend_from_slice(&rgba[(y * w as usize + x0) * 4..(y * w as usize + x1) * 4]);
            }
            Some((x1 as u32 - x0 as u32, y1 as u32 - y0 as u32, out))
        };
        let credit = |id: &str| -> Option<propmodel::Credit> {
            let m = models.index().get(id)?;
            Some(propmodel::Credit {
                id: m.id.clone(),
                licence: m.licence.clone(),
                credit: m.credit.clone(),
                url: m.url.clone(),
            })
        };
        let grey = &listed_rails[0];
        for (key, tris, rect) in [
            ("rail_steel", &grey.beam_uv, barriers::RAIL_STEEL_UV),
            ("rail_post", &grey.post_uv, barriers::RAIL_POST_UV),
        ] {
            if tris.is_empty() {
                continue;
            }
            match (crop(barriers::RAIL_MODEL, rect), credit(barriers::RAIL_MODEL)) {
                (Some(texture), Some(c)) => {
                    tex_pieces.push(propmodel::Piece {
                        key: key.into(),
                        texture: barriers::grade_rail_texture(key, texture),
                        alpha: false,
                        triangles: tris.clone(),
                    });
                    if !tex_credits.iter().any(|e| e.id == c.id) {
                        tex_credits.push(c);
                    }
                }
                _ => control.say("warning: the guard rail texture did not bake"),
            }
        }
        if let Some(o) = &overhead {
            if !o.pole_uv.is_empty() {
                match (crop(lines::POLE_MODEL, lines::POLE_WOOD_UV), credit(lines::POLE_MODEL)) {
                    (Some(texture), Some(c)) => {
                        tex_pieces.push(propmodel::Piece {
                            key: "pole_wood".into(),
                            texture,
                            alpha: false,
                            triangles: o.pole_uv.clone(),
                        });
                        tex_credits.push(c);
                    }
                    _ => control.say("warning: the pole texture did not bake"),
                }
            }
        }
    }
    if let Some(p) = &street {
        tex_pieces.extend(p.pieces.clone());
    }
    let mut face_codes: Vec<String> =
        tex_pieces.iter().filter_map(|p| p.key.strip_prefix("signface_").map(str::to_owned)).collect();
    face_codes.sort();
    face_codes.dedup();
    if !tex_pieces.is_empty() {
        let n = propmodel::write(&tex_pieces, origin, &mut objects, &mut bank, &mut sections, &mut names)?;
        drawn_triangles += n;
        control.say(&format!("rail, pole and sign textures: {n} triangles"));
    }
    if let Some(p) = &street {
        let pieces = [
            ("pwhite", PROP_WHITE, &p.white[..], 0),
            ("pred", PROP_RED, &p.red[..], 0),
            ("pblack", WIRE_COLOUR, &p.black[..], 0),
            ("psteel", STEEL_COLOUR, &p.steel[..], 0),
            ("pwood", POLE_COLOUR, &p.wood[..], 0),
            ("pblue", PROP_BLUE, &p.blue[..], 0),
            ("pyellow", PROP_YELLOW, &p.yellow[..], 0),
            ("plog", LOG_COLOUR, &p.log[..], 0),
            ("pend", LOG_END_COLOUR, &p.end[..], 0),
            ("porange", PROP_ORANGE, &p.orange[..], 0),
            ("rpeople", PROP_WHITE, &p.people[..], 0),
        ];
        let bale_pieces: Vec<_> = ["bwhite", "bgreen", "bblack", "bstraw"]
            .iter()
            .enumerate()
            .flat_map(|(i, name)| {
                [
                    (name.to_string(), BALE_COLOURS[i].0, &p.bale[i][..]),
                    (format!("{name}end"), BALE_COLOURS[i].1, &p.bale_end[i][..]),
                ]
            })
            .collect();
        let bale_pieces: Vec<(&str, [f32; 4], &[_], u8)> =
            bale_pieces.iter().map(|(n, c, t)| (n.as_str(), *c, *t, 0)).collect();
        let pieces: Vec<_> = pieces.into_iter().chain(bale_pieces).collect();
        let n =
            write_flat(&pieces, PROP_DRAW, size, aligned, origin, &mut objects, &mut bank, &mut sections, &mut names)?;
        drawn_triangles += n;
        let count = |f: &dyn Fn(&props::Kind) -> bool| p.placed.iter().filter(|k| f(k)).count();
        let of = |k: osm::Furniture| count(&|x| *x == props::Kind::Furniture(k));
        control.say(&format!(
            "props: {} village boards, {} give way, {} stop, {} benches, {} baskets, {} post boxes, {} bollards, {} chevrons, {} lamps, {} listed signs, {} marker posts, {} lamp posts, {} log stacks, {} bale stacks ({} bales): {n} triangles, {} collision",
            of(osm::Furniture::CityLimit),
            of(osm::Furniture::GiveWay),
            of(osm::Furniture::Stop),
            of(osm::Furniture::Bench),
            of(osm::Furniture::WasteBasket),
            of(osm::Furniture::PostBox),
            of(osm::Furniture::Bollard),
            count(&|x| matches!(x, props::Kind::Chevron(_))),
            p.lamps,
            count(&|x| matches!(x, props::Kind::Sign(_))),
            count(&|x| matches!(x, props::Kind::Marker)),
            count(&|x| matches!(x, props::Kind::LampPost)),
            count(&|x| matches!(x, props::Kind::Logs(_))),
            count(&|x| matches!(x, props::Kind::Bales(_))),
            p.placed.iter().map(|k| if let props::Kind::Bales(b) = k { usize::from(b.count) } else { 0 }).sum::<usize>(),
            p.collision.len()
        ));
        let rally: Vec<crate::rally::Item> =
            p.placed.iter().filter_map(|k| if let props::Kind::Rally(i) = k { Some(*i) } else { None }).collect();
        if !rally.is_empty() {
            let of = |name: &str| rally.iter().filter(|i| i.name() == name).count();
            control.say(&format!(
                "rally: {} crowds, {} marshal posts and {} photographers ({} people drawn, {} triangles; {} figures in crowd.json), {} arrow and {} caution boards, {} anti-cut boards, {} anti-cut posts, {} beacons, {} water barriers, {} square bales",
                of("crowd"),
                of("marshal"),
                of("photographer"),
                p.figures,
                p.people.len(),
                p.crowd.len(),
                of("arrow board"),
                of("caution board"),
                of("anti-cut board"),
                of("anti-cut post"),
                of("anti-cut beacon"),
                of("water barrier"),
                of("square bale"),
            ));
        }
        if let Some(applied) = input.edits {
            let placed = |f: &dyn Fn(&props::Kind) -> bool| p.placed_exact.iter().filter(|k| f(k)).count();
            let furniture = |k: osm::Furniture| placed(&|x| *x == props::Kind::Furniture(k));
            control.say(&format!(
                "edits: {} of {} props placed ({} signs, {} chevrons, {} markers, {} lamp posts, {} log stacks, {} bale stacks, {} benches, {} bollards, {} post boxes, {} baskets)",
                edit_props,
                applied.edits.props.iter().filter(|p| crate::edits::kind(&p.kind).is_some()).count(),
                placed(&|x| matches!(x, props::Kind::Sign(_))),
                placed(&|x| matches!(x, props::Kind::Chevron(_))),
                placed(&|x| matches!(x, props::Kind::Marker)),
                placed(&|x| matches!(x, props::Kind::LampPost)),
                placed(&|x| matches!(x, props::Kind::Logs(_))),
                placed(&|x| matches!(x, props::Kind::Bales(_))),
                furniture(osm::Furniture::Bench),
                furniture(osm::Furniture::Bollard),
                furniture(osm::Furniture::PostBox),
                furniture(osm::Furniture::WasteBasket),
            ));
        }
    }
    if let Some(applied) = input.edits {
        control.say(&format!(
            "edits: dropped {} trees, {} shrubs, {} grass strips and tufts, {} props",
            applied.trees,
            applied.shrubs,
            grass_dropped,
            street.as_ref().map_or(0, |p| p.dropped)
        ));
        let v = &applied.v2;
        if !v.is_empty() {
            control.say(&format!(
                "edits v2: buildings {} removed, {} edited, {} added; trees {} removed, {} edited, {} added; \
                 hedges: {} shrubs dropped, {} stood; {} edits warnings",
                v.buildings_removed,
                v.buildings_edited,
                v.buildings_added,
                v.trees_removed,
                v.trees_edited,
                v.trees_added,
                v.hedge_dropped,
                v.hedge_shrubs,
                v.warnings.len()
            ));
        }
    }
    let (mut building_count, mut building_triangles) = (0, 0);
    if let Some(set) = input.buildings.filter(|s| !s.drawn.is_empty() || !s.drawn2.is_empty()) {
        building_count = set.osm + set.lidar_only;
        let (houses, houses2);
        let (houses, houses2) = match input.photo_pack() {
            Some(pack) => {
                houses = pack.houses();
                houses2 = pack.houses2();
                (Some(&houses[..]), houses2.as_ref().map(|h| &h[..]))
            }
            None => (None, None),
        };
        building_triangles =
            write_buildings(set, houses, houses2, origin, &mut objects, &mut bank, &mut sections, &mut names)?;
        drawn_triangles += building_triangles;
        control.say(&format!(
            "{building_count} buildings ({} from LiDAR only; {} gabled, {} flat, {} of default height, {} colliding): {building_triangles} triangles",
            set.lidar_only, set.gabled, set.flat, set.defaulted, set.colliding
        ));
    }
    control.say(&format!("{drawn_triangles} drawn triangles"));

    let (collision_triangles, ids, maps) =
        collision_meshes(&collision, origin, &mut objects, &mut bank, &mut sections, &mut names, surfaces::weathers)?;
    // Far woods and tree lines, drawn only, after everything that is collision so no other name or number moves.
    if let (true, Some((placements, models)), Some(far), Some((image, _))) =
        (input.far_trees, input.trees, input.far_ground, input.ground_image)
    {
        let scene = crate::fartrees::Scene {
            line: &line,
            origin,
            placements,
            models,
            far,
            curve: curvature,
            image,
            near_per_pixel: options.near_per_pixel,
            reach: options.vista_half_width,
        };
        let (placed, triangles) =
            crate::fartrees::write(&scene, control, &mut (&mut objects, &mut bank, &mut sections, &mut names))?;
        drawn_triangles += triangles;
        control.say(&format!("far trees: {placed} placed, {triangles} triangles"));
    }
    // The grade's look-up table last, so the other textures keep their names with or without it.
    let grade = input.air.as_ref().and_then(|a| a.grade.as_ref()).map(|g| grade_texture(&mut bank, g)).transpose()?;
    let textures = bank.count;
    let grass_keys = match input.grass_fx {
        Some(extra) => {
            let mut keys = match meadow {
                Some(meadow) => {
                    let rect = meadow.rect();
                    let cover = bank.put(meadow.png()?, "png")?;
                    // With the ground's materials the tufts take the meadow material's own colours and no hue of the
                    // photo, so they blend into the grass texture under them.
                    let greens = meadow_greens.as_deref();
                    let tint = match greens {
                        Some(_) => None,
                        None => Some(bank.put(meadow.tint_png()?, "png")?),
                    };
                    let atlas = bank.put(crate::meadow::atlas_with(greens), "dds")?;
                    let local = [rect[0] - origin[0], rect[1] - origin[1], rect[2] - origin[0], rect[3] - origin[1]];
                    crate::meadow::section(&atlas, &cover, tint.as_deref(), local)
                }
                None => Vec::new(),
            };
            for (key, value) in extra.split(';').filter_map(|e| e.split_once('=')) {
                keys.retain(|(k, _)| k != key.trim());
                keys.push((key.trim().to_owned(), value.trim().to_owned()));
            }
            Some(keys)
        }
        None => None,
    };
    bank.finish()?;

    let write = |file: &str, text: String| ini::write(folder, file, text);
    write("objectlist.ini", objects.finish()?)?;
    write("materials.ini", ini::materials_ini(&names, &sections))?;
    write("mat.ini", ini::mat_ini(ids.len(), &maps))?;
    let length = input.finish - input.start;
    let mut comment = match input.ground_image {
        Some((_, credit)) => format!("Built locally from {}; ground colour: {credit}", input.source),
        None => format!("Built locally from {}", input.source),
    };
    if trees > 0 {
        comment = format!("{comment}; {}", treeset::CREDIT);
    }
    // The tree-set's CC-BY lines, where its models were drawn (the stage's trees were placed above).
    let tree_extra = input.trees.and_then(|(_, models)| models.tree_credit());
    if let Some(extra) = &tree_extra {
        comment = format!("{comment}; {extra}");
    }
    if building_count > 0 || input.barriers.is_some_and(|b| !b.is_empty()) {
        comment = format!("{comment}; {}", crate::osm::CREDIT);
    }
    // The survey's credit, for its poles or its fences and walls (`picc::barrier_ways` gives them negative ids).
    let survey_credit = input.poles.and_then(|s| s.credit.clone()).or_else(|| {
        input.barriers.is_some_and(|b| b.iter().any(|w| w.id < 0)).then(|| crate::picc::CREDIT.to_string())
    });
    if let Some(credit) = &survey_credit {
        comment = format!("{comment}; {credit}");
    }
    let info = ini::TrackInfo {
        name: &input.title,
        physics,
        author: "OpenStreetMap contributors, SPW",
        version: "rbr-track-maker local build",
        length_km: length / 1000.,
        comment: &comment,
        splashscreen: None,
        country: input.country,
        place: input.place,
        circuit: false,
    };
    write("track.ini", format!("{}weather_good={GOOD_WEATHER}\n", info.ini()))?;
    let mut settings = match input.air.as_ref() {
        Some(air) => air.settings(grade.as_deref()),
        None => SETTINGS_INI.into(),
    };
    if let Some(keys) = grass_keys {
        settings += "\n[ReRbrGrass]\n";
        for (key, value) in keys {
            settings += &format!("{key}={value}\n");
        }
    }
    write("settings.ini", settings)?;
    let at: Vec<f64> = (0..line.points.len()).map(|i| i as f64 * 2.5).collect();
    write("driveline.ini", ini::driveline_ini(&line.points, &at, origin, false))?;
    let called = pacenotes::notes(&line.points, &line.at, start, finish);
    write("pacenotes.ini", ini::stage_notes(false, (start, finish, line.length()), std::iter::empty(), &called))?;
    write("spawn.ini", ini::spawn_ini(spawn, heading, origin))?;
    // A rally's tapes and nets as the renderer's cloth fence lines, its people for the renderer's figures; a build
    // without them leaves none from an earlier one.
    let sidecar = |file: &str, bytes: Option<Vec<u8>>| {
        let path = folder.join(file);
        match bytes {
            Some(bytes) => std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display())),
            None => std::fs::remove_file(&path).or_else(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(format!("{}: {e}", path.display()))
                }
            }),
        }
    };
    sidecar(crate::rally::FNC_FILE, (!hand.rally.is_empty()).then(|| crate::rally::fnc(&hand.rally, origin)))?;
    let figures = street.as_ref().map_or(&[][..], |d| &d.crowd[..]);
    sidecar(crate::rally::CROWD_FILE, (!figures.is_empty()).then(|| crate::rally::crowd_json(figures, origin)))?;
    let mut tree_credit = (trees > 0).then(|| treeset::CREDIT.to_string());
    if let Some(extra) = tree_extra {
        tree_credit = Some(tree_credit.map_or(extra.clone(), |c| format!("{c}; {extra}")));
    }
    // The full placement dump (`--objects`): everything placed, after every filter, edit and clearing.
    if options.dump_objects {
        dump.buildings.extend(input.building_dump.unwrap_or(&[]).iter().cloned());
        if let Some((placements, _)) = input.trees {
            dump.trees.extend(placements.iter().map(crate::authoring::tree_row));
        }
        let barrier_kind = |k: osm::Barrier| match k {
            osm::Barrier::Wall => "wall",
            osm::Barrier::RetainingWall => "retaining",
            osm::Barrier::CityWall => "city",
            osm::Barrier::Fence => "fence",
            osm::Barrier::Hedge => "hedge",
            osm::Barrier::GuardRail => "guardrail",
        };
        dump.barriers.extend(
            barrier_ways.iter().map(|w| crate::authoring::barrier_row(w.id, barrier_kind(w.kind), &w.line, w.height)),
        );
        dump.rails.extend(
            listed_clipped.iter().map(|(r, w)| crate::authoring::rail_row(r.from, r.to, r.right, r.yellow, &w.line)),
        );
        dump.fences
            .extend(fence_lines.iter().map(|(f, l)| crate::authoring::fence_row(f.from, f.to, f.right, f.concrete, l)));
        if let Some(a) = input.edits {
            let fence_detail = |f: &rbr_stage_edits::Fence| match f.kind {
                rbr_stage_edits::FenceType::WoodPostWire => "wood posts, wire",
                rbr_stage_edits::FenceType::ConcretePostWire => "concrete posts, wire",
                rbr_stage_edits::FenceType::Mesh => "mesh",
                rbr_stage_edits::FenceType::Picket => "picket",
                rbr_stage_edits::FenceType::PostRail => "post and rail",
                rbr_stage_edits::FenceType::Tape => "electric tape",
                rbr_stage_edits::FenceType::Bars => "tubular bars",
                rbr_stage_edits::FenceType::RallyTape => "rally tape",
                rbr_stage_edits::FenceType::Net => "rally net",
            };
            let wall_detail = |w: &rbr_stage_edits::Wall| match w.kind {
                rbr_stage_edits::WallType::Drystone => "drystone",
                rbr_stage_edits::WallType::MortaredStone => "mortared stone",
                rbr_stage_edits::WallType::Concrete => "concrete",
                rbr_stage_edits::WallType::Rendered => "rendered",
            };
            dump.edit_lines.extend(a.edits.fences.iter().enumerate().map(|(i, f)| {
                crate::authoring::edit_line_row("fences", i, &f.line, &format!("{} {:.2} m", fence_detail(f), f.height))
            }));
            dump.edit_lines.extend(a.edits.walls.iter().enumerate().map(|(i, w)| {
                crate::authoring::edit_line_row("walls", i, &w.line, &format!("{} {:.2} m", wall_detail(w), w.height))
            }));
        }
        if let Some(street) = &street {
            dump.props.extend(
                street
                    .placed
                    .iter()
                    .zip(&street.placed_pos)
                    .zip(&street.placed_yaw)
                    .zip(&street.exact)
                    .map(|(((k, p), y), x)| crate::authoring::prop_row(*k, p[0], p[1], *y, *x)),
            );
            dump.lamps.extend(street.lamp_pos.iter().map(|p| crate::authoring::lamp_row(p[0], p[1])));
        }
        dump.models.extend(substituted.iter().map(|p| crate::authoring::model_row(&p.id, p.e, p.n, p.yaw, p.scale)));
        if let Some(set) = pole_set {
            let near = |e: f64, n: f64| nearest(&road_line, e, n).0 <= OVERHEAD_REACH;
            dump.poles.extend(
                set.poles.iter().filter(|p| near(p.e, p.n)).map(|p| crate::authoring::pole_row(p.e, p.n, p.height)),
            );
            dump.pylons.extend(
                set.pylons
                    .iter()
                    .filter(|p| near(p.e, p.n))
                    .map(|p| crate::authoring::pylon_row(p.e, p.n, p.height, p.axis, p.base, &p.arms)),
            );
            dump.wires.extend(
                set.wires.iter().filter(|w| w.iter().any(|p| near(p[0], p[1]))).map(|w| {
                    serde_json::Value::Array(w.iter().map(|p| serde_json::json!([p[0], p[1], p[2]])).collect())
                }),
            );
        }
    }
    let mut provenance = serde_json::json!({
        "source": input.source, "origin": origin, "physics": physics, "length_m": length,
        "start_m": start, "finish_m": finish, "ground_half_width_m": options.ground_half_width,
        "collision_half_width_m": options.collision_half_width,
        "fine_half_width_m": options.fine_half_width,
        "vista_half_width_m": options.vista_half_width,
        "road_surface": options.road_surface, "ground_surface": options.ground_surface,
        "drawn_triangles": drawn_triangles, "vista_triangles": vista.len(), "far_triangles": far_ring.len(), "collision_triangles": collision_triangles,
        "road_triangles": road.len(), "textures": textures, "pacenotes": called.len(),
        "missing_ground_points": missing, "ground_images": ground_images,
        "ground_image_credit": input.ground_image.map(|(_, credit)| credit),
        "trees": trees, "tree_card_triangles": tree_triangles,
        "tree_credit": tree_credit,
        "buildings": building_count, "building_triangles": building_triangles,
        "building_credit": (building_count > 0 || input.barriers.is_some_and(|b| !b.is_empty())).then_some(crate::osm::CREDIT),
    });
    if let Some(credit) = survey_credit {
        provenance["survey_credit"] = credit.into();
    }
    if let Some(applied) = input.edits {
        provenance["edits"] = serde_json::json!({
            "file": applied.file, "props": edit_props,
            "removed": {
                "trees": applied.trees, "shrubs": applied.shrubs, "grass": grass_dropped,
                "props": street.as_ref().map_or(0, |p| p.dropped),
            },
        });
        let v = &applied.v2;
        let e = applied.edits;
        if !v.is_empty() || !(e.hedges.is_empty() && e.patches.is_empty() && e.fences.is_empty() && e.walls.is_empty())
        {
            provenance["edits"]["v2"] = serde_json::json!({
                "buildings": {"removed": v.buildings_removed, "edited": v.buildings_edited, "added": v.buildings_added},
                "trees": {"removed": v.trees_removed, "edited": v.trees_edited, "added": v.trees_added},
                "hedges": {
                    "count": applied.edits.hedges.len(), "shrubs_dropped": v.hedge_dropped, "shrubs": v.hedge_shrubs,
                },
                "patches": applied.edits.patches.len(),
                "fences": applied.edits.fences.len(),
                "walls": applied.edits.walls.len(),
                "warnings": v.warnings,
            });
        }
    }
    if let Some(s) = input.s_offset {
        provenance["s_offset"] = serde_json::json!(s);
    }
    let mut all_credits: Vec<&propmodel::Credit> =
        model_props.as_ref().map_or_else(Vec::new, |m| m.credits.iter().collect());
    all_credits.extend(tex_credits.iter());
    all_credits.sort_by(|a, b| a.id.cmp(&b.id));
    all_credits.dedup_by(|a, b| a.id == b.id);
    if !all_credits.is_empty() {
        provenance["prop_credits"] = serde_json::json!(all_credits
            .iter()
            .map(|c| serde_json::json!({"id": c.id, "licence": c.licence, "credit": c.credit, "url": c.url}))
            .collect::<Vec<_>>());
    }
    if !face_codes.is_empty() {
        provenance["sign_faces"] = serde_json::json!(face_codes);
    }
    if let Some(tint) = road_tint {
        provenance["road_texture_tint"] = serde_json::json!(tint);
    }
    if let Some(dir) = input.mud_detail {
        provenance["mud_detail"] = serde_json::json!(dir.display().to_string());
    }
    if let Some((l, _)) = look {
        provenance["road_look"] = serde_json::json!({"sections": l.sections.len(), "markings": l.markings.len(), "variants": variants.len(), "paint_triangles": marks.len()});
        if l.has_detail() {
            provenance["road_detail"] = serde_json::json!({
                "mouths": aprons.len(),
                "dirt_triangles": aprons.iter().map(|(_, t)| t.len()).sum::<usize>(),
                "damp": damps.len(),
                "damp_triangles": damps.iter().map(|(_, t)| t.len()).sum::<usize>(),
                "tracks": l.surface.tracks,
                "leaves": l.surface.leaves,
                "grain": l.surface.grain,
                "normal": l.finish.normal,
                "sheen": l.finish.sheen,
            });
        }
    }
    ini::write_provenance(folder, BUILD_FILE, &provenance)?;
    control.say("validating BTB collision cells");
    let stats = check_cells(folder)?;
    control.say(&format!("{} cells, largest {}/65536 vertices", stats.cells, stats.max_vertices));
    Ok(Report {
        folder: folder.to_owned(),
        length,
        physics,
        drawn_triangles,
        vista_triangles: vista.len(),
        far_triangles: far_ring.len(),
        collision_triangles,
        max_cell_vertices: stats.max_vertices,
        ground_images,
        trees,
        tree_triangles,
        buildings: building_count,
        building_triangles,
        objects: options.dump_objects.then(|| crate::authoring::dump_json(&dump)),
    })
}

/// The buildings' meshes, one per scenery cell, on a palette texture: the triangles written. Rendered houses and
/// boarded sheds (`drawn2`, empty without the surf pack) go on a second material sharing the palette texture.
#[allow(clippy::too_many_arguments)]
fn write_buildings(
    set: &buildings::Set,
    houses: Option<&[(std::path::PathBuf, f32)]>,
    houses2: Option<&[(std::path::PathBuf, f32)]>,
    origin: [f64; 2],
    objects: &mut Objects,
    bank: &mut TextureZip,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<usize, String> {
    // The detail look fills its own swatches; without it the palette is the old one, byte for byte.
    let picture = if set.detail {
        let (w, h, rgba) = buildings::palette_with_tones(&set.extra, &set.tones);
        rbr_image::encode(false, w, h, rgba)
    } else {
        let (w, h, rgba) = buildings::palette_with(&set.extra);
        rbr_image::encode(false, w, h, rgba)
    };
    let mut n = write_photo_layers_at(
        "buildings",
        picture.clone(),
        &set.drawn,
        &set.layers,
        houses,
        TREE_LOD,
        origin,
        objects,
        bank,
        sections,
        names,
    )?;
    if !set.drawn2.is_empty() {
        n += write_photo_layers_at(
            "buildings2",
            picture,
            &set.drawn2,
            &set.layers2,
            houses2,
            TREE_LOD,
            origin,
            objects,
            bank,
            sections,
            names,
        )?;
    }
    Ok(n)
}

/// Triangles with photo layers from resolved photo folders over a picture, one mesh per scenery cell: the triangles
/// written. Without `photos` the picture alone.
#[allow(clippy::too_many_arguments)]
fn write_photo_layers_at(
    label: &str,
    picture: Vec<u8>,
    drawn: &[Triangle],
    corners: &[Corners],
    photos: Option<&[(std::path::PathBuf, f32)]>,
    reach: f64,
    origin: [f64; 2],
    objects: &mut Objects,
    bank: &mut TextureZip,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<usize, String> {
    let texture = bank.put(picture, "dds")?;
    let name = format!("tm\\{label}");
    let layers = match photos {
        Some(photos) => Some(detail::surfaces_at(bank, &texture, photos)?),
        None => None,
    };
    let shaded = layers.is_some();
    materials::section_with(sections, &name, &texture, false, &materials::Extras { layers, ..Default::default() });
    names.push(name.clone());
    let mut cells = BTreeMap::<(i64, i64), Builder>::new();
    for (t, corner) in drawn.iter().zip(corners) {
        let cell =
            |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - origin[k]) / SCENERY_CELL).floor() as i64;
        cells
            .entry((cell(0), cell(1)))
            .or_insert_with(|| if shaded { Builder::shaded(DETAIL_PERIOD as f32) } else { Builder::default() })
            .add(t, shaded.then_some(corner), origin, true);
    }
    let entries = format!("LODIn=0\nLODOut={reach}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n");
    let mut triangles = 0;
    for builder in cells.values() {
        mesh(objects, builder, &name, "identity", &entries)?;
        triangles += builder.triangles.len();
    }
    Ok(triangles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicBool, Arc};

    #[test]
    fn the_forest_floors_litter_comes_in_past_its_short_strip_and_the_verges_metres_out() {
        // The floor under dense crowns: grass for the first 0.1 m, litter whole from 0.5 m and its patches to the asphalt;
        // beside lighter ones a continuous strip, no patches; the verge look's grass to 1.2 m and more.
        let (dense, light) = (Some(0.1), Some(0.2));
        assert_eq!((verge_litter(0.05, dense, Some(0.)), verge_litter(0.5, dense, None)), (0., 1.));
        assert!(verge_litter(0.3, dense, None) > 0.2);
        assert_eq!((verge_litter(0.2, light, None), verge_litter(0.6, light, None)), (0., 1.));
        assert!(litter_patches(dense) && !litter_patches(light) && litter_patches(None));
        assert_eq!((verge_litter(1.1, None, Some(0.)), verge_litter(0.7, None, None)), (0., 0.));
        assert_eq!((verge_litter(3., None, Some(0.)), verge_litter(1.5, None, Some(1.5))), (1., 1.));
    }

    #[test]
    fn where_a_forest_floor_ends_its_ground_blends_into_the_grass_by_its_share() {
        // Whole and none ask one side only (an open side reads as before); between, linear.
        let unasked = || -> f64 { panic!("asked") };
        assert_eq!((mix(1., || 0.3, unasked), mix(0., unasked, || 0.7)), (0.3, 0.7));
        assert!((mix(0.25, || 1., || 0.) - 0.25).abs() < 1e-12);
        // Halfway along the seam the litter 0.4 m out is between the floor's (whole past its strip) and the verge's (none).
        let at = |share: f64| mix(share, || verge_litter(0.7, Some(0.2), None), || verge_litter(0.7, None, None));
        assert_eq!((at(1.), at(0.)), (1., 0.));
        assert!((at(0.5) - 0.5).abs() < 1e-12);
    }

    const X0: f64 = 700_000.;
    const Y0: f64 = 600_000.;
    const RADIUS: f64 = 12.;

    fn plane(x: f64, y: f64) -> Option<f64> {
        Some(100. + 0.05 * (x - 0.) + 0.02 * (y - 0.) - 0.05 * X0 - 0.02 * Y0)
    }

    /// Two straights of 281 m joined by a 180° hairpin, 600 m in all, at (700000, 600000), 5 m wide.
    fn hairpin() -> Line {
        let straight = (600. - std::f64::consts::PI * RADIUS) / 2.;
        let mut points = Vec::new();
        let mut s = 0.;
        while s < straight {
            points.push([X0 + s, Y0, 0.]);
            s += 2.;
        }
        for k in 0..=36 {
            let a = -std::f64::consts::FRAC_PI_2 + f64::from(k) * std::f64::consts::PI / 36.;
            points.push([X0 + straight + RADIUS * a.cos(), Y0 + RADIUS + RADIUS * a.sin(), 0.]);
        }
        let mut s = 0.;
        while s < straight {
            points.push([X0 + straight - s, Y0 + 2. * RADIUS, 0.]);
            s += 2.;
        }
        let n = points.len();
        Line::new(points, vec![5.; n])
    }

    fn options(name: &str) -> Options {
        let out = std::env::temp_dir().join(format!("rbr-track-maker-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        Options {
            control: Control::new(|_| {}, Arc::new(AtomicBool::new(false))),
            ground_half_width: 90.,
            collision_half_width: 30.,
            ..Options::new(out, "TM_test".into())
        }
    }

    fn input<'a>(ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync)) -> Input<'a> {
        let line = hairpin();
        let finish = line.length() - 60.;
        Input {
            line,
            paved: None,
            start: 60.,
            finish,
            ground,
            bridges: &[],
            bare: None,
            far_ground: None,
            ground_image: None,
            trees: None,
            felled: &[],
            poles: None,
            buildings: None,
            building_dump: None,
            barriers: None,
            rails: &[],
            fences: &[],
            props: None,
            edits: None,
            s_offset: None,
            model_props: None,
            sign_faces: None,
            rally_art: None,
            side_roads: &[],
            borders: &[],
            yards: None,
            tracks: &[],
            verge_grass: false,
            verge_strips: false,
            rally_figures: false,
            lod_reach: 1.,
            road_texture: None,
            road_look: None,
            gutters: None,
            pavement: None,
            ground_detail: None,
            woods_detail: None,
            surf_ground: None,
            surf_woods: None,
            ground_material: None,
            tuft_cards: None,
            mud_detail: None,
            rock: None,
            ground_grade: None,
            far_grade: None,
            air: None,
            grass_fx: None,
            ground_class: None,
            landuse: None,
            title: "Test".into(),
            source: "a synthetic plane".into(),
            country: Some("BE"),
            place: Some([50.4, 5.75]),
            near_mesh: false,
            far_trees: false,
            tree_scatter: false,
            bank_props: false,
        }
    }

    #[test]
    fn trees_are_drawn_as_cards_only_on_the_stage_ground() {
        let options = options("trees");
        let models = treeset::synthetic();
        let line = hairpin();
        // A tree every 25 m, 25 m to the left of the line, a conifer or a broadleaf, 15 m tall; three far outside.
        let mut placements: Vec<TreePlacement> = (0..(line.length() / 25.) as usize)
            .map(|i| {
                let (p, _) = line.sample(i as f64 * 25.);
                TreePlacement {
                    e: p[0] + 25.,
                    n: p[1],
                    ground_z: 0.,
                    height: 15.,
                    crown_radius: 2.,
                    kind: if i % 2 == 0 { crate::trees::Kind::Conifer } else { crate::trees::Kind::Broadleaf },
                    fill: false,
                    cover: Default::default(),
                    species: Default::default(),
                    source: crate::trees::Source::Lidar,
                    hand_kind: false,
                    leaves: None,
                }
            })
            .collect();
        let first = placements[0];
        placements.extend((0..3).map(|i| TreePlacement { e: 90_000. + f64::from(i), ..first }));
        let input = Input { trees: Some((&placements, &models)), ..input(&plane) };
        let report = build(&input, &options).unwrap();
        assert!(report.trees >= 10 && report.trees <= placements.len() - 3, "{}", report.trees);
        assert_eq!(report.tree_triangles, report.trees * 8);
        let provenance: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(report.folder.join(BUILD_FILE)).unwrap()).unwrap();
        assert_eq!(provenance["trees"], report.trees);
        assert!(provenance["tree_credit"].as_str().unwrap().contains("Poly Haven"));
        // Cards only: no instanced placements are written.
        let objects = std::fs::read(report.folder.join("Objects.zip")).unwrap();
        assert!(!objects.windows(5).any(|w| w == b"tree_"), "a tree model or placement was written");
        let _ = std::fs::remove_dir_all(report.folder.parent().unwrap());
    }

    #[test]
    fn a_tilted_plane_with_a_hairpin_writes_a_stage_whose_cells_check() {
        let options = options("plane");
        let input = input(&plane);
        let report = build(&input, &options).unwrap();
        assert_eq!(report.physics, "tarmac");
        assert!(report.drawn_triangles > 0 && report.max_cell_vertices > 0);
        let read = |file: &str| std::fs::read_to_string(report.folder.join(file)).unwrap();
        // The provenance's origin, and the driveline on the plane to the centimetre.
        let provenance: serde_json::Value = serde_json::from_str(&read(BUILD_FILE)).unwrap();
        let origin: Vec<f64> = provenance["origin"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let keys: Vec<Vec<f64>> = read("driveline.ini")
            .lines()
            .filter(|l| l.starts_with('K'))
            .map(|l| l.split('=').nth(1).unwrap().split(',').map(|v| v.trim().parse().unwrap()).collect())
            .collect();
        assert!(keys.len() > 200);
        for k in &keys {
            let z = plane(k[0] + origin[0], k[1] + origin[1]).unwrap();
            assert!((k[2] - z).abs() < 0.05, "{} vs {z}", k[2]);
        }
        // Both surfaces are in collision.
        let mat = read("mat.ini");
        assert!(mat.contains("data0=37 37") && mat.contains("113"), "{mat}");
        let notes = read("pacenotes.ini");
        assert!(notes.contains("type=21\nflag=0\ndistance=50.0000"), "{notes}");
        assert!(notes.contains("type=22\nflag=0\ndistance="));
        assert!(read("track.ini").contains("countrycode=BE\n"));
        assert!(read("track.ini").contains("weather_good=41O_M_norain_lightcloud\n"));
        // A second build only replaces with `replace`.
        assert!(build(&input, &options).is_err());
        assert!(build(&input, &Options { replace: true, ..options }).is_ok());
        let _ = std::fs::remove_dir_all(report.folder.parent().unwrap());
    }

    #[test]
    fn a_bridge_is_a_causeway_to_the_car_and_a_deck_with_parapets_to_the_eye() {
        use crate::bridge;
        // The plane with a stream across both straights: 4 m deep, 20 m wide, 100 m along.
        let valley = |x: f64, y: f64| plane(x, y).map(|z| z - (4. - (x - X0 - 100.).abs() * 0.4).max(0.));
        let bridges = bridge::find(&hairpin(), &valley);
        // The hairpin's two straights, 24 m apart, both cross it.
        assert_eq!(bridges.len(), 2, "{bridges:?}");
        let raised = |x: f64, y: f64| valley(x, y).map(|g| bridge::height(&bridges, x, y, g));
        let run = |name: &str, with: bool| {
            let options = options(name);
            let mut i = input(&raised);
            if with {
                i.bridges = &bridges;
                i.bare = Some(&valley);
            }
            let report = build(&i, &options).unwrap();
            let materials = std::fs::read_to_string(report.folder.join("materials.ini")).unwrap();
            let _ = std::fs::remove_dir_all(&options.out);
            (report, materials)
        };
        let ((with, with_materials), (without, without_materials)) = (run("deck-on", true), run("deck-off", false));
        // The parapets add collision faces; the deck its own material and faces; nothing else changes the ground's.
        assert!(with.collision_triangles > without.collision_triangles + 100);
        assert!(with.drawn_triangles > without.drawn_triangles);
        assert!(with_materials.contains("[tm\\2]") && !without_materials.contains("[tm\\2]"));
    }

    #[test]
    fn the_ground_stays_within_its_half_width_and_skips_missing_terrain() {
        let line = hairpin();
        let near = |p: [f64; 3]| {
            (0..=600).any(|s| {
                let q = line.sample(f64::from(s)).0;
                (p[0] - q[0]).hypot(p[1] - q[1]) <= 90. + 6.
            })
        };
        let (fine, coarse) = ground_triangles(&line, &plane, 90., 30., 30., 0., 113, [X0, Y0], &[]);
        assert!(!fine.is_empty() && !coarse.is_empty());
        assert!(fine.iter().chain(&coarse).flat_map(|t| t.pos).all(near));
        // Winding clockwise from above, normals up.
        assert!(fine.iter().all(|t| t.normal()[2] < 0.) && fine.iter().all(|t| t.normal[0][2] > 0.));
        // A patch of missing terrain beside the road leaves cells out.
        let hole = |x: f64, y: f64| {
            (!((X0 + 100. ..X0 + 120.).contains(&x) && (Y0 + 10. ..Y0 + 20.).contains(&y)))
                .then(|| plane(x, y))
                .flatten()
        };
        let (holed, _) = ground_triangles(&line, &hole, 90., 30., 30., 0., 113, [X0, Y0], &[]);
        assert!(holed.len() < fine.len());
        // A side road beyond the fine band has 1 m cells about it (within the collision's reach only).
        let (fine_band, collision) = (10., 60.);
        let (a, _) = ground_triangles(&line, &plane, 90., collision, fine_band, 0., 113, [X0, Y0], &[]);
        let start = line.sample(300.).0;
        let way = Line::new(vec![[start[0], start[1] + 15., 0.], [start[0], start[1] + 45., 0.]], vec![4.; 2]);
        let (b, _) = ground_triangles(&line, &plane, 90., collision, fine_band, 0., 113, [X0, Y0], &[way]);
        let small = |t: &&Triangle| (t.pos[0][0] - t.pos[1][0]).hypot(t.pos[0][1] - t.pos[1][1]) < 1.5;
        let on_way = |t: &&Triangle| (t.pos[0][0] - start[0]).abs() < 2. && (t.pos[0][1] - start[1] - 30.).abs() < 10.;
        assert!(!a.iter().filter(on_way).any(|t| small(&t)) && b.iter().filter(on_way).filter(small).count() > 20);
        let missing = |t: &Triangle| {
            t.pos.iter().any(|p| (X0 + 100. ..X0 + 120.).contains(&p[0]) && (Y0 + 10. ..Y0 + 20.).contains(&p[1]))
        };
        assert!(!holed.iter().any(missing));
        // The whole build copes as long as the road has ground.
        let options = options("hole");
        let report = build(&input(&hole), &options).unwrap();
        assert!(report.collision_triangles > 0);
        let _ = std::fs::remove_dir_all(&options.out);
        // A road without ground fails and leaves nothing.
        let none = |_: f64, _: f64| None;
        let options = self::options("none");
        assert!(build(&input(&none), &options).is_err());
        assert!(!options.out.join(&options.name).exists());
        let _ = std::fs::remove_dir_all(&options.out);
    }

    /// The distance from `p` to the nearest point of `line` sampled every half metre.
    fn distance_to(line: &Line, p: [f64; 3]) -> f64 {
        (0..=(line.length() * 2.) as usize)
            .map(|k| line.sample(k as f64 / 2.).0)
            .map(|q| (p[0] - q[0]).hypot(p[1] - q[1]))
            .fold(f64::MAX, f64::min)
    }

    #[test]
    fn a_face_beside_the_band_stays_under_it() {
        let flat = |pos| Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
        let band = [flat([[0., 0., 0.], [4., 0., 0.], [0., 4., 0.]]), flat([[4., 0., 0.], [4., 4., 0.], [0., 4., 0.]])];
        let grid = Grid::new(band.iter().collect(), 4.);
        // A bank: one corner settled on the band, two on the terrain 8 cm up outside it.
        let mut face = flat([[1., 1., 0.], [-1., 1., 0.08], [1., -1., 0.08]]);
        keep_under_band(&mut face, [true, false, false], &grid);
        assert!(face.pos[1][2] < 0.08 && face.pos[2][2] < 0.08 && face.pos[0][2] <= 0.);
        for (u, v) in [(0.25, 0.25), (0.1, 0.4), (0.4, 0.1)] {
            let z: f64 = (0..3).map(|c| [1. - u - v, u, v][c] * face.pos[c][2]).sum();
            assert!(z <= 1e-9, "{z}");
        }
    }

    #[test]
    fn the_ribbon_lies_within_the_width_two_centimetres_over_the_surface() {
        let mut line = hairpin();
        for p in &mut line.points {
            p[2] = plane(p[0], p[1]).unwrap();
        }
        let (fine, _) = ground_triangles(&line, &plane, 90., 30., 30., 0., 113, [X0, Y0], &[]);
        let grid = Grid::new(fine.iter().collect(), 4.);
        let triangles = ribbon(&line, &Line { width: vec![0.; line.points.len()], ..line.clone() }, &grid, UV_PERIOD);
        assert!(triangles.len() > 600 * 4 * 2 - 100);
        for t in &triangles {
            assert!(t.normal()[2] < 0. && t.normal.iter().all(|n| n[2] > 0.9));
            for (p, uv) in t.pos.iter().zip(t.uv) {
                assert!(distance_to(&line, *p) <= 2.5 + 1e-6, "{p:?}");
                let lift = p[2] - plane(p[0], p[1]).unwrap();
                assert!((lift - 0.02).abs() < 1e-3, "{lift}");
                assert!((-1e-6..=1. + 1e-6).contains(&uv[0]) && uv[1] < 64. + 150.);
            }
        }
        // The hairpin's centre line is 12 m round: a 30 m wide road there keeps its inner side within 0.75 of that.
        let wide = Line::new(line.points.clone(), vec![30.; line.points.len()]);
        let triangles = ribbon(&wide, &Line { width: vec![0.; wide.points.len()], ..wide.clone() }, &grid, UV_PERIOD);
        assert!(triangles.iter().all(|t| t.normal()[2] < 0.), "a section turned over");
        let centre = [X0 + (600. - std::f64::consts::PI * RADIUS) / 2., Y0 + RADIUS];
        let inner = triangles.iter().flat_map(|t| t.pos).map(|p| (p[0] - centre[0]).hypot(p[1] - centre[1]));
        let inner = inner.fold(f64::MAX, f64::min);
        assert!(inner >= RADIUS * 0.25 - 0.1, "{inner}");
    }

    #[test]
    fn a_side_road_lies_on_the_surface_with_the_road_id_and_no_step_at_its_edges() {
        let mut line = hairpin();
        for p in &mut line.points {
            p[2] = plane(p[0], p[1]).unwrap();
        }
        let (fine, _) = ground_triangles(&line, &plane, 90., 30., 30., 0., 113, [X0, Y0], &[]);
        let grid = Grid::new(fine.iter().collect(), 4.);
        // A 4 m wide side road leaving the first straight northwards from its edge at x = X0 + 100.
        let points: Vec<[f64; 2]> = (0..=45).map(|k| [X0 + 100., Y0 + 2.5 + f64::from(k)]).collect();
        let road = crate::osmroads::SideRoad {
            way: 1,
            class: "residential".into(),
            points,
            width: 4.,
            shift: 0.,
            solid: 46,
            branch: false,
            open: false,
            follows: None,
            crosses: None,
        };
        let drawn = crate::sideroads::build(
            &[road],
            &[],
            &line,
            &grid,
            &grid,
            &Line { width: vec![0.; line.points.len()], ..line.clone() },
            UV_PERIOD,
            7,
        );
        assert!(
            drawn.drawn.len() > 80
                && drawn.collision.len() + 40 >= drawn.drawn.len()
                && drawn.collision.len() < drawn.drawn.len()
        );
        assert!(drawn.collision.iter().all(|t| t.material == Some(7)));
        for t in &drawn.collision {
            for p in &t.pos {
                let lift = p[2] - plane(p[0], p[1]).unwrap();
                assert!((-1e-6..=0.0101).contains(&lift), "the strip is 0-1 cm over the surface: {lift}");
            }
        }
        // Drawn: 2 cm over the surface beyond the sunk first metre, which lies at the surface.
        for t in &drawn.drawn {
            for p in t.pos {
                let lift = p[2] - plane(p[0], p[1]).unwrap();
                assert!(lift > -1e-6 && lift < 0.0201, "{lift}");
                if p[1] > Y0 + 2.5 + 1.5 {
                    assert!((lift - 0.02).abs() < 1e-3, "{lift}");
                }
            }
        }
        // It narrows towards its end and flares at its mouth.
        let width_at = |y: f64| {
            let xs: Vec<f64> =
                drawn.drawn.iter().flat_map(|t| t.pos).filter(|p| (p[1] - y).abs() < 0.01).map(|p| p[0]).collect();
            xs.iter().copied().fold(f64::MIN, f64::max) - xs.iter().copied().fold(f64::MAX, f64::min)
        };
        let (mouth, middle, end) = (width_at(Y0 + 3.5), width_at(Y0 + 25.5), width_at(Y0 + 47.5));
        assert!(mouth > middle + 0.5 && end < middle - 0.5 && (middle - 4.).abs() < 0.05, "{mouth} {middle} {end}");
    }

    #[test]
    fn a_shifted_road_lies_about_its_middle_in_the_ribbon_and_on_the_collision() {
        let line = Line::new((0..=40).map(|i| [f64::from(i) * 2., 0., 0.]).collect(), vec![2.; 41]);
        let shift = Line { width: vec![1.5; 41], ..line.clone() };
        let (fine, _) = ground_triangles(&line, &plane, 90., 30., 30., 0., 113, [X0, Y0], &[]);
        let triangles = ribbon(&line, &shift, &Grid::new(fine.iter().collect(), 4.), UV_PERIOD);
        let across: Vec<f64> =
            triangles.iter().flat_map(|t| t.pos).filter(|p| (10. ..70.).contains(&p[0])).map(|p| p[1]).collect();
        let (lo, hi) =
            (across.iter().copied().fold(f64::MAX, f64::min), across.iter().copied().fold(f64::MIN, f64::max));
        assert!((lo - 0.5).abs() < 1e-6 && (hi - 2.5).abs() < 1e-6, "{lo} {hi}");
        let side = Roadside::new(&line, &shift);
        assert!(side.on_road([40., 2.4], 0.) && side.on_road([40., 0.6], 0.));
        assert!(!side.on_road([40., 0.4], 0.) && !side.on_road([40., 2.6], 0.) && !side.on_road([40., -0.5], 0.));
    }

    #[test]
    fn hand_listed_signs_place_with_room_and_warn_without() {
        use crate::props::{self, Kind, Listed, Shape, Sign, Symbol, Tint};
        // A straight 600 m road along x, `from` 60 m on as the build passes it.
        let line = Line::new((0..=60).map(|i| [f64::from(i) * 10., 0., 0.]).collect(), vec![5.; 61]);
        let shift = || Line { width: vec![0.; 61], ..line.clone() };
        let sign = |s: f64| Listed {
            s,
            right: true,
            off: 3.,
            kind: Kind::Sign(Sign { shape: Shape::Rect, tint: Tint::White, symbol: Symbol::None, code: None }),
        };
        let run = |listed: Vec<Listed>, road: &Line, ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync)| {
            let pi = props::Input { nodes: Vec::new(), chevrons: Vec::new(), listed };
            let full = input(ground);
            street_props(&pi, &full, &line, 60., road, &shift(), 7)
        };
        let flat = |_: f64, _: f64| Some(10.);
        let road = Line { width: vec![5.; 61], ..line.clone() };
        // Room off the strip: placed, no warning.
        let (drawn, _, warnings) = run(vec![sign(300.)], &road, &flat);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(drawn.placed, [sign(300.).kind]);
        assert!(drawn.placed_exact.is_empty());
        // A road 200 m wide: no room within the 20 m search, a warning naming the sign.
        let wide = Line { width: vec![200.; 61], ..line.clone() };
        let (drawn, _, warnings) = run(vec![sign(300.)], &wide, &flat);
        assert!(drawn.placed.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("sign at s 300") && warnings[0].contains("no room"), "{}", warnings[0]);
        // No ground under it: a warning too.
        let (drawn, _, warnings) = run(vec![sign(300.)], &road, &|_: f64, _: f64| None);
        assert!(drawn.placed.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("sign at s 300") && warnings[0].contains("no ground"), "{}", warnings[0]);
        // Outside the piece's line: silent (normal scoping, not a drop).
        let (drawn, _, warnings) = run(vec![sign(9_999.)], &road, &flat);
        assert!(drawn.placed.is_empty() && warnings.is_empty());
    }

    #[test]
    fn the_fine_and_coarse_ground_leave_no_open_edge_but_the_outer_one() {
        let line = hairpin();
        let (fine, coarse) = ground_triangles(&line, &plane, 90., 30., 30., 0., 113, [X0, Y0], &[]);
        let mut edges = HashMap::<[(i64, i64); 2], usize>::new();
        let key = |p: [f64; 3]| (p[0].round() as i64, p[1].round() as i64);
        for t in fine.iter().chain(&coarse) {
            for k in 0..3 {
                let (a, b) = (key(t.pos[k]), key(t.pos[(k + 1) % 3]));
                *edges.entry(if a < b { [a, b] } else { [b, a] }).or_default() += 1;
            }
        }
        let open: Vec<_> = edges.iter().filter(|(_, n)| **n == 1).map(|(e, _)| *e).collect();
        assert!(!open.is_empty());
        for [a, b] in open {
            let mid = [(a.0 + b.0) as f64 / 2., (a.1 + b.1) as f64 / 2., 0.];
            assert!(distance_to(&line, mid) > 80., "open edge {a:?}-{b:?} at {} m", distance_to(&line, mid));
        }
    }

    #[test]
    fn the_far_ring_starts_under_the_vista_and_falls_with_the_earth() {
        let line = hairpin();
        let (ring, size) = far_triangles(&line, &plane, 6000., 113, [X0, Y0]);
        assert!(ring.len() > 1000 && FAR_CELLS.contains(&size));
        let samples = Samples::new(&line);
        for p in ring.iter().flat_map(|t| t.pos) {
            let d = samples.distance(p[0], p[1]);
            let scan = samples.points().iter().map(|q| (q[0] - p[0]).hypot(q[1] - p[1])).fold(f64::MAX, f64::min);
            assert_eq!(d.to_bits(), scan.to_bits(), "the nearest sample is the scan's");
            assert!(d >= VISTA_REACH - FAR_OVERLAP - 2. * size as f64 && d <= 6000. + 2. * size as f64, "{d}");
            let sink = FAR_SINK * ((VISTA_REACH + FAR_RISE - d) / FAR_RISE).clamp(0., 1.);
            let under = plane(p[0], p[1]).unwrap() - p[2];
            assert!((under - curvature(d) - sink).abs() < 1e-6, "{under}");
        }
        assert!((curvature(15_000.) - 17.66).abs() < 0.01);
    }

    #[test]
    fn the_vista_is_drawn_only_outside_the_ground_and_off_when_zero() {
        let line = hairpin();
        let (vista, size) = vista_triangles(&line, &plane, &plane, 90., 400., 113, [X0, Y0]);
        assert!(vista.len() > 1000 && VISTA_CELLS.contains(&size));
        // Every vertex lies within the vista, and none well inside the ground; those inside lie under the near ground.
        for p in vista.iter().flat_map(|t| t.pos) {
            let d = distance_to(&line, p);
            assert!(d <= 400. + 2. * size as f64, "{d}");
            assert!(d >= 90. - 2. * size as f64, "{d}");
            let under = plane(p[0], p[1]).unwrap() - p[2];
            if d <= 85. {
                assert!((under - VISTA_SINK).abs() < 1e-6, "{under}");
            }
        }
        assert!(vista.iter().all(|t| t.normal()[2] < 0.));
        // In the build: draw-only (collision unchanged), absent at 0.
        let far = |x: f64, y: f64| plane(x, y);
        let build_with = |name: &str, vista_half_width: f64| {
            let options = Options { vista_half_width, ..options(name) };
            let mut i = input(&plane);
            i.far_ground = Some(&far);
            let report = build(&i, &options).unwrap();
            let _ = std::fs::remove_dir_all(&options.out);
            report
        };
        let (with, without) = (build_with("vista-on", 400.), build_with("vista-off", 0.));
        assert_eq!(without.vista_triangles, 0);
        assert!(with.vista_triangles > 1000);
        assert_eq!(with.collision_triangles, without.collision_triangles);
        assert_eq!(with.drawn_triangles - without.drawn_triangles, with.vista_triangles);
    }

    #[test]
    fn no_air_keeps_the_fixed_settings() {
        let air = Air::default();
        assert_eq!(air.settings(None), SETTINGS_INI);
        // The empty option writes the same file.
        let options = options("air-none");
        let report = build(&input(&plane), &options).unwrap();
        let settings = std::fs::read_to_string(report.folder.join("settings.ini")).unwrap();
        assert_eq!(settings, SETTINGS_INI);
        let _ = std::fs::remove_dir_all(&options.out);
    }

    /// A 32 x 256 RGBA PNG of mid grey for the grade tests.
    fn lut_png() -> Vec<u8> {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 32, 256);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(&vec![128u8; 32 * 256 * 4]).unwrap();
        png
    }

    #[test]
    fn air_settings_carries_its_keys() {
        let air = Air {
            saturation: Some(0.82),
            exposure: Some(0.9),
            sun_tint: Some([1., 0.97, 0.92]),
            sun_stops: Some(0.75),
            sky_tint: Some(0.3),
            clouds: Some("partly".into()),
            clock: Some("14:00".into()),
            day: Some(290),
            grade: None,
        };
        let keys = "saturation=0.82\nexposure=0.9\nsun_tint=1, 0.97, 0.92\nsun_stops=0.75\nsky_tint=0.3\nclouds=partly\nclock=14:00\nday=290\n";
        assert_eq!(air.settings(None), format!("{SETTINGS_INI}{keys}"));
        assert!(air.settings(Some("ac_00000.png")).ends_with("day=290\ngrade=ac_00000.png\n"));
    }

    #[test]
    fn air_grade_rejects_a_wrong_size_png() {
        let dir = std::env::temp_dir().join(format!("rbr-track-maker-grade-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut bank = TextureZip::new(&dir.join("Textures.zip")).unwrap();
        assert_eq!(bank.put(lut_png(), "png").map(|_| ()), Ok(()));
        let mut small = Vec::new();
        let mut encoder = png::Encoder::new(&mut small, 16, 16);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(&vec![0u8; 16 * 16 * 4]).unwrap();
        assert!(grade_texture(&mut bank, &small).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_air_grade_writes_its_settings_and_lut() {
        let options = options("air");
        let mut i = input(&plane);
        i.air = Some(Air { saturation: Some(0.82), exposure: Some(0.9), grade: Some(lut_png()), ..Air::default() });
        let report = build(&i, &options).unwrap();
        let settings = std::fs::read_to_string(report.folder.join("settings.ini")).unwrap();
        assert!(settings.contains("saturation=0.82\nexposure=0.9\n"), "{settings}");
        let grade = settings.lines().find_map(|l| l.strip_prefix("grade=")).unwrap().to_string();
        assert!(grade.ends_with(".png"), "{settings}");
        let zip = std::fs::read(report.folder.join("Textures.zip")).unwrap();
        assert!(zip.windows(grade.len()).any(|w| w == grade.as_bytes()), "no LUT in Textures.zip");
        let _ = std::fs::remove_dir_all(&options.out);
    }

    #[test]
    fn a_ground_image_gives_each_tile_its_own_texture_and_leaves_collision_alone() {
        let asked = std::sync::Mutex::new(Vec::new());
        let image = |corner: [f64; 2], side: f64, pixels: u32| {
            asked.lock().unwrap().push((corner, side, pixels));
            Some((pixels, pixels, vec![90; (pixels * pixels * 4) as usize]))
        };
        let far = |x: f64, y: f64| plane(x, y);
        let run = |name: &str, with: bool| {
            let options = Options { vista_half_width: 400., ..options(name) };
            let mut i = input(&plane);
            i.far_ground = Some(&far);
            if with {
                i.ground_image = Some((&image, "credit line"));
            }
            let report = build(&i, &options).unwrap();
            let comment = std::fs::read_to_string(report.folder.join("track.ini")).unwrap();
            let _ = std::fs::remove_dir_all(&options.out);
            (report, comment)
        };
        let ((flat, _), (coloured, comment)) = (run("ortho-off", false), run("ortho-on", true));
        assert_eq!(flat.ground_images, 0);
        assert_eq!(coloured.collision_triangles, flat.collision_triangles);
        assert_eq!(coloured.vista_triangles, flat.vista_triangles);
        assert!(coloured.ground_images > 4 && comment.contains("ground colour: credit line"));
        // Near tiles: 128 m + 2 x 4 m at 0.5 m per pixel; vista: 512 m + 2 x 32 m at 4 m; far: 2048 m + 2 x 128 m at 16 m,
        // on multiples of the tile.
        for (corner, side, pixels) in asked.lock().unwrap().iter() {
            let (tile, margin) = match (*pixels, *side) {
                (272, _) => (128., 4.),
                (144, s) if s < 1000. => (512., 32.),
                _ => (2048., 128.),
            };
            assert_eq!(*side, tile + 2. * margin);
            assert!(((corner[0] + margin) % tile).abs() < 1e-9 && ((corner[1] + margin) % tile).abs() < 1e-9);
        }
    }
}
